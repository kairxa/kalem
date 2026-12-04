use super::*;
use crate::engine::harness::Harness;
use crate::remote::mem::MemRemote;
use crate::remote::{Change, Listed};

const BID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
const H: [u8; 32] = [7; 32];
const J: [u8; 32] = [9; 32];
fn now() -> Millis {
    Millis::from_u64(0)
}

fn v(text: &str) -> Version {
    Version::new(text.to_owned())
}

fn engine() -> (Harness, usize) {
    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let dev = h.add_device(false);
    (h, dev)
}

fn row(engine: &mut Engine, version: &str, hash: Option<[u8; 32]>) {
    engine.observe_blob(BID, Statement::Row(&v(version), hash));
}

#[test]
fn b3_proven_needs_bytes_and_a_current_statement_of_the_same_tuple() {
    let (mut h, dev) = engine();
    let engine = &mut h.devices[dev].engine;
    engine.blob_proofs.anchored = true;
    row(engine, "1", Some(H));
    assert!(
        !engine.blob_proven(BID, ProofUse::History { now: now() }),
        "a row alone"
    );
    engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
    assert!(engine.blob_proven(BID, ProofUse::History { now: now() }));
    assert!(engine.blob_proven(BID, ProofUse::Live));
    engine.void_blob_statements();
    assert!(!engine.blob_proven(BID, ProofUse::Live), "bytes alone");
    assert_eq!(
        engine.ledger_version(BID),
        Some(&v("1")),
        "B5: the bytes stay"
    );
    engine.blob_proofs.anchored = true;
    row(engine, "2", Some(J));
    assert!(
        !engine.blob_proven(BID, ProofUse::History { now: now() }),
        "another tuple stated over the bytes"
    );
}

#[test]
fn b2_a_row_before_the_anchor_adds_nothing() {
    let (mut h, dev) = engine();
    let engine = &mut h.devices[dev].engine;
    engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
    engine.void_blob_statements();
    row(engine, "1", Some(H));
    assert!(
        !engine.blob_proven(BID, ProofUse::History { now: now() }),
        "a replayed row"
    );
    engine.blob_proofs.anchored = true;
    row(engine, "1", Some(H));
    assert!(
        engine.blob_proven(BID, ProofUse::History { now: now() }),
        "after the anchor"
    );
}

#[test]
fn b2_a_row_before_the_anchor_that_contradicts_the_bytes_disputes_them() {
    let (mut h, dev) = engine();
    let engine = &mut h.devices[dev].engine;
    engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
    engine.void_blob_statements();
    row(engine, "1", Some(J));
    assert_eq!(engine.ledger_version(BID), None, "the bytes are disputed");
    engine.blob_proofs.anchored = true;
    row(engine, "1", Some(H));
    assert!(!engine.blob_proven(BID, ProofUse::History { now: now() }));
}

#[test]
fn b2_a_gone_entry_removes_the_statement_and_the_bytes() {
    let (mut h, dev) = engine();
    let engine = &mut h.devices[dev].engine;
    engine.blob_proofs.anchored = true;
    engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
    engine.observe_blob(BID, Statement::Gone);
    assert_eq!(engine.ledger_version(BID), None);
    row(engine, "1", Some(H));
    assert!(!engine.blob_proven(BID, ProofUse::History { now: now() }));
}

#[test]
fn b2_a_second_tuple_disputes_the_blob_until_bytes() {
    let (mut h, dev) = engine();
    let engine = &mut h.devices[dev].engine;
    engine.blob_proofs.anchored = true;
    engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
    row(engine, "1", Some(J));
    assert!(
        !engine.blob_proven(BID, ProofUse::History { now: now() }),
        "the changed hash"
    );
    assert_eq!(
        engine.ledger_version(BID),
        None,
        "the bytes are not trusted"
    );
    row(engine, "1", Some(H));
    assert!(
        !engine.blob_proven(BID, ProofUse::History { now: now() }),
        "a restated row"
    );
    engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
    assert!(
        engine.blob_proven(BID, ProofUse::History { now: now() }),
        "bytes settle it"
    );
}

#[test]
fn b2_a_hashless_row_says_nothing() {
    let (mut h, dev) = engine();
    let engine = &mut h.devices[dev].engine;
    engine.blob_proofs.anchored = true;
    row(engine, "1", None);
    assert!(engine.blob_proofs.said.is_empty());
    engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
    row(engine, "2", None);
    assert!(engine.blob_proven(BID, ProofUse::History { now: now() }));
}

fn feed(h: &mut Harness, dev: usize, items: Vec<Change>, cursor: &str) {
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let epoch = engine.proof_epoch.clone();
    assert!(engine.finish_remote(
        now,
        crate::remote::RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch,
            result: Ok(Reply::Changes {
                items,
                cursor: Cursor::new(cursor.into()),
                more: false,
            }),
            budget_key: None,
        }
    ));
}

fn listed(version: &str, hash: [u8; 32]) -> Change {
    Change::Now(Listed {
        key: blob_key(BID).unwrap(),
        version: v(version),
        size: 12,
        hash: Some(hash),
        parts: 1,
    })
}

fn to_feed(h: &mut Harness, dev: usize) {
    h.ping(dev);
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if matches!(step, Step::Io(Io::Remote(RemoteOp::Changes { .. }))) {
            return;
        }
        if let Some(Step::Wait(Some(at))) = h.run_staged(dev, step) {
            h.advance(at.as_u64().saturating_sub(h.at().as_u64()).max(1));
            h.ping(dev);
        }
    }
    panic!("no feed request");
}

#[test]
fn b2_two_rows_for_one_blob_in_one_fetch_dispute_it() {
    for (first, last) in [(J, H), (H, J)] {
        let (mut h, dev) = engine();
        h.drive(dev);
        let engine = &mut h.devices[dev].engine;
        engine.blob_proofs.anchored = true;
        engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
        to_feed(&mut h, dev);
        feed(
            &mut h,
            dev,
            vec![listed("1", first), listed("1", last)],
            "c2",
        );
        let engine = &h.devices[dev].engine;
        assert!(
            !engine.blob_proven(BID, ProofUse::History { now: now() }),
            "{first:?} then {last:?}"
        );
        assert_eq!(engine.ledger_version(BID), None);
    }
}

#[test]
fn b2_a_gone_then_a_replayed_row_in_one_fetch_revives_nothing() {
    let (mut h, dev) = engine();
    h.drive(dev);
    let engine = &mut h.devices[dev].engine;
    engine.blob_proofs.anchored = true;
    engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
    to_feed(&mut h, dev);
    let gone = Change::Gone(blob_key(BID).unwrap());
    feed(&mut h, dev, vec![gone, listed("1", H)], "c2");
    let engine = &h.devices[dev].engine;
    assert!(!engine.blob_proven(BID, ProofUse::History { now: now() }));
    assert_eq!(engine.ledger_version(BID), None);
}

#[test]
fn b2_a_complete_listing_drops_the_rows_it_does_not_show() {
    let (mut h, dev) = engine();
    let engine = &mut h.devices[dev].engine;
    engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
    engine.plant_blob_proof_hashed("other".into(), v("1"), H);
    engine.blob_proofs.said.remove("other");
    engine
        .blob_proofs
        .said
        .insert("other".into(), Stated::Disputed);
    let mut fetch = FetchState::new(FetchMode::List, true);
    fetch.blob_rows.clear();
    engine.fetch = Some(fetch);
    engine.observe_fetch_blobs();
    assert!(engine.blob_proofs.anchored);
    assert!(!engine.blob_proven(BID, ProofUse::History { now: now() }));
    assert_eq!(
        engine.blob_proofs.said.get("other"),
        Some(&Stated::Disputed)
    );
}

#[test]
fn b1_a_write_proof_needs_the_descriptor_to_state_the_sent_bytes() {
    let key = blob_key(BID).unwrap();
    let other = blob_key("baaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let sent = (H, 40, 1);
    let at = Millis::from_u64(5);
    assert!(ByteProof::of_write(&key, sent, (&key, &v("1"), sent), at).is_some());
    for (said_key, descriptor) in [
        (&other, sent),
        (&key, (J, 40, 1)),
        (&key, (H, 41, 1)),
        (&key, (H, 40, 2)),
    ] {
        assert!(
            ByteProof::of_write(&key, sent, (said_key, &v("1"), descriptor), at).is_none(),
            "{descriptor:?}"
        );
    }
    assert!(ByteProof::of_write(&key, sent, (&key, &v(""), sent), at).is_none());
}

#[test]
fn b1_a_read_proof_needs_the_bytes_the_request_expected() {
    let (h, dev) = engine();
    let engine = &h.devices[dev].engine;
    let bytes = b"the archived scene";
    let key = blob_key(&crate::crypto::ids::bid(&engine.keys.blob, bytes)).unwrap();
    let sealed = engine.seal_dependency(&key, bytes).unwrap();
    let hash = part_hash(sealed.bytes());
    let at = Millis::from_u64(5);
    let read = |expected: &Expected<'_>| {
        ByteProof::of_read(
            &engine.keys,
            &key,
            expected,
            (v("3"), hash),
            sealed.bytes(),
            at,
        )
        .map(|(proof, _)| proof)
    };
    let size = bytes.len() as u64;
    assert!(read(&Expected::Size(size)).is_some());
    assert!(read(&Expected::Content(bytes)).is_some());
    assert!(read(&Expected::Blake3(&B3::of(bytes))).is_some());
    assert!(read(&Expected::Size(size + 1)).is_none());
    assert!(read(&Expected::Content(b"another scene")).is_none());
    assert!(read(&Expected::Blake3(&B3::of(b"x"))).is_none());
    let other = blob_key("baaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    assert!(
        ByteProof::of_read(
            &engine.keys,
            &other,
            &Expected::Size(size),
            (v("3"), hash),
            sealed.bytes(),
            at
        )
        .is_none(),
        "bytes sealed for another key"
    );
}

const DAY: u64 = crate::gov::DAY_MS;

fn at(ms: u64) -> Millis {
    Millis::from_u64(ms)
}

fn prove_at(engine: &mut Engine, ms: u64) {
    let proof = ByteProof {
        tuple: BlobTuple {
            version: v("1"),
            hash: H,
        },
        at: at(ms),
    };
    engine.admit_blob_proof(BID, proof);
}

#[test]
fn b3_history_counts_own_bytes_for_under_30_days_and_live_at_any_age() {
    let (mut h, dev) = engine();
    let engine = &mut h.devices[dev].engine;
    prove_at(engine, 1_000);
    let history = |engine: &Engine, ms| engine.blob_proven(BID, ProofUse::History { now: at(ms) });
    assert!(history(engine, 1_000));
    assert!(
        history(engine, 1_000 + 30 * DAY - 1),
        "a millisecond before"
    );
    assert!(!history(engine, 1_000 + 30 * DAY), "at 30 days");
    assert!(!history(engine, 1_000 + 90 * DAY));
    assert!(engine.blob_proven(BID, ProofUse::Live), "Live reads no age");
    assert!(
        engine.ledger_holds(BID),
        "an aged proof stays in the ledger: a statement of its tuple and new bytes renew it"
    );
}

#[test]
fn b3_new_bytes_renew_the_age_and_a_clock_that_went_back_counts_as_new() {
    let (mut h, dev) = engine();
    let engine = &mut h.devices[dev].engine;
    prove_at(engine, 0);
    assert!(!engine.blob_proven(BID, ProofUse::History { now: at(40 * DAY) }));
    prove_at(engine, 20 * DAY);
    assert!(engine.blob_proven(BID, ProofUse::History { now: at(40 * DAY) }));
    prove_at(engine, 5 * DAY);
    assert_eq!(
        engine.blob_proof_at(BID),
        Some(at(20 * DAY)),
        "the later time"
    );
    assert!(engine.blob_proven(BID, ProofUse::History { now: at(10 * DAY) }));
}

fn answer_page(h: &mut Harness, dev: usize, result: Result<Reply, crate::remote::Fault>) {
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let epoch = engine.proof_epoch.clone();
    assert!(engine.finish_remote(
        now,
        crate::remote::RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch,
            result,
            budget_key: None,
        }
    ));
}

fn uploaded() -> (Harness, usize, Vec<u8>, String) {
    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let dev = h.add_device(true);
    h.devices[dev].engine.cfg.blob_threshold = 1;
    let body = crate::engine::harness::raw_body(3, 600);
    h.write(dev, "research/a.txt", body.clone(), Origin::Kalem);
    h.drive(dev);
    let engine = &h.devices[dev].engine;
    let bid = engine
        .blob_proofs
        .ledger
        .keys()
        .next()
        .expect("a proof")
        .clone();
    assert!(
        engine.blob_proven(&bid, ProofUse::Live),
        "the receipt proved it"
    );
    (h, dev, body, bid)
}

fn gone_page(bid: &str) -> Result<Reply, crate::remote::Fault> {
    Ok(Reply::Changes {
        items: vec![Change::Gone(blob_key(bid).unwrap())],
        cursor: Cursor::new("c-gone".into()),
        more: true,
    })
}

#[test]
fn b2_a_gone_on_a_page_survives_an_abandoned_fetch_and_the_push_uploads() {
    let (mut h, dev, body, bid) = uploaded();
    to_feed(&mut h, dev);
    answer_page(&mut h, dev, gone_page(&bid));
    for _ in 0..2 {
        to_feed(&mut h, dev);
        answer_page(&mut h, dev, Err(crate::remote::Fault::Lost));
    }
    let engine = &h.devices[dev].engine;
    assert!(engine.fetch.is_none(), "two failed pages abandon the fetch");
    assert!(!engine.blob_proven(&bid, ProofUse::Live));
    assert_eq!(engine.ledger_version(&bid), None);
    h.write(dev, "research/b.txt", body, Origin::Kalem);
    for _ in 0..256 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Put { key, .. })) = &step {
            assert_eq!(key.id(), bid, "the blob uploads before its pointer");
            return;
        }
        if let Some(Step::Wait(at)) = h.run_staged(dev, step) {
            let at = at.map_or(1, |at| at.as_u64().saturating_sub(h.at().as_u64()).max(1));
            h.advance(at);
            h.ping(dev);
        }
    }
    panic!("no push");
}

#[test]
fn b2_a_gone_on_a_page_survives_a_restart_and_a_listing_of_the_old_tuple() {
    let (mut h, dev, _, bid) = uploaded();
    let tuple = h.devices[dev].engine.blob_proofs.ledger[&bid]
        .proof
        .tuple
        .clone();
    to_feed(&mut h, dev);
    answer_page(&mut h, dev, gone_page(&bid));
    to_feed(&mut h, dev);
    answer_page(&mut h, dev, Err(crate::remote::Fault::CursorExpired));
    let mut listed = false;
    for _ in 0..64 {
        let step = h.poll_step(dev);
        let list = matches!(step, Step::Io(Io::Remote(RemoteOp::List { .. })));
        let feed = matches!(step, Step::Io(Io::Remote(RemoteOp::Changes { .. })));
        listed |= list;
        h.run_staged(dev, step);
        if listed && feed {
            break;
        }
    }
    assert!(listed, "the restart listed");
    let engine = &h.devices[dev].engine;
    assert!(engine.blob_proofs.anchored, "the listing completed");
    assert_eq!(
        engine.blob_proofs.said.get(&bid),
        Some(&Stated::Tuple(tuple)),
        "the listing states the old tuple"
    );
    assert!(!engine.blob_proven(&bid, ProofUse::Live));
}

#[test]
fn b2_two_rows_in_one_fetch_dispute_bytes_with_no_statement() {
    for omitted in [false, true] {
        let (mut h, dev) = engine();
        h.drive(dev);
        let engine = &mut h.devices[dev].engine;
        engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
        to_feed(&mut h, dev);
        let engine = &mut h.devices[dev].engine;
        if omitted {
            engine.blob_proofs.anchored = true;
            engine.blob_proofs.said.remove(BID);
        } else {
            engine.void_blob_statements();
        }
        feed(&mut h, dev, vec![listed("2", J), listed("1", H)], "c2");
        let engine = &mut h.devices[dev].engine;
        assert_eq!(engine.ledger_version(BID), None, "omitted: {omitted}");
        engine.blob_proofs.anchored = true;
        row(engine, "1", Some(H));
        assert!(
            !engine.blob_proven(BID, ProofUse::Live),
            "omitted: {omitted}"
        );
    }
}

#[test]
fn b2_a_hashless_row_in_one_fetch_disputes_nothing() {
    let (mut h, dev) = engine();
    h.drive(dev);
    let engine = &mut h.devices[dev].engine;
    engine.blob_proofs.anchored = true;
    engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
    to_feed(&mut h, dev);
    let hashless = Change::Now(Listed {
        key: blob_key(BID).unwrap(),
        version: v("1"),
        size: 12,
        hash: None,
        parts: 1,
    });
    feed(&mut h, dev, vec![listed("1", H), hashless], "c2");
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.ledger_version(BID), Some(&v("1")));
    assert_ne!(engine.blob_proofs.said.get(BID), Some(&Stated::Disputed));
}

#[test]
fn b2_another_tuple_over_bytes_with_no_statement_disputes_them() {
    for direct in [false, true] {
        let (mut h, dev) = engine();
        let engine = &mut h.devices[dev].engine;
        engine.plant_blob_proof_hashed(BID.into(), v("1"), H);
        engine.blob_proofs.said.remove(BID);
        engine.blob_proofs.anchored = true;
        let other = v("2");
        engine.observe_blob(
            BID,
            if direct {
                Statement::Direct(&other, Some(J))
            } else {
                Statement::Row(&other, Some(J))
            },
        );
        assert_eq!(engine.ledger_version(BID), None, "direct: {direct}");
        engine.blob_proofs.said.remove(BID);
        row(engine, "1", Some(H));
        assert!(!engine.blob_proven(BID, ProofUse::Live), "direct: {direct}");
    }
}

fn first_put(h: &mut Harness, dev: usize) -> Key {
    for _ in 0..256 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Put { key, .. })) = &step {
            return key.clone();
        }
        if let Some(Step::Wait(at)) = h.run_staged(dev, step) {
            let at = at.map_or(1, |at| at.as_u64().saturating_sub(h.at().as_u64()).max(1));
            h.advance(at);
            h.ping(dev);
        }
    }
    panic!("no push");
}

#[test]
fn b2_a_direct_read_that_finds_no_blob_or_other_bytes_is_a_statement() {
    use crate::engine::BlobFollow;
    use crate::meta::{BlobRef, FileMeta};

    for found in [false, true] {
        let (mut h, dev, body, bid) = uploaded();
        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        let key = blob_key(&bid).unwrap();
        let entry = engine.state.entries.values().next().expect("a.txt's entry");
        let meta = FileMeta {
            path: "research/c.txt".into(),
            stamp: entry.stamp.clone(),
            base: None,
            size: body.len() as u64,
            blake3: B3::of(&body),
            deflate: false,
            blob: Some(BlobRef {
                id: bid.clone(),
                size: body.len() as u64,
            }),
            ident: None,
            rule: crate::meta::RULE,
        };
        engine.retry_blob_412 = Some(BlobFollow {
            fkey: h
                .keys
                .key_of("research/c.txt", &crate::model::IdentOf::NoId),
            version: v("competing pointer"),
            meta,
        });
        assert!(matches!(engine.poll_push(now, &h.gov),
            Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == key));
        let result = if found {
            Ok(Reply::Object {
                version: v("other"),
                parts: 1,
                body: crate::remote::Body::inline(b"not sealed for this vault".to_vec()),
            })
        } else {
            Err(crate::remote::Fault::NotFound)
        };
        assert!(engine.finish_remote(
            now,
            crate::remote::RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch: engine.proof_epoch.clone(),
                result,
                budget_key: None,
            }
        ));
        assert!(!engine.blob_proven(&bid, ProofUse::Live), "found: {found}");
        assert_eq!(engine.ledger_version(&bid), None, "found: {found}");
        h.write(dev, "research/b.txt", body, Origin::Kalem);
        assert_eq!(first_put(&mut h, dev).id(), bid, "found: {found}");
    }
}

#[test]
fn b2_a_pointer_reads_body_that_does_not_open_drops_the_own_bytes() {
    use crate::meta::{BlobRef, FileMeta};

    let (mut h, dev, body, bid) = uploaded();
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let entry = engine.state.entries.values().next().expect("a.txt's entry");
    let meta = FileMeta {
        path: "research/c.txt".into(),
        stamp: entry.stamp.clone(),
        base: None,
        size: body.len() as u64,
        blake3: B3::of(&body),
        deflate: false,
        blob: Some(BlobRef {
            id: bid.clone(),
            size: body.len() as u64,
        }),
        ident: None,
        rule: crate::meta::RULE,
    };
    let fkey = h
        .keys
        .key_of("research/c.txt", &crate::model::IdentOf::NoId);
    let garbage = b"not sealed for this vault".to_vec();
    let served = (v("other"), crate::crypto::multipart::part_hash(&garbage));
    engine.join_blob(now, &fkey, &v("pointer"), &meta, &garbage, served);
    assert!(!engine.blob_proven(&bid, ProofUse::Live));
    assert_eq!(engine.ledger_version(&bid), None);
    h.write(dev, "research/b.txt", body, Origin::Kalem);
    assert_eq!(first_put(&mut h, dev).id(), bid);
}

fn other_tuple_page(bid: &str) -> Result<Reply, crate::remote::Fault> {
    Ok(Reply::Changes {
        items: vec![Change::Now(Listed {
            key: blob_key(bid).unwrap(),
            version: v("other"),
            size: 12,
            hash: Some(J),
            parts: 1,
        })],
        cursor: Cursor::new("c-other".into()),
        more: true,
    })
}

fn assert_unproven(h: &Harness, dev: usize, bid: &str, case: &str) {
    let engine = &h.devices[dev].engine;
    assert!(!engine.blob_proven(bid, ProofUse::Live), "{case}: live");
    assert!(
        !engine.blob_proven(bid, ProofUse::History { now: h.at() }),
        "{case}: History reads the blob before it names it"
    );
}

#[test]
fn b2_a_row_contradicting_a_held_proof_survives_a_restart() {
    let (mut h, dev, _, bid) = uploaded();
    to_feed(&mut h, dev);
    answer_page(&mut h, dev, other_tuple_page(&bid));
    to_feed(&mut h, dev);
    answer_page(&mut h, dev, Err(crate::remote::Fault::CursorExpired));
    let mut listed = false;
    for _ in 0..64 {
        let step = h.poll_step(dev);
        let list = matches!(step, Step::Io(Io::Remote(RemoteOp::List { .. })));
        let feed = matches!(step, Step::Io(Io::Remote(RemoteOp::Changes { .. })));
        listed |= list;
        h.run_staged(dev, step);
        if listed && feed {
            break;
        }
    }
    assert!(listed, "the restart listed");
    let engine = &h.devices[dev].engine;
    assert!(engine.blob_proofs.anchored, "the listing completed");
    assert_eq!(engine.blob_proofs.said.get(&bid), Some(&Stated::Disputed));
    assert_unproven(&h, dev, &bid, "restart");
}

#[test]
fn b2_a_row_contradicting_a_held_proof_survives_an_abandoned_fetch() {
    let (mut h, dev, _, bid) = uploaded();
    to_feed(&mut h, dev);
    answer_page(&mut h, dev, other_tuple_page(&bid));
    for _ in 0..2 {
        to_feed(&mut h, dev);
        answer_page(&mut h, dev, Err(crate::remote::Fault::Lost));
    }
    let engine = &h.devices[dev].engine;
    assert!(engine.fetch.is_none(), "two failed pages abandon the fetch");
    assert_eq!(engine.ledger_version(&bid), None);
    assert_unproven(&h, dev, &bid, "abandoned");
}

#[test]
fn b2_a_live_get_at_another_version_disputes_the_held_proof() {
    use crate::meta::{BlobRef, FileMeta};

    let (mut h, dev, body, bid) = uploaded();
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let key = blob_key(&bid).unwrap();
    let held = engine.blob_proofs.ledger[&bid].proof.tuple.clone();
    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch.blob_rows.insert(
        key,
        RowVer {
            version: held.version.clone(),
            hash: Some(held.hash),
            parts: 1,
            size: 12,
        },
    );
    engine.fetch = Some(fetch);
    let entry = engine.state.entries.values().next().expect("a.txt's entry");
    let meta = FileMeta {
        path: "research/c.txt".into(),
        stamp: entry.stamp.clone(),
        base: None,
        size: body.len() as u64,
        blake3: B3::of(&body),
        deflate: false,
        blob: Some(BlobRef {
            id: bid.clone(),
            size: body.len() as u64,
        }),
        ident: None,
        rule: crate::meta::RULE,
    };
    let fkey = h
        .keys
        .key_of("research/c.txt", &crate::model::IdentOf::NoId);
    engine.outstanding = Some(Outstanding::Get(GetSlot::Blob {
        fkey,
        version: v("pointer"),
        meta: Box::new(meta),
    }));
    engine.finish(
        now,
        Done::Remote(Ok(Reply::Object {
            version: v("other"),
            parts: 1,
            body: crate::remote::Body::inline(b"another seal".to_vec()),
        })),
    );
    assert!(
        engine
            .fetch
            .as_ref()
            .is_some_and(|fetch| fetch.mode == FetchMode::Changes && fetch.get_queue.is_empty()),
        "the version check re-routed the fetch"
    );
    assert_eq!(engine.blob_proofs.said.get(&bid), Some(&Stated::Disputed));
    assert_unproven(&h, dev, &bid, "live GET");
}

#[test]
fn a7_c5_a_rejected_first_page_is_observed_at_the_door() {
    let (mut h, dev, _, bid) = uploaded();
    to_feed(&mut h, dev);
    answer_page(&mut h, dev, Err(crate::remote::Fault::CursorExpired));
    let mut listing = false;
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if matches!(step, Step::Io(Io::Remote(RemoteOp::List { .. }))) {
            listing = true;
            break;
        }
        h.run_staged(dev, step);
    }
    assert!(listing, "the restart lists");
    let anchored = h.devices[dev].engine.blob_proofs.anchored;
    answer_page(
        &mut h,
        dev,
        Ok(Reply::Listed {
            items: vec![Listed {
                key: blob_key(&bid).unwrap(),
                version: v("other"),
                size: 12,
                hash: Some(J),
                parts: 1,
            }],
            next: None,
            cursor: None,
        }),
    );
    let engine = &h.devices[dev].engine;
    let fetch = engine.fetch.as_ref().expect("the fetch retries the page");
    assert_eq!(fetch.page_fails, 1, "the fetch rejected the page");
    assert!(
        fetch.blob_rows.is_empty(),
        "the page's rows stay out of the fetch"
    );
    assert!(fetch.listing_cursor.is_none(), "no cursor moved");
    assert_eq!(engine.blob_proofs.anchored, anchored, "no anchor");
    assert_eq!(engine.blob_proofs.said.get(&bid), Some(&Stated::Disputed));
    assert_unproven(&h, dev, &bid, "rejected first page");
}

#[test]
fn b4_b5_revouch_age_clamp_dispute_and_epoch_void() {
    use crate::crypto::ids::{decode_id, encode_id};
    use crate::hist::{ArchiveMarker, HeadEvidence, HistoryKey, archive_digest_ids};
    use crate::model::{B3, DeviceId, ProofEpoch, WallMillis};
    use crate::state::HeadRecord;

    let (mut h, dev, _, bid) = uploaded();
    let epoch = ProofEpoch::parse("epoch-1").unwrap();
    let id = decode_id(&bid).unwrap();
    let peer = DeviceId::parse("peerdeva").unwrap();
    let digest = archive_digest_ids(epoch.as_str(), &BTreeSet::from([id]), |b| {
        assert_eq!(b, encode_id(&id));
        Some(("v1", H))
    })
    .unwrap();

    let base_wall: u64 = 1_767_225_600_000;
    let now = h.at();
    h.gov.sync_wall(now, WallMillis::from_unix_ms(base_wall));
    let engine = &mut h.devices[dev].engine;
    engine.calendar.take(&h.gov);
    engine.proof_epoch = Some(epoch.clone());
    engine.epoch_confirmed = true;
    engine.state.history.live_epoch = Some(epoch.clone());
    engine.blob_proofs.ledger.clear();
    engine.blob_proofs.said.clear();
    engine.blob_proofs.heard.clear();
    engine.blob_proofs.vouched.clear();
    engine.blob_proofs.marker_seen.clear();
    engine.blob_proofs.anchored = false;
    engine.state.history.heads.insert(
        peer.clone(),
        HeadRecord {
            evidence: HeadEvidence {
                scope: engine.keys.rpid.clone(),
                key: HistoryKey::new(peer.clone(), 1).unwrap(),
                tx_id: [1; 16],
                parent: None,
                digest: B3::from_bytes([2; 32]),
            },
            version: v("hv1"),
            archive_complete: true,
            archive_bids: BTreeSet::from([id]),
            row_hash: [5; 32],
            marker: Some(ArchiveMarker {
                digest,
                proved_at: base_wall + 5_000,
            }),
        },
    );

    engine.observe_blob(&bid, Statement::Direct(&v("v1"), Some(H)));
    engine.mark_vouch_stale();
    engine.revouch(now);
    assert!(!engine.blob_proven(&bid, ProofUse::History { now }));

    engine.blob_proofs.anchored = true;
    engine.mark_vouch_stale();
    engine.revouch(now);
    assert!(engine.blob_proven(&bid, ProofUse::History { now }));
    assert!(!engine.blob_proven(&bid, ProofUse::Live));

    let just_under = Millis::from_u64(now.as_u64() + PROOF_MAX_AGE_MS - 1);
    assert!(
        h.devices[dev]
            .engine
            .blob_proven(&bid, ProofUse::History { now: just_under }),
        "still fresh 1 ms before 30 days"
    );
    let at_30d = Millis::from_u64(now.as_u64() + PROOF_MAX_AGE_MS);
    h.gov
        .sync_wall(at_30d, WallMillis::from_unix_ms(base_wall - 86_400_000));
    h.devices[dev].engine.calendar.take(&h.gov);
    assert!(
        !h.devices[dev]
            .engine
            .blob_proven(&bid, ProofUse::History { now: at_30d }),
        "vouched proof expires on elapsed clock despite backward wall step"
    );
    h.devices[dev].engine.mark_vouch_stale();
    h.devices[dev].engine.revouch(at_30d);
    assert!(
        !h.devices[dev]
            .engine
            .blob_proven(&bid, ProofUse::History { now: at_30d }),
        "revouch after a backward wall step preserves the elapsed age floor (M-1)"
    );

    let future_now = Millis::from_u64(at_30d.as_u64() + 1_000);
    h.gov
        .sync_wall(future_now, WallMillis::from_unix_ms(base_wall));
    let engine = &mut h.devices[dev].engine;
    engine.calendar.take(&h.gov);
    engine.blob_proofs.marker_seen.clear();
    engine.state.history.heads.get_mut(&peer).unwrap().marker = Some(ArchiveMarker {
        digest,
        proved_at: base_wall + crate::gov::DAY_MS + 1,
    });
    engine.mark_vouch_stale();
    engine.revouch(future_now);
    assert!(
        !engine.blob_proven(&bid, ProofUse::History { now: future_now }),
        "marker > 1 day in the future vouches for nothing (H-1)"
    );
    engine.state.history.heads.get_mut(&peer).unwrap().marker = Some(ArchiveMarker {
        digest,
        proved_at: base_wall,
    });
    let now = future_now;

    engine.void_blob_statements();
    engine.blob_proofs.ledger.clear();
    engine.observe_blob(&bid, Statement::Contradicts(v("v1"), J));
    engine.observe_blob(&bid, Statement::Direct(&v("v1"), Some(H)));
    assert_eq!(engine.blob_proofs.said.get(&bid), Some(&Stated::Disputed));
    engine.observe_blob(&bid, Statement::Gone);
    assert_eq!(
        engine.blob_proofs.said.get(&bid),
        Some(&Stated::Disputed),
        "Gone does not clear an active dispute (B-1)"
    );
    engine.blob_proofs.anchored = true;
    engine.mark_vouch_stale();
    engine.revouch(now);
    assert!(
        !engine.blob_proven(&bid, ProofUse::History { now }),
        "disputed blob cannot be vouched"
    );

    engine.blob_proofs.said.clear();
    engine.blob_proofs.heard.clear();
    engine.observe_blob(&bid, Statement::Direct(&v("v1"), Some(H)));
    engine.plant_blob_proof_hashed(bid.clone(), v("v1"), H);
    engine.mark_vouch_stale();
    engine.revouch(now);
    assert!(!engine.blob_proofs.vouched.is_empty());
    engine.void_epoch_proofs();
    assert!(engine.blob_proofs.vouched.is_empty(), "B5 clears vouched");
    assert!(engine.blob_proofs.said.is_empty(), "B5 clears statements");
    assert!(
        engine.blob_proofs.heard.is_empty(),
        "B5 clears heard tuples"
    );
    assert!(
        engine.blob_proofs.marker_seen.is_empty(),
        "B5 clears marker age floors"
    );
    assert!(!engine.blob_proofs.anchored, "B5 clears anchor");
    assert!(!engine.blob_proofs.anchor_asked, "B5 resets anchor_asked");
    assert!(
        engine.blob_proofs.ledger.contains_key(&bid),
        "B5 keeps own byte proof in ledger"
    );
}

#[test]
fn r1_abandoned_anchor_listing_forces_incremental_fetch_to_clear_retry() {
    use crate::remote::Fault;

    let bad_page = || {
        Ok(Reply::Listed {
            items: vec![],
            next: None,
            cursor: None,
        })
    };
    for second in [bad_page(), Err(Fault::Lost)] {
        let (mut h, dev) = engine();
        let now = h.at();
        let eng = &mut h.devices[dev].engine;
        eng.state.cursor = Some(crate::model::Cursor::new("c1".into()));
        eng.arm_anchor_relist();
        eng.start_round(now, true);
        let later = Millis::from_u64(now.as_u64() + 100);
        eng.complete_page(later, bad_page(), true);
        assert!(
            eng.page_retry_after.is_some(),
            "first bad page deferred locally"
        );
        eng.complete_page(later, second, true);
        assert!(eng.relist_owed.is_none(), "AnchorProofs dropped on abandon");
        assert!(
            eng.fetch_forced,
            "incremental fetch forced to clear page_retry_after"
        );
        assert!(eng.blob_proofs.anchor_asked, "anchor_asked stays set");
    }
}
