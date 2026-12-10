use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, FixedOffset};
use git2::Oid;

use super::conflicts::safe_path;
use super::format::{CONFLICTS_DIR, PROJECT_FILE, RECOVERY_DIR};
use super::syncroot::{self, EnvFn};
use super::{Inner, Project, frontmatter};
use crate::core::diff::diff;
use crate::core::git::{NewVersion, Store, Where};
use crate::core::model::{
    CheckpointReason, Committed, Counts, CountsDelta, Diff, DiffGranularity, DocChange,
    HistoryStatus, HistoryTrouble, NodeKind, RestoreResult, StatsSeries, Version, VersionDoc,
    VersionKind,
};
use crate::core::stats::{self, Clock, STATS_DIR};
use crate::core::store::{DocStore, NodeData};
use crate::core::watch::{CoreEvent, EventSink};
use crate::core::{Error, Result, log};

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

const MAINTAIN_EVERY: Duration = Duration::from_secs(10 * 60);

pub(super) enum Slot {
    Off(String),
    On(Box<Store>),
}

impl Slot {
    fn on(&mut self) -> Result<&mut Store> {
        match self {
            Slot::On(s) => Ok(s),
            Slot::Off(_) => Err(Error::Io {
                path: PathBuf::new(),
                source: std::io::Error::other("history is not available"),
            }),
        }
    }
}

#[derive(Debug, Default)]
struct Track {
    seen: u64,
    committed: u64,
    dirty: bool,
    last_change: Option<DateTime<FixedOffset>>,
    since: Option<DateTime<FixedOffset>>,
}

impl Track {
    fn observe(&mut self, stamp: u64, now: DateTime<FixedOffset>) {
        if stamp != self.seen {
            self.seen = stamp;
            self.last_change = Some(now);
            self.since.get_or_insert(now);
        }
    }

    fn pending(&self, stamp: u64) -> bool {
        self.dirty || stamp != self.committed
    }

    fn committed(&mut self, at_start: u64, now_gen: u64, now: DateTime<FixedOffset>) {
        self.committed = at_start;
        self.dirty = false;
        self.since = (now_gen != at_start).then_some(now);
    }
}

pub struct Shared {
    pub(super) inner: Arc<Mutex<Inner>>,
    pub(super) settler: super::settle::Settler,
    store: Mutex<Slot>,
    track: Mutex<Track>,
    changes: Arc<AtomicU64>,
    clock: Mutex<Clock>,
    device: Mutex<Option<String>>,
    sink: Mutex<Option<EventSink>>,
    timers: Mutex<(Duration, Duration)>,
    alive: Arc<AtomicBool>,
    failed: Mutex<Option<(String, HistoryTrouble)>>,
    held: Mutex<Held>,
    pub(super) token_lock: Mutex<super::storyboard::prune::PendingRoughTokens>,
    #[cfg(test)]
    pub(crate) hook: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    // adr:e4-2a-shared-handle
    pub(super) waiters: std::sync::atomic::AtomicUsize,
    #[cfg(all(test, feature = "sync"))]
    pub(crate) between_ops: Mutex<Option<BetweenOps>>,
    #[cfg(all(test, feature = "sync"))]
    pub(crate) between_listings: Mutex<Option<BetweenListings>>,
    #[cfg(all(test, feature = "sync"))]
    pub(crate) before_reconcile: Mutex<Option<BeforeReconcile>>,
}

#[cfg(all(test, feature = "sync"))]
pub(crate) type BeforeReconcile = Arc<dyn Fn(&Shared) + Send + Sync>;

#[cfg(all(test, feature = "sync"))]
pub(crate) type BetweenOps = Arc<dyn Fn(usize) + Send + Sync>;

#[cfg(all(test, feature = "sync"))]
pub(crate) type BetweenListings = Arc<dyn Fn(&str) + Send + Sync>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub const STORE_ERROR: &str = "the history could not be read or written";
pub const NO_VERSION: &str = "that version";

#[derive(Default)]
struct Held {
    streak: u32,
    until: Option<DateTime<FixedOffset>>,
}

const HELD_BACKOFF_MAX_SECS: i64 = 60;

impl Held {
    fn note(&mut self, held: bool, now: DateTime<FixedOffset>) {
        if !held {
            *self = Held::default();
            return;
        }
        self.streak = self.streak.saturating_add(1);
        let secs = 1i64
            .checked_shl(self.streak.min(6))
            .unwrap_or(HELD_BACKOFF_MAX_SECS)
            .min(HELD_BACKOFF_MAX_SECS);
        self.until = Some(now + chrono::Duration::seconds(secs));
    }

    fn waits(&self, now: DateTime<FixedOffset>) -> bool {
        self.until.is_some_and(|until| now < until)
    }
}

pub(super) fn git_err(e: git2::Error) -> Error {
    log(&format!("history store: {}", crate::core::git::kind_of(&e)));
    Error::Io {
        path: PathBuf::new(),
        source: std::io::Error::other(STORE_ERROR),
    }
}

fn parse_version(v: &str) -> Result<Oid> {
    Oid::from_str(v).map_err(|_| Error::NotFound(NO_VERSION.into()))
}

fn delta(now: Counts, before: Counts) -> CountsDelta {
    let d = |a: u32, b: u32| {
        (i64::from(a) - i64::from(b)).clamp(i32::MIN.into(), i32::MAX.into()) as i32
    };
    CountsDelta {
        words: d(now.words, before.words),
        chars: d(now.chars, before.chars),
    }
}

fn version_of(store: &mut Store, id: Oid) -> Result<Version> {
    let info = store.info(id).map_err(git_err)?;
    let before = match info.parent {
        Some(p) => store.info(p).map_err(git_err)?.counts,
        None => Counts::default(),
    };
    Ok(Version {
        id: id.to_string(),
        kind: info.kind,
        reason: info.reason,
        title: info.title,
        at: info.at,
        counts: info.counts,
        delta: delta(info.counts, before),
        files: info.files,
        device: info.device,
        absent: false,
        origin: info.origin,
    })
}

pub(super) fn binder_docs(store: &DocStore) -> Vec<String> {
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

pub(super) fn all_docs(store: &DocStore) -> Vec<String> {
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

impl Shared {
    pub(super) fn new(
        inner: Arc<Mutex<Inner>>,
        changes: Arc<AtomicU64>,
        clock: Clock,
        alive: Arc<AtomicBool>,
        settler: super::settle::Settler,
    ) -> Shared {
        Shared {
            inner,
            settler,
            store: Mutex::new(Slot::Off("history is not set up".into())),
            track: Mutex::new(Track::default()),
            changes,
            clock: Mutex::new(clock),
            device: Mutex::new(None),
            sink: Mutex::new(None),
            timers: Mutex::new((HistoryConfig::IDLE, HistoryConfig::INTERVAL)),
            alive,
            failed: Mutex::new(None),
            held: Mutex::new(Held::default()),
            token_lock: Mutex::new(super::storyboard::prune::PendingRoughTokens::default()),
            #[cfg(test)]
            hook: Mutex::new(None),
            waiters: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(all(test, feature = "sync"))]
            between_ops: Mutex::new(None),
            #[cfg(all(test, feature = "sync"))]
            between_listings: Mutex::new(None),
            #[cfg(all(test, feature = "sync"))]
            before_reconcile: Mutex::new(None),
        }
    }

    #[cfg(feature = "sync")]
    pub(crate) fn is_open(&self) -> bool {
        self.alive.load(std::sync::atomic::Ordering::SeqCst)
    }

    #[cfg(feature = "sync")]
    pub fn history_on(&self) -> bool {
        matches!(*self.store(), Slot::On(_))
    }

    #[cfg(all(test, feature = "sync"))]
    pub(crate) fn clear_open_for_test(&self) {
        self.alive.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    #[cfg(feature = "sync")]
    pub(super) fn yield_to_waiters(&self) {
        let start = std::time::Instant::now();
        while self.waiters.load(std::sync::atomic::Ordering::SeqCst) > 0 {
            if start.elapsed() > std::time::Duration::from_millis(200) {
                crate::core::log("sync apply: writers still waiting after 200 ms; going on");
                return;
            }
            std::thread::yield_now();
        }
    }

    pub(super) fn inner(&self) -> MutexGuard<'_, Inner> {
        super::lock(&self.inner)
    }

    pub(super) fn store(&self) -> MutexGuard<'_, Slot> {
        lock(&self.store)
    }

    #[cfg(all(test, feature = "sync"))]
    pub(crate) fn history_lock_is_held(&self) -> bool {
        matches!(
            self.store.try_lock(),
            Err(std::sync::TryLockError::WouldBlock)
        )
    }

    pub(super) fn set_sink(&self, sink: EventSink) {
        *lock(&self.sink) = Some(sink);
    }

    pub(super) fn set_clock(&self, clock: Clock) {
        *lock(&self.clock) = clock;
    }

    pub(super) fn set_device(&self, device: &str) {
        *lock(&self.device) = Some(device.to_string());
    }

    pub(super) fn now(&self) -> DateTime<FixedOffset> {
        let clock = lock(&self.clock).clone();
        clock()
    }

    pub(super) fn emit_codex(&self) {
        let events = {
            let mut g = self.inner();
            g.sync_codex(true);
            g.take_codex_events()
        };
        events.into_iter().for_each(|e| self.emit(e));
    }

    pub(super) fn emit(&self, event: CoreEvent) {
        let sink = lock(&self.sink).clone();
        if let Some(sink) = sink {
            sink(event);
        }
    }

    fn configure(self: &Arc<Self>, cfg: HistoryConfig) {
        let (fs, root, id) = {
            let g = self.inner();
            (g.disk.fs.clone(), g.disk.root.clone(), g.config.id.clone())
        };
        let synced = || {
            let found = syncroot::detect(
                fs.as_ref(),
                &root,
                cfg.env.as_ref(),
                &cfg.onedrive_roots,
                cfg.windows,
            );
            if let Some(r) = &found {
                log(&format!(
                    "project is in a synced folder ({}): history kept per device",
                    r.display()
                ));
            }
            found.is_some()
        };
        let where_ = Where {
            fs: fs.clone(),
            root: &root,
            project_id: &id,
            repos_root: &cfg.repos_root,
        };
        let slot = match Store::open(&where_, synced) {
            Ok(store) => {
                let now = self.now();
                let stamp = self.changes.load(Ordering::SeqCst);
                let mut t = lock(&self.track);
                *t = Track {
                    seen: stamp,
                    committed: stamp,
                    ..Track::default()
                };
                match store.dirty() {
                    Ok(true) => {
                        t.dirty = true;
                        t.last_change = Some(now);
                        t.since = Some(now);
                    }
                    Ok(false) => {}
                    Err(e) => log(&format!(
                        "history status unknown: {}",
                        crate::core::git::kind_of(&e)
                    )),
                }
                Slot::On(Box::new(store))
            }
            Err(e) => {
                log(&format!(
                    "history not available: {}",
                    crate::core::git::kind_of(&e)
                ));
                Slot::Off(STORE_ERROR.to_string())
            }
        };
        *self.store() = slot;
        *lock(&self.timers) = (cfg.idle, cfg.interval);
        if cfg.worker {
            let me = self.clone();
            let period = Duration::from_secs(1)
                .min(cfg.idle / 2)
                .max(Duration::from_millis(100));
            std::thread::spawn(move || {
                let mut next_pack = std::time::Instant::now() + Duration::from_secs(30);
                while me.alive.load(Ordering::SeqCst) {
                    std::thread::sleep(period);
                    if let Err(e) = me.tick() {
                        log(&format!("checkpoint failed: {e}"));
                    }
                    if std::time::Instant::now() >= next_pack {
                        next_pack = std::time::Instant::now() + MAINTAIN_EVERY;
                        me.maintain();
                    }
                }
            });
        }
    }

    pub fn tick(&self) -> Result<Option<Version>> {
        if !self.alive.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let now = self.now();
        let stamp = self.changes.load(Ordering::SeqCst);
        let (idle, interval) = *lock(&self.timers);
        let reason = {
            let mut t = lock(&self.track);
            t.observe(stamp, now);
            let due = |at: Option<DateTime<FixedOffset>>, after: Duration| {
                at.is_some_and(|at| (now - at).to_std().is_ok_and(|d| d >= after))
            };
            if !t.pending(stamp) {
                None
            } else if due(t.last_change, idle) {
                Some(CheckpointReason::Idle)
            } else if due(t.since, interval) {
                Some(CheckpointReason::Interval)
            } else {
                None
            }
        };
        let Some(reason) = reason else {
            return Ok(None);
        };
        if lock(&self.held).waits(now) {
            return Ok(None);
        }
        let mut slot = self.store();
        if matches!(*slot, Slot::Off(_)) || !self.alive.load(Ordering::SeqCst) {
            return Ok(None);
        }
        self.checkpoint_locked(&mut slot, reason)
    }

    pub(super) fn close_checkpoint(&self) {
        let mut slot = self.store();
        if matches!(*slot, Slot::Off(_)) {
            return;
        }
        #[cfg(all(test, feature = "sync"))]
        crate::sync::command_timing_tests::at_phase(
            crate::sync::command_timing_tests::Phase::Close,
        );
        if let Err(e) = self.checkpoint_locked(&mut slot, CheckpointReason::Close) {
            log(&format!("close checkpoint failed: {e}"));
        }
    }

    pub fn maintain(&self) {
        let mut slot = self.store();
        if !self.alive.load(Ordering::SeqCst) {
            return;
        }
        if let Slot::On(store) = &mut *slot
            && let Err(e) = store.pack_if_needed()
        {
            log(&format!(
                "history store not packed: {}",
                crate::core::git::kind_of(&e)
            ));
        }
    }

    #[cfg(feature = "sync")]
    pub(crate) fn checkpoint_repository(&self) -> Option<String> {
        self.store().on().ok()?.repository_id.clone()
    }

    #[cfg(feature = "sync")]
    pub(crate) fn checkpoint_git_dir(&self) -> Option<PathBuf> {
        self.store().on().ok().map(|store| store.git_dir.clone())
    }

    #[cfg(feature = "sync")]
    pub(crate) fn install_checkpoint<E>(
        &self,
        repository: &str,
        unavailable: E,
        prepare: impl FnOnce(
            Option<Oid>,
        )
            -> std::result::Result<crate::core::git::checkpoint::CheckpointContext, E>,
    ) -> std::result::Result<(), E> {
        let mut slot = self.store();
        let Ok(store) = slot.on() else {
            return Err(unavailable);
        };
        if !self.is_open() || store.repository_id.as_deref() != Some(repository) {
            return Err(unavailable);
        }
        store.set_checkpoint(None);
        let context = prepare(store.head())?;
        store.set_checkpoint(Some(context));
        Ok(())
    }

    #[cfg(feature = "sync")]
    pub(crate) fn clear_checkpoint(&self) -> Option<String> {
        let mut slot = self.store();
        let store = slot.on().ok()?;
        #[cfg(test)]
        crate::sync::command_timing_tests::at_phase(crate::sync::command_timing_tests::Phase::Off);
        store.set_checkpoint(None);
        store.head().map(|oid| oid.to_string())
    }

    pub(super) fn checkpoint_locked(
        &self,
        slot: &mut Slot,
        reason: CheckpointReason,
    ) -> Result<Option<Version>> {
        self.inner().flush_past_rows();
        self.commit_locked(slot, VersionKind::Checkpoint, Some(reason), None, false)
    }

    pub(super) fn checkpoint_if_on(
        &self,
        slot: &mut Slot,
        reason: CheckpointReason,
    ) -> Result<Option<Version>> {
        match slot {
            Slot::Off(_) => Ok(None),
            Slot::On(_) => self.checkpoint_locked(slot, reason),
        }
    }

    pub(super) fn commit_if_on(
        &self,
        slot: &mut Slot,
        kind: VersionKind,
        title: Option<&str>,
    ) -> Result<Option<Version>> {
        match slot {
            Slot::Off(_) => Ok(None),
            Slot::On(_) => self.commit_locked(slot, kind, None, title, false),
        }
    }

    pub(super) fn commit_locked(
        &self,
        slot: &mut Slot,
        kind: VersionKind,
        reason: Option<CheckpointReason>,
        title: Option<&str>,
        always: bool,
    ) -> Result<Option<Version>> {
        self.commit_with(slot, kind, reason, title, None, always)
    }

    pub(super) fn commit_with(
        &self,
        slot: &mut Slot,
        kind: VersionKind,
        reason: Option<CheckpointReason>,
        title: Option<&str>,
        origin: Option<&str>,
        always: bool,
    ) -> Result<Option<Version>> {
        let store = slot.on()?;
        #[cfg(test)]
        if let Some(hook) = lock(&self.hook).clone() {
            hook();
        }
        let stamp = self.changes.load(Ordering::SeqCst);
        let now = self.now();
        let device = lock(&self.device).clone();
        let parent_tree = match store.head() {
            Some(h) => Some(store.tree_of(h).map_err(git_err)?),
            None => None,
        };
        let inner = self.inner();
        store.masked = inner.disk.kalem_sync;
        let captures_settled = inner.disk.syncs_through_kalem();
        let refused = captures_settled && self.flush_refused();
        #[cfg(feature = "sync")]
        let local_origin = inner.disk.kalem_sync.then_some(inner.disk.local_origin);
        drop(inner);
        let version = NewVersion {
            kind,
            reason,
            title,
            device: device.as_deref(),
            origin,
            time: now,
            always,
        };
        let settle_outcome = std::cell::RefCell::new(None::<super::settle::Settle>);
        let made = if refused {
            settle_outcome.replace(Some(super::settle::Settle::Refused));
            Err(crate::core::git::not_durable_yet())
        } else {
            store.commit_version(
                &version,
                #[cfg(feature = "sync")]
                local_origin,
                &|| {
                    if !captures_settled {
                        return true;
                    }
                    let out = self.settle();
                    let ok = out == super::settle::Settle::Settled;
                    settle_outcome.replace(Some(out));
                    ok
                },
            )
        };
        let outcome = settle_outcome.into_inner();
        let unsettled = matches!(
            outcome,
            Some(super::settle::Settle::NotNow(_) | super::settle::Settle::Refused)
        );
        lock(&self.held).note(unsettled, now);
        let trouble = match (&made, outcome) {
            (Ok(_), _) => None,
            (Err(_), Some(super::settle::Settle::Refused)) => Some(HistoryTrouble::SyncPaused),
            (
                Err(_),
                Some(super::settle::Settle::NotNow(super::settle::NotNowReason::FolderUnopenable(
                    folder,
                ))),
            ) => Some(HistoryTrouble::FolderUnopenable { folder }),
            (Err(_), _) => Some(HistoryTrouble::Store),
        };
        *lock(&self.failed) = trouble.map(|kind| (STORE_ERROR.to_string(), kind));
        let made = made.map_err(git_err)?;
        lock(&self.track).committed(stamp, self.changes.load(Ordering::SeqCst), now);
        let Some(id) = made else {
            return Ok(None);
        };
        let version = version_of(store, id)?;
        let tree = store.tree_of(id).map_err(git_err)?;
        let docs = store.changed_docs(parent_tree, tree).map_err(git_err)?;
        self.emit(CoreEvent::Committed(Committed {
            version: version.clone(),
            docs,
        }));
        #[cfg(feature = "sync")]
        store.wake_checkpoint_worker();
        Ok(Some(version))
    }

    pub fn history_status(&self) -> Result<HistoryStatus> {
        let mut slot = self.store();
        let stamp = self.changes.load(Ordering::SeqCst);
        Ok(match &mut *slot {
            Slot::Off(m) => HistoryStatus {
                enabled: false,
                location: None,
                git_dir: None,
                pending: false,
                last: None,
                error: Some(m.clone()),
                trouble: None,
            },
            Slot::On(store) => {
                let last = match store.head() {
                    Some(h) => Some(version_of(store, h)?),
                    None => None,
                };
                let captures_settled = self.inner().disk.syncs_through_kalem();
                let failed = lock(&self.failed).clone();
                let trouble = if captures_settled && self.flush_refused() {
                    Some(HistoryTrouble::SyncPaused)
                } else {
                    failed.as_ref().map(|(_, kind)| kind.clone())
                };
                HistoryStatus {
                    enabled: true,
                    location: Some(store.location),
                    git_dir: Some(store.git_dir.to_string_lossy().into_owned()),
                    pending: lock(&self.track).pending(stamp),
                    last,
                    error: failed.map(|(message, _)| message),
                    trouble,
                }
            }
        })
    }

    pub fn flush(&self) -> Result<()> {
        if !self.alive.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.inner().flush_stats_live();
        let mut slot = self.store();
        if matches!(*slot, Slot::Off(_)) || !self.alive.load(Ordering::SeqCst) {
            return Ok(());
        }
        let _ = self.checkpoint_locked(&mut slot, CheckpointReason::Blur)?;
        Ok(())
    }

    pub fn history_checkpoint(&self, reason: CheckpointReason) -> Result<Option<Version>> {
        let mut slot = self.store();
        self.checkpoint_locked(&mut slot, reason)
    }

    #[cfg(feature = "sync")]
    pub(crate) fn history_restart_checkpoint(&self) -> Result<Version> {
        let mut slot = self.store();
        self.inner().flush_past_rows();
        self.commit_locked(
            &mut slot,
            VersionKind::Checkpoint,
            Some(CheckpointReason::Manual),
            None,
            true,
        )?
        .ok_or_else(|| Error::Invalid("could not save a History checkpoint".into()))
    }

    pub fn history_snapshot(&self, title: Option<&str>) -> Result<Version> {
        let title = title.map(str::trim).filter(|t| !t.is_empty());
        let mut slot = self.store();
        self.inner().flush_past_rows();
        let version = self
            .commit_locked(&mut slot, VersionKind::Snapshot, None, title, true)?
            .expect("a snapshot is always made");
        let store = slot.on()?;
        let id = parse_version(&version.id)?;
        let device = lock(&self.device).clone();
        let time = store.info(id).map_err(git_err)?.time;
        store
            .tag_snapshot(id, title, time, device.as_deref())
            .map_err(git_err)?;
        Ok(version)
    }

    pub fn history_list(&self, id: Option<&str>) -> Result<Vec<Version>> {
        let hint = match id {
            Some(id) => {
                let g = self.inner();
                let node = g.store.get(id)?;
                if node.kind() != NodeKind::Doc {
                    return Err(Error::Invalid(format!("{id} is a folder")));
                }
                Some(node.path.clone())
            }
            None => None,
        };
        let mut slot = self.store();
        let store = slot.on()?;
        let chain = store.chain().map_err(git_err)?;
        let Some(id) = id else {
            return chain.into_iter().map(|c| version_of(store, c)).collect();
        };
        let mut hint = hint;
        let mut at = Vec::with_capacity(chain.len());
        for &c in &chain {
            let tree = store.tree_of(c).map_err(git_err)?;
            let found = store.doc_in(tree, id, hint.as_deref()).map_err(git_err)?;
            if let Some(d) = &found {
                hint = Some(d.path.clone());
            }
            at.push(found.map(|d| (d.path, d.blob)));
        }
        let mut list: Vec<(Version, Counts)> = Vec::new();
        for (i, &c) in chain.iter().enumerate() {
            let info = store.info(c).map_err(git_err)?;
            let older = at.get(i + 1).cloned().flatten();
            if info.kind != VersionKind::Snapshot && at[i] == older {
                continue;
            }
            let counts = match &at[i] {
                Some((_, blob)) => store.blob_doc(*blob).map_err(git_err)?.counts,
                None => Counts::default(),
            };
            list.push((
                Version {
                    id: c.to_string(),
                    kind: info.kind,
                    reason: info.reason,
                    title: info.title,
                    at: info.at,
                    counts,
                    delta: CountsDelta::default(),
                    files: info.files,
                    device: info.device,
                    absent: at[i].is_none(),
                    origin: info.origin,
                },
                counts,
            ));
        }
        let n = list.len();
        for i in 0..n {
            let before = if i + 1 < n {
                list[i + 1].1
            } else {
                Counts::default()
            };
            list[i].0.delta = delta(list[i].1, before);
        }
        Ok(list.into_iter().map(|(v, _)| v).collect())
    }

    pub fn history_changes(&self, version: &str) -> Result<Vec<VersionDoc>> {
        let v = parse_version(version)?;
        let mut slot = self.store();
        let store = slot.on()?;
        if !store.exists(v) {
            return Err(Error::NotFound(NO_VERSION.into()));
        }
        let tree = store.tree_of(v).map_err(git_err)?;
        let mut then = HashMap::new();
        for d in store.docs_at(tree).map_err(git_err)? {
            let b = store.blob_doc(d.blob).map_err(git_err)?;
            then.insert(d.id.clone(), (d.path, b));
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
        let mut gone: Vec<(&String, &(String, crate::core::git::BlobDoc))> =
            then.iter().filter(|(id, _)| !seen.contains(*id)).collect();
        gone.sort_by(|a, b| a.1.0.cmp(&b.1.0));
        for (id, (path, b)) in gone {
            let name = path.rsplit('/').next().unwrap_or(path);
            out.push(VersionDoc {
                id: id.clone(),
                title: b
                    .title
                    .clone()
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| name.strip_suffix(".md").unwrap_or(name).to_string()),
                path: path.clone(),
                then: Some(b.counts),
                now: None,
            });
        }
        Ok(out)
    }

    pub(super) fn body_at(store: &mut Store, v: Oid, id: &str) -> Result<Option<Vec<u8>>> {
        let tree = store.tree_of(v).map_err(git_err)?;
        let Some(d) = store.doc_in(tree, id, None).map_err(git_err)? else {
            return Ok(None);
        };
        let bytes = store.blob(d.blob).map_err(git_err)?;
        Ok(Some(frontmatter::split_doc(&bytes).body.to_vec()))
    }

    pub fn history_compare(
        &self,
        id: &str,
        from: &str,
        to: Option<&str>,
        granularity: DiffGranularity,
    ) -> Result<Diff> {
        let from_v = parse_version(from)?;
        let to_v = to.map(parse_version).transpose()?;
        let (old, new) = {
            let mut slot = self.store();
            let store = slot.on()?;
            for v in std::iter::once(from_v).chain(to_v) {
                if !store.exists(v) {
                    return Err(Error::NotFound(NO_VERSION.into()));
                }
            }
            let old = Self::body_at(store, from_v, id)?;
            let new = match to_v {
                Some(v) => Self::body_at(store, v, id)?,
                None => None,
            };
            (old, new)
        };
        let new = match to_v {
            Some(_) => new,
            None => {
                let g = self.inner();
                g.store
                    .nodes
                    .get(id)
                    .and_then(|n| n.doc().ok())
                    .map(|d| d.body.clone().into_bytes())
            }
        };
        if old.is_none() && new.is_none() {
            return Err(Error::NotFound(id.to_string()));
        }
        let text =
            |b: Option<Vec<u8>>| String::from_utf8_lossy(&b.unwrap_or_default()).into_owned();
        Ok(diff(&text(old), &text(new), granularity))
    }

    pub fn history_restore(&self, id: Option<&str>, version: &str) -> Result<RestoreResult> {
        let out = self.history_restore_now(id, version);
        self.emit_codex();
        match out {
            Ok((res, restored_sketches, assets_changed)) => {
                if assets_changed || !restored_sketches.is_empty() {
                    let assets = self.inner().assets_list().ok();
                    if let Some(assets) = assets {
                        self.emit(CoreEvent::Assets(assets));
                    }
                }
                for ev in restored_sketches {
                    self.emit(CoreEvent::SketchSaved(ev));
                }
                Ok(res)
            }
            Err(e) => Err(e),
        }
    }

    fn history_restore_now(
        &self,
        id: Option<&str>,
        version: &str,
    ) -> Result<(
        RestoreResult,
        Vec<crate::core::model::SketchSavedEvent>,
        bool,
    )> {
        let v = parse_version(version)?;
        let mut slot = self.store();
        if !slot.on()?.exists(v) {
            return Err(Error::NotFound(NO_VERSION.into()));
        }
        if let Some(id) = id {
            self.inner().store.get(id)?.doc()?;
            if Self::body_at(slot.on()?, v, id)?.is_none() {
                return Err(Error::NotFound(format!("this scene in {NO_VERSION}")));
            }
        }
        let checkpoint = self.checkpoint_locked(&mut slot, CheckpointReason::BeforeRestore)?;
        let (label, changed, restored_sketches, assets_changed) = {
            let store = slot.on()?;
            let label = store.info(v).map_err(git_err)?.title;
            let (changed, restored_sketches, assets_changed) = match id {
                Some(id) => self.restore_scene_with_roughs(store, v, id)?,
                None => self.restore_project(store, v)?,
            };
            (label, changed, restored_sketches, assets_changed)
        };
        let version = self.commit_locked(
            &mut slot,
            VersionKind::Restore,
            None,
            label.as_deref(),
            false,
        )?;
        let tree = self.inner().store.tree();
        Ok((
            RestoreResult {
                checkpoint,
                version,
                changed,
                tree,
            },
            restored_sketches,
            assets_changed,
        ))
    }

    fn restore_project(
        &self,
        store: &mut Store,
        v: Oid,
    ) -> Result<(
        Vec<DocChange>,
        Vec<crate::core::model::SketchSavedEvent>,
        bool,
    )> {
        let stats_prefix = format!("{STATS_DIR}/");
        let keep = |p: &String| !p.to_ascii_lowercase().starts_with(&stats_prefix);
        let target_tree = store.tree_of(v).map_err(git_err)?;
        let target: Vec<(String, Oid)> = store
            .files_at(target_tree)
            .map_err(git_err)?
            .into_iter()
            .filter(|(p, _)| keep(p))
            .collect();
        let now_files: Vec<(String, Oid)> = match store.head() {
            Some(h) => store
                .files_at(store.tree_of(h).map_err(git_err)?)
                .map_err(git_err)?
                .into_iter()
                .filter(|(p, _)| keep(p))
                .collect(),
            None => Vec::new(),
        };
        let in_history: HashMap<&str, Oid> =
            now_files.iter().map(|(p, b)| (p.as_str(), *b)).collect();
        let safe = |path: &str, bytes: Option<&[u8]>| match bytes {
            None => true,
            Some(b) => in_history
                .get(path)
                .is_some_and(|id| Oid::hash_object(git2::ObjectType::Blob, b).ok() == Some(*id)),
        };
        let wanted: HashSet<&str> = target.iter().map(|(p, _)| p.as_str()).collect();
        let mut g = self.inner();
        let before: HashMap<String, String> = g
            .store
            .nodes
            .values()
            .filter_map(|n| n.doc().ok().map(|d| (n.id.clone(), d.hash.clone())))
            .collect();
        let mut undo: Vec<(String, Option<Vec<u8>>)> = Vec::new();
        let mut removed: Vec<String> = Vec::new();
        let mut restored_sketches: Vec<crate::core::model::SketchSavedEvent> = Vec::new();
        let mut assets_changed = false;
        let result = (|| -> Result<()> {
            for (path, blob) in &target {
                if internal_path(path) {
                    log(&format!("{path} not restored: it is Kalem's or Git's own"));
                    continue;
                }
                if !safe_path(&g.disk, path)? {
                    log(&format!(
                        "{path} not restored: its path runs through a link"
                    ));
                    continue;
                }
                let bytes = store.blob(*blob).map_err(git_err)?;
                let old = g.disk.read_opt(path)?;
                if old.as_deref() == Some(bytes.as_slice()) {
                    continue;
                }
                if !safe(path, old.as_deref()) {
                    log(&format!(
                        "{path} not restored: history does not hold it as it is now"
                    ));
                    continue;
                }
                if let Some((dir, _)) = path.rsplit_once('/')
                    && g.disk.stat(dir)?.is_none()
                {
                    g.disk.mkdir(dir)?;
                }
                g.disk.write(path, &bytes)?;
                if path.starts_with("_assets/") {
                    assets_changed = true;
                    g.sketch_underlays.remove(path);
                    g.asset_probes.remove(path);
                }
                if crate::core::storyboard::roughs::is_valid_sketch_rel_path(path) {
                    restored_sketches.push(crate::core::model::SketchSavedEvent {
                        path: path.clone(),
                        rev_hash: crate::core::store::hash(&bytes),
                    });
                }
                undo.push((path.clone(), old));
            }
            for (path, _) in now_files
                .iter()
                .filter(|(p, _)| !wanted.contains(p.as_str()))
            {
                if internal_path(path) {
                    log(&format!("{path} not removed: it is Kalem's or Git's own"));
                    continue;
                }
                if !safe_path(&g.disk, path)? {
                    log(&format!("{path} not removed: its path runs through a link"));
                    continue;
                }
                let Some(old) = g.disk.read_opt(path)? else {
                    continue;
                };
                if !safe(path, Some(&old)) {
                    log(&format!(
                        "{path} not removed: history does not hold it as it is now"
                    ));
                    continue;
                }
                g.disk.remove_file(path)?;
                if path.starts_with("_assets/") {
                    assets_changed = true;
                    g.sketch_underlays.remove(path);
                    g.asset_probes.remove(path);
                }
                undo.push((path.clone(), Some(old)));
                removed.push(path.clone());
            }
            Ok(())
        })();
        if let Err(e) = result {
            for (path, old) in undo.into_iter().rev() {
                if !matches!(safe_path(&g.disk, &path), Ok(true)) {
                    log(&format!(
                        "restore roll-back of {path} skipped: its path runs through a link"
                    ));
                    continue;
                }
                let back = match old {
                    Some(bytes) => match path.rsplit_once('/') {
                        Some((dir, _)) if !matches!(g.disk.stat(dir), Ok(Some(_))) => {
                            g.disk.mkdir(dir).and_then(|_| g.disk.write(&path, &bytes))
                        }
                        _ => g.disk.write(&path, &bytes),
                    },
                    None => g.disk.remove_file(&path),
                };
                if let Err(e) = back {
                    log(&format!("restore roll-back of {path} failed: {e}"));
                }
            }
            g.rescan();
            return Err(e);
        }
        for path in &removed {
            remove_empty_dirs(&mut g, path);
        }
        if undo.iter().any(|(p, _)| p == PROJECT_FILE)
            && let Err(e) = g.reload_config()
        {
            log(&format!("kalem.yaml not reloaded after a restore: {e}"));
        }
        g.rescan();
        let mut changed = Vec::new();
        for id in all_docs(&g.store) {
            let Ok(d) = g.store.get(&id).and_then(|n| n.doc()) else {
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
        Ok((changed, restored_sketches, assets_changed))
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

const INTERNAL_DIRS: [&str; 5] = [
    CONFLICTS_DIR,
    RECOVERY_DIR,
    ".kalem/local",
    ".kalem/cache",
    ".kalem/ai",
];

pub(super) fn internal_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let under = |dir: &str| {
        lower
            .strip_prefix(dir)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    under(".git") || INTERNAL_DIRS.iter().any(|dir| under(dir))
}

fn remove_empty_dirs(g: &mut Inner, file: &str) {
    let mut dir = file.rsplit_once('/').map(|(d, _)| d.to_string());
    while let Some(d) = dir {
        if !d.contains('/') || internal_path(&d) || !matches!(safe_path(&g.disk, &d), Ok(true)) {
            break;
        }
        match g.disk.list(&d) {
            Ok(entries) if entries.is_empty() => {
                if let Err(e) = g.disk.remove_dir(&d) {
                    log(&format!("{d} not removed: {e}"));
                    break;
                }
            }
            _ => break,
        }
        dir = d.rsplit_once('/').map(|(p, _)| p.to_string());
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

#[cfg(all(test, feature = "sync"))]
mod checkpoint_tests {
    use super::*;
    use crate::core::git::checkpoint::{CheckpointContext, CheckpointProofError};
    use crate::core::git::checkpoint_key::{CheckpointBinding, prepare_checkpoint_key};
    use crate::sync::keys::MemorySecrets;

    #[test]
    fn l3_trailer_history_snapshot_starts_unknown_and_sync_off_stays_unsigned() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("book");
        let mut project = Project::create(&root, "Book").unwrap();
        let mut cfg = HistoryConfig::new(tmp.path().join("repos"));
        cfg.worker = false;
        cfg.env = Arc::new(|_| None);
        cfg.windows = false;
        project.set_history(cfg);
        let shared = project.shared();
        let binding = CheckpointBinding {
            account: "account".into(),
            rpid: "vault".into(),
            project_id: shared.sync_book().0,
            repository: "repo".into(),
            interval: 7,
        };
        let secrets = MemorySecrets::new("profile");
        let key = prepare_checkpoint_key(&secrets, &binding, None).unwrap();
        let reader = CheckpointContext::new(
            binding.clone(),
            prepare_checkpoint_key(&secrets, &binding, Some(key.id())),
        );
        shared
            .store()
            .on()
            .unwrap()
            .set_checkpoint_for_test(CheckpointContext::new(binding, Some(key)));
        shared.inner().disk.kalem_sync = true;
        let version = shared.history_snapshot(None).unwrap();
        let git_dir = shared.history_status().unwrap().git_dir.unwrap();
        let repo = git2::Repository::open(git_dir).unwrap();
        let signed = repo
            .find_commit(parse_version(&version.id).unwrap())
            .unwrap();
        let facts = reader.verify(&repo, &signed).unwrap();
        assert_eq!(facts.origin, None);
        shared.inner().disk.kalem_sync = false;
        let version = shared.history_snapshot(None).unwrap();
        let off = repo
            .find_commit(parse_version(&version.id).unwrap())
            .unwrap();
        assert_eq!(
            reader.verify(&repo, &off),
            Err(CheckpointProofError::Invalid)
        );
        let signed_text = std::str::from_utf8(signed.message_raw_bytes()).unwrap();
        let (base, _) = signed_text.rsplit_once("Kalem-Checkpoint: ").unwrap();
        assert_eq!(off.message_raw_bytes(), base.as_bytes());
    }
}
