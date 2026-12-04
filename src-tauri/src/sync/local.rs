use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
#[cfg(test)]
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

#[cfg(test)]
use kalem_sync_engine::local::Outcome;
use kalem_sync_engine::local::{
    ApplyOp, HistoryIo, Local, LocalError, LocalEvent, LocalOp, LocalReply,
};
use kalem_sync_engine::model::{Ident, Origin};

use crate::core::log;
#[cfg(test)]
use crate::core::project::Project;
use crate::core::project::syncapply::ScanCache;
use crate::core::project::{DiskHook, Shared};

#[must_use]
pub fn id_line_ident(path: &str, bytes: &[u8]) -> Option<Ident> {
    crate::core::project::syncapply::id_line(path, bytes).and_then(|id| Ident::parse(&id))
}

#[cfg(test)]
#[derive(Clone)]
pub struct ScanRecord {
    pub op: usize,
    pub at: u64,
    pub files: Vec<String>,
    pub complete: bool,
}

#[cfg(test)]
#[derive(Clone)]
pub struct BatchRecord {
    pub op: usize,
    pub at: u64,
    pub view: kalem_sync_engine::shared::BatchView,
    pub outcomes: Vec<Outcome>,
    pub before: BTreeMap<String, Option<Vec<u8>>>,
    pub entries: BTreeMap<String, (String, u64, String)>,
    pub keys_at: BTreeMap<String, std::collections::BTreeSet<String>>,
    pub paired_removes: std::collections::BTreeSet<(String, String)>,
    pub stamps: BTreeMap<String, (u64, String)>,
}

#[cfg(test)]
#[derive(Clone)]
pub struct DrainRecord {
    pub op: usize,
    pub changed: Vec<(String, Origin)>,
    pub hook_dead: bool,
}

#[cfg(test)]
pub struct LocalLog {
    pub op: usize,
    pub now: u64,
    pub scans: Vec<ScanRecord>,
    pub batches: Vec<BatchRecord>,
    pub drains: Vec<DrainRecord>,
}

#[cfg(test)]
pub type LocalLogHandle = Rc<RefCell<LocalLog>>;

#[cfg(test)]
#[must_use]
pub fn fresh_log() -> LocalLogHandle {
    Rc::new(RefCell::new(LocalLog {
        op: 0,
        now: 0,
        scans: Vec::new(),
        batches: Vec::new(),
        drains: Vec::new(),
    }))
}

pub type Waker = Arc<dyn Fn() + Send + Sync>;

struct HookQueue {
    events: Mutex<Vec<LocalEvent>>,
    waker: OnceLock<Waker>,
}

impl HookQueue {
    fn new(waker: Option<Waker>) -> Arc<Self> {
        let queue = Self {
            events: Mutex::new(Vec::new()),
            waker: OnceLock::new(),
        };
        if let Some(waker) = waker {
            let _ = queue.waker.set(waker);
        }
        Arc::new(queue)
    }
}

// adr:e4-2a-shared-handle
pub struct FolderLocal {
    pub(super) history: Option<super::store::HistorySegments>,
    shared: Arc<Shared>,
    queue: Arc<HookQueue>,
    hooks: (DiskHook, DiskHook),
    cache: ScanCache,
    last_view: Option<kalem_sync_engine::local::LocalView>,
    #[cfg(test)]
    recorder: Option<LocalLogHandle>,
    #[cfg(test)]
    apply_keys: BTreeMap<String, std::collections::BTreeSet<String>>,
    #[cfg(test)]
    paired_removes: std::collections::BTreeSet<(String, String)>,
}

impl FolderLocal {
    #[must_use]
    pub fn new(shared: Arc<Shared>) -> Self {
        let queue = HookQueue::new(None);
        let hooks = subscribe(&shared, &queue);
        Self {
            history: None,
            shared,
            queue,
            hooks,
            cache: ScanCache::default(),
            last_view: None,
            #[cfg(test)]
            recorder: None,
            #[cfg(test)]
            apply_keys: BTreeMap::new(),
            #[cfg(test)]
            paired_removes: std::collections::BTreeSet::new(),
        }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        let _ = self.queue.waker.set(waker);
    }

    #[cfg(test)]
    pub fn set_recorder(&mut self, recorder: LocalLogHandle) {
        self.recorder = Some(recorder);
    }

    pub fn save_stamp(&self) -> crate::core::model::SyncSaveStamp {
        self.shared.sync_save_stamp()
    }

    pub fn drain(&mut self) -> Vec<LocalEvent> {
        let Some(drained) = self
            .shared
            .with_live_disk_hooks(|| std::mem::take(&mut *lock(&self.queue.events)))
        else {
            let queue = HookQueue::new(self.queue.waker.get().cloned());
            self.hooks = subscribe(&self.shared, &queue);
            self.queue = queue;
            self.cache.clear();
            log("sync local: a disk hook died; re-subscribed with a fresh queue");
            #[cfg(test)]
            self.record_drain(&[], true);
            return vec![LocalEvent::HookDead];
        };
        if drained.is_empty() {
            return Vec::new();
        }
        for event in &drained {
            if let LocalEvent::Changed { path, .. } = event {
                self.cache.evict(path);
            }
        }
        log(&format!(
            "sync local: drained {} hook events",
            drained.len()
        ));
        #[cfg(test)]
        self.record_drain(&drained, false);
        drained
    }

    #[cfg(test)]
    fn record_drain(&self, drained: &[LocalEvent], hook_dead: bool) {
        let Some(recorder) = &self.recorder else {
            return;
        };
        let changed: Vec<(String, Origin)> = drained
            .iter()
            .filter_map(|event| match event {
                LocalEvent::Changed { path, by } => Some((path.clone(), *by)),
                LocalEvent::HookDead => None,
            })
            .collect();
        if changed.is_empty() && !hook_dead {
            return;
        }
        let mut log = recorder.borrow_mut();
        let op = log.op;
        log.drains.push(DrainRecord {
            op,
            changed,
            hook_dead,
        });
    }
}

impl Local for FolderLocal {
    #[cfg(test)]
    fn observe_apply(
        &mut self,
        ops: &[ApplyOp],
        owners: &[kalem_sync_engine::plan::types::OpOwners],
        paired_removes: std::collections::BTreeSet<(String, String)>,
    ) {
        use kalem_sync_engine::plan::types::OpOwners;

        self.apply_keys.clear();
        self.paired_removes = paired_removes;
        if self.recorder.is_none() {
            return;
        }
        for (op, owners) in ops.iter().zip(owners) {
            let OpOwners::File(keys) = owners else {
                continue;
            };
            let (source, target) = match op {
                ApplyOp::Rename { from, to, .. } => (from, Some(to)),
                ApplyOp::Write { path, .. } | ApplyOp::Remove { path, .. } => (path, None),
                ApplyOp::Copy { .. } => continue,
            };
            let at = self.apply_keys.entry(source.clone()).or_default();
            at.insert(keys.owner.as_str().to_owned());
            if let Some(displaced) = &keys.displaced {
                at.insert(displaced.as_str().to_owned());
            }
            if let Some(to) = target {
                self.apply_keys
                    .entry(to.clone())
                    .or_default()
                    .insert(keys.owner.as_str().to_owned());
            }
        }
    }

    fn exec(&mut self, op: &LocalOp) -> Result<LocalReply, LocalError> {
        if let Some(held) = self.shared.held_while_refused(op, self.last_view.as_ref()) {
            return held;
        }
        let reply = self.exec_unsettled(op);
        let reply = self.shared.settled(reply);
        if let Ok(LocalReply::Scanned(view)) = &reply {
            self.last_view = Some(view.clone());
        }
        reply
    }
}

impl FolderLocal {
    fn exec_unsettled(&mut self, op: &LocalOp) -> Result<LocalReply, LocalError> {
        match op {
            LocalOp::History(op) => Ok(match &self.history {
                Some(segments) => segments.exec(op),
                None if matches!(op, HistoryIo::Sweep(_)) => LocalReply::HistorySwept(true),
                None => LocalReply::HistorySaved(false),
            }),
            LocalOp::Scan { scope, opaque } => {
                let view = self.shared.sync_scan_cached(scope, opaque, &mut self.cache);
                #[cfg(test)]
                self.record_scan(&view);
                Ok(LocalReply::Scanned(view))
            }
            LocalOp::Read(paths) => {
                for path in paths {
                    self.cache.evict(path);
                }
                Ok(LocalReply::Read(self.shared.sync_read(paths)))
            }
            LocalOp::StageFirstSync {
                source,
                target,
                expect,
            } => Ok(LocalReply::FirstSyncStaged(
                self.shared.stage_first_sync(source, target, *expect),
            )),
            LocalOp::CleanFirstSync(files) => Ok(LocalReply::FirstSyncCleaned(
                files
                    .iter()
                    .map(|(path, hash)| self.shared.clean_first_sync_stage(path, *hash))
                    .collect(),
            )),
            LocalOp::Apply(batch) => {
                #[cfg(test)]
                let before = self.read_before(batch);
                for op in &batch.ops {
                    match op {
                        ApplyOp::Write { path, .. } | ApplyOp::Remove { path, .. } => {
                            self.cache.evict(path);
                        }
                        ApplyOp::Rename { from, to, .. } => {
                            self.cache.evict(from);
                            self.cache.evict(to);
                        }
                        ApplyOp::Copy { .. } => {}
                    }
                }
                let outcomes = self.shared.sync_apply(batch)?;
                #[cfg(test)]
                self.record_batch(batch, &outcomes, before);
                Ok(LocalReply::Applied(outcomes))
            }
        }
    }
}

#[cfg(test)]
impl FolderLocal {
    fn record_scan(&self, view: &kalem_sync_engine::local::LocalView) {
        let Some(recorder) = &self.recorder else {
            return;
        };
        let mut log = recorder.borrow_mut();
        let (op, now) = (log.op, log.now);
        log.scans.push(ScanRecord {
            op,
            at: now,
            files: view.files.keys().cloned().collect(),
            complete: view.complete,
        });
    }

    fn read_before(
        &self,
        batch: &kalem_sync_engine::local::ApplyBatch,
    ) -> BTreeMap<String, Option<Vec<u8>>> {
        if self.recorder.is_none() {
            return BTreeMap::new();
        }
        let view = kalem_sync_engine::shared::view_batch(batch);
        let mut paths: Vec<String> = view
            .removes
            .iter()
            .map(|(path, _, _)| path.clone())
            .chain(view.writes.iter().map(|(path, _, _)| path.clone()))
            .chain(view.renames.iter().map(|(from, _)| from.clone()))
            .collect();
        paths.sort();
        paths.dedup();
        self.shared
            .sync_read(&paths)
            .into_iter()
            .map(|file| (file.path, file.bytes.map(|body| body.bytes().to_vec())))
            .collect()
    }

    fn record_batch(
        &mut self,
        batch: &kalem_sync_engine::local::ApplyBatch,
        outcomes: &[Outcome],
        before: BTreeMap<String, Option<Vec<u8>>>,
    ) {
        let Some(recorder) = &self.recorder else {
            return;
        };
        let mut log = recorder.borrow_mut();
        let (op, now) = (log.op, log.now);
        log.batches.push(BatchRecord {
            op,
            at: now,
            view: kalem_sync_engine::shared::view_batch(batch),
            outcomes: outcomes.to_vec(),
            before,
            entries: BTreeMap::new(),
            keys_at: std::mem::take(&mut self.apply_keys),
            paired_removes: std::mem::take(&mut self.paired_removes),
            stamps: BTreeMap::new(),
        });
    }
}

fn subscribe(shared: &Shared, queue: &Arc<HookQueue>) -> (DiskHook, DiskHook) {
    let kalem = Arc::clone(queue);
    let external = Arc::clone(queue);
    let hooks: (DiskHook, DiskHook) = (
        Arc::new(move |paths| push(&kalem, paths, Origin::Kalem)),
        Arc::new(move |paths| push(&external, paths, Origin::Other)),
    );
    shared.disk_subscribe(hooks.0.clone(), hooks.1.clone());
    hooks
}

impl Drop for FolderLocal {
    fn drop(&mut self) {
        self.shared
            .disk_unsubscribe_if(&self.hooks.0, &self.hooks.1);
    }
}

fn push(queue: &HookQueue, paths: &[&str], by: Origin) {
    lock(&queue.events).extend(paths.iter().map(|&path| LocalEvent::Changed {
        path: path.to_owned(),
        by,
    }));
    if let Some(waker) = queue.waker.get() {
        waker();
    }
}

fn lock(queue: &Mutex<Vec<LocalEvent>>) -> MutexGuard<'_, Vec<LocalEvent>> {
    queue
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalem_sync_engine::local::{ApplyBatch, ApplyOp, Expect, Outcome, Scope};
    use kalem_sync_engine::model::B3;
    use kalem_sync_engine::remote::Body;
    use std::collections::BTreeMap;

    use crate::core::model::{BinderTree, NodeKind};

    fn one_scene() -> (tempfile::TempDir, Project, String, String) {
        let tmp = tempfile::tempdir().unwrap();
        let mut project = Project::create(tmp.path(), "Catatan").unwrap();
        let parent = project.binder_tree().unwrap().manuscript.id.clone();
        let created = project
            .node_create(&parent, NodeKind::Doc, "Perjalanan", None, None)
            .unwrap();
        let read = project.doc_read(&created.id).unwrap();
        project
            .doc_write(&created.id, "Hujan turun.\n", &read.hash)
            .unwrap();
        let tree = project.binder_tree().unwrap();
        let rel = node_path(&tree, &created.id).unwrap();
        (tmp, project, created.id, rel)
    }

    fn node_path(tree: &BinderTree, id: &str) -> Option<String> {
        fn find(node: &crate::core::model::BinderNode, id: &str) -> Option<String> {
            if node.id == id {
                return Some(node.path.clone());
            }
            node.children.iter().find_map(|child| find(child, id))
        }
        find(&tree.manuscript, id)
    }

    #[test]
    fn scan_matches_sync_scan_and_touched_reads_as_all() {
        let (_tmp, project, _id, _rel) = one_scene();
        let mut local = FolderLocal::new(project.shared());
        let opaque = BTreeMap::new();
        let direct = project.sync_scan(&Scope::All, &opaque);
        let via_local = local
            .exec(&LocalOp::Scan {
                scope: Scope::All,
                opaque: opaque.clone(),
            })
            .expect("a scan runs");
        assert!(
            via_local == LocalReply::Scanned(direct),
            "the folder scan equals sync_scan's view"
        );
        let touched = local
            .exec(&LocalOp::Scan {
                scope: Scope::Touched([String::from("manuscript/x.md")].into()),
                opaque,
            })
            .expect("a touched scan runs");
        assert!(touched == via_local, "a touched scope reads as all");
    }

    #[test]
    fn read_refuses_escaping_paths_and_reads_a_scene() {
        let (tmp, project, _id, rel) = one_scene();
        let mut local = FolderLocal::new(project.shared());
        let escaping = [
            "../outside.md",
            "/abs.md",
            "a\\b.md",
            "",
            "manuscript/../x.md",
        ];
        let reply = local
            .exec(&LocalOp::Read(
                escaping.into_iter().map(String::from).collect(),
            ))
            .expect("reads run");
        let LocalReply::Read(files) = reply else {
            panic!("a read answers reads");
        };
        assert!(
            files.iter().all(|file| file.bytes.is_none()),
            "every escaping path answers no bytes"
        );
        let reply = local
            .exec(&LocalOp::Read(vec![
                rel.clone(),
                String::from("manuscript/missing.md"),
            ]))
            .expect("reads run");
        let LocalReply::Read(files) = reply else {
            panic!("a read answers reads");
        };
        let disk = std::fs::read(tmp.path().join(&rel)).unwrap();
        assert!(
            files[0]
                .bytes
                .as_ref()
                .is_some_and(|body| body.bytes() == disk),
            "a scene reads its bytes"
        );
        assert!(files[1].bytes.is_none(), "a missing file answers no bytes");
    }

    #[test]
    fn apply_writes_through_quietly_with_fresh_expects() {
        let (tmp, project, _id, _rel) = one_scene();
        let mut local = FolderLocal::new(project.shared());
        let body = b"---\nid: b4ru1d01\ntitle: Baru\n---\nIsi.\n".to_vec();
        let batch = ApplyBatch {
            first_sync_prior: Default::default(),
            checkpoint: false,
            ops: vec![
                ApplyOp::Write {
                    path: String::from("manuscript/baru.md"),
                    bytes: Body::inline(body.clone()),
                    expect: Expect::Absent,
                },
                ApplyOp::Write {
                    path: String::from("manuscript/baru.md"),
                    bytes: Body::inline(b"other".to_vec()),
                    expect: Expect::Is(B3::of(b"not these bytes")),
                },
            ],
            opaque: BTreeMap::new(),
        };
        let reply = local.exec(&LocalOp::Apply(batch)).expect("a batch runs");
        let LocalReply::Applied(outcomes) = reply else {
            panic!("an apply answers outcomes");
        };
        assert!(
            outcomes
                == vec![
                    Outcome::Done(Some(B3::of(&body))),
                    Outcome::Stale(Some(B3::of(&body)))
                ],
            "the write lands and the wrong expect goes stale"
        );
        assert!(
            std::fs::read(tmp.path().join("manuscript/baru.md")).unwrap() == body,
            "the bytes are on disk"
        );
        let read = project.doc_read("b4ru1d01").unwrap();
        assert!(read.body == "Isi.\n", "the store kept in step");
        assert!(local.drain().is_empty(), "an apply tells neither hook");
    }

    #[test]
    fn a_command_reaches_the_queue_as_kalem() {
        let (_tmp, mut project, id, rel) = one_scene();
        let mut local = FolderLocal::new(project.shared());
        let read = project.doc_read(&id).unwrap();
        project.doc_write(&id, "Gerimis.\n", &read.hash).unwrap();
        let events = local.drain();
        assert!(
            events.contains(&LocalEvent::Changed {
                path: rel,
                by: Origin::Kalem,
            }),
            "a doc_write arrives as Kalem"
        );
    }

    #[test]
    fn an_external_write_reaches_the_queue_as_other() {
        let (tmp, project, _id, rel) = one_scene();
        let mut local = FolderLocal::new(project.shared());
        let abs = tmp.path().join(&rel);
        let text = std::fs::read_to_string(&abs)
            .unwrap()
            .replace("Hujan turun.", "Gerimis turun.");
        std::fs::write(&abs, &text).unwrap();
        project.handle_fs_events(std::slice::from_ref(&abs));
        let events = local.drain();
        assert!(
            events.contains(&LocalEvent::Changed {
                path: rel,
                by: Origin::Other,
            }),
            "another program's write arrives as Other"
        );
    }

    #[test]
    fn hook_dead_resubscribes_with_a_fresh_queue() {
        let (_tmp, mut project, id, rel) = one_scene();
        let mut local = FolderLocal::new(project.shared());
        project.disk_subscribe(
            Arc::new(|_| panic!("a scheduler bug must not fail the write")),
            Arc::new(|_| {}),
        );
        assert!(!project.disk_hooks_dead());
        let read = project.doc_read(&id).unwrap();
        project.doc_write(&id, "Mati.\n", &read.hash).unwrap();
        assert!(project.disk_hooks_dead(), "the panicking hook died");
        let events = local.drain();
        assert!(
            events == vec![LocalEvent::HookDead],
            "the drain after a dead hook is HookDead alone"
        );
        assert!(!project.disk_hooks_dead(), "the hooks live again");
        let read = project.doc_read(&id).unwrap();
        project.doc_write(&id, "Hidup.\n", &read.hash).unwrap();
        let events = local.drain();
        assert!(
            events.contains(&LocalEvent::Changed {
                path: rel,
                by: Origin::Kalem,
            }),
            "a later change is queued again"
        );
    }

    #[test]
    fn a_hook_event_wakes_the_worker_after_it_is_queued() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (tmp, mut project, id, rel) = one_scene();
        let mut local = FolderLocal::new(project.shared());
        let wakes = Arc::new(AtomicUsize::new(0));
        let queued_at_wake = Arc::new(AtomicUsize::new(0));
        let probe = Arc::downgrade(&local.queue);
        let (w, q) = (Arc::clone(&wakes), Arc::clone(&queued_at_wake));
        local.set_waker(Arc::new(move || {
            w.fetch_add(1, Ordering::SeqCst);
            if let Some(queue) = probe.upgrade() {
                q.store(lock(&queue.events).len(), Ordering::SeqCst);
            }
        }));
        let read = project.doc_read(&id).unwrap();
        project.doc_write(&id, "Gerimis.\n", &read.hash).unwrap();
        assert!(wakes.load(Ordering::SeqCst) >= 1, "a Kalem write wakes");
        assert!(
            queued_at_wake.load(Ordering::SeqCst) >= 1,
            "the change is queued before the wake"
        );
        assert!(!local.drain().is_empty());
        let before = wakes.load(Ordering::SeqCst);
        let abs = tmp.path().join(&rel);
        let text = std::fs::read_to_string(&abs)
            .unwrap()
            .replace("Gerimis.", "Gerimis turun.");
        std::fs::write(&abs, &text).unwrap();
        project.handle_fs_events(std::slice::from_ref(&abs));
        assert!(
            wakes.load(Ordering::SeqCst) > before,
            "another program's write wakes"
        );
        let _ = local.drain();
        project.disk_subscribe(
            Arc::new(|_| panic!("a scheduler bug must not fail the write")),
            Arc::new(|_| {}),
        );
        let read = project.doc_read(&id).unwrap();
        project.doc_write(&id, "Mati.\n", &read.hash).unwrap();
        assert!(local.drain() == vec![LocalEvent::HookDead]);
        let before = wakes.load(Ordering::SeqCst);
        let read = project.doc_read(&id).unwrap();
        project.doc_write(&id, "Hidup.\n", &read.hash).unwrap();
        assert!(
            wakes.load(Ordering::SeqCst) > before,
            "the re-subscribed hooks still wake"
        );
    }

    #[test]
    fn id_line_ident_adapts_core_s_line() {
        let some = id_line_ident(
            "manuscript/a.md",
            b"---\nid: ab12cd34\ntitle: A\n---\nIsi.\n",
        );
        assert!(
            some == Ident::parse("ab12cd34"),
            "a well-formed id line reads"
        );
        assert!(
            id_line_ident("manuscript/a.md", b"no frontmatter here\n").is_none(),
            "an id-less file reads none"
        );
    }

    #[test]
    fn a_dropped_folder_local_unhooks_only_its_own_hooks() {
        let (_tmp, mut project, id, rel) = one_scene();
        let older = FolderLocal::new(project.shared());
        let mut newer = FolderLocal::new(project.shared());
        drop(older);
        let read = project.doc_read(&id).unwrap();
        project.doc_write(&id, "Hujan reda.\n", &read.hash).unwrap();
        let events = newer.drain();
        assert!(
            events.iter().any(|event| matches!(
                event,
                LocalEvent::Changed { path, by: Origin::Kalem } if *path == rel
            )),
            "the newer folder local still hears the write: {} events",
            events.len()
        );
        let queue = Arc::downgrade(&newer.queue);
        drop(newer);
        assert!(
            queue.upgrade().is_none(),
            "the dropped folder local's hooks are gone"
        );
        let read = project.doc_read(&id).unwrap();
        project.doc_write(&id, "Hujan lagi.\n", &read.hash).unwrap();
        assert!(
            !project.disk_hooks_dead(),
            "with no folder local, the write runs unhooked"
        );
    }
}
