use std::collections::HashSet;

use super::model::{
    AiPlaceItem, AiPlaceOutcome, AiPlaced, AiPlacedItem, AiRange, AiResolved, AiUnmarked,
};
use super::place;
use crate::core::model::{BinderNode, NodeKind, Version};
use crate::core::project::Project;
use crate::core::{Error, Result};

pub const ORIGIN: &str = "ai";

pub fn place(
    p: &Project,
    doc: &str,
    base_hash: &str,
    items: &[AiPlaceItem],
    title: &str,
    range: Option<&AiRange>,
) -> Result<AiPlaced> {
    let d = p.doc_read(doc)?;
    if d.hash != base_hash {
        return Err(Error::Conflict(doc.to_string()));
    }
    let (body, outcomes) = place::place_in(&d.body, items, range);
    let items: Vec<AiPlacedItem> = outcomes
        .iter()
        .enumerate()
        .map(|(i, &outcome)| AiPlacedItem {
            index: i as u32,
            outcome,
        })
        .collect();
    if !outcomes.contains(&AiPlaceOutcome::Placed) {
        return Ok(AiPlaced {
            change: None,
            version: None,
            items,
        });
    }
    let applied = p.apply_body(doc, base_hash, &body, Some((ORIGIN, title)))?;
    Ok(AiPlaced {
        change: applied.change,
        version: applied.version,
        items,
    })
}

pub fn resolve(
    p: &Project,
    doc: &str,
    base_hash: &str,
    body: &str,
    accepted: bool,
    title: &str,
) -> Result<AiResolved> {
    let applied = p.apply_body(doc, base_hash, body, accepted.then_some((ORIGIN, title)))?;
    Ok(AiResolved {
        change: applied.change,
        version: applied.version,
    })
}

pub fn commit(p: &Project, title: &str) -> Result<Option<Version>> {
    p.commit_apply(ORIGIN, title)
}

fn find<'a>(n: &'a BinderNode, id: &str) -> Option<&'a BinderNode> {
    if n.id == id {
        return Some(n);
    }
    n.children.iter().find_map(|c| find(c, id))
}

fn docs_of(n: &BinderNode, out: &mut Vec<String>) {
    match n.kind {
        NodeKind::Doc => out.push(n.id.clone()),
        NodeKind::Folder => n.children.iter().for_each(|c| docs_of(c, out)),
    }
}

pub fn unmark(p: &Project, ids: &[String], title: &str) -> Result<AiUnmarked> {
    let tree = p.binder_tree()?;
    let mut docs = Vec::new();
    for id in ids {
        let n = find(&tree.manuscript, id).ok_or_else(|| Error::NotFound(id.clone()))?;
        docs_of(n, &mut docs);
    }
    let mut seen = HashSet::new();
    docs.retain(|d| seen.insert(d.clone()));
    let mut planned: Vec<(String, String, String)> = Vec::new();
    let mut removed = 0;
    for id in docs {
        let d = p.doc_read(&id)?;
        let (body, n) = place::unmark(&d.body);
        if n > 0 {
            removed += n;
            planned.push((id, d.hash, body));
        }
    }
    if planned.is_empty() {
        return Ok(AiUnmarked {
            changes: Vec::new(),
            removed: 0,
            version: None,
        });
    }
    let refs: Vec<(&str, &str, &str)> = planned
        .iter()
        .map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str()))
        .collect();
    let applied = p.apply_bodies(&refs, Some((ORIGIN, title)))?;
    Ok(AiUnmarked {
        changes: applied.changes,
        removed,
        version: applied.version,
    })
}
