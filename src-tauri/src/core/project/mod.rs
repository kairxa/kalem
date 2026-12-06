pub mod apply;
pub mod assets;
pub mod binder;
pub mod boards;
pub mod book;
pub mod codex;
pub mod collections;
pub mod compile;
pub mod conflicts;
pub mod family;
pub mod fields;
pub mod format;
pub mod frontmatter;
pub mod history;
pub mod ids;
pub mod kinds;
pub mod names;
pub mod naming;
pub mod plot;
pub mod reconcile;
pub mod replace;
pub mod research;
pub mod revision;
pub(crate) mod settle;
#[cfg(all(test, unix))]
mod settle_tests;
#[cfg(feature = "sync")]
pub mod syncapply;
pub mod syncroot;
pub mod templates;
#[cfg(test)]
mod tests_external;
pub mod timeline;
pub mod trash;
mod yamlmerge;

use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use unicode_normalization::UnicodeNormalization;

use self::format::{
    CONFLICTS_DIR, FOLDER_FILE, FolderFile, Front, GITATTRIBUTES, GITIGNORE, KALEM_DIR, MANUSCRIPT,
    PROJECT_FILE, ProjectFile, RECOVERY_DIR, TRASH, from_yaml,
};
use crate::core::fs::{Entry, ProjectFs, StdFs, WatchGuard, io_err, is_busy};
use crate::core::model::{
    BinderTree, CreatedNode, DocChange, DocMeta, DocRead, MetaPatch, NodeKind, ProjectInfo,
    ProjectSnapshot, SessionMode, SessionStatus, Targets, WriteResult,
};
use crate::core::stats::{self, Clock, Delta, Row, STATS_DIR, Session};
use crate::core::store::{DocEntry, DocStore, NodeData, hash};
use crate::core::watch::{CoreEvent, EventSink, Expect, SelfWrites, diff, is_ignored, under_root};
use crate::core::{Error, Result, log};
pub use history::{HistoryConfig, Shared};
#[cfg(feature = "sync")]
use kalem_sync_engine::local::{AdoptedFile, Opaque};
#[cfg(feature = "sync")]
use std::collections::BTreeMap;

pub type DiskHook = Arc<dyn Fn(&[&str]) + Send + Sync>;

pub struct Disk {
    fs: Arc<dyn ProjectFs>,
    root: PathBuf,
    writes: SelfWrites,
    changes: Arc<AtomicU64>,
    moves: Arc<settle::MoveSeq>,
    #[cfg(feature = "sync")]
    local_origin: crate::core::git::LocalOrigin,
    #[cfg(feature = "sync")]
    receiving_events: bool,
    pub onedrive: bool,
    pub kalem_sync: bool,
    pub awaits_first_sync: bool,
    pub opened_bound: bool,
    hook: Option<DiskHook>,
    hook_dead: bool,
    #[cfg(feature = "sync")]
    external: Option<DiskHook>,
    #[cfg(feature = "sync")]
    external_dead: bool,
    #[cfg(feature = "sync")]
    quiet: bool,
    #[cfg(feature = "sync")]
    reacting: u32,
}

pub(super) const RENAME_HASH_MAX: u64 = 1024 * 1024;

impl Disk {
    pub(crate) fn shown(&self, path: &str) -> String {
        if self.kalem_sync {
            crate::core::shown::path(path)
        } else {
            path.to_owned()
        }
    }

    pub(crate) fn syncs_through_kalem(&self) -> bool {
        cfg!(feature = "sync") && self.kalem_sync
    }

    pub(crate) fn shown_id(&self, id: &str) -> String {
        if self.kalem_sync {
            "…".to_owned()
        } else {
            id.to_owned()
        }
    }

    pub(crate) fn shown_err(&self, e: &Error) -> String {
        if self.kalem_sync {
            crate::core::shown::error(e)
        } else {
            e.to_string()
        }
    }

    pub fn new(fs: Arc<dyn ProjectFs>, root: &Path) -> Self {
        Disk {
            fs,
            root: root.to_path_buf(),
            writes: SelfWrites::default(),
            changes: Arc::new(AtomicU64::new(0)),
            moves: Arc::default(),
            #[cfg(feature = "sync")]
            local_origin: Default::default(),
            #[cfg(feature = "sync")]
            receiving_events: false,
            onedrive: false,
            kalem_sync: false,
            awaits_first_sync: false,
            opened_bound: false,
            hook: None,
            hook_dead: false,
            #[cfg(feature = "sync")]
            external: None,
            #[cfg(feature = "sync")]
            external_dead: false,
            #[cfg(feature = "sync")]
            quiet: false,
            #[cfg(feature = "sync")]
            reacting: 0,
        }
    }

    #[cfg(feature = "sync")]
    pub(crate) fn sibling(&self) -> Disk {
        let mut disk = Disk::new(self.fs.clone(), &self.root);
        disk.moves = self.moves.clone();
        disk
    }

    fn changed(&mut self) {
        self.changes.fetch_add(1, Ordering::SeqCst);
        #[cfg(feature = "sync")]
        if !self.quiet && !self.receiving_events {
            self.local_origin.advance();
        }
    }

    pub fn subscribe(&mut self, hook: DiskHook) {
        self.hook = Some(hook);
        self.hook_dead = false;
    }

    pub fn unsubscribe(&mut self) {
        self.hook = None;
    }

    #[cfg(feature = "sync")]
    pub fn subscribe_external(&mut self, hook: DiskHook) {
        self.external = Some(hook);
        self.external_dead = false;
    }

    #[cfg(feature = "sync")]
    pub fn unsubscribe_external(&mut self) {
        self.external = None;
    }

    #[cfg(feature = "sync")]
    pub fn set_quiet(&mut self, on: bool) {
        self.quiet = on;
    }

    #[cfg(feature = "sync")]
    pub(crate) fn react_begin(&mut self) {
        self.reacting = self.reacting.saturating_add(1);
    }

    #[cfg(feature = "sync")]
    pub(crate) fn react_end(&mut self) {
        self.reacting = self.reacting.saturating_sub(1);
    }

    pub fn hook_dead(&self) -> bool {
        self.hook_dead
    }

    #[cfg(feature = "sync")]
    pub fn hooks_dead(&self) -> bool {
        self.hook_dead || self.external_dead
    }

    fn notify(&mut self, rel: &str) {
        self.notify_paths(&[rel]);
    }

    fn notify_paths(&mut self, paths: &[&str]) {
        #[cfg(feature = "sync")]
        if self.quiet {
            return;
        }
        #[cfg(feature = "sync")]
        if self.reacting > 0 && !is_kalem_rel(paths[0]) {
            self.call_external(paths);
            return;
        }
        let Some(hook) = self.hook.clone() else {
            return;
        };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| hook(paths)));
        if let Err(payload) = r {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(payload)));
            self.hook = None;
            self.hook_dead = true;
            log(&format!(
                "disk hook panicked on {} and was dropped; the write already completed",
                paths[0]
            ));
        }
    }

    #[cfg(feature = "sync")]
    pub(crate) fn notify_external(&mut self, rel: &str) {
        self.call_external(&[rel]);
    }

    #[cfg(feature = "sync")]
    fn call_external(&mut self, paths: &[&str]) {
        let Some(hook) = self.external.clone() else {
            return;
        };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| hook(paths)));
        if let Err(payload) = r {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(payload)));
            self.external = None;
            self.external_dead = true;
            log(&format!(
                "external disk hook panicked on {} and was dropped; the write already completed",
                paths[0]
            ));
        }
    }

    pub fn abs(&self, rel: &str) -> PathBuf {
        let mut p = self.root.clone();
        for seg in rel.split('/') {
            p.extend(Path::new(seg).components().filter_map(|c| match c {
                Component::Normal(name) => Some(name),
                _ => None,
            }));
        }
        p
    }

    pub(crate) fn checked_abs(&self, rel: &str) -> Result<PathBuf> {
        let mut p = self.root.clone();
        if rel.is_empty() {
            return Ok(p);
        }
        for seg in rel.split('/') {
            if !naming::plain_segment(seg, cfg!(windows)) {
                return Err(Error::Invalid(format!(
                    "unsafe project path {}",
                    self.shown(rel)
                )));
            }
            p.push(seg);
        }
        Ok(p)
    }

    pub fn format_err(&self, rel: &str, message: String) -> Error {
        Error::Format {
            path: self.abs(rel),
            message,
        }
    }

    pub fn read(&self, rel: &str) -> Result<Vec<u8>> {
        let p = self.checked_abs(rel)?;
        self.fs.read(&p).map_err(|e| io_err(&p, e))
    }

    pub fn read_opt(&self, rel: &str) -> Result<Option<Vec<u8>>> {
        let p = self.checked_abs(rel)?;
        match self.fs.read(&p) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) if is_busy(&e) => Err(Error::Busy(p)),
            Err(e) => Err(io_err(&p, e)),
        }
    }

    pub fn stat(&self, rel: &str) -> Result<Option<Entry>> {
        let p = self.checked_abs(rel)?;
        self.fs.stat(&p).map_err(|e| io_err(&p, e))
    }

    pub fn list(&self, rel: &str) -> Result<Vec<Entry>> {
        let p = self.checked_abs(rel)?;
        self.fs.list(&p).map_err(|e| io_err(&p, e))
    }

    pub fn names(&self, rel: &str) -> Result<Vec<String>> {
        Ok(self.list(rel)?.into_iter().map(|e| e.name).collect())
    }

    pub fn write(&mut self, rel: &str, bytes: &[u8]) -> Result<()> {
        let p = self.checked_abs(rel)?;
        self.fs.write_atomic(&p, bytes)?;
        self.record_write(rel, p, bytes);
        Ok(())
    }

    #[cfg(feature = "sync")]
    fn write_sync_payload(&mut self, rel: &str, bytes: &[u8]) -> Result<()> {
        let p = self.checked_abs(rel)?;
        self.fs.write_sync_payload_atomic(&p, bytes)?;
        self.record_write(rel, p, bytes);
        Ok(())
    }

    fn record_write(&mut self, rel: &str, path: PathBuf, bytes: &[u8]) {
        self.writes.record(path, Expect::File(hash(bytes)));
        self.changed();
        self.notify(rel);
    }

    pub fn mkdir(&mut self, rel: &str) -> Result<()> {
        let p = self.checked_abs(rel)?;
        self.fs.create_dir_all(&p).map_err(|e| io_err(&p, e))?;
        self.writes.record(p, Expect::Present);
        self.notify(rel);
        Ok(())
    }

    pub fn mkdir_durable(&mut self, rel: &str) -> Result<()> {
        let mut made = Vec::new();
        let mut at = rel;
        while !at.is_empty() && matches!(self.stat(at), Ok(None)) {
            made.push(at.to_owned());
            at = at.rsplit_once('/').map_or("", |(parent, _)| parent);
        }
        self.mkdir(rel)?;
        for dir in made {
            let parent = self.checked_abs(dir.rsplit_once('/').map_or("", |(parent, _)| parent))?;
            self.fs.sync_dir(&parent).map_err(|e| io_err(&parent, e))?;
        }
        Ok(())
    }

    pub fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let (f, t) = (self.checked_abs(from)?, self.checked_abs(to)?);
        {
            let _move = self.moves.begin();
            self.fs.rename(&f, &t)?;
        }
        self.writes.record(f, Expect::Absent);
        let entry = self.fs.stat(&t).ok().flatten();
        let expect = match &entry {
            Some(entry) if entry.is_file && entry.size <= RENAME_HASH_MAX => self
                .fs
                .read(&t)
                .map(|bytes| Expect::File(hash(&bytes)))
                .unwrap_or(Expect::Present),
            _ => Expect::Present,
        };
        self.writes.record(t, expect);
        self.changed();
        if entry.is_some_and(|entry| entry.is_dir) {
            self.notify_directory_move(from, to);
        } else {
            self.notify(from);
            self.notify(to);
        }
        Ok(())
    }

    fn notify_directory_move(&mut self, from: &str, to: &str) {
        #[cfg(feature = "sync")]
        let inactive = self.quiet || (self.hook.is_none() && self.external.is_none());
        #[cfg(not(feature = "sync"))]
        let inactive = self.hook.is_none();
        if inactive {
            return;
        }

        let mut descendants = Vec::new();
        if matches!(self.is_link(to), Ok(false)) {
            let mut pending = vec![to.to_owned()];
            while let Some(dir) = pending.pop() {
                let entries = match self.list(&dir) {
                    Ok(entries) => entries,
                    Err(err) => {
                        log(&format!(
                            "disk move hook: could not list {}: {}",
                            self.shown(&dir),
                            self.shown_err(&err)
                        ));
                        continue;
                    }
                };
                for entry in entries {
                    let new = format!("{dir}/{}", entry.name);
                    let old = format!("{from}{}", &new[to.len()..]);
                    if entry.is_dir {
                        pending.push(new.clone());
                    }
                    descendants.push((old, new));
                }
            }
        }

        #[cfg(feature = "sync")]
        if self.reacting > 0 && is_kalem_rel(from) != is_kalem_rel(to) {
            let from_paths: Vec<_> = std::iter::once(from)
                .chain(descendants.iter().map(|(old, _)| old.as_str()))
                .collect();
            let to_paths: Vec<_> = std::iter::once(to)
                .chain(descendants.iter().map(|(_, new)| new.as_str()))
                .collect();
            self.notify_paths(&from_paths);
            self.notify_paths(&to_paths);
            return;
        }

        let mut paths = Vec::with_capacity(2 + 2 * descendants.len());
        paths.extend([from, to]);
        for (old, new) in &descendants {
            paths.extend([old.as_str(), new.as_str()]);
        }
        self.notify_paths(&paths);
    }

    pub fn remove_dir(&mut self, rel: &str) -> Result<()> {
        let p = self.checked_abs(rel)?;
        {
            let _move = self.moves.begin();
            self.fs.remove_dir(&p).map_err(|e| io_err(&p, e))?;
        }
        self.writes.record(p, Expect::Absent);
        self.notify(rel);
        Ok(())
    }

    pub fn install_appended(&mut self, rel: &str, whole: &[u8]) -> Result<()> {
        let p = self.checked_abs(rel)?;
        self.fs.write_atomic(&p, whole)?;
        self.notify(rel);
        Ok(())
    }

    pub fn is_link(&self, rel: &str) -> Result<bool> {
        let p = self.checked_abs(rel)?;
        self.fs.is_link(&p).map_err(|e| io_err(&p, e))
    }

    pub fn remove_link(&mut self, rel: &str) -> Result<()> {
        let p = self.checked_abs(rel)?;
        self.fs.remove_link(&p).map_err(|e| io_err(&p, e))?;
        self.writes.record(p, Expect::Absent);
        self.changed();
        self.notify(rel);
        Ok(())
    }

    pub fn remove_file(&mut self, rel: &str) -> Result<()> {
        let p = self.checked_abs(rel)?;
        self.fs.remove_file(&p).map_err(|e| io_err(&p, e))?;
        self.writes.record(p, Expect::Absent);
        self.changed();
        self.notify(rel);
        Ok(())
    }
}

#[cfg(feature = "sync")]
fn is_kalem_rel(rel: &str) -> bool {
    rel == KALEM_DIR || rel.starts_with(".kalem/")
}

const RETRY_EVERY: Duration = Duration::from_secs(5);
pub const FIRST_SYNC_WAIT: &str =
    "this folder waits for the first sync to finish; try again in a moment";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum EventSource {
    Watcher,
    SyncApply,
}

static NEXT_OPEN: AtomicU64 = AtomicU64::new(1);

pub struct Inner {
    open: crate::core::model::ProjectOpenContext,
    #[cfg(feature = "sync")]
    warning_key: Option<String>,
    conflicts_active: bool,
    conflict_sequence: u32,
    guarded_conflicts: std::collections::HashSet<String>,
    disk: Disk,
    config: ProjectFile,
    store: DocStore,
    stale: bool,
    // adr:e4-2a-shared-handle
    #[cfg(feature = "sync")]
    pub(super) applying: bool,
    clock: Clock,
    session: Session,
    device: Option<String>,
    conflicts_on_open: Vec<String>,
    codex: codex::CodexState,
    asset_probes: assets::ProbeCache,
    revisions: revision::RevisionCache,
    research_hashes: research::HashCache,
    timeline_lang: Option<String>,
    timeline_trash: Vec<timeline::Removed>,
    #[cfg(feature = "sync")]
    opaque: Opaque,
    #[cfg(feature = "sync")]
    adopted_pending: Vec<AdoptedFile>,
    #[cfg(feature = "sync")]
    titles_memo: Vec<crate::core::store::TitleMemo>,
}

#[cfg(feature = "sync")]
const TITLES_MEMO_MAX: usize = 1024;

pub struct Project {
    inner: Arc<Mutex<Inner>>,
    shared: Arc<Shared>,
    watcher: Option<WatchGuard>,
    alive: Arc<AtomicBool>,
    sink: Option<EventSink>,
}

impl std::fmt::Debug for Project {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let root = self.inner.try_lock().map(|g| g.disk.root.clone()).ok();
        f.debug_struct("Project").field("root", &root).finish()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        let syncs = {
            let mut inner = lock(&self.inner);
            inner.conflicts_active = false;
            inner.flush_stats();
            inner.disk.syncs_through_kalem()
        };
        if syncs {
            let _ = self.shared.settle();
        }
        self.shared.close_checkpoint();
    }
}

fn anchor_new_root(fs: &Arc<dyn ProjectFs>, root: &Path) {
    let mut dir = root;
    while let Some(parent) = dir.parent() {
        if fs.sync_dir(parent).is_err() {
            log("project create: a folder above the new book could not be flushed; going on");
            return;
        }
        let made_here = matches!(fs.list(parent), Ok(entries) if entries.len() == 1);
        if !made_here {
            return;
        }
        dir = parent;
    }
}

impl Project {
    pub fn create(root: &Path, title: &str) -> Result<Project> {
        Self::create_with(Arc::new(StdFs), root, title)
    }

    pub fn open(root: &Path) -> Result<Project> {
        Self::open_with(Arc::new(StdFs), root)
    }

    pub fn create_with(fs: Arc<dyn ProjectFs>, root: &Path, title: &str) -> Result<Project> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::Invalid("the title is empty".into()));
        }
        let mut disk = Disk::new(fs, root);
        match disk.stat("")? {
            Some(e) if !e.is_dir || !disk.list("")?.is_empty() => {
                return Err(Error::AlreadyExists(root.to_path_buf()));
            }
            Some(_) => {}
            None => {
                disk.mkdir("")?;
                anchor_new_root(&disk.fs, root);
            }
        }
        let config = ProjectFile::new(ids::new_id(|_| false), title);
        let manuscript = FolderFile {
            front: Front {
                id: Some(ids::new_id(|s| s == config.id)),
                title: Some("Manuscript".into()),
                ..Default::default()
            },
            order: Vec::new(),
        };
        disk.write(PROJECT_FILE, format::to_yaml(&config).as_bytes())?;
        disk.mkdir(MANUSCRIPT)?;
        disk.write(
            &format!("{MANUSCRIPT}/{FOLDER_FILE}"),
            &manuscript.to_bytes(),
        )?;
        disk.mkdir(TRASH)?;
        disk.write(".gitignore", GITIGNORE.as_bytes())?;
        disk.write(".gitattributes", GITATTRIBUTES.as_bytes())?;
        disk.mkdir(KALEM_DIR)?;
        disk.onedrive =
            syncroot::onedrive_root(root, &|k| std::env::var(k).ok(), cfg!(windows)).is_some();
        Self::open_disk(
            disk,
            #[cfg(feature = "sync")]
            Opaque::new(),
            #[cfg(feature = "sync")]
            BTreeMap::new(),
        )
    }

    pub fn open_with(fs: Arc<dyn ProjectFs>, root: &Path) -> Result<Project> {
        Self::open_env(fs, root, &|k| std::env::var(k).ok(), cfg!(windows))
    }

    pub fn open_env(
        fs: Arc<dyn ProjectFs>,
        root: &Path,
        env: &syncroot::EnvFn,
        windows: bool,
    ) -> Result<Project> {
        let disk = Self::open_disk_for(fs, root, env, windows);
        Self::open_disk(
            disk,
            #[cfg(feature = "sync")]
            Opaque::new(),
            #[cfg(feature = "sync")]
            BTreeMap::new(),
        )
    }

    fn open_disk_for(
        fs: Arc<dyn ProjectFs>,
        root: &Path,
        env: &syncroot::EnvFn,
        windows: bool,
    ) -> Disk {
        let mut disk = Disk::new(fs, root);
        disk.onedrive = syncroot::onedrive_root(root, env, windows).is_some();
        disk
    }

    fn open_disk(
        mut disk: Disk,
        #[cfg(feature = "sync")] seed: Opaque,
        #[cfg(feature = "sync")] idents: BTreeMap<String, String>,
    ) -> Result<Project> {
        let raw = disk
            .read_opt(PROJECT_FILE)?
            .ok_or_else(|| Error::NotAProject(disk.root.clone()))?;
        let config = parse_config(&disk, &raw)?;
        let clock = stats::system_clock();
        let conflicts_on_open = conflicts::sweep_all(&mut disk, clock());
        #[cfg(feature = "sync")]
        let scan = reconcile::scan_holding(&mut disk, SystemTime::now(), None, &seed, &idents)?;
        #[cfg(not(feature = "sync"))]
        let scan = reconcile::scan(&mut disk, SystemTime::now(), None)?;
        #[cfg(feature = "sync")]
        {
            disk.local_origin = Default::default();
        }
        let changes = disk.changes.clone();
        let settler = settle::Settler::new(disk.fs.clone(), disk.root.clone(), disk.moves.clone());
        let alive = Arc::new(AtomicBool::new(true));
        let inner = Arc::new(Mutex::new(Inner {
            open: crate::core::model::ProjectOpenContext {
                instance: NEXT_OPEN.fetch_add(1, Ordering::Relaxed).to_string(),
                binding: Default::default(),
            },
            #[cfg(feature = "sync")]
            warning_key: None,
            conflicts_active: true,
            conflict_sequence: 0,
            guarded_conflicts: Default::default(),
            disk,
            config,
            store: scan.store,
            stale: scan.incomplete,
            #[cfg(feature = "sync")]
            applying: false,
            session: Session::new(clock()),
            clock: clock.clone(),
            device: None,
            conflicts_on_open,
            codex: codex::CodexState::default(),
            asset_probes: Default::default(),
            revisions: Default::default(),
            research_hashes: Default::default(),
            timeline_lang: None,
            timeline_trash: Vec::new(),
            #[cfg(feature = "sync")]
            opaque: seed,
            #[cfg(feature = "sync")]
            adopted_pending: scan.adopted,
            #[cfg(feature = "sync")]
            titles_memo: Vec::new(),
        }));
        {
            let mut g = lock(&inner);
            g.sync_codex(false);
            g.take_codex_events();
        }
        Ok(Project {
            shared: Arc::new(Shared::new(
                inner.clone(),
                changes,
                clock,
                alive.clone(),
                settler,
            )),
            inner,
            watcher: None,
            alive,
            sink: None,
        })
    }

    pub fn start_watching(&mut self, sink: EventSink) {
        let (fs, root) = {
            let g = self.lock();
            (g.disk.fs.clone(), g.disk.root.clone())
        };
        self.set_sink(sink.clone());
        let events = {
            let mut inner = self.lock();
            let found = std::mem::take(&mut inner.conflicts_on_open);
            inner.conflict_events(&found)
        };
        events.into_iter().for_each(|event| sink(event));
        let inner = self.inner.clone();
        let alive = self.alive.clone();
        let sink2 = sink.clone();
        let on_change = Box::new(move |paths: Vec<PathBuf>| {
            if !alive.load(Ordering::SeqCst) {
                return;
            }
            let events = lock(&inner).handle_fs_events(&paths);
            if alive.load(Ordering::SeqCst) {
                events.into_iter().for_each(|e| sink(e));
            }
        });
        match fs.watch(&root, on_change) {
            Ok(guard) => self.watcher = Some(guard),
            Err(e) => log(&format!("file watcher not started: {e}")),
        }
        let (inner, alive) = (self.inner.clone(), self.alive.clone());
        std::thread::spawn(move || {
            while alive.load(Ordering::SeqCst) {
                std::thread::sleep(RETRY_EVERY);
                if !alive.load(Ordering::SeqCst) {
                    break;
                }
                let events = lock(&inner).retry_stale();
                if alive.load(Ordering::SeqCst) {
                    events.into_iter().for_each(|e| sink2(e));
                }
            }
        });
    }

    pub fn set_sink(&mut self, sink: EventSink) {
        self.shared.set_sink(sink.clone());
        self.sink = Some(sink);
    }

    fn run<T>(&self, announce: bool, f: impl FnOnce(&mut Inner) -> Result<T>) -> Result<T> {
        self.run_on(None, announce, f)
    }

    fn run_doc<T>(
        &self,
        id: &str,
        announce: bool,
        f: impl FnOnce(&mut Inner) -> Result<T>,
    ) -> Result<T> {
        self.run_on(Some(id), announce, f)
    }

    fn run_on<T>(
        &self,
        doc: Option<&str>,
        announce: bool,
        f: impl FnOnce(&mut Inner) -> Result<T>,
    ) -> Result<T> {
        let (out, events) = {
            let mut g = self.lock();
            #[cfg(feature = "sync")]
            if g.applying
                && doc.is_none_or(|id| {
                    !matches!(
                        g.store.nodes.get(id).map(|n| &n.data),
                        Some(NodeData::Doc(_))
                    )
                })
            {
                let _ = g.rescan();
            }
            let rescans = g.codex.rescans;
            let out = f(&mut g);
            match doc {
                Some(id) if g.codex.rescans == rescans => g.sync_codex_doc(id, announce),
                _ => g.sync_codex(announce),
            }
            (out, g.take_codex_events())
        };
        if let Some(sink) = &self.sink {
            events.into_iter().for_each(|e| sink(e));
        }
        out
    }

    pub fn flush(&self) -> Result<()> {
        self.shared.flush()
    }

    pub fn close(mut self) -> Result<()> {
        self.retire_conflicts();
        self.alive.store(false, Ordering::SeqCst);
        self.watcher.take();
        Ok(())
    }

    pub(crate) fn retire_conflicts(&self) {
        self.lock().conflicts_active = false;
    }

    #[cfg(feature = "sync")]
    pub(crate) fn set_open_binding(
        &self,
        binding: crate::core::model::OpenBinding,
        root_key: &str,
    ) {
        let mut inner = self.lock();
        inner.open.binding = binding;
        let key =
            serde_json::to_vec(&(root_key, &inner.config.id)).expect("project key is serializable");
        inner.warning_key = Some(crate::core::store::hash(&key));
    }

    #[cfg(feature = "sync")]
    pub(crate) fn root_warning_context(
        &self,
    ) -> (crate::core::model::ProjectOpenContext, Option<String>) {
        let inner = self.lock();
        (inner.open.clone(), inner.warning_key.clone())
    }

    pub fn set_clock(&mut self, clock: Clock) {
        let mut g = self.lock();
        g.session = Session::new(clock());
        g.clock = clock.clone();
        drop(g);
        self.shared.set_clock(clock);
    }

    pub fn set_device(&mut self, device: &str) {
        let mut g = self.lock();
        if g.device.as_deref() != Some(device) {
            g.device = Some(device.to_string());
            g.session.clear_today();
        }
        drop(g);
        self.shared.set_device(device);
    }

    pub fn shared(&self) -> Arc<Shared> {
        self.shared.clone()
    }

    pub fn targets_set(&mut self, targets: &Targets) -> Result<ProjectInfo> {
        let mut g = self.lock();
        g.targets_set(targets)?;
        Ok(g.snapshot().project)
    }

    pub fn session_status(&self, mode: SessionMode) -> Result<SessionStatus> {
        self.lock().session_status(mode)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        use std::sync::atomic::Ordering;
        self.shared.waiters.fetch_add(1, Ordering::SeqCst);
        let guard = lock(&self.inner);
        self.shared.waiters.fetch_sub(1, Ordering::SeqCst);
        guard
    }

    pub fn root(&self) -> PathBuf {
        self.lock().disk.root.clone()
    }

    pub fn snapshot(&self) -> Result<ProjectSnapshot> {
        Ok(self.lock().snapshot())
    }

    pub fn view_complete(&self) -> bool {
        !self.lock().stale
    }

    pub fn binder_tree(&self) -> Result<BinderTree> {
        Ok(self.lock().store.tree())
    }

    pub fn node_create(
        &mut self,
        parent: &str,
        kind: NodeKind,
        title: &str,
        index: Option<u32>,
        template: Option<&str>,
    ) -> Result<CreatedNode> {
        self.run(true, |g| {
            let id = g.node_create(parent, kind, title, index, template, None)?;
            Ok(CreatedNode {
                id,
                tree: g.store.tree(),
            })
        })
    }

    pub fn node_move(&mut self, id: &str, parent: &str, index: u32) -> Result<BinderTree> {
        self.run(true, |g| {
            g.node_move(id, parent, index)?;
            Ok(g.store.tree())
        })
    }

    pub fn node_rename(&mut self, id: &str, title: &str) -> Result<BinderTree> {
        self.run(true, |g| {
            g.node_rename(id, title)?;
            Ok(g.store.tree())
        })
    }

    pub fn node_rename_file(&mut self, id: &str) -> Result<BinderTree> {
        self.run(true, |g| {
            g.node_rename_file(id)?;
            Ok(g.store.tree())
        })
    }

    pub fn node_trash(&mut self, id: &str) -> Result<BinderTree> {
        self.run(true, |g| {
            g.node_trash(id)?;
            Ok(g.store.tree())
        })
    }

    pub fn node_restore(&mut self, id: &str) -> Result<BinderTree> {
        self.run(true, |g| {
            g.node_restore(id)?;
            Ok(g.store.tree())
        })
    }

    pub fn doc_read(&self, id: &str) -> Result<DocRead> {
        self.run_doc(id, true, |g| g.doc_read(id))
    }

    pub fn doc_write(&mut self, id: &str, body: &str, base_hash: &str) -> Result<WriteResult> {
        let result = self.run_doc(id, true, |g| g.doc_write(id, body, base_hash))?;
        if let WriteResult::Conflict { saved_to, .. } = &result {
            self.shared.emit_conflicts(std::slice::from_ref(saved_to));
        }
        Ok(result)
    }

    pub fn doc_set_meta(&mut self, id: &str, patch: &MetaPatch) -> Result<DocMeta> {
        self.run_doc(id, true, |g| g.doc_set_meta(id, patch))
    }

    pub fn recovery_save(&mut self, id: &str, title: &str, body: &str) -> Result<String> {
        self.lock().recovery_save(id, title, body)
    }

    pub fn handle_fs_events(&self, paths: &[PathBuf]) -> Vec<CoreEvent> {
        self.lock().handle_fs_events(paths)
    }

    pub fn external_changed(&self, paths: &[PathBuf]) -> Vec<CoreEvent> {
        self.lock().external_changed(paths)
    }

    pub fn retry_stale(&self) -> Vec<CoreEvent> {
        self.lock().retry_stale()
    }
}

fn lock(m: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    #[cfg(all(test, feature = "sync"))]
    let _wait = crate::sync::command_timing_tests::waits::Wait::ProjectLock.measure();
    m.lock().unwrap_or_else(|poisoned| {
        #[allow(unused_mut)]
        let mut g = poisoned.into_inner();
        #[cfg(feature = "sync")]
        {
            g.disk.reacting = 0;
            g.disk.receiving_events = false;
        }
        g
    })
}

fn parse_config(disk: &Disk, raw: &[u8]) -> Result<ProjectFile> {
    let config = format::project_from_yaml(raw).map_err(|m| disk.format_err(PROJECT_FILE, m))?;
    if config.id.trim().is_empty() {
        return Err(disk.format_err(PROJECT_FILE, "missing `id`".into()));
    }
    Ok(config)
}

impl Inner {
    fn snapshot(&self) -> ProjectSnapshot {
        let root = &self.disk.root;
        let title = if self.config.title.trim().is_empty() {
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            self.config.title.clone()
        };
        ProjectSnapshot {
            open: Some(self.open.clone()),
            project: ProjectInfo {
                id: self.config.id.clone(),
                title,
                format: self.config.format,
                root: root.to_string_lossy().into_owned(),
                lang: self.config.lang.clone(),
                targets: self.config.targets(),
                labels: self.config.label_defs(),
                statuses: self.config.status_defs(),
                fields: self.config.field_defs(),
                plotlines: self.config.plotline_defs(),
                logline: plot::text_entry(&self.config, "logline"),
                synopsis: plot::text_entry(&self.config, "synopsis"),
                plot: plot::plot_config(&self.config),
                codex_kinds: self.custom_kinds(),
            },
            tree: self.store.tree(),
        }
    }

    pub(super) fn custom_kinds(&self) -> Vec<crate::core::model::CodexKindDef> {
        let dirs: Vec<String> = self
            .store
            .nodes
            .values()
            .filter(|n| !n.in_trash && n.kind() == crate::core::model::NodeKind::Doc)
            .filter_map(|n| crate::core::codex::custom_of_path(&n.path))
            .collect();
        crate::core::codex::kinds::resolve(&self.config.codex_kind_defs(), &dirs)
    }

    fn rescan(&mut self) -> Option<DocStore> {
        #[cfg(feature = "sync")]
        self.disk.react_begin();
        let out = self.rescan_inner();
        #[cfg(feature = "sync")]
        self.disk.react_end();
        out
    }

    #[cfg(feature = "sync")]
    fn remember_titles(
        memo: &mut Vec<crate::core::store::TitleMemo>,
        remembered: Vec<crate::core::store::TitleMemo>,
    ) {
        for title in remembered {
            memo.retain(|entry| entry.path != title.path || entry.folder != title.folder);
            memo.push(title);
        }
        while memo.len() > TITLES_MEMO_MAX {
            memo.remove(0);
        }
    }

    fn rescan_inner(&mut self) -> Option<DocStore> {
        #[cfg(feature = "sync")]
        let scan = reconcile::scan_holding(
            &mut self.disk,
            SystemTime::now(),
            Some(&self.store),
            &self.opaque,
            &BTreeMap::new(),
        );
        #[cfg(not(feature = "sync"))]
        let scan = reconcile::scan(&mut self.disk, SystemTime::now(), Some(&self.store));
        match scan {
            Ok(scan) => {
                self.stale = scan.incomplete;
                self.codex.rescans += 1;
                #[cfg(feature = "sync")]
                for adopted in scan.adopted {
                    self.adopted_pending
                        .retain(|kept| kept.path != adopted.path);
                    self.adopted_pending.push(adopted);
                }
                #[cfg(feature = "sync")]
                {
                    let paths: std::collections::HashSet<&str> = scan
                        .store
                        .nodes
                        .values()
                        .map(|node| node.path.as_str())
                        .collect();
                    let remembered = self
                        .store
                        .nodes
                        .values()
                        .filter(|node| !paths.contains(node.path.as_str()))
                        .map(crate::core::store::TitleMemo::from)
                        .collect();
                    Self::remember_titles(&mut self.titles_memo, remembered);
                }
                Some(std::mem::replace(&mut self.store, scan.store))
            }
            Err(e) => {
                log(&format!(
                    "rescan failed, keeping the current view: {}",
                    self.disk.shown_err(&e)
                ));
                self.stale = true;
                None
            }
        }
    }

    fn node_fresh(&mut self, id: &str) -> Result<&crate::core::store::Node> {
        if self.stale && !self.store.nodes.contains_key(id) {
            self.rescan();
        }
        self.store.get(id)
    }

    fn refresh(&mut self, id: &str) -> Result<()> {
        let node = self.store.get(id)?;
        let path = node.path.clone();
        match node.kind() {
            NodeKind::Doc => {
                let bytes = self
                    .disk
                    .read_opt(&path)?
                    .ok_or_else(|| Error::NotFound(id.to_string()))?;
                self.set_doc(id, &path, &bytes)?;
            }
            NodeKind::Folder => {
                let file_path = format!("{path}/{FOLDER_FILE}");
                let Some(raw) = self.disk.read_opt(&file_path)? else {
                    return Ok(());
                };
                let file: FolderFile =
                    from_yaml(&raw).map_err(|m| self.disk.format_err(&file_path, m))?;
                self.store.get_mut(id)?.data = NodeData::Folder {
                    file,
                    raw,
                    synthetic: false,
                };
            }
        }
        Ok(())
    }

    fn edit_front(&mut self, id: &str, path: &str, edit: impl FnOnce(&mut Front)) -> Result<()> {
        self.edit_front_as(id, path, edit, false)
    }

    fn edit_front_moved(
        &mut self,
        id: &str,
        path: &str,
        edit: impl FnOnce(&mut Front),
    ) -> Result<()> {
        self.edit_front_as(id, path, edit, true)
    }

    fn edit_front_as(
        &mut self,
        id: &str,
        path: &str,
        edit: impl FnOnce(&mut Front),
        moved: bool,
    ) -> Result<()> {
        let node = self.store.get(id)?;
        let entry_kind = codex::entry_kind(node);
        match &node.data {
            NodeData::Doc(_) => {
                let bytes = self.disk.read(path)?;
                let (s, old) =
                    frontmatter::parse(&bytes).map_err(|m| self.disk.format_err(path, m))?;
                let mut new = old.clone();
                edit(&mut new);
                if new != old {
                    let order = match entry_kind {
                        Some(_) => crate::core::codex::ENTRY_ORDER,
                        None => frontmatter::FRONT_ORDER,
                    };
                    let shown = self.disk.shown(path);
                    let out = frontmatter::edit_doc_lines_in(&bytes, &old, &new, order)
                        .unwrap_or_else(|| {
                            log(&format!("{shown}: frontmatter re-serialised"));
                            let block = match entry_kind {
                                Some(k) => crate::core::codex::entry_block(&new, k, &node.title()),
                                None => new.to_block(),
                            };
                            [block.as_slice(), s.body].concat()
                        });
                    self.disk.write(path, &out)?;
                }
            }
            NodeData::Folder { .. } if crate::core::codex::is_codex_path(&node.path) => {
                return Err(Error::Invalid("Codex folders have no metadata".into()));
            }
            NodeData::Folder { .. } if research::is_research_node(node) => {
                return Err(Error::Invalid("the research folder has no metadata".into()));
            }
            NodeData::Folder { file: mem, .. } => {
                let file_path = format!("{path}/{FOLDER_FILE}");
                let (old, raw) = match self.disk.read_opt(&file_path)? {
                    Some(raw) => {
                        let file: FolderFile =
                            from_yaml(&raw).map_err(|m| self.disk.format_err(&file_path, m))?;
                        (file, Some(raw))
                    }
                    None => (
                        FolderFile {
                            order: node.children.clone(),
                            ..mem.clone()
                        },
                        None,
                    ),
                };
                let mut new = old.clone();
                edit(&mut new.front);
                match raw {
                    None => {
                        if self.holds_missing_folder_file() {
                            if moved {
                                return Ok(());
                            }
                            return Err(Error::Waiting(FIRST_SYNC_WAIT));
                        }
                        self.disk.write(&file_path, &new.to_bytes())?
                    }
                    Some(raw) if new != old => {
                        let shown = self.disk.shown(&file_path);
                        let out = folder_lines(&raw, &old, &new).unwrap_or_else(|| {
                            log(&format!("{shown} re-serialised"));
                            new.to_bytes()
                        });
                        self.disk.write(&file_path, &out)?;
                    }
                    Some(_) => {}
                }
            }
        }
        Ok(())
    }

    fn holds_missing_folder_file(&self) -> bool {
        self.disk.awaits_first_sync
    }

    fn write_order(&mut self, folder: &str, order: &[String]) -> Result<()> {
        let node = self.store.get(folder)?;
        if crate::core::codex::is_codex_path(&node.path) || research::is_research_node(node) {
            return Ok(());
        }
        let path = format!("{}/{FOLDER_FILE}", node.path);
        let bytes = match self.disk.read_opt(&path)? {
            Some(raw) => {
                let bytes = match format::replace_order_line(&raw, order) {
                    Some(b) => b,
                    None => {
                        let mut file: FolderFile =
                            from_yaml(&raw).map_err(|m| self.disk.format_err(&path, m))?;
                        file.order = order.to_vec();
                        file.to_bytes()
                    }
                };
                if bytes == raw {
                    return Ok(());
                }
                bytes
            }
            None => {
                let NodeData::Folder { file, .. } = &node.data else {
                    return Err(Error::Invalid(format!("{folder} is not a folder")));
                };
                if self.holds_missing_folder_file() {
                    return Ok(());
                }
                let file = FolderFile {
                    order: order.to_vec(),
                    ..file.clone()
                };
                log(&format!("wrote the missing {}", self.disk.shown(&path)));
                file.to_bytes()
            }
        };
        self.disk.write(&path, &bytes)?;
        if let Some(NodeData::Folder { synthetic, .. }) =
            self.store.nodes.get_mut(folder).map(|n| &mut n.data)
        {
            *synthetic = false;
        }
        Ok(())
    }

    fn doc_read(&mut self, id: &str) -> Result<DocRead> {
        self.node_fresh(id)?.doc()?;
        self.refresh(id)?;
        let node = self.store.get(id)?;
        let doc = node.doc()?;
        Ok(DocRead {
            meta: node.meta(),
            body: doc.body.clone(),
            hash: doc.hash.clone(),
        })
    }

    fn doc_write(&mut self, id: &str, body: &str, base_hash: &str) -> Result<WriteResult> {
        let node = self.node_fresh(id)?;
        node.doc()?;
        let path = node.path.clone();
        let bytes = match self.disk.read_opt(&path) {
            Err(Error::Busy(_)) => return Ok(WriteResult::Busy),
            other => other?.ok_or_else(|| Error::NotFound(id.to_string()))?,
        };
        let s = frontmatter::split_doc(&bytes);
        let disk_hash = hash(s.body);
        if s.body == body.as_bytes() {
            self.set_doc(id, &path, &bytes)?;
            return Ok(WriteResult::Written {
                hash: disk_hash,
                counts: self.store.counts_of(id),
                sync_save: None,
            });
        }
        if disk_hash != base_hash {
            let saved_to = self.save_conflict(id, &path, &bytes)?;
            self.set_doc(id, &path, &bytes)?;
            return Ok(WriteResult::Conflict {
                theirs_hash: disk_hash,
                saved_to,
            });
        }
        let gap = if s.has_frontmatter && !s.prefix.ends_with(b"\n") && !body.is_empty() {
            s.newline.as_bytes()
        } else {
            b""
        };
        let out = [s.prefix, gap, body.as_bytes()].concat();
        let before = match self.store.get(id)?.doc() {
            Ok(d) if d.hash == disk_hash => d.counts,
            _ => crate::core::counts::count(&String::from_utf8_lossy(s.body)),
        };
        match self.disk.write(&path, &out) {
            Ok(()) => {}
            Err(Error::Busy(_)) => return Ok(WriteResult::Busy),
            Err(e) => return Err(e),
        }
        self.set_doc(id, &path, &out)?;
        let counts = self.store.counts_of(id);
        let node = self.store.get(id)?;
        let book = !codex::is_entry(node) && !research::is_research_node(node);
        if book {
            self.record_write(id, Delta::between(before, counts));
        }
        Ok(WriteResult::Written {
            hash: hash(body.as_bytes()),
            counts,
            #[cfg(feature = "sync")]
            sync_save: (self.disk.opened_bound && !kalem_sync_engine::paths::never_sync(&path))
                .then(|| self.sync_save_stamp()),
            #[cfg(not(feature = "sync"))]
            sync_save: None,
        })
    }

    fn write_body(&mut self, id: &str, body: &[u8]) -> Result<Option<DocChange>> {
        let node = self.node_fresh(id)?;
        node.doc()?;
        let path = node.path.clone();
        let bytes = self
            .disk
            .read_opt(&path)?
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        let s = frontmatter::split_doc(&bytes);
        if s.body == body {
            self.set_doc(id, &path, &bytes)?;
            return Ok(None);
        }
        let gap = if s.has_frontmatter && !s.prefix.ends_with(b"\n") && !body.is_empty() {
            s.newline.as_bytes()
        } else {
            b""
        };
        let out = [s.prefix, gap, body].concat();
        self.disk.write(&path, &out)?;
        self.set_doc(id, &path, &out)?;
        let doc = self.store.get(id)?.doc()?;
        Ok(Some(DocChange {
            id: id.to_string(),
            hash: doc.hash.clone(),
            counts: doc.counts,
        }))
    }

    fn flush_past_rows(&mut self) {
        let now = (self.clock)();
        let rows = self.session.take_past(now);
        if let Err(rows) = self.append_rows(rows) {
            self.session.requeue(rows);
        }
    }

    fn record_write(&mut self, id: &str, delta: Delta) {
        let now = (self.clock)();
        let rows = self.session.record(id, delta, now);
        if let Err(rows) = self.append_rows(rows) {
            self.session.requeue(rows);
        }
    }

    fn flush_stats(&mut self) {
        self.flush_stats_with(false);
    }

    fn flush_stats_live(&mut self) {
        self.flush_stats_with(true);
    }

    fn flush_stats_with(&mut self, requeue_on_error: bool) {
        let mut rows = self.session.drain();
        let delays = self.disk.fs.retry_delays().to_vec();
        for delay in std::iter::once(None).chain(delays.into_iter().map(Some)) {
            if let Some(d) = delay {
                std::thread::sleep(d);
            }
            match self.append_rows(rows) {
                Ok(()) => return,
                Err(failed) => rows = failed,
            }
        }
        if requeue_on_error {
            self.session.requeue(rows);
        } else {
            log(&format!("{} stats rows lost on close", rows.len()));
        }
    }

    fn append_rows(&mut self, rows: Vec<Row>) -> std::result::Result<(), Vec<Row>> {
        if rows.is_empty() {
            return Ok(());
        }
        let Some(device) = self.device.clone() else {
            return Ok(());
        };
        if !matches!(self.disk.stat(PROJECT_FILE), Ok(Some(_))) {
            log(&format!(
                "{} stats rows not written: the project folder is gone",
                rows.len()
            ));
            return Ok(());
        }
        let path = stats::csv_path(&device);
        let result = (|| -> Result<()> {
            if self
                .disk
                .stat(&path)?
                .is_some_and(|e| e.size >= stats::CSV_ROTATE)
            {
                self.rotate_csv(&device, &path)?;
            }
            let mut text = String::new();
            let existing = self.disk.read_opt(&path)?;
            match &existing {
                None => {
                    self.disk.mkdir(STATS_DIR)?;
                    text.push_str(stats::CSV_HEADER);
                }
                Some(b) if b.iter().all(u8::is_ascii_whitespace) => {
                    text.push_str(stats::CSV_HEADER)
                }
                Some(b) if !b.ends_with(b"\n") => text.push('\n'),
                Some(_) => {}
            }
            text.extend(rows.iter().map(Row::to_csv));
            let mut whole = existing.unwrap_or_default();
            whole.extend_from_slice(text.as_bytes());
            self.disk.install_appended(&path, &whole)
        })();
        match result {
            Ok(()) => {
                self.session.flushed(&rows);
                Ok(())
            }
            Err(e) => {
                log(&format!(
                    "stats rows not written to {} (kept for later): {}",
                    self.disk.shown(&path),
                    self.disk.shown_err(&e)
                ));
                Err(rows)
            }
        }
    }

    fn rotate_csv(&mut self, device: &str, path: &str) -> Result<()> {
        let stamp = (self.clock)().format("%Y%m%d-%H%M").to_string();
        let to = (1..)
            .map(|n| match n {
                1 => stats::rotated_path(device, &stamp),
                n => stats::rotated_path(device, &format!("{stamp}-{n}")),
            })
            .find(|p| !matches!(self.disk.stat(p), Ok(Some(_))))
            .expect("an unbounded range always finds a free name");
        self.disk.rename(path, &to)
    }

    fn session_status(&mut self, mode: SessionMode) -> Result<SessionStatus> {
        let now = (self.clock)();
        let (since, session) = match mode {
            SessionMode::AppOpened => (self.session.opened_at, self.session.since_open()),
            SessionMode::Midnight => {
                let midnight = stats::local_midnight(now);
                let flushed = match self.session.today(midnight) {
                    Some(sum) => sum,
                    None => {
                        let sum = self.csv_day(midnight)?;
                        self.session.set_today(midnight, sum);
                        sum
                    }
                };
                (midnight, flushed.plus(self.session.pending_since(midnight)))
            }
        };
        Ok(SessionStatus {
            project: self.store.manuscript_counts(),
            session: session.clamped(),
            mode,
            since: stats::iso(since),
        })
    }

    fn csv_day(&self, midnight: chrono::DateTime<chrono::FixedOffset>) -> Result<Delta> {
        let Some(device) = &self.device else {
            return Ok(Delta::default());
        };
        let mut files = vec![stats::csv_path(device)];
        let day = midnight.format("%Y%m%d").to_string();
        if self.disk.stat(STATS_DIR)?.is_some() {
            for e in self.disk.list(STATS_DIR)? {
                if stats::csv_device(&e.name) == Some(device.as_str())
                    && stats::rotated_day(&e.name).is_some_and(|d| d >= day.as_str())
                {
                    files.push(format!("{STATS_DIR}/{}", e.name));
                }
            }
        }
        let mut sum = Delta::default();
        for f in files {
            if let Some(b) = self.disk.read_opt(&f)? {
                sum = sum.plus(stats::sum_day(&String::from_utf8_lossy(&b), midnight));
            }
        }
        Ok(sum)
    }

    fn targets_set(&mut self, targets: &Targets) -> Result<()> {
        if targets.project == Some(0) || targets.session == Some(0) {
            return Err(Error::Invalid("a target must be a positive number".into()));
        }
        let raw = self.disk.read(PROJECT_FILE)?;
        let mut config = parse_config(&self.disk, &raw)?;
        config.targets = format::TargetsFile {
            project: targets.project,
            session: targets.session,
            unit: targets.unit,
            extra: std::mem::take(&mut config.targets.extra),
        };
        let bytes = format::replace_targets_line(&raw, &config.targets)
            .filter(|b| format::project_from_yaml(b).is_ok_and(|c| c == config))
            .unwrap_or_else(|| {
                log("kalem.yaml: targets line not editable in place, rewriting the file");
                format::to_yaml(&config).into_bytes()
            });
        if bytes != raw {
            self.disk.write(PROJECT_FILE, &bytes)?;
        }
        self.config = config;
        Ok(())
    }

    fn set_doc(&mut self, id: &str, path: &str, bytes: &[u8]) -> Result<()> {
        let entry = match parse_doc(&self.disk, path, bytes) {
            Ok(e) => e,
            Err(Error::Format { .. }) => {
                let s = frontmatter::split_doc(bytes);
                let NodeData::Doc(old) = &self.store.get(id)?.data else {
                    return Ok(());
                };
                let body = String::from_utf8_lossy(s.body).into_owned();
                DocEntry {
                    hash: hash(s.body),
                    ..DocEntry::new(s.prefix.to_vec(), old.front.clone(), body)
                }
            }
            Err(e) => return Err(e),
        };
        self.store.get_mut(id)?.data = NodeData::Doc(entry);
        Ok(())
    }

    fn save_conflict(&mut self, id: &str, path: &str, bytes: &[u8]) -> Result<String> {
        self.disk.mkdir(CONFLICTS_DIR)?;
        let name = path.rsplit('/').next().unwrap_or(path);
        let stem = name.strip_suffix(".md").unwrap_or(name);
        let secs = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let want = format!("{stem}.{}.{secs}.theirs", naming::safe_part(id));
        let file = naming::unique_name(&want, ".md", &self.disk.names(CONFLICTS_DIR)?);
        let rel = format!("{CONFLICTS_DIR}/{file}");
        self.disk.write(&rel, bytes)?;
        log(&format!("conflict on {path}: disk version saved to {rel}"));
        Ok(rel.nfc().collect())
    }

    fn recovery_save(&mut self, id: &str, title: &str, body: &str) -> Result<String> {
        self.disk.mkdir(RECOVERY_DIR)?;
        let secs = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let want = format!(
            "{}.{}.{secs}",
            naming::stem_for_title(title),
            naming::safe_part(id)
        );
        let file = naming::unique_name(&want, ".md", &self.disk.names(RECOVERY_DIR)?);
        let rel = format!("{RECOVERY_DIR}/{file}");
        self.disk.write(&rel, body.as_bytes())?;
        log(&format!("unsaved text of {id} saved to {rel}"));
        Ok(rel.nfc().collect())
    }

    fn doc_set_meta(&mut self, id: &str, patch: &MetaPatch) -> Result<DocMeta> {
        let path = self.store.get(id)?.path.clone();
        let in_step = self.dates_in_step(id, patch)?;
        let patch = in_step.as_ref().unwrap_or(patch);
        self.edit_front(id, &path, |f| f.apply(patch))?;
        self.refresh(id)?;
        Ok(self.store.get(id)?.meta())
    }

    fn node_rename(&mut self, id: &str, title: &str) -> Result<()> {
        let title = clean_title(title)?;
        let path = self.store.get(id)?.path.clone();
        self.edit_front(id, &path, |f| f.title = Some(title))?;
        self.refresh(id)
    }

    fn handle_fs_events(&mut self, paths: &[PathBuf]) -> Vec<CoreEvent> {
        let root = self.disk.root.clone();
        let canonical = std::fs::canonicalize(&root).ok();
        let paths: Vec<PathBuf> = paths
            .iter()
            .map(|p| under_root(&root, canonical.as_deref(), p))
            .collect();
        let paths = &paths[..];
        let revisions = self.revision_events(paths, EventSource::Watcher);
        let mut events = self.handle_project_events(paths, EventSource::Watcher);
        events.extend(revisions);
        events
    }

    fn external_changed(&mut self, paths: &[PathBuf]) -> Vec<CoreEvent> {
        #[cfg(feature = "sync")]
        {
            self.disk.receiving_events = true;
        }
        let revisions = self.revision_events(paths, EventSource::SyncApply);
        let mut events = self.handle_project_events(paths, EventSource::SyncApply);
        events.extend(revisions);
        #[cfg(feature = "sync")]
        {
            self.disk.receiving_events = false;
        }
        events
    }

    fn handle_project_events(&mut self, paths: &[PathBuf], source: EventSource) -> Vec<CoreEvent> {
        #[cfg(feature = "sync")]
        self.disk.react_begin();
        let events = self.handle_project_events_inner(paths, source);
        #[cfg(feature = "sync")]
        self.disk.react_end();
        events
    }

    fn handle_project_events_inner(
        &mut self,
        paths: &[PathBuf],
        source: EventSource,
    ) -> Vec<CoreEvent> {
        let root = self.disk.root.clone();
        let fs = self.disk.fs.clone();
        let sync = source == EventSource::SyncApply;
        let relevant: Vec<&PathBuf> = paths
            .iter()
            .filter(|p| {
                !is_ignored(&root, p) && (sync || !self.disk.writes.is_ours(fs.as_ref(), p))
            })
            .collect();
        if relevant.is_empty() {
            return Vec::new();
        }
        #[cfg(feature = "sync")]
        if source == EventSource::Watcher {
            for p in &relevant {
                if let Ok(rel) = p.strip_prefix(&root) {
                    self.disk
                        .notify_external(&rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        self.disk.changed();
        let mut events = Vec::new();
        let rels: Vec<String> = relevant
            .iter()
            .filter_map(|p| p.strip_prefix(&root).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect();
        let now = (self.clock)();
        let moved = if source == EventSource::SyncApply {
            Vec::new()
        } else {
            conflicts::sweep_paths(&mut self.disk, &rels, now)
        };
        events.extend(
            self.conflict_events(
                &moved
                    .iter()
                    .map(|(_, copy)| copy.clone())
                    .collect::<Vec<_>>(),
            ),
        );
        let relevant: Vec<&PathBuf> = relevant
            .into_iter()
            .filter(|p| {
                !moved
                    .iter()
                    .any(|(original, _)| self.disk.abs(original) == **p)
            })
            .collect();
        if relevant.is_empty() {
            return events;
        }
        let config_path = root.join(PROJECT_FILE);
        let collections_path = root.join(collections::COLLECTIONS_FILE);
        let assets_dir = root.join(crate::core::assets::ASSETS_DIR);
        let is_asset = |p: &PathBuf| p.starts_with(&assets_dir);
        let mut reloaded = false;
        if relevant.iter().any(|p| **p == config_path) {
            match self.reload_config() {
                Ok(changed) => reloaded = changed,
                Err(e) => log(&format!(
                    "kalem.yaml not reloaded: {}",
                    self.disk.shown_err(&e)
                )),
            }
        }
        if relevant
            .iter()
            .any(|p| **p != config_path && **p != collections_path && !is_asset(p))
        {
            events.extend(self.rescan_and_diff());
        }
        if relevant.iter().any(|p| is_asset(p)) {
            match self.assets_list() {
                Ok(list) => events.push(CoreEvent::Assets(list)),
                Err(e) => log(&format!("assets not listed: {}", self.disk.shown_err(&e))),
            }
        }
        if research::research_changes(&root, &relevant) {
            match self.research_list() {
                Ok(list) => events.push(CoreEvent::Research(list)),
                Err(e) => log(&format!("research not listed: {}", self.disk.shown_err(&e))),
            }
        }
        if reloaded {
            events.push(CoreEvent::Reloaded(Box::new(self.snapshot())));
        }
        if relevant
            .iter()
            .any(|p| **p == root.join(crate::core::timeline::TIMELINE_FILE))
        {
            events.push(CoreEvent::Timeline);
        }
        if relevant.iter().any(|p| **p == collections_path) {
            let shown = self.collections_list();
            let list = shown.unwrap_or_else(|e| {
                log(&format!(
                    "{}: {}",
                    collections::COLLECTIONS_FILE,
                    self.disk.shown_err(&e)
                ));
                Vec::new()
            });
            events.push(CoreEvent::Collections(list));
        }
        self.sync_codex(true);
        events.extend(self.take_codex_events());
        events
    }

    fn rescan_and_diff(&mut self) -> Vec<CoreEvent> {
        let Some(old) = self.rescan() else {
            return Vec::new();
        };
        diff(&old, &self.store)
            .into_iter()
            .map(CoreEvent::External)
            .collect()
    }

    #[cfg(feature = "sync")]
    fn rescan_and_diff_checked(&mut self) -> Option<(Vec<CoreEvent>, Vec<AdoptedFile>)> {
        let old = self.rescan()?;
        let adopted = std::mem::take(&mut self.adopted_pending);
        Some((
            diff(&old, &self.store)
                .into_iter()
                .map(CoreEvent::External)
                .collect(),
            adopted,
        ))
    }

    #[cfg(feature = "sync")]
    fn requeue_adopted(&mut self, adopted: Vec<AdoptedFile>) {
        let waiting = std::mem::take(&mut self.adopted_pending);
        let mut older: Vec<AdoptedFile> = adopted
            .into_iter()
            .filter(|file| !waiting.iter().any(|kept| kept.path == file.path))
            .collect();
        older.extend(waiting);
        self.adopted_pending = older;
    }

    fn retry_stale(&mut self) -> Vec<CoreEvent> {
        if !self.stale {
            return Vec::new();
        }
        let mut events = self.rescan_and_diff();
        self.sync_codex(true);
        events.extend(self.take_codex_events());
        events
    }

    fn reload_config(&mut self) -> Result<bool> {
        let raw = self.disk.read(PROJECT_FILE)?;
        let config = parse_config(&self.disk, &raw)?;
        let changed = config != self.config;
        self.config = config;
        Ok(changed)
    }
}

fn parse_doc(disk: &Disk, path: &str, bytes: &[u8]) -> Result<DocEntry> {
    let (s, front) = frontmatter::parse(bytes).map_err(|m| disk.format_err(path, m))?;
    let body = std::str::from_utf8(s.body)
        .map_err(|_| disk.format_err(path, "body is not valid UTF-8".into()))?;
    Ok(DocEntry::new(s.prefix.to_vec(), front, body.to_string()))
}

fn folder_lines(file: &[u8], old: &FolderFile, new: &FolderFile) -> Option<Vec<u8>> {
    if old.order != new.order {
        return None;
    }
    let text = std::str::from_utf8(file).ok()?;
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let out = frontmatter::edit_yaml_lines(text, nl, &old.front, &new.front)?;
    let back: FolderFile = from_yaml(out.as_bytes()).ok()?;
    (back == *new).then(|| out.into_bytes())
}

fn clean_title(title: &str) -> Result<String> {
    let t = title.trim();
    if t.is_empty() {
        return Err(Error::Invalid("the title is empty".into()));
    }
    Ok(t.to_string())
}
