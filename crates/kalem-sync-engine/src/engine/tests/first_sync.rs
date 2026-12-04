use super::*;

#[test]
fn keep_both_copies_ours_then_writes_theirs() {
    use crate::engine::Step;
    let (mut h, b, ours, theirs) = first_sync_pair();
    h.answer(b, AskId::FirstSync, Choice::KeepBoth);
    let batches = collect_batches(&mut h, b);
    assert_eq!(batches.len(), 1, "one batch applies the answer");
    assert_eq!(batches[0].ops.len(), 2, "a copy and a write");
    match (&batches[0].ops[0], &batches[0].ops[1]) {
        (
            ApplyOp::Copy { bytes, .. },
            ApplyOp::Write {
                bytes: written,
                expect,
                ..
            },
        ) => {
            assert_eq!(bytes.bytes(), ours.as_slice(), "the copy keeps ours");
            assert_eq!(written.bytes(), theirs.as_slice(), "the write takes theirs");
            assert_eq!(
                *expect,
                Expect::Is(crate::model::B3::of(&ours)),
                "the write expects ours"
            );
        }
        _ => panic!("copy ours, then write theirs"),
    }
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the file"),
        &theirs,
        "theirs stays live"
    );
    assert_eq!(h.conflict_copies(b), vec![ours], "ours is kept once");
    assert!(matches!(
        drive_through_immediate_wakes(&mut h, b),
        Step::Wait(_)
    ));
    assert!(
        h.saved_state(b).first_sync.is_none(),
        "consent retires without another ping"
    );
    assert!(
        matches!(h.drive(b), Step::Wait(_)),
        "no ask after the answer"
    );
}

#[test]
fn use_synced_writes_theirs_with_no_copy() {
    use crate::engine::Step;
    let (mut h, b, _ours, theirs) = first_sync_pair();
    h.answer(b, AskId::FirstSync, Choice::UseSynced);
    let batches = collect_batches(&mut h, b);
    assert_eq!(batches.len(), 1, "one batch applies the answer");
    assert_eq!(batches[0].ops.len(), 1, "a write, no copy");
    match &batches[0].ops[0] {
        ApplyOp::Write { bytes, .. } => {
            assert_eq!(bytes.bytes(), theirs.as_slice(), "theirs lands");
        }
        _ => panic!("a write, not {:?}", batches[0].ops[0]),
    }
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the file"),
        &theirs,
        "theirs stays live"
    );
    assert!(h.conflict_copies(b).is_empty(), "no copy is kept");
    assert!(
        matches!(h.drive(b), Step::Wait(_)),
        "no ask after the answer"
    );
}

#[test]
fn a_first_rename_after_a_download_pushes_without_asking() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "synced body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert!(
        !h.devices[b].engine.first_done,
        "first sync still stands before the rename: no quiet round ran"
    );
    h.rename(b, "manuscript/a.md", "manuscript/b.md", Origin::Kalem);
    let renamed = scene("s1scene1", "retitled body");
    h.write(b, "manuscript/b.md", renamed.clone(), Origin::Kalem);
    h.advance(10_000);
    assert!(
        matches!(h.drive(b), Step::Wait(_)),
        "the rename asks nothing"
    );
    assert_eq!(h.counts[b].puts, 1, "the rename pushes once");
    assert!(
        h.devices[b].engine.first_done,
        "first sync ends after that round"
    );
    assert_eq!(
        h.devices[b].engine.settled_ended,
        vec![h.key_of("manuscript/a.md", Some("s1scene1"))],
        "the differential log names the key the cover let through"
    );
    h.ping(a);
    h.advance(1_200);
    h.settle();
    assert_eq!(
        h.local_files(a).get("manuscript/b.md"),
        Some(&renamed),
        "the rename lands on A"
    );
    assert!(
        !h.local_files(a).contains_key("manuscript/a.md"),
        "the old path goes"
    );
    assert!(
        h.conflict_copies(a).is_empty() && h.conflict_copies(b).is_empty(),
        "no conflict copy anywhere"
    );
}

#[test]
fn a_same_key_file_beside_a_download_still_asks() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/z.md",
        scene("s1scene1", "synced body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    for _ in 0..2000 {
        if h.devices[b]
            .engine
            .state()
            .entries
            .values()
            .any(|entry| entry.path == "manuscript/z.md")
        {
            break;
        }
        assert!(h.step(b).is_none(), "an effect runs before any terminal");
    }
    assert!(
        h.devices[b]
            .engine
            .state()
            .entries
            .values()
            .any(|entry| entry.path == "manuscript/z.md"),
        "the download lands"
    );
    h.write(
        b,
        "manuscript/a.md",
        scene("s1scene1", "local body"),
        Origin::Kalem,
    );
    assert!(
        matches!(h.drive(b), Step::Wait(_)),
        "the download round itself asks nothing"
    );
    h.advance(10_000);
    match h.drive(b) {
        Step::Ask(Ask::FirstSync { n }) => assert_eq!(n, 1, "one differing file"),
        step => panic!("the uncovered file must ask, not {step:?}"),
    }
}

#[test]
fn a_first_rename_beside_other_first_sync_work_still_asks() {
    let (mut h, a, b, _key) = a_joined_download("manuscript/a.md");
    let a_puts = h.counts[a].puts;
    h.write(
        a,
        "manuscript/new.md",
        scene("s1scene2", "a new scene"),
        Origin::Kalem,
    );
    h.advance(11_000);
    assert!(matches!(h.drive(a), Step::Wait(_)), "A pushes its scene");
    assert_eq!(
        h.counts[a].puts,
        a_puts + 1,
        "the new scene is in the vault"
    );
    h.rename(b, "manuscript/a.md", "manuscript/b.md", Origin::Kalem);
    h.write(
        b,
        "manuscript/b.md",
        scene("s1scene1", "retitled body"),
        Origin::Kalem,
    );
    h.ping(b);
    h.advance(10_000);
    let puts = h.counts[b].puts;
    match step_within(&mut h, b, 100) {
        Step::Ask(Ask::FirstSync { n }) => assert_eq!(n, 1, "one differing file"),
        step => panic!("the round must ask, not {step:?}"),
    }
    assert_eq!(h.counts[b].puts, puts, "nothing pushes before the answer");
    assert!(
        !h.local_files(b).contains_key("manuscript/new.md"),
        "nothing applies before the answer"
    );
    assert!(
        !h.devices[b].engine.first_done,
        "first sync waits for the answer"
    );
    assert!(
        h.devices[b].engine.settled_ended.is_empty(),
        "the cover ended nothing"
    );
    let at = h.at();
    match step_within(&mut h, b, 100) {
        Step::Wait(wake) => assert!(
            wake.is_none_or(|wake| wake > at),
            "the next wake is in the future: {wake:?}"
        ),
        step => panic!("the asked device waits, not {step:?}"),
    }
    assert_eq!(h.counts[b].puts, puts, "still nothing pushed");
}

#[test]
fn a_covered_rename_joins_a_standing_ask_and_a_restart_keeps_its_count() {
    let (mut h, a, b, _key) = a_joined_download("manuscript/a.md");
    h.write(
        a,
        "manuscript/c.md",
        scene("s1scene2", "synced two"),
        Origin::Kalem,
    );
    h.advance(11_000);
    assert!(matches!(h.drive(a), Step::Wait(_)), "A pushes its scene");
    h.write(
        b,
        "manuscript/c.md",
        scene("s1scene2", "local two"),
        Origin::Kalem,
    );
    h.ping(b);
    h.advance(1_200);
    match h.drive(b) {
        Step::Ask(Ask::FirstSync { n }) => assert_eq!(n, 1, "one differing file"),
        step => panic!("the same-id pair must ask, not {step:?}"),
    }
    assert_eq!(first_pause_n(&h, b), Some(1), "the ask stands");
    h.rename(b, "manuscript/a.md", "manuscript/b.md", Origin::Kalem);
    h.write(
        b,
        "manuscript/b.md",
        scene("s1scene1", "retitled body"),
        Origin::Kalem,
    );
    h.ping(b);
    h.advance(10_000);
    drive_a_round(&mut h, b);
    let before = first_pause_n(&h, b);
    assert_eq!(before, Some(2), "the rename joins the standing ask");
    assert!(saved_first_pause(&h, b), "the pause is persisted");
    h.crash(b);
    match h.drive(b) {
        Step::Ask(Ask::FirstSync { n }) => assert_eq!(Some(n), before, "the ask re-raises"),
        step => panic!("the persisted ask re-raises, not {step:?}"),
    }
    h.ping(b);
    h.advance(10_000);
    drive_a_round(&mut h, b);
    assert_eq!(
        first_pause_n(&h, b),
        before,
        "the count is the same before and after the restart"
    );
    assert_eq!(h.counts[b].puts, 0, "nothing was ever pushed unasked");
}

#[test]
fn a_standing_first_sync_ask_keeps_the_cover_out() {
    let (mut h, _a, b, _key) = a_joined_download("manuscript/a.md");
    h.write(
        b,
        "manuscript/x.md",
        scene("s1scene3", "a new local scene"),
        Origin::Kalem,
    );
    h.rename(b, "manuscript/a.md", "manuscript/b.md", Origin::Kalem);
    h.write(
        b,
        "manuscript/b.md",
        scene("s1scene1", "retitled body"),
        Origin::Kalem,
    );
    h.ping(b);
    h.advance(10_000);
    match h.drive(b) {
        Step::Ask(Ask::FirstSync { n }) => assert_eq!(n, 1, "one differing file"),
        step => panic!("the rename beside a new file must ask, not {step:?}"),
    }
    assert_eq!(h.counts[b].puts, 0, "nothing pushes before the answer");
    h.delete(b, "manuscript/x.md", Origin::Kalem);
    h.ping(b);
    h.advance(10_000);
    drive_a_round(&mut h, b);
    assert_eq!(first_pause_n(&h, b), Some(1), "the ask still stands");
    assert!(
        !h.devices[b].engine.first_done,
        "first sync waits for the answer"
    );
    assert_eq!(h.counts[b].puts, 0, "nothing pushes before the answer");
}

#[test]
fn a_locked_duplicate_beside_a_download_is_never_covered() {
    let (mut h, b, key) = a_download_landing("manuscript/a.md");
    h.write(
        b,
        "manuscript/z.md",
        scene("s1scene1", "local body"),
        Origin::Kalem,
    );
    h.lock(b, "manuscript/z.md");
    assert!(
        matches!(h.drive(b), Step::Wait(_)),
        "the download round itself asks nothing"
    );
    let view = h.devices[b]
        .engine
        .local_view
        .clone()
        .expect("the rescan's view");
    assert_eq!(
        view.files.get("manuscript/a.md").map(|f| f.ident.clone()),
        Some(crate::model::IdentOf::Id(
            crate::model::Ident::parse("s1scene1").expect("an id")
        )),
        "the download holds the id at its entry's path"
    );
    assert_eq!(
        view.files.get("manuscript/z.md").map(|f| f.ident.clone()),
        Some(crate::model::IdentOf::Unparseable {
            ident: crate::model::Ident::parse("s1scene1")
        }),
        "the locked duplicate reports the same line id"
    );
    assert!(
        !h.devices[b].engine.first_sync_settled.contains(&key),
        "a key with two holders is not covered"
    );
    h.rename(b, "manuscript/a.md", "manuscript/b.md", Origin::Kalem);
    h.write(
        b,
        "manuscript/b.md",
        scene("s1scene1", "retitled body"),
        Origin::Kalem,
    );
    h.advance(10_000);
    match h.drive(b) {
        Step::Ask(Ask::FirstSync { n }) => assert_eq!(n, 1, "one differing key"),
        step => panic!("the rename beside a duplicate must ask, not {step:?}"),
    }
    assert_eq!(h.counts[b].puts, 0, "nothing pushes before the answer");
}

#[test]
fn an_unreadable_file_at_the_at_rest_scan_covers_nothing() {
    let (mut h, b, key) = a_download_landing("manuscript/m.md");
    h.write(
        b,
        "manuscript/a.md",
        scene("s1scene1", "local body"),
        Origin::Kalem,
    );
    h.devices[b].local.arm_torn(&["manuscript/a.md".to_owned()]);
    assert!(
        matches!(h.drive(b), Step::Wait(_)),
        "the download round itself asks nothing"
    );
    let view = h.devices[b]
        .engine
        .local_view
        .clone()
        .expect("the rescan's view");
    let torn = view.files.get("manuscript/a.md").expect("the late file");
    assert!(
        torn.blake3.is_none() && torn.ident == crate::model::IdentOf::Unparseable { ident: None },
        "the late file was unreadable at the at-rest scan"
    );
    assert!(
        h.devices[b].engine.first_sync_settled.is_empty(),
        "a scan with an unreadable in-scope file covers nothing"
    );
    h.delete(b, "manuscript/m.md", Origin::Kalem);
    h.advance(10_000);
    match h.drive(b) {
        Step::Ask(Ask::FirstSync { n }) => assert_eq!(n, 1, "one differing file"),
        step => panic!("the late file must ask, not {step:?}"),
    }
    assert!(
        !h.devices[b].engine.first_sync_settled.contains(&key),
        "the key stays uncovered"
    );
    assert_eq!(h.counts[b].puts, 0, "nothing pushes over the vault unasked");
}

#[test]
fn an_incomplete_view_covers_nothing() {
    let (mut h, _a, b, key) = a_joined_download("manuscript/a.md");
    let engine = &mut h.devices[b].engine;
    let view = engine.local_view.clone().expect("the rescan's view");
    assert!(view.complete, "the harness scans whole");
    engine.first_sync_settled.clear();
    let mut partial = view.clone();
    partial.complete = false;
    engine.mark_settled_at_rest(&partial);
    assert!(
        engine.first_sync_settled.is_empty(),
        "a failed listing proves nothing at rest"
    );
    engine.mark_settled_at_rest(&view);
    assert!(
        engine.first_sync_settled.contains(&key),
        "the complete view covers the key"
    );
}

#[test]
fn a_fold_equal_respelling_is_at_rest_only_on_a_folding_disk() {
    let (mut h, _a, b, key) = a_joined_download("manuscript/ch1/a.md");
    let engine = &mut h.devices[b].engine;
    let mut view = engine.local_view.clone().expect("the rescan's view");
    let file = view
        .files
        .remove("manuscript/ch1/a.md")
        .expect("the download");
    view.files.insert("manuscript/CH1/a.md".to_owned(), file);
    engine.first_sync_settled.clear();
    view.case_insensitive = false;
    engine.mark_settled_at_rest(&view);
    assert!(
        engine.first_sync_settled.is_empty(),
        "another spelling is another path on a case-sensitive disk"
    );
    view.case_insensitive = true;
    engine.mark_settled_at_rest(&view);
    assert!(
        engine.first_sync_settled.contains(&key),
        "a folding disk's own spelling is at rest"
    );
}

#[test]
fn a_covered_key_stays_covered_through_an_edit_and_a_rename() {
    let (mut h, _a, b, key) = a_joined_download("manuscript/a.md");
    let edited = scene("s1scene1", "edited body");
    h.write(b, "manuscript/a.md", edited.clone(), Origin::Kalem);
    {
        let engine = &mut h.devices[b].engine;
        let mut view = engine.local_view.clone().expect("the rescan's view");
        let file = view.files.get_mut("manuscript/a.md").expect("the download");
        file.blake3 = Some(crate::model::B3::of(&edited));
        file.size = edited.len() as u64;
        engine.mark_settled_at_rest(&view);
        assert!(
            engine.first_sync_settled.contains(&key),
            "a key seen at rest stays covered"
        );
    }
    h.rename(b, "manuscript/a.md", "manuscript/b.md", Origin::Kalem);
    h.advance(10_000);
    assert!(
        matches!(h.drive(b), Step::Wait(_)),
        "the rename asks nothing"
    );
    assert_eq!(h.counts[b].puts, 1, "the edit and rename push once");
    assert!(h.devices[b].engine.first_done, "first sync ends");
    assert_eq!(
        h.devices[b].engine.settled_ended,
        vec![key],
        "the cover let this key through"
    );
}

#[test]
fn delete_them_tombs_the_bulk_set() {
    use crate::engine::Step;
    let (mut h, a, survivor) = bulk_pair();
    h.answer(a, AskId::BulkDelete, Choice::DeleteThem);
    h.settle();
    assert_eq!(h.counts[a].puts, 11, "five tombs push");
    assert_eq!(
        h.remote_files().keys().collect::<Vec<_>>(),
        vec![&survivor],
        "only the survivor stays live"
    );
    assert!(
        matches!(h.drive(a), Step::Wait(_)),
        "no ask after the answer"
    );
}

#[test]
fn keep_them_restores_the_bulk_set() {
    use crate::engine::Step;
    let (mut h, a, _survivor) = bulk_pair();
    h.answer(a, AskId::BulkDelete, Choice::KeepThem);
    h.settle();
    assert_eq!(h.local_files(a).len(), 6, "six files stand locally");
    assert_eq!(h.remote_files().len(), 6, "six files stay live");
    assert!(
        matches!(h.drive(a), Step::Wait(_)),
        "no ask after the answer"
    );
}

#[test]
fn sim_s4_keep_them_restores_after_a_crash() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    for n in 0..6 {
        h.write(
            a,
            &format!("manuscript/f{n}.md"),
            scene(&format!("s1f{n}"), "body"),
            Origin::Kalem,
        );
    }
    h.advance(10_000);
    h.settle();
    h.ping(a);
    h.settle();
    for n in 0..5 {
        h.delete(a, &format!("manuscript/f{n}.md"), Origin::Kalem);
    }
    h.advance(10_000);
    let asks = h.drive_all();
    assert_eq!(asks.len(), 1, "one ask");
    h.crash(a);
    h.advance(10_000);
    let asks = h.drive_all();
    assert_eq!(asks.len(), 1, "the pause survives the crash");
    h.answer(a, AskId::BulkDelete, Choice::KeepThem);
    h.settle();
    assert_eq!(h.local_files(a).len(), 6, "the kept files stand locally");
    assert_eq!(h.remote_files().len(), 6, "six files stay live");
    assert!(
        matches!(h.drive(a), Step::Wait(_)),
        "no ask after the answer"
    );
}

#[test]
fn use_this_pushes_ours_over_theirs() {
    use crate::engine::Step;
    let (mut h, b, ours, _theirs) = first_sync_pair();
    h.answer(b, AskId::FirstSync, Choice::UseThis);
    h.settle();
    assert_eq!(h.counts[b].puts, 1, "ours pushes over theirs");
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the file"),
        &ours,
        "ours wins the vault"
    );
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the file"),
        &ours,
        "ours stays put"
    );
    assert!(
        matches!(h.drive(b), Step::Wait(_)),
        "no ask after the answer"
    );
}

#[test]
fn a_collision_places_only_after_60s_and_a_later_fetch() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let ka = h.key_of("x.md", Some("a1scene1"));
    let kb = h.key_of("x.md", Some("b1scene1"));
    assert_ne!(ka, kb, "two keys claim the fold");
    let (loser_id, winner_id, winner_key) = if ka < kb {
        ("b1scene1", "a1scene1", ka)
    } else {
        ("a1scene1", "b1scene1", kb)
    };
    h.write(
        a,
        "manuscript/Scene.md",
        scene(loser_id, "a"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "a's scene uploads");
    h.plant_file(
        &winner_key,
        "manuscript/scene.md",
        crate::model::Ident::parse(winner_id),
        scene(winner_id, "b"),
    );
    let b = h.add_device(false);
    h.settle();
    let local = h.local_files(b);
    assert_eq!(local.len(), 1, "only the winner downloads");
    assert_eq!(
        local.get("manuscript/scene.md").expect("the winner"),
        &scene(winner_id, "b"),
        "the winner's bytes land"
    );
    for n in 1..=3 {
        h.write(
            a,
            "manuscript/Scene.md",
            scene(loser_id, &format!("edit{n}")),
            Origin::Kalem,
        );
        h.advance(15_000);
        h.settle();
        assert_eq!(
            h.counts[a].puts,
            1 + n as usize,
            "loser edits push (edit {n})"
        );
        assert_eq!(h.local_files(b).len(), 1, "no placement inside the grace");
    }
    let lists = h.counts[b].lists;
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert_eq!(h.counts[b].lists, lists + 1, "the mid-grace fetch ran");
    assert_eq!(h.local_files(b).len(), 1, "no placement before 60 s");
    h.write(
        a,
        "manuscript/Scene.md",
        scene(loser_id, "edit4"),
        Origin::Kalem,
    );
    h.advance(15_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 5, "the fourth edit pushes");
    h.ping(b);
    h.advance(1_200);
    h.settle();
    let local = h.local_files(b);
    assert_eq!(local.len(), 2, "the loser lands after the grace");
    let placed: Vec<(&String, &Vec<u8>)> = local
        .iter()
        .filter(|(path, _)| path.as_str() != "manuscript/scene.md")
        .collect();
    assert_eq!(placed.len(), 1, "one placed file, got {}", placed.len());
    assert_eq!(
        placed[0].1,
        &scene(loser_id, "edit4"),
        "the latest bytes land"
    );
    let placed_path = placed[0].0.clone();
    h.ping(a);
    h.advance(1_200);
    h.settle();
    h.advance(61_000);
    h.ping(a);
    h.advance(1_200);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert!(
        !h.local_files(a).contains_key("manuscript/Scene.md"),
        "a's loser moved"
    );
    assert_eq!(
        h.local_files(b).get(&placed_path).expect("placed"),
        &scene(loser_id, "edit4"),
        "the edits converge"
    );
    let remote = h.remote_files();
    assert_eq!(
        remote.get("manuscript/scene.md").expect("winner"),
        &scene(winner_id, "b"),
        "the winner stands"
    );
    assert!(
        !remote.contains_key("manuscript/Scene.md"),
        "the old path is gone remotely"
    );
    assert_eq!(
        remote.get(&placed_path).expect("placed"),
        &scene(loser_id, "edit4"),
        "the remote converges"
    );
}

#[test]
fn hosted_grace_rechecks_make_no_call_and_a_settled_collision_arms_nothing() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let ka = h.key_of("x.md", Some("a1scene1"));
    let kb = h.key_of("x.md", Some("b1scene1"));
    let (loser_id, winner_id, winner_key) = if ka < kb {
        ("b1scene1", "a1scene1", ka)
    } else {
        ("a1scene1", "b1scene1", kb)
    };
    h.write(
        a,
        "manuscript/Scene.md",
        scene(loser_id, "a"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.plant_file(
        &winner_key,
        "manuscript/scene.md",
        crate::model::Ident::parse(winner_id),
        scene(winner_id, "b"),
    );
    let b = h.add_device(false);
    h.settle();
    let local = h.local_files(b);
    assert_eq!(local.len(), 1, "only the winner downloads");
    assert_eq!(
        local.get("manuscript/scene.md").expect("the winner"),
        &scene(winner_id, "b"),
        "the winner's bytes land"
    );
    h.advance(11_000);
    h.settle();
    let (lists, scans, puts) = (h.counts[b].lists, h.counts[b].scans, h.counts[b].puts);
    assert_eq!(puts, 0, "b pushed nothing");
    h.advance(61_000);
    h.settle();
    assert_eq!(h.counts[b].lists, lists, "no fetch without a hint");
    assert_eq!(h.counts[b].scans, scans, "no round without a trigger");
    assert_eq!(h.counts[b].puts, 0, "nothing pushes");
    assert_eq!(h.local_files(b).len(), 1, "no placement without a fetch");
    h.ping(a);
    h.advance(1_200);
    h.settle();
    h.write(
        a,
        "manuscript/Scene.md",
        b"\xff\xfe words\n".to_vec(),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "a held file never pushes");
    assert_eq!(
        h.local_files(a)
            .get("manuscript/Scene.md")
            .expect("the loser"),
        &b"\xff\xfe words\n".to_vec(),
        "the bytes stand"
    );
    h.advance(61_000);
    h.ping(a);
    h.advance(1_200);
    h.settle();
    assert!(
        h.local_files(a).contains_key("manuscript/Scene.md"),
        "the placement waits"
    );
    assert_eq!(h.counts[a].puts, 1, "still nothing pushes");
    let remote = h.remote_files();
    assert!(remote.contains_key("manuscript/Scene.md"), "a stays live");
    assert!(remote.contains_key("manuscript/scene.md"), "b stays live");
    for _ in 0..3 {
        let (lists, scans, puts) = (h.counts[a].lists, h.counts[a].scans, h.counts[a].puts);
        let now = h.at().as_u64();
        let step = h.drive(a);
        let Step::Wait(when) = step else {
            panic!("a wait, not {step:?}");
        };
        assert_eq!(h.counts[a].lists, lists, "no fetch armed");
        assert_eq!(h.counts[a].puts, puts, "no push armed");
        assert_eq!(h.counts[a].scans, scans, "no round without a trigger");
        assert!(
            when.is_none_or(|time| time.as_u64() > now),
            "a settled collision waits past now, got {when:?} at {now}"
        );
    }
}

#[test]
fn scans_stay_at_cadence_behind_a_deferred_vanish_and_a_bulk_pause() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(a, "manuscript/v.md", scene("v1scene1", "v"), Origin::Kalem);
    let bulk: Vec<(String, String)> = ["w1scene1", "x1scene1", "y1scene1", "z1scene1", "s2scene1"]
        .iter()
        .enumerate()
        .map(|(n, id)| (format!("manuscript/f{n}.md"), id.to_string()))
        .collect();
    for (path, id) in &bulk {
        h.write(a, path, scene(id, "bulk"), Origin::Kalem);
    }
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 6, "six files upload");
    h.delete(a, "manuscript/v.md", Origin::Kalem);
    h.advance(11_000);
    assert!(matches!(h.drive(a), Step::Wait(_)), "the first scan rests");
    assert_eq!(h.counts[a].puts, 6, "no tomb on the first scan");
    assert!(h.remote_files().contains_key("manuscript/v.md"), "v stands");
    h.write(
        a,
        "manuscript/u.md",
        b"# U\n\nwords\n".to_vec(),
        Origin::Kalem,
    );
    h.lock(a, "manuscript/u.md");
    for (path, _) in &bulk {
        h.delete(a, path, Origin::Kalem);
    }
    h.advance(11_000);
    let step = h.drive(a);
    assert_eq!(h.counts[a].puts, 6, "the vanish defers with no pause");
    assert!(
        h.remote_files().contains_key("manuscript/v.md"),
        "v still stands"
    );
    assert!(
        !h.remote_files().contains_key("manuscript/u.md"),
        "the unknown waits for its second scan"
    );
    let asks = match step {
        Step::Wait(_) => h.drive_all(),
        Step::Ask(ask) => vec![(a, ask)],
        _ => panic!("a wait or an ask, not {step:?}"),
    };
    assert_eq!(asks.len(), 1, "one ask");
    match &asks[0].1 {
        Ask::BulkDelete { n } => assert_eq!(*n, 6, "six tombs counted"),
        other => panic!("a bulk ask, not {other:?}"),
    }
    assert_eq!(h.counts[a].puts, 7, "one create lands, every tomb waits");
    assert!(
        h.remote_files().contains_key("manuscript/u.md"),
        "the unknown lands once"
    );
    let scans = h.counts[a].scans;
    for _ in 0..5 {
        h.advance(300_000);
        let asks = h.drive_all();
        assert!(asks.is_empty(), "the ask fired once");
    }
    assert!(
        h.counts[a].scans >= scans + 2,
        "the cadence scans behind the pause, got {} over 5 drives",
        h.counts[a].scans - scans
    );
    assert_eq!(h.counts[a].puts, 7, "nothing more pushes for 25 minutes");
    assert!(
        h.remote_files().contains_key("manuscript/v.md"),
        "the vanish stays deferred"
    );
    assert!(
        matches!(h.drive(a), Step::Wait(_)),
        "a standing pause rests"
    );
    match &h.saved_state(a).pause {
        Some(Pause::BulkDelete { keys }) => {
            assert_eq!(keys.len(), 6, "six keys wait for the answer")
        }
        other => panic!("a bulk pause stands, not {other:?}"),
    }
}

#[test]
fn bulk_pause_persists_before_its_ask() {
    use crate::engine::Step;
    let (mut h, a, _survivor) = bulk_pair();
    assert!(
        saved_bulk_pause(&h, a),
        "the trip persists its pause before the ask"
    );
    h.crash(a);
    h.write(a, "manuscript/f0.md", scene("s1f0", "body"), Origin::Kalem);
    match h.drive(a) {
        Step::Ask(Ask::BulkDelete { n }) => {
            assert_eq!(n, 5, "the persisted set re-raises");
        }
        step => panic!("a bulk ask re-raises, not {step:?}"),
    }
    assert_eq!(h.counts[a].puts, 6, "nothing moves before the answer");
}

#[test]
fn first_sync_pause_persists_before_its_ask() {
    use crate::engine::Step;
    let (mut h, b, _ours, theirs) = first_sync_pair();
    assert!(
        saved_first_pause(&h, b),
        "the trip persists its pause before the ask"
    );
    h.crash(b);
    h.write(b, "manuscript/a.md", theirs, Origin::Kalem);
    match h.drive(b) {
        Step::Ask(Ask::FirstSync { n }) => {
            assert_eq!(n, 1, "the persisted ask re-raises");
        }
        step => panic!("a first-sync ask re-raises, not {step:?}"),
    }
    assert_eq!(h.counts[b].puts, 0, "nothing moves before the answer");
}

#[test]
fn first_sync_hold_does_not_stall_adopted_push() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/f1.md",
        scene("s1f1", "normal"),
        Origin::Kalem,
    );
    h.write(a, "manuscript/f2.md", scene("s1f2", "rule2"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "two files upload");
    let key2 = h.key_of("manuscript/f2.md", Some("s1f2"));
    h.plant_rule2(
        &key2,
        "manuscript/f2.md",
        crate::model::Ident::parse("s1f2"),
        scene("s1f2", "rule2 v2"),
    );
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert!(
        h.local_files(b).contains_key("manuscript/f1.md"),
        "the normal file lands"
    );
    assert!(
        !h.local_files(b).contains_key("manuscript/f2.md"),
        "the rule-2 file waits"
    );
    let puts = h.counts[b].puts;
    h.write(
        b,
        "manuscript/f1.md",
        scene("s1f1", "edited"),
        Origin::Kalem,
    );
    h.ping(b);
    h.advance(11_000);
    h.drive(b);
    assert_eq!(
        h.counts[b].puts,
        puts + 1,
        "the adopted file pushes past the hold"
    );
}

#[test]
fn an_answered_first_sync_opens_its_re_fetched_adopted_body() {
    let keys = vault_keys();
    let body = scene("s1scene1", "body");
    let key = keys.key_of(
        "manuscript/a.md",
        &crate::model::IdentOf::Id(crate::model::Ident::parse("s1scene1").expect("an id")),
    );
    let version = crate::model::Version::new("7".to_owned());
    let stamp = crate::model::Stamp {
        counter: 7,
        device: device("dbbbbbbb"),
    };
    let meta = crate::meta::FileMeta {
        path: "manuscript/a.md".to_owned(),
        stamp: stamp.clone(),
        base: None,
        size: body.len() as u64,
        blake3: crate::model::B3::of(&body),
        deflate: false,
        blob: None,
        ident: crate::model::Ident::parse("s1scene1"),
        rule: 1,
    };
    let sealed = crate::vault::seal_file(&keys, &key, &meta, &body).expect("the fixture seals");
    let tomb_meta = crate::meta::TombMeta {
        path: "manuscript/a.md".to_owned(),
        stamp: stamp.clone(),
        base: None,
        ident: crate::model::Ident::parse("s1scene1"),
        rule: 1,
    };
    let sealed_tomb = crate::vault::seal_tomb(&keys, &key, &tomb_meta).expect("the tomb seals");
    let entry = || crate::state::Entry {
        path: "manuscript/a.md".to_owned(),
        version: version.clone(),
        stamp: stamp.clone(),
        base: crate::state::Base::Live {
            blake3: crate::model::B3::of(&body),
            size: body.len() as u64,
        },
        ident: crate::model::Ident::parse("s1scene1"),
        sealed_size: None,
    };
    let answered = || {
        let bind = Binding {
            remote_project_id: Some("p1".to_owned()),
            first_sync: true,
        };
        let mut engine = Engine::new(
            fresh_state("daaaaaaa"),
            0,
            vault_keys(),
            bind,
            MemRemote::hosted().caps(),
            config("1.0.0"),
        )
        .expect("conditions honoured");
        engine.state.entries.insert(key.clone(), entry());
        engine.first_choice = Some(crate::plan::FirstSyncAnswer::KeepBoth);
        engine
    };
    let bind = Binding {
        remote_project_id: Some("p1".to_owned()),
        first_sync: true,
    };
    let mut engine = Engine::new(
        fresh_state("daaaaaaa"),
        0,
        vault_keys(),
        bind,
        MemRemote::hosted().caps(),
        config("1.0.0"),
    )
    .expect("conditions honoured");
    engine.state.entries.insert(key.clone(), entry());
    engine.open_fetched(&key, &version, sealed.bytes());
    assert!(
        !engine.index.contains_key(&(key.clone(), "7".to_owned())),
        "unanswered, the re-fetch stays unopened"
    );
    let mut engine = answered();
    engine.open_fetched(&key, &version, sealed.bytes());
    let object = engine
        .index
        .get(&(key.clone(), "7".to_owned()))
        .expect("the body opens");
    assert!(
        matches!(
            object,
            crate::plan::RemoteObject::File { content, .. } if content == &body
        ),
        "the opened body is the adopted file"
    );
    let mut engine = answered();
    engine.open_fetched(&key, &version, sealed_tomb.bytes());
    let object = engine
        .index
        .get(&(key.clone(), "7".to_owned()))
        .expect("the tomb opens");
    assert!(
        matches!(object, crate::plan::RemoteObject::Tomb { .. }),
        "the opened body is the adopted tombstone"
    );
}

#[test]
fn first_sync_paths_name_what_an_answer_would_replace() {
    let (mut h, b, _ours, _theirs) = first_sync_pair();
    assert_eq!(
        h.devices[b].engine.first_sync_paths(),
        vec!["manuscript/a.md".to_owned()],
        "the differing file is named"
    );
    h.answer(b, AskId::FirstSync, Choice::KeepBoth);
    h.settle();
    assert!(
        h.devices[b].engine.first_sync_paths().is_empty(),
        "no ask standing, no paths"
    );
}

#[test]
fn bulk_paths_name_what_the_guard_counts() {
    let (mut h, a, _survivor) = bulk_pair();
    let mut paths = h.devices[a].engine.bulk_paths();
    paths.sort();
    let mut wanted: Vec<String> = (0..5).map(|n| format!("manuscript/f{n}.md")).collect();
    wanted.sort();
    assert_eq!(paths, wanted, "the five counted files are named");
    h.answer(a, AskId::BulkDelete, Choice::DeleteThem);
    h.settle();
    assert!(
        h.devices[a].engine.bulk_paths().is_empty(),
        "no pause standing, no paths"
    );
}

#[test]
fn first_sync_reasks_on_same_count_version_or_local_substitution() {
    for changed_remote in [false, true] {
        let (mut h, b, _ours, _theirs) = first_sync_pair();
        let changed = scene("s1scene1", "changed after comparison");
        let path = "manuscript/a.md";
        h.answer(b, AskId::FirstSync, Choice::UseSynced);
        if changed_remote {
            h.write(0, path, changed.clone(), Origin::Kalem);
            h.advance(11_000);
            assert!(matches!(h.drive(0), Step::Wait(_)));
        } else {
            h.write(b, path, changed.clone(), Origin::Kalem);
        }
        let before = h.local_files(b);
        assert!(matches!(h.drive(b), Step::Ask(Ask::FirstSync { n: 1 })));
        assert_eq!(h.local_files(b), before, "stale consent overwrote nothing");
        assert_eq!(h.saved_state(b).first_sync.unwrap().answer, None);
    }
}

#[test]
fn first_sync_remote_replacement_resumes_from_staged_bytes_after_tomb() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let path = "manuscript/a.md";
    h.write(a, path, scene("s1scene1", "remote"), Origin::Kalem);
    h.settle();
    let b = h.add_device(true);
    let ours = scene("s1scene2", "local");
    h.write(b, path, ours.clone(), Origin::Kalem);
    h.ping(b);
    h.advance(1_200);
    assert!(matches!(h.drive(b), Step::Ask(Ask::FirstSync { n: 1 })));
    h.answer(b, AskId::FirstSync, Choice::UseThis);
    for _ in 0..200 {
        let terminal = h.step(b);
        if h.remote_files().is_empty() {
            break;
        }
        assert!(
            terminal.is_none(),
            "the tomb is sent before the round waits"
        );
    }
    assert!(h.remote_files().is_empty(), "only the deletion has landed");
    let state = h.saved_state(b).first_sync.expect("the intent is durable");
    let [row] = state.compared.iter().collect::<Vec<_>>()[..] else {
        panic!("one comparison")
    };
    assert!(state.replacements.contains_key(&row.remote_key));
    h.delete(b, path, Origin::Kalem);
    h.crash(b);
    h.advance(11_000);
    assert!(
        matches!(h.drive(b), Step::Wait(_)),
        "no question replays on restart"
    );
    assert_eq!(
        h.remote_files().get(path),
        Some(&ours),
        "the replacement is the staged version"
    );
}

#[test]
fn first_sync_reasks_when_a_different_file_enters_the_compared_set() {
    for removes_first_difference in [true, false] {
        let mut h = Harness::new(true);
        let a = h.add_device(true);
        let first = "manuscript/a.md";
        let second = "manuscript/b.md";
        let first_synced = scene("s1scene1", "synced first");
        let second_synced = scene("s1scene2", "synced second");
        h.write(a, first, first_synced.clone(), Origin::Kalem);
        h.write(a, second, second_synced.clone(), Origin::Kalem);
        h.settle();
        let b = h.add_device(true);
        h.write(
            b,
            first,
            scene("s1scene1", "different first"),
            Origin::Kalem,
        );
        h.write(b, second, second_synced, Origin::Kalem);
        h.ping(b);
        h.advance(1_200);
        assert!(matches!(h.drive(b), Step::Ask(Ask::FirstSync { n: 1 })));
        h.answer(b, AskId::FirstSync, Choice::UseSynced);
        if removes_first_difference {
            h.write(b, first, first_synced, Origin::Kalem);
        }
        let moved = "manuscript/moved.md";
        h.rename(b, second, moved, Origin::Kalem);
        let local_second = scene("s1scene2", "now different second");
        h.write(b, moved, local_second.clone(), Origin::Kalem);
        let count = if removes_first_difference { 1 } else { 2 };
        let step = h.drive(b);
        assert!(
            matches!(step, Step::Ask(Ask::FirstSync { n }) if n == count),
            "fresh comparison was {step:?}"
        );
        assert_eq!(h.local_files(b).get(moved), Some(&local_second));
    }
}

fn drive_through_immediate_wakes(h: &mut Harness, dev: usize) -> Step {
    for _ in 0..8 {
        match h.drive(dev) {
            Step::Wait(Some(until)) if until.as_u64() <= h.now => {}
            terminal => return terminal,
        }
    }
    panic!("no recheck may spin without advancing the clock");
}

#[test]
fn hosted_first_sync_recheck_releases_an_unrelated_edit_while_a_rename_is_locked() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let synced = "manuscript/a.md";
    let locked = "manuscript/b.md";
    let other = "manuscript/other.md";
    let ours = scene("s1scene1", "local words");
    let theirs = scene("s1scene1", "remote words");
    h.write(a, synced, theirs.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    let b = h.add_device(true);
    h.write(b, locked, ours.clone(), Origin::Kalem);
    assert!(matches!(h.drive(b), Step::Ask(Ask::FirstSync { n: 1 })));
    h.lock(b, locked);
    h.answer(b, AskId::FirstSync, Choice::KeepBoth);
    assert!(matches!(
        drive_through_immediate_wakes(&mut h, b),
        Step::Wait(_)
    ));
    assert!(h.saved_state(b).first_sync.is_none());
    assert_eq!(h.local_files(b).get(locked), Some(&ours));
    assert_eq!(h.remote_files().get(synced), Some(&theirs));

    let independent = scene("s1scene2", "independent words");
    h.write(a, other, independent.clone(), Origin::Kalem);
    h.advance(11_000);
    assert!(matches!(h.drive(a), Step::Wait(_)));
    h.ping(b);
    h.advance(1_200);
    assert!(matches!(h.drive(b), Step::Wait(_)));
    assert_eq!(h.local_files(b).get(other), Some(&independent));
    assert_eq!(h.local_files(b).get(locked), Some(&ours));
}

#[test]
fn first_sync_identical_reput_keeps_the_accepted_comparison() {
    use crate::remote::{Cond, Reply};
    use crate::vault::seal_file;
    let (mut h, b, _ours, theirs) = first_sync_pair();
    let path = "manuscript/a.md";
    let key = h.key_of(path, Some("s1scene1"));
    let Ok(Reply::Object { version, body, .. }) =
        h.remote.exec(&RemoteOp::Get { key: key.clone() })
    else {
        panic!("the compared version is present");
    };
    let Ok(crate::vault::Opened::File(file)) = crate::vault::open(&h.keys, &key, body.bytes())
    else {
        panic!("the compared file opens");
    };
    let body = seal_file(&h.keys, &key, &file.meta, &file.content).unwrap();
    let reply = h.remote.exec(&RemoteOp::Put {
        epoch: None,
        key,
        cond: Cond::IfMatch(version.clone()),
        body,
    });
    assert!(matches!(reply, Ok(Reply::Stored { version: Some(new), .. }) if new != version));
    h.answer(b, AskId::FirstSync, Choice::UseSynced);
    assert!(matches!(h.drive(b), Step::Wait(_)));
    assert_eq!(h.local_files(b).get(path), Some(&theirs));
}

#[test]
fn incomplete_first_sync_scan_retains_pending_versions() {
    use crate::model::Version;
    use crate::state::Pending;
    let (mut h, b, _ours, _theirs) = first_sync_pair();
    let path = "manuscript/a.md";
    let key = h.key_of(path, Some("s1scene1"));
    let mut entry = h.devices[0].engine.state().entries[&key].clone();
    let pending_version = entry.version.clone();
    entry.version = Version::new("old".to_owned());
    h.answer(b, AskId::FirstSync, Choice::UseSynced);
    let engine = &mut h.devices[b].engine;
    engine.state.entries.insert(key.clone(), entry);
    engine.state.pending.insert(
        key.clone(),
        Pending {
            version: pending_version.clone(),
            hold: None,
        },
    );
    engine.local_view.as_mut().unwrap().complete = false;
    engine.maybe_plan(crate::model::Millis::from_u64(h.now));
    assert_eq!(engine.state.pending[&key].version, pending_version);
    let plan = engine.plan.as_ref().unwrap();
    assert!(plan.apply.ops.is_empty() && plan.adopt.is_empty() && plan.push.is_empty());
}

#[test]
fn hosted_first_sync_recheck_places_a_vault_file_after_its_name_is_vacated() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let same = "manuscript/a.md";
    let occupied = "manuscript/occupied.md";
    let theirs = scene("s1scene1", "remote words");
    let vault_file = scene("s1scene2", "the vault file");
    let holder = scene("s1scene3", "the local holder");
    h.write(a, same, theirs, Origin::Kalem);
    h.write(a, occupied, vault_file.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    let b = h.add_device(true);
    h.write(b, same, scene("s1scene1", "local words"), Origin::Kalem);
    h.write(b, occupied, holder.clone(), Origin::Kalem);
    assert!(matches!(h.drive(b), Step::Ask(Ask::FirstSync { n: 2 })));
    h.answer(b, AskId::FirstSync, Choice::KeepBoth);
    assert!(matches!(
        drive_through_immediate_wakes(&mut h, b),
        Step::Wait(_)
    ));
    assert!(h.saved_state(b).first_sync.is_none());
    assert_eq!(h.local_files(b).get(occupied), Some(&vault_file));
    assert!(h.local_files(b).values().any(|bytes| bytes == &holder));
}

#[test]
fn a_same_count_bulk_substitution_withdraws_the_old_answer() {
    use crate::engine::Step;
    use crate::state::Pause;
    let (mut h, dev, survivor) = bulk_pair();
    let original = h.key_of("manuscript/f0.md", Some("s1f0"));
    let replacement = h.key_of(&survivor, Some("s1f5"));
    let engine = &mut h.devices[dev].engine;
    let Some(Pause::BulkDelete { mut keys }) = engine.state.pause.clone() else {
        panic!("the first set must be standing");
    };
    keys.retain(|key| key != &original);
    keys.push(replacement);
    keys.sort();
    let plan = crate::plan::Plan {
        pause: Some(Pause::BulkDelete { keys }),
        ask: Some(Ask::BulkDelete { n: 5 }),
        ..crate::plan::Plan::empty(Default::default())
    };
    let local = engine.local_view.clone().unwrap();
    engine.post_plan(crate::model::Millis::from_u64(h.now), plan, &local);
    assert!(!engine.answer(AskId::BulkDelete, Choice::DeleteThem));
    assert!(engine.bulk_approved.is_empty());
    assert_eq!(h.remote_files().len(), 6);
    assert!(matches!(h.drive(dev), Step::Ask(Ask::BulkDelete { n: 5 })));
}

#[test]
fn first_sync_consent_cannot_take_the_set_waiting_to_be_reasked() {
    use crate::engine::Step;
    use crate::gov::Outcome;
    use crate::model::{Lane, Millis};
    use crate::plan::FirstSyncAnswer;
    let (mut h, dev, _, _) = first_sync_pair();
    let second = "manuscript/other.md";
    h.write(
        dev,
        second,
        scene("s1scene2", "local second"),
        Origin::Kalem,
    );
    h.write(0, second, scene("s1scene2", "synced second"), Origin::Kalem);
    h.advance(11_000);
    assert!(matches!(h.drive(0), Step::Wait(_)));
    h.ping(dev);
    h.advance(1_200);
    for _ in 0..20 {
        if h.devices[dev]
            .engine
            .fetch
            .as_ref()
            .is_some_and(|fetch| fetch.get_queue.len() == 1)
        {
            break;
        }
        h.step(dev);
    }
    let engine = &h.devices[dev].engine;
    assert_eq!(
        engine.fetch.as_ref().unwrap().get_queue.len(),
        1,
        "one final GET"
    );
    let now = Millis::from_u64(h.now);
    h.gov.report(
        now,
        Outcome::JsonError {
            lane: Lane::Reads,
            retry_after: Some(10),
        },
        &mut || 0,
    );
    for _ in 0..20 {
        if h.devices[dev].engine.local_ready {
            break;
        }
        h.step(dev);
    }
    let engine = &h.devices[dev].engine;
    assert!(
        engine.local_ready,
        "the paced fetch lets the local scan finish first"
    );
    assert!(engine.ask_is_current(&Ask::FirstSync { n: 1 }));
    h.gov
        .report(now, Outcome::Success { lane: Lane::Reads }, &mut || 0);
    assert!(
        h.step(dev).is_none(),
        "finish the GET without polling out the ask"
    );
    let engine = &mut h.devices[dev].engine;
    assert!(engine.fetch.is_none());
    assert_eq!(engine.state.first_sync.as_ref().unwrap().compared.len(), 2);
    let mut writes = 0;
    assert!(
        !engine.accept_first_sync(FirstSyncAnswer::UseSynced, &mut |_, _| {
            writes += 1;
            Ok(())
        })
    );
    assert_eq!(writes, 0);
    assert!(matches!(h.drive(dev), Step::Ask(Ask::FirstSync { n: 2 })));
    assert_eq!(h.saved_state(dev).first_sync.unwrap().answer, None);
}

#[test]
fn first_sync_waits_when_the_read_no_longer_matches_the_scan() {
    use crate::model::Millis;
    let (mut h, dev, _, _) = first_sync_pair();
    h.answer(dev, AskId::FirstSync, Choice::KeepBoth);
    let engine = &mut h.devices[dev].engine;
    let path = "manuscript/a.md";
    engine
        .local_bytes
        .insert(path.into(), scene("s1scene1", "between autosaves"));
    engine.maybe_plan(Millis::from_u64(h.now));
    assert!(engine.plan.as_ref().unwrap().apply.ops.is_empty());
}

#[test]
fn protection_refusal_keeps_consent_and_the_writer_bytes() {
    use crate::engine::Step;
    use crate::plan::FirstSyncAnswer;
    let (mut h, dev, ours, _) = first_sync_pair();
    h.devices[dev].local.fail_first_sync_protection();
    h.answer(dev, AskId::FirstSync, Choice::UseSynced);
    assert!(matches!(
        drive_through_immediate_wakes(&mut h, dev),
        Step::Wait(_)
    ));
    assert_eq!(h.local_files(dev)["manuscript/a.md"], ours);
    assert!(
        h.devices[dev]
            .engine
            .status_key_notices()
            .iter()
            .any(|notice| notice.kind == crate::plan::KeyKind::FirstSyncProtection)
    );
    assert_eq!(
        h.saved_state(dev)
            .first_sync
            .and_then(|decision| decision.answer),
        Some(FirstSyncAnswer::UseSynced)
    );
}

#[test]
fn an_incomplete_scan_withdraws_first_sync_until_it_can_compare() {
    use crate::engine::Step;
    use crate::model::Millis;
    let (mut h, dev, _, _) = first_sync_pair();
    let engine = &mut h.devices[dev].engine;
    engine.local_view.as_mut().unwrap().complete = false;
    engine.maybe_plan(Millis::from_u64(h.now));
    assert!(!engine.ask_is_current(&Ask::FirstSync { n: 1 }));
    assert!(!engine.answer(AskId::FirstSync, Choice::KeepBoth));
    assert!(engine.plan.as_ref().unwrap().apply.ops.is_empty());
    engine.local_view.as_mut().unwrap().complete = true;
    engine.maybe_plan(Millis::from_u64(h.now));
    assert!(matches!(h.drive(dev), Step::Ask(Ask::FirstSync { n: 1 })));
}

#[test]
fn l35_use_this_answer_survives_the_rename_before_put() {
    l35_use_this_answer_survives_crash(ConsentCrash::Apply);
}

#[test]
fn l36_use_this_answer_reasks_after_post_without_losing_the_edit() {
    l35_use_this_answer_survives_crash(ConsentCrash::Post);
}

#[test]
#[ignore = "L36"]
fn l35_use_this_answer_survives_if_only_the_receipt_is_restored_after_post() {
    l35_use_this_answer_survives_crash(ConsentCrash::PostWithReceipt);
}

#[derive(Clone, Copy, Debug)]
enum ConsentCrash {
    Apply,
    Post,
    PostWithReceipt,
}

fn l35_use_this_answer_survives_crash(crash: ConsentCrash) {
    use crate::sim::{MemLocal, MemLocalConfig};

    let base_path = "manuscript/ch1/a.md";
    let local_path = "manuscript/CH1/a.md";
    let remote_path = "manuscript/ch2/a.md";
    let other_path = "manuscript/b.md";
    let ours = scene("s1scene1", "local edit");
    let theirs = scene("s1scene1", "remote edit");
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(a, base_path, scene("s1scene1", "base"), Origin::Kalem);
    h.settle();

    let b = h.add_device(true);
    h.devices[b].local = MemLocal::new(MemLocalConfig {
        seed: 17,
        case_insensitive: true,
        history: false,
        project_id: Some("p1".to_owned()),
    });
    h.ping(b);
    h.advance(1_200);
    h.settle();
    let key = h.key_of(base_path, Some("s1scene1"));
    assert_eq!(h.saved_state(b).entries[&key].path, base_path);
    assert!(!h.devices[b].engine.first_done);

    h.write(
        a,
        other_path,
        scene("s1scene2", "remote two"),
        Origin::Kalem,
    );
    h.advance(11_000);
    assert!(matches!(h.drive(a), Step::Wait(_)));
    h.write(b, other_path, scene("s1scene2", "local two"), Origin::Kalem);
    h.ping(b);
    h.advance(1_200);
    assert!(matches!(h.drive(b), Step::Ask(Ask::FirstSync { n: 1 })));

    h.rename(a, base_path, remote_path, Origin::Kalem);
    h.write(a, remote_path, theirs.clone(), Origin::Kalem);
    h.advance(11_000);
    assert!(matches!(h.drive(a), Step::Wait(_)));
    assert_eq!(h.remote_files().get(remote_path), Some(&theirs));
    h.rename(b, base_path, local_path, Origin::Kalem);
    h.write(b, local_path, ours.clone(), Origin::Kalem);
    h.ping(b);
    h.advance(11_000);
    assert_eq!(h.local_files(b).get(local_path), Some(&ours));
    drive_a_round(&mut h, b);
    assert_eq!(first_pause_n(&h, b), Some(2));

    h.answer(b, AskId::FirstSync, Choice::UseThis);
    for _ in 0..200 {
        let terminal = h.step(b);
        if h.local_files(b).get(remote_path) == Some(&ours) {
            break;
        }
        assert!(
            terminal.is_none(),
            "the answer must rename the local edit: {terminal:?}"
        );
    }
    assert_eq!(h.local_files(b).get(remote_path), Some(&ours));
    assert_eq!(h.remote_files().get(remote_path), Some(&theirs));
    let plan = h.devices[b]
        .engine
        .plan
        .as_ref()
        .expect("the round is active");
    assert!(matches!(
        plan.apply.ops.as_slice(),
        [ApplyOp::Rename { from, to, .. }] if from == local_path && to == remote_path
    ));
    assert!(plan.adopt.iter().all(|(owner, _)| owner != &key));
    assert!(
        plan.push
            .iter()
            .any(|push| { push.key == key && push.reason == crate::plan::types::PushReason::Edit })
    );
    let saved = h.saved_state(b);
    let consent = saved.first_sync.expect("the answer persisted");
    assert!(consent.answer.is_some());
    assert!(
        consent
            .compared
            .iter()
            .any(|row| { row.remote_key == key.as_str() && row.local_path == local_path })
    );
    let receipt = saved.applying[&key].clone();
    let hash = Some(crate::model::B3::of(&ours));
    assert!(!receipt.place);
    assert_eq!(
        receipt.states,
        vec![
            (local_path.to_owned(), hash),
            (remote_path.to_owned(), hash)
        ]
    );
    let crate::plan::types::RemoteObject::File { version, meta, .. } =
        &h.devices[b].engine.remote_view.objects[&key]
    else {
        panic!("the remote edit was fetched");
    };
    assert_eq!(&receipt.version, version);
    assert_eq!(receipt.stamp, meta.stamp);
    assert!(h.put_keys[b].iter().all(|put| put != &key));

    if !matches!(crash, ConsentCrash::Apply) {
        let step = h.poll_step(b);
        assert!(matches!(step, Step::Persist { .. }), "{step:?}");
        assert!(h.run_staged(b, step).is_none());
        let mut saved = h.saved_state(b);
        assert_eq!(saved.first_sync.as_ref(), Some(&consent));
        assert!(!saved.applying.contains_key(&key));
        assert!(h.put_keys[b].iter().all(|put| put != &key));
        assert_eq!(h.remote_files().get(remote_path), Some(&theirs));
        if matches!(crash, ConsentCrash::PostWithReceipt) {
            saved.applying.insert(key.clone(), receipt);
            h.saved[b].0 = saved.to_json().into_bytes();
        }
    }

    h.crash(b);
    h.advance(11_000);
    let replay = h.drive(b);
    let pushed = h.remote_files().get(remote_path) == Some(&ours);

    if matches!(crash, ConsentCrash::Post) {
        assert!(matches!(replay, Step::Ask(Ask::FirstSync { n: 2 })));
        assert_eq!(h.devices[b].local.get(remote_path), Some(ours.as_slice()));
        assert!(h.devices[b].local.get(local_path).is_none());
        assert_eq!(h.remote_files().get(remote_path), Some(&theirs));
        assert!(h.put_keys[b].iter().all(|put| put != &key));
        return;
    }
    assert!(
        matches!(replay, Step::Wait(_)),
        "the answered comparison should resume"
    );
    assert!(
        pushed,
        "the local edit should reach the vault without another answer"
    );
}

#[test]
fn resolved_first_sync_pause_clears_so_one_sided_work_completes() {
    use crate::engine::Step;
    use crate::state::Pause;

    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let shared = "manuscript/shared.md";
    let remote_only = "manuscript/extra.md";
    let local_bytes = scene("s1shared", "local words");
    let extra_bytes = scene("s1extra", "only on remote");
    h.write(a, shared, scene("s1shared", "remote words"), Origin::Kalem);
    h.write(a, remote_only, extra_bytes.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();

    let b = h.add_device(true);
    h.write(b, shared, local_bytes.clone(), Origin::Kalem);
    assert!(matches!(h.drive(b), Step::Ask(Ask::FirstSync { n: 1 })));
    assert!(matches!(
        h.devices[b].engine.state.pause,
        Some(Pause::FirstSync { n: 1 })
    ));
    assert!(!h.local_files(b).contains_key(remote_only));

    let shared_key = h.key_of(shared, Some("s1shared"));
    let local_view = h.devices[b].engine.local_view.clone().unwrap();
    let empty_plan = crate::plan::Plan::empty(Default::default());
    h.devices[b].engine.unfetched.insert(shared_key.clone());
    h.devices[b]
        .engine
        .clear_resolved_first_sync_pause(&empty_plan, &local_view);
    assert!(
        matches!(
            h.devices[b].engine.state.pause,
            Some(Pause::FirstSync { n: 1 })
        ),
        "unfetched compared key must keep Pause::FirstSync"
    );
    h.devices[b].engine.unfetched.remove(&shared_key);

    h.write(a, shared, local_bytes.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(61_000);
    h.settle();

    assert!(
        h.devices[b].engine.state.pause.is_none(),
        "resolved Pause::FirstSync must clear: {:?}",
        h.devices[b].engine.state.pause
    );
    assert!(
        h.devices[b].engine.state.first_sync.is_some(),
        "state.first_sync stays until first_sync_quiet so a mid-apply restart stays in first sync"
    );
    assert_eq!(h.local_files(b).get(shared), Some(&local_bytes));
    assert_eq!(h.local_files(b).get(remote_only), Some(&extra_bytes));

    h.ping(b);
    h.advance(61_000);
    h.settle();
    assert!(h.devices[b].engine.first_done, "first sync finishes");
    assert!(h.devices[b].engine.state.first_sync.is_none());
}

#[test]
fn missing_blob_remote_file_does_not_freeze_first_sync_for_other_files() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let normal = "manuscript/normal.md";
    let big = "research/big.bin";
    let normal_bytes = scene("s1normal", "ordinary scene");
    let big_bytes = vec![b'x'; 1_200_000];
    h.write(a, normal, normal_bytes.clone(), Origin::Kalem);
    h.write(a, big, big_bytes, Origin::Kalem);
    h.advance(11_000);
    h.settle();

    let blob_key = h.put_keys[a]
        .iter()
        .find(|key| key.is_blob())
        .cloned()
        .expect("big file creates a blob");
    assert!(h.remote.delete_silently(&blob_key, false));

    let b = h.add_device(true);
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(61_000);
    h.settle();

    let big_key = h.key_of(big, None);
    assert!(
        h.devices[b].engine.unfetched.contains(&big_key),
        "missing-blob pointer must stay unfetched"
    );
    assert_eq!(
        h.local_files(b).get(normal),
        Some(&normal_bytes),
        "other remote files must still download during first sync"
    );
    assert!(
        h.devices[b].engine.first_done,
        "a single missing-blob remote file must not freeze first sync"
    );
}
