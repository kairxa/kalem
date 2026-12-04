use super::*;

#[test]
fn absent_files_write_and_absent_tombs_adopt() {
    let vault = vault();
    let content = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "2", 2, None, content, Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(has_op(&plan, "write"), "an absent file is written");
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert_eq!(plan.adopt.len(), 1, "an absent tomb adopts");
}

#[test]
fn a_tomb_with_a_new_file_and_an_oid_without_an_entry_clash() {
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
    let content = b"plain bytes";
    let key = vault.key_of("research/n.bin", &IdentOf::Out);
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![("research/n.bin", content, IdentOf::Out)]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            remote_file("research/n.bin", "2", 2, None, b"other bytes", None),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert_copy(&plan, crate::local::CopyOrigin::OtherClash, b"other bytes");
    assert!(has_push(&plan, PushReason::Clash));
}

#[test]
fn one_ident_is_one_file_adopts_equal_and_copies_differing() {
    let vault = vault();
    let content = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "wherever.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/moved.md",
        content,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "2", 2, None, content, Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert_eq!(plan.adopt.len(), 1, "equal bytes adopt");
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/moved.md",
        b"---\nid: s1scene1\n---\nours\n",
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            remote_file(
                "manuscript/a.md",
                "2",
                2,
                None,
                b"---\nid: s1scene1\n---\ntheirs\n",
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert_copy(
        &plan,
        crate::local::CopyOrigin::LocalPreserved,
        b"---\nid: s1scene1\n---\nours\n",
    );
    assert!(has_op(&plan, "write"), "theirs is written");
}

#[test]
fn an_edit_that_meets_a_move_takes_the_remote_path_with_no_copy() {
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
                base,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(!has_op(&plan, "copy"), "an edit plus a move copies nothing");
    assert!(has_op(&plan, "rename"), "ours moves to theirs");
    assert!(has_push(&plan, PushReason::Edit), "ours is pushed");
}

#[test]
fn a_move_that_meets_an_edit_writes_theirs_and_pushes_our_path() {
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
    assert!(!has_op(&plan, "copy"), "a move plus an edit copies nothing");
    assert!(has_op(&plan, "write"), "theirs is written");
    assert!(
        !has_op(&plan, "rename"),
        "no adopt-back: ours already sits at our path (D2)"
    );
    assert_eq!(plan.push.len(), 1, "our path pushes once");
    let push = &plan.push[0];
    assert_eq!(push.path, "manuscript/b.md", "our path goes");
    assert!(
        matches!(&push.cond, Cond::IfMatch(v) if v.as_str() == "2"),
        "If-Match theirs"
    );
    assert_eq!(
        push.blake3,
        Some(B3::of(theirs)),
        "their bytes go, so the send-time read matches"
    );
    assert_eq!(push.base, Some(other_stamp(2)), "base cites theirs");
    assert_eq!(push.reason, PushReason::Edit, "an edit, not a clash");
}

#[test]
fn a_merge_write_follows_its_claim_dodge() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let holder_bytes = b"---\nid: s2scene2\n---\nholder\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let holder = vault.key_of(
        "manuscript/b.md",
        &IdentOf::Id(Ident::parse("s2scene2").expect("an id")),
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
        objects: BTreeMap::from([
            (
                key.clone(),
                remote_file(
                    "manuscript/a.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    theirs,
                    Some("s1scene1"),
                ),
            ),
            (
                holder.clone(),
                remote_file(
                    "manuscript/b.md",
                    "9",
                    9,
                    None,
                    holder_bytes,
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
    assert_eq!(
        renames,
        [("manuscript/b.md".to_owned(), "manuscript/b-2.md".to_owned())],
        "our file dodges to a free name: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().any(|push| {
            push.key == key
                && push.path == "manuscript/b-2.md"
                && push.blake3 == Some(B3::of(theirs))
        }),
        "our path pushes their bytes at the free name: {:?}",
        plan.push
    );
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Write { path, bytes, .. }
            if path == "manuscript/b-2.md" && bytes.bytes() == theirs)),
        "the merge write follows the dodge: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Write { path, .. } if path == "manuscript/b.md")),
        "the holder's download still lands: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "ours still adopts theirs"
    );
}

#[test]
fn every_held_form_renames_ours_to_where_theirs_lands() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let ident = || IdentOf::Id(Ident::parse("s1scene1").expect("an id"));
    let key = vault.key_of("manuscript/a.md", &ident());
    let newer = remote_file(
        "manuscript/b.md",
        "2",
        2,
        Some(stamp(1)),
        theirs,
        Some("s1scene1"),
    );
    let doubted = remote_file(
        "manuscript/b.md",
        "9",
        2,
        Some(other_stamp(1)),
        theirs,
        Some("s1scene1"),
    );
    let cases = [
        (
            "a held recreation over our tomb",
            tomb_entry("manuscript/a.md", "1", 1, Some("s1scene1")),
            newer,
            false,
        ),
        (
            "an escalated doubt over our live entry",
            live_entry("manuscript/a.md", "1", 5, base, Some("s1scene1")),
            doubted.clone(),
            true,
        ),
        (
            "an escalated doubt over our tomb",
            tomb_entry("manuscript/a.md", "1", 5, Some("s1scene1")),
            doubted,
            true,
        ),
    ];
    for (name, entry, object, doubt) in cases {
        let state = state_with(vec![(key.clone(), entry)]);
        let (local, bytes) = view(vec![("manuscript/moved.md", ours, ident())]);
        let remote = RemoteView {
            objects: BTreeMap::from([(key.clone(), object)]),
            complete: true,
        };
        let mut ctx = ctx();
        ctx.repeating.insert("manuscript/moved.md".to_owned());
        if doubt {
            ctx.now = Millis::from_u64(61_000);
            ctx.doubts.insert(key.clone(), Millis::from_u64(0));
        }
        let plan = run(&state, &local, &remote, &ctx, &bytes);
        assert_copy(&plan, crate::local::CopyOrigin::LocalPreserved, ours);
        assert!(
            has_op(&plan, "write"),
            "{name}: theirs lands: {:?}",
            plan.apply.ops
        );
        assert_eq!(
            stale_by_construction(&plan, &local),
            None,
            "{name}: every op finds what it expects"
        );
        assert!(plan.push.is_empty(), "{name}: a held file pushes nothing");
    }
}

#[test]
fn one_put_per_move_and_no_tomb() {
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
        "manuscript/b.md",
        base,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            remote_file("manuscript/a.md", "1", 1, None, base, Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut remote = remote;
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let slot = remote.objects.get_mut(&key).expect("the test key");
    let RemoteObject::File { version, meta, .. } = slot else {
        panic!("the test object is a file");
    };
    *version = Version::new("1".to_owned());
    meta.stamp = stamp(1);
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert_eq!(plan.push.len(), 1, "one PUT per move");
    assert!(has_push(&plan, PushReason::Edit));
    assert!(
        plan.push[0].blake3.is_some(),
        "a move is a write, not a tomb"
    );
}

#[test]
fn a_move_beats_a_delete() {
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
        "manuscript/b.md",
        base,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(has_push(&plan, PushReason::Clash), "a move beats a delete");
}

#[test]
fn no_placement_inside_the_grace_and_an_edited_loser_places_after() {
    let vault = vault();
    let a_content = b"---\nid: a1scene1\n---\na\n";
    let b_content = b"---\nid: b1scene1\n---\nb\n";
    let a_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let b_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    let (winner, loser) = if a_key < b_key {
        (a_key, b_key)
    } else {
        (b_key, a_key)
    };
    let _ = winner;
    let state = state_with(vec![
        (
            vault.key_of(
                "x.md",
                &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
            ),
            live_entry("manuscript/Scene.md", "1", 1, a_content, Some("a1scene1")),
        ),
        (
            vault.key_of(
                "x.md",
                &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
            ),
            live_entry("manuscript/scene.md", "1", 1, b_content, Some("b1scene1")),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "manuscript/Scene.md",
            a_content,
            IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
        ),
        (
            "manuscript/scene.md",
            b_content,
            IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                vault.key_of(
                    "x.md",
                    &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
                ),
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
                vault.key_of(
                    "x.md",
                    &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
                ),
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
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(1_000);
    ctx.collisions.insert(
        crate::plan::layout::file_collision(&crate::crypto::unicode::fold_path(
            "manuscript/Scene.md",
        )),
        Millis::from_u64(1_000),
    );
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.hold.iter().any(|(_, h)| *h == Hold::Unplaced),
        "a collision waits inside its grace"
    );
    assert!(
        !has_push(&plan, PushReason::Place),
        "no placement inside the grace"
    );
    let mut after = PlanCtx {
        now: Millis::from_u64(61_001 + 1_000),
        ..PlanCtx::default()
    };
    after.collisions.insert(
        crate::plan::layout::file_collision(&crate::crypto::unicode::fold_path(
            "manuscript/Scene.md",
        )),
        Millis::from_u64(1_000),
    );
    let edited = b"---\nid: b1scene1\n---\nb edited\n";
    let (local, bytes) = view(vec![
        (
            "manuscript/Scene.md",
            a_content,
            IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
        ),
        (
            "manuscript/scene.md",
            edited,
            IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
        ),
    ]);
    let plan = run(&state, &local, &remote, &after, &bytes);
    assert!(
        has_push(&plan, PushReason::Place) || has_push(&plan, PushReason::Edit),
        "an edited loser is placed after the grace"
    );
    let _ = loser;
}

#[test]
fn every_d0_push_takes_the_view_spelling() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let edited = b"---\nid: s1scene1\n---\nbody plus\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/CH1/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![(
        "manuscript/ch1/a.md",
        edited,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local.case_insensitive = true;
    let other = b"---\nid: o1scene1\n---\no\n";
    let other_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("o1scene1").expect("an id")),
    );
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                RemoteObject::File {
                    version: Version::new("1".to_owned()),
                    meta: FileMeta {
                        path: "manuscript/CH1/a.md".to_owned(),
                        stamp: stamp(1),
                        base: None,
                        size: base.len() as u64,
                        blake3: B3::of(base),
                        deflate: false,
                        blob: None,
                        ident: Ident::parse("s1scene1"),
                        rule: 1,
                    },
                    content: base.to_vec(),
                },
            ),
            (
                other_key,
                remote_file("manuscript/CH1/o.md", "1", 1, None, other, Some("o1scene1")),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert_eq!(plan.push.len(), 1, "one push");
    assert!(
        plan.push[0].path.starts_with("manuscript/CH1/"),
        "the push takes the view spelling, got {}",
        plan.push[0].path
    );
}

#[test]
fn a_hand_edited_id_tombs_then_creates() {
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
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "manuscript/a.md".to_owned(),
                    stamp: stamp(1),
                    base: None,
                    size: old_content.len() as u64,
                    blake3: B3::of(old_content),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("oldscene"),
                    rule: 1,
                },
                content: old_content.to_vec(),
            },
        )]),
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
        plan.push
            .iter()
            .any(|p| p.key == old_key && p.blake3.is_none()),
        "the old key tombs"
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.blake3.is_some()),
        "the new key creates"
    );
}

#[test]
fn an_ident_less_rename_creates_then_vanishes_and_freezes_behind_a_held_target() {
    let vault = vault();
    let content = b"plain bytes";
    let old_key = vault.key_of("research/a.bin", &IdentOf::Out);
    let new_key = vault.key_of("research/b.bin", &IdentOf::Out);
    let state = state_with(vec![(
        old_key.clone(),
        live_entry("research/a.bin", "1", 1, content, None),
    )]);
    let (local, bytes) = view(vec![("research/b.bin", content, IdentOf::Out)]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "research/a.bin".to_owned(),
                    stamp: stamp(1),
                    base: None,
                    size: content.len() as u64,
                    blake3: B3::of(content),
                    deflate: false,
                    blob: None,
                    ident: None,
                    rule: 1,
                },
                content: content.to_vec(),
            },
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    ctx.vanish_seen.insert(old_key.clone(), 0);
    ctx.scan_index = 1;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create),
        "the new key creates first"
    );
    assert!(
        !plan.push.iter().any(|p| p.key == old_key),
        "the old key waits for its create"
    );
    let (local, bytes) = view(vec![("research/b<.bin", content, IdentOf::Out)]);
    let new_key = vault.key_of("research/b<.bin", &IdentOf::Out);
    let _ = new_key;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &old_key && *h == Hold::Frozen),
        "the old key freezes behind a held target"
    );
}

#[test]
fn a_hand_edited_id_onto_a_held_name_freezes_with_no_tomb() {
    let vault = vault();
    let old_content = b"---\nid: oldscene\n---\nbody\n";
    let new_content = b"---\nid: newscene\n---\nbody\n";
    let old_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("oldscene").expect("an id")),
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
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "manuscript/a.md".to_owned(),
                    stamp: stamp(1),
                    base: None,
                    size: old_content.len() as u64,
                    blake3: B3::of(old_content),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("oldscene"),
                    rule: 1,
                },
                content: old_content.to_vec(),
            },
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    ctx.vanish_seen.insert(old_key.clone(), 0);
    ctx.scan_index = 1;
    ctx.repeating.insert("manuscript/a.md".to_owned());
    ctx.origins
        .insert("manuscript/a.md".to_owned(), SchedOrigin::Kalem);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &old_key && *h == Hold::Frozen),
        "the old key freezes"
    );
    assert!(
        !plan.push.iter().any(|p| p.key == old_key),
        "no tomb behind a held target"
    );
}

#[test]
fn a_scope_crossing_creates_then_vanishes() {
    let vault = vault();
    let content = b"plain bytes";
    let old_key = vault.key_of("research/x.md", &IdentOf::NoId);
    let new_key = vault.key_of("x.txt", &IdentOf::Out);
    assert_ne!(old_key, new_key, "a crossing changes keys");
    let state = state_with(vec![(
        old_key.clone(),
        live_entry("research/x.md", "1", 1, content, None),
    )]);
    let (local, bytes) = view(vec![("x.txt", content, IdentOf::Out)]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "research/x.md".to_owned(),
                    stamp: stamp(1),
                    base: None,
                    size: content.len() as u64,
                    blake3: B3::of(content),
                    deflate: false,
                    blob: None,
                    ident: None,
                    rule: 1,
                },
                content: content.to_vec(),
            },
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    ctx.vanish_seen.insert(old_key.clone(), 0);
    ctx.scan_index = 1;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.iter().any(|p| p.key == new_key),
        "the new key creates"
    );
}

#[test]
fn one_ident_with_missing_bytes_waits_for_the_join() {
    let vault = vault();
    let key = vault.key_of(
        "wherever.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, mut bytes) = view(vec![(
        "manuscript/moved.md",
        b"---\nid: s1scene1\n---\nours\n",
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    bytes.remove("manuscript/moved.md");
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/a.md",
                "2",
                2,
                None,
                b"---\nid: s1scene1\n---\ntheirs\n",
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.apply.ops.is_empty(),
        "a join without our bytes applies nothing"
    );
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
        "theirs stays pending"
    );
}

#[test]
fn a_tomb_with_a_recreation_adopts_a_newer_tomb_and_creates() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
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
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.adopt
            .iter()
            .any(|(k, e)| k == &key && e.version == Version::new("2".to_owned())),
        "the newer tomb is adopted"
    );
    assert!(
        plan.push.iter().any(|p| p.key == key
            && p.reason == PushReason::Create
            && p.blake3 == Some(B3::of(ours))
            && p.base.is_none()
            && matches!(&p.cond, Cond::IfMatch(v) if *v == Version::new("2".to_owned()))),
        "the recreation creates If-Match the tomb, rebased"
    );
}
