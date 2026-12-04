use super::*;

fn date(at: Millis) -> crate::model::WallMillis {
    crate::model::WallMillis::from_unix_ms(at.as_u64())
}

fn at(ms: u64) -> Millis {
    Millis::from_u64(ms)
}

fn mid() -> impl FnMut() -> u64 {
    || 20
}

#[test]
fn wait_until_abort_returns_finite_wait_under_write_stops() {
    for stop in [StopKind::ReadOnly, StopKind::Held] {
        let mut gov = Governor::with_policy(Policy::Hosted);
        gov.set_stop(stop);
        gov.report(
            at(0),
            Outcome::JsonError {
                lane: Lane::Writes,
                retry_after: None,
            },
            &mut mid(),
        );
        assert!(!gov.admits_abort(at(0)));
        let wake = gov.wait_until_abort(at(0)).expect("abort has a timed wake");
        assert!(gov.admits_abort(wake));
        assert!(!gov.admits(wake, Lane::Writes));
        for hard_stop in [StopKind::Unauthorized, StopKind::ClientTooOld] {
            let mut stopped = gov.clone();
            stopped.set_stop(hard_stop);
            assert_eq!(stopped.wait_until_abort(at(0)), None);
        }
    }
}

#[test]
fn backoff_trace_reports_changes_and_reconnect_decisions() {
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let shared = SharedGovernor::with_policy(Policy::Hosted)
        .with_trace(|line| LOG.lock().unwrap().push(line.to_string()));
    let mut gov = shared.lock();
    gov.report(at(10), Outcome::Network { lane: Lane::Writes }, &mut mid());
    gov.report(at(11), Outcome::Neutral { lane: Lane::Writes }, &mut mid());
    gov.network_restored(at(20));
    gov.network_restored(at(21));
    gov.report(at(22), Outcome::Success { lane: Lane::Writes }, &mut mid());
    assert_eq!(
        *LOG.lock().unwrap(),
        [
            "backoff lane=reads level=0 wait=2000ms",
            "backoff lane=writes level=1 wait=2000ms",
            "early retry lane=reads granted reason=network wait",
            "early retry lane=writes granted reason=network wait",
            "early retry lane=reads refused reason=cooldown",
            "early retry lane=writes refused reason=cooldown",
            "backoff lane=writes level=0 wait=0ms",
        ]
    );
}

#[test]
fn mixed_network_losses_escalate_only_the_admitting_class() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let put = put_op();
    for (second, account) in [
        (0, true),
        (2, true),
        (4, false),
        (6, true),
        (9, false),
        (14, true),
        (20, false),
        (30, true),
        (44, false),
        (62, true),
        (149, true),
    ] {
        let now = at(second * 1_000);
        if account {
            assert!(gov.admits_account(now, AccountCall::Token), "{second}s");
            gov.report_account(now, AccountOutcome::Network, &mut mid());
        } else {
            assert!(gov.admits(now, Lane::Writes), "{second}s");
            gov.report_remote(now, &put, &Err(Fault::Lost), &mut mid());
        }
    }
    let restored = at(150_000);
    assert_eq!(gov.wait_until(restored, Lane::Writes), Some(at(151_000)));
    assert_eq!(gov.wait_until(restored, Lane::Reads), Some(at(151_000)));
    assert_eq!(
        gov.writes.failures, 5,
        "four owned failures after the base pause"
    );
    assert_eq!(gov.reads.failures, 0);
    assert_eq!(gov.account.failures, 7);
    assert_eq!(
        gov.wait_until_account(restored, AccountCall::Poll),
        Some(at(277_000))
    );
    assert!(gov.network_restored(restored));
    assert!(gov.admits(restored, Lane::Writes));
    assert!(!gov.admits_account(restored, AccountCall::Poll));
    gov.report_remote(restored, &put, &Err(Fault::Lost), &mut mid());
    assert_eq!(gov.wait_until(restored, Lane::Writes), Some(at(214_000)));
    assert_eq!(gov.wait_until(restored, Lane::Reads), Some(at(214_000)));
    assert_eq!(
        gov.reads.failures, 0,
        "the read wait carries no write history"
    );
    assert!(gov.retry(restored));
    assert!(gov.admits(restored, Lane::Writes));
    assert!(gov.admits_account(restored, AccountCall::Poll));
    gov.report(
        restored,
        Outcome::Success { lane: Lane::Writes },
        &mut mid(),
    );
    assert_eq!(gov.writes.failures, 0);
}

#[test]
fn reconnect_grants_one_request_per_lane_and_preserves_backoff_history() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    for _ in 0..8 {
        gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut mid());
    }
    gov.report_account(at(19_000), AccountOutcome::Network, &mut mid());
    let edge = at(20_000);
    assert_eq!(gov.wait_until(edge, Lane::Reads), Some(at(256_000)));
    assert_eq!(gov.wait_until(edge, Lane::Writes), Some(at(256_000)));
    assert!(gov.network_restored(edge));
    assert!(gov.admits(edge, Lane::Reads));
    assert!(gov.admits(edge, Lane::Writes));
    assert!(!gov.admits_account(edge, AccountCall::Poll));

    gov.report(edge, Outcome::Neutral { lane: Lane::Reads }, &mut mid());
    assert!(
        !gov.admits(edge, Lane::Reads),
        "one request used the read credit"
    );
    assert!(gov.admits(edge, Lane::Writes));
    gov.report_remote(edge, &put_op(), &Err(Fault::Lost), &mut mid());
    assert_eq!(gov.wait_until(edge, Lane::Writes), Some(at(532_000)));
    assert!(!gov.network_restored(at(79_999)));
    assert!(gov.network_restored(at(80_000)));

    gov.report(
        at(80_000),
        Outcome::Success { lane: Lane::Writes },
        &mut mid(),
    );
    assert_eq!(gov.wait_until(at(80_000), Lane::Writes), None);
    gov.report(
        at(80_000),
        Outcome::Network { lane: Lane::Writes },
        &mut mid(),
    );
    assert_eq!(gov.wait_until(at(80_000), Lane::Writes), Some(at(82_000)));
    gov.network_restored(at(80_001));
    assert!(
        !gov.admits(at(80_001), Lane::Writes),
        "success keeps the write cooldown"
    );
}

#[test]
fn reconnect_keeps_server_waits_and_the_day_cap() {
    for fault in [
        Fault::Busy {
            retry_after: Some(240),
        },
        Fault::Refused(500),
        Fault::UnusableResponse,
        Fault::Edge,
        Fault::Budget {
            scope: BudgetScope::Reads,
            wait: BudgetWait::For(239_990),
        },
    ] {
        let mut gov = Governor::with_policy(Policy::Hosted);
        gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut mid());
        gov.report_remote(at(10), &get_op(), &Err(fault.clone()), &mut mid());
        let now = at(20);
        let deadline = gov.wait_until(now, Lane::Reads);
        assert!(deadline.is_some());
        gov.network_restored(now);
        assert!(!gov.admits(now, Lane::Reads), "{fault:?}");
        assert_eq!(gov.wait_until(now, Lane::Reads), deadline, "{fault:?}");
    }

    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &get_op(),
        &Err(Fault::Busy {
            retry_after: Some(240),
        }),
        &mut mid(),
    );
    gov.report_account(at(10), AccountOutcome::Network, &mut mid());
    assert!(
        gov.network_restored(at(20)),
        "writes have only a network wait"
    );
    assert!(!gov.admits(at(20), Lane::Reads));
    assert_eq!(gov.wait_until(at(20), Lane::Reads), Some(at(240_000)));
    assert!(!gov.admits(at(239_999), Lane::Reads));
    assert!(gov.admits(at(240_000), Lane::Reads));

    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut mid());
    gov.report_account(at(10), AccountOutcome::UnusableResponse, &mut mid());
    assert!(
        !gov.network_restored(at(20)),
        "a bodyless account reply holds both lanes"
    );

    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut mid());
    gov.report_remote(
        at(10),
        &put_op(),
        &Err(Fault::Budget {
            scope: BudgetScope::Large,
            wait: BudgetWait::For(239_990),
        }),
        &mut mid(),
    );
    assert!(gov.network_restored(at(20)));
    assert!(gov.admits(at(20), Lane::Writes), "small writes can retry");
    assert!(
        !gov.budget_hold(at(20), Lane::Writes, LARGE_UPLOAD_BYTES + 1)
            .is_none()
    );

    for stop in [
        StopKind::ClientTooOld,
        StopKind::Unauthorized,
        StopKind::ReadOnly,
        StopKind::Held,
    ] {
        let mut gov = Governor::with_policy(Policy::Hosted);
        gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut mid());
        gov.report_account(at(10), AccountOutcome::Stop(stop), &mut mid());
        gov.network_restored(at(20));
        assert!(gov.stops.contains(stop));
        assert!(!gov.admits(at(20), Lane::Writes));
    }

    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut mid());
    gov.day = Some(0);
    gov.day_used = DAY_BUDGET;
    assert!(!gov.network_restored(at(20)));
    assert_eq!(gov.wait_until(at(20), Lane::Reads), Some(at(DAY_MS)));
}

#[test]
fn flapping_connectivity_spaces_early_requests_by_a_minute() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    for _ in 0..8 {
        gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut mid());
    }
    let mut requests = Vec::new();
    for tick in (3_000..=180_000).step_by(3_000) {
        assert!(
            !gov.admits(at(tick), Lane::Writes),
            "the ordinary deadline stays out of the replay window"
        );
        gov.network_restored(at(tick));
        if gov.admits(at(tick + 3_000), Lane::Writes) {
            requests.push(tick + 3_000);
            gov.report_remote(at(tick + 3_000), &put_op(), &Err(Fault::Lost), &mut mid());
        }
    }
    assert_eq!(requests, [6_000, 69_000, 132_000]);
}

#[test]
fn an_account_failure_cannot_shorten_an_in_flight_reconnect_cooldown() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    for _ in 0..8 {
        gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut mid());
    }
    assert!(gov.network_restored(at(10_000)));
    assert!(gov.admits(at(40_000), Lane::Writes));
    gov.report_account(at(25_000), AccountOutcome::Network, &mut mid());
    assert!(!gov.admits(at(41_000), Lane::Writes));
    gov.report_remote(at(41_000), &put_op(), &Err(Fault::Lost), &mut mid());
    assert!(!gov.network_restored(at(100_999)));
    assert!(gov.network_restored(at(101_000)));
}

#[test]
fn provisional_k6_json_error_pauses_only_its_class() {
    let mut gov = Governor::new();
    gov.report(
        at(0),
        Outcome::JsonError {
            lane: Lane::Writes,
            retry_after: None,
        },
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Writes), "writes pause");
    assert!(gov.admits(at(0), Lane::Reads), "reads go on");
    gov.report(
        at(0),
        Outcome::JsonError {
            lane: Lane::Reads,
            retry_after: None,
        },
        &mut mid(),
    );
    gov.report(
        at(1_000),
        Outcome::Success { lane: Lane::Reads },
        &mut mid(),
    );
    assert!(gov.admits(at(1_000), Lane::Reads), "reads reset");
    assert!(!gov.admits(at(1_000), Lane::Writes), "writes still pause");
}

#[test]
fn provisional_k6_edge_and_network_pause_both() {
    let mut gov = Governor::new();
    gov.report(at(0), Outcome::Edge, &mut mid());
    assert!(
        !gov.admits(at(0), Lane::Reads),
        "an edge answer pauses reads"
    );
    assert!(
        !gov.admits(at(0), Lane::Writes),
        "an edge answer pauses writes"
    );
    let mut gov = Governor::new();
    gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut mid());
    assert!(
        !gov.admits(at(0), Lane::Reads),
        "a network error pauses reads"
    );
    assert!(
        !gov.admits(at(0), Lane::Writes),
        "a network error pauses writes"
    );
}

#[test]
fn provisional_k6_backoff_doubles_to_1h_with_retry_after() {
    let mut gov = Governor::new();
    for nominal in [2_000, 4_000, 8_000] {
        gov.report(
            at(0),
            Outcome::JsonError {
                lane: Lane::Writes,
                retry_after: None,
            },
            &mut mid(),
        );
        assert_eq!(
            gov.wait_until(at(0), Lane::Writes),
            Some(at(nominal)),
            "repeat doubles to {nominal}"
        );
    }
    let mut gov = Governor::new();
    gov.report(
        at(0),
        Outcome::JsonError {
            lane: Lane::Writes,
            retry_after: Some(30),
        },
        &mut mid(),
    );
    assert_eq!(gov.wait_until(at(0), Lane::Writes), Some(at(30_000)));
    gov.report(
        at(0),
        Outcome::JsonError {
            lane: Lane::Writes,
            retry_after: Some(30),
        },
        &mut mid(),
    );
    assert_eq!(gov.wait_until(at(0), Lane::Writes), Some(at(60_000)));
    let mut gov = Governor::new();
    for _ in 0..20 {
        gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut || 40);
    }
    let capped = gov
        .wait_until(at(0), Lane::Writes)
        .expect("a wait")
        .as_u64();
    assert!(
        (2_880_000..=4_320_000).contains(&capped),
        "within ±20% of 1 h: {capped}"
    );
    let mut gov = Governor::new();
    for _ in 0..20 {
        gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut || 0);
    }
    let low = gov
        .wait_until(at(0), Lane::Writes)
        .expect("a wait")
        .as_u64();
    assert!(
        (2_880_000..=4_320_000).contains(&low),
        "within ±20% of 1 h: {low}"
    );
}

#[test]
fn provisional_k6_retry_is_one_request_per_class_per_tap() {
    let mut gov = Governor::new();
    gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut mid());
    assert!(!gov.admits(at(1_000), Lane::Reads));
    assert!(!gov.admits(at(1_000), Lane::Writes));
    assert!(gov.retry(at(1_000)), "the first tap counts");
    assert!(gov.admits(at(1_000), Lane::Reads), "one read");
    assert!(gov.admits(at(1_000), Lane::Writes), "one write");
    gov.report(
        at(1_000),
        Outcome::Success { lane: Lane::Reads },
        &mut mid(),
    );
    gov.report(
        at(1_000),
        Outcome::JsonError {
            lane: Lane::Writes,
            retry_after: None,
        },
        &mut mid(),
    );
    assert!(
        gov.admits(at(1_000), Lane::Reads),
        "a class resets on success"
    );
    assert!(!gov.admits(at(1_000), Lane::Writes), "only on success");
    assert!(!gov.retry(at(2_000)), "one tap a minute");
    assert!(!gov.admits(at(2_000), Lane::Writes), "no credit");
    assert!(gov.retry(at(61_000)), "the next minute counts");
    assert!(gov.admits(at(61_000), Lane::Writes), "one write");
}

#[test]
fn neutral_changes_no_backoff() {
    let mut gov = Governor::new();
    gov.report(at(0), Outcome::Neutral { lane: Lane::Reads }, &mut mid());
    gov.report(at(0), Outcome::Neutral { lane: Lane::Writes }, &mut mid());
    assert!(gov.admits(at(0), Lane::Reads), "reads admit");
    assert!(gov.admits(at(0), Lane::Writes), "writes admit");
    assert_eq!(gov.wait_until(at(0), Lane::Reads), None);
}

#[test]
fn policy_is_e2_unless_built_otherwise() {
    assert_eq!(Governor::new().policy(), Policy::E2, "the default");
    assert_eq!(
        Governor::with_policy(Policy::Hosted).policy(),
        Policy::Hosted,
        "built hosted"
    );
    assert_eq!(
        Governor::with_policy(Policy::E2).policy(),
        Policy::E2,
        "built E2"
    );
    assert_eq!(SharedGovernor::new().lock().policy(), Policy::E2);
    assert_eq!(
        SharedGovernor::with_policy(Policy::Hosted).lock().policy(),
        Policy::Hosted
    );
}

#[test]
fn a_shared_handle_is_one_governor() {
    let gov = SharedGovernor::new();
    let twin = gov.clone();
    gov.lock().report(
        at(0),
        Outcome::JsonError {
            lane: Lane::Reads,
            retry_after: None,
        },
        &mut mid(),
    );
    assert!(
        !twin.lock().admits(at(0), Lane::Reads),
        "a backoff set through one holds the other"
    );
    assert!(twin.lock().admits(at(0), Lane::Writes), "reads only");
}

#[test]
fn an_account_json_error_pauses_only_account() {
    let mut gov = Governor::new();
    gov.report_account(
        at(0),
        AccountOutcome::JsonError { retry_after: None },
        &mut mid(),
    );
    assert!(
        !gov.admits_account(at(0), AccountCall::Token),
        "account pauses"
    );
    assert!(gov.admits(at(0), Lane::Reads), "reads go on");
    assert!(gov.admits(at(0), Lane::Writes), "writes go on");
    assert_eq!(
        gov.wait_until_account(at(0), AccountCall::Token),
        Some(at(2_000))
    );
    gov.report(
        at(0),
        Outcome::JsonError {
            lane: Lane::Reads,
            retry_after: None,
        },
        &mut mid(),
    );
    gov.report_account(at(1_000), AccountOutcome::Success, &mut mid());
    assert!(
        gov.admits_account(at(1_000), AccountCall::Token),
        "account resets"
    );
    assert!(!gov.admits(at(1_000), Lane::Reads), "reads still pause");
}

#[test]
fn an_account_edge_or_network_pauses_all_three() {
    for outcome in [AccountOutcome::Edge, AccountOutcome::Network] {
        let mut gov = Governor::new();
        gov.report_account(at(0), outcome, &mut mid());
        assert!(
            !gov.admits_account(at(0), AccountCall::Token),
            "account pauses"
        );
        assert!(!gov.admits(at(0), Lane::Reads), "reads pause");
        assert!(!gov.admits(at(0), Lane::Writes), "writes pause");
    }
    let mut gov = Governor::new();
    gov.report_account(
        at(0),
        AccountOutcome::JsonError { retry_after: None },
        &mut mid(),
    );
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(
        gov.admits_account(at(1_000), AccountCall::Token),
        "one call"
    );
    gov.report_account(at(1_000), AccountOutcome::Neutral, &mut mid());
    assert!(
        !gov.admits_account(at(1_000), AccountCall::Token),
        "the credit is spent"
    );
}

#[test]
fn a_remote_edge_leaves_account_going() {
    let mut gov = Governor::new();
    gov.report(at(0), Outcome::Edge, &mut mid());
    assert!(!gov.admits(at(0), Lane::Reads), "reads pause");
    assert!(!gov.admits(at(0), Lane::Writes), "writes pause");
    assert!(
        gov.admits_account(at(0), AccountCall::Token),
        "account goes on"
    );
    let mut gov = Governor::new();
    gov.report(at(0), Outcome::Network { lane: Lane::Writes }, &mut mid());
    assert!(
        gov.admits_account(at(0), AccountCall::Token),
        "account goes on"
    );
}

fn get_op() -> RemoteOp {
    RemoteOp::Get {
        key: crate::model::Key::parse(&format!("f/{}", "a".repeat(26))).expect("a test key"),
    }
}

fn put_op() -> RemoteOp {
    use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
    use crate::crypto::secret::ProjectKey;
    use crate::meta::FileMeta;
    use crate::model::{B3, DeviceId, Stamp};
    use crate::vault::{VaultKeys, seal_file};
    let pk = ProjectKey::from_bytes(zeroize::Zeroizing::new([0x5au8; 32]));
    let keys = VaultKeys {
        rpid: "a".repeat(26),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    };
    let key = crate::model::Key::parse(&format!("f/{}", "a".repeat(26))).expect("a test key");
    let content = b"pace";
    let meta = FileMeta {
        path: "s.md".to_owned(),
        stamp: Stamp {
            counter: 1,
            device: DeviceId::parse("abcdefgh").expect("a test device"),
        },
        base: None,
        size: content.len() as u64,
        blake3: B3::of(content),
        deflate: false,
        blob: None,
        ident: None,
        rule: 1,
    };
    let sealed = seal_file(&keys, &key, &meta, content).expect("the test seal");
    RemoteOp::Put {
        epoch: None,
        key,
        cond: crate::remote::Cond::IfNoneMatchAny,
        body: sealed,
    }
}

fn listed() -> Reply {
    Reply::Listed {
        items: Vec::new(),
        next: None,
        cursor: None,
    }
}

const ACCOUNT: &str = r#"{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"trial","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"usage":{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}"#;

fn account(text: &str) -> AccountView {
    crate::hosted::account::account_from_text(text).expect("the fixture parses")
}

#[test]
fn pace_admits_a_burst_then_refills() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let op = get_op();
    for _ in 0..300 {
        assert!(gov.admits(at(0), Lane::Reads), "the burst admits");
        gov.report_remote(at(0), &op, &Ok(listed()), &mut mid());
    }
    assert!(!gov.admits(at(0), Lane::Reads), "the burst is spent");
    assert!(!gov.admits(at(124), Lane::Reads), "not yet");
    assert_eq!(gov.wait_until(at(0), Lane::Reads), Some(at(125)));
    assert!(gov.admits(at(125), Lane::Reads), "refilled");
}

#[test]
fn pace_writes_take_from_both_buckets() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let op = put_op();
    for _ in 0..300 {
        gov.report_remote(at(0), &op, &Ok(listed()), &mut mid());
    }
    assert!(gov.admits(at(125), Lane::Reads), "one total token");
    assert!(!gov.admits(at(125), Lane::Writes), "no writes token");
    assert_eq!(gov.wait_until(at(125), Lane::Writes), Some(at(250)));
    assert!(gov.admits(at(250), Lane::Writes), "both refilled");
}

#[test]
fn pace_is_a_wait_never_a_backoff() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let op = get_op();
    for _ in 0..300 {
        gov.report_remote(at(0), &op, &Ok(listed()), &mut mid());
    }
    assert!(!gov.admits(at(0), Lane::Reads));
    assert!(gov.admits(at(125), Lane::Reads), "time re-admits");
    for _ in 0..300 {
        gov.report_remote(at(125), &op, &Ok(listed()), &mut mid());
    }
    assert!(!gov.admits(at(125), Lane::Reads), "spent again");
    assert!(gov.retry(at(125)), "the tap counts");
    assert!(gov.admits(at(125), Lane::Reads), "one over pace");
}

#[test]
fn pace_and_day_rest_under_e2() {
    let mut gov = Governor::new();
    let op = get_op();
    for _ in 0..1_000 {
        gov.report_remote(at(0), &op, &Ok(listed()), &mut mid());
    }
    assert!(gov.admits(at(0), Lane::Reads), "no pace under E2");
    assert!(gov.admits(at(0), Lane::Writes), "no pace under E2");
    assert!(!gov.day_paused(at(0)), "no day pause under E2");
    gov.report_remote(
        at(0),
        &op,
        &Err(Fault::Stop(StopKind::ReadOnly)),
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Writes), "stops bite anyway");
}

#[test]
fn day_budget_pauses_until_midnight_or_retry() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.day = Some(0);
    gov.day_used = DAY_BUDGET - 1;
    assert!(gov.admits(at(0), Lane::Reads), "one left");
    gov.report_remote(at(0), &get_op(), &Ok(listed()), &mut mid());
    assert!(!gov.admits(at(0), Lane::Reads), "reads pause");
    assert!(!gov.admits(at(0), Lane::Writes), "writes pause");
    assert!(
        !gov.admits_account(at(0), AccountCall::Poll),
        "the poll pauses"
    );
    for call in [
        AccountCall::Meta,
        AccountCall::Token,
        AccountCall::Open,
        AccountCall::VaultCreate,
    ] {
        assert!(
            gov.admits_account(at(0), call),
            "writer-started {call:?} still goes"
        );
    }
    assert!(gov.day_paused(at(0)), "the offer arms");
    assert_eq!(gov.wait_until(at(0), Lane::Reads), Some(at(DAY_MS)));
    assert_eq!(
        gov.wait_until_account(at(0), AccountCall::Poll),
        Some(at(DAY_MS))
    );
    assert_eq!(gov.wait_until_account(at(0), AccountCall::Token), None);
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(gov.admits(at(1_000), Lane::Reads), "Retry lifts");
    assert!(!gov.day_paused(at(1_000)), "the offer drops");
    gov.report(
        at(1_000),
        Outcome::Neutral { lane: Lane::Reads },
        &mut mid(),
    );
    gov.day_used = 2 * DAY_BUDGET;
    assert!(!gov.admits(at(1_000), Lane::Reads), "paused again");
    assert!(gov.admits(at(DAY_MS), Lane::Reads), "midnight rolls over");
}

#[test]
fn retry_preserves_bulk_allowance_and_only_lifts_when_day_spent() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.add_day_allowance(at(0), 10_000);
    let bulk = gov.day_allowance(at(0));
    gov.set_day_used(at(0), 100);
    assert!(gov.retry(at(0)));
    assert_eq!(gov.day_allowance(at(0)), bulk);
    gov.set_day_used(at(60_000), bulk);
    assert!(gov.retry(at(60_000)));
    assert_eq!(gov.day_allowance(at(60_000)), bulk + DAY_BUDGET);
    assert!(gov.retry(at(120_000)));
    assert_eq!(gov.day_allowance(at(120_000)), bulk + DAY_BUDGET);
}

#[test]
fn backward_clock_skew_never_resets_day_counter() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let today = at(DAY_MS + 1);
    let skewed = at(DAY_MS - 1);
    gov.set_day_used(today, DAY_BUDGET);
    assert_eq!(gov.day_used(skewed), DAY_BUDGET);
    assert_eq!(gov.wait_until(skewed, Lane::Reads), Some(at(2 * DAY_MS)));
    assert_eq!(
        gov.wait_until_account(skewed, AccountCall::Poll),
        Some(at(2 * DAY_MS))
    );
    gov.add_day_allowance(skewed, 1);
    assert_eq!(
        gov.day_count(skewed.as_u64()),
        (DAY_BUDGET, DAY_BUDGET + BULK_BASE + 3)
    );
    assert!(gov.retry(skewed));
    gov.report_remote(skewed, &get_op(), &Ok(listed()), &mut mid());
    assert_eq!(gov.day_used(today), DAY_BUDGET + 1);
    assert_eq!(gov.day_used(at(2 * DAY_MS)), 0);
    gov.resume_day(skewed, 0, 1);
    assert_eq!(gov.day_used(today), DAY_BUDGET + 1);

    let mut restarted = Governor::with_policy(Policy::Hosted);
    restarted.resume_day(skewed, 1, 200);
    assert_eq!(restarted.day_used(skewed), 200);
}

#[test]
fn bulk_allowance_adds_three_per_object_plus_thousand() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.add_day_allowance(at(0), 100);
    gov.day_used = DAY_BUDGET + 3 * 100 + BULK_BASE - 1;
    assert!(gov.admits(at(0), Lane::Reads), "the bulk fits");
    gov.report_remote(at(0), &get_op(), &Ok(listed()), &mut mid());
    assert!(!gov.admits(at(0), Lane::Reads), "past the bulk");
    let mut gov = Governor::new();
    gov.add_day_allowance(at(0), 100);
    assert_eq!(gov.day_allowance, DAY_BUDGET, "E2 keeps the base");
}

#[test]
fn readpath_raw_410_grants_no_allowance() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let op = RemoteOp::Changes {
        since: None,
        prefix: crate::remote::Prefix::F,
    };
    gov.report_remote(at(0), &op, &Err(Fault::CursorExpired), &mut mid());
    assert_eq!(gov.day_count(0), (1, DAY_BUDGET));
}

#[test]
fn reserved_bound_holds_below_it() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.set_reserved(0, 200);
    gov.resume_day(at(0), 0, 199);
    assert!(gov.admits(at(0), Lane::Reads), "below reserved");
    gov.report_remote(at(0), &get_op(), &Ok(listed()), &mut mid());
    assert!(!gov.admits(at(0), Lane::Reads), "at reserved");
    gov.set_reserved(0, 400);
    assert!(gov.admits(at(0), Lane::Reads), "the next block");
    gov.resume_day(at(0), 0, 400);
    assert!(!gov.admits(at(0), Lane::Reads), "at the block");
    assert!(gov.admits(at(DAY_MS), Lane::Reads), "a new day");
}

#[test]
fn failed_reserve_waits_short_backoff_not_midnight() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.resume_day(at(1_000), 0, 200);
    gov.note_reserve_failed(at(1_000), 0, 200);
    assert!(!gov.day_spent(at(1_000)));
    assert!(!gov.admits(at(1_000), Lane::Reads));
    assert_eq!(gov.wait_until(at(1_000), Lane::Reads), Some(at(3_000)));
    assert_eq!(
        gov.wait_until_account(at(1_000), AccountCall::Poll),
        Some(at(3_000))
    );

    gov.note_reserve_failed(at(3_000), 0, 200);
    assert_eq!(gov.wait_until(at(3_000), Lane::Writes), Some(at(7_000)));
    assert!(gov.retry(at(3_000)));
    assert_eq!(gov.reserve_until(at(3_000)), None);
    assert!(
        !gov.admits(at(3_000), Lane::Reads),
        "Retry still needs a saved block"
    );
    gov.set_reserved(0, 400);
    assert!(gov.admits(at(3_000), Lane::Reads));

    gov.note_reserve_failed(at(3_000), 0, 200);
    assert_eq!(gov.wait_until(at(3_000), Lane::Reads), Some(at(5_000)));
    gov.note_reserve_failed(at(DAY_MS - 1_000), 0, 200);
    assert_eq!(
        gov.wait_until(at(DAY_MS - 1_000), Lane::Reads),
        Some(at(DAY_MS))
    );
}

#[test]
fn day_spent_reads_the_budget_not_the_reserve() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.resume_day(at(0), 0, 1_000);
    gov.set_reserved(0, 1_000);
    assert!(gov.day_paused(at(0)), "the pin pauses the day");
    assert!(!gov.day_spent(at(0)), "the budget is barely touched");
    gov.day_used = DAY_BUDGET;
    assert!(gov.day_spent(at(0)), "past the allowance it spends");
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(!gov.day_spent(at(1_000)), "Retry lifts the spent read");
    let e2 = Governor::new();
    assert!(!e2.day_spent(at(0)), "no spent budget under E2");
}

#[test]
fn stop_426_refuses_everything_but_meta() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &get_op(),
        &Err(Fault::Stop(StopKind::ClientTooOld)),
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Reads), "reads refuse");
    assert!(!gov.admits(at(0), Lane::Writes), "writes refuse");
    assert!(
        gov.admits_account(at(0), AccountCall::Meta),
        "the recheck goes"
    );
    for call in [
        AccountCall::Token,
        AccountCall::Open,
        AccountCall::Poll,
        AccountCall::VaultCreate,
    ] {
        assert!(
            !gov.admits_account(at(0), call),
            "{call:?} refuses under 426"
        );
    }
    assert_eq!(gov.stopped(), Some(StopKind::ClientTooOld));
    assert_eq!(gov.wait_until(at(0), Lane::Reads), None, "by event");
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(!gov.admits(at(1_000), Lane::Reads), "still stopped");
    gov.note_account(at(1_000), &account(ACCOUNT), Some(date(at(1_000))));
    assert!(!gov.admits(at(1_000), Lane::Reads), "not its event");
    gov.clear_stop(StopKind::ClientTooOld);
    assert!(gov.admits(at(1_000), Lane::Reads), "cleared");
    assert_eq!(gov.stopped(), None);
}

#[test]
fn stop_401_refuses_token_calls_but_never_signin() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &get_op(),
        &Err(Fault::Stop(StopKind::Unauthorized)),
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Reads), "reads carry the token");
    assert!(!gov.admits(at(0), Lane::Writes), "writes carry the token");
    for call in [
        AccountCall::Token,
        AccountCall::Poll,
        AccountCall::VaultCreate,
    ] {
        assert!(
            !gov.admits_account(at(0), call),
            "{call:?} carries the token"
        );
    }
    for call in [AccountCall::Meta, AccountCall::Open] {
        assert!(gov.admits_account(at(0), call), "{call:?} carries no token");
    }
    assert_eq!(gov.stopped(), Some(StopKind::Unauthorized));
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(!gov.admits(at(1_000), Lane::Reads), "still stopped");
    gov.note_account(at(1_000), &account(ACCOUNT), Some(date(at(1_000))));
    assert!(!gov.admits(at(1_000), Lane::Reads), "not its event");
    gov.clear_stop(StopKind::Unauthorized);
    assert!(gov.admits(at(1_000), Lane::Reads), "cleared");
}

#[test]
fn stop_402_refuses_writes_but_never_redeem() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Stop(StopKind::ReadOnly)),
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Writes), "writes refuse");
    assert!(gov.admits(at(0), Lane::Reads), "reads go on");
    for call in [
        AccountCall::Meta,
        AccountCall::Token,
        AccountCall::Open,
        AccountCall::Poll,
    ] {
        assert!(gov.admits_account(at(0), call), "{call:?} still goes");
    }
    assert!(
        !gov.admits_account(at(0), AccountCall::VaultCreate),
        "vault creation refuses under 402"
    );
    assert_eq!(gov.stopped(), Some(StopKind::ReadOnly));
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(!gov.admits(at(1_000), Lane::Writes), "still stopped");
    let read_only = account(&ACCOUNT.replace("\"state\":\"trial\"", "\"state\":\"read_only\""));
    gov.note_account(at(1_000), &read_only, Some(date(at(1_000))));
    assert!(!gov.admits(at(1_000), Lane::Writes), "still read-only");
    gov.note_account(at(1_000), &account(ACCOUNT), Some(date(at(1_000))));
    assert!(gov.admits(at(1_000), Lane::Writes), "trial writes");
}

#[test]
fn stop_held_clears_only_on_release() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &get_op(),
        &Err(Fault::Stop(StopKind::Held)),
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Writes), "writes refuse");
    assert!(gov.admits(at(0), Lane::Reads), "reads go on");
    assert!(
        gov.admits_account(at(0), AccountCall::Token),
        "redeem and billing still go"
    );
    assert!(
        !gov.admits_account(at(0), AccountCall::VaultCreate),
        "vault creation refuses under held"
    );
    assert_eq!(gov.stopped(), Some(StopKind::Held));
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(!gov.admits(at(1_000), Lane::Writes), "Retry never clears");
    let held = account(&ACCOUNT.replace(
        "\"notice\":null",
        "\"notice\":{\"code\":\"held\",\"day\":\"2027-01-05\",\"actBy\":null}",
    ));
    gov.note_account(at(1_000), &held, Some(date(at(1_000))));
    assert!(!gov.admits(at(1_000), Lane::Writes), "still held");
    let warned = account(&ACCOUNT.replace(
        "\"notice\":null",
        "\"notice\":{\"code\":\"breach_warning\",\"day\":\"2027-01-05\",\"actBy\":\"2027-02-05\"}",
    ));
    gov.note_account(at(1_000), &warned, Some(date(at(1_000))));
    assert!(gov.admits(at(1_000), Lane::Writes), "released");
}

#[test]
fn stops_set_independently_and_show_most_blocking() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Stop(StopKind::ReadOnly)),
        &mut mid(),
    );
    gov.report_remote(
        at(0),
        &get_op(),
        &Err(Fault::Stop(StopKind::Unauthorized)),
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Reads), "the union refuses");
    assert_eq!(gov.stopped(), Some(StopKind::Unauthorized));
    gov.clear_stop(StopKind::Unauthorized);
    assert!(gov.admits(at(0), Lane::Reads), "reads go on");
    assert!(!gov.admits(at(0), Lane::Writes), "402 still holds");
    for kind in [
        StopKind::ReadOnly,
        StopKind::Held,
        StopKind::Unauthorized,
        StopKind::ClientTooOld,
    ] {
        gov.report_remote(at(0), &get_op(), &Err(Fault::Stop(kind)), &mut mid());
    }
    for kind in [
        StopKind::ClientTooOld,
        StopKind::Unauthorized,
        StopKind::Held,
        StopKind::ReadOnly,
    ] {
        assert_eq!(gov.stopped(), Some(kind), "shows {kind:?}");
        gov.clear_stop(kind);
    }
    assert_eq!(gov.stopped(), None);
}

#[test]
fn edge_schedule_runs_1min_doubling_to_30min() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report(at(0), Outcome::Edge, &mut mid());
    assert!(!gov.admits(at(0), Lane::Reads), "reads pause");
    assert!(!gov.admits(at(0), Lane::Writes), "writes pause");
    assert!(
        gov.admits_account(at(0), AccountCall::Token),
        "account goes on"
    );
    assert_eq!(gov.wait_until(at(0), Lane::Reads), Some(at(60_000)));
    gov.report(at(0), Outcome::Edge, &mut mid());
    assert_eq!(gov.wait_until(at(0), Lane::Reads), Some(at(120_000)));
    for _ in 0..20 {
        gov.report(at(0), Outcome::Edge, &mut || 40);
    }
    let capped = gov
        .wait_until(at(0), Lane::Writes)
        .expect("a wait")
        .as_u64();
    assert!(
        (1_440_000..=2_160_000).contains(&capped),
        "within ±20% of 30 min: {capped}"
    );
    gov.report(at(0), Outcome::Success { lane: Lane::Reads }, &mut mid());
    assert!(gov.admits(at(0), Lane::Reads), "its own pause lifts");
    assert!(!gov.admits(at(0), Lane::Writes), "only its own");
    gov.report(at(0), Outcome::Edge, &mut mid());
    assert_eq!(gov.wait_until(at(0), Lane::Reads), Some(at(60_000)));
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(gov.admits(at(1_000), Lane::Reads), "one through");
}

#[test]
fn account_edge_pauses_all_three_on_edge_schedule() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_account(at(0), AccountOutcome::Edge, &mut mid());
    assert!(!gov.admits(at(0), Lane::Reads), "reads pause");
    assert!(!gov.admits(at(0), Lane::Writes), "writes pause");
    assert!(
        !gov.admits_account(at(0), AccountCall::Token),
        "account pauses"
    );
    assert_eq!(gov.wait_until(at(0), Lane::Reads), Some(at(60_000)));
    assert_eq!(
        gov.wait_until_account(at(0), AccountCall::Token),
        Some(at(60_000))
    );
}

#[test]
fn budget_scopes_pause_their_lane_until() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Budget {
            scope: BudgetScope::Writes,
            wait: BudgetWait::For(5_000),
        }),
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Writes), "writes pause");
    assert!(gov.admits(at(0), Lane::Reads), "reads go on");
    assert_eq!(gov.wait_until(at(0), Lane::Writes), Some(at(5_000)));
    gov.report_remote(
        at(0),
        &get_op(),
        &Err(Fault::Budget {
            scope: BudgetScope::Reads,
            wait: BudgetWait::For(6_000),
        }),
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Reads), "reads pause");
    gov.report(
        at(1_000),
        Outcome::Success { lane: Lane::Reads },
        &mut mid(),
    );
    assert!(!gov.admits(at(1_000), Lane::Reads), "still paused");
    assert!(gov.admits(at(6_000), Lane::Reads), "until passes");
    assert!(gov.admits(at(5_000), Lane::Writes), "until passes");
    gov.report_remote(
        at(6_000),
        &get_op(),
        &Err(Fault::Budget {
            scope: BudgetScope::Reads,
            wait: BudgetWait::For(3_000),
        }),
        &mut mid(),
    );
    assert!(gov.retry(at(6_000)), "the tap counts");
    assert!(gov.admits(at(6_000), Lane::Reads), "one through");
    gov.report_remote(
        at(6_000),
        &get_op(),
        &Err(Fault::Budget {
            scope: BudgetScope::Reads,
            wait: BudgetWait::For(3_000),
        }),
        &mut mid(),
    );
    assert!(!gov.admits(at(6_000), Lane::Reads), "re-paused");
}

#[test]
fn budget_file_and_large_set_no_lane_pause() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    for scope in [BudgetScope::File, BudgetScope::Large] {
        gov.report_remote(
            at(0),
            &put_op(),
            &Err(Fault::Budget {
                scope,
                wait: BudgetWait::For(5_000),
            }),
            &mut mid(),
        );
    }
    assert!(gov.admits(at(0), Lane::Reads), "reads go on");
    assert!(gov.admits(at(0), Lane::Writes), "writes go on");
    assert!(
        gov.budget_hold(at(0), Lane::Writes, LARGE_UPLOAD_BYTES)
            .is_none(),
        "a small upload goes on"
    );
    assert!(
        !gov.budget_hold(at(0), Lane::Writes, LARGE_UPLOAD_BYTES + 1)
            .is_none(),
        "a big upload waits"
    );
    assert_eq!(
        gov.budget_hold(at(0), Lane::Writes, LARGE_UPLOAD_BYTES + 1),
        Some(at(5_000)),
        "the big upload waits until the pause ends"
    );
}

#[test]
fn a8_fix1_a_lane_budget_fallback_doubles_and_resets_on_its_own_lane() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let mut floor = || 0;
    let wait = |gov: &mut Governor, now: u64| {
        gov.report_remote(
            at(now),
            &put_op(),
            &Err(Fault::Budget {
                scope: BudgetScope::Writes,
                wait: BudgetWait::Unusable,
            }),
            &mut || 0,
        );
        assert!(gov.admits(at(now), Lane::Reads), "reads go on at {now}");
        gov.wait_until(at(now), Lane::Writes)
            .map(|end| end.as_u64() - now)
    };
    assert_eq!(wait(&mut gov, 0), Some(1_600), "the first fallback");
    assert_eq!(wait(&mut gov, 10_000), Some(3_200), "it doubles");
    gov.report(
        at(20_000),
        Outcome::Success { lane: Lane::Reads },
        &mut floor,
    );
    assert_eq!(
        wait(&mut gov, 30_000),
        Some(6_400),
        "a reads success keeps the writes count"
    );
    gov.report(
        at(40_000),
        Outcome::Success { lane: Lane::Writes },
        &mut floor,
    );
    assert_eq!(
        wait(&mut gov, 50_000),
        Some(1_600),
        "a writes success resets it"
    );
}

#[test]
fn a8_fix1_a_narrow_budget_fallback_stays_in_its_scope() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let mut floor = || 0;
    let large = |gov: &mut Governor, now: u64| {
        gov.report_remote(
            at(now),
            &put_op(),
            &Err(Fault::Budget {
                scope: BudgetScope::Large,
                wait: BudgetWait::Unusable,
            }),
            &mut || 0,
        );
        assert!(gov.admits(at(now), Lane::Writes), "writes go on at {now}");
        assert!(gov.admits(at(now), Lane::Reads), "reads go on at {now}");
        assert!(
            gov.budget_hold(at(now), Lane::Writes, LARGE_UPLOAD_BYTES)
                .is_none(),
            "a small upload goes on at {now}"
        );
        assert!(
            !gov.budget_hold(at(now), Lane::Writes, LARGE_UPLOAD_BYTES + 1)
                .is_none()
        );
        gov.budget_hold(at(now), Lane::Writes, LARGE_UPLOAD_BYTES + 1)
            .map(|end| end.as_u64() - now)
    };
    assert_eq!(large(&mut gov, 0), Some(1_600), "a big upload waits");
    assert_eq!(large(&mut gov, 10_000), Some(3_200), "it doubles");
    gov.report(
        at(20_000),
        Outcome::Success { lane: Lane::Writes },
        &mut floor,
    );
    assert_eq!(
        large(&mut gov, 30_000),
        Some(1_600),
        "a writes success resets it"
    );
    assert_eq!(gov.wait_until(at(30_000), Lane::Writes), None);

    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Budget {
            scope: BudgetScope::File,
            wait: BudgetWait::Unusable,
        }),
        &mut floor,
    );
    assert!(
        gov.admits(at(0), Lane::Writes),
        "a file budget pauses no lane"
    );
    assert!(
        gov.budget_hold(at(0), Lane::Writes, LARGE_UPLOAD_BYTES + 1)
            .is_none()
    );
    assert_eq!(gov.wait_until(at(0), Lane::Writes), None);

    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Budget {
            scope: BudgetScope::Reads,
            wait: BudgetWait::Unusable,
        }),
        &mut floor,
    );
    assert!(gov.admits(at(0), Lane::Writes), "the write's lane goes on");
    assert_eq!(
        gov.wait_until(at(0), Lane::Reads),
        Some(at(1_600)),
        "the reads scope pauses reads"
    );
}

#[test]
fn large_pause_holds_big_uploads_only() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let op = put_op();
    gov.report_remote(
        at(0),
        &op,
        &Err(Fault::Budget {
            scope: BudgetScope::Large,
            wait: BudgetWait::For(5_000),
        }),
        &mut mid(),
    );
    assert!(
        !gov.budget_hold(at(4_999), Lane::Writes, LARGE_UPLOAD_BYTES + 1)
            .is_none(),
        "held until the end"
    );
    assert!(
        gov.budget_hold(at(5_000), Lane::Writes, LARGE_UPLOAD_BYTES + 1)
            .is_none(),
        "the end admits, like every pause boundary"
    );
    assert!(gov.admits(at(0), Lane::Writes), "writes go on");
    gov.report_remote(at(1_000), &op, &Ok(listed()), &mut mid());
    assert!(
        !gov.budget_hold(at(1_000), Lane::Writes, LARGE_UPLOAD_BYTES + 1)
            .is_none(),
        "a success never clears a server-computed pause"
    );
    assert!(gov.retry(at(2_000)), "the tap counts");
    assert!(
        gov.budget_hold(at(2_000), Lane::Writes, LARGE_UPLOAD_BYTES + 1)
            .is_none(),
        "the credit pierces once"
    );
    gov.report_remote(
        at(2_000),
        &op,
        &Err(Fault::Budget {
            scope: BudgetScope::Large,
            wait: BudgetWait::For(3_000),
        }),
        &mut mid(),
    );
    assert!(
        !gov.budget_hold(at(2_000), Lane::Writes, LARGE_UPLOAD_BYTES + 1)
            .is_none(),
        "the pause stands after the pierce"
    );
}

#[test]
fn paused_adoption_extends_never_shortens() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let paused = account(&ACCOUNT.replace(
        "\"paused\":[]",
        "\"paused\":[{\"scope\":\"writes\",\"until\":5000}]",
    ));
    gov.note_account(at(0), &paused, Some(date(at(0))));
    assert!(!gov.admits(at(0), Lane::Writes), "adopted");
    assert!(gov.admits(at(0), Lane::Reads), "reads go on");
    assert_eq!(gov.wait_until(at(0), Lane::Writes), Some(at(5_000)));
    gov.note_account(at(1_000), &account(ACCOUNT), Some(date(at(1_000))));
    assert!(!gov.admits(at(1_000), Lane::Writes), "absence keeps");
    let short = account(&ACCOUNT.replace(
        "\"paused\":[]",
        "\"paused\":[{\"scope\":\"writes\",\"until\":2000}]",
    ));
    gov.note_account(at(1_000), &short, Some(date(at(1_000))));
    assert_eq!(
        gov.wait_until(at(1_000), Lane::Writes),
        Some(at(5_000)),
        "the longer pause stands"
    );
    let long = account(&ACCOUNT.replace(
        "\"paused\":[]",
        "\"paused\":[{\"scope\":\"writes\",\"until\":9000},{\"scope\":\"reads\",\"until\":8000}]",
    ));
    gov.note_account(at(1_000), &long, Some(date(at(1_000))));
    assert_eq!(
        gov.wait_until(at(1_000), Lane::Writes),
        Some(at(9_000)),
        "the longer pause extends"
    );
    assert!(
        !gov.admits(at(1_000), Lane::Reads),
        "the reads pause adopts"
    );
    let skewed = account(&ACCOUNT.replace(
        "\"paused\":[]",
        "\"paused\":[{\"scope\":\"writes\",\"until\":9500}]",
    ));
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.note_account(at(10_000), &skewed, Some(date(at(9_000))));
    assert_eq!(
        gov.wait_until(at(10_000), Lane::Writes),
        Some(at(10_500)),
        "the remaining server time, owned from now"
    );
}

fn account_used(bytes: u64, objects: u64, storage: u64) -> AccountView {
    let text = ACCOUNT
        .replace("\"bytes\":0", &format!("\"bytes\":{bytes}"))
        .replace("\"objects\":0", &format!("\"objects\":{objects}"))
        .replace("\"storage\":100000000", &format!("\"storage\":{storage}"));
    account(&text)
}

#[test]
fn quota_storage_holds_growing_writes_until_room_retry_or_delete() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Storage)),
        &mut mid(),
    );
    assert!(gov.admits(at(0), Lane::Writes), "quota is per write");
    assert!(gov.admits(at(0), Lane::Reads), "reads go on");
    for class in [Class::C0, Class::C1, Class::C2] {
        assert!(
            !gov.quota_admits(class, true, false, false),
            "{class:?} growing waits"
        );
        assert!(
            gov.quota_admits(class, false, false, false),
            "{class:?} shrinking goes"
        );
        assert!(
            gov.quota_admits(class, true, false, true),
            "tombstones always go"
        );
    }
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(
        gov.quota_admits(Class::C2, true, false, false),
        "Retry lifts"
    );
    gov.report_remote(
        at(1_000),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Storage)),
        &mut mid(),
    );
    assert!(
        !gov.quota_admits(Class::C2, true, false, false),
        "the next 507 re-holds"
    );
    gov.note_account(at(1_000), &account(ACCOUNT), Some(date(at(1_000))));
    assert!(
        gov.quota_admits(Class::C2, true, false, false),
        "an Account showing room lifts"
    );
    gov.report_remote(
        at(1_000),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Storage)),
        &mut mid(),
    );
    gov.note_quota_delete(at(1_000), None);
    assert!(
        gov.quota_admits(Class::C2, true, false, false),
        "a confirmed local delete lifts"
    );
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Vaults)),
        &mut mid(),
    );
    assert!(
        gov.quota_admits(Class::C2, true, true, false),
        "vaults is driver-level"
    );
}

#[test]
fn quota_objects_holds_creates_until_room_retry_or_delete() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Objects)),
        &mut mid(),
    );
    for class in [Class::C0, Class::C1, Class::C2] {
        assert!(
            !gov.quota_admits(class, true, true, false),
            "{class:?} creates wait"
        );
        assert!(
            gov.quota_admits(class, true, false, false),
            "{class:?} edits go, even growing"
        );
        assert!(
            gov.quota_admits(class, true, false, true),
            "tombstones always go"
        );
        assert!(
            gov.quota_admits(class, true, true, true),
            "tombstones go even as creates"
        );
    }
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(
        gov.quota_admits(Class::C1, true, true, false),
        "Retry lifts"
    );
    gov.report_remote(
        at(1_000),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Objects)),
        &mut mid(),
    );
    gov.note_account(at(1_000), &account(ACCOUNT), Some(date(at(1_000))));
    assert!(
        gov.quota_admits(Class::C1, true, true, false),
        "an Account below the cap lifts"
    );
    gov.report_remote(
        at(1_000),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Objects)),
        &mut mid(),
    );
    gov.note_quota_delete(at(1_000), None);
    assert!(
        gov.quota_admits(Class::C1, true, true, false),
        "a confirmed local delete lifts"
    );
}

#[test]
fn near_cap_holds_classes_1_and_2_first() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.note_account(
        at(0),
        &account_used(96_000_000, 0, 100_000_000),
        Some(date(at(0))),
    );
    assert!(
        !gov.quota_admits(Class::C1, true, false, false),
        "class 1 growing waits"
    );
    assert!(
        !gov.quota_admits(Class::C2, true, false, false),
        "class 2 growing waits"
    );
    assert!(
        gov.quota_admits(Class::C0, true, false, false),
        "class 0 goes until its own 507"
    );
    assert!(
        gov.quota_admits(Class::C2, false, false, false),
        "shrinking writes go in every class"
    );
    assert!(
        gov.quota_admits(Class::C2, true, false, true),
        "tombstones go in every class"
    );
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Storage)),
        &mut mid(),
    );
    assert!(
        !gov.quota_admits(Class::C0, true, false, false),
        "class 0's 507 holds growing writes"
    );
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(
        gov.quota_admits(Class::C0, true, false, false),
        "Retry re-arms class 0"
    );
    assert!(
        gov.quota_admits(Class::C1, true, false, false),
        "Retry clears near-cap too"
    );
    gov.report_remote(
        at(1_000),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Storage)),
        &mut mid(),
    );
    assert!(
        !gov.quota_admits(Class::C0, true, false, false),
        "the next 507 re-holds"
    );
}

#[test]
fn near_cap_is_bytes_over_storage_minus_margin() {
    for (bytes, storage, near) in [
        (95_000_000, 100_000_000, true),
        (94_999_999, 100_000_000, false),
        (4_750_000_000, 5_000_000_000, true),
        (4_749_999_999, 5_000_000_000, false),
        (5_000_000, 10_000_000, true),
        (4_999_999, 10_000_000, false),
    ] {
        let mut gov = Governor::with_policy(Policy::Hosted);
        gov.note_account(at(0), &account_used(bytes, 0, storage), Some(date(at(0))));
        assert_eq!(
            gov.quota_admits(Class::C1, true, false, false),
            !near,
            "bytes {bytes} of {storage}"
        );
    }
}

#[test]
fn quota_holds_keep_without_room() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Storage)),
        &mut mid(),
    );
    gov.note_account(
        at(0),
        &account_used(96_000_000, 0, 100_000_000),
        Some(date(at(0))),
    );
    assert!(
        !gov.quota_admits(Class::C0, true, false, false),
        "a still-near Account keeps the storage hold"
    );
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Objects)),
        &mut mid(),
    );
    gov.note_account(
        at(0),
        &account_used(0, 20_000, 100_000_000),
        Some(date(at(0))),
    );
    assert!(
        !gov.quota_admits(Class::C0, true, true, false),
        "an Account at the cap keeps the objects hold"
    );
}

#[test]
fn quota_delete_lifts_holds_and_near_cap() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.note_account(
        at(0),
        &account_used(96_000_000, 0, 100_000_000),
        Some(date(at(0))),
    );
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Storage)),
        &mut mid(),
    );
    gov.note_quota_delete(at(0), None);
    assert!(
        gov.quota_admits(Class::C0, true, false, false),
        "class 0 retries"
    );
    assert!(
        gov.quota_admits(Class::C1, true, false, false),
        "classes 1–2 retry too"
    );
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Storage)),
        &mut mid(),
    );
    assert!(
        !gov.quota_admits(Class::C0, true, false, false),
        "the next 507 re-holds"
    );
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.note_quota_delete(at(0), None);
    assert!(
        gov.quota_admits(Class::C2, true, true, false),
        "nothing held"
    );
}

#[test]
fn report_remote_maps_success_and_neutral() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let op = get_op();
    gov.report_remote(
        at(0),
        &op,
        &Err(Fault::Busy { retry_after: None }),
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Reads), "backed off");
    gov.report_remote(at(0), &op, &Ok(listed()), &mut mid());
    assert!(gov.admits(at(0), Lane::Reads), "a success resets");
    for result in [
        Ok(Reply::Precondition {
            current: crate::remote::Current::Unknown,
        }),
        Err(Fault::NotFound),
        Err(Fault::NoResend {
            status: 400,
            max: None,
        }),
        Err(Fault::UploadExpired),
    ] {
        gov.report_remote(at(0), &op, &result, &mut mid());
        assert!(gov.admits(at(0), Lane::Reads), "neutral backs off nothing");
    }
}

#[test]
fn governor_thinning_busy_neutral_on_fenced_write_json_error_elsewhere() {
    let cases = [
        (get_op(), Some(Lane::Reads)),
        (
            RemoteOp::UploadAbort {
                upload: "abandoned".into(),
            },
            Some(Lane::Writes),
        ),
        (
            RemoteOp::UploadComplete {
                upload: "committing".into(),
                epoch: None,
            },
            None,
        ),
    ];
    for (op, backed_off) in cases {
        let mut gov = Governor::with_policy(Policy::Hosted);
        let now = at(0);
        gov.report_remote(now, &op, &Err(Fault::ThinningBusy(60_000)), &mut mid());
        for lane in [Lane::Reads, Lane::Writes] {
            assert_eq!(
                gov.wait_until(now, lane),
                (backed_off == Some(lane)).then(|| at(2_000))
            );
        }
        assert_eq!(gov.day_used(now), 1);
    }
}

#[test]
fn report_remote_maps_backoff_faults() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(at(0), &get_op(), &Err(Fault::Lost), &mut mid());
    assert!(!gov.admits(at(0), Lane::Reads), "lost pauses reads");
    assert!(!gov.admits(at(0), Lane::Writes), "lost pauses writes");
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Busy {
            retry_after: Some(30),
        }),
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Writes), "busy pauses writes");
    assert!(gov.admits(at(0), Lane::Reads), "reads go on");
    assert_eq!(gov.wait_until(at(0), Lane::Writes), Some(at(30_000)));
    for fault in [Fault::Refused(418), Fault::HashMismatch] {
        let mut gov = Governor::with_policy(Policy::Hosted);
        gov.report_remote(at(0), &put_op(), &Err(fault), &mut mid());
        assert!(!gov.admits(at(0), Lane::Writes), "its lane pauses");
        assert!(gov.admits(at(0), Lane::Reads), "reads go on");
    }
}

#[test]
fn account_calls_take_total_pace_and_count_the_day() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    for _ in 0..300 {
        gov.report_account(at(0), AccountOutcome::Neutral, &mut mid());
    }
    assert!(
        !gov.admits_account(at(0), AccountCall::Token),
        "the total bucket is spent"
    );
    assert_eq!(
        gov.wait_until_account(at(0), AccountCall::Token),
        Some(at(125))
    );
    assert!(gov.admits_account(at(125), AccountCall::Token), "refilled");
    gov.day = Some(0);
    gov.day_used = DAY_BUDGET - 1;
    gov.report_account(at(0), AccountOutcome::Neutral, &mut mid());
    assert!(!gov.admits(at(0), Lane::Reads), "the day is spent");
}

#[test]
fn an_account_call_sets_a_stop() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_account(
        at(0),
        AccountOutcome::Stop(StopKind::ClientTooOld),
        &mut mid(),
    );
    assert!(!gov.admits(at(0), Lane::Reads), "reads refuse");
    assert!(!gov.admits(at(0), Lane::Writes), "writes refuse");
    assert!(
        gov.admits_account(at(0), AccountCall::Meta),
        "the recheck goes"
    );
    for call in [
        AccountCall::Token,
        AccountCall::Open,
        AccountCall::Poll,
        AccountCall::VaultCreate,
    ] {
        assert!(
            !gov.admits_account(at(0), call),
            "{call:?} refuses under 426"
        );
    }
    assert_eq!(gov.stopped(), Some(StopKind::ClientTooOld));
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(!gov.admits(at(1_000), Lane::Reads), "still stopped");
    gov.clear_stop(StopKind::ClientTooOld);
    assert!(gov.admits(at(1_000), Lane::Reads), "its event clears");
}

#[test]
fn a_socket_close_sets_a_stop() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.set_stop(StopKind::Unauthorized);
    assert!(!gov.admits(at(0), Lane::Reads), "reads refuse");
    assert!(!gov.admits(at(0), Lane::Writes), "writes refuse");
    assert!(
        gov.admits_account(at(0), AccountCall::Open),
        "sign-in never refuses"
    );
    assert!(
        !gov.admits_account(at(0), AccountCall::Token),
        "token calls refuse"
    );
    assert_eq!(gov.stopped(), Some(StopKind::Unauthorized));
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(!gov.admits(at(1_000), Lane::Reads), "still stopped");
    gov.clear_stop(StopKind::Unauthorized);
    assert!(gov.admits(at(1_000), Lane::Reads), "its event clears");
}

#[test]
fn a_restart_counts_from_reserved() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.set_reserved(0, 400);
    gov.resume_day(at(0), 0, 400);
    assert_eq!(gov.day_used(at(0)), 400, "the count resumes");
    assert!(!gov.admits(at(0), Lane::Reads), "at reserved");
    gov.set_reserved(0, 600);
    assert!(gov.admits(at(0), Lane::Reads), "the next block");
    assert!(gov.retry(at(1_000)), "the tap counts");
    assert!(
        gov.day_used(at(1_000)) >= 400,
        "Retry keeps the count rising"
    );
    assert!(gov.admits(at(1_000), Lane::Reads), "the tap admits");
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.set_reserved(0, 400);
    gov.resume_day(at(DAY_MS), 0, 400);
    assert_eq!(gov.day_used(at(DAY_MS)), 0, "a new day");
    assert!(gov.admits(at(DAY_MS), Lane::Reads), "stale bounds rest");
}

#[test]
fn account_waits_arm_no_wake_under_a_stop() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_account(
        at(0),
        AccountOutcome::JsonError {
            retry_after: Some(30),
        },
        &mut mid(),
    );
    assert_eq!(
        gov.wait_until_account(at(0), AccountCall::Token),
        Some(at(30_000)),
        "the backoff arms first"
    );
    gov.set_stop(StopKind::Unauthorized);
    assert_eq!(
        gov.wait_until_account(at(0), AccountCall::Token),
        None,
        "a refused call arms no wake"
    );
    assert_eq!(
        gov.wait_until_account(at(0), AccountCall::Open),
        Some(at(30_000)),
        "an admitted call still arms"
    );
}

#[test]
fn aborts_go_past_the_write_stops() {
    for kind in [StopKind::ReadOnly, StopKind::Held] {
        let mut gov = Governor::with_policy(Policy::Hosted);
        gov.set_stop(kind);
        assert!(!gov.admits(at(0), Lane::Writes), "{kind:?} refuses writes");
        assert!(gov.admits_abort(at(0)), "{kind:?} never refuses an abort");
    }
    for kind in [StopKind::ClientTooOld, StopKind::Unauthorized] {
        let mut gov = Governor::with_policy(Policy::Hosted);
        gov.set_stop(kind);
        assert!(!gov.admits_abort(at(0)), "{kind:?} refuses the abort too");
    }
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        at(0),
        &put_op(),
        &Err(Fault::Busy {
            retry_after: Some(30),
        }),
        &mut mid(),
    );
    assert!(!gov.admits_abort(at(0)), "the backoff gates the abort");
    assert!(gov.admits_abort(at(30_000)), "past the backoff it goes");
}
#[test]
fn history_read_preserves_one_live_object_of_known_headroom() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let mut view = account(ACCOUNT);
    let margin = view.limits.object_max + 8 * 1024;
    view.usage.downloaded_today = view.usage.download_budget - margin - 10;
    gov.note_account(at(20_000), &view, Some(date(at(10_000))));
    assert_eq!(gov.history_read_wait(at(20_000), 10), None);
    assert_eq!(gov.history_read_wait(at(20_000), 11), Some(at(86_410_000)));
    assert!(gov.admits(at(20_000), Lane::Reads));

    let op = RemoteOp::Get {
        key: crate::model::Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap(),
    };
    let version = crate::model::Version::new("exact".into());
    gov.report_remote(
        at(20_000),
        &op,
        &Err(crate::remote::Fault::NotFound),
        &mut mid(),
    );
    assert_eq!(gov.history_read_wait(at(20_000), 10), None);
    gov.report_remote(
        at(20_000),
        &op,
        &Ok(Reply::Object {
            version,
            parts: 1,
            body: crate::remote::Body::inline(vec![0; 10]),
        }),
        &mut mid(),
    );
    assert_eq!(gov.history_read_wait(at(20_000), 1), Some(at(86_410_000)));
    assert_eq!(gov.history_read_wait(at(86_410_000), 1), None);
}
#[test]
fn c3b_history_yields_request_budget_before_account_and_at_midnight() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    for day in [0, DAY_MS] {
        gov.spend(day, Some(Lane::Reads));
        gov.day_used = DAY_BUDGET - 1;
        let now = at(day + 1_000);
        assert!(gov.admits(now, Lane::Reads));
        assert_eq!(gov.history_read_wait(now, 1), Some(at(day + DAY_MS)));
        assert_eq!(gov.history_read_wait(at(day + DAY_MS), 1), None);
        gov.note_account(now, &account(ACCOUNT), Some(date(now)));
        assert_eq!(gov.history_read_wait(now, 1), Some(at(day + DAY_MS)));
    }
}

#[test]
fn c3c_byte_reserve_after_account_midnight() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let view = account(ACCOUNT);
    let at = Millis::from_u64;

    gov.note_account(at(20_000), &view, Some(date(at(10_000))));
    let rollover = DAY_MS + 10_000;
    let room = view.limits.download_floor - view.limits.object_max - 8 * 1024;
    let op = RemoteOp::Get {
        key: crate::model::Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap(),
    };
    gov.report_remote(
        at(rollover),
        &op,
        &Ok(Reply::Object {
            version: crate::model::Version::new("exact".into()),
            parts: 1,
            body: crate::remote::Body::inline(vec![0; 10]),
        }),
        &mut || 0,
    );
    assert!(gov.admits(at(rollover), Lane::Reads));
    assert_eq!(gov.history_read_wait(at(rollover), room - 10), None);
    assert_eq!(
        gov.history_read_wait(at(rollover), room - 9),
        Some(at(rollover + DAY_MS))
    );
    assert_eq!(gov.history_read_wait(at(rollover + DAY_MS), room), None);
}

#[test]
fn c3c_byte_reserve_before_account() {
    let gov = Governor::with_policy(Policy::Hosted);
    assert_eq!(gov.history_read_wait(at(0), 300_000_000), Some(at(DAY_MS)));
    assert_eq!(gov.history_read_wait(at(0), 1), None);
}

#[test]
fn c3c_history_cannot_spend_another_vaults_bulk_allowance() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let at = Millis::from_u64(1_000);
    gov.add_day_allowance(at, 100);
    gov.day_used = DAY_BUDGET - BULK_BASE;
    assert!(gov.admits(at, Lane::Reads));
    assert_eq!(gov.history_read_wait(at, 1), Some(Millis::from_u64(DAY_MS)));
}

#[test]
fn readpath_socket_account_keeps_the_server_midnight() {
    let mut gov = Governor::with_policy(Policy::Hosted);
    let view = account(ACCOUNT);
    gov.note_account(at(20_000), &view, Some(date(at(10_000))));
    let midnight = gov.download_headroom.until;
    assert_eq!(midnight, DAY_MS + 10_000);
    gov.note_account(at(21_000), &view, None);
    assert_eq!(gov.download_headroom.until, midnight);
}

#[test]
fn readpath_a_cut_off_download_debits_the_server_charge() {
    let now = at(10_000);
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.note_account(now, &account(ACCOUNT), Some(date(now)));
    let before = gov.download_headroom.remaining;
    gov.report_remote_charged(
        now,
        &get_op(),
        &Err(Fault::UnusableResponse),
        126,
        &mut mid(),
    );
    assert_eq!(gov.download_headroom_at(now).remaining, before - 126);
}

#[test]
fn readpath_download_budget_zeroes_reserve_until_its_deadline() {
    use crate::hosted::{HostedError, Response, map_error};

    let now = at(10_000);
    let until = at(DAY_MS);
    let mut gov = Governor::with_policy(Policy::Hosted);
    let view = account(ACCOUNT);
    gov.note_account(now, &view, Some(date(now)));
    let res = Response::new(
        429,
        Vec::new(),
        br#"{"error":"download_budget","until":86400000}"#.to_vec(),
    );
    let HostedError::Budget {
        scope,
        until: Some(until_from_server),
        ..
    } = map_error(&res)
    else {
        panic!("download budget response must map to a timed budget fault");
    };
    assert_eq!(until_from_server, until);
    gov.report_remote(
        now,
        &get_op(),
        &Err(Fault::Budget {
            scope,
            wait: BudgetWait::For(until.as_u64() - now.as_u64()),
        }),
        &mut mid(),
    );
    assert_eq!(gov.download_headroom.remaining, 0);
    gov.note_account(at(11_000), &view, None);
    assert_eq!(gov.history_read_wait(at(11_000), 1), Some(until));
    assert_eq!(
        gov.download_headroom
            .at(DAY_MS, gov.server_at(at(DAY_MS)))
            .remaining,
        view.limits.download_floor
    );
}

const WALL_NOON: u64 = 1_799_150_400_000;

fn apart() -> Governor {
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.sync_wall(at(0), crate::model::WallMillis::from_unix_ms(WALL_NOON));
    gov
}

#[test]
fn t_c3_an_undated_account_before_any_dated_reply_never_holds_for_decades() {
    let mut gov = apart();
    let view = account(&ACCOUNT.replace(
        r#""paused":[]"#,
        &format!(
            r#""paused":[{{"scope":"writes","until":{}}}]"#,
            WALL_NOON + 1_000
        ),
    ));
    gov.note_account(at(0), &view, None);
    assert!(!gov.admits(at(999), Lane::Writes), "the second holds");
    assert_eq!(gov.wait_until(at(0), Lane::Writes), Some(at(1_000)));
    assert!(
        gov.admits(at(1_000), Lane::Writes),
        "and ends after a second"
    );
}

#[test]
fn t_c3_a_delayed_dated_reply_never_rewinds_the_server_clock() {
    let mut gov = apart();
    let wall = crate::model::WallMillis::from_unix_ms;
    let paused = |until: u64| {
        account(&ACCOUNT.replace(
            r#""paused":[]"#,
            &format!(r#""paused":[{{"scope":"reads","until":{until}}}]"#),
        ))
    };
    gov.note_account(at(10_000), &paused(0), Some(wall(WALL_NOON + 10_000)));
    gov.note_account(at(5_000), &paused(0), Some(wall(WALL_NOON - 3_600_000)));
    gov.note_account(at(10_000), &paused(WALL_NOON + 12_000), None);
    assert_eq!(
        gov.wait_until(at(10_000), Lane::Reads),
        Some(at(12_000)),
        "the undated pause reads against the newer calibration"
    );
}

#[test]
fn t_c3_midnight_deadlines_hold_with_origins_decades_apart() {
    let mut gov = apart();
    let half_day = DAY_MS / 2;
    gov.day = Some(gov.request_day(at(0)));
    gov.day_used = DAY_BUDGET;
    assert!(gov.day_spent(at(0)), "the day is spent");
    assert_eq!(
        gov.request_midnight_wall(at(0)).unix_ms(),
        WALL_NOON + half_day,
        "the display shows the wall's midnight"
    );
    assert_eq!(
        gov.wait_until(at(0), Lane::Reads),
        Some(at(half_day)),
        "the day reopens at midnight, half a day of elapsed time out"
    );
    assert_eq!(
        gov.history_read_wait(at(0), 1),
        Some(at(half_day)),
        "History's headroom waits for the same midnight"
    );
    assert!(
        gov.admits(at(half_day), Lane::Reads),
        "and the next day admits"
    );
    let mut gov = apart();
    gov.set_reserved(gov.request_day(at(0)), 10);
    gov.note_reserve_failed(at(0), gov.request_day(at(0)), 10);
    assert!(
        gov.reserve_until(at(0))
            .is_some_and(|until| until.as_u64() <= half_day),
        "the reserve's retry is bounded by the elapsed midnight"
    );
}

#[test]
fn t_fix3_a_late_older_account_view_replaces_nothing_newer() {
    let mut gov = apart();
    let wall = crate::model::WallMillis::from_unix_ms;
    let storage = 100_000_000;
    gov.report_remote(
        at(1_000),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Storage)),
        &mut mid(),
    );
    let full = account(
        &ACCOUNT
            .replace("\"bytes\":0", &format!("\"bytes\":{storage}"))
            .replace("\"downloadedToday\":0", "\"downloadedToday\":290000000"),
    );
    let older_receipt = gov.receipts.account(|| at(5_000), false);
    gov.note_account(at(10_000), &full, Some(wall(WALL_NOON + 10_000)));
    let remaining = gov.download_headroom.remaining;
    assert_eq!(remaining, 10_000_000, "the newer view's headroom");
    assert!(gov.near_cap && gov.quota_storage, "full: near cap and held");
    let older = account(&ACCOUNT.replace(
        r#""paused":[]"#,
        &format!(
            r#""paused":[{{"scope":"writes","until":{}}}]"#,
            WALL_NOON + 7_000
        ),
    ));
    gov.note_account_stamped(&older_receipt, &older, Some(wall(WALL_NOON + 5_000)));
    assert_eq!(gov.download_headroom.remaining, remaining, "headroom kept");
    assert!(gov.near_cap, "near-cap kept");
    assert!(gov.quota_storage, "the quota hold stays");
    assert_eq!(
        gov.wait_until(at(10_000), Lane::Writes),
        None,
        "its pause ended before the newer reading"
    );
    let older = account(&ACCOUNT.replace(
        r#""paused":[]"#,
        &format!(
            r#""paused":[{{"scope":"writes","until":{}}}]"#,
            WALL_NOON + 20_000
        ),
    ));
    gov.note_account_stamped(&older_receipt, &older, Some(wall(WALL_NOON + 5_000)));
    assert_eq!(
        gov.wait_until(at(10_000), Lane::Writes),
        Some(at(20_000)),
        "but a pause it shows still holds"
    );
    gov.note_account(at(12_000), &account(ACCOUNT), None);
    assert!(
        !gov.near_cap && !gov.quota_storage,
        "the newest view adopts"
    );
    assert_eq!(gov.download_headroom.remaining, 300_000_000);
}

#[test]
fn t_fix2_c2_delayed_roomy_account_cannot_clear_later_507_or_refund_post_snapshot_charge() {
    let wall = crate::model::WallMillis::from_unix_ms;
    let mut gov = apart();
    let prior = account(&ACCOUNT.replace("\"objectMax\":5066813", "\"objectMax\":1000000"));
    gov.note_account(at(90), &prior, Some(wall(WALL_NOON + 90)));
    let roomy = account(&ACCOUNT.replace("\"objectMax\":5066813", "\"objectMax\":4000000"));
    let roomy_receipt = gov.receipts.account(|| at(100), false);
    gov.report_remote(
        at(110),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Storage)),
        &mut mid(),
    );
    gov.report_remote(
        at(110),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Objects)),
        &mut mid(),
    );
    assert!(gov.quota_storage && gov.quota_objects);
    assert!(gov.note_account_stamped(&roomy_receipt, &roomy, Some(wall(WALL_NOON + 100))));
    assert!(
        gov.quota_storage,
        "delayed roomy reply must not clear a later 507 storage hold"
    );
    assert!(
        gov.quota_objects,
        "delayed roomy reply must not clear a later 507 objects hold"
    );
    assert_eq!(
        gov.download_headroom.margin,
        4_000_000 + LIVE_METADATA_MARGIN,
        "unrelated fields from the newer Account still apply"
    );
    assert!(gov.note_account(at(120), &roomy, Some(wall(WALL_NOON + 120))));
    assert!(
        !gov.quota_storage && !gov.quota_objects,
        "a fresh Account newer than the 507 lifts both holds"
    );

    let mut gov = apart();
    let snap_receipt = gov.receipts.account(|| at(100), false);
    let get_op = RemoteOp::Get {
        key: crate::model::Key::parse(&format!("f/{}", "a".repeat(26))).unwrap(),
    };
    gov.report_remote_charged(
        at(105),
        &get_op,
        &Ok(Reply::Aborted),
        25_000_000,
        &mut mid(),
    );
    assert!(gov.note_account_stamped(
        &snap_receipt,
        &account(ACCOUNT),
        Some(wall(WALL_NOON + 100))
    ));
    assert_eq!(
        gov.download_headroom_at(at(110)).remaining,
        275_000_000,
        "post-snapshot download charge must not be refunded"
    );
    let newer_view =
        account(&ACCOUNT.replace("\"downloadedToday\":0", "\"downloadedToday\":25000000"));
    assert!(gov.note_account(at(110), &newer_view, Some(wall(WALL_NOON + 110))));
    assert_eq!(
        gov.download_headroom_at(at(110)).remaining,
        275_000_000,
        "newer Account after the charge is not double-deducted"
    );
}

#[test]
fn t_fix2_c2_equal_millisecond_receipts_order_by_sequence_number() {
    let mut gov = apart();
    let wall = crate::model::WallMillis::from_unix_ms;
    let storage = 100_000_000;
    let first = gov.receipts.account(|| at(10_000), false);
    let second = gov.receipts.account(|| at(10_000), false);

    let full = account(
        &ACCOUNT
            .replace("\"bytes\":0", &format!("\"bytes\":{storage}"))
            .replace("\"downloadedToday\":0", "\"downloadedToday\":250000000"),
    );
    assert!(gov.note_account_stamped(&second, &full, Some(wall(WALL_NOON + 5_000))));
    assert_eq!(gov.download_headroom.remaining, 50_000_000);
    assert!(gov.near_cap);
    assert_eq!(gov.server_at(at(10_000)), wall(WALL_NOON + 5_000));

    let earlier_with_pause = account(&ACCOUNT.replace(
        r#""paused":[]"#,
        &format!(
            r#""paused":[{{"scope":"writes","until":{}}}]"#,
            WALL_NOON + 61_000
        ),
    ));
    assert!(
        !gov.note_account_stamped(&first, &earlier_with_pause, Some(wall(WALL_NOON + 1_000))),
        "same-ms earlier receipt must be dropped"
    );
    assert_eq!(gov.account_stamp(), Some(second.stamp));
    assert_eq!(
        gov.server_at(at(10_000)),
        wall(WALL_NOON + 5_000),
        "later receipt's Date survives"
    );
    assert!(gov.near_cap, "later receipt's near-cap survives");
    assert_eq!(
        gov.download_headroom.remaining, 50_000_000,
        "later receipt's headroom survives"
    );
    assert_eq!(
        gov.wait_until(at(10_000), Lane::Writes),
        Some(at(70_000)),
        "earlier receipt's independently valid pause still holds"
    );
}

#[test]
fn account_receipt_keeps_exact_byte_baselines_across_midnight_and_many_charges() {
    let midnight = DAY_MS * 30_000;
    let wall = WallMillis::from_unix_ms;
    let mut gov = Governor::with_policy(Policy::Hosted);
    gov.sync_wall(at(0), wall(midnight - 2_000));
    gov.receipts.charge(|| at(10), None, 100_000_000);
    let receipt = gov.receipts.account(|| at(100), false);
    for elapsed in 101..401 {
        gov.receipts.charge(|| at(elapsed), None, 10_000);
    }
    gov.receipts
        .charge(|| at(2_010), Some(wall(midnight + 10)), 4_000_000);
    let view = account(&ACCOUNT.replace("\"downloadedToday\":0", "\"downloadedToday\":100000000"));
    assert!(gov.note_account_stamped(&receipt, &view, Some(wall(midnight - 1_900))));
    assert_eq!(gov.download_headroom_at(at(1_999)).remaining, 197_000_000);
    assert_eq!(gov.download_headroom_at(at(2_011)).remaining, 296_000_000);
    gov.receipts
        .charge(|| at(1_999), Some(wall(midnight - 1)), 7);
    assert_eq!(gov.download_headroom_at(at(1_999)).remaining, 196_999_993);
    assert_eq!(gov.download_headroom_at(at(2_011)).remaining, 296_000_000);
}

#[test]
fn equal_clock_auth_receipt_uses_only_the_authenticated_accounts_meter() {
    let lobby = apart();
    let mut first = apart();
    let second = apart();
    first.receipts.charge(|| at(10), None, 9_000_000);
    second.receipts.charge(|| at(10), None, 90_000_000);
    let preceding = first.receipts.account(|| at(10), false);
    let auth = lobby.receipts.account(|| at(10), true);
    first.receipts.charge(|| at(10), None, 2_000_000);
    second.receipts.charge(|| at(10), None, 20_000_000);
    let view = account(&ACCOUNT.replace("\"downloadedToday\":0", "\"downloadedToday\":9000000"));
    assert!(first.note_account_stamped(&auth, &view, None));
    assert!(!first.note_account_stamped(&preceding, &account(ACCOUNT), None));
    assert_eq!(first.download_headroom_at(at(10)).remaining, 289_000_000);
    assert_eq!(
        second.download_headroom_at(at(10)).remaining,
        MIN_DOWNLOAD_BUDGET - 110_000_000
    );
}

#[test]
fn late_restrictions_cannot_undo_a_newer_roomy_account() {
    let mut gov = apart();
    let old = gov.receipts.stamp(|| at(10));
    assert!(gov.note_account(at(10), &account(ACCOUNT), None));
    for fault in [
        Fault::Stop(StopKind::ReadOnly),
        Fault::Stop(StopKind::Held),
        Fault::Quota(QuotaKind::Objects),
        Fault::Quota(QuotaKind::Storage),
        Fault::Budget {
            scope: BudgetScope::Download,
            wait: BudgetWait::For(10_000),
        },
    ] {
        gov.report_remote_stamped(at(11), old, &put_op(), &Err(fault), &mut mid());
    }
    assert_eq!(gov.stopped(), None);
    assert!(!gov.quota_storage);
    assert!(!gov.quota_objects);
    assert_eq!(gov.download_headroom_at(at(11)).remaining, 300_000_000);
}

#[test]
fn credential_rotation_keeps_a_newer_view_the_later_quota_hold_and_charges() {
    let active = SharedGovernor::with_policy(Policy::Hosted);
    let lobby = SharedGovernor::with_policy(Policy::Hosted);
    lobby
        .lock()
        .report_account(at(10), AccountOutcome::Success, &mut mid());
    let auth = lobby.receipts().account(|| at(10), true);
    let wall = date(at(10));
    let tracked =
        account(&ACCOUNT.replace("\"downloadedToday\":0", "\"downloadedToday\":17000000"));
    {
        let mut gov = active.lock();
        gov.note_account(at(10), &tracked, Some(wall));
        gov.report_remote(
            at(10),
            &put_op(),
            &Err(Fault::Quota(QuotaKind::Storage)),
            &mut mid(),
        );
        gov.set_stop(StopKind::Unauthorized);
    }
    active.receipts().charge(|| at(10), Some(wall), 3_000_000);
    let current = active.authenticate(&lobby, at(10), &auth, &account(ACCOUNT), Some(wall));
    assert_ne!(active.session(), current.session());
    assert!(
        active.lock_current().is_none(),
        "old credentials cannot publish"
    );
    let gov = current.lock_current().unwrap();
    assert_eq!(gov.latest_account().unwrap().1.usage, tracked.usage);
    assert_eq!(gov.download_headroom_at(at(10)).remaining, 280_000_000);
    assert_eq!(
        gov.day_used(at(10)),
        2,
        "lobby and active requests both count"
    );
    assert!(
        gov.quota_storage,
        "the hold after the winning view survives"
    );
    assert_eq!(gov.stopped(), None);
}

#[test]
fn an_unmetered_grant_keeps_known_headroom_and_quota() {
    let mut gov = apart();
    let tracked =
        account(&ACCOUNT.replace("\"downloadedToday\":0", "\"downloadedToday\":17000000"));
    let server = date(at(10));
    gov.note_account(at(10), &tracked, Some(server));
    gov.receipts.charge(|| at(10), Some(server), 3_000_000);
    gov.report_remote(
        at(10),
        &put_op(),
        &Err(Fault::Quota(QuotaKind::Storage)),
        &mut mid(),
    );
    let receipt = gov.receipts.account(|| at(10), false);
    let grant = account(ACCOUNT);
    assert!(gov.note_account_grant(&receipt, &grant, Some(server)));
    assert_eq!(gov.account_stamp(), Some(receipt.stamp));
    assert_eq!(gov.latest_account().unwrap().1.usage, tracked.usage);
    assert!(gov.quota_storage);
    assert_eq!(gov.download_headroom_at(at(10)).remaining, 280_000_000);
}

#[test]
fn a_grant_and_a_meter_merge_in_either_handler_order() {
    let mut original = apart();
    let server = date(at(10));
    original.note_account(at(10), &account(ACCOUNT), Some(server));
    original.receipts.charge(|| at(20), Some(server), 5_000_000);
    let meter_receipt = original.receipts.account(|| at(20), false);
    original.receipts.charge(|| at(25), Some(server), 3_000_000);
    let grant_receipt = original.receipts.account(|| at(30), false);
    let restriction = original.receipts.stamp(|| at(40));

    let mut measured = account(ACCOUNT);
    measured.usage.bytes = 98_000_000;
    measured.usage.objects = 20;
    measured.usage.downloaded_today = 17_000_000;
    let mut grant = account(ACCOUNT);
    grant.state = AccountState::Active;
    grant.limits.storage = 1_000_000_000;
    grant.limits.download_floor = 600_000_000;
    grant.usage.devices = 2;
    for grant_first in [true, false] {
        let mut gov = original.clone();
        gov.note_quota_stamped(restriction, QuotaKind::Objects);
        if grant_first {
            gov.note_account_grant(&grant_receipt, &grant, Some(server));
        }
        gov.note_account_stamped(&meter_receipt, &measured, Some(server));
        if !grant_first {
            gov.note_account_grant(&grant_receipt, &grant, Some(server));
        }
        let (stamp, merged) = gov.latest_account().unwrap();
        assert_eq!(stamp, grant_receipt.stamp);
        assert_eq!(merged.usage.bytes, 98_000_000, "the newest meter survives");
        assert_eq!(merged.usage.objects, 20);
        assert_eq!(merged.usage.devices, 2);
        assert_eq!(merged.limits, grant.limits);
        assert_eq!(merged.state, AccountState::Active);
        assert!(!gov.near_cap(), "near-cap uses the winning limit");
        assert!(gov.quota_objects, "the later 507 still holds");
        assert_eq!(gov.download_headroom_at(at(40)).remaining, 280_000_000);
        assert_eq!(gov.download_headroom.budget_floor, 600_000_000);
    }
}

#[test]
fn a_dated_grant_uses_the_new_days_floor_and_charges_after_recalibration() {
    let wall = WallMillis::from_unix_ms;
    let midnight = WALL_NOON - WALL_NOON % DAY_MS + DAY_MS;
    let mut measured = account(ACCOUNT);
    measured.usage.downloaded_today = 298_000_000;
    let mut grant = account(ACCOUNT);
    grant.limits.download_floor = 600_000_000;

    for exhausted in [false, true] {
        let mut gov = apart();
        gov.note_account(at(1_000), &measured, Some(wall(midnight - 10_000)));
        assert_eq!(gov.download_headroom_at(at(1_000)).remaining, 2_000_000);
        if exhausted {
            let pause = gov.receipts.stamp(|| at(1_500));
            gov.report_account_stamped(
                pause,
                AccountOutcome::DownloadBudget {
                    wait: BudgetWait::For(20_000),
                    retry_after: None,
                },
                &mut mid(),
            );
        }

        let receipt = gov.receipts.account(|| at(2_000), false);
        gov.note_account_grant(&receipt, &grant, Some(wall(midnight + 500)));
        gov.receipts.charge(|| at(2_500), None, 1_000_000);
        let headroom = gov.download_headroom_at(at(2_500));
        if exhausted {
            assert_eq!(
                headroom.remaining, 0,
                "the explicit server hold still stands"
            );
            assert_eq!(headroom.until, 21_500);
            assert_eq!(gov.download_headroom_at(at(21_500)).remaining, 599_000_000);
        } else {
            assert_eq!(
                headroom.remaining, 599_000_000,
                "yesterday's meter cannot limit today"
            );
            assert_eq!(headroom.until, 1_500 + DAY_MS);
        }
    }
}

#[test]
fn a_dated_grant_keeps_the_meter_when_midnight_moves_later() {
    let wall = WallMillis::from_unix_ms;
    let midnight = WALL_NOON - WALL_NOON % DAY_MS + DAY_MS;
    let mut gov = apart();
    let mut measured = account(ACCOUNT);
    measured.usage.downloaded_today = 298_000_000;
    gov.note_account(at(1_000), &measured, Some(wall(midnight - 10_000)));

    let receipt = gov.receipts.account(|| at(2_000), false);
    gov.note_account_grant(&receipt, &account(ACCOUNT), Some(wall(midnight - 30_000)));
    gov.receipts.charge(|| at(12_000), None, 1_000_000);
    let headroom = gov.download_headroom_at(at(12_000));
    assert_eq!(
        headroom.remaining, 1_000_000,
        "the earlier deadline did not end this day"
    );
    assert_eq!(headroom.until, 32_000);
}

#[test]
fn a_download_429_after_recalibrated_day_rollover_does_not_stretch_to_stale_midnight() {
    let wall = WallMillis::from_unix_ms;
    let midnight = WALL_NOON - WALL_NOON % DAY_MS + DAY_MS;
    let mut gov = apart();
    gov.sync_wall(at(1_000), wall(midnight - 6 * 3_600_000));
    let mut zero = account(ACCOUNT);
    zero.usage.downloaded_today = zero.usage.download_budget;
    gov.note_account(at(1_000), &zero, None);
    assert_eq!(gov.download_headroom.remaining, 0);
    assert!(!gov.download_headroom.exhausted);
    assert_eq!(gov.download_headroom.until, 1_000 + 6 * 3_600_000);

    let receipt = gov.receipts.account(|| at(2_000), false);
    gov.note_account_grant(&receipt, &account(ACCOUNT), Some(wall(midnight + 500)));

    let pause = gov.receipts.stamp(|| at(3_000));
    gov.report_account_stamped(
        pause,
        AccountOutcome::DownloadBudget {
            wait: BudgetWait::For(20_000),
            retry_after: None,
        },
        &mut mid(),
    );
    let headroom = gov.download_headroom_at(at(3_000));
    assert_eq!(headroom.remaining, 0);
    assert_eq!(headroom.until, 23_000);

    let longer = gov.receipts.stamp(|| at(4_000));
    gov.report_account_stamped(
        longer,
        AccountOutcome::DownloadBudget {
            wait: BudgetWait::For(60_000),
            retry_after: None,
        },
        &mut mid(),
    );
    let shorter = gov.receipts.stamp(|| at(14_000));
    gov.report_account_stamped(
        shorter,
        AccountOutcome::DownloadBudget {
            wait: BudgetWait::For(20_000),
            retry_after: None,
        },
        &mut mid(),
    );
    let headroom = gov.download_headroom_at(at(14_000));
    assert_eq!(headroom.remaining, 0);
    assert_eq!(headroom.until, 64_000);
}
