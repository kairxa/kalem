use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;

use git2::{ErrorCode, ObjectType, Oid, Repository, RepositoryOpenFlags, Time, Tree};
use kalem_sync_engine::crypto::unicode::fold_path;
use kalem_sync_engine::paths::{never_sync, path_ok};

use crate::core::fs::with_background_io;
use crate::core::git::checkpoint::{CheckpointContext, CheckpointFacts, CheckpointProofError};
use crate::core::git::{MAX_FILE, checkpoint_repository};

pub(super) const ANCESTRY_PER_TURN: usize = 16;
const ENTRIES_PER_TURN: usize = 32;
const TREE: i32 = 0o040000;
const SYMLINK: i32 = 0o120000;
const GITLINK: i32 = 0o160000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::sync) enum Park {
    Binding,
    OutsideInterval,
    Unreadable,
    Proof(CheckpointProofError),
    Name(Vec<u8>),
    CaseTwin(String),
}

#[derive(Clone)]
pub(in crate::sync) struct CaptureReader {
    repo: Rc<Repository>,
    context: Rc<CheckpointContext>,
}

pub(in crate::sync) enum Discovery {
    Walking,
    Version(Oid, Result<TreeScan, Park>),
    Done,
}

pub(in crate::sync) struct Interval {
    reader: CaptureReader,
    start: Option<Oid>,
    next: Option<Oid>,
    ancestry: Vec<Oid>,
    reached_start: bool,
    failure: Option<Park>,
}

pub(in crate::sync) struct TreeScan {
    pub facts: CheckpointFacts,
    pub message: String,
    pub time: Time,
    repo: Rc<Repository>,
    stack: Vec<TreeFrame>,
    failure: Option<Park>,
}

struct TreeFrame {
    prefix: String,
    oid: Oid,
    next: usize,
    names: BTreeSet<String>,
}

#[derive(Debug, Eq, PartialEq)]
pub(in crate::sync) struct RawEntry {
    pub path: String,
    pub mode: i32,
    pub oid: Oid,
    pub size: Option<u64>,
}

impl RawEntry {
    pub(super) fn is_dir(&self) -> bool {
        self.mode == TREE
    }
}

pub(in crate::sync) enum TreeTurn {
    Entries(Vec<RawEntry>),
    Complete,
}

impl CaptureReader {
    pub(in crate::sync) fn open(
        root: &Path,
        git_dir: &Path,
        context: Rc<CheckpointContext>,
    ) -> Result<Self, Park> {
        with_background_io(|| {
            let repo = Repository::open_ext(
                git_dir,
                RepositoryOpenFlags::NO_SEARCH | RepositoryOpenFlags::NO_DOTGIT,
                std::iter::empty::<&Path>(),
            )
            .map_err(|_| Park::Unreadable)?;
            if checkpoint_repository(root, repo.path()).as_deref() != Some(context.repository()) {
                return Err(Park::Binding);
            }
            Ok(Self {
                repo: Rc::new(repo),
                context,
            })
        })
    }

    pub(in crate::sync) fn tip(&self) -> Result<Option<Oid>, Park> {
        with_background_io(|| match self.repo.head() {
            Ok(head) => head.target().map(Some).ok_or(Park::Unreadable),
            Err(error) if error.code() == ErrorCode::UnbornBranch => Ok(None),
            Err(_) => Err(Park::Unreadable),
        })
    }

    #[cfg(test)]
    pub(in crate::sync) fn interval(&self, end: Option<Oid>) -> Interval {
        self.resume_interval(self.context.start(), end)
    }

    pub(super) fn resume_interval(&self, start: Option<Oid>, end: Option<Oid>) -> Interval {
        Interval {
            reader: self.clone(),
            start: start.or(self.context.start()),
            next: end,
            ancestry: Vec::new(),
            reached_start: false,
            failure: None,
        }
    }

    pub(in crate::sync) fn publication_tree(&self, oid: Oid) -> Result<TreeScan, Park> {
        with_background_io(|| self.verified_tree(oid))
    }

    pub(in crate::sync) fn publication_blob(
        &self,
        oid: Oid,
        path: &str,
        size: u64,
    ) -> Result<Vec<u8>, Park> {
        let scan = self.publication_tree(oid)?;
        let blob = with_background_io(|| {
            let root = scan.stack.first().ok_or(Park::Unreadable)?.oid;
            let tree = self.repo.find_tree(root).map_err(|_| Park::Unreadable)?;
            let entry = tree
                .get_path(Path::new(path))
                .map_err(|_| Park::Unreadable)?;
            if !matches!(entry.filemode(), 0o100644 | 0o100755) {
                return Err(Park::Unreadable);
            }
            Ok(entry.id())
        })?;
        scan.blob(blob, size)
    }

    fn verified_tree(&self, oid: Oid) -> Result<TreeScan, Park> {
        let commit = self.repo.find_commit(oid).map_err(|_| Park::Unreadable)?;
        let facts = self
            .context
            .verify(&self.repo, &commit)
            .map_err(Park::Proof)?;
        let tree = commit.tree().map_err(|_| Park::Unreadable)?;
        Ok(TreeScan {
            facts,
            message: commit.message().map_err(|_| Park::Unreadable)?.to_owned(),
            time: commit.time(),
            repo: Rc::clone(&self.repo),
            stack: vec![TreeFrame::new(String::new(), tree.id())],
            failure: None,
        })
    }
}

impl Interval {
    pub(super) fn has_successor(&self) -> bool {
        !self.ancestry.is_empty()
    }

    pub(super) fn retry_tree(&self, oid: Oid) -> Result<TreeScan, Park> {
        with_background_io(|| self.reader.verified_tree(oid))
    }

    pub(in crate::sync) fn discovery_turn(&mut self) -> Result<Discovery, Park> {
        if let Some(error) = &self.failure {
            return Err(error.clone());
        }
        let result = with_background_io(|| self.advance());
        if let Err(error) = &result {
            self.failure = Some(error.clone());
        }
        result
    }

    fn advance(&mut self) -> Result<Discovery, Park> {
        if !self.reached_start {
            for _ in 0..ANCESTRY_PER_TURN {
                if self.next == self.start {
                    self.reached_start = true;
                    break;
                }
                let oid = self.next.ok_or(Park::OutsideInterval)?;
                let commit = self
                    .reader
                    .repo
                    .find_commit(oid)
                    .map_err(|_| Park::Unreadable)?;
                self.next = if commit.parent_count() == 0 {
                    None
                } else {
                    Some(commit.parent_id(0).map_err(|_| Park::Unreadable)?)
                };
                self.ancestry.push(oid);
            }
            if !self.reached_start {
                return Ok(Discovery::Walking);
            }
        }
        Ok(match self.ancestry.pop() {
            Some(oid) => Discovery::Version(oid, self.reader.verified_tree(oid)),
            None => Discovery::Done,
        })
    }
}

impl TreeScan {
    pub(in crate::sync) fn tree_turn(&mut self) -> Result<TreeTurn, Park> {
        self.turn_at_io(|| {})
    }

    pub(super) fn turn_at_io(&mut self, before_io: impl FnOnce()) -> Result<TreeTurn, Park> {
        if let Some(error) = &self.failure {
            return Err(error.clone());
        }
        let result = with_background_io(|| {
            before_io();
            self.advance()
        });
        if let Err(error) = &result {
            self.failure = Some(error.clone());
        }
        result
    }

    fn advance(&mut self) -> Result<TreeTurn, Park> {
        let mut entries = Vec::new();
        let mut loaded: Option<Tree<'_>> = None;
        for _ in 0..ENTRIES_PER_TURN {
            let Some(frame) = self.stack.last_mut() else {
                return if entries.is_empty() {
                    Ok(TreeTurn::Complete)
                } else {
                    Ok(TreeTurn::Entries(entries))
                };
            };
            if loaded.as_ref().is_none_or(|tree| tree.id() != frame.oid) {
                loaded = Some(
                    self.repo
                        .find_tree(frame.oid)
                        .map_err(|_| Park::Unreadable)?,
                );
            }
            let tree = loaded.as_ref().expect("frame tree loaded");
            if frame.next == tree.len() {
                self.stack.pop();
                continue;
            }
            let entry = frame.read_entry(tree)?;
            if entry.is_dir() {
                self.stack
                    .push(TreeFrame::new(entry.path.clone(), entry.oid));
            }
            entries.push(self.with_size(entry)?);
        }
        Ok(TreeTurn::Entries(entries))
    }

    fn with_size(&self, mut entry: RawEntry) -> Result<RawEntry, Park> {
        match entry.mode {
            0o100644 | 0o100664 | 0o100755 => {
                let (size, kind) = self
                    .repo
                    .odb()
                    .and_then(|odb| odb.read_header(entry.oid))
                    .map_err(|_| Park::Unreadable)?;
                if kind != ObjectType::Blob {
                    return Err(Park::Unreadable);
                }
                entry.size = Some(size as u64);
            }
            TREE | SYMLINK | GITLINK => {}
            _ => return Err(Park::Unreadable),
        }
        Ok(entry)
    }

    pub(super) fn blob(&self, oid: Oid, size: u64) -> Result<Vec<u8>, Park> {
        if size > MAX_FILE {
            return Err(Park::Unreadable);
        }
        with_background_io(|| {
            let blob = self.repo.find_blob(oid).map_err(|_| Park::Unreadable)?;
            let bytes = blob.content();
            if bytes.len() as u64 != size {
                return Err(Park::Unreadable);
            }
            Ok(bytes.to_vec())
        })
    }
}

impl TreeFrame {
    fn new(prefix: String, oid: Oid) -> Self {
        Self {
            prefix,
            oid,
            next: 0,
            names: BTreeSet::new(),
        }
    }

    fn read_entry(&mut self, tree: &Tree<'_>) -> Result<RawEntry, Park> {
        let entry = tree.get(self.next).ok_or(Park::Unreadable)?;
        self.next += 1;
        let raw = entry.name_bytes();
        let path = raw_join(&self.prefix, raw);
        let name = std::str::from_utf8(raw)
            .ok()
            .filter(|name| !name.contains('/'))
            .ok_or_else(|| Park::Name(path.clone()))?;
        let path = capture_path(path)?;
        if !self.names.insert(fold_path(name)) {
            return Err(Park::CaseTwin(path));
        }
        Ok(RawEntry {
            path,
            mode: entry.filemode_raw(),
            oid: entry.id(),
            size: None,
        })
    }
}

pub(super) fn capture_path(raw: Vec<u8>) -> Result<String, Park> {
    let path = String::from_utf8(raw).map_err(|error| Park::Name(error.into_bytes()))?;
    let valid = path_ok(&path) || (never_sync(&path) && portable_excluded_path(&path));
    if !valid {
        return Err(Park::Name(path.into_bytes()));
    }
    Ok(path)
}

fn portable_excluded_path(path: &str) -> bool {
    let mut probe = String::from("history");
    for segment in path.split('/') {
        probe.push('/');
        probe.push_str(if segment == ".git" { "git" } else { segment });
    }
    probe.push_str("/entry");
    path_ok(&probe)
}

fn raw_join(prefix: &str, name: &[u8]) -> Vec<u8> {
    if prefix.is_empty() {
        return name.to_vec();
    }
    [prefix.as_bytes(), b"/", name].concat()
}
