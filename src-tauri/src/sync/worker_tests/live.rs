use super::*;
use kalem_sync_engine::hosted::account::account_from_text;

pub(super) const LIVE_ACCOUNT: &str = r#"{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"trial","trialUntil":1893500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1894709600000,"notice":null,"paused":[],"limits":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"usage":{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}"#;

pub(super) fn hello(vaults: &str) -> String {
    format!(r#"{{"t":"hello","vaults":{vaults},"account":{LIVE_ACCOUNT},"notices":"r7"}}"#)
}

pub(super) fn ticket_stub() -> super::stub::Stub {
    super::stub::Stub::start(|seen| {
        if seen.method == "POST" && seen.path == "/v1/live/ticket" {
            super::stub::Answer::json(200, r#"{"ticket":"tk-2b3"}"#)
        } else {
            super::stub::Answer::status(404)
        }
    })
}

pub(super) fn live_config() -> LiveConfig {
    LiveConfig {
        backoff_base: Duration::from_millis(100),
        backoff_cap: Duration::from_millis(800),
        open_reset: Duration::from_millis(500),
        ping_min: Duration::from_secs(45),
        ping_max: Duration::from_secs(55),
        pong_grace: Duration::from_secs(150),
        replaced_wait: Duration::from_secs(300),
        connect: Duration::from_secs(2),
        connect_deadline: Duration::from_secs(5),
        read: Duration::from_millis(10),
        foreground_delay: Duration::ZERO,
    }
}

#[test]
fn enable_emits_before_the_first_live_read_finishes() {
    use crate::core::sync_model::SyncEnable;

    let tickets = ticket_stub();
    let (connected, first_read) = mpsc::channel();
    let (release, blocked) = mpsc::channel::<()>();
    let blocked = Mutex::new(blocked);
    let ws = super::stub::WsStub::start(move |mut socket| {
        socket.send(&hello("{}"));
        let _ = connected.send(());
        let _ = blocked.lock().unwrap().recv_timeout(PATIENCE);
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: tickets.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: LiveConfig {
                read: Duration::from_secs(10),
                ..live_config()
            },
        }),
        ..RigOpts::default()
    });
    let (_tmp, root, project, _id) = book("Kitab");
    let shared = project.shared();
    let (project_id, title) = shared.sync_book();
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    let start = rig.host.clock_now().as_u64();
    handle.send(Msg::Enable {
        fresh_binding: false,
        key: store::root_key(&root),
        book: Some(worker::OpenBook {
            shared,
            project_id,
            title,
        }),
        request: Some("fresh-enable".to_owned()),
        allow_upload: false,
    });
    let completed = |snap: &SyncSnapshot| {
        snap.enable_request.as_deref() == Some("fresh-enable")
            && snap.enable == SyncEnable::NeedsUpload
    };
    first_read.recv_timeout(PATIENCE).expect("live connected");
    rig.host.clock.advance(8_001);
    let published_in_time = completed(&handle.snapshot());
    let emitted_in_time = rig
        .host
        .emits
        .lock()
        .unwrap()
        .iter()
        .any(|(_, snap)| completed(snap));
    drop(release);
    assert!(
        rig.host.wait_snapshot(completed),
        "discovery found no vault"
    );
    rig.host.slot.shutdown();
    assert!(
        published_in_time && emitted_in_time,
        "upload question overdue at {}ms (published: {published_in_time}, emitted: {emitted_in_time})",
        rig.host.clock_now().as_u64() - start
    );
}

#[test]
fn the_live_channel_fans_out_and_focus_reaches_it() {
    let tickets = ticket_stub();
    let conns = Arc::new(AtomicU64::new(0));
    let (moved_tx, moved_rx) = mpsc::channel::<()>();
    let moved_rx = Arc::new(Mutex::new(moved_rx));
    let ws = super::stub::WsStub::start({
        let conns = Arc::clone(&conns);
        move |mut script| {
            if conns.fetch_add(1, Ordering::SeqCst) == 0 {
                script.send(&hello("{}"));
                let _ = moved_rx.lock().unwrap().recv_timeout(PATIENCE);
                script.send(&format!(
                    r#"{{"t":"changed","vault":"{RPID}","cursor":"c2","by":"d"}}"#
                ));
                script.send(r#"{"t":"changed","vault":"bbbbbbbbbbbbbbbbbbbbbbbbbb","cursor":"c3","by":"d"}"#);
                std::thread::sleep(Duration::from_millis(300));
                script.close_and_drain(4002);
            } else {
                script.send(&hello("{}"));
                script.park();
            }
        }
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: tickets.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: live_config(),
        }),
        ..RigOpts::default()
    });
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    assert!(wait_for(PATIENCE, || ws.connections() == 1));
    let fetches = rig.host.count("Changes");
    moved_tx.send(()).unwrap();
    let handle = rig.host.slot.get().unwrap();
    let start = Instant::now();
    let mut advanced = 0u64;
    while rig.host.count("Changes") == fetches {
        assert!(start.elapsed() < PATIENCE, "the driven vault never fetched");
        rig.host.clock.advance(100);
        advanced += 100;
        handle.send(Msg::Wake);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(advanced >= 1_200, "the hint delay held ({advanced} ms)");
    assert_eq!(ws.connections(), 1, "the 4002 wait holds with no focus");
    assert!(
        wait_for(PATIENCE, || {
            handle.send(Msg::Focus);
            ws.connections() == 2
        }),
        "focus ends the 4002 wait at once"
    );
    rig.host.slot.shutdown();
}

#[test]
fn the_live_account_message_refreshes_the_cached_deletion_day() {
    let tickets = ticket_stub();
    let (go_tx, go_rx) = mpsc::channel::<()>();
    let go_rx = Arc::new(Mutex::new(go_rx));
    let ws = super::stub::WsStub::start({
        let go_rx = Arc::clone(&go_rx);
        move |mut script| {
            script.send(r#"{"t":"hello","vaults":{},"account":null,"notices":"r7"}"#);
            let _ = go_rx.lock().unwrap().recv_timeout(PATIENCE);
            script.send(&format!(r#"{{"t":"account","account":{LIVE_ACCOUNT}}}"#));
            script.park();
        }
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: tickets.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: live_config(),
        }),
        ..RigOpts::default()
    });
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    assert!(wait_for(PATIENCE, || ws.connections() == 1));
    let handle = rig.host.slot.get().unwrap();
    let past = rig.host.clock_now().as_u64() - 86_400_000;
    let stale = account_from_text(LIVE_ACCOUNT).expect("the trial parses");
    let seq = rig.host.slot.govs().seed_view(ACCOUNT, &stale);
    Feed::delete_on(handle.as_ref(), ACCOUNT, Some(past), seq);
    rig.host
        .slot
        .govs()
        .get(ACCOUNT)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::Unauthorized);
    handle.refresh();
    assert!(
        rig.host.wait_snapshot(|s| s.deleted_on == Some(past)),
        "the stale day reads deleted under the 401"
    );
    go_tx.send(()).unwrap();
    assert!(
        rig.host.wait_snapshot(|s| s
            .stop
            .as_ref()
            .is_some_and(|stop| *stop == SyncStop::Unauthorized)
            && s.deleted_on.is_none()),
        "the live view clears the stale deleted"
    );
    rig.host.slot.shutdown();
}

#[test]
fn the_live_ticket_clears_the_offline_streak() {
    let tickets = ticket_stub();
    let (go_tx, go_rx) = mpsc::channel::<()>();
    let go_rx = Arc::new(Mutex::new(go_rx));
    let visits = Arc::new(AtomicUsize::new(0));
    let ws = super::stub::WsStub::start({
        let go_rx = Arc::clone(&go_rx);
        let visits = Arc::clone(&visits);
        move |mut script| {
            script.send(r#"{"t":"hello","vaults":{},"account":null,"notices":"r7"}"#);
            if visits.fetch_add(1, Ordering::SeqCst) == 0 {
                let _ = go_rx.lock().unwrap().recv_timeout(PATIENCE);
                script.close_and_drain(1012);
            } else {
                script.park();
            }
        }
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: tickets.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: live_config(),
        }),
        ..RigOpts::default()
    });
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    assert!(wait_for(PATIENCE, || ws.connections() == 1));
    let handle = rig.host.slot.get().unwrap();
    rig.host.net_down.store(true, Ordering::SeqCst);
    let puts = rig.host.count("Put");
    write_scene(&mut project, &id, "Gerimis turun.\n");
    assert!(
        advance_until(&rig.host, &handle, || rig.host.count("Put") > puts),
        "the edit attempts its push"
    );
    let puts = rig.host.count("Put");
    write_scene(&mut project, &id, "Gerimis deras.\n");
    assert!(
        advance_until(&rig.host, &handle, || rig.host.count("Put") > puts),
        "the retry attempts its push"
    );
    let (done, heard) = mpsc::channel();
    handle.send(Msg::Close {
        shared: project.shared(),
        deadline: Instant::now() + Duration::from_secs(5),
        done,
    });
    heard.recv_timeout(PATIENCE).expect("the close is heard");
    go_tx.send(()).unwrap();
    assert!(
        advance_until(&rig.host, &handle, || ws.connections() == 2),
        "the channel reconnects"
    );
    rig.host.clock.advance(61_000);
    handle.refresh();
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !rig.host.snapshot().offline,
        "the passing ticket cleared the streak"
    );
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn two_lost_polls_minutes_apart_never_read_offline() {
    let doors = super::stub::Stub::start(|seen| {
        if seen.method == "POST" && seen.path == "/v1/live/ticket" {
            return super::stub::Answer::json(200, r#"{"ticket":"tk-2b3"}"#);
        }
        if seen.method == "GET" && seen.path.starts_with("/v1/vaults") {
            return super::stub::Answer::json(500, r#"{"error":"internal"}"#);
        }
        panic!("unexpected {} {}", seen.method, seen.path)
    });
    let ws = super::stub::WsStub::start(|mut script| {
        script.send(r#"{"t":"hello","vaults":{},"account":null,"notices":"r7"}"#);
        script.park();
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: doors.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: live_config(),
        }),
        polls: true,
        door_base: Some(doors.base().to_owned()),
        ..RigOpts::default()
    });
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    assert!(wait_for(PATIENCE, || ws.connections() == 1));
    let handle = rig.host.slot.get().unwrap();
    rig.host.net_down.store(true, Ordering::SeqCst);
    let polls = || {
        doors
            .seen()
            .iter()
            .filter(|s| s.path.starts_with("/v1/vaults"))
            .count()
    };
    rig.host.clock.advance(61_000);
    handle.refresh();
    assert!(wait_for(PATIENCE, || polls() == 1), "the first poll blips");
    rig.host.clock.advance(61_000);
    handle.refresh();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(polls(), 1, "no down-cadence poll: the channel is up");
    rig.host.clock.advance(14 * 60_000);
    handle.refresh();
    assert!(wait_for(PATIENCE, || polls() == 2), "the second poll blips");
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !rig.host.snapshot().offline,
        "two blips fifteen minutes apart read online"
    );
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn the_failing_ticket_feeds_the_offline_streak() {
    let tickets = super::stub::Stub::start(|seen| {
        if seen.method == "POST" && seen.path == "/v1/live/ticket" {
            return super::stub::Answer::json(500, r#"{"error":"internal"}"#);
        }
        super::stub::Answer::status(404)
    });
    let ws = super::stub::WsStub::start(|mut script| {
        script.park();
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: tickets.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: live_config(),
        }),
        ..RigOpts::default()
    });
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    assert_eq!(ws.connections(), 0, "no ticket, no socket");
    let (done, heard) = mpsc::channel();
    handle.send(Msg::Close {
        shared: project.shared(),
        deadline: Instant::now() + Duration::from_secs(5),
        done,
    });
    heard.recv_timeout(PATIENCE).expect("the close is heard");
    let attempts = || {
        tickets
            .seen()
            .iter()
            .filter(|s| s.path == "/v1/live/ticket")
            .count()
    };
    let ops = rig.host.ops();
    let before = attempts();
    assert!(
        advance_until(&rig.host, &handle, || attempts() > before),
        "the ticket fails again past the close"
    );
    let before = attempts();
    rig.host.clock.advance(61_000);
    handle.refresh();
    assert!(
        advance_until(&rig.host, &handle, || attempts() > before),
        "the ticket fails again a minute on"
    );
    assert!(
        rig.host.wait_snapshot(|s| s.offline),
        "two failing tickets across a minute read offline"
    );
    assert_eq!(rig.host.ops(), ops, "nothing else sent in the window");
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn a_remote_op_runs_at_a_fresh_reading() {
    let rig = rig(RigOpts::default());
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
    let before = rig.host.ops();
    rig.host.clock.advance(60_000);
    fs.released.store(true, Ordering::SeqCst);
    assert!(wait_for(PATIENCE, || rig.host.ops() > before));
    let op = rig.host.seen.lock().unwrap().ops[before].clone();
    assert!(
        op.at >= T0 + 60_000,
        "the op after the long scan ran at a fresh reading"
    );
    rig.host.slot.shutdown();
}

#[test]
fn no_live_step_runs_while_a_book_closes() {
    let tickets = ticket_stub();
    let (closed_tx, closed_rx) = mpsc::channel::<()>();
    let closed_tx = Mutex::new(closed_tx);
    let conns = Arc::new(AtomicU64::new(0));
    let ws = super::stub::WsStub::start({
        let conns = Arc::clone(&conns);
        move |mut script| {
            script.send(&hello("{}"));
            if conns.fetch_add(1, Ordering::SeqCst) == 0 {
                script.close_and_drain(1000);
                let _ = closed_tx.lock().unwrap().send(());
            } else {
                script.park();
            }
        }
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: tickets.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: live_config(),
        }),
        ..RigOpts::default()
    });
    let sockets = Arc::clone(&conns);
    *rig.host.probe.lock().unwrap() = Some(Arc::new(move || sockets.load(Ordering::SeqCst)));
    let (_tmp, _root, mut project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    closed_rx
        .recv_timeout(PATIENCE)
        .expect("the first socket closes");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(ws.connections(), 1);
    for n in 0..8 {
        add_scene(&mut project, &format!("Adegan {n}"), "Isi.\n");
    }
    std::thread::sleep(Duration::from_millis(300));
    rig.host.slow.store(true, Ordering::SeqCst);
    let before = rig.host.ops();
    let (done, heard) = mpsc::channel();
    let handle = rig.host.slot.get().unwrap();
    handle.send(Msg::Close {
        shared: project.shared(),
        deadline: Instant::now() + Duration::from_secs(5),
        done,
    });
    rig.host.clock.advance(5_000);
    heard.recv_timeout(PATIENCE).expect("the book drops");
    rig.host.slow.store(false, Ordering::SeqCst);
    {
        let seen = rig.host.seen.lock().unwrap();
        let round = &seen.ops[before..];
        assert!(round.len() >= 5, "the closing round ran its pushes");
        assert!(
            round.iter().all(|op| op.probe == 1),
            "no reconnect during the close"
        );
    }
    assert!(
        wait_for(PATIENCE, || ws.connections() == 2),
        "the live channel steps again after the drop"
    );
    rig.host.slot.shutdown();
}

#[test]
fn the_idle_worker_publishes_a_save_before_its_upload_deadline() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    assert!(wait_for(PATIENCE, || {
        rig.host.snapshot().book.is_some_and(|b| !b.local_pending)
    }));
    let before = rig.host.count("Put");
    let base = project.doc_read(&id).unwrap();
    let crate::core::model::WriteResult::Written {
        sync_save: Some(saved),
        ..
    } = project
        .doc_write(&id, "A newer draft.\n", &base.hash)
        .unwrap()
    else {
        panic!("a save in a driven book carries its stamp");
    };
    assert!(wait_for(PATIENCE, || {
        rig.host
            .snapshot()
            .book
            .is_some_and(|b| b.local_pending && b.observed_save.as_ref() == Some(&saved))
    }));
    assert_eq!(
        rig.host.count("Put"),
        before,
        "a save gets no early network request"
    );
    assert!(advance_until(&rig.host, &handle, || {
        rig.host.snapshot().book.is_some_and(|b| !b.local_pending)
    }));
    assert!(rig.host.count("Put") > before);
    rig.host.slot.shutdown();
}

#[cfg(unix)]
#[test]
fn a_refused_folder_flush_reaches_the_worker_snapshot_and_clears_on_reopen() {
    let rig = rig(RigOpts::default());
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let mut created = Project::create(&root, "Kitab").unwrap();
    let id = add_scene(&mut created, "Perjalanan", "Hujan turun.\n");
    drop(created);

    let fs = Arc::new(crate::core::volatile_fs::VolatileFs::new(&root));
    let mut project = Project::open_with(fs.clone() as Arc<dyn ProjectFs>, &root).unwrap();
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    assert!(
        wait_for(PATIENCE, || {
            rig.host
                .snapshot()
                .book
                .is_some_and(|b| !b.local_pending && b.flush_refused.is_none())
        }),
        "a settled book starts with flush_refused unset"
    );

    *fs.plants.fail_sync_dir_at.lock().unwrap() = Some(root.clone());
    write_scene(&mut project, &id, "Hujan reda.\n");
    assert!(
        advance_until(&rig.host, &handle, || {
            rig.host
                .snapshot()
                .book
                .is_some_and(|b| b.flush_refused == Some(true))
        }),
        "flush_refused reaches the worker snapshot"
    );

    let (done_tx, done_rx) = mpsc::channel();
    handle.send(Msg::Close {
        shared: project.shared(),
        deadline: Instant::now() + PATIENCE,
        done: done_tx,
    });
    assert!(
        advance_until(&rig.host, &handle, || done_rx.try_recv().is_ok()),
        "the held book drains on close"
    );
    drop(project);

    *fs.plants.fail_sync_dir_at.lock().unwrap() = None;
    let reopened = Project::open_with(fs.clone() as Arc<dyn ProjectFs>, &root).unwrap();
    handle.send(Msg::Open {
        shared: reopened.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        advance_until(&rig.host, &handle, || {
            rig.host
                .snapshot()
                .book
                .is_some_and(|b| !b.local_pending && b.flush_refused.is_none())
        }),
        "reopening clears flush_refused"
    );
    rig.host.slot.shutdown();
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn os_down_emits_offline_before_a_failed_request() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let ops = rig.host.ops();
    let now = rig.host.clock_now();
    assert!(!handle.snapshot().offline);
    let edges = crate::sync::connectivity::Edges::new(&rig.host.slot);
    edges.note(true, "test-online");
    edges.note(false, "test-offline");
    edges.note(false, "test-offline");
    assert!(wait_for(Duration::from_millis(500), || {
        rig.host
            .emits
            .lock()
            .unwrap()
            .iter()
            .any(|(_, snap)| snap.offline)
    }));
    assert!(handle.snapshot().offline);
    assert_eq!(rig.host.ops(), ops);
    assert_eq!(rig.host.clock_now(), now);
    assert_eq!(
        crate::core::captured_log()
            .iter()
            .filter(|line| line.ends_with("OS connectivity edge=down level=test-offline"))
            .count(),
        1,
        "a steady down level sends no duplicate edge"
    );
    rig.host.slot.shutdown();
}

#[test]
fn os_reconnect_after_mixed_network_losses_uploads_the_offline_edit() {
    use kalem_sync_engine::model::Lane;

    let offline = Arc::new(AtomicBool::new(false));
    let http = super::stub::Stub::start({
        let offline = Arc::clone(&offline);
        move |seen| {
            if offline.load(Ordering::SeqCst) {
                return super::stub::Answer::disconnect();
            }
            match seen.path.as_str() {
                "/v1/live/ticket" => super::stub::Answer::json(200, r#"{"ticket":"tk-2b3"}"#),
                "/v1/vaults?limit=1000" => {
                    super::stub::Answer::json(200, r#"{"vaults":[],"next":null}"#)
                }
                _ => panic!("unexpected route in reconnect replay"),
            }
        }
    });
    let ws = super::stub::WsStub::start(move |mut script| {
        script.send(&hello("{}"));
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: http.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: live_config(),
        }),
        polls: true,
        door_base: Some(http.base().to_owned()),
        ..RigOpts::default()
    });
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let gov = rig.host.slot.govs().get(ACCOUNT).unwrap();
    assert!(wait_for(PATIENCE, || ws.connections() > 0));
    offline.store(true, Ordering::SeqCst);
    rig.host.net_down.store(true, Ordering::SeqCst);
    handle.send(Msg::NetworkDown);
    assert!(rig.host.wait_snapshot(|s| s.offline));
    let puts = rig.host.count("Put");
    let calls = http.seen().len();
    write_scene(&mut project, &id, "A line saved during the outage.\n");
    assert!(advance_until(&rig.host, &handle, || rig.host.count("Put") > puts));
    for _ in 0..30 {
        rig.host.clock.advance(5_000);
        handle.refresh();
        std::thread::sleep(Duration::from_millis(35));
    }
    let failed_puts = rig.host.count("Put") - puts;
    let failed_tickets = http.seen()[calls..]
        .iter()
        .filter(|seen| seen.path == "/v1/live/ticket")
        .count();
    assert!(rig.host.snapshot().book.unwrap().local_pending);
    let edge = rig.host.clock_now();
    let remaining = gov
        .lock()
        .wait_until(edge, Lane::Writes)
        .map_or(0, |end| end.as_u64() - edge.as_u64());
    let bound = (2_400u64 << failed_puts).min(4_320_000);
    let before = rig.host.count("Put");
    offline.store(false, Ordering::SeqCst);
    rig.host.net_down.store(false, Ordering::SeqCst);
    handle.send(Msg::NetworkRestored);
    let settled = || {
        rig.host.count("Put") > before && rig.host.snapshot().book.is_some_and(|b| !b.local_pending)
    };
    let promptly = wait_for(Duration::from_millis(500), settled) || {
        rig.host.clock.advance(3_000);
        handle.refresh();
        wait_for(Duration::from_millis(500), settled)
    };
    eprintln!(
        "150 s offline: {failed_puts} failed PUTs, {failed_tickets} failed live tickets, ordinary write wait {remaining} ms at reconnect, edge settled within 3 s: {promptly}"
    );
    rig.host.slot.shutdown();
    assert!(
        remaining <= bound,
        "ordinary write wait {remaining} ms exceeds the PUT-only bound {bound} ms"
    );
    assert!(
        failed_puts >= 3 && failed_tickets >= 4,
        "{failed_puts} PUTs, {failed_tickets} tickets"
    );
    assert!(
        promptly,
        "the OS edge must settle the edit within 3 virtual seconds"
    );
}

#[test]
fn os_reconnect_retries_a_pending_save_within_three_seconds() {
    replay_os_reconnect(false);
    replay_os_reconnect(true);
}

fn replay_os_reconnect(with_poll: bool) {
    use kalem_sync_engine::model::Lane;

    let network_down = Arc::new(AtomicBool::new(false));
    let polls = super::stub::Stub::start({
        let network_down = Arc::clone(&network_down);
        move |seen| match seen.path.as_str() {
            "/v1/live/ticket" => super::stub::Answer::json(200, r#"{"ticket":"tk-2b3"}"#),
            "/v1/vaults?limit=1000" if network_down.load(Ordering::SeqCst) => {
                super::stub::Answer::disconnect()
            }
            "/v1/vaults?limit=1000" => {
                super::stub::Answer::json(200, r#"{"vaults":[],"next":null}"#)
            }
            _ => panic!("unexpected recovery request"),
        }
    });
    let ws = super::stub::WsStub::start(|mut script| {
        script.send(&hello("{}"));
        script.park();
    });
    let rig = rig(RigOpts {
        live: with_poll.then(|| LiveSpec {
            ticket_base: polls.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: live_config(),
        }),
        polls: with_poll,
        door_base: with_poll.then(|| polls.base().to_owned()),
        ..RigOpts::default()
    });
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let gov = rig.host.slot.govs().get(ACCOUNT).unwrap();
    if with_poll {
        assert!(wait_for(PATIENCE, || ws.connections() == 1));
        rig.host.clock.advance(60_000);
        handle.refresh();
        assert!(wait_for(PATIENCE, || polls.seen().len() == 2));
    }
    network_down.store(true, Ordering::SeqCst);
    rig.host.net_down.store(true, Ordering::SeqCst);
    if with_poll {
        let door = Http::for_test(polls.base(), door_timeouts());
        let probe_gov = SharedGovernor::with_policy(Policy::Hosted);
        assert!(
            matches!(
                crate::sync::hosted::vaults_poll(
                    &door,
                    &probe_gov,
                    rig.host.clock_now(),
                    "test-token",
                    None
                ),
                Err(FlowError::Network | FlowError::Timeout)
            ),
            "a vault-list poll cannot succeed during the simulated outage"
        );
    }
    let puts = rig.host.count("Put");
    write_scene(&mut project, &id, "Saved during the outage.\n");
    assert!(advance_until(&rig.host, &handle, || rig.host.count("Put") > puts));
    let outage_start = rig.host.clock_now().as_u64();
    let edge = outage_start + 360_000;

    let mut failures = 1;
    let deadline = 'drive: loop {
        let now = rig.host.clock_now();
        assert!(wait_for(PATIENCE, || gov
            .lock()
            .wait_until(now, Lane::Writes)
            .is_some()));
        let next = gov.lock().wait_until(now, Lane::Writes).unwrap().as_u64();
        if next >= edge {
            break next;
        }
        let sends = rig.host.count("Put");
        rig.host.clock.advance(next - now.as_u64());
        handle.refresh();
        loop {
            let pushed = || {
                let now = rig.host.clock_now();
                let gov = gov.lock();
                !gov.admits(now, Lane::Writes)
                    && gov.wait_until(now, Lane::Writes).is_some_and(|at| at > now)
            };
            assert!(wait_for(PATIENCE, || rig.host.count("Put") > sends || pushed()));
            if rig.host.count("Put") > sends {
                break;
            }
            let now = rig.host.clock_now();
            let at = gov.lock().wait_until(now, Lane::Writes).unwrap();
            if at.as_u64() >= edge {
                break 'drive at.as_u64();
            }
            rig.host.clock.advance(at.as_u64() - now.as_u64());
            handle.refresh();
        }
        failures += 1;
    };
    assert!(rig.host.wait_snapshot(|s| s.offline));
    assert!(rig.host.snapshot().book.unwrap().local_pending);
    let first = rig.host.ops();
    rig.host.clock.advance(edge - rig.host.clock_now().as_u64());
    let vault_polls = || {
        polls
            .seen()
            .iter()
            .filter(|request| request.path == "/v1/vaults?limit=1000")
            .count()
    };
    let before_edge = vault_polls();
    network_down.store(false, Ordering::SeqCst);
    rig.host.net_down.store(false, Ordering::SeqCst);
    handle.send(Msg::NetworkRestored);
    if with_poll {
        assert!(wait_for(PATIENCE, || vault_polls() > before_edge));
        assert!(rig.host.wait_snapshot(|s| !s.offline));
    }
    let settled = || {
        let snap = rig.host.snapshot();
        !snap.offline
            && snap.book.is_some_and(|b| {
                !b.local_pending && b.stage == crate::core::sync_model::SyncStage::Idle
            })
    };
    let promptly = if wait_for(Duration::from_millis(500), settled) {
        true
    } else {
        rig.host.clock.advance(3_000);
        handle.refresh();
        wait_for(Duration::from_millis(500), settled)
    };
    if !promptly {
        assert!(rig.host.snapshot().book.unwrap().local_pending);
        let now = rig.host.clock_now().as_u64();
        assert!(deadline > now);
        rig.host.clock.advance(deadline - now);
        handle.refresh();
        assert!(wait_for(PATIENCE, settled));
    }
    let requested_at = rig.host.seen.lock().unwrap().ops[first].at;
    let settled_at = rig.host.clock_now().as_u64();
    eprintln!(
        "poll enabled: {with_poll}. 360 s offline, {failures} failed puts, {} ms of write backoff at the edge, first vault request after {} ms, settled after {} ms",
        deadline - edge,
        requested_at - edge,
        settled_at - edge
    );
    assert!(
        promptly,
        "the OS edge must settle the save within 3 virtual seconds"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_recovery_edge_brings_forward_one_conditional_poll_without_releasing_a_server_wait() {
    let polls = super::stub::Stub::start(|seen| {
        if seen.path == "/v1/live/ticket" {
            return super::stub::Answer::json(200, r#"{"ticket":"tk-2b3"}"#);
        }
        assert_eq!(seen.path, "/v1/vaults?limit=1000");
        if seen.header("If-None-Match") == Some("\"r1\"") {
            super::stub::Answer::status(304)
        } else {
            super::stub::Answer::json(
                200,
                &format!(r#"{{"vaults":[{{"id":"{RPID}","bytes":843,"objects":7,"createdDay":"2027-01-04","cursor":"c1"}}],"next":null}}"#),
            ).header("ETag", "\"r1\"")
        }
    });
    let ws = super::stub::WsStub::start(|mut script| {
        script.send(&hello("{}"));
        script.park();
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: polls.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: live_config(),
        }),
        polls: true,
        door_base: Some(polls.base().to_owned()),
        ..RigOpts::default()
    });
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let vault_polls = || {
        polls
            .seen()
            .into_iter()
            .filter(|r| r.path.starts_with("/v1/vaults"))
            .collect::<Vec<_>>()
    };
    assert!(wait_for(PATIENCE, || ws.connections() == 1));
    rig.host.clock.advance(60_000);
    handle.refresh();
    assert!(wait_for(PATIENCE, || vault_polls().len() == 1));
    assert!(rig.host.wait_snapshot(|snapshot| {
        snapshot
            .book
            .as_ref()
            .and_then(|book| book.hosted_usage)
            .is_some()
    }));
    let usage = rig.host.snapshot().book.unwrap().hosted_usage.unwrap();
    assert_eq!((usage.bytes, usage.objects), (843, 7));
    assert_eq!(usage.observed_at, rig.host.clock_now().as_u64());
    rig.host.net_down.store(true, Ordering::SeqCst);
    let puts = rig.host.count("Put");
    write_scene(&mut project, &id, "A new draft.\n");
    assert!(advance_until(&rig.host, &handle, || rig.host.count("Put") > puts));
    rig.host.clock.advance(61_000);
    handle.refresh();
    assert!(wait_for(PATIENCE, || rig.host.snapshot().offline));
    let gov = rig.host.slot.govs().get(ACCOUNT).unwrap();
    let now = rig.host.clock_now();
    let writes = kalem_sync_engine::model::Lane::Writes;
    for _ in 0..8 {
        gov.lock().report(
            now,
            kalem_sync_engine::gov::Outcome::JsonError {
                lane: writes,
                retry_after: Some(2),
            },
            &mut || 0,
        );
    }
    let deadline = gov.lock().wait_until(now, writes).expect("writes wait");
    let sends = rig.host.count("Put");
    rig.host.net_down.store(false, Ordering::SeqCst);
    for _ in 0..20 {
        handle.send(Msg::NetworkRestored);
        handle.send(Msg::Hint(SyncHint::Online));
    }
    assert!(wait_for(PATIENCE, || vault_polls().len() == 2));
    assert_eq!(vault_polls()[1].header("If-None-Match"), Some("\"r1\""));
    assert_eq!(rig.host.snapshot().book.unwrap().hosted_usage, Some(usage));
    assert!(wait_for(PATIENCE, || !rig.host.snapshot().offline));
    assert_eq!(gov.lock().wait_until(now, writes), Some(deadline));
    assert_eq!(
        rig.host.count("Put"),
        sends,
        "the held write has no early attempt"
    );
    assert!(rig.host.snapshot().book.unwrap().local_pending);
    rig.host.clock.advance(deadline.as_u64() - now.as_u64() + 1);
    handle.refresh();
    assert!(wait_for(PATIENCE, || {
        rig.host.snapshot().book.is_some_and(|b| !b.local_pending)
    }));
    assert!(rig.host.count("Put") > sends);
    rig.host.slot.shutdown();
}

#[test]
fn scheduled_polls_recover_without_an_os_edge() {
    let network = Arc::new(AtomicBool::new(false));
    let polls = super::stub::Stub::start({
        let network = Arc::clone(&network);
        move |_| {
            if !network.load(Ordering::SeqCst) {
                super::stub::Answer::json(200, r#"{"vaults":[],"next":null}"#).truncate_after(0)
            } else {
                super::stub::Answer::json(200, r#"{"vaults":[],"next":null}"#)
            }
        }
    });
    let rig = rig(RigOpts {
        polls: true,
        door_base: Some(polls.base().to_owned()),
        ..RigOpts::default()
    });
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    *rig.host.keys_answer.lock().unwrap() = KeysAnswer::Flow(FlowError::Network);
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
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Waiting))
    );
    for tick in 1..=2 {
        rig.host.clock.advance(61_000);
        handle.refresh();
        assert!(wait_for(PATIENCE, || polls.seen().len() == tick));
    }
    assert!(wait_for(PATIENCE, || rig.host.snapshot().offline));
    network.store(true, Ordering::SeqCst);
    *rig.host.keys_answer.lock().unwrap() = KeysAnswer::Ready;
    rig.host.clock.advance(61_000);
    handle.refresh();
    assert!(wait_for(PATIENCE, || polls.seen().len() == 3));
    assert!(wait_for(PATIENCE, || !rig.host.snapshot().offline));
    assert!(
        advance_until(&rig.host, &handle, || {
            rig.host
                .snapshot()
                .book
                .is_some_and(|b| b.keys == SyncKeys::Ok && !b.local_pending)
        }),
        "the authenticated poll retries opening the waiting book"
    );
    rig.host.slot.shutdown();
}

#[test]
fn duplicate_edges_keep_the_offline_poll_count_within_the_shared_slots() {
    let polls = super::stub::Stub::start(|seen| {
        assert_eq!(seen.path, "/v1/vaults?limit=1000");
        assert!(seen.header("If-None-Match").is_none());
        super::stub::Answer::json(200, r#"{"vaults":[],"next":null}"#).truncate_after(0)
    });
    let rig = rig(RigOpts {
        polls: true,
        door_base: Some(polls.base().to_owned()),
        ..RigOpts::default()
    });
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    rig.host.net_down.store(true, Ordering::SeqCst);
    let sends = rig.host.count("Put");
    write_scene(&mut project, &id, "Saved offline.\n");
    assert!(advance_until(&rig.host, &handle, || rig.host.count("Put") > sends));
    let elapsed = rig.host.clock_now();
    for _ in 0..10 {
        handle.send(Msg::NetworkRestored);
        handle.send(Msg::Hint(SyncHint::Online));
    }
    assert!(wait_for(PATIENCE, || polls.seen().len() == 1));
    assert_eq!(
        rig.host.clock_now(),
        elapsed,
        "the first outage edge brings the poll forward"
    );

    for _ in 0..119 {
        rig.host.clock.advance(30_000);
        for _ in 0..4 {
            handle.send(Msg::NetworkRestored);
            handle.send(Msg::Hint(SyncHint::Online));
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let attempts = polls.seen().len();
    eprintln!("{attempts} background vault-list requests in one simulated offline hour");
    assert!(
        (2..=60).contains(&attempts),
        "the duplicate edges shared the scheduled slots"
    );
    assert!(rig.host.snapshot().offline);
    rig.host.slot.shutdown();
}

#[test]
fn a_network_backoff_publishes_the_retry_deadline_and_a_throttled_tap() {
    use kalem_sync_engine::model::Lane;

    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    rig.host.net_down.store(true, Ordering::SeqCst);
    write_scene(&mut project, &id, "A pending draft.\n");
    assert!(advance_until(&rig.host, &handle, || {
        rig.host.snapshot().backoff_until.is_some()
    }));
    let now = rig.host.clock_now();
    let gov = rig.host.slot.govs().get(ACCOUNT).unwrap();
    let deadline = {
        let gov = gov.lock();
        [Lane::Reads, Lane::Writes]
            .into_iter()
            .filter_map(|lane| gov.wait_until(now, lane))
            .min()
            .unwrap()
    };
    assert_eq!(rig.host.snapshot().backoff_until, Some(deadline.as_u64()));
    let before = rig.host.count("Put");
    handle.send(Msg::Retry);
    assert!(wait_for(PATIENCE, || rig.host.count("Put") > before));
    assert_eq!(rig.host.snapshot().retry_throttled, None);
    handle.send(Msg::Retry);
    assert!(rig.host.wait_snapshot(|s| s.retry_throttled == Some(1)));
    rig.host.slot.shutdown();
}

#[test]
fn retitling_and_renaming_a_scene_updates_one_sync_object() {
    use kalem_sync_engine::model::{Ident, IdentOf};
    use kalem_sync_engine::vault::{Opened, open};

    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    rig.host.slot.shutdown();
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    let path = project.shared().sync_node_path(&id).unwrap();
    let keys = test_keys(RPID);
    let ident = IdentOf::Id(Ident::parse(&id).unwrap());
    let key = keys.key_of(&path, &ident);
    let mut remote = DirRemote::open(&rig.remote_dir, RPID, Dialect::Hosted);
    let mut read = || {
        let Ok(Reply::Object { body, .. }) = remote.exec(&RemoteOp::Get { key: key.clone() })
        else {
            panic!("the scene still has its original key");
        };
        let Ok(Opened::File(file)) = open(&keys, &key, body.bytes()) else {
            panic!("the scene key still holds a file");
        };
        file
    };
    let original = read();
    assert_eq!(original.meta.path, path);
    let before = rig.host.count("Put");
    project.node_rename(&id, "An evening draft").unwrap();
    project.node_rename_file(&id).unwrap();
    assert!(
        advance_until(&rig.host, &handle, || {
            rig.host.count("Put") > before
                && rig
                    .host
                    .snapshot()
                    .book
                    .is_some_and(|book| book.stage == crate::core::sync_model::SyncStage::Idle)
        }),
        "puts before={before}, now={}; {:?}; {:?}",
        rig.host.count("Put"),
        rig.host.snapshot(),
        project.shared().sync_node_path(&id)
    );
    rig.host.slot.shutdown();
    let moved = read();
    assert!(moved.meta.path.ends_with("/An evening draft.md"));
    assert!(moved.meta.base == Some(original.meta.stamp));
    assert_eq!(
        rig.host.count("Put") - before,
        1,
        "one update, with no tombstone"
    );
}

#[test]
fn app_background_flushes_and_pauses_live_while_foreground_catches_up_and_delays_live() {
    let tickets = ticket_stub();
    let ws = super::stub::WsStub::start(|mut script| {
        script.send(&hello("{}"));
        script.park();
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: tickets.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: LiveConfig {
                foreground_delay: Duration::from_secs(10),
                ..live_config()
            },
        }),
        ..RigOpts::default()
    });
    let (_tmp, _root, mut project, id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    assert_eq!(
        ws.connections(),
        0,
        "initial live dial waits for foreground_delay"
    );
    rig.host.clock.advance(10_500);
    handle.send(Msg::Wake);
    assert!(wait_for(PATIENCE, || ws.connections() == 1));

    let puts_before_edit = rig.host.count("Put");
    write_scene(&mut project, &id, "Saved just before backgrounding.\n");
    assert!(wait_for(PATIENCE, || {
        rig.host.snapshot().book.is_some_and(|b| b.local_pending)
    }));
    assert_eq!(
        rig.host.count("Put"),
        puts_before_edit,
        "edit waits for debounce before backgrounding"
    );

    handle.send(Msg::AppBackground);
    assert!(
        wait_for(PATIENCE, || {
            rig.host.count("Put") > puts_before_edit
                && rig.host.snapshot().book.is_some_and(|b| !b.local_pending)
        }),
        "backgrounding flushes pending local edits without waiting for debounce"
    );

    let changes_before_resume = rig.host.count("Changes");
    handle.send(Msg::AppForeground);
    assert!(
        advance_until(&rig.host, &handle, || {
            rig.host.count("Changes") > changes_before_resume
        }),
        "returning to foreground triggers a catch-up changes check"
    );
    assert_eq!(
        ws.connections(),
        1,
        "live socket stays deferred during foreground_delay"
    );

    rig.host.clock.advance(10_500);
    handle.send(Msg::Wake);
    assert!(
        wait_for(PATIENCE, || ws.connections() == 2),
        "live socket reconnects once foreground_delay elapses"
    );
    rig.host.slot.shutdown();
}

#[test]
fn app_background_stops_vault_polls_until_foreground() {
    let doors = super::stub::Stub::start(|seen| {
        if seen.method == "POST" && seen.path == "/v1/live/ticket" {
            return super::stub::Answer::json(200, r#"{"ticket":"tk-2b3"}"#);
        }
        if seen.method == "GET" && seen.path.starts_with("/v1/vaults") {
            return super::stub::Answer::json(200, r#"{"vaults":[],"next":null}"#);
        }
        panic!("unexpected {} {}", seen.method, seen.path)
    });
    let ws = super::stub::WsStub::start(|mut script| {
        script.send(&hello("{}"));
        script.park();
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: doors.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: LiveConfig {
                foreground_delay: Duration::from_secs(10),
                ..live_config()
            },
        }),
        polls: true,
        door_base: Some(doors.base().to_owned()),
        ..RigOpts::default()
    });
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    rig.host.clock.advance(10_500);
    handle.send(Msg::Wake);
    assert!(wait_for(PATIENCE, || ws.connections() == 1));

    let vault_polls = || {
        doors
            .seen()
            .iter()
            .filter(|s| s.path.starts_with("/v1/vaults"))
            .count()
    };
    let before = vault_polls();
    handle.send(Msg::AppBackground);
    assert!(handle.settled(PATIENCE));
    for _ in 0..5 {
        rig.host.clock.advance(120_000);
        handle.refresh();
        assert!(handle.settled(PATIENCE));
    }
    assert_eq!(
        vault_polls(),
        before,
        "backgrounding must not fire /vaults HTTP polls"
    );
    assert_eq!(
        ws.connections(),
        1,
        "backgrounding must not reconnect the live socket"
    );

    handle.send(Msg::AppForeground);
    rig.host.clock.advance(61_000);
    handle.refresh();
    assert!(
        wait_for(PATIENCE, || vault_polls() > before),
        "returning to foreground resumes /vaults polls"
    );
    rig.host.slot.shutdown();
}

#[test]
fn poll_vaults_sees_last_vault_in_full_1000_inventory_and_refuses_non_null_next() {
    let target_rpid = crate::sync::hosted::ordered_vault_id(999);
    let build_page = |target_cursor: &str, next: &str| {
        let rows = (0..1_000usize)
            .map(|index| {
                let id = crate::sync::hosted::ordered_vault_id(index);
                let cursor = if index == 999 { target_cursor } else { "c1" };
                format!(
                    r#"{{"id":"{id}","bytes":100,"objects":2,"createdDay":"2027-01-04","cursor":"{cursor}"}}"#
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(r#"{{"vaults":[{rows}],"next":{next}}}"#)
    };
    let page_one = Arc::new(build_page("c1", "null"));
    let page_bad = Arc::new(build_page("c2", r#""next-page""#));
    let page_two = Arc::new(build_page("c2", "null"));
    let step = Arc::new(AtomicUsize::new(0));
    let polls = super::stub::Stub::start({
        let step = Arc::clone(&step);
        let page_one = Arc::clone(&page_one);
        let page_bad = Arc::clone(&page_bad);
        let page_two = Arc::clone(&page_two);
        move |seen| {
            assert_eq!(seen.path, "/v1/vaults?limit=1000");
            match step.fetch_add(1, Ordering::SeqCst) {
                0 => super::stub::Answer::json(200, &page_one).header("ETag", "\"v1\""),
                1 => {
                    assert_eq!(seen.header("If-None-Match"), Some("\"v1\""));
                    super::stub::Answer::json(200, &page_bad).header("ETag", "\"bad\"")
                }
                _ => {
                    assert_eq!(seen.header("If-None-Match"), Some("\"v1\""));
                    super::stub::Answer::json(200, &page_two).header("ETag", "\"v2\"")
                }
            }
        }
    });
    let rig = rig(RigOpts {
        polls: true,
        door_base: Some(polls.base().to_owned()),
        ..RigOpts::default()
    });
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: target_rpid,
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(rig.host.wait_snapshot(|s| {
        s.book
            .as_ref()
            .is_some_and(|b| b.keys == SyncKeys::Ok && b.last_settled.is_some())
    }));

    rig.host.clock.advance(60_000);
    handle.refresh();
    assert!(wait_for(PATIENCE, || polls.seen().len() == 1));
    let after_first = rig.host.count("Changes");
    assert!(advance_until(&rig.host, &handle, || {
        rig.host.count("Changes") > after_first
    }));

    let before_bad = rig.host.count("Changes");
    rig.host.clock.advance(60_000);
    handle.refresh();
    assert!(wait_for(PATIENCE, || polls.seen().len() == 2));
    rig.host.clock.advance(15_000);
    handle.refresh();
    assert!(handle.settled(PATIENCE));
    assert_eq!(polls.seen().len(), 2);
    assert_eq!(
        rig.host.count("Changes"),
        before_bad,
        "a non-null next page must be refused without advancing cursors"
    );

    rig.host.clock.advance(45_000);
    handle.refresh();
    assert!(wait_for(PATIENCE, || polls.seen().len() == 3));
    assert!(
        advance_until(&rig.host, &handle, || rig.host.count("Changes")
            > before_bad),
        "the driven vault at index 999 is seen to move in the single 1,000-row inventory"
    );
    rig.host.slot.shutdown();
}

#[test]
fn live_notices_rev_reaches_snapshot_and_clears_on_signout() {
    let tickets = ticket_stub();
    let ws = super::stub::WsStub::start(|mut script| {
        script.send(r#"{"t":"hello","vaults":{},"account":null,"notices":"2027-02-01.1"}"#);
        script.park();
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: tickets.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: live_config(),
        }),
        ..RigOpts::default()
    });
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    assert!(
        rig.host
            .wait_snapshot(|s| s.notices_rev.as_deref() == Some("2027-02-01.1")),
        "hello notices rev reaches the worker snapshot"
    );
    handle.signed_out(ACCOUNT);
    assert!(
        rig.host.wait_snapshot(|s| s.notices_rev.is_none()),
        "sign-out clears notices_rev"
    );
    rig.host.slot.shutdown();
}

#[test]
fn close_1003_marks_live_off_on_snapshot_while_polls_continue() {
    let doors = super::stub::Stub::start(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("POST", "/v1/live/ticket") => super::stub::Answer::json(200, r#"{"ticket":"tk-1003"}"#),
        ("GET", "/v1/vaults?limit=1000") => {
            super::stub::Answer::json(200, r#"{"vaults":[],"next":null}"#)
        }
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    let ws = super::stub::WsStub::start(|mut script| {
        script.send(&hello("{}"));
        script.close_and_drain(1003);
    });
    let rig = rig(RigOpts {
        live: Some(LiveSpec {
            ticket_base: doors.base().to_owned(),
            ws_url: ws.url().to_owned(),
            config: live_config(),
        }),
        polls: true,
        door_base: Some(doors.base().to_owned()),
        ..RigOpts::default()
    });
    let (_tmp, _root, project, _id) = book("Kitab");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    assert!(
        rig.host.wait_snapshot(|s| s.live_off == Some(true)),
        "Close 1003 marks live_off on SyncSnapshot"
    );
    let vault_polls = || {
        doors
            .seen()
            .iter()
            .filter(|req| req.path == "/v1/vaults?limit=1000")
            .count()
    };
    let before = vault_polls();
    rig.host.clock.advance(60_000);
    handle.refresh();
    assert!(
        wait_for(PATIENCE, || vault_polls() > before),
        "fallback /vaults polling continues after Close 1003"
    );
    assert_eq!(ws.connections(), 1, "Close 1003 never reconnects live");
    handle.signed_out(ACCOUNT);
    assert!(
        rig.host.wait_snapshot(|s| s.live_off.is_none()),
        "sign-out clears live_off"
    );
    rig.host.slot.shutdown();
}
