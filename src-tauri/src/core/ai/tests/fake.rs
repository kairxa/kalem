use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::core::ai::http::{Endpoints, Net, Timeouts, parse_query};

#[derive(Debug, Clone)]
pub struct Req {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Req {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }
    pub fn query(&self) -> Vec<(String, String)> {
        parse_query(self.target.split_once('?').map_or("", |(_, q)| q))
    }
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or(serde_json::Value::Null)
    }
    pub fn form(&self) -> Vec<(String, String)> {
        parse_query(&String::from_utf8_lossy(&self.body))
    }
    pub fn all_text(&self) -> String {
        let mut s = format!("{} {}\n", self.method, self.target);
        for (k, v) in &self.headers {
            s.push_str(&format!("{k}: {v}\n"));
        }
        s.push_str(&String::from_utf8_lossy(&self.body));
        s
    }
}

#[derive(Debug, Clone)]
pub enum Reply {
    Full {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    Stream {
        status: u16,
        headers: Vec<(String, String)>,
        chunks: Vec<Vec<u8>>,
        pause: Duration,
    },
    Stall {
        first: Vec<u8>,
    },
    Redirect(String),
}

impl Reply {
    pub fn json(status: u16, v: serde_json::Value) -> Reply {
        Reply::Full {
            status,
            headers: vec![("content-type".into(), "application/json".into())],
            body: serde_json::to_vec(&v).unwrap(),
        }
    }
    pub fn text(status: u16, body: &str) -> Reply {
        Reply::Full {
            status,
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        }
    }
    pub fn with_header(self, k: &str, v: &str) -> Reply {
        match self {
            Reply::Full {
                status,
                mut headers,
                body,
            } => {
                headers.push((k.into(), v.into()));
                Reply::Full {
                    status,
                    headers,
                    body,
                }
            }
            other => other,
        }
    }
    pub fn stream(text: &str) -> Reply {
        Reply::Stream {
            status: 200,
            headers: vec![("content-type".into(), "text/event-stream".into())],
            chunks: odd_chunks(text.as_bytes()),
            pause: Duration::from_millis(2),
        }
    }
}

pub fn odd_chunks(b: &[u8]) -> Vec<Vec<u8>> {
    const SIZES: [usize; 7] = [1, 7, 3, 13, 2, 29, 5];
    let mut out = Vec::new();
    let (mut i, mut k) = (0, 0);
    while i < b.len() {
        let n = SIZES[k % SIZES.len()].min(b.len() - i);
        out.push(b[i..i + n].to_vec());
        i += n;
        k += 1;
    }
    out
}

type Handler = dyn Fn(&Req) -> Reply + Send + Sync;

pub struct Fake {
    pub url: String,
    requests: Arc<Mutex<Vec<Req>>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl Fake {
    pub fn start(handler: impl Fn(&Req) -> Reply + Send + Sync + 'static) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let handler: Arc<Handler> = Arc::new(handler);
        let (reqs, st) = (requests.clone(), stop.clone());
        std::thread::spawn(move || {
            while !st.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((s, _)) => {
                        let (h, r, st2) = (handler.clone(), reqs.clone(), st.clone());
                        std::thread::spawn(move || serve(s, &*h, &r, &st2));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(3)),
                }
            }
        });
        Fake {
            url: format!("http://127.0.0.1:{port}"),
            requests,
            stop,
        }
    }

    pub fn requests(&self) -> Vec<Req> {
        self.requests.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }

    pub fn net(&self) -> Net {
        Net::new(Endpoints::at(&self.url), test_timeouts(), false)
    }
}

pub fn test_timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(2),
        first_byte: Duration::from_secs(5),
        total: Duration::from_secs(10),
        idle: Duration::from_secs(10),
        ollama_total: Duration::from_secs(10),
        ollama_idle: Duration::from_secs(10),
        signin: Duration::from_secs(5),
        retry_max: Duration::from_secs(20),
        poll: Duration::from_millis(5),
    }
}

fn read_req(s: &mut TcpStream) -> Option<Req> {
    s.set_nonblocking(false).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let n = s.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let target = first.next()?.to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let len: usize = headers
        .iter()
        .find(|(k, _)| k == "content-length")
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        let n = s.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    Some(Req {
        method,
        target,
        headers,
        body,
    })
}

fn head(status: u16, headers: &[(String, String)], len: Option<usize>) -> String {
    let mut h = format!("HTTP/1.1 {status} X\r\nconnection: close\r\n");
    for (k, v) in headers {
        h.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(n) = len {
        h.push_str(&format!("content-length: {n}\r\n"));
    }
    h.push_str("\r\n");
    h
}

fn serve(mut s: TcpStream, handler: &Handler, reqs: &Mutex<Vec<Req>>, stop: &AtomicBool) {
    let Some(req) = read_req(&mut s) else {
        return;
    };
    reqs.lock().unwrap().push(req.clone());
    let _ = s.set_nodelay(true);
    match handler(&req) {
        Reply::Full {
            status,
            headers,
            body,
        } => {
            let _ = s.write_all(head(status, &headers, Some(body.len())).as_bytes());
            let _ = s.write_all(&body);
        }
        Reply::Redirect(to) => {
            let h = vec![("location".to_string(), to)];
            let _ = s.write_all(head(302, &h, Some(0)).as_bytes());
        }
        Reply::Stream {
            status,
            headers,
            chunks,
            pause,
        } => {
            let _ = s.write_all(head(status, &headers, None).as_bytes());
            let _ = s.flush();
            for c in chunks {
                if s.write_all(&c).is_err() {
                    return;
                }
                let _ = s.flush();
                std::thread::sleep(pause);
            }
        }
        Reply::Stall { first } => {
            let h = vec![("content-type".to_string(), "text/event-stream".to_string())];
            let _ = s.write_all(head(200, &h, None).as_bytes());
            let _ = s.write_all(&first);
            let _ = s.flush();
            for _ in 0..1500 {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
    let _ = s.flush();
}
