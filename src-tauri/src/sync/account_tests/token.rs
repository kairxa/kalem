use super::*;

#[test]
fn each_token_command_sends_its_route_and_bearer() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/account") => Answer::json(200, &account_json()),
        ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
        ("GET", "/v1/devices") => Answer::json(
            200,
            &devices_json(&KEY_BYTES, w::ACCOUNT, &id('d'), &id('e')),
        ),
        ("PATCH", _) => Answer::status(204),
        ("DELETE", _) => Answer::status(204),
        ("POST", "/v1/redeem") => Answer::json(200, &redeem_json()),
        ("GET", "/v1/billing") => Answer::json(200, &billing_json()),
        ("POST", "/v1/auth/sign-out") => Answer::status(204),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let bearer = format!("Bearer {TOKEN}");
    let cases: Vec<(Req, Vec<(&str, String)>)> = vec![
        (
            Req::Account,
            vec![("GET", "/v1/account".into()), ("GET", "/v1/meta".into())],
        ),
        (Req::Devices, vec![("GET", "/v1/devices".into())]),
        (
            Req::DeviceLabel {
                id: id('d'),
                label: "Harbour desk".into(),
            },
            vec![("PATCH", format!("/v1/devices/{}", id('d')))],
        ),
        (
            Req::DeviceRemove { id: id('e') },
            vec![("DELETE", format!("/v1/devices/{}", id('e')))],
        ),
        (
            Req::Redeem {
                code: Zeroizing::new("KALEM-1".into()),
            },
            vec![("POST", "/v1/redeem".into())],
        ),
        (Req::Billing, vec![("GET", "/v1/billing".into())]),
        (Req::Signout, vec![("POST", "/v1/auth/sign-out".into())]),
    ];
    for (req, expected) in cases {
        let at = rig.stub.seen().len();
        lane.call(req).expect("the command answers");
        let seen = rig.stub.seen();
        let fresh = &seen[at..];
        assert_eq!(
            fresh.len(),
            expected.len(),
            "one route per command, no more"
        );
        for (got, (method, path)) in fresh.iter().zip(expected.iter()) {
            assert_eq!(got.method, *method);
            assert_eq!(got.path, *path);
            if *path == "/v1/meta" {
                assert_eq!(got.header("authorization"), None, "meta carries no token");
            } else {
                assert_eq!(
                    got.header("authorization"),
                    Some(bearer.as_str()),
                    "the bearer token rides"
                );
            }
        }
    }
    let patched = rig
        .stub
        .seen()
        .into_iter()
        .find(|s| s.method == "PATCH")
        .expect("the patch went out");
    assert!(
        !patched
            .body
            .windows(b"Harbour desk".len())
            .any(|w| w == b"Harbour desk"),
        "the sealed label carries no cleartext"
    );
    let redeemed = rig
        .stub
        .seen()
        .into_iter()
        .find(|s| s.path == "/v1/redeem")
        .expect("the redeem went out");
    assert!(
        redeemed.body.windows(7).any(|w| w == b"KALEM-1"),
        "the code goes as typed"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn the_lane_runs_on_its_own_door() {
    let rig = lane_rig(|_| {
        Answer::json(
            200,
            &devices_json(&KEY_BYTES, w::ACCOUNT, &id('d'), &id('e')),
        )
    });
    rig.seed(w::ACCOUNT);
    let (handle, lane) = rig.start();
    let (_tmp, _root, project, _id) = w::book("Kitab");
    w::open_and_settle_on(&handle, &rig.rig.host, &project);
    handle.cancel_current();
    assert!(
        rig.rig.host.seen.lock().unwrap().doors[0].is_cancelled(),
        "the worker's flag is set"
    );
    let out = lane.call(Req::Devices).expect("the lane answers");
    assert!(
        matches!(out, Reply::Devices(SyncDevices::Listed { .. })),
        "the account call still succeeds"
    );
    assert_eq!(rig.stub.seen().len(), 1);
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_stop_refuses_token_commands_without_a_request() {
    for with_book in [false, true] {
        let rig = lane_rig(|_| Answer::json(200, r#"{"devices":[]}"#));
        rig.seed(w::ACCOUNT);
        let (handle, lane) = rig.start();
        assert!(rig.rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
        if with_book {
            let (_tmp, _root, project, _id) = w::book("Kitab");
            w::open_and_settle_on(&handle, &rig.rig.host, &project);
        }
        rig.rig
            .host
            .slot
            .govs()
            .get_or(w::ACCOUNT, || SharedGovernor::with_policy(Policy::Hosted))
            .lock()
            .set_stop(StopKind::Unauthorized);
        let err = lane.call(Req::Devices).err().expect("the stop refuses");
        assert_eq!(err.kind, ErrorKind::Busy);
        assert!(
            rig.stub.seen().is_empty(),
            "with_book={with_book}: no request went out"
        );
        assert!(
            rig.rig
                .host
                .wait_snapshot(|s| s.stop == Some(SyncStop::Unauthorized)),
            "with_book={with_book}: the snapshot shows the stop"
        );
        rig.rig.host.slot.shutdown();
    }
}

#[test]
fn a_stop_with_no_book_open_reaches_the_snapshot() {
    let rig = lane_rig(|seen| {
        assert_eq!(seen.path, "/v1/devices");
        Answer::json(401, r#"{"error":"unauthorized"}"#)
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    assert!(rig.rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    std::thread::sleep(Duration::from_millis(500));
    let err = lane.call(Req::Devices).err().expect("the stop errors");
    assert_eq!(err.kind, ErrorKind::Busy);
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.stop == Some(SyncStop::Unauthorized)),
        "the stop shows with no book open"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn sign_out_under_a_401_stop_is_local() {
    for stop in [StopKind::Unauthorized, StopKind::ClientTooOld] {
        let rig = lane_rig(|_| Answer::json(200, r#"{"devices":[]}"#));
        rig.seed(w::ACCOUNT);
        let (handle, lane) = rig.start();
        assert!(
            rig.rig.host.wait_snapshot(|s| s.run == SyncRun::Running),
            "the worker runs"
        );
        rig.rig
            .host
            .slot
            .govs()
            .get_or(w::ACCOUNT, || SharedGovernor::with_policy(Policy::Hosted))
            .lock()
            .set_stop(stop);
        let out = lane.call(Req::Signout).expect("the sign-out answers");
        assert!(
            matches!(
                out,
                Reply::Signout(SyncSignout::SignedOut {
                    revoked: false,
                    keys_removed: true,
                })
            ),
            "stop {stop:?}: local with revoked: false"
        );
        assert!(
            rig.stub.seen().is_empty(),
            "stop {stop:?}: the refused call is never sent"
        );
        assert!(
            rig.secrets.all().is_empty(),
            "stop {stop:?}: no keychain item survives"
        );
        assert!(
            store::read_current(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths)
                .unwrap()
                .is_none(),
            "stop {stop:?}: the pointer is gone"
        );
        assert!(
            rig.rig.host.slot.govs().get(w::ACCOUNT).is_none(),
            "stop {stop:?}: the governor is gone"
        );
        assert_eq!(handle.current_account(), None);
        rig.rig.host.slot.shutdown();
    }
}

#[test]
fn a_401_past_the_cached_day_survives_a_refused_sync_account() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/account") => Answer::json(200, &account_json()),
        ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
        ("GET", "/v1/devices") => Answer::json(401, r#"{"error":"unauthorized"}"#),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let out = lane.call(Req::Account).expect("the account answers");
    assert!(matches!(out, Reply::Account(_)), "the trial view lands");
    assert_eq!(
        store::delete_on_of(
            rig.rig.host.store_fs.as_ref(),
            &rig.rig.host.paths,
            w::ACCOUNT
        ),
        Some(1_794_709_600_000),
        "the view's day caches"
    );
    let err = lane.call(Req::Devices).err().expect("the 401 errors");
    assert_eq!(err.kind, ErrorKind::Busy);
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .stop
            .as_ref()
            .is_some_and(|stop| *stop == SyncStop::Unauthorized)
            && s.deleted_on == Some(1_794_709_600_000)),
        "the deleted day shows under the 401"
    );
    let out = lane.call(Req::Account).expect("the account answers");
    assert!(
        matches!(
            out,
            Reply::Account(crate::core::sync_model::SyncAccount {
                view: None,
                unavailable: Some(SyncUnavailable::Stopped),
                ..
            })
        ),
        "stopped with no view"
    );
    assert_eq!(
        rig.stub
            .seen()
            .iter()
            .filter(|s| s.path == "/v1/account")
            .count(),
        1,
        "the refused fetch sent nothing"
    );
    assert_eq!(
        store::delete_on_of(
            rig.rig.host.store_fs.as_ref(),
            &rig.rig.host.paths,
            w::ACCOUNT
        ),
        Some(1_794_709_600_000),
        "the refused fetch keeps the cache"
    );
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .stop
            .as_ref()
            .is_some_and(|stop| *stop == SyncStop::Unauthorized)
            && s.deleted_on == Some(1_794_709_600_000)),
        "the deleted day still shows"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_offline_sync_account_keeps_the_cached_day() {
    let rig = lane_rig(|_| panic!("nothing is sent")).with_dead_door();
    rig.seed(w::ACCOUNT);
    store::note_delete_on(
        rig.rig.host.store_fs.as_ref(),
        &rig.rig.host.paths,
        w::ACCOUNT,
        Some(1_794_709_600_000),
    )
    .unwrap();
    let (_handle, lane) = rig.start();
    let out = lane.call(Req::Account).expect("the account answers");
    assert!(
        matches!(
            out,
            Reply::Account(crate::core::sync_model::SyncAccount {
                view: None,
                unavailable: Some(SyncUnavailable::Offline),
                ..
            })
        ),
        "offline with no view"
    );
    assert_eq!(
        store::delete_on_of(
            rig.rig.host.store_fs.as_ref(),
            &rig.rig.host.paths,
            w::ACCOUNT
        ),
        Some(1_794_709_600_000),
        "the offline fetch keeps the cache"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_good_meta_clears_a_stale_lobby_426() {
    let challenge = id('c');
    let challenges = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let rig = lane_rig({
        let challenges = Arc::clone(&challenges);
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => {
                if challenges.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Answer::json(426, r#"{"error":"client_too_old"}"#);
                }
                Answer::json(201, &challenge_json(&challenge))
            }
            ("GET", "/v1/account") => Answer::json(200, &account_json()),
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    })
    .with_version("0.2.0");
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let err = lane.call(Req::SignupStart).err().expect("the 426 errors");
    assert_eq!(err.kind, ErrorKind::Busy, "the lobby stops as 426");
    lane.call(Req::Account).expect("the account answers");
    lane.call(Req::SignupStart).expect("the start goes again");
    let metas = rig
        .stub
        .seen()
        .iter()
        .filter(|s| s.path == "/v1/meta")
        .count();
    assert_eq!(
        metas, 1,
        "the checkout's meta clears it; the start probes no second one"
    );
    assert!(
        rig.stub
            .seen()
            .iter()
            .filter(|s| s.path == "/v1/challenge")
            .count()
            == 2,
        "the cleared lobby sends"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_signed_in_start_rechecks_a_stale_lobby_426() {
    let challenge = id('c');
    let challenges = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let rig = lane_rig({
        let challenges = Arc::clone(&challenges);
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => {
                if challenges.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Answer::json(426, r#"{"error":"client_too_old"}"#);
                }
                Answer::json(201, &challenge_json(&challenge))
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    })
    .with_version("0.2.0");
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let err = lane.call(Req::SignupStart).err().expect("the 426 errors");
    assert_eq!(err.kind, ErrorKind::Busy, "the lobby stops as 426");
    lane.call(Req::SignupStart).expect("the start goes again");
    assert!(
        rig.stub.seen().iter().any(|s| s.path == "/v1/meta"),
        "the start probes meta first"
    );
    assert!(
        rig.stub
            .seen()
            .iter()
            .filter(|s| s.path == "/v1/challenge")
            .count()
            == 2,
        "the cleared lobby sends"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_signed_out_lobby_426_clears_on_a_good_meta() {
    let challenge = id('c');
    let challenges = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let rig = lane_rig({
        let challenges = Arc::clone(&challenges);
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => match challenges.fetch_add(1, Ordering::SeqCst) {
                0 | 2 => Answer::json(426, r#"{"error":"client_too_old"}"#),
                _ => Answer::json(201, &challenge_json(&challenge)),
            },
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    })
    .with_version("0.2.0");
    let (_handle, lane) = rig.start();
    let metas = || {
        rig.stub
            .seen()
            .iter()
            .filter(|s| s.path == "/v1/meta")
            .count()
    };
    let err = lane.call(Req::SignupStart).err().expect("the 426 errors");
    assert_eq!(err.kind, ErrorKind::Busy, "the lobby stops as 426");
    lane.call(Req::SignupStart).expect("the start goes again");
    assert_eq!(metas(), 1, "one probe clears the lobby");
    let err = lane.call(Req::SignupStart).err().expect("the 426 errors");
    assert_eq!(err.kind, ErrorKind::Busy);
    let at = rig.stub.seen().len();
    let err = lane
        .call(Req::SignupStart)
        .err()
        .expect("the refused start errors");
    assert_eq!(err.kind, ErrorKind::Busy);
    assert_eq!(rig.stub.seen().len(), at, "no probe within the hour");
    assert_eq!(metas(), 1, "still one probe");
    rig.clock.advance(3_600_001);
    lane.call(Req::SignupStart).expect("the start goes again");
    assert_eq!(metas(), 2, "the hour probes again");
    rig.rig.host.slot.shutdown();
}

fn redeem_grant_json() -> String {
    format!(r#"{{"account":{}}}"#, redeem_grant_account())
}

fn redeem_grant_account() -> String {
    account_json()
        .replace("\"state\":\"trial\"", "\"state\":\"active\"")
        .replace("\"codeUntil\":null", "\"codeUntil\":1810000000000")
        .replace("\"deleteOn\":1794709600000", "\"deleteOn\":1817776000000")
        .replace("\"storage\":100000000", "\"storage\":5000000000")
}

#[test]
fn a_consumed_redeem_code_survives_failed_and_paced_checkout() {
    use crate::core::sync_model::SyncAccountStatus;
    use kalem_sync_engine::gov::PACE_BURST;
    use kalem_sync_engine::hosted::account::account_from_text;
    use std::sync::atomic::AtomicBool;

    for paced in [false, true] {
        let consumed = Arc::new(AtomicBool::new(false));
        let failed_meta = Arc::new(AtomicBool::new(false));
        let rig = lane_rig({
            let consumed = consumed.clone();
            let failed_meta = failed_meta.clone();
            move |seen| match (seen.method.as_str(), seen.path.as_str()) {
                ("POST", "/v1/redeem") if !consumed.swap(true, Ordering::SeqCst) => {
                    Answer::json(200, &redeem_grant_json())
                }
                ("GET", "/v1/meta") if !paced && !failed_meta.swap(true, Ordering::SeqCst) => {
                    Answer::json(500, r#"{"error":"unavailable"}"#)
                }
                ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
                ("GET", "/v1/account") => Answer::json(200, &redeem_grant_account()),
                _ => panic!("unexpected {} {}", seen.method, seen.path),
            }
        })
        .with_checkout();
        let account = id('q');
        rig.seed(&account);
        let (_handle, lane) = rig.start();
        let gov = rig
            .rig
            .host
            .slot
            .govs()
            .get_or(&account, || SharedGovernor::with_policy(Policy::Hosted));
        let now = (rig.clock.clock())();
        let metered = account_from_text(
            &account_json()
                .replace("\"bytes\":0", "\"bytes\":1234567")
                .replace("\"downloadedToday\":0", "\"downloadedToday\":20000000"),
        )
        .unwrap();
        {
            let mut gov = gov.lock();
            gov.note_account(now, &metered, None);
            if paced {
                for _ in 1..PACE_BURST {
                    gov.report_account(now, AccountOutcome::Success, &mut || 0);
                }
            }
        }
        let Reply::Redeem(SyncRedeem::Redeemed { account: granted }) = lane
            .call(Req::Redeem {
                code: Zeroizing::new("KALEM-1".into()),
            })
            .expect("a consumed code is a successful redeem")
        else {
            panic!("the redeem must return its grant");
        };
        assert!(consumed.load(Ordering::SeqCst));
        assert_eq!(failed_meta.load(Ordering::SeqCst), !paced);
        assert_eq!(granted.state, SyncAccountStatus::Active);
        assert_eq!(granted.limits.storage, 5_000_000_000);
        assert_eq!(granted.usage.bytes, metered.usage.bytes);
        assert!(!granted.checkout);
        assert_eq!(gov.lock().stopped(), None);
        assert_eq!(
            gov.lock()
                .latest_account()
                .unwrap()
                .1
                .usage
                .downloaded_today,
            20_000_000
        );
        assert_eq!(
            store::delete_on_of(
                rig.rig.host.store_fs.as_ref(),
                &rig.rig.host.paths,
                &account
            ),
            Some(granted.delete_on)
        );
        assert!(rig.rig.host.wait_snapshot(|s| {
            s.account
                .as_ref()
                .and_then(|account| account.view.as_ref())
                .is_some_and(|view| view.delete_on == granted.delete_on)
        }));
        rig.clock.advance(60_000);
        let Reply::Account(later) = lane.call(Req::Account).expect("checkout can be retried")
        else {
            panic!("expected Account");
        };
        assert!(later.view.unwrap().checkout);
        let routes = rig.stub.seen();
        assert_eq!(
            routes
                .iter()
                .filter(|seen| seen.path == "/v1/redeem")
                .count(),
            1
        );
        assert_eq!(
            routes.iter().filter(|seen| seen.path == "/v1/meta").count(),
            if paced { 1 } else { 2 }
        );
        rig.rig.host.slot.shutdown();
    }
}

#[test]
fn redeem_publishes_before_checkout_and_returns_the_newer_live_view() {
    use kalem_sync_engine::hosted::account::account_from_text;

    let (entered, waiting) = mpsc::channel();
    let (release, paused) = mpsc::channel();
    let paused = Mutex::new(paused);
    let mut timeouts = lane_timeouts();
    timeouts.first_byte_base = Duration::from_secs(6);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/redeem") => Answer::json(200, &redeem_grant_json()),
            ("GET", "/v1/meta") => {
                entered.send(()).unwrap();
                paused
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap();
                Answer::json(200, &meta_json())
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    )
    .with_checkout()
    .with_timeouts(timeouts);
    let account = id('q');
    rig.seed(&account);
    let (_handle, lane) = rig.start();
    let request = std::thread::spawn(move || {
        lane.call(Req::Redeem {
            code: Zeroizing::new("KALEM-1".into()),
        })
    });
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    let pointer_during_meta = store::delete_on_of(
        rig.rig.host.store_fs.as_ref(),
        &rig.rig.host.paths,
        &account,
    );
    let gov = rig.rig.host.slot.govs().get(&account).unwrap();
    let now = (rig.clock.clock())();
    let live_view =
        account_from_text(&redeem_grant_account().replace("1817776000000", "1830000000000"))
            .unwrap();
    let live_receipt = gov.receipts().account(|| now, false);
    assert!(
        gov.lock()
            .note_account_stamped(&live_receipt, &live_view, None)
    );
    release.send(()).unwrap();
    let Reply::Redeem(SyncRedeem::Redeemed { account: shown }) = request.join().unwrap().unwrap()
    else {
        panic!("expected Redeemed");
    };
    assert_eq!(pointer_during_meta, Some(1_817_776_000_000));
    assert_eq!(shown.delete_on, live_view.delete_on.as_u64());
    assert!(shown.checkout);
    rig.rig.host.slot.shutdown();
}
