use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rand::RngExt;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use crate::core::update::Flavour;
use crate::core::{Error, Result};

pub const REPORT_URL: &str = "https://report.kalem.ink/v1/report";
pub const REPORT_KEY: &str = "kalem-report-v1-7f3c9b2e";
pub const STORY_MAX: usize = 10_000;
pub const EMAIL_MAX: usize = 254;
pub const SCREENSHOT_MAX: usize = 2 * 1024 * 1024;
pub const RECENT_ERRORS_MAX: usize = 20;
pub const RECENT_SYNC_STATES_MAX: usize = 20;
pub const CRASH_LOG_FILE: &str = "crash.log";
pub const CRASH_LOG_MAX_BYTES: usize = 16 * 1024;
pub const CRASH_LOG_ATTACH_MAX: usize = 4_000;

static CRASH_LOG_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    static IN_PANIC_HOOK: Cell<bool> = const { Cell::new(false) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ReportOs {
    Windows,
    Macos,
    Linux,
    Android,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ReportDetails {
    pub version: String,
    pub edition: Flavour,
    pub os: ReportOs,
    pub os_version: String,
    pub arch: String,
    pub install_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub crash_log: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct ReportScreenshot {
    pub media_type: String,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct ReportDraft {
    pub story: String,
    #[ts(optional)]
    pub email: Option<String>,
    #[ts(optional)]
    pub screenshot: Option<ReportScreenshot>,
    pub no_ai: bool,
    pub locale: String,
    #[ts(optional)]
    pub window: Option<String>,
    pub recent_errors: Vec<String>,
    #[serde(default)]
    #[ts(optional)]
    pub sync_states: Option<Vec<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub crash_log: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ReportFailure {
    Offline,
    Rate,
    Rejected,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum ReportResult {
    Sent { id: String },
    Failed { failure: ReportFailure },
}

pub fn details(dir: &Path, version: &str) -> ReportDetails {
    ReportDetails {
        version: version.to_string(),
        edition: Flavour::current(),
        os: if cfg!(windows) {
            ReportOs::Windows
        } else if cfg!(target_os = "macos") {
            ReportOs::Macos
        } else if cfg!(target_os = "android") {
            ReportOs::Android
        } else {
            ReportOs::Linux
        },
        os_version: os_version(),
        arch: std::env::consts::ARCH.to_string(),
        install_id: install_id(dir),
        crash_log: read_crash_log(dir),
    }
}

fn os_version() -> String {
    #[cfg(windows)]
    {
        let v = windows_version::OsVersion::current();
        format!("{}.{}.{}", v.major, v.minor, v.build)
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".into())
    }
    #[cfg(target_os = "android")]
    {
        std::process::Command::new("getprop")
            .arg("ro.build.version.release")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".into())
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "android")))]
    {
        std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|s| pretty_name(&s))
            .unwrap_or_else(|| "unknown".into())
    }
}

pub fn pretty_name(os_release: &str) -> Option<String> {
    let line = os_release
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))?;
    let v = line.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    (!v.is_empty()).then(|| v.chars().take(80).collect())
}

const ID_FILE: &str = "report.json";

pub fn install_id(dir: &Path) -> String {
    let path = dir.join(ID_FILE);
    if let Some(id) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("install_id")?.as_str().map(str::to_string))
        .filter(|id| is_uuid(id))
    {
        return id;
    }
    let id = new_uuid();
    let _ = std::fs::create_dir_all(dir);
    let tmp = dir.join(format!("{ID_FILE}.tmp"));
    if std::fs::write(&tmp, json!({ "install_id": id }).to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
    id
}

pub fn new_uuid() -> String {
    let mut b = [0u8; 16];
    rand::rng().fill(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

pub fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    s.len() == 36
        && b.iter().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                *c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

pub fn sanitize_panic_location(file: &str, line: u32, col: u32) -> String {
    let norm = file.replace('\\', "/");
    for needle in ["crates/", "src-tauri/src/", "src/"] {
        if let Some(pos) = norm.rfind(needle) {
            let tail: String = norm[pos..].chars().take(120).collect();
            return format!("{tail}:{line}:{col}");
        }
    }
    format!("<unknown>:{line}:{col}")
}

pub fn classify_panic_payload(raw: &str) -> &'static str {
    if raw.contains("char boundary")
        || raw.contains("index out of bounds")
        || raw.contains("slice index")
        || raw.contains("range end index")
        || raw.contains("range start index")
    {
        "slice_bounds"
    } else if raw.contains("Option::unwrap()") {
        "unwrap_none"
    } else if raw.contains("Result::unwrap()") {
        "unwrap_err"
    } else if raw.contains("already borrowed") || raw.contains("already mutably borrowed") {
        "borrow"
    } else if raw.contains("overflow") || raw.contains("divide by zero") {
        "arithmetic"
    } else if raw.contains("assertion failed") || raw.contains("assertion `") {
        "assert"
    } else if raw.contains("unreachable") || raw.contains("not yet implemented") {
        "unreachable"
    } else {
        "other"
    }
}

pub fn format_crash_entry(ts_secs: u64, version: &str, location: &str, kind: &str) -> String {
    let ver: String = version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(40)
        .collect();
    let ver = if ver.is_empty() { "unknown" } else { &ver };
    let kind = if kind.chars().all(|c| c.is_ascii_lowercase() || c == '_') && !kind.is_empty() {
        kind
    } else {
        "other"
    };
    format!("ts={ts_secs} version={ver} at={location} kind={kind}\n")
}

pub fn append_crash_log(dir: &Path, entry: &str) {
    let Ok(_guard) = CRASH_LOG_LOCK.try_lock() else {
        return;
    };
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join(CRASH_LOG_FILE);
    let mut existing = std::fs::read_to_string(&path).unwrap_or_default();
    existing.push_str(entry);
    if existing.len() > CRASH_LOG_MAX_BYTES {
        let mut start = existing.len() - CRASH_LOG_MAX_BYTES;
        while start < existing.len() && !existing.is_char_boundary(start) {
            start += 1;
        }
        if let Some(nl) = existing[start..].find('\n') {
            start += nl + 1;
        }
        existing = existing[start..].to_string();
    }
    let tmp = dir.join(format!("{CRASH_LOG_FILE}.tmp"));
    if std::fs::write(&tmp, existing.as_bytes()).is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

pub fn install_panic_hook(dir: PathBuf, version: String) {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let entered = IN_PANIC_HOOK.with(|flag| {
            if flag.get() {
                false
            } else {
                flag.set(true);
                true
            }
        });
        if entered {
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let loc = info
                .location()
                .map(|l| sanitize_panic_location(l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "<unknown>:0:0".into());
            let raw_msg = info
                .payload()
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
                .unwrap_or("");
            let kind = classify_panic_payload(raw_msg);
            let entry = format_crash_entry(ts, &version, &loc, kind);
            append_crash_log(&dir, &entry);
            IN_PANIC_HOOK.with(|flag| flag.set(false));
        }
        prev(info);
    }));
}

pub fn sanitize_crash_log(raw: &str) -> Option<String> {
    let line_re = Regex::new(
        r"^ts=\d+ version=[0-9A-Za-z._-]{1,40} at=(?:(?:crates|src-tauri/src|src)/[A-Za-z0-9_./-]{1,120}|<unknown>):\d+:\d+ kind=(?:slice_bounds|unwrap_none|unwrap_err|borrow|arithmetic|assert|unreachable|other)$",
    )
    .expect("pattern");
    let safe_lines: Vec<&str> = raw
        .lines()
        .map(str::trim)
        .filter(|l| line_re.is_match(l))
        .collect();
    if safe_lines.is_empty() {
        return None;
    }
    let joined = safe_lines.join("\n");
    if joined.len() <= CRASH_LOG_ATTACH_MAX {
        Some(joined)
    } else {
        let mut kept = Vec::new();
        let mut total = 0usize;
        for line in safe_lines.iter().rev() {
            let add = line.len() + usize::from(!kept.is_empty());
            if total + add > CRASH_LOG_ATTACH_MAX {
                break;
            }
            kept.push(*line);
            total += add;
        }
        kept.reverse();
        (!kept.is_empty()).then(|| kept.join("\n"))
    }
}

pub fn read_crash_log(dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(dir.join(CRASH_LOG_FILE)).ok()?;
    sanitize_crash_log(&raw)
}

pub fn payload(d: &ReportDraft, det: &ReportDetails) -> Result<Value> {
    let story = d.story.trim();
    if story.is_empty() {
        return Err(Error::Invalid("the report is empty".into()));
    }
    if story.chars().count() > STORY_MAX {
        return Err(Error::Invalid(format!(
            "the report is longer than {STORY_MAX} characters"
        )));
    }
    let email = d.email.as_deref().map(str::trim).filter(|e| !e.is_empty());
    if let Some(e) = email
        && (e.len() > EMAIL_MAX || !email_like(e))
    {
        return Err(Error::Invalid(
            "that email address doesn't look right".into(),
        ));
    }
    let screenshot = match &d.screenshot {
        None => None,
        Some(s) => {
            if s.media_type != "image/png" && s.media_type != "image/jpeg" {
                return Err(Error::Invalid(
                    "a screenshot must be a PNG or a JPEG".into(),
                ));
            }
            let data = s.data.trim();
            let data = data.split_once("base64,").map_or(data, |(_, d)| d);
            let bytes = crate::core::assets::decode_base64(data)
                .map_err(|_| Error::Invalid("the screenshot isn't readable".into()))?;
            if bytes.len() > SCREENSHOT_MAX {
                return Err(Error::Invalid("the screenshot is larger than 2 MB".into()));
            }
            Some(json!({ "type": s.media_type, "data": data }))
        }
    };
    let kind = Regex::new(r"^[a-z_]+:[a-z_]+$").expect("pattern");
    let mut errors: Vec<&str> = Vec::new();
    for e in &d.recent_errors {
        if kind.is_match(e) && e.len() <= 200 && !errors.contains(&e.as_str()) {
            errors.push(e);
        }
    }
    errors.truncate(RECENT_ERRORS_MAX);
    let sync_token = Regex::new(r"^[a-z0-9_]+:[a-z0-9_]+$").expect("pattern");
    let mut sync_states: Vec<&str> = Vec::new();
    for s in d.sync_states.as_deref().unwrap_or(&[]) {
        if sync_token.is_match(s) && s.len() <= 80 && !sync_states.contains(&s.as_str()) {
            sync_states.push(s);
        }
    }
    sync_states.truncate(RECENT_SYNC_STATES_MAX);
    let crash_log = d.crash_log.as_deref().and_then(sanitize_crash_log);
    let window = d.window.as_deref().filter(|w| {
        Regex::new(r"^\d{2,5}x\d{2,5}$")
            .expect("pattern")
            .is_match(w)
    });
    let locale: String = d
        .locale
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(20)
        .collect();

    let mut details = json!({
        "version": det.version,
        "edition": det.edition,
        "os": det.os,
        "osVersion": det.os_version,
        "arch": det.arch,
        "locale": if locale.is_empty() { "en".to_string() } else { locale },
        "installId": det.install_id,
    });
    if let Some(w) = window {
        details["window"] = json!(w);
    }
    if !errors.is_empty() {
        details["recentErrors"] = json!(errors);
    }
    if !sync_states.is_empty() {
        details["syncStates"] = json!(sync_states);
    }
    if let Some(log) = crash_log {
        details["crashLog"] = json!(log);
    }
    let mut body = json!({ "story": story, "details": details });
    if let Some(e) = email {
        body["email"] = json!(e);
    }
    if let Some(s) = screenshot {
        body["screenshot"] = s;
    }
    if d.no_ai {
        body["noAi"] = json!(true);
    }
    Ok(body)
}

fn email_like(e: &str) -> bool {
    let Some((user, host)) = e.split_once('@') else {
        return false;
    };
    !user.is_empty()
        && host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !e.chars().any(char::is_whitespace)
}

pub fn result_of(status: u16, body: &str) -> ReportResult {
    match status {
        200..=299 => match serde_json::from_str::<Value>(body)
            .ok()
            .and_then(|v| v.get("id")?.as_str().map(str::to_string))
        {
            Some(id) => ReportResult::Sent { id },
            None => ReportResult::Failed {
                failure: ReportFailure::Unavailable,
            },
        },
        429 => ReportResult::Failed {
            failure: ReportFailure::Rate,
        },
        400 | 401 | 404 | 405 | 413 | 415 => ReportResult::Failed {
            failure: ReportFailure::Rejected,
        },
        _ => ReportResult::Failed {
            failure: ReportFailure::Unavailable,
        },
    }
}

pub fn endpoint() -> String {
    if cfg!(debug_assertions)
        && let Ok(u) = std::env::var("KALEM_REPORT_URL")
        && !u.is_empty()
    {
        return u;
    }
    REPORT_URL.to_string()
}

pub fn send(url: &str, body: &Value, proxy: bool) -> ReportResult {
    crate::core::research::net::install_crypto_provider();
    let builder = reqwest::blocking::Client::builder()
        .user_agent(format!("kalem/{} (report)", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(45))
        .redirect(reqwest::redirect::Policy::none())
        .referer(false);
    #[cfg(target_os = "android")]
    let builder = builder.tls_backend_preconfigured(crate::mobile::tls_config());
    let b = if proxy { builder } else { builder.no_proxy() };
    let Ok(client) = b.build() else {
        return ReportResult::Failed {
            failure: ReportFailure::Offline,
        };
    };
    let res = client
        .post(url)
        .header("Content-Type", "application/json")
        .header("X-Kalem-Report-Key", REPORT_KEY)
        .body(body.to_string())
        .send();
    match res {
        Ok(r) => {
            let status = r.status().as_u16();
            let text = r.text().unwrap_or_default();
            result_of(status, &text)
        }
        Err(_) => ReportResult::Failed {
            failure: ReportFailure::Offline,
        },
    }
}
