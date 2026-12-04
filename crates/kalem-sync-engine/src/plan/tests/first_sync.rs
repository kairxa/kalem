use super::*;

#[test]
fn first_sync_settled_record_with_a_newer_fetch_downloads_it() {
    let vault = vault();
    let v1 = b"---\nid: s1scene1\n---\nbody\n";
    let v2 = b"---\nid: s1scene1\n---\nbody plus\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let mut state = state_with(vec![]);
    state.applying.insert(
        key.clone(),
        Applying {
            version: Version::new("1".to_owned()),
            stamp: other_stamp(1),
            states: vec![
                ("manuscript/a.md".to_owned(), None),
                ("manuscript/a.md".to_owned(), Some(B3::of(v1))),
            ],
            place: false,
        },
    );
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        v1,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/a.md",
                "2",
                2,
                Some(other_stamp(1)),
                v2,
                Some("s1scene1"),
            ),
        )]),
        complete: false,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.ask.is_none(), "engine-made bytes never ask");
    assert!(has_op(&plan, "write"), "the newer version downloads");
    assert!(
        plan.adopt
            .iter()
            .any(|(k, e)| k == &key && e.version == Version::new("2".to_owned())),
        "the newer version is adopted"
    );
    assert!(
        plan.pending
            .iter()
            .any(|(k, p)| k == &key && p.version == Version::new("2".to_owned())),
        "a linked adopt stays pending until its apply adopts it"
    );
}

#[test]
fn keep_them_after_a_reid_puts_the_old_id_back_with_no_duplicate() {
    let old = b"---\nid: oldscene\n---\nbody\n";
    let new = b"---\nid: newscene\n---\nbody\n";
    let ops = crate::plan::keep_them_reid(
        &vault().key_of(
            "x.md",
            &IdentOf::Id(Ident::parse("oldscene").expect("an id")),
        ),
        &Version::new("2".to_owned()),
        &FileMeta {
            path: "manuscript/a.md".to_owned(),
            stamp: other_stamp(2),
            base: Some(stamp(1)),
            size: old.len() as u64,
            blake3: B3::of(old),
            deflate: false,
            blob: None,
            ident: Ident::parse("oldscene"),
            rule: 1,
        },
        old,
        "manuscript/a.md",
        new,
        B3::of(new),
        0,
    );
    assert_eq!(ops.len(), 1, "an id-only change writes with no copy");
    assert!(matches!(ops[0], ApplyOp::Write { .. }));
    let changed = b"---\nid: newscene\n---\nother\n";
    let ops = crate::plan::keep_them_reid(
        &vault().key_of(
            "x.md",
            &IdentOf::Id(Ident::parse("oldscene").expect("an id")),
        ),
        &Version::new("2".to_owned()),
        &FileMeta {
            path: "manuscript/a.md".to_owned(),
            stamp: other_stamp(2),
            base: Some(stamp(1)),
            size: old.len() as u64,
            blake3: B3::of(old),
            deflate: false,
            blob: None,
            ident: Ident::parse("oldscene"),
            rule: 1,
        },
        old,
        "manuscript/a.md",
        changed,
        B3::of(changed),
        0,
    );
    assert_eq!(ops.len(), 2, "other changes copy first");
    assert!(matches!(
        ops[0],
        ApplyOp::Copy {
            origin: crate::local::CopyOrigin::FirstSyncLocal,
            ..
        }
    ));
}

#[test]
fn keep_both_never_rolls_back() {
    assert!(crate::plan::keep_both_is_forward(&[]), "empty is forward");
    let key = vault().key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let live = Push {
        key: key.clone(),
        reason: PushReason::Clash,
        cond: Cond::IfMatch(Version::new("2".to_owned())),
        path: "manuscript/a.md".to_owned(),
        blake3: Some(B3::of(b"x")),
        size: Some(1),
        ident: Ident::parse("s1scene1"),
        base: Some(stamp(1)),
    };
    assert!(
        crate::plan::keep_both_is_forward(&[live]),
        "live pushes are forward"
    );
    let tomb = Push {
        key,
        reason: PushReason::Delete,
        cond: Cond::IfMatch(Version::new("2".to_owned())),
        path: "manuscript/a.md".to_owned(),
        blake3: None,
        size: None,
        ident: Ident::parse("s1scene1"),
        base: Some(stamp(1)),
    };
    assert!(
        !crate::plan::keep_both_is_forward(&[tomb]),
        "a tomb is a rollback"
    );
}

#[test]
fn first_sync_asks_over_pairs_and_never_pushes_them() {
    let vault = vault();
    let (local, bytes) = view(vec![(
        "manuscript/scene.md",
        b"---\nid: ours0001\n---\nours\n",
        IdentOf::Id(Ident::parse("ours0001").expect("an id")),
    )]);
    let remote_key = vault.key_of(
        "elsewhere.md",
        &IdentOf::Id(Ident::parse("theirs01").expect("an id")),
    );
    let theirs = b"---\nid: theirs01\n---\ntheirs\n";
    let remote = RemoteView {
        objects: BTreeMap::from([(
            remote_key.clone(),
            RemoteObject::File {
                version: Version::new("2".to_owned()),
                meta: FileMeta {
                    path: "manuscript/SCENE.md".to_owned(),
                    stamp: other_stamp(2),
                    base: None,
                    size: theirs.len() as u64,
                    blake3: B3::of(theirs),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("theirs01"),
                    rule: 1,
                },
                content: theirs.to_vec(),
            },
        )]),
        complete: true,
    };
    let ctx = PlanCtx {
        first_sync: true,
        ..PlanCtx::default()
    };
    let plan = run(&state_with(vec![]), &local, &remote, &ctx, &bytes);
    assert!(
        matches!(plan.ask, Some(Ask::FirstSync { n }) if n >= 1),
        "pairs join the ask"
    );
    let local_key = vault.key_of(
        "manuscript/scene.md",
        &IdentOf::Id(Ident::parse("ours0001").expect("an id")),
    );
    assert!(
        !plan.push.iter().any(|p| p.key == local_key),
        "our key is never pushed unless the writer picks it"
    );
    assert!(
        !plan.push.iter().any(|p| p.key == remote_key),
        "theirs is never pushed either"
    );
}

#[test]
fn first_sync_records_its_writes_and_holds_received_opaque_files() {
    let vault = vault();
    let opaque = b"plain bytes";
    let key = vault.key_of("research/note.md", &IdentOf::NoId);
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("research/note.md", "1", 1, None, opaque, None),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(has_op(&plan, "write"), "the one-sided file is written");
    assert!(
        plan.applying.iter().any(|(k, r)| k == &key && !r.place),
        "the write is recorded before it applies"
    );
    assert!(
        crate::plan::opaque::held_opaque(&plan.apply.opaque, "research/note.md", &B3::of(opaque)),
        "the batch holds the received opaque file plain"
    );
}

#[test]
fn first_sync_skips_a_download_onto_a_parked_path() {
    let vault = vault();
    let content = b"---\nid: simid06\n---\nnewer\n";
    let key = vault.key_of(
        "research/note6.md",
        &IdentOf::Id(Ident::parse("simid06").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("research/note6.md", "1", 1, None, content, Some("simid06")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.apply_failed_cooldown
        .insert("research/note6.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        !has_op(&plan, "write"),
        "the parked download emits no write"
    );
    assert!(
        plan.adopt.iter().all(|(k, _)| k != &key),
        "the parked download adopts nothing"
    );
}

#[test]
fn first_sync_parks_a_onesided_claim_on_a_parked_path() {
    let vault = vault();
    let ours = b"---\nid: ours0001\n---\nours\n";
    let theirs = b"---\nid: theirs01\n---\ntheirs\n";
    let holder_file = b"---\nid: theirs01\n---\ntheirs here\n";
    let our_key = vault.key_of(
        "manuscript/ch2/moved3.md",
        &IdentOf::Id(Ident::parse("ours0001").expect("an id")),
    );
    let holder_key = vault.key_of(
        "elsewhere.md",
        &IdentOf::Id(Ident::parse("theirs01").expect("an id")),
    );
    assert_ne!(our_key, holder_key, "two keys meet at the fold");
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![
        (
            "manuscript/ch2/moved3.md",
            ours,
            IdentOf::Id(Ident::parse("ours0001").expect("an id")),
        ),
        (
            "manuscript/ch2/other.md",
            holder_file,
            IdentOf::Id(Ident::parse("theirs01").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            holder_key.clone(),
            remote_file(
                "manuscript/ch2/moved3.md",
                "7",
                7,
                None,
                theirs,
                Some("theirs01"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.apply_failed_cooldown
        .insert("manuscript/ch2/moved3.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply.ops.iter().all(|op| !matches!(op,
            ApplyOp::Rename { from, .. } if from == "manuscript/ch2/moved3.md")),
        "the parked rename-first emits no rename: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push
            .iter()
            .all(|p| p.path != "manuscript/ch2/moved3-2.md"),
        "no claim goes at the unfreed name: {:?}",
        plan.push
    );
}

#[test]
fn first_sync_parks_an_answer_whose_rename_is_parked() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/ch1/scene3.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/ch1/scene3.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/ch2/moved3.md",
                "2",
                2,
                None,
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
    ctx.apply_failed_cooldown
        .insert("manuscript/ch1/scene3.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply.ops.is_empty(),
        "the parked answer waits as a whole: {:?}",
        plan.apply.ops
    );
    assert_eq!(
        stale_by_construction(&plan, &local),
        None,
        "every op finds what it expects"
    );
    assert!(
        plan.adopt.iter().all(|(k, _)| k != &key),
        "the parked answer adopts nothing"
    );
    assert!(plan.push.is_empty(), "keep both pushes nothing");
}

#[test]
fn first_sync_adopts_a_download_at_once() {
    let vault = vault();
    let content = b"---\nid: simid06\n---\nnewer\n";
    let key = vault.key_of(
        "research/note6.md",
        &IdentOf::Id(Ident::parse("simid06").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("research/note6.md", "1", 1, None, content, Some("simid06")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(has_op(&plan, "write"), "the one-sided file downloads");
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "the download adopts at once: {:?}",
        plan.adopt
    );
}

#[test]
fn first_sync_asks_about_a_same_key_file_behind_a_download() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/ch1/scene3.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch2/moved3.md", "2", 2, theirs, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/ch1/scene3.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/ch2/moved3.md",
                "2",
                2,
                None,
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        matches!(plan.ask, Some(Ask::FirstSync { n: 1 })),
        "the uncovered file joins the ask: {:?}",
        plan.ask
    );
    assert!(plan.push.is_empty(), "nothing pushes unasked");
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Rename { from, to, .. }
            if from == "manuscript/ch1/scene3.md" && to == "manuscript/ch2/moved3.md")),
        "ours renames to the vault's path: {:?}",
        plan.apply.ops
    );
    assert!(has_op(&plan, "copy"), "ours is kept");
    assert!(has_op(&plan, "write"), "theirs is written");
    assert!(plan.push.is_empty(), "keep both pushes nothing");
}

#[test]
fn first_sync_counts_a_reopened_key_with_a_missing_body_as_differing() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/ch1/scene3.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch2/moved3.md", "2", 2, theirs, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/ch1/scene3.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), same("2"))]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        matches!(plan.ask, Some(Ask::FirstSync { n: 1 })),
        "the bodyless reopened file joins the ask: {:?}",
        plan.ask
    );
    assert!(plan.push.is_empty(), "nothing pushes unasked");
}

// adr:e4-l15-first-cover
#[test]
fn first_sync_skips_a_covered_key_with_a_renamed_file() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/ch1/scene3.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch2/moved3.md", "2", 2, theirs, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/ch1/scene3.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/ch2/moved3.md",
                "2",
                2,
                None,
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_sync_settled.insert(key.clone());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.ask.is_none(),
        "a covered key asks nothing: {:?}",
        plan.ask
    );
    assert!(plan.push.is_empty(), "a covered key pushes nothing yet");
    let plan = run(&state, &local, &remote, &PlanCtx::default(), &bytes);
    assert_eq!(
        plan.push.len(),
        1,
        "the rename pushes once: {:?}",
        plan.push
    );
    let push = &plan.push[0];
    assert_eq!(push.key, key, "the same key pushes");
    assert_eq!(push.path, "manuscript/ch1/scene3.md", "at the new path");
    assert_eq!(push.reason, PushReason::Edit, "an edit, not a clash");
    assert!(
        matches!(&push.cond, Cond::IfMatch(v) if v.as_str() == "2"),
        "If-Match the entry's version: {:?}",
        push.cond
    );
}

#[test]
fn first_sync_never_skips_a_covered_key_with_a_tomb_entry() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let ident = || IdentOf::Id(Ident::parse("s1scene1").expect("an id"));
    let key = vault.key_of("manuscript/ch1/scene3.md", &ident());
    let state = state_with(vec![(
        key.clone(),
        tomb_entry("manuscript/ch2/moved3.md", "2", 2, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![("manuscript/ch1/scene3.md", ours, ident())]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb(
                "manuscript/ch2/moved3.md",
                "2",
                2,
                stamp(1),
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let bare = run(&state, &local, &remote, &ctx, &bytes);
    assert_eq!(
        bare.ask,
        Some(Ask::FirstSync { n: 1 }),
        "a file away from a tomb's path reopens the key"
    );
    ctx.first_sync_settled.insert(key);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert_eq!(plan.ask, bare.ask, "the cover never skips a tomb entry");
    assert!(plan.push.is_empty(), "nothing pushes unasked");
}

#[test]
fn first_sync_skips_a_key_whose_local_file_matches_its_entry() {
    let vault = vault();
    let content = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/ch2/moved3.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry(
            "manuscript/ch2/moved3.md",
            "2",
            2,
            content,
            Some("s1scene1"),
        ),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/ch2/moved3.md",
        content,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/ch2/moved3.md",
                "2",
                2,
                None,
                content,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.ask.is_none(), "a covered key asks nothing");
    assert!(plan.push.is_empty(), "a covered key pushes nothing");
}

#[test]
fn first_sync_skips_a_move_of_its_download() {
    let vault = vault();
    let content = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/ch2/moved0.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry(
            "manuscript/ch1/scene1.md",
            "2",
            2,
            content,
            Some("s1scene1"),
        ),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/ch2/moved0.md",
        content,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/ch1/scene1.md",
                "2",
                2,
                None,
                content,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.ask.is_none(), "a moved download asks nothing");
    assert!(plan.push.is_empty(), "a moved download pushes nothing yet");
}

#[test]
fn first_sync_skips_an_edit_in_place() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let edited = b"---\nid: s1scene1\n---\nbody plus\n";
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
        edited,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "1", 1, None, base, Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.ask.is_none(), "an edit in place asks nothing");
    assert!(plan.push.is_empty(), "an edit in place pushes nothing yet");
}

#[test]
fn first_sync_holds_refused_objects_and_freezes_unsafe_names() {
    let vault = vault();
    let wrong = b"---\nid: b1scene1\n---\nbody\n";
    let key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![("research/b<.bin", b"plain bytes", IdentOf::Out)]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "1", 1, None, wrong, Some("a1scene1")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(!has_op(&plan, "write"), "a refused object is never applied");
    assert!(
        !plan.adopt.iter().any(|(k, _)| k == &key),
        "a refused object never becomes a base"
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unopenable),
        "a refused object is held"
    );
    assert!(plan.push.is_empty(), "an unsafe name sends nothing");
}

#[test]
fn keep_them_pushes_over_tombs_and_redownloads() {
    let vault = vault();
    let kept = b"---\nid: k1scene1\n---\nbody\n";
    let kept_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("k1scene1").expect("an id")),
    );
    let gone = b"---\nid: k2scene2\n---\nbody\n";
    let gone_key = vault.key_of(
        "manuscript/b.md",
        &IdentOf::Id(Ident::parse("k2scene2").expect("an id")),
    );
    let state = state_with(vec![
        (
            kept_key.clone(),
            live_entry("manuscript/a.md", "1", 1, kept, Some("k1scene1")),
        ),
        (
            gone_key.clone(),
            live_entry("manuscript/b.md", "1", 1, gone, Some("k2scene2")),
        ),
    ]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        kept,
        IdentOf::Id(Ident::parse("k1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                kept_key.clone(),
                remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("k1scene1")),
            ),
            (
                gone_key.clone(),
                remote_file(
                    "manuscript/b.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    gone,
                    Some("k2scene2"),
                ),
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.bulk_keep = BTreeSet::from([kept_key.clone(), gone_key.clone()]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.ask.is_none(), "keep them asks nothing");
    let over = plan
        .push
        .iter()
        .find(|p| p.key == kept_key)
        .expect("ours is pushed over the tomb");
    assert_eq!(over.reason, PushReason::KeepThem);
    assert_eq!(over.cond, Cond::IfMatch(Version::new("2".to_owned())));
    let written = plan.apply.ops.iter().any(|op| match op {
        ApplyOp::Write { path, expect, .. } => {
            path == "manuscript/b.md" && *expect == Expect::Absent
        }
        _ => false,
    });
    assert!(written, "the vanished file is re-downloaded");
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &gone_key),
        "the re-download is adopted"
    );
}

#[test]
fn keep_them_puts_the_old_id_back() {
    let vault = vault();
    let old = b"---\nid: o1scene1\n---\nbody\n";
    let new = b"---\nid: n9scene9\n---\nchanged\n";
    let old_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("o1scene1").expect("an id")),
    );
    let new_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("n9scene9").expect("an id")),
    );
    assert_ne!(old_key, new_key, "a re-ID changes the key");
    let state = state_with(vec![(
        old_key.clone(),
        live_entry("manuscript/a.md", "1", 1, old, Some("o1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        new,
        IdentOf::Id(Ident::parse("n9scene9").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            remote_file("manuscript/a.md", "1", 1, None, old, Some("o1scene1")),
        )]),
        complete: true,
    };
    let mut remote_same = remote;
    let slot = remote_same.objects.get_mut(&old_key).expect("the test key");
    let RemoteObject::File { version, meta, .. } = slot else {
        panic!("the test object is a file");
    };
    *version = Version::new("1".to_owned());
    meta.stamp = stamp(1);
    let mut ctx = ctx();
    ctx.bulk_keep = BTreeSet::from([old_key.clone()]);
    let plan = run(&state, &local, &remote_same, &ctx, &bytes);
    assert!(has_op(&plan, "copy"), "ours is copied first");
    let written = plan.apply.ops.iter().any(|op| match op {
        ApplyOp::Write { path, bytes, .. } => path == "manuscript/a.md" && bytes.bytes() == old,
        _ => false,
    });
    assert!(written, "the old bytes come back");
    assert!(
        plan.push.iter().all(|p| p.key != new_key),
        "the new key's create never goes"
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &old_key),
        "the old version is adopted"
    );
}

#[test]
fn first_sync_keep_both_copies_then_writes() {
    let vault = vault();
    let ours = b"---\nid: f1scene1\n---\nours\n";
    let theirs = b"---\nid: f1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("f1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("f1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "7", 7, None, theirs, Some("f1scene1")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        matches!(plan.ask, Some(Ask::FirstSync { n: 1 })),
        "one differing file asks"
    );
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.ask.is_none(), "the answer asks nothing");
    assert!(plan.pause.is_none(), "the answer pauses nothing");
    let mut seen_copy = false;
    let mut seen_write = false;
    for op in &plan.apply.ops {
        match op {
            ApplyOp::Copy { bytes, origin, .. } => {
                assert_eq!(*origin, crate::local::CopyOrigin::FirstSyncLocal);
                assert_eq!(bytes.bytes(), ours, "the copy keeps ours");
                seen_copy = true;
            }
            ApplyOp::Write { path, bytes, .. } => {
                assert_eq!(path, "manuscript/a.md");
                assert_eq!(bytes.bytes(), theirs, "theirs is written");
                seen_write = true;
            }
            other => panic!("no other op, not {other:?}"),
        }
    }
    assert!(seen_copy && seen_write, "copy, then write");
    assert!(
        plan.apply
            .ops
            .iter()
            .position(|op| matches!(op, ApplyOp::Copy { .. }))
            < plan
                .apply
                .ops
                .iter()
                .position(|op| matches!(op, ApplyOp::Write { .. })),
        "the copy runs before the write"
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "theirs is adopted"
    );
    assert!(plan.push.is_empty(), "keep both pushes nothing");
}

#[test]
fn first_sync_keep_both_copies_then_removes_a_tombstoned_file() {
    let vault = vault();
    let ours = b"---\nid: f1scene1\n---\nours\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("f1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("f1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "7", 7, other_stamp(6), Some("f1scene1")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    let mut seen_copy = false;
    let mut seen_remove = false;
    for op in &plan.apply.ops {
        match op {
            ApplyOp::Copy { bytes, origin, .. } => {
                assert_eq!(*origin, crate::local::CopyOrigin::FirstSyncLocal);
                assert_eq!(bytes.bytes(), ours, "the copy keeps ours");
                seen_copy = true;
            }
            ApplyOp::Remove { path, expect, .. } => {
                assert_eq!(path, "manuscript/a.md");
                assert_eq!(*expect, B3::of(ours), "the remove expects ours");
                seen_remove = true;
            }
            other => panic!("no other op, not {other:?}"),
        }
    }
    assert!(seen_copy && seen_remove, "copy, then remove");
    assert!(
        plan.apply
            .ops
            .iter()
            .position(|op| matches!(op, ApplyOp::Copy { .. }))
            < plan
                .apply
                .ops
                .iter()
                .position(|op| matches!(op, ApplyOp::Remove { .. })),
        "the copy runs before the remove"
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "the tomb is adopted"
    );
    assert!(plan.push.is_empty(), "keep both pushes nothing");
    let mut saved = state;
    saved.applying.extend(plan.applying);
    saved.pending.extend(plan.pending);
    let saved = crate::state::SyncState::parse(saved.to_json().as_bytes()).unwrap();
    let replay = run(&saved, &local, &remote, &ctx, &bytes);
    assert!(matches!(
        replay.apply.ops.as_slice(),
        [ApplyOp::Copy { bytes, .. }, ApplyOp::Remove { .. }] if bytes.bytes() == ours
    ));
}

#[test]
fn first_sync_use_synced_writes_with_no_copy() {
    let vault = vault();
    let ours = b"---\nid: f2scene2\n---\nours\n";
    let theirs = b"---\nid: f2scene2\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("f2scene2").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("f2scene2").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "7", 7, None, theirs, Some("f2scene2")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::UseSynced);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(!has_op(&plan, "copy"), "no copy");
    assert!(has_op(&plan, "write"), "theirs is written");
    assert!(plan.apply.checkpoint, "a checkpoint comes first");
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "theirs is adopted"
    );
}

#[test]
fn first_sync_use_this_pushes_ours() {
    let vault = vault();
    let ours = b"---\nid: f3scene3\n---\nours\n";
    let theirs = b"---\nid: f3scene3\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("f3scene3").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("f3scene3").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/a.md", "7", 7, None, theirs, Some("f3scene3")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::UseThis);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.apply.ops.is_empty(), "ours stays as it is");
    assert_eq!(plan.push.len(), 1, "ours is pushed");
    assert_eq!(
        plan.push[0].cond,
        Cond::IfMatch(Version::new("7".to_owned())),
        "over theirs"
    );
    assert_eq!(plan.push[0].blake3, Some(B3::of(ours)));
}

#[test]
fn first_sync_use_this_pushes_ours_at_the_vaults_path() {
    let vault = vault();
    let ours = b"---\nid: f9ours01\n---\nours\n";
    let theirs = b"---\nid: f9ours01\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("f9ours01").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("f9ours01").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/b.md", "7", 7, None, theirs, Some("f9ours01")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::UseThis);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply
            .ops
            .iter()
            .any(|op| matches!(op, ApplyOp::Rename { from, to, .. }
            if from == "manuscript/a.md" && to == "manuscript/b.md")),
        "ours is renamed to the vault's path: {:?}",
        plan.apply.ops
    );
    assert_eq!(plan.push.len(), 1, "ours is pushed");
    assert_eq!(plan.push[0].path, "manuscript/b.md", "at the vault's path");
    assert_eq!(
        plan.push[0].cond,
        Cond::IfMatch(Version::new("7".to_owned())),
        "over theirs"
    );
    assert_eq!(plan.push[0].blake3, Some(B3::of(ours)));
}

#[test]
fn first_sync_use_this_tombs_a_pair_then_creates() {
    let vault = vault();
    let ours = b"---\nid: p1ours01\n---\nours\n";
    let theirs = b"---\nid: p1theirs\n---\ntheirs\n";
    let local_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("p1ours01").expect("an id")),
    );
    let remote_key = vault.key_of(
        "elsewhere.md",
        &IdentOf::Id(Ident::parse("p1theirs").expect("an id")),
    );
    assert_ne!(local_key, remote_key, "a pair has two keys");
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("p1ours01").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            remote_key.clone(),
            remote_file("manuscript/A.md", "7", 7, None, theirs, Some("p1theirs")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        matches!(plan.ask, Some(Ask::FirstSync { n: 1 })),
        "the pair counts as a differing file"
    );
    assert!(plan.push.is_empty(), "our key is never pushed unasked");
    ctx.first_answer = Some(FirstSyncAnswer::UseThis);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert_eq!(plan.push.len(), 2, "a tomb, then a create");
    assert_eq!(plan.push[0].key, remote_key, "theirs is tombed first");
    assert_eq!(plan.push[0].blake3, None, "a tomb carries no bytes");
    assert_eq!(
        plan.push[0].cond,
        Cond::IfMatch(Version::new("7".to_owned()))
    );
    assert_eq!(plan.push[1].key, local_key, "ours is created after");
    assert_eq!(plan.push[1].cond, Cond::IfNoneMatchAny);
}

#[test]
fn first_sync_sends_a_folder_file_before_its_siblings() {
    let vault = vault();
    let folder = b"order: []\n";
    let sibling = b"---\nid: sib00001\n---\nsib\n";
    let folder_key = vault.key_of("manuscript/_folder.yaml", &IdentOf::NoId);
    let sibling_key = vault.key_of(
        "manuscript/b.md",
        &IdentOf::Id(Ident::parse("sib00001").expect("an id")),
    );
    assert!(
        folder_key > sibling_key,
        "precondition: the folder file sorts after"
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![
        ("manuscript/_folder.yaml", folder, IdentOf::NoId),
        (
            "manuscript/b.md",
            sibling,
            IdentOf::Id(Ident::parse("sib00001").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::new(),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.ask.is_none(), "no ask with no differing files");
    assert_eq!(plan.push.len(), 2, "both one-sided files push");
    assert!(
        plan.push[0].path.ends_with("_folder.yaml"),
        "the folder file goes first: {:?}",
        plan.push.iter().map(|p| &p.path).collect::<Vec<_>>()
    );
}

#[test]
fn first_sync_use_this_pair_tomb_first_whatever_the_keys() {
    let vault = vault();
    let ours = b"---\nid: q2ours01\n---\nours\n";
    let theirs = b"---\nid: q2theirs\n---\ntheirs\n";
    let local_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("q2ours01").expect("an id")),
    );
    let remote_key = vault.key_of(
        "elsewhere.md",
        &IdentOf::Id(Ident::parse("q2theirs").expect("an id")),
    );
    assert_ne!(local_key, remote_key, "a pair has two keys");
    assert!(
        remote_key > local_key,
        "precondition: the tomb sorts after the create"
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("q2ours01").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            remote_key.clone(),
            remote_file("manuscript/A.md", "7", 7, None, theirs, Some("q2theirs")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::UseThis);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert_eq!(plan.push.len(), 2, "a tomb, then a create");
    assert_eq!(plan.push[0].key, remote_key, "theirs is tombed first");
    assert_eq!(plan.push[1].key, local_key, "ours is created after");
}

#[test]
fn first_sync_keep_both_leaves_a_pair_for_layout() {
    let vault = vault();
    let ours = b"---\nid: p2ours01\n---\nours\n";
    let theirs = b"---\nid: p2theirs\n---\ntheirs\n";
    let local_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("p2ours01").expect("an id")),
    );
    let remote_key = vault.key_of(
        "elsewhere.md",
        &IdentOf::Id(Ident::parse("p2theirs").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        ours,
        IdentOf::Id(Ident::parse("p2ours01").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            remote_key.clone(),
            remote_file("manuscript/A.md", "7", 7, None, theirs, Some("p2theirs")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(plan.push.is_empty(), "our key is never pushed");
    assert!(plan.apply.ops.is_empty(), "theirs waits for layout");
    assert!(
        plan.pending.iter().any(|(k, _)| k == &remote_key),
        "theirs stays pending"
    );
    assert_ne!(local_key, remote_key, "a pair has two keys");
}

#[test]
fn first_sync_adopts_d0_equal_files_despite_dir_case() {
    let vault = vault();
    let content = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let (mut local, bytes) = view(vec![(
        "manuscript/Notes/a.md",
        content,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/notes/a.md",
                "1",
                1,
                None,
                content,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let ctx = PlanCtx {
        first_sync: true,
        ..PlanCtx::default()
    };
    let plan = run(&state_with(vec![]), &local, &remote, &ctx, &bytes);
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "equal bytes adopt"
    );
    assert!(plan.ask.is_none(), "equal files never join the ask");
}

#[test]
fn first_sync_writes_only_one_of_two_vault_twins() {
    let vault = vault();
    let first = b"---\nid: ours0001\n---\nfirst\n";
    let second = b"---\nid: theirs01\n---\nsecond\n";
    let first_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("ours0001").expect("an id")),
    );
    let second_key = vault.key_of(
        "manuscript/A.md",
        &IdentOf::Id(Ident::parse("theirs01").expect("an id")),
    );
    assert_ne!(first_key, second_key, "two keys share the fold");
    let (local, bytes) = view(vec![]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                first_key.clone(),
                remote_file("manuscript/a.md", "1", 1, None, first, Some("ours0001")),
            ),
            (
                second_key.clone(),
                remote_file("manuscript/A.md", "1", 1, None, second, Some("theirs01")),
            ),
        ]),
        complete: true,
    };
    let ctx = PlanCtx {
        first_sync: true,
        ..PlanCtx::default()
    };
    let plan = run(&state_with(vec![]), &local, &remote, &ctx, &bytes);
    let writes: Vec<&str> = plan
        .apply
        .ops
        .iter()
        .filter_map(|op| match op {
            ApplyOp::Write { path, .. } => Some(path.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(writes.len(), 1, "one twin waits behind the other");
    assert_eq!(plan.adopt.len(), 1, "only the written key adopts");
    let waiter = if plan.adopt[0].0 == first_key {
        &second_key
    } else {
        &first_key
    };
    assert!(
        plan.pending.iter().any(|(k, _)| k == waiter),
        "the waiting twin stays pending"
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == waiter && *h == Hold::Unplaced),
        "the waiting twin names its occupied cause"
    );
}

#[test]
fn first_sync_onesided_copy_on_a_taken_fold_goes_at_a_free_name() {
    let vault = vault();
    let ours = b"---\nid: ours0001\n---\nours\n";
    let theirs = b"---\nid: theirs01\n---\ntheirs\n";
    let holder_file = b"---\nid: theirs01\n---\ntheirs here\n";
    let our_key = vault.key_of(
        "manuscript/ch2/moved3.md",
        &IdentOf::Id(Ident::parse("ours0001").expect("an id")),
    );
    let holder_key = vault.key_of(
        "elsewhere.md",
        &IdentOf::Id(Ident::parse("theirs01").expect("an id")),
    );
    assert_ne!(our_key, holder_key, "two keys meet at the fold");
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![
        (
            "manuscript/ch2/moved3.md",
            ours,
            IdentOf::Id(Ident::parse("ours0001").expect("an id")),
        ),
        (
            "manuscript/ch2/other.md",
            holder_file,
            IdentOf::Id(Ident::parse("theirs01").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            holder_key.clone(),
            remote_file(
                "manuscript/ch2/moved3.md",
                "7",
                7,
                None,
                theirs,
                Some("theirs01"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Rename { from, to, .. }
                if from == "manuscript/ch2/moved3.md"
                    && to == "manuscript/ch2/moved3-2.md")),
        "ours is renamed first: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().any(|p| p.key == our_key
            && p.reason == PushReason::Create
            && p.path == "manuscript/ch2/moved3-2.md"),
        "the one-sided copy goes at the free name: {:?}",
        plan.push
    );
    assert!(
        plan.push
            .iter()
            .all(|p| p.key != our_key || p.path != "manuscript/ch2/moved3.md"),
        "no claim takes the held fold: {:?}",
        plan.push
    );
}

#[test]
fn first_sync_holds_a_write_beside_a_skipped_file() {
    let vault = vault();
    let local_path = "manuscript/cafe\u{301}.md";
    let remote_path = "manuscript/caf\u{e9}.md";
    assert_eq!(
        crate::crypto::unicode::fold_path(local_path),
        crate::crypto::unicode::fold_path(remote_path),
        "one fold, two spellings"
    );
    let content = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        remote_path,
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let (local, bytes) = view(vec![(local_path, b"plain bytes", IdentOf::NoId)]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(remote_path, "1", 1, None, content, Some("s1scene1")),
        )]),
        complete: true,
    };
    let ctx = PlanCtx {
        first_sync: true,
        ..PlanCtx::default()
    };
    let plan = run(&state_with(vec![]), &local, &remote, &ctx, &bytes);
    assert!(!has_op(&plan, "write"), "no twin lands beside a held file");
    assert!(
        plan.pending.iter().any(|(k, _)| k == &key),
        "the write stays pending"
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unplaced),
        "the write names its occupied cause"
    );
    assert!(plan.ask.is_none(), "waiting asks nothing");
}

#[test]
fn first_sync_keep_both_renames_behind_a_dodging_occupant() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let occupant = b"---\nid: s9scene9\n---\noccupant\n";
    let key = vault.key_of(
        "manuscript/ch1/scene3.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch2/moved3.md", "2", 2, theirs, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![
        (
            "manuscript/ch1/scene3.md",
            ours,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            "manuscript/ch2/moved3.md",
            occupant,
            IdentOf::Id(Ident::parse("s9scene9").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/ch2/moved3.md",
                "2",
                2,
                None,
                theirs,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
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
    assert_eq!(
        renames,
        [
            (
                "manuscript/ch2/moved3.md".to_owned(),
                "manuscript/ch2/moved3-2.md".to_owned()
            ),
            (
                "manuscript/ch1/scene3.md".to_owned(),
                "manuscript/ch2/moved3.md".to_owned()
            ),
        ],
        "the dodge vacates the vault's path before the answer's rename: {:?}",
        plan.apply.ops
    );
    assert!(
        !plan.hold.iter().any(|(_, h)| *h == Hold::Unplaced),
        "no Unplaced hold behind a vacated target: {:?}",
        plan.hold
    );
    assert!(has_op(&plan, "copy"), "ours is kept");
    assert!(has_op(&plan, "write"), "theirs is written");
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "theirs is adopted"
    );
    assert!(plan.push.len() == 1, "only the dodge's claim pushes");
}

#[test]
fn first_sync_pushes_a_onesided_broken_file_with_its_lenient_ident() {
    let vault = vault();
    let content = b"---\nid: simid02\n---\nbody\xff\xfe\n";
    let ident = IdentOf::Unparseable {
        ident: Ident::parse("simid02"),
    };
    let key = vault.key_of("manuscript/ch1/scene2-2-2.md", &ident);
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![("manuscript/ch1/scene2-2-2.md", content, ident)]);
    let remote = RemoteView {
        objects: BTreeMap::new(),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    let push = plan
        .push
        .iter()
        .find(|p| p.key == key)
        .expect("the one-sided file pushes");
    assert_eq!(
        push.ident,
        Ident::parse("simid02"),
        "the push carries the lenient ident",
    );
}

#[test]
fn l35_a_parked_first_sync_pair_cannot_adopt_its_tomb() {
    let ours = b"---\nid: f1scene1\n---\nours\n";
    let from = "manuscript/CH1/a.md";
    let at = "manuscript/ch1/a.md";
    let key = vault().key_of(at, &IdentOf::Id(Ident::parse("f1scene2").unwrap()));
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        from,
        ours,
        IdentOf::Id(Ident::parse("f1scene1").unwrap()),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb(at, "7", 7, other_stamp(6), Some("f1scene2")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
    let running = run(&state, &local, &remote, &ctx, &bytes);
    assert!(matches!(
        running.apply.ops.as_slice(),
        [ApplyOp::Copy { .. }, ApplyOp::Remove { .. }]
    ));
    assert!(running.adopt.iter().any(|(owner, _)| owner == &key));

    ctx.apply_failed_cooldown.insert(from.to_owned());
    let parked = run(&state, &local, &remote, &ctx, &bytes);
    assert!(parked.apply.ops.is_empty());
    assert!(
        parked.adopt.is_empty(),
        "the differently spelled tomb also waits"
    );
    assert!(parked.pending.iter().any(|(owner, _)| owner == &key));
}

#[test]
fn l35_first_sync_use_synced_receipts_belong_to_the_remote_pair_key() {
    let from = "manuscript/CH1/a.md";
    let at = "manuscript/ch1/a.md";
    let ours = b"---\nid: f1scene1\n---\nours\n";
    let theirs = b"---\nid: f1scene2\n---\ntheirs\n";
    let key = vault().key_of(at, &IdentOf::Id(Ident::parse("f1scene2").unwrap()));
    let (local, bytes) = view(vec![(
        from,
        ours,
        IdentOf::Id(Ident::parse("f1scene1").unwrap()),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(at, "7", 7, None, theirs, Some("f1scene2")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::UseSynced);
    let plan = run(&state_with(vec![]), &local, &remote, &ctx, &bytes);
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [ApplyOp::Rename { .. }, ApplyOp::Write { .. }]
    ));
    assert_eq!(plan.linked, BTreeSet::from([key.clone()]));
    let [(owner, receipt)] = plan.applying.as_slice() else {
        panic!("expected a single receive receipt");
    };
    assert_eq!(owner, &key);
    assert_eq!(receipt.version.as_str(), "7");
    assert_eq!(
        receipt.states.last(),
        Some(&(at.to_owned(), Some(B3::of(theirs))))
    );
}

#[test]
fn l35_an_idless_first_sync_dodge_stays_out_of_scope_across_a_crash() {
    use crate::local::{Local, LocalOp, LocalReply, Outcome, Scope};
    use crate::model::{Millis, Origin};
    use crate::sim::{MemLocal, MemLocalConfig};

    let source = "Manuscript/a.md";
    let remote_path = "manuscript/a.md";
    let target = "Manuscript/a-2.md";
    let plain = b"an opaque working copy\n";
    let remote_body = b"---\nid: f1scene2\n---\nsynced\n";
    let remote_key = vault().key_of(remote_path, &IdentOf::Id(Ident::parse("f1scene2").unwrap()));
    let new_key = vault().key_of(target, &IdentOf::Out);
    let mut disk = MemLocal::new(MemLocalConfig {
        seed: 26,
        case_insensitive: true,
        history: false,
        project_id: None,
    });
    disk.write(Millis::from_u64(0), source, plain.to_vec(), Origin::Other);
    let scan = |disk: &mut MemLocal, opaque| {
        let Ok(LocalReply::Scanned(view)) = disk.exec(&LocalOp::Scan {
            scope: Scope::All,
            opaque,
        }) else {
            panic!("the disk scans");
        };
        view
    };
    let mut state = state_with(vec![]);
    let local = scan(&mut disk, crate::plan::opaque_set(&state, &vault()));
    assert_eq!(local.files[source].ident, IdentOf::Out);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            remote_key,
            remote_file(remote_path, "7", 7, None, remote_body, Some("f1scene2")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    let bytes = BTreeMap::from([(source.to_owned(), plain.to_vec())]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(matches!(plan.apply.ops.as_slice(), [ApplyOp::Rename { from, .. }] if from == source));
    assert!(
        plan.push
            .iter()
            .any(|push| push.key == new_key && push.ident.is_none())
    );
    assert!(
        plan.applying.is_empty(),
        "neither oid owns a fetched version"
    );
    state.applying.extend(plan.applying);
    let saved = SyncState::parse(state.to_json().as_bytes()).unwrap();
    let Ok(LocalReply::Applied(outcomes)) = disk.exec(&LocalOp::Apply(plan.apply)) else {
        panic!("the dodge applies");
    };
    assert!(matches!(outcomes.as_slice(), [Outcome::Done(_)]));
    let mut disk = disk.reopen();
    let local = scan(&mut disk, crate::plan::opaque_set(&saved, &vault()));
    assert_eq!(local.files[target].ident, IdentOf::Out);
    assert_eq!(disk.get(target), Some(plain.as_slice()));
    assert!(disk.take_adoptions().is_empty());
    let replay = run(
        &saved,
        &local,
        &remote,
        &ctx,
        &BTreeMap::from([(target.to_owned(), plain.to_vec())]),
    );
    assert!(
        replay
            .push
            .iter()
            .any(|push| push.key == new_key && push.ident.is_none())
    );
}
