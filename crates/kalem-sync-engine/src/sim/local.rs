mod adopt;
use adopt::{adopt_doc, adopt_yaml};

mod scan;

mod apply;

mod frontmatter;
use frontmatter::*;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::crypto::unicode::fold_path;
use crate::local::{
    AdoptedFile, ApplyBatch, ApplyOp, Expect, Local, LocalEntry, LocalError, LocalEvent, LocalFail,
    LocalOp, LocalReply, LocalView, Opaque, Outcome, ReadFile, Scope,
};
use crate::model::{B3, Ident, IdentOf, Key, Millis, Origin};
use crate::paths::never_sync;
use crate::remote::Body;
use crate::sim::SplitMix64;

pub struct MemLocalConfig {
    pub seed: u64,
    pub case_insensitive: bool,
    pub history: bool,
    pub project_id: Option<String>,
}

#[derive(Clone)]
struct MemFile {
    bytes: Vec<u8>,
    locked: bool,
}

#[derive(Clone)]
struct PrevNode {
    node: String,
    last_good: Option<String>,
}

struct PendingEvent {
    deliver_at: u64,
    event: LocalEvent,
}

const WATCHER_DELAY: u64 = 300;

const WATCHER_DROP_ONE_IN: u64 = 8;

const KEEP_MAX_DELETE: u64 = 20_000_000;

const CODEX_KINDS: [&str; 4] = ["characters", "places", "items", "lore"];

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

const CUSTOM_MAX_ID: usize = 40;

const ID_ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
const ID_LETTERS: &[u8] = b"abcdefghjkmnpqrstvwxyz";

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

fn is_conflict_name(name: &str) -> bool {
    is_syncthing_name(name) || is_dropbox_name(name)
}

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

fn in_scope(path: &str) -> bool {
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
    let root = segments[0];
    match root {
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
            if segments[1..segments.len() - 1].contains(&"_folder.yaml") {
                return false;
            }
            if segments.len() == 2 && root == "trash" && name == "_folder.yaml" {
                return false;
            }
            name.ends_with(".md") || name == "_folder.yaml"
        }
        "codex" => {
            if segments.len() < 3 {
                return false;
            }
            let kind_ok = CODEX_KINDS.contains(&segments[1])
                || (segments[1] == "custom" && segments.len() > 3 && is_custom_id(segments[2]));
            if !kind_ok || !name.ends_with(".md") {
                return false;
            }
            if segments[1..].iter().any(|segment| segment.starts_with('~')) {
                return false;
            }
            if segments[1..segments.len() - 1].contains(&"_folder.yaml") {
                return false;
            }
            !segments.iter().any(|segment| is_conflict_name(segment))
        }
        "research" => {
            if segments
                .iter()
                .any(|segment| segment.ends_with(".kalem-tmp"))
            {
                return false;
            }
            if is_conflict_name(name) {
                return false;
            }
            match name.rfind('.') {
                Some(i) if i > 0 => matches!(&name[i + 1..].to_lowercase()[..], "md" | "markdown"),
                _ => false,
            }
        }
        _ => false,
    }
}

#[must_use]
pub fn sim_scope(path: &str) -> bool {
    in_scope(path)
}

#[must_use]
pub fn sim_id_line(path: &str, bytes: &[u8]) -> Option<Ident> {
    id_line(path, bytes).and_then(|text| Ident::parse(&text))
}

fn held_opaque(opaque: &Opaque, path: &str, hash: &B3) -> bool {
    if opaque.is_empty() {
        return false;
    }
    if opaque.get(path).is_some_and(|set| set.contains(hash)) {
        return true;
    }
    let (dirs, name) = split_dirs(path);
    let folded = fold_path(dirs);
    opaque.iter().any(|(key, set)| {
        set.contains(hash) && {
            let (key_dirs, key_name) = split_dirs(key);
            key_name == name && fold_path(key_dirs) == folded
        }
    })
}

fn split_dirs(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

fn path_key(path: &str) -> Vec<&str> {
    path.strip_suffix(".md")
        .unwrap_or(path)
        .split('/')
        .collect()
}

fn ident(id: &str) -> Ident {
    Ident::parse(id).expect("a validated id")
}

struct Found {
    path: String,
    parsed: Option<String>,
    line: Option<String>,
    kept: bool,
}

pub struct MemLocal {
    files: BTreeMap<String, MemFile>,
    staged_first_sync: BTreeMap<String, Vec<u8>>,
    history_segments: BTreeMap<String, Vec<u8>>,
    prev: Option<BTreeMap<String, PrevNode>>,
    dirty: BTreeSet<String>,
    checkpoints: Vec<BTreeMap<String, Vec<u8>>>,
    copies: BTreeMap<(String, B3), String>,
    kept_seq: u64,
    torn: BTreeSet<String>,
    hook: VecDeque<PendingEvent>,
    hook_dead: bool,
    rng: SplitMix64,
    now: Millis,
    case_insensitive: bool,
    history: bool,
    fail_first_sync_protection: bool,
    project_id: Option<String>,
    batch_opaque: Opaque,
    stats_rows: u64,
    binder_touches: u64,
    adoptions: Vec<AdoptedFile>,
}

impl MemLocal {
    #[must_use]
    pub fn new(config: MemLocalConfig) -> Self {
        Self {
            files: BTreeMap::new(),
            staged_first_sync: BTreeMap::new(),
            history_segments: BTreeMap::new(),
            prev: None,
            dirty: BTreeSet::new(),
            checkpoints: Vec::new(),
            copies: BTreeMap::new(),
            kept_seq: 0,
            torn: BTreeSet::new(),
            hook: VecDeque::new(),
            hook_dead: false,
            rng: SplitMix64::new(config.seed),
            now: Millis::from_u64(0),
            case_insensitive: config.case_insensitive,
            history: config.history,
            fail_first_sync_protection: false,
            project_id: config.project_id,
            batch_opaque: Opaque::new(),
            stats_rows: 0,
            binder_touches: 0,
            adoptions: Vec::new(),
        }
    }

    pub fn fail_first_sync_protection(&mut self) {
        self.fail_first_sync_protection = true;
    }

    pub fn take_adoptions(&mut self) -> Vec<AdoptedFile> {
        std::mem::take(&mut self.adoptions)
    }

    #[must_use]
    pub fn reopen(mut self) -> Self {
        self.prev = None;
        self.dirty = self.files.keys().cloned().collect();
        self.torn.clear();
        self.hook.clear();
        self.hook_dead = false;
        self.batch_opaque.clear();
        self
    }

    #[must_use]
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(|file| file.bytes.as_slice())
    }

    #[must_use]
    pub fn is_case_insensitive(&self) -> bool {
        self.case_insensitive
    }

    #[must_use]
    pub fn locked_paths(&self) -> BTreeSet<String> {
        self.files
            .iter()
            .filter(|(_, file)| file.locked)
            .map(|(path, _)| path.clone())
            .collect()
    }

    #[must_use]
    pub fn list_prefix(&self, prefix: &str) -> Vec<String> {
        self.files
            .keys()
            .filter(|path| path.starts_with(prefix))
            .cloned()
            .collect()
    }

    #[must_use]
    pub fn checkpoint_count(&self) -> usize {
        self.checkpoints.len()
    }

    #[must_use]
    pub fn checkpoint(&self, n: usize) -> Option<&BTreeMap<String, Vec<u8>>> {
        self.checkpoints.get(n)
    }

    #[must_use]
    pub fn last_batch_opaque(&self) -> &Opaque {
        &self.batch_opaque
    }

    fn fresh_id(&mut self, taken: &BTreeSet<String>) -> String {
        loop {
            let mut id = String::with_capacity(8);
            id.push(ID_LETTERS[self.rng.below(ID_LETTERS.len() as u64) as usize] as char);
            for _ in 1..8 {
                id.push(ID_ALPHABET[self.rng.below(ID_ALPHABET.len() as u64) as usize] as char);
            }
            if !taken.contains(&id) {
                return id;
            }
        }
    }

    pub(crate) fn respell(&self, path: &str) -> String {
        if !self.case_insensitive {
            return path.to_owned();
        }
        let mut spellings: BTreeMap<(usize, String), &str> = BTreeMap::new();
        for existing in self.files.keys() {
            let segments: Vec<&str> = existing.split('/').collect();
            for (depth, segment) in segments[..segments.len() - 1].iter().enumerate() {
                spellings
                    .entry((depth, crate::crypto::unicode::fold_path(segment)))
                    .or_insert(segment);
            }
        }
        let segments: Vec<&str> = path.split('/').collect();
        let mut out: Vec<&str> = Vec::with_capacity(segments.len());
        for (depth, segment) in segments[..segments.len() - 1].iter().enumerate() {
            out.push(
                spellings
                    .get(&(depth, crate::crypto::unicode::fold_path(segment)))
                    .copied()
                    .unwrap_or(segment),
            );
        }
        out.push(segments[segments.len() - 1]);
        out.join("/")
    }

    pub(crate) fn live_dir_for_restore(&self, parent: &str) -> Option<String> {
        let folded = fold_path(parent);
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for path in self.files.keys() {
            if let Some((dir, _)) = path.rsplit_once('/')
                && fold_path(dir) == folded
            {
                *counts.entry(dir).or_insert(0) += 1;
            }
        }
        counts
            .into_iter()
            .min_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)))
            .map(|(dir, _)| dir.to_owned())
    }
}

fn copy_name(original: &str, secs: u64) -> (String, String) {
    let name = original.rsplit('/').next().unwrap_or(original);
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    (format!("{stem}.kalem-sync.{secs}.theirs"), ext.to_owned())
}

impl MemLocal {
    fn queue_changed(&mut self, now: Millis, path: String, origin: Origin) {
        self.now = Millis::from_u64(self.now.as_u64().max(now.as_u64()));
        if self.hook_dead {
            return;
        }
        match origin {
            Origin::Kalem => self.hook.push_back(PendingEvent {
                deliver_at: now.as_u64(),
                event: LocalEvent::Changed { path, by: origin },
            }),
            Origin::Other => {
                if path == ".kalem" || path.starts_with(".kalem/") {
                    return;
                }
                if self.rng.below(WATCHER_DROP_ONE_IN) == 0 {
                    return;
                }
                self.hook.push_back(PendingEvent {
                    deliver_at: now.as_u64().saturating_add(WATCHER_DELAY),
                    event: LocalEvent::Changed { path, by: origin },
                });
            }
        }
    }

    fn queue_reacting(&mut self, path: String) {
        if self.hook_dead {
            return;
        }
        self.hook.push_back(PendingEvent {
            deliver_at: self.now.as_u64(),
            event: LocalEvent::Changed {
                path,
                by: Origin::Other,
            },
        });
    }

    pub fn write(&mut self, now: Millis, path: &str, bytes: Vec<u8>, origin: Origin) {
        let path = self.respell(path);
        let locked = self.files.get(&path).is_some_and(|file| file.locked);
        self.files.insert(path.clone(), MemFile { bytes, locked });
        self.dirty.insert(path.clone());
        self.queue_changed(now, path, origin);
    }

    pub fn delete(&mut self, now: Millis, path: &str, origin: Origin) {
        if self.files.remove(path).is_none() {
            self.now = Millis::from_u64(self.now.as_u64().max(now.as_u64()));
            return;
        }
        self.dirty.insert(path.to_owned());
        self.queue_changed(now, path.to_owned(), origin);
    }

    pub fn rename(&mut self, now: Millis, from: &str, to: &str, origin: Origin) {
        let Some(file) = self.files.remove(from) else {
            self.now = Millis::from_u64(self.now.as_u64().max(now.as_u64()));
            return;
        };
        let to = self.respell(to);
        self.files.insert(to.clone(), file);
        self.dirty.insert(from.to_owned());
        self.dirty.insert(to.clone());
        if origin == Origin::Kalem
            && let Some(prev) = self.prev.as_mut()
            && let Some(node) = prev.remove(from)
        {
            prev.insert(to.clone(), node);
        }
        self.queue_changed(now, from.to_owned(), origin);
        self.queue_changed(now, to, origin);
    }

    fn free_sibling(&self, to: &str, taken: &BTreeSet<String>) -> String {
        let (dir, name) = to
            .rsplit_once('/')
            .map_or(("", to), |(dir, name)| (dir, name));
        let (stem, ext) = name
            .rsplit_once('.')
            .map_or((name, ""), |(stem, ext)| (stem, ext));
        for n in 2..1000 {
            let cand = if ext.is_empty() {
                format!("{dir}/{stem}-{n}")
            } else {
                format!("{dir}/{stem}-{n}.{ext}")
            };
            if !taken.contains(&cand) {
                return cand;
            }
        }
        to.to_owned()
    }

    pub fn rename_folder(&mut self, now: Millis, from: &str, to: &str, origin: Origin) {
        let prefix = format!("{from}/");
        let moved: Vec<(String, String, MemFile)> = self
            .files
            .keys()
            .filter(|path| path.starts_with(&prefix))
            .map(|path| {
                (
                    path.clone(),
                    format!("{to}/{}", &path[prefix.len()..]),
                    self.files[path].clone(),
                )
            })
            .collect();
        if moved.is_empty() {
            self.now = Millis::from_u64(self.now.as_u64().max(now.as_u64()));
            return;
        }
        self.files.retain(|path, _| !path.starts_with(&prefix));
        let mut taken: BTreeSet<String> = self.files.keys().cloned().collect();
        let mut finals: Vec<(String, String)> = Vec::with_capacity(moved.len());
        for (old, path, file) in &moved {
            let mut landed = path.clone();
            if origin == Origin::Kalem && taken.contains(&landed) {
                landed = self.free_sibling(path, &taken);
            }
            taken.insert(landed.clone());
            self.files.insert(landed.clone(), file.clone());
            self.dirty.insert(landed.clone());
            finals.push((old.clone(), landed));
        }
        if origin == Origin::Kalem
            && let Some(prev) = self.prev.as_mut()
        {
            let mut nodes: Vec<(String, PrevNode)> = prev
                .keys()
                .filter(|path| path.starts_with(&prefix))
                .filter(|path| !finals.iter().any(|(old, _)| old == *path))
                .map(|path| {
                    (
                        format!("{to}/{}", &path[prefix.len()..]),
                        prev[path].clone(),
                    )
                })
                .collect();
            for (old, landed) in &finals {
                if let Some(node) = prev.remove(old) {
                    nodes.push((landed.clone(), node));
                }
            }
            prev.retain(|path, _| !path.starts_with(&prefix));
            prev.extend(nodes);
        }
        for (old, landed) in &finals {
            self.queue_changed(now, old.clone(), origin);
            self.queue_changed(now, landed.clone(), origin);
        }
    }

    pub fn binder_touch(&mut self, now: Millis, dir: &str) {
        let path = self.respell(&format!("{dir}/_folder.yaml"));
        self.binder_touches += 1;
        let n = self.binder_touches;
        match self.files.get(&path) {
            Some(file) => {
                let mut bytes = file.bytes.clone();
                bytes.extend_from_slice(format!("# touched {n}\n").as_bytes());
                let locked = file.locked;
                self.files.insert(path.clone(), MemFile { bytes, locked });
            }
            None => {
                let bytes = format!("order: []\n# touched {n}\n").into_bytes();
                self.files.insert(
                    path.clone(),
                    MemFile {
                        bytes,
                        locked: false,
                    },
                );
            }
        }
        self.dirty.insert(path.clone());
        self.queue_changed(now, path, Origin::Kalem);
    }

    pub fn stats_tick(&mut self, now: Millis) {
        let path = ".kalem/stats/sim.csv".to_owned();
        self.stats_rows += 1;
        let n = self.stats_rows;
        match self.files.get(&path) {
            Some(file) => {
                let mut bytes = file.bytes.clone();
                bytes.extend_from_slice(format!("edit,{n}\n").as_bytes());
                self.files.insert(
                    path.clone(),
                    MemFile {
                        bytes,
                        locked: file.locked,
                    },
                );
            }
            None => {
                let bytes = format!("n,kind\nedit,{n}\n").into_bytes();
                self.files.insert(
                    path.clone(),
                    MemFile {
                        bytes,
                        locked: false,
                    },
                );
            }
        }
        self.dirty.insert(path.clone());
        self.queue_changed(now, path, Origin::Kalem);
    }

    pub fn set_locked(&mut self, path: &str, locked: bool) {
        if let Some(file) = self.files.get_mut(path) {
            file.locked = locked;
        }
    }

    pub fn arm_torn(&mut self, paths: &[String]) {
        for path in paths {
            self.torn.insert(path.clone());
            self.dirty.insert(path.clone());
        }
    }

    pub fn kill_hook(&mut self) {
        self.hook_dead = true;
        self.hook.clear();
    }

    pub fn poll(&mut self, now: Millis) -> Vec<LocalEvent> {
        self.now = Millis::from_u64(self.now.as_u64().max(now.as_u64()));
        if self.hook_dead {
            self.hook_dead = false;
            self.hook.clear();
            return vec![LocalEvent::HookDead];
        }
        let now = now.as_u64();
        let mut out = Vec::new();
        self.hook.retain(|pending| {
            if pending.deliver_at <= now {
                out.push(pending.event.clone());
                false
            } else {
                true
            }
        });
        out
    }
}

impl Local for MemLocal {
    fn exec(&mut self, op: &LocalOp) -> Result<LocalReply, LocalError> {
        match op {
            LocalOp::Scan { scope, opaque } => Ok(LocalReply::Scanned(self.scan(scope, opaque))),
            LocalOp::Read(paths) => Ok(LocalReply::Read(
                paths
                    .iter()
                    .map(|path| ReadFile {
                        path: path.clone(),
                        bytes: self
                            .files
                            .get(path)
                            .map(|file| &file.bytes)
                            .or_else(|| self.staged_first_sync.get(path))
                            .map(|bytes| Body::inline(bytes.clone())),
                    })
                    .collect(),
            )),
            LocalOp::StageFirstSync {
                source,
                target,
                expect,
            } => {
                let file = self
                    .files
                    .get(source)
                    .filter(|file| !self.torn.contains(source) && B3::of(&file.bytes) == *expect)
                    .cloned();
                let staged = file.is_some();
                if let Some(file) = file {
                    self.staged_first_sync.insert(target.clone(), file.bytes);
                }
                Ok(LocalReply::FirstSyncStaged(staged))
            }
            LocalOp::CleanFirstSync(files) => Ok(LocalReply::FirstSyncCleaned(
                files
                    .iter()
                    .map(|(path, hash)| {
                        if self
                            .staged_first_sync
                            .get(path)
                            .is_some_and(|bytes| B3::of(bytes) != *hash)
                        {
                            return false;
                        }
                        self.staged_first_sync.remove(path);
                        true
                    })
                    .collect(),
            )),
            LocalOp::History(op) => {
                use crate::local::HistoryIo;
                Ok(match op {
                    HistoryIo::Read { name, .. } => {
                        LocalReply::HistoryRead(self.history_segments.get(name).cloned())
                    }
                    HistoryIo::Save { name, bytes } => {
                        self.history_segments.insert(name.clone(), bytes.to_vec());
                        LocalReply::HistorySaved(true)
                    }
                    HistoryIo::Sweep(names) => {
                        self.history_segments.retain(|name, _| names.contains(name));
                        LocalReply::HistorySwept(true)
                    }
                })
            }
            LocalOp::Apply(batch) => Ok(LocalReply::Applied(self.apply(batch))),
        }
    }
}

#[cfg(test)]
mod tests;
