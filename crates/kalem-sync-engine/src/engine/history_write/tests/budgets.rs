use super::faults::{Request, faulted_with, hosted_session, publish_timed};
use super::*;
use crate::hosted::BudgetScope;
use crate::remote::BudgetWait;

fn budget(scope: BudgetScope, wait: u64) -> Fault {
    Fault::Budget {
        scope,
        wait: BudgetWait::from_ms(wait),
    }
}

const PAUSE_MS: u64 = 300_000;

fn waits_for_its_until(request: Request, scope: BudgetScope) {
    let name = format!("{request:?} {scope:?}");
    let (mut h, dev, at) = faulted_with(request, |_| budget(scope, PAUSE_MS));
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None, "{name}: no hold");
    let wake = engine.wake(h.at(), &h.gov);
    assert!(
        wake.is_some_and(|wake| wake.as_u64() <= at + PAUSE_MS),
        "{name}: the wake is armed for the pause's end: {wake:?}"
    );
    if scope != BudgetScope::Writes {
        let puts = h.counts[dev].puts;
        h.write(
            dev,
            "notes/live.md",
            b"A live line.\n".to_vec(),
            crate::model::Origin::Kalem,
        );
        while h.counts[dev].puts == puts && h.at().as_u64() < at + PAUSE_MS - 10_000 {
            h.drive(dev);
            h.advance(5_000);
        }
        assert!(
            h.counts[dev].puts > puts,
            "{name}: live sync pushed inside the pause"
        );
    }
    let (appended, sent) = publish_timed(&mut h, dev);
    assert_eq!(appended.len(), 1, "{name}: one publication");
    let early: Vec<_> = sent
        .iter()
        .filter(|(when, kind)| *kind == request && *when < at + PAUSE_MS)
        .collect();
    assert!(
        early.is_empty(),
        "{name}: sent again inside the pause: {early:?}"
    );
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None, "{name}");
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID), "{name}");
}

#[test]
fn a7_c2_a_large_budget_on_a_create_or_an_append_waits_for_its_until() {
    waits_for_its_until(Request::Create, BudgetScope::Large);
    waits_for_its_until(Request::Append, BudgetScope::Large);
}

#[test]
fn a7_c2_a_file_budget_on_a_create_or_an_append_waits_for_its_until() {
    waits_for_its_until(Request::Create, BudgetScope::File);
    waits_for_its_until(Request::Append, BudgetScope::File);
}

#[test]
fn a7_c2_a_budget_for_another_lane_waits_for_its_until() {
    waits_for_its_until(Request::DependencyRead, BudgetScope::Writes);
    waits_for_its_until(Request::ExactRead, BudgetScope::Writes);
}

#[test]
fn a7_c2_a_far_or_past_until_is_bounded() {
    for (until, from, to) in [
        (2 * crate::gov::DAY_MS, 3_600_000, 3_660_000),
        (0, crate::gov::BACKOFF_MIN_MS, 60_000),
    ] {
        let (mut h, dev, at) = faulted_with(Request::Create, |_| budget(BudgetScope::Large, until));
        let (appended, sent) = publish_timed(&mut h, dev);
        assert_eq!(appended.len(), 1);
        let resend = sent
            .iter()
            .find(|(_, kind)| *kind == Request::Create)
            .expect("the create went again")
            .0;
        assert!(
            (at + from..=at + to).contains(&resend),
            "until {until}: resent {} ms after the fault",
            resend - at
        );
    }
}

#[test]
fn a7_c2_the_handoff_refuses_a_request_inside_its_budget_wait() {
    let (mut h, dev) = hosted_session();
    stage(&mut h, dev);
    let op = append(&mut h, dev);
    let now = h.at();
    let key = super::super::faults::history_op_key(&op).unwrap();
    let engine = &mut h.devices[dev].engine;
    assert!(engine.history_handoff(now, &h.gov, Some(INTERVAL), &op));
    engine.hold_history_key(now, key, BudgetScope::Large, BudgetWait::For(PAUSE_MS));
    assert!(!engine.history_handoff(now, &h.gov, Some(INTERVAL), &op));
}

fn wire_budget(body: &str, at: u64) -> Fault {
    use crate::hosted::{HostedError, Response, map_error};
    let wire = Response::new(
        429,
        vec![("content-type".into(), "application/json".into())],
        body.as_bytes().to_vec(),
    );
    let HostedError::Budget {
        scope, until: said, ..
    } = map_error(&wire)
    else {
        panic!("the codec reads a budget pause: {body}");
    };
    Fault::Budget {
        scope,
        wait: said.map_or(BudgetWait::Unusable, |said| {
            BudgetWait::from_ms(said.as_u64().saturating_sub(at))
        }),
    }
}

pub(super) fn next_request(
    h: &mut Harness,
    dev: usize,
    pick: impl Fn(&RemoteOp) -> bool,
) -> (RemoteOp, u64) {
    for _ in 0..400 {
        let now = h.at();
        if let Some(dep) = h.devices[dev].engine.history_blob_needed(now) {
            let (oid, key) = (dep.oid.to_owned(), dep.key.clone());
            assert!(h.devices[dev].engine.supply_history_blob(
                now,
                &oid,
                &key,
                super::faults::BYTES
            ));
        }
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op)) = &step
            && pick(op)
        {
            return (op.clone(), h.at().as_u64());
        }
        if let Some(Step::Wait(at)) = h.run_staged(dev, step) {
            let now = h.at();
            let gap = at.map_or(60_000, |at| at.as_u64().saturating_sub(now.as_u64()));
            h.advance(gap.clamp(1, 60_000));
        }
    }
    panic!("the request never went again");
}

fn backs_off_twice(request: Request, body: &str) {
    use super::faults::{ORDINARY, governed_fault, kind};
    let name = format!("{request:?} {body}");
    let (mut h, dev, first) = faulted_with(request, |at| {
        wire_budget(&body.replace("UNTIL", &at.to_string()), at)
    });
    let (op, second) = next_request(&mut h, dev, |op| kind(op) == Some(request));
    assert!(
        second >= first + ORDINARY,
        "{name}: sent again {} ms after the first reply, inside the {ORDINARY} ms floor",
        second - first
    );
    let fault = wire_budget(&body.replace("UNTIL", "1"), second);
    governed_fault(&mut h, dev, &op, fault);
    let (appended, sent) = publish_timed(&mut h, dev);
    let third = sent
        .iter()
        .find(|(_, sent)| *sent == request)
        .unwrap_or_else(|| panic!("{name}: the request went again: {sent:?}"))
        .0;
    assert!(
        third >= second + 2 * ORDINARY,
        "{name}: sent again {} ms after the second reply, inside the doubled {} ms floor",
        third - second,
        2 * ORDINARY
    );
    assert_eq!(appended.len(), 1, "{name}: one publication");
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None, "{name}");
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID), "{name}");
}

#[test]
fn a8_c1_a_writes_budget_with_no_usable_until_on_an_append_or_create_backs_off() {
    let writes = r#"{"error":"budget","scope":"writes","until":UNTIL}"#;
    backs_off_twice(Request::Append, writes);
    backs_off_twice(Request::Create, writes);
}

#[test]
fn a8_c1_a_reads_budget_with_no_usable_until_on_a_get_backs_off() {
    let reads = r#"{"error":"budget","scope":"reads","until":UNTIL}"#;
    let download = r#"{"error":"download_budget"}"#;
    for request in [Request::DependencyRead, Request::ExactRead] {
        backs_off_twice(request, reads);
        backs_off_twice(request, download);
    }
}

#[test]
fn a8_c1_a_live_put_with_no_usable_until_backs_off() {
    use super::faults::{ORDINARY, governed_fault, hosted_session};
    let (mut h, dev) = hosted_session();
    h.write(
        dev,
        "notes/live.md",
        b"A live line.\n".to_vec(),
        crate::model::Origin::Kalem,
    );
    let body = r#"{"error":"budget","scope":"writes","until":UNTIL}"#;
    let (op, mut at) = next_request(&mut h, dev, |op| matches!(op, RemoteOp::Put { .. }));
    let RemoteOp::Put { key, .. } = &op else {
        unreachable!()
    };
    let key = key.clone();
    let mut op = op;
    for (repeat, until) in [at.to_string(), "1".to_owned()].into_iter().enumerate() {
        let floor = ORDINARY << repeat;
        governed_fault(
            &mut h,
            dev,
            &op,
            wire_budget(&body.replace("UNTIL", &until), at),
        );
        let (again, when) = next_request(
            &mut h,
            dev,
            |op| matches!(op, RemoteOp::Put { key: sent, .. } if *sent == key),
        );
        assert!(
            when >= at + floor,
            "until {until}: the PUT went again {} ms after the reply, inside the {floor} ms floor",
            when - at
        );
        (op, at) = (again, when);
    }
    let puts = h.counts[dev].puts;
    h.run_staged(dev, Step::Io(Io::Remote(op)));
    assert_eq!(h.counts[dev].puts, puts + 1, "the PUT lands");
}

#[test]
fn a8_fix1_a_live_file_budget_with_no_usable_until_holds_only_its_key() {
    use super::faults::governed_fault;
    let (mut h, dev) = hosted_session();
    h.write(
        dev,
        "notes/held.md",
        b"A held line.\n".to_vec(),
        crate::model::Origin::Kalem,
    );
    let (op, at) = next_request(&mut h, dev, |op| matches!(op, RemoteOp::Put { .. }));
    let RemoteOp::Put { key: held, .. } = &op else {
        unreachable!()
    };
    let held = held.clone();
    let body =
        r#"{"error":"budget","scope":"file","until":1,"key":"KEY"}"#.replace("KEY", held.as_str());
    governed_fault(&mut h, dev, &op, wire_budget(&body, at));
    assert!(h.gov.admits(h.at(), Lane::Writes), "no lane pauses");
    assert!(h.gov.admits(h.at(), Lane::Reads), "no lane pauses");
    assert_eq!(h.gov.wait_until(h.at(), Lane::Writes), None);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    assert_eq!(
        engine.file_hold_end(now, &held),
        Some(Millis::from_u64(at + crate::gov::BACKOFF_MIN_MS)),
        "the key holds, for the shortest backoff"
    );
    assert_eq!(
        engine.poll(now, &h.gov, &mut || 0),
        Step::Wait(Some(Millis::from_u64(at + crate::gov::BACKOFF_MIN_MS))),
        "the next wake is the key's hold"
    );
    engine.hold_file(now, held.clone(), BudgetWait::Unusable);
    let end = now.as_u64() + 2 * crate::gov::BACKOFF_MIN_MS;
    assert_eq!(
        engine.file_hold_end(now, &held),
        Some(Millis::from_u64(end)),
        "it doubles"
    );
    let (again, resent) = next_request(
        &mut h,
        dev,
        |op| matches!(op, RemoteOp::Put { key, .. } if *key == held),
    );
    assert!(resent >= end, "resent {} ms early", end - resent);
    let puts = h.counts[dev].puts;
    h.run_staged(dev, Step::Io(Io::Remote(again)));
    assert_eq!(h.counts[dev].puts, puts + 1, "the held PUT lands");
    assert!(
        h.devices[dev].engine.budget.no_misses(),
        "a success resets the fallback"
    );
}

#[test]
fn t_c5_a_file_pause_on_a_history_create_holds_its_key_for_the_servers_duration() {
    for wait in [1_000, 2 * 3_600_000] {
        let (mut h, dev, at) = faulted_with(Request::Create, |_| budget(BudgetScope::File, wait));
        let wake = h.devices[dev].engine.wake(h.at(), &h.gov);
        assert!(
            wake.is_some_and(|wake| wake.as_u64() <= at + wait),
            "wait {wait}: the wake is armed by the pause's end: {wake:?}"
        );
        if wait > 60_000 {
            let puts = h.counts[dev].puts;
            h.write(
                dev,
                "notes/live.md",
                b"A live line.\n".to_vec(),
                crate::model::Origin::Kalem,
            );
            while h.counts[dev].puts == puts && h.at().as_u64() < at + 60_000 {
                h.drive(dev);
                h.advance(5_000);
            }
            assert!(
                h.counts[dev].puts > puts,
                "an unrelated key goes during the hold"
            );
        }
        let (appended, sent) = publish_timed(&mut h, dev);
        assert_eq!(appended.len(), 1);
        let resend = sent
            .iter()
            .find(|(_, kind)| *kind == Request::Create)
            .expect("the create went again")
            .0;
        assert!(
            (at + wait..=at + wait + 1_000).contains(&resend),
            "wait {wait}: resent {} ms after the fault",
            resend - at
        );
    }
}

#[test]
fn t_c5_a_large_pause_holding_a_big_history_body_wakes_at_its_end() {
    const HOLD: u64 = 60_000;
    let (mut h, dev) = hosted_session();
    let bytes = crate::engine::harness::raw_body(7, 4 << 20);
    let key = stage_with_blob(&mut h, dev, &bytes);
    h.drive(dev);
    let now = h.at();
    assert!(
        h.devices[dev]
            .engine
            .supply_history_blob(now, OID, &key, &bytes)
    );
    let other = RemoteOp::Get {
        key: crate::model::Key::parse(&format!("f/{}", "b".repeat(25) + "a")).unwrap(),
    };
    h.gov.report_remote(
        now,
        &other,
        &Err(budget(BudgetScope::Large, HOLD)),
        &mut || 5,
    );
    let wake = h.devices[dev].engine.wake(now, &h.gov);
    assert!(
        wake.is_some_and(|wake| wake > now && wake.as_u64() <= now.as_u64() + HOLD),
        "a strictly future wake, no later than the pause's end: {wake:?}"
    );
    let puts = h.counts[dev].puts;
    h.write(
        dev,
        "notes/live.md",
        b"A small line.\n".to_vec(),
        crate::model::Origin::Kalem,
    );
    while h.counts[dev].puts == puts && h.at().as_u64() < now.as_u64() + HOLD - 5_000 {
        h.drive(dev);
        h.advance(2_000);
    }
    assert!(
        h.counts[dev].puts > puts,
        "a small write goes during the hold"
    );
    let mut created = None;
    for _ in 0..200 {
        let at = h.at();
        h.devices[dev]
            .engine
            .supply_history_blob(at, OID, &key, &bytes);
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::HistoryBlobCreate { key: sent, .. })) = &step
            && *sent == key
        {
            created = Some(h.at().as_u64());
            break;
        }
        if let Some(Step::Wait(at)) = h.run_staged(dev, step) {
            let gap = at.map_or(5_000, |at| at.as_u64().saturating_sub(h.at().as_u64()));
            h.advance(gap.clamp(1, 5_000));
        }
    }
    let created = created.expect("the large create goes");
    assert!(
        created >= now.as_u64() + HOLD,
        "the large create waits out the pause: sent {} ms after it began",
        created - now.as_u64()
    );
}

#[test]
fn t_fix2_c1_repeated_unusable_file_pauses_on_history_append_back_off_2_4_8s() {
    use super::faults::governed_fault;
    let (mut h, dev) = hosted_session();
    stage_checkpoint(&mut h, dev, false);
    let mut waits = Vec::new();
    let mut append_key = None;
    for _ in 0..3 {
        let (op, at) = next_request(&mut h, dev, |op| {
            matches!(op, RemoteOp::HistoryAppend { .. })
        });
        let key = crate::engine::Engine::history_budget_key(&op).expect("append key");
        append_key = Some(key.clone());
        let fault = Fault::Budget {
            scope: BudgetScope::File,
            wait: crate::remote::BudgetWait::Unusable,
        };
        governed_fault(&mut h, dev, &op, fault);
        let now = h.at();
        let hold = h.devices[dev]
            .engine
            .history_budget_hold(now, &key)
            .expect("unusable File pause holds the append key");
        waits.push(hold.as_u64() - at);
    }
    assert_eq!(
        waits,
        vec![2_000, 4_000, 8_000],
        "unusable File pauses on History append must double 2 s, 4 s, 8 s"
    );
    let key = append_key.expect("append key");
    let now = h.at();
    let standing = now.as_u64() + 600_000;
    h.devices[dev].engine.hold_history_key(
        now,
        key.clone(),
        BudgetScope::File,
        crate::remote::BudgetWait::For(600_000),
    );
    h.devices[dev].engine.hold_history_key(
        now,
        key.clone(),
        BudgetScope::File,
        crate::remote::BudgetWait::Unusable,
    );
    assert_eq!(
        h.devices[dev]
            .engine
            .history_budget_hold(now, &key)
            .map(|m| m.as_u64()),
        Some(standing),
        "shorter unusable fallback must not shorten a longer standing hold"
    );
}
