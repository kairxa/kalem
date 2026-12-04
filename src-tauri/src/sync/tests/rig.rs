use super::*;

const MARKER_BASE: u32 = 1_000_000;

type StampMap = BTreeMap<String, (String, u64, String)>;

type KeysAtMap = BTreeMap<String, BTreeSet<String>>;

type KeyStampsMap = BTreeMap<String, (u64, String)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum EvKind {
    Revisions,
    Conflicts,
    Other,
}

struct EventLog {
    op: usize,
    events: Vec<(usize, EvKind)>,
}

type EventLogHandle = Arc<Mutex<EventLog>>;

fn subscribe_events(driver: &mut TDriver, log: &EventLogHandle) {
    let seen = Arc::clone(log);
    let sink: EventSink = Arc::new(move |event: CoreEvent| {
        let kind = match &event {
            CoreEvent::Revisions(_) => EvKind::Revisions,
            CoreEvent::Conflicts(_) => EvKind::Conflicts,
            _ => EvKind::Other,
        };
        let mut log = seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let op = log.op;
        log.events.push((op, kind));
    });
    driver.project_mut().set_sink(sink);
}

pub(super) struct Dev {
    pub(super) root: PathBuf,
    fs: Arc<NoFsyncFs>,
    pub(super) driver: Option<TDriver>,
    saved: Saved,
    pub(super) log: LocalLogHandle,
    events: EventLogHandle,
    repos: PathBuf,
    pub(super) joined: bool,
    joined_at: Option<usize>,
    first_sync: bool,
    reopens: u32,
    stamped: usize,
    scanned: usize,
}

pub(super) struct Rig {
    pub(super) seed: u64,
    dialect: Dialect,
    pub(super) keys: VaultKeys,
    remote_root: PathBuf,
    pub(super) remote_log: RemoteLogHandle,
    pub(super) devs: [Dev; 3],
    pub(super) now: u64,
    pub(super) op: usize,
    pub(super) acts: Vec<WriterAct>,
    pub(super) drops: Vec<ExemptDrop>,
    crashes: Vec<CrashSeen>,
    answers: Vec<AnswerSeen>,
    pub(super) adoptions: Vec<AdoptionSeen>,
    deferrals: Vec<DeferralSeen>,
    snapshots: Vec<Vec<BTreeSet<Marker>>>,
    ident_snaps: Vec<Vec<BTreeMap<String, String>>>,
    hash_snaps: Vec<Vec<BTreeMap<String, B3>>>,
    collision_first: Vec<BTreeMap<String, u64>>,
    dirsplit_first: Vec<BTreeMap<String, u64>>,
    unknown_first: Vec<BTreeMap<String, usize>>,
    last_unknown: Vec<BTreeSet<String>>,
    vanish_first: Vec<BTreeMap<String, usize>>,
    pub(super) locked: Vec<BTreeSet<String>>,
    pub(super) pool: Vec<Vec<Option<String>>>,
    pool_at: Vec<Vec<Option<String>>>,
    pub(super) folders: [String; 2],
    pub(super) lock_folder: String,
    edits: [u32; 3],
    pub(super) locked_done: bool,
    pub(super) unlocked: bool,
    pub(super) locked_bytes: Option<Vec<u8>>,
    pub(super) opaque_examined: usize,
    pub(super) prior_live: Vec<BTreeMap<String, Vec<u8>>>,
    pub(super) trace: Vec<String>,
    updates: Vec<(usize, usize)>,
    faults: Vec<(usize, String, Option<String>)>,
    pub(super) ext_writes: Vec<(usize, usize, String, bool)>,
    pub(super) revisions: Vec<(usize, usize, String)>,
    quiesce_at: Option<(usize, u64)>,
    quiesce_scans: [usize; 3],
    pub(super) lock_guard: LockGuard,
    #[allow(dead_code)]
    tmp: Vec<tempfile::TempDir>,
    #[allow(dead_code)]
    seed_guard: SeedGuard,
}

struct SeedGuard;

impl SeedGuard {
    fn new(seed: u64) -> Self {
        crate::core::project::ids::seed_ids_for_test(seed ^ 0x1d5e_ed07_c7c0_ffee);
        let mut rng = SplitMix64::new(seed ^ 0x7a17_c7c0_ffee_1d5e);
        let mut salt = [0u8; 32];
        for chunk in salt.chunks_mut(8) {
            chunk.copy_from_slice(&rng.next_u64().to_le_bytes());
        }
        super::dir::seed_salt_for_test(salt);
        Self
    }
}

impl Drop for SeedGuard {
    fn drop(&mut self) {
        crate::core::project::ids::clear_seeded_ids();
        super::dir::clear_salt_override();
    }
}

pub(super) struct LockGuard {
    held: Vec<LockedDir>,
}

struct LockedDir {
    dir: PathBuf,
    file: PathBuf,
    dir_perms: std::fs::Permissions,
    file_perms: std::fs::Permissions,
}

impl LockGuard {
    pub(super) fn lock(&mut self, file: &Path, dir: &Path) {
        let file_perms = std::fs::metadata(file).unwrap().permissions();
        let dir_perms = std::fs::metadata(dir).unwrap().permissions();
        for (path, perms) in [(file, &file_perms), (dir, &dir_perms)] {
            let mut locked = perms.clone();
            locked.set_readonly(true);
            std::fs::set_permissions(path, locked).unwrap();
        }
        self.held.push(LockedDir {
            dir: dir.to_path_buf(),
            file: file.to_path_buf(),
            dir_perms,
            file_perms,
        });
    }

    pub(super) fn unlock(&mut self, file: &Path, dir: &Path) {
        let Some(at) = self.held.iter().position(|held| held.dir == dir) else {
            return;
        };
        let held = self.held.remove(at);
        std::fs::set_permissions(file, held.file_perms).unwrap();
        std::fs::set_permissions(dir, held.dir_perms).unwrap();
    }
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        for held in &self.held {
            let _ = std::fs::set_permissions(&held.file, held.file_perms.clone());
            let _ = std::fs::set_permissions(&held.dir, held.dir_perms.clone());
        }
    }
}
impl Rig {
    pub(super) fn new(seed: u64) -> Self {
        let seed_guard = SeedGuard::new(seed);
        let dialect = if seed.is_multiple_of(2) {
            Dialect::Hosted
        } else {
            Dialect::ListOnly
        };
        let keys = test_keys();
        let tmp_a = tempfile::tempdir().unwrap();
        let tmp_b = tempfile::tempdir().unwrap();
        let tmp_c = tempfile::tempdir().unwrap();
        let tmp_remote = tempfile::tempdir().unwrap();
        let tmp_ra = tempfile::tempdir().unwrap();
        let tmp_rb = tempfile::tempdir().unwrap();
        let tmp_rc = tempfile::tempdir().unwrap();
        let fs_a = Arc::new(NoFsyncFs::new());
        let mut book =
            Project::create_with(fs_a.clone(), tmp_a.path(), "Kitab").expect("a book is made");
        let manuscript = book.binder_tree().unwrap().manuscript.id.clone();
        for title in ["ch1", "ch2"] {
            book.node_create(&manuscript, NodeKind::Folder, title, None, None)
                .expect("a pool folder is made");
        }
        book.node_create(&manuscript, NodeKind::Folder, "locked", None, None)
            .expect("a lock folder is made");
        let tree = book.binder_tree().unwrap();
        let folders = [
            folder_at(&tree, "manuscript/ch1")
                .expect("ch1 stands")
                .id
                .clone(),
            folder_at(&tree, "manuscript/ch2")
                .expect("ch2 stands")
                .id
                .clone(),
        ];
        let lock_folder = folder_at(&tree, "manuscript/locked")
            .expect("the lock folder stands")
            .id
            .clone();
        drop(book);
        copy_dir(tmp_a.path(), tmp_b.path());
        copy_dir(tmp_a.path(), tmp_c.path());
        let remote_root = tmp_remote.path().to_path_buf();
        let remote_log: RemoteLogHandle = Rc::new(RefCell::new(RemoteLog {
            op: 0,
            now: 0,
            puts: Vec::new(),
            reqs: Vec::new(),
            object_ops: 0,
        }));
        let tmp = vec![tmp_a, tmp_b, tmp_c, tmp_remote, tmp_ra, tmp_rb, tmp_rc];
        let mut rig = Self {
            seed,
            dialect,
            keys,
            remote_root,
            remote_log,
            devs: [
                Self::closed(PathBuf::new(), PathBuf::new(), Arc::new(NoFsyncFs::new())),
                Self::closed(PathBuf::new(), PathBuf::new(), Arc::new(NoFsyncFs::new())),
                Self::closed(PathBuf::new(), PathBuf::new(), Arc::new(NoFsyncFs::new())),
            ],
            now: 0,
            op: 0,
            acts: Vec::new(),
            drops: Vec::new(),
            crashes: Vec::new(),
            answers: Vec::new(),
            adoptions: Vec::new(),
            deferrals: Vec::new(),
            snapshots: Vec::new(),
            ident_snaps: Vec::new(),
            hash_snaps: Vec::new(),
            collision_first: vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()],
            dirsplit_first: vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()],
            unknown_first: vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()],
            last_unknown: vec![BTreeSet::new(), BTreeSet::new(), BTreeSet::new()],
            vanish_first: vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()],
            locked: vec![BTreeSet::new(), BTreeSet::new(), BTreeSet::new()],
            pool: vec![
                vec![None; POOL as usize],
                vec![None; POOL as usize],
                vec![None; POOL as usize],
            ],
            pool_at: vec![
                vec![None; POOL as usize],
                vec![None; POOL as usize],
                vec![None; POOL as usize],
            ],
            folders,
            lock_folder,
            edits: [0; 3],
            locked_done: false,
            unlocked: false,
            locked_bytes: None,
            opaque_examined: 0,
            prior_live: vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()],
            trace: Vec::new(),
            updates: Vec::new(),
            faults: Vec::new(),
            ext_writes: Vec::new(),
            revisions: Vec::new(),
            quiesce_at: None,
            quiesce_scans: [0; 3],
            lock_guard: LockGuard { held: Vec::new() },
            tmp,
            seed_guard,
        };
        let roots = [
            rig.tmp[0].path().to_path_buf(),
            rig.tmp[1].path().to_path_buf(),
            rig.tmp[2].path().to_path_buf(),
        ];
        let repos = [
            rig.tmp[4].path().to_path_buf(),
            rig.tmp[5].path().to_path_buf(),
            rig.tmp[6].path().to_path_buf(),
        ];
        for (dev, slot) in rig.devs.iter_mut().enumerate() {
            slot.root = roots[dev].clone();
            slot.repos = repos[dev].clone();
            slot.fs = if dev == 0 {
                fs_a.clone()
            } else {
                Arc::new(NoFsyncFs::new())
            };
        }
        rig.open(0, fresh_state(DEVICE_IDS[0]), 0, false);
        rig.devs[0].joined = true;
        rig.devs[0].joined_at = Some(0);
        rig
    }

    pub(super) fn closed(root: PathBuf, repos: PathBuf, fs: Arc<NoFsyncFs>) -> Dev {
        Dev {
            root,
            fs,
            driver: None,
            saved: Rc::new(RefCell::new(Vec::new())),
            log: fresh_log(),
            events: Arc::new(Mutex::new(EventLog {
                op: 0,
                events: Vec::new(),
            })),
            repos,
            joined: false,
            joined_at: None,
            first_sync: false,
            reopens: 0,
            stamped: 0,
            scanned: 0,
        }
    }

    pub(super) fn open(&mut self, dev: usize, state: SyncState, floor: u64, first_sync: bool) {
        let saved = Rc::clone(&self.devs[dev].saved);
        let recorder = Rc::clone(&saved);
        let persist: Box<PersistFn> = Box::new(move |state: &[u8], floor: u64| {
            recorder.borrow_mut().push((state.to_vec(), floor));
            Ok(())
        });
        let remote = LogRemote {
            inner: DirRemote::open(&self.remote_root, TEST_RPID, self.dialect),
            dev,
            log: Rc::clone(&self.remote_log),
        };
        let fs: Arc<dyn ProjectFs> = self.devs[dev].fs.clone();
        let mut driver = Driver::open_at_with_fs(
            &self.devs[dev].root.clone(),
            fs,
            state,
            floor,
            test_keys(),
            Binding {
                remote_project_id: None,
                first_sync,
            },
            test_config(),
            Box::new(remote),
            SharedGovernor::new(),
            persist,
            self.seed ^ (0x7c00 + dev as u64 * 1000 + u64::from(self.devs[dev].reopens)),
        )
        .expect("a synced book opens");
        driver.set_recorder(Rc::clone(&self.devs[dev].log));
        driver.project_mut().set_clock(fixed_clock());
        let mut cfg = HistoryConfig::new(self.devs[dev].repos.clone());
        cfg.worker = false;
        cfg.windows = false;
        cfg.env = Arc::new(|_| None);
        driver.project_mut().set_history(cfg);
        let status = driver.project().history_status().expect("history answers");
        assert!(status.enabled, "d{dev}: history is on");
        driver.project_mut().set_device(&format!("t2d{dev}"));
        subscribe_events(&mut driver, &self.devs[dev].events.clone());
        self.devs[dev].driver = Some(driver);
    }

    pub(super) fn close(&mut self, dev: usize) {
        self.devs[dev].driver = None;
        self.devs[dev].reopens += 1;
    }

    pub(super) fn reopen(&mut self, dev: usize) {
        let (bytes, floor) = self.devs[dev]
            .saved
            .borrow()
            .last()
            .cloned()
            .unwrap_or_default();
        let first_sync = self.devs[dev].first_sync;
        let state = if bytes.is_empty() {
            fresh_state(DEVICE_IDS[dev])
        } else {
            SyncState::parse(&bytes).expect("the saved state parses")
        };
        self.open(dev, state, floor, first_sync);
        self.crashes.push(CrashSeen {
            op: self.op,
            dev,
            lost_state: false,
        });
        self.deferrals.retain(|seen| seen.dev != dev);
        self.vanish_first[dev].clear();
        self.collision_first[dev].clear();
        self.dirsplit_first[dev].clear();
    }

    pub(super) fn join(&mut self, dev: usize) {
        assert!(!self.devs[dev].joined, "d{dev}: joins once");
        self.open(dev, fresh_state(DEVICE_IDS[dev]), 0, true);
        self.devs[dev].joined = true;
        self.devs[dev].joined_at = Some(self.op);
        self.devs[dev].first_sync = true;
    }

    pub(super) fn live(&self, dev: usize) -> BTreeMap<String, Vec<u8>> {
        let root = &self.devs[dev].root;
        let mut out = BTreeMap::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let rel = match path.strip_prefix(root) {
                    Ok(rel) => rel,
                    Err(_) => continue,
                };
                let Some(rel) = rel.to_str() else { continue };
                let rel = rel.replace('\\', "/");
                if never_sync(&rel) {
                    continue;
                }
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    stack.push(path);
                    continue;
                }
                if let Ok(bytes) = std::fs::read(&path) {
                    out.insert(rel, bytes);
                }
            }
        }
        out
    }

    pub(super) fn remote_files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut probe = DirRemote::open(&self.remote_root, TEST_RPID, self.dialect);
        let mut out = BTreeMap::new();
        let mut after = None;
        loop {
            let page = probe.exec(&RemoteOp::List {
                prefix: Prefix::F,
                after,
            });
            let Ok(Reply::Listed { items, next, .. }) = page else {
                break;
            };
            for listed in items {
                let get = probe.exec(&RemoteOp::Get {
                    key: listed.key.clone(),
                });
                let Ok(Reply::Object { body, .. }) = get else {
                    continue;
                };
                if let Ok(Opened::File(file)) = open(&self.keys, &listed.key, body.bytes()) {
                    assert!(file.meta.blob.is_none(), "tier 2 makes no blob pointers");
                    out.insert(file.meta.path.clone(), file.content.to_vec());
                }
            }
            match next {
                Some(key) => after = Some(key),
                None => break,
            }
        }
        out
    }

    pub(super) fn append_marker(&mut self, dev: usize, bytes: &[u8]) -> (Vec<u8>, Marker) {
        let n = self.seed as u32 * MARKER_BASE + self.edits[dev];
        self.edits[dev] += 1;
        let marker = Marker { dev: dev as u8, n };
        let mut out = bytes.to_vec();
        out.extend_from_slice(format!("m:{}.{}\n", marker.dev, marker.n).as_bytes());
        (out, marker)
    }

    pub(super) fn key_and_ident(
        &self,
        path: &str,
        bytes: &[u8],
    ) -> (Option<String>, Option<String>) {
        let ident = id_line(path, bytes);
        let of = if !in_scope(path) {
            IdentOf::Out
        } else {
            match id_line(path, bytes) {
                Some(id) => match kalem_sync_engine::model::Ident::parse(&id) {
                    Some(parsed) => IdentOf::Id(parsed),
                    None => IdentOf::NoId,
                },
                None => IdentOf::NoId,
            }
        };
        let key = self.keys.key_of(path, &of).as_str().to_owned();
        (Some(key), ident)
    }

    pub(super) fn snapshot(&mut self) {
        let mut snap = Vec::new();
        let mut idents = Vec::new();
        let mut hashes = Vec::new();
        for dev in 0..3 {
            if self.devs[dev].joined {
                let files = self.live(dev);
                let mut markers = BTreeSet::new();
                let mut ids = BTreeMap::new();
                let mut hash = BTreeMap::new();
                for (path, bytes) in &files {
                    markers.extend(markers_of(bytes));
                    hash.insert(path.clone(), B3::of(bytes));
                    if in_scope(path)
                        && let Some(id) = id_line(path, bytes)
                    {
                        ids.insert(path.clone(), id);
                    }
                }
                snap.push(markers);
                idents.push(ids);
                hashes.push(hash);
            } else {
                snap.push(BTreeSet::new());
                idents.push(BTreeMap::new());
                hashes.push(BTreeMap::new());
            }
        }
        self.snapshots.push(snap);
        self.ident_snaps.push(idents);
        self.hash_snaps.push(hashes);
        self.sample_collisions();
    }

    pub(super) fn sample_collisions(&mut self) {
        for dev in 0..3 {
            if !self.devs[dev].joined {
                continue;
            }
            let Some(driver) = &self.devs[dev].driver else {
                continue;
            };
            let mut folds: BTreeMap<String, usize> = BTreeMap::new();
            let mut dirs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for entry in driver.engine().state().entries.values() {
                if !matches!(entry.base, Base::Live { .. }) {
                    continue;
                }
                *folds.entry(fold_path(&entry.path)).or_default() += 1;
                let mut segments: Vec<&str> = entry.path.split('/').collect();
                segments.pop();
                let mut prefix = String::new();
                for (i, segment) in segments.iter().enumerate() {
                    if i > 0 {
                        prefix.push('/');
                    }
                    prefix.push_str(segment);
                    dirs.entry(fold_path(&prefix))
                        .or_default()
                        .insert(prefix.clone());
                }
            }
            for (fold, count) in &folds {
                if *count > 1 {
                    self.collision_first[dev]
                        .entry(fold.clone())
                        .or_insert(self.now);
                }
            }
            for (dir, spellings) in &dirs {
                if spellings.len() > 1 {
                    self.dirsplit_first[dev]
                        .entry(dir.clone())
                        .or_insert(self.now);
                }
            }
        }
    }

    pub(super) fn stamp_of(&self, dev: usize) -> (StampMap, KeysAtMap, KeyStampsMap) {
        let Some(driver) = &self.devs[dev].driver else {
            return (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
        };
        let state = driver.engine().state();
        let mut entries: StampMap = BTreeMap::new();
        let mut keys_at: KeysAtMap = BTreeMap::new();
        let mut stamps: KeyStampsMap = BTreeMap::new();
        for (key, entry) in &state.entries {
            entries.insert(
                entry.path.clone(),
                (
                    key.as_str().to_owned(),
                    entry.stamp.counter,
                    entry.stamp.device.as_str().to_owned(),
                ),
            );
            keys_at
                .entry(entry.path.clone())
                .or_default()
                .insert(key.as_str().to_owned());
            stamps.insert(
                key.as_str().to_owned(),
                (entry.stamp.counter, entry.stamp.device.as_str().to_owned()),
            );
        }
        (entries, keys_at, stamps)
    }

    pub(super) fn stamp_batches(
        &mut self,
        dev: usize,
        entries: &StampMap,
        keys_at: &KeysAtMap,
        stamps: &KeyStampsMap,
    ) {
        let mut log = self.devs[dev].log.borrow_mut();
        for batch in log.batches.iter_mut().skip(self.devs[dev].stamped) {
            batch.entries = entries.clone();
            for (path, keys) in keys_at {
                batch
                    .keys_at
                    .entry(path.clone())
                    .or_default()
                    .extend(keys.iter().cloned());
            }
            batch.stamps = stamps.clone();
        }
        self.devs[dev].stamped = log.batches.len();
    }

    pub(super) fn drive_round(&mut self, seen: &mut Vec<(String, String)>) -> (bool, Option<u64>) {
        let mut due: Option<u64> = None;
        for dev in 0..3 {
            if !self.devs[dev].joined || self.devs[dev].driver.is_none() {
                continue;
            }
            let now = self.now;
            let op = self.op;
            {
                let mut log = self.devs[dev].log.borrow_mut();
                log.op = op;
                log.now = now;
            }
            {
                let mut events = self.devs[dev]
                    .events
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                events.op = op;
            }
            {
                let mut remote = self.remote_log.borrow_mut();
                remote.op = op;
                remote.now = now;
            }
            let (entries, keys_at, stamps) = self.stamp_of(dev);
            let step = self.devs[dev]
                .driver
                .as_mut()
                .expect("a joined driver steps")
                .step(Millis::from_u64(now));
            match &step {
                Step::Ask(Ask::FirstSync { .. }) => {
                    self.answer(dev, AskKind::FirstSync, Choice::KeepBoth);
                }
                Step::Ask(Ask::BulkDelete { .. }) => {
                    panic!("d{dev}: the driver asks a bulk delete")
                }
                Step::Ask(Ask::RemoteMissing { .. }) => {
                    panic!("d{dev}: the driver asks for a missing object")
                }
                Step::Ask(Ask::OlderCopy { .. }) => {
                    panic!("d{dev}: the driver asks about an older copy")
                }
                Step::Io(_) | Step::Persist { .. } => {
                    panic!("a step runs its effects to a wait or an ask")
                }
                Step::Wait(until) => {
                    if let Some(t) = until.as_ref().map(Millis::as_u64) {
                        due = Some(due.map_or(t, |d| d.min(t)));
                    }
                }
            }
            self.stamp_batches(dev, &entries, &keys_at, &stamps);
        }
        let current = self.remote_snapshot();
        let moved = current != *seen;
        *seen = current;
        if self.dialect == Dialect::Hosted && moved {
            for dev in 0..3 {
                if self.devs[dev].joined
                    && let Some(driver) = self.devs[dev].driver.as_mut()
                {
                    driver
                        .engine_mut()
                        .event(Millis::from_u64(self.now), Event::RemoteMoved);
                }
            }
        }
        (moved, due)
    }

    pub(super) fn answer(&mut self, dev: usize, kind: AskKind, choice: Choice) {
        let id = match kind {
            AskKind::Bulk => AskId::BulkDelete,
            AskKind::FirstSync => AskId::FirstSync,
            AskKind::Missing => panic!("tier 2 never answers a missing object"),
            AskKind::OlderCopy => panic!("tier 2 never answers an older copy"),
        };
        let now = self.now;
        self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver answers")
            .engine_mut()
            .event(Millis::from_u64(now), Event::Answer(id, choice));
        self.answers.push(AnswerSeen {
            op: self.op,
            dev,
            ask: kind,
            choice,
            keys: Vec::new(),
        });
    }

    pub(super) fn answer_standing(&mut self) -> bool {
        let mut asked = false;
        for dev in 0..3 {
            if !self.devs[dev].joined {
                continue;
            }
            let pause = self.devs[dev]
                .driver
                .as_ref()
                .map(|driver| driver.engine().state().pause.clone());
            let kind = match pause {
                Some(Some(kalem_sync_engine::state::Pause::BulkDelete { .. })) => {
                    panic!("d{dev}: the driver asks a bulk delete")
                }
                Some(Some(kalem_sync_engine::state::Pause::FirstSync { .. })) => AskKind::FirstSync,
                _ => continue,
            };
            let choice = match kind {
                AskKind::Bulk => Choice::KeepThem,
                _ => Choice::KeepBoth,
            };
            self.answer(dev, kind, choice);
            asked = true;
        }
        asked
    }

    pub(super) fn remote_snapshot(&self) -> Vec<(String, String)> {
        let mut probe = DirRemote::open(&self.remote_root, TEST_RPID, self.dialect);
        let mut out = Vec::new();
        for prefix in [Prefix::F, Prefix::B] {
            let mut after = None;
            loop {
                let (items, next) = match probe.exec(&RemoteOp::List {
                    prefix,
                    after: after.clone(),
                }) {
                    Ok(Reply::Listed { items, next, .. }) => (items, next),
                    _ => panic!("the probe lists"),
                };
                for row in items {
                    out.push((row.key.as_str().to_owned(), row.version.as_str().to_owned()));
                }
                if next.is_none() {
                    break;
                }
                after = next;
            }
        }
        out
    }

    pub(super) fn settle(&mut self, stable: u32, cap: u32, floor_ms: u64) {
        let start = self.now;
        let mut seen = self.remote_snapshot();
        let mut streak = 0;
        let mut last_moved: Option<u64> = None;
        for _ in 0..cap {
            let round_at = self.now;
            let (moved, due) = self.drive_round(&mut seen);
            if moved {
                streak = 0;
                last_moved = Some(round_at);
            } else {
                streak += 1;
                if streak >= stable
                    && self.now - start >= floor_ms
                    && !self.delivery_pending(last_moved)
                {
                    return;
                }
            }
            self.now = match due {
                Some(t) if t > self.now => t,
                _ => self.now + 5_000,
            };
        }
    }

    pub(super) fn delivery_pending(&self, last_moved: Option<u64>) -> bool {
        let log = self.remote_log.borrow();
        (0..3).any(|dev| {
            if !self.devs[dev].joined || self.devs[dev].driver.is_none() {
                return false;
            }
            let first_poll = log
                .reqs
                .iter()
                .filter(|req| req.dev == dev && req.lane == Lane::Reads && req.key.is_none())
                .map(|req| req.at)
                .filter(|at| last_moved.is_none_or(|moved| *at > moved))
                .min();
            match first_poll {
                None => true,
                Some(polled) => self.now <= polled,
            }
        })
    }

    pub(super) fn report_ext(&mut self, dev: usize, abs: &Path) {
        let owned = abs.to_path_buf();
        let one = std::slice::from_ref(&owned);
        self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined device hears")
            .project()
            .handle_fs_events(one);
    }

    pub(super) fn looks_broken(path: &str, bytes: &[u8]) -> bool {
        if std::str::from_utf8(bytes).is_err() {
            return true;
        }
        if !in_scope(path) {
            return false;
        }
        if path.rsplit('/').next().unwrap_or(path) == "_folder.yaml" {
            return false;
        }
        !bytes.starts_with(b"---")
    }

    pub(super) fn move_folder_to(
        &mut self,
        dev: usize,
        id: &str,
        from: &str,
        target: &str,
    ) -> bool {
        if from == target || target.starts_with(&format!("{from}/")) {
            return false;
        }
        let tree = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined driver moves")
            .project()
            .binder_tree()
            .unwrap();
        let parent = if target == "manuscript" {
            tree.manuscript.id.clone()
        } else {
            let Some(node) = folder_at(&tree, target) else {
                return false;
            };
            node.id.clone()
        };
        if parent == id {
            return false;
        }
        self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver moves")
            .project_mut()
            .node_move(id, &parent, 0)
            .expect("the folder moves");
        let tree = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined driver reads")
            .project()
            .binder_tree()
            .unwrap();
        let path = binder_find(&tree, id).map(|node| node.path.clone());
        if path.as_deref() != Some(from) {
            self.acts.push(WriterAct {
                op: self.op,
                dev,
                path: path.unwrap_or_else(|| from.to_owned()),
                from: Some(from.to_owned()),
                key: None,
                ident: None,
                broke: false,
                added: BTreeSet::new(),
                kalem: true,
                deleted: false,
                renamed: true,
                created: false,
                folder: true,
            });
            return true;
        }
        false
    }

    pub(super) fn apply_effect(&mut self, top: Top) -> Option<String> {
        let dev_of = |dev: u8| dev as usize % 3;
        let forced = FORCED.iter().any(|(_, want)| *want == top);
        match top {
            Top::Write { dev, file, stale } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_write(dev, file, stale, false);
                }
            }
            Top::Create { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_create(dev, file);
                }
            }
            Top::Move { dev, file, to } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    return self.effect_move(dev, file, to, forced).map(|(key, _)| key);
                }
            }
            Top::MoveFolder { dev, folder, to } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_move_folder(dev, folder, to, forced);
                }
            }
            Top::RenameFile { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_rename_file(dev, file, forced);
                }
            }
            Top::Trash { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    return self.effect_trash(dev, file, forced).map(|(key, _)| key);
                }
            }
            Top::Restore { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    return self.effect_restore(dev, file, forced);
                }
            }
            Top::DeleteGood { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_delete_good(dev, file, forced);
                }
            }
            Top::ExtIdless { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_idless(dev, file);
                }
            }
            Top::ExtStrip { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_strip(dev, file, forced);
                }
            }
            Top::ExtCopyScene { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_copy_scene(dev, file, forced);
                }
            }
            Top::ExtEditId { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_edit_id(dev, file, forced);
                }
            }
            Top::ExtTemplates { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_templates(dev, file);
                }
            }
            Top::ExtMdToTxt { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_md_to_txt(dev, file);
                }
            }
            Top::ExtBreak { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_break(dev, file, forced);
                }
            }
            Top::ExtNonUtf8 { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_non_utf8(dev, file);
                }
            }
            Top::ExtNewDir { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_new_dir(dev, file);
                }
            }
            Top::ExtLock { dev } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_lock(dev);
                }
            }
            Top::ExtUnlock { dev } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_unlock(dev);
                }
            }
            Top::ExtRevisions { dev } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_ext_revisions(dev);
                }
            }
            Top::ClosedCopy { dev, file } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_closed_copy(dev, file, forced);
                }
            }
            Top::Reopen { dev } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.close(dev);
                    self.reopen(dev);
                }
            }
            Top::HookDead { dev } => {
                let dev = dev_of(dev);
                if self.devs[dev].joined {
                    self.effect_hook_dead(dev);
                }
            }
            Top::JoinB => {
                if !self.devs[1].joined {
                    self.join(1);
                }
            }
            Top::JoinC => {
                if !self.devs[2].joined {
                    self.join(2);
                }
            }
        }
        None
    }

    pub(super) fn id_value_swap(
        path: &str,
        before: &[u8],
        after: &[u8],
    ) -> Option<(String, String)> {
        let old = id_line(path, before)?;
        let new = id_line(path, after)?;
        if old == new {
            return None;
        }
        let (from, to) = (old.as_bytes(), new.as_bytes());
        if before.len() < from.len() || after.len() + from.len() != before.len() + to.len() {
            return None;
        }
        (0..=before.len() - from.len())
            .any(|at| {
                before[at..].starts_with(from)
                    && after[..at] == before[..at]
                    && after[at..].starts_with(to)
                    && after[at + to.len()..] == before[at + from.len()..]
            })
            .then_some((old, new))
    }

    pub(super) fn adopted_insert(path: &str, before: &[u8], id: &str, later: &[u8]) -> bool {
        if path.rsplit('/').next().unwrap_or(path) == "_folder.yaml" {
            later.len() == before.len() + id.len() + 5
                && later.starts_with(format!("id: {id}\n").as_bytes())
                && later[id.len() + 5..] == before[..]
        } else {
            frontmatter::insert_id(before, id) == *later
        }
    }

    pub(super) fn detect_adoptions(&mut self, dev: usize, after: &BTreeMap<String, Vec<u8>>) {
        let op = self.op;
        let (batch_paths, idless, renames) = {
            let log = self.devs[dev].log.borrow();
            let mut paths = BTreeSet::new();
            let mut idless = Vec::new();
            let mut renames = Vec::new();
            for batch in log.batches.iter().filter(|batch| batch.op == op) {
                for (path, written, _) in &batch.view.writes {
                    paths.insert(path.clone());
                    if id_line(path, written).is_none() {
                        idless.push((path.clone(), written.clone()));
                    }
                }
                for (from, to) in &batch.view.renames {
                    paths.insert(to.clone());
                    renames.push((from.clone(), to.clone()));
                }
            }
            (paths, idless, renames)
        };
        let acted: BTreeSet<&str> = self
            .acts
            .iter()
            .filter(|act| act.op == op && act.dev == dev)
            .map(|act| act.path.as_str())
            .collect();
        let mut received: Vec<(String, Vec<u8>)> = Vec::new();
        for (path, written) in &idless {
            if acted.contains(path.as_str()) {
                continue;
            }
            let Some(later) = after.get(path) else {
                continue;
            };
            if written == later {
                continue;
            }
            let Some(id) = id_line(path, later) else {
                continue;
            };
            if Self::adopted_insert(path, written, &id, later)
                && !self
                    .adoptions
                    .iter()
                    .any(|seen| seen.op == op && seen.dev == dev && seen.path == *path)
            {
                received.push((path.clone(), written.clone()));
            }
        }
        for (path, written) in received {
            self.adoptions.push(AdoptionSeen {
                op: self.op,
                dev,
                path,
                before: B3::of(&written),
            });
        }
        let mut moved: Vec<(String, Vec<u8>)> = Vec::new();
        for (from, to) in &renames {
            if acted.contains(from.as_str()) || acted.contains(to.as_str()) {
                continue;
            }
            let (Some(before), Some(later)) = (self.prior_live[dev].get(from), after.get(to))
            else {
                continue;
            };
            if id_line(from, before).is_some() {
                continue;
            }
            let Some(id) = id_line(to, later) else {
                continue;
            };
            if Self::adopted_insert(to, before, &id, later)
                && !self
                    .adoptions
                    .iter()
                    .any(|seen| seen.op == op && seen.dev == dev && seen.path == *from)
            {
                moved.push((from.clone(), before.clone()));
            }
        }
        for (path, written) in moved {
            self.adoptions.push(AdoptionSeen {
                op: self.op,
                dev,
                path,
                before: B3::of(&written),
            });
        }
        for (path, before) in &self.prior_live[dev] {
            if acted.contains(path.as_str()) || batch_paths.contains(path) {
                continue;
            }
            let Some(later) = after.get(path) else {
                continue;
            };
            if before == later {
                continue;
            }
            let adopted = match id_line(path, later) {
                Some(id) if id_line(path, before).is_none() => {
                    Self::adopted_insert(path, before, &id, later)
                }
                Some(_) => Self::id_value_swap(path, before, later).is_some(),
                None => false,
            };
            if adopted {
                self.adoptions.push(AdoptionSeen {
                    op: self.op,
                    dev,
                    path: path.clone(),
                    before: B3::of(before),
                });
            }
        }
    }

    pub(super) fn update_deferrals(&mut self, dev: usize) {
        let scans: Vec<(BTreeSet<String>, bool, usize)> = self.devs[dev]
            .log
            .borrow()
            .scans
            .iter()
            .skip(self.devs[dev].scanned)
            .map(|scan| (scan.files.iter().cloned().collect(), scan.complete, scan.op))
            .collect();
        let at = self.devs[dev].scanned.saturating_sub(1);
        let mut prev: BTreeSet<String> = self.devs[dev]
            .log
            .borrow()
            .scans
            .get(at)
            .map(|scan| scan.files.iter().cloned().collect())
            .unwrap_or_default();
        for (files, complete, op) in scans {
            let seq = self.devs[dev].scanned;
            self.devs[dev].scanned += 1;
            let (entry_paths, strays) = match &self.devs[dev].driver {
                Some(driver) => {
                    let state = driver.engine().state();
                    (
                        state
                            .entries
                            .values()
                            .map(|entry| entry.path.clone())
                            .collect::<BTreeSet<String>>(),
                        state.strays.clone(),
                    )
                }
                None => (BTreeSet::new(), BTreeMap::new()),
            };
            let live = self.live(dev);
            let mut unknown_now = BTreeSet::new();
            for path in &files {
                if entry_paths.contains(path) {
                    continue;
                }
                let unknown = self.locked[dev].contains(path)
                    || live.get(path).is_none_or(|bytes| {
                        matches!(
                            ident_of(path, bytes),
                            kalem_sync_engine::model::IdentOf::NoId
                                | kalem_sync_engine::model::IdentOf::Unparseable { ident: None }
                        )
                    });
                if unknown {
                    unknown_now.insert(path.clone());
                }
            }
            let fresh_unknown: Vec<String> = unknown_now
                .difference(&self.last_unknown[dev])
                .filter(|path| {
                    let listed = live
                        .get(*path)
                        .is_some_and(|bytes| strays.get(*path) == Some(&(bytes.len() as u64)));
                    !listed
                })
                .cloned()
                .collect();
            for path in &fresh_unknown {
                self.unknown_first[dev].insert(path.clone(), seq);
            }
            self.last_unknown[dev] = unknown_now;
            if complete {
                let fresh_vanish: Vec<String> = prev.difference(&files).cloned().collect();
                for path in &fresh_vanish {
                    self.vanish_first[dev].insert(path.clone(), seq);
                }
                let mut pairs = Vec::new();
                for path in &fresh_vanish {
                    for (unknown, seen) in &self.unknown_first[dev] {
                        if seq.saturating_sub(*seen) <= 1 {
                            pairs.push((path.clone(), unknown.clone()));
                        }
                    }
                }
                for unknown in &fresh_unknown {
                    for (vanish, seen) in &self.vanish_first[dev] {
                        if seq.saturating_sub(*seen) <= 1 {
                            pairs.push((vanish.clone(), unknown.clone()));
                        }
                    }
                }
                for (vanish, unknown) in pairs {
                    let seen = DeferralSeen {
                        op,
                        dev,
                        vanish,
                        unknown,
                    };
                    if !self.deferrals.contains(&seen) {
                        self.deferrals.push(seen);
                    }
                }
            }
            prev = files;
        }
    }

    pub(super) fn op_drains(&self, dev: usize) -> Vec<(String, Origin)> {
        self.devs[dev]
            .log
            .borrow()
            .drains
            .iter()
            .filter(|drain| drain.op == self.op)
            .flat_map(|drain| drain.changed.clone())
            .collect()
    }

    pub(super) fn check_device(&mut self, dev: usize, after: &BTreeMap<String, Vec<u8>>) {
        let mut seen: BTreeMap<String, &str> = BTreeMap::new();
        for (path, bytes) in after {
            if !in_scope(path) {
                continue;
            }
            if let Some(id) = id_line(path, bytes) {
                let twin = seen.insert(id.clone(), path.as_str());
                assert!(
                    twin.is_none(),
                    "d{dev} op{}: two live files share a scene id",
                    self.op
                );
            }
        }
        let driver = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined device checks");
        let tree = driver.project().binder_tree().unwrap();
        let research: BTreeMap<String, String> = driver
            .project()
            .shared()
            .research_list()
            .expect("research lists")
            .items
            .into_iter()
            .filter_map(|item| item.id.clone().map(|id| (id, item.path)))
            .collect();
        for (path, bytes) in after {
            match ident_of(path, bytes) {
                IdentOf::Id(found) => {
                    let id = found.as_str();
                    let is_folder = path.rsplit('/').next().unwrap_or(path) == "_folder.yaml";
                    if is_folder {
                        let dir = path.rfind('/').map_or("", |i| &path[..i]);
                        let node = folder_at(&tree, dir);
                        assert!(
                            node.is_some_and(|node| node.id == id),
                            "d{dev} op{}: a folder file's id is its folder's",
                            self.op
                        );
                    } else {
                        let node = binder_find(&tree, id);
                        assert!(
                            node.is_some_and(|node| node.path == *path)
                                || research.get(id).is_some_and(|at| at == path),
                            "d{dev} op{}: a scene's id is the store's at its path",
                            self.op
                        );
                    }
                }
                IdentOf::NoId => {
                    let state = driver.engine().state();
                    let entry_held = opaque_set(state, &self.keys)
                        .get(path)
                        .is_some_and(|set| set.contains(&B3::of(bytes)));
                    let received = self.remote_files().values().any(|remote| remote == bytes);
                    assert!(
                        self.locked[dev].contains(path) || entry_held || received,
                        "d{dev} op{}: an id-less file is held or received",
                        self.op
                    );
                }
                IdentOf::Unparseable { .. } => {
                    let broken = std::str::from_utf8(bytes).is_err()
                        || !bytes.starts_with(b"---")
                        || self.locked[dev].contains(path);
                    let kept = id_line(path, bytes).is_some_and(|id| {
                        driver
                            .project()
                            .doc_read(&id)
                            .is_ok_and(|read| read.body.as_bytes() != bytes)
                    });
                    assert!(
                        broken || kept,
                        "d{dev} op{}: an unparseable file is broken, locked, or kept",
                        self.op
                    );
                }
                IdentOf::Out => {
                    assert!(
                        !in_scope(path),
                        "d{dev} op{}: Out exactly outside the scope",
                        self.op
                    );
                }
            }
        }
        let batch_paths: BTreeSet<String> = self.devs[dev]
            .log
            .borrow()
            .batches
            .iter()
            .filter(|batch| batch.op == self.op)
            .flat_map(|batch| {
                batch
                    .view
                    .writes
                    .iter()
                    .map(|(path, _, _)| path.clone())
                    .chain(batch.view.renames.iter().map(|(_, to)| to.clone()))
                    .chain(batch.view.renames.iter().map(|(from, _)| from.clone()))
            })
            .collect();
        for (path, before) in &self.prior_live[dev] {
            let Some(later) = after.get(path) else {
                continue;
            };
            if let (Some(was), Some(is)) = (id_line(path, before), id_line(path, later)) {
                if was == is {
                    continue;
                }
                let covered = batch_paths.contains(path)
                    || self
                        .acts
                        .iter()
                        .any(|act| act.op == self.op && act.dev == dev && act.path == *path)
                    || self
                        .adoptions
                        .iter()
                        .any(|seen| seen.op == self.op && seen.dev == dev && seen.path == *path);
                assert!(
                    covered,
                    "d{dev} op{}: a scene id changed with no act, adoption, or batch ({})",
                    self.op,
                    redact(path),
                );
            }
        }
        let renames: Vec<(String, String)> = self.devs[dev]
            .log
            .borrow()
            .batches
            .iter()
            .filter(|batch| batch.op == self.op)
            .flat_map(|batch| batch.view.renames.iter().cloned())
            .collect();
        for (from, to) in &renames {
            let (Some(before), Some(later)) = (self.prior_live[dev].get(from), after.get(to))
            else {
                continue;
            };
            if let (Some(was), Some(is)) = (id_line(from, before), id_line(to, later)) {
                if was == is {
                    continue;
                }
                let covered = self.acts.iter().any(|act| {
                    act.op == self.op && act.dev == dev && (act.path == *from || act.path == *to)
                }) || self.adoptions.iter().any(|seen| {
                    seen.op == self.op
                        && seen.dev == dev
                        && (seen.path == *from || seen.path == *to)
                });
                assert!(
                    covered,
                    "d{dev} op{}: a re-ID at a rename target with no act or adoption ({})",
                    self.op,
                    redact(to),
                );
            }
        }
        let state = driver.engine().state();
        let held = opaque_set(state, &self.keys);
        let touched: BTreeSet<String> = self.devs[dev]
            .log
            .borrow()
            .batches
            .iter()
            .filter(|batch| batch.op == self.op)
            .flat_map(|batch| {
                batch
                    .view
                    .writes
                    .iter()
                    .map(|(path, _, _)| path.clone())
                    .chain(batch.view.renames.iter().map(|(_, to)| to.clone()))
                    .chain(batch.view.renames.iter().map(|(from, _)| from.clone()))
            })
            .collect();
        for (path, hashes) in &held {
            let Some(bytes) = after.get(path) else {
                continue;
            };
            if !hashes.contains(&B3::of(bytes)) {
                continue;
            }
            if id_line(path, bytes).is_none() {
                if matches!(ident_of(path, bytes), IdentOf::NoId) {
                    self.opaque_examined += 1;
                }
                continue;
            }
            let was_none = self.prior_live[dev]
                .get(path)
                .is_none_or(|before| id_line(path, before).is_none());
            if !was_none {
                continue;
            }
            let covered = touched.contains(path)
                || self
                    .acts
                    .iter()
                    .any(|act| act.op == self.op && act.dev == dev && act.path == *path);
            assert!(
                covered,
                "d{dev} op{}: no device adopts an opaque file it received ({})",
                self.op,
                redact(path),
            );
        }
    }

    pub(super) fn check_origins(&self, top: Top) {
        for act in &self.acts {
            if act.op != self.op || !act.kalem || act.folder {
                continue;
            }
            if let Top::HookDead { dev } = top
                && act.dev == dev as usize % 3
            {
                continue;
            }
            if let Top::ClosedCopy { dev, .. } = top
                && act.dev == dev as usize % 3
            {
                continue;
            }
            let drains = self.op_drains(act.dev);
            if act.deleted {
                assert!(
                    drains.iter().any(|(_, by)| *by == Origin::Kalem),
                    "d{} op{}: the delete reaches the engine as Kalem",
                    act.dev,
                    self.op
                );
            } else {
                assert!(
                    drains
                        .iter()
                        .any(|(changed, by)| changed == &act.path && *by == Origin::Kalem),
                    "d{} op{}: the command reaches the engine as Kalem",
                    act.dev,
                    self.op
                );
            }
        }
        if let Top::ExtStrip { dev, file } = top {
            let dev = dev as usize % 3;
            if self.devs[dev].joined
                && let Some(path) = self.pool_path(dev, file)
                && self
                    .acts
                    .iter()
                    .any(|act| act.op == self.op && act.dev == dev && act.path == path)
            {
                let drains = self.op_drains(dev);
                assert!(
                    drains
                        .iter()
                        .any(|(changed, by)| changed == &path && *by == Origin::Other),
                    "d{dev} op{}: the strip reaches the engine as Other",
                    self.op
                );
                let made_first = self.acts.iter().any(|act| {
                    act.op == self.op
                        && act.dev == dev
                        && act.path == path
                        && act.kalem
                        && act.created
                });
                let first_other = drains
                    .iter()
                    .position(|(changed, by)| changed == &path && *by == Origin::Other)
                    .expect("the strip drains as Other");
                assert!(
                    drains.iter().enumerate().all(|(i, (changed, by))| {
                        changed != &path || *by != Origin::Kalem || i < first_other
                    }),
                    "d{dev} op{}: nothing after the strip drains as Kalem",
                    self.op
                );
                if !made_first {
                    assert!(
                        drains
                            .iter()
                            .all(|(changed, by)| { changed != &path || *by != Origin::Kalem }),
                        "d{dev} op{}: the strip never drains as Kalem",
                        self.op
                    );
                }
            }
        }
        for (op, dev, path, changed) in &self.ext_writes {
            if *op != self.op || !changed || path.starts_with(".kalem/") {
                continue;
            }
            let drains = self.op_drains(*dev);
            assert!(
                drains
                    .iter()
                    .any(|(changed, by)| changed == path && *by == Origin::Other),
                "d{dev} op{}: the external write reaches the engine as Other ({})",
                self.op,
                redact(path),
            );
        }
        let opened = matches!(
            top,
            Top::Reopen { .. } | Top::ClosedCopy { .. } | Top::JoinB | Top::JoinC
        );
        for seen in &self.adoptions {
            if seen.op != self.op {
                continue;
            }
            if opened {
                continue;
            }
            let drains = self.op_drains(seen.dev);
            assert!(
                drains
                    .iter()
                    .any(|(changed, by)| changed == &seen.path && *by == Origin::Other),
                "d{} op{}: reconcile's restore reaches the engine as Other",
                seen.dev,
                self.op
            );
        }
    }

    pub(super) fn check_forced_acted(&self, top: Top) {
        if !FORCED.iter().any(|(_, want)| *want == top) {
            return;
        }
        let op = self.op;
        let dev_of = |dev: u8| dev as usize % 3;
        match top {
            Top::JoinB => {
                assert!(
                    self.devs[1].joined_at == Some(op),
                    "op{op}: the forced join ran"
                );
            }
            Top::JoinC => {
                assert!(
                    self.devs[2].joined_at == Some(op),
                    "op{op}: the forced join ran"
                );
            }
            Top::Reopen { dev } => {
                let dev = dev_of(dev);
                assert!(
                    self.crashes
                        .iter()
                        .any(|seen| seen.op == op && seen.dev == dev),
                    "d{dev} op{op}: the forced reopen ran"
                );
            }
            Top::HookDead { dev } => {
                let dev = dev_of(dev);
                assert!(
                    self.faults
                        .iter()
                        .any(|(at, name, _)| *at == op && name == "hookdead")
                        && self
                            .acts
                            .iter()
                            .any(|act| act.op == op && act.dev == dev && act.kalem),
                    "d{dev} op{op}: the forced hook death ran"
                );
            }
            Top::ExtLock { dev } => {
                let dev = dev_of(dev);
                if !self.devs[dev].joined {
                    return;
                }
                let rel = format!("{}/locked.md", self.lock_folder_path(dev));
                assert!(
                    self.locked_done && self.locked[dev].contains(&rel),
                    "d{dev} op{op}: the forced lock stands"
                );
            }
            Top::ExtUnlock { dev } => {
                let dev = dev_of(dev);
                if !self.devs[dev].joined || !self.locked_done {
                    return;
                }
                let rel = format!("{}/locked.md", self.lock_folder_path(dev));
                assert!(
                    self.unlocked
                        && self
                            .adoptions
                            .iter()
                            .any(|seen| { seen.op == op && seen.dev == dev && seen.path == rel }),
                    "d{dev} op{op}: the forced unlock adopted"
                );
            }
            Top::ExtRevisions { dev } => {
                let dev = dev_of(dev);
                assert!(
                    self.revisions
                        .iter()
                        .any(|(at, writer, _)| *at == op && *writer == dev),
                    "d{dev} op{op}: the forced revisions file stands"
                );
            }
            Top::Write { dev, .. }
            | Top::Create { dev, .. }
            | Top::Move { dev, .. }
            | Top::MoveFolder { dev, .. }
            | Top::RenameFile { dev, .. }
            | Top::Trash { dev, .. }
            | Top::Restore { dev, .. }
            | Top::DeleteGood { dev, .. }
            | Top::ExtIdless { dev, .. }
            | Top::ExtStrip { dev, .. }
            | Top::ExtCopyScene { dev, .. }
            | Top::ExtEditId { dev, .. }
            | Top::ExtTemplates { dev, .. }
            | Top::ExtMdToTxt { dev, .. }
            | Top::ExtBreak { dev, .. }
            | Top::ExtNonUtf8 { dev, .. }
            | Top::ExtNewDir { dev, .. }
            | Top::ClosedCopy { dev, .. } => {
                let dev = dev_of(dev);
                if !self.devs[dev].joined {
                    return;
                }
                assert!(
                    self.acts.iter().any(|act| act.op == op && act.dev == dev),
                    "d{dev} op{op}: the forced {} acted",
                    top.name(),
                );
            }
        }
    }

    pub(super) fn check_floor(&self) {
        assert!(
            self.opaque_examined > 0,
            "seed {}: the opaque id-less arm ran on real input",
            self.seed
        );
        assert!(
            self.answers
                .iter()
                .all(|answer| answer.ask != AskKind::Bulk),
            "seed {}: no bulk ask was answered",
            self.seed
        );
        self.check_lock_story();
    }

    pub(super) fn check_lock_story(&self) {
        assert!(
            self.locked_done && self.unlocked,
            "seed {}: the lock ran and unlocked",
            self.seed
        );
        let original = self.locked_bytes.as_ref().expect("the lock wrote bytes");
        assert!(
            id_line("locked.md", original).is_none(),
            "seed {}: the locked file starts id-less",
            self.seed
        );
        let holder = 1;
        let dir = self.lock_folder_path(holder);
        let rel = format!("{dir}/locked.md");
        let placed = format!("{dir}/locked-2.md");
        assert!(
            !self.devs[holder].log.borrow().batches.iter().any(|batch| {
                batch
                    .view
                    .renames
                    .iter()
                    .any(|(from, to)| from == &rel && to == &placed)
            }),
            "seed {}: the holder kept locked.md through the adoption",
            self.seed
        );
        assert!(
            !self.devs[holder].root.join(&placed).exists(),
            "seed {}: no locked-2.md stands on the holder",
            self.seed
        );
        assert!(
            self.devs[holder].root.join(&rel).exists(),
            "seed {}: the holder's locked.md kept its name",
            self.seed
        );
        let holder_final = std::fs::read(self.devs[holder].root.join(&rel)).unwrap();
        let id = id_line(&rel, &holder_final).expect("the holder adopted");
        assert_eq!(
            frontmatter::insert_id(original, &id),
            holder_final,
            "seed {}: the holder adopted exactly once",
            self.seed
        );
        assert!(
            self.adoptions.iter().any(|seen| {
                seen.dev == holder && seen.path == rel && seen.before == B3::of(original)
            }),
            "seed {}: the adoptions projection carries the unlock adoption",
            self.seed
        );
        for dev in [0, 2] {
            let here = format!("{}/locked.md", self.lock_folder_path(dev));
            assert_eq!(here, rel, "seed {}: the lock folder never moves", self.seed);
            let log = self.devs[dev].log.borrow();
            let received = log
                .batches
                .iter()
                .filter(|batch| {
                    batch
                        .view
                        .writes
                        .iter()
                        .any(|(path, written, _)| path == &rel && written == original)
                })
                .map(|batch| batch.op)
                .min();
            let received = received.expect("the receiver got the file id-less");
            assert!(
                received < 56,
                "seed {}: d{dev} received the file before the receiver's reopen (op {received})",
                self.seed
            );
            assert!(
                !self
                    .adoptions
                    .iter()
                    .any(|seen| { seen.dev == dev && (seen.path == rel || seen.path == placed) }),
                "seed {}: d{dev} never adopted the received file",
                self.seed
            );
            assert!(
                log.batches.iter().any(|batch| {
                    batch
                        .view
                        .writes
                        .iter()
                        .any(|(path, written, _)| path == &rel && written == &holder_final)
                }),
                "seed {}: d{dev} took the id from the holder's push",
                self.seed
            );
            drop(log);
            assert!(
                !self.devs[dev].root.join(&placed).exists(),
                "seed {}: no locked-2.md stands on d{dev}",
                self.seed
            );
            let ended = std::fs::read(self.devs[dev].root.join(&rel)).unwrap();
            assert_eq!(
                ended, holder_final,
                "seed {}: d{dev} ends on the holder's bytes",
                self.seed
            );
            for snaps in &self.ident_snaps {
                for path in [&rel, &placed] {
                    if let Some(got) = snaps[dev].get(path) {
                        assert_eq!(
                            got, &id,
                            "seed {}: d{dev} never carried another id",
                            self.seed
                        );
                    }
                }
            }
        }
        for snaps in &self.ident_snaps {
            for path in [&rel, &placed] {
                if let Some(got) = snaps[holder].get(path) {
                    assert_eq!(
                        got, &id,
                        "seed {}: the holder never carried another id",
                        self.seed
                    );
                }
            }
        }
    }

    pub(super) fn check_one_put(&self, dev: usize, key: &str) {
        let log = self.remote_log.borrow();
        let puts: Vec<&PutRecord> = log
            .puts
            .iter()
            .filter(|put| put.op == self.op && put.stored)
            .collect();
        let scene_puts = puts.iter().filter(|put| put.key == key).count();
        assert!(
            scene_puts == 1,
            "d{dev} op{}: a move costs one PUT of the scene, not {scene_puts}",
            self.op
        );
        for put in &puts {
            if put.key == key {
                continue;
            }
            let body = self.open_stored(&put.key, &put.bytes);
            let scene = body.as_ref().is_some_and(|(path, _)| {
                (path.ends_with(".md") || path.ends_with(".markdown"))
                    && !path.starts_with(".kalem/")
            });
            assert!(
                !scene,
                "d{dev} op{}: a move uploads no other scene",
                self.op
            );
        }
    }

    pub(super) fn open_stored(&self, key: &str, bytes: &[u8]) -> Option<(String, Vec<u8>)> {
        let parsed = kalem_sync_engine::model::Key::parse(key).expect("a put key parses");
        match open(&self.keys, &parsed, bytes).expect("own writes open") {
            Opened::File(file) => Some((file.meta.path.clone(), file.content.to_vec())),
            Opened::Tomb(_) => None,
        }
    }

    pub(super) fn check_revisions_end(&self) {
        for other in 0..3 {
            if !self.devs[other].joined {
                continue;
            }
            let joined_at = self.devs[other]
                .joined_at
                .expect("joined devices record when");
            let mut ops: Vec<(usize, usize, &String)> = self
                .revisions
                .iter()
                .filter(|(_, dev, _)| *dev != other)
                .map(|(op, dev, rel)| (*op, *dev, rel))
                .collect();
            ops.sort();
            let mut at: Vec<usize> = {
                let events = self.devs[other]
                    .events
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                events
                    .events
                    .iter()
                    .filter(|(_, kind)| *kind == EvKind::Revisions)
                    .map(|(at, _)| *at)
                    .collect()
            };
            at.sort();
            let (pre, post): (Vec<_>, Vec<_>) =
                ops.into_iter().partition(|(op, _, _)| *op < joined_at);
            if !pre.is_empty() {
                let found = at.iter().position(|e| *e >= joined_at);
                assert!(
                    found.is_some(),
                    "seed {} d{other}: the join emits Revisions",
                    self.seed
                );
                at.remove(found.unwrap());
            }
            for (op, dev, rel) in &post {
                let found = at.iter().position(|e| *e >= *op);
                if found.is_none() {
                    let log = self.remote_log.borrow();
                    let pushed = log
                        .puts
                        .iter()
                        .filter(|put| put.stored)
                        .filter_map(|put| {
                            self.open_stored(&put.key, &put.bytes)
                                .filter(|(path, _)| path == *rel)
                                .map(|_| (put.dev, put.op))
                        })
                        .collect::<Vec<_>>();
                    let landed = self.live(other).contains_key(*rel);
                    eprintln!(
                        "DBG revisions seed {} op{op} d{dev}->{other} {}: pushed={pushed:?} landed={landed}",
                        self.seed,
                        redact(rel),
                    );
                }
                assert!(
                    found.is_some(),
                    "seed {} d{other}: the applied revisions file emits Revisions",
                    self.seed
                );
                at.remove(found.unwrap());
            }
        }
    }

    pub(super) fn refresh_pool(&mut self) {
        for dev in 0..3 {
            if !self.devs[dev].joined {
                continue;
            }
            let tree = self.devs[dev]
                .driver
                .as_ref()
                .expect("a joined device refreshes")
                .project()
                .binder_tree()
                .unwrap();
            for file in 0..POOL as usize {
                let Some(wanted) = self.pool[dev][file].clone() else {
                    continue;
                };
                if let Some(node) = binder_find(&tree, &wanted) {
                    self.pool_at[dev][file] = Some(node.path.clone());
                    continue;
                }
                let stain = self.pool_at[dev][file].clone();
                let mut found = None;
                if let Some(path) = stain {
                    let mut stack = vec![&tree.manuscript];
                    stack.extend(tree.trash.iter());
                    while let Some(node) = stack.pop() {
                        if node.path == path {
                            found = Some(node.id.clone());
                            break;
                        }
                        stack.extend(node.children.iter());
                    }
                }
                self.pool[dev][file] = found;
            }
        }
    }

    pub(super) fn apply_one(&mut self, top: Top, index: usize) {
        self.op = index;
        self.prior_live = vec![self.live(0), self.live(1), self.live(2)];
        let moved = self.apply_effect(top);
        if matches!(top, Top::HookDead { .. }) {
            self.faults_mut().push((index, "hookdead".to_owned(), None));
        }
        self.settle(3, 60, 65_000);
        self.refresh_pool();
        let after = [self.live(0), self.live(1), self.live(2)];
        self.snapshot();
        for (dev, after_dev) in after.iter().enumerate() {
            if !self.devs[dev].joined {
                continue;
            }
            self.detect_adoptions(dev, after_dev);
            self.update_deferrals(dev);
            self.check_device(dev, after_dev);
        }
        self.check_origins(top);
        self.check_forced_acted(top);
        if let Top::HookDead { dev } = top {
            let dev = dev as usize % 3;
            if self.devs[dev].joined {
                let dead = self.devs[dev]
                    .log
                    .borrow()
                    .drains
                    .iter()
                    .any(|drain| drain.op == self.op && drain.hook_dead);
                assert!(dead, "d{dev} op{}: the engine sees HookDead", self.op);
            }
        }
        let dev_of = |dev: u8| dev as usize % 3;
        match top {
            Top::Move { dev, .. } | Top::Trash { dev, .. } | Top::Restore { dev, .. } => {
                if let Some(key) = moved {
                    self.check_one_put(dev_of(dev), &key);
                }
            }
            Top::DeleteGood { .. } => {
                for act in self.acts.iter().filter(|act| act.deleted) {
                    if act.op != self.op {
                        continue;
                    }
                    for dev in 0..3 {
                        if !self.devs[dev].joined {
                            continue;
                        }
                        assert!(
                            !self.devs[dev].root.join(&act.path).exists(),
                            "seed {} op{}: the deleted path is gone on d{dev}",
                            self.seed,
                            self.op
                        );
                    }
                }
            }
            _ => {}
        }
        self.trace_op(top);
        self.op = index + 1;
    }

    pub(super) fn faults_mut(&mut self) -> &mut Vec<(usize, String, Option<String>)> {
        &mut self.faults
    }

    pub(super) fn trace_op(&mut self, top: Top) {
        let log = self.remote_log.borrow();
        let mut counts = String::new();
        for dev in 0..3 {
            let local = self.devs[dev].log.borrow();
            counts.push_str(&format!(
                " d{dev}:p{}s{}b{}",
                log.puts.iter().filter(|put| put.dev == dev).count(),
                local.scans.len(),
                local.batches.len()
            ));
        }
        self.trace.push(format!(
            "{} {} t{} puts{}{}",
            self.op,
            top.name(),
            self.now,
            log.puts.len(),
            counts
        ));
    }

    pub(super) fn any_failed_park(&self) -> bool {
        self.devs.iter().any(|dev| {
            dev.joined
                && dev
                    .driver
                    .as_ref()
                    .is_some_and(|driver| driver.engine().has_failed_park())
        })
    }

    pub(super) fn quiesce(&mut self) -> bool {
        let total_scans: usize = self
            .devs
            .iter()
            .map(|dev| dev.log.borrow().scans.len())
            .sum();
        self.quiesce_at = Some((total_scans, self.now));
        for dev in 0..3 {
            self.quiesce_scans[dev] = self.devs[dev].log.borrow().scans.len();
        }
        for dev in 0..3 {
            if !self.devs[dev].joined {
                continue;
            }
            let now = self.now;
            let Some(driver) = self.devs[dev].driver.as_mut() else {
                continue;
            };
            driver
                .engine_mut()
                .event(Millis::from_u64(now), Event::Hint(Hint::Retry));
            let version = format!("1.0.{}", self.op + 1);
            driver
                .engine_mut()
                .event(Millis::from_u64(now), Event::AppUpdated { version });
            self.updates.push((self.op, dev));
        }
        for _ in 0..8 {
            self.settle(1, 3, 0);
            if !self.answer_standing() {
                break;
            }
        }
        let mut quiet = 0;
        let mut floor = 11;
        for pass in 0..50 {
            let puts = self.remote_log.borrow().puts.len();
            let reqs = self.remote_log.borrow().reqs.len();
            let scans: Vec<usize> = self
                .devs
                .iter()
                .map(|dev| dev.log.borrow().scans.len())
                .collect();
            let batch_counts: Vec<usize> = self
                .devs
                .iter()
                .map(|dev| dev.log.borrow().batches.len())
                .collect();
            self.now += 61_000;
            self.settle(1, 4, 0);
            self.answer_standing();
            let mut loud = false;
            {
                let log = self.remote_log.borrow();
                if log.puts.len() != puts {
                    loud = true;
                }
                if log.reqs[reqs..]
                    .iter()
                    .any(|req| !matches!(req.lane, Lane::Writes) && req.key.is_some())
                {
                    loud = true;
                }
            }
            for dev in 0..3 {
                if !self.devs[dev].joined {
                    continue;
                }
                let local = self.devs[dev].log.borrow();
                if self.dialect == Dialect::Hosted && local.scans.len() != scans[dev] {
                    loud = true;
                }
                for batch in local.batches[batch_counts[dev]..].iter() {
                    if !batch.view.writes.is_empty()
                        || !batch.view.renames.is_empty()
                        || !batch.view.removes.is_empty()
                    {
                        loud = true;
                    }
                }
            }
            if loud {
                quiet = 0;
            } else {
                quiet += 1;
            }
            if pass == 11 && self.any_failed_park() {
                floor = 21;
            }
            if pass >= floor && quiet >= 3 {
                self.snapshot();
                return true;
            }
        }
        self.snapshot();
        false
    }

    pub(super) fn copy_markers(&self, dev: usize) -> BTreeSet<Marker> {
        let mut out = BTreeSet::new();
        let dir = self.devs[dev].root.join(".kalem/conflicts");
        let mut stack = vec![dir];
        while let Some(top) = stack.pop() {
            for entry in std::fs::read_dir(&top).into_iter().flatten().flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    stack.push(path);
                    continue;
                }
                if path.extension().is_some_and(|ext| ext == "json") {
                    continue;
                }
                if let Ok(bytes) = std::fs::read(&path) {
                    out.extend(markers_of(&bytes));
                }
            }
        }
        out
    }

    pub(super) fn kept_markers(&self, dev: usize) -> BTreeSet<Marker> {
        let mut out = BTreeSet::new();
        let dir = self.devs[dev].root.join(".kalem/kept");
        let mut stack = vec![dir];
        while let Some(top) = stack.pop() {
            for entry in std::fs::read_dir(&top).into_iter().flatten().flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    if path.file_name().is_some_and(|name| name == "stash") {
                        continue;
                    }
                    stack.push(path);
                    continue;
                }
                if let Ok(bytes) = std::fs::read(&path) {
                    out.extend(markers_of(&bytes));
                }
            }
        }
        out
    }

    pub(super) fn checkpoint_markers(&self, dev: usize) -> BTreeSet<Marker> {
        let mut out = BTreeSet::new();
        let status = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined device reports")
            .project()
            .history_status()
            .expect("history answers");
        let Some(git_dir) = status.git_dir else {
            panic!("d{dev}: history is on, so the store answers");
        };
        let repo = git2::Repository::open(&git_dir).expect("the history store opens");
        let mut walk = repo.revwalk().expect("history walks");
        walk.push_head().ok();
        for id in walk.flatten() {
            let Ok(commit) = repo.find_commit(id) else {
                continue;
            };
            let Ok(tree) = commit.tree() else {
                continue;
            };
            let _ = tree.walk(git2::TreeWalkMode::PreOrder, |_, entry| {
                if let Some(git2::ObjectType::Blob) = entry.kind()
                    && let Ok(object) = entry.to_object(&repo)
                    && let Some(blob) = object.as_blob()
                {
                    out.extend(markers_of(blob.content()));
                }
                git2::TreeWalkResult::Ok
            });
        }
        out
    }

    pub(super) fn stash_count(&self, dev: usize) -> usize {
        std::fs::read_dir(self.devs[dev].root.join(".kalem/kept/stash"))
            .into_iter()
            .flatten()
            .flatten()
            .count()
    }

    pub(super) fn snapshot_bytes(root: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    stack.push(path);
                    continue;
                }
                let Ok(rel) = path.strip_prefix(root) else {
                    continue;
                };
                let Some(rel) = rel.to_str() else { continue };
                if let Ok(bytes) = std::fs::read(&path) {
                    out.insert(rel.replace('\\', "/"), bytes);
                }
            }
        }
        out
    }

    pub(super) fn put_info(&self, put: &PutRecord) -> PutInfo {
        let parsed = kalem_sync_engine::model::Key::parse(&put.key).expect("a put key parses");
        let mut info = PutInfo {
            dev: put.dev,
            op: put.op,
            key: put.key.clone(),
            markers: BTreeSet::new(),
            stored: put.stored,
            lost: false,
            sealed_len: put.bytes.len(),
            sealed_hash: B3::of(&put.bytes),
            ..PutInfo::default()
        };
        if put.key.starts_with("b/") {
            panic!("tier 2 makes no blob PUTs");
        }
        match open(&self.keys, &parsed, &put.bytes).expect("own writes open") {
            Opened::File(file) => {
                info.path = file.meta.path.clone();
                info.stamp_c = file.meta.stamp.counter;
                info.stamp_d = file.meta.stamp.device.as_str().to_owned();
                info.base = file
                    .meta
                    .base
                    .as_ref()
                    .map(|stamp| (stamp.counter, stamp.device.as_str().to_owned()));
                info.blake3 = Some(file.meta.blake3);
                info.ident = file.meta.ident.as_ref().map(|id| id.as_str().to_owned());
                info.id_line = id_line(&file.meta.path, &file.content).map(|id| id.to_owned());
                info.markers = markers_of(&file.content);
            }
            Opened::Tomb(tomb) => {
                info.path = tomb.path.clone();
                info.stamp_c = tomb.stamp.counter;
                info.stamp_d = tomb.stamp.device.as_str().to_owned();
                info.base = tomb
                    .base
                    .as_ref()
                    .map(|stamp| (stamp.counter, stamp.device.as_str().to_owned()));
                info.ident = tomb.ident.as_ref().map(|id| id.as_str().to_owned());
                info.tomb = true;
            }
        }
        info
    }

    pub(super) fn batch_seen(&self, dev: usize, record: &BatchRecord) -> BatchSeen {
        let mut sources = BTreeMap::new();
        for (from, _) in &record.view.renames {
            if let Some(Some(bytes)) = record.before.get(from) {
                sources.insert(
                    from.clone(),
                    (B3::of(bytes), id_line(from, bytes).map(|id| id.to_owned())),
                );
            }
        }
        let mut seen = BatchSeen {
            op: record.op,
            dev,
            at: record.at,
            copies: Vec::new(),
            renames: Vec::new(),
            failed_renames: Vec::new(),
            removes: Vec::new(),
            paired_removes: record.paired_removes.clone(),
            writes: Vec::new(),
            order: Vec::new(),
            entries: record.entries.clone(),
            keys_at: record.keys_at.clone(),
            stamps: record.stamps.clone(),
            sources,
            stales: 0,
            copied: Vec::new(),
            dropped: Vec::new(),
            eol_forms: Default::default(),
            id_swaps: Vec::new(),
        };
        let mut copies = record.view.copies.iter();
        let mut renames = record.view.renames.iter();
        let mut removes = record.view.removes.iter();
        let mut writes = record.view.writes.iter();
        for (step, outcome) in record.view.order.iter().zip(record.outcomes.iter()) {
            match step {
                'C' => {
                    let (original, bytes) = copies.next().expect("a copy views");
                    seen.copies.push((original.clone(), markers_of(bytes)));
                    seen.copied.push(B3::of(bytes));
                    seen.order.push('C');
                }
                'R' => {
                    let (from, to) = renames.next().expect("a rename views");
                    seen.renames.push((from.clone(), to.clone()));
                    if matches!(outcome, Outcome::Failed(_))
                        && let Some(owners) = record.keys_at.get(from)
                    {
                        for owner in owners {
                            seen.failed_renames
                                .push((from.clone(), to.clone(), owner.clone()));
                        }
                    }
                    seen.order.push('R');
                }
                'D' => {
                    let (path, _expect, proof) = removes.next().expect("a remove views");
                    let (markers, id) = record
                        .before
                        .get(path)
                        .and_then(|before| before.as_ref())
                        .map(|bytes| {
                            (
                                markers_of(bytes),
                                id_line(path, bytes).map(|id| id.to_owned()),
                            )
                        })
                        .unwrap_or_default();
                    seen.removes
                        .push((path.clone(), markers, id, proof.clone()));
                    seen.order.push('D');
                }
                'W' => {
                    let (path, bytes, _expect) = writes.next().expect("a write views");
                    let id = id_line(path, bytes).map(|id| id.to_owned());
                    seen.writes.push((path.clone(), B3::of(bytes), id));
                    seen.order.push('W');
                }
                _ => panic!("an apply op views"),
            }
            if matches!(outcome, Outcome::Stale(_)) {
                seen.stales += 1;
            }
        }
        let mut copies = record.view.copies.iter();
        let mut renames = record.view.renames.iter();
        let mut removes = record.view.removes.iter();
        let mut writes = record.view.writes.iter();
        for (step, outcome) in record.view.order.iter().zip(record.outcomes.iter()) {
            if !matches!(outcome, Outcome::Done(_)) {
                match step {
                    'C' => {
                        copies.next();
                    }
                    'R' => {
                        renames.next();
                    }
                    'D' => {
                        removes.next();
                    }
                    _ => {
                        writes.next();
                    }
                }
                continue;
            }
            match step {
                'D' => {
                    let (path, expect, _) = removes.next().expect("a remove views");
                    let (markers, id) = record
                        .before
                        .get(path)
                        .and_then(|before| before.as_ref())
                        .map(|bytes| {
                            (
                                markers_of(bytes),
                                id_line(path, bytes).map(|id| id.to_owned()),
                            )
                        })
                        .unwrap_or_default();
                    seen.dropped.push((path.clone(), *expect, markers, id));
                }
                'W' => {
                    let (path, bytes, expect) = writes.next().expect("a write views");
                    let Some(want) = expect else {
                        continue;
                    };
                    let before = record.before.get(path).and_then(|before| before.as_ref());
                    let (markers, id) = before
                        .map(|bytes| {
                            (
                                markers_of(bytes),
                                id_line(path, bytes).map(|id| id.to_owned()),
                            )
                        })
                        .unwrap_or_default();
                    seen.dropped.push((path.clone(), *want, markers, id));
                    if let Some(before) = before
                        && B3::of(before) == *want
                        && let Some((from, to)) = Self::id_value_swap(path, before, bytes)
                    {
                        seen.id_swaps.push((path.clone(), from, to));
                    }
                }
                'C' => {
                    copies.next();
                }
                _ => {
                    renames.next();
                }
            }
        }
        seen
    }

    pub(super) fn gather(&self, converged: bool) -> Summary {
        let log = self.remote_log.borrow();
        let mut puts = Vec::new();
        for put in log.puts.iter() {
            puts.push(self.put_info(put));
        }
        let mut versions = Vec::new();
        for (seq, put) in log.puts.iter().filter(|put| put.stored).enumerate() {
            let info = self.put_info(put);
            versions.push(LogVersion {
                seq,
                key: info.key.clone(),
                path: info.path.clone(),
                stamp_c: info.stamp_c,
                stamp_d: info.stamp_d.clone(),
                base: info.base.clone(),
                ident: info.ident.clone(),
                markers: info.markers.clone(),
                tomb: info.tomb,
                dev: put.dev as u8,
                op: put.op,
                at: put.at,
                blake3: info.blake3,
                eol_forms: None,
            });
        }
        let remote_files = self.remote_files();
        let mut remote = BTreeMap::new();
        for (path, bytes) in remote_files {
            let key = versions
                .iter()
                .rev()
                .find(|version| !version.tomb && version.path == path)
                .map(|version| version.key.clone())
                .unwrap_or_default();
            remote.insert(path, (key, bytes));
        }
        let mut live = Vec::new();
        let mut entries = Vec::new();
        let mut pending = Vec::new();
        let mut parked = Vec::new();
        let mut applying = Vec::new();
        let mut applying_keys = Vec::new();
        let mut pause = Vec::new();
        let mut stashes = Vec::new();
        let mut copies = Vec::new();
        let mut kept = Vec::new();
        let mut checkpoints = Vec::new();
        let mut locked = Vec::new();
        let mut key_notices = Vec::new();
        let mut joined = Vec::new();
        let mut first_sync = Vec::new();
        let mut insensitive = Vec::new();
        for dev in 0..3 {
            if !self.devs[dev].joined {
                live.push(BTreeMap::new());
                entries.push(BTreeMap::new());
                pending.push(BTreeMap::new());
                parked.push(BTreeSet::new());
                applying.push(0);
                applying_keys.push(BTreeSet::new());
                pause.push(None);
                stashes.push(0);
                copies.push(BTreeSet::new());
                kept.push(BTreeSet::new());
                checkpoints.push(BTreeSet::new());
                locked.push(BTreeSet::new());
                key_notices.push(Vec::new());
                joined.push(false);
                first_sync.push(false);
                insensitive.push(false);
                continue;
            }
            live.push(self.live(dev));
            let state = self.devs[dev]
                .driver
                .as_ref()
                .expect("a joined device gathers")
                .engine()
                .state();
            entries.push(
                state
                    .entries
                    .iter()
                    .map(|(key, entry)| {
                        (
                            key.as_str().to_owned(),
                            EntryInfo {
                                path: entry.path.clone(),
                                stamp_c: entry.stamp.counter,
                                stamp_d: entry.stamp.device.as_str().to_owned(),
                                live: match entry.base {
                                    Base::Live { blake3, .. } => Some(blake3),
                                    Base::Tomb => None,
                                },
                                ident: entry.ident.as_ref().map(|id| id.as_str().to_owned()),
                            },
                        )
                    })
                    .collect(),
            );
            pending.push(
                state
                    .pending
                    .iter()
                    .map(|(key, row)| {
                        let hold = match &row.hold {
                            None => None,
                            Some(PendingHold::NeedsUpdate { .. }) => Some("needsupdate".to_owned()),
                            Some(PendingHold::Unopenable) => Some("unopenable".to_owned()),
                            Some(PendingHold::Frozen) => Some("frozen".to_owned()),
                            Some(PendingHold::Unparseable) => Some("unparseable".to_owned()),
                        };
                        (key.as_str().to_owned(), hold)
                    })
                    .collect(),
            );
            parked.push(
                state
                    .parked
                    .keys()
                    .map(|(key, lane)| {
                        (
                            key.as_str().to_owned(),
                            match lane {
                                Lane::Reads => "reads".to_owned(),
                                Lane::Writes => "writes".to_owned(),
                            },
                        )
                    })
                    .collect(),
            );
            applying.push(state.applying.len());
            applying_keys.push(
                state
                    .applying
                    .keys()
                    .map(|key| key.as_str().to_owned())
                    .collect(),
            );
            pause.push(state.pause.as_ref().map(|held| match held {
                kalem_sync_engine::state::Pause::BulkDelete { .. } => "bulkdelete".to_owned(),
                kalem_sync_engine::state::Pause::FirstSync { .. } => "firstsync".to_owned(),
                kalem_sync_engine::state::Pause::DifferentBook => "differentbook".to_owned(),
                kalem_sync_engine::state::Pause::NoResend { .. } => "noresend".to_owned(),
            }));
            stashes.push(self.stash_count(dev));
            copies.push(self.copy_markers(dev));
            kept.push(self.kept_markers(dev));
            checkpoints.push(self.checkpoint_markers(dev));
            locked.push(self.locked[dev].clone());
            key_notices.push(
                self.devs[dev]
                    .driver
                    .as_ref()
                    .expect("a joined device gathers")
                    .status()
                    .key_notices
                    .into_iter()
                    .filter_map(|notice| {
                        notice.key.map(|key| (key.as_str().to_owned(), notice.text))
                    })
                    .collect(),
            );
            joined.push(self.devs[dev].joined);
            first_sync.push(self.devs[dev].first_sync);
            insensitive.push(false);
        }
        let mut ordered: Vec<(usize, usize, usize)> = Vec::new();
        for dev in 0..3 {
            for (seq, _) in self.devs[dev].log.borrow().batches.iter().enumerate() {
                let op = self.devs[dev].log.borrow().batches[seq].op;
                ordered.push((op, dev, seq));
            }
        }
        ordered.sort();
        let mut batches = Vec::new();
        for (op, dev, seq) in ordered {
            let record = self.devs[dev].log.borrow().batches[seq].clone();
            assert!(record.op == op, "batches sort by op");
            batches.push(self.batch_seen(dev, &record));
        }
        let mut scan_order: Vec<(usize, usize, usize)> = Vec::new();
        for dev in 0..3 {
            for (seq, _) in self.devs[dev].log.borrow().scans.iter().enumerate() {
                let op = self.devs[dev].log.borrow().scans[seq].op;
                scan_order.push((op, dev, seq));
            }
        }
        scan_order.sort();
        let mut scans = Vec::new();
        for (_, dev, seq) in scan_order {
            let scan = self.devs[dev].log.borrow().scans[seq].clone();
            scans.push(ScanSeen {
                op: scan.op,
                dev,
                at: scan.at,
                files: scan.files.into_iter().collect(),
                complete: scan.complete,
            });
        }
        Summary {
            converged,
            read_path_findings: Vec::new(),
            history_proof: None,
            clock: None,
            live,
            remote,
            frozen_wait_copy_paths: Vec::new(),
            log: versions,
            puts,
            batches,
            acts: self.acts.clone(),
            drops: self.drops.clone(),
            crashes: self.crashes.clone(),
            answers: self.answers.clone(),
            snapshots: self.snapshots.clone(),
            ident_snaps: self.ident_snaps.clone(),
            hash_snaps: self.hash_snaps.clone(),
            entries,
            pending,
            parked,
            applying,
            applying_keys,
            pause,
            stashes,
            scans,
            adoptions: self.adoptions.clone(),
            requests: log.reqs.clone(),
            refusals: Vec::new(),
            faults: self.faults.clone(),
            updates: self.updates.clone(),
            maxes: Vec::new(),
            copies,
            kept,
            checkpoints,
            deferrals: self.deferrals.clone(),
            locked,
            key_notices,
            collision_first: self.collision_first.clone(),
            dirsplit_first: self.dirsplit_first.clone(),
            quiesce_at: self.quiesce_at,
            now: self.now,
            joined,
            first_sync,
            insensitive,
            hosted: self.dialect == Dialect::Hosted,
            history_held: vec![false; self.devs.len()],
            history_wait: vec![None; self.devs.len()],
            history_floors: vec![BTreeMap::new(); self.devs.len()],
            history_witnesses: BTreeMap::new(),
            injected_head_fault: false,
            held_f_puts: Vec::new(),
            restores: Vec::new(),
        }
    }

    pub(super) fn check_kalem_writes_pushed(&self) {
        let log = self.remote_log.borrow();
        let run_ops = self.op;
        let touched: Vec<(usize, usize, BTreeSet<Marker>)> = log
            .puts
            .iter()
            .filter(|put| put.stored)
            .map(|put| {
                let markers = self
                    .open_stored(&put.key, &put.bytes)
                    .map(|(_, content)| markers_of(&content))
                    .unwrap_or_default();
                (put.dev, put.op, markers)
            })
            .collect();
        for act in &self.acts {
            if !act.kalem || act.added.is_empty() {
                continue;
            }
            let dropped: BTreeSet<Marker> = self
                .drops
                .iter()
                .filter(|drop| drop.dev == act.dev && drop.op >= act.op)
                .flat_map(|drop| drop.markers.iter().copied())
                .collect();
            for marker in act.added.difference(&dropped) {
                let pushed = touched.iter().any(|(dev, op, markers)| {
                    *dev == act.dev && *op < run_ops && markers.contains(marker)
                });
                assert!(
                    pushed,
                    "seed {} d{} op{} {}: every Kalem-added marker is pushed during the run",
                    self.seed,
                    act.dev,
                    act.op,
                    redact(&act.path),
                );
            }
        }
    }

    pub(super) fn flat_tree(tree: &BinderTree) -> FlatTree {
        fn walk(node: &BinderNode, parent: Option<String>, out: &mut FlatTree) {
            out.insert(
                node.id.clone(),
                (
                    node.path.clone(),
                    node.kind,
                    node.title.clone(),
                    parent.clone(),
                ),
            );
            for child in &node.children {
                walk(child, Some(node.id.clone()), out);
            }
        }
        let mut out = BTreeMap::new();
        walk(&tree.manuscript, None, &mut out);
        for node in &tree.trash {
            walk(node, None, &mut out);
        }
        out
    }

    pub(super) fn folder_order(root: &Path, folder: &str) -> BTreeSet<String> {
        let bytes = match std::fs::read(root.join(folder).join(FOLDER_FILE)) {
            Ok(bytes) => bytes,
            Err(_) => return BTreeSet::new(),
        };
        from_yaml::<FolderFile>(&bytes)
            .map(|file| file.order.into_iter().collect())
            .unwrap_or_default()
    }

    pub(super) fn check_quiescent(&self) {
        let present: Vec<usize> = (0..3).filter(|dev| self.devs[*dev].joined).collect();
        let trees: Vec<FlatTree> = present
            .iter()
            .map(|dev| {
                Self::flat_tree(
                    &self.devs[*dev]
                        .driver
                        .as_ref()
                        .expect("a joined device reports")
                        .project()
                        .binder_tree()
                        .unwrap(),
                )
            })
            .collect();
        if !trees.windows(2).all(|pair| pair[0] == pair[1]) {
            let mut ids = BTreeSet::new();
            for tree in &trees {
                ids.extend(tree.keys().cloned());
            }
            for id in &ids {
                let rows: Vec<String> = trees
                    .iter()
                    .map(|tree| {
                        tree.get(id)
                            .map(|(path, kind, title, parent)| {
                                format!(
                                    "{}:{:?}:{}:{}",
                                    redact(path),
                                    kind,
                                    title.len(),
                                    parent.as_deref().map(redact).unwrap_or_default(),
                                )
                            })
                            .unwrap_or_else(|| "-".to_owned())
                    })
                    .collect();
                if !rows.windows(2).all(|pair| pair[0] == pair[1]) {
                    eprintln!("DBG binder {}: {rows:?}", redact(id));
                }
            }
        }
        assert!(
            trees.windows(2).all(|pair| pair[0] == pair[1]),
            "seed {}: binder trees are equal across devices",
            self.seed
        );
        let folder_ids: BTreeSet<String> = trees
            .iter()
            .flat_map(|tree| {
                tree.iter().filter_map(|(id, (_, kind, _, _))| {
                    if *kind == NodeKind::Folder {
                        Some(id.clone())
                    } else {
                        None
                    }
                })
            })
            .collect();
        for folder_id in &folder_ids {
            let mut orders = Vec::new();
            for dev in present.iter().copied() {
                let tree = self.devs[dev]
                    .driver
                    .as_ref()
                    .expect("a joined device reports")
                    .project()
                    .binder_tree()
                    .unwrap();
                let node = binder_find(&tree, folder_id)
                    .expect("flat trees are equal, so the folder stands");
                let listed = Self::folder_order(&self.devs[dev].root, &node.path);
                orders.push(
                    node.children
                        .iter()
                        .map(|child| child.id.clone())
                        .filter(|id| listed.contains(id))
                        .collect::<Vec<_>>(),
                );
            }
            assert!(
                orders.windows(2).all(|pair| pair[0] == pair[1]),
                "seed {}: the listed order of {} is equal across devices",
                self.seed,
                redact(folder_id),
            );
        }
        for dev in present.iter().copied() {
            let root = &self.devs[dev].root;
            let mut stack = vec![root.clone()];
            while let Some(dir) = stack.pop() {
                let entries: Vec<_> = std::fs::read_dir(&dir)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .collect();
                for entry in &entries {
                    if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                        stack.push(entry.path());
                    }
                }
                let Ok(rel) = dir.strip_prefix(root) else {
                    continue;
                };
                let Some(rel) = rel.to_str() else { continue };
                let rel = rel.replace('\\', "/");
                if rel.is_empty()
                    || rel == "manuscript"
                    || rel == "trash"
                    || rel.starts_with(".kalem/")
                    || rel.starts_with(".git/")
                    || never_sync(&rel)
                {
                    continue;
                }
                let top = rel.split('/').next().unwrap_or("");
                if !matches!(
                    top,
                    "manuscript" | "trash" | "codex" | "research" | "templates" | "_assets"
                ) {
                    continue;
                }
                assert!(
                    !entries.is_empty(),
                    "seed {} d{dev}: no empty directories are left",
                    self.seed
                );
            }
        }
        let mut kalem_sync_listed = 0;
        for dev in present.iter().copied() {
            let driver = self.devs[dev]
                .driver
                .as_ref()
                .expect("a joined device reports");
            let listed = driver.project().conflicts_list().unwrap();
            kalem_sync_listed += listed
                .iter()
                .filter(|info| info.source == ConflictSource::KalemSync)
                .count();
            let ids: BTreeSet<&str> = listed.iter().map(|info| info.id.as_str()).collect();
            let dir = self.devs[dev].root.join(".kalem/conflicts");
            let mut stack = vec![dir];
            while let Some(top) = stack.pop() {
                for entry in std::fs::read_dir(&top).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                        stack.push(path);
                        continue;
                    }
                    if path.extension().is_some_and(|ext| ext == "json") {
                        continue;
                    }
                    let name = path.file_name().unwrap().to_string_lossy().into_owned();
                    let sidecar = path.with_file_name(format!("{name}.json"));
                    let sync_made = std::fs::read_to_string(&sidecar)
                        .is_ok_and(|text| text.contains("kalem-sync"));
                    let listed_source = listed
                        .iter()
                        .find(|info| info.id == name)
                        .map(|info| info.source);
                    if sync_made {
                        assert!(
                            listed_source == Some(ConflictSource::KalemSync),
                            "seed {} d{dev}: every kalem-sync copy is listed",
                            self.seed
                        );
                    }
                    assert!(
                        ids.contains(name.as_str()),
                        "seed {} d{dev}: every conflict copy is listed",
                        self.seed
                    );
                }
            }
        }
        assert!(
            kalem_sync_listed > 0,
            "seed {}: the joins list a kalem-sync copy",
            self.seed
        );
        self.check_kalem_writes_pushed();
        self.check_revisions_end();
        let mine: BTreeSet<Marker> = self
            .snapshots
            .iter()
            .flat_map(|snap| snap.iter().flatten().copied())
            .chain(
                self.drops
                    .iter()
                    .flat_map(|drop| drop.markers.iter().copied()),
            )
            .collect();
        for line in crate::core::captured_log() {
            let leaked: Vec<Marker> = markers_of(line.as_bytes())
                .intersection(&mine)
                .copied()
                .collect();
            assert!(
                leaked.is_empty(),
                "seed {}: no content marker shows in the captured log",
                self.seed
            );
        }
    }
}
