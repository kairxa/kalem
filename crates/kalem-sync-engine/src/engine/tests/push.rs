use super::*;

#[test]
fn a_push_parked_on_backoff_drops_when_the_file_changes() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let ka = h.key_of("manuscript/a.md", Some("s1scene1"));
    let kb = h.key_of("manuscript/b.md", Some("s2scene1"));
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.write(
        a,
        "manuscript/b.md",
        scene("s2scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let puts = h.counts[a].puts;
    assert!(puts >= 2, "both scenes upload, got {puts}");
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body two"),
        Origin::Kalem,
    );
    h.write(
        a,
        "manuscript/b.md",
        scene("s2scene1", "body two"),
        Origin::Kalem,
    );
    h.settle();
    h.advance(10_000);
    h.remote.busy_next(1, Some(120));
    h.drive(a);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body three"),
        Origin::Kalem,
    );
    h.write(
        a,
        "manuscript/b.md",
        scene("s2scene1", "body three"),
        Origin::Kalem,
    );
    h.advance(61_000);
    let keys = h.put_keys[a].len();
    h.drive(a);
    assert_eq!(h.put_keys[a].len(), keys, "the queue still waits");
    h.advance(200_000);
    h.settle();
    let state = h.saved_state(a);
    for (key, id, name) in [(&ka, "s1scene1", "a"), (&kb, "s2scene1", "b")] {
        let entry = state.entries.get(key).expect("the entry");
        let body = scene(id, "body three");
        assert_eq!(
            entry.base,
            crate::state::Base::Live {
                blake3: crate::model::B3::of(&body),
                size: body.len() as u64,
            },
            "scene {name} adopts what it sent"
        );
    }
    let remote = h.remote_files();
    assert_eq!(
        remote.get("manuscript/a.md").expect("scene a"),
        &scene("s1scene1", "body three"),
        "a's newest bytes land"
    );
    assert_eq!(
        remote.get("manuscript/b.md").expect("scene b"),
        &scene("s2scene1", "body three"),
        "b's newest bytes land"
    );
    assert!(h.saved_state(a).pause.is_none(), "a rests unpaused");
}

#[test]
fn a_claim_waits_when_its_vacate_parks() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let holder = h.key_of("manuscript/ch1/scene4.md", Some("h1scene4"));
    let newcomer = h.key_of("manuscript/ch1/scene4.md", Some("n1scene1"));
    h.write(
        a,
        "manuscript/ch1/scene4.md",
        scene("h1scene4", "held"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.settle();
    assert!(h.counts[a].puts >= 1, "the holder uploads");
    h.rename(
        a,
        "manuscript/ch1/scene4.md",
        "manuscript/ch1/scene2.md",
        Origin::Kalem,
    );
    h.write(
        a,
        "manuscript/ch1/scene4.md",
        scene("n1scene1", "new"),
        Origin::Kalem,
    );
    h.settle();
    h.advance(10_000);
    h.remote.refuse_key(&holder, 413, None);
    h.drive(a);
    h.settle();
    h.advance(61_000);
    h.settle();
    let state = h.saved_state(a);
    assert!(
        state.parked.contains_key(&(holder.clone(), Lane::Writes)),
        "the vacate parks"
    );
    assert_eq!(
        state.entries.get(&holder).expect("the holder").path,
        "manuscript/ch1/scene4.md",
        "the holder still holds its fold"
    );
    assert_eq!(
        state.entries.get(&newcomer).expect("the newcomer").path,
        "manuscript/ch1/scene4-2.md",
        "the claim takes a free name, not the taken fold"
    );
    let local = h.local_files(a);
    assert!(
        local.contains_key("manuscript/ch1/scene4-2.md"),
        "ours is renamed first"
    );
    assert!(h.saved_state(a).pause.is_none(), "a rests unpaused");
}

#[test]
fn provisional_k6_refused_put_backs_off_writes_only() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    h.remote.refuse_next(1, 500);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "the refused push went out");
    assert!(!h.gov.admits(h.at(), Lane::Writes), "writes back off");
    assert!(h.gov.admits(h.at(), Lane::Reads), "reads still admit");
    h.advance(10_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 3, "the retry went out");
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body plus"),
        "the retry lands"
    );
}

#[test]
fn provisional_k6_lost_pauses_both_and_resends_same_bytes() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    assert_eq!(h.remote_files().len(), 1, "the scene lands first");
    h.remote.lose_replies(1);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "the lost PUT went out");
    assert!(!h.gov.admits(h.at(), Lane::Writes), "writes pause");
    assert!(!h.gov.admits(h.at(), Lane::Reads), "reads pause too");
    let until = h
        .gov
        .wait_until(h.at(), Lane::Writes)
        .expect("writes back off")
        .as_u64();
    let waited = until.saturating_sub(h.at().as_u64());
    assert!(
        (1_600..=2_400).contains(&waited),
        "2 s within ±20%: {waited}"
    );
    h.advance(waited - 1);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "no resend before the backoff ends");
    h.advance(1);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 3, "the resend goes at the backoff's end");
    assert_eq!(
        h.put_bodies[a].len(),
        3,
        "every PUT is captured, got {}",
        h.put_bodies[a].len()
    );
    assert_eq!(
        h.put_bodies[a][2], h.put_bodies[a][1],
        "the resend sends identical sealed bytes"
    );
    assert_eq!(
        crate::model::B3::of(&h.put_bodies[a][2]),
        crate::model::B3::of(&h.put_bodies[a][1]),
        "the resend hashes identically"
    );
    h.settle();
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body plus"),
        "the same bytes land"
    );
}

#[test]
fn retry_counts_one_tap_a_minute() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    h.remote.refuse_next(1, 500);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "the refused push went out");
    assert!(!h.gov.admits(h.at(), Lane::Writes), "writes back off");
    h.remote.refuse_next(1, 500);
    h.hint(a, Hint::Retry);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 3, "the tap's write went out");
    assert!(!h.gov.admits(h.at(), Lane::Writes), "the credit is spent");
    h.hint(a, Hint::Retry);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 3, "no write without a credit");
    assert!(!h.gov.admits(h.at(), Lane::Writes), "no second credit");
    h.advance(10_000);
    h.settle();
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body plus"),
        "the scene lands"
    );
}

#[test]
fn repetition_holds_the_third_other_change_until_a_command_write() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(
        a,
        "manuscript/p.md",
        scene("s1scene1", "base"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let puts = h.counts[a].puts;
    assert_eq!(puts, 1, "the scene uploads");
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit1"));
    assert_eq!(h.counts[a].puts, puts + 1, "the first Other change pushes");
    h.ping(b);
    h.advance(1_200);
    h.settle();
    h.write(
        b,
        "manuscript/p.md",
        scene("s1scene1", "from-b"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.ping(a);
    h.advance(1_200);
    h.settle();
    assert_eq!(
        h.local_files(a).get("manuscript/p.md").expect("p"),
        &scene("s1scene1", "from-b"),
        "a applies b's edit"
    );
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit2"));
    assert_eq!(h.counts[a].puts, puts + 2, "the second Other change pushes");
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit3"));
    assert_eq!(h.counts[a].puts, puts + 2, "the third Other change is held");
    assert_eq!(
        h.remote_files().get("manuscript/p.md").expect("p"),
        &scene("s1scene1", "edit2"),
        "only two edits landed"
    );
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit4"));
    assert_eq!(h.counts[a].puts, puts + 2, "Other never releases");
    h.write(
        a,
        ".kalem/stats/day.csv",
        b"day,words\n".to_vec(),
        Origin::Other,
    );
    h.advance(11_000);
    h.settle();
    assert!(
        h.local_files(a).contains_key(".kalem/stats/day.csv"),
        "the stats file stands"
    );
    assert_eq!(
        h.remote_files().get("manuscript/p.md").expect("p"),
        &scene("s1scene1", "edit2"),
        "the hold survives .kalem/ activity"
    );
    h.advance(3 * 3_600_000);
    h.settle();
    assert_eq!(
        h.remote_files().get("manuscript/p.md").expect("p"),
        &scene("s1scene1", "edit2"),
        "the hold survives three idle hours"
    );
    assert_eq!(
        h.local_files(a).get("manuscript/p.md").expect("p"),
        &scene("s1scene1", "edit4"),
        "the edits wait locally"
    );
    h.write(
        a,
        "manuscript/p.md",
        scene("s1scene1", "released"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(
        h.remote_files().get("manuscript/p.md").expect("p"),
        &scene("s1scene1", "released"),
        "the command write pushes"
    );
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit5"));
    assert_eq!(
        h.remote_files().get("manuscript/p.md").expect("p"),
        &scene("s1scene1", "edit5"),
        "the count restarted"
    );
}

#[test]
fn retry_releases_the_repetition_hold() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/p.md",
        scene("s1scene1", "base"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let puts = h.counts[a].puts;
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit1"));
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit2"));
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit3"));
    assert_eq!(h.counts[a].puts, puts + 2, "the third Other change is held");
    h.hint(a, Hint::Retry);
    h.drive(a);
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit4"));
    h.ping(a);
    h.advance(1_200);
    h.settle();
    h.advance(11_000);
    h.settle();
    assert_eq!(
        h.remote_files().get("manuscript/p.md").expect("p"),
        &scene("s1scene1", "edit4"),
        "the next Other change pushes after Retry"
    );
}

#[test]
fn rescans_run_only_on_new_candidates_and_cadence() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/p.md",
        scene("s1scene1", "base"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let (lists, scans, puts) = (h.counts[a].lists, h.counts[a].scans, h.counts[a].puts);
    h.advance(60_000);
    h.drive(a);
    assert_eq!(h.counts[a].scans, scans, "no trigger, no scan");
    assert_eq!(h.counts[a].lists, lists, "no trigger, no fetch");
    h.delete(a, "manuscript/p.md", Origin::Kalem);
    h.advance(11_000);
    h.drive(a);
    assert_eq!(h.counts[a].scans, scans + 1, "the push round scans");
    assert_eq!(h.counts[a].puts, puts, "the tomb waits a scan");
    assert!(h.remote_files().contains_key("manuscript/p.md"), "p stands");
    h.drive(a);
    assert_eq!(
        h.counts[a].scans,
        scans + 3,
        "the candidate earned a rescan"
    );
    assert_eq!(h.counts[a].puts, puts + 1, "the tomb pushes");
    assert!(
        !h.remote_files().contains_key("manuscript/p.md"),
        "p is tombed"
    );
    h.drive(a);
    h.drive(a);
    h.drive(a);
    assert_eq!(h.counts[a].scans, scans + 3, "no trigger, no scan, again");
    h.advance(600_000);
    h.drive(a);
    assert_eq!(h.counts[a].scans, scans + 4, "the cadence rescans");
    assert_eq!(h.counts[a].puts, puts + 1, "the cadence pushes nothing");
    assert_eq!(h.counts[a].lists, lists, "the cadence fetches nothing");
}

#[test]
fn held_push_rests_until_change() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/p.md",
        scene("s1scene1", "base"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let puts = h.counts[a].puts;
    assert_eq!(puts, 1, "the scene uploads");
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit1"));
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit2"));
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit3"));
    assert_eq!(h.counts[a].puts, puts + 2, "the third Other change is held");
    for _ in 0..2 {
        let scans = h.counts[a].scans;
        let now = h.at().as_u64();
        let step = h.drive(a);
        let Step::Wait(when) = step else {
            panic!("a wait, not {step:?}");
        };
        assert_eq!(h.counts[a].scans, scans, "a held push scans nothing");
        assert_eq!(h.counts[a].puts, puts + 2, "a held push sends nothing");
        assert!(
            when.is_some_and(|time| time.as_u64() > now),
            "a held push waits past now, got {when:?} at {now}"
        );
    }
}

#[test]
fn settled_collision_arms_no_wake() {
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
    h.advance(11_000);
    h.settle();
    let (lists, scans) = (h.counts[b].lists, h.counts[b].scans);
    h.advance(61_000);
    let now = h.at().as_u64();
    let step = h.drive(b);
    let Step::Wait(when) = step else {
        panic!("a wait, not {step:?}");
    };
    assert_eq!(h.counts[b].lists, lists, "no fetch without a hint");
    assert_eq!(h.counts[b].scans, scans, "no round without a trigger");
    assert!(
        when.is_some_and(|time| time.as_u64() > now),
        "a settled collision waits past now, got {when:?} at {now}"
    );
}

#[test]
fn doubt_recheck_fetches_once_per_60s() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    plant_foreign(
        &mut h,
        &key,
        "manuscript/a.md",
        scene("s1scene1", "foreign"),
    );
    h.ping(a);
    h.advance(1_200);
    h.drive(a);
    h.remote.refuse_key(&key, 500, None);
    h.advance(61_000);
    let (lists, gets) = (h.counts[a].lists, h.counts[a].gets);
    let step = h.drive(a);
    assert!(
        matches!(step, Step::Wait(_)),
        "the recheck drive rests, not {step:?}"
    );
    assert_eq!(h.counts[a].lists, lists + 1, "one recheck fetch goes");
    assert_eq!(h.counts[a].gets, gets + 1, "one recheck GET goes");
    assert!(
        h.saved_state(a)
            .parked
            .contains_key(&(key.clone(), Lane::Reads)),
        "the refused GET parks the key's reads"
    );
    let (lists, gets) = (h.counts[a].lists, h.counts[a].gets);
    let step = h.drive(a);
    assert!(
        matches!(step, Step::Wait(_)),
        "the repeat drive rests, not {step:?}"
    );
    assert_eq!(h.counts[a].lists, lists, "a doubt fetches once per 60 s");
    assert_eq!(h.counts[a].gets, gets, "a parked doubt sends no GET");
    h.advance(61_000);
    let (lists, gets) = (h.counts[a].lists, h.counts[a].gets);
    let step = h.drive(a);
    assert!(
        matches!(step, Step::Wait(_)),
        "the parked drive rests, not {step:?}"
    );
    assert_eq!(h.counts[a].lists, lists, "a parked doubt arms no fetch");
    assert_eq!(h.counts[a].gets, gets, "a parked doubt sends no GET");
}

#[test]
fn paused_412_push_waits_for_update() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let puts = h.counts[a].puts;
    assert_eq!(puts, 1, "the scene uploads");
    h.remote.refuse_changes(500);
    h.ping(a);
    h.advance(1_200);
    h.drive(a);
    assert!(
        matches!(h.saved_state(a).pause, Some(Pause::NoResend { .. })),
        "the refused Changes pauses reads"
    );
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    plant_foreign(
        &mut h,
        &key,
        "manuscript/a.md",
        scene("s1scene1", "foreign"),
    );
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(11_000);
    let mut last = Step::Wait(None);
    for _ in 0..3 {
        last = h.drive(a);
    }
    assert_eq!(
        h.counts[a].puts,
        puts + 1,
        "one PUT under pause, then silence"
    );
    assert!(
        matches!(h.saved_state(a).pause, Some(Pause::NoResend { .. })),
        "reads stay paused"
    );
    let Step::Wait(when) = last else {
        panic!("a wait, not {last:?}");
    };
    let now = h.at().as_u64();
    assert!(
        when.is_none_or(|time| time.as_u64() > now),
        "a paused 412 waits past now, got {when:?} at {now}"
    );
}

#[test]
fn backed_off_lane_sleeps_through_backoff() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.remote.refuse_next(1, 500);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.drive(a);
    let puts = h.counts[a].puts;
    assert_eq!(puts, 2, "the refused push went out");
    assert!(!h.gov.admits(h.at(), Lane::Writes), "writes back off");
    let until = h
        .gov
        .wait_until(h.at(), Lane::Writes)
        .expect("writes back off")
        .as_u64();
    assert!(until > h.at().as_u64(), "the backoff ends past now");
    let scans = h.counts[a].scans;
    let step = h.drive(a);
    let Step::Wait(when) = step else {
        panic!("a wait, not {step:?}");
    };
    assert_eq!(h.counts[a].puts, puts, "no PUT while backed off");
    assert_eq!(h.counts[a].scans, scans, "no round while backed off");
    assert_eq!(
        when.map(|time| time.as_u64()),
        Some(until),
        "the wait sleeps through the backoff"
    );
}

#[test]
fn parked_rename_idles_without_abort() {
    use crate::engine::Step;
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "the scene uploads");
    h.remote.set_single_put_max(400);
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    h.advance(31_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "one refused PUT");
    assert_eq!(h.saved_state(a).parked.len(), 1, "the key parks");
    h.rename(a, "manuscript/a.md", "manuscript/b.md", Origin::Kalem);
    h.advance(300);
    h.poll(a);
    h.advance(11_000);
    let scans = h.counts[a].scans;
    let step = h.drive_bounded(a, 200);
    assert!(
        matches!(step, Step::Wait(_)),
        "the parked rename rests, not {step:?}"
    );
    assert_eq!(h.counts[a].puts, 2, "no PUT while parked");
    assert!(
        h.counts[a].scans <= scans + 3,
        "a parked rename idles, got {} scans over one drive",
        h.counts[a].scans - scans
    );
    let scans = h.counts[a].scans;
    let step = h.drive(a);
    assert!(
        matches!(step, Step::Wait(_)),
        "the second drive rests, not {step:?}"
    );
    assert_eq!(h.counts[a].scans, scans, "no round without a trigger");
    assert_eq!(h.counts[a].puts, 2, "still no PUT while parked");
}

#[test]
fn new_vault_starts_above_floor() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let id = h.devices[a].id.clone();
    let caps = h.remote.caps();
    h.devices[a].engine = Engine::new(
        fresh_state(&id),
        128,
        vault_keys(),
        Binding {
            remote_project_id: Some("p1".to_owned()),
            first_sync: true,
        },
        caps,
        config("1.0.0"),
    )
    .expect("the caps honour conditions");
    assert!(
        h.devices[a].engine.state().lamport >= 128,
        "the clock starts at the floor, got {}",
        h.devices[a].engine.state().lamport
    );
    assert!(
        h.devices[a].engine.state().lease >= 128,
        "the lease starts at the floor, got {}",
        h.devices[a].engine.state().lease
    );
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let saved = h.saved_state(a);
    let entry = saved.entries.values().next().expect("one entry");
    assert_eq!(
        entry.stamp.counter, 129,
        "the first stamp counts past the floor"
    );
    assert!(
        saved.lease >= entry.stamp.counter,
        "the lease covers the stamp, got lease {} for counter {}",
        saved.lease,
        entry.stamp.counter
    );
}

#[test]
fn applies_do_not_release_repetition_hold() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(
        a,
        "manuscript/p.md",
        scene("s1scene1", "base"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let puts = h.counts[a].puts;
    assert_eq!(puts, 1, "the scene uploads");
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit1"));
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit2"));
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit3"));
    assert_eq!(h.counts[a].puts, puts + 2, "the third Other change is held");
    h.ping(b);
    h.advance(1_200);
    h.settle();
    h.write(
        b,
        "manuscript/p.md",
        scene("s1scene1", "from-b"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.ping(a);
    h.advance(1_200);
    h.settle();
    assert_eq!(
        h.local_files(a).get("manuscript/p.md").expect("p"),
        &scene("s1scene1", "from-b"),
        "a applies b's edit"
    );
    assert!(
        !h.conflict_copies(a).is_empty(),
        "the clash keeps ours once"
    );
    h.write(
        b,
        "manuscript/p.md",
        scene("s1scene1", "from-b-again"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.ping(a);
    h.advance(1_200);
    h.settle();
    assert_eq!(
        h.local_files(a).get("manuscript/p.md").expect("p"),
        &scene("s1scene1", "from-b-again"),
        "a applies b's second edit"
    );
    other_edit(&mut h, a, "manuscript/p.md", scene("s1scene1", "edit4"));
    assert_eq!(
        h.counts[a].puts,
        puts + 2,
        "the hold survives the clash apply"
    );
}

#[test]
fn a_lost_state_holds_a_received_id_less_file_plain() {
    let mut h = Harness::new(true);
    let path = "manuscript/ch1/x.md";
    let body = b"no id line here\n".to_vec();
    let key = h.key_of(path, None);
    h.plant_file(&key, path, None, body.clone());
    let a = h.add_device(false);
    h.settle();
    assert_eq!(
        h.devices[a].local.get(path),
        Some(body.as_slice()),
        "the received file lands plain"
    );
    let engine = &h.devices[a].engine;
    assert!(
        engine.state.entries.contains_key(&key),
        "the device holds the received key before the loss"
    );
    h.lose_state(a);
    h.settle_answering(|_| Choice::KeepBoth);
    h.advance(61_000);
    h.ping(a);
    h.settle_answering(|_| Choice::KeepBoth);
    let words = |bytes: &[u8]| bytes.windows(15).any(|w| w == b"no id line here");
    let scenes: Vec<String> = h.devices[a]
        .local
        .list_prefix("manuscript/")
        .into_iter()
        .filter(|at| h.devices[a].local.get(at).is_some_and(words))
        .collect();
    assert_eq!(
        scenes,
        vec![path.to_owned()],
        "one scene stays one on the disk"
    );
    assert_eq!(
        h.devices[a].local.get(path),
        Some(body.as_slice()),
        "the received file stays plain after the lost state"
    );
    assert!(
        h.devices[a].engine.state.entries.contains_key(&key),
        "first sync adopts the received key"
    );
    let remote = h.remote_files();
    let copies: Vec<&String> = remote
        .iter()
        .filter(|(_, bytes)| words(bytes))
        .map(|(at, _)| at)
        .collect();
    assert_eq!(copies, vec![path], "one scene stays one in the vault");
}

#[test]
fn a_locked_write_names_its_key_until_the_write_lands() {
    const LOCKED: &str = "a file is locked or can't be written; sync retries when it changes";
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
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    h.lock(a, "manuscript/a.md");
    h.write(
        b,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.drive(b);
    h.ping(a);
    h.advance(1_200);
    h.drive(a);
    let status = h.devices[a].engine.status(&h.gov);
    assert!(
        status.notices.iter().any(|n| n.text == LOCKED),
        "the round notice stands: {:?}",
        status.notices
    );
    assert_eq!(
        status
            .key_notices
            .iter()
            .filter(|n| n.key.as_ref() == Some(&key) && n.text == LOCKED)
            .count(),
        1,
        "the locked write's key carries the notice once: {:?}",
        status.key_notices
    );
    h.devices[a].engine.apply_retry();
    assert!(
        !h.devices[a]
            .engine
            .status(&h.gov)
            .key_notices
            .iter()
            .any(|n| n.text == LOCKED),
        "the notice follows the park"
    );
    h.devices[a].local.set_locked("manuscript/a.md", false);
    h.hint(a, Hint::Retry);
    h.drive(a);
    h.advance(2_000);
    h.settle();
    assert_eq!(
        h.local_files(a).get("manuscript/a.md").map(Vec::as_slice),
        Some(scene("s1scene1", "body plus").as_slice()),
        "the write landed"
    );
    let status = h.devices[a].engine.status(&h.gov);
    assert!(
        !status.key_notices.iter().any(|n| n.text == LOCKED),
        "the notice goes once the write lands: {:?}",
        status.key_notices
    );
}

#[test]
fn a_failed_op_with_no_record_names_the_keys_at_its_paths() {
    const LOCKED: &str = "a file is locked or can't be written; sync retries when it changes";
    let keys = vault_keys();
    let id = |s: &str| crate::model::IdentOf::Id(crate::model::Ident::parse(s).expect("an id"));
    let stayer = keys.key_of("manuscript/ch2/m.md", &id("g1scene1"));
    let mover = keys.key_of("research/n.md", &id("n1note01"));
    let copied = scene("n1note01", "copied");
    let mut state = fresh_state("daaaaaaa");
    for (key, path, ident) in [
        (&stayer, "manuscript/ch2/m.md", "g1scene1"),
        (&mover, "research/n.md", "n1note01"),
    ] {
        let body = scene(ident, "synced");
        state.entries.insert(
            key.clone(),
            crate::state::Entry {
                path: path.to_owned(),
                version: crate::model::Version::new("7".to_owned()),
                stamp: crate::model::Stamp {
                    counter: 7,
                    device: device("dbbbbbbb"),
                },
                base: crate::state::Base::Live {
                    blake3: crate::model::B3::of(&body),
                    size: body.len() as u64,
                },
                ident: crate::model::Ident::parse(ident),
                sealed_size: None,
            },
        );
    }
    let bind = Binding {
        remote_project_id: Some("p1".to_owned()),
        first_sync: false,
    };
    let mut engine = Engine::new(
        state,
        0,
        keys,
        bind,
        MemRemote::hosted().caps(),
        config("1.0.0"),
    )
    .expect("conditions honoured");
    engine.local_view = Some(crate::local::LocalView {
        files: std::collections::BTreeMap::from([(
            "manuscript/ch2/m.md".to_owned(),
            crate::local::LocalEntry {
                size: copied.len() as u64,
                blake3: Some(crate::model::B3::of(&copied)),
                ident: id("n1note01"),
            },
        )]),
        stashes: std::collections::BTreeMap::new(),
        project_id: None,
        complete: true,
        case_insensitive: false,
        adopted: Vec::new(),
    });
    let now = crate::model::Millis::from_u64(1_000_000);
    let mut plan = crate::plan::Plan::empty(Default::default());
    plan.apply.ops = vec![ApplyOp::Rename {
        from: "manuscript/ch2/m.md".to_owned(),
        to: "manuscript/ch2/m-2.md".to_owned(),
        expect: crate::model::B3::of(&copied),
    }];
    plan.owners.push(crate::plan::types::OpOwners::File(
        crate::plan::types::OpKeys::single(&mover),
    ));
    engine.plan = Some(plan);
    engine.complete_apply(
        now,
        vec![crate::local::Outcome::Failed(
            crate::local::LocalFail::Locked,
        )],
    );
    let gov = crate::gov::Governor::new();
    let status = engine.status(&gov);
    assert!(
        status.notices.iter().any(|n| n.text == LOCKED),
        "the round notice stands: {:?}",
        status.notices
    );
    for (key, name) in [
        (&stayer, "the entry at the path"),
        (&mover, "the file's key"),
    ] {
        assert_eq!(
            status
                .key_notices
                .iter()
                .filter(|n| n.key.as_ref() == Some(key) && n.text == LOCKED)
                .count(),
            1,
            "{name} carries the park's notice once: {:?}",
            status.key_notices
        );
    }
    engine.apply_retry();
    assert!(
        !engine
            .status(&gov)
            .key_notices
            .iter()
            .any(|n| n.text == LOCKED),
        "the notice follows the park"
    );
}

#[test]
fn a_parked_path_arms_no_push_round_or_wake() {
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
    let at = crate::model::Millis::from_u64;
    engine.sched.scan_started(at(1_000_000));
    engine.sched.note_change(
        at(1_000_000),
        "manuscript/a.md",
        crate::sched::SchedOrigin::Other,
    );
    assert!(engine.push_armed(at(1_061_000)), "a due path arms a round");
    engine.apply_failed_cooldown.insert(
        "manuscript/a.md".to_owned(),
        (1_000_000, crate::local::LocalFail::Locked),
    );
    assert!(
        !engine.push_armed(at(1_061_000)),
        "a parked path arms no round"
    );
    assert_eq!(
        engine.sched.next_push_wake(at(1_061_000), |path| engine
            .push_path_actionable(at(1_061_000), path)),
        None,
        "nor a push wake: the cadence's rescan releases the park"
    );
    engine.event(
        at(1_100_000),
        crate::engine::Event::Local(crate::local::LocalEvent::Changed {
            path: "manuscript/a.md".to_owned(),
            by: Origin::Other,
        }),
    );
    assert!(
        engine.push_armed(at(1_161_000)),
        "a change at the path releases it"
    );
}

#[test]
fn a_scan_keeps_a_hook_s_cause_that_a_confirm_dropped() {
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
    let now = crate::model::Millis::from_u64(1_000);
    engine.event(
        now,
        crate::engine::Event::Local(crate::local::LocalEvent::Changed {
            path: "manuscript/a.md".to_owned(),
            by: Origin::Kalem,
        }),
    );
    engine.note_confirmed("manuscript/a.md", engine.change_epoch);
    let view_of = |body: &str| {
        let bytes = scene("s1other01", body);
        crate::local::LocalView {
            files: std::collections::BTreeMap::from([(
                "manuscript/a.md".to_owned(),
                crate::local::LocalEntry {
                    size: bytes.len() as u64,
                    blake3: Some(crate::model::B3::of(&bytes)),
                    ident: crate::model::IdentOf::Id(
                        crate::model::Ident::parse("s1other01").expect("an id"),
                    ),
                },
            )]),
            stashes: std::collections::BTreeMap::new(),
            project_id: None,
            complete: true,
            case_insensitive: false,
            adopted: Vec::new(),
        }
    };
    engine.complete_scan(now, view_of("body"));
    assert_eq!(
        engine.change_origins.get("manuscript/a.md"),
        Some(&crate::sched::SchedOrigin::Kalem),
        "the planner reads the hook's cause"
    );
    engine.note_confirmed("manuscript/a.md", engine.change_epoch);
    engine.complete_scan(now, view_of("body plus"));
    assert_eq!(
        engine.change_origins.get("manuscript/a.md"),
        Some(&crate::sched::SchedOrigin::Unknown),
        "an unreported diff stays unknown"
    );
}

#[test]
fn a_cached_round_waits_for_its_first_proof_after_two_lost_pages() {
    use crate::engine::Io;
    use crate::model::Lane;

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "offline"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.remote.drop_requests(2);
    let mut pages = 0;
    for _ in 0..80 {
        let step = h.poll_step(a);
        match step {
            Step::Io(Io::Remote(op @ RemoteOp::Changes { .. })) => {
                pages += 1;
                h.run_staged(a, Step::Io(Io::Remote(op)));
            }
            Step::Io(Io::Remote(RemoteOp::Put { ref epoch, .. })) => {
                assert_eq!(pages, 3, "both losses and a proven page precede writes");
                assert!(epoch.is_some(), "the first PUT carries its proof");
                h.run_staged(a, step);
                assert_eq!(h.remote.write_log().len(), 1);
                return;
            }
            Step::Wait(Some(at)) if at > h.at() => h.advance(at.as_u64() - h.at().as_u64()),
            other => {
                assert!(
                    !matches!(other, Step::Io(Io::Remote(ref op)) if op.lane() == Lane::Writes)
                );
                assert!(
                    h.run_staged(a, other).is_none(),
                    "the edit must survive until recovery"
                );
            }
        }
    }
    panic!("the edit did not land");
}

#[test]
fn stale_epoch_holds_and_old_sends_are_never_replayed() {
    use crate::engine::Io;
    use crate::model::ProofEpoch;
    use crate::remote::Fault;

    for scenario in ["stale reply", "old in-flight PUT", "old resend"] {
        let mut h = Harness::new(true);
        h.remote = MemRemote::hosted_with_epoch();
        let a = h.add_device(false);
        h.write(
            a,
            "manuscript/a.md",
            scene("s1scene1", "edited"),
            Origin::Kalem,
        );
        h.advance(11_000);
        let mut emitted = false;
        for _ in 0..40 {
            let step = h.poll_step(a);
            if let Step::Io(Io::Remote(RemoteOp::Put { ref epoch, .. })) = step {
                assert!(epoch.is_some());
                emitted = true;
                break;
            }
            assert!(h.run_staged(a, step).is_none());
        }
        assert!(emitted);
        let at = h.at();
        let engine = &mut h.devices[a].engine;
        match scenario {
            "stale reply" => assert!(!engine.finish_remote(at, Err(Fault::StaleEpoch).into())),
            "old resend" => {
                assert!(engine.finish_remote(at, Err(Fault::Lost).into()));
                assert!(engine.resend.is_some());
                engine.proof_epoch = ProofEpoch::parse("another-epoch");
            }
            _ => engine.proof_epoch = ProofEpoch::parse("another-epoch"),
        }
        assert!(
            matches!(h.poll_step(a), Step::Wait(None)),
            "{scenario} holds"
        );
        let status = h.devices[a].engine.status(&h.gov);
        assert!(status.epoch_held);
        assert!(!status.relist_paused);
        assert!(h.remote.write_log().is_empty());
    }
}

#[test]
fn a_locally_declined_write_is_dropped_for_a_fresh_plan() {
    use crate::engine::Io;
    use crate::remote::Fault;

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    h.gov = crate::gov::Governor::with_policy(crate::gov::Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "edited"),
        Origin::Kalem,
    );
    h.advance(11_000);
    let first = loop {
        let step = h.poll_step(a);
        if let Step::Io(Io::Remote(op @ RemoteOp::Put { .. })) = step {
            break op;
        }
        assert!(h.run_staged(a, step).is_none());
    };
    let at = h.at();
    let used = h.gov.day_used(at);
    let before = h.gov.wait_until(at, Lane::Writes);
    h.gov
        .report_remote(at, &first, &Err(Fault::MissingWriteEpoch), &mut || 0);
    assert_eq!(h.gov.day_used(at), used, "nothing was sent");
    assert_eq!(h.gov.wait_until(at, Lane::Writes), before);
    let engine = &mut h.devices[a].engine;
    engine.proof_epoch = None;
    engine.epoch_confirmed = false;
    assert!(!engine.finish_remote(at, Err(Fault::MissingWriteEpoch).into()));
    assert!(engine.sending.is_none() && engine.resend.is_none());
    engine.start_round(at, false);
    assert!(
        engine.fetch_forced,
        "a cached round preserves the owed fetch"
    );
    let mut fetched = false;
    for _ in 0..40 {
        let step = h.poll_step(a);
        match step {
            Step::Io(Io::Remote(ref op @ RemoteOp::Put { .. })) => {
                assert!(fetched, "the abandoned write needs a new reconciliation");
                assert!(*op != first, "the old seal is never replayed");
                h.run_staged(a, step);
                assert_eq!(h.remote.write_log().len(), 1);
                return;
            }
            Step::Io(Io::Remote(RemoteOp::Changes { .. })) => fetched = true,
            Step::Wait(Some(wake)) if !fetched && wake == at => continue,
            _ => {}
        }
        assert!(h.run_staged(a, step).is_none());
    }
    panic!("the replanned write did not land");
}

#[test]
fn a_missing_write_epoch_outside_boot_holds_without_retrying() {
    use crate::engine::{Outstanding, PutSlot};
    use crate::model::ProofEpoch;
    use crate::remote::Fault;

    for needs_epoch in [true, false] {
        let mut h = Harness::new(true);
        let a = h.add_device(false);
        let at = h.at();
        let engine = &mut h.devices[a].engine;
        engine.caps.needs_write_epoch = needs_epoch;
        engine.proof_epoch = needs_epoch.then(|| ProofEpoch::parse("established").unwrap());
        engine.epoch_confirmed = needs_epoch;
        engine.outstanding = Some(Outstanding::Put {
            sent: None,
            slot: PutSlot::Push,
            fenced: true,
        });
        assert!(!engine.finish_remote(at, Err(Fault::MissingWriteEpoch).into()));
        let status = engine.status(&h.gov);
        assert!(status.epoch_held);
        assert!(!status.relist_paused);
        assert!(!engine.fetch_forced);
        assert!(matches!(h.poll_step(a), Step::Wait(None)));
        h.advance(3_600_000);
        assert!(matches!(h.poll_step(a), Step::Wait(None)));
    }
}

#[test]
fn epoch_retry_salvages_a_lost_tomb_resend() {
    use crate::engine::Io;
    use crate::remote::Fault;

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let dev = h.add_device(false);
    let path = "manuscript/a.md";
    let key = h.key_of(path, Some("s1scene1"));
    h.write(dev, path, scene("s1scene1", "before delete"), Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    h.advance(11_000);
    h.settle();
    assert!(h.devices[dev].engine.state.entries.contains_key(&key));
    h.delete(dev, path, Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    h.advance(11_000);
    for _ in 0..80 {
        let step = h.poll_step(dev);
        if matches!(step, Step::Io(Io::Remote(RemoteOp::Put { .. }))) {
            let now = h.at();
            let engine = &mut h.devices[dev].engine;
            let send = engine.sending.as_ref().unwrap();
            assert_eq!(send.push.key, key);
            assert!(send.push.blake3.is_none());
            let stamp = send.stamp.clone().unwrap();
            assert!(engine.finish_remote(now, Err(Fault::Lost).into()));
            assert!(engine.resend.is_some());
            engine.hold_epoch(None);
            engine.apply_retry();
            assert!(engine.resend.is_none());
            assert_eq!(
                engine
                    .resend_info
                    .as_ref()
                    .map(|info| &info.descriptor.stamp),
                Some(&stamp),
            );
            return;
        }
        if let Some(Step::Wait(Some(wake))) = h.run_staged(dev, step) {
            h.advance(wake.as_u64().saturating_sub(h.at().as_u64()).max(1));
        }
    }
    panic!("the delete did not emit a tomb");
}

#[test]
fn sealed_put_never_emitted_is_not_salvaged() {
    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let dev = h.add_device(false);
    h.write(
        dev,
        "manuscript/a.md",
        scene("s1scene1", "pending"),
        Origin::Kalem,
    );
    h.advance(11_000);
    for _ in 0..80 {
        let step = h.poll_step(dev);
        if matches!(step, Step::Persist { .. })
            && h.devices[dev]
                .engine
                .sending
                .as_ref()
                .is_some_and(|send| send.sealed.is_some())
        {
            let engine = &mut h.devices[dev].engine;
            assert!(!engine.sending.as_ref().unwrap().commit_emitted);
            engine.hold_epoch(None);
            engine.apply_retry();
            assert!(engine.resend_info.is_none());
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("the initial seal did not stop at its lease save");
}

fn staged_thinning_put() -> (Harness, usize, RemoteOp) {
    use crate::engine::Io;

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let dev = h.add_device(false);
    h.write(
        dev,
        "manuscript/a.md",
        scene("s1scene1", "a draft"),
        Origin::Kalem,
    );
    h.hint(dev, Hint::Hidden);
    h.advance(11_000);
    for _ in 0..80 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op @ RemoteOp::Put { .. })) = step {
            return (h, dev, op);
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("no live PUT to refuse");
}

#[test]
fn thinning_busy_clamps_past_and_excessive_deadlines() {
    use crate::gov::{BACKOFF_MAX_MS, BACKOFF_MIN_MS};
    use crate::model::Millis;
    use crate::remote::{Fault, RemoteResult};

    for (offered, expected) in [(0, BACKOFF_MIN_MS), (u64::MAX, BACKOFF_MAX_MS)] {
        let (mut h, dev, op) = staged_thinning_put();
        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        assert!(!engine.finish_remote(
            now,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch: op.write_epoch().cloned(),
                result: Err(Fault::ThinningBusy(offered)),
                budget_key: None,
            }
        ));
        assert_eq!(
            engine.thinning_until,
            Some(Millis::from_u64(now.as_u64() + expected))
        );
    }
}

fn refuse_thinning(
    h: &mut Harness,
    dev: usize,
    op: &RemoteOp,
    wait: u64,
    changed: bool,
) -> crate::model::Millis {
    use crate::model::Millis;
    use crate::remote::Fault;

    let now = h.at();
    let until = Millis::from_u64(now.as_u64() + wait);
    if changed {
        h.remote.bump_proof_epoch();
    }
    let reply = h.remote.read_fault(Fault::ThinningBusy(wait));
    h.gov.report_remote(now, op, &reply.result, &mut || 20);
    assert!(!h.devices[dev].engine.finish_remote(now, reply));
    until
}

#[test]
fn thinning_busy_on_write_keeps_proofs_and_epoch_confirmed() {
    use crate::engine::Stage;
    use crate::model::Version;
    use crate::plan::RemoteObject;

    let (mut h, dev, op) = staged_thinning_put();
    let RemoteOp::Put { key, .. } = &op else {
        unreachable!()
    };
    let engine = &mut h.devices[dev].engine;
    let v1 = Version::new("v1".into());
    engine.plant_blob_proof("verified".into(), v1.clone());
    engine.blob_cache.insert("verified".into(), vec![1]);
    engine.uploaded_blobs.insert("uploaded".into());
    engine
        .pointer_bids
        .insert((key.clone(), "v1".into()), "verified".into());
    engine.index.insert(
        (key.clone(), "v1".into()),
        RemoteObject::Same { version: v1 },
    );
    let proofs = (
        engine.blob_proofs.clone(),
        engine.blob_cache.clone(),
        engine.uploaded_blobs.clone(),
        engine.index.clone(),
        engine.pointer_bids.clone(),
    );
    let proof_epoch = engine.proof_epoch.clone();
    assert!(engine.epoch_confirmed);
    let until = refuse_thinning(&mut h, dev, &op, 7_000, false);
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.stage, Stage::Idle);
    assert!(!engine.epoch_held);
    assert!(engine.epoch_confirmed);
    assert_eq!(engine.proof_epoch, proof_epoch);
    assert_eq!(engine.thinning_until, Some(until));
    assert_eq!(
        proofs,
        (
            engine.blob_proofs.clone(),
            engine.blob_cache.clone(),
            engine.uploaded_blobs.clone(),
            engine.index.clone(),
            engine.pointer_bids.clone()
        )
    );
}

#[test]
fn thinning_busy_on_write_yields_to_idle_so_own_reads_and_other_vaults_continue() {
    use crate::engine::Io;

    let (mut h, dev, op) = staged_thinning_put();
    let until = refuse_thinning(&mut h, dev, &op, 60_000, false);
    h.ping(dev);
    h.advance(1_200);
    let now = h.at();
    assert!(now < until);
    assert!(matches!(
        h.poll_step(dev),
        Step::Io(Io::Remote(RemoteOp::Changes { .. }))
    ));

    let mut other_book = Harness::new(true);
    other_book.remote = MemRemote::hosted_with_epoch();
    other_book.gov = h.gov.clone();
    let other = other_book.add_device(false);
    other_book.write(
        other,
        "manuscript/b.md",
        scene("s2scene2", "other vault"),
        Origin::Kalem,
    );
    other_book.hint(other, Hint::Hidden);
    other_book.advance(now.as_u64().saturating_sub(other_book.at().as_u64()));
    other_book.drive(other);
    assert_eq!(other_book.remote.write_log().len(), 1);
}

#[test]
fn thinning_busy_carrying_another_epoch_holds_and_keeps_until() {
    use crate::model::Version;

    let (mut h, dev, op) = staged_thinning_put();
    h.devices[dev]
        .engine
        .plant_blob_proof("proved".into(), Version::new("v1".into()));
    let until = refuse_thinning(&mut h, dev, &op, 7_000, true);
    let engine = &h.devices[dev].engine;
    assert!(engine.epoch_held);
    assert!(!engine.epoch_confirmed);
    assert!(engine.no_blob_proven());
    assert!(engine.ledger_version("proved").is_some());
    assert_eq!(engine.thinning_until, Some(until));
}

fn staged_thinning_resend() -> (Harness, usize, RemoteOp) {
    use crate::engine::Io;
    use crate::remote::Fault;

    let (mut h, dev, original) = staged_thinning_put();
    let now = h.at();
    assert!(
        h.devices[dev]
            .engine
            .finish_remote(now, Err(Fault::Lost).into())
    );
    assert!(matches!(h.poll_step(dev), Step::Io(Io::Remote(op)) if op == original));
    (h, dev, original)
}

fn next_thinning_remote(h: &mut Harness, dev: usize) -> RemoteOp {
    use crate::engine::Io;

    for _ in 0..40 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op)) = step {
            return op;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("nothing reached the remote");
}

#[test]
fn thinning_busy_caps_retry_after_and_arms_next_wake() {
    use crate::engine::Io;

    let (mut h, dev, op) = staged_thinning_put();
    let until = refuse_thinning(&mut h, dev, &op, 2_000, false);
    for _ in 0..40 {
        let step = h.poll_step(dev);
        if let Step::Wait(wake) = step {
            assert_eq!(wake, Some(until));
            assert_eq!(h.devices[dev].engine.wake(h.at(), &h.gov), Some(until));
            return;
        }
        assert!(!matches!(step, Step::Io(Io::Remote(_))));
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("thinning did not idle");
}

#[test]
fn thinning_pause_sends_no_write_until_a_marked_fetch_commits() {
    use crate::engine::Io;
    use crate::remote::Fault;

    let (mut h, dev, original) = staged_thinning_resend();
    let until = refuse_thinning(&mut h, dev, &original, 7_000, false);
    h.ping(dev);
    h.advance(1_200);
    let during_pause = next_thinning_remote(&mut h, dev);
    assert!(matches!(during_pause, RemoteOp::Changes { .. }));
    h.run_staged(dev, Step::Io(Io::Remote(during_pause)));
    assert!(h.devices[dev].engine.thin_recheck_owed);
    for _ in 0..40 {
        let step = h.poll_step(dev);
        assert!(!matches!(&step, Step::Io(Io::Remote(op)) if op.write_epoch().is_some()));
        if h.run_staged(dev, step).is_some() {
            break;
        }
    }

    h.advance(until.as_u64() - h.at().as_u64());
    let recheck = next_thinning_remote(&mut h, dev);
    assert!(matches!(recheck, RemoteOp::Changes { .. }));
    let now = h.at();
    let fault = h.remote.read_fault(Fault::Busy { retry_after: None });
    h.gov
        .report_remote(now, &recheck, &fault.result, &mut || 20);
    h.devices[dev].engine.finish_remote(now, fault);
    assert!(h.devices[dev].engine.thin_recheck_owed);
    let mut backed_off = false;
    for _ in 0..40 {
        let step = h.poll_step(dev);
        assert!(!matches!(step, Step::Io(Io::Remote(_))));
        if matches!(h.run_staged(dev, step), Some(Step::Wait(_))) {
            backed_off = true;
            break;
        }
    }
    assert!(backed_off, "the failed read backs off without a send");
    h.advance(2_001);
    let recheck = next_thinning_remote(&mut h, dev);
    assert!(matches!(recheck, RemoteOp::Changes { .. }));
    h.run_staged(dev, Step::Io(Io::Remote(recheck)));
    assert!(!h.devices[dev].engine.thin_recheck_owed);
    assert_eq!(next_thinning_remote(&mut h, dev), original);
}

#[test]
fn thinning_recheck_same_epoch_resends_the_same_bytes() {
    use crate::engine::Io;

    let (mut h, dev, original) = staged_thinning_resend();
    refuse_thinning(&mut h, dev, &original, 7_000, false);
    h.advance(7_000);
    let recheck = next_thinning_remote(&mut h, dev);
    assert!(matches!(recheck, RemoteOp::Changes { .. }));
    assert!(h.devices[dev].engine.thin_recheck_owed);
    h.run_staged(dev, Step::Io(Io::Remote(recheck)));
    let replay = next_thinning_remote(&mut h, dev);
    assert_eq!(replay, original);
    h.run_staged(dev, Step::Io(Io::Remote(replay)));
    assert_eq!(h.remote.write_log().len(), 1);
}

#[test]
fn thinning_recheck_changed_epoch_holds_and_voids_exactly_once() {
    use crate::engine::Io;
    use crate::model::Version;

    let (mut h, dev, op) = staged_thinning_put();
    let v1 = Version::new("v1".into());
    h.devices[dev]
        .engine
        .plant_blob_proof("proved".into(), v1.clone());
    refuse_thinning(&mut h, dev, &op, 7_000, false);
    assert_eq!(h.devices[dev].engine.proven_at("proved"), Some(&v1));
    h.remote.bump_proof_epoch();
    h.advance(7_000);
    let recheck = next_thinning_remote(&mut h, dev);
    assert!(matches!(recheck, RemoteOp::Changes { .. }));
    h.run_staged(dev, Step::Io(Io::Remote(recheck)));
    let engine = &h.devices[dev].engine;
    assert!(engine.epoch_held);
    assert!(engine.no_blob_proven());
    assert_eq!(engine.ledger_version("proved"), Some(&v1));
    assert!(engine.thin_recheck_owed);
    assert!(matches!(h.poll_step(dev), Step::Wait(None)));
    assert!(h.remote.write_log().is_empty());
}

#[test]
fn retry_during_thinning_costs_one_fetch_then_at_most_one_write() {
    let (mut h, dev, original) = staged_thinning_resend();
    refuse_thinning(&mut h, dev, &original, 60_000, false);
    let before = h.counts[dev];
    h.devices[dev].engine.apply_retry();
    h.drive(dev);
    assert_eq!(h.counts[dev].lists, before.lists + 1);
    assert_eq!(h.counts[dev].puts, before.puts + 1);
    assert_eq!(h.remote.write_log().len(), 1);
    assert!(h.devices[dev].engine.thinning_until.is_none());
    assert!(!h.devices[dev].engine.thin_recheck_owed);
}
