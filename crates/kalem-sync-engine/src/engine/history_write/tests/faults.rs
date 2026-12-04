use super::*;
use crate::gov::Policy;

pub(super) const BYTES: &[u8] = b"archive dependency";

fn floor_jitter() -> u64 {
    0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Request {
    Append,
    Create,
    DependencyRead,
    ExactRead,
}

pub(super) fn kind(op: &RemoteOp) -> Option<Request> {
    match op {
        RemoteOp::HistoryAppend { .. } => Some(Request::Append),
        RemoteOp::HistoryBlobCreate { .. } => Some(Request::Create),
        RemoteOp::Get { key } if key.is_blob() => Some(Request::DependencyRead),
        RemoteOp::Get { key } if key.as_str().starts_with("h/") => Some(Request::ExactRead),
        _ => None,
    }
}

pub(super) fn governed_reply(
    h: &mut Harness,
    dev: usize,
    op: &RemoteOp,
    result: Result<Reply, Fault>,
) -> u64 {
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let judged = engine.judge_remote(RemoteResult {
        account_stamp: None,
        epoch: engine.proof_epoch.clone(),
        charged: 0,
        result,
        budget_key: None,
    });
    h.gov.report_judged(now, op, &judged, &mut floor_jitter);
    assert!(engine.finish_judged(now, judged));
    now.as_u64()
}

pub(super) fn governed_fault(h: &mut Harness, dev: usize, op: &RemoteOp, fault: Fault) -> u64 {
    governed_reply(h, dev, op, Err(fault))
}

pub(super) fn hosted_session() -> (Harness, usize) {
    let (mut h, dev) = session();
    h.gov = Governor::with_policy(Policy::Hosted);
    (h, dev)
}

fn faulted(request: Request, fault: &Fault) -> (Harness, usize, u64) {
    faulted_with(request, |_| match fault {
        Fault::Budget { scope, .. } => Fault::Budget {
            scope: *scope,
            wait: crate::remote::BudgetWait::For(30_000),
        },
        other => other.clone(),
    })
}

pub(super) fn faulted_with(
    request: Request,
    fault: impl FnOnce(u64) -> Fault,
) -> (Harness, usize, u64) {
    let (mut h, dev) = hosted_session();
    let op = match request {
        Request::Append | Request::ExactRead => {
            stage(&mut h, dev);
            let op = append(&mut h, dev);
            if request == Request::Append {
                op
            } else {
                governed_fault(&mut h, dev, &op, Fault::Lost);
                next_exact_read(&mut h, dev)
            }
        }
        Request::Create | Request::DependencyRead => {
            let key = stage_with_blob(&mut h, dev, BYTES);
            h.drive(dev);
            let now = h.at();
            assert!(
                h.devices[dev]
                    .engine
                    .supply_history_blob(now, OID, &key, BYTES)
            );
            let op = next_blob_op(&mut h, dev, &key);
            assert!(matches!(op, RemoteOp::HistoryBlobCreate { .. }));
            if request == Request::Create {
                op
            } else {
                governed_fault(&mut h, dev, &op, Fault::Lost);
                let op = next_blob_op(&mut h, dev, &key);
                assert!(matches!(op, RemoteOp::Get { .. }));
                op
            }
        }
    };
    let fault = fault(h.at().as_u64());
    let at = governed_fault(&mut h, dev, &op, fault);
    (h, dev, at)
}

pub(super) fn publish_timed(h: &mut Harness, dev: usize) -> (Vec<HistoryKey>, Vec<(u64, Request)>) {
    let mut appended = Vec::new();
    let mut sent = Vec::new();
    for _ in 0..400 {
        if h.saved_state(dev).history.outbox.is_none() {
            return (appended, sent);
        }
        let now = h.at();
        if let Some(dep) = h.devices[dev].engine.history_blob_needed(now) {
            let (oid, key) = (dep.oid.to_owned(), dep.key.clone());
            assert!(
                h.devices[dev]
                    .engine
                    .supply_history_blob(now, &oid, &key, BYTES)
            );
        }
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op)) = &step
            && let Some(request) = kind(op)
        {
            sent.push((h.at().as_u64(), request));
        }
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

pub(super) fn recovers(request: Request, fault: Fault, backoff: u64) {
    let name = format!("{request:?} {fault:?}");
    let (mut h, dev, at) = faulted(request, &fault);
    assert_eq!(
        h.devices[dev].engine.history_publish_hold(h.at()),
        None,
        "{name}: no hold"
    );
    let (appended, sent) = publish_timed(&mut h, dev);
    assert_eq!(appended.len(), 1, "{name}: one publication");
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None, "{name}");
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID), "{name}");
    assert!(!engine.has_retry_tap(), "{name}: no Retry tap");
    let resend = sent
        .iter()
        .find(|(_, sent)| *sent == request)
        .unwrap_or_else(|| panic!("{name}: the request went again: {sent:?}"));
    assert!(
        resend.0 >= at + backoff,
        "{name}: sent again {} ms after the fault, inside the {backoff} ms backoff",
        resend.0 - at
    );
}

pub(super) const ORDINARY: u64 = 1_600;
const EDGE: u64 = 48_000;

fn transient_faults() -> [(Fault, u64); 9] {
    [
        (Fault::Refused(500), ORDINARY),
        (Fault::Refused(503), ORDINARY),
        (Fault::Refused(429), ORDINARY),
        (Fault::Edge, EDGE),
        (Fault::Cancelled, 0),
        (Fault::Lost, ORDINARY),
        (
            Fault::Busy {
                retry_after: Some(2),
            },
            ORDINARY,
        ),
        (Fault::UnusableResponse, ORDINARY),
        (
            Fault::Budget {
                scope: crate::hosted::BudgetScope::Reads,
                wait: crate::remote::BudgetWait::Unusable,
            },
            30_000,
        ),
    ]
}

fn every_transient_fault_recovers(request: Request) {
    for (fault, backoff) in transient_faults() {
        let fault = match fault {
            Fault::Budget { wait, .. } => Fault::Budget {
                scope: match request {
                    Request::Append | Request::Create => crate::hosted::BudgetScope::Writes,
                    Request::DependencyRead | Request::ExactRead => {
                        crate::hosted::BudgetScope::Reads
                    }
                },
                wait,
            },
            other => other,
        };
        recovers(request, fault, backoff);
    }
}

#[test]
fn a7_c1_an_append_recovers_from_every_transient_fault() {
    every_transient_fault_recovers(Request::Append);
}

#[test]
fn a7_c1_a_create_recovers_from_every_transient_fault() {
    every_transient_fault_recovers(Request::Create);
}

#[test]
fn a7_c1_a_dependency_read_recovers_from_every_transient_fault() {
    every_transient_fault_recovers(Request::DependencyRead);
}

#[test]
fn a7_c1_an_exact_read_recovers_from_every_transient_fault() {
    every_transient_fault_recovers(Request::ExactRead);
    recovers(Request::ExactRead, Fault::Refused(200), ORDINARY);
}

#[test]
fn a7_c1_the_classifier_decides_every_history_fault() {
    use super::super::faults::{FaultAction, HistoryRequest, history_fault_action};
    let key = blob_key(&bid(&crate::engine::harness::vault_keys().blob, BYTES))
        .expect("a canonical blob key");
    let requests = [
        ("append", HistoryRequest::Append { key: &key }),
        (
            "create",
            HistoryRequest::Create {
                key: &key,
                sent: ([0; 32], 1, 1),
            },
        ),
        ("read", HistoryRequest::DependencyRead { key: &key }),
        ("exact", HistoryRequest::ExactRead { key: &key }),
    ];
    use crate::hosted::BudgetScope::{File, Large, Reads, Writes};
    use FaultAction::{Hold, Recheck, Resend, ResendOnce, WaitRound, WaitStop, WaitUntil};
    let until = crate::remote::BudgetWait::Unusable;
    let scoped = |scope| Fault::Budget { scope, wait: until };
    let (reads, large, file) = (
        scoped(crate::hosted::BudgetScope::Reads),
        scoped(crate::hosted::BudgetScope::Large),
        scoped(crate::hosted::BudgetScope::File),
    );
    let budget = Fault::Budget {
        scope: crate::hosted::BudgetScope::Writes,
        wait: crate::remote::BudgetWait::Unusable,
    };
    let busy = Fault::Busy { retry_after: None };
    let stops = [
        Fault::Stop(crate::hosted::StopKind::ReadOnly),
        Fault::Stop(crate::hosted::StopKind::Held),
        Fault::Stop(crate::hosted::StopKind::Unauthorized),
        Fault::Stop(crate::hosted::StopKind::ClientTooOld),
        Fault::Quota(crate::hosted::QuotaKind::Storage),
        Fault::Quota(crate::hosted::QuotaKind::Objects),
    ];
    for fault in &stops {
        assert!(Governor::records_stop(fault), "{fault:?}");
        for (name, request) in &requests {
            assert_eq!(
                history_fault_action(request, fault),
                WaitStop,
                "{name} {fault:?}"
            );
        }
    }
    let vaults = Fault::Quota(crate::hosted::QuotaKind::Vaults);
    assert!(!Governor::records_stop(&vaults));
    let table: [(&Fault, [FaultAction; 4]); 17] = [
        (&vaults, [Recheck, Recheck, Resend, Resend]),
        (&Fault::Lost, [Recheck, Recheck, Resend, Resend]),
        (&Fault::Cancelled, [Recheck, Recheck, Resend, Resend]),
        (&Fault::Edge, [Recheck, Recheck, Resend, Resend]),
        (&Fault::UnusableResponse, [Recheck, Recheck, Resend, Resend]),
        (&busy, [Recheck, Resend, Resend, Resend]),
        (
            &budget,
            [
                Resend,
                Resend,
                WaitUntil(Writes, until),
                WaitUntil(Writes, until),
            ],
        ),
        (
            &reads,
            [
                WaitUntil(Reads, until),
                WaitUntil(Reads, until),
                Resend,
                Resend,
            ],
        ),
        (&large, [WaitUntil(Large, until); 4]),
        (&file, [WaitUntil(File, until); 4]),
        (&Fault::Refused(500), [Recheck, Recheck, Resend, Resend]),
        (&Fault::Refused(599), [Recheck, Recheck, Resend, Resend]),
        (&Fault::Refused(429), [Recheck, Resend, Resend, Resend]),
        (&Fault::Refused(200), [Hold, Hold, WaitRound, Resend]),
        (&Fault::Refused(409), [Hold, Hold, Hold, Hold]),
        (
            &Fault::NoResend {
                status: 413,
                max: None,
            },
            [Hold, Hold, Hold, Hold],
        ),
        (&Fault::HashMismatch, [ResendOnce, ResendOnce, Hold, Hold]),
    ];
    for (fault, actions) in table {
        for ((name, request), action) in requests.iter().zip(actions) {
            assert_eq!(
                history_fault_action(request, fault),
                action,
                "{name} {fault:?}"
            );
        }
    }
}

#[test]
fn a8_c3_a_hash_mismatch_on_a_write_is_sent_again_once() {
    for request in [Request::Append, Request::Create] {
        recovers(request, Fault::HashMismatch, ORDINARY);
    }
}

#[test]
fn a8_c3_a_second_hash_mismatch_of_the_same_key_holds() {
    for request in [Request::Append, Request::Create] {
        let (mut h, dev, _) = faulted(request, &Fault::HashMismatch);
        assert_eq!(
            h.devices[dev].engine.history_publish_hold(h.at()),
            None,
            "{request:?}: one mismatch holds nothing"
        );
        let (op, _) = super::budgets::next_request(&mut h, dev, |op| kind(op) == Some(request));
        governed_fault(&mut h, dev, &op, Fault::HashMismatch);
        let engine = &h.devices[dev].engine;
        assert_eq!(
            engine.history_publish_hold(h.at()),
            Some(HistoryPublishHold::Conflict),
            "{request:?}: the second mismatch of the key holds"
        );
        assert_eq!(engine.history_pending_oid(), Some(OID), "{request:?}");
        assert!(
            h.saved_state(dev).history.published.is_none(),
            "{request:?}"
        );
    }
}

fn stage_again_naming_the_blob(h: &mut Harness, dev: usize, oid: &str) -> Key {
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let path = "notes/archive.md";
    let (row, size) = engine
        .history_archive_row(path, &crate::model::IdentOf::Out, BYTES)
        .unwrap();
    let key = row.blob.clone();
    assert!(
        engine
            .stage_history(
                now,
                HistoryCheckpoint {
                    oid,
                    time: 3,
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
    key
}

#[test]
fn a8_fix5_a_hash_retry_is_per_episode() {
    const SECOND: &str = "1123456789abcdef0123456789abcdef01234567";
    let (mut h, dev, _) = faulted(Request::Create, &Fault::HashMismatch);
    let (appended, _) = publish_timed(&mut h, dev);
    assert_eq!(appended.len(), 1, "the first version is published");
    let engine = &h.devices[dev].engine;
    assert!(
        engine.history_write.hash_resent.is_empty(),
        "the confirmed blob and checkpoint retire their marks"
    );
    h.advance(crate::engine::blob_proof::PROOF_MAX_AGE_MS + 60_000);
    let key = stage_again_naming_the_blob(&mut h, dev, SECOND);
    assert!(h.remote.server_delete(&key), "the server loses the blob");
    let op = loop {
        let (op, _) = super::budgets::next_request(
            &mut h,
            dev,
            |op| matches!(op, RemoteOp::Get { key: k } | RemoteOp::HistoryBlobCreate { key: k, .. } if *k == key),
        );
        if matches!(op, RemoteOp::HistoryBlobCreate { .. }) {
            break op;
        }
        governed_fault(&mut h, dev, &op, Fault::NotFound);
    };
    governed_fault(&mut h, dev, &op, Fault::HashMismatch);
    assert_eq!(
        h.devices[dev].engine.history_publish_hold(h.at()),
        None,
        "the second episode's first refusal holds nothing"
    );
    let (appended, _) = publish_timed(&mut h, dev);
    assert_eq!(appended.len(), 1, "the second version is published");
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None);
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(SECOND));
    assert_eq!(h.saved_state(dev).history.published.unwrap().count, 2);

    let (mut h, dev, _) = faulted(Request::Create, &Fault::HashMismatch);
    let (op, _) = super::budgets::next_request(&mut h, dev, |op| kind(op) == Some(Request::Create));
    governed_fault(&mut h, dev, &op, Fault::Lost);
    assert!(
        !h.devices[dev].engine.history_write.hash_resent.is_empty(),
        "an ambiguous outcome keeps the mark"
    );
    let (op, _) = super::budgets::next_request(&mut h, dev, |op| {
        matches!(op, RemoteOp::HistoryBlobCreate { .. })
    });
    governed_fault(&mut h, dev, &op, Fault::HashMismatch);
    assert_eq!(
        h.devices[dev].engine.history_publish_hold(h.at()),
        Some(HistoryPublishHold::Conflict),
        "the episode's second refusal holds"
    );
}

#[test]
fn a8_fix2_c4_a_completed_append_retires_its_own_hash_mark() {
    let (mut h, dev, _) = faulted(Request::Append, &Fault::HashMismatch);
    let marked: Vec<Key> = h.devices[dev]
        .engine
        .history_write
        .hash_resent
        .iter()
        .cloned()
        .collect();
    assert_eq!(marked.len(), 1, "the append's key carries the one mark");
    let (appended, _) = publish_timed(&mut h, dev);
    assert_eq!(appended.len(), 1, "the version is published");
    assert!(
        !h.devices[dev]
            .engine
            .history_write
            .hash_resent
            .contains(&marked[0]),
        "the completed append's mark is gone"
    );
}
