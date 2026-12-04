use super::*;

#[test]
fn six_tombs_trip_the_guard_and_apply_nothing() {
    let vault = vault();
    let mut entries = Vec::new();
    let mut files = Vec::new();
    let mut objects = BTreeMap::new();
    let mut keys = Vec::new();
    for n in 0..6 {
        let ident = format!("b{n}scene{n}");
        let path = format!("manuscript/{n}.md");
        let content = format!("---\nid: {ident}\n---\nbody {n}\n").into_bytes();
        let key = vault.key_of(&path, &IdentOf::Id(Ident::parse(&ident).expect("an id")));
        keys.push((key.clone(), path.clone(), content.clone(), ident.clone()));
    }
    let leaked: Vec<(Key, String, Vec<u8>, String)> = keys;
    for (key, path, content, ident) in &leaked {
        entries.push((key.clone(), live_entry(path, "1", 1, content, Some(ident))));
        files.push((
            path.clone(),
            content.clone(),
            Ident::parse(ident).expect("an id"),
        ));
        objects.insert(
            key.clone(),
            remote_tomb(path, "2", 2, stamp(1), Some(ident)),
        );
    }
    let state = state_with(entries);
    let mut local_files = BTreeMap::new();
    let mut local_bytes = BTreeMap::new();
    for (path, content, ident) in files {
        local_files.insert(
            path.clone(),
            LocalEntry {
                size: content.len() as u64,
                blake3: Some(B3::of(&content)),
                ident: IdentOf::Id(ident),
            },
        );
        local_bytes.insert(path, content);
    }
    let local = LocalView {
        files: local_files,
        stashes: BTreeMap::new(),
        project_id: None,
        complete: true,
        case_insensitive: false,
        adopted: Vec::new(),
    };
    let remote = RemoteView {
        objects,
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &local_bytes);
    assert!(
        matches!(plan.ask, Some(Ask::BulkDelete { n }) if n == 6),
        "six trips"
    );
    assert!(plan.apply.ops.is_empty(), "a trip applies nothing");
    assert!(plan.push.is_empty(), "a trip pushes nothing");
    assert!(
        matches!(plan.pause, Some(Pause::BulkDelete { .. })),
        "a trip pauses"
    );
}

#[test]
fn ident_less_renames_never_trip_the_bulk_guard() {
    let vault = vault();
    let mut ctx = ctx();
    ctx.scan_index = 1;
    let contents: Vec<Vec<u8>> = (0..6).map(|i| format!("plain {i}").into_bytes()).collect();
    let new_paths: Vec<String> = (0..6).map(|i| format!("research/b{i}.bin")).collect();
    let mut entries = Vec::new();
    let mut objects = BTreeMap::new();
    let mut old_keys = Vec::new();
    for (i, content) in contents.iter().enumerate() {
        let old_path = format!("research/a{i}.bin");
        let old_key = vault.key_of(&old_path, &IdentOf::Out);
        let new_key = vault.key_of(&new_paths[i], &IdentOf::Out);
        for (key, path) in [(&old_key, &old_path), (&new_key, &new_paths[i])] {
            entries.push((key.clone(), live_entry(path, "1", 1, content, None)));
            objects.insert(
                key.clone(),
                RemoteObject::File {
                    version: Version::new("1".to_owned()),
                    meta: FileMeta {
                        path: path.clone(),
                        stamp: stamp(1),
                        base: None,
                        size: content.len() as u64,
                        blake3: B3::of(content),
                        deflate: false,
                        blob: None,
                        ident: None,
                        rule: 1,
                    },
                    content: content.clone(),
                },
            );
        }
        ctx.vanish_candidates.insert(old_key.clone());
        ctx.vanish_seen.insert(old_key.clone(), 0);
        old_keys.push(old_key);
    }
    let state = state_with(entries);
    let (local, bytes) = view(
        new_paths
            .iter()
            .zip(&contents)
            .map(|(p, c)| (p.as_str(), c.as_slice(), IdentOf::Out))
            .collect(),
    );
    let remote = RemoteView {
        objects,
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.ask.is_none(),
        "six confirmed renames are moves, not deletes"
    );
    assert_eq!(
        plan.push
            .iter()
            .filter(|p| old_keys.contains(&p.key) && p.reason == PushReason::Delete)
            .count(),
        6,
        "each old key's vanish still goes"
    );
}

#[test]
fn six_ident_less_renames_do_not_trip_the_guard() {
    let vault = vault();
    let mut entries = Vec::new();
    let mut objects = BTreeMap::new();
    let mut local_files = BTreeMap::new();
    let mut local_bytes = BTreeMap::new();
    let mut ctx = ctx();
    ctx.scan_index = 1;
    for n in 0..6 {
        let content = format!("plain bytes {n}").into_bytes();
        let old_path = format!("research/a{n}.bin");
        let new_path = format!("research/b{n}.bin");
        let old_key = vault.key_of(&old_path, &IdentOf::Out);
        let new_key = vault.key_of(&new_path, &IdentOf::Out);
        entries.push((
            old_key.clone(),
            live_entry(&old_path, "1", 1, &content, None),
        ));
        entries.push((
            new_key.clone(),
            live_entry(&new_path, "1", 2, &content, None),
        ));
        objects.insert(
            old_key.clone(),
            remote_file(&old_path, "1", 1, None, &content, None),
        );
        objects.insert(
            new_key,
            remote_file(&new_path, "1", 2, None, &content, None),
        );
        local_files.insert(
            new_path.clone(),
            LocalEntry {
                size: content.len() as u64,
                blake3: Some(B3::of(&content)),
                ident: IdentOf::Out,
            },
        );
        local_bytes.insert(new_path, content);
        ctx.vanish_candidates.insert(old_key.clone());
        ctx.vanish_seen.insert(old_key, 0);
    }
    let state = state_with(entries);
    let local = LocalView {
        files: local_files,
        stashes: BTreeMap::new(),
        project_id: None,
        complete: true,
        case_insensitive: false,
        adopted: Vec::new(),
    };
    let remote = RemoteView {
        objects,
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx, &local_bytes);
    assert!(plan.ask.is_none(), "six renames are not a bulk delete");
    assert_eq!(
        plan.push
            .iter()
            .filter(|p| p.reason == PushReason::Delete)
            .count(),
        6,
        "each old key vanishes"
    );
}

#[test]
fn six_tombs_under_a_respelled_folder_trip_the_guard() {
    let vault = vault();
    let mut entries = Vec::new();
    let mut objects = BTreeMap::new();
    let mut local_files = BTreeMap::new();
    let mut local_bytes = BTreeMap::new();
    for n in 0..6 {
        let ident = format!("b{n}scene{n}");
        let path = format!("manuscript/ch1/{n}.md");
        let disk = format!("manuscript/Ch1/{n}.md");
        let content = format!("---\nid: {ident}\n---\nbody {n}\n").into_bytes();
        let key = vault.key_of(&path, &IdentOf::Id(Ident::parse(&ident).expect("an id")));
        entries.push((
            key.clone(),
            live_entry(&path, "1", 1, &content, Some(&ident)),
        ));
        objects.insert(key, remote_tomb(&path, "2", 2, stamp(1), Some(&ident)));
        local_files.insert(
            disk.clone(),
            LocalEntry {
                size: content.len() as u64,
                blake3: Some(B3::of(&content)),
                ident: IdentOf::Id(Ident::parse(&ident).expect("an id")),
            },
        );
        local_bytes.insert(disk, content);
    }
    let state = state_with(entries);
    let local = LocalView {
        files: local_files,
        stashes: BTreeMap::new(),
        project_id: None,
        complete: true,
        case_insensitive: true,
        adopted: Vec::new(),
    };
    let remote = RemoteView {
        objects,
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &local_bytes);
    assert!(
        matches!(plan.ask, Some(Ask::BulkDelete { n }) if n == 6),
        "six deletes trip under any folder spelling"
    );
    assert!(plan.apply.ops.is_empty(), "a trip applies nothing");
}

#[test]
fn bulk_approved_keys_proceed() {
    let vault = vault();
    let mut entries = Vec::new();
    let mut keys = Vec::new();
    for n in 0..51 {
        let id = format!("b{n:07}");
        let path = format!("manuscript/{id}.md");
        let key = vault.key_of(&path, &IdentOf::Id(Ident::parse(&id).expect("an id")));
        entries.push((
            key.clone(),
            live_entry(&path, "1", 1, b"---\nid: x\n---\nb\n", Some(&id)),
        ));
        keys.push(key);
    }
    assert_eq!(keys.len(), 51, "fifty-one vanishes");
    let state = state_with(entries);
    let local = LocalView {
        files: BTreeMap::new(),
        stashes: BTreeMap::new(),
        project_id: None,
        complete: true,
        case_insensitive: false,
        adopted: Vec::new(),
    };
    let remote = RemoteView {
        objects: keys.iter().map(|key| (key.clone(), same("1"))).collect(),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates = keys.iter().cloned().collect();
    let bytes = BTreeMap::new();
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert_eq!(plan.push.len(), 0, "the trip pushes nothing");
    assert!(
        matches!(plan.ask, Some(Ask::BulkDelete { n: 51 })),
        "fifty-one trips"
    );
    assert!(
        matches!(plan.pause, Some(Pause::BulkDelete { .. })),
        "the trip pauses"
    );
    let mut approved = ctx.clone();
    approved.bulk_approved = keys.iter().cloned().collect();
    let plan = run(&state, &local, &remote, &approved, &bytes);
    assert!(plan.ask.is_none(), "approval asks nothing");
    assert!(plan.pause.is_none(), "approval pauses nothing");
    assert_eq!(plan.push.len(), 51, "every vanish proceeds");
    assert!(
        plan.push.iter().all(|p| p.reason == PushReason::Delete),
        "all pushes are vanishes"
    );
}

#[test]
fn six_writer_edits_at_iid_keys_trip_no_guard() {
    let vault = vault();
    let mut entries = Vec::new();
    let mut files = Vec::new();
    let mut objects = BTreeMap::new();
    let mut texts = Vec::new();
    for i in 0..6 {
        let ident = format!("s{i}scene{i}");
        let path = format!("manuscript/a{i}.md");
        let base = format!("---\nid: {ident}\n---\nbody {i}\n").into_bytes();
        let theirs = format!("---\nid: {ident}\n---\ntheirs {i}\n").into_bytes();
        let key = vault.key_of(&path, &IdentOf::Id(Ident::parse(&ident).expect("an id")));
        entries.push((key.clone(), live_entry(&path, "1", 1, &base, Some(&ident))));
        texts.push((path.clone(), base, theirs, ident, key));
    }
    for (path, base, theirs, ident, key) in &texts {
        files.push((
            path.as_str(),
            base.as_slice(),
            IdentOf::Id(Ident::parse(ident).expect("an id")),
        ));
        objects.insert(
            key.clone(),
            remote_file(path, "2", 2, Some(stamp(1)), theirs, Some(ident)),
        );
    }
    let state = state_with(entries);
    let (local, bytes) = view(files);
    let remote = RemoteView {
        objects,
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.ask.is_none(), "routine edits ask nothing");
    assert!(
        plan.apply
            .ops
            .iter()
            .filter(|op| matches!(op, ApplyOp::Write { .. }))
            .count()
            == 6,
        "all six edits land"
    );
}

#[test]
fn oid_replaces_count_only_without_a_base() {
    let vault = vault();
    let mut entries = Vec::new();
    let mut files = Vec::new();
    let mut objects = BTreeMap::new();
    let mut texts = Vec::new();
    for i in 0..6 {
        let path = format!("research/n{i}.bin");
        let base = format!("plain bytes {i}").into_bytes();
        let theirs = format!("new plain bytes {i}").into_bytes();
        let key = vault.key_of(&path, &IdentOf::NoId);
        entries.push((key.clone(), live_entry(&path, "1", 1, &base, None)));
        texts.push((path, base, theirs, key));
    }
    for (path, base, theirs, key) in &texts {
        files.push((path.as_str(), base.as_slice(), IdentOf::NoId));
        objects.insert(key.clone(), remote_file(path, "2", 2, None, theirs, None));
    }
    let state = state_with(entries);
    let (local, bytes) = view(files);
    let remote = RemoteView {
        objects,
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        matches!(plan.ask, Some(Ask::BulkDelete { n: 6 })),
        "baseless replaces trip the guard"
    );
    let mut objects = BTreeMap::new();
    for (path, _, theirs, key) in &texts {
        objects.insert(
            key.clone(),
            remote_file(path, "2", 2, Some(stamp(1)), theirs, None),
        );
    }
    let remote = RemoteView {
        objects,
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.ask.is_none(), "based edits ask nothing");
    assert!(
        plan.apply
            .ops
            .iter()
            .filter(|op| matches!(op, ApplyOp::Write { .. }))
            .count()
            == 6,
        "all six edits land"
    );
}

#[test]
fn clash_pushes_take_the_view_spelling_and_a_size() {
    let vault = vault();
    let ours = b"---\nid: s1scene1\n---\nours\n";
    let theirs = b"---\nid: s1scene1\n---\ntheirs\n";
    let key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        tomb_entry("manuscript/ch1/a.md", "1", 1, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![(
        "manuscript/CH1/a.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/ch1/a.md",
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
    let clash = plan
        .push
        .iter()
        .find(|p| p.key == key && p.reason == PushReason::Clash)
        .expect("a clash push");
    assert_eq!(
        clash.path, "manuscript/ch1/a.md",
        "the view's folder spelling"
    );
    assert!(clash.size.is_some(), "a clash push carries a size");
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch1/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![(
        "manuscript/CH1/a.md",
        ours,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    local.case_insensitive = true;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(
                "manuscript/ch1/a.md",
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
    let clash = plan
        .push
        .iter()
        .find(|p| p.key == key && p.reason == PushReason::Clash)
        .expect("a clash push");
    assert_eq!(
        clash.path, "manuscript/ch1/a.md",
        "the view's folder spelling"
    );
    assert!(clash.size.is_some(), "a clash push carries a size");
}
