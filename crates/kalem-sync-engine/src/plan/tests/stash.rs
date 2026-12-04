use super::*;

#[test]
fn a_stale_report_on_an_incomplete_scan_still_dodges() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1other1\ntitle: Locked\n---\nHeld.\nMore.\n";
    let path = "manuscript/locked/locked.md";
    let placed = "manuscript/locked/locked-2.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let other_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1other1").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (mut local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Id(Ident::parse("s1other1").expect("an id")),
    )]);
    local.complete = false;
    local.adopted.push(AdoptedFile {
        path: path.to_owned(),
        id: "s1scene1".to_owned(),
        before: B3::of(opaque),
    });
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
        "the stale report fast-tombs nothing: {:?}",
        plan.push
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == other_key && p.reason == PushReason::Create && p.path == placed),
        "the rewritten file still dodges: {:?}",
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
fn a_stale_adoption_report_names_nothing() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1other1\ntitle: Locked\n---\nHeld.\nMore.\n";
    let path = "manuscript/locked/locked.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (mut local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Id(Ident::parse("s1other1").expect("an id")),
    )]);
    local.adopted.push(AdoptedFile {
        path: path.to_owned(),
        id: "s1scene1".to_owned(),
        before: B3::of(opaque),
    });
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
        "the stale report fast-tombs nothing: {:?}",
        plan.push
    );
}

#[test]
fn a_swap_stashes_its_victim_under_its_key_id() {
    let vault = vault();
    let a_bytes = b"---\nid: s1scene1\n---\nbody a\n";
    let b_bytes = b"---\nid: s2scene2\n---\nbody b\n";
    let a_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let b_key = vault.key_of(
        "manuscript/b.md",
        &IdentOf::Id(Ident::parse("s2scene2").expect("an id")),
    );
    let state = state_with(vec![
        (
            a_key.clone(),
            live_entry("manuscript/a.md", "1", 1, a_bytes, Some("s1scene1")),
        ),
        (
            b_key.clone(),
            live_entry("manuscript/b.md", "1", 2, b_bytes, Some("s2scene2")),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "manuscript/a.md",
            a_bytes,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            "manuscript/b.md",
            b_bytes,
            IdentOf::Id(Ident::parse("s2scene2").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                a_key.clone(),
                remote_file(
                    "manuscript/b.md",
                    "2",
                    3,
                    Some(stamp(1)),
                    a_bytes,
                    Some("s1scene1"),
                ),
            ),
            (
                b_key.clone(),
                remote_file(
                    "manuscript/a.md",
                    "2",
                    4,
                    Some(stamp(2)),
                    b_bytes,
                    Some("s2scene2"),
                ),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    let renames: Vec<(String, String)> = plan
        .apply
        .ops
        .iter()
        .filter_map(|op| match op {
            ApplyOp::Rename { from, to, .. } => Some((from.clone(), to.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(renames.len(), 3, "a swap stashes one member: {renames:?}");
    let stash = format!(".kalem/kept/stash/{}", a_key.id());
    assert_eq!(
        renames[0],
        ("manuscript/a.md".to_owned(), stash.clone()),
        "the victim goes to its key's stash: {renames:?}"
    );
    assert_eq!(
        renames[2],
        (stash, "manuscript/b.md".to_owned()),
        "the stash renames in last: {renames:?}"
    );
}

#[test]
fn a_parked_stash_still_unstashes_first_with_nothing_else_for_its_key() {
    let vault = vault();
    let a_bytes = b"---\nid: s1scene1\n---\nbody a\n";
    let edited = b"---\nid: s1scene1\n---\nbody a plus\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, a_bytes, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![]);
    local.stashes.insert(key.clone(), B3::of(edited));
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/a.md",
                "2",
                2,
                Some(stamp(1)),
                edited,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let stash = format!(".kalem/kept/stash/{}", key.id());
    for parked in [
        BTreeSet::from([stash.clone(), "manuscript/a.md".to_owned()]),
        BTreeSet::from([stash.clone()]),
    ] {
        let ctx = PlanCtx {
            apply_failed_cooldown: parked.clone(),
            vanish_candidates: BTreeSet::from([key.clone()]),
            ..PlanCtx::default()
        };
        let plan = run(&state, &local, &remote, &ctx, &bytes);
        assert_eq!(
            plan.apply.ops.len(),
            1,
            "parked {parked:?}: one op: {:?}",
            plan.apply.ops
        );
        assert!(
            matches!(
                &plan.apply.ops[0],
                ApplyOp::Rename { from, to, .. }
                    if from == &stash && to == "manuscript/a.md"
            ),
            "parked {parked:?}: the op is the unstash: {:?}",
            plan.apply.ops
        );
        assert!(
            plan.push.iter().all(|p| p.key != key),
            "parked {parked:?}: no push for the stashed key: {:?}",
            plan.push
        );
        assert!(
            plan.hold
                .iter()
                .any(|(k, h)| k == &key && *h == Hold::Unplaced),
            "parked {parked:?}: the key waits: {:?}",
            plan.hold
        );
        assert!(
            plan.notices.iter().any(|n| n.key.as_ref() == Some(&key)),
            "parked {parked:?}: the wait carries a notice: {:?}",
            plan.notices
        );
    }
}

#[test]
fn a_stashed_key_at_an_equal_remote_sends_no_tomb() {
    let vault = vault();
    let a_bytes = b"---\nid: s1scene1\n---\nbody a\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, a_bytes, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![]);
    local.stashes.insert(key.clone(), B3::of(a_bytes));
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), same("1"))]),
        complete: true,
    };
    let ctx = PlanCtx {
        vanish_candidates: BTreeSet::from([key.clone()]),
        ..PlanCtx::default()
    };
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.is_empty(),
        "no tomb for the stashed file: {:?}",
        plan.push
    );
    let stash = format!(".kalem/kept/stash/{}", key.id());
    assert_eq!(
        plan.apply.ops.len(),
        1,
        "only the unstash: {:?}",
        plan.apply.ops
    );
    assert!(
        matches!(
            &plan.apply.ops[0],
            ApplyOp::Rename { from, to, .. }
                if from == &stash && to == "manuscript/a.md"
        ),
        "the op is the unstash: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_parked_stash_behind_an_occupied_target_lands_at_a_free_name() {
    let vault = vault();
    let a_bytes = b"---\nid: s1scene1\n---\nbody a\n";
    let squat = b"---\nid: s9other90\n---\nsquatter\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, a_bytes, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![(
        "manuscript/a.md",
        squat,
        IdentOf::Id(Ident::parse("s9other90").expect("an id")),
    )]);
    local.stashes.insert(key.clone(), B3::of(a_bytes));
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/a.md",
                "2",
                2,
                Some(stamp(1)),
                a_bytes,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let stash = format!(".kalem/kept/stash/{}", key.id());
    let ctx = PlanCtx {
        apply_failed_cooldown: BTreeSet::from([stash.clone()]),
        ..PlanCtx::default()
    };
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, to, .. }
                if from == &stash && to == "manuscript/a-2.md"
        )),
        "the stash lands at a free name: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().all(|p| p.key != key),
        "no push for the stashed key: {:?}",
        plan.push
    );
}

#[test]
fn a_retry_stashes_its_blocked_source_first() {
    let vault = vault();
    let a_bytes = b"---\nid: s1scene1\n---\nbody a\n";
    let b_bytes = b"---\nid: s2scene2\n---\nbody b\n";
    let a_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let b_key = vault.key_of(
        "manuscript/b.md",
        &IdentOf::Id(Ident::parse("s2scene2").expect("an id")),
    );
    let state = state_with(vec![
        (
            a_key.clone(),
            live_entry("manuscript/a.md", "1", 1, a_bytes, Some("s1scene1")),
        ),
        (
            b_key.clone(),
            live_entry("manuscript/b.md", "1", 2, b_bytes, Some("s2scene2")),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "manuscript/a.md",
            a_bytes,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            "manuscript/b.md",
            b_bytes,
            IdentOf::Id(Ident::parse("s2scene2").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                a_key.clone(),
                remote_file(
                    "manuscript/b.md",
                    "2",
                    3,
                    Some(stamp(1)),
                    a_bytes,
                    Some("s1scene1"),
                ),
            ),
            (
                b_key.clone(),
                remote_file(
                    "manuscript/a.md",
                    "2",
                    4,
                    Some(stamp(2)),
                    b_bytes,
                    Some("s2scene2"),
                ),
            ),
        ]),
        complete: true,
    };
    let ctx = PlanCtx {
        blocked_sources: BTreeSet::from(["manuscript/b.md".to_owned()]),
        ..PlanCtx::default()
    };
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    let renames: Vec<(String, String)> = plan
        .apply
        .ops
        .iter()
        .filter_map(|op| match op {
            ApplyOp::Rename { from, to, .. } => Some((from.clone(), to.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(renames.len(), 3, "a swap stashes one member: {renames:?}");
    let stash = format!(".kalem/kept/stash/{}", b_key.id());
    assert_eq!(
        renames[0],
        ("manuscript/b.md".to_owned(), stash.clone()),
        "the blocked source stashes first: {renames:?}"
    );
    assert_eq!(
        renames[2],
        (stash, "manuscript/a.md".to_owned()),
        "the stash renames in last: {renames:?}"
    );
}

#[test]
fn order_renames_stashes_a_blocked_source_first() {
    let a = B3::of(b"a");
    let b = B3::of(b"b");
    let pair = vec![
        ("a.md".to_owned(), "b.md".to_owned(), a),
        ("b.md".to_owned(), "a.md".to_owned(), b),
    ];
    let (ordered, _) = batch::order_renames(
        &pair,
        &BTreeMap::new(),
        &BTreeSet::from(["b.md".to_owned()]),
    );
    assert_eq!(ordered.len(), 3, "a swap stashes one member: {ordered:?}");
    assert_eq!(
        ordered[0].0, "b.md",
        "the blocked source stashes first: {ordered:?}"
    );
    let (ordered, _) = batch::order_renames(
        &pair,
        &BTreeMap::new(),
        &BTreeSet::from(["z.md".to_owned()]),
    );
    assert_eq!(
        ordered[0].0, "a.md",
        "no blocked member, the smallest stashes: {ordered:?}"
    );
}

#[test]
fn order_renames_stashes_a_blocked_source_first_in_a_cycle_of_three() {
    let a = B3::of(b"a");
    let b = B3::of(b"b");
    let c = B3::of(b"c");
    let trio = vec![
        ("a.md".to_owned(), "b.md".to_owned(), a),
        ("b.md".to_owned(), "c.md".to_owned(), b),
        ("c.md".to_owned(), "a.md".to_owned(), c),
    ];
    let (ordered, _) = batch::order_renames(
        &trio,
        &BTreeMap::new(),
        &BTreeSet::from(["b.md".to_owned()]),
    );
    assert_eq!(
        ordered.len(),
        4,
        "a cycle of three stashes one member: {ordered:?}"
    );
    assert_eq!(
        ordered[0].0, "b.md",
        "the blocked source stashes first: {ordered:?}"
    );
    assert!(
        ordered[0].1.starts_with(".kalem/kept/stash/"),
        "the first hop goes to the stash: {ordered:?}"
    );
    assert_eq!(
        ordered[3].1, "c.md",
        "the stash renames in last to the victim's target: {ordered:?}"
    );
}

#[test]
fn l35_an_unstash_cannot_adopt_a_newer_remote_move_at_the_old_path() {
    let source = "manuscript/a.md";
    let moved = "manuscript/b.md";
    let body = b"---\nid: s1scene1\n---\nsame bytes\n";
    let ident = IdentOf::Id(Ident::parse("s1scene1").unwrap());
    let key = vault().key_of(source, &ident);
    let mut state = state_with(vec![(
        key.clone(),
        live_entry(source, "1", 1, body, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![]);
    local.stashes.insert(key.clone(), B3::of(body));
    let moved_object = remote_file(moved, "2", 2, Some(stamp(1)), body, Some("s1scene1"));
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), moved_object)]),
        complete: true,
    };
    let planned = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(matches!(planned.apply.ops.as_slice(), [ApplyOp::Rename { to, .. }] if to == source));
    assert!(planned.applying.is_empty());
    state.applying.extend(planned.applying);
    let (local, bytes) = view(vec![(source, body, ident)]);
    let replay = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !replay
            .adopt
            .iter()
            .any(|(owner, entry)| owner == &key && entry.path == source)
    );
    assert!(
        replay.apply.ops.iter().any(
            |op| matches!(op, ApplyOp::Rename { from, to, .. } if from == source && to == moved)
        )
    );
}
