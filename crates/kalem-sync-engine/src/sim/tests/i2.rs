use super::*;

#[test]
fn i2_catches_divergence_and_missed_convergence() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/a.md".to_owned(),
        b"---\nid: abcdefgh\n---\n".to_vec(),
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/a.md".to_owned(),
        ("f/k".to_owned(), b"---\nid: abcdefgh\n---\nlate\n".to_vec()),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        remote,
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
    let summary = Summary {
        converged: false,
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_excuses_a_rot_key_held_pending_without_an_entry() {
    let mut live = BTreeMap::new();
    live.insert(".kalem/stats/sim.csv".to_owned(), b"a,b\nc,d\n".to_vec());
    let mut faulty = version(5, "f/r", ".kalem/stats/sim.csv");
    faulty.dev = 1;
    let summary = Summary {
        converged: true,
        live: vec![live],
        log: vec![faulty],
        entries: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([("f/r".to_owned(), None)])],
        faults: vec![(39, "corruptrest".to_owned(), Some("f/r".to_owned()))],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_rot_key_never_fetched() {
    let mut live = BTreeMap::new();
    live.insert(".kalem/stats/sim.csv".to_owned(), b"a,b\nc,d\n".to_vec());
    let mut faulty = version(5, "f/r", ".kalem/stats/sim.csv");
    faulty.dev = 1;
    let summary = Summary {
        converged: true,
        live: vec![live],
        log: vec![faulty],
        entries: vec![BTreeMap::new()],
        pending: vec![BTreeMap::new()],
        faults: vec![(39, "corruptrest".to_owned(), Some("f/r".to_owned()))],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_excuses_a_rot_key_s_file_without_an_entry() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/CH1/scene3.md".to_owned(),
        b"---\nid: simid03\n---\nstale\n".to_vec(),
    );
    let mut faulty = version(13, "f/r", "manuscript/ch1/scene3.md");
    faulty.op = 13;
    faulty.ident = Some("simid03".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![live],
        log: vec![faulty],
        entries: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/r".to_owned(),
            Some("unopenable".to_owned()),
        )])],
        faults: vec![(33, "corruptrest".to_owned(), Some("f/r".to_owned()))],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_transit_corrupt_divergence() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/CH1/scene3.md".to_owned(),
        b"---\nid: simid03\n---\nstale\n".to_vec(),
    );
    let mut faulty = version(13, "f/r", "manuscript/ch1/scene3.md");
    faulty.op = 13;
    faulty.ident = Some("simid03".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![live],
        log: vec![faulty],
        entries: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/r".to_owned(),
            Some("unopenable".to_owned()),
        )])],
        faults: vec![(42, "corrupt".to_owned(), Some("f/r".to_owned()))],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_rotted_key_with_a_successor() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/CH1/scene3.md".to_owned(),
        b"---\nid: simid03\n---\nstale\n".to_vec(),
    );
    let mut faulty = version(13, "f/r", "manuscript/ch1/scene3.md");
    faulty.op = 13;
    faulty.ident = Some("simid03".to_owned());
    let mut next = version(40, "f/r", "manuscript/ch1/scene3.md");
    next.op = 40;
    next.ident = Some("simid03".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![live],
        log: vec![faulty, next],
        entries: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/r".to_owned(),
            Some("unopenable".to_owned()),
        )])],
        faults: vec![(33, "corruptrest".to_owned(), Some("f/r".to_owned()))],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_rotted_key_without_its_hold() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/CH1/scene3.md".to_owned(),
        b"---\nid: simid03\n---\nstale\n".to_vec(),
    );
    let mut faulty = version(13, "f/r", "manuscript/ch1/scene3.md");
    faulty.op = 13;
    faulty.ident = Some("simid03".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![live],
        log: vec![faulty],
        entries: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([("f/r".to_owned(), None)])],
        faults: vec![(33, "corruptrest".to_owned(), Some("f/r".to_owned()))],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_excuses_a_rot_key_s_file_at_a_non_entry_path() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch2/moved2-2.md".to_owned(),
        b"---\nid: simid01\n---\nours\n".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/r".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/scene1.md".to_owned(),
            live: None,
            ident: Some("simid01".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        pending: vec![BTreeMap::from([(
            "f/r".to_owned(),
            Some("unopenable".to_owned()),
        )])],
        faults: vec![(37, "corruptrest".to_owned(), Some("f/r".to_owned()))],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_healthy_key_s_file_at_a_non_entry_path() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch2/moved2-2.md".to_owned(),
        b"---\nid: simid01\n---\nours\n".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/r".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/scene1.md".to_owned(),
            live: None,
            ident: Some("simid01".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        pending: vec![BTreeMap::from([(
            "f/r".to_owned(),
            Some("unopenable".to_owned()),
        )])],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_rot_key_s_file_never_pushed() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch2/moved2-2.md".to_owned(),
        b"---\nid: simid01\n---\nours\n".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/r".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/scene1.md".to_owned(),
            live: None,
            ident: Some("simid01".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        pending: vec![BTreeMap::new()],
        faults: vec![(37, "corruptrest".to_owned(), Some("f/r".to_owned()))],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_file_behind_a_transient_unopenable() {
    let mut old = version(25, "f/k", "manuscript/ch2/moved2.md");
    old.op = 25;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        remote: BTreeMap::from([(
            "manuscript/ch2/moved2.md".to_owned(),
            ("f/k".to_owned(), b"---\nid: simid00\n---\nten\n".to_vec()),
        )]),
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            Some("unopenable".to_owned()),
        )])],
        log: vec![old],
        faults: vec![(42, "corrupt".to_owned(), Some("f/k".to_owned()))],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_file_behind_a_transient_unopenable_with_a_new_version() {
    let mut old = version(25, "f/k", "manuscript/ch2/moved2.md");
    old.op = 25;
    let mut new = version(50, "f/k", "manuscript/ch2/moved2.md");
    new.op = 50;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        remote: BTreeMap::from([(
            "manuscript/ch2/moved2.md".to_owned(),
            ("f/k".to_owned(), b"---\nid: simid00\n---\nten\n".to_vec()),
        )]),
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            Some("unopenable".to_owned()),
        )])],
        log: vec![old, new],
        faults: vec![(42, "corrupt".to_owned(), Some("f/k".to_owned()))],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_an_absence_with_only_an_unrelated_unknown() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/stray.md".to_owned(),
        b"---\n---\nno id here\n".to_vec(),
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/b.md".to_owned(),
        ("f/k".to_owned(), b"---\nid: simid02\n---\n".to_vec()),
    );
    remote.insert(
        "manuscript/ch1/stray.md".to_owned(),
        ("f/o".to_owned(), b"---\n---\nno id here\n".to_vec()),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        remote,
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_missing_path_with_no_fold_holder_on_d0() {
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/b.md".to_owned(),
        ("f/k".to_owned(), b"---\nid: simid02\n---\n".to_vec()),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        remote,
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_excuses_a_respelling_held_under_another_spelling_on_d0() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/CH1/b.md".to_owned(),
        b"---\nid: simid02\n---\n".to_vec(),
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/b.md".to_owned(),
        ("f/k".to_owned(), b"---\nid: simid02\n---\n".to_vec()),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        remote,
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_excuses_an_absence_deferred_behind_its_unknown() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/stray.md".to_owned(),
        b"---\n---\nno id here\n".to_vec(),
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/b.md".to_owned(),
        ("f/k".to_owned(), b"---\nid: simid02\n---\n".to_vec()),
    );
    remote.insert(
        "manuscript/ch1/stray.md".to_owned(),
        ("f/o".to_owned(), b"---\n---\nno id here\n".to_vec()),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        remote,
        deferrals: vec![super::world::DeferralSeen {
            op: 11,
            dev: 0,
            vanish: "manuscript/ch1/b.md".to_owned(),
            unknown: "manuscript/ch1/stray.md".to_owned(),
        }],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_base_catches_an_entry_off_its_bytes() {
    let mut live = BTreeMap::new();
    live.insert("manuscript/ch1/a.md".to_owned(), b"changed\n".to_vec());
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(crate::model::B3::of(b"synced\n")),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_excuses_a_rot_key_held_pending() {
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/r".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/scene1.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid01\n---\nold\n")),
            ident: Some("simid01".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        entries: vec![entries],
        pending: vec![BTreeMap::from([(
            "f/r".to_owned(),
            Some("unopenable".to_owned()),
        )])],
        faults: vec![(37, "corruptrest".to_owned(), Some("f/r".to_owned()))],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_catches_a_rot_key_never_fetched() {
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/r".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/scene1.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid01\n---\nold\n")),
            ident: Some("simid01".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        entries: vec![entries],
        pending: vec![BTreeMap::new()],
        faults: vec![(37, "corruptrest".to_owned(), Some("f/r".to_owned()))],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_catches_broken_bytes_with_no_break_act() {
    let mut live = BTreeMap::new();
    live.insert(
        "research/note6.md".to_owned(),
        b"---\nid: simid06\n---\n\xff\xfe".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "research/note6.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid06\n---\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_catches_broken_bytes_with_no_break_act() {
    let mut live = BTreeMap::new();
    live.insert(
        "research/note6.md".to_owned(),
        b"---\nid: simid06\n---\n\xff\xfe".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "research/note6.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid06\n---\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "research/note6.md".to_owned(),
        ("f/k".to_owned(), b"---\nid: simid06\n---\n".to_vec()),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        remote,
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_base_excuses_a_twin_s_reconcile_re_id() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/a.md".to_owned(),
        b"---\nid: freshid1\n---\nbody\n".to_vec(),
    );
    live.insert(
        "manuscript/CH1/a.md".to_owned(),
        b"---\nid: simid06\n---\nbody\n".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid06\n---\nbody\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), live],
        entries: vec![BTreeMap::new(), entries],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_catches_a_re_id_with_no_living_twin() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/a.md".to_owned(),
        b"---\nid: freshid1\n---\nbody\n".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid06\n---\nbody\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), live],
        entries: vec![BTreeMap::new(), entries],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_catches_a_re_id_a_writer_act_named() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/a.md".to_owned(),
        b"---\nid: freshid1\n---\nbody\n".to_vec(),
    );
    live.insert(
        "manuscript/CH1/a.md".to_owned(),
        b"---\nid: simid06\n---\nbody\n".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid06\n---\nbody\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let mut hand = act(5, 1, "manuscript/ch1/a.md");
    hand.kalem = true;
    hand.ident = Some("freshid1".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), live],
        entries: vec![BTreeMap::new(), entries],
        acts: vec![hand],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_catches_a_re_id_to_a_known_id() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/a.md".to_owned(),
        b"---\nid: otherkey\n---\nbody\n".to_vec(),
    );
    live.insert(
        "manuscript/CH1/a.md".to_owned(),
        b"---\nid: simid06\n---\nbody\n".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid06\n---\nbody\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    entries.insert(
        "f/j".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/b.md".to_owned(),
            live: None,
            ident: Some("otherkey".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), live],
        entries: vec![BTreeMap::new(), entries],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_excuses_a_broken_edit_held_as_the_entry_s_file() {
    let mut live = BTreeMap::new();
    live.insert(
        "research/note6.md".to_owned(),
        b"---\nid: simid06\n---\n\xff\xfe".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "research/note6.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid06\n---\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let mut broke = act(5, 0, "research/note6.md");
    broke.kalem = false;
    broke.broke = true;
    broke.ident = Some("simid06".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        acts: vec![broke],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_catches_broken_bytes_with_only_another_file_s_break() {
    let mut live = BTreeMap::new();
    live.insert(
        "research/note6.md".to_owned(),
        b"---\nid: simid99\n---\n\xff\xfe".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "research/note6.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid99\n---\n")),
            ident: Some("simid99".to_owned()),
            ..Default::default()
        },
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "research/note6.md".to_owned(),
        ("f/k".to_owned(), b"---\nid: simid99\n---\n".to_vec()),
    );
    let mut broke = act(5, 1, "research/note6.md");
    broke.kalem = false;
    broke.broke = true;
    broke.ident = Some("simid06".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        remote,
        acts: vec![broke],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_excuses_broken_bytes_behind_a_break() {
    let mut live = BTreeMap::new();
    live.insert(
        "research/note6.md".to_owned(),
        b"---\nid: simid06\n---\n\xff\xfe".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "research/note6.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid06\n---\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "research/note6.md".to_owned(),
        ("f/k".to_owned(), b"---\nid: simid06\n---\n".to_vec()),
    );
    let mut broke = act(5, 0, "research/note6.md");
    broke.kalem = false;
    broke.broke = true;
    broke.ident = Some("simid06".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        remote,
        acts: vec![broke],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2"));
}

fn respelled_broken_summary(broken: bool, acted: bool) -> Summary {
    let mut live = BTreeMap::new();
    live.insert(
        "research/NOTE6.md".to_owned(),
        if broken {
            b"---\nid: simid06\n---\n\xff\xfe".to_vec()
        } else {
            b"---\nid: simid06\n---\nbody plus\n".to_vec()
        },
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "research/note6.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid06\n---\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "research/note6.md".to_owned(),
        ("f/k".to_owned(), b"---\nid: simid06\n---\n".to_vec()),
    );
    let mut broke = act(5, 0, "research/NOTE6.md");
    broke.kalem = false;
    broke.broke = true;
    broke.ident = Some("simid06".to_owned());
    Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        remote,
        acts: if acted { vec![broke] } else { Vec::new() },
        ..Default::default()
    }
}

#[test]
fn i2_excuses_a_broken_edit_at_a_respelled_fold() {
    let summary = respelled_broken_summary(true, true);
    assert!(!names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_base_excuses_a_broken_edit_at_a_respelled_fold() {
    let summary = respelled_broken_summary(true, true);
    assert!(!names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_catches_a_respelled_broken_edit_with_no_break() {
    let summary = respelled_broken_summary(true, false);
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_base_catches_a_respelled_broken_edit_with_no_break() {
    let summary = respelled_broken_summary(true, false);
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_catches_unbroken_bytes_at_a_respelled_fold() {
    let summary = respelled_broken_summary(false, true);
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_base_catches_unbroken_bytes_at_a_respelled_fold() {
    let summary = respelled_broken_summary(false, true);
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_catches_a_broken_squatter_and_an_opaque_binary() {
    let mut live = BTreeMap::new();
    live.insert(
        "research/note6.md".to_owned(),
        b"---\nid: aaaaaaaa\n---\n\xff\xfe".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "research/note6.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: simid06\n---\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
    let mut live = BTreeMap::new();
    live.insert("a/x.png".to_owned(), b"\x89PNG\xff\xfe".to_vec());
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/o".to_owned(),
        super::oracle::EntryInfo {
            path: "a/x.png".to_owned(),
            live: Some(crate::model::B3::of(b"\x89PNG")),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_catches_a_tomb_with_a_squatter_but_excuses_a_live_entry() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/a.md".to_owned(),
        b"---\nid: abcdefgh\n---\n".to_vec(),
    );
    let mut squat = BTreeMap::new();
    squat.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: None,
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![live.clone()],
        entries: vec![squat],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
    let mut merged = BTreeMap::new();
    merged.insert(
        "f/k".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: None,
            ..Default::default()
        },
    );
    merged.insert(
        "f/j".to_owned(),
        super::oracle::EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(crate::model::B3::of(b"---\nid: abcdefgh\n---\n")),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![merged],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2-base"));
}

fn s410_tomb_beside(tomb_at: &str, live_at: &str, insensitive: bool) -> Summary {
    let bytes = b"---\nid: simid04\n---\nnew\n".to_vec();
    let mut live = BTreeMap::from([(tomb_at.to_owned(), bytes.clone())]);
    if crate::crypto::unicode::fold_path(live_at) != crate::crypto::unicode::fold_path(tomb_at) {
        live.insert(live_at.to_owned(), bytes.clone());
    }
    let entries = BTreeMap::from([
        (
            "f/ks25".to_owned(),
            super::oracle::EntryInfo {
                path: tomb_at.to_owned(),
                live: None,
                ..Default::default()
            },
        ),
        (
            "f/c42u".to_owned(),
            super::oracle::EntryInfo {
                path: live_at.to_owned(),
                live: Some(B3::of(&bytes)),
                ident: Some("simid04".to_owned()),
                ..Default::default()
            },
        ),
    ]);
    Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        insensitive: vec![insensitive],
        ..Default::default()
    }
}

#[test]
fn i2_base_excuses_a_tomb_whose_file_a_respelled_live_entry_owns() {
    let summary = s410_tomb_beside("manuscript/ch1/scene1.md", "manuscript/CH1/scene1.md", true);
    assert!(!names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_catches_a_tomb_squatter_no_live_entry_folds_to() {
    let one = |summary: &Summary| {
        check(summary, &test_keys())
            .iter()
            .any(|f| f.check == "I2-base" && f.detail == "d0 has 1 entries off their bytes")
    };
    let summary = s410_tomb_beside(
        "manuscript/ch1/scene1.md",
        "manuscript/CH1/scene1.md",
        false,
    );
    assert!(one(&summary));
    let summary = s410_tomb_beside("manuscript/ch1/scene1.md", "manuscript/CH1/scene2.md", true);
    assert!(one(&summary));
}

#[test]
fn i2_wait_catches_every_standing_wait() {
    let mut pending = BTreeMap::new();
    pending.insert("f/k".to_owned(), None);
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        pause: vec![Some("bulkdelete".to_owned())],
        parked: vec![BTreeSet::from([("f/k".to_owned(), "writes".to_owned())])],
        applying: vec![1],
        stashes: vec![1],
        pending: vec![pending],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_excuses_an_applying_record_riding_a_park() {
    let mut tried = batch(80, 0);
    tried.renames.push((
        "manuscript/ch1/scene0.md".to_owned(),
        "manuscript/CH1/scene0.md".to_owned(),
    ));
    let entry = EntryInfo {
        path: "manuscript/ch1/scene0.md".to_owned(),
        stamp_c: 66,
        stamp_d: "dddddddd".to_owned(),
        live: None,
        ident: Some("simid00".to_owned()),
    };
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![tried],
        entries: vec![BTreeMap::from([("f/k".to_owned(), entry)])],
        applying: vec![1],
        applying_keys: vec![BTreeSet::from(["f/k".to_owned()])],
        locked: vec![BTreeSet::from(["manuscript/ch1/scene0.md".to_owned()])],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_an_applying_record_off_its_lock() {
    let mut tried = batch(80, 0);
    tried.renames.push((
        "manuscript/ch1/scene0.md".to_owned(),
        "manuscript/CH1/scene0.md".to_owned(),
    ));
    let entry = EntryInfo {
        path: "manuscript/ch1/scene0.md".to_owned(),
        stamp_c: 66,
        stamp_d: "dddddddd".to_owned(),
        live: None,
        ident: Some("simid00".to_owned()),
    };
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![tried],
        entries: vec![BTreeMap::from([("f/k".to_owned(), entry)])],
        applying: vec![1],
        applying_keys: vec![BTreeSet::from(["f/k".to_owned()])],
        locked: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_an_unparked_key_beside_a_parked_one() {
    let mut tried = batch(80, 0);
    tried.renames.push((
        "manuscript/ch1/scene0.md".to_owned(),
        "manuscript/CH1/scene0.md".to_owned(),
    ));
    let parked_entry = EntryInfo {
        path: "manuscript/ch1/scene0.md".to_owned(),
        stamp_c: 66,
        stamp_d: "dddddddd".to_owned(),
        live: None,
        ident: Some("simid00".to_owned()),
    };
    let plain_entry = EntryInfo {
        path: "manuscript/ch1/scene1.md".to_owned(),
        stamp_c: 1,
        stamp_d: "dddddddd".to_owned(),
        live: None,
        ident: Some("simid01".to_owned()),
    };
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![tried],
        entries: vec![BTreeMap::from([
            ("f/k".to_owned(), parked_entry),
            ("f/j".to_owned(), plain_entry),
        ])],
        applying: vec![2],
        applying_keys: vec![BTreeSet::from(["f/k".to_owned(), "f/j".to_owned()])],
        locked: vec![BTreeSet::from(["manuscript/ch1/scene0.md".to_owned()])],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_a_transient_unopenable_with_no_new_version() {
    let mut old = version(25, "f/k", "manuscript/ch2/moved2.md");
    old.op = 25;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            Some("unopenable".to_owned()),
        )])],
        log: vec![old],
        faults: vec![(42, "corrupt".to_owned(), Some("f/k".to_owned()))],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_a_transient_unopenable_with_a_new_version() {
    let mut old = version(25, "f/k", "manuscript/ch2/moved2.md");
    old.op = 25;
    let mut new = version(50, "f/k", "manuscript/ch2/moved2.md");
    new.op = 50;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            Some("unopenable".to_owned()),
        )])],
        log: vec![old, new],
        faults: vec![(42, "corrupt".to_owned(), Some("f/k".to_owned()))],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_excuses_a_frozen_hold_behind_a_shadow() {
    let mut log = version(68, "f/k", "manuscript/ch1/moved2.md");
    log.ident = Some("simid05".to_owned());
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/Scene5.md".to_owned(),
        b"---\nid: simid06\n---\n".to_vec(),
    );
    live.insert(
        "manuscript/ch1/scene5.md".to_owned(),
        b"---\nid: simid05\n---\n".to_vec(),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            Some("frozen".to_owned()),
        )])],
        log: vec![log],
        key_notices: vec![vec![(
            "f/k".to_owned(),
            "the key is frozen behind a held name".to_owned(),
        )]],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_a_frozen_hold_with_no_shadow() {
    let mut log = version(68, "f/k", "manuscript/ch1/moved2.md");
    log.ident = Some("simid05".to_owned());
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/scene5.md".to_owned(),
        b"---\nid: simid05\n---\n".to_vec(),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            Some("frozen".to_owned()),
        )])],
        log: vec![log],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_excuses_a_wait_behind_an_unanswered_first_sync() {
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            Some("frozen".to_owned()),
        )])],
        first_sync: vec![true],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_a_wait_behind_an_answered_first_sync() {
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            Some("frozen".to_owned()),
        )])],
        first_sync: vec![true],
        answers: vec![super::world::AnswerSeen {
            op: 52,
            dev: 0,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::KeepBoth,
            keys: Vec::new(),
        }],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_an_unlabelled_wait_behind_an_unanswered_first_sync() {
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([("f/k".to_owned(), None)])],
        first_sync: vec![true],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_excuses_a_download_behind_a_frozen_hold() {
    let mut log = version(68, "f/k", "manuscript/ch1/moved2.md");
    log.ident = Some("simid05".to_owned());
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/Scene5.md".to_owned(),
        b"---\nid: simid06\n---\n".to_vec(),
    );
    live.insert(
        "manuscript/ch1/scene5.md".to_owned(),
        b"---\nid: simid05\n---\n".to_vec(),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            Some("frozen".to_owned()),
        )])],
        log: vec![log],
        remote: BTreeMap::from([(
            "manuscript/ch1/moved2.md".to_owned(),
            ("f/k".to_owned(), b"---\nid: simid05\n---\n".to_vec()),
        )]),
        key_notices: vec![vec![(
            "f/k".to_owned(),
            "the key is frozen behind a held name".to_owned(),
        )]],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_download_behind_an_unshadowed_frozen_hold() {
    let mut log = version(68, "f/k", "manuscript/ch1/moved2.md");
    log.ident = Some("simid05".to_owned());
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/scene5.md".to_owned(),
        b"---\nid: simid05\n---\n".to_vec(),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            Some("frozen".to_owned()),
        )])],
        log: vec![log],
        remote: BTreeMap::from([(
            "manuscript/ch1/moved2.md".to_owned(),
            ("f/k".to_owned(), b"---\nid: simid05\n---\n".to_vec()),
        )]),
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

fn held_rewrite_summary() -> Summary {
    let synced = b"---\nid: simid01\n---\nbody\n".to_vec();
    let rewritten = b"---\nid: simid02\n---\nbody\n".to_vec();
    let path = "manuscript/ch1/scene1.md".to_owned();
    let entry = EntryInfo {
        path: path.clone(),
        stamp_c: 1,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(&synced)),
        ident: Some("simid01".to_owned()),
    };
    Summary {
        converged: true,
        live: vec![
            BTreeMap::from([(path.clone(), synced.clone())]),
            BTreeMap::from([(path.clone(), rewritten)]),
        ],
        remote: BTreeMap::from([(path.clone(), ("f/k".to_owned(), synced))]),
        entries: vec![
            BTreeMap::from([("f/k".to_owned(), entry.clone())]),
            BTreeMap::from([("f/k".to_owned(), entry)]),
        ],
        acts: vec![WriterAct {
            op: 2,
            dev: 1,
            path,
            from: None,
            key: Some("f/k".to_owned()),
            ident: Some("simid02".to_owned()),
            broke: false,
            added: BTreeSet::new(),
            kalem: false,
            deleted: false,
            renamed: false,
            created: false,
            folder: false,
        }],
        ..Default::default()
    }
}

#[test]
fn i2_excuses_a_held_external_rewrite() {
    let summary = held_rewrite_summary();
    assert!(!names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_base_excuses_a_held_external_rewrite() {
    let summary = held_rewrite_summary();
    assert!(!names(&check(&summary, &test_keys()), "I2-base"));
}

fn unpushed_edit_summary() -> Summary {
    let synced = b"---\nid: simid01\n---\nbody\n".to_vec();
    let edited = b"---\nid: simid01\n---\nnew body\n".to_vec();
    let path = "manuscript/ch1/scene1.md".to_owned();
    let entry = EntryInfo {
        path: path.clone(),
        stamp_c: 1,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(&synced)),
        ident: Some("simid01".to_owned()),
    };
    Summary {
        converged: true,
        live: vec![
            BTreeMap::from([(path.clone(), synced.clone())]),
            BTreeMap::from([(path.clone(), edited)]),
        ],
        remote: BTreeMap::from([(path.clone(), ("f/k".to_owned(), synced))]),
        entries: vec![
            BTreeMap::from([("f/k".to_owned(), entry.clone())]),
            BTreeMap::from([("f/k".to_owned(), entry)]),
        ],
        ..Default::default()
    }
}

#[test]
fn i2_catches_an_unpushed_edit() {
    let summary = unpushed_edit_summary();
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_base_catches_an_unpushed_edit() {
    let summary = unpushed_edit_summary();
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

fn parked_download_summary(locked: bool) -> Summary {
    let old = b"---\nid: simid01\n---\nbody\n".to_vec();
    let new = b"---\nid: simid01\n---\nbody plus\n".to_vec();
    let path = "manuscript/ch1/scene1.md".to_owned();
    let synced = EntryInfo {
        path: path.clone(),
        stamp_c: 2,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(&new)),
        ident: Some("simid01".to_owned()),
    };
    let behind = EntryInfo {
        path: path.clone(),
        stamp_c: 1,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(&old)),
        ident: Some("simid01".to_owned()),
    };
    let mut tried = batch(3, 1);
    tried
        .writes
        .push((path.clone(), B3::of(&new), Some("simid01".to_owned())));
    Summary {
        converged: true,
        live: vec![
            BTreeMap::from([(path.clone(), new.clone())]),
            BTreeMap::from([(path.clone(), old)]),
        ],
        remote: BTreeMap::from([(path.clone(), ("f/k".to_owned(), new))]),
        entries: vec![
            BTreeMap::from([("f/k".to_owned(), synced)]),
            BTreeMap::from([("f/k".to_owned(), behind)]),
        ],
        batches: vec![tried],
        pending: vec![BTreeMap::new(), BTreeMap::from([("f/k".to_owned(), None)])],
        locked: if locked {
            vec![BTreeSet::new(), BTreeSet::from([path])]
        } else {
            vec![BTreeSet::new(), BTreeSet::new()]
        },
        ..Default::default()
    }
}

#[test]
fn i2_excuses_a_parked_download_on_a_locked_file() {
    let summary = parked_download_summary(true);
    assert!(!names(&check(&summary, &test_keys()), "I2"));
    assert!(!names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_catches_a_parked_download_on_an_unlocked_file() {
    let summary = parked_download_summary(false);
    assert!(names(&check(&summary, &test_keys()), "I2"));
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

fn entryless_locked_download_summary(locked: bool) -> Summary {
    let old = b"---\nid: simid06\n---\nstale\n".to_vec();
    let new = b"---\nid: simid06\n---\nnewer\n".to_vec();
    let path = "research/note6.md".to_owned();
    let synced = EntryInfo {
        path: path.clone(),
        stamp_c: 2,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(&new)),
        ident: Some("simid06".to_owned()),
    };
    let mut tried = batch(3, 1);
    tried
        .writes
        .push((path.clone(), B3::of(&new), Some("simid06".to_owned())));
    Summary {
        converged: true,
        live: vec![
            BTreeMap::from([(path.clone(), new.clone())]),
            BTreeMap::from([(path.clone(), old)]),
        ],
        remote: BTreeMap::from([(path.clone(), ("f/k".to_owned(), new))]),
        entries: vec![
            BTreeMap::from([("f/k".to_owned(), synced)]),
            BTreeMap::new(),
        ],
        batches: vec![tried],
        pending: vec![BTreeMap::new(), BTreeMap::from([("f/k".to_owned(), None)])],
        locked: if locked {
            vec![BTreeSet::new(), BTreeSet::from([path])]
        } else {
            vec![BTreeSet::new(), BTreeSet::new()]
        },
        ..Default::default()
    }
}

#[test]
fn i2_excuses_an_entryless_locked_download() {
    let summary = entryless_locked_download_summary(true);
    assert!(!names(&check(&summary, &test_keys()), "I2"));
    assert!(!names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_catches_an_entryless_unlocked_download() {
    let summary = entryless_locked_download_summary(false);
    assert!(names(&check(&summary, &test_keys()), "I2"));
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

fn shadowed_wait_summary(remote_follows: bool) -> Summary {
    let old = b"---\nid: simid04\n---\nstale\n".to_vec();
    let new = b"---\nid: simid04\n---\nnewer\n".to_vec();
    let twin = b"---\nid: simid99\n---\ntwin\n".to_vec();
    let at = "manuscript/CH1/scene4.md".to_owned();
    let onto = "manuscript/ch1/scene4.md".to_owned();
    let entry = EntryInfo {
        path: at.clone(),
        stamp_c: 1,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(&old)),
        ident: Some("simid04".to_owned()),
    };
    let at_remote = if remote_follows {
        onto.clone()
    } else {
        at.clone()
    };
    Summary {
        converged: true,
        live: vec![
            BTreeMap::new(),
            BTreeMap::from([(at.clone(), old), (onto.clone(), twin)]),
        ],
        remote: BTreeMap::from([(at_remote, ("f/k".to_owned(), new))]),
        entries: vec![BTreeMap::new(), BTreeMap::from([("f/k".to_owned(), entry)])],
        pending: vec![BTreeMap::new(), BTreeMap::from([("f/k".to_owned(), None)])],
        key_notices: vec![
            Vec::new(),
            vec![("f/k".to_owned(), "a target is occupied".to_owned())],
        ],
        ..Default::default()
    }
}

#[test]
fn i2_wait_excuses_a_key_behind_a_staying_shadow() {
    let summary = shadowed_wait_summary(true);
    assert!(!names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_a_wait_off_the_shadowed_path() {
    let summary = shadowed_wait_summary(false);
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_excuses_a_key_behind_a_fold_shadow() {
    let old = b"---\nid: simid04\n---\nstale\n".to_vec();
    let new = b"---\nid: simid04\n---\nnewer\n".to_vec();
    let twin = b"---\nid: simid99\n---\ntwin\n".to_vec();
    let at = "manuscript/CH1/scene4.md".to_owned();
    let onto = "manuscript/ch1/scene4.md".to_owned();
    let shadowed = "manuscript/ch1/SCENE4.md".to_owned();
    let entry = EntryInfo {
        path: at.clone(),
        stamp_c: 1,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(&old)),
        ident: Some("simid04".to_owned()),
    };
    let summary = Summary {
        converged: true,
        live: vec![
            BTreeMap::new(),
            BTreeMap::from([(at.clone(), old), (shadowed, twin)]),
        ],
        remote: BTreeMap::from([(onto, ("f/k".to_owned(), new))]),
        entries: vec![BTreeMap::new(), BTreeMap::from([("f/k".to_owned(), entry)])],
        pending: vec![BTreeMap::new(), BTreeMap::from([("f/k".to_owned(), None)])],
        key_notices: vec![
            Vec::new(),
            vec![("f/k".to_owned(), "a target is occupied".to_owned())],
        ],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_a_key_behind_a_lone_fold_file() {
    let old = b"---\nid: simid04\n---\nstale\n".to_vec();
    let new = b"---\nid: simid04\n---\nnewer\n".to_vec();
    let lone = b"---\nid: simid99\n---\nlone\n".to_vec();
    let at = "manuscript/CH1/scene4.md".to_owned();
    let onto = "manuscript/ch1/scene4.md".to_owned();
    let only = "manuscript/ch1/SCENE4.md".to_owned();
    let entry = EntryInfo {
        path: at.clone(),
        stamp_c: 1,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(&old)),
        ident: Some("simid04".to_owned()),
    };
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::from([(only, lone)])],
        remote: BTreeMap::from([(onto, ("f/k".to_owned(), new))]),
        entries: vec![BTreeMap::new(), BTreeMap::from([("f/k".to_owned(), entry)])],
        pending: vec![BTreeMap::new(), BTreeMap::from([("f/k".to_owned(), None)])],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_excuses_a_divergence_behind_a_fold_shadow() {
    let old = b"---\nid: simid04\n---\nstale\n".to_vec();
    let new = b"---\nid: simid04\n---\nnewer\n".to_vec();
    let twin = b"---\nid: simid99\n---\ntwin\n".to_vec();
    let at = "manuscript/CH1/scene4.md".to_owned();
    let onto = "manuscript/ch1/scene4.md".to_owned();
    let shadowed = "manuscript/ch1/SCENE4.md".to_owned();
    let entry = EntryInfo {
        path: at.clone(),
        stamp_c: 1,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(&old)),
        ident: Some("simid04".to_owned()),
    };
    let summary = Summary {
        converged: true,
        live: vec![
            BTreeMap::from([(onto.clone(), new.clone())]),
            BTreeMap::from([(at.clone(), old), (shadowed.clone(), twin.clone())]),
        ],
        remote: BTreeMap::from([(onto, ("f/k".to_owned(), new))]),
        entries: vec![BTreeMap::new(), BTreeMap::from([("f/k".to_owned(), entry)])],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_divergence_behind_a_lone_fold_file() {
    let old = b"---\nid: simid04\n---\nstale\n".to_vec();
    let new = b"---\nid: simid04\n---\nnewer\n".to_vec();
    let lone = b"---\nid: simid99\n---\nlone\n".to_vec();
    let at = "manuscript/CH1/scene4.md".to_owned();
    let onto = "manuscript/ch1/scene4.md".to_owned();
    let only = "manuscript/ch1/SCENE4.md".to_owned();
    let entry = EntryInfo {
        path: at.clone(),
        stamp_c: 1,
        stamp_d: "dddddddd".to_owned(),
        live: Some(B3::of(&old)),
        ident: Some("simid04".to_owned()),
    };
    let summary = Summary {
        converged: true,
        live: vec![
            BTreeMap::new(),
            BTreeMap::from([(only.clone(), lone.clone())]),
        ],
        remote: BTreeMap::from([(onto, ("f/k".to_owned(), new))]),
        entries: vec![BTreeMap::new(), BTreeMap::from([("f/k".to_owned(), entry)])],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}
#[test]
fn i2_base_excuses_a_re_id_the_pairing_plan_pushed() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/a.md".to_owned(),
        b"---\nid: freshid1\n---\nbody\n".to_vec(),
    );
    live.insert(
        "manuscript/CH1/a.md".to_owned(),
        b"---\nid: simid06\n---\nbody\n".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(B3::of(b"---\nid: simid06\n---\nbody\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let mut push = put(1, 3, "f/young", "manuscript/ch1/a.md");
    push.id_line = Some("freshid1".to_owned());
    push.ident = Some("freshid1".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), live],
        entries: vec![BTreeMap::new(), entries],
        puts: vec![push],
        answers: vec![super::world::AnswerSeen {
            op: 3,
            dev: 1,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::KeepBoth,
            keys: vec![],
        }],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_catches_a_re_id_a_normal_round_pushed() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/a.md".to_owned(),
        b"---\nid: freshid1\n---\nbody\n".to_vec(),
    );
    live.insert(
        "manuscript/CH1/a.md".to_owned(),
        b"---\nid: simid06\n---\nbody\n".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(B3::of(b"---\nid: simid06\n---\nbody\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let mut push = put(1, 3, "f/young", "manuscript/ch1/a.md");
    push.id_line = Some("freshid1".to_owned());
    push.ident = Some("freshid1".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), live],
        entries: vec![BTreeMap::new(), entries],
        puts: vec![push],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_catches_a_re_id_another_device_pushed() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/a.md".to_owned(),
        b"---\nid: freshid1\n---\nbody\n".to_vec(),
    );
    live.insert(
        "manuscript/CH1/a.md".to_owned(),
        b"---\nid: simid06\n---\nbody\n".to_vec(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(B3::of(b"---\nid: simid06\n---\nbody\n")),
            ident: Some("simid06".to_owned()),
            ..Default::default()
        },
    );
    let mut push = put(0, 3, "f/young", "manuscript/ch1/a.md");
    push.id_line = Some("freshid1".to_owned());
    push.ident = Some("freshid1".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new(), live],
        entries: vec![BTreeMap::new(), entries],
        puts: vec![push],
        answers: vec![super::world::AnswerSeen {
            op: 3,
            dev: 1,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::KeepBoth,
            keys: vec![],
        }],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_excuses_a_rot_key_at_a_fold_spelling_on_an_insensitive_disk() {
    let bytes = b"---\nid: simid00\n---\nstale\n".to_vec();
    let mut live = BTreeMap::new();
    live.insert("manuscript/CH1/scene0.md".to_owned(), bytes.clone());
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/r".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/scene0.md".to_owned(),
            live: Some(B3::of(&bytes)),
            ident: Some("simid00".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        pending: vec![BTreeMap::new()],
        faults: vec![(18, "corruptrest".to_owned(), Some("f/r".to_owned()))],
        insensitive: vec![true],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_fold_spelling_rot_on_a_sensitive_disk() {
    let bytes = b"---\nid: simid00\n---\nstale\n".to_vec();
    let mut live = BTreeMap::new();
    live.insert("manuscript/CH1/scene0.md".to_owned(), bytes.clone());
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/r".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/scene0.md".to_owned(),
            live: Some(B3::of(&bytes)),
            ident: Some("simid00".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        pending: vec![BTreeMap::new()],
        faults: vec![(18, "corruptrest".to_owned(), Some("f/r".to_owned()))],
        insensitive: vec![false],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

fn locked_rename_summary(entry: bool, applying: bool, locked: bool, rename: bool) -> Summary {
    let from = "manuscript/ch2/moved0.md".to_owned();
    let onto = "manuscript/ch2/moved1.md".to_owned();
    let old = b"---\nid: simid06\n---\nours\n".to_vec();
    let new = b"---\nid: simid06\n---\nours plus\n".to_vec();
    let mut batches = Vec::new();
    if rename {
        let mut tried = batch(80, 0);
        tried.renames.push((from.clone(), onto.clone()));
        if locked {
            tried
                .failed_renames
                .push((from.clone(), onto.clone(), "f/k".to_owned()));
        }
        tried
            .sources
            .insert(from.clone(), (B3::of(&old), Some("simid06".to_owned())));
        batches.push(tried);
    }
    let mut entries = BTreeMap::new();
    if entry {
        entries.insert(
            "f/k".to_owned(),
            EntryInfo {
                path: "research/note6.md".to_owned(),
                live: Some(B3::of(&old)),
                ident: Some("simid06".to_owned()),
                ..Default::default()
            },
        );
    }
    Summary {
        converged: true,
        live: vec![BTreeMap::from([(from.clone(), old)])],
        remote: BTreeMap::from([(onto, ("f/k".to_owned(), new))]),
        entries: vec![entries],
        pending: vec![BTreeMap::from([("f/k".to_owned(), None)])],
        applying: vec![usize::from(applying)],
        applying_keys: vec![BTreeSet::from_iter(applying.then_some("f/k".to_owned()))],
        locked: vec![BTreeSet::from_iter(locked.then_some(from))],
        batches,
        ..Default::default()
    }
}

#[test]
fn i2_and_base_excuse_a_locked_rename_source() {
    let summary = locked_rename_summary(true, false, true, true);
    assert!(!names(&check(&summary, &test_keys()), "I2"));
    assert!(!names(&check(&summary, &test_keys()), "I2-base"));
}

#[test]
fn i2_wait_excuses_applying_behind_a_locked_rename_source() {
    let summary = locked_rename_summary(false, true, true, true);
    assert!(!names(&check(&summary, &test_keys()), "I2"));
    assert!(!names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_catches_a_rename_source_unlocked() {
    let summary = locked_rename_summary(true, false, false, true);
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_catches_a_locked_path_never_tried_as_a_rename_source() {
    let summary = locked_rename_summary(true, false, true, false);
    assert!(names(&check(&summary, &test_keys()), "I2"));
}

#[test]
fn i2_wait_catches_applying_behind_an_unlocked_rename_source() {
    let summary = locked_rename_summary(false, true, false, true);
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

fn foreign_shadow_summary(files: BTreeMap<String, Vec<u8>>) -> Summary {
    let mut latest = version(8, "f/k", "manuscript/ch1/scene3.md");
    latest.ident = Some("simid03".to_owned());
    Summary {
        converged: true,
        live: vec![files],
        remote: BTreeMap::from([(
            "manuscript/ch1/scene3.md".to_owned(),
            (
                "f/k".to_owned(),
                b"---\nid: simid03\n---\ntheirs\n".to_vec(),
            ),
        )]),
        log: vec![latest],
        entries: vec![BTreeMap::new()],
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            Some("frozen".to_owned()),
        )])],
        key_notices: vec![vec![(
            "f/k".to_owned(),
            "the key is frozen behind a held name".to_owned(),
        )]],
        ..Default::default()
    }
}

#[test]
fn i2_wait_excuses_a_freeze_behind_a_foreign_shadow() {
    let summary = foreign_shadow_summary(BTreeMap::from([
        (
            "manuscript/CH1/scene3.md".to_owned(),
            b"---\nid: simid03\n---\nours\n".to_vec(),
        ),
        (
            "manuscript/ch1/scene3.md".to_owned(),
            b"---\nid: e5yb3g8m\n---\nforeign\n".to_vec(),
        ),
    ]));
    assert!(!names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_a_freeze_behind_a_standing_winner() {
    let summary = foreign_shadow_summary(BTreeMap::from([(
        "manuscript/ch1/scene3.md".to_owned(),
        b"---\nid: e5yb3g8m\n---\nforeign\n".to_vec(),
    )]));
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_a_freeze_with_no_blocker() {
    let summary = foreign_shadow_summary(BTreeMap::new());
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_a_freeze_behind_an_unidentified_shadow() {
    let summary = foreign_shadow_summary(BTreeMap::from([
        (
            "manuscript/CH1/scene3.md".to_owned(),
            b"---\nid: simid03\n---\nours\n".to_vec(),
        ),
        (
            "manuscript/ch1/scene3.md".to_owned(),
            b"no id here\n".to_vec(),
        ),
    ]));
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

fn s396_summary(blocker: &[u8], holder: &[u8]) -> Summary {
    let base = b"---\nid: simid02\n---\nbase\n".to_vec();
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/scene2.md".to_owned(),
            live: Some(B3::of(&base)),
            ident: Some("simid02".to_owned()),
            ..Default::default()
        },
    );
    entries.insert(
        "f/other".to_owned(),
        EntryInfo {
            path: "manuscript/ch2/moved3.md".to_owned(),
            live: Some(B3::of(holder)),
            ident: super::local::sim_id_line("manuscript/ch2/moved3.md", holder)
                .map(|id| id.as_str().to_owned()),
            ..Default::default()
        },
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/Scene1.md".to_owned(),
        ("f/k".to_owned(), base),
    );
    remote.insert(
        "manuscript/ch2/moved3.md".to_owned(),
        ("f/other".to_owned(), holder.to_vec()),
    );
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/scene2.md".to_owned(),
        b"---\nid: simid02\n---\nbase plus an edit\n".to_vec(),
    );
    live.insert("manuscript/ch1/scene1.md".to_owned(), blocker.to_vec());
    live.insert("manuscript/ch2/moved3.md".to_owned(), holder.to_vec());
    let mut pending = BTreeMap::new();
    pending.insert("f/k".to_owned(), Some("frozen".to_owned()));
    Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        remote,
        pending: vec![pending],
        key_notices: vec![vec![(
            "f/k".to_owned(),
            "the key is frozen behind a held name".to_owned(),
        )]],
        ..Default::default()
    }
}

#[test]
fn i2_excuses_a_frozen_key_behind_a_broken_non_holder() {
    let summary = s396_summary(
        b"---\nid: simid01\n---\n\xff\xfe",
        b"---\nid: simid01\n---\nother\n",
    );
    let findings = check(&summary, &test_keys());
    assert!(!names(&findings, "I2-wait"), "{findings:?}");
    assert!(!names(&findings, "I2-base"), "{findings:?}");
    assert!(!names(&findings, "I2"), "{findings:?}");
}

#[test]
fn i2_catches_a_frozen_key_behind_a_parseable_or_holding_blocker() {
    let parseable = s396_summary(
        b"---\nid: simid01\n---\nfine\n",
        b"---\nid: simid01\n---\nother\n",
    );
    assert!(names(&check(&parseable, &test_keys()), "I2-wait"));
    let holding = s396_summary(
        b"---\nid: simid01\n---\n\xff\xfe",
        b"---\nid: simid09\n---\nother\n",
    );
    assert!(names(&check(&holding, &test_keys()), "I2-wait"));
}

fn s397_summary(held: bool) -> Summary {
    let occ = b"---\nid: simid07\n---\nocc\n".to_vec();
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/occ".to_owned(),
        EntryInfo {
            path: "research/note7.markdown".to_owned(),
            live: Some(B3::of(&occ)),
            ident: Some("simid07".to_owned()),
            ..Default::default()
        },
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        "research/note7.markdown".to_owned(),
        (
            "f/new".to_owned(),
            b"---\nid: ytsejqte\n---\nnew\n".to_vec(),
        ),
    );
    let mut live = BTreeMap::new();
    live.insert("research/note7.markdown".to_owned(), occ);
    let mut pending = BTreeMap::new();
    pending.insert("f/new".to_owned(), Some("frozen".to_owned()));
    if held {
        pending.insert("f/occ".to_owned(), Some("unopenable".to_owned()));
    }
    Summary {
        converged: true,
        live: vec![live],
        entries: vec![entries],
        remote,
        pending: vec![pending],
        faults: vec![(75, "corruptrest".to_owned(), Some("f/occ".to_owned()))],
        key_notices: vec![vec![(
            "f/new".to_owned(),
            "the key is frozen behind a held name".to_owned(),
        )]],
        ..Default::default()
    }
}

#[test]
fn i2_wait_excuses_a_frozen_key_behind_an_r1_held_occupant() {
    let summary = s397_summary(true);
    let findings = check(&summary, &test_keys());
    assert!(!names(&findings, "I2-wait"), "{findings:?}");
}

#[test]
fn i2_wait_catches_a_frozen_key_behind_an_openable_occupant() {
    let summary = s397_summary(false);
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

fn s718_summary() -> (Summary, String) {
    let mut summary = s397_summary(true);
    let path = "research/note7.markdown";
    let ident =
        crate::model::IdentOf::Id(crate::model::Ident::parse("simid07").expect("holder ident"));
    let held = test_keys().key_of(path, &ident).as_str().to_owned();
    summary.entries[0].clear();
    summary.pending[0].remove("f/occ");
    summary.pending[0].insert(held.clone(), Some("unopenable".to_owned()));
    summary.faults[0].2 = Some(held.clone());
    (summary, held)
}

#[test]
fn i2_wait_excuses_a_frozen_key_behind_an_entry_less_r1_held_holder() {
    let (summary, _) = s718_summary();
    let findings = check(&summary, &test_keys());
    assert!(!names(&findings, "I2-wait"), "{findings:?}");
}

#[test]
fn i2_wait_catches_an_unlabelled_wait_behind_an_entry_less_holder() {
    let (mut summary, _) = s718_summary();
    summary.pending[0].insert("f/new".to_owned(), None);
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

#[test]
fn i2_wait_catches_a_frozen_key_behind_an_openable_entry_less_holder() {
    let (mut summary, held) = s718_summary();
    summary.pending[0].insert(held, None);
    let findings = check(&summary, &test_keys());
    assert!(
        findings
            .iter()
            .any(|f| f.check == "I2-wait" && f.detail == "d0 still waits on 2"),
        "{findings:?}"
    );
}

#[test]
fn i2_wait_catches_a_frozen_key_whose_blocker_names_no_held_key() {
    let (mut summary, _) = s718_summary();
    summary.live[0].insert(
        "research/note7.markdown".to_owned(),
        b"---\nid: simid08\n---\nother\n".to_vec(),
    );
    assert!(names(&check(&summary, &test_keys()), "I2-wait"));
}

fn s535_summary(hold: Option<&str>) -> Summary {
    let path = "manuscript/ch1/a.md";
    let mut live = BTreeMap::new();
    live.insert(path.to_owned(), b"---\nid: simid09\n---\nm:0.1\n".to_vec());
    let mut rewrite = act(3, 0, path);
    rewrite.kalem = false;
    rewrite.ident = Some("simid09".to_owned());
    Summary {
        converged: true,
        live: vec![live],
        acts: vec![rewrite],
        entries: vec![BTreeMap::from([(
            "f/k".to_owned(),
            EntryInfo {
                path: path.to_owned(),
                stamp_c: 1,
                stamp_d: "dddddddd".to_owned(),
                live: Some(B3::of(b"---\nid: simid01\n---\nm:0.1\n")),
                ident: Some("simid01".to_owned()),
            },
        )])],
        pending: vec![BTreeMap::from([(
            "f/k".to_owned(),
            hold.map(str::to_owned),
        )])],
        ..Default::default()
    }
}

#[test]
fn i2_wait_excuses_an_unparseable_hold_on_an_external_rewrite() {
    assert!(!names(
        &check(&s535_summary(Some("unparseable")), &test_keys()),
        "I2-wait"
    ));
}

#[test]
fn i2_wait_catches_an_unparseable_hold_with_no_rewrite() {
    let path = "manuscript/ch1/a.md";
    let mut own = s535_summary(Some("unparseable"));
    own.live[0].insert(path.to_owned(), b"---\nid: simid01\n---\nm:0.1\n".to_vec());
    assert!(names(&check(&own, &test_keys()), "I2-wait"));
    let mut kalem = s535_summary(Some("unparseable"));
    kalem.acts[0].kalem = true;
    assert!(names(&check(&kalem, &test_keys()), "I2-wait"));
    let mut gone = s535_summary(Some("unparseable"));
    gone.live[0].clear();
    assert!(names(&check(&gone, &test_keys()), "I2-wait"));
    assert!(names(&check(&s535_summary(None), &test_keys()), "I2-wait"));
}

fn s571_summary(lock: &str) -> Summary {
    let moved = "manuscript/ch2/moved0.md";
    let at = "manuscript/ch1/scene0.md";
    let key = id_key(at, "simid00");
    let ours = b"---\nid: simid00\n---\nm:0.0\n".to_vec();
    let mut live = BTreeMap::new();
    live.insert(moved.to_owned(), ours.clone());
    live.insert(
        "manuscript/ch1/other.md".to_owned(),
        b"---\nid: simid09\n---\nm:0.9\n".to_vec(),
    );
    let mut remote = BTreeMap::new();
    remote.insert(
        at.to_owned(),
        (
            key.clone(),
            b"---\nid: simid00\n---\nm:0.0\nm:0.2\n".to_vec(),
        ),
    );
    remote.insert(
        "manuscript/ch1/other.md".to_owned(),
        ("f/k9".to_owned(), live["manuscript/ch1/other.md"].clone()),
    );
    Summary {
        converged: true,
        live: vec![live],
        remote,
        insensitive: vec![false],
        entries: vec![BTreeMap::from([(
            key.clone(),
            EntryInfo {
                path: at.to_owned(),
                stamp_c: 1,
                stamp_d: "dddddddd".to_owned(),
                live: Some(B3::of(&ours)),
                ident: Some("simid00".to_owned()),
            },
        )])],
        pending: vec![BTreeMap::from([(key, None)])],
        applying: vec![0],
        applying_keys: vec![BTreeSet::new()],
        locked: vec![BTreeSet::from([lock.to_owned()])],
        key_notices: vec![vec![(
            id_key(at, "simid00"),
            "a file is locked or can't be written; sync retries when it changes".to_owned(),
        )]],
        ..Default::default()
    }
}

#[test]
fn i2_rows_excuse_a_key_whose_file_stays_locked() {
    let findings = check(&s571_summary("manuscript/ch2/moved0.md"), &test_keys());
    assert!(!names(&findings, "I2"));
    assert!(!names(&findings, "I2-base"));
    assert!(!names(&findings, "I2-wait"));
}

#[test]
fn i2_rows_catch_a_locked_wait_whose_key_carries_no_notice() {
    let mut summary = s571_summary("manuscript/ch2/moved0.md");
    summary.key_notices = vec![Vec::new()];
    let findings = check(&summary, &test_keys());
    assert!(names(&findings, "I2"));
    assert!(names(&findings, "I2-base"));
    assert!(names(&findings, "I2-wait"));
}

#[test]
fn i2_wait_catches_frozen_and_occupied_waits_with_no_notice() {
    let mut frozen = foreign_shadow_summary(BTreeMap::from([
        (
            "manuscript/CH1/scene3.md".to_owned(),
            b"---\nid: simid03\n---\nours\n".to_vec(),
        ),
        (
            "manuscript/ch1/scene3.md".to_owned(),
            b"---\nid: e5yb3g8m\n---\nforeign\n".to_vec(),
        ),
    ]));
    frozen.key_notices = vec![vec![(
        "f/other".to_owned(),
        "the key is frozen behind a held name".to_owned(),
    )]];
    assert!(names(&check(&frozen, &test_keys()), "I2-wait"));
    frozen.key_notices = vec![vec![("f/k".to_owned(), "a target is occupied".to_owned())]];
    assert!(!names(&check(&frozen, &test_keys()), "I2-wait"));
    let mut occupied = shadowed_wait_summary(true);
    occupied.key_notices = vec![Vec::new(), Vec::new()];
    assert!(names(&check(&occupied, &test_keys()), "I2-wait"));
}

#[test]
fn i2_rows_catch_a_wait_with_no_locked_file_of_the_key() {
    for lock in ["", "manuscript/ch1/other.md"] {
        let findings = check(&s571_summary(lock), &test_keys());
        assert!(names(&findings, "I2"));
        assert!(names(&findings, "I2-base"));
        assert!(names(&findings, "I2-wait"));
    }
}

fn swap_partner_summary(applying: bool, notice: bool, locked: bool) -> Summary {
    let scene3 = "manuscript/ch1/scene3.md".to_owned();
    let scene5 = "manuscript/ch1/scene5.md".to_owned();
    let synced = b"---\nid: simid03\n---\nm:0.0\n".to_vec();
    let edited = b"---\nid: simid03\n---\nm:0.0\nm:1.4\n".to_vec();
    let partner = b"---\nid: simid05\n---\nm:0.1\n".to_vec();
    let mut tried = batch(80, 0);
    tried.renames.push((scene5.clone(), scene3.clone()));
    tried.renames.push((scene3.clone(), scene5.clone()));
    let mut notices = Vec::new();
    if notice {
        notices.push((
            "f/k".to_owned(),
            "a file is locked or can't be written; sync retries when it changes".to_owned(),
        ));
    }
    Summary {
        converged: true,
        live: vec![BTreeMap::from([
            (scene3.clone(), edited),
            (scene5.clone(), partner.clone()),
        ])],
        remote: BTreeMap::from([
            (scene3, ("f/p".to_owned(), partner.clone())),
            (scene5.clone(), ("f/k".to_owned(), synced.clone())),
        ]),
        entries: vec![BTreeMap::from([
            (
                "f/k".to_owned(),
                EntryInfo {
                    path: "manuscript/ch1/scene3.md".to_owned(),
                    live: Some(B3::of(&synced)),
                    ident: Some("simid03".to_owned()),
                    ..Default::default()
                },
            ),
            (
                "f/p".to_owned(),
                EntryInfo {
                    path: "manuscript/ch1/scene5.md".to_owned(),
                    live: Some(B3::of(&partner)),
                    ident: Some("simid05".to_owned()),
                    ..Default::default()
                },
            ),
        ])],
        pending: vec![BTreeMap::from([("f/k".to_owned(), None)])],
        applying: vec![usize::from(applying)],
        applying_keys: vec![BTreeSet::from_iter(applying.then_some("f/k".to_owned()))],
        locked: vec![BTreeSet::from_iter(locked.then_some(scene5))],
        key_notices: vec![notices],
        batches: vec![tried],
        ..Default::default()
    }
}

#[test]
fn i2_base_excuses_a_wait_behind_a_locked_swap_partner() {
    assert!(!names(
        &check(&swap_partner_summary(true, true, true), &test_keys()),
        "I2-base"
    ));
    assert!(!names(
        &check(&swap_partner_summary(false, true, true), &test_keys()),
        "I2-base"
    ));
}

#[test]
fn i2_base_catches_a_swap_partner_wait_with_no_notice() {
    assert!(names(
        &check(&swap_partner_summary(true, false, true), &test_keys()),
        "I2-base"
    ));
    assert!(names(
        &check(&swap_partner_summary(false, false, true), &test_keys()),
        "I2-base"
    ));
}

#[test]
fn i2_base_catches_a_swap_partner_wait_behind_an_unlocked_partner() {
    assert!(names(
        &check(&swap_partner_summary(true, true, false), &test_keys()),
        "I2-base"
    ));
}

#[test]
fn i2_base_catches_a_swap_partner_shape_with_no_wait_recorded() {
    let mut quiet = swap_partner_summary(false, true, true);
    quiet.pending = vec![BTreeMap::new()];
    assert!(names(&check(&quiet, &test_keys()), "I2-base"));
}

#[test]
fn i2_base_catches_a_locked_partner_off_the_download_path() {
    let mut off = swap_partner_summary(true, true, true);
    let partner_bytes = b"---\nid: simid05\n---\nm:0.1\n".to_vec();
    off.entries[0].get_mut("f/p").expect("partner entry").path =
        "manuscript/ch1/other.md".to_owned();
    off.live[0].insert("manuscript/ch1/other.md".to_owned(), partner_bytes);
    assert!(names(&check(&off, &test_keys()), "I2-base"));
}

#[test]
fn i2_quiescence_taps_retry_again_for_an_epoch_hold_heard_after_its_first_tap() {
    let cases: [(u64, Vec<Op>); 3] = [
        (1, vec![Op::Edit { dev: 1, file: 1 }, Op::EpochBump]),
        (104, vec![Op::Edit { dev: 1, file: 2 }, Op::EpochBump]),
        (
            25,
            vec![
                Op::Create { dev: 0, file: 0 },
                Op::LoseState { dev: 0 },
                Op::Edit { dev: 0, file: 4 },
                Op::Create { dev: 0, file: 0 },
                Op::EpochBump,
            ],
        ),
    ];
    for (seed, ops) in cases {
        let mut world = World::new(seed, true);
        world.run(&ops);
        let converged = world.quiesce();
        assert!(converged, "seed {seed}");
        for dev in 0..2 {
            let status = world.devices[dev].engine.status(world.gov_for(dev));
            assert!(
                !status.relist_paused && !status.epoch_held,
                "seed {seed}: d{dev} still shows a pause (relist_paused={}, epoch_held={})",
                status.relist_paused,
                status.epoch_held,
            );
        }
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(findings.is_empty(), "seed {seed}: {findings:?}");
    }
}
