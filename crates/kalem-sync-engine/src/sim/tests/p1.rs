use super::*;

#[test]
fn p1_catches_a_causeless_displacement() {
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.markers.insert(Marker { dev: 1, n: 0 });
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

fn s394_summary(downloaded: bool, create_markers: Option<Vec<Marker>>) -> Summary {
    let v_bytes = B3::of(b"v66");
    let mut moved = version(1, "f/k", "manuscript/ch2/moved3.md");
    moved.op = 47;
    moved.markers.insert(Marker { dev: 0, n: 0 });
    moved.blake3 = Some(v_bytes);
    let mut holder = version(2, "f/k", "manuscript/ch1/scene0.md");
    holder.op = 47;
    holder.dev = 1;
    holder.base = Some((moved.stamp_c, moved.stamp_d.clone()));
    holder.markers.insert(Marker { dev: 1, n: 1 });
    let mut batches = Vec::new();
    if downloaded {
        let mut download = batch(47, 1);
        download.writes.push((
            "manuscript/ch2/moved3.md".to_owned(),
            v_bytes,
            Some("simid00".to_owned()),
        ));
        batches.push(download);
    }
    let mut puts = Vec::new();
    if let Some(markers) = create_markers {
        let mut create = put(1, 47, "f/new", "manuscript/ch2/moved3.md");
        create.stored = true;
        create.markers = markers.into_iter().collect();
        puts.push(create);
    }
    Summary {
        converged: true,
        log: vec![moved, holder],
        batches,
        puts,
        copies: vec![BTreeSet::new(), BTreeSet::new()],
        kept: vec![BTreeSet::new(), BTreeSet::new()],
        ..Default::default()
    }
}

#[test]
fn p1_excuses_a_holder_push_beside_a_reided_download() {
    let summary = s394_summary(true, Some(vec![Marker { dev: 0, n: 0 }]));
    assert!(!names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_holder_push_without_its_reided_copy() {
    let none = s394_summary(true, None);
    assert!(names(&check(&none, &test_keys()), "P1"));
    let partial = s394_summary(true, Some(vec![Marker { dev: 1, n: 1 }]));
    assert!(names(&check(&partial, &test_keys()), "P1"));
    let undownloaded = s394_summary(false, Some(vec![Marker { dev: 0, n: 0 }]));
    assert!(names(&check(&undownloaded, &test_keys()), "P1"));
}

#[test]
fn p1_excuses_an_overwrite_after_a_move_out_and_recreate() {
    let mut first = version(0, "f/k", "research/note6.md");
    first.markers = BTreeSet::from([Marker { dev: 0, n: 1 }]);
    first.op = 14;
    let mut second = version(1, "f/k", "manuscript/ch2/moved3.md");
    second.stamp_c = 81;
    second.base = Some((1, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 8 }]);
    second.op = 62;
    let mut moved = act(52, 0, "research/note6.txt");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("research/note6.md".to_owned());
    moved.key = Some("f/moved".to_owned());
    let mut fresh = act(56, 0, "research/note6.md");
    fresh.key = Some("f/k".to_owned());
    fresh.added = BTreeSet::from([Marker { dev: 0, n: 8 }]);
    let mut live = BTreeMap::new();
    live.insert("research/note6.txt".to_owned(), b"m:0.1\n".to_vec());
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![moved, fresh],
        live: vec![live],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_drop_whose_move_out_happened_elsewhere() {
    let mut first = version(0, "f/k", "research/note6.md");
    first.markers = BTreeSet::from([Marker { dev: 0, n: 1 }]);
    first.op = 14;
    let mut second = version(1, "f/k", "manuscript/ch2/moved3.md");
    second.stamp_c = 81;
    second.base = Some((1, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 8 }]);
    second.op = 62;
    let mut moved = act(52, 1, "research/note6.txt");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("research/note6.md".to_owned());
    moved.key = Some("f/moved".to_owned());
    let mut fresh = act(56, 1, "research/note6.md");
    fresh.key = Some("f/k".to_owned());
    fresh.added = BTreeSet::from([Marker { dev: 0, n: 8 }]);
    let mut live = BTreeMap::new();
    live.insert("research/note6.txt".to_owned(), b"m:0.1\n".to_vec());
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![moved, fresh],
        live: vec![BTreeMap::new(), live],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_move_out_and_recreate_whose_moved_file_lost_the_markers() {
    let mut first = version(0, "f/k", "research/note6.md");
    first.markers = BTreeSet::from([Marker { dev: 0, n: 1 }]);
    first.op = 14;
    let mut second = version(1, "f/k", "manuscript/ch2/moved3.md");
    second.stamp_c = 81;
    second.base = Some((1, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 8 }]);
    second.op = 62;
    let mut moved = act(52, 0, "research/note6.txt");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("research/note6.md".to_owned());
    moved.key = Some("f/moved".to_owned());
    let mut fresh = act(56, 0, "research/note6.md");
    fresh.key = Some("f/k".to_owned());
    fresh.added = BTreeSet::from([Marker { dev: 0, n: 8 }]);
    let mut live = BTreeMap::new();
    live.insert("research/note6.txt".to_owned(), b"m:0.8\n".to_vec());
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![moved, fresh],
        live: vec![live],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_recreate_before_its_move_out() {
    let mut first = version(0, "f/k", "research/note6.md");
    first.markers = BTreeSet::from([Marker { dev: 0, n: 1 }]);
    first.op = 14;
    let mut second = version(1, "f/k", "manuscript/ch2/moved3.md");
    second.stamp_c = 81;
    second.base = Some((1, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 8 }]);
    second.op = 62;
    let mut moved = act(58, 0, "research/note6.txt");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("research/note6.md".to_owned());
    moved.key = Some("f/moved".to_owned());
    let mut fresh = act(56, 0, "research/note6.md");
    fresh.key = Some("f/k".to_owned());
    fresh.added = BTreeSet::from([Marker { dev: 0, n: 8 }]);
    let mut live = BTreeMap::new();
    live.insert("research/note6.txt".to_owned(), b"m:0.1\n".to_vec());
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![moved, fresh],
        live: vec![live],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_displacement_with_only_an_unrelated_answer() {
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.markers.insert(Marker { dev: 1, n: 0 });
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        answers: vec![super::world::AnswerSeen {
            op: 0,
            dev: 0,
            ask: super::world::AskKind::Missing,
            choice: crate::engine::Choice::Dismiss,
            keys: Vec::new(),
        }],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_excuses_a_pairing_takeover() {
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.markers.insert(Marker { dev: 1, n: 0 });
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        answers: vec![super::world::AnswerSeen {
            op: 1,
            dev: 0,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::UseThis,
            keys: Vec::new(),
        }],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_pairing_takeover_under_keep_both() {
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.markers.insert(Marker { dev: 1, n: 0 });
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        answers: vec![super::world::AnswerSeen {
            op: 1,
            dev: 0,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::KeepBoth,
            keys: Vec::new(),
        }],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_displacement_past_its_pairing_round() {
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.markers.insert(Marker { dev: 1, n: 0 });
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        answers: vec![super::world::AnswerSeen {
            op: 0,
            dev: 0,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::KeepBoth,
            keys: Vec::new(),
        }],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_displacement_with_only_a_clean_crash() {
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.markers.insert(Marker { dev: 1, n: 0 });
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        crashes: vec![super::world::CrashSeen {
            op: 1,
            dev: 0,
            lost_state: false,
        }],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_excuses_a_displacement_by_a_recorded_exempt_act() {
    let marker = Marker { dev: 1, n: 0 };
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.markers.insert(marker);
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        drops: vec![ExemptDrop {
            op: 0,
            dev: 0,
            markers: BTreeSet::from([marker]),
            cause: super::world::DropCause::DeleteThem,
        }],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_excuses_a_displacement_after_a_k2_crash() {
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.markers.insert(Marker { dev: 1, n: 0 });
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let mut lost = put(0, 1, "f/k", "manuscript/ch1/a.md");
    lost.lost = true;
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        puts: vec![lost],
        crashes: vec![super::world::CrashSeen {
            op: 1,
            dev: 0,
            lost_state: false,
        }],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_excuses_a_writer_op_at_another_spelling() {
    let marker = Marker { dev: 2, n: 6 };
    let mut prev = version(0, "f/k", "manuscript/ch1/scene1.md");
    prev.stamp_c = 201;
    prev.op = 65;
    prev.dev = 2;
    prev.markers = BTreeSet::from([marker]);
    let mut next = version(1, "f/k", "manuscript/ch1/scene1.md");
    next.stamp_c = 2196;
    next.base = Some((100, "dddddddd".to_owned()));
    next.op = 80;
    next.dev = 0;
    let mut broke = act(73, 0, "manuscript/CH1/scene1.md");
    broke.kalem = false;
    broke.key = Some("f/broken".to_owned());
    let mut round = batch(80, 0);
    round.copies.push((
        "manuscript/CH1/scene1.md".to_owned(),
        BTreeSet::from([marker]),
    ));
    let summary = Summary {
        converged: true,
        log: vec![prev, next],
        acts: vec![broke],
        batches: vec![round],
        insensitive: vec![true],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_writer_op_at_another_spelling_on_a_sensitive_disk() {
    let marker = Marker { dev: 2, n: 6 };
    let mut prev = version(0, "f/k", "manuscript/ch1/scene1.md");
    prev.stamp_c = 201;
    prev.op = 65;
    prev.dev = 2;
    prev.markers = BTreeSet::from([marker, Marker { dev: 2, n: 7 }]);
    let mut next = version(1, "f/k", "manuscript/ch1/scene1.md");
    next.stamp_c = 2196;
    next.base = Some((201, "dddddddd".to_owned()));
    next.op = 80;
    next.dev = 0;
    let mut broke = act(73, 0, "manuscript/CH1/scene1.md");
    broke.kalem = false;
    broke.key = Some("f/broken".to_owned());
    let mut round = batch(80, 0);
    round.copies.push((
        "manuscript/CH1/scene1.md".to_owned(),
        BTreeSet::from([marker]),
    ));
    let summary = Summary {
        converged: true,
        log: vec![prev, next],
        acts: vec![broke],
        batches: vec![round],
        insensitive: vec![false],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_excuses_a_full_copy_without_a_writer_op() {
    let kept = Marker { dev: 0, n: 1 };
    let dropped = Marker { dev: 2, n: 0 };
    let mut prev = version(0, "f/k", "manuscript/ch1/scene2.txt");
    prev.stamp_c = 4355;
    prev.op = 69;
    prev.dev = 2;
    prev.markers = BTreeSet::from([kept, dropped]);
    let mut next = version(1, "f/k", "manuscript/ch1/scene2.txt");
    next.stamp_c = 4551;
    next.base = Some((4355, "dddddddd".to_owned()));
    next.op = 71;
    next.dev = 1;
    next.markers = BTreeSet::from([kept]);
    let mut moved = act(58, 1, "manuscript/ch1/scene2.txt");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene2.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut round = batch(71, 1);
    round.copies.push((
        "manuscript/ch1/scene2.txt".to_owned(),
        BTreeSet::from([kept, dropped]),
    ));
    let summary = Summary {
        converged: true,
        log: vec![prev, next],
        acts: vec![moved],
        batches: vec![round],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_partial_copy_without_a_writer_op() {
    let kept = Marker { dev: 0, n: 1 };
    let dropped = Marker { dev: 2, n: 0 };
    let mut prev = version(0, "f/k", "manuscript/ch1/scene2.txt");
    prev.stamp_c = 4355;
    prev.op = 69;
    prev.dev = 2;
    prev.markers = BTreeSet::from([kept, dropped]);
    let mut next = version(1, "f/k", "manuscript/ch1/scene2.txt");
    next.stamp_c = 4551;
    next.base = Some((4355, "dddddddd".to_owned()));
    next.op = 71;
    next.dev = 1;
    next.markers = BTreeSet::from([kept]);
    let mut moved = act(58, 1, "manuscript/ch1/scene2.txt");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene2.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut round = batch(71, 1);
    round.copies.push((
        "manuscript/ch1/scene2.txt".to_owned(),
        BTreeSet::from([kept]),
    ));
    let summary = Summary {
        converged: true,
        log: vec![prev, next],
        acts: vec![moved],
        batches: vec![round],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_excuses_a_displacement_where_remote_added_nothing() {
    let base_bytes = B3::of(b"remote");
    let local_bytes = B3::of(b"local");
    let marker = Marker { dev: 0, n: 0 };
    let mut base = version(0, "f/k", "manuscript/ch1/scene0.md");
    base.stamp_c = 1;
    base.op = 3;
    base.dev = 0;
    base.markers = BTreeSet::from([marker]);
    base.blake3 = Some(base_bytes);
    let mut prev = version(1, "f/k", "manuscript/chapters/moved1.md");
    prev.stamp_c = 132;
    prev.op = 63;
    prev.dev = 0;
    prev.markers = BTreeSet::from([marker]);
    prev.blake3 = Some(base_bytes);
    let mut next = version(2, "f/k", "manuscript/chapters/moved1.md");
    next.stamp_c = 21285;
    next.stamp_d = "eeeeeeee".to_owned();
    next.base = Some((132, "dddddddd".to_owned()));
    next.op = 80;
    next.dev = 1;
    next.blake3 = Some(local_bytes);
    let mut edit = act(70, 1, "manuscript/chapters/moved1.md");
    edit.key = Some("f/k".to_owned());
    let mut round = batch(77, 1);
    round.entries.insert(
        "manuscript/ch1/scene0.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        log: vec![base, prev, next],
        acts: vec![edit],
        batches: vec![round],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_displacement_where_remote_added_bytes() {
    let base_bytes = B3::of(b"remote");
    let remote_bytes = B3::of(b"remote plus more");
    let local_bytes = B3::of(b"local");
    let marker = Marker { dev: 0, n: 0 };
    let mut base = version(0, "f/k", "manuscript/ch1/scene0.md");
    base.stamp_c = 1;
    base.op = 3;
    base.dev = 0;
    base.markers = BTreeSet::from([marker]);
    base.blake3 = Some(base_bytes);
    let mut prev = version(1, "f/k", "manuscript/chapters/moved1.md");
    prev.stamp_c = 132;
    prev.op = 63;
    prev.dev = 0;
    prev.markers = BTreeSet::from([marker]);
    prev.blake3 = Some(remote_bytes);
    let mut next = version(2, "f/k", "manuscript/chapters/moved1.md");
    next.stamp_c = 21285;
    next.stamp_d = "eeeeeeee".to_owned();
    next.base = Some((132, "dddddddd".to_owned()));
    next.op = 80;
    next.dev = 1;
    next.blake3 = Some(local_bytes);
    let mut edit = act(70, 1, "manuscript/chapters/moved1.md");
    edit.key = Some("f/k".to_owned());
    let mut round = batch(77, 1);
    round.entries.insert(
        "manuscript/ch1/scene0.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        log: vec![base, prev, next],
        acts: vec![edit],
        batches: vec![round],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_excuses_a_displacement_behind_a_markerless_byte_touch() {
    let pre = B3::of(b"scene");
    let post = B3::of(b"scene\r\n");
    let mut first = version(0, "f/k", "manuscript/ch2/moved0.md");
    first.stamp_c = 79;
    first.markers = BTreeSet::from([Marker { dev: 0, n: 0 }, Marker { dev: 0, n: 10 }]);
    first.blake3 = Some(pre);
    first.op = 8;
    let mut second = version(1, "f/k", "manuscript/ch2/moved0.md");
    second.stamp_c = 80;
    second.base = Some((79, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    second.blake3 = Some(post);
    second.op = 8;
    let mut touch = act(5, 0, "manuscript/ch1/scene0.md");
    touch.kalem = false;
    touch.key = Some("f/k".to_owned());
    let mut clash = batch(8, 0);
    clash.copies.push((
        "manuscript/ch2/moved0.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 0 }, Marker { dev: 0, n: 10 }]),
    ));
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch1/scene0.md".to_owned(), pre);
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch1/scene0.md".to_owned(), post);
    let mut snaps = vec![vec![BTreeMap::new()]; 5];
    snaps.push(vec![before]);
    snaps.push(vec![after]);
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![touch],
        batches: vec![clash],
        hash_snaps: snaps,
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_marker_adding_touch_without_novelty() {
    let pre = B3::of(b"scene");
    let post = B3::of(b"scene\r\n");
    let mut first = version(0, "f/k", "manuscript/ch2/moved0.md");
    first.stamp_c = 79;
    first.markers = BTreeSet::from([
        Marker { dev: 0, n: 0 },
        Marker { dev: 0, n: 10 },
        Marker { dev: 0, n: 11 },
    ]);
    first.blake3 = Some(pre);
    first.op = 8;
    let mut second = version(1, "f/k", "manuscript/ch2/moved0.md");
    second.stamp_c = 80;
    second.base = Some((79, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    second.blake3 = Some(post);
    second.op = 8;
    let mut touch = act(5, 0, "manuscript/ch1/scene0.md");
    touch.kalem = false;
    touch.key = Some("f/k".to_owned());
    touch.added = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    let mut clash = batch(8, 0);
    clash.copies.push((
        "manuscript/ch2/moved0.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 0 }, Marker { dev: 0, n: 10 }]),
    ));
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch1/scene0.md".to_owned(), pre);
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch1/scene0.md".to_owned(), post);
    let mut snaps = vec![vec![BTreeMap::new()]; 5];
    snaps.push(vec![before]);
    snaps.push(vec![after]);
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![touch],
        batches: vec![clash],
        hash_snaps: snaps,
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_byte_touch_after_its_displacer() {
    let pre = B3::of(b"scene");
    let post = B3::of(b"scene\r\n");
    let mut first = version(0, "f/k", "manuscript/ch2/moved0.md");
    first.stamp_c = 79;
    first.markers = BTreeSet::from([
        Marker { dev: 0, n: 0 },
        Marker { dev: 0, n: 10 },
        Marker { dev: 0, n: 11 },
    ]);
    first.blake3 = Some(pre);
    first.op = 8;
    let mut second = version(1, "f/k", "manuscript/ch2/moved0.md");
    second.stamp_c = 80;
    second.base = Some((79, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    second.blake3 = Some(post);
    second.op = 8;
    let mut touch = act(9, 0, "manuscript/ch1/scene0.md");
    touch.kalem = false;
    touch.key = Some("f/k".to_owned());
    let mut clash = batch(8, 0);
    clash.copies.push((
        "manuscript/ch2/moved0.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 0 }, Marker { dev: 0, n: 10 }]),
    ));
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch1/scene0.md".to_owned(), pre);
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch1/scene0.md".to_owned(), post);
    let mut snaps = vec![vec![BTreeMap::new()]; 9];
    snaps.push(vec![before]);
    snaps.push(vec![after]);
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![touch],
        batches: vec![clash],
        hash_snaps: snaps,
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_byte_touch_v_already_carries() {
    let pre = B3::of(b"scene");
    let post = B3::of(b"scene\r\n");
    let mut first = version(0, "f/k", "manuscript/ch2/moved0.md");
    first.stamp_c = 79;
    first.markers = BTreeSet::from([
        Marker { dev: 0, n: 0 },
        Marker { dev: 0, n: 10 },
        Marker { dev: 0, n: 11 },
    ]);
    first.blake3 = Some(post);
    first.op = 8;
    let mut second = version(1, "f/k", "manuscript/ch2/moved0.md");
    second.stamp_c = 80;
    second.base = Some((79, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    second.blake3 = Some(post);
    second.op = 8;
    let mut touch = act(5, 0, "manuscript/ch1/scene0.md");
    touch.kalem = false;
    touch.key = Some("f/k".to_owned());
    let mut clash = batch(8, 0);
    clash.copies.push((
        "manuscript/ch2/moved0.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 0 }, Marker { dev: 0, n: 10 }]),
    ));
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch1/scene0.md".to_owned(), pre);
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch1/scene0.md".to_owned(), post);
    let mut snaps = vec![vec![BTreeMap::new()]; 5];
    snaps.push(vec![before]);
    snaps.push(vec![after]);
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![touch],
        batches: vec![clash],
        hash_snaps: snaps,
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_byte_touch_that_changed_nothing() {
    let pre = B3::of(b"scene");
    let mut first = version(0, "f/k", "manuscript/ch2/moved0.md");
    first.stamp_c = 79;
    first.markers = BTreeSet::from([
        Marker { dev: 0, n: 0 },
        Marker { dev: 0, n: 10 },
        Marker { dev: 0, n: 11 },
    ]);
    first.blake3 = Some(pre);
    first.op = 8;
    let mut second = version(1, "f/k", "manuscript/ch2/moved0.md");
    second.stamp_c = 80;
    second.base = Some((79, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 0 }]);
    second.blake3 = Some(pre);
    second.op = 8;
    let mut touch = act(5, 0, "manuscript/ch1/scene0.md");
    touch.kalem = false;
    touch.key = Some("f/k".to_owned());
    let mut clash = batch(8, 0);
    clash.copies.push((
        "manuscript/ch2/moved0.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 0 }, Marker { dev: 0, n: 10 }]),
    ));
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch1/scene0.md".to_owned(), pre);
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch1/scene0.md".to_owned(), pre);
    let mut snaps = vec![vec![BTreeMap::new()]; 5];
    snaps.push(vec![before]);
    snaps.push(vec![after]);
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![touch],
        batches: vec![clash],
        hash_snaps: snaps,
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_excuses_a_crash_settle_twin_switch() {
    let mut first = version(0, "f/k", "manuscript/ch2/moved3.md");
    first.stamp_c = 5;
    first.markers = BTreeSet::from([Marker { dev: 0, n: 1 }]);
    first.op = 12;
    let mut second = version(1, "f/k", "manuscript/ch1/scene3.md");
    second.stamp_c = 67;
    second.base = Some((5, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 2 }]);
    second.op = 20;
    let mut fork = act(15, 0, "manuscript/ch1/scene3.md");
    fork.kalem = false;
    fork.key = Some("f/k".to_owned());
    fork.added = BTreeSet::from([Marker { dev: 0, n: 2 }]);
    let mut snaps = vec![vec![BTreeSet::new()]; 20];
    snaps.push(vec![BTreeSet::from([Marker { dev: 0, n: 1 }])]);
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![fork],
        crashes: vec![super::world::CrashSeen {
            op: 20,
            dev: 0,
            lost_state: false,
        }],
        snapshots: snaps,
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_twin_switch_with_no_crash() {
    let mut first = version(0, "f/k", "manuscript/ch2/moved3.md");
    first.stamp_c = 5;
    first.markers = BTreeSet::from([Marker { dev: 0, n: 1 }]);
    first.op = 12;
    let mut second = version(1, "f/k", "manuscript/ch1/scene3.md");
    second.stamp_c = 67;
    second.base = Some((5, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 2 }]);
    second.op = 20;
    let mut fork = act(15, 0, "manuscript/ch1/scene3.md");
    fork.kalem = false;
    fork.key = Some("f/k".to_owned());
    fork.added = BTreeSet::from([Marker { dev: 0, n: 2 }]);
    let mut snaps = vec![vec![BTreeSet::new()]; 20];
    snaps.push(vec![BTreeSet::from([Marker { dev: 0, n: 1 }])]);
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![fork],
        snapshots: snaps,
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_twin_switch_past_a_moved_remote() {
    let mut first = version(0, "f/k", "manuscript/ch2/moved3.md");
    first.stamp_c = 5;
    first.markers = BTreeSet::from([Marker { dev: 0, n: 1 }]);
    first.op = 12;
    let mut second = version(1, "f/k", "manuscript/ch1/scene3.md");
    second.stamp_c = 67;
    second.base = Some((5, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 2 }]);
    second.op = 20;
    let mut moved = version(2, "f/k", "manuscript/ch1/scene3.md");
    moved.stamp_c = 68;
    moved.base = Some((67, "dddddddd".to_owned()));
    moved.markers = BTreeSet::from([Marker { dev: 0, n: 2 }, Marker { dev: 0, n: 3 }]);
    moved.op = 16;
    let mut fork = act(15, 0, "manuscript/ch1/scene3.md");
    fork.kalem = false;
    fork.key = Some("f/k".to_owned());
    fork.added = BTreeSet::from([Marker { dev: 0, n: 2 }]);
    let mut snaps = vec![vec![BTreeSet::new()]; 20];
    snaps.push(vec![BTreeSet::from([Marker { dev: 0, n: 1 }])]);
    let summary = Summary {
        converged: true,
        log: vec![first, second, moved],
        acts: vec![fork],
        crashes: vec![super::world::CrashSeen {
            op: 20,
            dev: 0,
            lost_state: false,
        }],
        snapshots: snaps,
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_twin_switch_whose_markers_died_at_the_push() {
    let mut first = version(0, "f/k", "manuscript/ch2/moved3.md");
    first.stamp_c = 5;
    first.markers = BTreeSet::from([Marker { dev: 0, n: 1 }]);
    first.op = 12;
    let mut second = version(1, "f/k", "manuscript/ch1/scene3.md");
    second.stamp_c = 67;
    second.base = Some((5, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 2 }]);
    second.op = 20;
    let mut fork = act(15, 0, "manuscript/ch1/scene3.md");
    fork.kalem = false;
    fork.key = Some("f/k".to_owned());
    fork.added = BTreeSet::from([Marker { dev: 0, n: 2 }]);
    let snaps = vec![vec![BTreeSet::new()]; 21];
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        acts: vec![fork],
        crashes: vec![super::world::CrashSeen {
            op: 20,
            dev: 0,
            lost_state: false,
        }],
        snapshots: snaps,
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_crash_push_with_no_fork_behind_it() {
    let mut first = version(0, "f/k", "manuscript/ch2/moved3.md");
    first.stamp_c = 5;
    first.markers = BTreeSet::from([Marker { dev: 0, n: 1 }]);
    first.op = 12;
    let mut second = version(1, "f/k", "manuscript/ch1/scene3.md");
    second.stamp_c = 67;
    second.base = Some((5, "dddddddd".to_owned()));
    second.markers = BTreeSet::from([Marker { dev: 0, n: 2 }]);
    second.op = 20;
    let mut snaps = vec![vec![BTreeSet::new()]; 20];
    snaps.push(vec![BTreeSet::from([Marker { dev: 0, n: 1 }])]);
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        crashes: vec![super::world::CrashSeen {
            op: 20,
            dev: 0,
            lost_state: false,
        }],
        snapshots: snaps,
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_displacement_whose_older_op_v_adopted() {
    let marker = Marker { dev: 1, n: 0 };
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.dev = 1;
    first.op = 5;
    first.markers.insert(marker);
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.dev = 0;
    second.op = 9;
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let mut copy = batch(8, 0);
    copy.copies
        .push(("manuscript/ch1/a.md".to_owned(), BTreeSet::from([marker])));
    let mut old = act(3, 0, "manuscript/ch1/a.md");
    old.added.insert(marker);
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        batches: vec![copy],
        acts: vec![old],
        copies: vec![BTreeSet::from([marker])],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_displacement_with_only_an_adopted_create_at_another_path() {
    let marker = Marker { dev: 1, n: 0 };
    let mut first = version(0, "f/k", "manuscript/ch1/q.md");
    first.dev = 1;
    first.op = 5;
    first.markers.insert(marker);
    let mut second = version(1, "f/k", "manuscript/ch1/q.md");
    second.dev = 0;
    second.op = 9;
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let mut copy = batch(8, 0);
    copy.copies
        .push(("manuscript/ch1/q.md".to_owned(), BTreeSet::from([marker])));
    let mut old = act(3, 0, "manuscript/ch1/p.md");
    old.created = true;
    old.key = Some("f/k".to_owned());
    old.added.insert(marker);
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        batches: vec![copy],
        acts: vec![old],
        copies: vec![BTreeSet::from([marker])],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_excuses_a_displacement_from_an_older_unadopted_op() {
    let marker = Marker { dev: 1, n: 0 };
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.dev = 1;
    first.op = 5;
    first.markers.insert(marker);
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.dev = 0;
    second.op = 9;
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let mut copy = batch(8, 0);
    copy.copies
        .push(("manuscript/ch1/a.md".to_owned(), BTreeSet::from([marker])));
    let mut old = act(3, 0, "manuscript/ch1/a.md");
    old.added.insert(Marker { dev: 0, n: 0 });
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        batches: vec![copy],
        acts: vec![old],
        copies: vec![BTreeSet::from([marker])],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "P1"));
}

#[test]
fn p1_catches_a_displacement_whose_markers_no_drop_covers() {
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.markers.insert(Marker { dev: 1, n: 0 });
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.stamp_c = 1;
    second.markers.insert(Marker { dev: 0, n: 0 });
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        drops: vec![ExemptDrop {
            op: 0,
            dev: 0,
            markers: BTreeSet::from([Marker { dev: 2, n: 7 }]),
            cause: super::world::DropCause::ExtBreak,
        }],
        copies: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "P1"));
}

fn s492_summary(kept: Option<(&str, &str)>) -> Summary {
    let mut first = version(0, "f/k", "manuscript/ch1/scene5.md");
    first.markers.insert(Marker { dev: 1, n: 7 });
    let mut second = version(1, "f/k", "manuscript/ch2/moved2.md");
    second.dev = 2;
    second.base = Some((1, "dddddddd".to_owned()));
    second.markers.insert(Marker { dev: 2, n: 2 });
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch2/moved2.md".to_owned(),
        ("f/k".to_owned(), b"---\nid: simid05\n---\nm:2.2\n".to_vec()),
    );
    if let Some((kept_at, kept_key)) = kept {
        remote.insert(
            kept_at.to_owned(),
            (
                kept_key.to_owned(),
                b"---\nid: rc70wcn5\n---\nm:1.7\n".to_vec(),
            ),
        );
    }
    Summary {
        converged: true,
        log: vec![first, second],
        remote,
        copies: vec![BTreeSet::new(); 3],
        kept: vec![BTreeSet::new(); 3],
        ..Default::default()
    }
}

#[test]
fn p1_kept_reads_a_displacement_whose_markers_live_in_another_key() {
    let summary = s492_summary(Some(("manuscript/ch1/scene5-2.md", "f/other")));
    let findings = check(&summary, &test_keys());
    assert!(!names(&findings, "P1"), "{findings:?}");
    assert!(names(&findings, "P1-kept"), "{findings:?}");
}

#[test]
fn p1_catches_a_displacement_whose_markers_are_gone() {
    for kept in [None, Some(("manuscript/ch1/scene5-2.md", "f/k"))] {
        let summary = s492_summary(kept);
        let findings = check(&summary, &test_keys());
        assert!(names(&findings, "P1"), "{kept:?} {findings:?}");
        assert!(!names(&findings, "P1-kept"), "{kept:?} {findings:?}");
    }
}
