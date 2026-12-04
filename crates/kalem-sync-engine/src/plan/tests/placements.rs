use super::*;

const L32_ENTRY: &str = "manuscript/a.md";
const L32_PLACED: &str = "manuscript/a-2.md";
const L32_ID: &str = "s1scene1";
const L32_BASE: &[u8] = b"---\nid: s1scene1\n---\nbase\n";
const L32_EDIT: &[u8] = b"---\nid: s1scene1\n---\nlocal edit\n";
const L32_REMOTE: &[u8] = b"---\nid: s1scene1\n---\nremote edit\n";

fn l32_remote_file(path: &str, body: &[u8]) -> RemoteObject {
    remote_file(path, "2", 2, Some(stamp(1)), body, Some(L32_ID))
}

fn l32_same_version() -> RemoteObject {
    let mut object = remote_file(L32_ENTRY, "1", 1, None, L32_BASE, Some(L32_ID));
    if let RemoteObject::File { meta, .. } = &mut object {
        meta.stamp = stamp(1);
    }
    object
}

fn l32_placed_state(ours: &[u8], key: &Key) -> SyncState {
    let mut state = state_with(vec![(
        key.clone(),
        live_entry(L32_ENTRY, "1", 1, L32_BASE, Some(L32_ID)),
    )]);
    state.applying.insert(
        key.clone(),
        Applying {
            version: Version::new("1".to_owned()),
            stamp: stamp(1),
            states: [L32_ENTRY, L32_PLACED]
                .map(|path| (path.to_owned(), Some(B3::of(ours))))
                .to_vec(),
            place: true,
        },
    );
    state
}

fn l32_placement_plan(ours: &[u8], object: RemoteObject, collision: bool, ctx: &PlanCtx) -> Plan {
    let ident = IdentOf::Id(Ident::parse(L32_ID).expect("an id"));
    let key = vault().key_of(L32_ENTRY, &ident);
    let mut state = l32_placed_state(ours, &key);
    let mut files = vec![(L32_PLACED, ours, ident)];
    let mut objects = BTreeMap::from([(key, object)]);
    let mut ctx = ctx.clone();
    if collision {
        let winner = vault().key_of(L32_ENTRY, &IdentOf::NoId);
        let body = b"other file";
        state
            .entries
            .insert(winner.clone(), live_entry(L32_ENTRY, "9", 9, body, None));
        objects.insert(winner, remote_file(L32_ENTRY, "9", 9, None, body, None));
        files.push((L32_ENTRY, body, IdentOf::NoId));
        ctx.now = Millis::from_u64(61_000);
        ctx.collisions
            .insert(layout::file_collision(L32_ENTRY), Millis::from_u64(0));
    }
    let (local, bytes) = view(files);
    let remote = RemoteView {
        objects,
        complete: true,
    };
    run(&state, &local, &remote, &ctx, &bytes)
}

#[test]
fn l32_placement_edit_clashes_and_stays_live() {
    let plan = l32_placement_plan(
        L32_EDIT,
        l32_remote_file(L32_PLACED, L32_REMOTE),
        false,
        &ctx(),
    );
    assert_copy(&plan, crate::local::CopyOrigin::OtherClash, L32_REMOTE);
    assert_eq!(
        plan.apply.ops.len(),
        1,
        "the copy leaves the live file alone"
    );
    let [push] = plan.push.as_slice() else {
        panic!("expected a clash push, got {:?}", plan.push);
    };
    assert_eq!(push.reason, PushReason::Clash);
    assert_eq!(push.path, L32_PLACED);
    assert_eq!(push.blake3, Some(B3::of(L32_EDIT)));
    assert_eq!(push.cond, Cond::IfMatch(Version::new("2".to_owned())));
}

#[test]
fn l32_placement_edit_pushes_against_the_same_version() {
    let plan = l32_placement_plan(L32_EDIT, l32_same_version(), true, &ctx());
    assert!(plan.apply.ops.is_empty());
    let [push] = plan.push.as_slice() else {
        panic!("expected an edit push, got {:?}", plan.push);
    };
    assert_eq!(push.reason, PushReason::Edit);
    assert_eq!(push.path, L32_PLACED);
    assert_eq!(push.blake3, Some(B3::of(L32_EDIT)));
    assert_eq!(push.cond, Cond::IfMatch(Version::new("1".to_owned())));
}

#[test]
fn l32_placement_held_edit_is_copied_before_the_remote_write() {
    let mut ctx = ctx();
    ctx.repeating.insert(L32_PLACED.to_owned());
    let plan = l32_placement_plan(
        L32_EDIT,
        l32_remote_file(L32_ENTRY, L32_REMOTE),
        false,
        &ctx,
    );
    assert_copy(&plan, crate::local::CopyOrigin::LocalPreserved, L32_EDIT);
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [
            ApplyOp::Copy { .. },
            ApplyOp::Rename { .. },
            ApplyOp::Write { path, bytes, expect: Expect::Is(hash) },
        ] if path == L32_ENTRY && bytes.bytes() == L32_REMOTE && *hash == B3::of(L32_EDIT)
    ));
    assert!(plan.push.is_empty());
    assert!(plan.hold.iter().any(|(_, hold)| *hold == Hold::Repeating));
}

#[test]
fn l32_placement_with_base_bytes_takes_the_remote_without_a_copy() {
    let plan = l32_placement_plan(
        L32_BASE,
        l32_remote_file(L32_ENTRY, L32_REMOTE),
        false,
        &ctx(),
    );
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [
            ApplyOp::Rename { .. },
            ApplyOp::Write { path, bytes, expect: Expect::Is(hash) },
        ] if path == L32_ENTRY && bytes.bytes() == L32_REMOTE && *hash == B3::of(L32_BASE)
    ));
    assert!(plan.push.is_empty());

    let unchanged = l32_placement_plan(L32_BASE, l32_same_version(), false, &ctx());
    assert!(unchanged.apply.ops.is_empty());
    assert!(unchanged.push.is_empty());
}

fn l32_respelled_placement_plan(ours: &[u8]) -> Plan {
    let source = "manuscript/ch1/scene3.md";
    let placed = "manuscript/ch1/scene3-2.md";
    let target = "manuscript/CH1/scene3-2.md";
    let key = vault().key_of(source, &IdentOf::Id(Ident::parse(L32_ID).unwrap()));
    let mut state = state_with(vec![(
        key.clone(),
        live_entry(source, "1", 1, L32_BASE, Some(L32_ID)),
    )]);
    let broken = b"---\nid: s1scene1\n---\nbroken\xff\n";
    state.applying.insert(
        key.clone(),
        Applying {
            version: Version::new("1".to_owned()),
            stamp: stamp(1),
            states: vec![
                (source.to_owned(), Some(B3::of(ours))),
                (placed.to_owned(), Some(B3::of(ours))),
                (source.to_owned(), None),
                (source.to_owned(), Some(B3::of(broken))),
            ],
            place: true,
        },
    );
    let (local, bytes) = view(vec![
        (
            source,
            broken,
            IdentOf::Unparseable {
                ident: Ident::parse(L32_ID),
            },
        ),
        (placed, ours, IdentOf::Id(Ident::parse(L32_ID).unwrap())),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), l32_remote_file(target, L32_REMOTE))]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.adopt
            .iter()
            .any(|(k, entry)| k == &key && entry.path == target)
    );
    plan
}

#[test]
fn l32_placed_base_is_the_holder_over_a_broken_duplicate() {
    let plan = l32_respelled_placement_plan(L32_BASE);
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [ApplyOp::Rename { from, to, expect }, ApplyOp::Write { path, bytes, .. }]
            if from == "manuscript/ch1/scene3-2.md" && to == "manuscript/CH1/scene3-2.md"
                && *expect == B3::of(L32_BASE) && path == to && bytes.bytes() == L32_REMOTE
    ));
    assert!(plan.push.is_empty());
}

#[test]
fn l32_placed_edit_is_the_holder_over_a_broken_duplicate() {
    let plan = l32_respelled_placement_plan(L32_EDIT);
    assert_copy(&plan, crate::local::CopyOrigin::OtherClash, L32_REMOTE);
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [ApplyOp::Copy { .. }, ApplyOp::Rename { from, to, expect }]
            if from == "manuscript/ch1/scene3-2.md" && to == "manuscript/CH1/scene3-2.md"
                && *expect == B3::of(L32_EDIT)
    ));
    let [push] = plan.push.as_slice() else {
        panic!("expected a clash push, got {:?}", plan.push);
    };
    assert_eq!(push.reason, PushReason::Clash);
    assert_eq!(push.path, "manuscript/CH1/scene3-2.md");
    assert_eq!(push.blake3, Some(B3::of(L32_EDIT)));
    assert_eq!(push.cond, Cond::IfMatch(Version::new("2".to_owned())));
}

#[test]
fn l32_stale_dodge_returns_to_the_current_layout_before_an_edit_push() {
    let plan = l32_placement_plan(L32_EDIT, l32_same_version(), false, &ctx());
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [ApplyOp::Rename { from, to, expect }]
            if from == L32_PLACED && to == L32_ENTRY && *expect == B3::of(L32_EDIT)
    ));
    let [push] = plan.push.as_slice() else {
        panic!("expected an edit push, got {:?}", plan.push);
    };
    assert_eq!(push.path, L32_ENTRY);
    assert_eq!(push.blake3, Some(B3::of(L32_EDIT)));
    assert!(matches!(plan.applying.as_slice(), [(_, record)] if record.place));
}

#[test]
fn l32_a_placement_is_not_a_writer_move_against_a_remote_edit() {
    let remote = l32_remote_file(L32_ENTRY, L32_REMOTE);
    let plan = l32_placement_plan(L32_EDIT, remote, false, &ctx());
    assert_copy(&plan, crate::local::CopyOrigin::OtherClash, L32_REMOTE);
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [ApplyOp::Copy { .. }, ApplyOp::Rename { from, to, expect }]
            if from == L32_PLACED && to == L32_ENTRY && *expect == B3::of(L32_EDIT)
    ));
    let [push] = plan.push.as_slice() else {
        panic!("expected a clash push, got {:?}", plan.push);
    };
    assert_eq!(push.path, L32_ENTRY);
    assert_eq!(push.blake3, Some(B3::of(L32_EDIT)));
}

fn l33_reload(after_rename: bool, remote: Option<RemoteObject>) -> Plan {
    let ident = IdentOf::Id(Ident::parse(L32_ID).expect("an id"));
    let key = vault().key_of(L32_ENTRY, &ident);
    let mut state = l32_placed_state(L32_EDIT, &key);
    let before = l32_placement_plan(
        L32_EDIT,
        l32_remote_file(L32_ENTRY, L32_REMOTE),
        false,
        &ctx(),
    );
    let [(_, receipt)] = before.applying.as_slice() else {
        panic!("expected a rename receipt");
    };
    state.applying.insert(key.clone(), receipt.clone());
    let path = if after_rename { L32_ENTRY } else { L32_PLACED };
    let (local, bytes) = view(vec![(path, L32_EDIT, ident)]);
    let remote = RemoteView {
        complete: remote.is_some(),
        objects: remote
            .into_iter()
            .map(|object| (key.clone(), object))
            .collect(),
    };
    run(&state, &local, &remote, &ctx(), &bytes)
}

#[test]
fn l33_before_the_rename_the_same_remote_version_still_clashes() {
    let plan = l33_reload(false, Some(l32_remote_file(L32_ENTRY, L32_REMOTE)));
    assert_copy(&plan, crate::local::CopyOrigin::OtherClash, L32_REMOTE);
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [ApplyOp::Copy { .. }, ApplyOp::Rename { from, to, expect }]
            if from == L32_PLACED && to == L32_ENTRY && *expect == B3::of(L32_EDIT)
    ));
    let [push] = plan.push.as_slice() else {
        panic!("expected the preserved edit to push");
    };
    assert_eq!(push.blake3, Some(B3::of(L32_EDIT)));
    assert_eq!(push.cond, Cond::IfMatch(Version::new("2".to_owned())));
}

#[test]
fn l33_after_the_rename_without_a_fetch_the_edit_is_still_pending() {
    let plan = l33_reload(true, None);
    assert!(plan.adopt.is_empty());
    assert!(plan.apply.ops.is_empty());
    let [push] = plan.push.as_slice() else {
        panic!("expected an edit against the last known base");
    };
    assert_eq!(push.path, L32_ENTRY);
    assert_eq!(push.blake3, Some(B3::of(L32_EDIT)));
    assert_eq!(push.cond, Cond::IfMatch(Version::new("1".to_owned())));
}

#[test]
fn l33_after_the_rename_the_fetched_version_must_match_the_carried_bytes_to_adopt() {
    let plan = l33_reload(true, Some(l32_remote_file(L32_ENTRY, L32_REMOTE)));
    assert_copy(&plan, crate::local::CopyOrigin::OtherClash, L32_REMOTE);
    assert_eq!(plan.push[0].blake3, Some(B3::of(L32_EDIT)));

    let plan = l33_reload(true, Some(l32_remote_file(L32_ENTRY, L32_EDIT)));
    assert!(plan.apply.ops.is_empty());
    assert!(plan.push.is_empty());
    assert!(matches!(plan.adopt.as_slice(), [(_, entry)]
        if entry.version == Version::new("2".to_owned())
            && matches!(entry.base, Base::Live { blake3, .. } if blake3 == B3::of(L32_EDIT))));
}

#[test]
fn l33_after_the_rename_a_newer_remote_version_still_clashes() {
    let latest = b"---\nid: s1scene1\n---\nnewer remote edit\n";
    let object = remote_file(L32_ENTRY, "3", 3, Some(stamp(2)), latest, Some(L32_ID));
    let plan = l33_reload(true, Some(object));
    assert_copy(&plan, crate::local::CopyOrigin::OtherClash, latest);
    assert!(matches!(plan.apply.ops.as_slice(), [ApplyOp::Copy { .. }]));
    let [push] = plan.push.as_slice() else {
        panic!("expected the preserved edit to push");
    };
    assert_eq!(push.blake3, Some(B3::of(L32_EDIT)));
    assert_eq!(push.cond, Cond::IfMatch(Version::new("3".to_owned())));
}

#[test]
fn l33_a_tomb_at_the_dodge_path_does_not_own_the_return_rename() {
    let ident = IdentOf::Id(Ident::parse(L32_ID).expect("an id"));
    let key = vault().key_of(L32_ENTRY, &ident);
    let mut state = l32_placed_state(L32_EDIT, &key);
    let tomb_key = vault().key_of(L32_PLACED, &IdentOf::NoId);
    let mut tomb = live_entry(L32_PLACED, "2", 2, b"old file", None);
    tomb.base = Base::Tomb;
    state.entries.insert(tomb_key, tomb);
    let (local, bytes) = view(vec![(L32_PLACED, L32_EDIT, ident)]);
    let remote = RemoteView {
        complete: true,
        objects: BTreeMap::from([(key.clone(), l32_same_version())]),
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [ApplyOp::Rename { from, to, .. }] if from == L32_PLACED && to == L32_ENTRY
    ));
    assert!(
        matches!(plan.applying.as_slice(), [(owner, receipt)] if *owner == key && receipt.place)
    );
}

#[test]
fn l33_a_dodged_edit_waits_for_the_live_entry_at_its_destination() {
    let ident = IdentOf::Id(Ident::parse(L32_ID).expect("an id"));
    let key = vault().key_of(L32_ENTRY, &ident);
    let mut state = l32_placed_state(L32_EDIT, &key);
    let blocker = vault().key_of(L32_ENTRY, &IdentOf::NoId);
    state.entries.insert(
        blocker.clone(),
        live_entry(L32_ENTRY, "1", 1, b"another file", None),
    );
    let (local, bytes) = view(vec![(L32_PLACED, L32_EDIT, ident)]);
    let remote = RemoteView {
        complete: true,
        objects: BTreeMap::from([
            (key.clone(), l32_same_version()),
            (blocker, remote_tomb(L32_ENTRY, "2", 2, stamp(1), None)),
        ]),
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(!has_op(&plan, "rename"), "{:?}", plan.apply.ops);
    assert!(plan.push.iter().all(|push| push.key != key));
    assert!(plan.hold.contains(&(key, Hold::Unplaced)));
}

#[test]
fn l32_a_placement_eol_flip_does_not_resurrect_a_tomb() {
    let normalised = b"---\r\nid: s1scene1\r\n---\r\nbase\r\n";
    let tomb = remote_tomb(L32_ENTRY, "2", 2, stamp(1), Some(L32_ID));
    let plan = l32_placement_plan(normalised, tomb, false, &ctx());
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [ApplyOp::Remove { path, expect, .. }]
            if path == L32_PLACED && *expect == B3::of(normalised)
    ));
    assert!(plan.push.is_empty());
    assert!(matches!(plan.adopt.as_slice(), [(_, entry)] if matches!(entry.base, Base::Tomb)));
}

#[test]
fn l32_a_newer_version_with_base_bytes_cannot_hide_a_local_edit() {
    let remote = l32_remote_file(L32_ENTRY, L32_BASE);
    let plan = l32_placement_plan(L32_EDIT, remote, false, &ctx());
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [ApplyOp::Rename { from, to, expect }]
            if from == L32_PLACED && to == L32_ENTRY && *expect == B3::of(L32_EDIT)
    ));
    let [push] = plan.push.as_slice() else {
        panic!(
            "expected an edit over the adopted version, got {:?}",
            plan.push
        );
    };
    assert_eq!(push.path, L32_ENTRY);
    assert_eq!(push.blake3, Some(B3::of(L32_EDIT)));
    assert_eq!(push.cond, Cond::IfMatch(Version::new("2".to_owned())));
}

#[test]
fn l32_a_received_layout_write_recovers_as_a_received_version() {
    let ident = IdentOf::Id(Ident::parse(L32_ID).expect("an id"));
    let key = vault().key_of(L32_ENTRY, &ident);
    let state = state_with(vec![(
        key.clone(),
        live_entry(L32_ENTRY, "1", 1, L32_BASE, Some(L32_ID)),
    )]);
    let (before, _) = view(vec![(L32_ENTRY, L32_BASE, ident.clone())]);
    let (after, _) = view(vec![(L32_PLACED, L32_REMOTE, ident)]);
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), l32_remote_file(L32_ENTRY, L32_REMOTE))]),
        complete: true,
    };
    let ops = [
        ApplyOp::Rename {
            from: L32_ENTRY.to_owned(),
            to: L32_PLACED.to_owned(),
            expect: B3::of(L32_BASE),
        },
        ApplyOp::Write {
            path: L32_PLACED.to_owned(),
            bytes: crate::remote::Body::inline(L32_REMOTE.to_vec()),
            expect: Expect::Is(B3::of(L32_BASE)),
        },
    ];
    let owners = vec![OpOwners::File(OpKeys::single(&key)); 2];
    let adopts = vec![(
        key,
        live_entry(L32_PLACED, "2", 2, L32_REMOTE, Some(L32_ID)),
    )];
    let (records, _) = applying::plan_applying(
        &state,
        &before,
        &remote,
        &ops,
        &owners,
        &BTreeMap::new(),
        &adopts,
        &[],
    );
    let [(_, record)] = records.as_slice() else {
        panic!("expected a record for the received version");
    };
    assert_eq!(record.version, Version::new("2".to_owned()));
    assert!(!record.place);
    assert!(matches!(
        applying::settle(record, &after, false),
        applying::Settled::Adopt
    ));
}

#[test]
fn a_placement_loses_to_a_writer_move_and_to_a_newer_tomb() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let mut state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    state.applying.insert(
        key.clone(),
        Applying {
            version: Version::new("1".to_owned()),
            stamp: stamp(1),
            states: vec![("manuscript/a-2.md".to_owned(), Some(B3::of(base)))],
            place: true,
        },
    );
    let (local, bytes) = view(vec![(
        "manuscript/a-2.md",
        base,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(has_op(&plan, "remove"), "the tomb removes the placed file");
    assert!(
        !has_push(&plan, PushReason::Place),
        "no placement push over a tomb"
    );
}

#[test]
fn a_placement_clears_on_an_equal_adopt_and_on_a_writer_move() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let mut state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    state.applying.insert(
        key.clone(),
        Applying {
            version: Version::new("1".to_owned()),
            stamp: stamp(1),
            states: vec![("manuscript/a-2.md".to_owned(), Some(B3::of(base)))],
            place: true,
        },
    );
    let (local, _) = view(vec![(
        "manuscript/elsewhere.md",
        base,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    assert!(
        crate::plan::applying::placement_cleared_by_writer(
            state.applying.get(&key).expect("a placement"),
            state.entries.get(&key),
            &local,
            &BTreeMap::new(),
            &BTreeMap::new(),
        ),
        "a writer move clears the placement"
    );
    let (local, _) = view(vec![(
        "manuscript/bad<.md",
        base,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    assert!(
        crate::plan::applying::placement_cleared_by_writer(
            state.applying.get(&key).expect("a placement"),
            state.entries.get(&key),
            &local,
            &BTreeMap::new(),
            &BTreeMap::new(),
        ),
        "a held name clears the placement too"
    );
}

#[test]
fn a_trash_split_moves_its_listed_children_and_never_lands_on_a_taken_dir() {
    let vault = vault();
    let fold = |p: &str| crate::crypto::unicode::fold_path(p);
    let obj = |path: &str, id: &str| {
        (
            vault.key_of("x.md", &IdentOf::Id(Ident::parse(id).expect("an id"))),
            crate::plan::types::LayoutObject {
                path: path.to_owned(),
                ident: Ident::parse(id),
                children: Vec::new(),
            },
        )
    };
    let objects = BTreeMap::from([
        obj("trash/name/_folder.yaml", "a1folder"),
        obj("trash/NAME/_folder.yaml", "b1folder"),
        obj("trash/name-2/_folder.yaml", "c1folder"),
    ]);
    let placed = crate::plan::layout_view(&objects);
    assert!(
        placed
            .values()
            .any(|p| p.kind == crate::plan::types::PlaceKind::Split)
    );
    let folds: BTreeSet<String> = placed.values().map(|p| fold(&p.path)).collect();
    assert_eq!(folds.len(), placed.len(), "every key gets its own path");
    let k1 = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1folder").expect("an id")),
    );
    let k2 = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1folder").expect("an id")),
    );
    let (win, lose) = if k1 < k2 {
        ("a1folder", "b1folder")
    } else {
        ("b1folder", "a1folder")
    };
    let win_bytes = format!("id: {win}\n").into_bytes();
    let lose_bytes = format!("id: {lose}\norder:\n  - k1scene1\n").into_bytes();
    let kid_bytes = b"---\nid: k1scene1\n---\nkid\n".to_vec();
    let files = [
        ("trash/name/_folder.yaml", win, win_bytes),
        ("trash/NAME/_folder.yaml", lose, lose_bytes),
        ("trash/NAME/kid.md", "k1scene1", kid_bytes),
    ];
    let mut entries = Vec::new();
    let mut objects = BTreeMap::new();
    for (path, id, content) in &files {
        let key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(id).expect("an id")));
        entries.push((key.clone(), live_entry(path, "1", 1, content, Some(id))));
        objects.insert(
            key,
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: (*path).to_owned(),
                    stamp: stamp(1),
                    base: None,
                    size: content.len() as u64,
                    blake3: B3::of(content),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse(id),
                    rule: 1,
                },
                content: content.clone(),
            },
        );
    }
    let state = state_with(entries);
    let (local, bytes) = view(
        files
            .iter()
            .map(|(p, id, c)| {
                (
                    *p,
                    c.as_slice(),
                    IdentOf::Id(Ident::parse(id).expect("an id")),
                )
            })
            .collect(),
    );
    let remote = RemoteView {
        objects,
        complete: true,
    };
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions.insert(
        crate::plan::layout::file_collision(&fold("trash/name/_folder.yaml")),
        Millis::from_u64(0),
    );
    ctx.collisions.insert(
        crate::plan::layout::dir_collision(&fold("trash/name")),
        Millis::from_u64(0),
    );
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply
            .ops
            .iter()
            .any(|op| matches!(op, ApplyOp::Rename { from, to, .. }
            if from == "trash/NAME/kid.md" && fold(to).starts_with("trash/name-2/"))),
        "the listed child moves with the split folder"
    );
}

#[test]
fn a_settled_folder_spelling_is_placed_while_both_sides_idle() {
    let vault = vault();
    let k1 = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let k2 = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    let (small, big) = if k1 < k2 {
        ("a1scene1", "b1scene1")
    } else {
        ("b1scene1", "a1scene1")
    };
    let key = |id: &str| vault.key_of("x.md", &IdentOf::Id(Ident::parse(id).expect("an id")));
    let small_bytes = format!("---\nid: {small}\n---\na\n").into_bytes();
    let big_bytes = format!("---\nid: {big}\n---\nb\n").into_bytes();
    let same = |path: &str, content: &[u8], ident: &str| RemoteObject::File {
        version: Version::new("1".to_owned()),
        meta: FileMeta {
            path: path.to_owned(),
            stamp: stamp(1),
            base: None,
            size: content.len() as u64,
            blake3: B3::of(content),
            deflate: false,
            blob: None,
            ident: Ident::parse(ident),
            rule: 1,
        },
        content: content.to_vec(),
    };
    let state = state_with(vec![
        (
            key(small),
            live_entry("manuscript/ch1/a.md", "1", 1, &small_bytes, Some(small)),
        ),
        (
            key(big),
            live_entry("manuscript/CH1/b.md", "1", 1, &big_bytes, Some(big)),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "manuscript/ch1/a.md",
            small_bytes.as_slice(),
            IdentOf::Id(Ident::parse(small).expect("an id")),
        ),
        (
            "manuscript/CH1/b.md",
            big_bytes.as_slice(),
            IdentOf::Id(Ident::parse(big).expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (key(small), same("manuscript/ch1/a.md", &small_bytes, small)),
            (key(big), same("manuscript/CH1/b.md", &big_bytes, big)),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions.insert(
        crate::plan::layout::dir_collision(&crate::crypto::unicode::fold_path("manuscript/ch1")),
        Millis::from_u64(0),
    );
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    let place = plan
        .push
        .iter()
        .find(|p| p.key == key(big) && p.reason == PushReason::Place)
        .expect("the minority spelling is placed after the grace");
    assert_eq!(place.path, "manuscript/ch1/b.md");
    assert!(
        plan.apply
            .ops
            .iter()
            .any(|op| matches!(op, ApplyOp::Rename { from, to, .. }
            if from == "manuscript/CH1/b.md" && to == "manuscript/ch1/b.md")),
        "a case-sensitive disk moves the file"
    );
}

#[test]
fn a_reid_onto_a_newer_format_key_freezes_with_no_tomb() {
    let vault = vault();
    let old_content = b"---\nid: oldscene\n---\nbody\n";
    let new_content = b"---\nid: newscene\n---\nbody\n";
    let old_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("oldscene").expect("an id")),
    );
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("newscene").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry("manuscript/a.md", "1", 1, old_content, Some("oldscene")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        new_content,
        IdentOf::Id(Ident::parse("newscene").expect("an id")),
    )]);
    let mut same = remote_file(
        "manuscript/a.md",
        "1",
        1,
        None,
        old_content,
        Some("oldscene"),
    );
    if let RemoteObject::File { meta, .. } = &mut same {
        meta.stamp = stamp(1);
    }
    let remote = RemoteView {
        objects: BTreeMap::from([
            (old_key.clone(), same),
            (
                new_key,
                RemoteObject::NeedsUpdate {
                    version: Version::new("7".to_owned()),
                },
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    ctx.vanish_seen.insert(old_key.clone(), 0);
    ctx.scan_index = 1;
    ctx.origins
        .insert("manuscript/a.md".to_owned(), SchedOrigin::Kalem);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &old_key && *h == Hold::Frozen),
        "the old key freezes behind a newer-format new key"
    );
    assert!(!plan.push.iter().any(|p| p.key == old_key), "no tomb");
}

#[test]
fn a_same_fold_reid_onto_a_needs_update_key_freezes_with_no_tomb() {
    let vault = vault();
    let old_content = b"---\nid: oldscene\n---\nbody\n";
    let new_content = b"---\nid: newscene\n---\nbody\n";
    let old_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("oldscene").expect("an id")),
    );
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("newscene").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry("manuscript/a.md", "1", 1, old_content, Some("oldscene")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        new_content,
        IdentOf::Id(Ident::parse("newscene").expect("an id")),
    )]);
    let mut same = remote_file(
        "manuscript/a.md",
        "1",
        1,
        None,
        old_content,
        Some("oldscene"),
    );
    if let RemoteObject::File { meta, .. } = &mut same {
        meta.stamp = stamp(1);
    }
    let remote = RemoteView {
        objects: BTreeMap::from([
            (old_key.clone(), same),
            (
                new_key,
                RemoteObject::NeedsUpdate {
                    version: Version::new("9".to_owned()),
                },
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    ctx.vanish_seen.insert(old_key.clone(), 0);
    ctx.scan_index = 1;
    ctx.origins
        .insert("manuscript/a.md".to_owned(), SchedOrigin::Kalem);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        !plan.push.iter().any(|p| p.key == old_key),
        "no tomb while the new key can't be pushed"
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &old_key && *h == Hold::Frozen)
    );
}

#[test]
fn a_placement_stays_out_when_the_writer_moved_and_remote_is_same() {
    let vault = vault();
    let content = b"---\nid: s1placed\n---\nbody\n";
    let folder_content = b"id: s1folder\n";
    let key = vault.key_of(
        "manuscript/CH1/scene0.md",
        &IdentOf::Id(Ident::parse("s1placed").expect("an id")),
    );
    let folder_key = vault.key_of(
        "manuscript/ch1/_folder.yaml",
        &IdentOf::Id(Ident::parse("s1folder").expect("an id")),
    );
    let state = state_with(vec![
        (
            key.clone(),
            live_entry(
                "manuscript/CH1/scene0.md",
                "1",
                1,
                content,
                Some("s1placed"),
            ),
        ),
        (
            folder_key.clone(),
            live_entry(
                "manuscript/ch1/_folder.yaml",
                "1",
                1,
                folder_content,
                Some("s1folder"),
            ),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "trash/scene0.md",
            content,
            IdentOf::Id(Ident::parse("s1placed").expect("an id")),
        ),
        (
            "manuscript/ch1/_folder.yaml",
            folder_content,
            IdentOf::Id(Ident::parse("s1folder").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
            (
                folder_key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
        ]),
        complete: true,
    };
    let fold = |p: &str| crate::crypto::unicode::fold_path(p);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions.insert(
        crate::plan::layout::dir_collision(&fold("manuscript/ch1")),
        Millis::from_u64(0),
    );
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        !has_op(&plan, "rename"),
        "the writer's move is not renamed back: {:?}",
        plan.apply.ops
    );
    assert!(
        !has_push(&plan, PushReason::Place),
        "no placement push over a writer's move: {:?}",
        plan.push
    );
    assert!(
        plan.push.iter().any(|p| {
            p.key == key && p.path == "trash/scene0.md" && p.reason == PushReason::Edit
        }),
        "the writer's path pushes: {:?}",
        plan.push
    );
}

#[test]
fn a_placement_that_only_respells_the_writer_s_dir_stays_in() {
    let vault = vault();
    let content = b"---\nid: s1dodge\n---\nbody\n";
    let twin_content = b"---\nbody\n";
    let sib0 = b"---\nid: s1sib0\n---\nbody\n";
    let sib1 = b"---\nid: s1sib1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/ch1/scene3.md",
        &IdentOf::Id(Ident::parse("s1dodge").expect("an id")),
    );
    let twin_key = vault.key_of("manuscript/ch1/scene3.md", &IdentOf::NoId);
    let sib0_key = vault.key_of(
        "manuscript/CH1/scene0.md",
        &IdentOf::Id(Ident::parse("s1sib0").expect("an id")),
    );
    let sib1_key = vault.key_of(
        "manuscript/CH1/scene1.md",
        &IdentOf::Id(Ident::parse("s1sib1").expect("an id")),
    );
    let state = state_with(vec![
        (
            key.clone(),
            live_entry("manuscript/ch1/scene3.md", "1", 1, content, Some("s1dodge")),
        ),
        (
            twin_key.clone(),
            live_entry("manuscript/ch1/scene3.md", "1", 1, twin_content, None),
        ),
        (
            sib0_key.clone(),
            live_entry("manuscript/CH1/scene0.md", "1", 1, sib0, Some("s1sib0")),
        ),
        (
            sib1_key.clone(),
            live_entry("manuscript/CH1/scene1.md", "1", 1, sib1, Some("s1sib1")),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "manuscript/ch1/scene3-2.md",
            content,
            IdentOf::Id(Ident::parse("s1dodge").expect("an id")),
        ),
        ("manuscript/ch1/scene3.md", twin_content, IdentOf::NoId),
        (
            "manuscript/CH1/scene0.md",
            sib0,
            IdentOf::Id(Ident::parse("s1sib0").expect("an id")),
        ),
        (
            "manuscript/CH1/scene1.md",
            sib1,
            IdentOf::Id(Ident::parse("s1sib1").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
            (
                twin_key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
            (
                sib0_key.clone(),
                remote_file(
                    "manuscript/CH1/scene0.md",
                    "1",
                    1,
                    None,
                    sib0,
                    Some("s1sib0"),
                ),
            ),
            (
                sib1_key.clone(),
                remote_file(
                    "manuscript/CH1/scene1.md",
                    "1",
                    1,
                    None,
                    sib1,
                    Some("s1sib1"),
                ),
            ),
        ]),
        complete: true,
    };
    let fold = |p: &str| crate::crypto::unicode::fold_path(p);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions.insert(
        crate::plan::layout::dir_collision(&fold("manuscript/ch1")),
        Millis::from_u64(0),
    );
    ctx.collisions.insert(
        crate::plan::layout::file_collision(&fold("manuscript/ch1/scene3.md")),
        Millis::from_u64(0),
    );
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, to, .. }
                if from == "manuscript/ch1/scene3-2.md" && to == "manuscript/CH1/scene3-2.md"
        )),
        "the respell-follow placement renames: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_placement_onto_another_live_entry_s_path_stays_out() {
    let vault = vault();
    let w_content = b"plain bytes here";
    let m_content = b"---\nid: smblock\\n---\nbody\n";
    let w_key = vault.key_of("Manuscript/ch1/scene3.md", &IdentOf::NoId);
    let m_key = vault.key_of(
        "manuscript/ch1/scene3.md",
        &IdentOf::Id(Ident::parse("smblock").expect("an id")),
    );
    let state = state_with(vec![
        (
            w_key.clone(),
            live_entry("Manuscript/ch1/scene3.md", "1", 1, w_content, None),
        ),
        (
            m_key.clone(),
            live_entry(
                "manuscript/ch1/scene3.md",
                "1",
                1,
                m_content,
                Some("smblock"),
            ),
        ),
    ]);
    let (local, bytes) = view(vec![("Manuscript/ch1/scene3.md", w_content, IdentOf::NoId)]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                w_key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
            (
                m_key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
        ]),
        complete: true,
    };
    let fold = |p: &str| crate::crypto::unicode::fold_path(p);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions.insert(
        crate::plan::layout::dir_collision(&fold("manuscript")),
        Millis::from_u64(0),
    );
    ctx.collisions.insert(
        crate::plan::layout::dir_collision(&fold("manuscript/ch1")),
        Millis::from_u64(0),
    );
    ctx.collisions.insert(
        crate::plan::layout::file_collision(&fold("manuscript/ch1/scene3.md")),
        Millis::from_u64(0),
    );
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        !plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, to, .. }
                if from == "Manuscript/ch1/scene3.md" && to == "manuscript/ch1/scene3.md"
        )),
        "no placement renames onto the live entry path: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().all(|p| p.key != w_key),
        "no placement push goes either: {:?}",
        plan.push.iter().map(|p| &p.path).collect::<Vec<_>>()
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &w_key && *h == Hold::Unplaced),
        "the placement waits Unplaced: {:?}",
        plan.hold
    );
}

#[test]
fn a_placement_across_the_scope_boundary_into_another_key_stays_out() {
    let vault = vault();
    let w_content = b"---\nid: smcross\n---\nbody\n";
    let m_content = b"---\nid: smcross\n---\nbody\n";
    let w_key = vault.key_of("Manuscript/ch1/scene3.md", &IdentOf::NoId);
    let m_key = vault.key_of(
        "manuscript/ch1/other.md",
        &IdentOf::Id(Ident::parse("smcross").expect("an id")),
    );
    assert_ne!(w_key, m_key, "the two keys differ");
    let state = state_with(vec![
        (
            w_key.clone(),
            live_entry("Manuscript/ch1/scene3.md", "1", 1, w_content, None),
        ),
        (
            m_key.clone(),
            live_entry(
                "manuscript/ch1/other.md",
                "1",
                1,
                m_content,
                Some("smcross"),
            ),
        ),
    ]);
    let (local, bytes) = view(vec![("Manuscript/ch1/scene3.md", w_content, IdentOf::Out)]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                w_key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
            (
                m_key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
        ]),
        complete: true,
    };
    let fold = |p: &str| crate::crypto::unicode::fold_path(p);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions.insert(
        crate::plan::layout::dir_collision(&fold("manuscript")),
        Millis::from_u64(0),
    );
    ctx.collisions.insert(
        crate::plan::layout::dir_collision(&fold("manuscript/ch1")),
        Millis::from_u64(0),
    );
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        !plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, to, .. }
                if from == "Manuscript/ch1/scene3.md" && to == "manuscript/ch1/scene3.md"
        )),
        "no placement renames across the scope boundary: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().all(|p| p.key != w_key),
        "no placement push goes either: {:?}",
        plan.push.iter().map(|p| &p.path).collect::<Vec<_>>()
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &w_key && *h == Hold::Unplaced),
        "the placement waits Unplaced: {:?}",
        plan.hold
    );
}

#[test]
fn a_merge_write_at_a_moved_path_links_its_key() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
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
        "manuscript/b.md",
        base,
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
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Write { path, .. } if path == "manuscript/b.md"
        )),
        "the merge writes theirs at our moved path: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.applying.iter().any(|(k, _)| k == &key),
        "the write links its key, so the adopt waits for the apply: {:?}",
        plan.applying.iter().map(|(k, _)| k).collect::<Vec<_>>()
    );
}

#[test]
fn a_placement_spelling_with_base_bytes_loses_to_a_newer_tomb() {
    let vault = vault();
    let a_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let b_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    let (sib_id, our_id) = if a_key < b_key {
        ("a1scene1", "b1scene1")
    } else {
        ("b1scene1", "a1scene1")
    };
    let base = format!("---\nid: {our_id}\n---\nbody\n").into_bytes();
    let sib_content = format!("---\nid: {sib_id}\n---\nsib\n").into_bytes();
    let our_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(our_id).expect("an id")));
    let sib_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(sib_id).expect("an id")));
    let state = state_with(vec![
        (
            our_key.clone(),
            live_entry("manuscript/CH1/x.md", "1", 1, &base, Some(our_id)),
        ),
        (
            sib_key.clone(),
            live_entry("manuscript/ch1/sib.md", "1", 1, &sib_content, Some(sib_id)),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "manuscript/ch1/x.md",
            &base,
            IdentOf::Id(Ident::parse(our_id).expect("an id")),
        ),
        (
            "manuscript/ch1/sib.md",
            &sib_content,
            IdentOf::Id(Ident::parse(sib_id).expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                our_key.clone(),
                remote_tomb("manuscript/CH1/x.md", "2", 2, stamp(1), Some(our_id)),
            ),
            (
                sib_key.clone(),
                remote_file(
                    "manuscript/ch1/sib.md",
                    "1",
                    1,
                    None,
                    &sib_content,
                    Some(sib_id),
                ),
            ),
        ]),
        complete: true,
    };
    let mut remote = remote;
    let slot = remote.objects.get_mut(&sib_key).expect("the sibling");
    let RemoteObject::File { version, meta, .. } = slot else {
        panic!("the sibling object is a file");
    };
    *version = Version::new("1".to_owned());
    meta.stamp = stamp(1);
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.push.is_empty(), "a placement pushes nothing");
    assert!(has_op(&plan, "remove"), "a placement removes its file");
    assert_eq!(plan.adopt.len(), 1, "a placement adopts the tomb");
    assert!(
        !plan.notices.iter().any(|n| n.key == Some(our_key.clone())),
        "a placement raises no notice on the key: {:?}",
        plan.notices
    );
}

#[test]
fn a_placement_only_remote_still_lands_past_another_keys_file_at_the_path() {
    let other = b"---\nid: c1scene1\n---\nother\n".to_vec();
    let vault = vault();
    let other_key = vault.key_of(
        "manuscript/ch1/x.md",
        &IdentOf::Id(Ident::parse("c1scene1").expect("an id")),
    );
    let (our_key, plan) = rule_b_plan(
        vec![(
            "manuscript/ch1/x.md",
            other.clone(),
            IdentOf::Id(Ident::parse("c1scene1").expect("an id")),
        )],
        vec![(
            other_key,
            live_entry("manuscript/ch1/x.md", "1", 1, &other, Some("c1scene1")),
        )],
        false,
    );
    assert!(
        !plan
            .push
            .iter()
            .any(|p| p.key == our_key && p.reason == PushReason::Delete),
        "no tomb goes: {:?}",
        plan.push
    );
    assert!(
        plan.notices
            .iter()
            .any(|n| n.key.as_ref() == Some(&our_key) && n.text == "an edit beat a delete"),
        "main's write-back, with its notice: {:?}",
        plan.notices
    );
}

#[test]
fn a_placement_only_remote_still_lands_past_a_key_change() {
    let (our_key, plan) = rule_b_plan(
        vec![("manuscript/ch1/x.txt", Vec::new(), IdentOf::NoId)],
        Vec::new(),
        false,
    );
    assert!(
        !plan
            .push
            .iter()
            .any(|p| p.key == our_key && p.reason == PushReason::Delete),
        "no tomb goes: {:?}",
        plan.push
    );
    assert!(has_op(&plan, "write"), "R is written back");
}

const L34_MOVED: &str = "manuscript/b.md";
const L34_WINNER: &[u8] = b"the other key's file";
const L34_LATEST: &[u8] = b"---\nid: s1scene1\n---\nnewer remote edit\n";

fn l34_ident() -> IdentOf {
    IdentOf::Id(Ident::parse(L32_ID).expect("an id"))
}

#[test]
fn l34_reused_source_does_not_replace_the_carried_edit() {
    let key = vault().key_of(L32_ENTRY, &l34_ident());
    let winner = vault().key_of(L32_ENTRY, &IdentOf::NoId);
    let mut state = state_with(vec![(
        key.clone(),
        live_entry(L32_ENTRY, "1", 1, L32_BASE, Some(L32_ID)),
    )]);
    let v2 = l32_remote_file(L34_MOVED, L32_REMOTE);
    let v3 = remote_file(L34_MOVED, "3", 3, Some(stamp(2)), L34_LATEST, Some(L32_ID));
    let new_file = remote_file(L32_ENTRY, "9", 9, None, L34_WINNER, None);
    let (local, bytes) = view(vec![(L32_ENTRY, L32_EDIT, l34_ident())]);
    let before = run(
        &state,
        &local,
        &RemoteView {
            objects: BTreeMap::from([
                (key.clone(), v2.clone()),
                (winner.clone(), new_file.clone()),
            ]),
            complete: true,
        },
        &ctx(),
        &bytes,
    );
    assert!(
        matches!(
            before.apply.ops.as_slice(),
            [ApplyOp::Copy { .. }, ApplyOp::Rename { from, to, .. }, ApplyOp::Write { path, expect: Expect::Absent, .. }]
                if from == L32_ENTRY && to == L34_MOVED && path == L32_ENTRY
        ),
        "{:?}",
        before.apply.ops
    );
    state.applying.extend(before.applying);

    let mut legacy_state = state.clone();
    let old_write = legacy_state.applying[&winner].states.clone();
    let carried = legacy_state
        .applying
        .get_mut(&key)
        .expect("the carried file's receipt");
    assert_eq!(
        carried.states.len(),
        2,
        "the rename owns only its own states"
    );
    carried.states.extend(old_write);

    let mut failures = Vec::new();
    for (legacy, state) in [(false, &state), (true, &legacy_state)] {
        let mut saved: serde_json::Value = serde_json::from_str(&state.to_json()).unwrap();
        if legacy {
            for receipt in saved["applying"].as_object_mut().unwrap().values_mut() {
                receipt.as_object_mut().unwrap().remove("own");
            }
        }
        let state = SyncState::parse(saved.to_string().as_bytes()).expect("the persisted receipts");
        if legacy {
            assert!(state.applying.is_empty());
        }
        for prefix in 0..=2 {
            let carried_at = if prefix == 0 { L32_ENTRY } else { L34_MOVED };
            let mut files = vec![(carried_at, L32_EDIT, l34_ident())];
            if prefix == 2 {
                files.push((L32_ENTRY, L34_WINNER, IdentOf::NoId));
            }
            let (local, bytes) = view(files);
            for object in [None, Some(v2.clone()), Some(v3.clone())] {
                let mut objects = BTreeMap::new();
                if let Some(object) = &object {
                    objects.insert(key.clone(), object.clone());
                    objects.insert(winner.clone(), new_file.clone());
                }
                let recovered = run(
                    &state,
                    &local,
                    &RemoteView {
                        objects,
                        complete: object.is_some(),
                    },
                    &ctx(),
                    &bytes,
                );
                let keeps_edit = recovered
                    .push
                    .iter()
                    .any(|push| push.key == key && push.blake3 == Some(B3::of(L32_EDIT)))
                    || (prefix == 2
                        && object.is_none()
                        && recovered.hold.contains(&(key.clone(), Hold::Unplaced)));
                let bad_adopt = recovered.adopt.iter().any(|(owner, entry)| owner == &key &&
                    (entry.path == L32_ENTRY || matches!(entry.base, Base::Live { blake3, .. } if blake3 == B3::of(L32_EDIT))));
                let overwrites = recovered.apply.ops.iter().any(|op| {
                    matches!(op,
                    ApplyOp::Write { expect: Expect::Is(hash), .. } if *hash == B3::of(L32_EDIT))
                });
                if !legacy && prefix == 2 && object.is_some() {
                    assert!(
                        recovered.adopt.iter().any(|(owner, entry)| {
                            owner == &winner
                                && entry.path == L32_ENTRY
                                && matches!(entry.base, Base::Live { blake3, .. }
                                if blake3 == B3::of(L34_WINNER))
                        }),
                        "the new occupant adopts under its own key"
                    );
                }
                if !keeps_edit || bad_adopt || overwrites {
                    failures.push((
                        legacy,
                        prefix,
                        object.as_ref().map(RemoteObject::version).cloned(),
                        keeps_edit,
                        bad_adopt,
                        overwrites,
                        recovered.hold,
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "legacy, prefix, fetch, keeps edit, wrong adopt, overwrite, holds: {failures:?}"
    );
}

#[test]
fn l34_a_clash_dodge_cannot_adopt_a_recreated_tombs_bytes() {
    let key = vault().key_of(L32_ENTRY, &l34_ident());
    let winner = vault().key_of(L34_MOVED, &IdentOf::NoId);
    let mut state = state_with(vec![(
        key.clone(),
        tomb_entry(L32_ENTRY, "1", 1, Some(L32_ID)),
    )]);
    let v2 = l32_remote_file(L32_ENTRY, L32_REMOTE);
    let v3 = remote_file(L32_ENTRY, "3", 3, Some(stamp(2)), L34_LATEST, Some(L32_ID));
    let new_file = remote_file(L34_MOVED, "9", 9, None, L34_WINNER, None);
    let (local, bytes) = view(vec![(L34_MOVED, L32_EDIT, l34_ident())]);
    let before = run(
        &state,
        &local,
        &RemoteView {
            objects: BTreeMap::from([(key.clone(), v2), (winner, new_file)]),
            complete: true,
        },
        &ctx(),
        &bytes,
    );
    let dodge = before
        .apply
        .ops
        .iter()
        .find_map(|op| match op {
            ApplyOp::Rename { from, to, .. } if from == L34_MOVED => Some(to.as_str()),
            _ => None,
        })
        .expect("the clash push first dodges");
    assert!(
        before
            .push
            .iter()
            .any(|push| push.key == key && push.reason == PushReason::Clash && push.path == dodge)
    );
    state.applying.extend(before.applying);
    let state = SyncState::parse(state.to_json().as_bytes()).expect("the persisted receipt");
    let (local, bytes) = view(vec![(dodge, L32_EDIT, l34_ident())]);
    let mut failures = Vec::new();
    for object in [None, Some(v3)] {
        let complete = object.is_some();
        let recovered = run(
            &state,
            &local,
            &RemoteView {
                objects: object
                    .into_iter()
                    .map(|object| (key.clone(), object))
                    .collect(),
                complete,
            },
            &ctx(),
            &bytes,
        );
        if recovered.adopt.iter().any(|(owner, entry)| owner == &key &&
            (entry.version.as_str() == "2" || matches!(entry.base, Base::Live { blake3, .. } if blake3 == B3::of(L32_EDIT))))
            || !recovered.push.iter().any(|push| push.key == key && push.blake3 == Some(B3::of(L32_EDIT)))
        {
            failures.push((complete, recovered.adopt, recovered.push));
        } else if complete {
            assert_copy(&recovered, crate::local::CopyOrigin::OtherClash, L34_LATEST);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn l34_the_first_dodge_belongs_to_the_live_entry_even_with_a_tomb_at_its_path() {
    let path = "manuscript/ch1/a.md";
    let disk = "manuscript/CH1/a.md";
    let key = vault().key_of(path, &l34_ident());
    let winner = vault().key_of(path, &IdentOf::NoId);
    let tomb = vault().key_of(disk, &IdentOf::Id(Ident::parse("oldscene").expect("an id")));
    let state = state_with(vec![
        (
            key.clone(),
            live_entry(path, "1", 1, L32_BASE, Some(L32_ID)),
        ),
        (tomb, tomb_entry(disk, "8", 8, Some("oldscene"))),
    ]);
    let (mut local, bytes) = view(vec![(disk, L32_BASE, l34_ident())]);
    local.case_insensitive = true;
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions
        .insert(layout::file_collision(path), Millis::from_u64(0));
    let mut same = l32_same_version();
    if let RemoteObject::File { meta, .. } = &mut same {
        meta.path = path.to_owned();
    }
    for object in [
        same,
        RemoteObject::Same {
            version: Version::new("1".to_owned()),
        },
    ] {
        let plan = run(
            &state,
            &local,
            &RemoteView {
                objects: BTreeMap::from([
                    (key.clone(), object),
                    (
                        winner.clone(),
                        remote_file(path, "9", 9, None, L34_WINNER, None),
                    ),
                ]),
                complete: true,
            },
            &ctx,
            &bytes,
        );
        assert!(
            has_op(&plan, "rename"),
            "ops: {:?}, holds: {:?}",
            plan.apply.ops,
            plan.hold
        );
        assert!(
            plan.applying
                .iter()
                .any(|(owner, receipt)| owner == &key && receipt.place),
            "{:?}",
            plan.applying
        );
    }
}

#[test]
fn l34_a_blob_park_holds_the_edit_at_its_dodge_path() {
    let key = vault().key_of(L32_ENTRY, &l34_ident());
    let mut state = l32_placed_state(L32_EDIT, &key);
    let blob = crate::plan::blob_key(&bid(&vault().blob, L32_EDIT)).expect("a blob key");
    state.parked.insert(
        (blob, crate::model::Lane::Writes),
        crate::state::Park {
            status: 413,
            max: None,
            app: "1.0.0".to_owned(),
        },
    );
    let (local, bytes) = view(vec![(L32_PLACED, L32_EDIT, l34_ident())]);
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), l32_same_version())]),
        complete: true,
    };
    let mut config = config();
    config.blob_threshold = 1;
    let planned = plan(&state, &local, &remote, &vault(), &config, &ctx(), &bytes);
    assert!(planned.hold.contains(&(key, Hold::Frozen)));
    assert!(planned.push.is_empty());
    assert!(planned.apply.ops.is_empty(), "{:?}", planned.apply.ops);
}

#[test]
fn l34_first_sync_reload_still_asks_about_an_unconfirmed_carried_edit() {
    let key = vault().key_of(L32_ENTRY, &l34_ident());
    let mut state = state_with(vec![(
        key.clone(),
        live_entry(L32_ENTRY, "1", 1, L32_BASE, Some(L32_ID)),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), l32_remote_file(L34_MOVED, L32_REMOTE))]),
        complete: true,
    };
    let (before, bytes) = view(vec![(L32_ENTRY, L32_EDIT, l34_ident())]);
    let planned = run(&state, &before, &remote, &ctx(), &bytes);
    assert!(has_op(&planned, "rename"), "{:?}", planned.apply.ops);
    state.applying.extend(planned.applying);
    let (after, bytes) = view(vec![(L34_MOVED, L32_EDIT, l34_ident())]);
    let mut ctx = ctx();
    ctx.first_sync = true;
    let recovered = run(&state, &after, &remote, &ctx, &bytes);
    assert!(
        recovered.ask.is_some(),
        "the competing bytes still need an answer"
    );
    assert!(recovered.adopt.is_empty());
    assert!(recovered.apply.ops.is_empty());
}

#[test]
fn l34_a_tomb_at_the_vacated_source_does_not_receive_the_new_write() {
    let disk = "manuscript/ch1/a.md";
    let entry_path = "manuscript/CH1/a.md";
    let destination = "manuscript/ch1/b.md";
    let key = vault().key_of(entry_path, &l34_ident());
    let old_ident = IdentOf::Id(Ident::parse("oldscene").expect("an id"));
    let tomb = vault().key_of(disk, &old_ident);
    let winner = vault().key_of(disk, &IdentOf::NoId);
    let state = state_with(vec![
        (
            key.clone(),
            live_entry(entry_path, "1", 1, L32_BASE, Some(L32_ID)),
        ),
        (tomb.clone(), tomb_entry(disk, "8", 8, Some("oldscene"))),
    ]);
    let (mut local, bytes) = view(vec![(disk, L32_EDIT, l34_ident())]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([
            (key.clone(), l32_remote_file(destination, L32_REMOTE)),
            (
                winner.clone(),
                remote_file(disk, "9", 9, None, L34_WINNER, None),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        matches!(
            plan.apply.ops.as_slice(),
            [ApplyOp::Copy { .. }, ApplyOp::Rename { from, to, .. }, ApplyOp::Write { path, expect: Expect::Absent, .. }]
                if from == disk && to == destination && path == disk
        ),
        "ops: {:?}, holds: {:?}",
        plan.apply.ops,
        plan.hold
    );
    assert_eq!(plan.applying.len(), 2, "{:?}", plan.applying);
    assert!(plan.applying.iter().any(|(owner, _)| owner == &key));
    assert!(plan.applying.iter().any(|(owner, _)| owner == &winner));
    assert!(plan.applying.iter().all(|(owner, _)| owner != &tomb));

    let mut legacy = state;
    legacy.applying.extend(plan.applying);
    legacy.applying.insert(
        tomb.clone(),
        Applying {
            version: legacy.entries[&tomb].version.clone(),
            stamp: legacy.entries[&tomb].stamp.clone(),
            states: legacy.applying[&winner].states.clone(),
            place: false,
        },
    );
    let legacy = SyncState::parse(legacy.to_json().as_bytes()).expect("the persisted receipts");
    let (mut local, bytes) = view(vec![
        (destination, L32_EDIT, l34_ident()),
        (disk, L34_WINNER, IdentOf::NoId),
    ]);
    local.case_insensitive = true;
    let recovered = run(
        &legacy,
        &local,
        &RemoteView {
            objects: BTreeMap::new(),
            complete: false,
        },
        &ctx(),
        &bytes,
    );
    assert!(recovered.adopt.iter().all(|(owner, _)| owner != &tomb));
}

#[test]
fn l35_an_unrelated_receive_does_not_replace_a_placement_receipt() {
    let key = vault().key_of(L32_ENTRY, &l34_ident());
    let incoming = vault().key_of(L32_ENTRY, &IdentOf::NoId);
    let state = l32_placed_state(L32_BASE, &key);
    let (local, bytes) = view(vec![(L32_PLACED, L32_BASE, l34_ident())]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            incoming.clone(),
            remote_file(L32_ENTRY, "9", 9, None, L34_WINNER, None),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        matches!(plan.apply.ops.as_slice(), [
        ApplyOp::Write { path, expect: Expect::Absent, .. }
    ] if path == L32_ENTRY),
        "ops: {:?}",
        plan.apply.ops
    );
    assert!(
        matches!(plan.applying.as_slice(), [(owner, record)]
        if owner == &incoming && !record.place),
        "{:?}",
        plan.applying
    );
}

#[test]
fn l35_a_receive_into_a_tombs_path_keeps_the_tomb_on_offline_reload() {
    let key = vault().key_of(L32_ENTRY, &l34_ident());
    let incoming = vault().key_of(L32_ENTRY, &IdentOf::NoId);
    let mut state = state_with(vec![(
        key.clone(),
        tomb_entry(L32_ENTRY, "1", 1, Some(L32_ID)),
    )]);
    let (before, bytes) = view(vec![]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                remote_tomb(L32_ENTRY, "2", 2, stamp(1), Some(L32_ID)),
            ),
            (
                incoming,
                remote_file(L32_ENTRY, "9", 9, None, L34_WINNER, None),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &before, &remote, &ctx(), &bytes);
    assert!(
        matches!(plan.apply.ops.as_slice(), [
        ApplyOp::Write { path, expect: Expect::Absent, .. }
    ] if path == L32_ENTRY),
        "ops: {:?}",
        plan.apply.ops
    );
    state.entries.extend(
        plan.adopt
            .into_iter()
            .filter(|(key, _)| !plan.applying.iter().any(|(owner, _)| owner == key)),
    );
    state.applying.extend(plan.applying);
    let (after, bytes) = view(vec![(L32_ENTRY, L34_WINNER, IdentOf::NoId)]);
    let recovered = run(&state, &after, &RemoteView::empty(), &ctx(), &bytes);
    state.entries.extend(recovered.adopt);
    assert_eq!(state.entries[&key].base, Base::Tomb);
    assert_eq!(state.entries[&key].version.as_str(), "2");
}

#[test]
fn l35_a_receive_remove_is_linked_to_the_live_key_on_a_case_insensitive_disk() {
    let entry_path = "manuscript/CH1/a.md";
    let disk_path = "manuscript/ch1/a.md";
    let key = vault().key_of(entry_path, &l34_ident());
    let tomb = vault().key_of(disk_path, &IdentOf::Id(Ident::parse("oldscene").unwrap()));
    let state = state_with(vec![
        (
            key.clone(),
            live_entry(entry_path, "1", 1, L32_BASE, Some(L32_ID)),
        ),
        (tomb, tomb_entry(disk_path, "8", 8, Some("oldscene"))),
    ]);
    let (mut local, bytes) = view(vec![(disk_path, L32_BASE, l34_ident())]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb(entry_path, "2", 2, stamp(1), Some(L32_ID)),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        matches!(plan.apply.ops.as_slice(), [ApplyOp::Remove { path, .. }]
        if path == disk_path),
        "{:?}",
        plan.apply.ops
    );
    assert!(
        matches!(plan.applying.as_slice(), [(owner, record)]
        if owner == &key && record.version.as_str() == "2"),
        "{:?}",
        plan.applying
    );
}

#[test]
fn l35_a_completed_local_placement_still_needs_its_place_push() {
    let plan = l32_placement_plan(L32_BASE, l32_same_version(), true, &ctx());
    assert!(plan.apply.ops.is_empty(), "{:?}", plan.apply.ops);
    assert!(
        plan.push
            .iter()
            .any(|push| { push.reason == PushReason::Place && push.path == L32_PLACED }),
        "{:?}",
        plan.push
    );

    let ident = l34_ident();
    let key = vault().key_of(L32_ENTRY, &ident);
    let winner = vault().key_of(L32_ENTRY, &IdentOf::NoId);
    let other = b"other file";
    let state = state_with(vec![
        (
            key.clone(),
            live_entry(L32_ENTRY, "1", 1, L32_BASE, Some(L32_ID)),
        ),
        (winner.clone(), live_entry(L32_ENTRY, "9", 9, other, None)),
    ]);
    let (local, bytes) = view(vec![
        (L32_PLACED, L32_BASE, ident),
        (L32_ENTRY, other, IdentOf::NoId),
    ]);
    let remote = RemoteView {
        complete: true,
        objects: BTreeMap::from([
            (key.clone(), l32_same_version()),
            (winner, remote_file(L32_ENTRY, "9", 9, None, other, None)),
        ]),
    };
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions
        .insert(layout::file_collision(L32_ENTRY), Millis::from_u64(0));
    let writer_move = run(&state, &local, &remote, &ctx, &bytes);
    let [push] = writer_move.push.as_slice() else {
        panic!("a writer move sends once: {:?}", writer_move.push);
    };
    assert_eq!(push.key, key);
    assert_eq!(push.reason, PushReason::Edit);
    assert_eq!(push.path, L32_PLACED);
}

#[test]
fn l35_a_received_write_receipt_cannot_skip_an_unapplied_conflict_copy() {
    use crate::local::{Local, LocalOp, LocalReply, Outcome};
    use crate::model::Origin;
    use crate::sim::{MemLocal, MemLocalConfig};

    let key = vault().key_of(L32_ENTRY, &l34_ident());
    let state = l32_placed_state(L32_EDIT, &key);
    let (local, bytes) = view(vec![(L32_PLACED, L32_EDIT, l34_ident())]);
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), l32_remote_file(L32_ENTRY, L32_REMOTE))]),
        complete: true,
    };
    let mut state = state;
    state.parked.insert(
        (key.clone(), crate::model::Lane::Writes),
        crate::state::Park {
            status: 400,
            max: None,
            app: config().app_version.clone(),
        },
    );
    let initial = run(&state, &local, &remote, &ctx(), &bytes);
    assert_copy(&initial, crate::local::CopyOrigin::LocalPreserved, L32_EDIT);
    assert!(matches!(
        initial.apply.ops.as_slice(),
        [
            ApplyOp::Copy { .. },
            ApplyOp::Rename { .. },
            ApplyOp::Write { expect: Expect::Is(hash), .. }
        ] if *hash == B3::of(L32_EDIT)
    ));
    let [(owner, adopt)] = initial.adopt.as_slice() else {
        panic!("expected one adopt, got {:?}", initial.adopt);
    };
    assert_eq!(owner, &key);
    let hash = B3::of(L32_EDIT);
    let receipt = Applying {
        version: adopt.version.clone(),
        stamp: adopt.stamp.clone(),
        states: vec![
            (L32_PLACED.to_owned(), Some(hash)),
            (L32_ENTRY.to_owned(), Some(hash)),
            (L32_ENTRY.to_owned(), Some(hash)),
            (L32_ENTRY.to_owned(), Some(B3::of(L32_REMOTE))),
        ],
        place: false,
    };
    assert_eq!(initial.applying, vec![(key.clone(), receipt.clone())]);
    let [(pending_key, _)] = initial.pending.as_slice() else {
        panic!("expected one pending row, got {:?}", initial.pending);
    };
    assert_eq!(pending_key, &key);

    let mut pre = state.clone();
    pre.applying.insert(key.clone(), receipt);
    pre.pending.extend(initial.pending.iter().cloned());
    let mut saved: serde_json::Value = serde_json::from_str(&pre.to_json()).unwrap();
    saved["applying"][key.as_str()]["own"] = serde_json::json!(true);
    let pre = SyncState::parse(saved.to_string().as_bytes()).unwrap();
    let resumed = run(&pre, &local, &remote, &ctx(), &bytes);
    assert_eq!(pre.entries[&key].version.as_str(), "1");
    assert_eq!(pre.pending[&key].version.as_str(), "2");
    assert!(matches!(
        resumed.apply.ops.last(),
        Some(ApplyOp::Write { path, bytes, expect: Expect::Is(hash) })
            if path == L32_ENTRY && bytes.bytes() == L32_REMOTE && *hash == B3::of(L32_EDIT)
    ));
    let apply = |plan: Plan| {
        let mut disk = MemLocal::new(MemLocalConfig {
            seed: 0,
            case_insensitive: false,
            history: false,
            project_id: None,
        });
        disk.write(
            Millis::from_u64(0),
            L32_PLACED,
            L32_EDIT.to_vec(),
            Origin::Kalem,
        );
        let mut batch = plan.apply;
        batch.checkpoint = false;
        let LocalReply::Applied(outcomes) = disk.exec(&LocalOp::Apply(batch)).unwrap() else {
            panic!("expected local apply outcomes");
        };
        assert_eq!(disk.checkpoint_count(), 0);
        assert!(
            outcomes
                .iter()
                .all(|outcome| matches!(outcome, Outcome::Done(_))),
            "{outcomes:?}"
        );
        assert_eq!(disk.get(L32_ENTRY), Some(L32_REMOTE));
        assert_eq!(disk.get(L32_PLACED), None);
        disk.list_prefix(".kalem/conflicts/")
            .iter()
            .any(|path| disk.get(path) == Some(L32_EDIT))
    };
    let clean = apply(initial);
    let after_restarting = apply(resumed);

    assert!(clean);
    assert!(
        after_restarting,
        "the retry replaced the working bytes without a conflict copy"
    );
}

#[test]
fn l35_a_keep_respell_replays_the_place_push() {
    let vault = vault();
    let source = "manuscript/ch1/a.md";
    let target = "manuscript/CH1/a.md";
    let ident = l34_ident();
    let key = vault.key_of(source, &ident);
    let a = b"---\nid: s1scene1\n---\na\n";
    let b = b"id: s1sib01\norder: []\n";
    let c = b"---\nid: s1sib02\n---\nc\n";
    let b_at = "manuscript/CH1/_folder.yaml";
    let c_at = "manuscript/CH1/c.md";
    let b_id = IdentOf::Id(Ident::parse("s1sib01").unwrap());
    let c_id = IdentOf::Id(Ident::parse("s1sib02").unwrap());
    let b_key = vault.key_of(b_at, &b_id);
    let c_key = vault.key_of(c_at, &c_id);
    let mut state = state_with(vec![
        (key.clone(), live_entry(source, "1", 1, a, Some(L32_ID))),
        (b_key.clone(), live_entry(b_at, "2", 2, b, Some("s1sib01"))),
        (c_key.clone(), live_entry(c_at, "3", 3, c, Some("s1sib02"))),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                remote_file(source, "1", 1, None, a, Some(L32_ID)),
            ),
            (b_key, remote_file(b_at, "2", 2, None, b, Some("s1sib01"))),
            (c_key, remote_file(c_at, "3", 3, None, c, Some("s1sib02"))),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions
        .insert(layout::dir_collision("manuscript/ch1"), Millis::from_u64(0));
    let (local, bytes) = view(vec![
        (source, a, ident.clone()),
        (b_at, b, b_id.clone()),
        (c_at, c, c_id.clone()),
    ]);
    let planned = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        matches!(planned.apply.ops.as_slice(), [ApplyOp::Rename { from, to, .. }]
        if from == source && to == target),
        "{:?}",
        planned.apply.ops
    );
    assert!(
        planned
            .push
            .iter()
            .any(|push| push.key == key && push.reason == PushReason::Place)
    );
    let record = planned
        .applying
        .iter()
        .find(|(owner, _)| owner == &key)
        .unwrap()
        .1
        .clone();
    assert!(!record.place, "Keep respells keep the rename-only format");
    assert_eq!(record.version.as_str(), "1");
    state.applying.insert(key.clone(), record);

    let state = SyncState::parse(state.to_json().as_bytes()).unwrap();
    let (local, bytes) = view(vec![(target, a, ident), (b_at, b, b_id), (c_at, c, c_id)]);
    let replay = run(&state, &local, &remote, &ctx, &bytes);
    assert!(replay.apply.ops.is_empty());
    assert!(
        matches!(replay.push.as_slice(), [push]
        if push.key == key && push.reason == PushReason::Place && push.path == target),
        "{:?}",
        replay.push
    );
}
