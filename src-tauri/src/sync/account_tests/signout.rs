use super::*;

#[test]
fn sign_out_during_a_stalled_put_sends_the_token_call() {
    let rig = lane_rig(|seen| {
        assert_eq!(seen.path, "/v1/auth/sign-out");
        Answer::status(204)
    });
    rig.seed(w::ACCOUNT);
    let (handle, lane) = rig.start();
    let (_tmp, _root, mut project, id) = w::book("Kitab");
    w::open_and_settle_on(&handle, &rig.rig.host, &project);
    let entered = w::arm_gate(&rig.rig.host);
    w::write_scene(&mut project, &id, "Badai.\n");
    handle.send(Msg::Hint(SyncHint::SceneSwitch {
        node_id: id.clone(),
    }));
    entered
        .recv_timeout(Duration::from_secs(20))
        .expect("an op entered the gate");
    rig.rig.host.tokens.lock().unwrap().remove(w::ACCOUNT);
    let ops = rig.rig.host.ops();
    let out = lane.call(Req::Signout).expect("the sign-out answers");
    assert!(
        matches!(
            out,
            Reply::Signout(SyncSignout::SignedOut {
                revoked: true,
                keys_removed: true,
            })
        ),
        "the token call went out"
    );
    let seen = rig.stub.seen();
    assert_eq!(seen.len(), 1, "the sign-out did not wait for the PUT");
    assert_eq!(seen[0].method, "POST");
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Waiting))
    );
    w::release_gate(&rig.rig.host);
    std::thread::sleep(Duration::from_millis(200));
    let seen = rig.rig.host.seen.lock().unwrap();
    assert_eq!(
        seen.ops.len(),
        ops,
        "no request went out after the sign-out"
    );
    assert!(!seen.ops[ops - 1].ok, "the stalled op ended cancelled");
    drop(seen);
    rig.rig.host.slot.shutdown();
}

#[test]
fn sign_out_sends_no_dying_token_after_the_revoke() {
    let opts = w::RigOpts {
        polls: true,
        ..w::RigOpts::default()
    };
    let rig = lane_rig_with_opts(opts, |seen| {
        if seen.path == "/v1/auth/sign-out" {
            std::thread::sleep(Duration::from_millis(300));
            return Answer::status(204);
        }
        Answer::status(404)
    });
    rig.seed(w::ACCOUNT);
    rig.rig.host.set_door_base(rig.stub.base());
    let (handle, lane) = rig.start();
    let (_tmp, _root, mut project, id) = w::book("Kitab");
    w::open_and_settle_on(&handle, &rig.rig.host, &project);
    let entered = w::arm_gate(&rig.rig.host);
    w::write_scene(&mut project, &id, "Badai.\n");
    handle.send(Msg::Hint(SyncHint::SceneSwitch {
        node_id: id.clone(),
    }));
    entered
        .recv_timeout(Duration::from_secs(20))
        .expect("an op entered the gate");
    rig.rig.host.clock.advance(61_000);
    let ops = rig.rig.host.ops();
    let out = lane.call(Req::Signout).expect("the sign-out answers");
    assert!(
        matches!(
            out,
            Reply::Signout(SyncSignout::SignedOut {
                revoked: true,
                keys_removed: true,
            })
        ),
        "the server ended the token"
    );
    assert!(
        store::read_current(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths)
            .unwrap()
            .is_none(),
        "the pointer is gone"
    );
    assert_eq!(handle.current_account(), None, "the current cleared");
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Waiting))
    );
    w::release_gate(&rig.rig.host);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        handle.current_account(),
        None,
        "no resurrection after the idle"
    );
    let seen = rig.stub.seen();
    assert_eq!(seen.len(), 1, "only the sign-out went out: {seen:?}");
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v1/auth/sign-out");
    assert_eq!(
        rig.rig.host.ops(),
        ops,
        "no worker op went out after the revoke"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn this_marks_the_current_row_with_no_book_open() {
    let this = id('d');
    let other = id('e');
    let rig =
        lane_rig(move |_| Answer::json(200, &devices_json(&KEY_BYTES, w::ACCOUNT, &this, &other)));
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let Reply::Devices(SyncDevices::Listed { devices }) =
        lane.call(Req::Devices).expect("devices answers")
    else {
        panic!("the list answers");
    };
    assert_eq!(devices.len(), 2);
    assert!(devices[0].this, "the flagged row is this device");
    assert!(!devices[1].this);
    assert_eq!(devices[0].label.as_deref(), Some("Harbour desk"));
    assert_eq!(devices[1].label, None);
    rig.rig.host.slot.shutdown();
}

#[test]
fn removing_this_device_signs_out_without_a_book() {
    {
        let rig = lane_rig(remove_script);
        rig.seed(w::ACCOUNT);
        let (handle, lane) = rig.start();
        let out = lane
            .call(Req::DeviceRemove { id: id('d') })
            .expect("the remove answers");
        assert!(
            matches!(out, Reply::DeviceRemove(SyncDeviceRemove::Removed)),
            "this device signs out"
        );
        let seen = rig.stub.seen();
        assert!(
            seen.iter()
                .all(|s| s.path != format!("/v1/devices/{}", id('d'))),
            "no delete for the current row"
        );
        assert!(
            seen.iter().any(|s| s.path == "/v1/auth/sign-out"),
            "the sign-out went instead"
        );
        assert!(rig.secrets.all().is_empty(), "the keychain is clear");
        assert_eq!(handle.current_account(), None);
        rig.rig.host.slot.shutdown();
    }
    {
        let rig = lane_rig(remove_script);
        rig.seed(w::ACCOUNT);
        let (_handle, lane) = rig.start();
        let out = lane
            .call(Req::DeviceRemove { id: id('e') })
            .expect("the remove answers");
        assert!(
            matches!(out, Reply::DeviceRemove(SyncDeviceRemove::Removed)),
            "the other device is removed"
        );
        let seen = rig.stub.seen();
        assert!(
            seen.iter()
                .any(|s| s.method == "DELETE" && s.path == format!("/v1/devices/{}", id('e'))),
            "the delete went out"
        );
        assert!(!rig.secrets.all().is_empty(), "the keychain stays");
        let out = lane.call(Req::Devices).expect("devices still answers");
        assert!(
            matches!(out, Reply::Devices(SyncDevices::Listed { .. })),
            "no 401 follows"
        );
        rig.rig.host.slot.shutdown();
    }
}

#[test]
fn device_ids_that_are_not_the_one_spelling_are_never_sent() {
    for bad in [
        format!("{}?x=1", id('e')),
        format!("{}/../{}", id('e'), id('d')),
        "short".to_owned(),
        "aaaaaaaaaaaaaaaaaaaaaaaaab".to_owned(),
    ] {
        {
            let rig = lane_rig(|_| Answer::status(204));
            rig.seed(w::ACCOUNT);
            let (_handle, lane) = rig.start();
            let out = lane
                .call(Req::DeviceLabel {
                    id: bad.clone(),
                    label: "Harbour desk".into(),
                })
                .expect("the label answers");
            assert!(
                matches!(out, Reply::DeviceLabel(SyncDeviceLabel::Gone)),
                "{bad}: the label is gone"
            );
            assert!(rig.stub.seen().is_empty(), "{bad}: nothing was sent");
            rig.rig.host.slot.shutdown();
        }
        {
            let rig = lane_rig(|seen| {
                if seen.path == "/v1/devices" {
                    Answer::json(
                        200,
                        &devices_json(&KEY_BYTES, w::ACCOUNT, &id('d'), &id('e')),
                    )
                } else {
                    Answer::status(204)
                }
            });
            rig.seed(w::ACCOUNT);
            let (_handle, lane) = rig.start();
            lane.call(Req::Devices).expect("the list primes");
            let out = lane
                .call(Req::DeviceRemove { id: bad.clone() })
                .expect("the remove answers");
            assert!(
                matches!(out, Reply::DeviceRemove(SyncDeviceRemove::Removed)),
                "{bad}: the remove lands locally"
            );
            let seen = rig.stub.seen();
            assert!(
                seen.iter().all(|s| s.method != "DELETE"),
                "{bad}: no delete went out: {seen:?}"
            );
            rig.rig.host.slot.shutdown();
        }
    }
}

#[test]
fn a_respelled_own_id_still_takes_the_this_device_path() {
    {
        let rig = lane_rig(remove_script);
        rig.seed(w::ACCOUNT);
        let (handle, lane) = rig.start();
        let out = lane
            .call(Req::DeviceRemove {
                id: id('d').to_ascii_uppercase(),
            })
            .expect("the remove answers");
        assert!(
            matches!(out, Reply::DeviceRemove(SyncDeviceRemove::Removed)),
            "the respelled own id signs out"
        );
        let seen = rig.stub.seen();
        assert!(
            seen.iter().all(|s| s.method != "DELETE"),
            "no delete went out"
        );
        assert!(
            seen.iter().any(|s| s.path == "/v1/auth/sign-out"),
            "the sign-out went instead"
        );
        assert!(rig.secrets.all().is_empty(), "the keychain is clear");
        assert_eq!(handle.current_account(), None);
        rig.rig.host.slot.shutdown();
    }
    {
        let rig = lane_rig(|_| Answer::status(204));
        rig.seed(w::ACCOUNT);
        let (_handle, lane) = rig.start();
        let out = lane
            .call(Req::DeviceLabel {
                id: id('e').to_ascii_uppercase(),
                label: "Harbour desk".into(),
            })
            .expect("the label answers");
        assert!(
            matches!(out, Reply::DeviceLabel(SyncDeviceLabel::Ok)),
            "the patch landed"
        );
        let seen = rig.stub.seen();
        assert_eq!(seen.len(), 1, "the patch went out once");
        assert_eq!(
            seen[0].path,
            format!("/v1/devices/{}", id('e')),
            "the one spelling went out"
        );
        rig.rig.host.slot.shutdown();
    }
}

#[test]
fn a_second_window_gets_no_account_lane() {
    let mut opts = w::RigOpts::default();
    opts.tuning.try_lock = |_| Err(std::fs::TryLockError::WouldBlock);
    let rig = lane_rig_with_opts(opts, |_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    assert!(rig.rig.host.wait_snapshot(|s| s.run
        == SyncRun::Off {
            reason: SyncOffReason::OtherWindow
        }));
    for req in [
        Req::Account,
        Req::Devices,
        Req::DeviceLabel {
            id: id('d'),
            label: "Elsewhere".into(),
        },
        Req::DeviceRemove { id: id('d') },
        Req::Redeem {
            code: Zeroizing::new("KALEM-1".into()),
        },
        Req::Billing,
        Req::Signout,
    ] {
        let err = lane.call(req).err().expect("the window refuses");
        assert_eq!(err.kind, ErrorKind::Busy);
    }
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    assert_eq!(
        store::read_current(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths)
            .unwrap()
            .as_deref(),
        Some(w::ACCOUNT),
        "the store is untouched"
    );
    assert_eq!(rig.secrets.all().len(), 2, "the keychain is untouched");
    rig.rig.host.slot.shutdown();
}

#[test]
#[ignore = "timing: quit ends a stalled account call far below the first-byte limit"]
fn timing_quit_with_a_stalled_account_call_joins_within_the_bound() {
    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (hold_tx, hold_rx) = mpsc::channel::<()>();
    let hold_rx = Arc::new(Mutex::new(Some(hold_rx)));
    let rig = lane_rig(move |seen| {
        assert_eq!(seen.path, "/v1/devices");
        let _ = entered_tx.send(());
        let _ = hold_rx
            .lock()
            .unwrap()
            .take()
            .map(|rx| rx.recv_timeout(Duration::from_secs(60)));
        Answer::json(200, r#"{"devices":[]}"#)
    })
    .with_timeouts(Timeouts {
        connect: Duration::from_secs(10),
        first_byte_base: Duration::from_secs(60),
        first_byte_per_mb: Duration::from_secs(60),
        stall: Duration::from_secs(60),
        poll: Duration::from_millis(20),
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let answering = std::thread::spawn({
        let lane = Arc::clone(&lane);
        move || lane.call(Req::Devices)
    });
    entered_rx
        .recv_timeout(Duration::from_secs(20))
        .expect("the stub holds the call");
    let quit_at = Instant::now();
    rig.rig.host.slot.shutdown();
    let answered = answering.join().expect("the caller joins");
    assert!(
        matches!(answered, Err(e) if e.kind == ErrorKind::Busy),
        "the command answered closing"
    );
    assert!(
        quit_at.elapsed() < Duration::from_secs(2),
        "far below the 60 s first-byte limit"
    );
    assert_eq!(rig.stub.seen().len(), 1, "the call went out once");
    drop(hold_tx);
}

#[test]
fn signed_in_shows_without_a_request() {
    let rig = lane_rig(|_| panic!("nothing is sent")).with_dead_door();
    rig.seed(w::ACCOUNT);
    rig.secrets
        .set(&recovery_pending_user(w::ACCOUNT), "kit-text-test-only")
        .unwrap();
    rig.rig
        .host
        .kits
        .lock()
        .unwrap()
        .insert(w::ACCOUNT.to_owned());
    let (_handle, lane) = rig.start();
    assert!(rig.rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    let Reply::Account(answer) = lane.call(Req::Account).expect("account answers") else {
        panic!("the account answers");
    };
    assert!(answer.present);
    assert!(answer.view.is_none());
    assert_eq!(answer.unavailable, Some(SyncUnavailable::Offline));
    assert!(answer.kit_pending);
    let state = rig
        .rig
        .host
        .snapshot()
        .account
        .expect("the snapshot shows signed-in");
    assert!(state.view.is_none());
    assert!(state.kit_pending);
    rig.rig.host.slot.shutdown();
}

#[test]
fn signed_out_answers_null() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    let (_handle, lane) = rig.start();
    assert!(rig.rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    let Reply::Account(answer) = lane.call(Req::Account).expect("account answers") else {
        panic!("the account answers");
    };
    assert!(!answer.present);
    assert!(answer.view.is_none());
    assert!(answer.unavailable.is_none());
    assert_eq!(rig.rig.host.snapshot().account, None);
    rig.rig.host.slot.shutdown();
}

#[test]
fn unavailable_maps_failures_like_the_account_fetch() {
    use SyncUnavailable::{Offline, Stopped};
    let cases: Vec<(FlowError, Option<SyncUnavailable>)> = vec![
        (FlowError::Timeout, Some(Offline)),
        (FlowError::Network, Some(Offline)),
        (
            FlowError::Refused {
                retry_at: Some(Millis::from_u64(T0 + 1_000)),
                pace_only: false,
            },
            Some(Offline),
        ),
        (
            FlowError::Refused {
                retry_at: None,
                pace_only: false,
            },
            Some(Stopped),
        ),
        (FlowError::Stopped(StopKind::Unauthorized), Some(Stopped)),
        (FlowError::Stopped(StopKind::Held), Some(Stopped)),
        (FlowError::Cancelled, None),
        (FlowError::Transient, None),
        (FlowError::Failed { status: Some(200) }, None),
        (FlowError::Failed { status: None }, None),
        (FlowError::Clash, None),
        (FlowError::QuotaVaults, None),
        (FlowError::UpdateKalem, None),
    ];
    for (error, expected) in cases {
        assert_eq!(unavailable_of(&error), expected, "for {error}");
    }
}

#[test]
fn a_broken_meta_body_keeps_the_view_and_refetches() {
    let metas = Arc::new(AtomicU64::new(0));
    let rig = lane_rig(move |seen| match seen.path.as_str() {
        "/v1/account" => Answer::json(200, &account_json()),
        "/v1/meta" => {
            if metas.fetch_add(1, Ordering::SeqCst) == 0 {
                Answer::json(200, &meta_json()).truncate_after(10)
            } else {
                Answer::json(200, &meta_json())
            }
        }
        _ => panic!("unexpected {}", seen.path),
    })
    .with_checkout();
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let Reply::Account(answer) = lane.call(Req::Account).expect("account answers") else {
        panic!("the account answers");
    };
    assert!(answer.present);
    let view = answer.view.expect("the view survived the broken body");
    assert!(!view.checkout, "a checkout of false");
    assert_eq!(answer.unavailable, Some(SyncUnavailable::Offline));
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.account.as_ref().and_then(|a| a.view.as_ref()).is_some()),
        "the view fed the mirror"
    );
    rig.clock.advance(120_000);
    let Reply::Account(answer) = lane.call(Req::Account).expect("account answers") else {
        panic!("the account answers");
    };
    assert!(answer.unavailable.is_none());
    assert!(
        answer.view.is_some_and(|view| view.checkout),
        "the refetch landed the checkout"
    );
    assert_eq!(
        rig.stub
            .seen()
            .iter()
            .filter(|s| s.path == "/v1/meta")
            .count(),
        2,
        "`/meta` refetched next time"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_meta_timeout_keeps_the_view() {
    let rig = lane_rig(|seen| match seen.path.as_str() {
        "/v1/account" => Answer::json(200, &account_json()),
        "/v1/meta" => {
            std::thread::sleep(Duration::from_millis(1_000));
            Answer::json(200, &meta_json())
        }
        _ => panic!("unexpected {}", seen.path),
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let Reply::Account(answer) = lane.call(Req::Account).expect("account answers") else {
        panic!("the account answers");
    };
    assert!(answer.present);
    let view = answer.view.expect("the view survived the timeout");
    assert!(!view.checkout, "a checkout of false");
    assert_eq!(answer.unavailable, Some(SyncUnavailable::Offline));
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.account.as_ref().and_then(|a| a.view.as_ref()).is_some()),
        "the view fed the mirror"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_refused_meta_keeps_the_view_and_refetches() {
    let rig = lane_rig(|seen| match seen.path.as_str() {
        "/v1/account" => Answer::json(200, &account_json()),
        "/v1/meta" => Answer::json(200, &meta_json()),
        _ => panic!("unexpected {}", seen.path),
    })
    .with_checkout();
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let gov = rig
        .rig
        .host
        .slot
        .govs()
        .get_or(w::ACCOUNT, || SharedGovernor::with_policy(Policy::Hosted));
    for _ in 0..299 {
        gov.lock()
            .report_account(Millis::from_u64(T0), AccountOutcome::Neutral, &mut || 7);
    }
    let Reply::Account(answer) = lane.call(Req::Account).expect("account answers") else {
        panic!("the account answers");
    };
    assert!(answer.present);
    let view = answer.view.expect("the view survived the refusal");
    assert!(!view.checkout, "a checkout of false");
    assert_eq!(answer.unavailable, Some(SyncUnavailable::Offline));
    assert!(
        rig.stub.seen().iter().all(|s| s.path != "/v1/meta"),
        "the refused call sent nothing"
    );
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.account.as_ref().and_then(|a| a.view.as_ref()).is_some()),
        "the view fed the mirror"
    );
    rig.clock.advance(120_000);
    let Reply::Account(answer) = lane.call(Req::Account).expect("account answers") else {
        panic!("the account answers");
    };
    assert!(answer.unavailable.is_none());
    assert!(
        answer.view.is_some_and(|view| view.checkout),
        "the refetch landed the checkout"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_stopped_meta_keeps_the_view() {
    let rig = lane_rig(|seen| match seen.path.as_str() {
        "/v1/account" => Answer::json(200, &account_json()),
        "/v1/meta" => Answer::json(401, r#"{"error":"unauthorized"}"#),
        _ => panic!("unexpected {}", seen.path),
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let Reply::Account(answer) = lane.call(Req::Account).expect("account answers") else {
        panic!("the account answers");
    };
    assert!(answer.present);
    let view = answer.view.expect("the view survived the stop");
    assert!(!view.checkout, "a checkout of false");
    assert_eq!(answer.unavailable, Some(SyncUnavailable::Stopped));
    assert!(
        rig.rig.host.wait_snapshot(
            |s| s.account.as_ref().and_then(|a| a.view.as_ref()).is_some()
                && s.stop == Some(SyncStop::Unauthorized)
        ),
        "the view fed the mirror and the stop shows"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_unusable_meta_body_still_feeds_the_view() {
    let rig = lane_rig(|seen| match seen.path.as_str() {
        "/v1/account" => Answer::json(200, &account_json()),
        "/v1/meta" => Answer::json(200, "{torn"),
        _ => panic!("unexpected {}", seen.path),
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let err = lane.call(Req::Account).err().expect("the failure errors");
    assert_eq!(err.kind, ErrorKind::Io);
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.account.as_ref().and_then(|a| a.view.as_ref()).is_some()),
        "the view fed the mirror before the error"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_account_command_survives_a_worker_panic() {
    let rig = lane_rig(|_| Answer::json(200, r#"{"devices":[]}"#));
    rig.seed(w::ACCOUNT);
    let (first, _lane) = rig.start();
    assert!(rig.rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    rig.rig.host.panic_token.store(true, Ordering::SeqCst);
    let (_tmp, _root, project, _id) = w::book("Kitab");
    first.send(Msg::Open {
        shared: project.shared(),
        account: w::ACCOUNT.to_owned(),
        rpid: w::RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        w::wait_for(Duration::from_secs(20), || {
            rig.rig.host.snapshot().run
                == SyncRun::Off {
                    reason: SyncOffReason::NotStarted,
                }
        }),
        "the panicked worker shows Sync not running"
    );
    let second = rig.rig.host.start();
    assert!(!Arc::ptr_eq(&first, &second), "the worker was replaced");
    assert!(rig.rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    let lane = rig
        .rig
        .host
        .slot
        .account(|| panic!("the lane already runs"))
        .expect("the lane");
    let out = lane.call(Req::Devices).expect("the lane answers");
    assert!(
        matches!(out, Reply::Devices(SyncDevices::Listed { .. })),
        "the command answers instead of busy"
    );
    rig.rig
        .host
        .slot
        .govs()
        .get_or(w::ACCOUNT, || SharedGovernor::with_policy(Policy::Hosted))
        .lock()
        .set_stop(StopKind::Unauthorized);
    let err = lane.call(Req::Devices).err().expect("the stop refuses");
    assert_eq!(err.kind, ErrorKind::Busy);
    assert_eq!(rig.stub.seen().len(), 1, "the refused call sent nothing");
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.stop == Some(SyncStop::Unauthorized)),
        "the new worker reads the shared registry"
    );
    assert_eq!(
        second.current_account().as_deref(),
        Some(w::ACCOUNT),
        "the new handle lazy-read the surviving pointer"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn sign_out_retries_one_short_refusal() {
    let rig = lane_rig(|seen| {
        assert_eq!(seen.path, "/v1/auth/sign-out");
        Answer::status(204)
    })
    .with_wall_clock();
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let gov = rig
        .rig
        .host
        .slot
        .govs()
        .get_or(w::ACCOUNT, || SharedGovernor::with_policy(Policy::Hosted));
    let now = Millis::from_u64(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis(),
        )
        .unwrap(),
    );
    gov.lock().report_account(
        now,
        AccountOutcome::JsonError {
            retry_after: Some(2),
        },
        &mut || 7,
    );
    let out = lane.call(Req::Signout).expect("the sign-out answers");
    assert!(
        matches!(
            out,
            Reply::Signout(SyncSignout::SignedOut {
                revoked: true,
                keys_removed: true,
            })
        ),
        "the retry revoked the token"
    );
    assert_eq!(
        rig.stub.seen().len(),
        1,
        "the refused attempt sent nothing; the retry sent once"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn sign_out_reports_keys_not_removed() {
    let mut rig = lane_rig(|seen| {
        assert_eq!(seen.path, "/v1/auth/sign-out");
        Answer::status(204)
    });
    rig.seed(w::ACCOUNT);
    rig.lane_secrets = Some(Arc::new(FailDelete(Arc::clone(&rig.secrets))));
    let (handle, lane) = rig.start();
    let (_tmp, _root, project, _id) = w::book("Kitab");
    w::open_and_settle_on(&handle, &rig.rig.host, &project);
    let ops = rig.rig.host.ops();
    let out = lane.call(Req::Signout).expect("the sign-out answers");
    assert!(
        matches!(
            out,
            Reply::Signout(SyncSignout::SignedOut {
                revoked: true,
                keys_removed: false,
            })
        ),
        "revoked with the keys left"
    );
    assert_eq!(rig.stub.seen().len(), 1, "the token was revoked anyway");
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Waiting))
    );
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        rig.rig.host.ops(),
        ops,
        "no worker op went out after the sign-out"
    );
    assert_eq!(
        handle.current_account(),
        None,
        "nothing is current after the sign-out"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn sign_out_and_remove_wait_for_the_pending_kit() {
    let this = id('d');
    let other = id('e');
    let rig =
        lane_rig(move |_| Answer::json(200, &devices_json(&KEY_BYTES, w::ACCOUNT, &this, &other)));
    rig.seed(w::ACCOUNT);
    rig.secrets
        .set(&recovery_pending_user(w::ACCOUNT), "kit-text-test-only")
        .unwrap();
    let (handle, lane) = rig.start();
    let out = lane.call(Req::Signout).expect("the sign-out answers");
    assert!(
        matches!(out, Reply::Signout(SyncSignout::KitPending)),
        "the sign-out waits for the kit"
    );
    let out = lane
        .call(Req::DeviceRemove { id: id('d') })
        .expect("the remove answers");
    assert!(
        matches!(out, Reply::DeviceRemove(SyncDeviceRemove::KitPending)),
        "the own-device remove waits for the kit"
    );
    assert_eq!(rig.secrets.all().len(), 3, "the keychain is intact");
    assert!(
        rig.stub
            .seen()
            .iter()
            .all(|s| s.path != "/v1/auth/sign-out"),
        "no sign-out was sent"
    );
    assert_eq!(
        handle.current_account().as_deref(),
        Some(w::ACCOUNT),
        "still signed in"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn keychain_failures_answer_fixed_kinds() {
    let mut rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.secrets
        .set(
            &crate::sync::keys::login_user(w::ACCOUNT),
            "s10-planted-login",
        )
        .unwrap();
    rig.lane_secrets = Some(Arc::new(FailRead));
    let (handle, lane) = rig.start();
    let mut wires = Vec::new();
    let Reply::Account(answer) = lane.call(Req::Account).expect("account answers") else {
        panic!("the account answers");
    };
    assert!(answer.present);
    assert_eq!(answer.unavailable, Some(SyncUnavailable::KeysUnavailable));
    wires.push(serde_json::to_string(&answer).unwrap());
    let Reply::Devices(answer) = lane.call(Req::Devices).expect("devices answers") else {
        panic!("the devices answer");
    };
    assert!(matches!(answer, SyncDevices::KeysUnavailable));
    wires.push(serde_json::to_string(&answer).unwrap());
    let Reply::DeviceLabel(answer) = lane
        .call(Req::DeviceLabel {
            id: id('d'),
            label: "Harbour desk".into(),
        })
        .expect("the label answers")
    else {
        panic!("the label answers");
    };
    assert!(matches!(answer, SyncDeviceLabel::KeysUnavailable));
    wires.push(serde_json::to_string(&answer).unwrap());
    let Reply::DeviceRemove(answer) = lane
        .call(Req::DeviceRemove { id: id('d') })
        .expect("the remove answers")
    else {
        panic!("the remove answers");
    };
    assert!(matches!(answer, SyncDeviceRemove::KeysUnavailable));
    wires.push(serde_json::to_string(&answer).unwrap());
    let Reply::Redeem(answer) = lane
        .call(Req::Redeem {
            code: Zeroizing::new("KALEM-1".into()),
        })
        .expect("the redeem answers")
    else {
        panic!("the redeem answers");
    };
    assert!(matches!(answer, SyncRedeem::KeysUnavailable));
    wires.push(serde_json::to_string(&answer).unwrap());
    let Reply::Billing(answer) = lane.call(Req::Billing).expect("billing answers") else {
        panic!("the billing answers");
    };
    assert!(matches!(answer, SyncBilling::KeysUnavailable));
    wires.push(serde_json::to_string(&answer).unwrap());
    let Reply::Signout(answer) = lane.call(Req::Signout).expect("the sign-out answers") else {
        panic!("the sign-out answers");
    };
    assert!(matches!(answer, SyncSignout::KeysUnavailable));
    wires.push(serde_json::to_string(&answer).unwrap());
    let Reply::Books(answer) = lane.call(Req::Books).expect("books answers") else {
        panic!("the books answer");
    };
    assert!(matches!(answer, SyncBooks::KeysUnavailable));
    wires.push(serde_json::to_string(&answer).unwrap());
    let minted = handle.book_handle(w::ACCOUNT, w::RPID);
    let Reply::BookRemove(answer) = lane
        .call(Req::BookRemove {
            handle: minted,
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the book remove answers")
    else {
        panic!("the book remove answers");
    };
    assert!(matches!(answer, SyncBookRemove::KeysUnavailable));
    wires.push(serde_json::to_string(&answer).unwrap());
    for wire in &wires {
        assert!(!wire.contains(w::ACCOUNT), "no account id crosses: {wire}");
        assert!(
            !wire.contains("s10-planted-login"),
            "no login crosses: {wire}"
        );
        assert!(
            !wire.contains("the test fails the read"),
            "no keychain text crosses: {wire}"
        );
    }
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

#[test]
fn sign_out_clears_the_device_limit_hold() {
    let first = id('v');
    let second = id('w');
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => Answer::json(409, &limit_json(&first, &second)),
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::DeviceLimit { .. })),
        "the limit holds"
    );
    let out = lane.call(Req::Signout).expect("the sign-out answers");
    assert!(
        matches!(out, Reply::Signout(SyncSignout::SignedOut { .. })),
        "the sign-out lands"
    );
    let at = rig.stub.seen().len();
    let out = lane
        .call(Req::SigninReplace { id: id('v') })
        .expect("the replace answers");
    assert!(
        matches!(out, Reply::SigninReplace(SyncSignin::Invalid)),
        "the abandoned hold is gone"
    );
    assert_eq!(rig.stub.seen().len(), at, "no request went out");
    rig.rig.host.slot.shutdown();
}
