use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Duration as StdDuration;

use base64::Engine as _;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use url::Url;
use zip::ZipArchive;

use crate::core::fs::{ProjectFs, io_err};
use crate::core::research::net::install_crypto_provider;
use crate::core::thesaurus::{ThesaurusIndex, ThesaurusResult};
use crate::core::{Error, Result, log};

pub const PACKS_DIR: &str = "packs";
pub const STATE_FILE: &str = "packs.json";
pub const MANIFEST_URL: &str = "https://updates.kalem.ink/packs.json";
pub const USER_AGENT: &str = "kalem-packs";
pub const DOWNLOAD_CAP: u64 = 32 * 1024 * 1024;
pub const WASM_ENTRY_NAME: &str = "kalem_harper.wasm";
pub const ID_GRAMMAR_ENTRY_NAME: &str = "id_grammar.json";
const MAX_WASM_BYTES: u64 = 24 * 1024 * 1024;
const MAX_ID_GRAMMAR_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ID_GRAMMAR_ENTRIES: usize = 20_000;
const MAX_ID_GRAMMAR_TOKEN_CHARS: usize = 128;
const MAX_CUSTOM_WORDS: usize = 5000;
const MAX_IGNORED_RULES: usize = 500;
const WASM_MAGIC: [u8; 8] = [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum PackId {
    EnThesaurus,
    EnGrammar,
    IdThesaurus,
    IdGrammar,
}

impl PackId {
    pub const ALL: [PackId; 4] = [
        PackId::EnThesaurus,
        PackId::EnGrammar,
        PackId::IdThesaurus,
        PackId::IdGrammar,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            PackId::EnThesaurus => "en-thesaurus",
            PackId::EnGrammar => "en-grammar",
            PackId::IdThesaurus => "id-thesaurus",
            PackId::IdGrammar => "id-grammar",
        }
    }

    pub fn file_prefix(self) -> &'static str {
        match self {
            PackId::EnThesaurus => "en-thesaurus_",
            PackId::EnGrammar => "en-grammar_",
            PackId::IdThesaurus => "id-thesaurus_",
            PackId::IdGrammar => "id-grammar_",
        }
    }

    pub fn archive_name(self) -> String {
        format!("{}.zip", self.slug())
    }

    pub fn min_version(self) -> &'static str {
        match self {
            PackId::EnThesaurus => "2025.1",
            PackId::EnGrammar => "3.2.0",
            PackId::IdThesaurus => "2026.1",
            PackId::IdGrammar => "1.0.0",
        }
    }
}

fn version_at_least(candidate: &str, floor: &str) -> bool {
    let parse = |s: &str| -> Option<Vec<u64>> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return None;
        }
        trimmed
            .split('.')
            .map(|part| part.parse::<u64>().ok())
            .collect()
    };
    let (Some(a), Some(b)) = (parse(candidate), parse(floor)) else {
        return false;
    };
    let len = a.len().max(b.len());
    for i in 0..len {
        let av = *a.get(i).unwrap_or(&0);
        let bv = *b.get(i).unwrap_or(&0);
        if av != bv {
            return av > bv;
        }
    }
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PackState {
    NotInstalled,
    Downloading,
    Installed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PackFailure {
    Offline,
    Server,
    BadManifest,
    BadSignature,
    Download,
    InvalidPack,
    Io,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PackProgress {
    #[ts(type = "number")]
    pub downloaded: u64,
    #[ts(type = "number | null")]
    pub total: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PackInfo {
    pub id: PackId,
    pub state: PackState,
    pub version: Option<String>,
    pub available_version: Option<String>,
    #[ts(type = "number | null")]
    pub installed_bytes: Option<u64>,
    #[ts(type = "number | null")]
    pub download_bytes: Option<u64>,
    pub progress: Option<PackProgress>,
    pub failure: Option<PackFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PacksStatus {
    pub packs: Vec<PackInfo>,
    pub custom_words: Vec<String>,
    pub ignored_rules: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledPackMeta {
    pub version: String,
    pub bytes: u64,
    pub blake3: String,
    pub installed_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacksStateFile {
    #[serde(default)]
    pub installed: BTreeMap<PackId, InstalledPackMeta>,
    #[serde(default)]
    pub custom_words: Vec<String>,
    #[serde(default)]
    pub ignored_rules: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PackManifest {
    pub packs: HashMap<String, PackManifestEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PackManifestEntry {
    pub version: String,
    pub url: String,
    pub signature: String,
    #[serde(default)]
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct PackOffer {
    pub version: String,
    pub url: Url,
    pub signature: String,
    pub bytes: Option<u64>,
}

pub trait PackSource: Send + Sync {
    fn fetch_manifest(&self) -> std::result::Result<PackManifest, PackFailure>;
    fn download(
        &self,
        url: &Url,
        progress: &mut dyn FnMut(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> std::result::Result<Vec<u8>, PackFailure>;
    fn endpoint(&self) -> Url;
}

pub struct HttpPackSource {
    endpoint: Url,
}

impl HttpPackSource {
    pub fn new(endpoint: Url) -> Self {
        Self { endpoint }
    }

    pub fn production() -> Self {
        Self::new(Url::parse(MANIFEST_URL).expect("valid pack manifest URL"))
    }

    fn client(&self) -> std::result::Result<reqwest::blocking::Client, PackFailure> {
        install_crypto_provider();
        reqwest::blocking::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(StdDuration::from_secs(20))
            .timeout(StdDuration::from_secs(600))
            .tcp_keepalive(StdDuration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| PackFailure::Offline)
    }
}

impl PackSource for HttpPackSource {
    fn fetch_manifest(&self) -> std::result::Result<PackManifest, PackFailure> {
        let client = self.client()?;
        let response = client
            .get(self.endpoint.clone())
            .send()
            .map_err(|e| classify_reqwest(&e))?;
        if !response.status().is_success() {
            return Err(PackFailure::Server);
        }
        let mut bytes = Vec::new();
        response
            .take(512 * 1024)
            .read_to_end(&mut bytes)
            .map_err(|_| PackFailure::Download)?;
        serde_json::from_slice(&bytes).map_err(|_| PackFailure::BadManifest)
    }

    fn download(
        &self,
        url: &Url,
        progress: &mut dyn FnMut(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> std::result::Result<Vec<u8>, PackFailure> {
        let client = self.client()?;
        let mut response = client
            .get(url.clone())
            .send()
            .map_err(|e| classify_reqwest(&e))?;
        if !response.status().is_success() {
            return Err(PackFailure::Server);
        }
        let total = response.content_length();
        if total.is_some_and(|len| len > DOWNLOAD_CAP) {
            return Err(PackFailure::Download);
        }
        let mut out = Vec::with_capacity(total.unwrap_or(0).min(DOWNLOAD_CAP) as usize);
        let mut buf = [0u8; 32 * 1024];
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(PackFailure::Download);
            }
            let n = response.read(&mut buf).map_err(|_| PackFailure::Download)?;
            if n == 0 {
                break;
            }
            if (out.len() + n) as u64 > DOWNLOAD_CAP {
                return Err(PackFailure::Download);
            }
            out.extend_from_slice(&buf[..n]);
            progress(out.len() as u64, total);
        }
        if total.is_some_and(|len| out.len() as u64 != len) {
            return Err(PackFailure::Download);
        }
        Ok(out)
    }

    fn endpoint(&self) -> Url {
        self.endpoint.clone()
    }
}

fn classify_reqwest(err: &reqwest::Error) -> PackFailure {
    if err.is_connect() || err.is_timeout() {
        PackFailure::Offline
    } else if err.is_decode() {
        PackFailure::BadManifest
    } else {
        PackFailure::Download
    }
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

pub fn decode_pubkey(raw: &str) -> std::result::Result<minisign_verify::PublicKey, PackFailure> {
    let trimmed = raw.trim();
    if let Ok(pk) = minisign_verify::PublicKey::decode(trimmed) {
        return Ok(pk);
    }
    let unwrapped = base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .ok_or(PackFailure::BadSignature)?;
    minisign_verify::PublicKey::decode(unwrapped.trim()).map_err(|_| PackFailure::BadSignature)
}

pub fn decode_signature(raw: &str) -> std::result::Result<minisign_verify::Signature, PackFailure> {
    let trimmed = raw.trim();
    if let Ok(sig) = minisign_verify::Signature::decode(trimmed) {
        return Ok(sig);
    }
    let unwrapped = base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .ok_or(PackFailure::BadSignature)?;
    minisign_verify::Signature::decode(unwrapped.trim()).map_err(|_| PackFailure::BadSignature)
}

pub fn verify_pack_signature(
    pubkey_raw: &str,
    signature_raw: &str,
    bytes: &[u8],
    id: PackId,
    expected_version: Option<&str>,
) -> std::result::Result<String, PackFailure> {
    let pk = decode_pubkey(pubkey_raw)?;
    let sig = decode_signature(signature_raw)?;
    pk.verify(bytes, &sig, false)
        .map_err(|_| PackFailure::BadSignature)?;

    let mut signed_file: Option<&str> = None;
    let mut signed_version: Option<&str> = None;
    for part in sig.trusted_comment().split('\t') {
        if let Some(file) = part.strip_prefix("file:") {
            signed_file = Some(file);
        } else if let Some(ver) = part.strip_prefix("version:") {
            signed_version = Some(ver);
        }
    }

    let file_ok =
        signed_file.is_some_and(|f| f.starts_with(id.file_prefix()) && f.ends_with(".zip"));
    if !file_ok {
        return Err(PackFailure::BadSignature);
    }
    let version = signed_version
        .filter(|v| !v.trim().is_empty())
        .ok_or(PackFailure::BadSignature)?;
    if !version_at_least(version, id.min_version()) {
        return Err(PackFailure::BadSignature);
    }
    if let Some(expected) = expected_version
        && version != expected
    {
        return Err(PackFailure::BadSignature);
    }
    Ok(version.to_string())
}

pub fn validate_pack_payload(id: PackId, zip_bytes: &[u8]) -> std::result::Result<(), PackFailure> {
    match id {
        PackId::EnThesaurus | PackId::IdThesaurus => {
            ThesaurusIndex::from_zip_bytes(zip_bytes).map_err(|_| PackFailure::InvalidPack)?;
            Ok(())
        }
        PackId::EnGrammar => {
            extract_wasm_from_zip(zip_bytes).map_err(|_| PackFailure::InvalidPack)?;
            Ok(())
        }
        PackId::IdGrammar => {
            extract_id_grammar_from_zip(zip_bytes).map_err(|_| PackFailure::InvalidPack)?;
            Ok(())
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct RawIdGrammar {
    v: u32,
    kata_baku: BTreeMap<String, String>,
    kata_baku_phrases: BTreeMap<String, String>,
    di_locations: Vec<String>,
    di_valid_words: Vec<String>,
    di_verbs: Vec<String>,
    pleonasms: Vec<[String; 2]>,
    plural_quantifiers: Vec<String>,
    lexical_reduplications: Vec<String>,
    dialogue_tags: Vec<String>,
    crutch_words: Vec<String>,
    stopwords: Vec<String>,
}

fn check_id_token(s: &str) -> bool {
    !s.is_empty()
        && s == s.trim()
        && s.chars().count() <= MAX_ID_GRAMMAR_TOKEN_CHARS
        && !s.chars().any(char::is_control)
}

fn check_id_list(list: &[String]) -> bool {
    !list.is_empty()
        && list.len() <= MAX_ID_GRAMMAR_ENTRIES
        && list.iter().all(|s| check_id_token(s))
}

pub fn extract_id_grammar_from_zip(zip_bytes: &[u8]) -> Result<String> {
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|_| Error::Invalid("invalid Indonesian grammar pack archive".into()))?;
    let entry = archive
        .by_name(ID_GRAMMAR_ENTRY_NAME)
        .map_err(|_| Error::Invalid("Indonesian grammar pack is missing id_grammar.json".into()))?;
    if entry.size() > MAX_ID_GRAMMAR_BYTES {
        return Err(Error::Invalid(
            "Indonesian grammar pack exceeds size limit".into(),
        ));
    }
    let mut out = Vec::with_capacity(entry.size().min(MAX_ID_GRAMMAR_BYTES) as usize);
    entry
        .take(MAX_ID_GRAMMAR_BYTES + 1)
        .read_to_end(&mut out)
        .map_err(|_| Error::Invalid("could not read Indonesian grammar data".into()))?;
    if out.len() as u64 > MAX_ID_GRAMMAR_BYTES {
        return Err(Error::Invalid(
            "Indonesian grammar pack exceeds size limit".into(),
        ));
    }
    let text = String::from_utf8(out)
        .map_err(|_| Error::Invalid("Indonesian grammar pack is not valid UTF-8".into()))?;
    let parsed: RawIdGrammar = serde_json::from_str(&text)
        .map_err(|_| Error::Invalid("Indonesian grammar pack JSON is invalid".into()))?;
    let maps_ok = !parsed.kata_baku.is_empty()
        && parsed.kata_baku.len() <= MAX_ID_GRAMMAR_ENTRIES
        && parsed
            .kata_baku
            .iter()
            .all(|(k, v)| check_id_token(k) && check_id_token(v))
        && parsed.kata_baku_phrases.len() <= MAX_ID_GRAMMAR_ENTRIES
        && parsed
            .kata_baku_phrases
            .iter()
            .all(|(k, v)| check_id_token(k) && check_id_token(v));
    let pleonasms_ok = !parsed.pleonasms.is_empty()
        && parsed.pleonasms.len() <= MAX_ID_GRAMMAR_ENTRIES
        && parsed
            .pleonasms
            .iter()
            .all(|[a, b]| check_id_token(a) && check_id_token(b));
    let lists_ok = check_id_list(&parsed.di_locations)
        && check_id_list(&parsed.di_valid_words)
        && check_id_list(&parsed.di_verbs)
        && check_id_list(&parsed.plural_quantifiers)
        && check_id_list(&parsed.lexical_reduplications)
        && check_id_list(&parsed.dialogue_tags)
        && check_id_list(&parsed.crutch_words)
        && check_id_list(&parsed.stopwords);
    if parsed.v != 1 || !maps_ok || !pleonasms_ok || !lists_ok {
        return Err(Error::Invalid(
            "Indonesian grammar pack schema or bounds check failed".into(),
        ));
    }
    serde_json::to_string(&parsed)
        .map_err(|_| Error::Invalid("could not serialize Indonesian grammar pack".into()))
}

pub fn extract_wasm_from_zip(zip_bytes: &[u8]) -> Result<Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|_| Error::Invalid("invalid grammar pack archive".into()))?;
    let entry = archive
        .by_name(WASM_ENTRY_NAME)
        .map_err(|_| Error::Invalid("grammar pack is missing kalem_harper.wasm".into()))?;
    if entry.size() > MAX_WASM_BYTES {
        return Err(Error::Invalid(
            "grammar pack wasm exceeds size limit".into(),
        ));
    }
    let mut out = Vec::with_capacity(entry.size().min(MAX_WASM_BYTES) as usize);
    entry
        .take(MAX_WASM_BYTES + 1)
        .read_to_end(&mut out)
        .map_err(|_| Error::Invalid("could not read grammar wasm".into()))?;
    if out.len() as u64 > MAX_WASM_BYTES || out.len() < WASM_MAGIC.len() || out[..8] != WASM_MAGIC {
        return Err(Error::Invalid("invalid wasm binary in grammar pack".into()));
    }
    Ok(out)
}

pub type Clock = Box<dyn Fn() -> DateTime<Utc> + Send + Sync>;
pub type Sink = Box<dyn Fn(&PacksStatus) + Send + Sync>;

struct PackRuntime {
    state: PackState,
    available_version: Option<String>,
    download_bytes: Option<u64>,
    progress: Option<PackProgress>,
    failure: Option<PackFailure>,
    cancel: Arc<AtomicBool>,
    last_emit: Option<DateTime<Utc>>,
}

struct Inner {
    file: PacksStateFile,
    runtime: BTreeMap<PackId, PackRuntime>,
    en_thesaurus_gen: u64,
    id_thesaurus_gen: u64,
}

pub struct PackEngine {
    fs: Arc<dyn ProjectFs>,
    dir: PathBuf,
    pubkey: String,
    clock: Clock,
    sink: Sink,
    inner: Mutex<Inner>,
    en_thesaurus: RwLock<Option<Arc<ThesaurusIndex>>>,
    id_thesaurus: RwLock<Option<Arc<ThesaurusIndex>>>,
}

fn file_exists(fs: &dyn ProjectFs, path: &Path) -> bool {
    fs.stat(path).ok().flatten().is_some_and(|e| e.is_file)
}

impl PackEngine {
    pub fn new(
        fs: Arc<dyn ProjectFs>,
        app_data_dir: PathBuf,
        pubkey: String,
        clock: Clock,
        sink: Sink,
    ) -> Arc<Self> {
        let dir = app_data_dir.join(PACKS_DIR);
        let mut file = load_state(fs.as_ref(), &dir);
        let mut runtime = BTreeMap::new();
        for id in PackId::ALL {
            let exists = file_exists(fs.as_ref(), &dir.join(id.archive_name()));
            if !exists {
                file.installed.remove(&id);
            }
            let state = if exists && file.installed.contains_key(&id) {
                PackState::Installed
            } else {
                PackState::NotInstalled
            };
            runtime.insert(
                id,
                PackRuntime {
                    state,
                    available_version: None,
                    download_bytes: None,
                    progress: None,
                    failure: None,
                    cancel: Arc::new(AtomicBool::new(false)),
                    last_emit: None,
                },
            );
        }
        Arc::new(Self {
            fs,
            dir,
            pubkey,
            clock,
            sink,
            inner: Mutex::new(Inner {
                file,
                runtime,
                en_thesaurus_gen: 0,
                id_thesaurus_gen: 0,
            }),
            en_thesaurus: RwLock::new(None),
            id_thesaurus: RwLock::new(None),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn archive_path(&self, id: PackId) -> PathBuf {
        self.dir.join(id.archive_name())
    }

    fn status_of(&self, i: &Inner) -> PacksStatus {
        let packs = PackId::ALL
            .into_iter()
            .map(|id| {
                let rt = &i.runtime[&id];
                let meta = i.file.installed.get(&id);
                PackInfo {
                    id,
                    state: rt.state,
                    version: meta.map(|m| m.version.clone()),
                    available_version: rt.available_version.clone(),
                    installed_bytes: meta.map(|m| m.bytes),
                    download_bytes: rt.download_bytes,
                    progress: rt.progress,
                    failure: rt.failure,
                }
            })
            .collect();
        PacksStatus {
            packs,
            custom_words: i.file.custom_words.clone(),
            ignored_rules: i.file.ignored_rules.clone(),
        }
    }

    fn emit(&self, i: &Inner) {
        (self.sink)(&self.status_of(i));
    }

    fn save(&self, i: &Inner) -> Result<()> {
        save_state(self.fs.as_ref(), &self.dir, &i.file)
    }

    pub fn status(&self) -> PacksStatus {
        self.status_of(&self.lock())
    }

    pub fn start_download(
        self: &Arc<Self>,
        id: PackId,
        source: Arc<dyn PackSource>,
    ) -> PacksStatus {
        let mut i = self.lock();
        if i.runtime[&id].state == PackState::Downloading {
            return self.status_of(&i);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        if let Some(rt) = i.runtime.get_mut(&id) {
            rt.state = PackState::Downloading;
            rt.failure = None;
            rt.progress = Some(PackProgress {
                downloaded: 0,
                total: None,
            });
            rt.cancel = cancel.clone();
            rt.last_emit = None;
        }
        self.emit(&i);
        let status = self.status_of(&i);
        drop(i);

        let me = self.clone();
        std::thread::spawn(move || me.run_download(id, source, cancel));
        status
    }

    pub fn download_blocking(&self, id: PackId, source: &dyn PackSource) -> PacksStatus {
        let cancel = {
            let mut i = self.lock();
            if i.runtime[&id].state == PackState::Downloading {
                return self.status_of(&i);
            }
            let cancel = Arc::new(AtomicBool::new(false));
            if let Some(rt) = i.runtime.get_mut(&id) {
                rt.state = PackState::Downloading;
                rt.failure = None;
                rt.progress = Some(PackProgress {
                    downloaded: 0,
                    total: None,
                });
                rt.cancel = cancel.clone();
                rt.last_emit = None;
            }
            self.emit(&i);
            cancel
        };
        self.run_download_inner(id, source, &cancel);
        self.status()
    }

    fn run_download(&self, id: PackId, source: Arc<dyn PackSource>, cancel: Arc<AtomicBool>) {
        self.run_download_inner(id, source.as_ref(), &cancel);
    }

    fn run_download_inner(&self, id: PackId, source: &dyn PackSource, cancel: &AtomicBool) {
        let offer = match self.resolve_offer(id, source) {
            Ok(offer) => offer,
            Err(failure) => {
                self.finish_failure(id, failure, cancel.load(Ordering::SeqCst));
                return;
            }
        };
        {
            let mut i = self.lock();
            if let Some(rt) = i.runtime.get_mut(&id) {
                rt.available_version = Some(offer.version.clone());
                rt.download_bytes = offer.bytes;
                rt.progress = Some(PackProgress {
                    downloaded: 0,
                    total: offer.bytes,
                });
            }
            self.emit(&i);
        }

        let mut on_progress = |downloaded: u64, total: Option<u64>| {
            let mut i = self.lock();
            let now = (self.clock)();
            if let Some(rt) = i.runtime.get_mut(&id) {
                rt.progress = Some(PackProgress {
                    downloaded,
                    total: total.or(offer.bytes),
                });
                let due = rt
                    .last_emit
                    .is_none_or(|t| now - t >= Duration::milliseconds(250));
                if due {
                    rt.last_emit = Some(now);
                    self.emit(&i);
                }
            }
        };

        let bytes = match source.download(&offer.url, &mut on_progress, cancel) {
            Ok(bytes) => bytes,
            Err(failure) => {
                self.finish_failure(id, failure, cancel.load(Ordering::SeqCst));
                return;
            }
        };
        if cancel.load(Ordering::SeqCst) {
            self.finish_failure(id, PackFailure::Download, true);
            return;
        }
        let version = match verify_pack_signature(
            &self.pubkey,
            &offer.signature,
            &bytes,
            id,
            Some(&offer.version),
        ) {
            Ok(v) => v,
            Err(failure) => {
                self.finish_failure(id, failure, false);
                return;
            }
        };
        if let Err(failure) = validate_pack_payload(id, &bytes) {
            self.finish_failure(id, failure, false);
            return;
        }
        if let Err(failure) = self.commit_pack(id, &version, &bytes, Some(cancel)) {
            self.finish_failure(id, failure, cancel.load(Ordering::SeqCst));
        }
    }

    fn resolve_offer(
        &self,
        id: PackId,
        source: &dyn PackSource,
    ) -> std::result::Result<PackOffer, PackFailure> {
        let manifest = source.fetch_manifest()?;
        let entry = manifest
            .packs
            .get(id.slug())
            .ok_or(PackFailure::BadManifest)?;
        let url = Url::parse(entry.url.trim()).map_err(|_| PackFailure::BadManifest)?;
        if !url_ok(&url, &source.endpoint()) {
            return Err(PackFailure::BadManifest);
        }
        let name_ok = url
            .path_segments()
            .and_then(|mut s| s.next_back())
            .is_some_and(|n| n.starts_with(id.file_prefix()) && n.ends_with(".zip"));
        if !name_ok
            || entry.version.trim().is_empty()
            || !version_at_least(entry.version.trim(), id.min_version())
            || entry.signature.trim().is_empty()
        {
            return Err(PackFailure::BadManifest);
        }
        Ok(PackOffer {
            version: entry.version.trim().to_string(),
            url,
            signature: entry.signature.clone(),
            bytes: entry.bytes,
        })
    }

    fn finish_failure(&self, id: PackId, failure: PackFailure, cancelled: bool) {
        let mut i = self.lock();
        let installed = i.file.installed.contains_key(&id);
        if let Some(rt) = i.runtime.get_mut(&id) {
            rt.progress = None;
            if cancelled {
                rt.state = if installed {
                    PackState::Installed
                } else {
                    PackState::NotInstalled
                };
                rt.failure = None;
            } else {
                rt.state = if installed {
                    PackState::Installed
                } else {
                    PackState::Failed
                };
                rt.failure = Some(failure);
            }
        }
        self.emit(&i);
    }

    fn commit_pack(
        &self,
        id: PackId,
        version: &str,
        bytes: &[u8],
        cancel: Option<&AtomicBool>,
    ) -> std::result::Result<(), PackFailure> {
        let digest = blake3::hash(bytes).to_hex().to_string();
        let now = (self.clock)().to_rfc3339();
        let mut i = self.lock();
        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            return Err(PackFailure::Download);
        }
        self.fs
            .create_dir_all(&self.dir)
            .map_err(|_| PackFailure::Io)?;
        self.fs
            .write_atomic(&self.archive_path(id), bytes)
            .map_err(|_| PackFailure::Io)?;

        match id {
            PackId::EnThesaurus => {
                i.en_thesaurus_gen = i.en_thesaurus_gen.wrapping_add(1);
                let mut slot = self.en_thesaurus.write().unwrap_or_else(|p| p.into_inner());
                *slot = None;
            }
            PackId::IdThesaurus => {
                i.id_thesaurus_gen = i.id_thesaurus_gen.wrapping_add(1);
                let mut slot = self.id_thesaurus.write().unwrap_or_else(|p| p.into_inner());
                *slot = None;
            }
            PackId::EnGrammar | PackId::IdGrammar => {}
        }

        i.file.installed.insert(
            id,
            InstalledPackMeta {
                version: version.to_string(),
                bytes: bytes.len() as u64,
                blake3: digest,
                installed_at: now,
            },
        );
        if let Some(rt) = i.runtime.get_mut(&id) {
            rt.state = PackState::Installed;
            rt.progress = None;
            rt.failure = None;
        }
        self.save(&i).map_err(|_| PackFailure::Io)?;
        self.emit(&i);
        Ok(())
    }

    pub fn cancel(&self, id: PackId) -> PacksStatus {
        let i = self.lock();
        if i.runtime[&id].state == PackState::Downloading {
            i.runtime[&id].cancel.store(true, Ordering::SeqCst);
        }
        self.status_of(&i)
    }

    pub fn import_local(
        &self,
        id: PackId,
        pack_path: &Path,
        sig_path: Option<&Path>,
    ) -> Result<PacksStatus> {
        if self.lock().runtime[&id].state == PackState::Downloading {
            return Err(Error::Invalid("pack download is in progress".into()));
        }
        let bytes = self
            .fs
            .read_max(pack_path, DOWNLOAD_CAP)
            .map_err(|e| io_err(pack_path, e))?;
        if bytes.len() as u64 > DOWNLOAD_CAP {
            return Err(Error::Invalid("pack file exceeds size limit".into()));
        }
        let default_sig = PathBuf::from(format!("{}.sig", pack_path.to_string_lossy()));
        let sig_file = sig_path.unwrap_or(&default_sig);
        let sig_bytes = self
            .fs
            .read_max(sig_file, 16 * 1024)
            .map_err(|_| Error::Invalid("missing signature file (.sig) beside the pack".into()))?;
        let sig_str = String::from_utf8(sig_bytes)
            .map_err(|_| Error::Invalid("signature file is not valid UTF-8".into()))?;

        let version = verify_pack_signature(&self.pubkey, &sig_str, &bytes, id, None)
            .map_err(|_| Error::Invalid("pack signature could not be verified".into()))?;
        validate_pack_payload(id, &bytes)
            .map_err(|_| Error::Invalid("pack archive is damaged or incompatible".into()))?;
        self.commit_pack(id, &version, &bytes, None)
            .map_err(|_| Error::Invalid("could not save verified pack".into()))?;
        Ok(self.status())
    }

    pub fn remove(&self, id: PackId) -> Result<PacksStatus> {
        let mut i = self.lock();
        if i.runtime[&id].state == PackState::Downloading {
            return Err(Error::Invalid("pack download is in progress".into()));
        }
        let path = self.archive_path(id);
        if file_exists(self.fs.as_ref(), &path) {
            self.fs.remove_file(&path).map_err(|e| io_err(&path, e))?;
        }
        match id {
            PackId::EnThesaurus => {
                i.en_thesaurus_gen = i.en_thesaurus_gen.wrapping_add(1);
                let mut slot = self.en_thesaurus.write().unwrap_or_else(|p| p.into_inner());
                *slot = None;
            }
            PackId::IdThesaurus => {
                i.id_thesaurus_gen = i.id_thesaurus_gen.wrapping_add(1);
                let mut slot = self.id_thesaurus.write().unwrap_or_else(|p| p.into_inner());
                *slot = None;
            }
            PackId::EnGrammar | PackId::IdGrammar => {}
        }
        i.file.installed.remove(&id);
        if let Some(rt) = i.runtime.get_mut(&id) {
            rt.state = PackState::NotInstalled;
            rt.progress = None;
            rt.failure = None;
        }
        self.save(&i)?;
        self.emit(&i);
        Ok(self.status_of(&i))
    }

    pub fn read_wasm_base64(&self, id: PackId) -> Result<String> {
        if id != PackId::EnGrammar {
            return Err(Error::Invalid("only the grammar pack provides wasm".into()));
        }
        let (expected_hash, expected_bytes) = {
            let i = self.lock();
            i.file
                .installed
                .get(&id)
                .map(|m| (m.blake3.clone(), m.bytes))
                .ok_or_else(|| Error::NotFound("grammar pack is not installed".into()))?
        };
        let path = self.archive_path(id);
        if !file_exists(self.fs.as_ref(), &path) {
            return Err(Error::NotFound("grammar pack is not installed".into()));
        }
        let zip_bytes = self
            .fs
            .read_max(&path, DOWNLOAD_CAP)
            .map_err(|e| io_err(&path, e))?;
        if zip_bytes.len() as u64 != expected_bytes
            || blake3::hash(&zip_bytes).to_hex().as_str() != expected_hash
        {
            return Err(Error::Invalid(
                "installed grammar pack failed integrity check".into(),
            ));
        }
        let wasm = extract_wasm_from_zip(&zip_bytes)?;
        Ok(base64::engine::general_purpose::STANDARD.encode(wasm))
    }

    pub fn read_grammar_json(&self, id: PackId) -> Result<String> {
        if id != PackId::IdGrammar {
            return Err(Error::Invalid(
                "only the Indonesian grammar pack provides json rules".into(),
            ));
        }
        let (expected_hash, expected_bytes) = {
            let i = self.lock();
            i.file
                .installed
                .get(&id)
                .map(|m| (m.blake3.clone(), m.bytes))
                .ok_or_else(|| Error::NotFound("Indonesian grammar pack is not installed".into()))?
        };
        let path = self.archive_path(id);
        if !file_exists(self.fs.as_ref(), &path) {
            return Err(Error::NotFound(
                "Indonesian grammar pack is not installed".into(),
            ));
        }
        let zip_bytes = self
            .fs
            .read_max(&path, DOWNLOAD_CAP)
            .map_err(|e| io_err(&path, e))?;
        if zip_bytes.len() as u64 != expected_bytes
            || blake3::hash(&zip_bytes).to_hex().as_str() != expected_hash
        {
            return Err(Error::Invalid(
                "installed Indonesian grammar pack failed integrity check".into(),
            ));
        }
        extract_id_grammar_from_zip(&zip_bytes)
    }

    fn load_thesaurus(&self, id: PackId) -> Result<Option<Arc<ThesaurusIndex>>> {
        let (epoch, expected_hash, expected_bytes) = {
            let i = self.lock();
            let Some(meta) = i.file.installed.get(&id) else {
                return Ok(None);
            };
            let epoch = match id {
                PackId::EnThesaurus => i.en_thesaurus_gen,
                PackId::IdThesaurus => i.id_thesaurus_gen,
                _ => return Ok(None),
            };
            (epoch, meta.blake3.clone(), meta.bytes)
        };
        let cache = match id {
            PackId::EnThesaurus => &self.en_thesaurus,
            PackId::IdThesaurus => &self.id_thesaurus,
            _ => return Ok(None),
        };
        if let Some(index) = cache
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .cloned()
        {
            return Ok(Some(index));
        }
        let path = self.archive_path(id);
        if !file_exists(self.fs.as_ref(), &path) {
            return Ok(None);
        }
        let zip_bytes = self
            .fs
            .read_max(&path, DOWNLOAD_CAP)
            .map_err(|e| io_err(&path, e))?;
        if zip_bytes.len() as u64 != expected_bytes
            || blake3::hash(&zip_bytes).to_hex().as_str() != expected_hash
        {
            return Err(Error::Invalid(
                "installed thesaurus pack failed integrity check".into(),
            ));
        }
        let index = Arc::new(ThesaurusIndex::from_zip_bytes(&zip_bytes)?);
        let i = self.lock();
        let current_gen = match id {
            PackId::EnThesaurus => i.en_thesaurus_gen,
            PackId::IdThesaurus => i.id_thesaurus_gen,
            _ => return Ok(Some(index)),
        };
        if current_gen == epoch && i.file.installed.contains_key(&id) {
            let mut slot = cache.write().unwrap_or_else(|p| p.into_inner());
            *slot = Some(index.clone());
        }
        Ok(Some(index))
    }

    pub fn lookup_thesaurus(&self, word: &str, lang: Option<&str>) -> Result<ThesaurusResult> {
        let norm_lang = match lang.map(str::trim) {
            Some("id") => Some("id"),
            Some("en") => Some("en"),
            _ => None,
        };
        let order = if norm_lang == Some("id") {
            [(PackId::IdThesaurus, "id"), (PackId::EnThesaurus, "en")]
        } else {
            [(PackId::EnThesaurus, "en"), (PackId::IdThesaurus, "id")]
        };
        let mut first_empty: Option<ThesaurusResult> = None;
        let mut first_err: Option<Error> = None;
        for (pack_id, pack_lang) in order {
            let index = match self.load_thesaurus(pack_id) {
                Ok(Some(idx)) => idx,
                Ok(None) => continue,
                Err(err) => {
                    if first_err.is_none() {
                        first_err = Some(err);
                    }
                    continue;
                }
            };
            let res = index.lookup_with_lang(word, pack_lang);
            if !res.senses.is_empty() {
                return Ok(res);
            }
            if first_empty.is_none() {
                first_empty = Some(res);
            }
        }
        if let Some(empty) = first_empty {
            return Ok(empty);
        }
        if let Some(err) = first_err {
            return Err(err);
        }
        Ok(ThesaurusResult {
            query: word.trim().to_string(),
            lemma: None,
            installed: false,
            lang: norm_lang.map(str::to_string),
            senses: Vec::new(),
        })
    }

    pub fn add_custom_word(&self, word: &str) -> Result<PacksStatus> {
        let cleaned = word.trim();
        if cleaned.is_empty() || cleaned.chars().count() > 80 {
            return Err(Error::Invalid("invalid dictionary word".into()));
        }
        let mut i = self.lock();
        let lower = cleaned.to_lowercase();
        if !i
            .file
            .custom_words
            .iter()
            .any(|w| w.to_lowercase() == lower)
        {
            if i.file.custom_words.len() >= MAX_CUSTOM_WORDS {
                return Err(Error::Invalid("personal dictionary is full".into()));
            }
            i.file.custom_words.push(cleaned.to_string());
            i.file.custom_words.sort_by_key(|w| w.to_lowercase());
            self.save(&i)?;
            self.emit(&i);
        }
        Ok(self.status_of(&i))
    }

    pub fn remove_custom_word(&self, word: &str) -> Result<PacksStatus> {
        let lower = word.trim().to_lowercase();
        let mut i = self.lock();
        let before = i.file.custom_words.len();
        i.file.custom_words.retain(|w| w.to_lowercase() != lower);
        if i.file.custom_words.len() != before {
            self.save(&i)?;
            self.emit(&i);
        }
        Ok(self.status_of(&i))
    }

    pub fn ignore_rule(&self, rule: &str) -> Result<PacksStatus> {
        let cleaned = rule.trim();
        if cleaned.is_empty() || cleaned.len() > 80 {
            return Err(Error::Invalid("invalid rule name".into()));
        }
        let mut i = self.lock();
        if !i.file.ignored_rules.iter().any(|r| r == cleaned) {
            if i.file.ignored_rules.len() >= MAX_IGNORED_RULES {
                return Err(Error::Invalid("ignored rules limit reached".into()));
            }
            i.file.ignored_rules.push(cleaned.to_string());
            i.file.ignored_rules.sort();
            self.save(&i)?;
            self.emit(&i);
        }
        Ok(self.status_of(&i))
    }

    pub fn restore_rule(&self, rule: &str) -> Result<PacksStatus> {
        let cleaned = rule.trim();
        let mut i = self.lock();
        let before = i.file.ignored_rules.len();
        i.file.ignored_rules.retain(|r| r != cleaned);
        if i.file.ignored_rules.len() != before {
            self.save(&i)?;
            self.emit(&i);
        }
        Ok(self.status_of(&i))
    }
}

fn load_state(fs: &dyn ProjectFs, dir: &Path) -> PacksStateFile {
    match fs.read(&dir.join(STATE_FILE)) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let _ = fs.write_atomic(&dir.join("packs.json.corrupt"), &bytes);
            log("packs: packs.json unreadable, backed up to packs.json.corrupt");
            PacksStateFile::default()
        }),
        Err(_) => PacksStateFile::default(),
    }
}

fn save_state(fs: &dyn ProjectFs, dir: &Path, state: &PacksStateFile) -> Result<()> {
    fs.create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let mut json = serde_json::to_string_pretty(state).expect("serializable pack state");
    json.push('\n');
    fs.write_atomic(&dir.join(STATE_FILE), json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fs::StdFs;
    use crate::core::thesaurus::build_fixture_zip;
    use std::io::Write;
    use std::process::Command;

    const SAMPLE_JSON: &str = r#"{
        "v": 1,
        "s": [["a", ["calm", "serene", "quiet"], "not agitated", ["stormy"]]],
        "i": {"calm": [0], "serene": [0], "quiet": [0]}
    }"#;

    fn build_wasm_zip(wasm: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut buf));
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            writer.start_file(WASM_ENTRY_NAME, opts).unwrap();
            writer.write_all(wasm).unwrap();
            writer.finish().unwrap();
        }
        buf
    }

    fn test_pubkey() -> String {
        include_str!("../../tests/fixtures/update/test.key.pub")
            .trim()
            .to_string()
    }

    fn sign_with_fixture_key(bytes: &[u8], filename: &str, version: &str) -> Option<String> {
        let key_path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/update/test.key");
        let tmp = tempfile::tempdir().ok()?;
        let data_path = tmp.path().join(filename);
        std::fs::write(&data_path, bytes).ok()?;
        let out = Command::new("bun")
            .args([
                "x",
                "tauri",
                "signer",
                "sign",
                "--app-version",
                version,
                "-f",
            ])
            .arg(&key_path)
            .arg(&data_path)
            .env("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", "")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let sig_path = tmp.path().join(format!("{filename}.sig"));
        std::fs::read_to_string(sig_path).ok()
    }

    struct FakeSource {
        endpoint: Url,
        manifest: std::result::Result<PackManifest, PackFailure>,
        payload: std::result::Result<Vec<u8>, PackFailure>,
    }

    impl PackSource for FakeSource {
        fn fetch_manifest(&self) -> std::result::Result<PackManifest, PackFailure> {
            self.manifest.clone()
        }

        fn download(
            &self,
            _url: &Url,
            progress: &mut dyn FnMut(u64, Option<u64>),
            cancel: &AtomicBool,
        ) -> std::result::Result<Vec<u8>, PackFailure> {
            if cancel.load(Ordering::SeqCst) {
                return Err(PackFailure::Download);
            }
            let bytes = self.payload.clone()?;
            progress(bytes.len() as u64, Some(bytes.len() as u64));
            Ok(bytes)
        }

        fn endpoint(&self) -> Url {
            self.endpoint.clone()
        }
    }

    #[test]
    fn url_policy_allows_kalem_https_and_loopback_only() {
        let prod = Url::parse(MANIFEST_URL).unwrap();
        assert!(url_ok(
            &Url::parse("https://dl.kalem.ink/packs/en-thesaurus/1.0.0/en-thesaurus_1.0.0.zip")
                .unwrap(),
            &prod
        ));
        assert!(!url_ok(
            &Url::parse("http://dl.kalem.ink/packs/en-thesaurus/1.0.0/en-thesaurus_1.0.0.zip")
                .unwrap(),
            &prod
        ));
        assert!(!url_ok(
            &Url::parse("https://evil.example/en-thesaurus_1.0.0.zip").unwrap(),
            &prod
        ));
        let local = Url::parse("http://127.0.0.1:47614/packs.json").unwrap();
        assert!(url_ok(
            &Url::parse("http://127.0.0.1:47614/en-thesaurus_1.0.0.zip").unwrap(),
            &local
        ));
        assert!(!url_ok(
            &Url::parse("http://127.0.0.1:9999/en-thesaurus_1.0.0.zip").unwrap(),
            &local
        ));
    }

    #[test]
    fn custom_words_and_ignored_rules_persist_and_dedupe() {
        let dir = tempfile::tempdir().unwrap();
        let engine = PackEngine::new(
            Arc::new(StdFs),
            dir.path().to_path_buf(),
            test_pubkey(),
            Box::new(Utc::now),
            Box::new(|_| {}),
        );

        let s1 = engine.add_custom_word("  Kairxa ").unwrap();
        assert_eq!(s1.custom_words, vec!["Kairxa"]);
        let s2 = engine.add_custom_word("kairxa").unwrap();
        assert_eq!(s2.custom_words, vec!["Kairxa"]);
        let s3 = engine.ignore_rule("LongSentences").unwrap();
        assert_eq!(s3.ignored_rules, vec!["LongSentences"]);

        let reloaded = PackEngine::new(
            Arc::new(StdFs),
            dir.path().to_path_buf(),
            test_pubkey(),
            Box::new(Utc::now),
            Box::new(|_| {}),
        );
        let status = reloaded.status();
        assert_eq!(status.custom_words, vec!["Kairxa"]);
        assert_eq!(status.ignored_rules, vec!["LongSentences"]);

        assert!(
            reloaded
                .remove_custom_word("KAIRXA")
                .unwrap()
                .custom_words
                .is_empty()
        );
        assert!(
            reloaded
                .restore_rule("LongSentences")
                .unwrap()
                .ignored_rules
                .is_empty()
        );
    }

    #[test]
    fn lookup_when_not_installed_and_after_commit_and_remove() {
        let dir = tempfile::tempdir().unwrap();
        let engine = PackEngine::new(
            Arc::new(StdFs),
            dir.path().to_path_buf(),
            test_pubkey(),
            Box::new(Utc::now),
            Box::new(|_| {}),
        );

        let before = engine.lookup_thesaurus("calm", None).unwrap();
        assert!(!before.installed);
        assert!(before.senses.is_empty());

        let zip = build_fixture_zip(SAMPLE_JSON);
        engine
            .commit_pack(PackId::EnThesaurus, "2025.1", &zip, None)
            .unwrap();

        let found = engine.lookup_thesaurus("calm", None).unwrap();
        assert!(found.installed);
        assert_eq!(found.lang.as_deref(), Some("en"));
        assert_eq!(found.senses.len(), 1);
        assert!(found.senses[0].synonyms.contains(&"serene".to_string()));

        let removed = engine.remove(PackId::EnThesaurus).unwrap();
        assert_eq!(removed.packs[0].state, PackState::NotInstalled);
        let after = engine.lookup_thesaurus("calm", None).unwrap();
        assert!(!after.installed);
        assert!(after.senses.is_empty());
    }

    fn build_id_grammar_zip(json: &str) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut buf));
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            writer.start_file(ID_GRAMMAR_ENTRY_NAME, opts).unwrap();
            writer.write_all(json.as_bytes()).unwrap();
            writer.finish().unwrap();
        }
        buf
    }

    const SAMPLE_ID_GRAMMAR: &str = r#"{
        "v": 1,
        "kata_baku": {"praktek": "praktik"},
        "kata_baku_phrases": {"olah raga": "olahraga"},
        "di_locations": ["rumah"],
        "di_valid_words": ["diri"],
        "di_verbs": ["makan"],
        "pleonasms": [["agar supaya", "agar"]],
        "plural_quantifiers": ["para"],
        "lexical_reduplications": ["kupu-kupu"],
        "dialogue_tags": ["katanya"],
        "crutch_words": ["tiba-tiba"],
        "stopwords": ["yang"]
    }"#;

    const SAMPLE_ID_THESAURUS: &str = r#"{
        "v": 2,
        "s": [["v", ["menatap", "memandang"], "melihat lekat", ["melengos"], [], "baku", "lekat dan penuh perhatian"]],
        "i": {"menatap": [0], "memandang": [0]}
    }"#;

    #[test]
    fn indonesian_packs_validate_read_integrity_and_dual_thesaurus_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let engine = PackEngine::new(
            Arc::new(StdFs),
            dir.path().to_path_buf(),
            test_pubkey(),
            Box::new(Utc::now),
            Box::new(|_| {}),
        );

        let bad_id = build_id_grammar_zip(r#"{"v": 2}"#);
        assert_eq!(
            validate_pack_payload(PackId::IdGrammar, &bad_id),
            Err(PackFailure::InvalidPack)
        );
        let control_id =
            build_id_grammar_zip(&SAMPLE_ID_GRAMMAR.replace("praktek", "prak\u{0007}tek"));
        assert_eq!(
            validate_pack_payload(PackId::IdGrammar, &control_id),
            Err(PackFailure::InvalidPack)
        );

        let good_id = build_id_grammar_zip(SAMPLE_ID_GRAMMAR);
        assert_eq!(validate_pack_payload(PackId::IdGrammar, &good_id), Ok(()));
        engine
            .commit_pack(PackId::IdGrammar, "1.0.0", &good_id, None)
            .unwrap();
        let json = engine.read_grammar_json(PackId::IdGrammar).unwrap();
        assert!(json.contains("\"praktek\""));
        assert!(engine.read_grammar_json(PackId::EnGrammar).is_err());

        std::fs::write(
            dir.path()
                .join(PACKS_DIR)
                .join(PackId::IdGrammar.archive_name()),
            b"tampered",
        )
        .unwrap();
        assert!(engine.read_grammar_json(PackId::IdGrammar).is_err());

        let en_zip = build_fixture_zip(SAMPLE_JSON);
        let id_zip = build_fixture_zip(SAMPLE_ID_THESAURUS);
        engine
            .commit_pack(PackId::IdThesaurus, "2026.1", &id_zip, None)
            .unwrap();
        let id_only = engine.lookup_thesaurus("menatap", Some("id")).unwrap();
        assert!(id_only.installed);
        assert_eq!(id_only.lang.as_deref(), Some("id"));
        assert_eq!(id_only.senses[0].register.as_deref(), Some("baku"));
        assert_eq!(
            id_only.senses[0].nuance.as_deref(),
            Some("lekat dan penuh perhatian")
        );

        let fallback = engine.lookup_thesaurus("menatapnya", None).unwrap();
        assert_eq!(fallback.lang.as_deref(), Some("id"));
        assert_eq!(fallback.lemma.as_deref(), Some("menatap"));

        engine
            .commit_pack(PackId::EnThesaurus, "2025.1", &en_zip, None)
            .unwrap();
        let en_hit = engine.lookup_thesaurus("calm", Some("en")).unwrap();
        assert_eq!(en_hit.lang.as_deref(), Some("en"));
        let cross_hit = engine.lookup_thesaurus("menatap", Some("en")).unwrap();
        assert_eq!(cross_hit.lang.as_deref(), Some("id"));
    }

    #[test]
    fn grammar_wasm_validation_and_base64_read() {
        let dir = tempfile::tempdir().unwrap();
        let engine = PackEngine::new(
            Arc::new(StdFs),
            dir.path().to_path_buf(),
            test_pubkey(),
            Box::new(Utc::now),
            Box::new(|_| {}),
        );

        let bad_zip = build_wasm_zip(b"not-wasm-at-all");
        assert_eq!(
            validate_pack_payload(PackId::EnGrammar, &bad_zip),
            Err(PackFailure::InvalidPack)
        );

        let good_zip = build_wasm_zip(&WASM_MAGIC);
        assert_eq!(validate_pack_payload(PackId::EnGrammar, &good_zip), Ok(()));
        engine
            .commit_pack(PackId::EnGrammar, "3.2.0", &good_zip, None)
            .unwrap();
        let b64 = engine.read_wasm_base64(PackId::EnGrammar).unwrap();
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        assert_eq!(decoded, WASM_MAGIC);

        std::fs::write(
            dir.path()
                .join(PACKS_DIR)
                .join(PackId::EnGrammar.archive_name()),
            b"tampered",
        )
        .unwrap();
        assert!(engine.read_wasm_base64(PackId::EnGrammar).is_err());
    }

    #[test]
    fn version_floor_rejects_rollback() {
        assert!(version_at_least(
            "2025.1",
            PackId::EnThesaurus.min_version()
        ));
        assert!(version_at_least(
            "2025.2",
            PackId::EnThesaurus.min_version()
        ));
        assert!(!version_at_least(
            "2024.9",
            PackId::EnThesaurus.min_version()
        ));
        assert!(version_at_least("3.2.0", PackId::EnGrammar.min_version()));
        assert!(!version_at_least("3.1.9", PackId::EnGrammar.min_version()));
        assert!(version_at_least(
            "2026.1",
            PackId::IdThesaurus.min_version()
        ));
        assert!(!version_at_least(
            "2025.9",
            PackId::IdThesaurus.min_version()
        ));
        assert!(version_at_least("1.0.0", PackId::IdGrammar.min_version()));
        assert!(!version_at_least("0.9.9", PackId::IdGrammar.min_version()));
    }

    #[test]
    fn refuses_bad_signature_and_bad_manifest_on_download() {
        let dir = tempfile::tempdir().unwrap();
        let engine = PackEngine::new(
            Arc::new(StdFs),
            dir.path().to_path_buf(),
            test_pubkey(),
            Box::new(Utc::now),
            Box::new(|_| {}),
        );

        let bad_sig_source = FakeSource {
            endpoint: Url::parse(MANIFEST_URL).unwrap(),
            manifest: Ok(PackManifest {
                packs: HashMap::from([(
                    "en-thesaurus".into(),
                    PackManifestEntry {
                        version: "2025.1".into(),
                        url:
                            "https://dl.kalem.ink/packs/en-thesaurus/2025.1/en-thesaurus_2025.1.zip"
                                .into(),
                        signature: "garbage-sig".into(),
                        bytes: Some(100),
                    },
                )]),
            }),
            payload: Ok(build_fixture_zip(SAMPLE_JSON)),
        };

        let status = engine.download_blocking(PackId::EnThesaurus, &bad_sig_source);
        assert_eq!(status.packs[0].state, PackState::Failed);
        assert_eq!(status.packs[0].failure, Some(PackFailure::BadSignature));

        let bad_host_source = FakeSource {
            endpoint: Url::parse(MANIFEST_URL).unwrap(),
            manifest: Ok(PackManifest {
                packs: HashMap::from([(
                    "en-thesaurus".into(),
                    PackManifestEntry {
                        version: "2025.1".into(),
                        url: "https://evil.example/en-thesaurus_2025.1.zip".into(),
                        signature: "sig".into(),
                        bytes: Some(100),
                    },
                )]),
            }),
            payload: Ok(build_fixture_zip(SAMPLE_JSON)),
        };
        let status2 = engine.download_blocking(PackId::EnThesaurus, &bad_host_source);
        assert_eq!(status2.packs[0].failure, Some(PackFailure::BadManifest));
    }

    #[test]
    fn signed_pack_verifies_and_rejects_tampering_and_wrong_pack() {
        let zip = build_fixture_zip(SAMPLE_JSON);
        let Some(sig) = sign_with_fixture_key(&zip, "en-thesaurus_2025.1.zip", "2025.1") else {
            return;
        };
        let pubkey = test_pubkey();
        assert_eq!(
            verify_pack_signature(&pubkey, &sig, &zip, PackId::EnThesaurus, Some("2025.1")),
            Ok("2025.1".to_string())
        );
        assert_eq!(
            verify_pack_signature(&pubkey, &sig, &zip, PackId::EnGrammar, Some("2025.1")),
            Err(PackFailure::BadSignature)
        );
        assert_eq!(
            verify_pack_signature(&pubkey, &sig, &zip, PackId::IdThesaurus, Some("2025.1")),
            Err(PackFailure::BadSignature)
        );
        assert_eq!(
            verify_pack_signature(&pubkey, &sig, &zip, PackId::EnThesaurus, Some("2025.2")),
            Err(PackFailure::BadSignature)
        );
        let mut tampered = zip.clone();
        tampered[0] ^= 0xff;
        assert_eq!(
            verify_pack_signature(
                &pubkey,
                &sig,
                &tampered,
                PackId::EnThesaurus,
                Some("2025.1")
            ),
            Err(PackFailure::BadSignature)
        );
    }
}
