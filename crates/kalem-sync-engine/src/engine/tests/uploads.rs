use super::*;
use crate::engine::PublicationMutation;

#[test]
fn pin12_abort_wake_completes_under_read_only_after_503() {
    use crate::engine::{AbortThen, Io};
    use crate::gov::{Governor, Policy};
    use crate::hosted::StopKind;
    use crate::remote::{Fault, Reply};

    for epoch_cleanup in [true, false] {
        let mut h = capped_harness(400, 100);
        let a = h.add_device(true);
        if epoch_cleanup {
            h.devices[a]
                .engine
                .hold_epoch(Some("stale-upload".to_owned()));
        } else {
            h.write(
                a,
                "manuscript/a.md",
                big_body(0, "s1scene1", 500),
                Origin::Kalem,
            );
            step_until(&mut h, a, |h| h.counts[a].uploads == 1);
            h.devices[a]
                .engine
                .sending
                .as_mut()
                .unwrap()
                .upload
                .as_mut()
                .unwrap()
                .aborting = Some(AbortThen::Park);
        }

        let now = h.at();
        h.gov = Governor::with_policy(Policy::Hosted);
        h.gov.set_stop(StopKind::ReadOnly);
        if epoch_cleanup {
            assert_eq!(h.devices[a].engine.wake(now, &h.gov), Some(now));
        }
        let Step::Io(Io::Remote(op @ RemoteOp::UploadAbort { .. })) = h.poll_step(a) else {
            panic!("abort must go under ReadOnly");
        };
        let result = Err(Fault::Busy { retry_after: None });
        h.gov.report_remote(now, &op, &result, &mut || 20);
        h.devices[a].engine.finish_remote(now, result.into());

        let Step::Wait(Some(wake)) = h.poll_step(a) else {
            panic!("abort must wake after the 503 (epoch cleanup: {epoch_cleanup})");
        };
        assert_eq!(wake.as_u64(), now.as_u64() + 2_000);
        assert!(h.gov.admits_abort(wake));
        let engine = &mut h.devices[a].engine;
        assert!(matches!(
            engine.poll(wake, &h.gov, &mut || 0),
            Step::Io(Io::Remote(RemoteOp::UploadAbort { .. }))
        ));
        engine.finish_remote(wake, Ok(Reply::Aborted).into());
        assert!(engine.stale_upload.is_none());
        assert!(engine.sending.is_none());
    }
}

#[test]
fn a_terminal_epoch_cleanup_response_releases_the_stale_upload() {
    use crate::engine::Io;
    use crate::remote::Fault;

    for fault in [
        Fault::NotFound,
        Fault::NoResend {
            status: 400,
            max: None,
        },
    ] {
        let mut h = Harness::new(true);
        let a = h.add_device(false);
        let now = h.at();
        h.devices[a]
            .engine
            .hold_epoch(Some("stale-upload".to_owned()));
        assert!(matches!(
            h.poll_step(a),
            Step::Io(Io::Remote(RemoteOp::UploadAbort { upload })) if upload == "stale-upload"
        ));
        let engine = &mut h.devices[a].engine;
        assert!(!engine.finish_remote(now, Err(fault).into()));
        assert!(engine.stale_upload.is_none());
        assert!(matches!(h.poll_step(a), Step::Wait(None)));
    }
}

#[test]
fn upload_lost_part_reputs_it() {
    let mut h = capped_harness(400, 100);
    let a = h.add_device(true);
    let want = big_body(0, "s1scene1", 500);
    h.write(a, "manuscript/a.md", want.clone(), Origin::Kalem);
    step_until(&mut h, a, |h| h.counts[a].uploads >= 2);
    h.remote.lose_replies(1);
    settle_until(&mut h, |h| h.remote_files().contains_key("manuscript/a.md"));
    assert_eq!(h.counts[a].puts, 0, "no PUT on the upload path");
    let log = h.remote.write_log();
    assert_eq!(log.len(), 1, "one commit lands");
    let parts = log[0].bytes.len().div_ceil(100);
    let ns: Vec<u32> = h.part_sends[a].iter().map(|(n, _)| *n).collect();
    assert_eq!(
        ns.iter().filter(|n| **n == 2).count(),
        2,
        "part 2 goes twice, got {ns:?}"
    );
    assert_eq!(ns.len(), parts + 1, "one re-send in total, got {ns:?}");
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &want,
        "the file lands"
    );
}

#[test]
fn upload_mismatched_part_reputs_once() {
    let mut h = capped_harness(400, 100);
    let a = h.add_device(true);
    h.remote.mismatch_next_parts(1);
    let want = big_body(0, "s1scene1", 500);
    h.write(a, "manuscript/a.md", want.clone(), Origin::Kalem);
    settle_until(&mut h, |h| h.remote_files().contains_key("manuscript/a.md"));
    let log = h.remote.write_log();
    assert_eq!(log.len(), 1, "one commit lands");
    let parts = log[0].bytes.len().div_ceil(100);
    let ns: Vec<u32> = h.part_sends[a].iter().map(|(n, _)| *n).collect();
    assert_eq!(
        ns.iter().filter(|n| **n == 1).count(),
        2,
        "part 1 goes twice, got {ns:?}"
    );
    assert_eq!(ns.len(), parts + 1, "one re-send in total, got {ns:?}");
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &want,
        "the file lands"
    );
    assert!(h.saved_state(a).parked.is_empty(), "nothing parks");
}

#[test]
fn upload_mismatched_part_twice_aborts_then_parks() {
    let mut h = capped_harness(400, 100);
    let a = h.add_device(true);
    h.remote.mismatch_next_parts(99);
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    settle_until(&mut h, |h| !h.saved_state(a).parked.is_empty());
    assert_eq!(h.counts[a].puts, 0, "no PUT on the upload path");
    assert_eq!(h.counts[a].uploads, 8, "create, part, part, abort, twice");
    assert!(
        !h.remote_files().contains_key("manuscript/a.md"),
        "nothing lands"
    );
    let parked = h.saved_state(a).parked;
    assert_eq!(parked.len(), 1, "the key parks");
    let park = parked.values().next().expect("parked");
    assert_eq!(park.status, 400, "parked as a 400");
    assert_eq!(park.max, None, "a 400 carries no max");
    assert_eq!(parked.keys().next().expect("parked").1, Lane::Writes);
}

#[test]
fn upload_complete_400_after_void_parks_without_loop() {
    let mut h = capped_harness(400, 100);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    step_until(&mut h, a, |h| h.part_sends[a].iter().any(|(n, _)| *n == 1));
    let ids = h.remote.open_upload_ids();
    assert_eq!(ids.len(), 1, "the create opens one upload");
    assert!(h.remote.void_upload_part(&ids[0], 1), "the void lands");
    settle_until(&mut h, |h| !h.saved_state(a).parked.is_empty());
    let ns: Vec<u32> = h.part_sends[a].iter().map(|(n, _)| *n).collect();
    let mut sorted = ns.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(ns.len(), sorted.len(), "no part re-sends, got {ns:?}");
    assert!(ns.len() >= 2, "it is an upload, got {ns:?}");
    assert_eq!(
        h.counts[a].uploads,
        2 + ns.len(),
        "create, parts, one complete"
    );
    assert!(
        !h.remote_files().contains_key("manuscript/a.md"),
        "nothing lands"
    );
    let parked = h.saved_state(a).parked;
    assert_eq!(parked.len(), 1, "the key parks");
    let park = parked.values().next().expect("parked");
    assert_eq!(park.status, 400, "parked as a 400");
    assert_eq!(park.max, None, "a 400 carries no max");
    assert_eq!(parked.keys().next().expect("parked").1, Lane::Writes);
}

#[test]
fn upload_crash_loses_id_and_recreates() {
    let mut h = capped_harness(400, 100);
    let a = h.add_device(true);
    let want = big_body(0, "s1scene1", 500);
    h.write(a, "manuscript/a.md", want.clone(), Origin::Kalem);
    step_until(&mut h, a, |h| h.counts[a].uploads >= 1);
    h.crash(a);
    h.settle();
    let log = h.remote.write_log();
    assert_eq!(log.len(), 1, "one commit lands");
    let parts = log[0].bytes.len().div_ceil(100);
    assert_eq!(
        h.counts[a].uploads,
        3 + parts,
        "two creates, every part once, one complete"
    );
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &want,
        "the file lands"
    );
}

#[test]
fn upload_expiry_recreates_once_per_round() {
    let mut h = capped_harness(400, 100);
    let a = h.add_device(true);
    let want = big_body(0, "s1scene1", 500);
    h.write(a, "manuscript/a.md", want.clone(), Origin::Kalem);
    step_until(&mut h, a, |h| h.counts[a].uploads >= 1);
    let ids = h.remote.open_upload_ids();
    assert_eq!(ids.len(), 1, "the create opens one upload");
    assert!(h.remote.expire_upload(&ids[0]), "the expiry lands");
    step_until(&mut h, a, |h| h.counts[a].uploads >= 3);
    let ids = h.remote.open_upload_ids();
    assert_eq!(ids.len(), 1, "one upload re-creates");
    assert!(h.remote.expire_upload(&ids[0]), "the second expiry lands");
    h.drive(a);
    assert_eq!(
        h.counts[a].uploads, 4,
        "part, create, part: nothing more this round"
    );
    h.advance(31_000);
    h.settle();
    let log = h.remote.write_log();
    assert_eq!(log.len(), 1, "one commit lands");
    let parts = log[0].bytes.len().div_ceil(100);
    assert_eq!(
        h.counts[a].uploads,
        6 + parts,
        "a create, parts, and complete on top"
    );
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &want,
        "the file lands"
    );
}

#[test]
fn put_hash_mismatch_reseals_once_then_parks() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.remote.mismatch_next_puts(1);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    settle_until(&mut h, |h| h.remote_files().contains_key("manuscript/a.md"));
    assert_eq!(h.counts[a].puts, 2, "the re-seal retries once");
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body"),
        "the file lands"
    );
    assert!(h.saved_state(a).parked.is_empty(), "nothing parks");
    h.remote.mismatch_next_puts(99);
    h.write(
        a,
        "manuscript/b.md",
        scene("s1scene2", "body"),
        Origin::Kalem,
    );
    settle_until(&mut h, |h| !h.saved_state(a).parked.is_empty());
    assert_eq!(h.counts[a].puts, 4, "two tries per file");
    assert!(
        !h.remote_files().contains_key("manuscript/b.md"),
        "nothing lands"
    );
    let parked = h.saved_state(a).parked;
    assert_eq!(parked.len(), 1, "the key parks");
    let park = parked.values().next().expect("parked");
    assert_eq!((park.status, park.max), (400, None), "parked as a 400");
}

#[test]
fn range_version_change_restarts_the_fetch() {
    let mut h = capped_harness(400, 100);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    step_until(&mut h, b, |h| h.counts[b].ranges >= 1);
    let v2 = big_body(1, "s1scene1", 500);
    h.write(a, "manuscript/a.md", v2.clone(), Origin::Kalem);
    h.advance(31_000);
    h.drive(a);
    h.settle();
    let log = h.remote.write_log();
    assert_eq!(log.len(), 2, "two versions land");
    let parts = log[1].bytes.len().div_ceil(100);
    assert_eq!(
        h.counts[b].ranges,
        2 + parts,
        "one stale span, the trip, then every new span once"
    );
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the join"),
        &v2,
        "the joiner lands the new version"
    );
}

#[test]
fn range_hash_mismatch_restarts_once_then_waits() {
    let mut h = capped_harness(400, 100);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    h.settle();
    let parts = h.remote.write_log()[0].bytes.len().div_ceil(100);
    let key = match h.remote.exec(&RemoteOp::List {
        prefix: crate::remote::Prefix::F,
        after: None,
    }) {
        Ok(crate::remote::Reply::Listed { items, .. }) => {
            items.into_iter().next().expect("the key").key
        }
        _ => panic!("a listing"),
    };
    h.remote.set_corrupt(&key, true);
    let b = h.add_device(true);
    step_until(&mut h, b, |h| h.counts[b].ranges >= 2 * parts);
    loop {
        match h.step(b) {
            None => {}
            Some(Step::Wait(_)) => break,
            Some(other) => panic!("a wait, not {other:?}"),
        }
    }
    assert_eq!(
        h.counts[b].ranges,
        2 * parts,
        "two passes, then the fetch waits"
    );
    assert!(
        h.saved_state(b).pending.contains_key(&key),
        "the key waits unsettled"
    );
    h.remote.set_corrupt(&key, false);
    h.ping(b);
    h.advance(2_000);
    h.settle();
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the join"),
        &big_body(0, "s1scene1", 500),
        "the joiner lands it healed"
    );
}

#[test]
fn upload_complete_lost_adopts_on_hash_match() {
    let mut h = capped_harness(400, 100);
    let a = h.add_device(true);
    h.write(a, "manuscript/a.md", full_body(0, 500), Origin::Kalem);
    h.settle();
    let parts = h.remote.write_log()[0].bytes.len().div_ceil(100);
    let base = h.counts[a].uploads;
    h.write(a, "manuscript/a.md", full_body(1, 500), Origin::Kalem);
    h.advance(31_000);
    step_until(&mut h, a, |h| h.counts[a].uploads >= base + 1 + parts);
    h.remote.lose_replies(1);
    settle_until(&mut h, |h| h.counts[a].uploads >= base + 3 + parts);
    let log = h.remote.write_log();
    assert_eq!(log.len(), 2, "no second commit for the repeat");
    assert_eq!(
        log[0].bytes.len().div_ceil(100),
        log[1].bytes.len().div_ceil(100),
        "the premise holds: both seals slice to the same count"
    );
    assert_eq!(
        h.counts[a].uploads,
        base + 3 + parts,
        "create, parts, complete, complete"
    );
    let state = h.saved_state(a);
    let (key, entry) = state.entries.iter().next().expect("the entry");
    assert_eq!(
        entry.version, log[1].version,
        "the entry adopts the landed version"
    );
    assert_eq!(transfers(&state, key), 2);
}

#[test]
fn upload_create_412_for_a_blob_is_already_stored() {
    let mut h = capped_harness(500_000, 200_000);
    let a = h.add_device(true);
    let body = raw_body(7, 1_000_000);
    h.write(a, "manuscript/a.md", body.clone(), Origin::Other);
    h.lock(a, "manuscript/a.md");
    h.settle();
    let first = h.counts[a].uploads;
    assert!(first > 1, "the blob uploads in parts");
    h.crash(a);
    h.write(a, "manuscript/b.md", body, Origin::Other);
    h.lock(a, "manuscript/b.md");
    h.settle();
    assert_eq!(h.remote_files().len(), 2, "both files land");
    assert_eq!(
        h.counts[a].uploads,
        first + 1,
        "one blob create, then stored"
    );
    assert_eq!(
        h.part_sends[a].len(),
        h.remote.write_log()[0].bytes.len().div_ceil(200_000),
        "no part goes for a stored blob"
    );
    assert_eq!(h.counts[a].puts, 2, "both pointers go");
    assert_eq!(h.counts[a].gets, 0, "no GET on a blob 412");
}

#[test]
fn range_accumulator_checks_every_conjunct() {
    use sha2::{Digest, Sha256};
    let key = crate::model::Key::parse(&format!("f/{}", "a".repeat(26))).expect("a test key");
    let v1 = crate::model::Version::new("1".to_owned());
    let v2 = crate::model::Version::new("2".to_owned());
    let whole: Vec<u8> = (0..250u32).map(|n| (n % 251) as u8).collect();
    let digests: Vec<[u8; 32]> = whole
        .chunks(100)
        .map(|part| Sha256::digest(part).into())
        .collect();
    let mut hasher = Sha256::new();
    for digest in &digests {
        hasher.update(digest);
    }
    let hash: [u8; 32] = hasher.finalize().into();
    let range_of = |engine: &mut Engine, version, total, parts, hash, body: &[u8]| {
        engine.accumulate_range(&key, version, total, parts, hash, body)
    };
    let mut engine = bare_engine();
    engine.range = Some(super::RangeProgress {
        key: key.clone(),
        first: None,
        buf: Vec::new(),
    });
    let first = range_of(&mut engine, v1.clone(), 250, 3, hash, &whole[0..100]);
    assert!(matches!(first, super::RangeStep::More));
    let second = range_of(&mut engine, v1.clone(), 250, 3, hash, &whole[100..200]);
    assert!(matches!(second, super::RangeStep::More));
    match range_of(&mut engine, v1.clone(), 250, 3, hash, &whole[200..250]) {
        super::RangeStep::Done { version, bytes, .. } => {
            assert!(version == v1, "the first part's version");
            assert_eq!(bytes, whole, "the assembled bytes");
        }
        _ => panic!("the whole object verifies"),
    }
    for (label, version, total, parts, changed) in [
        ("version", v2.clone(), 250, 3, hash),
        ("total", v1.clone(), 251, 3, hash),
        ("parts", v1.clone(), 250, 2, hash),
        ("hash", v1.clone(), 250, 3, [0x55u8; 32]),
    ] {
        let mut engine = bare_engine();
        engine.range = Some(super::RangeProgress {
            key: key.clone(),
            first: None,
            buf: Vec::new(),
        });
        let first = range_of(&mut engine, v1.clone(), 250, 3, hash, &whole[0..100]);
        assert!(matches!(first, super::RangeStep::More));
        let step = range_of(
            &mut engine,
            version,
            total,
            parts,
            changed,
            &whole[100..200],
        );
        assert!(
            matches!(step, super::RangeStep::Restart),
            "a changed {label} restarts"
        );
    }
    let mut engine = bare_engine();
    engine.range = Some(super::RangeProgress {
        key: key.clone(),
        first: None,
        buf: Vec::new(),
    });
    let step = range_of(&mut engine, v1.clone(), 250, 3, hash, &whole[0..50]);
    assert!(
        matches!(step, super::RangeStep::Restart),
        "a short span restarts"
    );
    let plain: [u8; 32] = Sha256::digest(&whole).into();
    let mut engine = bare_engine();
    engine.range = Some(super::RangeProgress {
        key: key.clone(),
        first: None,
        buf: Vec::new(),
    });
    let first = range_of(&mut engine, v1.clone(), 250, 1, plain, &whole[0..100]);
    assert!(matches!(first, super::RangeStep::More));
    let second = range_of(&mut engine, v1.clone(), 250, 1, plain, &whole[100..200]);
    assert!(matches!(second, super::RangeStep::More));
    match range_of(&mut engine, v1.clone(), 250, 1, plain, &whole[200..250]) {
        super::RangeStep::Done { version, bytes, .. } => {
            assert!(version == v1, "the first part's version");
            assert_eq!(bytes, whole, "the assembled bytes");
        }
        _ => panic!("the single-part object verifies plain"),
    }
    let mut engine = bare_engine();
    engine.range = Some(super::RangeProgress {
        key: key.clone(),
        first: None,
        buf: Vec::new(),
    });
    let first = range_of(
        &mut engine,
        v1.clone(),
        250,
        1,
        [0x55u8; 32],
        &whole[0..100],
    );
    assert!(matches!(first, super::RangeStep::More));
    let second = range_of(
        &mut engine,
        v1.clone(),
        250,
        1,
        [0x55u8; 32],
        &whole[100..200],
    );
    assert!(matches!(second, super::RangeStep::More));
    let step = range_of(
        &mut engine,
        v1.clone(),
        250,
        1,
        [0x55u8; 32],
        &whole[200..250],
    );
    assert!(
        matches!(step, super::RangeStep::Restart),
        "a wrong plain hash restarts"
    );
}

#[test]
fn range_of_a_single_part_object_spanning_parts_lands() {
    let mut h = capped_harness(900_000, 100_000);
    let a = h.add_device(true);
    let mut body = b"---\nid: s9scene9\n---\n".to_vec();
    body.extend_from_slice(&raw_body(7, 1_200_000));
    h.write(a, "manuscript/a.md", body.clone(), Origin::Other);
    h.lock(a, "manuscript/a.md");
    h.settle();
    let blob = h
        .remote
        .write_log()
        .iter()
        .find(|e| e.key.as_str().starts_with("b/"))
        .map(|e| e.bytes.len());
    assert_eq!(h.counts[a].uploads, 0, "the writer sends one PUT");
    let sealed = blob.expect("the sealed blob");
    assert!(
        sealed < 900_000,
        "the premise holds: the seal fits one PUT, got {sealed}"
    );
    let b = h.add_device(true);
    h.settle();
    for _ in 0..5 {
        h.ping(b);
        h.advance(60_000);
        h.settle();
    }
    assert_eq!(
        h.counts[b].ranges, 0,
        "the reader never takes the range path"
    );
    assert_eq!(
        h.local_files(b).get("manuscript/a.md"),
        Some(&body),
        "the file lands"
    );
}

#[test]
fn thinning_busy_abandons_open_upload() {
    use crate::engine::Io;
    use crate::model::ProofEpoch;
    use crate::remote::{Fault, RemoteResult, Reply};

    let mut h = capped_harness(400, 100);
    let a = h.add_device(true);
    let original = ProofEpoch::parse("vault_1").unwrap();
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );

    let (upload, create) = loop {
        let step = h.poll_step(a);
        let Step::Io(Io::Remote(op)) = step else {
            assert!(h.run_staged(a, step).is_none(), "work reaches the upload");
            continue;
        };
        let result = h.remote.exec(&op);
        let at = h.at();
        if let Ok(Reply::UploadCreated { ref upload, .. }) = result {
            break (upload.clone(), op);
        }
        assert!(h.devices[a].engine.finish_remote(
            at,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch: Some(original.clone()),
                result,
                budget_key: None,
            }
        ));
    };
    let at = h.at();
    assert_eq!(create.write_epoch(), Some(&original));
    assert!(h.devices[a].engine.finish_remote(
        at,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: Some(original.clone()),
            result: Ok(Reply::UploadCreated {
                upload: upload.clone(),
                part_size: 100
            }),
            budget_key: None,
        }
    ));
    let Step::Io(Io::Remote(part @ RemoteOp::UploadPart { n: 1, .. })) = h.poll_step(a) else {
        panic!("the upload emits its first part");
    };
    assert_eq!(part.write_epoch(), Some(&original));
    assert!(
        h.devices[a]
            .engine
            .finish_remote(at, Err(Fault::Lost).into())
    );
    assert!(matches!(h.poll_step(a), Step::Io(Io::Remote(retry)) if retry == part));
    let busy = Err(Fault::ThinningBusy(7_000));
    h.gov.report_remote(at, &part, &busy, &mut || 0);
    assert!(h.gov.admits(at, Lane::Writes), "other vaults can write");
    assert!(h.gov.admits(at, Lane::Reads), "the account can read");
    assert!(!h.devices[a].engine.finish_remote(
        at,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: Some(original),
            result: busy,
            budget_key: None,
        },
    ));
    assert!(
        matches!(h.poll_step(a), Step::Io(Io::Remote(RemoteOp::UploadAbort { upload: cleanup })) if cleanup == upload)
    );
    assert!(
        !h.devices[a]
            .engine
            .finish_remote(at, Ok(Reply::Aborted).into())
    );
    let engine = &h.devices[a].engine;
    assert!(engine.stale_upload.is_none());
    assert!(engine.sending.is_none());
    assert_eq!(
        engine.status(&h.gov).thinning_until,
        Some(crate::model::Millis::from_u64(at.as_u64() + 7_000))
    );
    assert!(engine.state().entries.is_empty());
}

#[test]
fn stored_reply_requires_a_committing_op() {
    use crate::engine::{AbortThen, Io};
    use crate::model::Version;
    use crate::remote::{RemoteResult, Reply};

    for is_blob in [false, true] {
        for case in [
            "single",
            "upload create",
            "upload part",
            "upload abort",
            "upload complete",
        ] {
            let mut h = Harness::new(true);
            h.remote = MemRemote::hosted_with_epoch();
            let multipart = case != "single";
            if multipart {
                h.remote.set_single_put_max(400);
                h.remote.set_part_size(100);
            }
            let a = h.add_device(true);
            if is_blob {
                h.devices[a].engine.cfg.blob_threshold = 1;
            }
            h.write(
                a,
                "manuscript/a.md",
                big_body(0, "s1scene1", 500),
                Origin::Kalem,
            );
            let mut sent_key = None;
            for _ in 0..100 {
                let step = h.poll_step(a);
                let stop = match &step {
                    Step::Io(Io::Remote(RemoteOp::Put { key, .. })) if !multipart => {
                        sent_key = Some(key.clone());
                        true
                    }
                    Step::Io(Io::Remote(RemoteOp::UploadCreate { key, .. })) => {
                        sent_key = Some(key.clone());
                        case == "upload create"
                    }
                    Step::Io(Io::Remote(RemoteOp::UploadPart { .. })) => {
                        matches!(case, "upload part" | "upload abort")
                    }
                    Step::Io(Io::Remote(RemoteOp::UploadComplete { .. })) => {
                        assert_eq!(case, "upload complete");
                        true
                    }
                    _ => false,
                };
                if stop {
                    break;
                }
                assert!(
                    h.run_staged(a, step).is_none(),
                    "blob={is_blob} {case} reaches its step"
                );
            }
            let key = sent_key.expect("the write key was sent");
            assert_eq!(key.is_blob(), is_blob);
            if case == "upload abort" {
                let engine = &mut h.devices[a].engine;
                engine.outstanding = None;
                engine
                    .sending
                    .as_mut()
                    .unwrap()
                    .upload
                    .as_mut()
                    .unwrap()
                    .aborting = Some(AbortThen::Park);
                assert!(matches!(
                    h.poll_step(a),
                    Step::Io(Io::Remote(RemoteOp::UploadAbort { .. }))
                ));
            }
            let now = h.at();
            let engine = &mut h.devices[a].engine;
            let epoch = engine.proof_epoch.clone();
            let before_upload = engine.sending.as_ref().and_then(|s| s.upload.clone());
            let version = Version::new("v-stored".to_owned());
            let receipt = engine.sending.as_ref().and_then(|sending| {
                let sealed = sending.sealed.as_ref()?;
                let (hash, parts) = sending
                    .upload
                    .as_ref()
                    .map_or((*sealed.sha256(), 1), |upload| (upload.hash, upload.parts));
                Some(crate::remote::WriteReceipt {
                    key: key.clone(),
                    hash,
                    size: sealed.bytes().len() as u64,
                    parts,
                })
            });
            assert!(engine.finish_remote(
                now,
                RemoteResult {
                    account_stamp: None,
                    charged: 0,
                    epoch: epoch.clone(),
                    result: Ok(Reply::Stored {
                        receipt,
                        version: Some(version.clone()),
                    }),
                    budget_key: None,
                },
            ));
            let committing = matches!(case, "single" | "upload complete");
            if committing {
                if is_blob {
                    assert_eq!(engine.proven_at(key.id()), Some(&version));
                    assert!(engine.uploaded_blobs.contains(key.id()));
                    assert!(engine.blob_cache.contains_key(key.id()));
                    assert!(
                        engine
                            .sending
                            .as_ref()
                            .is_some_and(|s| !s.sealed_is_blob && s.blob_done),
                        "blob={is_blob} {case} advances to the pointer"
                    );
                } else {
                    assert_eq!(
                        engine.state.entries.get(&key).map(|e| &e.version),
                        Some(&version),
                        "blob={is_blob} {case} confirms the entry"
                    );
                    assert!(engine.sending.is_none());
                }
            } else {
                if is_blob {
                    assert!(
                        !engine.proven_at(key.id()).is_some(),
                        "blob={is_blob} {case} must not verify the blob"
                    );
                    assert!(!engine.uploaded_blobs.contains(key.id()));
                    assert!(!engine.blob_cache.contains_key(key.id()));
                    assert!(
                        engine
                            .sending
                            .as_ref()
                            .is_some_and(|s| s.sealed_is_blob && !s.blob_done),
                        "blob={is_blob} {case} must keep the blob upload in flight"
                    );
                } else {
                    assert!(
                        !engine.state.entries.contains_key(&key),
                        "blob={is_blob} {case} must not certify the write"
                    );
                    assert!(!engine.retry_get_412);
                    assert!(engine.sending.is_some());
                }
                let after_upload = engine.sending.as_ref().and_then(|s| s.upload.as_ref());
                assert_eq!(
                    after_upload.map(|u| (&u.id, u.next, u.aborting)),
                    before_upload.as_ref().map(|u| (&u.id, u.next, u.aborting)),
                    "blob={is_blob} {case} keeps its upload step"
                );
                let next_step = h.poll_step(a);
                match case {
                    "upload create" => assert!(matches!(
                        next_step,
                        Step::Io(Io::Remote(RemoteOp::UploadCreate { .. }))
                    )),
                    "upload part" => assert!(matches!(
                        next_step,
                        Step::Io(Io::Remote(RemoteOp::UploadPart { n: 1, .. }))
                    )),
                    "upload abort" => assert!(matches!(
                        next_step,
                        Step::Io(Io::Remote(RemoteOp::UploadAbort { .. }))
                    )),
                    _ => unreachable!(),
                }
                if !is_blob {
                    let engine = &mut h.devices[a].engine;
                    assert!(engine.finish_remote(
                        now,
                        RemoteResult {
                            account_stamp: None,
                            charged: 0,
                            epoch,
                            result: Ok(Reply::Stored {
                                receipt: None,
                                version: None
                            }),
                            budget_key: None,
                        },
                    ));
                    assert!(
                        !engine.retry_get_412,
                        "blob={is_blob} {case} must not arm a 412 readback on Stored(None)"
                    );
                    assert!(!engine.state.entries.contains_key(&key));
                }
            }
        }
    }
}

#[test]
fn upload_created_requires_uncreated_non_aborting_upload() {
    use crate::engine::{AbortThen, Io, Outstanding, PutSlot};
    use crate::remote::{RemoteResult, Reply};

    for is_blob in [false, true] {
        for case in [
            "upload create",
            "upload part",
            "upload complete",
            "upload abort with id",
            "upload abort without id",
        ] {
            let mut h = Harness::new(true);
            h.remote = MemRemote::hosted_with_epoch();
            h.remote.set_single_put_max(400);
            h.remote.set_part_size(100);
            let a = h.add_device(true);
            if is_blob {
                h.devices[a].engine.cfg.blob_threshold = 1;
            }
            h.write(
                a,
                "manuscript/a.md",
                big_body(0, "s1scene1", 500),
                Origin::Kalem,
            );
            for _ in 0..100 {
                let step = h.poll_step(a);
                let stop = match &step {
                    Step::Io(Io::Remote(RemoteOp::UploadCreate { .. })) => {
                        matches!(case, "upload create" | "upload abort without id")
                    }
                    Step::Io(Io::Remote(RemoteOp::UploadPart { .. })) => {
                        matches!(case, "upload part" | "upload abort with id")
                    }
                    Step::Io(Io::Remote(RemoteOp::UploadComplete { .. })) => {
                        case == "upload complete"
                    }
                    _ => false,
                };
                if stop {
                    break;
                }
                assert!(
                    h.run_staged(a, step).is_none(),
                    "blob={is_blob} {case} reaches its step"
                );
            }
            let slot = if is_blob {
                PutSlot::Blob
            } else {
                PutSlot::Push
            };
            if case == "upload abort with id" {
                let engine = &mut h.devices[a].engine;
                engine.outstanding = None;
                engine
                    .sending
                    .as_mut()
                    .unwrap()
                    .upload
                    .as_mut()
                    .unwrap()
                    .aborting = Some(AbortThen::Park);
                assert!(matches!(
                    h.poll_step(a),
                    Step::Io(Io::Remote(RemoteOp::UploadAbort { .. }))
                ));
            } else if case == "upload abort without id" {
                let engine = &mut h.devices[a].engine;
                engine
                    .sending
                    .as_mut()
                    .unwrap()
                    .upload
                    .as_mut()
                    .unwrap()
                    .aborting = Some(AbortThen::Park);
                engine.outstanding = Some(Outstanding::Put {
                    slot,
                    fenced: true,
                    sent: None,
                });
            }
            let now = h.at();
            let engine = &mut h.devices[a].engine;
            let epoch = engine.proof_epoch.clone();
            let original_id = engine
                .sending
                .as_ref()
                .and_then(|s| s.upload.as_ref())
                .and_then(|u| u.id.clone());
            assert!(engine.finish_remote(
                now,
                RemoteResult {
                    account_stamp: None,
                    charged: 0,
                    epoch,
                    result: Ok(Reply::UploadCreated {
                        upload: "late-upload-id".to_owned(),
                        part_size: 100,
                    }),
                    budget_key: None,
                },
            ));
            let upload = engine
                .sending
                .as_ref()
                .and_then(|s| s.upload.as_ref())
                .expect("upload stays in flight");
            if case == "upload create" {
                assert_eq!(upload.id.as_deref(), Some("late-upload-id"));
            } else {
                assert_eq!(
                    upload.id, original_id,
                    "blob={is_blob} {case} must not overwrite or install upload.id"
                );
                if case.starts_with("upload abort") {
                    assert_eq!(upload.aborting, Some(AbortThen::Park));
                }
            }
        }
    }
}

#[test]
fn push_412_requires_a_committing_op_and_matching_descriptor() {
    use crate::engine::{AbortThen, Io};
    use crate::model::Version;
    use crate::remote::{Current, Listed, RemoteResult, Reply};

    for case in [
        "single",
        "wrong key",
        "size mismatch",
        "parts mismatch",
        "upload create",
        "upload part",
        "upload abort",
        "upload complete",
    ] {
        let mut h = Harness::new(true);
        h.remote = MemRemote::hosted_with_epoch();
        let multipart = case.starts_with("upload");
        if multipart {
            h.remote.set_single_put_max(400);
            h.remote.set_part_size(100);
        }
        let a = h.add_device(true);
        h.write(
            a,
            "manuscript/a.md",
            big_body(0, "s1scene1", 500),
            Origin::Kalem,
        );
        let mut sent_key = None;
        for _ in 0..100 {
            let step = h.poll_step(a);
            let target = match &step {
                Step::Io(Io::Remote(RemoteOp::Put { key, .. })) if !multipart => {
                    sent_key = Some(key.clone());
                    true
                }
                Step::Io(Io::Remote(RemoteOp::UploadCreate { key, .. })) => {
                    sent_key = Some(key.clone());
                    case == "upload create"
                }
                Step::Io(Io::Remote(RemoteOp::UploadPart { .. })) => {
                    matches!(case, "upload part" | "upload abort")
                }
                Step::Io(Io::Remote(RemoteOp::UploadComplete { .. })) => {
                    assert_eq!(case, "upload complete");
                    true
                }
                _ => false,
            };
            if target {
                break;
            }
            assert!(h.run_staged(a, step).is_none(), "{case} reaches its push");
        }
        let key = sent_key.expect("the file key was sent");
        assert!(key.is_file());
        if case == "upload abort" {
            let engine = &mut h.devices[a].engine;
            engine.outstanding = None;
            engine
                .sending
                .as_mut()
                .unwrap()
                .upload
                .as_mut()
                .unwrap()
                .aborting = Some(AbortThen::Park);
            assert!(matches!(
                h.poll_step(a),
                Step::Io(Io::Remote(RemoteOp::UploadAbort { .. }))
            ));
        }
        let other_key = h.key_of("manuscript/other.md", Some("s1other1"));
        let now = h.at();
        let engine = &mut h.devices[a].engine;
        let sending = engine.sending.as_ref().unwrap();
        let sealed = sending.sealed.as_ref().unwrap();
        let (hash, parts) = sending
            .upload
            .as_ref()
            .map_or((*sealed.sha256(), 1), |upload| (upload.hash, upload.parts));
        let size = sealed.bytes().len() as u64;
        let version = Version::new("v-412".to_owned());
        let row_key = if case == "wrong key" {
            assert_ne!(other_key, key);
            engine.state.remote_missing.insert(key.clone());
            other_key
        } else {
            key.clone()
        };
        let epoch = engine.proof_epoch.clone();
        assert!(engine.finish_remote(
            now,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch,
                result: Ok(Reply::Precondition {
                    current: Current::Known(Some(Listed {
                        key: row_key,
                        version: version.clone(),
                        size: size + u64::from(case == "size mismatch"),
                        hash: Some(hash),
                        parts: parts + u32::from(case == "parts mismatch"),
                    })),
                }),
                budget_key: None,
            },
        ));
        if matches!(case, "single" | "upload complete") {
            assert_eq!(
                engine.state.entries.get(&key).map(|e| &e.version),
                Some(&version),
                "{case} adopts the matching landed write"
            );
            assert!(!engine.retry_get_412);
            assert!(engine.sending.is_none());
        } else {
            assert!(
                !engine.state.entries.contains_key(&key),
                "{case} must not adopt on 412"
            );
            assert!(engine.retry_get_412, "{case} must fall back to GET");
            assert!(engine.sending.is_some());
            if case == "wrong key" {
                assert!(
                    engine.state.remote_missing.contains(&key),
                    "wrong-key 412 must not clear remote_missing"
                );
                assert_eq!(
                    engine.sending.as_ref().unwrap().after_412,
                    Some(Current::Unknown),
                    "wrong-key 412 must not record the foreign row"
                );
            }
        }
    }
}

#[test]
fn abort_round_and_hold_epoch_clear_range_progress() {
    use crate::engine::Io;
    use crate::model::ProofEpoch;
    use crate::remote::RemoteResult;

    for via_epoch in [false, true] {
        let mut h = capped_harness(400, 100);
        if via_epoch {
            h.remote = MemRemote::hosted_with_epoch();
            h.remote.set_single_put_max(400);
            h.remote.set_part_size(100);
        }
        let a = h.add_device(true);
        h.write(
            a,
            "manuscript/a.md",
            big_body(0, "s1scene1", 500),
            Origin::Kalem,
        );
        h.settle();
        let b = h.add_device(true);
        step_until(&mut h, b, |h| h.counts[b].ranges >= 1);
        assert!(
            h.devices[b].engine.range.is_some(),
            "range progress is populated after part 1"
        );
        if via_epoch {
            let Step::Io(Io::Remote(op @ RemoteOp::GetRange { .. })) = h.poll_step(b) else {
                panic!("next step is the second range span");
            };
            let result = h.remote.exec(&op);
            let now = h.at();
            let engine = &mut h.devices[b].engine;
            let next_epoch = ProofEpoch::parse("vault_next_epoch").unwrap();
            assert_ne!(engine.proof_epoch.as_ref(), Some(&next_epoch));
            assert!(!engine.finish_remote(
                now,
                RemoteResult {
                    account_stamp: None,
                    charged: 0,
                    epoch: Some(next_epoch),
                    result,
                    budget_key: None,
                },
            ));
            assert!(engine.epoch_held);
            assert!(
                engine.range.is_none(),
                "hold_epoch must clear in-flight range progress"
            );
        } else {
            h.devices[b].engine.abort_round();
            assert!(
                h.devices[b].engine.range.is_none(),
                "abort_round must clear in-flight range progress"
            );
        }
    }
}

#[test]
fn a_live_commit_is_marked_when_emitted_and_stays_marked_during_abort() {
    use crate::engine::{AbortThen, Io};
    use crate::remote::Fault;

    let mut h = capped_harness(400, 100);
    let dev = h.add_device(true);
    h.write(
        dev,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    let mut saw_create = false;
    let mut saw_part = false;
    for _ in 0..100 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op)) = &step {
            let sending = h.devices[dev].engine.sending.as_ref();
            let commit_emitted = sending.is_some_and(|send| send.commit_emitted);
            match op {
                RemoteOp::UploadCreate { .. } => {
                    saw_create = true;
                    assert!(!commit_emitted);
                }
                RemoteOp::UploadPart { .. } => {
                    saw_part = true;
                    assert!(!commit_emitted);
                }
                RemoteOp::UploadComplete { .. } => {
                    assert!(saw_create && saw_part);
                    assert!(
                        commit_emitted,
                        "the engine records emission before the reply"
                    );
                    let now = h.at();
                    let engine = &mut h.devices[dev].engine;
                    assert!(engine.finish_remote(now, Err(Fault::Lost).into()));
                    engine
                        .sending
                        .as_mut()
                        .unwrap()
                        .upload
                        .as_mut()
                        .unwrap()
                        .aborting = Some(AbortThen::Park);
                    assert!(matches!(
                        h.poll_step(dev),
                        Step::Io(Io::Remote(RemoteOp::UploadAbort { .. }))
                    ));
                    assert!(
                        h.devices[dev]
                            .engine
                            .sending
                            .as_ref()
                            .unwrap()
                            .commit_emitted
                    );
                    return;
                }
                _ => {}
            }
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("no UploadComplete was emitted");
}

#[test]
fn lost_complete_then_abort_is_still_salvaged() {
    use crate::engine::Io;
    use crate::remote::{Fault, Reply};

    let mut h = capped_harness(400, 100);
    h.remote = MemRemote::hosted_with_epoch();
    h.remote.set_single_put_max(400);
    h.remote.set_part_size(100);
    let dev = h.add_device(true);
    h.write(
        dev,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    for _ in 0..100 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op @ RemoteOp::UploadComplete { .. })) = &step {
            let now = h.at();
            let version = h.remote.exec_proven(op);
            assert!(matches!(version.result, Ok(Reply::Stored { .. })));
            let engine = &mut h.devices[dev].engine;
            let stamp = engine.sending.as_ref().unwrap().stamp.clone().unwrap();
            assert!(engine.finish_remote(now, Err(Fault::Lost).into()));
            assert!(matches!(
                h.poll_step(dev),
                Step::Io(Io::Remote(RemoteOp::UploadComplete { .. }))
            ));
            let engine = &mut h.devices[dev].engine;
            assert!(engine.finish_remote(
                now,
                Err(Fault::Quota(crate::hosted::QuotaKind::Storage)).into()
            ));
            let Step::Io(Io::Remote(abort @ RemoteOp::UploadAbort { .. })) = h.poll_step(dev)
            else {
                panic!("quota starts an abort");
            };
            let expired = h.remote.exec_proven(&abort);
            assert!(matches!(expired.result, Err(Fault::UploadExpired)));
            let engine = &mut h.devices[dev].engine;
            assert!(engine.finish_remote(now, expired));
            assert!(engine.sending.is_none());
            engine.hold_epoch(None);
            engine.apply_retry();
            assert_eq!(
                engine
                    .resend_info
                    .as_ref()
                    .map(|info| &info.descriptor.stamp),
                Some(&stamp)
            );
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("no upload complete");
}

#[test]
fn stale_epoch_multipart_aborts_old_session_and_recovers_in_fresh_session() {
    for phase in [StalePhase::Prepare, StalePhase::Part, StalePhase::Complete] {
        assert_eq!(
            stale_epoch_multipart_phase(phase, PublicationMutation::Clean),
            Ok(())
        );
    }
    assert_eq!(
        stale_epoch_multipart_phase(
            StalePhase::Complete,
            PublicationMutation::KeepOldMultipartSession
        ),
        Err("ExactOldMultipartSessionAborted")
    );
}

#[derive(Clone, Copy)]
enum StalePhase {
    Prepare,
    Part,
    Complete,
}

fn stale_epoch_multipart_phase(
    phase: StalePhase,
    mutation: PublicationMutation,
) -> Result<(), &'static str> {
    use crate::engine::Io;
    use crate::remote::{Cond, Fault};

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    h.remote.set_single_put_max(400);
    h.remote.set_part_size(100);
    let dev = h.add_device(true);
    h.devices[dev].engine.publication_mutation = mutation;
    let path = "manuscript/a.md";
    let bytes = big_body(0, "s1scene1", 500);
    h.write(dev, path, bytes.clone(), Origin::Kalem);
    let (old_id, old_epoch) = (0..120)
        .find_map(|_| {
            let step = h.poll_step(dev);
            let stale = match (&step, phase) {
                (
                    Step::Io(Io::Remote(op @ RemoteOp::UploadCreate { epoch, .. })),
                    StalePhase::Prepare,
                ) => Some((op, None, epoch)),
                (
                    Step::Io(Io::Remote(op @ RemoteOp::UploadPart { upload, epoch, .. })),
                    StalePhase::Part,
                )
                | (
                    Step::Io(Io::Remote(op @ RemoteOp::UploadComplete { upload, epoch, .. })),
                    StalePhase::Complete,
                ) => Some((op, Some(upload.clone()), epoch)),
                _ => None,
            };
            if let Some((op, upload, epoch)) = stale {
                h.remote.bump_proof_epoch();
                let response = h.remote.exec_proven(op);
                assert!(matches!(response.result, Err(Fault::StaleEpoch)));
                let now = h.at();
                assert!(!h.devices[dev].engine.finish_remote(now, response));
                Some((upload, epoch.clone()))
            } else {
                assert!(h.run_staged(dev, step).is_none());
                None
            }
        })
        .expect("the old session reaches the selected phase");
    if let Some(old_id) = &old_id {
        let cleanup = h.poll_step(dev);
        if !matches!(
            &cleanup,
            Step::Io(Io::Remote(RemoteOp::UploadAbort { upload })) if upload == old_id
        ) {
            return Err("ExactOldMultipartSessionAborted");
        }
        h.run_staged(dev, cleanup);
    }
    assert!(matches!(h.poll_step(dev), Step::Wait(None)));
    h.devices[dev].engine.apply_retry();
    let mut created = false;
    for _ in 0..120 {
        let step = h.poll_step(dev);
        match &step {
            Step::Io(Io::Remote(RemoteOp::UploadCreate { epoch, cond, .. })) => {
                assert_ne!(epoch, &old_epoch);
                assert!(epoch.is_some());
                assert!(matches!(cond, Cond::IfNoneMatchAny));
                assert!(!created);
                created = true;
            }
            Step::Io(Io::Remote(
                RemoteOp::UploadPart { upload, .. }
                | RemoteOp::UploadComplete { upload, .. }
                | RemoteOp::UploadAbort { upload },
            )) => {
                assert_ne!(
                    Some(upload),
                    old_id.as_ref(),
                    "the old ID appears only in cleanup"
                );
                assert!(created);
            }
            _ => {}
        }
        h.run_staged(dev, step);
        if !h.remote.write_log().is_empty() {
            assert!(created);
            assert_eq!(h.remote.write_log().len(), 1);
            assert_eq!(h.remote_files().get(path), Some(&bytes));
            return Ok(());
        }
    }
    panic!("the replacement session did not complete");
}

#[test]
fn thinning_busy_on_in_round_abort_and_epoch_cleanup_never_spins() {
    use crate::engine::{AbortThen, Io};
    use crate::gov::{Governor, Policy};
    use crate::model::Millis;
    use crate::remote::Fault;

    for epoch_cleanup in [false, true] {
        let mut h = capped_harness(400, 100);
        h.gov = Governor::with_policy(Policy::Hosted);
        let dev = h.add_device(true);
        if epoch_cleanup {
            h.devices[dev]
                .engine
                .hold_epoch(Some("stale-upload".to_owned()));
        } else {
            h.write(
                dev,
                "manuscript/a.md",
                big_body(0, "s1scene1", 500),
                Origin::Kalem,
            );
            step_until(&mut h, dev, |h| h.counts[dev].uploads == 1);
            h.devices[dev]
                .engine
                .sending
                .as_mut()
                .unwrap()
                .upload
                .as_mut()
                .unwrap()
                .aborting = Some(AbortThen::Park);
        }
        let now = h.at();
        let Step::Io(Io::Remote(op @ RemoteOp::UploadAbort { .. })) = h.poll_step(dev) else {
            panic!("the cleanup was emitted");
        };
        let fault = Err(Fault::ThinningBusy(60_000));
        h.gov.report_remote(now, &op, &fault, &mut || 20);
        h.devices[dev].engine.finish_remote(now, fault.into());
        assert_eq!(
            h.gov.wait_until_abort(now),
            Some(Millis::from_u64(now.as_u64() + 2_000))
        );
        assert!(h.devices[dev].engine.thinning_until.is_none());
        assert!(
            matches!(h.poll_step(dev), Step::Wait(_)),
            "no second abort at the same clock"
        );
    }
}

#[test]
fn lost_complete_then_thinning_busy_is_salvaged() {
    use crate::engine::{Io, Stage};
    use crate::remote::{Fault, Reply};

    let mut h = capped_harness(400, 100);
    h.remote = MemRemote::hosted_with_epoch();
    h.remote.set_single_put_max(400);
    h.remote.set_part_size(100);
    let dev = h.add_device(true);
    h.write(
        dev,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    for _ in 0..100 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op @ RemoteOp::UploadComplete { upload, .. })) = &step {
            assert!(matches!(
                h.remote.exec_proven(op).result,
                Ok(Reply::Stored { .. })
            ));
            let now = h.at();
            let engine = &mut h.devices[dev].engine;
            let stamp = engine.sending.as_ref().unwrap().stamp.clone().unwrap();
            assert!(engine.finish_remote(now, Err(Fault::Lost).into()));
            assert!(matches!(h.poll_step(dev), Step::Io(Io::Remote(retry)) if retry == *op));
            let reply = h.remote.read_fault(Fault::ThinningBusy(7_000));
            let engine = &mut h.devices[dev].engine;
            assert!(!engine.finish_remote(now, reply));
            assert_eq!(engine.stage, Stage::Idle);
            assert_eq!(
                engine
                    .resend_info
                    .as_ref()
                    .map(|info| &info.descriptor.stamp),
                Some(&stamp)
            );
            assert_eq!(engine.stale_upload.as_ref(), Some(upload));
            assert!(
                matches!(h.poll_step(dev), Step::Io(Io::Remote(RemoteOp::UploadAbort { upload: cleanup })) if cleanup == *upload)
            );
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("no complete was emitted");
}

#[test]
fn t_fix2_c1_epoch_cleanup_file_pause_gets_retry_deadline_never_loops() {
    use crate::engine::Io;
    use crate::gov::{Governor, Policy};
    use crate::hosted::BudgetScope;
    use crate::remote::{BudgetWait, Fault, Reply};

    let mut h = Harness::new(true);
    h.gov = Governor::with_policy(Policy::Hosted);
    let dev = h.add_device(false);
    h.devices[dev]
        .engine
        .hold_epoch(Some("stale-upload".to_owned()));

    let mut waits = Vec::new();
    for _ in 0..3 {
        let now = h.at();
        let Step::Io(Io::Remote(op @ RemoteOp::UploadAbort { .. })) = h.poll_step(dev) else {
            panic!("expected EpochCleanup UploadAbort");
        };
        let result = Err(Fault::Budget {
            scope: BudgetScope::File,
            wait: BudgetWait::Unusable,
        });
        let judged = h.devices[dev].engine.judge_remote(result.into());
        h.gov.report_judged(now, &op, &judged, &mut || 20);
        h.devices[dev].engine.finish_judged(now, judged);

        let Step::Wait(Some(wake)) = h.poll_step(dev) else {
            panic!("cleanup abort must wait after a File pause");
        };
        assert!(wake > now, "wake must be strictly in the future");
        waits.push(wake.as_u64() - now.as_u64());

        h.advance(wake.as_u64() - now.as_u64() - 1);
        assert!(
            matches!(h.poll_step(dev), Step::Wait(Some(w)) if w == wake),
            "no send before the retry deadline"
        );
        h.advance(1);
    }
    assert_eq!(
        waits,
        vec![2_000, 4_000, 8_000],
        "cleanup abort unusable File pauses must double 2 s, 4 s, 8 s"
    );

    let now = h.at();
    let Step::Io(Io::Remote(op @ RemoteOp::UploadAbort { .. })) = h.poll_step(dev) else {
        panic!("expected retry at expiry");
    };
    let judged = h.devices[dev]
        .engine
        .judge_remote(Ok(Reply::Aborted).into());
    h.gov.report_judged(now, &op, &judged, &mut || 20);
    h.devices[dev].engine.finish_judged(now, judged);
    assert!(h.devices[dev].engine.stale_upload.is_none());
}

#[test]
fn cleanup_history_reserve_wait_does_not_hold_live_work_and_resets_after_abort() {
    use crate::engine::Io;
    use crate::gov::{Governor, Policy};
    use crate::hosted::HistoryReserveResource;
    use crate::model::Millis;
    use crate::remote::{Fault, Reply};

    for terminal in [Ok(Reply::Aborted), Err(Fault::NotFound)] {
        let mut h = Harness::new(true);
        h.gov = Governor::with_policy(Policy::Hosted);
        let dev = h.add_device(false);
        h.devices[dev]
            .engine
            .capture_abandoned_upload(Some("stale".into()));
        for expected in [2_000, 4_000, 8_000] {
            let now = h.at();
            let Step::Io(Io::Remote(op @ RemoteOp::UploadAbort { .. })) = h.poll_step(dev) else {
                panic!("cleanup abort is due");
            };
            let engine = &mut h.devices[dev].engine;
            let judged = engine.judge_remote(
                Err(Fault::HistoryReserve {
                    resource: HistoryReserveResource::Bytes,
                    wait: None,
                })
                .into(),
            );
            h.gov.report_judged(now, &op, &judged, &mut || 0);
            engine.finish_judged(now, judged);
            assert_eq!(engine.stale_upload.as_deref(), Some("stale"));
            assert_eq!(
                engine.budget.stale_upload_retry_at,
                Some(Millis::from_u64(now.as_u64() + expected))
            );
            assert!(engine.history_write.unexpected_reserve_until.is_none());
            if expected == 2_000 {
                assert!(
                    engine.live_work_due(now, &h.gov),
                    "the abort has no engine-wide wait"
                );
                let before = h.counts[dev].lists;
                h.drive(dev);
                assert!(
                    h.counts[dev].lists > before,
                    "the vault fetches while its cleanup waits"
                );
            }
            assert!(!matches!(
                h.poll_step(dev),
                Step::Io(Io::Remote(RemoteOp::UploadAbort { .. }))
            ));
            h.advance(expected);
        }
        let now = h.at();
        let Step::Io(Io::Remote(op @ RemoteOp::UploadAbort { .. })) = h.poll_step(dev) else {
            panic!("cleanup abort is due again");
        };
        let engine = &mut h.devices[dev].engine;
        let judged = engine.judge_remote(terminal.into());
        h.gov.report_judged(now, &op, &judged, &mut || 0);
        engine.finish_judged(now, judged);
        assert!(engine.stale_upload.is_none());
        assert!(engine.budget.stale_upload_retry_at.is_none());
        assert_eq!(engine.budget.stale_upload_misses, 0);
    }
}

#[test]
fn t_fix2_c1_judge_file_budget_verifies_upload_part_and_complete_target_key() {
    use crate::engine::Io;
    use crate::gov::{Governor, Policy};
    use crate::hosted::BudgetScope;
    use crate::remote::{BudgetWait, Fault, RemoteResult};

    let foreign = crate::model::Key::parse(&format!("f/z{}", "a".repeat(25))).unwrap();
    let two_hours = 2 * 3_600_000;

    for step_kind in ["part", "complete"] {
        for matching in [false, true] {
            let mut h = capped_harness(400, 100);
            h.gov = Governor::with_policy(Policy::Hosted);
            let dev = h.add_device(true);
            h.write(
                dev,
                "manuscript/big.md",
                big_body(0, "s1scene1", 500),
                Origin::Kalem,
            );
            let mut hit = false;
            for _ in 0..100 {
                let step = h.poll_step(dev);
                let is_target = matches!(
                    (&step, step_kind),
                    (
                        Step::Io(Io::Remote(RemoteOp::UploadPart { n: 1, .. })),
                        "part"
                    ) | (
                        Step::Io(Io::Remote(RemoteOp::UploadComplete { .. })),
                        "complete"
                    )
                );
                if is_target {
                    let Step::Io(Io::Remote(op)) = step else {
                        unreachable!()
                    };
                    let now = h.at();
                    let own = h.devices[dev]
                        .engine
                        .outstanding_key()
                        .expect("upload step has target key");
                    let named = if matching {
                        own.clone()
                    } else {
                        foreign.clone()
                    };
                    let raw = RemoteResult {
                        account_stamp: None,
                        charged: 0,
                        epoch: h.devices[dev].engine.proof_epoch.clone(),
                        result: Err(Fault::Budget {
                            scope: BudgetScope::File,
                            wait: BudgetWait::For(two_hours),
                        }),
                        budget_key: Some(named),
                    };
                    let judged = h.devices[dev].engine.judge_remote(raw);
                    let expected_wait = if matching {
                        BudgetWait::For(two_hours)
                    } else {
                        BudgetWait::Unusable
                    };
                    assert_eq!(
                        judged.result(),
                        &Err(Fault::Budget {
                            scope: BudgetScope::File,
                            wait: expected_wait,
                        }),
                        "step={step_kind} matching={matching}"
                    );
                    h.gov.report_judged(now, &op, &judged, &mut || 20);
                    h.devices[dev].engine.finish_judged(now, judged);
                    let expected_end = now.as_u64() + if matching { two_hours } else { 2_000 };
                    assert_eq!(
                        h.devices[dev].engine.file_hold_end(now, &own),
                        Some(crate::model::Millis::from_u64(expected_end)),
                        "step={step_kind} matching={matching}"
                    );
                    hit = true;
                    break;
                }
                assert!(h.run_staged(dev, step).is_none());
            }
            assert!(hit, "never reached {step_kind}");
        }
    }
}
