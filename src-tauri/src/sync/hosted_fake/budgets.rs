use kalem_sync_engine::hosted::BudgetScope;
use kalem_sync_engine::model::Lane;
use kalem_sync_engine::remote::{BudgetWait, Cond, Fault, RemoteExec, RemoteOp, Reply};

use crate::sync::hosted::{FlowError, SigninOut, account, random_rpid, signup, vault_create};

use super::{FlowErr, Fx, sealed_file};

const DAY: u64 = 86_400_000;

#[test]
fn hosted_download_budget_pauses_reads() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "limits": { "trial": { "downloadFloor": 100 } },
    })) else {
        return;
    };
    let (key, sealed) = sealed_file(&fx.keys, "budget/download.md", &[4u8; 50]);
    let len = sealed.bytes().len() as u64;
    let mut remote = fx.bind();
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: key.clone(),
                cond: Cond::IfNoneMatchAny,
                body: sealed,
            }),
            Ok(Reply::Stored { .. })
        ),
        "the PUT lands"
    );
    let mut reads = 0;
    let until = loop {
        assert!(reads < 10, "the budget trips");
        match remote.exec(&RemoteOp::Get { key: key.clone() }) {
            Ok(Reply::Object { .. }) => reads += 1,
            Err(Fault::Budget { scope, wait }) => {
                assert_eq!(scope, BudgetScope::Download, "the budget pauses reads");
                break wait;
            }
            _ => panic!("reads land until the budget trips"),
        }
    };
    assert!(
        matches!(until, BudgetWait::For(_)),
        "the pause runs to midnight"
    );
    assert!(
        reads * len <= 3 * len + 100,
        "whole reads charged, nothing partial"
    );
    let (key2, sealed2) = sealed_file(&fx.keys, "budget/other.md", b"other");
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: key2,
                cond: Cond::IfNoneMatchAny,
                body: sealed2,
            }),
            Ok(Reply::Stored { .. })
        ),
        "writes go on"
    );
    fx.fake.advance(DAY + 1000);
    assert!(
        matches!(
            remote.exec(&RemoteOp::Get { key }),
            Ok(Reply::Object { .. })
        ),
        "the next day reads again"
    );
}

#[test]
fn hosted_budget_writes_pause_writes() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "meters": { "writes": { "hold": 2, "refillPerDay": 0 } },
    })) else {
        return;
    };
    let mut remote = fx.bind();
    let (key, sealed) = sealed_file(&fx.keys, "budget/write.md", b"one");
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: key.clone(),
                cond: Cond::IfNoneMatchAny,
                body: sealed,
            }),
            Ok(Reply::Stored { .. })
        ),
        "the last funded write lands"
    );
    let (key2, sealed2) = sealed_file(&fx.keys, "budget/write2.md", b"two");
    match remote.exec(&RemoteOp::Put {
        epoch: Some(fx.epoch.clone()),
        key: key2,
        cond: Cond::IfNoneMatchAny,
        body: sealed2,
    }) {
        Err(Fault::Budget { scope, wait }) => {
            assert_eq!(scope, BudgetScope::Writes, "the meter pauses writes");
            assert_eq!(wait, BudgetWait::For(3_600_000), "the pause runs an hour");
        }
        _ => panic!("the writes meter trips"),
    }
    assert!(
        matches!(
            remote.exec(&RemoteOp::Get { key }),
            Ok(Reply::Object { .. })
        ),
        "reads go on while writes pause"
    );
    let viewed = account(&fx.http, &fx.gov, fx.now, fx.token()).expect("account answers");
    assert_eq!(viewed.paused.len(), 1, "the account carries the pause");
    assert!(
        !fx.gov.lock().admits(fx.now, Lane::Writes),
        "the governor adopts the pause"
    );
    assert!(
        fx.gov.lock().admits(fx.now, Lane::Reads),
        "reads stay admitted"
    );
}

#[test]
fn hosted_budget_reads_pause_reads() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "meters": { "reads": { "hold": 2, "refillPerDay": 0 } },
    })) else {
        return;
    };
    let mut remote = fx.bind();
    let (key, sealed) = sealed_file(&fx.keys, "budget/read.md", b"readable");
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: key.clone(),
                cond: Cond::IfNoneMatchAny,
                body: sealed,
            }),
            Ok(Reply::Stored { .. })
        ),
        "the PUT lands"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::Get { key: key.clone() }),
            Ok(Reply::Object { .. })
        ),
        "the first read lands"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::Get { key: key.clone() }),
            Ok(Reply::Object { .. })
        ),
        "the second read lands"
    );
    match remote.exec(&RemoteOp::Get { key: key.clone() }) {
        Err(Fault::Budget { scope, wait }) => {
            assert_eq!(scope, BudgetScope::Reads, "the meter pauses reads");
            assert_eq!(wait, BudgetWait::For(3_600_000), "the pause runs an hour");
        }
        _ => panic!("the reads meter trips"),
    }
    let (key2, sealed2) = sealed_file(&fx.keys, "budget/write.md", b"writable");
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: key2,
                cond: Cond::IfNoneMatchAny,
                body: sealed2,
            }),
            Ok(Reply::Stored { .. })
        ),
        "writes go on while reads pause"
    );
}

#[test]
fn hosted_budget_file_pauses_key() {
    let Some(fx) = Fx::setup(serde_json::json!({ "fileLoopFlips": 2 })) else {
        return;
    };
    let other = match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::SignedIn(signed, _) => signed.token.expose().to_owned(),
        _ => panic!("the second device signs in"),
    };
    let mut a = fx.bind();
    let mut b = crate::sync::hosted::HostedRemote::bind(
        &fx.http,
        &fx.gov,
        fx.vault.clone(),
        &other,
        fx.now,
    );
    let (key, sealed) = sealed_file(&fx.keys, "budget/loop.md", b"v1");
    let mut version = match a
        .exec(&RemoteOp::Put {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed,
        })
        .expect("the create lands")
    {
        Reply::Stored {
            version: Some(version),
            ..
        } => version,
        _ => panic!("a store parses"),
    };
    for (word, first) in [("v2", false), ("v3", true), ("v4", false)] {
        let (_, next) = sealed_file(&fx.keys, "budget/loop.md", word.as_bytes());
        let remote = if first { &mut a } else { &mut b };
        version = match remote
            .exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: key.clone(),
                cond: Cond::IfMatch(version),
                body: next,
            })
            .expect("the replace lands")
        {
            Reply::Stored {
                version: Some(version),
                ..
            } => version,
            _ => panic!("a store parses"),
        };
    }
    let (_, next) = sealed_file(&fx.keys, "budget/loop.md", b"v5");
    match a.exec(&RemoteOp::Put {
        epoch: Some(fx.epoch.clone()),
        key: key.clone(),
        cond: Cond::IfMatch(version),
        body: next,
    }) {
        Err(Fault::Budget { scope, wait }) => {
            assert_eq!(scope, BudgetScope::File, "the lane pauses the key");
            assert_eq!(wait, BudgetWait::For(600_000), "the lane runs 10 min");
        }
        _ => panic!("the looped key slows"),
    }
    let (key2, sealed2) = sealed_file(&fx.keys, "budget/free.md", b"free");
    assert!(
        matches!(
            a.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: key2,
                cond: Cond::IfNoneMatchAny,
                body: sealed2,
            }),
            Ok(Reply::Stored { .. })
        ),
        "other keys write freely"
    );
}

#[test]
fn hosted_429_rate_backs_off_class() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "vaultCreatesPerDay": { "trial": 1 },
    })) else {
        return;
    };
    let rpid = random_rpid().expect("os randomness for the vault id");
    assert_eq!(
        vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| {
            random_rpid().expect("os randomness for the vault id")
        })
        .expect_err("the second create is 429"),
        FlowError::Transient,
        "past the cap the create waits"
    );
    let seen = fx.fake.seen().len();
    let rpid = random_rpid().expect("os randomness for the vault id");
    assert!(
        matches!(
            vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| {
                random_rpid().expect("os randomness for the vault id")
            }),
            Err(FlowError::Refused { .. })
        ),
        "the retry refuses under the backoff"
    );
    assert_eq!(
        fx.fake.seen().len(),
        seen,
        "the refused retry sends nothing"
    );
    let (key, sealed) = sealed_file(&fx.keys, "budget/lane.md", b"lane");
    let mut remote = fx.bind();
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key,
                cond: Cond::IfNoneMatchAny,
                body: sealed,
            }),
            Ok(Reply::Stored { .. })
        ),
        "writes go on"
    );
    fx.fake.advance(DAY + 1000);
    let later = fx.now.as_u64() + DAY + 1000;
    let rpid = random_rpid().expect("os randomness for the vault id");
    vault_create(
        &fx.http,
        &fx.gov,
        kalem_sync_engine::model::Millis::from_u64(later),
        fx.token(),
        &rpid,
        &|| random_rpid().expect("os randomness for the vault id"),
    )
    .expect("the new day creates");
}

#[test]
fn hosted_503_busy_backs_off() {
    let Some(fx) = Fx::setup(serde_json::json!({ "signupCap": 1 })) else {
        return;
    };
    let asked =
        crate::sync::hosted::challenge(&fx.http, &fx.gov, fx.now).expect("the challenge issues");
    assert_eq!(
        fx.fake.solve(&asked.id, super::DUMMY_TOKEN),
        204,
        "the dummy solves"
    );
    let salt = [3u8; 16];
    let kd = super::kdf();
    let auth = super::auth_key();
    let rec = super::recovery_auth();
    let args = kalem_sync_engine::hosted::auth::Signup {
        challenge: &asked.id,
        login: "e35extra",
        salt: &salt,
        kdf: &kd,
        auth_key: &auth,
        recovery_auth: &rec,
        wrap_pw: b"wrap-pw-envelope-bytes",
        wrap_rec: b"wrap-rec-envelope-bytes",
        platform: kalem_sync_engine::hosted::Platform::Linux,
    };
    assert_eq!(
        signup(&fx.http, &fx.gov, fx.now, &args).flow_err("past the cap is 503"),
        FlowError::Transient,
        "past the sign-up cap the sign-up waits"
    );
    assert_eq!(fx.gov.lock().stopped(), None, "busy stops nothing");
    assert!(
        matches!(
            account(&fx.http, &fx.gov, fx.now, fx.token()),
            Err(FlowError::Refused { .. })
        ),
        "the backoff holds the whole account class"
    );
    let (key, sealed) = sealed_file(&fx.keys, "budget/busy.md", b"busy");
    let mut remote = fx.bind();
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key,
                cond: Cond::IfNoneMatchAny,
                body: sealed,
            }),
            Ok(Reply::Stored { .. })
        ),
        "writes go on"
    );
}

#[test]
fn hosted_guard_deletes_still_go() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let (key, sealed) = sealed_file(&fx.keys, "budget/guarded.md", b"guarded");
    let mut remote = fx.bind();
    let version = match remote
        .exec(&RemoteOp::Put {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed,
        })
        .expect("the PUT lands")
    {
        Reply::Stored {
            version: Some(version),
            ..
        } => version,
        _ => panic!("a store parses"),
    };
    let scratch = fx.put_scratch(b"guarded scratch".to_vec());
    fx.fake.guard("off");
    let (_, sealed2) = sealed_file(&fx.keys, "budget/guarded.md", b"guarded2");
    match remote.exec(&RemoteOp::Put {
        epoch: Some(fx.epoch.clone()),
        key: key.clone(),
        cond: Cond::IfMatch(version.clone()),
        body: sealed2,
    }) {
        Err(Fault::Busy { retry_after }) => {
            assert_eq!(retry_after, Some(600), "the guard waits 10 min");
        }
        _ => panic!("under the guard writes wait"),
    }
    fx.delete_scratch(&scratch);
    fx.fake.guard("normal");
    let (_, sealed3) = sealed_file(&fx.keys, "budget/guarded.md", b"guarded3");
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key,
                cond: Cond::IfMatch(version),
                body: sealed3,
            }),
            Ok(Reply::Stored { .. })
        ),
        "with the guard back the PUT lands"
    );
}
