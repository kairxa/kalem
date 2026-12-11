use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use super::failures::Fail;
use super::http::parse_query;
use super::model::AiFailure;
use super::settings::random_bytes;

pub trait Browser: Send + Sync {
    fn open(&self, url: &str) -> Result<(), String>;
}

pub fn b64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).ok()
}

pub fn random_token() -> String {
    b64url(&random_bytes(32))
}

pub fn pkce() -> (String, String) {
    let verifier = b64url(&random_bytes(64));
    let challenge = challenge(&verifier);
    (verifier, challenge)
}

pub fn challenge(verifier: &str) -> String {
    b64url(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()).as_ref())
}

pub const DONE_PAGE: &str = "<!doctype html><html><head><meta charset=\"utf-8\"><title>Kalem</title></head>\
<body style=\"font-family:system-ui,sans-serif;margin:3rem\"><p>You can close this tab and return to Kalem.</p>\
<p lang=\"id\">Kamu bisa menutup tab ini dan kembali ke Kalem.</p></body></html>";

pub enum Verdict {
    Ignore,
    Done,
}

pub struct Loopback {
    v4: TcpListener,
    v6: Option<TcpListener>,
    pub port: u16,
}

impl Loopback {
    pub fn bind(ipv6_too: bool) -> std::io::Result<Self> {
        let v4 = TcpListener::bind("127.0.0.1:0")?;
        v4.set_nonblocking(true)?;
        let port = v4.local_addr()?.port();
        let v6 = if ipv6_too {
            TcpListener::bind(("::1", port))
                .and_then(|l| l.set_nonblocking(true).map(|_| l))
                .ok()
        } else {
            None
        };
        Ok(Loopback { v4, v6, port })
    }

    pub fn wait(
        &self,
        deadline: Instant,
        cancel: &AtomicBool,
        poll: Duration,
        mut judge: impl FnMut(&[(String, String)]) -> Verdict,
    ) -> Result<Vec<(String, String)>, Fail> {
        let (tx, rx) = std::sync::mpsc::channel::<(TcpStream, Option<String>)>();
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(Fail::new(AiFailure::Cancelled));
            }
            if Instant::now() >= deadline {
                return Err(Fail::new(AiFailure::Timeout));
            }
            for l in std::iter::once(&self.v4).chain(self.v6.as_ref()) {
                if let Ok((mut stream, _)) = l.accept() {
                    let tx = tx.clone();
                    std::thread::spawn(move || {
                        let target = read_target(&mut stream);
                        let _ = tx.send((stream, target));
                    });
                }
            }
            let Ok((mut stream, target)) = rx.recv_timeout(poll) else {
                continue;
            };
            let Some(target) = target else {
                respond(&mut stream, 400, "text/plain", "bad request");
                continue;
            };
            let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
            if path != "/auth/callback" {
                respond(&mut stream, 404, "text/plain", "not found");
                continue;
            }
            let params = parse_query(query);
            match judge(&params) {
                Verdict::Ignore => respond(&mut stream, 400, "text/plain", "unknown sign-in"),
                Verdict::Done => {
                    respond(&mut stream, 200, "text/html; charset=utf-8", DONE_PAGE);
                    return Ok(params);
                }
            }
        }
    }
}

fn read_target(stream: &mut TcpStream) -> Option<String> {
    stream.set_nonblocking(false).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 16 * 1024 {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let head = String::from_utf8_lossy(&buf);
    let line = head.lines().next()?;
    let mut parts = line.split(' ');
    (parts.next()? == "GET").then_some(())?;
    Some(parts.next()?.to_string())
}

fn respond(stream: &mut TcpStream, status: u16, kind: &str, body: &str) {
    let reason = match status {
        200 => "OK",
        404 => "Not Found",
        _ => "Bad Request",
    };
    let msg = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(msg.as_bytes());
    let _ = stream.flush();
}

pub fn query(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", super::http::enc(k), super::http::enc(v)))
        .collect::<Vec<_>>()
        .join("&")
}

pub fn param<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc7636_example() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let (v, c) = pkce();
        assert_eq!(v.len(), 86);
        assert_eq!(c, challenge(&v));
        assert_ne!(random_token(), random_token());
    }
}
