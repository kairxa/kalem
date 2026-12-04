use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::fake::{Fake, Reply, Req};
use super::{FakeBrowser, TestAi, test_ai};
use crate::core::ai::book::{self, Book};
use crate::core::ai::memfile;
use crate::core::ai::model::*;
use crate::core::fs::StdFs;
use crate::core::project::Project;

pub const STASIUN: &str = "k7f3q2xd";
pub const ROOFTOP: &str = "r8w1n0te";
pub const CAFE: &str = "h8n2v5qa";
pub const EKI: &str = "e5k1m3wz";
pub const KEDATANGAN: &str = "c2m9v4pa";
pub const DEPARTURE: &str = "d4p7rt2e";

#[derive(Debug, Clone)]
pub enum Step {
    Text(String),
    Status(u16, Value),
    RetryAfter(u32),
    Stall,
}

pub struct Kit {
    pub tmp: tempfile::TempDir,
    pub root: PathBuf,
    pub p: Project,
    pub fake: Fake,
    pub t: TestAi,
    pub script: Arc<Mutex<VecDeque<Step>>>,
    pub default: Arc<Mutex<String>>,
}

fn ollama_stream(text: &str) -> Reply {
    let line = json!({"message": {"role": "assistant", "content": text}, "done": false});
    let end = json!({"message": {"role": "assistant", "content": ""}, "done": true,
        "prompt_eval_count": 100, "eval_count": 20});
    Reply::stream(&format!("{line}\n{end}\n"))
}

fn anthropic_stream(text: &str) -> Reply {
    let ev = |name: &str, v: Value| format!("event: {name}\ndata: {v}\n\n");
    let mut s = ev(
        "message_start",
        json!({"type": "message_start", "message": {"id": "m", "type": "message",
            "role": "assistant", "content": [], "usage": {"input_tokens": 90,
            "cache_creation_input_tokens": 0, "cache_read_input_tokens": 10, "output_tokens": 1}}}),
    );
    s.push_str(&ev(
        "content_block_delta",
        json!({"type": "content_block_delta", "index": 0,
            "delta": {"type": "text_delta", "text": text}}),
    ));
    s.push_str(&ev(
        "message_delta",
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"},
            "usage": {"output_tokens": 20}}),
    ));
    s.push_str(&ev("message_stop", json!({"type": "message_stop"})));
    Reply::stream(&s)
}

impl Kit {
    pub fn new() -> Kit {
        let (tmp, root, p) = super::memory::project();
        Self::with(tmp, root, p)
    }

    pub fn with(tmp: tempfile::TempDir, root: PathBuf, p: Project) -> Kit {
        let script: Arc<Mutex<VecDeque<Step>>> = Arc::default();
        let default = Arc::new(Mutex::new("[]".to_string()));
        let (s, d) = (script.clone(), default.clone());
        let fake = Fake::start(move |req| {
            if req.method == "GET" && req.path().ends_with("/models") {
                return Reply::json(200, json!({"data": [], "models": []}));
            }
            if req.path() == "/api/show" {
                return Reply::json(200, json!({"capabilities": ["completion"]}));
            }
            let step = s
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Step::Text(d.lock().unwrap().clone()));
            match step {
                Step::Text(t) if req.path() == "/api/chat" => ollama_stream(&t),
                Step::Text(t) => anthropic_stream(&t),
                Step::Status(code, body) => Reply::json(code, body),
                Step::RetryAfter(secs) => {
                    Reply::json(429, json!({"error": {"type": "rate_limit_error"}}))
                        .with_header("retry-after", &secs.to_string())
                }
                Step::Stall => Reply::Stall { first: Vec::new() },
            }
        });
        let t = test_ai(fake.net(), FakeBrowser::idle());
        t.ai.settings_set(&AiSettingsPatch {
            ollama_endpoint: Some(fake.url.clone()),
            ..Default::default()
        })
        .unwrap();
        Kit {
            tmp,
            root,
            p,
            fake,
            t,
            script,
            default,
        }
    }

    pub fn push(&self, steps: impl IntoIterator<Item = Step>) {
        self.script.lock().unwrap().extend(steps);
    }

    pub fn replies(&self, texts: &[&str]) {
        self.push(texts.iter().map(|t| Step::Text(t.to_string())));
    }

    pub fn book(&self) -> Book {
        book::from_project(&self.p, &StdFs).unwrap()
    }

    pub fn ollama() -> AiModelRef {
        AiModelRef {
            provider: AiProviderId::Ollama,
            model: "llama3.2".into(),
        }
    }

    pub fn anthropic(&self) -> AiModelRef {
        self.t
            .ai
            .key_set(AiProviderId::Anthropic, "sk-ant-test")
            .unwrap();
        AiModelRef {
            provider: AiProviderId::Anthropic,
            model: "claude-haiku-4-5".into(),
        }
    }

    pub fn grant(&self, p: AiProviderId, sends: &[AiSend]) {
        let b = self.book();
        self.t
            .ai
            .consent_grant(&b.project_id, p, sends, b.has_lore())
            .unwrap();
    }

    pub fn grant_all(&self, p: AiProviderId) {
        use AiSend::*;
        self.grant(
            p,
            &[SceneTitles, SceneText, Synopses, CodexEntries, LoreEntries],
        );
    }

    pub fn estimate(&self, model: &AiModelRef, task: &AiTask) -> AiTaskEstimate {
        self.t
            .ai
            .task_estimate(&self.book(), &self.root, model, task)
            .unwrap()
    }

    pub fn run(&self, model: &AiModelRef, task: &AiTask) -> AiTaskAnswer {
        self.run_with(model, task, &mut |_| {}).unwrap()
    }

    pub fn run_with(
        &self,
        model: &AiModelRef,
        task: &AiTask,
        progress: &mut dyn FnMut(AiTaskProgress),
    ) -> crate::core::Result<AiTaskAnswer> {
        self.t
            .ai
            .run_task(&self.book(), &self.root, model, task, 7, progress)
    }

    pub fn chats(&self) -> Vec<Req> {
        self.fake
            .requests()
            .into_iter()
            .filter(|r| r.path() == "/api/chat" || r.path() == "/v1/messages")
            .collect()
    }

    pub fn memory(&self, id: &str, summary: &str, who: &[&str], fresh: bool) -> SceneMemory {
        let b = self.book();
        let s = b.scene(id).unwrap();
        let m = SceneMemory {
            v: 1,
            id: id.into(),
            hash: if fresh {
                memfile::hash(&s.title, &s.body)
            } else {
                "0".repeat(64)
            },
            provider: AiProviderId::Ollama,
            model: "llama3.2".into(),
            built: "2026-10-25T10:00:00+07:00".into(),
            summary: summary.into(),
            who: who
                .iter()
                .map(|n| AiMemoryRef {
                    id: None,
                    name: Some(n.to_string()),
                })
                .collect(),
            place: Vec::new(),
            when: Some("malam".into()),
            changes: vec!["Kai pergi.".into()],
            entries: Vec::new(),
            tokens: AiTokens::default(),
            shape: None,
        };
        let dir = memfile::scenes_dir(&self.root);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(memfile::file_path(&self.root, id), memfile::to_bytes(&m)).unwrap();
        m
    }

    pub fn tree(&self) -> BTreeMap<String, Vec<u8>> {
        crate::core::tests::project_files(&self.root)
    }
}

pub fn sent(r: &Req) -> (String, Option<String>, String, Option<u64>) {
    let b = r.json();
    if r.path() == "/api/chat" {
        let msgs = b["messages"].as_array().unwrap();
        let text = |m: &Value| m["content"].as_str().unwrap().to_string();
        let shared = (msgs.len() == 3).then(|| text(&msgs[1]));
        (
            text(&msgs[0]),
            shared,
            text(msgs.last().unwrap()),
            b["options"]["num_predict"].as_u64(),
        )
    } else {
        let sys = b["system"].as_array().unwrap();
        (
            sys[0]["text"].as_str().unwrap().into(),
            sys.get(1).map(|s| s["text"].as_str().unwrap().to_string()),
            b["messages"][0]["content"].as_str().unwrap().into(),
            b["max_tokens"].as_u64(),
        )
    }
}

pub fn synopsis(ids: &[&str]) -> AiTask {
    AiTask::Synopsis {
        ids: ids.iter().map(|s| s.to_string()).collect(),
    }
}

pub fn continuity(ids: &[&str]) -> AiTask {
    AiTask::Continuity {
        ids: ids.iter().map(|s| s.to_string()).collect(),
        range: None,
    }
}

pub fn feedback(id: &str) -> AiTask {
    AiTask::Feedback {
        id: id.into(),
        range: None,
        focus: None,
    }
}

pub fn edit(id: &str) -> AiTask {
    AiTask::Edit {
        id: id.into(),
        range: None,
        instruction: None,
    }
}

pub fn ask(q: &str) -> AiTask {
    AiTask::Ask { question: q.into() }
}

pub fn every_kind() -> Vec<AiTask> {
    crate::core::ai::tasks::ALL
        .iter()
        .map(|k| match k {
            AiTaskKind::Synopsis => synopsis(&[STASIUN]),
            AiTaskKind::Continuity => continuity(&[STASIUN]),
            AiTaskKind::Feedback => feedback(STASIUN),
            AiTaskKind::Edit => edit(STASIUN),
            AiTaskKind::Ask => ask("Who waits at Gambir?"),
            AiTaskKind::Codex => AiTask::Codex {},
        })
        .collect()
}
