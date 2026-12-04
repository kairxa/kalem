use super::faults::{ORDINARY, Request, faulted_with, kind, publish_timed, recovers};
use super::*;
use crate::hosted::account::{AccountView, account_from_text};
use crate::hosted::{QuotaKind, StopKind};

const ACCOUNT: &str = r#"{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"trial","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"usage":{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}"#;

fn writable() -> AccountView {
    account_from_text(ACCOUNT).expect("the fixture parses")
}

fn idle_an_hour(h: &mut Harness, dev: usize, name: &str) {
    let until = h.at().as_u64() + 3_600_000;
    let mut due_at_once = 0;
    while h.at().as_u64() < until {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op)) = &step
            && let Some(request) = kind(op)
        {
            panic!("{name}: {request:?} sent while the stop stands");
        }
        match h.run_staged(dev, step) {
            Some(Step::Wait(at)) => {
                let now = h.at().as_u64();
                let gap = at.map_or(60_000, |at| at.as_u64().saturating_sub(now));
                due_at_once = if gap == 0 { due_at_once + 1 } else { 0 };
                assert!(due_at_once < 8, "{name}: the engine's wake spins");
                h.advance(gap.clamp(1, 60_000));
            }
            Some(Step::Ask(ask)) => panic!("{name}: unexpected ask {ask:?}"),
            _ => {}
        }
    }
}

fn waits_for_its_event(request: Request, fault: Fault, clear: impl FnOnce(&mut Harness)) {
    let name = format!("{request:?} {fault:?}");
    let (mut h, dev, _) = faulted_with(request, |_| fault);
    assert_eq!(
        h.devices[dev].engine.history_publish_hold(h.at()),
        None,
        "{name}: no hold"
    );
    idle_an_hour(&mut h, dev, &name);
    clear(&mut h);
    let (appended, _) = publish_timed(&mut h, dev);
    assert_eq!(appended.len(), 1, "{name}: one publication");
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_publish_hold(h.at()), None, "{name}");
    assert_eq!(engine.history_confirmed_oid(INTERVAL), Some(OID), "{name}");
    assert!(!engine.has_retry_tap(), "{name}: no Retry tap");
}

fn account_clears(h: &mut Harness) {
    let now = h.at();
    h.gov.note_account(now, &writable(), None);
}

#[test]
fn a7_c3_a_402_on_an_append_waits_for_an_account_that_can_write() {
    waits_for_its_event(
        Request::Append,
        Fault::Stop(StopKind::ReadOnly),
        account_clears,
    );
}

#[test]
fn a7_c3_a_held_read_sends_nothing_until_the_notice_changes() {
    waits_for_its_event(
        Request::DependencyRead,
        Fault::Stop(StopKind::Held),
        account_clears,
    );
}

#[test]
fn a7_c3_a_quota_stop_waits_for_room() {
    waits_for_its_event(
        Request::Create,
        Fault::Quota(QuotaKind::Storage),
        account_clears,
    );
    waits_for_its_event(Request::Append, Fault::Quota(QuotaKind::Objects), |h| {
        h.gov.note_quota_delete(h.at(), None)
    });
}

#[test]
fn a7_c3_a_401_or_426_waits_for_its_own_event() {
    waits_for_its_event(
        Request::ExactRead,
        Fault::Stop(StopKind::Unauthorized),
        |h| h.gov.clear_stop(StopKind::Unauthorized),
    );
    waits_for_its_event(Request::Create, Fault::Stop(StopKind::ClientTooOld), |h| {
        h.gov.clear_stop(StopKind::ClientTooOld)
    });
}

#[test]
fn a7_fix3_quota_vaults_on_an_object_request_backs_off() {
    use crate::hosted::{HostedError, Response, map_error};
    let wire = Response::new(
        507,
        vec![("content-type".into(), "application/json".into())],
        br#"{"error":"quota_vaults"}"#.to_vec(),
    );
    let HostedError::Quota(kind) = map_error(&wire).for_objects() else {
        panic!("the codec reads a quota stop");
    };
    assert_eq!(kind, QuotaKind::Vaults);
    for request in [
        Request::Append,
        Request::Create,
        Request::DependencyRead,
        Request::ExactRead,
    ] {
        recovers(request, Fault::Quota(kind), ORDINARY);
    }
}
