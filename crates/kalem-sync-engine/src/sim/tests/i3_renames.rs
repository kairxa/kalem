use super::*;

#[test]
fn i3_rename_catches_a_rename_to_nowhere() {
    let mut bad = batch(0, 0);
    bad.renames
        .push(("a.md".to_owned(), "nowhere/b.md".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

fn s698_summary() -> Summary {
    let from = "manuscript/ch1/pool.md";
    let to = "manuscript/ch2/ch1/pool.md";
    let mut moved = batch(33, 1);
    moved.renames.push((from.to_owned(), to.to_owned()));
    moved.entries.insert(
        from.to_owned(),
        ("f/tomb".to_owned(), 70, "devaaaab".to_owned()),
    );
    moved.keys_at.insert(
        from.to_owned(),
        BTreeSet::from(["f/tomb".to_owned(), "f/live".to_owned()]),
    );
    moved.entries.insert(
        "manuscript/other/q.md".to_owned(),
        ("f/live".to_owned(), 89, "devaaaab".to_owned()),
    );
    moved
        .stamps
        .insert("f/live".to_owned(), (89, "devaaaab".to_owned()));
    moved.sources.insert(
        from.to_owned(),
        (B3::of(b"pool"), Some("s1pool11".to_owned())),
    );
    let mut tomb = version(0, "f/tomb", from);
    tomb.op = 16;
    tomb.dev = 1;
    tomb.tomb = true;
    tomb.stamp_c = 70;
    tomb.stamp_d = "devaaaab".to_owned();
    let mut own = version(1, "f/live", from);
    own.op = 20;
    own.dev = 1;
    own.stamp_c = 89;
    own.stamp_d = "devaaaab".to_owned();
    let mut remote = version(2, "f/live", to);
    remote.op = 33;
    remote.dev = 0;
    remote.stamp_c = 96;
    remote.stamp_d = "devaaaaa".to_owned();
    remote.ident = Some("s1pool11".to_owned());
    Summary {
        converged: true,
        batches: vec![moved],
        log: vec![tomb, own, remote],
        ..Default::default()
    }
}

#[test]
fn i3_rename_excuses_a_shadowed_live_key_applying_a_remote_move() {
    assert!(!names(&check(&s698_summary(), &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_shadowed_live_key_with_an_older_move() {
    let mut summary = s698_summary();
    summary.log[2].op = 32;
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_shadowed_live_key_with_an_own_move() {
    let mut summary = s698_summary();
    summary.log[2].dev = 1;
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_relive_shaped_rename_with_no_live_key() {
    let mut summary = s698_summary();
    summary.batches[0].keys_at.insert(
        "manuscript/ch1/pool.md".to_owned(),
        BTreeSet::from(["f/tomb".to_owned()]),
    );
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_defers_to_a_tried_stamp_over_the_shadow() {
    let mut summary = s698_summary();
    summary.batches[0].entries.insert(
        "manuscript/other/q.md".to_owned(),
        ("f/live".to_owned(), 96, "devaaaaa".to_owned()),
    );
    let mut wrote = act(30, 1, "manuscript/ch1/pool.md");
    wrote.key = Some("f/live".to_owned());
    summary.acts.push(wrote);
    summary.collision_first = vec![
        BTreeMap::new(),
        BTreeMap::from([(
            crate::crypto::unicode::fold_path("manuscript/ch2/ch1/pool.md"),
            0,
        )]),
    ];
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_shadowed_live_key_with_an_unrelated_source() {
    let from = "manuscript/ch1/pool.md";
    let to = "manuscript/ch2/ch1/pool.md";
    let mut moved = batch(33, 1);
    moved.renames.push((from.to_owned(), to.to_owned()));
    moved
        .keys_at
        .insert(from.to_owned(), BTreeSet::from(["f/live".to_owned()]));
    moved.sources.insert(
        from.to_owned(),
        (B3::of(b"other"), Some("s1other1".to_owned())),
    );
    let mut remote = version(2, "f/live", to);
    remote.op = 33;
    remote.dev = 0;
    remote.stamp_c = 96;
    remote.stamp_d = "devaaaaa".to_owned();
    remote.ident = Some("s1pool11".to_owned());
    remote.blake3 = Some(B3::of(b"pool"));
    let summary = Summary {
        converged: true,
        batches: vec![moved],
        log: vec![remote],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_shadowed_live_key_matching_r_under_grace() {
    let mut summary = s698_summary();
    summary.batches[0].entries.insert(
        "manuscript/other/q.md".to_owned(),
        ("f/live".to_owned(), 96, "devaaaaa".to_owned()),
    );
    summary.batches[0]
        .stamps
        .insert("f/live".to_owned(), (96, "devaaaaa".to_owned()));
    summary.collision_first = vec![
        BTreeMap::new(),
        BTreeMap::from([(
            crate::crypto::unicode::fold_path("manuscript/ch2/ch1/pool.md"),
            0,
        )]),
    ];
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_layout_placement_lost_to_a_race() {
    let mut placed = batch(80, 1);
    placed.renames.push((
        "manuscript/ch1/scene4.md".to_owned(),
        "manuscript/CH1/scene4.md".to_owned(),
    ));
    placed.entries.insert(
        "manuscript/ch1/scene4.md".to_owned(),
        ("f/k".to_owned(), 6, "dddddddd".to_owned()),
    );
    let mut moved_on = batch(80, 1);
    moved_on.at = 1;
    moved_on.renames.push((
        "manuscript/CH1/scene4.md".to_owned(),
        "manuscript/ch2/moved2.md".to_owned(),
    ));
    moved_on.entries.insert(
        "manuscript/ch2/moved2.md".to_owned(),
        ("f/k".to_owned(), 77, "dddddddd".to_owned()),
    );
    let mut raced = put(1, 80, "f/k", "manuscript/CH1/scene4.md");
    raced.stored = false;
    raced.lost = false;
    raced.base = Some((6, "dddddddd".to_owned()));
    let mut seen = version(37, "f/k", "manuscript/ch1/scene4.md");
    seen.op = 37;
    seen.stamp_c = 6;
    let mut won = version(80, "f/k", "manuscript/ch2/moved2.md");
    won.op = 80;
    won.stamp_c = 77;
    won.base = Some((6, "dddddddd".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![placed, moved_on],
        puts: vec![raced],
        log: vec![seen, won],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_race_loss_with_no_adopt() {
    let mut placed = batch(80, 1);
    placed.renames.push((
        "manuscript/ch1/scene4.md".to_owned(),
        "manuscript/CH1/scene4.md".to_owned(),
    ));
    placed.entries.insert(
        "manuscript/ch1/scene4.md".to_owned(),
        ("f/k".to_owned(), 6, "dddddddd".to_owned()),
    );
    let mut moved_on = batch(80, 1);
    moved_on.at = 1;
    moved_on.renames.push((
        "manuscript/CH1/scene4.md".to_owned(),
        "manuscript/ch2/moved2.md".to_owned(),
    ));
    moved_on.entries.insert(
        "manuscript/ch1/scene4.md".to_owned(),
        ("f/k".to_owned(), 6, "dddddddd".to_owned()),
    );
    let mut raced = put(1, 80, "f/k", "manuscript/CH1/scene4.md");
    raced.stored = false;
    raced.lost = false;
    raced.base = Some((6, "dddddddd".to_owned()));
    let mut seen = version(37, "f/k", "manuscript/ch1/scene4.md");
    seen.op = 37;
    seen.stamp_c = 6;
    let summary = Summary {
        converged: true,
        batches: vec![placed, moved_on],
        puts: vec![raced],
        log: vec![seen],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_move_on_with_no_race() {
    let mut placed = batch(80, 1);
    placed.renames.push((
        "manuscript/ch1/scene4.md".to_owned(),
        "manuscript/CH1/scene4.md".to_owned(),
    ));
    placed.entries.insert(
        "manuscript/ch1/scene4.md".to_owned(),
        ("f/k".to_owned(), 6, "dddddddd".to_owned()),
    );
    let mut moved_on = batch(80, 1);
    moved_on.at = 1;
    moved_on.renames.push((
        "manuscript/CH1/scene4.md".to_owned(),
        "manuscript/ch2/moved2.md".to_owned(),
    ));
    moved_on.entries.insert(
        "manuscript/ch2/moved2.md".to_owned(),
        ("f/k".to_owned(), 77, "dddddddd".to_owned()),
    );
    let mut seen = version(37, "f/k", "manuscript/ch1/scene4.md");
    seen.op = 37;
    seen.stamp_c = 6;
    let mut won = version(80, "f/k", "manuscript/ch2/moved2.md");
    won.op = 80;
    won.stamp_c = 77;
    won.base = Some((6, "dddddddd".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![placed, moved_on],
        log: vec![seen, won],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_race_loss_with_no_move_on() {
    let mut placed = batch(80, 1);
    placed.renames.push((
        "manuscript/ch1/scene4.md".to_owned(),
        "manuscript/CH1/scene4.md".to_owned(),
    ));
    placed.entries.insert(
        "manuscript/ch1/scene4.md".to_owned(),
        ("f/k".to_owned(), 6, "dddddddd".to_owned()),
    );
    let mut stayed = batch(80, 1);
    stayed.entries.insert(
        "manuscript/CH1/scene4.md".to_owned(),
        ("f/k".to_owned(), 77, "dddddddd".to_owned()),
    );
    let mut raced = put(1, 80, "f/k", "manuscript/CH1/scene4.md");
    raced.stored = false;
    raced.lost = false;
    raced.base = Some((6, "dddddddd".to_owned()));
    let mut seen = version(37, "f/k", "manuscript/ch1/scene4.md");
    seen.op = 37;
    seen.stamp_c = 6;
    let mut won = version(80, "f/k", "manuscript/ch2/moved2.md");
    won.op = 80;
    won.stamp_c = 77;
    won.base = Some((6, "dddddddd".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![placed, stayed],
        puts: vec![raced],
        log: vec![seen, won],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_respelling_to_the_batch_time_path() {
    let mut good = batch(7, 0);
    good.renames.push((
        "manuscript/CH1/scene1.md".to_owned(),
        "manuscript/ch1/scene1.md".to_owned(),
    ));
    good.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    );
    let first = version(0, "f/k", "manuscript/ch1/scene1.md");
    let mut second = version(1, "f/k", "manuscript/ch2/moved0.md");
    second.op = 7;
    second.base = Some((4, "dddddddd".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![good],
        log: vec![first, second],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_move_the_remote_never_made() {
    let mut bad = batch(4, 1);
    bad.renames.push((
        "manuscript/ch1/scene3.md".to_owned(),
        "trash/scene3.md".to_owned(),
    ));
    let mut moved = act(2, 0, "trash/scene3.md");
    moved.from = Some("manuscript/ch1/scene3.md".to_owned());
    moved.key = Some("f/k".to_owned());
    moved.renamed = true;
    let only = version(0, "f/k", "manuscript/ch1/scene3.md");
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        acts: vec![moved],
        log: vec![only],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

fn s27_summary() -> Summary {
    let to = "manuscript/ch1/a.md";
    let old_path = "manuscript/ch2/a.md";
    let old = version(0, "f/k", old_path);
    let newer = version(1, "f/k", to);
    let mut followed = batch(7, 0);
    followed
        .renames
        .push(("manuscript/CH1/a.md".to_owned(), to.to_owned()));
    followed.entries.insert(
        old_path.to_owned(),
        (old.key.clone(), old.stamp_c, old.stamp_d.clone()),
    );
    Summary {
        converged: true,
        batches: vec![followed],
        log: vec![old, newer],
        ..Default::default()
    }
}

#[test]
fn i3_rename_excuses_a_respelling_onto_r_s_newer_path() {
    assert!(!names(&check(&s27_summary(), &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_respelling_when_the_entry_matches_r() {
    let mut summary = s27_summary();
    let latest = &summary.log[1];
    let entry = summary.batches[0].entries.values_mut().next().unwrap();
    entry.1 = latest.stamp_c;
    entry.2.clone_from(&latest.stamp_d);
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_respelling_to_a_newer_path_without_an_entry() {
    let mut bad = batch(7, 0);
    bad.renames.push((
        "manuscript/CH1/a.md".to_owned(),
        "manuscript/ch1/a.md".to_owned(),
    ));
    let mut moved = version(1, "f/k", "manuscript/ch1/a.md");
    moved.op = 7;
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        log: vec![moved],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_dodge_chain_to_r_s_path() {
    let a = "manuscript/ch2/moved1.md".to_owned();
    let b = "manuscript/ch2/moved1-2.md".to_owned();
    let c = "research/rmoved4.markdown".to_owned();
    let mut first = batch(5, 0);
    first.at = 62_200;
    first.renames.push((a.clone(), b.clone()));
    let mut second = batch(8, 0);
    second.at = 218_000;
    second.renames.push((b.clone(), c.clone()));
    let mut moved = act(4, 0, &a);
    moved.from = Some("manuscript/ch1/scene0.md".to_owned());
    moved.key = Some("f/k".to_owned());
    moved.kalem = false;
    let mut tenant = version(3, "f/t", &a);
    tenant.dev = 1;
    let created = version(3, "f/k", "manuscript/ch1/scene0.md");
    let mut landed = version(7, "f/k", &c);
    landed.dev = 1;
    landed.base = Some((4, "dddddddd".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![first, second],
        acts: vec![moved],
        log: vec![tenant, created, landed],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_dodge_chain_through_a_respelled_link() {
    let a = "manuscript/ch2/moved1.md".to_owned();
    let b = "manuscript/ch2/moved1-2.md".to_owned();
    let c = "research/rmoved4.markdown".to_owned();
    let mut first = batch(5, 0);
    first.at = 62_200;
    first
        .renames
        .push(("manuscript/CH2/MOVED1.md".to_owned(), b.clone()));
    let mut second = batch(8, 0);
    second.at = 218_000;
    second
        .renames
        .push(("manuscript/CH2/MOVED1-2.md".to_owned(), c.clone()));
    second
        .copies
        .push(("manuscript/CH2/MOVED1-2.md".to_owned(), BTreeSet::new()));
    second.writes.push((c.clone(), B3::of(b"winner\n"), None));
    let mut moved = act(4, 0, &a);
    moved.from = Some("manuscript/ch1/scene0.md".to_owned());
    moved.key = Some("f/k".to_owned());
    moved.kalem = false;
    let mut tenant = version(3, "f/t", &a);
    tenant.dev = 1;
    let created = version(3, "f/k", "manuscript/ch1/scene0.md");
    let mut landed = version(7, "f/k", &c);
    landed.dev = 1;
    landed.base = Some((4, "dddddddd".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![first, second],
        acts: vec![moved],
        log: vec![tenant, created, landed],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_respelled_chain_with_no_tenant() {
    let a = "manuscript/ch2/moved1.md".to_owned();
    let b = "manuscript/ch2/moved1-2.md".to_owned();
    let c = "research/rmoved4.markdown".to_owned();
    let mut first = batch(5, 0);
    first.at = 62_200;
    first
        .renames
        .push(("manuscript/CH2/MOVED1.md".to_owned(), b.clone()));
    let mut second = batch(8, 0);
    second.at = 218_000;
    second
        .renames
        .push(("manuscript/CH2/MOVED1-2.md".to_owned(), c.clone()));
    second
        .copies
        .push(("manuscript/CH2/MOVED1-2.md".to_owned(), BTreeSet::new()));
    second.writes.push((c.clone(), B3::of(b"winner\n"), None));
    let mut moved = act(4, 0, &a);
    moved.from = Some("manuscript/ch1/scene0.md".to_owned());
    moved.key = Some("f/k".to_owned());
    moved.kalem = false;
    let created = version(3, "f/k", "manuscript/ch1/scene0.md");
    let mut landed = version(7, "f/k", &c);
    landed.dev = 1;
    landed.base = Some((4, "dddddddd".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![first, second],
        acts: vec![moved],
        log: vec![created, landed],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_seeded_file_s_first_join() {
    let from = "manuscript/CH1/scene5.md".to_owned();
    let to = "manuscript/ch1/scene5.md".to_owned();
    let mut first = batch(0, 0);
    first.renames.push((from.clone(), to.clone()));
    first.writes.push((to.clone(), B3::of(b"r-bytes"), None));
    let mut r = version(68, "f/k", &to);
    r.op = 0;
    r.ident = Some("simid05".to_owned());
    r.blake3 = Some(B3::of(b"r-bytes"));
    let summary = Summary {
        converged: true,
        batches: vec![first],
        log: vec![r],
        ident_snaps: vec![vec![
            BTreeMap::from([(from, "simid05".to_owned())]),
            BTreeMap::new(),
            BTreeMap::new(),
        ]],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_join_of_the_wrong_file() {
    let from = "manuscript/CH1/scene5.md".to_owned();
    let to = "manuscript/ch1/scene5.md".to_owned();
    let mut first = batch(0, 0);
    first.renames.push((from.clone(), to.clone()));
    first.writes.push((to.clone(), B3::of(b"r-bytes"), None));
    let mut r = version(68, "f/k", &to);
    r.op = 0;
    r.ident = Some("simid05".to_owned());
    r.blake3 = Some(B3::of(b"r-bytes"));
    let summary = Summary {
        converged: true,
        batches: vec![first],
        log: vec![r],
        ident_snaps: vec![vec![
            BTreeMap::from([(from, "simid99".to_owned())]),
            BTreeMap::new(),
            BTreeMap::new(),
        ]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_vacate_onto_a_race_free_target() {
    let from = "manuscript/CH1/scene3.md".to_owned();
    let to = "manuscript/CH1/scene3-2.md".to_owned();
    let mut first = batch(80, 2);
    first.at = 244_500;
    first.renames.push((from, to.clone()));
    let mut racer = version(86, "f/k", &to);
    racer.dev = 1;
    racer.op = 80;
    let mut claim = put(2, 80, "f/k", &to);
    claim.stored = true;
    let summary = Summary {
        converged: true,
        batches: vec![first],
        log: vec![racer],
        puts: vec![claim],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_vacate_onto_a_seen_target() {
    let from = "manuscript/CH1/scene3.md".to_owned();
    let to = "manuscript/CH1/scene3-2.md".to_owned();
    let mut first = batch(80, 2);
    first.at = 244_500;
    first.renames.push((from, to.clone()));
    let mut held = version(40, "f/r", &to);
    held.dev = 1;
    held.op = 79;
    let mut claim = put(2, 80, "f/k", &to);
    claim.stored = true;
    let summary = Summary {
        converged: true,
        batches: vec![first],
        log: vec![held],
        puts: vec![claim],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_dodge_into_a_re_id_s_first_claim() {
    let a = "manuscript/ch1/scene2.md".to_owned();
    let b = "manuscript/ch1/scene2-2.md".to_owned();
    let c = "manuscript/ch1/scene2-2-2.md".to_owned();
    let mut first = batch(57, 0);
    first.at = 221_000;
    first.renames.push((a.clone(), b.clone()));
    first
        .entries
        .insert(a.clone(), ("f/wcgz".to_owned(), 2, "rvzwznjh".to_owned()));
    let mut second = batch(58, 0);
    second.at = 232_000;
    second.renames.push((b.clone(), c.clone()));
    let mut old = version(2, "f/wcgz", &a);
    old.op = 3;
    let mut tenant = version(67, "f/mk4m", &a);
    tenant.dev = 1;
    tenant.op = 38;
    let mut claim = put(0, 59, "f/fresh", &c);
    claim.stored = true;
    let summary = Summary {
        converged: true,
        batches: vec![first, second],
        log: vec![old, tenant],
        puts: vec![claim],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_dodge_into_an_established_key() {
    let a = "manuscript/ch1/scene2.md".to_owned();
    let b = "manuscript/ch1/scene2-2.md".to_owned();
    let c = "manuscript/ch1/scene2-2-2.md".to_owned();
    let mut first = batch(57, 0);
    first.at = 221_000;
    first.renames.push((a.clone(), b.clone()));
    first
        .entries
        .insert(a.clone(), ("f/wcgz".to_owned(), 2, "rvzwznjh".to_owned()));
    let mut second = batch(58, 0);
    second.at = 232_000;
    second.renames.push((b.clone(), c.clone()));
    let mut old = version(2, "f/wcgz", &a);
    old.op = 3;
    let mut tenant = version(67, "f/mk4m", &a);
    tenant.dev = 1;
    tenant.op = 38;
    let mut prior = version(9, "f/fresh", "research/rmoved4.markdown");
    prior.dev = 1;
    prior.op = 50;
    let mut claim = put(0, 59, "f/fresh", &c);
    claim.stored = true;
    let summary = Summary {
        converged: true,
        batches: vec![first, second],
        log: vec![old, tenant, prior],
        puts: vec![claim],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_first_claim_at_the_dodge_fold() {
    let from = "manuscript/ch1/scene3.md".to_owned();
    let to = "manuscript/ch1/scene3-2.md".to_owned();
    let claimed = "manuscript/CH1/scene3-2.md".to_owned();
    let mut first = batch(52, 2);
    first.at = 315_100;
    first.renames.push((from.clone(), to));
    first.entries.insert(
        from.clone(),
        ("f/oylv".to_owned(), 4, "ukvdj4vh".to_owned()),
    );
    let mut old = version(4, "f/oylv", &from);
    old.op = 8;
    let mut claim = put(2, 80, "f/k2", &claimed);
    claim.stored = true;
    claim.ident = Some("sqx9xr1b".to_owned());
    let mut snaps: Vec<Vec<BTreeMap<String, String>>> =
        vec![vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()]; 53];
    snaps[52][2].insert(from, "sqx9xr1b".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![first],
        log: vec![old],
        puts: vec![claim],
        ident_snaps: snaps,
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_first_claim_for_another_file() {
    let from = "manuscript/ch1/scene3.md".to_owned();
    let to = "manuscript/ch1/scene3-2.md".to_owned();
    let claimed = "manuscript/CH1/scene3-2.md".to_owned();
    let mut first = batch(52, 2);
    first.at = 315_100;
    first.renames.push((from.clone(), to));
    first.entries.insert(
        from.clone(),
        ("f/oylv".to_owned(), 4, "ukvdj4vh".to_owned()),
    );
    let mut old = version(4, "f/oylv", &from);
    old.op = 8;
    old.ident = Some("simid03".to_owned());
    let mut claim = put(2, 80, "f/k2", &claimed);
    claim.stored = true;
    claim.ident = Some("sqx9xr1b".to_owned());
    let mut snaps: Vec<Vec<BTreeMap<String, String>>> =
        vec![vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()]; 53];
    snaps[52][2].insert(from, "simid03".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![first],
        log: vec![old],
        puts: vec![claim],
        ident_snaps: snaps,
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_412_revert_to_the_stale_entry_spelling() {
    let from = "trash/scene2.md".to_owned();
    let to = "manuscript/ch1/scene2.md".to_owned();
    let r_path = "manuscript/CH1/scene2.md".to_owned();
    let mut first = batch(66, 2);
    first.at = 400_100;
    first.renames.push((from, to.clone()));
    first
        .entries
        .insert(to.clone(), ("f/y242".to_owned(), 2, "dddddddd".to_owned()));
    let mut old = version(2, "f/y242", &to);
    old.op = 3;
    let mut newer = version(68, "f/y242", &r_path);
    newer.dev = 1;
    newer.op = 42;
    let rejected = put(2, 66, "f/y242", "trash/scene2.md");
    let summary = Summary {
        converged: true,
        batches: vec![first],
        log: vec![old, newer],
        puts: vec![rejected],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_revert_with_no_rejected_push() {
    let from = "trash/scene2.md".to_owned();
    let to = "manuscript/ch1/scene2.md".to_owned();
    let r_path = "manuscript/CH1/scene2.md".to_owned();
    let mut first = batch(66, 2);
    first.at = 400_100;
    first.renames.push((from, to.clone()));
    first
        .entries
        .insert(to.clone(), ("f/y242".to_owned(), 2, "dddddddd".to_owned()));
    let mut old = version(2, "f/y242", &to);
    old.op = 3;
    let mut newer = version(68, "f/y242", &r_path);
    newer.dev = 1;
    newer.op = 42;
    let summary = Summary {
        converged: true,
        batches: vec![first],
        log: vec![old, newer],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_revert_to_a_current_entry_spelling() {
    let from = "trash/scene2.md".to_owned();
    let to = "manuscript/ch1/scene2.md".to_owned();
    let r_path = "manuscript/CH1/scene2.md".to_owned();
    let mut first = batch(66, 2);
    first.at = 400_100;
    first.renames.push((from, to.clone()));
    first
        .entries
        .insert(to.clone(), ("f/y242".to_owned(), 69, "dddddddd".to_owned()));
    let mut old = version(2, "f/y242", &to);
    old.op = 3;
    let mut newer = version(68, "f/y242", &r_path);
    newer.dev = 1;
    newer.op = 42;
    newer.stamp_d = "dddddddd".to_owned();
    let rejected = put(2, 66, "f/y242", "trash/scene2.md");
    let summary = Summary {
        converged: true,
        batches: vec![first],
        log: vec![old, newer],
        puts: vec![rejected],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_blind_dodge_onto_a_same_op_claim() {
    let a = "manuscript/ch1/scene5.md".to_owned();
    let b = "manuscript/CH1/scene5-2.md".to_owned();
    let b_src = "manuscript/ch1/scene5-2.md".to_owned();
    let c = "manuscript/CH1/scene5-2-2.md".to_owned();
    let mut first = batch(80, 0);
    first.at = 203_500;
    first.renames.push((a.clone(), b.clone()));
    let mut second = batch(80, 0);
    second.at = 264_500;
    second.renames.push((b_src.clone(), c.clone()));
    let mut racer = version(10, "f/r", &b);
    racer.dev = 1;
    racer.op = 80;
    let mut landing = put(0, 80, "f/k", &c);
    landing.stored = true;
    let summary = Summary {
        converged: true,
        batches: vec![first, second],
        log: vec![racer],
        puts: vec![landing],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_dodge_onto_an_earlier_claim() {
    let a = "manuscript/ch1/scene5.md".to_owned();
    let b = "manuscript/CH1/scene5-2.md".to_owned();
    let b_src = "manuscript/ch1/scene5-2.md".to_owned();
    let c = "manuscript/CH1/scene5-2-2.md".to_owned();
    let mut first = batch(80, 0);
    first.at = 203_500;
    first.renames.push((a.clone(), b.clone()));
    let mut second = batch(80, 0);
    second.at = 264_500;
    second.renames.push((b_src.clone(), c.clone()));
    let mut held = version(10, "f/r", &b);
    held.dev = 1;
    held.op = 79;
    let mut landing = put(0, 80, "f/k", &c);
    landing.stored = true;
    let summary = Summary {
        converged: true,
        batches: vec![first, second],
        log: vec![held],
        puts: vec![landing],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_blind_chain_landed_onward_by_another_push() {
    let a = "manuscript/ch1/scene0.md".to_owned();
    let b = "manuscript/ch1/scene0-2.md".to_owned();
    let c = "manuscript/ch1/scene0-2-2.md".to_owned();
    let mut first = batch(80, 1);
    first.at = 262_700;
    first.renames.push((a.clone(), b.clone()));
    let mut second = batch(80, 1);
    second.at = 506_700;
    second.renames.push((b.clone(), c.clone()));
    second.copies.push((b.clone(), BTreeSet::new()));
    second.writes.push((c.clone(), B3::of(b"winner\n"), None));
    let mut racer = version(10, "f/r", &b);
    racer.dev = 2;
    racer.op = 80;
    let mut target = version(11, "f/k", &b);
    target.dev = 1;
    target.op = 80;
    target.stamp_c = 25;
    let mut onward = version(12, "f/k", &c);
    onward.dev = 0;
    onward.op = 80;
    onward.stamp_c = 28;
    let mut pushed = put(1, 80, "f/k", &b);
    pushed.stored = true;
    pushed.stamp_c = 25;
    pushed.stamp_d = "dddddddd".to_owned();
    target.stamp_d = "dddddddd".to_owned();
    onward.stamp_d = "dddddddd".to_owned();
    let summary = Summary {
        converged: true,
        batches: vec![first, second],
        log: vec![racer, target, onward],
        puts: vec![pushed],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_blind_chain_whose_key_missed_onward() {
    let a = "manuscript/ch1/scene0.md".to_owned();
    let b = "manuscript/ch1/scene0-2.md".to_owned();
    let c = "manuscript/ch1/scene0-2-2.md".to_owned();
    let mut first = batch(80, 1);
    first.at = 262_700;
    first.renames.push((a.clone(), b.clone()));
    let mut second = batch(80, 1);
    second.at = 506_700;
    second.renames.push((b.clone(), c.clone()));
    second.copies.push((b.clone(), BTreeSet::new()));
    second.writes.push((c.clone(), B3::of(b"winner\n"), None));
    let mut racer = version(10, "f/r", &b);
    racer.dev = 2;
    racer.op = 80;
    let mut target = version(11, "f/k", &b);
    target.dev = 1;
    target.op = 80;
    target.stamp_c = 25;
    let mut onward = version(12, "f/j", &c);
    onward.dev = 0;
    onward.op = 80;
    onward.stamp_c = 28;
    let mut pushed = put(1, 80, "f/k", &b);
    pushed.stored = true;
    pushed.stamp_c = 25;
    pushed.stamp_d = "dddddddd".to_owned();
    target.stamp_d = "dddddddd".to_owned();
    onward.stamp_d = "dddddddd".to_owned();
    let summary = Summary {
        converged: true,
        batches: vec![first, second],
        log: vec![racer, target, onward],
        puts: vec![pushed],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_blind_dodge_with_entries_showing_it() {
    let a = "manuscript/ch1/scene5.md".to_owned();
    let b = "manuscript/CH1/scene5-2.md".to_owned();
    let b_src = "manuscript/ch1/scene5-2.md".to_owned();
    let c = "manuscript/CH1/scene5-2-2.md".to_owned();
    let mut first = batch(80, 0);
    first.at = 203_500;
    first.renames.push((a.clone(), b.clone()));
    first
        .entries
        .insert(b.clone(), ("f/r".to_owned(), 11, "dddddddd".to_owned()));
    let mut second = batch(80, 0);
    second.at = 264_500;
    second.renames.push((b_src.clone(), c.clone()));
    let mut racer = version(10, "f/r", &b);
    racer.dev = 1;
    racer.op = 80;
    let mut landing = put(0, 80, "f/k", &c);
    landing.stored = true;
    let summary = Summary {
        converged: true,
        batches: vec![first, second],
        log: vec![racer],
        puts: vec![landing],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_same_op_respelling_follow() {
    let mut early = version(0, "f/k", "manuscript/ch1/scene1.md");
    early.dev = 1;
    early.op = 3;
    let mut mid = version(1, "f/k", "manuscript/CH1/scene1.md");
    mid.dev = 1;
    mid.op = 80;
    let mut late = version(2, "f/k", "manuscript/ch1/scene1.md");
    late.dev = 1;
    late.op = 80;
    let mut follow = batch(80, 2);
    follow.at = 974_500;
    follow.renames.push((
        "manuscript/ch1/scene1.md".to_owned(),
        "manuscript/CH1/scene1.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        batches: vec![follow],
        log: vec![early, mid, late],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_follow_superseded_same_op() {
    let mut early = version(0, "f/k", "manuscript/ch1/scene1.md");
    early.dev = 1;
    early.op = 3;
    let mut mid = version(1, "f/k", "manuscript/CH1/scene1.md");
    mid.dev = 1;
    mid.op = 79;
    let mut late = version(2, "f/k", "manuscript/ch1/scene1.md");
    late.dev = 1;
    late.op = 80;
    let mut follow = batch(80, 2);
    follow.at = 974_500;
    follow.renames.push((
        "manuscript/ch1/scene1.md".to_owned(),
        "manuscript/CH1/scene1.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        batches: vec![follow],
        log: vec![early, mid, late],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_respelling_superseded_before_this_op() {
    let mut early = version(0, "f/k", "manuscript/ch1/scene1.md");
    early.dev = 1;
    early.op = 3;
    let mut mid = version(1, "f/k", "manuscript/CH1/scene1.md");
    mid.dev = 1;
    mid.op = 79;
    let mut late = version(2, "f/k", "manuscript/ch1/scene1.md");
    late.dev = 1;
    late.op = 79;
    let mut follow = batch(80, 2);
    follow.at = 974_500;
    follow.renames.push((
        "manuscript/ch1/scene1.md".to_owned(),
        "manuscript/CH1/scene1.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        batches: vec![follow],
        log: vec![early, mid, late],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_cross_fold_follow_of_r_current_then() {
    let mut at_r = version(0, "f/k", "manuscript/CH1/scene3.md");
    at_r.dev = 1;
    at_r.op = 71;
    let mut back = version(1, "f/k", "manuscript/ch1/scene3.md");
    back.dev = 1;
    back.op = 80;
    let mut follow = batch(80, 2);
    follow.at = 280_200;
    follow.renames.push((
        "trash/scene3.md".to_owned(),
        "manuscript/CH1/scene3.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        batches: vec![follow],
        log: vec![at_r, back],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_follow_of_r_current_then_trash_superseded() {
    let mut at_r = version(0, "f/k", "manuscript/ch1/scene0.md");
    at_r.dev = 0;
    at_r.op = 3;
    let mut trashed = version(1, "f/k", "trash/scene0.md");
    trashed.dev = 0;
    trashed.op = 80;
    let mut follow = batch(80, 1);
    follow.at = 974_500;
    follow.renames.push((
        "manuscript/CH1/scene0.md".to_owned(),
        "manuscript/ch1/scene0.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        batches: vec![follow],
        log: vec![at_r, trashed],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_dodge_with_nowhere_to_land() {
    let a = "manuscript/ch2/moved1.md".to_owned();
    let b = "manuscript/ch2/moved1-2.md".to_owned();
    let mut first = batch(5, 0);
    first.at = 62_200;
    first.renames.push((a.clone(), b.clone()));
    let mut moved = act(4, 0, &a);
    moved.from = Some("manuscript/ch1/scene0.md".to_owned());
    moved.key = Some("f/k".to_owned());
    moved.kalem = false;
    let mut tenant = version(3, "f/t", &a);
    tenant.dev = 1;
    let created = version(3, "f/k", "manuscript/ch1/scene0.md");
    let summary = Summary {
        converged: true,
        batches: vec![first],
        acts: vec![moved],
        log: vec![tenant, created],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_an_ungrounded_follow_to_r_s_path() {
    let b = "manuscript/ch2/moved1-2.md".to_owned();
    let c = "research/rmoved4.markdown".to_owned();
    let mut second = batch(8, 0);
    second.at = 218_000;
    second.renames.push((b.clone(), c.clone()));
    let created = version(3, "f/k", "manuscript/ch1/scene0.md");
    let mut landed = version(7, "f/k", &c);
    landed.dev = 1;
    landed.base = Some((4, "dddddddd".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![second],
        log: vec![created, landed],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_folder_stale_act_off_r_s_path() {
    let mut bad = batch(7, 0);
    bad.renames.push((
        "manuscript/CH1/a.md".to_owned(),
        "manuscript/ch1/a.md".to_owned(),
    ));
    let mut wrote = act(2, 0, "manuscript/ch1/a.md");
    wrote.key = Some("f/k".to_owned());
    wrote.added.insert(Marker { dev: 0, n: 0 });
    let mut folder = act(3, 0, "manuscript/CH1");
    folder.from = Some("manuscript/ch1".to_owned());
    folder.renamed = true;
    folder.folder = true;
    let mut elsewhere = version(1, "f/k", "manuscript/ch1/b.md");
    elsewhere.op = 7;
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        acts: vec![wrote, folder],
        log: vec![elsewhere],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_respelling_whose_push_never_landed() {
    let mut bad = batch(7, 0);
    bad.renames.push((
        "manuscript/CH1/a.md".to_owned(),
        "manuscript/ch1/a.md".to_owned(),
    ));
    let mut wrote = act(2, 0, "manuscript/CH1/a.md");
    wrote.key = Some("f/k".to_owned());
    wrote.added.insert(Marker { dev: 0, n: 0 });
    let failed = put(0, 8, "f/k", "manuscript/ch1/a.md");
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        acts: vec![wrote],
        puts: vec![failed],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_stepping_stone_whose_push_never_landed() {
    let mut bad = batch(7, 0);
    bad.renames.push((
        "manuscript/CH1/a.md".to_owned(),
        "manuscript/ch1/a.md".to_owned(),
    ));
    let mut wrote = act(2, 0, "manuscript/CH1/a.md");
    wrote.key = Some("f/k".to_owned());
    wrote.added.insert(Marker { dev: 0, n: 0 });
    let mut later = batch(7, 0);
    later.at = 61_000;
    later.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/a-2.md".to_owned(),
    ));
    let failed = put(0, 8, "f/k", "manuscript/ch1/a-2.md");
    let summary = Summary {
        converged: true,
        batches: vec![bad, later],
        acts: vec![wrote],
        puts: vec![failed],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_reid_move_with_an_act_named_key() {
    let mut bad = batch(7, 0);
    bad.renames.push((
        "manuscript/CH1/a.md".to_owned(),
        "manuscript/ch1/a.md".to_owned(),
    ));
    let mut wrote = act(2, 0, "manuscript/CH1/a.md");
    wrote.key = Some("f/k1".to_owned());
    wrote.added.insert(Marker { dev: 0, n: 0 });
    let mut other = act(3, 0, "manuscript/ch1/b.md");
    other.key = Some("f/k2".to_owned());
    let mut pushed = put(0, 8, "f/k2", "manuscript/ch1/a.md");
    pushed.stored = true;
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        acts: vec![wrote, other],
        puts: vec![pushed],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_reid_move_to_its_pushed_key() {
    let mut good = batch(7, 0);
    good.renames.push((
        "manuscript/CH1/a.md".to_owned(),
        "manuscript/ch1/a.md".to_owned(),
    ));
    let mut wrote = act(2, 0, "manuscript/CH1/a.md");
    wrote.key = Some("f/k1".to_owned());
    wrote.added.insert(Marker { dev: 0, n: 0 });
    let mut pushed = put(0, 8, "f/k2", "manuscript/ch1/a.md");
    pushed.stored = true;
    let mut version = version(1, "f/k2", "manuscript/ch1/a.md");
    version.op = 8;
    let summary = Summary {
        converged: true,
        batches: vec![good],
        acts: vec![wrote],
        puts: vec![pushed],
        log: vec![version],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_fresh_dodge_with_an_act_named_key() {
    let mut bad = batch(7, 0);
    bad.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/a-2.md".to_owned(),
    ));
    bad.entries.insert(
        "manuscript/ch1/a.md".to_owned(),
        ("f/k9".to_owned(), 1, "d".to_owned()),
    );
    let mut wrote = act(2, 0, "manuscript/ch1/a.md");
    wrote.key = Some("f/k1".to_owned());
    wrote.added.insert(Marker { dev: 0, n: 0 });
    let mut other = act(3, 0, "manuscript/ch1/b.md");
    other.key = Some("f/k2".to_owned());
    let mut old = version(0, "f/k1", "manuscript/ch1/a.md");
    old.op = 1;
    let mut tenant = version(1, "f/k9", "manuscript/ch1/a.md");
    tenant.op = 1;
    let mut pushed = put(0, 8, "f/k2", "manuscript/ch1/a-2.md");
    pushed.stored = true;
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        acts: vec![wrote, other],
        puts: vec![pushed],
        log: vec![old, tenant],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_moved_dodge_with_no_snapshot() {
    let mut bad = batch(7, 0);
    bad.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/a-2.md".to_owned(),
    ));
    bad.entries.insert(
        "manuscript/ch1/a.md".to_owned(),
        ("f/k9".to_owned(), 1, "d".to_owned()),
    );
    bad.entries.insert(
        "manuscript/ch1/z.md".to_owned(),
        ("f/k1".to_owned(), 1, "d".to_owned()),
    );
    let mut tenant = version(1, "f/k9", "manuscript/ch1/a.md");
    tenant.op = 1;
    let mut elsewhere = version(0, "f/k1", "manuscript/ch1/z.md");
    elsewhere.op = 1;
    let mut pushed = put(0, 8, "f/k1", "manuscript/ch1/a-2.md");
    pushed.stored = true;
    pushed.ident = Some("simk1".to_owned());
    let snaps = vec![
        vec![BTreeMap::from([(
            "manuscript/ch1/a.md".to_owned(),
            "simk9".to_owned()
        )])];
        8
    ];
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        puts: vec![pushed],
        log: vec![tenant, elsewhere],
        ident_snaps: snaps,
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_moved_claim_dodge() {
    let mut good = batch(7, 0);
    good.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/a-2.md".to_owned(),
    ));
    good.entries.insert(
        "manuscript/ch1/a.md".to_owned(),
        ("f/k9".to_owned(), 1, "d".to_owned()),
    );
    good.entries.insert(
        "manuscript/ch1/z.md".to_owned(),
        ("f/k1".to_owned(), 1, "d".to_owned()),
    );
    let mut tenant = version(1, "f/k9", "manuscript/ch1/a.md");
    tenant.op = 1;
    let mut elsewhere = version(0, "f/k1", "manuscript/ch1/z.md");
    elsewhere.op = 1;
    let mut pushed = put(0, 8, "f/k1", "manuscript/ch1/a-2.md");
    pushed.stored = true;
    pushed.ident = Some("simk1".to_owned());
    let snaps = vec![
        vec![BTreeMap::from([(
            "manuscript/ch1/a.md".to_owned(),
            "simk1".to_owned()
        )])];
        8
    ];
    let summary = Summary {
        converged: true,
        batches: vec![good],
        puts: vec![pushed],
        log: vec![tenant, elsewhere],
        ident_snaps: snaps,
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_dodge_from_an_untaken_name() {
    let mut bad = batch(4, 1);
    bad.renames.push((
        "research/note7.markdown".to_owned(),
        "research/note7-2.markdown".to_owned(),
    ));
    bad.entries.insert(
        "research/note7.markdown".to_owned(),
        ("f/k1".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut reid = act(2, 1, "research/note7.markdown");
    reid.key = Some("f/k2".to_owned());
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        acts: vec![reid],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_dodge_when_the_act_established_the_key() {
    let mut good = batch(4, 1);
    good.renames.push((
        "research/note7.markdown".to_owned(),
        "research/note7-2.markdown".to_owned(),
    ));
    let mut reid = act(3, 1, "research/note7.markdown");
    reid.key = Some("f/k2".to_owned());
    let mut tenant = version(0, "f/k1", "research/note7.markdown");
    tenant.op = 1;
    let mut landed = version(1, "f/k2", "research/note8.markdown");
    landed.op = 4;
    let summary = Summary {
        converged: true,
        batches: vec![good],
        acts: vec![reid],
        log: vec![tenant, landed],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_an_unpushed_respelling_with_no_folder_move() {
    let mut bad = batch(4, 1);
    bad.renames.push((
        "manuscript/ch1/scene5.md".to_owned(),
        "manuscript/CH1/scene5.md".to_owned(),
    ));
    let marker = Marker { dev: 1, n: 0 };
    let mut wrote = act(2, 1, "manuscript/ch1/scene5.md");
    wrote.added.insert(marker);
    let mut pushed = put(1, 4, "f/k", "manuscript/CH1/scene5.md");
    pushed.stored = true;
    pushed.markers.insert(marker);
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        acts: vec![wrote],
        puts: vec![pushed],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_respelling_after_a_delete() {
    let mut bad = batch(4, 1);
    bad.renames.push((
        "manuscript/ch1/scene5.md".to_owned(),
        "manuscript/CH1/scene5.md".to_owned(),
    ));
    let mut gone = act(2, 1, "manuscript/ch1/scene5.md");
    gone.deleted = true;
    let mut folder = act(1, 0, "manuscript/CH1");
    folder.from = Some("manuscript/ch1".to_owned());
    folder.renamed = true;
    folder.folder = true;
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        acts: vec![gone, folder],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_dash_claim_pushed_same_op() {
    let mut good = batch(7, 0);
    good.at = 500_000;
    good.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/a-2.md".to_owned(),
    ));
    good.entries.insert(
        "manuscript/ch1/a.md".to_owned(),
        ("f/k1".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut pushed = put(0, 7, "f/k2", "manuscript/ch1/a-2.md");
    pushed.stored = true;
    let mut tenant = version(0, "f/k1", "manuscript/ch1/a.md");
    tenant.op = 1;
    let mut claimed = version(1, "f/k2", "manuscript/ch1/a-2.md");
    claimed.op = 7;
    let summary = Summary {
        converged: true,
        batches: vec![good],
        puts: vec![pushed],
        log: vec![tenant, claimed],
        collision_first: vec![BTreeMap::from([(
            crate::crypto::unicode::fold_path("manuscript/ch1/a.md"),
            0,
        )])],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_first_sync_vacate_without_grace() {
    let mut good = batch(7, 0);
    good.at = 5_000;
    good.renames.push((
        "manuscript/ch2/moved3.md".to_owned(),
        "manuscript/ch2/moved3-2.md".to_owned(),
    ));
    good.entries.insert(
        "manuscript/ch2/moved3.md".to_owned(),
        ("f/holder".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut pushed = put(0, 7, "f/fresh", "manuscript/ch2/moved3-2.md");
    pushed.stored = true;
    let mut tenant = version(0, "f/holder", "manuscript/ch2/moved3.md");
    tenant.op = 1;
    let mut claimed = version(1, "f/fresh", "manuscript/ch2/moved3-2.md");
    claimed.op = 7;
    let summary = Summary {
        converged: true,
        batches: vec![good],
        puts: vec![pushed],
        log: vec![tenant, claimed],
        remote: BTreeMap::from([(
            "manuscript/ch2/moved3.md".to_owned(),
            ("f/holder".to_owned(), vec![1, 2, 3]),
        )]),
        collision_first: vec![BTreeMap::from([(
            crate::crypto::unicode::fold_path("manuscript/ch2/moved3.md"),
            0,
        )])],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_vacate_with_no_holder() {
    let mut bad = batch(7, 0);
    bad.at = 5_000;
    bad.renames.push((
        "manuscript/ch2/moved3.md".to_owned(),
        "manuscript/ch2/moved3-2.md".to_owned(),
    ));
    bad.entries.insert(
        "manuscript/ch2/moved3.md".to_owned(),
        ("f/holder".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut pushed = put(0, 7, "f/fresh", "manuscript/ch2/moved3-2.md");
    pushed.stored = true;
    let mut claimed = version(1, "f/fresh", "manuscript/ch2/moved3-2.md");
    claimed.op = 7;
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        puts: vec![pushed],
        log: vec![claimed],
        collision_first: vec![BTreeMap::from([(
            crate::crypto::unicode::fold_path("manuscript/ch2/moved3.md"),
            0,
        )])],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

fn vault_path_summary(r_at_to: bool, answered: bool) -> Summary {
    let mut good = batch(80, 2);
    good.renames.push((
        "manuscript/CH1/scene3.md".to_owned(),
        "manuscript/ch2/moved3.md".to_owned(),
    ));
    good.writes.push((
        "manuscript/ch2/moved3.md".to_owned(),
        B3::of(b"theirs"),
        Some("simid03".to_owned()),
    ));
    good.copies
        .push(("manuscript/ch2/moved3.md".to_owned(), BTreeSet::new()));
    good.entries.insert(
        "manuscript/ch2/moved3.md".to_owned(),
        ("f/k".to_owned(), 2, "dddddddd".to_owned()),
    );
    let mut edited = act(53, 2, "manuscript/ch1/scene3.md");
    edited.key = Some("f/k".to_owned());
    let mut landed = version(0, "f/k", "manuscript/ch2/moved3.md");
    landed.dev = 0;
    landed.op = 53;
    if !r_at_to {
        landed.path = "manuscript/ch2/elsewhere.md".to_owned();
    }
    Summary {
        converged: true,
        batches: vec![good],
        acts: vec![edited],
        log: vec![landed],
        answers: if answered {
            vec![super::world::AnswerSeen {
                op: 80,
                dev: 2,
                ask: super::world::AskKind::FirstSync,
                choice: crate::engine::Choice::KeepBoth,
                keys: Vec::new(),
            }]
        } else {
            Vec::new()
        },
        ..Default::default()
    }
}

#[test]
fn i3_rename_excuses_a_first_sync_move_to_the_vault_path() {
    let summary = vault_path_summary(true, true);
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_vault_path_move_with_no_answer() {
    let summary = vault_path_summary(true, false);
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_vault_path_move_past_r() {
    let summary = vault_path_summary(false, true);
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_cross_key_respelling() {
    let mut bad = batch(7, 0);
    bad.renames.push((
        "MANUSCRIPT/CH1/X.MD".to_owned(),
        "manuscript/ch1/x.md".to_owned(),
    ));
    bad.entries.insert(
        "MANUSCRIPT/CH1/X.MD".to_owned(),
        ("f/ka".to_owned(), 1, "dddddddd".to_owned()),
    );
    bad.entries.insert(
        "manuscript/ch1/x.md".to_owned(),
        ("f/kb".to_owned(), 1, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_rename_to_an_entry_path_of_another_fold() {
    let mut bad = batch(7, 0);
    bad.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch2/b.md".to_owned(),
    ));
    bad.entries.insert(
        "manuscript/ch2/b.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_placement_before_the_grace() {
    let mut bad = batch(7, 0);
    bad.at = 5_000;
    bad.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/a-2.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        collision_first: vec![BTreeMap::from([("manuscript/ch1/a.md".to_owned(), 0)])],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_dash_rename_with_no_collision() {
    let mut bad = batch(7, 0);
    bad.at = 500_000;
    bad.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/a-2.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_an_unstashed_cycle() {
    let mut bad = batch(7, 0);
    bad.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/b.md".to_owned(),
    ));
    bad.renames.push((
        "manuscript/ch1/b.md".to_owned(),
        "manuscript/ch1/a.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_rename_onto_a_live_path_without_a_merge() {
    let mut bad = batch(7, 0);
    bad.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/b.md".to_owned(),
    ));
    let live = version(0, "f/kb", "manuscript/ch1/b.md");
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        log: vec![live],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_placement_after_the_grace() {
    let mut good = batch(7, 0);
    good.at = 61_000;
    good.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/a-2.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        batches: vec![good],
        collision_first: vec![BTreeMap::from([("manuscript/ch1/a.md".to_owned(), 0)])],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_vacate_before_its_claim() {
    let mut good = batch(7, 0);
    good.at = 500_000;
    good.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/a-2.md".to_owned(),
    ));
    good.entries.insert(
        "manuscript/ch1/a.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut claim = put(0, 8, "f/k", "manuscript/ch1/a-2.md");
    claim.stored = true;
    let summary = Summary {
        converged: true,
        batches: vec![good],
        puts: vec![claim],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_chained_vacate() {
    let mut good = batch(7, 0);
    good.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/b.md".to_owned(),
    ));
    good.renames.push((
        "manuscript/ch1/b.md".to_owned(),
        "manuscript/ch1/c.md".to_owned(),
    ));
    good.entries.insert(
        "manuscript/ch1/b.md".to_owned(),
        ("f/k2".to_owned(), 0, "aaaaaaaa".to_owned()),
    );
    let moved = version(0, "f/k2", "manuscript/ch1/c.md");
    let summary = Summary {
        converged: true,
        batches: vec![good],
        log: vec![moved],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_follow_from_the_writer_s_unpushed_path() {
    let mut good = batch(14, 2);
    good.renames.push((
        "manuscript/ch2/moved2.md".to_owned(),
        "trash/scene0.md".to_owned(),
    ));
    good.entries.insert(
        "manuscript/ch1/scene0.md".to_owned(),
        ("f/k".to_owned(), 1, "dddddddd".to_owned()),
    );
    let mut lost = act(13, 2, "manuscript/ch2/moved2.md");
    lost.renamed = true;
    lost.from = Some("manuscript/ch1/scene0.md".to_owned());
    lost.key = Some("f/k".to_owned());
    let before = version(0, "f/k", "manuscript/ch1/scene0.md");
    let mut landed = version(1, "f/k", "trash/scene0.md");
    landed.op = 12;
    landed.base = Some((before.stamp_c, before.stamp_d.clone()));
    let summary = Summary {
        converged: true,
        batches: vec![good],
        acts: vec![lost],
        log: vec![before, landed],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_merge_rename_to_the_winner() {
    let mut good = batch(7, 0);
    good.renames.push((
        "manuscript/ch1/loser.md".to_owned(),
        "manuscript/ch1/winner.md".to_owned(),
    ));
    good.copies.push((
        "manuscript/ch1/loser.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 0 }]),
    ));
    good.writes.push((
        "manuscript/ch1/winner.md".to_owned(),
        crate::model::B3::of(b"winner"),
        None,
    ));
    let live = version(0, "f/kw", "manuscript/ch1/winner.md");
    let summary = Summary {
        converged: true,
        batches: vec![good],
        log: vec![live],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

fn s695_summary(entry: bool, r_path: &str) -> Summary {
    let from = "manuscript/ch1/scene0.md";
    let to = "manuscript/ch1/scene0.txt";
    let old = version(0, "f/old", from);
    let mut txt = version(1, "f/txt", r_path);
    txt.op = 42;
    txt.dev = 1;
    let mut tomb = version(2, "f/old", from);
    tomb.tomb = true;
    tomb.op = 42;
    let mut moved = act(20, 1, to);
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some(from.to_owned());
    moved.key = Some("f/txt".to_owned());
    let mut reuse = batch(44, 0);
    reuse.at = 193_000;
    reuse.renames.push((from.to_owned(), to.to_owned()));
    reuse.entries.insert(
        from.to_owned(),
        ("f/old".to_owned(), old.stamp_c, old.stamp_d.clone()),
    );
    if entry {
        reuse.entries.insert(
            to.to_owned(),
            ("f/txt".to_owned(), txt.stamp_c, txt.stamp_d.clone()),
        );
    }
    Summary {
        converged: true,
        log: vec![old, txt, tomb],
        acts: vec![moved],
        batches: vec![reuse],
        dirsplit_first: vec![BTreeMap::from([("manuscript".to_owned(), 190_000)])],
        ..Default::default()
    }
}

#[test]
fn i3_rename_excuses_a_reuse_delivering_a_key_the_device_never_held() {
    let summary = s695_summary(false, "manuscript/ch1/scene0.txt");
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_held_key_moved_inside_the_grace_or_off_r() {
    let held = s695_summary(true, "manuscript/ch1/scene0.txt");
    assert!(names(&check(&held, &test_keys()), "I3-rename"));
    let off = s695_summary(false, "manuscript/ch1/elsewhere.txt");
    assert!(names(&check(&off, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_excuses_a_placed_loser_following_r() {
    let mut placed = batch(50, 0);
    placed.at = 199200;
    placed.writes = vec![(
        "manuscript/ch1/scene3-2.md".to_owned(),
        crate::model::B3::of(b"v1-bytes"),
        None,
    )];
    placed.order = vec!['W'];
    let mut follow = batch(80, 0);
    follow.at = 871400;
    follow.renames = vec![(
        "manuscript/ch1/scene3-2.md".to_owned(),
        "codex/characters/cmoved5.md".to_owned(),
    )];
    follow.order = vec!['R'];
    follow.entries = BTreeMap::from([(
        "manuscript/ch1/scene3.md".to_owned(),
        ("f/k".to_owned(), 4, "wwwwwwww".to_owned()),
    )]);
    let mut v1 = version(27, "f/k", "manuscript/ch1/scene3.md");
    v1.op = 27;
    v1.dev = 1;
    v1.stamp_c = 4;
    v1.stamp_d = "wwwwwwww".to_owned();
    v1.blake3 = Some(crate::model::B3::of(b"v1-bytes"));
    let mut v2 = version(50, "f/k", "codex/characters/cmoved5.md");
    v2.op = 50;
    v2.dev = 1;
    v2.stamp_c = 8976;
    v2.stamp_d = "wwwwwwww".to_owned();
    v2.base = Some((4, "wwwwwwww".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![placed, follow],
        log: vec![v1, v2],
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "I3-rename"),
        "a placed loser follows R by its placement bytes"
    );
}

#[test]
fn i3_rename_catches_a_follow_without_placement_bytes() {
    let mut placed = batch(50, 0);
    placed.at = 199200;
    placed.writes = vec![(
        "manuscript/ch1/scene3-2.md".to_owned(),
        crate::model::B3::of(b"other-bytes"),
        None,
    )];
    placed.order = vec!['W'];
    let mut follow = batch(80, 0);
    follow.at = 871400;
    follow.renames = vec![(
        "manuscript/ch1/scene3-2.md".to_owned(),
        "codex/characters/cmoved5.md".to_owned(),
    )];
    follow.order = vec!['R'];
    follow.entries = BTreeMap::from([(
        "manuscript/ch1/scene3.md".to_owned(),
        ("f/k".to_owned(), 4, "wwwwwwww".to_owned()),
    )]);
    let mut v1 = version(27, "f/k", "manuscript/ch1/scene3.md");
    v1.op = 27;
    v1.dev = 1;
    v1.stamp_c = 4;
    v1.stamp_d = "wwwwwwww".to_owned();
    v1.blake3 = Some(crate::model::B3::of(b"v1-bytes"));
    let mut v2 = version(50, "f/k", "codex/characters/cmoved5.md");
    v2.op = 50;
    v2.dev = 1;
    v2.stamp_c = 8976;
    v2.stamp_d = "wwwwwwww".to_owned();
    v2.base = Some((4, "wwwwwwww".to_owned()));
    let summary = Summary {
        converged: true,
        batches: vec![placed, follow],
        log: vec![v1, v2],
        ..Default::default()
    };
    assert!(
        names(&check(&summary, &test_keys()), "I3-rename"),
        "an unlinked follow still fires"
    );
}

#[test]
fn i3_rename_excuses_a_first_claim_after_an_external_reid() {
    let mut dodge = batch(67, 0);
    dodge.at = 100_000;
    dodge.renames = vec![(
        "manuscript/CH1/scene3.md".to_owned(),
        "manuscript/CH1/scene3-2.md".to_owned(),
    )];
    dodge.order = vec!['R'];
    dodge.entries = BTreeMap::from([(
        "manuscript/CH1/scene3.md".to_owned(),
        ("f/h".to_owned(), 73, "wwwwwwww".to_owned()),
    )]);
    let mut reid = act(61, 0, "manuscript/CH1/scene3.md");
    reid.key = Some("f/q".to_owned());
    reid.kalem = false;
    let mut held = version(36, "f/h", "manuscript/CH1/scene3.md");
    held.op = 36;
    held.dev = 1;
    let mut claimed = version(67, "f/q", "manuscript/CH1/scene3-2.md");
    claimed.op = 67;
    claimed.dev = 0;
    let mut first = put(0, 67, "f/q", "manuscript/CH1/scene3-2.md");
    first.stored = true;
    let fold = |path: &str| crate::crypto::unicode::fold_path(path);
    let summary = Summary {
        converged: true,
        batches: vec![dodge],
        acts: vec![reid],
        puts: vec![first],
        log: vec![held, claimed],
        collision_first: vec![BTreeMap::from([
            (fold("manuscript/CH1/scene3.md"), 100_000),
            (fold("manuscript/CH1/scene3-2.md"), 100_000),
        ])],
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "I3-rename"),
        "a first claim after an external re-id dodges at once"
    );
}

#[test]
fn i3_rename_catches_a_first_claim_after_a_writer_create() {
    let mut dodge = batch(67, 0);
    dodge.at = 100_000;
    dodge.renames = vec![(
        "manuscript/CH1/scene3.md".to_owned(),
        "manuscript/CH1/scene3-2.md".to_owned(),
    )];
    dodge.order = vec!['R'];
    dodge.entries = BTreeMap::from([(
        "manuscript/CH1/scene3.md".to_owned(),
        ("f/h".to_owned(), 73, "wwwwwwww".to_owned()),
    )]);
    let mut created = act(61, 0, "manuscript/CH1/scene3.md");
    created.key = Some("f/q".to_owned());
    created.created = true;
    let mut held = version(36, "f/h", "manuscript/CH1/scene3.md");
    held.op = 36;
    held.dev = 1;
    let mut claimed = version(67, "f/q", "manuscript/CH1/scene3-2.md");
    claimed.op = 67;
    claimed.dev = 0;
    let mut first = put(0, 67, "f/q", "manuscript/CH1/scene3-2.md");
    first.stored = true;
    let fold = |path: &str| crate::crypto::unicode::fold_path(path);
    let summary = Summary {
        converged: true,
        batches: vec![dodge],
        acts: vec![created],
        puts: vec![first],
        log: vec![held, claimed],
        collision_first: vec![BTreeMap::from([
            (fold("manuscript/CH1/scene3.md"), 100_000),
            (fold("manuscript/CH1/scene3-2.md"), 100_000),
        ])],
        ..Default::default()
    };
    assert!(
        names(&check(&summary, &test_keys()), "I3-rename"),
        "a writer-established first claim waits out the grace"
    );
}

#[test]
fn i3_rename_excuses_a_dodge_before_its_grace_was_seen() {
    let mut good = batch(7, 0);
    good.at = 132_000;
    good.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/a-2.md".to_owned(),
    ));
    good.entries.insert(
        "manuscript/ch1/a.md".to_owned(),
        ("f/k9".to_owned(), 1, "d".to_owned()),
    );
    good.entries.insert(
        "manuscript/ch1/z.md".to_owned(),
        ("f/k1".to_owned(), 1, "d".to_owned()),
    );
    let mut tenant = version(1, "f/k9", "manuscript/ch1/a.md");
    tenant.op = 1;
    let mut elsewhere = version(0, "f/k1", "manuscript/ch1/z.md");
    elsewhere.op = 1;
    let mut pushed = put(0, 8, "f/k1", "manuscript/ch1/a-2.md");
    pushed.stored = true;
    pushed.ident = Some("simk1".to_owned());
    let snaps = vec![
        vec![BTreeMap::from([(
            "manuscript/ch1/a.md".to_owned(),
            "simk1".to_owned()
        )])];
        8
    ];
    let summary = Summary {
        converged: true,
        batches: vec![good],
        puts: vec![pushed],
        log: vec![tenant, elsewhere],
        ident_snaps: snaps,
        dirsplit_first: vec![BTreeMap::from([(
            crate::crypto::unicode::fold_path("manuscript/ch1"),
            145_200,
        )])],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_dodge_inside_its_seen_grace() {
    let mut bad = batch(7, 0);
    bad.at = 150_000;
    bad.renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/a-2.md".to_owned(),
    ));
    bad.entries.insert(
        "manuscript/ch1/a.md".to_owned(),
        ("f/k9".to_owned(), 1, "d".to_owned()),
    );
    bad.entries.insert(
        "manuscript/ch1/z.md".to_owned(),
        ("f/k1".to_owned(), 1, "d".to_owned()),
    );
    let mut tenant = version(1, "f/k9", "manuscript/ch1/a.md");
    tenant.op = 1;
    let mut elsewhere = version(0, "f/k1", "manuscript/ch1/z.md");
    elsewhere.op = 1;
    let mut pushed = put(0, 8, "f/k1", "manuscript/ch1/a-2.md");
    pushed.stored = true;
    pushed.ident = Some("simk1".to_owned());
    let snaps = vec![
        vec![BTreeMap::from([(
            "manuscript/ch1/a.md".to_owned(),
            "simk1".to_owned()
        )])];
        8
    ];
    let summary = Summary {
        converged: true,
        batches: vec![bad],
        puts: vec![pushed],
        log: vec![tenant, elsewhere],
        ident_snaps: snaps,
        dirsplit_first: vec![BTreeMap::from([(
            crate::crypto::unicode::fold_path("manuscript/ch1"),
            145_200,
        )])],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-rename"));
}

fn s712_summary() -> Summary {
    let from = "manuscript/ch1/scene3.md";
    let to = "manuscript/CH1/scene3.md";
    let r_final = "manuscript/ch2/moved.md";
    let hash = B3::of(b"same-round version bytes");
    let mut batch = batch(80, 2);
    batch.at = 882000;
    batch.renames.push((from.to_owned(), to.to_owned()));
    batch.writes.push((to.to_owned(), hash, None));
    batch.entries.insert(
        from.to_owned(),
        ("f/k".to_owned(), 9, "d0d0d0d0".to_owned()),
    );
    let mut carried = version(0, "f/k", from);
    carried.dev = 0;
    carried.op = 80;
    carried.at = 882000;
    carried.blake3 = Some(hash);
    let mut moved_on = version(1, "f/k", r_final);
    moved_on.dev = 1;
    moved_on.op = 80;
    moved_on.at = 943000;
    moved_on.base = Some((carried.stamp_c, carried.stamp_d.clone()));
    let mut remote = BTreeMap::new();
    remote.insert(r_final.to_owned(), ("f/k".to_owned(), b"x\n".to_vec()));
    let mut live = BTreeMap::new();
    live.insert(r_final.to_owned(), b"x\n".to_vec());
    Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        remote,
        log: vec![carried, moved_on],
        batches: vec![batch],
        ..Default::default()
    }
}

#[test]
fn i3_rename_excuses_a_same_fold_intermediate_apply_carry() {
    assert!(!names(&check(&s712_summary(), &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_hop_followed_by_a_lost_file() {
    let mut lost = s712_summary();
    lost.live[1].clear();
    assert!(names(&check(&lost, &test_keys()), "I3-rename"));
    let mut other_bytes = s712_summary();
    other_bytes.batches[0].writes[0].1 = B3::of(b"other bytes");
    assert!(names(&check(&other_bytes, &test_keys()), "I3-rename"));
}

fn s712_follow_summary() -> Summary {
    let from = "manuscript/ch1/scene5.md";
    let to = "manuscript/CH1/scene5.md";
    let hash = B3::of(b"same-round version bytes");
    let mut batch = batch(53, 1);
    batch.at = 72200;
    batch.renames.push((from.to_owned(), to.to_owned()));
    batch.writes.push((to.to_owned(), hash, None));
    batch.entries.insert(
        from.to_owned(),
        ("f/k".to_owned(), 9, "d0d0d0d0".to_owned()),
    );
    let mut carried = version(0, "f/k", from);
    carried.dev = 0;
    carried.op = 53;
    carried.at = 72200;
    carried.blake3 = Some(hash);
    let mut ratified = version(1, "f/k", to);
    ratified.dev = 1;
    ratified.op = 61;
    ratified.at = 90000;
    ratified.base = Some((carried.stamp_c, carried.stamp_d.clone()));
    ratified.blake3 = Some(hash);
    let mut remote = BTreeMap::new();
    remote.insert(to.to_owned(), ("f/k".to_owned(), b"x\n".to_vec()));
    let mut live = BTreeMap::new();
    live.insert(to.to_owned(), b"x\n".to_vec());
    Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        remote,
        log: vec![carried, ratified],
        batches: vec![batch],
        ..Default::default()
    }
}

#[test]
fn i3_rename_excuses_a_same_fold_pre_ratified_follow() {
    assert!(!names(
        &check(&s712_follow_summary(), &test_keys()),
        "I3-rename"
    ));
}

#[test]
fn i3_rename_catches_a_follow_followed_by_a_lost_file() {
    let mut lost = s712_follow_summary();
    lost.live[1].clear();
    assert!(names(&check(&lost, &test_keys()), "I3-rename"));
    let mut other_bytes = s712_follow_summary();
    other_bytes.batches[0].writes[0].1 = B3::of(b"other bytes");
    assert!(names(&check(&other_bytes, &test_keys()), "I3-rename"));
}

fn s713_summary() -> Summary {
    let from = "manuscript/ch2/moved0.md";
    let to = "manuscript/ch2/moved2.md";
    let mut masked = act(6, 2, from);
    masked.from = Some("manuscript/ch1/scene1.md".to_owned());
    masked.key = Some("f/k".to_owned());
    masked.ident = Some("simid01".to_owned());
    masked.renamed = true;
    let mut mask = act(8, 2, from);
    mask.from = Some("manuscript/ch1/scene5.md".to_owned());
    mask.key = Some("f/m".to_owned());
    mask.kalem = false;
    mask.renamed = true;
    let moved_hash = B3::of(b"adopted clobber bytes");
    let mask_hash = B3::of(b"clobber bytes");
    let mut batch = batch(10, 2);
    batch.at = 455600;
    batch.renames.push((from.to_owned(), to.to_owned()));
    batch.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        ("f/k".to_owned(), 2, "d1d1d1d1".to_owned()),
    );
    batch
        .sources
        .insert(from.to_owned(), (moved_hash, Some("simid01".to_owned())));
    let owed = Marker { dev: 1, n: 0 };
    let mut previous = version(0, "f/k", to);
    previous.dev = 1;
    previous.op = 7;
    previous.stamp_c = 131;
    previous.stamp_d = "d1d1d1d1".to_owned();
    previous.blake3 = Some(B3::of(b"previous vault text"));
    previous.ident = Some("simid01".to_owned());
    previous.markers = BTreeSet::from([owed]);
    let mut pushed = version(1, "f/k", to);
    pushed.dev = 2;
    pushed.op = 10;
    pushed.at = 516600;
    pushed.stamp_c = 204;
    pushed.stamp_d = "d2d2d2d2".to_owned();
    pushed.base = Some((131, "d1d1d1d1".to_owned()));
    pushed.blake3 = Some(moved_hash);
    pushed.ident = Some("simid01".to_owned());
    let mut snaps = vec![vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()]; 10];
    snaps[9][2].insert(from.to_owned(), mask_hash);
    Summary {
        converged: true,
        live: vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()],
        log: vec![previous, pushed],
        batches: vec![batch],
        acts: vec![masked, mask],
        drops: vec![ExemptDrop {
            op: 8,
            dev: 2,
            markers: BTreeSet::from([owed]),
            cause: DropCause::Delete,
        }],
        adoptions: vec![AdoptionSeen {
            op: 9,
            dev: 2,
            path: from.to_owned(),
            before: mask_hash,
        }],
        hash_snaps: snaps,
        ..Default::default()
    }
}

#[test]
fn i3_rename_excuses_a_masked_source_follow() {
    assert!(!names(&check(&s713_summary(), &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_masked_move_over_owed_text() {
    let mut owed = s713_summary();
    owed.drops.clear();
    assert!(names(&check(&owed, &test_keys()), "I3-rename"));
    let mut pushed_mask = s713_summary();
    let mut mask_put = put(0, 9, "f/m", "manuscript/ch2/moved0.md");
    mask_put.stored = true;
    pushed_mask.puts.push(mask_put);
    assert!(names(&check(&pushed_mask, &test_keys()), "I3-rename"));
}

fn s716_summary(target: &str, reversed: bool, linked: bool) -> Summary {
    let mut swapped = act(51, 0, "manuscript/ch1/scene1.md");
    swapped.renamed = true;
    swapped.from = Some("manuscript/ch1/scene4.md".to_owned());
    swapped.key = Some("f/k".to_owned());
    let mut r_moved = version(0, "f/k", "manuscript/ch2/moved2.md");
    r_moved.dev = 2;
    r_moved.op = 59;
    r_moved.stamp_c = 73;
    r_moved.stamp_d = "d2d2d2d2".to_owned();
    let mut dodge = batch(75, 0);
    dodge.at = 199_300;
    dodge.renames.push((
        "manuscript/ch1/scene1.md".to_owned(),
        "manuscript/ch1/scene1-2.md".to_owned(),
    ));
    dodge.entries.insert(
        "manuscript/ch1/scene4.md".to_owned(),
        ("f/k".to_owned(), 3, "d0d0d0d0".to_owned()),
    );
    let mut follow = batch(75, 0);
    follow.at = 199_300;
    follow
        .renames
        .push(("manuscript/ch1/scene1-2.md".to_owned(), target.to_owned()));
    follow.entries.insert(
        "manuscript/ch1/scene4.md".to_owned(),
        ("f/k".to_owned(), 3, "d0d0d0d0".to_owned()),
    );
    let mut rejected = put(0, 75, "f/k", "manuscript/ch1/scene1-2.md");
    rejected.stored = false;
    rejected.lost = false;
    rejected.base = Some((3, "d0d0d0d0".to_owned()));
    let batches = if reversed {
        vec![follow, dodge]
    } else {
        vec![dodge, follow]
    };
    Summary {
        converged: true,
        log: vec![r_moved],
        acts: if linked { vec![swapped] } else { vec![] },
        puts: vec![rejected],
        batches,
        ..Default::default()
    }
}

#[test]
fn i3_rename_excuses_a_same_tick_stepping_stone_by_batch_order() {
    let summary = s716_summary("manuscript/ch2/moved2.md", false, true);
    assert!(!names(&check(&summary, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_same_tick_stepping_stone_out_of_order_or_off_r() {
    let reversed = s716_summary("manuscript/ch2/moved2.md", true, true);
    assert!(names(&check(&reversed, &test_keys()), "I3-rename"));
    let nowhere = s716_summary("manuscript/ch2/nowhere.md", false, true);
    assert!(names(&check(&nowhere, &test_keys()), "I3-rename"));
    let unlinked = s716_summary("manuscript/ch2/moved2.md", false, false);
    assert!(names(&check(&unlinked, &test_keys()), "I3-rename"));
}

fn s717_summary(
    from: &str,
    to: &str,
    batch_at: u64,
    dirsplit_at: Option<u64>,
    entry_stamp: Option<u64>,
    write_hash: Option<B3>,
) -> Summary {
    let r_path = "manuscript/ch1/Scene1.md";
    let bytes_hash = B3::of(b"r scene1 bytes");
    let mut batch = batch(76, 2);
    batch.at = batch_at;
    batch.renames.push((from.to_owned(), to.to_owned()));
    if let Some(stamp) = entry_stamp {
        batch.entries.insert(
            "manuscript/ch1/scene1.md".to_owned(),
            ("f/k".to_owned(), stamp, "d0d0d0d0".to_owned()),
        );
    }
    if let Some(hash) = write_hash {
        batch.writes.push((to.to_owned(), hash, None));
    }
    let mut r_ver = version(0, "f/k", r_path);
    r_ver.dev = 1;
    r_ver.op = 76;
    r_ver.at = batch_at;
    r_ver.stamp_c = 140;
    r_ver.stamp_d = "d1d1d1d1".to_owned();
    r_ver.blake3 = Some(bytes_hash);
    let mut dirsplit = vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()];
    if let Some(t0) = dirsplit_at {
        dirsplit[2].insert(crate::crypto::unicode::fold_path("manuscript/ch1"), t0);
    }
    let mut remote = BTreeMap::new();
    remote.insert(r_path.to_owned(), ("f/k".to_owned(), b"x\n".to_vec()));
    let mut live = BTreeMap::new();
    live.insert(r_path.to_owned(), b"x\n".to_vec());
    Summary {
        converged: true,
        live: vec![live.clone(), live.clone(), live],
        remote,
        log: vec![r_ver],
        batches: vec![batch],
        dirsplit_first: dirsplit,
        ..Default::default()
    }
}

#[test]
fn i3_rename_excuses_a_dirsplit_fold_intermediate_respelling() {
    let from = "manuscript/CH1/scene1.md";
    let to = "manuscript/CH1/Scene1.md";
    let newer_r = s717_summary(from, to, 141_600, Some(141_600), Some(129), None);
    assert!(!names(&check(&newer_r, &test_keys()), "I3-rename"));
    let mut carry = s717_summary(
        from,
        to,
        141_600,
        Some(141_600),
        None,
        Some(B3::of(b"r scene1 bytes")),
    );
    let mut local_act = act(50, 2, from);
    local_act.key = Some("f/k".to_owned());
    carry.acts.push(local_act);
    assert!(!names(&check(&carry, &test_keys()), "I3-rename"));
}

#[test]
fn i3_rename_catches_a_fold_intermediate_outside_dirsplit_grace_or_off_r() {
    let from = "manuscript/CH1/scene1.md";
    let to = "manuscript/CH1/Scene1.md";
    let settled = s717_summary(from, to, 201_600, Some(141_600), Some(129), None);
    assert!(names(&check(&settled, &test_keys()), "I3-rename"));
    let no_split = s717_summary(from, to, 141_600, None, Some(129), None);
    assert!(names(&check(&no_split, &test_keys()), "I3-rename"));
    let wrong_name = s717_summary(
        from,
        "manuscript/CH1/SCENE1.md",
        141_600,
        Some(141_600),
        Some(129),
        None,
    );
    assert!(names(&check(&wrong_name, &test_keys()), "I3-rename"));
    let crossed_dir = s717_summary(
        "manuscript/ch1/scene1.md",
        to,
        141_600,
        Some(141_600),
        Some(129),
        None,
    );
    assert!(names(&check(&crossed_dir, &test_keys()), "I3-rename"));
    let mut current_entry = s717_summary(from, to, 141_600, Some(141_600), Some(140), None);
    current_entry.batches[0]
        .entries
        .get_mut("manuscript/ch1/scene1.md")
        .expect("entry")
        .2 = "d1d1d1d1".to_owned();
    assert!(names(&check(&current_entry, &test_keys()), "I3-rename"));
}
