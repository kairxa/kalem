use super::*;
use crate::engine::Io;
use crate::model::Key;

#[test]
fn a_413_parks_until_the_object_fits() {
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
    assert_eq!(h.counts[a].puts, 1, "one refused PUT");
    let parked = h.saved_state(a).parked;
    assert_eq!(parked.len(), 1, "the key parks");
    assert_eq!(
        parked.values().next().expect("parked").max,
        Some(400),
        "the park carries the max"
    );
    assert_eq!(
        parked.keys().next().expect("parked").1,
        Lane::Writes,
        "the writes park"
    );
    for n in 1..=10 {
        h.advance(31_000);
        h.write(
            a,
            "manuscript/a.md",
            big_body(n, "s1scene1", 500),
            Origin::Kalem,
        );
        let scans = h.counts[a].scans;
        let now = h.at().as_u64();
        let step = h.drive(a);
        let crate::engine::Step::Wait(when) = step else {
            panic!("a wait, not {step:?}");
        };
        assert!(
            h.counts[a].scans - scans <= 2,
            "parked drive {n} idles, got {} scans",
            h.counts[a].scans - scans
        );
        assert!(
            when.is_none_or(|time| time.as_u64() > now),
            "parked drive {n} waits past now, got {when:?} at {now}"
        );
    }
    assert_eq!(h.counts[a].puts, 1, "no PUT while parked");
    h.remote.set_single_put_max(u64::MAX);
    h.advance(31_000);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "tiny"),
        Origin::Kalem,
    );
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "one try under the max");
    assert!(
        h.saved_state(a).parked.is_empty(),
        "the park releases on success"
    );
}

#[test]
fn provisional_k6_object_max_releases_only_above_the_park() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.remote.set_single_put_max(100);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "one refused PUT");
    let max = h.saved_state(a).parked.values().next().expect("parked").max;
    assert!(max.is_some(), "a 413 parks with a max");
    h.remote.set_single_put_max(u64::MAX);
    h.object_max(a, max);
    h.advance(31_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 1, "at the max releases nothing");
    h.object_max(a, max.map(|m| m - 1));
    h.advance(31_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 1, "below the max releases nothing");
    h.object_max(a, max.map(|m| m + 1));
    h.advance(31_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "no try past the known max");
    assert_eq!(h.saved_state(a).parked.len(), 1, "re-parked");
    h.object_max(a, Some(1000));
    h.advance(31_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "above the max releases");
}

#[test]
fn an_unfetched_pointer_over_an_entry_keeps_its_pending_row() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let b = h.add_device(true);
    let v1 = big_body(1, "s1scene1", 1_000_001);
    h.write(a, "manuscript/big.md", v1.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert!(
        h.local_files(b).get("manuscript/big.md") == Some(&v1),
        "b has v1"
    );
    let v2 = big_body(2, "s1scene1", 1_000_001);
    h.write(a, "manuscript/big.md", v2.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    let key = h.key_of("manuscript/big.md", Some("s1scene1"));
    let bkey =
        crate::model::Key::parse(&format!("b/{}", crate::crypto::ids::bid(&h.keys.blob, &v2)))
            .expect("a blob key");
    h.remote.set_corrupt(&bkey, true);
    h.ping(b);
    h.advance(1_200);
    h.drive(b);
    assert!(
        h.local_files(b).get("manuscript/big.md") == Some(&v1),
        "b still has v1"
    );
    assert!(
        h.saved_state(b).pending.contains_key(&key),
        "the unfetched version stays pending"
    );
    let (lists, puts) = (h.counts[b].lists, h.counts[b].puts);
    h.write(b, "manuscript/c.md", scene("s3scene1", "c"), Origin::Kalem);
    h.advance(11_000);
    h.drive(b);
    assert_eq!(h.counts[b].lists, lists, "a cached round, no fetch");
    assert_eq!(h.counts[b].puts, puts + 1, "the cached round pushed");
    assert!(
        h.saved_state(b).pending.contains_key(&key),
        "the row survives a cached round"
    );
    h.remote.set_corrupt(&bkey, false);
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert!(
        h.local_files(b).get("manuscript/big.md") == Some(&v2),
        "b catches up to v2"
    );
}

#[test]
fn a_big_file_sends_its_blob_before_its_pointer() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let body = big_body(11, "s1scene1", 1_000_001);
    h.write(a, "manuscript/big.md", body.clone(), Origin::Kalem);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "the blob and its pointer");
    let key = h.key_of("manuscript/big.md", Some("s1scene1"));
    let stored = h.remote.exec(&RemoteOp::Get { key: key.clone() });
    let Ok(crate::remote::Reply::Object { body: sealed, .. }) = stored else {
        panic!("the pointer is stored");
    };
    let opened = crate::vault::open(&h.keys, &key, sealed.bytes()).expect("the pointer opens");
    let crate::vault::Opened::File(file) = opened else {
        panic!("a file, not a tomb");
    };
    assert!(file.meta.blob.is_some(), "a pointer, never inline");
    assert!(file.content.is_empty(), "no inline content");
    assert_eq!(
        h.remote_files().get("manuscript/big.md").expect("the file"),
        &body,
        "the blob resolves"
    );
}

#[test]
fn a_blob_park_holds_every_pointer_naming_it() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.remote.set_single_put_max(400);
    let body = raw_body(7, 1_000_001);
    h.write(a, "manuscript/a.md", body.clone(), Origin::Other);
    h.write(a, "manuscript/b.md", body, Origin::Other);
    h.lock(a, "manuscript/a.md");
    h.lock(a, "manuscript/b.md");
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "one refused blob PUT in total");
    let parked = h.saved_state(a).parked;
    assert_eq!(parked.len(), 1, "the blob key parks");
    let (parked_key, lane) = parked.keys().next().expect("parked").clone();
    assert!(
        parked_key.as_str().starts_with("b/"),
        "a blob key parks, not {}",
        parked_key.as_str()
    );
    assert_eq!(lane, Lane::Writes, "the blob's writes park");
    assert!(h.remote_files().is_empty(), "no pointer lands");
    h.remote.set_single_put_max(u64::MAX);
    let max = parked.values().next().expect("parked").max;
    h.object_max(a, max.map(|m| m + 1));
    h.advance(31_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "no try past the known max");
    assert_eq!(h.saved_state(a).parked.len(), 1, "re-parked");
    h.object_max(a, Some(2_000_000));
    h.advance(31_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 4, "one blob plus two pointers");
    assert!(
        h.saved_state(a).parked.is_empty(),
        "the park releases on success"
    );
    assert_eq!(h.remote_files().len(), 2, "both files land");
}

#[test]
fn an_over_max_file_under_its_sealed_size_still_pushes() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.object_max(a, Some(1000));
    let body = scene("s1scene1", &"x".repeat(2000));
    assert!(body.len() > 1000, "the raw file tops the max");
    h.write(a, "manuscript/a.md", body.clone(), Origin::Kalem);
    h.advance(10_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "the fitting push goes");
    assert!(
        h.saved_state(a).parked.is_empty(),
        "nothing parks: {:?}",
        h.saved_state(a).parked
    );
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("landed"),
        &body,
        "the bytes land"
    );
}

#[test]
fn a_sealed_over_max_push_parks_without_a_put() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.object_max(a, Some(400));
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    h.settle();
    assert_eq!(h.counts[a].puts, 0, "no PUT past the max");
    let parked = h.saved_state(a).parked;
    assert_eq!(parked.len(), 1, "the key parks");
    let ((key, lane), park) = parked.iter().next().expect("parked");
    assert!(key.as_str().starts_with("f/"), "an f/ key parks");
    assert_eq!(*lane, Lane::Writes, "the writes park");
    assert_eq!(park.status, 413, "as a 413 would");
    assert_eq!(park.max, Some(400), "max: object_max");
    let notices = h.devices[a].engine.status(&h.gov).notices;
    assert!(
        notices
            .iter()
            .any(|n| n.text == "writes parked until they fit"),
        "the park's notice stands: {notices:?}"
    );
    h.advance(31_000);
    h.write(
        a,
        "manuscript/a.md",
        big_body(1, "s1scene1", 500),
        Origin::Kalem,
    );
    h.settle();
    assert_eq!(h.counts[a].puts, 0, "still no PUT while parked");
    h.advance(31_000);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "tiny"),
        Origin::Kalem,
    );
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "one try under the max");
    assert!(
        h.saved_state(a).parked.is_empty(),
        "the park releases on success"
    );
}

#[test]
fn a_swap_with_an_over_max_member_sends_neither() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(a, "manuscript/a.md", scene("s1scene1", "a"), Origin::Kalem);
    h.write(a, "manuscript/b.md", scene("s2scene1", "b"), Origin::Kalem);
    h.advance(10_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "both scenes upload");
    let ka = h.key_of("manuscript/a.md", Some("s1scene1"));
    let kb = h.key_of("manuscript/b.md", Some("s2scene1"));
    assert!(ka < kb, "the fitting fellow sorts first: {ka:?} vs {kb:?}");
    h.rename(a, "manuscript/a.md", "manuscript/tmp.md", Origin::Kalem);
    h.rename(a, "manuscript/b.md", "manuscript/a.md", Origin::Kalem);
    h.rename(a, "manuscript/tmp.md", "manuscript/b.md", Origin::Kalem);
    let big = big_body(3, "s2scene1", 1_000_001);
    h.write(a, "manuscript/a.md", big.clone(), Origin::Kalem);
    h.object_max(a, Some(4096));
    h.advance(31_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "neither member is sent");
    let parked = h.saved_state(a).parked;
    assert_eq!(parked.len(), 1, "the blob parks");
    let ((key, lane), park) = parked.iter().next().expect("parked");
    assert!(
        key.as_str().starts_with("b/"),
        "the blob key parks, not {}",
        key.as_str()
    );
    assert_eq!(*lane, Lane::Writes, "the blob's writes park");
    assert_eq!(park.status, 413, "as a 413 would");
    assert_eq!(park.max, Some(4096), "max: object_max");
    let state = h.saved_state(a);
    assert_eq!(
        state.entries.get(&ka).expect("a").path,
        "manuscript/a.md",
        "the fellow still holds its fold"
    );
    h.object_max(a, Some(2_000_000));
    h.advance(31_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 5, "one blob plus two pointers");
    assert!(
        h.saved_state(a).parked.is_empty(),
        "the park releases on success"
    );
    let remote = h.remote_files();
    assert_eq!(
        remote.get("manuscript/b.md").expect("a moved"),
        &scene("s1scene1", "a"),
        "a lands at b's name"
    );
    assert_eq!(
        remote.get("manuscript/a.md").expect("b moved"),
        &big,
        "b lands at a's name"
    );
}

#[test]
fn a_refused_cycle_member_holds_its_staged_fellow() {
    let (mut h, a, ka, kb) = a_probed_swap();
    h.remote.refuse_key(&ka, 400, None);
    h.settle();
    assert!(
        h.saved_state(a)
            .parked
            .contains_key(&(ka.clone(), Lane::Writes)),
        "the first member parks"
    );
    let b_puts = h.put_keys[a].iter().filter(|key| **key == kb).count();
    assert_eq!(b_puts, 1, "the fellow's claim never goes");
}

#[test]
fn a_busy_cycle_member_holds_its_staged_fellow() {
    let (mut h, a, ka, kb) = a_probed_swap();
    let before = h.put_keys[a].len();
    h.remote.busy_next(1, None);
    for _ in 0..6 {
        h.settle();
        h.advance(31_000);
    }
    let order: Vec<&crate::model::Key> = h.put_keys[a][before..].iter().collect();
    assert_eq!(
        order.first(),
        Some(&&ka),
        "the busy PUT is the first member's"
    );
    let second_a = order
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, key)| ***key == ka)
        .map(|(at, _)| at);
    let first_b = order.iter().position(|key| **key == kb);
    assert!(
        matches!((second_a, first_b), (Some(sa), Some(fb)) if sa < fb),
        "the fellow goes only after the first member's retry: {order:?}"
    );
    let remote = h.remote_files();
    assert_eq!(
        remote.get("manuscript/b.md"),
        Some(&scene("s1scene1", "a")),
        "a lands at b's name"
    );
    assert_eq!(
        remote.get("manuscript/a.md"),
        Some(&scene("s2scene1", "b")),
        "b lands at a's name"
    );
}

fn stage_swap_blob() -> (
    Harness,
    usize,
    crate::model::Key,
    crate::model::Key,
    crate::model::Key,
) {
    use crate::engine::Io;

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let (mut h, a, first, fellow) = probed_swap(h);
    h.devices[a].engine.cfg.blob_threshold = 1;
    for _ in 0..100 {
        let step = h.poll_step(a);
        if let Step::Io(Io::Remote(RemoteOp::Put { key, .. })) = &step
            && !key.is_file()
        {
            let engine = &h.devices[a].engine;
            assert_eq!(engine.sending.as_ref().unwrap().push.key, first);
            assert_eq!(engine.cycle_staged.front().unwrap().push.key, fellow);
            return (h, a, first, fellow, key.clone());
        }
        assert!(h.run_staged(a, step).is_none(), "the swap reaches its blob");
    }
    panic!("the swap never reached its blob");
}

fn stage_swap_blob_verification(h: &mut Harness, a: usize, key: &crate::model::Key) {
    use crate::engine::Io;
    use crate::model::Version;
    use crate::remote::{Current, Listed, Reply};

    let now = h.at();
    h.devices[a].engine.finish_remote(
        now,
        Ok(Reply::Precondition {
            current: Current::Known(Some(Listed {
                key: key.clone(),
                version: Version::new("new blob".to_owned()),
                size: 10,
                hash: None,
                parts: 1,
            })),
        })
        .into(),
    );
    assert!(
        matches!(h.poll_step(a), Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == *key)
    );
}

#[test]
fn verify_blob_noresend_parks_blob_and_never_resends() {
    use crate::remote::Fault;

    let (mut h, a, _, _, key) = stage_swap_blob();
    stage_swap_blob_verification(&mut h, a, &key);
    let now = h.at();
    let engine = &mut h.devices[a].engine;
    let sending = engine.sending.clone();
    let expected = engine.verify_blob.clone();
    engine.finish_remote(
        now,
        Err(Fault::NoResend {
            status: 416,
            max: None,
        })
        .into(),
    );
    assert_eq!(engine.state.parked[&(key.clone(), Lane::Reads)].status, 416);
    let step = h.poll_step(a);
    assert!(matches!(step, Step::Persist { .. }));
    h.run_staged(a, step);
    assert!(h.saved_state(a).parked.contains_key(&(key, Lane::Reads)));

    let engine = &mut h.devices[a].engine;
    engine.sending = sending;
    engine.verify_blob = expected;
    engine.poll_push(now, &h.gov);
    assert!(engine.verify_blob.is_none());
    assert!(engine.sending.is_none());
}

#[test]
fn verify_blob_failure_holds_staged_swap_cycle() {
    use crate::remote::{Current, Fault, Reply};

    for row in [true, false] {
        let (mut h, a, first, fellow, key) = stage_swap_blob();
        let now = h.at();
        if row {
            stage_swap_blob_verification(&mut h, a, &key);
            h.devices[a]
                .engine
                .finish_remote(now, Err(Fault::NotFound).into());
        } else {
            h.devices[a].engine.finish_remote(
                now,
                Ok(Reply::Precondition {
                    current: Current::Unknown,
                })
                .into(),
            );
        }
        let engine = &h.devices[a].engine;
        assert!(engine.sending.is_none());
        assert!(engine.cycle_staged.is_empty());
        assert!(engine.cycle_held.contains(&first));
        assert!(engine.cycle_held.contains(&fellow));
    }
}

#[test]
fn retry_blob_412_on_read_parked_blob_idles_push_and_holds_cycle() {
    use crate::engine::{BlobFollow, Io};
    use crate::meta::{BlobRef, FileMeta};
    use crate::model::{B3, Version};
    use crate::remote::Fault;
    use crate::state::Park;

    for already_parked in [true, false] {
        let (mut h, a, first, fellow, key) = stage_swap_blob();
        let now = h.at();
        let version = Version::new("competing pointer".to_owned());
        let engine = &mut h.devices[a].engine;
        engine.outstanding = None;
        let sending = engine.sending.as_ref().unwrap();
        let size = sending.bytes.len() as u64;
        let path = sending.push.path.clone();
        let Some(crate::state::Entry { stamp, .. }) = engine.state.entries.get(&first) else {
            panic!("the swap has an adopted entry");
        };
        let meta = FileMeta {
            path: path.clone(),
            stamp: stamp.clone(),
            base: None,
            size,
            blake3: B3::of(&sending.bytes),
            deflate: false,
            blob: Some(BlobRef {
                id: key.id().to_owned(),
                size,
            }),
            ident: sending.push.ident.clone(),
            rule: crate::meta::RULE,
        };
        engine.retry_blob_412 = Some(BlobFollow {
            fkey: first.clone(),
            version: version.clone(),
            meta,
        });
        if already_parked {
            engine.state.parked.insert(
                (key, Lane::Reads),
                Park {
                    status: 400,
                    max: None,
                    app: engine.cfg.app_version.clone(),
                },
            );
            engine.poll_push(now, &h.gov);
        } else {
            assert!(matches!(engine.poll_push(now, &h.gov),
                Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == key));
            engine.finish_remote(
                now,
                Err(Fault::NoResend {
                    status: 400,
                    max: None,
                })
                .into(),
            );
        }
        assert_eq!(engine.state.pending[&first].version, version);
        assert_eq!(
            engine.push_suppressed_epoch.get(&path),
            Some(&engine.change_epoch)
        );
        assert!(engine.cycle_held.contains(&first));
        assert!(engine.cycle_held.contains(&fellow));
        assert!(engine.cycle_staged.is_empty());
        assert!(engine.sending.is_none());
        assert!(engine.retry_blob_412.is_none());
        assert!(matches!(engine.view_object(&first, &version),
            crate::plan::RemoteObject::Unopenable { version: seen } if seen == version));
    }
}

#[test]
fn a_hosted_blob_412_proves_the_sent_seal_or_requires_authentication() {
    use crate::engine::Io;
    use crate::model::ProofEpoch;
    use crate::remote::{Body, Cond, RemoteResult, Reply};

    for (same_seal, lost_first, valid) in [
        (true, true, true),
        (true, false, true),
        (false, false, true),
        (false, false, false),
    ] {
        let mut h = Harness::new(true);
        let a = h.add_device(true);
        h.devices[a].engine.cfg.blob_threshold = 1;
        let epoch = ProofEpoch::parse("vault_1").unwrap();
        h.write(
            a,
            "manuscript/a.md",
            big_body(0, "s1scene1", 500),
            Origin::Kalem,
        );
        let (key, sealed) = loop {
            let step = h.poll_step(a);
            if let Step::Io(Io::Remote(op)) = step {
                if let RemoteOp::Put {
                    key,
                    body,
                    epoch: write_epoch,
                    ..
                } = op
                {
                    assert!(!key.is_file(), "the blob is prepared before its pointer");
                    assert_eq!(write_epoch.as_ref(), Some(&epoch));
                    break (key, body);
                }
                let result = h.remote.exec(&op);
                let at = h.at();
                h.devices[a].engine.finish_remote(
                    at,
                    RemoteResult {
                        account_stamp: None,
                        charged: 0,
                        epoch: Some(epoch.clone()),
                        result,
                        budget_key: None,
                    },
                );
            } else {
                assert!(h.run_staged(a, step).is_none(), "work reaches the blob");
            }
        };
        let competing = if same_seal {
            sealed.clone()
        } else {
            let opened = crate::vault::open_blob(&h.keys, &key, sealed.bytes()).unwrap();
            crate::vault::seal_blob(&h.keys, &key, &opened.meta, &opened.content).unwrap()
        };
        let result = h.remote.exec(&RemoteOp::Put {
            epoch: None,
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            body: competing.clone(),
        });
        let Ok(Reply::Stored {
            version: Some(version),
            ..
        }) = result
        else {
            panic!("the competing blob lands");
        };
        if lost_first {
            let at = h.at();
            h.devices[a].engine.finish_remote(
                at,
                RemoteResult {
                    account_stamp: None,
                    charged: 0,
                    epoch: Some(epoch.clone()),
                    result: Err(crate::remote::Fault::Lost),
                    budget_key: None,
                },
            );
            assert!(matches!(h.poll_step(a),
                Step::Io(Io::Remote(RemoteOp::Put { key: got, .. })) if got == key));
        }
        let result = h.remote.exec(&RemoteOp::Put {
            epoch: None,
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed.clone(),
        });
        assert!(matches!(result, Ok(Reply::Precondition { .. })));
        let at = h.at();
        h.devices[a].engine.finish_remote(
            at,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch: Some(epoch.clone()),
                result,
                budget_key: None,
            },
        );

        if lost_first {
            let engine = &h.devices[a].engine;
            assert!(
                engine.verify_blob.is_none(),
                "a matching sealed hash after a lost send needs no GET"
            );
            assert_eq!(engine.proven_at(key.id()), Some(&version));
        } else {
            assert!(
                matches!(h.poll_step(a), Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == key)
            );
            let bytes = if valid {
                competing.bytes().to_vec()
            } else {
                b"unopenable".to_vec()
            };
            h.devices[a].engine.finish_remote(
                at,
                RemoteResult {
                    account_stamp: None,
                    charged: 0,
                    epoch: Some(epoch.clone()),
                    result: Ok(Reply::Object {
                        version,
                        parts: 1,
                        body: Body::inline(bytes),
                    }),
                    budget_key: None,
                },
            );
        }
        if valid {
            let (file, pointer) = loop {
                let step = h.poll_step(a);
                if let Step::Io(Io::Remote(
                    pointer @ RemoteOp::Put {
                        key: file,
                        epoch: write_epoch,
                        ..
                    },
                )) = &step
                {
                    assert!(file.is_file());
                    assert_eq!(write_epoch.as_ref(), Some(&epoch));
                    break (file.clone(), pointer.clone());
                }
                assert!(h.run_staged(a, step).is_none());
            };
            let result = h.remote.exec(&pointer);
            let engine = &mut h.devices[a].engine;
            assert!(engine.finish_remote(
                at,
                RemoteResult {
                    account_stamp: None,
                    charged: 0,
                    epoch: Some(epoch),
                    result,
                    budget_key: None,
                }
            ));
            let version = engine
                .state
                .entries
                .get(&file)
                .unwrap()
                .version
                .as_str()
                .to_owned();
            engine
                .pointer_bids
                .insert((file.clone(), version), key.id().to_owned());
            assert!(
                engine.blob_known(&file, key.id()),
                "the verified blob can be reused"
            );
            engine.forget_blob_statements();
            engine.blob_cache.clear();
            engine.uploaded_blobs.clear();
            assert!(
                !engine.blob_known(&file, key.id()),
                "only the pointer remains"
            );
        } else {
            assert!(h.devices[a].engine.sending.is_none());
            assert!(!h.devices[a].engine.proven_at(key.id()).is_some());
        }
    }
}

#[test]
fn blob_412_requires_a_committing_op_and_matching_descriptor() {
    use crate::engine::Io;
    use crate::model::Version;
    use crate::remote::{Current, Listed, RemoteResult, Reply};

    let cases = [
        "single",
        "size mismatch",
        "parts mismatch",
        "upload create",
        "upload part",
        "upload complete",
    ];
    for (case, lost_first) in cases
        .into_iter()
        .flat_map(|case| [(case, false), (case, true)])
    {
        let mut h = Harness::new(true);
        h.remote = MemRemote::hosted_with_epoch();
        let multipart = case.starts_with("upload");
        if multipart {
            h.remote.set_single_put_max(400);
            h.remote.set_part_size(100);
        }
        let a = h.add_device(true);
        h.devices[a].engine.cfg.blob_threshold = 1;
        h.write(
            a,
            "manuscript/a.md",
            big_body(0, "s1scene1", 500),
            Origin::Kalem,
        );
        let mut key = None;
        for _ in 0..100 {
            let step = h.poll_step(a);
            let target = match &step {
                Step::Io(Io::Remote(RemoteOp::Put { key: sent, .. })) if !multipart => {
                    key = Some(sent.clone());
                    true
                }
                Step::Io(Io::Remote(RemoteOp::UploadCreate { key: sent, .. })) => {
                    key = Some(sent.clone());
                    case == "upload create"
                }
                Step::Io(Io::Remote(RemoteOp::UploadPart { .. })) => case == "upload part",
                Step::Io(Io::Remote(RemoteOp::UploadComplete { .. })) => {
                    assert_eq!(case, "upload complete");
                    true
                }
                _ => false,
            };
            if target {
                break;
            }
            assert!(h.run_staged(a, step).is_none(), "{case} reaches its write");
        }
        let key = key.expect("the blob key was sent");
        assert!(!key.is_file());
        if lost_first {
            let epoch = h.devices[a].engine.proof_epoch.clone();
            let now = h.at();
            assert!(h.devices[a].engine.finish_remote(
                now,
                RemoteResult {
                    account_stamp: None,
                    charged: 0,
                    epoch,
                    result: Err(crate::remote::Fault::Lost),
                    budget_key: None,
                },
            ));
            let resent = h.poll_step(a);
            assert!(
                matches!(
                    resent,
                    Step::Io(Io::Remote(
                        RemoteOp::Put { .. }
                            | RemoteOp::UploadCreate { .. }
                            | RemoteOp::UploadPart { .. }
                            | RemoteOp::UploadComplete { .. }
                    ))
                ),
                "{case} resends its step"
            );
        }
        let now = h.at();
        let engine = &mut h.devices[a].engine;
        let sending = engine.sending.as_ref().unwrap();
        let content = sending.bytes.clone();
        let sealed = sending.sealed.as_ref().unwrap();
        let (hash, parts) = sending
            .upload
            .as_ref()
            .map_or((*sealed.sha256(), 1), |upload| (upload.hash, upload.parts));
        let size = sealed.bytes().len() as u64;
        let version = Version::new("123".to_owned());
        if case == "upload create" {
            engine.plant_blob_proof_hashed(key.id().to_owned(), version.clone(), hash);
        }
        engine.hash_retries.insert(key.clone(), 1);
        let epoch = engine.proof_epoch.clone();
        assert!(epoch.is_some());
        assert!(engine.finish_remote(
            now,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch,
                result: Ok(Reply::Precondition {
                    current: Current::Known(Some(Listed {
                        key: key.clone(),
                        version: version.clone(),
                        size: size + u64::from(case == "size mismatch"),
                        hash: Some(hash),
                        parts: parts + u32::from(case == "parts mismatch"),
                    })),
                }),
                budget_key: None,
            },
        ));
        if lost_first && matches!(case, "single" | "upload complete") {
            assert_eq!(engine.verify_blob, None, "{case} is proven");
            assert_eq!(engine.proven_at(key.id()), Some(&version));
            assert!(
                engine.blob_cache.get(key.id()) == Some(&content),
                "{case} caches the proved content"
            );
            assert!(!engine.hash_retries.contains_key(&key));
        } else {
            assert_eq!(
                engine.verify_blob,
                Some(version),
                "{case} (lost first: {lost_first}) must authenticate"
            );
            assert!(!engine.blob_cache.contains_key(key.id()));
        }
    }
}

#[test]
fn gone_invalidates_a_blob_existence_proof() {
    use crate::engine::Io;
    use crate::model::{Cursor, ProofEpoch, Version};
    use crate::remote::{Change, RemoteResult, Reply};

    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let file = h.key_of("manuscript/a.md", Some("s1scene1"));
    let bid = "a".repeat(26);
    let blob = blob_key(&bid).unwrap();
    let Step::Io(Io::Remote(RemoteOp::Changes { .. })) = h.poll_step(a) else {
        panic!("the opening feed is outstanding");
    };
    let at = h.at();
    let engine = &mut h.devices[a].engine;
    let epoch = ProofEpoch::parse("proof-epoch");
    engine.proof_epoch = epoch.clone();
    engine.plant_blob_proof(bid.clone(), Version::new("1".to_owned()));
    engine.blob_cache.insert(bid.clone(), vec![1]);
    engine.uploaded_blobs.insert(bid.clone());
    assert!(engine.blob_known(&file, &bid));
    assert!(engine.finish_remote(
        at,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch,
            result: Ok(Reply::Changes {
                items: vec![Change::Gone(blob)],
                cursor: Cursor::new("2".to_owned()),
                more: false,
            }),
            budget_key: None,
        }
    ));
    assert!(!engine.blob_known(&file, &bid));
    assert!(!engine.blob_cache.contains_key(&bid));
    assert!(!engine.uploaded_blobs.contains(&bid));
}

fn epoch_blob_reprobe(current: &str, own: bool) -> (Harness, usize, Key, crate::remote::Body) {
    use crate::model::Version;
    use crate::remote::{Current, Listed, RemoteResult, Reply};

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let dev = h.add_device(true);
    let engine = &mut h.devices[dev].engine;
    engine.cfg.blob_threshold = 1;
    h.write(
        dev,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );

    let (key, body) = loop {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Put { key, body, .. })) = &step {
            assert!(key.is_blob());
            break (key.clone(), body.clone());
        }
        assert!(h.run_staged(dev, step).is_none());
    };
    let reopened = crate::vault::open_blob(&h.keys, &key, body.bytes()).unwrap();
    let competing =
        crate::vault::seal_blob(&h.keys, &key, &reopened.meta, &reopened.content).unwrap();
    let engine = &mut h.devices[dev].engine;
    let v1 = Version::new("v1".into());
    if own {
        engine.plant_blob_proof_hashed(key.id().into(), v1, *competing.sha256());
    } else {
        engine.plant_blob_proof(key.id().into(), v1);
    }
    assert!(engine.proof_epoch.is_some());
    engine.hold_epoch(None);
    engine.apply_retry();
    h.remote.bump_proof_epoch();

    loop {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Put { key: sent, .. })) = &step {
            assert_eq!(*sent, key, "the blob must be proved before the pointer");
            break;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let epoch = engine.proof_epoch.clone();
    assert!(epoch.is_some());
    assert!(engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch,
            result: Ok(Reply::Precondition {
                current: Current::Known(Some(Listed {
                    key: key.clone(),
                    version: Version::new(current.into()),
                    size: competing.bytes().len() as u64,
                    hash: Some(*competing.sha256()),
                    parts: 1,
                })),
            }),
            budget_key: None,
        },
    ));
    (
        h,
        dev,
        key,
        crate::remote::Body::inline(competing.bytes().to_vec()),
    )
}

#[test]
fn epoch_reprobe_the_refused_create_proves_own_bytes_with_no_read() {
    use crate::model::Version;

    let (mut h, dev, key, _) = epoch_blob_reprobe("v1", true);
    let v1 = Version::new("v1".into());
    assert_eq!(h.devices[dev].engine.proven_at(key.id()), Some(&v1));
    loop {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op)) = step {
            assert!(
                matches!(&op, RemoteOp::Put { key, .. } if key.is_file()),
                "{op:?}"
            );
            break;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
}

#[test]
fn epoch_reprobe_fetches_plain_get_when_blob_version_changed() {
    use crate::model::Version;
    use crate::remote::{RemoteResult, Reply};

    let (mut h, dev, key, body) = epoch_blob_reprobe("v2", false);
    assert!(matches!(
        h.poll_step(dev), Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == key
    ));
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let v2 = Version::new("v2".into());
    assert_eq!(engine.ledger_version(key.id()), None);
    assert!(!engine.proven_at(key.id()).is_some());
    assert!(engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: body.bytes().len() as u64,
            epoch: engine.proof_epoch.clone(),
            result: Ok(Reply::Object {
                version: v2.clone(),
                parts: 1,
                body
            }),
            budget_key: None,
        }
    ));
    assert_eq!(engine.proven_at(key.id()), Some(&v2));
}

#[test]
fn epoch_reprobe_a_412_at_the_ledger_version_with_other_bytes_reads_them() {
    let (mut h, dev, key, _) = epoch_blob_reprobe("v1", false);
    assert!(!h.devices[dev].engine.proven_at(key.id()).is_some());
    assert!(matches!(
        h.poll_step(dev), Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == key
    ));
}

#[test]
fn checked_blob_never_vouches_for_existence_or_survives_gone() {
    use crate::model::{Cursor, Version};
    use crate::remote::{Change, RemoteResult, Reply};

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let dev = h.add_device(true);
    h.write(
        dev,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    let (file, blob) = loop {
        h.devices[dev].engine.cfg.blob_threshold = 1;
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Put { key, .. })) = &step {
            assert!(key.is_blob());
            let push = &h.devices[dev].engine.sending.as_ref().unwrap().push;
            break (push.key.clone(), key.clone());
        }
        assert!(h.run_staged(dev, step).is_none());
    };
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let v1 = Version::new("v1".into());
    engine.plant_blob_proof(blob.id().into(), v1.clone());
    engine.hold_epoch(None);
    engine.apply_retry();
    h.remote.bump_proof_epoch();
    assert!(!engine.blob_known(&file, blob.id()));
    loop {
        let step = h.poll_step(dev);
        if matches!(step, Step::Io(Io::Remote(RemoteOp::Changes { .. }))) {
            break;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    let engine = &mut h.devices[dev].engine;
    let epoch = engine.proof_epoch.clone();
    assert!(engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch,
            result: Ok(Reply::Changes {
                items: vec![Change::Gone(blob.clone())],
                cursor: Cursor::new("2".into()),
                more: false,
            }),
            budget_key: None,
        }
    ));
    assert!(!engine.blob_known(&file, blob.id()));
    assert_eq!(engine.ledger_version(blob.id()), None);
    loop {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Put { key, .. })) = &step {
            assert_eq!(*key, blob);
            break;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
}

#[test]
fn epoch_row_proof_verifies_checked_blob_without_get_only_on_exact_version() {
    use crate::model::{Cursor, ProofEpoch, Version};
    use crate::remote::{Listed, RemoteResult, Reply};

    for current in ["v1", "v2"] {
        let mut h = Harness::new(true);
        h.remote = MemRemote::hosted_with_epoch();
        let dev = h.add_device(false);
        let blob = blob_key("aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        engine.plant_blob_proof(blob.id().into(), Version::new("v1".into()));
        engine.hold_epoch(None);
        engine.apply_retry();
        assert!(matches!(
            h.poll_step(dev),
            Step::Io(Io::Remote(RemoteOp::List { .. }))
        ));
        let version = Version::new(current.into());
        let epoch = ProofEpoch::parse("new-epoch");
        let cursor = Cursor::new("2".into());
        assert!(h.devices[dev].engine.finish_remote(
            now,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch: epoch.clone(),
                result: Ok(Reply::Listed {
                    items: vec![Listed {
                        key: blob.clone(),
                        version: version.clone(),
                        size: 12,
                        hash: Some([7; 32]),
                        parts: 1,
                    }],
                    next: None,
                    cursor: Some(cursor.clone()),
                }),
                budget_key: None,
            }
        ));
        assert!(matches!(
            h.poll_step(dev),
            Step::Io(Io::Remote(RemoteOp::Changes { .. }))
        ));
        let engine = &mut h.devices[dev].engine;
        assert!(engine.finish_remote(
            now,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch,
                result: Ok(Reply::Changes {
                    items: vec![],
                    cursor,
                    more: false,
                }),
                budget_key: None,
            }
        ));
        assert_eq!(
            engine.proven_at(blob.id()),
            (current == "v1").then_some(&version)
        );
        assert!(!matches!(
            h.poll_step(dev),
            Step::Io(Io::Remote(RemoteOp::Get { .. } | RemoteOp::GetRange { .. }))
        ));
    }
}

#[test]
fn b2_live_verify_a_404_or_a_body_that_does_not_prove_drops_the_own_bytes() {
    use crate::engine::Io;
    use crate::engine::blob_proof::ProofUse;
    use crate::model::Version;
    use crate::remote::{Body, Current, Fault, Listed, RemoteResult, Reply};

    for found in [false, true] {
        let mut h = Harness::new(true);
        h.remote = MemRemote::hosted_with_epoch();
        h.remote.set_single_put_max(400);
        h.remote.set_part_size(100);
        let a = h.add_device(true);
        h.devices[a].engine.cfg.blob_threshold = 1;
        h.write(
            a,
            "manuscript/a.md",
            big_body(0, "s1scene1", 500),
            Origin::Kalem,
        );
        let key = loop {
            let step = h.poll_step(a);
            if let Step::Io(Io::Remote(RemoteOp::UploadCreate { key, .. })) = &step {
                break key.clone();
            }
            assert!(h.run_staged(a, step).is_none(), "the upload is created");
        };
        let now = h.at();
        let engine = &mut h.devices[a].engine;
        let sending = engine.sending.as_ref().unwrap();
        let hash = sending.upload.as_ref().unwrap().hash;
        let size = sending.sealed.as_ref().unwrap().bytes().len() as u64;
        let version = Version::new("own".to_owned());
        engine.plant_blob_proof_hashed(key.id().to_owned(), version.clone(), hash);
        let epoch = engine.proof_epoch.clone();
        assert!(engine.finish_remote(
            now,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch: epoch.clone(),
                result: Ok(Reply::Precondition {
                    current: Current::Known(Some(Listed {
                        key: key.clone(),
                        version: version.clone(),
                        size,
                        hash: Some(hash),
                        parts: 1,
                    })),
                }),
                budget_key: None,
            },
        ));
        assert_eq!(engine.verify_blob, Some(version.clone()));
        assert!(engine.blob_proven(key.id(), ProofUse::Live));
        assert!(matches!(h.poll_step(a),
            Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == key));
        let result = if found {
            Ok(Reply::Object {
                version: version.clone(),
                parts: 1,
                body: Body::inline(b"not sealed for this vault".to_vec()),
            })
        } else {
            Err(Fault::NotFound)
        };
        let engine = &mut h.devices[a].engine;
        engine.finish_remote(
            now,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch,
                result,
                budget_key: None,
            },
        );
        assert!(
            !engine.blob_proven(key.id(), ProofUse::Live),
            "found: {found}"
        );
        assert_eq!(engine.ledger_version(key.id()), None, "found: {found}");
    }
}

#[test]
fn b2_live_verify_a_body_at_another_version_drops_the_own_bytes() {
    use crate::engine::Io;
    use crate::engine::blob_proof::ProofUse;
    use crate::model::Version;
    use crate::remote::{Body, Current, Listed, RemoteResult, Reply};

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    h.remote.set_single_put_max(400);
    h.remote.set_part_size(100);
    let a = h.add_device(true);
    h.devices[a].engine.cfg.blob_threshold = 1;
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    let key = loop {
        let step = h.poll_step(a);
        if let Step::Io(Io::Remote(RemoteOp::UploadCreate { key, .. })) = &step {
            break key.clone();
        }
        assert!(h.run_staged(a, step).is_none(), "the upload is created");
    };
    let now = h.at();
    let engine = &mut h.devices[a].engine;
    let sending = engine.sending.as_ref().unwrap();
    let hash = sending.upload.as_ref().unwrap().hash;
    let size = sending.sealed.as_ref().unwrap().bytes().len() as u64;
    let version = Version::new("own".to_owned());
    engine.plant_blob_proof_hashed(key.id().to_owned(), version.clone(), hash);
    let epoch = engine.proof_epoch.clone();
    assert!(engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: epoch.clone(),
            result: Ok(Reply::Precondition {
                current: Current::Known(Some(Listed {
                    key: key.clone(),
                    version: version.clone(),
                    size,
                    hash: Some(hash),
                    parts: 1,
                })),
            }),
            budget_key: None,
        },
    ));
    assert_eq!(engine.verify_blob, Some(version));
    assert!(matches!(h.poll_step(a),
        Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == key));
    let engine = &mut h.devices[a].engine;
    engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch,
            result: Ok(Reply::Object {
                version: Version::new("other".to_owned()),
                parts: 1,
                body: Body::inline(b"another seal".to_vec()),
            }),
            budget_key: None,
        },
    );
    assert!(engine.verify_blob.is_none(), "the verification was dropped");
    assert!(!engine.blob_proven(key.id(), ProofUse::Live));
    assert!(!engine.blob_proven(key.id(), ProofUse::History { now }));
    assert_eq!(engine.ledger_version(key.id()), None);
}

fn governed_fault(h: &mut Harness, dev: usize, op: &RemoteOp, fault: crate::remote::Fault) {
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let judged = engine.judge_remote(crate::remote::RemoteResult {
        account_stamp: None,
        epoch: engine.proof_epoch.clone(),
        charged: 0,
        result: Err(fault),
        budget_key: None,
    });
    h.gov.report_judged(now, op, &judged, &mut || 0);
    assert!(engine.finish_judged(now, judged));
}

fn staged_blob_put(h: &mut Harness, dev: usize) -> (RemoteOp, Key) {
    for _ in 0..400 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op @ RemoteOp::Put { key, .. })) = &step
            && key.as_str().starts_with("b/")
        {
            return (op.clone(), key.clone());
        }
        if let Some(Step::Wait(at)) = h.run_staged(dev, step) {
            let now = h.at().as_u64();
            h.advance(
                at.map_or(1_000, |at| at.as_u64().saturating_sub(now))
                    .clamp(1, 60_000),
            );
        }
    }
    panic!("the blob PUT never staged");
}

#[test]
fn a8_fix2_c2_a_held_blob_wakes_at_its_hold_not_at_every_poll() {
    const HOLD_MS: u64 = 20 * 60_000;
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.settle();
    let body = big_body(11, "s1scene1", 1_000_001);
    h.write(a, "manuscript/big.md", body, Origin::Kalem);
    let (op, _) = staged_blob_put(&mut h, a);
    governed_fault(
        &mut h,
        a,
        &op,
        crate::remote::Fault::Budget {
            scope: crate::hosted::BudgetScope::File,
            wait: crate::remote::BudgetWait::For(HOLD_MS),
        },
    );
    let end = h.at().as_u64() + HOLD_MS;
    h.write(
        a,
        "manuscript/other.md",
        scene("s1scene2", "Due."),
        Origin::Kalem,
    );
    h.gov.report(
        h.at(),
        crate::gov::Outcome::JsonError {
            lane: Lane::Reads,
            retry_after: Some(120),
        },
        &mut || 0,
    );
    let backoff = h
        .gov
        .wait_until(h.at(), Lane::Reads)
        .expect("reads back off");
    let mut wakes = Vec::new();
    loop {
        let now = h.at().as_u64();
        let puts = h.counts[a].puts;
        let Step::Wait(when) = h.drive(a) else {
            panic!("the device waits");
        };
        if now >= end {
            assert!(
                h.counts[a].puts > puts,
                "the blob goes again once the hold ends"
            );
            break;
        }
        assert_eq!(h.counts[a].puts, puts, "nothing goes inside the hold");
        let when = when.expect("the hold arms a wake").as_u64();
        assert!(
            when > now,
            "woke at once {} ms into the hold",
            now + HOLD_MS - end
        );
        assert!(when <= end, "the wake {when} is past the hold's end {end}");
        wakes.push(when);
        assert!(wakes.len() < 12, "the hold woke the engine {wakes:?}");
        h.advance(when - now);
    }
    assert_eq!(
        wakes.first(),
        Some(&backoff.as_u64()),
        "the earlier reads backoff still wakes first"
    );
    assert_eq!(wakes.last(), Some(&end), "the hold's end wakes the retry");
    h.settle();
    assert!(h.remote_files().contains_key("manuscript/big.md"));
}

#[test]
fn t_c5_a_blocked_verification_get_wakes_at_its_lane_not_at_a_due_edit() {
    let (mut h, a, _, _, key) = stage_swap_blob();
    stage_swap_blob_verification(&mut h, a, &key);
    let op = RemoteOp::Get { key: key.clone() };
    governed_fault(
        &mut h,
        a,
        &op,
        crate::remote::Fault::Busy {
            retry_after: Some(120),
        },
    );
    let end = h
        .gov
        .wait_until(h.at(), Lane::Reads)
        .expect("reads back off")
        .as_u64();
    h.write(
        a,
        "manuscript/other.md",
        scene("s1scene9", "Due, unrelated."),
        Origin::Kalem,
    );
    h.advance(10_000);
    let gets = h.counts[a].gets;
    let mut wakes = 0;
    while h.at().as_u64() < end {
        let now = h.at().as_u64();
        let Step::Wait(when) = h.drive(a) else {
            panic!("the device waits");
        };
        assert_eq!(h.counts[a].gets, gets, "no GET inside the backoff");
        let when = when.expect("the backoff arms a wake").as_u64();
        assert!(
            when > now,
            "woke at once {} ms before the lane's end",
            end - now
        );
        assert!(when <= end, "the wake {when} is past the lane's end {end}");
        wakes += 1;
        assert!(wakes < 12, "the backoff woke the engine {wakes} times");
        h.advance(when - now);
    }
    h.drive(a);
    assert!(
        h.counts[a].gets > gets,
        "the verification GET goes at the lane's end"
    );
}

#[test]
fn t_c5_the_exit_gate_holds_a_staged_re_emit_under_a_later_pause() {
    const HOLD: u64 = 60_000;
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.settle();
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "Staged."),
        Origin::Kalem,
    );
    h.advance(10_000);
    let mut staged = None;
    for _ in 0..400 {
        let step = h.poll_step(a);
        if let Step::Io(Io::Remote(op @ RemoteOp::Put { .. })) = &step {
            staged = Some(op.clone());
            break;
        }
        if let Some(Step::Wait(at)) = h.run_staged(a, step) {
            let now = h.at().as_u64();
            h.advance(
                at.map_or(1_000, |at| at.as_u64().saturating_sub(now))
                    .clamp(1, 60_000),
            );
        }
    }
    let staged = staged.expect("the PUT stages");
    let other = RemoteOp::Get {
        key: crate::model::Key::parse(&format!("f/{}", "c".repeat(25) + "a")).unwrap(),
    };
    let now = h.at();
    h.gov.report_remote(
        now,
        &other,
        &Err(crate::remote::Fault::Budget {
            scope: crate::hosted::BudgetScope::Writes,
            wait: crate::remote::BudgetWait::For(HOLD),
        }),
        &mut || 0,
    );
    match h.poll_step(a) {
        Step::Wait(Some(end)) => {
            assert_eq!(end.as_u64(), now.as_u64() + HOLD, "held to the pause's end")
        }
        Step::Io(Io::Remote(op)) if op == staged => panic!("the staged re-emit escaped the pause"),
        other => panic!("unexpected step {other:?}"),
    }
}

#[test]
fn t_fix4_a_blob_history_holds_wakes_the_live_push_at_the_holds_end() {
    const HOLD_MS: u64 = 5 * 60_000;
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.settle();
    let body = big_body(11, "s1scene1", 1_000_001);
    h.write(a, "manuscript/big.md", body, Origin::Kalem);
    let (_, key) = staged_blob_put(&mut h, a);
    let now = h.at();
    h.devices[a].engine.hold_history_key(
        now,
        key,
        crate::hosted::BudgetScope::File,
        crate::remote::BudgetWait::For(HOLD_MS),
    );
    h.devices[a].engine.finish(
        now,
        crate::engine::Done::Remote(Err(crate::remote::Fault::Cancelled)),
    );
    let end = now.as_u64() + HOLD_MS;
    h.write(
        a,
        "manuscript/other.md",
        scene("s1scene2", "Due."),
        Origin::Kalem,
    );
    let mut wakes = Vec::new();
    loop {
        let now = h.at().as_u64();
        let puts = h.counts[a].puts;
        let Step::Wait(when) = h.drive(a) else {
            panic!("the device waits");
        };
        if now >= end {
            assert!(
                h.counts[a].puts > puts,
                "the blob goes once History's wait ends"
            );
            break;
        }
        assert_eq!(h.counts[a].puts, puts, "nothing goes inside the wait");
        let when = when.expect("History's wait arms a wake").as_u64();
        assert!(
            when > now,
            "woke at once {} ms into the wait",
            now + HOLD_MS - end
        );
        assert!(when <= end, "the wake {when} is past the wait's end {end}");
        wakes.push(when);
        assert!(wakes.len() < 12, "the wait woke the engine {wakes:?}");
        h.advance(when - now);
    }
    assert_eq!(wakes.last(), Some(&end), "the wait's end wakes the push");
    h.settle();
    assert!(h.remote_files().contains_key("manuscript/big.md"));
}
