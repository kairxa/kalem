use super::*;

#[test]
fn hints_make_their_scenes_due_now() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let puts = rig.host.count("Put");
    write_scene(&mut project, &id, "Gerimis.\n");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.host.count("Put"), puts, "an edit alone waits its 10 s");
    handle.send(Msg::Hint(SyncHint::SceneSwitch {
        node_id: "nosuchnode".into(),
    }));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.host.count("Put"), puts, "an unknown scene is dropped");
    handle.send(Msg::Hint(SyncHint::SceneSwitch {
        node_id: id.clone(),
    }));
    assert!(
        wait_for(PATIENCE, || rig.host.count("Put") > puts),
        "the switched-to scene pushes now"
    );
    let puts = rig.host.count("Put");
    add_scene(&mut project, "Kedatangan", "Pagi.\n");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.host.count("Put"), puts, "the new scene waits");
    handle.send(Msg::Hint(SyncHint::Hidden));
    assert!(
        wait_for(PATIENCE, || rig.host.count("Put") > puts),
        "a hide pushes everything now"
    );
    rig.host.slot.shutdown();
}

#[test]
fn retry_goes_through_the_driver_one_tap_a_minute() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let fetches = rig.host.count("Changes");
    handle.send(Msg::Retry);
    assert!(
        wait_for(PATIENCE, || rig.host.count("Changes") > fetches),
        "a counted tap forces a fetch"
    );
    std::thread::sleep(Duration::from_millis(300));
    let fetches = rig.host.count("Changes");
    handle.send(Msg::Retry);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(
        rig.host.count("Changes"),
        fetches,
        "a second tap in the minute counts nothing"
    );
    rig.host.clock.advance(61_000);
    handle.send(Msg::Retry);
    assert!(
        wait_for(PATIENCE, || rig.host.count("Changes") > fetches),
        "a tap a minute later counts"
    );
    rig.host.slot.shutdown();
}

#[test]
fn the_lanes_never_wait_for_the_worker() {
    let rig = rig(RigOpts::default());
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
    let (tx, rx) = mpsc::channel();
    let lane = Arc::clone(&handle);
    std::thread::spawn(move || {
        let start = Instant::now();
        let snapshot = lane.snapshot();
        lane.send(Msg::Focus);
        let _ = tx.send((start.elapsed(), snapshot));
    });
    let (took, snapshot) = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("the lanes answered while the worker was busy");
    assert!(took < Duration::from_millis(500));
    assert_eq!(snapshot.run, SyncRun::Running);
    rig.host.gate.release();
    rig.host.slot.shutdown();
}

#[test]
fn the_status_event_is_debounced() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    std::thread::sleep(Duration::from_millis(400));
    let emits = rig.host.emits.lock().unwrap().clone();
    assert!(!emits.is_empty(), "a change emits");
    for pair in emits.windows(2) {
        assert!(
            pair[1].0.duration_since(pair[0].0) >= Duration::from_millis(180),
            "at most one emit per window"
        );
    }
    assert_eq!(
        emits.last().map(|(_, s)| s.clone()),
        Some(rig.host.snapshot()),
        "the last emit is the snapshot as it stands"
    );
    let before = rig.host.emits.lock().unwrap().len();
    let session = rig.host.snapshot().worker_session;
    rig.host.slot.shutdown();
    let emits = rig.host.emits.lock().unwrap();
    assert_eq!(emits.len(), before + 1, "quit only emits its exit");
    assert_eq!(emits.last().unwrap().1.worker_session, session);
    assert_eq!(
        emits.last().unwrap().1.run,
        SyncRun::Off {
            reason: SyncOffReason::NotStarted
        }
    );
}

#[test]
fn a_fast_disable_emits_its_completion_count() {
    let rig = rig(RigOpts::default());
    let (_tmp, root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let (_closed, closed_root, _project, _id) = book("Closed book");
    assert_ne!(root, closed_root);
    assert!(wait_for(PATIENCE, || rig
        .host
        .emits
        .lock()
        .unwrap()
        .last()
        .is_some_and(|(_, snap)| *snap == handle.snapshot())));

    for done in 1..=2 {
        let before = rig.host.emits.lock().unwrap().len();
        handle.send(Msg::Disable {
            request: None,
            key: store::root_key(&closed_root),
            shared: None,
        });
        assert!(wait_for(PATIENCE, || rig.host.emits.lock().unwrap()
            [before..]
            .iter()
            .any(|(_, snapshot)| snapshot.enable_done == done)));
        let emits = rig.host.emits.lock().unwrap();
        assert!(emits[before..].iter().all(|(_, snapshot)| {
            matches!(snapshot.enable, kalem_core::sync_model::SyncEnable::Idle)
                && snapshot.fetch_done == 0
        }));
    }

    let before = rig.host.emits.lock().unwrap().len();
    handle.send(Msg::FetchBook {
        book: None,
        folder: closed_root.to_string_lossy().into_owned(),
    });
    assert!(wait_for(PATIENCE, || rig.host.emits.lock().unwrap()
        [before..]
        .iter()
        .any(|(_, snapshot)| snapshot.fetch_done == 1)));
    let emits = rig.host.emits.lock().unwrap();
    assert!(emits[before..].iter().all(|(_, snapshot)| {
        !matches!(
            snapshot.fetch,
            kalem_core::sync_model::SyncFetch::Fetching { .. }
        ) && snapshot.enable_done == 2
    }));
    assert!(matches!(
        emits.last().unwrap().1.fetch,
        kalem_core::sync_model::SyncFetch::Failed { .. }
    ));
    drop(emits);
    rig.host.slot.shutdown();
}

#[test]
fn the_first_request_reserves_today_s_block_first() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let bytes = std::fs::read(rig.host.paths.device(ACCOUNT).unwrap()).unwrap();
    let device = DeviceState::parse(&bytes).unwrap();
    let day = device.day.expect("a day bound before the first request");
    assert_eq!(day.utc_day, store::utc_day(rig.host.clock.now()));
    assert!(day.reserved >= store::RESERVE_BLOCK);
    assert!(
        day.reserved > rig.host.ops() as u64,
        "the bound covers every request sent"
    );
    assert_eq!(
        rig.host.seen.lock().unwrap().keys_saw_day,
        vec![true],
        "the keys' read came after the block was on disk"
    );
    rig.host.slot.shutdown();
}

#[test]
fn cutoff_and_resume_spend_two_driver_requests_and_reserve_the_range() {
    use kalem_sync_engine::hosted::objects::VAULT_EPOCH_HEADER;
    use kalem_sync_engine::model::Lane;

    const HASH: &str = "84d89877f0d4041efb6bf91a16f0248f2fd573e6af05c19f96bedb9f882f7882";
    struct Read {
        range: Option<String>,
        at: Millis,
        used: u64,
        reserved: u64,
        pace: u64,
        bytes: u64,
    }

    let rig = rig(RigOpts {
        hosted_vault: true,
        ..RigOpts::default()
    });
    let reads = Arc::new(Mutex::new(Vec::<Read>::new()));
    let observed = Arc::clone(&reads);
    let device = rig.host.paths.device(ACCOUNT).unwrap();
    let slot = Arc::clone(&rig.host.slot);
    let clock = rig.host.clock.clone();
    let hold_writes = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let hold_writes_stub = Arc::clone(&hold_writes);
    let stub = stub::Stub::start(move |req| {
        if req.method != "GET" {
            let (lock, cvar) = &*hold_writes_stub;
            let mut released = lock.lock().unwrap();
            while !*released {
                released = cvar.wait(released).unwrap();
            }
            return stub::Answer::disconnect();
        }
        let now = clock.now();
        let gov = slot
            .govs()
            .get(ACCOUNT)
            .expect("the worker has its account governor");
        let image = DeviceState::parse(&std::fs::read(&device).unwrap()).unwrap();
        let reserved = image.day.unwrap().reserved;
        if req.path.contains("/changes?") {
            gov.lock().resume_day(
                now,
                store::utc_day(now),
                reserved - store::RESERVE_MARGIN - 2,
            );
            let feed = serde_json::json!({
                "changes": [{
                    "key": "f/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                    "version": "7",
                    "size": 10,
                    "hash": HASH,
                    "parts": 1,
                    "modified": now.as_u64(),
                }],
                "cursor": "one",
                "more": false,
            });
            return stub::Answer::json(200, &feed.to_string())
                .header(VAULT_EPOCH_HEADER, "epoch-1");
        }
        assert!(req.path.ends_with("/o/f/aaaaaaaaaaaaaaaaaaaaaaaaaa"));
        let range = req.header("range");
        let gov = gov.lock();
        let (pace, bytes) = gov.transport_budgets_for_test(now);
        observed.lock().unwrap().push(Read {
            range: range.map(str::to_owned),
            at: now,
            used: gov.day_used(now),
            reserved,
            pace,
            bytes,
        });
        let answer = if range.is_none() {
            stub::Answer::status(200)
                .body(b"0123456789".to_vec())
                .truncate_after(4)
        } else {
            stub::Answer::status(206)
                .header("Content-Range", "bytes 4-9/10")
                .body(b"456789".to_vec())
        };
        answer
            .header("ETag", "\"7\"")
            .header("Kalem-Parts", "1")
            .header("Kalem-Hash", HASH)
            .header(VAULT_EPOCH_HEADER, "epoch-1")
    });
    struct ReleaseOnDrop(Arc<(Mutex<bool>, std::sync::Condvar)>);
    impl Drop for ReleaseOnDrop {
        fn drop(&mut self) {
            *self.0.0.lock().unwrap() = true;
            self.0.1.notify_all();
        }
    }
    let release_writes = ReleaseOnDrop(Arc::clone(&hold_writes));
    rig.host.set_door_base(stub.base());
    let (_tmp, _root, project, _) = book("Kitab");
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
    assert!(wait_for(PATIENCE, || !reads.lock().unwrap().is_empty()));
    let gov = rig.host.slot.govs().get(ACCOUNT).unwrap();
    let now = rig.host.clock_now();
    assert!(wait_for(PATIENCE, || {
        let resumed = reads.lock().unwrap().len() > 1;
        resumed || gov.lock().wait_until(now, Lane::Reads).is_some()
    }));
    assert_eq!(
        reads.lock().unwrap().len(),
        1,
        "the cut is reported before any resume"
    );
    let (wake, used_after_cut, pace_after_cut, bytes_after_cut) = {
        let gov = gov.lock();
        let (pace, bytes) = gov.transport_budgets_for_test(now);
        (
            gov.wait_until(now, Lane::Reads).unwrap(),
            gov.day_used(now),
            pace,
            bytes,
        )
    };
    {
        let reads = reads.lock().unwrap();
        let first = &reads[0];
        assert!(first.range.is_none());
        assert_eq!(first.at, now);
        assert_eq!(used_after_cut, first.used + 1);
        assert_eq!(pace_after_cut, first.pace - 1_000);
        assert_eq!(bytes_after_cut, first.bytes - 10);
        assert_eq!(first.reserved - first.used, store::RESERVE_MARGIN + 1);
    }
    let delay = wake.as_u64() - now.as_u64();
    assert!((1_600..=2_400).contains(&delay));

    rig.host.clock.advance(delay - 1);
    handle.refresh();
    assert!(!wait_for(Duration::from_millis(150), || reads
        .lock()
        .unwrap()
        .len()
        > 1));
    rig.host.clock.advance(1);
    handle.refresh();
    assert!(wait_for(PATIENCE, || gov.lock().day_used(wake) == used_after_cut + 1));

    let (pace, bytes) = gov.lock().transport_budgets_for_test(wake);
    {
        let reads = reads.lock().unwrap();
        assert_eq!(reads.len(), 2);
        let resume = &reads[1];
        assert_eq!(resume.range.as_deref(), Some("bytes=4-"));
        assert_eq!(resume.at, wake);
        assert_eq!(resume.used, used_after_cut);
        assert_eq!(resume.reserved, reads[0].reserved + store::RESERVE_BLOCK);
        assert!(resume.reserved > resume.used);
        assert_eq!(pace, resume.pace - 1_000);
        assert_eq!(bytes, bytes_after_cut - 6);
    }
    drop(release_writes);
    rig.host.slot.shutdown();
}

#[test]
fn a_block_that_does_not_save_holds_the_requests() {
    let rig = rig(RigOpts::default());
    let device_path = rig.host.paths.device(ACCOUNT).unwrap();
    std::fs::create_dir_all(device_path.parent().unwrap()).unwrap();
    let image = DeviceState {
        device: DeviceId::parse("devaaaaa").unwrap(),
        floor: 0,
        day: None,
        hosted_device_id: None,
    };
    std::fs::write(&device_path, image.to_json()).unwrap();
    *rig.host.store_fs.fail_device.lock().unwrap() = Some(std::io::ErrorKind::Other);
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
    assert!(rig.host.wait_snapshot(|s| {
        s.book.as_ref().is_some_and(|b| {
            b.keys == SyncKeys::Ok
                && b.state_not_saved
                && b.state_error == Some(SyncStateError::Other)
        })
    }));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        rig.host.ops(),
        0,
        "nothing goes out past what the file covers"
    );
    rig.host.slot.shutdown();
}
