use super::*;

fn s697_summary(edit_key: &str) -> Summary {
    let mut deleted = act(79, 1, "trash/scene1.md");
    deleted.deleted = true;
    deleted.key = Some("f/k".to_owned());
    let mut edit = act(65, 2, "manuscript/ch1/scene1.md");
    edit.key = Some(edit_key.to_owned());
    edit.added = BTreeSet::from([Marker { dev: 2, n: 3 }]);
    let mut live = vec![BTreeMap::new(); 3];
    live[2].insert("trash/scene1.md".to_owned(), b"m:2.0\nm:2.3\n".to_vec());
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/k".to_owned(), b"m:2.0\nm:2.3\n".to_vec()),
    );
    let mut returned = version(0, "f/k", "manuscript/ch1/scene1.md");
    returned.markers = BTreeSet::from([Marker { dev: 2, n: 0 }, Marker { dev: 2, n: 3 }]);
    let snapshots = vec![vec![BTreeSet::from([Marker { dev: 2, n: 0 }]); 3]; 81];
    Summary {
        converged: true,
        live,
        remote,
        log: vec![returned],
        acts: vec![deleted, edit],
        snapshots,
        ..Default::default()
    }
}

#[test]
fn p3_excuses_an_edit_elsewhere_before_the_delete_by_key() {
    let summary = s697_summary("f/k");
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_after_an_edit_of_another_scene() {
    let summary = s697_summary("f/other");
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_whose_unadopted_edit_landed_elsewhere() {
    let mut summary = s697_summary("f/k");
    let mut landed = version(1, "f/other", "manuscript/ch1/scene1-2.md");
    landed.markers = BTreeSet::from([Marker { dev: 2, n: 3 }]);
    let mut returned = version(2, "f/k", "manuscript/ch1/scene1.md");
    returned.markers = BTreeSet::from([Marker { dev: 2, n: 0 }]);
    summary.log = vec![landed, returned];
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_excuses_a_delete_whose_unadopted_edit_was_superseded() {
    let mut summary = s697_summary("f/k");
    let mut superseded = version(2, "f/k", "manuscript/ch1/scene1.md");
    superseded.markers = BTreeSet::from([Marker { dev: 2, n: 0 }]);
    summary.log = vec![superseded];
    let mut beat = put(2, 80, "f/k", "manuscript/ch1/scene1.md");
    beat.stored = true;
    beat.markers = BTreeSet::from([Marker { dev: 2, n: 3 }]);
    summary.puts.push(beat);
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_that_came_back() {
    let mut gone = act(0, 0, "manuscript/ch1/a.md");
    gone.deleted = true;
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/a.md".to_owned(),
        b"---\nid: abcdefgh\n---\n".to_vec(),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        acts: vec![gone],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_excused_only_by_another_device_s_keep() {
    let mut gone = act(10, 2, "manuscript/ch1/old.md");
    gone.deleted = true;
    gone.key = Some("f/k1".to_owned());
    gone.ident = Some("simid01".to_owned());
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/old.md".to_owned(),
        b"---\nid: simid01\n---\n".to_vec(),
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/old.md".to_owned(),
        ("f/k1".to_owned(), b"---\nid: simid01\n---\n".to_vec()),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new(), live],
        remote,
        log: vec![version(0, "f/k1", "manuscript/ch1/old.md")],
        acts: vec![gone],
        answers: vec![super::world::AnswerSeen {
            op: 3,
            dev: 0,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::KeepBoth,
            keys: Vec::new(),
        }],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_excused_only_by_an_unrelated_stray() {
    let mut gone = act(10, 2, "manuscript/ch1/old.md");
    gone.deleted = true;
    gone.key = Some("f/k1".to_owned());
    let mut live2 = BTreeMap::new();
    live2.insert(
        "manuscript/ch1/old.md".to_owned(),
        b"---\nid: simid01\n---\n".to_vec(),
    );
    live2.insert(
        "manuscript/ch1/stray.md".to_owned(),
        b"---\n---\nno id here\n".to_vec(),
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/old.md".to_owned(),
        ("f/k1".to_owned(), b"---\nid: simid01\n---\n".to_vec()),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new(), live2],
        remote,
        log: vec![version(0, "f/k1", "manuscript/ch1/old.md")],
        acts: vec![gone],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_excused_only_by_an_unrelated_dup() {
    let mut gone = act(10, 2, "manuscript/ch1/old.md");
    gone.deleted = true;
    gone.ident = Some("simid01".to_owned());
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/old.md".to_owned(),
        b"---\nid: simid01\n---\n".to_vec(),
    );
    let mut dup = BTreeMap::new();
    dup.insert("manuscript/ch1/x.md".to_owned(), "simid02".to_owned());
    dup.insert("manuscript/ch1/y.md".to_owned(), "simid02".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new(), live],
        acts: vec![gone],
        ident_snaps: vec![vec![dup, BTreeMap::new(), BTreeMap::new()]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_excuses_a_delete_the_writer_kept() {
    let mut gone = act(10, 2, "manuscript/ch1/old.md");
    gone.deleted = true;
    gone.key = Some("f/k1".to_owned());
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/old.md".to_owned(),
        b"---\nid: simid01\n---\n".to_vec(),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new(), live],
        acts: vec![gone],
        answers: vec![super::world::AnswerSeen {
            op: 12,
            dev: 2,
            ask: super::world::AskKind::Bulk,
            choice: crate::engine::Choice::KeepThem,
            keys: vec!["f/k1".to_owned()],
        }],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_excuses_a_delete_restored_by_another_device_s_keep_them() {
    let mut gone = act(10, 2, "manuscript/ch1/old.md");
    gone.deleted = true;
    gone.key = Some("f/k1".to_owned());
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/old.md".to_owned(),
        b"---\nid: simid01\n---\n".to_vec(),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new(), live],
        acts: vec![gone],
        answers: vec![super::world::AnswerSeen {
            op: 12,
            dev: 0,
            ask: super::world::AskKind::Bulk,
            choice: crate::engine::Choice::KeepThem,
            keys: vec!["f/k1".to_owned()],
        }],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_kept_elsewhere_after_adopting() {
    let mut gone = act(10, 2, "manuscript/ch1/old.md");
    gone.deleted = true;
    gone.key = Some("f/k1".to_owned());
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/old.md".to_owned(),
        b"---\nid: simid01\n---\n".to_vec(),
    );
    let mut applied = batch(11, 0);
    applied.removes.push((
        "manuscript/ch1/old.md".to_owned(),
        BTreeSet::new(),
        None,
        "f/k1".to_owned(),
    ));
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/old.md".to_owned(),
        ("f/k1".to_owned(), b"---\nid: simid01\n---\n".to_vec()),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new(), live],
        remote,
        log: vec![version(0, "f/k1", "manuscript/ch1/old.md")],
        acts: vec![gone],
        batches: vec![applied],
        answers: vec![super::world::AnswerSeen {
            op: 12,
            dev: 0,
            ask: super::world::AskKind::Bulk,
            choice: crate::engine::Choice::KeepThem,
            keys: vec!["f/k1".to_owned()],
        }],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_excuses_a_delete_deferred_behind_its_unknown() {
    let mut gone = act(10, 2, "manuscript/ch1/old.md");
    gone.deleted = true;
    gone.key = Some("f/k1".to_owned());
    let mut live2 = BTreeMap::new();
    live2.insert(
        "manuscript/ch1/old.md".to_owned(),
        b"---\nid: simid01\n---\n".to_vec(),
    );
    live2.insert(
        "manuscript/ch1/stray.md".to_owned(),
        b"---\n---\nno id here\n".to_vec(),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new(), live2],
        acts: vec![gone],
        deferrals: vec![super::world::DeferralSeen {
            op: 11,
            dev: 2,
            vanish: "manuscript/ch1/old.md".to_owned(),
            unknown: "manuscript/ch1/stray.md".to_owned(),
        }],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

fn s453_summary(locked: bool, waits: bool, tried: bool) -> Summary {
    s453_summary_at("manuscript/ch1/scene1.md", locked, waits, tried)
}

fn s453_summary_at(deleted_at: &str, locked: bool, waits: bool, tried: bool) -> Summary {
    let path = "manuscript/ch1/scene1.md";
    let mut gone = act(72, 0, deleted_at);
    gone.kalem = false;
    gone.deleted = true;
    gone.key = Some("f/k".to_owned());
    let mut live1 = BTreeMap::new();
    live1.insert(path.to_owned(), b"---\nid: simid01\n---\n".to_vec());
    let mut remove = batch(80, 1);
    if tried {
        remove.removes.push((
            path.to_owned(),
            BTreeSet::new(),
            Some("simid01".to_owned()),
            "f/k".to_owned(),
        ));
    }
    let mut pending1 = BTreeMap::new();
    if waits {
        pending1.insert("f/k".to_owned(), None);
    }
    let mut locked1 = BTreeSet::new();
    if locked {
        locked1.insert(path.to_owned());
    }
    let mut tomb = version(1, "f/k", path);
    tomb.tomb = true;
    tomb.op = 72;
    tomb.base = Some((1, "dddddddd".to_owned()));
    let mut entries1 = BTreeMap::new();
    entries1.insert(
        "f/k".to_owned(),
        EntryInfo {
            path: path.to_owned(),
            stamp_c: 1,
            stamp_d: "dddddddd".to_owned(),
            live: Some(B3::of(b"---\nid: simid01\n---\n")),
            ident: Some("simid01".to_owned()),
        },
    );
    Summary {
        converged: true,
        live: vec![BTreeMap::new(), live1],
        log: vec![version(0, "f/k", path), tomb],
        acts: vec![gone],
        batches: vec![remove],
        entries: vec![BTreeMap::new(), entries1],
        pending: vec![BTreeMap::new(), pending1],
        locked: vec![BTreeSet::new(), locked1],
        ..Default::default()
    }
}

#[test]
fn p3_excuses_a_delete_parked_behind_another_device_s_lock() {
    let summary = s453_summary(true, true, true);
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_parked_delete_whose_lock_lifted_or_remove_never_went() {
    for (locked, waits, tried) in [
        (false, true, true),
        (true, false, true),
        (true, true, false),
    ] {
        let summary = s453_summary(locked, waits, tried);
        assert!(
            names(&check(&summary, &test_keys()), "P3"),
            "{locked} {waits} {tried}"
        );
    }
}

#[test]
fn p3_excuses_a_trash_delete_parked_behind_the_key_s_lock() {
    let mut summary = s453_summary_at("trash/scene1.md", true, true, true);
    for files in &mut summary.live {
        files.insert("trash/scene1.md".to_owned(), b"m:1.0\n".to_vec());
    }
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_lock_park_pushed_back_live_or_held_unlocked_elsewhere() {
    let mut back = s453_summary(true, true, true);
    let mut relive = version(2, "f/k", "manuscript/ch1/scene1.md");
    relive.op = 79;
    back.log.push(relive);
    assert!(names(&check(&back, &test_keys()), "P3"), "pushed back live");

    let mut second = s453_summary(true, true, true);
    let held = second.entries[1].clone();
    second.entries[0] = held;
    second.live[0].insert(
        "manuscript/ch1/scene1.md".to_owned(),
        b"---\nid: simid01\n---\n".to_vec(),
    );
    assert!(
        names(&check(&second, &test_keys()), "P3"),
        "a second holder, unlocked"
    );
}

#[test]
fn p3_catches_a_lock_park_linked_by_another_key_s_lock_at_the_trash_path() {
    let mut mislinked = s453_summary_at("trash/scene1.md", false, true, true);
    mislinked.live[1].insert("trash/scene1.md".to_owned(), b"m:1.0\n".to_vec());
    mislinked.locked[1].insert("trash/scene1.md".to_owned());
    for batch in &mut mislinked.batches {
        batch.removes.push((
            "trash/scene1.md".to_owned(),
            BTreeSet::new(),
            None,
            "f/k".to_owned(),
        ));
    }
    assert!(
        names(&check(&mislinked, &test_keys()), "P3"),
        "another key's lock at the trash path"
    );
}

#[test]
fn p3_excuses_a_delete_whose_id_a_broken_copy_kept() {
    let mut gone = act(10, 2, "manuscript/ch1/old.md");
    gone.deleted = true;
    gone.ident = Some("simid01".to_owned());
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/old.md".to_owned(),
        b"---\nid: simid01\n---\n".to_vec(),
    );
    live.insert(
        "manuscript/ch1/dup.md".to_owned(),
        b"---\nid: simid01\n---\n\xff\xfe".to_vec(),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        acts: vec![gone],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

fn p3_delete_summary(path: &str) -> Summary {
    let mut gone = act(26, 1, path);
    gone.deleted = true;
    gone.key = Some("f/k".to_owned());
    gone.ident = Some("simid00".to_owned());
    let bytes = b"---\nid: simid00\n---\nm:0.0\n".to_vec();
    let mut live0 = BTreeMap::new();
    live0.insert(path.to_owned(), bytes.clone());
    let mut remote = BTreeMap::new();
    remote.insert(path.to_owned(), ("f/k".to_owned(), bytes));
    Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        remote,
        log: vec![version(0, "f/k", path)],
        acts: vec![gone],
        ..Default::default()
    }
}

fn p3_tomb(dev: usize, op: usize, path: &str) -> PutInfo {
    let mut tomb = put(dev, op, "f/k", path);
    tomb.tomb = true;
    tomb.stored = true;
    tomb
}

#[test]
fn p3_excuses_a_delete_lost_with_the_vault_state() {
    let mut summary = p3_delete_summary("manuscript/ch1/scene0.md");
    summary.crashes.push(super::world::CrashSeen {
        op: 63,
        dev: 1,
        lost_state: true,
    });
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_whose_tomb_went_before_the_state_loss() {
    let path = "manuscript/ch1/scene0.md";
    for (op, lost_state, tomb) in [(63, false, false), (20, true, false), (63, true, true)] {
        let mut summary = p3_delete_summary(path);
        summary.crashes.push(super::world::CrashSeen {
            op,
            dev: 1,
            lost_state,
        });
        if tomb {
            summary.puts.push(p3_tomb(1, 40, path));
        }
        assert!(
            names(&check(&summary, &test_keys()), "P3"),
            "{op} {lost_state} {tomb}"
        );
    }
}

fn s496_summary(written: bool, tombed: bool) -> Summary {
    let path = "manuscript/ch1/scene0.md";
    let newer_hash = B3::of(b"newer");
    let mut summary = p3_delete_summary(path);
    let mut newer = put(0, 58, "f/k", path);
    newer.stored = true;
    newer.blake3 = Some(newer_hash);
    newer.markers = BTreeSet::from([Marker { dev: 0, n: 7 }]);
    summary.puts.push(newer);
    if tombed {
        summary.puts.push(p3_tomb(1, 40, path));
    }
    if written {
        let mut back = batch(68, 1);
        back.writes
            .push((path.to_owned(), newer_hash, Some("simid00".to_owned())));
        summary.batches.push(back);
    }
    summary
}

#[test]
fn p3_excuses_a_delete_an_edit_beat() {
    assert!(!names(
        &check(&s496_summary(true, false), &test_keys()),
        "P3"
    ));
}

#[test]
fn p3_catches_a_delete_no_edit_beat() {
    for (written, tombed) in [(false, false), (true, true)] {
        let summary = s496_summary(written, tombed);
        assert!(
            names(&check(&summary, &test_keys()), "P3"),
            "{written} {tombed}"
        );
    }
    let bare = p3_delete_summary("manuscript/ch1/scene0.md");
    assert!(names(&check(&bare, &test_keys()), "P3"));
}

fn s497_summary(dev: usize, key: &str) -> Summary {
    let mut summary = p3_delete_summary("trash/scene1.md");
    let mut back = act(75, dev, "manuscript/ch1/scene1.md");
    back.created = true;
    back.key = Some(key.to_owned());
    back.added.insert(Marker {
        dev: dev as u8,
        n: 8,
    });
    summary.acts.push(back);
    summary
}

#[test]
fn p3_excuses_a_delete_the_writer_brought_back_by_key() {
    assert!(!names(&check(&s497_summary(1, "f/k"), &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_no_act_on_its_key_brought_back() {
    for (dev, key) in [(1, "f/other"), (0, "f/k")] {
        assert!(
            names(&check(&s497_summary(dev, key), &test_keys()), "P3"),
            "{dev} {key}"
        );
    }
}

fn s496_rename_summary() -> Summary {
    s496_rename_summary_to("manuscript/part1")
}

fn s496_rename_summary_to(dir: &str) -> Summary {
    let path = &format!("{dir}/scene0.md");
    let newer_hash = B3::of(b"same");
    let mut summary = p3_delete_summary("manuscript/ch1/scene0.md");
    let mut newer = put(0, 58, "f/k", path);
    newer.stored = true;
    newer.blake3 = Some(newer_hash);
    summary.puts.push(newer);
    let mut back = batch(68, 1);
    back.writes.push((
        "manuscript/ch1/scene0.md".to_owned(),
        newer_hash,
        Some("simid00".to_owned()),
    ));
    summary.batches.push(back);
    let mut moved = act(36, 0, dir);
    moved.renamed = true;
    moved.folder = true;
    moved.from = Some("manuscript/ch1".to_owned());
    summary.acts.push(moved);
    let mut snaps = vec![vec![BTreeMap::new(); 2]; 40];
    snaps[36][0].insert("manuscript/ch1/scene0.md".to_owned(), "simid00".to_owned());
    snaps[37][0].insert(path.clone(), "simid00".to_owned());
    summary.ident_snaps = snaps;
    summary
}

#[test]
fn p3_excuses_a_delete_a_writer_s_rename_beat() {
    assert!(!names(&check(&s496_rename_summary(), &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_a_case_only_folder_respell_beat() {
    assert!(names(
        &check(&s496_rename_summary_to("manuscript/CH1"), &test_keys()),
        "P3"
    ));
}

#[test]
fn p3_catches_a_delete_a_same_bytes_respell_beat() {
    let path = "manuscript/ch1/scene0.md";
    let newer_hash = B3::of(b"same");
    let mut summary = p3_delete_summary(path);
    let mut newer = put(0, 58, "f/k", "manuscript/CH1/scene0.md");
    newer.stored = true;
    newer.blake3 = Some(newer_hash);
    summary.puts.push(newer);
    let mut back = batch(68, 1);
    back.writes
        .push((path.to_owned(), newer_hash, Some("simid00".to_owned())));
    summary.batches.push(back);
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_rename_beat_whose_move_was_already_sent() {
    let mut summary = s496_rename_summary();
    let mut early = put(0, 50, "f/k", "manuscript/part1/scene0.md");
    early.stored = true;
    summary.puts.insert(0, early);
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_whose_key_returned_at_another_path() {
    let mut summary = p3_delete_summary("trash/scene1.md");
    summary.live = vec![BTreeMap::new(), BTreeMap::new()];
    summary.remote = BTreeMap::from([(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/k".to_owned(), b"---\nid: simid00\n---\n".to_vec()),
    )]);
    summary.log = vec![version(0, "f/k", "manuscript/ch1/scene1.md")];
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_silent_for_a_delete_whose_key_stays_dead() {
    let mut summary = p3_delete_summary("manuscript/ch1/scene0.md");
    summary.remote = BTreeMap::from([(
        "manuscript/ch1/scene0.md".to_owned(),
        ("f/other".to_owned(), b"---\nid: simid09\n---\n".to_vec()),
    )]);
    summary.log.clear();
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_silent_for_a_keyless_delete_whose_path_stays_empty() {
    let mut gone = act(0, 0, "manuscript/ch1/a.md");
    gone.deleted = true;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        acts: vec![gone],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_delete_whose_key_survives_as_a_live_entry() {
    let path = "manuscript/ch1/scene0.md";
    for (live, joined, fires) in [
        (true, true, true),
        (false, true, false),
        (true, false, false),
    ] {
        let mut summary = p3_delete_summary(path);
        let mut tomb = version(1, "f/k", path);
        tomb.tomb = true;
        summary.log = vec![tomb];
        summary.remote.clear();
        let mut entries = BTreeMap::new();
        entries.insert(
            "f/k".to_owned(),
            EntryInfo {
                path: path.to_owned(),
                stamp_c: 2,
                stamp_d: "dddddddd".to_owned(),
                live: live.then(|| B3::of(b"scene")),
                ident: Some("simid00".to_owned()),
            },
        );
        summary.entries = vec![entries, BTreeMap::new()];
        summary.joined = vec![joined, true];
        assert_eq!(
            names(&check(&summary, &test_keys()), "P3"),
            fires,
            "{live} {joined}"
        );
    }
}

#[test]
fn p3_catches_a_delete_whose_map_names_another_key() {
    let mut summary = p3_delete_summary("manuscript/ch1/scene0.md");
    summary.remote = BTreeMap::from([(
        "manuscript/ch1/scene0.md".to_owned(),
        ("f/other".to_owned(), b"---\nid: simid09\n---\n".to_vec()),
    )]);
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

fn s699_summary() -> Summary {
    let path = "manuscript/ch1/scene0.md";
    let back_hash = B3::of(b"back");
    let mut summary = p3_delete_summary(path);
    summary.crashes.push(super::world::CrashSeen {
        op: 10,
        dev: 1,
        lost_state: true,
    });
    let mut live = put(0, 20, "f/k", path);
    live.stored = true;
    live.blake3 = Some(back_hash);
    summary.puts.push(live);
    let mut back = batch(68, 1);
    back.writes
        .push((path.to_owned(), back_hash, Some("simid00".to_owned())));
    summary.batches.push(back);
    summary
}

#[test]
fn p3_excuses_a_delete_after_a_stateless_window() {
    assert!(!names(&check(&s699_summary(), &test_keys()), "P3"));
}

fn s699_lost_page(op: usize) -> super::world::RequestSeen {
    super::world::RequestSeen {
        op,
        dev: 1,
        at: 0,
        lane: crate::model::Lane::Reads,
        key: None,
        listing: true,
        lost: true,
    }
}

#[test]
fn p3_excuses_lost_pages_in_a_stateless_window() {
    let mut summary = s699_summary();
    summary.requests.push(s699_lost_page(15));
    assert!(!names(&check(&summary, &test_keys()), "P3"));
    summary.requests.push(s699_lost_page(26));
    assert!(!names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_stateless_delete_with_a_word_between() {
    use crate::model::Lane;

    let mut missed = Vec::new();
    for (label, lane, key, listing, lost) in [
        ("answered page", Lane::Reads, None, true, false),
        ("Lost GET", Lane::Reads, Some("f/k"), false, true),
        ("Lost PUT", Lane::Writes, Some("f/k"), false, true),
        ("answered PUT", Lane::Writes, Some("f/k"), false, false),
        ("Lost upload part", Lane::Writes, None, false, true),
    ] {
        let mut summary = s699_summary();
        summary.requests.push(super::world::RequestSeen {
            lane,
            key: key.map(str::to_owned),
            listing,
            lost,
            ..s699_lost_page(15)
        });
        if !names(&check(&summary, &test_keys()), "P3") {
            missed.push(label);
        }
    }

    assert!(missed.is_empty(), "P3 missed {missed:?}");

    for answered_op in [10, 26] {
        let mut summary = s699_summary();
        summary.requests = vec![s699_lost_page(10), s699_lost_page(26)];
        let answered = if answered_op == 10 { 0 } else { 1 };
        summary.requests[answered].lost = false;
        assert!(
            names(&check(&summary, &test_keys()), "P3"),
            "answered page at op {answered_op}"
        );
    }
}

#[test]
fn p3_requires_the_stateless_delete_tomb_and_writeback_proofs() {
    let mut tombed = s699_summary();
    tombed.requests.push(s699_lost_page(15));
    tombed.puts.push(p3_tomb(1, 40, "manuscript/ch1/scene0.md"));
    assert!(names(&check(&tombed, &test_keys()), "P3"));
    let mut summary = s699_summary();
    summary.requests.push(s699_lost_page(15));
    summary.batches.clear();
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

fn s701_summary() -> Summary {
    s701_summary_to("manuscript/ch2/moved1.md")
}

fn s701_summary_to(moved: &str) -> Summary {
    let from = "manuscript/ch1/scene0.md";
    let back_hash = B3::of(b"moved");
    let mut summary = p3_delete_summary(from);
    let mut own = put(1, 10, "f/k", from);
    own.stored = true;
    own.stamp_c = 3;
    own.stamp_d = "dddddddd".to_owned();
    summary.puts.push(own);
    let mut landed = put(0, 20, "f/k", moved);
    landed.stored = true;
    landed.blake3 = Some(back_hash);
    landed.stamp_c = 5;
    landed.stamp_d = "dddddddd".to_owned();
    summary.puts.push(landed);
    let mut renamed = act(18, 0, moved);
    renamed.renamed = true;
    renamed.from = Some(from.to_owned());
    renamed.key = Some("f/k".to_owned());
    summary.acts.push(renamed);
    let mut back = batch(68, 1);
    back.writes
        .push((moved.to_owned(), back_hash, Some("simid00".to_owned())));
    back.stamps
        .insert("f/k".to_owned(), (3, "dddddddd".to_owned()));
    summary.batches.push(back);
    summary
}

#[test]
fn p3_excuses_a_delete_of_a_scene_moved_before_it_landed() {
    assert!(!names(&check(&s701_summary(), &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_stale_delete_a_case_only_respell_beat() {
    assert!(names(
        &check(&s701_summary_to("manuscript/ch1/Scene0.md"), &test_keys()),
        "P3"
    ));
}

#[test]
fn p3_catches_a_stale_delete_that_was_adopted_or_sent() {
    let mut adopted = s701_summary();
    let mut early = batch(24, 1);
    early
        .stamps
        .insert("f/k".to_owned(), (5, "dddddddd".to_owned()));
    adopted.batches.push(early);
    assert!(names(&check(&adopted, &test_keys()), "P3"));
    let mut tombed = s701_summary();
    tombed.puts.push(p3_tomb(1, 40, "manuscript/ch1/scene0.md"));
    assert!(names(&check(&tombed, &test_keys()), "P3"));
    let mut silent = s701_summary();
    silent.batches.clear();
    assert!(names(&check(&silent, &test_keys()), "P3"));
    let mut lost = s701_summary();
    lost.crashes.push(super::world::CrashSeen {
        op: 10,
        dev: 1,
        lost_state: true,
    });
    lost.requests.push(super::world::RequestSeen {
        op: 15,
        dev: 1,
        at: 0,
        lane: crate::model::Lane::Reads,
        key: None,
        listing: true,
        lost: false,
    });
    assert!(names(&check(&lost, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_stale_delete_with_no_writer_change_behind_it() {
    let mut placed = s701_summary();
    placed.acts.retain(|act| act.deleted);
    assert!(names(&check(&placed, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_stale_delete_whose_entry_had_moved_on() {
    let mut own_stamp = s701_summary();
    own_stamp.batches[0]
        .stamps
        .insert("f/k".to_owned(), (5, "dddddddd".to_owned()));
    assert!(names(&check(&own_stamp, &test_keys()), "P3"));
    let mut later = s701_summary();
    let mut third = put(0, 24, "f/k", "manuscript/ch2/moved1.md");
    third.stored = true;
    third.blake3 = Some(B3::of(b"third"));
    third.stamp_c = 9;
    third.stamp_d = "dddddddd".to_owned();
    later.puts.push(third);
    later.batches[0]
        .stamps
        .insert("f/k".to_owned(), (9, "dddddddd".to_owned()));
    assert!(names(&check(&later, &test_keys()), "P3"));
}

fn s700_file_summary() -> Summary {
    s700_file_summary_to("manuscript/ch2/moved1.md")
}

fn s700_file_summary_to(moved: &str) -> Summary {
    let from = "manuscript/ch1/scene0.md";
    let back_hash = B3::of(b"moved");
    let mut summary = p3_delete_summary(from);
    let mut tomb = p3_tomb(1, 40, from);
    tomb.stamp_c = 9;
    tomb.stamp_d = "dddddddd".to_owned();
    summary.puts.push(tomb);
    let mut live = put(0, 58, "f/k", moved);
    live.stored = true;
    live.blake3 = Some(back_hash);
    live.base = Some((9, "dddddddd".to_owned()));
    summary.puts.push(live);
    let mut renamed = act(30, 0, moved);
    renamed.renamed = true;
    renamed.from = Some(from.to_owned());
    renamed.key = Some("f/k".to_owned());
    summary.acts.push(renamed);
    let mut back = batch(68, 1);
    back.writes
        .push((moved.to_owned(), back_hash, Some("simid00".to_owned())));
    summary.batches.push(back);
    summary
}

fn s700_folder_summary() -> Summary {
    s700_folder_summary_to("manuscript/part1")
}

fn s700_folder_summary_to(dir: &str) -> Summary {
    let path = &format!("{dir}/scene0.md");
    let back_hash = B3::of(b"moved");
    let mut summary = p3_delete_summary("manuscript/ch1/scene0.md");
    let mut tomb = p3_tomb(1, 40, "manuscript/ch1/scene0.md");
    tomb.stamp_c = 9;
    tomb.stamp_d = "dddddddd".to_owned();
    summary.puts.push(tomb);
    let mut live = put(0, 58, "f/k", path);
    live.stored = true;
    live.blake3 = Some(back_hash);
    live.base = Some((9, "dddddddd".to_owned()));
    summary.puts.push(live);
    let mut moved = act(36, 0, dir);
    moved.renamed = true;
    moved.folder = true;
    moved.from = Some("manuscript/ch1".to_owned());
    summary.acts.push(moved);
    let mut snaps = vec![vec![BTreeMap::new(); 2]; 60];
    snaps[36][0].insert("manuscript/ch1/scene0.md".to_owned(), "simid00".to_owned());
    snaps[37][0].insert(path.clone(), "simid00".to_owned());
    summary.ident_snaps = snaps;
    let mut back = batch(68, 1);
    back.writes.push((
        "manuscript/ch1/scene0.md".to_owned(),
        back_hash,
        Some("simid00".to_owned()),
    ));
    summary.batches.push(back);
    summary
}

#[test]
fn p3_excuses_a_delete_a_writer_s_rename_beat_over_the_tomb() {
    assert!(!names(&check(&s700_file_summary(), &test_keys()), "P3"));
    assert!(!names(&check(&s700_folder_summary(), &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_case_only_respell_beating_a_tomb() {
    for summary in [
        s700_file_summary_to("manuscript/ch1/Scene0.md"),
        s700_folder_summary_to("manuscript/CH1"),
    ] {
        assert!(names(&check(&summary, &test_keys()), "P3"));
    }
}

#[test]
fn p3_catches_a_move_beating_a_tomb_without_its_evidence() {
    let mut pushed = s700_folder_summary();
    let mut early = put(0, 50, "f/k", "manuscript/part1/scene0.md");
    early.stored = true;
    pushed.puts.insert(1, early);
    assert!(names(&check(&pushed, &test_keys()), "P3"));
    let mut unmoved = s700_folder_summary();
    unmoved.ident_snaps[37][0] = unmoved.ident_snaps[36][0].clone();
    assert!(names(&check(&unmoved, &test_keys()), "P3"));
    let mut unwritten = s700_file_summary();
    unwritten.acts.retain(|act| act.deleted);
    assert!(names(&check(&unwritten, &test_keys()), "P3"));
    let mut remade = s700_folder_summary();
    let mut between = batch(50, 0);
    between.dropped.push((
        "manuscript/part1/scene0.md".to_owned(),
        B3::of(b"moved"),
        BTreeSet::new(),
        Some("simid00".to_owned()),
    ));
    remade.batches.push(between);
    assert!(names(&check(&remade, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_move_whose_push_cites_no_tomb_or_never_came_back() {
    let mut rebased = s700_folder_summary();
    rebased.puts[1].base = Some((7, "xxxxxxxx".to_owned()));
    assert!(names(&check(&rebased, &test_keys()), "P3"));
    let mut silent = s700_folder_summary();
    silent.batches.clear();
    assert!(names(&check(&silent, &test_keys()), "P3"));
}

fn s700_descendant_summary() -> Summary {
    let mut summary = s700_file_summary();
    let desc_hash = B3::of(b"desc");
    summary.puts[1].stamp_c = 11;
    summary.puts[1].stamp_d = "dddddddd".to_owned();
    let mut desc = put(0, 60, "f/k", "manuscript/ch2/moved1.md");
    desc.stored = true;
    desc.blake3 = Some(desc_hash);
    desc.base = Some((11, "dddddddd".to_owned()));
    summary.puts.push(desc);
    summary.batches[0].writes = vec![(
        "manuscript/ch2/moved1.md".to_owned(),
        desc_hash,
        Some("simid00".to_owned()),
    )];
    summary
}

#[test]
fn p3_excuses_a_delete_whose_mover_push_revived_through_its_child() {
    assert!(!names(
        &check(&s700_descendant_summary(), &test_keys()),
        "P3"
    ));
}

#[test]
fn p3_catches_a_move_whose_child_line_passes_through_a_tomb() {
    let mut summary = s700_descendant_summary();
    let mut tomb = p3_tomb(0, 59, "manuscript/ch2/moved1.md");
    tomb.stamp_c = 12;
    tomb.stamp_d = "dddddddd".to_owned();
    summary.puts.insert(2, tomb);
    summary.puts[3].base = Some((12, "dddddddd".to_owned()));
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_move_whose_mover_renamed_around_the_push() {
    for (at, fires) in [(50, true), (200, false)] {
        let mut summary = s700_folder_summary();
        summary.puts[1].stamp_c = 11;
        summary.puts[1].stamp_d = "dddddddd".to_owned();
        let mut pushed = version(1, "f/k", "manuscript/part1/scene0.md");
        pushed.stamp_c = 11;
        pushed.stamp_d = "dddddddd".to_owned();
        pushed.at = 100;
        summary.log = vec![pushed];
        let mut around = batch(58, 0);
        around.at = at;
        around.sources.insert(
            "manuscript/part1/scene0.md".to_owned(),
            (B3::of(b"moved"), Some("simid00".to_owned())),
        );
        summary.batches.push(around);
        assert_eq!(names(&check(&summary, &test_keys()), "P3"), fires, "{at}");
    }
}

#[test]
fn p3_catches_a_move_whose_push_left_the_renamed_folder() {
    let mut summary = s700_folder_summary();
    summary.puts[1].path = "manuscript/ch2/moved9.md".to_owned();
    assert!(names(&check(&summary, &test_keys()), "P3"));
}

fn s702_summary() -> Summary {
    let twin = "manuscript/ch1/scene0.md";
    let from = "manuscript/ch2/moved1.md";
    let mut gone = act(26, 1, twin);
    gone.deleted = true;
    gone.key = Some("f/k".to_owned());
    gone.ident = Some("simid00".to_owned());
    let mut snaps = vec![vec![BTreeMap::new(); 2]; 28];
    for (op, snap) in snaps.iter_mut().enumerate() {
        snap[1].insert(from.to_owned(), "simid00".to_owned());
        if op > 20 {
            snap[1].insert(twin.to_owned(), "simid00".to_owned());
        }
    }
    let mut words = vec![vec![BTreeSet::new(); 2]; 28];
    words[26][1] = BTreeSet::from([Marker { dev: 0, n: 0 }, Marker { dev: 0, n: 9 }]);
    words[27][1] = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    let live0 = BTreeMap::new();
    let mut live1 = BTreeMap::new();
    live1.insert(from.to_owned(), b"---\nid: simid00\n---\nm:0.0\n".to_vec());
    let mut remote = BTreeMap::new();
    remote.insert(
        from.to_owned(),
        ("f/k".to_owned(), b"---\nid: simid00\n---\nm:0.0\n".to_vec()),
    );
    Summary {
        converged: true,
        live: vec![live0, live1],
        remote,
        log: vec![version(0, "f/k", from)],
        acts: vec![gone],
        snapshots: words,
        ident_snaps: snaps,
        ..Default::default()
    }
}

#[test]
fn p3_excuses_a_delete_of_a_later_born_same_id_twin() {
    assert!(!names(&check(&s702_summary(), &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_twin_delete_that_breaks_a_clause() {
    let mut late = s702_summary();
    for snap in late.ident_snaps.iter_mut().take(24) {
        snap[1].remove("manuscript/ch2/moved1.md");
    }
    assert!(names(&check(&late, &test_keys()), "P3"));
    let mut stored = s702_summary();
    let mut pushed = put(1, 22, "f/k", "manuscript/ch1/scene0.md");
    pushed.stored = true;
    stored.puts.push(pushed);
    assert!(names(&check(&stored, &test_keys()), "P3"));
    let mut written = s702_summary();
    let mut between = batch(22, 1);
    between.writes.push((
        "manuscript/ch1/scene0.md".to_owned(),
        B3::of(b"twin"),
        Some("simid00".to_owned()),
    ));
    written.batches.push(between);
    assert!(names(&check(&written, &test_keys()), "P3"));
    let mut back = s702_summary();
    back.remote.insert(
        "manuscript/ch2/moved1.md".to_owned(),
        (
            "f/k".to_owned(),
            b"---\nid: simid00\n---\nm:0.0\nm:0.9\n".to_vec(),
        ),
    );
    assert!(names(&check(&back, &test_keys()), "P3"));
}

fn s703_edit_summary() -> Summary {
    let path = "trash/scene1.md";
    let mut summary = p3_delete_summary(path);
    summary.puts.push(p3_tomb(1, 30, path));
    let mut edit = act(40, 2, "manuscript/ch1/scene1.md");
    edit.key = Some("f/k".to_owned());
    edit.added.insert(Marker { dev: 2, n: 3 });
    summary.acts.push(edit);
    let mut back = put(2, 50, "f/k", "manuscript/ch1/scene1.md");
    back.stored = true;
    back.blake3 = Some(B3::of(b"edited"));
    back.markers = BTreeSet::from([Marker { dev: 0, n: 0 }, Marker { dev: 2, n: 3 }]);
    summary.puts.push(back);
    let mut words = vec![vec![BTreeSet::new(); 2]; 27];
    words[26][1] = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    summary.snapshots = words;
    summary
}

#[test]
fn p3_excuses_a_delete_another_device_s_edit_beat() {
    assert!(!names(&check(&s703_edit_summary(), &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_return_with_no_writer_change_behind_it() {
    let mut stale = s703_edit_summary();
    stale.snapshots[26][1].insert(Marker { dev: 2, n: 3 });
    assert!(names(&check(&stale, &test_keys()), "P3"), "stale");
    let mut disjoint = s703_edit_summary();
    disjoint.puts[1].markers = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    assert!(names(&check(&disjoint, &test_keys()), "P3"), "disjoint");
    let mut copied = s703_edit_summary();
    copied.puts[1].dev = 0;
    assert!(names(&check(&copied, &test_keys()), "P3"), "copied");
    let mut markerless = s703_edit_summary();
    markerless.acts[1].added.clear();
    markerless.acts[1].kalem = false;
    assert!(names(&check(&markerless, &test_keys()), "P3"), "markerless");
}

fn s703_rename_summary(at: &str, dodge: bool) -> Summary {
    let mut summary = p3_delete_summary("trash/scene1.md");
    summary.puts.push(p3_tomb(1, 30, "trash/scene1.md"));
    let mut moved = act(40, 0, at);
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene1.md".to_owned());
    moved.key = Some("f/k".to_owned());
    summary.acts.push(moved);
    let pushed = if dodge {
        "manuscript/ch2/moved1-2.md".to_owned()
    } else {
        at.to_owned()
    };
    let mut back = put(0, 50, "f/k", &pushed);
    back.stored = true;
    back.markers = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    summary.puts.push(back);
    let mut words = vec![vec![BTreeSet::new(); 2]; 27];
    words[26][1] = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    summary.snapshots = words;
    summary
}

#[test]
fn p3_excuses_a_delete_another_device_s_rename_beat() {
    assert!(!names(
        &check(
            &s703_rename_summary("manuscript/ch2/moved0.md", false),
            &test_keys()
        ),
        "P3"
    ));
    assert!(!names(
        &check(
            &s703_rename_summary("manuscript/ch2/moved1.md", true),
            &test_keys()
        ),
        "P3"
    ));
    let mut early = s703_rename_summary("manuscript/ch2/moved0.md", false);
    early.acts[1].op = 20;
    assert!(!names(&check(&early, &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_return_a_case_only_respell_brought_back() {
    assert!(names(
        &check(
            &s703_rename_summary("manuscript/ch1/Scene1.md", false),
            &test_keys()
        ),
        "P3"
    ));
}

#[test]
fn p3_catches_a_rename_beat_whose_move_was_already_held() {
    let mut sent = s703_rename_summary("manuscript/ch2/moved0.md", false);
    let mut early = put(0, 45, "f/k", "manuscript/ch2/moved0.md");
    early.tomb = true;
    early.stored = true;
    sent.puts.insert(1, early);
    assert!(names(&check(&sent, &test_keys()), "P3"), "sent");
    let mut folder = s703_rename_summary("manuscript/ch2/moved0.md", false);
    folder.acts[1].folder = true;
    folder.acts[1].from = Some("manuscript/ch1".to_owned());
    folder.puts[1].path = "manuscript/ch2/moved0/scene1.md".to_owned();
    assert!(names(&check(&folder, &test_keys()), "P3"), "folder");
    let mut touched = s703_rename_summary("manuscript/ch2/moved0.md", false);
    touched.acts[1].op = 60;
    assert!(names(&check(&touched, &test_keys()), "P3"), "touched");
}

fn s704_summary() -> Summary {
    let stale = "manuscript/ch1/scene1.md";
    let live = "manuscript/ch2/moved3.md";
    let mut gone = act(57, 0, stale);
    gone.deleted = true;
    gone.key = Some("f/k".to_owned());
    gone.ident = Some("simid00".to_owned());
    let mut moved = put(1, 38, "f/k", live);
    moved.stored = true;
    let mut snaps = vec![vec![BTreeMap::new(); 2]; 59];
    for snap in snaps.iter_mut().take(58) {
        snap[0].insert(stale.to_owned(), "simid00".to_owned());
    }
    for snap in snaps.iter_mut().skip(39) {
        snap[1].insert(live.to_owned(), "simid00".to_owned());
    }
    let mut live1 = BTreeMap::new();
    live1.insert(live.to_owned(), b"---\nid: simid00\n---\n".to_vec());
    Summary {
        converged: true,
        live: vec![BTreeMap::new(), live1],
        log: vec![version(0, "f/k", live)],
        acts: vec![gone],
        puts: vec![moved],
        ident_snaps: snaps,
        ..Default::default()
    }
}

#[test]
fn p3_excuses_a_delete_of_a_stale_copy() {
    assert!(!names(&check(&s704_summary(), &test_keys()), "P3"));
}

#[test]
fn p3_catches_a_stale_copy_that_breaks_a_clause() {
    let mut returned = s704_summary();
    let mut back = put(1, 60, "f/k", "manuscript/ch2/moved3.md");
    back.stored = true;
    returned.puts.push(back);
    assert!(names(&check(&returned, &test_keys()), "P3"), "returned");
    let mut pushed = s704_summary();
    let mut own = put(0, 50, "f/k", "manuscript/ch1/scene1.md");
    own.stored = true;
    pushed.puts.push(own);
    assert!(names(&check(&pushed, &test_keys()), "P3"), "pushed");
    let mut same = s704_summary();
    same.log = vec![version(0, "f/k", "manuscript/ch1/scene1.md")];
    assert!(names(&check(&same, &test_keys()), "P3"), "same");
    let mut gone = s704_summary();
    gone.ident_snaps[58][1].clear();
    assert!(names(&check(&gone, &test_keys()), "P3"), "gone");
    let mut twin = s704_summary();
    twin.ident_snaps[58][1].clear();
    twin.ident_snaps[58][1].insert("manuscript/ch2/moved9.md".to_owned(), "simid00".to_owned());
    assert!(names(&check(&twin, &test_keys()), "P3"), "twin");
    let mut tombed = s704_summary();
    let mut tomb = version(1, "f/k", "manuscript/ch1/scene1.md");
    tomb.tomb = true;
    tombed.log.push(tomb);
    let mut sent = put(0, 60, "f/k", "manuscript/ch1/scene1.md");
    sent.tomb = true;
    sent.stored = true;
    tombed.puts.push(sent);
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/scene1.md".to_owned(),
            stamp_c: 1,
            stamp_d: "dddddddd".to_owned(),
            live: Some(B3::of(b"scene")),
            ident: Some("simid00".to_owned()),
        },
    );
    tombed.entries = vec![entries, BTreeMap::new()];
    assert!(names(&check(&tombed, &test_keys()), "P3"), "tombed");
}

fn touched_return_summary(touch_op: usize) -> Summary {
    let path = "manuscript/ch1/scene0.md";
    let mut summary = p3_delete_summary(path);
    let mut touch = act(touch_op, 2, path);
    touch.key = Some("f/k".to_owned());
    touch.added.insert(Marker { dev: 2, n: 3 });
    summary.acts.push(touch);
    let mut back = put(2, 50, "f/k", path);
    back.stored = true;
    back.markers = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    summary.puts.push(back);
    let mut words = vec![vec![BTreeSet::new(); 2]; 27];
    words[26][1] = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    summary.snapshots = words;
    summary
}

#[test]
fn p3_excuses_a_delete_touched_before_its_return() {
    assert!(!names(
        &check(&touched_return_summary(40), &test_keys()),
        "P3"
    ));
}

#[test]
fn p3_catches_a_delete_touched_only_after_its_return() {
    assert!(names(
        &check(&touched_return_summary(60), &test_keys()),
        "P3"
    ));
}

fn touched_no_return_summary() -> Summary {
    let path = "manuscript/ch1/scene0.md";
    let mut summary = p3_delete_summary(path);
    summary.puts.push(p3_tomb(1, 30, path));
    let mut touch = act(40, 2, path);
    touch.key = Some("f/k".to_owned());
    touch.added.insert(Marker { dev: 2, n: 3 });
    summary.acts.push(touch);
    let mut tomb = version(1, "f/k", path);
    tomb.tomb = true;
    summary.log = vec![tomb];
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        EntryInfo {
            path: path.to_owned(),
            stamp_c: 2,
            stamp_d: "dddddddd".to_owned(),
            live: Some(B3::of(b"scene")),
            ident: Some("simid00".to_owned()),
        },
    );
    summary.entries = vec![entries, BTreeMap::new()];
    summary
}

#[test]
fn p3_excuses_a_delete_touched_with_no_return() {
    assert!(!names(
        &check(&touched_no_return_summary(), &test_keys()),
        "P3"
    ));
}

#[test]
fn p3_excuses_only_an_unchanged_respell_after_a_stale_copy_delete() {
    let mut summary = s704_summary();
    let base = B3::of(b"base\n");
    summary.log[0].blake3 = Some(base);
    summary.puts[0].blake3 = Some(base);
    let mut respelled = put(1, 60, "f/k", "manuscript/ch2/Moved3.md");
    respelled.stored = true;
    respelled.blake3 = Some(base);
    let mut latest = version(1, "f/k", &respelled.path);
    latest.op = respelled.op;
    latest.blake3 = respelled.blake3;
    summary.puts.push(respelled);
    summary.log.push(latest);

    assert!(!names(&check(&summary, &test_keys()), "P3"), "same bytes");

    let edit = Some(B3::of(b"base!\n"));
    summary.puts[1].blake3 = edit;
    summary.log[1].blake3 = edit;
    assert!(names(&check(&summary, &test_keys()), "P3"), "edited bytes");
}
