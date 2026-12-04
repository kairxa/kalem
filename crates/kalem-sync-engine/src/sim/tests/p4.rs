use super::*;

#[test]
fn p4_catches_a_name_that_did_not_stick() {
    let mut moved = act(0, 0, "manuscript/ch2/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/a.md".to_owned());
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch2/a.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

fn s395_summary(locked: bool, waits: bool) -> Summary {
    let mut moved = act(69, 0, "manuscript/ch2/moved0.md");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene0.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch2/moved0.md".to_owned(), b"x\n".to_vec());
    let mut merge = batch(80, 0);
    merge.writes.push((
        "manuscript/ch2/moved0.md".to_owned(),
        B3::of(b"theirs\n"),
        None,
    ));
    let mut pending0 = BTreeMap::new();
    if waits {
        pending0.insert("f/k".to_owned(), None);
    }
    let mut locked0 = BTreeSet::new();
    if locked {
        locked0.insert("manuscript/ch2/moved0.md".to_owned());
    }
    Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        batches: vec![merge],
        pending: vec![pending0, BTreeMap::new()],
        locked: vec![locked0, BTreeSet::new()],
        ..Default::default()
    }
}

#[test]
fn p4_excuses_a_name_parked_behind_its_own_lock() {
    let summary = s395_summary(true, true);
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_parked_name_whose_lock_lifted_or_key_moved_on() {
    let unlocked = s395_summary(false, true);
    assert!(names(&check(&unlocked, &test_keys()), "P4"));
    let settled = s395_summary(true, false);
    assert!(names(&check(&settled, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_an_untracked_name_dropped_by_a_join() {
    let mut moved = act(49, 0, "manuscript/ch2/moved0.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene3.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut joined = batch(51, 0);
    joined.renames.push((
        "manuscript/ch2/moved0.md".to_owned(),
        "manuscript/ch1/scene3.md".to_owned(),
    ));
    joined.copies.push((
        "manuscript/ch2/moved0.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 7 }]),
    ));
    joined.writes.push((
        "manuscript/ch1/scene3.md".to_owned(),
        B3::of(b"theirs\n"),
        Some("simid03".to_owned()),
    ));
    joined.entries.insert(
        "manuscript/_folder.yaml".to_owned(),
        ("f/s".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut theirs = version(0, "f/r", "manuscript/ch1/scene3.md");
    theirs.blake3 = Some(B3::of(b"theirs\n"));
    theirs.dev = 1;
    theirs.op = 30;
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/scene3.md".to_owned(), b"theirs\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        batches: vec![joined],
        log: vec![theirs],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_join_without_an_adopt() {
    let mut made = act(49, 0, "manuscript/ch2/moved0.md");
    made.created = true;
    made.key = Some("f/k".to_owned());
    made.added = BTreeSet::from([Marker { dev: 0, n: 5 }]);
    let mut joined = batch(51, 0);
    joined.renames.push((
        "manuscript/ch2/moved0.md".to_owned(),
        "manuscript/ch1/scene3.md".to_owned(),
    ));
    joined.copies.push((
        "manuscript/ch2/moved0.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 5 }]),
    ));
    joined.entries.insert(
        "manuscript/_folder.yaml".to_owned(),
        ("f/s".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/scene3.md".to_owned(), b"theirs\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![made],
        batches: vec![joined],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_pushed_name_dropped_after_a_reject() {
    let mut moved = act(49, 0, "manuscript/ch2/moved0.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene3.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut joined = batch(51, 0);
    joined.renames.push((
        "manuscript/ch2/moved0.md".to_owned(),
        "manuscript/ch1/scene3.md".to_owned(),
    ));
    joined.copies.push((
        "manuscript/ch2/moved0.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 7 }]),
    ));
    joined.writes.push((
        "manuscript/ch1/scene3.md".to_owned(),
        B3::of(b"theirs\n"),
        Some("simid03".to_owned()),
    ));
    joined.entries.insert(
        "manuscript/_folder.yaml".to_owned(),
        ("f/s".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut theirs = version(0, "f/r", "manuscript/ch1/scene3.md");
    theirs.blake3 = Some(B3::of(b"theirs\n"));
    theirs.dev = 1;
    theirs.op = 30;
    let rejected = put(0, 51, "f/k", "manuscript/ch2/moved0.md");
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/scene3.md".to_owned(), b"theirs\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        batches: vec![joined],
        log: vec![theirs],
        puts: vec![rejected],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_tracked_name_dropped_by_a_join() {
    let mut moved = act(49, 0, "manuscript/ch2/moved0.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene3.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut joined = batch(51, 0);
    joined.renames.push((
        "manuscript/ch2/moved0.md".to_owned(),
        "manuscript/ch1/scene3.md".to_owned(),
    ));
    joined.copies.push((
        "manuscript/ch2/moved0.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 7 }]),
    ));
    joined.entries.insert(
        "manuscript/ch2/moved0.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/scene3.md".to_owned(), b"theirs\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        batches: vec![joined],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_join_whose_copy_misses_the_bytes() {
    let mut made = act(49, 0, "manuscript/ch2/moved0.md");
    made.created = true;
    made.key = Some("f/k".to_owned());
    made.added = BTreeSet::from([Marker { dev: 0, n: 5 }]);
    let mut joined = batch(51, 0);
    joined.renames.push((
        "manuscript/ch2/moved0.md".to_owned(),
        "manuscript/ch1/scene3.md".to_owned(),
    ));
    joined.copies.push((
        "manuscript/ch2/moved0.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 9 }]),
    ));
    joined.entries.insert(
        "manuscript/_folder.yaml".to_owned(),
        ("f/s".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/scene3.md".to_owned(), b"theirs\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![made],
        batches: vec![joined],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_name_a_first_sync_answer_discarded() {
    let mut moved = act(2, 1, "manuscript/ch1/Scene3.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene3.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/scene3.md".to_owned(), b"theirs\n".to_vec());
    let mut live1 = BTreeMap::new();
    live1.insert("manuscript/ch1/scene3.md".to_owned(), b"theirs\n".to_vec());
    let mut answer = batch(5, 1);
    answer.renames.push((
        "manuscript/ch1/Scene3.md".to_owned(),
        "manuscript/ch1/scene3.md".to_owned(),
    ));
    answer.writes.push((
        "manuscript/ch1/scene3.md".to_owned(),
        B3::of(b"theirs\n"),
        None,
    ));
    let summary = Summary {
        converged: true,
        live: vec![live0, live1],
        acts: vec![moved],
        batches: vec![answer],
        answers: vec![super::world::AnswerSeen {
            op: 5,
            dev: 1,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::KeepBoth,
            keys: Vec::new(),
        }],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_name_with_no_first_sync_answer() {
    let mut moved = act(2, 1, "manuscript/ch1/Scene3.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene3.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/scene3.md".to_owned(), b"theirs\n".to_vec());
    let mut live1 = BTreeMap::new();
    live1.insert("manuscript/ch1/scene3.md".to_owned(), b"theirs\n".to_vec());
    let mut answer = batch(5, 1);
    answer.renames.push((
        "manuscript/ch1/Scene3.md".to_owned(),
        "manuscript/ch1/scene3.md".to_owned(),
    ));
    answer.writes.push((
        "manuscript/ch1/scene3.md".to_owned(),
        B3::of(b"theirs\n"),
        None,
    ));
    let summary = Summary {
        converged: true,
        live: vec![live0, live1],
        acts: vec![moved],
        batches: vec![answer],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_name_after_a_use_this_answer() {
    let mut moved = act(2, 1, "manuscript/ch1/Scene3.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene3.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/scene3.md".to_owned(), b"theirs\n".to_vec());
    let mut live1 = BTreeMap::new();
    live1.insert("manuscript/ch1/scene3.md".to_owned(), b"theirs\n".to_vec());
    let mut answer = batch(5, 1);
    answer.renames.push((
        "manuscript/ch1/Scene3.md".to_owned(),
        "manuscript/ch1/scene3.md".to_owned(),
    ));
    answer.writes.push((
        "manuscript/ch1/scene3.md".to_owned(),
        B3::of(b"theirs\n"),
        None,
    ));
    let summary = Summary {
        converged: true,
        live: vec![live0, live1],
        acts: vec![moved],
        batches: vec![answer],
        answers: vec![super::world::AnswerSeen {
            op: 5,
            dev: 1,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::UseThis,
            keys: Vec::new(),
        }],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_name_waiting_on_a_locked_rename_source() {
    let mut moved = act(0, 0, "manuscript/ch2/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/a.md".to_owned());
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch2/a.md".to_owned(), b"x\n".to_vec());
    let mut deliver = batch(3, 1);
    deliver.renames.push((
        "manuscript/ch1/locked.md".to_owned(),
        "manuscript/ch2/a.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        batches: vec![deliver],
        locked: vec![
            BTreeSet::new(),
            BTreeSet::from(["manuscript/ch1/locked.md".to_owned()]),
        ],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_name_whose_rename_source_is_unlocked() {
    let mut moved = act(0, 0, "manuscript/ch2/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/a.md".to_owned());
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch2/a.md".to_owned(), b"x\n".to_vec());
    let mut deliver = batch(3, 1);
    deliver.renames.push((
        "manuscript/ch1/free.md".to_owned(),
        "manuscript/ch2/a.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        batches: vec![deliver],
        locked: vec![BTreeSet::new(), BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_name_with_no_delivering_rename() {
    let mut moved = act(0, 0, "manuscript/ch2/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/a.md".to_owned());
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch2/a.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        locked: vec![
            BTreeSet::new(),
            BTreeSet::from(["manuscript/ch1/locked.md".to_owned()]),
        ],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_rename_that_lost_its_key_race() {
    let mut moved = act(0, 1, "manuscript/ch2/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/a.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/CH1/a.md".to_owned(), b"x\n".to_vec());
    let mut live1 = BTreeMap::new();
    live1.insert("manuscript/CH1/a.md".to_owned(), b"x\n".to_vec());
    let lost = put(1, 0, "f/k", "manuscript/ch2/a.md");
    let mut won = put(0, 1, "f/k", "manuscript/CH1/a.md");
    won.stored = true;
    let mut copy = batch(2, 1);
    copy.copies.push((
        "manuscript/ch2/a.md".to_owned(),
        BTreeSet::from([Marker { dev: 1, n: 0 }]),
    ));
    let summary = Summary {
        converged: true,
        live: vec![live0, live1],
        acts: vec![moved],
        puts: vec![lost, won],
        batches: vec![copy],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_an_unpushed_name_copied_with_no_rival() {
    let marker = Marker { dev: 1, n: 0 };
    let mut made = act(5, 1, "manuscript/ch1/novel.md");
    made.created = true;
    made.key = Some("f/k1".to_owned());
    made.added.insert(marker);
    let mut copy = batch(40, 1);
    copy.copies.push((
        "manuscript/ch1/novel.md".to_owned(),
        BTreeSet::from([marker]),
    ));
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new()],
        acts: vec![made],
        batches: vec![copy],
        copies: vec![BTreeSet::new(), BTreeSet::from([marker])],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_an_unpushed_name_when_a_rival_landed_first() {
    let marker = Marker { dev: 1, n: 0 };
    let mut made = act(5, 1, "manuscript/ch1/novel.md");
    made.created = true;
    made.key = Some("f/k1".to_owned());
    made.added.insert(marker);
    let mut won = put(0, 9, "f/k1", "manuscript/ch1/novel.md");
    won.stored = true;
    let mut copy = batch(40, 1);
    copy.copies.push((
        "manuscript/ch1/novel.md".to_owned(),
        BTreeSet::from([marker]),
    ));
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new()],
        acts: vec![made],
        puts: vec![won],
        batches: vec![copy],
        copies: vec![BTreeSet::new(), BTreeSet::from([marker])],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_name_lost_to_a_bigger_key() {
    let mut made = act(5, 0, "manuscript/ch1/a.md");
    made.created = true;
    made.key = Some("f/aaa".to_owned());
    made.ident = Some("simid01".to_owned());
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/A.MD".to_owned(),
        ("f/bbb".to_owned(), b"x\n".to_vec()),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        remote,
        acts: vec![made],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_name_lost_to_a_smaller_key() {
    let mut made = act(5, 0, "manuscript/ch1/a.md");
    made.created = true;
    made.key = Some("f/bbb".to_owned());
    made.ident = Some("simid01".to_owned());
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/A.MD".to_owned(),
        ("f/aaa".to_owned(), b"x\n".to_vec()),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        remote,
        acts: vec![made],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_name_lost_to_an_oid_object() {
    let mut made = act(5, 0, "manuscript/ch1/a.md");
    made.created = true;
    made.key = Some("f/bbb".to_owned());
    made.ident = Some("simid01".to_owned());
    let rival = format!(
        "f/{}",
        crate::crypto::ids::oid(&test_keys().name, "manuscript/ch1/A.MD")
    );
    let mut remote = BTreeMap::new();
    remote.insert("manuscript/CH1/A.MD".to_owned(), (rival, b"x\n".to_vec()));
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        remote,
        acts: vec![made],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_name_with_a_stale_fault_on_another_key() {
    let mut moved = act(12, 0, "manuscript/ch2/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/a.md".to_owned());
    moved.key = Some("f/k1".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        acts: vec![moved],
        faults: vec![(10, "hide".to_owned(), Some("f/other".to_owned()))],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_name_when_a_rival_move_won_the_key() {
    let mut lost = act(13, 2, "manuscript/ch2/moved2.md");
    lost.renamed = true;
    lost.from = Some("manuscript/ch1/scene0.md".to_owned());
    lost.key = Some("f/k".to_owned());
    let mut won = act(7, 1, "trash/scene0.md");
    won.renamed = true;
    won.from = Some("manuscript/ch1/scene0.md".to_owned());
    won.key = Some("f/k".to_owned());
    let mut before = version(0, "f/k", "manuscript/ch1/scene0.md");
    before.dev = 0;
    before.op = 1;
    let mut landed = version(1, "f/k", "trash/scene0.md");
    landed.dev = 1;
    landed.op = 8;
    landed.base = Some((before.stamp_c, before.stamp_d.clone()));
    let mut trashed = put(1, 8, "f/k", "trash/scene0.md");
    trashed.stored = true;
    trashed.base = Some((before.stamp_c, before.stamp_d.clone()));
    let mut remote = BTreeMap::new();
    remote.insert(
        "trash/scene0.md".to_owned(),
        ("f/k".to_owned(), b"x\n".to_vec()),
    );
    let mut live = BTreeMap::new();
    live.insert("trash/scene0.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        remote,
        log: vec![before, landed],
        puts: vec![trashed],
        acts: vec![lost, won],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

fn s454_summary(live_path: &str, extra: Vec<PutInfo>, batches: Vec<BatchSeen>) -> Summary {
    let mut lost = act(13, 2, "manuscript/ch2/moved2.md");
    lost.renamed = true;
    lost.from = Some("manuscript/ch1/scene0.md".to_owned());
    lost.key = Some("f/k".to_owned());
    let mut won = act(7, 1, "trash/scene0.md");
    won.renamed = true;
    won.from = Some("manuscript/ch1/scene0.md".to_owned());
    won.key = Some("f/k".to_owned());
    let mut before = version(0, "f/k", "manuscript/ch1/scene0.md");
    before.op = 1;
    let mut landed = version(1, "f/k", "trash/scene0.md");
    landed.dev = 1;
    landed.op = 8;
    landed.base = Some((before.stamp_c, before.stamp_d.clone()));
    let mut trashed = put(1, 8, "f/k", "trash/scene0.md");
    trashed.stored = true;
    trashed.base = Some((before.stamp_c, before.stamp_d.clone()));
    trashed.stamp_c = landed.stamp_c;
    trashed.stamp_d = landed.stamp_d.clone();
    let mut puts = vec![trashed];
    puts.extend(extra);
    let mut remote = BTreeMap::new();
    remote.insert(live_path.to_owned(), ("f/k".to_owned(), b"x\n".to_vec()));
    let mut live = BTreeMap::new();
    live.insert(live_path.to_owned(), b"x\n".to_vec());
    Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        remote,
        log: vec![before, landed],
        puts,
        batches,
        acts: vec![lost, won],
        ..Default::default()
    }
}

fn s454_placement(dev: usize, op: usize) -> (Vec<PutInfo>, BatchSeen) {
    let mut placed = batch(op, dev);
    placed
        .renames
        .push(("trash/scene0.md".to_owned(), "trash/scene0-2.md".to_owned()));
    placed.entries.insert(
        "trash/scene0.md".to_owned(),
        ("f/k".to_owned(), 2, "d".to_owned()),
    );
    let mut holder = put(0, op, "f/a", "trash/scene0.md");
    holder.stored = true;
    let mut pushed = put(dev, op, "f/k", "trash/scene0-2.md");
    pushed.stored = true;
    (vec![holder, pushed], placed)
}

#[test]
fn p4_excuses_a_lost_name_whose_device_then_followed_the_rival() {
    let mut followed = put(2, 30, "f/k", "trash/scene0.md");
    followed.stored = true;
    followed.base = Some((2, "dddddddd".to_owned()));
    let summary = s454_summary("trash/scene0.md", vec![followed], Vec::new());
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_name_whose_device_followed_a_later_rival() {
    let mut summary = s454_summary("trash/scene0.md", Vec::new(), Vec::new());
    summary.acts[0].op = 5;
    let mut followed = put(2, 30, "f/k", "trash/scene0.md");
    followed.stored = true;
    followed.base = Some((2, "dddddddd".to_owned()));
    summary.puts.push(followed.clone());
    assert!(names(&check(&summary, &test_keys()), "P4"));
    let mut created = s454_summary("trash/scene0.md", vec![followed], Vec::new());
    created.acts[0].renamed = false;
    created.acts[0].from = None;
    created.acts[0].created = true;
    assert!(names(&check(&created, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_lost_name_whose_later_push_built_on_another_version() {
    let mut back = put(2, 30, "f/k", "trash/scene0.md");
    back.stored = true;
    back.base = Some((1, "dddddddd".to_owned()));
    let summary = s454_summary("trash/scene0.md", vec![back], Vec::new());
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_lost_name_whose_rival_the_layout_placed_on() {
    let (pushed, placed) = s454_placement(1, 20);
    let summary = s454_summary("trash/scene0-2.md", pushed, vec![placed]);
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_lost_name_whose_live_path_no_rival_placement_explains() {
    let (pushed, placed) = s454_placement(2, 20);
    let ours = s454_summary("trash/scene0-2.md", pushed, vec![placed]);
    assert!(names(&check(&ours, &test_keys()), "P4"));
    let (pushed, placed) = s454_placement(1, 5);
    let early = s454_summary("trash/scene0-2.md", pushed, vec![placed]);
    assert!(names(&check(&early, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_name_missing_despite_our_later_push() {
    let mut moved = act(12, 0, "manuscript/ch2/moved.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/a.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut rival = put(1, 8, "f/k", "trash/a.md");
    rival.stored = true;
    let mut ours = put(0, 13, "f/k", "manuscript/ch2/moved.md");
    ours.stored = true;
    let mut remote = BTreeMap::new();
    remote.insert("trash/a.md".to_owned(), ("f/k".to_owned(), b"x\n".to_vec()));
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        remote,
        puts: vec![rival, ours],
        acts: vec![moved],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_name_with_a_stale_fault_on_its_key() {
    let mut moved = act(12, 0, "manuscript/ch2/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/a.md".to_owned());
    moved.key = Some("f/k1".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        acts: vec![moved],
        faults: vec![(10, "hide".to_owned(), Some("f/k1".to_owned()))],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}
#[test]
fn p4_excuses_a_create_a_later_folder_move_covered() {
    let mut created = act(0, 1, "manuscript/ch1/a.md");
    created.created = true;
    let mut folder = act(2, 1, "manuscript/CH1");
    folder.renamed = true;
    folder.folder = true;
    folder.from = Some("manuscript/ch1".to_owned());
    let mut live1 = BTreeMap::new();
    live1.insert("manuscript/CH1/a.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), live1],
        acts: vec![created, folder],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_create_a_folder_move_did_not_cover() {
    let mut created = act(0, 1, "manuscript/ch1/a.md");
    created.created = true;
    let mut folder = act(2, 1, "manuscript/CH2");
    folder.renamed = true;
    folder.folder = true;
    folder.from = Some("manuscript/ch2".to_owned());
    let mut live1 = BTreeMap::new();
    live1.insert("manuscript/CH1/a.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), live1],
        acts: vec![created, folder],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_create_a_folder_move_predated() {
    let mut created = act(2, 1, "manuscript/ch1/a.md");
    created.created = true;
    let mut folder = act(0, 1, "manuscript/CH1");
    folder.renamed = true;
    folder.folder = true;
    folder.from = Some("manuscript/ch1".to_owned());
    let mut live1 = BTreeMap::new();
    live1.insert("manuscript/CH1/a.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), live1],
        acts: vec![created, folder],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_theft_with_no_recorded_rewrite() {
    let mut created = act(0, 1, "manuscript/ch1/scene1.md");
    created.created = true;
    created.key = Some("f/k1".to_owned());
    created.ident = Some("simid01".to_owned());
    let mut create = put(1, 1, "f/k1", "manuscript/ch1/scene1.md");
    create.stored = true;
    create.ident = Some("simid01".to_owned());
    let mut holder = put(0, 6, "f/k2", "manuscript/ch1/scene2.md");
    holder.stored = true;
    holder.ident = Some("simid02".to_owned());
    let mut tomb = put(1, 6, "f/k1", "manuscript/ch1/scene1.md");
    tomb.stored = true;
    tomb.tomb = true;
    let mut dodge = batch(6, 1);
    dodge.renames.push((
        "manuscript/ch1/scene1.md".to_owned(),
        "manuscript/ch1/scene2.md".to_owned(),
    ));
    let scene2 = b"---\nid: simid02\n---\nbody\n".to_vec();
    let summary = Summary {
        converged: true,
        live: vec![
            BTreeMap::from([("manuscript/ch1/scene2.md".to_owned(), scene2.clone())]),
            BTreeMap::from([("manuscript/ch1/scene2.md".to_owned(), scene2)]),
        ],
        remote: BTreeMap::from([(
            "manuscript/ch1/scene2.md".to_owned(),
            ("f/k2".to_owned(), b"---\nid: simid02\n---\nbody\n".to_vec()),
        )]),
        acts: vec![created],
        puts: vec![create, holder, tomb],
        batches: vec![dodge],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}
#[test]
fn p4_excuses_a_dodge_behind_a_smaller_holder() {
    let mut moved = act(0, 0, "manuscript/ch1/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/b.md".to_owned());
    moved.key = Some("f/zzz".to_owned());
    moved.ident = Some("ourid01".to_owned());
    let mut dodge = put(0, 1, "f/zzz", "manuscript/ch1/a-2.md");
    dodge.stored = true;
    let mut holder = put(1, 0, "f/aaa", "manuscript/ch1/a.md");
    holder.stored = true;
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/a-2.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        puts: vec![holder, dodge],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_dodge_behind_a_larger_holder() {
    let mut moved = act(0, 0, "manuscript/ch1/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/b.md".to_owned());
    moved.key = Some("f/aaa".to_owned());
    moved.ident = Some("ourid01".to_owned());
    let mut dodge = put(0, 1, "f/aaa", "manuscript/ch1/a-2.md");
    dodge.stored = true;
    let mut holder = put(1, 0, "f/zzz", "manuscript/ch1/a.md");
    holder.stored = true;
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/a-2.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        puts: vec![holder, dodge],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_dodge_whose_holder_moved_on() {
    let mut moved = act(0, 0, "manuscript/ch1/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/b.md".to_owned());
    moved.key = Some("f/aaa".to_owned());
    moved.ident = Some("ourid01".to_owned());
    let mut dodge = put(0, 1, "f/aaa", "manuscript/ch1/a-2.md");
    dodge.stored = true;
    let mut holder = put(1, 0, "f/zzz", "manuscript/ch1/a.md");
    holder.stored = true;
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/a-2.md".to_owned(), b"x\n".to_vec());
    let entry = EntryInfo {
        path: "manuscript/ch1/c.md".to_owned(),
        stamp_c: 9,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(b"x\n")),
        ident: Some("holderid".to_owned()),
    };
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        puts: vec![holder, dodge],
        entries: vec![
            BTreeMap::from([("f/zzz".to_owned(), entry)]),
            BTreeMap::new(),
        ],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_dodge_whose_holder_tombed() {
    let mut moved = act(60, 2, "manuscript/ch2/moved3.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene0.md".to_owned());
    moved.key = Some("f/pjpm".to_owned());
    moved.ident = Some("ourid01".to_owned());
    let mut dodge = put(2, 80, "f/pjpm", "manuscript/ch2/moved3-2.md");
    dodge.stored = true;
    let mut holder = put(0, 25, "f/y3gq", "manuscript/ch2/moved3.md");
    holder.stored = true;
    let mut held = version(65, "f/y3gq", "manuscript/ch2/moved3.md");
    held.dev = 0;
    held.op = 25;
    let mut tomb = version(91, "f/y3gq", "manuscript/ch2/moved3.md");
    tomb.dev = 2;
    tomb.op = 80;
    tomb.tomb = true;
    let mut live2 = BTreeMap::new();
    live2.insert("manuscript/ch2/moved3-2.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new(), live2],
        acts: vec![moved],
        puts: vec![holder, dodge],
        log: vec![held, tomb],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_dodge_whose_holder_left_first() {
    let mut moved = act(60, 2, "manuscript/ch2/moved3.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene0.md".to_owned());
    moved.key = Some("f/pjpm".to_owned());
    moved.ident = Some("ourid01".to_owned());
    let mut dodge = put(2, 80, "f/pjpm", "manuscript/ch2/moved3-2.md");
    dodge.stored = true;
    let mut holder = put(0, 25, "f/y3gq", "manuscript/ch2/moved3.md");
    holder.stored = true;
    let mut held = version(65, "f/y3gq", "manuscript/ch2/moved3.md");
    held.dev = 0;
    held.op = 25;
    let mut tomb = version(91, "f/y3gq", "manuscript/ch2/moved3.md");
    tomb.dev = 2;
    tomb.op = 50;
    tomb.tomb = true;
    let mut live2 = BTreeMap::new();
    live2.insert("manuscript/ch2/moved3-2.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new(), live2],
        acts: vec![moved],
        puts: vec![holder, dodge],
        log: vec![held, tomb],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_dodge_whose_holder_stayed() {
    let mut moved = act(0, 0, "manuscript/ch1/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/b.md".to_owned());
    moved.key = Some("f/aaa".to_owned());
    moved.ident = Some("ourid01".to_owned());
    let mut dodge = put(0, 1, "f/aaa", "manuscript/ch1/a-2.md");
    dodge.stored = true;
    let mut holder = put(1, 0, "f/zzz", "manuscript/ch1/a.md");
    holder.stored = true;
    let mut live0 = BTreeMap::new();
    live0.insert("manuscript/ch1/a-2.md".to_owned(), b"x\n".to_vec());
    let entry = EntryInfo {
        path: "manuscript/ch1/a.md".to_owned(),
        stamp_c: 9,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(b"x\n")),
        ident: Some("holderid".to_owned()),
    };
    let summary = Summary {
        converged: true,
        live: vec![live0, BTreeMap::new()],
        acts: vec![moved],
        puts: vec![holder, dodge],
        entries: vec![
            BTreeMap::from([("f/zzz".to_owned(), entry)]),
            BTreeMap::new(),
        ],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_missing_name_with_no_dodge_push() {
    let mut moved = act(0, 0, "manuscript/ch1/a.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/b.md".to_owned());
    moved.key = Some("f/zzz".to_owned());
    moved.ident = Some("ourid01".to_owned());
    let mut holder = put(1, 0, "f/aaa", "manuscript/ch1/a.md");
    holder.stored = true;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new()],
        acts: vec![moved],
        puts: vec![holder],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_race_loss_despite_a_later_same_path_push() {
    let mut lost = act(65, 2, "manuscript/ch2/moved0-2.md");
    lost.renamed = true;
    lost.from = Some("manuscript/ch1/scene3.md".to_owned());
    lost.key = Some("f/k".to_owned());
    let mut rival_act = act(59, 1, "manuscript/ch2/moved2.md");
    rival_act.renamed = true;
    rival_act.from = Some("manuscript/ch1/scene3.md".to_owned());
    rival_act.key = Some("f/k".to_owned());
    let mut v0 = version(0, "f/k", "manuscript/ch1/scene3.md");
    v0.dev = 2;
    v0.op = 50;
    let mut v1 = version(1, "f/k", "manuscript/ch2/moved2.md");
    v1.dev = 1;
    v1.op = 67;
    v1.stamp_c = 9;
    v1.stamp_d = "dddddddd".to_owned();
    let mut v2 = version(2, "f/k", "manuscript/ch2/moved2.md");
    v2.dev = 2;
    v2.op = 80;
    let mut rival = put(1, 67, "f/k", "manuscript/ch2/moved2.md");
    rival.stored = true;
    rival.stamp_c = 9;
    rival.stamp_d = "dddddddd".to_owned();
    let mut own = put(2, 80, "f/k", "manuscript/ch2/moved2.md");
    own.stored = true;
    let mut batch = batch(67, 2);
    batch
        .copies
        .push(("manuscript/ch2/moved0-2.md".to_owned(), BTreeSet::new()));
    let mut live_moved2 = BTreeMap::new();
    live_moved2.insert("manuscript/ch2/moved2.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live_moved2.clone(), live_moved2.clone(), live_moved2],
        acts: vec![lost, rival_act],
        puts: vec![rival, own],
        log: vec![v0, v1, v2],
        batches: vec![batch],
        remote: BTreeMap::from([(
            "manuscript/ch2/moved2.md".to_owned(),
            ("f/k".to_owned(), b"x\n".to_vec()),
        )]),
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_excuses_a_name_when_a_rival_edit_won_the_key() {
    let mut lost = act(29, 1, "research/rmoved4.markdown");
    lost.renamed = true;
    lost.from = Some("manuscript/ch1/scene3.md".to_owned());
    lost.key = Some("f/k".to_owned());
    let mut won = act(79, 0, "manuscript/ch1/scene3.md");
    won.key = Some("f/k".to_owned());
    let mut before = version(0, "f/k", "research/rmoved4.markdown");
    before.dev = 1;
    before.op = 78;
    let mut landed = version(1, "f/k", "manuscript/ch1/scene3.md");
    landed.dev = 0;
    landed.op = 80;
    landed.base = Some((before.stamp_c, before.stamp_d.clone()));
    let mut moved = put(0, 80, "f/k", "manuscript/ch1/scene3.md");
    moved.stored = true;
    moved.base = Some((before.stamp_c, before.stamp_d.clone()));
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/scene3.md".to_owned(),
        ("f/k".to_owned(), b"x\n".to_vec()),
    );
    let mut live = BTreeMap::new();
    live.insert("manuscript/ch1/scene3.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        remote,
        log: vec![before, landed],
        puts: vec![moved],
        acts: vec![lost, won],
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "P4"),
        "a rival edit behind the winning move excuses the lost name"
    );
}

#[test]
fn p4_catches_a_name_when_the_rival_only_deleted() {
    let mut lost = act(29, 1, "research/rmoved4.markdown");
    lost.renamed = true;
    lost.from = Some("manuscript/ch1/scene3.md".to_owned());
    lost.key = Some("f/k".to_owned());
    let mut deleted = act(79, 0, "manuscript/ch1/scene3.md");
    deleted.deleted = true;
    deleted.key = Some("f/k".to_owned());
    let mut before = version(0, "f/k", "research/rmoved4.markdown");
    before.dev = 1;
    before.op = 78;
    let mut landed = version(1, "f/k", "manuscript/ch1/scene3.md");
    landed.dev = 0;
    landed.op = 80;
    landed.base = Some((before.stamp_c, before.stamp_d.clone()));
    let mut moved = put(0, 80, "f/k", "manuscript/ch1/scene3.md");
    moved.stored = true;
    moved.base = Some((before.stamp_c, before.stamp_d.clone()));
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/scene3.md".to_owned(),
        ("f/k".to_owned(), b"x\n".to_vec()),
    );
    let mut live = BTreeMap::new();
    live.insert("manuscript/ch1/scene3.md".to_owned(), b"x\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        remote,
        log: vec![before, landed],
        puts: vec![moved],
        acts: vec![lost, deleted],
        ..Default::default()
    };
    assert!(
        names(&check(&summary, &test_keys()), "P4"),
        "a rival delete still fires"
    );
}

fn s531_summary() -> Summary {
    let (ours_op, rival_op) = (12, 14);
    let mut lost = act(10, 1, "manuscript/ch1/b.md");
    lost.renamed = true;
    lost.from = Some("manuscript/ch1/a.md".to_owned());
    lost.key = Some("f/k".to_owned());
    let mut moved = act(11, 0, "manuscript/ch1/c.md");
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/a.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut create = version(0, "f/k", "manuscript/ch1/a.md");
    create.dev = 2;
    create.op = 1;
    let mut ours = version(1, "f/k", "manuscript/ch1/b.md");
    ours.dev = 1;
    ours.op = ours_op;
    let mut theirs = version(2, "f/k", "manuscript/ch1/c.md");
    theirs.dev = 0;
    theirs.op = rival_op;
    let log = vec![create, ours, theirs];
    let mut mine = put(1, ours_op, "f/k", "manuscript/ch1/b.md");
    mine.stored = true;
    let mut rival = put(0, rival_op, "f/k", "manuscript/ch1/c.md");
    rival.stored = true;
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/c.md".to_owned(),
        ("f/k".to_owned(), b"x\n".to_vec()),
    );
    let mut live = BTreeMap::new();
    live.insert("manuscript/ch1/c.md".to_owned(), b"x\n".to_vec());
    Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        remote,
        log,
        puts: vec![mine, rival],
        acts: vec![lost, moved],
        ..Default::default()
    }
}

#[test]
fn p4_catches_a_name_a_rival_followed_after_it_landed() {
    assert!(names(&check(&s531_summary(), &test_keys()), "P4"));
    let mut dup = s531_summary();
    dup.acts[0].renamed = false;
    dup.acts[0].created = true;
    dup.acts[0].from = None;
    dup.acts[1].op = 9;
    dup.acts[1].renamed = false;
    dup.acts[1].created = true;
    dup.acts[1].from = None;
    dup.puts.remove(0);
    dup.log = vec![dup.log[2].clone()];
    dup.log[0].seq = 0;
    assert!(names(&check(&dup, &test_keys()), "P4"));
}

#[test]
fn p4_passes_a_rival_move_that_landed_first() {
    let mut refused = s531_summary();
    refused.puts[0].stored = false;
    refused.log.remove(1);
    refused.log[1].seq = 1;
    assert!(!names(&check(&refused, &test_keys()), "P4"));
    let mut unsent = s531_summary();
    unsent.puts.remove(0);
    unsent.log.remove(1);
    unsent.log[1].seq = 1;
    assert!(!names(&check(&unsent, &test_keys()), "P4"));
}

fn s533_summary() -> Summary {
    let mut lost = act(29, 1, "research/rmoved4.markdown");
    lost.renamed = true;
    lost.from = Some("manuscript/ch1/scene3.md".to_owned());
    lost.key = Some("f/k".to_owned());
    let mut back = act(79, 0, "manuscript/ch1/scene3.md");
    back.key = Some("f/k".to_owned());
    back.created = true;
    let mut before = version(0, "f/k", "research/rmoved4.markdown");
    before.dev = 1;
    before.op = 78;
    let mut landed = version(1, "f/k", "manuscript/ch1/scene3.md");
    landed.dev = 0;
    landed.op = 80;
    landed.base = Some((before.stamp_c, before.stamp_d.clone()));
    let mut ours = put(1, 78, "f/k", "research/rmoved4.markdown");
    ours.stored = true;
    ours.stamp_c = before.stamp_c;
    ours.stamp_d = before.stamp_d.clone();
    let mut moved = put(0, 80, "f/k", "manuscript/ch1/scene3.md");
    moved.stored = true;
    moved.stamp_c = landed.stamp_c;
    moved.stamp_d = landed.stamp_d.clone();
    moved.base = Some((before.stamp_c, before.stamp_d.clone()));
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/scene3.md".to_owned(),
        ("f/k".to_owned(), b"x\n".to_vec()),
    );
    let mut live = BTreeMap::new();
    live.insert("manuscript/ch1/scene3.md".to_owned(), b"x\n".to_vec());
    Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        remote,
        log: vec![before, landed],
        puts: vec![ours, moved],
        acts: vec![lost, back],
        ..Default::default()
    }
}

#[test]
fn p4_excuses_a_name_a_later_act_at_its_key_moved() {
    assert!(!names(&check(&s533_summary(), &test_keys()), "P4"));
    let mut put_back = s533_summary();
    put_back.acts[1].created = false;
    put_back.acts[1].ident = Some("simid03".to_owned());
    put_back.acts[1].added.insert(Marker { dev: 0, n: 10 });
    put_back.ident_snaps = vec![vec![BTreeMap::new(); 3]; 80];
    put_back.ident_snaps[78][0].insert("manuscript/ch1/scene3.md".to_owned(), "simid09".to_owned());
    assert!(!names(&check(&put_back, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_later_act_that_did_not_move_the_key() {
    let mut same_dev = s533_summary();
    same_dev.acts[1].dev = 1;
    same_dev.puts[1].dev = 1;
    assert!(names(&check(&same_dev, &test_keys()), "P4"));
    let mut unlanded = s533_summary();
    unlanded.puts[1].stored = false;
    assert!(names(&check(&unlanded, &test_keys()), "P4"));
    let mut touch = s533_summary();
    touch.acts[1].created = false;
    touch.acts[1].ident = Some("simid03".to_owned());
    touch.acts[1].added.insert(Marker { dev: 0, n: 9 });
    touch.ident_snaps = vec![vec![BTreeMap::new(); 3]; 80];
    touch.ident_snaps[78][0].insert("manuscript/ch1/scene3.md".to_owned(), "simid03".to_owned());
    assert!(names(&check(&touch, &test_keys()), "P4"));
    let mut other = s533_summary();
    other.acts[1].key = Some("f/j".to_owned());
    assert!(names(&check(&other, &test_keys()), "P4"));
    let mut racing = s533_summary();
    racing.acts[1].op = 77;
    assert!(names(&check(&racing, &test_keys()), "P4"));
}

fn s614_summary(pushed_at: &str, holder: Option<(&str, usize)>) -> Summary {
    let mut summary = s533_summary();
    summary.puts[1].path = pushed_at.to_owned();
    summary.log[1].path = pushed_at.to_owned();
    summary.log[1].seq = 2;
    if let Some((path, seq)) = holder {
        let mut taken = version(seq, "f/h", path);
        taken.stamp_c = 50;
        summary.log.push(taken);
    }
    summary
}

#[test]
fn p4_excuses_a_later_act_whose_push_took_its_free_name() {
    let summary = s614_summary(
        "manuscript/ch1/scene3-3.md",
        Some(("manuscript/ch1/scene3.md", 1)),
    );
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_later_push_at_an_unrelated_or_unforced_name() {
    let unrelated = s614_summary(
        "manuscript/ch1/other.md",
        Some(("manuscript/ch1/scene3.md", 1)),
    );
    assert!(names(&check(&unrelated, &test_keys()), "P4"));
    let unforced = s614_summary("manuscript/ch1/scene3-3.md", None);
    assert!(names(&check(&unforced, &test_keys()), "P4"));
    let after = s614_summary(
        "manuscript/ch1/scene3-3.md",
        Some(("manuscript/ch1/scene3.md", 5)),
    );
    assert!(names(&check(&after, &test_keys()), "P4"));
}

fn s615_summary(tomb: bool, recreated: bool) -> Summary {
    let old = "manuscript/ch1/scene2.md";
    let mut moved = act(73, 0, "manuscript/ch2/moved0.md");
    moved.renamed = true;
    moved.from = Some(old.to_owned());
    moved.key = Some("f/k".to_owned());
    let mut acts = vec![moved];
    if recreated {
        let mut again = act(65, 1, old);
        again.key = Some("f/k".to_owned());
        again.ident = Some("simid02".to_owned());
        again.added.insert(Marker { dev: 1, n: 10 });
        acts.push(again);
    }
    let mut snaps = vec![vec![BTreeMap::new(); 3]; 81];
    snaps[65][1].insert(old.to_owned(), "simedit0000".to_owned());
    let mut ours_v = version(1, "f/k", "manuscript/ch2/moved0.md");
    ours_v.dev = 0;
    ours_v.op = 76;
    let mut rival_v = version(2, "f/k", old);
    rival_v.dev = 1;
    rival_v.op = 77;
    let mut ours = put(0, 76, "f/k", "manuscript/ch2/moved0.md");
    ours.stored = true;
    ours.stamp_c = ours_v.stamp_c;
    ours.stamp_d = ours_v.stamp_d.clone();
    let mut rival = put(1, 77, "f/k", old);
    rival.stored = true;
    rival.stamp_c = rival_v.stamp_c;
    rival.stamp_d = rival_v.stamp_d.clone();
    rival.base = Some((ours_v.stamp_c, ours_v.stamp_d.clone()));
    let mut puts = vec![ours, rival];
    let mut log = vec![ours_v, rival_v];
    if tomb {
        let mut gone = put(1, 37, "f/k", old);
        gone.stored = true;
        gone.tomb = true;
        puts.insert(0, gone);
        let mut gone_v = version(0, "f/k", old);
        gone_v.tomb = true;
        gone_v.dev = 1;
        gone_v.op = 37;
        log.insert(0, gone_v);
    }
    let mut live = BTreeMap::new();
    live.insert(old.to_owned(), b"x\n".to_vec());
    Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        log,
        puts,
        acts,
        ident_snaps: snaps,
        ..Default::default()
    }
}

#[test]
fn p4_excuses_a_move_that_lost_to_a_recreation_over_a_tomb() {
    assert!(!names(
        &check(&s615_summary(true, true), &test_keys()),
        "P4"
    ));
}

#[test]
fn p4_catches_a_move_lost_with_no_tomb_or_no_recreation() {
    assert!(names(
        &check(&s615_summary(false, true), &test_keys()),
        "P4"
    ));
    assert!(names(
        &check(&s615_summary(true, false), &test_keys()),
        "P4"
    ));
}

fn s616_summary(entry: bool, fault: bool) -> Summary {
    let old = "manuscript/ch1/scene2.md";
    let moved_to = "codex/characters/cmoved5.md";
    let mut moved = act(67, 1, moved_to);
    moved.renamed = true;
    moved.from = Some(old.to_owned());
    moved.key = Some("f/k".to_owned());
    let mut stored = version(0, "f/k", old);
    stored.op = 3;
    let mut join = batch(80, 1);
    join.renames.push((moved_to.to_owned(), old.to_owned()));
    if entry {
        join.entries
            .insert(old.to_owned(), ("f/k".to_owned(), 1, "dddddddd".to_owned()));
    }
    let mut live = BTreeMap::new();
    live.insert(old.to_owned(), b"x\n".to_vec());
    Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        log: vec![stored],
        acts: vec![moved],
        batches: vec![join],
        faults: if fault {
            vec![(15, "corrupt".to_owned(), Some("f/k".to_owned()))]
        } else {
            Vec::new()
        },
        ..Default::default()
    }
}

#[test]
fn p4_excuses_a_move_inside_an_unopened_hold_without_an_entry() {
    assert!(!names(
        &check(&s616_summary(false, true), &test_keys()),
        "P4"
    ));
}

#[test]
fn p4_catches_a_move_undone_with_an_entry_or_no_hold() {
    assert!(names(&check(&s616_summary(true, true), &test_keys()), "P4"));
    assert!(names(
        &check(&s616_summary(false, false), &test_keys()),
        "P4"
    ));
}

fn s493_summary(copy_stands: bool) -> Summary {
    let to = "manuscript/ch1/Scene5.md";
    let theirs = B3::of(b"theirs");
    let mut renamed = act(48, 1, to);
    renamed.from = Some("manuscript/ch1/scene5.md".to_owned());
    renamed.renamed = true;
    renamed.key = Some("f/k".to_owned());
    renamed.ident = Some("simid05".to_owned());
    let mut refused = put(1, 60, "f/k", to);
    refused.stored = false;
    let ours: BTreeSet<Marker> = [Marker { dev: 1, n: 4 }, Marker { dev: 1, n: 5 }].into();
    let mut join = batch(60, 1);
    join.copies.push((to.to_owned(), ours.clone()));
    join.renames
        .push((to.to_owned(), "manuscript/ch1/scene5.md".to_owned()));
    join.writes.push((
        "manuscript/ch1/scene5.md".to_owned(),
        theirs,
        Some("simid05".to_owned()),
    ));
    let mut stored = version(0, "f/k", "manuscript/ch1/scene5.md");
    stored.op = 42;
    stored.blake3 = Some(theirs);
    Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new()],
        acts: vec![renamed],
        puts: vec![refused],
        batches: vec![join],
        log: vec![stored],
        copies: vec![
            BTreeSet::new(),
            if copy_stands { ours } else { BTreeSet::new() },
        ],
        kept: vec![BTreeSet::new(); 2],
        ..Default::default()
    }
}

#[test]
fn p4_excuses_a_pushed_name_whose_join_copy_stands() {
    let summary = s493_summary(true);
    assert!(!names(&check(&summary, &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_pushed_name_whose_join_copy_is_gone() {
    let summary = s493_summary(false);
    assert!(names(&check(&summary, &test_keys()), "P4"));
}

fn s572_summary(copy_stands: bool) -> Summary {
    let at = "manuscript/ch1/a.md";
    let moved = "manuscript/ch2/b.md";
    let theirs = b"---\nid: simid01\n---\nm:0.0\nm:1.1\n".to_vec();
    let held = BTreeSet::from([Marker { dev: 0, n: 0 }, Marker { dev: 0, n: 7 }]);
    let mut broke = act(3, 0, at);
    broke.kalem = false;
    broke.broke = true;
    broke.key = Some("f/k".to_owned());
    broke.added = BTreeSet::from([Marker { dev: 0, n: 7 }]);
    let mut moving = act(5, 0, moved);
    moving.from = Some(at.to_owned());
    moving.key = Some("f/k".to_owned());
    moving.renamed = true;
    let mut held_arm = batch(9, 0);
    held_arm.copies = vec![(moved.to_owned(), held.clone())];
    held_arm.renames = vec![(moved.to_owned(), at.to_owned())];
    held_arm.writes = vec![(at.to_owned(), B3::of(&theirs), Some("simid01".to_owned()))];
    held_arm
        .entries
        .insert(at.to_owned(), ("f/k".to_owned(), 1, "dddddddd".to_owned()));
    let mut newer = version(1, "f/k", at);
    newer.dev = 1;
    newer.op = 8;
    newer.blake3 = Some(B3::of(&theirs));
    let live = BTreeMap::from([(at.to_owned(), theirs.clone())]);
    Summary {
        converged: true,
        live: vec![live.clone(), live],
        acts: vec![broke, moving],
        batches: vec![held_arm],
        log: vec![newer],
        copies: vec![
            if copy_stands { held } else { BTreeSet::new() },
            BTreeSet::new(),
        ],
        ..Default::default()
    }
}

#[test]
fn p4_excuses_a_held_broken_name_r7_3_took_with_its_copy() {
    assert!(!names(&check(&s572_summary(true), &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_held_broken_name_with_no_standing_copy() {
    assert!(names(&check(&s572_summary(false), &test_keys()), "P4"));
    let mut unbroken = s572_summary(true);
    unbroken.acts[0].broke = false;
    assert!(names(&check(&unbroken, &test_keys()), "P4"));
    let mut late = s572_summary(true);
    late.acts[0].op = 6;
    assert!(names(&check(&late, &test_keys()), "P4"));
    let mut edited = s572_summary(true);
    let mut edit = act(7, 0, "manuscript/ch2/b.md");
    edit.key = Some("f/k".to_owned());
    edit.added = BTreeSet::from([Marker { dev: 0, n: 8 }]);
    edited.acts.push(edit);
    assert!(names(&check(&edited, &test_keys()), "P4"));
    let mut own = s572_summary(true);
    own.log[0].dev = 0;
    assert!(names(&check(&own, &test_keys()), "P4"));
}

fn s573_summary(rival_first: bool) -> Summary {
    let mut tie = s531_summary();
    tie.puts[1].op = 12;
    tie.log[2].op = 12;
    if rival_first {
        tie.log.swap(1, 2);
        tie.log[1].seq = 1;
        tie.log[2].seq = 2;
    }
    tie
}

#[test]
fn p4_orders_a_same_op_rival_by_the_log() {
    assert!(names(&check(&s573_summary(false), &test_keys()), "P4"));
}

#[test]
fn p4_passes_a_same_op_rival_the_log_puts_first() {
    assert!(!names(&check(&s573_summary(true), &test_keys()), "P4"));
}

fn s574_summary() -> Summary {
    let from = "manuscript/ch1/a.md";
    let name = "manuscript/ch2/moved.md";
    let ours = b"---\nid: simid04\n---\nm:0.4\n".to_vec();
    let other = b"---\nid: simid06\n---\nm:1.6\n".to_vec();
    let key = id_key(name, "simid04");
    let mut moving = act(5, 0, name);
    moving.from = Some(from.to_owned());
    moving.key = Some(key.clone());
    moving.ident = Some("simid04".to_owned());
    moving.renamed = true;
    let mut onto = act(6, 1, name);
    onto.from = Some("research/note6.md".to_owned());
    onto.key = Some(id_key(name, "simid06"));
    onto.ident = Some("simid06".to_owned());
    onto.kalem = false;
    onto.renamed = true;
    let mut remote = BTreeMap::new();
    remote.insert(from.to_owned(), (key, ours.clone()));
    remote.insert(name.to_owned(), (id_key(name, "simid06"), other.clone()));
    Summary {
        converged: true,
        live: vec![
            BTreeMap::from([(name.to_owned(), ours.clone())]),
            BTreeMap::from([(name.to_owned(), other), (from.to_owned(), ours)]),
        ],
        remote,
        acts: vec![moving, onto],
        insensitive: vec![false, false],
        ..Default::default()
    }
}

#[test]
fn p4_catches_a_name_the_devices_split_between_two_keys() {
    assert!(names(&check(&s574_summary(), &test_keys()), "P4"));
}

#[test]
fn p4_passes_a_name_every_device_agrees_on() {
    let name = "manuscript/ch2/moved.md";
    let mut agreed = s574_summary();
    let ours = agreed.live[0][name].clone();
    agreed.live[1].insert(name.to_owned(), ours.clone());
    let key = agreed.acts[0].key.clone().expect("a key");
    agreed.remote.insert(name.to_owned(), (key.clone(), ours));
    assert!(!names(&check(&agreed, &test_keys()), "P4"));
    let mut taken = s574_summary();
    let other = taken.live[1][name].clone();
    taken.live[0].insert(name.to_owned(), other);
    assert!(!names(&check(&taken, &test_keys()), "P4"));
    let mut vault = s574_summary();
    vault.acts.truncate(1);
    let ours = vault.live[0][name].clone();
    vault.remote.insert(name.to_owned(), (key.clone(), ours));
    assert!(!names(&check(&vault, &test_keys()), "P4"));
    let later = "manuscript/ch2/later.md";
    let mut moved_on = s574_summary();
    moved_on.acts[1].key = Some(key);
    moved_on.acts[1].from = Some(name.to_owned());
    moved_on.acts[1].path = later.to_owned();
    for files in &mut moved_on.live {
        files.insert(later.to_owned(), b"m:0.5\n".to_vec());
    }
    assert!(!names(&check(&moved_on, &test_keys()), "P4"));
}

fn s711_summary() -> Summary {
    let mut rival_moved = act(33, 1, "manuscript/ch2/b.md");
    rival_moved.renamed = true;
    rival_moved.from = Some("manuscript/ch1/a.md".to_owned());
    rival_moved.key = Some("f/k".to_owned());
    let mut ours = act(34, 2, "manuscript/ch2/c.md");
    ours.renamed = true;
    ours.from = Some("manuscript/ch1/a.md".to_owned());
    ours.key = Some("f/k".to_owned());
    let mut create = version(0, "f/k", "manuscript/ch1/a.md");
    create.dev = 1;
    create.op = 1;
    let mut rival = version(1, "f/k", "manuscript/ch2/b.md");
    rival.dev = 1;
    rival.op = 36;
    rival.at = 100;
    rival.stamp_c = 13;
    rival.stamp_d = "dev1dev1".to_owned();
    let mut follow = version(2, "f/k", "manuscript/ch2/b.md");
    follow.dev = 2;
    follow.op = 78;
    follow.stamp_c = 67;
    follow.stamp_d = "dev2dev2".to_owned();
    follow.base = Some((13, "dev1dev1".to_owned()));
    let mut rival_put = put(1, 36, "f/k", "manuscript/ch2/b.md");
    rival_put.stored = true;
    rival_put.at = 100;
    rival_put.stamp_c = 13;
    rival_put.stamp_d = "dev1dev1".to_owned();
    let mut refused = put(2, 36, "f/k", "manuscript/ch2/c.md");
    refused.at = 100;
    refused.stamp_c = 13;
    refused.stamp_d = "dev2dev2".to_owned();
    let mut follow_put = put(2, 78, "f/k", "manuscript/ch2/b.md");
    follow_put.stored = true;
    follow_put.stamp_c = 67;
    follow_put.stamp_d = "dev2dev2".to_owned();
    follow_put.base = Some((13, "dev1dev1".to_owned()));
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch2/b.md".to_owned(),
        ("f/k".to_owned(), b"x\n".to_vec()),
    );
    let mut live = BTreeMap::new();
    live.insert("manuscript/ch2/b.md".to_owned(), b"x\n".to_vec());
    Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        remote,
        log: vec![create, rival, follow],
        puts: vec![rival_put, refused, follow_put],
        acts: vec![rival_moved, ours],
        ..Default::default()
    }
}

#[test]
fn p4_excuses_a_same_tick_race_our_device_lost_then_followed() {
    assert!(!names(&check(&s711_summary(), &test_keys()), "P4"));
}

#[test]
fn p4_catches_a_refused_push_from_another_round_or_counter() {
    let mut other_round = s711_summary();
    other_round.puts[1].at = 200;
    assert!(names(&check(&other_round, &test_keys()), "P4"));
    let mut other_counter = s711_summary();
    other_counter.puts[1].stamp_c = 14;
    assert!(names(&check(&other_counter, &test_keys()), "P4"));
}
