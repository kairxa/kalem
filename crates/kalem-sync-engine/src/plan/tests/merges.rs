use super::*;

#[test]
fn two_moves_end_at_the_remote_path() {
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
        "manuscript/ours.md",
        base,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            remote_file(
                "manuscript/theirs.md",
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
    let renamed_to = plan.apply.ops.iter().find_map(|op| match op {
        ApplyOp::Rename { to, .. } => Some(to.clone()),
        _ => None,
    });
    assert_eq!(
        renamed_to.as_deref(),
        Some("manuscript/theirs.md"),
        "the landed move wins"
    );
}

#[test]
fn two_edits_clash_with_theirs_as_a_copy() {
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
    assert_copy(&plan, crate::local::CopyOrigin::OtherClash, theirs);
    assert!(has_push(&plan, PushReason::Clash), "ours is pushed");
}

#[test]
fn a_folder_loser_merges_with_a_copy_and_a_merge_tomb() {
    let vault = vault();
    let objects = BTreeMap::from([
        (
            vault.key_of(
                "x.md",
                &IdentOf::Id(Ident::parse("winfolder").expect("an id")),
            ),
            crate::plan::types::LayoutObject {
                path: "ch1/_folder.yaml".to_owned(),
                ident: Ident::parse("winfolder"),
                children: Vec::new(),
            },
        ),
        (
            vault.key_of(
                "x.md",
                &IdentOf::Id(Ident::parse("losefold").expect("an id")),
            ),
            crate::plan::types::LayoutObject {
                path: "CH1/_folder.yaml".to_owned(),
                ident: Ident::parse("losefold"),
                children: Vec::new(),
            },
        ),
    ]);
    let placed = crate::plan::layout_view(&objects);
    assert_eq!(placed.len(), 2, "both folders place");
    assert!(
        placed
            .values()
            .any(|p| p.kind == crate::plan::types::PlaceKind::Merge),
        "the loser merges, never renames"
    );
    assert!(
        !placed
            .values()
            .any(|p| p.kind == crate::plan::types::PlaceKind::Move && p.path.contains("_folder-")),
        "no folder file is ever renamed to `-2`"
    );
}

#[test]
fn folder_merge_distinguishes_a_local_and_a_remote_loser() {
    use crate::local::CopyOrigin;
    use crate::plan::types::Placed;

    let vault = vault();
    let winner_at = "manuscript/ch1/_folder.yaml";
    let loser_at = "manuscript/CH1/_folder.yaml";
    let winner_id = Ident::parse("w1folder").unwrap();
    let loser_id = Ident::parse("l1folder").unwrap();
    let winner = vault.key_of(winner_at, &IdentOf::Id(winner_id));
    let loser = vault.key_of(loser_at, &IdentOf::Id(loser_id.clone()));
    let kept = b"id: w1folder\n";
    let saved = b"id: l1folder\ntitle: Remote loser\n";
    let prior = b"id: l1folder\ntitle: Local loser\n";
    let state = state_with(vec![(
        loser.clone(),
        live_entry(loser_at, "1", 1, saved, Some("l1folder")),
    )]);
    let remote = RemoteView {
        complete: true,
        objects: BTreeMap::from([
            (
                winner.clone(),
                remote_file(winner_at, "1", 1, None, kept, Some("w1folder")),
            ),
            (
                loser.clone(),
                remote_file(loser_at, "1", 1, None, saved, Some("l1folder")),
            ),
        ]),
    };
    let placed = BTreeMap::from([
        (
            winner,
            Placed {
                path: winner_at.into(),
                kind: PlaceKind::Keep,
            },
        ),
        (
            loser,
            Placed {
                path: winner_at.into(),
                kind: PlaceKind::Merge,
            },
        ),
    ]);
    for holds_loser in [false, true] {
        let files = if holds_loser {
            vec![(loser_at, prior.as_slice(), IdentOf::Id(loser_id.clone()))]
        } else {
            Vec::new()
        };
        let (local, bytes) = view(files);
        let (copies, ..) = crate::plan::merges::plan_merges(
            &state,
            &local,
            &remote,
            &placed,
            &BTreeMap::new(),
            &ctx(),
            &bytes,
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        let [
            (
                ApplyOp::Copy {
                    original,
                    bytes,
                    origin,
                    ..
                },
                _,
            ),
        ] = copies.as_slice()
        else {
            panic!("expected one copy, got {copies:?}")
        };
        assert_eq!(original, loser_at);
        let (expected_origin, expected_bytes) = if holds_loser {
            (CopyOrigin::LocalPreserved, prior.as_slice())
        } else {
            (CopyOrigin::OtherPreserved, saved.as_slice())
        };
        assert_eq!(*origin, expected_origin);
        assert_eq!(bytes.bytes(), expected_bytes);
    }
}

#[test]
fn a_clash_copy_at_a_parked_path_waits_with_its_key() {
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
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let mut ctx = ctx();
    ctx.repeating.insert("manuscript/a.md".to_owned());
    ctx.apply_failed_cooldown
        .insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(!has_op(&plan, "copy"), "the parked clash copies nothing");
    assert!(!has_op(&plan, "write"), "the parked clash writes nothing");
    assert!(
        plan.adopt.iter().all(|(k, _)| k != &key),
        "the parked clash adopts nothing"
    );
}

#[test]
fn a_tomb_onto_a_parked_path_waits_with_its_key() {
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
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, other_stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(has_op(&plan, "remove"), "the unparked tomb removes");
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "the unparked tomb adopts"
    );
    let mut ctx = ctx();
    ctx.apply_failed_cooldown
        .insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(!has_op(&plan, "remove"), "the parked tomb removes nothing");
    assert!(
        plan.adopt.iter().all(|(k, _)| k != &key),
        "the parked tomb adopts nothing"
    );
}

#[test]
fn a_fold_merge_waits_for_its_own_grace() {
    let vault = vault();
    let ka = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("winfolder").expect("an id")),
    );
    let kb = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("losefold").expect("an id")),
    );
    let a_bytes = b"id: winfolder\n";
    let b_bytes = b"id: losefold\n";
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
            ka.clone(),
            live_entry(
                "manuscript/ch1/_folder.yaml",
                "1",
                1,
                a_bytes,
                Some("winfolder"),
            ),
        ),
        (
            kb.clone(),
            live_entry(
                "manuscript/CH1/_folder.yaml",
                "1",
                1,
                b_bytes,
                Some("losefold"),
            ),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "manuscript/ch1/_folder.yaml",
            a_bytes,
            IdentOf::Id(Ident::parse("winfolder").expect("an id")),
        ),
        (
            "manuscript/CH1/_folder.yaml",
            b_bytes,
            IdentOf::Id(Ident::parse("losefold").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                ka,
                same("manuscript/ch1/_folder.yaml", a_bytes, "winfolder"),
            ),
            (kb, same("manuscript/CH1/_folder.yaml", b_bytes, "losefold")),
        ]),
        complete: true,
    };
    let fold = |p: &str| crate::crypto::unicode::fold_path(p);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions.insert(
        crate::plan::layout::dir_collision("aaa"),
        Millis::from_u64(0),
    );
    ctx.collisions.insert(
        crate::plan::layout::file_collision(&fold("manuscript/ch1/_folder.yaml")),
        Millis::from_u64(61_000),
    );
    ctx.collisions.insert(
        crate::plan::layout::dir_collision(&fold("manuscript/ch1")),
        Millis::from_u64(61_000),
    );
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        !has_push(&plan, PushReason::Merge),
        "no merge tomb inside its own grace"
    );
    assert!(!has_op(&plan, "copy"), "no merge copy inside its own grace");
}

#[test]
fn a_frozen_loser_is_never_placed() {
    let vault = vault();
    let a_content = b"---\nid: a1scene1\n---\na\n";
    let b_content = b"---\nid: b1scene1\n---\nb\n";
    let a_id = IdentOf::Id(Ident::parse("a1scene1").expect("an id"));
    let b_id = IdentOf::Id(Ident::parse("b1scene1").expect("an id"));
    let a_key = vault.key_of("x.md", &a_id);
    let b_key = vault.key_of("x.md", &b_id);
    let (loser, loser_path) = if a_key < b_key {
        (b_key.clone(), "manuscript/scene.md")
    } else {
        (a_key.clone(), "manuscript/Scene.md")
    };
    let state = state_with(vec![
        (
            a_key.clone(),
            live_entry("manuscript/Scene.md", "1", 1, a_content, Some("a1scene1")),
        ),
        (
            b_key.clone(),
            live_entry("manuscript/scene.md", "1", 1, b_content, Some("b1scene1")),
        ),
    ]);
    let (local, bytes) = view(vec![
        ("manuscript/Scene.md", a_content, a_id.clone()),
        ("manuscript/scene.md", b_content, b_id.clone()),
    ]);
    let mut remote = RemoteView {
        objects: BTreeMap::from([
            (
                a_key.clone(),
                remote_file(
                    "manuscript/Scene.md",
                    "1",
                    1,
                    None,
                    a_content,
                    Some("a1scene1"),
                ),
            ),
            (
                b_key.clone(),
                remote_file(
                    "manuscript/scene.md",
                    "1",
                    1,
                    None,
                    b_content,
                    Some("b1scene1"),
                ),
            ),
        ]),
        complete: true,
    };
    let RemoteObject::File { version, meta, .. } =
        remote.objects.get_mut(&loser).expect("the loser")
    else {
        panic!("the loser is a file");
    };
    *version = Version::new("2".to_owned());
    meta.stamp = other_stamp(2);
    meta.base = Some(stamp(1));
    meta.rule = 2;
    let mut ctx = PlanCtx {
        now: Millis::from_u64(62_001),
        ..PlanCtx::default()
    };
    ctx.collisions.insert(
        crate::plan::layout::file_collision(&crate::crypto::unicode::fold_path(
            "manuscript/Scene.md",
        )),
        Millis::from_u64(1_000),
    );
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &loser && *h == Hold::NeedsUpdate),
        "the loser is held for an update"
    );
    assert!(
        !plan.push.iter().any(|p| p.key == loser),
        "a frozen key pushes nothing"
    );
    assert!(
        !plan
            .apply
            .ops
            .iter()
            .any(|op| matches!(op, ApplyOp::Rename { from, .. } if from == loser_path)),
        "a frozen key is never renamed"
    );
}

#[test]
fn a_settled_loser_with_a_noid_local_holds_unplaced_without_a_rename() {
    let vault = vault();
    let a_content = b"---\nid: a1scene1\n---\na\n";
    let b_content = b"---\nid: b1scene1\n---\nb\n";
    let a_id = IdentOf::Id(Ident::parse("a1scene1").expect("an id"));
    let b_id = IdentOf::Id(Ident::parse("b1scene1").expect("an id"));
    let a_key = vault.key_of("x.md", &a_id);
    let b_key = vault.key_of("x.md", &b_id);
    let (loser, loser_path, winner_path, winner_content, winner_id) = if a_key < b_key {
        (
            b_key.clone(),
            "manuscript/scene.md",
            "manuscript/Scene.md",
            a_content as &[u8],
            a_id,
        )
    } else {
        (
            a_key.clone(),
            "manuscript/Scene.md",
            "manuscript/scene.md",
            b_content as &[u8],
            b_id,
        )
    };
    let state = state_with(vec![
        (
            a_key.clone(),
            live_entry("manuscript/Scene.md", "1", 1, a_content, Some("a1scene1")),
        ),
        (
            b_key.clone(),
            live_entry("manuscript/scene.md", "1", 1, b_content, Some("b1scene1")),
        ),
    ]);
    let loose = b"plain bytes without an id";
    let (local, bytes) = view(vec![
        (winner_path, winner_content, winner_id),
        (loser_path, loose, IdentOf::NoId),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                a_key.clone(),
                remote_file(
                    "manuscript/Scene.md",
                    "1",
                    1,
                    None,
                    a_content,
                    Some("a1scene1"),
                ),
            ),
            (
                b_key.clone(),
                remote_file(
                    "manuscript/scene.md",
                    "1",
                    1,
                    None,
                    b_content,
                    Some("b1scene1"),
                ),
            ),
        ]),
        complete: true,
    };
    let mut ctx = PlanCtx {
        now: Millis::from_u64(62_001),
        ..PlanCtx::default()
    };
    ctx.collisions.insert(
        crate::plan::layout::file_collision(&crate::crypto::unicode::fold_path(
            "manuscript/Scene.md",
        )),
        Millis::from_u64(1_000),
    );
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &loser && *h == Hold::Unparseable),
        "the loser's unknown file holds its key"
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &loser && *h == Hold::Unplaced),
        "the loser's placement waits behind its held file"
    );
    assert!(
        !plan
            .apply
            .ops
            .iter()
            .any(|op| matches!(op, ApplyOp::Rename { from, .. } if from == loser_path)),
        "a held loser is never renamed"
    );
    assert!(
        !plan.push.iter().any(|p| p.key == loser),
        "a held loser pushes nothing"
    );
}

#[test]
fn a_merge_waits_without_the_winners_bytes() {
    let vault = vault();
    let winner_id = Ident::parse("g1winner").expect("an id");
    let loser_id = Ident::parse("g1loser1").expect("an id");
    let winner_key = vault.key_of("notes/_folder.yaml", &IdentOf::Id(winner_id.clone()));
    let loser_key = vault.key_of("Notes/_folder.yaml", &IdentOf::Id(loser_id.clone()));
    assert_ne!(winner_key, loser_key, "two folders, two keys");
    let (small, _big) = if winner_key < loser_key {
        (winner_key.clone(), loser_key.clone())
    } else {
        (loser_key.clone(), winner_key.clone())
    };
    let winner_path = "notes/_folder.yaml";
    let loser_path = "Notes/_folder.yaml";
    let winner_bytes = b"id: g1winner\n";
    let loser_bytes = b"id: g1loser1\n";
    let (winner_key, winner_path, winner_bytes, loser_key, loser_path, loser_bytes) =
        if small == winner_key {
            (
                winner_key,
                winner_path,
                winner_bytes,
                loser_key,
                loser_path,
                loser_bytes,
            )
        } else {
            (
                loser_key,
                loser_path,
                loser_bytes,
                winner_key,
                winner_path,
                winner_bytes,
            )
        };
    let winner_ident = if winner_path == "notes/_folder.yaml" {
        "g1winner"
    } else {
        "g1loser1"
    };
    let loser_ident = if winner_ident == "g1winner" {
        "g1loser1"
    } else {
        "g1winner"
    };
    let state = state_with(vec![
        (
            winner_key.clone(),
            live_entry(winner_path, "1", 1, winner_bytes, Some(winner_ident)),
        ),
        (
            loser_key.clone(),
            live_entry(loser_path, "1", 1, loser_bytes, Some(loser_ident)),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            winner_path,
            winner_bytes,
            IdentOf::Id(Ident::parse(winner_ident).expect("an id")),
        ),
        (
            loser_path,
            loser_bytes,
            IdentOf::Id(Ident::parse(loser_ident).expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (winner_key.clone(), same("1")),
            (loser_key.clone(), same("1")),
        ]),
        complete: true,
    };
    let fold = crate::crypto::unicode::fold_path(loser_path);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions = BTreeMap::from([(format!("f:{fold}"), Millis::from_u64(0))]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.iter().all(|p| p.reason != PushReason::Merge),
        "no merge tomb without the winner's bytes"
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &loser_key && *h == Hold::Unplaced),
        "the loser waits instead"
    );
}

#[test]
fn a_merge_without_the_loser_bytes_waits() {
    let vault = vault();
    let first = Ident::parse("g1winner").expect("an id");
    let second = Ident::parse("g1loser1").expect("an id");
    let first_key = vault.key_of("x.md", &IdentOf::Id(first));
    let second_key = vault.key_of("x.md", &IdentOf::Id(second));
    let (winner_key, loser_key, winner_ident, loser_ident) = if first_key < second_key {
        (first_key, second_key, "g1winner", "g1loser1")
    } else {
        (second_key, first_key, "g1loser1", "g1winner")
    };
    let winner_bytes = format!("id: {winner_ident}\n").into_bytes();
    let loser_bytes = format!("id: {loser_ident}\n").into_bytes();
    let winner_path = "manuscript/ch1/_folder.yaml";
    let loser_path = "manuscript/CH1/_folder.yaml";
    let state = state_with(vec![
        (
            winner_key.clone(),
            live_entry(winner_path, "1", 1, &winner_bytes, Some(winner_ident)),
        ),
        (
            loser_key.clone(),
            live_entry(loser_path, "1", 1, &loser_bytes, Some(loser_ident)),
        ),
    ]);
    let (local, mut bytes) = view(vec![
        (
            winner_path,
            &winner_bytes,
            IdentOf::Id(Ident::parse(winner_ident).expect("an id")),
        ),
        (
            loser_path,
            &loser_bytes,
            IdentOf::Id(Ident::parse(loser_ident).expect("an id")),
        ),
    ]);
    bytes.remove(loser_path);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                winner_key.clone(),
                remote_file(winner_path, "1", 1, None, &winner_bytes, Some(winner_ident)),
            ),
            (loser_key.clone(), same("1")),
        ]),
        complete: true,
    };
    let mut remote = remote;
    let slot = remote
        .objects
        .get_mut(&winner_key)
        .expect("the winner object");
    let RemoteObject::File { version, meta, .. } = slot else {
        panic!("the winner object is a file");
    };
    *version = Version::new("1".to_owned());
    meta.stamp = stamp(1);
    let fold = crate::crypto::unicode::fold_path(loser_path);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions = BTreeMap::from([
        (format!("f:{fold}"), Millis::from_u64(0)),
        (
            crate::plan::layout::dir_collision(&crate::crypto::unicode::fold_path(
                "manuscript/ch1",
            )),
            Millis::from_u64(0),
        ),
    ]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(!has_op(&plan, "copy"), "no empty copy of the loser");
    assert!(!has_op(&plan, "write"), "no overwrite of the loser");
    assert!(
        plan.push.iter().all(|p| p.reason != PushReason::Merge),
        "no merge tomb without the loser bytes"
    );
    assert!(
        plan.hold.iter().any(|(k, _)| k == &loser_key),
        "the loser waits instead"
    );
}

#[test]
fn merges_share_no_target_with_per_key_renames() {
    let vault = vault();
    let first = Ident::parse("w1folder").expect("an id");
    let second = Ident::parse("l1folder").expect("an id");
    let first_key = vault.key_of("x.md", &IdentOf::Id(first));
    let second_key = vault.key_of("x.md", &IdentOf::Id(second));
    let (winner_key, loser_key, winner_ident, loser_ident) = if first_key < second_key {
        (first_key, second_key, "w1folder", "l1folder")
    } else {
        (second_key, first_key, "l1folder", "w1folder")
    };
    let winner_base = format!("id: {winner_ident}\n").into_bytes();
    let winner_new = format!("id: {winner_ident}\n# edit\n").into_bytes();
    let loser_base = format!("id: {loser_ident}\n").into_bytes();
    let loser_new = format!("id: {loser_ident}\n# edit\n").into_bytes();
    let winner_entry = "manuscript/Ch1/_folder.yaml";
    let winner_remote = "manuscript/ch1/_folder.yaml";
    let winner_moved = "manuscript/old/_folder.yaml";
    let loser_path = "manuscript/CH1/_folder.yaml";
    let state = state_with(vec![
        (
            winner_key.clone(),
            live_entry(winner_entry, "1", 5, &winner_base, Some(winner_ident)),
        ),
        (
            loser_key.clone(),
            live_entry(loser_path, "1", 5, &loser_base, Some(loser_ident)),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            winner_moved,
            &winner_base,
            IdentOf::Id(Ident::parse(winner_ident).expect("an id")),
        ),
        (
            loser_path,
            &loser_base,
            IdentOf::Id(Ident::parse(loser_ident).expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                winner_key.clone(),
                remote_file(
                    winner_remote,
                    "2",
                    6,
                    Some(stamp(5)),
                    &winner_new,
                    Some(winner_ident),
                ),
            ),
            (
                loser_key.clone(),
                remote_file(
                    loser_path,
                    "2",
                    6,
                    Some(stamp(5)),
                    &loser_new,
                    Some(loser_ident),
                ),
            ),
        ]),
        complete: true,
    };
    let fold = crate::crypto::unicode::fold_path(loser_path);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions = BTreeMap::from([
        (format!("f:{fold}"), Millis::from_u64(0)),
        (
            crate::plan::layout::dir_collision(&crate::crypto::unicode::fold_path(
                "manuscript/ch1",
            )),
            Millis::from_u64(0),
        ),
    ]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    let to_fold: Vec<&str> = plan
        .apply
        .ops
        .iter()
        .filter_map(|op| match op {
            ApplyOp::Rename { to, .. } if crate::crypto::unicode::fold_path(to) == fold => {
                Some(to.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        to_fold,
        vec![winner_remote],
        "one rename takes the winner path, never two"
    );
}

#[test]
fn a_frozen_loser_is_never_merged() {
    let vault = vault();
    let first = Ident::parse("w1folder").expect("an id");
    let second = Ident::parse("l1folder").expect("an id");
    let first_key = vault.key_of("x.md", &IdentOf::Id(first));
    let second_key = vault.key_of("x.md", &IdentOf::Id(second));
    let (winner_key, loser_key, winner_ident, loser_ident) = if first_key < second_key {
        (first_key, second_key, "w1folder", "l1folder")
    } else {
        (second_key, first_key, "l1folder", "w1folder")
    };
    let winner_bytes = format!("id: {winner_ident}\n").into_bytes();
    let loser_bytes = format!("id: {loser_ident}\n").into_bytes();
    let winner_path = "manuscript/ch1/_folder.yaml";
    let loser_path = "manuscript/CH1/_folder.yaml";
    let loser_held = "manuscript/CH1/bad<.md";
    let state = state_with(vec![
        (
            winner_key.clone(),
            live_entry(winner_path, "1", 5, &winner_bytes, Some(winner_ident)),
        ),
        (
            loser_key.clone(),
            live_entry(loser_path, "1", 5, &loser_bytes, Some(loser_ident)),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            winner_path,
            &winner_bytes,
            IdentOf::Id(Ident::parse(winner_ident).expect("an id")),
        ),
        (
            loser_held,
            &loser_bytes,
            IdentOf::Id(Ident::parse(loser_ident).expect("an id")),
        ),
    ]);
    let winner_open = RemoteObject::File {
        version: Version::new("1".to_owned()),
        meta: FileMeta {
            path: winner_path.to_owned(),
            stamp: stamp(5),
            base: None,
            size: winner_bytes.len() as u64,
            blake3: B3::of(&winner_bytes),
            deflate: false,
            blob: None,
            ident: Ident::parse(winner_ident),
            rule: 1,
        },
        content: winner_bytes.clone(),
    };
    let remote = RemoteView {
        objects: BTreeMap::from([
            (winner_key.clone(), winner_open),
            (loser_key.clone(), same("1")),
        ]),
        complete: true,
    };
    let fold = crate::crypto::unicode::fold_path(loser_path);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions = BTreeMap::from([
        (format!("f:{fold}"), Millis::from_u64(0)),
        (
            crate::plan::layout::dir_collision(&crate::crypto::unicode::fold_path(
                "manuscript/ch1",
            )),
            Millis::from_u64(0),
        ),
    ]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.push.is_empty(), "a frozen key is never pushed");
    assert!(plan.apply.ops.is_empty(), "a frozen key is never applied");
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &loser_key && *h == Hold::Frozen),
        "the loser stays frozen"
    );
}

#[test]
fn a_parked_loser_is_never_merged() {
    let vault = vault();
    let first = Ident::parse("w1folder").expect("an id");
    let second = Ident::parse("l1folder").expect("an id");
    let first_key = vault.key_of("x.md", &IdentOf::Id(first));
    let second_key = vault.key_of("x.md", &IdentOf::Id(second));
    let (winner_key, loser_key, winner_ident, loser_ident) = if first_key < second_key {
        (first_key, second_key, "w1folder", "l1folder")
    } else {
        (second_key, first_key, "l1folder", "w1folder")
    };
    let winner_bytes = format!("id: {winner_ident}\n").into_bytes();
    let loser_bytes = format!("id: {loser_ident}\n").into_bytes();
    let winner_path = "manuscript/ch1/_folder.yaml";
    let loser_path = "manuscript/CH1/_folder.yaml";
    let mut state = state_with(vec![
        (
            winner_key.clone(),
            live_entry(winner_path, "1", 5, &winner_bytes, Some(winner_ident)),
        ),
        (
            loser_key.clone(),
            live_entry(loser_path, "1", 5, &loser_bytes, Some(loser_ident)),
        ),
    ]);
    state.parked.insert(
        (loser_key.clone(), crate::model::Lane::Writes),
        crate::state::Park {
            status: 413,
            max: Some(10),
            app: "1.0.0".to_owned(),
        },
    );
    let (local, bytes) = view(vec![
        (
            winner_path,
            &winner_bytes,
            IdentOf::Id(Ident::parse(winner_ident).expect("an id")),
        ),
        (
            loser_path,
            &loser_bytes,
            IdentOf::Id(Ident::parse(loser_ident).expect("an id")),
        ),
    ]);
    let winner_open = RemoteObject::File {
        version: Version::new("1".to_owned()),
        meta: FileMeta {
            path: winner_path.to_owned(),
            stamp: stamp(5),
            base: None,
            size: winner_bytes.len() as u64,
            blake3: B3::of(&winner_bytes),
            deflate: false,
            blob: None,
            ident: Ident::parse(winner_ident),
            rule: 1,
        },
        content: winner_bytes.clone(),
    };
    let remote = RemoteView {
        objects: BTreeMap::from([
            (winner_key.clone(), winner_open),
            (loser_key.clone(), same("1")),
        ]),
        complete: true,
    };
    let fold = crate::crypto::unicode::fold_path(loser_path);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions = BTreeMap::from([
        (format!("f:{fold}"), Millis::from_u64(0)),
        (
            crate::plan::layout::dir_collision(&crate::crypto::unicode::fold_path(
                "manuscript/ch1",
            )),
            Millis::from_u64(0),
        ),
    ]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.push.is_empty(), "a parked key sends nothing");
    assert!(plan.apply.ops.is_empty(), "a parked loser is left alone");
    assert!(
        plan.hold.iter().any(|(k, _)| k == &loser_key),
        "the loser waits instead"
    );
}

#[test]
fn a_merge_waits_for_a_newer_remote_before_tombing() {
    let vault = vault();
    let first = Ident::parse("w1folder").expect("an id");
    let second = Ident::parse("l1folder").expect("an id");
    let first_key = vault.key_of("x.md", &IdentOf::Id(first));
    let second_key = vault.key_of("x.md", &IdentOf::Id(second));
    let (winner_key, loser_key, winner_ident, loser_ident) = if first_key < second_key {
        (first_key, second_key, "w1folder", "l1folder")
    } else {
        (second_key, first_key, "l1folder", "w1folder")
    };
    let winner_bytes = format!("id: {winner_ident}\n").into_bytes();
    let loser_bytes = format!("id: {loser_ident}\n").into_bytes();
    let newer_bytes = format!("id: {loser_ident}\ntitle: new\n").into_bytes();
    let winner_path = "manuscript/ch1/_folder.yaml";
    let loser_path = "manuscript/CH1/_folder.yaml";
    let state = state_with(vec![
        (
            winner_key.clone(),
            live_entry(winner_path, "1", 5, &winner_bytes, Some(winner_ident)),
        ),
        (
            loser_key.clone(),
            live_entry(loser_path, "1", 5, &loser_bytes, Some(loser_ident)),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            winner_path,
            &winner_bytes,
            IdentOf::Id(Ident::parse(winner_ident).expect("an id")),
        ),
        (
            loser_path,
            &loser_bytes,
            IdentOf::Id(Ident::parse(loser_ident).expect("an id")),
        ),
    ]);
    let winner_open = RemoteObject::File {
        version: Version::new("1".to_owned()),
        meta: FileMeta {
            path: winner_path.to_owned(),
            stamp: stamp(5),
            base: None,
            size: winner_bytes.len() as u64,
            blake3: B3::of(&winner_bytes),
            deflate: false,
            blob: None,
            ident: Ident::parse(winner_ident),
            rule: 1,
        },
        content: winner_bytes.clone(),
    };
    let remote = RemoteView {
        objects: BTreeMap::from([
            (winner_key.clone(), winner_open),
            (
                loser_key.clone(),
                remote_file(
                    loser_path,
                    "2",
                    6,
                    Some(stamp(5)),
                    &newer_bytes,
                    Some(loser_ident),
                ),
            ),
        ]),
        complete: true,
    };
    let fold = crate::crypto::unicode::fold_path(loser_path);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.collisions = BTreeMap::from([
        (format!("f:{fold}"), Millis::from_u64(0)),
        (
            crate::plan::layout::dir_collision(&crate::crypto::unicode::fold_path(
                "manuscript/ch1",
            )),
            Millis::from_u64(0),
        ),
    ]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.iter().all(|p| p.reason != PushReason::Merge),
        "no merge tomb goes against a newer remote"
    );
    assert!(
        plan.adopt.iter().all(|(k, _)| k != &loser_key),
        "no adopt while the twin holds the target"
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &loser_key && *h == Hold::Unplaced),
        "the loser waits as Unplaced"
    );
}

#[test]
fn a_lone_clash_copy_at_a_parked_path_parks_its_push() {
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
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(has_op(&plan, "copy"), "the unparked clash copies theirs");
    assert!(!has_op(&plan, "write"), "ours stays: no write");
    assert!(
        has_push(&plan, PushReason::Clash),
        "the unparked clash pushes"
    );
    let mut ctx = ctx();
    ctx.apply_failed_cooldown
        .insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(!has_op(&plan, "copy"), "the parked clash copies nothing");
    assert!(
        plan.push.iter().all(|p| p.key != key),
        "no push replaces theirs without its copy: {:?}",
        plan.push
            .iter()
            .map(|p| (&p.path, p.reason))
            .collect::<Vec<_>>()
    );
    assert!(
        plan.adopt.iter().all(|(k, _)| k != &key),
        "the parked clash adopts nothing"
    );
}

#[test]
fn a_clash_that_waits_on_an_occupied_target_copies_nothing() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let ours = b"---\nid: s1scene1\n---\nbody\nours\n";
    let theirs = b"---\nid: s1scene1\n---\nbody\ntheirs\n";
    let other = b"another file\n";
    let id = |text: &str| IdentOf::Id(Ident::parse(text).expect("an id"));
    let key = vault.key_of("manuscript/a.md", &id("s1scene1"));
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![
        ("manuscript/a.md", ours, id("s1scene1")),
        ("manuscript/b.md", other, IdentOf::NoId),
    ]);
    if let Some(found) = local.files.get_mut("manuscript/b.md") {
        found.blake3 = None;
    }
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
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unplaced),
        "the key waits on the occupied target: {:?}",
        plan.hold
    );
    assert!(
        !has_op(&plan, "copy"),
        "a waiting key copies nothing: {:?}",
        plan.apply.ops
    );
}
