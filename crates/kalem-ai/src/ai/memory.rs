use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use super::book::{Book, Entry, Scene};
use super::engine::{Engine, Request};
use super::failures::{self, Fail};
use super::log::log;
use super::model::*;
use super::reasoning::Think;
use super::tokens::tokens;
use kalem_core::Result;
use kalem_core::fs::{ProjectFs, io_err};
use kalem_core::project::ids;

pub use super::memfile::{DIR, SCENES, State, file_path, hash, read, scenes_dir, to_bytes};
use super::memfile::{Fit, fit, shape, shape_text};

pub const PROMPT: &str = include_str!("../../../../src-tauri/resources/ai/memory-prompt.v1.txt");
pub const MAX_OUTPUT: u32 = 600;
pub const OUTPUT_PER_SCENE: u32 = 300;
pub const BOOK_HEADROOM: u32 = 8_000;
pub const SUMMARY_MAX: usize = 1_000;
pub const SUMMARY_WORD_SLACK: usize = SUMMARY_MAX / 5;
pub const ORPHAN_GRACE: Duration = Duration::from_secs(10 * 60);

pub fn shared_block(entries: &[Entry]) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    Some(
        sorted
            .iter()
            .map(|e| {
                format!(
                    "{}\t{}\t{}\t{}\n",
                    e.id,
                    kalem_core::codex::kind_label(e.kind, e.custom_kind.as_deref()),
                    e.title,
                    e.aliases.join("; ")
                )
            })
            .collect(),
    )
}

pub fn input(scene: &Scene) -> String {
    format!(
        "Scene id: {}\nTitle: {}\n\n{}",
        scene.id,
        scene.title,
        super::place::without_comments(&scene.body)
    )
}

pub fn request(model: &str, scene: &Scene, shared: &Option<String>) -> Request {
    Request {
        model: model.to_string(),
        instructions: PROMPT.to_string(),
        shared: shared.clone(),
        input: input(scene),
        max_output: MAX_OUTPUT,
        think: Think::Least,
    }
}

fn state_of(m: Option<&SceneMemory>, scene: &Scene) -> (State, bool) {
    match m.map(|m| fit(m, &scene.title, &scene.body)) {
        Some(Fit::Exact) => (State::Built, false),
        Some(Fit::Close) => (State::Built, true),
        Some(Fit::Off) => (State::Stale, false),
        None => (State::Missing, false),
    }
}

type Scanned = (Option<SceneMemory>, State, bool);

fn scan(fs: &dyn ProjectFs, root: &Path, book: &Book) -> Vec<Scanned> {
    book.scenes
        .iter()
        .map(|s| {
            let m = read(fs, root, &s.id);
            let (st, close) = state_of(m.as_ref(), s);
            (m, st, close)
        })
        .collect()
}

pub fn status(fs: &dyn ProjectFs, root: &Path, book: &Book) -> Result<AiMemoryStatus> {
    Ok(status_of(&scan(fs, root, book)))
}

fn status_of(all: &[Scanned]) -> AiMemoryStatus {
    let count = |st: State| all.iter().filter(|(_, s, _)| *s == st).count() as u32;
    let newest = all
        .iter()
        .filter_map(|(m, _, _)| m.as_ref())
        .filter_map(|m| {
            chrono::DateTime::parse_from_rfc3339(&m.built)
                .ok()
                .map(|t| (t, m))
        })
        .max_by_key(|(t, _)| *t)
        .map(|(_, m)| m);
    AiMemoryStatus {
        scenes: all.len() as u32,
        built: count(State::Built),
        changed: all.iter().filter(|(_, _, close)| *close).count() as u32,
        stale: count(State::Stale),
        missing: count(State::Missing),
        model: newest.map(|m| AiModelRef {
            provider: m.provider,
            model: m.model.clone(),
        }),
        built_at: newest.map(|m| m.built.clone()),
    }
}

pub fn sends(has_lore: bool) -> Vec<AiSend> {
    let mut sends = vec![AiSend::SceneTitles, AiSend::SceneText, AiSend::CodexEntries];
    if has_lore {
        sends.push(AiSend::LoreEntries);
    }
    sends
}

pub struct EstimateFacts {
    pub context: u32,
    pub price: Option<(f64, f64)>,
    pub reasoning: u32,
    pub cloud: bool,
    pub consent_needed: bool,
}

pub fn book_tokens(book: &Book) -> u32 {
    let mut n = tokens(book.logline.as_deref().unwrap_or(""))
        + tokens(book.synopsis.as_deref().unwrap_or(""));
    for s in &book.scenes {
        n += tokens(&s.title) + tokens(&s.body);
    }
    for e in &book.entries {
        n += tokens(&e.title) + tokens(e.summary.as_deref().unwrap_or("")) + tokens(&e.body);
        n += e.aliases.iter().map(|a| tokens(a)).sum::<u32>();
    }
    n
}

fn selected(all: &[Scanned], scope: AiMemoryScope) -> Vec<usize> {
    (0..all.len())
        .filter(|&i| scope == AiMemoryScope::All || all[i].1 != State::Built)
        .collect()
}

pub fn estimate(
    fs: &dyn ProjectFs,
    root: &Path,
    book: &Book,
    model: &AiModelRef,
    scope: AiMemoryScope,
    facts: &EstimateFacts,
) -> Result<AiMemoryEstimate> {
    let all = scan(fs, root, book);
    let pick = selected(&all, scope);
    let fixed = tokens(PROMPT) + shared_block(&book.entries).map_or(0, |s| tokens(&s));
    let input_tokens: u32 = pick
        .iter()
        .map(|&i| fixed + tokens(&input(&book.scenes[i])))
        .sum();
    let output_tokens = (OUTPUT_PER_SCENE + facts.reasoning) * pick.len() as u32;
    let book_tokens = book_tokens(book);
    let sends = sends(book.has_lore());
    Ok(AiMemoryEstimate {
        model: model.clone(),
        scope,
        scenes: pick.len() as u32,
        fresh: (all.len() - pick.len()) as u32,
        input_tokens,
        output_tokens,
        book_tokens,
        context: facts.context,
        fits: book_tokens as u64 + BOOK_HEADROOM as u64 <= facts.context as u64,
        cost_usd: facts.price.map(|(i, o)| {
            let usd = (input_tokens as f64 * i + output_tokens as f64 * o) / 1_000_000.0;
            (usd * 1_000_000.0).round() / 1_000_000.0
        }),
        cloud: facts.cloud,
        consent_needed: facts.consent_needed,
        sends,
    })
}

pub struct Resolver {
    ids: HashSet<String>,
    names: HashMap<String, String>,
}

fn key(s: &str) -> String {
    s.trim().nfc().collect::<String>().to_lowercase()
}

impl Resolver {
    pub fn new(entries: &[Entry]) -> Self {
        let mut sorted: Vec<&Entry> = entries.iter().collect();
        sorted.sort_by(|a, b| a.id.cmp(&b.id));
        let mut names = HashMap::new();
        for e in &sorted {
            for n in std::iter::once(&e.title).chain(&e.aliases) {
                names.entry(key(n)).or_insert_with(|| e.id.clone());
            }
        }
        Resolver {
            ids: entries.iter().map(|e| e.id.clone()).collect(),
            names,
        }
    }

    pub fn resolve(&self, item: &str) -> AiMemoryRef {
        let item = item.trim();
        if self.ids.contains(item) {
            return AiMemoryRef {
                id: Some(item.to_string()),
                name: None,
            };
        }
        match self.names.get(&key(item)) {
            Some(id) => AiMemoryRef {
                id: Some(id.clone()),
                name: None,
            },
            None => AiMemoryRef {
                id: None,
                name: Some(item.to_string()),
            },
        }
    }
}

pub fn cut_summary(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() <= SUMMARY_MAX {
        return s.to_string();
    }
    let end = s
        .char_indices()
        .nth(SUMMARY_MAX)
        .map_or(s.len(), |(i, _)| i);
    let head = &s[..end];
    let cut = if s[end..].starts_with(char::is_whitespace) {
        head
    } else {
        match head.rfind(char::is_whitespace) {
            Some(i) if head[i..].chars().count() <= SUMMARY_WORD_SLACK => &head[..i],
            _ => head,
        }
    };
    cut.trim_end().to_string()
}

fn strings(v: Option<&Value>) -> Vec<String> {
    let items: Vec<&Value> = match v {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(s @ Value::String(_)) => vec![s],
        _ => Vec::new(),
    };
    items
        .into_iter()
        .filter_map(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn parse_reply(text: &str) -> Option<serde_json::Map<String, Value>> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end < start {
        return None;
    }
    match serde_json::from_str::<Value>(&text[start..=end]).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

pub struct Made<'a> {
    pub scene: &'a Scene,
    pub hash: String,
    pub provider: AiProviderId,
    pub model: &'a str,
    pub built: String,
    pub tokens: AiTokens,
}

pub fn scene_memory(
    made: Made<'_>,
    reply: &str,
    resolver: &Resolver,
) -> std::result::Result<SceneMemory, AiFailure> {
    let obj = parse_reply(reply).ok_or(AiFailure::BadResponse)?;
    let summary = cut_summary(obj.get("summary").and_then(Value::as_str).unwrap_or(""));
    if summary.is_empty() {
        return Err(AiFailure::BadResponse);
    }
    let refs = |key: &str| {
        let mut out: Vec<AiMemoryRef> = Vec::new();
        for item in strings(obj.get(key)) {
            let r = resolver.resolve(&item);
            if !out.contains(&r) {
                out.push(r);
            }
        }
        out
    };
    let who = refs("who");
    let place = refs("where");
    let when = obj
        .get("when")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let mut entries: BTreeSet<String> = made.scene.mentions.iter().cloned().collect();
    entries.extend(who.iter().chain(&place).filter_map(|r| r.id.clone()));
    Ok(SceneMemory {
        v: 1,
        id: made.scene.id.clone(),
        hash: made.hash,
        provider: made.provider,
        model: made.model.to_string(),
        built: made.built,
        summary,
        who,
        place,
        when,
        changes: strings(obj.get("changes")),
        entries: entries.into_iter().collect(),
        tokens: made.tokens,
        shape: Some(shape_text(&shape(&made.scene.title, &made.scene.body))),
    })
}

pub fn now_rfc3339() -> String {
    chrono::Local::now()
        .format("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

pub type KnownNow<'a> = &'a dyn Fn() -> Option<HashSet<String>>;

pub struct BuildCx<'a> {
    pub job: u32,
    pub cancel: &'a AtomicBool,
    pub now: &'a dyn Fn() -> String,
    pub known_now: KnownNow<'a>,
}

pub fn stopped(
    fs: &dyn ProjectFs,
    root: &Path,
    book: &Book,
    failure: AiFailure,
) -> Result<AiMemoryBuilt> {
    Ok(AiMemoryBuilt {
        built: 0,
        fresh: 0,
        failed: Vec::new(),
        stopped: Some(failure),
        cancelled: false,
        input_tokens: 0,
        output_tokens: 0,
        cached_tokens: 0,
        status: status(fs, root, book)?,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn build(
    fs: &dyn ProjectFs,
    root: &Path,
    book: &Book,
    engine: &dyn Engine,
    model: &AiModelRef,
    scope: AiMemoryScope,
    cx: &BuildCx<'_>,
    progress: &mut dyn FnMut(AiMemoryProgress),
) -> Result<AiMemoryBuilt> {
    let all = scan(fs, root, book);
    let pick = selected(&all, scope);
    let total = pick.len() as u32;
    let shared = shared_block(&book.entries);
    let resolver = Resolver::new(&book.entries);
    let mut out = AiMemoryBuilt {
        built: 0,
        fresh: (all.len() - pick.len()) as u32,
        failed: Vec::new(),
        stopped: None,
        cancelled: false,
        input_tokens: 0,
        output_tokens: 0,
        cached_tokens: 0,
        status: status_of(&all),
    };
    let mut done = 0u32;
    log(&format!("memory build: {total} scenes"));
    for &i in &pick {
        if cx.cancel.load(Ordering::SeqCst) {
            out.cancelled = true;
            break;
        }
        let scene = &book.scenes[i];
        progress(AiMemoryProgress {
            job: cx.job,
            done,
            total,
            id: Some(scene.id.clone()),
        });
        let req = request(&model.model, scene, &shared);
        match engine.complete(&req, cx.cancel) {
            Ok(reply) => {
                out.input_tokens += reply.tokens.input;
                out.output_tokens += reply.tokens.output;
                out.cached_tokens += reply.tokens.cached;
                let made = Made {
                    scene,
                    hash: hash(&scene.title, &scene.body),
                    provider: model.provider,
                    model: &model.model,
                    built: (cx.now)(),
                    tokens: reply.tokens,
                };
                match scene_memory(made, &reply.text, &resolver) {
                    Ok(mem) => {
                        let dir = scenes_dir(root);
                        fs.create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
                        fs.write_atomic(&file_path(root, &scene.id), &to_bytes(&mem))?;
                        out.built += 1;
                    }
                    Err(f) => out.failed.push(AiMemoryFailed {
                        id: scene.id.clone(),
                        failure: f,
                    }),
                }
            }
            Err(Fail {
                failure: AiFailure::Cancelled,
                ..
            }) => {
                out.cancelled = true;
                break;
            }
            Err(f) if failures::stops_build(f.failure) => {
                out.stopped = Some(f.failure);
                break;
            }
            Err(f) => out.failed.push(AiMemoryFailed {
                id: scene.id.clone(),
                failure: f.failure,
            }),
        }
        done += 1;
    }
    progress(AiMemoryProgress {
        job: cx.job,
        done,
        total,
        id: None,
    });
    if !book.complete {
        log("memory build: the project view was incomplete; no memory file removed");
    } else if let Some(now) = (cx.known_now)() {
        remove_orphans(fs, root, &book.known_ids, &now, SystemTime::now());
    } else {
        log("memory build: the project view is incomplete; no memory file removed");
    }
    log(&format!(
        "memory build: {} built, {} failed, stopped {:?}, cancelled {}",
        out.built,
        out.failed.len(),
        out.stopped,
        out.cancelled
    ));
    out.status = status(fs, root, book)?;
    Ok(out)
}

pub fn remove_orphans(
    fs: &dyn ProjectFs,
    root: &Path,
    before: &HashSet<String>,
    after: &HashSet<String>,
    now: SystemTime,
) {
    let dir = scenes_dir(root);
    let Ok(list) = fs.list(&dir) else {
        return;
    };
    for e in list.into_iter().filter(|e| e.is_file) {
        let Some(id) = e.name.strip_suffix(".json") else {
            continue;
        };
        if !ids::is_valid(id) || before.contains(id) || after.contains(id) {
            continue;
        }
        let old = e
            .modified
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age >= ORPHAN_GRACE);
        if old {
            match fs.remove_file(&dir.join(&e.name)) {
                Ok(()) => log("memory build: removed an orphan memory file"),
                Err(err) => log(&format!("memory build: orphan not removed: {}", err.kind())),
            }
        }
    }
}

pub const KEEP: &str = "codex-dismissed.json";

pub fn clear(fs: &dyn ProjectFs, root: &Path) -> Result<()> {
    let dir = root.join(".kalem").join("ai");
    if fs.stat(&dir).map_err(|e| io_err(&dir, e))?.is_none() {
        return Ok(());
    }
    if fs.is_link(&dir).map_err(|e| io_err(&dir, e))? {
        return fs.remove_link(&dir).map_err(|e| io_err(&dir, e));
    }
    let mut kept = false;
    for e in fs.list(&dir).map_err(|e| io_err(&dir, e))? {
        let p = dir.join(&e.name);
        let link = fs.is_link(&p).map_err(|er| io_err(&p, er))?;
        if e.name == KEEP && e.is_file && !link {
            kept = true;
        } else if link {
            fs.remove_link(&p).map_err(|er| io_err(&p, er))?;
        } else if e.is_dir {
            remove_tree(fs, &p)?;
        } else {
            fs.remove_file(&p).map_err(|er| io_err(&p, er))?;
        }
    }
    if kept {
        return Ok(());
    }
    fs.remove_dir(&dir).map_err(|e| io_err(&dir, e))
}

fn remove_tree(fs: &dyn ProjectFs, dir: &Path) -> Result<()> {
    if fs.is_link(dir).map_err(|e| io_err(dir, e))? {
        return fs.remove_link(dir).map_err(|e| io_err(dir, e));
    }
    for e in fs.list(dir).map_err(|e| io_err(dir, e))? {
        let p = dir.join(&e.name);
        if fs.is_link(&p).map_err(|er| io_err(&p, er))? {
            fs.remove_link(&p).map_err(|er| io_err(&p, er))?;
        } else if e.is_dir {
            remove_tree(fs, &p)?;
        } else {
            fs.remove_file(&p).map_err(|er| io_err(&p, er))?;
        }
    }
    fs.remove_dir(dir).map_err(|e| io_err(dir, e))
}
