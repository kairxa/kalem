use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};

use super::contract;
use super::fake::{Fake, Reply};
use super::kit::sent;
use super::{FakeBrowser, test_ai};
use crate::core::ai::book::{Book, Child, Entry, Folder, Scene};
use crate::core::ai::memfile;
use crate::core::ai::model::*;
use crate::core::ai::reasoning::HEADROOM;
use crate::core::ai::settings;
use crate::core::ai::tasks::{self, EstimateFacts, Facts};

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn opt(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().map(s).collect()
}

pub fn book_of(v: &Value) -> Book {
    let scenes: Vec<Scene> = v["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| Scene {
            id: s(&x["id"]),
            title: s(&x["title"]),
            body: s(&x["body"]),
            synopsis: opt(&x["synopsis"]),
            mentions: Vec::new(),
        })
        .collect();
    let entries = v["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| Entry {
            id: s(&e["id"]),
            kind: serde_json::from_value(e["kind"].clone()).unwrap(),
            custom_kind: None,
            title: s(&e["title"]),
            aliases: strings(&e["aliases"]),
            disabled: strings(&e["disabled"]),
            summary: opt(&e["summary"]),
            body: s(&e["body"]),
            fields: e["fields"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| (s(&f[0]), s(&f[1])))
                .collect(),
            link: e["link"].as_bool().unwrap_or(true),
        })
        .collect();
    let folders = v["folders"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| Folder {
            id: s(&f["id"]),
            title: s(&f["title"]),
            synopsis: opt(&f["synopsis"]),
            children: f["children"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| match c.get("scene") {
                    Some(id) => Child::Scene(s(id)),
                    None => Child::Folder(s(&c["folder"])),
                })
                .collect(),
        })
        .collect();
    Book {
        project_id: s(&v["project_id"]),
        title: s(&v["title"]),
        logline: opt(&v["logline"]),
        synopsis: opt(&v["synopsis"]),
        known_ids: scenes.iter().map(|x| x.id.clone()).collect(),
        scenes,
        entries,
        folders,
        complete: true,
    }
}

fn refs(v: &Value) -> Vec<AiMemoryRef> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|r| AiMemoryRef {
            id: opt(&r["id"]),
            name: opt(&r["name"]),
        })
        .collect()
}

pub fn write_memories(book: &Book, v: &Value, root: &Path) {
    let dir = memfile::scenes_dir(root);
    std::fs::create_dir_all(&dir).unwrap();
    for m in v.as_array().into_iter().flatten() {
        let id = s(&m["id"]);
        let sc = book.scene(&id).unwrap();
        let mem = SceneMemory {
            v: 1,
            id: id.clone(),
            hash: if m["fresh"].as_bool().unwrap() {
                memfile::hash(&sc.title, &sc.body)
            } else {
                "0".repeat(64)
            },
            provider: AiProviderId::Ollama,
            model: "llama3.2".into(),
            built: "2026-10-25T10:00:00+07:00".into(),
            summary: s(&m["summary"]),
            who: refs(&m["who"]),
            place: refs(&m["where"]),
            when: opt(&m["when"]),
            changes: strings(&m["changes"]),
            entries: Vec::new(),
            tokens: AiTokens::default(),
            shape: None,
        };
        std::fs::write(memfile::file_path(root, &id), memfile::to_bytes(&mem)).unwrap();
    }
}

fn printing() -> bool {
    std::env::var("KALEM_PRINT_M9B").is_ok()
}

fn estimate_case(c: &Value) -> Value {
    let book = book_of(&c["book"]);
    let tmp = tempfile::tempdir().unwrap();
    write_memories(&book, &c["memories"], tmp.path());
    let (fresh, all) = tasks::memories(&crate::core::fs::StdFs, tmp.path(), &book);
    let model: AiModelRef = serde_json::from_value(c["model"].clone()).unwrap();
    let task: AiTask = serde_json::from_value(c["task"].clone()).unwrap();
    let context = c["context"].as_u64().unwrap() as u32;
    let plan = tasks::plan(
        &book,
        &task,
        &Facts {
            fresh: &fresh,
            all: &all,
            dismissed: &BTreeSet::new(),
            context,
            model: &model.model,
        },
    )
    .unwrap();
    let cloud = c["cloud"].as_bool().unwrap();
    let covered: Vec<AiSend> = serde_json::from_value(c["covered"].clone()).unwrap_or_default();
    let missing: Vec<AiSend> = if cloud {
        plan.sends
            .iter()
            .filter(|k| !covered.contains(k))
            .copied()
            .collect()
    } else {
        Vec::new()
    };
    let price = c["price"]
        .as_array()
        .map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap()));
    let sums: Vec<u32> = plan
        .requests
        .iter()
        .map(|r| tasks::request_tokens(&r.req))
        .collect();
    let est = tasks::estimate_of(
        plan,
        &model,
        &EstimateFacts {
            reasoning: 0,
            context,
            price,
            cloud,
            missing,
        },
    );
    let mut v = serde_json::to_value(est).unwrap();
    v.as_object_mut().unwrap().remove("model");
    v["per_request"] = json!(sums);
    v
}

#[test]
fn contract_task_estimate_cases() {
    let table = contract();
    let cases = table["task_estimate"].as_array().unwrap();
    assert!(cases.len() >= 12);
    let mut bad = Vec::new();
    for c in cases {
        let got = estimate_case(c);
        if printing() {
            println!("ESTIMATE {}\t{}", c["name"].as_str().unwrap(), got);
        } else if got != c["expect"] {
            bad.push(format!("{}:\n got {got}\nwant {}", c["name"], c["expect"]));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

fn run_case(c: &Value) -> Value {
    let book = book_of(&c["book"]);
    let replies: Vec<String> = strings(&c["replies"]);
    let queue = std::sync::Arc::new(std::sync::Mutex::new(
        replies
            .into_iter()
            .collect::<std::collections::VecDeque<_>>(),
    ));
    let q = queue.clone();
    let fake = Fake::start(move |req| {
        if req.path() == "/api/show" {
            return Reply::json(200, json!({"capabilities": ["completion"]}));
        }
        let text = q.lock().unwrap().pop_front().unwrap_or_else(|| "[]".into());
        if req.path() == "/api/chat" {
            let line = json!({"message": {"content": text}, "done": false});
            let end = json!({"message": {"content": ""}, "done": true,
                "prompt_eval_count": 100, "eval_count": 20});
            Reply::stream(&format!("{line}\n{end}\n"))
        } else {
            let ev = |n: &str, v: Value| format!("event: {n}\ndata: {v}\n\n");
            Reply::stream(&format!(
                "{}{}{}{}",
                ev(
                    "message_start",
                    json!({"type": "message_start", "message": {"usage": {"input_tokens": 100, "output_tokens": 1}}})
                ),
                ev(
                    "content_block_delta",
                    json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}})
                ),
                ev(
                    "message_delta",
                    json!({"type": "message_delta", "delta": {}, "usage": {"output_tokens": 20}})
                ),
                ev("message_stop", json!({"type": "message_stop"}))
            ))
        }
    });
    let t = test_ai(fake.net(), FakeBrowser::idle());
    t.ai.settings_set(&AiSettingsPatch {
        ollama_endpoint: Some(fake.url.clone()),
        ..Default::default()
    })
    .unwrap();
    let provider: AiProviderId = serde_json::from_value(c["provider"].clone()).unwrap();
    let id = c["model"]
        .as_str()
        .map(str::to_string)
        .unwrap_or(match provider {
            AiProviderId::Ollama => "llama3.2".into(),
            _ => "claude-haiku-4-5".into(),
        });
    if let Some(ctx) = c["custom_context"].as_u64() {
        t.ai.settings_set(&AiSettingsPatch {
            add_custom: Some(AiCustomModel {
                provider,
                id: id.clone(),
                context: Some(ctx as u32),
            }),
            ..Default::default()
        })
        .unwrap();
    }
    if c["key"].as_bool().unwrap() {
        t.ai.key_set(provider, "sk-test").unwrap();
    }
    match &c["consent"] {
        Value::Null => {}
        Value::String(m) if m == "m9a" => {
            t.ai.edit_settings(|f: &mut settings::AiFile| {
                f.consents.insert(book.project_id.clone(), vec![provider]);
                Ok(())
            })
            .unwrap();
        }
        kinds => {
            let k: Vec<AiSend> = serde_json::from_value(kinds.clone()).unwrap();
            t.ai.consent_grant(&book.project_id, provider, &k, book.has_lore())
                .unwrap();
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    write_memories(&book, &c["memories"], tmp.path());
    let task: AiTask = serde_json::from_value(c["task"].clone()).unwrap();
    let model = AiModelRef {
        provider,
        model: id,
    };
    let mut progress = Vec::new();
    let a =
        t.ai.run_task(&book, tmp.path(), &model, &task, 1, &mut |p| {
            progress.push(json!([p.done, p.total, p.id]))
        })
        .unwrap();
    let chats: Vec<_> = fake
        .requests()
        .into_iter()
        .filter(|r| r.path() == "/api/chat" || r.path() == "/v1/messages")
        .collect();
    let mut v = json!({
        "state": a.state,
        "failure": a.failure,
        "unreadable": a.unreadable,
        "failed": a.failed,
        "requests": chats.len(),
        "result": a.result,
        "progress": progress,
    });
    if c["inputs"].as_bool().unwrap_or(false) {
        v["inputs"] = json!(chats.iter().map(|r| sent(r).2).collect::<Vec<_>>());
    }
    let kind = tasks::kind_of(&task);
    for r in &chats {
        let (instructions, _, _, max) = sent(r);
        assert_eq!(instructions, tasks::prompt(kind), "{}", c["name"]);
        let (answer, max) = (tasks::caps(kind).1 as u64, max.unwrap());
        assert!(
            (answer..=answer + HEADROOM as u64).contains(&max),
            "{}: {max}",
            c["name"]
        );
    }
    v
}

#[test]
fn contract_run_cases() {
    let table = contract();
    let cases = table["run"].as_array().unwrap();
    assert!(cases.len() >= 12);
    let mut bad = Vec::new();
    for c in cases {
        let got = run_case(c);
        if printing() {
            println!("RUN {}\t{}", c["name"].as_str().unwrap(), got);
        } else if got != c["expect"] {
            bad.push(format!("{}:\n got {got}\nwant {}", c["name"], c["expect"]));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
