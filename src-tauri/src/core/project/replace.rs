use std::collections::HashSet;

use unicode_normalization::UnicodeNormalization;

use super::{Inner, Project, Shared};
use crate::core::Result;
use crate::core::model::{
    CheckpointReason, ConflictDetail, ConflictInfo, ConflictResolved, DiffGranularity, HitRef,
    ReplaceResult, Resolution, SearchDoc, SearchQuery, SearchResults, SearchScope, TextScope,
    VersionKind,
};
use crate::core::search::{Found, MAX_HITS, Matcher, apply};
use crate::core::store::NodeData;

struct DocHits {
    id: String,
    fields: Vec<(TextScope, Vec<Found>)>,
}

fn manuscript_docs(g: &Inner) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(g: &Inner, id: &str, out: &mut Vec<String>) {
        let Some(n) = g.store.nodes.get(id) else {
            return;
        };
        match n.data {
            NodeData::Doc(_) => out.push(n.id.clone()),
            NodeData::Folder { .. } => n.children.iter().for_each(|c| walk(g, c, out)),
        }
    }
    walk(g, &g.store.manuscript, &mut out);
    out
}

fn scope_docs(g: &Inner, scope: &SearchScope) -> Result<Vec<String>> {
    let all = manuscript_docs(g);
    let keep: HashSet<String> = match scope {
        SearchScope::Manuscript => return Ok(all),
        SearchScope::Folders { ids } => {
            for id in ids {
                g.store.get(id)?;
            }
            all.iter()
                .filter(|d| ids.iter().any(|f| g.store.is_within(d, f)))
                .cloned()
                .collect()
        }
        SearchScope::Collection { id } => g.collection_docs(id)?.into_iter().collect(),
        SearchScope::Docs { ids } => {
            for id in ids {
                g.store.get(id)?;
            }
            ids.iter().cloned().collect()
        }
    };
    Ok(all.into_iter().filter(|d| keep.contains(d)).collect())
}

fn fields(q: &SearchQuery) -> Vec<TextScope> {
    if q.fields.is_empty() {
        return vec![TextScope::Body];
    }
    [TextScope::Title, TextScope::Synopsis, TextScope::Body]
        .into_iter()
        .filter(|f| q.fields.contains(f))
        .collect()
}

fn field_text(g: &Inner, id: &str, field: TextScope) -> Option<String> {
    let node = g.store.nodes.get(id)?;
    let NodeData::Doc(doc) = &node.data else {
        return None;
    };
    match field {
        TextScope::Title => Some(node.title()),
        TextScope::Synopsis => doc.front.synopsis.clone(),
        TextScope::Body => Some(doc.body.clone()),
    }
}

fn find(
    g: &Inner,
    q: &SearchQuery,
    replacement: Option<&str>,
    limit: usize,
) -> Result<(Vec<DocHits>, bool)> {
    let docs = scope_docs(g, &q.scope)?;
    let Some(m) = Matcher::new(q)? else {
        return Ok((Vec::new(), false));
    };
    let mut out = Vec::new();
    let mut total = 0;
    let mut more = false;
    'docs: for id in docs {
        let mut doc = DocHits {
            id: id.clone(),
            fields: Vec::new(),
        };
        for field in fields(q) {
            let Some(text) = field_text(g, &id, field) else {
                continue;
            };
            let mut found = m.find(&text, field, replacement, (limit - total).saturating_add(1));
            if total + found.len() > limit {
                found.truncate(limit - total);
                more = true;
            }
            total += found.len();
            if !found.is_empty() {
                doc.fields.push((field, found));
            }
            if more {
                if !doc.fields.is_empty() {
                    out.push(doc);
                }
                break 'docs;
            }
        }
        if !doc.fields.is_empty() {
            out.push(doc);
        }
    }
    Ok((out, more))
}

fn results(g: &Inner, hits: Vec<DocHits>, truncated: bool) -> SearchResults {
    let mut total = 0;
    let docs = hits
        .into_iter()
        .map(|d| {
            let node = &g.store.nodes[&d.id];
            let hits: Vec<_> = d
                .fields
                .into_iter()
                .flat_map(|(_, f)| f)
                .map(|f| f.hit)
                .collect();
            total += hits.len() as u32;
            SearchDoc {
                id: d.id.clone(),
                title: node.title(),
                path: node.path.nfc().collect(),
                hits,
            }
        })
        .collect();
    SearchResults {
        docs,
        total,
        truncated,
    }
}

fn plan(
    g: &mut Inner,
    q: &SearchQuery,
    replacement: &str,
    hits: Option<&[HitRef]>,
) -> Result<(Vec<DocHits>, u32)> {
    for id in scope_docs(g, &q.scope)? {
        g.refresh(&id)?;
    }
    let (found, _) = find(g, q, Some(replacement), usize::MAX)?;
    let wanted = |doc: &str, field: TextScope, f: &Found| {
        hits.is_none_or(|refs| {
            refs.iter().any(|r| {
                r.doc == doc && r.field == field && r.start == f.hit.start && r.end == f.hit.end
            })
        })
    };
    let mut used = 0;
    let mut plan = Vec::new();
    for d in found {
        let mut fields = Vec::new();
        for (field, list) in d.fields {
            let list: Vec<Found> = list
                .into_iter()
                .filter(|f| wanted(&d.id, field, f))
                .collect();
            used += list.len();
            if !list.is_empty() {
                fields.push((field, list));
            }
        }
        if !fields.is_empty() {
            plan.push(DocHits { id: d.id, fields });
        }
    }
    let skipped = hits.map_or(0, |refs| refs.len().saturating_sub(used));
    Ok((plan, skipped as u32))
}

impl Shared {
    pub fn search(&self, q: &SearchQuery) -> Result<SearchResults> {
        let g = self.inner();
        let (hits, more) = find(&g, q, None, MAX_HITS)?;
        Ok(results(&g, hits, more))
    }

    pub fn replace_preview(&self, q: &SearchQuery, replacement: &str) -> Result<SearchResults> {
        let g = self.inner();
        let (hits, more) = find(&g, q, Some(replacement), MAX_HITS)?;
        Ok(results(&g, hits, more))
    }

    pub fn replace_apply(
        &self,
        q: &SearchQuery,
        replacement: &str,
        hits: Option<&[HitRef]>,
    ) -> Result<ReplaceResult> {
        let out = self.replace_apply_now(q, replacement, hits);
        self.emit_codex();
        out
    }

    fn replace_apply_now(
        &self,
        q: &SearchQuery,
        replacement: &str,
        hits: Option<&[HitRef]>,
    ) -> Result<ReplaceResult> {
        let mut slot = self.store();
        let (first, skipped) = plan(&mut self.inner(), q, replacement, hits)?;
        if first.is_empty() {
            let tree = self.inner().store.tree();
            return Ok(ReplaceResult {
                replaced: 0,
                skipped,
                checkpoint: None,
                version: None,
                changed: Vec::new(),
                tree,
            });
        }
        let checkpoint = self.checkpoint_if_on(&mut slot, CheckpointReason::BeforeReplace)?;
        let mut changed = Vec::new();
        let (replaced, skipped) = {
            let mut g = self.inner();
            let (plan, skipped) = plan(&mut g, q, replacement, hits)?;
            let replaced: usize = plan
                .iter()
                .flat_map(|d| &d.fields)
                .map(|(_, f)| f.len())
                .sum();
            for d in &plan {
                for (field, list) in &d.fields {
                    let text = field_text(&g, &d.id, *field).unwrap_or_default();
                    let edits: Vec<_> = list
                        .iter()
                        .map(|f| {
                            (
                                f.bytes.clone(),
                                f.hit.replacement.clone().unwrap_or_default(),
                            )
                        })
                        .collect();
                    let new = apply(&text, &edits);
                    match field {
                        TextScope::Body => changed.extend(g.write_body(&d.id, new.as_bytes())?),
                        TextScope::Title | TextScope::Synopsis => {
                            let path = g.store.get(&d.id)?.path.clone();
                            g.edit_front(&d.id, &path, |f| match field {
                                TextScope::Title => f.title = Some(new),
                                _ => f.synopsis = Some(new),
                            })?;
                            g.refresh(&d.id)?;
                        }
                    }
                }
            }
            (replaced, skipped)
        };
        let title = format!("{} → {replacement}", q.text);
        let version = self.commit_if_on(&mut slot, VersionKind::Replace, Some(&title))?;
        drop(slot);
        let tree = self.inner().store.tree();
        Ok(ReplaceResult {
            replaced: replaced as u32,
            skipped,
            checkpoint,
            version,
            changed,
            tree,
        })
    }
}

impl Project {
    pub fn search(&self, query: &SearchQuery) -> Result<SearchResults> {
        self.shared.search(query)
    }

    pub fn replace_preview(&self, query: &SearchQuery, replacement: &str) -> Result<SearchResults> {
        self.shared.replace_preview(query, replacement)
    }

    pub fn replace_apply(
        &mut self,
        query: &SearchQuery,
        replacement: &str,
        hits: Option<&[HitRef]>,
    ) -> Result<ReplaceResult> {
        self.shared.replace_apply(query, replacement, hits)
    }

    pub fn conflicts_list(&self) -> Result<Vec<ConflictInfo>> {
        self.shared.conflicts_list()
    }

    pub fn conflict_read(&self, id: &str, granularity: DiffGranularity) -> Result<ConflictDetail> {
        self.shared.conflict_read(id, granularity)
    }

    pub fn conflict_resolve(
        &mut self,
        id: &str,
        resolution: &Resolution,
    ) -> Result<ConflictResolved> {
        self.shared.conflict_resolve(id, resolution)
    }
}
