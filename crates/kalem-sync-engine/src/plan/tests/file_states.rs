use super::*;

#[test]
fn an_opaque_file_that_gains_an_ident_moves_keys() {
    let vault = vault();
    let opaque = b"plain bytes";
    let scene = b"---\nid: s1scene1\n---\nplain bytes\n";
    let old_key = vault.key_of("research/note.md", &IdentOf::NoId);
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry("research/note.md", "1", 1, opaque, None),
    )]);
    let (local, bytes) = view(vec![(
        "research/note.md",
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "research/note.md".to_owned(),
                    stamp: stamp(1),
                    base: None,
                    size: opaque.len() as u64,
                    blake3: B3::of(opaque),
                    deflate: false,
                    blob: None,
                    ident: None,
                    rule: 1,
                },
                content: opaque.to_vec(),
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
        "the scene creates at its ident key"
    );
    assert!(
        plan.push.iter().any(|p| p.key == new_key
            && p.reason == PushReason::Create
            && p.path == "research/note.md"),
        "the scene creates at its own path: {:?}",
        plan.push
    );
    assert!(
        !has_op(&plan, "rename"),
        "nothing renames: {:?}",
        plan.apply.ops
    );
    let counted = crate::plan::bulk::count(
        &state,
        &[],
        &[Push {
            key: old_key.clone(),
            reason: PushReason::Delete,
            cond: Cond::IfMatch(Version::new("1".to_owned())),
            path: "research/note.md".to_owned(),
            blake3: None,
            size: None,
            ident: None,
            base: Some(stamp(1)),
        }],
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeSet::new(),
        &BTreeSet::new(),
        &BTreeSet::from([old_key]),
        &[],
        &RemoteView::empty(),
    );
    assert!(counted.is_empty(), "an opaque gain is not counted");
}

#[test]
fn an_opaque_gain_by_a_reacting_write_moves_keys() {
    let vault = vault();
    let opaque = b"plain bytes";
    let scene = b"---\nid: s1scene1\n---\nplain bytes\n";
    let old_key = vault.key_of("research/note.md", &IdentOf::NoId);
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry("research/note.md", "1", 1, opaque, None),
    )]);
    let (local, bytes) = view(vec![(
        "research/note.md",
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "research/note.md".to_owned(),
                    stamp: stamp(1),
                    base: None,
                    size: opaque.len() as u64,
                    blake3: B3::of(opaque),
                    deflate: false,
                    blob: None,
                    ident: None,
                    rule: 1,
                },
                content: opaque.to_vec(),
            },
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    ctx.vanish_seen.insert(old_key.clone(), 0);
    ctx.scan_index = 1;
    ctx.origins
        .insert("research/note.md".to_owned(), SchedOrigin::Other);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create),
        "the scene creates at its ident key: {:?}",
        plan.push
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == old_key && p.reason == PushReason::Delete),
        "the old key tombs: {:?}",
        plan.push
    );
    assert!(
        plan.hold
            .iter()
            .all(|(k, h)| { k != &old_key && k != &new_key || *h != Hold::Unparseable }),
        "neither key holds as unparseable: {:?}",
        plan.hold
    );
}

#[test]
fn an_opaque_file_pushes_after_two_scans_and_is_held_at_an_iid_path() {
    let vault = vault();
    let content = b"plain bytes without an id";
    let key = vault.key_of("research/note.md", &IdentOf::NoId);
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![("research/note.md", content, IdentOf::NoId)]);
    let remote = RemoteView::empty();
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.push.is_empty(), "one scan never pushes opaque");
    let mut ctx = ctx();
    ctx.opaque_seen.insert("research/note.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert_eq!(plan.push.len(), 1, "the second scan pushes");
    assert_eq!(plan.push[0].key, key);
    assert!(plan.push[0].ident.is_none(), "an opaque push carries null");
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let broken = b"not frontmatter at all {{{";
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        broken,
        IdentOf::Unparseable { ident: None },
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "manuscript/a.md".to_owned(),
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
    let plan = run(&state, &local, &remote, &PlanCtx::default(), &bytes);
    assert!(plan.push.is_empty(), "a broken file at its entry is held");
    assert!(
        plan.hold.iter().any(|(_, h)| *h == Hold::Unparseable),
        "held as unparseable"
    );
}

#[test]
fn an_unparseable_file_with_an_id_pushes_without_an_entry_and_holds_with_one() {
    let vault = vault();
    let content = b"---\nid: k7f3q2xd\n---\n\xff\xfe broken\n";
    let key = vault.key_of(
        "x.md",
        &IdentOf::Unparseable {
            ident: Ident::parse("k7f3q2xd"),
        },
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/broken.md",
        content,
        IdentOf::Unparseable {
            ident: Ident::parse("k7f3q2xd"),
        },
    )]);
    let mut full_bytes = bytes;
    full_bytes.insert(
        "manuscript/broken.md".to_owned(),
        b"---\nid: k7f3q2xd\n---\nbody\n".to_vec(),
    );
    let remote = RemoteView::empty();
    let plan = run(&state, &local, &remote, &ctx(), &full_bytes);
    assert!(
        plan.push.iter().any(|p| p.key == key),
        "a broken file without an entry pushes at its ident key"
    );
    let base = b"---\nid: k7f3q2xd\n---\nbody\n";
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/broken.md", "1", 1, base, Some("k7f3q2xd")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "manuscript/broken.md".to_owned(),
                    stamp: stamp(1),
                    base: None,
                    size: base.len() as u64,
                    blake3: B3::of(base),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("k7f3q2xd"),
                    rule: 1,
                },
                content: base.to_vec(),
            },
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &full_bytes);
    assert!(plan.push.is_empty(), "a broken edit stays local");
}

#[test]
fn a_kept_file_whose_line_misses_its_id_is_held() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let kept_wrong = b"---\nid: other001\n---\nbody plus\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key,
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (local, mut bytes) = view(vec![(
        "manuscript/a.md",
        kept_wrong,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    bytes.insert("manuscript/a.md".to_owned(), kept_wrong.to_vec());
    let remote = RemoteView {
        objects: BTreeMap::new(),
        complete: false,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.push.is_empty(), "a kept mismatch never pushes");
    assert!(
        plan.hold.iter().any(|(_, h)| *h == Hold::Unparseable),
        "held until it passes or goes"
    );
}

#[test]
fn plan_holds_objects_that_fail_the_client_check() {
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
    let wrong = b"---\nid: other001\n---\nbody\n";
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            RemoteObject::File {
                version: Version::new("2".to_owned()),
                meta: FileMeta {
                    path: "manuscript/a.md".to_owned(),
                    stamp: other_stamp(2),
                    base: Some(stamp(1)),
                    size: wrong.len() as u64,
                    blake3: B3::of(wrong),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("s1scene1"),
                    rule: 1,
                },
                content: wrong.to_vec(),
            },
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.pending
            .iter()
            .any(|(k, p)| k == &key && matches!(p.hold, Some(PendingHold::Unopenable))),
        "a line mismatch is unopenable"
    );
    assert!(plan.apply.ops.is_empty(), "never applied");
    assert!(plan.push.is_empty(), "never overwritten");
}

#[test]
fn an_applying_state_is_same_and_its_last_state_adopts() {
    let vault = vault();
    let old = b"---\nid: s1scene1\n---\nold\n";
    let new = b"---\nid: s1scene1\n---\nnew\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let mut state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, old, Some("s1scene1")),
    )]);
    state.applying.insert(
        key.clone(),
        Applying {
            version: Version::new("2".to_owned()),
            stamp: other_stamp(2),
            states: vec![
                ("manuscript/a.md".to_owned(), Some(B3::of(old))),
                ("manuscript/a.md".to_owned(), Some(B3::of(new))),
            ],
            place: false,
        },
    );
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        old,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "1", 1, None, old, Some("s1scene1")),
        )]),
        complete: false,
    };
    let mut remote = remote;
    let slot = remote.objects.get_mut(&key).expect("the test key");
    let RemoteObject::File { version, meta, .. } = slot else {
        panic!("the test object is a file");
    };
    *version = Version::new("1".to_owned());
    meta.stamp = stamp(1);
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.push.is_empty(), "an engine-made state never pushes");
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        new,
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
                new,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert_eq!(plan.adopt.len(), 1, "the last state adopts");
    assert_eq!(plan.adopt[0].1.version, Version::new("2".to_owned()));
}

#[test]
fn a_crash_between_a_replacing_record_and_its_remove_leaves_the_tomb_applied() {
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
            version: Version::new("2".to_owned()),
            stamp: other_stamp(2),
            states: vec![
                ("manuscript/a-2.md".to_owned(), Some(B3::of(base))),
                ("manuscript/a-2.md".to_owned(), None),
            ],
            place: false,
        },
    );
    let (local, bytes) = view(vec![]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert_eq!(plan.adopt.len(), 1, "the tomb applies after its crash");
    assert!(matches!(plan.adopt[0].1.base, Base::Tomb));
}

fn l44_remove_receipt_plan(complete: bool) -> (Key, Plan) {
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
            version: Version::new("2".to_owned()),
            stamp: other_stamp(2),
            states: vec![
                ("manuscript/a.md".to_owned(), Some(B3::of(base))),
                ("manuscript/a.md".to_owned(), None),
            ],
            place: false,
        },
    );
    let (mut local, bytes) = view(vec![]);
    local.complete = complete;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    (key, plan)
}

#[test]
fn l44_an_incomplete_scan_missing_the_path_does_not_retire_a_remove_receipt() {
    let (key, plan) = l44_remove_receipt_plan(false);
    assert!(
        plan.adopt.iter().all(|(adopted, _)| adopted != &key),
        "an incomplete view's absence never settles a remove's receipt: {:?}",
        plan.adopt
    );
    assert!(plan.push.is_empty(), "nothing is sent: {:?}", plan.push);
}

#[test]
fn l44_a_complete_scan_missing_the_path_still_retires_a_remove_receipt() {
    let (key, plan) = l44_remove_receipt_plan(true);
    let [(adopted, entry)] = plan.adopt.as_slice() else {
        panic!("expected the tomb to adopt: {:?}", plan.adopt);
    };
    assert_eq!(adopted, &key);
    assert!(matches!(entry.base, Base::Tomb));
    assert_eq!(entry.version, Version::new("2".to_owned()));
}

#[test]
fn a_parked_key_sends_nothing() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let edited = b"---\nid: s1scene1\n---\nbody plus\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let mut state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    state.parked.insert(
        (key.clone(), crate::model::Lane::Writes),
        crate::state::Park {
            status: 413,
            max: Some(10),
            app: "1.0.0".to_owned(),
        },
    );
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        edited,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "manuscript/a.md".to_owned(),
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
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.push.is_empty(), "a parked key sends nothing");
}

#[test]
fn an_unknown_file_blocks_its_entry_and_defers_only_within_one_scan() {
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
        b"broken {{{",
        IdentOf::Unparseable { ident: None },
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "manuscript/a.md".to_owned(),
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
    ctx.vanish_candidates.insert(key.clone());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.push.is_empty(), "an unknown file at its path blocks");
    let victim = b"---\nid: v1scene1\n---\nv\n";
    let victim_key = vault.key_of(
        "manuscript/v.md",
        &IdentOf::Id(Ident::parse("v1scene1").expect("an id")),
    );
    let mut state = state_with(vec![(
        victim_key.clone(),
        live_entry("manuscript/v.md", "1", 1, victim, Some("v1scene1")),
    )]);
    state.strays = BTreeMap::new();
    let (local, bytes) = view(vec![(
        "research/stray.md",
        b"broken {{{",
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
    let mut ctx2 = PlanCtx {
        scan_index: 10,
        ..PlanCtx::default()
    };
    ctx2.vanish_candidates.insert(victim_key.clone());
    ctx2.vanish_seen.insert(victim_key.clone(), 10);
    ctx2.unknown_seen.insert("research/stray.md".to_owned(), 10);
    let plan = run(&state, &local, &remote, &ctx2, &bytes);
    assert!(
        plan.hold.iter().any(|(_, h)| *h == Hold::Deferred),
        "a vanish within one scan defers"
    );
    let mut ctx3 = PlanCtx {
        scan_index: 20,
        ..PlanCtx::default()
    };
    ctx3.vanish_candidates.insert(victim_key.clone());
    ctx3.vanish_seen.insert(victim_key.clone(), 20);
    ctx3.unknown_seen.insert("research/stray.md".to_owned(), 10);
    let plan = run(&state, &local, &remote, &ctx3, &bytes);
    assert!(
        plan.push.iter().any(|p| p.key == victim_key),
        "a later vanish is not deferred"
    );
}

#[test]
fn a_tomb_entry_with_no_file_writes_a_newer_file() {
    let vault = vault();
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        tomb_entry("manuscript/a.md", "1", 1, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![]);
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
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Write { path, expect: Expect::Absent, .. } if path == "manuscript/a.md")),
        "the edit that beat our delete is written back"
    );
    assert!(!has_op(&plan, "copy"), "no clash copy: we hold no file");
    assert!(plan.adopt.iter().any(|(k, _)| k == &key));
}

#[test]
fn an_opaque_gain_onto_an_unopenable_key_freezes_with_no_tomb() {
    let vault = vault();
    let opaque = b"plain bytes";
    let scene = b"---\nid: s1scene1\n---\nplain bytes\n";
    let old_key = vault.key_of("research/note.md", &IdentOf::NoId);
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry("research/note.md", "1", 1, opaque, None),
    )]);
    let (local, bytes) = view(vec![(
        "research/note.md",
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                old_key.clone(),
                remote_file("research/note.md", "1", 1, None, opaque, None),
            ),
            (
                new_key.clone(),
                RemoteObject::Unopenable {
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
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &new_key && *h == Hold::Unopenable),
        "the new key is held"
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &old_key && *h == Hold::Frozen),
        "the old key freezes behind it"
    );
    assert!(
        !plan.push.iter().any(|p| p.key == old_key),
        "no tomb while the new file cannot go"
    );
}

#[test]
fn a_reload_at_a_received_state_still_plans_a_newer_fetch() {
    let vault = vault();
    let old = b"---\nid: s1scene1\n---\nold\n";
    let new = b"---\nid: s1scene1\n---\nnew\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let mut state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, old, Some("s1scene1")),
    )]);
    state.applying.insert(
        key.clone(),
        Applying {
            version: Version::new("2".to_owned()),
            stamp: other_stamp(2),
            states: vec![
                ("manuscript/a.md".to_owned(), Some(B3::of(old))),
                ("manuscript/a.md".to_owned(), Some(B3::of(new))),
            ],
            place: false,
        },
    );
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        new,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "3", 3, other_stamp(2), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    let v3 = Version::new("3".to_owned());
    let planned =
        has_op(&plan, "remove") && plan.adopt.iter().any(|(k, e)| k == &key && e.version == v3);
    let kept = plan
        .pending
        .iter()
        .any(|(k, p)| k == &key && p.version == v3);
    assert!(
        planned || kept,
        "the newer tomb is planned or pending, never forgotten"
    );
}

#[test]
fn same_marker_plans_like_a_same_version() {
    let vault = vault();
    let synced = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, synced, Some("s1scene1")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), same("1"))]),
        complete: true,
    };
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        synced,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.push.is_empty(), "same pushes nothing");
    assert!(plan.apply.ops.is_empty(), "same applies nothing");
    assert!(plan.adopt.is_empty(), "same adopts nothing");
    assert!(plan.pending.is_empty(), "same pends nothing");
    let edited = b"---\nid: s1scene1\n---\nbody plus\n";
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        edited,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert_eq!(plan.push.len(), 1, "one edit push");
    assert_eq!(plan.push[0].reason, PushReason::Edit);
    assert_eq!(plan.push[0].blake3, Some(B3::of(edited)));
}

#[test]
fn same_marker_holds_its_name_in_layout() {
    let vault = vault();
    let synced = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, synced, Some("s1scene1")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(key, same("1"))]),
        complete: true,
    };
    let (local, bytes) = view(vec![(
        "manuscript/A.md",
        b"---\nid: n2scene2\n---\nother\n",
        IdentOf::Id(Ident::parse("n2scene2").expect("an id")),
    )]);
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    let renamed = plan.apply.ops.iter().any(|op| match op {
        ApplyOp::Rename { from, .. } => from == "manuscript/A.md",
        _ => false,
    });
    assert!(renamed, "the claim is renamed off the taken fold");
    assert!(
        plan.push.iter().all(|p| p.path != "manuscript/A.md"),
        "no claim takes the held fold"
    );
}

#[test]
fn missing_reupload_pushes_an_unchanged_file() {
    let vault = vault();
    let content = b"---\nid: m1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("m1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, content, Some("m1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        content,
        IdentOf::Id(Ident::parse("m1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::new(),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.now = Millis::from_u64(60_000);
    ctx.missing_seen = BTreeMap::from([(key.clone(), Millis::from_u64(0))]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        matches!(plan.ask, Some(Ask::RemoteMissing { .. })),
        "an unchanged missing file asks"
    );
    assert!(plan.push.is_empty(), "nothing is pushed unasked");
    ctx.missing_reupload = BTreeSet::from([key.clone()]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.ask.is_none(), "the answer asks nothing");
    assert_eq!(plan.push.len(), 1, "the file is uploaded again");
    assert_eq!(plan.push[0].reason, PushReason::Reupload);
    assert_eq!(plan.push[0].cond, Cond::IfNoneMatchAny);
}

#[test]
fn an_unknown_file_without_bytes_waits_for_a_newer_file() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let broken = b"not frontmatter at all {{{";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (local, mut bytes) = view(vec![("manuscript/a.md", broken, IdentOf::NoId)]);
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
    assert!(!has_op(&plan, "copy"), "no copy without our bytes");
    assert!(!has_op(&plan, "write"), "no overwrite without our bytes");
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
fn an_unknown_file_without_bytes_waits_for_a_newer_tomb() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let broken = b"not frontmatter at all {{{";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (local, mut bytes) = view(vec![("manuscript/a.md", broken, IdentOf::NoId)]);
    bytes.remove("manuscript/a.md");
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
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
fn a_fast_forward_that_moves_renames_before_it_writes() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let edit = b"---\nid: s1scene1\n---\nedit one\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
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
        edit,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/b.md",
                "2",
                8,
                Some(stamp(7)),
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.resend = Some(Resend {
        stamp: stamp(7),
        blake3: Some(B3::of(edit)),
        sha256: [7u8; 32],
        size: 10,
        parts: 1,
    });
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Rename { from, to, .. }
                if from == "manuscript/a.md" && to == "manuscript/b.md")),
        "a fast-forward that moves renames first"
    );
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Write { path, expect: Expect::Is(_), .. } if path == "manuscript/b.md")),
        "theirs is written where the rename put our bytes"
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "theirs is adopted"
    );
}

#[test]
fn a_noid_file_at_a_live_iid_entry_path_is_held_not_oid_pushed() {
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
    let loose = b"plain bytes without an id";
    let (local, bytes) = view(vec![("manuscript/a.md", loose, IdentOf::NoId)]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "1", 1, None, base, Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.opaque_seen.insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.is_empty(),
        "a NoId file at its live entry is never pushed"
    );
    assert!(
        plan.hold.iter().any(|(k, _)| *k == key),
        "the live entry holds its file"
    );
}

#[test]
fn a_d0_remove_is_recorded_under_its_entry_spelling() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch1/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![(
        "manuscript/CH1/a.md",
        base,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/ch1/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(has_op(&plan, "remove"), "the tomb removes");
    assert!(
        plan.applying.iter().any(|(k, _)| k == &key),
        "the remove is recorded for a crash"
    );
}

#[test]
fn an_opaque_broken_file_at_its_own_oid_entry_pushes_its_edit() {
    let vault = vault();
    let base = b"---\nid: [unclosed\n---\nbody\n";
    let edited = b"---\nid: [unclosed\n---\nbody edited\n";
    let path = "manuscript/a.md";
    let key = vault.key_of(path, &IdentOf::Unparseable { ident: None });
    assert_eq!(
        key,
        vault.key_of(path, &IdentOf::NoId),
        "an Unparseable{{None}} file keys at its oid"
    );
    let state = state_with(vec![(key.clone(), live_entry(path, "1", 1, base, None))]);
    let (local, bytes) = view(vec![(path, edited, IdentOf::Unparseable { ident: None })]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: path.to_owned(),
                    stamp: stamp(1),
                    base: None,
                    size: base.len() as u64,
                    blake3: B3::of(base),
                    deflate: false,
                    blob: None,
                    ident: None,
                    rule: 1,
                },
                content: base.to_vec(),
            },
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == key && p.reason == PushReason::Edit && p.path == path),
        "the opaque file's edit pushes: {:?} {:?}",
        plan.push
            .iter()
            .map(|p| (&p.path, p.reason))
            .collect::<Vec<_>>(),
        plan.hold
    );
    assert!(
        plan.hold.iter().all(|(k, _)| k != &key),
        "nothing holds it: {:?}",
        plan.hold
    );
}

#[test]
fn a_minted_id_beside_the_entry_id_goes_back() {
    for origin in [None, Some(SchedOrigin::Other)] {
        let (state, local, bytes, ctx, old_key, new_key) = s471_shape("mint0001", origin);
        let remote = RemoteView {
            objects: BTreeMap::from([(old_key.clone(), same("1"))]),
            complete: true,
        };
        let plan = run(&state, &local, &remote, &ctx, &bytes);
        let current = B3::of(&bytes["research/n.md"]);
        let back = b"---\nid: simid01\n---\n~~~\nid: simid01\n~~~\nbody\nedit\n";
        assert!(
            plan.apply.ops.iter().any(|op| matches!(
                op,
                ApplyOp::Write { path, bytes, expect }
                    if path == "research/n.md"
                        && bytes.bytes() == back
                        && *expect == Expect::Is(current)
            )),
            "the old id goes back over the minted one ({origin:?}): {:?}",
            plan.apply.ops
        );
        assert!(
            plan.push.is_empty(),
            "no tomb and no claim: {:?}",
            plan.push
        );
        for key in [&old_key, &new_key] {
            assert!(
                plan.hold.iter().all(|(k, _)| k != key),
                "neither key holds: {:?}",
                plan.hold
            );
        }
    }
}

#[test]
fn a_minted_id_onto_a_known_key_still_holds() {
    let (state, local, bytes, ctx, old_key, new_key) =
        s471_shape("simid02", Some(SchedOrigin::Other));
    let remote = RemoteView {
        objects: BTreeMap::from([
            (old_key.clone(), same("1")),
            (
                new_key.clone(),
                remote_file(
                    "manuscript/ch1/scene2.md",
                    "4",
                    4,
                    None,
                    b"---\nid: simid02\n---\nother\n",
                    Some("simid02"),
                ),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply
            .ops
            .iter()
            .all(|op| !matches!(op, ApplyOp::Write { path, .. } if path == "research/n.md")),
        "nothing is written at the entry's path: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &old_key && *h == Hold::Unparseable),
        "the old key holds (S17): {:?}",
        plan.hold
    );
    let mut other = state.clone();
    other.entries.insert(
        new_key.clone(),
        live_entry(
            "manuscript/ch1/scene2.md",
            "4",
            4,
            b"---\nid: simid02\n---\nother\n",
            Some("simid02"),
        ),
    );
    let remote = RemoteView {
        objects: BTreeMap::from([(old_key.clone(), same("1")), (new_key, same("4"))]),
        complete: true,
    };
    let plan = run(&other, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply
            .ops
            .iter()
            .all(|op| !matches!(op, ApplyOp::Write { path, .. } if path == "research/n.md")),
        "another entry's id is not put back either: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().all(|p| p.key != old_key),
        "no tomb: {:?}",
        plan.push
    );
}

#[test]
fn a_kalem_minted_id_is_still_a_key_change() {
    let (state, local, bytes, ctx, old_key, new_key) =
        s471_shape("mint0001", Some(SchedOrigin::Kalem));
    let remote = RemoteView {
        objects: BTreeMap::from([(old_key.clone(), same("1"))]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        !has_op(&plan, "write"),
        "nothing is put back: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == old_key && p.reason == PushReason::Delete),
        "the old key tombs: {:?}",
        plan.push
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create),
        "the new key claims: {:?}",
        plan.push
    );
}

#[test]
fn a_minted_id_goes_back_past_a_newer_version() {
    let (state, local, bytes, ctx, old_key, new_key) =
        s471_shape("mint0001", Some(SchedOrigin::Other));
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            remote_file(
                "research/n.md",
                "9",
                9,
                None,
                b"---\nid: simid01\n---\nnew body\n",
                Some("simid01"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    let current = B3::of(&bytes["research/n.md"]);
    let writes: Vec<_> = plan
        .apply
        .ops
        .iter()
        .filter_map(|op| match op {
            ApplyOp::Write {
                path,
                bytes,
                expect,
            } => Some((path.clone(), bytes.bytes().to_vec(), *expect)),
            _ => None,
        })
        .collect();
    assert_eq!(
        writes,
        vec![(
            "research/n.md".to_owned(),
            b"---\nid: simid01\n---\n~~~\nid: simid01\n~~~\nbody\nedit\n".to_vec(),
            Expect::Is(current)
        )],
        "only the put-back is written"
    );
    assert!(
        plan.push.is_empty(),
        "no tomb and no claim: {:?}",
        plan.push
    );
    assert!(
        plan.hold
            .iter()
            .all(|(k, _)| k != &old_key && k != &new_key),
        "neither key holds: {:?}",
        plan.hold
    );
}

#[test]
fn a_minted_id_at_a_distinct_case_sensitive_path_is_not_put_back() {
    let (state, local, bytes, ctx, old_key, _) = s471_shape("mint0001", None);
    let path = "research/n.md";
    let twin = "RESEARCH/n.md";
    let mut local = local;
    let mut bytes = bytes;
    let file = local.files.remove(path).expect("local file");
    local.files.insert(twin.to_owned(), file);
    let content = bytes.remove(path).expect("local bytes");
    bytes.insert(twin.to_owned(), content);
    let remote = RemoteView {
        objects: BTreeMap::from([(old_key, same("1"))]),
        complete: true,
    };

    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(!plan.apply.ops.iter().any(|op| matches!(
        op, ApplyOp::Write { path, .. } if path == twin
    )));

    local.case_insensitive = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.apply.ops.iter().any(|op| matches!(
        op, ApplyOp::Write { path, bytes, expect }
            if path == twin && bytes.bytes().starts_with(b"---\nid: simid01\n") && matches!(expect, Expect::Is(_))
    )));
}

#[test]
fn l35_putting_the_old_id_back_keeps_the_edit_pending() {
    let (state, local, bytes, ctx, old, minted) = s471_shape("mint0001", None);
    let current = RemoteView {
        objects: BTreeMap::from([(old.clone(), same("1"))]),
        complete: true,
    };
    let repaired = run(&state, &local, &current, &ctx, &bytes);
    assert!(repaired.applying.is_empty());
    let [
        ApplyOp::Write {
            bytes: fixed, path, ..
        },
    ] = repaired.apply.ops.as_slice()
    else {
        panic!("the id is repaired");
    };
    let owner = &repaired.owners[0];
    assert!(
        matches!(owner, OpOwners::File(keys) if keys.owner == old && keys.displaced.as_ref() == Some(&minted))
    );
    let (local, bytes) = view(vec![(
        path,
        fixed.bytes(),
        IdentOf::Id(Ident::parse("simid01").unwrap()),
    )]);
    for remote in [
        current,
        RemoteView {
            objects: BTreeMap::new(),
            complete: false,
        },
    ] {
        let replay = run(&state, &local, &remote, &ctx, &bytes);
        assert!(
            replay
                .push
                .iter()
                .any(|push| push.key == old && push.blake3 == Some(B3::of(fixed.bytes())))
        );
        assert!(replay.adopt.is_empty(), "the unpushed edit stays local");
    }
}
