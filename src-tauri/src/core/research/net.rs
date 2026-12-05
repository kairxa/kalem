use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use encoding_rs::Encoding;
use reqwest::Url;
use reqwest::header::CONTENT_TYPE;
use reqwest::redirect;

use crate::core::model::ClipFailure;

pub fn crypto_provider() -> rustls::crypto::CryptoProvider {
    super::tls_pq::crypto_provider()
}

pub fn install_crypto_provider() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = crypto_provider().install_default();
    });
}

#[derive(Debug, Clone)]
pub struct Limits {
    pub connect: Duration,
    pub total: Duration,
    pub html: u64,
    pub file: u64,
    pub picture: u64,
    pub picture_total: Duration,
    pub pictures: usize,
    pub redirects: usize,
}

impl Default for Limits {
    fn default() -> Self {
        const MB: u64 = 1024 * 1024;
        Limits {
            connect: Duration::from_secs(10),
            total: Duration::from_secs(30),
            html: 10 * MB,
            file: 50 * MB,
            picture: 10 * MB,
            picture_total: Duration::from_secs(10),
            pictures: 20,
            redirects: 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fail {
    pub reason: ClipFailure,
    pub detail: Option<String>,
}

impl Fail {
    pub fn new(reason: ClipFailure) -> Self {
        Fail {
            reason,
            detail: None,
        }
    }

    pub fn with(reason: ClipFailure, detail: impl Into<String>) -> Self {
        Fail {
            reason,
            detail: Some(detail.into()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    Page,
    Picture,
}

#[derive(Debug, Clone)]
pub struct Response {
    pub url: Url,
    pub media: Option<String>,
    pub charset: Option<String>,
    pub bytes: Vec<u8>,
}

pub trait Fetch: Send + Sync {
    fn get(&self, url: &Url, want: Want, cancel: &AtomicBool) -> Result<Response, Fail>;
    fn limits(&self) -> &Limits;
}

pub fn parse_url(url: &str) -> Result<Url, Fail> {
    let bad = || Fail::new(ClipFailure::BadUrl);
    let mut u = Url::parse(url.trim()).map_err(|_| bad())?;
    if !matches!(u.scheme(), "http" | "https")
        || u.host_str().is_none_or(str::is_empty)
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return Err(bad());
    }
    u.set_fragment(None);
    Ok(u)
}

pub fn is_local_host(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    match bare.parse::<IpAddr>() {
        Ok(ip) => is_local_ip(ip),
        Err(_) => {
            let d = bare.trim_end_matches('.').to_ascii_lowercase();
            d == "localhost" || d.ends_with(".localhost")
        }
    }
}

fn local_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || (a == 100 && (64..128).contains(&b))
}

fn local_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return local_v4(v4);
    }
    let first = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
}

pub fn redirect_allowed(from: &Url, to: &Url) -> bool {
    matches!(to.scheme(), "http" | "https")
        && to.host().is_some()
        && (!is_local_host(to) || is_local_host(from))
}

pub fn parse_content_type(v: &str) -> (Option<String>, Option<String>) {
    let mut parts = v.split(';');
    let media = parts
        .next()
        .map(|m| m.trim().to_ascii_lowercase())
        .filter(|m| !m.is_empty());
    let charset = parts.find_map(|p| {
        let (k, v) = p.split_once('=')?;
        (k.trim().eq_ignore_ascii_case("charset"))
            .then(|| v.trim().trim_matches(['"', '\'']).to_string())
    });
    (media, charset)
}

pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    let head = &bytes[..bytes.len().min(512)];
    if super::is_pdf(head) {
        return Some("application/pdf");
    }
    if let Some(ext) = super::image_magic(head) {
        return Some(match ext {
            "png" => "image/png",
            "jpg" => "image/jpeg",
            "gif" => "image/gif",
            _ => "image/webp",
        });
    }
    let text = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    let first = text.iter().find(|b| !b.is_ascii_whitespace());
    (first == Some(&b'<')).then_some("text/html")
}

fn meta_charset(bytes: &[u8]) -> Option<String> {
    let head = &bytes[..bytes.len().min(4096)];
    let lower: Vec<u8> = head.iter().map(u8::to_ascii_lowercase).collect();
    let mut from = 0;
    while let Some(i) = find(&lower[from..], b"<meta") {
        let start = from + i;
        let end = find(&lower[start..], b">").map_or(lower.len(), |e| start + e);
        let tag = &lower[start..end];
        if let Some(c) = find(tag, b"charset") {
            let rest = &tag[c + 7..];
            let rest = rest.trim_ascii_start();
            if let Some(rest) = rest.strip_prefix(b"=") {
                let rest = rest.trim_ascii_start();
                let rest = rest.strip_prefix(b"\"").unwrap_or(rest);
                let rest = rest.strip_prefix(b"'").unwrap_or(rest);
                let label: Vec<u8> = rest
                    .iter()
                    .take_while(|b| b.is_ascii_alphanumeric() || b"-_:.".contains(b))
                    .copied()
                    .collect();
                if !label.is_empty() {
                    return String::from_utf8(label).ok();
                }
            }
        }
        from = end.max(start + 1);
    }
    None
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

pub fn decode(bytes: &[u8], header: Option<&str>, html: bool) -> String {
    if let Some((enc, bom)) = Encoding::for_bom(bytes) {
        return enc
            .decode_without_bom_handling(&bytes[bom..])
            .0
            .into_owned();
    }
    let label = |l: &str| Encoding::for_label(l.trim().as_bytes());
    let enc = header
        .and_then(label)
        .or_else(|| {
            html.then(|| meta_charset(bytes))
                .flatten()
                .and_then(|l| label(&l))
                .map(|e| {
                    if e == encoding_rs::UTF_16LE || e == encoding_rs::UTF_16BE {
                        encoding_rs::UTF_8
                    } else {
                        e
                    }
                })
        })
        .unwrap_or(encoding_rs::UTF_8);
    enc.decode_without_bom_handling(bytes).0.into_owned()
}

pub struct HttpFetch {
    client: reqwest::blocking::Client,
    limits: Limits,
    pub bytes_read: AtomicU64,
}

pub fn user_agent() -> String {
    format!("kalem/{} (web clip)", env!("CARGO_PKG_VERSION"))
}

impl HttpFetch {
    pub fn new(limits: Limits, proxy: bool) -> Result<HttpFetch, Fail> {
        install_crypto_provider();
        let max = limits.redirects;
        let policy = redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() > max {
                return attempt.error("too many redirects");
            }
            let from = attempt.previous().first().cloned();
            match from {
                Some(from) if !redirect_allowed(&from, attempt.url()) => {
                    attempt.error("redirect refused")
                }
                _ => attempt.follow(),
            }
        });
        let builder = reqwest::blocking::Client::builder()
            .user_agent(user_agent())
            .redirect(policy)
            .connect_timeout(limits.connect)
            .timeout(limits.total)
            .referer(false);
        #[cfg(target_os = "android")]
        let builder = builder.tls_backend_preconfigured(crate::mobile::tls_config());
        let b = if proxy { builder } else { builder.no_proxy() };
        let client = b
            .build()
            .map_err(|e| Fail::with(ClipFailure::Tls, e.to_string()))?;
        Ok(HttpFetch {
            client,
            limits,
            bytes_read: AtomicU64::new(0),
        })
    }

    fn cap(&self, want: Want, media: Option<&str>) -> Result<u64, Fail> {
        let l = &self.limits;
        if want == Want::Picture {
            return Ok(l.picture);
        }
        match media {
            None => Ok(l.file),
            Some("text/html" | "application/xhtml+xml" | "text/plain") => Ok(l.html),
            Some("application/pdf" | "image/png" | "image/jpeg" | "image/gif" | "image/webp") => {
                Ok(l.file)
            }
            Some(other) => Err(Fail::with(ClipFailure::Unsupported, other)),
        }
    }
}

impl Fetch for HttpFetch {
    fn limits(&self) -> &Limits {
        &self.limits
    }

    fn get(&self, url: &Url, want: Want, cancel: &AtomicBool) -> Result<Response, Fail> {
        let total = match want {
            Want::Page => self.limits.total,
            Want::Picture => self.limits.picture_total,
        };
        let deadline = Instant::now() + total;
        let mut resp = self
            .client
            .get(url.clone())
            .timeout(total)
            .send()
            .map_err(|e| map_error(&e))?;
        let status = resp.status();
        if status.is_redirection() {
            return Err(Fail::with(
                ClipFailure::Redirect,
                status.as_u16().to_string(),
            ));
        }
        if status.as_u16() >= 400 {
            return Err(Fail::with(ClipFailure::Http, status.as_u16().to_string()));
        }
        let final_url = resp.url().clone();
        let (media, charset) = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(parse_content_type)
            .unwrap_or((None, None));
        let cap = self.cap(want, media.as_deref())?;
        if resp.content_length().is_some_and(|n| n > cap) {
            return Err(Fail::new(ClipFailure::TooLarge));
        }
        let mut bytes = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(Fail::new(ClipFailure::Cancelled));
            }
            if Instant::now() > deadline {
                return Err(Fail::new(ClipFailure::Timeout));
            }
            let n = match resp.read(&mut buf) {
                Ok(n) => n,
                Err(e) => return Err(map_io(&e)),
            };
            if n == 0 {
                break;
            }
            self.bytes_read.fetch_add(n as u64, Ordering::SeqCst);
            bytes.extend_from_slice(&buf[..n]);
            if bytes.len() as u64 > cap {
                return Err(Fail::new(ClipFailure::TooLarge));
            }
        }
        Ok(Response {
            url: final_url,
            media,
            charset,
            bytes,
        })
    }
}

fn map_error(e: &reqwest::Error) -> Fail {
    if e.is_timeout() {
        return Fail::new(ClipFailure::Timeout);
    }
    if is_tls(e) {
        return Fail::with(ClipFailure::Tls, chain(e));
    }
    if e.is_redirect() {
        return Fail::with(ClipFailure::Redirect, chain(e));
    }
    if e.is_builder() {
        return Fail::new(ClipFailure::BadUrl);
    }
    Fail::with(ClipFailure::Offline, chain(e))
}

fn map_io(e: &std::io::Error) -> Fail {
    let mut src: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(s) = src {
        if let Some(r) = s.downcast_ref::<reqwest::Error>() {
            return map_error(r);
        }
        if let Some(io) = s.downcast_ref::<std::io::Error>()
            && io.kind() == std::io::ErrorKind::TimedOut
        {
            return Fail::new(ClipFailure::Timeout);
        }
        src = s.source();
    }
    Fail::with(ClipFailure::Offline, e.to_string())
}

fn is_tls(e: &(dyn std::error::Error + 'static)) -> bool {
    let mut src = e.source();
    while let Some(s) = src {
        if s.downcast_ref::<rustls::Error>().is_some() {
            return true;
        }
        if let Some(io) = s.downcast_ref::<std::io::Error>()
            && io
                .get_ref()
                .is_some_and(|inner| inner.downcast_ref::<rustls::Error>().is_some())
        {
            return true;
        }
        let m = s.to_string().to_ascii_lowercase();
        if m.contains("certificate") || m.contains("handshake") {
            return true;
        }
        src = s.source();
    }
    false
}

fn chain(e: &(dyn std::error::Error + 'static)) -> String {
    let mut out = e.to_string();
    let mut src = e.source();
    while let Some(s) = src {
        out.push_str(": ");
        out.push_str(&s.to_string());
        src = s.source();
    }
    out
}

pub fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => local_v4(v4),
        IpAddr::V6(v6) => local_v6(v6),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_types() {
        assert_eq!(
            parse_content_type("Text/HTML; Charset=\"ISO-8859-1\""),
            (Some("text/html".into()), Some("ISO-8859-1".into()))
        );
        assert_eq!(parse_content_type(""), (None, None));
    }

    #[test]
    fn sniffing() {
        assert_eq!(sniff(b"%PDF-1.7"), Some("application/pdf"));
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\nxxxx"), Some("image/png"));
        assert_eq!(sniff(b"  \n<!doctype html>"), Some("text/html"));
        assert_eq!(sniff(b"plain"), None);
    }

    #[test]
    fn meta_charsets() {
        assert_eq!(
            meta_charset(b"<head><meta charset=\"windows-1252\">").as_deref(),
            Some("windows-1252")
        );
        assert_eq!(
            meta_charset(
                b"<META http-equiv=\"Content-Type\" content=\"text/html; charset=Shift_JIS\">"
            )
            .as_deref(),
            Some("shift_jis")
        );
        assert_eq!(meta_charset(b"<meta name=x>"), None);
    }

    #[test]
    fn urls() {
        assert!(parse_url(" https://example.org/a#frag ").is_ok_and(|u| u.fragment().is_none()));
        for bad in [
            "ftp://x",
            "not a url",
            "http://user:pw@host/",
            "file:///etc/passwd",
            "",
        ] {
            assert_eq!(
                parse_url(bad).unwrap_err().reason,
                ClipFailure::BadUrl,
                "{bad}"
            );
        }
    }
}
