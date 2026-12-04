use super::*;
use kalem_sync_engine::gov::DAY_BUDGET;
use kalem_sync_engine::hosted::QuotaKind;
use kalem_sync_engine::hosted::account::account_from_text;

fn full_json_for(id: &str) -> String {
    format!(
        r#"{{"id":"{id}","loginKind":"username","state":"active","trialUntil":1793500000000,"paidUntil":1796100000000,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4}},"usage":{{"bytes":5000000000,"held":5000000000,"objects":9,"vaults":2,"devices":3,"downloadedToday":10,"downloadBudget":2000000000}}}}"#,
    )
}

fn readonly_json_for(id: &str) -> String {
    let paid = T0 - 45 * 86_400_000;
    let trial = paid - 30 * 86_400_000;
    let delete = paid + 90 * 86_400_000;
    format!(
        r#"{{"id":"{id}","loginKind":"username","state":"read_only","trialUntil":{trial},"paidUntil":{paid},"codeUntil":null,"deleteOn":{delete},"notice":null,"paused":[],"limits":{{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4}},"usage":{{"bytes":1234,"held":1250,"objects":9,"vaults":2,"devices":3,"downloadedToday":10,"downloadBudget":2000000000}}}}"#,
    )
}

fn held_json_for(id: &str) -> String {
    let trial = T0 - 12 * 86_400_000;
    let delete = trial + 14 * 86_400_000;
    format!(
        r#"{{"id":"{id}","loginKind":"username","state":"read_only","trialUntil":{trial},"paidUntil":null,"codeUntil":null,"deleteOn":{delete},"notice":{{"code":"held","day":"2027-01-04","actBy":null}},"paused":[],"limits":{{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3}},"usage":{{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}}}"#,
    )
}

fn trial_json_for(id: &str) -> String {
    format!(
        r#"{{"id":"{id}","loginKind":"username","state":"trial","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3}},"usage":{{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}}}"#,
    )
}

fn record_answers(
    host: &Host,
    handle: &Handle,
    project: &Project,
    fixture: &str,
    reopen: bool,
    choices: &[(
        SyncAskId,
        SyncChoice,
        bool,
        crate::core::sync_model::SyncAnswerResult,
    )],
) -> serde_json::Value {
    use super::super::worker::AnswerSubmission;
    use crate::core::sync_model::SyncAnswerDone;
    use serde_json::json;

    let snapshot = host.snapshot();
    let mut initial = serde_json::to_value(snapshot.ask.unwrap()).unwrap();
    let standing = initial["question"].as_u64().unwrap() as u32;
    let normalized = 1 + u32::from(reopen);
    initial["question"] = normalized.into();
    let mut rows = Vec::new();
    for (index, (id, choice, stale, result)) in choices.iter().enumerate() {
        let question = standing - u32::from(*stale);
        let submission = index as u32 + 1;
        let args = json!({ "id": id, "choice": choice, "workerSession": 1,
            "question": normalized - u32::from(*stale), "submission": submission });
        handle.send(Msg::Answer(AnswerSubmission {
            id: id.clone(),
            choice: *choice,
            worker_session: snapshot.worker_session,
            question,
            submission,
            shared: Some(project.shared()),
        }));
        if fixture == "ask-first-unverified" {
            release_gate(host);
        }
        assert!(
            host.wait_snapshot(|s| s.answer_done
                == Some(SyncAnswerDone {
                    question,
                    submission,
                    result: *result,
                })),
            "{fixture} {choice:?}: {:?}",
            host.snapshot().answer_done
        );
        let snapshot = host.snapshot();
        let mut ask = if fixture == "ask-first-unverified" {
            initial.clone()
        } else {
            serde_json::to_value(snapshot.ask).unwrap()
        };
        if !ask.is_null() {
            if fixture != "ask-first-unverified" {
                assert_eq!(
                    ask["question"], standing,
                    "a refused answer keeps its number"
                );
            }
            ask["question"] = normalized.into();
        }
        let mut done = serde_json::to_value(snapshot.answer_done).unwrap();
        done["question"] = args["question"].clone();
        rows.push(json!({ "args": args, "snapshot": { "ask": ask, "answer_done": done } }));
    }
    json!({ "fixture": fixture, "reopen": reopen, "initial": initial, "rows": rows })
}

fn build_states() -> (serde_json::Value, Vec<serde_json::Value>) {
    use crate::core::sync_model::{
        SyncAnswerResult::{Accepted, RefusedOther, RefusedStale},
        SyncStage,
    };
    let mut transcripts = Vec::new();
    let mut states = serde_json::Map::new();
    let mut keep = |name: &str, mut snap: SyncSnapshot| {
        snap.worker_session = 1;
        snap.backoff_until = None;
        if let Some(book) = &mut snap.book {
            book.observed_save = None;
            book.book_instance = book
                .book_instance
                .as_ref()
                .map(|_| "fixture-open".to_owned());
            book.binding_nonce = book
                .binding_nonce
                .as_ref()
                .map(|_| "fixture-binding".to_owned());
        }
        if matches!(name, "ask-first-covered" | "ask-first-unverified") {
            snap.answer_done = None;
        }
        states.insert(name.to_owned(), serde_json::to_value(&snap).unwrap());
    };

    {
        let rig = rig(RigOpts::default());
        let (_tmp, _root, project, _id) = book("Kitab");
        let handle = rig.host.start();
        open_and_settle_on(&handle, &rig.host, &project);
        keep("synced", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
        let rig = rig(RigOpts::default());
        let (_tmp, _root, mut project, _id) = book("Kitab");
        for n in 0..9 {
            add_scene(&mut project, &format!("Rooftop {n}"), "Adegan.\n");
        }
        let handle = rig.host.start();
        sign_in(&handle, ACCOUNT);
        rig.host.slow.store(true, Ordering::SeqCst);
        handle.send(Msg::Open {
            shared: project.shared(),
            account: ACCOUNT.to_owned(),
            rpid: RPID.to_owned(),
            key: None,
            saw_state: None,
            revive: false,
        });
        let mut snap = rig.host.snapshot();
        assert!(
            wait_for(PATIENCE, || {
                snap = rig.host.snapshot();
                snap.book
                    .as_ref()
                    .is_some_and(|b| b.stage == crate::core::sync_model::SyncStage::Execute)
            }),
            "a publish shows the round executing"
        );
        if let Some(book) = snap.book.as_mut() {
            book.book_bytes = 0;
        }
        keep("syncing", snap);
        rig.host.slow.store(false, Ordering::SeqCst);
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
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
        let puts = rig.host.count("Put");
        write_scene(&mut project, &id, "Gerimis deras.\n");
        assert!(
            advance_until(&rig.host, &handle, || rig.host.count("Put") > puts),
            "the retry attempts its push"
        );
        rig.host.clock.advance(61_000);
        handle.refresh();
        assert!(rig.host.wait_snapshot(|s| s.offline), "offline shows");
        keep("offline", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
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
        assert!(rig.host.wait_snapshot(|s| {
            s.book
                .as_ref()
                .is_some_and(|b| b.keys_wait == Some(SyncKeysWait::SignedOut))
        }));
        keep("keys-signed_out", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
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
        assert!(rig.host.wait_snapshot(|s| {
            s.book
                .as_ref()
                .is_some_and(|b| b.keys_wait == Some(SyncKeysWait::OtherAccount))
        }));
        keep("keys-other_account", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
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
        assert!(rig.host.wait_snapshot(|s| {
            s.book
                .as_ref()
                .is_some_and(|b| b.keys_wait == Some(SyncKeysWait::Store))
        }));
        keep("keys-store", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let remote = tmp.path().join("remote");
        let first = Host::new(&data, &remote, RigOpts::default());
        first.start();
        assert!(first.wait_snapshot(|s| s.run == SyncRun::Running));
        let second = Host::new(&data, &remote, RigOpts::default());
        let handle = second.start();
        assert!(second.wait_snapshot(|s| s.run
            == SyncRun::Off {
                reason: SyncOffReason::OtherWindow
            }));
        let (_tmp, _root, project, _id) = book("Kitab");
        handle.send(Msg::Open {
            shared: project.shared(),
            account: ACCOUNT.to_owned(),
            rpid: RPID.to_owned(),
            key: None,
            saw_state: None,
            revive: false,
        });
        assert!(second.wait_snapshot(|s| s.bound && s.book.is_none()));
        keep("window-off", second.snapshot());
        project.close().unwrap();
        second.slot.shutdown();
        first.slot.shutdown();
    }

    {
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
        keep("persist-full", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
        let rig = rig(RigOpts::default());
        let (_tmp, _root, project, _id) = book("Kitab");
        let handle = rig.host.start();
        open_and_settle_on(&handle, &rig.host, &project);
        let now = rig.host.clock_now();
        rig.host
            .slot
            .govs()
            .get(ACCOUNT)
            .expect("the governor")
            .lock()
            .resume_day(now, store::utc_day(now), DAY_BUDGET + 1_000);
        handle.refresh();
        assert!(rig.host.wait_snapshot(|s| {
            s.limits_now
                .as_ref()
                .is_some_and(|l| l.day_paused_until.is_some() && !l.quota && !l.near_cap)
        }));
        keep("limits-day", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
        let rig = rig(RigOpts::default());
        let (_tmp, _root, project, _id) = book("Kitab");
        let handle = rig.host.start();
        open_and_settle_on(&handle, &rig.host, &project);
        let now = rig.host.clock_now();
        let key =
            kalem_sync_engine::model::Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").expect("a key");
        rig.host
            .slot
            .govs()
            .get(ACCOUNT)
            .expect("the governor")
            .lock()
            .report_remote(
                now,
                &kalem_sync_engine::remote::RemoteOp::Get { key },
                &Err(kalem_sync_engine::remote::Fault::Quota(QuotaKind::Storage)),
                &mut || 7,
            );
        handle.refresh();
        assert!(rig.host.wait_snapshot(|s| {
            s.limits_now
                .as_ref()
                .is_some_and(|l| l.day_paused_until.is_none() && l.quota && !l.near_cap)
        }));
        keep("limits-quota", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
        let rig = rig(RigOpts::default());
        let (_tmp, _root, project, _id) = book("Kitab");
        let handle = rig.host.start();
        open_and_settle_on(&handle, &rig.host, &project);
        let now = rig.host.clock_now();
        let view = account_from_text(&full_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa"))
            .expect("the full view parses");
        rig.host
            .slot
            .govs()
            .get(ACCOUNT)
            .expect("the governor")
            .lock()
            .note_account(
                now,
                &view,
                Some(kalem_sync_engine::model::WallMillis::from_unix_ms(
                    now.as_u64(),
                )),
            );
        handle.refresh();
        assert!(rig.host.wait_snapshot(|s| {
            s.limits_now
                .as_ref()
                .is_some_and(|l| l.day_paused_until.is_none() && !l.quota && l.near_cap)
        }));
        keep("limits-near-cap", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
        let rig = rig(RigOpts {
            refuse: Some("token-one".to_owned()),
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
                .wait_snapshot(|s| s.stop == Some(SyncStop::Unauthorized)),
            "the 401 shows"
        );
        keep("stop-401", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
        let rig = rig(RigOpts {
            refuse: Some("token-one".to_owned()),
            ..RigOpts::default()
        });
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
        assert!(rig.host.wait_snapshot(|s| s.deleted_on == Some(past)));
        keep("stop-401-deleted", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    for (name, stop, want, view_json) in [
        (
            "stop-426",
            StopKind::ClientTooOld,
            SyncStop::ClientTooOld,
            trial_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa"),
        ),
        (
            "stop-402",
            StopKind::ReadOnly,
            SyncStop::ReadOnly,
            readonly_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa"),
        ),
        (
            "stop-held",
            StopKind::Held,
            SyncStop::Held,
            held_json_for("aaaaaaaaaaaaaaaaaaaaaaaaaa"),
        ),
    ] {
        let rig = rig(RigOpts::default());
        let (_tmp, _root, project, _id) = book("Kitab");
        let handle = rig.host.start();
        open_and_settle_on(&handle, &rig.host, &project);
        let view = account_from_text(&view_json).expect("the view parses");
        rig.host.slot.govs().note_checkout(ACCOUNT, true);
        Feed::account_view(handle.as_ref(), ACCOUNT, &view);
        rig.host
            .slot
            .govs()
            .get(ACCOUNT)
            .expect("the governor")
            .lock()
            .set_stop(stop);
        handle.refresh();
        assert!(
            rig.host.wait_snapshot(|s| s.stop.as_ref() == Some(&want)
                && s.account.as_ref().and_then(|a| a.view.as_ref()).is_some()),
            "{name} shows with its view"
        );
        keep(name, rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
        let rig = rig(RigOpts::default());
        let (_tmp, _root, project, _id) = book("Kitab");
        let handle = rig.host.start();
        open_and_settle_on(&handle, &rig.host, &project);
        *rig.host.changes_fault.lock().unwrap() =
            Some(kalem_sync_engine::remote::Fault::CursorExpired);
        let lists = rig.host.count("List");
        handle.send(Msg::Retry);
        handle.refresh();
        assert!(
            wait_for(PATIENCE, || {
                rig.host.count("List") > lists
                    && rig
                        .host
                        .snapshot()
                        .book
                        .is_some_and(|b| b.stage == SyncStage::Idle)
            }),
            "the dead cursor's relist round finishes"
        );
        rig.host.clock.advance(61_000);
        handle.send(Msg::Retry);
        handle.refresh();
        assert!(
            rig.host.wait_snapshot(|s| s
                .book
                .as_ref()
                .is_some_and(|b| { b.paused_410 && b.stage == SyncStage::Idle })),
            "the second 410 within the hour pauses"
        );
        keep("stop-410", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
        let rig = rig(RigOpts::default());
        let (_tmp, _root, project, _id) = book("Kitab");
        let handle = rig.host.start();
        open_and_settle_on(&handle, &rig.host, &project);
        *rig.host.changes_fault.lock().unwrap() =
            Some(kalem_sync_engine::remote::Fault::NoResend {
                status: 400,
                max: None,
            });
        handle.send(Msg::Retry);
        handle.refresh();
        assert!(
            rig.host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| {
                matches!(
                    b.pause,
                    Some(crate::core::sync_model::SyncPause::NoResend { .. })
                ) && b.stage == crate::core::sync_model::SyncStage::Idle
            })),
            "the refused feed pauses reads"
        );
        keep("pause-no_resend", rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    {
        crate::core::project::ids::seed_ids_for_test(3);
        let rig = rig(RigOpts::default());
        let (_tmp, root, project, id) = book("Kitab");
        let handle = rig.host.start();
        open_and_settle_on(&handle, &rig.host, &project);
        let (done, heard) = std::sync::mpsc::channel();
        handle.send(Msg::Close {
            shared: project.shared(),
            deadline: std::time::Instant::now() + std::time::Duration::from_secs(5),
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
        let text = String::from_utf8(std::fs::read(&file).unwrap()).unwrap();
        assert!(text.contains("title: Perjalanan"), "the title line stands");
        std::fs::write(
            &file,
            text.replacen("title: Perjalanan", "title: [broken", 1),
        )
        .unwrap();
        rig.host.clock.advance(601_000);
        handle.send(Msg::Retry);
        handle.refresh();
        assert!(
            rig.host.wait_snapshot(|s| s.book.as_ref().is_some_and(|b| {
                b.key_notices
                    .iter()
                    .any(|n| n.kind == crate::core::sync_model::SyncKeyKind::BrokenLocal)
                    && b.stage == crate::core::sync_model::SyncStage::Idle
            })),
            "the broken edit holds local with its notice"
        );
        keep("notice-broken-local", rig.host.snapshot());
        crate::core::project::ids::clear_seeded_ids();
        project.close().unwrap();
        rig.host.slot.shutdown();
    }

    for name in [
        "ask-different-book",
        "ask-different-book-reopened",
        "ask-different-book-sealed",
    ] {
        use crate::core::sync_model::SyncPause;
        use crate::sync::{bind, store};
        let rig = rig(RigOpts::default());
        let (tmp, root, project, _) = book("Kitab");
        let handle = rig.host.start();
        sign_in(&handle, ACCOUNT);
        rig.host.seen.lock().unwrap().project_id = Some("different-book".into());
        let project = if name == "ask-different-book" {
            handle.send(Msg::Open {
                shared: project.shared(),
                account: ACCOUNT.to_owned(),
                rpid: RPID.to_owned(),
                key: None,
                saw_state: None,
                revive: false,
            });
            project
        } else {
            let mut unrelated = "different-book".to_owned();
            if name == "ask-different-book-sealed" {
                unrelated = project.shared().sync_book().0;
            }
            project.close().unwrap();
            store::bind(
                &StdFs,
                &rig.host.paths,
                ACCOUNT,
                &store::root_key(&root),
                store::Binding {
                    rpid: RPID.to_owned(),
                    project_id: unrelated,
                    off: false,
                    settled: true,
                    fetched: false,
                    history: None,
                    history_closed: Default::default(),
                    extra: Default::default(),
                },
            )
            .unwrap();
            let (bound, opened) = bind::open(&handle, &root);
            let opened = opened.unwrap();
            bind::drive(&handle, &opened.shared(), &bound.unwrap());
            opened
        };
        assert!(
            rig.host.wait_snapshot(|s| {
                s.account.is_some()
                    && s.ask.is_none()
                    && s.book
                        .as_ref()
                        .is_some_and(|b| b.pause == Some(SyncPause::DifferentBook))
            }),
            "{name}"
        );
        keep(name, rig.host.snapshot());
        project.close().unwrap();
        rig.host.slot.shutdown();
        drop(tmp);
    }

    for choice in [SyncChoice::KeepThem, SyncChoice::DeleteThem] {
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
        rig.host.clock.advance(601_000);
        handle.send(Msg::Retry);
        handle.refresh();
        assert!(
            rig.host.wait_snapshot(|s| {
                s.ask.as_ref().is_some_and(|ask| {
                    matches!(ask, crate::core::sync_model::SyncAsk::BulkDelete { .. })
                }) && s
                    .book
                    .as_ref()
                    .is_some_and(|b| b.stage == crate::core::sync_model::SyncStage::Idle)
            }),
            "the bulk ask shows"
        );
        if choice == SyncChoice::DeleteThem {
            transcripts.push(record_answers(
                &rig.host,
                &handle,
                &project,
                "ask-bulk",
                false,
                &[(SyncAskId::BulkDelete, choice, false, Accepted)],
            ));
            rig.host.slot.shutdown();
            continue;
        }
        keep("ask-bulk", rig.host.snapshot());
        let before = rig.host.snapshot().ask.unwrap();
        let before_question = serde_json::to_value(before).unwrap()["question"]
            .as_u64()
            .unwrap();
        assert!(handle.drain(&project.shared()));
        assert!(rig.host.wait_snapshot(|s| s.ask.is_none()));
        project.close().unwrap();
        let reopened = Project::open(&root).unwrap();
        handle.send(Msg::Open {
            shared: reopened.shared(),
            account: ACCOUNT.to_owned(),
            rpid: RPID.to_owned(),
            key: None,
            saw_state: None,
            revive: false,
        });
        assert!(rig.host.wait_snapshot(|s| {
            matches!(&s.ask, Some(SyncAsk::BulkDelete { n: 6, titles, .. }) if titles.is_empty())
                && s.book
                    .as_ref()
                    .is_some_and(|book| book.stage == crate::core::sync_model::SyncStage::Idle)
        }));
        keep("ask-bulk-reopened-nameless", rig.host.snapshot());
        let after = serde_json::to_value(rig.host.snapshot().ask).unwrap();
        assert_eq!(
            after["question"].as_u64(),
            Some(before_question + 1),
            "the restored sheet keeps its number after the first round"
        );
        transcripts.push(record_answers(
            &rig.host,
            &handle,
            &reopened,
            "ask-bulk",
            true,
            &[
                (SyncAskId::BulkDelete, choice, true, RefusedStale),
                (SyncAskId::BulkDelete, choice, false, Accepted),
            ],
        ));
        rig.host.slot.shutdown();
    }

    for (oversize, choice) in [
        (false, SyncChoice::UseSynced),
        (false, SyncChoice::KeepBoth),
        (false, SyncChoice::UseThis),
        (true, SyncChoice::KeepBoth),
    ] {
        use crate::core::sync_model::SyncHistoryCover;
        let rig = rig(RigOpts::default());
        let (_tmp_a, root_a, project_a, id) = book("Kitab");
        std::fs::create_dir_all(root_a.join("research")).unwrap();
        std::fs::write(root_a.join("research/appendix.bin"), b"synced").unwrap();
        drop(project_a);
        super::first_sync::push_from(&root_a, &rig.remote_dir);
        let tmp_b = tempfile::tempdir().unwrap();
        let root = tmp_b.path().join("book");
        copy_tree(&root_a, &root);
        let mut project = Project::open(&root).unwrap();
        if oversize {
            std::fs::OpenOptions::new()
                .write(true)
                .open(root.join("research/appendix.bin"))
                .unwrap()
                .set_len(crate::core::git::MAX_FILE + 1)
                .unwrap();
        } else {
            write_scene(&mut project, &id, "Salinan lain.\n");
        }
        let handle = rig.host.start();
        sign_in(&handle, ACCOUNT);
        let open = |project: &Project| Msg::Open {
            shared: project.shared(),
            account: ACCOUNT.to_owned(),
            rpid: RPID.to_owned(),
            key: None,
            saw_state: None,
            revive: false,
        };
        handle.send(open(&project));
        let has_cover = |cover| {
            move |snapshot: &SyncSnapshot| {
                matches!(snapshot.ask, Some(SyncAsk::FirstSync { cover: actual, .. }) if actual == cover)
                    && snapshot
                        .book
                        .as_ref()
                        .is_some_and(|book| book.stage == crate::core::sync_model::SyncStage::Idle)
            }
        };
        assert!(
            rig.host
                .wait_snapshot(has_cover(SyncHistoryCover::HistoryOff))
        );
        if !oversize && choice == SyncChoice::UseSynced {
            keep("ask-first-history-off", rig.host.snapshot());
            transcripts.push(record_answers(
                &rig.host,
                &handle,
                &project,
                "ask-first-history-off",
                false,
                &[
                    (
                        SyncAskId::FirstSync,
                        SyncChoice::UseSynced,
                        false,
                        RefusedOther,
                    ),
                    (
                        SyncAskId::BulkDelete,
                        SyncChoice::KeepBoth,
                        false,
                        RefusedOther,
                    ),
                    (
                        SyncAskId::BulkDelete,
                        SyncChoice::KeepThem,
                        false,
                        RefusedStale,
                    ),
                    (
                        SyncAskId::join_for_test(),
                        SyncChoice::Join,
                        false,
                        RefusedOther,
                    ),
                    (
                        SyncAskId::FirstSync,
                        SyncChoice::KeepBoth,
                        true,
                        RefusedStale,
                    ),
                ],
            ));
        }
        let repos = tempfile::tempdir().unwrap();
        project.set_history(HistoryConfig::new(repos.path().to_owned()));
        handle.refresh();
        let cover = if oversize {
            SyncHistoryCover::Oversize { n: 1 }
        } else {
            SyncHistoryCover::Verified
        };
        assert!(rig.host.wait_snapshot(has_cover(cover)));
        if oversize {
            keep("ask-first-oversize", rig.host.snapshot());
            transcripts.push(record_answers(
                &rig.host,
                &handle,
                &project,
                "ask-first-oversize",
                false,
                &[(
                    SyncAskId::FirstSync,
                    SyncChoice::UseSynced,
                    false,
                    RefusedOther,
                )],
            ));
        } else {
            if choice == SyncChoice::UseSynced {
                keep("ask-first-covered", rig.host.snapshot());
            }
            transcripts.push(record_answers(
                &rig.host,
                &handle,
                &project,
                "ask-first-covered",
                false,
                &[(SyncAskId::FirstSync, choice, false, Accepted)],
            ));
        }

        if oversize {
            assert!(handle.drain(&project.shared()));
            assert!(rig.host.wait_snapshot(|s| s.ask.is_none()));
            let shared = project.shared();
            let gate = arm_gate(&rig.host);
            handle.send(Msg::Open {
                shared,
                account: ACCOUNT.to_owned(),
                rpid: RPID.to_owned(),
                key: None,
                saw_state: None,
                revive: false,
            });
            assert!(rig.host.wait_snapshot(|s| matches!(
                s.ask,
                Some(SyncAsk::FirstSync {
                    cover: SyncHistoryCover::Unverified,
                    ..
                })
            )));
            gate.recv_timeout(PATIENCE)
                .expect("the first remote request waits");
            keep("ask-first-unverified", rig.host.snapshot());
            transcripts.push(record_answers(
                &rig.host,
                &handle,
                &project,
                "ask-first-unverified",
                false,
                &[(
                    SyncAskId::FirstSync,
                    SyncChoice::UseSynced,
                    false,
                    RefusedOther,
                )],
            ));

            rig.host.slot.shutdown();
            let restarted = rig.host.start();
            assert!(rig.host.wait_snapshot(|s| s.account.is_some()));
            let gate = arm_gate(&rig.host);
            restarted.send(open(&project));
            let blocked = gate.recv_timeout(PATIENCE);
            let asked = rig
                .host
                .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::FirstSync { .. })));
            let first = match rig.host.snapshot().ask {
                Some(SyncAsk::FirstSync { cover, .. }) => Some(cover),
                _ => None,
            };
            release_gate(&rig.host);
            blocked.expect("the comparison waits before its first refresh");
            assert!(asked, "the restarted worker publishes the stored ask");
            assert_eq!(first, Some(SyncHistoryCover::Unverified));
        }
        rig.host.slot.shutdown();
    }

    {
        use super::super::{bind, worker::OpenBook};
        let rig = rig(RigOpts::default());
        let (_tmp_a, root_a, project_a, id) = book("Kitab");
        let (project_id, title) = project_a.shared().sync_book();
        drop(project_a);
        super::first_sync::push_from(&root_a, &rig.remote_dir);
        let tmp_b = tempfile::tempdir().unwrap();
        let root = tmp_b.path().join("book");
        copy_tree(&root_a, &root);
        let mut project = Project::open(&root).unwrap();
        write_scene(&mut project, &id, "Salinan lain.\n");
        let handle = rig.host.start();
        sign_in(&handle, ACCOUNT);
        rig.host.seen.lock().unwrap().found =
            Some((project_id.clone(), RPID.into(), title.clone()));
        handle.send(Msg::Enable {
            fresh_binding: false,
            allow_upload: true,
            request: None,
            key: store::root_key(&root),
            book: Some(OpenBook {
                shared: project.shared(),
                project_id,
                title,
            }),
        });
        assert!(
            rig.host
                .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::JoinExisting { .. })))
        );
        handle.answer_join_for_test(project.shared(), SyncChoice::Join, 1);
        assert!(
            rig.host
                .wait_snapshot(|s| s.enable == crate::core::sync_model::SyncEnable::Reopen)
        );
        project.close().unwrap();
        let (bound, project) = bind::open(&handle, &root);
        let reopened = project.unwrap();
        bind::drive(&handle, &reopened.shared(), &bound.unwrap());
        assert!(rig.host.wait_snapshot(|s| {
            matches!(s.ask, Some(SyncAsk::FirstSync { .. }))
                && s.book
                    .as_ref()
                    .is_some_and(|book| book.stage == crate::core::sync_model::SyncStage::Idle)
        }));
        keep("ask-discovery-then-first", rig.host.snapshot());
        rig.host.slot.shutdown();
    }

    for named in [true, false] {
        use kalem_sync_engine::sim::ContractControl;
        let rig = rig(RigOpts::default());
        crate::core::project::ids::seed_ids_for_test(4);
        let (_tmp, root, project, id) = book("Kitab");
        crate::core::project::ids::clear_seeded_ids();
        let (rel, ident) = if named {
            (
                project.shared().sync_node_path(&id).unwrap(),
                kalem_sync_engine::model::IdentOf::Id(
                    kalem_sync_engine::model::Ident::parse(&id).unwrap(),
                ),
            )
        } else {
            let path = "research/appendix.bin";
            std::fs::create_dir_all(root.join("research")).unwrap();
            std::fs::write(root.join(path), b"writer notes").unwrap();
            (path.into(), kalem_sync_engine::model::IdentOf::Out)
        };
        let handle = rig.host.start();
        open_and_settle_on(&handle, &rig.host, &project);
        assert!(handle.drain(&project.shared()));
        assert!(rig.host.wait_snapshot(|s| s.book.is_none()));
        handle.send(Msg::Open {
            shared: project.shared(),
            account: ACCOUNT.to_owned(),
            rpid: RPID.to_owned(),
            key: None,
            saw_state: None,
            revive: false,
        });
        assert!(rig.host.wait_snapshot(|s| {
            s.book
                .as_ref()
                .is_some_and(|book| book.last_settled.is_some() && book.stage == SyncStage::Idle)
        }));
        let key = test_keys(RPID).key_of(&rel, &ident);
        let mut remote = DirRemote::open(&rig.remote_dir, RPID, Dialect::Hosted);
        assert!(remote.control_server_delete(&key));
        let retry_ms = 61_200;
        const MISSING_ASK_HANG_GUARD: Duration = Duration::from_secs(30);
        let deadline = Instant::now() + MISSING_ASK_HANG_GUARD;
        rig.host.clock.advance(retry_ms);
        let first_view_at = rig.host.clock_now().as_u64();
        handle.send(Msg::Retry);
        assert!(
            wait_for(deadline.saturating_duration_since(Instant::now()), || {
                rig.host.snapshot().book.is_some_and(|book| {
                    book.last_settled == Some(first_view_at) && book.stage == SyncStage::Idle
                })
            }),
            "the first view without the missing object settles"
        );
        rig.host.clock.advance(retry_ms);
        handle.send(Msg::Retry);
        let mut snap = rig.host.snapshot();
        assert!(
            wait_for(deadline.saturating_duration_since(Instant::now()), || {
                snap = rig.host.snapshot();
                matches!(&snap.ask, Some(SyncAsk::RemoteMissing { name, .. }) if name.is_some() == named)
                    && snap
                        .book
                        .as_ref()
                        .is_some_and(|b| b.stage == SyncStage::Idle)
            }),
            "missing ask, named={named:?}, snapshot={:?}, requests={:?}",
            snap,
            rig.host
                .seen
                .lock()
                .unwrap()
                .ops
                .iter()
                .map(|op| (op.name, op.at, op.ok))
                .collect::<Vec<_>>(),
        );
        let fixture = if named {
            "ask-missing-named"
        } else {
            "ask-missing-nameless"
        };
        keep(fixture, snap);
        let wrong_key = test_keys(RPID).key_of(
            "research/other.bin",
            &kalem_sync_engine::model::IdentOf::Out,
        );
        transcripts.push(record_answers(
            &rig.host,
            &handle,
            &project,
            fixture,
            false,
            &[
                (
                    SyncAskId::RemoteMissing {
                        key: "f/aaaaaaaaaaaaaaaaaaaaaaaaab".into(),
                    },
                    SyncChoice::Reupload,
                    false,
                    RefusedOther,
                ),
                (
                    SyncAskId::RemoteMissing {
                        key: wrong_key.as_str().into(),
                    },
                    SyncChoice::Reupload,
                    false,
                    RefusedStale,
                ),
                (
                    SyncAskId::RemoteMissing {
                        key: key.as_str().into(),
                    },
                    if named {
                        SyncChoice::Dismiss
                    } else {
                        SyncChoice::Reupload
                    },
                    false,
                    Accepted,
                ),
            ],
        ));
        rig.host.slot.shutdown();
    }

    (serde_json::Value::Object(states), transcripts)
}

#[test]
fn named_states_serialize() {
    let (built, transcripts) = build_states();
    let transcript_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../src/dev/sync-transcripts/numbered-vault.json");
    let expected = serde_json::to_string_pretty(&transcripts).unwrap() + "\n";
    if std::env::var("KALEM_SYNC_FIXTURES_WRITE").as_deref() == Ok("1") {
        std::fs::write(&transcript_path, &expected).unwrap();
    } else {
        assert_eq!(std::fs::read_to_string(&transcript_path).unwrap(), expected);
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../src/dev/sync-state-fixtures.json");
    if std::env::var("KALEM_SYNC_FIXTURES_WRITE").is_ok_and(|value| value == "1") {
        let text = serde_json::to_string_pretty(&built).unwrap() + "\n";
        std::fs::write(&path, text).unwrap();
        return;
    }
    let committed: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let ours = built.as_object().unwrap();
    let theirs = committed.as_object().unwrap();
    for name in ours.keys().chain(theirs.keys()) {
        if ours.get(name) != theirs.get(name) {
            panic!("state fixtures differ in {name}; regenerate by hand");
        }
    }
    assert_eq!(built, committed, "state fixtures match; regenerate by hand");
}
