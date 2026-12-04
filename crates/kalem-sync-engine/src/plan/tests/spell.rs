use super::*;

#[test]
fn an_overwrite_beside_a_staying_twin_goes_on_a_sensitive_disk() {
    let vault = vault();
    let old = b"---\nid: s1scene0\n---\nv66\n";
    let new = b"---\nid: s1scene0\n---\nv95\n";
    let id = || IdentOf::Id(Ident::parse("s1scene0").expect("an id"));
    let key = vault.key_of("manuscript/CH1/scene0.md", &id());
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/CH1/scene0.md", "66", 66, old, Some("s1scene0")),
    )]);
    let (local, bytes) = view(vec![
        ("manuscript/CH1/scene0.md", old, id()),
        (
            "manuscript/ch1/scene0.md",
            b"---\nid: otherid01\n---\nown\n",
            IdentOf::Id(Ident::parse("otherid01").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/CH1/scene0.md",
                "95",
                95,
                Some(stamp(93)),
                new,
                Some("s1scene0"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Write { path, .. } if path == "manuscript/CH1/scene0.md"
        )),
        "the overwrite beside the staying twin goes"
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "the newer version adopts"
    );
}

#[test]
fn an_overwrite_beside_a_staying_twin_waits_on_an_insensitive_disk() {
    let vault = vault();
    let old = b"---\nid: s1scene0\n---\nv66\n";
    let new = b"---\nid: s1scene0\n---\nv95\n";
    let id = || IdentOf::Id(Ident::parse("s1scene0").expect("an id"));
    let key = vault.key_of("manuscript/CH1/scene0.md", &id());
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/CH1/scene0.md", "66", 66, old, Some("s1scene0")),
    )]);
    let (mut local, bytes) = view(vec![
        ("manuscript/CH1/scene0.md", old, id()),
        (
            "manuscript/ch1/scene0.md",
            b"---\nid: otherid01\n---\nown\n",
            IdentOf::Id(Ident::parse("otherid01").expect("an id")),
        ),
    ]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/CH1/scene0.md",
                "95",
                95,
                Some(stamp(93)),
                new,
                Some("s1scene0"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !has_op(&plan, "write"),
        "the overwrite beside the staying twin waits"
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unplaced),
        "the key waits as Unplaced"
    );
}

#[test]
fn a_same_fold_rename_past_a_staying_twin_waits() {
    let vault = vault();
    let content = b"---\nid: s1scene4\n---\nbody\n";
    let id = || IdentOf::Id(Ident::parse("s1scene4").expect("an id"));
    let key = vault.key_of("manuscript/CH1/scene4.md", &id());
    let state = state_with(vec![(
        key.clone(),
        live_entry(
            "manuscript/CH1/scene4.md",
            "1",
            1,
            content,
            Some("s1scene4"),
        ),
    )]);
    let (local, bytes) = view(vec![
        ("manuscript/CH1/scene4.md", content, id()),
        (
            "manuscript/ch1/scene4.md",
            b"---\nno id\n---\nloose\n",
            IdentOf::NoId,
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/ch1/scene4.md",
                "2",
                2,
                Some(stamp(1)),
                content,
                Some("s1scene4"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !has_op(&plan, "rename"),
        "the respell onto the staying twin waits"
    );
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
}

#[test]
fn a_quoted_same_body_rewrite_still_holds() {
    let vault = vault();
    let synced = b"---\nid: \"simid01\" # keep\n---\nbody\n";
    let rewritten = b"---\nid: \"simid02\" # keep\n---\nbody\n";
    let old_key = vault.key_of(
        "manuscript/ch1/scene1.md",
        &IdentOf::Id(Ident::parse("simid01").expect("an id")),
    );
    let new_key = vault.key_of(
        "manuscript/ch1/scene1.md",
        &IdentOf::Id(Ident::parse("simid02").expect("an id")),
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
            RemoteObject::Same {
                version: Version::new("1".to_owned()),
            },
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
            .any(|(k, h)| k == &new_key && *h == Hold::Unparseable),
        "the rewrite holds: {:?}",
        plan.hold
    );
    assert!(
        plan.push.iter().all(|push| push.key != new_key),
        "the rewrite claims nothing: {:?}",
        plan.push
    );
}

#[test]
fn a_same_body_rewrite_holds_past_a_newer_version() {
    let vault = vault();
    let synced = b"---\nid: \"simid01\" # keep\n---\nbody\n";
    let rewritten = b"---\nid: \"simid02\" # keep\n---\nbody\n";
    let updated = b"---\nid: simid01\n---\nnew body\n";
    let old_key = vault.key_of(
        "manuscript/ch1/scene1.md",
        &IdentOf::Id(Ident::parse("simid01").expect("an id")),
    );
    let new_key = vault.key_of(
        "manuscript/ch1/scene1.md",
        &IdentOf::Id(Ident::parse("simid02").expect("an id")),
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
                updated,
                Some("simid01"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.origins
        .insert("manuscript/ch1/scene1.md".to_owned(), SchedOrigin::Other);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    for key in [&old_key, &new_key] {
        assert!(
            plan.hold
                .iter()
                .any(|(k, h)| k == key && *h == Hold::Unparseable),
            "both keys hold: {:?}",
            plan.hold
        );
    }
    assert!(
        plan.apply.ops.is_empty(),
        "nothing is written over the rewrite: {:?}",
        plan.apply.ops
    );
    assert!(plan.adopt.is_empty(), "nothing adopts");
    assert!(plan.push.is_empty(), "nothing pushes: {:?}", plan.push);
}

#[test]
fn a_same_body_rewrite_lets_a_moved_newer_version_land() {
    let vault = vault();
    let synced = b"---\nid: \"simid01\" # keep\n---\nbody\n";
    let rewritten = b"---\nid: \"simid02\" # keep\n---\nbody\n";
    let updated = b"---\nid: simid01\n---\nnew body\n";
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
                "manuscript/ch2/moved1.md",
                "9",
                9,
                None,
                updated,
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
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Write { path, .. } if path == "manuscript/ch2/moved1.md")),
        "the moved version lands at its own path: {:?}",
        plan.apply.ops
    );
    assert!(
        !plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Write { path, .. } if path == "manuscript/ch1/scene1.md")),
        "nothing is written over the rewrite: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &old_key),
        "the old key adopts it"
    );
}

#[test]
fn a_same_body_rewrite_holds_past_a_newer_version_at_a_fold_twin() {
    let vault = vault();
    let synced = b"---\nid: \"simid01\" # keep\n---\nbody\n";
    let rewritten = b"---\nid: \"simid02\" # keep\n---\nbody\n";
    let updated = b"---\nid: simid01\n---\nnew body\n";
    let old_key = vault.key_of(
        "manuscript/ch1/scene1.md",
        &IdentOf::Id(Ident::parse("simid01").expect("an id")),
    );
    let new_key = vault.key_of(
        "manuscript/ch1/scene1.md",
        &IdentOf::Id(Ident::parse("simid02").expect("an id")),
    );
    for (twin, insensitive) in [
        ("manuscript/CH1/scene1.md", false),
        ("manuscript/ch1/Scene1.md", true),
    ] {
        let state = state_with(vec![(
            old_key.clone(),
            live_entry("manuscript/ch1/scene1.md", "1", 1, synced, Some("simid01")),
        )]);
        let (mut local, bytes) = view(vec![(
            "manuscript/ch1/scene1.md",
            rewritten,
            IdentOf::Id(Ident::parse("simid02").expect("an id")),
        )]);
        local.case_insensitive = insensitive;
        let remote = RemoteView {
            objects: BTreeMap::from([(
                old_key.clone(),
                remote_file(twin, "9", 9, None, updated, Some("simid01")),
            )]),
            complete: true,
        };
        let mut ctx = ctx();
        ctx.origins
            .insert("manuscript/ch1/scene1.md".to_owned(), SchedOrigin::Other);
        let plan = run(&state, &local, &remote, &ctx, &bytes);
        for key in [&old_key, &new_key] {
            assert!(
                plan.hold
                    .iter()
                    .any(|(k, h)| k == key && *h == Hold::Unparseable),
                "{twin}: both keys hold: {:?}",
                plan.hold
            );
        }
        assert!(
            plan.apply.ops.is_empty(),
            "{twin}: nothing is written beside the rewrite: {:?}",
            plan.apply.ops
        );
        assert!(plan.adopt.is_empty(), "{twin}: nothing adopts");
        assert!(
            plan.push.is_empty(),
            "{twin}: nothing pushes: {:?}",
            plan.push
        );
    }
}

#[test]
fn a_case_only_remote_respell_is_no_move_on_an_insensitive_disk() {
    let vault = vault();
    let content = b"---\nid: s1mover\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/ch1/scene0.md",
        &IdentOf::Id(Ident::parse("s1mover").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch1/scene0.md", "1", 1, content, Some("s1mover")),
    )]);
    let (mut local, bytes) = view(vec![(
        "manuscript/ch2/scene0.md",
        content,
        IdentOf::Id(Ident::parse("s1mover").expect("an id")),
    )]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/CH1/scene0.md",
                "2",
                2,
                Some(stamp(1)),
                content,
                Some("s1mover"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !has_op(&plan, "rename"),
        "our move is not renamed back: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "the remote version adopts: {:?}",
        plan.adopt
    );
    assert!(
        plan.push.iter().any(|p| {
            p.key == key && p.path == "manuscript/ch2/scene0.md" && p.reason == PushReason::Edit
        }),
        "our path pushes over the remote version: {:?}",
        plan.push
    );
}

#[test]
fn a_case_only_remote_respell_is_no_move_on_a_sensitive_disk_with_one_spelling() {
    let vault = vault();
    let content = b"---\nid: s1trashed\n---\nbody\n";
    let sib = b"---\nid: s1sib\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/ch1/scene0.md",
        &IdentOf::Id(Ident::parse("s1trashed").expect("an id")),
    );
    let sib_key = vault.key_of(
        "manuscript/ch1/scene9.md",
        &IdentOf::Id(Ident::parse("s1sib").expect("an id")),
    );
    let state = state_with(vec![
        (
            key.clone(),
            live_entry(
                "manuscript/ch1/scene0.md",
                "1",
                1,
                content,
                Some("s1trashed"),
            ),
        ),
        (
            sib_key.clone(),
            live_entry("manuscript/ch1/scene9.md", "1", 1, sib, Some("s1sib")),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "trash/scene0.md",
            content,
            IdentOf::Id(Ident::parse("s1trashed").expect("an id")),
        ),
        (
            "manuscript/ch1/scene9.md",
            sib,
            IdentOf::Id(Ident::parse("s1sib").expect("an id")),
        ),
    ]);
    assert!(!local.case_insensitive, "the disk is case-sensitive");
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                remote_file(
                    "manuscript/CH1/scene0.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    content,
                    Some("s1trashed"),
                ),
            ),
            (
                sib_key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push.iter().any(|p| {
            p.key == key && p.path == "trash/scene0.md" && p.reason == PushReason::Edit
        }),
        "our trash path pushes over the remote version: {:?}",
        plan.push
    );
    assert!(
        !plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, .. } if from == "trash/scene0.md"
        )),
        "no rename leaves the trash: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "the remote version adopts: {:?}",
        plan.adopt
    );
}

#[test]
fn a_case_only_remote_respell_still_counts_with_no_local_move_on_a_sensitive_disk() {
    let vault = vault();
    let content = b"---\nid: s1kept\n---\nbody\n";
    let edited = b"---\nid: s1kept\n---\nbody, edited\n";
    let key = vault.key_of(
        "manuscript/ch1/scene0.md",
        &IdentOf::Id(Ident::parse("s1kept").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch1/scene0.md", "1", 1, content, Some("s1kept")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/ch1/scene0.md",
        edited,
        IdentOf::Id(Ident::parse("s1kept").expect("an id")),
    )]);
    assert!(!local.case_insensitive, "the disk is case-sensitive");
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/CH1/scene0.md",
                "2",
                2,
                Some(stamp(1)),
                content,
                Some("s1kept"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !plan
            .push
            .iter()
            .any(|p| p.key == key && p.path == "manuscript/ch1/scene0.md"),
        "our old spelling never pushes back over R's respell: {:?}",
        plan.push
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == key && p.path == "manuscript/CH1/scene0.md"),
        "our edit goes at R's spelling: {:?}",
        plan.push
    );
}

#[test]
fn a_case_only_remote_move_stands_when_both_spellings_are_on_disk() {
    let vault = vault();
    let content = b"---\nid: s1trashed\n---\nbody\n";
    let sib = b"---\nid: s1sib\n---\nbody\n";
    let other = b"---\nid: s1other\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/ch1/scene0.md",
        &IdentOf::Id(Ident::parse("s1trashed").expect("an id")),
    );
    let sib_key = vault.key_of(
        "manuscript/ch1/scene9.md",
        &IdentOf::Id(Ident::parse("s1sib").expect("an id")),
    );
    let other_key = vault.key_of(
        "manuscript/CH1/scene8.md",
        &IdentOf::Id(Ident::parse("s1other").expect("an id")),
    );
    let state = state_with(vec![
        (
            key.clone(),
            live_entry(
                "manuscript/ch1/scene0.md",
                "1",
                1,
                content,
                Some("s1trashed"),
            ),
        ),
        (
            sib_key.clone(),
            live_entry("manuscript/ch1/scene9.md", "1", 1, sib, Some("s1sib")),
        ),
        (
            other_key.clone(),
            live_entry("manuscript/CH1/scene8.md", "1", 1, other, Some("s1other")),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "trash/scene0.md",
            content,
            IdentOf::Id(Ident::parse("s1trashed").expect("an id")),
        ),
        (
            "manuscript/ch1/scene9.md",
            sib,
            IdentOf::Id(Ident::parse("s1sib").expect("an id")),
        ),
        (
            "manuscript/CH1/scene8.md",
            other,
            IdentOf::Id(Ident::parse("s1other").expect("an id")),
        ),
    ]);
    assert!(!local.case_insensitive, "the disk is case-sensitive");
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                remote_file(
                    "manuscript/CH1/scene0.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    content,
                    Some("s1trashed"),
                ),
            ),
            (
                sib_key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
            (
                other_key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !plan
            .push
            .iter()
            .any(|p| p.key == key && p.path == "trash/scene0.md"),
        "no trash push when both spellings are real: {:?}",
        plan.push
    );
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, .. } if from == "trash/scene0.md"
        )),
        "the layout still wins and renames the file back: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_case_only_remote_move_stands_when_neither_spelling_is_on_disk() {
    let vault = vault();
    let content = b"---\nid: s1trashed\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/ch1/scene0.md",
        &IdentOf::Id(Ident::parse("s1trashed").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry(
            "manuscript/ch1/scene0.md",
            "1",
            1,
            content,
            Some("s1trashed"),
        ),
    )]);
    let (local, bytes) = view(vec![(
        "trash/scene0.md",
        content,
        IdentOf::Id(Ident::parse("s1trashed").expect("an id")),
    )]);
    assert!(!local.case_insensitive, "the disk is case-sensitive");
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/CH1/scene0.md",
                "2",
                2,
                Some(stamp(1)),
                content,
                Some("s1trashed"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !plan
            .push
            .iter()
            .any(|p| p.key == key && p.path == "trash/scene0.md"),
        "no trash push when the disk holds neither spelling: {:?}",
        plan.push
    );
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, .. } if from == "trash/scene0.md"
        )),
        "the layout still wins and renames the file back: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_rename_inside_a_respelled_folder_keeps_its_own_spelling() {
    let vault = vault();
    let content = b"---\nid: s1renamed\n---\nbody\n";
    let sib = b"---\nid: s1sib\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/ch1/scene0.md",
        &IdentOf::Id(Ident::parse("s1renamed").expect("an id")),
    );
    let sib_key = vault.key_of(
        "manuscript/ch1/scene9.md",
        &IdentOf::Id(Ident::parse("s1sib").expect("an id")),
    );
    let state = state_with(vec![
        (
            key.clone(),
            live_entry(
                "manuscript/ch1/scene0.md",
                "1",
                1,
                content,
                Some("s1renamed"),
            ),
        ),
        (
            sib_key.clone(),
            live_entry("manuscript/ch1/scene9.md", "1", 1, sib, Some("s1sib")),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "manuscript/ch1/renamed.md",
            content,
            IdentOf::Id(Ident::parse("s1renamed").expect("an id")),
        ),
        (
            "manuscript/ch1/scene9.md",
            sib,
            IdentOf::Id(Ident::parse("s1sib").expect("an id")),
        ),
    ]);
    assert!(!local.case_insensitive, "the disk is case-sensitive");
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                remote_file(
                    "manuscript/CH1/scene0.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    content,
                    Some("s1renamed"),
                ),
            ),
            (
                sib_key.clone(),
                RemoteObject::Same {
                    version: Version::new("1".to_owned()),
                },
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == key && p.path == "manuscript/ch1/renamed.md"),
        "our rename pushes at our path: {:?}",
        plan.push
    );
    assert!(
        !plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, .. } if from == "manuscript/ch1/renamed.md"
        )),
        "no rename touches our file: {:?}",
        plan.apply.ops
    );
}

#[test]
fn identical_edits_adopt_and_still_move_to_the_merged_path() {
    let vault = vault();
    let base = b"id: yamlid01\norder: []\n# touched 1\n";
    let both = b"id: yamlid01\norder: []\n# touched 1\n# touched 5\n";
    let key = vault.key_of(
        "trash/_folder.yaml",
        &IdentOf::Id(Ident::parse("yamlid01").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("trash/_folder.yaml", "1", 1, base, Some("yamlid01")),
    )]);
    let (local, bytes) = view(vec![(
        "trash/_folder.yaml",
        both,
        IdentOf::Id(Ident::parse("yamlid01").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "trash/trash-2/_folder.yaml",
                "2",
                2,
                Some(stamp(1)),
                both,
                Some("yamlid01"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, to, .. }
                if from == "trash/_folder.yaml" && to == "trash/trash-2/_folder.yaml"
        )),
        "ours moves to the merged path: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "the version adopts"
    );
    assert!(!has_op(&plan, "write"), "equal bytes need no write");
    assert!(!has_op(&plan, "copy"), "equal bytes need no copy");
    assert!(plan.push.is_empty(), "merged equals R: no push");
}

#[test]
fn identical_edits_with_our_move_winning_push_the_merged_path() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let both = b"---\nid: s1scene1\n---\nsame\n";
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
        both,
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
                both,
                Some("s1scene1"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "the version adopts"
    );
    assert!(!has_op(&plan, "write"), "equal bytes need no write");
    assert!(!has_op(&plan, "copy"), "equal bytes need no copy");
    let push = plan
        .push
        .iter()
        .find(|p| p.key == key)
        .expect("the merged path pushes over R");
    assert_eq!(push.path, "manuscript/b.md");
    assert_eq!(push.blake3, Some(B3::of(both)));
}
