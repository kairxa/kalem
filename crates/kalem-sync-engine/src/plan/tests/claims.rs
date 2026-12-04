use super::*;

#[test]
fn sender_order_sends_vacaters_first_and_waits_behind_a_held_member() {
    let vault = vault();
    let k1 = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let k2 = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    let (small, big) = if k1 < k2 { (k1, k2) } else { (k2, k1) };
    let push = |key: &Key, path: &str, tomb: bool| Push {
        key: key.clone(),
        reason: if tomb {
            PushReason::Delete
        } else {
            PushReason::Edit
        },
        cond: Cond::IfMatch(Version::new("1".to_owned())),
        path: path.to_owned(),
        blake3: if tomb { None } else { Some(B3::of(b"x")) },
        size: if tomb { None } else { Some(1) },
        ident: None,
        base: None,
    };
    let at = |ordered: &[Push], key: &Key| ordered.iter().position(|p| &p.key == key);
    let state = state_with(vec![(
        big.clone(),
        live_entry("manuscript/a.md", "1", 1, b"x", None),
    )]);
    let (ordered, _) = crate::plan::sender::order(
        vec![
            push(&small, "manuscript/a.md", false),
            push(&big, "manuscript/a.md", true),
        ],
        &state,
        &BTreeMap::new(),
        &BTreeSet::new(),
    );
    let tomb = at(&ordered, &big).expect("the tomb is sent");
    assert!(
        at(&ordered, &small).is_none_or(|claim| tomb < claim),
        "the tomb vacates first"
    );
    let state = state_with(vec![
        (
            big.clone(),
            live_entry("manuscript/a.md", "1", 1, b"x", None),
        ),
        (
            small.clone(),
            live_entry("manuscript/b.md", "1", 1, b"x", None),
        ),
    ]);
    let (ordered, _) = crate::plan::sender::order(
        vec![
            push(&small, "manuscript/a.md", false),
            push(&big, "manuscript/c.md", false),
        ],
        &state,
        &BTreeMap::new(),
        &BTreeSet::new(),
    );
    let vacate = at(&ordered, &big).expect("the vacater is sent");
    assert!(
        at(&ordered, &small).is_none_or(|claim| vacate < claim),
        "the vacater goes first, whatever the keys"
    );
    let blocked = BTreeMap::from([(small.clone(), Hold::Repeating)]);
    let (ordered, waiting) = crate::plan::sender::order(
        vec![push(&big, "manuscript/b.md", false)],
        &state,
        &blocked,
        &BTreeSet::new(),
    );
    assert!(
        at(&ordered, &big).is_none(),
        "no claim onto a held member's live fold"
    );
    assert!(
        waiting
            .iter()
            .any(|(p, h)| p.key == big && *h == Hold::Repeating)
    );
}

#[test]
fn a_create_on_a_taken_name_renames_ours_first() {
    let vault = vault();
    let theirs = b"---\nid: t1scene1\n---\ntheirs\n";
    let ours = b"---\nid: o1scene1\n---\nours\n";
    let their_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("t1scene1").expect("an id")),
    );
    let our_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("o1scene1").expect("an id")),
    );
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![(
        "manuscript/b.md",
        ours,
        IdentOf::Id(Ident::parse("o1scene1").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            their_key,
            remote_file("manuscript/b.md", "1", 1, None, theirs, Some("t1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    let taken = crate::crypto::unicode::fold_path("manuscript/b.md");
    let renamed_to = plan.apply.ops.iter().find_map(|op| match op {
        ApplyOp::Rename { from, to, .. } if from == "manuscript/b.md" => Some(to.clone()),
        _ => None,
    });
    let renamed_to = renamed_to.expect("ours is renamed to a free name first");
    assert_ne!(crate::crypto::unicode::fold_path(&renamed_to), taken);
    assert!(
        plan.push
            .iter()
            .filter(|p| p.key == our_key)
            .all(|p| crate::crypto::unicode::fold_path(&p.path) != taken),
        "no claim on a taken name"
    );
}

#[test]
fn an_oid_claim_on_a_taken_name_renames_and_rekeys() {
    let vault = vault();
    let other_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("t1scene1").expect("an id")),
    );
    let other = b"---\nid: t1scene1\n---\ntheirs\n";
    let ours = b"plain bytes";
    let state = state_with(vec![]);
    let (local, bytes) = view(vec![("manuscript/b.md", ours, IdentOf::Out)]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            other_key.clone(),
            remote_file("manuscript/b.md", "1", 1, None, other, Some("t1scene1")),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    let rename = plan
        .apply
        .ops
        .iter()
        .find_map(|op| match op {
            ApplyOp::Rename { from, to, .. } if from == "manuscript/b.md" => Some(to.clone()),
            _ => None,
        })
        .expect("ours is renamed first");
    assert_ne!(
        crate::crypto::unicode::fold_path(&rename),
        crate::crypto::unicode::fold_path("manuscript/b.md")
    );
    let free_key = vault.key_of(&rename, &IdentOf::Out);
    let push = plan
        .push
        .iter()
        .find(|p| p.key == free_key)
        .expect("the claim follows the rename");
    assert_eq!(push.path, rename, "the claim goes at the free name");
}

#[test]
fn a_claim_behind_a_blob_too_big_for_the_max_waits() {
    let vault = vault();
    let held = b"---\nid: taken01\n---\nheld\n";
    let mut big = b"---\nid: taken01\n---\n".to_vec();
    big.extend(std::iter::repeat_n(b'x', 200));
    big.push(b'\n');
    let ours = b"---\nid: newscene\n---\nnew\n";
    let holder = vault.key_of(
        "manuscript/ch1/scene4.md",
        &IdentOf::Id(Ident::parse("taken01").expect("an id")),
    );
    let newcomer = vault.key_of(
        "manuscript/ch1/scene4.md",
        &IdentOf::Id(Ident::parse("newscene").expect("an id")),
    );
    let mut state = state_with(vec![
        (
            holder.clone(),
            live_entry("manuscript/ch1/scene4.md", "1", 1, held, Some("taken01")),
        ),
        (
            newcomer.clone(),
            live_entry("manuscript/ch1/scene2.md", "1", 1, ours, Some("newscene")),
        ),
    ]);
    let bid = crate::crypto::ids::bid(&vault.blob, &big);
    let bkey = Key::parse(&format!("b/{bid}")).expect("a blob key");
    state.parked.insert(
        (bkey, crate::model::Lane::Writes),
        crate::state::Park {
            status: 413,
            max: Some(150),
            app: "1.0.0".to_owned(),
        },
    );
    let (local, bytes) = view(vec![
        (
            "manuscript/ch1/scene2.md",
            &big,
            IdentOf::Id(Ident::parse("taken01").expect("an id")),
        ),
        (
            "manuscript/ch1/scene4.md",
            ours,
            IdentOf::Id(Ident::parse("newscene").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(holder.clone(), same("1")), (newcomer.clone(), same("1"))]),
        complete: true,
    };
    let cfg = Config::new(1, "1.0.0".to_owned(), scope, line, 100, Some(150));
    let plan = plan(&state, &local, &remote, &vault, &cfg, &ctx(), &bytes);
    assert!(
        plan.push.iter().all(|p| p.key != holder),
        "the too-big vacate waits"
    );
    assert!(
        plan.push.iter().all(|p| p.key != newcomer),
        "the newcomer claim waits: {:?}",
        plan.push
    );
    assert!(
        plan.apply.ops.iter().all(|op| !matches!(op,
            ApplyOp::Rename { from, .. } if from == "manuscript/ch1/scene4.md")),
        "ours is not renamed: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &newcomer && *h == Hold::Frozen),
        "the newcomer holds frozen: {:?}",
        plan.hold
    );
    assert!(
        plan.notices
            .iter()
            .any(|n| n.key == Some(holder.clone()) && n.text == "its blob is parked until it fits"),
        "the park's notice stands: {:?}",
        plan.notices
    );
}

#[test]
fn a_claim_behind_a_blob_parked_vacate_waits_under_the_park() {
    let vault = vault();
    let held = b"---\nid: taken01\n---\nheld\n";
    let mut big = b"---\nid: taken01\n---\n".to_vec();
    big.extend(std::iter::repeat_n(b'x', 200));
    big.push(b'\n');
    let ours = b"---\nid: newscene\n---\nnew\n";
    let holder = vault.key_of(
        "manuscript/ch1/scene4.md",
        &IdentOf::Id(Ident::parse("taken01").expect("an id")),
    );
    let newcomer = vault.key_of(
        "manuscript/ch1/scene4.md",
        &IdentOf::Id(Ident::parse("newscene").expect("an id")),
    );
    let mut state = state_with(vec![
        (
            holder.clone(),
            live_entry("manuscript/ch1/scene4.md", "1", 1, held, Some("taken01")),
        ),
        (
            newcomer.clone(),
            live_entry("manuscript/ch1/scene2.md", "1", 1, ours, Some("newscene")),
        ),
    ]);
    let bid = crate::crypto::ids::bid(&vault.blob, &big);
    let bkey = Key::parse(&format!("b/{bid}")).expect("a blob key");
    state.parked.insert(
        (bkey, crate::model::Lane::Writes),
        crate::state::Park {
            status: 413,
            max: Some(100),
            app: "1.0.0".to_owned(),
        },
    );
    let (local, bytes) = view(vec![
        (
            "manuscript/ch1/scene2.md",
            &big,
            IdentOf::Id(Ident::parse("taken01").expect("an id")),
        ),
        (
            "manuscript/ch1/scene4.md",
            ours,
            IdentOf::Id(Ident::parse("newscene").expect("an id")),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([(holder.clone(), same("1")), (newcomer.clone(), same("1"))]),
        complete: true,
    };
    let cfg = Config::new(1, "1.0.0".to_owned(), scope, line, 100, None);
    let plan = plan(&state, &local, &remote, &vault, &cfg, &ctx(), &bytes);
    assert!(
        plan.push.iter().all(|p| p.key != holder),
        "the blob-parked vacate waits"
    );
    assert!(
        plan.push.iter().all(|p| p.key != newcomer),
        "the newcomer claim waits: {:?}",
        plan.push
    );
    assert!(
        plan.apply.ops.iter().all(|op| !matches!(op,
            ApplyOp::Rename { from, .. } if from == "manuscript/ch1/scene4.md")),
        "ours is not renamed: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &newcomer && *h == Hold::Frozen),
        "the newcomer holds frozen: {:?}",
        plan.hold
    );
    assert!(
        plan.notices
            .iter()
            .any(|n| n.key == Some(holder.clone()) && n.text == "its blob is parked until it fits"),
        "the park's notice stands: {:?}",
        plan.notices
    );
}

#[test]
fn a_d0_claim_on_a_taken_name_renames_ours_first() {
    let vault = vault();
    let taken = b"---\nid: taken01\n---\ntaken\n";
    let ours = b"---\nid: newscene\n---\nours\n";
    let holder = vault.key_of(
        "manuscript/ch1/n.md",
        &IdentOf::Id(Ident::parse("taken01").expect("an id")),
    );
    let state = state_with(vec![(
        holder.clone(),
        live_entry("manuscript/ch1/n.md", "1", 1, taken, Some("taken01")),
    )]);
    let (mut local, bytes) = view(vec![(
        "manuscript/CH1/n.md",
        ours,
        IdentOf::Id(Ident::parse("newscene").expect("an id")),
    )]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(holder.clone(), same("1"))]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Rename { from, to, .. }
                if from == "manuscript/CH1/n.md" && to == "manuscript/ch1/n-2.md")),
        "ours is renamed first"
    );
    assert!(
        plan.push
            .iter()
            .all(|p| crate::crypto::unicode::fold_path(&p.path)
                != crate::crypto::unicode::fold_path("manuscript/ch1/n.md")),
        "no push takes the taken fold"
    );
    let taken = b"id: taken02\n";
    let ours = b"id: newfold2\n";
    let holder = vault.key_of(
        "manuscript/ch1/_folder.yaml",
        &IdentOf::Id(Ident::parse("taken02").expect("an id")),
    );
    let state = state_with(vec![(
        holder.clone(),
        live_entry(
            "manuscript/ch1/_folder.yaml",
            "1",
            1,
            taken,
            Some("taken02"),
        ),
    )]);
    let (mut local, bytes) = view(vec![(
        "manuscript/CH1/_folder.yaml",
        ours,
        IdentOf::Id(Ident::parse("newfold2").expect("an id")),
    )]);
    local.case_insensitive = true;
    let taken_open = RemoteObject::File {
        version: Version::new("1".to_owned()),
        meta: FileMeta {
            path: "manuscript/ch1/_folder.yaml".to_owned(),
            stamp: stamp(1),
            base: None,
            size: taken.len() as u64,
            blake3: B3::of(taken),
            deflate: false,
            blob: None,
            ident: Ident::parse("taken02"),
            rule: 1,
        },
        content: taken.to_vec(),
    };
    let remote = RemoteView {
        objects: BTreeMap::from([(holder, taken_open)]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.push.is_empty(), "a folder claim merges, never goes");
    assert_copy(&plan, crate::local::CopyOrigin::LocalPreserved, ours);
    assert!(has_op(&plan, "write"), "theirs is written over ours");
}

#[test]
fn a_renamed_claim_carries_its_new_keys_condition() {
    let vault = vault();
    let twin = b"---\nid: s1scene1\n---\ntwin\n";
    let twin_key = vault.key_of(
        "research/B.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        twin_key.clone(),
        live_entry("research/B.md", "1", 1, twin, Some("s1scene1")),
    )]);
    let loose = b"plain bytes without an id";
    let old_key = vault.key_of("research/b.md", &IdentOf::NoId);
    let (local, bytes) = view(vec![("research/b.md", loose, IdentOf::NoId)]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                twin_key,
                remote_file("research/B.md", "1", 1, None, twin, Some("s1scene1")),
            ),
            (
                old_key.clone(),
                remote_tomb("research/b.md", "9", 9, stamp(1), None),
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.opaque_seen.insert("research/b.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert_eq!(plan.push.len(), 1, "one renamed claim goes");
    let claim = &plan.push[0];
    assert_eq!(claim.reason, PushReason::Create, "the claim is a create");
    assert_ne!(claim.key, old_key, "the claim left its taken fold");
    assert_eq!(
        claim.cond,
        Cond::IfNoneMatchAny,
        "the new key holds nothing, so the claim carries no match"
    );
}

#[test]
fn a_repair_rename_to_a_merge_path_is_not_a_placement() {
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
    let winner_moved = "manuscript/old/_folder.yaml";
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
    let loose = b"plain bytes without an id";
    let (local, bytes) = view(vec![
        (
            winner_moved,
            &winner_bytes,
            IdentOf::Id(Ident::parse(winner_ident).expect("an id")),
        ),
        (loser_path, loose, IdentOf::NoId),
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
    let record = plan
        .applying
        .iter()
        .find(|(k, _)| k == &loser_key)
        .expect("the repair is recorded");
    assert!(!record.1.place, "a repair is received bytes, not a place");
    assert_eq!(
        record.1.version,
        Version::new("2".to_owned()),
        "the record carries the received version"
    );
}

#[test]
fn a_renamed_create_plans_without_an_applying_record() {
    let vault = vault();
    let twin = b"---\nid: s1scene1\n---\ntwin\n";
    let twin_key = vault.key_of(
        "research/B.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        twin_key.clone(),
        live_entry("research/B.md", "1", 1, twin, Some("s1scene1")),
    )]);
    let loose = b"plain bytes without an id";
    let (local, bytes) = view(vec![("research/b.md", loose, IdentOf::NoId)]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                twin_key,
                remote_file("research/B.md", "1", 1, None, twin, Some("s1scene1")),
            ),
            (
                vault.key_of("research/b.md", &IdentOf::NoId),
                remote_tomb("research/b.md", "9", 9, stamp(1), None),
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.opaque_seen.insert("research/b.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    let claim = plan
        .push
        .iter()
        .find(|p| p.reason == PushReason::Create)
        .expect("the renamed claim goes");
    assert!(
        plan.applying.iter().all(|(k, _)| k != &claim.key),
        "a create records no version it does not have"
    );
}

#[test]
fn a_squatter_on_a_live_entry_path_dodges_and_claims() {
    let vault = vault();
    let synced = b"---\nid: simid00\n---\nbody\n";
    let squatter = b"---\nid: simid03\n---\nold!\n";
    assert_eq!(synced.len(), squatter.len(), "same size by design");
    let updated = b"---\nid: simid00\n---\nnew body\n";
    let old_key = vault.key_of(
        "manuscript/ch2/moved3.md",
        &IdentOf::Id(Ident::parse("simid00").expect("an id")),
    );
    let new_key = vault.key_of(
        "manuscript/ch2/moved3.md",
        &IdentOf::Id(Ident::parse("simid03").expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry("manuscript/ch2/moved3.md", "6", 6, synced, Some("simid00")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/ch2/moved3.md",
        squatter,
        IdentOf::Id(Ident::parse("simid03").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            old_key.clone(),
            remote_file(
                "manuscript/ch2/moved3.md",
                "24",
                24,
                None,
                updated,
                Some("simid00"),
            ),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.origins
        .insert("manuscript/ch2/moved3.md".to_owned(), SchedOrigin::Other);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        !plan
            .hold
            .iter()
            .any(|(k, h)| k == &new_key && *h == Hold::Unparseable),
        "the squatter is claimed, not held: {:?}",
        plan.hold
    );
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
        [(
            "manuscript/ch2/moved3.md".to_owned(),
            "manuscript/ch2/moved3-2.md".to_owned()
        )],
        "the squatter dodges to a free name: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push
            .iter()
            .any(|push| { push.key == new_key && push.path == "manuscript/ch2/moved3-2.md" }),
        "the squatter claims its free name: {:?}",
        plan.push
    );
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Write { path, .. } if path == "manuscript/ch2/moved3.md")),
        "the held key's download lands: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &old_key),
        "the held key adopts the download"
    );
    let rename_at = plan.apply.ops.iter().position(|op| {
        matches!(op,
        ApplyOp::Rename { from, .. } if from == "manuscript/ch2/moved3.md")
    });
    let write_at = plan.apply.ops.iter().position(|op| {
        matches!(op,
        ApplyOp::Write { path, .. } if path == "manuscript/ch2/moved3.md")
    });
    assert!(
        matches!((rename_at, write_at), (Some(r), Some(w)) if r < w),
        "the dodge vacates before the download lands: {:?}",
        plan.apply.ops
    );
}

#[test]
fn a_reuse_rename_takes_its_remove_s_place() {
    let vault = vault();
    let bytes_of = b"---\nid: simid00\n---\nbody\n";
    let gone = vault.key_of(
        "manuscript/ch1/scene0.md",
        &IdentOf::Id(Ident::parse("simid00").expect("an id")),
    );
    let txt = vault.key_of("templates/scene0.txt", &IdentOf::Out);
    let state = state_with(vec![(
        gone.clone(),
        live_entry(
            "manuscript/ch1/scene0.md",
            "2",
            2,
            bytes_of,
            Some("simid00"),
        ),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/ch1/scene0.md",
        bytes_of,
        IdentOf::Id(Ident::parse("simid00").expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                gone.clone(),
                remote_tomb(
                    "manuscript/ch1/scene0.md",
                    "14",
                    14,
                    stamp(2),
                    Some("simid00"),
                ),
            ),
            (
                txt.clone(),
                remote_file("templates/scene0.txt", "12", 12, None, bytes_of, None),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Rename { from, to, .. }
                if from == "manuscript/ch1/scene0.md" && to == "templates/scene0.txt")),
        "the equal bytes are reused by a rename: {:?}",
        plan.apply.ops
    );
    assert!(
        !plan.apply.ops.iter().any(|op| matches!(op,
            ApplyOp::Remove { path, .. } if path == "manuscript/ch1/scene0.md")),
        "the rename takes the removed file's place, with no remove behind it: {:?}",
        plan.apply.ops
    );
    assert_eq!(
        stale_by_construction(&plan, &local),
        None,
        "every op finds what it expects"
    );
    let donor = plan.applying.iter().find(|(key, _)| key == &gone).unwrap();
    assert_eq!(
        donor.1.states,
        [
            (
                "manuscript/ch1/scene0.md".to_owned(),
                Some(B3::of(bytes_of))
            ),
            ("manuscript/ch1/scene0.md".to_owned(), None),
        ],
        "the reuse removes the donor's file at the source"
    );
    for key in [&gone, &txt] {
        assert!(
            plan.adopt.iter().any(|(k, _)| k == key),
            "both keys adopt: {:?}",
            plan.adopt
        );
        assert!(
            plan.applying.iter().any(|(k, _)| k == key),
            "both adopts wait for the rename: {:?}",
            plan.applying
        );
    }
}

#[test]
fn a_claim_waits_behind_a_failed_parked_vacate() {
    let vault = vault();
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let theirs = b"---\nid: s1scene1\n---\nbody edited elsewhere\n";
    let fresh = b"---\nid: n1newone\n---\nnew\n";
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let new_key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("n1newone").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![
        (
            "manuscript/b.md",
            base,
            IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
        ),
        (
            "manuscript/a.md",
            fresh,
            IdentOf::Id(Ident::parse("n1newone").expect("an id")),
        ),
    ]);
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
        plan.push.iter().any(|p| p.key == key),
        "the move pushes: {:?}",
        plan.push
            .iter()
            .map(|p| (&p.path, p.reason))
            .collect::<Vec<_>>()
    );
    let mut ctx = ctx();
    ctx.apply_failed_cooldown
        .insert("manuscript/b.md".to_owned());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.iter().all(|p| p.key != key),
        "the parked key sends nothing"
    );
    assert!(
        plan.push.iter().all(|p| p.key != new_key),
        "the claim waits behind the parked key: {:?}",
        plan.push
            .iter()
            .map(|p| (&p.path, p.reason))
            .collect::<Vec<_>>()
    );
    assert!(
        plan.hold.iter().all(|(k, _)| k != &key),
        "the park stays silent: {:?}",
        plan.hold
    );
}

#[test]
fn a_pending_claim_reuses_its_dodge_until_a_rival_holds_it() {
    let vault = vault();
    let wanted = "manuscript/ch1/n.md";
    let id = Ident::parse("newscene").expect("claimant id");
    let ident = IdentOf::Id(id.clone());
    let key = vault.key_of(wanted, &ident);
    let body = b"---\nid: newscene\n---\nwriter words\n";
    let holder = vault.key_of(
        wanted,
        &IdentOf::Id(Ident::parse("taken01").expect("holder id")),
    );
    let rival = vault.key_of(
        wanted,
        &IdentOf::Id(Ident::parse("rival001").expect("rival id")),
    );
    let state = state_with(vec![]);
    let object = |path: &str| LayoutObject {
        path: path.to_owned(),
        ident: None,
        children: vec![],
    };
    let plan_claim = |disk_path: &str, competing: bool| {
        let (local, bytes) = view(vec![(disk_path, body, ident.clone())]);
        let mut pushes = vec![Push {
            key: key.clone(),
            reason: PushReason::Create,
            cond: Cond::IfNoneMatchAny,
            path: wanted.to_owned(),
            blake3: Some(B3::of(body)),
            size: Some(body.len() as u64),
            ident: Some(id.clone()),
            base: None,
        }];
        let mut layout = BTreeMap::from([(holder.clone(), object(wanted))]);
        if competing {
            layout.insert(rival.clone(), object("manuscript/ch1/n-2.md"));
        }
        let remote = RemoteView {
            objects: BTreeMap::new(),
            complete: true,
        };
        let placed = layout::layout(&layout);
        let mut renames = Vec::new();
        plan_claim_renames(
            &mut pushes,
            &mut renames,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut BTreeMap::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &BTreeSet::new(),
            &state,
            &local,
            &remote,
            &vault,
            &ctx(),
            &bytes,
            &layout,
            &placed,
            &scope::holders(&local, &state, &vault),
            &BTreeMap::new(),
        );
        assert_eq!(pushes.len(), 1);
        (
            pushes.pop().expect("pending claim"),
            renames
                .into_iter()
                .map(|(keys, from, to, hash)| (keys.planner, from, to, hash))
                .collect::<Vec<_>>(),
        )
    };

    let (first, moves) = plan_claim(wanted, false);
    assert_eq!(first.path, "manuscript/ch1/n-2.md");
    assert_eq!(
        moves,
        vec![(
            key.clone(),
            wanted.to_owned(),
            first.path.clone(),
            B3::of(body)
        )]
    );
    for _ in 0..2 {
        let (retried, moves) = plan_claim(&first.path, false);
        assert_eq!(retried, first);
        assert!(moves.is_empty());
    }
    let (dodged, moves) = plan_claim(&first.path, true);
    assert_eq!(dodged.path, "manuscript/ch1/n-3.md");
    assert_eq!(
        moves,
        vec![(key.clone(), first.path, dodged.path.clone(), B3::of(body))]
    );
    let (retried, moves) = plan_claim(&dodged.path, true);
    assert_eq!(retried, dodged);
    assert!(moves.is_empty());
}

#[test]
fn l35_a_claim_dodge_records_only_its_rename_at_the_fetched_version() {
    let vault = vault();
    let wanted = "manuscript/ch1/n.md";
    let old = "manuscript/ch1/old.md";
    let id = Ident::parse("newscene").unwrap();
    let ident = IdentOf::Id(id.clone());
    let key = vault.key_of(wanted, &ident);
    let holder = vault.key_of(wanted, &IdentOf::NoId);
    let body = b"---\nid: newscene\n---\nwriter words\n";
    let state = state_with(vec![(
        key.clone(),
        live_entry(old, "1", 1, body, Some("newscene")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(old, "2", 2, Some(stamp(1)), body, Some("newscene")),
        )]),
        complete: true,
    };
    let mut pushes = vec![Push {
        key: key.clone(),
        reason: PushReason::Edit,
        cond: Cond::IfMatch(Version::new("2".to_owned())),
        path: wanted.to_owned(),
        blake3: Some(B3::of(body)),
        size: Some(body.len() as u64),
        ident: Some(id),
        base: Some(stamp(2)),
    }];
    let layout = BTreeMap::from([(
        holder,
        LayoutObject {
            path: wanted.to_owned(),
            ident: None,
            children: vec![],
        },
    )]);
    let placed = layout::layout(&layout);
    let (local, bytes) = view(vec![(wanted, body, ident)]);
    let mut renames = Vec::new();
    plan_claim_renames(
        &mut pushes,
        &mut renames,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut BTreeMap::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &BTreeSet::new(),
        &state,
        &local,
        &remote,
        &vault,
        &ctx(),
        &bytes,
        &layout,
        &placed,
        &scope::holders(&local, &state, &vault),
        &BTreeMap::new(),
    );
    let [(keys, from, to, expect)] = renames.as_slice() else {
        panic!("the claimant dodges exactly once");
    };
    assert_eq!(pushes[0].path, *to);
    let (receipts, linked) = crate::plan::applying::plan_applying(
        &state,
        &local,
        &remote,
        &[ApplyOp::Rename {
            from: from.clone(),
            to: to.clone(),
            expect: *expect,
        }],
        &[crate::plan::types::OpOwners::File(keys.clone())],
        &placed,
        &[],
        &pushes,
    );
    assert!(linked.is_empty());
    let [(owner, receipt)] = receipts.as_slice() else {
        panic!("the owned rename supplies one receipt");
    };
    assert_eq!(owner, &key);
    assert!(!receipt.place);
    assert_eq!(receipt.version.as_str(), "2");
    assert_eq!(
        receipt.states,
        [(from.clone(), Some(*expect)), (to.clone(), Some(*expect))]
    );
}
