use super::*;
use crate::sync::stub::{Answer, Stub};
use kalem_sync_engine::hosted::auth::Signup;

pub(super) fn account_json(state: &str, notice: &str, paused: &str) -> String {
    format!(
        r#"{{"id":"{}","loginKind":"username","state":"{state}","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":{notice},"paused":{paused},"limits":{{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3}},"usage":{{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}}}"#,
        id('q')
    )
}

pub(super) fn token_text() -> String {
    format!("ks1_{}", "t".repeat(64))
}

pub(super) fn wrap_text() -> String {
    kalem_sync_engine::crypto::encoding::to_b64url(b"e3-4-wrap-envelope-bytes")
}

pub(super) const TICKET_TEXT: &str = "e3-4-opaque-ticket-sealed-by-the-server";

#[test]
fn challenge_sends_no_body_and_reads_the_page() {
    let stub = Stub::start(|_| {
        Answer::json(
            201,
            r#"{"id":"ch-9f2k","url":"https://sync.kalem.ink/challenge#ch-9f2k"}"#,
        )
    });
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let now = Millis::from_u64(NOW);
    let out = challenge(&http, &gov, now).expect("the stub answers");
    assert_eq!(out.id, "ch-9f2k");
    assert_eq!(out.url, "https://sync.kalem.ink/challenge#ch-9f2k");
    let seen = stub.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v1/challenge");
    assert!(seen[0].body.is_empty());
    assert_eq!(seen[0].header("authorization"), None);
}

#[test]
fn challenge_poll_reads_passed_pending_and_gone() {
    for (body, want) in [
        (r#"{"passed":true}"#, ChallengePoll::Passed as u8),
        (r#"{"passed":false}"#, ChallengePoll::Pending as u8),
    ] {
        let stub = Stub::start(move |_| Answer::json(200, body));
        let http = door(&stub);
        let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
        let out = challenge_poll(&http, &gov, Millis::from_u64(NOW), "ch-9f2k")
            .expect("the stub answers");
        assert_eq!(out as u8, want, "{body}");
        assert_eq!(stub.seen()[0].path, "/v1/challenge/ch-9f2k");
    }
    let stub = Stub::start(|_| Answer::json(404, r#"{"error":"not_found"}"#));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let out =
        challenge_poll(&http, &gov, Millis::from_u64(NOW), "ch-gone").expect("a 404 is an answer");
    assert!(matches!(out, ChallengePoll::Gone));
}

#[test]
fn params_sends_the_login_and_checks_the_answer() {
    let salt = kalem_sync_engine::crypto::encoding::to_b64url(&[7u8; 16]);
    let body =
        format!(r#"{{"salt":"{salt}","kdf":{{"alg":"argon2id","v":19,"m":65536,"t":3,"p":4}}}}"#);
    let stub = Stub::start(move |_| Answer::json(200, &body));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let out = params(&http, &gov, Millis::from_u64(NOW), "writer", None).expect("the stub answers");
    match out {
        ParamsOut::Params(params) => {
            assert_eq!(params.salt, [7u8; 16]);
            assert_eq!(params.kdf.m, 65536);
        }
        _ => panic!("checked params parse"),
    }
    let seen = stub.seen();
    let sent: serde_json::Value = serde_json::from_slice(&seen[0].body).expect("the body is JSON");
    assert_eq!(sent["login"], "writer");
}

#[test]
fn params_sends_a_number_stripped() {
    let salt = kalem_sync_engine::crypto::encoding::to_b64url(&[7u8; 16]);
    let body =
        format!(r#"{{"salt":"{salt}","kdf":{{"alg":"argon2id","v":19,"m":65536,"t":3,"p":4}}}}"#);
    let stub = Stub::start(move |_| Answer::json(200, &body));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    params(
        &http,
        &gov,
        Millis::from_u64(NOW),
        "1234 5678 9012 3456",
        None,
    )
    .expect("the stub answers");
    let seen = stub.seen();
    let sent: serde_json::Value = serde_json::from_slice(&seen[0].body).expect("the body is JSON");
    assert_eq!(sent["login"], "1234567890123456");
}

#[test]
fn params_refuses_weak_settings_and_bad_logins() {
    let salt = kalem_sync_engine::crypto::encoding::to_b64url(&[7u8; 16]);
    let weak =
        format!(r#"{{"salt":"{salt}","kdf":{{"alg":"argon2id","v":19,"m":1000,"t":3,"p":4}}}}"#);
    let stub = Stub::start(move |_| Answer::json(200, &weak));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let out = params(&http, &gov, Millis::from_u64(NOW), "writer", None).expect("the stub answers");
    assert!(matches!(out, ParamsOut::KdfRefused(_)));
    let stub = Stub::start(|_| Answer::json(400, r#"{"error":"login_invalid"}"#));
    let http = door(&stub);
    let out =
        params(&http, &gov, Millis::from_u64(NOW), "writer", None).expect("a 400 is an answer");
    assert!(matches!(out, ParamsOut::LoginInvalid));
}

#[test]
fn signup_sends_every_field_and_fans_its_account() {
    let account = account_json("trial", "null", "[]");
    let token = token_text();
    let wrap = wrap_text();
    let body = format!(
        r#"{{"accountId":"{}","deviceId":"{}","token":"{token}","account":{account}}}"#,
        id('q'),
        id('r')
    );
    let stub = Stub::start(move |_| Answer::json(201, &body));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let salt = [3u8; SALT_LEN];
    let kdf = kdf();
    let auth = auth_key();
    let rec = recovery_auth();
    let wrap_pw = b"wrap-pw-bytes".to_vec();
    let wrap_rec = b"wrap-rec-bytes".to_vec();
    let args = Signup {
        challenge: "ch-9f2k",
        login: "writer",
        salt: &salt,
        kdf: &kdf,
        auth_key: &auth,
        recovery_auth: &rec,
        wrap_pw: &wrap_pw,
        wrap_rec: &wrap_rec,
        platform: Platform::Linux,
    };
    let out = signup(&http, &gov, Millis::from_u64(NOW), &args).expect("the stub answers");
    match out {
        SignupOut::SignedUp(signed, _) => {
            assert_eq!(signed.account_id, id('q'));
            assert_eq!(signed.device_id, id('r'));
            assert_eq!(signed.token.expose(), token_text());
        }
        _ => panic!("a sign-up parses"),
    }
    let seen = stub.seen();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v1/auth/sign-up");
    let sent: serde_json::Value = serde_json::from_slice(&seen[0].body).expect("the body is JSON");
    assert_eq!(sent["challenge"], "ch-9f2k");
    assert_eq!(sent["login"]["kind"], "username");
    assert_eq!(sent["login"]["value"], "writer");
    assert_eq!(sent["device"]["platform"], "linux");
    assert_eq!(sent["kdf"]["m"], 65536u64);
    assert_eq!(gov.lock().day_used(Millis::from_u64(NOW)), 1);
    let _ = wrap;
}

#[test]
fn signup_keeps_the_challenge_on_taken_and_invalid() {
    let stub = Stub::start(|_| Answer::json(409, r#"{"error":"login_taken"}"#));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let salt = [3u8; SALT_LEN];
    let kdf = kdf();
    let auth = auth_key();
    let rec = recovery_auth();
    let args = Signup {
        challenge: "ch-9f2k",
        login: "writer",
        salt: &salt,
        kdf: &kdf,
        auth_key: &auth,
        recovery_auth: &rec,
        wrap_pw: b"pw",
        wrap_rec: b"rec",
        platform: Platform::Linux,
    };
    let out = signup(&http, &gov, Millis::from_u64(NOW), &args).expect("a 409 is an answer");
    assert!(matches!(out, SignupOut::LoginTaken));
    let stub = Stub::start(|_| Answer::json(400, r#"{"error":"login_invalid"}"#));
    let http = door(&stub);
    let out = signup(&http, &gov, Millis::from_u64(NOW), &args).expect("a 400 is an answer");
    assert!(matches!(out, SignupOut::LoginInvalid));
}

#[test]
fn signin_returns_the_token_and_clears_401() {
    use kalem_sync_engine::hosted::StopKind;
    let account = account_json("trial", "null", "[]");
    let token = token_text();
    let wrap = wrap_text();
    let body = format!(
        r#"{{"accountId":"{}","deviceId":"{}","token":"{token}","wrap":{{"pw":"{wrap}"}},"account":{account}}}"#,
        id('q'),
        id('r')
    );
    let stub = Stub::start(move |_| Answer::json(200, &body));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    gov.lock().set_stop(StopKind::Unauthorized);
    let auth = auth_key();
    let out = signin(
        &http,
        &gov,
        Millis::from_u64(NOW),
        "writer",
        &auth,
        Platform::Linux,
        None,
    )
    .expect("the stub answers");
    match out {
        SigninOut::SignedIn(signed, candidate) => {
            let current = gov.authenticate(
                &gov,
                Millis::from_u64(NOW),
                &candidate.receipt,
                &signed.account,
                candidate.server_now,
            );
            assert!(gov.lock_current().is_none());
            assert_eq!(current.lock().stopped(), None);
            assert_eq!(signed.token.expose(), token_text());
            assert_eq!(
                signed.wrap_pw.as_slice(),
                b"e3-4-wrap-envelope-bytes".as_slice()
            );
        }
        _ => panic!("a sign-in parses"),
    }
    let seen = stub.seen();
    assert_eq!(seen[0].path, "/v1/auth/sign-in");
    let sent: serde_json::Value = serde_json::from_slice(&seen[0].body).expect("the body is JSON");
    assert_eq!(sent["login"], "writer");
    assert_eq!(sent.get("replaceDevice"), None);
}

#[test]
fn signin_reports_bad_credentials_and_the_device_limit() {
    let stub = Stub::start(|_| Answer::json(401, r#"{"error":"bad_credentials"}"#));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let auth = auth_key();
    let out = signin(
        &http,
        &gov,
        Millis::from_u64(NOW),
        "writer",
        &auth,
        Platform::Linux,
        None,
    )
    .expect("a 401 is an answer");
    assert!(matches!(out, SigninOut::BadCredentials));
    assert_eq!(gov.lock().stopped(), None);
    let devices = format!(
        r#"{{"error":"device_limit","devices":[{{"id":"{}","platform":"linux","label":null,"createdDay":"2027-01-04","seenDay":"2027-01-05","current":false}}]}}"#,
        id('s')
    );
    let stub = Stub::start(move |_| Answer::json(409, &devices));
    let http = door(&stub);
    let out = signin(
        &http,
        &gov,
        Millis::from_u64(NOW),
        "writer",
        &auth,
        Platform::Linux,
        None,
    )
    .expect("a 409 is an answer");
    match out {
        SigninOut::DeviceLimit(list) => {
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].id, id('s'));
        }
        _ => panic!("the device list parses"),
    }
}

#[test]
fn signin_sends_replace_device() {
    let account = account_json("trial", "null", "[]");
    let token = token_text();
    let wrap = wrap_text();
    let body = format!(
        r#"{{"accountId":"{}","deviceId":"{}","token":"{token}","wrap":{{"pw":"{wrap}"}},"account":{account}}}"#,
        id('q'),
        id('r')
    );
    let stub = Stub::start(move |_| Answer::json(200, &body));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let auth = auth_key();
    signin(
        &http,
        &gov,
        Millis::from_u64(NOW),
        "writer",
        &auth,
        Platform::Linux,
        Some(&id('s')),
    )
    .expect("the stub answers");
    let seen = stub.seen();
    let sent: serde_json::Value = serde_json::from_slice(&seen[0].body).expect("the body is JSON");
    assert_eq!(sent["replaceDevice"], id('s'));
}

#[test]
fn recover_begin_returns_the_ticket_and_wrap() {
    let wrap = wrap_text();
    let body = format!(
        r#"{{"accountId":"{}","ticket":"{TICKET_TEXT}","wrap":{{"rec":"{wrap}"}}}}"#,
        id('q')
    );
    let stub = Stub::start(move |_| Answer::json(200, &body));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let rec = recovery_auth();
    let out = recover_begin(&http, &gov, Millis::from_u64(NOW), "writer", &rec)
        .expect("the stub answers");
    match out {
        RecoverBeginOut::Begun(begun) => {
            assert_eq!(begun.account_id, id('q'));
            assert_eq!(begun.ticket.expose(), TICKET_TEXT);
            assert_eq!(
                begun.wrap_rec.as_slice(),
                b"e3-4-wrap-envelope-bytes".as_slice()
            );
        }
        _ => panic!("a begin parses"),
    }
    let stub = Stub::start(|_| Answer::json(401, r#"{"error":"bad_credentials"}"#));
    let http = door(&stub);
    let out = recover_begin(&http, &gov, Millis::from_u64(NOW), "writer", &rec)
        .expect("a 401 is an answer");
    assert!(matches!(out, RecoverBeginOut::BadCredentials));
}

#[test]
fn recover_finish_swaps_clears_401_and_reports_spent_tickets() {
    use kalem_sync_engine::hosted::StopKind;
    use kalem_sync_engine::hosted::auth::RecoverFinish;
    let account = account_json("trial", "null", "[]");
    let token = token_text();
    let body = format!(
        r#"{{"deviceId":"{}","token":"{token}","account":{account}}}"#,
        id('r')
    );
    let stub = Stub::start(move |_| Answer::json(200, &body));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    gov.lock().set_stop(StopKind::Unauthorized);
    let begun = must(parse_recover_begin(&canned(
        200,
        &[],
        format!(
            r#"{{"accountId":"{}","ticket":"{TICKET_TEXT}","wrap":{{"rec":"{}"}}}}"#,
            id('q'),
            wrap_text()
        )
        .as_bytes(),
    )));
    let salt = [9u8; SALT_LEN];
    let kdf = kdf();
    let auth = auth_key();
    let wrap_pw = b"new-wrap-pw".to_vec();
    let args = RecoverFinish {
        ticket: &begun.ticket,
        salt: &salt,
        kdf: &kdf,
        auth_key: &auth,
        wrap_pw: &wrap_pw,
        recovery: None,
        platform: Platform::Linux,
    };
    let out = recover_finish(&http, &gov, Millis::from_u64(NOW), &args).expect("the stub answers");
    let current = match out {
        RecoverFinishOut::Finished(finished, candidate) => {
            let current = gov.authenticate(
                &gov,
                Millis::from_u64(NOW),
                &candidate.receipt,
                &finished.account,
                candidate.server_now,
            );
            assert!(gov.lock_current().is_none());
            assert_eq!(current.lock().stopped(), None);
            assert_eq!(finished.device_id, id('r'));
            assert_eq!(finished.token.expose(), token_text());
            current
        }
        _ => panic!("a finish parses"),
    };
    let seen = stub.seen();
    assert_eq!(seen[0].path, "/v1/auth/recover/finish");
    let sent: serde_json::Value = serde_json::from_slice(&seen[0].body).expect("the body is JSON");
    assert_eq!(sent["ticket"], TICKET_TEXT);
    assert_eq!(sent.get("recovery"), None);
    let stub = Stub::start(|_| Answer::json(401, r#"{"error":"ticket"}"#));
    let http = door(&stub);
    let out =
        recover_finish(&http, &current, Millis::from_u64(NOW), &args).expect("a 401 is an answer");
    assert!(matches!(out, RecoverFinishOut::Ticket));
}

#[test]
fn password_changes_and_reports_a_bad_key() {
    let stub = Stub::start(|_| Answer::status(204));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let auth = auth_key();
    let new = auth_key();
    let salt = [11u8; SALT_LEN];
    let kdf = kdf();
    let out = password(
        &http,
        &gov,
        Millis::from_u64(NOW),
        TOKEN,
        &auth,
        &salt,
        &kdf,
        &new,
        b"new-wrap-pw",
        true,
    )
    .expect("the stub answers");
    assert!(matches!(out, PasswordOut::Changed));
    let seen = stub.seen();
    assert_eq!(seen[0].path, "/v1/auth/password");
    let sent: serde_json::Value = serde_json::from_slice(&seen[0].body).expect("the body is JSON");
    assert_eq!(sent["signOutOthers"], true);
    assert_eq!(sent["kdf"]["p"], 4u64);
    let stub = Stub::start(|_| Answer::json(401, r#"{"error":"bad_credentials"}"#));
    let http = door(&stub);
    let out = password(
        &http,
        &gov,
        Millis::from_u64(NOW),
        TOKEN,
        &auth,
        &salt,
        &kdf,
        &new,
        b"new-wrap-pw",
        false,
    )
    .expect("a 401 is an answer");
    assert!(matches!(out, PasswordOut::BadCredentials));
}

#[test]
fn recovery_rotates_and_maps_its_answers() {
    let stub = Stub::start(|_| Answer::status(204));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let auth = auth_key();
    let rec = recovery_auth();
    let out = recovery(
        &http,
        &gov,
        Millis::from_u64(NOW),
        TOKEN,
        &auth,
        &rec,
        b"new-wrap-rec",
    )
    .expect("the stub answers");
    assert!(matches!(out, RecoveryOut::Rotated));
    let seen = stub.seen();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v1/auth/recovery");
    let sent: serde_json::Value = serde_json::from_slice(&seen[0].body).expect("the body is JSON");
    assert_eq!(
        sent["recoveryAuth"],
        kalem_sync_engine::crypto::encoding::to_b64url(rec.expose())
    );
    assert_eq!(
        sent["wrap"]["rec"],
        kalem_sync_engine::crypto::encoding::to_b64url(b"new-wrap-rec")
    );
    let stub = Stub::start(|_| Answer::json(401, r#"{"error":"bad_credentials"}"#));
    let http = door(&stub);
    let out = recovery(
        &http,
        &gov,
        Millis::from_u64(NOW),
        TOKEN,
        &auth,
        &rec,
        b"new-wrap-rec",
    )
    .expect("a 401 is an answer");
    assert!(matches!(out, RecoveryOut::BadCredentials));
    assert_eq!(gov.lock().stopped(), None, "bad credentials stop nothing");
    let stub = Stub::start(|_| Answer::json(401, r#"{"error":"unauthorized"}"#));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let err = recovery(
        &http,
        &gov,
        Millis::from_u64(NOW),
        TOKEN,
        &auth,
        &rec,
        b"new-wrap-rec",
    )
    .flow_err("a token problem stops");
    assert_eq!(err, FlowError::Stopped(StopKind::Unauthorized));
    assert_eq!(
        gov.lock().stopped(),
        Some(StopKind::Unauthorized),
        "the stop is set"
    );
    let stub = Stub::start(|_| {
        Answer::json(503, r#"{"error":"unavailable"}"#).header("Retry-After", "600")
    });
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let err = recovery(
        &http,
        &gov,
        Millis::from_u64(NOW),
        TOKEN,
        &auth,
        &rec,
        b"new-wrap-rec",
    )
    .flow_err("the guard waits");
    assert_eq!(err, FlowError::Transient);
    assert_eq!(gov.lock().stopped(), None, "the guard stops nothing");
}

#[test]
fn signout_sends_no_body() {
    let stub = Stub::start(|_| Answer::status(204));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    signout(&http, &gov, Millis::from_u64(NOW), TOKEN).expect("the stub answers");
    let seen = stub.seen();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v1/auth/sign-out");
    assert!(seen[0].body.is_empty());
    assert!(seen[0].header("authorization").is_some());
}
