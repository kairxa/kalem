use super::*;

#[test]
fn event_mid_persist_preserves_dirty_mark() {
    use crate::engine::{Done, Event, PersistSlot};

    let now = crate::model::Millis::from_u64(0);
    let mut engine = bare_engine();
    engine.event(
        now,
        Event::AppUpdated {
            version: "first update".to_owned(),
        },
    );
    engine.emit_persist(PersistSlot::Park);
    assert!(engine.state_dirty && engine.live_save_owed);
    engine.event(
        now,
        Event::AppUpdated {
            version: "second update".to_owned(),
        },
    );
    engine.finish(now, Done::Persisted(Ok(())));
    assert!(engine.state_dirty && engine.live_save_owed);

    engine.emit_persist(PersistSlot::Park);
    engine.finish(now, Done::Persisted(Ok(())));
    assert!(!engine.state_dirty && !engine.live_save_owed);
}

#[test]
fn retry_wakes_persist_blocked_immediately() {
    use crate::engine::{Done, PersistFailed, PersistSlot};

    let now = crate::model::Millis::from_u64(10);
    let mut engine = bare_engine();
    engine.emit_persist(PersistSlot::Park);
    engine.finish(
        now,
        Done::Persisted(Err(PersistFailed(std::io::ErrorKind::StorageFull))),
    );
    assert!(engine.persist_blocked);
    engine.apply_retry();
    assert_eq!(engine.persist_delay, 0);
    assert!(matches!(
        engine.poll(now, &crate::gov::Governor::new(), &mut || 0),
        Step::Persist { .. }
    ));
    engine.finish(now, Done::Persisted(Ok(())));
    assert!(!engine.persist_blocked);
}

#[test]
fn persist_before_first_scan_preserves_strays() {
    use crate::engine::PersistSlot;

    let now = crate::model::Millis::from_u64(0);
    let mut engine = bare_engine();
    let strays = std::collections::BTreeMap::from([("manuscript/stray.md".to_owned(), 512)]);
    engine.state.strays.clone_from(&strays);
    assert!(engine.local_view.is_none());
    let Step::Persist { state, .. } = engine.emit_persist(PersistSlot::Park) else {
        panic!("expected a persist before the first scan");
    };
    let image = crate::state::SyncState::parse(&state).unwrap();
    assert_eq!(image.strays, strays);
    assert_eq!(engine.state.strays, strays);
    engine.finish(now, crate::engine::Done::Persisted(Ok(())));
}

#[test]
fn drive_bound_ends_a_round_that_makes_no_progress() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    let step = h.drive_bounded(a, 0);
    assert!(
        matches!(step, Step::Wait(_)),
        "the bound ends the round idle"
    );
    assert_eq!(h.counts[a].puts, 0, "no PUT ran");
    assert_eq!(h.counts[a].lists, 0, "no fetch ran");
    assert!(h.saved[a].0.is_empty(), "no persist ran");
    let step = h.drive_bounded(a, 1);
    assert!(
        matches!(step, Step::Wait(_)),
        "the bound ends mid-round too"
    );
    assert_eq!(h.counts[a].puts, 0, "still no PUT");
    assert!(h.saved[a].0.is_empty(), "still no persist");
    h.advance(10_000);
    h.settle();
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body"),
        "the scene lands after the abort"
    );
}

#[test]
fn abort_round_keeps_applied_unpersisted_round() {
    let mut h = Harness::new(false);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    let mut applied = false;
    loop {
        match h.step(b) {
            Some(_) => break,
            None => {
                if h.local_files(b).contains_key("manuscript/a.md") {
                    applied = true;
                    break;
                }
            }
        }
    }
    assert!(applied, "the apply ran before the abort");
    let gets = h.counts[b].gets;
    h.devices[b].engine.abort_round();
    h.settle();
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body"),
        "the scene lands after the abort"
    );
    assert!(h.conflict_copies(b).is_empty(), "no duplicate copy");
    assert_eq!(h.counts[b].gets, gets, "no re-download after the abort");
    h.advance(61_000);
    h.settle();
    assert_eq!(
        h.counts[b].gets, gets,
        "the flush refetches nothing already applied"
    );
    assert!(
        h.saved_state(b).applying.is_empty(),
        "the next round clears the applying record"
    );
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body"),
        "the scene still stands"
    );
}

#[test]
fn abort_round_keeps_a_live_resend() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    h.remote.drop_requests(1);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "the lost PUT went out");
    h.devices[a].engine.abort_round();
    h.advance(10_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 3, "the resend survives the abort");
    assert_eq!(
        h.put_bodies[a][2], h.put_bodies[a][1],
        "the resend keeps its sealed bytes across the abort"
    );
    h.settle();
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body plus"),
        "the same bytes land"
    );
}

#[test]
fn abort_round_keeps_an_uploaded_blob() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let body = big_body(11, "s1scene1", 1_000_001);
    h.write(a, "manuscript/big.md", body.clone(), Origin::Kalem);
    loop {
        match h.step(a) {
            Some(_) => break,
            None => {
                if h.counts[a].puts >= 1 {
                    break;
                }
            }
        }
    }
    assert_eq!(h.counts[a].puts, 1, "the blob went out");
    h.devices[a].engine.abort_round();
    h.advance(10_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "the blob and its pointer, once each");
    let blobs = h.put_keys[a]
        .iter()
        .filter(|key| key.as_str().starts_with("b/"))
        .count();
    assert_eq!(blobs, 1, "the blob uploads once, got {blobs}");
    assert_eq!(
        h.remote_files().get("manuscript/big.md").expect("the file"),
        &body,
        "the file lands"
    );
}

#[test]
fn write_park_no_repeat_after_crash() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.remote.set_single_put_max(400);
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    h.write(
        a,
        "manuscript/b.md",
        big_body(1, "s1scene2", 500),
        Origin::Kalem,
    );
    for _ in 0..1000 {
        if h.counts[a].puts == 1 {
            break;
        }
        assert!(h.step(a).is_none(), "a round runs");
    }
    assert_eq!(h.counts[a].puts, 1, "one PUT went out");
    assert_eq!(
        h.devices[a].engine.state().parked.len(),
        1,
        "one write parks"
    );
    h.step(a);
    assert_eq!(
        saved_parks(&h, a),
        1,
        "the park persists before the round ends"
    );
    h.crash(a);
    h.advance(31_000);
    h.settle();
    assert_eq!(
        h.counts[a].puts, 2,
        "no refused PUT repeats after the crash"
    );
}

#[test]
fn read_park_no_repeat_after_crash() {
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
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    h.remote.refuse_key(&key, 500, None);
    for _ in 0..1000 {
        if h.counts[b].gets == 1 {
            break;
        }
        assert!(h.step(b).is_none(), "a round runs");
    }
    assert_eq!(h.counts[b].gets, 1, "one GET went out");
    assert_eq!(
        h.devices[b].engine.state().parked.len(),
        1,
        "one read parks"
    );
    h.step(b);
    assert_eq!(
        saved_parks(&h, b),
        1,
        "the park persists before the round ends"
    );
    h.crash(b);
    h.ping(b);
    h.advance(1_200);
    h.drive(b);
    assert_eq!(
        h.counts[b].gets, 1,
        "no refused GET repeats after the crash"
    );
    assert!(
        !h.local_files(b).contains_key("manuscript/a.md"),
        "nothing applied while parked"
    );
}

#[test]
fn noresend_pause_no_list_after_crash() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let lists = h.counts[a].lists;
    h.remote.refuse_changes(500);
    h.ping(a);
    h.advance(1_200);
    for _ in 0..1000 {
        if h.counts[a].lists == lists + 1 {
            break;
        }
        assert!(h.step(a).is_none(), "a round runs");
    }
    assert_eq!(h.counts[a].lists, lists + 1, "one feed went out");
    assert!(
        matches!(
            h.devices[a].engine.state().pause,
            Some(Pause::NoResend { .. })
        ),
        "reads pause"
    );
    h.step(a);
    assert!(
        saved_noresend_pause(&h, a),
        "the pause persists before the round ends"
    );
    h.crash(a);
    h.ping(a);
    h.advance(1_200);
    h.drive(a);
    assert_eq!(
        h.counts[a].lists,
        lists + 1,
        "no refused feed repeats after the crash"
    );
}

#[test]
fn keep_them_survives_crash_with_parked_tomb_get() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    for n in 0..6 {
        h.write(
            a,
            &format!("manuscript/f{n}.md"),
            scene(&format!("s1f{n}"), "body"),
            Origin::Kalem,
        );
    }
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 6, "six files upload");
    h.ping(b);
    h.advance(1_200);
    h.settle();
    for n in 0..5 {
        h.delete(b, &format!("manuscript/f{n}.md"), Origin::Kalem);
    }
    h.advance(10_000);
    assert!(h.drive_all().is_empty(), "vanishes defer one scan");
    let asks = h.drive_all();
    assert_eq!(asks.len(), 1, "one ask");
    h.answer(b, AskId::BulkDelete, Choice::DeleteThem);
    h.settle();
    assert_eq!(h.remote_files().len(), 1, "five tombs land");
    h.ping(a);
    h.advance(1_200);
    let asks = h.drive_all();
    assert_eq!(asks.len(), 1, "one ask");
    match &asks[0] {
        (dev, Ask::BulkDelete { n }) => {
            assert_eq!(*dev, a, "a is asked");
            assert_eq!(*n, 5, "five tombs counted");
        }
        _ => panic!("a bulk ask, not {:?}", asks[0].1),
    }
    h.crash(a);
    assert!(
        matches!(h.drive(a), Step::Ask(Ask::BulkDelete { n: 5 })),
        "the ask stands after the crash"
    );
    let key4 = h.key_of("manuscript/f4.md", Some("s1f4"));
    h.remote.refuse_key(&key4, 500, None);
    h.answer(a, AskId::BulkDelete, Choice::KeepThem);
    h.settle();
    assert_eq!(
        h.counts[a].puts, 10,
        "four kept pushes land while one tomb parks"
    );
    h.crash(a);
    h.remote.clear_key_refusal(&key4);
    assert!(
        matches!(h.drive(a), Step::Wait(_)),
        "no ask after the crash"
    );
    h.app_updated(a, "1.0.1");
    h.settle();
    assert_eq!(h.local_files(a).len(), 6, "six files stand locally");
    assert_eq!(h.remote_files().len(), 6, "six files stay live");
}

#[test]
fn read_park_blocks_a_blob_follow_until_an_update() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let body = big_body(7, "s1scene1", 1_000_001);
    h.write(a, "manuscript/a.md", body.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "the blob and the pointer upload");
    let bid = crate::crypto::ids::bid(&h.keys.blob, &body);
    let bkey = super::blob_key(&bid).expect("a blob key");
    let b = h.add_device(true);
    h.remote.refuse_key(&bkey, 500, None);
    h.ping(b);
    h.advance(1_200);
    assert!(
        matches!(h.drive(b), Step::Wait(_)),
        "the joiner waits, parked"
    );
    let gets = h.counts[b].gets;
    assert_eq!(gets, 2, "the pointer and one refused blob GET go out");
    assert!(
        h.saved_state(b)
            .parked
            .contains_key(&(bkey.clone(), Lane::Reads)),
        "the blob read parks"
    );
    h.ping(b);
    h.advance(1_200);
    h.drive(b);
    assert_eq!(h.counts[b].gets, gets, "no blob GET repeats while parked");
    h.crash(b);
    h.ping(b);
    h.advance(1_200);
    h.drive(b);
    assert_eq!(
        h.counts[b].gets,
        gets + 1,
        "only the pointer re-opens after the crash"
    );
    h.remote.clear_key_refusal(&bkey);
    h.app_updated(b, "1.0.1");
    h.settle();
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the file"),
        &body,
        "the blob downloads after the update"
    );
}

#[test]
fn read_park_blocks_a_missing_confirm_until_an_update() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(a, "manuscript/a.md", scene("s1scene1", "v1"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    h.write(b, "manuscript/a.md", scene("s1scene1", "v2"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    h.remote.refuse_key(&key, 500, None);
    h.ping(a);
    h.advance(1_200);
    assert!(matches!(h.drive(a), Step::Wait(_)), "a waits, parked");
    assert_eq!(h.counts[a].gets, 1, "one refused GET goes out");
    h.remote.set_hidden(&key, true);
    h.remote.expire_cursors();
    h.ping(a);
    h.advance(1_200);
    assert!(
        matches!(h.drive(a), Step::Wait(_)),
        "a waits on the absence"
    );
    h.advance(61_000);
    h.remote.expire_cursors();
    h.ping(a);
    h.advance(1_200);
    match h.drive(a) {
        Step::Ask(Ask::RemoteMissing { key: missing }) => {
            assert_eq!(missing, key, "the absence asks");
            h.answer(a, AskId::RemoteMissing(key.clone()), Choice::Dismiss);
            assert!(
                matches!(h.drive(a), Step::Wait(_)),
                "a waits after dismissing"
            );
        }
        Step::Wait(_) => {}
        step => panic!("a waits or asks past the confirm, not {step:?}"),
    }
    assert_eq!(h.counts[a].gets, 1, "no confirm GET goes out while parked");
    h.remote.clear_key_refusal(&key);
    h.remote.set_hidden(&key, false);
    h.app_updated(a, "1.0.1");
    h.settle();
    assert_eq!(
        h.local_files(a).get("manuscript/a.md").expect("the file"),
        &scene("s1scene1", "v2"),
        "the file downloads after the update"
    );
}

#[test]
fn crash_between_apply_and_post_persist() {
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
    let mut saw_apply = false;
    loop {
        match h.step(b) {
            Some(_) => break,
            None => {
                if h.local_files(b).contains_key("manuscript/a.md") {
                    saw_apply = true;
                    break;
                }
            }
        }
    }
    assert!(saw_apply, "the apply ran");
    assert!(
        !h.saved_state(b).applying.is_empty(),
        "the crash lands between the apply and its persist"
    );
    h.crash(b);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.settle();
    h.ping_all();
    h.advance(1_200);
    h.settle();
    let want = scene("s1scene1", "body plus");
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &want,
        "the edit stays live"
    );
    assert_eq!(
        h.local_files(a).get("manuscript/a.md").expect("the scene"),
        &want,
        "a keeps the edit"
    );
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the scene"),
        &want,
        "b converges on the edit"
    );
    assert!(h.conflict_copies(b).is_empty(), "no copy from the crash");
    assert!(
        h.saved_state(b).applying.is_empty(),
        "no applying record at rest"
    );
}

#[test]
fn crash_between_put_commit_and_finish() {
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
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    let committed = h.commit_remote_without_finish(a);
    assert!(
        matches!(committed, RemoteOp::Put { .. }),
        "the edit's PUT commits, not {committed:?}"
    );
    h.crash(a);
    h.settle();
    let want = scene("s1scene1", "body plus");
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &want,
        "the committed edit stays live"
    );
    assert_eq!(
        h.local_files(a).get("manuscript/a.md").expect("the scene"),
        &want,
        "a converges on the committed edit"
    );
    let versions = h
        .remote
        .write_log()
        .iter()
        .filter(|entry| entry.key == key)
        .count();
    assert_eq!(versions, 2, "one create and one edit, got {versions}");
    assert_eq!(h.counts[a].puts, 2, "the committed write is adopted");
    let committed_version = h
        .remote
        .write_log()
        .iter()
        .rfind(|entry| entry.key == key)
        .expect("the committed write")
        .version
        .clone();
    assert_eq!(
        h.saved_state(a)
            .entries
            .get(&key)
            .expect("the entry")
            .version,
        committed_version,
        "the entry adopts the committed version"
    );
    assert!(h.conflict_copies(a).is_empty(), "no copy from the crash");
    assert!(
        h.saved_state(a).applying.is_empty(),
        "no applying record at rest"
    );
}

#[test]
fn a_fetched_version_applies_after_a_crash_before_its_apply() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let b = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    h.rename(a, "manuscript/a.md", "manuscript/z.md", Origin::Kalem);
    h.advance(10_000);
    h.drive(a);
    h.ping(b);
    h.advance(1_200);
    let mut saw_pre = false;
    loop {
        match h.step(b) {
            Some(_) => break,
            None => {
                if !h.saved_state(b).applying.is_empty() {
                    saw_pre = true;
                    break;
                }
            }
        }
    }
    assert!(saw_pre, "the pre persist records the rename");
    assert!(
        !h.local_files(b).contains_key("manuscript/z.md"),
        "the apply has not run yet"
    );
    h.crash(b);
    h.ping_all();
    h.advance(1_200);
    h.settle();
    let want = scene("s1scene1", "body");
    assert_eq!(
        h.local_files(b).get("manuscript/z.md").expect("the rename"),
        &want,
        "b converges on the rename after the crash"
    );
    assert!(
        !h.local_files(b).contains_key("manuscript/a.md"),
        "b drops the old path"
    );
    assert!(
        h.saved_state(b).applying.is_empty(),
        "no applying record at rest"
    );
}

#[test]
fn a_move_after_a_crash_adopted_download_pushes() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let b = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.drive(a);
    h.ping(b);
    h.advance(1_200);
    let mut saw_apply = false;
    loop {
        match h.step(b) {
            Some(_) => break,
            None => {
                if h.local_files(b).contains_key("manuscript/a.md") {
                    saw_apply = true;
                    break;
                }
            }
        }
    }
    assert!(saw_apply, "the download applies");
    h.crash(b);
    h.settle();
    assert!(
        h.saved_state(b).applying.is_empty(),
        "the consumed record clears with its adopt"
    );
    h.rename(b, "manuscript/a.md", "manuscript/z.md", Origin::Kalem);
    h.advance(10_000);
    h.drive(b);
    assert_eq!(h.counts[b].puts, 1, "the move pushes");
    h.ping(a);
    h.advance(1_200);
    h.settle();
    let want = scene("s1scene1", "body");
    assert_eq!(
        h.remote_files().get("manuscript/z.md").expect("the move"),
        &want,
        "the move lands"
    );
}

#[test]
fn a_released_park_stays_released_across_a_crash_after_its_try() {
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
    h.remote.set_single_put_max(u64::MAX);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "tiny"),
        Origin::Kalem,
    );
    h.advance(31_000);
    let mut saw_put = false;
    loop {
        match h.step(a) {
            Some(_) => break,
            None => {
                if h.counts[a].puts == 2 {
                    saw_put = true;
                    break;
                }
            }
        }
    }
    assert!(saw_put, "the fitting try goes out");
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    assert_eq!(
        h.remote
            .write_log()
            .iter()
            .filter(|entry| entry.key == key)
            .count(),
        1,
        "the try committed"
    );
    assert!(
        !h.saved_state(a).entries.contains_key(&key),
        "the crash lands before the round's end persist"
    );
    h.crash(a);
    h.settle();
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "tiny"),
        "the fitting edit lands"
    );
    assert!(
        h.saved_state(a).parked.is_empty(),
        "the released park stays released across the crash"
    );
}

#[test]
fn keep_both_copy_survives_crash_before_its_write() {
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
    h.write(
        b,
        "manuscript/a.md",
        scene("s1scene1", "local body"),
        Origin::Kalem,
    );
    h.ping(b);
    h.advance(1_200);
    let asks = h.drive_all();
    assert_eq!(asks.len(), 1, "one ask");
    h.answer(b, AskId::FirstSync, Choice::KeepBoth);
    let batch = h.apply_prefix_without_finish(b, 1);
    assert_eq!(batch.ops.len(), 2, "the answer copies, then writes");
    assert!(
        matches!(batch.ops[0], ApplyOp::Copy { .. }),
        "ours is copied first"
    );
    assert!(
        matches!(batch.ops[1], ApplyOp::Write { .. }),
        "theirs is written second"
    );
    h.crash(b);
    h.settle_answering(|_| Choice::KeepBoth);
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the file"),
        &scene("s1scene1", "body"),
        "theirs stays live"
    );
    assert_eq!(
        h.conflict_copies(b),
        vec![scene("s1scene1", "local body")],
        "ours is kept once"
    );
    assert!(
        h.saved_state(b).applying.is_empty(),
        "no applying record at rest"
    );
}

#[test]
fn an_adoption_report_survives_a_crash_before_the_round_finishes() {
    for hosted in [true, false] {
        let mut h = Harness::new(hosted);
        let a = h.add_device(false);
        let path = "manuscript/locked/locked.md";
        let placed = "manuscript/locked/locked-2.md";
        let opaque = b"---\ntitle: Locked\n---\nHeld.\n".to_vec();
        h.write(a, path, opaque.clone(), Origin::Kalem);
        h.lock(a, path);
        h.advance(11_000);
        h.settle();
        let oid = h.key_of(path, None);
        assert!(
            h.saved_state(a).entries.contains_key(&oid),
            "hosted={hosted}: the locked file synced opaque"
        );
        assert_eq!(
            h.remote_files().get(path),
            Some(&opaque),
            "hosted={hosted}: the vault holds the opaque bytes"
        );
        let edited = b"---\ntitle: Locked\n---\nHeld.\nMore.\n".to_vec();
        h.write(a, path, edited.clone(), Origin::Other);
        h.devices[a].local.set_locked(path, false);
        for _ in 0..10 {
            h.remote.delay_write(1_000_000);
        }
        let puts_before = h.counts[a].puts;
        h.advance(601_000);
        h.poll(a);
        h.ping(a);
        h.drive(a);
        assert_eq!(
            h.remote_files().get(path),
            Some(&opaque),
            "hosted={hosted}: the unfinished round landed nothing"
        );
        assert!(
            h.counts[a].puts - puts_before < 10,
            "hosted={hosted}: the delays covered every push"
        );
        h.crash(a);
        h.remote.heal();
        let mut landed = false;
        for _ in 0..6 {
            h.advance(11_000);
            h.drive(a);
            let saved = h.saved_state(a);
            let tombed = saved
                .entries
                .get(&oid)
                .is_some_and(|entry| matches!(entry.base, crate::state::Base::Tomb));
            if tombed {
                landed = true;
                break;
            }
        }
        assert!(landed, "hosted={hosted}: the old key tombs after the crash");
        let files = h.local_files(a);
        assert!(
            !files.contains_key(placed),
            "hosted={hosted}: no locked-2.md stands: {:?}",
            files.keys().collect::<Vec<_>>()
        );
        assert!(
            !h.remote_files().contains_key(placed),
            "hosted={hosted}: no locked-2.md stands on the vault"
        );
        let ended = files.get(path).cloned().expect("the scene");
        assert_eq!(
            h.remote_files().get(path),
            Some(&ended),
            "hosted={hosted}: the vault ends on the adopted bytes"
        );
        let id = crate::sim::sim_id_line(path, &ended).expect("the adoptee carries its id");
        assert!(
            ended.starts_with(
                format!(
                    "---\nid: {}\ntitle: Locked\n---\nHeld.\nMore.\n",
                    id.as_str()
                )
                .as_bytes()
            ),
            "hosted={hosted}: the holder adopted the edited bytes exactly once"
        );
    }
}

#[test]
fn missing_object_asks_again_after_restart_and_can_be_reuploaded() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let path = "manuscript/a.md";
    let words = scene("s1scene1", "held writer words");
    h.write(a, path, words.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    let key = h.key_of(path, Some("s1scene1"));
    assert!(h.remote.server_delete(&key));

    let fetch = |h: &mut Harness| {
        h.ping(a);
        h.advance(61_200);
        h.drive(a)
    };
    let missing =
        |step| matches!(step, Step::Ask(Ask::RemoteMissing { key: named }) if named == key);
    assert!(
        missing(fetch(&mut h)) || missing(fetch(&mut h)),
        "ask about the lost object"
    );
    h.answer(a, AskId::RemoteMissing(key.clone()), Choice::Dismiss);
    assert!(
        matches!(fetch(&mut h), Step::Wait(_)),
        "dismissed for this run"
    );
    assert_eq!(h.local_files(a).get(path), Some(&words));
    let gets = h.counts[a].gets;
    for _ in 0..3 {
        assert!(matches!(fetch(&mut h), Step::Wait(_)));
    }
    assert_eq!(
        h.counts[a].gets, gets,
        "silent feed rounds do not confirm a dated loss"
    );

    h.crash(a);
    assert!(
        missing(fetch(&mut h)) || missing(fetch(&mut h)),
        "the saved entry rediscovers the loss"
    );
    h.answer(a, AskId::RemoteMissing(key.clone()), Choice::Reupload);
    h.settle();
    assert_eq!(h.remote_files().get(path), Some(&words));
    assert!(!h.devices[a].engine.missing_seen.contains_key(&key));
    assert!(!h.saved_state(a).remote_missing.contains(&key));

    assert!(h.remote.server_delete(&key));
    assert!(
        missing(fetch(&mut h)) || missing(fetch(&mut h)),
        "a new loss asks again after the repair"
    );
    assert_eq!(h.local_files(a).get(path), Some(&words));
}

#[test]
fn refused_missing_create_fetches_the_returned_file_before_retrying() {
    use crate::meta::FileMeta;
    use crate::model::B3;
    use crate::remote::{Cond, Reply};

    let mut h = Harness::new(true);
    let dev = h.add_device(false);
    let path = "manuscript/a.md";
    let id = "s1scene1";
    let original = scene(id, "original words");
    h.write(dev, path, original.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    let key = h.key_of(path, Some(id));
    let entry = h.saved_state(dev).entries[&key].clone();
    assert!(h.remote.server_delete(&key));
    let fetch = |h: &mut Harness| {
        h.ping(dev);
        h.advance(61_200);
        h.drive(dev)
    };
    let lost = |step| matches!(step, Step::Ask(Ask::RemoteMissing { key: named }) if named == key);
    assert!(lost(fetch(&mut h)) || lost(fetch(&mut h)));
    h.answer(dev, AskId::RemoteMissing(key.clone()), Choice::Dismiss);
    assert!(matches!(fetch(&mut h), Step::Wait(_)));
    assert!(matches!(h.drive(dev), Step::Wait(_)));
    assert!(!h.devices[dev].engine.fetch_needed(h.at()));
    assert!(h.saved_state(dev).remote_missing.contains(&key));

    let mut stamp = entry.stamp.clone();
    stamp.counter += 1;
    stamp.device = device("devbbbbb");
    let meta = FileMeta {
        path: path.to_owned(),
        stamp,
        base: Some(entry.stamp),
        size: original.len() as u64,
        blake3: B3::of(&original),
        deflate: false,
        blob: None,
        ident: entry.ident,
        rule: 1,
    };
    let body = crate::vault::seal_file(&h.keys, &key, &meta, &original).expect("return seals");
    let Ok(Reply::Stored {
        version: Some(returned),
        ..
    }) = h.remote.exec(&RemoteOp::Put {
        epoch: None,
        key: key.clone(),
        cond: Cond::IfNoneMatchAny,
        body,
    })
    else {
        panic!("the returned file stores");
    };
    let edit = scene(id, "original words\nnew writer words");
    let before = h.counts[dev];
    let effects = h.effect_kinds[dev].len();
    let writes = h.remote.write_log().len();
    h.write(dev, path, edit.clone(), Origin::Kalem);
    h.advance(11_000);
    for _ in 0..100 {
        assert!(h.step(dev).is_none(), "the refused create must be sent");
        if h.counts[dev].puts > before.puts {
            break;
        }
    }
    assert_eq!(h.counts[dev].puts - before.puts, 1);
    assert_eq!(h.counts[dev].gets, before.gets);
    assert!(!h.devices[dev].engine.missing_confirmed.contains(&key));
    assert!(!h.devices[dev].engine.state().remote_missing.contains(&key));
    for _ in 0..100 {
        assert!(
            h.step(dev).is_none(),
            "the refused create must be followed by a read"
        );
        if h.counts[dev].gets > before.gets {
            break;
        }
    }
    assert!(matches!(h.drive(dev), Step::Wait(_)));
    assert_eq!(
        h.counts[dev].lists, before.lists,
        "no feed fetched the return"
    );
    let requests: Vec<_> = h.effect_kinds[dev][effects..]
        .iter()
        .copied()
        .filter(|kind| matches!(kind, EffectKind::Put | EffectKind::Get))
        .collect();
    assert_eq!(
        requests,
        [EffectKind::Put, EffectKind::Get, EffectKind::Put],
    );
    let landed = &h.remote.write_log()[writes..];
    assert_eq!(landed.len(), 1);
    assert_eq!(landed[0].cond, Cond::IfMatch(returned));
    assert_eq!(h.remote_files().get(path), Some(&edit));
    assert!(!h.saved_state(dev).remote_missing.contains(&key));
}
