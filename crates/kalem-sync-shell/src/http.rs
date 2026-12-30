use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kalem_sync_engine::gov::{AccountCall, AccountOutcome, AccountReceipt, SharedGovernor};
use kalem_sync_engine::hosted::objects::VAULT_EPOCH_HEADER;
use kalem_sync_engine::hosted::{Method, Platform, Request, Response, kalem_client};
use kalem_sync_engine::model::{Millis, ProofEpoch};
use kalem_sync_engine::remote::HistoryRef;
use kalem_sync_engine::shared::SplitMix64;

mod response;
mod wire;
pub(crate) use response::budget_wait;
pub use response::{account_outcome, parse_date};
use wire::Accounting;

pub(super) fn with_history_write_class(req: Request) -> Request {
    req.header("Kalem-Write-Class", "history".to_owned())
}

pub(super) fn with_history_conditions(
    req: Request,
    tip: Option<&HistoryRef>,
    parent: Option<&HistoryRef>,
) -> Request {
    let exact = |(key, version): &HistoryRef| format!("{} {}", key.wire_key(), version.as_str());
    let req = req.header(
        "Kalem-History-Tip",
        tip.map_or_else(|| "*".to_owned(), exact),
    );
    match parent {
        Some(parent) => req.header("Kalem-History-Parent", exact(parent)),
        None => req,
    }
}

#[cfg(not(kalem_staging))]
pub const SYNC_BASE_URL: &str = "https://sync.kalem.ink";

#[cfg(any(test, kalem_staging))]
pub const STAGING_BASE_URL: &str = "https://sync-staging.kalem.ink";
#[cfg(kalem_staging)]
pub const SYNC_BASE_URL: &str = STAGING_BASE_URL;

#[cfg(kalem_staging)]
#[used]
static STAGING_BUILD_MARKER: [u8; 27] = *b"KALEM_SYNC_STAGING_BUILD_V1";

#[derive(Debug, Clone)]
pub struct Timeouts {
    pub connect: Duration,
    pub first_byte_base: Duration,
    pub first_byte_per_mb: Duration,
    pub stall: Duration,
    pub poll: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(10),
            first_byte_base: Duration::from_secs(60),
            first_byte_per_mb: Duration::from_secs(60),
            stall: Duration::from_secs(60),
            poll: Duration::from_millis(20),
        }
    }
}

impl Timeouts {
    #[must_use]
    pub fn first_byte_limit(&self, body_len: usize) -> Duration {
        const MIB: usize = 1024 * 1024;
        let mbs = u32::try_from(body_len.div_ceil(MIB)).unwrap_or(u32::MAX);
        self.first_byte_base
            .saturating_add(self.first_byte_per_mb.saturating_mul(mbs))
    }
}

#[derive(Clone, Debug)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    #[must_use]
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

impl Default for CancelFlag {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendError {
    Timeout,
    Cancelled,
    Network,
    TooLarge,
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Timeout => write!(f, "the request timed out"),
            Self::Cancelled => write!(f, "the request was cancelled"),
            Self::Network => write!(f, "the network failed"),
            Self::TooLarge => write!(f, "the response exceeded the size limit"),
        }
    }
}

impl std::error::Error for SendError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallError {
    Refused {
        retry_at: Option<Millis>,
        pace_only: bool,
    },
    Timeout,
    Cancelled,
    Network,
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused { .. } => write!(f, "the governor refused the call"),
            Self::Timeout => write!(f, "the request timed out"),
            Self::Cancelled => write!(f, "the request was cancelled"),
            Self::Network => write!(f, "the network failed"),
        }
    }
}

impl std::error::Error for CallError {}

impl From<SendError> for CallError {
    fn from(error: SendError) -> Self {
        match error {
            SendError::Timeout => Self::Timeout,
            SendError::Cancelled => Self::Cancelled,
            SendError::Network | SendError::TooLarge => Self::Network,
        }
    }
}

#[cfg(test)]
#[derive(Debug, Clone)]
pub struct Tapped {
    pub method: String,
    pub path: String,
    pub url: Option<String>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[cfg(test)]
struct Tap {
    records: Vec<Tapped>,
    wire_headers: bool,
}

fn platform() -> Platform {
    if cfg!(windows) {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::MacOs
    } else if cfg!(target_os = "android") {
        Platform::Android
    } else if cfg!(target_os = "ios") {
        Platform::Ios
    } else {
        Platform::Linux
    }
}

fn build_client(timeouts: &Timeouts, direct: bool) -> reqwest::blocking::Client {
    kalem_core::research::net::install_crypto_provider();
    let mut builder = reqwest::blocking::Client::builder()
        .tls_backend_preconfigured(super::tls::client_config())
        .connect_timeout(timeouts.connect)
        .tcp_keepalive(Duration::from_secs(30))
        .tcp_keepalive_interval(Duration::from_secs(10))
        .tcp_keepalive_retries(3)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .referer(false);
    if direct {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .expect("a TLS client with the ring provider")
}

struct Inner {
    base: String,
    client: reqwest::blocking::Client,
    direct: reqwest::blocking::Client,
    use_direct: bool,
    #[cfg(any(test, kalem_staging))]
    requires_header: bool,
    timeouts: Timeouts,
    cancel: CancelFlag,
    rng: Mutex<SplitMix64>,
    clocks: Option<(super::worker::Clock, super::worker::WallClock)>,
    #[cfg(test)]
    tap: Mutex<Option<Tap>>,
    #[cfg(any(test, kalem_staging))]
    extra: Mutex<Option<(String, String)>>,
    #[cfg(test)]
    reply_hook: Mutex<Option<account_script::ReplyHook>>,
    #[cfg(test)]
    after_report: Mutex<Option<account_script::AfterReportHook>>,
}

struct Partial {
    path: String,
    etag: String,
    epoch: Option<String>,
    total: Option<u64>,
    bytes: Vec<u8>,
}

pub struct Http {
    inner: Arc<Inner>,
    partial: Mutex<Option<Partial>>,
}

impl Http {
    #[cfg(any(test, kalem_staging))]
    pub(super) fn solve_staging_challenge(
        &self,
        gov: &SharedGovernor,
        now: Millis,
        id: &str,
    ) -> Option<u16> {
        if !self.requires_header() {
            return None;
        }
        let req = Request::new(Method::Post, format!("/v1/challenge/{id}/solve"))
            .json(r#"{"turnstile":"XXXX.DUMMY.TOKEN.XXXX"}"#.to_owned());
        self.call(gov, now, AccountCall::Open, &req, None)
            .ok()
            .map(|reply| reply.status())
    }

    // adr:e4-2c-1-account-thread
    #[must_use]
    pub fn new(timeouts: Timeouts) -> Self {
        #[cfg(kalem_staging)]
        std::hint::black_box(&STAGING_BUILD_MARKER);
        let base = SYNC_BASE_URL;
        #[cfg(test)]
        let base = if std::env::var_os("KALEM_TEST_STAGING_DOORS").is_some() {
            STAGING_BASE_URL
        } else {
            base
        };
        let clocks = Some((super::worker::elapsed_clock(), super::worker::wall_clock()));
        let door = Self::build(base.to_owned(), false, timeouts, clocks);
        #[cfg(any(test, kalem_staging))]
        if door.requires_header()
            && let Some((name, value)) = super::staging_file::header()
        {
            door.set_extra_header(name, value);
        }
        door
    }

    #[cfg(any(test, feature = "test-hooks"))]
    #[must_use]
    pub fn for_test(base: &str, timeouts: Timeouts) -> Self {
        let url = url::Url::parse(base).expect("a test base is a URL");
        assert_eq!(url.scheme(), "http", "a test base is loopback http");
        assert_eq!(
            url.host_str(),
            Some("127.0.0.1"),
            "a test base never leaves 127.0.0.1"
        );
        assert_eq!(url.path(), "/", "a test base carries no path");
        assert!(url.query().is_none(), "a test base carries no query");
        Self::build(base.trim_end_matches('/').to_owned(), true, timeouts, None)
    }

    #[cfg(test)]
    #[must_use]
    pub fn for_staging_test(base: &str, timeouts: Timeouts) -> Self {
        if base != STAGING_BASE_URL {
            panic!("a staging base is the staging host only (D6.4)");
        }
        Self::build(STAGING_BASE_URL.to_owned(), false, timeouts, None)
    }

    fn build(
        base: String,
        use_direct: bool,
        timeouts: Timeouts,
        clocks: Option<(super::worker::Clock, super::worker::WallClock)>,
    ) -> Self {
        let client = build_client(&timeouts, false);
        let direct = build_client(&timeouts, true);
        Self {
            inner: Arc::new(Inner {
                #[cfg(any(test, kalem_staging))]
                requires_header: base == STAGING_BASE_URL,
                base,
                client,
                direct,
                use_direct,
                timeouts,
                cancel: CancelFlag::new(),
                rng: Mutex::new(SplitMix64::new(rand::random::<u64>())),
                clocks,
                #[cfg(test)]
                tap: Mutex::new(None),
                #[cfg(any(test, kalem_staging))]
                extra: Mutex::new(None),
                #[cfg(test)]
                reply_hook: Mutex::new(None),
                #[cfg(test)]
                after_report: Mutex::new(None),
            }),
            partial: Mutex::new(None),
        }
    }

    // adr:e4-2c-1-account-thread
    #[must_use]
    pub fn for_vault(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            partial: Mutex::new(None),
        }
    }

    #[must_use]
    pub fn cancel_flag(&self) -> CancelFlag {
        self.inner.cancel.clone()
    }

    #[cfg(any(test, kalem_staging))]
    pub(super) fn requires_header(&self) -> bool {
        self.inner.requires_header
    }

    #[cfg(test)]
    pub(super) fn point_at_loopback(&mut self, base: &str) {
        let url = url::Url::parse(base).expect("loopback URL");
        assert!(url.scheme() == "http" && url.host_str() == Some("127.0.0.1"));
        let inner = Arc::get_mut(&mut self.inner).expect("one door");
        inner.base = base.trim_end_matches('/').to_owned();
        inner.use_direct = true;
    }

    #[cfg(any(test, kalem_staging))]
    pub(super) fn extra_header(&self) -> Option<(String, String)> {
        self.inner
            .extra
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    #[cfg(test)]
    #[must_use]
    pub fn base(&self) -> &str {
        &self.inner.base
    }

    #[cfg(test)]
    pub fn set_tap(&self) {
        self.start_tap(false);
    }

    #[cfg(test)]
    pub(super) fn set_canary_tap(&self) {
        self.start_tap(true);
    }

    #[cfg(test)]
    fn start_tap(&self, wire_headers: bool) {
        *self.inner.tap.lock().unwrap_or_else(|p| p.into_inner()) = Some(Tap {
            records: Vec::new(),
            wire_headers,
        });
    }

    #[cfg(test)]
    #[must_use]
    pub fn take_tap(&self) -> Vec<Tapped> {
        self.inner
            .tap
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
            .map_or_else(Vec::new, |tap| tap.records)
    }

    #[cfg(any(test, kalem_staging))]
    pub fn set_extra_header(&self, name: &str, value: &str) {
        *self.inner.extra.lock().unwrap_or_else(|p| p.into_inner()) =
            Some((name.to_owned(), value.to_owned()));
    }
}

#[must_use]
pub fn route_of(path: &str) -> &'static str {
    let bare = path.split('?').next().unwrap_or(path);
    let parts: Vec<&str> = bare.split('/').collect();
    match parts.as_slice() {
        ["", "v1", "meta"] => "meta",
        ["", "v1", "notices.json"] => "notices",
        ["", "v1", "challenge"] => "challenge",
        ["", "v1", "challenge", _, "solve"] => "challenge-solve",
        ["", "v1", "challenge", _] => "challenge-poll",
        ["", "v1", "auth", "params"] => "auth-params",
        ["", "v1", "auth", "sign-up"] => "auth-sign-up",
        ["", "v1", "auth", "sign-in"] => "auth-sign-in",
        ["", "v1", "auth", "recover", "begin"] => "auth-recover-begin",
        ["", "v1", "auth", "recover", "finish"] => "auth-recover-finish",
        ["", "v1", "auth", "password"] => "auth-password",
        ["", "v1", "auth", "sign-out"] => "auth-sign-out",
        ["", "v1", "redeem"] => "redeem",
        ["", "v1", "billing"] => "billing",
        ["", "v1", "billing", "portal"] => "billing-portal",
        ["", "v1", "account"] => "account",
        ["", "v1", "account", "delete"] => "account-delete",
        ["", "v1", "devices"] => "devices",
        ["", "v1", "devices", _] => "device",
        ["", "v1", "live", "ticket"] => "live-ticket",
        ["", "v1", "publish", "assertion"] => "publish-assertion",
        ["", "v1", "vaults"] => "vaults",
        ["", "v1", "vaults", _] => "vault-create",
        ["", "v1", "vaults", _, "delete"] => "vault-delete",
        ["", "v1", "vaults", _, "objects"] => "objects",
        ["", "v1", "vaults", _, "changes"] => "changes",
        ["", "v1", "vaults", _, "o", ..] => "object",
        ["", "v1", "vaults", _, "uploads"] => "upload-create",
        ["", "v1", "vaults", _, "uploads", _, "complete"] => "upload-complete",
        ["", "v1", "vaults", _, "uploads", _] => "upload-abort",
        ["", "v1", "vaults", _, "uploads", _, _] => "upload-part",
        ["", "test", ..] => "test",
        _ => "other",
    }
}

fn is_plain_object_get(req: &Request) -> bool {
    if req.method() != Method::Get {
        return false;
    }
    if req.headers().iter().any(|(name, _)| {
        name.eq_ignore_ascii_case("range") || name.eq_ignore_ascii_case("if-none-match")
    }) {
        return false;
    }
    is_object_get(req)
}

fn is_object_get(req: &Request) -> bool {
    if req.method() != Method::Get {
        return false;
    }
    let Some(rest) = req.path().strip_prefix("/v1/vaults/") else {
        return false;
    };
    rest.split_once('/')
        .is_some_and(|(vault, key)| !vault.is_empty() && key.len() > 2 && key.starts_with("o/"))
}

fn parse_content_range(value: &str) -> Option<(u64, u64, u64)> {
    let range = value.strip_prefix("bytes ")?;
    let (span, total_text) = range.split_once('/')?;
    let (start_text, end_text) = span.split_once('-')?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if !digits(start_text) || !digits(end_text) || !digits(total_text) {
        return None;
    }
    let start: u64 = start_text.parse().ok()?;
    let end: u64 = end_text.parse().ok()?;
    let total: u64 = total_text.parse().ok()?;
    (start <= end && end < total).then_some((start, end, total))
}

enum Msg {
    Head(u16, Vec<(String, String)>),
    Data(kalem_sync_engine::crypto::secret::Zeroizing<Vec<u8>>),
    End(Option<AccountReceipt>),
    Fail(SendError, String),
}

struct Full {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

struct Cut {
    status: u16,
    headers: Vec<(String, String)>,
    prefix: Vec<u8>,
    error: SendError,
    detail: String,
}

enum AttemptOut {
    Full(Full),
    Cut(Cut),
    Fail(SendError, String),
}

pub(super) struct Fail {
    pub(super) error: SendError,
    pub(super) answered: bool,
    pub(super) epoch: Option<ProofEpoch>,
    detail: String,
}

impl Http {
    pub fn send(&self, req: &Request, token: Option<&str>) -> Result<Response, SendError> {
        self.send_with_response_state(req, token)
            .map_err(|(error, _)| error)
    }

    pub(super) fn send_with_response_state(
        &self,
        req: &Request,
        token: Option<&str>,
    ) -> Result<Response, (SendError, bool)> {
        self.send_with_charge(req, token, &mut 0)
            .map_err(|fail| (fail.error, fail.answered))
    }

    pub(super) fn send_with_charge(
        &self,
        req: &Request,
        token: Option<&str>,
        charged: &mut u64,
    ) -> Result<Response, Fail> {
        self.send_kind(req, token, false, &mut Accounting::new(charged, None))
            .inspect_err(|fail| self.log_fail(req, fail))
    }

    pub fn send_notices(&self, req: &Request) -> Result<Response, SendError> {
        debug_assert!(
            req.headers()
                .iter()
                .all(|(name, _)| !name.eq_ignore_ascii_case("authorization")
                    && !name.eq_ignore_ascii_case("kalem-client")),
            "the notices fetch carries no token and no Kalem-Client"
        );
        self.send_kind(req, None, true, &mut Accounting::new(&mut 0, None))
            .map_err(|fail| {
                self.log_fail(req, &fail);
                fail.error
            })
    }

    fn log_fail(&self, req: &Request, fail: &Fail) {
        let class = match fail.error {
            SendError::Timeout => format!("timeout: {}", fail.detail),
            SendError::Cancelled => "cancelled".to_owned(),
            SendError::Network => format!("network: {}", fail.detail),
            SendError::TooLarge => format!("too large: {}", fail.detail),
        };
        kalem_core::log(&format!(
            "sync http: {} {} failed ({class})",
            req.method().as_str(),
            route_of(req.path())
        ));
    }

    fn take_resume_point(&self, req: &Request, resumable: bool) -> Option<Partial> {
        if !resumable {
            return None;
        }
        self.partial
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
            .filter(|held| held.path == req.path())
    }

    fn store_partial(&self, partial: Partial) {
        if !partial.bytes.is_empty() && !partial.etag.is_empty() {
            *self.partial.lock().unwrap_or_else(|p| p.into_inner()) = Some(partial);
        }
    }

    fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
        headers
            .iter()
            .find(|(held, _)| held.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn resume_total(kept: &Partial, headers: &[(String, String)]) -> Option<u64> {
        if Self::header_value(headers, "etag") != Some(kept.etag.as_str())
            || Self::header_value(headers, VAULT_EPOCH_HEADER) != kept.epoch.as_deref()
        {
            return None;
        }
        let (start, end, total) =
            Self::header_value(headers, "content-range").and_then(parse_content_range)?;
        (start == kept.bytes.len() as u64
            && end + 1 == total
            && kept.total.is_none_or(|expected| expected == total))
        .then_some(total)
    }

    fn send_kind(
        &self,
        req: &Request,
        token: Option<&str>,
        notices: bool,
        accounting: &mut Accounting<'_>,
    ) -> Result<Response, Fail> {
        #[cfg(any(test, kalem_staging))]
        if self.requires_header() && self.extra_header().is_none() {
            return Err(Fail {
                error: SendError::Network,
                answered: false,
                epoch: None,
                detail: String::new(),
            });
        }
        let browse = crate::hosted::current_browse_opts();
        if self.inner.cancel.is_cancelled()
            || browse
                .as_ref()
                .is_some_and(|opts| opts.cancel.is_cancelled())
        {
            return Err(Fail {
                error: SendError::Cancelled,
                answered: false,
                epoch: None,
                detail: String::new(),
            });
        }

        let resumable = !notices && is_plain_object_get(req);
        let kept = self.take_resume_point(req, resumable).filter(|held| {
            browse
                .as_ref()
                .is_none_or(|opts| held.bytes.len() <= opts.max_body)
        });
        let tap_body = Self::tap_body(req);
        let range = kept.as_ref().map(|kept| kept.bytes.len() as u64);
        match self.wire_attempt(req, token, notices, range, tap_body, accounting) {
            AttemptOut::Full(full) => match kept {
                Some(kept) if full.status == 206 => self.finish_resume(kept, full, browse.as_ref()),
                _ => Ok(Response::new(full.status, full.headers, full.body)),
            },
            AttemptOut::Cut(cut) => {
                let epoch = Self::header_value(&cut.headers, VAULT_EPOCH_HEADER)
                    .and_then(ProofEpoch::parse);
                if resumable && cut.error != SendError::TooLarge {
                    self.keep_cut(req, &cut, kept);
                }
                Err(Fail {
                    error: cut.error,
                    answered: true,
                    epoch,
                    detail: cut.detail,
                })
            }
            AttemptOut::Fail(error, detail) => {
                if error != SendError::TooLarge
                    && let Some(kept) = kept
                {
                    self.store_partial(kept);
                }
                Err(Fail {
                    error,
                    answered: false,
                    epoch: None,
                    detail,
                })
            }
        }
    }

    fn keep_cut(&self, req: &Request, cut: &Cut, kept: Option<Partial>) {
        let mut partial = match cut.status {
            200 => {
                let Some(etag) = Self::header_value(&cut.headers, "etag") else {
                    return;
                };
                Partial {
                    path: req.path().to_owned(),
                    etag: etag.to_owned(),
                    epoch: Self::header_value(&cut.headers, VAULT_EPOCH_HEADER).map(str::to_owned),
                    total: Self::header_value(&cut.headers, "content-length")
                        .and_then(|n| n.parse().ok()),
                    bytes: Vec::new(),
                }
            }
            206 => {
                let Some(mut kept) = kept else { return };
                let Some(total) = Self::resume_total(&kept, &cut.headers) else {
                    return;
                };
                kept.total = Some(total);
                kept
            }
            _ => return,
        };
        let assembled_len = partial.bytes.len().saturating_add(cut.prefix.len()) as u64;
        if partial.total.is_some_and(|total| assembled_len >= total) {
            return;
        }
        partial.bytes.extend_from_slice(&cut.prefix);
        self.store_partial(partial);
    }

    fn finish_resume(
        &self,
        mut kept: Partial,
        full: Full,
        browse: Option<&crate::hosted::BrowseOpts>,
    ) -> Result<Response, Fail> {
        let epoch =
            Self::header_value(&full.headers, VAULT_EPOCH_HEADER).and_then(ProofEpoch::parse);
        let fail = |detail: &str| Fail {
            error: SendError::Network,
            answered: true,
            epoch: epoch.clone(),
            detail: detail.to_owned(),
        };
        let Some(total) = Self::resume_total(&kept, &full.headers) else {
            return Err(fail("resume proof or span changed"));
        };
        let assembled_len = kept.bytes.len().saturating_add(full.body.len()) as u64;
        if browse.is_some_and(|opts| assembled_len > opts.max_body as u64) {
            return Err(Fail {
                error: SendError::TooLarge,
                answered: true,
                epoch,
                detail: "response too large".to_owned(),
            });
        }
        if assembled_len > total {
            return Err(fail("oversized body"));
        }
        kept.bytes.extend_from_slice(&full.body);
        if assembled_len < total {
            kept.total = Some(total);
            self.store_partial(kept);
            return Err(fail("short body"));
        }
        if ["kalem-hash", "kalem-parts"]
            .iter()
            .any(|name| Self::header_value(&full.headers, name).is_none())
        {
            return Err(fail("206 without hash or parts"));
        }
        Ok(Response::new(200, full.headers, kept.bytes))
    }

    pub fn call(
        &self,
        gov: &SharedGovernor,
        now: Millis,
        call: AccountCall,
        req: &Request,
        token: Option<&str>,
    ) -> Result<Response, CallError> {
        self.call_at(gov, now, call, req, token).map(|(res, _)| res)
    }

    pub fn call_at(
        &self,
        gov: &SharedGovernor,
        now: Millis,
        call: AccountCall,
        req: &Request,
        token: Option<&str>,
    ) -> Result<(Response, AccountReceipt), CallError> {
        let refused = {
            let Some(mut gov) = gov.lock_current() else {
                return Err(CallError::Cancelled);
            };
            if let Some((_, wall)) = &self.inner.clocks {
                gov.sync_wall(now, wall());
            }
            (!gov.admits_account(now, call)).then(|| CallError::Refused {
                retry_at: gov.wait_until_account(now, call),
                pace_only: gov.account_pace_only(now, call),
            })
        };
        let method = req.method().as_str();
        let route = route_of(req.path());
        if let Some(error @ CallError::Refused { retry_at, .. }) = refused {
            if let Some(at) = retry_at {
                super::log_timing(format_args!(
                    "http {method} {route} deferred by governor for {}ms",
                    at.as_u64().saturating_sub(now.as_u64())
                ));
            } else {
                super::log_timing(format_args!("http {method} {route} stopped by governor"));
            }
            return Err(error);
        }
        let started = Instant::now();
        super::log_timing(format_args!("http {method} {route} started"));
        let (reply, receipt) = self.send_received(gov, now, req, token, &mut 0);
        let reply = reply.map_err(|fail| (fail.error, fail.answered));
        let ms = started.elapsed().as_millis();
        match &reply {
            Ok(response) => super::log_timing(format_args!(
                "http {method} {route} finished status={} in {ms}ms",
                response.status()
            )),
            Err((error, _)) => super::log_timing(format_args!(
                "http {method} {route} finished error={error:?} in {ms}ms"
            )),
        }
        #[cfg(test)]
        let reply = self.script_account_reply(req, reply);
        let (outcome, result) = match reply {
            Ok(res) => {
                let outcome = if route == "publish-assertion" && res.status() == 503 {
                    AccountOutcome::Neutral
                } else {
                    account_outcome(&res)
                };
                (outcome, Ok(res))
            }
            Err((SendError::Cancelled, _)) => (AccountOutcome::Neutral, Err(CallError::Cancelled)),
            Err((error, true)) => (
                AccountOutcome::UnusableResponse,
                Err(CallError::from(error)),
            ),
            Err((error, false)) => (AccountOutcome::Network, Err(CallError::from(error))),
        };
        gov.report_for_session(receipt.stamp.at, None, |gov| {
            let mut rng = self.inner.rng.lock().unwrap_or_else(|p| p.into_inner());
            gov.report_account_stamped(receipt.stamp, outcome, &mut || rng.next_u64());
        });
        #[cfg(test)]
        self.run_after_report(req);
        result.map(|res| (res, receipt))
    }

    #[must_use]
    pub fn completion(&self, sent: Millis) -> Millis {
        self.inner
            .clocks
            .as_ref()
            .map_or(sent, |(elapsed, _)| elapsed().max(sent))
    }

    #[must_use]
    pub fn wall_at_receipt(&self) -> Option<kalem_sync_engine::model::WallMillis> {
        self.inner.clocks.as_ref().map(|(_, wall)| wall())
    }
}

#[cfg(test)]
#[path = "http/tests_account_script.rs"]
mod account_script;

#[cfg(test)]
#[path = "http/tests.rs"]
mod tests;
