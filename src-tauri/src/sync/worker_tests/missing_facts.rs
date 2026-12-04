use super::*;
use kalem_sync_engine::gov::DAY_BUDGET;
use kalem_sync_engine::hosted::QuotaKind;
use kalem_sync_engine::hosted::account::account_from_text;

use crate::core::sync_model::{SyncAccountStatus, SyncLimitsNow};

fn active_json_for(id: &str) -> String {
    format!(
        r#"{{"id":"{id}","loginKind":"username","state":"active","trialUntil":1793500000000,"paidUntil":1796100000000,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4}},"usage":{{"bytes":1234,"held":1250,"objects":9,"vaults":2,"devices":3,"downloadedToday":10,"downloadBudget":2000000000}}}}"#,
    )
}

fn meta_json_floor() -> String {
    r#"{"api":1,"contract":"0.13","minClient":"0.0.1","blockedClients":[],"kdfFloor":{"m":65536,"t":3,"p":4},"limits":{"trial":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"paid":{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4}},"singlePutMax":67108864,"partSize":16777216,"notices":"2027-01-05.1","checkout":true,"checkoutUrl":"https://kalem.ink/sync/checkout"}"#.to_owned()
}

fn held_json_for(id: &str) -> String {
    format!(
        r#"{{"id":"{id}","loginKind":"username","state":"read_only","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":{{"code":"held","day":"2027-01-04","actBy":null}},"paused":[],"limits":{{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3}},"usage":{{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}}}"#,
    )
}

#[test]
fn recheck_clears_a_held_stop_on_an_active_view() {
    let view = active_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let stub = stub::Stub::start(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/account") => stub::Answer::json(200, &view),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let mut tuning = fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = rig(RigOpts {
        tuning,
        ..RigOpts::default()
    });
    rig.host.set_door_base(stub.base());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    rig.host
        .slot
        .govs()
        .get(ACCOUNT)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::Held);
    handle.refresh();
    assert!(
        wait_for(PATIENCE, || {
            stub.seen().iter().any(|s| s.path == "/v1/account")
        }),
        "the recheck goes under held"
    );
    assert!(
        rig.host.wait_snapshot(|s| s.stop.is_none()),
        "paid time clears the stop"
    );
    assert!(
        rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .and_then(|a| a.view.as_ref())
            .is_some_and(|v| v.state == SyncAccountStatus::Active)),
        "the fresh view feeds the snapshot"
    );
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        stub.seen()
            .iter()
            .filter(|s| s.path == "/v1/account")
            .count(),
        1,
        "one recheck, then the timer resets with the stop gone"
    );
    rig.host.slot.shutdown();
}

#[test]
fn recheck_clears_a_426_on_a_passing_meta() {
    let meta = meta_json_floor();
    let stub = stub::Stub::start(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/meta") => stub::Answer::json(200, &meta),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let mut tuning = fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = rig(RigOpts {
        tuning,
        ..RigOpts::default()
    });
    rig.host.set_door_base(stub.base());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    rig.host
        .slot
        .govs()
        .get(ACCOUNT)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::ClientTooOld);
    handle.refresh();
    assert!(
        wait_for(PATIENCE, || {
            stub.seen().iter().any(|s| s.path == "/v1/meta")
        }),
        "the recheck goes under 426"
    );
    assert!(
        rig.host.wait_snapshot(|s| s.stop.is_none()),
        "a passing meta clears 426"
    );
    rig.host.slot.shutdown();
}

#[test]
fn recheck_clears_a_402_on_an_active_view() {
    let view = active_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let stub = stub::Stub::start(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/account") => stub::Answer::json(200, &view),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let mut tuning = fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = rig(RigOpts {
        tuning,
        ..RigOpts::default()
    });
    rig.host.set_door_base(stub.base());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    rig.host
        .slot
        .govs()
        .get(ACCOUNT)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::ReadOnly);
    handle.refresh();
    assert!(
        wait_for(PATIENCE, || {
            stub.seen().iter().any(|s| s.path == "/v1/account")
        }),
        "the recheck goes under 402"
    );
    assert!(
        rig.host.wait_snapshot(|s| s.stop.is_none()),
        "paid time clears the stop"
    );
    rig.host.slot.shutdown();
}

#[test]
fn recheck_sends_at_most_one_an_hour_across_gaps() {
    let held = held_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let stub = stub::Stub::start(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/account") => stub::Answer::json(200, &held),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let mut tuning = fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = rig(RigOpts {
        tuning,
        ..RigOpts::default()
    });
    rig.host.set_door_base(stub.base());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    let gov = rig
        .host
        .slot
        .govs()
        .get(ACCOUNT)
        .expect("the account's governor");
    let rechecks = || {
        stub.seen()
            .iter()
            .filter(|s| s.path == "/v1/account")
            .count()
    };
    gov.lock().set_stop(StopKind::Held);
    handle.refresh();
    assert!(
        wait_for(PATIENCE, || rechecks() == 1),
        "the onset's recheck goes"
    );
    assert!(
        rig.host.wait_snapshot(|s| s.stop == Some(SyncStop::Held)),
        "still held after the recheck"
    );
    gov.lock().clear_stop(StopKind::Held);
    handle.refresh();
    assert!(
        rig.host.wait_snapshot(|s| s.stop.is_none()),
        "the lapse shows"
    );
    gov.lock().set_stop(StopKind::Held);
    handle.refresh();
    assert!(
        rig.host.wait_snapshot(|s| s.stop == Some(SyncStop::Held)),
        "the second onset shows"
    );
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rechecks(), 1, "no second recheck within the hour");
    rig.host.clock.advance(51);
    handle.refresh();
    assert!(
        wait_for(PATIENCE, || rechecks() == 2),
        "the hour sends again"
    );
    rig.host.slot.shutdown();
}

#[test]
fn recheck_runs_with_no_book_open() {
    let view = active_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let stub = stub::Stub::start(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/account") => stub::Answer::json(200, &view),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let mut tuning = fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = rig(RigOpts {
        tuning,
        ..RigOpts::default()
    });
    rig.host.set_door_base(stub.base());
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    assert!(
        rig.host.wait_snapshot(|s| s.account.is_some()),
        "the sign-in shows"
    );
    rig.host
        .slot
        .govs()
        .get(ACCOUNT)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::Held);
    handle.refresh();
    assert!(
        wait_for(PATIENCE, || {
            stub.seen().iter().any(|s| s.path == "/v1/account")
        }),
        "the recheck goes with no context"
    );
    assert!(
        rig.host.wait_snapshot(|s| s.stop.is_none()),
        "paid time clears the stop"
    );
    assert!(
        stub.seen().iter().all(|s| s.path == "/v1/account"),
        "nothing but the recheck went"
    );
    rig.host.slot.shutdown();
}

#[test]
fn recheck_without_a_token_reads_the_keychain_once() {
    let stub = stub::Stub::start(|seen| {
        panic!("unexpected {} {}", seen.method, seen.path);
    });
    let mut tuning = fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = rig(RigOpts {
        tuning,
        ..RigOpts::default()
    });
    rig.host.set_door_base(stub.base());
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    assert!(
        rig.host.wait_snapshot(|s| s.account.is_some()),
        "the sign-in shows"
    );
    rig.host.tokens.lock().unwrap().remove(ACCOUNT);
    rig.host
        .slot
        .govs()
        .get(ACCOUNT)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::Held);
    let reads = || rig.host.seen.lock().unwrap().token_threads.len();
    let before = reads();
    for _ in 0..3 {
        handle.refresh();
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(reads() - before, 1, "one token read within the interval");
    assert!(stub.seen().is_empty(), "a miss sends nothing");
    rig.host.slot.shutdown();
}

#[test]
fn recheck_without_a_sign_in_sends_nothing() {
    let stub = stub::Stub::start(|seen| {
        panic!("unexpected {} {}", seen.method, seen.path);
    });
    let mut tuning = fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = rig(RigOpts {
        tuning,
        ..RigOpts::default()
    });
    rig.host.set_door_base(stub.base());
    rig.host.tokens.lock().unwrap().remove(ACCOUNT);
    store::write_current(rig.host.store_fs.as_ref(), &rig.host.paths, ACCOUNT).unwrap();
    let handle = rig.host.start();
    assert!(
        rig.host
            .wait_snapshot(|s| { s.run == SyncRun::Running && s.account.is_none() }),
        "the worker runs with no sign-in"
    );
    rig.host
        .slot
        .govs()
        .get_or(ACCOUNT, || {
            SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted)
        })
        .lock()
        .set_stop(StopKind::Held);
    let before = rig.host.seen.lock().unwrap().token_threads.len();
    for _ in 0..3 {
        handle.refresh();
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(
        rig.host.seen.lock().unwrap().token_threads.len() - before,
        0,
        "no token read without a sign-in"
    );
    assert!(stub.seen().is_empty(), "a tokenless account sends nothing");
    rig.host.slot.shutdown();
}

#[test]
fn recheck_without_a_book_open_keeps_its_cadence() {
    let held = held_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let stub = stub::Stub::start(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/account") => stub::Answer::json(200, &held),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let mut tuning = fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = rig(RigOpts {
        tuning,
        ..RigOpts::default()
    });
    rig.host.set_door_base(stub.base());
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    assert!(
        rig.host.wait_snapshot(|s| s.account.is_some()),
        "the sign-in shows"
    );
    rig.host
        .slot
        .govs()
        .get(ACCOUNT)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::Held);
    handle.refresh();
    let rechecks = || {
        stub.seen()
            .iter()
            .filter(|s| s.path == "/v1/account")
            .count()
    };
    assert!(
        wait_for(PATIENCE, || rechecks() == 1),
        "the first recheck goes with no book open"
    );
    assert!(
        rig.host.wait_snapshot(|s| s.stop == Some(SyncStop::Held)),
        "still held after the recheck"
    );
    for _ in 0..3 {
        handle.refresh();
        handle.send(Msg::Focus);
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(rechecks(), 1, "one recheck within the interval");
    rig.host.clock.advance(51);
    handle.refresh();
    assert!(
        wait_for(PATIENCE, || rechecks() == 2),
        "past the interval, exactly two"
    );
    rig.host.slot.shutdown();
}

#[test]
fn recheck_refreshes_the_cached_deletion_day() {
    let view = active_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa")
        .replace(r#""deleteOn":1794709600000"#, r#""deleteOn":1894709600000"#);
    let stub = stub::Stub::start(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/account") => stub::Answer::json(200, &view),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let mut tuning = fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = rig(RigOpts {
        tuning,
        ..RigOpts::default()
    });
    rig.host.set_door_base(stub.base());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    let past = rig.host.clock_now().as_u64() - 86_400_000;
    let stale = account_from_text(&held_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa"))
        .expect("the held view parses");
    let seq = rig.host.slot.govs().seed_view(ACCOUNT, &stale);
    Feed::delete_on(handle.as_ref(), ACCOUNT, Some(past), seq);
    let gov = rig
        .host
        .slot
        .govs()
        .get(ACCOUNT)
        .expect("the account's governor");
    gov.lock().set_stop(StopKind::Held);
    handle.refresh();
    assert!(
        wait_for(PATIENCE, || {
            stub.seen().iter().any(|s| s.path == "/v1/account")
        }),
        "the recheck goes under held"
    );
    assert!(
        rig.host.wait_snapshot(|s| s.stop.is_none()),
        "paid time clears the stop"
    );
    gov.lock().set_stop(StopKind::Unauthorized);
    handle.refresh();
    assert!(
        rig.host.wait_snapshot(|s| s
            .stop
            .as_ref()
            .is_some_and(|stop| *stop == SyncStop::Unauthorized)
            && s.deleted_on.is_none()),
        "no stale deleted after the recheck's view"
    );
    rig.host.slot.shutdown();
}

#[test]
fn recheck_sends_nothing_without_a_recheckable_stop() {
    let stub = stub::Stub::start(|seen| {
        panic!("unexpected {} {}", seen.method, seen.path);
    });
    let mut tuning = fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = rig(RigOpts {
        tuning,
        ..RigOpts::default()
    });
    rig.host.set_door_base(stub.base());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    rig.host.clock.advance(2 * 3_600_000);
    handle.refresh();
    std::thread::sleep(Duration::from_millis(300));
    rig.host
        .slot
        .govs()
        .get(ACCOUNT)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::Unauthorized);
    handle.refresh();
    assert!(
        rig.host
            .wait_snapshot(|s| s.stop == Some(SyncStop::Unauthorized)),
        "the 401 shows"
    );
    std::thread::sleep(Duration::from_millis(300));
    assert!(stub.seen().is_empty(), "no recheck went out");
    rig.host.slot.shutdown();
}

#[test]
fn limits_show_while_something_presses() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    assert_eq!(
        rig.host.snapshot().limits_now,
        None,
        "nothing presses on a fresh governor"
    );
    let now = rig.host.clock_now();
    let gov = rig.host.slot.govs().get(ACCOUNT).expect("the governor");
    gov.lock()
        .resume_day(now, store::utc_day(now), DAY_BUDGET + 1_000);
    let text = active_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa").replace(
        r#""bytes":1234,"held":1250,"objects":9"#,
        r#""bytes":5000000000,"held":5000000000,"objects":200000"#,
    );
    let view = account_from_text(&text).expect("the near-cap view parses");
    gov.lock().note_account(
        now,
        &view,
        Some(kalem_sync_engine::model::WallMillis::from_unix_ms(
            now.as_u64(),
        )),
    );
    assert!(gov.lock().near_cap(), "the view fills the storage");
    let key = kalem_sync_engine::model::Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").expect("a key");
    gov.lock().report_remote(
        now,
        &kalem_sync_engine::remote::RemoteOp::Get { key },
        &Err(kalem_sync_engine::remote::Fault::Quota(QuotaKind::Storage)),
        &mut || 7,
    );
    assert!(gov.lock().quota_holds(), "the 507 holds");
    handle.refresh();
    assert!(
        rig.host.wait_snapshot(|s| {
            s.limits_now
                == Some(SyncLimitsNow {
                    day_paused_until: Some(store::next_midnight(now)),
                    quota: true,
                    near_cap: true,
                })
        }),
        "every pressing limit shows"
    );
    rig.host.slot.shutdown();
}

#[test]
fn offline_after_a_minute_with_no_success() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    assert!(!rig.host.snapshot().offline, "a live network is online");
    rig.host.net_down.store(true, Ordering::SeqCst);
    let puts0 = rig.host.count("Put");
    write_scene(&mut project, &id, "Gerimis turun.\n");
    assert!(
        advance_until(&rig.host, &handle, || rig.host.count("Put") > puts0),
        "the edit attempts its push"
    );
    let puts = rig.host.count("Put");
    write_scene(&mut project, &id, "Gerimis deras.\n");
    assert!(
        advance_until(&rig.host, &handle, || rig.host.count("Put") > puts),
        "the retry attempts its push"
    );
    let first_at = rig
        .host
        .seen
        .lock()
        .unwrap()
        .ops
        .iter()
        .filter(|op| op.name == "Put")
        .map(|op| op.at)
        .nth(puts0)
        .expect("the first failed push ran");
    let elapsed = rig.host.clock_now().as_u64().saturating_sub(first_at);
    rig.host.clock.advance(59_000u64.saturating_sub(elapsed));
    handle.refresh();
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !rig.host.snapshot().offline,
        "59 s with no success still reads online"
    );
    rig.host.clock.advance(2_000);
    handle.refresh();
    assert!(
        rig.host.wait_snapshot(|s| s.offline),
        "a minute with no success reads offline"
    );
    rig.host.net_down.store(false, Ordering::SeqCst);
    write_scene(&mut project, &id, "Gerimis reda.\n");
    assert!(
        advance_until(&rig.host, &handle, || !rig.host.snapshot().offline),
        "the next success clears it"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_single_lost_request_never_reads_offline() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    rig.host.net_down.store(true, Ordering::SeqCst);
    let puts = rig.host.count("Put");
    let ops = rig.host.ops();
    write_scene(&mut project, &id, "Gerimis turun.\n");
    assert!(
        advance_until(&rig.host, &handle, || rig.host.count("Put") > puts),
        "the edit attempts its push"
    );
    let (done, heard) = mpsc::channel();
    handle.send(Msg::Close {
        shared: project.shared(),
        deadline: Instant::now() + Duration::from_secs(5),
        done,
    });
    heard.recv_timeout(PATIENCE).expect("the close is heard");
    assert_eq!(
        rig.host.count("Put"),
        puts + 1,
        "the one failed push went, and nothing else pushed"
    );
    assert_eq!(
        rig.host.ops(),
        ops + 1,
        "the one failed push went, and nothing else ran"
    );
    rig.host.clock.advance(15 * 60_000);
    handle.refresh();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.host.ops(), ops + 1, "nothing retried behind the close");
    assert!(
        !rig.host.snapshot().offline,
        "one lost request reads online, even fifteen minutes on"
    );
    rig.host.slot.shutdown();
}

#[test]
fn signing_out_clears_the_offline_streak() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    rig.host.net_down.store(true, Ordering::SeqCst);
    let puts = rig.host.count("Put");
    write_scene(&mut project, &id, "Gerimis turun.\n");
    assert!(
        advance_until(&rig.host, &handle, || rig.host.count("Put") > puts),
        "the edit attempts its push"
    );
    Feed::signed_out(handle.as_ref(), ACCOUNT);
    assert!(
        rig.host.wait_snapshot(|s| s.account.is_none()),
        "the sign-out lands"
    );
    rig.host.clock.advance(61_000);
    handle.refresh();
    std::thread::sleep(Duration::from_millis(300));
    let snap = rig.host.snapshot();
    assert!(!snap.offline, "no context, no offline");
    assert!(snap.account.is_none(), "still signed out");
    rig.host.slot.shutdown();
}

#[test]
fn a_failed_vault_persist_words_its_kind() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    rig.host.store_fs.fail_vault.store(true, Ordering::SeqCst);
    write_scene(&mut project, &id, "Gerimis turun.\n");
    assert!(
        advance_until(&rig.host, &handle, || {
            rig.host.snapshot().book.as_ref().is_some_and(|b| {
                b.state_not_saved && b.state_error == Some(SyncStateError::DiskFull)
            })
        }),
        "the full disk words itself"
    );
    rig.host.store_fs.fail_vault.store(false, Ordering::SeqCst);
    rig.host.clock.advance(3_000);
    handle.refresh();
    assert!(
        rig.host.wait_snapshot(|s| s
            .book
            .as_ref()
            .is_some_and(|b| { !b.state_not_saved && b.state_error.is_none() })),
        "a success clears both together"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_failed_reserve_write_is_not_a_day_pause() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    let now = rig.host.clock_now();
    rig.host
        .slot
        .govs()
        .get(ACCOUNT)
        .expect("the governor")
        .lock()
        .resume_day(now, store::utc_day(now), 1_000);
    *rig.host.store_fs.fail_device.lock().unwrap() = Some(std::io::ErrorKind::StorageFull);
    write_scene(&mut project, &id, "Gerimis turun.\n");
    assert!(
        advance_until(&rig.host, &handle, || {
            rig.host.snapshot().book.as_ref().is_some_and(|b| {
                b.state_not_saved && b.state_error == Some(SyncStateError::DiskFull)
            })
        }),
        "the failed device write words itself"
    );
    let snap = rig.host.snapshot();
    assert_eq!(snap.limits_now, None, "no day pause beside the disk error");
    assert!(
        snap.book.as_ref().is_some_and(|b| {
            b.state_not_saved && b.state_error == Some(SyncStateError::DiskFull)
        }),
        "the disk error still stands"
    );
    rig.host.slot.shutdown();
}

#[test]
fn failed_device_reserve_recovers_after_disk_space_returns() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    let now = rig.host.clock_now();
    let gov = rig.host.slot.govs().get(ACCOUNT).unwrap();
    gov.lock().resume_day(now, store::utc_day(now), 1_000);
    *rig.host.store_fs.fail_device.lock().unwrap() = Some(std::io::ErrorKind::StorageFull);
    write_scene(&mut project, &id, "Gerimis turun.\n");
    assert!(
        rig.host
            .wait_snapshot(|s| { s.book.as_ref().is_some_and(|b| b.state_not_saved) })
    );
    let sent = rig.host.ops();
    *rig.host.store_fs.fail_device.lock().unwrap() = None;

    rig.host.clock.advance(1_999);
    handle.refresh();
    assert!(
        !wait_for(Duration::from_millis(150), || rig.host.ops() != sent),
        "the reserve still waits"
    );
    rig.host.clock.advance(1);
    handle.refresh();
    assert!(
        rig.host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| !b.state_not_saved))
    );
    assert!(advance_until(&rig.host, &handle, || rig.host.ops() > sent));

    let path = rig.host.paths.device(ACCOUNT).unwrap();
    let saved = DeviceState::parse(&std::fs::read(path).unwrap()).unwrap();
    assert!(saved.day.unwrap().reserved > gov.lock().day_used(rig.host.clock_now()));
    rig.host.slot.shutdown();
}

#[test]
fn deleted_day_shows_under_a_401_with_no_request() {
    let stub = stub::Stub::start(|seen| {
        panic!("unexpected {} {}", seen.method, seen.path);
    });
    let rig = rig(RigOpts {
        refuse: Some("token-one".to_owned()),
        ..RigOpts::default()
    });
    rig.host.set_door_base(stub.base());
    store::write_current(rig.host.store_fs.as_ref(), &rig.host.paths, ACCOUNT).unwrap();
    let past = rig.host.clock_now().as_u64() - 86_400_000;
    store::note_delete_on(
        rig.host.store_fs.as_ref(),
        &rig.host.paths,
        ACCOUNT,
        Some(past),
    )
    .unwrap();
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
            .wait_snapshot(|s| s.stop == Some(SyncStop::Unauthorized)),
        "the refused token stops as 401"
    );
    assert!(
        rig.host.wait_snapshot(|s| s.deleted_on == Some(past)),
        "the cached day shows the deleted screen"
    );
    std::thread::sleep(Duration::from_millis(300));
    assert!(stub.seen().is_empty(), "no request went out");
    rig.host.slot.shutdown();
}

#[test]
fn kit_saved_day_reads_null_then_set() {
    {
        let rig = rig(RigOpts::default());
        let handle = rig.host.start();
        sign_in(&handle, ACCOUNT);
        assert!(
            rig.host.wait_snapshot(|s| s
                .account
                .as_ref()
                .is_some_and(|a| a.kit_saved_day.is_none())),
            "no KitDone reads null"
        );
        Feed::kit_pending(
            handle.as_ref(),
            ACCOUNT,
            false,
            Some("2027-01-04".to_owned()),
        );
        assert!(
            rig.host.wait_snapshot(|s| s
                .account
                .as_ref()
                .is_some_and(|a| { a.kit_saved_day.as_deref() == Some("2027-01-04") })),
            "the kit's message carries the day"
        );
        rig.host.slot.shutdown();
    }
    let rig = rig(RigOpts::default());
    rig.host
        .kit_days
        .lock()
        .unwrap()
        .insert(ACCOUNT.to_owned(), "2027-01-04".to_owned());
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    assert!(
        rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| a.kit_saved_day.as_deref() == Some("2027-01-04"))),
        "a stored day shows"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_book_bound_under_another_account_waits_for_it() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    handle.send(Msg::Open {
        shared: project.shared(),
        account: "acct-b".to_owned(),
        rpid: RPID_B.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        rig.host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| {
            b.keys == SyncKeys::Waiting && b.keys_wait == Some(SyncKeysWait::OtherAccount)
        })),
        "another account's book waits for it"
    );
    assert!(rig.host.snapshot().bound, "the open book is bound");
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn a_book_with_no_sign_in_waits_signed_out() {
    let rig = rig(RigOpts::default());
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
        rig.host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| {
            b.keys == SyncKeys::Waiting && b.keys_wait == Some(SyncKeysWait::SignedOut)
        })),
        "a signed-out book waits signed out"
    );
    assert!(rig.host.snapshot().bound, "the open book is bound");
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn a_book_whose_keys_read_fails_never_waits_on_the_store() {
    let rig = rig(RigOpts::default());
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
        rig.host.wait_snapshot(|s| s
            .book
            .as_ref()
            .is_some_and(|b| { b.keys == SyncKeys::Waiting && b.keys_wait.is_none() })),
        "a failed keys read waits with no store reason"
    );
    handle.send(Msg::Focus);
    assert!(
        wait_for(PATIENCE, || rig
            .host
            .seen
            .lock()
            .unwrap()
            .keys_saw_day
            .len()
            >= 2),
        "the focus retries the keys read"
    );
    rig.host.clock.advance(61_000);
    handle.refresh();
    assert!(
        rig.host.wait_snapshot(|s| s.offline
            && s.book
                .as_ref()
                .is_some_and(|b| { b.keys == SyncKeys::Waiting && b.keys_wait.is_none() })),
        "the failed reads feed offline, still with no store reason"
    );
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn a_book_whose_vault_holds_no_project_key_waits_reasonless() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    *rig.host.keys_answer.lock().unwrap() = KeysAnswer::NoProject;
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        rig.host.wait_snapshot(|s| s
            .book
            .as_ref()
            .is_some_and(|b| { b.keys == SyncKeys::Waiting && b.keys_wait.is_none() })),
        "no project key yet waits with no store reason"
    );
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn a_book_whose_keychain_misses_still_waits_on_the_store() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    *rig.host.keys_answer.lock().unwrap() = KeysAnswer::NoKeys;
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        rig.host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| {
            b.keys == SyncKeys::Waiting && b.keys_wait == Some(SyncKeysWait::Store)
        })),
        "a keychain miss waits on the store"
    );
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn a_book_whose_keys_cannot_be_had_waits_on_the_store() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    rig.host.tokens.lock().unwrap().remove(ACCOUNT);
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        rig.host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| {
            b.keys == SyncKeys::Waiting && b.keys_wait == Some(SyncKeysWait::Store)
        })),
        "a tokenless book waits on the store"
    );
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn a_book_whose_device_file_fails_never_waits_on_the_store() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, project, _id) = book("Kitab");
    *rig.host.store_fs.fail_device.lock().unwrap() = Some(std::io::ErrorKind::StorageFull);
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
        rig.host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| {
            b.keys == SyncKeys::Waiting
                && b.keys_wait.is_none()
                && b.state_error == Some(SyncStateError::DiskFull)
        })),
        "a failed device write waits reasonless with its kind"
    );
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn bound_shows_for_a_bound_book_while_the_worker_is_off() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let remote = tmp.path().join("remote");
    std::fs::create_dir_all(&remote).unwrap();
    let first = Host::new(&data, &remote, RigOpts::default());
    first.start();
    assert!(first.wait_snapshot(|s| s.run == SyncRun::Running));
    let second = Host::new(&data, &remote, RigOpts::default());
    let handle = second.start();
    assert!(second.wait_snapshot(|s| s.run
        == SyncRun::Off {
            reason: SyncOffReason::OtherWindow
        }));
    assert!(!second.snapshot().bound, "no book open, nothing bound");
    let (_tmp, _root, project, _id) = book("Kitab");
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        second.wait_snapshot(|s| s.bound && s.book.is_none()),
        "the bound book shows with no vault"
    );
    project.close().unwrap();
    second.slot.shutdown();
    first.slot.shutdown();
}

#[test]
fn bulk_ask_names_externally_deleted_scenes() {
    let rig = rig(RigOpts::default());
    let (_tmp, root, mut project, first) = book("Kitab");
    let mut scenes = vec![first];
    for n in 0..9 {
        scenes.push(add_scene(
            &mut project,
            &format!("Rooftop {n}"),
            "Adegan.\n",
        ));
    }
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    let shared = project.shared();
    for id in scenes.iter().skip(4) {
        let path = shared.sync_node_path(id).expect("every scene has its path");
        std::fs::remove_file(root.join(path)).unwrap();
    }
    write_scene(&mut project, &scenes[0], "Bertahan.\n");
    assert!(
        advance_until(&rig.host, &handle, || rig
            .host
            .snapshot()
            .ask
            .as_ref()
            .is_some_and(|ask| matches!(
                ask,
                crate::core::sync_model::SyncAsk::BulkDelete { .. }
            ))),
        "the bulk ask shows"
    );
    let titles = match rig.host.snapshot().ask.as_ref() {
        Some(crate::core::sync_model::SyncAsk::BulkDelete { n, titles, .. }) => {
            assert_eq!(*n, 6, "six scenes ask");
            titles.clone()
        }
        other => panic!("a bulk ask stands, got {other:?}"),
    };
    let mut titles = titles;
    titles.sort();
    let mut want: Vec<String> = (3..9).map(|n| format!("Rooftop {n}")).collect();
    want.sort();
    assert_eq!(titles, want, "all six titles survive the nodes");
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn bulk_ask_names_kalems_own_deleted_scenes() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, first) = book("Kitab");
    let mut scenes = vec![first];
    for n in 0..9 {
        scenes.push(add_scene(
            &mut project,
            &format!("Rooftop {n}"),
            "Adegan.\n",
        ));
    }
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    for id in scenes.iter().skip(4) {
        project.node_trash(id).unwrap();
    }
    project.trash_empty().unwrap();
    write_scene(&mut project, &scenes[0], "Bertahan.\n");
    assert!(
        advance_until(&rig.host, &handle, || rig
            .host
            .snapshot()
            .ask
            .as_ref()
            .is_some_and(|ask| matches!(
                ask,
                crate::core::sync_model::SyncAsk::BulkDelete { .. }
            ))),
        "the bulk ask shows"
    );
    let titles = match rig.host.snapshot().ask.as_ref() {
        Some(crate::core::sync_model::SyncAsk::BulkDelete { n, titles, .. }) => {
            assert_eq!(*n, 6, "six scenes ask");
            titles.clone()
        }
        other => panic!("a bulk ask stands, got {other:?}"),
    };
    let mut titles = titles;
    titles.sort();
    let mut want: Vec<String> = (3..9).map(|n| format!("Rooftop {n}")).collect();
    want.sort();
    assert_eq!(titles, want, "all six titles survive the nodes");
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn bulk_ask_names_sixty_externally_deleted_scenes_with_ten_titles() {
    let rig = rig(RigOpts::default());
    let (_tmp, root, mut project, first) = book("Kitab");
    let mut scenes = vec![first];
    for n in 0..60 {
        scenes.push(add_scene(
            &mut project,
            &format!("Rooftop {n:02}"),
            "Adegan.\n",
        ));
    }
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    let shared = project.shared();
    for id in scenes.iter().skip(1) {
        let path = shared.sync_node_path(id).expect("every scene has its path");
        std::fs::remove_file(root.join(path)).unwrap();
    }
    write_scene(&mut project, &scenes[0], "Bertahan.\n");
    assert!(
        advance_until(&rig.host, &handle, || rig
            .host
            .snapshot()
            .ask
            .as_ref()
            .is_some_and(|ask| matches!(
                ask,
                crate::core::sync_model::SyncAsk::BulkDelete { .. }
            ))),
        "the bulk ask shows"
    );
    let titles = match rig.host.snapshot().ask.as_ref() {
        Some(crate::core::sync_model::SyncAsk::BulkDelete { n, titles, .. }) => {
            assert_eq!(*n, 60, "sixty scenes ask");
            titles.clone()
        }
        other => panic!("a bulk ask stands, got {other:?}"),
    };
    assert_eq!(titles.len(), 10, "ten titles ride the ask");
    for title in &titles {
        assert!(
            title.starts_with("Rooftop "),
            "a deleted scene's title, got {title:?}"
        );
    }
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn bulk_ask_names_twenty_five_trashed_scenes_with_ten_titles() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, first) = book("Kitab");
    let mut scenes = vec![first];
    for n in 0..25 {
        scenes.push(add_scene(
            &mut project,
            &format!("Rooftop {n:02}"),
            "Adegan.\n",
        ));
    }
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    for id in scenes.iter().skip(1) {
        project.node_trash(id).unwrap();
    }
    project.trash_empty().unwrap();
    write_scene(&mut project, &scenes[0], "Bertahan.\n");
    assert!(
        advance_until(&rig.host, &handle, || rig
            .host
            .snapshot()
            .ask
            .as_ref()
            .is_some_and(|ask| matches!(
                ask,
                crate::core::sync_model::SyncAsk::BulkDelete { .. }
            ))),
        "the bulk ask shows"
    );
    let titles = match rig.host.snapshot().ask.as_ref() {
        Some(crate::core::sync_model::SyncAsk::BulkDelete { n, titles, .. }) => {
            assert_eq!(*n, 25, "twenty-five scenes ask");
            titles.clone()
        }
        other => panic!("a bulk ask stands, got {other:?}"),
    };
    assert_eq!(titles.len(), 10, "ten titles ride the ask");
    for title in &titles {
        assert!(
            title.starts_with("Rooftop "),
            "a deleted scene's title, got {title:?}"
        );
    }
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn a_key_notice_names_its_scene_by_id_on_a_real_scene() {
    let rig = rig(RigOpts::default());
    let (_tmp, root, mut project, id) = book("Kitab");
    let handle = rig.host.start();
    open_and_settle_on(&handle, &rig.host, &project);
    let (done, heard) = mpsc::channel();
    handle.send(Msg::Close {
        shared: project.shared(),
        deadline: Instant::now() + Duration::from_secs(5),
        done,
    });
    heard.recv_timeout(PATIENCE).expect("the close is heard");
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        rig.host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| {
            b.keys == SyncKeys::Ok && b.stage == crate::core::sync_model::SyncStage::Idle
        })),
        "the reopened book idles"
    );
    let shared = project.shared();
    let path = shared.sync_node_path(&id).expect("the scene has its path");
    let file = root.join(&path);
    let bytes = std::fs::read(&file).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("title: Perjalanan"), "the title line stands");
    let broken = text.replacen("title: Perjalanan", "title: [broken", 1);
    std::fs::write(&file, broken).unwrap();
    let _other = add_scene(&mut project, "Mercusuar", "Cahaya.\n");
    assert!(
        advance_until(&rig.host, &handle, || {
            rig.host.snapshot().book.as_ref().is_some_and(|b| {
                b.key_notices
                    .iter()
                    .any(|n| n.kind == crate::core::sync_model::SyncKeyKind::BrokenLocal)
            })
        }),
        "the broken edit holds local with its notice"
    );
    let notice = rig
        .host
        .snapshot()
        .book
        .as_ref()
        .expect("the book stands")
        .key_notices
        .iter()
        .find(|n| n.kind == crate::core::sync_model::SyncKeyKind::BrokenLocal)
        .expect("the notice stands")
        .clone();
    assert_eq!(notice.node_id.as_deref(), Some(id.as_str()));
    let node_id = notice.node_id.expect("the notice names its scene");
    assert!(!node_id.contains(&path), "no path in the id: {node_id:?}");
    assert!(
        !node_id.contains("Perjalanan"),
        "no title in the id: {node_id:?}"
    );
    assert_eq!(
        notice.name.as_deref(),
        Some("Perjalanan"),
        "the live binder still titles it"
    );
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn keychain_ok_follows_the_probe() {
    let rig = rig(RigOpts::default());
    rig.host.keychain_ok.store(false, Ordering::SeqCst);
    let handle = rig.host.start();
    assert!(
        rig.host.wait_snapshot(|s| !s.keychain_ok),
        "a failed probe shows"
    );
    assert_eq!(
        rig.host.probe_calls.load(Ordering::SeqCst),
        1,
        "the start probes once"
    );
    rig.host.keychain_ok.store(true, Ordering::SeqCst);
    handle.send(Msg::Focus);
    assert!(
        rig.host.wait_snapshot(|s| s.keychain_ok),
        "a focus retries the probe"
    );
    assert_eq!(
        rig.host.probe_calls.load(Ordering::SeqCst),
        2,
        "the healing focus probes"
    );
    handle.send(Msg::Focus);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        rig.host.probe_calls.load(Ordering::SeqCst),
        2,
        "a focus while true probes nothing"
    );
    assert!(
        rig.host.snapshot().keychain_ok,
        "still true, without a probe"
    );
    rig.host.slot.shutdown();
}
