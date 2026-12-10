use serde::{Deserialize, Serialize};

use super::super::format::{
    CONFLICTS_DIR, FOLDER_FILE, FolderFile, PROJECT_FILE, RECOVERY_DIR, from_yaml,
};
use super::super::{Disk, Inner, Shared, frontmatter, naming};
use super::{Sidecar, bytes_id, file_id, followed, join, list, split};
use crate::core::diff::diff;
use crate::core::model::{
    CheckpointReason, ConflictArrival, ConflictCompare, ConflictDetail, ConflictFileKind,
    ConflictFolderCompare, ConflictInfo, ConflictList, ConflictOrder, ConflictOrderEntry,
    ConflictOrderMatch, ConflictOutcome, ConflictRefusal, ConflictResolved, DiffGranularity,
    DocChange, Resolution, VersionKind,
};
use crate::core::watch::CoreEvent;
use crate::core::{Error, Result, log};

fn text_of(kind: ConflictFileKind, bytes: &[u8]) -> String {
    match kind {
        ConflictFileKind::Doc => {
            String::from_utf8_lossy(frontmatter::split_doc(bytes).body).into_owned()
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

pub(super) const JOURNAL_PREFIX: &str = ".resolve-";

pub(super) fn journal_name(id: &str) -> String {
    format!(
        "{JOURNAL_PREFIX}{}.json",
        crate::core::store::hash(id.as_bytes())
    )
}

fn journal_path(id: &str) -> String {
    join(CONFLICTS_DIR, &journal_name(id))
}

fn stage_path(id: &str) -> String {
    journal_path(id).replace(".json", ".data")
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    Prepared,
    Applied,
    HistoryDone,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Progress {
    pub(super) info: ConflictInfo,
    resolution: Resolution,
    request_revision: String,
    base: String,
    after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    written_doc: Option<DocChange>,
    saved: String,
    phase: Phase,
    version: Option<crate::core::model::Version>,
}

impl Progress {
    fn save(&self, disk: &mut Disk) -> Result<()> {
        disk.write(&journal_path(&self.info.id), &json(self))
    }
}

pub(super) fn pending(disk: &Disk, id: &str) -> Result<Option<Progress>> {
    let path = journal_path(id);
    if !safe_path(disk, &path)? {
        return Err(unsafe_target());
    }
    disk.read_opt(&path)?
        .map(|raw| {
            let progress: Progress = serde_json::from_slice(&raw)
                .map_err(|_| Error::Invalid("the saved resolution does not read".into()))?;
            if progress.info.id != id {
                return Err(Error::Invalid("the saved resolution does not match".into()));
            }
            Ok(progress)
        })
        .transpose()
}

fn json(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).expect("serializable conflict data")
}

pub(in crate::core::project) fn safe_path(disk: &Disk, path: &str) -> Result<bool> {
    if path.is_empty() || path.contains(['\\', '\0']) {
        return Ok(false);
    }
    let mut prefix = String::new();
    for part in path.split('/') {
        if !naming::plain_segment(part, cfg!(windows)) {
            return Ok(false);
        }
        prefix = join(&prefix, part);
        if disk.is_link(&prefix)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn parent_path(path: &str, kind: ConflictFileKind) -> &str {
    let containing = split(path).0;
    if kind == ConflictFileKind::Folder {
        split(containing).0
    } else {
        containing
    }
}

pub(super) fn parent_id(disk: &Disk, path: &str, kind: ConflictFileKind) -> Option<String> {
    let parent = parent_path(path, kind);
    file_id(
        disk,
        &join(
            parent,
            if parent.is_empty() {
                PROJECT_FILE
            } else {
                FOLDER_FILE
            },
        ),
    )
}

#[derive(Serialize)]
struct Child {
    path: String,
    id: Option<String>,
    title: Option<String>,
}

fn children(g: &Inner, dir: &str) -> Result<Vec<Child>> {
    let disk = &g.disk;
    if !disk.stat(dir)?.is_some_and(|entry| entry.is_dir) {
        return Ok(Vec::new());
    }
    let known: std::collections::HashMap<_, _> = g
        .store
        .nodes
        .values()
        .filter(|node| split(&node.path).0 == dir)
        .map(|node| (node.path.as_str(), node))
        .collect();
    let mut children = Vec::new();
    for entry in disk.list(dir)? {
        if !(entry.is_dir || entry.is_file)
            || super::super::reconcile::skip_in(disk, dir, &entry.name, entry.is_dir)
        {
            continue;
        }
        let path = join(dir, &entry.name);
        let file = if entry.is_dir {
            join(&path, FOLDER_FILE)
        } else {
            path.clone()
        };
        let raw = if safe_path(disk, &file)? {
            disk.read_opt(&file)?
        } else {
            None
        };
        let front = raw.as_deref().and_then(|raw| {
            if entry.is_dir {
                from_yaml::<FolderFile>(raw).ok().map(|f| f.front)
            } else {
                frontmatter::parse(raw).ok().map(|(_, front)| front)
            }
        });
        let node = known.get(path.as_str());
        let title = node.map(|node| node.title()).or_else(|| {
            front
                .as_ref()
                .map(|front| front.title_or(entry.name.strip_suffix(".md").unwrap_or(&entry.name)))
        });
        children.push(Child {
            path,
            id: front
                .and_then(|f| f.id)
                .filter(|id| super::super::ids::is_valid(id))
                .or_else(|| node.map(|node| node.id.clone())),
            title,
        });
    }
    children.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(children)
}

fn order(bytes: Option<&[u8]>, children: &[Child]) -> ConflictOrder {
    let Some(bytes) = bytes else {
        return ConflictOrder::Missing;
    };
    let Ok(file) = from_yaml::<FolderFile>(bytes) else {
        return ConflictOrder::Invalid;
    };
    ConflictOrder::Order {
        entries: file
            .order
            .into_iter()
            .zip(1..)
            .map(|(id, position)| {
                let mut matches = children
                    .iter()
                    .filter(|child| child.id.as_ref() == Some(&id));
                let (status, title) = match matches.next() {
                    None => (ConflictOrderMatch::Missing, None),
                    Some(child) if matches.next().is_none() => {
                        (ConflictOrderMatch::Found, child.title.clone())
                    }
                    Some(_) => (ConflictOrderMatch::Ambiguous, None),
                };
                ConflictOrderEntry {
                    id,
                    position,
                    title,
                    status,
                }
            })
            .collect(),
    }
}

fn folder_metadata(bytes: &[u8]) -> Option<serde_json::Value> {
    let mut file: serde_json::Value = from_yaml(bytes).ok()?;
    file.as_object_mut()?.remove("order");
    Some(file)
}

struct Sides {
    rows: Vec<ConflictInfo>,
    info: ConflictInfo,
    mine: Option<Vec<u8>>,
    saved: Option<Vec<u8>>,
    folder: Option<ConflictFolderCompare>,
    base: String,
    target_safe: bool,
    progress: Option<Progress>,
}

impl Sides {
    fn read(g: &Inner, id: &str) -> Result<Self> {
        if id.contains('/') || !safe_path(&g.disk, &join(CONFLICTS_DIR, id))? {
            return Err(Error::NotFound("that conflict copy".into()));
        }
        let rows = list(&g.disk, &g.store, &g.clock)?;
        let mut info = rows
            .iter()
            .find(|row| row.id == id)
            .cloned()
            .ok_or_else(|| Error::NotFound("that conflict copy".into()))?;
        let progress = pending(&g.disk, id)?;
        let copy = join(CONFLICTS_DIR, id);
        let saved = g.disk.read_opt(&copy)?;
        let sidecar_path = format!("{copy}.json");
        if !safe_path(&g.disk, &sidecar_path)? {
            return Err(Error::Invalid("the copy's record is unsafe".into()));
        }
        let record = g.disk.read_opt(&sidecar_path)?;
        let sidecar = record
            .as_deref()
            .and_then(|raw| serde_json::from_slice::<Sidecar>(raw).ok());
        if let Some(sidecar) = &sidecar {
            info.path = followed(&g.store, sidecar);
        }
        let path = &info.path;
        let blocked = crate::core::project::history::internal_path(path);
        let safe_path = !blocked && safe_path(&g.disk, path)?;
        let parent = safe_path
            .then(|| parent_id(&g.disk, path, info.kind))
            .flatten();
        let plain_file = safe_path && g.disk.stat(path)?.is_none_or(|entry| entry.is_file);
        let mine = if plain_file {
            g.disk.read_opt(path)?
        } else {
            None
        };
        let folder = info.kind == ConflictFileKind::Folder;
        let members = if folder && safe_path {
            children(g, split(path).0)?
        } else {
            Vec::new()
        };
        let target_safe = plain_file
            && match info.kind {
                ConflictFileKind::Folder | ConflictFileKind::Doc => {
                    let identity = info.doc_id.as_deref();
                    let actual = mine.as_deref().and_then(|b| bytes_id(path, b));
                    if mine.is_some() {
                        identity.is_some() && identity == actual.as_deref()
                    } else {
                        identity.is_some()
                            && sidecar
                                .as_ref()
                                .and_then(|s| s.parent_id.as_ref())
                                .is_some_and(|id| Some(id) == parent.as_ref())
                            && bytes_at_path_exists(&g.disk, split(path).0)?
                    }
                }
                ConflictFileKind::Project => {
                    mine.as_deref().and_then(|b| bytes_id(path, b)).as_deref()
                        == Some(g.config.id.as_str())
                }
                _ => mine.is_some() || bytes_at_path_exists(&g.disk, split(path).0)?,
            };
        let folder_compare = folder.then(|| ConflictFolderCompare {
            current: order(mine.as_deref(), &members),
            saved: order(saved.as_deref(), &members),
            metadata_changed: mine.as_deref().and_then(folder_metadata)
                != saved.as_deref().and_then(folder_metadata),
        });
        let digest = |raw: Option<&[u8]>| raw.map(crate::core::store::hash);
        let base = crate::core::store::hash(&json(&(
            &info.id,
            path,
            &info.doc_id,
            digest(record.as_deref()),
            &parent,
            members,
            digest(mine.as_deref()),
            digest(saved.as_deref()),
            target_safe,
            g.disk.stat(&copy)?.and_then(|entry| entry.modified),
        )));
        Ok(Self {
            rows,
            info,
            mine,
            saved,
            folder: folder_compare,
            base,
            target_safe,
            progress,
        })
    }

    fn revision(&self, instance: &str) -> String {
        crate::core::store::hash(&json(&(instance, &self.base)))
    }

    fn detail(&self, granularity: DiffGranularity) -> ConflictDetail {
        if self.info.kind == ConflictFileKind::Sketch {
            return ConflictDetail {
                info: self.info.clone(),
                mine: None,
                theirs: String::new(),
                diff: crate::core::model::Diff::default(),
            };
        }
        let mine = self
            .mine
            .as_deref()
            .map(|bytes| text_of(self.info.kind, bytes));
        let theirs = self
            .saved
            .as_deref()
            .map_or_else(String::new, |bytes| text_of(self.info.kind, bytes));
        let diff = diff(mine.as_deref().unwrap_or(""), &theirs, granularity);
        ConflictDetail {
            info: self.info.clone(),
            mine,
            theirs,
            diff,
        }
    }

    fn replacement(&self, g: &Inner, resolution: &Resolution) -> Result<Option<Vec<u8>>> {
        if matches!(resolution, Resolution::Mine) {
            return Ok(None);
        }
        let saved = self.saved.as_deref().ok_or_else(stale)?;
        if self.info.kind == ConflictFileKind::Folder
            && self.mine.is_none()
            && g.holds_missing_folder_file()
        {
            return Err(Error::Waiting("the folder file is waiting for Sync"));
        }
        if !self.target_safe {
            return Err(unsafe_target());
        }
        let mine = self.mine.as_deref();
        let mut bytes = match resolution {
            Resolution::Mine => unreachable!(),
            Resolution::Theirs if self.info.kind == ConflictFileKind::Doc => keep_id(saved, mine)?,
            Resolution::Theirs => saved.to_vec(),
            Resolution::Merged { text } if self.info.kind == ConflictFileKind::Doc => {
                let split = frontmatter::split_doc(mine.unwrap_or(saved));
                let gap = if split.has_frontmatter
                    && !split.prefix.ends_with(b"\n")
                    && !text.is_empty()
                {
                    split.newline.as_bytes()
                } else {
                    b""
                };
                [split.prefix, gap, text.as_bytes()].concat()
            }
            Resolution::Merged { text } => text.as_bytes().to_vec(),
        };
        let invalid = || Error::Invalid("the replacement file does not read".into());
        match self.info.kind {
            ConflictFileKind::Folder => {
                let dir = split(&self.info.path).0;
                if crate::core::research::is_research_path(dir)
                    || crate::core::codex::is_codex_path(dir)
                {
                    return Err(unsafe_target());
                }
                let mut file: FolderFile = from_yaml(&bytes).map_err(|_| invalid())?;
                if file.front.id.as_deref() != self.info.doc_id.as_deref() {
                    let id = self.info.doc_id.as_deref().ok_or_else(unsafe_target)?;
                    if file.front.id.as_ref().is_some_and(|old| !old.is_empty()) {
                        return Err(unsafe_target());
                    }
                    file.front.id = Some(id.to_string());
                    let prepended = super::super::reconcile::folder_id_prepend(&bytes, id);
                    bytes = if from_yaml::<FolderFile>(&prepended).ok().as_ref() == Some(&file) {
                        prepended
                    } else {
                        file.to_bytes()
                    };
                }
            }
            ConflictFileKind::Doc if bytes_id(&self.info.path, &bytes) != self.info.doc_id => {
                return Err(unsafe_target());
            }
            ConflictFileKind::Project => {
                let project =
                    super::super::format::project_from_yaml(&bytes).map_err(|_| invalid())?;
                if project.id != g.config.id {
                    return Err(unsafe_target());
                }
            }
            ConflictFileKind::Collections => {
                let _: Vec<serde_json::Value> = from_yaml(&bytes).map_err(|_| invalid())?;
            }
            ConflictFileKind::Sketch => {
                let stem =
                    crate::core::storyboard::roughs::sketch_id_from_rel_path(&self.info.path)
                        .ok_or_else(unsafe_target)?;
                crate::core::storyboard::sketch::parse_sketch(&bytes, Some(stem))?;
            }
            _ => {}
        }
        Ok((mine != Some(bytes.as_slice())).then_some(bytes))
    }
}

fn bytes_at_path_exists(disk: &Disk, dir: &str) -> Result<bool> {
    Ok(dir.is_empty() || disk.stat(dir)?.is_some_and(|entry| entry.is_dir))
}

fn stale() -> Error {
    Error::Conflict("this comparison".into())
}

fn refusal(error: Error) -> ConflictRefusal {
    match error {
        Error::NoProject => ConflictRefusal::WrongOpen,
        Error::Conflict(_) | Error::NotFound(_) => ConflictRefusal::Stale,
        Error::Invalid(ref reason) if reason == "the copy has no safe place to write" => {
            ConflictRefusal::UnsafeTarget
        }
        Error::Invalid(_) | Error::Format { .. } | Error::UnsupportedVersion(_) => {
            ConflictRefusal::Invalid
        }
        Error::Waiting(_) => ConflictRefusal::Deferred,
        _ => ConflictRefusal::Retry,
    }
}

fn unsafe_target() -> Error {
    Error::Invalid("the copy has no safe place to write".into())
}

fn sync_directory(disk: &Disk, dir: &str) -> Result<()> {
    let absolute = disk.checked_abs(dir)?;
    disk.fs
        .sync_dir(&absolute)
        .map_err(|error| super::super::io_err(&absolute, error))
}

pub(crate) fn keep_recovery(disk: &mut Disk, id: &str, bytes: &[u8]) -> Result<String> {
    if !safe_path(disk, RECOVERY_DIR)? {
        return Err(unsafe_target());
    }
    disk.mkdir(RECOVERY_DIR)?;
    let (stem, ext) = match id.rfind('.') {
        Some(i) if i > 0 => id.split_at(i),
        _ => (id, ""),
    };
    let (path, existing) = (1..)
        .find_map(|n| {
            let name = if n == 1 {
                id.to_string()
            } else {
                format!("{stem}-{n}{ext}")
            };
            let path = join(RECOVERY_DIR, &name);
            let found = safe_path(disk, &path).and_then(|safe| {
                if safe {
                    disk.read_opt(&path)
                } else {
                    Ok(Some(Vec::new()))
                }
            });
            match found {
                Ok(Some(found)) if found != bytes || disk.is_link(&path).unwrap_or(true) => None,
                other => Some((path, other)),
            }
        })
        .expect("a free recovery name");
    if existing?.is_none() {
        disk.write(&path, bytes)?;
    }
    sync_directory(disk, RECOVERY_DIR)?;
    sync_directory(disk, ".kalem")?;
    Ok(path)
}

fn discard_preparation(g: &mut Inner, id: &str) -> Result<()> {
    remove_if_present(&mut g.disk, &journal_path(id))?;
    sync_directory(&g.disk, CONFLICTS_DIR)?;
    remove_if_present(&mut g.disk, &stage_path(id))
}

fn remove_if_present(disk: &mut Disk, path: &str) -> Result<()> {
    if disk.stat(path)?.is_some() {
        disk.remove_file(path)?;
    }
    Ok(())
}

fn history_covers(slot: &super::super::history::Slot, path: &str, bytes: &[u8]) -> bool {
    let super::super::history::Slot::On(store) = slot else {
        return false;
    };
    store
        .head()
        .and_then(|head| store.tree_of(head).ok())
        .and_then(|tree| store.files_at(tree).ok())
        .is_some_and(|files| {
            let hash = git2::Oid::hash_object(git2::ObjectType::Blob, bytes).ok();
            files
                .iter()
                .any(|(name, blob)| name == path && Some(*blob) == hash)
        })
}

fn doc_change(id: &str, bytes: &[u8]) -> DocChange {
    let body = frontmatter::split_doc(bytes).body;
    DocChange {
        id: id.to_string(),
        hash: crate::core::store::hash(body),
        counts: crate::core::counts::count(&String::from_utf8_lossy(body)),
    }
}

impl Inner {
    fn check_conflict_open(&self, instance: Option<&str>) -> Result<()> {
        if !self.conflicts_active || instance.is_some_and(|id| self.open.instance != id) {
            return Err(Error::NoProject);
        }
        Ok(())
    }

    fn conflict_snapshot(&self) -> Result<ConflictList> {
        Ok(ConflictList {
            instance: self.open.instance.clone(),
            sequence: self.conflict_sequence,
            conflicts: list(&self.disk, &self.store, &self.clock)?,
            incomplete: None,
        })
    }

    pub(in crate::core::project) fn conflict_events(&mut self, paths: &[String]) -> Vec<CoreEvent> {
        if paths.is_empty() || !self.conflicts_active {
            return Vec::new();
        }
        self.conflict_sequence += 1;
        match self.conflict_snapshot() {
            Ok(list) => {
                let fresh = list
                    .conflicts
                    .iter()
                    .filter(|row| paths.iter().any(|path| split(path).1 == row.id))
                    .cloned()
                    .collect();
                vec![
                    CoreEvent::Conflicts(list.conflicts.clone()),
                    CoreEvent::ConflictArrival(ConflictArrival { list, fresh }),
                ]
            }
            Err(error) => {
                log(&format!(
                    "conflicts not listed: {}",
                    self.disk.shown_err(&error)
                ));
                Vec::new()
            }
        }
    }

    fn conflict_result(
        &mut self,
        progress: &Progress,
        mut rows_before: Vec<ConflictInfo>,
        finished: bool,
    ) -> (ConflictList, ConflictResolved) {
        self.conflict_sequence += 1;
        let list = self.conflict_snapshot().unwrap_or_else(|error| {
            log(&format!(
                "conflicts not listed after choice: {}",
                self.disk.shown_err(&error)
            ));
            if finished {
                rows_before.retain(|row| row.id != progress.info.id);
            }
            ConflictList {
                instance: self.open.instance.clone(),
                sequence: self.conflict_sequence,
                conflicts: rows_before,
                incomplete: Some(true),
            }
        });
        let changed = if progress.after.is_some() && progress.info.kind == ConflictFileKind::Doc {
            progress.info.doc_id.as_ref().and_then(|id| {
                let path = &progress.info.path;
                if safe_path(&self.disk, path).ok() == Some(true)
                    && let Ok(Some(bytes)) = self.disk.read_opt(path)
                    && bytes_id(path, &bytes).as_ref() == Some(id)
                {
                    Some(doc_change(id, &bytes))
                } else {
                    progress.written_doc.clone()
                }
            })
        } else {
            None
        };
        let result = ConflictResolved {
            instance: Some(list.instance.clone()),
            sequence: Some(list.sequence),
            wrote_target: Some(progress.after.is_some()),
            list_incomplete: list.incomplete,
            conflicts: list.conflicts.clone(),
            version: progress.version.clone(),
            changed: changed.into_iter().collect(),
            tree: self.store.tree(),
        };
        (list, result)
    }
}

impl Shared {
    pub fn conflicts_list(&self) -> Result<Vec<ConflictInfo>> {
        Ok(self.conflicts_scoped(None)?.conflicts)
    }

    pub fn conflicts_scoped(&self, instance: Option<&str>) -> Result<ConflictList> {
        let g = self.inner();
        g.check_conflict_open(instance)?;
        g.conflict_snapshot()
    }

    pub fn acknowledge_conflict(&self, instance: &str, id: &str) -> Result<ConflictList> {
        let mut g = self.inner();
        g.check_conflict_open(Some(instance))?;
        let mut list = g.conflict_snapshot()?;
        let Some(copy) = list.conflicts.iter_mut().find(|copy| copy.id == id) else {
            return Ok(list);
        };
        if copy.notice_unread == Some(true) {
            let sidecar = join(CONFLICTS_DIR, &format!("{id}.json"));
            let notice = join(CONFLICTS_DIR, &super::notice_name(id));
            if id.contains('/') || !safe_path(&g.disk, &sidecar)? || !safe_path(&g.disk, &notice)? {
                return Err(Error::Invalid("unsafe conflict notice".into()));
            }
            let digest = crate::core::store::hash(&g.disk.read(&sidecar)?);
            g.disk.write(&notice, digest.as_bytes())?;
            g.conflict_sequence += 1;
            list.sequence = g.conflict_sequence;
            copy.notice_unread = None;
        }
        Ok(list)
    }

    pub(in crate::core::project) fn emit_conflicts(&self, paths: &[String]) {
        if paths.is_empty() {
            return;
        }
        let events = self.inner().conflict_events(paths);
        for event in events {
            self.emit(event);
        }
    }

    pub fn conflict_read(&self, id: &str, granularity: DiffGranularity) -> Result<ConflictDetail> {
        self.conflict_read_in(None, id, granularity)
    }

    pub fn conflict_read_in(
        &self,
        instance: Option<&str>,
        id: &str,
        granularity: DiffGranularity,
    ) -> Result<ConflictDetail> {
        let g = self.inner();
        g.check_conflict_open(instance)?;
        Ok(Sides::read(&g, id)?.detail(granularity))
    }

    pub fn conflict_compare(
        &self,
        instance: &str,
        id: &str,
        granularity: DiffGranularity,
    ) -> Result<ConflictCompare> {
        let mut g = self.inner();
        g.check_conflict_open(Some(instance))?;
        let sides = Sides::read(&g, id)?;
        g.guarded_conflicts.insert(id.to_string());
        Ok(Self::comparison(&g, instance, id, granularity, sides))
    }

    fn comparison(
        g: &Inner,
        instance: &str,
        id: &str,
        granularity: DiffGranularity,
        sides: Sides,
    ) -> ConflictCompare {
        let cleanup_pending = sides.progress.as_ref().is_some_and(|progress| {
            progress.phase != Phase::Prepared
                || g.disk.stat(&stage_path(id)).ok().flatten().is_none()
        });
        let pending_finishable = !cleanup_pending
            && sides.target_safe
            && sides.progress.as_ref().is_some_and(|progress| {
                progress.base == sides.base && progress.info.path == sides.info.path
            });
        ConflictCompare {
            instance: instance.to_string(),
            revision: sides.revision(instance),
            detail: sides.detail(granularity),
            saved_refusal: sides.replacement(g, &Resolution::Theirs).err().map(refusal),
            cleanup_pending,
            pending_finishable,
            folder: sides.folder,
            pending_resolution: sides.progress.map(|progress| progress.resolution),
        }
    }

    pub fn conflict_resolve(&self, id: &str, resolution: &Resolution) -> Result<ConflictResolved> {
        self.conflict_resolve_in(None, id, resolution)
    }

    pub fn conflict_resolve_in(
        &self,
        instance: Option<&str>,
        id: &str,
        resolution: &Resolution,
    ) -> Result<ConflictResolved> {
        let outcome = self.resolve_conflict(instance, id, None, resolution, false)?;
        match outcome {
            ConflictOutcome::Applied { result, .. }
            | ConflictOutcome::CleanupPending { result, .. } => Ok(result),
            ConflictOutcome::Refused { .. } => unreachable!("only guarded calls return refused"),
        }
    }

    pub fn conflict_choose(
        &self,
        instance: &str,
        id: &str,
        revision: &str,
        resolution: &Resolution,
    ) -> ConflictOutcome {
        match self.resolve_conflict(Some(instance), id, Some(revision), resolution, false) {
            Ok(outcome) => outcome,
            Err(error) => ConflictOutcome::Refused {
                instance: instance.to_string(),
                reason: refusal(error),
            },
        }
    }

    pub fn conflict_finish(
        &self,
        instance: &str,
        id: &str,
        revision: &str,
        resolution: &Resolution,
    ) -> ConflictOutcome {
        match self.resolve_conflict(Some(instance), id, Some(revision), resolution, true) {
            Ok(outcome) => outcome,
            Err(error) => ConflictOutcome::Refused {
                instance: instance.to_string(),
                reason: refusal(error),
            },
        }
    }

    pub fn conflict_discard(
        &self,
        instance: &str,
        id: &str,
        revision: &str,
        resolution: &Resolution,
    ) -> Result<ConflictCompare> {
        let _slot = self.store();
        let mut g = self.inner();
        g.check_conflict_open(Some(instance))?;
        let mut sides = Sides::read(&g, id)?;
        let exact = sides.progress.as_ref().is_some_and(|progress| {
            progress.phase == Phase::Prepared && &progress.resolution == resolution
        });
        if !exact || sides.revision(instance) != revision || g.disk.stat(&stage_path(id))?.is_none()
        {
            return Err(stale());
        }
        discard_preparation(&mut g, id)?;
        sides.progress = None;
        Ok(Self::comparison(
            &g,
            instance,
            id,
            DiffGranularity::Word,
            sides,
        ))
    }

    fn resolve_conflict(
        &self,
        instance: Option<&str>,
        id: &str,
        revision: Option<&str>,
        resolution: &Resolution,
        prepared_only: bool,
    ) -> Result<ConflictOutcome> {
        self.inner().check_conflict_open(instance)?;
        let mut slot = self.store();
        let mut g = self.inner();
        g.check_conflict_open(instance)?;
        if revision.is_none() && g.guarded_conflicts.contains(id) {
            return Err(stale());
        }
        let mut sides = Sides::read(&g, id)?;
        let pending_rename = sides
            .progress
            .as_ref()
            .is_some_and(|progress| progress.phase == Phase::Prepared)
            && g.disk.stat(&stage_path(id))?.is_some();
        if revision.is_some()
            && sides.info.kind == ConflictFileKind::Folder
            && matches!(resolution, Resolution::Merged { .. })
            && (sides.progress.is_none() || pending_rename)
        {
            return Err(unsafe_target());
        }
        if prepared_only
            && (!pending_rename
                || !sides.progress.as_ref().is_some_and(|progress| {
                    progress.base == sides.base && &progress.resolution == resolution
                }))
        {
            return Err(stale());
        }
        let supplied = revision;
        let current = sides.revision(&g.open.instance);
        let retry = sides
            .progress
            .as_ref()
            .is_some_and(|p| Some(p.request_revision.as_str()) == supplied);
        if supplied.is_some_and(|want| want != current) && !retry {
            return Err(stale());
        }
        if let Some(progress) = &sides.progress
            && pending_rename
            && (progress.base != sides.base || &progress.resolution != resolution)
        {
            if supplied.is_some_and(|want| want != current) {
                return Err(stale());
            }
            sides.replacement(&g, resolution)?;
            discard_preparation(&mut g, id)?;
            sides.progress = None;
        }
        let mut progress = if let Some(progress) = sides.progress.take() {
            if &progress.resolution != resolution {
                return Err(stale());
            }
            progress
        } else {
            let replacement = sides.replacement(&g, resolution)?;
            drop(g);
            self.checkpoint_if_on(&mut slot, CheckpointReason::BeforeResolve)?;
            g = self.inner();
            g.check_conflict_open(instance)?;
            if revision.is_none() && g.guarded_conflicts.contains(id) {
                return Err(stale());
            }
            let checked = Sides::read(&g, id)?;
            if checked.base != sides.base {
                return Err(stale());
            }
            if checked.progress.is_some() {
                return Err(stale());
            }
            checked.replacement(&g, resolution)?;
            let staged = stage_path(id);
            if !safe_path(&g.disk, &staged)? {
                return Err(unsafe_target());
            }
            remove_if_present(&mut g.disk, &staged)?;
            let written_doc = if sides.info.kind == ConflictFileKind::Doc {
                sides
                    .info
                    .doc_id
                    .as_deref()
                    .zip(replacement.as_deref())
                    .map(|(id, bytes)| doc_change(id, bytes))
            } else {
                None
            };
            let mut progress = Progress {
                info: sides.info,
                resolution: resolution.clone(),
                request_revision: current,
                base: sides.base,
                after: replacement.as_deref().map(crate::core::store::hash),
                written_doc,
                saved: crate::core::store::hash(sides.saved.as_deref().ok_or_else(stale)?),
                phase: Phase::Prepared,
                version: None,
            };
            let saved = sides.saved.as_deref().ok_or_else(stale)?;
            if replacement.as_deref() != Some(saved) {
                let _ = keep_recovery(&mut g.disk, id, saved)?;
            }
            if let Some(bytes) = replacement.as_deref() {
                if let Some(mine) = sides.mine.as_deref()
                    && !history_covers(&slot, &progress.info.path, mine)
                {
                    let _ = keep_recovery(&mut g.disk, &format!("previous-{id}"), mine)?;
                }
                g.disk.write(&staged, bytes)?;
            } else {
                progress.phase = Phase::Applied;
            }
            if Sides::read(&g, id)?.base != progress.base {
                remove_if_present(&mut g.disk, &stage_path(id))?;
                return Err(stale());
            }
            progress.save(&mut g.disk)?;
            progress
        };
        let finished = self.finish_conflict(&mut slot, g, &mut progress);
        let finished = match finished {
            Ok(()) => true,
            Err(error) if progress.phase == Phase::Prepared => return Err(error),
            Err(error) => {
                log(&format!(
                    "conflict cleanup pending: {}",
                    crate::core::shown::err(&error)
                ));
                false
            }
        };
        let (list, result) = {
            let mut g = self.inner();
            if finished {
                g.guarded_conflicts.remove(id);
            }
            g.conflict_result(&progress, sides.rows, finished)
        };
        drop(slot);
        self.emit_codex();
        if progress.info.kind == ConflictFileKind::Sketch {
            let (assets, sketch_event) = {
                let mut g = self.inner();
                g.sketch_underlays.remove(&progress.info.path);
                g.asset_probes.remove(&progress.info.path);
                let assets = g.assets_list().ok();
                let rev_hash = progress.after.clone().or_else(|| {
                    g.disk
                        .read_opt(&progress.info.path)
                        .ok()
                        .flatten()
                        .map(|b| crate::core::store::hash(&b))
                });
                let ev = rev_hash.map(|rev_hash| crate::core::model::SketchSavedEvent {
                    path: progress.info.path.clone(),
                    rev_hash,
                });
                (assets, ev)
            };
            if let Some(assets) = assets {
                self.emit(CoreEvent::Assets(assets));
            }
            if let Some(ev) = sketch_event {
                self.emit(CoreEvent::SketchSaved(ev));
            }
            self.emit(CoreEvent::Conflicts(list.conflicts.clone()));
        }
        Ok(if finished {
            ConflictOutcome::Applied { list, result }
        } else {
            ConflictOutcome::CleanupPending { list, result }
        })
    }

    fn finish_conflict<'a>(
        &'a self,
        slot: &mut super::super::history::Slot,
        mut g: std::sync::MutexGuard<'a, Inner>,
        progress: &mut Progress,
    ) -> Result<()> {
        let id = &progress.info.id;
        let target = &progress.info.path;
        if progress.phase == Phase::Prepared {
            let staged = stage_path(id);
            if !safe_path(&g.disk, &staged)? {
                return Err(unsafe_target());
            }
            if let Some(bytes) = g.disk.read_opt(&staged)? {
                let checked = Sides::read(&g, id)?;
                if !checked.target_safe
                    || crate::core::project::history::internal_path(target)
                    || checked.info.path != *target
                    || !safe_path(&g.disk, target)?
                {
                    return Err(unsafe_target());
                }
                if progress.base != checked.base
                    || progress.after.as_deref() != Some(crate::core::store::hash(&bytes).as_str())
                {
                    return Err(stale());
                }
                if progress.info.kind == ConflictFileKind::Folder
                    && g.holds_missing_folder_file()
                    && g.disk.stat(target)?.is_none()
                {
                    return Err(Error::Waiting("the folder file is waiting for Sync"));
                }
                g.disk.rename(&staged, target)?;
            }
            progress.phase = Phase::Applied;
            sync_directory(&g.disk, split(target).0)?;
            sync_directory(&g.disk, CONFLICTS_DIR)?;
            progress.save(&mut g.disk)?;
        }
        if progress.phase == Phase::Applied {
            if progress.after.is_some() {
                if target == PROJECT_FILE {
                    g.reload_config()?;
                }
                if g.rescan().is_none() || g.stale {
                    return Err(Error::Unavailable("the binder needs another try"));
                }
                drop(g);
                progress.version = self.commit_if_on(slot, VersionKind::Resolve, None)?;
                g = self.inner();
            }
            progress.phase = Phase::HistoryDone;
            progress.save(&mut g.disk)?;
        }
        let copy = join(CONFLICTS_DIR, id);
        if g.disk
            .read_opt(&copy)?
            .is_some_and(|bytes| crate::core::store::hash(&bytes) != progress.saved)
        {
            return Err(stale());
        }
        remove_if_present(&mut g.disk, &format!("{copy}.json"))?;
        remove_if_present(&mut g.disk, &copy)?;
        remove_if_present(&mut g.disk, &join(CONFLICTS_DIR, &super::notice_name(id)))?;
        sync_directory(&g.disk, CONFLICTS_DIR)?;
        remove_if_present(&mut g.disk, &journal_path(id))?;
        Ok(())
    }
}

fn keep_id(theirs: &[u8], mine: Option<&[u8]>) -> Result<Vec<u8>> {
    let my_id = mine
        .and_then(|m| frontmatter::parse(m).ok())
        .and_then(|(_, f)| f.id);
    let Some(my_id) = my_id else {
        return Ok(theirs.to_vec());
    };
    let (split, front) = frontmatter::parse(theirs)
        .map_err(|_| Error::Invalid("the saved document does not read".into()))?;
    if front.id.as_deref() == Some(my_id.as_str()) {
        return Ok(theirs.to_vec());
    }
    let mut new = front.clone();
    new.id = Some(my_id.clone());
    let bytes = if front.id.is_none() {
        frontmatter::insert_id(theirs, &my_id)
    } else {
        frontmatter::edit_doc_lines(theirs, &front, &new)
            .unwrap_or_else(|| [new.to_block().as_slice(), split.body].concat())
    };
    Ok(bytes)
}
