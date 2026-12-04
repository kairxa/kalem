use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use chrono::{DateTime, Duration, Utc};
use semver::Version;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use url::Url;

use crate::core::fs::{ProjectFs, io_err};
use crate::core::{Result, log};

pub const FILE: &str = "update.json";
pub const TARGET: &str = "windows-x86_64-nsis";
pub const USER_AGENT: &str = "kalem-update";
pub const NOTES_MAX: usize = 2000;
pub const DOWNLOAD_CAP: u64 = 64 * 1024 * 1024;
pub const CHECK_EVERY_HOURS: i64 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UpdateState {
    Disabled,
    Idle,
    Checking,
    None,
    Downloading,
    Ready,
    Installing,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UpdateFailure {
    Offline,
    Server,
    BadManifest,
    BadSignature,
    WrongFlavour,
    Download,
    Install,
    Io,
}

impl UpdateFailure {
    pub const ALL: [UpdateFailure; 8] = [
        UpdateFailure::Offline,
        UpdateFailure::Server,
        UpdateFailure::BadManifest,
        UpdateFailure::BadSignature,
        UpdateFailure::WrongFlavour,
        UpdateFailure::Download,
        UpdateFailure::Install,
        UpdateFailure::Io,
    ];

    pub fn reached_server(self) -> bool {
        !matches!(self, UpdateFailure::Offline | UpdateFailure::Io)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UpdateDisabled {
    Profile,
    Debug,
    Platform,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UpdateChannel {
    Alpha,
    Stable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Flavour {
    Plain,
    Ai,
}

impl Flavour {
    pub fn current() -> Flavour {
        if cfg!(feature = "ai") {
            Flavour::Ai
        } else {
            Flavour::Plain
        }
    }

    pub fn setup_prefix(self) -> &'static str {
        match self {
            Flavour::Plain => "kalem_",
            Flavour::Ai => "kalem-ai_",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpdateSettings {
    pub auto: bool,
    pub note_seen: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpdateSettingsPatch {
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto: Option<bool>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_seen: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpdateOffer {
    pub version: String,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpdateProgress {
    #[ts(type = "number")]
    pub downloaded: u64,
    #[ts(type = "number | null")]
    pub total: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpdateStatus {
    pub version: String,
    pub channel: UpdateChannel,
    pub flavour: Flavour,
    pub settings: UpdateSettings,
    pub state: UpdateState,
    pub disabled: Option<UpdateDisabled>,
    pub checked_at: Option<String>,
    pub offer: Option<UpdateOffer>,
    pub progress: Option<UpdateProgress>,
    pub failure: Option<UpdateFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpdateRestart {
    pub from: String,
    pub to: String,
    pub ok: bool,
    pub reopen: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestartNote {
    pub from: String,
    pub to: String,
    pub reopen: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateFile {
    #[serde(default = "yes")]
    pub auto: bool,
    #[serde(default)]
    pub note_seen: bool,
    #[serde(default, with = "rfc3339")]
    pub checked_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_found: Option<String>,
    #[serde(default)]
    pub restart: Option<RestartNote>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}

fn yes() -> bool {
    true
}

mod rfc3339 {
    use chrono::{DateTime, Utc};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<DateTime<Utc>>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(t) => s.serialize_some(&t.to_rfc3339()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<DateTime<Utc>>, D::Error> {
        let text = Option::<String>::deserialize(d)?;
        Ok(text
            .and_then(|t| DateTime::parse_from_rfc3339(&t).ok())
            .map(|t| t.with_timezone(&Utc)))
    }
}

impl Default for UpdateFile {
    fn default() -> Self {
        UpdateFile {
            auto: true,
            note_seen: false,
            checked_at: None,
            last_found: None,
            restart: None,
            extra: Default::default(),
        }
    }
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

pub fn load(fs: &dyn ProjectFs, dir: &Path) -> UpdateFile {
    match fs.read(&path(dir)) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            log("update: update.json unreadable, using the defaults");
            UpdateFile::default()
        }),
        Err(_) => UpdateFile::default(),
    }
}

pub fn save(fs: &dyn ProjectFs, dir: &Path, file: &UpdateFile) -> Result<()> {
    fs.create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let mut json = serde_json::to_string_pretty(file).expect("plain data");
    json.push('\n');
    fs.write_atomic(&path(dir), json.as_bytes())
}

pub fn is_newer(current: &Version, offered: &Version) -> bool {
    offered.cmp_precedence(current) == std::cmp::Ordering::Greater
}

pub fn channel(v: &Version) -> UpdateChannel {
    if v.pre.is_empty() {
        UpdateChannel::Stable
    } else {
        UpdateChannel::Alpha
    }
}

pub fn disabled_reason(profile_set: bool, debug: bool, windows: bool) -> Option<UpdateDisabled> {
    if profile_set {
        Some(UpdateDisabled::Profile)
    } else if debug {
        Some(UpdateDisabled::Debug)
    } else if !windows {
        Some(UpdateDisabled::Platform)
    } else {
        None
    }
}

pub fn disabled_here() -> Option<UpdateDisabled> {
    #[cfg(feature = "sync")]
    if crate::sync::preview_build() {
        return Some(UpdateDisabled::Platform);
    }
    disabled_reason(
        std::env::var_os("KALEM_PROFILE").is_some(),
        cfg!(debug_assertions),
        cfg!(windows),
    )
}

pub fn should_request(
    file: &UpdateFile,
    disabled: Option<UpdateDisabled>,
    manual: bool,
    now: DateTime<Utc>,
    running: &Version,
) -> bool {
    if disabled.is_some() {
        return false;
    }
    if manual {
        return true;
    }
    if !file.auto || !file.note_seen {
        return false;
    }
    let found_pending = file
        .last_found
        .as_deref()
        .and_then(|v| Version::parse(v).ok())
        .is_some_and(|v| is_newer(running, &v));
    match file.checked_at {
        None => true,
        Some(t) if t > now => true,
        Some(t) => now - t >= Duration::hours(CHECK_EVERY_HOURS) || found_pending,
    }
}

pub fn name_ok(url: &Url, flavour: Flavour) -> bool {
    url.path_segments()
        .and_then(|mut s| s.next_back())
        .is_some_and(|name| name.starts_with(flavour.setup_prefix()))
}

pub fn url_ok(url: &Url, endpoint: &Url) -> bool {
    let loopback = |u: &Url| matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if endpoint.scheme() == "http" && loopback(endpoint) {
        return url.origin() == endpoint.origin();
    }
    url.scheme() == "https"
        && url
            .host_str()
            .is_some_and(|h| h == "kalem.ink" || h.ends_with(".kalem.ink"))
        && url.port().is_none()
}

pub fn signed_file(signature: &str) -> Option<String> {
    use base64::Engine;
    let text = base64::engine::general_purpose::STANDARD
        .decode(signature.trim())
        .ok()?;
    let text = String::from_utf8(text).ok()?;
    let sig = minisign_verify::Signature::decode(&text).ok()?;
    sig.trusted_comment()
        .split('\t')
        .find_map(|part| part.strip_prefix("file:"))
        .map(str::to_string)
}

pub fn cut_notes(notes: &str) -> String {
    notes.chars().take(NOTES_MAX).collect()
}

#[derive(Debug, Clone)]
pub struct Found {
    pub version: Version,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
    pub url: Url,
    pub signature: String,
}

pub trait Source: Send + Sync {
    fn check(&self, running: &Version) -> std::result::Result<Option<Found>, UpdateFailure>;
    fn download(
        &self,
        found: &Found,
        progress: &mut dyn FnMut(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> std::result::Result<Vec<u8>, UpdateFailure>;
    fn endpoint(&self) -> Url;
}

pub type Clock = Box<dyn Fn() -> DateTime<Utc> + Send + Sync>;
pub type Sink = Box<dyn Fn(&UpdateStatus) + Send + Sync>;

struct Inner {
    file: UpdateFile,
    state: UpdateState,
    offer: Option<UpdateOffer>,
    progress: Option<UpdateProgress>,
    failure: Option<UpdateFailure>,
    bytes: Option<Vec<u8>>,
    checking: bool,
    manual: bool,
    cancel: Arc<AtomicBool>,
    last_progress_emit: Option<DateTime<Utc>>,
}

pub struct Engine {
    fs: Arc<dyn ProjectFs>,
    dir: PathBuf,
    running: Version,
    flavour: Flavour,
    disabled: Option<UpdateDisabled>,
    clock: Clock,
    sink: Sink,
    inner: Mutex<Inner>,
    done: Condvar,
}

impl Engine {
    pub fn new(
        fs: Arc<dyn ProjectFs>,
        dir: PathBuf,
        running: Version,
        flavour: Flavour,
        disabled: Option<UpdateDisabled>,
        clock: Clock,
        sink: Sink,
    ) -> Arc<Engine> {
        let file = load(fs.as_ref(), &dir);
        let state = if disabled.is_some() {
            UpdateState::Disabled
        } else {
            UpdateState::Idle
        };
        if let Some(d) = disabled {
            log(&format!("update: disabled ({})", disabled_word(d)));
        }
        Arc::new(Engine {
            fs,
            dir,
            running,
            flavour,
            disabled,
            clock,
            sink,
            inner: Mutex::new(Inner {
                file,
                state,
                offer: None,
                progress: None,
                failure: None,
                bytes: None,
                checking: false,
                manual: false,
                cancel: Arc::new(AtomicBool::new(false)),
                last_progress_emit: None,
            }),
            done: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn status_of(&self, i: &Inner) -> UpdateStatus {
        UpdateStatus {
            version: self.running.to_string(),
            channel: channel(&self.running),
            flavour: self.flavour,
            settings: UpdateSettings {
                auto: i.file.auto,
                note_seen: i.file.note_seen,
            },
            state: i.state,
            disabled: self.disabled,
            checked_at: i.file.checked_at.map(|t| t.to_rfc3339()),
            offer: i.offer.clone(),
            progress: i.progress,
            failure: i.failure,
        }
    }

    pub fn status(&self) -> UpdateStatus {
        self.status_of(&self.lock())
    }

    fn emit(&self, i: &Inner) {
        (self.sink)(&self.status_of(i));
    }

    fn save(&self, i: &Inner) {
        if save(self.fs.as_ref(), &self.dir, &i.file).is_err() {
            log("update: update.json not saved");
        }
    }

    pub fn set_settings(&self, patch: UpdateSettingsPatch) -> UpdateStatus {
        let mut i = self.lock();
        if let Some(a) = patch.auto {
            i.file.auto = a;
            if !a && !i.manual && matches!(i.state, UpdateState::Downloading) {
                i.cancel.store(true, Ordering::SeqCst);
            }
        }
        if let Some(n) = patch.note_seen {
            i.file.note_seen = n;
        }
        self.save(&i);
        self.emit(&i);
        self.status_of(&i)
    }

    pub fn check(self: &Arc<Self>, source: Arc<dyn Source>, manual: bool) -> UpdateStatus {
        let mut i = self.lock();
        if self.disabled.is_some() {
            return self.status_of(&i);
        }
        if i.checking {
            if manual {
                i.manual = true;
            }
            while i.checking {
                i = self.done.wait(i).unwrap_or_else(|p| p.into_inner());
            }
            return self.status_of(&i);
        }
        match i.state {
            UpdateState::Downloading => {
                if manual {
                    i.manual = true;
                }
                return self.status_of(&i);
            }
            UpdateState::Ready | UpdateState::Installing => return self.status_of(&i),
            _ => {}
        }
        if !should_request(
            &i.file,
            self.disabled,
            manual,
            (self.clock)(),
            &self.running,
        ) {
            return self.status_of(&i);
        }
        i.checking = true;
        i.manual = manual;
        i.state = UpdateState::Checking;
        i.failure = None;
        i.offer = None;
        i.progress = None;
        self.emit(&i);
        drop(i);

        let result = source.check(&self.running);

        let mut i = self.lock();
        let now = (self.clock)();
        let mut download: Option<Found> = None;
        match result {
            Err(f) => {
                if f.reached_server() {
                    i.file.checked_at = Some(now);
                }
                i.state = UpdateState::Failed;
                i.failure = Some(f);
                log(&format!("update: check failed ({})", failure_word(f)));
            }
            Ok(None) => {
                i.file.checked_at = Some(now);
                i.file.last_found = None;
                i.state = UpdateState::None;
                log("update: up to date");
            }
            Ok(Some(found)) if !is_newer(&self.running, &found.version) => {
                i.file.checked_at = Some(now);
                i.file.last_found = None;
                i.state = UpdateState::None;
                log("update: up to date");
            }
            Ok(Some(found)) => {
                i.file.checked_at = Some(now);
                let refusal = if !url_ok(&found.url, &source.endpoint()) {
                    Some(UpdateFailure::BadManifest)
                } else if !name_ok(&found.url, self.flavour) {
                    Some(UpdateFailure::WrongFlavour)
                } else {
                    None
                };
                let allowed = i.manual || (i.file.auto && i.file.note_seen);
                match refusal {
                    Some(f) => {
                        i.state = UpdateState::Failed;
                        i.failure = Some(f);
                        log(&format!(
                            "update: {} refused ({})",
                            found.version,
                            failure_word(f)
                        ));
                    }
                    None if !allowed => {
                        i.state = UpdateState::Idle;
                        log(
                            "update: automatic checks turned off during the check: not downloading",
                        );
                    }
                    None => {
                        i.file.last_found = Some(found.version.to_string());
                        i.state = UpdateState::Downloading;
                        i.offer = Some(UpdateOffer {
                            version: found.version.to_string(),
                            notes: None,
                            pub_date: found.pub_date.clone(),
                        });
                        i.progress = Some(UpdateProgress {
                            downloaded: 0,
                            total: None,
                        });
                        i.cancel = Arc::new(AtomicBool::new(false));
                        log(&format!("update: {} found, downloading", found.version));
                        download = Some(found);
                    }
                }
            }
        }
        i.checking = false;
        self.save(&i);
        self.emit(&i);
        let status = self.status_of(&i);
        let cancel = i.cancel.clone();
        drop(i);
        self.done.notify_all();
        if let Some(found) = download {
            let me = self.clone();
            std::thread::spawn(move || me.download(source, found, cancel));
        }
        status
    }

    fn download(&self, source: Arc<dyn Source>, found: Found, cancel: Arc<AtomicBool>) {
        let mut on_progress = |downloaded: u64, total: Option<u64>| {
            let mut i = self.lock();
            i.progress = Some(UpdateProgress { downloaded, total });
            let now = (self.clock)();
            let due = i
                .last_progress_emit
                .is_none_or(|t| now - t >= Duration::milliseconds(250));
            if due {
                i.last_progress_emit = Some(now);
                self.emit(&i);
            }
        };
        let result = source.download(&found, &mut on_progress, &cancel);
        let mut i = self.lock();
        if cancel.load(Ordering::SeqCst) {
            i.state = UpdateState::Idle;
            i.offer = None;
            i.progress = None;
            i.manual = false;
            log("update: download cancelled");
        } else {
            match result {
                Err(f) => {
                    i.state = UpdateState::Failed;
                    i.failure = Some(f);
                    i.progress = None;
                    i.file.last_found = None;
                    log(&format!("update: download failed ({})", failure_word(f)));
                }
                Ok(bytes) => {
                    let file_ok = signed_file(&found.signature)
                        .is_some_and(|f| f.starts_with(self.flavour.setup_prefix()));
                    if file_ok {
                        i.state = UpdateState::Ready;
                        i.bytes = Some(bytes);
                        if let Some(o) = i.offer.as_mut() {
                            o.notes = found.notes.as_deref().map(cut_notes);
                        }
                        log(&format!("update: {} ready", found.version));
                    } else {
                        i.state = UpdateState::Failed;
                        i.failure = Some(UpdateFailure::WrongFlavour);
                        i.progress = None;
                        i.file.last_found = None;
                        log(&format!(
                            "update: {} refused ({})",
                            found.version,
                            failure_word(UpdateFailure::WrongFlavour)
                        ));
                    }
                }
            }
            i.manual = false;
        }
        self.save(&i);
        self.emit(&i);
    }

    pub fn begin_install(&self, reopen: Option<String>) -> Option<(String, Vec<u8>)> {
        let mut i = self.lock();
        if i.state != UpdateState::Ready {
            return None;
        }
        let bytes = i.bytes.clone()?;
        let to = i.offer.as_ref()?.version.clone();
        i.file.restart = Some(RestartNote {
            from: self.running.to_string(),
            to: to.clone(),
            reopen,
        });
        i.state = UpdateState::Installing;
        i.failure = None;
        self.save(&i);
        self.emit(&i);
        Some((to, bytes))
    }

    pub fn install_failed(&self) -> UpdateStatus {
        let mut i = self.lock();
        i.file.restart = None;
        i.state = UpdateState::Ready;
        i.failure = Some(UpdateFailure::Install);
        self.save(&i);
        self.emit(&i);
        log("update: the installer didn't start");
        self.status_of(&i)
    }

    pub fn take_restart(&self) -> Option<UpdateRestart> {
        let mut i = self.lock();
        let note = i.file.restart.take()?;
        let ok = Version::parse(&note.to).is_ok_and(|to| to == self.running);
        if ok {
            i.file.last_found = None;
        }
        self.save(&i);
        Some(UpdateRestart {
            from: note.from,
            to: note.to,
            ok,
            reopen: note.reopen,
        })
    }
}

pub fn prune_temp(temp: &Path, app_name: &str, min_age: std::time::Duration) -> usize {
    let prefix = format!("{app_name}-");
    let Ok(entries) = std::fs::read_dir(temp) else {
        return 0;
    };
    let mut removed = 0;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with(&prefix) || !name.contains("-updater-") {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= min_age);
        if old && e.path().is_dir() && std::fs::remove_dir_all(e.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(desktop)]
pub fn failure_of(e: &tauri_plugin_updater::Error) -> UpdateFailure {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Minisign(_)
        | E::Base64(_)
        | E::SignatureUtf8(_)
        | E::SignedVersionMismatch { .. }
        | E::MissingSignedVersion => UpdateFailure::BadSignature,
        E::ReleaseNotFound => UpdateFailure::Server,
        E::Serialization(_)
        | E::Semver(_)
        | E::UrlParse(_)
        | E::TargetNotFound(_)
        | E::TargetsNotFound(_)
        | E::InvalidUpdaterFormat => UpdateFailure::BadManifest,
        E::Reqwest(r) if r.is_decode() => UpdateFailure::BadManifest,
        E::Reqwest(r) if r.is_connect() || r.is_timeout() => UpdateFailure::Offline,
        E::Reqwest(_) | E::Network(_) => UpdateFailure::Download,
        E::Io(_) => UpdateFailure::Io,
        _ => UpdateFailure::Server,
    }
}

#[cfg(desktop)]
pub fn download_failure_of(e: &tauri_plugin_updater::Error) -> UpdateFailure {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Reqwest(r) if r.is_connect() || r.is_timeout() => UpdateFailure::Offline,
        E::Reqwest(_) | E::Network(_) => UpdateFailure::Download,
        other => failure_of(other),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallRefusal {
    NotReady,
    Busy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    Started,
    FailedBeforeHook(UpdateStatus),
    FailedAfterHook,
}

pub struct InstallSteps<'a> {
    pub close: Box<dyn FnOnce() + 'a>,
    pub save: Box<dyn FnOnce() + 'a>,
    pub run: Box<dyn FnOnce(Vec<u8>) -> std::result::Result<(), ()> + 'a>,
    pub hook_ran: Box<dyn Fn() -> bool + 'a>,
}

pub fn install_sequence(
    engine: &Engine,
    reopen: Option<String>,
    busy: bool,
    steps: InstallSteps<'_>,
) -> std::result::Result<InstallOutcome, InstallRefusal> {
    if engine.status().state != UpdateState::Ready {
        return Err(InstallRefusal::NotReady);
    }
    if busy {
        return Err(InstallRefusal::Busy);
    }
    let Some((_to, bytes)) = engine.begin_install(reopen) else {
        return Err(InstallRefusal::NotReady);
    };
    (steps.close)();
    (steps.save)();
    match (steps.run)(bytes) {
        Ok(()) => Ok(InstallOutcome::Started),
        Err(()) if (steps.hook_ran)() => Ok(InstallOutcome::FailedAfterHook),
        Err(()) => Ok(InstallOutcome::FailedBeforeHook(engine.install_failed())),
    }
}

pub fn failure_word(f: UpdateFailure) -> &'static str {
    match f {
        UpdateFailure::Offline => "offline",
        UpdateFailure::Server => "server",
        UpdateFailure::BadManifest => "bad_manifest",
        UpdateFailure::BadSignature => "bad_signature",
        UpdateFailure::WrongFlavour => "wrong_flavour",
        UpdateFailure::Download => "download",
        UpdateFailure::Install => "install",
        UpdateFailure::Io => "io",
    }
}

fn disabled_word(d: UpdateDisabled) -> &'static str {
    match d {
        UpdateDisabled::Profile => "profile",
        UpdateDisabled::Debug => "debug",
        UpdateDisabled::Platform => "platform",
    }
}
