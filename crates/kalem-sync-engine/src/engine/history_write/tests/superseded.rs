use super::faults::governed_fault;
use super::*;

fn fresh_multipart_proof(h: &mut Harness, dev: usize) -> Key {
    let engine = &mut h.devices[dev].engine;
    let (row, _) = engine
        .history_archive_row("notes/archive.md", &crate::model::IdentOf::Out, &big())
        .unwrap();
    let sealed = engine.seal_dependency(&row.blob, &big()).unwrap();
    let parts = u32::try_from(sealed.bytes().len().div_ceil(100)).unwrap();
    let hash = object_hash(sealed.bytes(), parts, 100).unwrap();
    engine.plant_blob_proof_hashed(row.blob.id().to_owned(), Version::new("live".into()), hash);
    row.blob
}

fn dropped_after_a_lost_append(h: &mut Harness, dev: usize) -> (HistoryKey, Sealed) {
    let blob = fresh_multipart_proof(h, dev);
    stage_with_blob(h, dev, &big());
    let op = append(h, dev);
    let RemoteOp::HistoryAppend {
        key: first, body, ..
    } = op.clone()
    else {
        unreachable!()
    };
    let first_pub_id =
        crate::hist::Manifest::open(&h.devices[dev].engine.keys, &first, body.bytes())
            .unwrap()
            .meta()
            .pub_id
            .expect("first append carries pub_id");
    governed_fault(h, dev, &op, Fault::Lost);
    raise_floor(h, dev, 1);
    for _ in 0..64 {
        let staged = h.devices[dev].engine.state.history.outbox.as_ref();
        if staged.is_some_and(|intent| intent.meta.key != first) {
            break;
        }
        let step = h.poll_step(dev);
        assert!(
            !matches!(step, Step::Io(Io::Remote(RemoteOp::HistoryAppend { .. }))),
            "an append went before the restage"
        );
        if let Some(wait) = h.run_staged(dev, step) {
            advance_history_wait(h, wait);
        }
    }
    let restaged = h.devices[dev]
        .engine
        .state
        .history
        .outbox
        .as_ref()
        .expect("restaged");
    assert!(restaged.meta.key > first, "restaged above the absent key");
    assert_eq!(
        restaged.meta.pub_id,
        Some(first_pub_id),
        "restage preserves the durable pub_id"
    );
    let now = h.at().as_u64();
    h.advance(blob_proof::PROOF_MAX_AGE_MS.saturating_sub(now));
    let mut read = None;
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op)) = &step
            && (matches!(op, RemoteOp::HistoryAppend { .. })
                || matches!(op, RemoteOp::Get { key } | RemoteOp::HistoryBlobCreate { key, .. } if *key == blob))
        {
            read = Some(op.clone());
            break;
        }
        if let Some(wait) = h.run_staged(dev, step) {
            advance_history_wait(h, wait);
        }
    }
    let read = read.expect("a History dependency operation");
    assert!(
        matches!(read, RemoteOp::Get { .. }),
        "the aged blob is read first: {read:?}"
    );
    governed_fault(h, dev, &read, Fault::NotFound);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    assert!(engine.history_blob_needed(now).is_some());
    assert!(!engine.supply_history_blob(now, OID, &blob, &big()));
    assert!(engine.state.history.outbox.is_none(), "the intent goes");
    h.drive(dev);
    let saved = h.saved_state(dev);
    assert!(saved.history.outbox.is_none(), "the drop is saved");
    assert!(
        saved.history.staged_counter > first.counter(),
        "high-water counter survives M7 drop"
    );
    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    h.drive(dev);
    (first, body)
}

fn staged_again(h: &mut Harness, dev: usize, first: &HistoryKey, first_body: &Sealed) {
    let expected_pub_id =
        crate::hist::Manifest::open(&h.devices[dev].engine.keys, first, first_body.bytes())
            .unwrap()
            .meta()
            .pub_id
            .expect("first append carries pub_id");
    stage_with_blob(h, dev, &big());
    let saved = h.saved_state(dev);
    let intent = saved.history.outbox.as_ref().expect("staged again");
    assert!(intent.meta.key > *first, "above every key it was sent at");
    assert_eq!(
        intent.meta.pub_id,
        Some(expected_pub_id),
        "re-staging derives the same durable pub_id"
    );
}

fn refused_at_the_moved_tip(h: &mut Harness, dev: usize, first: &HistoryKey) {
    let op = append(h, dev);
    let RemoteOp::HistoryAppend { key, .. } = &op else {
        unreachable!()
    };
    assert!(key > first);
    governed_fault(h, dev, &op, Fault::StaleTip);
}

fn next_append_with_backoff(h: &mut Harness, dev: usize) -> RemoteOp {
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op @ RemoteOp::HistoryAppend { .. })) = step {
            return op;
        }
        if let Some(Step::Wait(Some(at))) = h.run_staged(dev, step) {
            let now = h.at();
            assert!(
                at.as_u64() <= now.as_u64() + crate::gov::BACKOFF_MAX_MS,
                "History parked past max backoff: {at:?} (now={now:?})"
            );
            h.advance(at.as_u64().saturating_sub(now.as_u64()).max(1));
        }
    }
    panic!(
        "no History append: {:?}",
        h.devices[dev].engine.history_publish_hold(h.at())
    );
}

#[test]
fn pub_id_a_delayed_first_append_past_ten_restages_and_restarts_publishes_once() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let first_op = next_append_with_backoff(&mut h, dev);
    let RemoteOp::HistoryAppend {
        key: first,
        body: first_body,
        ..
    } = first_op.clone()
    else {
        unreachable!()
    };
    let expected_pub_id =
        crate::hist::Manifest::open(&h.devices[dev].engine.keys, &first, first_body.bytes())
            .unwrap()
            .meta()
            .pub_id
            .expect("first append carries pub_id");
    governed_fault(&mut h, dev, &first_op, Fault::Lost);

    let mut prev_key = first.clone();
    for round in 1..=10u64 {
        raise_floor(&mut h, dev, round);
        let op = next_append_with_backoff(&mut h, dev);
        let RemoteOp::HistoryAppend { key, body, .. } = &op else {
            unreachable!()
        };
        assert!(key > &prev_key, "round {round}: strictly rising key");
        let opened =
            crate::hist::Manifest::open(&h.devices[dev].engine.keys, key, body.bytes()).unwrap();
        assert_eq!(
            opened.meta().pub_id,
            Some(expected_pub_id),
            "round {round}: same pub_id"
        );
        governed_fault(&mut h, dev, &op, Fault::Lost);
        if round % 2 == 0 {
            h.crash(dev);
            h.devices[dev].engine.set_history_interval(Some(INTERVAL));
        }
        prev_key = key.clone();
    }

    raise_floor(&mut h, dev, 11);
    let final_op = next_append_with_backoff(&mut h, dev);
    let RemoteOp::HistoryAppend { key: twelfth, .. } = &final_op else {
        unreachable!()
    };
    assert!(twelfth.counter() >= 12);
    plant_append(&mut h, &first, &first_body);
    governed_fault(&mut h, dev, &final_op, Fault::StaleTip);

    let mut appended = Vec::new();
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::HistoryAppend { key, .. })) = &step {
            appended.push(key.clone());
        }
        if let Some(Step::Wait(Some(at))) = h.run_staged(dev, step) {
            if h.devices[dev].engine.history_confirmed_oid(INTERVAL) == Some(OID) {
                break;
            }
            let now = h.at();
            h.advance(
                at.as_u64()
                    .saturating_sub(now.as_u64())
                    .clamp(1, crate::gov::BACKOFF_MAX_MS),
            );
        }
    }
    assert_published_once_at(&h, dev, &appended, &first);
}

#[test]
fn pub_id_an_unsent_replacement_confirms_a_landed_predecessor_without_an_exact_read() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let first_op = append(&mut h, dev);
    let RemoteOp::HistoryAppend {
        key: first,
        body: first_body,
        ..
    } = first_op.clone()
    else {
        unreachable!()
    };
    governed_fault(&mut h, dev, &first_op, Fault::Lost);
    raise_floor(&mut h, dev, 1);
    for _ in 0..64 {
        if h.saved_state(dev)
            .history
            .outbox
            .as_ref()
            .is_some_and(|intent| intent.meta.key > first)
        {
            break;
        }
        let step = h.poll_step(dev);
        assert!(
            !matches!(step, Step::Io(Io::Remote(RemoteOp::HistoryAppend { .. }))),
            "replacement must not be sent yet"
        );
        if let Some(wait) = h.run_staged(dev, step) {
            advance_history_wait(&mut h, wait);
        }
    }
    let replacement = h.saved_state(dev).history.outbox.unwrap().meta.key;
    assert!(replacement > first);
    plant_append(&mut h, &first, &first_body);
    h.ping(dev);
    h.advance(1_200);
    let mut exact_reads = 0usize;
    let mut appended = Vec::new();
    for _ in 0..64 {
        let step = h.poll_step(dev);
        match &step {
            Step::Io(Io::Remote(RemoteOp::Get { key }))
                if key.as_str() == replacement.wire_key() =>
            {
                exact_reads += 1;
            }
            Step::Io(Io::Remote(RemoteOp::HistoryAppend { key, .. })) => {
                appended.push(key.clone());
            }
            _ => {}
        }
        if let Some(wait) = h.run_staged(dev, step) {
            if h.devices[dev].engine.history_confirmed_oid(INTERVAL) == Some(OID) {
                break;
            }
            advance_history_wait(&mut h, wait);
        }
    }
    assert_eq!(exact_reads, 0, "unsent replacement skipped 404 exact GET");
    assert_published_once_at(&h, dev, &appended, &first);
}

#[test]
fn a7_c6_a_late_append_after_m7s_drop_and_a_crash_is_published_once() {
    let (mut h, dev) = multipart_session();
    let (first, body) = dropped_after_a_lost_append(&mut h, dev);
    staged_again(&mut h, dev, &first, &body);
    plant_append(&mut h, &first, &body);
    refused_at_the_moved_tip(&mut h, dev, &first);
    let appended = publish_through(&mut h, dev, None);
    assert_published_once_at(&h, dev, &appended, &first);
}

#[test]
fn a7_c6_a_late_append_listed_before_the_restage_is_published_once() {
    let (mut h, dev) = multipart_session();
    let (first, body) = dropped_after_a_lost_append(&mut h, dev);
    let _version = plant_append(&mut h, &first, &body);
    h.ping(dev);
    h.advance(1_200);
    for _ in 0..32 {
        let wait = h.drive(dev);
        if h.devices[dev].engine.can_stage_history(h.at())
            && h.devices[dev]
                .engine
                .state
                .history
                .rows
                .contains_key(&first)
        {
            break;
        }
        advance_history_wait(&mut h, wait);
    }
    let now = h.at();
    assert!(
        h.devices[dev]
            .engine
            .history_tip_matches_oid(now, INTERVAL, OID),
        "authenticated own tip matches the queued OID's pub_id"
    );
    let gets_before = h.counts[dev].gets;
    let (row, size) = h.devices[dev]
        .engine
        .history_archive_row("notes/archive.md", &crate::model::IdentOf::Out, &big())
        .unwrap();
    let blob = row.blob.clone();
    assert!(
        h.devices[dev]
            .engine
            .stage_history(
                now,
                HistoryCheckpoint {
                    oid: OID,
                    time: 2,
                    reason: "manual",
                    title: None,
                    after_gap: false,
                    restart: false,
                    trial: true,
                    cut: HistoryCut {
                        archive: [("notes/archive.md".to_owned(), row)].into(),
                        witnesses: Default::default(),
                        coverage: Coverage {
                            file_max: 5_000_000,
                            omitted: Default::default(),
                            unknown: Default::default(),
                        },
                    },
                    blob_sizes: &[(blob, size)],
                },
            )
            .unwrap()
    );
    assert!(h.devices[dev].engine.state.history.outbox.is_none());
    h.drive(dev);
    let appended = publish_through(&mut h, dev, None);
    assert_eq!(h.counts[dev].gets, gets_before, "no extra exact GET needed");
    assert_published_once_at(&h, dev, &appended, &first);
}

fn dropped_before_the_free_resend(
    h: &mut Harness,
    dev: usize,
    restart_after_send: bool,
) -> (HistoryKey, Sealed) {
    let blob = fresh_multipart_proof(h, dev);
    stage_with_blob(h, dev, &big());
    let op = append(h, dev);
    let RemoteOp::HistoryAppend {
        key: first, body, ..
    } = op.clone()
    else {
        unreachable!()
    };
    governed_fault(h, dev, &op, Fault::Lost);
    if restart_after_send {
        h.drive(dev);
        h.crash(dev);
        h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    }
    let read = next_exact_read(h, dev);
    governed_fault(h, dev, &read, Fault::NotFound);
    let floors = h.devices[dev].engine.state.history.floors.clone();
    let now = h.at().as_u64();
    h.advance(blob_proof::PROOF_MAX_AGE_MS.saturating_sub(now));
    let mut read = None;
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op)) = &step
            && (matches!(op, RemoteOp::HistoryAppend { .. })
                || matches!(op, RemoteOp::Get { key } | RemoteOp::HistoryBlobCreate { key, .. } if *key == blob))
        {
            read = Some(op.clone());
            break;
        }
        if let Some(wait) = h.run_staged(dev, step) {
            advance_history_wait(h, wait);
        }
    }
    let read = read.expect("a History dependency operation");
    assert!(
        matches!(read, RemoteOp::Get { .. }),
        "the aged blob is read before the resend: {read:?}"
    );
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.state.history.floors, floors, "no floor rose");
    assert!(
        matches!(engine.history_write.exact, ExactAppend::Ready),
        "the free retry made K ready to go again"
    );
    assert_eq!(engine.history_intent().unwrap().meta.key, first);
    governed_fault(h, dev, &read, Fault::NotFound);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    assert!(engine.history_blob_needed(now).is_some());
    assert!(!engine.supply_history_blob(now, OID, &blob, &big()));
    assert!(engine.state.history.outbox.is_none(), "the intent goes");
    h.drive(dev);
    let saved = h.saved_state(dev);
    assert!(saved.history.outbox.is_none(), "the drop is saved");
    assert_eq!(
        saved.history.staged_counter,
        first.counter(),
        "K's counter is retained as the high-water"
    );
    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    h.drive(dev);
    (first, body)
}

#[test]
fn a7_fix1_a_late_append_after_the_free_retry_and_m7s_drop_is_published_once() {
    for restart_after_send in [false, true] {
        let (mut h, dev) = multipart_session();
        let (first, body) = dropped_before_the_free_resend(&mut h, dev, restart_after_send);
        staged_again(&mut h, dev, &first, &body);
        plant_append(&mut h, &first, &body);
        refused_at_the_moved_tip(&mut h, dev, &first);
        let appended = publish_through(&mut h, dev, None);
        assert_published_once_at(&h, dev, &appended, &first);
    }
}

#[test]
fn a7_fix1_a_late_append_listed_before_the_staging_is_published_once() {
    for restart_after_send in [false, true] {
        let (mut h, dev) = multipart_session();
        let (first, body) = dropped_before_the_free_resend(&mut h, dev, restart_after_send);
        let _version = plant_append(&mut h, &first, &body);
        h.ping(dev);
        h.advance(1_200);
        for _ in 0..32 {
            let wait = h.drive(dev);
            if h.devices[dev].engine.can_stage_history(h.at())
                && h.devices[dev]
                    .engine
                    .state
                    .history
                    .rows
                    .contains_key(&first)
            {
                break;
            }
            advance_history_wait(&mut h, wait);
        }
        let now = h.at();
        assert!(
            h.devices[dev]
                .engine
                .confirm_landed_history_oid(now, INTERVAL, OID)
        );
        h.drive(dev);
        let appended = publish_through(&mut h, dev, None);
        assert_published_once_at(&h, dev, &appended, &first);
    }
}

#[test]
fn pub_id_tip_repair_uses_distinct_id_and_dedupes_across_ten_restages() {
    let (mut h, dev) = session();
    let (base, _) = established_tip(&mut h, dev);
    let base_pub_id = h.devices[dev]
        .engine
        .history_write
        .previous
        .as_ref()
        .unwrap()
        .1
        .meta()
        .pub_id
        .expect("original head carries pub_id");

    h.remote.plant_history(
        &Key::parse_remote(&base.wire_key()).unwrap(),
        b"unreadable".to_vec(),
    );
    h.ping(dev);
    h.advance(2_000);
    h.drive(dev);
    assert_eq!(
        h.devices[dev].engine.history_repair_oid(INTERVAL),
        Some(OID)
    );
    stage(&mut h, dev);
    let repair_op = append(&mut h, dev);
    let RemoteOp::HistoryAppend {
        key: first_repair,
        body: repair_body,
        ..
    } = repair_op.clone()
    else {
        unreachable!()
    };
    let repair_pub_id = crate::hist::Manifest::open(
        &h.devices[dev].engine.keys,
        &first_repair,
        repair_body.bytes(),
    )
    .unwrap()
    .meta()
    .pub_id
    .expect("repair carries pub_id");
    assert_ne!(
        repair_pub_id, base_pub_id,
        "repair derives a fresh pub_id distinct from the damaged head"
    );
    governed_fault(&mut h, dev, &repair_op, Fault::Lost);

    let mut prev_key = first_repair.clone();
    for round in 1..=9u64 {
        if round % 2 == 0 {
            h.crash(dev);
            h.devices[dev].engine.set_history_interval(Some(INTERVAL));
        }
        raise_floor(&mut h, dev, round);
        let op = next_append_with_backoff(&mut h, dev);
        let RemoteOp::HistoryAppend { key, body, .. } = &op else {
            unreachable!()
        };
        assert!(key > &prev_key);
        let opened =
            crate::hist::Manifest::open(&h.devices[dev].engine.keys, key, body.bytes()).unwrap();
        assert_eq!(opened.meta().pub_id, Some(repair_pub_id));
        governed_fault(&mut h, dev, &op, Fault::Lost);
        prev_key = key.clone();
    }

    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    raise_floor(&mut h, dev, 10);
    let final_op = next_append_with_backoff(&mut h, dev);
    plant_append(&mut h, &first_repair, &repair_body);
    governed_fault(&mut h, dev, &final_op, Fault::StaleTip);
    let mut appended = Vec::new();
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::HistoryAppend { key, .. })) = &step {
            appended.push(key.clone());
        }
        if let Some(Step::Wait(Some(at))) = h.run_staged(dev, step) {
            if h.saved_state(dev)
                .history
                .published
                .as_ref()
                .is_some_and(|p| p.count == 2)
            {
                break;
            }
            let now = h.at();
            h.advance(
                at.as_u64()
                    .saturating_sub(now.as_u64())
                    .clamp(1, crate::gov::BACKOFF_MAX_MS),
            );
        }
    }
    assert!(appended.is_empty(), "nothing appended again: {appended:?}");
    let saved = h.saved_state(dev);
    assert!(saved.history.outbox.is_none());
    assert_eq!(saved.history.published.unwrap().count, 2);
    assert_eq!(
        saved.history.heads[first_repair.device()].evidence.key,
        first_repair
    );
}

#[test]
fn b7_malformed_staged_counter_pub_id_and_legacy_superseded_fields_never_corrupt_state() {
    let bad_counters = [
        serde_json::json!(-1),
        serde_json::json!("not-a-number"),
        serde_json::json!(crate::hist::MAX_COUNTER),
        serde_json::json!(crate::hist::MAX_COUNTER + 1),
        serde_json::json!({"later": 1}),
    ];
    for shape in bad_counters {
        let (mut h, dev) = multipart_session();
        let _ = dropped_after_a_lost_append(&mut h, dev);
        let mut image: serde_json::Value = serde_json::from_slice(&h.saved[dev].0).unwrap();
        image["historyRead"]["stagedCounter"] = shape.clone();
        image["historyRead"]["supersededAppends"] = serde_json::json!({"legacy": [1, 2, 3]});
        let bytes = image.to_string().into_bytes();
        let state = SyncState::parse(&bytes).unwrap_or_else(|_| panic!("{shape}: not corrupt"));
        assert_eq!(state.history.staged_counter, 0, "{shape}: reads as 0");
    }

    let bad_pub_ids = [
        serde_json::json!(123),
        serde_json::json!("not-base64!"),
        serde_json::json!("AAAA"),
        serde_json::json!(["later"]),
    ];
    for shape in bad_pub_ids {
        let (mut h, dev) = session();
        stage(&mut h, dev);
        let mut image: serde_json::Value = serde_json::from_slice(&h.saved[dev].0).unwrap();
        image["historyRead"]["outbox"]["meta"]["pub_id"] = shape.clone();
        image["historyRead"]["outbox"]["superseded"] = serde_json::json!("legacy");
        let bytes = image.to_string().into_bytes();
        let state = SyncState::parse(&bytes).unwrap_or_else(|_| panic!("{shape}: not corrupt"));
        assert_eq!(
            state.history.outbox.as_ref().unwrap().meta.pub_id,
            None,
            "{shape}: reads as absent"
        );
        h.saved[dev].0 = bytes;
        h.crash(dev);
        h.devices[dev].engine.set_history_interval(Some(INTERVAL));
        let appended = publish_through(&mut h, dev, None);
        assert_eq!(appended.len(), 1, "{shape}: publishes cleanly");
        assert_eq!(h.saved_state(dev).history.published.unwrap().count, 1);
    }
}

#[test]
fn acknowledge_rejects_wrong_oid_and_stale_confirmation_count() {
    let (mut h, dev) = multipart_session();
    let other_oid = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    let (first_key, first_body) = dropped_after_a_lost_append(&mut h, dev);
    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    let _ = plant_append(&mut h, &first_key, &first_body);
    let _ = h.drive(dev);
    assert!(
        h.devices[dev]
            .engine
            .history_tip_matches_oid(h.at(), INTERVAL, OID),
        "landed own tip matches its own OID at slot 0"
    );
    assert!(
        !h.devices[dev]
            .engine
            .history_tip_matches_oid(h.at(), INTERVAL, other_oid),
        "different OID must not match"
    );
    let now = h.at();
    assert!(
        !h.devices[dev]
            .engine
            .confirm_landed_history_oid(now, INTERVAL, other_oid),
        "different OID must not be confirmed"
    );
    assert!(h.devices[dev].engine.state.history.published.is_none());

    assert!(
        h.devices[dev]
            .engine
            .confirm_landed_history_oid(now, INTERVAL, OID)
    );
    let _ = h.drive(dev);
    assert_eq!(h.saved_state(dev).history.published.unwrap().count, 1);

    let now = h.at();
    assert!(
        !h.devices[dev]
            .engine
            .history_tip_matches_oid(now, INTERVAL, OID),
        "stale confirmation count must not match again"
    );
    assert!(
        !h.devices[dev]
            .engine
            .confirm_landed_history_oid(now, INTERVAL, OID),
        "stale confirmation count must not confirm again"
    );
    assert_eq!(h.saved_state(dev).history.published.unwrap().count, 1);
}
