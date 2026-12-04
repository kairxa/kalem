use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::{Value, json};

use super::{FakeBrowser, contract, fixture, test_ai_fs, with_fake};
use crate::core::ai::Ai;
use crate::core::ai::book::{self, Book, Entry, Scene};
use crate::core::ai::engine::{Engine, Reply, Request};
use crate::core::ai::failures::Fail;
use crate::core::ai::memory::{self, BuildCx, EstimateFacts, Made, Resolver};
use crate::core::ai::model::*;
use crate::core::ai::tests::fake::Fake;
use crate::core::fs::fault::FaultFs;
use crate::core::fs::{ProjectFs, StdFs};
use crate::core::model::{CheckpointReason, CodexKind, MetaPatch, WriteResult};
use crate::core::project::Project;
use crate::core::tests::{copy_fixture, open, put, with_history};

fn entries_of(v: &Value) -> Vec<Entry> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| Entry {
            id: e["id"].as_str().unwrap().into(),
            kind: serde_json::from_value(e["kind"].clone()).unwrap(),
            custom_kind: None,
            title: e["title"].as_str().unwrap().into(),
            aliases: serde_json::from_value(e["aliases"].clone()).unwrap(),
            disabled: Vec::new(),
            summary: e.get("summary").and_then(Value::as_str).map(str::to_string),
            body: e.get("body").and_then(Value::as_str).unwrap_or("").into(),
            fields: Vec::new(),
            link: true,
        })
        .collect()
}

fn scene_of(v: &Value) -> Scene {
    Scene {
        id: v["id"].as_str().unwrap().into(),
        title: v["title"].as_str().unwrap().into(),
        body: v["body"].as_str().unwrap().into(),
        synopsis: v
            .get("synopsis")
            .and_then(Value::as_str)
            .map(str::to_string),
        mentions: Vec::new(),
    }
}

#[test]
fn contract_memory_cases() {
    let table = contract();
    let cases = table["memory"].as_array().unwrap();
    assert!(cases.len() >= 12);
    for c in cases {
        let mut scene = scene_of(&c["scene"]);
        scene.mentions = serde_json::from_value(c["mentions"].clone()).unwrap();
        let entries = entries_of(&c["entries"]);
        let hash = memory::hash(&scene.title, &scene.body);
        assert_eq!(c["hash"].as_str().unwrap(), hash, "{}", c["name"]);
        let made = Made {
            scene: &scene,
            hash,
            provider: serde_json::from_value(c["provider"].clone()).unwrap(),
            model: c["model"].as_str().unwrap(),
            built: c["built"].as_str().unwrap().into(),
            tokens: serde_json::from_value(c["tokens"].clone()).unwrap(),
        };
        let out =
            memory::scene_memory(made, c["reply"].as_str().unwrap(), &Resolver::new(&entries));
        match c.get("failure") {
            Some(f) => {
                let want: AiFailure = serde_json::from_value(f.clone()).unwrap();
                assert_eq!(out.unwrap_err(), want, "{}", c["name"]);
            }
            None => {
                let m = out.unwrap_or_else(|f| panic!("{}: {f:?}", c["name"]));
                let bytes = String::from_utf8(memory::to_bytes(&m)).unwrap();
                assert_eq!(bytes, c["file"].as_str().unwrap(), "{}", c["name"]);
            }
        }
    }
}

fn case_project(c: &Value, root: &Path) -> Book {
    let scenes: Vec<Scene> = c["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .map(scene_of)
        .collect();
    let dir = memory::scenes_dir(root);
    std::fs::create_dir_all(&dir).unwrap();
    for (id, text) in c["files"].as_object().unwrap() {
        let s = scenes.iter().find(|s| &s.id == id).unwrap();
        let text = text
            .as_str()
            .unwrap()
            .replace("$HASH", &memory::hash(&s.title, &s.body));
        std::fs::write(dir.join(format!("{id}.json")), text).unwrap();
    }
    Book {
        project_id: "p3x8c1qe".into(),
        title: "Bintang Jatuh".into(),
        logline: c.get("logline").and_then(Value::as_str).map(str::to_string),
        synopsis: c
            .get("synopsis")
            .and_then(Value::as_str)
            .map(str::to_string),
        known_ids: scenes.iter().map(|s| s.id.clone()).collect(),
        complete: true,
        scenes,
        entries: c.get("entries").map(entries_of).unwrap_or_default(),
        folders: Vec::new(),
    }
}

#[test]
fn contract_status() {
    let table = contract();
    for c in table["status"].as_array().unwrap() {
        let tmp = tempfile::tempdir().unwrap();
        let book = case_project(c, tmp.path());
        let got = memory::status(&StdFs, tmp.path(), &book).unwrap();
        let want: AiMemoryStatus = serde_json::from_value(c["expect"].clone()).unwrap();
        assert_eq!(got, want, "{}", c["name"]);
    }
}

#[test]
fn contract_estimate() {
    let table = contract();
    let instructions = crate::core::ai::tokens::tokens(memory::PROMPT);
    for c in table["estimate"].as_array().unwrap() {
        let tmp = tempfile::tempdir().unwrap();
        let book = case_project(c, tmp.path());
        let model: AiModelRef = serde_json::from_value(c["model"].clone()).unwrap();
        let facts = EstimateFacts {
            reasoning: 0,
            context: c["context"].as_u64().unwrap() as u32,
            price: c["price"]
                .as_array()
                .map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap())),
            cloud: c["cloud"].as_bool().unwrap(),
            consent_needed: c["consent_needed"].as_bool().unwrap(),
        };
        let scope: AiMemoryScope = serde_json::from_value(c["scope"].clone()).unwrap();
        let got = memory::estimate(&StdFs, tmp.path(), &book, &model, scope, &facts).unwrap();
        let want: AiMemoryEstimate = serde_json::from_value(c["expect"].clone()).unwrap();
        assert_eq!(got, want, "{}", c["name"]);
        let sums = &c["sums"];
        assert_eq!(sums["instructions"], json!(instructions));
        let block = memory::shared_block(&book.entries);
        assert_eq!(c["shared_text"], json!(block), "{}", c["name"]);
        let shared = block.map_or(0, |s| crate::core::ai::tokens::tokens(&s));
        assert_eq!(sums["shared"], json!(shared));
        for s in &book.scenes {
            assert_eq!(
                sums["inputs"][&s.id],
                json!(crate::core::ai::tokens::tokens(&memory::input(s))),
                "{}",
                c["name"]
            );
        }
    }
}

#[test]
fn prompt_is_the_resource() {
    let file = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/ai/memory-prompt.v1.txt"),
    )
    .unwrap();
    assert_eq!(memory::PROMPT, file);
}

#[test]
fn summary_cut() {
    let s = "word ".repeat(300);
    let cut = memory::cut_summary(&s);
    assert!(cut.chars().count() <= 1000);
    assert!(cut.ends_with("word"));
    assert_eq!(memory::cut_summary(&"x".repeat(1200)).chars().count(), 1000);
    assert_eq!(memory::cut_summary("  short  "), "short");
}

#[derive(Clone)]
enum Step {
    Ok,
    Fail(AiFailure),
    OkThenCancel,
    CancelMidStream,
    Text(&'static str),
}

#[derive(Default)]
struct ScriptEngine {
    calls: Mutex<Vec<Request>>,
    script: Mutex<VecDeque<Step>>,
}

impl ScriptEngine {
    fn with(steps: &[Step]) -> Self {
        ScriptEngine {
            calls: Mutex::new(Vec::new()),
            script: Mutex::new(steps.iter().cloned().collect()),
        }
    }
    fn calls(&self) -> Vec<Request> {
        self.calls.lock().unwrap().clone()
    }
}

fn record_for(req: &Request) -> String {
    let id = req
        .input
        .lines()
        .next()
        .unwrap()
        .trim_start_matches("Scene id: ");
    json!({"summary": format!("Remembered {id}."), "who": ["Mara"], "where": [], "when": "", "changes": []})
        .to_string()
}

impl Engine for ScriptEngine {
    fn complete(&self, req: &Request, cancel: &AtomicBool) -> Result<Reply, Fail> {
        self.calls.lock().unwrap().push(req.clone());
        let step = self.script.lock().unwrap().pop_front().unwrap_or(Step::Ok);
        let tokens = AiTokens {
            input: 100,
            output: 20,
            cached: 60,
        };
        match step {
            Step::Ok => Ok(Reply {
                text: record_for(req),
                tokens,
            }),
            Step::OkThenCancel => {
                cancel.store(true, Ordering::SeqCst);
                Ok(Reply {
                    text: record_for(req),
                    tokens,
                })
            }
            Step::Text(t) => Ok(Reply {
                text: t.into(),
                tokens,
            }),
            Step::Fail(f) => Err(Fail::new(f)),
            Step::CancelMidStream => {
                cancel.store(true, Ordering::SeqCst);
                Err(Fail::new(AiFailure::Cancelled))
            }
        }
    }
}

const STASIUN: &str = "k7f3q2xd";
const ROOFTOP: &str = "r8w1n0te";
const CAFE: &str = "h8n2v5qa";
const EKI: &str = "e5k1m3wz";
const ORDER: [&str; 4] = [STASIUN, ROOFTOP, CAFE, EKI];

pub fn project() -> (tempfile::TempDir, std::path::PathBuf, Project) {
    let (tmp, root) = copy_fixture("en-id");
    put(
        &root,
        "codex/characters/Mara Kisaragi.md",
        "---\nid: m4ta8ke1\ntitle: Mara Kisaragi\nkind: character\naliases: [Mara]\nsummary: Comes home to Jakarta.\n---\nShe keeps the ferry timetable.\n",
    );
    put(
        &root,
        "codex/characters/Kai.md",
        "---\nid: k41ar1n0\ntitle: Kai\nkind: character\n---\n",
    );
    put(
        &root,
        "codex/lore/The Lantern Rite.md",
        "---\nid: l4nt3rn0\ntitle: The Lantern Rite\nkind: lore\naliases: [Lantern Rite, upacara lentera]\nlink: false\nsummary: Paper lanterns on the water.\n---\nOnce a year.\n",
    );
    let p = open(&root);
    (tmp, root, p)
}

fn model() -> AiModelRef {
    AiModelRef {
        provider: AiProviderId::Ollama,
        model: "llama3.2".into(),
    }
}

struct Run {
    out: AiMemoryBuilt,
    progress: Vec<AiMemoryProgress>,
}

fn build_with(
    fs: &dyn ProjectFs,
    root: &Path,
    book: &Book,
    engine: &dyn Engine,
    scope: AiMemoryScope,
) -> crate::core::Result<Run> {
    let cancel = AtomicBool::new(false);
    let mut progress = Vec::new();
    let now = || "2026-10-25T10:00:00+07:00".to_string();
    let out = memory::build(
        fs,
        root,
        book,
        engine,
        &model(),
        scope,
        &BuildCx {
            job: 4,
            cancel: &cancel,
            now: &now,
            known_now: &|| Some(book.known_ids.clone()),
        },
        &mut |p| progress.push(p),
    )?;
    Ok(Run { out, progress })
}

fn build(root: &Path, p: &Project, engine: &dyn Engine, scope: AiMemoryScope) -> Run {
    let book = book::from_project(p, &StdFs).unwrap();
    build_with(&StdFs, root, &book, engine, scope).unwrap()
}

fn memory_files(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(memory::scenes_dir(root))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

#[test]
fn build_requests_files_and_progress() {
    let (_tmp, root, p) = project();
    let engine = ScriptEngine::default();
    let run = build(&root, &p, &engine, AiMemoryScope::All);
    let calls = engine.calls();
    assert_eq!(calls.len(), 4);
    let shared = "k41ar1n0\tcharacter\tKai\t\n\
                  l4nt3rn0\tlore\tThe Lantern Rite\tLantern Rite; upacara lentera\n\
                  m4ta8ke1\tcharacter\tMara Kisaragi\tMara\n";
    for (c, id) in calls.iter().zip(ORDER) {
        assert_eq!(c.instructions, memory::PROMPT);
        assert_eq!(c.shared.as_deref(), Some(shared));
        assert_eq!(c.max_output, 600);
        assert_eq!(c.model, "llama3.2");
        let doc = p.doc_read(id).unwrap();
        assert_eq!(
            c.input,
            format!(
                "Scene id: {id}\nTitle: {}\n\n{}",
                doc.meta.title,
                crate::core::ai::place::without_comments(&doc.body)
            )
        );
        assert!(
            !c.input.contains("---") && !c.input.contains("synopsis:"),
            "{}",
            c.input
        );
    }
    assert_eq!(
        calls[0].input,
        "Scene id: k7f3q2xd\nTitle: Stasiun Gambir\n\nHujan mengguyur atap peron. {==Mara memeriksa ponselnya lagi.==}\n\nDia teringat Kai.[^1]\n\n[^1]: Gema adegan di atap.\n"
    );
    assert!(calls.iter().all(|c| !c.input.contains("{>>")));
    let ids: Vec<(u32, u32, Option<&str>)> = run
        .progress
        .iter()
        .map(|e| (e.done, e.total, e.id.as_deref()))
        .collect();
    assert_eq!(
        ids,
        [
            (0, 4, Some(STASIUN)),
            (1, 4, Some(ROOFTOP)),
            (2, 4, Some(CAFE)),
            (3, 4, Some(EKI)),
            (4, 4, None)
        ]
    );
    assert!(run.progress.iter().all(|e| e.job == 4));
    assert_eq!(run.out.built, 4);
    assert_eq!(
        (
            run.out.input_tokens,
            run.out.output_tokens,
            run.out.cached_tokens
        ),
        (400, 80, 240)
    );
    assert_eq!(run.out.status.built, 4);
    assert_eq!(
        memory_files(&root),
        [
            "e5k1m3wz.json",
            "h8n2v5qa.json",
            "k7f3q2xd.json",
            "r8w1n0te.json"
        ]
    );
    let m = memory::read(&StdFs, &root, STASIUN).unwrap();
    assert_eq!(m.entries, ["k41ar1n0", "m4ta8ke1"]);
    assert_eq!(m.summary, "Remembered k7f3q2xd.");
    assert_eq!(
        m.who,
        [AiMemoryRef {
            id: Some("m4ta8ke1".into()),
            name: None
        }]
    );
    assert_eq!(m.built, "2026-10-25T10:00:00+07:00");
    assert_eq!(
        m.tokens,
        AiTokens {
            input: 100,
            output: 20,
            cached: 60
        }
    );
    let bytes = std::fs::read(memory::file_path(&root, STASIUN)).unwrap();
    assert_eq!(bytes, memory::to_bytes(&m));
    let changed: Vec<String> = super::walk(&root)
        .into_iter()
        .filter(|p| p.strip_prefix(&root).unwrap().starts_with(".kalem/ai"))
        .map(|p| p.display().to_string())
        .collect();
    assert_eq!(changed.len(), 4);
}

#[test]
fn failing_rename_leaves_nothing() {
    let (_tmp, root, p) = project();
    let book = book::from_project(&p, &StdFs).unwrap();
    let fs = FaultFs::failing_renames(100);
    let engine = ScriptEngine::default();
    let err = build_with(&fs, &root, &book, &engine, AiMemoryScope::All).err();
    assert!(err.is_some());
    let leftovers: Vec<_> = super::walk(&root.join(".kalem/ai"));
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn usage_limit_stops() {
    let (_tmp, root, p) = project();
    let engine = ScriptEngine::with(&[Step::Ok, Step::Fail(AiFailure::UsageLimit)]);
    let run = build(&root, &p, &engine, AiMemoryScope::All);
    assert_eq!(run.out.stopped, Some(AiFailure::UsageLimit));
    assert_eq!(run.out.built, 1);
    assert_eq!(engine.calls().len(), 2);
    assert_eq!(memory_files(&root), ["k7f3q2xd.json"]);
    assert_eq!(run.progress.last().unwrap().id, None);
    assert_eq!(run.progress.last().unwrap().done, 1);
}

#[test]
fn failed_scenes_go_on() {
    let (_tmp, root, p) = project();
    let engine = ScriptEngine::with(&[
        Step::Fail(AiFailure::BadResponse),
        Step::Text("Sorry, no JSON here."),
        Step::Fail(AiFailure::RateLimited),
        Step::Ok,
    ]);
    let run = build(&root, &p, &engine, AiMemoryScope::All);
    assert_eq!(run.out.stopped, None);
    assert!(!run.out.cancelled);
    assert_eq!(run.out.built, 1);
    assert_eq!(
        run.out.failed,
        [
            AiMemoryFailed {
                id: STASIUN.into(),
                failure: AiFailure::BadResponse
            },
            AiMemoryFailed {
                id: ROOFTOP.into(),
                failure: AiFailure::BadResponse
            },
            AiMemoryFailed {
                id: CAFE.into(),
                failure: AiFailure::RateLimited
            },
        ]
    );
    assert_eq!(memory_files(&root), ["e5k1m3wz.json"]);
}

#[test]
fn cancel_keeps_what_is_done() {
    let (_tmp, root, p) = project();
    let engine = ScriptEngine::with(&[Step::OkThenCancel]);
    let run = build(&root, &p, &engine, AiMemoryScope::All);
    assert!(run.out.cancelled);
    assert_eq!(run.out.built, 1);
    assert_eq!(engine.calls().len(), 1);
    assert_eq!(memory_files(&root), ["k7f3q2xd.json"]);

    let (_tmp, root, p) = project();
    let engine = ScriptEngine::with(&[Step::Ok, Step::CancelMidStream]);
    let run = build(&root, &p, &engine, AiMemoryScope::All);
    assert!(run.out.cancelled);
    assert_eq!(memory_files(&root), ["k7f3q2xd.json"]);
}

fn age(path: &Path, secs: u64) {
    let f = std::fs::File::options().write(true).open(path).unwrap();
    f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(secs))
        .unwrap();
}

#[test]
fn orphans_removed_trashed_kept() {
    let (_tmp, root, mut p) = project();
    p.node_trash(EKI).unwrap();
    let dir = memory::scenes_dir(&root);
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "zz0rphan.json",
        "e5k1m3wz.json",
        "k7f3q2xd.sync-conflict-20261025-120000-ABCDEFG.json",
        "notes.txt",
    ] {
        std::fs::write(dir.join(name), "{}\n").unwrap();
        age(&dir.join(name), 3600);
    }
    std::fs::write(dir.join("0ld0rphn.json"), "{}\n").unwrap();
    age(&dir.join("0ld0rphn.json"), 11 * 60);
    std::fs::write(dir.join("n3w0rphn.json"), "{}\n").unwrap();
    age(&dir.join("n3w0rphn.json"), 9 * 60);
    let engine = ScriptEngine::default();
    let run = build(&root, &p, &engine, AiMemoryScope::Stale);
    assert_eq!(run.out.built, 3);
    assert_eq!(
        memory_files(&root),
        [
            "e5k1m3wz.json",
            "h8n2v5qa.json",
            "k7f3q2xd.json",
            "k7f3q2xd.sync-conflict-20261025-120000-ABCDEFG.json",
            "n3w0rphn.json",
            "notes.txt",
            "r8w1n0te.json"
        ]
    );
}

#[test]
fn an_incomplete_view_removes_no_memory_file() {
    let (_tmp, root, p) = project();
    build(&root, &p, &ScriptEngine::default(), AiMemoryScope::All);
    drop(p);
    let mine = memory::file_path(&root, ROOFTOP);
    age(&mine, 3600);
    put(
        &root,
        "manuscript/kedatangan/rooftop.md",
        "---\ntitle: [oops\n---\nBody\n",
    );
    let p = open(&root);
    let book = book::from_project(&p, &StdFs).unwrap();
    assert!(!book.complete, "the scan skipped the rooftop");
    assert!(!book.known_ids.contains(ROOFTOP));
    assert_eq!(book::known_ids(&p).unwrap(), None);
    let run = build_with(
        &StdFs,
        &root,
        &book,
        &ScriptEngine::default(),
        AiMemoryScope::Stale,
    )
    .unwrap();
    assert_eq!(run.out.built, 0);
    assert!(mine.exists(), "the skipped scene's memory stays");

    let mut whole = book.clone();
    whole.complete = true;
    let cancel = AtomicBool::new(false);
    let now = || "2026-10-25T10:00:00+07:00".to_string();
    memory::build(
        &StdFs,
        &root,
        &whole,
        &ScriptEngine::default(),
        &model(),
        AiMemoryScope::Stale,
        &BuildCx {
            job: 1,
            cancel: &cancel,
            now: &now,
            known_now: &|| None,
        },
        &mut |_| {},
    )
    .unwrap();
    assert!(mine.exists());
}

#[test]
fn ids_known_at_the_end_keep_their_files() {
    let (_tmp, root, p) = project();
    let book = book::from_project(&p, &StdFs).unwrap();
    assert!(book.complete);
    let dir = memory::scenes_dir(&root);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["n3wsc3n3.json", "g0n3g0n3.json"] {
        std::fs::write(dir.join(name), "{}\n").unwrap();
        age(&dir.join(name), 3600);
    }
    let mut later = book.known_ids.clone();
    later.insert("n3wsc3n3".into());
    let cancel = AtomicBool::new(false);
    let now = || "2026-10-25T10:00:00+07:00".to_string();
    memory::build(
        &StdFs,
        &root,
        &book,
        &ScriptEngine::default(),
        &model(),
        AiMemoryScope::Stale,
        &BuildCx {
            job: 1,
            cancel: &cancel,
            now: &now,
            known_now: &|| Some(later.clone()),
        },
        &mut |_| {},
    )
    .unwrap();
    assert!(dir.join("n3wsc3n3.json").exists());
    assert!(!dir.join("g0n3g0n3.json").exists());
}

#[test]
fn known_ids_of_a_whole_view() {
    let (_tmp, _root, mut p) = project();
    p.node_trash(EKI).unwrap();
    let ids = book::known_ids(&p).unwrap().unwrap();
    for id in [STASIUN, ROOFTOP, CAFE, EKI, "m4ta8ke1", "l4nt3rn0"] {
        assert!(ids.contains(id), "{id}");
    }
}

#[test]
fn cut_summary_falls_back_to_a_hard_cut() {
    let han: String = "京".repeat(1_200);
    let cut = memory::cut_summary(&format!("Kyoto: {han}"));
    assert_eq!(cut.chars().count(), 1_000);
    assert!(cut.starts_with("Kyoto: 京"));
    let near = format!("{} {}", "a".repeat(850), "b".repeat(400));
    assert_eq!(memory::cut_summary(&near), "a".repeat(850));
    let exact = format!("{} {}", "c".repeat(1_000), "d".repeat(5));
    assert_eq!(memory::cut_summary(&exact), "c".repeat(1_000));
}

fn write_body(p: &mut Project, id: &str, body: &str) {
    let h = p.doc_read(id).unwrap().hash;
    assert!(matches!(
        p.doc_write(id, body, &h).unwrap(),
        WriteResult::Written { .. }
    ));
}

#[test]
fn incremental() {
    let (_tmp, root, mut p) = project();
    build(&root, &p, &ScriptEngine::default(), AiMemoryScope::All);
    let status = |p: &Project| {
        memory::status(&StdFs, &root, &book::from_project(p, &StdFs).unwrap()).unwrap()
    };
    assert_eq!(status(&p).built, 4);

    let was = p.doc_read(ROOFTOP).unwrap().body;
    assert!(
        was.split_whitespace().count() >= 8,
        "a scene with a few lines"
    );
    write_body(&mut p, ROOFTOP, &was.replacen("below", "far below", 1));
    let s = status(&p);
    assert_eq!((s.built, s.changed, s.stale), (4, 1, 0));
    write_body(
        &mut p,
        ROOFTOP,
        "Rain on the roof all night; nobody climbed the stairs to find her.\n",
    );
    let s = status(&p);
    assert_eq!((s.built, s.stale, s.missing), (3, 1, 0));
    let engine = ScriptEngine::default();
    let run = build(&root, &p, &engine, AiMemoryScope::Stale);
    assert_eq!(engine.calls().len(), 1);
    assert!(engine.calls()[0].input.starts_with("Scene id: r8w1n0te\n"));
    assert_eq!((run.out.built, run.out.fresh), (1, 3));
    assert_eq!(status(&p).built, 4);

    p.doc_set_meta(
        CAFE,
        &MetaPatch {
            status: Some(Some("done".into())),
            synopsis: Some(Some("Mara orders coffee.".into())),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        status(&p).built,
        4,
        "status and synopsis don't make a scene stale"
    );

    p.node_rename(CAFE, "Café Mélancolie (rewrite)").unwrap();
    let s = status(&p);
    assert_eq!((s.built, s.stale), (4, 0));
    assert!(s.changed >= 1);
    assert!(memory::read(&StdFs, &root, CAFE).is_some());
}

#[test]
fn second_device_pays_nothing() {
    let (_tmp, root, p) = project();
    build(&root, &p, &ScriptEngine::default(), AiMemoryScope::All);
    drop(p);
    let other = tempfile::tempdir().unwrap();
    let root2 = other.path().join("synced");
    copy(&root, &root2);
    let p2 = open(&root2);
    let fake = Fake::start(|_| super::fake::Reply::text(500, ""));
    let t = with_fake(&fake);
    let book = book::from_project(&p2, &StdFs).unwrap();
    let s = t.ai.memory_status(&book, &root2).unwrap();
    assert_eq!((s.scenes, s.built), (4, 4));
    let mut events = Vec::new();
    let out =
        t.ai.memory_build(
            &book,
            &root2,
            &model(),
            AiMemoryScope::Stale,
            1,
            &|| None,
            &mut |e| events.push(e),
        )
        .unwrap();
    assert_eq!((out.built, out.fresh), (0, 4));
    assert_eq!(fake.count(), 0);
    assert_eq!(events.len(), 1);
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

#[test]
fn conflict_copies_ignored() {
    let (_tmp, root, p) = project();
    build(&root, &p, &ScriptEngine::default(), AiMemoryScope::All);
    drop(p);
    let copy =
        memory::scenes_dir(&root).join("k7f3q2xd.sync-conflict-20261025-120000-ABCDEFG.json");
    std::fs::write(&copy, "{\"v\": 1}\n").unwrap();
    let p = open(&root);
    assert!(p.conflicts_list().unwrap().is_empty());
    assert!(copy.exists(), "not moved aside");
    let s = memory::status(&StdFs, &root, &book::from_project(&p, &StdFs).unwrap()).unwrap();
    assert_eq!((s.scenes, s.built), (4, 4));
}

#[test]
fn history_excludes_memory() {
    let (tmp, root, mut p) = project();
    with_history(&mut p, &tmp.path().join("appdata/repos"));
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    build(&root, &p, &ScriptEngine::default(), AiMemoryScope::All);
    write_body(&mut p, ROOFTOP, "Changed.\n");
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    let git = p.history_status().unwrap().git_dir.unwrap();
    let repo = git2::Repository::open(git).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let mut paths = Vec::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, e| {
        paths.push(format!("{dir}{}", e.name().unwrap()));
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    assert!(paths.iter().any(|p| p.starts_with("manuscript/")));
    assert!(
        !paths.iter().any(|p| p.starts_with(".kalem/ai")),
        "{paths:?}"
    );
}

#[test]
fn clear_and_read() {
    let (_tmp, root, p) = project();
    build(&root, &p, &ScriptEngine::default(), AiMemoryScope::All);
    let fake = Fake::start(|_| super::fake::Reply::text(500, ""));
    let t = with_fake(&fake);
    let book = book::from_project(&p, &StdFs).unwrap();
    let s = t.ai.memory_clear(&book, &root).unwrap();
    assert_eq!((s.built, s.missing), (0, 4));
    assert!(!root.join(".kalem/ai").exists());
    assert!(root.join(".kalem").exists());
    assert!(memory::read(&StdFs, &root, STASIUN).is_none());
    t.ai.memory_clear(&book, &root).unwrap();
}

#[test]
fn clear_and_build_exclude_each_other() {
    let (_tmp, root, p) = project();
    let gate = Arc::new(Mutex::new(()));
    let held = gate.lock().unwrap();
    let wait = gate.clone();
    let fake = Fake::start(move |_| {
        drop(wait.lock().unwrap());
        super::fake::Reply::text(500, "")
    });
    let t = Arc::new(with_fake(&fake));
    t.ai.settings_set(&AiSettingsPatch {
        ollama_endpoint: Some(fake.url.clone()),
        ..Default::default()
    })
    .unwrap();
    let book = Arc::new(book::from_project(&p, &StdFs).unwrap());
    let (t2, b2, r2) = (t.clone(), book.clone(), root.clone());
    let running = std::thread::spawn(move || {
        t2.ai
            .memory_build(
                &b2,
                &r2,
                &model(),
                AiMemoryScope::All,
                7,
                &|| None,
                &mut |_| {},
            )
            .unwrap()
    });
    let started = Instant::now();
    while fake.count() == 0 {
        assert!(started.elapsed().as_secs() < 10, "the build never asked");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let err = t.ai.memory_clear(&book, &root).unwrap_err();
    assert!(matches!(err, crate::core::Error::Busy(_)), "{err:?}");
    drop(held);
    running.join().unwrap();
    t.ai.memory_clear(&book, &root).unwrap();

    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        t.ai.memory_build(
            &book,
            &root,
            &model(),
            AiMemoryScope::All,
            8,
            &|| None,
            &mut |_| panic!("a progress listener failed"),
        )
    }));
    assert!(panicked.is_err());
    t.ai.memory_clear(&book, &root).unwrap();
}

#[test]
fn build_through_ollama() {
    let (_tmp, root, p) = project();
    let reply =
        json!({"summary": "Mara waits.", "who": ["Mara"], "where": [], "when": "", "changes": []})
            .to_string();
    let fake = Fake::start(move |_| {
        let line = json!({"message": {"role": "assistant", "content": reply}, "done": false});
        let end = json!({"message": {"role": "assistant", "content": ""}, "done": true, "prompt_eval_count": 50, "eval_count": 10});
        super::fake::Reply::stream(&format!("{line}\n{end}\n"))
    });
    let t = test_ai_fs(fake.net(), FakeBrowser::idle(), Arc::new(StdFs));
    t.ai.settings_set(&AiSettingsPatch {
        ollama_endpoint: Some(fake.url.clone()),
        ..Default::default()
    })
    .unwrap();
    let book = book::from_project(&p, &StdFs).unwrap();
    let est =
        t.ai.memory_estimate(&book, &root, &model(), AiMemoryScope::Stale)
            .unwrap();
    assert_eq!(
        (est.scenes, est.cloud, est.consent_needed),
        (4, false, false)
    );
    assert_eq!(est.context, 131_072);
    assert_eq!(fake.count(), 0, "an estimate sends nothing");
    let out =
        t.ai.memory_build(
            &book,
            &root,
            &model(),
            AiMemoryScope::Stale,
            2,
            &|| None,
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(out.built, 4);
    assert_eq!(fake.count(), 5);
    assert_eq!(
        fake.requests()
            .iter()
            .filter(|r| r.path() == "/api/show")
            .count(),
        1
    );
    assert_eq!(out.input_tokens, 200);
    let body = fake
        .requests()
        .into_iter()
        .find(|r| r.path() == "/api/chat")
        .unwrap()
        .json();
    assert_eq!(body["options"]["num_ctx"], json!(32_768));
    let out =
        t.ai.memory_build(
            &book,
            &root,
            &model(),
            AiMemoryScope::Stale,
            3,
            &|| None,
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(out.fresh, 4);
}

fn _assert_ai_send_sync(a: &Ai) -> &dyn Send {
    a
}

pub fn series(root: &Path) {
    let lines = [
        "The ferry groaned against the pier while the lanterns swung in the wind.",
        "Di pelabuhan, angin membawa bau garam dan minyak tanah.",
        "Mara counted the seconds between each flash of the lighthouse.",
        "Lampu-lampu kertas bergoyang pelan di atas air yang gelap.",
        "Kai kept his hands in his pockets and said nothing for a long time.",
    ];
    std::fs::create_dir_all(root.join("trash")).unwrap();
    std::fs::create_dir_all(root.join(".kalem")).unwrap();
    std::fs::write(
        root.join("kalem.yaml"),
        "format: 1\nid: s3r1esp0\ntitle: The Long Series\n",
    )
    .unwrap();
    let mut chapters = Vec::new();
    for c in 0..100 {
        let cid = format!("c{c:07}");
        let dir = root.join("manuscript").join(format!("Chapter {c:03}"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut order = Vec::new();
        for i in 0..20 {
            let id = format!("d{:07}", c * 20 + i);
            let mut body = String::new();
            for k in 0..20 {
                body.push_str(lines[(c + i + k) % lines.len()]);
                body.push_str(if k % 4 == 3 { "\n\n" } else { " " });
            }
            std::fs::write(
                dir.join(format!("Episode {c}.{i}.md")),
                format!("---\nid: {id}\ntitle: Episode {c}.{i}\nstatus: draft\n---\n{body}"),
            )
            .unwrap();
            order.push(id);
        }
        std::fs::write(
            dir.join("_folder.yaml"),
            format!(
                "id: {cid}\ntitle: Chapter {c}\norder: [{}]\n",
                order.join(", ")
            ),
        )
        .unwrap();
        chapters.push(cid);
    }
    std::fs::write(
        root.join("manuscript/_folder.yaml"),
        format!(
            "id: m4nuscr1\ntitle: Manuscript\norder: [{}]\n",
            chapters.join(", ")
        ),
    )
    .unwrap();
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn series_estimate_budget() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("series");
    series(&root);
    let p = open(&root);
    let fake = Fake::start(|_| super::fake::Reply::text(500, ""));
    let t = with_fake(&fake);
    let (mut total, mut read) = (std::time::Duration::MAX, std::time::Duration::MAX);
    let mut est = None;
    for _ in 0..3 {
        let start = Instant::now();
        let book = book::from_project(&p, &StdFs).unwrap();
        let r = start.elapsed();
        est = Some(
            t.ai.memory_estimate(&book, &root, &model(), AiMemoryScope::Stale)
                .unwrap(),
        );
        if start.elapsed() < total {
            (total, read) = (start.elapsed(), r);
        }
    }
    let est = est.unwrap();
    println!(
        "M9a #15: 2,000-scene estimate {} ms (book read {} ms), {} scenes, {} input tokens",
        total.as_millis(),
        read.as_millis(),
        est.scenes,
        est.input_tokens
    );
    assert_eq!(est.scenes, 2000);
    assert!(total.as_millis() <= 300, "{total:?}");
    assert_eq!(fake.count(), 0);
}

#[test]
fn book_from_project() {
    let (_tmp, _root, p) = project();
    let b = book::from_project(&p, &StdFs).unwrap();
    assert_eq!(b.project_id, "p3x8c1qe");
    let ids: Vec<&str> = b.scenes.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ORDER);
    assert_eq!(b.entries.len(), 3);
    assert!(b.has_lore());
    let lore = b
        .entries
        .iter()
        .find(|e| e.kind == CodexKind::Lore)
        .unwrap();
    assert_eq!(lore.aliases, ["Lantern Rite", "upacara lentera"]);
    assert_eq!(b.scenes[0].mentions, ["k41ar1n0", "m4ta8ke1"]);
    assert_eq!(
        b.scenes[0].synopsis.as_deref(),
        Some("Mara menunggu kereta terakhir. Kai tidak datang.")
    );
    for id in [
        "mnscrpt1", "c2m9v4pa", "d4p7rt2e", STASIUN, "m4ta8ke1", "l4nt3rn0",
    ] {
        assert!(b.known_ids.contains(id), "{id}");
    }
    let _ = fixture("en-id");
}

#[test]
fn small_edits_keep_a_memory_current() {
    use crate::core::ai::memfile::{Fit, SHAPE_LEN, fit, parse_shape, shape, shape_text};
    let body = "Rain drummed on the platform roof. Mara checked the timetable again, as if the ink might have changed. The last ferry was a lantern on the water, small and patient.\n";
    let s = shape("Platform at Dusk", body);
    assert_eq!(s.mins.len(), SHAPE_LEN);
    assert_eq!(s, shape("Platform at Dusk", body));
    let text = shape_text(&s);
    assert!(text.starts_with("v1:") && text.len() == 3 + (1 + SHAPE_LEN) * 8);
    assert_eq!(parse_shape(&text), Some(s.clone()));
    assert_eq!(parse_shape("v2:00"), None);
    assert_eq!(parse_shape(&text[..text.len() - 1]), None);

    let mut m = memory_for("Platform at Dusk", body);
    m.shape = Some(text);
    assert_eq!(fit(&m, "Platform at Dusk", body), Fit::Exact);
    let typo = body.replace("timetable", "time-table");
    assert_eq!(fit(&m, "Platform at Dusk", &typo), Fit::Close);
    let added = body.replace("small and patient", "small and very patient");
    assert_eq!(fit(&m, "Platform at Dusk", &added), Fit::Close);
    let rewritten =
        "The sun was out. Mara went home early and waited for no one; the pier was empty.\n";
    assert_eq!(fit(&m, "Platform at Dusk", rewritten), Fit::Off);
    let mut stub = memory_for("The fight", "TODO\n");
    stub.shape = Some(shape_text(&shape("The fight", "TODO\n")));
    assert_eq!(
        fit(&stub, "The fight", "Kai kills Mara on the platform.\n"),
        Fit::Off
    );
    let mut empty = memory_for("Chapter 3", "");
    empty.shape = Some(shape_text(&shape("Chapter 3", "")));
    assert_eq!(
        fit(
            &empty,
            "Chapter 3",
            "The train was late and nobody on the platform said a word.\n"
        ),
        Fit::Off
    );
    m.shape = None;
    assert_eq!(fit(&m, "Platform at Dusk", &typo), Fit::Off);
    let ja = "雨がホームの屋根を叩いた。マラはもう一度時刻表を確かめた。最終のフェリーは水の上の灯籠のようだった。\n";
    let mut j = memory_for("ホーム", ja);
    j.shape = Some(shape_text(&shape("ホーム", ja)));
    assert_eq!(
        fit(&j, "ホーム", &ja.replace("もう一度", "もう一回")),
        Fit::Close
    );
}

fn memory_for(title: &str, body: &str) -> SceneMemory {
    SceneMemory {
        v: 1,
        id: "s1".into(),
        hash: memory::hash(title, body),
        provider: AiProviderId::Ollama,
        model: "m".into(),
        built: "2026-10-28T10:00:00+07:00".into(),
        summary: "s".into(),
        who: vec![],
        place: vec![],
        when: None,
        changes: vec![],
        entries: vec![],
        tokens: AiTokens::default(),
        shape: None,
    }
}
