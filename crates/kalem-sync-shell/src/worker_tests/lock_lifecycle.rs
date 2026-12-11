use super::*;

#[test]
fn one_worker_per_profile_holds_the_lock_for_the_process() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let remote = tmp.path().join("remote");
    let first = Host::new(&data, &remote, RigOpts::default());
    let barrier = std::sync::Barrier::new(2);
    let (a, b) = std::thread::scope(|scope| {
        let racer = || {
            barrier.wait();
            first.start()
        };
        let one = scope.spawn(racer);
        let two = scope.spawn(racer);
        (one.join().unwrap(), two.join().unwrap())
    });
    assert!(Arc::ptr_eq(&a, &b), "racing starts share one worker");
    assert!(Arc::ptr_eq(&a, &first.start()), "a later start returns it");
    assert!(first.wait_snapshot(|s| s.run == SyncRun::Running));
    let second = Host::new(&data, &remote, RigOpts::default());
    second.start();
    assert!(second.wait_snapshot(|s| s.run
        == SyncRun::Off {
            reason: SyncOffReason::OtherWindow
        }));
    first.slot.shutdown();
    assert!(first.slot.get().is_none(), "quit takes the handle");
    second.slot.get().unwrap().send(Msg::Focus);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        second.snapshot().run,
        SyncRun::Off {
            reason: SyncOffReason::OtherWindow
        },
        "the quit handed the lock back to its slot"
    );
    first.slot.shutdown();
    let respawned = first.start();
    assert!(!Arc::ptr_eq(&a, &respawned), "a None handle respawns");
    assert!(first.wait_snapshot(|s| s.run == SyncRun::Running));
    std::thread::sleep(Duration::from_millis(400));
    second.slot.get().unwrap().send(Msg::Focus);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        second.snapshot().run,
        SyncRun::Off {
            reason: SyncOffReason::OtherWindow
        }
    );
    first.slot.shutdown();
    drop(first);
    std::thread::sleep(Duration::from_millis(200));
    assert_ne!(
        second.snapshot().run,
        SyncRun::Running,
        "nothing but a focus retries once the start retries ran out"
    );
    second.slot.get().unwrap().send(Msg::Focus);
    assert!(second.wait_snapshot(|s| s.run == SyncRun::Running));
    assert_eq!(
        std::fs::metadata(second.paths.lock()).unwrap().len(),
        0,
        "the lock file stays empty"
    );
    second.slot.shutdown();
}

#[test]
fn a_filesystem_without_locks_fails_closed() {
    let mut opts = RigOpts::default();
    opts.tuning.try_lock = |_| {
        Err(std::fs::TryLockError::Error(std::io::Error::from(
            std::io::ErrorKind::Unsupported,
        )))
    };
    let rig = rig(opts);
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    let off = SyncRun::Off {
        reason: SyncOffReason::NoLockSupport,
    };
    assert!(rig.host.wait_snapshot(|s| s.run == off));
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    handle.send(Msg::Focus);
    std::thread::sleep(Duration::from_millis(300));
    let snapshot = rig.host.snapshot();
    assert_eq!(snapshot.run, off);
    assert!(snapshot.book.is_none());
    assert_eq!(rig.host.ops(), 0, "nothing synced");
    assert!(
        rig.host.seen.lock().unwrap().token_threads.is_empty(),
        "nothing read from the keychain"
    );
    rig.host.slot.shutdown();
}

#[test]
fn the_keychain_is_read_on_the_worker() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let seen = rig.host.seen.lock().unwrap();
    assert_eq!(seen.token_threads, vec![Some("kalem-sync".to_owned())]);
    assert!(seen.ops.iter().all(|op| op.door == 0 && op.ok));
    assert!(!seen.ops.is_empty());
    drop(seen);
    rig.host.slot.shutdown();
}

#[test]
fn a_close_runs_the_last_round_then_drops() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let puts = rig.host.count("Put");
    write_scene(&mut project, &id, "Gerimis.\n");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(rig.host.count("Put"), puts);
    let start = Instant::now();
    assert!(
        handle.drain(&project.shared()),
        "the drop came within the bound"
    );
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(
        rig.host.count("Put") > puts,
        "the last round pushed the edit"
    );
    assert!(rig.host.snapshot().book.is_none(), "the driver dropped");
    let ops = rig.host.ops();
    write_scene(&mut project, &id, "Hujan lagi.\n");
    handle.send(Msg::Hint(SyncHint::Hidden));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.host.ops(), ops);
    let (_tmp2, _root2, other, _) = book("Lain");
    assert!(handle.drain(&other.shared()));
    rig.host.slot.shutdown();
}

#[test]
fn past_the_bound_the_door_is_cancelled_and_rebuilt() {
    let mut opts = RigOpts::default();
    opts.tuning.close = Duration::from_millis(300);
    let rig = rig(opts);
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let entered = rig.host.gate.arm();
    write_scene(&mut project, &id, "Gerimis.\n");
    handle.send(Msg::Hint(SyncHint::SceneSwitch {
        node_id: id.clone(),
    }));
    entered
        .recv_timeout(PATIENCE)
        .expect("the worker enters the op");
    let ops = rig.host.ops();
    let start = Instant::now();
    assert!(
        !handle.drain(&project.shared()),
        "the drain waited out its bound"
    );
    let took = start.elapsed();
    assert!(took >= Duration::from_millis(290) && took < Duration::from_secs(2));
    assert!(
        rig.host.wait_snapshot(|s| s.book.is_none()),
        "the driver drops once the cancelled op ends"
    );
    {
        let seen = rig.host.seen.lock().unwrap();
        assert!(
            seen.doors[0].is_cancelled(),
            "the door in use was cancelled"
        );
        assert_eq!(seen.ops.len(), ops, "no op started past the deadline");
        assert!(!seen.ops[ops - 1].ok, "the cancelled op failed");
    }
    rig.host.gate.release();
    rig.host.clock.advance(15 * 60_000);
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        rig.host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Ok))
    );
    handle.send(Msg::Hint(SyncHint::Hidden));
    assert!(wait_for(PATIENCE, || rig.host.ops() > ops));
    std::thread::sleep(Duration::from_millis(200));
    let seen = rig.host.seen.lock().unwrap();
    assert_eq!(seen.doors.len(), 2, "one fresh door");
    assert!(seen.doors[0].is_cancelled());
    assert!(!seen.doors[1].is_cancelled(), "the fresh door is unset");
    let after = &seen.ops[ops..];
    assert!(
        after
            .iter()
            .all(|op| op.door == 1 && !op.door_cancelled && op.ok),
        "every later op sends on the fresh door"
    );
    drop(seen);
    rig.host.slot.shutdown();
}

#[test]
fn a_closed_book_is_dropped_and_never_opened() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let shared = project.shared();
    project.close().unwrap();
    handle.send(Msg::Wake);
    assert!(rig.host.wait_snapshot(|s| s.book.is_none()));
    let ops = rig.host.ops();
    handle.send(Msg::Open {
        shared,
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    std::thread::sleep(Duration::from_millis(300));
    assert!(rig.host.snapshot().book.is_none());
    assert_eq!(rig.host.ops(), ops);
    rig.host.slot.shutdown();
}

#[test]
fn quit_drains_then_ends_the_thread() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let puts = rig.host.count("Put");
    write_scene(&mut project, &id, "Gerimis.\n");
    std::thread::sleep(Duration::from_millis(200));
    let start = Instant::now();
    rig.host.slot.shutdown();
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(rig.host.count("Put") > puts, "quit's drain pushed the edit");
    assert!(rig.host.slot.get().is_none());
    rig.host.slot.shutdown();
    assert!(
        rig.host.seen.lock().unwrap().doors[0].is_cancelled(),
        "quit leaves the door cancelled"
    );
}

#[test]
fn quit_while_the_live_channel_reads_still_pushes_the_edit() {
    let tickets = ticket_stub();
    let ws = super::stub::WsStub::start(|mut script| {
        script.send(&hello("{}"));
        script.park();
    });
    let mut config = live_config();
    config.read = Duration::from_millis(200);
    let rig = rig(RigOpts {
        tuning: Tuning {
            live_tick: Duration::from_millis(5),
            ..fast_tuning()
        },
        live: Some(LiveSpec {
            ticket_base: tickets.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config,
        }),
        ..RigOpts::default()
    });
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    assert!(wait_for(PATIENCE, || ws.connections() == 1));
    let handle = rig.host.slot.get().unwrap();
    let puts = rig.host.count("Put");
    write_scene(&mut project, &id, "Gerimis.\n");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.host.count("Put"), puts, "the edit is not due yet");
    assert!(
        wait_for(PATIENCE, || handle.phase() == super::worker::PHASE_READ),
        "the worker reads the open socket"
    );
    rig.host.slot.shutdown();
    assert!(
        rig.host.count("Put") > puts,
        "quit during reads still pushed the edit"
    );
}

#[test]
fn a_worker_that_panics_comes_back_on_the_next_start() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    let first = rig.host.start();
    assert!(rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    let session = first.snapshot().worker_session;
    assert_ne!(session, 0);
    rig.host.panic_token.store(true, Ordering::SeqCst);
    sign_in(&first, ACCOUNT);
    first.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        wait_for(PATIENCE, || rig.host.emits.lock().unwrap().iter().any(
            |(_, snapshot)| {
                snapshot.worker_session == session
                    && snapshot.run
                        == SyncRun::Off {
                            reason: SyncOffReason::NotStarted,
                        }
            }
        )),
        "a panicked worker tells the page it stopped"
    );
    assert!(wait_for(PATIENCE, || !Arc::ptr_eq(
        &first,
        &rig.host.start()
    )));
    let again = rig.host.start();
    assert!(!Arc::ptr_eq(&first, &again), "the dead worker is replaced");
    open_and_settle_on(&again, &rig.host, &project);
    assert_eq!(again.snapshot().run, SyncRun::Running);
    assert_ne!(again.snapshot().worker_session, session);
    rig.host.slot.shutdown();
}

#[test]
fn no_worker_starts_while_a_quit_waits() {
    let mut opts = RigOpts::default();
    opts.tuning.close = Duration::from_secs(1);
    let rig = rig(opts);
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let entered = rig.host.gate.arm();
    write_scene(&mut project, &id, "Gerimis.\n");
    handle.send(Msg::Hint(SyncHint::SceneSwitch {
        node_id: id.clone(),
    }));
    entered
        .recv_timeout(PATIENCE)
        .expect("the worker enters the op");
    std::thread::scope(|scope| {
        let quit = scope.spawn(|| rig.host.slot.shutdown());
        std::thread::sleep(Duration::from_millis(300));
        assert!(!quit.is_finished(), "the quit waits out its drain");
        assert!(
            rig.host
                .slot
                .start(|| Some(rig.host.start_parts()))
                .is_none(),
            "no start while the quit waits"
        );
        quit.join().unwrap();
    });
    rig.host.gate.release();
    let again = rig.host.start();
    assert!(!Arc::ptr_eq(&handle, &again));
    assert!(rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    rig.host.slot.shutdown();
}

#[derive(Default)]
pub(super) struct GateFs {
    pub(super) armed: AtomicBool,
    pub(super) entered: Mutex<Option<mpsc::Sender<()>>>,
    pub(super) released: AtomicBool,
}

impl GateFs {
    fn block(&self, path: &Path) {
        let big = path.file_name().is_some_and(|n| n == "big.bin");
        if !big || !self.armed.load(Ordering::SeqCst) {
            return;
        }
        if let Some(tx) = self.entered.lock().unwrap().take() {
            let _ = tx.send(());
        }
        let start = Instant::now();
        while !self.released.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl ProjectFs for GateFs {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.block(path);
        StdFs.read(path)
    }
    fn read_max(&self, path: &Path, max: u64) -> std::io::Result<Vec<u8>> {
        self.block(path);
        StdFs.read_max(path, max)
    }
    fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        StdFs.write_synced(path, data)
    }
    fn rename_once(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        StdFs.rename_once(from, to)
    }
    fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
        StdFs.sync_dir(dir)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        StdFs.create_dir_all(path)
    }
    fn append(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        StdFs.append(path, data)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>> {
        StdFs.list(dir)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_dir(path)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Option<Entry>> {
        StdFs.stat(path)
    }
    fn is_link(&self, path: &Path) -> std::io::Result<bool> {
        StdFs.is_link(path)
    }
    fn remove_link(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_link(path)
    }
    fn watch(&self, root: &Path, on_change: WatchFn) -> std::io::Result<WatchGuard> {
        StdFs.watch(root, on_change)
    }
}

#[test]
#[ignore = "timing: the 5 s close bound"]
fn timing_the_close_returns_within_its_bound_with_the_worker_stuck() {
    let rig = rig(RigOpts {
        tuning: Tuning {
            close: super::worker::CLOSE_BOUND,
            ..fast_tuning()
        },
        ..RigOpts::default()
    });
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    drop(Project::create(&root, "Kitab").unwrap());
    std::fs::write(root.join("big.bin"), vec![7u8; 2 * 1024 * 1024]).unwrap();
    let fs = Arc::new(GateFs::default());
    let (tx, entered) = mpsc::channel();
    *fs.entered.lock().unwrap() = Some(tx);
    fs.armed.store(true, Ordering::SeqCst);
    let project = Project::open_with(fs.clone(), &root).unwrap();
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    entered
        .recv_timeout(PATIENCE)
        .expect("the worker's scan reaches the large file");
    let ops = rig.host.ops();
    let start = Instant::now();
    let drained = handle.drain(&project.shared());
    project.close().unwrap();
    let took = start.elapsed();
    assert!(!drained, "the stuck worker could not drop in time");
    assert!(
        took >= Duration::from_millis(4_900) && took < Duration::from_millis(6_000),
        "the close took {took:?}, not the 5 s bound"
    );
    fs.released.store(true, Ordering::SeqCst);
    assert!(rig.host.wait_snapshot(|s| s.book.is_none()));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.host.ops(), ops, "no op started past the deadline");
    rig.host.slot.shutdown();
}

#[test]
fn no_op_starts_past_the_deadline_after_a_long_local_turn() {
    let mut opts = RigOpts::default();
    opts.tuning.close = Duration::from_millis(300);
    let rig = rig(opts);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    drop(Project::create(&root, "Kitab").unwrap());
    std::fs::write(root.join("big.bin"), vec![7u8; 2 * 1024 * 1024]).unwrap();
    let fs = Arc::new(GateFs::default());
    let (tx, entered) = mpsc::channel();
    *fs.entered.lock().unwrap() = Some(tx);
    fs.armed.store(true, Ordering::SeqCst);
    let project = Project::open_with(fs.clone(), &root).unwrap();
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    entered
        .recv_timeout(PATIENCE)
        .expect("the worker's scan reaches the large file");
    let ops = rig.host.ops();
    assert!(
        !handle.drain(&project.shared()),
        "the drain waited out its bound"
    );
    fs.released.store(true, Ordering::SeqCst);
    assert!(rig.host.wait_snapshot(|s| s.book.is_none()));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.host.ops(), ops, "the round's ops were never sent");
    let reopened = Project::open(&root).unwrap();
    handle.send(Msg::Open {
        shared: reopened.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    rig.host.clock.advance(15 * 60_000);
    handle.send(Msg::Wake);
    assert!(wait_for(PATIENCE, || rig.host.count("Put") > 0));
    drop(project);
    rig.host.slot.shutdown();
}

#[test]
#[ignore = "timing: the 12 s quit bound"]
fn timing_quit_under_a_stalled_handshake_joins_within_the_bound() {
    use std::io::Read;
    let tickets = ticket_stub();
    let ws = super::stub::WsStub::start_raw(|mut stream| {
        let mut head = [0u8; 4096];
        let _ = stream.read(&mut head);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(40)));
        let mut rest = [0u8; 1024];
        loop {
            match stream.read(&mut rest) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
        }
    });
    let mut config = live_config();
    config.connect = Duration::from_secs(10);
    config.connect_deadline = Duration::from_secs(30);
    let rig = rig(RigOpts {
        tuning: Tuning {
            close: super::worker::CLOSE_BOUND,
            quit: super::worker::QUIT_BOUND,
            ..fast_tuning()
        },
        live: Some(LiveSpec {
            ticket_base: tickets.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config,
        }),
        ..RigOpts::default()
    });
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        wait_for(PATIENCE, || ws.connections() == 1),
        "the handshake starts"
    );
    std::thread::sleep(Duration::from_secs(6));
    let start = Instant::now();
    rig.host.slot.shutdown();
    let took = start.elapsed();
    assert!(
        took < super::worker::QUIT_BOUND,
        "quit took {took:?}, past the 12 s bound"
    );
    let again = rig.host.start();
    assert!(rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    drop(again);
    rig.host.slot.shutdown();
}

#[test]
#[ignore = "timing: the edit-to-round latency"]
fn timing_an_edit_reaches_the_remote_one_push_delay_later() {
    let rig = rig(RigOpts {
        wall_clock: true,
        ..RigOpts::default()
    });
    let (_tmp, _root, mut project, id) = book("Kitab");
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        rig.host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.last_settled.is_some()))
    );
    std::thread::sleep(Duration::from_millis(500));
    let puts = rig.host.count("Put");
    let start = Instant::now();
    write_scene(&mut project, &id, "Gerimis.\n");
    let idle = Duration::from_millis(kalem_sync_engine::sched::PUSH_IDLE_MS);
    assert!(
        wait_for(idle + Duration::from_secs(5), || rig.host.count("Put")
            > puts),
        "the edit pushed within the push delay"
    );
    let took = start.elapsed();
    assert!(
        took >= idle - Duration::from_millis(500),
        "the edit waited its push delay ({took:?})"
    );
    rig.host.slot.shutdown();
}
