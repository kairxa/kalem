use super::*;

#[test]
fn p2_catches_a_causeless_copy() {
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        copies: vec![BTreeSet::from([Marker { dev: 0, n: 0 }])],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P2"));
}

#[test]
fn p2_catches_a_copy_with_only_global_excuses() {
    let marker = Marker { dev: 0, n: 0 };
    let mut other = batch(3, 0);
    other.copies.push((
        "manuscript/ch1/other.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 1 }]),
    ));
    other.writes.push((
        "manuscript/ch1/wrote.md".to_owned(),
        crate::model::B3::of(b"wrote"),
        None,
    ));
    let mut ext = act(1, 0, "manuscript/ch1/a.md");
    ext.kalem = false;
    let mut ext2 = act(2, 0, "manuscript/ch1/b.md");
    ext2.kalem = false;
    let mut ext3 = act(3, 0, "manuscript/ch1/c.md");
    ext3.kalem = false;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![other],
        acts: vec![ext, ext2, ext3],
        crashes: vec![super::world::CrashSeen {
            op: 4,
            dev: 0,
            lost_state: false,
        }],
        answers: vec![super::world::AnswerSeen {
            op: 0,
            dev: 0,
            ask: super::world::AskKind::Missing,
            choice: crate::engine::Choice::Dismiss,
            keys: Vec::new(),
        }],
        snapshots: vec![vec![BTreeSet::from([marker])]],
        copies: vec![BTreeSet::from([marker])],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P2"));
}

#[test]
fn p2_excuses_a_copy_behind_a_keep_both_answer() {
    let marker = Marker { dev: 0, n: 0 };
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        answers: vec![super::world::AnswerSeen {
            op: 0,
            dev: 0,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::KeepBoth,
            keys: Vec::new(),
        }],
        snapshots: vec![vec![BTreeSet::from([marker])]],
        copies: vec![BTreeSet::from([marker])],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P2"));
}

#[test]
fn p2_excuses_a_copy_paired_with_its_taking_write() {
    let marker = Marker { dev: 0, n: 0 };
    let mut paired = batch(2, 0);
    paired
        .copies
        .push(("manuscript/ch1/a.md".to_owned(), BTreeSet::from([marker])));
    paired.writes.push((
        "manuscript/ch1/a.md".to_owned(),
        crate::model::B3::of(b"theirs"),
        None,
    ));
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![paired],
        copies: vec![BTreeSet::from([marker])],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P2"));
}

#[test]
fn p2_catches_a_copy_whose_older_op_v_adopted() {
    let marker = Marker { dev: 1, n: 0 };
    let mut theirs = version(0, "f/k", "manuscript/ch1/a.md");
    theirs.dev = 1;
    theirs.op = 5;
    theirs.markers.insert(marker);
    theirs.markers.insert(Marker { dev: 1, n: 1 });
    let mut won = version(1, "f/k", "manuscript/ch1/a.md");
    won.dev = 0;
    won.op = 9;
    won.base = Some((theirs.stamp_c, theirs.stamp_d.clone()));
    won.markers.insert(Marker { dev: 0, n: 0 });
    let mut copy = batch(7, 0);
    copy.copies
        .push(("manuscript/ch1/a.md".to_owned(), BTreeSet::from([marker])));
    let mut old = act(3, 0, "manuscript/ch1/a.md");
    old.added.insert(marker);
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        log: vec![theirs, won],
        batches: vec![copy],
        acts: vec![old],
        copies: vec![BTreeSet::from([marker])],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P2"));
}

#[test]
fn p2_excuses_a_theirs_copy_after_keep_ours() {
    let marker = Marker { dev: 1, n: 0 };
    let mut theirs = version(0, "f/k", "manuscript/ch1/a.md");
    theirs.dev = 1;
    theirs.op = 1;
    theirs.markers.insert(marker);
    let mut won = version(1, "f/k", "manuscript/ch1/a.md");
    won.dev = 0;
    won.op = 5;
    won.base = Some((theirs.stamp_c, theirs.stamp_d.clone()));
    won.markers.insert(Marker { dev: 0, n: 0 });
    let mut copy = batch(4, 0);
    copy.copies
        .push(("manuscript/ch1/a.md".to_owned(), BTreeSet::from([marker])));
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        log: vec![theirs, won],
        batches: vec![copy],
        acts: vec![act(3, 0, "manuscript/ch1/a.md")],
        copies: vec![BTreeSet::from([marker])],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P2"));
}
