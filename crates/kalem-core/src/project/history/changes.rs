use std::collections::{HashMap, HashSet};

use super::{NO_VERSION, Shared, git_err, parse_version};
use crate::git::BlobDoc;
use crate::model::{StatsSeries, VersionDoc};
use crate::stats::{self, STATS_DIR};
use crate::store::{DocStore, NodeData};
use crate::{Error, Result};

pub(in crate::project) fn binder_docs(store: &DocStore) -> Vec<String> {
    fn walk(store: &DocStore, id: &str, out: &mut Vec<String>) {
        let Some(n) = store.nodes.get(id) else { return };
        match n.data {
            NodeData::Doc(_) => out.push(n.id.clone()),
            NodeData::Folder { .. } => n.children.iter().for_each(|c| walk(store, c, out)),
        }
    }
    let mut out = Vec::new();
    walk(store, &store.manuscript, &mut out);
    for t in &store.trash {
        walk(store, t, &mut out);
    }
    out
}

pub(in crate::project) fn all_docs(store: &DocStore) -> Vec<String> {
    let mut ids = binder_docs(store);
    let listed: HashSet<String> = ids.iter().cloned().collect();
    let mut others: Vec<String> = store
        .nodes
        .values()
        .filter(|n| n.doc().is_ok() && !listed.contains(&n.id))
        .map(|n| n.id.clone())
        .collect();
    others.sort();
    ids.extend(others);
    ids
}

fn doc_title(path: &str, blob: &BlobDoc) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    blob.title
        .clone()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| name.strip_suffix(".md").unwrap_or(name).to_string())
}

impl Shared {
    pub fn history_changes_between(
        &self,
        version: &str,
        to: Option<&str>,
    ) -> Result<Vec<VersionDoc>> {
        let from_oid = parse_version(version)?;
        let to_oid = to.map(parse_version).transpose()?;
        let mut slot = self.store();
        let store = slot.on()?;
        if !store.exists(from_oid) {
            return Err(Error::NotFound(NO_VERSION.into()));
        }
        if let Some(target) = to_oid
            && !store.exists(target)
        {
            return Err(Error::NotFound(NO_VERSION.into()));
        }
        let from_tree = store.tree_of(from_oid).map_err(git_err)?;
        let mut then = HashMap::new();
        for d in store.docs_at(from_tree).map_err(git_err)? {
            let b = store.blob_doc(d.blob).map_err(git_err)?;
            then.insert(d.id.clone(), (d.path, b));
        }

        if let Some(target) = to_oid {
            let to_tree = store.tree_of(target).map_err(git_err)?;
            let mut later = Vec::new();
            for d in store.docs_at(to_tree).map_err(git_err)? {
                let b = store.blob_doc(d.blob).map_err(git_err)?;
                later.push((d.id, d.path, b));
            }
            later.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));

            let mut out = Vec::new();
            let mut seen = HashSet::new();
            for (id, path, b) in later {
                seen.insert(id.clone());
                let old = then.get(&id);
                if old.is_some_and(|(_, prev)| prev.body_hash == b.body_hash) {
                    continue;
                }
                out.push(VersionDoc {
                    id,
                    title: doc_title(&path, &b),
                    path,
                    then: old.map(|(_, prev)| prev.counts),
                    now: Some(b.counts),
                });
            }
            let mut gone: Vec<(&String, &(String, BlobDoc))> =
                then.iter().filter(|(id, _)| !seen.contains(*id)).collect();
            gone.sort_by(|a, b| a.1.0.cmp(&b.1.0).then_with(|| a.0.cmp(b.0)));
            for (id, (path, b)) in gone {
                out.push(VersionDoc {
                    id: id.clone(),
                    title: doc_title(path, b),
                    path: path.clone(),
                    then: Some(b.counts),
                    now: None,
                });
            }
            return Ok(out);
        }

        let g = self.inner();
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for id in all_docs(&g.store) {
            let node = &g.store.nodes[&id];
            let NodeData::Doc(doc) = &node.data else {
                continue;
            };
            seen.insert(id.clone());
            let old = then.get(&id);
            if old.is_some_and(|(_, b)| b.body_hash == doc.hash) {
                continue;
            }
            out.push(VersionDoc {
                id: id.clone(),
                title: node.title(),
                path: node.path.clone(),
                then: old.map(|(_, b)| b.counts),
                now: Some(doc.counts),
            });
        }
        let mut gone: Vec<(&String, &(String, BlobDoc))> =
            then.iter().filter(|(id, _)| !seen.contains(*id)).collect();
        gone.sort_by(|a, b| a.1.0.cmp(&b.1.0));
        for (id, (path, b)) in gone {
            out.push(VersionDoc {
                id: id.clone(),
                title: doc_title(path, b),
                path: path.clone(),
                then: Some(b.counts),
                now: None,
            });
        }
        Ok(out)
    }

    pub fn stats_series(&self, days: u32) -> Result<StatsSeries> {
        if !(1..=366).contains(&days) {
            return Err(Error::Invalid(format!("days must be 1–366, not {days}")));
        }
        let g = self.inner();
        let mut csvs = Vec::new();
        let mut devices = HashSet::new();
        if g.disk.stat(STATS_DIR)?.is_some() {
            for e in g.disk.list(STATS_DIR)? {
                if let Some(device) = stats::csv_device(&e.name).filter(|_| !e.is_dir) {
                    devices.insert(device.to_string());
                    let raw = g.disk.read(&format!("{STATS_DIR}/{}", e.name))?;
                    csvs.push(String::from_utf8_lossy(&raw).into_owned());
                }
            }
        }
        let now = (g.clock)();
        let mut series = stats::series(&csvs, &g.session.pending_rows(), now, days);
        series.devices = devices.len() as u32;
        Ok(series)
    }
}
