use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use super::failures::Fail;
use super::model::AiFailure;

#[derive(Debug, Clone)]
pub struct Endpoints {
    pub anthropic: String,
    pub openai: String,
    pub gemini: String,
    pub openrouter: String,
    pub openai_auth: String,
    pub openai_issuer: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            anthropic: "https://api.anthropic.com".into(),
            openai: "https://api.openai.com".into(),
            gemini: "https://generativelanguage.googleapis.com".into(),
            openrouter: "https://openrouter.ai".into(),
            openai_auth: "https://auth.openai.com".into(),
            openai_issuer: "https://auth.openai.com".into(),
        }
    }
}

impl Endpoints {
    pub fn at(base: &str) -> Self {
        Endpoints {
            anthropic: base.into(),
            openai: base.into(),
            gemini: base.into(),
            openrouter: base.into(),
            openai_auth: base.into(),
            openai_issuer: "https://auth.openai.com".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Timeouts {
    pub connect: Duration,
    pub first_byte: Duration,
    pub total: Duration,
    pub idle: Duration,
    pub ollama_total: Duration,
    pub ollama_idle: Duration,
    pub signin: Duration,
    pub retry_max: Duration,
    pub poll: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Timeouts {
            connect: Duration::from_secs(10),
            first_byte: Duration::from_secs(60),
            total: Duration::from_secs(900),
            idle: Duration::from_secs(150),
            ollama_total: Duration::from_secs(1_800),
            ollama_idle: Duration::from_secs(300),
            signin: Duration::from_secs(300),
            retry_max: Duration::from_secs(20),
            poll: Duration::from_millis(20),
        }
    }
}

pub fn user_agent() -> String {
    format!("kalem/{}", env!("CARGO_PKG_VERSION"))
}

#[derive(Debug, Clone)]
pub enum Body {
    None,
    Json(serde_json::Value),
    Form(Vec<(String, String)>),
}

#[derive(Debug, Clone)]
pub struct HttpReq {
    pub post: bool,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Body,
}

impl HttpReq {
    pub fn get(url: String) -> Self {
        HttpReq {
            post: false,
            url,
            headers: Vec::new(),
            body: Body::None,
        }
    }
    pub fn post(url: String, body: Body) -> Self {
        HttpReq {
            post: true,
            url,
            headers: Vec::new(),
            body,
        }
    }
    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

pub struct Net {
    pub endpoints: Endpoints,
    pub timeouts: Timeouts,
    client: reqwest::blocking::Client,
    direct: reqwest::blocking::Client,
}

pub fn direct_for(url: &str) -> bool {
    super::settings::is_loopback(url)
}

impl Net {
    pub fn new(endpoints: Endpoints, timeouts: Timeouts, proxy: bool) -> Net {
        crate::core::research::net::install_crypto_provider();
        let builder = || {
            let builder = reqwest::blocking::Client::builder()
                .user_agent(user_agent())
                .connect_timeout(timeouts.connect)
                .redirect(reqwest::redirect::Policy::none())
                .referer(false);
            #[cfg(target_os = "android")]
            let builder = builder.tls_backend_preconfigured(crate::mobile::tls_config());
            builder
        };
        let direct = builder()
            .no_proxy()
            .build()
            .expect("a TLS client with the ring provider");
        let client = if proxy {
            builder()
                .build()
                .expect("a TLS client with the ring provider")
        } else {
            direct.clone()
        };
        Net {
            endpoints,
            timeouts,
            client,
            direct,
        }
    }

    pub fn start(&self, req: HttpReq, total: Duration) -> Stream {
        self.start_idle(req, total, total)
    }

    pub fn start_idle(&self, req: HttpReq, total: Duration, idle: Duration) -> Stream {
        self.start_with(req, total, idle, self.timeouts.first_byte)
    }

    pub fn start_with(
        &self,
        req: HttpReq,
        total: Duration,
        idle: Duration,
        first_byte: Duration,
    ) -> Stream {
        let (tx, rx) = channel();
        let client = if direct_for(&req.url) {
            self.direct.clone()
        } else {
            self.client.clone()
        };
        std::thread::spawn(move || {
            let mut rb = if req.post {
                client.post(&req.url)
            } else {
                client.get(&req.url)
            }
            .timeout(total);
            for (k, v) in &req.headers {
                rb = rb.header(*k, v);
            }
            rb = match req.body {
                Body::None => rb,
                Body::Json(v) => rb
                    .header("content-type", "application/json")
                    .body(serde_json::to_vec(&v).expect("plain data")),
                Body::Form(pairs) => rb
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(form(&pairs)),
            };
            let mut resp = match rb.send() {
                Ok(r) => r,
                Err(e) => {
                    let _ = tx.send(Msg::Fail(map_error(&e)));
                    return;
                }
            };
            let headers = resp
                .headers()
                .iter()
                .map(|(k, v)| (k.as_str().to_string(), v.to_str().unwrap_or("").to_string()))
                .collect();
            if tx.send(Msg::Head(resp.status().as_u16(), headers)).is_err() {
                return;
            }
            let mut buf = vec![0u8; 16 * 1024];
            loop {
                use std::io::Read;
                match resp.read(&mut buf) {
                    Ok(0) => {
                        let _ = tx.send(Msg::End);
                        return;
                    }
                    Ok(n) => {
                        if tx.send(Msg::Data(buf[..n].to_vec())).is_err() {
                            return;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::Fail(map_io(&e)));
                        return;
                    }
                }
            }
        });
        Stream {
            rx,
            started: Instant::now(),
            first_byte,
            total,
            idle,
            last: Instant::now(),
            poll: self.timeouts.poll,
            status: 0,
            headers: Vec::new(),
            done: false,
        }
    }
}

pub fn form(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
        .collect::<Vec<_>>()
        .join("&")
}

pub fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn parse_query(q: &str) -> Vec<(String, String)> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (dec(k), dec(v))
        })
        .collect()
}

fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len()
                && b[i + 1].is_ascii_hexdigit()
                && b[i + 2].is_ascii_hexdigit() =>
            {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).expect("ascii");
                out.push(u8::from_str_radix(hex, 16).expect("hex digits"));
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

enum Msg {
    Head(u16, Vec<(String, String)>),
    Data(Vec<u8>),
    End,
    Fail(Fail),
}

pub struct Stream {
    rx: Receiver<Msg>,
    started: Instant,
    first_byte: Duration,
    total: Duration,
    idle: Duration,
    last: Instant,
    poll: Duration,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    done: bool,
}

impl Stream {
    fn wait(&mut self, cancel: &AtomicBool) -> Result<Msg, Fail> {
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(Fail::new(AiFailure::Cancelled));
            }
            let late = if self.status == 0 {
                self.started.elapsed() >= self.first_byte.min(self.total)
            } else {
                self.started.elapsed() >= self.total || self.last.elapsed() >= self.idle
            };
            if late {
                return Err(Fail::new(AiFailure::Timeout));
            }
            match self.rx.recv_timeout(self.poll) {
                Ok(m) => {
                    self.last = Instant::now();
                    return Ok(m);
                }
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(Fail::with(AiFailure::Network, "connection lost"));
                }
            }
        }
    }

    pub fn head(&mut self, cancel: &AtomicBool) -> Result<(), Fail> {
        match self.wait(cancel)? {
            Msg::Head(status, headers) => {
                self.status = status;
                self.headers = headers;
                Ok(())
            }
            Msg::Fail(f) => Err(f),
            _ => Err(Fail::new(AiFailure::BadResponse)),
        }
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn chunk(&mut self, cancel: &AtomicBool) -> Result<Option<Vec<u8>>, Fail> {
        if self.done {
            return Ok(None);
        }
        match self.wait(cancel)? {
            Msg::Data(d) => Ok(Some(d)),
            Msg::End => {
                self.done = true;
                Ok(None)
            }
            Msg::Fail(f) => Err(f),
            Msg::Head(..) => Err(Fail::new(AiFailure::BadResponse)),
        }
    }

    pub fn body(&mut self, cancel: &AtomicBool, cap: usize) -> Result<Vec<u8>, Fail> {
        let mut out = Vec::new();
        while let Some(c) = self.chunk(cancel)? {
            out.extend_from_slice(&c);
            if out.len() > cap {
                return Err(Fail::with(
                    AiFailure::BadResponse,
                    "the answer is too large",
                ));
            }
        }
        Ok(out)
    }
}

fn map_error(e: &reqwest::Error) -> Fail {
    if e.is_timeout() {
        return Fail::new(AiFailure::Timeout);
    }
    if e.is_connect() {
        return Fail::with(AiFailure::Network, "no connection");
    }
    Fail::with(AiFailure::Network, "request failed")
}

fn map_io(e: &std::io::Error) -> Fail {
    if e.kind() == std::io::ErrorKind::TimedOut {
        return Fail::new(AiFailure::Timeout);
    }
    let mut src: Option<&(dyn std::error::Error + 'static)> = match e.get_ref() {
        Some(inner) => Some(inner),
        None => Some(e),
    };
    while let Some(s) = src {
        if let Some(r) = s.downcast_ref::<reqwest::Error>() {
            return map_error(r);
        }
        src = s.source();
    }
    Fail::with(AiFailure::Network, "connection lost")
}

#[derive(Default)]
pub struct Lines {
    buf: Vec<u8>,
}

impl Lines {
    pub fn push(&mut self, chunk: &[u8], out: &mut Vec<String>) {
        self.buf.extend_from_slice(chunk);
        while let Some(i) = self.buf.iter().position(|&b| b == b'\n') {
            let mut line: Vec<u8> = self.buf.drain(..=i).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            out.push(String::from_utf8_lossy(&line).into_owned());
        }
    }

    pub fn pending(&self) -> usize {
        self.buf.len()
    }

    pub fn finish(&mut self, out: &mut Vec<String>) {
        if !self.buf.is_empty() {
            let mut line = std::mem::take(&mut self.buf);
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            out.push(String::from_utf8_lossy(&line).into_owned());
        }
    }
}

#[derive(Default)]
pub struct Sse {
    event: Option<String>,
    data: Vec<String>,
}

pub struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

impl Sse {
    pub fn line(&mut self, line: &str) -> Option<SseEvent> {
        if line.is_empty() {
            return self.flush();
        }
        if line.starts_with(':') {
            return None;
        }
        let (field, value) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        match field {
            "event" => self.event = Some(value.to_string()),
            "data" => self.data.push(value.to_string()),
            _ => {}
        }
        None
    }

    pub fn flush(&mut self) -> Option<SseEvent> {
        let event = self.event.take();
        if self.data.is_empty() {
            return None;
        }
        Some(SseEvent {
            event,
            data: std::mem::take(&mut self.data).join("\n"),
        })
    }
}

pub const MAX_STREAM: usize = 16 * 1024 * 1024;
pub const MAX_LINE: usize = 1024 * 1024;

pub fn each_line(
    stream: &mut Stream,
    cancel: &AtomicBool,
    mut on_line: impl FnMut(&str) -> Result<bool, Fail>,
) -> Result<(), Fail> {
    let mut lines = Lines::default();
    let mut out = Vec::new();
    let mut read = 0usize;
    while let Some(chunk) = stream.chunk(cancel)? {
        read += chunk.len();
        lines.push(&chunk, &mut out);
        if read > MAX_STREAM || lines.pending() > MAX_LINE {
            return Err(Fail::with(
                AiFailure::BadResponse,
                "the answer is too large",
            ));
        }
        for l in out.drain(..) {
            if on_line(&l)? {
                return Ok(());
            }
        }
    }
    lines.finish(&mut out);
    out.push(String::new());
    for l in out.drain(..) {
        if on_line(&l)? {
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_split_anywhere_with_crlf() {
        let text = "data: {\"a\":\"é\"}\r\n\r\ndata: two\nlast";
        let bytes = text.as_bytes();
        for cut in 1..bytes.len() {
            let mut l = Lines::default();
            let mut out = Vec::new();
            l.push(&bytes[..cut], &mut out);
            l.push(&bytes[cut..], &mut out);
            l.finish(&mut out);
            assert_eq!(
                out,
                ["data: {\"a\":\"é\"}", "", "data: two", "last"],
                "cut {cut}"
            );
        }
    }

    #[test]
    fn sse_events() {
        let mut s = Sse::default();
        assert!(s.line(": comment").is_none());
        assert!(s.line("event: message_start").is_none());
        assert!(s.line("data: {\"x\":1}").is_none());
        let e = s.line("").unwrap();
        assert_eq!(e.event.as_deref(), Some("message_start"));
        assert_eq!(e.data, "{\"x\":1}");
        s.line("data:a");
        s.line("data: b");
        assert_eq!(s.line("").unwrap().data, "a\nb");
        assert!(s.line("").is_none());
    }

    #[test]
    fn reqwest_timeouts_wrapped_in_io_errors_are_timeouts() {
        use crate::core::ai::tests::fake::{Fake, Reply};
        use std::io::Read;
        crate::core::research::net::install_crypto_provider();
        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .build()
            .unwrap();
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", silent.local_addr().unwrap());
        let sent = client.get(&url).timeout(Duration::from_millis(150)).send();
        let req_err = sent.expect_err("the silent server answered");
        assert!(req_err.is_timeout(), "{req_err:?}");
        let wrapped = std::io::Error::other(req_err);
        assert_eq!(map_io(&wrapped).failure, AiFailure::Timeout, "{wrapped:?}");
        let fake = Fake::start(|_| Reply::Stall { first: Vec::new() });
        let mut resp = client
            .get(&fake.url)
            .timeout(Duration::from_millis(200))
            .send()
            .unwrap();
        let mut buf = [0u8; 64];
        let err = loop {
            match resp.read(&mut buf) {
                Ok(0) => panic!("the stalled body ended"),
                Ok(_) => continue,
                Err(e) => break e,
            }
        };
        assert_eq!(map_io(&err).failure, AiFailure::Timeout, "{err:?}");
        drop(silent);
    }

    #[test]
    fn query_round_trip() {
        let pairs = vec![
            (
                "redirect_uri".to_string(),
                "http://127.0.0.1:1/auth/callback".to_string(),
            ),
            ("scope".to_string(), "openid profile".to_string()),
            ("x".to_string(), "ü&=%".to_string()),
        ];
        assert_eq!(parse_query(&form(&pairs)), pairs);
        assert_eq!(
            parse_query("a=b+c&d=%2"),
            [("a".into(), "b c".into()), ("d".into(), "%2".into())]
        );
    }
}
