use super::*;

#[test]
fn a_doubt_waits_and_a_stale_one_sends_no_put() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let old = b"---\nid: s1scene1\n---\nold\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 5, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        base,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            RemoteObject::File {
                version: Version::new("9".to_owned()),
                meta: FileMeta {
                    path: "manuscript/a.md".to_owned(),
                    stamp: other_stamp(2),
                    base: Some(other_stamp(1)),
                    size: old.len() as u64,
                    blake3: B3::of(old),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("s1scene1"),
                    rule: 1,
                },
                content: old.to_vec(),
            },
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.apply.ops.is_empty(), "a doubt applies nothing");
    assert!(plan.push.is_empty(), "a doubt pushes nothing");
    assert!(
        plan.pending.iter().any(|(k, _)| k == &key),
        "a doubt stays pending"
    );
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.doubts.insert(key.clone(), Millis::from_u64(0));
    ctx.stale_doubts.insert(key.clone());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.push.is_empty(), "a stale doubt sends no PUT");
}

#[test]
fn a_non_holder_has_no_key_and_one_at_its_path_is_its_file() {
    let vault = vault();
    let good = b"---\nid: s1scene1\n---\nbody\n";
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![
        (
            "manuscript/a.md",
            good,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            "manuscript/copy.md",
            good,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
    ]);
    let remote = RemoteView::empty();
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert_eq!(plan.push.len(), 1, "a non-holder pushes nothing");
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, good, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![
        (
            "manuscript/a.md",
            good,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            "manuscript/b.md",
            good,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "manuscript/a.md".to_owned(),
                    stamp: stamp(1),
                    base: None,
                    size: good.len() as u64,
                    blake3: B3::of(good),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("s1scene1"),
                    rule: 1,
                },
                content: good.to_vec(),
            },
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.push.is_empty(), "equal files push nothing");
    assert!(
        !plan
            .apply
            .ops
            .iter()
            .any(|op| matches!(op, ApplyOp::Remove { .. })),
        "a pasted id removes nothing"
    );
}

#[test]
fn a_listed_stray_defers_nothing_after_a_restart() {
    let vault = vault();
    let victim = b"---\nid: v1scene1\n---\nv\n";
    let victim_key = vault.key_of(
        "manuscript/v.md",
        &IdentOf::Id(Ident::parse("v1scene1").expect("an id")),
    );
    let mut state = state_with(vec![(
        victim_key.clone(),
        live_entry("manuscript/v.md", "1", 1, victim, Some("v1scene1")),
    )]);
    let stray = b"broken {{{";
    state
        .strays
        .insert("research/stray.md".to_owned(), stray.len() as u64);
    let (local, bytes) = view(vec![(
        "research/stray.md",
        stray,
        IdentOf::Unparseable { ident: None },
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            victim_key.clone(),
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "manuscript/v.md".to_owned(),
                    stamp: stamp(1),
                    base: None,
                    size: victim.len() as u64,
                    blake3: B3::of(victim),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("v1scene1"),
                    rule: 1,
                },
                content: victim.to_vec(),
            },
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.scan_index = 0;
    ctx.vanish_candidates.insert(victim_key.clone());
    ctx.vanish_seen.insert(victim_key.clone(), 0);
    ctx.unknown_seen.insert("research/stray.md".to_owned(), 0);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.iter().any(|p| p.key == victim_key),
        "a listed stray defers nothing"
    );
}

#[test]
fn an_unreadable_file_waits_for_a_newer_file() {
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
    let (mut local, mut bytes) = view(vec![("manuscript/a.md", base, IdentOf::NoId)]);
    local
        .files
        .get_mut("manuscript/a.md")
        .expect("the test file")
        .blake3 = None;
    bytes.remove("manuscript/a.md");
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
        !plan.adopt.iter().any(|(k, _)| k == &key),
        "no adopt past bytes this device never wrote"
    );
    assert!(
        !has_op(&plan, "copy") && !has_op(&plan, "write"),
        "an unreadable file waits"
    );
    assert!(
        plan.pending.iter().any(|(k, _)| k == &key),
        "theirs stays pending"
    );
    let oid = vault.key_of("research/n.bin", &IdentOf::Out);
    let state = state_with(vec![(
        oid.clone(),
        live_entry("research/n.bin", "1", 1, b"plain", None),
    )]);
    let (mut local, mut bytes) = view(vec![("research/n.bin", b"plain", IdentOf::Out)]);
    local
        .files
        .get_mut("research/n.bin")
        .expect("the test file")
        .blake3 = None;
    bytes.remove("research/n.bin");
    let remote = RemoteView {
        objects: BTreeMap::from([(
            oid.clone(),
            remote_file("research/n.bin", "2", 2, Some(stamp(1)), b"newer", None),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !plan.adopt.iter().any(|(k, _)| k == &oid),
        "no adopt without the write"
    );
    assert!(!has_op(&plan, "write"));
}

#[test]
fn c5_step8a_3_escalated_doubts_push_doubt_with_and_without_heads() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let old = b"---\nid: s1scene1\n---\nold\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let mut state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 12, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        base,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let mut remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            RemoteObject::File {
                version: Version::new("9".to_owned()),
                meta: FileMeta {
                    path: "manuscript/a.md".to_owned(),
                    stamp: other_stamp(9),
                    base: Some(other_stamp(8)),
                    size: old.len() as u64,
                    blake3: B3::of(old),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("s1scene1"),
                    rule: 1,
                },
                content: old.to_vec(),
            },
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.doubts.insert(key.clone(), Millis::from_u64(0));
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        !has_op(&plan, "write"),
        "the older bytes never overwrite ours"
    );
    assert_copy(&plan, crate::local::CopyOrigin::OtherPreserved, old);
    assert!(
        plan.push.iter().any(|p| p.key == key
            && p.reason == PushReason::Doubt
            && p.base == Some(other_stamp(9))
            && p.blake3 == Some(B3::of(base))
            && matches!(&p.cond, Cond::IfMatch(v) if *v == Version::new("9".to_owned()))),
        "ours is pushed If-Match theirs, tagged Doubt"
    );

    let head_dev = device("bbbbbbbb");
    state.history.heads.insert(
        head_dev.clone(),
        crate::state::HeadRecord {
            evidence: crate::hist::HeadEvidence {
                scope: vault.rpid.clone(),
                key: crate::hist::HistoryKey::new(head_dev, 1).unwrap(),
                tx_id: [0; 16],
                parent: None,
                digest: B3::of(b""),
            },
            version: Version::new("head".to_owned()),
            archive_complete: true,
            archive_bids: BTreeSet::new(),
            row_hash: [0; 32],
            marker: None,
        },
    );
    state
        .history
        .observe(crate::crypto::ids::decode_id(key.id()).unwrap(), &stamp(12));
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        !has_op(&plan, "copy"),
        "known rollback without an exact reread"
    );
    assert!(plan.push.is_empty());
    assert!(
        plan.notices
            .iter()
            .any(|n| { n.key.as_ref() == Some(&key) && n.kind == KeyKind::OldCopy })
    );

    let RemoteObject::File { meta, .. } = remote.objects.get_mut(&key).unwrap() else {
        unreachable!();
    };
    meta.stamp = other_stamp(13);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert_copy(&plan, crate::local::CopyOrigin::OtherPreserved, old);
    assert_eq!(plan.push.len(), 1);
    assert_eq!(plan.push[0].reason, PushReason::Doubt);
    assert_eq!(plan.push[0].base, Some(other_stamp(13)));
}

#[test]
fn an_occupied_rename_holds_its_key_and_adopts_nothing() {
    let vault = vault();
    let content = b"---\nid: s1scene1\n---\nbody\n";
    let id = || IdentOf::Id(Ident::parse("s1scene1").expect("an id"));
    let key = vault.key_of("manuscript/a.md", &id());
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, content, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![
        ("manuscript/a.md", content, id()),
        ("manuscript/B.md", b"loose\n", IdentOf::NoId),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/b.md",
                "2",
                2,
                Some(stamp(1)),
                content,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(!has_op(&plan, "rename"), "the occupied rename waits");
    assert!(
        plan.adopt.iter().all(|(k, _)| k != &key),
        "no adopt while its rename waits"
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unplaced),
        "the key waits as Unplaced"
    );
    assert!(
        plan.push.iter().all(|p| p.key != key),
        "nothing is pushed for it"
    );
}

#[test]
fn an_unreadable_file_waits_for_a_newer_tomb() {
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
    let (mut local, mut bytes) = view(vec![("manuscript/a.md", base, IdentOf::NoId)]);
    local
        .files
        .get_mut("manuscript/a.md")
        .expect("the test file")
        .blake3 = None;
    bytes.remove("manuscript/a.md");
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !plan.adopt.iter().any(|(k, _)| k == &key),
        "the tomb waits for a readable file"
    );
    assert!(!has_op(&plan, "copy"), "no copy of bytes nobody read");
    let oid = vault.key_of("research/n.bin", &IdentOf::Out);
    let state = state_with(vec![(
        oid.clone(),
        live_entry("research/n.bin", "1", 1, b"plain", None),
    )]);
    let (mut local, mut bytes) = view(vec![("research/n.bin", b"plain", IdentOf::Out)]);
    local
        .files
        .get_mut("research/n.bin")
        .expect("the test file")
        .blake3 = None;
    bytes.remove("research/n.bin");
    let remote = RemoteView {
        objects: BTreeMap::from([(
            oid.clone(),
            remote_tomb("research/n.bin", "2", 2, stamp(1), None),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(!plan.adopt.iter().any(|(k, _)| k == &oid), "the tomb waits");
    assert!(!has_op(&plan, "copy"));
}

#[test]
fn a_refused_path_moves_no_valid_file() {
    let vault = vault();
    let a_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let b_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    let (bad_ident, victim_ident) = if a_key < b_key {
        ("a1scene1", "b1scene1")
    } else {
        ("b1scene1", "a1scene1")
    };
    let bad_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse(bad_ident).expect("an id")),
    );
    let victim_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse(victim_ident).expect("an id")),
    );
    let bad_content = format!("---\nid: {bad_ident}\n---\nbad\n").into_bytes();
    let victim_content = format!("---\nid: {victim_ident}\n---\nbody\n").into_bytes();
    let bad_id = IdentOf::Id(Ident::parse(bad_ident).expect("an id"));
    let victim_id = IdentOf::Id(Ident::parse(victim_ident).expect("an id"));
    let state = state_with(vec![
        (
            bad_key.clone(),
            live_entry("manuscript/other.md", "1", 1, &bad_content, Some(bad_ident)),
        ),
        (
            victim_key.clone(),
            live_entry(
                "manuscript/scene.md",
                "1",
                1,
                &victim_content,
                Some(victim_ident),
            ),
        ),
    ]);
    let (local, bytes) = view(vec![
        ("manuscript/other.md", bad_content.as_slice(), bad_id),
        ("manuscript/scene.md", victim_content.as_slice(), victim_id),
    ]);
    let mut remote = RemoteView {
        objects: BTreeMap::from([
            (
                bad_key.clone(),
                remote_file(
                    "manuscript/Scene.md",
                    "1",
                    1,
                    None,
                    &bad_content,
                    Some(bad_ident),
                ),
            ),
            (
                victim_key.clone(),
                remote_file(
                    "manuscript/scene.md",
                    "1",
                    1,
                    None,
                    &victim_content,
                    Some(victim_ident),
                ),
            ),
        ]),
        complete: true,
    };
    let RemoteObject::File { meta, .. } =
        remote.objects.get_mut(&bad_key).expect("the refused key")
    else {
        panic!("the refused object is a file");
    };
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
            .any(|(k, h)| k == &bad_key && *h == Hold::NeedsUpdate),
        "the refused key is held for an update"
    );
    assert!(
        !plan.push.iter().any(|p| p.key == victim_key),
        "a refused path moves no valid file"
    );
    assert!(
        !plan
            .apply
            .ops
            .iter()
            .any(|op| matches!(op, ApplyOp::Rename { from, .. } if from == "manuscript/scene.md")),
        "the valid file stays where it is"
    );
    assert!(
        !plan.push.iter().any(|p| p.key == bad_key),
        "a refused key pushes nothing"
    );
}

#[test]
fn an_escalated_tomb_never_pushes_a_held_file() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 5, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "9", 2, other_stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut held = ctx();
    held.now = Millis::from_u64(61_000);
    held.doubts.insert(key.clone(), Millis::from_u64(0));
    held.repeating.insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &held, &bytes);
    assert!(plan.push.is_empty(), "a held file is never pushed");
    assert!(
        plan.apply.ops.is_empty(),
        "nothing lands over a suspect tomb"
    );
    assert!(
        plan.hold.iter().any(|(k, _)| k == &key),
        "the key waits instead"
    );
    assert!(
        plan.pending.iter().any(|(k, _)| k == &key),
        "the doubt stays pending"
    );
}

#[test]
fn an_escalated_file_meets_a_recreation_as_a_clash() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        tomb_entry("manuscript/a.md", "2", 2, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "9", 1, None, theirs, Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.doubts.insert(key.clone(), Millis::from_u64(0));
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(!has_op(&plan, "write"), "no blind write over a recreation");
    assert_copy(&plan, crate::local::CopyOrigin::OtherPreserved, theirs);
    assert!(
        plan.push.iter().any(|p| p.key == key
            && p.reason == PushReason::Doubt
            && p.blake3 == Some(B3::of(ours))
            && matches!(&p.cond, Cond::IfMatch(v) if *v == Version::new("9".to_owned()))),
        "ours is pushed If-Match theirs, tagged Doubt"
    );
    assert!(
        !plan.adopt.iter().any(|(k, _)| k == &key),
        "no adopt of the older version"
    );
    let (local, bytes) = view(vec![(
        "manuscript/moved.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(!has_op(&plan, "write"), "no write beside the recreation");
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == key && p.reason == PushReason::Doubt),
        "ours is pushed If-Match theirs, tagged Doubt"
    );
    assert!(
        !plan.adopt.iter().any(|(k, _)| k == &key),
        "no adopt of the older version"
    );
}

#[test]
fn an_escalated_doubt_holds_a_file_that_fails_the_line_check() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let broken = b"---\nid: other\n---\nbody plus\n";
    let old = b"---\nid: s1scene1\n---\nold\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 5, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        broken,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            RemoteObject::File {
                version: Version::new("9".to_owned()),
                meta: FileMeta {
                    path: "manuscript/a.md".to_owned(),
                    stamp: other_stamp(2),
                    base: Some(other_stamp(1)),
                    size: old.len() as u64,
                    blake3: B3::of(old),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("s1scene1"),
                    rule: 1,
                },
                content: old.to_vec(),
            },
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.doubts.insert(key.clone(), Millis::from_u64(0));
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.push.is_empty(), "a failing line is never pushed");
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unparseable),
        "held until the line reads"
    );
    assert!(
        plan.pending.iter().any(|(k, _)| k == &key),
        "the doubt stays pending"
    );
}

#[test]
fn an_escalated_tomb_waits_for_an_unparseable_holder() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let broken = b"---\nid: s1scene1\n---\n\xff\xfe broken\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 5, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        broken,
        IdentOf::Unparseable {
            ident: Ident::parse("s1scene1"),
        },
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "9", 2, other_stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.doubts.insert(key.clone(), Millis::from_u64(0));
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.push.is_empty(), "a broken holder is never pushed");
    assert!(
        plan.apply.ops.is_empty(),
        "nothing lands over a suspect tomb"
    );
    assert!(
        plan.hold.iter().any(|(k, _)| k == &key),
        "the key waits instead"
    );
    assert!(
        plan.pending.iter().any(|(k, _)| k == &key),
        "the doubt stays pending"
    );
}

#[test]
fn an_escalated_file_copies_a_held_recreation_before_theirs_lands() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        tomb_entry("manuscript/a.md", "2", 2, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "9", 1, None, theirs, Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.doubts.insert(key.clone(), Millis::from_u64(0));
    ctx.repeating.insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert_copy(&plan, crate::local::CopyOrigin::LocalPreserved, ours);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Write { path, expect: Expect::Is(_), .. } if path == "manuscript/a.md")),
        "theirs is written over ours, never blind"
    );
    assert!(plan.push.is_empty(), "a held file pushes nothing");
}

#[test]
fn an_escalated_doubt_never_moves_an_innocent_key() {
    let vault = vault();
    let first = Ident::parse("k1scene1").expect("an id");
    let second = Ident::parse("k2scene1").expect("an id");
    let first_key = vault.key_of("x.md", &IdentOf::Id(first));
    let second_key = vault.key_of("x.md", &IdentOf::Id(second));
    let (idle_key, doubt_key, idle_ident, doubt_ident) = if first_key < second_key {
        (second_key, first_key, "k2scene1", "k1scene1")
    } else {
        (first_key, second_key, "k1scene1", "k2scene1")
    };
    let idle_bytes = format!("---\nid: {idle_ident}\n---\nidle\n").into_bytes();
    let doubt_bytes = format!("---\nid: {doubt_ident}\n---\nbase\n").into_bytes();
    let stale = format!("---\nid: {doubt_ident}\n---\nstale\n").into_bytes();
    let idle_path = "manuscript/ch1/a.md";
    let doubt_path = "manuscript/ch2/b.md";
    let state = state_with(vec![
        (
            idle_key.clone(),
            live_entry(idle_path, "1", 5, &idle_bytes, Some(idle_ident)),
        ),
        (
            doubt_key.clone(),
            live_entry(doubt_path, "1", 5, &doubt_bytes, Some(doubt_ident)),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            idle_path,
            &idle_bytes,
            IdentOf::Id(Ident::parse(idle_ident).expect("an id")),
        ),
        (
            doubt_path,
            &doubt_bytes,
            IdentOf::Id(Ident::parse(doubt_ident).expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (idle_key.clone(), same("1")),
            (
                doubt_key.clone(),
                remote_file(
                    idle_path,
                    "9",
                    2,
                    Some(other_stamp(1)),
                    &stale,
                    Some(doubt_ident),
                ),
            ),
        ]),
        complete: true,
    };
    let fold = crate::crypto::unicode::fold_path(idle_path);
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(61_000);
    ctx.doubts.insert(doubt_key.clone(), Millis::from_u64(0));
    ctx.collisions = BTreeMap::from([(format!("f:{fold}"), Millis::from_u64(0))]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(!has_op(&plan, "rename"), "no innocent key is placed `-2`");
    assert!(
        plan.push.iter().all(|p| p.key != idle_key),
        "no innocent key is pushed to a stale name"
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == doubt_key && p.reason == PushReason::Doubt),
        "the doubt still escalates per key"
    );
    let first = Ident::parse("f1folder").expect("an id");
    let second = Ident::parse("f2folder").expect("an id");
    let first_key = vault.key_of("x.md", &IdentOf::Id(first));
    let second_key = vault.key_of("x.md", &IdentOf::Id(second));
    let (doubt_key, idle_key, doubt_ident, idle_ident) = if first_key < second_key {
        (first_key, second_key, "f1folder", "f2folder")
    } else {
        (second_key, first_key, "f2folder", "f1folder")
    };
    let idle_bytes = format!("id: {idle_ident}\n").into_bytes();
    let doubt_bytes = format!("id: {doubt_ident}\n").into_bytes();
    let stale = format!("id: {doubt_ident}\n# stale\n").into_bytes();
    let idle_path = "manuscript/ch1/_folder.yaml";
    let doubt_path = "manuscript/ch2/_folder.yaml";
    let state = state_with(vec![
        (
            idle_key.clone(),
            live_entry(idle_path, "1", 5, &idle_bytes, Some(idle_ident)),
        ),
        (
            doubt_key.clone(),
            live_entry(doubt_path, "1", 5, &doubt_bytes, Some(doubt_ident)),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            idle_path,
            &idle_bytes,
            IdentOf::Id(Ident::parse(idle_ident).expect("an id")),
        ),
        (
            doubt_path,
            &doubt_bytes,
            IdentOf::Id(Ident::parse(doubt_ident).expect("an id")),
        ),
    ]);
    let idle_open = RemoteObject::File {
        version: Version::new("1".to_owned()),
        meta: FileMeta {
            path: idle_path.to_owned(),
            stamp: stamp(5),
            base: None,
            size: idle_bytes.len() as u64,
            blake3: B3::of(&idle_bytes),
            deflate: false,
            blob: None,
            ident: Ident::parse(idle_ident),
            rule: 1,
        },
        content: idle_bytes.clone(),
    };
    let remote = RemoteView {
        objects: BTreeMap::from([
            (idle_key.clone(), idle_open),
            (
                doubt_key.clone(),
                remote_file(
                    idle_path,
                    "9",
                    2,
                    Some(other_stamp(1)),
                    &stale,
                    Some(doubt_ident),
                ),
            ),
        ]),
        complete: true,
    };
    let fold = crate::crypto::unicode::fold_path(idle_path);
    let mut ctx2 = PlanCtx {
        now: Millis::from_u64(61_000),
        ..Default::default()
    };
    ctx2.doubts.insert(doubt_key.clone(), Millis::from_u64(0));
    ctx2.collisions = BTreeMap::from([(format!("f:{fold}"), Millis::from_u64(0))]);
    let plan = run(&state, &local, &remote, &ctx2, &bytes);
    assert!(
        plan.push.iter().all(|p| p.reason != PushReason::Merge),
        "no stale path settles into a merge tomb"
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == doubt_key && p.reason == PushReason::Doubt),
        "the doubt still escalates per key"
    );
}

#[test]
fn an_escalated_doubt_names_a_repeating_hold() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let old = b"---\nid: s1scene1\n---\nold\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 5, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            RemoteObject::File {
                version: Version::new("9".to_owned()),
                meta: FileMeta {
                    path: "manuscript/a.md".to_owned(),
                    stamp: other_stamp(2),
                    base: Some(other_stamp(1)),
                    size: old.len() as u64,
                    blake3: B3::of(old),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("s1scene1"),
                    rule: 1,
                },
                content: old.to_vec(),
            },
        )]),
        complete: true,
    };
    let mut held = ctx();
    held.now = Millis::from_u64(61_000);
    held.doubts.insert(key.clone(), Millis::from_u64(0));
    held.repeating.insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &held, &bytes);
    assert_copy(&plan, crate::local::CopyOrigin::LocalPreserved, ours);
    assert!(has_op(&plan, "write"), "theirs is written");
    assert!(plan.push.is_empty(), "a held file pushes nothing");
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Repeating),
        "the hold names its repeating cause"
    );
}

#[test]
fn a_repeating_edit_losing_to_a_tomb_keeps_its_cause() {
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
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut held = ctx();
    held.repeating.insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &held, &bytes);
    assert!(has_op(&plan, "copy"), "held copies ours");
    assert!(has_op(&plan, "remove"), "held removes");
    assert!(plan.push.is_empty(), "held pushes nothing");
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Repeating),
        "the hold names its repeating cause"
    );
}

#[test]
fn a_repeating_file_at_a_tomb_entry_keeps_its_cause() {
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
    assert!(has_op(&plan, "copy"), "ours is copied");
    assert!(has_op(&plan, "write"), "theirs is written");
    assert!(plan.push.is_empty(), "a held file never wins a clash");
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Repeating),
        "the hold names its repeating cause"
    );
}

#[test]
fn a_repeating_edit_in_a_merge_keeps_its_cause() {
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
    let mut held = ctx();
    held.repeating.insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &held, &bytes);
    assert_copy(&plan, crate::local::CopyOrigin::LocalPreserved, ours);
    assert!(has_op(&plan, "write"), "theirs is written");
    assert!(plan.push.is_empty(), "a held file pushes nothing");
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Repeating),
        "the hold names its repeating cause"
    );
}

#[test]
fn a_key_with_a_parked_rename_waits_with_its_write() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/ch1/scene4.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/ch1/scene4.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/ch2/moved0.md",
                "1",
                1,
                None,
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Rename { from, to, .. }
            if from == "manuscript/ch1/scene4.md" && to == "manuscript/ch2/moved0.md")),
        "the join renames to the vault's path: {:?}",
        plan.apply.ops
    );
    assert!(has_op(&plan, "write"), "the join writes");
    assert!(plan.adopt.iter().any(|(k, _)| k == &key), "the join adopts");
    let mut ctx = ctx();
    ctx.apply_failed_cooldown
        .insert("manuscript/ch1/scene4.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply.ops.is_empty(),
        "no op of the parked key survives: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.adopt.iter().all(|(k, _)| k != &key),
        "the parked key adopts nothing"
    );
    assert!(
        plan.push.iter().all(|push| push.key != key),
        "the parked key pushes nothing"
    );
}

#[test]
fn an_adopt_write_onto_another_entry_s_path_records_its_key() {
    let vault = vault();
    let occupant = b"---\nid: s1stayer\n---\nbody\n";
    let moved = b"---\nid: s1stayer\n---\nbody\n";
    let created = b"---\nid: s1newbie\n---\nnew\n";
    let stayer = vault.key_of(
        "manuscript/ch1/scene1.md",
        &IdentOf::Id(Ident::parse("s1stayer").expect("an id")),
    );
    let newbie = vault.key_of(
        "manuscript/ch1/scene1.md",
        &IdentOf::Id(Ident::parse("s1newbie").expect("an id")),
    );
    let state = state_with(vec![(
        stayer.clone(),
        live_entry(
            "manuscript/ch1/scene1.md",
            "1",
            1,
            occupant,
            Some("s1stayer"),
        ),
    )]);
    let (local, bytes) = view(vec![]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                stayer.clone(),
                remote_file(
                    "manuscript/ch1/scene0.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    moved,
                    Some("s1stayer"),
                ),
            ),
            (
                newbie.clone(),
                remote_file(
                    "manuscript/ch1/scene1.md",
                    "9",
                    9,
                    None,
                    created,
                    Some("s1newbie"),
                ),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Write { path, .. } if path == "manuscript/ch1/scene1.md"
        )),
        "the create is written: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &newbie),
        "the create adopts: {:?}",
        plan.adopt
    );
    assert!(
        plan.applying.iter().any(|(k, _)| k == &newbie),
        "the write records under its key, so a stale write cannot adopt: {:?}",
        plan.applying
    );
}

#[test]
fn a_broken_edit_under_a_respelled_folder_is_the_scene_s_held_file() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let broken = b"---\nid: [unclosed\n---\nbody edited\n";
    let key = vault.key_of(
        "manuscript/CH1/x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let disk_path = "manuscript/ch1/x.md";
    let opaque_key = vault.key_of(disk_path, &IdentOf::NoId);
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/CH1/x.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![(
        disk_path,
        broken,
        IdentOf::Unparseable { ident: None },
    )]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "manuscript/CH1/x.md".to_owned(),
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
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.scan_index = 5;
    ctx.unknown_seen.insert(disk_path.to_owned(), 1);
    ctx.opaque_seen.insert(disk_path.to_owned());
    ctx.vanish_seen.insert(key.clone(), 1);
    ctx.vanish_candidates.insert(key.clone());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.iter().all(|p| p.key != opaque_key),
        "the broken edit never pushes at its oid key: {:?}",
        plan.push
            .iter()
            .map(|p| (&p.path, p.reason))
            .collect::<Vec<_>>()
    );
    assert!(
        plan.push
            .iter()
            .all(|p| !(p.key == key && p.reason == PushReason::Delete)),
        "the scene never reads as vanished: {:?}",
        plan.push
            .iter()
            .map(|p| (&p.path, p.reason))
            .collect::<Vec<_>>()
    );
    assert!(
        !plan
            .apply
            .ops
            .iter()
            .any(|op| matches!(op, ApplyOp::Rename { .. })),
        "nothing dodges the broken edit aside: {:?} {:?} {:?}",
        plan.apply.ops,
        plan.push
            .iter()
            .map(|p| (&p.key, &p.path, p.reason))
            .collect::<Vec<_>>(),
        plan.hold
    );
    assert!(
        plan.hold.iter().any(|(k, _)| k == &key),
        "the scene is held by its broken edit: {:?}",
        plan.hold
    );
}

#[test]
fn a_write_into_a_dropped_rename_s_source_waits() {
    let vault = vault();
    let mover = b"---\nid: mover001\n---\nbody\n";
    let twin = b"---\nid: mover001\nbroken: [\n---\nother body\n";
    let newcomer = b"---\nid: newbie01\n---\nbody\n";
    let mover_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("mover001").expect("an id")),
    );
    let new_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("newbie01").expect("an id")),
    );
    let state = state_with(vec![(
        mover_key.clone(),
        live_entry("manuscript/a.md", "1", 1, mover, Some("mover001")),
    )]);
    let (local, bytes) = view(vec![
        (
            "manuscript/a.md",
            mover,
            IdentOf::Id(Ident::parse("mover001").expect("an id")),
        ),
        (
            "manuscript/b.md",
            twin,
            IdentOf::Unparseable {
                ident: Ident::parse("mover001"),
            },
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                mover_key.clone(),
                remote_file(
                    "manuscript/b.md",
                    "2",
                    3,
                    Some(stamp(1)),
                    mover,
                    Some("mover001"),
                ),
            ),
            (
                new_key.clone(),
                remote_file("manuscript/a.md", "3", 4, None, newcomer, Some("newbie01")),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.hold.iter().any(|(k, _)| k == &mover_key),
        "the mover's rename waits behind the twin: {:?}",
        plan.hold
    );
    assert!(
        !plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Write { path, .. } if path == "manuscript/a.md"
        )),
        "no write lands on the mover's unvacated file: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &new_key && *h == Hold::Unplaced),
        "the newcomer waits Unplaced: {:?}",
        plan.hold
    );
}

#[test]
fn a_repeating_file_behind_a_taken_name_waits_instead_of_adopting() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let squatter = b"---\nid: squat001\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let squat_key = vault.key_of(
        "manuscript/c.md",
        &IdentOf::Id(Ident::parse("squat001").expect("an id")),
    );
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
                RemoteObject::File {
                    version: Version::new("1".to_owned()),
                    meta: FileMeta {
                        path: "manuscript/c.md".to_owned(),
                        stamp: stamp(2),
                        base: None,
                        size: squatter.len() as u64,
                        blake3: B3::of(squatter),
                        deflate: false,
                        blob: None,
                        ident: Ident::parse("squat001"),
                        rule: 1,
                    },
                    content: squatter.to_vec(),
                },
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.repeating.insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.adopt.iter().all(|(k, _)| k != &key),
        "a healthy held file never adopts past its move: {:?}",
        plan.adopt
            .iter()
            .map(|(k, e)| (k, &e.path))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_shadowed_twin_with_no_entry_holds_with_its_notice() {
    let vault = vault();
    let old_key = vault.key_of(
        "manuscript/ch1/scene2.md",
        &IdentOf::Id(Ident::parse("simid02").expect("an id")),
    );
    let shadow_key = vault.key_of(
        "manuscript/CH1/scene2.md",
        &IdentOf::Id(Ident::parse("hdvcwhyv").expect("an id")),
    );
    let (local, bytes) = view(vec![
        (
            "manuscript/CH1/scene2.md",
            b"---\nid: hdvcwhyv\n---\na\n",
            IdentOf::Id(Ident::parse("hdvcwhyv").expect("an id")),
        ),
        (
            "manuscript/ch1/scene2.md",
            b"---\nid: y3qkyc0c\n---\nlonger body\n",
            IdentOf::Id(Ident::parse("y3qkyc0c").expect("an id")),
        ),
    ]);
    let tomb = state_with(vec![(
        old_key.clone(),
        tomb_entry("manuscript/ch1/scene2.md", "5", 5, Some("simid02")),
    )]);
    let live = state_with(vec![(
        old_key.clone(),
        live_entry(
            "manuscript/ch1/scene2.md",
            "5",
            5,
            b"---\nid: simid02\n---\nold\n",
            Some("simid02"),
        ),
    )]);
    for state in [tomb, live] {
        let remote = RemoteView {
            objects: BTreeMap::from([(old_key.clone(), same("5"))]),
            complete: true,
        };
        let plan = run(&state, &local, &remote, &ctx(), &bytes);
        assert!(
            plan.hold
                .iter()
                .any(|(k, h)| k == &shadow_key && *h == Hold::Frozen),
            "the shadow's key holds Frozen: {:?}",
            plan.hold
        );
        assert!(
            plan.notices
                .iter()
                .any(|n| n.key.as_ref() == Some(&shadow_key)),
            "with its notice: {:?}",
            plan.notices
        );
        assert!(
            plan.push.iter().all(|p| p.key != shadow_key),
            "the shadow is never pushed: {:?}",
            plan.push
        );
    }
}
