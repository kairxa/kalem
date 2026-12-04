use super::faults::{BYTES, ORDINARY, Request, governed_reply, hosted_session, publish_timed};
use super::*;
use crate::model::Lane;

fn waits_out_the_backoff(h: &mut Harness, dev: usize, at: u64, name: &str) -> Vec<(u64, Request)> {
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None, "{name}: no hold");
    let (appended, sent) = publish_timed(h, dev);
    let early: Vec<_> = sent
        .iter()
        .filter(|(when, _)| *when < at + ORDINARY)
        .collect();
    assert!(
        early.is_empty(),
        "{name}: History went again inside the failure backoff: {early:?}"
    );
    assert_eq!(appended.len(), 1, "{name}: one publication");
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None, "{name}");
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID), "{name}");
    assert!(!engine.has_retry_tap(), "{name}: no Retry tap");
    sent
}

#[test]
fn a7_c4_a_lying_append_receipt_waits_out_the_failure_backoff() {
    for lie in RECEIPT_LIES {
        let name = format!("{lie:?}");
        let (mut h, dev) = hosted_session();
        stage(&mut h, dev);
        let op = append(&mut h, dev);
        let RemoteOp::HistoryAppend { key, body, .. } = &op else {
            unreachable!()
        };
        let wire = Key::parse_remote(&key.wire_key()).unwrap();
        let reply = lie_about(wire, body, Some(lie));
        let at = governed_reply(&mut h, dev, &op, Ok(reply));
        assert!(
            !h.gov.admits(h.at(), Lane::Writes),
            "{name}: the governor heard a failure and backs the writes off"
        );
        let sent = waits_out_the_backoff(&mut h, dev, at, &name);
        assert!(
            sent.iter().any(|(_, sent)| *sent == Request::Append),
            "{name}: the same tip went again: {sent:?}"
        );
    }
}

#[test]
fn a7_c4_a_lying_create_receipt_waits_out_the_failure_backoff() {
    for lie in RECEIPT_LIES {
        let name = format!("{lie:?}");
        let (mut h, dev) = hosted_session();
        let key = stage_with_blob(&mut h, dev, BYTES);
        h.drive(dev);
        let now = h.at();
        assert!(
            h.devices[dev]
                .engine
                .supply_history_blob(now, OID, &key, BYTES)
        );
        h.remote.lie_in_next_receipt(lie);
        let creates = h.counts[dev].puts;
        let mut at = None;
        for _ in 0..64 {
            h.step(dev);
            if h.counts[dev].puts > creates {
                at = Some(h.at().as_u64());
                break;
            }
        }
        let at = at.expect("the create went");
        assert!(
            !h.gov.admits(h.at(), Lane::Writes),
            "{name}: the governor heard a failure and backs the writes off"
        );
        let sent = waits_out_the_backoff(&mut h, dev, at, &name);
        assert!(
            sent.iter()
                .any(|(_, sent)| *sent == Request::DependencyRead),
            "{name}: the key was read back: {sent:?}"
        );
    }
}

#[test]
fn a7_c4_a_cancelled_write_stays_neutral() {
    let (mut h, dev) = hosted_session();
    stage(&mut h, dev);
    let op = append(&mut h, dev);
    let at = governed_reply(&mut h, dev, &op, Err(Fault::Cancelled));
    assert!(h.gov.admits(h.at(), Lane::Writes), "no backoff");
    assert!(h.gov.admits(h.at(), Lane::Reads), "no backoff");
    let (appended, sent) = publish_timed(&mut h, dev);
    assert_eq!(appended.len(), 1);
    let recheck = sent
        .iter()
        .find(|(_, sent)| *sent == Request::ExactRead)
        .expect("the exact key is read back");
    assert!(
        recheck.0 < at + ORDINARY,
        "the recheck waited {} ms, a failure's backoff",
        recheck.0 - at
    );
}
