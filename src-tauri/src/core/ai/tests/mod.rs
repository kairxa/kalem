pub mod fake;

mod ask;
mod boundary;
mod chatgpt;
mod codex_suggest;
mod context;
mod custom;
mod edit;
mod estimate;
mod failures_m9b;
pub mod kit;
mod mcp_info;
mod memory;
mod models;
mod openrouter;
mod place;
mod privacy;
mod providers;
mod reasoning;
mod reply;
mod secrets;
mod settings;
mod synopsis;
mod tables;
mod tasks;
mod words;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use self::fake::Fake;
use crate::core::ai::Ai;
use crate::core::ai::http::Net;
use crate::core::ai::oauth::Browser;
use crate::core::ai::secrets::MemorySecrets;
use crate::core::fs::{ProjectFs, StdFs};

pub fn contract() -> serde_json::Value {
    let raw = std::fs::read_to_string(fixture("contract/ai.json")).unwrap();
    serde_json::from_str(&raw).unwrap()
}

pub fn fixture(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(rel)
}

pub fn stream(api: &str, crlf: bool) -> String {
    let s = std::fs::read_to_string(fixture(&format!("ai/streams/{api}.txt"))).unwrap();
    if crlf { s.replace('\n', "\r\n") } else { s }
}

pub struct FakeBrowser {
    pub opened: Mutex<Vec<String>>,
    then: Box<dyn Fn(String) + Send + Sync>,
}

impl FakeBrowser {
    pub fn new(then: impl Fn(String) + Send + Sync + 'static) -> Arc<FakeBrowser> {
        Arc::new(FakeBrowser {
            opened: Mutex::new(Vec::new()),
            then: Box::new(then),
        })
    }

    pub fn idle() -> Arc<FakeBrowser> {
        Self::new(|_| {})
    }

    pub fn following() -> Arc<FakeBrowser> {
        Self::new(|url| {
            std::thread::spawn(move || {
                let c = reqwest::blocking::Client::builder()
                    .no_proxy()
                    .build()
                    .unwrap();
                let _ = c.get(url).send().and_then(|r| r.text());
            });
        })
    }

    pub fn urls(&self) -> Vec<String> {
        self.opened.lock().unwrap().clone()
    }
}

impl Browser for FakeBrowser {
    fn open(&self, url: &str) -> Result<(), String> {
        self.opened.lock().unwrap().push(url.to_string());
        (self.then)(url.to_string());
        Ok(())
    }
}

pub struct TestAi {
    pub ai: Ai,
    pub secrets: Arc<MemorySecrets>,
    pub dir: tempfile::TempDir,
}

pub fn test_ai(net: Net, browser: Arc<FakeBrowser>) -> TestAi {
    test_ai_fs(net, browser, Arc::new(StdFs))
}

pub fn test_ai_fs(net: Net, browser: Arc<FakeBrowser>, fs: Arc<dyn ProjectFs>) -> TestAi {
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(MemorySecrets::new("kalem-ai-dev"));
    let mut ai = Ai::new(dir.path().join("app"), fs, secrets.clone(), net, browser);
    ai.chatgpt_available = true;
    TestAi { ai, secrets, dir }
}

pub fn with_fake(fake: &Fake) -> TestAi {
    test_ai(fake.net(), FakeBrowser::idle())
}

pub fn all_text(dir: &Path) -> String {
    let mut out = String::new();
    for entry in walk(dir) {
        if let Ok(b) = std::fs::read(&entry) {
            out.push_str(&String::from_utf8_lossy(&b));
            out.push('\n');
        }
    }
    out
}

pub fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out.sort();
    out
}
