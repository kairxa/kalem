use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::super::disk_io::{Disk, parse_config};
use super::super::format::PROJECT_FILE;
use super::super::syncroot::{self, EnvFn};
use super::{MAINTAIN_EVERY, NO_VERSION, Project, Shared, git_err, parse_version};
use crate::git::{BlobDoc, Store};
use crate::model::{
    CheckpointReason, Diff, DiffGranularity, DocChange, HistoryStatus, RestoreResult, StatsSeries,
    Version, VersionDoc,
};
use crate::stats::{self, STATS_DIR};
use crate::store::{DocStore, NodeData};
use crate::{Error, Result};

#[derive(Clone)]
pub struct HistoryConfig {
    pub repos_root: PathBuf,
    pub idle: Duration,
    pub interval: Duration,
    pub env: Arc<EnvFn>,
    pub onedrive_roots: Vec<PathBuf>,
    pub windows: bool,
    pub worker: bool,
}

impl HistoryConfig {
    pub const IDLE: Duration = Duration::from_secs(5 * 60);
    pub const INTERVAL: Duration = Duration::from_secs(10 * 60);

    pub fn new(repos_root: PathBuf) -> Self {
        HistoryConfig {
            repos_root,
            idle: Self::IDLE,
            interval: Self::INTERVAL,
            env: Arc::new(|k| std::env::var(k).ok()),
            onedrive_roots: syncroot::registry_roots(),
            windows: cfg!(windows),
            worker: true,
        }
    }
}

pub(super) fn spawn_history_worker(me: Arc<Shared>, idle: Duration) {
    let period = Duration::from_secs(1)
        .min(idle / 2)
        .max(Duration::from_millis(100));
    std::thread::spawn(move || {
        let mut next_pack = Instant::now() + Duration::from_secs(30);
        while me.alive.load(Ordering::SeqCst) {
            std::thread::sleep(period);
            if let Err(e) = me.tick() {
                crate::log(&format!("checkpoint failed: {e}"));
            }
            if Instant::now() >= next_pack {
                next_pack = Instant::now() + MAINTAIN_EVERY;
                me.maintain();
            }
        }
    });
}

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

impl Project {
    pub fn set_history(&mut self, cfg: HistoryConfig) {
        Shared::configure(&self.shared, cfg);
    }

    pub fn history_tick(&self) -> Result<Option<Version>> {
        self.shared.tick()
    }

    pub fn history_status(&self) -> Result<HistoryStatus> {
        self.shared.history_status()
    }

    pub fn history_list(&self, id: Option<&str>) -> Result<Vec<Version>> {
        self.shared.history_list(id)
    }

    pub fn history_changes(&self, version: &str) -> Result<Vec<VersionDoc>> {
        self.shared.history_changes(version)
    }

    pub fn history_changes_between(
        &self,
        version: &str,
        to: Option<&str>,
    ) -> Result<Vec<VersionDoc>> {
        self.shared.history_changes_between(version, to)
    }

    pub fn history_checkpoint(&self, reason: CheckpointReason) -> Result<Option<Version>> {
        self.shared.history_checkpoint(reason)
    }

    pub fn history_snapshot(&self, title: Option<&str>) -> Result<Version> {
        self.shared.history_snapshot(title)
    }

    pub fn history_compare(
        &self,
        id: &str,
        from: &str,
        to: Option<&str>,
        granularity: DiffGranularity,
    ) -> Result<Diff> {
        self.shared.history_compare(id, from, to, granularity)
    }

    pub fn history_restore(&mut self, id: Option<&str>, version: &str) -> Result<RestoreResult> {
        self.shared.history_restore(id, version)
    }

    pub fn stats_series(&self, days: u32) -> Result<StatsSeries> {
        self.shared.stats_series(days)
    }

    pub fn history_pack_now(&self) -> Result<usize> {
        let mut slot = self.shared.store();
        slot.on()?.pack_all().map_err(git_err)
    }
}

pub(super) fn validate_restore_config(
    disk: &Disk,
    store: &Store,
    target: &[(String, git2::Oid)],
) -> Result<()> {
    for (path, blob) in target {
        if path == PROJECT_FILE {
            let bytes = store.blob(*blob).map_err(git_err)?;
            parse_config(disk, &bytes)?;
        }
    }
    Ok(())
}

pub(super) fn restored_doc_changes(
    store: &DocStore,
    before: &HashMap<String, String>,
) -> Vec<DocChange> {
    let mut changed = Vec::new();
    for id in all_docs(store) {
        let Ok(d) = store.get(&id).and_then(|n| n.doc()) else {
            continue;
        };
        if before.get(&id) != Some(&d.hash) {
            changed.push(DocChange {
                id,
                hash: d.hash.clone(),
                counts: d.counts,
            });
        }
    }
    changed
}
