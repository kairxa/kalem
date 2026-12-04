use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::log::log;
use super::model::{AiCustomModel, AiModelRef, AiOpenrouterRoute, AiProviderId, AiSend};
use crate::core::fs::{ProjectFs, io_err};
use crate::core::{Error, Result};

pub const FILE: &str = "ai.json";
pub const DEFAULT_OLLAMA: &str = "http://127.0.0.1:11434";

fn one() -> u32 {
    1
}

fn default_endpoint() -> String {
    DEFAULT_OLLAMA.to_string()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatgptSaved {
    pub client_id: String,
    #[serde(default)]
    pub sub: Option<String>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub plan_usage: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EndpointSaved {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub format: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiFile {
    #[serde(default = "one")]
    pub v: u32,
    #[serde(default)]
    pub host_id: String,
    #[serde(default)]
    pub model: Option<AiModelRef>,
    #[serde(default = "default_endpoint")]
    pub ollama_endpoint: String,
    #[serde(default)]
    pub keep_fresh: bool,
    #[serde(default)]
    pub custom: Vec<AiCustomModel>,
    #[serde(default)]
    pub consents: BTreeMap<String, Vec<AiProviderId>>,
    #[serde(default)]
    pub chatgpt: Option<ChatgptSaved>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub consent_sends: BTreeMap<String, BTreeMap<AiProviderId, Vec<AiSend>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openrouter: Option<AiOpenrouterRoute>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub endpoints: Vec<EndpointSaved>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for AiFile {
    fn default() -> Self {
        AiFile {
            v: 1,
            host_id: String::new(),
            model: None,
            ollama_endpoint: default_endpoint(),
            keep_fresh: false,
            custom: Vec::new(),
            consents: BTreeMap::new(),
            chatgpt: None,
            consent_sends: BTreeMap::new(),
            openrouter: None,
            endpoints: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

impl AiFile {
    pub fn endpoint(&self) -> Option<&EndpointSaved> {
        self.endpoints.first()
    }
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

pub fn load(fs: &dyn ProjectFs, dir: &Path) -> Result<AiFile> {
    let p = path(dir);
    let mut file = match fs.read(&p) {
        Ok(bytes) => match parse(&bytes) {
            Some(file) => file,
            None => {
                let aside = dir.join(format!("{FILE}.bad-{}", unix_secs()));
                log("ai.json unreadable: moved aside, starting fresh");
                fs.rename(&p, &aside)?;
                AiFile::default()
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => AiFile::default(),
        Err(e) => return Err(io_err(&p, e)),
    };
    if !is_host_id(&file.host_id) {
        file.host_id = random_hex(16);
        save(fs, dir, &file)?;
    }
    Ok(file)
}

fn unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn parse(bytes: &[u8]) -> Option<AiFile> {
    let mut v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    lenient(v.as_object_mut()?);
    match serde_json::from_value::<AiFile>(v) {
        Ok(file) => Some(file),
        Err(e) => {
            log(&format!("ai.json unreadable (line {})", e.line()));
            None
        }
    }
}

fn lenient(o: &mut serde_json::Map<String, serde_json::Value>) {
    use serde_json::Value;
    fn reads<T: serde::de::DeserializeOwned>(v: &Value) -> bool {
        serde_json::from_value::<T>(v.clone()).is_ok()
    }
    if let Some(Value::Object(c)) = o.get_mut("consents") {
        for list in c.values_mut() {
            if let Value::Array(items) = list {
                items.retain(reads::<AiProviderId>);
            } else {
                *list = Value::Array(Vec::new());
            }
        }
        c.retain(|_, list| list.as_array().is_some_and(|a| !a.is_empty()));
    }
    if let Some(Value::Array(items)) = o.get_mut("custom") {
        items.retain(reads::<AiCustomModel>);
    }
    match o.get("endpoints") {
        Some(Value::Array(_)) => {
            if let Some(Value::Array(items)) = o.get_mut("endpoints") {
                items.retain(reads::<EndpointSaved>);
            }
        }
        Some(_) => {
            o.remove("endpoints");
        }
        None => {}
    }
    match o.get_mut("consent_sends") {
        Some(Value::Object(projects)) => {
            for by_provider in projects.values_mut() {
                let Value::Object(m) = by_provider else {
                    *by_provider = Value::Object(Default::default());
                    continue;
                };
                m.retain(|k, _| reads::<AiProviderId>(&Value::String(k.clone())));
                for list in m.values_mut() {
                    match list {
                        Value::Array(items) => items.retain(reads::<AiSend>),
                        other => *other = Value::Array(Vec::new()),
                    }
                }
            }
        }
        Some(_) => {
            o.remove("consent_sends");
        }
        None => {}
    }
    for (key, ok) in [
        ("model", reads::<Option<AiModelRef>> as fn(&Value) -> bool),
        ("chatgpt", reads::<Option<ChatgptSaved>>),
        ("openrouter", reads::<Option<AiOpenrouterRoute>>),
    ] {
        if o.get(key).is_some_and(|v| !ok(v)) {
            o.insert(key.into(), Value::Null);
        }
    }
}

pub fn save(fs: &dyn ProjectFs, dir: &Path, file: &AiFile) -> Result<()> {
    fs.create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let mut json = serde_json::to_string_pretty(file).expect("plain data");
    json.push('\n');
    fs.write_atomic(&path(dir), json.as_bytes())
}

fn is_host_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn random_hex(n: usize) -> String {
    random_bytes(n).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn random_bytes(n: usize) -> Vec<u8> {
    use ring::rand::SecureRandom;
    let mut buf = vec![0u8; n];
    ring::rand::SystemRandom::new()
        .fill(&mut buf)
        .expect("the OS random source works");
    buf
}

pub fn parse_endpoint(raw: &str) -> Result<String> {
    let bad = || Error::Invalid("the endpoint must be http(s)://host[:port]".into());
    let raw = raw.trim();
    let url = reqwest::Url::parse(raw).map_err(|_| bad())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.path(), "" | "/")
        || raw.contains('@')
    {
        return Err(bad());
    }
    let host = url.host_str().ok_or_else(bad)?;
    Ok(match url.port() {
        Some(p) => format!("{}://{host}:{p}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

pub fn is_loopback(endpoint: &str) -> bool {
    reqwest::Url::parse(endpoint)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .is_some_and(|h| matches!(h.as_str(), "127.0.0.1" | "[::1]" | "::1" | "localhost"))
}

pub fn is_cloud(provider: AiProviderId, file: &AiFile) -> bool {
    match provider {
        AiProviderId::Ollama => !is_loopback(&file.ollama_endpoint),
        AiProviderId::Custom => file.endpoint().is_none_or(|e| !is_loopback(&e.base_url)),
        _ => true,
    }
}
