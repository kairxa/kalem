use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use super::Shared;
use crate::fs::{ProjectFs, is_dir_open_error};
use crate::log;

const ATTEMPTS: usize = 3;

const RENAME_WAIT: Duration = Duration::from_millis(1);
const RENAME_WAITS: usize = 20;

#[derive(Default)]
pub struct MoveSeq(AtomicU64);

pub struct MoveGuard<'a>(&'a MoveSeq);

impl MoveSeq {
    pub fn begin(&self) -> MoveGuard<'_> {
        self.0.fetch_add(1, Ordering::SeqCst);
        MoveGuard(self)
    }

    fn load(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

impl Drop for MoveGuard<'_> {
    fn drop(&mut self) {
        self.0.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settle {
    Settled,
    NotNow(NotNowReason),
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotNowReason {
    FolderUnopenable(Option<String>),
    Busy,
}

enum Walk {
    Done,
    Void,
    NotNow(Option<String>),
    Refused,
}

pub(crate) struct Settler {
    fs: Arc<dyn ProjectFs>,
    root: PathBuf,
    moves: Arc<MoveSeq>,
    refused: AtomicBool,
    pass: Mutex<()>,
    parent_flushed: AtomicBool,
    parent_warned: AtomicBool,
    #[cfg(any(test, feature = "test-hooks"))]
    pub plants: SettlePlants,
}

#[cfg(any(test, feature = "test-hooks"))]
#[derive(Default)]
pub struct SettlePlants {
    pub skip: AtomicBool,
    pub ignore_moves: AtomicBool,
    pub not_found_settles: AtomicBool,
    pub forget_refusal: AtomicBool,
    pub flush_files: AtomicBool,
}

#[cfg(any(test, feature = "test-hooks"))]
fn planted(flag: &AtomicBool) -> bool {
    flag.load(Ordering::SeqCst)
}

impl Settler {
    pub(crate) fn new(fs: Arc<dyn ProjectFs>, root: PathBuf, moves: Arc<MoveSeq>) -> Self {
        Self {
            fs,
            root,
            moves,
            refused: AtomicBool::new(false),
            pass: Mutex::new(()),
            parent_flushed: AtomicBool::new(false),
            parent_warned: AtomicBool::new(false),
            #[cfg(any(test, feature = "test-hooks"))]
            plants: SettlePlants::default(),
        }
    }

    pub(crate) fn refused(&self) -> bool {
        self.refused.load(Ordering::SeqCst)
    }

    pub(crate) fn settle(&self) -> Settle {
        if self.refused() {
            return Settle::Refused;
        }
        #[cfg(any(test, feature = "test-hooks"))]
        if planted(&self.plants.skip) {
            return Settle::Settled;
        }
        if !cfg!(unix) {
            return Settle::Settled;
        }
        let _pass = self.pass.lock().unwrap_or_else(PoisonError::into_inner);
        if self.refused() {
            return Settle::Refused;
        }
        for _ in 0..ATTEMPTS {
            let Some(before) = self.even_moves() else {
                continue;
            };
            #[cfg(any(test, feature = "test-hooks"))]
            let crossed_counts = planted(&self.plants.ignore_moves);
            #[cfg(not(any(test, feature = "test-hooks")))]
            let crossed_counts = false;
            match self.walk() {
                Walk::Done if crossed_counts || self.moves.load() == before => {
                    return Settle::Settled;
                }
                Walk::Done | Walk::Void => {}
                Walk::NotNow(folder) => {
                    return Settle::NotNow(NotNowReason::FolderUnopenable(folder));
                }
                #[cfg(any(test, feature = "test-hooks"))]
                Walk::Refused if planted(&self.plants.forget_refusal) => {}
                Walk::Refused => {
                    self.refused.store(true, Ordering::SeqCst);
                    log(
                        "sync: the disk refused a folder flush; this book is held until it is opened again",
                    );
                    return Settle::Refused;
                }
            }
        }
        Settle::NotNow(NotNowReason::Busy)
    }

    fn even_moves(&self) -> Option<u64> {
        for _ in 0..RENAME_WAITS {
            let seen = self.moves.load();
            if seen.is_multiple_of(2) {
                return Some(seen);
            }
            std::thread::sleep(RENAME_WAIT);
        }
        None
    }

    fn flush_parent(&self) {
        if self.parent_flushed.load(Ordering::SeqCst) {
            return;
        }
        let Some(parent) = self.root.parent() else {
            return;
        };
        if self.fs.sync_dir(parent).is_ok() {
            self.parent_flushed.store(true, Ordering::SeqCst);
        } else if !self.parent_warned.swap(true, Ordering::SeqCst) {
            log("sync: the folder above the book could not be flushed; going on");
        }
    }

    fn walk(&self) -> Walk {
        self.flush_parent();
        let mut stack = vec![self.root.clone()];
        while let Some(dir) = stack.pop() {
            let entries = match self.fs.list(&dir) {
                Ok(entries) => entries,
                #[cfg(any(test, feature = "test-hooks"))]
                Err(e) if went_away(&e) && planted(&self.plants.not_found_settles) => {
                    continue;
                }
                Err(e) if went_away(&e) => return Walk::Void,
                Err(_) => return Walk::NotNow(relative_folder(&self.root, &dir)),
            };
            match self.fs.sync_dir(&dir) {
                Ok(()) => {}
                #[cfg(any(test, feature = "test-hooks"))]
                Err(e) if went_away(&e) && planted(&self.plants.not_found_settles) => {
                    continue;
                }
                Err(e) if went_away(&e) => return Walk::Void,
                Err(e) if is_dir_open_error(&e) => {
                    return Walk::NotNow(relative_folder(&self.root, &dir));
                }
                Err(_) => return Walk::Refused,
            }
            #[cfg(any(test, feature = "test-hooks"))]
            if planted(&self.plants.flush_files) {
                for entry in entries.iter().filter(|entry| entry.is_file) {
                    let _ = self.fs.sync_dir(&dir.join(&entry.name));
                }
            }
            stack.extend(
                entries
                    .into_iter()
                    .filter(|entry| entry.is_dir && entry.name != ".git")
                    .map(|entry| dir.join(entry.name)),
            );
        }
        Walk::Done
    }
}

pub(crate) fn relative_folder(root: &std::path::Path, dir: &std::path::Path) -> Option<String> {
    let rel = dir.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for component in rel.components() {
        match component {
            std::path::Component::Normal(part) => parts.push(part.to_str()?),
            _ => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn went_away(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

impl Shared {
    pub fn settle(&self) -> Settle {
        self.settler.settle()
    }

    pub fn flush_refused(&self) -> bool {
        self.settler.refused()
    }

    #[cfg(any(test, feature = "test-hooks"))]
    #[cfg_attr(
        not(unix),
        allow(dead_code, reason = "the model pins run on Unix only")
    )]
    pub fn settle_plants(&self) -> &SettlePlants {
        &self.settler.plants
    }

    #[cfg(any(test, feature = "test-hooks"))]
    #[cfg_attr(
        not(unix),
        allow(dead_code, reason = "the model pins run on Unix only")
    )]
    pub fn moves_for_test(&self) -> &MoveSeq {
        &self.settler.moves
    }
}

#[cfg(feature = "sync")]
mod door {
    use std::collections::BTreeMap;

    use kalem_sync_engine::local::{LocalError, LocalOp, LocalReply, LocalView, ReadFile};

    use super::Settle;
    use crate::project::Shared;

    const WITHHELD_APPLY: LocalError = LocalError::CheckpointFailed;

    impl Shared {
        pub fn held_while_refused(
            &self,
            op: &LocalOp,
            last: Option<&LocalView>,
        ) -> Option<Result<LocalReply, LocalError>> {
            if !self.settler.refused() || !leaves_through_the_door(op) {
                return None;
            }
            Some(match op {
                LocalOp::Scan { .. } => Ok(LocalReply::Scanned(self.held_scan(last))),
                LocalOp::Read(paths) => Ok(LocalReply::Read(no_bytes(paths))),
                LocalOp::StageFirstSync { .. } => Ok(LocalReply::FirstSyncStaged(false)),
                LocalOp::Apply(_) => Err(WITHHELD_APPLY),
                LocalOp::History(_) | LocalOp::CleanFirstSync(_) => unreachable!(),
            })
        }

        fn held_scan(&self, last: Option<&LocalView>) -> LocalView {
            if !self.is_open() {
                return super::super::syncapply::closed_view();
            }
            match last {
                Some(view) => LocalView {
                    stashes: BTreeMap::new(),
                    ..super::super::syncapply::withhold(view.clone())
                },
                None => self.held_listing(),
            }
        }

        pub fn settled(
            &self,
            reply: Result<LocalReply, LocalError>,
        ) -> Result<LocalReply, LocalError> {
            let Ok(reply) = reply else {
                return reply;
            };
            if !needs_settle(&reply) || self.settle() == Settle::Settled {
                return Ok(reply);
            }
            match reply {
                LocalReply::Scanned(view) => Ok(LocalReply::Scanned(self.withheld_view(view))),
                LocalReply::Read(files) => Ok(LocalReply::Read(
                    files
                        .into_iter()
                        .map(|file| ReadFile {
                            path: file.path,
                            bytes: None,
                        })
                        .collect(),
                )),
                LocalReply::FirstSyncStaged(_) => Ok(LocalReply::FirstSyncStaged(false)),
                LocalReply::Applied(_) => Err(WITHHELD_APPLY),
                other => Ok(other),
            }
        }

        fn withheld_view(&self, mut view: LocalView) -> LocalView {
            self.inner()
                .requeue_adopted(std::mem::take(&mut view.adopted));
            super::super::syncapply::withhold(view)
        }
    }

    fn leaves_through_the_door(op: &LocalOp) -> bool {
        !matches!(op, LocalOp::History(_) | LocalOp::CleanFirstSync(_))
    }

    fn needs_settle(reply: &LocalReply) -> bool {
        match reply {
            LocalReply::Scanned(view) => {
                !(view.files.is_empty()
                    && !view.complete
                    && view.adopted.is_empty()
                    && view.project_id.is_none())
            }
            LocalReply::Read(files) => files.iter().any(|file| file.bytes.is_some()),
            LocalReply::FirstSyncStaged(staged) => *staged,
            LocalReply::Applied(_) => true,
            _ => false,
        }
    }

    fn no_bytes(paths: &[String]) -> Vec<ReadFile> {
        paths
            .iter()
            .map(|path| ReadFile {
                path: path.clone(),
                bytes: None,
            })
            .collect()
    }
}

#[cfg(test)]
#[cfg(windows)]
mod l41_windows {
    use super::*;

    #[test]
    fn known_limit_l41_the_settle_pass_has_nothing_to_call_on_windows() {
        let tmp = tempfile::tempdir().unwrap();
        let fs = Arc::new(crate::volatile_fs::VolatileFs::new(tmp.path()));
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = calls.clone();
        fs.set_hook(Some(Arc::new(
            move |_: &'static str, _: &std::path::Path| {
                counter.fetch_add(1, Ordering::SeqCst);
            },
        )));
        let settler = Settler::new(fs.clone(), tmp.path().to_path_buf(), Arc::default());
        assert_eq!(settler.settle(), Settle::Settled);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "the pass touched the folder"
        );
    }
}
