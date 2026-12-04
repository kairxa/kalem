use super::*;

fn folder_trash_delivery(fetch_mid_push: bool) {
    use crate::sync::Next;
    use kalem_sync_engine::gov::Policy;
    use kalem_sync_engine::sched::{HINT_DELAY_MS, PUSH_IDLE_MS};

    let mut rig = Rig::new(0);
    rig.join(1);
    rig.settle(3, 80, 70_000);

    let sender = rig.devs[0].driver.as_mut().unwrap();
    let manuscript = sender.project().binder_tree().unwrap().manuscript.id;
    let folder_id = sender
        .project_mut()
        .node_create(&manuscript, NodeKind::Folder, "New chapter", None, None)
        .unwrap()
        .id;
    sender
        .project_mut()
        .node_rename(&folder_id, "Batch")
        .unwrap();
    for number in 1..=8 {
        sender
            .project_mut()
            .node_create(
                &folder_id,
                NodeKind::Doc,
                &format!("Scene {number}"),
                None,
                None,
            )
            .unwrap();
    }
    rig.settle(3, 80, 70_000);
    let receiver = rig.devs[1].driver.as_ref().unwrap();
    let tree = receiver.project().binder_tree().unwrap();
    let initial = binder_find(&tree, &folder_id).unwrap();
    assert_eq!(initial.title, "Batch");
    assert_eq!(initial.children.len(), 8);
    let source = initial.path.clone();
    let scenes: BTreeSet<_> = initial
        .children
        .iter()
        .map(|node| node.id.clone())
        .collect();
    let batch_log = rig.devs[1].log.clone();
    let initial_batches = batch_log.borrow().batches.len();
    let sender_log = rig.devs[0].log.clone();
    let initial_drains = sender_log.borrow().drains.len();
    let mut now = rig.now;
    let [sender, receiver, _] = &mut rig.devs;
    let sender = sender.driver.as_mut().unwrap();
    let receiver = receiver.driver.as_mut().unwrap();
    for driver in [&mut *sender, &mut *receiver] {
        driver.gov = SharedGovernor::with_policy(Policy::Hosted);
    }
    sender.project_mut().node_trash(&folder_id).unwrap();
    let tree = sender.project().binder_tree().unwrap();
    let target = binder_find(&tree, &folder_id).unwrap().path.clone();
    let metadata = format!("{target}/{FOLDER_FILE}");

    let run = |driver: &mut TDriver, now: u64, pause_after: Option<&str>| {
        for _ in 0..64 {
            match driver.next(Millis::from_u64(now)) {
                Next::Remote(op) => {
                    let out = driver.remote.as_mut().unwrap().exec(&op);
                    assert!(out.is_ok(), "{now}: remote operation failed");
                    let mut paused = false;
                    if let (RemoteOp::Put { key, body, .. }, Ok(Reply::Stored { .. })) = (&op, &out)
                    {
                        let Opened::File(file) = open(&rig.keys, key, body.bytes()).unwrap() else {
                            panic!("a move PUT stores a live file");
                        };
                        eprintln!("{now} sender PUT {}", file.meta.path);
                        paused = pause_after == Some(file.meta.path.as_str());
                    }
                    driver.finish(Millis::from_u64(now), out);
                    if paused {
                        return;
                    }
                }
                Next::Wait(until) => {
                    eprintln!("{now} wait {:?}", until.map(|time| time.as_u64()));
                    assert!(
                        pause_after.is_none(),
                        "the round must publish the folder metadata"
                    );
                    return;
                }
                Next::Ask(_) => panic!("an already-synced book should not ask"),
            }
        }
        panic!("a turn should reach its wait");
    };
    run(sender, now, None);
    let fetch = |driver: &mut TDriver, now: u64, batches: usize| {
        driver
            .engine_mut()
            .event(Millis::from_u64(now), Event::RemoteMoved);
        batch_log.borrow_mut().now = now + HINT_DELAY_MS;
        run(driver, now + HINT_DELAY_MS, None);
        let log = batch_log.borrow();
        assert_eq!(log.batches.len(), initial_batches + batches);
        eprintln!(
            "{now} receiver renames {:?}",
            log.batches.last().unwrap().view.renames
        );
        let tree = driver.project().binder_tree().unwrap();
        for id in &scenes {
            assert!(
                binder_find(&tree, id).is_some(),
                "scene {id} remains visible during delivery"
            );
        }
        tree
    };

    now += PUSH_IDLE_MS;
    run(sender, now, fetch_mid_push.then_some(metadata.as_str()));
    let first_tree = fetch(receiver, now, 1);
    let final_tree = if fetch_mid_push {
        now += 4_000;
        run(sender, now, None);
        fetch(receiver, now, 2)
    } else {
        first_tree
    };
    assert!(
        folder_at(&final_tree, &source).is_none(),
        "a fetch after the sender round must leave no synthetic source folder"
    );
    let trashed = binder_find(&final_tree, &folder_id).unwrap();
    assert_eq!(trashed.title, "Batch");
    assert_eq!(trashed.path, target);
    assert_eq!(
        trashed
            .children
            .iter()
            .map(|node| node.id.clone())
            .collect::<BTreeSet<_>>(),
        scenes,
    );
    assert_eq!(sender_log.borrow().drains.len(), initial_drains + 1);
}

#[test]
fn trash_folder_fetch_between_sender_rounds() {
    folder_trash_delivery(false);
}

#[test]
fn trash_folder_fetch_mid_push_preserves_scenes() {
    folder_trash_delivery(true);
}

struct IdleDev {
    root: PathBuf,
    fs: Arc<NoFsyncFs>,
    driver: TDriver,
    saved: Saved,
}

#[allow(clippy::too_many_arguments)]
fn open_idle(
    root: &Path,
    fs: Arc<NoFsyncFs>,
    remote_root: &Path,
    remote_log: &RemoteLogHandle,
    dialect: Dialect,
    dev: usize,
    state: SyncState,
    floor: u64,
    repos: &Path,
) -> IdleDev {
    let saved: Saved = Rc::new(RefCell::new(Vec::new()));
    let recorder = Rc::clone(&saved);
    let persist: Box<PersistFn> = Box::new(move |state: &[u8], floor: u64| {
        recorder.borrow_mut().push((state.to_vec(), floor));
        Ok(())
    });
    let remote = LogRemote {
        inner: DirRemote::open(remote_root, TEST_RPID, dialect),
        dev,
        log: Rc::clone(remote_log),
    };
    let fs_dyn: Arc<dyn ProjectFs> = fs.clone();
    let mut driver = Driver::open_at_with_fs(
        root,
        fs_dyn,
        state,
        floor,
        test_keys(),
        Binding {
            remote_project_id: None,
            first_sync: true,
        },
        test_config(),
        Box::new(remote),
        SharedGovernor::new(),
        persist,
        0x1d1e + dev as u64,
    )
    .expect("a synced book opens");
    let mut cfg = HistoryConfig::new(repos.to_path_buf());
    cfg.worker = false;
    cfg.windows = false;
    cfg.env = Arc::new(|_| None);
    driver.project_mut().set_history(cfg);
    driver.project_mut().set_device(&format!("idle{dev}"));
    IdleDev {
        root: root.to_path_buf(),
        fs,
        driver,
        saved,
    }
}

fn idle_round(
    devs: &mut [&mut TDriver],
    remote_root: &Path,
    remote_log: &RemoteLogHandle,
    dialect: Dialect,
    now: u64,
    seen: &mut Vec<(String, String)>,
) -> bool {
    {
        let mut log = remote_log.borrow_mut();
        log.now = now;
    }
    for driver in devs.iter_mut() {
        match driver.step(Millis::from_u64(now)) {
            Step::Ask(Ask::FirstSync { .. }) => {
                driver.engine_mut().event(
                    Millis::from_u64(now),
                    Event::Answer(AskId::FirstSync, Choice::KeepBoth),
                );
            }
            Step::Ask(Ask::BulkDelete { .. })
            | Step::Ask(Ask::RemoteMissing { .. })
            | Step::Ask(Ask::OlderCopy { .. }) => {
                panic!("the idle driver asks")
            }
            Step::Io(_) | Step::Persist { .. } => {
                panic!("a step runs its effects to a wait or an ask")
            }
            Step::Wait(_) => {}
        }
    }
    let mut probe = DirRemote::open(remote_root, TEST_RPID, dialect);
    let mut current = Vec::new();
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
                current.push((row.key.as_str().to_owned(), row.version.as_str().to_owned()));
            }
            if next.is_none() {
                break;
            }
            after = next;
        }
    }
    let moved = current != *seen;
    *seen = current;
    if dialect == Dialect::Hosted && moved {
        for driver in devs.iter_mut() {
            driver
                .engine_mut()
                .event(Millis::from_u64(now), Event::RemoteMoved);
        }
    }
    moved
}

fn idle_settle(
    devs: &mut [&mut TDriver],
    remote_root: &Path,
    remote_log: &RemoteLogHandle,
    dialect: Dialect,
    mut now: u64,
) -> u64 {
    let mut probe = DirRemote::open(remote_root, TEST_RPID, dialect);
    let mut seen = Vec::new();
    for prefix in [Prefix::F, Prefix::B] {
        if let Ok(Reply::Listed { items, .. }) = probe.exec(&RemoteOp::List {
            prefix,
            after: None,
        }) {
            for row in items {
                seen.push((row.key.as_str().to_owned(), row.version.as_str().to_owned()));
            }
        }
    }
    let mut streak = 0;
    for _ in 0..200 {
        if idle_round(devs, remote_root, remote_log, dialect, now, &mut seen) {
            streak = 0;
        } else {
            streak += 1;
            if streak == 3 {
                return now;
            }
        }
        now += 5_000;
    }
    panic!("the idle drivers never quieted after 200 rounds");
}

fn idle_pair(dialect: Dialect) {
    let tmp_a = tempfile::tempdir().unwrap();
    let tmp_b = tempfile::tempdir().unwrap();
    let tmp_remote = tempfile::tempdir().unwrap();
    let tmp_ra = tempfile::tempdir().unwrap();
    let tmp_rb = tempfile::tempdir().unwrap();
    let fs_a = Arc::new(NoFsyncFs::new());
    let fs_b = Arc::new(NoFsyncFs::new());
    let remote_log: RemoteLogHandle = Rc::new(RefCell::new(RemoteLog {
        op: 0,
        now: 0,
        puts: Vec::new(),
        reqs: Vec::new(),
        object_ops: 0,
    }));
    Project::create_with(fs_a.clone(), tmp_a.path(), "Kitab").unwrap();
    const SEEDS: usize = 5;
    let idle_id = |n: usize| format!("idleed{}", ["aa", "ab", "ac", "ad", "ae"][n]);
    for n in 0..SEEDS {
        let id = idle_id(n);
        let text = format!(
            "---\r\nid: {id}\r\ntitle: Idle{n}\r\n---\r\nSeeded line.\r\nm:0.{}\r\n",
            100_000_000 + n
        );
        std::fs::write(tmp_a.path().join(format!("manuscript/idle{n}.md")), &text).unwrap();
    }
    copy_dir(tmp_a.path(), tmp_b.path());
    let mut a = open_idle(
        tmp_a.path(),
        fs_a.clone(),
        tmp_remote.path(),
        &remote_log,
        dialect,
        0,
        fresh_state(DEVICE_IDS[0]),
        0,
        tmp_ra.path(),
    );
    let now = idle_settle(
        &mut [&mut a.driver],
        tmp_remote.path(),
        &remote_log,
        dialect,
        0,
    );
    let mut b = open_idle(
        tmp_b.path(),
        fs_b.clone(),
        tmp_remote.path(),
        &remote_log,
        dialect,
        1,
        fresh_state(DEVICE_IDS[1]),
        0,
        tmp_rb.path(),
    );
    let manuscript = b
        .driver
        .project()
        .binder_tree()
        .unwrap()
        .manuscript
        .id
        .clone();
    for n in 0..SEEDS {
        let created = b
            .driver
            .project_mut()
            .node_create(&manuscript, NodeKind::Doc, &format!("Lebar{n}"), None, None)
            .unwrap();
        let read = b.driver.project().doc_read(&created.id).unwrap();
        b.driver
            .project_mut()
            .doc_write(
                &created.id,
                &format!("Made line.\nm:1.{}\n", 100_000_000 + n),
                &read.hash,
            )
            .unwrap();
    }
    for n in 0..SEEDS {
        let id = idle_id(n);
        let read = a.driver.project().doc_read(&id).unwrap();
        let body = format!("{}m:0.{}\r\n", read.body, 100_000_100 + n);
        a.driver
            .project_mut()
            .doc_write(&id, &body, &read.hash)
            .unwrap();
    }
    let now = idle_settle(
        &mut [&mut a.driver, &mut b.driver],
        tmp_remote.path(),
        &remote_log,
        dialect,
        now,
    );
    for (root, name) in [(tmp_a.path(), "a"), (tmp_b.path(), "b")] {
        for n in 0..SEEDS {
            let bytes = std::fs::read(root.join(format!("manuscript/idle{n}.md"))).unwrap();
            assert!(
                bytes.windows(2).any(|pair| pair == b"\r\n"),
                "{name}: the seeded files are still CRLF"
            );
            let mut lone = false;
            for (i, byte) in bytes.iter().enumerate() {
                if *byte == b'\n' && (i == 0 || bytes[i - 1] != b'\r') {
                    lone = true;
                }
            }
            assert!(!lone, "{name}: the seeded files are still CRLF");
        }
    }
    a.driver.project().disk_subscribe(
        Arc::new(|_| panic!("a scheduler bug must not fail the write")),
        Arc::new(|_| {}),
    );
    a.driver
        .project_mut()
        .recovery_save(&idle_id(0), "Idle0", "an unsaved buffer")
        .unwrap();
    assert!(a.driver.project().disk_hooks_dead(), "the hook died");
    remote_log.borrow_mut().object_ops = 0;
    fs_a.take();
    fs_b.take();
    let snap_a = Rig::snapshot_bytes(tmp_a.path());
    let snap_b = Rig::snapshot_bytes(tmp_b.path());
    let (bytes, floor) = a.saved.borrow().last().cloned().unwrap();
    let IdleDev {
        root,
        fs,
        driver: _old,
        saved: _saves,
    } = a;
    let plain = Project::open(&root).expect("the plain reopen opens");
    drop(plain);
    let state = SyncState::parse(&bytes).expect("the saved state parses");
    let mut a = open_idle(
        &root,
        fs,
        tmp_remote.path(),
        &remote_log,
        dialect,
        0,
        state,
        floor,
        tmp_ra.path(),
    );
    let mut now = now;
    let mut seen = Vec::new();
    for _ in 0..10 {
        idle_round(
            &mut [&mut a.driver, &mut b.driver],
            tmp_remote.path(),
            &remote_log,
            dialect,
            now,
            &mut seen,
        );
        now += 5_000;
    }
    assert!(
        !a.driver.project().disk_hooks_dead(),
        "the hooks live again"
    );
    assert!(
        remote_log.borrow().object_ops == 0,
        "the idle window makes 0 object ops"
    );
    let mutations_a = fs_a.take();
    let mutations_b = fs_b.take();
    if mutations_a != 0 {
        let now_a = Rig::snapshot_bytes(tmp_a.path());
        let mut keys = BTreeSet::new();
        keys.extend(snap_a.keys().cloned());
        keys.extend(now_a.keys().cloned());
        for key in &keys {
            let was = snap_a.get(key);
            let is = now_a.get(key);
            if was != is {
                eprintln!(
                    "DBG idle A differs: {} was={} is={}",
                    redact(key),
                    was.map(|bytes| bytes.len()).unwrap_or(usize::MAX),
                    is.map(|bytes| bytes.len()).unwrap_or(usize::MAX),
                );
            }
        }
    }
    assert!(mutations_a == 0, "the idle window writes nothing on A");
    assert!(mutations_b == 0, "the idle window writes nothing on B");
    assert!(
        Rig::snapshot_bytes(tmp_a.path()) == snap_a,
        "the idle window changes no byte on A"
    );
    assert!(
        Rig::snapshot_bytes(tmp_b.path()) == snap_b,
        "the idle window changes no byte on B"
    );
    let mine: BTreeSet<Marker> = (0..SEEDS)
        .flat_map(|n| {
            [
                Marker {
                    dev: 0,
                    n: 100_000_000 + n as u32,
                },
                Marker {
                    dev: 1,
                    n: 100_000_000 + n as u32,
                },
                Marker {
                    dev: 0,
                    n: 100_000_100 + n as u32,
                },
            ]
        })
        .collect();
    for line in crate::core::captured_log() {
        assert!(
            markers_of(line.as_bytes())
                .intersection(&mine)
                .next()
                .is_none(),
            "no idle marker shows in the captured log"
        );
    }
}

#[test]
fn tier2_idle_hosted() {
    idle_pair(Dialect::Hosted);
}

#[test]
fn tier2_idle_list_only() {
    idle_pair(Dialect::ListOnly);
}

fn open_traced(
    root: &Path,
    remote_root: &Path,
    dialect: Dialect,
    device: &str,
    first_sync: bool,
) -> (TDriver, Saved) {
    let saved: Saved = Rc::new(RefCell::new(Vec::new()));
    let recorder = Rc::clone(&saved);
    let persist: Box<PersistFn> = Box::new(move |state: &[u8], floor: u64| {
        recorder.borrow_mut().push((state.to_vec(), floor));
        Ok(())
    });
    let remote = DirRemote::open(remote_root, TEST_RPID, dialect);
    let driver = Driver::open_at(
        root,
        fresh_state(device),
        0,
        test_keys(),
        Binding {
            remote_project_id: None,
            first_sync,
        },
        test_config(),
        Box::new(remote),
        SharedGovernor::new(),
        persist,
        0x7c7c,
    )
    .expect("a synced book opens");
    (driver, saved)
}

fn trace_round(
    drivers: &mut [&mut TDriver],
    remote_root: &Path,
    dialect: Dialect,
    now: u64,
    seen: &mut Vec<(String, String)>,
) -> Vec<(usize, String)> {
    let mut asks = Vec::new();
    for (dev, driver) in drivers.iter_mut().enumerate() {
        match driver.step(Millis::from_u64(now)) {
            Step::Ask(Ask::FirstSync { .. }) => asks.push((dev, "firstsync".to_owned())),
            Step::Ask(Ask::BulkDelete { .. }) => asks.push((dev, "bulkdelete".to_owned())),
            Step::Ask(Ask::RemoteMissing { .. }) => asks.push((dev, "missing".to_owned())),
            Step::Ask(Ask::OlderCopy { .. }) => asks.push((dev, "older".to_owned())),
            Step::Io(_) | Step::Persist { .. } => {
                panic!("a step runs its effects to a wait or an ask")
            }
            Step::Wait(_) => {}
        }
    }
    let mut probe = DirRemote::open(remote_root, TEST_RPID, dialect);
    let mut current = Vec::new();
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
                current.push((row.key.as_str().to_owned(), row.version.as_str().to_owned()));
            }
            if next.is_none() {
                break;
            }
            after = next;
        }
    }
    if current != *seen && dialect == Dialect::Hosted {
        for driver in drivers.iter_mut() {
            driver
                .engine_mut()
                .event(Millis::from_u64(now), Event::RemoteMoved);
        }
    }
    *seen = current;
    asks
}

fn trace_counts(root: &Path) -> (usize, usize, usize) {
    let mut live = 0;
    let mut copies = 0;
    let mut kept = 0;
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
            let rel = rel.replace('\\', "/");
            if rel.starts_with(".kalem/conflicts/") && !rel.ends_with(".json") {
                copies += 1;
            } else if rel.starts_with(".kalem/kept/") && !rel.starts_with(".kalem/kept/stash/") {
                kept += 1;
            } else if !never_sync(&rel) {
                live += 1;
            }
        }
    }
    (live, copies, kept)
}

fn trace_two_fresh_starts(dialect: Dialect) {
    trace_sequential(dialect);
    trace_simultaneous(dialect);
}

fn trace_name(dialect: Dialect) -> &'static str {
    if dialect == Dialect::Hosted {
        "hosted"
    } else {
        "list-only"
    }
}

fn trace_sequential(dialect: Dialect) {
    let name = trace_name(dialect);
    let tmp_a = tempfile::tempdir().unwrap();
    let tmp_b = tempfile::tempdir().unwrap();
    let tmp_remote = tempfile::tempdir().unwrap();
    Project::create(tmp_a.path(), "Kitab").unwrap();
    copy_dir(tmp_a.path(), tmp_b.path());
    let (mut a, _saved_a) = open_traced(
        tmp_a.path(),
        tmp_remote.path(),
        dialect,
        DEVICE_IDS[0],
        false,
    );
    let parent = a.project().binder_tree().unwrap().manuscript.id.clone();
    let created = a
        .project_mut()
        .node_create(&parent, NodeKind::Doc, "Perjalanan", None, None)
        .unwrap();
    let read = a.project().doc_read(&created.id).unwrap();
    a.project_mut()
        .doc_write(&created.id, "Hujan turun di Kedatangan.\n", &read.hash)
        .unwrap();
    let mut seen = Vec::new();
    let mut now = 0;
    for _ in 0..40 {
        trace_round(&mut [&mut a], tmp_remote.path(), dialect, now, &mut seen);
        now += 5_000;
    }
    println!("trace {name} sequential: A quieted with its scene; B opens, also without first sync");
    let (mut b, _saved_b) = open_traced(
        tmp_b.path(),
        tmp_remote.path(),
        dialect,
        DEVICE_IDS[1],
        false,
    );
    println!("trace {name} sequential: B opens beside A's vault, both started without first sync");
    for round in 0..40 {
        let asks = trace_round(
            &mut [&mut a, &mut b],
            tmp_remote.path(),
            dialect,
            now,
            &mut seen,
        );
        let (live, copies, kept) = trace_counts(tmp_b.path());
        let status = b.status();
        let pause = match &status.pause {
            None => "none",
            Some(kalem_sync_engine::state::Pause::BulkDelete { .. }) => "bulkdelete",
            Some(kalem_sync_engine::state::Pause::FirstSync { .. }) => "firstsync",
            Some(kalem_sync_engine::state::Pause::DifferentBook) => "differentbook",
            Some(kalem_sync_engine::state::Pause::NoResend { .. }) => "noresend",
        };
        println!(
            "trace {name} sequential r{round} t{now}: asks={asks:?} b_live={live} b_copies={copies} b_kept={kept} pause={pause} notices={:?} key_notices={:?}",
            status.notices,
            status
                .key_notices
                .iter()
                .map(|notice| notice.text.clone())
                .collect::<Vec<_>>(),
        );
        now += 5_000;
    }
    b.engine_mut()
        .event(Millis::from_u64(now), Event::Hint(Hint::Retry));
    println!("trace {name} sequential: retry tapped on B");
    for round in 40..60 {
        let asks = trace_round(
            &mut [&mut a, &mut b],
            tmp_remote.path(),
            dialect,
            now,
            &mut seen,
        );
        let (live, copies, kept) = trace_counts(tmp_b.path());
        println!(
            "trace {name} sequential r{round} t{now}: asks={asks:?} b_live={live} b_copies={copies} b_kept={kept}"
        );
        now += 5_000;
    }
    let scene_on_b = b
        .project()
        .binder_tree()
        .map(|tree| binder_find(&tree, &created.id).is_some())
        .unwrap_or(false);
    let (live, copies, kept) = trace_counts(tmp_b.path());
    println!(
        "trace {name} sequential: end: b holds A's scene: {scene_on_b}; b_live={live} b_copies={copies} b_kept={kept}"
    );
    let a_files = Rig::snapshot_bytes(tmp_a.path());
    let b_files = Rig::snapshot_bytes(tmp_b.path());
    let scene_rel = a
        .project()
        .binder_tree()
        .ok()
        .and_then(|tree| binder_find(&tree, &created.id).map(|node| node.path.clone()));
    if let Some(rel) = scene_rel {
        let a_bytes = a_files.get(&rel);
        let b_bytes = b_files.get(&rel);
        println!(
            "trace {name} sequential: end: scene bytes: a={} b={} equal={}",
            a_bytes.map_or(0, |bytes| bytes.len()),
            b_bytes.map_or(0, |bytes| bytes.len()),
            a_bytes.is_some() && a_bytes == b_bytes,
        );
        assert!(
            scene_on_b && a_bytes.is_some() && a_bytes == b_bytes,
            "trace {name}: B converges on A's scene"
        );
        assert!(copies > 0, "trace {name}: B copies its stale files aside");
        let a_body = a.project().doc_read(&created.id).map(|read| read.body).ok();
        let b_body = b.project().doc_read(&created.id).map(|read| read.body).ok();
        println!(
            "trace {name} sequential: end: scene bodies equal={} a={:?} b={:?}",
            a_body.is_some() && a_body == b_body,
            a_body.as_ref().map(|body| body.len()),
            b_body.as_ref().map(|body| body.len()),
        );
    }
    for (rel, bytes) in b_files.iter() {
        if rel.starts_with(".kalem/conflicts/") && !rel.ends_with(".json") {
            println!(
                "trace {name} sequential: end: copy len={} markers={}",
                bytes.len(),
                markers_of(bytes).len()
            );
        }
    }
}

fn trace_simultaneous(dialect: Dialect) {
    let name = trace_name(dialect);
    let tmp_a = tempfile::tempdir().unwrap();
    let tmp_b = tempfile::tempdir().unwrap();
    let tmp_remote = tempfile::tempdir().unwrap();
    Project::create(tmp_a.path(), "Kitab").unwrap();
    copy_dir(tmp_a.path(), tmp_b.path());
    let (mut a, _saved_a) = open_traced(
        tmp_a.path(),
        tmp_remote.path(),
        dialect,
        DEVICE_IDS[0],
        false,
    );
    let (mut b, _saved_b) = open_traced(
        tmp_b.path(),
        tmp_remote.path(),
        dialect,
        DEVICE_IDS[1],
        false,
    );
    let parent = a.project().binder_tree().unwrap().manuscript.id.clone();
    let created = a
        .project_mut()
        .node_create(&parent, NodeKind::Doc, "Perjalanan", None, None)
        .unwrap();
    let read = a.project().doc_read(&created.id).unwrap();
    a.project_mut()
        .doc_write(&created.id, "Hujan turun di Kedatangan.\n", &read.hash)
        .unwrap();
    println!("trace {name} simultaneous: both opened without first sync; A holds a scene");
    let mut seen = Vec::new();
    let mut now = 0;
    for round in 0..60 {
        let asks = trace_round(
            &mut [&mut a, &mut b],
            tmp_remote.path(),
            dialect,
            now,
            &mut seen,
        );
        let (live, copies, kept) = trace_counts(tmp_b.path());
        if round < 3 || round % 10 == 0 {
            println!(
                "trace {name} simultaneous r{round} t{now}: asks={asks:?} b_live={live} b_copies={copies} b_kept={kept}"
            );
        }
        now += 5_000;
    }
    let scene_on_b = b
        .project()
        .binder_tree()
        .map(|tree| binder_find(&tree, &created.id).is_some())
        .unwrap_or(false);
    let (live, copies, kept) = trace_counts(tmp_b.path());
    let a_files = Rig::snapshot_bytes(tmp_a.path());
    let b_files = Rig::snapshot_bytes(tmp_b.path());
    let scene_rel = a
        .project()
        .binder_tree()
        .ok()
        .and_then(|tree| binder_find(&tree, &created.id).map(|node| node.path.clone()));
    let equal = scene_rel.as_ref().is_some_and(|rel| {
        a_files
            .get(rel)
            .is_some_and(|mine| Some(mine) == b_files.get(rel))
    });
    println!(
        "trace {name} simultaneous: end: b holds A's scene: {scene_on_b}; bytes equal: {equal}; b_live={live} b_copies={copies} b_kept={kept}"
    );
    assert!(
        scene_on_b && equal,
        "trace {name}: the simultaneous race converges too"
    );
    assert!(
        copies > 0,
        "trace {name}: the simultaneous race copies aside too"
    );
}

#[test]
fn trace_two_fresh_starts_hosted() {
    trace_two_fresh_starts(Dialect::Hosted);
}

#[test]
fn trace_two_fresh_starts_list_only() {
    trace_two_fresh_starts(Dialect::ListOnly);
}

const PINNED_SEED: u64 = 1000;

fn pinned_step<T>(rig: &mut Rig, op: usize, effect: impl FnOnce(&mut Rig) -> T) -> T {
    rig.op = op;
    rig.prior_live = vec![rig.live(0), rig.live(1), rig.live(2)];
    let out = effect(rig);
    rig.settle(3, 60, 65_000);
    rig.refresh_pool();
    rig.op = op + 1;
    out
}

fn live_markers(rig: &Rig, dev: usize) -> BTreeSet<Marker> {
    rig.live(dev)
        .values()
        .flat_map(|bytes| markers_of(bytes))
        .collect()
}

fn assert_no_shared_ids(rig: &Rig, dev: usize, label: &str) {
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for (path, bytes) in rig.live(dev) {
        if !in_scope(&path) {
            continue;
        }
        if let Some(id) = id_line(&path, &bytes)
            && let Some(twin) = seen.insert(id, path.clone())
        {
            panic!(
                "{label}: d{dev} shares no scene id ({} and {})",
                redact(&twin),
                redact(&path),
            );
        }
    }
}

fn pinned_trees(rig: &Rig, devs: &[usize]) -> Vec<FlatTree> {
    devs.iter()
        .map(|dev| {
            Rig::flat_tree(
                &rig.devs[*dev]
                    .driver
                    .as_ref()
                    .expect("a joined device reports")
                    .project()
                    .binder_tree()
                    .unwrap(),
            )
        })
        .collect()
}

fn assert_markers_everywhere(rig: &Rig, devs: &[usize], label: &str) {
    let added: BTreeSet<Marker> = rig
        .acts
        .iter()
        .flat_map(|act| act.added.iter().copied())
        .collect();
    assert!(!added.is_empty(), "{label}: the scenario adds markers");
    for dev in devs {
        let live = live_markers(rig, *dev);
        for marker in &added {
            assert!(live.contains(marker), "{label}: d{dev} loses no marker",);
        }
    }
}

fn pinned_prejoin_folder_move(seed: u64) {
    let label = format!("pinned note 7 (seed {seed})");
    let mut rig = Rig::new(seed);
    pinned_step(&mut rig, 0, |rig| rig.effect_create(0, 0));
    pinned_step(&mut rig, 1, |rig| rig.effect_write(0, 0, false, false));
    pinned_step(&mut rig, 2, |rig| rig.effect_move_folder(0, 0, 1, false));
    pinned_step(&mut rig, 3, |rig| rig.join(1));
    let tree = rig.devs[0]
        .driver
        .as_ref()
        .expect("a joined device reports")
        .project()
        .binder_tree()
        .unwrap();
    let ch1 = binder_find(&tree, &rig.folders[0]).expect("ch1 stands");
    assert_eq!(
        ch1.path, "manuscript/ch2/ch1",
        "{label}: the folder moved before the join",
    );
    let converged = rig.quiesce();
    assert!(converged, "{label}: converges");
    assert_markers_everywhere(&rig, &[0, 1], &label);
    let trees = pinned_trees(&rig, &[0, 1]);
    assert!(trees[0] == trees[1], "{label}: binder node sets are equal",);
}

#[test]
fn pinned_prejoin_folder_move_hosted() {
    pinned_prejoin_folder_move(PINNED_SEED);
}

#[test]
fn pinned_prejoin_folder_move_list_only() {
    pinned_prejoin_folder_move(PINNED_SEED + 1);
}

fn pinned_u10_steal(seed: u64) {
    let label = format!("pinned note 11 (seed {seed})");
    let mut rig = Rig::new(seed);
    pinned_step(&mut rig, 0, |rig| rig.join(1));
    pinned_step(&mut rig, 1, |rig| rig.effect_write(1, 3, false, false));
    pinned_step(&mut rig, 2, |rig| {
        rig.effect_trash(1, 3, false);
    });
    pinned_step(&mut rig, 3, |rig| {
        let from = rig.pool_path(1, 3).expect("the scene stands");
        let bytes = std::fs::read(rig.devs[1].root.join(&from)).unwrap();
        let stolen = id_line(&from, &bytes).expect("the scene has an id");
        let to = format!("trash/0closed{}.md", 3 % EXT_POOL);
        rig.close(1);
        let abs = rig.devs[1].root.join(&to);
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&abs, &bytes).unwrap();
        rig.reopen(1);
        let copy = std::fs::read(rig.devs[1].root.join(&to)).unwrap();
        let orig = std::fs::read(rig.devs[1].root.join(&from)).unwrap();
        assert_eq!(
            id_line(&from, &orig).as_deref(),
            Some(stolen.as_str()),
            "{label}: the original keeps its id",
        );
        assert_ne!(
            id_line(&to, &copy).as_deref(),
            Some(stolen.as_str()),
            "{label}: the copy is re-IDed",
        );
        rig.record_act(1, &to, None, &bytes, false, false, false, false, false);
    });
    let converged = rig.quiesce();
    assert!(converged, "{label}: converges");
    assert_markers_everywhere(&rig, &[0, 1], &label);
    assert_no_shared_ids(&rig, 0, &label);
    assert_no_shared_ids(&rig, 1, &label);
    let trees = pinned_trees(&rig, &[0, 1]);
    assert!(trees[0] == trees[1], "{label}: binder node sets are equal",);
}

#[test]
fn pinned_u10_steal_hosted() {
    pinned_u10_steal(PINNED_SEED);
}

#[test]
fn pinned_u10_steal_list_only() {
    pinned_u10_steal(PINNED_SEED + 1);
}

fn pinned_yamlless_folder_id(seed: u64) {
    let label = format!("pinned T5 (seed {seed})");
    let mut rig = Rig::new(seed);
    let rel = "manuscript/ch3/outside.md";
    let scene = "---\nid: o1utside\ntitle: Outside\n---\nWords.\n";
    rig.close(0);
    for dev in [0, 1] {
        let abs = rig.devs[dev].root.join(rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(&abs, scene).unwrap();
    }
    pinned_step(&mut rig, 0, |rig| rig.reopen(0));
    pinned_step(&mut rig, 1, |rig| rig.join(1));
    let id_of = |rig: &Rig, dev: usize| {
        let tree = rig.devs[dev]
            .driver
            .as_ref()
            .expect("a joined device reports")
            .project()
            .binder_tree()
            .unwrap();
        folder_at(&tree, "manuscript/ch3")
            .expect("the yaml-less folder stands")
            .id
            .clone()
    };
    assert_eq!(
        id_of(&rig, 0),
        id_of(&rig, 1),
        "{label}: both devices agree on the folder's id",
    );
    let first = id_of(&rig, 0);
    rig.close(0);
    pinned_step(&mut rig, 2, |rig| rig.reopen(0));
    assert_eq!(id_of(&rig, 0), first, "{label}: a reopen keeps the id");
}

#[test]
fn pinned_yamlless_folder_id_hosted() {
    pinned_yamlless_folder_id(PINNED_SEED);
}

#[test]
fn pinned_yamlless_folder_id_list_only() {
    pinned_yamlless_folder_id(PINNED_SEED + 1);
}

fn pinned_held_rewrite(seed: u64) {
    let label = format!("pinned note 4 (seed {seed})");
    let mut rig = Rig::new(seed);
    pinned_step(&mut rig, 0, |rig| rig.effect_create(0, 0));
    pinned_step(&mut rig, 1, |rig| rig.join(1));
    let id = rig.pool_id(0, 0).expect("dev 0 tracks the scene");
    let (_path, old_key) = pinned_step(&mut rig, 2, |rig| {
        rig.ext_rewrite_id(0, 0)
            .expect("the scene stands with an id")
    });
    pinned_step(&mut rig, 3, |rig| {
        let read = rig.devs[1]
            .driver
            .as_ref()
            .expect("a joined driver reads")
            .project()
            .doc_read(&id)
            .expect("dev 1 reads the scene");
        let (body, _marker) = rig.append_marker(1, read.body.as_bytes());
        let body = String::from_utf8(body).expect("markers keep UTF-8");
        rig.devs[1]
            .driver
            .as_mut()
            .expect("a joined driver writes")
            .project_mut()
            .doc_write(&id, &body, &read.hash)
            .expect("dev 1 writes");
        let tree = rig.devs[1]
            .driver
            .as_ref()
            .expect("a joined driver reads")
            .project()
            .binder_tree()
            .unwrap();
        let path = binder_find(&tree, &id).expect("dev 1 tracks the scene");
        let path = path.path.clone();
        let bytes = std::fs::read(rig.devs[1].root.join(&path)).unwrap();
        rig.record_act(1, &path, None, &bytes, true, false, false, false, false);
    });
    let converged = rig.quiesce();
    let mut own: [BTreeSet<Marker>; 2] = [BTreeSet::new(), BTreeSet::new()];
    for dev in [0, 1] {
        own[dev] = rig
            .acts
            .iter()
            .filter(|act| act.dev == dev)
            .flat_map(|act| act.added.iter().copied())
            .collect();
        assert!(!own[dev].is_empty(), "{label}: d{dev} adds markers");
        let live = live_markers(&rig, dev);
        for marker in &own[dev] {
            assert!(live.contains(marker), "{label}: d{dev} loses no marker");
        }
    }
    assert!(
        rig.holds_id_rewrite(0, &old_key),
        "{label}: the notice stands",
    );
    let live0 = live_markers(&rig, 0);
    let live1 = live_markers(&rig, 1);
    println!(
        "{label}: quiesced={converged} d0_live={} d1_live={} d0_words_on_d1={} d1_words_on_d0={}",
        rig.live(0).len(),
        rig.live(1).len(),
        own[0].iter().all(|marker| live1.contains(marker)),
        own[1].iter().all(|marker| live0.contains(marker)),
    );
}

#[test]
fn pinned_held_rewrite_hosted() {
    pinned_held_rewrite(PINNED_SEED);
}

#[test]
fn pinned_held_rewrite_list_only() {
    pinned_held_rewrite(PINNED_SEED + 1);
}

fn pinned_same_name_relive(seed: u64) {
    let label = format!("pinned relive (seed {seed})");
    let mut rig = Rig::new(seed);
    pinned_step(&mut rig, 0, |rig| rig.join(1));
    pinned_step(&mut rig, 1, |rig| rig.effect_create(0, 0));
    pinned_step(&mut rig, 2, |rig| rig.effect_delete_good(0, 0, false));
    pinned_step(&mut rig, 3, |rig| {
        let parent = rig.pool_folder(0, 0).expect("ch1 stands");
        let created = rig.devs[0]
            .driver
            .as_mut()
            .expect("a joined driver creates")
            .project_mut()
            .node_create(&parent, NodeKind::Doc, "P0F0", None, None)
            .expect("the relive is created");
        rig.pool[0][(0 % POOL) as usize] = Some(created.id.clone());
        rig.effect_write(0, 0, false, true);
        if let Some(act) = rig.acts.last_mut() {
            act.created = true;
        }
    });
    pinned_step(&mut rig, 4, |rig| rig.effect_move_folder(1, 0, 1, false));
    let delete = rig
        .acts
        .iter()
        .find(|act| act.deleted)
        .expect("the delete act stands");
    let (gone_path, tomb_key) = (delete.path.clone(), delete.key.clone());
    let relive = rig
        .acts
        .iter()
        .find(|act| act.op == 3 && act.created)
        .expect("the relive act stands");
    assert_eq!(
        relive.path, gone_path,
        "{label}: the relive reuses the tomb's path",
    );
    assert!(
        tomb_key.is_some() && relive.key.is_some() && tomb_key != relive.key,
        "{label}: the tomb and the relive are two keys",
    );
    let tomb_pushed = rig.remote_log.borrow().puts.iter().any(|put| {
        put.stored && {
            let info = rig.put_info(put);
            info.tomb && info.path == gone_path
        }
    });
    assert!(tomb_pushed, "{label}: the tomb was pushed");
    let converged = rig.quiesce();
    assert!(converged, "{label}: converges");
    let file = gone_path.rsplit('/').next().expect("the path names a file");
    for dev in [0, 1] {
        let tree = rig.devs[dev]
            .driver
            .as_ref()
            .expect("a joined device reports")
            .project()
            .binder_tree()
            .unwrap();
        let ch1 = binder_find(&tree, &rig.folders[0]).expect("ch1 stands");
        let moved = format!("{}/{file}", ch1.path);
        assert_eq!(
            ch1.path, "manuscript/ch2/ch1",
            "{label}: d{dev} moved the folder",
        );
        let files = rig.live(dev);
        let bytes = files
            .get(&moved)
            .unwrap_or_else(|| panic!("{label}: d{dev} holds the relive"));
        assert!(
            !files.contains_key(&gone_path),
            "{label}: d{dev} holds no file at the old path",
        );
        let relive_markers: BTreeSet<Marker> = rig
            .acts
            .iter()
            .filter(|act| act.op >= 3)
            .flat_map(|act| act.added.iter().copied())
            .collect();
        assert!(
            !relive_markers.is_empty(),
            "{label}: the relive adds markers"
        );
        let mine = markers_of(bytes);
        for marker in &relive_markers {
            assert!(
                mine.contains(marker),
                "{label}: d{dev} keeps the relive's markers"
            );
        }
    }
    let trees = pinned_trees(&rig, &[0, 1]);
    assert!(trees[0] == trees[1], "{label}: binder node sets are equal");
    assert_no_shared_ids(&rig, 0, &label);
    assert_no_shared_ids(&rig, 1, &label);
}

#[test]
fn pinned_same_name_relive_hosted() {
    pinned_same_name_relive(PINNED_SEED + 10);
}

#[test]
fn pinned_same_name_relive_list_only() {
    pinned_same_name_relive(PINNED_SEED + 11);
}

fn pinned_adopt_with_edit(seed: u64) {
    let label = format!("pinned adopt-with-edit (seed {seed})");
    let mut rig = Rig::new(seed);
    pinned_step(&mut rig, 0, |rig| rig.join(1));
    pinned_step(&mut rig, 1, |rig| rig.effect_ext_lock(0));
    let edited = pinned_step(&mut rig, 2, |rig| {
        let dev = 0;
        let rel = format!("{}/locked.md", rig.lock_folder_path(dev));
        let abs = rig.devs[dev].root.join(&rel);
        let dir = abs.parent().expect("the locked file sits in a folder");
        rig.lock_guard.unlock(&abs, dir);
        rig.locked[dev].remove(&rel);
        let original = rig.locked_bytes.clone().expect("the lock wrote bytes");
        let (edited, _) = rig.append_marker(dev, &original);
        std::fs::write(&abs, &edited).unwrap();
        rig.report_ext(dev, &abs);
        rig.ext_writes.push((rig.op, dev, rel.clone(), true));
        rig.record_act(dev, &rel, None, &edited, false, false, false, true, false);
        edited
    });
    let original = rig.locked_bytes.clone().expect("the lock wrote bytes");
    assert!(
        edited != original,
        "{label}: the unlock edited the locked bytes"
    );
    let rel = format!("{}/locked.md", rig.lock_folder_path(0));
    let placed = format!("{}/locked-2.md", rig.lock_folder_path(0));
    let tomb_pushed = rig.remote_log.borrow().puts.iter().any(|put| {
        put.stored && {
            let info = rig.put_info(put);
            info.tomb && info.path == rel
        }
    });
    assert!(tomb_pushed, "{label}: the old key's tomb was pushed");
    let converged = rig.quiesce();
    assert!(converged, "{label}: converges");
    for dev in [0, 1] {
        assert!(
            !rig.devs[dev].root.join(&placed).exists(),
            "{label}: no locked-2.md stands on d{dev}"
        );
    }
    let holder_final = std::fs::read(rig.devs[0].root.join(&rel)).unwrap();
    let id = id_line(&rel, &holder_final).expect("the holder adopted");
    assert_eq!(
        frontmatter::insert_id(&edited, &id),
        holder_final,
        "{label}: the holder adopted the edited bytes exactly once"
    );
    for dev in [0, 1] {
        let ended = std::fs::read(rig.devs[dev].root.join(&rel)).unwrap();
        assert_eq!(
            ended, holder_final,
            "{label}: d{dev} ends on the holder's edited bytes"
        );
    }
    assert_markers_everywhere(&rig, &[0, 1], &label);
    let trees = pinned_trees(&rig, &[0, 1]);
    assert!(trees[0] == trees[1], "{label}: binder node sets are equal");
    assert_no_shared_ids(&rig, 0, &label);
    assert_no_shared_ids(&rig, 1, &label);
}

#[test]
fn pinned_adopt_with_edit_hosted() {
    pinned_adopt_with_edit(PINNED_SEED + 20);
}

#[test]
fn pinned_adopt_with_edit_list_only() {
    pinned_adopt_with_edit(PINNED_SEED + 21);
}
