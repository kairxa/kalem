use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant, SystemTime};

use kalem_sync_engine::local::{LocalEntry, LocalView, Opaque, Scope};
use kalem_sync_engine::model::{B3, Ident, IdentOf, Key};
use kalem_sync_engine::paths::never_sync;

use crate::core::fs::Entry;
use crate::core::log;
use crate::core::project::conflicts;
use crate::core::project::format::{FOLDER_FILE, PROJECT_FILE};
use crate::core::project::ids;
use crate::core::project::reconcile::{parse_doc, parse_folder_file};
use crate::core::project::{Disk, Project, RENAME_HASH_MAX, Shared};
use crate::core::store::NodeData;

use super::{id_line, ident_of, in_scope};

const STASH_DIR: &str = ".kalem/kept/stash";

struct NodeSnap {
    doc: bool,
    folder_live: bool,
    id: String,
    front_id: Option<String>,
}

impl Shared {
    pub fn sync_scan(&self, scope: &Scope, opaque: &Opaque) -> LocalView {
        self.sync_scan_cached(scope, opaque, &mut ScanCache::default())
    }

    pub fn sync_scan_cached(
        &self,
        scope: &Scope,
        opaque: &Opaque,
        cache: &mut ScanCache,
    ) -> LocalView {
        let _ = scope;
        let closed = || {
            log("sync scan: the book is closed; nothing scanned");
            closed_view()
        };
        if !self.is_open() {
            return closed();
        }
        self.set_opaque(opaque.clone());
        let (events, reconciled, adopted) = {
            let mut guard = self.inner();
            #[cfg(test)]
            self.run_before_reconcile();
            if !self.is_open() {
                drop(guard);
                return closed();
            }
            let mut scanned = guard.rescan_and_diff_checked();
            if scanned.is_none() {
                scanned = guard.rescan_and_diff_checked();
            }
            let reconciled = scanned.is_some();
            let (mut events, adopted) = scanned.unwrap_or_default();
            guard.sync_codex(true);
            events.extend(guard.take_codex_events());
            (events, reconciled, adopted)
        };
        if self.is_open() {
            events.into_iter().for_each(|event| self.emit(event));
        }
        let (config_id, nodes) = self.scan_snapshot();
        let project_id = match Ident::parse(&config_id) {
            Some(_) => Some(config_id),
            None => {
                log("sync scan: the project file names no usable project id");
                None
            }
        };
        let case_insensitive = disk_folds_case(&self.inner().disk);
        let mut files = BTreeMap::new();
        let mut next: HashMap<String, Cached> = HashMap::new();
        let mut complete = true;
        if !reconciled {
            complete = false;
            log("sync scan: reconcile failed twice; holding every in-scope file");
        }
        let listed = self.listing(&mut complete);
        for (rel, entry) in listed {
            let read: Option<(u64, B3, Facts)> = if entry.size <= RENAME_HASH_MAX {
                let guard = self.inner();
                if conflicts::detect(&guard.disk, &rel).is_some() {
                    continue;
                }
                guard
                    .disk
                    .read(&rel)
                    .ok()
                    .map(|bytes| (bytes.len() as u64, B3::of(&bytes), Facts::of(&rel, &bytes)))
            } else {
                let (copy, pre) = {
                    let guard = self.inner();
                    (
                        conflicts::detect(&guard.disk, &rel).is_some(),
                        guard.disk.stat(&rel).ok().flatten(),
                    )
                };
                if copy {
                    continue;
                }
                if let Some(hit) = pre.as_ref().and_then(|pre| cache.hit(&rel, pre)) {
                    let out = (hit.size, hit.blake3, hit.facts.clone());
                    next.insert(rel.clone(), hit);
                    Some(out)
                } else {
                    let stat_at = cache.now();
                    self.read_unlocked(&rel).map(|(bytes, pre)| {
                        let (size, blake3, facts) =
                            (bytes.len() as u64, B3::of(&bytes), Facts::of(&rel, &bytes));
                        if let Some(modified) = pre.modified {
                            next.insert(
                                rel.clone(),
                                Cached {
                                    size,
                                    modified,
                                    stat_at,
                                    blake3,
                                    facts: facts.clone(),
                                },
                            );
                        }
                        (size, blake3, facts)
                    })
                }
            };
            if read.is_none() && !reconciled {
                files.insert(rel.clone(), held_entry(&rel, entry.size));
                continue;
            }
            let (size, blake3, facts) = match read {
                Some((size, blake3, facts)) => (size, Some(blake3), Some(facts)),
                None => (entry.size, None, None),
            };
            let ident = if reconciled {
                scan_ident(&nodes, &rel, facts.as_ref())
            } else {
                hold_ident(&rel, facts.as_ref())
            };
            files.insert(
                rel,
                LocalEntry {
                    size,
                    blake3,
                    ident,
                },
            );
        }
        cache.entries = next;
        let stashes = self.stash_list(&mut complete);
        LocalView {
            files,
            stashes,
            project_id,
            complete,
            case_insensitive,
            adopted,
        }
    }

    fn listing(&self, complete: &mut bool) -> Vec<(String, Entry)> {
        let mut listed: Vec<(String, Entry)> = Vec::new();
        let guard = self.inner();
        let mut stack = vec![String::new()];
        while let Some(dir) = stack.pop() {
            let entries = guard.disk.list(&dir);
            #[cfg(test)]
            self.run_between_listings(&dir);
            let entries = match entries {
                Ok(entries) => entries,
                Err(_) => {
                    *complete = false;
                    log(&format!("sync scan: cannot list {}", shown_dir(&dir)));
                    continue;
                }
            };
            for entry in entries {
                let rel = join(&dir, &entry.name);
                if never_sync(&rel) && !reported_despite_never_sync(&rel, entry.is_dir) {
                    continue;
                }
                if entry.is_dir {
                    stack.push(rel);
                    continue;
                }
                if entry.is_file {
                    listed.push((rel, entry));
                }
            }
        }
        listed
    }

    pub(crate) fn held_listing(&self) -> LocalView {
        let mut complete = true;
        let listed = self.listing(&mut complete);
        let files = {
            let guard = self.inner();
            listed
                .into_iter()
                .filter(|(rel, _)| conflicts::detect(&guard.disk, rel).is_none())
                .collect::<Vec<_>>()
        }
        .into_iter()
        .map(|(rel, entry)| {
            let held = held_entry(&rel, entry.size);
            (rel, held)
        })
        .collect();
        let (config_id, _) = self.scan_snapshot();
        LocalView {
            files,
            stashes: BTreeMap::new(),
            project_id: Ident::parse(&config_id).map(|_| config_id),
            complete: false,
            case_insensitive: disk_folds_case(&self.inner().disk),
            adopted: Vec::new(),
        }
    }

    fn scan_snapshot(&self) -> (String, HashMap<String, NodeSnap>) {
        let guard = self.inner();
        let nodes = guard
            .store
            .nodes
            .values()
            .map(|node| {
                let (doc, folder_live) = match &node.data {
                    NodeData::Doc(_) => (true, false),
                    NodeData::Folder { synthetic, .. } => (false, !synthetic),
                };
                (
                    node.path.clone(),
                    NodeSnap {
                        doc,
                        folder_live,
                        id: node.id.clone(),
                        front_id: node.front().id.clone(),
                    },
                )
            })
            .collect();
        (guard.config.id.clone(), nodes)
    }

    fn stash_list(&self, complete: &mut bool) -> BTreeMap<Key, B3> {
        let mut stashes = BTreeMap::new();
        let present = { self.inner().disk.stat(STASH_DIR) };
        match present {
            Ok(None) => return stashes,
            Ok(Some(_)) => {}
            Err(_) => {
                *complete = false;
                log(&format!("sync scan: cannot list {STASH_DIR}"));
                return stashes;
            }
        }
        let entries = { self.inner().disk.list(STASH_DIR) };
        let entries = match entries {
            Ok(entries) => entries,
            Err(_) => {
                *complete = false;
                log(&format!("sync scan: cannot list {STASH_DIR}"));
                return stashes;
            }
        };
        for entry in entries {
            if !entry.is_file {
                continue;
            }
            let Some(key) = Key::parse(&format!("f/{}", entry.name)) else {
                continue;
            };
            let rel = join(STASH_DIR, &entry.name);
            let bytes = {
                let guard = self.inner();
                guard.disk.read(&rel)
            };
            match bytes {
                Ok(bytes) => {
                    stashes.insert(key, B3::of(&bytes));
                }
                Err(_) => {
                    *complete = false;
                    log(&format!("sync scan: cannot read a stash in {STASH_DIR}"));
                }
            }
        }
        stashes
    }
}

impl Shared {
    pub(super) fn read_unlocked(&self, rel: &str) -> Option<(Vec<u8>, Entry)> {
        for _ in 0..2 {
            let since = Instant::now();
            let (fs, abs, pre) = {
                let guard = self.inner();
                let pre = guard.disk.stat(rel).ok().flatten()?;
                if !pre.is_file {
                    return None;
                }
                (
                    guard.disk.fs.clone(),
                    guard.disk.checked_abs(rel).ok()?,
                    pre,
                )
            };
            let Ok(bytes) = fs.read(&abs) else {
                continue;
            };
            let guard = self.inner();
            let held = guard.disk.stat(rel).ok().flatten().is_some_and(|post| {
                post.is_file && post.size == pre.size && post.modified == pre.modified
            }) && bytes.len() as u64 == pre.size
                && !guard.disk.writes.written_since(&abs, since);
            if held {
                return Some((bytes, pre));
            }
        }
        None
    }
}

impl Project {
    pub fn sync_scan(&self, scope: &Scope, opaque: &Opaque) -> LocalView {
        self.shared.sync_scan(scope, opaque)
    }
}

fn reported_despite_never_sync(rel: &str, is_dir: bool) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if !(name.contains(".sync-conflict-") || name.contains("conflicted copy")) {
        return false;
    }
    if rel.split('/').any(|segment| segment == ".git") {
        return false;
    }
    let mut segments = rel.split('/');
    if segments.next() == Some(".kalem")
        && let Some(second) = segments.next()
        && matches!(
            second,
            "local" | "cache" | "conflicts" | "recovery" | "kept"
        )
    {
        return false;
    }
    if name.ends_with(".kalem-tmp") || name.ends_with(".kra-autosave.kra") || name.ends_with('~') {
        return false;
    }
    is_dir || in_scope(rel)
}

pub(super) fn disk_folds_case(disk: &Disk) -> bool {
    let flipped = PROJECT_FILE.to_ascii_uppercase();
    disk.stat(&flipped).ok().flatten().is_some()
}

fn scan_ident(nodes: &HashMap<String, NodeSnap>, path: &str, facts: Option<&Facts>) -> IdentOf {
    if !in_scope(path) {
        return IdentOf::Out;
    }
    match facts {
        None => IdentOf::Unparseable {
            ident: kept_id(nodes, path),
        },
        Some(facts) => {
            if !facts.parses && node_for(nodes, path).is_some() {
                return IdentOf::Unparseable {
                    ident: kept_id(nodes, path),
                };
            }
            match facts.ident.clone() {
                IdentOf::Id(x) => {
                    if node_for(nodes, path).is_some_and(|node| node.id == x.as_str()) {
                        IdentOf::Id(x)
                    } else {
                        IdentOf::Unparseable { ident: Some(x) }
                    }
                }
                other => other,
            }
        }
    }
}

fn hold_ident(path: &str, facts: Option<&Facts>) -> IdentOf {
    if !in_scope(path) {
        return IdentOf::Out;
    }
    IdentOf::Unparseable {
        ident: facts.and_then(|facts| facts.line.clone()),
    }
}

pub(crate) fn closed_view() -> LocalView {
    LocalView {
        files: BTreeMap::new(),
        stashes: BTreeMap::new(),
        project_id: None,
        complete: false,
        case_insensitive: false,
        adopted: Vec::new(),
    }
}

pub(super) fn held_entry(path: &str, size: u64) -> LocalEntry {
    LocalEntry {
        size,
        blake3: None,
        ident: hold_ident(path, None),
    }
}

pub(crate) fn withhold(view: LocalView) -> LocalView {
    LocalView {
        files: view
            .files
            .into_iter()
            .map(|(rel, entry)| {
                let held = held_entry(&rel, entry.size);
                (rel, held)
            })
            .collect(),
        stashes: view.stashes,
        project_id: view.project_id,
        complete: false,
        case_insensitive: view.case_insensitive,
        adopted: Vec::new(),
    }
}

#[derive(Clone)]
pub(crate) struct Facts {
    parses: bool,
    ident: IdentOf,
    line: Option<Ident>,
}

impl Facts {
    fn of(path: &str, bytes: &[u8]) -> Self {
        Self {
            parses: parses(path, bytes),
            ident: ident_of(path, bytes),
            line: id_line(path, bytes).and_then(|line| Ident::parse(&line)),
        }
    }
}

const RACY: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct ScanCache {
    entries: HashMap<String, Cached>,
    #[cfg(test)]
    pub(crate) clock: Option<std::sync::Arc<dyn Fn() -> SystemTime + Send + Sync>>,
}

#[derive(Clone)]
struct Cached {
    size: u64,
    modified: SystemTime,
    stat_at: SystemTime,
    blake3: B3,
    facts: Facts,
}

impl ScanCache {
    fn hit(&self, rel: &str, pre: &Entry) -> Option<Cached> {
        let cached = self.entries.get(rel)?;
        (pre.is_file
            && pre.size == cached.size
            && pre.modified == Some(cached.modified)
            && outside_racy(cached.modified, cached.stat_at))
        .then(|| cached.clone())
    }

    fn now(&self) -> SystemTime {
        #[cfg(test)]
        if let Some(clock) = &self.clock {
            return clock();
        }
        SystemTime::now()
    }

    pub fn evict(&mut self, path: &str) {
        let under = format!("{path}/");
        self.entries
            .retain(|rel, _| rel != path && !rel.starts_with(&under));
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

impl Shared {
    #[cfg(test)]
    fn run_before_reconcile(&self) {
        let hook = self
            .before_reconcile
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(hook) = hook {
            hook(self);
        }
    }

    #[cfg(test)]
    fn run_between_listings(&self, dir: &str) {
        let hook = self
            .between_listings
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(hook) = hook {
            hook(dir);
        }
    }
}

fn outside_racy(modified: SystemTime, stat_at: SystemTime) -> bool {
    modified
        .checked_add(RACY)
        .is_some_and(|safe| safe < stat_at)
}

#[cfg(test)]
#[test]
fn an_mtime_at_the_end_of_time_is_never_trusted_and_never_panics() {
    use std::time::Duration;
    let now = SystemTime::now();
    assert!(outside_racy(now - Duration::from_secs(4), now));
    assert!(!outside_racy(now - Duration::from_secs(2), now));
    let mut end = SystemTime::UNIX_EPOCH;
    for bit in (0..u64::BITS).rev() {
        if let Some(t) = end.checked_add(Duration::from_secs(1 << bit)) {
            end = t;
        }
    }
    assert!(end.checked_add(RACY).is_none());
    assert!(!outside_racy(end, end));
}

fn parses(path: &str, bytes: &[u8]) -> bool {
    if is_folder_file(path) {
        parse_folder_file(bytes).is_ok()
    } else {
        parse_doc(bytes).is_ok()
    }
}

fn node_for<'a>(nodes: &'a HashMap<String, NodeSnap>, path: &str) -> Option<&'a NodeSnap> {
    if is_folder_file(path) {
        let dir = path.rfind('/').map_or("", |i| &path[..i]);
        nodes.get(dir).filter(|node| node.folder_live)
    } else {
        nodes.get(path).filter(|node| node.doc)
    }
}

fn kept_id(nodes: &HashMap<String, NodeSnap>, path: &str) -> Option<Ident> {
    node_for(nodes, path)
        .and_then(|node| node.front_id.clone())
        .filter(|id| ids::is_valid(id))
        .and_then(|id| Ident::parse(&id))
}

fn is_folder_file(path: &str) -> bool {
    path.rsplit('/').next().unwrap_or(path) == FOLDER_FILE
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

fn shown_dir(dir: &str) -> String {
    if dir.is_empty() {
        "(the project root)".to_owned()
    } else {
        crate::core::shown::path(dir)
    }
}
