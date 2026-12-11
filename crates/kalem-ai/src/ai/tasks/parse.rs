use serde_json::Value;

use super::super::book::Book;
use super::super::memory::Resolver;
use super::super::model::*;
use super::super::place;
use super::super::reply;
use super::{Plan, caps, fits, item_cap, request_tokens, words};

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

pub(super) fn already_there(body: &str, item: &AiPlaceItem) -> bool {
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
