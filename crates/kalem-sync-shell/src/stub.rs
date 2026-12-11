#![cfg_attr(not(test), allow(dead_code))]

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

#[derive(Debug)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Seen {
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(held, _)| held.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

pub struct Answer {
    status: Option<u16>,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    truncate_after: Option<usize>,
}

impl Answer {
    #[must_use]
    pub fn status(status: u16) -> Self {
        Self {
            status: Some(status),
            headers: Vec::new(),
            body: Vec::new(),
            truncate_after: None,
        }
    }

    #[must_use]
    pub fn disconnect() -> Self {
        Self {
            status: None,
            ..Self::status(200)
        }
    }

    #[must_use]
    pub fn json(status: u16, text: &str) -> Self {
        Self::status(status)
            .header("Content-Type", "application/json")
            .body(text.as_bytes().to_vec())
    }

    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    #[must_use]
    pub fn body(mut self, body: Vec<u8>) -> Self {
        self.body = body;
        self
    }

    #[must_use]
    pub fn truncate_after(mut self, n: usize) -> Self {
        self.truncate_after = Some(n);
        self
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        206 => "Partial Content",
        304 => "Not Modified",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        402 => "Payment Required",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        412 => "Precondition Failed",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        426 => "Upgrade Required",
        428 => "Precondition Required",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        507 => "Insufficient Storage",
        _ => "Status",
    }
}

fn read_head(stream: &mut std::net::TcpStream) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if buf.len() > 65_536 {
            return None;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(end) = find_crlf2(&buf) {
            let body = buf[end..].to_vec();
            buf.truncate(end);
            return Some((buf, body));
        }
    }
}

fn find_crlf2(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4)
}

type Head = (String, String, Vec<(String, String)>);

fn parse_head(head: &[u8]) -> Option<Head> {
    let text = std::str::from_utf8(head).ok()?;
    let mut lines = text.split("\r\n");
    let request = lines.next()?;
    let mut words = request.split(' ');
    let method = words.next()?.to_owned();
    let path = words.next()?.to_owned();
    if words.next().is_none_or(|v| !v.starts_with("HTTP/")) || method.is_empty() || path.is_empty()
    {
        return None;
    }
    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line.split_once(':')?;
        if name.is_empty() {
            return None;
        }
        headers.push((name.to_owned(), value.trim_start().to_owned()));
    }
    Some((method, path, headers))
}

fn serve(
    stream: &mut std::net::TcpStream,
    seen: &Mutex<Vec<Seen>>,
    handle: &dyn Fn(&Seen) -> Answer,
) {
    let Some((head, mut body)) = read_head(stream) else {
        return;
    };
    let Some((method, path, headers)) = parse_head(&head) else {
        return;
    };
    let want: usize = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    while body.len() < want {
        let mut chunk = vec![0u8; (want - body.len()).min(65536)];
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    body.truncate(want);
    let seen_req = Seen {
        method,
        path,
        headers,
        body,
    };
    seen.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(Seen {
            method: seen_req.method.clone(),
            path: seen_req.path.clone(),
            headers: seen_req.headers.clone(),
            body: seen_req.body.clone(),
        });
    let answer = handle(&seen_req);
    let Some(status) = answer.status else { return };
    let mut out = format!("HTTP/1.1 {status} {}\r\n", reason(status));
    for (name, value) in &answer.headers {
        out.push_str(name);
        out.push_str(": ");
        out.push_str(value);
        out.push_str("\r\n");
    }
    if !matches!(status, 204 | 304) {
        out.push_str(&format!("Content-Length: {}\r\n", answer.body.len()));
    }
    out.push_str("Connection: close\r\n\r\n");
    if stream.write_all(out.as_bytes()).is_err() {
        return;
    }
    let end = answer.truncate_after.unwrap_or(answer.body.len());
    let _ = stream.write_all(&answer.body[..end.min(answer.body.len())]);
    let _ = stream.flush();
}

pub struct Stub {
    base: String,
    seen: Arc<Mutex<Vec<Seen>>>,
    shutdown: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Stub {
    pub fn start(handle: impl Fn(&Seen) -> Answer + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("the stub binds loopback");
        let port = listener.local_addr().expect("the stub has a port").port();
        listener
            .set_nonblocking(true)
            .expect("the stub polls its listener");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let worker_seen = Arc::clone(&seen);
        let worker_down = Arc::clone(&shutdown);
        let thread = std::thread::spawn(move || {
            while !worker_down.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                        serve(&mut stream, &worker_seen, &handle);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            base: format!("http://127.0.0.1:{port}"),
            seen,
            shutdown,
            thread: Some(thread),
        }
    }

    #[must_use]
    pub fn base(&self) -> &str {
        &self.base
    }

    #[must_use]
    pub fn seen(&self) -> Vec<Seen> {
        self.seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .map(|s| Seen {
                method: s.method.clone(),
                path: s.path.clone(),
                headers: s.headers.clone(),
                body: s.body.clone(),
            })
            .collect()
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Debug, Clone)]
pub struct WsHandshake {
    pub path: String,
    pub headers: Vec<(String, String)>,
}

impl WsHandshake {
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(held, _)| held.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

pub struct WsScript {
    ws: tungstenite::WebSocket<TcpStream>,
    shared: Arc<WsShared>,
}

impl WsScript {
    pub fn send(&mut self, text: &str) {
        if self.ws.send(tungstenite::Message::text(text)).is_ok() {
            self.shared
                .sent
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(text.as_bytes().to_vec());
        }
    }

    pub fn send_ping(&mut self) {
        let _ = self.ws.send(tungstenite::Message::Ping(Vec::new().into()));
    }

    fn pong(&self) {
        *self.shared.pings.lock().unwrap_or_else(|p| p.into_inner()) += 1;
    }

    pub fn close_and_drain(&mut self, code: u16) {
        let frame = tungstenite::protocol::CloseFrame {
            code: tungstenite::protocol::frame::coding::CloseCode::from(code),
            reason: String::new().into(),
        };
        let _ = self.ws.send(tungstenite::Message::Close(Some(frame)));
        let _ = self
            .ws
            .get_mut()
            .set_read_timeout(Some(Duration::from_secs(5)));
        loop {
            match self.ws.read() {
                Ok(tungstenite::Message::Ping(_)) => self.pong(),
                Ok(_) => {}
                Err(_) => return,
            }
        }
    }

    pub fn next(&mut self, timeout: Duration) -> Option<tungstenite::Message> {
        let _ = self.ws.get_mut().set_read_timeout(Some(timeout));
        let message = self.ws.read().ok()?;
        self.record_frame(message)
    }

    pub(crate) fn record_until_close(&mut self) {
        self.record_until_close_with(|_| {});
    }

    pub(crate) fn record_until_close_with(&mut self, mut each: impl FnMut(&mut Self)) {
        let _ = self
            .ws
            .get_mut()
            .set_read_timeout(Some(Duration::from_millis(50)));
        while !self.shared.shutdown.load(Ordering::SeqCst) {
            each(self);
            match self.ws.read() {
                Ok(message) => {
                    let closed = message.is_close();
                    self.record_frame(message);
                    if closed {
                        return;
                    }
                }
                Err(tungstenite::Error::Io(error))
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => return,
            }
        }
    }

    fn record_frame(&self, message: tungstenite::Message) -> Option<tungstenite::Message> {
        self.shared
            .received
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(message.clone().into_data().to_vec());
        match message {
            tungstenite::Message::Text(text) => {
                self.shared
                    .texts
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .push(text.to_string());
                None
            }
            tungstenite::Message::Ping(_) => {
                self.pong();
                None
            }
            message => Some(message),
        }
    }

    pub fn park(&mut self) {
        let _ = self
            .ws
            .get_mut()
            .set_read_timeout(Some(Duration::from_millis(50)));
        let mut buf = [0u8; 4096];
        loop {
            match self.ws.get_mut().read(&mut buf) {
                Ok(0) => return,
                Ok(_) => {}
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    if self.shared.shutdown.load(Ordering::SeqCst) {
                        return;
                    }
                }
                Err(_) => return,
            }
        }
    }
}

fn bearer_ok(request: &tungstenite::handshake::server::Request, token: &str) -> bool {
    let Some(value) = request
        .headers()
        .get("authorization")
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let mut words = value.trim().splitn(2, ' ');
    match (words.next(), words.next()) {
        (Some(scheme), Some(rest)) if scheme.eq_ignore_ascii_case("Bearer") => rest == token,
        _ => false,
    }
}

fn offered_ticket(request: &tungstenite::handshake::server::Request) -> Option<String> {
    let value = request
        .headers()
        .get("sec-websocket-protocol")
        .and_then(|value| value.to_str().ok())?;
    let mut offered = value
        .split(',')
        .map(str::trim)
        .filter_map(|part| part.strip_prefix("kt."));
    let first = offered.next()?;
    if offered.next().is_some() || first.is_empty() {
        return None;
    }
    Some(first.to_owned())
}

fn ticket_in_url(request: &tungstenite::handshake::server::Request) -> bool {
    request.uri().query().is_some_and(|query| {
        query
            .split('&')
            .any(|param| param.split('=').next() == Some("ticket"))
    })
}

fn refuse(code: &str) -> tungstenite::handshake::server::ErrorResponse {
    tungstenite::http::Response::builder()
        .status(401)
        .header("Content-Type", "application/json")
        .body(Some(format!(r#"{{"error":"{code}"}}"#)))
        .expect("a static 401 builds")
}

pub struct WsStub {
    url: String,
    shared: Arc<WsShared>,
    thread: Option<JoinHandle<()>>,
}

impl WsStub {
    pub fn start(handle: impl Fn(WsScript) + Send + Sync + 'static) -> Self {
        Self::serve(move |stream, shared| {
            let seen = Arc::clone(&shared);
            #[allow(clippy::result_large_err)]
            let callback =
                move |request: &tungstenite::handshake::server::Request,
                      mut response: tungstenite::handshake::server::Response| {
                    seen.handshakes
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .push(WsHandshake {
                            path: request
                                .uri()
                                .path_and_query()
                                .map_or_else(String::new, ToString::to_string),
                            headers: request
                                .headers()
                                .iter()
                                .map(|(name, value)| {
                                    (name.to_string(), value.to_str().unwrap_or("").to_owned())
                                })
                                .collect(),
                        });
                    response.headers_mut().insert(
                        "Sec-WebSocket-Protocol",
                        "kalem-live.1".parse().expect("a static header parses"),
                    );
                    Ok(response)
                };
            if let Ok(ws) = tungstenite::accept_hdr(stream, callback) {
                handle(WsScript { ws, shared });
            }
        })
    }

    pub fn start_authed(
        token: &str,
        tickets: Vec<String>,
        handle: impl Fn(WsScript) + Send + Sync + 'static,
    ) -> Self {
        let token = token.to_owned();
        Self::serve(move |stream, shared| {
            let seen = Arc::clone(&shared);
            #[allow(clippy::result_large_err)]
            let callback =
                |request: &tungstenite::handshake::server::Request,
                 mut response: tungstenite::handshake::server::Response| {
                    seen.handshakes
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .push(WsHandshake {
                            path: request
                                .uri()
                                .path_and_query()
                                .map_or_else(String::new, ToString::to_string),
                            headers: request
                                .headers()
                                .iter()
                                .map(|(name, value)| {
                                    (name.to_string(), value.to_str().unwrap_or("").to_owned())
                                })
                                .collect(),
                        });
                    if !bearer_ok(request, &token) {
                        return Err(refuse("unauthorized"));
                    }
                    if ticket_in_url(request) {
                        return Err(refuse("ticket"));
                    }
                    let Some(ticket) = offered_ticket(request) else {
                        return Err(refuse("ticket"));
                    };
                    if !tickets.iter().any(|valid| valid == &ticket) {
                        return Err(refuse("ticket"));
                    }
                    if !seen
                        .spent
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .insert(ticket)
                    {
                        return Err(refuse("ticket"));
                    }
                    response.headers_mut().insert(
                        "Sec-WebSocket-Protocol",
                        "kalem-live.1".parse().expect("a static header parses"),
                    );
                    Ok(response)
                };
            if let Ok(ws) = tungstenite::accept_hdr(stream, callback) {
                handle(WsScript { ws, shared });
            }
        })
    }

    pub fn start_raw(handle: impl Fn(TcpStream) + Send + Sync + 'static) -> Self {
        Self::serve(move |stream, _| handle(stream))
    }

    fn serve(handle: impl Fn(TcpStream, Arc<WsShared>) + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("the ws stub binds loopback");
        let port = listener
            .local_addr()
            .expect("the ws stub has a port")
            .port();
        listener
            .set_nonblocking(true)
            .expect("the ws stub polls its listener");
        let shared = Arc::new(WsShared {
            spent: Mutex::new(HashSet::new()),
            handshakes: Mutex::new(Vec::new()),
            texts: Mutex::new(Vec::new()),
            sent: Mutex::new(Vec::new()),
            received: Mutex::new(Vec::new()),
            pings: Mutex::new(0),
            conns: AtomicU64::new(0),
            shutdown: AtomicBool::new(false),
        });
        let worker = Arc::clone(&shared);
        let thread = std::thread::spawn(move || {
            while !worker.shutdown.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        worker.conns.fetch_add(1, Ordering::SeqCst);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                        handle(stream, Arc::clone(&worker));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url: format!("ws://127.0.0.1:{port}"),
            shared,
            thread: Some(thread),
        }
    }

    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    #[must_use]
    pub fn handshakes(&self) -> Vec<WsHandshake> {
        self.shared
            .handshakes
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    #[must_use]
    pub fn texts(&self) -> Vec<String> {
        self.shared
            .texts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    pub(crate) fn frames(&self) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        let sent = self
            .shared
            .sent
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let received = self
            .shared
            .received
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        (sent, received)
    }

    #[must_use]
    pub fn pings(&self) -> u64 {
        *self.shared.pings.lock().unwrap_or_else(|p| p.into_inner())
    }

    #[must_use]
    pub fn connections(&self) -> u64 {
        self.shared.conns.load(Ordering::SeqCst)
    }
}

struct WsShared {
    spent: Mutex<HashSet<String>>,
    handshakes: Mutex<Vec<WsHandshake>>,
    texts: Mutex<Vec<String>>,
    sent: Mutex<Vec<Vec<u8>>>,
    received: Mutex<Vec<Vec<u8>>>,
    pings: Mutex<u64>,
    conns: AtomicU64,
    shutdown: AtomicBool,
}

impl Drop for WsStub {
    fn drop(&mut self) {
        self.shared.shutdown.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
#[path = "stub_tests.rs"]
mod tests;
