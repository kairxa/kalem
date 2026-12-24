use super::*;
use crate::stub::{Answer, Stub};

fn timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(5),
        first_byte_base: Duration::from_millis(300),
        first_byte_per_mb: Duration::ZERO,
        stall: Duration::from_millis(300),
        poll: Duration::from_millis(5),
    }
}

fn door(stub: &Stub) -> Http {
    Http::for_test(stub.base(), timeouts())
}

const TOKEN: &str = "ks1_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn closed_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("loopback binds");
    let port = listener.local_addr().expect("a port").port();
    drop(listener);
    port
}

trait UnwrapTest {
    type Ok;
    type Err;
    fn ok_msg(self, msg: &str) -> Self::Ok;
    fn err_msg(self, msg: &str) -> Self::Err;
}

impl UnwrapTest for Result<Response, SendError> {
    type Ok = Response;
    type Err = SendError;
    fn ok_msg(self, msg: &str) -> Response {
        match self {
            Ok(res) => res,
            Err(error) => panic!("{msg}: {error:?}"),
        }
    }
    fn err_msg(self, msg: &str) -> SendError {
        match self {
            Err(error) => error,
            Ok(_) => panic!("{msg}: expected an error"),
        }
    }
}

impl UnwrapTest for Result<Response, CallError> {
    type Ok = Response;
    type Err = CallError;
    fn ok_msg(self, msg: &str) -> Response {
        match self {
            Ok(res) => res,
            Err(error) => panic!("{msg}: {error:?}"),
        }
    }
    fn err_msg(self, msg: &str) -> CallError {
        match self {
            Err(error) => error,
            Ok(_) => panic!("{msg}: expected an error"),
        }
    }
}

#[test]
fn routes_name_the_template_never_the_path() {
    let cases = [
        ("/v1/meta", "meta"),
        ("/v1/notices.json", "notices"),
        ("/v1/challenge", "challenge"),
        ("/v1/challenge/ch-9f2k", "challenge-poll"),
        ("/v1/challenge/ch-9f2k/solve", "challenge-solve"),
        ("/v1/auth/params", "auth-params"),
        ("/v1/auth/sign-up", "auth-sign-up"),
        ("/v1/auth/sign-in", "auth-sign-in"),
        ("/v1/auth/recover/begin", "auth-recover-begin"),
        ("/v1/auth/recover/finish", "auth-recover-finish"),
        ("/v1/auth/password", "auth-password"),
        ("/v1/auth/sign-out", "auth-sign-out"),
        ("/v1/redeem", "redeem"),
        ("/v1/billing", "billing"),
        ("/v1/billing/portal", "billing-portal"),
        ("/v1/account", "account"),
        ("/v1/account/delete", "account-delete"),
        ("/v1/devices", "devices"),
        ("/v1/devices/aaaaaaaaaaaaaaaaaaaaaaaaaa", "device"),
        ("/v1/live/ticket", "live-ticket"),
        ("/v1/publish/assertion", "publish-assertion"),
        ("/v1/vaults", "vaults"),
        (
            "/v1/vaults?after=aaaaaaaaaaaaaaaaaaaaaaaaaa&limit=1000",
            "vaults",
        ),
        ("/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa", "vault-create"),
        (
            "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/delete",
            "vault-delete",
        ),
        (
            "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/objects?prefix=f%2F&limit=1000",
            "objects",
        ),
        (
            "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/changes?prefix=f%2F&limit=1000",
            "changes",
        ),
        (
            "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/o/f/aaaaaaaaaaaaaaaaaaaaaaaaaa",
            "object",
        ),
        (
            "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/o/k/project",
            "object",
        ),
        (
            "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/uploads",
            "upload-create",
        ),
        (
            "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/uploads/ab12/3",
            "upload-part",
        ),
        (
            "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/uploads/ab12/complete",
            "upload-complete",
        ),
        (
            "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/uploads/ab12",
            "upload-abort",
        ),
        ("/test/advance", "test"),
        ("/nope", "other"),
        ("/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/frobnicate", "other"),
    ];
    for (path, want) in cases {
        assert_eq!(route_of(path), want, "{path}");
    }
}

#[test]
fn the_first_byte_bound_scales_with_the_body() {
    let timeouts = Timeouts {
        first_byte_base: Duration::from_secs(60),
        first_byte_per_mb: Duration::from_secs(60),
        ..Timeouts::default()
    };
    assert_eq!(timeouts.first_byte_limit(0), Duration::from_secs(60));
    assert_eq!(timeouts.first_byte_limit(100), Duration::from_secs(120));
    assert_eq!(
        timeouts.first_byte_limit(16 * 1024 * 1024),
        Duration::from_secs(60 + 16 * 60)
    );
    assert_eq!(
        timeouts.first_byte_limit(16 * 1024 * 1024 + 1),
        Duration::from_secs(60 + 17 * 60)
    );
}

#[test]
fn the_production_door_uses_the_compiled_base() {
    let http = Http::new(Timeouts::default());
    assert_eq!(http.base(), SYNC_BASE_URL);
    #[cfg(not(kalem_staging))]
    assert_eq!(SYNC_BASE_URL, "https://sync.kalem.ink");
    #[cfg(kalem_staging)]
    assert_eq!(SYNC_BASE_URL, STAGING_BASE_URL);
}

#[test]
#[should_panic(expected = "a test base never leaves 127.0.0.1")]
fn a_test_base_never_names_a_host() {
    let _ = Http::for_test("http://sync.kalem.ink/", timeouts());
}

#[test]
#[should_panic(expected = "a test base never leaves 127.0.0.1")]
fn a_test_base_never_names_another_address() {
    let _ = Http::for_test("http://10.0.0.1:9", timeouts());
}

#[test]
#[should_panic(expected = "a test base is loopback http")]
fn a_test_base_is_plain_http() {
    let _ = Http::for_test("https://127.0.0.1:9", timeouts());
}

#[test]
fn a_send_carries_the_identity_headers_and_its_json() {
    let stub = Stub::start(|_| Answer::json(200, r#"{"ok":true}"#));
    let http = door(&stub);
    let req = Request::new(Method::Post, "/v1/auth/params".to_owned())
        .json(r#"{"login":"writer"}"#.to_owned());
    let res = http.send(&req, Some(TOKEN)).ok_msg("the stub answers");
    assert_eq!(res.status(), 200);
    assert_eq!(res.body(), br#"{"ok":true}"#);
    let seen = stub.seen();
    assert_eq!(seen.len(), 1);
    let id = format!("kalem/{} (linux)", env!("CARGO_PKG_VERSION"));
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v1/auth/params");
    assert_eq!(seen[0].header("kalem-client"), Some(id.as_str()));
    assert_eq!(seen[0].header("user-agent"), Some(id.as_str()));
    assert_eq!(
        seen[0].header("authorization"),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    assert_eq!(seen[0].header("content-type"), Some("application/json"));
    assert_eq!(seen[0].body, br#"{"login":"writer"}"#.to_vec());
}

#[test]
fn sends_the_file_header_without_recording_it_in_the_tap() {
    let stub = Stub::start(|_| Answer::json(200, "{}"));
    let http = door(&stub);
    let header = super::super::staging_file::parse_secrets("x-test-gate: planted")
        .expect("the planted file parses")
        .header;
    http.set_extra_header(&header.0, &header.1);
    http.set_tap();
    let req = Request::new(Method::Get, "/v1/meta".to_owned());
    assert!(http.send(&req, None).is_ok());
    let seen = stub.seen();
    assert_eq!(seen.len(), 1);
    assert!(
        seen[0].header(&header.0) == Some(header.1.as_str()),
        "the request carried the planted header"
    );
    let tap = http.take_tap();
    assert_eq!(tap.len(), 1);
    assert!(
        tap[0]
            .headers
            .iter()
            .all(|(name, value)| name != &header.0 && value != &header.1),
        "the tap omitted the extra header"
    );
}

#[test]
fn bytes_go_as_octet_stream_with_a_single_content_length() {
    let stub = Stub::start(|_| Answer::json(201, r#"{"object":{}}"#));
    let http = door(&stub);
    let req = Request::new(
        Method::Put,
        "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/o/f/bbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned(),
    )
    .header("If-None-Match", "*".to_owned())
    .header("Content-Length", "4".to_owned())
    .header(
        "Kalem-Hash",
        "758d61f26a44448384e5c4468a0dcb7a2abe456067b0f7b505bc28b9411fe931".to_owned(),
    )
    .bytes(b"ping".to_vec());
    let res = http.send(&req, Some(TOKEN)).ok_msg("the stub answers");
    assert_eq!(res.status(), 201);
    let seen = stub.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        seen[0].header("content-type"),
        Some("application/octet-stream")
    );
    let lengths: Vec<&str> = seen[0]
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map(|(_, value)| value.as_str())
        .collect();
    assert_eq!(lengths, ["4"]);
    assert_eq!(seen[0].header("if-none-match"), Some("*"));
    assert_eq!(seen[0].body, b"ping");
}

#[test]
fn a_redirect_is_an_answer_never_followed() {
    let stub = Stub::start(|seen| {
        if seen.path == "/v1/meta" {
            Answer::status(302).header("Location", "/v1/account")
        } else {
            Answer::json(200, "{}")
        }
    });
    let http = door(&stub);
    let res = http
        .send(&Request::new(Method::Get, "/v1/meta".to_owned()), None)
        .ok_msg("a 302 is an answer");
    assert_eq!(res.status(), 302);
    assert_eq!(stub.seen().len(), 1);
}

#[test]
fn error_statuses_come_back_as_responses() {
    let stub = Stub::start(|_| Answer::json(404, r#"{"error":"not_found"}"#));
    let http = door(&stub);
    let res = http
        .send(
            &Request::new(Method::Get, "/v1/challenge/nope".to_owned()),
            None,
        )
        .ok_msg("a 404 is an answer");
    assert_eq!(res.status(), 404);
    assert_eq!(res.body(), br#"{"error":"not_found"}"#);
}

fn answer(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Response {
    Response::new(
        status,
        headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body.to_vec(),
    )
}

#[test]
fn successes_reset_only_the_account_class() {
    for status in [200, 201, 202, 204, 206, 304] {
        assert_eq!(
            account_outcome(&answer(status, &[], b"{}")),
            AccountOutcome::Success,
            "{status}"
        );
    }
}

#[test]
fn stops_report_as_stops() {
    use kalem_sync_engine::hosted::StopKind;
    let cases = [
        (401, r#"{"error":"unauthorized"}"#, StopKind::Unauthorized),
        (426, r#"{"error":"client_too_old"}"#, StopKind::ClientTooOld),
        (
            402,
            r#"{"error":"payment_required","state":"read_only"}"#,
            StopKind::ReadOnly,
        ),
        (403, r#"{"error":"held"}"#, StopKind::Held),
    ];
    for (status, body, kind) in cases {
        assert_eq!(
            account_outcome(&answer(status, &[], body.as_bytes())),
            AccountOutcome::Stop(kind),
            "{status} {body}"
        );
    }
}

#[test]
fn the_edge_pauses_all_three_classes() {
    for status in [403, 429, 503] {
        assert_eq!(
            account_outcome(&answer(status, &[], b"<html>edge</html>")),
            AccountOutcome::Edge,
            "{status}"
        );
    }
}

#[test]
fn bodyless_non_edge_answers_keep_the_ordinary_backoff() {
    assert_eq!(
        account_outcome(&answer(500, &[], b"")),
        AccountOutcome::UnusableResponse
    );
    assert_eq!(
        account_outcome(&answer(401, &[], b"not json")),
        AccountOutcome::UnusableResponse
    );
}

#[test]
fn busy_reports_its_wait() {
    assert_eq!(
        account_outcome(&answer(
            429,
            &[("Retry-After", "30")],
            br#"{"error":"rate"}"#
        )),
        AccountOutcome::JsonError {
            retry_after: Some(30)
        }
    );
    assert_eq!(
        account_outcome(&answer(
            503,
            &[("Retry-After", "5")],
            br#"{"error":"busy"}"#
        )),
        AccountOutcome::JsonError {
            retry_after: Some(5)
        }
    );
}

#[test]
fn refused_reports_a_json_error_with_no_wait() {
    assert_eq!(
        account_outcome(&answer(405, &[], br#"{"error":"method"}"#)),
        AccountOutcome::JsonError { retry_after: None }
    );
    assert_eq!(
        account_outcome(&answer(500, &[], br#"{"error":"internal"}"#)),
        AccountOutcome::JsonError { retry_after: None }
    );
}

#[test]
fn budget_answers_back_the_account_class_off() {
    assert_eq!(
        account_outcome(&answer(
            429,
            &[("Retry-After", "60")],
            br#"{"error":"budget","scope":"writes","until":1799150400000}"#
        )),
        AccountOutcome::JsonError {
            retry_after: Some(60)
        }
    );
}

#[test]
fn metadata_account_outcomes_preserve_download_and_quota_restrictions() {
    use kalem_sync_engine::hosted::QuotaKind;
    use kalem_sync_engine::remote::BudgetWait;

    assert_eq!(
        account_outcome(&answer(
            429,
            &[("Retry-After", "60")],
            br#"{"error":"download_budget"}"#
        )),
        AccountOutcome::DownloadBudget {
            wait: BudgetWait::For(60_000),
            retry_after: Some(60)
        }
    );
    for (body, kind) in [
        (
            br#"{"error":"quota_storage"}"#.as_slice(),
            QuotaKind::Storage,
        ),
        (
            br#"{"error":"quota_objects"}"#.as_slice(),
            QuotaKind::Objects,
        ),
        (br#"{"error":"quota_vaults"}"#.as_slice(), QuotaKind::Vaults),
    ] {
        assert_eq!(
            account_outcome(&answer(507, &[], body)),
            AccountOutcome::Quota(kind)
        );
    }
}

#[test]
fn final_answers_spend_the_credit_only() {
    let cases = [
        (400, r#"{"error":"invalid","fields":["login"]}"#),
        (400, r#"{"error":"login_invalid"}"#),
        (401, r#"{"error":"bad_credentials"}"#),
        (401, r#"{"error":"ticket"}"#),
        (403, r#"{"error":"turnstile"}"#),
        (403, r#"{"error":"challenge"}"#),
        (403, r#"{"error":"closing"}"#),
        (404, r#"{"error":"code_unknown"}"#),
        (404, r#"{"error":"no_customer"}"#),
        (404, r#"{"error":"not_found"}"#),
        (404, r#"{"error":"upload_expired"}"#),
        (409, r#"{"error":"login_taken"}"#),
        (409, r#"{"error":"device_limit","devices":[]}"#),
        (409, r#"{"error":"code_used"}"#),
        (409, r#"{"error":"not_applicable"}"#),
        (410, r#"{"error":"cursor_expired"}"#),
        (411, r#"{"error":"length_required"}"#),
        (412, r#"{"error":"precondition_failed","current":null}"#),
        (413, r#"{"error":"too_large","max":65536}"#),
        (416, r#"{"error":"range"}"#),
        (428, r#"{"error":"precondition_required"}"#),
        (400, r#"{"error":"hash_mismatch"}"#),
    ];
    for (status, body) in cases {
        assert_eq!(
            account_outcome(&answer(status, &[], body.as_bytes())),
            AccountOutcome::Neutral,
            "{status} {body}"
        );
    }
}

#[test]
fn dates_read_as_server_millis() {
    let t0 = answer(429, &[("Date", "Mon, 02 Nov 2054 00:00:00 GMT")], b"");
    assert_eq!(parse_date(&t0).map(|at| at.unix_ms()), Some(2677190400000));
    let rfc = answer(200, &[("Date", "Sun, 06 Nov 1994 08:49:37 GMT")], b"{}");
    assert_eq!(parse_date(&rfc).map(|at| at.unix_ms()), Some(784111777000));
}

#[test]
fn unusable_dates_fall_back_to_retry_after() {
    assert_eq!(parse_date(&answer(429, &[], b"")), None);
    assert_eq!(
        parse_date(&answer(429, &[("Date", "yesterday")], b"")),
        None
    );
    assert_eq!(
        parse_date(&answer(
            429,
            &[("Date", "Mon, 02 Nov 2054 00:00:00 +0000")],
            b""
        )),
        None
    );
    assert_eq!(
        parse_date(&answer(
            429,
            &[("Date", "Wed, 31 Dec 1969 23:59:59 GMT")],
            b""
        )),
        None
    );
}

#[test]
fn a_refused_call_sends_nothing_and_names_its_wake() {
    use kalem_sync_engine::gov::Policy;
    use kalem_sync_engine::hosted::StopKind;
    let stub = Stub::start(|_| Answer::json(200, "{}"));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let now = Millis::from_u64(1799150400000);
    gov.lock().set_stop(StopKind::ClientTooOld);
    let err = http
        .call(
            &gov,
            now,
            AccountCall::Token,
            &Request::new(Method::Get, "/v1/account".to_owned()),
            Some(TOKEN),
        )
        .err_msg("a 426 stop refuses token calls");
    assert_eq!(
        err,
        CallError::Refused {
            retry_at: None,
            pace_only: false
        }
    );
    assert!(stub.seen().is_empty());
}

#[test]
fn a_call_spends_pace_and_day() {
    use kalem_sync_engine::gov::Policy;
    let stub = Stub::start(|_| Answer::json(200, "{}"));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let now = Millis::from_u64(1799150400000);
    http.call(
        &gov,
        now,
        AccountCall::Meta,
        &Request::new(Method::Get, "/v1/meta".to_owned()),
        None,
    )
    .ok_msg("the stub answers");
    assert_eq!(gov.lock().day_used(now), 1);
    assert_eq!(stub.seen().len(), 1);
}

#[test]
fn a_stop_answer_sets_the_stop() {
    use kalem_sync_engine::gov::Policy;
    use kalem_sync_engine::hosted::StopKind;
    let stub = Stub::start(|_| Answer::json(401, r#"{"error":"unauthorized"}"#));
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let now = Millis::from_u64(1799150400000);
    let res = http
        .call(
            &gov,
            now,
            AccountCall::Token,
            &Request::new(Method::Get, "/v1/account".to_owned()),
            Some(TOKEN),
        )
        .ok_msg("a 401 is an answer");
    assert_eq!(res.status(), 401);
    assert_eq!(gov.lock().stopped(), Some(StopKind::Unauthorized));
}

#[test]
fn a_network_failure_backs_all_three_classes_off() {
    use kalem_sync_engine::gov::Policy;
    use kalem_sync_engine::model::Lane;
    let http = Http::for_test(&format!("http://127.0.0.1:{}", closed_port()), timeouts());
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let now = Millis::from_u64(1799150400000);
    let err = http
        .call(
            &gov,
            now,
            AccountCall::Meta,
            &Request::new(Method::Get, "/v1/meta".to_owned()),
            None,
        )
        .err_msg("nothing listens");
    assert_eq!(err, CallError::Network);
    let gov = gov.lock();
    assert!(!gov.admits_account(now, AccountCall::Meta));
    assert!(!gov.admits(now, Lane::Reads));
    assert!(!gov.admits(now, Lane::Writes));
}

#[test]
fn a_cancelled_call_reports_neutral() {
    use kalem_sync_engine::gov::Policy;
    let stub = Stub::start(|_| {
        std::thread::sleep(Duration::from_secs(2));
        Answer::json(200, "{}")
    });
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let now = Millis::from_u64(1799150400000);
    http.cancel_flag().cancel();
    let err = http
        .call(
            &gov,
            now,
            AccountCall::Meta,
            &Request::new(Method::Get, "/v1/meta".to_owned()),
            None,
        )
        .err_msg("the flag is set");
    assert_eq!(err, CallError::Cancelled);
    assert!(gov.lock().admits_account(now, AccountCall::Meta));
}

#[test]
fn a_set_flag_cancels_before_the_send() {
    let stub = Stub::start(|_| Answer::json(200, "{}"));
    let http = door(&stub);
    http.cancel_flag().cancel();
    let err = http
        .send(&Request::new(Method::Get, "/v1/meta".to_owned()), None)
        .err_msg("the flag is set");
    assert_eq!(err, SendError::Cancelled);
    assert!(stub.seen().is_empty());
}

#[test]
fn cancelling_mid_body_ends_the_send() {
    let stub = Stub::start(|_| {
        std::thread::sleep(Duration::from_secs(2));
        Answer::json(200, "{}")
    });
    let http = door(&stub);
    let flag = http.cancel_flag();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        flag.cancel();
    });
    let err = http
        .send(&Request::new(Method::Get, "/v1/meta".to_owned()), None)
        .err_msg("the flag is set mid-send");
    assert_eq!(err, SendError::Cancelled);
    assert_eq!(stub.seen().len(), 1);
}

#[test]
fn a_silent_server_runs_out_the_first_byte() {
    let stub = Stub::start(|_| {
        std::thread::sleep(Duration::from_secs(2));
        Answer::json(200, "{}")
    });
    let http = door(&stub);
    let err = http
        .send(&Request::new(Method::Get, "/v1/meta".to_owned()), None)
        .err_msg("no headers arrive");
    assert_eq!(err, SendError::Timeout);
}

#[test]
fn a_mid_body_silence_runs_out_the_stall() {
    let stub = Stub::start(|_| {
        Answer::status(200)
            .header("Content-Type", "application/json")
            .body(b"{}".to_vec())
            .truncate_after(0)
    });
    let http = door(&stub);
    let err = http
        .send(
            &Request::new(Method::Post, "/v1/auth/params".to_owned()).json("{}".to_owned()),
            None,
        )
        .err_msg("the body never arrives");
    assert_eq!(err, SendError::Network);
    let stub = Stub::start(|_| {
        std::thread::sleep(Duration::from_secs(2));
        Answer::json(200, "{}")
    });
    let http = door(&stub);
    let req = Request::new(
        Method::Get,
        "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/o/f/bbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned(),
    )
    .header("Range", "bytes=0-99".to_owned());
    let err = http.send(&req, Some(TOKEN)).err_msg("no bytes arrive");
    assert_eq!(err, SendError::Timeout);
}

fn object_path() -> String {
    "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/o/f/bbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned()
}

fn one_wire_request<T>(stub: &Stub, send: impl FnOnce() -> T) -> T {
    let before = stub.seen().len();
    let answer = send();
    assert_eq!(stub.seen().len(), before + 1, "one wire request per send");
    answer
}

fn send_once(http: &Http, stub: &Stub, req: &Request) -> Result<Response, SendError> {
    one_wire_request(stub, || http.send(req, Some(TOKEN)))
}

#[test]
fn a_cut_off_get_resumes_from_its_kept_bytes() {
    let stub = Stub::start(|seen| {
        if seen.header("range").is_some() {
            Answer::status(206)
                .header("ETag", "\"7\"")
                .header("Content-Range", "bytes 4-9/10")
                .header("Kalem-Parts", "1")
                .header(
                    "Kalem-Hash",
                    "9f64a747e1b97f131fabb6b447296c9b6f0201e79fb3c5356e6c77e89b6a806a",
                )
                .body(b"456789".to_vec())
        } else {
            Answer::status(200)
                .header("ETag", "\"7\"")
                .header("Kalem-Parts", "1")
                .header(
                    "Kalem-Hash",
                    "9f64a747e1b97f131fabb6b447296c9b6f0201e79fb3c5356e6c77e89b6a806a",
                )
                .body(b"0123456789".to_vec())
                .truncate_after(4)
        }
    });
    let http = door(&stub);
    let req = Request::new(Method::Get, object_path());
    let mut charged = 0;
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let now = Millis::from_u64(1);
    let initial_headroom = gov.lock().transport_budgets_for_test(now).1;
    let cut = one_wire_request(&stub, || {
        http.send_received(&gov, now, &req, Some(TOKEN), &mut charged)
            .0
    })
    .map_err(|fail| fail.error)
    .err_msg("the first GET is cut off");
    assert_eq!(cut, SendError::Network);
    assert_eq!(charged, 10);
    assert_eq!(
        gov.lock().transport_budgets_for_test(now).1,
        initial_headroom - 10
    );
    charged = 0;
    let res = one_wire_request(&stub, || {
        http.send_received(&gov, now, &req, Some(TOKEN), &mut charged)
            .0
    })
    .map_err(|fail| fail.error)
    .ok_msg("the second call resumes the GET");
    assert_eq!(charged, 6);
    assert_eq!(
        gov.lock().transport_budgets_for_test(now).1,
        initial_headroom - 16
    );
    assert_eq!(res.status(), 200);
    assert_eq!(res.body(), b"0123456789");
    assert_eq!(res.header("ETag"), Some("\"7\""));
    let seen = stub.seen();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].header("range"), None);
    assert_eq!(seen[1].header("range"), Some("bytes=4-"));
}

#[test]
fn oversized_206_drops_partial_so_next_get_is_fresh() {
    for cut_again in [false, true] {
        let request = std::sync::atomic::AtomicU32::new(0);
        let stub = Stub::start(move |seen| match request.fetch_add(1, Ordering::SeqCst) {
            0 => Answer::status(200)
                .header("ETag", "\"7\"")
                .body(b"0123456789".to_vec())
                .truncate_after(4),
            1 => {
                assert_eq!(seen.header("range"), Some("bytes=4-"));
                let response = Answer::status(206)
                    .header("ETag", "\"7\"")
                    .header("Content-Range", "bytes 4-9/10");
                if cut_again {
                    response.body(b"456789!!".to_vec()).truncate_after(7)
                } else {
                    response.body(b"456789!".to_vec())
                }
            }
            _ if seen.header("range").is_some() => Answer::status(416),
            _ => Answer::status(200).body(b"abcdefghij".to_vec()),
        });
        let http = door(&stub);
        let req = Request::new(Method::Get, object_path());
        assert!(send_once(&http, &stub, &req).is_err());
        assert!(send_once(&http, &stub, &req).is_err());
        let fresh = send_once(&http, &stub, &req).ok_msg("the next GET starts over");
        assert_eq!(fresh.status(), 200);
        assert_eq!(fresh.body(), b"abcdefghij");
        assert_eq!(stub.seen()[2].header("range"), None);
    }
}

fn resume_with_changed_proof(etag: &'static str, epoch: &'static str, span: &'static str) {
    let plain = Arc::new(Mutex::new(0u32));
    let worker = Arc::clone(&plain);
    let stub = Stub::start(move |seen| {
        if seen.header("range").is_some() {
            return Answer::status(206)
                .header("ETag", etag)
                .header(VAULT_EPOCH_HEADER, epoch)
                .header("Content-Range", span)
                .header("Kalem-Parts", "1")
                .header(
                    "Kalem-Hash",
                    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                )
                .body(b"xxxxxx".to_vec());
        }
        let mut n = worker.lock().unwrap_or_else(|p| p.into_inner());
        *n += 1;
        if *n == 1 {
            Answer::status(200)
                .header("ETag", "\"7\"")
                .header(VAULT_EPOCH_HEADER, "original-epoch")
                .body(b"0123456789".to_vec())
                .truncate_after(4)
        } else {
            Answer::status(200)
                .header("ETag", etag)
                .header("Kalem-Parts", "1")
                .header(
                    "Kalem-Hash",
                    "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                )
                .header(VAULT_EPOCH_HEADER, epoch)
                .body(b"newbytes!!".to_vec())
        }
    });
    let http = door(&stub);
    let req = Request::new(Method::Get, object_path());
    assert!(send_once(&http, &stub, &req).is_err());
    assert!(send_once(&http, &stub, &req).is_err());
    let res = send_once(&http, &stub, &req).ok_msg("the third call reads afresh");
    assert_eq!(res.status(), 200);
    assert_eq!(res.body(), b"newbytes!!");
    assert_eq!(res.header("ETag"), Some(etag));
    assert_eq!(res.header(VAULT_EPOCH_HEADER), Some(epoch));
    let seen = stub.seen();
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0].header("range"), None);
    assert_eq!(seen[1].header("range"), Some("bytes=4-"));
    assert_eq!(seen[2].header("range"), None);
}

#[test]
fn a_resume_with_another_etag_reads_afresh() {
    resume_with_changed_proof("\"8\"", "original-epoch", "bytes 4-9/10");
}

#[test]
fn a_resume_with_another_epoch_at_the_same_etag_reads_afresh() {
    resume_with_changed_proof("\"7\"", "later-epoch", "bytes 4-9/10");
}

#[test]
fn a_resume_with_another_span_reads_afresh() {
    for span in ["bytes 3-9/10", "bytes 4-8/10", "bytes 4-10/11"] {
        resume_with_changed_proof("\"7\"", "original-epoch", span);
    }
}

#[test]
fn a_resume_cut_again_at_a_different_epoch_discards_the_prefix() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let requests = AtomicUsize::new(0);
    let stub = Stub::start(move |seen| match requests.fetch_add(1, Ordering::Relaxed) {
        0 => {
            assert_eq!(seen.header("range"), None);
            Answer::status(200)
                .header("ETag", "\"7\"")
                .header(VAULT_EPOCH_HEADER, "before")
                .body(b"0123456789".to_vec())
                .truncate_after(4)
        }
        1 => {
            assert_eq!(seen.header("range"), Some("bytes=4-"));
            Answer::status(206)
                .header("ETag", "\"7\"")
                .header(VAULT_EPOCH_HEADER, "after")
                .header("Content-Range", "bytes 4-9/10")
                .body(b"aaaaaa".to_vec())
                .truncate_after(3)
        }
        _ if seen.header("range").is_some() => Answer::status(416),
        _ => Answer::status(200)
            .header("ETag", "\"7\"")
            .header(VAULT_EPOCH_HEADER, "after")
            .body(b"abcdefghij".to_vec()),
    });
    let http = door(&stub);
    let req = Request::new(Method::Get, object_path());
    assert!(send_once(&http, &stub, &req).is_err());
    assert!(send_once(&http, &stub, &req).is_err());
    let res = send_once(&http, &stub, &req).ok_msg("the next GET is fresh");
    assert_eq!(res.body(), b"abcdefghij");
    assert_eq!(stub.seen()[2].header("range"), None);
}

#[test]
fn a_short_remainder_fails_and_the_next_call_resumes_further() {
    let ranges = Arc::new(Mutex::new(Vec::<Option<String>>::new()));
    let worker = Arc::clone(&ranges);
    let stub = Stub::start(move |seen| {
        worker
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(seen.header("range").map(str::to_owned));
        match seen.header("range") {
            None => Answer::status(200)
                .header("ETag", "\"7\"")
                .body(b"0123456789".to_vec())
                .truncate_after(4),
            Some("bytes=4-") => Answer::status(206)
                .header("ETag", "\"7\"")
                .header("Content-Range", "bytes 4-9/10")
                .header("Kalem-Parts", "1")
                .header(
                    "Kalem-Hash",
                    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                )
                .body(b"xxx".to_vec()),
            Some("bytes=7-") => Answer::status(206)
                .header("ETag", "\"7\"")
                .header("Content-Range", "bytes 7-9/10")
                .header("Kalem-Parts", "1")
                .header(
                    "Kalem-Hash",
                    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                )
                .body(b"789".to_vec()),
            Some(other) => panic!("unexpected range {other}"),
        }
    });
    let http = door(&stub);
    let req = Request::new(Method::Get, object_path());
    assert!(send_once(&http, &stub, &req).is_err());
    let err = send_once(&http, &stub, &req).err_msg("four plus three is not ten");
    assert_eq!(err, SendError::Network);
    let res = send_once(&http, &stub, &req).ok_msg("seven plus three is ten");
    assert_eq!(res.status(), 200);
    assert_eq!(res.body(), b"0123xxx789");
    let ranges = ranges.lock().unwrap_or_else(|p| p.into_inner());
    assert_eq!(
        *ranges,
        [
            None,
            Some("bytes=4-".to_owned()),
            Some("bytes=7-".to_owned())
        ]
    );
}

#[test]
fn fetching_another_key_drops_the_kept_prefix() {
    let path_c = "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/o/f/cccccccccccccccccccccccccc".to_owned();
    let plain = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let worker = Arc::clone(&plain);
    let stub = Stub::start(move |seen| {
        if seen.path.ends_with("/cccccccccccccccccccccccccc") {
            return Answer::status(200)
                .header("ETag", "\"1\"")
                .body(b"other".to_vec());
        }
        assert_eq!(seen.header("range"), None);
        let n = worker.fetch_add(1, Ordering::SeqCst);
        let answer = Answer::status(200)
            .header("ETag", "\"7\"")
            .body(b"0123456789".to_vec());
        if n == 0 {
            answer.truncate_after(4)
        } else {
            answer
        }
    });
    let http = door(&stub);
    let req = Request::new(Method::Get, object_path());
    assert!(send_once(&http, &stub, &req).is_err());
    let other = Request::new(Method::Get, path_c);
    let res = send_once(&http, &stub, &other).ok_msg("another key reads");
    assert_eq!(res.body(), b"other");
    let res = send_once(&http, &stub, &req).ok_msg("B reads fresh");
    assert_eq!(res.body(), b"0123456789");
    let ranges: Vec<Option<String>> = stub
        .seen()
        .iter()
        .map(|s| s.header("range").map(str::to_owned))
        .collect();
    assert_eq!(ranges, [None, None, None]);
}

#[test]
fn a_write_and_changes_page_preserve_the_kept_prefix() {
    let stub = Stub::start(|seen| {
        if seen.method == "PUT" || seen.path.contains("/changes?") {
            return Answer::json(200, "{}");
        }
        match seen.header("range") {
            Some("bytes=4-") => Answer::status(206)
                .header("ETag", "\"7\"")
                .header("Content-Range", "bytes 4-9/10")
                .header("Kalem-Parts", "1")
                .header(
                    "Kalem-Hash",
                    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                )
                .body(b"456789".to_vec()),
            None => Answer::status(200)
                .header("ETag", "\"7\"")
                .body(b"0123456789".to_vec())
                .truncate_after(4),
            Some(range) => panic!("unexpected range {range}"),
        }
    });
    let http = door(&stub);
    let get = Request::new(Method::Get, object_path());
    let put = Request::new(Method::Put, object_path()).bytes(b"0123456789".to_vec());
    let page = Request::new(
        Method::Get,
        "/v1/vaults/aaaaaaaaaaaaaaaaaaaaaaaaaa/changes?limit=1".to_owned(),
    );
    assert!(send_once(&http, &stub, &get).is_err());
    send_once(&http, &stub, &put).ok_msg("the PUT goes");
    send_once(&http, &stub, &page).ok_msg("the Changes page goes");
    let res = send_once(&http, &stub, &get).ok_msg("the kept read resumes");
    assert_eq!(res.body(), b"0123456789");
    let ranges: Vec<_> = stub
        .seen()
        .iter()
        .map(|seen| seen.header("range").map(str::to_owned))
        .collect();
    assert_eq!(ranges, [None, None, None, Some("bytes=4-".to_owned())]);
}

#[test]
fn a_resume_cut_again_keeps_the_longer_prefix() {
    let stub = Stub::start(|seen| match seen.header("range") {
        None => Answer::status(200)
            .header("ETag", "\"7\"")
            .body(b"0123456789".to_vec())
            .truncate_after(4),
        Some("bytes=4-") => Answer::status(206)
            .header("ETag", "\"7\"")
            .header("Content-Range", "bytes 4-9/10")
            .body(b"456789".to_vec())
            .truncate_after(3),
        Some("bytes=7-") => Answer::status(206)
            .header("ETag", "\"7\"")
            .header("Content-Range", "bytes 7-9/10")
            .header("Kalem-Parts", "1")
            .header(
                "Kalem-Hash",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            )
            .body(b"789".to_vec()),
        Some(range) => panic!("unexpected range {range}"),
    });
    let http = door(&stub);
    let req = Request::new(Method::Get, object_path());
    assert!(send_once(&http, &stub, &req).is_err());
    assert!(send_once(&http, &stub, &req).is_err());
    let res = send_once(&http, &stub, &req).ok_msg("the read resumes from byte seven");
    assert_eq!(res.body(), b"0123456789");
}

#[test]
fn a_206_without_its_hash_fails() {
    let stub = Stub::start(|seen| match seen.header("range") {
        None => Answer::status(200)
            .header("ETag", "\"7\"")
            .body(b"0123456789".to_vec())
            .truncate_after(4),
        Some(_) => Answer::status(206)
            .header("ETag", "\"7\"")
            .header("Content-Range", "bytes 4-9/10")
            .body(b"456789".to_vec()),
    });
    let http = door(&stub);
    let req = Request::new(Method::Get, object_path());
    assert!(send_once(&http, &stub, &req).is_err());
    let err = send_once(&http, &stub, &req).err_msg("no hash to verify against");
    assert_eq!(err, SendError::Network);
}

#[test]
fn a_resume_answered_whole_is_a_lucky_read() {
    let stub = Stub::start(|seen| match seen.header("range") {
        None => Answer::status(200)
            .header("ETag", "\"7\"")
            .body(b"0123456789".to_vec())
            .truncate_after(4),
        Some(_) => Answer::status(200)
            .header("ETag", "\"7\"")
            .header("Kalem-Parts", "1")
            .header(
                "Kalem-Hash",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            )
            .body(b"0123456789".to_vec()),
    });
    let http = door(&stub);
    let req = Request::new(Method::Get, object_path());
    assert!(send_once(&http, &stub, &req).is_err());
    let res = send_once(&http, &stub, &req).ok_msg("the whole answer reads");
    assert_eq!(res.status(), 200);
    assert_eq!(res.body(), b"0123456789");
}

#[test]
fn a_resume_answered_otherwise_routes_through_the_map() {
    let stub = Stub::start(|seen| match seen.header("range") {
        None => Answer::status(200)
            .header("ETag", "\"7\"")
            .body(b"0123456789".to_vec())
            .truncate_after(4),
        Some(_) => Answer::json(404, r#"{"error":"not_found"}"#),
    });
    let http = door(&stub);
    let req = Request::new(Method::Get, object_path());
    assert!(send_once(&http, &stub, &req).is_err());
    let res = send_once(&http, &stub, &req).ok_msg("a 404 is an answer");
    assert_eq!(res.status(), 404);
}

#[test]
fn the_tap_records_every_attempt_with_the_token_redacted() {
    let stub = Stub::start(|seen| match seen.header("range") {
        None => Answer::status(200)
            .header("ETag", "\"7\"")
            .body(b"0123456789".to_vec())
            .truncate_after(4),
        Some(_) => Answer::status(206)
            .header("ETag", "\"7\"")
            .header("Content-Range", "bytes 4-9/10")
            .header("Kalem-Parts", "1")
            .header(
                "Kalem-Hash",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            )
            .body(b"456789".to_vec()),
    });
    let http = door(&stub);
    http.set_tap();
    let req = Request::new(Method::Get, object_path());
    assert!(send_once(&http, &stub, &req).is_err());
    send_once(&http, &stub, &req).ok_msg("the resume completes");
    let tap = http.take_tap();
    assert_eq!(tap.len(), 2);
    assert_eq!(tap[0].method, "GET");
    assert_eq!(tap[0].path, object_path());
    let auth = tap[0]
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
        .map(|(_, value)| value.as_str());
    assert_eq!(auth, Some("(redacted)"));
    assert!(
        tap[0]
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("kalem-client"))
    );
    assert_eq!(
        tap[1]
            .headers
            .iter()
            .find(|(n, _)| n == "Range")
            .map(|(_, v)| v.as_str()),
        Some("bytes=4-")
    );
    assert!(http.take_tap().is_empty());
}

#[test]
fn the_staging_hook_adds_its_header() {
    let stub = Stub::start(|_| Answer::json(200, "{}"));
    let http = door(&stub);
    http.set_extra_header("kalem-staging-key", "e3-4-hook-probe");
    http.send(&Request::new(Method::Get, "/v1/meta".to_owned()), None)
        .ok_msg("the stub answers");
    let seen = stub.seen();
    assert_eq!(seen[0].header("kalem-staging-key"), Some("e3-4-hook-probe"));
}

#[test]
fn the_notices_fetch_sends_exactly_its_headers() {
    let stub = Stub::start(|_| Answer::json(200, r#"{"v":1,"rev":"r","notices":[]}"#));
    let http = door(&stub);
    http.send_notices(&Request::new(Method::Get, "/v1/notices.json".to_owned()))
        .ok_msg("the stub answers");
    let seen = stub.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].header("accept"), Some("application/json"));
    assert_eq!(seen[0].header("user-agent"), Some("kalem"));
    assert_eq!(seen[0].header("authorization"), None);
    assert_eq!(seen[0].header("kalem-client"), None);
    assert_eq!(seen[0].header("cookie"), None);
    assert_eq!(seen[0].header("accept-language"), None);
    assert_eq!(seen[0].header("if-none-match"), None);
}

#[test]
fn the_notices_fetch_sends_its_held_etag() {
    let stub = Stub::start(|seen| {
        assert_eq!(seen.header("if-none-match"), Some("\"rev-9\""));
        Answer::status(304)
    });
    let http = door(&stub);
    let req = Request::new(Method::Get, "/v1/notices.json".to_owned())
        .header("If-None-Match", "\"rev-9\"".to_owned());
    let res = http.send_notices(&req).ok_msg("a 304 is an answer");
    assert_eq!(res.status(), 304);
    assert!(res.body().is_empty());
}

#[test]
fn a_failure_line_names_the_route_never_its_ids() {
    let http = Http::for_test(&format!("http://127.0.0.1:{}", closed_port()), timeouts());
    let path = "/v1/vaults/vaultplantq9/o/f/keyplantq9?after=cursorplantq9";
    let _ = http.send(&Request::new(Method::Get, path.to_owned()), None);
    let lines: Vec<String> = kalem_core::captured_log()
        .into_iter()
        .filter(|line| line.starts_with("sync http: GET object failed"))
        .collect();
    assert!(!lines.is_empty(), "the failure line is logged");
    for path in [
        "/v1/vaults/vaultplantq9/uploads/uploadplantq9/3",
        "/v1/devices/deviceplantq9",
        "/v1/challenge/challengeplantq9",
        "/v1/vaults/vaultplantq9",
        "/v1/somethingplantq9/else",
    ] {
        assert!(!route_of(path).contains("plantq9"), "{path}");
    }
    for line in kalem_core::captured_log() {
        assert!(!line.contains("plantq9"), "no id reaches the log: {line}");
    }
}

#[test]
fn failure_lines_carry_no_url() {
    let http = Http::for_test(&format!("http://127.0.0.1:{}", closed_port()), timeouts());
    let err = http
        .send(&Request::new(Method::Get, "/v1/meta".to_owned()), None)
        .err_msg("nothing listens");
    assert_eq!(err, SendError::Network);
    let lines = kalem_core::captured_log();
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("sync http: GET meta failed (network:")),
        "the failure line is logged"
    );
    for line in lines.iter().filter(|line| line.starts_with("sync http:")) {
        assert!(
            !line.contains("http://") && !line.contains("127.0.0.1"),
            "no URL reaches the log: {line}"
        );
    }
}

#[test]
fn authorization_header_is_sensitive_and_invalid_token_fails_without_leaking() {
    let secret = "ks1_http_secret_token_do_not_expose";
    let value = wire::build_authorization_header(secret).expect("valid token header");
    assert!(value.is_sensitive(), "authorization header is sensitive");
    assert_eq!(value.as_bytes(), format!("Bearer {secret}").as_bytes());
    assert!(!format!("{value:?}").contains(secret));

    let bad = "ks1_bad\ntoken_do_not_log";
    assert!(wire::build_authorization_header(bad).is_err());
    let http = Http::for_test(&format!("http://127.0.0.1:{}", closed_port()), timeouts());
    let err = http
        .send(
            &Request::new(Method::Get, "/v1/account".to_owned()),
            Some(bad),
        )
        .err_msg("invalid header token fails");
    assert_eq!(err, SendError::Network);
    let lines = kalem_core::captured_log();
    assert!(
        lines
            .iter()
            .any(|line| line == "sync http: GET account failed (network: bad request)"),
        "invalid token logs fixed bad request detail"
    );
    for line in &lines {
        assert!(
            !line.contains("ks1_bad") && !line.contains("token_do_not_log"),
            "no token fragment reaches the log: {line}"
        );
    }
}

#[test]
fn publish_assertion_503_does_not_freeze_sync_account_calls() {
    let stub = Stub::start(|seen| match seen.path.as_str() {
        "/v1/publish/assertion" => {
            Answer::json(503, r#"{"error":"unavailable"}"#).header("Retry-After", "600")
        }
        "/v1/account" => Answer::json(200, r#"{"ok":true}"#),
        "/v1/auth/sign-out" => Answer::status(204),
        other => panic!("unexpected path {other}"),
    });
    let http = door(&stub);
    let gov = crate::hosted_governor();
    let now = Millis::from_u64(1_000);
    let assert_req = Request::new(Method::Post, "/v1/publish/assertion".to_owned())
        .json(r#"{"use":"desktop"}"#.to_owned());
    let first = http
        .call(&gov, now, AccountCall::Token, &assert_req, Some(TOKEN))
        .ok_msg("503 returns response");
    assert_eq!(first.status(), 503);

    let acct_req = Request::new(Method::Get, "/v1/account".to_owned());
    let second = http
        .call(
            &gov,
            Millis::from_u64(1_001),
            AccountCall::Token,
            &acct_req,
            Some(TOKEN),
        )
        .ok_msg("account call stays admitted after publish-assertion 503");
    assert_eq!(second.status(), 200);

    let signout_req = Request::new(Method::Post, "/v1/auth/sign-out".to_owned());
    let third = http
        .call(
            &gov,
            Millis::from_u64(1_002),
            AccountCall::Token,
            &signout_req,
            Some(TOKEN),
        )
        .ok_msg("sign-out stays admitted after publish-assertion 503");
    assert_eq!(third.status(), 204);
}

#[test]
fn publish_assertion_oversized_response_is_rejected() {
    let huge = format!(
        r#"{{"assertion":"{}","expiresAt":9999999999}}"#,
        "a".repeat(20_000)
    );
    let stub = Stub::start(move |_| Answer::json(200, &huge));
    let http = door(&stub);
    let gov = crate::hosted_governor();
    let req = Request::new(Method::Post, "/v1/publish/assertion".to_owned())
        .json(r#"{"use":"desktop"}"#.to_owned());
    let err = http
        .call(
            &gov,
            Millis::from_u64(1_000),
            AccountCall::Token,
            &req,
            Some(TOKEN),
        )
        .err_msg("oversized assertion response fails");
    assert!(matches!(err, CallError::Network));
}
