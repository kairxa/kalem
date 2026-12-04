use super::*;

#[test]
fn live_same_same_is_idle() {
    let vault = vault();
    let content = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, content, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        content,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            remote_file("manuscript/a.md", "1", 1, None, content, Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut remote_same = remote;
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let slot = remote_same.objects.get_mut(&key).expect("the test key");
    let RemoteObject::File { version, meta, .. } = slot else {
        panic!("the test object is a file");
    };
    *version = Version::new("1".to_owned());
    meta.stamp = stamp(1);
    let plan = run(&state, &local, &remote_same, &ctx(), &bytes);
    assert!(plan.push.is_empty(), "idle pushes nothing");
    assert!(plan.apply.ops.is_empty(), "idle applies nothing");
    assert!(plan.adopt.is_empty(), "idle adopts nothing");
}

#[test]
fn live_touched_same_pushes_an_edit() {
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
    assert_eq!(plan.push.len(), 1, "one edit push");
    assert!(has_push(&plan, PushReason::Edit));
    assert!(matches!(plan.push[0].cond, Cond::IfMatch(_)));
}

#[test]
fn live_gone_same_vanishes_after_two_scans() {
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
    let (local, bytes) = view(vec![]);
    let same = RemoteView {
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
    let plan = run(&state, &local, &same, &ctx(), &bytes);
    assert!(plan.push.is_empty(), "one scan never vanishes");
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(key.clone());
    ctx.vanish_seen.insert(key.clone(), 0);
    ctx.scan_index = 1;
    let plan = run(&state, &local, &same, &ctx, &bytes);
    assert_eq!(plan.push.len(), 1, "the second scan tombs");
    assert!(has_push(&plan, PushReason::Delete));
    assert!(plan.push[0].blake3.is_none(), "a vanish is a tomb");
}

#[test]
fn live_same_newer_file_applies() {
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
        "manuscript/a.md",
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
    assert!(has_op(&plan, "write"), "theirs is written");
    assert_eq!(plan.adopt.len(), 1, "theirs is adopted");
    assert!(plan.push.is_empty(), "same never pushes");
}

#[test]
fn live_same_newer_tomb_removes() {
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
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(has_op(&plan, "remove"), "the tomb removes");
    assert_eq!(plan.adopt.len(), 1, "the tomb is adopted");
}

#[test]
fn live_touched_newer_tomb_pushes_ours_and_held_loses_after_a_copy() {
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
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(has_push(&plan, PushReason::Clash), "an edit beats a tomb");
    let mut ctx = ctx();
    ctx.repeating.insert("manuscript/a.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert_copy(&plan, crate::local::CopyOrigin::LocalPreserved, ours);
    assert!(has_op(&plan, "remove"), "held removes");
    assert!(plan.push.is_empty(), "held pushes nothing");
}

#[test]
fn live_gone_newer_file_writes_and_newer_tomb_adopts() {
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
    assert!(has_op(&plan, "write"), "an edit beats our vanish");
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert_eq!(plan.adopt.len(), 1, "a tomb over a vanish adopts");
    assert!(plan.apply.ops.is_empty(), "nothing to remove");
}

#[test]
fn tomb_or_none_with_a_new_file_pushes_a_create() {
    let vault = vault();
    let content = b"---\nid: newscene\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/n.md",
        &IdentOf::Id(Ident::parse("newscene").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/n.md",
        content,
        IdentOf::Id(Ident::parse("newscene").expect("an id")),
    )]);
    let remote = RemoteView::empty();
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(has_push(&plan, PushReason::Create));
    assert!(matches!(plan.push[0].cond, Cond::IfNoneMatchAny));
    let state = state_with(vec![(
        key.clone(),
        tomb_entry("manuscript/n.md", "1", 1, Some("newscene")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key,
            remote_tomb("manuscript/n.md", "1", 1, stamp(1), Some("newscene")),
        )]),
        complete: false,
    };
    let mut remote = remote;
    let key = vault.key_of(
        "manuscript/n.md",
        &IdentOf::Id(Ident::parse("newscene").expect("an id")),
    );
    let slot = remote.objects.get_mut(&key).expect("the test key");
    let RemoteObject::Tomb { version, meta } = slot else {
        panic!("the test object is a tomb");
    };
    *version = Version::new("1".to_owned());
    meta.stamp = stamp(1);
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(has_push(&plan, PushReason::Create));
    assert!(matches!(plan.push[0].cond, Cond::IfMatch(_)));
}

#[test]
fn a_create_pushes_at_its_disk_spelling_on_a_case_sensitive_disk() {
    let vault = vault();
    let keep = b"---\nid: keepscene\n---\nkeep\n";
    let ours = b"---\nid: newscene\n---\nours\n";
    let holder = vault.key_of(
        "manuscript/ch1/keep.md",
        &IdentOf::Id(Ident::parse("keepscene").expect("an id")),
    );
    let new_key = vault.key_of(
        "manuscript/CH1/new.md",
        &IdentOf::Id(Ident::parse("newscene").expect("an id")),
    );
    let state = state_with(vec![(
        holder.clone(),
        live_entry("manuscript/ch1/keep.md", "1", 1, keep, Some("keepscene")),
    )]);
    let (local, bytes) = view(vec![
        (
            "manuscript/ch1/keep.md",
            keep,
            IdentOf::Id(Ident::parse("keepscene").expect("an id")),
        ),
        (
            "manuscript/CH1/new.md",
            ours,
            IdentOf::Id(Ident::parse("newscene").expect("an id")),
        ),
    ]);
    assert!(!local.case_insensitive, "a case-sensitive disk");
    let remote = RemoteView {
        objects: BTreeMap::from([(holder, same("1"))]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.apply.ops.iter().all(|op| !matches!(op,
            ApplyOp::Rename { from, .. } if from == "manuscript/CH1/new.md")),
        "no move-first rename: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().any(|p| p.key == new_key
            && p.reason == PushReason::Create
            && p.path == "manuscript/CH1/new.md"),
        "the create goes at the disk spelling: {:?}",
        plan.push
    );
    assert!(
        plan.hold.iter().all(|(k, _)| k != &new_key),
        "no hold on the create: {:?}",
        plan.hold
    );
}

#[test]
fn a_create_sends_the_layout_spelling_on_a_case_insensitive_disk() {
    let vault = vault();
    let keep = b"---\nid: keepscene\n---\nkeep\n";
    let ours = b"---\nid: newscene\n---\nours\n";
    let holder = vault.key_of(
        "manuscript/ch1/keep.md",
        &IdentOf::Id(Ident::parse("keepscene").expect("an id")),
    );
    let new_key = vault.key_of(
        "manuscript/CH1/new.md",
        &IdentOf::Id(Ident::parse("newscene").expect("an id")),
    );
    let state = state_with(vec![(
        holder.clone(),
        live_entry("manuscript/ch1/keep.md", "1", 1, keep, Some("keepscene")),
    )]);
    let (mut local, bytes) = view(vec![
        (
            "manuscript/ch1/keep.md",
            keep,
            IdentOf::Id(Ident::parse("keepscene").expect("an id")),
        ),
        (
            "manuscript/CH1/new.md",
            ours,
            IdentOf::Id(Ident::parse("newscene").expect("an id")),
        ),
    ]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(holder, same("1"))]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.apply.ops.iter().all(|op| !matches!(op,
            ApplyOp::Rename { from, .. } if from == "manuscript/CH1/new.md")),
        "no local rename: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().any(|p| p.key == new_key
            && p.reason == PushReason::Create
            && p.path == "manuscript/ch1/new.md"),
        "the create sends the layout spelling: {:?}",
        plan.push
    );
}

#[test]
fn an_edit_pushes_at_its_disk_spelling_on_a_case_sensitive_disk() {
    let vault = vault();
    let content = b"---\nid: s1scene1\n---\nbody\n";
    let key = vault.key_of(
        "manuscript/ch1/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch1/a.md", "1", 1, content, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/CH1/a.md",
        content,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    assert!(!local.case_insensitive, "a case-sensitive disk");
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), same("1"))]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push.iter().any(|p| p.key == key
            && p.reason == PushReason::Edit
            && p.path == "manuscript/CH1/a.md"),
        "the edit goes at the disk spelling: {:?}",
        plan.push
    );
    assert!(
        plan.apply.ops.is_empty(),
        "no rename-back at once: {:?}",
        plan.apply.ops
    );
}

#[test]
fn an_edit_sends_the_layout_spelling_on_a_case_insensitive_disk() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let edited = b"---\nid: s1scene1\n---\nbody plus\n";
    let key = vault.key_of(
        "manuscript/ch1/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch1/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![(
        "manuscript/CH1/a.md",
        edited,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), same("1"))]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push.iter().any(|p| p.key == key
            && p.reason == PushReason::Edit
            && p.path == "manuscript/ch1/a.md"),
        "the edit sends the layout spelling: {:?}",
        plan.push
    );
    assert!(
        plan.apply.ops.is_empty(),
        "no local rename: {:?}",
        plan.apply.ops
    );
}

#[test]
fn an_external_rewrite_holds_its_tomb_and_its_claim() {
    let vault = vault();
    let synced = b"---\nid: simid01\n---\nbody\n";
    let rewritten = b"---\nid: simid02\n---\nbody\n";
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
        objects: BTreeMap::from([(old_key.clone(), same("1"))]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    ctx.origins
        .insert("manuscript/ch1/scene1.md".to_owned(), SchedOrigin::Other);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.iter().all(|p| p.key != old_key),
        "no tomb goes for the rewritten key: {:?}",
        plan.push
    );
    assert!(
        plan.push.iter().all(|p| p.key != new_key),
        "the rewritten file is held, not claimed: {:?}",
        plan.push
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &old_key && *h == Hold::Unparseable),
        "the old key holds as unparseable: {:?}",
        plan.hold
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &new_key && *h == Hold::Unparseable),
        "the new key holds as unparseable: {:?}",
        plan.hold
    );
}

#[test]
fn an_unknown_rewrite_holds_its_tomb_and_its_claim() {
    let vault = vault();
    let synced = b"---\nid: simid01\n---\nbody\n";
    let rewritten = b"---\nid: simid02\n---\nbody\n";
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
        objects: BTreeMap::from([(old_key.clone(), same("1"))]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.iter().all(|p| p.key != old_key),
        "no tomb goes for the rewritten key: {:?}",
        plan.push
    );
    assert!(
        plan.push.iter().all(|p| p.key != new_key),
        "the rewritten file is held, not claimed: {:?}",
        plan.push
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &old_key && *h == Hold::Unparseable),
        "the old key holds as unparseable: {:?}",
        plan.hold
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &new_key && *h == Hold::Unparseable),
        "the new key holds as unparseable: {:?}",
        plan.hold
    );
}

#[test]
fn a_kalem_rewrite_tombs_and_claims() {
    let vault = vault();
    let synced = b"---\nid: simid01\n---\nbody\n";
    let rewritten = b"---\nid: simid02\n---\nbody\n";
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
        objects: BTreeMap::from([(old_key.clone(), same("1"))]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    ctx.origins
        .insert("manuscript/ch1/scene1.md".to_owned(), SchedOrigin::Kalem);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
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
fn a_kalem_join_moves_to_the_synced_path() {
    let vault = vault();
    let synced = b"---\nid: simid01\n---\nbody\n";
    let rewritten = b"---\nid: simid02\n---\nbody\n";
    let theirs = b"---\nid: simid02\n---\ntheirs\n";
    let new_key = vault.key_of(
        "manuscript/ch1/scene1.md",
        &IdentOf::Id(Ident::parse("simid02").expect("an id")),
    );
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
        objects: BTreeMap::from([
            (old_key.clone(), same("1")),
            (
                new_key.clone(),
                remote_file(
                    "manuscript/ch1/scene2.md",
                    "1",
                    1,
                    None,
                    theirs,
                    Some("simid02"),
                ),
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    ctx.origins
        .insert("manuscript/ch1/scene1.md".to_owned(), SchedOrigin::Kalem);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Rename { from, to, .. }
                if from == "manuscript/ch1/scene1.md" && to == "manuscript/ch1/scene2.md")),
        "ours moves to the synced path: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Copy { original, .. } if original == "manuscript/ch1/scene1.md")),
        "a copy keeps our bytes: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &new_key),
        "the joined scene adopts: {:?}",
        plan.adopt
    );
}

#[test]
fn a_broken_holder_joins_a_live_remote_instead_of_creating() {
    let vault = vault();
    let ours = b"---\nid: k7f3q2xd\nbroken: [\n---\nbody\n";
    let theirs = b"---\nid: k7f3q2xd\n---\ntheirs\n";
    let broken = || IdentOf::Unparseable {
        ident: Ident::parse("k7f3q2xd"),
    };
    let key = vault.key_of("x.md", &broken());
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![("manuscript/broken.md", ours, broken())]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/broken.md",
                "2",
                2,
                None,
                theirs,
                Some("k7f3q2xd"),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !plan.push.iter().any(|p| p.key == key),
        "no create into a live object the view already holds"
    );
    assert!(has_op(&plan, "copy"), "ours is copied");
    assert!(has_op(&plan, "write"), "theirs is written");
    assert!(plan.adopt.iter().any(|(k, _)| k == &key), "the key joins");
}

#[test]
fn an_unreadable_holder_waits_to_join_a_live_remote() {
    let vault = vault();
    let key = vault.key_of(
        "wherever.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (mut local, mut bytes) = view(vec![(
        "manuscript/moved.md",
        b"---\nid: s1scene1\n---\nours\n",
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local
        .files
        .get_mut("manuscript/moved.md")
        .expect("the test file")
        .blake3 = None;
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
        "an unreadable holder applies nothing"
    );
    assert!(
        !plan.adopt.iter().any(|(k, _)| k == &key),
        "no adopt past bytes never held"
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
fn landed_create_without_entry_adopts_by_exact_stamp_with_no_copy() {
    let path = "research/note.md";
    let content = b"Opaque text with no ident";
    let key = vault().key_of(path, &IdentOf::NoId);
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(path, content, IdentOf::NoId)]);
    let mut ctx = ctx();
    ctx.opaque_seen.insert(path.to_owned());
    ctx.resend = Some(Resend {
        stamp: stamp(7),
        blake3: Some(B3::of(content)),
        sha256: [7; 32],
        size: 10,
        parts: 1,
    });

    for (remote_stamp, ours) in [(stamp(7), true), (stamp(8), false), (other_stamp(7), false)] {
        let mut object = remote_file(path, "2", 7, None, content, None);
        let RemoteObject::File { meta, .. } = &mut object else {
            unreachable!()
        };
        meta.stamp = remote_stamp;
        let remote = RemoteView {
            objects: BTreeMap::from([(key.clone(), object)]),
            complete: true,
        };
        let plan = run(&state, &local, &remote, &ctx, &bytes);
        assert_eq!(has_op(&plan, "copy"), !ours);
        if ours {
            assert!(plan.apply.ops.is_empty());
            assert!(plan.push.is_empty());
            assert!(plan.adopt.iter().any(|(adopted, _)| adopted == &key));
        }
    }
}

#[test]
fn tomb_resend_never_fast_forwards_and_adopts_only_on_exact_stamp() {
    let path = "research/note.md";
    let content = b"The writer recreated this file locally";
    let key = vault().key_of(path, &IdentOf::NoId);
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(path, content, IdentOf::NoId)]);
    let mut ctx = ctx();
    ctx.resend = Some(Resend {
        stamp: stamp(7),
        blake3: None,
        sha256: [7; 32],
        size: 10,
        parts: 1,
    });

    assert_eq!(
        clash::plan_clash(
            &Some(stamp(7)),
            &B3::of(b"Built on the tomb"),
            &B3::of(content),
            &ctx.resend,
            false,
        ),
        clash::Clash::KeepOurs
    );

    for (remote_stamp, ours) in [(stamp(7), true), (stamp(8), false), (other_stamp(7), false)] {
        let mut object = remote_tomb(path, "2", 7, stamp(1), None);
        let RemoteObject::Tomb { meta, .. } = &mut object else {
            unreachable!()
        };
        meta.stamp = remote_stamp;
        let remote = RemoteView {
            objects: BTreeMap::from([(key.clone(), object)]),
            complete: true,
        };
        let plan = run(&state, &local, &remote, &ctx, &bytes);
        assert_eq!(
            plan.adopt
                .iter()
                .any(|(adopted, entry)| adopted == &key && entry.base == Base::Tomb)
                && plan.push.is_empty()
                && plan.apply.ops.is_empty(),
            ours
        );
    }
}
