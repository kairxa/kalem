use super::*;

#[test]
fn a_shadow_frozen_key_names_its_wait() {
    let vault = vault();
    let twin = b"---\nid: s1scene1\n---\nbody\n";
    let winner = b"---\nid: s2scene2\n---\nother\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/twin.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![
        (
            "manuscript/Twin.md",
            winner,
            IdentOf::Id(Ident::parse("s2scene2").expect("an id")),
        ),
        (
            "manuscript/twin.md",
            twin,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/moved.md",
                "9",
                9,
                None,
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Frozen),
        "frozen behind the shadow"
    );
    assert!(
        plan.pending.iter().any(|(k, p)| {
            k == &key && p.version.as_str() == "9" && matches!(p.hold, Some(PendingHold::Frozen))
        }),
        "the wait carries the frozen label: {:?}",
        plan.pending
            .iter()
            .map(|(k, p)| (k.as_str().to_owned(), p.version.as_str().to_owned()))
            .collect::<Vec<_>>()
    );
    assert!(
        !plan.push.iter().any(|p| p.key == key),
        "a frozen key pushes nothing"
    );
    assert!(
        !plan.adopt.iter().any(|(k, _)| k == &key),
        "a frozen key adopts nothing"
    );
}

#[test]
fn a_rename_blocked_by_a_shadow_names_its_wait() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/ch1/scene1.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch1/scene1.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![
        (
            "manuscript/ch1/scene1.md",
            base,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            "manuscript/ch1/Renamed.md",
            b"---\nid: s9scene9\n---\nother\n",
            IdentOf::Id(Ident::parse("s9scene9").expect("an id")),
        ),
        (
            "manuscript/ch1/renamed.md",
            b"---\nid: s8scene8\n---\nshadow\n",
            IdentOf::Id(Ident::parse("s8scene8").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/ch1/renamed.md",
                "2",
                2,
                Some(stamp(1)),
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unplaced),
        "the rename waits on its occupied target"
    );
    assert!(
        plan.pending.iter().any(|(k, p)| {
            k == &key && p.version.as_str() == "2" && matches!(p.hold, Some(PendingHold::Frozen))
        }),
        "the blocked wait carries the frozen label"
    );
}

#[test]
fn a_merge_blocked_by_a_broken_non_holder_names_its_wait() {
    let vault = vault();
    let base = b"---\nid: s2scene2\n---\nbody\n";
    let ours = b"---\nid: s2scene2\n---\nours\n";
    let other = b"---\nid: s1scene1\n---\nother\n";
    let broken = b"---\nid: s1scene1\nbroken";
    let key = vault.key_of(
        "manuscript/ch1/scene2.md",
        &IdentOf::Id(Ident::parse("s2scene2").expect("an id")),
    );
    let other_key = vault.key_of(
        "manuscript/ch2/moved3.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![
        (
            key.clone(),
            live_entry("manuscript/ch1/scene2.md", "1", 1, base, Some("s2scene2")),
        ),
        (
            other_key.clone(),
            live_entry("manuscript/ch2/moved3.md", "5", 5, other, Some("s1scene1")),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "manuscript/ch1/scene2.md",
            ours,
            IdentOf::Id(Ident::parse("s2scene2").expect("an id")),
        ),
        (
            "manuscript/ch2/moved3.md",
            other,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            "manuscript/ch1/scene1.md",
            broken,
            IdentOf::Unparseable {
                ident: Some(Ident::parse("s1scene1").expect("an id")),
            },
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                remote_file(
                    "manuscript/ch1/Scene1.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    base,
                    Some("s2scene2"),
                ),
            ),
            (other_key.clone(), same("5")),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unplaced),
        "the merge's rename waits on its occupied target"
    );
    assert!(
        plan.pending.iter().any(|(k, p)| {
            k == &key && p.version.as_str() == "2" && matches!(p.hold, Some(PendingHold::Frozen))
        }),
        "the blocked wait carries the frozen label: {:?}",
        plan.pending
            .iter()
            .map(|(k, p)| (
                k.as_str().to_owned(),
                p.version.as_str().to_owned(),
                p.hold.clone()
            ))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_download_blocked_by_an_unopenable_holder_names_its_wait() {
    let vault = vault();
    let held = b"---\nid: s7note7\n---\nheld\n";
    let theirs = b"---\nid: s5new5\n---\ntheirs\n";
    let held_key = vault.key_of(
        "research/note7.markdown",
        &IdentOf::Id(Ident::parse("s7note7").expect("an id")),
    );
    let key = vault.key_of(
        "research/note7.markdown",
        &IdentOf::Id(Ident::parse("s5new5").expect("an id")),
    );
    let state = state_with(vec![(
        held_key.clone(),
        live_entry("research/note7.markdown", "3", 3, held, Some("s7note7")),
    )]);
    let (local, bytes) = view(vec![(
        "research/note7.markdown",
        held,
        IdentOf::Id(Ident::parse("s7note7").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                held_key.clone(),
                RemoteObject::Unopenable {
                    version: Version::new("4".to_owned()),
                },
            ),
            (
                key.clone(),
                remote_file(
                    "research/note7.markdown",
                    "9",
                    9,
                    None,
                    theirs,
                    Some("s5new5"),
                ),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unplaced),
        "the download waits on its occupied target: {:?}",
        plan.hold
    );
    assert!(
        plan.pending.iter().any(|(k, p)| {
            k == &key && p.version.as_str() == "9" && matches!(p.hold, Some(PendingHold::Frozen))
        }),
        "the blocked wait carries the frozen label: {:?}",
        plan.pending
            .iter()
            .map(|(k, p)| (
                k.as_str().to_owned(),
                p.version.as_str().to_owned(),
                p.hold.clone()
            ))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_download_blocked_by_an_entry_less_unopenable_holder_names_its_wait() {
    let vault = vault();
    let held = b"---\nid: s7note7\n---\nheld\n";
    let theirs = b"---\nid: s5new5\n---\ntheirs\n";
    let held_key = vault.key_of(
        "research/note7.markdown",
        &IdentOf::Id(Ident::parse("s7note7").expect("an id")),
    );
    let key = vault.key_of(
        "research/note7.markdown",
        &IdentOf::Id(Ident::parse("s5new5").expect("an id")),
    );
    let mut state = state_with(vec![]);
    state.pending.insert(
        held_key.clone(),
        Pending {
            version: Version::new("4".to_owned()),
            hold: Some(PendingHold::Unopenable),
        },
    );
    let (local, bytes) = view(vec![(
        "research/note7.markdown",
        held,
        IdentOf::Id(Ident::parse("s7note7").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                held_key.clone(),
                RemoteObject::Unopenable {
                    version: Version::new("4".to_owned()),
                },
            ),
            (
                key.clone(),
                remote_file(
                    "research/note7.markdown",
                    "9",
                    9,
                    None,
                    theirs,
                    Some("s5new5"),
                ),
            ),
        ]),
        complete: true,
    };
    for first_sync in [false, true] {
        let plan = run(
            &state,
            &local,
            &remote,
            &PlanCtx {
                first_sync,
                ..ctx()
            },
            &bytes,
        );
        assert!(plan.apply.ops.is_empty());
        assert!(plan.push.is_empty());
        assert!(plan.hold.contains(&(key.clone(), Hold::Unplaced)));
        assert!(
            plan.notices
                .iter()
                .any(|notice| notice.key.as_ref() == Some(&key)
                    && notice.kind == KeyKind::OccupiedTarget)
        );
        assert!(
            plan.pending.iter().any(|(k, p)| {
                k == &key && p.version.as_str() == "9" && p.hold == Some(PendingHold::Frozen)
            }),
            "first_sync={first_sync}: {:?}",
            plan.pending
        );
    }
}

#[test]
fn a_held_file_takes_the_remote_path_and_bytes() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            remote_file(
                "manuscript/b.md",
                "2",
                2,
                Some(stamp(1)),
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.repeating.insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(has_op(&plan, "write"), "held takes theirs");
    assert!(plan.push.is_empty(), "held pushes nothing");
}

#[test]
fn a_held_file_loses_to_a_newer_file_elsewhere_by_a_rename() {
    let vault = vault();
    let broken = b"---\nid: s1scene1\ntitle: [\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let ident = || Ident::parse("s1scene1").expect("an id");
    let key = vault.key_of("manuscript/a.md", &IdentOf::Id(ident()));
    let state = state_with(vec![(
        key.clone(),
        tomb_entry("manuscript/a.md", "1", 1, Some("s1scene1")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/b.md",
                "2",
                2,
                Some(stamp(1)),
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    for at in ["manuscript/a.md", "manuscript/moved.md"] {
        let (local, bytes) = view(vec![(
            at,
            broken,
            IdentOf::Unparseable {
                ident: Some(ident()),
            },
        )]);
        let plan = run(&state, &local, &remote, &ctx(), &bytes);
        assert!(has_op(&plan, "copy"), "ours is kept as a copy ({at})");
        assert!(
            plan.apply.ops.iter().any(|op| matches!(
                op,
                ApplyOp::Rename { from, to, .. } if from == at && to == "manuscript/b.md"
            )),
            "ours goes to theirs' path ({at}): {:?}",
            plan.apply.ops
        );
        assert!(
            plan.apply.ops.iter().any(|op| matches!(
                op,
                ApplyOp::Write { path, expect: Expect::Is(hash), .. }
                    if path == "manuscript/b.md" && *hash == B3::of(broken)
            )),
            "theirs lands over ours there ({at})"
        );
        assert_eq!(
            stale_by_construction(&plan, &local),
            None,
            "every op finds what it expects ({at})"
        );
        assert!(plan.push.is_empty(), "a held file pushes nothing ({at})");
        assert!(
            plan.hold
                .iter()
                .any(|(k, h)| k == &key && *h == Hold::Unparseable),
            "the key stays held ({at})"
        );
    }
}

#[test]
fn a_held_file_adopts_past_an_occupied_rename() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let moved = b"---\nid: s1scene1\n---\nbody plus an edit\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![
        (
            "manuscript/a.md",
            base,
            IdentOf::Unparseable {
                ident: Ident::parse("s1scene1"),
            },
        ),
        (
            "manuscript/b.md",
            moved,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/b.md",
                "2",
                2,
                Some(stamp(1)),
                base,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.adopt.iter().any(|(k, e)| k == &key
            && e.version == Version::new("2".to_owned())
            && e.path == "manuscript/b.md"),
        "the held adopt lands: {:?}",
        plan.adopt,
    );
    assert!(
        !plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, to, .. }
                if from == "manuscript/a.md" && to == "manuscript/b.md"
        )),
        "the doomed rename is skipped: {:?}",
        plan.apply.ops,
    );
    assert!(
        !has_op(&plan, "write"),
        "no repair write over the broken file: {:?}",
        plan.apply.ops,
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unparseable),
        "the broken file stays held: {:?}",
        plan.hold,
    );
    assert!(
        !plan
            .hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unplaced),
        "nothing waits: {:?}",
        plan.hold,
    );
    assert!(plan.push.is_empty(), "held pushes nothing");
}

#[test]
fn a_held_file_behind_an_occupied_edited_move_waits() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let theirs = b"---\nid: s1scene1\n---\nbody edited elsewhere\n";
    let staying = b"---\nid: s1scene1\n---\nbody plus an edit\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![
        (
            "manuscript/a.md",
            base,
            IdentOf::Unparseable {
                ident: Ident::parse("s1scene1"),
            },
        ),
        (
            "manuscript/b.md",
            staying,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/b.md",
                "2",
                2,
                Some(stamp(1)),
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Write { path, .. } if path == "manuscript/b.md"
        )),
        "no write at the occupied path: {:?}",
        plan.apply.ops,
    );
    assert!(
        plan.adopt.iter().all(|(k, _)| k != &key),
        "the key adopts nothing while it waits: {:?}",
        plan.adopt
            .iter()
            .map(|(k, e)| (k, &e.path))
            .collect::<Vec<_>>()
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unplaced),
        "the key waits: {:?}",
        plan.hold,
    );
    assert!(plan.push.is_empty(), "held pushes nothing");
}

#[test]
fn a_healthy_same_file_waits_behind_an_occupied_target() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let moved = b"---\nid: s1scene1\n---\nbody plus an edit\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![
        (
            "manuscript/a.md",
            base,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            "manuscript/b.md",
            moved,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/b.md",
                "2",
                2,
                Some(stamp(1)),
                base,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unplaced),
        "the healthy move waits: {:?}",
        plan.hold,
    );
    assert!(
        !plan.adopt.iter().any(|(k, _)| k == &key),
        "no adopt without the move: {:?}",
        plan.adopt,
    );
}

#[test]
fn a_held_respelling_onto_its_own_fold_still_renames() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        base,
        IdentOf::Unparseable {
            ident: Ident::parse("s1scene1"),
        },
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/A.md",
                "2",
                2,
                Some(stamp(1)),
                base,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, to, .. }
                if from == "manuscript/a.md" && to == "manuscript/A.md"
        )),
        "the self-vacating respell runs: {:?}",
        plan.apply.ops,
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "and adopts: {:?}",
        plan.adopt,
    );
}

#[test]
fn a_held_adopted_file_freezes_its_old_key() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let path = "manuscript/locked/locked.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            remote_file(path, "1", 1, None, opaque, None),
        )]),
        complete: true,
    };
    let mut held = ctx();
    held.repeating.insert(path.to_owned());
    let plan = run(&state, &local, &remote, &held, &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &old_key && *h == Hold::Frozen),
        "the old key freezes behind the held adopted file: {:?}",
        plan.hold
    );
    assert!(
        plan.push.iter().all(|p| p.key != old_key),
        "no tomb goes while the adopted file is held: {:?}",
        plan.push
    );
    assert!(
        plan.push.iter().all(|p| p.key != new_key),
        "the held create waits too: {:?}",
        plan.push
    );
}

#[test]
fn a_held_hand_typed_rewrite_on_an_incomplete_scan_still_dodges() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1hand11\ntitle: Locked\n---\nHeld.\nMore.\n";
    let path = "manuscript/locked/locked.md";
    let placed = "manuscript/locked/locked-2.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1hand11").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (mut local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Unparseable {
            ident: Some(Ident::parse("s1hand11").expect("an id")),
        },
    )]);
    local.complete = false;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            remote_file(path, "1", 1, None, opaque, None),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push.iter().all(|p| p.key != old_key),
        "no tomb goes on an incomplete scan: {:?}",
        plan.push
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == placed),
        "the hand-typed rewrite still dodges: {:?}",
        plan.push
    );
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, to, .. } if from == path && to == placed
        )),
        "the file moves aside first: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_held_edit_losing_to_a_newer_file_copies_ours() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/a.md",
                "2",
                2,
                Some(stamp(1)),
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let copies_ours = |plan: &Plan| {
        plan.apply.ops.iter().any(|op| {
            matches!(op, ApplyOp::Copy { bytes: Body::Inline(b), origin: crate::local::CopyOrigin::LocalPreserved, .. } if b.as_slice() == ours.as_slice())
        })
    };
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let mut held = ctx();
    held.repeating.insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &held, &bytes);
    assert!(
        copies_ours(&plan),
        "a held edit is copied before theirs lands"
    );
    assert!(has_op(&plan, "write"), "theirs is written");
    assert!(plan.push.is_empty(), "a held file pushes nothing");
    let mut parked = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    parked.parked.insert(
        (key.clone(), crate::model::Lane::Writes),
        crate::state::Park {
            status: 413,
            max: Some(10),
            app: "1.0.0".to_owned(),
        },
    );
    let plan = run(&parked, &local, &remote, &ctx(), &bytes);
    assert!(
        copies_ours(&plan),
        "a parked edit is copied before theirs lands"
    );
    assert!(has_op(&plan, "write"), "theirs is written");
}

#[test]
fn a_held_file_at_a_tomb_entry_never_wins() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        tomb_entry("manuscript/a.md", "1", 1, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let mut held = ctx();
    held.repeating.insert("manuscript/a.md".to_owned());
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "2", 2, None, theirs, Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &held, &bytes);
    assert!(plan.push.is_empty(), "a held file never wins a clash");
    assert!(has_op(&plan, "write"), "theirs is written");
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Copy { bytes: Body::Inline(b), origin: crate::local::CopyOrigin::LocalPreserved, .. } if b.as_slice() == ours.as_slice())),
        "ours is copied"
    );
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "1", 1, stamp(0), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &held, &bytes);
    assert!(plan.push.is_empty(), "a held file is never pushed");
}

#[test]
fn a_held_edit_without_bytes_waits_for_a_newer_tomb() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (local, mut bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    bytes.remove("manuscript/a.md");
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut held = ctx();
    held.repeating.insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &held, &bytes);
    assert!(!has_op(&plan, "copy"), "no copy without our bytes");
    assert!(!has_op(&plan, "remove"), "no remove without our bytes");
    assert!(
        !plan.adopt.iter().any(|(k, _)| k == &key),
        "no adopt without our bytes"
    );
    assert!(
        plan.hold.iter().any(|(k, _)| k == &key),
        "the key waits instead"
    );
    assert!(
        plan.pending.iter().any(|(k, _)| k == &key),
        "the tomb stays pending"
    );
}

#[test]
fn a_wait_behind_a_frozen_key_s_file_names_frozen() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let fresh = b"---\nid: n1newone\n---\nnew\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let squat_key = vault.key_of(
        "manuscript/c.md",
        &IdentOf::Id(Ident::parse("squat001").expect("an id")),
    );
    let new_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("n1newone").expect("an id")),
    );
    let squatter = b"---\nid: squat001\n---\nbody\n";
    let state = state_with(vec![
        (
            key.clone(),
            live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
        ),
        (
            squat_key.clone(),
            live_entry("manuscript/c.md", "1", 2, squatter, Some("squat001")),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "manuscript/a.md",
            base,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            "manuscript/b.md",
            b"---\nid: squat001\nbroken: [\n---\nother\n",
            IdentOf::Unparseable {
                ident: Ident::parse("squat001"),
            },
        ),
        (
            "manuscript/c.md",
            squatter,
            IdentOf::Id(Ident::parse("squat001").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                remote_file(
                    "manuscript/b.md",
                    "2",
                    3,
                    Some(stamp(1)),
                    base,
                    Some("s1scene1"),
                ),
            ),
            (
                squat_key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
            (
                new_key.clone(),
                remote_file("manuscript/a.md", "4", 4, None, fresh, Some("n1newone")),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    let label = |k: &Key| {
        plan.pending
            .iter()
            .find(|(named, _)| named == k)
            .map(|(_, pending)| pending.hold.clone())
    };
    assert_eq!(
        label(&key),
        Some(Some(PendingHold::Frozen)),
        "the mover waits Frozen behind the broken twin"
    );
    assert!(
        !has_op(&plan, "write"),
        "the newcomer still waits: {:?}",
        plan.apply.ops
    );
    assert_eq!(
        label(&new_key),
        Some(Some(PendingHold::Frozen)),
        "the newcomer behind the frozen mover's file names Frozen too"
    );
}

#[test]
fn an_unparseable_hold_names_its_wait() {
    let vault = vault();
    let synced = b"---\nid: \"simid01\" # keep\n---\nbody\n";
    let rewritten = b"---\nid: \"simid02\" # keep\n---\nbody\n";
    let old_key = vault.key_of(
        "manuscript/ch1/scene1.md",
        &IdentOf::Id(Ident::parse("simid01").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry("manuscript/ch1/scene1.md", "1", 1, synced, Some("simid01")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/ch1/scene1.md",
        rewritten,
        IdentOf::Id(Ident::parse("simid02").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            remote_file(
                "manuscript/ch1/scene1.md",
                "9",
                9,
                None,
                b"---\nid: simid01\n---\nnew body\n",
                Some("simid01"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.origins
        .insert("manuscript/ch1/scene1.md".to_owned(), SchedOrigin::Other);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &old_key && *h == Hold::Unparseable),
        "the old key holds: {:?}",
        plan.hold
    );
    let row = plan.pending.iter().find(|(k, _)| k == &old_key);
    assert!(
        row.is_some_and(
            |(_, p)| p.version.as_str() == "9" && matches!(p.hold, Some(PendingHold::Unparseable))
        ),
        "the wait names its hold: {row:?}"
    );
}
