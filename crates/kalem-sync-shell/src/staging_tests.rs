use super::super::staging_file::{SecretError, parse_secrets};
use super::super::stub::{Answer, Stub};
use super::*;

fn timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(5),
        first_byte_base: Duration::from_millis(300),
        first_byte_per_mb: Duration::ZERO,
        stall: Duration::from_millis(300),
        poll: Duration::from_millis(5),
    }
}

fn teardown(stub: &Stub, signup: bool) -> Teardown {
    Teardown {
        http: Http::for_test(stub.base(), timeouts()),
        gov: SharedGovernor::with_policy(Policy::Hosted),
        token: Zeroizing::new(String::from("e7-loopback-token")),
        device: String::from("e7-loopback-device"),
        auth: signup.then(|| {
            AuthKey::from_bytes(random_array::<32>().expect("os randomness for the test auth"))
        }),
    }
}

#[test]
fn secret_file_signin_mode_parses() {
    let secrets = parse_secrets(
        "kalem-staging-key: e7-loopback-header\nlogin: e7writer\npassword: e7-password\n",
    )
    .expect("the sign-in file parses");
    assert!(
        secrets.header.0 == "kalem-staging-key",
        "the planted field was parsed"
    );
    assert!(
        secrets.header.1 == "e7-loopback-header",
        "the planted field was parsed"
    );
    assert_eq!(secrets.host, STAGING_BASE_URL);
    match &secrets.mode {
        Mode::SignIn { login, password } => {
            assert!(login == "e7writer", "the planted field was parsed");
            assert!(
                password.as_str() == "e7-password",
                "the planted field was parsed"
            );
        }
        Mode::SignUp => panic!("a login line means sign-in mode"),
    }
}

#[test]
fn secret_file_signup_mode_parses() {
    let secrets = parse_secrets("\n  kalem-staging-key : e7:with:colons  \n\n")
        .expect("the sign-up file parses");
    assert!(
        secrets.header.1 == "e7:with:colons",
        "the planted field was parsed"
    );
    assert!(matches!(secrets.mode, Mode::SignUp));
}

#[test]
fn secret_file_with_the_staging_host_parses() {
    let text = format!("kalem-staging-key: e7-loopback-header\nhost: {STAGING_BASE_URL}\n");
    let secrets = parse_secrets(&text).expect("the staging host parses");
    assert_eq!(secrets.host, STAGING_BASE_URL);
}

#[test]
fn secret_file_refuses_another_host() {
    for text in [
        "kalem-staging-key: e7marker-header\nhost: http://127.0.0.1:9\n",
        "kalem-staging-key: e7marker-header\nhost: https://sync.kalem.ink\n",
    ] {
        let error = parse_secrets(text).expect_err("another host refuses");
        assert_eq!(error, SecretError::RefusedHost);
        assert!(
            !format!("{error}").contains("e7marker"),
            "the refusal names no content"
        );
        assert!(
            !format!("{error:?}").contains("e7marker"),
            "the refusal names no content"
        );
    }
}

#[test]
fn secret_file_malformed_cases_fail_quietly() {
    let cases: &[(&str, SecretError)] = &[
        (
            "login: e7marker-login\npassword: e7marker-password\n",
            SecretError::NoHeader,
        ),
        (
            "kalem-staging-key: e7marker-a\nother: e7marker-b\n",
            SecretError::TwoHeaders,
        ),
        (
            "kalem-staging-key: e7marker-h\nlogin: e7marker-login\n",
            SecretError::LoginNeedsPassword,
        ),
        (
            "kalem-staging-key: e7marker-h\npassword: e7marker-password\n",
            SecretError::PasswordNeedsLogin,
        ),
        ("kalem-staging-key e7marker-nocolon\n", SecretError::BadLine),
        ("kalem-staging-key: \n", SecretError::BadLine),
        (": e7marker-nokey\n", SecretError::BadLine),
        ("bad header: e7marker-value\n", SecretError::BadLine),
        ("x-test-gate: a\0b\n", SecretError::BadLine),
        ("Host: e7marker-host\n", SecretError::BadLine),
        (
            "kalem-staging-key: e7marker-h\nlogin: a\nlogin: b\npassword: c\n",
            SecretError::DuplicateKey,
        ),
        (
            "kalem-staging-key: e7marker-h\nhost: a\nhost: b\n",
            SecretError::DuplicateKey,
        ),
    ];
    for (i, (text, want)) in cases.iter().enumerate() {
        let error = match parse_secrets(text) {
            Ok(_) => panic!("malformed case {} was accepted", i + 1),
            Err(error) => error,
        };
        assert_eq!(&error, want);
        assert!(
            !format!("{error}").contains("e7marker"),
            "the failure names no content"
        );
        assert!(
            !format!("{error:?}").contains("e7marker"),
            "the failure names no content"
        );
    }
}

#[test]
fn secrets_debug_names_no_content() {
    let signin = parse_secrets(
        "kalem-staging-key: e7marker-header\nlogin: e7marker-login\npassword: e7marker-password\n",
    )
    .expect("the sign-in file parses");
    assert!(
        format!("{signin:?}") == "Secrets { mode: SignIn }",
        "sign-in debug is redacted"
    );
    let signup =
        parse_secrets("kalem-staging-key: e7marker-header\n").expect("the sign-up file parses");
    assert!(
        format!("{signup:?}") == "Secrets { mode: SignUp }",
        "sign-up debug is redacted"
    );
}

#[test]
fn summary_is_pinned_and_redacted() {
    let steps = [
        Step {
            name: "meta",
            ok: true,
        },
        Step {
            name: "auth",
            ok: false,
        },
        Step {
            name: "objects",
            ok: true,
        },
    ];
    assert_eq!(
        render_summary(&steps, 12, "e7accountid", "2026-11-12T00:00:00Z"),
        "staging smoke: 2/3 steps held\n\
             meta: ok\n\
             auth: FAILED\n\
             objects: ok\n\
             requests: 12\n\
             account: e7accountid\n\
             utc: 2026-11-12T00:00:00Z\n"
    );
}

#[test]
#[should_panic(expected = "a staging base is the staging host only")]
fn staging_door_refuses_loopback() {
    let _ = Http::for_staging_test("http://127.0.0.1:9", timeouts());
}

#[test]
#[should_panic(expected = "a test base is loopback http")]
fn test_door_refuses_the_staging_base() {
    let _ = Http::for_test(STAGING_BASE_URL, timeouts());
}

#[test]
fn staging_challenge_solve_refuses_a_non_staging_door() {
    let stub = Stub::start(|_| Answer::status(204));
    let http = Http::for_test(stub.base(), timeouts());
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    assert_eq!(
        http.solve_staging_challenge(&gov, elapsed_now(), "fake"),
        None
    );
    assert!(stub.seen().is_empty());
}

#[test]
fn staging_channel_uses_the_staging_base() {
    let http = Http::for_staging_test(STAGING_BASE_URL, timeouts());
    let live = Live::for_staging_test(
        http,
        SharedGovernor::with_policy(Policy::Hosted),
        Zeroizing::new(String::from("e7-loopback-token")),
        7,
        Millis::from_u64(1),
    );
    assert_eq!(live.base(), "wss://sync-staging.kalem.ink/v1/live");
}

#[test]
fn teardown_deletes_only_the_device_in_signin_mode() {
    let stub = Stub::start(|seen| {
        if seen.method == "DELETE" && seen.path == "/v1/devices/e7-loopback-device" {
            Answer::status(204)
        } else {
            Answer::json(500, r#"{"error":"internal"}"#)
        }
    });
    let report = teardown(&stub, false).run();
    assert!(report.device);
    assert_eq!(report.account, None);
    let seen = stub.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "DELETE");
}

#[test]
fn teardown_deletes_the_account_then_the_device() {
    let stub = Stub::start(|seen| {
        if seen.method == "POST" && seen.path == "/v1/account/delete" {
            Answer::status(202)
        } else if seen.method == "DELETE" {
            Answer::status(204)
        } else {
            Answer::json(500, r#"{"error":"internal"}"#)
        }
    });
    let report = teardown(&stub, true).run();
    assert!(report.device);
    assert_eq!(report.account, Some(true));
    let seen = stub.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v1/account/delete");
}

#[test]
fn teardown_runs_on_drop() {
    let stub = Stub::start(|seen| {
        if seen.method == "POST" && seen.path == "/v1/account/delete" {
            Answer::status(202)
        } else if seen.method == "DELETE" {
            Answer::status(204)
        } else {
            Answer::json(500, r#"{"error":"internal"}"#)
        }
    });
    {
        let _guard = Guard {
            inner: Some(teardown(&stub, true)),
        };
    }
    let seen = stub.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].path, "/v1/account/delete");
}

#[test]
fn teardown_finish_is_once() {
    let stub = Stub::start(|seen| {
        if seen.method == "POST" && seen.path == "/v1/account/delete" {
            Answer::status(202)
        } else if seen.method == "DELETE" {
            Answer::status(204)
        } else {
            Answer::json(500, r#"{"error":"internal"}"#)
        }
    });
    let mut guard = Guard {
        inner: Some(teardown(&stub, true)),
    };
    let report = guard.finish();
    assert!(report.device);
    assert_eq!(report.account, Some(true));
    drop(guard);
    assert_eq!(stub.seen().len(), 1);
}

#[test]
fn teardown_report_holds_only_when_every_delete_landed() {
    assert!(
        TeardownReport {
            device: true,
            account: Some(true),
            causes: Vec::new(),
        }
        .held()
    );
    assert!(
        TeardownReport {
            device: true,
            account: None,
            causes: Vec::new(),
        }
        .held()
    );
    assert!(
        !TeardownReport {
            device: false,
            account: Some(true),
            causes: Vec::new(),
        }
        .held()
    );
    assert!(
        !TeardownReport {
            device: true,
            account: Some(false),
            causes: Vec::new(),
        }
        .held()
    );
}

#[test]
fn teardown_reports_the_stop_its_own_401_sets() {
    let stub = Stub::start(|seen| {
        if seen.method == "DELETE" {
            Answer::json(401, r#"{"error":"unauthorized"}"#)
        } else {
            Answer::json(500, r#"{"error":"internal"}"#)
        }
    });
    let report = teardown(&stub, false).run();
    assert!(!report.device);
    assert_eq!(report.account, None);
    assert_eq!(report.causes, ["device-delete stopped (Unauthorized)"]);
    assert_eq!(
        report.describe(),
        "the teardown failed: device-delete stopped (Unauthorized)"
    );
}

#[test]
fn teardown_reports_a_stop_that_blocks_it() {
    use kalem_sync_engine::hosted::StopKind;

    let stub = Stub::start(|seen| {
        if seen.method == "POST" && seen.path == "/v1/account/delete" {
            Answer::status(202)
        } else if seen.method == "DELETE" {
            Answer::status(204)
        } else {
            Answer::json(500, r#"{"error":"internal"}"#)
        }
    });
    let down = teardown(&stub, true);
    down.gov.lock().set_stop(StopKind::Unauthorized);
    let report = down.run();
    assert!(!report.device);
    assert_eq!(report.account, Some(false));
    assert_eq!(
        report.causes,
        [
            "account-delete refused under stop (Unauthorized)",
            "device-delete refused under stop (Unauthorized)",
        ]
    );
    assert!(stub.seen().is_empty());
}

#[test]
fn teardown_survives_a_refused_account_and_a_gone_device() {
    let stub = Stub::start(|seen| {
        if seen.method == "POST" && seen.path == "/v1/account/delete" {
            Answer::json(401, r#"{"error":"bad_credentials"}"#)
        } else if seen.method == "DELETE" {
            Answer::status(404)
        } else {
            Answer::json(500, r#"{"error":"internal"}"#)
        }
    });
    let report = teardown(&stub, true).run();
    assert!(report.device);
    assert_eq!(report.account, Some(false));
    assert_eq!(stub.seen().len(), 2);
}

#[test]
fn resolve_without_a_file_returns_none() {
    assert!(
        resolve(None::<&str>)
            .expect("no variable resolves")
            .is_none()
    );
    assert!(
        resolve(Some("/nonexistent/e7-no-secret-file"))
            .expect("an unreadable file resolves")
            .is_none()
    );
}

#[test]
fn resolve_with_a_file_parses() {
    let dir = tempfile::tempdir().expect("a temp dir for the secret file");
    let path = dir.path().join("staging-secret");
    std::fs::write(&path, "kalem-staging-key: e7-loopback-header\n").expect("the file writes");
    let secrets = resolve(Some(path.to_str().expect("the path is UTF-8")))
        .expect("the file resolves")
        .expect("a readable file parses");
    assert!(matches!(secrets.mode, Mode::SignUp));
}
