use super::*;
use crate::engine::Io;
use crate::model::{B3, IdentOf, Millis, Stamp, Version};
use crate::state::{Base, Entry};

const PATH: &str = "manuscript/a.md";

fn synced(h: &mut Harness, dev: usize, body: &str) {
    h.write(dev, PATH, scene("s1scene1", body), Origin::Kalem);
    h.advance(10_000);
    h.settle();
}

#[test]
fn a_direct_upload_counts_once_per_write_and_a_quiet_round_counts_nothing() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    synced(&mut h, a, "one");
    let key = h.key_of(PATH, Some("s1scene1"));
    assert_eq!(h.remote.write_log().len(), 1);
    assert_eq!(transfers(&h.saved_state(a), &key), 1);
    h.advance(120_000);
    h.ping(a);
    h.settle();
    assert_eq!(
        transfers(&h.saved_state(a), &key),
        1,
        "the feed's echo counts nothing"
    );
    synced(&mut h, a, "two");
    assert_eq!(h.remote.write_log().len(), 2);
    assert_eq!(transfers(&h.saved_state(a), &key), 2);
}

#[test]
fn a_lost_reply_then_a_412_adoption_counts_once() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    synced(&mut h, a, "one");
    h.remote.lose_replies(1);
    h.write(a, PATH, scene("s1scene1", "two"), Origin::Kalem);
    h.advance(10_000);
    settle_until(&mut h, |h| h.counts[a].puts >= 3);
    h.settle();
    assert_eq!(h.counts[a].puts, 3, "the lost PUT and its resend");
    assert_eq!(
        h.remote.write_log().len(),
        2,
        "the resend adopted, never committed"
    );
    let key = h.key_of(PATH, Some("s1scene1"));
    assert_eq!(transfers(&h.saved_state(a), &key), 2);
}

#[test]
fn a_crash_after_the_put_lands_counts_once_on_the_reboot() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.settle();
    h.write(a, PATH, scene("s1scene1", "one"), Origin::Kalem);
    h.advance(10_000);
    let mut landed = false;
    for _ in 0..200 {
        let step = h.poll_step(a);
        if let Step::Io(Io::Remote(op @ RemoteOp::Put { .. })) = &step {
            assert!(h.remote.exec_proven(op).result.is_ok());
            landed = true;
            break;
        }
        assert!(h.run_staged(a, step).is_none());
    }
    assert!(landed, "the PUT went out");
    h.crash(a);
    h.advance(10_000);
    h.settle();
    assert_eq!(h.remote.write_log().len(), 1, "adopted, never sent again");
    let key = h.key_of(PATH, Some("s1scene1"));
    assert_eq!(transfers(&h.saved_state(a), &key), 1);
}

#[test]
fn a_failed_attempt_counts_nothing_and_its_retry_counts_once() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.settle();
    h.remote.drop_requests(1);
    h.write(a, PATH, scene("s1scene1", "one"), Origin::Kalem);
    h.advance(10_000);
    settle_until(&mut h, |h| !h.remote.write_log().is_empty());
    h.settle();
    assert!(h.counts[a].puts >= 2, "the dropped PUT and its retry");
    assert_eq!(h.remote.write_log().len(), 1);
    let key = h.key_of(PATH, Some("s1scene1"));
    assert_eq!(transfers(&h.saved_state(a), &key), 1);
}

#[test]
fn a_held_write_and_a_tombstone_count_nothing() {
    use crate::hosted::QuotaKind;
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.settle();
    h.remote.quota_next(1, QuotaKind::Storage);
    synced(&mut h, a, "one");
    let key = h.key_of(PATH, Some("s1scene1"));
    assert_eq!(h.counts[a].puts, 1, "the write went and the quota held it");
    assert!(h.remote.write_log().is_empty());
    assert_eq!(transfers(&h.saved_state(a), &key), 0);

    let mut h = Harness::new(true);
    let a = h.add_device(true);
    synced(&mut h, a, "one");
    h.delete(a, PATH, Origin::Kalem);
    h.advance(10_000);
    h.settle();
    h.advance(10_000);
    h.settle();
    assert_eq!(h.remote.write_log().len(), 2, "the tombstone went");
    assert_eq!(transfers(&h.saved_state(a), &key), 1);
}

#[test]
fn a_download_counts_once_and_its_echo_counts_nothing() {
    let (mut h, b, key) = a_download_landing(PATH);
    let a = 0;
    h.settle();
    assert_eq!(
        transfers(&h.saved_state(b), &key),
        1,
        "one download, no upload"
    );
    assert_eq!(transfers(&h.saved_state(a), &key), 1, "one upload");
    h.advance(120_000);
    h.ping_all();
    h.settle();
    assert_eq!(transfers(&h.saved_state(b), &key), 1);
    assert_eq!(transfers(&h.saved_state(a), &key), 1);
    synced(&mut h, a, "two");
    h.advance(120_000);
    h.ping_all();
    h.settle();
    assert_eq!(h.local_files(b)[PATH], scene("s1scene1", "two"));
    assert_eq!(transfers(&h.saved_state(b), &key), 2);
    assert_eq!(transfers(&h.saved_state(a), &key), 2);
}

#[test]
fn counting_an_upload_never_dirties_and_needs_a_new_own_live_stamp() {
    let mut engine = bare_engine();
    let key = engine.keys.key_of(PATH, &IdentOf::NoId);
    let me = engine.state.device.clone();
    let own = |counter| Stamp {
        counter,
        device: me.clone(),
    };
    let entry = |stamp: Stamp, base: Base| Entry {
        path: PATH.to_owned(),
        version: Version::new(stamp.counter.to_string()),
        stamp,
        base,
        ident: None,
        sealed_size: None,
    };
    let live = Base::Live {
        blake3: B3::of(b"bytes"),
        size: 5,
    };
    let now = Millis::from_u64(0);
    engine.state_dirty = false;
    let generation = engine.dirty_gen;
    let first = entry(own(1), live);
    engine.count_upload(now, &key, &first);
    assert_eq!(transfers(&engine.state, &key), 1);
    assert!(!engine.state_dirty);
    assert_eq!(engine.dirty_gen, generation);
    engine.state.entries.insert(key.clone(), first.clone());
    engine.count_upload(now, &key, &first);
    let foreign = entry(
        Stamp {
            counter: 2,
            device: device("dbbbbbbb"),
        },
        live,
    );
    engine.count_upload(now, &key, &foreign);
    engine.count_upload(now, &key, &entry(own(3), Base::Tomb));
    assert_eq!(transfers(&engine.state, &key), 1);
    engine.count_upload(now, &key, &entry(own(4), live));
    assert_eq!(transfers(&engine.state, &key), 2);
}

#[test]
fn a_re_added_book_counts_none_of_its_earlier_uploads() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    synced(&mut h, a, "one");
    let key = h.key_of(PATH, Some("s1scene1"));
    assert_eq!(transfers(&h.saved_state(a), &key), 1);
    h.lose_state(a);
    h.advance(86_400_000);
    h.settle();
    let state = h.saved_state(a);
    assert!(state.entries.contains_key(&key), "the baseline adopted");
    assert_eq!(h.remote.write_log().len(), 1, "no write in the re-add");
    assert_eq!(transfers(&state, &key), 0, "no upload counted today");
    synced(&mut h, a, "two");
    assert_eq!(h.remote.write_log().len(), 2);
    assert_eq!(
        transfers(&h.saved_state(a), &key),
        1,
        "the new write counts"
    );
}

#[test]
fn a_conflict_copy_counts_for_the_key_that_produced_it() {
    use crate::local::{CopyOrigin, Outcome};
    use crate::plan::types::{OpOwners, RemoteObject};
    use crate::remote::Body;
    use std::collections::BTreeSet;

    let mut engine = bare_engine();
    let mut keys = [
        engine.keys.key_of("manuscript/one.md", &IdentOf::NoId),
        engine.keys.key_of("manuscript/two.md", &IdentOf::NoId),
    ];
    keys.sort();
    let [first, second] = keys;
    let theirs = b"their bytes".to_vec();
    let meta = crate::meta::FileMeta {
        path: PATH.to_owned(),
        stamp: Stamp {
            counter: 5,
            device: device("dbbbbbbb"),
        },
        base: None,
        size: theirs.len() as u64,
        blake3: B3::of(&theirs),
        deflate: false,
        blob: None,
        ident: None,
        rule: crate::meta::RULE,
    };
    engine.remote_view.objects.insert(
        second.clone(),
        RemoteObject::File {
            version: Version::new("5".to_owned()),
            meta,
            content: theirs.clone(),
        },
    );
    let mut plan = crate::plan::Plan::empty(Default::default());
    plan.apply.ops.push(ApplyOp::Copy {
        original: PATH.to_owned(),
        bytes: Body::inline(theirs),
        secs: 0,
        origin: CopyOrigin::OtherClash,
    });
    plan.owners.push(OpOwners::Copy(BTreeSet::from([
        first.clone(),
        second.clone(),
    ])));
    engine.plan = Some(plan);
    engine.count_downloads(Millis::from_u64(0), &[Outcome::Done(None)]);
    assert_eq!(transfers(&engine.state, &second), 1);
    assert_eq!(transfers(&engine.state, &first), 0);
}

#[test]
fn t_c2_the_activity_day_is_the_walls_and_survives_a_restart_after_a_correction() {
    const DAY: u64 = 20_000;
    const DAY_MS: u64 = 86_400_000;
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let start = h.at().as_u64();
    let noon = DAY * DAY_MS + DAY_MS / 2;
    h.gov
        .sync_wall(h.at(), crate::model::WallMillis::from_unix_ms(noon));
    synced(&mut h, a, "one");
    let key = h.key_of(PATH, Some("s1scene1"));
    let days = |h: &Harness| -> Vec<u64> {
        h.saved_state(a)
            .activity
            .days()
            .map(|(day, _)| day)
            .collect()
    };
    assert_eq!(days(&h), [DAY], "the upload counts on the wall's day");
    assert_eq!(transfers(&h.saved_state(a), &key), 1);
    h.crash(a);
    let moved = h.at().as_u64() - start;
    let corrected = noon + moved - 3 * 3_600_000;
    h.gov
        .sync_wall(h.at(), crate::model::WallMillis::from_unix_ms(corrected));
    synced(&mut h, a, "two");
    assert_eq!(days(&h), [DAY], "the restart keeps the saved day");
    assert_eq!(
        transfers(&h.saved_state(a), &key),
        2,
        "the next upload adds to the saved day's count"
    );
}
