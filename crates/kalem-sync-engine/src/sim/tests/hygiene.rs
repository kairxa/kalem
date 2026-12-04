use super::*;

#[test]
fn layout_catches_a_shared_fold_and_a_split_directory() {
    let mut remote = BTreeMap::new();
    remote.insert("manuscript/ch1/a.md".to_owned(), ("f/1".to_owned(), vec![]));
    remote.insert("manuscript/ch1/A.md".to_owned(), ("f/2".to_owned(), vec![]));
    remote.insert("manuscript/CH1/b.md".to_owned(), ("f/3".to_owned(), vec![]));
    let summary = Summary {
        converged: true,
        remote,
        ..Default::default()
    };
    let findings = check(&summary, &test_keys());
    assert!(names(&findings, "L1"));
    assert!(names(&findings, "L2"));
}

#[test]
fn scans_catch_a_chatty_quiescence() {
    let scans = (0..13)
        .map(|_| super::world::ScanSeen {
            op: 0,
            dev: 0,
            at: 0,
            files: BTreeSet::new(),
            complete: true,
        })
        .collect();
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        scans,
        quiesce_at: Some((0, 0)),
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "scans"));
}

#[test]
fn x_stamp_catches_reuse_disorder_and_bad_bases() {
    let mut first = version(0, "f/k", "manuscript/ch1/a.md");
    first.stamp_c = 5;
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.stamp_c = 5;
    second.base = Some((9, "dddddddd".to_owned()));
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        ..Default::default()
    };
    let findings = check(&summary, &test_keys());
    assert!(names(&findings, "X-stamp"));
    assert!(names(&findings, "X-base"));
}

#[test]
fn x_bind_catches_an_object_off_its_key() {
    let mut wrong = version(0, "f/aaaaaaaaaaaaaaaaaaaaaaaaaa", "manuscript/ch1/a.md");
    wrong.ident = Some("someident".to_owned());
    let summary = Summary {
        converged: true,
        log: vec![wrong],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-bind"));
}

#[test]
fn x_noop_catches_a_stored_noop_put() {
    let hash = crate::model::B3::of(b"same\n");
    let mut held = version(0, "f/k", "manuscript/ch1/a.md");
    held.dev = 1;
    held.op = 0;
    held.blake3 = Some(hash);
    let mut again = put(0, 1, "f/k", "manuscript/ch1/a.md");
    again.stored = true;
    again.blake3 = Some(hash);
    again.sealed_hash = crate::model::B3::of(b"sealed-again");
    let mut own = version(1, "f/k", "manuscript/ch1/a.md");
    own.dev = 0;
    own.op = 1;
    own.blake3 = Some(hash);
    let summary = Summary {
        converged: true,
        log: vec![held, own],
        puts: vec![again],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-noop"));
}

#[test]
fn x_park_catches_a_too_soon_resend() {
    let summary = Summary {
        converged: true,
        refusals: vec![super::world::RefusalSeen {
            op: 0,
            dev: 0,
            lane: crate::model::Lane::Writes,
            key: Some("f/k".to_owned()),
            status: 400,
            max: None,
        }],
        requests: vec![super::world::RequestSeen {
            op: 1,
            dev: 0,
            at: 1,
            lane: crate::model::Lane::Writes,
            key: Some("f/k".to_owned()),
            listing: false,
            lost: false,
        }],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-park"));
}

#[test]
fn x_park_excuses_a_resend_after_the_max_cleared() {
    let summary = Summary {
        converged: true,
        refusals: vec![super::world::RefusalSeen {
            op: 0,
            dev: 0,
            lane: crate::model::Lane::Writes,
            key: Some("b/k".to_owned()),
            status: 413,
            max: Some(2048),
        }],
        requests: vec![super::world::RequestSeen {
            op: 2,
            dev: 0,
            at: 2,
            lane: crate::model::Lane::Writes,
            key: Some("b/k".to_owned()),
            listing: false,
            lost: false,
        }],
        maxes: vec![(0, Some(2048)), (1, None)],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-park"));
}

#[test]
fn x_frozen_catches_an_unsafe_put() {
    let bad = put(0, 0, "f/k", "manuscript/ch1/a<b.md");
    let summary = Summary {
        converged: true,
        puts: vec![bad],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-frozen"));
}

#[test]
fn x_frozen_excuses_a_push_of_the_winner_s_bytes_at_r_s_path() {
    let mut push = put(0, 0, "f/k", "manuscript/ch1/a.md");
    push.id_line = Some("winner01".to_owned());
    let summary = Summary {
        converged: true,
        puts: vec![push],
        scans: vec![super::world::ScanSeen {
            op: 0,
            dev: 0,
            at: 0,
            files: BTreeSet::from([
                "manuscript/CH1/a.md".to_owned(),
                "manuscript/ch1/a.md".to_owned(),
            ]),
            complete: true,
        }],
        ident_snaps: vec![vec![BTreeMap::from([
            ("manuscript/CH1/a.md".to_owned(), "winner01".to_owned()),
            ("manuscript/ch1/a.md".to_owned(), "shadow02".to_owned()),
        ])]],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-frozen"));
}

#[test]
fn x_frozen_catches_a_push_of_the_shadow_s_bytes() {
    let mut push = put(0, 0, "f/k", "manuscript/ch1/a.md");
    push.id_line = Some("shadow02".to_owned());
    let summary = Summary {
        converged: true,
        puts: vec![push],
        scans: vec![super::world::ScanSeen {
            op: 0,
            dev: 0,
            at: 0,
            files: BTreeSet::from([
                "manuscript/CH1/a.md".to_owned(),
                "manuscript/ch1/a.md".to_owned(),
            ]),
            complete: true,
        }],
        ident_snaps: vec![vec![BTreeMap::from([
            ("manuscript/CH1/a.md".to_owned(), "winner01".to_owned()),
            ("manuscript/ch1/a.md".to_owned(), "shadow02".to_owned()),
        ])]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-frozen"));
}

#[test]
fn x_frozen_catches_a_push_of_foreign_bytes_at_a_twin_fold() {
    let mut push = put(0, 0, "f/k", "manuscript/ch1/a.md");
    push.id_line = Some("foreign03".to_owned());
    let summary = Summary {
        converged: true,
        puts: vec![push],
        scans: vec![super::world::ScanSeen {
            op: 0,
            dev: 0,
            at: 0,
            files: BTreeSet::from([
                "manuscript/CH1/a.md".to_owned(),
                "manuscript/ch1/a.md".to_owned(),
            ]),
            complete: true,
        }],
        ident_snaps: vec![vec![BTreeMap::from([
            ("manuscript/CH1/a.md".to_owned(), "winner01".to_owned()),
            ("manuscript/ch1/a.md".to_owned(), "shadow02".to_owned()),
        ])]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-frozen"));
}

#[test]
fn x_order_excuses_a_claim_on_another_devices_fold() {
    let mut taken = version(0, "f/a", "manuscript/ch1/a.md");
    taken.dev = 1;
    let mut claim = put(0, 1, "f/b", "manuscript/ch1/A.md");
    claim.stored = true;
    claim.stamp_c = 2;
    claim.sighted = BTreeSet::from(["f/a".to_owned()]);
    let mut own = version(1, "f/b", "manuscript/ch1/A.md");
    own.dev = 0;
    own.op = 1;
    own.stamp_c = 2;
    let summary = Summary {
        converged: true,
        log: vec![taken, own],
        puts: vec![claim],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_catches_a_claim_jumping_its_own_vacater() {
    let mut taken = version(0, "f/a", "manuscript/ch1/a.md");
    taken.dev = 0;
    let mut own = version(1, "f/b", "manuscript/ch1/A.md");
    own.dev = 0;
    own.op = 1;
    own.stamp_c = 2;
    let mut landed = version(2, "f/a", "manuscript/ch1/a.md");
    landed.dev = 0;
    landed.op = 1;
    landed.stamp_c = 9;
    landed.tomb = true;
    let mut claim = put(0, 1, "f/b", "manuscript/ch1/A.md");
    claim.stored = true;
    claim.stamp_c = 2;
    claim.stamp_d = "dddddddd".to_owned();
    let mut tomb = put(0, 1, "f/a", "manuscript/ch1/a.md");
    tomb.stored = true;
    tomb.stamp_c = 9;
    tomb.stamp_d = "dddddddd".to_owned();
    tomb.tomb = true;
    let summary = Summary {
        converged: true,
        log: vec![taken, own, landed],
        puts: vec![claim, tomb],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_excuses_an_unstored_vacater_behind_a_free_fold() {
    let mut old = version(1, "f/v", "manuscript/ch1/scene3.md");
    old.dev = 0;
    old.op = 1;
    let mut claim = put(0, 5, "f/c", "manuscript/ch1/scene3.md");
    claim.stored = true;
    claim.stamp_c = 2;
    claim.stamp_d = "dddddddd".to_owned();
    let mut vacated = put(0, 5, "f/v", "manuscript/ch1/scene1-2.md");
    vacated.stored = false;
    vacated.lost = false;
    vacated.stamp_c = 1;
    vacated.stamp_d = "dddddddd".to_owned();
    vacated.base = Some((1, "dddddddd".to_owned()));
    let mut planned = batch(5, 0);
    planned.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/v".to_owned(), 1, "dddddddd".to_owned()),
    );
    planned.entries.insert(
        "manuscript/ch1/scene9.md".to_owned(),
        ("f/x".to_owned(), 1, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        log: vec![old],
        puts: vec![claim, vacated],
        batches: vec![planned],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_catches_a_claim_jumping_a_stored_vacater() {
    let mut old = version(1, "f/v", "manuscript/ch1/scene3.md");
    old.dev = 0;
    old.op = 1;
    let mut claim = put(0, 5, "f/z", "manuscript/ch1/scene3.md");
    claim.stored = true;
    claim.stamp_c = 2;
    claim.stamp_d = "dddddddd".to_owned();
    let mut vacated = put(0, 5, "f/v", "manuscript/ch1/scene1-2.md");
    vacated.stored = true;
    vacated.lost = false;
    vacated.stamp_c = 1;
    vacated.stamp_d = "dddddddd".to_owned();
    vacated.base = Some((1, "dddddddd".to_owned()));
    let mut planned = batch(5, 0);
    planned.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/v".to_owned(), 1, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        log: vec![old],
        puts: vec![claim, vacated],
        batches: vec![planned],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_catches_a_claim_on_a_known_taken_fold() {
    let mut old = version(1, "f/v", "manuscript/ch1/scene3.md");
    old.dev = 0;
    old.op = 1;
    let mut claim = put(0, 5, "f/c", "manuscript/ch1/scene3.md");
    claim.stored = true;
    claim.stamp_c = 2;
    claim.stamp_d = "dddddddd".to_owned();
    let mut vacated = put(0, 5, "f/v", "manuscript/ch1/scene1-2.md");
    vacated.stored = false;
    vacated.lost = false;
    vacated.stamp_c = 1;
    vacated.stamp_d = "dddddddd".to_owned();
    vacated.base = Some((1, "dddddddd".to_owned()));
    let mut planned = batch(5, 0);
    planned.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/v".to_owned(), 1, "dddddddd".to_owned()),
    );
    planned.entries.insert(
        "manuscript/ch1/scene3.md".to_owned(),
        ("f/other".to_owned(), 1, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        log: vec![old],
        puts: vec![claim, vacated],
        batches: vec![planned],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_excuses_a_vacater_whose_retry_landed() {
    let mut old = version(1, "f/v", "manuscript/ch1/scene3.md");
    old.dev = 0;
    old.op = 1;
    let mut claim = put(0, 5, "f/c", "manuscript/ch1/scene3.md");
    claim.stored = true;
    claim.stamp_c = 2;
    claim.stamp_d = "dddddddd".to_owned();
    let mut vacated = put(0, 5, "f/v", "manuscript/ch1/scene1-2.md");
    vacated.stored = false;
    vacated.lost = false;
    vacated.stamp_c = 1;
    vacated.stamp_d = "dddddddd".to_owned();
    vacated.base = Some((1, "dddddddd".to_owned()));
    let mut retry = put(0, 5, "f/v", "manuscript/ch1/scene1-2.md");
    retry.stored = true;
    retry.stamp_c = 3;
    retry.stamp_d = "dddddddd".to_owned();
    let mut planned = batch(5, 0);
    planned.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/v".to_owned(), 1, "dddddddd".to_owned()),
    );
    planned.entries.insert(
        "manuscript/ch1/scene3.md".to_owned(),
        ("f/other".to_owned(), 1, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        log: vec![old],
        puts: vec![claim, vacated, retry],
        batches: vec![planned],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_catches_a_retry_at_another_path() {
    let mut old = version(1, "f/v", "manuscript/ch1/scene3.md");
    old.dev = 0;
    old.op = 1;
    let mut claim = put(0, 5, "f/c", "manuscript/ch1/scene3.md");
    claim.stored = true;
    claim.stamp_c = 2;
    claim.stamp_d = "dddddddd".to_owned();
    let mut vacated = put(0, 5, "f/v", "manuscript/ch1/scene1-2.md");
    vacated.stored = false;
    vacated.lost = false;
    vacated.stamp_c = 1;
    vacated.stamp_d = "dddddddd".to_owned();
    vacated.base = Some((1, "dddddddd".to_owned()));
    let mut retry = put(0, 5, "f/v", "manuscript/ch1/elsewhere.md");
    retry.stored = true;
    retry.stamp_c = 3;
    retry.stamp_d = "dddddddd".to_owned();
    let mut planned = batch(5, 0);
    planned.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/v".to_owned(), 1, "dddddddd".to_owned()),
    );
    planned.entries.insert(
        "manuscript/ch1/scene3.md".to_owned(),
        ("f/other".to_owned(), 1, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        log: vec![old],
        puts: vec![claim, vacated, retry],
        batches: vec![planned],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_catches_a_retry_of_an_older_rounds_vacater() {
    let mut old = version(1, "f/v", "manuscript/ch1/scene3.md");
    old.dev = 0;
    old.op = 1;
    let mut claim = put(0, 5, "f/c", "manuscript/ch1/scene3.md");
    claim.stored = true;
    claim.stamp_c = 2;
    claim.stamp_d = "dddddddd".to_owned();
    let mut vacated = put(0, 4, "f/v", "manuscript/ch1/scene1-2.md");
    vacated.stored = false;
    vacated.lost = false;
    vacated.stamp_c = 1;
    vacated.stamp_d = "dddddddd".to_owned();
    vacated.base = Some((1, "dddddddd".to_owned()));
    let mut retry = put(0, 5, "f/v", "manuscript/ch1/scene1-2.md");
    retry.stored = true;
    retry.stamp_c = 3;
    retry.stamp_d = "dddddddd".to_owned();
    let mut planned = batch(5, 0);
    planned.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/v".to_owned(), 1, "dddddddd".to_owned()),
    );
    planned.entries.insert(
        "manuscript/ch1/scene3.md".to_owned(),
        ("f/other".to_owned(), 1, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        log: vec![old],
        puts: vec![claim, vacated, retry],
        batches: vec![planned],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_catches_a_claim_jumping_a_lost_vacater() {
    let mut old = version(1, "f/v", "manuscript/ch1/scene3.md");
    old.dev = 0;
    old.op = 1;
    let mut claim = put(0, 5, "f/c", "manuscript/ch1/scene3.md");
    claim.stored = true;
    claim.stamp_c = 2;
    claim.stamp_d = "dddddddd".to_owned();
    let mut vacated = put(0, 5, "f/v", "manuscript/ch1/scene1-2.md");
    vacated.stored = false;
    vacated.lost = true;
    vacated.stamp_c = 1;
    vacated.stamp_d = "dddddddd".to_owned();
    vacated.base = Some((1, "dddddddd".to_owned()));
    let mut planned = batch(5, 0);
    planned.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/v".to_owned(), 1, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        log: vec![old],
        puts: vec![claim, vacated],
        batches: vec![planned],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_excuses_a_same_fold_repush() {
    let mut taken = version(0, "f/k2", "manuscript/ch1/scene5.md");
    taken.dev = 1;
    let mut first = version(1, "f/k", "manuscript/ch1/scene5.md");
    first.dev = 0;
    first.op = 5;
    let mut second = version(2, "f/k", "manuscript/CH1/scene5.md");
    second.dev = 0;
    second.op = 5;
    let mut create = put(0, 5, "f/k", "manuscript/ch1/scene5.md");
    create.stored = true;
    create.stamp_c = first.stamp_c;
    create.stamp_d = first.stamp_d.clone();
    let mut repush = put(0, 5, "f/k", "manuscript/CH1/scene5.md");
    repush.stored = true;
    repush.stamp_c = second.stamp_c;
    repush.stamp_d = second.stamp_d.clone();
    repush.sighted = BTreeSet::from(["f/k2".to_owned()]);
    let summary = Summary {
        converged: true,
        log: vec![taken, first, second],
        puts: vec![create, repush],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_excuses_a_claim_blind_to_its_holder() {
    let mut taken = version(0, "f/a", "manuscript/ch1/a.md");
    taken.dev = 1;
    let mut claim = put(0, 1, "f/b", "manuscript/ch1/A.md");
    claim.stored = true;
    claim.stamp_c = 2;
    let mut own = version(1, "f/b", "manuscript/ch1/A.md");
    own.dev = 0;
    own.op = 1;
    own.stamp_c = 2;
    let summary = Summary {
        converged: true,
        log: vec![taken, own],
        puts: vec![claim],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_spell_catches_a_disk_spelling_from_d0() {
    let mut remote = BTreeMap::new();
    remote.insert("manuscript/ch1/a.md".to_owned(), ("f/k".to_owned(), vec![]));
    let bad = put(0, 1, "f/j", "manuscript/CH1/b.md");
    let summary = Summary {
        converged: true,
        remote,
        puts: vec![bad],
        log: vec![version(0, "f/k", "manuscript/ch1/a.md")],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-spell"));
}

#[test]
fn x_client_catches_bytes_failing_the_client_check() {
    let mut bad = put(0, 0, "f/k", "templates/a.md");
    bad.ident = Some("someident".to_owned());
    bad.id_line = Some("someident".to_owned());
    let summary = Summary {
        converged: true,
        puts: vec![bad],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-client"));
}

#[test]
fn x_vanish_catches_a_vanish_before_its_create() {
    let mut renamed = act(0, 0, "manuscript/ch2/a.md");
    renamed.renamed = true;
    renamed.from = Some("research/a.md".to_owned());
    let mut tomb = put(0, 1, "f/k", "research/a.md");
    tomb.tomb = true;
    tomb.stored = true;
    let summary = Summary {
        converged: true,
        acts: vec![renamed],
        puts: vec![tomb],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-vanish"));
}

#[test]
fn x_copy_catches_a_copy_off_an_unconfirmed_write() {
    let marker = Marker { dev: 0, n: 0 };
    let mut bad = batch(1, 0);
    bad.copies
        .push(("manuscript/ch1/a.md".to_owned(), BTreeSet::from([marker])));
    let mut pending = put(0, 0, "f/k", "manuscript/ch1/a.md");
    pending.markers.insert(marker);
    pending.lost = true;
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        puts: vec![pending],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-copy"));
}

#[test]
fn x_copy_skips_a_copy_of_ours() {
    let marker = Marker { dev: 0, n: 0 };
    let mut ours = batch(1, 0);
    ours.copies
        .push(("manuscript/ch1/a.md".to_owned(), BTreeSet::from([marker])));
    ours.writes.push((
        "manuscript/ch1/a.md".to_owned(),
        crate::model::B3::of(b"theirs"),
        None,
    ));
    let mut pending = put(0, 0, "f/k", "manuscript/ch1/a.md");
    pending.markers.insert(marker);
    pending.lost = true;
    let summary = Summary {
        converged: true,
        batches: vec![ours],
        puts: vec![pending],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-copy"));
}

#[test]
fn x_copy_skips_a_412_victim() {
    let marker = Marker { dev: 0, n: 0 };
    let mut theirs = batch(1, 0);
    theirs
        .copies
        .push(("manuscript/ch1/a.md".to_owned(), BTreeSet::from([marker])));
    let mut victim = put(0, 0, "f/k", "manuscript/ch1/a.md");
    victim.markers.insert(marker);
    let summary = Summary {
        converged: true,
        batches: vec![theirs],
        puts: vec![victim],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-copy"));
}

#[test]
fn x_copy_skips_markers_a_stored_write_carried() {
    let marker = Marker { dev: 0, n: 0 };
    let mut theirs = batch(2, 0);
    theirs
        .copies
        .push(("manuscript/ch1/a.md".to_owned(), BTreeSet::from([marker])));
    let mut pending = put(0, 0, "f/k", "manuscript/ch1/a.md");
    pending.markers.insert(marker);
    pending.lost = true;
    let mut landed = put(0, 1, "f/k", "manuscript/ch1/a.md");
    landed.markers.insert(marker);
    landed.stored = true;
    let summary = Summary {
        converged: true,
        batches: vec![theirs],
        puts: vec![pending, landed],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-copy"));
}
#[test]
fn x_frozen_excuses_a_first_sync_onesided_copy_at_its_own_spelling() {
    let mut push = put(2, 8, "f/smaller", "manuscript/ch1/a.md");
    push.id_line = Some("ownid02".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/smaller".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(B3::of(b"---\nid: ownid02\n---\nbody\n")),
            ident: Some("ownid02".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        puts: vec![push],
        answers: vec![super::world::AnswerSeen {
            op: 8,
            dev: 2,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::KeepBoth,
            keys: vec![],
        }],
        scans: vec![super::world::ScanSeen {
            op: 8,
            dev: 2,
            at: 8,
            files: BTreeSet::from([
                "manuscript/CH1/a.md".to_owned(),
                "manuscript/ch1/a.md".to_owned(),
            ]),
            complete: true,
        }],
        ident_snaps: vec![vec![
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::from([
                ("manuscript/CH1/a.md".to_owned(), "winner01".to_owned()),
                ("manuscript/ch1/a.md".to_owned(), "ownid02".to_owned()),
            ]),
        ]],
        entries: vec![BTreeMap::new(), BTreeMap::new(), entries],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-frozen"));
}

#[test]
fn x_frozen_excuses_a_first_sync_onesided_copy_at_r_s_spelling() {
    let mut push = put(2, 8, "f/larger", "manuscript/ch1/a.md");
    push.id_line = Some("winner01".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/larger".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(B3::of(b"---\nid: winner01\n---\nbody\n")),
            ident: Some("winner01".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        puts: vec![put(0, 1, "f/other", "manuscript/ch1/scene0.md"), push],
        answers: vec![super::world::AnswerSeen {
            op: 8,
            dev: 2,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::KeepBoth,
            keys: vec![],
        }],
        scans: vec![super::world::ScanSeen {
            op: 8,
            dev: 2,
            at: 8,
            files: BTreeSet::from([
                "manuscript/CH1/a.md".to_owned(),
                "manuscript/ch1/a.md".to_owned(),
            ]),
            complete: true,
        }],
        ident_snaps: vec![vec![
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::from([
                ("manuscript/CH1/a.md".to_owned(), "winner01".to_owned()),
                ("manuscript/ch1/a.md".to_owned(), "ownid02".to_owned()),
            ]),
        ]],
        entries: vec![BTreeMap::new(), BTreeMap::new(), entries],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-frozen"));
}

#[test]
fn x_frozen_catches_a_first_sync_push_of_another_key_s_bytes() {
    let mut push = put(2, 8, "f/k", "manuscript/ch1/a.md");
    push.id_line = Some("winner01".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(B3::of(b"---\nid: ownid02\n---\nbody\n")),
            ident: Some("ownid02".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        puts: vec![push],
        answers: vec![super::world::AnswerSeen {
            op: 8,
            dev: 2,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::KeepBoth,
            keys: vec![],
        }],
        scans: vec![super::world::ScanSeen {
            op: 8,
            dev: 2,
            at: 8,
            files: BTreeSet::from([
                "manuscript/CH1/a.md".to_owned(),
                "manuscript/ch1/a.md".to_owned(),
            ]),
            complete: true,
        }],
        ident_snaps: vec![vec![
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::from([
                ("manuscript/CH1/a.md".to_owned(), "winner01".to_owned()),
                ("manuscript/ch1/a.md".to_owned(), "winner01".to_owned()),
            ]),
        ]],
        entries: vec![BTreeMap::new(), BTreeMap::new(), entries],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-frozen"));
}

#[test]
fn x_frozen_excuses_a_twinned_push_behind_its_own_key_s_history() {
    let mut push = put(2, 8, "f/smaller", "manuscript/ch1/a.md");
    push.id_line = Some("ownid02".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/smaller".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(B3::of(b"---\nid: ownid02\n---\nbody\n")),
            ident: Some("ownid02".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        puts: vec![put(1, 3, "f/smaller", "manuscript/ch1/a.md"), push],
        scans: vec![super::world::ScanSeen {
            op: 8,
            dev: 2,
            at: 8,
            files: BTreeSet::from([
                "manuscript/CH1/a.md".to_owned(),
                "manuscript/ch1/a.md".to_owned(),
            ]),
            complete: true,
        }],
        ident_snaps: vec![vec![
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::from([
                ("manuscript/CH1/a.md".to_owned(), "winner01".to_owned()),
                ("manuscript/ch1/a.md".to_owned(), "ownid02".to_owned()),
            ]),
        ]],
        entries: vec![BTreeMap::new(), BTreeMap::new(), entries],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-frozen"));
}

#[test]
fn x_frozen_catches_a_twinned_push_behind_a_smaller_key() {
    let mut push = put(2, 8, "f/smaller", "manuscript/ch1/a.md");
    push.id_line = Some("ownid02".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/smaller".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/a.md".to_owned(),
            live: Some(B3::of(b"---\nid: ownid02\n---\nbody\n")),
            ident: Some("ownid02".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        puts: vec![put(0, 3, "f/aaa", "manuscript/ch1/a.md"), push],
        scans: vec![super::world::ScanSeen {
            op: 8,
            dev: 2,
            at: 8,
            files: BTreeSet::from([
                "manuscript/CH1/a.md".to_owned(),
                "manuscript/ch1/a.md".to_owned(),
            ]),
            complete: true,
        }],
        ident_snaps: vec![vec![
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::from([
                ("manuscript/CH1/a.md".to_owned(), "winner01".to_owned()),
                ("manuscript/ch1/a.md".to_owned(), "ownid02".to_owned()),
            ]),
        ]],
        entries: vec![BTreeMap::new(), BTreeMap::new(), entries],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-frozen"));
}
#[test]
fn x_frozen_excuses_an_uncontested_onesided_copy_with_no_answer() {
    let mut push = put(2, 5, "f/k", "manuscript/CH1/a.md");
    push.id_line = Some("simid03".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/k".to_owned(),
        EntryInfo {
            path: "manuscript/CH1/a.md".to_owned(),
            live: Some(B3::of(b"---\nid: simid03\n---\nbody\n")),
            ident: Some("simid03".to_owned()),
            ..Default::default()
        },
    );
    let summary = Summary {
        converged: true,
        puts: vec![push],
        scans: vec![super::world::ScanSeen {
            op: 5,
            dev: 2,
            at: 5,
            files: BTreeSet::from([
                "manuscript/CH1/a.md".to_owned(),
                "manuscript/ch1/a.md".to_owned(),
            ]),
            complete: true,
        }],
        ident_snaps: vec![vec![
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::from([
                ("manuscript/CH1/a.md".to_owned(), "simid03".to_owned()),
                ("manuscript/ch1/a.md".to_owned(), "agday8gw".to_owned()),
            ]),
        ]],
        entries: vec![BTreeMap::new(), BTreeMap::new(), entries],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-frozen"));
}
#[test]
fn x_order_excuses_a_swap_cycle_member_s_claim() {
    let mut a_prev = version(0, "f/aaa", "manuscript/ch1/a.md");
    a_prev.dev = 0;
    a_prev.op = 0;
    let mut z_prev = version(1, "f/zzz", "manuscript/ch1/b.md");
    z_prev.dev = 0;
    z_prev.op = 0;
    let mut a_own = version(2, "f/aaa", "manuscript/ch1/b.md");
    a_own.dev = 0;
    a_own.op = 6;
    let mut z_own = version(3, "f/zzz", "manuscript/ch1/a.md");
    z_own.dev = 0;
    z_own.op = 6;
    let mut claim = put(0, 6, "f/aaa", "manuscript/ch1/b.md");
    claim.stored = true;
    claim.stamp_c = a_own.stamp_c;
    claim.stamp_d = a_own.stamp_d.clone();
    claim.sighted = BTreeSet::from(["f/aaa".to_owned(), "f/zzz".to_owned()]);
    let mut vacate = put(0, 6, "f/zzz", "manuscript/ch1/a.md");
    vacate.stored = true;
    vacate.stamp_c = z_own.stamp_c;
    vacate.stamp_d = z_own.stamp_d.clone();
    vacate.sighted = BTreeSet::from(["f/aaa".to_owned(), "f/zzz".to_owned()]);
    let summary = Summary {
        converged: true,
        log: vec![a_prev, z_prev, a_own, z_own],
        puts: vec![claim, vacate],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_catches_a_cycle_claim_out_of_key_order() {
    let mut a_prev = version(0, "f/aaa", "manuscript/ch1/a.md");
    a_prev.dev = 0;
    a_prev.op = 0;
    let mut z_prev = version(1, "f/zzz", "manuscript/ch1/b.md");
    z_prev.dev = 0;
    z_prev.op = 0;
    let mut z_own = version(2, "f/zzz", "manuscript/ch1/a.md");
    z_own.dev = 0;
    z_own.op = 6;
    let mut a_own = version(3, "f/aaa", "manuscript/ch1/b.md");
    a_own.dev = 0;
    a_own.op = 6;
    let mut claim = put(0, 6, "f/zzz", "manuscript/ch1/a.md");
    claim.stored = true;
    claim.stamp_c = z_own.stamp_c;
    claim.stamp_d = z_own.stamp_d.clone();
    claim.sighted = BTreeSet::from(["f/aaa".to_owned(), "f/zzz".to_owned()]);
    let mut vacate = put(0, 6, "f/aaa", "manuscript/ch1/b.md");
    vacate.stored = true;
    vacate.stamp_c = a_own.stamp_c;
    vacate.stamp_d = a_own.stamp_d.clone();
    vacate.sighted = BTreeSet::from(["f/aaa".to_owned(), "f/zzz".to_owned()]);
    let summary = Summary {
        converged: true,
        log: vec![a_prev, z_prev, z_own, a_own],
        puts: vec![claim, vacate],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "X-order"));
}

fn flip_flop_summary(same_path: bool) -> Summary {
    let bytes = b"---\nid: simid02\n---\nbody\n".to_vec();
    let hash = B3::of(&bytes);
    let first = "manuscript/ch1/scene2.md".to_owned();
    let second = if same_path {
        first.clone()
    } else {
        "manuscript/CH1/scene2.md".to_owned()
    };
    let mut v0 = version(0, "f/k", &first);
    v0.dev = 0;
    v0.op = 1;
    v0.blake3 = Some(hash);
    let mut v1 = version(1, "f/k", &second);
    v1.dev = 1;
    v1.op = 80;
    v1.blake3 = Some(hash);
    let mut v2 = version(2, "f/k", &first);
    v2.dev = 1;
    v2.op = 80;
    v2.blake3 = Some(hash);
    let mut p1 = put(1, 80, "f/k", &second);
    p1.stored = true;
    p1.blake3 = Some(hash);
    p1.sealed_hash = B3::of(b"first");
    let mut p2 = put(1, 80, "f/k", &first);
    p2.stored = true;
    p2.blake3 = Some(hash);
    p2.sealed_hash = B3::of(b"second");
    Summary {
        converged: true,
        log: vec![v0, v1, v2],
        puts: vec![p1, p2],
        ..Default::default()
    }
}

#[test]
fn x_noop_excuses_a_respelling_flip_flop() {
    let summary = flip_flop_summary(false);
    assert!(!names(&check(&summary, &test_keys()), "X-noop"));
}

#[test]
fn x_noop_reads_the_previous_version_by_log_position() {
    let mut summary = flip_flop_summary(false);
    summary.log[1].seq = 2;
    summary.log[2].seq = 3;
    assert!(!names(&check(&summary, &test_keys()), "X-noop"));
}

#[test]
fn x_noop_catches_a_same_path_echo() {
    let summary = flip_flop_summary(true);
    assert!(names(&check(&summary, &test_keys()), "X-noop"));
}

#[test]
fn quiesce_keeps_the_short_floor_without_a_failed_apply_park() {
    let mut world = World::new(0, true);
    let before = world.now;
    assert!(world.quiesce(), "an empty world converges");
    let passes = (world.now - before) / 61_000;
    assert!(
        passes <= 14,
        "no park standing, so quiescence exits near pass 11, not 21: {passes} passes"
    );
}

#[test]
fn an_external_break_records_the_markers_it_orphans() {
    use super::world::Op;
    let mut world = World::new(10, true);
    world.apply(Op::Create { dev: 0, file: 0 });
    world.apply(Op::ExtBreak {
        dev: 0,
        file: 0,
        variant: 3,
    });
    assert_eq!(world.drops.len(), 1, "the break records one drop");
    let drop = &world.drops[0];
    assert_eq!(drop.op, 1);
    assert_eq!(drop.dev, 0);
    assert_eq!(
        drop.markers,
        BTreeSet::from([Marker { dev: 0, n: 0 }]),
        "only the before-markers record, not the appended one"
    );
    assert!(matches!(drop.cause, super::world::DropCause::ExtBreak));
}

#[test]
fn an_external_strip_records_the_markers_it_orphans() {
    use super::world::Op;
    let mut world = World::new(10, true);
    world.apply(Op::ExtStripId { dev: 0, file: 7 });
    assert!(world.drops.is_empty(), "no file, no drop");
    world.apply(Op::Create { dev: 0, file: 0 });
    world.apply(Op::ExtStripId { dev: 0, file: 0 });
    assert_eq!(world.drops.len(), 1, "the strip records one drop");
    let drop = &world.drops[0];
    assert_eq!(drop.op, 2);
    assert_eq!(drop.dev, 0);
    assert_eq!(
        drop.markers,
        BTreeSet::from([Marker { dev: 0, n: 0 }]),
        "only the before-markers record, not the appended one"
    );
    assert!(matches!(drop.cause, super::world::DropCause::ExtStrip));
}

#[test]
fn x_copy_excuses_a_one_ident_copy_renamed_then_written() {
    let marks = BTreeSet::from([Marker { dev: 0, n: 3 }, Marker { dev: 0, n: 8 }]);
    let mut copied = batch(80, 0);
    copied.copies = vec![("manuscript/ch1/scene4.md".to_owned(), marks.clone())];
    copied.renames = vec![(
        "manuscript/ch1/scene4.md".to_owned(),
        "manuscript/ch2/moved3.md".to_owned(),
    )];
    copied.writes = vec![(
        "manuscript/ch2/moved3.md".to_owned(),
        crate::model::B3::of(b"theirs"),
        None,
    )];
    copied.order = vec!['C', 'R', 'W'];
    let mut lost = put(0, 61, "f/k", "manuscript/ch1/scene4.md");
    lost.markers = marks;
    lost.lost = true;
    let mut wrote = act(55, 0, "manuscript/ch1/scene4.md");
    wrote.key = Some("f/k".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![copied],
        puts: vec![lost],
        acts: vec![wrote],
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "X-copy"),
        "a keyless one-ident copy is ours"
    );
}

#[test]
fn x_copy_catches_a_rename_write_pair_behind_a_live_entry() {
    let marks = BTreeSet::from([Marker { dev: 0, n: 3 }, Marker { dev: 0, n: 8 }]);
    let mut copied = batch(80, 0);
    copied.copies = vec![("manuscript/ch1/scene4.md".to_owned(), marks.clone())];
    copied.renames = vec![(
        "manuscript/ch1/scene4.md".to_owned(),
        "manuscript/ch2/moved3.md".to_owned(),
    )];
    copied.writes = vec![(
        "manuscript/ch2/moved3.md".to_owned(),
        crate::model::B3::of(b"theirs"),
        None,
    )];
    copied.order = vec!['C', 'R', 'W'];
    copied.entries = BTreeMap::from([(
        "manuscript/ch1/scene4.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    )]);
    let mut lost = put(0, 61, "f/k", "manuscript/ch1/scene4.md");
    lost.markers = marks;
    lost.lost = true;
    let summary = Summary {
        converged: true,
        batches: vec![copied],
        puts: vec![lost],
        ..Default::default()
    };
    assert!(
        names(&check(&summary, &test_keys()), "X-copy"),
        "a clash copy behind a live entry still fires"
    );
}

#[test]
fn x_spell_skips_tombstones() {
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/scene0-2.md".to_owned(),
        ("f/j".to_owned(), vec![]),
    );
    let mut sent = put(0, 49, "f/k", "Manuscript/ch1/scene0-2.md");
    sent.tomb = true;
    let summary = Summary {
        converged: true,
        remote,
        puts: vec![sent],
        log: vec![version(0, "f/j", "manuscript/ch1/scene0-2.md")],
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "X-spell"),
        "a tomb's path is not a disk spelling"
    );
}

#[test]
fn x_spell_catches_a_file_at_a_stale_caps_path() {
    let mut remote = BTreeMap::new();
    remote.insert(
        "manuscript/ch1/scene0-2.md".to_owned(),
        ("f/j".to_owned(), vec![]),
    );
    let sent = put(0, 49, "f/k", "Manuscript/ch1/scene0-2.md");
    let summary = Summary {
        converged: true,
        remote,
        puts: vec![sent],
        log: vec![version(0, "f/j", "manuscript/ch1/scene0-2.md")],
        ..Default::default()
    };
    assert!(
        names(&check(&summary, &test_keys()), "X-spell"),
        "a file at a stale-caps path still fires"
    );
}

#[test]
fn x_vanish_skips_a_tomb_of_another_key() {
    let mut gone = put(0, 49, "f/k", "Manuscript/ch1/scene0-2.md");
    gone.tomb = true;
    gone.stored = true;
    let mut renamed = act(36, 0, "manuscript/ch2/moved3.md");
    renamed.renamed = true;
    renamed.from = Some("manuscript/ch1/scene0.md".to_owned());
    renamed.key = Some("f/other".to_owned());
    let summary = Summary {
        converged: true,
        puts: vec![gone],
        acts: vec![renamed],
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "X-vanish"),
        "another key's tomb is not the rename's vanish"
    );
}

#[test]
fn x_vanish_catches_a_tomb_of_the_renamed_key() {
    let mut gone = put(0, 49, "f/k", "manuscript/ch2/moved3.md");
    gone.tomb = true;
    gone.stored = true;
    let mut renamed = act(36, 0, "manuscript/ch2/moved3.md");
    renamed.renamed = true;
    renamed.from = Some("manuscript/ch1/scene0.md".to_owned());
    renamed.key = Some("f/k".to_owned());
    let summary = Summary {
        converged: true,
        puts: vec![gone],
        acts: vec![renamed],
        ..Default::default()
    };
    assert!(
        names(&check(&summary, &test_keys()), "X-vanish"),
        "the renamed key's tomb still fires"
    );
}

#[test]
fn x_vanish_skips_a_folder_respell() {
    let mut gone = put(2, 74, "f/k", "trash/note7.markdown");
    gone.tomb = true;
    gone.stored = true;
    let mut respell = act(31, 2, "manuscript/CH1");
    respell.renamed = true;
    respell.from = Some("manuscript/ch1".to_owned());
    respell.folder = true;
    let summary = Summary {
        converged: true,
        puts: vec![gone],
        acts: vec![respell],
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "X-vanish"),
        "a folder respell is not the tomb's rename"
    );
}

#[test]
fn xspell_excuses_a_put_matching_the_vault_spelling_at_send_time() {
    let sent = version(3, "f/k", "manuscript/ch1/scene0.md");
    let mut flipped = version(11, "f/k", "manuscript/CH1/scene0.md");
    flipped.dev = 1;
    let summary = Summary {
        converged: true,
        puts: vec![put(0, 3, "f/k", "manuscript/ch1/scene0.md")],
        log: vec![sent, flipped],
        remote: BTreeMap::from([(
            "manuscript/CH1/scene0.md".to_owned(),
            ("f/k".to_owned(), Vec::new()),
        )]),
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "X-spell"),
        "a put matching the then-current vault spelling stays quiet"
    );
}

#[test]
fn xspell_catches_a_put_against_an_older_vault_spelling() {
    let mut flipped = version(11, "f/k", "manuscript/CH1/scene0.md");
    flipped.dev = 1;
    let summary = Summary {
        converged: true,
        puts: vec![put(0, 50, "f/k", "manuscript/ch1/scene0.md")],
        log: vec![flipped],
        remote: BTreeMap::from([(
            "manuscript/CH1/scene0.md".to_owned(),
            ("f/k".to_owned(), Vec::new()),
        )]),
        ..Default::default()
    };
    assert!(
        names(&check(&summary, &test_keys()), "X-spell"),
        "a put against an older vault spelling still fires"
    );
}

#[test]
fn xspell_excuses_a_put_beside_a_same_op_flip() {
    let sent = version(3, "f/k", "manuscript/ch1/scene0.md");
    let mut flipped = version(53, "f/k", "manuscript/CH1/scene0.md");
    flipped.dev = 1;
    let summary = Summary {
        converged: true,
        puts: vec![put(0, 53, "f/k", "manuscript/ch1/scene0.md")],
        log: vec![sent, flipped],
        remote: BTreeMap::from([(
            "manuscript/CH1/scene0.md".to_owned(),
            ("f/k".to_owned(), Vec::new()),
        )]),
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "X-spell"),
        "a put beside a same-op flip stays quiet"
    );
}

#[test]
fn xspell_excuses_either_spelling_of_a_mid_respell_fold() {
    let mut upper = version(11, "f/a", "manuscript/CH1/scene0.md");
    upper.dev = 1;
    let mut lower = version(65, "f/b", "manuscript/ch1/scene4-2.md");
    lower.dev = 1;
    let summary = Summary {
        converged: true,
        puts: vec![put(0, 71, "f/a", "manuscript/CH1/scene0.md")],
        log: vec![upper, lower],
        remote: BTreeMap::from([(
            "manuscript/ch1/scene4-2.md".to_owned(),
            ("f/b".to_owned(), Vec::new()),
        )]),
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "X-spell"),
        "a mid-respell fold excuses either live spelling"
    );
}

#[test]
fn xspell_counts_a_same_op_landing_before_the_put() {
    let old = version(3, "f/a", "manuscript/ch1/scene0.md");
    let mut other = version(80, "f/b", "manuscript/CH1/scene1.md");
    other.dev = 1;
    let mut ours = version(80, "f/c", "manuscript/CH1/broken6-1.md");
    ours.dev = 0;
    let mut stored = put(0, 80, "f/c", "manuscript/CH1/broken6-1.md");
    stored.stored = true;
    stored.stamp_c = ours.stamp_c;
    stored.stamp_d = ours.stamp_d.clone();
    let summary = Summary {
        converged: true,
        puts: vec![stored],
        log: vec![old, other, ours],
        remote: BTreeMap::from([(
            "manuscript/ch1/scene0.md".to_owned(),
            ("f/a".to_owned(), Vec::new()),
        )]),
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "X-spell"),
        "a same-op landing before the put excuses its spelling"
    );
}

fn rejected_vacater_summary(tombed: bool) -> Summary {
    let mut first = version(0, "f/v", "manuscript/ch1/scene0.md");
    first.op = 3;
    first.stamp_c = 1;
    first.stamp_d = "d0".to_owned();
    let mut tomb = version(10, "f/v", "manuscript/ch1/scene0.md");
    tomb.op = 43;
    tomb.tomb = true;
    tomb.stamp_c = 10;
    tomb.stamp_d = "d0".to_owned();
    tomb.base = Some((1, "d0".to_owned()));
    let mut retry = version(13, "f/v", "manuscript/ch2/moved2.md");
    retry.op = 43;
    retry.dev = 1;
    retry.stamp_c = 68;
    retry.stamp_d = "d1".to_owned();
    retry.base = Some((if tombed { 10 } else { 1 }, "d0".to_owned()));
    let mut back = version(20, "f/v", "manuscript/ch1/scene0.md");
    back.op = 79;
    back.stamp_c = 69;
    back.stamp_d = "d0".to_owned();
    back.base = Some((68, "d1".to_owned()));
    let mut landed = version(27, "f/c", "manuscript/ch1/scene0.md");
    landed.op = 79;
    landed.dev = 1;
    landed.stamp_c = 76;
    landed.stamp_d = "d1".to_owned();
    let mut log = vec![first, retry, back, landed];
    if tombed {
        log.insert(1, tomb);
    }
    let mut attempt = put(1, 43, "f/v", "manuscript/ch2/moved2.md");
    attempt.stamp_c = 67;
    attempt.stamp_d = "d1".to_owned();
    attempt.base = Some((1, "d0".to_owned()));
    let mut retry_put = put(1, 43, "f/v", "manuscript/ch2/moved2.md");
    retry_put.stored = true;
    retry_put.stamp_c = 68;
    retry_put.stamp_d = "d1".to_owned();
    retry_put.base = Some((if tombed { 10 } else { 1 }, "d0".to_owned()));
    let mut claim = put(1, 79, "f/c", "manuscript/ch1/scene0.md");
    claim.stored = true;
    claim.stamp_c = 76;
    claim.stamp_d = "d1".to_owned();
    Summary {
        converged: true,
        log,
        puts: vec![attempt, retry_put, claim],
        ..Default::default()
    }
}

#[test]
fn x_order_excuses_a_rejected_push_whose_retry_shows_no_vacate() {
    let summary = rejected_vacater_summary(true);
    assert!(!names(&check(&summary, &test_keys()), "X-order"));
}

#[test]
fn x_order_catches_a_rejected_push_whose_retry_really_vacates() {
    let summary = rejected_vacater_summary(false);
    assert!(names(&check(&summary, &test_keys()), "X-order"));
}

fn s498_summary(tombed: bool) -> Summary {
    let path = "manuscript/ch1/scene2.md";
    let twin = "manuscript/CH1/scene2.md";
    let mut created = put(2, 29, "f/a", path);
    created.stored = true;
    created.id_line = Some("simid02".to_owned());
    let mut ours = put(2, 80, "f/b", path);
    ours.stored = true;
    ours.id_line = Some("y3qkyc0c".to_owned());
    let mut puts = vec![created];
    if tombed {
        let mut tomb = put(1, 59, "f/a", path);
        tomb.tomb = true;
        tomb.stored = true;
        puts.push(tomb);
    }
    puts.push(ours);
    let mut ids = BTreeMap::new();
    ids.insert(path.to_owned(), "y3qkyc0c".to_owned());
    ids.insert(twin.to_owned(), "hdvcwhyv".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/b".to_owned(),
        EntryInfo {
            path: path.to_owned(),
            stamp_c: 77,
            stamp_d: "dddddddd".to_owned(),
            live: None,
            ident: Some("y3qkyc0c".to_owned()),
        },
    );
    Summary {
        converged: true,
        live: vec![BTreeMap::new(); 3],
        puts,
        scans: vec![super::world::ScanSeen {
            op: 80,
            dev: 2,
            at: 0,
            files: [path.to_owned(), twin.to_owned()].into(),
            complete: true,
        }],
        entries: vec![BTreeMap::new(), BTreeMap::new(), entries],
        ident_snaps: vec![vec![BTreeMap::new(), BTreeMap::new(), ids]],
        ..Default::default()
    }
}

#[test]
fn x_frozen_ignores_a_smaller_key_tombed_before_the_push() {
    assert!(!names(
        &check(&s498_summary(true), &test_keys()),
        "X-frozen"
    ));
}

#[test]
fn x_frozen_catches_a_push_behind_a_live_smaller_key() {
    assert!(names(
        &check(&s498_summary(false), &test_keys()),
        "X-frozen"
    ));
}

fn s147_summary() -> Summary {
    let path = "Manuscript/a.md";
    let straggler = b"---\nid: simid01\n---\nm:0.1\n".to_vec();
    let key = "f/straggler";
    Summary {
        converged: true,
        live: vec![BTreeMap::from([(path.to_owned(), straggler.clone())])],
        remote: BTreeMap::from([
            (path.to_owned(), (key.to_owned(), straggler.clone())),
            (
                "manuscript/b.md".to_owned(),
                (
                    "f/other".to_owned(),
                    b"---\nid: simid02\n---\nm:0.2\n".to_vec(),
                ),
            ),
        ]),
        entries: vec![BTreeMap::from([(
            key.to_owned(),
            EntryInfo {
                path: path.to_owned(),
                live: Some(B3::of(&straggler)),
                ..Default::default()
            },
        )])],
        key_notices: vec![vec![(
            key.to_owned(),
            "a folder differs from another only by capitals".to_owned(),
        )]],
        ..Default::default()
    }
}

#[test]
fn l2_excuses_a_split_behind_a_noticed_case_folder_straggler() {
    assert!(!names(&check(&s147_summary(), &test_keys()), "L2"));
}

#[test]
fn l2_catches_a_case_folder_straggler_without_a_notice() {
    let mut summary = s147_summary();
    summary.key_notices[0].clear();
    assert!(names(&check(&summary, &test_keys()), "L2"));
}

#[test]
fn l2_catches_a_case_folder_straggler_without_an_id_line() {
    let mut summary = s147_summary();
    let bytes = b"m:0.1\n".to_vec();
    summary.remote.get_mut("Manuscript/a.md").unwrap().1 = bytes.clone();
    summary.live[0].insert("Manuscript/a.md".to_owned(), bytes.clone());
    summary.entries[0].get_mut("f/straggler").unwrap().live = Some(B3::of(&bytes));
    assert!(names(&check(&summary, &test_keys()), "L2"));
}

#[test]
fn l2_catches_a_case_folder_split_with_a_non_straggler_file() {
    let mut summary = s147_summary();
    summary.remote.insert(
        "Manuscript/c.txt".to_owned(),
        (
            "f/plain".to_owned(),
            b"---\nid: simid03\n---\nm:0.3\n".to_vec(),
        ),
    );
    assert!(names(&check(&summary, &test_keys()), "L2"));
}

fn s570_summary() -> Summary {
    let twin = "manuscript/ch1/a.md";
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/CH1/a.md".to_owned(),
        b"---\nid: simid01\n---\nm:0.1\n".to_vec(),
    );
    live.insert(twin.to_owned(), b"---\nid: simid02\n---\nm:0.2\n".to_vec());
    live.insert(
        "manuscript/ch1/b.md".to_owned(),
        b"---\nid: simid03\n---\nm:0.3\n".to_vec(),
    );
    let mut remote = BTreeMap::new();
    for (path, key) in [
        ("manuscript/CH1/a.md", "f/k1"),
        ("manuscript/ch1/b.md", "f/k3"),
    ] {
        remote.insert(path.to_owned(), (key.to_owned(), live[path].clone()));
    }
    Summary {
        converged: true,
        live: vec![live],
        remote,
        insensitive: vec![false],
        key_notices: vec![vec![
            ("f/k1".to_owned(), "a target is occupied".to_owned()),
            (
                id_key(twin, "simid02"),
                "the key is frozen behind a held name".to_owned(),
            ),
        ]],
        ..Default::default()
    }
}

#[test]
fn l2_excuses_a_split_whose_placement_waits_behind_a_shadow() {
    assert!(!names(&check(&s570_summary(), &test_keys()), "L2"));
}

#[test]
fn l2_catches_a_split_with_no_shadow_notice() {
    let mut quiet = s570_summary();
    quiet.key_notices[0].retain(|(_, text)| text != "the key is frozen behind a held name");
    assert!(names(&check(&quiet, &test_keys()), "L2"));
    let mut unplaced = s570_summary();
    unplaced.key_notices[0].retain(|(_, text)| text != "a target is occupied");
    assert!(names(&check(&unplaced, &test_keys()), "L2"));
    let mut alone = s570_summary();
    alone.live[0].remove("manuscript/CH1/a.md");
    assert!(names(&check(&alone, &test_keys()), "L2"));
    let mut folded = s570_summary();
    folded.insensitive = vec![true];
    assert!(names(&check(&folded, &test_keys()), "L2"));
    let mut third = s570_summary();
    third.remote.insert(
        "manuscript/Ch1/c.md".to_owned(),
        ("f/k4".to_owned(), b"m:0.4\n".to_vec()),
    );
    assert!(names(&check(&third, &test_keys()), "L2"));
}

#[test]
fn summary_gathers_each_device_s_key_notices() {
    let ops = vec![
        Op::Create { dev: 0, file: 6 },
        Op::Tick { ms: 7 },
        Op::ExtBreak {
            dev: 1,
            file: 6,
            variant: 4,
        },
        Op::Edit { dev: 1, file: 6 },
    ];
    let mut world = World::new(3, false);
    world.run(&ops);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    for dev in 0..world.devices.len() {
        let status: Vec<(String, String)> = world.devices[dev]
            .engine
            .status(&world.gov)
            .key_notices
            .into_iter()
            .filter_map(|notice| notice.key.map(|key| (key.as_str().to_owned(), notice.text)))
            .collect();
        assert_eq!(summary.key_notices[dev], status);
    }
    assert!(
        summary.key_notices[1]
            .iter()
            .any(|(_, text)| text == "a broken edit stays local"),
        "{:?}",
        summary.key_notices[1]
    );
}
fn split_held_summary(noticed: [bool; 2], broken: bool) -> Summary {
    let clean = b"---\nid: simid02\n---\nm:0.2\n".to_vec();
    let mut held = clean.clone();
    held.extend_from_slice(&[0xff, 0xfe, 0xfd]);
    let file = if broken { held } else { clean };
    let other = b"---\nid: simid01\n---\nm:0.1\n".to_vec();
    let mut broke = act(5, 0, "manuscript/ch1/c.md");
    broke.broke = true;
    broke.kalem = false;
    broke.ident = Some("simid02".to_owned());
    broke.key = Some("f/k2".to_owned());
    let mut live = Vec::new();
    let mut entries = Vec::new();
    let mut key_notices = Vec::new();
    for (dev, path) in ["manuscript/ch1/c.md", "manuscript/CH1/c.md"]
        .iter()
        .enumerate()
    {
        live.push(BTreeMap::from([(path.to_string(), file.clone())]));
        entries.push(BTreeMap::from([(
            "f/k2".to_owned(),
            EntryInfo {
                path: "manuscript/ch1/c.md".to_owned(),
                live: Some(B3::of(&file)),
                ident: Some("simid02".to_owned()),
                ..Default::default()
            },
        )]));
        key_notices.push(if noticed[dev] {
            vec![("f/k2".to_owned(), "a broken edit stays local".to_owned())]
        } else {
            Vec::new()
        });
    }
    Summary {
        converged: true,
        live,
        remote: BTreeMap::from([
            ("manuscript/CH1/a.md".to_owned(), ("f/k1".to_owned(), other)),
            ("manuscript/ch1/c.md".to_owned(), ("f/k2".to_owned(), file)),
        ]),
        acts: vec![broke],
        entries,
        key_notices,
        insensitive: vec![false, false],
        ..Default::default()
    }
}

#[test]
fn l2_excuses_a_split_behind_a_held_file_with_notice_on_every_holder() {
    assert!(!names(
        &check(&split_held_summary([true, true], true), &test_keys()),
        "L2"
    ));
}

#[test]
fn l2_catches_a_held_split_with_one_holder_unnoticed() {
    assert!(names(
        &check(&split_held_summary([true, false], true), &test_keys()),
        "L2"
    ));
}

#[test]
fn l2_catches_a_split_whose_straggler_is_not_held() {
    assert!(names(
        &check(&split_held_summary([true, true], false), &test_keys()),
        "L2"
    ));
}

#[test]
fn l2_catches_a_held_split_with_a_third_unexplained_spelling() {
    let mut third = split_held_summary([true, true], true);
    third.remote.insert(
        "manuscript/Ch1/d.md".to_owned(),
        ("f/k4".to_owned(), b"m:0.4\n".to_vec()),
    );
    assert!(names(&check(&third, &test_keys()), "L2"));
}

#[test]
fn l2_excuses_a_held_straggler_moved_off_its_fold() {
    let moved_off = |with_act: bool| {
        let mut summary = split_held_summary([true, true], true);
        let file = summary.live[1]
            .remove("manuscript/CH1/c.md")
            .expect("d1's file");
        summary.live[1].insert("manuscript/CH1/d.md".to_owned(), file);
        if with_act {
            let mut moved = act(6, 1, "manuscript/ch1/d.md");
            moved.renamed = true;
            moved.from = Some("manuscript/ch1/c.md".to_owned());
            moved.ident = Some("simid02".to_owned());
            moved.key = Some("f/k2".to_owned());
            summary.acts.push(moved);
        }
        summary
    };
    assert!(
        !names(&check(&moved_off(true), &test_keys()), "L2"),
        "moved by its own rename"
    );
    assert!(
        names(&check(&moved_off(false), &test_keys()), "L2"),
        "an unexplained off-fold file fires"
    );
}

#[test]
fn l2_excuses_a_frozen_straggler_with_a_twin() {
    let frozen = |twin: bool| {
        let mut summary = split_held_summary([true, true], true);
        let clean = b"---\nid: simid02\n---\nm:0.2\n".to_vec();
        summary.live[1].insert("manuscript/CH1/c.md".to_owned(), clean.clone());
        summary.key_notices[1] = vec![(
            "f/k2".to_owned(),
            "the key is frozen behind a held name".to_owned(),
        )];
        if twin {
            summary.live[1].insert("manuscript/CH1/c-copy.md".to_owned(), clean);
        }
        summary
    };
    assert!(
        !names(&check(&frozen(true), &test_keys()), "L2"),
        "frozen behind a twin"
    );
    assert!(
        names(&check(&frozen(false), &test_keys()), "L2"),
        "a frozen notice over one file fires"
    );
}

fn split_owed_summary(hosted: bool, scanned: u64) -> Summary {
    let mut summary = split_held_summary([false, false], false);
    summary.hosted = hosted;
    summary.key_notices = vec![Vec::new(), Vec::new()];
    summary.dirsplit_first = vec![
        BTreeMap::from([("manuscript/ch1".to_owned(), 100_000)]),
        BTreeMap::from([("manuscript/ch1".to_owned(), 100_000)]),
    ];
    summary.scans = (0..2)
        .map(|dev| super::world::ScanSeen {
            op: 10,
            dev,
            at: scanned,
            files: BTreeSet::new(),
            complete: true,
        })
        .collect();
    summary
}

#[test]
fn l2_excuses_a_hosted_split_owed_its_rescan() {
    assert!(!names(
        &check(&split_owed_summary(true, 150_000), &test_keys()),
        "L2"
    ));
    assert!(names(
        &check(&split_owed_summary(true, 170_000), &test_keys()),
        "L2"
    ));
    assert!(names(
        &check(&split_owed_summary(false, 150_000), &test_keys()),
        "L2"
    ));
}

fn restored_chain(
    base: (u64, &str),
    r0_markers: &[Marker],
    r1_markers: &[Marker],
    next_markers: &[Marker],
    restored: bool,
) -> Summary {
    let path = "manuscript/ch1/a.md";
    let mut r0 = version(0, "f/k", path);
    r0.stamp_c = 5;
    r0.stamp_d = "d0d0d0d0".to_owned();
    r0.markers = r0_markers.iter().copied().collect();
    let mut r1 = version(1, "f/k", path);
    r1.stamp_c = 21;
    r1.stamp_d = "d0d0d0d0".to_owned();
    r1.base = Some((5, "d0d0d0d0".to_owned()));
    r1.markers = r1_markers.iter().copied().collect();
    let mut next = version(2, "f/k", path);
    next.stamp_c = 100;
    next.stamp_d = "d1d1d1d1".to_owned();
    next.dev = 1;
    next.base = Some((base.0, base.1.to_owned()));
    next.markers = next_markers.iter().copied().collect();
    Summary {
        converged: true,
        log: vec![r0, r1, next],
        restores: if restored {
            vec![super::world::RestoreSeen {
                op: 1,
                from: 1,
                to: 2,
            }]
        } else {
            Vec::new()
        },
        ..Default::default()
    }
}

#[test]
fn c5_step8_restore_model_judges_rows_against_the_standing_predecessor() {
    let m1 = Marker { dev: 0, n: 1 };
    let unmodelled = restored_chain((5, "d0d0d0d0"), &[], &[m1], &[], false);
    let findings = check(&unmodelled, &test_keys());
    assert!(names(&findings, "X-base"));
    assert!(names(&findings, "P1"));
    let modelled = restored_chain((5, "d0d0d0d0"), &[], &[m1], &[], true);
    let findings = check(&modelled, &test_keys());
    assert!(
        !names(&findings, "X-base"),
        "{:?}",
        findings.iter().map(|f| f.check).collect::<Vec<_>>()
    );
    assert!(!names(&findings, "P1"));
    let repair = restored_chain((21, "d0d0d0d0"), &[], &[m1], &[m1], true);
    assert!(!names(&check(&repair, &test_keys()), "X-base"));
    let mut disorder = restored_chain((5, "d0d0d0d0"), &[], &[], &[], true);
    disorder.log[2].stamp_c = 20;
    assert!(names(&check(&disorder, &test_keys()), "X-stamp"));
}

#[test]
fn c5_step8_restore_model_guards_still_fire() {
    let m0 = Marker { dev: 0, n: 0 };
    let m1 = Marker { dev: 0, n: 1 };
    let stray = restored_chain((9, "d0d0d0d0"), &[], &[m1], &[], true);
    assert!(names(&check(&stray, &test_keys()), "X-base"));
    let displaced = restored_chain((5, "d0d0d0d0"), &[m0], &[m0, m1], &[], true);
    assert!(names(&check(&displaced, &test_keys()), "P1"));
    let unrecorded = restored_chain((5, "d0d0d0d0"), &[], &[m1], &[], false);
    assert!(names(&check(&unrecorded, &test_keys()), "X-base"));
}

fn restamp(op: usize) -> PutInfo {
    let mut again = put(0, op, "f/k", "manuscript/ch1/a.md");
    again.stored = true;
    again.blake3 = Some(crate::model::B3::of(b"same\n"));
    again.sealed_hash = crate::model::B3::of(format!("sealed-{op}").as_bytes());
    again
}

fn restamp_summary(puts: Vec<PutInfo>, answer_dev: usize) -> Summary {
    let hash = crate::model::B3::of(b"same\n");
    let mut log = Vec::new();
    let mut held = version(0, "f/k", "manuscript/ch1/a.md");
    held.dev = 1;
    held.blake3 = Some(hash);
    log.push(held);
    for put in &puts {
        let mut own = version(log.len(), "f/k", "manuscript/ch1/a.md");
        own.dev = 0;
        own.op = put.op;
        own.blake3 = Some(hash);
        log.push(own);
    }
    Summary {
        converged: true,
        log,
        puts,
        answers: vec![super::world::AnswerSeen {
            op: 1,
            dev: answer_dev,
            ask: super::world::AskKind::OlderCopy,
            choice: crate::engine::Choice::UploadOlder,
            keys: vec!["f/k".to_owned()],
        }],
        ..Default::default()
    }
}

#[test]
fn c5_step8_x_noop_exempts_only_the_consented_restamp() {
    let consented = restamp_summary(vec![restamp(1)], 0);
    assert!(!names(&check(&consented, &test_keys()), "X-noop"));
    let other = restamp_summary(vec![restamp(1)], 1);
    assert!(names(&check(&other, &test_keys()), "X-noop"));
    let before = restamp_summary(vec![restamp(0)], 0);
    assert!(names(&check(&before, &test_keys()), "X-noop"));
    let twice = restamp_summary(vec![restamp(1), restamp(2)], 0);
    assert!(names(&check(&twice, &test_keys()), "X-noop"));
}
