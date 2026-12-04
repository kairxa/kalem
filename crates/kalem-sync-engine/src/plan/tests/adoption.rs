use super::*;

#[test]
fn a_self_adoption_keeps_its_name_on_the_first_scan() {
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
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: path.to_owned(),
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
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == path),
        "the scene creates at its own path: {:?}",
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
        !has_op(&plan, "rename"),
        "nothing renames: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().all(|p| !p.path.contains("-2")),
        "no -2 placement: {:?}",
        plan.push
    );
}

#[test]
fn a_self_adoption_without_frontmatter_keeps_its_name() {
    let vault = vault();
    let opaque = b"Locked.\n";
    let scene = b"---\nid: s1scene1\n---\nLocked.\n";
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
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == path),
        "the scene creates at its own path: {:?}",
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
        !has_op(&plan, "rename"),
        "nothing renames: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_self_adoption_of_a_folder_file_keeps_its_name() {
    let vault = vault();
    let opaque = b"order: []\n";
    let scene = b"id: s1scene1\norder: []\n";
    let path = "manuscript/locked/_folder.yaml";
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
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == path),
        "the folder file creates at its own path: {:?}",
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
        !has_op(&plan, "rename"),
        "nothing renames: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_self_adoption_at_a_case_variant_keeps_its_name() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let path = "manuscript/locked/locked.md";
    let stood = "manuscript/Locked/locked.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (mut local, bytes) = view(vec![(
        stood,
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            remote_file(path, "1", 1, None, opaque, None),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == path),
        "the scene creates at the name: {:?}",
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
        !has_op(&plan, "rename"),
        "nothing renames: {:?}",
        plan.apply.ops
    );
}

#[test]
fn the_same_id_less_bytes_at_two_paths_adopts_one() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let one = "manuscript/locked/locked.md";
    let two = "manuscript/other/twin.md";
    let old_one = vault.key_of(one, &IdentOf::NoId);
    let old_two = vault.key_of(two, &IdentOf::NoId);
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![
        (old_one.clone(), live_entry(one, "1", 1, opaque, None)),
        (old_two.clone(), live_entry(two, "1", 1, opaque, None)),
    ]);
    let (local, bytes) = view(vec![
        (
            one,
            scene,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (two, opaque, IdentOf::NoId),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                old_one.clone(),
                remote_file(one, "1", 1, None, opaque, None),
            ),
            (
                old_two.clone(),
                remote_file(two, "1", 1, None, opaque, None),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == one),
        "the adopted file creates at its own path: {:?}",
        plan.push
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == old_one && p.reason == PushReason::Delete),
        "the adopted entry tombs: {:?}",
        plan.push
    );
    assert!(
        plan.push.iter().all(|p| p.key != old_two),
        "the twin entry stands: {:?}",
        plan.push
    );
    assert!(
        !has_op(&plan, "rename"),
        "nothing renames: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_self_adoption_with_an_edit_dodges_to_a_free_name() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\nMore.\n";
    let path = "manuscript/locked/locked.md";
    let placed = "manuscript/locked/locked-2.md";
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
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == placed),
        "the edited scene dodges to a free name: {:?}",
        plan.push
    );
    assert!(
        plan.push.iter().all(|p| p.key != old_key),
        "the old key waits for its second scan: {:?}",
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
fn an_adopted_file_that_also_moved_creates_at_its_new_path() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let path = "manuscript/locked/locked.md";
    let moved = "manuscript/other/moved.md";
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
        moved,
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
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == moved),
        "the moved scene creates at its new path: {:?}",
        plan.push
    );
    assert!(
        plan.push.iter().all(|p| p.key != old_key),
        "the old key waits for its second scan: {:?}",
        plan.push
    );
    assert!(
        !has_op(&plan, "rename"),
        "nothing renames: {:?}",
        plan.apply.ops
    );
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    ctx.vanish_seen.insert(old_key.clone(), 0);
    ctx.scan_index = 1;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == old_key && p.reason == PushReason::Delete),
        "the old key tombs on its second scan: {:?}",
        plan.push
    );
}

#[test]
fn an_adoption_at_a_case_variant_on_a_case_sensitive_disk_is_a_move() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let path = "manuscript/locked/locked.md";
    let stood = "manuscript/Locked/Locked.md";
    let placed = "manuscript/Locked/Locked-2.md";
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
        stood,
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
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == placed),
        "the scene dodges to a free name: {:?}",
        plan.push
    );
    assert!(
        plan.push.iter().all(|p| p.key != old_key),
        "the old key waits for its second scan: {:?}",
        plan.push
    );
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, to, .. } if from == stood && to == placed
        )),
        "the file moves aside first: {:?}",
        plan.apply.ops
    );
}

#[test]
fn an_adoption_of_a_duplicated_id_waits() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let other = b"---\nid: s1scene1\n---\nOther.\n";
    let path = "manuscript/locked/locked.md";
    let held = "manuscript/a.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (local, bytes) = view(vec![
        (
            path,
            scene,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            held,
            other,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
    ]);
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
        "the old key waits: {:?}",
        plan.push
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == held),
        "the holder claims its own path: {:?}",
        plan.push
    );
    assert!(
        !has_op(&plan, "rename"),
        "nothing renames: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_self_adoption_with_a_same_bytes_twin_freezes_behind_the_held_file() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let path = "manuscript/locked/locked.md";
    let twin = "manuscript/other/twin.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let twin_key = vault.key_of(twin, &IdentOf::NoId);
    let state = state_with(vec![
        (old_key.clone(), live_entry(path, "1", 1, opaque, None)),
        (twin_key.clone(), live_entry(twin, "1", 1, opaque, None)),
    ]);
    let (local, bytes) = view(vec![
        (
            path,
            scene,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (twin, opaque, IdentOf::NoId),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                old_key.clone(),
                remote_file(path, "1", 1, None, opaque, None),
            ),
            (
                twin_key.clone(),
                remote_file(twin, "1", 1, None, opaque, None),
            ),
        ]),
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
        "no tomb goes while the new key's create is held: {:?}",
        plan.push
    );
}

#[test]
fn an_incomplete_scan_decides_no_adoption() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let path = "manuscript/locked/locked.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (mut local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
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
        plan.hold.iter().all(|(k, _)| k != &old_key),
        "the old key waits silently on an incomplete scan: {:?}",
        plan.hold
    );
}

#[test]
fn a_reported_adoption_with_an_edit_keeps_its_name() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let edited = b"---\ntitle: Locked\n---\nHeld.\nMore.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\nMore.\n";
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
    let (mut local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local.adopted.push(AdoptedFile {
        path: path.to_owned(),
        id: "s1scene1".to_owned(),
        before: B3::of(edited),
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
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == path),
        "the scene creates at its own path: {:?}",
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
        !has_op(&plan, "rename"),
        "nothing renames: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().all(|p| !p.path.contains("-2")),
        "no -2 placement: {:?}",
        plan.push
    );
}

#[test]
fn a_reported_adoption_through_the_reserialise_branch_keeps_its_name() {
    let vault = vault();
    let opaque = b"---\nid: \ntitle: Locked\n---\nHeld.\n";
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
    let (mut local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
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
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == path),
        "the scene creates at its own path: {:?}",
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
        !has_op(&plan, "rename"),
        "nothing renames: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().all(|p| !p.path.contains("-2")),
        "no -2 placement: {:?}",
        plan.push
    );
}

#[test]
fn a_reported_adoption_on_an_incomplete_scan_still_waits() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let edited = b"---\ntitle: Locked\n---\nHeld.\nMore.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\nMore.\n";
    let path = "manuscript/locked/locked.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (mut local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local.complete = false;
    local.adopted.push(AdoptedFile {
        path: path.to_owned(),
        id: "s1scene1".to_owned(),
        before: B3::of(edited),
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
        "no tomb goes on an incomplete scan: {:?}",
        plan.push
    );
    assert!(
        plan.hold.iter().all(|(k, _)| k != &old_key),
        "the old key waits silently on an incomplete scan: {:?}",
        plan.hold
    );
}

#[test]
fn an_incomplete_scan_with_a_reported_adoption_waits_for_its_tomb() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let edited = b"---\ntitle: Locked\n---\nHeld.\nMore.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\nMore.\n";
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
    let (mut local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local.complete = false;
    local.adopted.push(AdoptedFile {
        path: path.to_owned(),
        id: "s1scene1".to_owned(),
        before: B3::of(edited),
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
        "no tomb goes on an incomplete scan: {:?}",
        plan.push
    );
    assert!(
        plan.hold.iter().all(|(k, _)| k != &old_key),
        "the old key waits silently on an incomplete scan: {:?}",
        plan.hold
    );
    assert!(
        plan.push.iter().all(|p| p.key != new_key),
        "the new key claims nothing on an incomplete scan: {:?}",
        plan.push
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &new_key && *h == Hold::Unplaced),
        "the new key waits for its tomb: {:?}",
        plan.hold
    );
    assert!(
        !has_op(&plan, "rename"),
        "nothing renames on an incomplete scan: {:?}",
        plan.apply.ops
    );
}

#[test]
fn an_incomplete_scan_with_a_pure_adoption_waits_for_its_tomb() {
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
    let (mut local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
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
        plan.push.iter().all(|p| p.key != new_key),
        "the new key claims nothing on an incomplete scan: {:?}",
        plan.push
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &new_key && *h == Hold::Unplaced),
        "the new key waits for its tomb: {:?}",
        plan.hold
    );
    assert!(
        !has_op(&plan, "rename"),
        "nothing renames on an incomplete scan: {:?}",
        plan.apply.ops
    );
}

#[test]
fn an_incomplete_scan_with_a_newer_remote_still_dodges() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let edited = b"---\ntitle: Locked\n---\nHeld.\nMore.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\nMore.\n";
    let newer = b"---\ntitle: Locked\n---\nHeld.\nTheirs.\n";
    let path = "manuscript/locked/locked.md";
    let placed = "manuscript/locked/locked-2.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (mut local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local.complete = false;
    local.adopted.push(AdoptedFile {
        path: path.to_owned(),
        id: "s1scene1".to_owned(),
        before: B3::of(edited),
    });
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            remote_file(path, "2", 2, None, newer, None),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == placed),
        "the adopted file dodges behind the newer version: {:?}",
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
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Write { path: at, .. } if at == path
        )),
        "theirs downloads at the name: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_reported_adoption_of_a_duplicated_id_on_an_incomplete_scan_ignores_the_copy() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let other = b"---\nid: s1scene1\n---\nOther.\n";
    let path = "manuscript/locked/locked.md";
    let held = "manuscript/a.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (mut local, bytes) = view(vec![
        (
            path,
            scene,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            held,
            other,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
    ]);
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
        "the old key waits: {:?}",
        plan.push
    );
    assert!(
        plan.hold.iter().all(|(k, _)| k != &old_key),
        "the old key waits silently: {:?}",
        plan.hold
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == held),
        "the holder still claims its own path: {:?}",
        plan.push
    );
    assert!(
        !has_op(&plan, "rename"),
        "the copy moves nothing aside: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_twice_failed_reconcile_with_a_reported_adoption_waits_for_its_tomb() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let edited = b"---\ntitle: Locked\n---\nHeld.\nMore.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\nMore.\n";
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
    let (mut local, bytes) = view(vec![(
        path,
        scene,
        IdentOf::Unparseable {
            ident: Some(Ident::parse("s1scene1").expect("an id")),
        },
    )]);
    local.complete = false;
    local.adopted.push(AdoptedFile {
        path: path.to_owned(),
        id: "s1scene1".to_owned(),
        before: B3::of(edited),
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
        "no tomb goes on an incomplete scan: {:?}",
        plan.push
    );
    assert!(
        plan.push.iter().all(|p| p.key != new_key),
        "the new key claims nothing on an incomplete scan: {:?}",
        plan.push
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &new_key && *h == Hold::Unplaced),
        "the new key waits for its tomb: {:?}",
        plan.hold
    );
    assert!(
        !has_op(&plan, "rename"),
        "nothing renames on an incomplete scan: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_reported_adoption_of_a_duplicated_id_waits() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let other = b"---\nid: s1scene1\n---\nOther.\n";
    let path = "manuscript/locked/locked.md";
    let held = "manuscript/a.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (mut local, bytes) = view(vec![
        (
            path,
            scene,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            held,
            other,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
    ]);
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
        "the old key waits: {:?}",
        plan.push
    );
    assert!(
        plan.hold.iter().all(|(k, _)| k != &old_key),
        "the old key waits silently: {:?}",
        plan.hold
    );
}

#[test]
fn strip_adopted_id_removes_every_insertion_form() {
    let id = Ident::parse("s1scene1").expect("an id");
    assert_eq!(
        strip_adopted_id(
            "manuscript/a.md",
            b"---\nid: s1scene1\ntitle: T\n---\nBody\n",
            &id
        ),
        vec![b"---\ntitle: T\n---\nBody\n".to_vec()]
    );
    assert_eq!(
        strip_adopted_id(
            "manuscript/a.md",
            b"---\r\nid: s1scene1\r\ntitle: T\r\n---\r\nBody\n",
            &id
        ),
        vec![b"---\r\ntitle: T\r\n---\r\nBody\n".to_vec()]
    );
    assert_eq!(
        strip_adopted_id(
            "manuscript/a.md",
            b"\xEF\xBB\xBF---\nid: s1scene1\n---\nBody\n",
            &id
        ),
        vec![
            b"\xEF\xBB\xBFBody\n".to_vec(),
            b"\xEF\xBB\xBF---\n---\nBody\n".to_vec()
        ]
    );
    assert_eq!(
        strip_adopted_id(
            "manuscript/ch1/_folder.yaml",
            b"id: s1scene1\norder: []\n",
            &id
        ),
        vec![b"order: []\n".to_vec()]
    );
}

#[test]
fn strip_adopted_id_refuses_anything_else() {
    let id = Ident::parse("s1scene1").expect("an id");
    assert!(strip_adopted_id("manuscript/a.md", b"---\ntitle: T\n---\nBody\n", &id).is_empty());
    assert!(
        strip_adopted_id(
            "manuscript/a.md",
            b"---\nid: s9other9\ntitle: T\n---\nBody\n",
            &id
        )
        .is_empty()
    );
    assert!(
        strip_adopted_id(
            "manuscript/a.md",
            b"---\ntitle: T\nid: s1scene1\n---\nBody\n",
            &id
        )
        .is_empty()
    );
    assert!(strip_adopted_id("manuscript/a.md", b"---\nid: s1scene1\nBody\n", &id).is_empty());
    assert!(
        strip_adopted_id(
            "manuscript/ch1/_folder.yaml",
            b"order: []\nid: s1scene1\n",
            &id
        )
        .is_empty()
    );
    assert!(
        strip_adopted_id(
            "manuscript/a.md",
            b"---\n\"id\": s1scene1\n---\nBody\n",
            &id
        )
        .is_empty()
    );
}

#[test]
fn strip_adopted_id_yields_both_forms_when_ambiguous() {
    let id = Ident::parse("s1scene1").expect("an id");
    assert_eq!(
        strip_adopted_id("manuscript/a.md", b"---\nid: s1scene1\n---\nBody\n", &id),
        vec![b"Body\n".to_vec(), b"---\n---\nBody\n".to_vec()]
    );
}

#[test]
fn a_new_file_write_is_recorded_and_adopts_after_a_reload() {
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
    assert!(has_op(&plan, "write"), "a new file is written");
    assert_eq!(plan.applying.len(), 1, "a new file records its write");
    assert!(!plan.applying[0].1.place, "a receive is not a placement");
    let mut reloaded = state;
    reloaded
        .applying
        .insert(key.clone(), plan.applying[0].1.clone());
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        content,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let plan = run(&reloaded, &local, &remote, &ctx(), &bytes);
    assert_eq!(plan.adopt.len(), 1, "the reload adopts its entry");
}
