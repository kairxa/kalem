use super::*;
use crate::sync::stub::{Answer, Stub};

pub(super) const TOKEN: &str =
    "ks1_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

pub(super) const NOW: u64 = 1799150400000;

pub(super) trait FlowErr {
    fn flow_err(self, msg: &str) -> FlowError;
}

impl<T> FlowErr for Result<T, FlowError> {
    fn flow_err(self, msg: &str) -> FlowError {
        match self {
            Err(error) => error,
            Ok(_) => panic!("{msg}"),
        }
    }
}

pub(super) fn id(letter: char) -> String {
    format!("{letter}{}", "a".repeat(25))
}

pub(super) fn meta_json(min_client: &str, blocked: &str) -> String {
    format!(
        r#"{{"api":1,"contract":"0.13","minClient":"{min_client}","blockedClients":{blocked},"kdfFloor":{{"m":65536,"t":3,"p":4}},"limits":{{"trial":{{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3}},"paid":{{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4}}}},"singlePutMax":67108864,"partSize":16777216,"notices":"2027-01-05.1","checkout":true,"checkoutUrl":"https://kalem.ink/sync/checkout"}}"#
    )
}

#[test]
fn account_fans_pauses_holds_and_stops() {
    use kalem_sync_engine::hosted::StopKind;
    use kalem_sync_engine::model::Lane;
    let paused = r#"[{"scope":"writes","until":1799154000000}]"#;
    let held = r#"{"code":"held","day":"2027-01-05","actBy":null}"#;
    let body = account_json("read_only", held, paused);
    let stub = Stub::start(move |_| {
        Answer::json(200, &body).header("Date", "Tue, 05 Jan 2027 12:00:00 GMT")
    });
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let now = Millis::from_u64(1799150400000 - 3600 * 1000);
    let viewed = account(&http, &gov, now, TOKEN).expect("the stub answers");
    assert_eq!(
        viewed.state,
        kalem_sync_engine::hosted::account::AccountState::ReadOnly
    );
    assert!(!gov.lock().admits(now, Lane::Writes));
    assert!(gov.lock().admits(now, Lane::Reads));
    gov.lock().set_stop(StopKind::ReadOnly);
    gov.lock().set_stop(StopKind::Held);
    let body = account_json("trial", "null", "[]");
    let stub = Stub::start(move |_| Answer::json(200, &body));
    let http = door(&stub);
    account(&http, &gov, now, TOKEN).expect("the stub answers");
    assert_eq!(gov.lock().stopped(), None);
}

#[test]
fn account_delete_ends_or_reports_a_bad_key() {
    let stub = Stub::start(|_| Answer::status(202));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let auth = auth_key();
    let out =
        account_delete(&http, &gov, Millis::from_u64(NOW), TOKEN, &auth).expect("the stub answers");
    assert!(matches!(out, AccountDeleteOut::Deleted));
    assert_eq!(stub.seen()[0].path, "/v1/account/delete");
    let stub = Stub::start(|_| Answer::json(401, r#"{"error":"bad_credentials"}"#));
    let http = door(&stub);
    let out = account_delete(&http, &gov, Millis::from_u64(NOW), TOKEN, &auth)
        .expect("a 401 is an answer");
    assert!(matches!(out, AccountDeleteOut::BadCredentials));
}

#[test]
fn devices_list_patches_and_deletes() {
    let label = kalem_sync_engine::crypto::encoding::to_b64url(b"sealed-label");
    let list = format!(
        r#"{{"devices":[{{"id":"{}","platform":"linux","label":"{label}","createdDay":"2027-01-04","seenDay":"2027-01-05","current":true}},{{"id":"{}","platform":"windows","label":null,"createdDay":"2027-01-03","seenDay":"2027-01-04","current":false}}]}}"#,
        id('r'),
        id('s')
    );
    let stub = Stub::start(move |_| Answer::json(200, &list));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let now = Millis::from_u64(NOW);
    let rows = devices(&http, &gov, now, TOKEN).expect("the stub answers");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id, id('r'));
    assert!(rows[0].current);
    assert_eq!(
        rows[0].label.as_ref().map(|l| l.as_slice()),
        Some(b"sealed-label".as_slice())
    );
    assert!(rows[1].label.is_none());
    assert_eq!(stub.seen()[0].path, "/v1/devices");
    let stub = Stub::start(|_| Answer::status(204));
    let http = door(&stub);
    let out = device_patch(&http, &gov, now, TOKEN, &id('r'), b"new-sealed-label")
        .expect("the stub answers");
    assert!(matches!(out, PatchOut::Patched));
    assert_eq!(stub.seen()[0].method, "PATCH");
    assert_eq!(stub.seen()[0].path, format!("/v1/devices/{}", id('r')));
    let stub = Stub::start(|_| Answer::json(404, r#"{"error":"not_found"}"#));
    let http = door(&stub);
    let out = device_patch(&http, &gov, now, TOKEN, &id('r'), b"new-sealed-label")
        .expect("a 404 is an answer");
    assert!(matches!(out, PatchOut::Gone));
    let stub = Stub::start(|_| Answer::status(204));
    let http = door(&stub);
    device_delete(&http, &gov, now, TOKEN, &id('s')).expect("the stub answers");
    assert_eq!(stub.seen()[0].method, "DELETE");
    let stub = Stub::start(|_| Answer::json(404, r#"{"error":"not_found"}"#));
    let http = door(&stub);
    device_delete(&http, &gov, now, TOKEN, &id('s')).expect("a gone delete succeeds");
}

#[test]
fn redeem_reads_its_account_and_its_three_refusals() {
    let account = account_json("active", "null", "[]");
    let body = format!(r#"{{"account":{account}}}"#);
    let stub = Stub::start(move |_| Answer::json(200, &body));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let out = redeem(
        &http,
        &gov,
        Millis::from_u64(NOW),
        TOKEN,
        "KALEM-2027-FRIEND",
    )
    .expect("the stub answers");
    match out {
        RedeemOut::Redeemed(viewed) => {
            assert_eq!(
                viewed.state,
                kalem_sync_engine::hosted::account::AccountState::Active
            );
        }
        _ => panic!("a redeem parses"),
    }
    let seen = stub.seen();
    let sent: serde_json::Value = serde_json::from_slice(&seen[0].body).expect("the body is JSON");
    assert_eq!(sent["code"], "KALEM-2027-FRIEND");
    for (status, error, want) in [
        (404, "code_unknown", "unknown"),
        (409, "code_used", "used"),
        (409, "not_applicable", "applicable"),
    ] {
        let stub = Stub::start(move |_| Answer::json(status, &format!(r#"{{"error":"{error}"}}"#)));
        let http = door(&stub);
        let out = redeem(
            &http,
            &gov,
            Millis::from_u64(NOW),
            TOKEN,
            "KALEM-2027-FRIEND",
        )
        .expect("a refusal is an answer");
        match want {
            "unknown" => assert!(matches!(out, RedeemOut::CodeUnknown)),
            "used" => assert!(matches!(out, RedeemOut::CodeUsed)),
            _ => assert!(matches!(out, RedeemOut::NotApplicable)),
        }
    }
}

#[test]
fn billing_reads_its_rows() {
    let stub = Stub::start(|_| {
        Answer::json(
            200,
            r#"{"subscriptions":[{"status":"active","until":1796100000000,"endedAt":null},{"status":"refunded","until":1793500000000,"endedAt":1793000000000}]}"#,
        )
    });
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let viewed = billing(&http, &gov, Millis::from_u64(NOW), TOKEN).expect("the stub answers");
    assert_eq!(viewed.subscriptions.len(), 2);
    assert_eq!(viewed.subscriptions[0].status, "active");
    assert_eq!(viewed.subscriptions[0].ended_at, None);
    assert_eq!(
        viewed.subscriptions[1].ended_at,
        Some(Millis::from_u64(1793000000000))
    );
    assert_eq!(stub.seen()[0].path, "/v1/billing");
}

#[test]
fn portal_reads_its_link_or_no_customer() {
    let stub = Stub::start(|_| Answer::json(200, r#"{"url":"https://billing.kalem.ink/p/9f2k"}"#));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let out = portal(&http, &gov, Millis::from_u64(NOW), TOKEN).expect("the stub answers");
    match out {
        PortalOut::Portal(viewed) => {
            assert_eq!(viewed.url, "https://billing.kalem.ink/p/9f2k");
        }
        _ => panic!("a portal parses"),
    }
    assert!(stub.seen()[0].body.is_empty());
    let stub = Stub::start(|_| Answer::json(404, r#"{"error":"no_customer"}"#));
    let http = door(&stub);
    let out = portal(&http, &gov, Millis::from_u64(NOW), TOKEN).expect("a 404 is an answer");
    assert!(matches!(out, PortalOut::NoCustomer));
}

#[test]
fn meta_reads_without_auth_and_clears_426_by_version() {
    use kalem_sync_engine::hosted::StopKind;
    let body = meta_json("0.1.0-alpha.1", "[]");
    let stub = Stub::start(move |_| Answer::json(200, &body));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    gov.lock().set_stop(StopKind::ClientTooOld);
    let viewed = meta(&http, &gov, Millis::from_u64(NOW)).expect("the stub answers");
    assert_eq!(viewed.contract, "0.13");
    assert_eq!(gov.lock().stopped(), None);
    let seen = stub.seen();
    assert_eq!(seen[0].method, "GET");
    assert_eq!(seen[0].path, "/v1/meta");
    assert_eq!(seen[0].header("authorization"), None);
}

#[test]
fn meta_keeps_426_below_min_or_blocked_or_unparsable() {
    let body = meta_json("0.2.0", "[]");
    let viewed = must(parse_meta(&canned(200, &[], body.as_bytes())));
    assert!(!meta_clears_426(&viewed, "0.1.0-alpha.4"));
    assert!(!meta_clears_426(&viewed, "0.2.0-alpha.2"));
    let body = meta_json("0.1.0-alpha.1", r#"["0.1.0-alpha.4"]"#);
    let viewed = must(parse_meta(&canned(200, &[], body.as_bytes())));
    assert!(!meta_clears_426(&viewed, "0.1.0-alpha.4"));
    let body = meta_json("0.1.0-alpha.1", "[]");
    let viewed = must(parse_meta(&canned(200, &[], body.as_bytes())));
    assert!(meta_clears_426(&viewed, "0.1.0-alpha.4"));
    assert!(!meta_clears_426(&viewed, "not-a-version"));
    let body = meta_json("soon", "[]");
    let viewed = must(parse_meta(&canned(200, &[], body.as_bytes())));
    assert!(!meta_clears_426(&viewed, "0.1.0-alpha.4"));
    let body = meta_json("0.1.0-alpha.1", r#"["soon"]"#);
    let viewed = must(parse_meta(&canned(200, &[], body.as_bytes())));
    assert!(meta_clears_426(&viewed, "0.1.0-alpha.4"));
}

#[test]
fn meta_sizes_trip_update_kalem() {
    let body = meta_json("0.1.0-alpha.1", "[]");
    let viewed = must(parse_meta(&canned(200, &[], body.as_bytes())));
    assert!(meta_sizes_ok(&viewed));
    for (field, value) in [("singlePutMax", 1u64), ("partSize", 1u64), ("api", 2u64)] {
        let mut map: serde_json::Value = serde_json::from_str(&body).expect("the fixture is JSON");
        map[field] = serde_json::Value::from(value);
        let viewed = must(parse_meta(&canned(200, &[], map.to_string().as_bytes())));
        assert!(!meta_sizes_ok(&viewed), "{field}");
    }
}

#[test]
fn ticket_carries_the_bearer_token() {
    let stub = Stub::start(|_| Answer::json(200, &format!(r#"{{"ticket":"{TICKET_TEXT}"}}"#)));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let ticket = ticket(&http, &gov, Millis::from_u64(NOW), TOKEN).expect("the stub answers");
    assert_eq!(ticket.expose(), TICKET_TEXT);
    let seen = stub.seen();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v1/live/ticket");
    assert!(seen[0].header("authorization").is_some());
    assert!(seen[0].body.is_empty());
}

#[test]
fn vault_create_sends_no_body_and_returns_its_id() {
    let stub = Stub::start(|_| Answer::status(201).header("Kalem-Vault-Epoch", "fixture-epoch"));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let rpid = id('u');
    let out = vault_create(&http, &gov, Millis::from_u64(NOW), TOKEN, &rpid, &|| {
        panic!("no clash, no regen")
    })
    .expect("the stub answers");
    assert_eq!(out, rpid);
    let seen = stub.seen();
    assert_eq!(seen[0].method, "PUT");
    assert_eq!(seen[0].path, format!("/v1/vaults/{rpid}"));
    assert_eq!(seen[0].header("if-none-match"), Some("*"));
    assert_eq!(seen[0].header("kalem-project-claim"), None);
    assert!(seen[0].body.is_empty());
}

#[test]
fn vault_create_once_sends_project_claim_and_maps_409_project_claimed() {
    let claim = "ab".repeat(32);
    let existing = id('w');
    let body = format!(r#"{{"error":"project_claimed","vault":"{existing}"}}"#);
    let stub = Stub::start(move |_| Answer::json(409, &body));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let rpid = id('u');
    let out = vault_create_once(
        &http,
        &gov,
        Millis::from_u64(NOW),
        TOKEN,
        &rpid,
        Some(&claim),
    )
    .expect("409 project_claimed is a typed create outcome");
    assert!(matches!(out, VaultCreateOut::ProjectClaimed(ref v) if v == &existing));
    let seen = stub.seen();
    assert_eq!(seen[0].header("kalem-project-claim"), Some(claim.as_str()));
    assert!(
        gov.lock()
            .admits_account(Millis::from_u64(NOW), AccountCall::Token),
        "409 project_claimed must not back off the account class"
    );
    let bad_stub = Stub::start(|_| Answer::json(409, r#"{"error":"project_claimed"}"#));
    let bad_http = door(&bad_stub);
    assert!(matches!(
        vault_create_once(
            &bad_http,
            &gov,
            Millis::from_u64(NOW),
            TOKEN,
            &rpid,
            Some(&claim)
        ),
        Err(FlowError::Failed { status: Some(409) })
    ));
}

#[test]
fn vault_create_retries_once_on_clash_then_fails_loud() {
    let first = id('u');
    let second = id('v');
    let worker = second.clone();
    let stub = Stub::start(move |seen| {
        if seen.path.ends_with(&worker) {
            Answer::status(201).header("Kalem-Vault-Epoch", "fixture-epoch")
        } else {
            Answer::json(412, r#"{"error":"precondition_failed"}"#)
        }
    });
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let regen = std::sync::Mutex::new(0u32);
    let out = vault_create(&http, &gov, Millis::from_u64(NOW), TOKEN, &first, &|| {
        *regen.lock().unwrap_or_else(|p| p.into_inner()) += 1;
        second.clone()
    })
    .expect("the retry lands");
    assert_eq!(out, second);
    assert_eq!(*regen.lock().unwrap_or_else(|p| p.into_inner()), 1);
    let seen = stub.seen();
    assert_eq!(seen.len(), 2);
    let stub = Stub::start(|_| Answer::json(412, r#"{"error":"precondition_failed"}"#));
    let http = door(&stub);
    let err = vault_create(&http, &gov, Millis::from_u64(NOW), TOKEN, &first, &|| {
        second.clone()
    })
    .flow_err("the second clash fails loud");
    assert_eq!(err, FlowError::Clash);
}

#[test]
fn vault_create_surfaces_quota_vaults_and_stops() {
    let stub = Stub::start(|_| Answer::json(507, r#"{"error":"quota_vaults"}"#));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let err = vault_create(&http, &gov, Millis::from_u64(NOW), TOKEN, &id('u'), &|| {
        id('v')
    })
    .flow_err("no vaults left");
    assert_eq!(err, FlowError::QuotaVaults);
    let stub =
        Stub::start(|_| Answer::json(402, r#"{"error":"payment_required","state":"read_only"}"#));
    let http = door(&stub);
    let err = vault_create(&http, &gov, Millis::from_u64(NOW), TOKEN, &id('u'), &|| {
        id('v')
    })
    .flow_err("a 402 stops");
    assert_eq!(
        err,
        FlowError::Stopped(kalem_sync_engine::hosted::StopKind::ReadOnly)
    );
}

#[test]
fn vault_delete_reads_purge_on_gone_and_bad_keys() {
    let stub = Stub::start(|_| Answer::json(202, r#"{"purgeOn":1794709600000}"#));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let auth = auth_key();
    let out = vault_delete(&http, &gov, Millis::from_u64(NOW), TOKEN, VAULT, &auth)
        .expect("the stub answers");
    match out {
        VaultDeleteOut::PurgeOn(when) => {
            assert_eq!(when, Millis::from_u64(1794709600000));
        }
        _ => panic!("purgeOn parses"),
    }
    assert_eq!(stub.seen()[0].path, format!("/v1/vaults/{VAULT}/delete"));
    let stub = Stub::start(|_| Answer::json(404, r#"{"error":"not_found"}"#));
    let http = door(&stub);
    let out = vault_delete(&http, &gov, Millis::from_u64(NOW), TOKEN, VAULT, &auth)
        .expect("a 404 is an answer");
    assert!(matches!(out, VaultDeleteOut::Gone));
    let stub = Stub::start(|_| Answer::json(401, r#"{"error":"bad_credentials"}"#));
    let http = door(&stub);
    let out = vault_delete(&http, &gov, Millis::from_u64(NOW), TOKEN, VAULT, &auth)
        .expect("a 401 is an answer");
    assert!(matches!(out, VaultDeleteOut::BadCredentials));
}

fn vault_row(id: &str, cursor: &str) -> String {
    format!(
        r#"{{"id":"{id}","bytes":100,"objects":2,"createdDay":"2027-01-04","cursor":"{cursor}"}}"#
    )
}

#[test]
fn vaults_list_accepts_empty_and_full_inventory_and_poll_accepts_304() {
    for count in [0, 1_000] {
        let rows = (0..count)
            .map(|index| vault_row(&ordered_vault_id(index), "cursor-1"))
            .collect::<Vec<_>>()
            .join(",");
        let stub = Stub::start(move |_| {
            Answer::json(200, &format!(r#"{{"vaults":[{rows}],"next":null}}"#))
        });
        let http = door(&stub);
        let gov = SharedGovernor::new();
        let rows = vaults_list(&http, &gov, Millis::from_u64(NOW), TOKEN).unwrap();
        assert_eq!(rows.len(), count);
        if let Some(last) = rows.last() {
            assert_eq!(last.id, ordered_vault_id(count - 1));
            assert_eq!(last.bytes, 100);
            assert_eq!(last.cursor, "cursor-1");
        }
        let seen = stub.seen();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].path, "/v1/vaults?limit=1000");
        assert!(seen[0].header("if-none-match").is_none());
    }
    let stub = Stub::start(|_| Answer::status(304));
    let http = door(&stub);
    let gov = SharedGovernor::new();
    let out = vaults_poll(
        &http,
        &gov,
        Millis::from_u64(NOW),
        TOKEN,
        Some("\"etag-1\""),
    )
    .expect("a conditional poll may answer 304");
    assert!(matches!(out, VaultsOut::NotModified));
    assert_eq!(stub.seen()[0].path, "/v1/vaults?limit=1000");
    assert_eq!(stub.seen()[0].header("if-none-match"), Some("\"etag-1\""));
    assert!(vaults_list(&http, &gov, Millis::from_u64(NOW), TOKEN).is_err());
}

#[test]
fn t_fix2_c2_crossed_http_callers_keep_newer_view_and_equal_ms_order() {
    use crate::sync::worker::Govs;
    use kalem_sync_engine::gov::Policy;
    use kalem_sync_engine::model::{Lane, WallMillis};
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::sync::{Arc, Condvar, Mutex};

    const DATE_A: &str = "Tue, 05 Jan 2027 12:00:05 GMT";
    const DATE_A_MS: u64 = 1_799_150_405_000;
    const DATE_B: &str = "Tue, 05 Jan 2027 12:00:10 GMT";
    const ACCOUNT_ID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";

    for (equal_ms, before_report) in [(false, false), (true, false), (true, true)] {
        let elapsed_ms = Arc::new(AtomicU64::new(5_000));
        let wall_ms = Arc::new(AtomicU64::new(DATE_A_MS));
        let make_clock = |src: &Arc<AtomicU64>| -> crate::sync::worker::Clock {
            let src = Arc::clone(src);
            Arc::new(move || Millis::from_u64(src.load(Ordering::SeqCst)))
        };
        let make_wall = |src: &Arc<AtomicU64>| -> crate::sync::worker::WallClock {
            let src = Arc::clone(src);
            Arc::new(move || WallMillis::from_unix_ms(src.load(Ordering::SeqCst)))
        };

        let body_a = account_json(
            "active",
            "null",
            &format!(r#"[{{"scope":"writes","until":{}}}]"#, DATE_A_MS + 120_000),
        )
        .replace("\"objectMax\":5066813", "\"objectMax\":10000000")
        .replace("\"deleteOn\":1794709600000", "\"deleteOn\":100");
        let body_b = account_json("active", "null", "[]")
            .replace("\"bytes\":0", "\"bytes\":99000000")
            .replace("\"downloadedToday\":0", "\"downloadedToday\":250000000")
            .replace("\"objectMax\":5066813", "\"objectMax\":4000000")
            .replace("\"deleteOn\":1794709600000", "\"deleteOn\":200");

        let req_n = Arc::new(AtomicUsize::new(0));
        let req_n_in = Arc::clone(&req_n);
        let stub = Stub::start(move |_| {
            let idx = req_n_in.fetch_add(1, Ordering::SeqCst);
            if idx == 0 {
                Answer::json(200, &body_a).header("Date", DATE_A)
            } else {
                Answer::json(200, &body_b).header("Date", DATE_B)
            }
        });

        let gov = SharedGovernor::with_policy(Policy::Hosted);
        let govs = Govs::default();
        govs.adopt(ACCOUNT_ID, gov.clone());

        let http_a = Http::for_test_with_clocks(
            stub.base(),
            timeouts(),
            make_clock(&elapsed_ms),
            make_wall(&wall_ms),
        );
        let http_b = Http::for_test_with_clocks(
            stub.base(),
            timeouts(),
            make_clock(&elapsed_ms),
            make_wall(&wall_ms),
        );

        let gate = Arc::new((Mutex::new((false, false)), Condvar::new()));
        let gate_in = Arc::clone(&gate);
        let pause = move || {
            let (lock, cv) = &*gate_in;
            let mut state = lock.lock().unwrap();
            state.0 = true;
            cv.notify_all();
            while !state.1 {
                state = cv.wait(state).unwrap();
            }
        };
        if before_report {
            http_a.on_account_reply(Arc::new(move |_, _| {
                pause();
                false
            }));
        } else {
            http_a.on_after_report(Arc::new(move |_| pause()));
        }

        let gov_a = gov.clone();
        let thread_a = std::thread::spawn(move || {
            let (view, stamp) =
                account_stamped(&http_a, &gov_a, Millis::from_u64(5_000), TOKEN).expect("A ok");
            (view, stamp)
        });

        {
            let (lock, cv) = &*gate;
            let mut state = lock.lock().unwrap();
            while !state.0 {
                state = cv.wait(state).unwrap();
            }
        }
        assert_eq!(
            gov.lock().day_used(Millis::from_u64(5_000)),
            u64::from(!before_report),
            "A reports only when it gets through the selected seam"
        );

        let b_at = if equal_ms { 5_000 } else { 10_000 };
        elapsed_ms.store(b_at, Ordering::SeqCst);
        let (_view_b, stamp_b) =
            account_stamped(&http_b, &gov, Millis::from_u64(b_at), TOKEN).expect("B ok");
        if !equal_ms {
            elapsed_ms.store(15_000, Ordering::SeqCst);
        }
        {
            let (lock, cv) = &*gate;
            let mut state = lock.lock().unwrap();
            state.1 = true;
            cv.notify_all();
        }
        let (_view_a, stamp_a) = thread_a.join().unwrap();

        assert!(
            stamp_a < stamp_b,
            "equal_ms={equal_ms}: A's stamp must precede B's"
        );
        let (_, reg_view) = govs.view(ACCOUNT_ID).expect("registry holds B");
        assert_eq!(
            reg_view.limits.object_max, 4_000_000,
            "equal_ms={equal_ms}: B's objectMax survives in registry"
        );
        assert_eq!(
            reg_view.delete_on.as_u64(),
            200,
            "equal_ms={equal_ms}: B's deleteOn survives in registry"
        );
        let check_at = Millis::from_u64(if equal_ms { 5_000 } else { 15_000 });
        let g = gov.lock();
        assert_eq!(
            g.account_stamp(),
            Some(stamp_b),
            "equal_ms={equal_ms}: B's governor stamp survives"
        );
        assert!(g.near_cap(), "equal_ms={equal_ms}: B's near_cap survives");
        assert_eq!(
            g.day_used(check_at),
            2,
            "equal_ms={equal_ms}: A counted once, B counted once"
        );
        assert_eq!(
            g.wait_until(check_at, Lane::Writes),
            Some(Millis::from_u64(5_000 + 120_000)),
            "equal_ms={equal_ms}: A's independently valid writes pause still stands"
        );
    }
}

#[test]
fn vaults_refuses_misshapen_rows() {
    for body in [
        format!(
            r#"{{"vaults":[{}],"next":null}}"#,
            vault_row("nope", "cursor-1")
        ),
        format!(
            r#"{{"vaults":[{{"id":"{}","bytes":100,"objects":2,"createdDay":"yesterday","cursor":"cursor-1"}}],"next":null}}"#,
            id('u')
        ),
        format!(
            r#"{{"vaults":[{{"id":"{}","bytes":100,"objects":2,"createdDay":"2027-01-04","cursor":""}}],"next":null}}"#,
            id('u')
        ),
        format!(
            r#"{{"vaults":[{}],"next":"nope"}}"#,
            vault_row(&id('u'), "cursor-1")
        ),
    ] {
        let stub = Stub::start(move |_| Answer::json(200, &body));
        let http = door(&stub);
        let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
        let err = vaults_list(&http, &gov, Millis::from_u64(NOW), TOKEN)
            .flow_err("a misshapen page refuses");
        assert_eq!(err, FlowError::Failed { status: Some(200) });
    }
}

#[test]
fn vaults_poll_is_the_poll_class() {
    let page = r#"{"vaults":[],"next":null}"#.to_owned();
    let stub = Stub::start(move |_| Answer::json(200, &page));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let now = Millis::from_u64(NOW);
    let out = vaults_poll(&http, &gov, now, TOKEN, Some("\"etag-1\"")).expect("the stub answers");
    assert!(matches!(out, VaultsOut::Page(_)));
    assert_eq!(stub.seen()[0].path, "/v1/vaults?limit=1000");
    gov.lock().add_day_allowance(now, 0);
    for _ in 0..21_000u64 {
        gov.lock().report_account(
            now,
            kalem_sync_engine::gov::AccountOutcome::Neutral,
            &mut || 0,
        );
    }
    assert!(gov.lock().day_paused(now));
    let later = Millis::from_u64(NOW + 3600 * 1000);
    for etag in [None, Some("\"etag-1\"")] {
        let before = stub.seen().len();
        let err =
            vaults_poll(&http, &gov, later, TOKEN, etag).flow_err("the day budget holds the poll");
        assert!(matches!(err, FlowError::Refused { .. }));
        assert_eq!(
            stub.seen().len(),
            before,
            "a refused poll sends zero requests"
        );
    }
    vaults_list(&http, &gov, later, TOKEN).expect("discovery still goes");
}

pub(super) fn project_meta() -> ProjectMeta {
    ProjectMeta {
        pk: project_key(),
        project_id: "e3-4-book".to_owned(),
        title: "The Lantern Ferry".to_owned(),
    }
}

#[test]
fn kproject_write_seals_puts_and_clashes() {
    let account = account_key();
    let meta = project_meta();
    let key = format!("/v1/vaults/{VAULT}/o/k/project");
    let stub = Stub::start(move |_| {
        Answer::json(
            201,
            &format!(
                r#"{{"object":{}}}"#,
                r#"{"key":"k/project","version":"1","size":100,"hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","parts":1,"modified":1799150400000}"#
            ),
        )
    });
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let out = write_kproject(
        &http,
        &gov,
        Millis::from_u64(NOW),
        VAULT,
        TOKEN,
        &account,
        &meta,
        &Cond::IfNoneMatchAny,
    )
    .expect("the stub answers");
    assert!(matches!(out, KProjectWrite::Created));
    let seen = stub.seen();
    assert_eq!(seen[0].method, "PUT");
    assert_eq!(seen[0].path, key);
    assert_eq!(seen[0].header("if-none-match"), Some("*"));
    let opened = open_project(&account, VAULT, &seen[0].body).expect("the seal opens");
    assert_eq!(opened.project_id, "e3-4-book");
    assert_eq!(opened.title, "The Lantern Ferry");
    assert_eq!(opened.pk.expose(), meta.pk.expose());
    let stub = Stub::start(|_| {
        Answer::json(
            412,
            r#"{"error":"precondition_failed","current":{"key":"k/project","version":"2","size":100,"hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","parts":1,"modified":1799150400000}}"#,
        )
    });
    let http = door(&stub);
    let out = write_kproject(
        &http,
        &gov,
        Millis::from_u64(NOW),
        VAULT,
        TOKEN,
        &account,
        &meta,
        &Cond::IfNoneMatchAny,
    )
    .expect("a 412 is an answer");
    assert!(matches!(out, KProjectWrite::Clash(Current::Unknown)));
}

#[test]
fn kproject_read_opens_absent_and_newer() {
    let account = account_key();
    let meta = project_meta();
    let sealed = seal_project(&account, VAULT, &meta).expect("a test seal");
    let hash = hex256(sealed.sha256());
    let bytes = sealed.bytes().to_vec();
    let stub = Stub::start(move |_| {
        Answer::status(200)
            .header("ETag", "\"1\"")
            .header("Kalem-Parts", "1")
            .header("Kalem-Hash", &hash)
            .body(bytes.clone())
    });
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let out = read_kproject(&http, &gov, Millis::from_u64(NOW), VAULT, TOKEN, &account)
        .expect("the stub answers")
        .expect("the vault holds a project");
    assert_eq!(out.project_id, "e3-4-book");
    assert_eq!(out.title, "The Lantern Ferry");
    assert_eq!(out.pk.expose(), meta.pk.expose());
    assert_eq!(
        stub.seen()[0].path,
        format!("/v1/vaults/{VAULT}/o/k/project")
    );
    let stub = Stub::start(|_| Answer::json(404, r#"{"error":"not_found"}"#));
    let http = door(&stub);
    let out = read_kproject(&http, &gov, Millis::from_u64(NOW), VAULT, TOKEN, &account)
        .expect("a 404 is an answer");
    assert!(out.is_none());
    let stub = Stub::start(|_| {
        Answer::status(200)
            .header("ETag", "\"1\"")
            .header("Kalem-Parts", "1")
            .header(
                "Kalem-Hash",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            )
            .body(b"not a seal".to_vec())
    });
    let http = door(&stub);
    let err = read_kproject(&http, &gov, Millis::from_u64(NOW), VAULT, TOKEN, &account)
        .flow_err("garbage refuses");
    assert_eq!(err, FlowError::Failed { status: Some(200) });
    let sealed = seal_project(&account, VAULT, &meta).expect("a test seal");
    let mut newer = sealed.bytes().to_vec();
    newer[4] = 2;
    let hash = hex256(&part_hash(&newer));
    let stub = Stub::start(move |_| {
        Answer::status(200)
            .header("ETag", "\"1\"")
            .header("Kalem-Parts", "1")
            .header("Kalem-Hash", &hash)
            .body(newer.clone())
    });
    let http = door(&stub);
    let err = read_kproject(&http, &gov, Millis::from_u64(NOW), VAULT, TOKEN, &account)
        .flow_err("a newer envelope updates");
    assert_eq!(err, FlowError::UpdateKalem);
}

#[test]
fn binding_compares_adopts_and_refuses() {
    assert_eq!(check_binding(Some("book-1"), "book-1"), BindingCheck::Match);
    assert_eq!(check_binding(None, "book-1"), BindingCheck::Adopt);
    assert_eq!(
        check_binding(Some("book-2"), "book-1"),
        BindingCheck::Mismatch
    );
}

#[test]
fn random_rpids_are_valid_ids() {
    let rpid = random_rpid().expect("the OS gives randomness");
    assert_eq!(rpid.len(), 26);
    let bytes = kalem_sync_engine::crypto::encoding::from_b32(&rpid).expect("base32");
    assert_eq!(bytes.len(), 16);
    assert_ne!(rpid, random_rpid().expect("the OS gives randomness"));
}

#[test]
fn discover_finds_skips_and_misses() {
    let account = account_key();
    let meta = project_meta();
    let sealed = seal_project(&account, &id('v'), &meta).expect("a test seal");
    let hash = hex256(sealed.sha256());
    let bytes = sealed.bytes().to_vec();
    let page = format!(
        r#"{{"vaults":[{},{}],"next":null}}"#,
        vault_row(&id('u'), "cursor-1"),
        vault_row(&id('v'), "cursor-2")
    );
    let stub = Stub::start(move |seen| {
        if seen.path.starts_with("/v1/vaults?") {
            return Answer::json(200, &page);
        }
        if seen.path.contains(&id('u')) {
            return Answer::json(404, r#"{"error":"not_found"}"#);
        }
        Answer::status(200)
            .header("ETag", "\"1\"")
            .header("Kalem-Parts", "1")
            .header("Kalem-Hash", &hash)
            .body(bytes.clone())
    });
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let found = discover_vault(
        &http,
        &gov,
        Millis::from_u64(NOW),
        TOKEN,
        &account,
        "e3-4-book",
    )
    .expect("the stub answers");
    assert_eq!(found, Some(id('v')));
    let found = discover_vault(
        &http,
        &gov,
        Millis::from_u64(NOW),
        TOKEN,
        &account,
        "another-book",
    )
    .expect("the stub answers");
    assert_eq!(found, None);
}

#[test]
fn notices_fetches_limits_and_never_stops() {
    let file = r#"{"v":1,"rev":"2027-01-05.1","notices":[{"id":"2027-01-terms","kind":"terms","severity":"change","publishedOn":"2027-01-05","effectiveOn":"2027-02-06","title":{"en":"New terms","id":"Ketentuan baru"},"body":{"en":"...","id":"..."},"link":null}]}"#;
    let stub = Stub::start(move |_| Answer::json(200, file));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let notices = Notices::new(&http, &gov);
    let now = Millis::from_u64(NOW);
    let out = notices.fetch(now, None).expect("the stub answers");
    match out {
        NoticesOut::File(viewed, etag) => {
            assert_eq!(viewed.rev, "2027-01-05.1");
            assert_eq!(viewed.notices.len(), 1);
            assert!(etag.is_none(), "the stub sends no ETag");
        }
        _ => panic!("a file parses"),
    }
    let err = notices
        .fetch(Millis::from_u64(NOW + 1000), None)
        .flow_err("the limiter holds");
    assert_eq!(
        err,
        FlowError::Refused {
            retry_at: Some(Millis::from_u64(NOW + 3600 * 1000)),
            pace_only: false,
        }
    );
    assert_eq!(stub.seen().len(), 1);
    gov.lock()
        .set_stop(kalem_sync_engine::hosted::StopKind::ClientTooOld);
    let err = notices
        .fetch(Millis::from_u64(NOW + 3600 * 1000 + 1), None)
        .flow_err("no notices under 426");
    assert_eq!(
        err,
        FlowError::Refused {
            retry_at: None,
            pace_only: false
        }
    );
    assert_eq!(stub.seen().len(), 1);
}

#[test]
fn notices_maps_every_error_to_failed() {
    let stub = Stub::start(|_| Answer::json(503, r#"{"error":"unavailable"}"#));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let notices = Notices::new(&http, &gov);
    let err = notices
        .fetch(Millis::from_u64(NOW), None)
        .flow_err("a 503 fails");
    assert_eq!(err, FlowError::Failed { status: Some(503) });
    assert_eq!(gov.lock().stopped(), None);
    let stub = Stub::start(|_| Answer::json(401, r#"{"error":"unauthorized"}"#));
    let http = door(&stub);
    let notices = Notices::new(&http, &gov);
    let err = notices
        .fetch(Millis::from_u64(NOW), None)
        .flow_err("a 401 fails");
    assert_eq!(err, FlowError::Failed { status: Some(401) });
    assert_eq!(gov.lock().stopped(), None);
}

pub(in crate::sync) fn ordered_vault_id(n: usize) -> String {
    format!(
        "{}{}{}{}",
        char::from(b'a' + u8::try_from((n / (26 * 26)) % 26).unwrap()),
        char::from(b'a' + u8::try_from((n / 26) % 26).unwrap()),
        char::from(b'a' + u8::try_from(n % 26).unwrap()),
        "a".repeat(23)
    )
}

#[test]
fn vaults_list_and_poll_reject_incomplete_or_contradictory_inventory() {
    let a = vault_row(&ordered_vault_id(1), "c1");
    let b = vault_row(&ordered_vault_id(2), "c2");
    let oversized = (0..1_001)
        .map(|index| vault_row(&ordered_vault_id(index), "c1"))
        .collect::<Vec<_>>()
        .join(",");
    for (case, body) in [
        ("omitted next", format!(r#"{{"vaults":[{a}]}}"#)),
        (
            "non-null next",
            format!(r#"{{"vaults":[{a}],"next":"{}"}}"#, ordered_vault_id(1)),
        ),
        (
            "duplicate IDs",
            format!(r#"{{"vaults":[{a},{a}],"next":null}}"#),
        ),
        (
            "descending IDs",
            format!(r#"{{"vaults":[{b},{a}],"next":null}}"#),
        ),
        (
            "invalid ID",
            format!(
                r#"{{"vaults":[{}],"next":null}}"#,
                vault_row("invalid", "c1")
            ),
        ),
        (
            "oversized inventory",
            format!(r#"{{"vaults":[{oversized}],"next":null}}"#),
        ),
    ] {
        let stub = Stub::start(move |_| Answer::json(200, &body));
        let http = door(&stub);
        let gov = SharedGovernor::new();
        let now = Millis::from_u64(NOW);
        let error =
            discover_vault(&http, &gov, now, TOKEN, &account_key(), "target").flow_err(case);
        assert_eq!(error, FlowError::Failed { status: Some(200) }, "{case}");
        let error = vaults_poll(&http, &gov, now, TOKEN, Some("\"etag\"")).flow_err(case);
        assert_eq!(error, FlowError::Failed { status: Some(200) }, "{case}");
        let seen = stub.seen();
        assert_eq!(seen.len(), 2, "{case}");
        assert!(
            seen.iter()
                .all(|req| req.method == "GET" && req.path == "/v1/vaults?limit=1000"),
            "{case}"
        );
    }
}

#[test]
fn discovery_metadata_read_uses_fresh_completion_clock() {
    use kalem_sync_engine::gov::{AccountOutcome, Policy};
    use kalem_sync_engine::model::WallMillis;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    let account = account_key();
    let v1 = ordered_vault_id(1);
    let meta = project_meta();
    let sealed = seal_project(&account, &v1, &meta).unwrap();
    let hash = hex256(sealed.sha256());
    let bytes = sealed.bytes().to_vec();
    for (advance_ms, expect_kproject_send) in [(124u64, false), (125u64, true)] {
        let p1 = format!(r#"{{"vaults":[{}],"next":null}}"#, vault_row(&v1, "c1"));
        let h = hash.clone();
        let b = bytes.clone();
        let stub = Stub::start(move |seen| {
            if seen.path.starts_with("/v1/vaults?") {
                Answer::json(200, &p1)
            } else {
                Answer::status(200)
                    .header("ETag", "\"1\"")
                    .header("Kalem-Parts", "1")
                    .header("Kalem-Hash", &h)
                    .body(b.clone())
            }
        });
        let clock_ms = Arc::new(AtomicU64::new(NOW));
        let http = Http::for_test_with_clocks(
            stub.base(),
            timeouts(),
            {
                let c = Arc::clone(&clock_ms);
                Arc::new(move || Millis::from_u64(c.load(Ordering::SeqCst)))
            },
            Arc::new(|| WallMillis::from_unix_ms(NOW)),
        );
        let reports = Arc::new(AtomicUsize::new(0));
        http.on_after_report(Arc::new({
            let c = Arc::clone(&clock_ms);
            let r = Arc::clone(&reports);
            move |_path| {
                if r.fetch_add(1, Ordering::SeqCst) == 0 {
                    c.store(NOW + advance_ms, Ordering::SeqCst);
                }
            }
        }));
        let gov = SharedGovernor::with_policy(Policy::Hosted);
        for _ in 0..299 {
            gov.lock()
                .report_account(Millis::from_u64(NOW), AccountOutcome::Success, &mut || 0);
        }
        let res = discover_vault(
            &http,
            &gov,
            Millis::from_u64(NOW),
            TOKEN,
            &account,
            "e3-4-book",
        );
        if expect_kproject_send {
            assert!(matches!(res, Ok(Some(ref id)) if id == &v1));
            assert_eq!(stub.seen().len(), 2, "at 125 ms: /vaults + k/project");
        } else {
            assert!(matches!(res, Err(FlowError::Refused { .. })));
            assert_eq!(stub.seen().len(), 1, "at 124 ms: 0 k/project sends");
        }
    }
}

#[test]
fn a_retired_http_reply_spends_its_request_without_stopping_new_credentials() {
    use std::sync::{Arc, Barrier};

    let stub = Stub::start(|_| Answer::json(401, r#"{"error":"unauthorized"}"#));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let arrived = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    http.on_account_reply(Arc::new({
        let arrived = arrived.clone();
        let release = release.clone();
        move |_, _| {
            arrived.wait();
            release.wait();
            false
        }
    }));
    let now = Millis::from_u64(NOW);
    let thread = std::thread::spawn({
        let gov = gov.clone();
        move || account(&http, &gov, now, TOKEN)
    });
    arrived.wait();
    let lobby = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let auth = lobby.receipts().account(|| now, true);
    let view =
        kalem_sync_engine::hosted::account::account_from_text(&account_json("trial", "null", "[]"))
            .unwrap();
    let current = gov.authenticate(&lobby, now, &auth, &view, None);
    release.wait();
    assert!(thread.join().unwrap().is_err());
    let installed = current.lock_current().unwrap();
    assert_eq!(installed.stopped(), None);
    assert_eq!(installed.day_used(now), 1);
}
