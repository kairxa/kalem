use super::*;

#[test]
fn an_empty_converged_summary_is_clean() {
    let summary = Summary {
        converged: true,
        ..Default::default()
    };
    let findings = check(&summary, &test_keys());
    assert!(findings.is_empty());
}

#[test]
fn i1_catches_a_lost_marker() {
    let marker = Marker { dev: 0, n: 0 };
    let mut bad = act(0, 0, "manuscript/ch1/a.md");
    bad.added.insert(marker);
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        acts: vec![bad],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I1"));
    let mut kept = act(0, 0, "manuscript/ch1/a.md");
    kept.added.insert(marker);
    let mut live = BTreeMap::new();
    live.insert("manuscript/ch1/a.md".to_owned(), b"m:0.0\n".to_vec());
    let summary = Summary {
        converged: true,
        live: vec![live],
        acts: vec![kept],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I1"));
}

#[test]
fn i1_catches_a_kept_only_marker_never_logged() {
    let marker = Marker { dev: 0, n: 0 };
    let mut bad = act(0, 0, "manuscript/ch1/a.md");
    bad.added.insert(marker);
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        acts: vec![bad],
        kept: vec![BTreeSet::from([marker])],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I1"));
}

fn i1c_summary(dropped: &[u8], copied: Option<&[u8]>) -> Summary {
    let mut base = version(1, "f/k", "manuscript/ch1/a.md");
    base.blake3 = Some(B3::of(b"base"));
    let mut merge = batch(9, 0);
    merge.entries.insert(
        "manuscript/ch1/a.md".to_owned(),
        ("f/k".to_owned(), base.stamp_c, base.stamp_d.clone()),
    );
    merge.dropped.push((
        "manuscript/ch1/a.md".to_owned(),
        B3::of(dropped),
        BTreeSet::new(),
        None,
    ));
    if let Some(copied) = copied {
        merge.copied.push(B3::of(copied));
    }
    Summary {
        converged: true,
        log: vec![base],
        batches: vec![merge],
        ..Default::default()
    }
}

#[test]
fn i1c_catches_a_local_side_dropped_without_a_conflict_copy() {
    let summary = i1c_summary(b"edited", None);
    assert!(names(&check(&summary, &test_keys()), "I1c"));
    let other = i1c_summary(b"edited", Some(b"theirs"));
    assert!(names(&check(&other, &test_keys()), "I1c"));
}

#[test]
fn i1c_passes_a_copied_side_the_base_or_a_version_of_its_key() {
    let copied = i1c_summary(b"edited", Some(b"edited"));
    assert!(!names(&check(&copied, &test_keys()), "I1c"));
    let unchanged = i1c_summary(b"base", None);
    assert!(!names(&check(&unchanged, &test_keys()), "I1c"));
    let mut vault = i1c_summary(b"pushed", None);
    let mut pushed = version(2, "f/k", "manuscript/ch1/a.md");
    pushed.blake3 = Some(B3::of(b"pushed"));
    vault.log.push(pushed);
    assert!(!names(&check(&vault, &test_keys()), "I1c"));
    let mut cited = i1c_summary(b"pushed", None);
    cited.batches[0].entries.clear();
    cited.batches[0].removes.push((
        "manuscript/ch1/a.md".to_owned(),
        BTreeSet::new(),
        None,
        "f/k".to_owned(),
    ));
    let mut pushed = version(2, "f/k", "manuscript/ch1/a.md");
    pushed.blake3 = Some(B3::of(b"pushed"));
    cited.log.push(pushed);
    assert!(!names(&check(&cited, &test_keys()), "I1c"));
}

#[test]
fn i1c_follows_a_rename_and_a_fold_to_the_dropped_side_s_key() {
    let mut moved = i1c_summary(b"pushed", None);
    moved.batches[0].dropped[0].0 = "manuscript/ch1/b.md".to_owned();
    moved.batches[0].renames.push((
        "manuscript/ch1/a.md".to_owned(),
        "manuscript/ch1/b.md".to_owned(),
    ));
    let mut pushed = version(2, "f/k", "manuscript/ch1/a.md");
    pushed.blake3 = Some(B3::of(b"pushed"));
    moved.log.push(pushed.clone());
    assert!(!names(&check(&moved, &test_keys()), "I1c"));
    let mut folded = i1c_summary(b"pushed", None);
    folded.batches[0].dropped[0].0 = "manuscript/CH1/a.md".to_owned();
    folded.insensitive = vec![true];
    folded.log.push(pushed.clone());
    assert!(!names(&check(&folded, &test_keys()), "I1c"));
    let mut shared = i1c_summary(b"pushed", None);
    shared.batches[0].entries.clear();
    shared.batches[0].keys_at.insert(
        "manuscript/ch1/a.md".to_owned(),
        BTreeSet::from(["f/j".to_owned(), "f/k".to_owned()]),
    );
    shared.log.push(pushed);
    assert!(!names(&check(&shared, &test_keys()), "I1c"));
}

#[test]
fn i1c_catches_a_rename_or_fold_of_another_key() {
    let mut pushed = version(2, "f/k", "manuscript/ch1/a.md");
    pushed.blake3 = Some(B3::of(b"pushed"));
    let mut moved = i1c_summary(b"pushed", None);
    moved.batches[0].entries.clear();
    moved.batches[0].entries.insert(
        "manuscript/ch1/c.md".to_owned(),
        ("f/j".to_owned(), 1, "dddddddd".to_owned()),
    );
    moved.batches[0].dropped[0].0 = "manuscript/ch1/b.md".to_owned();
    moved.batches[0].renames.push((
        "manuscript/ch1/c.md".to_owned(),
        "manuscript/ch1/b.md".to_owned(),
    ));
    moved.log.push(pushed.clone());
    assert!(names(&check(&moved, &test_keys()), "I1c"));
    let mut folded = i1c_summary(b"pushed", None);
    folded.batches[0].dropped[0].0 = "manuscript/CH1/a.md".to_owned();
    folded.insensitive = vec![false];
    folded.log.push(pushed);
    assert!(names(&check(&folded, &test_keys()), "I1c"));
}

#[test]
fn i1c_names_a_moved_scene_by_its_id_line() {
    let bytes = b"---\nid: simid09\n---\nbase\n";
    let mut swapped = i1c_summary(bytes, None);
    swapped.batches[0].dropped[0].3 = Some("simid09".to_owned());
    let mut theirs = version(2, "f/j", "manuscript/ch1/b.md");
    theirs.blake3 = Some(B3::of(bytes));
    theirs.ident = Some("simid09".to_owned());
    swapped.log.push(theirs);
    assert!(!names(&check(&swapped, &test_keys()), "I1c"));
}

#[test]
fn i1c_catches_an_id_line_no_version_of_its_key_holds() {
    let bytes = b"---\nid: simid09\n---\nbase\n";
    let mut shadow = i1c_summary(bytes, None);
    shadow.batches[0].dropped[0].3 = Some("simid09".to_owned());
    let mut copy = version(2, "f/o", "manuscript/ch1/b.md");
    copy.blake3 = Some(B3::of(bytes));
    shadow.log.push(copy);
    assert!(names(&check(&shadow, &test_keys()), "I1c"));
    let mut other = i1c_summary(bytes, None);
    other.batches[0].dropped[0].3 = Some("simid09".to_owned());
    let mut theirs = version(2, "f/j", "manuscript/ch1/b.md");
    theirs.blake3 = Some(B3::of(bytes));
    theirs.ident = Some("simid08".to_owned());
    other.log.push(theirs);
    assert!(names(&check(&other, &test_keys()), "I1c"));
}

#[test]
fn i1c_catches_bytes_only_another_key_s_version_holds() {
    let mut other = i1c_summary(b"elsewhere", None);
    let mut theirs = version(2, "f/j", "manuscript/ch1/b.md");
    theirs.blake3 = Some(B3::of(b"elsewhere"));
    other.log.push(theirs);
    assert!(names(&check(&other, &test_keys()), "I1c"));
}

fn s530_summary(swapped: bool) -> Summary {
    let before = b"---\nid: mint0001\n---\nid; simid01\nm:1.0\n";
    let mut summary = i1c_summary(before, None);
    summary.log[0].ident = Some("simid01".to_owned());
    summary.batches[0].dropped[0].3 = Some("mint0001".to_owned());
    if swapped {
        summary.batches[0].id_swaps.push((
            "manuscript/ch1/a.md".to_owned(),
            "mint0001".to_owned(),
            "simid01".to_owned(),
        ));
    }
    summary
}

#[test]
fn i1c_excuses_an_id_only_put_back() {
    assert!(!names(&check(&s530_summary(true), &test_keys()), "I1c"));
    let path = "manuscript/ch1/a.md";
    let before = b"---\nid: mint0001\n---\nid; simid01\nm:1.0\n";
    let after = b"---\nid: simid01\n---\nid; simid01\nm:1.0\n";
    assert_eq!(
        super::world::id_value_swap(path, before, after),
        Some(("mint0001".to_owned(), "simid01".to_owned()))
    );
}

#[test]
fn i1c_excuses_a_line_ending_only_side() {
    let lf = &b"---\nid: simid01\n---\nm:1.0\n"[..];
    let crlf = &b"---\r\nid: simid01\r\n---\r\nm:1.0\r\n"[..];
    let edited = &b"---\r\nid: simid01\r\n---\r\nm:1.0 \r\n"[..];
    for (base, dropped, fires) in [
        (Some(lf), crlf, false),
        (Some(crlf), lf, false),
        (Some(lf), edited, true),
        (None, crlf, true),
    ] {
        let mut summary = i1c_summary(dropped, None);
        summary.log[0].blake3 = base.map(B3::of);
        let forms = [
            B3::of(&crate::plan::eol_to_lf(dropped)),
            B3::of(&crate::plan::eol_to_crlf(dropped)),
        ];
        summary.batches[0].eol_forms.insert(B3::of(dropped), forms);
        assert_eq!(
            names(&check(&summary, &test_keys()), "I1c"),
            fires,
            "base={base:?} dropped={dropped:?}"
        );
    }
}

fn i1c_respelled_summary(twins: &[(&str, &str)], keys: &[&str]) -> Summary {
    let lf = &b"---\nid: simid01\n---\nm:1.0\n"[..];
    let crlf = &b"---\r\nid: simid01\r\n---\r\nm:1.0\r\n"[..];
    let mut summary = i1c_summary(crlf, None);
    summary.log[0].blake3 = Some(B3::of(lf));
    let (stamp_c, stamp_d) = (summary.log[0].stamp_c, summary.log[0].stamp_d.clone());
    let mut other = version(2, "f/other", "manuscript/ch1/b.md");
    other.blake3 = Some(B3::of(lf));
    let other_stamp = (other.stamp_c, other.stamp_d.clone());
    summary.log.push(other);
    let batch = &mut summary.batches[0];
    batch.dropped[0].0 = "manuscript/CH1/a.md".to_owned();
    batch.entries.clear();
    for (path, key) in twins {
        let stamp = if *key == "f/k" {
            (stamp_c, stamp_d.clone())
        } else {
            other_stamp.clone()
        };
        batch
            .entries
            .insert((*path).to_owned(), ((*key).to_owned(), stamp.0, stamp.1));
    }
    batch.keys_at.insert(
        "manuscript/CH1/a.md".to_owned(),
        keys.iter().map(|key| (*key).to_owned()).collect(),
    );
    let forms = [
        B3::of(&crate::plan::eol_to_lf(crlf)),
        B3::of(&crate::plan::eol_to_crlf(crlf)),
    ];
    batch.eol_forms.insert(B3::of(crlf), forms);
    summary
}

#[test]
fn i1c_excuses_a_line_ending_flip_at_a_respelled_entry_path() {
    for (twins, keys, fires) in [
        (&[("manuscript/ch1/a.md", "f/k")][..], &["f/k"][..], false),
        (&[("manuscript/ch2/a.md", "f/k")][..], &["f/k"][..], true),
        (
            &[
                ("manuscript/Ch1/a.md", "f/k"),
                ("manuscript/ch1/a.md", "f/other"),
            ][..],
            &["f/k"][..],
            true,
        ),
        (
            &[("manuscript/ch1/a.md", "f/other")][..],
            &["f/k"][..],
            true,
        ),
    ] {
        let summary = i1c_respelled_summary(twins, keys);
        assert_eq!(
            names(&check(&summary, &test_keys()), "I1c"),
            fires,
            "twins={twins:?}"
        );
    }
}

#[test]
fn i1c_catches_a_put_back_that_changes_more_than_the_id() {
    let path = "manuscript/ch1/a.md";
    let before = b"---\nid: mint0001\n---\nid; simid01\nm:1.0\n";
    for after in [
        &b"---\nid: simid01\n---\nid; simid01\n"[..],
        b"---\nid: simid01\n---\nid; simid01\nm:1.0 \n",
        b"---\nid: simid01\ntitle: x\n---\nid; simid01\nm:1.0\n",
        b"---\nid: mint0001\n---\nid; simid01\nm:1.0\n",
    ] {
        assert_eq!(super::world::id_value_swap(path, before, after), None);
    }
    assert!(names(&check(&s530_summary(false), &test_keys()), "I1c"));
    let mut known = s530_summary(true);
    let mut other = version(2, "f/j", "manuscript/ch1/b.md");
    other.ident = Some("mint0001".to_owned());
    known.log.push(other);
    assert!(names(&check(&known, &test_keys()), "I1c"));
    let mut entry = s530_summary(true);
    entry.entries = vec![BTreeMap::from([(
        "f/j".to_owned(),
        EntryInfo {
            path: "manuscript/ch1/b.md".to_owned(),
            stamp_c: 1,
            stamp_d: "dddddddd".to_owned(),
            live: None,
            ident: Some("mint0001".to_owned()),
        },
    )])];
    assert!(names(&check(&entry, &test_keys()), "I1c"));
    let mut elsewhere = s530_summary(true);
    elsewhere.batches[0].id_swaps[0].2 = "simid02".to_owned();
    assert!(names(&check(&elsewhere, &test_keys()), "I1c"));
    let mut moved = s530_summary(true);
    moved.batches[0].id_swaps[0].0 = "manuscript/ch1/b.md".to_owned();
    assert!(names(&check(&moved, &test_keys()), "I1c"));
    let mut from = s530_summary(true);
    from.batches[0].id_swaps[0].1 = "mint0002".to_owned();
    assert!(names(&check(&from, &test_keys()), "I1c"));
}

#[test]
fn i1b_catches_a_drop_without_checkpoint_or_kept() {
    let marker = Marker { dev: 0, n: 0 };
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        drops: vec![ExemptDrop {
            op: 0,
            dev: 1,
            markers: BTreeSet::from([marker]),
            cause: super::world::DropCause::Delete,
        }],
        snapshots: vec![
            vec![BTreeSet::new()],
            vec![BTreeSet::from([marker])],
            vec![BTreeSet::new()],
        ],
        checkpoints: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I1b"));
}

#[test]
fn i1b_skips_markers_the_receiver_never_held() {
    let held = Marker { dev: 0, n: 0 };
    let unpushed = Marker { dev: 1, n: 7 };
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        drops: vec![ExemptDrop {
            op: 0,
            dev: 1,
            markers: BTreeSet::from([held, unpushed]),
            cause: super::world::DropCause::Delete,
        }],
        snapshots: vec![vec![BTreeSet::from([held])], vec![BTreeSet::new()]],
        checkpoints: vec![BTreeSet::from([held])],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I1b"));
}

#[test]
fn i1b_excuses_a_marker_the_receiver_itself_dropped() {
    let marker = Marker { dev: 1, n: 2 };
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        drops: vec![
            ExemptDrop {
                op: 0,
                dev: 1,
                markers: BTreeSet::from([marker]),
                cause: super::world::DropCause::ExtBreak,
            },
            ExemptDrop {
                op: 2,
                dev: 0,
                markers: BTreeSet::from([marker]),
                cause: super::world::DropCause::Delete,
            },
        ],
        snapshots: vec![
            vec![BTreeSet::new()],
            vec![BTreeSet::from([marker])],
            vec![BTreeSet::from([marker])],
            vec![BTreeSet::new()],
        ],
        checkpoints: vec![BTreeSet::new()],
        kept: vec![BTreeSet::new()],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I1b"));
}

#[test]
fn i1c_matches_put_back_at_the_disk_spelling() {
    let mut summary = s530_summary(true);
    let path = "manuscript/CH1/a.md";
    summary.batches[0].dropped[0].0 = path.to_owned();
    summary.batches[0].id_swaps[0].0 = path.to_owned();

    summary.insensitive = vec![false];
    assert!(names(&check(&summary, &test_keys()), "I1c"));
    summary.insensitive[0] = true;
    assert!(!names(&check(&summary, &test_keys()), "I1c"));

    let before = b"---\nid: mint0001\n---\nid; simid01\nm:1.0\n";
    let after = b"---\nid: simid01\n---\nid; simid01\nm:1.0 \n";
    assert!(super::world::id_value_swap(path, before, after).is_none());
    summary.batches[0].id_swaps.clear();
    assert!(names(&check(&summary, &test_keys()), "I1c"));
}
