use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, FixedOffset, TimeZone};
use git2::{ObjectType, Oid, Repository, RepositoryInitOptions, Signature, Time};

use crate::counts;
use crate::fs::ProjectFs;
use crate::log;
use crate::model::{CheckpointReason, Counts, HistoryLocation, VersionKind};
use crate::project::frontmatter;
use crate::stats::iso;

pub const MAX_FILE: u64 = 20 * 1024 * 1024;
const EXCLUDE: &str = "\
.kalem/local/
.kalem/cache/
.kalem/conflicts/
.kalem/recovery/
.kalem/ai/
*.kalem-tmp
*.sync-conflict-*
*conflicted copy*
";
const ATTRIBUTES: &str = "* -text\n";
const RESEARCH_PREFIX: &str = "research/";
pub const STALE_LOCK: Duration = Duration::from_secs(30);
pub const PACK_LOOSE_COUNT: usize = 1000;
pub const PACK_LOOSE_BYTES: u64 = 32 * 1024 * 1024;

#[cfg(feature = "sync")]
pub mod checkpoint;
#[cfg(feature = "sync")]
pub mod checkpoint_key;
mod staging;
use staging::Staging;
#[cfg(test)]
use staging::{MAX_OMISSIONS, Omission, OmissionKind};

pub type GitResult<T> = std::result::Result<T, git2::Error>;

pub struct Where<'a> {
    pub fs: Arc<dyn ProjectFs>,
    pub root: &'a Path,
    pub project_id: &'a str,
    pub repos_root: &'a Path,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocAt {
    pub id: String,
    pub path: String,
    pub blob: Oid,
}

#[derive(Debug, Clone)]
pub struct BlobDoc {
    pub id: Option<String>,
    pub title: Option<String>,
    pub counts: Counts,
    pub body_hash: String,
}

#[derive(Debug, Clone)]
pub struct Info {
    pub id: Oid,
    pub parent: Option<Oid>,
    pub tree: Oid,
    pub kind: VersionKind,
    pub reason: Option<CheckpointReason>,
    pub title: Option<String>,
    pub device: Option<String>,
    pub origin: Option<String>,
    pub at: String,
    pub time: DateTime<FixedOffset>,
    pub counts: Counts,
    pub files: u32,
}

pub struct NewVersion<'a> {
    pub kind: VersionKind,
    pub reason: Option<CheckpointReason>,
    pub title: Option<&'a str>,
    pub device: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub time: DateTime<FixedOffset>,
    pub always: bool,
}

#[derive(Default)]
struct TreeDocs {
    docs: Vec<(String, Oid)>,
    notes: Vec<(String, Oid)>,
    dirs: Vec<(String, Oid)>,
}

#[cfg(feature = "sync")]
struct CheckpointSession {
    signing: checkpoint::CheckpointContext,
    captured: CapturedOrigin,
}

pub struct Store {
    repo: Repository,
    fs: Arc<dyn ProjectFs>,
    root: PathBuf,
    pub location: HistoryLocation,
    pub git_dir: PathBuf,
    infos: HashMap<Oid, Info>,
    trees: HashMap<Oid, Arc<TreeDocs>>,
    blobs: HashMap<Oid, BlobDoc>,
    big_logged: HashSet<String>,
    #[cfg(feature = "sync")]
    checkpoint: Option<CheckpointSession>,
    #[cfg(feature = "sync")]
    pub repository_id: Option<String>,
    pub masked: bool,
    #[cfg(test)]
    #[cfg_attr(
        not(unix),
        allow(dead_code, reason = "the model pins run on Unix only")
    )]
    pub(crate) stages: usize,
}

pub(crate) fn not_durable_yet() -> git2::Error {
    git2::Error::from_str("the working tree is not durable yet; no version this time")
}

#[must_use]
pub fn kind_of(e: &git2::Error) -> String {
    format!("{:?}/{:?}", e.class(), e.code())
}

fn other(e: impl std::fmt::Display) -> git2::Error {
    git2::Error::from_str(&e.to_string())
}

impl Store {
    pub fn open(w: &Where, synced: impl FnOnce() -> bool) -> GitResult<Store> {
        let stat = |p: &Path| w.fs.stat(p).map_err(other);
        let device_dir = device_dir(w)?;
        let project_git = w.root.join(".git");
        let mut ask = Some(synced);
        let mut known = None;
        let mut synced = || *known.get_or_insert_with(|| ask.take().is_some_and(|f| f()));
        if stat(&device_dir)?.is_none()
            && stat(&project_git)?.is_some_and(|e| e.is_dir)
            && !w.fs.is_link(&project_git).unwrap_or(true)
            && synced()
            && let Err(e) = move_from_project(w, &project_git, &device_dir)
        {
            log(&format!(
                "history stays in the project folder for now: {}",
                kind_of(&e)
            ));
        }
        let (repo, location) = match existing_store(w)? {
            Some(ExistingStore::Device(dir)) => {
                finish_move(w, &dir);
                (open_device(&dir, w.root)?, HistoryLocation::Device)
            }
            Some(ExistingStore::Project(_)) => {
                (Repository::open(w.root)?, HistoryLocation::Project)
            }
            None if stat(&project_git)?.is_some() => {
                (Repository::open(w.root)?, HistoryLocation::Project)
            }
            None if synced() => {
                w.fs.create_dir_all(&device_dir).map_err(other)?;
                let mut opts = RepositoryInitOptions::new();
                opts.bare(true).initial_head("main");
                let repo = Repository::init_opts(&device_dir, &opts)?;
                let mut cfg = repo.config()?;
                cfg.set_bool("core.bare", false)?;
                drop(repo);
                (open_device(&device_dir, w.root)?, HistoryLocation::Device)
            }
            None => {
                let mut opts = RepositoryInitOptions::new();
                opts.initial_head("main");
                (
                    Repository::init_opts(w.root, &opts)?,
                    HistoryLocation::Project,
                )
            }
        };
        let git_dir = repo.path().to_path_buf();
        #[cfg(feature = "sync")]
        let repository_id = checkpoint_repository(w.root, &git_dir);
        clear_stale_locks(w.fs.as_ref(), &git_dir, STALE_LOCK);
        let mut cfg = repo.config()?;
        cfg.set_bool("core.autocrlf", false)?;
        cfg.set_bool("core.quotePath", false)?;
        cfg.set_bool("core.precomposeUnicode", true)?;
        let info = git_dir.join("info");
        w.fs.create_dir_all(&info).map_err(other)?;
        for (name, text) in [("attributes", ATTRIBUTES), ("exclude", EXCLUDE)] {
            let p = info.join(name);
            if w.fs.read(&p).ok().as_deref() != Some(text.as_bytes()) {
                w.fs.write_atomic(&p, text.as_bytes()).map_err(other)?;
            }
        }
        Ok(Store {
            repo,
            fs: w.fs.clone(),
            root: w.root.to_path_buf(),
            location,
            git_dir,
            infos: HashMap::new(),
            trees: HashMap::new(),
            blobs: HashMap::new(),
            big_logged: HashSet::new(),
            #[cfg(test)]
            stages: 0,
            #[cfg(feature = "sync")]
            checkpoint: None,
            #[cfg(feature = "sync")]
            repository_id,
            masked: false,
        })
    }

    pub fn dirty(&self) -> GitResult<bool> {
        let mut opts = git2::StatusOptions::new();
        opts.include_untracked(true)
            .recurse_untracked_dirs(true)
            .exclude_submodules(true);
        let statuses = self.repo.statuses(Some(&mut opts))?;
        Ok(statuses
            .iter()
            .any(|s| !s.status().contains(git2::Status::IGNORED)))
    }

    pub fn head(&self) -> Option<Oid> {
        self.repo.head().ok().and_then(|h| h.target())
    }

    pub fn commit(&mut self, v: &NewVersion) -> GitResult<Option<Oid>> {
        self.commit_version(
            v,
            #[cfg(feature = "sync")]
            None,
            &|| true,
        )
    }

    #[cfg(all(test, feature = "sync"))]
    pub(crate) fn set_checkpoint_for_test(&mut self, checkpoint: checkpoint::CheckpointContext) {
        self.set_checkpoint(Some(checkpoint));
    }

    #[cfg(feature = "sync")]
    pub fn set_checkpoint(&mut self, context: Option<checkpoint::CheckpointContext>) {
        self.checkpoint = context.map(|signing| CheckpointSession {
            signing,
            captured: CapturedOrigin::default(),
        });
    }

    #[cfg(feature = "sync")]
    pub(crate) fn wake_checkpoint_worker(&self) {
        if let Some(checkpoint) = &self.checkpoint {
            checkpoint.signing.wake_worker();
        }
    }

    pub(crate) fn commit_version(
        &mut self,
        v: &NewVersion,
        #[cfg(feature = "sync")] origin: Option<LocalOrigin>,
        settled: &dyn Fn() -> bool,
    ) -> GitResult<Option<Oid>> {
        let made = match self.commit_once(
            v,
            #[cfg(feature = "sync")]
            origin,
            settled,
        ) {
            Err(e) if e.code() == git2::ErrorCode::Locked => {
                if clear_stale_locks(self.fs.as_ref(), &self.git_dir, STALE_LOCK) > 0 {
                    self.commit_once(
                        v,
                        #[cfg(feature = "sync")]
                        origin,
                        settled,
                    )
                } else {
                    Err(e)
                }
            }
            r => r,
        }?;
        Ok(made.map(|(id, _)| id))
    }

    fn commit_once(
        &mut self,
        v: &NewVersion,
        #[cfg(feature = "sync")] origin: Option<LocalOrigin>,
        settled: &dyn Fn() -> bool,
    ) -> GitResult<Option<(Oid, Staging)>> {
        let staging = self.stage()?;
        let tree_id = staging.tree;
        let head = self.head();
        let unchanged = match head {
            Some(h) => self.repo.find_commit(h)?.tree_id() == tree_id,
            None => self.repo.find_tree(tree_id)?.is_empty(),
        };
        if unchanged && !v.always {
            return Ok(None);
        }
        if !settled() {
            return Err(not_durable_yet());
        }
        let counts = self.manuscript_counts(tree_id)?;
        let parent = match head {
            Some(h) => Some(self.repo.find_commit(h)?),
            None => None,
        };
        let time = Time::new(v.time.timestamp(), v.time.offset().local_minus_utc() / 60);
        let sig = version_signature(v.device, time)?;
        let message = message(v, counts);
        let tree = self.repo.find_tree(tree_id)?;
        #[cfg(feature = "sync")]
        let (message, signed_origin) = {
            let mut message = message;
            let evidence = checkpoint::VersionEvidence {
                tree: &tree,
                parent: head,
                time,
                message: &message,
            };
            let trailer = origin
                .zip(self.checkpoint.as_ref())
                .and_then(|(origin, checkpoint)| {
                    checkpoint.captured.eligible(v.kind, origin).then_some(())?;
                    let line = checkpoint.signing.sign_checkpoint(
                        &self.repo,
                        evidence,
                        origin,
                        &staging.omissions,
                    )?;
                    Some((line, origin))
                });
            let signed_origin = trailer.map(|(line, origin)| {
                message.push_str(&line);
                origin
            });
            (message, signed_origin)
        };
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        let id = self
            .repo
            .commit(Some("HEAD"), &sig, &sig, &message, &tree, &parents)?;
        #[cfg(feature = "sync")]
        if let Some((checkpoint, origin)) = self.checkpoint.as_mut().zip(signed_origin) {
            #[cfg(any(test, feature = "test-hooks"))]
            crate::timing_hooks::at_phase(crate::timing_hooks::Phase::Origin);
            checkpoint.captured.record(origin);
        }
        Ok(Some((id, staging)))
    }

    fn loose_objects(&self) -> GitResult<(Vec<(PathBuf, Oid)>, u64)> {
        let objects = self.git_dir.join("objects");
        let mut out = Vec::new();
        let mut bytes = 0;
        for dir in self.fs.list(&objects).map_err(other)? {
            let hex2 = dir.name.len() == 2 && dir.name.bytes().all(|b| b.is_ascii_hexdigit());
            if !dir.is_dir || !hex2 {
                continue;
            }
            for f in self.fs.list(&objects.join(&dir.name)).map_err(other)? {
                if let Ok(id) = Oid::from_str(&format!("{}{}", dir.name, f.name))
                    && !f.is_dir
                    && f.name.len() == 38
                {
                    bytes += f.size;
                    out.push((objects.join(&dir.name).join(&f.name), id));
                }
            }
        }
        Ok((out, bytes))
    }

    pub fn pack_if_needed(&mut self) -> GitResult<usize> {
        let (loose, bytes) = self.loose_objects()?;
        if loose.len() < PACK_LOOSE_COUNT && bytes < PACK_LOOSE_BYTES {
            return Ok(0);
        }
        self.pack(loose)
    }

    pub fn pack_all(&mut self) -> GitResult<usize> {
        let (loose, _) = self.loose_objects()?;
        self.pack(loose)
    }

    fn pack(&mut self, loose: Vec<(PathBuf, Oid)>) -> GitResult<usize> {
        if loose.is_empty() {
            return Ok(0);
        }
        let mut pb = self.repo.packbuilder()?;
        for (_, id) in &loose {
            pb.insert_object(*id, None)?;
        }
        #[cfg(all(any(test, feature = "test-hooks"), feature = "sync"))]
        crate::timing_hooks::at_phase(crate::timing_hooks::Phase::Pack);
        pb.write(&self.git_dir.join("objects/pack"), 0)?;
        let odb = self.repo.odb()?;
        odb.refresh()?;
        let mut packed = 0;
        for (path, id) in loose {
            let aside = path.with_extension("packed");
            if self.fs.rename_once(&path, &aside).is_err() {
                continue;
            }
            if odb.exists(id) {
                self.fs.remove_file(&aside).ok();
                packed += 1;
            } else {
                self.fs.rename_once(&aside, &path).map_err(other)?;
            }
        }
        log(&format!("history store packed ({packed} objects)"));
        Ok(packed)
    }

    pub fn tag_snapshot(
        &mut self,
        commit: Oid,
        title: Option<&str>,
        time: DateTime<FixedOffset>,
        device: Option<&str>,
    ) -> GitResult<String> {
        let base = format!("snap/{}", time.format("%Y-%m-%d-%H%M"));
        let taken = self.repo.tag_names(Some(&format!("{base}*")))?;
        let taken: HashSet<&str> = taken.iter().flatten().flatten().collect();
        let name = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base}-{n}")))
            .find(|n| !taken.contains(n.as_str()))
            .expect("an unbounded range always finds a free name");
        let device = device.unwrap_or("unknown");
        let t = Time::new(time.timestamp(), time.offset().local_minus_utc() / 60);
        let sig = Signature::new("kalem", &format!("{device}@kalem.invalid"), &t)?;
        let obj = self.repo.find_object(commit, Some(ObjectType::Commit))?;
        self.repo
            .tag(&name, &obj, &sig, title.unwrap_or(""), false)?;
        Ok(name)
    }

    pub fn chain(&self) -> GitResult<Vec<Oid>> {
        let mut out = Vec::new();
        let mut cur = self.head();
        while let Some(id) = cur {
            out.push(id);
            cur = self.repo.find_commit(id)?.parent_id(0).ok();
        }
        Ok(out)
    }

    pub fn exists(&self, id: Oid) -> bool {
        self.repo.find_commit(id).is_ok()
    }

    pub fn info(&mut self, id: Oid) -> GitResult<Info> {
        if let Some(i) = self.infos.get(&id) {
            return Ok(i.clone());
        }
        let (tree, parent, message, when) = {
            let c = self.repo.find_commit(id)?;
            let message = c.message().unwrap_or("").to_string();
            (c.tree_id(), c.parent_id(0).ok(), message, c.time())
        };
        let t = trailers(&message);
        let get = |k: &str| t.get(k).map(String::as_str);
        let kind = get("Kalem-Kind")
            .and_then(enum_from)
            .unwrap_or(VersionKind::Checkpoint);
        let reason = get("Kalem-Reason").and_then(enum_from);
        let counts = match (
            get("Kalem-Words").and_then(|s| s.parse().ok()),
            get("Kalem-Chars").and_then(|s| s.parse().ok()),
        ) {
            (Some(words), Some(chars)) => Counts { words, chars },
            _ => self.manuscript_counts(tree)?,
        };
        let offset = FixedOffset::east_opt(when.offset_minutes() * 60)
            .unwrap_or(FixedOffset::east_opt(0).unwrap());
        let time = offset
            .timestamp_opt(when.seconds(), 0)
            .single()
            .unwrap_or_default();
        let files = self.files_changed(parent, tree)?;
        let info = Info {
            id,
            parent,
            tree,
            kind,
            reason: if kind == VersionKind::Checkpoint {
                reason
            } else {
                None
            },
            title: get("Kalem-Title")
                .map(str::to_string)
                .filter(|s| !s.is_empty()),
            device: get("Kalem-Device").map(str::to_string),
            origin: get("Kalem-Origin")
                .map(str::to_string)
                .filter(|s| !s.is_empty()),
            at: iso(time),
            time,
            counts,
            files,
        };
        self.infos.insert(id, info.clone());
        Ok(info)
    }

    fn files_changed(&self, parent: Option<Oid>, tree: Oid) -> GitResult<u32> {
        let old = match parent {
            Some(p) => Some(self.repo.find_commit(p)?.tree()?),
            None => None,
        };
        let new = self.repo.find_tree(tree)?;
        let mut diff = self
            .repo
            .diff_tree_to_tree(old.as_ref(), Some(&new), None)?;
        diff.find_similar(None)?;
        Ok(diff.deltas().len() as u32)
    }

    pub fn tree_of(&self, commit: Oid) -> GitResult<Oid> {
        Ok(self.repo.find_commit(commit)?.tree_id())
    }

    pub fn docs_at(&mut self, tree: Oid) -> GitResult<Vec<DocAt>> {
        let mut out = Vec::new();
        self.walk_docs(tree, "", &mut out)?;
        let mut seen = HashSet::new();
        out.retain(|d| seen.insert(d.id.clone()));
        Ok(out)
    }

    pub fn doc_in(&mut self, tree: Oid, id: &str, hint: Option<&str>) -> GitResult<Option<DocAt>> {
        if let Some(path) = hint {
            let blob = self
                .repo
                .find_tree(tree)?
                .get_path(Path::new(path))
                .ok()
                .filter(|e| e.kind() == Some(ObjectType::Blob))
                .map(|e| e.id());
            if let Some(blob) = blob
                && self.blob_doc(blob)?.id.as_deref() == Some(id)
            {
                return Ok(Some(DocAt {
                    id: id.to_string(),
                    path: path.to_string(),
                    blob,
                }));
            }
        }
        Ok(self.docs_at(tree)?.into_iter().find(|d| d.id == id))
    }

    fn walk_docs(&mut self, tree: Oid, prefix: &str, out: &mut Vec<DocAt>) -> GitResult<()> {
        let td = self.tree_docs(tree)?;
        let research = prefix
            .get(..RESEARCH_PREFIX.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(RESEARCH_PREFIX));
        let notes = if research { &td.notes[..] } else { &[] };
        for (name, blob) in td.docs.iter().chain(notes) {
            if let Some(id) = self.blob_doc(*blob)?.id {
                out.push(DocAt {
                    id,
                    path: format!("{prefix}{name}"),
                    blob: *blob,
                });
            }
        }
        for (name, sub) in &td.dirs {
            if !(prefix.is_empty() && name.eq_ignore_ascii_case("cuttings")) {
                self.walk_docs(*sub, &format!("{prefix}{name}/"), out)?;
            }
        }
        Ok(())
    }

    fn tree_docs(&mut self, tree: Oid) -> GitResult<Arc<TreeDocs>> {
        if let Some(t) = self.trees.get(&tree) {
            return Ok(t.clone());
        }
        let t = self.repo.find_tree(tree)?;
        let mut td = TreeDocs::default();
        for e in t.iter() {
            let Ok(name) = e.name() else { continue };
            match e.kind() {
                Some(ObjectType::Tree) if !name.starts_with('.') => {
                    td.dirs.push((name.to_string(), e.id()))
                }
                Some(ObjectType::Blob) if name.ends_with(".md") => {
                    td.docs.push((name.to_string(), e.id()))
                }
                Some(ObjectType::Blob)
                    if crate::research::is_note_ext(&crate::research::ext_of(name)) =>
                {
                    td.notes.push((name.to_string(), e.id()))
                }
                _ => {}
            }
        }
        let td = Arc::new(td);
        self.trees.insert(tree, td.clone());
        Ok(td)
    }

    pub fn blob_doc(&mut self, blob: Oid) -> GitResult<BlobDoc> {
        if let Some(b) = self.blobs.get(&blob) {
            return Ok(b.clone());
        }
        let bytes = self.blob(blob)?;
        let doc = match frontmatter::parse(&bytes) {
            Ok((s, front)) => BlobDoc {
                id: front.id.filter(|id| crate::project::ids::is_valid(id)),
                title: front.title,
                counts: counts::count(&String::from_utf8_lossy(s.body)),
                body_hash: crate::store::hash(s.body),
            },
            Err(_) => BlobDoc {
                id: None,
                title: None,
                counts: Counts::default(),
                body_hash: String::new(),
            },
        };
        self.blobs.insert(blob, doc.clone());
        Ok(doc)
    }

    pub fn blob(&self, blob: Oid) -> GitResult<Vec<u8>> {
        Ok(self.repo.find_blob(blob)?.content().to_vec())
    }

    pub fn manuscript_counts(&mut self, tree: Oid) -> GitResult<Counts> {
        let docs = self.docs_at(tree)?;
        let mut sum = Counts::default();
        for d in docs.iter().filter(|d| d.path.starts_with("manuscript/")) {
            let c = self.blob_doc(d.blob)?.counts;
            sum.words += c.words;
            sum.chars += c.chars;
        }
        Ok(sum)
    }

    pub fn files_at(&self, tree: Oid) -> GitResult<Vec<(String, Oid)>> {
        let mut out = Vec::new();
        let t = self.repo.find_tree(tree)?;
        t.walk(git2::TreeWalkMode::PreOrder, |dir, e| {
            if e.kind() == Some(ObjectType::Blob)
                && let Ok(name) = e.name()
            {
                out.push((format!("{dir}{name}"), e.id()));
            }
            git2::TreeWalkResult::Ok
        })?;
        Ok(out)
    }

    pub fn changed_docs(&mut self, old: Option<Oid>, new: Oid) -> GitResult<Vec<String>> {
        let before: HashMap<String, (String, Oid)> = match old {
            Some(t) => self.docs_at(t)?,
            None => Vec::new(),
        }
        .into_iter()
        .map(|d| (d.id, (d.path, d.blob)))
        .collect();
        let after = self.docs_at(new)?;
        let mut ids: Vec<String> = Vec::new();
        for d in &after {
            if before.get(&d.id) != Some(&(d.path.clone(), d.blob)) {
                ids.push(d.id.clone());
            }
        }
        let now: HashSet<&str> = after.iter().map(|d| d.id.as_str()).collect();
        let mut gone: Vec<&String> = before
            .keys()
            .filter(|id| !now.contains(id.as_str()))
            .collect();
        gone.sort();
        ids.extend(gone.into_iter().cloned());
        Ok(ids)
    }
}

fn open_device(git_dir: &Path, root: &Path) -> GitResult<Repository> {
    let wanted = root.to_string_lossy();
    let mut cfg = git2::Config::open(&git_dir.join("config"))?;
    if worktree_of(git_dir).as_deref() != Some(&*wanted) {
        cfg.set_str("core.worktree", &wanted)?;
    }
    cfg.set_bool("core.bare", false)?;
    let repo = Repository::open(git_dir)?;
    repo.set_workdir(root, false)?;
    Ok(repo)
}

const MOVED_FROM: &str = "kalem.movedFrom";

#[cfg(test)]
pub(crate) type AfterCopy = Option<Box<dyn Fn(&Path)>>;

#[cfg(test)]
thread_local! {
    pub(crate) static AFTER_COPY: std::cell::RefCell<AfterCopy> =
        const { std::cell::RefCell::new(None) };
}

fn made_by_kalem(fs: &dyn ProjectFs, git_dir: &Path, repo: &Repository) -> bool {
    if fs.read(&git_dir.join("info/attributes")).ok().as_deref() != Some(ATTRIBUTES.as_bytes()) {
        return false;
    }
    match repo.head() {
        Ok(h) => h
            .peel_to_commit()
            .ok()
            .map(|c| {
                trailers(&String::from_utf8_lossy(c.message_bytes())).contains_key("Kalem-Kind")
            })
            .unwrap_or(false),
        Err(e) => matches!(
            e.code(),
            git2::ErrorCode::UnbornBranch | git2::ErrorCode::NotFound
        ),
    }
}

fn moving_path(device_dir: &Path) -> PathBuf {
    let mut s = device_dir.as_os_str().to_owned();
    s.push(".kalem-moving");
    PathBuf::from(s)
}

fn copy_tree(fs: &dyn ProjectFs, from: &Path, to: &Path) -> GitResult<()> {
    fs.create_dir_all(to).map_err(other)?;
    for e in fs.list(from).map_err(other)? {
        let (src, dest) = (from.join(&e.name), to.join(&e.name));
        if fs.is_link(&src).map_err(other)? || e.name.ends_with(".lock") {
            continue;
        }
        if e.is_dir {
            copy_tree(fs, &src, &dest)?;
        } else if e.is_file {
            let bytes = fs.read(&src).map_err(other)?;
            fs.write_synced(&dest, &bytes).map_err(other)?;
        }
    }
    Ok(())
}

fn remove_tree(fs: &dyn ProjectFs, dir: &Path) -> std::io::Result<()> {
    for e in fs.list(dir)? {
        let path = dir.join(&e.name);
        if fs.is_link(&path)? {
            fs.remove_link(&path)?;
        } else if e.is_dir {
            remove_tree(fs, &path)?;
        } else {
            fs.remove_file(&path)?;
        }
    }
    fs.remove_dir(dir)
}

fn ref_map(repo: &Repository) -> GitResult<std::collections::BTreeMap<String, String>> {
    let mut out = std::collections::BTreeMap::new();
    for r in repo.references()? {
        let r = r?;
        let name = String::from_utf8_lossy(r.name_bytes()).into_owned();
        let to = match r.target() {
            Some(id) => id.to_string(),
            None => format!(
                "-> {}",
                String::from_utf8_lossy(r.symbolic_target_bytes().unwrap_or_default())
            ),
        };
        out.insert(name, to);
    }
    Ok(out)
}

fn same_history(orig: &Repository, copy: &Repository) -> GitResult<()> {
    let refs = ref_map(orig)?;
    if refs != ref_map(copy)? {
        return Err(other("the copy's references differ"));
    }
    let head = |r: &Repository| -> GitResult<(Option<Vec<u8>>, Option<Oid>)> {
        let h = r.find_reference("HEAD")?;
        let symbolic = h.symbolic_target_bytes().map(<[u8]>::to_vec);
        Ok((symbolic, r.head().ok().and_then(|h| h.target())))
    };
    if head(orig)? != head(copy)? {
        return Err(other("the copy's HEAD differs"));
    }
    let mut walk = copy.revwalk()?;
    for id in refs.values().filter_map(|t| Oid::from_str(t).ok()) {
        if let Ok(c) = copy.find_object(id, None)?.peel_to_commit() {
            walk.push(c.id())?;
        }
    }
    for id in walk {
        copy.find_commit(id?)?.tree()?;
    }
    Ok(())
}

fn move_from_project(w: &Where, project_git: &Path, device_dir: &Path) -> GitResult<()> {
    let fs = w.fs.as_ref();
    let orig = Repository::open(project_git)?;
    if !orig.remotes()?.is_empty() {
        log("project history has a remote: it stays in the project folder");
        return Ok(());
    }
    if !made_by_kalem(fs, project_git, &orig) {
        log("the project's .git was not made by kalem: left where it is");
        return Ok(());
    }
    let tmp = moving_path(device_dir);
    if fs.stat(&tmp).map_err(other)?.is_some() {
        remove_tree(fs, &tmp).map_err(other)?;
    }
    let copied = (|| -> GitResult<()> {
        copy_tree(fs, project_git, &tmp)?;
        let copy = open_device(&tmp, w.root)?;
        #[cfg(test)]
        AFTER_COPY.with(|h| {
            if let Some(f) = h.borrow().as_ref() {
                f(&tmp);
            }
        });
        same_history(&orig, &copy)?;
        drop(copy);
        git2::Config::open(&tmp.join("config"))?
            .set_str(MOVED_FROM, &project_git.to_string_lossy())?;
        w.fs.rename(&tmp, device_dir).map_err(other)
    })();
    if let Err(e) = copied {
        if let Err(err) = remove_tree(fs, &tmp) {
            log(&format!("history move: the copy was not removed: {err}"));
        }
        return Err(e);
    }
    log(&format!(
        "project is in a synced folder: history moved to {}",
        device_dir.display()
    ));
    Ok(())
}

fn finish_move(w: &Where, device_dir: &Path) {
    let Ok(mut cfg) = git2::Config::open(&device_dir.join("config")) else {
        return;
    };
    if cfg.get_string(MOVED_FROM).is_err() {
        return;
    }
    let fs = w.fs.as_ref();
    let project_git = w.root.join(".git");
    let has_remote = || {
        Repository::open(&project_git)
            .and_then(|r| r.remotes().map(|l| !l.is_empty()))
            .unwrap_or(false)
    };
    let gone = match fs.stat(&project_git) {
        Ok(None) => true,
        Ok(Some(_)) if fs.is_link(&project_git).unwrap_or(true) || has_remote() => {
            log("the project's .git is not the one history moved from: left where it is");
            true
        }
        Ok(Some(_)) => match remove_tree(fs, &project_git) {
            Ok(()) => {
                log("the old history in the project folder was removed");
                true
            }
            Err(e) => {
                log(&format!(
                    "the old history in the project folder was not removed yet: {e}"
                ));
                false
            }
        },
        Err(_) => false,
    };
    if gone && let Err(e) = cfg.remove(MOVED_FROM) {
        log(&format!("history move mark not cleared: {}", kind_of(&e)));
    }
}

fn worktree_of(git_dir: &Path) -> Option<String> {
    git2::Config::open(&git_dir.join("config"))
        .ok()?
        .get_string("core.worktree")
        .ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExistingStore {
    Device(PathBuf),
    Project(PathBuf),
}

pub fn existing_store(w: &Where) -> GitResult<Option<ExistingStore>> {
    let device = device_dir(w)?;
    let stat = |p: &Path| w.fs.stat(p).map_err(other);
    if stat(&device)?.is_some() {
        return Ok(Some(ExistingStore::Device(device)));
    }
    let project_git = w.root.join(".git");
    if stat(&project_git)?.is_some_and(|e| e.is_dir) {
        return Ok(Some(ExistingStore::Project(project_git)));
    }
    Ok(None)
}

pub fn norm_path(p: &str) -> String {
    let s = p.replace('\\', "/");
    let s = s.trim_end_matches('/');
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s.to_string()
    }
}

#[cfg(feature = "sync")]
pub fn checkpoint_repository(root: &Path, git_dir: &Path) -> Option<String> {
    let root = crate::fs::canonical(root)?;
    let git_dir = crate::fs::canonical(git_dir)?;
    let metadata = std::fs::metadata(&git_dir).ok()?;
    #[cfg(unix)]
    let identity = {
        use std::os::unix::fs::MetadataExt;
        (metadata.dev(), metadata.ino())
    };
    #[cfg(not(unix))]
    let identity = metadata.created().ok()?;
    let mut hash = blake3::Hasher::new();
    for path in [root, git_dir] {
        let bytes = path.as_os_str().as_encoded_bytes();
        hash.update(&(bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    hash.update(&serde_json::to_vec(&identity).ok()?);
    Some(hash.finalize().to_hex().to_string())
}

fn device_dir(w: &Where) -> GitResult<PathBuf> {
    let id = crate::project::naming::safe_part(w.project_id);
    let base = w.repos_root.join(format!("{id}.git"));
    if w.fs.stat(&base).map_err(other)?.is_none() {
        return Ok(base);
    }
    let worktree = worktree_of(&base);
    let here = norm_path(&w.root.to_string_lossy());
    let Some(worktree) = worktree.filter(|wt| norm_path(wt) != here) else {
        return Ok(base);
    };
    let other_id =
        w.fs.read(&Path::new(&worktree).join(crate::project::format::PROJECT_FILE))
            .ok()
            .and_then(|b| crate::project::format::project_from_yaml(&b).ok())
            .map(|c| c.id);
    if other_id.as_deref() != Some(w.project_id) {
        return Ok(base);
    }
    let tag = &crate::store::hash(here.as_bytes())[..8];
    Ok(w.repos_root.join(format!("{id}-{tag}.git")))
}

pub fn clear_stale_locks(fs: &dyn ProjectFs, git_dir: &Path, min_age: Duration) -> usize {
    fn walk(fs: &dyn ProjectFs, dir: &Path, deep: bool, min_age: Duration, n: &mut usize) {
        let Ok(entries) = fs.list(dir) else { return };
        for e in entries {
            let path = dir.join(&e.name);
            if e.is_dir {
                if deep || e.name == "refs" {
                    walk(fs, &path, true, min_age, n);
                }
                continue;
            }
            let old = e
                .modified
                .and_then(|m| SystemTime::now().duration_since(m).ok())
                .is_none_or(|age| age >= min_age);
            if e.name.ends_with(".lock") && old {
                match fs.remove_file(&path) {
                    Ok(()) => {
                        log(&format!("removed a stale history lock {}", path.display()));
                        *n += 1;
                    }
                    Err(err) => log(&format!("stale lock {} not removed: {err}", path.display())),
                }
            }
        }
    }
    let mut n = 0;
    walk(fs, git_dir, false, min_age, &mut n);
    n
}

fn version_signature(device: Option<&str>, time: Time) -> GitResult<Signature<'static>> {
    let device = device.unwrap_or("unknown");
    Signature::new("kalem", &format!("{device}@kalem.invalid"), &time)
}

fn enum_from<T: serde::de::DeserializeOwned>(s: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(s.to_string())).ok()
}

fn enum_name<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn message(v: &NewVersion, counts: Counts) -> String {
    let title = v.title.map(one_line).filter(|t| !t.is_empty());
    let subject = match (v.kind, &title) {
        (VersionKind::Checkpoint, _) => format!(
            "Checkpoint ({})",
            v.reason.map(|r| enum_name(&r)).unwrap_or_default()
        ),
        (VersionKind::Snapshot, Some(t)) => format!("Snapshot: {t}"),
        (VersionKind::Snapshot, None) => "Snapshot".into(),
        (VersionKind::Restore, Some(t)) => format!("Restore: {t}"),
        (VersionKind::Restore, None) => "Restore".into(),
        (VersionKind::Replace, Some(t)) => format!("Replace: {t}"),
        (VersionKind::Replace, None) => "Replace".into(),
        (VersionKind::Resolve, _) => "Resolve a sync conflict".into(),
        (VersionKind::Apply, Some(t)) => format!("Apply: {t}"),
        (VersionKind::Apply, None) => "Apply".into(),
    };
    let mut m = format!("{subject}\n\nKalem-Kind: {}\n", enum_name(&v.kind));
    if let Some(r) = v.reason {
        m.push_str(&format!("Kalem-Reason: {}\n", enum_name(&r)));
    }
    if let Some(d) = v.device {
        m.push_str(&format!("Kalem-Device: {}\n", one_line(d)));
    }
    m.push_str(&format!(
        "Kalem-Words: {}\nKalem-Chars: {}\n",
        counts.words, counts.chars
    ));
    if let Some(t) = title {
        m.push_str(&format!("Kalem-Title: {t}\n"));
    }
    if let Some(o) = v.origin.map(one_line).filter(|o| !o.is_empty()) {
        m.push_str(&format!("Kalem-Origin: {o}\n"));
    }
    m
}

pub fn trailers(message: &str) -> HashMap<String, String> {
    let last = message.trim_end().rsplit("\n\n").next().unwrap_or("");
    last.lines()
        .filter_map(|l| l.split_once(": "))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trailers_round_trip() {
        let v = NewVersion {
            kind: VersionKind::Replace,
            reason: None,
            title: Some("ferry →\nboat"),
            device: Some("desk-7f3a"),
            origin: None,
            time: DateTime::parse_from_rfc3339("2026-10-22T21:14:00+07:00").unwrap(),
            always: false,
        };
        let m = message(&v, Counts { words: 3, chars: 9 });
        let t = trailers(&m);
        assert_eq!(t["Kalem-Kind"], "replace");
        assert_eq!(t["Kalem-Title"], "ferry → boat");
        assert_eq!(t["Kalem-Words"], "3");
        assert!(!t.contains_key("Kalem-Reason"));
    }

    #[test]
    fn apply_origin_round_trips_and_older_readers_get_none() {
        let v = NewVersion {
            kind: VersionKind::Apply,
            reason: None,
            title: Some("Placed 3 notes"),
            device: Some("desk-7f3a"),
            origin: Some("ai"),
            time: DateTime::parse_from_rfc3339("2026-10-26T21:14:00+07:00").unwrap(),
            always: false,
        };
        let m = message(&v, Counts { words: 3, chars: 9 });
        let t = trailers(&m);
        assert_eq!(t["Kalem-Kind"], "apply");
        assert_eq!(t["Kalem-Origin"], "ai");
        assert_eq!(t["Kalem-Words"], "3");
        assert!(m.starts_with("Apply: Placed 3 notes\n"));
        assert_eq!(enum_from::<VersionKind>("apply"), Some(VersionKind::Apply));
        assert_eq!(
            enum_from::<CheckpointReason>("before_apply"),
            Some(CheckpointReason::BeforeApply)
        );
        let plain = NewVersion {
            origin: None,
            kind: VersionKind::Checkpoint,
            reason: Some(CheckpointReason::BeforeApply),
            ..v
        };
        let t = trailers(&message(&plain, Counts::default()));
        assert!(!t.contains_key("Kalem-Origin"));
        assert_eq!(t["Kalem-Reason"], "before_apply");

        #[derive(serde::Deserialize, Debug, PartialEq)]
        #[serde(rename_all = "snake_case")]
        enum OldKind {
            Checkpoint,
            Snapshot,
            Restore,
            Replace,
            Resolve,
        }
        #[derive(serde::Deserialize, Debug, PartialEq)]
        #[serde(rename_all = "snake_case")]
        enum OldReason {
            Idle,
            BeforeReplace,
        }
        assert_eq!(enum_from::<OldKind>("apply"), None);
        assert_eq!(enum_from::<OldKind>("replace"), Some(OldKind::Replace));
        assert_eq!(enum_from::<OldReason>("before_apply"), None);
    }
}

#[cfg(all(any(test, feature = "test-hooks"), feature = "sync"))]
pub(super) fn test_snapshot<'a>() -> NewVersion<'a> {
    NewVersion {
        kind: VersionKind::Snapshot,
        reason: None,
        title: None,
        device: Some("desk-7f3a"),
        origin: None,
        time: DateTime::parse_from_rfc3339("2026-10-22T21:14:00+07:00").unwrap(),
        always: true,
    }
}

#[cfg(test)]
mod l3_tests {
    use super::*;
    use crate::fs::StdFs;

    pub(super) fn local_store(root: &Path) -> Store {
        Store::open(
            &Where {
                fs: Arc::new(StdFs),
                root,
                project_id: "book",
                repos_root: root,
            },
            || false,
        )
        .unwrap()
    }

    pub(super) fn snapshot<'a>() -> NewVersion<'a> {
        NewVersion {
            kind: VersionKind::Snapshot,
            reason: None,
            title: None,
            device: Some("desk-7f3a"),
            origin: None,
            time: DateTime::parse_from_rfc3339("2026-10-22T21:14:00+07:00").unwrap(),
            always: true,
        }
    }

    #[test]
    fn l3_staging_size_boundary() {
        let tmp = tempfile::tempdir().unwrap();
        let mut store = local_store(tmp.path());
        for (name, size) in [("exact.bin", MAX_FILE), ("large.bin", MAX_FILE + 1)] {
            std::fs::File::create(tmp.path().join(name))
                .unwrap()
                .set_len(size)
                .unwrap();
        }
        let (_, staging) = store
            .commit_once(
                &snapshot(),
                #[cfg(feature = "sync")]
                None,
                &|| true,
            )
            .unwrap()
            .unwrap();
        let tree = store.repo.find_tree(staging.tree).unwrap();
        assert!(tree.get_name("exact.bin").is_some());
        assert!(tree.get_name("large.bin").is_none());
        assert_eq!(
            staging.omissions.omissions,
            [Omission {
                path: b"large.bin".to_vec(),
                kind: OmissionKind::TooLarge
            }]
        );
    }

    #[cfg(unix)]
    #[test]
    fn l3_staging_preserves_raw_names() {
        use std::os::unix::ffi::OsStrExt;
        let tmp = tempfile::tempdir().unwrap();
        let mut store = local_store(tmp.path());
        let raw = b"large-\xff.bin";
        let path = tmp.path().join(std::ffi::OsStr::from_bytes(raw));
        if let Err(err) = std::fs::write(&path, b"initial") {
            if cfg!(target_os = "macos") && err.raw_os_error() == Some(92) {
                return;
            }
            panic!("failed to write non-UTF-8 test file: {err}");
        }
        store.commit(&snapshot()).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(MAX_FILE + 1)
            .unwrap();
        let (_, staging) = store
            .commit_once(
                &snapshot(),
                #[cfg(feature = "sync")]
                None,
                &|| true,
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            staging.omissions.omissions,
            [Omission {
                path: raw.to_vec(),
                kind: OmissionKind::TooLarge
            }]
        );
        let tree = store.repo.find_tree(staging.tree).unwrap();
        let retained = tree.iter().find(|e| e.name_bytes() == raw).unwrap();
        assert_eq!(
            store.repo.find_blob(retained.id()).unwrap().content(),
            b"initial"
        );
    }

    #[test]
    fn l3_staging_bounds_omissions_and_records_excludes() {
        let tmp = tempfile::tempdir().unwrap();
        let mut store = local_store(tmp.path());
        let work = tmp.path().join("work");
        std::fs::create_dir(&work).unwrap();
        for i in 0..=MAX_OMISSIONS {
            std::fs::write(work.join(format!("{i:04}.kalem-tmp")), b"ignored").unwrap();
        }
        let (_, staging) = store
            .commit_once(
                &snapshot(),
                #[cfg(feature = "sync")]
                None,
                &|| true,
            )
            .unwrap()
            .unwrap();
        assert_eq!(staging.omissions.omissions.len(), MAX_OMISSIONS);
        assert!(
            staging
                .omissions
                .omissions
                .iter()
                .all(|o| o.kind == OmissionKind::Excluded)
        );
        assert_eq!(
            staging.omissions.overflow_scope.as_deref(),
            Some(b"work".as_slice())
        );
    }

    #[cfg(unix)]
    #[test]
    fn l3_staging_reports_unsupported_index_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let mut store = local_store(tmp.path());
        std::fs::write(tmp.path().join("file.txt"), b"hello").unwrap();
        std::os::unix::fs::symlink("file.txt", tmp.path().join("link.txt")).unwrap();
        store.commit(&snapshot()).unwrap();
        let (_, staging) = store
            .commit_once(
                &snapshot(),
                #[cfg(feature = "sync")]
                None,
                &|| true,
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            staging.omissions.omissions,
            [Omission {
                path: b"link.txt".to_vec(),
                kind: OmissionKind::Unsupported
            }]
        );
    }

    #[test]
    fn l3_no_interval_preserves_commit_bytes_and_oids() {
        #[derive(serde::Deserialize)]
        struct Baseline {
            kind: VersionKind,
            reason: Option<CheckpointReason>,
            title: Option<String>,
            origin: Option<String>,
            message: String,
            oid: String,
        }
        let cases: Vec<Baseline> =
            serde_json::from_str(include_str!("git/l3-commit-baseline.json")).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let mut store = local_store(tmp.path());
        std::fs::write(tmp.path().join("note.txt"), b"hello\n").unwrap();
        for case in cases {
            let id = store
                .commit(&NewVersion {
                    kind: case.kind,
                    reason: case.reason,
                    title: case.title.as_deref(),
                    origin: case.origin.as_deref(),
                    ..snapshot()
                })
                .unwrap()
                .unwrap();
            let commit = store.repo.find_commit(id).unwrap();
            assert_eq!(commit.message_raw_bytes(), case.message.as_bytes());
            assert_eq!(id.to_string(), case.oid);
        }
    }
}

#[cfg(feature = "sync")]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct LocalOrigin(u64);

#[cfg(feature = "sync")]
impl LocalOrigin {
    pub(crate) fn advance(&mut self) {
        self.0 = self.0.saturating_add(1);
    }

    pub(crate) fn number(self) -> Option<u64> {
        (self.0 != 0).then_some(self.0)
    }
}

#[cfg(feature = "sync")]
#[derive(Default)]
pub(super) struct CapturedOrigin(Option<LocalOrigin>);

#[cfg(feature = "sync")]
impl CapturedOrigin {
    fn eligible(&self, kind: VersionKind, current: LocalOrigin) -> bool {
        kind != VersionKind::Checkpoint || self.0 != Some(current)
    }

    fn record(&mut self, current: LocalOrigin) {
        self.0 = Some(current);
    }
}

#[cfg(all(test, feature = "sync"))]
#[test]
fn l3_origin_counted_at_commit_even_if_oid_parks() {
    let mut captured = CapturedOrigin::default();
    let mut current = LocalOrigin::default();
    assert!(captured.eligible(VersionKind::Checkpoint, current));
    captured.record(current);
    assert!(!captured.eligible(VersionKind::Checkpoint, current));
    assert!(captured.eligible(VersionKind::Snapshot, current));
    current.advance();
    assert!(captured.eligible(VersionKind::Checkpoint, current));
    captured.record(current);
    assert!(!captured.eligible(VersionKind::Checkpoint, current));
}
