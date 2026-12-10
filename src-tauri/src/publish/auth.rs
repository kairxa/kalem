#[cfg(not(target_os = "android"))]
use std::io::{Read, Write};
#[cfg(not(target_os = "android"))]
use std::net::TcpListener;
use std::path::Path;
use std::time::Duration;
#[cfg(not(target_os = "android"))]
use std::time::Instant;

#[cfg(not(target_os = "android"))]
use base64::Engine as _;
#[cfg(not(target_os = "android"))]
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use kalem_publish_client::errors::PublishApiError;
use kalem_publish_client::wire::AccountSnapshot;
#[cfg(not(target_os = "android"))]
use rand::Rng;
use zeroize::Zeroizing;

use super::http::PublishHttp;
use super::state::{self, LocalPublishAccount};
use crate::core::publish_model::{PublishAccountView, PublishAuthMode, PublishStudioHandoffResult};
#[cfg(not(target_os = "android"))]
use crate::net::browser::check_publish_connect;
use crate::net::browser::{check_studio_handoff, launch_browser};
use crate::net::secret_store::SecretStore;

pub(crate) const TOKEN_KEYCHAIN_USER: &str = "kp1-token";

pub(crate) fn load_token(store: &dyn SecretStore) -> Result<Option<Zeroizing<String>>, String> {
    store.get(TOKEN_KEYCHAIN_USER).map_err(|e| e.to_string())
}

pub(crate) fn store_token(
    store: &dyn SecretStore,
    token: &Zeroizing<String>,
) -> Result<(), String> {
    store
        .set(TOKEN_KEYCHAIN_USER, token.as_str())
        .map_err(|e| e.to_string())
}

pub(crate) fn delete_token(store: &dyn SecretStore) -> Result<(), String> {
    store.delete(TOKEN_KEYCHAIN_USER).map_err(|e| e.to_string())
}

pub(crate) fn exchange_assertion_and_store(
    http: &PublishHttp,
    store: &dyn SecretStore,
    app_data_dir: &Path,
    assertion: &Zeroizing<String>,
    code_verifier: Option<&Zeroizing<String>>,
    auth_mode: PublishAuthMode,
) -> Result<LocalPublishAccount, PublishApiError> {
    let exchanged = http.auth_exchange(assertion, code_verifier)?;
    store_token(store, &exchanged.token)
        .map_err(|e| PublishApiError::InvalidResponse(format!("keychain write failed: {e}")))?;
    let local = LocalPublishAccount {
        account_id: exchanged.account_id,
        device_id: exchanged.device_id,
        auth_mode,
        snapshot: exchanged.account,
    };
    state::write_account(app_data_dir, &local).map_err(|e| {
        PublishApiError::InvalidResponse(format!("account cache write failed: {e}"))
    })?;
    Ok(local)
}

pub(crate) fn sign_out_fail_closed(
    http: &PublishHttp,
    store: &dyn SecretStore,
    app_data_dir: &Path,
) -> Result<(), String> {
    if let Ok(Some(token)) = load_token(store) {
        let _ = http.auth_sign_out(&token);
    }
    state::delete_account(app_data_dir);
    delete_token(store)
}

pub(crate) fn request_studio_handoff_with_opener(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    studio_host: &str,
    opener: impl FnOnce(&str) -> Result<(), String>,
) -> Result<PublishStudioHandoffResult, PublishApiError> {
    let resp = http.auth_studio_code(token)?;
    if !check_studio_handoff(resp.url.as_str(), studio_host) {
        return Err(PublishApiError::InvalidResponse(
            "studio handoff URL failed strict host/path/query validation".to_string(),
        ));
    }
    opener(resp.url.as_str())
        .map_err(|e| PublishApiError::InvalidResponse(format!("browser launch failed: {e}")))?;
    Ok(PublishStudioHandoffResult {
        opened: true,
        studio_base_url: format!("https://{studio_host}"),
    })
}

pub(crate) fn request_studio_handoff(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    studio_host: &str,
) -> Result<PublishStudioHandoffResult, PublishApiError> {
    request_studio_handoff_with_opener(http, token, studio_host, launch_browser)
}

#[must_use]
pub(crate) fn account_to_view(
    local: &LocalPublishAccount,
    fresh: Option<&AccountSnapshot>,
) -> PublishAccountView {
    let snap = fresh.unwrap_or(&local.snapshot);
    PublishAccountView {
        account_id: snap.account_id.clone(),
        plan: snap.plan.clone(),
        paid_until: snap.paid_until,
        account_status: snap.account_status.clone(),
        sites_used: snap.usage.sites,
        sites_limit: snap.limits.max_sites,
        storage_bytes: snap.usage.bytes,
        storage_limit_bytes: snap.limits.max_storage_bytes,
        max_asset_bytes: snap.limits.max_asset_bytes,
        max_nodes_per_site: snap.limits.max_nodes_per_site,
        auth_mode: local.auth_mode,
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn browser_pkce_sign_in_with_opener(
    http: &PublishHttp,
    store: &dyn SecretStore,
    app_data_dir: &Path,
    connect_host: &str,
    timeout: Duration,
    opener: impl FnOnce(&str) -> Result<(), String>,
) -> Result<LocalPublishAccount, PublishApiError> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| PublishApiError::Network(format!("loopback bind failed: {e}")))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| PublishApiError::Network(format!("loopback config failed: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| PublishApiError::Network(e.to_string()))?
        .port();

    let state_nonce = random_b64url(32);
    let code_verifier = random_b64url_secret(32);
    let challenge = s256_challenge(code_verifier.as_str());

    let connect_url = format!(
        "https://{connect_host}/publish/connect?port={port}&state={state_nonce}&code_challenge={challenge}&code_challenge_method=S256"
    );
    if !check_publish_connect(&connect_url, connect_host) {
        return Err(PublishApiError::InvalidResponse(
            "invalid browser sign-in URL".to_string(),
        ));
    }
    opener(&connect_url)
        .map_err(|e| PublishApiError::InvalidResponse(format!("browser launch failed: {e}")))?;

    let assertion = wait_for_loopback_assertion(listener, &state_nonce, timeout)?;
    exchange_assertion_and_store(
        http,
        store,
        app_data_dir,
        &assertion,
        Some(&code_verifier),
        PublishAuthMode::BrowserPkce,
    )
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) fn browser_pkce_sign_in_with_opener(
    _http: &PublishHttp,
    _store: &dyn SecretStore,
    _app_data_dir: &Path,
    _connect_host: &str,
    _timeout: Duration,
    _opener: impl FnOnce(&str) -> Result<(), String>,
) -> Result<LocalPublishAccount, PublishApiError> {
    Err(PublishApiError::InvalidResponse(
        "Browser sign-in is currently available on desktop; sign in with your Kalem account on mobile."
            .to_string(),
    ))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn read_loopback_http_request(stream: &mut std::net::TcpStream) -> Option<Zeroizing<Vec<u8>>> {
    const MAX_REQ: usize = 8192;
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Zeroizing::new(Vec::with_capacity(1024));
    let mut chunk = Zeroizing::new([0u8; 1024]);
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    while buf.len() < MAX_REQ {
        let to_read = (MAX_REQ - buf.len()).min(chunk.len());
        match stream.read(&mut chunk[..to_read]) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if header_end.is_none()
                    && let Some(pos) = find_header_end(&buf)
                {
                    header_end = Some(pos);
                    content_length = parse_content_length(&buf[..pos]).min(MAX_REQ - pos);
                }
                if let Some(end) = header_end
                    && buf.len() >= end.saturating_add(content_length)
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    (!buf.is_empty()).then_some(buf)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
        .or_else(|| buf.windows(2).position(|w| w == b"\n\n").map(|i| i + 2))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn parse_content_length(header_bytes: &[u8]) -> usize {
    let text = std::str::from_utf8(header_bytes).unwrap_or("");
    for line in text.lines() {
        if let Some((name, val)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
            && let Ok(len) = val.trim().parse::<usize>()
        {
            return len;
        }
    }
    0
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn wait_for_loopback_assertion(
    listener: TcpListener,
    expected_state: &str,
    timeout: Duration,
) -> Result<Zeroizing<String>, PublishApiError> {
    let deadline = Instant::now() + timeout;
    loop {
        if Instant::now() >= deadline {
            return Err(PublishApiError::Timeout);
        }
        match listener.accept() {
            Ok((mut stream, _addr)) => {
                let Some(buf) = read_loopback_http_request(&mut stream) else {
                    continue;
                };
                let req_str = std::str::from_utf8(&buf).unwrap_or("");
                let first_line = req_str.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let target = parts.next().unwrap_or("");
                let maybe_assertion = match method {
                    "POST" if target == "/callback" => {
                        let body = find_header_end(&buf).map(|end| &buf[end..]).unwrap_or(&[]);
                        parse_callback_pairs(body, expected_state)
                    }
                    "GET" => target
                        .strip_prefix("/callback?")
                        .and_then(|q| parse_callback_pairs(q.as_bytes(), expected_state)),
                    _ => None,
                };
                if let Some(assertion) = maybe_assertion {
                    let resp = "HTTP/1.1 303 See Other\r\nLocation: /done\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                    drop(stream);
                    spawn_done_page_responder(listener);
                    return Ok(assertion);
                }
                let bad = "HTTP/1.1 400 Bad Request\r\nCache-Control: no-store\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(bad.as_bytes());
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(PublishApiError::Network(e.to_string())),
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn spawn_done_page_responder(listener: TcpListener) {
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                    let mut buf = [0u8; 1024];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        continue;
                    }
                    let body = "<!doctype html><html><body><p>Signed in to Kalem Publish. You can close this tab.</p></body></html>";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(_) => break,
            }
        }
    });
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn parse_callback_pairs(encoded: &[u8], expected_state: &str) -> Option<Zeroizing<String>> {
    let mut got_state: Option<String> = None;
    let mut got_assertion: Option<Zeroizing<String>> = None;
    for (k, v) in url::form_urlencoded::parse(encoded) {
        if k == "state" {
            got_state = Some(v.into_owned());
        } else if k == "assertion" {
            got_assertion = Some(Zeroizing::new(v.into_owned()));
        }
    }
    let st = got_state?;
    if !constant_time_eq(st.as_bytes(), expected_state.as_bytes()) {
        return None;
    }
    let assertion = got_assertion?;
    (!assertion.is_empty()).then_some(assertion)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn random_b64url(num_bytes: usize) -> String {
    let mut buf = Zeroizing::new(vec![0u8; num_bytes]);
    rand::rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf.as_slice())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn random_b64url_secret(num_bytes: usize) -> Zeroizing<String> {
    let mut buf = Zeroizing::new(vec![0u8; num_bytes]);
    rand::rng().fill_bytes(&mut buf);
    Zeroizing::new(URL_SAFE_NO_PAD.encode(buf.as_slice()))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn s256_challenge(verifier: &str) -> String {
    let hex = kalem_publish_client::sha256_hex(verifier.as_bytes());
    let mut raw = Vec::with_capacity(32);
    for chunk in hex.as_bytes().as_chunks::<2>().0 {
        let s = std::str::from_utf8(chunk).unwrap_or("00");
        raw.push(u8::from_str_radix(s, 16).unwrap_or(0));
    }
    URL_SAFE_NO_PAD.encode(raw)
}
