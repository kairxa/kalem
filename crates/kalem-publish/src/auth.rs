#[cfg(not(target_os = "android"))]
use std::io::{Read, Write};
#[cfg(not(target_os = "android"))]
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
#[cfg(not(target_os = "android"))]
use std::time::Instant;

#[cfg(not(target_os = "android"))]
use base64::Engine as _;
#[cfg(not(target_os = "android"))]
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use kalem_publish_client::errors::PublishApiError;
use kalem_publish_client::wire::{AccountSnapshot, AuthExchangeResponse};
#[cfg(not(target_os = "android"))]
use rand::Rng;
use zeroize::Zeroizing;

use super::http::PublishHttp;
use super::state::{self, LocalPublishAccount};
#[cfg(not(target_os = "android"))]
use crate::browser::check_publish_connect;
use crate::browser::check_studio_handoff;
use kalem_core::publish_model::{PublishAccountView, PublishAuthMode, PublishStudioHandoffResult};
use kalem_net::browser::launch_browser;
use kalem_net::secret_store::SecretStore;

pub const TOKEN_KEYCHAIN_USER: &str = "kp1-token";

static AUTH_STORE_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
static AUTH_GEN: AtomicU64 = AtomicU64::new(0);

#[must_use]
pub fn auth_generation() -> u64 {
    AUTH_GEN.load(Ordering::SeqCst)
}

pub fn load_token(store: &dyn SecretStore) -> Result<Option<Zeroizing<String>>, String> {
    store.get(TOKEN_KEYCHAIN_USER).map_err(|e| e.to_string())
}

pub fn store_token(store: &dyn SecretStore, token: &Zeroizing<String>) -> Result<(), String> {
    store
        .set(TOKEN_KEYCHAIN_USER, token.as_str())
        .map_err(|e| e.to_string())
}

pub fn delete_token(store: &dyn SecretStore) -> Result<(), String> {
    store.delete(TOKEN_KEYCHAIN_USER).map_err(|e| e.to_string())
}

pub struct AuthorizedSession {
    pub token: Zeroizing<String>,
    pub account: LocalPublishAccount,
}

pub enum SessionState {
    SignedOut,
    SyncUnavailable,
    KeychainError(String),
    CorruptAccount(String),
    Retired {
        revoked_token: Option<Zeroizing<String>>,
    },
    Active(Box<AuthorizedSession>),
}

#[must_use]
pub fn token_fingerprint(token: &Zeroizing<String>) -> String {
    kalem_publish_client::sha256_hex(token.as_bytes())
}

pub fn inspect_and_reconcile_session(
    store: &dyn SecretStore,
    app_data_dir: &Path,
    current_sync_account: impl FnOnce() -> Option<Option<String>>,
    bypass_sync_check: bool,
) -> SessionState {
    let _guard = AUTH_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let token = match load_token(store) {
        Ok(Some(tok)) => tok,
        Ok(None) => return SessionState::SignedOut,
        Err(e) => return SessionState::KeychainError(e),
    };
    let local = match state::read_account(app_data_dir) {
        Ok(Some(acct)) => acct,
        Ok(None) => return SessionState::SignedOut,
        Err(e) => return SessionState::CorruptAccount(e.to_string()),
    };
    if let Some(expected_fp) = local.token_sha256.as_deref()
        && !constant_time_eq(expected_fp.as_bytes(), token_fingerprint(&token).as_bytes())
    {
        return SessionState::SignedOut;
    }
    if !bypass_sync_check && local.auth_mode == PublishAuthMode::SyncLinked {
        match current_sync_account() {
            None => return SessionState::SyncUnavailable,
            Some(sync_acct) if sync_acct.as_deref() != Some(local.account_id.as_str()) => {
                AUTH_GEN.fetch_add(1, Ordering::SeqCst);
                state::delete_account(app_data_dir);
                if let Err(e) = delete_token(store) {
                    kalem_core::log(&format!(
                        "publish: failed to delete retired keychain token: {e}"
                    ));
                }
                return SessionState::Retired {
                    revoked_token: Some(token),
                };
            }
            Some(_) => {}
        }
    }
    SessionState::Active(Box::new(AuthorizedSession {
        token,
        account: local,
    }))
}

pub fn store_exchanged_session_checked(
    store: &dyn SecretStore,
    app_data_dir: &Path,
    exchanged: &AuthExchangeResponse,
    auth_mode: PublishAuthMode,
    expected_gen: Option<u64>,
    verify_sync: impl FnOnce() -> bool,
) -> Result<Option<LocalPublishAccount>, PublishApiError> {
    if exchanged.account.account_id != exchanged.account_id {
        return Err(PublishApiError::InvalidResponse(
            "exchange account_id does not match nested account snapshot".to_string(),
        ));
    }
    let _guard = AUTH_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if expected_gen.is_some_and(|g| AUTH_GEN.load(Ordering::SeqCst) != g) || !verify_sync() {
        return Ok(None);
    }
    store_token(store, &exchanged.token)
        .map_err(|e| PublishApiError::InvalidResponse(format!("keychain write failed: {e}")))?;
    let local = LocalPublishAccount {
        account_id: exchanged.account_id.clone(),
        device_id: exchanged.device_id.clone(),
        auth_mode,
        token_sha256: Some(token_fingerprint(&exchanged.token)),
        snapshot: exchanged.account.clone(),
    };
    if let Err(e) = state::write_account(app_data_dir, &local) {
        state::delete_account(app_data_dir);
        let _ = delete_token(store);
        return Err(PublishApiError::InvalidResponse(format!(
            "account cache write failed: {e}"
        )));
    }
    Ok(Some(local))
}

pub fn store_exchanged_session_if_gen(
    store: &dyn SecretStore,
    app_data_dir: &Path,
    exchanged: &AuthExchangeResponse,
    auth_mode: PublishAuthMode,
    expected_gen: Option<u64>,
) -> Result<Option<LocalPublishAccount>, PublishApiError> {
    store_exchanged_session_checked(
        store,
        app_data_dir,
        exchanged,
        auth_mode,
        expected_gen,
        || true,
    )
}

pub fn exchange_assertion_and_store(
    http: &PublishHttp,
    store: &dyn SecretStore,
    app_data_dir: &Path,
    assertion: &Zeroizing<String>,
    code_verifier: Option<&Zeroizing<String>>,
    auth_mode: PublishAuthMode,
) -> Result<LocalPublishAccount, PublishApiError> {
    let exchanged = http.auth_exchange(assertion, code_verifier)?;
    store_exchanged_session_if_gen(store, app_data_dir, &exchanged, auth_mode, None)?
        .ok_or_else(|| PublishApiError::InvalidResponse("auth session changed".to_string()))
}

pub fn take_and_clear_local_session(
    store: &dyn SecretStore,
    app_data_dir: &Path,
) -> (Option<Zeroizing<String>>, Result<(), String>) {
    let _guard = AUTH_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    AUTH_GEN.fetch_add(1, Ordering::SeqCst);
    let token = load_token(store).ok().flatten();
    state::delete_account(app_data_dir);
    let del_res = delete_token(store);
    (token, del_res)
}

pub fn retire_sync_linked_session_if_account_matches(
    store: &dyn SecretStore,
    app_data_dir: &Path,
    retired_account_id: &str,
) -> (Option<Zeroizing<String>>, Result<(), String>) {
    let _guard = AUTH_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(Some(acct)) = state::read_account(app_data_dir)
        && (acct.auth_mode != PublishAuthMode::SyncLinked || acct.account_id != retired_account_id)
    {
        return (None, Ok(()));
    }
    AUTH_GEN.fetch_add(1, Ordering::SeqCst);
    let token = load_token(store).ok().flatten();
    state::delete_account(app_data_dir);
    let del_res = delete_token(store);
    (token, del_res)
}

pub fn sign_out_fail_closed(
    http: &PublishHttp,
    store: &dyn SecretStore,
    app_data_dir: &Path,
) -> Result<(), String> {
    let (token, del_res) = take_and_clear_local_session(store, app_data_dir);
    if let Some(tok) = token {
        let _ = http.auth_sign_out(&tok);
    }
    del_res
}

pub fn clear_local_session_if_token_matches(
    store: &dyn SecretStore,
    app_data_dir: &Path,
    failing_token: &Zeroizing<String>,
) -> bool {
    let _guard = AUTH_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let current = match load_token(store) {
        Ok(Some(tok)) => tok,
        _ => return false,
    };
    if !constant_time_eq(current.as_bytes(), failing_token.as_bytes()) {
        return false;
    }
    AUTH_GEN.fetch_add(1, Ordering::SeqCst);
    state::delete_account(app_data_dir);
    if let Err(e) = delete_token(store) {
        kalem_core::log(&format!(
            "publish: failed to clear revoked token from keychain: {e}"
        ));
    }
    true
}

pub fn refresh_account_or_clear(
    http: &PublishHttp,
    store: &dyn SecretStore,
    app_data_dir: &Path,
    token: &Zeroizing<String>,
    local: Option<LocalPublishAccount>,
) -> (Option<PublishAccountView>, bool) {
    match http.get_account(token) {
        Ok(fresh) => {
            let _guard = AUTH_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let still_matches = load_token(store)
                .ok()
                .flatten()
                .is_some_and(|cur| constant_time_eq(cur.as_bytes(), token.as_bytes()));
            if !still_matches {
                return (None, false);
            }
            let existing = match state::read_account(app_data_dir) {
                Ok(Some(acct)) => acct,
                _ => return (None, false),
            };
            if let Some(expected_fp) = existing.token_sha256.as_deref()
                && !constant_time_eq(expected_fp.as_bytes(), token_fingerprint(token).as_bytes())
            {
                return (None, false);
            }
            let mut acct = local.unwrap_or(existing);
            acct.token_sha256 = Some(token_fingerprint(token));
            acct.snapshot = fresh.clone();
            if let Err(e) = state::write_account(app_data_dir, &acct) {
                kalem_core::log(&format!(
                    "publish: failed to persist refreshed account cache: {e}"
                ));
            }
            (Some(account_to_view(&acct, Some(&fresh))), false)
        }
        Err(err) if err.is_unauthorized() => {
            let cleared = clear_local_session_if_token_matches(store, app_data_dir, token);
            (None, cleared)
        }
        Err(_) => (local.as_ref().map(|a| account_to_view(a, None)), false),
    }
}

#[must_use]
pub fn compare_semver_versions(a: &str, b: &str) -> Option<std::cmp::Ordering> {
    fn parse_num(part: &str) -> Option<u64> {
        if part.is_empty() || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse::<u64>().ok()
    }
    fn parse(raw: &str) -> Option<([u64; 3], Option<Vec<&str>>)> {
        let base_and_pre = raw.split_once('+').map_or(raw, |(left, _)| left);
        let (core, pre) = match base_and_pre.split_once('-') {
            Some((c, p)) if !p.is_empty() => {
                let ids: Vec<&str> = p.split('.').collect();
                for id in &ids {
                    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    {
                        return None;
                    }
                    if id.bytes().all(|b| b.is_ascii_digit()) && id.len() > 1 && id.starts_with('0')
                    {
                        return None;
                    }
                }
                (c, Some(ids))
            }
            Some(_) => return None,
            None => (base_and_pre, None),
        };
        let mut parts = core.split('.');
        let major = parse_num(parts.next()?)?;
        let minor = parse_num(parts.next()?)?;
        let patch = parse_num(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        Some(([major, minor, patch], pre))
    }
    let (ca, pa) = parse(a)?;
    let (cb, pb) = parse(b)?;
    let core_ord = ca.cmp(&cb);
    if core_ord != std::cmp::Ordering::Equal {
        return Some(core_ord);
    }
    match (pa, pb) {
        (None, None) => Some(std::cmp::Ordering::Equal),
        (None, Some(_)) => Some(std::cmp::Ordering::Greater),
        (Some(_), None) => Some(std::cmp::Ordering::Less),
        (Some(ia), Some(ib)) => {
            for (sa, sb) in ia.iter().zip(ib.iter()) {
                let a_num = sa.bytes().all(|b| b.is_ascii_digit());
                let b_num = sb.bytes().all(|b| b.is_ascii_digit());
                let ord = match (a_num, b_num) {
                    (true, true) => sa.len().cmp(&sb.len()).then_with(|| sa.cmp(sb)),
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    (false, false) => sa.cmp(sb),
                };
                if ord != std::cmp::Ordering::Equal {
                    return Some(ord);
                }
            }
            Some(ia.len().cmp(&ib.len()))
        }
    }
}

pub fn preflight_min_client_check(
    http: &PublishHttp,
    client_version: &str,
) -> Result<(), PublishApiError> {
    let meta = http.get_meta()?;
    if meta.blocked_clients.iter().any(|v| v == client_version) {
        return Err(PublishApiError::ClientTooOld {
            min_client: Some(meta.min_client),
        });
    }
    match compare_semver_versions(client_version, &meta.min_client) {
        Some(std::cmp::Ordering::Less) => Err(PublishApiError::ClientTooOld {
            min_client: Some(meta.min_client),
        }),
        Some(_) => Ok(()),
        None => Err(PublishApiError::InvalidResponse(
            "invalid server minClient version".to_string(),
        )),
    }
}

#[must_use]
pub fn map_sync_assertion_error(
    kind: kalem_core::error::ErrorKind,
    message: &str,
) -> (kalem_core::error::ErrorKind, &'static str) {
    let lower = message.to_lowercase();
    if lower.contains("sign in to sync first")
        || lower.contains("unauthorized")
        || lower.contains("sync_session_changed")
    {
        return (
            kalem_core::error::ErrorKind::Invalid,
            "sync_sign_in_required",
        );
    }
    if lower.contains("clienttooold")
        || lower.contains("client too old")
        || lower.contains("update kalem")
        || lower.contains("newer kalem")
    {
        return (kalem_core::error::ErrorKind::Invalid, "client_too_old");
    }
    if lower.contains("keychain") {
        return (kalem_core::error::ErrorKind::Io, "keychain_unavailable");
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return (kalem_core::error::ErrorKind::Io, "timeout");
    }
    if lower.contains("network") {
        return (kalem_core::error::ErrorKind::Io, "network");
    }
    if lower.contains("server is busy")
        || lower.contains("retry later")
        || lower.contains("unavailable")
        || lower.contains("503")
    {
        return (kalem_core::error::ErrorKind::Io, "unavailable");
    }
    let _ = kind;
    (kalem_core::error::ErrorKind::Io, "sync_unavailable")
}

pub fn request_studio_handoff_with_opener(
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

pub fn request_studio_handoff(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    studio_host: &str,
) -> Result<PublishStudioHandoffResult, PublishApiError> {
    request_studio_handoff_with_opener(http, token, studio_host, launch_browser)
}

#[must_use]
pub fn account_to_view(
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
pub fn browser_pkce_sign_in_with_opener(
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
pub fn browser_pkce_sign_in_with_opener(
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

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use kalem_core::Result as CoreResult;
    use kalem_core::error::ErrorKind;
    use kalem_net::secret_store::{SecretStore, keychain_err};
    use kalem_publish_client::errors::PublishApiError;
    use kalem_publish_client::wire::{AccountSnapshot, AuthExchangeResponse};

    use super::*;

    struct FlakySecretStore {
        values: Mutex<HashMap<String, String>>,
        fail_delete: bool,
    }

    impl FlakySecretStore {
        fn new(fail_delete: bool) -> Self {
            Self {
                values: Mutex::new(HashMap::new()),
                fail_delete,
            }
        }
    }

    impl SecretStore for FlakySecretStore {
        fn service(&self) -> &str {
            "kalem-publish-test"
        }

        fn get(&self, account: &str) -> CoreResult<Option<Zeroizing<String>>> {
            Ok(self
                .values
                .lock()
                .unwrap()
                .get(account)
                .cloned()
                .map(Zeroizing::new))
        }

        fn set(&self, account: &str, value: &str) -> CoreResult<()> {
            self.values
                .lock()
                .unwrap()
                .insert(account.to_string(), value.to_string());
            Ok(())
        }

        fn delete(&self, account: &str) -> CoreResult<()> {
            if self.fail_delete {
                return Err(keychain_err("delete", "keychain locked"));
            }
            self.values.lock().unwrap().remove(account);
            Ok(())
        }
    }

    fn sample_exchange(account_id: &str, token: &str) -> AuthExchangeResponse {
        let snap: AccountSnapshot = serde_json::from_str(&format!(
            r#"{{
                "accountId": "{account_id}",
                "plan": "free",
                "paidUntil": null,
                "accountStatus": "active",
                "limits": {{
                    "maxSites": 1,
                    "maxStorageBytes": 1000000,
                    "maxHeldBytes": 1000000,
                    "maxHtmlBytes": 100000,
                    "maxAssetBytes": 5000000,
                    "maxNodesPerSite": 100,
                    "maxAssetsPerSite": 100,
                    "maxPagesPerChapter": 100,
                    "maxPageBytes": 1000000,
                    "maxExtraPages": 10,
                    "maxCommitsPerDay": 20,
                    "maxPreflightsPerDay": 20,
                    "maxBlobPutsPerDay": 50,
                    "maxCustomDomainsPerSite": 0
                }},
                "usage": {{ "sites": 0, "bytes": 0, "held": 0 }}
            }}"#
        ))
        .unwrap();
        AuthExchangeResponse {
            account_id: account_id.to_string(),
            device_id: "dev_1".to_string(),
            token: Zeroizing::new(token.to_string()),
            account: snap,
        }
    }

    #[test]
    fn sync_assertion_error_mapping_covers_every_flow_failure() {
        assert_eq!(
            map_sync_assertion_error(ErrorKind::Invalid, "sign in to Sync first").1,
            "sync_sign_in_required"
        );
        assert_eq!(
            map_sync_assertion_error(ErrorKind::Busy, "sync stopped (Unauthorized)").1,
            "sync_sign_in_required"
        );
        assert_eq!(
            map_sync_assertion_error(ErrorKind::Busy, "sync stopped (ClientTooOld)").1,
            "client_too_old"
        );
        assert_eq!(
            map_sync_assertion_error(ErrorKind::Busy, "update Kalem").1,
            "client_too_old"
        );
        assert_eq!(
            map_sync_assertion_error(ErrorKind::Io, "the keychain would not answer").1,
            "keychain_unavailable"
        );
        assert_eq!(
            map_sync_assertion_error(ErrorKind::Io, "the request timed out").1,
            "timeout"
        );
        assert_eq!(
            map_sync_assertion_error(ErrorKind::Io, "the network failed").1,
            "network"
        );
        assert_eq!(
            map_sync_assertion_error(ErrorKind::Busy, "the server is busy; retry later").1,
            "unavailable"
        );
        assert_eq!(
            map_sync_assertion_error(ErrorKind::Busy, "Sync is not running in this window").1,
            "sync_unavailable"
        );
    }

    #[test]
    fn compare_semver_versions_enforces_strict_semver_and_large_numeric_ids() {
        assert_eq!(
            compare_semver_versions("0.1.0-beta.1", "0.1.0-beta.2"),
            Some(std::cmp::Ordering::Less)
        );
        assert_eq!(
            compare_semver_versions("0.1.0-beta.2", "0.1.0-beta.2"),
            Some(std::cmp::Ordering::Equal)
        );
        assert_eq!(
            compare_semver_versions("0.1.0", "0.1.0-beta.2"),
            Some(std::cmp::Ordering::Greater)
        );
        assert_eq!(
            compare_semver_versions(
                "0.1.0-alpha.9007199254740993",
                "0.1.0-alpha.9007199254740992"
            ),
            Some(std::cmp::Ordering::Greater)
        );
        assert_eq!(compare_semver_versions("0.1.0-01", "0.1.0-1"), None);
        assert_eq!(compare_semver_versions("01.0.0", "1.0.0"), None);
        assert_eq!(compare_semver_versions("0.1.0", "not-a-version"), None);
    }

    #[test]
    fn store_exchanged_session_rolls_back_token_on_cache_write_error_and_rejects_id_mismatch() {
        let store = FlakySecretStore::new(false);
        let dir = tempfile::tempdir().unwrap();
        let blocked_dir = dir.path().join("file-not-dir");
        std::fs::write(&blocked_dir, b"x").unwrap();

        let mut mismatch = sample_exchange("acc_a", "kp1_tok_a");
        mismatch.account.account_id = "acc_b".to_string();
        assert!(
            store_exchanged_session_if_gen(
                &store,
                dir.path(),
                &mismatch,
                PublishAuthMode::SyncLinked,
                None,
            )
            .is_err()
        );
        assert!(load_token(&store).unwrap().is_none());

        let ex = sample_exchange("acc_a", "kp1_tok_a");
        assert!(
            store_exchanged_session_if_gen(
                &store,
                &blocked_dir,
                &ex,
                PublishAuthMode::SyncLinked,
                None,
            )
            .is_err()
        );
        assert!(
            load_token(&store).unwrap().is_none(),
            "token must be rolled back when account cache write fails"
        );
    }

    #[test]
    fn inspect_and_reconcile_quarantines_retired_account_even_if_keychain_delete_fails() {
        let store = FlakySecretStore::new(true);
        let dir = tempfile::tempdir().unwrap();
        let ex_a = sample_exchange("acc_a", "kp1_tok_a");
        assert!(
            store_exchanged_session_if_gen(
                &store,
                dir.path(),
                &ex_a,
                PublishAuthMode::SyncLinked,
                None,
            )
            .unwrap()
            .is_some()
        );

        let state = inspect_and_reconcile_session(
            &store,
            dir.path(),
            || Some(Some("acc_b".to_string())),
            false,
        );
        assert!(
            matches!(state, SessionState::Retired { revoked_token: Some(t) } if t.as_str() == "kp1_tok_a")
        );
        assert!(load_token(&store).unwrap().is_some());
        assert!(state::read_account(dir.path()).unwrap().is_none());

        let second = inspect_and_reconcile_session(
            &store,
            dir.path(),
            || Some(Some("acc_b".to_string())),
            false,
        );
        assert!(
            matches!(second, SessionState::SignedOut),
            "orphaned token after failed keychain delete must remain quarantined"
        );

        let ex_b = sample_exchange("acc_b", "kp1_tok_b");
        assert!(
            store_exchanged_session_if_gen(
                &store,
                dir.path(),
                &ex_b,
                PublishAuthMode::SyncLinked,
                None,
            )
            .unwrap()
            .is_some()
        );
        let (taken_stale, res) =
            retire_sync_linked_session_if_account_matches(&store, dir.path(), "acc_a");
        assert!(taken_stale.is_none() && res.is_ok());
        let active_b = inspect_and_reconcile_session(
            &store,
            dir.path(),
            || Some(Some("acc_b".to_string())),
            false,
        );
        assert!(matches!(active_b, SessionState::Active(s) if s.account.account_id == "acc_b"));

        let no_worker = inspect_and_reconcile_session(&store, dir.path(), || None, false);
        assert!(matches!(no_worker, SessionState::SyncUnavailable));
        assert!(state::read_account(dir.path()).unwrap().is_some());
    }

    #[test]
    fn is_unauthorized_requires_http_401_and_excludes_invalid_assertion_and_503() {
        assert!(PublishApiError::from_http_error(401, b"not-json", None).is_unauthorized());
        assert!(
            PublishApiError::from_http_error(401, br#"{"error":"unauthorized"}"#, None)
                .is_unauthorized()
        );
        assert!(
            !PublishApiError::from_http_error(401, br#"{"error":"invalid_assertion"}"#, None)
                .is_unauthorized()
        );
        assert!(
            !PublishApiError::from_http_error(503, br#"{"error":"unauthorized"}"#, None)
                .is_unauthorized()
        );
    }

    #[test]
    fn refresh_account_cannot_revive_quarantined_session_when_keychain_delete_failed() {
        let store = FlakySecretStore::new(true);
        let dir = tempfile::tempdir().unwrap();
        let ex_a = sample_exchange("acc_a", "kp1_tok_a");
        let saved = store_exchanged_session_if_gen(
            &store,
            dir.path(),
            &ex_a,
            PublishAuthMode::SyncLinked,
            None,
        )
        .unwrap()
        .expect("saved session");

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let acct_json = serde_json::to_string(&serde_json::json!({
            "account": ex_a.account
        }))
        .unwrap();
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut req_buf = [0u8; 2048];
                let _ = std::io::Read::read(&mut stream, &mut req_buf);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    acct_json.len(),
                    acct_json
                );
                let _ = std::io::Write::write_all(&mut stream, resp.as_bytes());
            }
        });

        let (_, del_res) = take_and_clear_local_session(&store, dir.path());
        assert!(del_res.is_err());
        assert!(state::read_account(dir.path()).unwrap().is_none());

        let http = PublishHttp::new(format!("http://{addr}"));
        let (view, cleared) =
            refresh_account_or_clear(&http, &store, dir.path(), &ex_a.token, Some(saved));
        server.join().unwrap();
        assert!(view.is_none() && !cleared);
        assert!(
            state::read_account(dir.path()).unwrap().is_none(),
            "in-flight refresh must not recreate account.json after quarantine"
        );
    }
}
