use super::{DiskHook, Project, Shared};

#[cfg(feature = "sync")]
use super::syncroot;
#[cfg(feature = "sync")]
use crate::core::Result;
#[cfg(feature = "sync")]
use crate::core::fs::{ProjectFs, StdFs};
#[cfg(feature = "sync")]
use kalem_sync_engine::crypto::unicode::fold_path;
#[cfg(feature = "sync")]
use kalem_sync_engine::local::Opaque;
#[cfg(feature = "sync")]
use kalem_sync_engine::model::{B3, Ident, IdentOf};
#[cfg(feature = "sync")]
use kalem_sync_engine::state::{Base, SyncState};
#[cfg(feature = "sync")]
use std::collections::BTreeMap;
#[cfg(feature = "sync")]
use std::path::Path;
#[cfg(feature = "sync")]
use std::sync::Arc;

#[cfg(feature = "sync")]
fn sync_title(g: &super::Inner) -> String {
    if g.config.title.trim().is_empty() {
        g.disk
            .root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        g.config.title.clone()
    }
}

#[cfg(feature = "sync")]
impl super::Inner {
    pub(super) fn sync_save_stamp(&self) -> crate::core::model::SyncSaveStamp {
        crate::core::model::SyncSaveStamp {
            instance: self.open.instance.clone(),
            generation: self.disk.changes.load(std::sync::atomic::Ordering::SeqCst),
        }
    }
}

impl Shared {
    #[cfg(feature = "sync")]
    pub fn sync_save_stamp(&self) -> crate::core::model::SyncSaveStamp {
        self.inner().sync_save_stamp()
    }

    pub fn disk_subscribe(&self, kalem: DiskHook, external: DiskHook) {
        let mut g = self.inner();
        g.disk.subscribe(kalem);
        g.disk.subscribe_external(external);
    }

    #[cfg(feature = "sync")]
    pub fn disk_unsubscribe_if(&self, kalem: &DiskHook, external: &DiskHook) {
        let mut g = self.inner();
        if g.disk.hook.as_ref().is_some_and(|h| Arc::ptr_eq(h, kalem)) {
            g.disk.unsubscribe();
        }
        if g.disk
            .external
            .as_ref()
            .is_some_and(|h| Arc::ptr_eq(h, external))
        {
            g.disk.unsubscribe_external();
        }
    }

    pub fn disk_hooks_dead(&self) -> bool {
        self.with_live_disk_hooks(|| ()).is_none()
    }

    pub(crate) fn with_live_disk_hooks<T>(&self, take: impl FnOnce() -> T) -> Option<T> {
        let g = self.inner();
        (!g.disk.hooks_dead()).then(take)
    }

    #[cfg(feature = "sync")]
    pub fn set_opaque(&self, opaque: Opaque) {
        self.inner().opaque = opaque;
    }

    #[cfg(feature = "sync")]
    pub fn set_syncs_through_kalem(&self, syncs: bool) {
        self.inner().disk.kalem_sync = syncs;
    }

    #[cfg(feature = "sync")]
    pub fn syncs_through_kalem(&self) -> bool {
        self.inner().disk.kalem_sync
    }

    #[cfg(feature = "sync")]
    pub fn set_awaits_first_sync(&self, awaits: bool) {
        self.inner().disk.awaits_first_sync = awaits;
    }

    #[cfg(feature = "sync")]
    pub fn set_opened_bound(&self, bound: bool) {
        self.inner().disk.opened_bound = bound;
    }

    #[cfg(feature = "sync")]
    pub fn opened_bound(&self) -> bool {
        self.inner().disk.opened_bound
    }

    #[cfg(feature = "sync")]
    pub fn awaits_first_sync(&self) -> bool {
        self.inner().disk.awaits_first_sync
    }

    #[cfg(feature = "sync")]
    pub fn sync_root(&self) -> std::path::PathBuf {
        self.inner().disk.root.clone()
    }

    #[cfg(feature = "sync")]
    pub fn sync_titles(&self, paths: &[String]) -> Vec<Option<String>> {
        self.sync_labels(paths, false)
            .into_iter()
            .map(|entry| entry.map(|entry| entry.title))
            .collect()
    }

    #[cfg(feature = "sync")]
    pub fn sync_bulk_details(
        &self,
        paths: &[String],
    ) -> (Vec<String>, crate::core::sync_model::SyncBulkCounts) {
        use crate::core::sync_model::{BULK_TITLES_MAX, SyncBulkCounts};
        let mut counts = SyncBulkCounts {
            scenes: 0,
            folders: 0,
        };
        let mut titles = Vec::new();
        for (path, entry) in paths.iter().zip(self.sync_labels(paths, true)) {
            if in_scope(path) && (path.starts_with("manuscript/") || path.starts_with("trash/")) {
                if path.ends_with("/_folder.yaml") {
                    counts.folders += 1;
                } else if path.starts_with("manuscript/")
                    || entry.as_ref().is_some_and(|entry| entry.scene)
                {
                    counts.scenes += 1;
                }
            }
            if let Some(entry) = entry
                && titles.len() < BULK_TITLES_MAX
            {
                titles.push(entry.title);
            }
        }
        (titles, counts)
    }

    #[cfg(feature = "sync")]
    fn sync_labels(
        &self,
        paths: &[String],
        memo: bool,
    ) -> Vec<Option<crate::core::store::TitleMemo>> {
        use crate::core::store::{NodeData, TitleMemo};
        let suffix = format!("/{}", super::format::FOLDER_FILE);
        let g = self.inner();
        paths
            .iter()
            .map(|path| {
                let (node_path, folder) = match path.strip_suffix(&suffix) {
                    Some(dir) => (dir, true),
                    None => (path.as_str(), false),
                };
                let live = g.store.nodes.values().find(|node| {
                    node.path == node_path && matches!(node.data, NodeData::Folder { .. }) == folder
                });
                if live.is_some() || !memo {
                    return live.map(TitleMemo::from);
                }
                g.titles_memo
                    .iter()
                    .rev()
                    .find(|entry| {
                        (entry.path == *path || entry.path == node_path) && entry.folder == folder
                    })
                    .cloned()
            })
            .collect()
    }

    #[cfg(feature = "sync")]
    pub fn sync_node_ids(&self, paths: &[String]) -> Vec<Option<String>> {
        use crate::core::store::NodeData;
        let g = self.inner();
        paths
            .iter()
            .map(|path| {
                g.store
                    .nodes
                    .iter()
                    .find(|(_, node)| {
                        node.path == *path
                            && matches!(node.data, NodeData::Doc(_))
                            && !super::research::is_research_node(node)
                    })
                    .map(|(id, _)| id.clone())
            })
            .collect()
    }

    #[cfg(feature = "sync")]
    pub fn sync_node_path(&self, node_id: &str) -> Option<String> {
        use crate::core::store::NodeData;
        let g = self.inner();
        g.store
            .nodes
            .get(node_id)
            .filter(|node| matches!(node.data, NodeData::Doc(_)))
            .map(|node| node.path.clone())
    }

    #[cfg(feature = "sync")]
    pub fn sync_book(&self) -> (String, String) {
        let g = self.inner();
        (g.config.id.clone(), sync_title(&g))
    }

    #[cfg(feature = "sync")]
    fn try_settings_lock(&self) -> Option<std::sync::MutexGuard<'_, super::Inner>> {
        use std::sync::atomic::Ordering;
        if self.waiters.load(Ordering::SeqCst) > 0 {
            return None;
        }
        self.inner.try_lock().ok()
    }

    #[cfg(all(test, feature = "sync"))]
    pub(crate) fn hold_for_test(&self) -> impl Sized + '_ {
        self.inner()
    }

    #[cfg(feature = "sync")]
    pub fn try_sync_title(&self) -> Option<String> {
        self.try_settings_lock().map(|g| sync_title(&g))
    }

    #[cfg(feature = "sync")]
    pub fn try_sync_titles(&self, paths: &[String]) -> Option<Vec<Option<String>>> {
        use std::collections::HashMap;
        use std::sync::atomic::Ordering;

        use crate::core::store::NodeData;
        let suffix = format!("/{}", super::format::FOLDER_FILE);
        let wanted = |path: &str| -> (String, bool) {
            match path.strip_suffix(&suffix) {
                Some(dir) => (dir.to_owned(), true),
                None => (path.to_owned(), false),
            }
        };
        let mut found: HashMap<(String, bool), Option<String>> =
            paths.iter().map(|path| (wanted(path), None)).collect();
        let g = self.try_settings_lock()?;
        let mut left = found.len();
        for (n, node) in g.store.nodes.values().enumerate() {
            if left == 0 {
                break;
            }
            #[cfg(test)]
            if n == 0 {
                title_scan_tests::at_scan_start();
            }
            if n % 64 == 63 && self.waiters.load(Ordering::SeqCst) > 0 {
                return None;
            }
            let folder = matches!(node.data, NodeData::Folder { .. });
            if let Some(slot) = found.get_mut(&(node.path.clone(), folder))
                && slot.is_none()
            {
                *slot = Some(node.title().to_owned());
                left -= 1;
            }
        }
        drop(g);
        Some(
            paths
                .iter()
                .map(|path| found.get(&wanted(path)).cloned().flatten())
                .collect(),
        )
    }

    #[cfg(feature = "sync")]
    pub fn sync_sizes(&self, paths: &[String]) -> Vec<Option<u64>> {
        let g = self.inner();
        paths
            .iter()
            .map(|path| {
                g.disk
                    .stat(path)
                    .ok()
                    .flatten()
                    .filter(|entry| entry.is_file)
                    .map(|entry| entry.size)
            })
            .collect()
    }
}

impl Project {
    pub fn disk_subscribe(&self, kalem: DiskHook, external: DiskHook) {
        self.shared.disk_subscribe(kalem, external);
    }

    pub fn disk_hooks_dead(&self) -> bool {
        self.shared.disk_hooks_dead()
    }

    #[cfg(feature = "sync")]
    pub fn set_opaque(&self, opaque: Opaque) {
        self.shared.set_opaque(opaque);
    }

    #[cfg(feature = "sync")]
    pub fn set_syncs_through_kalem(&self, syncs: bool) {
        self.shared.set_syncs_through_kalem(syncs);
    }

    #[cfg(feature = "sync")]
    pub fn open_seeded(root: &Path, seed: Opaque) -> Result<Project> {
        Self::open_env_seeded(
            Arc::new(StdFs),
            root,
            &|k| std::env::var(k).ok(),
            cfg!(windows),
            seed,
            BTreeMap::new(),
        )
    }

    #[cfg(feature = "sync")]
    pub fn open_env_seeded(
        fs: Arc<dyn ProjectFs>,
        root: &Path,
        env: &syncroot::EnvFn,
        windows: bool,
        seed: Opaque,
        idents: BTreeMap<String, String>,
    ) -> Result<Project> {
        let mut disk = Self::open_disk_for(fs, root, env, windows);
        disk.kalem_sync = true;
        Self::open_disk(disk, seed, idents)
    }
}

#[cfg(feature = "sync")]
pub fn ident_paths(state: &SyncState) -> BTreeMap<String, String> {
    state
        .entries
        .values()
        .filter(|entry| matches!(entry.base, Base::Live { .. }))
        .filter_map(|entry| {
            entry
                .ident
                .as_ref()
                .map(|ident| (ident.as_str().to_owned(), entry.path.clone()))
        })
        .collect()
}

#[cfg(feature = "sync")]
pub fn in_scope(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let segments: Vec<&str> = path.split('/').collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return false;
    }
    if segments.iter().any(|segment| segment.starts_with('.')) {
        return false;
    }
    let name = segments[segments.len() - 1];
    match segments[0] {
        "manuscript" | "trash" => {
            if segments.len() < 2 {
                return false;
            }
            if segments[1..].iter().any(|segment| segment.starts_with('~')) {
                return false;
            }
            if segments.iter().any(|segment| is_conflict_name(segment)) {
                return false;
            }
            if segments[1..segments.len() - 1].contains(&FOLDER_FILE) {
                return false;
            }
            if segments.len() == 2 && segments[0] == "trash" && name == FOLDER_FILE {
                return false;
            }
            name.ends_with(".md") || name == FOLDER_FILE
        }
        "codex" => {
            if segments.len() < 3 {
                return false;
            }
            let kind_ok = BUILTIN_KINDS.contains(&segments[1])
                || (segments[1] == "custom" && segments.len() > 3 && is_custom_id(segments[2]));
            if !kind_ok || !name.ends_with(".md") {
                return false;
            }
            if segments[1..].iter().any(|segment| segment.starts_with('~')) {
                return false;
            }
            if segments[1..segments.len() - 1].contains(&FOLDER_FILE) {
                return false;
            }
            !segments.iter().any(|segment| is_conflict_name(segment))
        }
        "research" => {
            if segments.iter().any(|segment| segment.ends_with(TMP_SUFFIX)) {
                return false;
            }
            if is_conflict_name(name) {
                return false;
            }
            match name.rfind('.') {
                Some(i) if i > 0 => is_note_ext(&name[i + 1..].to_lowercase()),
                _ => false,
            }
        }
        _ => false,
    }
}

#[cfg(feature = "sync")]
pub fn id_line_ident(path: &str, bytes: &[u8]) -> Option<Ident> {
    id_line(path, bytes).and_then(|id| Ident::parse(&id))
}

#[cfg(feature = "sync")]
pub fn id_line(path: &str, bytes: &[u8]) -> Option<String> {
    let yaml = if path.rsplit('/').next().unwrap_or(path) == FOLDER_FILE {
        bytes
    } else {
        split_frontmatter(bytes)?.0
    };
    let mut found = None;
    for line in yaml.split(|b| *b == b'\n') {
        let line = trim_newline(line);
        if id_key(line).is_none() {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(line);
    }
    read_lenient(id_key(found?)?)
}

#[cfg(feature = "sync")]
pub fn ident_of(path: &str, bytes: &[u8]) -> IdentOf {
    if !in_scope(path) {
        return IdentOf::Out;
    }
    let line = id_line(path, bytes);
    let folder = path.rsplit('/').next().unwrap_or(path) == FOLDER_FILE;
    let parsed = if folder {
        match super::reconcile::parse_folder_file(bytes) {
            Ok(file) => Some(file.front.id.filter(|id| super::ids::is_valid(id))),
            Err(_) => None,
        }
    } else {
        match super::reconcile::parse_doc(bytes) {
            Ok(front) => Some(front.id.filter(|id| super::ids::is_valid(id))),
            Err(_) => None,
        }
    };
    match (parsed, line) {
        (Some(Some(p)), Some(l)) if p == l => IdentOf::Id(to_ident(&p)),
        (Some(None), None) => IdentOf::NoId,
        (_, line) => IdentOf::Unparseable {
            ident: line.map(|l| to_ident(&l)),
        },
    }
}

#[cfg(feature = "sync")]
fn to_ident(id: &str) -> Ident {
    Ident::parse(id).unwrap_or_else(|| panic!("valid id {id:?} is not an ident"))
}

#[cfg(feature = "sync")]
pub(crate) fn held(opaque: &Opaque, path: &str, bytes: &[u8]) -> bool {
    if opaque.is_empty() {
        return false;
    }
    let hash = B3::of(bytes);
    if opaque.get(path).is_some_and(|set| set.contains(&hash)) {
        return true;
    }
    let (dirs, name) = split_dirs(path);
    let folded = fold_path(dirs);
    opaque.iter().any(|(key, set)| {
        set.contains(&hash) && {
            let (key_dirs, key_name) = split_dirs(key);
            key_name == name && fold_path(key_dirs) == folded
        }
    })
}

#[cfg(feature = "sync")]
fn split_dirs(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

#[cfg(feature = "sync")]
const FOLDER_FILE: &str = "_folder.yaml";

#[cfg(feature = "sync")]
const TMP_SUFFIX: &str = ".kalem-tmp";

#[cfg(feature = "sync")]
const BUILTIN_KINDS: [&str; 4] = ["characters", "places", "items", "lore"];

#[cfg(feature = "sync")]
const CUSTOM_RESERVED: [&str; 33] = [
    "character",
    "characters",
    "place",
    "places",
    "item",
    "items",
    "lore",
    "scene",
    "custom",
    "con",
    "prn",
    "aux",
    "nul",
    "com0",
    "com1",
    "com2",
    "com3",
    "com4",
    "com5",
    "com6",
    "com7",
    "com8",
    "com9",
    "lpt0",
    "lpt1",
    "lpt2",
    "lpt3",
    "lpt4",
    "lpt5",
    "lpt6",
    "lpt7",
    "lpt8",
    "lpt9",
];

#[cfg(feature = "sync")]
const CUSTOM_MAX_ID: usize = 40;

#[cfg(feature = "sync")]
const MAX_ID: usize = 64;

#[cfg(feature = "sync")]
fn is_custom_id(name: &str) -> bool {
    let bytes = name.as_bytes();
    !name.is_empty()
        && bytes.len() <= CUSTOM_MAX_ID
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && bytes[0] != b'-'
        && bytes[bytes.len() - 1] != b'-'
        && !CUSTOM_RESERVED.contains(&name)
}

#[cfg(feature = "sync")]
fn is_conflict_name(name: &str) -> bool {
    is_syncthing_name(name) || is_dropbox_name(name)
}

#[cfg(feature = "sync")]
fn is_syncthing_name(name: &str) -> bool {
    for (i, _) in name.match_indices(".sync-conflict-") {
        if i == 0 {
            continue;
        }
        let rest = &name.as_bytes()[i + ".sync-conflict-".len()..];
        if rest.len() < 15
            || !rest[..8].iter().all(|b| b.is_ascii_digit())
            || rest[8] != b'-'
            || !rest[9..15].iter().all(|b| b.is_ascii_digit())
        {
            continue;
        }
        let mut tail = &rest[15..];
        if tail.first() == Some(&b'-') {
            if tail.len() < 8
                || !tail[1..8]
                    .iter()
                    .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
            {
                continue;
            }
            tail = &tail[8..];
        }
        if tail.is_empty() || (tail[0] == b'.' && !tail[1..].contains(&b'.')) {
            return true;
        }
    }
    false
}

#[cfg(feature = "sync")]
fn is_dropbox_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    for i in 1..bytes.len() {
        if bytes[i] != b'(' || bytes[i - 1] != b' ' {
            continue;
        }
        let mut k = i + 1;
        while k < bytes.len() && bytes[k] != b')' && bytes[k] != b'(' {
            k += 1;
        }
        if k >= bytes.len() || bytes[k] != b')' {
            continue;
        }
        if !name[i + 1..k].contains("conflicted copy") {
            continue;
        }
        let mut tail = &bytes[k + 1..];
        if tail.starts_with(b" (") {
            let digits = tail[2..].iter().take_while(|b| b.is_ascii_digit()).count();
            if digits == 0 || tail.get(2 + digits) != Some(&b')') {
                continue;
            }
            tail = &tail[2 + digits + 1..];
        }
        if tail.is_empty() || (tail[0] == b'.' && !tail[1..].contains(&b'.')) {
            return true;
        }
    }
    false
}

#[cfg(feature = "sync")]
fn is_note_ext(ext: &str) -> bool {
    matches!(ext, "md" | "markdown")
}

#[cfg(feature = "sync")]
fn trim_newline(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

#[cfg(feature = "sync")]
fn split_frontmatter(bytes: &[u8]) -> Option<(&[u8], &'static str)> {
    let skip = if bytes.starts_with(b"\xEF\xBB\xBF") {
        3
    } else {
        0
    };
    let rest = &bytes[skip..];
    let (open_len, newline) = if rest.starts_with(b"---\n") {
        (4, "\n")
    } else if rest.starts_with(b"---\r\n") {
        (5, "\r\n")
    } else {
        return None;
    };
    let mut pos = open_len;
    while pos <= rest.len() {
        let end = rest[pos..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(rest.len(), |i| pos + i + 1);
        if end == pos {
            break;
        }
        let line = trim_newline(&rest[pos..end]);
        if line == b"---" || line == b"..." {
            return Some((&rest[open_len..pos], newline));
        }
        pos = end;
    }
    None
}

#[cfg(feature = "sync")]
fn id_key(line: &[u8]) -> Option<&[u8]> {
    for key in [
        b"id:".as_slice(),
        b"\"id\":".as_slice(),
        b"'id':".as_slice(),
    ] {
        if let Some(value) = line.strip_prefix(key) {
            return Some(value);
        }
    }
    None
}

#[cfg(feature = "sync")]
fn cut_comment(value: &[u8]) -> &[u8] {
    value
        .windows(2)
        .position(|pair| pair == b" #")
        .map_or(value, |i| &value[..i])
}

#[cfg(feature = "sync")]
fn trim_spaces(value: &[u8]) -> &[u8] {
    let mut value = value;
    while value.first().is_some_and(|b| *b == b' ' || *b == b'\t') {
        value = &value[1..];
    }
    while value.last().is_some_and(|b| *b == b' ' || *b == b'\t') {
        value = &value[..value.len() - 1];
    }
    value
}

#[cfg(feature = "sync")]
const REFUSED: [&[u8]; 4] = [b"null", b"Null", b"NULL", b"~"];

#[cfg(feature = "sync")]
fn is_quoted(value: &[u8]) -> bool {
    value.len() >= 2
        && ((value[0] == b'"' && value[value.len() - 1] == b'"')
            || (value[0] == b'\'' && value[value.len() - 1] == b'\''))
}

#[cfg(feature = "sync")]
fn strip_quotes(value: &[u8]) -> &[u8] {
    if is_quoted(value) {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

#[cfg(feature = "sync")]
fn is_valid_id(value: &[u8]) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ID
        && value
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
}

#[cfg(feature = "sync")]
fn read_lenient(value: &[u8]) -> Option<String> {
    let value = trim_spaces(cut_comment(trim_spaces(value)));
    let quoted = is_quoted(value);
    let value = strip_quotes(value);
    if !quoted && REFUSED.contains(&value) {
        return None;
    }
    is_valid_id(value).then(|| {
        std::str::from_utf8(value)
            .expect("a valid id is UTF-8")
            .to_owned()
    })
}

mod apply;
mod scan;
pub use scan::ScanCache;
pub(crate) use scan::{closed_view, withhold};

#[cfg(test)]
mod apply_tests;
#[cfg(test)]
mod corpus;
#[cfg(test)]
mod hold_tests;
#[cfg(test)]
mod ident_tests;
#[cfg(test)]
mod interleave_tests;
#[cfg(test)]
mod open_tests;
#[cfg(test)]
mod scan_tests;
#[cfg(test)]
mod test_helpers;
#[cfg(test)]
pub(crate) mod timing_tests;
#[cfg(test)]
mod titles_tests;
#[cfg(test)]
mod yaml_words;

#[cfg(all(test, feature = "sync"))]
mod title_scan_tests {
    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    use crate::core::model::NodeKind;
    use crate::core::project::Project;

    thread_local! {
        static AT_START: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    }

    pub(super) fn at_scan_start() {
        if let Some(hook) = AT_START.with_borrow_mut(Option::take) {
            hook();
        }
    }

    fn big_book() -> (tempfile::TempDir, Project, String) {
        let tmp = tempfile::tempdir().unwrap();
        let mut project = Project::create(&tmp.path().join("book"), "Lentera").unwrap();
        let parent = project.binder_tree().unwrap().manuscript.id.clone();
        let mut last = String::new();
        for n in 0..200 {
            last = project
                .node_create(&parent, NodeKind::Doc, &format!("Scene {n}"), None, None)
                .unwrap()
                .id;
        }
        (tmp, project, last)
    }

    #[test]
    fn a_held_or_wanted_project_is_never_waited_for() {
        let (_tmp, project, _) = big_book();
        let shared = project.shared();
        let held = shared.inner();
        let probe = Arc::clone(&shared);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let title = probe.try_sync_title();
            let titles = probe.try_sync_titles(&["manuscript/x.md".to_owned()]);
            tx.send((title, titles)).ok();
        });
        let answer = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the read never waits for a held project");
        assert_eq!(answer, (None, None));
        drop(held);
        shared.waiters.fetch_add(1, Ordering::SeqCst);
        assert_eq!(shared.try_sync_title(), None, "a waiting writer goes first");
        shared.waiters.fetch_sub(1, Ordering::SeqCst);
        assert_eq!(shared.try_sync_title().as_deref(), Some("Lentera"));
    }

    #[test]
    fn a_save_arriving_during_a_title_scan_does_not_wait_for_it() {
        let (_tmp, mut project, id) = big_book();
        let shared = project.shared();
        let read = project.doc_read(&id).unwrap();
        let (saved_tx, saved_rx) = std::sync::mpsc::channel();
        let waiters = Arc::clone(&shared);
        let mut save = Some(move || {
            project
                .doc_write(&id, "Saved mid-scan.\n", &read.hash)
                .unwrap();
            saved_tx.send(()).unwrap();
        });
        let saver: Box<dyn FnOnce()> = Box::new(move || {
            let save = save.take().unwrap();
            std::thread::spawn(save);
            let deadline = Instant::now() + Duration::from_secs(5);
            while waiters.waiters.load(Ordering::SeqCst) == 0 {
                assert!(Instant::now() < deadline, "the save never came to wait");
                std::thread::yield_now();
            }
        });
        AT_START.with_borrow_mut(|hook| *hook = Some(saver));
        let paths: Vec<String> = (0..6)
            .map(|n| format!("manuscript/missing-{n}.md"))
            .collect();
        assert_eq!(shared.try_sync_titles(&paths), None, "the scan gave way");
        saved_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the save went through");
    }
}
