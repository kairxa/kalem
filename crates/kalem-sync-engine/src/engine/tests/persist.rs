use super::*;

#[test]
fn a_failed_persist_stops_pushes_until_one_succeeds() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "the first scene uploads");
    h.fail_persist[a] = 100;
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "the PUT precedes its persist");
    assert_eq!(h.fail_persist[a], 99, "the round-end persist failed");
    assert!(
        h.devices[a].engine.status(&h.gov).state_not_saved,
        "the status says so"
    );
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus plus"),
        Origin::Kalem,
    );
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "no push until a persist succeeds");
    assert_eq!(h.fail_persist[a], 99, "no persist before the retry time");
    h.advance(2_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "still stopped");
    assert_eq!(h.fail_persist[a], 98, "the retry ran at 2 s");
    h.fail_persist[a] = 0;
    h.advance(10_000);
    h.drive(a);
    h.settle();
    assert_eq!(h.counts[a].puts, 3, "one push after the persist");
    assert!(
        !h.devices[a].engine.status(&h.gov).state_not_saved,
        "saved again"
    );
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body plus plus"),
        "the latest lands"
    );
}

#[test]
fn failed_persist_stops_applies_too() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    h.fail_persist[b] = 100;
    let mut saw_apply = false;
    loop {
        match h.step(b) {
            Some(crate::engine::Step::Wait(_)) => break,
            Some(other) => panic!("a wait, not {other:?}"),
            None => {
                if let Some(crate::local::LocalOp::Apply(_)) = h.last_local.take() {
                    saw_apply = true;
                }
            }
        }
    }
    assert!(!saw_apply, "no apply runs while persists fail");
    assert!(
        !h.local_files(b).contains_key("manuscript/a.md"),
        "the bytes stay off the disk until a persist succeeds"
    );
    assert!(
        h.devices[b].engine.status(&h.gov).state_not_saved,
        "the status says so"
    );
    h.fail_persist[b] = 0;
    h.advance(10_000);
    h.settle();
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body"),
        "the download lands after the persist"
    );
}

#[test]
fn applying_is_persisted_before_every_apply() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    let mut saw_record = false;
    let mut saw_apply = false;
    loop {
        match h.step(b) {
            Some(_) => break,
            None => {
                if h.counts[b].persists > 0 && !saw_apply {
                    let saved = h.saved_state(b);
                    if !saved.applying.is_empty() {
                        saw_record = true;
                    }
                }
                if h.local_files(b).contains_key("manuscript/a.md") {
                    saw_apply = true;
                }
            }
        }
    }
    assert!(saw_record, "applying is persisted before the apply");
    assert!(saw_apply, "the apply ran");
    assert!(
        h.saved_state(b).applying.is_empty(),
        "received records clear after the apply"
    );
}

#[test]
fn applying_recorded_for_rename_receive() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert!(
        h.local_files(b).contains_key("manuscript/a.md"),
        "b downloads first"
    );
    h.rename(a, "manuscript/a.md", "manuscript/b.md", Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.remote_files().len(), 1, "one file stays live");
    h.ping(b);
    h.advance(1_200);
    let mut saw_rename = false;
    let mut saw_record = false;
    let mut saw_states = false;
    loop {
        match h.step(b) {
            Some(crate::engine::Step::Wait(_)) => break,
            Some(other) => panic!("a wait, not {other:?}"),
            None => {
                if let Some(crate::local::LocalOp::Apply(batch)) = h.last_local.take() {
                    saw_rename = saw_rename
                        || batch
                            .ops
                            .iter()
                            .any(|op| matches!(op, ApplyOp::Rename { .. }));
                } else if !saw_rename {
                    for record in h.saved_state(b).applying.values() {
                        if !record.place && !record.states.is_empty() {
                            saw_record = true;
                            let paths: Vec<&str> = record
                                .states
                                .iter()
                                .map(|(path, _)| path.as_str())
                                .collect();
                            saw_states = saw_states
                                || (paths.contains(&"manuscript/a.md")
                                    && paths.contains(&"manuscript/b.md"));
                        }
                    }
                }
            }
        }
    }
    assert!(saw_rename, "the rename applies");
    assert!(saw_record, "the Pre persist records the rename");
    assert!(saw_states, "the record names both paths");
    h.settle();
    assert!(
        h.saved_state(b).applying.is_empty(),
        "received records clear after the apply"
    );
    assert_eq!(
        h.local_files(b).get("manuscript/b.md").expect("moved"),
        &scene("s1scene1", "body"),
        "the rename lands"
    );
}

#[test]
fn applying_recorded_for_tombstone_remove() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert!(
        h.local_files(b).contains_key("manuscript/a.md"),
        "b downloads first"
    );
    h.delete(a, "manuscript/a.md", Origin::Kalem);
    h.advance(11_000);
    h.drive(a);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "the tomb pushes");
    h.ping(b);
    h.advance(1_200);
    let mut saw_remove = false;
    let mut saw_record = false;
    loop {
        match h.step(b) {
            Some(crate::engine::Step::Wait(_)) => break,
            Some(other) => panic!("a wait, not {other:?}"),
            None => {
                if let Some(crate::local::LocalOp::Apply(batch)) = h.last_local.take() {
                    saw_remove = saw_remove
                        || batch
                            .ops
                            .iter()
                            .any(|op| matches!(op, ApplyOp::Remove { .. }));
                } else if !saw_remove {
                    saw_record = saw_record
                        || h.saved_state(b).applying.values().any(|record| {
                            !record.place
                                && record
                                    .states
                                    .iter()
                                    .any(|(path, _)| path == "manuscript/a.md")
                        });
                }
            }
        }
    }
    assert!(saw_remove, "the remove applies");
    assert!(saw_record, "the Pre persist records the remove");
    h.settle();
    assert!(
        h.saved_state(b).applying.is_empty(),
        "received records clear after the apply"
    );
    assert!(
        !h.local_files(b).contains_key("manuscript/a.md"),
        "the tomb lands"
    );
}

#[test]
fn applying_recorded_for_placement() {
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
    h.ping(a);
    h.advance(1_200);
    h.settle();
    h.advance(61_000);
    h.ping(a);
    h.advance(1_200);
    let mut saw_rename = false;
    let mut saw_place = false;
    loop {
        match h.step(a) {
            Some(crate::engine::Step::Wait(_)) => break,
            Some(other) => panic!("a wait, not {other:?}"),
            None => {
                if let Some(crate::local::LocalOp::Apply(batch)) = h.last_local.take() {
                    saw_rename = saw_rename
                        || batch
                            .ops
                            .iter()
                            .any(|op| matches!(op, ApplyOp::Rename { .. }));
                } else if !saw_rename {
                    saw_place = saw_place
                        || h.saved_state(a)
                            .applying
                            .values()
                            .any(|record| record.place && !record.states.is_empty());
                }
            }
        }
    }
    assert!(saw_rename, "the placement renames");
    assert!(saw_place, "the Pre persist records the placement");
    h.settle();
    assert!(
        !h.local_files(a).contains_key("manuscript/Scene.md"),
        "the loser moved"
    );
    assert!(
        h.saved_state(a).applying.is_empty(),
        "the placement record clears"
    );
}

#[test]
fn strays_survive_a_restart() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/note.md",
        b"no id here\n".to_vec(),
        Origin::Other,
    );
    h.lock(a, "manuscript/note.md");
    h.settle();
    let saved = h.saved_state(a);
    assert!(
        saved.strays.contains_key("manuscript/note.md"),
        "each persist records the stray"
    );
    assert_eq!(h.counts[a].puts, 0, "the stray uploads nothing");
    h.crash(a);
    h.advance(10_000);
    let asks = h.drive_all();
    assert!(asks.is_empty(), "a listed stray asks nothing");
}

#[test]
fn pushes_past_the_lease_persist_the_floor_first() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    for n in 0..65 {
        let id = format!("f{n:05}");
        h.write(
            a,
            &format!("manuscript/f{n:02}.md"),
            scene(&id, "body"),
            Origin::Kalem,
        );
    }
    for _ in 0..50 {
        let before = (h.counts[a].puts, h.saved[a].0.clone(), h.saved[a].1);
        loop {
            match h.step(a) {
                Some(crate::engine::Step::Ask(ask)) => panic!("unexpected ask: {ask:?}"),
                Some(crate::engine::Step::Wait(_)) => break,
                Some(_) => panic!("step runs effects itself"),
                None => {
                    if h.counts[a].puts >= 65 {
                        assert!(!h.saved[a].0.is_empty(), "a persist precedes the 65th PUT");
                        assert_eq!(
                            h.saved_state(a).lease,
                            128,
                            "the lease persists before the 65th PUT"
                        );
                        assert_eq!(h.saved[a].1, 128, "the floor persists before the 65th PUT");
                    }
                }
            }
        }
        if (h.counts[a].puts, h.saved[a].0.clone(), h.saved[a].1) == before {
            break;
        }
    }
    assert_eq!(h.counts[a].puts, 65, "every file uploads");
    assert_eq!(h.remote_files().len(), 65, "every file lands");
    assert_eq!(h.saved_state(a).lease, 128, "the lease steps past 64");
    assert_eq!(h.saved[a].1, 128, "the floor rides the persist");
}

#[test]
fn a_park_dropped_seal_still_owes_its_lease_persist() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.remote.set_single_put_max(400);
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    h.settle();
    assert_eq!(h.saved_state(a).parked.len(), 1, "the key parks");
    let lease = reboot_at_the_lease_edge(&mut h, a);
    assert_eq!(lease, 64, "the first push took one lease step");
    h.remote.set_single_put_max(u64::MAX);
    h.advance(31_000);
    h.write(
        a,
        "manuscript/a.md",
        big_body(1, "s1scene1", 500),
        Origin::Kalem,
    );
    h.write(
        a,
        "manuscript/b.md",
        scene("s1scene2", "small"),
        Origin::Kalem,
    );
    h.advance(11_000);
    let checked = drive_checking_the_lease(&mut h, a);
    assert_eq!(checked, 1, "b.md's PUT is checked");
    assert_eq!(h.saved_state(a).parked.len(), 1, "a.md stays parked");
    assert!(
        h.remote_files().contains_key("manuscript/b.md"),
        "b.md lands"
    );
}

#[test]
fn a_staged_cycle_persists_the_lease_before_its_blob_members_pointer() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.object_max(a, Some(2_000_000));
    h.write(a, "manuscript/a.md", scene("s1scene1", "a"), Origin::Kalem);
    h.write(a, "manuscript/b.md", scene("s2scene1", "b"), Origin::Kalem);
    h.advance(10_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "both scenes upload");
    let ka = h.key_of("manuscript/a.md", Some("s1scene1"));
    let kb = h.key_of("manuscript/b.md", Some("s2scene1"));
    assert!(ka < kb, "the blob member sorts first: {ka:?} vs {kb:?}");
    let lease = reboot_at_the_lease_edge(&mut h, a);
    assert_eq!(lease, 64, "the uploads took one lease step");
    h.rename(a, "manuscript/a.md", "manuscript/tmp.md", Origin::Kalem);
    h.rename(a, "manuscript/b.md", "manuscript/a.md", Origin::Kalem);
    h.rename(a, "manuscript/tmp.md", "manuscript/b.md", Origin::Kalem);
    let big = big_body(3, "s1scene1", 1_000_001);
    h.write(a, "manuscript/b.md", big.clone(), Origin::Kalem);
    h.advance(31_000);
    let mut checked = 0;
    for _ in 0..10 {
        checked += drive_checking_the_lease(&mut h, a);
    }
    assert_eq!(checked, 2, "both pointers are checked");
    assert_eq!(h.counts[a].puts, 5, "one blob plus two pointers");
    let remote = h.remote_files();
    assert_eq!(
        remote.get("manuscript/b.md").expect("a moved"),
        &big,
        "a lands at b's name"
    );
    assert_eq!(
        remote.get("manuscript/a.md").expect("b moved"),
        &scene("s2scene1", "b"),
        "b lands at a's name"
    );
}

#[test]
fn parks_survive_a_restart() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    h.remote.set_single_put_max(400);
    h.write(
        b,
        "manuscript/b.md",
        big_body(3, "s1scene2", 500),
        Origin::Kalem,
    );
    let key_a = h.key_of("manuscript/a.md", Some("s1scene1"));
    h.remote.refuse_key(&key_a, 500, None);
    h.ping(b);
    h.advance(1_200);
    h.drive(b);
    assert_eq!(h.counts[b].puts, 1, "the write went out refused");
    assert_eq!(h.counts[b].gets, 1, "the read went out refused");
    assert_eq!(h.saved_state(b).parked.len(), 2, "both lanes park");
    h.crash(b);
    assert_eq!(h.saved_state(b).parked.len(), 2, "parks survive");
    h.write(
        b,
        "manuscript/b.md",
        big_body(4, "s1scene2", 500),
        Origin::Kalem,
    );
    h.advance(31_000);
    h.drive(b);
    assert_eq!(h.counts[b].puts, 1, "no PUT while write-parked");
    h.ping(b);
    h.advance(1_200);
    h.drive(b);
    assert_eq!(h.counts[b].gets, 1, "no GET while read-parked");
}

#[test]
fn a_pending_hold_survives_a_restart() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    let listed = h.remote.exec(&RemoteOp::List {
        prefix: crate::remote::Prefix::F,
        after: None,
    });
    let Ok(crate::remote::Reply::Listed { items, .. }) = listed else {
        panic!("the listing lists");
    };
    let current = items.first().expect("one file").version.clone();
    let body = scene("s1scene1", "body plus");
    let meta = crate::meta::FileMeta {
        path: "manuscript/a.md".to_owned(),
        stamp: crate::model::Stamp {
            counter: 99,
            device: device("dbbbbbbb"),
        },
        base: None,
        size: body.len() as u64,
        blake3: crate::model::B3::of(&body),
        deflate: false,
        blob: None,
        ident: crate::model::Ident::parse("s1scene1"),
        rule: 2,
    };
    let sealed = crate::vault::seal_file(&h.keys, &key, &meta, &body).expect("the fixture seals");
    let stored = h.remote.exec(&RemoteOp::Put {
        epoch: None,
        key: key.clone(),
        cond: crate::remote::Cond::IfMatch(current),
        body: sealed,
    });
    assert!(
        matches!(
            stored,
            Ok(crate::remote::Reply::Stored {
                version: Some(_),
                ..
            })
        ),
        "the newer version plants"
    );
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    h.drive(b);
    assert_eq!(h.counts[b].gets, 1, "one GET for the newer version");
    assert!(h.local_files(b).is_empty(), "nothing applies");
    let saved = h.saved_state(b);
    let hold = &saved.pending.get(&key).expect("pending").hold;
    assert!(
        matches!(hold, Some(PendingHold::NeedsUpdate { app }) if app == "1.0.0"),
        "the hold names the app"
    );
    h.crash(b);
    let saved = h.saved_state(b);
    let hold = &saved.pending.get(&key).expect("pending").hold;
    assert!(
        matches!(hold, Some(PendingHold::NeedsUpdate { app }) if app == "1.0.0"),
        "the hold survives"
    );
    h.ping(b);
    h.advance(1_200);
    h.drive(b);
    assert_eq!(h.counts[b].gets, 1, "no second GET under the same app");
}

#[test]
fn engine_new_covers_an_uncovered_lease_with_the_floor() {
    let mut state = fresh_state("daaaaaaa");
    state.lease = 64;
    state.lamport = 0;
    let bind = Binding {
        remote_project_id: Some("p1".to_owned()),
        first_sync: true,
    };
    let engine = Engine::new(
        state,
        0,
        vault_keys(),
        bind,
        MemRemote::hosted().caps(),
        config("1.0.0"),
    )
    .expect("conditions honoured");
    assert_eq!(
        engine.state.lamport, 64,
        "the clock starts above the uncovered lease"
    );
    assert_eq!(engine.state.lease, 64, "the lease still stands");
}

#[test]
fn a_round_start_consumes_a_path_s_stale_trigger() {
    let bind = Binding {
        remote_project_id: Some("p1".to_owned()),
        first_sync: false,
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
    let now = crate::model::Millis::from_u64(1_000_000);
    engine.sched.scan_started(now);
    engine.sched.note_stale("manuscript/a.md");
    engine.sched.note_stale("manuscript/a.md");
    assert!(engine.sched.scan_due(now), "two stales force a rescan");
    engine.start_round(now, false);
    engine.sched.scan_started(now);
    assert!(
        !engine.sched.scan_due(now),
        "the round consumed the trigger"
    );
}

#[test]
fn a_failed_persist_keeps_its_kind_until_one_succeeds() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    assert_eq!(h.devices[a].engine.status(&h.gov).state_error, None);
    h.fail_persist[a] = 100;
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.drive(a);
    assert_eq!(h.fail_persist[a], 99, "the round-end persist failed");
    let status = h.devices[a].engine.status(&h.gov);
    assert!(status.state_not_saved, "the status says so");
    assert_eq!(
        status.state_error,
        Some(std::io::ErrorKind::Other),
        "the kind rides along"
    );
    h.fail_persist[a] = 0;
    h.advance(10_000);
    h.drive(a);
    h.settle();
    let status = h.devices[a].engine.status(&h.gov);
    assert!(!status.state_not_saved, "saved again");
    assert_eq!(status.state_error, None, "the kind clears with the block");
}
