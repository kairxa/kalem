use super::*;

#[test]
fn two_books_on_two_accounts_drive_only_the_current() {
    let rig = rig(RigOpts::default());
    rig.host
        .tokens
        .lock()
        .unwrap()
        .insert("acct-b".to_owned(), "token-b".to_owned());
    let handle = rig.host.start();
    let (_t1, _r1, mut project_a, scene_a) = book("Kitab A");
    let (_t2, _r2, mut project_b, scene_b) = book("Kitab B");
    sign_in(&handle, ACCOUNT);
    for (shared, account, rpid) in [
        (project_a.shared(), ACCOUNT, RPID),
        (project_b.shared(), "acct-b", RPID_B),
    ] {
        handle.send(Msg::Open {
            shared,
            account: account.to_owned(),
            rpid: rpid.to_owned(),
            key: None,
            saw_state: None,
            revive: false,
        });
    }
    let puts = |token: &str| {
        rig.host
            .seen
            .lock()
            .unwrap()
            .ops
            .iter()
            .filter(|op| op.name == "Put" && op.token == token)
            .count()
    };
    write_scene(&mut project_a, &scene_a, "Gerimis di A.\n");
    assert!(
        wait_for(PATIENCE, || puts("token-one") > 0),
        "A's edit uploads while A is current"
    );
    write_scene(&mut project_b, &scene_b, "Gerimis di B.\n");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(puts("token-b"), 0, "B waits while A is current");
    sign_in(&handle, "acct-b");
    assert!(
        wait_for(PATIENCE, || puts("token-b") > 0),
        "B's edit uploads after the switch"
    );
    let after = puts("token-one");
    write_scene(&mut project_a, &scene_a, "Gerimis lagi di A.\n");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(puts("token-one"), after, "A sends nothing after the switch");
    project_a.close().unwrap();
    project_b.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn sign_in_after_a_401_stop_works_in_one_process() {
    let rig = rig(RigOpts {
        token: "token-old".into(),
        refuse: Some("token-old".into()),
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
        rig.host
            .wait_snapshot(|s| s.stop == Some(SyncStop::Unauthorized))
    );
    std::thread::sleep(Duration::from_millis(200));
    let ops = rig.host.ops();
    {
        let seen = rig.host.seen.lock().unwrap();
        assert!(
            seen.doors.iter().all(|flag| !flag.is_cancelled()),
            "the 401 set no flag"
        );
        assert!(seen.ops.iter().all(|op| op.token == "token-old" && !op.ok));
    }
    rig.host
        .tokens
        .lock()
        .unwrap()
        .insert(ACCOUNT.to_owned(), "token-new".to_owned());
    sign_in(&handle, ACCOUNT);
    assert!(rig.host.wait_snapshot(|s| {
        s.stop.is_none()
            && s.book
                .as_ref()
                .is_some_and(|b| b.keys == SyncKeys::Ok && b.last_settled.is_some())
    }));
    let seen = rig.host.seen.lock().unwrap();
    let after = &seen.ops[ops..];
    assert!(!after.is_empty());
    assert!(
        after
            .iter()
            .all(|op| op.token == "token-new" && op.door == 1 && op.ok),
        "the new token goes out on a fresh door"
    );
    assert!(seen.doors.iter().all(|flag| !flag.is_cancelled()));
    drop(seen);
    rig.host.slot.shutdown();
}

#[test]
fn the_worker_and_the_lane_read_one_governor() {
    {
        let rig = rig(RigOpts::default());
        let (_tmp, _root, project, _id) = book("Kitab");
        let handle = rig.host.start();
        open_and_settle_on(&handle, &rig.host, &project);
        let ops = rig.host.ops();
        handle.refresh();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(rig.host.ops(), ops, "the refresh sends nothing");
        rig.host
            .slot
            .govs()
            .get_or(ACCOUNT, || SharedGovernor::with_policy(Policy::Hosted))
            .lock()
            .set_stop(StopKind::Held);
        handle.refresh();
        assert!(
            rig.host.wait_snapshot(|s| s.stop == Some(SyncStop::Held)),
            "the shared stop shows"
        );
        rig.host.slot.shutdown();
    }
    {
        let rig = rig(RigOpts::default());
        store::write_current(rig.host.store_fs.as_ref(), &rig.host.paths, ACCOUNT).unwrap();
        let handle = rig.host.start();
        assert!(rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
        rig.host
            .slot
            .govs()
            .get_or(ACCOUNT, || SharedGovernor::with_policy(Policy::Hosted))
            .lock()
            .set_stop(StopKind::Held);
        handle.refresh();
        assert!(
            rig.host.wait_snapshot(|s| s.stop == Some(SyncStop::Held)),
            "the stop shows with no context"
        );
        rig.host.slot.shutdown();
    }
}
fn close_book(handle: &Handle, project: &Project) {
    let (done, heard) = mpsc::channel();
    handle.send(Msg::Close {
        shared: project.shared(),
        deadline: Instant::now() + Duration::from_secs(5),
        done,
    });
    heard.recv_timeout(PATIENCE).expect("the close is heard");
}

#[test]
fn a_second_context_never_lowers_the_day_count() {
    let rig_main = rig(RigOpts::default());
    let host = &rig_main.host;
    let govs = host.slot.govs();
    let gov_a = govs.get_or(ACCOUNT, || SharedGovernor::with_policy(Policy::Hosted));
    let now = host.clock_now();
    for _ in 0..20_500 {
        gov_a
            .lock()
            .report_account(now, AccountOutcome::Neutral, &mut || 7);
    }
    store::write_current(host.store_fs.as_ref(), &host.paths, ACCOUNT).unwrap();
    let handle = host.start();
    let (_tmp_a, _root_a, project_a, _id) = book("Kitab A");
    handle.send(Msg::Open {
        shared: project_a.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Ok)));
    assert_eq!(
        gov_a.lock().day_used(now),
        20_500,
        "the first build after account calls lowers nothing"
    );
    close_book(&handle, &project_a);
    host.tokens
        .lock()
        .unwrap()
        .insert("acct-b".to_owned(), "token-b".to_owned());
    let (_tmp_b, _root_b, project_b, _id) = book("Kitab B");
    sign_in(&handle, "acct-b");
    handle.send(Msg::Open {
        shared: project_b.shared(),
        account: "acct-b".to_owned(),
        rpid: RPID_B.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Ok)));
    close_book(&handle, &project_b);
    handle.set_current(ACCOUNT);
    gov_a.lock().add_day_allowance(now, 1_000);
    assert!(!gov_a.lock().day_paused(now));
    let used_before = gov_a.lock().day_used(now);
    handle.send(Msg::Open {
        shared: project_a.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Ok)));
    let used_after = gov_a.lock().day_used(now);
    assert!(
        used_after >= used_before,
        "the count never falls: {used_before} -> {used_after}"
    );
    assert!(
        used_after - used_before < 200,
        "rises by no 200-block: {used_before} -> {used_after}"
    );
    assert!(
        !gov_a.lock().day_paused(now),
        "the allowance survives the rebuild"
    );
    host.slot.shutdown();
    let rig_c = rig(RigOpts::default());
    let host = &rig_c.host;
    host.tokens
        .lock()
        .unwrap()
        .insert("acct-c".to_owned(), "token-c".to_owned());
    let device_path = host.paths.device("acct-c").unwrap();
    let mut owner = store::DeviceOwner::open(
        Arc::clone(&host.store_fs) as Arc<dyn crate::core::fs::ProjectFs>,
        device_path,
        store::device_id_from([7; 5]),
    )
    .unwrap();
    let now = host.clock_now();
    let scratch = SharedGovernor::with_policy(Policy::Hosted);
    for _ in 0..100 {
        scratch
            .lock()
            .report_account(now, AccountOutcome::Neutral, &mut || 7);
    }
    owner.reserve(&scratch, now).unwrap();
    let gov_c = host
        .slot
        .govs()
        .get_or("acct-c", || SharedGovernor::with_policy(Policy::Hosted));
    for _ in 0..400 {
        gov_c
            .lock()
            .report_account(now, AccountOutcome::Neutral, &mut || 7);
    }
    store::write_current(host.store_fs.as_ref(), &host.paths, "acct-c").unwrap();
    let handle = host.start();
    let (_tmp_c, _root_c, project_c, _id) = book("Kitab C");
    handle.send(Msg::Open {
        shared: project_c.shared(),
        account: "acct-c".to_owned(),
        rpid: RPID_C.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Ok)));
    assert_eq!(gov_c.lock().day_used(now), 400, "the covered count keeps");
    host.slot.shutdown();
}

#[test]
fn account_calls_are_covered_by_the_next_reserve() {
    let rig = rig(RigOpts::default());
    let gov = rig
        .host
        .slot
        .govs()
        .get_or(ACCOUNT, || SharedGovernor::with_policy(Policy::Hosted));
    let now = rig.host.clock_now();
    for _ in 0..300 {
        gov.lock()
            .report_account(now, AccountOutcome::Neutral, &mut || 7);
    }
    store::write_current(rig.host.store_fs.as_ref(), &rig.host.paths, ACCOUNT).unwrap();
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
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
    let device_path = rig.host.paths.device(ACCOUNT).unwrap();
    let bytes = std::fs::read(device_path).unwrap();
    let reserved = kalem_sync_engine::state::DeviceState::parse(&bytes)
        .unwrap()
        .day
        .map(|day| day.reserved)
        .unwrap_or(0);
    assert!(
        reserved > 300,
        "the next reserve covers the account calls: {reserved}"
    );
    rig.host.slot.shutdown();
}

#[test]
fn sign_out_cancels_the_door_and_drops_the_account() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    sign_in(&handle, ACCOUNT);
    assert!(
        rig.host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Ok))
    );
    assert!(
        rig.host.wait_snapshot(|s| s.account.is_some()),
        "the sign-in's arm ran"
    );
    let entered = arm_gate(&rig.host);
    write_scene(&mut project, &id, "Gerimis.\n");
    handle.send(Msg::Hint(SyncHint::SceneSwitch {
        node_id: id.clone(),
    }));
    entered
        .recv_timeout(Duration::from_secs(20))
        .expect("an op entered the gate");
    rig.host.tokens.lock().unwrap().remove(ACCOUNT);
    let ops = rig.host.ops();
    handle.signed_out(ACCOUNT);
    assert_eq!(
        handle.current_account(),
        None,
        "the current cleared before the worker arm runs"
    );
    assert!(
        rig.host
            .seen
            .lock()
            .unwrap()
            .doors
            .iter()
            .any(|flag| flag.is_cancelled()),
        "the door is cancelled"
    );
    assert!(rig.host.wait_snapshot(|s| {
        s.account.is_none() && s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Waiting)
    }));
    release_gate(&rig.host);
    std::thread::sleep(Duration::from_millis(200));
    let seen = rig.host.seen.lock().unwrap();
    assert_eq!(seen.ops.len(), ops, "nothing went out after the sign-out");
    assert!(!seen.ops[ops - 1].ok, "the stalled op ended cancelled");
    drop(seen);
    rig.host.slot.shutdown();
}

#[test]
fn an_account_message_reaches_the_snapshot_and_every_driver() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    rig.host.tokens.lock().unwrap().remove(ACCOUNT);
    sign_in(&handle, ACCOUNT);
    assert!(
        rig.host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Waiting))
    );
    rig.host
        .tokens
        .lock()
        .unwrap()
        .insert(ACCOUNT.to_owned(), "token-one".to_owned());
    handle.send(Msg::Focus);
    assert!(
        rig.host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Ok))
    );
    let older = account_from_text(LIVE_ACCOUNT).expect("the trial parses");
    let latest = account_from_text(
        r#"{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"read_only","trialUntil":1893500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1894709600000,"notice":{"code":"breach_warning","day":"2027-01-04","actBy":"2027-01-11"},"paused":[],"limits":{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4},"usage":{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":2000000000}}"#,
    )
    .expect("the read-only parses");
    let govs = rig.host.slot.govs();
    govs.seed_view(ACCOUNT, &older);
    govs.seed_view(ACCOUNT, &latest);
    handle.send(Msg::Account {
        account: ACCOUNT.to_owned(),
        session: rig.host.slot.govs().get(ACCOUNT).unwrap().session(),
    });
    assert!(
        rig.host.wait_snapshot(|s| {
            s.account
                .as_ref()
                .and_then(|a| a.view.as_ref())
                .is_some_and(|view| view.state == SyncAccountStatus::ReadOnly)
                && s.notice_code == Some(SyncNoticeCode::BreachWarning)
        }),
        "the snapshot mirror and the drivers show the latest view"
    );
    rig.host.slot.shutdown();
}

#[test]
fn reopening_uses_the_published_account_limit_to_release_a_saved_park() {
    use kalem_sync_engine::hosted::account::AccountState;
    use kalem_sync_engine::model::Lane;
    use kalem_sync_engine::state::Park;

    let rig = rig(RigOpts::default());
    let (_tmp, root, project, scene) = book("Parked upload");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    let project_id = project.shared().sync_book().0;
    close_book(&handle, &project);
    project.close().unwrap();

    let fs = rig.host.store_fs.as_ref();
    let paths = &rig.host.paths;
    store::bind(
        fs,
        paths,
        ACCOUNT,
        &store::root_key(&root),
        store::Binding {
            rpid: RPID.to_owned(),
            project_id,
            off: false,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
    let state_path = paths.vault(ACCOUNT, RPID).unwrap();
    let saved = || store::read_vault(fs, &state_path).unwrap().unwrap();
    let mut state = saved();
    let (key, entry) = state
        .entries
        .iter()
        .find(|(_, entry)| entry.path.starts_with("manuscript/") && entry.path.ends_with(".md"))
        .expect("the scene has a synced entry");
    let park_key = (key.clone(), Lane::Writes);
    let original = entry.version.clone();
    let mut paid = account_from_text(LIVE_ACCOUNT).unwrap();
    state.parked.insert(
        park_key.clone(),
        Park {
            status: 413,
            max: Some(paid.limits.object_max),
            app: test_config().app_version,
        },
    );
    store::write_vault(fs, &state_path, state.to_json().as_bytes()).unwrap();

    paid.state = AccountState::Active;
    paid.limits.object_max = 200_114_413;
    let published = Feed::account_view(handle.as_ref(), ACCOUNT, &paid);
    assert!(handle.settled(PATIENCE));
    assert_eq!(handle.driven_books(), 0);
    assert!(
        handle
            .snapshot()
            .account
            .and_then(|account| account.view)
            .is_some_and(|view| view.state == SyncAccountStatus::Active)
    );
    assert!(saved().parked.contains_key(&park_key));

    let (bound, project) = crate::sync::bind::open(&handle, &root);
    let mut project = project.unwrap();
    write_scene(
        &mut project,
        &scene,
        "This edit can upload after the grant.\n",
    );
    crate::sync::bind::drive(&handle, &project.shared(), &bound.unwrap());
    assert!(handle.settled(PATIENCE));

    let state = saved();
    assert!(
        !state.parked.contains_key(&park_key),
        "reopen releases the saved write park"
    );
    assert!(
        state.entries[&park_key.0].version != original,
        "reopen uploads the edit"
    );
    assert_eq!(
        rig.host.slot.govs().view(ACCOUNT).unwrap().0,
        published,
        "the upload needed only the already published Account view"
    );
    rig.host.slot.shutdown();
}

#[test]
fn current_account_reads_the_seeded_pointer_before_any_open() {
    let rig = rig(RigOpts::default());
    store::write_current(rig.host.store_fs.as_ref(), &rig.host.paths, ACCOUNT).unwrap();
    let handle = rig.host.start();
    assert_eq!(
        handle.current_account().as_deref(),
        Some(ACCOUNT),
        "the pointer reads before any open"
    );
    store::write_current(rig.host.store_fs.as_ref(), &rig.host.paths, "acct-b").unwrap();
    assert_eq!(
        handle.current_account().as_deref(),
        Some(ACCOUNT),
        "a set value never re-reads"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_lookup_that_wins_the_race_still_shows_signed_in() {
    for round in 0..5 {
        let rig = rig(RigOpts::default());
        store::write_current(rig.host.store_fs.as_ref(), &rig.host.paths, ACCOUNT).unwrap();
        let handle = rig.host.start();
        assert_eq!(
            handle.current_account().as_deref(),
            Some(ACCOUNT),
            "round {round}: the pointer reads"
        );
        assert!(
            rig.host.wait_snapshot(|s| s.account.is_some()),
            "round {round}: signed-in shows"
        );
        rig.host.slot.shutdown();
    }
}

#[test]
fn the_pointer_survives_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let remote = tmp.path().join("remote");
    std::fs::create_dir_all(&remote).unwrap();
    {
        let host = Host::new(&data, &remote, RigOpts::default());
        let handle = host.start();
        assert!(host.wait_snapshot(|s| s.run == SyncRun::Running));
        sign_in(&handle, ACCOUNT);
        assert_eq!(handle.current_account().as_deref(), Some(ACCOUNT));
        assert!(
            store::read_current(host.store_fs.as_ref(), &host.paths)
                .unwrap()
                .is_some(),
            "the sign-in wrote the pointer"
        );
        host.slot.shutdown();
    }
    {
        let host = Host::new(&data, &remote, RigOpts::default());
        let handle = host.start();
        assert!(host.wait_snapshot(|s| s.run == SyncRun::Running));
        assert_eq!(
            handle.current_account().as_deref(),
            Some(ACCOUNT),
            "the pointer survived the restart"
        );
        host.slot.shutdown();
    }
}

#[test]
fn kit_pending_messages_refresh_the_snapshot() {
    let rig = rig(RigOpts::default());
    rig.host.kits.lock().unwrap().insert(ACCOUNT.to_owned());
    store::write_current(rig.host.store_fs.as_ref(), &rig.host.paths, ACCOUNT).unwrap();
    let handle = rig.host.start();
    assert!(
        rig.host
            .wait_snapshot(|s| s.account.as_ref().is_some_and(|a| a.kit_pending))
    );
    handle.send(Msg::KitPending {
        account: ACCOUNT.to_owned(),
        pending: false,
        kit_day: Some("2027-01-04".to_owned()),
    });
    assert!(
        rig.host
            .wait_snapshot(|s| s.account.as_ref().is_some_and(|a| !a.kit_pending))
    );
    handle.send(Msg::KitPending {
        account: "acct-b".to_owned(),
        pending: true,
        kit_day: None,
    });
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        rig.host
            .snapshot()
            .account
            .as_ref()
            .is_some_and(|a| !a.kit_pending),
        "a stale account's send is ignored"
    );
    handle.send(Msg::KitPending {
        account: ACCOUNT.to_owned(),
        pending: true,
        kit_day: None,
    });
    assert!(
        rig.host
            .wait_snapshot(|s| s.account.as_ref().is_some_and(|a| a.kit_pending))
    );
    rig.host.slot.shutdown();
}

#[test]
fn an_account_note_refreshes_the_cached_kit_flag() {
    let rig = rig(RigOpts::default());
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    assert!(
        rig.host
            .wait_snapshot(|s| s.account.as_ref().is_some_and(|a| !a.kit_pending))
    );
    rig.host.kits.lock().unwrap().insert(ACCOUNT.to_owned());
    let view = account_from_text(LIVE_ACCOUNT).expect("the trial parses");
    rig.host.slot.govs().seed_view(ACCOUNT, &view);
    handle.send(Msg::Account {
        account: ACCOUNT.to_owned(),
        session: rig.host.slot.govs().get(ACCOUNT).unwrap().session(),
    });
    assert!(
        rig.host
            .wait_snapshot(|s| s.account.as_ref().is_some_and(|a| {
                a.kit_pending
                    && a.view
                        .as_ref()
                        .is_some_and(|view| view.state == SyncAccountStatus::Trial)
            })),
        "the note refreshed the cached flag"
    );
    rig.host.slot.shutdown();
}

#[test]
fn sign_in_stores_the_hosted_id_with_no_context() {
    let rig = rig(RigOpts::default());
    let handle = rig.host.start();
    assert!(rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    sign_in(&handle, ACCOUNT);
    assert!(rig.host.wait_snapshot(|s| s.account.is_some()));
    let device_path = rig.host.paths.device(ACCOUNT).unwrap();
    let bytes = std::fs::read(&device_path).unwrap();
    let state = DeviceState::parse(&bytes).unwrap();
    assert_eq!(
        state.hosted_device_id.as_deref(),
        Some("device-2b-test"),
        "the hosted id stored with no context"
    );
    let seen = rig.host.seen.lock().unwrap();
    assert!(seen.doors.is_empty(), "no door was built");
    assert!(seen.ops.is_empty(), "no request went out");
    drop(seen);
    rig.host.slot.shutdown();
}

#[test]
fn vault_gone_unbinds_on_the_worker() {
    let rig = rig(RigOpts::default());
    let (_tmp, root, project, id) = book("Kitab");
    let key = store::root_key(&root);
    store::bind(
        rig.host.store_fs.as_ref(),
        &rig.host.paths,
        ACCOUNT,
        &key,
        store::Binding {
            rpid: RPID.to_owned(),
            project_id: "proj-kitab".into(),
            off: false,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    let body = "Gerimis turun.\n";
    let mut project = project;
    write_scene(&mut project, &id, body);
    let ops = rig.host.ops();
    handle.send(Msg::VaultGone {
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
    });
    assert!(rig.host.wait_snapshot(|s| s.book.is_none()));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        rig.host.ops(),
        ops,
        "the dropped driver uploads nothing more"
    );
    assert!(
        store::binding_of(rig.host.store_fs.as_ref(), &rig.host.paths, ACCOUNT, &key)
            .unwrap()
            .is_none(),
        "the binding is gone"
    );
    let dir = rig.host.paths.account(ACCOUNT).unwrap();
    assert!(
        !dir.join(format!("{RPID}.json")).exists(),
        "the state retired"
    );
    let retired: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| entry.ok().map(|entry| entry.file_name()))
        .filter(|name| {
            name.to_string_lossy()
                .starts_with(&format!("{RPID}.json.retired-"))
        })
        .collect();
    assert_eq!(retired.len(), 1, "one retired state stands");
    let read = project.doc_read(&id).unwrap();
    assert_eq!(read.body, body, "the project folder is untouched");
    rig.host.slot.shutdown();
}

#[test]
fn account_delete_wipes_on_the_worker() {
    let rig = rig(RigOpts::default());
    store::write_current(rig.host.store_fs.as_ref(), &rig.host.paths, ACCOUNT).unwrap();
    let (_tmp, root, project, id) = book("Kitab");
    let key = store::root_key(&root);
    store::bind(
        rig.host.store_fs.as_ref(),
        &rig.host.paths,
        ACCOUNT,
        &key,
        store::Binding {
            rpid: RPID.to_owned(),
            project_id: "proj-kitab".into(),
            off: false,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
    store::write_notices(
        rig.host.store_fs.as_ref(),
        &rig.host.paths,
        ACCOUNT,
        &store::NoticesState {
            etag: None,
            rev: "2027-01-05.1".into(),
            dismissed: Vec::new(),
            file: serde_json::json!({"v": 1, "rev": "2027-01-05.1", "notices": []}),
        },
    )
    .unwrap();
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    let body = "Gerimis turun.\n";
    let mut project = project;
    write_scene(&mut project, &id, body);
    rig.host
        .slot
        .govs()
        .get_or(ACCOUNT, || SharedGovernor::with_policy(Policy::Hosted))
        .lock()
        .set_stop(StopKind::Held);
    store::clear_current(rig.host.store_fs.as_ref(), &rig.host.paths).unwrap();
    handle.account_gone(ACCOUNT);
    rig.host.slot.govs().remove(ACCOUNT);
    assert_eq!(
        handle.current_account(),
        None,
        "nothing is current before the idle"
    );
    assert!(rig.host.wait_snapshot(|s| s.book.is_none()));
    std::thread::sleep(Duration::from_millis(200));
    let dir = rig.host.paths.account(ACCOUNT).unwrap();
    assert!(!dir.exists(), "the account folder is gone");
    assert_eq!(
        handle.current_account(),
        None,
        "nothing is current after the idle"
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(!dir.exists(), "no device or state file reappears");
    let read = project.doc_read(&id).unwrap();
    assert_eq!(read.body, body, "the book tree is byte-identical");
    store::write_current(rig.host.store_fs.as_ref(), &rig.host.paths, ACCOUNT).unwrap();
    sign_in(&handle, ACCOUNT);
    assert!(
        rig.host
            .slot
            .govs()
            .get(ACCOUNT)
            .is_some_and(|gov| gov.lock().stopped().is_none()),
        "the stop went with the removed governor"
    );
    let ops = rig.host.ops();
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        wait_for(Duration::from_secs(20), || rig.host.ops() > ops),
        "the new session sends"
    );
    rig.host.slot.shutdown();
}
