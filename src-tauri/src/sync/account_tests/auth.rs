use std::sync::atomic::AtomicBool;

use super::*;

#[test]
fn sign_in_as_another_account_retires_the_old() {
    let account_b = id('f');
    let device_b = id('g');
    let token_b = token('b');
    let wrap = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account_b, &device_b, &token_b, &wrap))
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let (handle, lane) = rig.start();
    let (_tmp, _root, project, _id) = w::book("Kitab A");
    w::open_and_settle_on(&handle, &rig.rig.host, &project);
    std::thread::sleep(Duration::from_millis(300));
    let ops_with_a = || {
        rig.rig
            .host
            .seen
            .lock()
            .unwrap()
            .ops
            .iter()
            .filter(|op| op.token == TOKEN)
            .count()
    };
    let before = ops_with_a();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::SignedIn { .. })),
        "B signs in"
    );
    assert!(
        rig.secrets
            .all()
            .iter()
            .all(|(user, _)| !user.starts_with(w::ACCOUNT)),
        "no A item survives the retire"
    );
    for seen in rig.stub.seen() {
        for (name, value) in &seen.headers {
            if name.eq_ignore_ascii_case("authorization") {
                assert_ne!(
                    value,
                    &format!("Bearer {TOKEN}"),
                    "no later lane request carries A's token"
                );
            }
        }
    }
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Waiting)),
        "A's book waits for keys"
    );
    assert_eq!(handle.current_account(), Some(id('f')), "B is current");
    rig.rig
        .host
        .tokens
        .lock()
        .unwrap()
        .insert(id('f'), token('b'));
    let (_tmp, _root, project_b, _id) = w::book("Kitab B");
    handle.send(Msg::Open {
        shared: project_b.shared(),
        account: id('f'),
        rpid: id('h'),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s
                .book
                .as_ref()
                .is_some_and(|b| matches!(b.keys, SyncKeys::Ok) && b.last_settled.is_some())),
        "B's book drives"
    );
    assert_eq!(
        ops_with_a(),
        before,
        "no later worker request carries A's token"
    );
    project.close().unwrap();
    project_b.close().unwrap();
    rig.rig.host.slot.shutdown();
}

#[test]
fn sign_in_waits_for_the_old_kit() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    rig.secrets
        .set(&recovery_pending_user(w::ACCOUNT), "kit-text-test-only")
        .unwrap();
    let (handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KitPending)),
        "the sign-in waits for the old kit"
    );
    assert!(rig.stub.seen().is_empty(), "no request went out");
    assert_eq!(
        rig.secrets
            .get(&recovery_pending_user(w::ACCOUNT))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some("kit-text-test-only"),
        "A's kit is intact"
    );
    assert_eq!(
        handle.current_account().as_deref(),
        Some(w::ACCOUNT),
        "A is still current"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn sign_in_to_the_same_account_retires_nothing() {
    let account = id('a');
    let device = id('d');
    let renewed = token('n');
    let wrap = wrap_pw_b64(LOGIN_A, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &renewed, &wrap))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(&id('a'));
    rig.seed_login(&id('a'), LOGIN_A);
    let (handle, lane) = rig.start();
    let (_tmp, _root, project, _id) = w::book("Kitab A");
    w::sign_in(&handle, &id('a'));
    handle.send(Msg::Open {
        shared: project.shared(),
        account: id('a'),
        rpid: id('h'),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .book
            .as_ref()
            .is_some_and(|b| b.keys == SyncKeys::Ok && b.last_settled.is_some())),
        "the book's first round settles"
    );
    let out = lane
        .call(Req::Signin {
            login: LOGIN_A.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::SignedIn { .. })),
        "the same account signs in"
    );
    assert_eq!(
        rig.secrets
            .get(&token_user(&id('a')))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some(token('n')).as_deref(),
        "the token renews"
    );
    assert!(
        rig.stub.seen().iter().any(|s| s.path == "/v1/auth/sign-out"
            && s.headers.iter().any(|(name, value)| {
                name.eq_ignore_ascii_case("authorization") && value == &format!("Bearer {TOKEN}")
            })),
        "the stale token was revoked"
    );
    assert!(
        !rig.rig.host.seen.lock().unwrap().doors[0].is_cancelled(),
        "no retire ran: the worker's door stays uncancelled"
    );
    assert_eq!(
        handle.current_account().as_deref(),
        Some(id('a')).as_deref(),
        "still current"
    );
    rig.secrets
        .set(&recovery_pending_user(&id('a')), "kit-text-test-only")
        .unwrap();
    let at = rig.stub.seen().len();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_A.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KitPending)),
        "the same account waits for its kit"
    );
    assert_eq!(rig.stub.seen().len(), at, "no request went out");
    project.close().unwrap();
    rig.rig.host.slot.shutdown();
}

#[test]
fn signin_holds_this_device_without_a_listing() {
    let account = id('f');
    let this = id('d');
    let other = id('e');
    let fresh = token('b');
    let wrap = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &this, &fresh, &wrap))
            }
            ("DELETE", path) if path == format!("/v1/devices/{other}") => Answer::status(204),
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::SignedIn { .. })),
        "B signs in"
    );
    let out = lane
        .call(Req::DeviceRemove { id: id('e') })
        .expect("the remove answers");
    assert!(
        matches!(out, Reply::DeviceRemove(SyncDeviceRemove::Removed)),
        "the other device deletes"
    );
    let out = lane
        .call(Req::DeviceRemove { id: id('d') })
        .expect("the remove answers");
    assert!(
        matches!(out, Reply::DeviceRemove(SyncDeviceRemove::Removed)),
        "this device signs out"
    );
    assert!(
        rig.stub.seen().iter().all(|s| s.path != "/v1/devices"),
        "no list was fetched"
    );
    assert_eq!(handle.current_account(), None, "signed out");
    assert!(rig.secrets.all().is_empty(), "the keychain is clear");
    rig.rig.host.slot.shutdown();
}

#[test]
fn signin_replace_completes_with_the_held_keys() {
    let account = id('f');
    let victim = id('v');
    let other = id('e');
    let fresh = token('b');
    let wrap = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                let body = String::from_utf8_lossy(&seen.body).into_owned();
                if body.contains("replaceDevice") {
                    Answer::json(200, &signin_json(&account, &victim, &fresh, &wrap))
                } else {
                    Answer::json(409, &limit_json(&victim, &other))
                }
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    let Reply::Signin(SyncSignin::DeviceLimit { devices }) = out else {
        panic!("the limit answers");
    };
    assert_eq!(devices.len(), 2, "the fresh list carries two");
    assert!(
        devices
            .iter()
            .all(|row| row.id == id('v') || row.id == id('e')),
        "the held ids only"
    );
    let at = rig.stub.seen().len();
    let out = lane
        .call(Req::SigninReplace { id: id('x') })
        .expect("the replace answers");
    assert!(
        matches!(out, Reply::SigninReplace(SyncSignin::Invalid)),
        "an unheld id refuses"
    );
    assert_eq!(rig.stub.seen().len(), at, "no request went out");
    let out = lane
        .call(Req::SigninReplace { id: id('v') })
        .expect("the replace answers");
    assert!(
        matches!(out, Reply::SigninReplace(SyncSignin::SignedIn { .. })),
        "the held id signs in"
    );
    let seen = rig.stub.seen();
    assert_eq!(
        seen.iter().filter(|s| s.path == "/v1/auth/params").count(),
        1,
        "one params"
    );
    assert_eq!(
        seen.iter().filter(|s| s.path == "/v1/auth/sign-in").count(),
        2,
        "two sign-ins"
    );
    for s in seen.iter().filter(|s| s.path == "/v1/auth/sign-in") {
        assert!(
            !String::from_utf8_lossy(&s.body).contains("password"),
            "no password crosses, only the derived key"
        );
    }
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_expired_limit_hold_answers_invalid() {
    let victim = id('v');
    let other = id('e');
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => Answer::json(409, &limit_json(&victim, &other)),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::DeviceLimit { .. })),
        "the limit answers"
    );
    rig.clock.advance(10 * 60 * 1_000 + 1);
    let at = rig.stub.seen().len();
    let out = lane
        .call(Req::SigninReplace { id: id('v') })
        .expect("the replace answers");
    assert!(
        matches!(out, Reply::SigninReplace(SyncSignin::Invalid)),
        "the expired hold refuses"
    );
    assert_eq!(rig.stub.seen().len(), at, "no request went out");
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::DeviceLimit { .. })),
        "the next sign-in proceeds"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn signup_maps_closing_and_a_dead_challenge() {
    use std::sync::atomic::AtomicUsize;
    let challenge = id('c');
    let attempts = Arc::new(AtomicUsize::new(0));
    let rig = lane_rig({
        let attempts = Arc::clone(&attempts);
        let challenge = challenge.clone();
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => Answer::json(201, &challenge_json(&challenge)),
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/sign-up") => {
                let n = attempts.fetch_add(1, Ordering::SeqCst);
                match n {
                    0 => Answer::json(403, r#"{"error":"closing"}"#),
                    1 => Answer::json(400, r#"{"error":"kdf_too_weak"}"#),
                    _ => Answer::json(403, r#"{"error":"challenge"}"#),
                }
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    });
    let (_handle, lane) = rig.start();
    lane.call(Req::SignupStart).expect("the start answers");
    let finish = || {
        lane.call(Req::SignupFinish {
            login: SyncLogin {
                kind: SyncLoginKind::Username,
                value: LOGIN_B.into(),
            },
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the finish answers")
    };
    assert!(
        matches!(finish(), Reply::SignupFinish(SyncSignup::Closing)),
        "closing answers"
    );
    assert!(
        matches!(finish(), Reply::SignupFinish(SyncSignup::KdfRefused)),
        "a weak KDF answers"
    );
    assert!(
        matches!(finish(), Reply::SignupFinish(SyncSignup::NoChallenge)),
        "a dead challenge answers"
    );
    let at = rig.stub.seen().len();
    assert!(
        matches!(finish(), Reply::SignupFinish(SyncSignup::NoChallenge)),
        "with nothing held, no_challenge answers"
    );
    assert_eq!(rig.stub.seen().len(), at, "no request went out");
    assert_eq!(
        attempts.load(Ordering::SeqCst),
        3,
        "three sign-ups went out"
    );
    for line in crate::core::captured_log() {
        assert!(
            !(line.contains("sign-up") && line.contains("failed to use")),
            "no failure line: {line}"
        );
    }
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_gone_challenge_is_dropped() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("POST", "/v1/challenge") => Answer::json(201, &challenge_json(&id('c'))),
        ("GET", path) if path == format!("/v1/challenge/{}", id('c')) => Answer::status(404),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    let (_handle, lane) = rig.start();
    lane.call(Req::SignupStart).expect("the start answers");
    let out = lane.call(Req::ChallengePoll).expect("the poll answers");
    assert!(
        matches!(out, Reply::ChallengePoll(SyncChallengePoll::Gone)),
        "the poll answers gone"
    );
    let out = lane.call(Req::ChallengePoll).expect("the poll answers");
    assert!(
        matches!(out, Reply::ChallengePoll(SyncChallengePoll::Gone)),
        "nothing is held anymore"
    );
    let out = lane
        .call(Req::SignupFinish {
            login: SyncLogin {
                kind: SyncLoginKind::Username,
                value: LOGIN_B.into(),
            },
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::SignupFinish(SyncSignup::NoChallenge)),
        "the finish finds no challenge"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn keys_retry_completes_the_sign_in() {
    let account = id('f');
    let device = id('d');
    let fresh = token('b');
    let wrap = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &fresh, &wrap))
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let failing = Arc::new(FailSets::failing(&rig.secrets, 2));
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::clone(&failing) as Arc<dyn SecretStore>);
    let (handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KeysNotSaved)),
        "the failed write holds"
    );
    assert_eq!(handle.current_account(), None, "nothing is current yet");
    failing.heal();
    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Retry,
        })
        .expect("the retry answers");
    assert!(
        matches!(out, Reply::KeysRetry(SyncKeysRetry::Retried { .. })),
        "the retry completes"
    );
    assert_eq!(handle.current_account(), Some(id('f')), "the adopt landed");
    assert_eq!(
        rig.secrets
            .get(&token_user(&id('f')))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some(token('b')).as_deref(),
        "the token landed"
    );
    assert!(
        rig.rig.host.wait_snapshot(|s| s.account.is_some()),
        "the feed landed"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn auth_flows_wait_while_keys_are_held() {
    let account = id('f');
    let device = id('d');
    let fresh = token('b');
    let wrap = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &fresh, &wrap))
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let failing = Arc::new(FailSets::failing(&rig.secrets, 2));
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::clone(&failing) as Arc<dyn SecretStore>);
    let (handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KeysNotSaved)),
        "the sign-in holds"
    );
    let at = rig.stub.seen().len();
    for req in [
        Req::SignupStart,
        Req::ChallengePoll,
        Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        },
        Req::SigninReplace { id: id('v') },
        Req::RecoverBegin {
            login: LOGIN_B.into(),
            recovery_key: Zeroizing::new("AAAA AAAA AAAA AAAA AAAA AAAA AAAA".into()),
        },
        Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        },
        Req::PasswordChange {
            current_password: Zeroizing::new(PASSWORD.into()),
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
            sign_out_others: false,
        },
        Req::RecoveryRotate {
            password: Zeroizing::new(PASSWORD.into()),
        },
    ] {
        assert!(
            matches!(lane.call(req), Err(e) if e.kind == ErrorKind::Busy),
            "an auth flow waits while keys are held"
        );
    }
    assert_eq!(rig.stub.seen().len(), at, "no request went out");
    let out = lane.call(Req::Kit).expect("the kit answers");
    assert!(
        matches!(out, Reply::Kit(None)),
        "the kit is null with nothing on disk"
    );
    lane.call(Req::KitDone).expect("kit_done is a no-op");
    failing.heal();
    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Retry,
        })
        .expect("the retry answers");
    assert!(
        matches!(out, Reply::KeysRetry(SyncKeysRetry::Retried { .. })),
        "then retry completes it"
    );
    assert_eq!(handle.current_account(), Some(id('f')));
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_discarded_sign_up_says_orphaned() {
    let account = id('f');
    let device = id('d');
    let fresh = token('b');
    let challenge = id('c');
    let wrap = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => Answer::json(201, &challenge_json(&challenge)),
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/sign-up") => {
                Answer::json(201, &signup_json(&account, &device, &fresh))
            }
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &fresh, &wrap))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let failing = Arc::new(FailSets::failing(&rig.secrets, 2));
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::clone(&failing) as Arc<dyn SecretStore>);
    let (handle, lane) = rig.start();
    lane.call(Req::SignupStart).expect("the start answers");
    let out = lane
        .call(Req::SignupFinish {
            login: SyncLogin {
                kind: SyncLoginKind::Username,
                value: LOGIN_B.into(),
            },
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::SignupFinish(SyncSignup::KeysNotSaved)),
        "the sign-up holds"
    );
    let at = rig.stub.seen().len();
    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Discard,
        })
        .expect("the discard answers");
    assert!(
        matches!(
            out,
            Reply::KeysRetry(SyncKeysRetry::Discarded { orphaned: true })
        ),
        "a discarded sign-up says orphaned"
    );
    assert!(
        rig.stub.seen()[at..]
            .iter()
            .any(|s| s.path == "/v1/auth/sign-out"),
        "the held token was revoked"
    );
    assert_eq!(handle.current_account(), None, "nothing is current");
    assert!(rig.secrets.all().is_empty(), "the hold's items are gone");
    failing.set_fail_from(4);
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KeysNotSaved)),
        "the sign-in holds"
    );
    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Discard,
        })
        .expect("the discard answers");
    assert!(
        matches!(
            out,
            Reply::KeysRetry(SyncKeysRetry::Discarded { orphaned: false })
        ),
        "a discarded sign-in says no orphan"
    );
    assert_eq!(handle.current_account(), None, "nothing is current");
    rig.rig.host.slot.shutdown();
}

#[test]
fn books_first_after_expiry_revokes_the_held_token() {
    let account = id('f');
    let device = id('d');
    let fresh = token('b');
    let wrap = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &fresh, &wrap))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let failing = Arc::new(FailSets::failing(&rig.secrets, 2));
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::clone(&failing) as Arc<dyn SecretStore>);
    let (handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KeysNotSaved)),
        "the sign-in holds"
    );
    rig.clock.advance(10 * 60 * 1_000 + 1);
    let at = rig.stub.seen().len();
    assert!(lane.call(Req::Books).is_err(), "Books requires sign-in");
    assert!(
        rig.stub.seen()[at..]
            .iter()
            .any(|s| s.path == "/v1/auth/sign-out"),
        "Books revoked the expired hold before replying"
    );
    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Retry,
        })
        .expect("the retry answers");
    assert!(
        matches!(out, Reply::KeysRetry(SyncKeysRetry::Invalid)),
        "the expired hold answers invalid"
    );
    failing.set_fail_from(4);
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KeysNotSaved)),
        "the next auth flow proceeds (and holds again)"
    );
    assert_eq!(handle.current_account(), None, "nothing is current");
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_same_account_discard_restores_the_stored_keys() {
    let account = id('a');
    let device = id('d');
    let renewed = token('n');
    let wrap = wrap_pw_b64(LOGIN_A, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &renewed, &wrap))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let failing = Arc::new(FailSets::failing(&rig.secrets, 3));
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::clone(&failing) as Arc<dyn SecretStore>);
    rig.seed(&id('a'));
    rig.seed_login(&id('a'), LOGIN_A);
    let (handle, lane) = rig.start();
    w::sign_in(&handle, &id('a'));
    let out = lane
        .call(Req::Signin {
            login: LOGIN_A.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KeysNotSaved)),
        "the failed write holds"
    );
    assert_eq!(
        rig.secrets
            .get(&token_user(&id('a')))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some(token('n')).as_deref(),
        "the failed adopt overwrote the token"
    );
    failing.heal();
    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Discard,
        })
        .expect("the discard answers");
    assert!(
        matches!(
            out,
            Reply::KeysRetry(SyncKeysRetry::Discarded { orphaned: false })
        ),
        "the discard lands"
    );
    assert_eq!(
        rig.secrets
            .get(&token_user(&id('a')))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some(TOKEN),
        "the stored token is back"
    );
    assert_eq!(
        rig.secrets
            .get(&account_key_user(&id('a')))
            .unwrap()
            .as_deref(),
        Some(encode_account_key(&KEY_BYTES)).as_deref(),
        "the stored key is back"
    );
    assert_eq!(
        rig.secrets
            .get(&login_user(&id('a')))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some(LOGIN_A),
        "the stored login is back"
    );
    assert_eq!(
        handle.current_account().as_deref(),
        Some(id('a')).as_deref(),
        "A stays current"
    );
    assert_eq!(
        store::read_current(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths).unwrap(),
        Some(id('a')),
        "the pointer still names A"
    );
    assert!(
        rig.rig.host.slot.govs().get(&id('a')).is_some(),
        "no sign-out half ran: the governor stands"
    );
    let seen = rig.stub.seen();
    let signouts: Vec<_> = seen
        .iter()
        .filter(|s| s.path == "/v1/auth/sign-out")
        .collect();
    assert_eq!(signouts.len(), 1, "one revoke went out");
    assert!(
        signouts[0].headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("authorization") && value == &format!("Bearer {}", token('n'))
        }),
        "the held token was revoked, the stored one kept"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_same_account_retry_revokes_the_stored_token() {
    let account = id('a');
    let device = id('d');
    let renewed = token('n');
    let wrap = wrap_pw_b64(LOGIN_A, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &renewed, &wrap))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let failing = Arc::new(FailSets::failing(&rig.secrets, 2));
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::clone(&failing) as Arc<dyn SecretStore>);
    rig.seed(&id('a'));
    rig.seed_login(&id('a'), LOGIN_A);
    let (handle, lane) = rig.start();
    let govs = rig.rig.host.slot.govs();
    let original = govs.get_or(&id('a'), || {
        SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted)
    });
    let out = lane
        .call(Req::Signin {
            login: LOGIN_A.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KeysNotSaved)),
        "the failed write holds"
    );
    let paid =
        kalem_sync_engine::hosted::account::account_from_text(&paid_json_for(&id('a'))).unwrap();
    let seen_at = rig.rig.host.clock_now();
    original.lock().note_account(seen_at, &paid, None);
    let accepted = original.lock().account_stamp().unwrap();
    failing.heal();
    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Retry,
        })
        .expect("the retry answers");
    let Reply::KeysRetry(SyncKeysRetry::Retried { account }) = out else {
        panic!("the retry completes");
    };
    assert_eq!(
        account.state,
        crate::core::sync_model::SyncAccountStatus::Active
    );
    let installed = govs.get(&id('a')).unwrap();
    assert_ne!(installed.session(), original.session());
    assert_eq!(installed.lock().account_stamp(), Some(accepted));
    assert!(rig.rig.host.wait_snapshot(|snapshot| {
        snapshot
            .account
            .as_ref()
            .and_then(|account| account.view.as_ref())
            .is_some_and(|view| view.state == crate::core::sync_model::SyncAccountStatus::Active)
    }));
    lane.call(Req::NoteDeleteOn {
        account: id('a'),
        session: original.session(),
        seq: accepted.sequence(),
    })
    .expect("the queued day note has finished");
    let pointer = || {
        store::delete_on_of(
            rig.rig.host.store_fs.as_ref(),
            &rig.rig.host.paths,
            &id('a'),
        )
    };
    assert_eq!(pointer(), Some(paid.delete_on.as_u64()));
    let sentinel = paid.delete_on.as_u64() + 1;
    store::note_delete_on(
        rig.rig.host.store_fs.as_ref(),
        &rig.rig.host.paths,
        &id('a'),
        Some(sentinel),
    )
    .unwrap();
    lane.call(Req::NoteDeleteOn {
        account: id('a'),
        session: original.session(),
        seq: accepted.sequence(),
    })
    .expect("the lane ignores work from the retired credentials");
    assert_eq!(pointer(), Some(sentinel));
    lane.call(Req::NoteDeleteOn {
        account: id('a'),
        session: installed.session(),
        seq: accepted.sequence(),
    })
    .expect("the lane files the winner for the installed credentials");
    assert_eq!(pointer(), Some(paid.delete_on.as_u64()));
    assert_eq!(
        rig.secrets
            .get(&token_user(&id('a')))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some(token('n')).as_deref(),
        "the new token landed"
    );
    assert_eq!(
        handle.current_account().as_deref(),
        Some(id('a')).as_deref(),
        "A stays current"
    );
    let seen = rig.stub.seen();
    let revokes: Vec<_> = seen
        .iter()
        .filter(|s| s.path == "/v1/auth/sign-out")
        .collect();
    assert_eq!(revokes.len(), 1, "one revoke went out");
    assert!(
        revokes[0].headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("authorization") && value == &format!("Bearer {TOKEN}")
        }),
        "the stored token was revoked"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_same_account_discard_signs_out_when_nothing_restores() {
    let account = id('a');
    let device = id('d');
    let renewed = token('n');
    let wrap = wrap_pw_b64(LOGIN_A, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &renewed, &wrap))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::new(FailSets::failing(&rig.secrets, 3)));
    rig.seed(&id('a'));
    rig.seed_login(&id('a'), LOGIN_A);
    let (handle, lane) = rig.start();
    w::sign_in(&handle, &id('a'));
    let out = lane
        .call(Req::Signin {
            login: LOGIN_A.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KeysNotSaved)),
        "the failed write holds"
    );
    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Discard,
        })
        .expect("the discard answers");
    assert!(
        matches!(
            out,
            Reply::KeysRetry(SyncKeysRetry::Discarded { orphaned: false })
        ),
        "the discard lands"
    );
    assert_eq!(
        handle.current_account(),
        None,
        "nothing is current after the sign-out half"
    );
    assert_eq!(
        store::read_current(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths).unwrap(),
        None,
        "the pointer is gone"
    );
    assert!(
        rig.rig.host.slot.govs().get(&id('a')).is_none(),
        "the governor is gone"
    );
    assert_eq!(
        rig.secrets.get(&token_user(&id('a'))).unwrap(),
        None,
        "only the adopt's write is gone"
    );
    assert_eq!(
        rig.secrets
            .get(&account_key_user(&id('a')))
            .unwrap()
            .as_deref(),
        Some(encode_account_key(&KEY_BYTES)).as_deref(),
        "the stored key is never deleted"
    );
    assert_eq!(
        rig.secrets
            .get(&login_user(&id('a')))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some(LOGIN_A),
        "the stored login is never deleted"
    );
    let revoked: Vec<String> = rig
        .stub
        .seen()
        .iter()
        .filter(|s| s.path == "/v1/auth/sign-out")
        .flat_map(|s| {
            s.headers
                .iter()
                .filter(|(name, _)| name.eq_ignore_ascii_case("authorization"))
                .map(|(_, value)| value.clone())
        })
        .collect();
    assert!(
        revoked.contains(&format!("Bearer {}", token('n'))),
        "the held token was revoked"
    );
    assert!(
        revoked.contains(&format!("Bearer {TOKEN}")),
        "the stored token was revoked"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_retire_before_a_failed_write_clears_the_pointer() {
    let account_b = id('f');
    let device_b = id('g');
    let token_b = token('b');
    let wrap = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account_b, &device_b, &token_b, &wrap))
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::new(FailSets::failing(&rig.secrets, 2)));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let (handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KeysNotSaved)),
        "the failed write holds"
    );
    assert_eq!(
        store::read_current(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths).unwrap(),
        None,
        "the pointer cleared while the hold stands"
    );
    assert_eq!(handle.current_account(), None, "nothing is current");
    assert!(
        rig.secrets
            .all()
            .iter()
            .all(|(user, _)| !user.starts_with(w::ACCOUNT)),
        "no A item survives the retire"
    );
    let err = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Retry,
        })
        .err()
        .expect("the retry errors while the writes fail");
    assert_eq!(err.kind, ErrorKind::Io, "the hold stands");
    rig.rig.host.slot.shutdown();
}

#[test]
fn account_delete_clears_the_device_limit_hold() {
    let first = id('v');
    let second = id('w');
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => Answer::json(409, &limit_json(&first, &second)),
            ("POST", "/v1/account/delete") => Answer::status(202),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::DeviceLimit { .. })),
        "the limit holds"
    );
    let out = lane
        .call(Req::AccountDelete {
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the delete answers");
    assert!(
        matches!(out, Reply::AccountDelete(SyncAccountDelete::Deleted)),
        "the delete lands"
    );
    let at = rig.stub.seen().len();
    let out = lane
        .call(Req::SigninReplace { id: id('v') })
        .expect("the replace answers");
    assert!(
        matches!(out, Reply::SigninReplace(SyncSignin::Invalid)),
        "the abandoned hold is gone"
    );
    assert_eq!(rig.stub.seen().len(), at, "no request went out");
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_expired_device_limit_hold_stays_unusable_after_any_request() {
    let first = id('v');
    let second = id('w');
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => Answer::json(409, &limit_json(&first, &second)),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::DeviceLimit { .. })),
        "the limit holds"
    );
    rig.clock.advance(10 * 60 * 1_000 + 1);
    let out = lane.call(Req::ChallengePoll).expect("the poll answers");
    assert!(
        matches!(out, Reply::ChallengePoll(SyncChallengePoll::Gone)),
        "an unrelated request runs first"
    );
    let at = rig.stub.seen().len();
    let out = lane
        .call(Req::SigninReplace { id: id('v') })
        .expect("the replace answers");
    assert!(
        matches!(out, Reply::SigninReplace(SyncSignin::Invalid)),
        "the expired hold is gone"
    );
    assert_eq!(rig.stub.seen().len(), at, "no request went out");
    rig.rig.host.slot.shutdown();
}

#[test]
fn recover_finish_rises_to_a_pin_above_the_floor() {
    let r0 = new_recovery().expect("os randomness");
    let r0_text = encode_recovery(&r0).as_str().to_owned();
    let wrap0 = wrap_rec_b64(LOGIN_A, &r0_text);
    let account = id('q');
    let device = id('d');
    let fresh = token('b');
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/recover/begin") => {
                Answer::json(200, &begin_json(&account, "ticket-r0", &wrap0))
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/recover/finish") => {
                Answer::json(200, &finish_json(&device, &fresh, &account))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    let higher = kalem_sync_engine::crypto::kdf::KdfParams {
        m: 65_536,
        t: 4,
        p: 4,
    };
    let pins = kalem_sync_engine::hosted::auth::pin_accepted(
        &kalem_sync_engine::hosted::auth::Pins::empty(),
        LOGIN_A,
        &higher,
    )
    .expect("a pin above the floor");
    store::write_pins(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths, &pins).unwrap();
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::RecoverBegin {
            login: LOGIN_A.into(),
            recovery_key: Zeroizing::new(r0_text),
        })
        .expect("the begin answers");
    assert!(
        matches!(out, Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the begin lands"
    );
    let out = lane
        .call(Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(
            out,
            Reply::RecoverFinish(SyncRecoverFinish::Finished { .. })
        ),
        "the finish lands at the pin"
    );
    let seen = rig.stub.seen();
    let sent = seen
        .iter()
        .find(|s| s.path == "/v1/auth/recover/finish")
        .expect("the finish went out");
    let body: serde_json::Value = serde_json::from_slice(&sent.body).unwrap();
    assert_eq!(
        body["kdf"]["m"], 65_536,
        "the sent settings rose to the pin"
    );
    assert_eq!(body["kdf"]["t"], 4, "the sent settings rose to the pin");
    rig.rig.host.slot.shutdown();
}

#[test]
fn signup_sends_settings_raised_to_the_pin() {
    let account = id('f');
    let device = id('d');
    let fresh = token('b');
    let challenge = id('c');
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => Answer::json(201, &challenge_json(&challenge)),
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/sign-up") => {
                Answer::json(201, &signup_json(&account, &device, &fresh))
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let higher = kalem_sync_engine::crypto::kdf::KdfParams {
        m: 65_536,
        t: 4,
        p: 4,
    };
    let pins = kalem_sync_engine::hosted::auth::pin_accepted(
        &kalem_sync_engine::hosted::auth::Pins::empty(),
        LOGIN_B,
        &higher,
    )
    .expect("a pin above the floor");
    store::write_pins(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths, &pins).unwrap();
    let (_handle, lane) = rig.start();
    lane.call(Req::SignupStart).expect("the start answers");
    let out = lane
        .call(Req::SignupFinish {
            login: SyncLogin {
                kind: SyncLoginKind::Username,
                value: LOGIN_B.into(),
            },
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::SignupFinish(SyncSignup::SignedUp { .. })),
        "the sign-up lands"
    );
    let seen = rig.stub.seen();
    let sent = seen
        .iter()
        .find(|s| s.path == "/v1/auth/sign-up")
        .expect("the sign-up went out");
    let body: serde_json::Value = serde_json::from_slice(&sent.body).unwrap();
    assert_eq!(
        body["kdf"]["m"], 65_536,
        "the sent settings rose to the pin"
    );
    assert_eq!(body["kdf"]["t"], 4, "the sent settings rose to the pin");
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_unconfirmed_kit_flags_and_gates_nothing() {
    let account_a = id('q');
    let account_b = id('f');
    let device_b = id('g');
    let token_b = token('b');
    let r0 = new_recovery().expect("os randomness");
    let r0_text = encode_recovery(&r0).as_str().to_owned();
    let wrap0 = wrap_rec_b64(LOGIN_A, &r0_text);
    let wrap_b = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/recover/begin") => {
                Answer::json(200, &begin_json(&account_a, "ticket-r0", &wrap0))
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/recover/finish") => Answer::json(200, "{}").truncate_after(0),
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account_b, &device_b, &token_b, &wrap_b))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    let (handle, lane) = rig.start();
    let out = lane
        .call(Req::RecoverBegin {
            login: LOGIN_A.into(),
            recovery_key: Zeroizing::new(r0_text.clone()),
        })
        .expect("the begin answers");
    assert!(
        matches!(out, Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the begin lands"
    );
    let out = lane
        .call(Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::RecoverFinish(SyncRecoverFinish::Unknown)),
        "the dropped finish answers unknown"
    );
    let Reply::Kit(Some(kit)) = lane.call(Req::Kit).expect("the kit answers") else {
        panic!("the kit answers R1 in this session");
    };
    assert_ne!(kit.key, r0_text, "R1, not R0");
    assert!(kit.unconfirmed, "the kit is flagged unconfirmed");
    let out = lane.call(Req::Signout).expect("the sign-out answers");
    assert!(
        matches!(out, Reply::Signout(SyncSignout::SignedOut { .. })),
        "the sign-out is allowed past the unconfirmed kit"
    );
    assert_eq!(
        rig.secrets
            .get(&recovery_pending_user(&id('q')))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some(kit.key.as_str()),
        "the sign-out keeps the maybe-live R1"
    );
    rig.clock.advance(60_000);
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    w::sign_in(&handle, &id('q'));
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::SignedIn { .. })),
        "the adopt guard passes the unconfirmed kit"
    );
    assert_eq!(
        rig.secrets
            .get(&recovery_pending_user(&id('q')))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some(kit.key.as_str()),
        "the retire keeps the pending R1"
    );
    assert!(
        rig.secrets
            .get(&recovery_unconfirmed_user(&id('q')))
            .unwrap()
            .is_some(),
        "the marker stands on"
    );
    assert_eq!(
        handle.current_account().as_deref(),
        Some(id('f')).as_deref(),
        "B is current"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_unclear_rotate_keeps_the_pending_kit() {
    use std::collections::HashMap;
    let live: Arc<Mutex<(String, HashMap<String, String>)>> =
        Arc::new(Mutex::new(("none".to_owned(), HashMap::new())));
    let commits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let rig = lane_rig({
        let live = Arc::clone(&live);
        let commits = Arc::clone(&commits);
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/recovery") => {
                let body: serde_json::Value = serde_json::from_slice(&seen.body).unwrap();
                let auth = body["recoveryAuth"].as_str().unwrap().to_owned();
                let n = commits.fetch_add(1, Ordering::SeqCst);
                live.lock().unwrap().0 = auth;
                if n == 1 {
                    return Answer::json(200, "{}").truncate_after(0);
                }
                Answer::status(204)
            }
            ("POST", "/v1/auth/recover/begin") => {
                let body: serde_json::Value = serde_json::from_slice(&seen.body).unwrap();
                let auth = body["recoveryAuth"].as_str().unwrap();
                let live = live.lock().unwrap();
                if auth == live.0
                    && let Some(wrap) = live.1.get(auth)
                {
                    Answer::json(200, &begin_json(&id('q'), "ticket-live", wrap))
                } else {
                    Answer::json(401, r#"{"error":"bad_credentials"}"#)
                }
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    });
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let (_handle, lane) = rig.start();
    let rotate = || {
        lane.call(Req::RecoveryRotate {
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the rotate answers")
    };
    let kit_text = || {
        let Reply::Kit(kit) = lane.call(Req::Kit).expect("the kit answers") else {
            panic!("the kit answers");
        };
        kit.expect("a kit waits").key
    };
    let store_kit = |text: &str| {
        let mut live = live.lock().unwrap();
        live.1
            .insert(recovery_auth_b64(text), wrap_rec_b64(LOGIN_A, text));
    };
    assert!(
        matches!(rotate(), Reply::RecoveryRotate(SyncRotate::Rotated)),
        "the first rotate lands"
    );
    let first = kit_text();
    store_kit(&first);
    lane.call(Req::KitDone).expect("kit_done answers");
    assert!(
        matches!(rotate(), Reply::RecoveryRotate(SyncRotate::Unknown)),
        "the dropped rotate answers unknown"
    );
    let kept = kit_text();
    assert_ne!(kept, first, "the kept kit is the new R");
    store_kit(&kept);
    lane.call(Req::KitDone).expect("kit_done answers");
    rig.clock.advance(60_000);
    assert!(
        matches!(rotate(), Reply::RecoveryRotate(SyncRotate::Rotated)),
        "the retry converges"
    );
    let third = kit_text();
    store_kit(&third);
    let begin = |text: &str| {
        lane.call(Req::RecoverBegin {
            login: LOGIN_A.into(),
            recovery_key: Zeroizing::new(text.into()),
        })
        .expect("the begin answers")
    };
    assert!(
        matches!(
            begin(&first),
            Reply::RecoverBegin(SyncRecoverBegin::BadCredentials)
        ),
        "the pre-rotate kit is dead"
    );
    assert!(
        matches!(begin(&third), Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the new kit begins"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_refused_rotate_drops_the_pending_kit() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
        ("POST", "/v1/auth/recovery") => Answer::json(401, r#"{"error":"bad_credentials"}"#),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::RecoveryRotate {
            password: Zeroizing::new("salah-sandi-pasti-99".into()),
        })
        .expect("the rotate answers");
    assert!(
        matches!(out, Reply::RecoveryRotate(SyncRotate::BadCredentials)),
        "the wrong password refuses"
    );
    let out = lane.call(Req::Kit).expect("the kit answers");
    assert!(matches!(out, Reply::Kit(None)), "no kit waits");
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_unclear_finish_keeps_its_kit_in_session() {
    let account = id('q');
    let r0 = new_recovery().expect("os randomness");
    let r0_text = encode_recovery(&r0).as_str().to_owned();
    let wrap0 = wrap_rec_b64(LOGIN_A, &r0_text);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/recover/begin") => {
                Answer::json(200, &begin_json(&account, "ticket-r0", &wrap0))
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/recover/finish") => Answer::json(200, "{}").truncate_after(0),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::RecoverBegin {
            login: LOGIN_A.into(),
            recovery_key: Zeroizing::new(r0_text.clone()),
        })
        .expect("the begin answers");
    assert!(
        matches!(out, Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the begin lands"
    );
    let out = lane
        .call(Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::RecoverFinish(SyncRecoverFinish::Unknown)),
        "the dropped finish answers unknown"
    );
    let Reply::Kit(Some(kit)) = lane.call(Req::Kit).expect("the kit answers") else {
        panic!("the kit answers R1 in this session");
    };
    assert_ne!(kit.key, r0_text, "R1, not R0");
    assert!(
        rig.secrets
            .get(&recovery_unconfirmed_user(&id('q')))
            .unwrap()
            .is_some(),
        "the unconfirmed marker stands"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_unclear_finish_withholds_its_kit_after_a_fresh_sign_in() {
    use std::collections::HashMap;
    let account = id('q');
    let device = id('d');
    let fresh = token('b');
    let wrap_old = wrap_pw_b64(LOGIN_A, PASSWORD, &SALT);
    let live: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(HashMap::new()));
    let rig = lane_rig({
        let live = Arc::clone(&live);
        let account = account.clone();
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &fresh, &wrap_old))
            }
            ("POST", "/v1/auth/recover/begin") => {
                let body: serde_json::Value = serde_json::from_slice(&seen.body).unwrap();
                let auth = body["recoveryAuth"].as_str().unwrap();
                match live.lock().unwrap().get(auth) {
                    Some(wrap) => Answer::json(200, &begin_json(&account, "ticket-live", wrap)),
                    None => Answer::json(401, r#"{"error":"bad_credentials"}"#),
                }
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/recover/finish") => Answer::json(200, "{}").truncate_after(0),
            ("POST", "/v1/auth/recovery") => Answer::status(204),
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    });
    let (handle, lane) = rig.start();
    let r0 = new_recovery().expect("os randomness");
    let r0_text = encode_recovery(&r0).as_str().to_owned();
    live.lock()
        .unwrap()
        .insert(recovery_auth_b64(&r0_text), wrap_rec_b64(LOGIN_A, &r0_text));
    let out = lane
        .call(Req::RecoverBegin {
            login: LOGIN_A.into(),
            recovery_key: Zeroizing::new(r0_text.clone()),
        })
        .expect("the begin answers");
    assert!(
        matches!(out, Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the begin lands"
    );
    let out = lane
        .call(Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::RecoverFinish(SyncRecoverFinish::Unknown)),
        "the dropped finish answers unknown"
    );
    let out = lane.call(Req::Kit).expect("the kit answers");
    assert!(
        matches!(out, Reply::Kit(None)),
        "signed out, no account names the kit"
    );
    assert!(
        rig.secrets
            .get(&recovery_pending_user(&id('q')))
            .unwrap()
            .is_some(),
        "R1 waits on disk with its marker"
    );
    assert!(
        rig.secrets
            .get(&recovery_unconfirmed_user(&id('q')))
            .unwrap()
            .is_some(),
        "the marker stands"
    );
    rig.clock.advance(60_000);
    let out = lane
        .call(Req::Signin {
            login: LOGIN_A.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::SignedIn { .. })),
        "the old password signs in"
    );
    let out = lane.call(Req::Kit).expect("the kit answers");
    assert!(matches!(out, Reply::Kit(None)), "no dead kit is offered");
    assert!(
        rig.secrets
            .get(&recovery_unconfirmed_user(&id('q')))
            .unwrap()
            .is_none(),
        "the marker went with the adopt"
    );
    let out = lane.call(Req::Signout).expect("the sign-out answers");
    assert!(
        matches!(out, Reply::Signout(SyncSignout::SignedOut { .. })),
        "the sign-out is allowed"
    );
    let out = lane
        .call(Req::Signin {
            login: LOGIN_A.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::SignedIn { .. })),
        "the sign-in lands again"
    );
    let out = lane
        .call(Req::RecoveryRotate {
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the rotate answers");
    assert!(
        matches!(out, Reply::RecoveryRotate(SyncRotate::Rotated)),
        "the rotate lands"
    );
    let Reply::Kit(Some(kit)) = lane.call(Req::Kit).expect("the kit answers") else {
        panic!("the new kit waits");
    };
    live.lock()
        .unwrap()
        .insert(recovery_auth_b64(&kit.key), wrap_rec_b64(LOGIN_A, &kit.key));
    let out = lane
        .call(Req::RecoverBegin {
            login: LOGIN_A.into(),
            recovery_key: Zeroizing::new(kit.key),
        })
        .expect("the begin answers");
    assert!(
        matches!(out, Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the new kit begins"
    );
    assert_eq!(handle.current_account(), Some(id('q')));
    rig.rig.host.slot.shutdown();
}

#[test]
fn pointer_precedes_reply() {
    let account = id('f');
    let device = id('d');
    let fresh = token('b');
    let wrap = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &fresh, &wrap))
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::SignedIn { .. })),
        "B signs in"
    );
    assert_eq!(
        store::read_current(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths).unwrap(),
        Some(id('f')),
        "the pointer names the new account before the reply lands"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
#[ignore = "timing: quit during the KDF ends the lane with no request after"]
fn a_quit_during_the_kdf_ends_the_lane() {
    let account = id('f');
    let device = id('d');
    let fresh = token('b');
    let wrap = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &fresh, &wrap))
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (_handle, lane) = rig.start();
    let answering = std::thread::spawn({
        let lane = Arc::clone(&lane);
        move || {
            lane.call(Req::Signin {
                login: LOGIN_B.into(),
                password: Zeroizing::new(PASSWORD.into()),
            })
        }
    });
    assert!(
        w::wait_for(Duration::from_secs(20), || {
            rig.stub.seen().iter().any(|s| s.path == "/v1/auth/params")
        }),
        "the params went out, so the KDF is running"
    );
    rig.rig.host.slot.shutdown();
    let answered = answering.join().expect("the caller joins");
    assert!(
        matches!(answered, Err(e) if e.kind == ErrorKind::Busy),
        "the command answered closing"
    );
    assert!(
        rig.stub.seen().iter().all(|s| s.path != "/v1/auth/sign-in"),
        "no sign-in request followed the quit"
    );
}

#[test]
fn a_rotate_waits_for_the_pending_kit() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    rig.secrets
        .set(&recovery_pending_user(w::ACCOUNT), "kit-text-test-only")
        .unwrap();
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::RecoveryRotate {
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the rotate answers");
    assert!(
        matches!(out, Reply::RecoveryRotate(SyncRotate::KitPending)),
        "the rotate waits for the kit"
    );
    assert!(rig.stub.seen().is_empty(), "no request went out");
    let out = lane.call(Req::Kit).expect("the kit answers");
    let Reply::Kit(Some(kit)) = out else {
        panic!("the old kit waits");
    };
    assert_eq!(kit.key, "kit-text-test-only");
    rig.rig.host.slot.shutdown();
}

#[test]
fn account_delete_through_the_lane_wipes_the_account_and_no_book() {
    let account = id('q');
    let device = id('d');
    let fresh = token('b');
    let wrap = wrap_pw_b64(LOGIN_A, PASSWORD, &SALT);
    let held = held_json_for(&id('q'));
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/account/delete") => Answer::status(202),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &fresh, &wrap))
            }
            ("GET", "/v1/account") => Answer::json(200, &held),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.rig.host.set_door_base(rig.stub.base());
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    rig.secrets
        .set(&recovery_pending_user(&id('q')), "kit-text-test-only")
        .unwrap();
    rig.secrets
        .set(&recovery_unconfirmed_user(&id('q')), "unconfirmed")
        .unwrap();
    let pins = kalem_sync_engine::hosted::auth::pin_accepted(
        &kalem_sync_engine::hosted::auth::Pins::empty(),
        LOGIN_A,
        &KDF_FLOOR,
    )
    .expect("a pin");
    store::write_pins(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths, &pins).unwrap();
    let (handle, lane) = rig.start();
    let (_tmp, root, mut project, scene) = w::book("Kitab");
    let key = store::root_key(&root);
    store::bind(
        rig.rig.host.store_fs.as_ref(),
        &rig.rig.host.paths,
        &id('q'),
        &key,
        store::Binding {
            rpid: w::RPID.to_owned(),
            project_id: "proj-kitab".into(),
            off: false,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
    store::write_notices(
        rig.rig.host.store_fs.as_ref(),
        &rig.rig.host.paths,
        &id('q'),
        &store::NoticesState {
            etag: None,
            rev: "2027-01-05.1".into(),
            dismissed: Vec::new(),
            file: serde_json::json!({"v": 1, "rev": "2027-01-05.1", "notices": []}),
        },
    )
    .unwrap();
    w::sign_in(&handle, &id('q'));
    handle.send(Msg::Open {
        shared: project.shared(),
        account: id('q'),
        rpid: w::RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .book
            .as_ref()
            .is_some_and(|b| b.keys == SyncKeys::Ok && b.last_settled.is_some())),
        "the book's first round settles"
    );
    let body = "Gerimis turun.\n";
    w::write_scene(&mut project, &scene, body);
    rig.rig
        .host
        .slot
        .govs()
        .get_or(&id('q'), || SharedGovernor::with_policy(Policy::Hosted))
        .lock()
        .set_stop(StopKind::Held);
    let before = tree_snapshot(&root);
    let out = lane
        .call(Req::AccountDelete {
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the delete answers");
    assert!(
        matches!(out, Reply::AccountDelete(SyncAccountDelete::Deleted)),
        "the account deletes"
    );
    assert!(
        rig.rig.host.slot.govs().get(&id('q')).is_none(),
        "the delete removed the governor before any re-sign-in"
    );
    assert_eq!(
        handle.current_account(),
        None,
        "nothing is current before the idle"
    );
    assert!(rig.rig.host.wait_snapshot(|s| s.book.is_none()));
    std::thread::sleep(Duration::from_millis(200));
    let dir = rig.rig.host.paths.account(&id('q')).unwrap();
    assert!(!dir.exists(), "the account folder is gone");
    assert!(
        rig.secrets.all().is_empty(),
        "the keychain items, kit, and marker are gone"
    );
    assert!(
        store::read_pins(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths)
            .map(|pins| kalem_sync_engine::hosted::auth::pinned(&pins, LOGIN_A).is_none())
            .unwrap_or(false),
        "the pin is gone"
    );
    assert_eq!(
        store::read_current(rig.rig.host.store_fs.as_ref(), &rig.rig.host.paths).unwrap(),
        None,
        "the pointer is gone"
    );
    assert_eq!(
        handle.current_account(),
        None,
        "nothing is current after the idle"
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(!dir.exists(), "no device or state file reappears");
    assert_eq!(
        tree_snapshot(&root),
        before,
        "the book tree is byte-identical"
    );
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    let out = lane
        .call(Req::Signin {
            login: LOGIN_A.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::SignedIn { .. })),
        "the re-seed signs in"
    );
    assert!(
        rig.rig
            .host
            .slot
            .govs()
            .get(&id('q'))
            .is_some_and(|gov| gov.lock().stopped().is_none()),
        "the stop went with the removed governor"
    );
    rig.rig
        .host
        .tokens
        .lock()
        .unwrap()
        .insert(id('q'), token('b'));
    let ops = rig.rig.host.ops();
    handle.send(Msg::Open {
        shared: project.shared(),
        account: id('q'),
        rpid: w::RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        w::wait_for(Duration::from_secs(20), || rig.rig.host.ops() > ops),
        "the new session sends"
    );
    project.close().unwrap();
    rig.rig.host.slot.shutdown();
}

#[test]
fn sign_in_after_a_401_in_one_process_through_the_lane() {
    use std::sync::atomic::AtomicUsize;
    let account = id('q');
    let device = id('d');
    let renewed = token('n');
    let wrap = wrap_pw_b64(LOGIN_A, PASSWORD, &SALT);
    let devices = Arc::new(AtomicUsize::new(0));
    let rig = lane_rig({
        let devices = Arc::clone(&devices);
        let account = account.clone();
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/devices") => {
                if devices.fetch_add(1, Ordering::SeqCst) == 0 {
                    Answer::json(401, r#"{"error":"unauthorized"}"#)
                } else {
                    Answer::json(200, &devices_json(&KEY_BYTES, &account, &id('d'), &id('e')))
                }
            }
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &renewed, &wrap))
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    });
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    let (handle, lane) = rig.start();
    assert!(rig.rig.host.wait_snapshot(|s| s.run == SyncRun::Running));
    std::thread::sleep(Duration::from_millis(500));
    let err = lane.call(Req::Devices).err().expect("the stop errors");
    assert_eq!(err.kind, ErrorKind::Busy);
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.stop == Some(SyncStop::Unauthorized)),
        "the snapshot shows the stop with no book open"
    );
    let at = rig.stub.seen().len();
    let err = lane.call(Req::Devices).err().expect("the stop errors");
    assert_eq!(err.kind, ErrorKind::Busy);
    assert_eq!(
        rig.stub.seen().len(),
        at,
        "the stop refuses without a request"
    );
    let out = lane
        .call(Req::Signin {
            login: LOGIN_A.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::SignedIn { .. })),
        "the lobby sign-in is never refused"
    );
    assert!(
        rig.rig
            .host
            .slot
            .govs()
            .get(&id('q'))
            .is_some_and(|gov| gov.lock().stopped().is_none()),
        "the adopted governor has no stop"
    );
    rig.rig
        .host
        .tokens
        .lock()
        .unwrap()
        .insert(id('q'), token('n'));
    let (_tmp, _root, project, _id) = w::book("Kitab");
    handle.send(Msg::Open {
        shared: project.shared(),
        account: id('q'),
        rpid: id('h'),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        w::wait_for(Duration::from_secs(20), || {
            rig.rig
                .host
                .seen
                .lock()
                .unwrap()
                .ops
                .iter()
                .any(|op| op.token == token('n'))
        }),
        "the worker's next op carries the new token"
    );
    let out = lane.call(Req::Devices).expect("devices answers");
    assert!(matches!(out, Reply::Devices(_)), "sync_devices sends now");
    project.close().unwrap();
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_broken_store_refuses_adopts_before_any_request() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("POST", "/v1/challenge") => Answer::json(201, &challenge_json(&id('c'))),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::new(FailRead));
    let (_handle, lane) = rig.start();
    lane.call(Req::SignupStart).expect("the start answers");
    let at = rig.stub.seen().len();
    let out = lane
        .call(Req::SignupFinish {
            login: SyncLogin {
                kind: SyncLoginKind::Username,
                value: LOGIN_B.into(),
            },
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::SignupFinish(SyncSignup::KeysUnavailable)),
        "sign-up refuses"
    );
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KeysUnavailable)),
        "sign-in refuses"
    );
    let out = lane
        .call(Req::SigninReplace { id: id('v') })
        .expect("the replace answers");
    assert!(
        matches!(out, Reply::SigninReplace(SyncSignin::KeysUnavailable)),
        "replace refuses"
    );
    let out = lane
        .call(Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(
            out,
            Reply::RecoverFinish(SyncRecoverFinish::KeysUnavailable)
        ),
        "finish refuses"
    );
    assert_eq!(
        rig.stub.seen().len(),
        at,
        "no flow sent anything after the challenge"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn kit_done_keeps_today_as_the_saved_day() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let (handle, lane) = rig.start();
    w::sign_in(&handle, w::ACCOUNT);
    lane.call(Req::KitDone).expect("kit_done answers");
    assert_eq!(
        rig.secrets
            .get(&crate::sync::keys::kit_saved_day_user(w::ACCOUNT))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some("2027-01-15"),
        "the lane clock's day keeps"
    );
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.account.as_ref().is_some_and(|a| {
                !a.kit_pending && a.kit_saved_day.as_deref() == Some("2027-01-15")
            })),
        "the snapshot shows the saved day"
    );
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

#[test]
fn rotate_clears_the_saved_day_and_refusal_keeps_it() {
    use std::sync::atomic::AtomicUsize;
    let calls = Arc::new(AtomicUsize::new(0));
    let rig = lane_rig({
        let calls = Arc::clone(&calls);
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/recovery") => {
                if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Answer::status(204);
                }
                Answer::json(401, r#"{"error":"bad_credentials"}"#)
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    });
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let (_handle, lane) = rig.start();
    lane.call(Req::KitDone).expect("kit_done answers");
    let day = || {
        rig.secrets
            .get(&crate::sync::keys::kit_saved_day_user(w::ACCOUNT))
            .unwrap()
            .map(|day| (*day).clone())
    };
    assert_eq!(day().as_deref(), Some("2027-01-15"), "the day keeps first");
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| a.kit_saved_day.as_deref() == Some("2027-01-15"))),
        "the snapshot shows it first"
    );
    let out = lane
        .call(Req::RecoveryRotate {
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the rotate answers");
    assert!(
        matches!(out, Reply::RecoveryRotate(SyncRotate::Rotated)),
        "the remake lands"
    );
    assert_eq!(day(), None, "the remake clears the day");
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| a.kit_saved_day.is_none())),
        "the snapshot clears it too"
    );
    lane.call(Req::KitDone).expect("kit_done answers");
    assert_eq!(day().as_deref(), Some("2027-01-15"), "the confirm keeps it");
    let out = lane
        .call(Req::RecoveryRotate {
            password: Zeroizing::new("salah-sandi-pasti-99".into()),
        })
        .expect("the rotate answers");
    assert!(
        matches!(out, Reply::RecoveryRotate(SyncRotate::BadCredentials)),
        "the wrong password refuses"
    );
    assert_eq!(
        day().as_deref(),
        Some("2027-01-15"),
        "the refusal keeps the live kit's day"
    );
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| a.kit_saved_day.as_deref() == Some("2027-01-15"))),
        "the snapshot keeps it too"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_finished_recovery_clears_the_saved_day() {
    let r0 = new_recovery().expect("os randomness");
    let r0_text = encode_recovery(&r0).as_str().to_owned();
    let wrap0 = wrap_rec_b64(LOGIN_A, &r0_text);
    let account = id('q');
    let device = id('d');
    let fresh = token('b');
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/recover/begin") => {
                Answer::json(200, &begin_json(&account, "ticket-r0", &wrap0))
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/recover/finish") => {
                Answer::json(200, &finish_json(&device, &fresh, &account))
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    let (_handle, lane) = rig.start();
    lane.call(Req::KitDone).expect("kit_done answers");
    let day = || {
        rig.secrets
            .get(&crate::sync::keys::kit_saved_day_user(&id('q')))
            .unwrap()
            .map(|day| (*day).clone())
    };
    assert_eq!(day().as_deref(), Some("2027-01-15"), "the day keeps first");
    for (form, separator) in [
        ("dashed", "-"),
        ("spaced", " "),
        ("plain", ""),
        ("newline-separated", "\n"),
        ("CRLF-separated", "\r\n"),
    ] {
        let out = lane
            .call(Req::RecoverBegin {
                login: LOGIN_A.into(),
                recovery_key: Zeroizing::new(r0_text.replace('-', separator)),
            })
            .expect("the begin answers");
        assert!(
            matches!(out, Reply::RecoverBegin(SyncRecoverBegin::Begun)),
            "the begin accepts the {form} key"
        );
    }
    let out = lane
        .call(Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(
            out,
            Reply::RecoverFinish(SyncRecoverFinish::Finished { .. })
        ),
        "the finish lands"
    );
    assert_eq!(day(), None, "the adopt clears the day");
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| a.kit_saved_day.is_none() && a.kit_pending)),
        "the snapshot clears it too, with the new kit pending"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn rotate_unknown_clears_the_saved_day_everywhere() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
        ("POST", "/v1/auth/recovery") => Answer::json(200, "{}").truncate_after(0),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let (_handle, lane) = rig.start();
    lane.call(Req::KitDone).expect("kit_done answers");
    let day = || {
        rig.secrets
            .get(&crate::sync::keys::kit_saved_day_user(w::ACCOUNT))
            .unwrap()
            .map(|day| (*day).clone())
    };
    assert_eq!(day().as_deref(), Some("2027-01-15"), "the day keeps first");
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| a.kit_saved_day.as_deref() == Some("2027-01-15"))),
        "the snapshot shows it first"
    );
    let out = lane
        .call(Req::RecoveryRotate {
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the rotate answers");
    assert!(
        matches!(out, Reply::RecoveryRotate(SyncRotate::Unknown)),
        "the cut-off reply answers unknown"
    );
    assert_eq!(day(), None, "the keychain drops the day");
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| { a.kit_saved_day.is_none() && a.kit_pending })),
        "the snapshot drops the day with the kit still pending"
    );
    rig.rig.host.slot.shutdown();
}

struct FailReadsAfterSets {
    inner: Arc<MemorySecrets>,
    fail_after: usize,
    sets: Mutex<usize>,
}

impl SecretStore for FailReadsAfterSets {
    fn service(&self) -> &str {
        self.inner.service()
    }

    fn get(&self, user: &str) -> crate::core::Result<Option<Zeroizing<String>>> {
        if *self.sets.lock().unwrap() >= self.fail_after {
            return Err(crate::core::Error::Io {
                path: "keychain".into(),
                source: std::io::Error::other("the test fails the read"),
            });
        }
        self.inner.get(user)
    }

    fn set(&self, user: &str, secret: &str) -> crate::core::Result<()> {
        *self.sets.lock().unwrap() += 1;
        self.inner.set(user, secret)
    }

    fn delete(&self, user: &str) -> crate::core::Result<()> {
        self.inner.delete(user)
    }
}

#[test]
fn rotate_unknown_shows_the_pending_kit_when_the_reread_fails() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
        ("POST", "/v1/auth/recovery") => Answer::json(200, "{}").truncate_after(0),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::new(FailReadsAfterSets {
        inner: Arc::clone(&rig.secrets),
        fail_after: 1,
        sets: Mutex::new(0),
    }));
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::RecoveryRotate {
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the rotate answers");
    assert!(
        matches!(out, Reply::RecoveryRotate(SyncRotate::Unknown)),
        "the cut-off reply answers unknown"
    );
    assert!(
        rig.secrets
            .get(&recovery_pending_user(w::ACCOUNT))
            .unwrap()
            .is_some(),
        "the pre-written kit stands"
    );
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.account.as_ref().is_some_and(|a| a.kit_pending)),
        "the gate stands without the re-read"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn finish_unknown_clears_the_saved_day_everywhere() {
    let r0 = new_recovery().expect("os randomness");
    let r0_text = encode_recovery(&r0).as_str().to_owned();
    let wrap0 = wrap_rec_b64(LOGIN_A, &r0_text);
    let account = id('q');
    let device = id('d');
    let fresh = token('b');
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/recover/begin") => {
                Answer::json(200, &begin_json(&account, "ticket-r0", &wrap0))
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/recover/finish") => {
                Answer::json(200, &finish_json(&device, &fresh, &account)).truncate_after(0)
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    let (_handle, lane) = rig.start();
    lane.call(Req::KitDone).expect("kit_done answers");
    let day = || {
        rig.secrets
            .get(&crate::sync::keys::kit_saved_day_user(&id('q')))
            .unwrap()
            .map(|day| (*day).clone())
    };
    assert_eq!(day().as_deref(), Some("2027-01-15"), "the day keeps first");
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| a.kit_saved_day.as_deref() == Some("2027-01-15"))),
        "the snapshot shows it first"
    );
    let out = lane
        .call(Req::RecoverBegin {
            login: LOGIN_A.into(),
            recovery_key: Zeroizing::new(r0_text),
        })
        .expect("the begin answers");
    assert!(
        matches!(out, Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the begin lands"
    );
    let out = lane
        .call(Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::RecoverFinish(SyncRecoverFinish::Unknown)),
        "the cut-off reply answers unknown"
    );
    assert_eq!(day(), None, "the keychain drops the day");
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| { a.kit_saved_day.is_none() && !a.kit_pending })),
        "the snapshot drops the day with no gate"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn kit_done_keeps_the_pending_kit_when_the_day_write_fails() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    rig.secrets
        .set(&recovery_pending_user(w::ACCOUNT), "kit-pending-text")
        .unwrap();
    let failing = Arc::new(FailSets::failing(&rig.secrets, 1));
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::clone(&failing) as Arc<dyn SecretStore>);
    let (_handle, lane) = rig.start();
    let err = lane.call(Req::KitDone).err().expect("kit_done errors");
    assert_eq!(err.kind, ErrorKind::Io);
    let Reply::Kit(kit) = lane.call(Req::Kit).expect("the kit answers") else {
        panic!("the kit answers");
    };
    assert!(kit.is_some(), "the kit stays readable");
    failing.heal();
    lane.call(Req::KitDone).expect("the retry answers");
    let Reply::Kit(kit) = lane.call(Req::Kit).expect("the kit answers") else {
        panic!("the kit answers");
    };
    assert!(kit.is_none(), "the retry clears the gate");
    assert_eq!(
        rig.secrets
            .get(&crate::sync::keys::kit_saved_day_user(w::ACCOUNT))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some("2027-01-15"),
        "the retry keeps the day"
    );
    rig.rig.host.slot.shutdown();
}

struct FailMarkerDeleteOnce {
    inner: Arc<MemorySecrets>,
    failed: AtomicBool,
}

impl SecretStore for FailMarkerDeleteOnce {
    fn service(&self) -> &str {
        self.inner.service()
    }

    fn get(&self, user: &str) -> crate::core::Result<Option<Zeroizing<String>>> {
        self.inner.get(user)
    }

    fn set(&self, user: &str, secret: &str) -> crate::core::Result<()> {
        self.inner.set(user, secret)
    }

    fn delete(&self, user: &str) -> crate::core::Result<()> {
        if user.ends_with("recovery-pending-unconfirmed")
            && !self.failed.swap(true, Ordering::SeqCst)
        {
            return Err(crate::core::Error::Io {
                path: "keychain".into(),
                source: std::io::Error::other("the test fails the delete"),
            });
        }
        self.inner.delete(user)
    }
}

#[test]
fn kit_done_keeps_the_kit_readable_when_the_marker_delete_fails() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    rig.secrets
        .set(&recovery_pending_user(w::ACCOUNT), "kit-pending-text")
        .unwrap();
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::new(FailMarkerDeleteOnce {
        inner: Arc::clone(&rig.secrets),
        failed: AtomicBool::new(false),
    }));
    let (_handle, lane) = rig.start();
    let err = lane.call(Req::KitDone).err().expect("kit_done errors");
    assert_eq!(err.kind, ErrorKind::Io);
    let Reply::Kit(kit) = lane.call(Req::Kit).expect("the kit answers") else {
        panic!("the kit answers");
    };
    assert!(kit.is_some(), "the kit stays readable");
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        rig.rig
            .host
            .snapshot()
            .account
            .as_ref()
            .is_some_and(|a| { a.kit_saved_day.is_none() }),
        "no feed went with the deletes unlanded"
    );
    lane.call(Req::KitDone).expect("the retry answers");
    let Reply::Kit(kit) = lane.call(Req::Kit).expect("the kit answers") else {
        panic!("the kit answers");
    };
    assert!(kit.is_none(), "the retry clears the kit");
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| a.kit_saved_day.as_deref() == Some("2027-01-15"))),
        "the retry feeds the flip"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn discarding_an_orphaned_recovery_drops_the_saved_day() {
    let r0 = new_recovery().expect("os randomness");
    let r0_text = encode_recovery(&r0).as_str().to_owned();
    let wrap0 = wrap_rec_b64(LOGIN_A, &r0_text);
    let account = id('q');
    let device = id('d');
    let fresh = token('b');
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/recover/begin") => {
                Answer::json(200, &begin_json(&account, "ticket-r0", &wrap0))
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/recover/finish") => {
                Answer::json(200, &finish_json(&device, &fresh, &account))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    let failing = Arc::new(FailSets::failing(&rig.secrets, 4));
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::clone(&failing) as Arc<dyn SecretStore>);
    let (_handle, lane) = rig.start();
    lane.call(Req::KitDone).expect("kit_done answers");
    let day = || {
        rig.secrets
            .get(&crate::sync::keys::kit_saved_day_user(&id('q')))
            .unwrap()
            .map(|day| (*day).clone())
    };
    assert_eq!(day().as_deref(), Some("2027-01-15"), "the day keeps first");
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| a.kit_saved_day.as_deref() == Some("2027-01-15"))),
        "the snapshot shows it"
    );
    let out = lane
        .call(Req::RecoverBegin {
            login: LOGIN_A.into(),
            recovery_key: Zeroizing::new(r0_text),
        })
        .expect("the begin answers");
    assert!(
        matches!(out, Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the begin lands"
    );
    let out = lane
        .call(Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::RecoverFinish(SyncRecoverFinish::KeysNotSaved)),
        "the failed adopt holds the keys"
    );
    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Discard,
        })
        .expect("the discard answers");
    assert!(
        matches!(
            out,
            Reply::KeysRetry(SyncKeysRetry::Discarded { orphaned: true })
        ),
        "the orphaned discard lands"
    );
    assert_eq!(day(), None, "the keychain drops the dead day");
    assert!(
        rig.rig.host.wait_snapshot(|s| s
            .account
            .as_ref()
            .is_some_and(|a| a.kit_saved_day.is_none())),
        "the snapshot drops it too"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_refused_lane_probe_clears_keychain_ok() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    let failing = Arc::new(FailSets::failing(&rig.secrets, 1));
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::clone(&failing) as Arc<dyn SecretStore>);
    let (_handle, lane) = rig.start();
    assert!(
        rig.rig.host.snapshot().keychain_ok,
        "a healthy store starts true"
    );
    let out = lane
        .call(Req::Signin {
            login: LOGIN_A.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::KeysUnavailable)),
        "the refused probe answers keys_unavailable"
    );
    assert!(
        rig.rig.host.wait_snapshot(|s| !s.keychain_ok),
        "the worker learns the probe refused"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_sign_in_caches_the_view_s_delete_on() {
    let account = id('f');
    let device = id('d');
    let fresh = token('b');
    let wrap = wrap_pw_b64(LOGIN_B, PASSWORD, &SALT);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/sign-in") => {
                Answer::json(200, &signin_json(&account, &device, &fresh, &wrap))
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::Signin {
            login: LOGIN_B.into(),
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the sign-in answers");
    assert!(
        matches!(out, Reply::Signin(SyncSignin::SignedIn { .. })),
        "the sign-in lands"
    );
    assert_eq!(
        store::delete_on_of(
            rig.rig.host.store_fs.as_ref(),
            &rig.rig.host.paths,
            &id('f')
        ),
        Some(1_794_709_600_000),
        "the adopt caches the view's day"
    );
    rig.rig.host.slot.shutdown();
}

fn paid_json_for(id: &str) -> String {
    format!(
        r#"{{"id":"{id}","loginKind":"username","state":"active","trialUntil":1793500000000,"paidUntil":1802592000000,"codeUntil":null,"deleteOn":1810368000000,"notice":null,"paused":[],"limits":{{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4}},"usage":{{"bytes":1234,"held":1250,"objects":9,"vaults":2,"devices":3,"downloadedToday":10,"downloadBudget":2000000000}}}}"#,
    )
}

#[test]
fn recheck_files_the_fresh_day_past_a_restart() {
    const PAST: u64 = 1_794_709_600_000;
    const FUTURE: u64 = 1_810_368_000_000;
    let account = id('q');
    let fresh = Arc::new(AtomicBool::new(false));
    let mut tuning = w::fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = lane_rig_with_opts(
        w::RigOpts {
            tuning,
            ..w::RigOpts::default()
        },
        {
            let fresh = Arc::clone(&fresh);
            let paid = paid_json_for(&account);
            move |seen| match (seen.method.as_str(), seen.path.as_str()) {
                ("GET", "/v1/account") if fresh.load(Ordering::SeqCst) => Answer::json(200, &paid),
                ("GET", "/v1/account") => Answer::json(200, &account_json()),
                ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
                _ => panic!("unexpected {} {}", seen.method, seen.path),
            }
        },
    );
    rig.rig.host.set_door_base(rig.stub.base());
    rig.seed(&account);
    rig.seed_login(&account, LOGIN_A);
    let (handle, lane) = rig.start();
    lane.call(Req::Account).expect("sync_account answers");
    let file_day = || {
        store::delete_on_of(
            rig.rig.host.store_fs.as_ref(),
            &rig.rig.host.paths,
            &account,
        )
    };
    assert_eq!(file_day(), Some(PAST), "the lane caches the stale day");
    fresh.store(true, Ordering::SeqCst);
    rig.rig
        .host
        .slot
        .govs()
        .get(&account)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::Held);
    handle.refresh();
    assert!(
        w::wait_for(Duration::from_secs(20), || file_day() == Some(FUTURE)),
        "the recheck files the future day through the lane"
    );
    assert_eq!(
        rig.stub
            .seen()
            .iter()
            .filter(|s| s.path == "/v1/account")
            .count(),
        2,
        "the lane's view and the recheck, nothing more"
    );
    rig.rig.host.slot.shutdown();
    let (handle, _lane) = rig.start();
    rig.rig
        .host
        .slot
        .govs()
        .get(&account)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::Unauthorized);
    handle.refresh();
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.stop == Some(SyncStop::Unauthorized) && s.deleted_on.is_none()),
        "no stale deleted after the restart"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_older_lane_note_landing_after_the_recheck_is_ignored() {
    const PAST: u64 = 1_794_709_600_000;
    const FUTURE: u64 = 1_810_368_000_000;
    let account = id('q');
    let fresh = Arc::new(AtomicBool::new(false));
    let mut tuning = w::fast_tuning();
    tuning.recheck = Duration::from_millis(50);
    let rig = lane_rig_with_opts(
        w::RigOpts {
            tuning,
            ..w::RigOpts::default()
        },
        {
            let fresh = Arc::clone(&fresh);
            let paid = paid_json_for(&account);
            move |seen| match (seen.method.as_str(), seen.path.as_str()) {
                ("GET", "/v1/account") if fresh.load(Ordering::SeqCst) => Answer::json(200, &paid),
                ("GET", "/v1/account") => Answer::json(200, &account_json()),
                ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
                _ => panic!("unexpected {} {}", seen.method, seen.path),
            }
        },
    );
    rig.rig.host.set_door_base(rig.stub.base());
    rig.seed(&account);
    rig.seed_login(&account, LOGIN_A);
    let (handle, lane) = rig.start();
    lane.call(Req::Account).expect("sync_account answers");
    let file_day = || {
        store::delete_on_of(
            rig.rig.host.store_fs.as_ref(),
            &rig.rig.host.paths,
            &account,
        )
    };
    assert_eq!(file_day(), Some(PAST), "the lane caches the stale day");
    let (stale_seq, _) = rig
        .rig
        .host
        .slot
        .govs()
        .view(&account)
        .expect("the lane stamped");
    fresh.store(true, Ordering::SeqCst);
    rig.rig
        .host
        .slot
        .govs()
        .get(&account)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::Held);
    handle.refresh();
    assert!(
        w::wait_for(Duration::from_secs(20), || file_day() == Some(FUTURE)),
        "the recheck files the future day through the lane"
    );
    let (fresh_seq, _) = rig
        .rig
        .host
        .slot
        .govs()
        .view(&account)
        .expect("the recheck stamped");
    assert!(
        fresh_seq > stale_seq,
        "the recheck has a newer ingress receipt"
    );
    handle.send(Msg::DeleteOn {
        account: account.clone(),
        session: rig.rig.host.slot.govs().get(&account).unwrap().session(),
        delete_on: Some(PAST),
        seq: stale_seq,
    });
    handle.refresh();
    std::thread::sleep(Duration::from_millis(300));
    rig.rig
        .host
        .slot
        .govs()
        .get(&account)
        .expect("the account's governor")
        .lock()
        .set_stop(StopKind::Unauthorized);
    handle.refresh();
    assert!(
        rig.rig
            .host
            .wait_snapshot(|s| s.stop == Some(SyncStop::Unauthorized) && s.deleted_on.is_none()),
        "the newer day stands past the late note"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_older_worker_note_landing_after_a_lane_view_is_ignored() {
    const FUTURE: u64 = 1_810_368_000_000;
    let account = id('q');
    let paid = paid_json_for(&account);
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/account") => Answer::json(200, &paid),
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(&account);
    rig.seed_login(&account, LOGIN_A);
    let (_handle, lane) = rig.start();
    let old = kalem_sync_engine::hosted::account::account_from_text(&account_json())
        .expect("the trial parses");
    let stale_seq = rig.rig.host.slot.govs().seed_view(&account, &old);
    lane.call(Req::Account).expect("sync_account answers");
    let file_day = || {
        store::delete_on_of(
            rig.rig.host.store_fs.as_ref(),
            &rig.rig.host.paths,
            &account,
        )
    };
    assert_eq!(file_day(), Some(FUTURE), "the lane files the fresh day");
    let out = lane
        .call(Req::NoteDeleteOn {
            account: account.clone(),
            session: rig.rig.host.slot.govs().get(&account).unwrap().session(),
            seq: stale_seq,
        })
        .expect("the note answers");
    assert!(matches!(out, Reply::Noted), "the note lands");
    assert_eq!(
        file_day(),
        Some(FUTURE),
        "the stale note leaves the newer day"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn passphrase_answers_five_words_with_no_request() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    let (_handle, lane) = rig.start();
    let Reply::Passphrase(first) = lane.call(Req::Passphrase).expect("answers") else {
        panic!("the passphrase answers");
    };
    assert_eq!(first.words.len(), 5);
    let Reply::Passphrase(second) = lane.call(Req::Passphrase).expect("answers") else {
        panic!("the passphrase answers");
    };
    assert_ne!(first.words, second.words, "two draws differ");
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

#[test]
fn signup_refuses_a_blank_or_weak_password_with_no_request() {
    let challenge = id('c');
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => Answer::json(201, &challenge_json(&challenge)),
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/sign-up") => Answer::json(403, r#"{"error":"closing"}"#),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (_handle, lane) = rig.start();
    lane.call(Req::SignupStart).expect("the start answers");
    let at = rig.stub.seen().len();
    for password in ["", "   ", LOGIN_B] {
        let out = lane
            .call(Req::SignupFinish {
                login: SyncLogin {
                    kind: SyncLoginKind::Username,
                    value: LOGIN_B.into(),
                },
                password: Zeroizing::new(password.into()),
            })
            .expect("the finish answers");
        assert!(
            matches!(out, Reply::SignupFinish(SyncSignup::TooWeak)),
            "{password:?} answers too_weak"
        );
    }
    assert_eq!(rig.stub.seen().len(), at, "no request went out");
    let out = lane
        .call(Req::SignupFinish {
            login: SyncLogin {
                kind: SyncLoginKind::Username,
                value: LOGIN_B.into(),
            },
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::SignupFinish(SyncSignup::Closing)),
        "a strong password still passes"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn recover_finish_refuses_a_blank_or_weak_password_with_no_request() {
    let r0 = new_recovery().expect("os randomness");
    let r0_text = encode_recovery(&r0).as_str().to_owned();
    let wrap0 = wrap_rec_b64(LOGIN_A, &r0_text);
    let account = id('q');
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/recover/begin") => {
                Answer::json(200, &begin_json(&account, "ticket-r0", &wrap0))
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/recover/finish") => Answer::json(401, r#"{"error":"ticket"}"#),
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::RecoverBegin {
            login: LOGIN_A.into(),
            recovery_key: Zeroizing::new(r0_text),
        })
        .expect("the begin answers");
    assert!(
        matches!(out, Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the begin lands"
    );
    let at = rig.stub.seen().len();
    for password in ["", "   ", LOGIN_A] {
        let out = lane
            .call(Req::RecoverFinish {
                new_password: Zeroizing::new(password.into()),
            })
            .expect("the finish answers");
        assert!(
            matches!(out, Reply::RecoverFinish(SyncRecoverFinish::TooWeak)),
            "{password:?} answers too_weak"
        );
    }
    assert_eq!(rig.stub.seen().len(), at, "no request went out");
    let out = lane
        .call(Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::RecoverFinish(SyncRecoverFinish::Ticket)),
        "a strong password still passes"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn password_change_refuses_a_blank_or_weak_password_with_no_request() {
    let rig = lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/password") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    rig.seed(&id('q'));
    rig.seed_login(&id('q'), LOGIN_A);
    let (handle, lane) = rig.start();
    w::sign_in(&handle, &id('q'));
    let at = rig.stub.seen().len();
    for password in ["", "   ", LOGIN_A] {
        let out = lane
            .call(Req::PasswordChange {
                current_password: Zeroizing::new(PASSWORD.into()),
                new_password: Zeroizing::new(password.into()),
                sign_out_others: false,
            })
            .expect("the change answers");
        assert!(
            matches!(out, Reply::PasswordChange(SyncPassword::TooWeak)),
            "{password:?} answers too_weak"
        );
    }
    assert_eq!(rig.stub.seen().len(), at, "no request went out");
    let out = lane
        .call(Req::PasswordChange {
            current_password: Zeroizing::new(PASSWORD.into()),
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
            sign_out_others: false,
        })
        .expect("the change answers");
    assert!(
        matches!(out, Reply::PasswordChange(SyncPassword::Changed)),
        "a strong password still passes"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn kit_save_writes_the_paper_and_refuses_what_is_not_a_file() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    rig.secrets
        .set(
            &recovery_pending_user(w::ACCOUNT),
            "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG",
        )
        .unwrap();
    let (_handle, lane) = rig.start();
    let save = |path: &str| lane.call(Req::KitSave { path: path.into() });
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("kit.txt");
    let path = file.to_string_lossy().into_owned();
    assert!(
        matches!(save(&path), Ok(Reply::KitSave)),
        "the kit saves to the chosen file"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "Your recovery kit\nLogin: layang-layang\nRecovery key: AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG\n",
        "the file holds the paper's text"
    );
    let Reply::Kit(kit) = lane.call(Req::Kit).expect("the kit answers") else {
        panic!("the kit answers");
    };
    assert!(kit.is_some(), "the kit still waits after a save");
    assert!(
        matches!(save("kit.txt"), Err(e) if e.kind == ErrorKind::Invalid),
        "a relative path refuses"
    );
    assert!(
        matches!(save(dir.path().to_string_lossy().as_ref()), Err(e) if e.kind == ErrorKind::Invalid),
        "a folder refuses"
    );
    let missing = dir.path().join("gone").join("kit.txt");
    assert!(
        matches!(save(missing.to_string_lossy().as_ref()), Err(e) if e.kind == ErrorKind::Io),
        "an unwritable path fails"
    );
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

#[test]
fn kit_save_with_no_kit_waiting_is_invalid() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    let (_handle, lane) = rig.start();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("kit.txt");
    assert!(
        matches!(
            lane.call(Req::KitSave {
                path: file.to_string_lossy().into_owned(),
            }),
            Err(e) if e.kind == ErrorKind::Invalid
        ),
        "no kit refuses"
    );
    assert!(!file.exists(), "nothing was written");
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

#[cfg(unix)]
#[test]
fn kit_save_writes_mode_0600_and_tightens_an_overwrite() {
    use std::os::unix::fs::PermissionsExt;
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    rig.secrets
        .set(
            &recovery_pending_user(w::ACCOUNT),
            "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG",
        )
        .unwrap();
    let (_handle, lane) = rig.start();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("kit.txt");
    let path = file.to_string_lossy().into_owned();
    assert!(
        matches!(
            lane.call(Req::KitSave { path: path.clone() }),
            Ok(Reply::KitSave)
        ),
        "the kit saves"
    );
    let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "the kit file is owner-only");
    std::fs::write(&file, "old kit with a much longer tail than the paper\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(
        matches!(lane.call(Req::KitSave { path }), Ok(Reply::KitSave)),
        "the kit saves over an old file"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "Your recovery kit\nLogin: layang-layang\nRecovery key: AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG\n",
        "an overwritten kit file holds the paper's text only"
    );
    let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "an overwritten kit file is tightened");
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

#[cfg(unix)]
#[test]
fn kit_save_refuses_a_fifo_without_hanging() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    rig.secrets
        .set(
            &recovery_pending_user(w::ACCOUNT),
            "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG",
        )
        .unwrap();
    let (_handle, lane) = rig.start();
    let dir = tempfile::tempdir().unwrap();
    let mkfifo = |at: &std::path::Path| {
        let made = std::process::Command::new("mkfifo")
            .arg(at)
            .status()
            .unwrap();
        assert!(made.success(), "mkfifo");
    };
    let fifo = dir.path().join("pipe.txt");
    mkfifo(&fifo);
    assert!(
        matches!(
            lane.call(Req::KitSave {
                path: fifo.to_string_lossy().into_owned(),
            }),
            Err(e) if e.kind == ErrorKind::Invalid
        ),
        "a FIFO target is invalid"
    );
    let file = dir.path().join("kit.txt");
    std::fs::write(&file, "old kit").unwrap();
    let tmp = dir.path().join("kit.txt.kalem-tmp");
    mkfifo(&tmp);
    assert!(
        matches!(
            lane.call(Req::KitSave {
                path: file.to_string_lossy().into_owned(),
            }),
            Err(e) if e.kind == ErrorKind::Io
        ),
        "a FIFO tmp is io"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "old kit",
        "the old file stands"
    );
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

#[cfg(unix)]
#[test]
fn kit_save_refuses_a_symlink_target_without_following_it() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    rig.secrets
        .set(
            &recovery_pending_user(w::ACCOUNT),
            "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG",
        )
        .unwrap();
    let (_handle, lane) = rig.start();
    let dir = tempfile::tempdir().unwrap();
    let behind = dir.path().join("behind.txt");
    std::fs::write(&behind, "behind the link").unwrap();
    let link = dir.path().join("kit.txt");
    std::os::unix::fs::symlink(&behind, &link).unwrap();
    assert!(
        matches!(
            lane.call(Req::KitSave {
                path: link.to_string_lossy().into_owned(),
            }),
            Err(e) if e.kind == ErrorKind::Invalid
        ),
        "a symlink target is invalid"
    );
    assert_eq!(
        std::fs::read_to_string(&behind).unwrap(),
        "behind the link",
        "the link's destination stands untouched"
    );
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

#[test]
fn kit_save_recovers_a_stale_regular_tmp() {
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    rig.secrets
        .set(
            &recovery_pending_user(w::ACCOUNT),
            "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG",
        )
        .unwrap();
    let (_handle, lane) = rig.start();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("kit.txt");
    let tmp = dir.path().join("kit.txt.kalem-tmp");
    std::fs::write(&tmp, "stale bytes").unwrap();
    assert!(
        matches!(
            lane.call(Req::KitSave {
                path: file.to_string_lossy().into_owned(),
            }),
            Ok(Reply::KitSave)
        ),
        "the save lands over a stale tmp"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "Your recovery kit\nLogin: layang-layang\nRecovery key: AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG\n",
        "the file holds the paper's text"
    );
    assert!(!tmp.exists(), "no tmp is left behind");
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

#[cfg(unix)]
#[test]
fn kit_save_leaves_the_old_file_on_a_failed_write() {
    use std::os::unix::fs::PermissionsExt;
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    rig.secrets
        .set(
            &recovery_pending_user(w::ACCOUNT),
            "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG",
        )
        .unwrap();
    let (_handle, lane) = rig.start();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("kit.txt");
    std::fs::write(&file, "old kit").unwrap();
    let mode = std::fs::metadata(dir.path()).unwrap().permissions().mode();
    let mut locked = std::fs::metadata(dir.path()).unwrap().permissions();
    locked.set_readonly(true);
    std::fs::set_permissions(dir.path(), locked).unwrap();
    let out = lane.call(Req::KitSave {
        path: file.to_string_lossy().into_owned(),
    });
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(mode)).unwrap();
    assert!(
        matches!(out, Err(e) if e.kind == ErrorKind::Io),
        "an unwritable folder is io"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "old kit",
        "the old file stands"
    );
    assert!(
        !dir.path().join("kit.txt.kalem-tmp").exists(),
        "no tmp is left behind"
    );
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

#[cfg(unix)]
#[test]
fn kit_save_maps_an_unreadable_target_to_io() {
    use std::os::unix::fs::PermissionsExt;
    let rig = lane_rig(|_| panic!("nothing is sent"));
    rig.seed(w::ACCOUNT);
    rig.seed_login(w::ACCOUNT, LOGIN_A);
    rig.secrets
        .set(
            &recovery_pending_user(w::ACCOUNT),
            "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG",
        )
        .unwrap();
    let (_handle, lane) = rig.start();
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let out = lane.call(Req::KitSave {
        path: locked.join("kit.txt").to_string_lossy().into_owned(),
    });
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        matches!(out, Err(e) if e.kind == ErrorKind::Io),
        "an unreadable target is io"
    );
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

fn held_same_account_recovery() -> (LaneRig, Arc<Lane>, Arc<FailSets>, String) {
    let r0 = new_recovery().expect("os randomness");
    let r0_text = encode_recovery(&r0).as_str().to_owned();
    let wrap0 = wrap_rec_b64(LOGIN_A, &r0_text);
    let device = id('d');
    let fresh = token('b');
    let current = id('q');
    let rig = lane_rig({
        let current = current.clone();
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/auth/recover/begin") => {
                Answer::json(200, &begin_json(&current, "ticket-r0", &wrap0))
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/recover/finish") => {
                Answer::json(200, &finish_json(&device, &fresh, &current))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    });
    rig.seed(&current);
    rig.seed_login(&current, LOGIN_A);
    let failing = Arc::new(FailSets::failing(&rig.secrets, 3));
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::clone(&failing) as Arc<dyn SecretStore>);
    let (_handle, lane) = rig.start();
    let out = lane
        .call(Req::RecoverBegin {
            login: LOGIN_A.into(),
            recovery_key: Zeroizing::new(r0_text),
        })
        .expect("the begin answers");
    assert!(
        matches!(out, Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the begin lands"
    );
    let out = lane
        .call(Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::RecoverFinish(SyncRecoverFinish::KeysNotSaved)),
        "the finish holds"
    );
    (rig, lane, failing, current)
}

#[test]
fn same_account_recovery_retries_with_the_kit_it_minted() {
    let (rig, lane, failing, current) = held_same_account_recovery();
    let pending = recovery_pending_user(&current);
    let kit = rig
        .secrets
        .get(&pending)
        .unwrap()
        .expect("the recovery minted a kit");
    failing.heal();

    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Retry,
        })
        .expect("the retry answers");
    assert!(
        matches!(out, Reply::KeysRetry(SyncKeysRetry::Retried { .. })),
        "the original pending kit belongs to this recovery"
    );
    assert!(
        rig.secrets
            .get(&pending)
            .unwrap()
            .as_deref()
            .map(String::as_str)
            == Some(kit.as_str())
    );
    assert!(
        rig.secrets
            .get(&token_user(&current))
            .unwrap()
            .as_deref()
            .map(String::as_str)
            == Some(token('b').as_str())
    );
    assert_eq!(
        rig.stub
            .seen()
            .iter()
            .filter(|s| s.path == "/v1/auth/recover/finish")
            .count(),
        1,
        "retry saves the held credentials without another recovery"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn kit_save_is_invalid_while_keys_are_held() {
    let (rig, lane, failing, current) = held_same_account_recovery();
    rig.secrets
        .set(
            &recovery_pending_user(&current),
            "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG",
        )
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("kit.txt");
    let path = file.to_string_lossy().into_owned();
    assert!(
        matches!(
            lane.call(Req::KitSave { path: path.clone() }),
            Err(e) if e.kind == ErrorKind::Invalid
        ),
        "the save waits out the hold"
    );
    assert!(!file.exists(), "nothing was written");
    assert!(
        !dir.path().join("kit.txt.kalem-tmp").exists(),
        "no tmp was written either"
    );
    failing.heal();
    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Retry,
        })
        .expect("the retry answers");
    assert!(
        matches!(out, Reply::KeysRetry(SyncKeysRetry::KitPending)),
        "the pending kit blocks the retry"
    );
    let out = lane
        .call(Req::KeysRetry {
            choice: SyncKeysChoice::Discard,
        })
        .expect("the discard answers");
    assert!(
        matches!(out, Reply::KeysRetry(SyncKeysRetry::Discarded { .. })),
        "the discard lands"
    );
    assert!(
        matches!(lane.call(Req::KitSave { path }), Ok(Reply::KitSave)),
        "the save lands with the hold gone"
    );
    rig.rig.host.slot.shutdown();
}
