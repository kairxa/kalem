use super::*;

#[test]
fn i3_remove_catches_a_tombless_remove_and_an_unkept_one() {
    let marker = Marker { dev: 0, n: 0 };
    let mut bad = batch(0, 0);
    bad.removes.push((
        "manuscript/ch1/a.md".to_owned(),
        BTreeSet::from([marker]),
        None,
        "f/k".to_owned(),
    ));
    bad.entries.insert(
        "manuscript/ch1/a.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut tomb = version(0, "f/k", "manuscript/ch1/a.md");
    tomb.tomb = true;
    tomb.stamp_c = 2;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![bad],
        log: vec![tomb],
        checkpoints: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_catches_an_entryless_remove_without_its_copy() {
    let mut bad = batch(0, 0);
    bad.removes.push((
        "manuscript/_folder.yaml".to_owned(),
        BTreeSet::new(),
        Some("zzzzzzzz".to_owned()),
        "f/k".to_owned(),
    ));
    let mut live = version(0, "f/k", "manuscript/_folder.yaml");
    live.ident = Some("aaaaaaaa".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        log: vec![live],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_catches_an_entryless_remove_of_a_synced_ident() {
    let mut bad = batch(0, 0);
    bad.removes.push((
        "manuscript/_folder.yaml".to_owned(),
        BTreeSet::new(),
        Some("aaaaaaaa".to_owned()),
        "f/k".to_owned(),
    ));
    bad.copies
        .push(("manuscript/_folder.yaml".to_owned(), BTreeSet::new()));
    let mut live = version(0, "f/k", "manuscript/_folder.yaml");
    live.ident = Some("aaaaaaaa".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        log: vec![live],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_catches_an_entryless_remove_citing_no_tomb() {
    let mut bad = batch(0, 0);
    bad.removes.push((
        "manuscript/_folder.yaml".to_owned(),
        BTreeSet::new(),
        Some("zzzzzzzz".to_owned()),
        "f/k".to_owned(),
    ));
    bad.copies
        .push(("manuscript/_folder.yaml".to_owned(), BTreeSet::new()));
    let mut other = version(0, "f/other", "manuscript/ch1/b.md");
    other.tomb = true;
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        log: vec![other],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_catches_an_entryless_remove_that_keeps_nothing() {
    let marker = Marker { dev: 0, n: 0 };
    let mut bad = batch(0, 0);
    bad.removes.push((
        "manuscript/_folder.yaml".to_owned(),
        BTreeSet::from([marker]),
        Some("zzzzzzzz".to_owned()),
        "f/k".to_owned(),
    ));
    bad.copies
        .push(("manuscript/_folder.yaml".to_owned(), BTreeSet::new()));
    let mut tomb = version(0, "f/k", "manuscript/_folder.yaml");
    tomb.tomb = true;
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        log: vec![tomb],
        checkpoints: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_excuses_an_entryless_path_remove_with_a_descending_proof() {
    let keys = test_keys();
    let proof = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid00"));
    let mut held = batch(60, 0);
    held.removes.push((
        "manuscript/ch1/fromtpl5.md".to_owned(),
        BTreeSet::new(),
        Some("simid00".to_owned()),
        proof.clone(),
    ));
    held.copies
        .push(("manuscript/ch1/fromtpl5.md".to_owned(), BTreeSet::new()));
    held.entries.insert(
        "manuscript/ch1/scene0.md".to_owned(),
        (proof.clone(), 1, "eeeeeeee".to_owned()),
    );
    let mut live = version(0, &proof, "manuscript/ch1/scene0.md");
    live.stamp_c = 1;
    live.stamp_d = "eeeeeeee".to_owned();
    live.ident = Some("simid00".to_owned());
    let mut tomb = version(1, &proof, "manuscript/ch1/scene0.md");
    tomb.tomb = true;
    tomb.stamp_c = 7;
    tomb.stamp_d = "dddddddd".to_owned();
    tomb.base = Some((1, "eeeeeeee".to_owned()));
    tomb.op = 51;
    let summary = Summary {
        converged: true,
        batches: vec![held],
        log: vec![live, tomb],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &keys), "I3-remove"));
}

#[test]
fn i3_remove_excuses_a_first_sync_remove_on_its_ident_link() {
    let keys = test_keys();
    let proof = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid00"));
    let mut answer = batch(80, 1);
    answer.removes.push((
        "manuscript/ch1/scene0.md".to_owned(),
        BTreeSet::new(),
        Some("simid00".to_owned()),
        proof.clone(),
    ));
    answer
        .copies
        .push(("manuscript/ch1/scene0.md".to_owned(), BTreeSet::new()));
    answer.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/other".to_owned(), 1, "ffffffff".to_owned()),
    );
    let mut live = version(0, &proof, "manuscript/ch1/scene0.md");
    live.stamp_c = 1;
    live.stamp_d = "eeeeeeee".to_owned();
    live.ident = Some("simid00".to_owned());
    let mut tomb = version(1, &proof, "manuscript/ch1/scene0.md");
    tomb.tomb = true;
    tomb.stamp_c = 7;
    tomb.stamp_d = "dddddddd".to_owned();
    tomb.base = Some((1, "eeeeeeee".to_owned()));
    tomb.op = 51;
    let summary = Summary {
        converged: true,
        batches: vec![answer],
        log: vec![live, tomb],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &keys), "I3-remove"));
}

fn s613_summary(known: bool, copied: bool, before: bool) -> Summary {
    let keys = test_keys();
    let named = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid05"));
    let removed = "manuscript/CH1/scene5.md";
    let marker = Marker { dev: 2, n: 0 };
    let mut held = batch(80, 2);
    held.removes.push((
        removed.to_owned(),
        BTreeSet::from([marker]),
        Some("simid05".to_owned()),
        "f/oidk".to_owned(),
    ));
    if copied {
        held.copies
            .push((removed.to_owned(), BTreeSet::from([marker])));
    }
    held.entries.insert(
        "Manuscript/ch1/scene5.md".to_owned(),
        ("f/oidk".to_owned(), 7, "dddddddd".to_owned()),
    );
    if known {
        held.entries.insert(
            "manuscript/ch1/scene5-3.md".to_owned(),
            (named.clone(), 3, "eeeeeeee".to_owned()),
        );
    }
    let mut live = version(0, "f/oidk", "Manuscript/ch1/scene5.md");
    live.stamp_c = 1;
    live.stamp_d = "eeeeeeee".to_owned();
    let mut tomb = version(1, "f/oidk", "Manuscript/ch1/scene5.md");
    tomb.tomb = true;
    tomb.stamp_c = 7;
    tomb.stamp_d = "dddddddd".to_owned();
    tomb.base = Some((1, "eeeeeeee".to_owned()));
    tomb.op = 80;
    let mut later = version(2, &named, "manuscript/ch1/scene5-3.md");
    later.ident = Some("simid05".to_owned());
    later.op = if before { 79 } else { 80 };
    Summary {
        converged: true,
        batches: vec![held],
        log: vec![live, tomb, later],
        checkpoints: vec![BTreeSet::new(), BTreeSet::new(), BTreeSet::from([marker])],
        ..Default::default()
    }
}

#[test]
fn i3_remove_excuses_a_copied_file_with_an_unknown_ident_at_the_fold() {
    let summary = s613_summary(false, true, false);
    assert!(!names(&check(&summary, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_catches_a_fold_remove_of_a_known_ident() {
    let known = s613_summary(true, true, false);
    assert!(names(&check(&known, &test_keys()), "I3-remove"));
    let stored = s613_summary(false, true, true);
    assert!(names(&check(&stored, &test_keys()), "I3-remove"));
    let uncopied = s613_summary(false, false, false);
    assert!(names(&check(&uncopied, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_orders_a_same_op_store_by_its_clock() {
    let mut earlier = s613_summary(false, true, false);
    earlier.batches[0].at = 442_000;
    earlier.log[2].at = 381_000;
    assert!(names(&check(&earlier, &test_keys()), "I3-remove"));
    let mut later = s613_summary(false, true, false);
    later.batches[0].at = 381_000;
    later.log[2].at = 442_000;
    assert!(!names(&check(&later, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_catches_an_entryless_remove_citing_another_key_s_tomb() {
    let keys = test_keys();
    let proof = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid99"));
    let mut bad = batch(80, 1);
    bad.removes.push((
        "manuscript/ch1/scene0.md".to_owned(),
        BTreeSet::new(),
        Some("simid00".to_owned()),
        proof.clone(),
    ));
    bad.copies
        .push(("manuscript/ch1/scene0.md".to_owned(), BTreeSet::new()));
    let mut live = version(0, &proof, "manuscript/ch1/scene0.md");
    live.ident = Some("simid99".to_owned());
    let mut tomb = version(1, &proof, "manuscript/ch1/scene0.md");
    tomb.tomb = true;
    tomb.op = 51;
    let mut synced = version(2, "f/sync", "manuscript/ch1/scene9.md");
    synced.ident = Some("simid00".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        log: vec![live, tomb, synced],
        ..Default::default()
    };
    assert!(names(&check(&summary, &keys), "I3-remove"));
}

#[test]
fn i3_remove_catches_a_proof_key_entry_without_descent() {
    let keys = test_keys();
    let proof = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid00"));
    let mut bad = batch(60, 0);
    bad.removes.push((
        "manuscript/ch1/fromtpl5.md".to_owned(),
        BTreeSet::new(),
        Some("simid00".to_owned()),
        proof.clone(),
    ));
    bad.copies
        .push(("manuscript/ch1/fromtpl5.md".to_owned(), BTreeSet::new()));
    bad.entries.insert(
        "manuscript/ch1/scene0.md".to_owned(),
        (proof.clone(), 5, "ffffffff".to_owned()),
    );
    let mut live = version(0, &proof, "manuscript/ch1/scene0.md");
    live.stamp_c = 1;
    live.stamp_d = "eeeeeeee".to_owned();
    live.ident = Some("simid00".to_owned());
    let mut tomb = version(1, &proof, "manuscript/ch1/scene0.md");
    tomb.tomb = true;
    tomb.stamp_c = 7;
    tomb.stamp_d = "dddddddd".to_owned();
    tomb.base = Some((1, "eeeeeeee".to_owned()));
    tomb.op = 51;
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        log: vec![live, tomb],
        ..Default::default()
    };
    assert!(names(&check(&summary, &keys), "I3-remove"));
}

#[test]
fn i3_remove_catches_an_entry_remove_citing_another_key() {
    let mut bad = batch(7, 0);
    bad.removes.push((
        "manuscript/ch1/scene1.md".to_owned(),
        BTreeSet::new(),
        Some("simid01".to_owned()),
        "f/other".to_owned(),
    ));
    bad.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut first = version(0, "f/k", "manuscript/ch1/scene1.md");
    first.ident = Some("simid01".to_owned());
    let mut tomb = version(1, "f/k", "manuscript/ch1/scene1.md");
    tomb.tomb = true;
    tomb.stamp_c = 4;
    tomb.base = Some((1, "dddddddd".to_owned()));
    tomb.ident = Some("simid01".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        log: vec![first, tomb],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_excuses_a_mismatched_remove_on_its_proof_link() {
    let keys = test_keys();
    let proof = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid00"));
    let mut held = batch(80, 0);
    held.removes.push((
        "manuscript/ch1/scene0.md".to_owned(),
        BTreeSet::new(),
        Some("simid00".to_owned()),
        proof.clone(),
    ));
    held.entries.insert(
        "manuscript/ch1/scene0.md".to_owned(),
        ("f/stale".to_owned(), 19, "eeeeeeee".to_owned()),
    );
    let mut live = version(0, &proof, "manuscript/ch1/scene0.md");
    live.ident = Some("simid00".to_owned());
    let mut tomb = version(1, &proof, "manuscript/ch1/scene0.md");
    tomb.tomb = true;
    tomb.op = 78;
    tomb.ident = Some("simid00".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![held],
        log: vec![live, tomb],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &keys), "I3-remove"));
}

#[test]
fn i3_remove_excuses_a_mismatched_remove_with_descent() {
    let keys = test_keys();
    let proof = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid00"));
    let mut held = batch(80, 0);
    held.removes.push((
        "manuscript/ch1/scene0.md".to_owned(),
        BTreeSet::new(),
        Some("simid00".to_owned()),
        proof.clone(),
    ));
    held.entries.insert(
        "manuscript/ch1/scene0.md".to_owned(),
        ("f/stale".to_owned(), 19, "eeeeeeee".to_owned()),
    );
    held.entries.insert(
        "manuscript/chapters/scene0.md".to_owned(),
        (proof.clone(), 1, "eeeeeeee".to_owned()),
    );
    let mut live = version(0, &proof, "manuscript/ch1/scene0.md");
    live.stamp_c = 1;
    live.stamp_d = "eeeeeeee".to_owned();
    live.ident = Some("simid00".to_owned());
    let mut tomb = version(1, &proof, "manuscript/ch1/scene0.md");
    tomb.tomb = true;
    tomb.stamp_c = 7;
    tomb.stamp_d = "dddddddd".to_owned();
    tomb.base = Some((1, "eeeeeeee".to_owned()));
    tomb.op = 78;
    let summary = Summary {
        converged: true,
        batches: vec![held],
        log: vec![live, tomb],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &keys), "I3-remove"));
}

#[test]
fn i3_remove_catches_a_mismatched_remove_citing_no_tomb() {
    let keys = test_keys();
    let proof = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid00"));
    let mut held = batch(80, 0);
    held.removes.push((
        "manuscript/ch1/scene0.md".to_owned(),
        BTreeSet::new(),
        Some("simid00".to_owned()),
        proof.clone(),
    ));
    held.entries.insert(
        "manuscript/ch1/scene0.md".to_owned(),
        ("f/stale".to_owned(), 19, "eeeeeeee".to_owned()),
    );
    let mut live = version(0, &proof, "manuscript/ch1/scene0.md");
    live.ident = Some("simid00".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![held],
        log: vec![live],
        ..Default::default()
    };
    assert!(names(&check(&summary, &keys), "I3-remove"));
}

#[test]
fn i3_remove_excuses_a_copied_binder_file_it_never_synced() {
    let mut bad = batch(0, 0);
    bad.removes.push((
        "manuscript/_folder.yaml".to_owned(),
        BTreeSet::new(),
        Some("zzzzzzzz".to_owned()),
        "f/k".to_owned(),
    ));
    bad.copies
        .push(("manuscript/_folder.yaml".to_owned(), BTreeSet::new()));
    let mut live = version(0, "f/k", "manuscript/_folder.yaml");
    live.ident = Some("aaaaaaaa".to_owned());
    let mut tomb = version(1, "f/k", "manuscript/_folder.yaml");
    tomb.tomb = true;
    tomb.op = 0;
    tomb.ident = Some("aaaaaaaa".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        log: vec![live, tomb],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_excuses_a_respelling_citing_its_key_s_tomb() {
    let mut good = batch(7, 0);
    good.removes.push((
        "manuscript/CH1/scene1.md".to_owned(),
        BTreeSet::new(),
        Some("simid01".to_owned()),
        "f/k".to_owned(),
    ));
    good.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut first = version(0, "f/k", "manuscript/ch1/scene1.md");
    first.ident = Some("simid01".to_owned());
    let mut tomb = version(1, "f/k", "manuscript/ch1/scene1.md");
    tomb.tomb = true;
    tomb.stamp_c = 4;
    tomb.base = Some((1, "dddddddd".to_owned()));
    tomb.ident = Some("simid01".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![good],
        log: vec![first, tomb],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_catches_a_respelling_of_another_key() {
    let mut bad = batch(7, 0);
    bad.removes.push((
        "manuscript/CH1/scene1.md".to_owned(),
        BTreeSet::new(),
        Some("simid02".to_owned()),
        "f/k".to_owned(),
    ));
    bad.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut first = version(0, "f/k", "manuscript/ch1/scene1.md");
    first.ident = Some("simid01".to_owned());
    let mut tomb = version(1, "f/k", "manuscript/ch1/scene1.md");
    tomb.tomb = true;
    tomb.stamp_c = 4;
    tomb.base = Some((1, "dddddddd".to_owned()));
    tomb.ident = Some("simid01".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        log: vec![first, tomb],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_excuses_a_respelling_opaque_remove() {
    let keys = test_keys();
    let key = keys.key_of("manuscript/CH1/x.md", &crate::model::IdentOf::NoId);
    let mut good = batch(7, 0);
    good.removes.push((
        "manuscript/CH1/x.md".to_owned(),
        BTreeSet::new(),
        None,
        key.as_str().to_owned(),
    ));
    good.entries.insert(
        "manuscript/ch1/x.md".to_owned(),
        (key.as_str().to_owned(), 1, "dddddddd".to_owned()),
    );
    let first = version(0, key.as_str(), "manuscript/ch1/x.md");
    let mut tomb = version(1, key.as_str(), "manuscript/ch1/x.md");
    tomb.tomb = true;
    tomb.stamp_c = 4;
    tomb.base = Some((1, "dddddddd".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![good],
        log: vec![first, tomb],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &keys), "I3-remove"));
}

fn s720_summary(proof: &str, tombed: &str, copied: bool) -> Summary {
    let path = "Manuscript/ch1/scene5.md";
    let mut answer = batch(80, 2);
    answer.removes.push((
        path.to_owned(),
        BTreeSet::new(),
        Some("simid05".to_owned()),
        proof.to_owned(),
    ));
    if copied {
        answer.copies.push((path.to_owned(), BTreeSet::new()));
    }
    let mut live = version(0, tombed, path);
    live.stamp_c = 1;
    live.stamp_d = "eeeeeeee".to_owned();
    let mut tomb = version(1, tombed, path);
    tomb.tomb = true;
    tomb.stamp_c = 7;
    tomb.base = Some((1, "eeeeeeee".to_owned()));
    tomb.op = 60;
    let mut scene = version(
        2,
        &id_key("manuscript/ch1/scene5.md", "simid05"),
        "manuscript/ch1/scene5.md",
    );
    scene.ident = Some("simid05".to_owned());
    Summary {
        converged: true,
        batches: vec![answer],
        log: vec![live, tomb, scene],
        ..Default::default()
    }
}

fn s720_path_key() -> String {
    test_keys()
        .key_of("Manuscript/ch1/scene5.md", &crate::model::IdentOf::Out)
        .as_str()
        .to_owned()
}

#[test]
fn i3_remove_excuses_an_out_of_scope_first_sync_remove_on_its_path_key() {
    let key = s720_path_key();
    let summary = s720_summary(&key, &key, true);
    assert!(!names(&check(&summary, &test_keys()), "I3-remove"));
}

#[test]
fn i3_remove_catches_an_out_of_scope_remove_citing_its_id_line_s_key() {
    let scene = id_key("manuscript/ch1/scene5.md", "simid05");
    let wrong = s720_summary(&scene, &scene, true);
    assert!(
        names(&check(&wrong, &test_keys()), "I3-remove"),
        "citing the id line's key"
    );
    let key = s720_path_key();
    let uncopied = s720_summary(&key, &key, false);
    assert!(
        names(&check(&uncopied, &test_keys()), "I3-remove"),
        "no copy"
    );
    let untombed = s720_summary(&key, "f/other", true);
    assert!(
        names(&check(&untombed, &test_keys()), "I3-remove"),
        "no tomb of the path key"
    );
}
