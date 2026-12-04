use super::*;

#[test]
fn a_line_ending_flip_loses_to_a_newer_tomb() {
    let lf = b"---\nid: s1scene1\n---\nbody\n".to_vec();
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    let mut ran = 0;
    for (base, ours) in [(&lf, &crlf), (&crlf, &lf)] {
        let vault = vault();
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
        assert!(plan.push.is_empty(), "a flip pushes nothing");
        assert!(has_op(&plan, "remove"), "a flip removes its file");
        assert!(
            plan.apply.ops.iter().any(|op| matches!(
                op,
                ApplyOp::Remove { path, expect, .. }
                    if path == "manuscript/a.md" && *expect == B3::of(ours)
            )),
            "the remove expects the local hash: {:?}",
            plan.apply.ops
        );
        assert_eq!(plan.adopt.len(), 1, "a flip adopts the tomb");
        assert!(!has_op(&plan, "copy"), "a flip copies nothing");
        assert!(plan.notices.is_empty(), "a flip raises no notice");
        ran += 1;
    }
    assert_eq!(ran, 2, "both directions ran");
}

#[test]
fn a_line_ending_flip_with_more_changes_still_beats_a_tomb() {
    let vault = vault();
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let tomb = || RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let base = b"---\r\nid: s1scene1\r\n---\r\none\ntwo\n".to_vec();
    let uniform = b"---\nid: s1scene1\n---\none\ntwo\n".to_vec();
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, &base, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        &uniform,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let plan = run(&state, &local, &tomb(), &ctx(), &bytes);
    assert!(
        has_push(&plan, PushReason::Clash),
        "made uniform still pushes"
    );
    let lf = b"---\nid: s1scene1\n---\nbody\n".to_vec();
    let flipped_edited = b"---\r\nid: s1scene1\r\n---\r\nbody plus\r\n".to_vec();
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, &lf, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        &flipped_edited,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let plan = run(&state, &local, &tomb(), &ctx(), &bytes);
    assert!(
        has_push(&plan, PushReason::Clash),
        "a flip plus an edit still pushes"
    );
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, &lf, Some("s1scene1")),
    )]);
    let (local, bytes) = view(vec![(
        "manuscript/b.md",
        &crlf,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let plan = run(&state, &local, &tomb(), &ctx(), &bytes);
    assert!(
        has_push(&plan, PushReason::Clash),
        "a flip plus a move still pushes"
    );
}

#[test]
fn a_writer_rename_to_a_non_layout_spelling_still_beats_a_tomb() {
    let vault = vault();
    let a_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let b_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    let (sib_id, our_id) = if a_key < b_key {
        ("a1scene1", "b1scene1")
    } else {
        ("b1scene1", "a1scene1")
    };
    let base = format!("---\nid: {our_id}\n---\nbody\n").into_bytes();
    let sib_content = format!("---\nid: {sib_id}\n---\nsib\n").into_bytes();
    let our_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(our_id).expect("an id")));
    let sib_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(sib_id).expect("an id")));
    let state = state_with(vec![
        (
            our_key.clone(),
            live_entry("manuscript/CH1/x.md", "1", 1, &base, Some(our_id)),
        ),
        (
            sib_key.clone(),
            live_entry("manuscript/ch1/sib.md", "1", 1, &sib_content, Some(sib_id)),
        ),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                our_key.clone(),
                remote_tomb("manuscript/CH1/x.md", "2", 2, stamp(1), Some(our_id)),
            ),
            (
                sib_key.clone(),
                remote_file(
                    "manuscript/ch1/sib.md",
                    "1",
                    1,
                    None,
                    &sib_content,
                    Some(sib_id),
                ),
            ),
        ]),
        complete: true,
    };
    let mut ran = 0;
    for (ours_at, beats) in [
        ("manuscript/moved/x.md", true),
        ("manuscript/CH1/X.md", false),
        ("manuscript/ch1/x.md", false),
    ] {
        let (local, bytes) = view(vec![
            (
                ours_at,
                &base,
                IdentOf::Id(Ident::parse(our_id).expect("an id")),
            ),
            (
                "manuscript/ch1/sib.md",
                &sib_content,
                IdentOf::Id(Ident::parse(sib_id).expect("an id")),
            ),
        ]);
        let plan = run(&state, &local, &remote, &ctx(), &bytes);
        if beats {
            assert!(
                has_push(&plan, PushReason::Clash),
                "{ours_at}: a writer move still beats the tomb"
            );
        } else {
            assert!(
                plan.push.iter().all(|p| p.key != our_key),
                "{ours_at}: a case-only respell pushes nothing: {:?}",
                plan.push
            );
            assert!(
                has_op(&plan, "remove"),
                "{ours_at}: the respelled file goes"
            );
            assert!(
                plan.applying.iter().any(|(k, _)| k == &our_key),
                "{ours_at}: the tomb's adopt waits for the remove (R2)"
            );
            assert!(
                plan.adopt
                    .iter()
                    .any(|(k, entry)| k == &our_key && matches!(entry.base, Base::Tomb)),
                "{ours_at}: the tomb is adopted"
            );
        }
        ran += 1;
    }
    assert_eq!(ran, 3, "every rename ran");
}

#[test]
fn a_placement_only_remote_loses_to_a_writer_delete() {
    let vault = vault();
    let a_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let b_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    let (sib_id, our_id) = if a_key < b_key {
        ("a1scene1", "b1scene1")
    } else {
        ("b1scene1", "a1scene1")
    };
    let base = format!("---\nid: {our_id}\n---\nbody\n").into_bytes();
    let sib_content = format!("---\nid: {sib_id}\n---\nsib\n").into_bytes();
    let our_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(our_id).expect("an id")));
    let sib_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(sib_id).expect("an id")));
    let state = state_with(vec![
        (
            our_key.clone(),
            live_entry("manuscript/ch1/x.md", "1", 1, &base, Some(our_id)),
        ),
        (
            sib_key.clone(),
            live_entry("manuscript/CH1/sib.md", "1", 1, &sib_content, Some(sib_id)),
        ),
    ]);
    let (local, bytes) = view(vec![(
        "manuscript/CH1/sib.md",
        &sib_content,
        IdentOf::Id(Ident::parse(sib_id).expect("an id")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                our_key.clone(),
                remote_file(
                    "manuscript/CH1/x.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    &base,
                    Some(our_id),
                ),
            ),
            (
                sib_key.clone(),
                remote_file(
                    "manuscript/CH1/sib.md",
                    "1",
                    1,
                    None,
                    &sib_content,
                    Some(sib_id),
                ),
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(our_key.clone());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    let tomb = plan
        .push
        .iter()
        .find(|p| p.key == our_key && p.reason == PushReason::Delete)
        .expect("the tomb goes");
    assert!(
        matches!(&tomb.cond, Cond::IfMatch(v) if v == &Version::new("2".to_owned())),
        "If-Match R's version: {:?}",
        tomb.cond
    );
    assert_eq!(
        tomb.base,
        Some(other_stamp(2)),
        "base is R's stamp: {:?}",
        tomb.base
    );
    assert_eq!(tomb.path, "manuscript/CH1/x.md", "path is R's path");
    assert!(!has_op(&plan, "write"), "nothing is written back");
    assert!(plan.adopt.is_empty(), "nothing is adopted");
    assert!(plan.notices.is_empty(), "no notice stands");
}

#[test]
fn a_placement_only_remote_keeps_the_vanish_gates() {
    let vault = vault();
    let a_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let b_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    let (sib_id, our_id) = if a_key < b_key {
        ("a1scene1", "b1scene1")
    } else {
        ("b1scene1", "a1scene1")
    };
    let base = format!("---\nid: {our_id}\n---\nbody\n").into_bytes();
    let sib_content = format!("---\nid: {sib_id}\n---\nsib\n").into_bytes();
    let our_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(our_id).expect("an id")));
    let sib_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(sib_id).expect("an id")));
    let state = state_with(vec![
        (
            our_key.clone(),
            live_entry("manuscript/ch1/x.md", "1", 1, &base, Some(our_id)),
        ),
        (
            sib_key.clone(),
            live_entry("manuscript/CH1/sib.md", "1", 1, &sib_content, Some(sib_id)),
        ),
    ]);
    let (local, bytes) = view(vec![(
        "manuscript/CH1/sib.md",
        &sib_content,
        IdentOf::Id(Ident::parse(sib_id).expect("an id")),
    )]);
    let sib_remote = || {
        remote_file(
            "manuscript/CH1/sib.md",
            "1",
            1,
            None,
            &sib_content,
            Some(sib_id),
        )
    };
    let mut ran = 0;
    let theirs = format!("---\nid: {our_id}\n---\ntheirs\n").into_bytes();
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                our_key.clone(),
                remote_file(
                    "manuscript/CH1/x.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    &theirs,
                    Some(our_id),
                ),
            ),
            (sib_key.clone(), sib_remote()),
        ]),
        complete: true,
    };
    let mut ctx_conf = ctx();
    ctx_conf.vanish_candidates.insert(our_key.clone());
    let plan = run(&state, &local, &remote, &ctx_conf, &bytes);
    assert!(has_op(&plan, "write"), "changed bytes come back");
    assert!(
        plan.notices.iter().any(|n| n.key == Some(our_key.clone())),
        "changed bytes carry the notice: {:?}",
        plan.notices
    );
    ran += 1;
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                our_key.clone(),
                remote_file(
                    "manuscript/moved/x.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    &base,
                    Some(our_id),
                ),
            ),
            (sib_key.clone(), sib_remote()),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx_conf, &bytes);
    assert!(has_op(&plan, "write"), "a writer's move comes back");
    ran += 1;
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                our_key.clone(),
                remote_file(
                    "manuscript/CH1/x.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    &base,
                    Some(our_id),
                ),
            ),
            (sib_key.clone(), sib_remote()),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(plan.push.is_empty(), "an unconfirmed vanish tombs nothing");
    assert!(
        !has_op(&plan, "write"),
        "an unconfirmed vanish writes nothing"
    );
    assert!(
        plan.adopt.is_empty(),
        "an unconfirmed vanish adopts nothing"
    );
    ran += 1;
    let (local, bytes) = view(vec![
        (
            "manuscript/CH1/sib.md",
            &sib_content,
            IdentOf::Id(Ident::parse(sib_id).expect("an id")),
        ),
        (
            "research/stray.md",
            b"broken {{{",
            IdentOf::Unparseable { ident: None },
        ),
    ]);
    let mut ctx = PlanCtx {
        scan_index: 10,
        ..PlanCtx::default()
    };
    ctx.vanish_candidates.insert(our_key.clone());
    ctx.vanish_seen.insert(our_key.clone(), 10);
    ctx.unknown_seen.insert("research/stray.md".to_owned(), 10);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.hold
            .iter()
            .any(|(k, h)| k == &our_key && *h == Hold::Deferred),
        "a deferral still defers: {:?}",
        plan.hold
    );
    assert!(plan.push.is_empty(), "a deferral tombs nothing");
    ran += 1;
    assert_eq!(ran, 4, "all four guards ran");
}

#[test]
fn a_dash_placement_remote_loses_to_a_writer_delete() {
    let vault = vault();
    let a_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let b_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    let (sib_id, our_id) = if a_key < b_key {
        ("a1scene1", "b1scene1")
    } else {
        ("b1scene1", "a1scene1")
    };
    let base = format!("---\nid: {our_id}\n---\nbody\n").into_bytes();
    let sib_content = format!("---\nid: {sib_id}\n---\nsib\n").into_bytes();
    let our_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(our_id).expect("an id")));
    let sib_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(sib_id).expect("an id")));
    let state = state_with(vec![
        (
            our_key.clone(),
            live_entry("manuscript/ch1/x.md", "1", 1, &base, Some(our_id)),
        ),
        (
            sib_key.clone(),
            live_entry("manuscript/ch1/x.md", "1", 1, &sib_content, Some(sib_id)),
        ),
    ]);
    let (local, bytes) = view(vec![]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                our_key.clone(),
                remote_file(
                    "manuscript/ch1/x-2.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    &base,
                    Some(our_id),
                ),
            ),
            (
                sib_key.clone(),
                remote_file(
                    "manuscript/ch1/x.md",
                    "1",
                    1,
                    None,
                    &sib_content,
                    Some(sib_id),
                ),
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(our_key.clone());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    let tomb = plan
        .push
        .iter()
        .find(|p| p.key == our_key && p.reason == PushReason::Delete)
        .expect("the tomb goes");
    assert!(
        matches!(&tomb.cond, Cond::IfMatch(v) if v == &Version::new("2".to_owned())),
        "If-Match R's version: {:?}",
        tomb.cond
    );
    assert_eq!(tomb.path, "manuscript/ch1/x-2.md", "path is R's path");
    assert!(!has_op(&plan, "write"), "nothing is written back");
    assert!(plan.notices.is_empty(), "no notice stands");
}

#[test]
fn a_case_only_respell_remote_loses_to_a_writer_delete() {
    let vault = vault();
    let our_id = "b1scene1";
    let base = format!("---\nid: {our_id}\n---\nbody\n").into_bytes();
    let our_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(our_id).expect("an id")));
    let state = state_with(vec![(
        our_key.clone(),
        live_entry("manuscript/ch1/x.md", "1", 1, &base, Some(our_id)),
    )]);
    let (local, bytes) = view(vec![]);
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(our_key.clone());
    for at in ["manuscript/CH1/x.md", "manuscript/ch1/X.md"] {
        let remote = RemoteView {
            objects: BTreeMap::from([(
                our_key.clone(),
                remote_file(at, "2", 2, Some(stamp(1)), &base, Some(our_id)),
            )]),
            complete: true,
        };
        let plan = run(&state, &local, &remote, &ctx, &bytes);
        let tomb = plan
            .push
            .iter()
            .find(|p| p.key == our_key && p.reason == PushReason::Delete)
            .unwrap_or_else(|| panic!("the tomb goes over {at}: {plan:?}"));
        assert!(
            matches!(&tomb.cond, Cond::IfMatch(v) if v == &Version::new("2".to_owned())),
            "If-Match R's version: {:?}",
            tomb.cond
        );
        assert_eq!(tomb.path, at, "path is R's path");
        assert!(!has_op(&plan, "write"), "nothing is written back");
        assert!(plan.notices.is_empty(), "no notice stands");
    }
    let remote = RemoteView {
        objects: BTreeMap::from([(
            our_key.clone(),
            remote_file(
                "manuscript/ch2/x.md",
                "2",
                2,
                Some(stamp(1)),
                &base,
                Some(our_id),
            ),
        )]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(has_op(&plan, "write"), "a writer's move comes back");
    assert!(
        plan.notices.iter().any(|n| n.key == Some(our_key.clone())),
        "with the notice: {:?}",
        plan.notices
    );
}

#[test]
fn a_line_ending_only_or_changeless_remote_loses_to_a_writer_delete() {
    let lf = b"---\nid: s1scene1\n---\nbody\n".to_vec();
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    for (base, remote) in [(&lf, &crlf), (&crlf, &lf), (&lf, &lf)] {
        let (key, plan) = rule_c_plan(base, remote);
        let tomb = plan
            .push
            .iter()
            .find(|p| p.key == key && p.reason == PushReason::Delete)
            .expect("the tomb goes");
        assert!(
            matches!(&tomb.cond, Cond::IfMatch(v) if v == &Version::new("2".to_owned())),
            "If-Match R: {:?}",
            tomb.cond
        );
        assert!(!has_op(&plan, "write"), "nothing is written back");
        assert!(plan.notices.is_empty(), "no notice");
    }
}

#[test]
fn a_mixed_ending_remote_re_lined_or_unchanged_loses_to_a_writer_delete() {
    let (mixed, forms) = mixed_base();
    for remote in [
        crate::plan::eol_to_lf(&mixed),
        crate::plan::eol_to_crlf(&mixed),
    ] {
        let (key, plan) = rule_c_plan_with(&mixed, &remote, forms.clone());
        assert!(tombs(&plan, &key), "a re-lined R loses: {:?}", plan.push);
        assert!(!has_op(&plan, "write"), "nothing is written back");
        assert!(plan.notices.is_empty(), "no notice");
    }
    let (key, plan) = rule_c_plan_with(&mixed, &mixed, BTreeMap::new());
    assert!(tombs(&plan, &key), "an unchanged R loses: {:?}", plan.push);
    assert!(!has_op(&plan, "write"), "nothing is written back");
}

#[test]
fn a_mixed_ending_remote_with_more_changes_still_beats_a_writer_delete() {
    let (mixed, forms) = mixed_base();
    let mut plus = crate::plan::eol_to_lf(&mixed);
    plus.extend_from_slice(b"three\n");
    let mut mixed_plus = mixed.clone();
    mixed_plus.extend_from_slice(b"three\n");
    let other_mix = b"---\r\nid: s1scene1\n---\none\r\ntwo\n".to_vec();
    let other_forms = BTreeMap::from([(
        B3::of(b"something else"),
        crate::plan::eol_forms_of(&mixed).expect("mixed"),
    )]);
    let lf = crate::plan::eol_to_lf(&mixed);
    let mut ran = 0;
    for (remote, map) in [
        (&plus, forms.clone()),
        (&mixed_plus, forms.clone()),
        (&other_mix, forms.clone()),
        (&lf, BTreeMap::new()),
        (&lf, other_forms),
    ] {
        let (key, plan) = rule_c_plan_with(&mixed, remote, map);
        assert!(!tombs(&plan, &key), "no tomb: {:?}", plan.push);
        assert!(has_op(&plan, "write"), "R is written back");
        assert!(
            plan.notices
                .iter()
                .any(|n| n.text == "an edit beat a delete"),
            "with the notice"
        );
        ran += 1;
    }
    assert_eq!(ran, 5, "every guard ran");
}

#[test]
fn a_mixed_ending_file_re_lined_loses_to_a_newer_tomb() {
    let (mixed, forms) = mixed_base();
    let vault = vault();
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, &mixed, Some("s1scene1")),
    )]);
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.eol_forms = forms;
    let lf = crate::plan::eol_to_lf(&mixed);
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        &lf,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        plan.push.is_empty(),
        "a re-lined L pushes nothing: {:?}",
        plan.push
    );
    assert!(has_op(&plan, "remove"), "it is removed");
    assert_eq!(plan.adopt.len(), 1, "the tomb is adopted");
    assert!(!has_op(&plan, "copy"), "nothing is copied");
    let mut plus = lf.clone();
    plus.extend_from_slice(b"three\n");
    let (local, bytes) = view(vec![(
        "manuscript/a.md",
        &plus,
        IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    )]);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert!(
        has_push(&plan, PushReason::Clash),
        "a word still beats the tomb"
    );
}

#[test]
fn a_line_ending_flip_with_a_changed_word_still_beats_a_writer_delete() {
    let lf = b"---\nid: s1scene1\n---\nbody\n".to_vec();
    let edited = b"---\r\nid: s1scene1\r\n---\r\nbody plus\r\n".to_vec();
    let (key, plan) = rule_c_plan(&lf, &edited);
    assert!(
        !plan
            .push
            .iter()
            .any(|p| p.key == key && p.reason == PushReason::Delete),
        "no tomb: {:?}",
        plan.push
    );
    assert!(has_op(&plan, "write"), "R is written back");
    assert!(
        plan.notices
            .iter()
            .any(|n| n.text == "an edit beat a delete"),
        "with the notice"
    );
}

#[test]
fn a_placement_only_remote_loses_past_a_download_onto_a_bare_vanish() {
    let other = b"---\nid: c1scene1\n---\nother\n".to_vec();
    let vault = vault();
    let other_key = vault.key_of(
        "manuscript/ch1/x.md",
        &IdentOf::Id(Ident::parse("c1scene1").expect("an id")),
    );
    let file = || {
        vec![(
            "manuscript/ch1/x.md",
            other.clone(),
            IdentOf::Id(Ident::parse("c1scene1").expect("an id")),
        )]
    };
    let entry = || {
        vec![(
            other_key.clone(),
            live_entry("manuscript/ch1/x.md", "1", 1, &other, Some("c1scene1")),
        )]
    };
    let tombed = |plan: &Plan, key: &Key| {
        plan.push
            .iter()
            .any(|p| &p.key == key && p.reason == PushReason::Delete)
    };
    let (our_key, plan) = rule_b_plan(file(), entry(), true);
    assert!(tombed(&plan, &our_key), "the tomb goes: {:?}", plan.push);
    assert!(!has_op(&plan, "write"), "nothing is written back");
    let (our_key, plan) = rule_b_plan(file(), entry(), false);
    assert!(!tombed(&plan, &our_key), "not bare: no tomb");
    let (our_key, plan) = rule_b_plan(file(), Vec::new(), true);
    assert!(!tombed(&plan, &our_key), "no entry at the path: no tomb");
}

#[test]
fn an_exiled_file_is_its_entrys_file_and_goes_back() {
    let (_, plan) = exile_plan(
        vec![("Manuscript/ch1/s.md", EXILE_BASE, IdentOf::Out)],
        false,
        false,
    );
    assert!(
        plan.applying.is_empty(),
        "an exile returning to base needs no receipt"
    );
    assert!(plan.push.is_empty(), "nothing is pushed: {:?}", plan.push);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, to, .. }
                if from == "Manuscript/ch1/s.md" && to == "manuscript/ch1/s.md"
        )),
        "the exile goes back: {:?}",
        plan.apply.ops
    );
    let (_, replay) = exile_plan(
        vec![(
            "manuscript/ch1/s.md",
            EXILE_BASE,
            IdentOf::Id(Ident::parse("e1scene1").unwrap()),
        )],
        false,
        false,
    );
    assert!(replay.apply.ops.is_empty() && replay.push.is_empty());
}

#[test]
fn an_exiled_file_loses_to_a_newer_tomb() {
    let (key, plan) = exile_plan(
        vec![("Manuscript/ch1/s.md", EXILE_BASE, IdentOf::Out)],
        true,
        false,
    );
    assert!(plan.push.is_empty(), "nothing is pushed: {:?}", plan.push);
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Remove { path, .. } if path == "Manuscript/ch1/s.md"
        )),
        "the exile is removed: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.adopt.iter().any(|(k, _)| k == &key),
        "the tomb is adopted"
    );
}

#[test]
fn an_exile_needs_the_same_bytes_path_and_disk() {
    let mut edited = EXILE_BASE.to_vec();
    edited.extend_from_slice(b"more\n");
    type Files<'a> = Vec<(&'a str, &'a [u8], IdentOf)>;
    let cases: Vec<(&str, Files, bool)> = vec![
        (
            "an edit",
            vec![("Manuscript/ch1/s.md", edited.as_slice(), IdentOf::Out)],
            false,
        ),
        (
            "another folder",
            vec![("Manuscript/ch2/s.md", EXILE_BASE, IdentOf::Out)],
            false,
        ),
        (
            "another name",
            vec![("Manuscript/ch1/t.md", EXILE_BASE, IdentOf::Out)],
            false,
        ),
        (
            "a case-insensitive disk",
            vec![("Manuscript/ch1/s.md", EXILE_BASE, IdentOf::Out)],
            true,
        ),
    ];
    for (name, files, ci) in cases {
        let (_, plan) = exile_plan(files, false, ci);
        assert!(
            !plan.apply.ops.iter().any(|op| matches!(
                op,
                ApplyOp::Rename { from, to, .. }
                    if from.starts_with("Manuscript/") && to == "manuscript/ch1/s.md"
            )),
            "{name}: no exile rename back: {:?}",
            plan.apply.ops
        );
    }
    let vault = vault();
    let key = vault.key_of(
        "manuscript/ch1/s.md",
        &IdentOf::Id(Ident::parse("e1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch1/s.md", "1", 1, EXILE_BASE, Some("e1scene1")),
    )]);
    let (local, _) = view(vec![
        (
            "manuscript/ch1/s.md",
            EXILE_BASE,
            IdentOf::Id(Ident::parse("e1scene1").expect("an id")),
        ),
        ("Manuscript/ch1/s.md", EXILE_BASE, IdentOf::Out),
    ]);
    assert_eq!(
        crate::plan::scope::exile_of(&key, &local, &state, &vault),
        None,
        "a twin beside the entry's file is no exile"
    );
}

#[test]
fn an_exile_waits_out_a_split_root() {
    let vault = vault();
    let key = vault.key_of(
        "manuscript/ch1/s.md",
        &IdentOf::Id(Ident::parse("e1scene1").expect("an id")),
    );
    let other = b"opaque words\n".to_vec();
    let other_key = vault.key_of("Manuscript/ch1/y.md", &IdentOf::Out);
    let state = state_with(vec![
        (
            key.clone(),
            live_entry("manuscript/ch1/s.md", "1", 1, EXILE_BASE, Some("e1scene1")),
        ),
        (
            other_key.clone(),
            live_entry("Manuscript/ch1/y.md", "1", 1, &other, None),
        ),
    ]);
    let (local, bytes) = view(vec![
        ("Manuscript/ch1/s.md", EXILE_BASE, IdentOf::Out),
        ("Manuscript/ch1/y.md", other.as_slice(), IdentOf::Out),
    ]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                remote_file(
                    "manuscript/ch1/s.md",
                    "1",
                    1,
                    None,
                    EXILE_BASE,
                    Some("e1scene1"),
                ),
            ),
            (
                other_key.clone(),
                remote_file("Manuscript/ch1/y.md", "1", 1, None, &other, None),
            ),
        ]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        !plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Rename { from, .. } if from == "Manuscript/ch1/s.md"
        )),
        "the exile waits: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.push.iter().all(|p| p.key != key),
        "nothing of the key is pushed: {:?}",
        plan.push
    );
}

fn assert_same_against_tomb(plan: &Plan, key: &Key, at: &str, ours: &[u8], label: &str) {
    assert!(
        plan.push.iter().all(|p| &p.key != key),
        "{label}: nothing is pushed: {:?}",
        plan.push
    );
    assert!(
        plan.apply.ops.iter().any(|op| matches!(
            op,
            ApplyOp::Remove { path, expect, .. } if path == at && *expect == B3::of(ours)
        )),
        "{label}: the remove expects L at {at}: {:?}",
        plan.apply.ops
    );
    assert!(
        plan.adopt
            .iter()
            .any(|(k, entry)| k == key && matches!(entry.base, Base::Tomb)),
        "{label}: the tomb is adopted"
    );
    assert!(!has_op(plan, "copy"), "{label}: nothing is copied");
    assert!(
        !plan.notices.iter().any(|n| n.key.as_ref() == Some(key)),
        "{label}: no notice on the key: {:?}",
        plan.notices
    );
}

fn eol_respell_tomb_plan(base: &[u8], at: &str, ours: &[u8], ci: bool) -> (Key, Plan) {
    let (key, state, local, remote, bytes) = eol_respell_tomb_parts(base, at, ours, ci);
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    (key, plan)
}

fn eol_respell_tomb_parts(
    base: &[u8],
    at: &str,
    ours: &[u8],
    ci: bool,
) -> (
    Key,
    SyncState,
    LocalView,
    RemoteView,
    BTreeMap<String, Vec<u8>>,
) {
    let vault = vault();
    let ident = || IdentOf::Id(Ident::parse("s1scene1").expect("an id"));
    let key = vault.key_of("manuscript/ch1/a.md", &ident());
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch1/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![(at, ours, ident())]);
    local.case_insensitive = ci;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_tomb("manuscript/ch1/a.md", "2", 2, stamp(1), Some("s1scene1")),
        )]),
        complete: true,
    };
    (key, state, local, remote, bytes)
}

#[test]
fn a_line_ending_flip_at_a_case_respelled_path_loses_to_a_newer_tomb() {
    let lf = b"---\nid: s1scene1\n---\nbody\n".to_vec();
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    let mut ran = 0;
    for ci in [false, true] {
        for (base, ours) in [(&crlf, &lf), (&lf, &crlf)] {
            for at in ["manuscript/CH1/a.md", "manuscript/ch1/A.md"] {
                let (key, plan) = eol_respell_tomb_plan(base, at, ours, ci);
                assert_same_against_tomb(&plan, &key, at, ours, &format!("{at} ci={ci}"));
                ran += 1;
            }
        }
    }
    assert_eq!(ran, 8, "every respell ran");
}

#[test]
fn a_flip_at_a_case_respelled_path_with_more_changes_still_beats_a_tomb() {
    let lf = b"---\nid: s1scene1\n---\nbody\n".to_vec();
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    let edited = b"---\r\nid: s1scene1\r\n---\r\nbody plus\r\n".to_vec();
    for ci in [false, true] {
        for (at, ours) in [
            ("manuscript/CH1/a.md", &edited),
            ("manuscript/ch2/a.md", &crlf),
            ("manuscript/CH1/b.md", &crlf),
        ] {
            let (_, plan) = eol_respell_tomb_plan(&lf, at, ours, ci);
            assert!(
                has_push(&plan, PushReason::Clash),
                "{at} ci={ci}: an edit or a move still beats the tomb: {:?}",
                plan.push
            );
            assert!(!has_op(&plan, "remove"), "{at} ci={ci}: nothing is removed");
        }
    }
}

fn eol_placement_tomb_plan(at: &str, ours: &[u8]) -> (Key, Plan) {
    eol_placement_tomb_plan_rec(at, ours, ours)
}

fn eol_placement_tomb_plan_rec(at: &str, ours: &[u8], recorded: &[u8]) -> (Key, Plan) {
    let ident = || IdentOf::Id(Ident::parse("s1scene1").expect("an id"));
    let key = vault().key_of("manuscript/a.md", &ident());
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let mut state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    state.applying.insert(
        key.clone(),
        Applying {
            version: Version::new("1".to_owned()),
            stamp: stamp(1),
            states: ["manuscript/a.md", "manuscript/a-2.md"]
                .map(|path| (path.to_owned(), Some(B3::of(recorded))))
                .to_vec(),
            place: true,
        },
    );
    let (local, bytes) = view(vec![(at, ours, ident())]);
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
fn a_line_ending_flip_at_a_case_respelled_placement_loses_to_a_newer_tomb() {
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    for at in ["manuscript/a-2.md", "manuscript/A-2.md"] {
        let (key, plan) = eol_placement_tomb_plan(at, &crlf);
        assert_same_against_tomb(&plan, &key, at, &crlf, at);
    }
}

#[test]
fn a_flip_at_a_respelled_placement_with_more_changes_still_beats_a_tomb() {
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    let edited = b"---\r\nid: s1scene1\r\n---\r\nbody plus\r\n".to_vec();
    for (at, ours) in [("manuscript/A-2.md", &edited), ("manuscript/b-2.md", &crlf)] {
        let (_, plan) = eol_placement_tomb_plan(at, ours);
        assert!(
            has_push(&plan, PushReason::Clash),
            "{at}: an edit or a move still beats the tomb: {:?}",
            plan.push
        );
        assert!(!has_op(&plan, "remove"), "{at}: nothing is removed");
    }
}

#[test]
fn a_line_ending_flip_at_a_case_respelled_remote_loses_to_a_writer_delete() {
    let lf = b"---\nid: s1scene1\n---\nbody\n".to_vec();
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    for (base, remote) in [(&crlf, &lf), (&lf, &crlf)] {
        let at = "manuscript/A.md";
        let (key, plan) = rule_c_plan_at(at, base, remote, BTreeMap::new());
        let tomb = plan
            .push
            .iter()
            .find(|p| p.key == key && p.reason == PushReason::Delete)
            .unwrap_or_else(|| panic!("{at}: the tomb goes: {plan:?}"));
        assert!(
            matches!(&tomb.cond, Cond::IfMatch(v) if v == &Version::new("2".to_owned())),
            "{at}: If-Match R: {:?}",
            tomb.cond
        );
        assert_eq!(tomb.path, at, "path is R's path");
        assert!(!has_op(&plan, "write"), "{at}: nothing is written back");
        assert!(plan.notices.is_empty(), "{at}: no notice");
    }
}

#[test]
fn a_flip_at_a_case_respelled_remote_with_more_changes_still_beats_a_writer_delete() {
    let lf = b"---\nid: s1scene1\n---\nbody\n".to_vec();
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    let edited = b"---\r\nid: s1scene1\r\n---\r\nbody plus\r\n".to_vec();
    for (at, remote) in [
        ("manuscript/A.md", &edited),
        ("manuscript/ch2/a.md", &crlf),
        ("manuscript/b.md", &crlf),
    ] {
        let (key, plan) = rule_c_plan_at(at, &lf, remote, BTreeMap::new());
        assert!(
            !plan
                .push
                .iter()
                .any(|p| p.key == key && p.reason == PushReason::Delete),
            "{at}: no tomb: {:?}",
            plan.push
        );
        assert!(has_op(&plan, "write"), "{at}: R is written back");
        assert!(
            plan.notices
                .iter()
                .any(|n| n.text == "an edit beat a delete"),
            "{at}: with the notice"
        );
    }
}

#[test]
fn a_flip_at_a_respelled_placement_needs_the_placement_s_bytes() {
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    let (_, plan) = eol_placement_tomb_plan_rec("manuscript/A-2.md", &crlf, b"other bytes");
    assert!(
        has_push(&plan, PushReason::Clash),
        "another placement's bytes link nothing: {:?}",
        plan.push
    );
    assert!(!has_op(&plan, "remove"), "nothing is removed");
}

#[test]
fn a_placement_s_own_bytes_or_their_flip_at_it_or_its_respelling_are_same() {
    let lf = b"---\nid: s1scene1\n---\nbody\n".to_vec();
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    for at in ["manuscript/a-2.md", "manuscript/A-2.md"] {
        for ours in [&lf, &crlf] {
            let (key, plan) = eol_placement_tomb_plan_rec(at, ours, &lf);
            assert_same_against_tomb(&plan, &key, at, ours, &format!("{at} {ours:?}"));
        }
    }
}

#[test]
fn a_flip_at_a_case_respelled_path_keeps_its_other_arms() {
    let lf = b"---\nid: s1scene1\n---\nbody\n".to_vec();
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    let at = "manuscript/CH1/a.md";
    for ci in [false, true] {
        let (key, state, local, remote, bytes) = eol_respell_tomb_parts(&lf, at, &crlf, ci);
        let mut held = ctx();
        held.repeating.insert(at.to_owned());
        let plan = run(&state, &local, &remote, &held, &bytes);
        assert!(has_op(&plan, "copy"), "ci={ci}: a held L copies first");
        assert!(
            plan.hold.iter().any(|(k, _)| k == &key),
            "ci={ci}: and holds"
        );

        let mut unreadable = local.clone();
        unreadable.files.get_mut(at).expect("L").blake3 = None;
        let plan = run(&state, &unreadable, &remote, &ctx(), &bytes);
        assert!(
            plan.hold
                .iter()
                .any(|(k, hold)| k == &key && *hold == Hold::Unparseable),
            "ci={ci}: an unreadable L waits"
        );
        assert!(!has_op(&plan, "remove") && plan.push.is_empty(), "ci={ci}");

        let plan = run(&state, &local, &remote, &ctx(), &BTreeMap::new());
        assert!(
            has_push(&plan, PushReason::Clash),
            "ci={ci}: a flip with no bytes in hand takes the Clash"
        );
        let (key, state, local, remote, _) = eol_respell_tomb_parts(&lf, at, &lf, ci);
        let plan = run(&state, &local, &remote, &ctx(), &BTreeMap::new());
        assert_same_against_tomb(&plan, &key, at, &lf, &format!("same bytes ci={ci}"));
    }
    let (mixed, forms) = mixed_base();
    let ours = crate::plan::eol_to_lf(&mixed);
    let (key, state, local, remote, bytes) = eol_respell_tomb_parts(&mixed, at, &ours, false);
    let mut with_forms = ctx();
    with_forms.eol_forms = forms;
    let plan = run(&state, &local, &remote, &with_forms, &bytes);
    assert_same_against_tomb(&plan, &key, at, &ours, "a mixed base's form");
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    assert!(
        has_push(&plan, PushReason::Clash),
        "without the map the mixed base's form is an edit"
    );
}

#[test]
fn a_line_ending_flip_at_a_case_respelled_remote_loses_on_either_disk() {
    let lf = b"---\nid: s1scene1\n---\nbody\n".to_vec();
    let crlf = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n".to_vec();
    for (base, remote) in [(&crlf, &lf), (&lf, &crlf)] {
        let (key, plan) = rule_c_plan_on("manuscript/A.md", base, remote, BTreeMap::new(), true);
        assert!(tombs(&plan, &key), "ci: the tomb goes: {:?}", plan.push);
        assert!(!has_op(&plan, "write"), "ci: nothing is written back");
    }
}

fn layout_name_mirror_plan(remote: impl Fn(&[u8]) -> Vec<u8>) -> (Key, Plan, Vec<u8>) {
    let vault = vault();
    let first_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let second_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    let (winner_ident, loser_ident) = if first_key < second_key {
        ("a1scene1", "b1scene1")
    } else {
        ("b1scene1", "a1scene1")
    };
    let id = |ident: &str| IdentOf::Id(Ident::parse(ident).expect("an id"));
    let winner_content = format!("---\nid: {winner_ident}\n---\nwinner\n").into_bytes();
    let base = format!("---\nid: {loser_ident}\n---\nloser\n").into_bytes();
    let winner_key = vault.key_of("x.md", &id(winner_ident));
    let key = vault.key_of("x.md", &id(loser_ident));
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
            key.clone(),
            live_entry("manuscript/scene.md", "1", 1, &base, Some(loser_ident)),
        ),
    ]);
    let (local, bytes) = view(vec![(
        "manuscript/Scene.md",
        &winner_content,
        id(winner_ident),
    )]);
    let r = remote(&base);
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
                key.clone(),
                remote_file(
                    "manuscript/scene-2.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    &r,
                    Some(loser_ident),
                ),
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(key.clone());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    (key, plan, r)
}

#[test]
fn a_line_ending_flip_at_the_layout_name_loses_to_a_writer_delete() {
    for (label, flip) in [
        (
            "lf to crlf",
            (|b: &[u8]| crate::plan::eol_to_crlf(b)) as fn(&[u8]) -> Vec<u8>,
        ),
        ("same bytes", |b: &[u8]| b.to_vec()),
    ] {
        let (key, plan, _) = layout_name_mirror_plan(flip);
        assert!(
            tombs(&plan, &key),
            "{label}: the tomb goes: {:?}",
            plan.push
        );
        let tomb = plan.push.iter().find(|p| p.key == key).expect("the tomb");
        assert_eq!(tomb.path, "manuscript/scene-2.md", "{label}: at R's path");
        assert!(!has_op(&plan, "write"), "{label}: nothing is written back");
    }
    let (key, plan, _) = layout_name_mirror_plan(|b| {
        let mut edited = crate::plan::eol_to_crlf(b);
        edited.extend_from_slice(b"more\r\n");
        edited
    });
    assert!(!tombs(&plan, &key), "an edit beats the delete");
    assert!(has_op(&plan, "write"), "the edit is written back");
}

fn first_sync_tomb_plan(
    path: &str,
    ours: &[u8],
    placed: bool,
    held: bool,
    readable: bool,
) -> (Key, Plan) {
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let (key, mut state, local, remote, mut bytes) =
        eol_respell_tomb_parts(base, path, ours, false);
    if placed {
        state.applying.insert(
            key.clone(),
            Applying {
                version: Version::new("1".to_owned()),
                stamp: stamp(1),
                states: ["manuscript/ch1/a.md", "manuscript/ch1/a-2.md"]
                    .map(|at| (at.to_owned(), Some(B3::of(base))))
                    .to_vec(),
                place: true,
            },
        );
    }
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
    if held {
        ctx.repeating.insert(path.to_owned());
    }
    if !readable {
        bytes.clear();
    }
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    (key, plan)
}

const FIRST_SYNC_FLIP: &[u8] = b"---\r\nid: s1scene1\r\n---\r\nbody\r\n";

#[test]
fn first_sync_keep_both_drops_a_flip_at_the_saved_entry_path() {
    let path = "manuscript/ch1/a.md";
    let (key, plan) = first_sync_tomb_plan(path, FIRST_SYNC_FLIP, false, false, true);
    assert_same_against_tomb(&plan, &key, path, FIRST_SYNC_FLIP, path);
}

#[test]
fn first_sync_keep_both_drops_a_flip_at_a_respelled_entry_path() {
    let path = "manuscript/CH1/a.md";
    let (key, plan) = first_sync_tomb_plan(path, FIRST_SYNC_FLIP, false, false, true);
    assert_same_against_tomb(&plan, &key, path, FIRST_SYNC_FLIP, path);
}

#[test]
fn first_sync_keep_both_drops_a_flip_at_a_saved_placement() {
    let path = "manuscript/ch1/a-2.md";
    let (key, plan) = first_sync_tomb_plan(path, FIRST_SYNC_FLIP, true, false, true);
    assert_same_against_tomb(&plan, &key, path, FIRST_SYNC_FLIP, path);
}

#[test]
fn first_sync_keep_both_drops_a_flip_at_a_respelled_placement() {
    let path = "manuscript/CH1/A-2.md";
    let (key, plan) = first_sync_tomb_plan(path, FIRST_SYNC_FLIP, true, false, true);
    assert_same_against_tomb(&plan, &key, path, FIRST_SYNC_FLIP, path);
}

#[test]
fn first_sync_keep_both_preserves_an_edit_a_move_or_a_held_file() {
    let mut edited = FIRST_SYNC_FLIP.to_vec();
    let body = edited.windows(4).position(|word| word == b"body").unwrap();
    edited[body] = b'B';
    for (path, bytes, held) in [
        ("manuscript/CH1/a.md", edited.as_slice(), false),
        ("manuscript/ch2/a.md", FIRST_SYNC_FLIP, false),
        ("manuscript/CH1/a.md", FIRST_SYNC_FLIP, true),
    ] {
        let (_, plan) = first_sync_tomb_plan(path, bytes, false, held, true);
        assert!(plan.push.is_empty(), "{path}");
        assert!(has_op(&plan, "remove"), "{path}");
        assert!(
            plan.apply.ops.iter().any(|op| matches!(
                op, ApplyOp::Copy { bytes: copy, .. } if copy.bytes() == bytes
            )),
            "{path}: the copy preserves the local bytes"
        );
    }
    let (key, plan) =
        first_sync_tomb_plan("manuscript/CH1/a.md", FIRST_SYNC_FLIP, false, false, false);
    assert!(plan.apply.ops.is_empty() && plan.push.is_empty());
    assert!(plan.hold.contains(&(key, Hold::Unparseable)));
}

#[test]
fn first_sync_keep_both_uses_the_saved_mixed_base_forms() {
    let path = "manuscript/CH1/a.md";
    let mixed = b"---\r\nid: s1scene1\n---\r\nbody\n";
    let ours = b"---\nid: s1scene1\n---\nbody\n";
    let (key, state, local, remote, bytes) = eol_respell_tomb_parts(mixed, path, ours, false);
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
    ctx.eol_forms
        .insert(B3::of(mixed), crate::plan::eol_forms_of(mixed).unwrap());
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    assert_same_against_tomb(&plan, &key, path, ours, path);
}

#[test]
fn first_sync_keep_both_keeps_a_flip_with_no_saved_base() {
    let path = "manuscript/CH1/a.md";
    let base = b"---\nid: s1scene1\n---\nbody\n";
    let (key, mut state, local, remote, bytes) =
        eol_respell_tomb_parts(base, path, FIRST_SYNC_FLIP, false);
    state.entries.clear();
    let mut ctx = ctx();
    ctx.first_sync = true;
    ctx.first_answer = Some(FirstSyncAnswer::KeepBoth);
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    let removed = plan
        .apply
        .ops
        .iter()
        .any(|op| matches!(op, ApplyOp::Remove { path: at, .. } if at == path));
    let copied = plan.apply.ops.iter().any(
        |op| matches!(op, ApplyOp::Copy { bytes: copy, .. } if copy.bytes() == FIRST_SYNC_FLIP),
    );
    let pushed = plan.push.iter().any(|push| push.key == key);
    assert!(
        (pushed || copied) && (!removed || copied),
        "the flip's bytes survive: push={:?} ops={:?}",
        plan.push,
        plan.apply.ops
    );
}
