use super::*;

#[test]
fn the_books_list_mints_handles_and_names_no_vault() {
    let (vault_a, vault_b, vault_c, vault_empty) = (id('v'), id('w'), id('x'), id('y'));
    let rig = lane_rig(move |seen| {
        if seen.method == "GET" && seen.path.starts_with("/v1/vaults?") {
            return Answer::json(
                200,
                &vaults_json(&[
                    vault_a.clone(),
                    vault_b.clone(),
                    vault_c.clone(),
                    vault_empty.clone(),
                ]),
            );
        }
        if seen.method == "GET" && seen.path.ends_with("/o/k/project") {
            if seen.path.contains(&vault_a) {
                return kproject_answer(&vault_a, "Ferry");
            }
            if seen.path.contains(&vault_b) {
                return kproject_answer(&vault_b, "Harbour");
            }
            if seen.path.contains(&vault_c) {
                return kproject_answer_with_id(&vault_c, "Ferry", "other-ferry", &KEY_BYTES);
            }
            return Answer::json(404, r#"{"error":"not_found"}"#);
        }
        panic!("unexpected {} {}", seen.method, seen.path)
    });
    rig.seed(w::ACCOUNT);
    let home = tempfile::tempdir().unwrap();
    let root_a = home.path().join("ferry");
    std::fs::create_dir_all(&root_a).unwrap();
    store::bind(
        rig.rig.host.store_fs.as_ref(),
        &rig.rig.host.paths,
        w::ACCOUNT,
        &store::root_key(&root_a),
        store::Binding {
            rpid: id('v'),
            project_id: "book-Ferry".into(),
            off: false,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
    let root_b = home.path().join("harbour");
    std::fs::create_dir_all(&root_b).unwrap();
    store::bind(
        rig.rig.host.store_fs.as_ref(),
        &rig.rig.host.paths,
        w::ACCOUNT,
        &store::root_key(&root_b),
        store::Binding {
            rpid: id('w'),
            project_id: "book-Harbour".into(),
            off: true,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
    let (handle, lane) = rig.start();
    let out = lane.call(Req::Books).expect("the listing answers");
    let Reply::Books(SyncBooks::Listed { books, partial }) = out else {
        panic!("the books list");
    };
    assert!(!partial);
    assert_eq!(books.len(), 3, "the vault with no k/project is skipped");
    assert_eq!(
        books
            .iter()
            .map(|book| book.title.as_deref())
            .collect::<Vec<_>>(),
        [Some("Ferry"), Some("Harbour"), Some("Ferry")]
    );
    assert!(
        books.iter().all(|book| book.unreadable.is_none()),
        "opened titles read"
    );
    assert_eq!(books[0].project_id.as_deref(), Some("book-Ferry"));
    assert_eq!(books[2].project_id.as_deref(), Some("other-ferry"));
    let json = serde_json::to_value(&books).unwrap().to_string();
    for vault in [id('v'), id('w'), id('x'), id('y')] {
        assert!(!json.contains(&vault), "no vault id crosses: {vault}");
    }
    let key_a = store::root_key(&root_a);
    let key_b = store::root_key(&root_b);
    assert_eq!(books[0].here.as_deref(), Some(key_a.as_str()));
    assert!(books[0].on, "bound and on");
    assert_eq!(books[1].here.as_deref(), Some(key_b.as_str()));
    assert!(!books[1].on, "bound but turned off");
    assert_eq!(books[2].here, None, "not bound here");
    assert!(!books[2].on);
    for (book, vault) in books.iter().zip([id('v'), id('w'), id('x')]) {
        assert_eq!(
            handle.book(&book.handle),
            Some((w::ACCOUNT.to_owned(), vault)),
            "each handle maps back"
        );
    }
    assert_eq!(kproject_gets(&rig).len(), 4, "one read per vault, once");
    let out = lane.call(Req::Books).expect("the listing answers");
    let Reply::Books(SyncBooks::Listed {
        books: again,
        partial,
    }) = out
    else {
        panic!("the books list");
    };
    assert!(!partial);
    assert_eq!(
        again.iter().map(|book| &book.handle).collect::<Vec<_>>(),
        books.iter().map(|book| &book.handle).collect::<Vec<_>>(),
        "the same handles"
    );
    assert_eq!(again, books, "cached rows keep their project IDs");
    let gets = kproject_gets(&rig);
    assert_eq!(gets.len(), 5, "only the skipped vault is reread");
    assert!(gets[4].contains(&id('y')), "the skipped vault is retried");
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_listed_book_downloads_by_its_handle() {
    let vault = id('v');
    let rig = lane_rig(move |seen| {
        if seen.method == "GET" && seen.path.starts_with("/v1/vaults?") {
            return Answer::json(200, &vaults_json(std::slice::from_ref(&vault)));
        }
        if seen.method == "GET" && seen.path.ends_with("/o/k/project") {
            return kproject_answer(&vault, "Ferry");
        }
        panic!("unexpected {} {}", seen.method, seen.path)
    });
    rig.seed(w::ACCOUNT);
    let (handle, lane) = rig.start();
    let out = lane.call(Req::Books).expect("the listing answers");
    let Reply::Books(SyncBooks::Listed { books, .. }) = out else {
        panic!("the books list");
    };
    assert_eq!(books.len(), 1);
    let home = tempfile::tempdir().unwrap();
    let full = home.path().join("penuh");
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join("isi.txt"), b"x").unwrap();
    let folder = full.to_string_lossy().into_owned();
    handle.send(Msg::FetchBook {
        book: handle.book(&books[0].handle),
        folder: folder.clone(),
    });
    assert!(rig.rig.host.wait_snapshot(|s| matches!(
        &s.fetch,
        SyncFetch::Failed { root, error }
        if *root == folder && error.kind == ErrorKind::AlreadyExists
    )));
    let stranger = SyncBookHandle("b-stranger".into());
    assert!(handle.book(&stranger).is_none());
    handle.send(Msg::FetchBook {
        book: handle.book(&stranger),
        folder: home.path().join("baru").to_string_lossy().into_owned(),
    });
    assert!(rig.rig.host.wait_snapshot(|s| matches!(
        &s.fetch,
        SyncFetch::Failed { error, .. } if error.kind == ErrorKind::NotFound
    )));
    assert!(
        rig.rig.host.seen.lock().unwrap().ops.is_empty(),
        "no download request went out"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_failed_book_read_lists_the_books_so_far_as_partial() {
    let (vault_a, vault_b, vault_c) = (id('v'), id('w'), id('x'));
    let rig = lane_rig(move |seen| {
        if seen.method == "GET" && seen.path.starts_with("/v1/vaults?") {
            return Answer::json(
                200,
                &vaults_json(&[vault_a.clone(), vault_b.clone(), vault_c.clone()]),
            );
        }
        if seen.method == "GET" && seen.path.ends_with("/o/k/project") {
            if seen.path.contains(&vault_a) {
                return kproject_answer(&vault_a, "Ferry");
            }
            return Answer::status(500);
        }
        panic!("unexpected {} {}", seen.method, seen.path)
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let out = lane.call(Req::Books).expect("the listing answers");
    let Reply::Books(SyncBooks::Listed { books, partial }) = out else {
        panic!("the books list");
    };
    assert!(partial, "the failure marks the listing partial");
    assert_eq!(
        books
            .iter()
            .map(|book| book.title.as_deref())
            .collect::<Vec<_>>(),
        [Some("Ferry")],
        "the books so far"
    );
    assert_eq!(
        rig.stub
            .seen()
            .iter()
            .filter(|seen| seen.path.starts_with("/v1/vaults?"))
            .count(),
        1,
        "one vaults GET"
    );
    assert_eq!(
        kproject_gets(&rig).len(),
        2,
        "the failed vault stops the walk"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_unopenable_middle_vault_lists_damaged() {
    let (vault_a, vault_b, vault_c) = (id('v'), id('w'), id('x'));
    let rig = lane_rig(move |seen| {
        if seen.method == "GET" && seen.path.starts_with("/v1/vaults?") {
            return Answer::json(
                200,
                &vaults_json(&[vault_a.clone(), vault_b.clone(), vault_c.clone()]),
            );
        }
        if seen.method == "GET" && seen.path.ends_with("/o/k/project") {
            if seen.path.contains(&vault_a) {
                return kproject_answer(&vault_a, "Ferry");
            }
            if seen.path.contains(&vault_b) {
                return kproject_answer_under(&vault_b, "Harbour", &[0x33; 32]);
            }
            return kproject_answer(&vault_c, "Tide");
        }
        panic!("unexpected {} {}", seen.method, seen.path)
    });
    rig.seed(w::ACCOUNT);
    let (handle, lane) = rig.start();
    let out = lane.call(Req::Books).expect("the listing answers");
    let Reply::Books(SyncBooks::Listed { books, partial }) = out else {
        panic!("the books list");
    };
    assert!(!partial, "one vault's problem is not partial");
    assert_eq!(books.len(), 3, "the vault after it still lists");
    assert_eq!(
        books
            .iter()
            .map(|book| book.title.as_deref())
            .collect::<Vec<_>>(),
        [Some("Ferry"), None, Some("Tide")]
    );
    assert_eq!(
        books[1].unreadable,
        Some(SyncBookUnreadable::Damaged),
        "sealed under another key"
    );
    assert!(
        books[0].unreadable.is_none() && books[2].unreadable.is_none(),
        "opened titles read"
    );
    assert_eq!(
        handle.book(&books[1].handle),
        Some((w::ACCOUNT.to_owned(), id('w'))),
        "the unreadable vault keeps its handle"
    );
    assert_eq!(kproject_gets(&rig).len(), 3, "the walk reads every vault");
    let out = lane.call(Req::Books).expect("the listing answers");
    let Reply::Books(SyncBooks::Listed { books: again, .. }) = out else {
        panic!("the books list");
    };
    assert_eq!(
        again[1].unreadable,
        Some(SyncBookUnreadable::Damaged),
        "still unreadable, still listed"
    );
    let gets = kproject_gets(&rig);
    assert_eq!(gets.len(), 4, "only the unreadable vault is reread");
    assert!(
        gets[3].contains(&id('w')),
        "the unreadable vault is retried"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_newer_format_middle_vault_lists_update_kalem() {
    let (vault_a, vault_b, vault_c) = (id('v'), id('w'), id('x'));
    let rig = lane_rig(move |seen| {
        if seen.method == "GET" && seen.path.starts_with("/v1/vaults?") {
            return Answer::json(
                200,
                &vaults_json(&[vault_a.clone(), vault_b.clone(), vault_c.clone()]),
            );
        }
        if seen.method == "GET" && seen.path.ends_with("/o/k/project") {
            if seen.path.contains(&vault_a) {
                return kproject_answer(&vault_a, "Ferry");
            }
            if seen.path.contains(&vault_b) {
                return kproject_newer_answer(&vault_b, "Harbour");
            }
            return kproject_answer(&vault_c, "Tide");
        }
        panic!("unexpected {} {}", seen.method, seen.path)
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let out = lane.call(Req::Books).expect("the listing answers");
    let Reply::Books(SyncBooks::Listed { books, partial }) = out else {
        panic!("the books list");
    };
    assert!(!partial, "one vault's format is not partial");
    assert_eq!(books.len(), 3, "the vault after it still lists");
    assert_eq!(books[1].title, None, "no title without the newer read");
    assert_eq!(
        books[1].unreadable,
        Some(SyncBookUnreadable::UpdateKalem),
        "sealed by a newer Kalem"
    );
    assert_eq!(kproject_gets(&rig).len(), 3, "the walk reads every vault");
    rig.rig.host.slot.shutdown();
}

#[test]
fn removing_a_book_needs_the_password_and_unbinds() {
    let deletes = Arc::new(Mutex::new(0usize));
    let rig = lane_rig({
        let deletes = Arc::clone(&deletes);
        move |seen| {
            if seen.method == "GET" && seen.path.starts_with("/v1/vaults?") {
                return Answer::json(200, &vaults_json(std::slice::from_ref(&w::RPID.to_owned())));
            }
            if seen.method == "GET" && seen.path.ends_with("/o/k/project") {
                return kproject_answer(w::RPID, "Kitab");
            }
            if seen.method == "POST" && seen.path == "/v1/auth/params" {
                return Answer::json(200, &params_json(&SALT));
            }
            if seen.method == "POST" && seen.path.ends_with("/delete") {
                let mut deletes = deletes.lock().unwrap();
                *deletes += 1;
                return match *deletes {
                    1 => Answer::json(401, r#"{"error":"bad_credentials"}"#),
                    2 => Answer::json(202, r#"{"purgeOn":1799707200000}"#),
                    _ => Answer::json(404, r#"{"error":"not_found"}"#),
                };
            }
            panic!("unexpected {} {}", seen.method, seen.path)
        }
    });
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let (handle, lane) = rig.start();
    let (_tmp, root, project, _scene) = w::book("Kitab");
    let key = store::root_key(&root);
    store::bind(
        rig.rig.host.store_fs.as_ref(),
        &rig.rig.host.paths,
        w::ACCOUNT,
        &key,
        store::Binding {
            rpid: w::RPID.to_owned(),
            project_id: "book-Kitab".into(),
            off: false,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
    w::open_and_settle_on(&handle, &rig.rig.host, &project);
    let out = lane.call(Req::Books).expect("the listing answers");
    let Reply::Books(SyncBooks::Listed { books, .. }) = out else {
        panic!("the books list");
    };
    assert_eq!(books.len(), 1);
    let listed = books[0].handle.clone();
    let purge = 1_799_707_200_000u64;
    let at = rig.stub.seen().len();
    for stranger in [
        SyncBookHandle("b-stranger".into()),
        handle.book_handle("qotheraccount", w::RPID),
    ] {
        let out = lane
            .call(Req::BookRemove {
                handle: stranger,
                password: Zeroizing::new(PASSWORD.into()),
            })
            .expect("the remove answers");
        assert!(
            matches!(out, Reply::BookRemove(SyncBookRemove::Unknown)),
            "an unknown handle answers unknown"
        );
    }
    assert_eq!(rig.stub.seen().len(), at, "no request for unknown handles");
    let out = lane
        .call(Req::BookRemove {
            handle: listed.clone(),
            password: Zeroizing::new("salah-sandi-pasti-99".into()),
        })
        .expect("the remove answers");
    assert!(
        matches!(out, Reply::BookRemove(SyncBookRemove::BadCredentials)),
        "the wrong password refuses"
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        matches!(
            store::lookup_key(
                rig.rig.host.store_fs.as_ref(),
                &rig.rig.host.paths,
                &key,
                Some(w::ACCOUNT),
            ),
            store::Lookup::Bound(_)
        ),
        "the binding stays"
    );
    assert!(
        handle.snapshot().book.is_some(),
        "the driver is still driven"
    );
    let before = tree_snapshot(&root);
    let out = lane
        .call(Req::BookRemove {
            handle: listed.clone(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the remove answers");
    assert!(
        matches!(
            out,
            Reply::BookRemove(SyncBookRemove::Removed { purge_on })
            if purge_on == purge
        ),
        "removed with the purge day"
    );
    assert!(rig.rig.host.wait_snapshot(|s| s.book.is_none()));
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        matches!(
            store::lookup_key(
                rig.rig.host.store_fs.as_ref(),
                &rig.rig.host.paths,
                &key,
                Some(w::ACCOUNT),
            ),
            store::Lookup::Unbound
        ),
        "the binding is gone"
    );
    let dir = rig.rig.host.paths.account(w::ACCOUNT).unwrap();
    let retired: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| entry.ok().map(|entry| entry.file_name()))
        .filter(|name| {
            name.to_string_lossy()
                .starts_with(&format!("{}.json.retired-", w::RPID))
        })
        .collect();
    assert_eq!(retired.len(), 1, "the state retired aside, never deleted");
    assert_eq!(tree_snapshot(&root), before, "the folder is untouched");
    let out = lane
        .call(Req::BookRemove {
            handle: listed,
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the remove answers");
    assert!(
        matches!(out, Reply::BookRemove(SyncBookRemove::Gone)),
        "the vault is gone"
    );
    assert_eq!(*deletes.lock().unwrap(), 3, "three deletes went out");
    assert_eq!(
        rig.stub
            .seen()
            .iter()
            .filter(|seen| seen.path == "/v1/auth/params")
            .count(),
        3,
        "one params per attempt, none for unknown handles"
    );
    project.close().unwrap();
    rig.rig.host.slot.shutdown();
}

#[test]
fn book_remove_refuses_params_below_the_pin() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", path) if path.starts_with("/v1/vaults?") => {
            Answer::json(200, &vaults_json(std::slice::from_ref(&w::RPID.to_owned())))
        }
        ("GET", path) if path.ends_with("/o/k/project") => kproject_answer(w::RPID, "Kitab"),
        ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let pins = kalem_sync_engine::hosted::auth::pin_accepted(
        &kalem_sync_engine::hosted::auth::Pins::empty(),
        LOGIN_A,
        &kalem_sync_engine::crypto::kdf::KdfParams::new("argon2id", 19, 131_072, 4, 4)
            .expect("above the floor"),
    )
    .expect("a pin");
    store::write_pins(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths, &pins).unwrap();
    let (handle, lane) = rig.start();
    let out = lane.call(Req::Books).expect("the listing answers");
    let Reply::Books(SyncBooks::Listed { books, .. }) = out else {
        panic!("the books list");
    };
    let out = lane
        .call(Req::BookRemove {
            handle: books[0].handle.clone(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the remove answers");
    assert!(
        matches!(out, Reply::BookRemove(SyncBookRemove::KdfRefused)),
        "params below the pin refuse"
    );
    assert!(
        !rig.stub
            .seen()
            .iter()
            .any(|seen| seen.path.ends_with("/delete")),
        "no delete went out"
    );
    assert!(
        handle.book(&books[0].handle).is_some(),
        "the handle still maps"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn sizes_sum_the_live_plaintext_and_the_store() {
    let rig = lane_rig(|seen| panic!("nothing is sent: {} {}", seen.method, seen.path));
    rig.seed(w::ACCOUNT);
    let (handle, lane) = rig.start();
    let (_tmp, root, project, _scene) = w::book("Kitab");
    let key = store::root_key(&root);
    store::bind(
        rig.rig.host.store_fs.as_ref(),
        &rig.rig.host.paths,
        w::ACCOUNT,
        &key,
        store::Binding {
            rpid: w::RPID.to_owned(),
            project_id: "book-Kitab".into(),
            off: false,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
    let mut state = super::worker::fresh_state(DeviceId::parse("aaaaaaaa").unwrap());
    let entry = |path: &str, base: Base| Entry {
        path: path.to_owned(),
        version: Version::new("1".to_owned()),
        stamp: Stamp {
            counter: 1,
            device: DeviceId::parse("bbbbbbbb").unwrap(),
        },
        base,
        ident: None,
        sealed_size: None,
    };
    state.entries.insert(
        Key::parse(&format!("f/b{}", "a".repeat(25))).unwrap(),
        entry(
            "manuscript/a.md",
            Base::Live {
                blake3: B3::of(b"a"),
                size: 10,
            },
        ),
    );
    state.entries.insert(
        Key::parse(&format!("f/c{}", "a".repeat(25))).unwrap(),
        entry(
            "manuscript/b.md",
            Base::Live {
                blake3: B3::of(b"b"),
                size: 20,
            },
        ),
    );
    state.entries.insert(
        Key::parse(&format!("f/d{}", "a".repeat(25))).unwrap(),
        entry("manuscript/gone.md", Base::Tomb),
    );
    let state_path = rig.rig.host.paths.vault(w::ACCOUNT, w::RPID).unwrap();
    store::write_vault(
        rig.rig.host.store_fs.as_ref(),
        &state_path,
        state.to_json().as_bytes(),
    )
    .unwrap();
    let git = root.join(".git");
    std::fs::create_dir_all(git.join("objects/pack")).unwrap();
    std::fs::write(git.join("HEAD"), b"ref: refs/heads/main\n").unwrap();
    std::fs::write(git.join("objects/pack/big.pack"), vec![7u8; 100]).unwrap();
    let head_len = std::fs::metadata(git.join("HEAD")).unwrap().len();
    let out = lane
        .call(Req::Sizes {
            root: Some(root.clone()),
            git_dir: Some(git.clone()),
        })
        .expect("the sizes answer");
    let Reply::Sizes(sizes) = out else {
        panic!("the sizes answer");
    };
    assert_eq!(sizes.book, Some(30), "the live plaintext adds up");
    assert_eq!(sizes.history, Some(head_len + 100), "the store adds up");
    assert!(rig.stub.seen().is_empty(), "no request");
    assert!(handle.snapshot().book.is_none(), "nothing drives");
    project.close().unwrap();
    rig.rig.host.slot.shutdown();
}

#[test]
fn sizes_answer_null_without_a_synced_book() {
    let rig = lane_rig(|seen| panic!("nothing is sent: {} {}", seen.method, seen.path));
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let home = tempfile::tempdir().unwrap();
    let loose = home.path().join("loose");
    let loose_git = loose.join(".git");
    std::fs::create_dir_all(&loose_git).unwrap();
    std::fs::write(loose_git.join("HEAD"), b"ref: refs/heads/main\n").unwrap();
    let out = lane
        .call(Req::Sizes {
            root: Some(loose),
            git_dir: Some(loose_git),
        })
        .expect("the sizes answer");
    let Reply::Sizes(sizes) = out else {
        panic!("the sizes answer");
    };
    assert_eq!(sizes.book, None, "unbound: no book");
    assert_eq!(sizes.history, None, "unbound: no history either");
    let root = home.path().join("bound");
    std::fs::create_dir_all(&root).unwrap();
    let key = store::root_key(&root);
    store::bind(
        rig.rig.host.store_fs.as_ref(),
        &rig.rig.host.paths,
        w::ACCOUNT,
        &key,
        store::Binding {
            rpid: w::RPID.to_owned(),
            project_id: "book-bound".into(),
            off: false,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
    let git = root.join(".git");
    std::fs::create_dir_all(&git).unwrap();
    std::fs::write(git.join("HEAD"), b"ref: refs/heads/main\n").unwrap();
    let head_len = std::fs::metadata(git.join("HEAD")).unwrap().len();
    let out = lane
        .call(Req::Sizes {
            root: Some(root.clone()),
            git_dir: Some(git.clone()),
        })
        .expect("the sizes answer");
    let Reply::Sizes(sizes) = out else {
        panic!("the sizes answer");
    };
    assert_eq!(sizes.book, None, "no state: null, not zero");
    assert_eq!(sizes.history, Some(head_len), "the store still reads");
    let state_path = rig.rig.host.paths.vault(w::ACCOUNT, w::RPID).unwrap();
    std::fs::create_dir_all(state_path.parent().unwrap()).unwrap();
    std::fs::write(&state_path, b"{\"format\":1,").unwrap();
    let out = lane
        .call(Req::Sizes {
            root: Some(root.clone()),
            git_dir: Some(git),
        })
        .expect("the sizes answer");
    let Reply::Sizes(sizes) = out else {
        panic!("the sizes answer");
    };
    assert_eq!(sizes.book, None, "a torn state is no book");
    let out = lane
        .call(Req::Sizes {
            root: None,
            git_dir: None,
        })
        .expect("the sizes answer");
    let Reply::Sizes(sizes) = out else {
        panic!("the sizes answer");
    };
    assert_eq!(sizes.book, None);
    assert_eq!(sizes.history, None);
    assert!(rig.stub.seen().is_empty(), "no request");
    rig.rig.host.slot.shutdown();
}

#[test]
fn the_report_context_holds_no_free_text() {
    let rig = lane_rig(|seen| {
        assert_eq!(seen.path, "/v1/devices");
        Answer::json(401, r#"{"error":"unauthorized"}"#)
    });
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, "MARKER-LOGIN-5k1");
    let (handle, lane) = rig.start();
    let (_tmp, _root, project, _scene) = w::book("Kitab");
    w::open_and_settle_on(&handle, &rig.rig.host, &project);
    assert!(rig.rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    let (_tmp2, root2, project2, _scene2) = w::book("Kitab Kedua");
    let id2 = project2.shared().sync_book().0;
    rig.rig.host.seen.lock().unwrap().found = Some((id2, id('j'), "MARKER-TITLE-7q2".into()));
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root2),
        book: Some(OpenBook {
            shared: project2.shared(),
            project_id: project2.shared().sync_book().0,
            title: project2.shared().sync_book().1,
        }),
    });
    assert!(
        rig.rig.host.wait_snapshot(|s| matches!(
            &s.ask,
            Some(SyncAsk::JoinExisting { title, .. }) if title == "MARKER-TITLE-7q2"
        )),
        "the join question stands with its marker title"
    );
    let folder = _tmp.path().join("MARKER-PATH-3x9").join("new");
    handle.send(Msg::FetchBook {
        book: None,
        folder: folder.to_string_lossy().into_owned(),
    });
    assert!(
        rig.rig.host.wait_snapshot(|s| matches!(
            &s.fetch,
            SyncFetch::Failed { root, .. } if root.contains("MARKER-PATH-3x9")
        )),
        "the failed download keeps its marker folder"
    );
    std::thread::sleep(Duration::from_millis(500));
    let err = lane.call(Req::Devices).err().expect("the stop errors");
    assert_eq!(err.kind, ErrorKind::Busy);
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.stop == Some(SyncStop::Unauthorized)),
        "the stop shows"
    );
    let out = lane.call(Req::ReportContext).expect("the context answers");
    let Reply::ReportContext(context) = out else {
        panic!("the context answers");
    };
    let json = serde_json::to_value(&context).unwrap();
    assert!(
        !json.to_string().contains("MARKER-"),
        "no marker crosses: {json}"
    );
    let allowed = [
        "version",
        "platform",
        "run",
        "stop",
        "notice_code",
        "stage",
        "pause",
        "keys",
        "signed_in",
        "books",
        "live_off",
        "kind",
        "reason",
        "code",
        "n",
        "status",
        "app",
        "2c1-test",
        "windows",
        "macos",
        "linux",
        "android",
        "ios",
        "web",
        "running",
        "off",
        "not_started",
        "other_window",
        "keys_unavailable",
        "no_lock_support",
        "unauthorized",
        "client_too_old",
        "read_only",
        "held",
        "breach_warning",
        "heavy_use",
        "renewal_refund",
        "other",
        "fetch",
        "local",
        "execute",
        "idle",
        "bulk_delete",
        "first_sync",
        "different_book",
        "no_resend",
        "ok",
        "waiting",
    ];
    let mut strings = Vec::new();
    collect_strings(&json, &mut strings);
    assert!(!strings.is_empty(), "the context serializes strings");
    for text in &strings {
        assert!(
            allowed.contains(&text.as_str()),
            "a fixed word only: {text}"
        );
    }
    assert_eq!(context.version, "2c1-test");
    assert_eq!(context.run, SyncRun::Running);
    assert_eq!(context.stop, Some(SyncStop::Unauthorized));
    assert_eq!(context.notice_code, None);
    let book = handle.snapshot().book.expect("the book drives");
    assert_eq!(context.stage, Some(book.stage));
    assert_eq!(context.pause, book.pause);
    assert_eq!(context.keys, Some(book.keys));
    assert!(context.signed_in);
    assert_eq!(context.books, 1, "one driven book");
    assert_eq!(context.live_off, None);
    let rig2 = lane_rig(|seen| panic!("nothing is sent: {} {}", seen.method, seen.path));
    let (_handle2, lane2) = rig2.start();
    assert!(rig2.rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    let out = lane2.call(Req::ReportContext).expect("the context answers");
    let Reply::ReportContext(context) = out else {
        panic!("the context answers");
    };
    assert_eq!(context.stage, None);
    assert_eq!(context.pause, None);
    assert_eq!(context.keys, None);
    assert!(!context.signed_in);
    assert_eq!(context.books, 0);
    assert_eq!(context.live_off, None);
    project.close().unwrap();
    project2.close().unwrap();
    rig.rig.host.slot.shutdown();
    rig2.rig.host.slot.shutdown();
}

#[test]
fn report_context_records_live_off_after_close_1003() {
    let tickets = Stub::start(|seen| {
        assert_eq!(seen.method, "POST");
        assert_eq!(seen.path, "/v1/live/ticket");
        Answer::json(200, r#"{"ticket":"tk-report-1003"}"#)
    });
    let ws = crate::sync::stub::WsStub::start(|mut script| {
        script.send(r#"{"t":"hello","vaults":{},"account":null,"notices":"r7"}"#);
        script.close_and_drain(1003);
    });
    let rig = lane_rig_with_opts(
        w::RigOpts {
            live: Some(w::LiveSpec {
                ticket_base: tickets.base().to_owned(),
                ws_url: ws.url().to_owned(),
                config: crate::sync::live::Config {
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
                },
            }),
            ..w::RigOpts::default()
        },
        |seen| panic!("unexpected lane request: {} {}", seen.method, seen.path),
    );
    rig.seed(w::ACCOUNT);
    let (handle, lane) = rig.start();
    let (_tmp, _root, project, _scene) = w::book("Kitab");
    w::open_and_settle_on(&handle, &rig.rig.host, &project);
    assert!(
        rig.rig.host.wait_snapshot(|s| s.live_off == Some(true)),
        "Close 1003 marks live_off on snapshot"
    );
    let out = lane.call(Req::ReportContext).expect("the context answers");
    let Reply::ReportContext(context) = out else {
        panic!("the context answers");
    };
    assert_eq!(context.live_off, Some(true));
    let json = serde_json::to_value(&context).unwrap();
    assert_eq!(json.get("live_off"), Some(&serde_json::Value::Bool(true)));
    project.close().unwrap();
    rig.rig.host.slot.shutdown();
}

#[test]
fn hosted_figures_follow_the_open_binding_without_extra_requests() {
    use crate::core::project::Project;
    let vault_a = id('v');
    let vault_b = id('w');
    let a_for_http = vault_a.clone();
    let b_for_http = vault_b.clone();
    let (reply_ready, reply_held) = std::sync::mpsc::channel();
    let (release, resume_listing) = std::sync::mpsc::channel();
    let rig = lane_rig(move |seen| {
        if seen.method == "GET" && seen.path.starts_with("/v1/vaults?") {
            return Answer::json(200, &vaults_json(std::slice::from_ref(&a_for_http)));
        }
        if seen.method == "GET" && seen.path.ends_with("/o/k/project") {
            assert!(!seen.path.contains(&b_for_http));
            return kproject_answer(&a_for_http, "Ferry");
        }
        panic!("unexpected {} {}", seen.method, seen.path);
    });
    rig.seed(w::ACCOUNT);
    let (handle, lane) = rig.start_with(|start| {
        let build_door = Arc::clone(&start.door);
        let resume_listing = Arc::new(Mutex::new(resume_listing));
        start.door = Arc::new(move || {
            let door = build_door();
            let reply_ready = reply_ready.clone();
            let resume_listing = Arc::clone(&resume_listing);
            door.on_account_reply(Arc::new(move |request, _| {
                if request.path().starts_with("/v1/vaults?") {
                    reply_ready.send(()).unwrap();
                    resume_listing
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .expect("the test releases the listing after switching books");
                }
                false
            }));
            door
        });
    });
    w::sign_in(&handle, w::ACCOUNT);
    let (_a_tmp, a_path, a, _) = w::book("Ferry");
    let (_b_tmp, _, b, _) = w::book("Harbour");
    let open = |project: &Project, rpid: &str| {
        handle.send(Msg::Open {
            shared: project.shared(),
            account: w::ACCOUNT.to_owned(),
            rpid: rpid.to_owned(),
            key: None,
            saw_state: None,
            revive: false,
        });
    };
    let status = |project: &Project| {
        let instance = project.shared().sync_save_stamp().instance;
        assert!(rig.rig.host.wait_snapshot(|snapshot| {
            serde_json::to_value(&snapshot.book).unwrap()["book_instance"] == instance
        }));
        serde_json::to_value(handle.snapshot().book).unwrap()
    };

    open(&a, &vault_a);
    assert!(status(&a)["hosted_usage"].is_null());
    let b_status = std::thread::scope(|scope| {
        let listed = scope.spawn(|| lane.call(Req::Books));
        reply_held
            .recv_timeout(Duration::from_secs(5))
            .expect("the listing reply reaches the test hook");
        open(&b, &vault_b);
        let b_status = status(&b);
        release.send(()).unwrap();
        assert!(matches!(listed.join().unwrap().unwrap(), Reply::Books(_)));
        b_status
    });
    let mut account =
        kalem_sync_engine::hosted::account::account_from_text(&account_json()).unwrap();
    account.usage.objects = 17;
    crate::sync::worker::Feed::account_view(handle.as_ref(), w::ACCOUNT, &account);
    assert!(rig.rig.host.wait_snapshot(|snapshot| {
        snapshot
            .account
            .as_ref()
            .and_then(|account| account.view.as_ref())
            .is_some_and(|view| view.usage.objects == 17)
    }));
    assert!(status(&b)["hosted_usage"].is_null());
    handle.send(Msg::Close {
        shared: b.shared(),
        deadline: std::time::Instant::now(),
        done: std::sync::mpsc::channel().0,
    });
    let a_status = status(&a);
    assert_eq!(a_status["hosted_usage"]["bytes"], 100);
    assert_eq!(a_status["hosted_usage"]["objects"], 2);
    assert!(a_status["hosted_usage"]["observed_at"].is_u64());
    assert!(a_status["binding_nonce"].is_string());
    assert_ne!(b_status["binding_nonce"], a_status["binding_nonce"]);
    let json = handle.snapshot();
    let json = serde_json::to_string(&json).unwrap();
    for canary in [
        vault_a,
        vault_b,
        a_path.to_string_lossy().into_owned(),
        store::root_key(&a_path),
    ] {
        assert!(!json.contains(&canary));
    }
    let paths: Vec<_> = rig.stub.seen().into_iter().map(|call| call.path).collect();
    assert_eq!(
        paths.len(),
        2,
        "only the ordinary listing and metadata read"
    );
    assert!(paths[0].starts_with("/v1/vaults?"));
    assert!(paths[1].ends_with("/o/k/project"));
    rig.rig.host.slot.shutdown();
}

#[test]
fn paced_books_resume_one_call_and_cache_only_opened_titles() {
    let ids: Vec<_> = (0..303)
        .map(crate::sync::hosted::ordered_vault_id)
        .collect();
    let inventory = vaults_json(&ids);
    let cases = [ids[0].clone(), ids[300].clone(), ids[302].clone()];
    let [damage, newer, last] = cases.clone();
    let first_list = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let rig = lane_rig(move |seen| {
        if seen.path == "/v1/vaults?limit=1000" {
            let rows = if first_list.swap(false, std::sync::atomic::Ordering::SeqCst) {
                inventory.clone()
            } else {
                vaults_json(&cases)
            };
            return Answer::json(200, &rows);
        }
        assert_eq!(seen.method, "GET");
        if seen.path.contains(&damage) {
            return kproject_answer_under(&damage, "Damaged", &[9; 32]);
        }
        if seen.path.contains(&newer) {
            return kproject_newer_answer(&newer, "Newer");
        }
        if seen.path.contains(&last) {
            return kproject_answer(&last, "Last");
        }
        Answer::json(404, r#"{"error":"not_found"}"#)
    });
    rig.seed(w::ACCOUNT);
    let (handle, lane) = rig.start();
    w::sign_in(&handle, w::ACCOUNT);
    let (finished, result) = std::sync::mpsc::channel();
    let caller = Arc::clone(&lane);
    let join = std::thread::spawn(move || finished.send(caller.call(Req::Books)).unwrap());
    let limit = Duration::from_secs(10);
    assert!(w::wait_for(limit, || rig.stub.seen().len() == 300));
    rig.clock.advance(124);
    assert!(matches!(
        lane.call(Req::HeldIds).unwrap(),
        Reply::HeldIds { .. }
    ));
    assert_eq!(rig.stub.seen().len(), 300);
    rig.clock.advance(1);
    for count in 301..=304 {
        assert!(
            w::wait_for(limit, || rig.stub.seen().len() == count),
            "step {count}"
        );
        if count < 304 {
            assert!(result.try_recv().is_err(), "the original reply is pending");
            rig.clock.advance(125);
        }
    }
    let reply = result.recv_timeout(limit).unwrap().unwrap();
    join.join().unwrap();
    let Reply::Books(SyncBooks::Listed {
        books,
        partial: false,
    }) = reply
    else {
        panic!("the original Books call completes");
    };
    assert_eq!(books.len(), 3);
    assert_eq!(books[0].unreadable, Some(SyncBookUnreadable::Damaged));
    assert_eq!(books[1].unreadable, Some(SyncBookUnreadable::UpdateKalem));
    assert_eq!(books[2].title.as_deref(), Some("Last"));
    let seen = rig.stub.seen();
    assert_eq!(seen[0].path, "/v1/vaults?limit=1000");
    assert!(
        seen.iter()
            .skip(1)
            .zip(ids)
            .all(|(seen, id)| { seen.path == format!("/v1/vaults/{id}/o/k/project") })
    );
    rig.clock.advance(1_000);
    let Reply::Books(SyncBooks::Listed {
        books,
        partial: false,
    }) = lane.call(Req::Books).unwrap()
    else {
        panic!("the second Books call completes");
    };
    assert_eq!(books[2].title.as_deref(), Some("Last"));
    assert_eq!(
        rig.stub.seen().len(),
        307,
        "one new list and two unreadable reads"
    );
    w::sign_in(&handle, w::ACCOUNT);
    assert!(matches!(
        lane.call(Req::Books).unwrap(),
        Reply::Books(SyncBooks::Listed { partial: false, .. })
    ));
    assert_eq!(
        rig.stub.seen().len(),
        311,
        "same-account sign-in clears the title cache"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn paced_books_lets_sign_out_retire_the_original_call() {
    let rig = lane_rig(|seen| {
        assert_eq!(seen.path, "/v1/vaults?limit=1000");
        Answer::json(200, &vaults_json(&[id('v')]))
    });
    rig.seed(w::ACCOUNT);
    let (handle, lane) = rig.start();
    w::sign_in(&handle, w::ACCOUNT);
    let gov = rig.rig.host.slot.govs().get(w::ACCOUNT).unwrap();
    for _ in 0..299 {
        gov.lock().report_account(
            Millis::from_u64(T0),
            kalem_sync_engine::gov::AccountOutcome::Neutral,
            &mut || 0,
        );
    }
    let (finished, result) = std::sync::mpsc::channel();
    let caller = Arc::clone(&lane);
    let join = std::thread::spawn(move || finished.send(caller.call(Req::Books)).unwrap());
    let limit = Duration::from_secs(10);
    assert!(w::wait_for(limit, || rig.stub.seen().len() == 1));
    assert!(matches!(
        lane.call(Req::Signout).unwrap(),
        Reply::Signout(_)
    ));
    let error = match result.recv_timeout(limit).unwrap() {
        Err(error) => error,
        Ok(_) => panic!("the original call still belongs to the retired session"),
    };
    assert_eq!(error.kind, crate::core::error::ErrorKind::Invalid);
    join.join().unwrap();
    assert_eq!(rig.stub.seen().len(), 1);
    rig.rig.host.slot.shutdown();
}

#[test]
fn terminal_discovery_error_invalidates_sibling_scan_without_touching_newer_generation() {
    struct ToggleSecrets {
        inner: Arc<MemorySecrets>,
        broken: Arc<std::sync::atomic::AtomicBool>,
    }
    impl SecretStore for ToggleSecrets {
        fn service(&self) -> &str {
            self.inner.service()
        }
        fn get(&self, user: &str) -> crate::core::error::Result<Option<Zeroizing<String>>> {
            if self.broken.load(Ordering::SeqCst) {
                return Err(crate::core::error::Error::Io {
                    path: "keychain".into(),
                    source: std::io::Error::other("keychain unavailable"),
                });
            }
            self.inner.get(user)
        }
        fn set(&self, user: &str, value: &str) -> crate::core::error::Result<()> {
            self.inner.set(user, value)
        }
        fn delete(&self, user: &str) -> crate::core::error::Result<()> {
            self.inner.delete(user)
        }
    }

    let first = id('a');
    let second = id('b');
    let first_id = first.clone();
    let second_id = second.clone();
    let mut rig = lane_rig(move |seen| {
        if seen.path == "/v1/vaults?limit=1000" {
            return Answer::json(200, &vaults_json(&[first_id.clone(), second_id.clone()]));
        }
        if seen.path.contains(&first_id) {
            return kproject_answer(&first_id, "First");
        }
        if seen.path.contains(&second_id) {
            return kproject_answer(&second_id, "Second");
        }
        Answer::json(404, r#"{"error":"not_found"}"#)
    });
    let broken = Arc::new(std::sync::atomic::AtomicBool::new(false));
    rig.lane_secrets = Some(Arc::new(ToggleSecrets {
        inner: Arc::clone(&rig.secrets),
        broken: Arc::clone(&broken),
    }));
    rig.seed(w::ACCOUNT);
    let (handle, lane) = rig.start();
    w::sign_in(&handle, w::ACCOUNT);
    let govs = rig.rig.host.slot.govs();
    let initial_scope = govs.discovery_scope(w::ACCOUNT).expect("initial scope");
    let gov = govs.get(w::ACCOUNT).unwrap();
    for _ in 0..298 {
        gov.lock().report_account(
            Millis::from_u64(T0),
            kalem_sync_engine::gov::AccountOutcome::Neutral,
            &mut || 0,
        );
    }

    let (finished, result) = std::sync::mpsc::channel();
    let caller = Arc::clone(&lane);
    let join = std::thread::spawn(move || finished.send(caller.call(Req::Books)).unwrap());
    let limit = Duration::from_secs(10);
    assert!(w::wait_for(limit, || rig.stub.seen().len() == 2));
    assert!(
        w::wait_for(limit, || {
            govs.project_title(w::ACCOUNT, initial_scope, &first)
                .is_some()
        }),
        "first row cached under initial scope"
    );

    broken.store(true, Ordering::SeqCst);
    assert!(matches!(
        lane.call(Req::Books).unwrap(),
        Reply::Books(SyncBooks::KeysUnavailable)
    ));
    broken.store(false, Ordering::SeqCst);

    let next_scope = govs.discovery_scope(w::ACCOUNT).expect("advanced scope");
    assert!(
        next_scope != initial_scope,
        "terminal discovery error must advance discovery scope"
    );
    assert!(
        govs.project_title(w::ACCOUNT, initial_scope, &first)
            .is_none(),
        "cached title under old scope cleared"
    );

    rig.clock.advance(125);
    let error = match result.recv_timeout(limit).unwrap() {
        Err(error) => error,
        Ok(_) => panic!("sibling paused scan must fail after terminal discovery error"),
    };
    assert_eq!(error.kind, ErrorKind::Io);
    join.join().unwrap();
    assert_eq!(
        rig.stub.seen().len(),
        2,
        "invalidated sibling scan must not issue further metadata reads"
    );

    let title = crate::sync::hosted::ProjectTitle {
        project_id: "proj-new".into(),
        title: "Fresh".into(),
    };
    govs.remember_project(w::ACCOUNT, next_scope, &first, &title);
    assert!(
        govs.clear_project_metadata(w::ACCOUNT, initial_scope, true)
            .is_none()
    );
    assert!(govs.discovery_scope(w::ACCOUNT) == Some(next_scope));
    let kept = govs
        .project_title(w::ACCOUNT, next_scope, &first)
        .expect("newer generation title stays cached");
    assert_eq!(
        (kept.project_id.as_str(), kept.title.as_str()),
        ("proj-new", "Fresh")
    );

    rig.rig.host.slot.shutdown();
}
