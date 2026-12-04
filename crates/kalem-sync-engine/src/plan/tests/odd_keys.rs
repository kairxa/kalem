use super::*;

#[test]
fn a_first_sync_answer_never_renames_onto_a_batch_download() {
    let vault = vault();
    let down = b"---\nid: s3scene3\n---\ndown\n";
    let moved = b"---\nid: s5scene5\n---\nmoved\n";
    let down_key = vault.key_of(
        "manuscript/ch2/moved3.md",
        &IdentOf::Id(Ident::parse("s3scene3").expect("an id")),
    );
    let key = vault.key_of(
        "manuscript/ch2/moved3.md",
        &IdentOf::Id(Ident::parse("s5scene5").expect("an id")),
    );
    let (local, bytes) = view(vec![(
        "manuscript/ch1/scene5.md",
        moved,
        IdentOf::Id(Ident::parse("s5scene5").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                down_key.clone(),
                remote_file(
                    "manuscript/ch2/moved3.md",
                    "1",
                    1,
                    None,
                    down,
                    Some("s3scene3"),
                ),
            ),
            (
                key.clone(),
                remote_file(
                    "manuscript/ch2/moved3.md",
                    "2",
                    2,
                    None,
                    moved,
                    Some("s5scene5"),
                ),
            ),
        ]),
        complete: true,
    };
    for answer in [FirstSyncAnswer::UseSynced, FirstSyncAnswer::UseThis] {
        let ctx = PlanCtx {
            first_sync: true,
            first_answer: Some(answer),
            ..PlanCtx::default()
        };
        let plan = run(&state_with(vec![]), &local, &remote, &ctx, &bytes);
        let landing = plan
            .apply
            .ops
            .iter()
            .filter(|op| match op {
                ApplyOp::Rename { to, .. } => to == "manuscript/ch2/moved3.md",
                ApplyOp::Write { path, expect, .. } => {
                    path == "manuscript/ch2/moved3.md" && matches!(expect, Expect::Absent)
                }
                _ => false,
            })
            .count();
        assert_eq!(landing, 1, "{answer:?}: one key lands at the path");
        assert!(
            plan.hold
                .iter()
                .any(|(k, h)| k == &key && *h == Hold::Unplaced),
            "{answer:?}: the answer's rename waits on the download"
        );
    }
}

#[test]
fn a_remote_edit_racing_an_adoption_wins_the_name() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let edited = b"---\ntitle: Locked\n---\nHeld, edited.\n";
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
            remote_file(path, "2", 2, Some(stamp(1)), edited, None),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push.iter().all(|p| p.key != old_key),
        "the old key never tombs behind a newer version: {:?}",
        plan.push
    );
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == new_key && p.reason == PushReason::Create && p.path == placed),
        "the adopted file dodges to a free name: {:?}",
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
fn a_write_parked_new_key_freezes_its_old_key() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1scene1\ntitle: Locked\n---\nHeld.\n";
    let path = "manuscript/locked/locked.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let new_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let mut state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    state.parked.insert(
        (new_key.clone(), crate::model::Lane::Writes),
        crate::state::Park {
            status: 413,
            max: Some(10),
            app: "1.0.0".to_owned(),
        },
    );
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
        plan.hold
            .iter()
            .any(|(k, h)| k == &old_key && *h == Hold::Frozen),
        "the old key freezes behind the parked new key: {:?}",
        plan.hold
    );
    assert!(
        plan.push.iter().all(|p| p.key != old_key),
        "no tomb goes while the new key is parked: {:?}",
        plan.push
    );
}

#[test]
fn a_report_at_another_path_names_nothing() {
    let vault = vault();
    let opaque = b"---\ntitle: Locked\n---\nHeld.\n";
    let scene = b"---\nid: s1hand11\ntitle: Locked\n---\nHeld.\nMore.\n";
    let other = b"---\nid: s1other1\n---\nOther.\n";
    let q_before = b"---\n---\nOther.\n";
    let path = "manuscript/locked/locked.md";
    let q = "manuscript/other/q.md";
    let old_key = vault.key_of(path, &IdentOf::NoId);
    let state = state_with(vec![(
        old_key.clone(),
        live_entry(path, "1", 1, opaque, None),
    )]);
    let (mut local, bytes) = view(vec![
        (
            path,
            scene,
            IdentOf::Id(Ident::parse("s1hand11").expect("an id")),
        ),
        (
            q,
            other,
            IdentOf::Id(Ident::parse("s1other1").expect("an id")),
        ),
    ]);
    local.adopted.push(AdoptedFile {
        path: q.to_owned(),
        id: "s1other1".to_owned(),
        before: B3::of(q_before),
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
        "a report at another path tombs nothing: {:?}",
        plan.push
    );
    assert!(
        plan.hold.iter().all(|(k, _)| k != &old_key),
        "the old key waits silently: {:?}",
        plan.hold
    );
}

#[test]
fn no_designed_push_is_dropped_at_send_time() {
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
    assert!(!plan.push.is_empty(), "the test designs a push");
    assert!(
        plan.push.iter().any(|p| p.blake3.is_some()),
        "the test designs a live push"
    );
    for push in &plan.push {
        let found = local
            .files
            .get(&push.path)
            .or_else(|| local.files.get("manuscript/a.md"));
        assert!(found.is_some(), "the pushed file is still there");
        let content = bytes
            .get(&push.path)
            .or_else(|| bytes.get("manuscript/a.md"));
        assert!(
            crate::plan::send_check(
                &push.path,
                content.map(Vec::as_slice),
                push.ident.as_ref(),
                &config()
            ),
            "every designed push passes its send check"
        );
        if let Some(wanted) = push.blake3 {
            assert_eq!(
                found.and_then(|e| e.blake3),
                Some(wanted),
                "the pair still differs"
            );
        }
    }
}

#[test]
fn every_batch_prefix_holds_one_file_per_ident() {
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
            key,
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
    assert!(!plan.apply.ops.is_empty(), "the test designs a batch");
    let start = BTreeMap::from([("manuscript/a.md".to_owned(), Ident::parse("s1scene1"))]);
    let writes = BTreeMap::from([("manuscript/b.md".to_owned(), Ident::parse("s1scene1"))]);
    assert!(
        crate::plan::batch::prefixes_hold_one_ident(&plan.apply.ops, &start, &writes),
        "no prefix doubles an ident"
    );
}

#[test]
fn a_writer_move_beats_a_placement_only_remote_move() {
    let vault = vault();
    let first = Ident::parse("a1scene1").expect("an id");
    let second = Ident::parse("b1scene1").expect("an id");
    let first_key = vault.key_of("x.md", &IdentOf::Id(first.clone()));
    let second_key = vault.key_of("x.md", &IdentOf::Id(second.clone()));
    let (winner_ident, loser_ident) = if first_key < second_key {
        ("a1scene1", "b1scene1")
    } else {
        ("b1scene1", "a1scene1")
    };
    let winner_content = format!("---\nid: {winner_ident}\n---\nwinner\n").into_bytes();
    let loser_base = format!("---\nid: {loser_ident}\n---\nloser\n").into_bytes();
    let winner_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse(winner_ident).expect("an id")),
    );
    let loser_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse(loser_ident).expect("an id")),
    );
    assert!(winner_key < loser_key, "the test fixes the key order");
    let state = state_with(vec![
        (
            winner_key.clone(),
            live_entry(
                "manuscript/Scene.md",
                "1",
                1,
                &winner_content,
                Some(winner_ident),
            ),
        ),
        (
            loser_key.clone(),
            live_entry(
                "manuscript/scene.md",
                "1",
                1,
                &loser_base,
                Some(loser_ident),
            ),
        ),
    ]);
    let (local, bytes) = view(vec![
        (
            "manuscript/Scene.md",
            &winner_content,
            IdentOf::Id(Ident::parse(winner_ident).expect("an id")),
        ),
        (
            "manuscript/writer.md",
            &loser_base,
            IdentOf::Id(Ident::parse(loser_ident).expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                winner_key,
                remote_file(
                    "manuscript/Scene.md",
                    "1",
                    1,
                    None,
                    &winner_content,
                    Some(winner_ident),
                ),
            ),
            (
                loser_key.clone(),
                remote_file(
                    "manuscript/scene-2.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    &loser_base,
                    Some(loser_ident),
                ),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.push
            .iter()
            .any(|p| p.key == loser_key && p.path.contains("writer")),
        "the writer's move beats a placement, got {:?}",
        plan.push
            .iter()
            .map(|p| (&p.key, &p.path))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_create_over_a_known_tomb_matches_the_tomb() {
    let vault = vault();
    let key = vault.key_of("research/n.bin", &IdentOf::Out);
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![("research/n.bin", b"plain bytes", IdentOf::Out)]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("research/n.bin", "2", 2, other_stamp(1), None),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    let push = plan
        .push
        .iter()
        .find(|p| p.key == key)
        .expect("the file is created");
    assert_eq!(push.reason, PushReason::Create);
    assert!(
        matches!(&push.cond, Cond::IfMatch(v) if *v == Version::new("2".to_owned())),
        "the create names the tomb, never If-None-Match into a 412"
    );
}

#[test]
fn a_create_over_an_adopted_tomb_matches_the_tomb() {
    let vault = vault();
    let revived = b"---\nid: s1scene1\n---\nrevived\n";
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
        revived,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), same("2"))]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    let push = plan
        .push
        .iter()
        .find(|p| p.key == key)
        .expect("the revived file is created over the tomb");
    assert_eq!(push.reason, PushReason::Create);
    assert!(
        matches!(&push.cond, Cond::IfMatch(v) if *v == Version::new("2".to_owned())),
        "the create names the tomb: {:?}",
        push.cond
    );
}

#[test]
fn a_write_onto_a_fold_a_local_file_holds_waits() {
    let vault = vault();
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "manuscript/b.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![("manuscript/B.md", b"loose\n", IdentOf::NoId)]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file("manuscript/b.md", "1", 1, None, theirs, Some("s1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    let fold = crate::crypto::unicode::fold_path("manuscript/b.md");
    assert!(
        !plan
            .apply
            .ops
            .iter()
            .any(|op| matches!(op, ApplyOp::Write { path, .. }
            if crate::crypto::unicode::fold_path(path) == fold)),
        "no write makes a local case twin"
    );
    assert!(
        plan.adopt.iter().all(|(k, _)| k != &key),
        "no adopt while its write waits"
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &key && *h == Hold::Unplaced),
        "the key waits as Unplaced"
    );
}

#[test]
fn a_create_on_an_entry_held_fold_waits_when_the_view_is_stale() {
    let vault = vault();
    let holder = b"---\nid: holder01\n---\nbody\n";
    let maker = b"---\nid: maker02\n---\nbody\n";
    let holder_key = vault.key_of(
        "manuscript/ch1/scene3.md",
        &IdentOf::Id(Ident::parse("holder01").expect("an id")),
    );
    let maker_key = vault.key_of(
        "manuscript/ch1/scene3.md",
        &IdentOf::Id(Ident::parse("maker02").expect("an id")),
    );
    let state = state_with(vec![(
        holder_key.clone(),
        live_entry("manuscript/ch1/scene3.md", "1", 1, holder, Some("holder01")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/ch1/scene3.md",
        maker,
        IdentOf::Id(Ident::parse("maker02").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::new(),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.origins
        .insert("manuscript/ch1/scene3.md".to_owned(), SchedOrigin::Kalem);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.iter().all(|p| p.key != maker_key),
        "the claim waits instead of going direct or dodging: {:?}",
        plan.push.iter().map(|p| &p.path).collect::<Vec<_>>()
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &maker_key && *h == Hold::Unplaced),
        "the wait is labelled Unplaced: {:?}",
        plan.hold
    );
    assert!(
        !plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, .. } if from == "manuscript/ch1/scene3.md"
        )),
        "no dodge rename diverts the flow: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_first_sync_dodge_never_takes_a_vault_fold() {
    let vault = vault();
    let ours = b"plain ours\n";
    let holder = b"---\nid: holder01\n---\nholder\n";
    let other = b"plain other\n";
    let our_key = vault.key_of("manuscript/a.md", &IdentOf::NoId);
    let holder_key = vault.key_of(
        "manuscript/h.md",
        &IdentOf::Id(Ident::parse("holder01").expect("an id")),
    );
    let other_key = vault.key_of("manuscript/a-2.md", &IdentOf::NoId);
    let tomb_key = vault.key_of(
        "manuscript/a-3.md",
        &IdentOf::Id(Ident::parse("gone0001").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![
        ("manuscript/a.md", ours, IdentOf::NoId),
        (
            "manuscript/h.md",
            holder,
            IdentOf::Id(Ident::parse("holder01").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                holder_key.clone(),
                remote_file("manuscript/a.md", "7", 7, None, holder, Some("holder01")),
            ),
            (
                other_key.clone(),
                remote_file("manuscript/a-2.md", "5", 5, None, other, None),
            ),
            (
                tomb_key.clone(),
                remote_tomb(
                    "manuscript/a-3.md",
                    "6",
                    6,
                    other_stamp(1),
                    Some("gone0001"),
                ),
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    let dodge = plan.apply.ops.iter().find_map(|op| match op {
        ApplyOp::Rename { from, to, .. } if from == "manuscript/a.md" => Some(to.clone()),
        _ => None,
    });
    assert_eq!(
        dodge.as_deref(),
        Some("manuscript/a-4.md"),
        "ours dodges past every vault fold: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push
            .iter()
            .all(|p| p.key != other_key && p.key != tomb_key),
        "no claim takes the vault's keys: {:?}",
        plan.push
            .iter()
            .map(|p| (&p.path, &p.cond))
            .collect::<Vec<_>>()
    );
    let _ = our_key;
}

#[test]
fn a_rename_from_a_no_entry_path_records_only_its_own_key() {
    let vault = vault();
    let stashed = b"---\nid: stash001\n---\nstashed\n";
    let other = b"---\nid: other001\n---\nother\n";
    let stash_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("stash001").expect("an id")),
    );
    let other_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("other001").expect("an id")),
    );
    let state = state_with(vec![(
        stash_key.clone(),
        live_entry("manuscript/a.md", "1", 1, stashed, Some("stash001")),
    )]);
    let (mut local, bytes) = view(vec![]);
    local.stashes.insert(stash_key.clone(), B3::of(stashed));
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                stash_key.clone(),
                remote_file(
                    "manuscript/b.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    stashed,
                    Some("stash001"),
                ),
            ),
            (
                other_key.clone(),
                remote_file("manuscript/a.md", "3", 3, None, other, Some("other001")),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    let stash = format!(".kalem/kept/stash/{}", stash_key.id());
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, .. } if *from == stash
        )),
        "the stash goes back: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.applying
            .iter()
            .all(|(k, record)| k != &other_key
                || record.states.iter().all(|(path, _)| *path != stash)),
        "the unstash records nothing under the other key: {:?}",
        plan.applying
    );
}
