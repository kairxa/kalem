use kalem_sync_engine::crypto::kdf::KdfParams;
use kalem_sync_engine::hosted::account::{AccountState, NoticeCode, PauseScope};
use kalem_sync_engine::hosted::auth::{RecoverFinish, RecoveryPair, Signup};
use kalem_sync_engine::hosted::{BudgetScope, Method, Platform, Request, StopKind};
use kalem_sync_engine::model::{Lane, Millis};
use kalem_sync_engine::remote::{Cond, Fault, RemoteExec, RemoteOp};

use super::{
    DUMMY_TOKEN, Fake, FlowErr, Fx, NOW, T0, auth_key, kdf, recovery_auth, sealed_file,
    signup_login, timeouts,
};
use crate::sync::hosted::{
    AccountDeleteOut, ChallengePoll, FlowError, ParamsOut, PasswordOut, PatchOut, PortalOut,
    RecoverBeginOut, RecoverFinishOut, RecoveryOut, RedeemOut, SigninOut, SignupOut, account,
    account_delete, billing, challenge, challenge_poll, device_delete, device_patch, devices,
    params, password, portal, recover_begin, recover_finish, recovery, redeem, signout, signup,
};
use crate::sync::http::Http;

const DAY: u64 = 86_400_000;

#[test]
fn hosted_challenge_round_trip() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let asked = challenge(&fx.http, &fx.gov, fx.now).expect("the challenge issues");
    assert!(!asked.id.is_empty(), "the challenge has an id");
    assert_eq!(
        asked.url,
        format!("https://sync.kalem.ink/challenge#{}", asked.id),
        "on loopback the url names production (v0.8)"
    );
}

#[test]
fn hosted_challenge_poll_until_passed() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let asked = challenge(&fx.http, &fx.gov, fx.now).expect("the challenge issues");
    assert!(
        matches!(
            challenge_poll(&fx.http, &fx.gov, fx.now, &asked.id).expect("the poll answers"),
            ChallengePoll::Pending
        ),
        "an unsolved challenge pends"
    );
    assert_eq!(
        fx.fake.solve(&asked.id, DUMMY_TOKEN),
        204,
        "the dummy solves"
    );
    assert!(
        matches!(
            challenge_poll(&fx.http, &fx.gov, fx.now, &asked.id).expect("the poll answers"),
            ChallengePoll::Passed
        ),
        "a solved challenge passes"
    );
}

#[test]
fn hosted_challenge_bad_id_restarts() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    assert!(
        matches!(
            challenge_poll(&fx.http, &fx.gov, fx.now, "no-such-challenge")
                .expect("the poll answers"),
            ChallengePoll::Gone
        ),
        "a gone challenge polls gone"
    );
    assert_eq!(
        fx.fake.solve("no-such-challenge", DUMMY_TOKEN),
        404,
        "a gone challenge solves 404"
    );
    let args = Signup {
        challenge: "no-such-challenge",
        login: "e35restart",
        salt: &fx.salt,
        kdf: &fx.kdf,
        auth_key: &auth_key(),
        recovery_auth: &recovery_auth(),
        wrap_pw: &fx.wrap_pw,
        wrap_rec: &fx.wrap_rec,
        platform: Platform::Linux,
    };
    assert!(
        matches!(
            signup(&fx.http, &fx.gov, fx.now, &args).expect("sign-up answers"),
            SignupOut::NoChallenge
        ),
        "a gone challenge signs up no_challenge"
    );
    let asked = challenge(&fx.http, &fx.gov, fx.now).expect("a new challenge issues");
    assert!(
        matches!(
            challenge_poll(&fx.http, &fx.gov, fx.now, &asked.id).expect("the poll answers"),
            ChallengePoll::Pending
        ),
        "the restart pends"
    );
}

#[test]
fn hosted_turnstile_rejected_token() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let asked = challenge(&fx.http, &fx.gov, fx.now).expect("the challenge issues");
    assert_eq!(
        fx.fake.solve(&asked.id, "bogus-token"),
        403,
        "a wrong token is rejected"
    );
    assert!(
        matches!(
            challenge_poll(&fx.http, &fx.gov, fx.now, &asked.id).expect("the poll answers"),
            ChallengePoll::Pending
        ),
        "the rejection consumes nothing"
    );
    assert_eq!(
        fx.fake.solve(&asked.id, DUMMY_TOKEN),
        204,
        "the dummy solves"
    );
}

#[test]
fn hosted_params_shape_known_and_unknown() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    match params(&fx.http, &fx.gov, fx.now, Fx::LOGIN, None).expect("params answers") {
        ParamsOut::Params(seen) => {
            assert_eq!(seen.salt, fx.salt, "the known salt comes back");
            assert_eq!(seen.kdf, fx.kdf, "the known kdf comes back");
        }
        _ => panic!("a known login parses"),
    }
    match params(&fx.http, &fx.gov, fx.now, "never-signed-up", None).expect("params answers") {
        ParamsOut::Params(seen) => {
            assert_eq!(
                seen.kdf,
                kdf(),
                "an unknown login answers the floor (fake, not an error)"
            );
        }
        _ => panic!("an unknown login still answers 200"),
    }
    let pinned = KdfParams::new("argon2id", 19, 131_072, 3, 4).expect("within the ceiling");
    assert!(
        matches!(
            params(&fx.http, &fx.gov, fx.now, Fx::LOGIN, Some(&pinned)).expect("params answers"),
            ParamsOut::KdfRefused(_)
        ),
        "a decrease from the pin refuses"
    );
}

#[test]
fn hosted_login_invalid_shapes() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    assert!(
        matches!(
            params(&fx.http, &fx.gov, fx.now, "ab", None).expect("params answers"),
            ParamsOut::LoginInvalid
        ),
        "a two-letter login is invalid"
    );
    assert!(
        matches!(
            params(&fx.http, &fx.gov, fx.now, "a\x7fb", None).expect("params answers"),
            ParamsOut::LoginInvalid
        ),
        "a control character is invalid"
    );
    let auth = auth_key();
    let rec = recovery_auth();
    assert!(
        matches!(
            signup_login(
                &fx.fake,
                &fx.http,
                &fx.gov,
                fx.now,
                "xy",
                &fx.salt,
                &fx.kdf,
                &auth,
                &rec,
                &fx.wrap_pw,
                &fx.wrap_rec
            ),
            SignupOut::LoginInvalid
        ),
        "sign-up refuses a short login"
    );
    assert!(
        matches!(
            signup_login(
                &fx.fake,
                &fx.http,
                &fx.gov,
                fx.now,
                "x\u{378}y",
                &fx.salt,
                &fx.kdf,
                &auth,
                &rec,
                &fx.wrap_pw,
                &fx.wrap_rec
            ),
            SignupOut::LoginInvalid
        ),
        "an unassigned code point is invalid"
    );
    match signup_login(
        &fx.fake,
        &fx.http,
        &fx.gov,
        fx.now,
        "１２３４５６７８９０１２３４５６",
        &fx.salt,
        &fx.kdf,
        &auth,
        &rec,
        &fx.wrap_pw,
        &fx.wrap_rec,
    ) {
        SignupOut::SignedUp(signed, _) => {
            assert_eq!(
                signed.account.login_kind,
                kalem_sync_engine::crypto::unicode::LoginKind::Number,
                "full-width digits sign up as a number"
            );
        }
        _ => panic!("full-width digits sign up as a number"),
    }
}

#[test]
fn hosted_signup_starts_trial() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let account = &fx.signed.account;
    assert_eq!(account.state, AccountState::Trial, "a sign-up trials");
    assert_eq!(
        account.trial_until.as_u64(),
        T0 + 14 * DAY,
        "the trial runs 14 days from the reset"
    );
    assert_eq!(account.usage.devices, 1, "one device signed up");
    assert!(fx.token().starts_with("ks1_"), "the token parses");
    match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::SignedIn(signed, _) => {
            assert_eq!(
                signed.wrap_pw.as_slice(),
                fx.wrap_pw.as_slice(),
                "the gated wrap comes back"
            );
        }
        _ => panic!("sign-in lands"),
    }
}

#[test]
fn hosted_signup_login_taken_keeps_challenge() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let asked = challenge(&fx.http, &fx.gov, fx.now).expect("the challenge issues");
    assert_eq!(
        fx.fake.solve(&asked.id, DUMMY_TOKEN),
        204,
        "the dummy solves"
    );
    let auth = auth_key();
    let rec = recovery_auth();
    let args = Signup {
        challenge: &asked.id,
        login: Fx::LOGIN,
        salt: &fx.salt,
        kdf: &fx.kdf,
        auth_key: &auth,
        recovery_auth: &rec,
        wrap_pw: &fx.wrap_pw,
        wrap_rec: &fx.wrap_rec,
        platform: Platform::Linux,
    };
    assert!(
        matches!(
            signup(&fx.http, &fx.gov, fx.now, &args).expect("sign-up answers"),
            SignupOut::LoginTaken
        ),
        "a taken login is taken"
    );
    let args = Signup {
        login: "e35second",
        ..args
    };
    assert!(
        matches!(
            signup(&fx.http, &fx.gov, fx.now, &args).expect("sign-up answers"),
            SignupOut::SignedUp(_, _)
        ),
        "the kept challenge signs up a new login"
    );
}

#[test]
fn hosted_signup_below_floor() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    assert!(
        KdfParams::new("argon2id", 19, 1000, 3, 4).is_err(),
        "the client refuses below the floor without sending"
    );
    let asked = challenge(&fx.http, &fx.gov, fx.now).expect("the challenge issues");
    assert_eq!(
        fx.fake.solve(&asked.id, DUMMY_TOKEN),
        204,
        "the dummy solves"
    );
    let weak = serde_json::json!({
        "challenge": asked.id,
        "login": { "kind": "username", "value": "e35weak" },
        "salt": "AAAAAAAAAAAAAAAAAAAAAA",
        "kdf": { "alg": "argon2id", "v": 19, "m": 1000, "t": 3, "p": 4 },
        "authKey": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "recoveryAuth": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "wrap": { "pw": "AA", "rec": "AA" },
        "device": { "platform": "linux" },
    })
    .to_string();
    let req = Request::new(Method::Post, "/v1/auth/sign-up".to_owned()).json(weak);
    let res = fx.http.send(&req, None).expect("sign-up answers");
    assert_eq!(res.status(), 400, "weak kdf answers 400");
    let body: serde_json::Value = serde_json::from_slice(res.body()).expect("JSON");
    assert_eq!(body["error"], "kdf_too_weak", "weak kdf names its code");
}

#[test]
fn hosted_closing_refuses_signup() {
    let Some(fake) = Fake::up(
        T0,
        &serde_json::json!({
            "notices": {
                "v": 1,
                "rev": "close-1",
                "notices": [{
                    "id": "2026-11-shutdown",
                    "kind": "shutdown",
                    "severity": "urgent",
                    "publishedOn": "2054-11-02",
                    "effectiveOn": "2054-12-02",
                    "title": { "en": "Closing", "id": "Tutup" },
                    "body": { "en": "...", "id": "..." },
                    "link": null,
                }],
            },
        }),
    ) else {
        return;
    };
    let http = Http::for_test(&fake.base, timeouts());
    let gov = super::gov_hosted();
    let now = Millis::from_u64(NOW);
    let asked = challenge(&http, &gov, now).expect("the challenge still issues");
    assert_eq!(fake.solve(&asked.id, DUMMY_TOKEN), 204, "the dummy solves");
    let salt = [3u8; 16];
    let kd = kdf();
    let auth = auth_key();
    let rec = recovery_auth();
    let args = Signup {
        challenge: &asked.id,
        login: "e35late",
        salt: &salt,
        kdf: &kd,
        auth_key: &auth,
        recovery_auth: &rec,
        wrap_pw: b"wrap-pw-envelope-bytes",
        wrap_rec: b"wrap-rec-envelope-bytes",
        platform: Platform::Linux,
    };
    assert!(
        matches!(
            signup(&http, &gov, now, &args).expect("sign-up answers"),
            SignupOut::Closing
        ),
        "a closing world refuses sign-up (E4 commit 2c-2, #34: a flow answer, never a failure)"
    );
}

#[test]
fn hosted_signin_device_limit_and_replace() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    assert!(
        matches!(
            fx.signin_here(Fx::LOGIN, &fx.auth, None),
            SigninOut::SignedIn(_, _)
        ),
        "the second device signs in"
    );
    assert!(
        matches!(
            fx.signin_here(Fx::LOGIN, &fx.auth, None),
            SigninOut::SignedIn(_, _)
        ),
        "the third device signs in"
    );
    let list = match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::DeviceLimit(list) => list,
        _ => panic!("the fourth device hits the limit"),
    };
    assert_eq!(list.len(), 3, "the 409 carries the three devices");
    let unknown = format!("b{}", "a".repeat(25));
    let fresh = match fx.signin_here(Fx::LOGIN, &fx.auth, Some(&unknown)) {
        SigninOut::DeviceLimit(fresh) => fresh,
        _ => panic!("an unknown replaceDevice is ignored"),
    };
    assert_eq!(fresh.len(), 3, "the fresh list still holds three");
    let victim = fresh[0].id.clone();
    let token = match fx.signin_here(Fx::LOGIN, &fx.auth, Some(&victim)) {
        SigninOut::SignedIn(signed, _) => signed.token.expose().to_owned(),
        _ => panic!("the replace lands"),
    };
    let rows = devices(&fx.http, &fx.gov, fx.now, &token).expect("devices answers");
    assert_eq!(rows.len(), 3, "the replace keeps three devices");
    assert!(
        !rows.iter().any(|row| row.id == victim),
        "the victim is gone"
    );
}

#[test]
fn hosted_bad_credentials_no_stop() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    assert!(
        matches!(
            fx.signin_here(Fx::LOGIN, &auth_key(), None),
            SigninOut::BadCredentials
        ),
        "a wrong authKey is bad credentials"
    );
    assert!(
        matches!(
            recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &recovery_auth())
                .expect("recover answers"),
            RecoverBeginOut::BadCredentials
        ),
        "a wrong recoveryAuth is bad credentials"
    );
    assert!(
        matches!(
            recover_begin(&fx.http, &fx.gov, fx.now, "nobody-home", &recovery_auth())
                .expect("recover answers"),
            RecoverBeginOut::BadCredentials
        ),
        "an unknown login answers the same (no probing)"
    );
    assert_eq!(fx.gov.lock().stopped(), None, "no stop is set");
    account(&fx.http, &fx.gov, fx.now, fx.token()).expect("calls still flow");
}

#[test]
fn hosted_recover_begin_ticket() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    match recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &fx.rec).expect("recover answers") {
        RecoverBeginOut::Begun(begun) => {
            assert_eq!(
                begun.account_id,
                fx.account_id(),
                "the ticket names the account"
            );
            assert!(
                !begun.ticket.expose().is_empty(),
                "the ticket is opaque text"
            );
            assert_eq!(
                begun.wrap_rec.as_slice(),
                fx.wrap_rec.as_slice(),
                "the gated wrap-rec comes back"
            );
        }
        _ => panic!("begin lands"),
    }
}

#[test]
fn hosted_recover_finish_revokes_others() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let other = match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::SignedIn(signed, _) => signed.token.expose().to_owned(),
        _ => panic!("the second device signs in"),
    };
    let begun = match recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &fx.rec)
        .expect("recover answers")
    {
        RecoverBeginOut::Begun(begun) => begun,
        _ => panic!("begin lands"),
    };
    let salt = [5u8; 16];
    let auth = auth_key();
    let wrap = b"wrap-pw-after-recovery".to_vec();
    let args = RecoverFinish {
        ticket: &begun.ticket,
        salt: &salt,
        kdf: &fx.kdf,
        auth_key: &auth,
        wrap_pw: &wrap,
        recovery: None,
        platform: Platform::Linux,
    };
    let token = match recover_finish(&fx.http, &fx.gov, fx.now, &args).expect("finish answers") {
        RecoverFinishOut::Finished(finished, _) => finished.token.expose().to_owned(),
        _ => panic!("finish lands"),
    };
    let rows = devices(&fx.http, &fx.gov, fx.now, &token).expect("devices answers");
    assert_eq!(rows.len(), 1, "finish revokes every other device");
    assert_eq!(
        account(&fx.http, &fx.gov, fx.now, &other).flow_err("the old token ends"),
        FlowError::Stopped(StopKind::Unauthorized),
        "the revoked token stops"
    );
    assert!(
        matches!(
            fx.signin_here(Fx::LOGIN, &auth, None),
            SigninOut::SignedIn(_, _)
        ),
        "the new authKey signs in"
    );
    assert!(
        matches!(
            fx.signin_here(Fx::LOGIN, &fx.auth, None),
            SigninOut::BadCredentials
        ),
        "the old authKey is dead"
    );
}

#[test]
fn hosted_recover_ticket_single_use() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let begun = match recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &fx.rec)
        .expect("recover answers")
    {
        RecoverBeginOut::Begun(begun) => begun,
        _ => panic!("begin lands"),
    };
    let salt = [5u8; 16];
    let auth2 = auth_key();
    let wrap = b"wrap-pw-after-recovery".to_vec();
    let args = RecoverFinish {
        ticket: &begun.ticket,
        salt: &salt,
        kdf: &fx.kdf,
        auth_key: &auth2,
        wrap_pw: &wrap,
        recovery: None,
        platform: Platform::Linux,
    };
    let token = match recover_finish(&fx.http, &fx.gov, fx.now, &args).expect("finish answers") {
        RecoverFinishOut::Finished(finished, _) => finished.token.expose().to_owned(),
        _ => panic!("the first finish lands"),
    };
    assert!(
        matches!(
            recover_finish(&fx.http, &fx.gov, fx.now, &args).expect("finish answers"),
            RecoverFinishOut::Ticket
        ),
        "the second finish spends nothing"
    );
    let begun = match recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &fx.rec)
        .expect("recover answers")
    {
        RecoverBeginOut::Begun(begun) => begun,
        _ => panic!("begin lands"),
    };
    let salt = [6u8; 16];
    let auth3 = auth_key();
    assert!(
        matches!(
            password(
                &fx.http, &fx.gov, fx.now, &token, &auth2, &salt, &fx.kdf, &auth3, &wrap, false
            )
            .expect("password answers"),
            PasswordOut::Changed
        ),
        "the password changes"
    );
    let args = RecoverFinish {
        ticket: &begun.ticket,
        salt: &salt,
        kdf: &fx.kdf,
        auth_key: &auth_key(),
        wrap_pw: &wrap,
        recovery: None,
        platform: Platform::Linux,
    };
    assert!(
        matches!(
            recover_finish(&fx.http, &fx.gov, fx.now, &args).expect("finish answers"),
            RecoverFinishOut::Ticket
        ),
        "the voided ticket spends nothing"
    );
    let begun = match recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &fx.rec)
        .expect("recover answers")
    {
        RecoverBeginOut::Begun(begun) => begun,
        _ => panic!("begin lands"),
    };
    let rec2 = recovery_auth();
    let wrap_rec2 = b"wrap-rec-rotated".to_vec();
    let args = RecoverFinish {
        ticket: &begun.ticket,
        salt: &salt,
        kdf: &fx.kdf,
        auth_key: &auth3,
        wrap_pw: &wrap,
        recovery: Some(RecoveryPair {
            recovery_auth: &rec2,
            wrap_rec: &wrap_rec2,
        }),
        platform: Platform::Linux,
    };
    assert!(
        matches!(
            recover_finish(&fx.http, &fx.gov, fx.now, &args).expect("finish answers"),
            RecoverFinishOut::Finished(_, _)
        ),
        "the rotating finish lands"
    );
    assert!(
        matches!(
            recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &fx.rec).expect("recover answers"),
            RecoverBeginOut::BadCredentials
        ),
        "the old recoveryAuth is dead"
    );
    assert!(
        matches!(
            recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &rec2).expect("recover answers"),
            RecoverBeginOut::Begun(_)
        ),
        "the new recoveryAuth begins"
    );
}

#[test]
fn hosted_recovery_rotate_swaps_pair_voids_tickets_keeps_devices() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let other = match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::SignedIn(signed, _) => signed.token.expose().to_owned(),
        _ => panic!("the second device signs in"),
    };
    assert!(
        matches!(
            recovery(
                &fx.http,
                &fx.gov,
                fx.now,
                fx.token(),
                &auth_key(),
                &recovery_auth(),
                b"wrap-rec-never-sent"
            )
            .expect("recovery answers"),
            RecoveryOut::BadCredentials
        ),
        "a wrong current authKey is bad credentials"
    );
    let begun = match recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &fx.rec)
        .expect("recover answers")
    {
        RecoverBeginOut::Begun(begun) => begun,
        _ => panic!("begin lands"),
    };
    let rec2 = recovery_auth();
    let wrap_rec2 = b"wrap-rec-rotated".to_vec();
    assert!(
        matches!(
            recovery(
                &fx.http,
                &fx.gov,
                fx.now,
                fx.token(),
                &fx.auth,
                &rec2,
                &wrap_rec2
            )
            .expect("recovery answers"),
            RecoveryOut::Rotated
        ),
        "the remake lands"
    );
    assert!(
        matches!(
            recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &fx.rec).expect("recover answers"),
            RecoverBeginOut::BadCredentials
        ),
        "the old recoveryAuth is dead"
    );
    match recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &rec2).expect("recover answers") {
        RecoverBeginOut::Begun(begun) => {
            assert_eq!(
                begun.wrap_rec.as_slice(),
                wrap_rec2.as_slice(),
                "the new wrap-rec comes back"
            );
        }
        _ => panic!("the new recoveryAuth begins"),
    }
    let salt = [5u8; 16];
    let args = RecoverFinish {
        ticket: &begun.ticket,
        salt: &salt,
        kdf: &fx.kdf,
        auth_key: &auth_key(),
        wrap_pw: b"wrap-pw-never-swapped",
        recovery: None,
        platform: Platform::Linux,
    };
    assert!(
        matches!(
            recover_finish(&fx.http, &fx.gov, fx.now, &args).expect("finish answers"),
            RecoverFinishOut::Ticket
        ),
        "the voided ticket spends nothing"
    );
    account(&fx.http, &fx.gov, fx.now, fx.token()).expect("this device stays signed in");
    account(&fx.http, &fx.gov, fx.now, &other).expect("the other device stays signed in");
    let rows = devices(&fx.http, &fx.gov, fx.now, fx.token()).expect("devices answers");
    assert_eq!(rows.len(), 2, "no device is revoked");
    match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::SignedIn(signed, _) => {
            assert_eq!(
                signed.wrap_pw.as_slice(),
                fx.wrap_pw.as_slice(),
                "wrap.pw is untouched"
            );
        }
        _ => panic!("the password signs in"),
    }
    fx.fake.guard("off");
    assert_eq!(
        recovery(
            &fx.http,
            &fx.gov,
            fx.now,
            fx.token(),
            &fx.auth,
            &recovery_auth(),
            b"wrap-rec-guarded"
        )
        .flow_err("under the guard the remake waits"),
        FlowError::Transient,
        "the guard's off waits"
    );
    assert_eq!(fx.gov.lock().stopped(), None, "the guard stops nothing");
    fx.fake.guard("normal");
}

#[test]
fn hosted_password_voids_tickets() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let other = match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::SignedIn(signed, _) => signed.token.expose().to_owned(),
        _ => panic!("the second device signs in"),
    };
    let begun = match recover_begin(&fx.http, &fx.gov, fx.now, Fx::LOGIN, &fx.rec)
        .expect("recover answers")
    {
        RecoverBeginOut::Begun(begun) => begun,
        _ => panic!("begin lands"),
    };
    let salt = [7u8; 16];
    let auth2 = auth_key();
    let wrap = b"wrap-pw-after-password".to_vec();
    assert!(
        matches!(
            password(
                &fx.http,
                &fx.gov,
                fx.now,
                fx.token(),
                &fx.auth,
                &salt,
                &fx.kdf,
                &auth2,
                &wrap,
                true
            )
            .expect("password answers"),
            PasswordOut::Changed
        ),
        "the password changes"
    );
    let args = RecoverFinish {
        ticket: &begun.ticket,
        salt: &salt,
        kdf: &fx.kdf,
        auth_key: &auth_key(),
        wrap_pw: &wrap,
        recovery: None,
        platform: Platform::Linux,
    };
    assert!(
        matches!(
            recover_finish(&fx.http, &fx.gov, fx.now, &args).expect("finish answers"),
            RecoverFinishOut::Ticket
        ),
        "the change voids the ticket"
    );
    let rows = devices(&fx.http, &fx.gov, fx.now, fx.token()).expect("devices answers");
    assert_eq!(rows.len(), 1, "sign-out-others revokes the second device");
    assert!(
        matches!(
            password(
                &fx.http,
                &fx.gov,
                fx.now,
                fx.token(),
                &fx.auth,
                &salt,
                &fx.kdf,
                &auth_key(),
                &wrap,
                false
            )
            .expect("password answers"),
            PasswordOut::BadCredentials
        ),
        "a wrong current authKey is bad credentials"
    );
    assert!(
        matches!(
            fx.signin_here(Fx::LOGIN, &auth2, None),
            SigninOut::SignedIn(_, _)
        ),
        "the changed password signs in"
    );
    assert_eq!(
        account(&fx.http, &fx.gov, fx.now, &other).flow_err("the other token ends"),
        FlowError::Stopped(StopKind::Unauthorized),
        "the revoked token stops"
    );
}

#[test]
fn hosted_signout_ends_token() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let other = match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::SignedIn(signed, _) => signed.token.expose().to_owned(),
        _ => panic!("the second device signs in"),
    };
    signout(&fx.http, &fx.gov, fx.now, fx.token()).expect("sign-out lands");
    let rows = devices(&fx.http, &fx.gov, fx.now, &other).expect("the other device lists");
    assert_eq!(rows.len(), 1, "the other device stays");
    assert_eq!(
        account(&fx.http, &fx.gov, fx.now, fx.token()).flow_err("the token ends"),
        FlowError::Stopped(StopKind::Unauthorized),
        "the signed-out token stops"
    );
}

#[test]
fn hosted_401_stops_until_signin() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    signout(&fx.http, &fx.gov, fx.now, fx.token()).expect("sign-out lands");
    assert_eq!(
        account(&fx.http, &fx.gov, fx.now, fx.token()).flow_err("401 stops"),
        FlowError::Stopped(StopKind::Unauthorized),
        "a dead token stops"
    );
    assert_eq!(
        fx.gov.lock().stopped(),
        Some(StopKind::Unauthorized),
        "the stop is recorded"
    );
    assert_eq!(
        devices(&fx.http, &fx.gov, fx.now, fx.token()).flow_err("token calls refuse"),
        FlowError::Refused {
            retry_at: None,
            pace_only: false
        },
        "token calls refuse under 401 (nothing sent)"
    );
    challenge(&fx.http, &fx.gov, fx.now).expect("open calls still go under 401");
    let SigninOut::SignedIn(signed, candidate) = fx.signin_here(Fx::LOGIN, &fx.auth, None) else {
        panic!("sign-in lands");
    };
    let current = fx.gov.authenticate(
        &fx.gov,
        fx.now,
        &candidate.receipt,
        &signed.account,
        candidate.server_now,
    );
    assert_eq!(current.lock().stopped(), None, "sign-in clears 401");
    devices(&fx.http, &current, fx.now, signed.token.expose()).expect("calls flow again");
}

#[test]
fn hosted_account_parses_every_state() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "meters": { "writes": { "hold": 1, "refillPerDay": 0 } },
    })) else {
        return;
    };
    assert_eq!(
        fx.signed.account.state,
        AccountState::Trial,
        "a sign-up trials"
    );
    fx.fake.advance(15 * DAY);
    assert_eq!(
        account(&fx.http, &fx.gov, fx.now, fx.token())
            .expect("account answers")
            .state,
        AccountState::ReadOnly,
        "past the trial the account reads only"
    );
    let code = fx.fake.mint_code("months:12", None);
    match redeem(&fx.http, &fx.gov, fx.now, fx.token(), &code).expect("redeem answers") {
        RedeemOut::Redeemed(viewed) => {
            assert_eq!(viewed.state, AccountState::Active, "code months activate");
            assert!(viewed.code_until.is_some(), "the code months show");
        }
        _ => panic!("redeem lands"),
    }
    let (key, sealed) = sealed_file(&fx.keys, "acct/probe.md", b"probe");
    let mut remote = fx.bind();
    match remote.exec(&RemoteOp::Put {
        epoch: Some(fx.epoch.clone()),
        key,
        cond: Cond::IfNoneMatchAny,
        body: sealed,
    }) {
        Err(Fault::Budget { scope, .. }) => {
            assert_eq!(scope, BudgetScope::Writes, "the meter pauses writes");
        }
        _ => panic!("the writes meter trips"),
    }
    let viewed = account(&fx.http, &fx.gov, fx.now, fx.token()).expect("account answers");
    assert_eq!(viewed.paused.len(), 1, "the account carries the pause");
    assert_eq!(
        viewed.paused[0].scope,
        PauseScope::Writes,
        "the pause is writes"
    );
    assert!(
        viewed.paused[0].until.as_u64() > fx.now.as_u64(),
        "the pause runs an hour"
    );
    assert!(
        !fx.gov.lock().admits(fx.now, Lane::Writes),
        "the governor adopts the pause"
    );
    fx.fake.hold(fx.account_id());
    let viewed = account(&fx.http, &fx.gov, fx.now, fx.token()).expect("account answers");
    let notice = viewed.notice.expect("the hold shows");
    assert_eq!(
        notice.code,
        NoticeCode::Held,
        "the hold outranks every code"
    );
}

#[test]
fn hosted_heavy_use_notice_and_hold_precedence() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    fx.fake
        .warn(fx.account_id(), Some("heavy_use"), Some("2054-11-15"));
    let viewed = account(&fx.http, &fx.gov, fx.now, fx.token()).expect("account answers");
    let notice = viewed.notice.expect("heavy_use notice shows");
    assert_eq!(notice.code, NoticeCode::HeavyUse);
    assert_eq!(notice.day, "2054-11-02");
    assert_eq!(notice.act_by.as_deref(), Some("2054-11-15"));

    fx.fake.warn(fx.account_id(), Some("heavy_use"), None);
    let viewed = account(&fx.http, &fx.gov, fx.now, fx.token()).expect("account answers");
    let notice = viewed.notice.expect("default actBy heavy_use shows");
    assert_eq!(notice.code, NoticeCode::HeavyUse);
    assert_eq!(notice.day, "2054-11-02");
    assert_eq!(notice.act_by.as_deref(), Some("2054-11-09"));

    fx.fake.hold(fx.account_id());
    fx.fake
        .warn(fx.account_id(), Some("heavy_use"), Some("2054-11-15"));
    let viewed = account(&fx.http, &fx.gov, fx.now, fx.token()).expect("account answers");
    let notice = viewed.notice.expect("held still shows");
    assert_eq!(notice.code, NoticeCode::Held, "held outranks heavy_use");
    assert_eq!(notice.act_by, None);
}

#[test]
fn hosted_account_delete_ends_tokens() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    assert!(
        matches!(
            account_delete(&fx.http, &fx.gov, fx.now, fx.token(), &auth_key())
                .expect("delete answers"),
            AccountDeleteOut::BadCredentials
        ),
        "a wrong authKey deletes nothing"
    );
    account(&fx.http, &fx.gov, fx.now, fx.token()).expect("the account stands");
    assert!(
        matches!(
            account_delete(&fx.http, &fx.gov, fx.now, fx.token(), &fx.auth)
                .expect("delete answers"),
            AccountDeleteOut::Deleted
        ),
        "the delete lands"
    );
    assert_eq!(
        account(&fx.http, &fx.gov, fx.now, fx.token()).flow_err("the token ends"),
        FlowError::Stopped(StopKind::Unauthorized),
        "the deleted token stops"
    );
    assert!(
        matches!(
            super::signup_login(
                &fx.fake,
                &fx.http,
                &fx.gov,
                fx.now,
                Fx::LOGIN,
                &fx.salt,
                &fx.kdf,
                &auth_key(),
                &recovery_auth(),
                &fx.wrap_pw,
                &fx.wrap_rec
            ),
            SignupOut::SignedUp(_, _)
        ),
        "the login is free again"
    );
}

#[test]
fn hosted_devices_list() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let other = match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::SignedIn(signed, _) => signed.device_id.clone(),
        _ => panic!("the second device signs in"),
    };
    let rows = devices(&fx.http, &fx.gov, fx.now, fx.token()).expect("devices answers");
    assert_eq!(rows.len(), 2, "two devices list");
    for row in &rows {
        assert_eq!(row.platform, Platform::Linux, "the platform word crosses");
        assert_eq!(row.created_day, "2054-11-02", "the created day crosses");
        assert_eq!(row.seen_day, "2054-11-02", "the seen day crosses");
        assert!(row.label.is_none(), "no label before the first is set");
        assert_eq!(row.current, row.id != other, "only the caller is current");
    }
}

#[test]
fn hosted_device_label_sealed_round_trip() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let label = b"sealed-linux-device-label";
    assert!(
        matches!(
            device_patch(
                &fx.http,
                &fx.gov,
                fx.now,
                fx.token(),
                &fx.signed.device_id,
                label
            )
            .expect("patch answers"),
            PatchOut::Patched
        ),
        "the patch lands"
    );
    let rows = devices(&fx.http, &fx.gov, fx.now, fx.token()).expect("devices answers");
    assert_eq!(
        rows[0].label.as_ref().map(|held| held.as_slice()),
        Some(label.as_slice()),
        "the label reads back byte for byte"
    );
    let unknown = format!("c{}", "a".repeat(25));
    assert!(
        matches!(
            device_patch(&fx.http, &fx.gov, fx.now, fx.token(), &unknown, label)
                .expect("patch answers"),
            PatchOut::Gone
        ),
        "a patch to a gone device is gone"
    );
}

#[test]
fn hosted_device_delete_ends_token() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let (id, token) = match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::SignedIn(signed, _) => {
            (signed.device_id.clone(), signed.token.expose().to_owned())
        }
        _ => panic!("the second device signs in"),
    };
    device_delete(&fx.http, &fx.gov, fx.now, fx.token(), &id).expect("the delete lands");
    device_delete(&fx.http, &fx.gov, fx.now, fx.token(), &id).expect("the delete repeats");
    let unknown = format!("d{}", "a".repeat(25));
    device_delete(&fx.http, &fx.gov, fx.now, fx.token(), &unknown).expect("a gone id deletes");
    let rows = devices(&fx.http, &fx.gov, fx.now, fx.token()).expect("devices answers");
    assert_eq!(rows.len(), 1, "one device stands");
    assert_eq!(
        account(&fx.http, &fx.gov, fx.now, &token).flow_err("the token ends"),
        FlowError::Stopped(StopKind::Unauthorized),
        "the deleted token stops"
    );
}

#[test]
fn hosted_redeem_minted_code() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let code = fx.fake.mint_code("months:3", None);
    match redeem(&fx.http, &fx.gov, fx.now, fx.token(), &code).expect("redeem answers") {
        RedeemOut::Redeemed(viewed) => {
            assert_eq!(viewed.state, AccountState::Active, "the months activate");
            assert!(viewed.code_until.is_some(), "the code months show");
        }
        _ => panic!("redeem lands"),
    }
}

#[test]
fn hosted_redeem_unknown_code() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    assert!(
        matches!(
            redeem(&fx.http, &fx.gov, fx.now, fx.token(), "MADE-UP-CODE-1")
                .expect("redeem answers"),
            RedeemOut::CodeUnknown
        ),
        "a made-up code is unknown"
    );
    let code = fx.fake.mint_code("trial:14", Some("2054-11-01"));
    assert!(
        matches!(
            redeem(&fx.http, &fx.gov, fx.now, fx.token(), &code).expect("redeem answers"),
            RedeemOut::CodeUnknown
        ),
        "an expired code is unknown"
    );
}

#[test]
fn hosted_redeem_used_code() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let code = fx.fake.mint_code("months:1", None);
    assert!(
        matches!(
            redeem(&fx.http, &fx.gov, fx.now, fx.token(), &code).expect("redeem answers"),
            RedeemOut::Redeemed(_)
        ),
        "the first redeem lands"
    );
    assert!(
        matches!(
            redeem(&fx.http, &fx.gov, fx.now, fx.token(), &code).expect("redeem answers"),
            RedeemOut::CodeUsed
        ),
        "the second redeem is used"
    );
}

#[test]
fn hosted_redeem_not_applicable() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let months = fx.fake.mint_code("months:1", None);
    assert!(
        matches!(
            redeem(&fx.http, &fx.gov, fx.now, fx.token(), &months).expect("redeem answers"),
            RedeemOut::Redeemed(_)
        ),
        "the months land"
    );
    let trial = fx.fake.mint_code("trial:14", None);
    assert!(
        matches!(
            redeem(&fx.http, &fx.gov, fx.now, fx.token(), &trial).expect("redeem answers"),
            RedeemOut::NotApplicable
        ),
        "a trial grant past paid time does not apply"
    );
}

#[test]
fn hosted_billing_parses_rows() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    assert!(
        billing(&fx.http, &fx.gov, fx.now, fx.token())
            .expect("billing answers")
            .subscriptions
            .is_empty(),
        "no subscriptions reads empty"
    );
    fx.fake
        .subscription(fx.account_id(), "sub-1", "active", T0 + 30 * DAY);
    fx.fake
        .subscription(fx.account_id(), "sub-2", "canceled", T0 + 10 * DAY);
    let viewed = billing(&fx.http, &fx.gov, fx.now, fx.token()).expect("billing answers");
    assert_eq!(viewed.subscriptions.len(), 2, "both rows parse");
    assert_eq!(
        viewed.subscriptions[0].status, "active",
        "the status crosses"
    );
    assert_eq!(
        viewed.subscriptions[0].until.as_u64(),
        T0 + 30 * DAY,
        "the paid time crosses"
    );
    assert!(
        viewed.subscriptions[0].ended_at.is_none(),
        "no early end shows"
    );
}

#[test]
fn hosted_portal_url_or_no_customer() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    assert!(
        matches!(
            portal(&fx.http, &fx.gov, fx.now, fx.token()).expect("portal answers"),
            PortalOut::NoCustomer
        ),
        "no subscriptions means no customer"
    );
    fx.fake
        .subscription(fx.account_id(), "sub-1", "active", T0 + 30 * DAY);
    match portal(&fx.http, &fx.gov, fx.now, fx.token()).expect("portal answers") {
        PortalOut::Portal(viewed) => {
            assert!(
                viewed.url.starts_with("https://"),
                "the portal url is https"
            );
        }
        _ => panic!("a customer opens the portal"),
    }
    let Some(plain) = Fx::setup(serde_json::json!({ "checkout": false })) else {
        return;
    };
    plain
        .fake
        .subscription(plain.account_id(), "sub-1", "active", T0 + 30 * DAY);
    assert!(
        matches!(
            portal(&plain.http, &plain.gov, plain.now, plain.token()).expect("portal answers"),
            PortalOut::NoCustomer
        ),
        "no checkout means no customer"
    );
}
