use super::*;
use crate::hist::{HISTORY_TRIAL_SEALED_MAX, writer_sealed_allowance};

fn wide_coverage(paths: usize) -> Coverage {
    let mut state = 0x2545_f491_u32;
    let mut letter = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        char::from(b'a' + u8::try_from(state % 26).unwrap())
    };
    let omitted = (0..paths)
        .map(|n| {
            let name: String = (0..120).map(|_| letter()).collect();
            (
                format!("notes/{n:06}-{name}.md"),
                crate::hist::Omission::Excluded,
            )
        })
        .collect();
    Coverage {
        file_max: 5_000_000,
        omitted,
        unknown: Default::default(),
    }
}

#[test]
fn a7_c7_a_paid_full_between_the_allowances_publishes_after_a_restart() {
    let (mut h, dev) = session();
    let now = h.at();
    let checkpoint = HistoryCheckpoint {
        oid: OID,
        time: 2,
        reason: "manual",
        title: None,
        after_gap: false,
        restart: false,
        trial: false,
        cut: HistoryCut {
            archive: Default::default(),
            witnesses: Default::default(),
            coverage: wide_coverage(48_000),
        },
        blob_sizes: &[],
    };
    assert!(
        h.devices[dev]
            .engine
            .stage_history(now, checkpoint)
            .expect("the paid allowance fits it")
    );
    let step = h.poll_step(dev);
    assert!(
        matches!(step, Step::Persist { .. }),
        "the staging is saved first"
    );
    h.run_staged(dev, step);
    let staged = h.saved_state(dev).history.outbox.unwrap();
    assert_eq!(staged.trial, Some(false));
    let sealed = staged
        .seal_candidate(&h.devices[dev].engine.keys, None)
        .unwrap()
        .bytes()
        .len();
    let single = usize::try_from(h.devices[dev].engine.caps.single_put_max).unwrap();
    assert!(
        sealed > writer_sealed_allowance(true, single)
            && sealed <= writer_sealed_allowance(false, single),
        "the full's seal ({sealed} bytes) is between the trial ({HISTORY_TRIAL_SEALED_MAX}) and paid allowances"
    );
    assert!(staged.meta.full, "a first version is a full");

    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    raise_floor(&mut h, dev, 1);
    let mut key = None;
    for _ in 0..64 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::HistoryAppend { key: sent, .. })) = &step {
            key = Some(sent.clone());
            break;
        }
        let hold = h.devices[dev].engine.history_publish_hold(h.at());
        assert_eq!(hold, None, "the restage held");
        if let Some(wait) = h.run_staged(dev, step) {
            advance_history_wait(&mut h, wait);
        }
    }
    let key = key.expect("the restage's append");
    assert!(key > staged.meta.key, "restaged over the risen floor");
    let engine = &h.devices[dev].engine;
    assert_eq!(
        engine.history_publish_hold(h.at()),
        None,
        "no Preflight hold"
    );
    let replacement = h.saved_state(dev).history.outbox.unwrap();
    assert_eq!(
        replacement.trial,
        Some(false),
        "the saved plan, not a guess"
    );
    let appended = publish_through_from(&mut h, dev);
    assert_eq!(appended, 1, "one publication");
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None);
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID));
    assert!(!engine.has_retry_tap());
}

fn publish_through_from(h: &mut Harness, dev: usize) -> usize {
    let Some(Outstanding::HistoryWrite(RemoteOp::HistoryAppend { key, body, .. })) =
        h.devices[dev].engine.outstanding.clone()
    else {
        panic!("the append is outstanding")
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
    1 + publish_through(h, dev, None).len()
}

#[test]
fn a7_fix4_a_malformed_or_newer_trial_reads_as_absent() {
    for shape in [
        serde_json::json!("paid"),
        serde_json::json!({"plan": "paid"}),
        serde_json::json!(1),
    ] {
        let (mut h, dev) = session();
        stage(&mut h, dev);
        let mut image: serde_json::Value = serde_json::from_slice(&h.saved[dev].0).unwrap();
        let outbox = &mut image["historyRead"]["outbox"];
        assert_eq!(
            outbox["trial"],
            serde_json::json!(true),
            "the plan is saved"
        );
        outbox["trial"] = shape.clone();
        let bytes = image.to_string().into_bytes();
        let state = SyncState::parse(&bytes).unwrap_or_else(|_| panic!("{shape}: not corrupt"));
        let intent = state.history.outbox.expect("the intent stands");
        assert_eq!(intent.trial, None, "{shape}: no plan");
        h.saved[dev].0 = bytes;
        h.crash(dev);
        h.devices[dev].engine.set_history_interval(Some(INTERVAL));
        let appended = publish_through(&mut h, dev, None);
        assert_eq!(appended.len(), 1, "{shape}: one publication");
        assert_eq!(h.saved_state(dev).history.published.unwrap().count, 1);
    }
}

fn staged_trial(paths: usize) -> Option<(Harness, usize)> {
    let (mut h, dev) = session();
    let now = h.at();
    let checkpoint = HistoryCheckpoint {
        oid: OID,
        time: 2,
        reason: "manual",
        title: None,
        after_gap: false,
        restart: false,
        trial: true,
        cut: HistoryCut {
            archive: Default::default(),
            witnesses: Default::default(),
            coverage: wide_coverage(paths),
        },
        blob_sizes: &[],
    };
    let staged = h.devices[dev].engine.stage_history(now, checkpoint);
    matches!(staged, Ok(true)).then_some((h, dev))
}

#[test]
fn a8_c7_a_trial_restage_past_the_trial_allowance_holds_on_preflight() {
    let (mut fits, mut over) = (0, 60_000);
    assert!(staged_trial(over).is_none(), "the upper bound is over");
    while over - fits > 500 {
        let mid = (fits + over) / 2;
        if staged_trial(mid).is_some() {
            fits = mid;
        } else {
            over = mid;
        }
    }
    let (mut h, dev) = staged_trial(fits).expect("it fits");
    let step = h.poll_step(dev);
    assert!(matches!(step, Step::Persist { .. }), "the staging is saved");
    h.run_staged(dev, step);
    let staged = h.saved_state(dev).history.outbox.unwrap();
    assert_eq!(staged.trial, Some(true));
    let single = usize::try_from(h.devices[dev].engine.caps.single_put_max).unwrap();
    let sealed = staged
        .seal_candidate(&h.devices[dev].engine.keys, None)
        .unwrap()
        .bytes()
        .len();
    assert!(sealed <= writer_sealed_allowance(true, single));
    assert!(sealed + 1_000_000 < writer_sealed_allowance(false, single));

    h.crash(dev);
    h.devices[dev].engine.set_history_interval(Some(INTERVAL));
    let engine = &mut h.devices[dev].engine;
    let stamp = Stamp {
        counter: 1,
        device: engine.state.device.clone(),
    };
    engine.state.lease = 2;
    for n in 0..8_000u32 {
        let mut id = [0u8; 16];
        id[..4].copy_from_slice(&n.to_le_bytes());
        id[4..8].copy_from_slice(&n.wrapping_mul(0x9e37_79b9).to_le_bytes());
        id[8..12].copy_from_slice(&n.wrapping_mul(0x85eb_ca6b).to_le_bytes());
        id[12..].copy_from_slice(&n.wrapping_mul(0xc2b2_ae35).to_le_bytes());
        let key = Key::parse(&format!("f/{}", crate::crypto::ids::encode_id(&id))).unwrap();
        engine.observe_live(&key, &stamp, true);
    }
    for _ in 0..64 {
        let step = h.poll_step(dev);
        assert!(
            !matches!(step, Step::Io(Io::Remote(RemoteOp::HistoryAppend { .. }))),
            "the restage went out on the paid allowance"
        );
        if h.devices[dev].engine.history_publish_hold(h.at()) == Some(HistoryPublishHold::Preflight)
        {
            break;
        }
        if let Some(wait) = h.run_staged(dev, step) {
            advance_history_wait(&mut h, wait);
        }
    }
    let engine = &h.devices[dev].engine;
    assert_eq!(
        engine.history_publish_hold(h.at()),
        Some(HistoryPublishHold::Preflight),
        "the trial allowance holds the restage"
    );
    assert!(!engine.has_retry_tap());
}
