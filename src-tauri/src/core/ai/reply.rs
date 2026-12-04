use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::core::model::CodexKind;

pub const SYNOPSIS_MAX: usize = 600;
pub const SYNOPSIS_KEEP: usize = 400;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Items {
    pub items: Vec<Map<String, Value>>,
    pub unreadable: u32,
}

pub fn objects(text: &str) -> Option<Vec<Value>> {
    let start = text.find('[');
    if let (Some(s), Some(e)) = (start, text.rfind(']'))
        && e > s
        && let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&text[s..=e])
    {
        return Some(a);
    }
    let from = start.map_or_else(|| text.find('{'), |s| Some(s + 1))?;
    let found = salvage(&text[from..]);
    (!found.is_empty()).then_some(found)
}

fn salvage(s: &str) -> Vec<Value> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'{' {
            i += 1;
            continue;
        }
        let (mut depth, mut in_str, mut esc) = (0usize, false, false);
        let mut end = None;
        for (j, &c) in b.iter().enumerate().skip(i) {
            if in_str {
                match (esc, c) {
                    (true, _) => esc = false,
                    (false, b'\\') => esc = true,
                    (false, b'"') => in_str = false,
                    _ => {}
                }
                continue;
            }
            match c {
                b'"' => in_str = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(e) = end else { break };
        if let Ok(v) = serde_json::from_str::<Value>(&s[i..=e]) {
            out.push(v);
        }
        i = e + 1;
    }
    out
}

pub fn text<'a>(o: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    o.get(key).and_then(Value::as_str).map(str::trim)
}

pub fn items(text: &str, cap: usize, ok: impl Fn(&Map<String, Value>) -> bool) -> Option<Items> {
    let all = objects(text)?;
    let mut out = Items::default();
    for v in &all {
        match v {
            Value::Object(o) if ok(o) => {
                if out.items.len() < cap {
                    out.items.push(o.clone());
                }
            }
            _ => out.unreadable += 1,
        }
    }
    if out.items.is_empty() && !all.is_empty() {
        return None;
    }
    Some(out)
}

fn is_str(o: &Map<String, Value>, key: &str) -> bool {
    o.get(key).is_some_and(Value::is_string)
}

fn non_blank(o: &Map<String, Value>, key: &str) -> bool {
    text(o, key).is_some_and(|s| !s.is_empty())
}

pub fn continuity_ok(o: &Map<String, Value>) -> bool {
    non_blank(o, "quote")
        && non_blank(o, "problem")
        && match o.get("entries") {
            None | Some(Value::Null) => true,
            Some(Value::Array(a)) => a.iter().all(Value::is_string),
            _ => false,
        }
}

pub fn feedback_ok(o: &Map<String, Value>) -> bool {
    match o.get("quote") {
        None | Some(Value::Null) | Some(Value::String(_)) => non_blank(o, "note"),
        _ => false,
    }
}

pub fn edit_ok(o: &Map<String, Value>) -> bool {
    non_blank(o, "old") && is_str(o, "new") && is_str(o, "why")
}

pub fn kind_of(s: &str) -> Option<CodexKind> {
    match s.trim().to_lowercase().as_str() {
        "character" => Some(CodexKind::Character),
        "place" => Some(CodexKind::Place),
        "item" => Some(CodexKind::Item),
        "lore" => Some(CodexKind::Lore),
        _ => None,
    }
}

pub fn codex_ok(o: &Map<String, Value>) -> bool {
    non_blank(o, "name")
        && text(o, "kind").and_then(kind_of).is_some()
        && matches!(
            o.get("of"),
            None | Some(Value::Null) | Some(Value::String(_))
        )
}

pub fn plain(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty()).then(|| t.to_string())
}

pub fn synopsis(text: &str) -> Option<String> {
    let one = strip_fence(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if one.is_empty() {
        return None;
    }
    if one.chars().count() <= SYNOPSIS_MAX {
        return Some(one);
    }
    let end = one
        .char_indices()
        .nth(SYNOPSIS_MAX)
        .map_or(one.len(), |(i, _)| i);
    let head = &one[..end];
    let cut = if one[end..].starts_with(' ') {
        head
    } else {
        match head.rfind(' ') {
            Some(i) if head[..i].chars().count() >= SYNOPSIS_KEEP => &head[..i],
            _ => head,
        }
    };
    Some(cut.trim_end().to_string())
}

fn strip_fence(text: &str) -> &str {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("```")
        && let Some(inner) = rest.strip_suffix("```")
    {
        return inner.split_once('\n').map_or(inner, |(_, body)| body);
    }
    t
}

pub fn name_key(s: &str) -> String {
    s.trim().nfc().collect::<String>().to_lowercase()
}
