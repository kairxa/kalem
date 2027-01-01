use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(feature = "sync")]
use super::format::KALEM_DIR;
use super::format::{self, FORMAT_VERSION, PROJECT_FILE, ProjectFile};
use super::naming;
use super::settle;
use crate::fs::{Entry, ProjectFs, io_err, is_busy};
use crate::store::hash;
use crate::watch::{Expect, SelfWrites};
use crate::{Error, Result, log};

pub type DiskHook = Arc<dyn Fn(&[&str]) + Send + Sync>;

pub struct Disk {
    pub(crate) fs: Arc<dyn ProjectFs>,
    pub(crate) root: PathBuf,
    pub(crate) writes: SelfWrites,
    pub(crate) changes: Arc<AtomicU64>,
    pub(crate) moves: Arc<settle::MoveSeq>,
    #[cfg(feature = "sync")]
    pub(crate) local_origin: crate::git::LocalOrigin,
    #[cfg(feature = "sync")]
    pub(crate) receiving_events: bool,
    pub onedrive: bool,
    pub kalem_sync: bool,
    pub awaits_first_sync: bool,
    pub opened_bound: bool,
    pub(crate) hook: Option<DiskHook>,
    pub(crate) hook_dead: bool,
    #[cfg(feature = "sync")]
    pub(crate) external: Option<DiskHook>,
    #[cfg(feature = "sync")]
    pub(crate) external_dead: bool,
    #[cfg(feature = "sync")]
    pub(crate) quiet: bool,
    #[cfg(feature = "sync")]
    pub(crate) reacting: u32,
}

pub(crate) const RENAME_HASH_MAX: u64 = 1024 * 1024;

impl Disk {
    pub(crate) fn shown(&self, path: &str) -> String {
        if self.kalem_sync {
            crate::shown::path(path)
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
            crate::shown::error(e)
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

    pub(crate) fn changed(&mut self) {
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

    pub(crate) fn notify(&mut self, rel: &str) {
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

    pub(crate) fn verify_no_symlink_ancestors(&self, rel: &str) -> Result<()> {
        if self
            .fs
            .is_link(&self.root)
            .map_err(|e| io_err(&self.root, e))?
        {
            return Err(Error::Invalid("project root is a symlink".into()));
        }
        if rel.is_empty() {
            return Ok(());
        }
        let mut cur = self.root.clone();
        for seg in rel.split('/') {
            if !naming::plain_segment(seg, cfg!(windows)) {
                return Err(Error::Invalid(format!(
                    "unsafe project path {}",
                    self.shown(rel)
                )));
            }
            cur.push(seg);
            if self.fs.is_link(&cur).map_err(|e| io_err(&cur, e))? {
                return Err(Error::Invalid(format!(
                    "symlink path refused: {}",
                    self.shown(rel)
                )));
            }
        }
        Ok(())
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
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) if is_busy(&e) => Err(Error::Busy(p)),
            Err(e) => Err(io_err(&p, e)),
        }
    }

    pub fn read_regular_max_opt(&self, rel: &str, max: u64) -> Result<Option<Vec<u8>>> {
        let p = self.checked_abs(rel)?;
        match self.fs.read_regular_max(&p, max) {
            Ok(b) if b.len() as u64 > max => Err(Error::BackupTooLarge),
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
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

    pub fn write(&mut self, rel: &str, bytes: &[u8]) -> Result<()> {
        let p = self.checked_abs(rel)?;
        self.fs.write_atomic(&p, bytes)?;
        self.record_write(rel, p, bytes);
        Ok(())
    }

    #[cfg(feature = "sync")]
    pub(crate) fn write_sync_payload(&mut self, rel: &str, bytes: &[u8]) -> Result<()> {
        let p = self.checked_abs(rel)?;
        self.fs.write_sync_payload_atomic(&p, bytes)?;
        self.record_write(rel, p, bytes);
        Ok(())
    }

    pub(crate) fn record_write(&mut self, rel: &str, path: PathBuf, bytes: &[u8]) {
        self.writes
            .record(path, Expect::File(hash(bytes), bytes.len() as u64));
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
                .map(|bytes| Expect::File(hash(&bytes), bytes.len() as u64))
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

pub(crate) fn parse_config(disk: &Disk, raw: &[u8]) -> Result<ProjectFile> {
    let config = format::project_from_yaml(raw).map_err(|m| disk.format_err(PROJECT_FILE, m))?;
    if config.format > FORMAT_VERSION {
        return Err(Error::UnsupportedVersion(format!(
            "project format version {} requires a newer version of Kalem (supported: {})",
            config.format, FORMAT_VERSION
        )));
    }
    if config.id.trim().is_empty() {
        return Err(disk.format_err(PROJECT_FILE, "missing `id`".into()));
    }
    Ok(config)
}

#[cfg(feature = "sync")]
fn is_kalem_rel(rel: &str) -> bool {
    rel == KALEM_DIR || rel.starts_with(".kalem/")
}
