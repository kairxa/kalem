use super::*;
use serde_json::{Value, json};

use kalem_core::sync_model::SyncSnapshot;

fn production_lane_rig(handle: impl Fn(&Seen) -> Answer + Send + 'static) -> LaneRig {
    lane_rig(handle).with_checkout()
}

const LOGIN: &str = "layang-layang";
const PASSWORD: &str = "hujan-gerimis-pagi-42";
const OTHER_LOGIN: &str = "kunang-kunang";
const LIMIT_LOGIN: &str = "limit-reader";
const REDACTED: &str = "[redacted]";
const KIT: &str = "<kit>";

fn args_of(req: &Req) -> Value {
    match req {
        Req::Account
        | Req::Devices
        | Req::Billing
        | Req::Signout
        | Req::SignupStart
        | Req::ChallengePoll
        | Req::Kit
        | Req::KitDone
        | Req::Passphrase
        | Req::ChallengeOpen
        | Req::PortalOpen
        | Req::CheckoutOpen
        | Req::Books
        | Req::Notices
        | Req::ReportContext => json!({}),
        Req::DeviceLabel { id, label } => json!({"id": id, "label": label}),
        Req::DeviceRemove { id } => json!({"id": id}),
        Req::Redeem { code: _ } => json!({"code": REDACTED}),
        Req::SignupFinish { login, password: _ } => {
            json!({"login": {"kind": login.kind, "value": REDACTED}, "password": REDACTED})
        }
        Req::Signin {
            login: _,
            password: _,
        } => json!({"login": REDACTED, "password": REDACTED}),
        Req::SigninReplace { id } => json!({"id": id}),
        Req::RecoverBegin {
            login: _,
            recovery_key: _,
        } => json!({"login": REDACTED, "recoveryKey": REDACTED}),
        Req::RecoverFinish { new_password: _ } => json!({"newPassword": REDACTED}),
        Req::PasswordChange {
            current_password: _,
            new_password: _,
            sign_out_others,
        } => json!({
            "currentPassword": REDACTED,
            "newPassword": REDACTED,
            "signOutOthers": sign_out_others,
        }),
        Req::RecoveryRotate { password: _ } => json!({"password": REDACTED}),
        Req::AccountDelete { password: _ } => json!({"password": REDACTED}),
        Req::KeysRetry { choice } => json!({"choice": choice}),
        Req::KitSave { path } => json!({"path": path}),
        Req::NoticeOpen { id } => json!({"id": id}),
        Req::BookRemove {
            handle,
            password: _,
        } => {
            json!({"handle": handle, "password": REDACTED})
        }
        Req::NoticeDismiss { id } => json!({"id": id}),
        Req::Sizes { root, git_dir } => json!({"root": root, "gitDir": git_dir}),
        Req::HeldIds => json!({}),
        Req::NoteDeleteOn { .. } => json!({}),
        Req::PublishAssertion => json!({}),
    }
}

fn reply_of(reply: &Reply) -> Value {
    match reply {
        Reply::Account(inner) => json!(inner),
        Reply::Devices(inner) => json!(inner),
        Reply::DeviceLabel(inner) => json!(inner),
        Reply::DeviceRemove(inner) => json!(inner),
        Reply::Redeem(inner) => json!(inner),
        Reply::Billing(inner) => json!(inner),
        Reply::Signout(inner) => json!(inner),
        Reply::SignupStart(inner) => json!(inner),
        Reply::ChallengePoll(inner) => json!(inner),
        Reply::SignupFinish(inner) => json!(inner),
        Reply::Signin(inner) => json!(inner),
        Reply::SigninReplace(inner) => json!(inner),
        Reply::RecoverBegin(inner) => json!(inner),
        Reply::RecoverFinish(inner) => json!(inner),
        Reply::PasswordChange(inner) => json!(inner),
        Reply::RecoveryRotate(inner) => json!(inner),
        Reply::AccountDelete(inner) => json!(inner),
        Reply::Kit(kit) => match kit {
            Some(kit) => json!({"login": kit.login, "key": KIT, "unconfirmed": kit.unconfirmed}),
            None => Value::Null,
        },
        Reply::KitDone => Value::Null,
        Reply::KitSave => Value::Null,
        Reply::KeysRetry(inner) => json!(inner),
        Reply::Passphrase(inner) => json!(inner),
        Reply::ChallengeOpen(inner) => json!(inner),
        Reply::PortalOpen(inner) => json!(inner),
        Reply::CheckoutOpen(inner) => json!(inner),
        Reply::NoticeOpen(inner) => json!(inner),
        Reply::Books(inner) => json!(inner),
        Reply::BookRemove(inner) => json!(inner),
        Reply::Notices(inner) => json!(inner),
        Reply::NoticeDismiss => Value::Null,
        Reply::Sizes(inner) => json!(inner),
        Reply::ReportContext(inner) => json!(inner),
        Reply::Noted => Value::Null,
        Reply::HeldIds { challenge, ticket } => json!({
            "challenge": challenge.as_deref().map(|_| REDACTED),
            "ticket": ticket.as_deref().map(|_| REDACTED),
        }),
        Reply::PublishAssertion(_) => json!({"assertion": REDACTED}),
    }
}

fn step(
    rig: &LaneRig,
    lane: &Lane,
    command: &'static str,
    req: Req,
    settled: impl Fn(&SyncSnapshot) -> bool,
) -> Value {
    let args = args_of(&req);
    let reply = match lane.call(req) {
        Ok(reply) => reply_of(&reply),
        Err(error) => json!({"error": error}),
    };
    assert!(
        rig.rig.host.wait_snapshot(settled),
        "{command} settles the worker"
    );
    let mut snapshot = rig.rig.host.snapshot();
    snapshot.worker_session = 1;
    json!({
        "command": command,
        "args": args,
        "reply": reply,
        "snapshot": snapshot,
    })
}

fn commit_flow(name: &str, steps: Vec<Value>) {
    let built = json!({"flow": name, "steps": steps});
    let path = kalem_core::workspace_root().join(format!("src/dev/sync-transcripts/{name}.json"));
    if std::env::var("KALEM_SYNC_FIXTURES_WRITE").is_ok_and(|value| value == "1") {
        let text = serde_json::to_string_pretty(&built).unwrap() + "\n";
        std::fs::write(&path, text).unwrap();
        return;
    }
    let committed: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(built, committed, "{name} drifted; regenerate by hand");
}

fn signed_out(snap: &SyncSnapshot) -> bool {
    snap.account.is_none()
}

fn signed_in(pending: bool, day: Option<&str>) -> impl Fn(&SyncSnapshot) -> bool {
    move |snap: &SyncSnapshot| {
        snap.account.as_ref().is_some_and(|account| {
            account.view.is_some()
                && account.kit_pending == pending
                && account.kit_saved_day.as_deref() == day
        })
    }
}

fn signup_parts(letter: char) -> (String, String, String) {
    (id(letter), id('d'), token(letter))
}

#[test]
fn signup_to_kit_done() {
    let (account, device, fresh) = signup_parts('f');
    let challenge = id('c');
    let rig = production_lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => Answer::json(201, &challenge_json(&challenge)),
            ("GET", path) if path == format!("/v1/challenge/{}", id('c')) => {
                Answer::json(200, r#"{"passed":true}"#)
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/sign-up") => {
                Answer::json(201, &signup_json(&account, &device, &fresh))
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (_handle, lane) = rig.start();
    let steps = vec![
        step(
            &rig,
            &lane,
            "sync_signup_start",
            Req::SignupStart,
            signed_out,
        ),
        step(
            &rig,
            &lane,
            "sync_challenge_poll",
            Req::ChallengePoll,
            signed_out,
        ),
        step(
            &rig,
            &lane,
            "sync_signup_finish",
            Req::SignupFinish {
                login: SyncLogin {
                    kind: SyncLoginKind::Username,
                    value: LOGIN.into(),
                },
                password: Zeroizing::new(PASSWORD.into()),
            },
            signed_in(true, None),
        ),
        step(&rig, &lane, "sync_kit", Req::Kit, signed_in(true, None)),
        step(
            &rig,
            &lane,
            "sync_kit_done",
            Req::KitDone,
            signed_in(false, Some("2027-01-15")),
        ),
    ];
    commit_flow("signup-to-kit-done", steps);
    rig.rig.host.slot.shutdown();
}

#[test]
fn signout_with_kit_pending() {
    let (account, device, fresh) = signup_parts('f');
    let challenge = id('c');
    let rig = production_lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => Answer::json(201, &challenge_json(&challenge)),
            ("GET", path) if path == format!("/v1/challenge/{}", id('c')) => {
                Answer::json(200, r#"{"passed":true}"#)
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/sign-up") => {
                Answer::json(201, &signup_json(&account, &device, &fresh))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (_handle, lane) = rig.start();
    let steps = vec![
        step(
            &rig,
            &lane,
            "sync_signup_start",
            Req::SignupStart,
            signed_out,
        ),
        step(
            &rig,
            &lane,
            "sync_challenge_poll",
            Req::ChallengePoll,
            signed_out,
        ),
        step(
            &rig,
            &lane,
            "sync_signup_finish",
            Req::SignupFinish {
                login: SyncLogin {
                    kind: SyncLoginKind::Username,
                    value: LOGIN.into(),
                },
                password: Zeroizing::new(PASSWORD.into()),
            },
            signed_in(true, None),
        ),
        step(
            &rig,
            &lane,
            "sync_signout",
            Req::Signout,
            signed_in(true, None),
        ),
        step(&rig, &lane, "sync_kit", Req::Kit, signed_in(true, None)),
        step(
            &rig,
            &lane,
            "sync_kit_done",
            Req::KitDone,
            signed_in(false, Some("2027-01-15")),
        ),
        step(&rig, &lane, "sync_signout", Req::Signout, signed_out),
    ];
    commit_flow("signout-with-kit-pending", steps);
    rig.rig.host.slot.shutdown();
}

#[test]
fn signin_as_another_with_kit_pending() {
    let (account_a, device_a, token_a) = signup_parts('a');
    let (account_b, device_b, token_b) = signup_parts('b');
    let challenges = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let rig = production_lane_rig({
        let challenges = Arc::clone(&challenges);
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => {
                let n = challenges.fetch_add(1, Ordering::SeqCst);
                Answer::json(201, &challenge_json(&id(if n == 0 { 'c' } else { 'g' })))
            }
            ("GET", path) if path.starts_with("/v1/challenge/") => {
                Answer::json(200, r#"{"passed":true}"#)
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/sign-up") => {
                let body = String::from_utf8_lossy(&seen.body).into_owned();
                if body.contains(OTHER_LOGIN) {
                    Answer::json(201, &signup_json(&account_b, &device_b, &token_b))
                } else {
                    Answer::json(201, &signup_json(&account_a, &device_a, &token_a))
                }
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    });
    let (_handle, lane) = rig.start();
    let mut steps = Vec::new();
    let finish = |login: &str| Req::SignupFinish {
        login: SyncLogin {
            kind: SyncLoginKind::Username,
            value: login.into(),
        },
        password: Zeroizing::new(PASSWORD.into()),
    };
    steps.push(step(
        &rig,
        &lane,
        "sync_signup_start",
        Req::SignupStart,
        signed_out,
    ));
    steps.push(step(
        &rig,
        &lane,
        "sync_challenge_poll",
        Req::ChallengePoll,
        signed_out,
    ));
    steps.push(step(
        &rig,
        &lane,
        "sync_signup_finish",
        finish(LOGIN),
        signed_in(true, None),
    ));
    steps.push(step(
        &rig,
        &lane,
        "sync_kit_done",
        Req::KitDone,
        signed_in(false, Some("2027-01-15")),
    ));
    steps.push(step(
        &rig,
        &lane,
        "sync_signup_start",
        Req::SignupStart,
        signed_in(false, Some("2027-01-15")),
    ));
    steps.push(step(
        &rig,
        &lane,
        "sync_challenge_poll",
        Req::ChallengePoll,
        signed_in(false, Some("2027-01-15")),
    ));
    steps.push(step(
        &rig,
        &lane,
        "sync_signup_finish",
        finish(OTHER_LOGIN),
        signed_in(true, None),
    ));
    steps.push(step(
        &rig,
        &lane,
        "sync_signin",
        Req::Signin {
            login: LOGIN.into(),
            password: Zeroizing::new(PASSWORD.into()),
        },
        signed_in(true, None),
    ));
    commit_flow("signin-as-another-with-kit-pending", steps);
    rig.rig.host.slot.shutdown();
}

#[test]
fn device_limit_and_replace() {
    let account = id('f');
    let victim = id('v');
    let other = id('e');
    let fresh = token('b');
    let wrap = wrap_pw_b64(LIMIT_LOGIN, PASSWORD, &SALT);
    let rig = production_lane_rig({
        let (account, victim, other, fresh, wrap) = (
            account.clone(),
            victim.clone(),
            other.clone(),
            fresh.clone(),
            wrap.clone(),
        );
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
        }
    });
    let (_handle, lane) = rig.start();
    let steps = vec![
        step(
            &rig,
            &lane,
            "sync_signin",
            Req::Signin {
                login: LIMIT_LOGIN.into(),
                password: Zeroizing::new(PASSWORD.into()),
            },
            signed_out,
        ),
        step(
            &rig,
            &lane,
            "sync_signin_replace",
            Req::SigninReplace { id: victim.clone() },
            signed_in(false, None),
        ),
    ];
    commit_flow("device-limit-and-replace", steps);
    rig.rig.host.slot.shutdown();
}

#[test]
fn keys_not_saved_busy_retry_discard() {
    let (account, device, fresh) = signup_parts('f');
    let challenges = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let rig = production_lane_rig({
        let challenges = Arc::clone(&challenges);
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => {
                let n = challenges.fetch_add(1, Ordering::SeqCst);
                Answer::json(201, &challenge_json(&id(if n == 0 { 'c' } else { 'g' })))
            }
            ("GET", path) if path.starts_with("/v1/challenge/") => {
                Answer::json(200, r#"{"passed":true}"#)
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/sign-up") => {
                Answer::json(201, &signup_json(&account, &device, &fresh))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    });
    let failing = Arc::new(FailSets::failing(&rig.secrets, 2));
    let mut rig = rig;
    rig.lane_secrets = Some(Arc::clone(&failing) as Arc<dyn SecretStore>);
    let (_handle, lane) = rig.start();
    let mut steps = Vec::new();
    let finish = Req::SignupFinish {
        login: SyncLogin {
            kind: SyncLoginKind::Username,
            value: LOGIN.into(),
        },
        password: Zeroizing::new(PASSWORD.into()),
    };
    let signin = Req::Signin {
        login: LOGIN.into(),
        password: Zeroizing::new(PASSWORD.into()),
    };
    steps.push(step(
        &rig,
        &lane,
        "sync_signup_start",
        Req::SignupStart,
        signed_out,
    ));
    steps.push(step(
        &rig,
        &lane,
        "sync_challenge_poll",
        Req::ChallengePoll,
        signed_out,
    ));
    steps.push(step(&rig, &lane, "sync_signup_finish", finish, signed_out));
    steps.push(step(&rig, &lane, "sync_signin", signin, signed_out));
    steps.push(step(
        &rig,
        &lane,
        "sync_keys_retry",
        Req::KeysRetry {
            choice: SyncKeysChoice::Discard,
        },
        signed_out,
    ));
    failing.set_fail_from(4);
    steps.push(step(
        &rig,
        &lane,
        "sync_signup_start",
        Req::SignupStart,
        signed_out,
    ));
    steps.push(step(
        &rig,
        &lane,
        "sync_challenge_poll",
        Req::ChallengePoll,
        signed_out,
    ));
    steps.push(step(
        &rig,
        &lane,
        "sync_signup_finish",
        Req::SignupFinish {
            login: SyncLogin {
                kind: SyncLoginKind::Username,
                value: LOGIN.into(),
            },
            password: Zeroizing::new(PASSWORD.into()),
        },
        signed_out,
    ));
    failing.heal();
    steps.push(step(
        &rig,
        &lane,
        "sync_keys_retry",
        Req::KeysRetry {
            choice: SyncKeysChoice::Retry,
        },
        signed_in(true, None),
    ));
    commit_flow("keys-not-saved-busy-retry-discard", steps);
    rig.rig.host.slot.shutdown();
}

#[test]
fn rotate_while_pending() {
    let (account, device, fresh) = signup_parts('f');
    let challenge = id('c');
    let rig = production_lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => Answer::json(201, &challenge_json(&challenge)),
            ("GET", path) if path == format!("/v1/challenge/{}", id('c')) => {
                Answer::json(200, r#"{"passed":true}"#)
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/sign-up") => {
                Answer::json(201, &signup_json(&account, &device, &fresh))
            }
            ("POST", "/v1/auth/params") => Answer::json(200, &params_json(&SALT)),
            ("POST", "/v1/auth/recovery") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (_handle, lane) = rig.start();
    let steps = vec![
        step(
            &rig,
            &lane,
            "sync_signup_start",
            Req::SignupStart,
            signed_out,
        ),
        step(
            &rig,
            &lane,
            "sync_challenge_poll",
            Req::ChallengePoll,
            signed_out,
        ),
        step(
            &rig,
            &lane,
            "sync_signup_finish",
            Req::SignupFinish {
                login: SyncLogin {
                    kind: SyncLoginKind::Username,
                    value: LOGIN.into(),
                },
                password: Zeroizing::new(PASSWORD.into()),
            },
            signed_in(true, None),
        ),
        step(
            &rig,
            &lane,
            "sync_recovery_rotate",
            Req::RecoveryRotate {
                password: Zeroizing::new(PASSWORD.into()),
            },
            signed_in(true, None),
        ),
        step(
            &rig,
            &lane,
            "sync_kit_done",
            Req::KitDone,
            signed_in(false, Some("2027-01-15")),
        ),
        step(
            &rig,
            &lane,
            "sync_recovery_rotate",
            Req::RecoveryRotate {
                password: Zeroizing::new(PASSWORD.into()),
            },
            signed_in(true, None),
        ),
    ];
    commit_flow("rotate-while-pending", steps);
    rig.rig.host.slot.shutdown();
}

#[test]
fn remove_this_device() {
    let (account, device, fresh) = signup_parts('f');
    assert_eq!(device, id('d'), "the transcript removes the stub's row");
    let challenge = id('c');
    let rig = production_lane_rig(
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/challenge") => Answer::json(201, &challenge_json(&challenge)),
            ("GET", path) if path == format!("/v1/challenge/{}", id('c')) => {
                Answer::json(200, r#"{"passed":true}"#)
            }
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("POST", "/v1/auth/sign-up") => {
                Answer::json(201, &signup_json(&account, &device, &fresh))
            }
            ("GET", "/v1/devices") => {
                Answer::json(200, &devices_json(&KEY_BYTES, &account, &id('d'), &id('e')))
            }
            ("POST", "/v1/auth/sign-out") => Answer::status(204),
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        },
    );
    let (_handle, lane) = rig.start();
    let steps = vec![
        step(
            &rig,
            &lane,
            "sync_signup_start",
            Req::SignupStart,
            signed_out,
        ),
        step(
            &rig,
            &lane,
            "sync_challenge_poll",
            Req::ChallengePoll,
            signed_out,
        ),
        step(
            &rig,
            &lane,
            "sync_signup_finish",
            Req::SignupFinish {
                login: SyncLogin {
                    kind: SyncLoginKind::Username,
                    value: LOGIN.into(),
                },
                password: Zeroizing::new(PASSWORD.into()),
            },
            signed_in(true, None),
        ),
        step(
            &rig,
            &lane,
            "sync_kit_done",
            Req::KitDone,
            signed_in(false, Some("2027-01-15")),
        ),
        step(
            &rig,
            &lane,
            "sync_device_remove",
            Req::DeviceRemove { id: id('d') },
            signed_out,
        ),
    ];
    commit_flow("remove-this-device", steps);
    rig.rig.host.slot.shutdown();
}
