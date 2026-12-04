use super::*;
use crate::core::sync_model::{SyncAnswerDone, SyncAnswerResult, SyncHistoryCover};
use kalem_sync_engine::plan::Ask;

#[test]
fn the_first_sync_cover_rule() {
    let big = Some(crate::core::git::MAX_FILE + 1);
    let small = Some(1024);
    assert_eq!(
        first_sync_cover(false, &[small, big]),
        SyncHistoryCover::HistoryOff
    );
    assert_eq!(first_sync_cover(false, &[]), SyncHistoryCover::HistoryOff);
    assert_eq!(
        first_sync_cover(true, &[small, None]),
        SyncHistoryCover::Unverified
    );
    assert_eq!(first_sync_cover(true, &[]), SyncHistoryCover::Unverified);
    assert_eq!(
        first_sync_cover(true, &[small, big, Some(crate::core::git::MAX_FILE)]),
        SyncHistoryCover::Oversize { n: 1 }
    );
    assert_eq!(
        first_sync_cover(true, &[big, big]),
        SyncHistoryCover::Oversize { n: 2 }
    );
}

pub(crate) fn push_from(root: &Path, remote_dir: &Path) {
    let saved: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&saved);
    let persist = move |state: &[u8], _floor: u64| -> Result<(), PersistFailed> {
        *keep.lock().unwrap() = state.to_vec();
        Ok(())
    };
    let mut remote = DirRemote::open(remote_dir, RPID, Dialect::Hosted);
    let state = super::worker::fresh_state(DeviceId::parse("devaaaaa").unwrap());
    let mut driver = Driver::open_split_at(
        root,
        state,
        0,
        test_keys(RPID),
        Binding {
            remote_project_id: None,
            first_sync: true,
        },
        test_config(),
        remote.caps(),
        SharedGovernor::new(),
        persist,
        0xa,
    )
    .unwrap_or_else(|_| panic!("device A opens"));
    let mut now = 0u64;
    for _ in 0..50 {
        match driver.next(Millis::from_u64(now)) {
            Next::Remote(op) => {
                let result = remote.exec(&op);
                driver.finish(Millis::from_u64(now), result);
            }
            Next::Ask(_) => panic!("device A asks against an empty vault"),
            Next::Wait(_) => {
                now += 31_000;
                if now > 200_000 {
                    return;
                }
            }
        }
    }
}

#[test]
fn the_first_sync_ask_carries_its_cover_and_withholds_the_synced_copy() {
    let rig = rig(RigOpts::default());
    let (_tmp_a, root_a, project_a, id) = book("Kitab");
    drop(project_a);
    push_from(&root_a, &rig.remote_dir);
    let tmp_b = tempfile::tempdir().unwrap();
    let root_b = tmp_b.path().join("book");
    copy_tree(&root_a, &root_b);
    let mut project_b = Project::open(&root_b).unwrap();
    write_scene(&mut project_b, &id, "Berbeda di sini.\n");
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    handle.send(Msg::Open {
        shared: project_b.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    let asked = |s: &SyncSnapshot| matches!(s.ask, Some(SyncAsk::FirstSync { .. }));
    assert!(
        rig.host.wait_snapshot(asked),
        "B asks the first-sync question"
    );
    let Some(SyncAsk::FirstSync {
        covered, uncovered, ..
    }) = rig.host.snapshot().ask
    else {
        unreachable!()
    };
    assert_eq!((covered, uncovered), (false, 0), "History is off");
    handle.answer_for_test(
        project_b.shared(),
        SyncAskId::FirstSync,
        SyncChoice::UseSynced,
        1,
    );
    assert!(rig.host.wait_snapshot(|s| matches!(
        s.answer_done,
        Some(SyncAnswerDone {
            submission: 1,
            result: SyncAnswerResult::RefusedOther,
            ..
        })
    )));
    assert!(
        asked(&rig.host.snapshot()),
        "the withheld answer is refused"
    );
    let repos = tempfile::tempdir().unwrap();
    project_b.set_history(HistoryConfig::new(repos.path().to_path_buf()));
    handle.send(Msg::Wake);
    assert!(rig.host.wait_snapshot(|s| matches!(
        s.ask,
        Some(SyncAsk::FirstSync {
            covered: true,
            uncovered: 0,
            ..
        })
    )));
    handle.answer_for_test(
        project_b.shared(),
        SyncAskId::FirstSync,
        SyncChoice::UseSynced,
        2,
    );
    assert!(
        rig.host.wait_snapshot(|s| s.ask.is_none()),
        "the covered answer takes"
    );
    rig.host.slot.shutdown();
    drop(project_b);
}

#[test]
fn history_on_reads_the_slot() {
    let (_tmp, _root, mut project, _id) = book("Kitab");
    assert!(!project.shared().history_on());
    let repos = tempfile::tempdir().unwrap();
    project.set_history(HistoryConfig::new(repos.path().to_path_buf()));
    assert!(project.shared().history_on());
}

#[test]
fn titles_and_node_paths_come_from_the_binder() {
    let (_tmp, _root, project, id) = book("Kitab");
    let shared = project.shared();
    let path = shared.sync_node_path(&id).expect("the scene's path");
    let manuscript = project.binder_tree().unwrap().manuscript;
    assert_eq!(
        shared.sync_node_path(&manuscript.id),
        None,
        "a folder is no scene"
    );
    assert_eq!(shared.sync_node_path("nosuchnode"), None);
    let titles = shared.sync_titles(&[
        path.clone(),
        format!("{}/_folder.yaml", manuscript.path),
        "manuscript/none.md".into(),
    ]);
    assert_eq!(
        titles,
        vec![
            Some("Perjalanan".to_owned()),
            Some(manuscript.title.clone()),
            None
        ]
    );
    let sizes = shared.sync_sizes(&[path, "manuscript/none.md".into()]);
    assert!(sizes[0].is_some_and(|n| n > 0));
    assert_eq!(sizes[1], None);
}

const ACCOUNT_Y: &str = "acct-2b3-y";

#[test]
fn an_open_on_another_account_beside_a_closing_book_opens() {
    let rig = rig(RigOpts::default());
    rig.host
        .tokens
        .lock()
        .unwrap()
        .insert(ACCOUNT_Y.to_owned(), "token-y".to_owned());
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
    let (done, heard) = mpsc::channel();
    handle.send(Msg::Close {
        shared: project.shared(),
        deadline: Instant::now() + Duration::from_secs(5),
        done,
    });
    let (_tmp_b, _root_b, other, _) = book("Lain");
    sign_in(&handle, ACCOUNT_Y);
    handle.send(Msg::Open {
        shared: other.shared(),
        account: ACCOUNT_Y.to_owned(),
        rpid: "bbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    rig.host.gate.release();
    heard
        .recv_timeout(PATIENCE)
        .expect("the closing book's drop is heard");
    assert!(
        wait_for(PATIENCE, || rig
            .host
            .seen
            .lock()
            .unwrap()
            .ops
            .iter()
            .any(|op| op.token == "token-y" && op.ok)),
        "the other account's book syncs on its own account"
    );
    assert!(
        rig.host.wait_snapshot(|s| s.run == SyncRun::Running
            && s.book
                .as_ref()
                .is_some_and(|b| b.keys == SyncKeys::Ok && b.last_settled.is_some())),
        "the other account's book settles: {:?}",
        rig.host.snapshot()
    );
    rig.host.slot.shutdown();
}

fn open_backed_driver(
    root: &Path,
    state_path: &Path,
    remote_dir: &Path,
    state: kalem_sync_engine::state::SyncState,
) -> Driver<impl FnMut(&[u8], u64) -> Result<(), PersistFailed> + use<>> {
    let state_path = state_path.to_owned();
    Driver::open_split_at(
        root,
        state,
        0,
        test_keys(RPID),
        Binding {
            remote_project_id: None,
            first_sync: true,
        },
        test_config(),
        DirRemote::open(remote_dir, RPID, Dialect::Hosted).caps(),
        SharedGovernor::new(),
        move |state: &[u8], _| {
            super::super::store::write_vault(&StdFs, &state_path, state)
                .map_err(|_| PersistFailed(std::io::ErrorKind::Other))
        },
        0xa,
    )
    .unwrap_or_else(|_| panic!("driver opens from disk"))
}

#[test]
fn each_first_sync_choice_survives_quit_before_apply() {
    use kalem_sync_engine::plan::FirstSyncAnswer;
    for answer in [
        FirstSyncAnswer::KeepBoth,
        FirstSyncAnswer::UseSynced,
        FirstSyncAnswer::UseThis,
    ] {
        let rig = rig(RigOpts::default());
        let (_tmp_a, root_a, project_a, id) = book("Kitab");
        let scene_path = project_a.shared().sync_node_path(&id).unwrap();
        let theirs = std::fs::read(root_a.join(&scene_path)).unwrap();
        drop(project_a);
        push_from(&root_a, &rig.remote_dir);
        let local = tempfile::tempdir().unwrap();
        let root = local.path().join("book");
        copy_tree(&root_a, &root);
        let mut project = Project::open(&root).unwrap();
        write_scene(&mut project, &id, "Changed before the join.\n");
        drop(project);
        let ours = std::fs::read(root.join(&scene_path)).unwrap();

        let state_path = local.path().join("state.json");
        let open = |state| open_backed_driver(&root, &state_path, &rig.remote_dir, state);
        let mut remote = DirRemote::open(&rig.remote_dir, RPID, Dialect::Hosted);
        let mut before = open(super::worker::fresh_state(
            DeviceId::parse("devbbbbb").unwrap(),
        ));
        let mut asked = false;
        for time in 0..50 {
            let now = Millis::from_u64(time * 31_000);
            match before.next(now) {
                Next::Remote(op) => before.finish(now, remote.exec(&op)),
                Next::Ask(Ask::FirstSync { n: 1 }) => {
                    asked = true;
                    break;
                }
                Next::Ask(_) => panic!("unexpected question"),
                Next::Wait(_) => {}
            }
        }
        assert!(asked);
        assert!(before.accept_first_sync(answer), "consent was persisted");
        drop(before);
        assert_eq!(
            std::fs::read(root.join(&scene_path)).unwrap(),
            ours,
            "quit before apply"
        );

        let stored = super::super::store::read_vault(&StdFs, &state_path)
            .unwrap()
            .unwrap();
        assert_eq!(
            stored
                .first_sync
                .as_ref()
                .and_then(|decision| decision.answer),
            Some(answer)
        );
        let mut after = open(stored);
        let mut settled = false;
        for time in 51..110 {
            let now = Millis::from_u64(time * 31_000);
            match after.next(now) {
                Next::Remote(op) => after.finish(now, remote.exec(&op)),
                Next::Ask(_) => panic!("consent for the unchanged set survives"),
                Next::Wait(_) if after.engine().state().first_sync.is_none() => {
                    settled = true;
                    break;
                }
                Next::Wait(_) => {}
            }
        }
        assert!(settled, "the resumed choice reaches completion");
        let wanted = if answer == FirstSyncAnswer::UseThis {
            &ours
        } else {
            &theirs
        };
        assert_eq!(&std::fs::read(root.join(&scene_path)).unwrap(), wanted);
        let copies = after.project().conflicts_list().unwrap();
        assert_eq!(
            copies.len(),
            usize::from(answer != FirstSyncAnswer::UseThis)
        );
        for copy in copies {
            assert_eq!(
                std::fs::read(root.join(".kalem/conflicts").join(copy.id)).unwrap(),
                ours
            );
        }
    }
}

#[test]
fn first_sync_remote_replacement_cleans_only_proven_redundant_recovery_bytes() {
    use kalem_sync_engine::model::{B3, Ident, IdentOf};
    use kalem_sync_engine::plan::FirstSyncAnswer;
    use kalem_sync_engine::remote::{Cond, Fault, RemoteOp, Reply};
    use kalem_sync_engine::vault::{Opened, open, seal_file};

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Boundary {
        LostTomb,
        FailedReplacement,
        LostReplacement,
        CompetingReplacement,
        NewComparison,
    }

    for boundary in [
        Boundary::LostTomb,
        Boundary::FailedReplacement,
        Boundary::LostReplacement,
        Boundary::CompetingReplacement,
        Boundary::NewComparison,
    ] {
        let rig = rig(RigOpts::default());
        let (tmp, remote_root, project, id) = book("Kitab");
        let path = project.shared().sync_node_path(&id).unwrap();
        drop(project);
        push_from(&remote_root, &rig.remote_dir);
        let root = tmp.path().join("other");
        copy_tree(&remote_root, &root);
        let new_id = "bftm4y7q";
        let ours = std::fs::read_to_string(root.join(&path))
            .unwrap()
            .replace(&id, new_id)
            .replace("Hujan turun.", "Tulisanku.");
        std::fs::write(root.join(&path), &ours).unwrap();
        let key_for = |id| test_keys(RPID).key_of(&path, &IdentOf::Id(Ident::parse(id).unwrap()));
        let old_key = key_for(&id);
        let new_key = key_for(new_id);
        let state_path = tmp.path().join("state.json");
        let fresh = super::worker::fresh_state(DeviceId::parse("devbbbbb").unwrap());
        let open_driver = |state| open_backed_driver(&root, &state_path, &rig.remote_dir, state);
        let mut before = open_driver(fresh);
        let mut remote = DirRemote::open(&rig.remote_dir, RPID, Dialect::Hosted);
        let keys = test_keys(RPID);
        let Ok(Reply::Object { body, .. }) = remote.exec(&RemoteOp::Get {
            key: old_key.clone(),
        }) else {
            panic!("original file exists");
        };
        let Ok(Opened::File(original)) = open(&keys, &old_key, body.bytes()) else {
            panic!("original file opens");
        };
        let mut interrupted = false;
        for time in 0..100 {
            let now = Millis::from_u64(time * 31_000);
            match before.next(now) {
                Next::Ask(Ask::FirstSync { n: 1 }) => {
                    assert!(before.accept_first_sync(FirstSyncAnswer::UseThis));
                }
                Next::Ask(_) => panic!("unexpected question"),
                Next::Remote(op) => {
                    if let RemoteOp::Put { key, .. } = &op {
                        if key == &old_key && boundary == Boundary::LostTomb {
                            assert!(matches!(remote.exec(&op), Ok(Reply::Stored { .. })));
                            interrupted = true;
                            break;
                        }
                        if key == &new_key {
                            if boundary == Boundary::LostReplacement {
                                assert!(matches!(remote.exec(&op), Ok(Reply::Stored { .. })));
                            }
                            before.finish(now, Err(Fault::Lost));
                            interrupted = true;
                            break;
                        }
                    }
                    before.finish(now, remote.exec(&op));
                }
                Next::Wait(_) => {}
            }
        }
        assert!(interrupted, "the test reached its request boundary");
        drop(before);
        let staged: Vec<_> = std::fs::read_dir(root.join(".kalem/recovery/first-sync"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_none())
            .collect();
        assert_eq!(staged.len(), 1);
        assert_eq!(std::fs::read_to_string(&staged[0]).unwrap(), ours);
        assert_eq!(
            matches!(
                remote.exec(&RemoteOp::Get {
                    key: new_key.clone()
                }),
                Ok(Reply::Object { .. })
            ),
            boundary == Boundary::LostReplacement,
        );
        let Ok(Reply::Object {
            body,
            version: tomb_version,
            ..
        }) = remote.exec(&RemoteOp::Get {
            key: old_key.clone(),
        })
        else {
            panic!("the original key now holds a tombstone");
        };
        assert!(matches!(
            open(&test_keys(RPID), &old_key, body.bytes()),
            Ok(Opened::Tomb(_))
        ));
        let competitor = ours.replace("Tulisanku.", "Competing words.");
        if boundary == Boundary::CompetingReplacement {
            let mut meta = original.meta.clone();
            meta.ident = Ident::parse(new_id);
            meta.blake3 = B3::of(competitor.as_bytes());
            meta.size = competitor.len() as u64;
            meta.stamp.counter += 100;
            let body = seal_file(&keys, &new_key, &meta, competitor.as_bytes()).unwrap();
            assert!(matches!(
                remote.exec(&RemoteOp::Put {
                    epoch: None,
                    key: new_key.clone(),
                    body,
                    cond: Cond::IfNoneMatchAny,
                }),
                Ok(Reply::Stored { .. })
            ));
        }
        if boundary == Boundary::NewComparison {
            let renewed = std::str::from_utf8(&original.content)
                .unwrap()
                .replace("Hujan turun.", "New remote words.");
            let mut meta = original.meta;
            meta.blake3 = B3::of(renewed.as_bytes());
            meta.size = renewed.len() as u64;
            meta.stamp.counter += 100;
            let body = seal_file(&keys, &old_key, &meta, renewed.as_bytes()).unwrap();
            assert!(matches!(
                remote.exec(&RemoteOp::Put {
                    epoch: None,
                    key: old_key.clone(),
                    body,
                    cond: Cond::IfMatch(tomb_version),
                }),
                Ok(Reply::Stored { .. })
            ));
        } else {
            std::fs::remove_file(root.join(&path)).unwrap();
        }

        let state = store::read_vault(&StdFs, &state_path).unwrap().unwrap();
        let mut recovered = open_driver(state);
        let mut reasked = false;
        for time in 101..175 {
            let now = Millis::from_u64(time * 31_000);
            match recovered.next(now) {
                Next::Ask(Ask::FirstSync { n: 1 }) if boundary == Boundary::NewComparison => {
                    reasked = true;
                    break;
                }
                Next::Ask(_) => panic!("the same staged replacement resumes for {boundary:?}"),
                Next::Remote(op) => recovered.finish(now, remote.exec(&op)),
                Next::Wait(_) if recovered.engine().state().first_sync.is_none() => break,
                Next::Wait(_) => {}
            }
        }
        assert_eq!(reasked, boundary == Boundary::NewComparison);
        let sidecar = staged[0].with_extension("json");
        if matches!(
            boundary,
            Boundary::CompetingReplacement | Boundary::NewComparison
        ) {
            assert_eq!(std::fs::read_to_string(&staged[0]).unwrap(), ours);
            assert!(sidecar.is_file());
        } else {
            assert!(
                !staged[0].exists(),
                "confirmed recovery bytes are removed for {boundary:?}"
            );
            assert!(!sidecar.exists());
        }
        if boundary == Boundary::NewComparison {
            continue;
        }
        let Ok(Reply::Object { body, .. }) = remote.exec(&RemoteOp::Get {
            key: new_key.clone(),
        }) else {
            panic!("the staged replacement uploaded");
        };
        let Ok(Opened::File(file)) = open(&test_keys(RPID), &new_key, body.bytes()) else {
            panic!("the replacement is readable");
        };
        let wanted = if boundary == Boundary::CompetingReplacement {
            &competitor
        } else {
            &ours
        };
        assert_eq!(file.content.as_slice(), wanted.as_bytes());
    }
}

#[test]
fn vault_answers_check_the_question_open_handle_and_current_account() {
    use super::super::worker::AnswerSubmission;

    let rig = rig(RigOpts::default());
    let (_remote, remote_root, remote_project, id) = book("Kitab");
    drop(remote_project);
    push_from(&remote_root, &rig.remote_dir);
    let tmp = tempfile::tempdir().unwrap();
    let make_local = |name| {
        let root = tmp.path().join(name);
        copy_tree(&remote_root, &root);
        let mut local = Project::open(&root).unwrap();
        write_scene(
            &mut local,
            &id,
            "Different local words.
",
        );
        local
    };
    let a = make_local("a");
    let b = make_local("b");
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    let open = |project: &Project| {
        handle.send(Msg::Open {
            shared: project.shared(),
            account: ACCOUNT.into(),
            rpid: RPID.into(),
            key: None,
            saw_state: None,
            revive: false,
        });
        assert!(
            rig.host
                .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::FirstSync { .. })))
        );
        let Some(SyncAsk::FirstSync { question, .. }) = rig.host.snapshot().ask else {
            unreachable!()
        };
        question
    };
    let earlier = open(&a);
    assert!(handle.drain(&a.shared()));
    assert!(rig.host.wait_snapshot(|s| s.ask.is_none()));
    let standing = open(&b);
    assert_ne!(earlier, standing);
    let rel = b.shared().sync_node_path(&id).unwrap();
    let disk = b.root().join(rel);
    let ours = std::fs::read(&disk).unwrap();
    let send = |project: &Project, question, submission| {
        handle.send(Msg::Answer(AnswerSubmission {
            id: SyncAskId::FirstSync,
            choice: SyncChoice::KeepBoth,
            worker_session: rig.host.snapshot().worker_session,
            question,
            submission,
            shared: Some(project.shared()),
        }));
    };
    let refused = |question, submission| {
        assert!(rig.host.wait_snapshot(|s| s.answer_done
            == Some(SyncAnswerDone {
                question,
                submission,
                result: SyncAnswerResult::RefusedStale,
            })));
        assert_eq!(std::fs::read(&disk).unwrap(), ours);
    };
    send(&b, earlier, 1);
    refused(earlier, 1);
    send(&a, standing, 2);
    refused(standing, 2);
    assert!(
        matches!(rig.host.snapshot().ask, Some(SyncAsk::FirstSync { question, .. }) if question == standing)
    );

    let entered = arm_gate(&rig.host);
    rig.host.clock.advance(601_000);
    handle.send(Msg::Retry);
    entered
        .recv_timeout(PATIENCE)
        .expect("the old vault is in a request");
    send(&b, standing, 3);
    sign_in(&handle, ACCOUNT_Y);
    release_gate(&rig.host);
    refused(standing, 3);
    assert!(rig.host.wait_snapshot(|s| s.ask.is_none()));
    rig.host.slot.shutdown();
}

fn download_provisional_fixture(rig: &Rig, handle: &Handle, root: &Path) {
    use crate::core::sync_model::SyncFetch;
    let book = handle.book_handle(ACCOUNT, RPID);
    handle.send(Msg::FetchBook {
        book: handle.book(&book),
        folder: root.to_string_lossy().into_owned(),
    });
    assert!(
        rig.host
            .wait_snapshot(|s| matches!(s.fetch, SyncFetch::Ready { .. }))
    );
}

fn downloaded_binding(host: &Host, root: &Path) -> store::Binding {
    store::binding_of(&StdFs, &host.paths, ACCOUNT, &store::root_key(root))
        .unwrap()
        .unwrap()
}

#[test]
fn provisional_fetched_book_installs_and_reopens_during_a_scripted_history_hold() {
    use crate::sync::bind;
    let rig = rig(RigOpts::default());
    let (tmp, source, project, scene) = book("Kitab");
    let id = project.shared().sync_book().0;
    project.close().unwrap();
    push_from(&source, &rig.remote_dir);
    let root = tmp.path().join("fetched");
    {
        let mut seen = rig.host.seen.lock().unwrap();
        seen.project_id = Some(id);
        seen.scripted_history_head = true;
    }
    let handle = rig.host.start();
    sign_in(&handle, ACCOUNT);
    download_provisional_fixture(&rig, &handle, &root);
    let state_path = rig.host.paths.vault(ACCOUNT, RPID).unwrap();
    assert!(
        !state_path.exists(),
        "fetch writes only the book marker and binding"
    );
    let (bound, opened) = bind::open(&handle, &root);
    let bound = bound.unwrap();
    assert!(!bound.saw_state);
    let mut book = opened.unwrap();
    bind::drive(&handle, &book.shared(), &bound);
    assert!(wait_for(Duration::from_secs(5), || book
        .doc_read(&scene)
        .is_ok()));
    assert!(book.shared().awaits_first_sync());
    assert!(wait_for(Duration::from_secs(5), || rig
        .host
        .count("HistoryGet")
        > 0));
    let state = || {
        store::read_vault(&crate::core::fs::StdFs, &state_path)
            .unwrap()
            .unwrap()
    };
    assert!(state().provisional);
    let binding = downloaded_binding(&rig.host, &root);
    assert!(binding.history.is_none());
    assert_eq!(serde_json::to_value(&binding).unwrap()["fetched"], true);
    assert!(!binding.settled);
    assert_eq!(book.doc_read(&scene).unwrap().body, "Hujan turun.\n");
    write_scene(&mut book, &scene, "A local edit during History.\n");
    let new = add_scene(
        &mut book,
        "New scene",
        "A new local scene during History.\n",
    );
    assert!(handle.drain(&book.shared()));
    book.close().unwrap();
    assert!(state().provisional);
    assert_eq!(rig.host.count("Put"), 0);
    assert_eq!(rig.host.count("UploadCreate"), 0);
    assert!(rig.host.snapshot().ask.is_none());

    use kalem_sync_engine::meta::{FileMeta, RULE};
    use kalem_sync_engine::model::{B3, Ident, IdentOf, Stamp};
    use kalem_sync_engine::remote::Cond;

    let arriving = "s1scene2";
    let path = "manuscript/New remote.md";
    let ident = Ident::parse(arriving).unwrap();
    let body = b"---\nid: s1scene2\n---\nA scene from Sync.\n";
    let keys = test_keys(RPID);
    let key = keys.key_of(path, &IdentOf::Id(ident.clone()));
    let seal = kalem_sync_engine::vault::seal_file(
        &keys,
        &key,
        &FileMeta {
            path: path.into(),
            stamp: Stamp {
                device: DeviceId::parse("devxxxxx").unwrap(),
                counter: 100,
            },
            base: None,
            size: body.len() as u64,
            blake3: B3::of(body),
            deflate: false,
            blob: None,
            ident: Some(ident),
            rule: RULE,
        },
        body,
    )
    .unwrap();
    let mut remote = DirRemote::open(&rig.remote_dir, RPID, Dialect::Hosted);
    assert!(matches!(
        remote.exec(&RemoteOp::Put {
            key,
            body: seal,
            cond: Cond::IfNoneMatchAny,
            epoch: None,
        }),
        Ok(Reply::Stored { .. })
    ));
    let (bound, reopened) = bind::open(&handle, &root);
    let bound = bound.unwrap();
    assert!(bound.saw_state);
    let reopened = reopened.unwrap();
    assert!(reopened.shared().awaits_first_sync());
    assert_eq!(
        reopened.doc_read(&scene).unwrap().body,
        "A local edit during History.\n"
    );
    assert_eq!(
        reopened.doc_read(&new).unwrap().body,
        "A new local scene during History.\n"
    );
    rig.host.clock.advance(61_000);
    bind::drive(&handle, &reopened.shared(), &bound);
    assert!(wait_for(Duration::from_secs(5), || reopened
        .doc_read(arriving)
        .is_ok()));
    assert!(reopened.shared().awaits_first_sync());
    assert!(state().provisional);
    assert_eq!(rig.host.count("Put"), 0);
    assert_eq!(rig.host.count("UploadCreate"), 0);
    assert!(rig.host.snapshot().ask.is_none());
    rig.host.slot.shutdown();
}

#[test]
fn provisional_only_a_fresh_unsettled_download_can_take_the_history_offer() {
    use crate::sync::bind;
    for case in ["join", "settled", "existing", "lost", "no head"] {
        let rig = rig(RigOpts::default());
        let (tmp, source, project, scene) = book("Kitab");
        let id = project.shared().sync_book().0;
        project.close().unwrap();
        push_from(&source, &rig.remote_dir);
        let root = tmp.path().join("copy");
        {
            let mut seen = rig.host.seen.lock().unwrap();
            seen.project_id = Some(id.clone());
            seen.scripted_history_head = case != "no head";
        }
        let handle = rig.host.start();
        sign_in(&handle, ACCOUNT);
        download_provisional_fixture(&rig, &handle, &root);
        let fs = &crate::core::fs::StdFs;
        let binding = downloaded_binding(&rig.host, &root);
        assert_eq!(
            serde_json::to_value(&binding).unwrap()["fetched"],
            true,
            "{case}: download marked the binding"
        );
        let path = rig.host.paths.bindings(ACCOUNT).unwrap();
        let mut file: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let binding = &mut file["bindings"][store::root_key(&root)];
        if case == "join" {
            binding["fetched"] = false.into();
        }
        if case == "settled" {
            binding["settled"] = true.into();
        }
        std::fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();
        let state_path = rig.host.paths.vault(ACCOUNT, RPID).unwrap();
        if case == "existing" {
            store::write_vault(
                fs,
                &state_path,
                worker::fresh_state(DeviceId::parse("devxxxxx").unwrap())
                    .to_json()
                    .as_bytes(),
            )
            .unwrap();
        } else if case == "lost" {
            store::write_vault(fs, &state_path, b"lost state").unwrap();
        }
        let (bound, opened) = bind::open(&handle, &root);
        let bound = bound.unwrap();
        assert_eq!(bound.saw_state, case == "existing");
        let book = opened.unwrap();
        bind::drive(&handle, &book.shared(), &bound);
        if case == "no head" {
            assert!(
                rig.host
                    .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.last_settled.is_some()))
            );
            assert!(book.doc_read(&scene).is_ok());
            let binding = downloaded_binding(&rig.host, &root);
            assert!(binding.settled && binding.history.is_none());
        } else {
            assert!(wait_for(Duration::from_secs(5), || rig
                .host
                .count("HistoryGet")
                > 0));
            assert!(book.doc_read(&scene).is_err(), "{case} cannot install");
            assert_eq!(rig.host.count("Put"), 0);
            assert!(rig.host.snapshot().ask.is_none());
        }
        let state = store::read_vault(fs, &state_path).unwrap().unwrap();
        assert!(!state.provisional, "{case}");
        assert!(
            !std::fs::read_to_string(&state_path)
                .unwrap()
                .contains(r#""provisional""#)
        );
        rig.host.slot.shutdown();
    }
}
