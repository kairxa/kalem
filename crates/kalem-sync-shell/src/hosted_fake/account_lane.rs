use std::sync::{Arc, Mutex};

use kalem_sync_engine::crypto::encoding::from_b64url;
use kalem_sync_engine::crypto::secret::Zeroizing;
use kalem_sync_engine::gov::Policy;
use kalem_sync_engine::hosted::{Method, Platform, Request};
use kalem_sync_engine::model::Millis;

use super::{DUMMY_TOKEN, Fx, T0, timeouts};
use crate::account::{Lane, Reply, Req, Start};
use crate::http::{Http, Tapped};
use crate::keys::{
    MemorySecrets, SecretStore, account_key_user, encode_account_key, recovery_pending_user,
    token_user,
};
use crate::store::{self, SyncPaths};
use crate::worker::{Handle, HostedDoors, Slot, Start as WorkerStart};
use crate::worker_tests;
use kalem_core::fs::StdFs;
use kalem_core::sync_model::{
    SyncBilling, SyncChallengePoll, SyncDeviceLabel, SyncDeviceRemove, SyncDevices, SyncLogin,
    SyncLoginKind, SyncOpen, SyncPassword, SyncRecoverBegin, SyncRecoverFinish, SyncRedeem,
    SyncRotate, SyncSignin, SyncSignout, SyncSignup,
};

const DAY: u64 = 86_400_000;

fn wall_clock() -> crate::worker::Clock {
    Arc::new(|| {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        Millis::from_u64(u64::try_from(ms).unwrap())
    })
}

fn worker_start(fx: &Fx, paths: &SyncPaths, secrets: &Arc<MemorySecrets>) -> WorkerStart {
    let base = fx.fake.base.clone();
    WorkerStart {
        paths: paths.clone(),
        doors: Box::new(HostedDoors::for_test(
            Arc::clone(secrets) as Arc<dyn SecretStore>,
            Box::new(move || Http::for_test(&base, timeouts())),
        )),
        fs: Arc::new(StdFs),
        emit: Arc::new(|_| {}),
        clock: wall_clock(),
        wall: worker_tests::wall_of(wall_clock()),
        tuning: worker_tests::fast_tuning(),
    }
}

struct Profile {
    tmp: tempfile::TempDir,
    paths: SyncPaths,
    secrets: Arc<MemorySecrets>,
    slot: Slot,
    handle: Arc<Handle>,
    lane: Arc<Lane>,
    tapped: Arc<Mutex<Vec<Http>>>,
}

fn profile(fx: &Fx) -> Profile {
    profile_with(fx, |_, _| {})
}

fn profile_with(fx: &Fx, configure: impl FnOnce(&mut Start, &Arc<Mutex<Vec<Http>>>)) -> Profile {
    let tmp = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(tmp.path(), None);
    let secrets = Arc::new(MemorySecrets::new("kalem-sync-lane-fake"));
    let slot = Slot::default();
    let worker_parts = worker_start(fx, &paths, &secrets);
    let handle = slot
        .start(|| Some(worker_parts))
        .expect("the worker starts");
    assert!(worker_tests::wait_for(
        std::time::Duration::from_secs(20),
        || {
            use kalem_core::sync_model::SyncRun;
            handle.snapshot().run == SyncRun::Running
        }
    ));
    let tapped = Arc::new(Mutex::new(Vec::new()));
    let lane = slot
        .account(|| {
            let mut start = lane_start(fx, &slot, Arc::clone(&handle), &paths, &secrets, &tapped);
            configure(&mut start, &tapped);
            Some(start)
        })
        .expect("the lane starts");
    Profile {
        tmp,
        paths,
        secrets,
        slot,
        handle,
        lane,
        tapped,
    }
}

impl Profile {
    fn shutdown(self) {
        self.slot.shutdown();
    }
}

fn held_challenge(lane: &Lane) -> String {
    match lane.call(Req::HeldIds).expect("the ids answer") {
        Reply::HeldIds {
            challenge: Some(id),
            ..
        } => id,
        _ => panic!("a challenge waits"),
    }
}

fn signup_via_lane(lane: &Lane, fx: &Fx, login: &str, password: &str) -> SyncSignup {
    lane.call(Req::SignupStart).expect("the start answers");
    assert_eq!(
        fx.fake.solve(&held_challenge(lane), DUMMY_TOKEN),
        204,
        "the dummy solves"
    );
    match lane
        .call(Req::SignupFinish {
            login: SyncLogin {
                kind: SyncLoginKind::Username,
                value: login.to_owned(),
            },
            password: Zeroizing::new(password.to_owned()),
        })
        .expect("the finish answers")
    {
        Reply::SignupFinish(out) => out,
        _ => panic!("the sign-up answers"),
    }
}

fn signin_via_lane(lane: &Lane, login: &str, password: &str) -> SyncSignin {
    match lane
        .call(Req::Signin {
            login: login.to_owned(),
            password: Zeroizing::new(password.to_owned()),
        })
        .expect("the sign-in answers")
    {
        Reply::Signin(out) => out,
        _ => panic!("the sign-in answers"),
    }
}

fn kit_via_lane(lane: &Lane) -> Option<String> {
    match lane.call(Req::Kit).expect("the kit answers") {
        Reply::Kit(kit) => kit.map(|kit| kit.key),
        _ => panic!("the kit answers"),
    }
}

const PASSWORD: &str = "hujan-gerimis-pagi-42";
const NEW_PASSWORD: &str = "pantai-senja-angin-43";

fn lane_start(
    fx: &Fx,
    slot: &Slot,
    handle: Arc<Handle>,
    paths: &SyncPaths,
    secrets: &Arc<MemorySecrets>,
    tapped: &Arc<Mutex<Vec<Http>>>,
) -> Start {
    let base = fx.fake.base.clone();
    let tapped = Arc::clone(tapped);
    Start {
        paths: paths.clone(),
        fs: Arc::new(StdFs),
        secrets: Arc::clone(secrets) as Arc<dyn SecretStore>,
        door: Arc::new(move || {
            let http = Http::for_test(&base, timeouts());
            http.set_tap();
            tapped.lock().unwrap().push(http.for_vault());
            http
        }),
        fresh_gov: Arc::new(|| kalem_sync_engine::gov::SharedGovernor::with_policy(Policy::Hosted)),
        govs: slot.govs(),
        feed: handle,
        open: Arc::new(|_| Ok(())),
        clock: wall_clock(),
        wall: crate::worker_tests::wall_of(wall_clock()),
        platform: Platform::Linux,
        version: "2c1-test".into(),
        pin_host: "127.0.0.1".into(),
        checkout: false,
    }
}

#[test]
fn each_token_command_sends_its_route_once() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(tmp.path(), None);
    let account = fx.account_id().to_owned();
    let secrets = Arc::new(MemorySecrets::new("kalem-sync-lane-fake"));
    store::write_current(&StdFs, &paths, &account).unwrap();
    secrets.set(&token_user(&account), fx.token()).unwrap();
    let key = super::account_key();
    secrets
        .set(
            &account_key_user(&account),
            &encode_account_key(key.expose()),
        )
        .unwrap();
    let slot = Slot::default();
    let worker_parts = worker_start(&fx, &paths, &secrets);
    let handle = slot
        .start(|| Some(worker_parts))
        .expect("the worker starts");
    assert!(worker_tests::wait_for(
        std::time::Duration::from_secs(20),
        || {
            use kalem_core::sync_model::SyncRun;
            handle.snapshot().run == SyncRun::Running
        }
    ));
    let tapped = Arc::new(Mutex::new(Vec::new()));
    let lane = slot
        .account(|| {
            Some(lane_start(
                &fx,
                &slot,
                Arc::clone(&handle),
                &paths,
                &secrets,
                &tapped,
            ))
        })
        .expect("the lane starts");
    let device2 = match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        crate::hosted::SigninOut::SignedIn(signed, _) => signed.device_id.clone(),
        _ => panic!("the second device signs in"),
    };
    let code = fx.fake.mint_code("months:12", None);
    fx.fake
        .subscription(&account, "sub-1", "active", T0 + 30 * DAY);
    let cases: Vec<(Req, Vec<(&str, &str)>)> = vec![
        (Req::Account, vec![("GET", "account"), ("GET", "meta")]),
        (Req::Devices, vec![("GET", "devices")]),
        (
            Req::DeviceLabel {
                id: device2.clone(),
                label: "Harbour desk".into(),
            },
            vec![("PATCH", "deviceLabel")],
        ),
        (
            Req::DeviceRemove { id: device2 },
            vec![("DELETE", "deviceDelete")],
        ),
        (
            Req::Redeem {
                code: Zeroizing::new(code),
            },
            vec![("POST", "redeem")],
        ),
        (Req::Billing, vec![("GET", "billing")]),
        (Req::PublishAssertion, vec![("POST", "publishAssertion")]),
        (Req::Signout, vec![("POST", "signOut")]),
    ];
    for (req, expected) in cases {
        let at = fx.fake.seen().len();
        let out = lane.call(req).expect("the command answers");
        assert!(
            !matches!(
                out,
                Reply::Devices(SyncDevices::KeysUnavailable)
                    | Reply::DeviceLabel(SyncDeviceLabel::KeysUnavailable)
                    | Reply::DeviceRemove(SyncDeviceRemove::KeysUnavailable)
                    | Reply::Redeem(SyncRedeem::KeysUnavailable)
                    | Reply::Billing(SyncBilling::KeysUnavailable)
                    | Reply::Signout(SyncSignout::KeysUnavailable)
            ),
            "no keychain failure"
        );
        let seen = fx.fake.seen();
        let fresh = &seen[at..];
        assert_eq!(fresh.len(), expected.len(), "one route per command");
        for (got, (method, route)) in fresh.iter().zip(expected.iter()) {
            assert_eq!(got.method, *method);
            assert_eq!(got.route.as_deref(), Some(*route));
        }
    }
    let out = lane.call(Req::Account).expect("the account answers");
    assert!(
        matches!(out, Reply::Account(answer) if !answer.present),
        "signed out after the revoke"
    );
    let taps: Vec<Tapped> = tapped
        .lock()
        .unwrap()
        .iter()
        .flat_map(Http::take_tap)
        .collect();
    assert_eq!(taps.len(), 9, "every request tapped once");
    for tap in &taps {
        let auth = tap
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("authorization"));
        if tap.path == "/v1/meta" {
            assert!(auth.is_none(), "meta carries no token");
        } else {
            assert_eq!(
                auth.map(|(_, value)| value.as_str()),
                Some("(redacted)"),
                "the bearer token rides"
            );
        }
    }
    slot.shutdown();
}

#[test]
fn a_label_round_trips_sealed() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(tmp.path(), None);
    let account = fx.account_id().to_owned();
    let secrets = Arc::new(MemorySecrets::new("kalem-sync-lane-fake"));
    store::write_current(&StdFs, &paths, &account).unwrap();
    secrets.set(&token_user(&account), fx.token()).unwrap();
    let key = super::account_key();
    secrets
        .set(
            &account_key_user(&account),
            &encode_account_key(key.expose()),
        )
        .unwrap();
    let slot = Slot::default();
    let worker_parts = worker_start(&fx, &paths, &secrets);
    let handle = slot
        .start(|| Some(worker_parts))
        .expect("the worker starts");
    assert!(worker_tests::wait_for(
        std::time::Duration::from_secs(20),
        || {
            use kalem_core::sync_model::SyncRun;
            handle.snapshot().run == SyncRun::Running
        }
    ));
    let tapped = Arc::new(Mutex::new(Vec::new()));
    let lane = slot
        .account(|| {
            Some(lane_start(
                &fx,
                &slot,
                Arc::clone(&handle),
                &paths,
                &secrets,
                &tapped,
            ))
        })
        .expect("the lane starts");
    let this = fx.signed.device_id.clone();
    let out = lane
        .call(Req::DeviceLabel {
            id: this.clone(),
            label: "Harbour desk".into(),
        })
        .expect("the label answers");
    assert!(matches!(out, Reply::DeviceLabel(SyncDeviceLabel::Ok)));
    let out = lane.call(Req::Devices).expect("devices answers");
    let Reply::Devices(SyncDevices::Listed { devices }) = out else {
        panic!("the list answers");
    };
    let row = devices.iter().find(|row| row.id == this).expect("this row");
    assert_eq!(row.label.as_deref(), Some("Harbour desk"));
    assert!(row.this);
    let req = Request::new(Method::Get, "/v1/devices".to_owned());
    let res = fx
        .http
        .send(&req, Some(fx.token()))
        .expect("the list reads");
    let body: serde_json::Value = serde_json::from_slice(res.body()).expect("JSON");
    let mut labels = 0;
    for row in body["devices"].as_array().expect("rows") {
        let Some(label) = row["label"].as_str() else {
            continue;
        };
        labels += 1;
        let bytes = from_b64url(label).expect("base64url");
        assert!(
            !bytes
                .windows(b"Harbour desk".len())
                .any(|w| w == b"Harbour desk"),
            "the stored bytes hold no cleartext"
        );
    }
    assert_eq!(labels, 1, "one sealed label stored");
    slot.shutdown();
}

#[test]
fn sign_up_then_sign_in_on_a_second_keychain() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let a = profile(&fx);
    let out = signup_via_lane(&a.lane, &fx, "e35laneone", PASSWORD);
    assert!(
        matches!(out, SyncSignup::SignedUp { .. }),
        "A signs up, trial started"
    );
    let b = profile(&fx);
    let out = signin_via_lane(&b.lane, "e35laneone", PASSWORD);
    assert!(
        matches!(out, SyncSignin::SignedIn { .. }),
        "B signs in with the same password"
    );
    let key_of = |profile: &Profile| {
        let account = store::read_current(&StdFs, &profile.paths)
            .unwrap()
            .expect("a pointer stands");
        let key = profile
            .secrets
            .get(&account_key_user(&account))
            .unwrap()
            .expect("the account key stored");
        (account, key)
    };
    let (account_a, key_a) = key_of(&a);
    let (account_b, key_b) = key_of(&b);
    assert_eq!(account_a, account_b, "one account on both profiles");
    assert_eq!(key_a, key_b, "the same account key bytes");
    a.lane.call(Req::SignupStart).expect("the start answers");
    assert_eq!(
        fx.fake.solve(&held_challenge(&a.lane), DUMMY_TOKEN),
        204,
        "the dummy solves"
    );
    match a.lane.call(Req::ChallengePoll).expect("the poll answers") {
        Reply::ChallengePoll(SyncChallengePoll::Passed) => {}
        _ => panic!("a solved challenge passes"),
    }
    a.shutdown();
    b.shutdown();
}

#[test]
fn recovery_gives_the_account_key_back() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let a = profile(&fx);
    let out = signup_via_lane(&a.lane, &fx, "e35lanetwo", PASSWORD);
    assert!(matches!(out, SyncSignup::SignedUp { .. }), "A signs up");
    let kit = kit_via_lane(&a.lane).expect("A's kit waits");
    let account_a = store::read_current(&StdFs, &a.paths)
        .unwrap()
        .expect("A's pointer");
    let key_a = a
        .secrets
        .get(&account_key_user(&account_a))
        .unwrap()
        .expect("A's key");
    let b = profile(&fx);
    let out = signin_via_lane(&b.lane, "e35lanetwo", PASSWORD);
    assert!(matches!(out, SyncSignin::SignedIn { .. }), "B signs in");
    let out = b.lane.call(Req::Signout).expect("the sign-out answers");
    assert!(
        matches!(out, Reply::Signout(SyncSignout::SignedOut { .. })),
        "B signs out"
    );
    let out = b
        .lane
        .call(Req::RecoverBegin {
            login: "e35lanetwo".into(),
            recovery_key: Zeroizing::new(kit),
        })
        .expect("the begin answers");
    assert!(
        matches!(out, Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the begin lands"
    );
    let out = b
        .lane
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
    let account_b = store::read_current(&StdFs, &b.paths)
        .unwrap()
        .expect("B's pointer");
    assert_eq!(account_b, account_a, "one account");
    assert_eq!(
        b.secrets
            .get(&account_key_user(&account_b))
            .unwrap()
            .expect("B's key"),
        key_a,
        "the account key is back"
    );
    b.lane.call(Req::KitDone).expect("kit_done answers");
    let out = signin_via_lane(&b.lane, "e35lanetwo", PASSWORD);
    assert!(
        matches!(out, SyncSignin::BadCredentials),
        "the old password is dead"
    );
    let out = b
        .lane
        .call(Req::RecoverFinish {
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
        })
        .expect("the finish answers");
    assert!(
        matches!(out, Reply::RecoverFinish(SyncRecoverFinish::NoRecovery)),
        "the ticket went out once"
    );
    a.shutdown();
    b.shutdown();
}

#[test]
fn login_taken_keeps_the_challenge() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let a = profile(&fx);
    let at = fx.fake.seen().len();
    a.lane.call(Req::SignupStart).expect("the start answers");
    assert_eq!(
        fx.fake.solve(&held_challenge(&a.lane), DUMMY_TOKEN),
        204,
        "the dummy solves"
    );
    let finish = |login: &str| {
        a.lane
            .call(Req::SignupFinish {
                login: SyncLogin {
                    kind: SyncLoginKind::Username,
                    value: login.to_owned(),
                },
                password: Zeroizing::new(PASSWORD.to_owned()),
            })
            .expect("the finish answers")
    };
    assert!(
        matches!(
            finish(Fx::LOGIN),
            Reply::SignupFinish(SyncSignup::LoginTaken)
        ),
        "the fixture login is taken"
    );
    assert!(
        matches!(
            finish("e35lanethree"),
            Reply::SignupFinish(SyncSignup::SignedUp { .. })
        ),
        "the kept challenge signs up a free login"
    );
    assert_eq!(
        fx.fake.seen()[at..]
            .iter()
            .filter(|row| row.method == "POST" && row.route.as_deref() == Some("challenge"))
            .count(),
        1,
        "one challenge served both"
    );
    a.shutdown();
}

#[test]
fn a_pin_is_written_only_after_an_accepted_auth_key() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let a = profile(&fx);
    let out = signup_via_lane(&a.lane, &fx, "e35lanefour", PASSWORD);
    assert!(matches!(out, SyncSignup::SignedUp { .. }), "A signs up");
    a.lane.call(Req::KitDone).expect("kit_done answers");
    a.lane.call(Req::Signout).expect("the sign-out answers");
    let pins = a.paths.pins();
    std::fs::remove_file(&pins).ok();
    let out = signin_via_lane(&a.lane, "e35lanefour", "salah-sandi-pasti-99");
    assert!(
        matches!(out, SyncSignin::BadCredentials),
        "the wrong password refuses"
    );
    assert!(!pins.exists(), "no pin on a refused key");
    let out = signin_via_lane(&a.lane, "e35lanefour", PASSWORD);
    assert!(
        matches!(out, SyncSignin::SignedIn { .. }),
        "the right password lands"
    );
    assert!(pins.exists(), "the accepted key pins");
    let higher = kalem_sync_engine::crypto::kdf::KdfParams {
        m: 131_072,
        t: 3,
        p: 4,
    };
    let pins_now = store::read_pins(&StdFs, &a.paths).unwrap();
    let raised = kalem_sync_engine::hosted::auth::pin_accepted(&pins_now, "e35lanefour", &higher)
        .expect("a rise pins");
    store::write_pins(&StdFs, &a.paths, &raised).unwrap();
    let at = fx.fake.seen().len();
    let out = signin_via_lane(&a.lane, "e35lanefour", PASSWORD);
    assert!(
        matches!(out, SyncSignin::KdfRefused),
        "below the pin refuses"
    );
    assert!(
        fx.fake.seen()[at..]
            .iter()
            .all(|row| row.route.as_deref() != Some("signIn")),
        "no sign-in request went out"
    );
    a.shutdown();
}

#[test]
fn a_password_change_keeps_the_keys_and_moves_the_pin() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let a = profile(&fx);
    let out = signup_via_lane(&a.lane, &fx, "e35lanefive", PASSWORD);
    assert!(matches!(out, SyncSignup::SignedUp { .. }), "A signs up");
    let account = store::read_current(&StdFs, &a.paths)
        .unwrap()
        .expect("A's pointer");
    let token_before = a
        .secrets
        .get(&token_user(&account))
        .unwrap()
        .expect("A's token");
    let key_before = a
        .secrets
        .get(&account_key_user(&account))
        .unwrap()
        .expect("A's key");
    let out = a
        .lane
        .call(Req::PasswordChange {
            current_password: Zeroizing::new(PASSWORD.into()),
            new_password: Zeroizing::new(NEW_PASSWORD.into()),
            sign_out_others: false,
        })
        .expect("the change answers");
    assert!(
        matches!(out, Reply::PasswordChange(SyncPassword::Changed)),
        "the password changes"
    );
    assert_eq!(
        a.secrets
            .get(&token_user(&account))
            .unwrap()
            .expect("A's token"),
        token_before,
        "the token stands"
    );
    assert_eq!(
        a.secrets
            .get(&account_key_user(&account))
            .unwrap()
            .expect("A's key"),
        key_before,
        "the account key stands"
    );
    let b = profile(&fx);
    let out = signin_via_lane(&b.lane, "e35lanefive", NEW_PASSWORD);
    assert!(
        matches!(out, SyncSignin::SignedIn { .. }),
        "the new password signs in"
    );
    let account_b = store::read_current(&StdFs, &b.paths)
        .unwrap()
        .expect("B's pointer");
    assert_eq!(
        b.secrets
            .get(&account_key_user(&account_b))
            .unwrap()
            .expect("B's key"),
        key_before,
        "the same key opens"
    );
    let out = signin_via_lane(&b.lane, "e35lanefive", PASSWORD);
    assert!(
        matches!(out, SyncSignin::BadCredentials),
        "the old password fails"
    );
    a.shutdown();
    b.shutdown();
}

#[test]
fn a_rotate_voids_the_old_kit() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let a = profile(&fx);
    let out = signup_via_lane(&a.lane, &fx, "e35lanesix", PASSWORD);
    assert!(matches!(out, SyncSignup::SignedUp { .. }), "A signs up");
    let old = kit_via_lane(&a.lane).expect("the signup kit waits");
    a.lane.call(Req::KitDone).expect("kit_done answers");
    let out = a
        .lane
        .call(Req::RecoveryRotate {
            password: Zeroizing::new(PASSWORD.into()),
        })
        .expect("the rotate answers");
    assert!(
        matches!(out, Reply::RecoveryRotate(SyncRotate::Rotated)),
        "the rotate lands"
    );
    let new = kit_via_lane(&a.lane).expect("the new kit waits");
    assert_ne!(new, old, "the kit turned over");
    let begin = |kit: &str| {
        a.lane
            .call(Req::RecoverBegin {
                login: "e35lanesix".into(),
                recovery_key: Zeroizing::new(kit.into()),
            })
            .expect("the begin answers")
    };
    assert!(
        matches!(
            begin(&old),
            Reply::RecoverBegin(SyncRecoverBegin::BadCredentials)
        ),
        "the old kit is dead"
    );
    assert!(
        matches!(begin(&new), Reply::RecoverBegin(SyncRecoverBegin::Begun)),
        "the new kit begins"
    );
    a.shutdown();
}

#[test]
fn the_kit_waits_in_the_keychain_until_done() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let a = profile(&fx);
    let out = signup_via_lane(&a.lane, &fx, "e35laneseven", PASSWORD);
    assert!(matches!(out, SyncSignup::SignedUp { .. }), "A signs up");
    let kit = kit_via_lane(&a.lane).expect("the kit waits");
    let account = store::read_current(&StdFs, &a.paths)
        .unwrap()
        .expect("A's pointer");
    let Profile {
        tmp,
        secrets,
        slot: old,
        ..
    } = a;
    let dir = tmp.keep();
    old.shutdown();
    drop(old);
    let paths = SyncPaths::new(&dir, None);
    let slot = Slot::default();
    let worker_parts = worker_start(&fx, &paths, &secrets);
    let handle = slot
        .start(|| Some(worker_parts))
        .expect("the worker starts");
    assert!(worker_tests::wait_for(
        std::time::Duration::from_secs(20),
        || {
            use kalem_core::sync_model::SyncRun;
            handle.snapshot().run == SyncRun::Running
        }
    ));
    let tapped = Arc::new(Mutex::new(Vec::new()));
    let lane = slot
        .account(|| {
            Some(lane_start(
                &fx,
                &slot,
                Arc::clone(&handle),
                &paths,
                &secrets,
                &tapped,
            ))
        })
        .expect("the lane starts");
    assert_eq!(kit_via_lane(&lane), Some(kit), "the restart keeps the kit");
    lane.call(Req::KitDone).expect("kit_done answers");
    assert_eq!(kit_via_lane(&lane), None, "done clears the kit");
    assert!(
        secrets
            .get(&recovery_pending_user(&account))
            .unwrap()
            .is_none(),
        "the item is gone"
    );
    slot.shutdown();
    std::fs::remove_dir_all(&dir).ok();
}

fn spills(marker: &str, haystack: &[u8]) -> bool {
    super::two_profile::spellings(marker)
        .iter()
        .any(|spelling| {
            spelling.len() >= 6
                && haystack
                    .windows(spelling.len())
                    .any(|w| w == spelling.as_slice())
        })
}

#[test]
fn no_secret_reaches_the_log_in_an_account_flow() {
    super::canary::capture_panics();
    let Some(fx) = Fx::setup(serde_json::json!({ "checkout": true })) else {
        return;
    };
    let login = "ActLgnÿQ9";
    let password = "ActPwdÿQ9-hujan-42";
    let new_password = "ActNewÿQ9-senja-43";
    let label = "ActLblÿQ9-desk";
    let opened = Arc::new(Mutex::new(Vec::new()));
    let a = profile_with(&fx, |start, tapped| {
        start.checkout = true;
        start.pin_host = "sync.kalem.ink".into();
        let opened = Arc::clone(&opened);
        let base = fx.fake.base.clone();
        let tapped = Arc::clone(tapped);
        start.door = Arc::new(move || {
            let door = Http::for_test(&base, timeouts());
            door.set_canary_tap();
            tapped.lock().unwrap().push(door.for_vault());
            door
        });
        start.open = Arc::new(move |url| {
            opened.lock().unwrap().push(url.to_owned());
            Ok(())
        });
    });
    let mut wires: Vec<String> = Vec::new();
    let mut label_wires: Vec<String> = Vec::new();
    let mut shots: Vec<Vec<u8>> = Vec::new();
    let snap = |a: &Profile, shots: &mut Vec<Vec<u8>>| {
        shots.push(serde_json::to_vec(&a.handle.snapshot()).unwrap());
    };
    a.lane.call(Req::SignupStart).expect("the start answers");
    let challenge = held_challenge(&a.lane);
    assert_eq!(
        fx.fake.solve(&challenge, DUMMY_TOKEN),
        204,
        "the dummy solves"
    );
    let out = match a
        .lane
        .call(Req::SignupFinish {
            login: SyncLogin {
                kind: SyncLoginKind::Username,
                value: login.to_owned(),
            },
            password: Zeroizing::new(password.to_owned()),
        })
        .expect("the finish answers")
    {
        Reply::SignupFinish(out) => out,
        _ => panic!("the sign-up answers"),
    };
    assert!(matches!(out, SyncSignup::SignedUp { .. }), "signs up");
    wires.push(serde_json::to_string(&out).unwrap());
    snap(&a, &mut shots);
    let kit = kit_via_lane(&a.lane).expect("the kit waits");
    a.lane.call(Req::KitDone).expect("kit_done answers");
    let out = match a.lane.call(Req::Signout).expect("the sign-out answers") {
        Reply::Signout(out) => out,
        _ => panic!("the sign-out answers"),
    };
    wires.push(serde_json::to_string(&out).unwrap());
    let out = signin_via_lane(&a.lane, login, password);
    assert!(matches!(out, SyncSignin::SignedIn { .. }), "signs in");
    wires.push(serde_json::to_string(&out).unwrap());
    snap(&a, &mut shots);
    let out = match a
        .lane
        .call(Req::PasswordChange {
            current_password: Zeroizing::new(password.into()),
            new_password: Zeroizing::new(new_password.into()),
            sign_out_others: false,
        })
        .expect("the change answers")
    {
        Reply::PasswordChange(out) => out,
        _ => panic!("the change answers"),
    };
    wires.push(serde_json::to_string(&out).unwrap());
    let out = match a
        .lane
        .call(Req::RecoveryRotate {
            password: Zeroizing::new(new_password.into()),
        })
        .expect("the rotate answers")
    {
        Reply::RecoveryRotate(out) => out,
        _ => panic!("the rotate answers"),
    };
    assert!(matches!(out, SyncRotate::Rotated), "the rotate lands");
    wires.push(serde_json::to_string(&out).unwrap());
    snap(&a, &mut shots);
    let kit2 = kit_via_lane(&a.lane).expect("the new kit waits");
    let this = match a.lane.call(Req::Devices).expect("devices answers") {
        Reply::Devices(kalem_core::sync_model::SyncDevices::Listed { devices }) => devices
            .iter()
            .find(|row| row.this)
            .expect("this row")
            .id
            .clone(),
        _ => panic!("the list answers"),
    };
    let out = match a
        .lane
        .call(Req::DeviceLabel {
            id: this,
            label: label.into(),
        })
        .expect("the label answers")
    {
        Reply::DeviceLabel(out) => out,
        _ => panic!("the label answers"),
    };
    wires.push(serde_json::to_string(&out).unwrap());
    let out = match a.lane.call(Req::Devices).expect("devices answers") {
        Reply::Devices(out) => out,
        _ => panic!("the list answers"),
    };
    label_wires.push(serde_json::to_string(&out).unwrap());
    assert!(
        matches!(out, SyncDevices::Listed { devices } if devices.iter().any(|row| row.this && row.label.as_deref() == Some(label)))
    );
    a.lane
        .call(Req::KitDone)
        .expect("the marked account confirms the kit");
    let publish_assertion = match a
        .lane
        .call(Req::PublishAssertion)
        .expect("publish assertion mints")
    {
        Reply::PublishAssertion(out) => out.into_zeroizing(),
        _ => panic!("the publish assertion answers"),
    };
    assert!(!publish_assertion.is_empty());
    let book_title = super::two_profile::marker("kalem.yaml");
    let book_root = a.tmp.path().join(super::two_profile::marker("book folder"));
    let book = kalem_core::project::Project::create(&book_root, book_title).unwrap();
    let shared = book.shared();
    let (project_id, title) = shared.sync_book();
    a.handle.send(crate::worker::Msg::Enable {
        fresh_binding: false,
        key: store::root_key(&book_root),
        request: None,
        allow_upload: true,
        book: Some(crate::worker::OpenBook {
            shared,
            project_id,
            title,
        }),
    });
    assert!(
        worker_tests::wait_for(std::time::Duration::from_secs(15), || {
            a.handle.snapshot().book.is_some()
        }),
        "a marked book stands while the openers run"
    );
    a.lane
        .call(Req::SignupStart)
        .expect("a second challenge answers");
    let second_challenge = held_challenge(&a.lane);
    assert!(matches!(
        a.lane.call(Req::ChallengeOpen).unwrap(),
        Reply::ChallengeOpen(SyncOpen::Opened)
    ));
    assert!(matches!(
        a.lane.call(Req::CheckoutOpen).unwrap(),
        Reply::CheckoutOpen(SyncOpen::Opened)
    ));
    {
        let opened = opened.lock().unwrap();
        assert_eq!(opened.len(), 2);
        for (surface, url) in [
            ("the challenge URL", &opened[0]),
            ("the checkout URL", &opened[1]),
        ] {
            super::two_profile::assert_clean(surface, url.as_bytes());
            for (source, marker) in [
                ("login", login),
                ("password", password),
                ("new password", new_password),
                ("device label", label),
            ] {
                assert!(
                    !spills(marker, url.as_bytes()),
                    "{source} reached {surface}"
                );
            }
        }
        assert_eq!(
            opened[0],
            format!("https://sync.kalem.ink/challenge#{second_challenge}")
        );
        assert!(opened[1].starts_with("https://kalem.ink/sync/checkout#account="));
    }
    let context = match a.lane.call(Req::ReportContext).unwrap() {
        Reply::ReportContext(context) => context,
        _ => panic!("the report context answers"),
    };
    assert!(
        context.signed_in && context.books > 0,
        "the report context sees the marked account and book"
    );
    let serialized = serde_json::to_vec(&context).unwrap();
    super::two_profile::assert_clean("the Rust Report context", &serialized);
    for (source, marker) in [
        ("login", login),
        ("password", password),
        ("new password", new_password),
        ("device label", label),
    ] {
        assert!(
            !spills(marker, &serialized),
            "{source} reached the Rust Report context"
        );
    }

    let out = match a
        .lane
        .call(Req::RecoverBegin {
            login: login.into(),
            recovery_key: Zeroizing::new(kit2.clone()),
        })
        .expect("the begin answers")
    {
        Reply::RecoverBegin(out) => out,
        _ => panic!("the begin answers"),
    };
    wires.push(serde_json::to_string(&out).unwrap());
    let ticket = match a.lane.call(Req::HeldIds).expect("the ids answer") {
        Reply::HeldIds {
            ticket: Some(ticket),
            ..
        } => ticket,
        _ => panic!("a ticket waits"),
    };
    snap(&a, &mut shots);
    let account = store::read_current(&StdFs, &a.paths)
        .unwrap()
        .expect("a pointer");
    let token = a
        .secrets
        .get(&token_user(&account))
        .unwrap()
        .expect("a token");
    let stored_key = a
        .secrets
        .get(&account_key_user(&account))
        .unwrap()
        .expect("a key");
    let auth_b64 = {
        use kalem_sync_engine::crypto::derive as d;
        use kalem_sync_engine::hosted::auth::{classify_login, login_text};
        let held = match crate::hosted::params(&fx.http, &fx.gov, fx.now, login, None)
            .expect("params answers")
        {
            crate::hosted::ParamsOut::Params(held) => held,
            _ => panic!("params parse"),
        };
        let scope = kalem_sync_engine::crypto::unicode::fold_login(
            classify_login(login),
            &login_text(login),
        )
        .expect("the marker folds");
        let master = d::master(new_password, &d::salt(&scope, &held.salt), &held.kdf, None)
            .expect("the floor derives");
        kalem_sync_engine::crypto::encoding::to_b64url(d::auth_key(&master).expose())
    };
    for wire in &wires {
        for marker in [login, password, new_password, label] {
            assert!(!spills(marker, wire.as_bytes()), "a reply: {wire}");
        }
        for secret in [
            &token,
            &ticket,
            &challenge,
            &auth_b64,
            &stored_key,
            &publish_assertion,
        ] {
            assert!(
                !spills(secret, wire.as_bytes()),
                "a reply holds a secret: {wire}"
            );
        }
    }
    for wire in &wires {
        assert!(!spills(&kit, wire.as_bytes()), "a non-kit reply: {wire}");
        assert!(!spills(&kit2, wire.as_bytes()), "a non-kit reply: {wire}");
    }
    assert!(!label_wires.is_empty(), "the list was read");
    for wire in &label_wires {
        for marker in [login, password, new_password] {
            assert!(!spills(marker, wire.as_bytes()), "a list reply: {wire}");
        }
        for secret in [
            &token,
            &ticket,
            &challenge,
            &auth_b64,
            &stored_key,
            &kit,
            &kit2,
        ] {
            assert!(
                !spills(secret, wire.as_bytes()),
                "a list reply holds a secret: {wire}"
            );
        }
    }
    for shot in &shots {
        for marker in [login, password, new_password, label, &kit, &kit2] {
            assert!(!spills(marker, shot), "a snapshot");
        }
        for secret in [
            &token,
            &ticket,
            &challenge,
            &auth_b64,
            &stored_key,
            &publish_assertion,
        ] {
            assert!(!spills(secret, shot), "a snapshot holds a secret");
        }
    }
    for line in kalem_core::captured_log() {
        for marker in [login, password, new_password, label, &kit, &kit2] {
            assert!(!spills(marker, line.as_bytes()), "a log line: {line}");
        }
        for secret in [
            &token,
            &ticket,
            &challenge,
            &auth_b64,
            &stored_key,
            &publish_assertion,
        ] {
            assert!(
                !spills(secret, line.as_bytes()),
                "a log line holds a secret: {line}"
            );
        }
    }
    let mut files = 0;
    let mut dirs = vec![a.paths.pins().parent().unwrap().to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                files += 1;
                let bytes = std::fs::read(&path).unwrap();
                for marker in [login, password, new_password, label, &kit, &kit2] {
                    assert!(!spills(marker, &bytes), "a store file: {}", path.display());
                }
            }
        }
    }
    assert!(files > 2, "the walk saw the store ({files})");
    for (user, _) in a.secrets.all() {
        for marker in [login, password, new_password, label, &kit, &kit2] {
            assert!(!spills(marker, user.as_bytes()), "a keychain item name");
        }
    }
    let taps: Vec<Tapped> = a
        .tapped
        .lock()
        .unwrap()
        .iter()
        .flat_map(Http::take_tap)
        .collect();
    assert!(!taps.is_empty(), "the tap saw the traffic");
    for tap in &taps {
        let url = tap.url.as_ref().expect("the wire tap recorded a URL");
        super::two_profile::assert_clean("an account HTTP URL", url.as_bytes());
        for (source, marker) in [
            ("login", login),
            ("password", password),
            ("new password", new_password),
            ("device label", label),
        ] {
            assert!(
                !spills(marker, url.as_bytes()),
                "{source} reached an account HTTP URL"
            );
        }
        for (name, value) in &tap.headers {
            for (source, marker) in [
                ("login", login),
                ("password", password),
                ("new password", new_password),
                ("device label", label),
            ] {
                assert!(
                    !spills(marker, name.as_bytes()) && !spills(marker, value.as_bytes()),
                    "{source} reached an account HTTP header"
                );
            }
            assert!(
                !spills(&ticket, value.as_bytes()),
                "a recovery ticket reached an account HTTP header"
            );
            if name != "authorization" {
                assert!(
                    !spills(&token, value.as_bytes()),
                    "the bearer reached a different account HTTP header"
                );
            }
        }
        for (source, marker) in [
            ("password", password),
            ("new password", new_password),
            ("device label", label),
            ("original kit", kit.as_str()),
            ("rotated kit", kit2.as_str()),
            ("token", token.as_str()),
        ] {
            assert!(
                !spills(marker, &tap.body),
                "{source} reached an account HTTP body"
            );
        }
        if tap.body.is_empty() {
            continue;
        }
        let mut json: serde_json::Value =
            serde_json::from_slice(&tap.body).expect("the account request has a JSON body");
        if matches!(
            tap.path.as_str(),
            "/v1/auth/params" | "/v1/auth/sign-up" | "/v1/auth/sign-in" | "/v1/auth/recover/begin"
        ) {
            let login_field = json
                .as_object_mut()
                .unwrap()
                .remove("login")
                .expect("this auth route takes a login");
            let login_value = if tap.path == "/v1/auth/sign-up" {
                &login_field["value"]
            } else {
                &login_field
            };
            assert!(
                login_value
                    .as_str()
                    .is_some_and(|value| value.to_lowercase() == login.to_lowercase())
            );
        }
        let remaining = serde_json::to_vec(&json).unwrap();
        assert!(
            !spills(login, &remaining),
            "login reached another account HTTP body field"
        );
    }
    assert!(
        !spills(label, a.secrets.service().as_bytes()),
        "device label reached the keychain service"
    );
    super::canary::assert_panics_clean(|message| {
        for (source, marker) in [
            ("login", login),
            ("password", password),
            ("new password", new_password),
            ("device label", label),
        ] {
            assert!(
                !spills(marker, message.as_bytes()),
                "{source} reached panic output"
            );
        }
    });
    book.close().unwrap();
    a.shutdown();
}

#[test]
fn sign_out_waits_for_the_kit_a_sign_up_made() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let a = profile(&fx);
    let out = signup_via_lane(&a.lane, &fx, "e35laneeight", PASSWORD);
    assert!(matches!(out, SyncSignup::SignedUp { .. }), "A signs up");
    let out = a.lane.call(Req::Signout).expect("the sign-out answers");
    assert!(
        matches!(out, Reply::Signout(SyncSignout::KitPending)),
        "the sign-out waits for the kit"
    );
    assert!(kit_via_lane(&a.lane).is_some(), "the kit waits to be shown");
    a.lane.call(Req::KitDone).expect("kit_done answers");
    let out = a.lane.call(Req::Signout).expect("the sign-out answers");
    assert!(
        matches!(out, Reply::Signout(SyncSignout::SignedOut { .. })),
        "then the sign-out lands"
    );
    a.shutdown();
}

#[test]
fn publish_assertion_requires_sign_in_and_clears_on_401() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let a = profile(&fx);
    let err = a
        .lane
        .call(Req::PublishAssertion)
        .err()
        .expect("signed-out assertion must fail");
    assert_eq!(err.kind, kalem_core::error::ErrorKind::Invalid);

    let out = signup_via_lane(&a.lane, &fx, "pubassertwriter", PASSWORD);
    assert!(matches!(out, SyncSignup::SignedUp { .. }), "signs up");
    a.lane.call(Req::KitDone).expect("kit confirmed");

    let minted = match a
        .lane
        .call(Req::PublishAssertion)
        .expect("signed-in assertion mints")
    {
        Reply::PublishAssertion(out) => out.into_zeroizing(),
        _ => panic!("expected PublishAssertion reply"),
    };
    assert!(!minted.is_empty());

    let account_id = a.handle.current_account().expect("account id");
    let token = a
        .secrets
        .get(&token_user(&account_id))
        .unwrap()
        .expect("stored token");
    let gov = crate::hosted_governor();
    crate::hosted::signout(&fx.http, &gov, fx.now, &token).expect("revoke token remotely");

    let revoked = a
        .lane
        .call(Req::PublishAssertion)
        .err()
        .expect("revoked token must fail");
    assert_eq!(revoked.kind, kalem_core::error::ErrorKind::Busy);
    assert!(
        worker_tests::wait_for(std::time::Duration::from_secs(10), || {
            a.handle.snapshot().stop == Some(kalem_core::sync_model::SyncStop::Unauthorized)
        }),
        "401 updates Sync stop state to Unauthorized"
    );
    a.shutdown();
}
