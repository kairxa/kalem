use kalem_sync_engine::hosted::StopKind;
use kalem_sync_engine::hosted::account::AccountState;
use kalem_sync_engine::remote::{Cond, Fault, RemoteExec, RemoteOp};

use crate::sync::hosted::{
    FlowError, RedeemOut, account, challenge, meta, random_rpid, redeem, vault_create,
};

use super::{FlowErr, Fx, sealed_file};

const DAY: u64 = 86_400_000;

#[test]
fn hosted_402_hourly_account_recheck() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    fx.fake.advance(15 * DAY);
    let mut remote = fx.bind();
    let (key, sealed) = sealed_file(&fx.keys, "stop/gated.md", b"gated");
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key,
                cond: Cond::IfNoneMatchAny,
                body: sealed,
            }),
            Err(Fault::Stop(StopKind::ReadOnly))
        ),
        "past the trial writes stop"
    );
    let rpid = random_rpid().expect("os randomness for the vault id");
    assert_eq!(
        vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| {
            random_rpid().expect("os randomness for the vault id")
        })
        .flow_err("402 stops"),
        FlowError::Stopped(StopKind::ReadOnly),
        "vault creation stops"
    );
    let rpid = random_rpid().expect("os randomness for the vault id");
    assert!(
        matches!(
            vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| {
                random_rpid().expect("os randomness for the vault id")
            }),
            Err(FlowError::Refused { .. })
        ),
        "vault creation refuses under 402"
    );
    assert_eq!(
        account(&fx.http, &fx.gov, fx.now, fx.token())
            .expect("the recheck goes")
            .state,
        AccountState::ReadOnly,
        "the recheck still reads only"
    );
    assert_eq!(
        fx.gov.lock().stopped(),
        Some(StopKind::ReadOnly),
        "read_only keeps the stop"
    );
    let code = fx.fake.mint_code("months:12", None);
    assert!(
        matches!(
            redeem(&fx.http, &fx.gov, fx.now, fx.token(), &code).expect("redeem answers"),
            RedeemOut::Redeemed(_)
        ),
        "redeem goes in read_only"
    );
    assert_eq!(
        account(&fx.http, &fx.gov, fx.now, fx.token())
            .expect("the recheck goes")
            .state,
        AccountState::Active,
        "code months activate"
    );
    assert_eq!(fx.gov.lock().stopped(), None, "the recheck clears 402");
    let rpid = random_rpid().expect("os randomness for the vault id");
    vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| {
        random_rpid().expect("os randomness for the vault id")
    })
    .expect("creation goes again");
}

#[test]
fn hosted_held_stops_writes() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    fx.fake.hold(fx.account_id());
    let mut remote = fx.bind();
    let (key, sealed) = sealed_file(&fx.keys, "stop/held.md", b"held");
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key,
                cond: Cond::IfNoneMatchAny,
                body: sealed,
            }),
            Err(Fault::Stop(StopKind::Held))
        ),
        "held writes stop"
    );
    let rpid = random_rpid().expect("os randomness for the vault id");
    assert_eq!(
        vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| {
            random_rpid().expect("os randomness for the vault id")
        })
        .flow_err("held stops"),
        FlowError::Stopped(StopKind::Held),
        "vault creation stops"
    );
    let code = fx.fake.mint_code("months:12", None);
    assert!(
        matches!(
            redeem(&fx.http, &fx.gov, fx.now, fx.token(), &code).expect("redeem answers"),
            RedeemOut::Redeemed(_)
        ),
        "redeem goes while held"
    );
    let later = kalem_sync_engine::model::Millis::from_u64(fx.now.as_u64() + 2 * 3_600_000);
    let rpid = random_rpid().expect("os randomness for the vault id");
    assert!(
        matches!(
            vault_create(&fx.http, &fx.gov, later, fx.token(), &rpid, &|| {
                random_rpid().expect("os randomness for the vault id")
            }),
            Err(FlowError::Refused { .. })
        ),
        "Retry never clears held"
    );
    assert_eq!(
        fx.gov.lock().stopped(),
        Some(StopKind::Held),
        "held persists"
    );
}

#[test]
fn hosted_426_meta_only_hourly() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let Some(old) = super::Fake::up(super::T0, &serde_json::json!({ "minClient": "99.0.0" }))
    else {
        return;
    };
    let http_old = crate::sync::http::Http::for_test(&old.base, super::timeouts());
    let rpid = random_rpid().expect("os randomness for the vault id");
    assert_eq!(
        vault_create(&http_old, &fx.gov, fx.now, fx.token(), &rpid, &|| {
            random_rpid().expect("os randomness for the vault id")
        })
        .flow_err("426 stops"),
        FlowError::Stopped(StopKind::ClientTooOld),
        "an old client stops"
    );
    assert!(
        matches!(
            account(&http_old, &fx.gov, fx.now, fx.token()),
            Err(FlowError::Refused { .. })
        ),
        "token calls refuse under 426"
    );
    assert!(
        matches!(
            challenge(&http_old, &fx.gov, fx.now),
            Err(FlowError::Refused { .. })
        ),
        "open calls refuse under 426"
    );
    let viewed = meta(&http_old, &fx.gov, fx.now).expect("meta goes under 426");
    assert_eq!(viewed.min_client, "99.0.0", "the floor crosses");
    assert_eq!(
        fx.gov.lock().stopped(),
        Some(StopKind::ClientTooOld),
        "below-min meta keeps the stop"
    );
    meta(&fx.http, &fx.gov, fx.now).expect("meta goes");
    assert_eq!(fx.gov.lock().stopped(), None, "a passing meta clears 426");
    challenge(&fx.http, &fx.gov, fx.now).expect("open calls flow again");
}
