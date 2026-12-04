use super::*;
use crate::core::sync_model::SyncEnable;
use crate::sync::keys::{
    MemorySecrets, SecretStore, account_key_user, encode_account_key, token_user,
};
use crate::sync::stub::{Answer, Seen, Stub};
use crate::sync::worker::{HostedDoors, OpenBook};

const LIST: &str = "/v1/vaults?limit=1000";
const OTHER_VAULT: &str = "zaaaaaaaaaaaaaaaaaaaaaaaaa";
const ACCOUNT_KEY: [u8; 32] = [31; 32];

fn start(host: &Host, stub: &Stub, credits: usize) -> Arc<Handle> {
    let secrets = Arc::new(MemorySecrets::new("enrollment"));
    secrets.set(&token_user(ACCOUNT), "token").unwrap();
    secrets
        .set(
            &account_key_user(ACCOUNT),
            &encode_account_key(&ACCOUNT_KEY),
        )
        .unwrap();
    let base = stub.base().to_owned();
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    for _ in credits..300 {
        gov.lock()
            .report_account(host.clock_now(), AccountOutcome::Neutral, &mut || 0);
    }
    let handle = host
        .slot
        .start(|| {
            let mut start = host.start_parts();
            start.doors = Box::new(HostedDoors::for_test(
                secrets,
                Box::new(move || Http::for_test(&base, Timeouts::default())),
            ));
            Some(start)
        })
        .unwrap();
    handle.signed_in(ACCOUNT, "device-2b-test", gov);
    handle
}

fn enable(handle: &Handle, root: &Path, project: &Project) {
    let (project_id, title) = project.shared().sync_book();
    handle.send(Msg::Enable {
        request: Some("scan".into()),
        allow_upload: true,
        fresh_binding: false,
        key: store::root_key(root),
        book: Some(OpenBook {
            shared: project.shared(),
            project_id,
            title,
        }),
    });
}

fn list(ids: &[String]) -> String {
    serde_json::json!({
        "vaults": ids.iter().map(|id| serde_json::json!({
            "id": id, "bytes": 0, "objects": 0, "createdDay": "2027-01-04", "cursor": "c1"
        })).collect::<Vec<_>>(),
        "next": null,
    })
    .to_string()
}

fn seal_reply(id: &str, project_id: &str, newer: bool, damaged: bool) -> Answer {
    use kalem_sync_engine::crypto::secret::AccountKey;
    use kalem_sync_engine::meta::ProjectMeta;
    let key = AccountKey::from_bytes(Zeroizing::new(if damaged { [43; 32] } else { ACCOUNT_KEY }));
    let sealed = kalem_sync_engine::vault::seal_project(
        &key,
        id,
        &ProjectMeta {
            pk: ProjectKey::from_bytes([38; 32].into()),
            project_id: project_id.to_owned(),
            title: "Book".into(),
        },
    )
    .unwrap();
    let mut body = sealed.bytes().to_vec();
    if newer {
        body[4] = 2;
    }
    let hash: String = kalem_sync_engine::crypto::multipart::part_hash(&body)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Answer::status(200)
        .header("ETag", "\"v1\"")
        .header("Kalem-Parts", "1")
        .header("Kalem-Hash", &hash)
        .body(body)
}

fn metadata_id(request: &Seen) -> Option<&str> {
    request
        .path
        .strip_prefix("/v1/vaults/")?
        .strip_suffix("/o/k/project")
}

#[test]
fn paced_enrollment_retains_target_and_seal_through_every_turn() {
    let rig = rig(RigOpts::default());
    let (_tmp, root, project, _) = book("Waiting book");
    let stub = Stub::start(
        |request| match (request.method.as_str(), request.path.as_str()) {
            ("GET", LIST) => Answer::json(200, &list(&[])),
            ("PUT", _) if metadata_id(request).is_some() => {
                Answer::json(201, r#"{"object":{"version":"v1"}}"#)
            }
            ("PUT", path) if !path.contains("/o/") => {
                Answer::status(201).header("Kalem-Vault-Epoch", "ep1")
            }
            _ => Answer::json(404, r#"{"error":"not_found"}"#),
        },
    );
    let handle = start(&rig.host, &stub, 0);
    enable(&handle, &root, &project);
    assert!(handle.settled(PATIENCE));
    assert!(stub.seen().is_empty(), "the list also waits for pace");
    for count in 1..=2 {
        rig.host.clock.advance(125);
        assert!(
            wait_for(PATIENCE, || stub.seen().len() == count),
            "turn {count} sent once"
        );
        assert!(handle.settled(PATIENCE));
        assert_eq!(
            stub.seen().len(),
            count,
            "no extra request within the same turn"
        );
        assert_eq!(handle.snapshot().enable_done, 0, "no early terminal reply");
    }
    rig.host.clock.advance(125);
    assert!(
        rig.host
            .wait_snapshot(|snapshot| snapshot.enable_request.as_deref() == Some("scan"))
    );
    let snapshot = handle.snapshot();
    assert_eq!(snapshot.enable_done, 1);
    assert_eq!(snapshot.enable, SyncEnable::Idle);
    let seen = stub.seen();
    assert_eq!(seen[0].path, LIST);
    assert_eq!(seen[1].method, "PUT");
    assert_eq!(seen[2].path, format!("{}/o/k/project", seen[1].path));
    assert!(!seen[2].body.is_empty());
    assert_eq!(seen[2].header("if-none-match"), Some("*"));
    assert_eq!(seen.iter().filter(|r| r.path == LIST).count(), 1);
    assert_eq!(
        seen.iter()
            .filter(|r| r.method == "PUT" && r.path == seen[1].path)
            .count(),
        1
    );
    let binding = store::binding_of(
        rig.host.store_fs.as_ref(),
        &rig.host.paths,
        ACCOUNT,
        &store::root_key(&root),
    )
    .unwrap()
    .unwrap();
    assert_eq!(seen[1].path, format!("/v1/vaults/{}", binding.rpid));
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn enrolled_inventory_refuses_malformed_or_unreadable_candidates_before_mutation() {
    for case in ["missing next", "non-null next", "damaged", "newer"] {
        let rig = rig(RigOpts::default());
        let (_tmp, root, project, _) = book("Reader");
        let stub = Stub::start(move |request| {
            if request.path == LIST {
                let body = match case {
                    "missing next" => r#"{"vaults":[]}"#.to_owned(),
                    "non-null next" => {
                        list(&[RPID.to_owned()]).replace("null", &format!("\"{RPID}\""))
                    }
                    _ => list(&[RPID.to_owned(), OTHER_VAULT.to_owned()]),
                };
                return Answer::json(200, &body);
            }
            if let Some(id) = metadata_id(request) {
                return seal_reply(
                    id,
                    "another-book",
                    id == RPID && case == "newer",
                    id == RPID && case == "damaged",
                );
            }
            panic!("a contract error or unreadable candidate authorized a mutation");
        });
        let handle = start(&rig.host, &stub, 300);
        enable(&handle, &root, &project);
        assert!(
            rig.host
                .wait_snapshot(|snapshot| snapshot.enable_request.as_deref() == Some("scan")),
            "{case}"
        );
        assert!(
            matches!(handle.snapshot().enable, SyncEnable::Failed { .. }),
            "{case}"
        );
        let seen = stub.seen();
        assert_eq!(
            seen.len(),
            if matches!(case, "damaged" | "newer") {
                3
            } else {
                1
            },
            "{case}"
        );
        assert!(seen.iter().all(|request| request.method == "GET"), "{case}");
        project.close().unwrap();
        rig.host.slot.shutdown();
    }
}

#[test]
fn paced_enrollment_retires_on_close_or_session_change() {
    for cancel in ["close", "sign-out", "switch", "same account"] {
        let rig = rig(RigOpts::default());
        let (_tmp, root, project, _) = book("Waiting book");
        let stub = Stub::start(|request| {
            assert_eq!(request.path, LIST);
            Answer::json(200, &list(&[RPID.to_owned()]))
        });
        let handle = start(&rig.host, &stub, 1);
        enable(&handle, &root, &project);
        assert!(wait_for(PATIENCE, || stub.seen().len() == 1), "{cancel}");
        assert!(handle.settled(PATIENCE));
        assert_eq!(handle.snapshot().enable_done, 0, "{cancel}");

        match cancel {
            "close" => {
                let (done, heard) = mpsc::channel();
                handle.send(Msg::Close {
                    shared: project.shared(),
                    deadline: Instant::now(),
                    done,
                });
                heard.recv_timeout(PATIENCE).unwrap();
            }
            "sign-out" => handle.signed_out(ACCOUNT),
            "switch" => sign_in(&handle, "other"),
            "same account" => sign_in(&handle, ACCOUNT),
            _ => unreachable!(),
        }
        assert!(
            rig.host
                .wait_snapshot(|snapshot| snapshot.enable_request.as_deref() == Some("scan")),
            "{cancel}"
        );
        assert!(
            matches!(handle.snapshot().enable, SyncEnable::Failed { .. }),
            "{cancel}"
        );
        assert_eq!(stub.seen().len(), 1, "{cancel}");
        project.close().unwrap();
        rig.host.slot.shutdown();
    }
}

#[test]
fn paced_enrollment_keeps_the_metadata_cursor_past_a_full_pace_bucket() {
    let rig = rig(RigOpts::default());
    let (_tmp, root, project, _) = book("Waiting book");
    let target = project.shared().sync_book().0;
    let ids: Vec<_> = (0..303)
        .map(crate::sync::hosted::ordered_vault_id)
        .collect();
    let last = ids.last().unwrap().clone();
    let inventory = list(&ids);
    let stub = Stub::start(move |request| {
        if request.path == LIST {
            return Answer::json(200, &inventory);
        }
        assert_eq!(request.method, "GET");
        if metadata_id(request) == Some(&last) {
            return seal_reply(&last, &target, false, false);
        }
        Answer::json(404, r#"{"error":"not_found"}"#)
    });
    let handle = start(&rig.host, &stub, 300);
    enable(&handle, &root, &project);
    assert!(wait_for(PATIENCE, || stub.seen().len() == 300));
    assert!(handle.settled(PATIENCE));
    for count in 301..=304 {
        assert_eq!(handle.snapshot().enable_done, 0);
        rig.host.clock.advance(125);
        assert!(
            wait_for(PATIENCE, || stub.seen().len() == count),
            "step {count}"
        );
        assert!(handle.settled(PATIENCE));
    }
    let snapshot = handle.snapshot();
    assert_eq!(snapshot.enable_done, 1);
    assert_eq!(snapshot.enable_request.as_deref(), Some("scan"));
    assert!(snapshot.ask.is_some(), "the last vault offers a join");
    let seen = stub.seen();
    assert_eq!(seen[0].path, LIST);
    assert_eq!(
        seen.iter()
            .skip(1)
            .map(|row| metadata_id(row).unwrap())
            .collect::<Vec<_>>(),
        ids.iter().map(String::as_str).collect::<Vec<_>>()
    );
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn paced_recovery_keeps_the_authenticated_ownership_prefix() {
    let rig = rig(RigOpts::default());
    let (_tmp, root, project, _) = book("Recovered book");
    let project_id = project.shared().sync_book().0;
    let root_key = store::root_key(&root);
    let previous = store::Binding {
        rpid: RPID.to_owned(),
        project_id: "wrong-book".into(),
        off: false,
        settled: true,
        fetched: false,
        history: None,
        history_closed: Default::default(),
        extra: Default::default(),
    };
    store::bind(
        rig.host.store_fs.as_ref(),
        &rig.host.paths,
        ACCOUNT,
        &root_key,
        previous.clone(),
    )
    .unwrap();
    let sealed = kalem_sync_engine::vault::seal_project(
        &kalem_sync_engine::crypto::secret::AccountKey::from_bytes(Zeroizing::new(ACCOUNT_KEY)),
        OTHER_VAULT,
        &kalem_sync_engine::meta::ProjectMeta {
            pk: ProjectKey::from_bytes([38; 32].into()),
            project_id: project_id.clone(),
            title: "Recovered book".into(),
        },
    )
    .unwrap();
    store::save_recovery(
        rig.host.store_fs.as_ref(),
        &rig.host.paths,
        ACCOUNT,
        &root_key,
        &project_id,
        &store::Recovery {
            excluded: RPID.to_owned(),
            previous: Some(previous),
            fresh_binding: false,
            target: Some(store::RecoveryTarget::Create {
                rpid: OTHER_VAULT.to_owned(),
                seal: store::ProjectSeal {
                    bytes: sealed.bytes().to_vec(),
                    hash: *sealed.sha256(),
                },
            }),
        },
    )
    .unwrap();
    let mut ids: Vec<_> = (0..999)
        .map(crate::sync::hosted::ordered_vault_id)
        .collect();
    ids.push(OTHER_VAULT.to_owned());
    let body = list(&ids);
    let stub = Stub::start(
        move |request| match (request.method.as_str(), request.path.as_str()) {
            ("GET", LIST) => Answer::json(200, &body),
            ("GET", _) if metadata_id(request) == Some(OTHER_VAULT) => {
                Answer::json(404, r#"{"error":"not_found"}"#)
            }
            ("GET", path) if path.contains("/objects?") => Answer::status(200)
                .header("Kalem-Vault-Epoch", "ep1")
                .body(br#"{"items":[],"next":null,"cursor":"1"}"#.to_vec()),
            ("PUT", _) if metadata_id(request) == Some(OTHER_VAULT) => {
                Answer::json(201, r#"{"object":{"version":"v1"}}"#)
            }
            _ => panic!("unexpected ownership request"),
        },
    );
    let handle = start(&rig.host, &stub, 1);
    enable(&handle, &root, &project);
    for count in 1..=4 {
        if count != 1 {
            rig.host.clock.advance(125);
        }
        assert!(
            wait_for(PATIENCE, || stub.seen().len() == count),
            "proof step {count}"
        );
        assert!(handle.settled(PATIENCE));
        assert_eq!(handle.snapshot().enable_done, u64::from(count == 4));
    }
    let seen = stub.seen();
    assert_eq!(seen[0].path, LIST);
    assert_eq!(metadata_id(&seen[1]), Some(OTHER_VAULT));
    assert!(seen[2].path.contains("/objects?"));
    assert_eq!(metadata_id(&seen[3]), Some(OTHER_VAULT));
    assert_eq!(seen[3].body, sealed.bytes());
    assert_eq!(handle.snapshot().enable, SyncEnable::Reopen);
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn paced_recovery_reserves_once_and_rejects_invalid_ownership_lists() {
    for bad_list in [None, Some(2), Some(3)] {
        let rig = rig(RigOpts::default());
        let (_tmp, root, project, _) = book("Replacement");
        let root_key = store::root_key(&root);
        store::bind(
            rig.host.store_fs.as_ref(),
            &rig.host.paths,
            ACCOUNT,
            &root_key,
            store::Binding {
                rpid: RPID.to_owned(),
                project_id: "wrong-book".into(),
                off: false,
                settled: true,
                fetched: false,
                history: None,
                history_closed: Default::default(),
                extra: Default::default(),
            },
        )
        .unwrap();
        let lists = AtomicUsize::new(0);
        let stub =
            Stub::start(
                move |request| match (request.method.as_str(), request.path.as_str()) {
                    ("GET", LIST) => {
                        let call = lists.fetch_add(1, Ordering::SeqCst) + 1;
                        if Some(call) == bad_list {
                            return Answer::json(200, r#"{"vaults":[]}"#);
                        }
                        Answer::json(200, &list(&[RPID.to_owned()]))
                    }
                    ("PUT", _) if bad_list.is_none() && metadata_id(request).is_some() => {
                        Answer::json(201, r#"{"object":{"version":"v1"}}"#)
                    }
                    ("PUT", _) if bad_list.is_none() => {
                        Answer::status(201).header("Kalem-Vault-Epoch", "ep1")
                    }
                    _ => panic!("an out-of-phase recovery request"),
                },
            );
        let handle = start(&rig.host, &stub, 1);
        enable(&handle, &root, &project);
        let total = bad_list.unwrap_or(5);
        for count in 1..=total {
            if count != 1 {
                rig.host.clock.advance(125);
            }
            assert!(
                wait_for(PATIENCE, || stub.seen().len() == count),
                "step {count}"
            );
            assert!(handle.settled(PATIENCE));
            assert_eq!(handle.snapshot().enable_done, u64::from(count == total));
        }
        let seen = stub.seen();
        assert!(
            seen.iter()
                .take(3)
                .all(|r| r.method == "GET" && r.path == LIST)
        );
        if bad_list.is_some() {
            assert!(matches!(
                handle.snapshot().enable,
                SyncEnable::Failed { .. }
            ));
        } else {
            assert_eq!(handle.snapshot().enable, SyncEnable::Reopen);
            assert_eq!(seen[4].path, format!("{}/o/k/project", seen[3].path));
            assert_eq!(seen[4].header("if-none-match"), Some("*"));
        }
        project.close().unwrap();
        rig.host.slot.shutdown();
    }
}

#[test]
fn enrolled_inventory_rejects_repeated_members_before_mutation() {
    let row =
        format!(r#""id":"{RPID}","bytes":0,"objects":0,"createdDay":"2027-01-04","cursor":"c1""#);
    let mut bodies = vec![
        format!(r#"{{"vaults":[{{{row}}}],"vaults":[],"next":null}}"#),
        format!(r#"{{"vaults":[],"next":"{RPID}","next":null}}"#),
        r#"{"vaults":[],"next":null,"extra":0,"extra":1}"#.into(),
    ];
    for repeat in [
        r#""id":"invalid""#,
        r#""\u0069d":"invalid""#,
        r#""bytes":1"#,
        r#""objects":1"#,
        r#""createdDay":"2027-01-05""#,
        r#""cursor":"c2""#,
        r#""ext":5,"ext":6"#,
    ] {
        bodies.push(format!(r#"{{"vaults":[{{{repeat},{row}}}],"next":null}}"#));
    }
    for body in bodies {
        let rig = rig(RigOpts::default());
        let (_tmp, root, project, _) = book("Reader");
        let stub = Stub::start(move |request| {
            if request.path == LIST {
                Answer::json(200, &body)
            } else {
                Answer::json(404, r#"{"error":"not_found"}"#)
            }
        });
        let handle = start(&rig.host, &stub, 300);
        enable(&handle, &root, &project);
        assert!(
            rig.host
                .wait_snapshot(|s| s.enable_request.as_deref() == Some("scan"))
        );
        let seen = stub.seen();
        let writes = seen
            .iter()
            .filter(|request| request.method != "GET")
            .count();
        assert_eq!(
            (seen.len(), writes),
            (1, 0),
            "ambiguous inventory must be refused before any further operation"
        );
        assert_eq!(
            (seen[0].method.as_str(), seen[0].path.as_str()),
            ("GET", LIST)
        );
        assert!(matches!(
            handle.snapshot().enable,
            SyncEnable::Failed { .. }
        ));
        project.close().unwrap();
        rig.host.slot.shutdown();
    }
}

#[test]
fn accepted_recovery_join_resumes_across_pace_yields_and_cancels_on_session_change() {
    use crate::core::sync_model::{SyncAnswerDone, SyncAnswerResult, SyncAsk, SyncChoice};

    let rig_ok = rig(RigOpts::default());
    let (_tmp, root, project, _) = book("Recovered");
    let (project_id, _) = project.shared().sync_book();
    let root_key = store::root_key(&root);
    let binding = store::Binding {
        rpid: RPID.to_owned(),
        project_id: project_id.clone(),
        off: false,
        settled: true,
        fetched: false,
        history: None,
        history_closed: Default::default(),
        extra: Default::default(),
    };
    store::bind(
        rig_ok.host.store_fs.as_ref(),
        &rig_ok.host.paths,
        ACCOUNT,
        &root_key,
        binding.clone(),
    )
    .unwrap();
    store::save_recovery(
        rig_ok.host.store_fs.as_ref(),
        &rig_ok.host.paths,
        ACCOUNT,
        &root_key,
        &project_id,
        &store::Recovery {
            excluded: RPID.to_owned(),
            previous: Some(binding),
            target: None,
            fresh_binding: false,
        },
    )
    .unwrap();
    let expected_pid = project_id.clone();
    let stub = Stub::start(
        move |request| match (request.method.as_str(), request.path.as_str()) {
            ("GET", LIST) => Answer::json(200, &list(&[RPID.to_owned(), OTHER_VAULT.to_owned()])),
            ("GET", _) if metadata_id(request) == Some(RPID) => {
                seal_reply(RPID, "wrong-book", false, false)
            }
            ("GET", _) if metadata_id(request) == Some(OTHER_VAULT) => {
                seal_reply(OTHER_VAULT, &expected_pid, false, false)
            }
            _ => Answer::json(404, r#"{"error":"not_found"}"#),
        },
    );
    let handle = start(&rig_ok.host, &stub, 3);
    enable(&handle, &root, &project);
    assert!(
        rig_ok
            .host
            .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::JoinExisting { .. })))
    );
    let snap = handle.snapshot();
    let Some(SyncAsk::JoinExisting { id, question, .. }) = snap.ask else {
        panic!("expected recovery join ask");
    };
    let before_join = stub.seen().len();
    handle.send(Msg::Answer(super::worker::AnswerSubmission {
        id,
        choice: SyncChoice::Join,
        worker_session: snap.worker_session,
        question,
        submission: 7,
        shared: Some(project.shared()),
    }));
    assert!(handle.settled(PATIENCE));
    assert_eq!(
        stub.seen().len(),
        before_join,
        "exclusion read must wait for pace rather than failing"
    );
    assert_eq!(
        handle.snapshot().answer_done,
        None,
        "no early terminal reply"
    );
    assert_eq!(handle.snapshot().enable, SyncEnable::Working);

    rig_ok.host.clock.advance(125);
    assert!(wait_for(PATIENCE, || stub.seen().len() == before_join + 1));
    assert!(handle.settled(PATIENCE));
    assert_eq!(
        handle.snapshot().answer_done,
        None,
        "target read pace yield must not complete the answer early"
    );
    assert_eq!(handle.snapshot().enable, SyncEnable::Working);
    assert_eq!(metadata_id(&stub.seen()[before_join]), Some(RPID));

    rig_ok.host.clock.advance(125);
    assert!(rig_ok.host.wait_snapshot(|s| s.answer_done.is_some()));
    let done = handle.snapshot();
    assert_eq!(
        done.answer_done,
        Some(SyncAnswerDone {
            question,
            submission: 7,
            result: SyncAnswerResult::Accepted,
        })
    );
    assert_eq!(done.enable, SyncEnable::Reopen);
    assert_eq!(stub.seen().len(), before_join + 2);
    assert_eq!(
        metadata_id(&stub.seen()[before_join + 1]),
        Some(OTHER_VAULT)
    );
    project.close().unwrap();
    rig_ok.host.slot.shutdown();

    let rig_cancel = rig(RigOpts::default());
    let (_tmp2, root2, project2, _) = book("Cancelled");
    let (project_id2, _) = project2.shared().sync_book();
    let root_key2 = store::root_key(&root2);
    let binding2 = store::Binding {
        rpid: RPID.to_owned(),
        project_id: project_id2.clone(),
        off: false,
        settled: true,
        fetched: false,
        history: None,
        history_closed: Default::default(),
        extra: Default::default(),
    };
    store::bind(
        rig_cancel.host.store_fs.as_ref(),
        &rig_cancel.host.paths,
        ACCOUNT,
        &root_key2,
        binding2.clone(),
    )
    .unwrap();
    store::save_recovery(
        rig_cancel.host.store_fs.as_ref(),
        &rig_cancel.host.paths,
        ACCOUNT,
        &root_key2,
        &project_id2,
        &store::Recovery {
            excluded: RPID.to_owned(),
            previous: Some(binding2),
            target: None,
            fresh_binding: false,
        },
    )
    .unwrap();
    let stub2 =
        Stub::start(
            move |request| match (request.method.as_str(), request.path.as_str()) {
                ("GET", LIST) => {
                    Answer::json(200, &list(&[RPID.to_owned(), OTHER_VAULT.to_owned()]))
                }
                ("GET", _) if metadata_id(request) == Some(RPID) => {
                    seal_reply(RPID, "wrong-book", false, false)
                }
                ("GET", _) if metadata_id(request) == Some(OTHER_VAULT) => {
                    seal_reply(OTHER_VAULT, &project_id2, false, false)
                }
                _ => Answer::json(404, r#"{"error":"not_found"}"#),
            },
        );
    let handle2 = start(&rig_cancel.host, &stub2, 3);
    enable(&handle2, &root2, &project2);
    assert!(
        rig_cancel
            .host
            .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::JoinExisting { .. })))
    );
    let snap2 = handle2.snapshot();
    let Some(SyncAsk::JoinExisting {
        id: id2,
        question: q2,
        ..
    }) = snap2.ask
    else {
        panic!("expected recovery join ask");
    };
    let before_cancel = stub2.seen().len();
    handle2.send(Msg::Answer(super::worker::AnswerSubmission {
        id: id2,
        choice: SyncChoice::Join,
        worker_session: snap2.worker_session,
        question: q2,
        submission: 9,
        shared: Some(project2.shared()),
    }));
    assert!(handle2.settled(PATIENCE));
    assert_eq!(handle2.snapshot().answer_done, None);

    handle2.signed_in(
        ACCOUNT,
        "device-2b-test-new",
        SharedGovernor::with_policy(Policy::Hosted),
    );
    assert!(rig_cancel.host.wait_snapshot(|s| s.answer_done.is_some()));
    let cancelled = handle2.snapshot();
    assert_eq!(
        cancelled.answer_done,
        Some(SyncAnswerDone {
            question: q2,
            submission: 9,
            result: SyncAnswerResult::Accepted,
        })
    );
    assert!(matches!(cancelled.enable, SyncEnable::Failed { .. }));
    assert_eq!(
        stub2.seen().len(),
        before_cancel,
        "session change must cancel paced recovery join with zero further requests"
    );
    project2.close().unwrap();
    rig_cancel.host.slot.shutdown();
}

#[test]
fn worker_enable_retries_vault_create_clash_once_then_fails_loud() {
    let rig_retry = rig(RigOpts::default());
    let (_tmp, root, project, _) = book("Clash retry");
    let creates = AtomicUsize::new(0);
    let stub = Stub::start(
        move |request| match (request.method.as_str(), request.path.as_str()) {
            ("GET", LIST) => Answer::json(200, &list(&[])),
            ("PUT", _) if metadata_id(request).is_some() => {
                Answer::json(201, r#"{"object":{"version":"v1"}}"#)
            }
            ("PUT", path) if path.starts_with("/v1/vaults/") => {
                if creates.fetch_add(1, Ordering::SeqCst) == 0 {
                    Answer::json(412, r#"{"error":"precondition_failed"}"#)
                } else {
                    Answer::status(201).header("Kalem-Vault-Epoch", "ep1")
                }
            }
            _ => Answer::json(404, r#"{"error":"not_found"}"#),
        },
    );
    let handle = start(&rig_retry.host, &stub, 300);
    enable(&handle, &root, &project);
    assert!(
        rig_retry
            .host
            .wait_snapshot(|s| s.enable_request.as_deref() == Some("scan"))
    );
    assert_eq!(handle.snapshot().enable, SyncEnable::Idle);
    let seen = stub.seen();
    let create_ids: Vec<&str> = seen
        .iter()
        .filter(|r| r.method == "PUT" && !r.path.contains("/o/"))
        .map(|r| r.path.strip_prefix("/v1/vaults/").unwrap())
        .collect();
    assert_eq!(create_ids.len(), 2, "one clash triggers exactly one retry");
    assert_ne!(
        create_ids[0], create_ids[1],
        "retry must mint a distinct vault id"
    );
    let seal_ids: Vec<&str> = seen
        .iter()
        .filter(|r| r.method == "PUT")
        .filter_map(metadata_id)
        .collect();
    assert_eq!(
        seal_ids,
        vec![create_ids[1]],
        "only the winning vault id receives the project seal"
    );
    project.close().unwrap();
    rig_retry.host.slot.shutdown();

    let rig_fail = rig(RigOpts::default());
    let (_tmp2, root2, project2, _) = book("Double clash");
    let stub2 = Stub::start(
        |request| match (request.method.as_str(), request.path.as_str()) {
            ("GET", LIST) => Answer::json(200, &list(&[])),
            ("PUT", path) if path.starts_with("/v1/vaults/") && !path.contains("/o/") => {
                Answer::json(412, r#"{"error":"precondition_failed"}"#)
            }
            _ => panic!(
                "unexpected request after double clash: {} {}",
                request.method, request.path
            ),
        },
    );
    let handle2 = start(&rig_fail.host, &stub2, 300);
    enable(&handle2, &root2, &project2);
    assert!(
        rig_fail
            .host
            .wait_snapshot(|s| s.enable_request.as_deref() == Some("scan"))
    );
    assert!(matches!(
        handle2.snapshot().enable,
        SyncEnable::Failed { .. }
    ));
    let seen2 = stub2.seen();
    let create_ids2: Vec<&str> = seen2
        .iter()
        .filter(|r| r.method == "PUT" && !r.path.contains("/o/"))
        .map(|r| r.path.strip_prefix("/v1/vaults/").unwrap())
        .collect();
    assert_eq!(
        create_ids2.len(),
        2,
        "second clash must stop without a third create"
    );
    assert_ne!(
        create_ids2[0], create_ids2[1],
        "both attempts use distinct vault ids"
    );
    assert!(
        seen2.iter().all(|r| metadata_id(r).is_none()),
        "no seal write may run after two create clashes"
    );
    project2.close().unwrap();
    rig_fail.host.slot.shutdown();
}

#[test]
fn worker_enable_sends_project_claim_and_joins_on_409_project_claimed() {
    use crate::core::sync_model::SyncAsk;
    use kalem_sync_engine::crypto::{
        derive::project_claim_key, ids::project_claim, secret::AccountKey,
    };

    let rig = rig(RigOpts::default());
    let (_tmp, root, project, _) = book("Concurrent book");
    let project_id = project.shared().sync_book().0;
    let expected_claim = project_claim(
        &project_claim_key(&AccountKey::from_bytes(Zeroizing::new(ACCOUNT_KEY))),
        &project_id,
    );
    let winner = OTHER_VAULT.to_owned();
    let winner_for_stub = winner.clone();
    let project_id_for_stub = project_id.clone();
    let lists = AtomicUsize::new(0);
    let stub = Stub::start(
        move |request| match (request.method.as_str(), request.path.as_str()) {
            ("GET", LIST) => {
                if lists.fetch_add(1, Ordering::SeqCst) == 0 {
                    Answer::json(200, &list(&[]))
                } else {
                    Answer::json(200, &list(std::slice::from_ref(&winner_for_stub)))
                }
            }
            ("PUT", path) if path.starts_with("/v1/vaults/") && !path.contains("/o/") => {
                Answer::json(
                    409,
                    &format!(r#"{{"error":"project_claimed","vault":"{winner_for_stub}"}}"#),
                )
            }
            ("GET", _) if metadata_id(request) == Some(winner_for_stub.as_str()) => {
                seal_reply(&winner_for_stub, &project_id_for_stub, false, false)
            }
            _ => panic!(
                "unexpected request on 409 project_claimed: {} {}",
                request.method, request.path
            ),
        },
    );
    let handle = start(&rig.host, &stub, 300);
    enable(&handle, &root, &project);
    assert!(
        rig.host
            .wait_snapshot(|s| s.enable_request.as_deref() == Some("scan"))
    );
    let snap = handle.snapshot();
    assert_eq!(snap.enable, SyncEnable::Idle);
    assert!(
        matches!(
            snap.ask,
            Some(SyncAsk::JoinExisting {
                project_id: ref pid,
                ..
            }) if pid == &project_id
        ),
        "409 project_claimed must re-list and offer JoinExisting for the winning vault"
    );
    let seen = stub.seen();
    let creates: Vec<&Seen> = seen
        .iter()
        .filter(|r| {
            r.method == "PUT" && r.path.starts_with("/v1/vaults/") && !r.path.contains("/o/")
        })
        .collect();
    assert_eq!(creates.len(), 1, "409 must not retry vault creation");
    assert_eq!(
        creates[0].header("kalem-project-claim"),
        Some(expected_claim.as_str()),
        "normal first-enable must send the blinded BLAKE3 project claim"
    );
    assert_eq!(
        seen.iter()
            .filter(|r| r.method == "GET" && r.path == LIST)
            .count(),
        2,
        "must re-list /v1/vaults after 409 project_claimed"
    );
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[test]
fn worker_enable_waits_for_delayed_winner_seal_after_409_and_adopts_orphan_claim() {
    use crate::core::sync_model::SyncAsk;

    let rig_delayed = rig(RigOpts::default());
    let (_tmp, root, project, _) = book("Delayed seal");
    let project_id = project.shared().sync_book().0;
    let winner = OTHER_VAULT.to_owned();
    let winner_for_stub = winner.clone();
    let pid_for_stub = project_id.clone();
    let lists = AtomicUsize::new(0);
    let meta_reads = AtomicUsize::new(0);
    let stub = Stub::start(
        move |request| match (request.method.as_str(), request.path.as_str()) {
            ("GET", LIST) => {
                if lists.fetch_add(1, Ordering::SeqCst) == 0 {
                    Answer::json(200, &list(&[]))
                } else {
                    Answer::json(200, &list(std::slice::from_ref(&winner_for_stub)))
                }
            }
            ("PUT", path) if path.starts_with("/v1/vaults/") && !path.contains("/o/") => {
                Answer::json(
                    409,
                    &format!(r#"{{"error":"project_claimed","vault":"{winner_for_stub}"}}"#),
                )
            }
            ("GET", _) if metadata_id(request) == Some(winner_for_stub.as_str()) => {
                if meta_reads.fetch_add(1, Ordering::SeqCst) == 0 {
                    Answer::json(404, r#"{"error":"not_found"}"#)
                } else {
                    seal_reply(&winner_for_stub, &pid_for_stub, false, false)
                }
            }
            _ => panic!("unexpected request: {} {}", request.method, request.path),
        },
    );
    let handle = start(&rig_delayed.host, &stub, 300);
    enable(&handle, &root, &project);
    assert!(wait_for(PATIENCE, || stub.seen().len() == 4));
    assert!(handle.settled(PATIENCE));
    assert_eq!(
        handle.snapshot().enable_done,
        0,
        "paced waiting for winner seal"
    );
    rig_delayed.host.clock.advance(150);
    assert!(
        rig_delayed
            .host
            .wait_snapshot(|s| s.enable_request.as_deref() == Some("scan"))
    );
    let snap = handle.snapshot();
    assert_eq!(snap.enable, SyncEnable::Idle);
    assert!(matches!(snap.ask, Some(SyncAsk::JoinExisting { .. })));
    project.close().unwrap();
    rig_delayed.host.slot.shutdown();

    let rig_orphan = rig(RigOpts::default());
    let (_tmp2, root2, project2, _) = book("Orphan winner");
    let winner2 = OTHER_VAULT.to_owned();
    let winner2_for_stub = winner2.clone();
    let lists2 = AtomicUsize::new(0);
    let stub2 = Stub::start(move |request| {
        match (request.method.as_str(), request.path.as_str()) {
        ("GET", LIST) => {
            if lists2.fetch_add(1, Ordering::SeqCst) == 0 {
                Answer::json(200, &list(&[]))
            } else {
                Answer::json(200, &list(std::slice::from_ref(&winner2_for_stub)))
            }
        }
        ("PUT", path) if path.starts_with("/v1/vaults/") && !path.contains("/o/") => Answer::json(
            409,
            &format!(r#"{{"error":"project_claimed","vault":"{winner2_for_stub}"}}"#),
        ),
        ("GET", path)
            if path == format!("/v1/vaults/{winner2_for_stub}/objects?limit=1") =>
        {
            Answer::json(200, r#"{"items":[],"next":null,"cursor":"0"}"#)
                .header("Kalem-Vault-Epoch", "fixture-epoch")
        }
        ("GET", _) if metadata_id(request).is_some() => {
            Answer::json(404, r#"{"error":"not_found"}"#)
        }
        ("PUT", _) if metadata_id(request) == Some(winner2_for_stub.as_str()) => {
            Answer::json(
                201,
                r#"{"object":{"key":"k/project","version":"1","size":10,"hash":"0000000000000000000000000000000000000000000000000000000000000000","parts":1,"modified":1}}"#,
            )
            .header("Kalem-Vault-Epoch", "fixture-epoch")
        }
        _ => panic!(
            "unexpected request: {} {}",
            request.method, request.path
        ),
    }
    });
    let handle2 = start(&rig_orphan.host, &stub2, 300);
    enable(&handle2, &root2, &project2);
    for delay in [150u64, 300] {
        assert!(handle2.settled(PATIENCE));
        assert_eq!(handle2.snapshot().enable_done, 0);
        rig_orphan.host.clock.advance(delay);
    }
    assert!(
        rig_orphan
            .host
            .wait_snapshot(|s| s.enable_request.as_deref() == Some("scan"))
    );
    assert_eq!(
        handle2.snapshot().enable,
        SyncEnable::Idle,
        "orphan empty vault must be adopted instead of blocking the book"
    );
    let puts = stub2
        .seen()
        .iter()
        .filter(|r| r.method == "PUT" && !r.path.contains("/o/"))
        .count();
    assert_eq!(
        puts, 1,
        "must never mint a second vault when adopting an orphan"
    );
    let adopted_binding = crate::sync::store::binding_of(
        &crate::core::fs::StdFs,
        &rig_orphan.host.paths,
        ACCOUNT,
        &crate::sync::store::root_key(&root2),
    )
    .unwrap()
    .expect("orphan vault must be bound");
    assert_eq!(adopted_binding.rpid, winner2);
    project2.close().unwrap();
    rig_orphan.host.slot.shutdown();
}

#[test]
fn worker_enable_412_on_own_empty_vault_seals_without_regenerating() {
    let rig = rig(RigOpts::default());
    let (_tmp, root, project, _) = book("Lost 201 own vault");
    let created_id: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    let stub = Stub::start(move |request| {
        match (request.method.as_str(), request.path.as_str()) {
        ("GET", LIST) => {
            let id = created_id.lock().unwrap().clone();
            match id {
                None => Answer::json(200, &list(&[])),
                Some(id) => Answer::json(200, &list(std::slice::from_ref(&id))),
            }
        }
        ("PUT", path) if path.starts_with("/v1/vaults/") && !path.contains("/o/") => {
            let id = path.strip_prefix("/v1/vaults/").unwrap().to_owned();
            *created_id.lock().unwrap() = Some(id);
            Answer::json(412, r#"{"error":"precondition_failed"}"#)
        }
        ("GET", path) if path.ends_with("/objects?limit=1") => {
            Answer::json(200, r#"{"items":[],"next":null,"cursor":"0"}"#)
                .header("Kalem-Vault-Epoch", "fixture-epoch")
        }
        ("PUT", _) if metadata_id(request).is_some() => Answer::json(
            201,
            r#"{"object":{"key":"k/project","version":"1","size":10,"hash":"0000000000000000000000000000000000000000000000000000000000000000","parts":1,"modified":1}}"#,
        )
        .header("Kalem-Vault-Epoch", "fixture-epoch"),
        _ => panic!(
            "unexpected request on own-vault 412: {} {}",
            request.method, request.path
        ),
    }
    });
    let handle = start(&rig.host, &stub, 300);
    enable(&handle, &root, &project);
    assert!(
        rig.host
            .wait_snapshot(|s| s.enable_request.as_deref() == Some("scan"))
    );
    assert_eq!(handle.snapshot().enable, SyncEnable::Idle);
    let seen = stub.seen();
    let create_ids: Vec<&str> = seen
        .iter()
        .filter(|r| r.method == "PUT" && !r.path.contains("/o/"))
        .map(|r| r.path.strip_prefix("/v1/vaults/").unwrap())
        .collect();
    assert_eq!(
        create_ids.len(),
        1,
        "412 on own empty vault must seal it rather than regenerating"
    );
    let seal_ids: Vec<&str> = seen
        .iter()
        .filter(|r| r.method == "PUT")
        .filter_map(metadata_id)
        .collect();
    assert_eq!(seal_ids, create_ids);
    project.close().unwrap();
    rig.host.slot.shutdown();
}
