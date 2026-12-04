use super::*;
use crate::remote::mem::ReceiptLie;

fn next_commit(h: &mut Harness, a: usize) -> RemoteOp {
    for _ in 0..400 {
        match h.poll_step(a) {
            Step::Io(crate::engine::Io::Remote(
                op @ (RemoteOp::Put { .. } | RemoteOp::UploadComplete { .. }),
            )) => return op,
            Step::Wait(Some(at)) => {
                let wait = at.as_u64().saturating_sub(h.at().as_u64()).max(1);
                h.advance(wait);
            }
            Step::Wait(None) => h.ping(a),
            step => {
                let _ = h.run_staged(a, step);
            }
        }
    }
    panic!("no committing live write");
}

fn lie_once(lie: Option<ReceiptLie>, multipart: bool) -> (bool, usize, bool) {
    let mut h = if multipart {
        let mut h = Harness::new(true);
        h.remote.set_single_put_max(400);
        h.remote.set_part_size(100);
        h
    } else {
        Harness::new(true)
    };
    let a = h.add_device(true);
    h.settle();
    let body = if multipart {
        (0..500).map(|n| b"kalem"[n % 5]).collect()
    } else {
        b"the door".to_vec()
    };
    h.write(a, "manuscript/a.md", body, Origin::Kalem);
    let op = next_commit(&mut h, a);
    if let Some(lie) = lie {
        h.remote.lie_in_next_receipt(lie);
    }
    let staged = Step::Io(crate::engine::Io::Remote(op));
    let _ = h.run_staged(a, staged);
    let confirmed = h.devices[a]
        .engine
        .state
        .entries
        .values()
        .any(|entry| !entry.version.as_str().is_empty());
    let sent = h.counts[a].puts + h.counts[a].uploads;
    h.settle();
    let waited = h.counts[a].puts + h.counts[a].uploads == sent;
    for _ in 0..4 {
        h.settle();
        h.advance(60_000);
    }
    h.settle();
    let log = h.remote.write_log();
    assert_eq!(
        log.len(),
        1,
        "the write landed once, and is never written again"
    );
    let entry = h
        .saved_state(a)
        .entries
        .into_values()
        .next()
        .expect("the entry");
    assert_eq!(
        entry.version, log[0].version,
        "the landed version is adopted"
    );
    (confirmed, h.counts[a].puts + h.counts[a].uploads, waited)
}

#[test]
fn b1_a_live_receipt_for_another_key_or_other_bytes_is_a_lost_reply() {
    for multipart in [false, true] {
        let (confirmed, honest_sends, _) = lie_once(None, multipart);
        assert!(confirmed, "control: an honest receipt confirms at once");
        for lie in [
            ReceiptLie::Key,
            ReceiptLie::Hash,
            ReceiptLie::Size,
            ReceiptLie::Parts,
        ] {
            let (confirmed, sends, waited) = lie_once(Some(lie), multipart);
            assert!(
                !confirmed,
                "{lie:?} (multipart {multipart}): a lying receipt confirms nothing"
            );
            assert!(
                sends > honest_sends,
                "{lie:?} (multipart {multipart}): the same write goes again ({sends} vs {honest_sends})"
            );
            assert!(
                waited,
                "{lie:?} (multipart {multipart}): the resend waits out the failure's backoff"
            );
        }
    }
}
