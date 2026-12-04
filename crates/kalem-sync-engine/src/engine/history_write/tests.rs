use super::*;
use crate::engine::harness::{Harness, scene};
use crate::hist::Coverage;
use crate::hosted::HistoryReserveResource;
use crate::remote::{RemoteExec, RemoteResult, mem::MemRemote};

const OID: &str = "0123456789abcdef0123456789abcdef01234567";
const INTERVAL: u64 = 29;

fn session() -> (Harness, usize) {
    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let dev = h.add_device(false);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    h.drive(dev);
    (h, dev)
}

fn stage(h: &mut Harness, dev: usize) {
    stage_checkpoint(h, dev, false);
}

fn stage_checkpoint(h: &mut Harness, dev: usize, after_gap: bool) {
    stage_on_plan(h, dev, after_gap, true);
}

fn stage_on_plan(h: &mut Harness, dev: usize, after_gap: bool, trial: bool) {
    stage_oid_on_plan(h, dev, OID, after_gap, trial);
}

fn stage_oid_on_plan(h: &mut Harness, dev: usize, oid: &str, after_gap: bool, trial: bool) {
    let now = h.at();
    let checkpoint = HistoryCheckpoint {
        oid,
        time: 2,
        reason: "manual",
        title: None,
        after_gap,
        restart: false,
        trial,
        cut: HistoryCut {
            archive: Default::default(),
            witnesses: Default::default(),
            coverage: Coverage {
                file_max: 5_000_000,
                omitted: Default::default(),
                unknown: Default::default(),
            },
        },
        blob_sizes: &[],
    };
    assert!(
        h.devices[dev]
            .engine
            .stage_history(now, checkpoint)
            .unwrap()
    );
    let step = h.poll_step(dev);
    let Step::Persist { state, .. } = &step else {
        panic!("the first effect must save the owed checkpoint");
    };
    assert_eq!(
        SyncState::parse(state).unwrap().history.outbox.unwrap().oid,
        oid
    );
    h.run_staged(dev, step);
}

fn advance_history_wait(h: &mut Harness, step: Step) {
    let Step::Wait(Some(at)) = step else {
        panic!("unexpected History terminal: {step:?}");
    };
    let now = h.at();
    assert!(
        at.as_u64() <= now.as_u64() + 60_000,
        "History parked: {step:?}"
    );
    h.advance(at.as_u64().saturating_sub(now.as_u64()));
}

fn append(h: &mut Harness, dev: usize) -> RemoteOp {
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op @ RemoteOp::HistoryAppend { .. })) = step {
            return op;
        }
        if let Some(wait) = h.run_staged(dev, step) {
            advance_history_wait(h, wait);
        }
    }
    panic!(
        "no History append: {:?}",
        h.devices[dev].engine.history_publish_hold(h.at())
    );
}

fn drive_to_publication(h: &mut Harness, dev: usize) {
    for _ in 0..8 {
        let wait = h.drive(dev);
        if h.saved_state(dev).history.outbox.is_none() {
            return;
        }
        advance_history_wait(h, wait);
    }
    panic!("the publication did not reach a durable decision");
}

#[test]
fn c3_history_write_clock_and_consent_refuse_new_handoffs() {
    let (mut h, dev) = session();
    h.devices[dev].engine.state.lamport = crate::strict::INT_MAX - 892;
    stage(&mut h, dev);
    let op = append(&mut h, dev);
    assert!(matches!(&op, RemoteOp::HistoryAppend { key, .. } if key.counter() == 1));
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    assert!(engine.history_handoff(now, &h.gov, Some(INTERVAL), &op));
    assert!(!engine.history_handoff(now, &h.gov, Some(INTERVAL + 1), &op));

    engine.state.lamport = crate::strict::INT_MAX;
    assert!(!engine.history_handoff(now, &h.gov, Some(INTERVAL), &op));
    assert!(!matches!(
        h.poll_step(dev),
        Step::Io(Io::Remote(RemoteOp::HistoryAppend { .. }))
    ));
    let engine = &mut h.devices[dev].engine;
    assert_eq!(engine.history_pending_oid(), Some(OID));
    assert_eq!(
        engine.status(&h.gov).write_stop,
        Some(WriteStop::ClockExhausted)
    );
}

#[test]
fn c3_history_write_grant_close_invalidates_outstanding_and_late_reply() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let op = append(&mut h, dev);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let epoch = engine.proof_epoch.clone();
    engine.set_history_interval(None);
    assert!(!engine.history_handoff(now, &h.gov, Some(INTERVAL), &op));
    assert!(!engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            epoch,
            charged: 0,
            result: Ok(Reply::Stored {
                receipt: None,
                version: Some(Version::new("late".into()))
            }),
            budget_key: None,
        }
    ));
    engine.set_history_interval(Some(INTERVAL + 1));
    assert_eq!(
        engine.history_publish_hold(now),
        Some(HistoryPublishHold::ClosedInterval)
    );
    assert!(engine.state.history.outbox.is_some());
    assert!(engine.state.history.heads.is_empty());
    h.drive(dev);
}

#[test]
fn c3_history_write_reserve_yields_to_live_blobs_and_floor_reads() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let op = append(&mut h, dev);
    let now = h.at();
    let response = Err(Fault::HistoryReserve {
        resource: HistoryReserveResource::Bytes,
        wait: Some(240_000),
    });
    h.gov.report_remote(now, &op, &response, &mut || 0);
    let engine = &mut h.devices[dev].engine;
    assert!(engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            result: response,
            charged: 0,
            epoch: engine.proof_epoch.clone(),
            budget_key: None,
        }
    ));
    assert_eq!(
        engine.history_publish_hold(now),
        Some(HistoryPublishHold::Reserve)
    );
    assert_eq!(engine.history_pending_oid(), Some(OID));

    let lists = h.counts[dev].lists;
    h.ping(dev);
    h.write(
        dev,
        "manuscript/a.md",
        scene("s1scene1", "foreground"),
        Origin::Kalem,
    );
    h.advance(15_000);
    h.devices[dev].engine.cfg.blob_threshold = 1;
    h.drive(dev);
    assert!(
        h.counts[dev].lists > lists,
        "a fresh floor read stays eligible"
    );
    assert!(
        h.put_keys[dev]
            .iter()
            .any(|key| key.as_str().starts_with("b/"))
    );
    assert!(h.put_keys[dev].iter().any(Key::is_file));
    assert_eq!(h.saved_state(dev).history.outbox.unwrap().oid, OID);
}

#[test]
fn history_counter_uses_only_own_high_waters_from_this_vault() {
    let own = DeviceId::parse("abcdefgh").unwrap();
    let record = HistoryKey::new(own.clone(), 7).unwrap();
    let listed = HistoryKey::new(own.clone(), 9).unwrap();
    let staged = HistoryKey::new(own.clone(), 11).unwrap();
    let last = HistoryKey::new(own.clone(), 9_999_999_999_999).unwrap();
    let other = HistoryKey::parse("h/bcdefghi/9999999999999").unwrap();

    for (record, listed, staged, expected) in [
        (None, None, None, Some(1)),
        (Some(&record), Some(&record), None, Some(8)),
        (None, Some(&listed), None, Some(10)),
        (Some(&record), Some(&listed), Some(&staged), Some(12)),
        (Some(&other), Some(&other), Some(&other), Some(1)),
        (None, Some(&last), None, None),
    ] {
        let allocated = next_history_key(&own, record, listed, staged);
        assert_eq!(allocated.as_ref().map(HistoryKey::counter), expected);
        assert!(allocated.is_none_or(|key| key.device() == &own));
    }
}

#[test]
fn c3_history_write_raised_floor_blocks_already_planned_append() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let op = append(&mut h, dev);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let key = Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let stamp = Stamp {
        counter: 1,
        device: engine.state.device.clone(),
    };
    engine.state.lease = 2;
    engine.observe_live(&key, &stamp, true);
    assert!(!engine.history_handoff(now, &h.gov, Some(INTERVAL), &op));
    engine.defer_history_handoff();
    let RemoteOp::HistoryAppend { key: planned, .. } = op else {
        unreachable!()
    };
    let appended = publish_through(&mut h, dev, None);
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None);
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID));
    assert_eq!(appended.len(), 1);
    assert!(appended[0] > planned, "the planned key was never sent");
    assert_eq!(engine.state.history.floors.get(&[0; 16]), Some(&stamp));
    let head = &h.saved_state(dev).history.heads[&engine.state.device];
    assert_eq!(head.evidence.key, appended[0]);
}

#[test]
fn c3_history_write_confirmation_saves_row_head_and_oid_together() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let op = append(&mut h, dev);
    let RemoteOp::HistoryAppend {
        key, body, epoch, ..
    } = op
    else {
        unreachable!()
    };
    let version = Version::new("committed".into());
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    assert!(engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch,
            result: Ok(Reply::Stored {
                receipt: None,
                version: Some(version.clone())
            }),
            budget_key: None,
        }
    ));
    assert_eq!(engine.history_confirmed_oid(INTERVAL), None);
    assert!(h.saved_state(dev).history.outbox.is_some());
    let step = h.poll_step(dev);
    let Step::Persist { state, .. } = &step else {
        panic!("confirmation has to save");
    };
    let confirmed = SyncState::parse(state).unwrap();
    let row = &confirmed.history.rows[&key];
    assert_eq!(row.version, version);
    assert_eq!(row.hash, *body.sha256());
    assert_eq!(confirmed.history.heads[key.device()].version, version);
    assert_eq!(confirmed.history.published.as_ref().unwrap().oid, OID);
    assert!(confirmed.history.outbox.is_none());
    h.run_staged(dev, step);
    assert_eq!(
        h.devices[dev].engine.history_confirmed_oid(INTERVAL),
        Some(OID)
    );
}

fn append_reply(h: &mut Harness, dev: usize, result: Result<Reply, Fault>) {
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    assert!(engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            epoch: engine.proof_epoch.clone(),
            charged: 0,
            result,
            budget_key: None,
        },
    ));
}

fn plant_append(h: &mut Harness, key: &HistoryKey, body: &Sealed) -> Version {
    h.remote.plant_history(
        &Key::parse_remote(&key.wire_key()).unwrap(),
        body.bytes().to_vec(),
    )
}

fn established_tip(h: &mut Harness, dev: usize) -> (HistoryKey, Sealed) {
    stage(h, dev);
    let RemoteOp::HistoryAppend { key, body, .. } = append(h, dev) else {
        unreachable!()
    };
    let version = plant_append(h, &key, &body);
    append_reply(
        h,
        dev,
        Ok(Reply::Stored {
            receipt: None,
            version: Some(version),
        }),
    );
    h.drive(dev);
    (key, body)
}

#[test]
fn c4_lost_delta_is_adopted_once_after_full_rewrite_and_prune() {
    let (mut h, dev) = session();
    let (base, _) = established_tip(&mut h, dev);
    stage(&mut h, dev);
    let RemoteOp::HistoryAppend { key, parent, .. } = append(&mut h, dev) else {
        unreachable!()
    };
    assert_eq!(parent.unwrap().0, base);
    let engine = &h.devices[dev].engine;
    let intent = engine.history_intent().unwrap();
    let saved = intent.equivalent_full.as_ref().unwrap();
    let mut meta = intent.meta.clone();
    meta.full = true;
    meta.deflate = saved.deflate;
    let body = crate::hist::seal_saved_payload(&engine.keys, &meta, &saved.deflated, None).unwrap();
    let version = plant_append(&mut h, &key, &body);
    assert!(
        h.remote
            .server_delete(&Key::parse_remote(&base.wire_key()).unwrap())
    );
    append_reply(&mut h, dev, Err(Fault::Lost));

    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    for _ in 0..8 {
        let wait = h.drive(dev);
        if h.saved_state(dev).history.outbox.is_none() {
            break;
        }
        advance_history_wait(&mut h, wait);
    }
    let saved = h.saved_state(dev);
    assert!(saved.history.outbox.is_none());
    assert_eq!(saved.history.heads[key.device()].version, version);
    assert_eq!(saved.history.published.unwrap().count, 2);
    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    h.drive(dev);
    assert_eq!(h.saved_state(dev).history.published.unwrap().count, 2);
}

#[test]
fn c4_stale_parent_reuses_the_transaction_and_ancestry() {
    let (mut h, dev) = session();
    let (base, body) = established_tip(&mut h, dev);
    stage(&mut h, dev);
    let RemoteOp::HistoryAppend { key, parent, .. } = append(&mut h, dev) else {
        unreachable!()
    };
    assert!(parent.is_some());
    let tx = h.devices[dev].engine.history_intent().unwrap().meta.tx_id;
    let rewritten = plant_append(&mut h, &base, &body);
    append_reply(&mut h, dev, Err(Fault::StaleParent));

    let RemoteOp::HistoryAppend {
        key: retry,
        parent,
        tip,
        ..
    } = append(&mut h, dev)
    else {
        unreachable!()
    };
    assert_eq!(retry, key);
    assert!(parent.is_none());
    assert_eq!(tip, Some((base.clone(), rewritten)));
    let saved = h.saved_state(dev).history.outbox.unwrap();
    assert!(saved.meta.full);
    assert_eq!(saved.meta.tx_id, tx);
    assert_eq!(saved.meta.parent, Some(base.counter()));
}

#[test]
fn c4_competing_tip_does_not_credit_the_staged_checkpoint() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let RemoteOp::HistoryAppend { key, .. } = append(&mut h, dev) else {
        unreachable!()
    };
    let engine = &h.devices[dev].engine;
    let intent = engine.history_intent().unwrap();
    let mut meta = intent.meta.clone();
    meta.tx_id[0] ^= 1;
    let competing =
        crate::hist::seal_saved_payload(&engine.keys, &meta, &intent.deflated, None).unwrap();
    let version = plant_append(&mut h, &key, &competing);
    append_reply(&mut h, dev, Err(Fault::StaleTip));

    let RemoteOp::HistoryAppend {
        key: retry,
        parent,
        tip,
        ..
    } = append(&mut h, dev)
    else {
        unreachable!()
    };
    assert!(retry.counter() > key.counter());
    assert!(parent.is_none());
    assert_eq!(tip, Some((key, version)));
    let saved = h.saved_state(dev);
    assert!(saved.history.published.is_none());
    assert_eq!(saved.history.outbox.unwrap().oid, OID);
}

#[test]
fn c4_same_transaction_with_different_contents_stops_the_lineage() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let RemoteOp::HistoryAppend { key, .. } = append(&mut h, dev) else {
        unreachable!()
    };
    let engine = &h.devices[dev].engine;
    let intent = engine.history_intent().unwrap();
    let mut meta = intent.meta.clone();
    meta.time += 1;
    let contradictory =
        crate::hist::seal_saved_payload(&engine.keys, &meta, &intent.deflated, None).unwrap();
    plant_append(&mut h, &key, &contradictory);
    append_reply(&mut h, dev, Err(Fault::Lost));
    for _ in 0..8 {
        let wait = h.drive(dev);
        if h.devices[dev].engine.history_publish_hold(h.at()) == Some(HistoryPublishHold::Conflict)
        {
            break;
        }
        advance_history_wait(&mut h, wait);
    }
    let engine = &h.devices[dev].engine;
    assert_eq!(
        engine.history_publish_hold(h.at()),
        Some(HistoryPublishHold::Conflict)
    );
    assert_eq!(engine.history_pending_oid(), Some(OID));
    assert!(h.saved_state(dev).history.published.is_none());
}

#[test]
fn c4_exact_absence_never_confirms_and_cas_retries_stop() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    for _ in 0..4 {
        assert!(
            matches!(append(&mut h, dev), RemoteOp::HistoryAppend { key, .. } if key.counter() == 1)
        );
        append_reply(&mut h, dev, Err(Fault::StaleTip));
    }
    h.drive(dev);
    let engine = &h.devices[dev].engine;
    assert_eq!(
        engine.history_publish_hold(h.at()),
        Some(HistoryPublishHold::Conflict)
    );
    assert_eq!(engine.history_pending_oid(), Some(OID));
    assert!(h.saved_state(dev).history.published.is_none());
}

#[test]
fn a8_c2_a_refused_cas_stays_refused_through_an_inconsistent_exact_read() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    for round in 0..4 {
        let op = append(&mut h, dev);
        let RemoteOp::HistoryAppend { key, .. } = &op else {
            unreachable!()
        };
        assert_eq!(key.counter(), 1, "round {round}: the same append");
        let key = key.clone();
        append_reply(&mut h, dev, Err(Fault::StaleTip));
        assert_eq!(
            h.devices[dev].engine.history_publish_hold(h.at()),
            None,
            "round {round}: a refusal with retries left holds nothing"
        );
        let read = next_exact_read(&mut h, dev);
        assert!(matches!(&read, RemoteOp::Get { key: wire } if wire.as_str() == key.wire_key()));
        h.devices[dev].engine.state.history.rows.insert(
            key.clone(),
            crate::state::HistoryRow {
                version: Version::new("listed".into()),
                size: 1,
                hash: [0; 32],
            },
        );
        append_reply(&mut h, dev, Err(Fault::NotFound));
        h.devices[dev].engine.state.history.rows.remove(&key);
        assert_eq!(
            h.devices[dev].engine.history_write.cas_retries, round,
            "round {round}: the inconsistent read spends nothing"
        );
        if round == 3 {
            break;
        }
    }
    h.drive(dev);
    let engine = &h.devices[dev].engine;
    assert_eq!(
        engine.history_publish_hold(h.at()),
        Some(HistoryPublishHold::Conflict),
        "a refusal after the three retries holds"
    );
    assert_eq!(
        engine.history_write.cas_retries, 3,
        "the three CAS retries are spent"
    );
    assert_eq!(engine.history_pending_oid(), Some(OID));
    assert!(h.saved_state(dev).history.published.is_none());
}

fn stage_with_blob(h: &mut Harness, dev: usize, bytes: &[u8]) -> Key {
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let path = "notes/archive.md";
    let (row, size) = engine
        .history_archive_row(path, &crate::model::IdentOf::Out, bytes)
        .unwrap();
    let key = row.blob.clone();
    assert!(
        engine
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
                        archive: [(path.to_owned(), row)].into(),
                        witnesses: Default::default(),
                        coverage: Coverage {
                            file_max: 5_000_000,
                            omitted: Default::default(),
                            unknown: Default::default(),
                        },
                    },
                    blob_sizes: &[(key.clone(), size)],
                }
            )
            .unwrap()
    );
    let persist = h.poll_step(dev);
    assert!(matches!(persist, Step::Persist { .. }));
    h.run_staged(dev, persist);
    key
}

fn next_blob_op(h: &mut Harness, dev: usize, blob: &Key) -> RemoteOp {
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(
            op @ (RemoteOp::Get { key } | RemoteOp::HistoryBlobCreate { key, .. }),
        )) = &step
            && key == blob
        {
            return op.clone();
        }
        if let Some(wait) = h.run_staged(dev, step) {
            advance_history_wait(h, wait);
        }
    }
    panic!("no History dependency operation");
}

#[test]
fn c4_history_checks_the_original_blob_key_after_a_lost_put() {
    let (mut h, dev) = session();
    let bytes = b"archive dependency";
    let key = stage_with_blob(&mut h, dev, bytes);
    h.drive(dev);
    let now = h.at();
    assert!(
        h.devices[dev]
            .engine
            .supply_history_blob(now, OID, &key, bytes)
    );
    let RemoteOp::HistoryBlobCreate { body, .. } = next_blob_op(&mut h, dev, &key) else {
        panic!("expected the first History blob create")
    };
    append_reply(&mut h, dev, Err(Fault::Lost));

    assert!(matches!(
        next_blob_op(&mut h, dev, &key),
        RemoteOp::Get { .. }
    ));
    let version = Version::new("landed".into());
    append_reply(
        &mut h,
        dev,
        Ok(Reply::Object {
            version: version.clone(),
            body: crate::remote::Body::inline(body.bytes().to_vec()),
            parts: 1,
        }),
    );
    assert_eq!(h.devices[dev].engine.proven_at(key.id()), Some(&version));
    let _ = append(&mut h, dev);
}

#[test]
fn c4_history_epoch_the_refused_create_proves_own_bytes_with_no_read() {
    assert_eq!(epoch_reproof(PublicationMutation::Clean, H), Ok(()));
    assert_eq!(
        epoch_reproof(PublicationMutation::RetagOldProof, H),
        Err("CurrentEpochExactKeyReproof")
    );
    assert_eq!(
        epoch_reproof(PublicationMutation::Clean, [9; 32]),
        Err("a plain read")
    );
}

const H: [u8; 32] = [7; 32];

fn epoch_reproof(mutation: PublicationMutation, said: [u8; 32]) -> Result<(), &'static str> {
    let (mut h, dev) = session();
    let bytes = b"archive dependency";
    let key = stage_with_blob(&mut h, dev, bytes);
    let version = Version::new("already-authenticated".into());
    let engine = &mut h.devices[dev].engine;
    engine.plant_blob_proof_hashed(key.id().to_owned(), version.clone(), H);
    engine.publication_mutation = mutation;
    engine.void_epoch_proofs();
    if !engine.no_blob_proven() {
        return Err("CurrentEpochExactKeyReproof");
    }
    h.drive(dev);
    let now = h.at();
    assert!(
        h.devices[dev]
            .engine
            .supply_history_blob(now, OID, &key, bytes)
    );
    let RemoteOp::HistoryBlobCreate { body, .. } = next_blob_op(&mut h, dev, &key) else {
        return Err("a plain read");
    };
    append_reply(
        &mut h,
        dev,
        Ok(Reply::Precondition {
            current: crate::remote::Current::Known(Some(crate::remote::Listed {
                key: key.clone(),
                version: version.clone(),
                size: body.bytes().len() as u64,
                hash: Some(said),
                parts: 1,
            })),
        }),
    );
    if matches!(
        next_blob_op_or_append(&mut h, dev, &key),
        RemoteOp::Get { .. }
    ) {
        return Err("a plain read");
    }
    assert_eq!(h.devices[dev].engine.proven_at(key.id()), Some(&version));
    Ok(())
}

fn next_blob_op_or_append(h: &mut Harness, dev: usize, blob: &Key) -> RemoteOp {
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op)) = &step
            && (matches!(op, RemoteOp::HistoryAppend { .. })
                || matches!(op, RemoteOp::Get { key } | RemoteOp::HistoryBlobCreate { key, .. } if key == blob))
        {
            return op.clone();
        }
        if let Some(wait) = h.run_staged(dev, step) {
            advance_history_wait(h, wait);
        }
    }
    panic!("no History dependency operation or append");
}

#[test]
fn c4_history_thinning_busy_preserves_the_intent_and_rechecks_before_write() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let RemoteOp::HistoryAppend { key, .. } = append(&mut h, dev) else {
        unreachable!()
    };
    let now = h.at();
    let deadline = Millis::from_u64(now.as_u64() + 40_000);
    let engine = &mut h.devices[dev].engine;
    assert!(!engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            result: Err(Fault::ThinningBusy(40_000)),
            charged: 0,
            epoch: engine.proof_epoch.clone(),
            budget_key: None,
        }
    ));
    assert_eq!(h.saved_state(dev).history.outbox.unwrap().meta.key, key);
    h.ping(dev);
    h.advance(2_000);
    let _ = h.drive(dev);
    let reads = h.counts[dev].gets;
    let before = h.at();
    h.advance(deadline.as_u64() - before.as_u64());
    assert!(
        matches!(append(&mut h, dev), RemoteOp::HistoryAppend { key: retry, .. } if retry == key)
    );
    assert!(
        h.counts[dev].gets > reads,
        "rechecks the exact staged key after the pause"
    );
}

fn damaged_tip(h: &mut Harness, dev: usize) -> (HistoryKey, HistoryKey, Version, [u8; 16]) {
    let (base, _) = established_tip(h, dev);
    stage(h, dev);
    let RemoteOp::HistoryAppend {
        key,
        parent: Some(_),
        ..
    } = append(h, dev)
    else {
        panic!("expected an ordinary delta")
    };
    let tx = h.saved_state(dev).history.outbox.unwrap().meta.tx_id;
    let damaged = h.remote.plant_history(
        &Key::parse_remote(&base.wire_key()).unwrap(),
        b"unreadable".to_vec(),
    );
    append_reply(h, dev, Err(Fault::StaleTip));
    (base, key, damaged, tx)
}

#[test]
fn c4_repair_retargets_one_entry_and_confirms_only_via_completed_cut() {
    let (mut h, dev) = session();
    let (base, staged, damaged, tx) = damaged_tip(&mut h, dev);
    let RemoteOp::HistoryAppend {
        key,
        body,
        tip,
        parent,
        ..
    } = append(&mut h, dev)
    else {
        unreachable!()
    };
    assert_eq!(key, staged);
    assert_eq!(tip, Some((base, damaged)));
    assert_eq!(parent, None);
    let entry = h.saved_state(dev).history.outbox.unwrap();
    assert_eq!(entry.meta.tx_id, tx);
    assert_eq!(entry.oid, OID);
    assert!(entry.meta.full);
    assert!(h.devices[dev].engine.status(&h.gov).history_repair);
    let version = plant_append(&mut h, &key, &body);
    append_reply(
        &mut h,
        dev,
        Ok(Reply::Stored {
            receipt: None,
            version: Some(version.clone()),
        }),
    );
    assert!(h.devices[dev].engine.state.history.outbox.is_some());
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    for _ in 0..8 {
        let wait = h.drive(dev);
        if h.saved_state(dev).history.outbox.is_none() {
            break;
        }
        advance_history_wait(&mut h, wait);
    }
    let saved = h.saved_state(dev);
    assert!(saved.history.outbox.is_none());
    assert_eq!(saved.history.published.unwrap().count, 2);
    assert_eq!(saved.history.heads[key.device()].version, version);
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    let durable = h.saved[dev].clone();
    let late = || {
        Ok(Reply::Precondition {
            current: Current::Known(Some(crate::remote::Listed {
                key: Key::parse_remote(&key.wire_key()).unwrap(),
                version: version.clone(),
                size: body.bytes().len() as u64,
                hash: Some(*body.sha256()),
                parts: 1,
            })),
        })
    };
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let response = RemoteResult {
        account_stamp: None,
        epoch: engine.proof_epoch.clone(),
        charged: 0,
        result: late(),
        budget_key: None,
    };
    assert!(!engine.finish_remote(now, response));
    h.drive(dev);
    assert_eq!(h.saved[dev], durable);
    assert_eq!(h.saved_state(dev).history.published.unwrap().count, 2);

    let engine = &mut h.devices[dev].engine;
    engine.state.history.outbox = Some(entry.clone());
    let op = RemoteOp::HistoryAppend {
        key: key.clone(),
        body: body.clone(),
        parent: None,
        tip: entry.tip,
        epoch: engine.proof_epoch.clone(),
    };
    engine.outstanding = Some(Outstanding::HistoryWrite(op));
    append_reply(&mut h, dev, late());
    for _ in 0..8 {
        let wait = h.drive(dev);
        if h.saved_state(dev).history.published.unwrap().count == 3 {
            break;
        }
        advance_history_wait(&mut h, wait);
    }
    assert_eq!(
        h.saved_state(dev).history.published.unwrap().count,
        3,
        "the duplicate-credit control must be detectable"
    );
    assert_ne!(h.saved[dev], durable);
}

#[test]
fn c4_repair_replaces_a_full_after_the_floor_rises() {
    let (mut h, dev) = session();
    let (base, staged, damaged, tx) = damaged_tip(&mut h, dev);
    let engine = &mut h.devices[dev].engine;
    let live_key = Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let stamp = Stamp {
        counter: 5,
        device: engine.state.device.clone(),
    };
    engine.state.lease = 6;
    engine.observe_live(&live_key, &stamp, true);
    let RemoteOp::HistoryAppend {
        key,
        body,
        tip,
        parent,
        ..
    } = append(&mut h, dev)
    else {
        unreachable!()
    };
    assert_eq!(key.counter(), staged.counter() + 1);
    assert_eq!(tip, Some((base, damaged)));
    assert_eq!(parent, None);
    let entry = h.saved_state(dev).history.outbox.unwrap();
    assert_eq!(entry.oid, OID);
    assert_ne!(entry.meta.tx_id, tx);
    let engine = &h.devices[dev].engine;
    let cut = crate::hist::Manifest::open(&engine.keys, &key, body.bytes())
        .unwrap()
        .materialize(None)
        .unwrap();
    assert_eq!(cut.witnesses(), &engine.state.history.floors);
    assert_eq!(cut.witnesses().get(&[0; 16]), Some(&stamp));
}

#[test]
fn c4_closed_interval_outbox_yields_only_after_exact_absence() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let previous = h.saved_state(dev).history.outbox.unwrap();
    let engine = &mut h.devices[dev].engine;
    engine.set_history_interval(None);
    engine.set_history_interval(Some(INTERVAL + 1));
    for _ in 0..8 {
        let wait = h.drive(dev);
        if h.devices[dev].engine.can_stage_history(h.at()) {
            break;
        }
        advance_history_wait(&mut h, wait);
    }
    assert!(h.counts[dev].gets > 0, "resolve the old exact key");
    assert_eq!(h.saved_state(dev).history.outbox.unwrap(), previous);
    stage(&mut h, dev);
    let next = h.saved_state(dev).history.outbox.unwrap();
    assert_eq!(next.interval, INTERVAL + 1);
    assert_eq!(next.meta.key.counter(), previous.meta.key.counter() + 1);
}

#[test]
fn c4_landed_delta_over_damaged_parent_leaves_the_slot_and_hold() {
    let (mut h, dev) = session();
    let (base, _) = established_tip(&mut h, dev);
    stage(&mut h, dev);
    let RemoteOp::HistoryAppend {
        key,
        body,
        parent: Some(_),
        ..
    } = append(&mut h, dev)
    else {
        panic!("expected a delta")
    };
    plant_append(&mut h, &key, &body);
    h.remote.plant_history(
        &Key::parse_remote(&base.wire_key()).unwrap(),
        b"unreadable".to_vec(),
    );
    append_reply(&mut h, dev, Err(Fault::Lost));
    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    h.drive(dev);
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_wait(), Some(HistoryWait::Damaged));
    assert_eq!(engine.history_pending_oid(), Some(OID));
    let saved = h.saved_state(dev);
    assert_eq!(saved.history.outbox.unwrap().meta.key, key);
    assert_eq!(saved.history.published.unwrap().count, 1);
}

#[test]
fn c4_repair_handoff_refuses_a_missing_or_lowered_witness() {
    for old_counter in [0, 4] {
        let (mut h, dev) = session();
        let live_key = Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
        let engine = &mut h.devices[dev].engine;
        let device = engine.state.device.clone();
        engine.state.lease = 8;
        if old_counter > 0 {
            engine.observe_live(
                &live_key,
                &Stamp {
                    counter: old_counter,
                    device: device.clone(),
                },
                true,
            );
            h.drive(dev);
        }
        let (_, staged, _, _) = damaged_tip(&mut h, dev);
        let repair = append(&mut h, dev);
        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        assert!(engine.history_handoff(now, &h.gov, Some(INTERVAL), &repair));
        let raised = Stamp { counter: 7, device };
        engine.observe_live(&live_key, &raised, true);
        assert!(!engine.history_handoff(now, &h.gov, Some(INTERVAL), &repair));
        assert_eq!(engine.history_wait(), Some(HistoryWait::Damaged));
        assert_eq!(
            engine.state.history.outbox.as_ref().unwrap().meta.key,
            staged
        );
        engine.defer_history_handoff();
        let RemoteOp::HistoryAppend { key, body, .. } = append(&mut h, dev) else {
            unreachable!()
        };
        assert!(key > staged);
        let cut = crate::hist::Manifest::open(&h.devices[dev].engine.keys, &key, body.bytes())
            .unwrap()
            .materialize(None)
            .unwrap();
        assert_eq!(cut.witnesses().get(&[0; 16]), Some(&raised));
    }
}

#[test]
fn c4_no_repair_with_only_cold_or_foreign_evidence() {
    for foreign in [false, true] {
        let (mut h, dev) = session();
        let (base, _) = established_tip(&mut h, dev);
        h.remote.plant_history(
            &Key::parse_remote(&base.wire_key()).unwrap(),
            b"unreadable".to_vec(),
        );
        if foreign {
            let mut old_binding = h.saved_state(dev);
            old_binding
                .history
                .heads
                .get_mut(base.device())
                .unwrap()
                .evidence
                .scope = "baaaaaaaaaaaaaaaaaaaaaaaaa".to_owned();
            h.saved[dev].0 = old_binding.to_json().into_bytes();
        } else {
            h.saved[dev].0.clear();
        }
        h.crash_or_fresh(dev);
        h.devices[dev].engine.set_history_interval(Some(INTERVAL));
        h.drive(dev);
        let engine = &h.devices[dev].engine;
        let wait = if foreign {
            HistoryWait::Reading
        } else {
            HistoryWait::Damaged
        };
        assert_eq!(engine.history_wait(), Some(wait));
        assert_eq!(engine.history_authority_held(), foreign);
        assert_eq!(engine.can_stage_history(h.at()), !foreign);
        assert!(!engine.status(&h.gov).history_repair);
        assert!(engine.history_repair_oid(INTERVAL).is_none());
        assert!(engine.state.history.outbox.is_none());
    }
}

#[test]
fn c4_repair_201_with_unreadable_stored_bytes_keeps_the_hold() {
    assert_eq!(repair_read_back(PublicationMutation::Clean), Ok(()));
    assert_eq!(
        repair_read_back(PublicationMutation::CreditBlocked201),
        Err("BlockedOwnHeadRequiresReadBack")
    );
}

fn repair_read_back(mutation: PublicationMutation) -> Result<(), &'static str> {
    let (mut h, dev) = session();
    let (_, staged, _, _) = damaged_tip(&mut h, dev);
    let _ = append(&mut h, dev);
    h.devices[dev].engine.publication_mutation = mutation;
    let version = h.remote.plant_history(
        &Key::parse_remote(&staged.wire_key()).unwrap(),
        b"unreadable".to_vec(),
    );
    append_reply(
        &mut h,
        dev,
        Ok(Reply::Stored {
            receipt: None,
            version: Some(version),
        }),
    );
    if h.devices[dev].engine.history_pending_oid() != Some(OID) {
        return Err("BlockedOwnHeadRequiresReadBack");
    }
    h.drive(dev);
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_wait(), Some(HistoryWait::Damaged));
    assert!(!engine.status(&h.gov).history_repair);
    assert_eq!(h.saved_state(dev).history.outbox.unwrap().meta.key, staged);
    assert_eq!(h.saved_state(dev).history.published.unwrap().count, 1);
    Ok(())
}

#[test]
fn c4_repair_can_republish_last_confirmation_when_the_queue_is_empty() {
    let (mut h, dev) = session();
    let (base, _) = established_tip(&mut h, dev);
    h.remote.plant_history(
        &Key::parse_remote(&base.wire_key()).unwrap(),
        b"unreadable".to_vec(),
    );
    h.ping(dev);
    h.advance(2_000);
    h.drive(dev);
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_wait(), Some(HistoryWait::Damaged));
    assert!(engine.history_pending_oid().is_none());
    assert_eq!(engine.history_repair_oid(INTERVAL), Some(OID));
    assert!(engine.history_repair_oid(INTERVAL + 1).is_none());
    stage(&mut h, dev);
    assert!(h.saved_state(dev).history.outbox.unwrap().meta.full);
    let RemoteOp::HistoryAppend { key, body, .. } = append(&mut h, dev) else {
        unreachable!()
    };
    let version = plant_append(&mut h, &key, &body);
    append_reply(
        &mut h,
        dev,
        Ok(Reply::Stored {
            receipt: None,
            version: Some(version),
        }),
    );
    drive_to_publication(&mut h, dev);
    let published = h.saved_state(dev).history.published.unwrap();
    assert_eq!(published.oid, OID);
    assert_eq!(published.count, 2);
}

#[test]
fn c4_repair_proves_dependencies_and_accepts_witnesses_if_the_archive_is_later_pruned() {
    let (mut h, dev) = session();
    let (base, _) = established_tip(&mut h, dev);
    let content = b"archive dependency needed through repair";
    let blob = stage_with_blob(&mut h, dev, content);
    let damaged = h.remote.plant_history(
        &Key::parse_remote(&base.wire_key()).unwrap(),
        b"unreadable".to_vec(),
    );
    h.ping(dev);
    h.advance(2_000);
    h.drive(dev);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    assert_eq!(engine.history_wait(), Some(HistoryWait::Damaged));
    assert!(engine.supply_history_blob(now, OID, &blob, content));
    let RemoteOp::HistoryBlobCreate { body, .. } = next_blob_op(&mut h, dev, &blob) else {
        panic!("the archive dependency must precede the repair");
    };
    let version = h.remote.plant_history(&blob, body.bytes().to_vec());
    append_reply(
        &mut h,
        dev,
        Ok(Reply::Stored {
            receipt: None,
            version: Some(version),
        }),
    );
    let RemoteOp::HistoryAppend {
        key,
        body,
        tip,
        parent: None,
        ..
    } = append(&mut h, dev)
    else {
        panic!("the repair must be a full");
    };
    assert_eq!(tip, Some((base, damaged)));
    assert!(h.put_keys[dev].is_empty());
    let version = plant_append(&mut h, &key, &body);
    append_reply(
        &mut h,
        dev,
        Ok(Reply::Stored {
            receipt: None,
            version: Some(version),
        }),
    );
    assert!(h.remote.server_delete(&blob));
    drive_to_publication(&mut h, dev);
    let saved = h.saved_state(dev);
    assert!(saved.history.outbox.is_none());
    assert!(!saved.history.heads[key.device()].archive_complete);
    assert_eq!(h.devices[dev].engine.history_wait(), None);
}

#[test]
fn c4_readable_own_tip_sets_the_counter_and_condition_after_retire() {
    let (mut h, dev) = session();
    let (base, _) = established_tip(&mut h, dev);
    let saved = h.saved_state(dev);
    let version = saved.history.heads[base.device()].version.clone();
    h.saved[dev].0.clear();
    h.crash_or_fresh(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    h.drive(dev);
    stage_oid_on_plan(
        &mut h,
        dev,
        "fedcba9876543210fedcba9876543210fedcba98",
        false,
        true,
    );
    let RemoteOp::HistoryAppend { key, tip, .. } = append(&mut h, dev) else {
        unreachable!()
    };
    assert_eq!(key.counter(), base.counter() + 1);
    assert_eq!(tip, Some((base, version)));
}

#[test]
fn c4_repair_cannot_resume_an_intent_from_another_vault() {
    let (mut h, dev) = session();
    damaged_tip(&mut h, dev);
    let mut foreign = h.saved_state(dev);
    let entry = foreign.history.outbox.as_mut().unwrap();
    entry.vault = "baaaaaaaaaaaaaaaaaaaaaaaaa".to_owned();
    let foreign_entry = entry.clone();
    h.saved[dev].0 = foreign.to_json().into_bytes();
    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    h.drive(dev);
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_wait(), Some(HistoryWait::Damaged));
    assert!(engine.history_pending_oid().is_none());
    assert!(!engine.status(&h.gov).history_repair);
    assert!(!engine.can_stage_history(h.at()));
    assert_eq!(h.saved_state(dev).history.outbox.unwrap(), foreign_entry);
}

fn established_delta(h: &mut Harness, dev: usize) -> (HistoryKey, HistoryRef) {
    let (ancestor, _) = established_tip(h, dev);
    stage(h, dev);
    let RemoteOp::HistoryAppend {
        key,
        body,
        parent: Some(_),
        ..
    } = append(h, dev)
    else {
        panic!("the own tip must contain a delta over its ancestor");
    };
    let version = plant_append(h, &key, &body);
    append_reply(
        h,
        dev,
        Ok(Reply::Stored {
            receipt: None,
            version: Some(version.clone()),
        }),
    );
    h.drive(dev);
    (ancestor, (key, version))
}

#[test]
fn c4_repair_reuses_the_saved_full_after_ancestor_damage_and_restart() {
    let (mut h, dev) = session();
    let (ancestor, tip) = established_delta(&mut h, dev);
    stage_checkpoint(&mut h, dev, true);
    let entry = h.saved_state(dev).history.outbox.unwrap();
    h.remote.plant_history(
        &Key::parse_remote(&ancestor.wire_key()).unwrap(),
        b"unreadable".to_vec(),
    );

    h.crash(dev);
    assert_ne!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    let reads = h.counts[dev].gets;
    let RemoteOp::HistoryAppend {
        key,
        tip: sent_tip,
        parent,
        ..
    } = append(&mut h, dev)
    else {
        unreachable!()
    };
    assert!(
        h.counts[dev].gets > reads,
        "this session checks the damaged chain"
    );
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    assert_eq!(sent_tip, Some(tip));
    assert!(parent.is_none());
    assert_eq!(key, entry.meta.key);
    assert_eq!(h.saved_state(dev).history.outbox.unwrap(), entry);
}

#[test]
fn c4_staging_under_ancestor_damage_ignores_a_materialized_previous_tip() {
    let (mut h, dev) = session();
    let (ancestor, tip) = established_delta(&mut h, dev);
    let previous = h.devices[dev].engine.history_write.previous.take().unwrap();
    h.remote.plant_history(
        &Key::parse_remote(&ancestor.wire_key()).unwrap(),
        b"unreadable".to_vec(),
    );
    h.ping(dev);
    h.advance(2_000);
    h.drive(dev);
    let engine = &mut h.devices[dev].engine;
    assert_eq!(engine.history_wait(), Some(HistoryWait::Damaged));
    assert_eq!(previous.0, tip.1);
    assert_eq!(previous.1.meta().key, tip.0);
    engine.history_write.previous = Some(previous);
    stage(&mut h, dev);
    assert!(h.saved_state(dev).history.outbox.unwrap().meta.full);
}

#[test]
fn c4_a_landed_full_is_itself_the_repair_after_restart() {
    let (mut h, dev) = session();
    let (ancestor, _) = established_tip(&mut h, dev);
    stage_checkpoint(&mut h, dev, true);
    let RemoteOp::HistoryAppend {
        key,
        body,
        parent: None,
        ..
    } = append(&mut h, dev)
    else {
        panic!("the staged checkpoint has to be a full");
    };
    let version = plant_append(&mut h, &key, &body);
    h.remote.plant_history(
        &Key::parse_remote(&ancestor.wire_key()).unwrap(),
        b"unreadable".to_vec(),
    );
    append_reply(&mut h, dev, Err(Fault::Lost));
    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    drive_to_publication(&mut h, dev);
    let saved = h.saved_state(dev);
    assert_eq!(saved.history.published.unwrap().count, 2);
    assert_eq!(saved.history.heads[key.device()].version, version);
    assert_eq!(h.devices[dev].engine.history_wait(), None);
}

#[test]
fn status_reports_history_record_bytes_and_inventory_freshness() {
    use crate::engine::status::HistoryInventoryFreshness::{Cached, Complete, None, Unknown};

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let dev = h.add_device(false);
    assert_eq!(
        h.devices[dev]
            .engine
            .status(&h.gov)
            .history_inventory
            .freshness,
        Unknown
    );

    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    h.drive(dev);
    let empty = h.devices[dev].engine.status(&h.gov);
    assert_eq!(empty.history_inventory.freshness, None);
    assert!(!empty.history_inventory.confirmed);

    let (first, first_body) = established_tip(&mut h, dev);
    let (second, second_body) = established_tip(&mut h, dev);
    assert_ne!(first, second);
    let sealed_bytes = (first_body.bytes().len() + second_body.bytes().len()) as u64;
    let inventory = h.devices[dev].engine.status(&h.gov).history_inventory;
    assert_eq!(inventory.freshness, Complete);
    assert_eq!(inventory.bytes, Some(sealed_bytes));
    assert!(inventory.confirmed);

    let now = h.at();
    h.devices[dev].engine.event(now, Event::RemoteMoved);
    let cached = h.devices[dev].engine.status(&h.gov).history_inventory;
    assert_eq!(cached.freshness, Cached);
    assert_eq!(cached.bytes, Some(sealed_bytes));
}

#[test]
fn status_reports_publication_reserve_only_for_its_history_interval() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let _op = append(&mut h, dev);
    let now = h.at();
    let until = Millis::from_u64(now.as_u64() + 90_000);
    let engine = &mut h.devices[dev].engine;
    let epoch = engine.proof_epoch.clone();
    engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            epoch,
            charged: 0,
            result: Err(Fault::HistoryReserve {
                resource: HistoryReserveResource::Writes,
                wait: Some(90_000),
            }),
            budget_key: None,
        },
    );
    let status = engine.status(&h.gov);
    assert!(status.history_publication.enabled);
    assert!(status.history_publication.pending);
    assert!(status.history_publication.first_blocked);
    assert_eq!(
        status.history_publication.reserve.unwrap().resource,
        HistoryReserveResource::Writes
    );
    assert_eq!(
        status.history_publication.reserve.unwrap().until,
        Some(until)
    );
    assert!(status.stopped.is_none());

    engine.set_history_interval(None);
    let status = engine.status(&h.gov);
    assert!(!status.history_publication.enabled);
    assert!(!status.history_publication.pending);
    assert!(status.history_publication.reopen_pending);
    assert!(status.history_publication.reserve.is_none());
}

fn lie_about(key: Key, body: &Sealed, lie: Option<crate::remote::mem::ReceiptLie>) -> Reply {
    use crate::remote::mem::ReceiptLie;
    let mut receipt = crate::remote::WriteReceipt {
        key,
        hash: *body.sha256(),
        size: body.bytes().len() as u64,
        parts: 1,
    };
    match lie {
        Some(ReceiptLie::Key) => {
            let flip = if receipt.key.id().starts_with('a') {
                'b'
            } else {
                'a'
            };
            let text = receipt.key.as_str();
            let other = format!("{}{flip}{}", &text[..2], &text[3..]);
            receipt.key = Key::parse_remote(&other).unwrap();
        }
        Some(ReceiptLie::Hash) => receipt.hash[0] ^= 1,
        Some(ReceiptLie::Size) => receipt.size += 1,
        Some(ReceiptLie::Parts) => receipt.parts += 1,
        Some(ReceiptLie::Version) | None => {}
    }
    Reply::Stored {
        version: Some(Version::new("landed".into())),
        receipt: Some(receipt),
    }
}

const RECEIPT_LIES: [crate::remote::mem::ReceiptLie; 4] = [
    crate::remote::mem::ReceiptLie::Key,
    crate::remote::mem::ReceiptLie::Hash,
    crate::remote::mem::ReceiptLie::Size,
    crate::remote::mem::ReceiptLie::Parts,
];

#[test]
fn b1_a_lying_blob_create_receipt_proves_nothing_and_reads_the_key() {
    for lie in [None].into_iter().chain(RECEIPT_LIES.map(Some)) {
        let (mut h, dev) = session();
        let bytes = b"archive dependency";
        let key = stage_with_blob(&mut h, dev, bytes);
        h.drive(dev);
        let now = h.at();
        assert!(
            h.devices[dev]
                .engine
                .supply_history_blob(now, OID, &key, bytes)
        );
        let RemoteOp::HistoryBlobCreate { body, .. } = next_blob_op(&mut h, dev, &key) else {
            panic!("expected the History blob create")
        };
        append_reply(&mut h, dev, Ok(lie_about(key.clone(), &body, lie)));
        let engine = &h.devices[dev].engine;
        assert_eq!(engine.history_publish_hold(h.at()), None, "{lie:?}");
        if lie.is_none() {
            assert!(engine.proven_at(key.id()).is_some(), "control");
            continue;
        }
        assert!(!engine.proven_at(key.id()).is_some(), "{lie:?}");
        assert!(
            matches!(next_blob_op(&mut h, dev, &key), RemoteOp::Get { .. }),
            "{lie:?}: the key is read, as after a lost reply"
        );
    }
}

#[test]
fn b1_a_lying_append_receipt_rechecks_instead_of_holding() {
    for lie in [None].into_iter().chain(RECEIPT_LIES.map(Some)) {
        let (mut h, dev) = session();
        stage(&mut h, dev);
        let RemoteOp::HistoryAppend { key, body, .. } = append(&mut h, dev) else {
            unreachable!()
        };
        let wire = Key::parse_remote(&key.wire_key()).unwrap();
        append_reply(&mut h, dev, Ok(lie_about(wire, &body, lie)));
        let engine = &h.devices[dev].engine;
        assert_eq!(engine.history_publish_hold(h.at()), None, "{lie:?}");
        if lie.is_none() {
            assert!(
                engine.state.history.heads.contains_key(key.device()),
                "control"
            );
            continue;
        }
        assert!(
            engine.state.history.heads.is_empty(),
            "{lie:?}: nothing confirms"
        );
        assert!(engine.state.history.outbox.is_some(), "{lie:?}");
        assert_eq!(
            engine.history_exact_key(),
            Some(&key),
            "{lie:?}: the key is read back"
        );
    }
}

#[test]
fn b2_history_a_read_that_finds_no_blob_or_other_bytes_drops_the_old_bytes() {
    for found in [false, true] {
        let (mut h, dev) = session();
        let bytes = b"archive dependency";
        let key = stage_with_blob(&mut h, dev, bytes);
        let engine = &mut h.devices[dev].engine;
        engine.plant_blob_proof_hashed(key.id().to_owned(), Version::new("old".into()), H);
        engine.void_epoch_proofs();
        h.drive(dev);
        let now = h.at();
        assert!(
            h.devices[dev]
                .engine
                .supply_history_blob(now, OID, &key, bytes)
        );
        assert!(matches!(
            next_blob_op(&mut h, dev, &key),
            RemoteOp::HistoryBlobCreate { .. }
        ));
        append_reply(&mut h, dev, Err(Fault::Lost));
        assert!(matches!(
            next_blob_op(&mut h, dev, &key),
            RemoteOp::Get { .. }
        ));
        assert!(h.devices[dev].engine.ledger_version(key.id()).is_some());
        let result = if found {
            Ok(Reply::Object {
                version: Version::new("other".into()),
                body: crate::remote::Body::inline(b"not sealed for this vault".to_vec()),
                parts: 1,
            })
        } else {
            Err(Fault::NotFound)
        };
        append_reply(&mut h, dev, result);
        let engine = &h.devices[dev].engine;
        assert_eq!(engine.ledger_version(key.id()), None, "found: {found}");
        assert!(!engine.proven_at(key.id()).is_some(), "found: {found}");
    }
}

#[test]
fn h1_history_an_echo_proves_only_a_create_whose_reply_was_lost() {
    for lost in [false, true] {
        let (mut h, dev) = session();
        let bytes = b"archive dependency";
        let key = stage_with_blob(&mut h, dev, bytes);
        h.drive(dev);
        let now = h.at();
        assert!(
            h.devices[dev]
                .engine
                .supply_history_blob(now, OID, &key, bytes)
        );
        let RemoteOp::HistoryBlobCreate { body, .. } = next_blob_op(&mut h, dev, &key) else {
            panic!("expected the first History blob create")
        };
        if lost {
            append_reply(&mut h, dev, Err(Fault::Lost));
            assert!(matches!(
                next_blob_op(&mut h, dev, &key),
                RemoteOp::Get { .. }
            ));
            append_reply(&mut h, dev, Err(Fault::NotFound));
            let RemoteOp::HistoryBlobCreate { body: again, .. } = next_blob_op(&mut h, dev, &key)
            else {
                panic!("a read that finds nothing leaves the create")
            };
            assert_eq!(again.bytes(), body.bytes(), "the held seal is sent again");
        }
        let version = Version::new("landed".into());
        append_reply(
            &mut h,
            dev,
            Ok(Reply::Precondition {
                current: crate::remote::Current::Known(Some(crate::remote::Listed {
                    key: key.clone(),
                    version: version.clone(),
                    size: body.bytes().len() as u64,
                    hash: Some(*body.sha256()),
                    parts: 1,
                })),
            }),
        );
        let next = next_blob_op_or_append(&mut h, dev, &key);
        if lost {
            assert!(
                matches!(next, RemoteOp::HistoryAppend { .. }),
                "the echo after a lost create proves it with no read"
            );
            assert_eq!(h.devices[dev].engine.proven_at(key.id()), Some(&version));
            continue;
        }
        assert!(
            matches!(next, RemoteOp::Get { .. }),
            "an echo of a first create is read once"
        );
        assert_eq!(h.devices[dev].engine.proven_at(key.id()), None);
        append_reply(
            &mut h,
            dev,
            Ok(Reply::Object {
                version: version.clone(),
                body: crate::remote::Body::inline(body.bytes().to_vec()),
                parts: 1,
            }),
        );
        assert_eq!(h.devices[dev].engine.proven_at(key.id()), Some(&version));
        assert!(matches!(
            next_blob_op_or_append(&mut h, dev, &key),
            RemoteOp::HistoryAppend { .. }
        ));
    }
}

fn multipart_session() -> (Harness, usize) {
    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    h.remote.set_single_put_max(600);
    h.remote.set_part_size(100);
    let dev = h.add_device(false);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    h.drive(dev);
    (h, dev)
}

fn big() -> Vec<u8> {
    let mut state = 0x9e37_79b9_u32;
    (0..700)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()[0]
        })
        .collect()
}

fn aged_multipart_proof(h: &mut Harness, dev: usize) -> (Key, Sealed, u32) {
    let now = h.at().as_u64();
    h.advance(blob_proof::PROOF_MAX_AGE_MS.saturating_sub(now));
    h.drive(dev);
    let engine = &mut h.devices[dev].engine;
    let (row, _) = engine
        .history_archive_row("notes/archive.md", &crate::model::IdentOf::Out, &big())
        .unwrap();
    let sealed = engine.seal_dependency(&row.blob, &big()).unwrap();
    let parts = u32::try_from(sealed.bytes().len().div_ceil(100)).unwrap();
    assert!(sealed.bytes().len() > 600, "the live blob is multipart");
    let hash = object_hash(sealed.bytes(), parts, 100).unwrap();
    engine.plant_blob_proof_hashed(row.blob.id().to_owned(), Version::new("live".into()), hash);
    (row.blob, sealed, parts)
}

#[test]
fn m7_a_multipart_live_blob_at_day_30_stays_in_the_archive_and_is_read_once() {
    let (mut h, dev) = multipart_session();
    let (key, sealed, parts) = aged_multipart_proof(&mut h, dev);
    let (_, size) = h.devices[dev]
        .engine
        .history_archive_row("notes/archive.md", &crate::model::IdentOf::Out, &big())
        .unwrap();
    assert_eq!(size, 0, "an aged own proof states no seal size");
    assert_eq!(stage_with_blob(&mut h, dev, &big()), key);
    assert!(matches!(
        next_blob_op_or_append(&mut h, dev, &key),
        RemoteOp::Get { key: got } if got == key
    ));
    append_reply(
        &mut h,
        dev,
        Ok(Reply::Object {
            version: Version::new("live".into()),
            body: crate::remote::Body::inline(sealed.bytes().to_vec()),
            parts,
        }),
    );
    assert!(matches!(
        next_blob_op_or_append(&mut h, dev, &key),
        RemoteOp::HistoryAppend { .. }
    ));
}

#[test]
fn m7_a_blob_gone_that_cannot_be_created_whole_restages_the_checkpoint() {
    let (mut h, dev) = multipart_session();
    let (key, _, _) = aged_multipart_proof(&mut h, dev);
    stage_with_blob(&mut h, dev, &big());
    assert!(matches!(
        next_blob_op_or_append(&mut h, dev, &key),
        RemoteOp::Get { .. }
    ));
    append_reply(&mut h, dev, Err(Fault::NotFound));
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    assert!(engine.history_blob_needed(now).is_some());
    assert!(!engine.supply_history_blob(now, OID, &key, &big()));
    assert!(engine.state.history.outbox.is_none(), "the intent goes");
    h.drive(dev);
    assert!(
        h.saved_state(dev).history.outbox.is_none(),
        "the drop is saved"
    );
    assert!(h.devices[dev].engine.can_stage_history(h.at()));
    let now = h.at();
    let (_, size) = h.devices[dev]
        .engine
        .history_archive_row("notes/archive.md", &crate::model::IdentOf::Out, &big())
        .unwrap();
    assert!(size > 400, "the row states the seal's size");
    stage_with_blob(&mut h, dev, &big());
    assert!(h.devices[dev].engine.history_blob_needed(now).is_none());
    assert!(matches!(
        next_blob_op_or_append(&mut h, dev, &key),
        RemoteOp::HistoryAppend { .. }
    ));
}

fn publish_through(h: &mut Harness, dev: usize, bytes: Option<&[u8]>) -> Vec<HistoryKey> {
    let mut appended = Vec::new();
    for _ in 0..400 {
        if h.saved_state(dev).history.outbox.is_none() {
            return appended;
        }
        let now = h.at();
        if let Some(bytes) = bytes
            && let Some(dep) = h.devices[dev].engine.history_blob_needed(now)
        {
            let (oid, key) = (dep.oid.to_owned(), dep.key.clone());
            assert!(
                h.devices[dev]
                    .engine
                    .supply_history_blob(now, &oid, &key, bytes)
            );
        }
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::HistoryAppend { key, body, .. })) = &step {
            appended.push(key.clone());
            let version = plant_append(h, key, body);
            append_reply(
                h,
                dev,
                Ok(Reply::Stored {
                    receipt: None,
                    version: Some(version),
                }),
            );
            continue;
        }
        if let Some(Step::Wait(at)) = h.run_staged(dev, step) {
            let now = h.at();
            let gap = at.map_or(60_000, |at| at.as_u64().saturating_sub(now.as_u64()));
            h.advance(gap.clamp(1, 60_000));
        }
    }
    panic!(
        "the version never left the outbox: hold {:?}, {} appends",
        h.devices[dev].engine.history_publish_hold(h.at()),
        appended.len()
    );
}

#[test]
fn history_version_staged_before_its_live_write_lands_still_publishes() {
    let (mut h, dev) = session();
    h.write(
        dev,
        "manuscript/a.md",
        scene("s1scene1", "one"),
        Origin::Kalem,
    );
    h.advance(15_000);
    h.drive(dev);
    stage(&mut h, dev);
    let staged = h.saved_state(dev).history.outbox.unwrap().meta.key;
    h.write(
        dev,
        "manuscript/a.md",
        scene("s1scene1", "two"),
        Origin::Kalem,
    );
    h.advance(15_000);
    let (lists, gets) = (h.counts[dev].lists, h.counts[dev].gets);
    let appended = publish_through(&mut h, dev, None);
    assert_eq!(
        (h.counts[dev].lists - lists, h.counts[dev].gets - gets),
        (0, 0),
        "a never-sent append restages with no read"
    );
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None);
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID));
    assert_eq!(appended.len(), 1, "one append, of the restaged version");
    assert!(appended[0] > staged, "restaged above the uncovered key");
    let floor = engine.state.history.floors.values().next().unwrap().counter;
    assert_eq!(floor, 2, "the live write's own floor");
}

#[test]
fn history_restage_keeps_the_named_snapshot_and_its_text() {
    let (mut h, dev) = session();
    let saved = b"the text the writer saw when they saved";
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let path = "notes/archive.md";
    let (row, size) = engine
        .history_archive_row(path, &crate::model::IdentOf::Out, saved)
        .unwrap();
    let blob = row.blob.clone();
    assert!(
        engine
            .stage_history(
                now,
                HistoryCheckpoint {
                    oid: OID,
                    time: 7,
                    reason: "snapshot",
                    title: Some("Before the cut"),
                    after_gap: false,
                    restart: false,
                    trial: true,
                    cut: HistoryCut {
                        archive: [(path.to_owned(), row)].into(),
                        witnesses: Default::default(),
                        coverage: Coverage {
                            file_max: 5_000_000,
                            omitted: Default::default(),
                            unknown: Default::default(),
                        },
                    },
                    blob_sizes: &[(blob.clone(), size)],
                }
            )
            .unwrap()
    );
    let persist = h.poll_step(dev);
    h.run_staged(dev, persist);
    let staged = h.saved_state(dev).history.outbox.unwrap();
    h.write(dev, path, b"newer live text".to_vec(), Origin::Kalem);
    h.advance(15_000);
    let appended = publish_through(&mut h, dev, Some(saved));
    assert_eq!(appended.len(), 1);
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID));
    let (_, cut) = engine.history_write.previous.as_ref().unwrap();
    assert_eq!(cut.meta().key, appended[0]);
    assert!(cut.meta().key > staged.meta.key);
    assert_eq!(cut.meta().title.as_deref(), Some("Before the cut"));
    assert_eq!(cut.meta().reason, "snapshot");
    assert_eq!(cut.meta().time, 7);
    assert_ne!(cut.meta().tx_id, staged.meta.tx_id);
    assert_eq!(
        cut.archive()[path].blob,
        blob,
        "the saved bytes, not the live ones"
    );
    assert!(cut.covers(&engine.state.history.floors));
}

#[test]
fn history_restage_above_an_existing_tip_keeps_the_chain() {
    let (mut h, dev) = session();
    let (first, _) = established_tip(&mut h, dev);
    h.write(
        dev,
        "manuscript/a.md",
        scene("s1scene1", "one"),
        Origin::Kalem,
    );
    h.advance(15_000);
    h.drive(dev);
    stage(&mut h, dev);
    h.write(
        dev,
        "manuscript/a.md",
        scene("s1scene1", "two"),
        Origin::Kalem,
    );
    h.advance(15_000);
    let appended = publish_through(&mut h, dev, None);
    assert_eq!(appended.len(), 1);
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None);
    let (_, cut) = engine.history_write.previous.as_ref().unwrap();
    assert_eq!(cut.meta().parent, Some(first.counter()));
    assert!(cut.meta().full);
    assert!(appended[0].counter() >= first.counter() + 2);
}

#[test]
fn history_restages_over_rising_floors_spend_no_cas_retry() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let live = Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let mut sent = Vec::new();
    for counter in 1..=4 {
        let RemoteOp::HistoryAppend { key, .. } = append(&mut h, dev) else {
            unreachable!()
        };
        sent.push(key);
        append_reply(&mut h, dev, Err(Fault::Lost));
        let engine = &mut h.devices[dev].engine;
        let stamp = Stamp {
            counter,
            device: engine.state.device.clone(),
        };
        engine.state.lease = counter + 1;
        engine.observe_live(&live, &stamp, true);
    }
    assert!(
        sent.windows(2).all(|pair| pair[1] > pair[0]),
        "every lost round restaged above the last key: {sent:?}"
    );
    let appended = publish_through(&mut h, dev, None);
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None);
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID));
    assert_eq!(appended.len(), 1);
    assert!(appended[0] > sent[3]);
}

#[test]
fn history_a_sent_append_that_landed_is_read_before_any_restage() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let RemoteOp::HistoryAppend { key, body, .. } = append(&mut h, dev) else {
        unreachable!()
    };
    plant_append(&mut h, &key, &body);
    append_reply(&mut h, dev, Err(Fault::Lost));
    let engine = &mut h.devices[dev].engine;
    let stamp = Stamp {
        counter: 1,
        device: engine.state.device.clone(),
    };
    engine.state.lease = 2;
    engine.observe_live(
        &Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap(),
        &stamp,
        true,
    );
    let gets = h.counts[dev].gets;
    let appended = publish_through(&mut h, dev, None);
    assert!(appended.is_empty(), "nothing sent again: {appended:?}");
    assert!(h.counts[dev].gets > gets, "the exact key was read");
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None);
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID));
    let head = &h.saved_state(dev).history.heads[&engine.state.device];
    assert_eq!(head.evidence.key, key, "the landed version stands");
}

#[test]
fn history_a_sent_append_is_checked_on_the_server_before_its_restage() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let RemoteOp::HistoryAppend { key, .. } = append(&mut h, dev) else {
        unreachable!()
    };
    append_reply(
        &mut h,
        dev,
        Err(Fault::HistoryReserve {
            resource: HistoryReserveResource::Writes,
            wait: None,
        }),
    );
    let engine = &mut h.devices[dev].engine;
    let stamp = Stamp {
        counter: 1,
        device: engine.state.device.clone(),
    };
    engine.state.lease = 2;
    engine.observe_live(
        &Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap(),
        &stamp,
        true,
    );
    let gets = h.counts[dev].gets;
    let appended = publish_through(&mut h, dev, None);
    assert!(h.counts[dev].gets > gets, "the exact key was read first");
    assert_eq!(appended.len(), 1);
    assert!(appended[0] > key, "restaged above the sent key");
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID));
}

#[test]
fn history_a_read_that_does_not_prove_waits_for_a_settled_round() {
    let (mut h, dev) = session();
    let bytes = b"archive dependency";
    let key = stage_with_blob(&mut h, dev, bytes);
    h.drive(dev);
    let now = h.at();
    assert!(
        h.devices[dev]
            .engine
            .supply_history_blob(now, OID, &key, bytes)
    );
    assert!(matches!(
        next_blob_op(&mut h, dev, &key),
        RemoteOp::HistoryBlobCreate { .. }
    ));
    append_reply(&mut h, dev, Err(Fault::Lost));
    assert!(matches!(
        next_blob_op(&mut h, dev, &key),
        RemoteOp::Get { .. }
    ));
    append_reply(
        &mut h,
        dev,
        Ok(Reply::Object {
            version: Version::new("swapped".into()),
            body: crate::remote::Body::inline(b"not sealed for this vault".to_vec()),
            parts: 1,
        }),
    );
    assert_eq!(h.devices[dev].engine.history_publish_hold(h.at()), None);
    for _ in 0..3 {
        let now = h.at();
        let step = h.poll_step(dev);
        let Step::Wait(at) = step else {
            panic!("no read yet: {step:?}")
        };
        assert!(at.is_none_or(|at| at > now), "no busy wake: {at:?}");
        h.advance(60_000);
    }
    let gets = h.counts[dev].gets;
    h.advance(600_000);
    let appended = publish_through(&mut h, dev, Some(bytes));
    assert!(h.counts[dev].gets > gets, "read again after the round");
    assert_eq!(appended.len(), 1);
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None);
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID));
}

fn budget(_: &Harness) -> Fault {
    Fault::Budget {
        scope: crate::hosted::BudgetScope::Writes,
        wait: crate::remote::BudgetWait::For(30_000),
    }
}

fn publishes_after_one_fault(h: &mut Harness, dev: usize, bytes: Option<&[u8]>, fault: &str) {
    assert_eq!(
        h.devices[dev].engine.history_publish_hold(h.at()),
        None,
        "{fault}: no hold"
    );
    let appended = publish_through(h, dev, bytes);
    assert_eq!(appended.len(), 1, "{fault}: one publication");
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None, "{fault}");
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID), "{fault}");
}

#[test]
fn h1_history_an_append_refused_busy_or_for_budget_still_publishes() {
    for busy in [true, false] {
        let (mut h, dev) = session();
        stage(&mut h, dev);
        let _ = append(&mut h, dev);
        let fault = if busy {
            Fault::Busy {
                retry_after: Some(2),
            }
        } else {
            budget(&h)
        };
        let name = format!("{fault:?}");
        append_reply(&mut h, dev, Err(fault));
        publishes_after_one_fault(&mut h, dev, None, &name);
    }
}

#[test]
fn h1_history_a_create_refused_for_budget_still_publishes() {
    let (mut h, dev) = session();
    let bytes = b"archive dependency";
    let key = stage_with_blob(&mut h, dev, bytes);
    h.drive(dev);
    let now = h.at();
    assert!(
        h.devices[dev]
            .engine
            .supply_history_blob(now, OID, &key, bytes)
    );
    assert!(matches!(
        next_blob_op(&mut h, dev, &key),
        RemoteOp::HistoryBlobCreate { .. }
    ));
    let fault = budget(&h);
    append_reply(&mut h, dev, Err(fault));
    publishes_after_one_fault(&mut h, dev, Some(bytes), "create Budget");
}

#[test]
fn h1_history_a_dependency_read_cut_off_or_failing_its_hash_still_publishes() {
    for fault in [Fault::UnusableResponse, Fault::Refused(200)] {
        let (mut h, dev) = session();
        let bytes = b"archive dependency";
        let key = stage_with_blob(&mut h, dev, bytes);
        h.drive(dev);
        let now = h.at();
        assert!(
            h.devices[dev]
                .engine
                .supply_history_blob(now, OID, &key, bytes)
        );
        assert!(matches!(
            next_blob_op(&mut h, dev, &key),
            RemoteOp::HistoryBlobCreate { .. }
        ));
        append_reply(&mut h, dev, Err(Fault::Lost));
        assert!(matches!(
            next_blob_op(&mut h, dev, &key),
            RemoteOp::Get { .. }
        ));
        let name = format!("{fault:?}");
        let waits = fault == Fault::Refused(200);
        append_reply(&mut h, dev, Err(fault));
        assert_eq!(
            h.devices[dev].engine.history_read_waiting(),
            waits,
            "{name}: waits only for bytes that failed their hash"
        );
        if waits {
            h.advance(600_000);
        }
        publishes_after_one_fault(&mut h, dev, Some(bytes), &name);
    }
}

fn next_exact_read(h: &mut Harness, dev: usize) -> RemoteOp {
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op @ RemoteOp::Get { key })) = &step
            && !key.is_blob()
        {
            return op.clone();
        }
        if let Some(wait) = h.run_staged(dev, step) {
            advance_history_wait(h, wait);
        }
    }
    panic!("no exact History read");
}

#[test]
fn h1_history_an_exact_read_cut_off_still_publishes() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    let _ = append(&mut h, dev);
    append_reply(&mut h, dev, Err(Fault::Lost));
    let _ = next_exact_read(&mut h, dev);
    append_reply(&mut h, dev, Err(Fault::UnusableResponse));
    publishes_after_one_fault(&mut h, dev, None, "exact read UnusableResponse");
}

#[test]
fn m4_history_four_lost_appends_that_never_landed_still_publish() {
    let (mut h, dev) = session();
    stage(&mut h, dev);
    for _ in 0..4 {
        let RemoteOp::HistoryAppend { key, .. } = append(&mut h, dev) else {
            unreachable!()
        };
        assert_eq!(key.counter(), 1, "the same key is sent again");
        append_reply(&mut h, dev, Err(Fault::Lost));
    }
    publishes_after_one_fault(&mut h, dev, None, "four lost appends");
}

fn raise_floor(h: &mut Harness, dev: usize, counter: u64) {
    let engine = &mut h.devices[dev].engine;
    let stamp = Stamp {
        counter,
        device: engine.state.device.clone(),
    };
    engine.state.lease = counter + 1;
    engine.observe_live(
        &Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap(),
        &stamp,
        true,
    );
}

fn late_first_append(h: &mut Harness, dev: usize) -> (HistoryKey, HistoryKey) {
    stage(h, dev);
    let RemoteOp::HistoryAppend {
        key: first, body, ..
    } = append(h, dev)
    else {
        unreachable!()
    };
    append_reply(h, dev, Err(Fault::Lost));
    raise_floor(h, dev, 1);
    let RemoteOp::HistoryAppend { key: second, .. } = append(h, dev) else {
        unreachable!()
    };
    assert!(second > first, "restaged above the absent key");
    let saved = h.devices[dev].engine.state.history.outbox.clone().unwrap();
    assert_eq!(saved.meta.key, second);
    let first_manifest =
        crate::hist::Manifest::open(&h.devices[dev].engine.keys, &first, body.bytes()).unwrap();
    assert!(saved.meta.pub_id.is_some(), "durable publication ID set");
    assert_eq!(
        saved.meta.pub_id,
        first_manifest.meta().pub_id,
        "restage preserves the durable publication ID"
    );
    plant_append(h, &first, &body);
    (first, second)
}

fn assert_published_once_at(h: &Harness, dev: usize, appended: &[HistoryKey], key: &HistoryKey) {
    assert!(appended.is_empty(), "nothing appended again: {appended:?}");
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None);
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID));
    let saved = h.saved_state(dev);
    assert!(saved.history.outbox.is_none());
    assert_eq!(saved.history.published.unwrap().count, 1);
    assert_eq!(saved.history.heads[key.device()].evidence.key, *key);
}

#[test]
fn m1_a_late_first_append_is_recognized_and_not_published_twice() {
    let (mut h, dev) = session();
    let (first, _) = late_first_append(&mut h, dev);
    append_reply(&mut h, dev, Err(Fault::StaleTip));
    let appended = publish_through(&mut h, dev, None);
    assert_published_once_at(&h, dev, &appended, &first);
}

#[test]
fn m1_a_late_first_append_is_recognized_after_a_restart() {
    let (mut h, dev) = session();
    let (first, _) = late_first_append(&mut h, dev);
    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    let appended = publish_through(&mut h, dev, None);
    assert_published_once_at(&h, dev, &appended, &first);
}

#[test]
fn m1_an_intent_saved_before_publication_id_decodes_cleanly() {
    let (mut h, dev) = session();
    let _ = late_first_append(&mut h, dev);
    let mut image: serde_json::Value = serde_json::from_slice(&h.saved[dev].0).unwrap();
    let outbox = image["historyRead"]["outbox"].as_object_mut().unwrap();
    assert!(outbox["meta"]["pub_id"].is_string());
    outbox["meta"].as_object_mut().unwrap().remove("pub_id");
    outbox.insert("superseded".into(), serde_json::json!([["legacy", "data"]]));
    image["historyRead"].as_object_mut().unwrap().insert(
        "supersededAppends".into(),
        serde_json::json!({"legacy": true}),
    );
    let old = SyncState::parse(image.to_string().as_bytes()).unwrap();
    let intent = old.history.outbox.unwrap();
    assert_eq!(intent.meta.pub_id, None);
    assert_eq!(intent.oid, OID);
}

#[test]
fn l2_no_blob_work_while_the_exact_append_is_unresolved() {
    let (mut h, dev) = session();
    let bytes = b"archive dependency";
    let key = stage_with_blob(&mut h, dev, bytes);
    h.drive(dev);
    let now = h.at();
    assert!(
        h.devices[dev]
            .engine
            .supply_history_blob(now, OID, &key, bytes)
    );
    let RemoteOp::HistoryAppend {
        key: sent, body, ..
    } = append(&mut h, dev)
    else {
        unreachable!()
    };
    append_reply(&mut h, dev, Err(Fault::Lost));
    h.devices[dev]
        .engine
        .observe_blob(key.id(), blob_proof::Statement::Gone);
    let exact = loop {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Get { key: read })) = &step
            && !read.is_blob()
        {
            break step;
        }
        if let Some(wait) = h.run_staged(dev, step) {
            advance_history_wait(&mut h, wait);
        }
    };
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    assert!(engine.history_exact_key().is_some());
    assert!(
        engine.history_dependency(now).is_some(),
        "the dependency's proof went"
    );
    assert!(
        engine.history_blob_needed(now).is_none(),
        "no bytes asked for"
    );
    assert!(
        !engine.supply_history_blob(now, OID, &key, bytes),
        "no bytes taken"
    );
    plant_append(&mut h, &sent, &body);
    h.run_staged(dev, exact);
    let appended = publish_through(&mut h, dev, Some(bytes));
    h.drive(dev);
    assert_published_once_at(&h, dev, &appended, &sent);
}

fn read_that_does_not_prove(h: &mut Harness, dev: usize, bytes: &[u8]) {
    let key = stage_with_blob(h, dev, bytes);
    h.drive(dev);
    let now = h.at();
    assert!(
        h.devices[dev]
            .engine
            .supply_history_blob(now, OID, &key, bytes)
    );
    assert!(matches!(
        next_blob_op(h, dev, &key),
        RemoteOp::HistoryBlobCreate { .. }
    ));
    append_reply(h, dev, Err(Fault::Lost));
    assert!(matches!(next_blob_op(h, dev, &key), RemoteOp::Get { .. }));
    append_reply(
        h,
        dev,
        Ok(Reply::Object {
            version: Version::new("swapped".into()),
            body: crate::remote::Body::inline(b"not sealed for this vault".to_vec()),
            parts: 1,
        }),
    );
    assert!(h.devices[dev].engine.history_read_waiting());
}

#[test]
fn m2_a_settled_round_ends_the_wait_whatever_the_clock_says() {
    for back in [true, false] {
        let (mut h, dev) = session();
        h.ping(dev);
        for _ in 0..8 {
            h.advance(15_000);
            h.drive(dev);
        }
        assert!(h.devices[dev].engine.calendar.last_settled.is_some());
        let bytes = b"archive dependency";
        read_that_does_not_prove(&mut h, dev, bytes);
        let mark = h.devices[dev]
            .engine
            .calendar
            .last_settled
            .expect("a round settled before the read")
            .unix_ms();
        let settles_at = if back { mark - 5_000 } else { mark };
        h.now = settles_at - crate::sched::HINT_DELAY_MS;
        let rounds = h.devices[dev].engine.history_write.settled_rounds;
        h.ping(dev);
        h.advance(crate::sched::HINT_DELAY_MS);
        for _ in 0..64 {
            if h.devices[dev].engine.history_write.settled_rounds > rounds {
                break;
            }
            let step = h.poll_step(dev);
            if matches!(step, Step::Wait(_)) {
                break;
            }
            h.run_staged(dev, step);
        }
        let engine = &h.devices[dev].engine;
        assert!(
            engine.history_write.settled_rounds > rounds,
            "back {back}: a round settled"
        );
        assert_eq!(
            engine
                .calendar
                .last_settled
                .map(crate::model::WallMillis::unix_ms),
            Some(settles_at),
            "back {back}: at or before the mark's time"
        );
        assert!(
            !engine.history_read_waiting(),
            "back {back}: the settled round ended the wait"
        );
        let appended = publish_through(&mut h, dev, Some(bytes));
        assert_eq!(appended.len(), 1, "back {back}");
        assert_eq!(
            h.devices[dev].engine.history_confirmed_oid(INTERVAL),
            Some(OID)
        );
    }
}

#[test]
fn m3_a_restage_after_a_restart_keeps_the_plan_it_was_staged_under() {
    let (mut h, dev) = session();
    stage_on_plan(&mut h, dev, false, false);
    let staged = h.saved_state(dev).history.outbox.unwrap();
    assert_eq!(staged.trial, Some(false));
    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    raise_floor(&mut h, dev, 1);
    let RemoteOp::HistoryAppend { key, .. } = append(&mut h, dev) else {
        unreachable!()
    };
    assert!(key > staged.meta.key, "restaged over the risen floor");
    let replacement = h.saved_state(dev).history.outbox.unwrap();
    assert_eq!(replacement.meta.key, key);
    assert_eq!(
        replacement.trial,
        Some(false),
        "the saved plan, not a guess"
    );

    let mut image: serde_json::Value = serde_json::from_slice(&h.saved[dev].0).unwrap();
    let outbox = image["historyRead"]["outbox"].as_object_mut().unwrap();
    assert_eq!(outbox["trial"], serde_json::json!(false));
    outbox.remove("trial");
    let old = SyncState::parse(image.to_string().as_bytes()).unwrap();
    assert_eq!(old.history.outbox.unwrap().trial, None);
}

fn stage_with_restart(h: &mut Harness, dev: usize, oid: &str, restart: bool) {
    let now = h.at();
    let checkpoint = HistoryCheckpoint {
        oid,
        time: 2,
        reason: "manual",
        title: None,
        after_gap: false,
        restart,
        trial: true,
        cut: HistoryCut {
            archive: Default::default(),
            witnesses: Default::default(),
            coverage: Coverage {
                file_max: 5_000_000,
                omitted: Default::default(),
                unknown: Default::default(),
            },
        },
        blob_sizes: &[],
    };
    assert!(
        h.devices[dev]
            .engine
            .stage_history(now, checkpoint)
            .unwrap()
    );
    let step = h.poll_step(dev);
    assert!(matches!(step, Step::Persist { .. }));
    h.run_staged(dev, step);
}

#[test]
fn job3_own_regression_and_missing_all_own_rows_heal_automatically_with_readback() {
    let oid1 = "1111111111111111111111111111111111111111";
    let oid2 = "2222222222222222222222222222222222222222";
    let oid3 = "3333333333333333333333333333333333333333";
    let oid4 = "4444444444444444444444444444444444444444";

    let (mut h, dev) = session();
    stage_oid_on_plan(&mut h, dev, oid1, false, true);
    assert_eq!(publish_through(&mut h, dev, None).len(), 1);
    stage_oid_on_plan(&mut h, dev, oid2, false, true);
    assert_eq!(publish_through(&mut h, dev, None).len(), 1);
    let dev_id = h.devices[dev].engine.state.device.clone();
    let k1 = Key::parse_remote(&HistoryKey::new(dev_id.clone(), 1).unwrap().wire_key()).unwrap();
    let k2 = Key::parse_remote(&HistoryKey::new(dev_id.clone(), 2).unwrap().wire_key()).unwrap();

    assert!(h.remote.server_delete(&k2));
    h.ping(dev);
    h.advance(1_200);
    h.drive(dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    assert!(h.devices[dev].engine.can_restart_history());
    stage_oid_on_plan(&mut h, dev, oid3, false, true);
    let op = append(&mut h, dev);
    let RemoteOp::HistoryAppend {
        key, tip, parent, ..
    } = &op
    else {
        unreachable!()
    };
    assert_eq!(key.counter(), 3);
    assert!(parent.is_none(), "regression recovery must publish a full");
    assert_eq!(tip.as_ref().map(|(k, _)| k.counter()), Some(1));
    let reply = h.remote.exec_proven(&op);
    assert!(matches!(reply.result, Ok(Reply::Stored { .. })));
    let now = h.at();
    h.devices[dev].engine.finish_remote(now, reply);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    for _ in 0..4 {
        h.advance(1_200);
        h.drive(dev);
    }
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert_eq!(
        h.devices[dev].engine.history_confirmed_oid(INTERVAL),
        Some(oid3)
    );

    let k3 = Key::parse_remote(&HistoryKey::new(dev_id, 3).unwrap().wire_key()).unwrap();
    assert!(h.remote.server_delete(&k1));
    assert!(h.remote.server_delete(&k3));
    h.ping(dev);
    h.advance(1_200);
    h.drive(dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    assert!(h.devices[dev].engine.can_restart_history());
    stage_oid_on_plan(&mut h, dev, oid4, false, true);
    let op = append(&mut h, dev);
    let RemoteOp::HistoryAppend {
        key, tip, parent, ..
    } = &op
    else {
        unreachable!()
    };
    assert_eq!(key.counter(), 4);
    assert!(parent.is_none(), "missing-all recovery must publish a full");
    assert!(
        tip.is_none(),
        "missing-all recovery must send Kalem-History-Tip: *"
    );
    let reply = h.remote.exec_proven(&op);
    assert!(matches!(reply.result, Ok(Reply::Stored { .. })));
    let now = h.at();
    h.devices[dev].engine.finish_remote(now, reply);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    for _ in 0..4 {
        h.advance(1_200);
        h.drive(dev);
    }
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert_eq!(
        h.devices[dev].engine.history_confirmed_oid(INTERVAL),
        Some(oid4)
    );
}

#[test]
fn job3_live_floor_rises_during_recovery_restage_freely_without_conflict_hold() {
    let oid1 = "1111111111111111111111111111111111111111";
    let oid2 = "2222222222222222222222222222222222222222";
    let (mut h, dev) = session();
    stage_oid_on_plan(&mut h, dev, oid1, false, true);
    assert_eq!(publish_through(&mut h, dev, None).len(), 1);
    let dev_id = h.devices[dev].engine.state.device.clone();
    let k1 = Key::parse_remote(&HistoryKey::new(dev_id, 1).unwrap().wire_key()).unwrap();
    h.remote.plant_history(&k1, b"corrupt own head".to_vec());
    h.ping(dev);
    h.advance(1_200);
    h.drive(dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );

    stage_oid_on_plan(&mut h, dev, oid2, false, true);
    for i in 1..=5 {
        raise_floor(&mut h, dev, i);
        let step = h.poll_step(dev);
        if !matches!(step, Step::Wait(_)) {
            h.run_staged(dev, step);
        }
        assert_eq!(
            h.devices[dev].engine.history_publish_hold(h.at()),
            None,
            "floor rise {i} during recovery must not trip Conflict hold"
        );
    }
    assert_eq!(publish_through(&mut h, dev, None).len(), 1);
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert_eq!(
        h.devices[dev].engine.history_confirmed_oid(INTERVAL),
        Some(oid2)
    );
}

#[test]
fn job3_restart_acknowledges_foreign_gap_only_after_readback_and_resumes_on_advance() {
    let oid1 = "1111111111111111111111111111111111111111";
    let oid2 = "2222222222222222222222222222222222222222";
    let (mut h, dev) = session();
    let foreign = DeviceId::parse("dforeign").unwrap();
    let bad_hkey = HistoryKey::new(foreign.clone(), 1).unwrap();
    let bad_wire = Key::parse_remote(&bad_hkey.wire_key()).unwrap();
    h.remote
        .plant_history(&bad_wire, b"corrupt foreign head".to_vec());
    h.ping(dev);
    h.advance(1_200);
    h.drive(dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    assert!(h.devices[dev].engine.can_restart_history());

    stage_with_restart(&mut h, dev, oid1, false);
    assert_eq!(publish_through(&mut h, dev, None).len(), 1);
    assert_eq!(
        h.devices[dev].engine.history_confirmed_oid(INTERVAL),
        Some(oid1)
    );
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged),
        "ordinary checkpoint must not clear a foreign damaged notice"
    );

    stage_with_restart(&mut h, dev, oid2, true);
    let op = append(&mut h, dev);
    let reply = h.remote.exec_proven(&op);
    assert!(matches!(reply.result, Ok(Reply::Stored { .. })));
    let now = h.at();
    h.devices[dev].engine.finish_remote(now, reply);
    assert!(
        h.saved_state(dev).history.acknowledged_gaps.is_empty(),
        "acknowledged_gaps must not commit before verified readback"
    );
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    for _ in 0..4 {
        h.advance(1_200);
        h.drive(dev);
    }
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert!(
        h.saved_state(dev)
            .history
            .acknowledged_gaps
            .contains_key(&foreign)
    );

    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    h.drive(dev);
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert!(
        h.saved_state(dev)
            .history
            .acknowledged_gaps
            .contains_key(&foreign)
    );

    let next_hkey = HistoryKey::new(foreign.clone(), 2).unwrap();
    let next_wire = Key::parse_remote(&next_hkey.wire_key()).unwrap();
    let cut = HistoryCut {
        archive: Default::default(),
        witnesses: Default::default(),
        coverage: Coverage {
            file_max: 5_000_000,
            omitted: Default::default(),
            unknown: Default::default(),
        },
    };
    let floors = BTreeMap::new();
    let limits = HistoryServiceLimits {
        trial: true,
        single_put_max: 5_000_000,
    };
    let prepared = prepare_history(
        &h.keys,
        &HistoryWrite {
            key: next_hkey.clone(),
            time: 50,
            reason: "manual",
            title: None,
            parent: None,
            previous: None,
            confirmed: 0,
            publication: HistoryPublication::TipRecovery,
            floors: &floors,
            history_only_blob_sizes: &[],
            pub_id: None,
        },
        &cut,
        &limits,
    )
    .unwrap();
    let sealed = prepared.candidate().seal(&h.keys).unwrap();
    h.remote.plant_history(&next_wire, sealed.bytes().to_vec());
    h.ping(dev);
    h.advance(1_200);
    h.drive(dev);
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert!(
        !h.saved_state(dev)
            .history
            .acknowledged_gaps
            .contains_key(&foreign),
        "acknowledged gap must prune once the foreign writer advances"
    );
    assert_eq!(
        h.saved_state(dev).history.heads[&foreign].evidence.key,
        next_hkey
    );
}

#[test]
fn job3_own_contradiction_heals_and_restart_survives_crash_between_201_and_readback() {
    let oid1 = "1111111111111111111111111111111111111111";
    let oid2 = "2222222222222222222222222222222222222222";
    let oid3 = "3333333333333333333333333333333333333333";

    let (mut h, dev) = session();
    stage_oid_on_plan(&mut h, dev, oid1, false, true);
    assert_eq!(publish_through(&mut h, dev, None).len(), 1);
    let dev_id = h.devices[dev].engine.state.device.clone();
    let k1 = HistoryKey::new(dev_id.clone(), 1).unwrap();
    let wire1 = Key::parse_remote(&k1.wire_key()).unwrap();
    let cut = HistoryCut {
        archive: Default::default(),
        witnesses: Default::default(),
        coverage: Coverage {
            file_max: 5_000_000,
            omitted: Default::default(),
            unknown: Default::default(),
        },
    };
    let floors = BTreeMap::new();
    let limits = HistoryServiceLimits {
        trial: true,
        single_put_max: 5_000_000,
    };
    let contradictory = prepare_history(
        &h.keys,
        &HistoryWrite {
            key: k1,
            time: 999,
            reason: "manual",
            title: None,
            parent: None,
            previous: None,
            confirmed: 0,
            publication: HistoryPublication::Continuous,
            floors: &floors,
            history_only_blob_sizes: &[],
            pub_id: None,
        },
        &cut,
        &limits,
    )
    .unwrap()
    .candidate()
    .seal(&h.keys)
    .unwrap();
    h.remote
        .plant_history(&wire1, contradictory.bytes().to_vec());
    h.ping(dev);
    h.advance(1_200);
    h.drive(dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    assert!(h.devices[dev].engine.can_restart_history());
    stage_oid_on_plan(&mut h, dev, oid2, false, true);
    assert_eq!(publish_through(&mut h, dev, None).len(), 1);
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert_eq!(
        h.devices[dev].engine.history_confirmed_oid(INTERVAL),
        Some(oid2)
    );

    let foreign = DeviceId::parse("dforeign").unwrap();
    let bad_hkey = HistoryKey::new(foreign.clone(), 1).unwrap();
    let bad_wire = Key::parse_remote(&bad_hkey.wire_key()).unwrap();
    h.remote
        .plant_history(&bad_wire, b"corrupt foreign head".to_vec());
    h.ping(dev);
    h.advance(1_200);
    h.drive(dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );

    stage_with_restart(&mut h, dev, oid3, true);
    let op = append(&mut h, dev);
    let reply = h.remote.exec_proven(&op);
    assert!(matches!(reply.result, Ok(Reply::Stored { .. })));
    h.crash(dev);
    assert!(
        h.saved_state(dev).history.acknowledged_gaps.is_empty(),
        "acknowledged_gaps must remain empty across a crash before readback"
    );
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    for _ in 0..8 {
        h.advance(1_200);
        h.drive(dev);
    }
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert_eq!(
        h.devices[dev].engine.history_confirmed_oid(INTERVAL),
        Some(oid3)
    );
    assert!(
        h.saved_state(dev)
            .history
            .acknowledged_gaps
            .contains_key(&foreign),
        "reopen readback must commit the persisted ack_gaps after verifying the landed restart"
    );
}

mod budgets;
mod faults;
mod judged;
mod preflight;
mod stops;
mod superseded;
