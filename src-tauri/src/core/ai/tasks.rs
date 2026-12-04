use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use serde_json::Value;

use super::book::{Book, Child, Entry};
use super::cite;
use super::codex_suggest;
use super::engine::{Engine, OLLAMA_MAX_CTX, Request};
use super::failures::{self, Fail};
use super::log::log;
use super::memfile;
use super::memory::{self, Resolver};
use super::model::*;
use super::place::{self, byte_at, utf16_at, without_comments, without_comments_in};
use super::reasoning::Think;
use super::reply;
use super::service::{Ai, JobGuard, lock, pid};
use super::settings;
use super::tokens::tokens;
use crate::core::counts;
use crate::core::fs::ProjectFs;
use crate::core::store::hash;
use crate::core::{Error, Result};

pub const ALL: [AiTaskKind; 6] = [
    AiTaskKind::Synopsis,
    AiTaskKind::Continuity,
    AiTaskKind::Feedback,
    AiTaskKind::Edit,
    AiTaskKind::Ask,
    AiTaskKind::Codex,
];

pub fn kind_of(task: &AiTask) -> AiTaskKind {
    match task {
        AiTask::Synopsis { .. } => AiTaskKind::Synopsis,
        AiTask::Continuity { .. } => AiTaskKind::Continuity,
        AiTask::Feedback { .. } => AiTaskKind::Feedback,
        AiTask::Edit { .. } => AiTaskKind::Edit,
        AiTask::Ask { .. } => AiTaskKind::Ask,
        AiTask::Codex {} => AiTaskKind::Codex,
    }
}

pub fn prompt(kind: AiTaskKind) -> &'static str {
    match kind {
        AiTaskKind::Synopsis => include_str!("../../../resources/ai/synopsis-prompt.v1.txt"),
        AiTaskKind::Continuity => include_str!("../../../resources/ai/continuity-prompt.v1.txt"),
        AiTaskKind::Feedback => include_str!("../../../resources/ai/feedback-prompt.v1.txt"),
        AiTaskKind::Edit => include_str!("../../../resources/ai/edit-prompt.v1.txt"),
        AiTaskKind::Ask => include_str!("../../../resources/ai/ask-prompt.v1.txt"),
        AiTaskKind::Codex => include_str!("../../../resources/ai/codex-prompt.v1.txt"),
    }
}

pub fn caps(kind: AiTaskKind) -> (u32, u32) {
    match kind {
        AiTaskKind::Synopsis => (150, 1_000),
        AiTaskKind::Continuity | AiTaskKind::Feedback => (700, 4_000),
        AiTaskKind::Edit => (1_000, 4_000),
        AiTaskKind::Ask => (600, 3_000),
        AiTaskKind::Codex => (300, 2_000),
    }
}

pub fn want(kind: AiTaskKind) -> Think {
    match kind {
        AiTaskKind::Synopsis | AiTaskKind::Codex => Think::Least,
        AiTaskKind::Continuity | AiTaskKind::Feedback | AiTaskKind::Edit | AiTaskKind::Ask => {
            Think::Low
        }
    }
}

pub fn item_cap(kind: AiTaskKind) -> usize {
    match kind {
        AiTaskKind::Continuity | AiTaskKind::Edit => 12,
        AiTaskKind::Feedback => 8,
        AiTaskKind::Codex => codex_suggest::TOP,
        AiTaskKind::Synopsis | AiTaskKind::Ask => 1,
    }
}

pub const EDIT_MAX_WORDS: u32 = 2_000;
pub const ASK_SLACK: u32 = 512;

#[derive(Debug, Clone, PartialEq)]
pub struct Planned {
    pub target: String,
    pub req: Request,
    pub base_hash: Option<String>,
    pub at: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub kind: AiTaskKind,
    pub requests: Vec<Planned>,
    pub sends: Vec<AiSend>,
    pub words: u32,
    pub entries: u32,
    pub lore: u32,
    pub memory_needed: bool,
    pub memory_fresh: bool,
    pub edit_too_long: bool,
    pub keys: Vec<String>,
    pub candidates: Vec<AiCodexCandidate>,
}

pub struct Facts<'a> {
    pub fresh: &'a HashMap<String, SceneMemory>,
    pub all: &'a HashMap<String, SceneMemory>,
    pub dismissed: &'a std::collections::BTreeSet<String>,
    pub context: u32,
    pub model: &'a str,
}

pub fn memories(
    fs: &dyn ProjectFs,
    root: &Path,
    book: &Book,
) -> (HashMap<String, SceneMemory>, HashMap<String, SceneMemory>) {
    let mut fresh = HashMap::new();
    let mut all = HashMap::new();
    for s in &book.scenes {
        if let Some(m) = memfile::read(fs, root, &s.id) {
            if memfile::current(&m, &s.title, &s.body) {
                fresh.insert(s.id.clone(), m.clone());
            }
            all.insert(s.id.clone(), m);
        }
    }
    (fresh, all)
}

pub fn entries_block(entries: &[Entry]) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    let mut s = String::new();
    for e in sorted {
        let aliases: Vec<&str> = e
            .aliases
            .iter()
            .chain(&e.disabled)
            .map(String::as_str)
            .collect();
        s.push_str(&format!(
            "### {}\t{}\t{}\nAliases: {}\n",
            e.id,
            crate::core::codex::kind_label(e.kind, e.custom_kind.as_deref()),
            e.title,
            aliases.join("; ")
        ));
        for (name, value) in &e.fields {
            s.push_str(&format!("Field {name}: {value}\n"));
        }
        s.push_str(&format!(
            "Summary: {}\n",
            e.summary.as_deref().unwrap_or("").trim()
        ));
        s.push_str(&format!("{}\n\n", without_comments(&e.body).trim_end()));
    }
    Some(s)
}

pub fn scene_text(body: &str, range: Option<AiRange>) -> Result<String> {
    match range {
        None => Ok(without_comments(body)),
        Some(r) => {
            if r.start > r.end {
                return Err(Error::Invalid("a range ends before it starts".into()));
            }
            let (a, b) = (byte_at(body, r.start), byte_at(body, r.end));
            Ok(without_comments_in(body, a..b))
        }
    }
}

fn words(text: &str) -> u32 {
    counts::count(text).words
}

fn positions(book: &Book) -> HashMap<String, usize> {
    fn walk(book: &Book, id: &str, out: &mut HashMap<String, usize>, depth: usize) {
        if depth > 64 || out.contains_key(id) {
            return;
        }
        let n = out.len();
        out.insert(id.to_string(), n);
        let Some(f) = book.folder(id) else { return };
        for c in &f.children {
            match c {
                Child::Scene(s) => {
                    let n = out.len();
                    out.entry(s.clone()).or_insert(n);
                }
                Child::Folder(sub) => walk(book, sub, out, depth + 1),
            }
        }
    }
    let mut out = HashMap::new();
    if let Some(root) = book.folders.first() {
        walk(book, &root.id, &mut out, 0);
    }
    for s in &book.scenes {
        let n = out.len();
        out.entry(s.id.clone()).or_insert(n);
    }
    out
}

fn sorted_targets(book: &Book, ids: &[String]) -> Vec<String> {
    let pos = positions(book);
    let mut v: Vec<String> = ids.to_vec();
    v.sort_by_key(|id| pos.get(id).copied().unwrap_or(usize::MAX));
    v.dedup();
    v
}

fn scene_or_404<'a>(book: &'a Book, id: &str) -> Result<&'a super::book::Scene> {
    book.scene(id)
        .ok_or_else(|| Error::NotFound(id.to_string()))
}

fn request(kind: AiTaskKind, model: &str, shared: Option<String>, input: String) -> Request {
    Request {
        model: model.to_string(),
        instructions: prompt(kind).to_string(),
        shared,
        input,
        max_output: caps(kind).1,
        think: want(kind),
    }
}

fn folder_lines(
    book: &Book,
    fresh: &HashMap<String, SceneMemory>,
    id: &str,
    out: &mut String,
    words_sent: &mut u32,
    depth: usize,
) {
    let Some(f) = book.folder(id) else { return };
    if depth > 64 {
        return;
    }
    for c in &f.children {
        match c {
            Child::Scene(sid) => {
                let Some(s) = book.scene(sid) else { continue };
                let text = match (
                    s.synopsis
                        .as_deref()
                        .map(str::trim)
                        .filter(|t| !t.is_empty()),
                    fresh.get(sid),
                ) {
                    (Some(sy), _) => sy.to_string(),
                    (None, Some(m)) => m.summary.clone(),
                    (None, None) => {
                        let t = without_comments(&s.body);
                        *words_sent += words(&t);
                        t.trim_end().to_string()
                    }
                };
                out.push_str(&format!("## {}\n{text}\n\n", s.title));
            }
            Child::Folder(fid) => {
                let Some(sub) = book.folder(fid) else {
                    continue;
                };
                match sub
                    .synopsis
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                {
                    Some(sy) => out.push_str(&format!("## {}\n{sy}\n\n", sub.title)),
                    None => folder_lines(book, fresh, fid, out, words_sent, depth + 1),
                }
            }
        }
    }
}

fn ref_names(book: &Book, refs: &[AiMemoryRef]) -> Vec<String> {
    refs.iter()
        .filter_map(|r| match (&r.id, &r.name) {
            (Some(id), _) => book
                .entries
                .iter()
                .find(|e| &e.id == id)
                .map(|e| e.title.clone())
                .or_else(|| Some(id.clone())),
            (None, Some(n)) => Some(n.clone()),
            _ => None,
        })
        .collect()
}

fn earlier_lines(book: &Book, fresh: &HashMap<String, SceneMemory>, before: usize) -> String {
    let mut out = String::new();
    for s in &book.scenes[..before] {
        let Some(m) = fresh.get(&s.id) else { continue };
        let mut parts = Vec::new();
        let who = ref_names(book, &m.who);
        if !who.is_empty() {
            parts.push(format!("who {}", who.join(", ")));
        }
        let place = ref_names(book, &m.place);
        if !place.is_empty() {
            parts.push(format!("where {}", place.join(", ")));
        }
        if let Some(w) = m.when.as_deref().filter(|w| !w.trim().is_empty()) {
            parts.push(format!("when {}", w.trim()));
        }
        if !m.changes.is_empty() {
            parts.push(format!("changes {}", m.changes.join(" ")));
        }
        if !parts.is_empty() {
            out.push_str(&format!("- {}: {}\n", s.title, parts.join("; ")));
        }
    }
    out
}

fn lore_count(book: &Book) -> u32 {
    book.entries
        .iter()
        .filter(|e| e.kind == crate::core::model::CodexKind::Lore)
        .count() as u32
}

fn with_lore(mut v: Vec<AiSend>, book: &Book) -> Vec<AiSend> {
    if book.has_lore() {
        v.push(AiSend::LoreEntries);
    }
    v
}

pub fn plan(book: &Book, task: &AiTask, f: &Facts<'_>) -> Result<Plan> {
    let kind = kind_of(task);
    let mut p = Plan {
        kind,
        requests: Vec::new(),
        sends: Vec::new(),
        words: 0,
        entries: 0,
        lore: 0,
        memory_needed: false,
        memory_fresh: false,
        edit_too_long: false,
        keys: Vec::new(),
        candidates: Vec::new(),
    };
    let one_scene = |id: &str, range: Option<AiRange>| -> Result<(String, String, Option<u32>)> {
        let s = scene_or_404(book, id)?;
        let text = scene_text(&s.body, range)?;
        let at = match range {
            Some(r) => utf16_at(&s.body, byte_at(&s.body, r.end)),
            None => utf16_at(&s.body, s.body.len()),
        };
        Ok((text, hash(s.body.as_bytes()), Some(at)))
    };
    match task {
        AiTask::Synopsis { ids } => {
            let mut folders = false;
            for id in sorted_targets(book, ids) {
                if let Some(s) = book.scene(&id) {
                    let text = without_comments(&s.body);
                    p.words += words(&text);
                    let input = format!("Scene id: {}\nTitle: {}\n\n{text}", s.id, s.title);
                    p.requests.push(Planned {
                        target: id.clone(),
                        req: request(kind, f.model, None, input),
                        base_hash: Some(hash(s.body.as_bytes())),
                        at: None,
                    });
                } else if let Some(folder) = book.folder(&id) {
                    folders = true;
                    let mut input = format!("Folder: {}\n\n", folder.title);
                    folder_lines(book, f.fresh, &id, &mut input, &mut p.words, 0);
                    p.requests.push(Planned {
                        target: id.clone(),
                        req: request(kind, f.model, None, input),
                        base_hash: None,
                        at: None,
                    });
                } else {
                    return Err(Error::NotFound(id));
                }
            }
            p.sends = vec![AiSend::SceneTitles, AiSend::SceneText];
            if folders {
                p.sends.push(AiSend::Synopses);
            }
        }
        AiTask::Continuity { ids, range } => {
            let mut targets = Vec::new();
            for id in sorted_targets(book, ids) {
                if book.scene(&id).is_some() {
                    targets.push(id);
                } else if book.folder(&id).is_some() {
                    targets.extend(book.scenes_under(&id));
                } else {
                    return Err(Error::NotFound(id));
                }
            }
            let mut seen = HashSet::new();
            targets.retain(|t| seen.insert(t.clone()));
            if range.is_some() && (targets.len() != 1 || ids.len() != 1) {
                return Err(Error::Invalid("a range goes with one scene".into()));
            }
            let shared = entries_block(&book.entries);
            let index: HashMap<&str, usize> = book
                .scenes
                .iter()
                .enumerate()
                .map(|(i, s)| (s.id.as_str(), i))
                .collect();
            let mut used_memory = false;
            for id in targets {
                let (text, base, at) = one_scene(&id, *range)?;
                let s = scene_or_404(book, &id)?;
                p.words += words(&text);
                let mut input = format!("Scene id: {}\nTitle: {}\n\n{text}", s.id, s.title);
                let earlier = earlier_lines(book, f.fresh, index[id.as_str()]);
                if !earlier.is_empty() {
                    used_memory = true;
                    input.push_str("\n\nEarlier scenes:\n");
                    input.push_str(&earlier);
                }
                p.requests.push(Planned {
                    target: id,
                    req: request(kind, f.model, shared.clone(), input),
                    base_hash: Some(base),
                    at,
                });
            }
            p.entries = book.entries.len() as u32;
            p.lore = lore_count(book);
            p.sends = with_lore(
                vec![AiSend::SceneTitles, AiSend::SceneText, AiSend::CodexEntries],
                book,
            );
            if used_memory {
                p.sends.push(AiSend::Synopses);
            }
        }
        AiTask::Feedback { id, range, focus } => {
            let (text, base, at) = one_scene(id, *range)?;
            let s = scene_or_404(book, id)?;
            p.words = words(&text);
            let mut input = format!("Title: {}\n\n{text}", s.title);
            if let Some(focus) = focus.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
                input.push_str(&format!("\n\nFocus: {focus}"));
            }
            p.requests.push(Planned {
                target: id.clone(),
                req: request(kind, f.model, None, input),
                base_hash: Some(base),
                at,
            });
            p.sends = vec![AiSend::SceneTitles, AiSend::SceneText];
        }
        AiTask::Edit {
            id,
            range,
            instruction,
        } => {
            let (text, base, at) = one_scene(id, *range)?;
            let s = scene_or_404(book, id)?;
            p.words = words(&text);
            p.edit_too_long = p.words > EDIT_MAX_WORDS;
            let mut input = format!("Title: {}\n\n{text}", s.title);
            if let Some(i) = instruction
                .as_deref()
                .map(str::trim)
                .filter(|x| !x.is_empty())
            {
                input.push_str(&format!("\n\nInstruction: {i}"));
            }
            p.requests.push(Planned {
                target: id.clone(),
                req: request(kind, f.model, None, input),
                base_hash: Some(base),
                at,
            });
            p.sends = vec![AiSend::SceneTitles, AiSend::SceneText];
        }
        AiTask::Ask { question } => {
            let q = question.trim();
            if q.is_empty() {
                return Err(Error::Invalid("the question is blank".into()));
            }
            let input = format!("Question: {q}");
            let fixed = tokens(prompt(kind)) + tokens(&input) + caps(kind).1 + ASK_SLACK;
            let budget = f.context.saturating_sub(fixed);
            let cx = super::context::assemble(book, f.fresh, budget, q);
            for id in &cx.scenes {
                if let Some(s) = book.scene(id) {
                    p.words += words(&without_comments(&s.body));
                }
            }
            p.keys = cx.keys;
            p.requests.push(Planned {
                target: String::new(),
                req: request(kind, f.model, Some(cx.text), input),
                base_hash: None,
                at: None,
            });
            p.entries = book.entries.len() as u32;
            p.lore = lore_count(book);
            p.sends = with_lore(
                vec![AiSend::SceneTitles, AiSend::SceneText, AiSend::CodexEntries],
                book,
            );
            p.sends.push(AiSend::Synopses);
        }
        AiTask::Codex {} => {
            p.memory_needed = f.all.is_empty();
            p.candidates = codex_suggest::candidates(book, f.all, f.dismissed);
            if !p.candidates.is_empty() {
                let input: String = p
                    .candidates
                    .iter()
                    .map(|c| format!("{}\t{}\t{}\n", c.name, c.scenes, c.snippet))
                    .collect();
                p.requests.push(Planned {
                    target: String::new(),
                    req: request(kind, f.model, memory::shared_block(&book.entries), input),
                    base_hash: None,
                    at: None,
                });
            }
            p.entries = book.entries.len() as u32;
            p.lore = lore_count(book);
            p.sends = with_lore(vec![AiSend::CodexEntries], book);
            p.sends.push(AiSend::Synopses);
            p.sends.push(AiSend::SceneText);
        }
    }
    p.sends.sort();
    p.sends.dedup();
    p.memory_fresh = !p.requests.is_empty()
        && p.requests
            .iter()
            .all(|r| !r.target.is_empty() && f.fresh.contains_key(&r.target));
    Ok(p)
}

pub fn request_tokens(r: &Request) -> u32 {
    tokens(&r.instructions) + r.shared.as_deref().map_or(0, tokens) + tokens(&r.input)
}

pub fn fits(plan: &Plan, context: u32) -> bool {
    plan.requests
        .iter()
        .all(|r| request_tokens(&r.req) as u64 + r.req.max_output as u64 <= context as u64)
}

pub struct Parsed {
    pub items: Vec<AiPlaceItem>,
    pub unreadable: u32,
}

pub fn continuity_items(text: &str, book: &Book) -> Option<Parsed> {
    let got = reply::items(text, item_cap(AiTaskKind::Continuity), reply::continuity_ok)?;
    let resolver = Resolver::new(&book.entries);
    let items = got
        .items
        .iter()
        .map(|o| {
            let mut titles: Vec<String> = Vec::new();
            for name in o
                .get("entries")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if let Some(id) = resolver.resolve(name).id
                    && let Some(e) = book.entries.iter().find(|e| e.id == id)
                    && !titles.contains(&e.title)
                {
                    titles.push(e.title.clone());
                }
            }
            let problem = reply::text(o, "problem").unwrap_or("").to_string();
            let text = if titles.is_empty() {
                problem
            } else {
                format!("{problem} ({})", titles.join("; "))
            };
            AiPlaceItem::Note {
                anchor: reply::text(o, "quote").map(str::to_string),
                text,
                at: None,
            }
        })
        .collect();
    Some(Parsed {
        items,
        unreadable: got.unreadable,
    })
}

pub fn feedback_items(text: &str, at: Option<u32>) -> Option<Parsed> {
    let got = reply::items(text, item_cap(AiTaskKind::Feedback), reply::feedback_ok)?;
    let items = got
        .items
        .iter()
        .map(|o| {
            let quote = reply::text(o, "quote").filter(|q| !q.is_empty());
            AiPlaceItem::Note {
                anchor: quote.map(str::to_string),
                text: reply::text(o, "note").unwrap_or("").to_string(),
                at: if quote.is_none() { at } else { None },
            }
        })
        .collect();
    Some(Parsed {
        items,
        unreadable: got.unreadable,
    })
}

pub fn edit_items(text: &str, body: &str) -> Option<Parsed> {
    let got = reply::items(text, usize::MAX, reply::edit_ok)?;
    let mut unreadable = got.unreadable;
    let mut kept: Vec<AiPlaceItem> = Vec::new();
    for o in &got.items {
        let old = o.get("old").and_then(Value::as_str).unwrap_or("");
        let new = o.get("new").and_then(Value::as_str).unwrap_or("");
        let why = reply::text(o, "why").unwrap_or("");
        let bad = words(new) > 2 * words(old) + 20
            || place::has_token(old)
            || place::has_token(new)
            || new.contains('\n')
            || new.contains('\r');
        if bad {
            unreadable += 1;
            continue;
        }
        let item = AiPlaceItem::Edit {
            old: old.to_string(),
            new: new.to_string(),
            why: why.to_string(),
        };
        let mut trial = kept.clone();
        trial.push(item.clone());
        let (_, outcomes) = place::place(body, &trial);
        if outcomes.last() == Some(&AiPlaceOutcome::Overlap) {
            unreadable += 1;
            continue;
        }
        if kept.len() < item_cap(AiTaskKind::Edit) {
            kept.push(item);
        }
    }
    Some(Parsed {
        items: kept,
        unreadable,
    })
}

pub fn codex_ideas(
    text: &str,
    book: &Book,
    candidates: &[AiCodexCandidate],
) -> Option<(Vec<AiCodexIdea>, u32)> {
    let got = reply::items(text, usize::MAX, reply::codex_ok)?;
    let resolver = Resolver::new(&book.entries);
    let mut unreadable = got.unreadable;
    let mut ideas: Vec<AiCodexIdea> = Vec::new();
    for o in &got.items {
        let name = reply::text(o, "name").unwrap_or("");
        let Some(c) = candidates
            .iter()
            .find(|c| reply::name_key(&c.name) == reply::name_key(name))
        else {
            unreadable += 1;
            continue;
        };
        let kind = reply::text(o, "kind").and_then(reply::kind_of);
        let of = match reply::text(o, "of").filter(|s| !s.is_empty()) {
            None => None,
            Some(x) => match resolver.resolve(x).id {
                Some(id) => Some(id),
                None => {
                    unreadable += 1;
                    continue;
                }
            },
        };
        let (Some(kind), true) = (kind, !ideas.iter().any(|i| i.name == c.name)) else {
            continue;
        };
        if ideas.len() < item_cap(AiTaskKind::Codex) {
            ideas.push(AiCodexIdea {
                name: c.name.clone(),
                kind,
                of,
            });
        }
    }
    Some((ideas, unreadable))
}

fn already_there(body: &str, item: &AiPlaceItem) -> bool {
    match item {
        AiPlaceItem::Note {
            anchor: Some(a),
            text,
            ..
        } => body.contains(&format!(
            "{{=={}==}}{{>>{} {}<<}}",
            a.trim(),
            place::MARK,
            place::note_text(text)
        )),
        _ => false,
    }
}

pub struct EstimateFacts {
    pub context: u32,
    pub price: Option<(f64, f64)>,
    pub reasoning: u32,
    pub cloud: bool,
    pub missing: Vec<AiSend>,
}

pub fn estimate_of(p: Plan, model: &AiModelRef, f: &EstimateFacts) -> AiTaskEstimate {
    let input_tokens: u32 = p.requests.iter().map(|r| request_tokens(&r.req)).sum();
    let output_tokens = (caps(p.kind).0 + f.reasoning) * p.requests.len() as u32;
    let fit = fits(&p, f.context);
    let reason = if p.edit_too_long {
        Some(AiTaskBlock::EditTooLong)
    } else if !fit {
        Some(AiTaskBlock::TooLong)
    } else if p.memory_needed {
        Some(AiTaskBlock::NoMemory)
    } else {
        None
    };
    AiTaskEstimate {
        model: model.clone(),
        kind: p.kind,
        requests: p.requests.len() as u32,
        input_tokens,
        output_tokens,
        context: f.context,
        fits: fit && !p.edit_too_long,
        cost_usd: f.price.map(|(i, o)| {
            let usd = (input_tokens as f64 * i + output_tokens as f64 * o) / 1_000_000.0;
            (usd * 1_000_000.0).round() / 1_000_000.0
        }),
        cloud: f.cloud,
        consent_needed: !f.missing.is_empty(),
        missing_sends: f.missing.clone(),
        sends: p.sends,
        words: p.words,
        entries: p.entries,
        lore: p.lore,
        memory_needed: p.memory_needed,
        memory_fresh: p.memory_fresh,
        reason,
    }
}

struct TaskGuard<'a>(&'a Ai, PathBuf);

impl Drop for TaskGuard<'_> {
    fn drop(&mut self) {
        lock(&self.0.tasks_running).remove(&self.1);
    }
}

fn answer(state: AiTaskState) -> AiTaskAnswer {
    AiTaskAnswer {
        state,
        result: None,
        failed: Vec::new(),
        failure: None,
        detail: None,
        unreadable: 0,
        input_tokens: 0,
        output_tokens: 0,
        cached_tokens: 0,
    }
}

fn failed(failure: AiFailure, detail: Option<String>) -> AiTaskAnswer {
    let state = if failures::stops_build(failure) {
        AiTaskState::Stopped
    } else {
        AiTaskState::Failed
    };
    AiTaskAnswer {
        failure: Some(failure),
        detail,
        ..answer(state)
    }
}

enum Got {
    Synopsis(AiSynopsisItem),
    Notes(AiDocItems),
    Edits(AiDocItems),
    Answer(String, Vec<AiCite>),
    Codex(Vec<AiCodexIdea>),
}

impl Ai {
    pub fn task_context(&self, model: &AiModelRef, file: &settings::AiFile) -> u32 {
        let c = self.context(model, file);
        if model.provider == AiProviderId::Ollama {
            c.min(OLLAMA_MAX_CTX)
        } else {
            c
        }
    }

    fn task_plan(
        &self,
        book: &Book,
        root: &Path,
        model: &AiModelRef,
        task: &AiTask,
        file: &settings::AiFile,
        think: Option<AiThink>,
    ) -> Result<Plan> {
        let (fresh, all) = memories(&*self.fs, root, book);
        let dismissed = codex_suggest::dismissed(&*self.fs, root);
        plan(
            book,
            task,
            &Facts {
                fresh: &fresh,
                all: &all,
                dismissed: &dismissed,
                context: self.task_context(model, file),
                model: &model.model,
            },
        )
        .map(|mut p| {
            if let Some(t) = think
                && want(p.kind) != Think::Least
            {
                for r in &mut p.requests {
                    r.req.think = t.into();
                }
            }
            p
        })
    }

    pub fn task_estimate(
        &self,
        book: &Book,
        root: &Path,
        model: &AiModelRef,
        task: &AiTask,
    ) -> Result<AiTaskEstimate> {
        self.task_estimate_at(book, root, model, task, None)
    }

    pub fn task_estimate_at(
        &self,
        book: &Book,
        root: &Path,
        model: &AiModelRef,
        task: &AiTask,
        think: Option<AiThink>,
    ) -> Result<AiTaskEstimate> {
        let file = self.settings()?;
        let p = self.task_plan(book, root, model, task, &file, think)?;
        let level = p.requests.first().map_or(want(p.kind), |r| r.req.think);
        let missing = Ai::missing(
            &book.project_id,
            model.provider,
            &file,
            book.has_lore(),
            &p.sends,
        );
        let facts = EstimateFacts {
            context: self.task_context(model, &file),
            price: self.price(model),
            reasoning: self.expected_reasoning(model, level),
            cloud: settings::is_cloud(model.provider, &file),
            missing,
        };
        Ok(estimate_of(p, model, &facts))
    }

    pub fn task_cancel(&self, job: u32) {
        self.tasks.cancel(job);
    }

    pub fn run_task(
        &self,
        book: &Book,
        root: &Path,
        model: &AiModelRef,
        task: &AiTask,
        job: u32,
        progress: &mut dyn FnMut(AiTaskProgress),
    ) -> Result<AiTaskAnswer> {
        self.run_task_at(book, root, model, task, None, job, progress)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_task_at(
        &self,
        book: &Book,
        root: &Path,
        model: &AiModelRef,
        task: &AiTask,
        think: Option<AiThink>,
        job: u32,
        progress: &mut dyn FnMut(AiTaskProgress),
    ) -> Result<AiTaskAnswer> {
        if !lock(&self.tasks_running).insert(root.to_path_buf()) {
            return Err(Error::Busy(root.join(".kalem/ai")));
        }
        let _busy = TaskGuard(self, root.to_path_buf());
        let cancel = self.tasks.start(job);
        let _job = JobGuard(&self.tasks, job);
        if cancel.load(Ordering::SeqCst) {
            log("task cancelled before it started");
            return Ok(answer(AiTaskState::Cancelled));
        }
        let file = self.settings()?;
        let p = self.task_plan(book, root, model, task, &file, think)?;
        let kind = p.kind;
        log(&format!(
            "task {kind:?}: {} requests to {}",
            p.requests.len(),
            pid(model.provider)
        ));
        let missing = Ai::missing(
            &book.project_id,
            model.provider,
            &file,
            book.has_lore(),
            &p.sends,
        );
        if !missing.is_empty() {
            log("task stopped: consent required");
            return Ok(failed(AiFailure::ConsentRequired, None));
        }
        if let Err(f) = self.secret(model.provider, true) {
            log(&format!("task stopped: {:?}", f.failure));
            return Ok(failed(f.failure, f.detail));
        }
        if p.edit_too_long {
            return Ok(failed(
                AiFailure::ContextTooLong,
                Some("edit_too_long".into()),
            ));
        }
        if !fits(&p, self.task_context(model, &file)) {
            return Ok(failed(AiFailure::ContextTooLong, None));
        }
        if p.requests.is_empty() {
            return Ok(answer(AiTaskState::Empty));
        }
        let engine = self.engine_with(model, &file);
        let total = p.requests.len() as u32;
        let batch = total > 1;
        let mut out = answer(AiTaskState::Done);
        let mut got: Vec<Got> = Vec::new();
        let mut done = 0u32;
        for planned in &p.requests {
            if cancel.load(Ordering::SeqCst) {
                out.state = AiTaskState::Cancelled;
                break;
            }
            if batch {
                progress(AiTaskProgress {
                    job,
                    done,
                    total,
                    id: Some(planned.target.clone()),
                });
            }
            match engine.complete(&planned.req, &cancel) {
                Ok(reply) => {
                    out.input_tokens += reply.tokens.input;
                    out.output_tokens += reply.tokens.output;
                    out.cached_tokens += reply.tokens.cached;
                    match self.parse(book, &p, planned, &reply.text) {
                        Some((g, unreadable)) => {
                            out.unreadable += unreadable;
                            got.push(g);
                        }
                        None if batch => out.failed.push(AiMemoryFailed {
                            id: planned.target.clone(),
                            failure: AiFailure::BadResponse,
                        }),
                        None => return Ok(failed(AiFailure::BadResponse, None)),
                    }
                }
                Err(Fail {
                    failure: AiFailure::Cancelled,
                    ..
                }) => {
                    out.state = AiTaskState::Cancelled;
                    break;
                }
                Err(f) if !batch => {
                    log(&format!("task {kind:?} failed: {:?}", f.failure));
                    let mut a = failed(f.failure, f.detail);
                    (a.input_tokens, a.output_tokens) = (out.input_tokens, out.output_tokens);
                    return Ok(a);
                }
                Err(f) if failures::stops_build(f.failure) => {
                    out.state = AiTaskState::Stopped;
                    out.failure = Some(f.failure);
                    out.detail = f.detail;
                    break;
                }
                Err(f) => out.failed.push(AiMemoryFailed {
                    id: planned.target.clone(),
                    failure: f.failure,
                }),
            }
            done += 1;
        }
        if batch {
            progress(AiTaskProgress {
                job,
                done,
                total,
                id: None,
            });
        }
        if out.state == AiTaskState::Done && !out.failed.is_empty() {
            if got.is_empty() {
                out.state = AiTaskState::Failed;
                out.failure = Some(out.failed[0].failure);
            } else {
                out.state = AiTaskState::Partial;
            }
        }
        out.result = result_of(kind, got);
        if out.state == AiTaskState::Done && is_empty(&out.result) {
            out.state = AiTaskState::Empty;
        }
        log(&format!(
            "task {kind:?}: {:?}, {} failed, {} unreadable",
            out.state,
            out.failed.len(),
            out.unreadable
        ));
        Ok(out)
    }

    fn parse(&self, book: &Book, p: &Plan, planned: &Planned, text: &str) -> Option<(Got, u32)> {
        let body = || book.scene(&planned.target).map_or("", |s| s.body.as_str());
        let notes = |parsed: Parsed| {
            let items: Vec<AiPlaceItem> = parsed
                .items
                .into_iter()
                .filter(|i| !already_there(body(), i))
                .collect();
            AiDocItems {
                doc: planned.target.clone(),
                base_hash: planned.base_hash.clone().unwrap_or_default(),
                items,
            }
        };
        match p.kind {
            AiTaskKind::Synopsis => {
                let t = reply::synopsis(text)?;
                let current = book
                    .scene(&planned.target)
                    .map(|s| s.synopsis.clone())
                    .or_else(|| book.folder(&planned.target).map(|f| f.synopsis.clone()))
                    .flatten();
                Some((
                    Got::Synopsis(AiSynopsisItem {
                        id: planned.target.clone(),
                        text: t,
                        current,
                        base_hash: planned.base_hash.clone(),
                    }),
                    0,
                ))
            }
            AiTaskKind::Continuity => {
                let parsed = continuity_items(text, book)?;
                let n = parsed.unreadable;
                Some((Got::Notes(notes(parsed)), n))
            }
            AiTaskKind::Feedback => {
                let parsed = feedback_items(text, planned.at)?;
                let n = parsed.unreadable;
                Some((Got::Notes(notes(parsed)), n))
            }
            AiTaskKind::Edit => {
                let parsed = edit_items(text, body())?;
                let n = parsed.unreadable;
                Some((
                    Got::Edits(AiDocItems {
                        doc: planned.target.clone(),
                        base_hash: planned.base_hash.clone().unwrap_or_default(),
                        items: parsed.items,
                    }),
                    n,
                ))
            }
            AiTaskKind::Ask => {
                let t = reply::plain(text)?;
                let body_of = |id: &str| book.scene(id).map(|s| s.body.clone());
                let (t, cites) = cite::resolve(&t, &p.keys, &body_of);
                Some((Got::Answer(t, cites), 0))
            }
            AiTaskKind::Codex => {
                let (ideas, n) = codex_ideas(text, book, &p.candidates)?;
                Some((Got::Codex(ideas), n))
            }
        }
    }
}

fn result_of(kind: AiTaskKind, got: Vec<Got>) -> Option<AiTaskResult> {
    if got.is_empty() {
        return None;
    }
    Some(match kind {
        AiTaskKind::Synopsis => AiTaskResult::Synopsis {
            items: got
                .into_iter()
                .filter_map(|g| match g {
                    Got::Synopsis(i) => Some(i),
                    _ => None,
                })
                .collect(),
        },
        AiTaskKind::Continuity | AiTaskKind::Feedback => AiTaskResult::Notes {
            docs: got
                .into_iter()
                .filter_map(|g| match g {
                    Got::Notes(d) => Some(d),
                    _ => None,
                })
                .collect(),
        },
        AiTaskKind::Edit => match got.into_iter().next() {
            Some(Got::Edits(d)) => AiTaskResult::Edits {
                doc: d.doc,
                base_hash: d.base_hash,
                items: d.items,
            },
            _ => return None,
        },
        AiTaskKind::Ask => match got.into_iter().next() {
            Some(Got::Answer(text, cites)) => AiTaskResult::Answer { text, cites },
            _ => return None,
        },
        AiTaskKind::Codex => match got.into_iter().next() {
            Some(Got::Codex(ideas)) => AiTaskResult::Codex { ideas },
            _ => return None,
        },
    })
}

fn is_empty(r: &Option<AiTaskResult>) -> bool {
    match r {
        None => true,
        Some(AiTaskResult::Notes { docs }) => docs.iter().all(|d| d.items.is_empty()),
        Some(AiTaskResult::Edits { items, .. }) => items.is_empty(),
        Some(AiTaskResult::Codex { ideas }) => ideas.is_empty(),
        Some(AiTaskResult::Synopsis { items }) => items.is_empty(),
        Some(AiTaskResult::Answer { .. }) => false,
    }
}
