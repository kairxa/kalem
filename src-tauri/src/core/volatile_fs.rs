#![cfg_attr(
    any(not(feature = "sync"), not(unix)),
    allow(
        dead_code,
        reason = "the second handle, the hook and the path list serve the Sync doors' pins, which run on Unix only"
    )
)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use super::fs::{Entry, ProjectFs, StdFs, WatchFn, WatchGuard};

pub(crate) type Hash = [u8; 32];

pub(crate) fn hash_of(bytes: &[u8]) -> Hash {
    *blake3::hash(bytes).as_bytes()
}

type Ino = u64;
const ROOT: Ino = 0;
const ALL_SUBSETS_MAX: usize = 12;
const SAMPLED: usize = 200;
const VIOLATIONS_KEPT: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pin {
    BothDirs,
    EitherDir,
}

const MODES: [Pin; 2] = [Pin::BothDirs, Pin::EitherDir];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Value {
    Absent,
    File(Hash),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Seen {
    Absent,
    File(Hash),
    Blank,
    Dir,
}

struct Content {
    cache: Vec<u8>,
    durable: Option<Vec<u8>>,
}

#[derive(Clone)]
struct Op {
    seq: u64,
    what: &'static str,
    slots: Vec<(Ino, String, Option<Ino>)>,
    touched: Vec<Ino>,
    flushed: BTreeSet<Ino>,
    deps: Vec<u64>,
    inos: Vec<Ino>,
}

#[derive(Default)]
struct Entries {
    disk: HashMap<Ino, BTreeMap<String, Ino>>,
    pending: Vec<Op>,
}

struct Fact {
    path: String,
    from: u64,
    label: String,
    ino: Option<Ino>,
}

struct World {
    base: PathBuf,
    seq: u64,
    next_ino: Ino,
    content: HashMap<Ino, Content>,
    live: HashMap<Ino, BTreeMap<String, Ino>>,
    modes: [Entries; 2],
    timeline: BTreeMap<String, Vec<(u64, Value)>>,
    shown: BTreeMap<String, Hash>,
    placed: HashMap<Ino, Vec<(u64, BTreeSet<String>)>>,
    facts: Vec<Fact>,
    fact_keys: HashSet<(String, u64)>,
    violations: Vec<String>,
    violation_count: usize,
    named: HashMap<u64, HashSet<Ino>>,
    next_session: u64,
}

#[derive(Default)]
pub(crate) struct Plants {
    pub(crate) skip_file_flush: AtomicBool,
    pub(crate) ledger_only: AtomicBool,
    pub(crate) no_folder_flush: AtomicBool,
    pub(crate) fail_sync_dirs: AtomicUsize,
    pub(crate) unlistable: Mutex<Option<PathBuf>>,
    pub(crate) fail_sync_dir_at: Mutex<Option<PathBuf>>,
    pub(crate) fail_dir_open_at: Mutex<Option<(PathBuf, io::ErrorKind)>>,
    pub(crate) fail_flush_as: Mutex<Option<(PathBuf, io::ErrorKind)>>,
    pub(crate) fail_file_flush_at: Mutex<Option<String>>,
    pub(crate) no_rename_new: AtomicBool,
}

impl Plants {
    fn file_flush_fails(&self, path: &Path) -> bool {
        let mut at = self.fail_file_flush_at.lock().unwrap();
        let hit = at.as_deref().is_some_and(|part| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().contains(part))
        });
        if hit {
            *at = None;
        }
        hit
    }
}

pub(crate) type Hook = Arc<dyn Fn(&'static str, &Path) + Send + Sync>;

pub(crate) struct VolatileFs {
    world: Arc<Mutex<World>>,
    session: u64,
    pub(crate) plants: Plants,
    hook: Arc<Mutex<Option<Hook>>>,
}

fn lock(world: &Mutex<World>) -> MutexGuard<'_, World> {
    world
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl VolatileFs {
    pub(crate) fn new(base: &Path) -> Self {
        let mut world = World {
            base: base.to_path_buf(),
            seq: 0,
            next_ino: 1,
            content: HashMap::new(),
            live: HashMap::from([(ROOT, BTreeMap::new())]),
            modes: [Entries::default(), Entries::default()],
            timeline: BTreeMap::new(),
            shown: BTreeMap::new(),
            placed: HashMap::new(),
            facts: Vec::new(),
            fact_keys: HashSet::new(),
            violations: Vec::new(),
            violation_count: 0,
            named: HashMap::new(),
            next_session: 1,
        };
        world.adopt(ROOT, base);
        for mode in &mut world.modes {
            mode.disk = world.live.clone();
        }
        world.refresh_timeline();
        Self {
            world: Arc::new(Mutex::new(world)),
            session: 0,
            plants: Plants::default(),
            hook: Arc::new(Mutex::new(None)),
        }
    }

    pub(crate) fn handle(&self) -> Self {
        let session = {
            let mut world = lock(&self.world);
            world.next_session += 1;
            world.next_session
        };
        Self {
            world: self.world.clone(),
            session,
            plants: Plants::default(),
            hook: self.hook.clone(),
        }
    }

    pub(crate) fn set_hook(&self, hook: Option<Hook>) {
        *self.hook.lock().unwrap() = hook;
    }

    fn before(&self, call: &'static str, path: &Path) {
        let hook = self.hook.lock().unwrap().clone();
        if let Some(hook) = hook {
            hook(call, path);
        }
    }

    pub(crate) fn tick(&self) -> u64 {
        let mut world = lock(&self.world);
        world.seq += 1;
        world.seq
    }

    pub(crate) fn fact(&self, path: &str, value: Value, from: u64, to: u64, label: &str) {
        let mut world = lock(&self.world);
        world.add_fact(path, value, from, to, label);
        world.check();
    }

    pub(crate) fn known_paths(&self) -> Vec<String> {
        lock(&self.world).timeline.keys().cloned().collect()
    }

    pub(crate) fn violations(&self) -> Vec<String> {
        let world = lock(&self.world);
        let mut out = world.violations.clone();
        if world.violation_count > out.len() {
            out.push(format!(
                "... and {} more",
                world.violation_count - out.len()
            ));
        }
        out
    }

    pub(crate) fn materialise_lost(&self, dest: &Path) {
        let world = lock(&self.world);
        let disk = &world.modes[0].disk;
        fn write(world: &World, disk: &HashMap<Ino, BTreeMap<String, Ino>>, dir: Ino, at: &Path) {
            std::fs::create_dir_all(at).unwrap();
            let Some(entries) = disk.get(&dir) else {
                return;
            };
            for (name, ino) in entries {
                let path = at.join(name);
                if disk.contains_key(ino) || world.live.contains_key(ino) {
                    write(world, disk, *ino, &path);
                } else {
                    let bytes = world
                        .content
                        .get(ino)
                        .and_then(|content| content.durable.clone())
                        .unwrap_or_default();
                    std::fs::write(&path, bytes).unwrap();
                }
            }
        }
        write(&world, disk, ROOT, dest);
        let git = world.base.join(".git");
        if git.is_dir() {
            copy_real(&git, &dest.join(".git"));
        }
    }

    pub(crate) fn mirror_ok(&self) -> Result<(), String> {
        let world = lock(&self.world);
        let mut real = BTreeMap::new();
        walk_real(&world.base, "", &mut real);
        let mut model = BTreeMap::new();
        world.walk_live(ROOT, "", &mut model);
        if real == model {
            Ok(())
        } else {
            let differ: Vec<_> = real
                .keys()
                .chain(model.keys())
                .filter(|path| real.get(*path) != model.get(*path))
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            Err(format!("the page cache model differs at {differ:?}"))
        }
    }

    fn mutate<T>(
        &self,
        call: &'static str,
        path: &Path,
        real: impl FnOnce() -> io::Result<T>,
        model: impl FnOnce(&mut World, u64),
    ) -> io::Result<T> {
        self.before(call, path);
        let mut world = lock(&self.world);
        world.seq += 1;
        let out = real()?;
        model(&mut world, self.session);
        world.refresh_timeline();
        world.check();
        Ok(out)
    }

    fn read_call<T>(
        &self,
        call: &'static str,
        path: &Path,
        real: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        self.before(call, path);
        let mut world = lock(&self.world);
        world.seq += 1;
        real()
    }
}

fn walk_real(dir: &Path, rel: &str, out: &mut BTreeMap<String, Option<Hash>>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }
        let path = join(rel, &name);
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            out.insert(path.clone(), None);
            walk_real(&entry.path(), &path, out);
        } else {
            let bytes = std::fs::read(entry.path()).unwrap_or_default();
            out.insert(path, Some(hash_of(&bytes)));
        }
    }
}

fn copy_real(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let path = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_real(&entry.path(), &path);
        } else {
            std::fs::copy(entry.path(), path).unwrap();
        }
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

impl World {
    fn adopt(&mut self, dir: Ino, path: &Path) {
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let ino = self.next_ino;
            self.next_ino += 1;
            self.live.get_mut(&dir).unwrap().insert(name, ino);
            if kind.is_dir() {
                self.live.insert(ino, BTreeMap::new());
                self.adopt(ino, &entry.path());
            } else {
                let bytes = std::fs::read(entry.path()).unwrap_or_default();
                self.content.insert(
                    ino,
                    Content {
                        durable: Some(bytes.clone()),
                        cache: bytes,
                    },
                );
            }
        }
    }

    fn rel(&self, path: &Path) -> Option<Vec<String>> {
        let rel = path.strip_prefix(&self.base).ok()?;
        let parts: Vec<String> = rel
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        if parts.iter().any(|part| part == ".git") {
            return None;
        }
        Some(parts)
    }

    fn lookup(&self, parts: &[String]) -> Option<Ino> {
        let mut at = ROOT;
        for part in parts {
            at = *self.live.get(&at)?.get(part)?;
        }
        Some(at)
    }

    fn slot(&self, path: &Path) -> Option<(Ino, String)> {
        let parts = self.rel(path)?;
        let (name, parent) = parts.split_last()?;
        Some((self.lookup(parent)?, name.clone()))
    }

    fn new_ino(&mut self) -> Ino {
        let ino = self.next_ino;
        self.next_ino += 1;
        ino
    }

    fn push_op(
        &mut self,
        session: u64,
        what: &'static str,
        slots: Vec<(Ino, String, Option<Ino>)>,
    ) {
        let seq = self.seq;
        let mut touched: Vec<Ino> = Vec::new();
        let mut inos: Vec<Ino> = Vec::new();
        for (dir, name, value) in &slots {
            if !touched.contains(dir) {
                touched.push(*dir);
            }
            if let Some(old) = self.live.get(dir).and_then(|entries| entries.get(name)) {
                inos.push(*old);
            }
            if let Some(new) = value {
                inos.push(*new);
            }
            let entries = self.live.entry(*dir).or_default();
            match value {
                Some(ino) => {
                    entries.insert(name.clone(), *ino);
                }
                None => {
                    entries.remove(name);
                }
            }
        }
        self.named.entry(session).or_default().extend(&touched);
        for mode in &mut self.modes {
            let deps =
                mode.pending
                    .iter()
                    .filter(|op| {
                        op.slots.iter().any(|(dir, name, _)| {
                            slots.iter().any(|(d, n, _)| d == dir && n == name)
                        }) || op.inos.iter().any(|ino| inos.contains(ino))
                    })
                    .map(|op| op.seq)
                    .collect();
            mode.pending.push(Op {
                seq,
                what,
                slots: slots.clone(),
                touched: touched.clone(),
                flushed: BTreeSet::new(),
                deps,
                inos: inos.clone(),
            });
        }
    }

    fn flush_folder(&mut self, dir: Ino) {
        let live = &self.live;
        for (index, mode) in self.modes.iter_mut().enumerate() {
            match MODES[index] {
                Pin::BothDirs => {
                    for op in &mut mode.pending {
                        if op.touched.contains(&dir) {
                            op.flushed.insert(dir);
                        }
                    }
                    loop {
                        let referenced = referenced(live, &mode.disk);
                        let ready = mode.pending.iter().find(|op| {
                            op.touched.iter().all(|d| {
                                op.flushed.contains(d) || (*d != ROOT && !referenced.contains(d))
                            })
                        });
                        let Some(seq) = ready.map(|op| op.seq) else {
                            break;
                        };
                        pin(mode, seq);
                    }
                }
                Pin::EitherDir => {
                    if let Some(last) = mode
                        .pending
                        .iter()
                        .filter(|op| op.touched.contains(&dir))
                        .map(|op| op.seq)
                        .max()
                    {
                        pin(mode, last);
                        let earlier: Vec<u64> = mode
                            .pending
                            .iter()
                            .filter(|op| op.seq < last)
                            .map(|op| op.seq)
                            .collect();
                        for seq in earlier {
                            pin(mode, seq);
                        }
                    }
                }
            }
        }
    }

    fn walk_live(&self, dir: Ino, rel: &str, out: &mut BTreeMap<String, Option<Hash>>) {
        let Some(entries) = self.live.get(&dir) else {
            return;
        };
        for (name, ino) in entries {
            let path = join(rel, name);
            if self.live.contains_key(ino) {
                out.insert(path.clone(), None);
                self.walk_live(*ino, &path, out);
            } else if let Some(content) = self.content.get(ino) {
                out.insert(path, Some(hash_of(&content.cache)));
            }
        }
    }

    fn refresh_timeline(&mut self) {
        let mut all = BTreeMap::new();
        self.walk_live(ROOT, "", &mut all);
        let now: BTreeMap<String, Hash> = all
            .into_iter()
            .filter_map(|(path, hash)| hash.map(|hash| (path, hash)))
            .collect();
        let seq = self.seq;
        for (path, hash) in &now {
            if self.shown.get(path) != Some(hash) {
                self.timeline
                    .entry(path.clone())
                    .or_default()
                    .push((seq, Value::File(*hash)));
            }
        }
        for path in self.shown.keys() {
            if !now.contains_key(path) {
                self.timeline
                    .entry(path.clone())
                    .or_default()
                    .push((seq, Value::Absent));
            }
        }
        self.shown = now;
        let mut linked: HashMap<Ino, BTreeSet<String>> = HashMap::new();
        self.walk_inos(ROOT, "", &mut linked);
        let known: Vec<Ino> = self.placed.keys().copied().collect();
        for ino in known {
            if !linked.contains_key(&ino) {
                let history = self.placed.get_mut(&ino).unwrap();
                if history.last().is_some_and(|(_, paths)| !paths.is_empty()) {
                    history.push((seq, BTreeSet::new()));
                }
            }
        }
        for (ino, paths) in linked {
            let history = self.placed.entry(ino).or_default();
            if history.last().is_none_or(|(_, last)| *last != paths) {
                history.push((seq, paths));
            }
        }
    }

    fn walk_inos(&self, dir: Ino, rel: &str, out: &mut HashMap<Ino, BTreeSet<String>>) {
        let Some(entries) = self.live.get(&dir) else {
            return;
        };
        for (name, ino) in entries {
            let path = join(rel, name);
            if self.live.contains_key(ino) {
                self.walk_inos(*ino, &path, out);
            } else if self.content.contains_key(ino) {
                out.entry(*ino).or_default().insert(path);
            }
        }
    }

    fn placements_since(&self, ino: Ino, from: u64) -> (BTreeSet<String>, bool) {
        let history = self.placed.get(&ino).map(Vec::as_slice).unwrap_or(&[]);
        let mut paths = BTreeSet::new();
        let mut unlinked = false;
        for (i, (start, held)) in history.iter().enumerate() {
            let end = history.get(i + 1).map_or(u64::MAX, |(next, _)| *next);
            if end > from || *start >= from {
                paths.extend(held.iter().cloned());
                unlinked |= held.is_empty();
            }
        }
        (paths, unlinked)
    }

    fn ino_at(&self, path: &str, from: u64, to: u64) -> Option<Ino> {
        self.placed
            .iter()
            .filter_map(|(ino, history)| {
                history
                    .iter()
                    .enumerate()
                    .filter(|(i, (start, held))| {
                        let end = history.get(i + 1).map_or(u64::MAX, |(next, _)| *next);
                        held.contains(path) && *start <= to && end > from
                    })
                    .map(|(_, (start, _))| *start)
                    .max()
                    .map(|start| (start, *ino))
            })
            .max()
            .map(|(_, ino)| ino)
    }

    fn stretches(&self, path: &str) -> Vec<(u64, Value)> {
        let mut out = Vec::new();
        let recorded = self.timeline.get(path).map(Vec::as_slice).unwrap_or(&[]);
        if recorded.first().is_none_or(|(start, _)| *start > 0) {
            out.push((0, Value::Absent));
        }
        out.extend_from_slice(recorded);
        out
    }

    fn add_fact(&mut self, path: &str, value: Value, from: u64, to: u64, label: &str) {
        let stretches = self.stretches(path);
        let held = (0..stretches.len()).rev().find(|&i| {
            let (start, held) = stretches[i];
            let end = stretches.get(i + 1).map_or(u64::MAX, |(next, _)| *next);
            held == value && start <= to && end > from
        });
        let Some(i) = held else {
            self.violation(format!(
                "{label}: the door handed on {} for {path}, which the folder never held in ticks {from}..={to}",
                show_value(value)
            ));
            return;
        };
        let start = stretches[i].0;
        let end = stretches.get(i + 1).map_or(u64::MAX, |(next, _)| *next);
        let ino = match value {
            Value::File(_) => self.ino_at(path, from.max(start), to.min(end - 1)),
            Value::Absent => None,
        };
        if self.fact_keys.insert((path.to_owned(), start)) {
            self.facts.push(Fact {
                path: path.to_owned(),
                from: start,
                label: label.to_owned(),
                ino,
            });
        }
    }

    fn violation(&mut self, message: String) {
        self.violation_count += 1;
        if self.violations.len() < VIOLATIONS_KEPT && !self.violations.contains(&message) {
            self.violations.push(message);
        }
    }

    fn check(&mut self) {
        let mut found = Vec::new();
        for (index, mode) in self.modes.iter().enumerate() {
            let pin = MODES[index];
            let images = images(mode, pin, self.seq);
            for subset in &images {
                let overlay = overlay(mode, subset);
                let mut blanks = Vec::new();
                self.blank_files(mode, &overlay, ROOT, "", &mut blanks);
                for path in blanks {
                    found.push(format!(
                        "a {pin:?} cut leaves {path} blank: its name is on the disk, its content is not"
                    ));
                }
                let mut placed: Option<HashMap<Ino, BTreeSet<String>>> = None;
                for fact in &self.facts {
                    if let Some(ino) = fact.ino {
                        let at = placed.get_or_insert_with(|| {
                            let mut out = HashMap::new();
                            self.image_inos(mode, &overlay, ROOT, "", &mut out);
                            out
                        });
                        let (since, unlinked) = self.placements_since(ino, fact.from);
                        let lost = match at.get(&ino) {
                            None => !unlinked,
                            Some(paths) => !paths.iter().all(|path| since.contains(path)),
                        };
                        if lost {
                            found.push(format!(
                                "{}: a {pin:?} cut leaves the file the door handed on at {} {}, where it never was since (placement)",
                                fact.label,
                                fact.path,
                                at.get(&ino).map_or("nowhere".to_owned(), |paths| format!("at {paths:?}"))
                            ));
                        }
                    }
                    let seen = self.resolve(mode, &overlay, &fact.path);
                    if !self.allowed(fact, seen) {
                        let applied: Vec<&str> = mode
                            .pending
                            .iter()
                            .filter(|op| subset.contains(&op.seq))
                            .map(|op| op.what)
                            .collect();
                        let missing: Vec<&str> = mode
                            .pending
                            .iter()
                            .filter(|op| !subset.contains(&op.seq))
                            .map(|op| op.what)
                            .collect();
                        found.push(format!(
                            "{}: a {pin:?} cut leaves {} at {}, older than what the door handed on (pending ops lost: {missing:?}; kept: {applied:?})",
                            fact.label,
                            show_seen(seen),
                            fact.path
                        ));
                    }
                }
            }
        }
        for message in found {
            self.violation(message);
        }
    }

    fn allowed(&self, fact: &Fact, seen: Seen) -> bool {
        let value = match seen {
            Seen::Absent | Seen::Dir => Value::Absent,
            Seen::File(hash) => Value::File(hash),
            Seen::Blank => return false,
        };
        self.stretches(&fact.path)
            .iter()
            .any(|(start, held)| *start >= fact.from && *held == value)
    }

    fn entry_in(
        mode: &Entries,
        overlay: &HashMap<(Ino, String), Option<Ino>>,
        dir: Ino,
        name: &str,
    ) -> Option<Ino> {
        match overlay.get(&(dir, name.to_owned())) {
            Some(value) => *value,
            None => mode
                .disk
                .get(&dir)
                .and_then(|entries| entries.get(name))
                .copied(),
        }
    }

    fn resolve(
        &self,
        mode: &Entries,
        overlay: &HashMap<(Ino, String), Option<Ino>>,
        path: &str,
    ) -> Seen {
        let mut at = ROOT;
        for part in path.split('/') {
            match Self::entry_in(mode, overlay, at, part) {
                Some(ino) => at = ino,
                None => return Seen::Absent,
            }
        }
        if self.live.contains_key(&at) || mode.disk.contains_key(&at) {
            return Seen::Dir;
        }
        match self
            .content
            .get(&at)
            .and_then(|content| content.durable.as_ref())
        {
            Some(bytes) => Seen::File(hash_of(bytes)),
            None => Seen::Blank,
        }
    }

    fn image_inos(
        &self,
        mode: &Entries,
        overlay: &HashMap<(Ino, String), Option<Ino>>,
        dir: Ino,
        rel: &str,
        out: &mut HashMap<Ino, BTreeSet<String>>,
    ) {
        let mut names: BTreeSet<String> = mode
            .disk
            .get(&dir)
            .map(|entries| entries.keys().cloned().collect())
            .unwrap_or_default();
        names.extend(
            overlay
                .keys()
                .filter(|(d, _)| *d == dir)
                .map(|(_, name)| name.clone()),
        );
        for name in names {
            let Some(ino) = Self::entry_in(mode, overlay, dir, &name) else {
                continue;
            };
            let path = join(rel, &name);
            if self.live.contains_key(&ino) || mode.disk.contains_key(&ino) {
                self.image_inos(mode, overlay, ino, &path, out);
            } else {
                out.entry(ino).or_default().insert(path);
            }
        }
    }

    fn blank_files(
        &self,
        mode: &Entries,
        overlay: &HashMap<(Ino, String), Option<Ino>>,
        dir: Ino,
        rel: &str,
        out: &mut Vec<String>,
    ) {
        let mut names: BTreeSet<String> = mode
            .disk
            .get(&dir)
            .map(|entries| entries.keys().cloned().collect())
            .unwrap_or_default();
        names.extend(
            overlay
                .keys()
                .filter(|(d, _)| *d == dir)
                .map(|(_, name)| name.clone()),
        );
        for name in names {
            let Some(ino) = Self::entry_in(mode, overlay, dir, &name) else {
                continue;
            };
            let path = join(rel, &name);
            if self.live.contains_key(&ino) || mode.disk.contains_key(&ino) {
                self.blank_files(mode, overlay, ino, &path, out);
            } else if name.ends_with(".kalem-tmp") {
                continue;
            } else if self
                .content
                .get(&ino)
                .is_some_and(|content| content.durable.is_none() && !content.cache.is_empty())
            {
                out.push(path);
            }
        }
    }
}

fn referenced(
    live: &HashMap<Ino, BTreeMap<String, Ino>>,
    disk: &HashMap<Ino, BTreeMap<String, Ino>>,
) -> HashSet<Ino> {
    live.values()
        .chain(disk.values())
        .flat_map(|entries| entries.values().copied())
        .collect()
}

fn pin(mode: &mut Entries, seq: u64) {
    let mut wanted = BTreeSet::new();
    let mut stack = vec![seq];
    while let Some(at) = stack.pop() {
        if !wanted.insert(at) {
            continue;
        }
        if let Some(op) = mode.pending.iter().find(|op| op.seq == at) {
            stack.extend(op.deps.iter().copied());
        }
    }
    for at in wanted {
        let Some(index) = mode.pending.iter().position(|op| op.seq == at) else {
            continue;
        };
        let op = mode.pending.remove(index);
        for (dir, name, value) in op.slots {
            let entries = mode.disk.entry(dir).or_default();
            match value {
                Some(ino) => {
                    entries.insert(name, ino);
                }
                None => {
                    entries.remove(&name);
                }
            }
        }
    }
}

fn images(mode: &Entries, pin: Pin, seed: u64) -> Vec<BTreeSet<u64>> {
    let seqs: Vec<u64> = mode.pending.iter().map(|op| op.seq).collect();
    let mut out: Vec<BTreeSet<u64>> = (0..=seqs.len())
        .map(|k| seqs[..k].iter().copied().collect())
        .collect();
    if pin == Pin::EitherDir {
        return out;
    }
    let closed = |subset: &BTreeSet<u64>| {
        mode.pending
            .iter()
            .filter(|op| subset.contains(&op.seq))
            .all(|op| op.deps.iter().all(|dep| subset.contains(dep)))
    };
    if seqs.len() <= ALL_SUBSETS_MAX {
        for mask in 0u32..(1 << seqs.len()) {
            let subset: BTreeSet<u64> = seqs
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, seq)| *seq)
                .collect();
            if closed(&subset) && !out.contains(&subset) {
                out.push(subset);
            }
        }
    } else {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        for _ in 0..SAMPLED {
            let mut subset = BTreeSet::new();
            for seq in &seqs {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                if state & 1 == 1 {
                    subset.insert(*seq);
                }
            }
            loop {
                let more: Vec<u64> = mode
                    .pending
                    .iter()
                    .filter(|op| subset.contains(&op.seq))
                    .flat_map(|op| op.deps.iter().copied())
                    .filter(|dep| !subset.contains(dep))
                    .collect();
                if more.is_empty() {
                    break;
                }
                subset.extend(more);
            }
            out.push(subset);
        }
    }
    out
}

fn overlay(mode: &Entries, subset: &BTreeSet<u64>) -> HashMap<(Ino, String), Option<Ino>> {
    let mut out = HashMap::new();
    for op in mode.pending.iter().filter(|op| subset.contains(&op.seq)) {
        for (dir, name, value) in &op.slots {
            out.insert((*dir, name.clone()), *value);
        }
    }
    out
}

fn show_value(value: Value) -> String {
    match value {
        Value::Absent => "absent".to_owned(),
        Value::File(hash) => format!("bytes {}", short(&hash)),
    }
}

fn show_seen(seen: Seen) -> String {
    match seen {
        Seen::Absent => "nothing".to_owned(),
        Seen::Dir => "a folder".to_owned(),
        Seen::Blank => "a blank file".to_owned(),
        Seen::File(hash) => format!("bytes {}", short(&hash)),
    }
}

fn short(hash: &Hash) -> String {
    hash[..4].iter().map(|b| format!("{b:02x}")).collect()
}

fn folder_flush_error() -> io::Error {
    io::Error::other("injected folder flush failure")
}

fn file_flush_error() -> io::Error {
    io::Error::other("injected file flush failure")
}

impl ProjectFs for VolatileFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.read_call("read", path, || StdFs.read(path))
    }

    fn read_max(&self, path: &Path, max: u64) -> io::Result<Vec<u8>> {
        self.read_call("read", path, || StdFs.read_max(path, max))
    }

    fn write_synced(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        let fails = self.plants.file_flush_fails(path);
        let skip = self.plants.skip_file_flush.load(Ordering::SeqCst) || fails;
        let in_place = self.in_place(path);
        let out = self.mutate(
            "write_synced",
            path,
            || std::fs::write(path, data),
            |world, session| {
                if in_place {
                    world.violation(format!(
                        "I-whole: {} was rewritten in place under its final name",
                        world.rel(path).map(|p| p.join("/")).unwrap_or_default()
                    ));
                }
                let Some((dir, name)) = world.slot(path) else {
                    return;
                };
                match world.live.get(&dir).and_then(|entries| entries.get(&name)) {
                    Some(&ino) => {
                        let content = world.content.entry(ino).or_insert(Content {
                            cache: Vec::new(),
                            durable: None,
                        });
                        content.cache = data.to_vec();
                        if !skip {
                            content.durable = Some(data.to_vec());
                        }
                    }
                    None => {
                        let ino = world.new_ino();
                        world.content.insert(
                            ino,
                            Content {
                                cache: data.to_vec(),
                                durable: (!skip).then(|| data.to_vec()),
                            },
                        );
                        world.push_op(session, "create", vec![(dir, name, Some(ino))]);
                    }
                }
            },
        );
        if fails && out.is_ok() {
            return Err(file_flush_error());
        }
        out
    }

    fn rename_once(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.mutate(
            "rename",
            to,
            || std::fs::rename(from, to),
            |world, session| rename_model(world, session, from, to),
        )?;
        self.before("renamed", to);
        Ok(())
    }

    #[cfg(feature = "sync")]
    fn rename_new_once(&self, from: &Path, to: &Path) -> io::Result<()> {
        if self.plants.no_rename_new.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.mutate(
            "rename",
            to,
            || {
                if std::fs::symlink_metadata(to).is_ok() {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
                std::fs::rename(from, to)
            },
            |world, session| rename_model(world, session, from, to),
        )?;
        self.before("renamed", to);
        Ok(())
    }

    #[cfg(feature = "sync")]
    fn link_new_once(&self, tmp: &Path, to: &Path) -> io::Result<()> {
        self.mutate(
            "link",
            to,
            || std::fs::hard_link(tmp, to),
            |world, session| {
                let (Some((dir, tmp_name)), Some((to_dir, to_name))) =
                    (world.slot(tmp), world.slot(to))
                else {
                    return;
                };
                let Some(ino) = world.live.get(&dir).and_then(|e| e.get(&tmp_name)).copied() else {
                    return;
                };
                world.push_op(session, "link", vec![(to_dir, to_name, Some(ino))]);
            },
        )?;
        self.remove(tmp, "unlink", || std::fs::remove_file(tmp))
    }

    fn sync_dir(&self, dir: &Path) -> io::Result<()> {
        self.before("sync_dir", dir);
        if self
            .plants
            .fail_sync_dirs
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err(folder_flush_error());
        }
        {
            let mut at = self.plants.fail_dir_open_at.lock().unwrap();
            if let Some((path, kind)) = at.as_ref()
                && path == dir
            {
                let kind = *kind;
                *at = None;
                return Err(super::fs::dir_open_error(io::Error::new(
                    kind,
                    "injected folder open failure",
                )));
            }
        }
        {
            let mut at = self.plants.fail_sync_dir_at.lock().unwrap();
            if at.as_deref() == Some(dir) {
                *at = None;
                return Err(folder_flush_error());
            }
        }
        {
            let mut at = self.plants.fail_flush_as.lock().unwrap();
            if let Some((path, kind)) = at.as_ref()
                && path == dir
            {
                let kind = *kind;
                *at = None;
                return Err(io::Error::new(kind, "injected folder flush failure"));
            }
        }
        let mut world = lock(&self.world);
        world.seq += 1;
        std::fs::File::open(dir).map_err(super::fs::dir_open_error)?;
        let Some(ino) = world.rel(dir).and_then(|parts| world.lookup(&parts)) else {
            return Ok(());
        };
        if self.plants.no_folder_flush.load(Ordering::SeqCst) {
            return Ok(());
        }
        if self.plants.ledger_only.load(Ordering::SeqCst)
            && !world
                .named
                .get(&self.session)
                .is_some_and(|named| named.contains(&ino))
        {
            return Ok(());
        }
        world.flush_folder(ino);
        Ok(())
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.mutate(
            "mkdir",
            path,
            || std::fs::create_dir_all(path),
            |world, session| {
                let Some(parts) = world.rel(path) else {
                    return;
                };
                let mut at = ROOT;
                for part in parts {
                    let next = world
                        .live
                        .get(&at)
                        .and_then(|entries| entries.get(&part))
                        .copied();
                    at = match next {
                        Some(ino) => ino,
                        None => {
                            let ino = world.new_ino();
                            world.live.insert(ino, BTreeMap::new());
                            world.push_op(session, "mkdir", vec![(at, part, Some(ino))]);
                            ino
                        }
                    };
                }
            },
        )
    }

    fn append(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        let fails = self.plants.file_flush_fails(path);
        let out = self.mutate(
            "append",
            path,
            || {
                use std::io::Write;
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)?
                    .write_all(data)
            },
            |world, session| {
                let Some((dir, name)) = world.slot(path) else {
                    return;
                };
                let ino = match world.live.get(&dir).and_then(|entries| entries.get(&name)) {
                    Some(&ino) => ino,
                    None => {
                        let ino = world.new_ino();
                        world.content.insert(
                            ino,
                            Content {
                                cache: Vec::new(),
                                durable: None,
                            },
                        );
                        world.push_op(session, "create by append", vec![(dir, name, Some(ino))]);
                        ino
                    }
                };
                let content = world.content.get_mut(&ino).unwrap();
                content.cache.extend_from_slice(data);
                if !fails {
                    content.durable = Some(content.cache.clone());
                }
            },
        );
        if fails && out.is_ok() {
            return Err(file_flush_error());
        }
        out
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        if self.plants.unlistable.lock().unwrap().as_deref() == Some(dir) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.read_call("list", dir, || StdFs.list(dir))
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.remove(path, "unlink", || std::fs::remove_file(path))
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.remove(path, "rmdir", || std::fs::remove_dir(path))
    }

    fn stat(&self, path: &Path) -> io::Result<Option<Entry>> {
        self.read_call("stat", path, || StdFs.stat(path))
    }

    fn is_link(&self, path: &Path) -> io::Result<bool> {
        self.read_call("is_link", path, || StdFs.is_link(path))
    }

    fn remove_link(&self, path: &Path) -> io::Result<()> {
        self.remove(path, "unlink link", || StdFs.remove_link(path))
    }

    fn watch(&self, root: &Path, on_change: WatchFn) -> io::Result<WatchGuard> {
        StdFs.watch(root, on_change)
    }

    fn retry_delays(&self) -> &[Duration] {
        &[]
    }
}

impl VolatileFs {
    fn in_place(&self, path: &Path) -> bool {
        if path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().ends_with(super::fs::TMP_SUFFIX))
        {
            return false;
        }
        let world = lock(&self.world);
        world
            .slot(path)
            .and_then(|(dir, name)| world.live.get(&dir)?.get(&name).copied())
            .is_some_and(|ino| world.content.contains_key(&ino))
    }

    fn remove(
        &self,
        path: &Path,
        what: &'static str,
        real: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        self.mutate(what, path, real, |world, session| {
            if let Some((dir, name)) = world.slot(path) {
                world.push_op(session, what, vec![(dir, name, None)]);
            }
        })
    }
}

fn rename_model(world: &mut World, session: u64, from: &Path, to: &Path) {
    let (Some((from_dir, from_name)), Some((to_dir, to_name))) = (world.slot(from), world.slot(to))
    else {
        return;
    };
    let Some(ino) = world
        .live
        .get(&from_dir)
        .and_then(|entries| entries.get(&from_name))
        .copied()
    else {
        return;
    };
    let what = if world.live.contains_key(&ino) {
        "rename a folder"
    } else if from_name.ends_with(".kalem-tmp") {
        "rename a temp file in"
    } else {
        "rename a file"
    };
    world.push_op(
        session,
        what,
        vec![(from_dir, from_name, None), (to_dir, to_name, Some(ino))],
    );
}
