use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::core::ai::memfile as memory;
use crate::core::ai::model::SceneMemory;
use crate::core::ai::retrieve::{Index, Kind, terms};
use crate::core::ai::view::View;
use crate::core::counts;
use crate::core::fs::ProjectFs;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolError(pub String);

fn not_found(what: &str) -> ToolError {
    ToolError(format!("not found: {what}"))
}

pub fn list() -> Vec<(&'static str, &'static str, Value)> {
    let none = json!({"type": "object", "properties": {}, "additionalProperties": false});
    let id = |desc: &str| {
        json!({
            "type": "object",
            "properties": {"id": {"type": "string", "description": desc}},
            "required": ["id"],
            "additionalProperties": false
        })
    };
    vec![
        (
            "list_scenes",
            "The manuscript's scenes in binder order: id, title, path, chapter, status, words, synopsis, plotlines, beat.",
            none.clone(),
        ),
        (
            "read_scene",
            "One scene's frontmatter and text.",
            id("The scene id"),
        ),
        (
            "search",
            "Full-text search (BM25) over scenes, Codex and Lore entries and the story memory.",
            json!({
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "kinds": {
                        "type": "array",
                        "items": {"type": "string", "enum": ["scene", "codex", "lore", "memory"]}
                    },
                    "limit": {"type": "integer", "minimum": 1, "maximum": 50, "default": 10}
                },
                "required": ["query"],
                "additionalProperties": false
            }),
        ),
        (
            "list_codex",
            "The Codex and Lore entries: id, kind, title, aliases, summary.",
            json!({
                "type": "object",
                "properties": {
                    "kind": {"type": "string", "description": "character, place, item, lore, or one of the writer's own kinds as list_codex prints it"}
                },
                "additionalProperties": false
            }),
        ),
        (
            "read_codex",
            "One Codex or Lore entry in full.",
            id("The entry id"),
        ),
        (
            "read_memory",
            "The story memory: one scene's summary and facts, or every scene's summary. `stale`: the scene changed too much since for the summary to stand; `changed`: edited a little since (the summary still stands).",
            json!({
                "type": "object",
                "properties": {"scene_id": {"type": "string"}},
                "additionalProperties": false
            }),
        ),
        (
            "outline",
            "The book's outline: title, logline, synopsis, folders, scenes, plotlines and structure.",
            none.clone(),
        ),
        (
            "stats",
            "Word and character counts, per folder, and the targets.",
            none,
        ),
    ]
}

fn arg<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

fn need<'a>(args: &'a Map<String, Value>, key: &str) -> Result<&'a str, ToolError> {
    arg(args, key).ok_or_else(|| ToolError(format!("`{key}` is required")))
}

pub fn call(
    fs: &dyn ProjectFs,
    view: &View,
    name: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    match name {
        "list_scenes" => Ok(list_scenes(view)),
        "read_scene" => read_scene(view, need(args, "id")?),
        "search" => search(fs, view, args),
        "list_codex" => list_codex(view, arg(args, "kind")),
        "read_codex" => read_codex(view, need(args, "id")?),
        "read_memory" => read_memory(fs, view, arg(args, "scene_id")),
        "outline" => Ok(outline(view)),
        "stats" => Ok(stats(view)),
        other => Err(ToolError(format!("unknown tool: {other}"))),
    }
}

fn folder_title(view: &View, i: Option<usize>) -> Value {
    i.map_or(Value::Null, |i| json!(view.folders[i].title))
}

fn folder_id(view: &View, i: Option<usize>) -> Value {
    i.map_or(Value::Null, |i| json!(view.folders[i].id))
}

fn list_scenes(view: &View) -> Value {
    Value::Array(
        view.scenes
            .iter()
            .map(|s| {
                json!({
                    "id": s.id,
                    "title": s.title,
                    "path": s.path,
                    "chapter": folder_title(view, s.folder),
                    "status": s.status,
                    "words": counts::count(&s.body).words,
                    "synopsis": s.synopsis,
                    "plotlines": s.plotlines(),
                    "beat": s.beat(),
                })
            })
            .collect(),
    )
}

fn read_scene(view: &View, id: &str) -> Result<Value, ToolError> {
    let s = view
        .scenes
        .iter()
        .find(|s| s.id.as_deref() == Some(id))
        .ok_or_else(|| not_found(id))?;
    Ok(json!({"id": s.id, "title": s.title, "path": s.path, "meta": s.meta, "body": s.body}))
}

fn memories(fs: &dyn ProjectFs, view: &View) -> HashMap<String, SceneMemory> {
    view.scenes
        .iter()
        .filter_map(|s| s.id.as_ref())
        .filter_map(|id| memory::read(fs, &view.root, id).map(|m| (id.clone(), m)))
        .collect()
}

pub fn snippet(text: &str, query: &str) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = flat.chars().collect();
    let lower: Vec<char> = flat.to_lowercase().chars().collect();
    let mut at = 0;
    if lower.len() == chars.len() {
        for t in terms(query) {
            let t: Vec<char> = t.chars().collect();
            if let Some(i) = lower
                .windows(t.len().max(1))
                .position(|w| w == t.as_slice())
            {
                at = i;
                break;
            }
        }
    }
    let start = at.saturating_sub(60).min(chars.len().saturating_sub(200));
    chars[start..chars.len().min(start + 200)].iter().collect()
}

fn search(fs: &dyn ProjectFs, view: &View, args: &Map<String, Value>) -> Result<Value, ToolError> {
    let query = need(args, "query")?;
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .clamp(1, 50) as usize;
    let kinds = match args.get("kinds").and_then(Value::as_array) {
        Some(list) => Some(
            list.iter()
                .map(|k| {
                    k.as_str()
                        .and_then(Kind::parse)
                        .ok_or_else(|| ToolError(format!("unknown kind: {k}")))
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        None => None,
    };
    let book = view.book();
    let mems = memories(fs, view);
    let mut refs: Vec<&SceneMemory> = mems.values().collect();
    refs.sort_by(|a, b| a.id.cmp(&b.id));
    let index = Index::build(&book, &refs);
    let text_of = |kind: Kind, id: &str| -> String {
        match kind {
            Kind::Scene => book
                .scenes
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.body.clone()),
            Kind::Codex | Kind::Lore => book.entries.iter().find(|e| e.id == id).map(|e| match &e
                .summary
            {
                Some(s) => format!("{s} {}", e.body),
                None => e.body.clone(),
            }),
            Kind::Memory => mems.get(id).map(|m| m.summary.clone()),
        }
        .unwrap_or_default()
    };
    Ok(Value::Array(
        index
            .search(query, kinds.as_deref(), limit)
            .into_iter()
            .map(|h| {
                json!({
                    "kind": h.kind.name(),
                    "id": h.id,
                    "title": h.title,
                    "score": (h.score * 10_000.0).round() / 10_000.0,
                    "snippet": snippet(&text_of(h.kind, &h.id), query),
                })
            })
            .collect(),
    ))
}

fn aliases(e: &crate::core::model::CodexEntry) -> Vec<String> {
    e.aliases.iter().map(|a| a.text.clone()).collect()
}

fn list_codex(view: &View, kind: Option<&str>) -> Result<Value, ToolError> {
    if let Some(k) = kind
        && crate::core::codex::kind_from_name(k).is_none()
        && !view
            .entries
            .iter()
            .any(|v| crate::core::codex::entry_kind_label(&v.entry) == k)
        && !crate::core::codex::kinds::is_custom_id(k)
    {
        return Err(ToolError(format!("unknown kind: {k}")));
    }
    Ok(Value::Array(
        view.entries
            .iter()
            .map(|v| &v.entry)
            .filter(|e| kind.is_none_or(|k| crate::core::codex::entry_kind_label(e) == k))
            .map(|e| {
                json!({
                    "id": e.id,
                    "kind": crate::core::codex::entry_kind_label(e),
                    "title": e.title,
                    "aliases": aliases(e),
                    "summary": e.summary,
                })
            })
            .collect(),
    ))
}

fn read_codex(view: &View, id: &str) -> Result<Value, ToolError> {
    let v = view
        .entries
        .iter()
        .find(|v| v.entry.id == id)
        .ok_or_else(|| not_found(id))?;
    let e = &v.entry;
    Ok(json!({
        "id": e.id,
        "kind": crate::core::codex::entry_kind_label(e),
        "title": e.title,
        "aliases": aliases(e),
        "summary": e.summary,
        "fields": e.meta,
        "link": e.link,
        "family": e.family,
        "body": v.body,
    }))
}

fn read_memory(fs: &dyn ProjectFs, view: &View, scene: Option<&str>) -> Result<Value, ToolError> {
    use crate::core::ai::memfile::Fit;
    let fit =
        |s: &crate::core::ai::view::VScene, m: &SceneMemory| memory::fit(m, &s.title, &s.body);
    match scene {
        Some(id) => {
            let s = view
                .scenes
                .iter()
                .find(|s| s.id.as_deref() == Some(id))
                .ok_or_else(|| not_found(id))?;
            let m = memory::read(fs, &view.root, id).ok_or_else(|| not_found(id))?;
            let f = fit(s, &m);
            let mut v = serde_json::to_value(&m).expect("plain data");
            if let Some(o) = v.as_object_mut() {
                o.remove("shape");
            }
            v["stale"] = json!(f == Fit::Off);
            v["changed"] = json!(f == Fit::Close);
            Ok(v)
        }
        None => Ok(Value::Array(
            view.scenes
                .iter()
                .filter_map(|s| {
                    let m = memory::read(fs, &view.root, s.id.as_deref()?)?;
                    let f = fit(s, &m);
                    Some(json!({
                        "id": m.id,
                        "title": s.title,
                        "summary": m.summary,
                        "stale": f == Fit::Off,
                        "changed": f == Fit::Close,
                    }))
                })
                .collect(),
        )),
    }
}

fn outline(view: &View) -> Value {
    json!({
        "title": view.title,
        "logline": view.logline,
        "synopsis": view.synopsis,
        "folders": view.folders.iter().map(|f| json!({
            "id": f.id, "title": f.title, "depth": f.depth, "synopsis": f.synopsis,
        })).collect::<Vec<_>>(),
        "scenes": view.scenes.iter().map(|s| json!({
            "id": s.id,
            "title": s.title,
            "folder": folder_id(view, s.folder),
            "synopsis": s.synopsis,
            "status": s.status,
            "beat": s.beat(),
            "plotlines": s.plotlines(),
        })).collect::<Vec<_>>(),
        "plotlines": view.plotlines,
        "structure": view.plot.structure,
    })
}

fn stats(view: &View) -> Value {
    let counted: Vec<_> = view.scenes.iter().map(|s| counts::count(&s.body)).collect();
    let mut per_folder = vec![0u64; view.folders.len()];
    for (s, c) in view.scenes.iter().zip(&counted) {
        let mut f = s.folder;
        while let Some(i) = f {
            per_folder[i] += c.words as u64;
            f = view.folders[i].parent;
        }
    }
    json!({
        "words": counted.iter().map(|c| c.words as u64).sum::<u64>(),
        "chars": counted.iter().map(|c| c.chars as u64).sum::<u64>(),
        "scenes": view.scenes.len(),
        "folders": view.folders.iter().zip(&per_folder).map(|(f, w)| json!({
            "id": f.id, "title": f.title, "words": w,
        })).collect::<Vec<_>>(),
        "targets": view.targets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fs::StdFs;

    #[test]
    fn list_codex_filters_by_a_custom_kinds_id() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let put = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        put(
            "kalem.yaml",
            "format: 1\nid: p0000001\ntitle: T\ncodex_kinds:\n  - { id: creatures, name: Creatures, color: fuji }\n",
        );
        put(
            "manuscript/_folder.yaml",
            "id: m0000001\ntitle: Manuscript\n",
        );
        put(
            "codex/custom/creatures/Gryphon.md",
            "---\nid: gryph001\ntitle: Gryphon\nkind: custom\n---\nWings.\n",
        );
        put(
            "codex/places/Bay.md",
            "---\nid: bay00001\ntitle: Bay\nkind: place\n---\n",
        );
        let view = View::load(&StdFs, root).unwrap();
        let out = list_codex(&view, Some("creatures")).unwrap();
        let list = out.as_array().unwrap();
        assert_eq!(list.len(), 1, "{out}");
        assert_eq!(list[0]["kind"], "creatures");
        assert_eq!(
            list_codex(&view, Some("place"))
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(list_codex(&view, Some("Not A Kind")).is_err());
    }
}
