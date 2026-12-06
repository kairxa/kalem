use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use kalem_sync_engine::crypto::unicode::fold_path;
use kalem_sync_engine::local::{
    ApplyBatch, ApplyOp, CopyOrigin, Expect, LocalError, LocalFail, Opaque, Outcome, ReadFile,
};
use kalem_sync_engine::model::B3;
use kalem_sync_engine::paths::never_sync;
use kalem_sync_engine::plan::batch::is_stash_path;
use kalem_sync_engine::remote::Body;

use crate::core::codex::CODEX_DIR;
use crate::core::fs::{Entry, ProjectFs, unique_tmp};
use crate::core::model::{CheckpointReason, ConflictCause, ConflictOwner, ExternalChange};
use crate::core::project::conflicts::put_copy;
use crate::core::project::format::{KALEM_DIR, MANUSCRIPT, TRASH};
use crate::core::project::history::Slot;
use crate::core::project::trash::{Held, KEPT_DIR, Keep, keep_as};
use crate::core::project::{Disk, Inner, Project, RENAME_HASH_MAX, Shared};
use crate::core::research::RESEARCH_DIR;
use crate::core::store::{DocStore, NodeData, hash};
use crate::core::watch::{CoreEvent, Expect as WatchExpect};
use crate::core::{Error, log};

use super::scan::disk_folds_case;

const KEEP_MAX_DELETE: u64 = 20_000_000;

impl Shared {
    pub fn sync_apply(&self, batch: &ApplyBatch) -> Result<Vec<Outcome>, LocalError> {
        let mut slot = self.store();
        if !self.is_open() {
            return Ok(batch
                .ops
                .iter()
                .map(|_| Outcome::Failed(LocalFail::Locked))
                .collect());
        }
        let checkpoint_planned = batch.checkpoint
            && batch
                .ops
                .iter()
                .any(|op| !matches!(op, ApplyOp::Copy { .. }));
        if checkpoint_planned {
            self.checkpoint_if_on(&mut slot, CheckpointReason::BeforeSync)
                .map_err(|_| LocalError::CheckpointFailed)?;
        }
        let mut blobs: HashMap<String, git2::Oid> = HashMap::new();
        let held =
            if checkpoint_planned {
                match &*slot {
                Slot::On(store) => store
                    .head()
                    .and_then(|head| store.tree_of(head).ok())
                    .and_then(|tree| store.files_at(tree).ok())
                    .map(|files| {
                        blobs = files.iter().cloned().collect();
                        Held::These(
                            files.into_iter().map(|(path, _)| path).collect::<HashSet<_>>(),
                        )
                    })
                    .unwrap_or_else(|| {
                        log(
                            "sync apply: the checkpoint's tree is unreadable; keeping every remove",
                        );
                        Held::Nothing
                    }),
                Slot::Off(_) => Held::Nothing,
            }
            } else {
                Held::Nothing
            };
        let mut keep = Keep::new(
            held,
            format!("{KEPT_DIR}/{}", self.now().format("%Y-%m-%d %H.%M.%S")),
        );
        let (folds, before) = {
            let mut guard = self.inner();
            let inner = &mut *guard;
            union_opaque(&mut inner.opaque, &batch.opaque);
            inner.applying = true;
            (disk_folds_case(&inner.disk), inner.store.clone())
        };
        let batch_guard = BatchGuard::arm(self);
        let mut links: HashMap<String, bool> = HashMap::new();
        let mut outcomes = Vec::with_capacity(batch.ops.len());
        let mut touched: Vec<String> = Vec::new();
        let mut fresh_copies = Vec::new();
        let chains = file_chains(&batch.ops, folds);
        let mut protection = Protection {
            prior: &batch.first_sync_prior,
            blobs: &blobs,
            secs: self.now().timestamp().max(0) as u64,
            copy_dependencies: batch
                .ops
                .iter()
                .zip(&chains)
                .filter_map(|(op, chain)| matches!(op, ApplyOp::Copy { .. }).then_some(*chain))
                .collect(),
            blocked: HashSet::new(),
            saved: HashMap::new(),
        };
        let mut dropped: Vec<String> = Vec::new();
        let spans = stash_spans(&batch.ops);
        let mut cut = false;
        let mut next = 0;
        while next < batch.ops.len() {
            if !self.is_open() {
                cut = true;
                break;
            }
            if let ApplyOp::Copy {
                original,
                bytes,
                secs,
                origin,
            } = &batch.ops[next]
                && spans[next].is_none()
                && bytes.bytes().len() as u64 > RENAME_HASH_MAX
            {
                let mut copy_disk = {
                    let mut guard = self.inner();
                    let disk = &mut guard.disk;
                    (contained(original) && !crosses_link(disk, original, &mut links))
                        .then(|| disk.sibling())
                };
                let outcome = match &mut copy_disk {
                    Some(disk) => {
                        apply_copy(disk, original, bytes, *secs, *origin, &mut fresh_copies)
                    }
                    None => Outcome::Failed(LocalFail::Locked),
                };
                protection.record_copy(chains[next], &outcome);
                outcomes.push(outcome);
                next += 1;
                #[cfg(test)]
                self.run_between_ops(next);
                self.yield_to_waiters();
                continue;
            }
            if spans[next].is_none()
                && let ApplyOp::Write {
                    path,
                    bytes,
                    expect,
                } = &batch.ops[next]
                && (bytes.bytes().len() as u64 > RENAME_HASH_MAX
                    || (protection.prior.contains_key(path)
                        || protection.copy_dependencies.contains(&chains[next]))
                        && contained(path)
                        && {
                            let guard = self.inner();
                            guard
                                .disk
                                .stat(path)
                                .ok()
                                .flatten()
                                .is_some_and(|entry| entry.is_file && entry.size > RENAME_HASH_MAX)
                        })
            {
                let outcome = self.apply_large_write(
                    path,
                    bytes,
                    expect,
                    &mut touched,
                    &mut links,
                    chains[next],
                    &protection,
                    &mut fresh_copies,
                );
                if batch.first_sync_prior.contains_key(path) && !matches!(outcome, Outcome::Done(_))
                {
                    protection.blocked.insert(chains[next]);
                }
                outcomes.push(outcome);
                next += 1;
                #[cfg(test)]
                self.run_between_ops(next);
                self.yield_to_waiters();
                continue;
            }
            let end = spans[next].unwrap_or(next);
            {
                let mut guard = self.inner();
                let inner = &mut *guard;
                let quiet = QuietGuard::on(&mut inner.disk);
                let mut at = next;
                let mut out: HashSet<String> = HashSet::new();
                while at <= end {
                    let op = &batch.ops[at];
                    let outcome = apply_one(
                        quiet.disk,
                        &mut inner.store,
                        folds,
                        op,
                        &mut Removal {
                            keep: &mut keep,
                            blobs: &blobs,
                            dropped: &mut dropped,
                        },
                        &mut fresh_copies,
                        &mut touched,
                        &mut links,
                        chains[at],
                        &protection,
                    );
                    if matches!(op, ApplyOp::Copy { .. }) {
                        protection.record_copy(chains[at], &outcome);
                    }
                    if let ApplyOp::Write { path, .. } | ApplyOp::Remove { path, .. } = op
                        && batch.first_sync_prior.contains_key(path)
                        && !matches!(outcome, Outcome::Done(_))
                    {
                        protection.blocked.insert(chains[at]);
                    }
                    let landed = matches!(outcome, Outcome::Done(_));
                    outcomes.push(outcome);
                    at += 1;
                    if let ApplyOp::Rename { from, to, .. } = op {
                        if is_stash_path(from) {
                            out.remove(from);
                            if !landed {
                                dropped.extend(inner.store.drop_path(from));
                            }
                        }
                        if is_stash_path(to) {
                            if landed {
                                out.insert(to.clone());
                            } else if out.is_empty() {
                                break;
                            }
                        }
                    }
                }
                next = at;
            }
            #[cfg(test)]
            self.run_between_ops(next);
            self.yield_to_waiters();
        }
        while outcomes.len() < batch.ops.len() {
            outcomes.push(Outcome::Failed(LocalFail::Locked));
        }
        let mut guard = self.inner();
        {
            let inner = &mut *guard;
            let quiet = QuietGuard::on(&mut inner.disk);
            prune_emptied(quiet.disk, &batch.ops, &outcomes);
        }
        if !cut {
            guard.opaque = batch.opaque.clone();
        }
        batch_guard.finish(&mut guard);
        touched.sort();
        touched.dedup();
        let abs: Vec<PathBuf> = touched.iter().map(|rel| guard.disk.abs(rel)).collect();
        let mut events = guard.external_changed(&abs);
        for change in crate::core::watch::diff(&before, &guard.store) {
            let sent = events.iter().any(|e| match (e, &change) {
                (
                    CoreEvent::External(ExternalChange::DocModified { id: got, .. }),
                    ExternalChange::DocModified { id, .. },
                )
                | (
                    CoreEvent::External(ExternalChange::DocRemoved { id: got }),
                    ExternalChange::DocRemoved { id },
                ) => got == id,
                (CoreEvent::External(ExternalChange::TreeChanged), ExternalChange::TreeChanged) => {
                    true
                }
                _ => false,
            });
            if !sent {
                events.push(CoreEvent::External(change));
            }
        }
        drop(guard);
        drop(slot);
        if !self.is_open() {
            return Ok(outcomes);
        }
        for event in events {
            self.emit(event);
        }
        self.emit_conflicts(&fresh_copies);
        Ok(outcomes)
    }
}

impl Project {
    pub fn sync_read(&self, paths: &[String]) -> Vec<ReadFile> {
        self.shared.sync_read(paths)
    }
}

impl Shared {
    pub fn stage_first_sync(&self, source: &str, target: &str, expect: B3) -> bool {
        if !self.is_open()
            || !contained(target)
            || !target.starts_with(".kalem/recovery/first-sync/")
        {
            return false;
        }
        let Some(bytes) = self
            .sync_read(&[source.to_owned()])
            .pop()
            .and_then(|read| read.bytes)
        else {
            return false;
        };
        if B3::of(bytes.bytes()) != expect {
            return false;
        }
        let (fs, path) = {
            let guard = self.inner();
            let disk = &guard.disk;
            if crosses_link(disk, target, &mut HashMap::new()) {
                return false;
            }
            let Ok(path) = disk.checked_abs(target) else {
                return false;
            };
            (disk.fs.clone(), path)
        };
        let Some(dir) = path.parent() else {
            return false;
        };
        let description = serde_json::json!({ "source": source, "blake3": expect.to_b64url() });
        fs.create_dir_all(dir).is_ok()
            && fs
                .write_atomic(
                    &path.with_extension("json"),
                    description.to_string().as_bytes(),
                )
                .is_ok()
            && fs.write_sync_payload_atomic(&path, bytes.bytes()).is_ok()
            && dir.parent().is_some_and(|parent| {
                fs.sync_dir(parent).is_ok()
                    && parent
                        .parent()
                        .is_some_and(|kalem| fs.sync_dir(kalem).is_ok())
            })
    }

    pub fn clean_first_sync_stage(&self, target: &str, expect: B3) -> bool {
        let Some(name) = target.strip_prefix(".kalem/recovery/first-sync/") else {
            return false;
        };
        if !self.is_open() || !contained(target) || name.contains('/') {
            return false;
        }
        let (fs, path) = {
            let guard = self.inner();
            let disk = &guard.disk;
            if crosses_link(disk, target, &mut HashMap::new()) {
                return false;
            }
            let Ok(path) = disk.checked_abs(target) else {
                return false;
            };
            (disk.fs.clone(), path)
        };
        let sidecar = path.with_extension("json");
        if !matches!(fs.is_link(&path), Ok(false)) || !matches!(fs.is_link(&sidecar), Ok(false)) {
            return false;
        }
        match fs.read(&path) {
            Ok(bytes) if B3::of(&bytes) == expect => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => return false,
        }
        let remove = |path: &Path| match fs.remove_file(path) {
            Ok(()) => true,
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        };
        let dir = path.parent().expect("recovery directory");
        remove(&path)
            && remove(&sidecar)
            && match fs.sync_dir(dir) {
                Ok(()) => true,
                Err(error) => error.kind() == std::io::ErrorKind::NotFound,
            }
    }

    pub fn sync_read(&self, paths: &[String]) -> Vec<ReadFile> {
        if !self.is_open() {
            log("sync read: the book is closed; nothing read");
            return paths
                .iter()
                .map(|path| ReadFile {
                    path: path.clone(),
                    bytes: None,
                })
                .collect();
        }
        let mut links: HashMap<String, bool> = HashMap::new();
        paths
            .iter()
            .map(|path| {
                if !contained(path) {
                    log("sync read: refused a path outside the project");
                    return ReadFile {
                        path: path.clone(),
                        bytes: None,
                    };
                }
                let guard = self.inner();
                if crosses_link(&guard.disk, path, &mut links) {
                    log(&format!(
                        "sync read: refused a path through a link: {}",
                        crate::core::shown::path(path)
                    ));
                    return ReadFile {
                        path: path.clone(),
                        bytes: None,
                    };
                }
                let large = guard
                    .disk
                    .stat(path)
                    .ok()
                    .flatten()
                    .is_some_and(|entry| entry.is_file && entry.size > RENAME_HASH_MAX);
                let bytes = if large {
                    let (fs, abs) = (guard.disk.fs.clone(), guard.disk.checked_abs(path));
                    drop(guard);
                    abs.ok().and_then(|abs| fs.read(&abs).ok())
                } else {
                    guard.disk.read_opt(path).ok().flatten()
                }
                .map(Body::inline);
                ReadFile {
                    path: path.clone(),
                    bytes,
                }
            })
            .collect()
    }
}

struct QuietGuard<'a> {
    disk: &'a mut Disk,
}

impl<'a> QuietGuard<'a> {
    fn on(disk: &'a mut Disk) -> Self {
        disk.set_quiet(true);
        Self { disk }
    }
}

impl Drop for QuietGuard<'_> {
    fn drop(&mut self) {
        self.disk.set_quiet(false);
    }
}

fn union_opaque(current: &mut Opaque, add: &Opaque) {
    for (path, hashes) in add {
        current
            .entry(path.clone())
            .or_default()
            .extend(hashes.iter().cloned());
    }
}

struct BatchGuard<'a> {
    shared: &'a Shared,
    armed: bool,
}

impl<'a> BatchGuard<'a> {
    fn arm(shared: &'a Shared) -> Self {
        Self {
            shared,
            armed: true,
        }
    }

    fn finish(mut self, inner: &mut Inner) {
        inner.applying = false;
        self.armed = false;
    }
}

impl Drop for BatchGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            let mut guard = self.shared.inner();
            guard.stale = true;
            guard.applying = false;
        }
    }
}

fn stash_spans(ops: &[ApplyOp]) -> Vec<Option<usize>> {
    let mut spans = vec![None; ops.len()];
    let mut start = 0;
    while start < ops.len() {
        if let ApplyOp::Rename { to, .. } = &ops[start]
            && is_stash_path(to)
        {
            let mut out: HashSet<&str> = HashSet::from([to.as_str()]);
            let mut at = start + 1;
            while at < ops.len() && !out.is_empty() {
                if let ApplyOp::Rename { from, to, .. } = &ops[at] {
                    out.remove(from.as_str());
                    if is_stash_path(to) {
                        out.insert(to.as_str());
                    }
                }
                at += 1;
            }
            if out.is_empty() {
                spans[start] = Some(at - 1);
            }
        }
        start += 1;
    }
    spans
}

impl Shared {
    #[cfg(test)]
    fn run_between_ops(&self, next: usize) {
        let hook = self
            .between_ops
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(hook) = hook {
            hook(next);
        }
    }
}

struct Removal<'a> {
    keep: &'a mut Keep,
    blobs: &'a HashMap<String, git2::Oid>,
    dropped: &'a mut Vec<String>,
}

fn dependency_path(path: &str, folds: bool) -> String {
    if folds {
        fold_path(path)
    } else {
        path.to_owned()
    }
}

fn file_chains(ops: &[ApplyOp], folds: bool) -> Vec<usize> {
    let mut current = HashMap::new();
    let mut visited: HashMap<String, Vec<(usize, B3)>> = HashMap::new();
    let mut displaced = HashMap::new();
    let mut chains = vec![0; ops.len()];
    for (at, op) in ops.iter().enumerate() {
        match op {
            ApplyOp::Rename { from, to, expect } => {
                let from = dependency_path(from, folds);
                let to = dependency_path(to, folds);
                let chain = current.remove(&from).unwrap_or(at);
                for path in [&from, &to] {
                    let visits = visited.entry(path.clone()).or_default();
                    if visits.last() != Some(&(chain, *expect)) {
                        visits.push((chain, *expect));
                    }
                }
                current.insert(to, chain);
                chains[at] = chain;
            }
            ApplyOp::Write {
                path,
                expect: Expect::Absent,
                ..
            } => {
                current.insert(dependency_path(path, folds), at);
                chains[at] = at;
            }
            ApplyOp::Write {
                path,
                expect: Expect::Is(_),
                ..
            }
            | ApplyOp::Remove { path, .. } => {
                let path = dependency_path(path, folds);
                let prior = visited.get(&path).and_then(|v| v.last()).map(|x| x.0);
                let chain = *current.entry(path.clone()).or_insert(prior.unwrap_or(at));
                displaced.insert(path, chain);
                chains[at] = chain;
            }
            ApplyOp::Copy { .. } => {}
        }
    }
    let guarded: HashSet<_> = displaced.values().copied().collect();
    for (at, op) in ops.iter().enumerate() {
        let ApplyOp::Copy {
            original, bytes, ..
        } = op
        else {
            continue;
        };
        let path = dependency_path(original, folds);
        if let Some(&chain) = displaced.get(&path) {
            chains[at] = chain;
            continue;
        }
        let visits = visited.get(&path).map_or(&[][..], Vec::as_slice);
        let mut guarded_visits = visits.iter().filter(|(chain, _)| guarded.contains(chain));
        if let Some(&(chain, _)) = guarded_visits.next()
            && guarded_visits.all(|(other, _)| *other == chain)
        {
            chains[at] = chain;
            continue;
        }
        let matched = if visits.len() > 1 {
            let hash = B3::of(bytes.bytes());
            visits
                .iter()
                .rev()
                .find(|(_, expected)| *expected == hash)
                .map(|x| x.0)
        } else {
            None
        };
        chains[at] = matched.or_else(|| visits.last().map(|x| x.0)).unwrap_or(at);
    }
    chains
}

struct Protection<'a> {
    prior: &'a std::collections::BTreeMap<String, String>,
    blobs: &'a HashMap<String, git2::Oid>,
    secs: u64,
    copy_dependencies: HashSet<usize>,
    blocked: HashSet<usize>,
    saved: HashMap<usize, BTreeSet<B3>>,
}

impl Protection<'_> {
    fn record_copy(&mut self, chain: usize, outcome: &Outcome) {
        if let Outcome::Done(Some(hash)) = outcome {
            self.saved.entry(chain).or_default().insert(*hash);
        } else {
            self.blocked.insert(chain);
        }
    }

    fn require_copy(&self, chain: usize, expect: &B3) -> Result<(), Outcome> {
        if self.copy_dependencies.contains(&chain)
            && !self
                .saved
                .get(&chain)
                .is_some_and(|hashes| hashes.contains(expect))
        {
            return Err(Outcome::Failed(LocalFail::Protection));
        }
        Ok(())
    }

    fn retain(
        &self,
        chain: usize,
        disk: &mut Disk,
        path: &str,
        expect: &B3,
        fresh_copies: &mut Vec<String>,
    ) -> Result<(), Outcome> {
        self.require_copy(chain, expect)?;
        if !self.prior.contains_key(path) {
            return Ok(());
        }
        let bytes = match disk.read_opt(path) {
            Ok(Some(bytes)) => bytes,
            _ => return Err(Outcome::Stale(None)),
        };
        let now = B3::of(&bytes);
        if now != *expect {
            return Err(Outcome::Stale(Some(now)));
        }
        self.retain_bytes(disk, path, &bytes, fresh_copies)
            .map(|_| ())
    }

    fn retain_bytes(
        &self,
        disk: &mut Disk,
        path: &str,
        bytes: &[u8],
        fresh_copies: &mut Vec<String>,
    ) -> Result<Option<String>, Outcome> {
        let Some(original) = self.prior.get(path) else {
            return Ok(None);
        };
        if self.blobs.get(original).is_some_and(|blob| {
            git2::Oid::hash_object(git2::ObjectType::Blob, bytes).ok() == Some(*blob)
        }) {
            return Ok(None);
        }
        let (copy, fresh) = put_copy(
            disk,
            path,
            bytes,
            self.secs,
            ConflictOwner::EarlierLocal,
            ConflictCause::HistoryFallback,
        )
        .map_err(|_| Outcome::Failed(LocalFail::Protection))?;
        if fresh {
            fresh_copies.push(copy.clone());
        }
        Ok(Some(copy))
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_one(
    disk: &mut Disk,
    store: &mut DocStore,
    folds: bool,
    op: &ApplyOp,
    removal: &mut Removal<'_>,
    fresh_copies: &mut Vec<String>,
    touched: &mut Vec<String>,
    links: &mut HashMap<String, bool>,
    chain: usize,
    protection: &Protection<'_>,
) -> Outcome {
    let paths_ok = match op {
        ApplyOp::Write { path, .. } => contained(path),
        ApplyOp::Rename { from, to, .. } => contained(from) && contained(to),
        ApplyOp::Copy { original, .. } => contained(original),
        ApplyOp::Remove { path, .. } => contained(path),
    };
    if !paths_ok {
        log("sync apply: refused a path outside the project");
        return Outcome::Failed(LocalFail::Locked);
    }
    let through_link = match op {
        ApplyOp::Write { path, .. } => crosses_link(disk, path, links).then_some(path),
        ApplyOp::Rename { from, to, .. } => {
            if crosses_link(disk, from, links) {
                Some(from)
            } else {
                crosses_link(disk, to, links).then_some(to)
            }
        }
        ApplyOp::Copy { original, .. } => crosses_link(disk, original, links).then_some(original),
        ApplyOp::Remove { path, .. } => crosses_link(disk, path, links).then_some(path),
    };
    if let Some(path) = through_link {
        log(&format!(
            "sync apply: refused a path through a link: {}",
            crate::core::shown::path(path)
        ));
        return Outcome::Failed(LocalFail::Locked);
    }
    if !matches!(op, ApplyOp::Copy { .. }) && protection.blocked.contains(&chain) {
        return Outcome::Failed(LocalFail::Protection);
    }
    match op {
        ApplyOp::Write {
            path,
            bytes,
            expect,
        } => {
            if let Expect::Is(hash) = expect
                && let Err(refused) = protection.retain(chain, disk, path, hash, fresh_copies)
            {
                return refused;
            }
            apply_write(disk, path, bytes, expect, touched)
        }
        ApplyOp::Rename { from, to, expect } => {
            apply_rename(disk, store, folds, from, to, expect, touched)
        }
        ApplyOp::Copy {
            original,
            bytes,
            secs,
            origin,
        } => apply_copy(disk, original, bytes, *secs, *origin, fresh_copies),
        ApplyOp::Remove { path, expect, .. } => {
            if let Err(refused) = protection.retain(chain, disk, path, expect, fresh_copies) {
                return refused;
            }
            apply_remove(
                disk,
                store,
                path,
                expect,
                removal,
                touched,
                protection.prior.contains_key(path),
            )
        }
    }
}

pub(super) fn contained(path: &str) -> bool {
    contained_for(path, cfg!(windows))
}

pub(super) fn contained_for(path: &str, windows: bool) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(['\\', '\0'])
        && path.split('/').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && (!windows
                    || (!segment.contains(':')
                        && !segment.ends_with('.')
                        && !segment.ends_with(' ')))
        })
}

fn crosses_link(disk: &Disk, path: &str, seen: &mut HashMap<String, bool>) -> bool {
    let mut dir = parent_of(path);
    while !dir.is_empty() {
        let linked = match seen.get(dir) {
            Some(linked) => *linked,
            None => {
                let linked = disk.is_link(dir).unwrap_or(true);
                seen.insert(dir.to_string(), linked);
                linked
            }
        };
        if linked {
            return true;
        }
        dir = parent_of(dir);
    }
    false
}

enum Present {
    Missing,
    Unreadable,
    Hash(B3),
}

fn probe(disk: &Disk, path: &str) -> Present {
    match disk.read_opt(path) {
        Ok(Some(bytes)) => Present::Hash(B3::of(&bytes)),
        Ok(None) => Present::Missing,
        Err(_) => Present::Unreadable,
    }
}

impl Disk {
    fn write_sync_payload_new(&mut self, rel: &str, bytes: &[u8]) -> crate::core::Result<()> {
        let path = self.checked_abs(rel)?;
        self.fs.write_sync_payload_new_atomic(&path, bytes)?;
        self.record_write(rel, path, bytes);
        Ok(())
    }

    fn write_sync_payload_guarded(
        &mut self,
        rel: &str,
        bytes: &[u8],
        mut guard: impl FnMut(&dyn ProjectFs, &crate::core::watch::SelfWrites) -> bool,
    ) -> crate::core::Result<bool> {
        let path = self.checked_abs(rel)?;
        let mut check = || guard(&*self.fs, &self.writes);
        if !self
            .fs
            .write_sync_payload_guarded_atomic(&path, bytes, &mut check)?
        {
            return Ok(false);
        }
        self.record_write(rel, path, bytes);
        Ok(true)
    }

    fn rename_new(&mut self, from: &str, to: &str) -> crate::core::Result<()> {
        let (source, target) = (self.checked_abs(from)?, self.checked_abs(to)?);
        {
            let _move = self.moves.begin();
            self.fs.rename_new(&source, &target)?;
        }
        self.writes.record(source, WatchExpect::Absent);
        let expect = match self.fs.stat(&target).ok().flatten() {
            Some(entry) if entry.is_file && entry.size <= RENAME_HASH_MAX => self
                .fs
                .read(&target)
                .map(|bytes| WatchExpect::File(hash(&bytes)))
                .unwrap_or(WatchExpect::Present),
            _ => WatchExpect::Present,
        };
        self.writes.record(target, expect);
        self.changed();
        self.notify(from);
        self.notify(to);
        Ok(())
    }
}

fn check_base_target(
    fs: &dyn ProjectFs,
    writes: &crate::core::watch::SelfWrites,
    abs: &Path,
    pre: Option<&Entry>,
    since: Instant,
    want: &B3,
) -> Result<(), Option<B3>> {
    if let Some(pre) = pre.filter(|e| e.is_file && e.size > RENAME_HASH_MAX) {
        let Ok(Some(post)) = fs.stat(abs) else {
            return Err(None);
        };
        if post.is_file == pre.is_file
            && post.size == pre.size
            && post.modified == pre.modified
            && !writes.written_since(abs, since)
        {
            return Ok(());
        }
        let hash = (post.is_file && post.size <= RENAME_HASH_MAX)
            .then(|| fs.read_max(abs, RENAME_HASH_MAX).ok())
            .flatten()
            .filter(|bytes| bytes.len() as u64 <= RENAME_HASH_MAX)
            .map(|bytes| B3::of(&bytes));
        return Err(hash);
    }
    match fs.read_max(abs, RENAME_HASH_MAX) {
        Ok(bytes) if bytes.len() as u64 <= RENAME_HASH_MAX => {
            let now = B3::of(&bytes);
            if now == *want { Ok(()) } else { Err(Some(now)) }
        }
        Ok(_) | Err(_) => Err(None),
    }
}

fn apply_write(
    disk: &mut Disk,
    path: &str,
    bytes: &Body,
    expect: &Expect,
    touched: &mut Vec<String>,
) -> Outcome {
    let since = Instant::now();
    let pre = if matches!(expect, Expect::Is(_)) {
        disk.stat(path).ok().flatten()
    } else {
        None
    };
    let present = probe(disk, path);
    let run = match (&present, expect) {
        (Present::Hash(now), Expect::Is(want)) => now == want,
        (Present::Missing, Expect::Absent) => true,
        _ => false,
    };
    if !run {
        return match present {
            Present::Hash(now) => Outcome::Stale(Some(now)),
            Present::Missing | Present::Unreadable => Outcome::Stale(None),
        };
    }
    let Ok(abs) = disk.checked_abs(path) else {
        return Outcome::Stale(None);
    };
    let missing = path
        .rsplit_once('/')
        .map(|(parent, _)| missing_parents(disk, parent))
        .unwrap_or_default();
    if let Some((parent, _)) = path.rsplit_once('/')
        && let Err(e) = disk.mkdir(parent)
    {
        log(&format!(
            "sync apply: cannot create the parent of {}: {}",
            crate::core::shown::path(path),
            crate::core::shown::err(&e)
        ));
        remove_created_parents(disk, &missing);
        return Outcome::Failed(LocalFail::Locked);
    }
    let mut guard_seen = None;
    let install = match expect {
        Expect::Absent => disk
            .write_sync_payload_new(path, bytes.bytes())
            .map(|()| true),
        Expect::Is(want) => disk.write_sync_payload_guarded(path, bytes.bytes(), |fs, writes| {
            match check_base_target(fs, writes, &abs, pre.as_ref(), since, want) {
                Ok(()) => true,
                Err(seen) => {
                    guard_seen = Some(seen);
                    false
                }
            }
        }),
    };
    match install {
        Ok(true) => {
            touched.push(path.to_string());
            Outcome::Done(Some(B3::of(bytes.bytes())))
        }
        Ok(false) => {
            remove_created_parents(disk, &missing);
            Outcome::Stale(guard_seen.flatten())
        }
        Err(e) => {
            if write_landed(disk, path, bytes.bytes()) {
                log(&format!(
                    "sync apply: {} holds the op's bytes after an error; done",
                    crate::core::shown::path(path)
                ));
                touched.push(path.to_string());
                return Outcome::Done(Some(B3::of(bytes.bytes())));
            }
            if matches!(e, Error::AlreadyExists(_)) {
                remove_created_parents(disk, &missing);
                return match probe(disk, path) {
                    Present::Hash(now) => Outcome::Stale(Some(now)),
                    Present::Missing | Present::Unreadable => Outcome::Stale(None),
                };
            }
            log(&format!(
                "sync apply: cannot write {}: {}",
                crate::core::shown::path(path),
                crate::core::shown::err(&e)
            ));
            remove_created_parents(disk, &missing);
            Outcome::Failed(LocalFail::Locked)
        }
    }
}

impl Shared {
    #[allow(clippy::too_many_arguments)]
    fn apply_large_write(
        &self,
        path: &str,
        bytes: &Body,
        expect: &Expect,
        touched: &mut Vec<String>,
        links: &mut HashMap<String, bool>,
        chain: usize,
        protection: &Protection<'_>,
        fresh_copies: &mut Vec<String>,
    ) -> Outcome {
        if !contained(path) {
            log("sync apply: refused a path outside the project");
            return Outcome::Failed(LocalFail::Locked);
        }
        let since = Instant::now();
        let (mut copy_disk, abs, pre, missing) = {
            let mut guard = self.inner();
            let inner = &mut *guard;
            let quiet = QuietGuard::on(&mut inner.disk);
            let disk = &mut *quiet.disk;
            if crosses_link(disk, path, links) {
                log(&format!(
                    "sync apply: refused a path through a link: {}",
                    crate::core::shown::path(path)
                ));
                return Outcome::Failed(LocalFail::Locked);
            }
            if protection.blocked.contains(&chain) {
                return Outcome::Failed(LocalFail::Protection);
            }
            if let Expect::Is(hash) = expect
                && let Err(refused) = protection.require_copy(chain, hash)
            {
                return refused;
            }
            let Ok(pre) = disk.stat(path) else {
                return Outcome::Stale(None);
            };
            let Ok(abs) = disk.checked_abs(path) else {
                return Outcome::Stale(None);
            };
            let missing = path
                .rsplit_once('/')
                .map(|(parent, _)| missing_parents(disk, parent))
                .unwrap_or_default();
            if pre.is_none()
                && let Some((parent, _)) = path.rsplit_once('/')
                && let Err(e) = disk.mkdir(parent)
            {
                log(&format!(
                    "sync apply: cannot create the parent of {}: {}",
                    crate::core::shown::path(path),
                    crate::core::shown::err(&e)
                ));
                remove_created_parents(disk, &missing);
                return Outcome::Failed(LocalFail::Locked);
            }
            (disk.sibling(), abs, pre, missing)
        };
        let fs = copy_disk.fs.clone();
        let undo = || {
            let mut guard = self.inner();
            let inner = &mut *guard;
            let quiet = QuietGuard::on(&mut inner.disk);
            remove_created_parents(quiet.disk, &missing);
        };
        let saved_copy = match (expect, &pre) {
            (Expect::Absent, None) => None,
            (Expect::Is(want), Some(entry)) if entry.is_file => {
                let Ok(now) = fs.read(&abs) else {
                    undo();
                    return Outcome::Stale(None);
                };
                let hash = B3::of(&now);
                if hash != *want {
                    undo();
                    return Outcome::Stale(Some(hash));
                }
                match protection.retain_bytes(&mut copy_disk, path, &now, fresh_copies) {
                    Ok(saved) => saved,
                    Err(refused) => {
                        undo();
                        return refused;
                    }
                }
            }
            _ => {
                let hash = pre
                    .filter(|entry| entry.is_file)
                    .and_then(|_| fs.read(&abs).ok())
                    .map(|bytes| B3::of(&bytes));
                undo();
                return Outcome::Stale(hash);
            }
        };
        let landed = B3::of(bytes.bytes());
        let temp_write = unique_tmp(&*fs, &abs).and_then(|tmp| {
            if let Err(e) = fs.write_sync_payload(&tmp, bytes.bytes()) {
                let _ = fs.remove_file(&tmp);
                return Err(crate::core::fs::io_err(&tmp, e));
            }
            Ok(tmp)
        });
        let tmp = match temp_write {
            Ok(tmp) => tmp,
            Err(e) => {
                log(&format!(
                    "sync apply: cannot write {}: {}",
                    crate::core::shown::path(path),
                    crate::core::shown::err(&e)
                ));
                undo();
                return Outcome::Failed(LocalFail::Locked);
            }
        };
        let mut guard = self.inner();
        let inner = &mut *guard;
        let quiet = QuietGuard::on(&mut inner.disk);
        let disk = &mut *quiet.disk;
        let stale = |disk: &mut Disk, post: Option<Entry>| {
            let _ = fs.remove_file(&tmp);
            remove_created_parents(disk, &missing);
            let hash = post
                .filter(|e| e.is_file && e.size <= RENAME_HASH_MAX)
                .and_then(|_| fs.read_max(&abs, RENAME_HASH_MAX).ok())
                .filter(|bytes| bytes.len() as u64 <= RENAME_HASH_MAX)
                .map(|bytes| B3::of(&bytes));
            Outcome::Stale(hash)
        };
        enum GuardFail {
            Stale(Option<B3>),
            Protection,
        }
        let install = match expect {
            Expect::Absent => {
                let Ok(post) = disk.stat(path) else {
                    return stale(disk, None);
                };
                if post.is_some() {
                    return stale(disk, post);
                }
                fs.install_new(&tmp, &abs).map(|()| Ok(()))
            }
            Expect::Is(want) => {
                let mut guard_fail = None;
                fs.rename_guarded(&tmp, &abs, &mut || {
                    if let Err(seen) =
                        check_base_target(&*fs, &disk.writes, &abs, pre.as_ref(), since, want)
                    {
                        guard_fail = Some(GuardFail::Stale(seen));
                        return false;
                    }
                    if let Some(copy) = saved_copy.as_deref()
                        && !disk
                            .stat(copy)
                            .ok()
                            .flatten()
                            .is_some_and(|entry| entry.is_file)
                    {
                        guard_fail = Some(GuardFail::Protection);
                        return false;
                    }
                    true
                })
                .map(|moved| {
                    if moved {
                        Ok(())
                    } else {
                        Err(guard_fail.unwrap_or(GuardFail::Stale(None)))
                    }
                })
            }
        };
        match install {
            Ok(Ok(())) => {}
            Ok(Err(GuardFail::Stale(seen))) => {
                let _ = fs.remove_file(&tmp);
                remove_created_parents(disk, &missing);
                return Outcome::Stale(seen);
            }
            Ok(Err(GuardFail::Protection)) => {
                let _ = fs.remove_file(&tmp);
                remove_created_parents(disk, &missing);
                return Outcome::Failed(LocalFail::Protection);
            }
            Err(e) => {
                if matches!(e, Error::AlreadyExists(_)) {
                    let post = disk.stat(path).ok().flatten();
                    return stale(disk, post);
                }
                log(&format!(
                    "sync apply: cannot write {}: {}",
                    crate::core::shown::path(path),
                    crate::core::shown::err(&e)
                ));
                let _ = fs.remove_file(&tmp);
                remove_created_parents(disk, &missing);
                return Outcome::Failed(LocalFail::Locked);
            }
        }
        if let Some(dir) = abs.parent()
            && let Err(e) = fs.sync_dir(dir)
        {
            log(&format!(
                "sync apply: {} landed; its folder did not sync: {}",
                crate::core::shown::path(path),
                crate::core::shown::err(&e)
            ));
        }
        disk.writes.record(abs, crate::core::watch::Expect::Present);
        disk.changed();
        disk.notify(path);
        touched.push(path.to_string());
        Outcome::Done(Some(landed))
    }
}

fn write_landed(disk: &Disk, path: &str, bytes: &[u8]) -> bool {
    matches!(disk.read_opt(path), Ok(Some(got)) if B3::of(&got) == B3::of(bytes))
}

fn rename_landed(disk: &Disk, from: &str, to: &str, expect: &B3) -> bool {
    matches!(disk.read_opt(from), Ok(None))
        && matches!(disk.read_opt(to), Ok(Some(got)) if B3::of(&got) == *expect)
}

fn missing_parents(disk: &Disk, parent: &str) -> Vec<String> {
    let mut missing = Vec::new();
    let mut dir = parent;
    while !dir.is_empty() {
        match disk.stat(dir) {
            Ok(None) => missing.push(dir.to_string()),
            _ => break,
        }
        dir = parent_of(dir);
    }
    missing
}

fn remove_created_parents(disk: &mut Disk, missing: &[String]) {
    for dir in missing {
        let _ = disk.remove_dir(dir);
    }
}

fn apply_rename(
    disk: &mut Disk,
    store: &mut DocStore,
    folds: bool,
    from: &str,
    to: &str,
    expect: &B3,
    touched: &mut Vec<String>,
) -> Outcome {
    match probe(disk, from) {
        Present::Hash(now) if now == *expect => {}
        Present::Hash(now) => return Outcome::Stale(Some(now)),
        Present::Missing | Present::Unreadable => return Outcome::Stale(None),
    }
    if to == from {
        return Outcome::Done(Some(*expect));
    }
    let respell = match disk.stat(to) {
        Ok(Some(_)) => {
            if !(folds && fold_path(to) == fold_path(from)) {
                return Outcome::Failed(LocalFail::TargetOccupied);
            }
            match same_entry(from, to, |dir| disk.names(dir).map_err(|_| ())) {
                SameEntry::Same => true,
                SameEntry::Separate => return Outcome::Failed(LocalFail::TargetOccupied),
                SameEntry::Unreadable => {
                    log(&format!(
                        "sync apply: cannot list a parent of {}",
                        crate::core::shown::path(from)
                    ));
                    return Outcome::Failed(LocalFail::Locked);
                }
            }
        }
        Ok(None) => false,
        Err(e) => {
            log(&format!(
                "sync apply: cannot stat {}: {}",
                crate::core::shown::path(to),
                crate::core::shown::err(&e)
            ));
            return Outcome::Failed(LocalFail::Locked);
        }
    };
    let missing = to
        .rsplit_once('/')
        .map(|(parent, _)| missing_parents(disk, parent))
        .unwrap_or_default();
    if let Some((parent, _)) = to.rsplit_once('/')
        && let Err(e) = disk.mkdir(parent)
    {
        log(&format!(
            "sync apply: cannot create the parent of {}: {}",
            crate::core::shown::path(to),
            crate::core::shown::err(&e)
        ));
        remove_created_parents(disk, &missing);
        return Outcome::Failed(LocalFail::Locked);
    }
    let moved = if respell {
        disk.rename(from, to)
    } else {
        disk.rename_new(from, to)
    };
    if let Err(e) = moved {
        if matches!(e, Error::AlreadyExists(_)) {
            remove_created_parents(disk, &missing);
            return Outcome::Failed(LocalFail::TargetOccupied);
        }
        if rename_landed(disk, from, to, expect) {
            log(&format!(
                "sync apply: {} is gone and {} holds the op's bytes after an error; done",
                crate::core::shown::path(from),
                crate::core::shown::path(to)
            ));
            relocate_renamed(store, from, to);
            touched.push(from.to_string());
            touched.push(to.to_string());
            return Outcome::Done(Some(*expect));
        }
        log(&format!(
            "sync apply: cannot rename {} to {}: {}",
            crate::core::shown::path(from),
            crate::core::shown::path(to),
            crate::core::shown::err(&e)
        ));
        remove_created_parents(disk, &missing);
        return Outcome::Failed(LocalFail::Locked);
    }
    relocate_renamed(store, from, to);
    touched.push(from.to_string());
    touched.push(to.to_string());
    Outcome::Done(Some(*expect))
}

fn relocate_renamed(store: &mut DocStore, from: &str, to: &str) {
    let id = store
        .id_by_path(from)
        .filter(|id| {
            matches!(
                store.nodes.get(*id).map(|n| &n.data),
                Some(NodeData::Doc(_))
            )
        })
        .map(str::to_string);
    if !folders_respelt(from, to)
        && let Some(id) = id
    {
        store.relocate(&id, to, to.starts_with("trash/"));
    }
}

fn folders_respelt(from: &str, to: &str) -> bool {
    let from_parent = parent_of(from);
    let to_parent = parent_of(to);
    to_parent != from_parent && fold_path(to_parent) == fold_path(from_parent)
}

pub(super) enum SameEntry {
    Same,
    Separate,
    Unreadable,
}

pub(super) fn same_entry(
    from: &str,
    to: &str,
    mut list: impl FnMut(&str) -> Result<Vec<String>, ()>,
) -> SameEntry {
    let from_segs: Vec<&str> = from.split('/').collect();
    let to_segs: Vec<&str> = to.split('/').collect();
    if from_segs.len() != to_segs.len() {
        return SameEntry::Separate;
    }
    for (i, (f, t)) in from_segs.iter().zip(to_segs.iter()).enumerate() {
        if f == t {
            continue;
        }
        let parent = from_segs[..i].join("/");
        match list(&parent) {
            Ok(names) => {
                if names.iter().any(|name| name.as_str() == *t) {
                    return SameEntry::Separate;
                }
            }
            Err(()) => return SameEntry::Unreadable,
        }
    }
    SameEntry::Same
}

fn apply_copy(
    disk: &mut Disk,
    original: &str,
    bytes: &Body,
    secs: u64,
    origin: CopyOrigin,
    fresh_copies: &mut Vec<String>,
) -> Outcome {
    let (owner, cause) = match origin {
        CopyOrigin::LocalPreserved => (ConflictOwner::EarlierLocal, ConflictCause::Preserved),
        CopyOrigin::OtherPreserved => (ConflictOwner::Other, ConflictCause::Preserved),
        CopyOrigin::OtherClash => (ConflictOwner::Other, ConflictCause::Clash),
        CopyOrigin::FirstSyncLocal => (ConflictOwner::EarlierLocal, ConflictCause::FirstSyncLocal),
    };
    match put_copy(disk, original, bytes.bytes(), secs, owner, cause) {
        Ok((copy, fresh)) => {
            if fresh {
                fresh_copies.push(copy);
            }
            Outcome::Done(Some(B3::of(bytes.bytes())))
        }
        Err(e) => {
            log(&format!(
                "sync apply: cannot keep a copy of {}: {}",
                crate::core::shown::path(original),
                crate::core::shown::err(&e)
            ));
            Outcome::Failed(LocalFail::Locked)
        }
    }
}

fn apply_remove(
    disk: &mut Disk,
    store: &mut DocStore,
    path: &str,
    expect: &B3,
    removal: &mut Removal<'_>,
    touched: &mut Vec<String>,
    saved_for_first_sync: bool,
) -> Outcome {
    let early = match disk.read_opt(path) {
        Ok(Some(bytes)) => bytes,
        Ok(None) | Err(_) => return Outcome::Stale(None),
    };
    let now = B3::of(&early);
    if now != *expect {
        return Outcome::Stale(Some(now));
    }
    let kept_parent = match path.rsplit_once('/') {
        Some((dir, _)) => format!("{}/{dir}", removal.keep.dir()),
        None => removal.keep.dir().to_string(),
    };
    let kept_missing = missing_parents(disk, &kept_parent);
    let aside = match keep_as(disk, path, removal.keep.dir(), path) {
        Ok(to) => to,
        Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
            remove_created_parents(disk, &kept_missing);
            return Outcome::Stale(None);
        }
        Err(e) => {
            log(&format!(
                "sync apply: cannot keep {}: {}",
                crate::core::shown::path(path),
                crate::core::shown::err(&e)
            ));
            remove_created_parents(disk, &kept_missing);
            return Outcome::Failed(LocalFail::Locked);
        }
    };
    let bytes = match disk.read_opt(&aside) {
        Ok(Some(bytes)) => bytes,
        Ok(None) | Err(_) => {
            log(&format!(
                "sync apply: cannot verify moved {}; kept as {}",
                crate::core::shown::path(path),
                crate::core::shown::path(&aside)
            ));
            return Outcome::Stale(None);
        }
    };
    let moved_hash = B3::of(&bytes);
    if moved_hash != *expect {
        match disk.rename_new(&aside, path) {
            Ok(()) => {
                remove_created_parents(disk, &kept_missing);
                return Outcome::Stale(Some(moved_hash));
            }
            Err(e) => {
                log(&format!(
                    "sync apply: {} changed during remove and could not be restored (kept as {}): {}",
                    crate::core::shown::path(path),
                    crate::core::shown::path(&aside),
                    crate::core::shown::err(&e)
                ));
                return Outcome::Stale(None);
            }
        }
    }
    if saved_for_first_sync || deletable(removal.keep, removal.blobs, path, &bytes) {
        if let Err(e) = disk.remove_file(&aside) {
            log(&format!(
                "sync apply: {} removed from path, kept as {} because cleanup failed: {}",
                crate::core::shown::path(path),
                crate::core::shown::path(&aside),
                crate::core::shown::err(&e)
            ));
        } else {
            remove_created_parents(disk, &kept_missing);
        }
    } else {
        log(&format!(
            "sync apply: {} isn't held: kept as {}",
            crate::core::shown::path(path),
            crate::core::shown::path(&aside)
        ));
    }
    removal.dropped.extend(store.drop_path(path));
    touched.push(path.to_string());
    Outcome::Done(None)
}

pub(super) fn deletable(
    keep: &Keep,
    blobs: &HashMap<String, git2::Oid>,
    path: &str,
    bytes: &[u8],
) -> bool {
    if bytes.len() as u64 > KEEP_MAX_DELETE || never_sync(path) || !keep.holds(path) {
        return false;
    }
    blobs.get(path).is_some_and(|blob| {
        git2::Oid::hash_object(git2::ObjectType::Blob, bytes).ok() == Some(*blob)
    })
}

fn prune_emptied(disk: &mut Disk, ops: &[ApplyOp], outcomes: &[Outcome]) {
    let mut dirs: Vec<String> = Vec::new();
    for (op, outcome) in ops.iter().zip(outcomes.iter()) {
        if !matches!(outcome, Outcome::Done(_)) {
            continue;
        }
        let rel = match op {
            ApplyOp::Remove { path, .. } => path.as_str(),
            ApplyOp::Rename { from, .. } => from.as_str(),
            ApplyOp::Write { .. } | ApplyOp::Copy { .. } => continue,
        };
        let mut dir = parent_of(rel);
        while !dir.is_empty() {
            dirs.push(dir.to_string());
            dir = parent_of(dir);
        }
    }
    dirs.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    dirs.dedup();
    for dir in &dirs {
        if !prunable(dir) {
            continue;
        }
        match disk.list(dir) {
            Ok(entries) if entries.is_empty() => {
                let _ = disk.remove_dir(dir);
            }
            _ => {}
        }
    }
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("")
}

fn prunable(dir: &str) -> bool {
    if dir.is_empty()
        || dir == MANUSCRIPT
        || dir == TRASH
        || dir == CODEX_DIR
        || dir == RESEARCH_DIR
    {
        return false;
    }
    dir.split('/').next() != Some(KALEM_DIR)
}
