use std::collections::HashSet;

use unicode_normalization::UnicodeNormalization;

use super::{Inner, Project, Shared};
use crate::Result;
use crate::model::{
    CheckpointReason, ConflictDetail, ConflictInfo, ConflictResolved, DiffGranularity, HitRef,
    ReplaceResult, Resolution, SearchDoc, SearchQuery, SearchResults, SearchScope, TextScope,
    VersionKind,
};
use crate::search::{Found, MAX_HITS, Matcher, apply};
use crate::store::NodeData;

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
) -> Result<(Vec<DocHits>, bool, u32)> {
    let docs = scope_docs(g, &q.scope)?;
    let Some(m) = Matcher::new(q)? else {
        return Ok((Vec::new(), false, 0));
    };
    let mut out = Vec::new();
    let mut total = 0;
    let mut more = false;
    let mut skipped_ruby_boundary = 0u32;
    'docs: for id in docs {
        let mut doc = DocHits {
            id: id.clone(),
            fields: Vec::new(),
        };
        for field in fields(q) {
            let Some(text) = field_text(g, &id, field) else {
                continue;
            };
            let rem = limit.saturating_sub(total);
            let (found, field_more, field_skipped) = if let Some(repl) = replacement {
                m.find_replace_limited(&text, field, repl, rem)
            } else {
                let fetch_lim = if limit == usize::MAX {
                    usize::MAX
                } else {
                    rem.saturating_add(1)
                };
                let mut raw = m.find(&text, field, None, fetch_lim);
                let trunc = raw.len() > rem;
                if trunc {
                    raw.truncate(rem);
                }
                (raw, trunc, 0)
            };
            skipped_ruby_boundary = skipped_ruby_boundary.saturating_add(field_skipped);
            if field_more {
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
    Ok((out, more, skipped_ruby_boundary))
}

fn results(
    g: &Inner,
    hits: Vec<DocHits>,
    truncated: bool,
    skipped_ruby_boundary: u32,
) -> SearchResults {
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
        skipped_ruby_boundary,
    }
}

fn plan(
    g: &mut Inner,
    q: &SearchQuery,
    replacement: &str,
    hits: Option<&[HitRef]>,
) -> Result<(Vec<DocHits>, u32, u32)> {
    for id in scope_docs(g, &q.scope)? {
        g.refresh(&id)?;
    }
    let Some(m) = Matcher::new(q)? else {
        return Ok((Vec::new(), 0, 0));
    };
    let docs = scope_docs(g, &q.scope)?;
    let wanted = |doc: &str, field: TextScope, f: &Found| {
        hits.is_none_or(|refs| {
            refs.iter().any(|r| {
                r.doc == doc && r.field == field && r.start == f.hit.start && r.end == f.hit.end
            })
        })
    };
    let mut used = 0usize;
    let mut skipped_ruby_boundary = 0u32;
    let mut plan = Vec::new();
    for id in docs {
        let mut fields_out = Vec::new();
        for field in fields(q) {
            let Some(text) = field_text(g, &id, field) else {
                continue;
            };
            let raw = m.find(&text, field, Some(replacement), usize::MAX);
            let selected: Vec<Found> = raw.into_iter().filter(|f| wanted(&id, field, f)).collect();
            let (valid, ruby_skip) = crate::search::filter_ruby_replace_groups(&text, selected);
            skipped_ruby_boundary = skipped_ruby_boundary.saturating_add(ruby_skip);
            used += valid.len();
            if !valid.is_empty() {
                fields_out.push((field, valid));
            }
        }
        if !fields_out.is_empty() {
            plan.push(DocHits {
                id,
                fields: fields_out,
            });
        }
    }
    let skipped = hits.map_or(0, |refs| {
        refs.len()
            .saturating_sub(used.saturating_add(skipped_ruby_boundary as usize))
    });
    Ok((plan, skipped as u32, skipped_ruby_boundary))
}

impl Shared {
    pub fn search(&self, q: &SearchQuery) -> Result<SearchResults> {
        let g = self.inner();
        let (hits, more, skipped_ruby_boundary) = find(&g, q, None, MAX_HITS)?;
        Ok(results(&g, hits, more, skipped_ruby_boundary))
    }

    pub fn replace_preview(&self, q: &SearchQuery, replacement: &str) -> Result<SearchResults> {
        let g = self.inner();
        let (hits, more, skipped_ruby_boundary) = find(&g, q, Some(replacement), MAX_HITS)?;
        Ok(results(&g, hits, more, skipped_ruby_boundary))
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
        let (first, skipped, skipped_ruby_boundary) =
            plan(&mut self.inner(), q, replacement, hits)?;
        if first.is_empty() {
            let tree = self.inner().store.tree();
            return Ok(ReplaceResult {
                replaced: 0,
                skipped,
                skipped_ruby_boundary,
                checkpoint: None,
                version: None,
                changed: Vec::new(),
                tree,
            });
        }
        let checkpoint = self.checkpoint_if_on(&mut slot, CheckpointReason::BeforeReplace)?;
        let mut changed = Vec::new();
        let (replaced, skipped, skipped_ruby_boundary) = {
            let mut g = self.inner();
            let (plan, skipped, skipped_ruby_boundary) = plan(&mut g, q, replacement, hits)?;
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
            (replaced, skipped, skipped_ruby_boundary)
        };
        let title = format!("{} → {replacement}", q.text);
        let version = self.commit_if_on(&mut slot, VersionKind::Replace, Some(&title))?;
        drop(slot);
        let tree = self.inner().store.tree();
        Ok(ReplaceResult {
            replaced: replaced as u32,
            skipped,
            skipped_ruby_boundary,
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
