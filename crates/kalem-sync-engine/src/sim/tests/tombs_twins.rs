use super::*;

#[test]
fn i3_tomb_excuses_a_reidentify_at_another_spelling() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene1.md");
    tomb.tomb = true;
    tomb.op = 58;
    tomb.dev = 0;
    let mut rewrite = act(53, 0, "manuscript/CH1/scene1.md");
    rewrite.kalem = false;
    rewrite.key = Some("f/new".to_owned());
    let mut dodge = batch(56, 0);
    dodge.renames.push((
        "manuscript/CH1/scene1.md".to_owned(),
        "manuscript/ch1/scene1-2.md".to_owned(),
    ));
    let mut pushed = put(0, 58, "f/new", "manuscript/ch1/scene1-2.md");
    pushed.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![rewrite],
        batches: vec![dodge],
        puts: vec![pushed],
        insensitive: vec![true],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_respelling_without_an_id_change() {
    let mut tomb = version(1, "f/k", "manuscript/ch1/scene1.md");
    tomb.tomb = true;
    tomb.op = 58;
    tomb.dev = 0;
    let mut rewrite = act(53, 0, "manuscript/CH1/scene1.md");
    rewrite.kalem = false;
    rewrite.key = Some("f/k".to_owned());
    let mut dodge = batch(56, 0);
    dodge.renames.push((
        "manuscript/CH1/scene1.md".to_owned(),
        "manuscript/ch1/scene1-2.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![rewrite],
        batches: vec![dodge],
        insensitive: vec![true],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_respelling_the_engine_never_renamed() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene1.md");
    tomb.tomb = true;
    tomb.op = 58;
    tomb.dev = 0;
    let mut rewrite = act(53, 0, "manuscript/CH1/scene1.md");
    rewrite.kalem = false;
    rewrite.key = Some("f/new".to_owned());
    let mut pushed = put(0, 58, "f/new", "manuscript/ch1/scene1-2.md");
    pushed.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![rewrite],
        puts: vec![pushed],
        insensitive: vec![true],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

fn s391_summary(key: &str, insensitive: bool) -> Summary {
    let mut tomb = version(1, "f/zw4g", "manuscript/CH1/scene3.md");
    tomb.tomb = true;
    tomb.op = 57;
    tomb.dev = 0;
    let mut delete = act(57, 0, "manuscript/ch1/scene3.md");
    delete.deleted = true;
    delete.key = Some(key.to_owned());
    Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![delete],
        insensitive: vec![insensitive],
        ..Default::default()
    }
}

#[test]
fn i3_tomb_links_a_delete_spelled_the_disks_way() {
    let summary = s391_summary("f/zw4g", true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_folded_delete_of_another_key_or_disk() {
    let twin = s391_summary("f/twin", true);
    assert!(names(&check(&twin, &test_keys()), "I3-tomb"));
    let sensitive = s391_summary("f/zw4g", false);
    assert!(names(&check(&sensitive, &test_keys()), "I3-tomb"));
}

fn s392_summary(moved_ident: &str, insensitive: bool) -> Summary {
    let mut tomb = version(1, "f/clgg", "manuscript/CH1/scene3.md");
    tomb.tomb = true;
    tomb.op = 76;
    tomb.dev = 0;
    tomb.ident = Some("yvcvmg49".to_owned());
    let mut moved = act(69, 0, "manuscript/ch1/scene3.txt");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene3.md".to_owned());
    moved.key = Some("f/dh2p".to_owned());
    moved.ident = Some(moved_ident.to_owned());
    let mut create = put(0, 76, "f/dh2p", "manuscript/CH1/scene3.txt");
    create.stored = true;
    Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![moved],
        puts: vec![create],
        insensitive: vec![insensitive],
        ..Default::default()
    }
}

#[test]
fn i3_tomb_links_a_move_out_spelled_the_disks_way() {
    let summary = s392_summary("yvcvmg49", true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_folded_move_of_another_file_or_disk() {
    let other = s392_summary("other000", true);
    assert!(names(&check(&other, &test_keys()), "I3-tomb"));
    let sensitive = s392_summary("yvcvmg49", false);
    assert!(names(&check(&sensitive, &test_keys()), "I3-tomb"));
}

fn s393_summary(oid_bytes: &[u8], insensitive: bool) -> Summary {
    let mut original = version(1, "f/pbbz", "manuscript/ch1/scene0.md");
    original.ident = Some("simid00".to_owned());
    original.blake3 = Some(B3::of(b"scene"));
    let mut shadow = version(2, "f/garg", "Manuscript/ch1/scene0-2.md");
    shadow.dev = 1;
    shadow.blake3 = Some(B3::of(oid_bytes));
    let mut tomb = version(3, "f/garg", "Manuscript/ch1/scene0-2.md");
    tomb.tomb = true;
    tomb.op = 26;
    tomb.dev = 0;
    tomb.base = Some((shadow.stamp_c, shadow.stamp_d.clone()));
    Summary {
        converged: true,
        log: vec![original, shadow, tomb],
        insensitive: vec![insensitive],
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_folded_oid_shadow_of_another_keys_version() {
    let summary = s393_summary(b"scene", true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_an_oid_key_holding_its_own_bytes() {
    let edited = s393_summary(b"scene plus an edit", true);
    assert!(names(&check(&edited, &test_keys()), "I3-tomb"));
    let sensitive = s393_summary(b"scene", false);
    assert!(names(&check(&sensitive, &test_keys()), "I3-tomb"));
}

fn s452_summary(oid_bytes: &[u8], to: &str, op: usize) -> Summary {
    let mut summary = s393_summary(oid_bytes, false);
    let mut placed = batch(op, 0);
    placed
        .renames
        .push(("manuscript/ch1/scene0.md".to_owned(), to.to_owned()));
    summary.batches.push(placed);
    summary
}

#[test]
fn i3_tomb_excuses_an_oid_shadow_the_layout_respelled_into_scope() {
    let summary = s452_summary(b"scene", "manuscript/ch1/scene0-2.md", 20);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_an_oid_shadow_placed_apart_or_edited() {
    for (bytes, to, op) in [
        (&b"scene"[..], "manuscript/ch1/scene0-3.md", 20),
        (&b"scene"[..], "Manuscript/ch1/scene0-2.md", 20),
        (&b"scene"[..], "manuscript/ch1/scene0-2.md", 30),
        (&b"scene plus an edit"[..], "manuscript/ch1/scene0-2.md", 20),
    ] {
        let summary = s452_summary(bytes, to, op);
        assert!(
            names(&check(&summary, &test_keys()), "I3-tomb"),
            "{to} {op}"
        );
    }
}

#[test]
fn i3_tomb_catches_a_respelling_on_a_sensitive_disk() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene1.md");
    tomb.tomb = true;
    tomb.op = 58;
    tomb.dev = 0;
    let mut rewrite = act(53, 0, "manuscript/CH1/scene1.md");
    rewrite.kalem = false;
    rewrite.key = Some("f/new".to_owned());
    let mut dodge = batch(56, 0);
    dodge.renames.push((
        "manuscript/CH1/scene1.md".to_owned(),
        "manuscript/ch1/scene1-2.md".to_owned(),
    ));
    let mut pushed = put(0, 58, "f/new", "manuscript/ch1/scene1-2.md");
    pushed.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![rewrite],
        batches: vec![dodge],
        puts: vec![pushed],
        insensitive: vec![false],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_tombstone_without_an_act() {
    let mut tomb = version(0, "f/k", "manuscript/ch1/a.md");
    tomb.tomb = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_key_change_whose_new_key_never_pushed() {
    let mut tomb = version(1, "f/k1", "research/note7.markdown");
    tomb.tomb = true;
    tomb.op = 9;
    let mut reid = act(3, 0, "research/note7.markdown");
    reid.key = Some("f/k2".to_owned());
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![reid],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_a_key_change_pushed_elsewhere() {
    let mut tomb = version(1, "f/k1", "research/note7.markdown");
    tomb.tomb = true;
    tomb.op = 9;
    let mut reid = act(3, 0, "research/note7.markdown");
    reid.key = Some("f/k2".to_owned());
    let mut pushed = put(1, 5, "f/k2", "research/note8.markdown");
    pushed.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![reid],
        puts: vec![pushed],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_crossing_whose_create_never_landed() {
    let mut tomb = version(1, "f/k1", "research/note7.markdown");
    tomb.tomb = true;
    tomb.op = 9;
    let mut moved = act(3, 0, "research/note7.txt");
    moved.from = Some("research/note7.markdown".to_owned());
    moved.renamed = true;
    moved.key = Some("f/k2".to_owned());
    let failed = put(0, 9, "f/k2", "research/note7.txt");
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![moved],
        puts: vec![failed],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_a_scope_crossing_after_its_create() {
    let mut tomb = version(1, "f/k1", "research/note7.markdown");
    tomb.tomb = true;
    tomb.op = 9;
    let mut moved = act(3, 0, "research/note7.txt");
    moved.from = Some("research/note7.markdown".to_owned());
    moved.renamed = true;
    moved.key = Some("f/k2".to_owned());
    let mut landed = put(0, 9, "f/k2", "research/note7.txt");
    landed.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![moved],
        puts: vec![landed],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_a_dodge_then_claim_crossing() {
    let mut tomb = version(1, "f/qzat", "manuscript/ch1/scene2.md");
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 1;
    let mut moved = act(73, 1, "Manuscript/ch1/scene2.md");
    moved.from = Some("manuscript/ch1/scene2.md".to_owned());
    moved.renamed = true;
    moved.kalem = false;
    moved.key = Some("f/dejy".to_owned());
    let mut dodge = batch(77, 1);
    dodge.renames.push((
        "Manuscript/ch1/scene2.md".to_owned(),
        "Manuscript/ch1/scene2-2.md".to_owned(),
    ));
    let mut created = put(1, 78, "f/h5sj", "Manuscript/ch1/scene2-2.md");
    created.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![moved],
        batches: vec![dodge],
        puts: vec![created],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_move_out_whose_dodge_never_created() {
    let mut tomb = version(1, "f/qzat", "manuscript/ch1/scene2.md");
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 1;
    let mut moved = act(73, 1, "Manuscript/ch1/scene2.md");
    moved.from = Some("manuscript/ch1/scene2.md".to_owned());
    moved.renamed = true;
    moved.kalem = false;
    moved.key = Some("f/dejy".to_owned());
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![moved],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_a_break_then_clobber_chain() {
    let marker = Marker { dev: 0, n: 0 };
    let mut live = version(0, "f/k", "manuscript/ch1/scene0.md");
    live.markers = BTreeSet::from([marker]);
    let mut tomb = version(1, "f/k", "manuscript/ch1/scene0.md");
    tomb.tomb = true;
    tomb.op = 71;
    tomb.dev = 1;
    let mut broke = act(21, 1, "manuscript/ch1/scene0.md");
    broke.kalem = false;
    broke.key = Some("f/new".to_owned());
    broke.ident = Some("simbreak0000".to_owned());
    broke.added = BTreeSet::from([Marker { dev: 1, n: 5 }]);
    let drop = ExemptDrop {
        op: 48,
        dev: 1,
        markers: BTreeSet::from([marker, Marker { dev: 1, n: 5 }]),
        cause: super::world::DropCause::Delete,
    };
    let summary = Summary {
        converged: true,
        log: vec![live, tomb],
        acts: vec![broke],
        drops: vec![drop],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_break_then_clobber_chain_without_the_lineage() {
    let marker = Marker { dev: 0, n: 0 };
    let mut live = version(0, "f/k", "manuscript/ch1/scene0.md");
    live.markers = BTreeSet::from([marker]);
    let mut tomb = version(1, "f/k", "manuscript/ch1/scene0.md");
    tomb.tomb = true;
    tomb.op = 71;
    tomb.dev = 1;
    let mut broke = act(21, 1, "manuscript/ch1/scene0.md");
    broke.kalem = false;
    broke.key = Some("f/new".to_owned());
    broke.added = BTreeSet::from([Marker { dev: 1, n: 5 }]);
    let drop = ExemptDrop {
        op: 48,
        dev: 1,
        markers: BTreeSet::from([Marker { dev: 9, n: 9 }]),
        cause: super::world::DropCause::Delete,
    };
    let summary = Summary {
        converged: true,
        log: vec![live, tomb],
        acts: vec![broke],
        drops: vec![drop],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_break_then_clobber_chain_at_another_path() {
    let marker = Marker { dev: 0, n: 0 };
    let mut live = version(0, "f/k", "manuscript/ch1/scene0.md");
    live.markers = BTreeSet::from([marker]);
    let mut tomb = version(1, "f/k", "manuscript/ch1/scene0.md");
    tomb.tomb = true;
    tomb.op = 71;
    tomb.dev = 1;
    let mut broke = act(21, 1, "manuscript/ch1/scene9.md");
    broke.kalem = false;
    broke.key = Some("f/new".to_owned());
    broke.added = BTreeSet::from([Marker { dev: 1, n: 5 }]);
    let drop = ExemptDrop {
        op: 48,
        dev: 1,
        markers: BTreeSet::from([marker]),
        cause: super::world::DropCause::Delete,
    };
    let summary = Summary {
        converged: true,
        log: vec![live, tomb],
        acts: vec![broke],
        drops: vec![drop],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_break_with_only_an_orphaning_drop() {
    let marker = Marker { dev: 0, n: 0 };
    let mut live = version(0, "f/k", "manuscript/ch1/scene0.md");
    live.markers = BTreeSet::from([marker]);
    let mut tomb = version(1, "f/k", "manuscript/ch1/scene0.md");
    tomb.tomb = true;
    tomb.op = 71;
    tomb.dev = 1;
    let mut broke = act(21, 1, "manuscript/ch1/scene0.md");
    broke.kalem = false;
    broke.key = Some("f/new".to_owned());
    broke.added = BTreeSet::from([Marker { dev: 1, n: 5 }]);
    let drop = ExemptDrop {
        op: 21,
        dev: 1,
        markers: BTreeSet::from([marker]),
        cause: super::world::DropCause::ExtBreak,
    };
    let summary = Summary {
        converged: true,
        log: vec![live, tomb],
        acts: vec![broke],
        drops: vec![drop],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_a_moved_then_clobbered_vanish() {
    let marker = Marker { dev: 1, n: 6 };
    let mut live = version(0, "f/k", "research/note6.md");
    live.markers = BTreeSet::from([marker]);
    let mut tomb = version(1, "f/k", "research/note6.md");
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 0;
    let mut moved = act(66, 0, "manuscript/ch2/moved1.md");
    moved.renamed = true;
    moved.from = Some("research/note6.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut clobber = act(78, 0, "manuscript/ch2/moved1.md");
    clobber.kalem = false;
    clobber.renamed = true;
    clobber.from = Some("manuscript/ch1/scene0.md".to_owned());
    clobber.key = Some("f/other".to_owned());
    let drop = ExemptDrop {
        op: 78,
        dev: 0,
        markers: BTreeSet::from([marker]),
        cause: super::world::DropCause::Delete,
    };
    let summary = Summary {
        converged: true,
        log: vec![live, tomb],
        acts: vec![moved, clobber],
        drops: vec![drop],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_clobber_without_the_user_move() {
    let marker = Marker { dev: 1, n: 6 };
    let mut live = version(0, "f/k", "research/note6.md");
    live.markers = BTreeSet::from([marker]);
    let mut tomb = version(1, "f/k", "research/note6.md");
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 0;
    let mut clobber = act(78, 0, "manuscript/ch2/moved1.md");
    clobber.kalem = false;
    clobber.renamed = true;
    clobber.from = Some("manuscript/ch1/scene0.md".to_owned());
    clobber.key = Some("f/other".to_owned());
    let drop = ExemptDrop {
        op: 78,
        dev: 0,
        markers: BTreeSet::from([marker]),
        cause: super::world::DropCause::Delete,
    };
    let summary = Summary {
        converged: true,
        log: vec![live, tomb],
        acts: vec![clobber],
        drops: vec![drop],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_moved_clobber_without_the_lineage() {
    let marker = Marker { dev: 1, n: 6 };
    let mut live = version(0, "f/k", "research/note6.md");
    live.markers = BTreeSet::from([marker]);
    let mut tomb = version(1, "f/k", "research/note6.md");
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 0;
    let mut moved = act(66, 0, "manuscript/ch2/moved1.md");
    moved.renamed = true;
    moved.from = Some("research/note6.md".to_owned());
    moved.key = Some("f/k".to_owned());
    let mut clobber = act(78, 0, "manuscript/ch2/moved1.md");
    clobber.kalem = false;
    clobber.renamed = true;
    clobber.from = Some("manuscript/ch1/scene0.md".to_owned());
    clobber.key = Some("f/other".to_owned());
    let drop = ExemptDrop {
        op: 78,
        dev: 0,
        markers: BTreeSet::from([Marker { dev: 9, n: 9 }]),
        cause: super::world::DropCause::Delete,
    };
    let summary = Summary {
        converged: true,
        log: vec![live, tomb],
        acts: vec![moved, clobber],
        drops: vec![drop],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

fn s450_summary(mover: &str, clobbered: bool, lineage: bool) -> Summary {
    let marker = Marker { dev: 1, n: 1 };
    let mut live = version(0, "f/k", "manuscript/ch1/scene4.md");
    live.markers = BTreeSet::from([marker]);
    let mut tomb = version(1, "f/k", "manuscript/ch1/scene4.md");
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 2;
    let mut moved = act(52, 2, "manuscript/ch2/moved3.md");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene4.md".to_owned());
    moved.key = Some(mover.to_owned());
    let mut acts = vec![moved];
    let mut drops = Vec::new();
    if clobbered {
        let mut clobber = act(56, 2, "manuscript/ch2/moved3.md");
        clobber.kalem = false;
        clobber.renamed = true;
        clobber.from = Some("manuscript/ch1/scene1.md".to_owned());
        clobber.key = Some("f/other".to_owned());
        acts.push(clobber);
        drops.push(ExemptDrop {
            op: 56,
            dev: 2,
            markers: BTreeSet::from([if lineage {
                marker
            } else {
                Marker { dev: 9, n: 9 }
            }]),
            cause: super::world::DropCause::Delete,
        });
    }
    Summary {
        converged: true,
        log: vec![live, tomb],
        acts,
        drops,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_vanish_moved_and_clobbered_by_another_program() {
    let summary = s450_summary("f/k", true, true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_another_program_s_move_without_a_lineage_clobber() {
    let unclobbered = s450_summary("f/k", false, false);
    assert!(names(&check(&unclobbered, &test_keys()), "I3-tomb"));
    let unrelated = s450_summary("f/k", true, false);
    assert!(names(&check(&unrelated, &test_keys()), "I3-tomb"));
    let other_key = s450_summary("f/third", true, true);
    assert!(names(&check(&other_key, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_a_break_then_move_away_reidentify() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene3.md");
    tomb.tomb = true;
    tomb.op = 23;
    tomb.dev = 0;
    let mut broke = act(14, 0, "manuscript/ch1/scene3.md");
    broke.kalem = false;
    broke.key = Some("f/broken".to_owned());
    broke.broke = true;
    let mut moved = act(15, 0, "trash/scene3.md");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene3.md".to_owned());
    moved.key = Some("f/oid".to_owned());
    let mut create = put(0, 23, "f/new", "trash/scene3.md");
    create.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![broke, moved],
        puts: vec![create],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_move_away_whose_target_never_created() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene3.md");
    tomb.tomb = true;
    tomb.op = 23;
    tomb.dev = 0;
    let mut broke = act(14, 0, "manuscript/ch1/scene3.md");
    broke.kalem = false;
    broke.key = Some("f/broken".to_owned());
    broke.broke = true;
    let mut moved = act(15, 0, "trash/scene3.md");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene3.md".to_owned());
    moved.key = Some("f/oid".to_owned());
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![broke, moved],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_move_away_without_a_break() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene3.md");
    tomb.tomb = true;
    tomb.op = 23;
    tomb.dev = 0;
    let mut moved = act(15, 0, "trash/scene3.md");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some("manuscript/ch1/scene3.md".to_owned());
    moved.key = Some("f/oid".to_owned());
    let mut create = put(0, 23, "f/new", "trash/scene3.md");
    create.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![moved],
        puts: vec![create],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_a_break_then_dodge_reidentify() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene5.md");
    tomb.tomb = true;
    tomb.op = 57;
    tomb.dev = 1;
    let mut broke = act(35, 1, "manuscript/ch1/scene5.md");
    broke.kalem = false;
    broke.key = Some("f/broken".to_owned());
    let mut dodge = batch(40, 1);
    dodge.renames.push((
        "manuscript/ch1/scene5.md".to_owned(),
        "manuscript/ch1/scene5-2.md".to_owned(),
    ));
    let mut create = put(1, 57, "f/new", "manuscript/ch1/scene5-2.md");
    create.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![broke],
        batches: vec![dodge],
        puts: vec![create],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_dodge_whose_target_never_created() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene5.md");
    tomb.tomb = true;
    tomb.op = 57;
    tomb.dev = 1;
    let mut broke = act(35, 1, "manuscript/ch1/scene5.md");
    broke.kalem = false;
    broke.key = Some("f/broken".to_owned());
    let mut dodge = batch(40, 1);
    dodge.renames.push((
        "manuscript/ch1/scene5.md".to_owned(),
        "manuscript/ch1/scene5-2.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![broke],
        batches: vec![dodge],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_dodge_without_a_break() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene5.md");
    tomb.tomb = true;
    tomb.op = 57;
    tomb.dev = 1;
    let mut dodge = batch(40, 1);
    dodge.renames.push((
        "manuscript/ch1/scene5.md".to_owned(),
        "manuscript/ch1/scene5-2.md".to_owned(),
    ));
    let mut create = put(1, 57, "f/new", "manuscript/ch1/scene5-2.md");
    create.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        batches: vec![dodge],
        puts: vec![create],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_a_strip_then_late_create_reidentify() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene1.md");
    tomb.tomb = true;
    tomb.op = 25;
    tomb.dev = 1;
    let mut stripped = act(15, 1, "manuscript/ch1/scene1.md");
    stripped.kalem = false;
    stripped.key = Some("f/stripped".to_owned());
    let mut create = put(1, 39, "f/new", "manuscript/ch1/scene1.md");
    create.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![stripped],
        puts: vec![create],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_strip_whose_file_never_came_back() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene1.md");
    tomb.tomb = true;
    tomb.op = 25;
    tomb.dev = 1;
    let mut stripped = act(15, 1, "manuscript/ch1/scene1.md");
    stripped.kalem = false;
    stripped.key = Some("f/stripped".to_owned());
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![stripped],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_late_create_without_a_break() {
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene1.md");
    tomb.tomb = true;
    tomb.op = 25;
    tomb.dev = 1;
    let mut create = put(1, 39, "f/new", "manuscript/ch1/scene1.md");
    create.stored = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        puts: vec![create],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

fn s451_summary(created: &[Marker], create_path: &str, broken: bool) -> Summary {
    let mut replaced = version(0, "f/old", "manuscript/ch1/scene5.md");
    replaced.markers = BTreeSet::from([Marker { dev: 0, n: 5 }]);
    let mut tomb = version(1, "f/old", "manuscript/ch1/scene5.md");
    tomb.tomb = true;
    tomb.op = 44;
    tomb.dev = 1;
    tomb.base = Some((replaced.stamp_c, replaced.stamp_d.clone()));
    let mut stripped = act(42, 1, "manuscript/ch1/scene5.md");
    stripped.kalem = false;
    stripped.key = Some("f/stripped".to_owned());
    let mut dodge = batch(44, 1);
    dodge.renames.push((
        "manuscript/ch1/scene5.md".to_owned(),
        "manuscript/ch1/scene5-2.md".to_owned(),
    ));
    let mut create = put(1, 58, "f/new", create_path);
    create.stored = true;
    create.markers = created.iter().copied().collect();
    Summary {
        converged: true,
        log: vec![replaced, tomb],
        acts: if broken { vec![stripped] } else { Vec::new() },
        batches: vec![dodge],
        puts: vec![create],
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_dodge_whose_adoption_lands_after_the_tomb() {
    let markers = [Marker { dev: 0, n: 5 }, Marker { dev: 1, n: 7 }];
    let summary = s451_summary(&markers, "manuscript/ch1/scene5-2.md", true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_late_adoption_without_the_replaced_bytes() {
    let without = s451_summary(
        &[Marker { dev: 1, n: 7 }],
        "manuscript/ch1/scene5-2.md",
        true,
    );
    assert!(names(&check(&without, &test_keys()), "I3-tomb"));
    let markers = [Marker { dev: 0, n: 5 }, Marker { dev: 1, n: 7 }];
    let elsewhere = s451_summary(&markers, "manuscript/ch1/scene6.md", true);
    assert!(names(&check(&elsewhere, &test_keys()), "I3-tomb"));
    let unbroken = s451_summary(&markers, "manuscript/ch1/scene5-2.md", false);
    assert!(names(&check(&unbroken, &test_keys()), "I3-tomb"));
}

fn s610_summary(stood: &[u8], lineage: bool, kalem: bool) -> Summary {
    let path = "manuscript/ch2/moved1.md";
    let marker = Marker { dev: 2, n: 0 };
    let mut live = version(0, "f/k", path);
    live.markers = BTreeSet::from([marker]);
    live.blake3 = Some(B3::of(b"born here"));
    live.dev = 2;
    live.op = 57;
    let mut tomb = version(1, "f/k", path);
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 2;
    tomb.base = Some((live.stamp_c, live.stamp_d.clone()));
    let mut clobber = act(71, 2, path);
    clobber.kalem = kalem;
    clobber.renamed = true;
    clobber.from = Some("manuscript/ch1/scene1.md".to_owned());
    clobber.key = Some("f/other".to_owned());
    let drop = ExemptDrop {
        op: 71,
        dev: 2,
        markers: BTreeSet::from([if lineage {
            marker
        } else {
            Marker { dev: 9, n: 9 }
        }]),
        cause: super::world::DropCause::Delete,
    };
    let mut snaps = vec![vec![BTreeMap::new(); 3]; 81];
    snaps[71][2].insert(path.to_owned(), B3::of(stood));
    Summary {
        converged: true,
        log: vec![live, tomb],
        acts: vec![clobber],
        drops: vec![drop],
        hash_snaps: snaps,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_clobber_where_the_file_stood() {
    let summary = s610_summary(b"born here", true, false);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_clobber_of_other_bytes_or_lineage() {
    let other_bytes = s610_summary(b"another file", true, false);
    assert!(names(&check(&other_bytes, &test_keys()), "I3-tomb"));
    let unrelated = s610_summary(b"born here", false, false);
    assert!(names(&check(&unrelated, &test_keys()), "I3-tomb"));
    let command = s610_summary(b"born here", true, true);
    assert!(names(&check(&command, &test_keys()), "I3-tomb"));
}

fn s611_summary(created: &[Marker], create_path: &str, broken: bool, stood: &[u8]) -> Summary {
    let from = "manuscript/ch1/scene1.md";
    let mut replaced = version(0, "f/old", "manuscript/CH1/scene1.md");
    replaced.markers = BTreeSet::from([Marker { dev: 1, n: 0 }]);
    replaced.blake3 = Some(B3::of(b"old bytes"));
    replaced.ident = Some("simid01".to_owned());
    let mut tomb = version(1, "f/old", "manuscript/CH1/scene1.md");
    tomb.tomb = true;
    tomb.op = 45;
    tomb.dev = 0;
    tomb.ident = Some("simid01".to_owned());
    tomb.base = Some((replaced.stamp_c, replaced.stamp_d.clone()));
    let mut acts = Vec::new();
    if broken {
        let mut broke = act(41, 0, from);
        broke.kalem = false;
        broke.key = Some("f/other".to_owned());
        broke.ident = Some("simid02".to_owned());
        acts.push(broke);
    }
    let mut moved = act(42, 0, "manuscript/ch2/moved2.md");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some(from.to_owned());
    moved.key = Some("f/other".to_owned());
    moved.ident = Some("simid02".to_owned());
    acts.push(moved);
    let mut dodge = batch(43, 0);
    dodge.renames.push((
        "manuscript/ch2/moved2.md".to_owned(),
        "manuscript/ch2/moved2-2.md".to_owned(),
    ));
    let mut create = put(0, 80, "f/new", create_path);
    create.stored = true;
    create.markers = created.iter().copied().collect();
    let mut snaps = vec![vec![BTreeMap::new(); 3]; 81];
    snaps[41][0].insert(from.to_owned(), B3::of(stood));
    Summary {
        converged: true,
        log: vec![replaced, tomb],
        acts,
        batches: vec![dodge],
        puts: vec![create],
        hash_snaps: snaps,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_break_moved_away_and_adopted_late() {
    let markers = [Marker { dev: 1, n: 0 }, Marker { dev: 0, n: 12 }];
    let at_target = s611_summary(&markers, "manuscript/ch2/moved2.md", true, b"old bytes");
    assert!(!names(&check(&at_target, &test_keys()), "I3-tomb"));
    let dodged = s611_summary(&markers, "manuscript/ch2/moved2-2.md", true, b"old bytes");
    assert!(!names(&check(&dodged, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_late_adoption_without_the_break_or_bytes() {
    let markers = [Marker { dev: 1, n: 0 }, Marker { dev: 0, n: 12 }];
    let without = s611_summary(
        &[Marker { dev: 0, n: 12 }],
        "manuscript/ch2/moved2.md",
        true,
        b"old bytes",
    );
    assert!(names(&check(&without, &test_keys()), "I3-tomb"));
    let elsewhere = s611_summary(&markers, "manuscript/ch2/moved3.md", true, b"old bytes");
    assert!(names(&check(&elsewhere, &test_keys()), "I3-tomb"));
    let unbroken = s611_summary(&markers, "manuscript/ch2/moved2.md", false, b"old bytes");
    assert!(names(&check(&unbroken, &test_keys()), "I3-tomb"));
    let twin = s611_summary(&markers, "manuscript/ch2/moved2.md", true, b"a twin");
    assert!(names(&check(&twin, &test_keys()), "I3-tomb"));
}

fn s612_summary(copied: &[Marker], standing: bool, stored: bool) -> Summary {
    let path = "manuscript/ch1/scene1.md";
    let marker = Marker { dev: 1, n: 0 };
    let mut other = version(0, "f/other", "manuscript/ch1/scene2.md");
    other.ident = Some("simid02".to_owned());
    let mut replaced = version(1, "f/old", path);
    replaced.markers = BTreeSet::from([marker]);
    replaced.blake3 = Some(B3::of(b"old bytes"));
    replaced.ident = Some("simid01".to_owned());
    let mut tomb = version(2, "f/old", path);
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 1;
    tomb.base = Some((replaced.stamp_c, replaced.stamp_d.clone()));
    let mut rewrite = act(67, 1, path);
    rewrite.kalem = false;
    rewrite.key = Some("f/other".to_owned());
    rewrite.ident = Some("simid02".to_owned());
    let mut dodge = batch(72, 1);
    dodge
        .renames
        .push((path.to_owned(), "manuscript/ch1/scene1-2.md".to_owned()));
    let mut join = batch(80, 1);
    join.copies.push((
        "manuscript/ch1/scene1-2.md".to_owned(),
        copied.iter().copied().collect(),
    ));
    let mut snaps = vec![vec![BTreeMap::new(); 3]; 81];
    snaps[67][1].insert(path.to_owned(), B3::of(b"old bytes"));
    let copies = vec![
        BTreeSet::new(),
        if standing {
            BTreeSet::from([marker, Marker { dev: 1, n: 5 }])
        } else {
            BTreeSet::new()
        },
        BTreeSet::new(),
    ];
    let mut log = vec![replaced, tomb];
    if stored {
        log.insert(0, other);
    }
    Summary {
        converged: true,
        log,
        acts: vec![rewrite],
        batches: vec![dodge, join],
        hash_snaps: snaps,
        copies,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_key_change_joined_into_a_stored_key() {
    let markers = [Marker { dev: 1, n: 0 }, Marker { dev: 1, n: 5 }];
    let summary = s612_summary(&markers, true, true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_key_change_join_without_its_copy() {
    let markers = [Marker { dev: 1, n: 0 }, Marker { dev: 1, n: 5 }];
    let missing = s612_summary(&[Marker { dev: 1, n: 5 }], true, true);
    assert!(names(&check(&missing, &test_keys()), "I3-tomb"));
    let gone = s612_summary(&markers, false, true);
    assert!(names(&check(&gone, &test_keys()), "I3-tomb"));
    let fresh = s612_summary(&markers, true, false);
    assert!(names(&check(&fresh, &test_keys()), "I3-tomb"));
}

fn s650_summary(
    copied: &[Marker],
    stood: &[u8],
    standing: bool,
    stored: bool,
    moved: bool,
) -> Summary {
    let marker = Marker { dev: 0, n: 8 };
    let (dev, path, act_path, act_op) = if moved {
        (2, "trash/note7.markdown", "research/note7.markdown", 41)
    } else {
        (
            0,
            "manuscript/ch1/scene3.md",
            "manuscript/CH1/scene3.md",
            76,
        )
    };
    let mut other = version(0, "f/other", "manuscript/ch1/scene0-2.md");
    other.ident = Some("simbreak0000".to_owned());
    let mut replaced = version(1, "f/old", path);
    replaced.markers = BTreeSet::from([marker]);
    replaced.blake3 = Some(B3::of(b"old bytes"));
    let mut tomb = version(2, "f/old", path);
    tomb.tomb = true;
    tomb.op = 78;
    tomb.dev = dev as u8;
    tomb.base = Some((replaced.stamp_c, replaced.stamp_d.clone()));
    let mut act = act(act_op, dev, act_path);
    act.key = Some("f/other".to_owned());
    let mut snaps = vec![vec![BTreeMap::new(); 3]; 81];
    let mut batches = Vec::new();
    if moved {
        act.renamed = true;
        act.from = Some(path.to_owned());
        snaps[act_op][dev].insert(path.to_owned(), B3::of(stood));
        let mut join = batch(80, dev);
        join.copies
            .push((act_path.to_owned(), copied.iter().copied().collect()));
        batches.push(join);
    } else {
        act.kalem = false;
        act.ident = Some("simbreak0000".to_owned());
        snaps[act_op][dev].insert(act_path.to_owned(), B3::of(stood));
        let mut dodge = batch(77, dev);
        dodge
            .renames
            .push((act_path.to_owned(), "manuscript/ch1/scene3-2.md".to_owned()));
        let mut join = batch(80, dev);
        join.copies.push((
            "manuscript/CH1/scene3-2.md".to_owned(),
            copied.iter().copied().collect(),
        ));
        batches.extend([dodge, join]);
    }
    let mut copies = vec![BTreeSet::new(); 3];
    if standing {
        copies[dev] = BTreeSet::from([marker, Marker { dev: 0, n: 13 }]);
    }
    let mut log = vec![replaced, tomb];
    if stored {
        log.insert(0, other);
    }
    Summary {
        converged: true,
        insensitive: vec![true, false, false],
        log,
        acts: vec![act],
        batches,
        hash_snaps: snaps,
        copies,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_key_change_joined_after_the_tomb() {
    let markers = [Marker { dev: 0, n: 8 }, Marker { dev: 0, n: 13 }];
    let rewrite = s650_summary(&markers, b"old bytes", true, true, false);
    assert!(!names(&check(&rewrite, &test_keys()), "I3-tomb"));
    let moved = s650_summary(&markers, b"old bytes", true, true, true);
    assert!(!names(&check(&moved, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_late_join_without_its_copy_or_bytes() {
    let markers = [Marker { dev: 0, n: 8 }, Marker { dev: 0, n: 13 }];
    for moved in [false, true] {
        let missing = s650_summary(&[Marker { dev: 0, n: 13 }], b"old bytes", true, true, moved);
        assert!(names(&check(&missing, &test_keys()), "I3-tomb"));
        let gone = s650_summary(&markers, b"old bytes", false, true, moved);
        assert!(names(&check(&gone, &test_keys()), "I3-tomb"));
        let fresh = s650_summary(&markers, b"old bytes", true, false, moved);
        assert!(names(&check(&fresh, &test_keys()), "I3-tomb"));
        let twin = s650_summary(&markers, b"a twin", true, true, moved);
        assert!(names(&check(&twin, &test_keys()), "I3-tomb"));
    }
}

fn s651_summary(target: &[u8], standing: bool, broken: bool) -> Summary {
    let path = "manuscript/ch1/scene2.md";
    let onto = "manuscript/ch1/fromtpl5.md";
    let marker = Marker { dev: 1, n: 3 };
    let mut replaced = version(1, "f/old", path);
    replaced.markers = BTreeSet::from([marker]);
    replaced.blake3 = Some(B3::of(b"old bytes"));
    let mut other = version(2, "f/other", onto);
    other.blake3 = Some(B3::of(b"other bytes"));
    let mut tomb = version(3, "f/old", path);
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 1;
    tomb.base = Some((replaced.stamp_c, replaced.stamp_d.clone()));
    let mut broke = act(74, 1, path);
    broke.kalem = false;
    broke.broke = broken;
    broke.key = Some("f/old".to_owned());
    let mut moved = act(75, 1, onto);
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some(path.to_owned());
    moved.key = Some("f/old".to_owned());
    let mut snaps = vec![vec![BTreeMap::new(); 3]; 81];
    snaps[74][1].insert(path.to_owned(), B3::of(b"old bytes"));
    snaps[75][1].insert(onto.to_owned(), B3::of(target));
    let mut held = batch(80, 1);
    held.copies.push((
        onto.to_owned(),
        BTreeSet::from([marker, Marker { dev: 1, n: 9 }]),
    ));
    let mut copies = vec![BTreeSet::new(); 3];
    if standing {
        copies[1] = BTreeSet::from([marker, Marker { dev: 1, n: 9 }]);
    }
    Summary {
        converged: true,
        log: vec![replaced, other, tomb],
        acts: vec![broke, moved],
        batches: vec![held],
        hash_snaps: snaps,
        copies,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_broken_file_moved_onto_another_scene() {
    let summary = s651_summary(b"other bytes", true, true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_broken_move_without_its_copy_or_target() {
    let gone = s651_summary(b"other bytes", false, true);
    assert!(names(&check(&gone, &test_keys()), "I3-tomb"));
    let empty = s651_summary(b"nothing known", true, true);
    assert!(names(&check(&empty, &test_keys()), "I3-tomb"));
    let unbroken = s651_summary(b"other bytes", true, false);
    assert!(names(&check(&unbroken, &test_keys()), "I3-tomb"));
}

fn s652_summary(created: &[Marker], stood: &[u8], broken: bool) -> Summary {
    let spelt = "manuscript/CH1/scene4.md";
    let mut replaced = version(1, "f/old", "manuscript/ch1/scene4.md");
    replaced.markers = BTreeSet::from([Marker { dev: 1, n: 5 }]);
    replaced.blake3 = Some(B3::of(b"old bytes"));
    let mut tomb = version(2, "f/old", "manuscript/ch1/scene4.md");
    tomb.tomb = true;
    tomb.op = 77;
    tomb.dev = 0;
    tomb.base = Some((replaced.stamp_c, replaced.stamp_d.clone()));
    let mut stripped = act(55, 0, spelt);
    stripped.kalem = false;
    stripped.key = Some("f/stripped".to_owned());
    let mut dodge = batch(56, 0);
    dodge
        .renames
        .push((spelt.to_owned(), "manuscript/ch1/scene4-2.md".to_owned()));
    let mut create = put(0, 80, "f/new", "manuscript/ch1/scene4-2.md");
    create.stored = true;
    create.markers = created.iter().copied().collect();
    let mut snaps = vec![vec![BTreeMap::new(); 3]; 81];
    snaps[55][0].insert(spelt.to_owned(), B3::of(stood));
    Summary {
        converged: true,
        insensitive: vec![true, false, false],
        log: vec![replaced, tomb],
        acts: if broken { vec![stripped] } else { Vec::new() },
        batches: vec![dodge],
        puts: vec![create],
        hash_snaps: snaps,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_late_adoption_dodged_from_another_spelling() {
    let markers = [Marker { dev: 1, n: 5 }, Marker { dev: 0, n: 4 }];
    let summary = s652_summary(&markers, b"old bytes", true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_spelt_dodge_without_the_bytes_or_break() {
    let markers = [Marker { dev: 1, n: 5 }, Marker { dev: 0, n: 4 }];
    let without = s652_summary(&[Marker { dev: 0, n: 4 }], b"old bytes", true);
    assert!(names(&check(&without, &test_keys()), "I3-tomb"));
    let twin = s652_summary(&markers, b"a twin", true);
    assert!(names(&check(&twin, &test_keys()), "I3-tomb"));
    let unbroken = s652_summary(&markers, b"old bytes", false);
    assert!(names(&check(&unbroken, &test_keys()), "I3-tomb"));
}

fn s653_summary(moved: &[u8], created: &[Marker]) -> Summary {
    let from = "manuscript/ch1/scene3.md";
    let to = "manuscript/ch1/scene3.txt";
    let mut replaced = version(1, "f/old", "manuscript/CH1/scene3.md");
    replaced.markers = BTreeSet::from([Marker { dev: 0, n: 5 }]);
    replaced.blake3 = Some(B3::of(b"base bytes"));
    replaced.ident = Some("simid03".to_owned());
    let mut tomb = version(2, "f/old", "manuscript/CH1/scene3.md");
    tomb.tomb = true;
    tomb.op = 58;
    tomb.dev = 0;
    tomb.ident = Some("simid03".to_owned());
    tomb.base = Some((replaced.stamp_c, replaced.stamp_d.clone()));
    let mut crossing = act(51, 0, to);
    crossing.kalem = false;
    crossing.renamed = true;
    crossing.from = Some(from.to_owned());
    crossing.key = Some("f/txt".to_owned());
    crossing.ident = Some("simid03".to_owned());
    let mut create = put(0, 80, "f/txt", to);
    create.stored = true;
    create.markers = created.iter().copied().collect();
    let mut snaps = vec![vec![BTreeMap::new(); 3]; 81];
    snaps[51][0].insert(from.to_owned(), B3::of(moved));
    Summary {
        converged: true,
        insensitive: vec![true, false, false],
        log: vec![replaced, tomb],
        acts: vec![crossing],
        puts: vec![create],
        hash_snaps: snaps,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_an_unpaired_scope_crossing_created_late() {
    let markers = [Marker { dev: 0, n: 5 }, Marker { dev: 0, n: 7 }];
    let summary = s653_summary(b"edited bytes", &markers);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_paired_crossing_sent_before_its_create() {
    let markers = [Marker { dev: 0, n: 5 }, Marker { dev: 0, n: 7 }];
    let paired = s653_summary(b"base bytes", &markers);
    assert!(names(&check(&paired, &test_keys()), "I3-tomb"));
    let without = s653_summary(b"edited bytes", &[Marker { dev: 0, n: 7 }]);
    assert!(names(&check(&without, &test_keys()), "I3-tomb"));
}

fn s655_summary(stood: &[u8], lineage: bool) -> Summary {
    let path = "manuscript/ch1/scene2.md";
    let onto = "manuscript/ch2/moved0.md";
    let marker = Marker { dev: 1, n: 1 };
    let mut live = version(1, "f/k", path);
    live.markers = BTreeSet::from([marker]);
    live.blake3 = Some(B3::of(b"moved bytes"));
    let mut tomb = version(2, "f/k", path);
    tomb.tomb = true;
    tomb.op = 57;
    tomb.dev = 2;
    tomb.base = Some((live.stamp_c, live.stamp_d.clone()));
    let mut moved = act(53, 2, onto);
    moved.renamed = true;
    moved.from = Some(path.to_owned());
    moved.key = Some("f/k".to_owned());
    let mut copy = act(55, 2, onto);
    copy.kalem = false;
    copy.key = Some("f/other".to_owned());
    let drop = ExemptDrop {
        op: 55,
        dev: 2,
        markers: BTreeSet::from([if lineage {
            marker
        } else {
            Marker { dev: 9, n: 9 }
        }]),
        cause: super::world::DropCause::Delete,
    };
    let mut snaps = vec![vec![BTreeMap::new(); 3]; 81];
    snaps[55][2].insert(onto.to_owned(), B3::of(stood));
    Summary {
        converged: true,
        log: vec![live, tomb],
        acts: vec![moved, copy],
        drops: vec![drop],
        hash_snaps: snaps,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_move_copied_over_by_another_program() {
    let summary = s655_summary(b"moved bytes", true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_copy_over_other_bytes_or_lineage() {
    let other_bytes = s655_summary(b"another file", true);
    assert!(names(&check(&other_bytes, &test_keys()), "I3-tomb"));
    let unrelated = s655_summary(b"moved bytes", false);
    assert!(names(&check(&unrelated, &test_keys()), "I3-tomb"));
}

fn s654_summary(before: &[u8], created: &[Marker], recorded: bool) -> Summary {
    let path = "Manuscript/ch1/scene0-2.md";
    let adopted = "manuscript/CH1/scene0-2.md";
    let mut replaced = version(1, "f/oid", path);
    replaced.markers = BTreeSet::from([Marker { dev: 0, n: 0 }, Marker { dev: 1, n: 2 }]);
    replaced.blake3 = Some(B3::of(b"received bytes"));
    let mut tomb = version(2, "f/oid", path);
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 0;
    tomb.base = Some((replaced.stamp_c, replaced.stamp_d.clone()));
    let mut create = put(0, 80, "f/new", adopted);
    create.stored = true;
    create.markers = created.iter().copied().collect();
    let adoptions = if recorded {
        vec![super::world::AdoptionSeen {
            op: 80,
            dev: 0,
            path: adopted.to_owned(),
            before: B3::of(before),
        }]
    } else {
        Vec::new()
    };
    Summary {
        converged: true,
        insensitive: vec![true, false, false],
        log: vec![replaced, tomb],
        puts: vec![create],
        adoptions,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_an_opaque_key_adopted_into_a_new_key() {
    let markers = [Marker { dev: 0, n: 0 }, Marker { dev: 1, n: 2 }];
    let summary = s654_summary(b"received bytes", &markers, true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_an_opaque_tomb_without_its_adoption_or_markers() {
    let markers = [Marker { dev: 0, n: 0 }, Marker { dev: 1, n: 2 }];
    let unrecorded = s654_summary(b"received bytes", &markers, false);
    assert!(names(&check(&unrecorded, &test_keys()), "I3-tomb"));
    let other = s654_summary(b"another file", &markers, true);
    assert!(names(&check(&other, &test_keys()), "I3-tomb"));
    let without = s654_summary(b"received bytes", &[Marker { dev: 1, n: 2 }], true);
    assert!(names(&check(&without, &test_keys()), "I3-tomb"));
}

fn s656_summary(
    adopt_path: &str,
    before: &[u8],
    edited: bool,
    opaque: bool,
    id_line: Option<&str>,
) -> Summary {
    let path = "manuscript/ch1/scene4-2.md";
    let mut received = version(1, "f/oid", path);
    received.blake3 = Some(B3::of(b"received bytes"));
    if !opaque {
        received.ident = Some("simid04".to_owned());
    }
    let mut placed = batch(32, 2);
    placed.writes.push((
        path.to_owned(),
        B3::of(b"received bytes"),
        id_line.map(str::to_owned),
    ));
    let mut folder = act(63, 2, "manuscript/CH1");
    folder.renamed = true;
    folder.folder = true;
    folder.from = Some("manuscript/ch1".to_owned());
    let mut acts = vec![folder];
    if edited {
        acts.insert(0, act(60, 2, path));
    }
    Summary {
        converged: true,
        log: vec![received],
        acts,
        batches: vec![placed],
        adoptions: vec![super::world::AdoptionSeen {
            op: 63,
            dev: 2,
            path: adopt_path.to_owned(),
            before: B3::of(before),
        }],
        ..Default::default()
    }
}

#[test]
fn i4_opaque_catches_an_adoption_after_a_case_only_folder_move() {
    let moved = s656_summary(
        "manuscript/CH1/scene4-2.md",
        b"received bytes",
        false,
        true,
        None,
    );
    assert!(names(&check(&moved, &test_keys()), "I4-opaque"));
}

#[test]
fn i4_opaque_passes_an_adoption_after_an_edit_or_of_other_bytes() {
    let edited = s656_summary(
        "manuscript/CH1/scene4-2.md",
        b"received bytes",
        true,
        true,
        None,
    );
    assert!(!names(&check(&edited, &test_keys()), "I4-opaque"));
    let other = s656_summary(
        "manuscript/CH1/scene4-2.md",
        b"another file",
        false,
        true,
        None,
    );
    assert!(!names(&check(&other, &test_keys()), "I4-opaque"));
    let elsewhere = s656_summary(
        "manuscript/CH1/scene5.md",
        b"received bytes",
        false,
        true,
        None,
    );
    assert!(!names(&check(&elsewhere, &test_keys()), "I4-opaque"));
    let identified = s656_summary(
        "manuscript/CH1/scene4-2.md",
        b"received bytes",
        false,
        false,
        Some("simid04"),
    );
    assert!(!names(&check(&identified, &test_keys()), "I4-opaque"));
    let pasted = s656_summary(
        "manuscript/CH1/scene4-2.md",
        b"received bytes",
        false,
        true,
        Some("simid01"),
    );
    assert!(!names(&check(&pasted, &test_keys()), "I4-opaque"));
}

fn s690_summary(created: &[Marker], late: bool) -> Summary {
    let path = "manuscript/ch1/scene5.md";
    let dodged = "manuscript/ch1/scene5-2.md";
    let mut replaced = version(0, "f/old", path);
    replaced.markers = BTreeSet::from([Marker { dev: 0, n: 2 }]);
    replaced.blake3 = Some(B3::of(b"old bytes"));
    let mut tomb = version(2, "f/old", path);
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 1;
    tomb.base = Some((replaced.stamp_c, replaced.stamp_d.clone()));
    let mut stored = version(if late { 3 } else { 1 }, "f/new", dodged);
    stored.dev = 1;
    stored.op = if late { 80 } else { 77 };
    stored.markers = created.iter().copied().collect();
    let mut rewrite = act(76, 1, path);
    rewrite.kalem = false;
    rewrite.key = Some("f/rewrite".to_owned());
    rewrite.added = BTreeSet::from([Marker { dev: 1, n: 10 }]);
    let mut dodge = batch(76, 1);
    dodge.renames.push((path.to_owned(), dodged.to_owned()));
    let mut create = put(1, stored.op, "f/new", dodged);
    create.stored = true;
    create.stamp_c = stored.stamp_c;
    create.stamp_d = stored.stamp_d.clone();
    create.markers = created.iter().copied().collect();
    let mut snaps = vec![vec![BTreeMap::new(); 3]; 81];
    snaps[76][1].insert(path.to_owned(), B3::of(b"old bytes"));
    let mut log = vec![replaced, tomb];
    if late {
        log.push(stored);
    } else {
        log.insert(1, stored);
    }
    Summary {
        converged: true,
        log,
        acts: vec![rewrite],
        batches: vec![dodge],
        puts: vec![create],
        hash_snaps: snaps,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_rewrite_dodged_in_its_own_op() {
    let markers = [Marker { dev: 0, n: 2 }, Marker { dev: 1, n: 10 }];
    let summary = s690_summary(&markers, false);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_same_op_dodge_without_the_act_or_the_bytes() {
    let without_act = s690_summary(&[Marker { dev: 0, n: 2 }], false);
    assert!(names(&check(&without_act, &test_keys()), "I3-tomb"));
    let without_old = s690_summary(&[Marker { dev: 1, n: 10 }], false);
    assert!(names(&check(&without_old, &test_keys()), "I3-tomb"));
    let markers = [Marker { dev: 0, n: 2 }, Marker { dev: 1, n: 10 }];
    let late = s690_summary(&markers, true);
    assert!(names(&check(&late, &test_keys()), "I3-tomb"));
}

fn s691_summary(chained: bool, late: bool) -> Summary {
    let path = "manuscript/ch1/scene4.md";
    let out = "Manuscript/ch1/scene4.md";
    let first = "Manuscript/ch1/scene4-2.md";
    let end = "Manuscript/ch1/scene4-2-2.md";
    let mut replaced = version(0, "f/old", path);
    replaced.ident = Some("simid04".to_owned());
    replaced.markers = BTreeSet::from([Marker { dev: 1, n: 1 }]);
    let mut tomb = version(2, "f/old", path);
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 1;
    tomb.ident = Some("simid04".to_owned());
    tomb.base = Some((replaced.stamp_c, replaced.stamp_d.clone()));
    let mut stored = version(if late { 3 } else { 1 }, "f/oid-end", end);
    stored.dev = 1;
    stored.op = 80;
    let mut crossing = act(55, 1, out);
    crossing.kalem = false;
    crossing.renamed = true;
    crossing.from = Some(path.to_owned());
    crossing.key = Some("f/oid-out".to_owned());
    crossing.ident = Some("simid04".to_owned());
    let mut dodge = batch(70, 1);
    dodge.renames.push((out.to_owned(), first.to_owned()));
    let mut again = batch(80, 1);
    let start = if chained {
        first
    } else {
        "Manuscript/ch1/other.md"
    };
    again.renames.push((start.to_owned(), end.to_owned()));
    let mut create = put(1, 80, "f/oid-end", end);
    create.stored = true;
    create.stamp_c = stored.stamp_c;
    create.stamp_d = stored.stamp_d.clone();
    let mut log = vec![replaced, tomb];
    if late {
        log.push(stored);
    } else {
        log.insert(1, stored);
    }
    Summary {
        converged: true,
        log,
        acts: vec![crossing],
        batches: vec![dodge, again],
        puts: vec![create],
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_crossing_created_down_a_dodge_chain() {
    let summary = s691_summary(true, false);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_broken_dodge_chain_or_a_late_create() {
    let broken = s691_summary(false, false);
    assert!(names(&check(&broken, &test_keys()), "I3-tomb"));
    let late = s691_summary(true, true);
    assert!(names(&check(&late, &test_keys()), "I3-tomb"));
}

fn s692_summary(target: &[u8], pushed_key: &str, pushed: &[Marker], broken: bool) -> Summary {
    let path = "manuscript/ch1/scene3.md";
    let onto = "manuscript/ch2/moved2.md";
    let mut replaced = version(0, "f/old", path);
    replaced.markers = BTreeSet::from([Marker { dev: 0, n: 1 }, Marker { dev: 0, n: 3 }]);
    replaced.blake3 = Some(B3::of(b"old bytes"));
    let mut other = version(1, "f/other", onto);
    other.blake3 = Some(B3::of(b"other bytes"));
    let mut tomb = version(2, "f/old", path);
    tomb.tomb = true;
    tomb.op = 80;
    tomb.dev = 1;
    tomb.base = Some((replaced.stamp_c, replaced.stamp_d.clone()));
    let mut stripped = act(45, 1, path);
    stripped.kalem = false;
    stripped.key = Some("f/stripped".to_owned());
    let mut moved = act(46, 1, onto);
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some(path.to_owned());
    moved.key = Some("f/moved".to_owned());
    let mut push = put(1, 80, pushed_key, onto);
    push.stored = true;
    push.base = Some((other.stamp_c, other.stamp_d.clone()));
    push.markers = pushed.iter().copied().collect();
    let mut snaps = vec![vec![BTreeMap::new(); 3]; 81];
    snaps[45][1].insert(path.to_owned(), B3::of(b"old bytes"));
    snaps[46][1].insert(onto.to_owned(), B3::of(target));
    Summary {
        converged: true,
        log: vec![replaced, other, tomb],
        acts: if broken {
            vec![stripped, moved]
        } else {
            vec![moved]
        },
        puts: vec![push],
        hash_snaps: snaps,
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_stripped_file_moved_onto_another_scene_and_pushed() {
    let markers = [
        Marker { dev: 0, n: 1 },
        Marker { dev: 0, n: 3 },
        Marker { dev: 1, n: 9 },
    ];
    let summary = s692_summary(b"other bytes", "f/other", &markers, true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_moved_push_without_its_bytes_key_or_break() {
    let markers = [
        Marker { dev: 0, n: 1 },
        Marker { dev: 0, n: 3 },
        Marker { dev: 1, n: 9 },
    ];
    let without = s692_summary(b"other bytes", "f/other", &[Marker { dev: 0, n: 1 }], true);
    assert!(names(&check(&without, &test_keys()), "I3-tomb"));
    let third = s692_summary(b"other bytes", "f/third", &markers, true);
    assert!(names(&check(&third, &test_keys()), "I3-tomb"));
    let empty = s692_summary(b"nothing known", "f/other", &markers, true);
    assert!(names(&check(&empty, &test_keys()), "I3-tomb"));
    let unbroken = s692_summary(b"other bytes", "f/other", &markers, false);
    assert!(names(&check(&unbroken, &test_keys()), "I3-tomb"));
}

fn s694_summary(op: usize, written: &str, bytes: &[u8]) -> Summary {
    let file = b"---\nid: simid03\n---\n";
    let mut live = BTreeMap::new();
    live.insert("manuscript/ch1/scene3.md".to_owned(), file.to_vec());
    live.insert("manuscript/ch2/moved2.md".to_owned(), file.to_vec());
    let mut snaps = vec![vec![BTreeMap::new()]; 82];
    for (index, snap) in snaps.iter_mut().enumerate() {
        snap[0].insert("manuscript/ch1/scene3.md".to_owned(), "simid03".to_owned());
        if index > 71 {
            snap[0].insert("manuscript/ch2/moved2.md".to_owned(), "simid03".to_owned());
        }
    }
    let mut applied = batch(op, 0);
    applied
        .writes
        .push((written.to_owned(), B3::of(bytes), None));
    Summary {
        converged: true,
        live: vec![live],
        batches: vec![applied],
        ident_snaps: snaps,
        locked: vec![BTreeSet::from(["manuscript/ch1/scene3.md".to_owned()])],
        ..Default::default()
    }
}

#[test]
fn i4_excuses_a_locked_twin_whose_writes_never_landed() {
    let file = b"---\nid: simid03\n---\n";
    let refused = s694_summary(75, "manuscript/ch1/scene3.md", b"the vault's newer bytes");
    assert!(!names(&check(&refused, &test_keys()), "I4"));
    let earlier = s694_summary(5, "manuscript/ch2/moved2.md", file);
    assert!(!names(&check(&earlier, &test_keys()), "I4"));
}

#[test]
fn i4_excuses_a_locked_twin_whose_holder_got_its_own_version() {
    let file = b"---\nid: simid03\n---\n";
    let mut refreshed = s694_summary(75, "manuscript/ch2/moved2.md", file);
    refreshed.batches[0].dropped.push((
        "manuscript/ch2/moved2.md".to_owned(),
        B3::of(b"---\nid: simid03\n---\nolder\n"),
        BTreeSet::new(),
        Some("simid03".to_owned()),
    ));
    assert!(!names(&check(&refreshed, &test_keys()), "I4"));
}

#[test]
fn i4_catches_a_locked_twin_written_after_it_formed() {
    let file = b"---\nid: simid03\n---\n";
    let landed = s694_summary(75, "manuscript/ch2/moved2.md", file);
    assert!(names(&check(&landed, &test_keys()), "I4"));
    let mut over_other = s694_summary(75, "manuscript/ch2/moved2.md", file);
    over_other.batches[0].dropped.push((
        "manuscript/ch2/moved2.md".to_owned(),
        B3::of(b"---\nid: simid07\n---\n"),
        BTreeSet::new(),
        Some("simid07".to_owned()),
    ));
    assert!(names(&check(&over_other, &test_keys()), "I4"));
}

#[test]
fn i3_tomb_catches_a_tomb_with_only_an_edit() {
    let mut tomb = version(1, "f/k", "manuscript/ch1/a.md");
    tomb.tomb = true;
    tomb.op = 9;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![act(5, 0, "manuscript/ch1/a.md")],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_tomb_with_only_an_unrelated_batch() {
    let mut tomb = version(1, "f/k", "manuscript/ch1/a.md");
    tomb.tomb = true;
    tomb.op = 9;
    let mut other = batch(4, 0);
    other.copies.push((
        "manuscript/ch1/other.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 1 }]),
    ));
    other.writes.push((
        "manuscript/ch1/wrote.md".to_owned(),
        crate::model::B3::of(b"wrote"),
        None,
    ));
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        batches: vec![other],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_tomb_with_only_a_keep_them_answer() {
    let mut tomb = version(1, "f/k", "manuscript/ch1/a.md");
    tomb.tomb = true;
    tomb.op = 9;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        answers: vec![super::world::AnswerSeen {
            op: 3,
            dev: 0,
            ask: super::world::AskKind::Bulk,
            choice: crate::engine::Choice::KeepThem,
            keys: Vec::new(),
        }],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_a_tomb_with_only_an_external_break() {
    let mut tomb = version(1, "f/k", "manuscript/ch1/a.md");
    tomb.tomb = true;
    tomb.op = 9;
    let mut broke = act(5, 0, "manuscript/ch1/a.md");
    broke.kalem = false;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![broke],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_a_tomb_behind_a_writer_delete() {
    let mut tomb = version(1, "f/k", "manuscript/ch1/a.md");
    tomb.tomb = true;
    tomb.op = 9;
    let mut gone = act(5, 0, "manuscript/ch1/a.md");
    gone.deleted = true;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![gone],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_a_merge_loser_s_tomb() {
    let mut tomb = version(1, "f/k", "manuscript/ch1/a.md");
    tomb.tomb = true;
    tomb.op = 9;
    let mut merge = batch(4, 0);
    merge.copies.push((
        "manuscript/ch1/a.md".to_owned(),
        BTreeSet::from([Marker { dev: 0, n: 0 }]),
    ));
    merge.writes.push((
        "manuscript/ch1/b.md".to_owned(),
        crate::model::B3::of(b"winner"),
        None,
    ));
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        batches: vec![merge],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_a_tomb_behind_use_this() {
    let mut tomb = version(1, "f/k", "manuscript/ch1/a.md");
    tomb.tomb = true;
    tomb.op = 9;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        answers: vec![super::world::AnswerSeen {
            op: 3,
            dev: 0,
            ask: super::world::AskKind::FirstSync,
            choice: crate::engine::Choice::UseThis,
            keys: Vec::new(),
        }],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_excuses_an_external_delete_confirmed_by_two_scans() {
    let mut tomb = version(1, "f/k", "manuscript/ch1/a.md");
    tomb.tomb = true;
    tomb.op = 9;
    let mut gone = act(5, 0, "manuscript/ch1/a.md");
    gone.deleted = true;
    gone.kalem = false;
    let summary = Summary {
        converged: true,
        log: vec![tomb],
        acts: vec![gone],
        scans: vec![
            super::world::ScanSeen {
                op: 6,
                dev: 0,
                at: 0,
                files: BTreeSet::new(),
                complete: true,
            },
            super::world::ScanSeen {
                op: 7,
                dev: 0,
                at: 0,
                files: BTreeSet::new(),
                complete: true,
            },
        ],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i4_catches_ident_twins() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/a.md".to_owned(),
        b"---\nid: abcdefgh\n---\n".to_vec(),
    );
    live.insert(
        "manuscript/ch1/b.md".to_owned(),
        b"---\nid: abcdefgh\n---\n".to_vec(),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I4"));
}

#[test]
fn i4_excuses_a_locked_twin_the_engine_never_wrote() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/scene3.md".to_owned(),
        b"---\nid: simid03\n---\n".to_vec(),
    );
    live.insert(
        "manuscript/ch2/moved2.md".to_owned(),
        b"---\nid: simid03\n---\n".to_vec(),
    );
    let summary = Summary {
        converged: true,
        live: vec![live],
        locked: vec![BTreeSet::from(["manuscript/ch1/scene3.md".to_owned()])],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I4"));
}

#[test]
fn i4_catches_a_locked_twin_the_engine_wrote() {
    let mut live = BTreeMap::new();
    live.insert(
        "manuscript/ch1/scene3.md".to_owned(),
        b"---\nid: simid03\n---\n".to_vec(),
    );
    live.insert(
        "manuscript/ch2/moved2.md".to_owned(),
        b"---\nid: simid03\n---\n".to_vec(),
    );
    let mut applied = batch(0, 0);
    applied.writes.push((
        "manuscript/ch2/moved2.md".to_owned(),
        B3::of(b"---\nid: simid03\n---\n"),
        None,
    ));
    let summary = Summary {
        converged: true,
        live: vec![live],
        batches: vec![applied],
        locked: vec![BTreeSet::from(["manuscript/ch1/scene3.md".to_owned()])],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I4"));
}

#[test]
fn i4_reid_catches_an_uncaused_reid() {
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch1/a.md".to_owned(), "idone111".to_owned());
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch1/a.md".to_owned(), "idtwo222".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I4-reid"));
}

#[test]
fn i4_reid_excuses_a_folder_merge_survivor() {
    let mut before = BTreeMap::new();
    before.insert(
        "manuscript/CH1/scene0.md".to_owned(),
        "simid00xx".to_owned(),
    );
    before.insert("manuscript/ch1/scene0.md".to_owned(), "d18w6z8k".to_owned());
    let mut after = BTreeMap::new();
    after.insert("manuscript/CH1/scene0.md".to_owned(), "d18w6z8k".to_owned());
    let mut merge = act(0, 0, "manuscript/CH1");
    merge.from = Some("manuscript/ch1".to_owned());
    merge.renamed = true;
    merge.folder = true;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        ident_snaps: vec![vec![before], vec![after]],
        acts: vec![merge],
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "I4-reid"),
        "a folder merge survivor keeps its cause"
    );
}

#[test]
fn i4_reid_excuses_a_rotation_landing_at_the_same_fold() {
    let mut before = BTreeMap::new();
    before.insert(
        "manuscript/CH1/scene4.md".to_owned(),
        "simid04xx".to_owned(),
    );
    let mut after = BTreeMap::new();
    after.insert(
        "manuscript/CH1/scene4.md".to_owned(),
        "simid02xx".to_owned(),
    );
    let mut rotation = batch(0, 0);
    rotation.renames.push((
        "manuscript/CH1/scene4.md".to_owned(),
        "manuscript/ch1/scene4.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![rotation],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I4-reid"));
}

#[test]
fn i4_reid_excuses_a_write_landing_at_the_same_fold() {
    let mut before = BTreeMap::new();
    before.insert(
        "manuscript/CH1/scene4.md".to_owned(),
        "simid04xx".to_owned(),
    );
    let mut after = BTreeMap::new();
    after.insert(
        "manuscript/CH1/scene4.md".to_owned(),
        "simid02xx".to_owned(),
    );
    let mut landed = batch(0, 0);
    landed.writes.push((
        "manuscript/ch1/scene4.md".to_owned(),
        crate::model::B3::of(b"scene"),
        None,
    ));
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![landed],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I4-reid"));
}

#[test]
fn i4_reid_catches_a_rotation_landing_at_another_fold() {
    let mut before = BTreeMap::new();
    before.insert(
        "manuscript/CH1/scene4.md".to_owned(),
        "simid04xx".to_owned(),
    );
    let mut after = BTreeMap::new();
    after.insert(
        "manuscript/CH1/scene4.md".to_owned(),
        "simid02xx".to_owned(),
    );
    let mut rotation = batch(0, 0);
    rotation.renames.push((
        "manuscript/CH1/scene4.md".to_owned(),
        "manuscript/ch1/other.md".to_owned(),
    ));
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![rotation],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I4-reid"));
}

#[test]
fn i4_reid_catches_an_uncaused_reid_at_a_respelled_path() {
    let mut before = BTreeMap::new();
    before.insert(
        "manuscript/CH1/scene4.md".to_owned(),
        "simid04xx".to_owned(),
    );
    let mut after = BTreeMap::new();
    after.insert(
        "manuscript/CH1/scene4.md".to_owned(),
        "simid02xx".to_owned(),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I4-reid"));
}

#[test]
fn i4_reid_excuses_a_twin_loser_reid() {
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch2/moved1.md".to_owned(), "simid04".to_owned());
    before.insert("manuscript/CH1/scene4.md".to_owned(), "simid04".to_owned());
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch2/moved1.md".to_owned(), "kpvtbm8w".to_owned());
    after.insert(
        "manuscript/ch2/moved0-2.md".to_owned(),
        "simid04".to_owned(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/u3br".to_owned(),
        EntryInfo {
            path: "manuscript/ch2/moved0-2.md".to_owned(),
            stamp_c: 73,
            stamp_d: "dddddddd".to_owned(),
            live: None,
            ident: Some("simid04".to_owned()),
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        entries: vec![entries],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &test_keys()), "I4-reid"));
}

#[test]
fn i4_reid_catches_a_reid_of_the_entry_holder() {
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch2/moved1.md".to_owned(), "simid04".to_owned());
    before.insert("manuscript/CH1/scene4.md".to_owned(), "simid04".to_owned());
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch2/moved1.md".to_owned(), "kpvtbm8w".to_owned());
    after.insert(
        "manuscript/ch2/moved0-2.md".to_owned(),
        "simid04".to_owned(),
    );
    let mut entries = BTreeMap::new();
    entries.insert(
        "f/u3br".to_owned(),
        EntryInfo {
            path: "manuscript/ch2/moved1.md".to_owned(),
            stamp_c: 73,
            stamp_d: "dddddddd".to_owned(),
            live: None,
            ident: Some("simid04".to_owned()),
        },
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        entries: vec![entries],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I4-reid"));
}

#[test]
fn i4_reid_excuses_a_twin_loser_reid_before_its_entry_arrived() {
    let keys = test_keys();
    let old_key = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid01"));
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch1/scene1.md".to_owned(), "simid01".to_owned());
    before.insert("manuscript/CH1/scene1.md".to_owned(), "simid01".to_owned());
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch1/scene1.md".to_owned(), "ysevgb7r".to_owned());
    after.insert("manuscript/CH1/scene1.md".to_owned(), "simid01".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        old_key.clone(),
        EntryInfo {
            path: "manuscript/ch1/scene1.md".to_owned(),
            stamp_c: 84,
            stamp_d: "dddddddd".to_owned(),
            live: None,
            ident: Some("simid01".to_owned()),
        },
    );
    let mut flip = batch(0, 0);
    flip.entries.insert(
        "manuscript/CH1/scene1.md".to_owned(),
        (old_key, 71, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![flip],
        entries: vec![entries],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &keys), "I4-reid"));
}

#[test]
fn i4_reid_catches_a_twin_loser_reid_of_the_flip_time_holder() {
    let keys = test_keys();
    let old_key = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid01"));
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch1/scene1.md".to_owned(), "simid01".to_owned());
    before.insert("manuscript/CH1/scene1.md".to_owned(), "simid01".to_owned());
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch1/scene1.md".to_owned(), "ysevgb7r".to_owned());
    after.insert("manuscript/CH1/scene1.md".to_owned(), "simid01".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        old_key.clone(),
        EntryInfo {
            path: "manuscript/ch1/scene1.md".to_owned(),
            stamp_c: 84,
            stamp_d: "dddddddd".to_owned(),
            live: None,
            ident: Some("simid01".to_owned()),
        },
    );
    let mut flip = batch(0, 0);
    flip.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        (old_key, 71, "dddddddd".to_owned()),
    );
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![flip],
        entries: vec![entries],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &keys), "I4-reid"));
}

#[test]
fn i4_reid_excuses_a_holder_whose_entry_moved_without_a_batch() {
    let keys = test_keys();
    let old_key = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid01"));
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch1/scene1.md".to_owned(), "simid01".to_owned());
    before.insert("manuscript/CH1/scene1.md".to_owned(), "simid01".to_owned());
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch1/scene1.md".to_owned(), "ysevgb7r".to_owned());
    after.insert("manuscript/CH1/scene1.md".to_owned(), "simid01".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        old_key.clone(),
        EntryInfo {
            path: "manuscript/ch1/scene1.md".to_owned(),
            stamp_c: 84,
            stamp_d: "dddddddd".to_owned(),
            live: None,
            ident: Some("simid01".to_owned()),
        },
    );
    let mut flip = batch(0, 0);
    flip.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        (old_key.clone(), 71, "dddddddd".to_owned()),
    );
    let mut pushed = put(0, 0, &old_key, "manuscript/CH1/scene1.md");
    pushed.stored = true;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![flip],
        puts: vec![pushed],
        entries: vec![entries],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(!names(&check(&summary, &keys), "I4-reid"));
}

#[test]
fn i4_reid_catches_a_holder_moved_only_by_an_edit() {
    let keys = test_keys();
    let old_key = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid01"));
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch1/scene1.md".to_owned(), "simid01".to_owned());
    before.insert("manuscript/CH1/scene1.md".to_owned(), "simid01".to_owned());
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch1/scene1.md".to_owned(), "ysevgb7r".to_owned());
    after.insert("manuscript/CH1/scene1.md".to_owned(), "simid01".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        old_key.clone(),
        EntryInfo {
            path: "manuscript/ch1/scene1.md".to_owned(),
            stamp_c: 84,
            stamp_d: "dddddddd".to_owned(),
            live: None,
            ident: Some("simid01".to_owned()),
        },
    );
    let mut flip = batch(0, 0);
    flip.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        (old_key.clone(), 71, "dddddddd".to_owned()),
    );
    let mut pushed = put(0, 0, &old_key, "manuscript/ch1/scene1.md");
    pushed.stored = true;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![flip],
        puts: vec![pushed],
        entries: vec![entries],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &keys), "I4-reid"));
}

#[test]
fn i4_reid_catches_a_holder_moved_only_after_the_flip() {
    let keys = test_keys();
    let old_key = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid01"));
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch1/scene1.md".to_owned(), "simid01".to_owned());
    before.insert("manuscript/CH1/scene1.md".to_owned(), "simid01".to_owned());
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch1/scene1.md".to_owned(), "ysevgb7r".to_owned());
    after.insert("manuscript/CH1/scene1.md".to_owned(), "simid01".to_owned());
    let mut entries = BTreeMap::new();
    entries.insert(
        old_key.clone(),
        EntryInfo {
            path: "manuscript/ch1/scene1.md".to_owned(),
            stamp_c: 84,
            stamp_d: "dddddddd".to_owned(),
            live: None,
            ident: Some("simid01".to_owned()),
        },
    );
    let mut flip = batch(0, 0);
    flip.entries.insert(
        "manuscript/ch1/scene1.md".to_owned(),
        (old_key.clone(), 71, "dddddddd".to_owned()),
    );
    let mut pushed = put(0, 1, &old_key, "manuscript/CH1/scene1.md");
    pushed.stored = true;
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![flip],
        puts: vec![pushed],
        entries: vec![entries],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &keys), "I4-reid"));
}

#[test]
fn i4_reid_catches_a_reid_onto_a_live_ident() {
    let mut before = BTreeMap::new();
    before.insert("manuscript/ch2/moved1.md".to_owned(), "simid04".to_owned());
    before.insert("manuscript/CH1/scene4.md".to_owned(), "simid04".to_owned());
    before.insert("manuscript/ch1/scene9.md".to_owned(), "kpvtbm8w".to_owned());
    let mut after = BTreeMap::new();
    after.insert("manuscript/ch2/moved1.md".to_owned(), "kpvtbm8w".to_owned());
    after.insert(
        "manuscript/ch2/moved0-2.md".to_owned(),
        "simid04".to_owned(),
    );
    after.insert("manuscript/ch1/scene9.md".to_owned(), "kpvtbm8w".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        ident_snaps: vec![vec![before], vec![after]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I4-reid"));
}

#[test]
fn i4_opaque_catches_an_adopted_receipt() {
    let hash = crate::model::B3::of(b"received\n");
    let mut bad = batch(0, 0);
    bad.writes
        .push(("manuscript/ch1/a.md".to_owned(), hash, None));
    let mut snap0 = BTreeMap::new();
    snap0.insert("manuscript/ch1/a.md".to_owned(), hash);
    let mut snap1 = BTreeMap::new();
    snap1.insert("manuscript/ch1/a.md".to_owned(), hash);
    let mut ids = BTreeMap::new();
    ids.insert("manuscript/ch1/a.md".to_owned(), "adopted1".to_owned());
    let summary = Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![bad],
        hash_snaps: vec![vec![snap0.clone()], vec![snap1]],
        ident_snaps: vec![vec![BTreeMap::new()], vec![ids]],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I4-opaque"));
}

#[test]
fn i3_tomb_excuses_a_trash_path_delete_act() {
    let mut tombed = version(49, "f/k", "manuscript/ch1/scene4.md");
    tombed.op = 49;
    tombed.dev = 1;
    tombed.tomb = true;
    tombed.base = Some((1, "wwwwwwww".to_owned()));
    let mut deleted = act(23, 1, "trash/scene4.md");
    deleted.deleted = true;
    deleted.key = Some("f/k".to_owned());
    let summary = Summary {
        converged: true,
        log: vec![tombed],
        acts: vec![deleted],
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "I3-tomb"),
        "a trash-path delete excuses its key's tomb"
    );
}

#[test]
fn i3_tomb_catches_a_trash_delete_of_another_key() {
    let mut tombed = version(49, "f/k", "manuscript/ch1/scene4.md");
    tombed.op = 49;
    tombed.dev = 1;
    tombed.tomb = true;
    tombed.base = Some((1, "wwwwwwww".to_owned()));
    let mut deleted = act(23, 1, "trash/scene4.md");
    deleted.deleted = true;
    deleted.key = Some("f/other".to_owned());
    let summary = Summary {
        converged: true,
        log: vec![tombed],
        acts: vec![deleted],
        ..Default::default()
    };
    assert!(
        names(&check(&summary, &test_keys()), "I3-tomb"),
        "another key's trash delete still fires"
    );
}

#[test]
fn i3_tomb_excuses_a_rekeyed_trash_delete() {
    let mut tombed = version(80, "f/kcex", "research/note7.markdown");
    tombed.op = 80;
    tombed.dev = 0;
    tombed.tomb = true;
    let mut trashed = act(41, 0, "trash/note7.markdown");
    trashed.renamed = true;
    trashed.from = Some("research/note7.markdown".to_owned());
    trashed.key = Some("f/jycd".to_owned());
    let mut deleted = act(42, 0, "trash/note7.markdown");
    deleted.deleted = true;
    deleted.key = Some("f/jycd".to_owned());
    let summary = Summary {
        converged: true,
        log: vec![tombed],
        acts: vec![trashed, deleted],
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "I3-tomb"),
        "a trash move from the tomb's path links the re-keyed delete"
    );
}

#[test]
fn i3_tomb_catches_a_rekeyed_trash_delete_from_elsewhere() {
    let mut tombed = version(80, "f/kcex", "research/note7.markdown");
    tombed.op = 80;
    tombed.dev = 0;
    tombed.tomb = true;
    let mut trashed = act(41, 0, "trash/note7.markdown");
    trashed.renamed = true;
    trashed.from = Some("research/other.markdown".to_owned());
    trashed.key = Some("f/jycd".to_owned());
    let mut deleted = act(42, 0, "trash/note7.markdown");
    deleted.deleted = true;
    deleted.key = Some("f/jycd".to_owned());
    let summary = Summary {
        converged: true,
        log: vec![tombed],
        acts: vec![trashed, deleted],
        ..Default::default()
    };
    assert!(
        names(&check(&summary, &test_keys()), "I3-tomb"),
        "a trash delete from another path still fires"
    );
}

#[test]
fn i3_tomb_excuses_a_merge_rewrite_at_another_spelling() {
    let mut tombed = version(49, "f/k", "Manuscript/ch1/scene0-2.md");
    tombed.op = 49;
    tombed.dev = 0;
    tombed.tomb = true;
    tombed.base = Some((5, "dddddddd".to_owned()));
    let mut merge = batch(49, 0);
    merge.writes.push((
        "manuscript/ch1/scene0-2.md".to_owned(),
        B3::of(b"merged"),
        None,
    ));
    let summary = Summary {
        converged: true,
        log: vec![tombed],
        batches: vec![merge],
        ..Default::default()
    };
    assert!(
        !names(&check(&summary, &test_keys()), "I3-tomb"),
        "a rewrite at another spelling excuses its input's tomb"
    );
}

#[test]
fn i3_tomb_catches_a_tomb_with_only_an_old_write_of_its_fold_twin() {
    let mut tombed = version(49, "f/k", "Scene.md");
    tombed.op = 49;
    tombed.dev = 0;
    tombed.tomb = true;
    tombed.base = Some((5, "dddddddd".to_owned()));
    let mut old = batch(30, 0);
    old.writes
        .push(("scene.md".to_owned(), B3::of(b"unrelated"), None));
    let summary = Summary {
        converged: true,
        log: vec![tombed],
        batches: vec![old],
        ..Default::default()
    };
    assert!(
        names(&check(&summary, &test_keys()), "I3-tomb"),
        "a tomb with only an old fold-twin write still fires"
    );
}

#[test]
fn i3_tomb_catches_a_tomb_beside_an_exact_path_write() {
    let mut tombed = version(49, "f/k", "Manuscript/ch1/scene0-2.md");
    tombed.op = 49;
    tombed.dev = 0;
    tombed.tomb = true;
    tombed.base = Some((5, "dddddddd".to_owned()));
    let mut merge = batch(49, 0);
    merge.writes.push((
        "Manuscript/ch1/scene0-2.md".to_owned(),
        B3::of(b"merged"),
        None,
    ));
    let summary = Summary {
        converged: true,
        log: vec![tombed],
        batches: vec![merge],
        ..Default::default()
    };
    assert!(
        names(&check(&summary, &test_keys()), "I3-tomb"),
        "an exact-path write still fires"
    );
}

fn s491_summary(left: bool, vacated: bool) -> Summary {
    let keys = test_keys();
    let path = "manuscript/ch1/scene5.md";
    let moved = "manuscript/CH1/scene5.md";
    let old_key = format!("f/{}", crate::crypto::ids::iid(&keys.ident, "simid05"));
    let hash = B3::of(b"scene5");
    let ids = |entries: &[(&str, &str)]| -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(p, id)| ((*p).to_owned(), (*id).to_owned()))
            .collect()
    };
    let hashes = |paths: &[&str]| -> BTreeMap<String, B3> {
        paths.iter().map(|p| ((*p).to_owned(), hash)).collect()
    };
    let mut ident_snaps = vec![vec![ids(&[(path, "simid05")])]];
    let mut hash_snaps = vec![vec![hashes(&[path])]];
    if vacated {
        ident_snaps.push(vec![ids(&[(moved, "simid05")])]);
        hash_snaps.push(vec![hashes(&[moved])]);
    } else {
        ident_snaps.push(vec![ids(&[(path, "simid05"), (moved, "simid05")])]);
        hash_snaps.push(vec![hashes(&[path, moved])]);
    }
    ident_snaps.push(vec![ids(&[(path, "simid05"), (moved, "simid05")])]);
    hash_snaps.push(vec![hashes(&[path, moved])]);
    ident_snaps.push(vec![ids(&[(path, "fresh001"), (moved, "simid05")])]);
    hash_snaps.push(vec![hashes(&[path, moved])]);
    let mut acts = Vec::new();
    if left {
        let mut folder = act(0, 0, "manuscript/CH1");
        folder.from = Some("manuscript/ch1".to_owned());
        folder.renamed = true;
        folder.folder = true;
        acts.push(folder);
    } else {
        let mut copy = act(0, 0, moved);
        copy.kalem = false;
        copy.created = true;
        copy.ident = Some("simid05".to_owned());
        acts.push(copy);
    }
    let mut edit = act(1, 0, path);
    edit.ident = Some("simid05".to_owned());
    edit.added.insert(Marker { dev: 0, n: 5 });
    acts.push(edit);
    let mut read = batch(0, 0);
    read.entries
        .insert(path.to_owned(), (old_key.clone(), 1, "dddddddd".to_owned()));
    let mut entries = BTreeMap::new();
    entries.insert(
        old_key,
        EntryInfo {
            path: path.to_owned(),
            stamp_c: 1,
            stamp_d: "dddddddd".to_owned(),
            live: Some(hash),
            ident: Some("simid05".to_owned()),
        },
    );
    Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        acts,
        batches: vec![read],
        entries: vec![entries],
        ident_snaps,
        hash_snaps,
        ..Default::default()
    }
}

#[test]
fn i4_reid_excuses_a_newcomer_at_the_path_its_entry_s_file_left() {
    let summary = s491_summary(true, true);
    assert!(!names(&check(&summary, &test_keys()), "I4-reid"));
}

#[test]
fn i4_reid_catches_a_reid_of_the_file_that_stayed() {
    for (left, vacated) in [(false, false), (true, false)] {
        let summary = s491_summary(left, vacated);
        assert!(
            names(&check(&summary, &test_keys()), "I4-reid"),
            "{left} {vacated}"
        );
    }
}

fn s534_summary(path: &str, at: usize, insensitive: bool) -> Summary {
    let received = b"---\nxx: simid03\n---\nm:0.1\n";
    let mut write = batch(1, 0);
    write.writes.push((
        "Manuscript/ch1/scene3-3.md".to_owned(),
        B3::of(received),
        None,
    ));
    Summary {
        converged: true,
        live: vec![BTreeMap::new()],
        batches: vec![write],
        adoptions: vec![super::world::AdoptionSeen {
            op: at,
            dev: 0,
            path: path.to_owned(),
            before: B3::of(received),
        }],
        insensitive: vec![insensitive],
        ..Default::default()
    }
}

#[test]
fn i4_opaque_catches_a_recorded_adoption_of_a_receipt() {
    let path = "Manuscript/ch1/scene3-3.md";
    assert!(names(
        &check(&s534_summary(path, 40, false), &test_keys()),
        "I4-opaque"
    ));
    assert!(names(
        &check(
            &s534_summary("manuscript/ch1/scene3-3.md", 40, true),
            &test_keys()
        ),
        "I4-opaque"
    ));
}

#[test]
fn i4_opaque_spares_an_adoption_of_other_bytes_or_after_a_writer_act() {
    let path = "Manuscript/ch1/scene3-3.md";
    let twin = s534_summary("manuscript/ch1/scene3-3.md", 40, false);
    assert!(!names(&check(&twin, &test_keys()), "I4-opaque"));
    let early = s534_summary(path, 0, false);
    assert!(!names(&check(&early, &test_keys()), "I4-opaque"));
    let mut elsewhere = s534_summary(path, 40, false);
    elsewhere.adoptions[0].dev = 1;
    assert!(!names(&check(&elsewhere, &test_keys()), "I4-opaque"));
    let mut changed = s534_summary(path, 40, false);
    changed.adoptions[0].before = B3::of(b"edited");
    assert!(!names(&check(&changed, &test_keys()), "I4-opaque"));
    let mut acted = s534_summary(path, 40, false);
    acted.acts.push(act(5, 0, "manuscript/ch1/scene3-3.md"));
    assert!(!names(&check(&acted, &test_keys()), "I4-opaque"));
}

fn rule_b_tomb_summary(r_bytes: &[u8], delete: Option<WriterAct>) -> Summary {
    let mut s = version(0, "f/k", "manuscript/ch1/x.md");
    s.blake3 = Some(B3::of(b"base"));
    let mut r = version(1, "f/k", "manuscript/CH1/x.md");
    r.dev = 1;
    r.base = Some((s.stamp_c, s.stamp_d.clone()));
    r.blake3 = Some(B3::of(r_bytes));
    let mut tomb = version(2, "f/k", "manuscript/CH1/x.md");
    tomb.tomb = true;
    tomb.base = Some((r.stamp_c, r.stamp_d.clone()));
    Summary {
        converged: true,
        log: vec![s, r, tomb],
        acts: delete.into_iter().collect(),
        ..Default::default()
    }
}

#[test]
fn i3_tomb_links_a_tomb_over_a_placement_to_the_delete_at_s_path() {
    let mut delete = act(1, 0, "manuscript/ch1/x.md");
    delete.key = Some("f/k".to_owned());
    delete.deleted = true;
    let summary = rule_b_tomb_summary(b"base", Some(delete.clone()));
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
    assert!(names(
        &check(&rule_b_tomb_summary(b"base", None), &test_keys()),
        "I3-tomb"
    ));
    let mut other = delete.clone();
    other.key = Some("f/other".to_owned());
    assert!(names(
        &check(&rule_b_tomb_summary(b"base", Some(other)), &test_keys()),
        "I3-tomb"
    ));
    assert!(names(
        &check(&rule_b_tomb_summary(b"edited", Some(delete)), &test_keys()),
        "I3-tomb"
    ));
}

fn rule_c_respell_tomb_summary(s_bytes: &[u8], r_bytes: &[u8], r_path: &str) -> Summary {
    let forms = |bytes: &[u8]| {
        Some([
            B3::of(&crate::plan::eol_to_lf(bytes)),
            B3::of(&crate::plan::eol_to_crlf(bytes)),
        ])
    };
    let mut summary = rule_b_tomb_summary(r_bytes, None);
    summary.log[0].blake3 = Some(B3::of(s_bytes));
    summary.log[0].eol_forms = forms(s_bytes);
    summary.log[1].path = r_path.to_owned();
    summary.log[1].eol_forms = forms(r_bytes);
    summary.log[2].path = r_path.to_owned();
    let mut delete = act(1, 0, "manuscript/ch1/x.md");
    delete.key = Some("f/k".to_owned());
    delete.deleted = true;
    summary.acts.push(delete);
    summary.insensitive = vec![false, false, false];
    summary
}

#[test]
fn i3_tomb_links_a_tomb_over_a_respelled_line_ending_flip_to_the_delete() {
    let lf = &b"---\nid: simid01\n---\nm:1.0\n"[..];
    let crlf = &b"---\r\nid: simid01\r\n---\r\nm:1.0\r\n"[..];
    let edited = &b"---\r\nid: simid01\r\n---\r\nm:1.0 \r\n"[..];
    for (s_bytes, r_bytes, r_path, fires) in [
        (lf, crlf, "manuscript/CH1/x.md", false),
        (crlf, lf, "manuscript/CH1/x.md", false),
        (lf, edited, "manuscript/CH1/x.md", true),
        (lf, crlf, "manuscript/ch2/x.md", true),
    ] {
        let summary = rule_c_respell_tomb_summary(s_bytes, r_bytes, r_path);
        assert_eq!(
            names(&check(&summary, &test_keys()), "I3-tomb"),
            fires,
            "r_path={r_path} r_bytes={r_bytes:?}"
        );
    }
}

fn s715_summary(
    r_bytes: &[u8],
    moved_from: &str,
    moved_ident: &str,
    create_stored: bool,
) -> Summary {
    let mut s = version(0, "f/old", "manuscript/ch1/scene2.md");
    s.dev = 0;
    s.op = 12;
    s.stamp_c = 66;
    s.stamp_d = "d0d0d0d0".to_owned();
    s.ident = Some("simid02".to_owned());
    s.blake3 = Some(B3::of(b"base"));
    let mut r = version(1, "f/old", "manuscript/CH1/scene2.md");
    r.dev = 1;
    r.op = 36;
    r.stamp_c = 74;
    r.stamp_d = "d1d1d1d1".to_owned();
    r.base = Some((s.stamp_c, s.stamp_d.clone()));
    r.ident = Some("simid02".to_owned());
    r.blake3 = Some(B3::of(r_bytes));
    let mut tomb = version(2, "f/old", "manuscript/CH1/scene2.md");
    tomb.tomb = true;
    tomb.dev = 2;
    tomb.op = 80;
    tomb.stamp_c = 145;
    tomb.stamp_d = "d2d2d2d2".to_owned();
    tomb.base = Some((r.stamp_c, r.stamp_d.clone()));
    tomb.ident = Some("simid02".to_owned());
    let mut moved = act(49, 2, "manuscript/ch1/scene2.txt");
    moved.kalem = false;
    moved.renamed = true;
    moved.from = Some(moved_from.to_owned());
    moved.key = Some("f/new".to_owned());
    moved.ident = Some(moved_ident.to_owned());
    let mut create = put(2, 80, "f/new", "manuscript/ch1/scene2.txt");
    create.stored = create_stored;
    Summary {
        converged: true,
        log: vec![s, r, tomb],
        acts: vec![moved],
        puts: vec![create],
        insensitive: vec![true, false, false],
        ..Default::default()
    }
}

#[test]
fn i3_tomb_excuses_a_crossing_move_from_placement_s_path() {
    let summary = s715_summary(b"base", "manuscript/ch1/scene2.md", "simid02", true);
    assert!(!names(&check(&summary, &test_keys()), "I3-tomb"));
}

#[test]
fn i3_tomb_catches_an_unlinked_or_uncrossed_move_under_placement() {
    let edited_r = s715_summary(b"edited", "manuscript/ch1/scene2.md", "simid02", true);
    assert!(names(&check(&edited_r, &test_keys()), "I3-tomb"));
    let other_ident = s715_summary(b"base", "manuscript/ch1/scene2.md", "other000", true);
    assert!(names(&check(&other_ident, &test_keys()), "I3-tomb"));
    let unstored = s715_summary(b"base", "manuscript/ch1/scene2.md", "simid02", false);
    assert!(names(&check(&unstored, &test_keys()), "I3-tomb"));
    let unrelated = s715_summary(b"base", "manuscript/ch2/other.md", "simid02", true);
    assert!(names(&check(&unrelated, &test_keys()), "I3-tomb"));
}
