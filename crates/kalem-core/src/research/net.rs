use std::collections::HashSet;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use encoding_rs::Encoding;
use reqwest::Url;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::CONTENT_TYPE;
use reqwest::redirect;

use crate::model::ClipFailure;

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

fn normalize_host(host: &str) -> String {
    host.trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

pub fn is_local_host(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    match bare.parse::<IpAddr>() {
        Ok(ip) => is_local_ip(ip),
        Err(_) => {
            let d = normalize_host(bare);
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

fn blocked_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    local_v4(ip)
        || a == 0
        || ip.is_multicast()
        || (a == 192 && b == 0 && (c == 0 || c == 2))
        || (a == 192 && b == 88 && c == 99)
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
        || a >= 240
}

fn blocked_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return blocked_v4(v4);
    }
    let s = ip.segments();
    let v4_tail = || Ipv4Addr::from(((s[6] as u32) << 16) | (s[7] as u32));
    if s[0..6] == [0; 6] {
        return true;
    }
    if s[0..4] == [0; 4] && s[4] == 0xffff && s[5] == 0 {
        return blocked_v4(v4_tail());
    }
    if s[0] == 0x0064 && s[1] == 0xff9b && s[2..6] == [0; 4] {
        return blocked_v4(v4_tail());
    }
    if s[0] == 0x2002 {
        return blocked_v4(Ipv4Addr::from(((s[1] as u32) << 16) | (s[2] as u32)));
    }
    local_v6(ip)
        || ip.is_multicast()
        || (s[0] == 0x0100 && s[1] == 0 && s[2] == 0 && s[3] == 0)
        || (s[0] == 0x2001 && (s[1] == 0x0db8 || s[1] == 0x0000))
        || (s[0] & 0xffc0) == 0xfec0
}

pub fn is_blocked_resolved_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => blocked_v4(v4),
        IpAddr::V6(v6) => blocked_v6(v6),
    }
}

fn literal_ip_blocked(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            blocked_v4(v4) || (a == 198 && (18..=19).contains(&b))
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            blocked_v6(v6) || (s[0] == 0x0064 && s[1] == 0xff9b && s[2] == 0x0001)
        }
    }
}

fn to_target_blocked(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    match bare.parse::<IpAddr>() {
        Ok(ip) => literal_ip_blocked(ip),
        Err(_) => {
            let d = normalize_host(bare);
            d == "localhost" || d.ends_with(".localhost")
        }
    }
}

pub fn redirect_allowed(from: &Url, to: &Url) -> bool {
    matches!(to.scheme(), "http" | "https")
        && to.host().is_some()
        && (!to_target_blocked(to) || is_local_host(from))
}

pub fn redirect_chain_allowed(previous: &[Url], to: &Url) -> bool {
    if previous.is_empty() {
        return matches!(to.scheme(), "http" | "https") && to.host().is_some();
    }
    let all_local = previous.iter().all(is_local_host);
    matches!(to.scheme(), "http" | "https")
        && to.host().is_some()
        && (!to_target_blocked(to) || all_local)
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

#[derive(Debug)]
struct BlockedLocalIp(String);

impl std::fmt::Display for BlockedLocalIp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "blocked private or non-global address for {}", self.0)
    }
}

impl std::error::Error for BlockedLocalIp {}

type LookupFn = dyn Fn(&str) -> std::io::Result<Vec<SocketAddr>> + Send + Sync;
type BlockedFn = dyn Fn(IpAddr) -> bool + Send + Sync;

#[derive(Clone)]
struct SafeResolver {
    checked_hosts: Option<Arc<Mutex<HashSet<String>>>>,
    lookup: Arc<LookupFn>,
    blocked: Arc<BlockedFn>,
}

impl SafeResolver {
    fn system(checked_hosts: Option<Arc<Mutex<HashSet<String>>>>) -> Self {
        SafeResolver {
            checked_hosts,
            lookup: Arc::new(|host: &str| (host, 0u16).to_socket_addrs().map(Iterator::collect)),
            blocked: Arc::new(is_blocked_resolved_ip),
        }
    }

    fn should_check(&self, host: &str) -> bool {
        match &self.checked_hosts {
            None => true,
            Some(set) => set.lock().unwrap_or_else(|e| e.into_inner()).contains(host),
        }
    }
}

impl Resolve for SafeResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let raw = name.as_str().to_string();
        let key = normalize_host(&raw);
        let check = self.should_check(&key);
        let lookup = self.lookup.clone();
        let blocked = self.blocked.clone();
        Box::pin(async move {
            let addrs = tokio::task::spawn_blocking(move || lookup(&raw))
                .await
                .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) })?
                .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) })?;
            if check {
                if addrs.is_empty() {
                    let err: Box<dyn std::error::Error + Send + Sync> = Box::new(
                        std::io::Error::new(std::io::ErrorKind::NotFound, "no addresses resolved"),
                    );
                    return Err(err);
                }
                if addrs.iter().any(|addr| blocked(addr.ip())) {
                    let err: Box<dyn std::error::Error + Send + Sync> =
                        Box::new(BlockedLocalIp(key));
                    return Err(err);
                }
            }
            let iter: Addrs = Box::new(addrs.into_iter());
            Ok(iter)
        })
    }
}

fn record_host(checked_hosts: &Option<Arc<Mutex<HashSet<String>>>>, url: &Url) {
    if let (Some(set), Some(host)) = (checked_hosts, url.host_str()) {
        set.lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(normalize_host(host));
    }
}

pub struct HttpFetch {
    client: reqwest::blocking::Client,
    local_client: OnceLock<std::result::Result<reqwest::blocking::Client, Fail>>,
    checked_hosts: Option<Arc<Mutex<HashSet<String>>>>,
    proxy: bool,
    limits: Limits,
    pub bytes_read: AtomicU64,
}

pub fn user_agent() -> String {
    format!("kalem/{} (web clip)", env!("CARGO_PKG_VERSION"))
}

fn build_client(
    limits: &Limits,
    proxy: bool,
    checked_hosts: Option<Arc<Mutex<HashSet<String>>>>,
    resolver: Option<SafeResolver>,
) -> std::result::Result<reqwest::blocking::Client, Fail> {
    install_crypto_provider();
    let max = limits.redirects;
    let policy = redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() > max {
            return attempt.error("too many redirects");
        }
        if !attempt.previous().is_empty()
            && !redirect_chain_allowed(attempt.previous(), attempt.url())
        {
            return attempt.error("redirect refused");
        }
        record_host(&checked_hosts, attempt.url());
        attempt.follow()
    });
    let builder = reqwest::blocking::Client::builder()
        .user_agent(user_agent())
        .redirect(policy)
        .connect_timeout(limits.connect)
        .timeout(limits.total)
        .referer(false);
    let builder = match resolver {
        Some(r) => builder.dns_resolver(Arc::new(r)),
        None => builder,
    };
    #[cfg(target_os = "android")]
    let builder = builder.tls_backend_preconfigured(crate::platform::tls_config());
    let b = if proxy { builder } else { builder.no_proxy() };
    b.build()
        .map_err(|e| Fail::with(ClipFailure::Tls, e.to_string()))
}

impl HttpFetch {
    pub fn new(limits: Limits, proxy: bool) -> Result<HttpFetch, Fail> {
        let checked_hosts = proxy.then(|| Arc::new(Mutex::new(HashSet::new())));
        let resolver = SafeResolver::system(checked_hosts.clone());
        let client = build_client(&limits, proxy, checked_hosts.clone(), Some(resolver))?;
        Ok(HttpFetch {
            client,
            local_client: OnceLock::new(),
            checked_hosts,
            proxy,
            limits,
            bytes_read: AtomicU64::new(0),
        })
    }

    #[cfg(test)]
    pub(crate) fn with_test_resolver(
        limits: Limits,
        proxy: bool,
        lookup: Arc<LookupFn>,
        blocked: Arc<BlockedFn>,
    ) -> Result<HttpFetch, Fail> {
        let checked_hosts = proxy.then(|| Arc::new(Mutex::new(HashSet::new())));
        let resolver = SafeResolver {
            checked_hosts: checked_hosts.clone(),
            lookup,
            blocked,
        };
        let client = build_client(&limits, proxy, checked_hosts.clone(), Some(resolver))?;
        Ok(HttpFetch {
            client,
            local_client: OnceLock::new(),
            checked_hosts,
            proxy,
            limits,
            bytes_read: AtomicU64::new(0),
        })
    }

    fn client_for(&self, url: &Url) -> Result<&reqwest::blocking::Client, Fail> {
        if is_local_host(url) {
            return self
                .local_client
                .get_or_init(|| build_client(&self.limits, self.proxy, None, None))
                .as_ref()
                .map_err(Clone::clone);
        }
        record_host(&self.checked_hosts, url);
        Ok(&self.client)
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
        let client = self.client_for(url)?;
        let mut resp = client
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

fn blocked_local_ip<'a>(e: &'a (dyn std::error::Error + 'static)) -> Option<&'a BlockedLocalIp> {
    let mut src: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(s) = src {
        if let Some(b) = s.downcast_ref::<BlockedLocalIp>() {
            return Some(b);
        }
        src = s.source();
    }
    None
}

fn map_error(e: &reqwest::Error) -> Fail {
    if e.is_timeout() {
        return Fail::new(ClipFailure::Timeout);
    }
    if let Some(b) = blocked_local_ip(e) {
        return Fail::with(ClipFailure::Redirect, b.to_string());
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

    #[test]
    fn blocked_resolved_ip_ranges() {
        for blocked in [
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "192.0.0.1",
            "192.0.2.1",
            "192.88.99.1",
            "192.168.1.1",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::127.0.0.1",
            "::ffff:127.0.0.1",
            "::ffff:0:10.0.0.1",
            "64:ff9b::127.0.0.1",
            "64:ff9b::169.254.169.254",
            "100::1",
            "2001:db8::1",
            "2001::1",
            "2002:7f00:0001::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "fec0::1",
            "ff02::1",
        ] {
            let ip: IpAddr = blocked.parse().unwrap();
            assert!(is_blocked_resolved_ip(ip), "{blocked} must be blocked");
        }
        for allowed in [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.216.34",
            "100.128.0.1",
            "172.32.0.1",
            "198.18.0.1",
            "2606:2800:220:1:248:1893:25c8:1946",
            "64:ff9b::93.184.216.34",
            "64:ff9b:1::1",
            "2002:5db8:d822::1",
        ] {
            let ip: IpAddr = allowed.parse().unwrap();
            assert!(!is_blocked_resolved_ip(ip), "{allowed} must be allowed");
        }
    }

    #[test]
    fn safe_resolver_blocks_local_dual_record_and_rebinding() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let make = |addrs: Vec<Vec<SocketAddr>>, checked: Option<Arc<Mutex<HashSet<String>>>>| {
            let seq = Arc::new(Mutex::new(addrs.into_iter()));
            SafeResolver {
                checked_hosts: checked,
                lookup: Arc::new(move |_| Ok(seq.lock().unwrap().next().unwrap_or_default())),
                blocked: Arc::new(is_blocked_resolved_ip),
            }
        };
        let pub_addr: SocketAddr = "93.184.216.34:0".parse().unwrap();
        let loop_addr: SocketAddr = "127.0.0.1:0".parse().unwrap();
        let meta_addr: SocketAddr = "169.254.169.254:0".parse().unwrap();
        let v6_loop: SocketAddr = "[::ffff:127.0.0.1]:0".parse().unwrap();

        rt.block_on(async {
            let r = make(vec![vec![pub_addr]], None);
            let out: Vec<_> = r
                .resolve("example.org".parse().unwrap())
                .await
                .unwrap()
                .collect();
            assert_eq!(out, vec![pub_addr]);

            let r = make(vec![vec![loop_addr]], None);
            let err = r
                .resolve("127.0.0.1.nip.io".parse().unwrap())
                .await
                .err()
                .unwrap();
            assert!(err.downcast_ref::<BlockedLocalIp>().is_some());

            let r = make(vec![vec![pub_addr, meta_addr]], None);
            let err = r
                .resolve("dual.example".parse().unwrap())
                .await
                .err()
                .unwrap();
            assert!(err.downcast_ref::<BlockedLocalIp>().is_some());

            let r = make(vec![vec![v6_loop]], None);
            let err = r
                .resolve("v6.example".parse().unwrap())
                .await
                .err()
                .unwrap();
            assert!(err.downcast_ref::<BlockedLocalIp>().is_some());

            let r = make(vec![vec![pub_addr], vec![loop_addr]], None);
            assert!(r.resolve("rebind.example".parse().unwrap()).await.is_ok());
            let err = r
                .resolve("rebind.example".parse().unwrap())
                .await
                .err()
                .unwrap();
            assert!(err.downcast_ref::<BlockedLocalIp>().is_some());

            let r = make(vec![vec![]], None);
            let err = r
                .resolve("empty.example".parse().unwrap())
                .await
                .err()
                .unwrap();
            assert!(err.downcast_ref::<BlockedLocalIp>().is_none());

            let checked = Arc::new(Mutex::new(HashSet::new()));
            let r = make(
                vec![vec![loop_addr], vec![loop_addr]],
                Some(checked.clone()),
            );
            assert!(r.resolve("proxy.lan".parse().unwrap()).await.is_ok());
            record_host(
                &Some(checked.clone()),
                &Url::parse("http://Target.Example/").unwrap(),
            );
            record_host(
                &Some(checked.clone()),
                &Url::parse("http://other.example/").unwrap(),
            );
            assert!(checked.lock().unwrap().contains("target.example"));
            assert!(checked.lock().unwrap().contains("other.example"));
            let err = r
                .resolve("target.example".parse().unwrap())
                .await
                .err()
                .unwrap();
            assert!(err.downcast_ref::<BlockedLocalIp>().is_some());
        });
    }

    #[test]
    fn safe_resolver_preserves_trailing_dot_and_handles_overlapping_lookups() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_c = seen.clone();
        let r = SafeResolver {
            checked_hosts: None,
            lookup: Arc::new(move |raw| {
                seen_c.lock().unwrap().push(raw.to_string());
                Ok(vec!["93.184.216.34:0".parse().unwrap()])
            }),
            blocked: Arc::new(is_blocked_resolved_ip),
        };
        rt.block_on(async {
            let _ = r.resolve("example.org.".parse().unwrap()).await.unwrap();
        });
        assert_eq!(*seen.lock().unwrap(), vec!["example.org."]);

        let checked = Arc::new(Mutex::new(HashSet::new()));
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let b_c = barrier.clone();
        let pub_addr: SocketAddr = "93.184.216.34:0".parse().unwrap();
        let loop_addr: SocketAddr = "127.0.0.1:0".parse().unwrap();
        let r = SafeResolver {
            checked_hosts: Some(checked.clone()),
            lookup: Arc::new(move |raw| {
                b_c.wait();
                Ok(vec![if raw == "first.example" {
                    pub_addr
                } else {
                    loop_addr
                }])
            }),
            blocked: Arc::new(is_blocked_resolved_ip),
        };
        record_host(
            &Some(checked.clone()),
            &Url::parse("http://first.example/").unwrap(),
        );
        record_host(
            &Some(checked.clone()),
            &Url::parse("http://second.example/").unwrap(),
        );
        let r1 = r.clone();
        let t1 = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(r1.resolve("first.example".parse().unwrap()))
                .is_ok()
        });
        let r2 = r.clone();
        let t2 = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(r2.resolve("second.example".parse().unwrap()))
                .err()
                .is_some_and(|e| e.downcast_ref::<BlockedLocalIp>().is_some())
        });
        assert!(t1.join().unwrap());
        assert!(t2.join().unwrap());
        let set = checked.lock().unwrap();
        assert!(set.contains("first.example"));
        assert!(set.contains("second.example"));
    }

    #[test]
    fn blocked_local_ip_precedes_tls_matching() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        drop(server);
        let fetch = HttpFetch::with_test_resolver(
            Limits::default(),
            false,
            Arc::new(|_| Ok(vec!["127.0.0.1:0".parse().unwrap()])),
            Arc::new(|_| true),
        )
        .unwrap();
        let url = Url::parse(&format!("http://handshake.example:{port}/")).unwrap();
        let err = fetch
            .get(&url, Want::Page, &AtomicBool::new(false))
            .unwrap_err();
        assert_eq!(err.reason, ClipFailure::Redirect);
    }
}
