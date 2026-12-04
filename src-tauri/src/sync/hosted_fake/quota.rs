use kalem_sync_engine::hosted::QuotaKind;
use kalem_sync_engine::remote::{Cond, Fault, RemoteExec, RemoteOp, Reply};

use crate::sync::hosted::{FlowError, random_rpid, vault_create};

use super::{Fx, sealed_file};

#[test]
fn hosted_quota_storage_stops_growing() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "limits": { "trial": { "storage": 1000 } },
    })) else {
        return;
    };
    let mut remote = fx.bind();
    let (k1, sealed1) = sealed_file(&fx.keys, "quota/first.md", &[1u8; 100]);
    let s1 = sealed1.bytes().len();
    assert!(s1 < 1000, "the first object fits");
    let v1 = match remote
        .exec(&RemoteOp::Put {
            epoch: Some(fx.epoch.clone()),
            key: k1.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed1,
        })
        .expect("the first PUT lands")
    {
        Reply::Stored {
            version: Some(version),
            ..
        } => version,
        _ => panic!("a store parses"),
    };
    let (k2, sealed2) = sealed_file(&fx.keys, "quota/second.md", &[2u8; 950]);
    assert!(
        s1 + sealed2.bytes().len() > 1000,
        "the second object overshoots"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: k2.clone(),
                cond: Cond::IfNoneMatchAny,
                body: sealed2,
            }),
            Err(Fault::Quota(QuotaKind::Storage))
        ),
        "a growing write past storage is 507"
    );
    let (_, small) = sealed_file(&fx.keys, "quota/first.md", b"s");
    let small_size = small.bytes().len();
    assert!(small_size < s1, "the shrink is smaller");
    let v1 = match remote
        .exec(&RemoteOp::Put {
            epoch: Some(fx.epoch.clone()),
            key: k1.clone(),
            cond: Cond::IfMatch(v1),
            body: small.clone(),
        })
        .expect("the shrink lands")
    {
        Reply::Stored {
            version: Some(version),
            ..
        } => version,
        _ => panic!("a store parses"),
    };
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: k1.clone(),
                cond: Cond::IfMatch(v1),
                body: small,
            }),
            Ok(Reply::Stored { .. })
        ),
        "a same-size replace passes"
    );
    let scratch = fx.put_scratch(vec![0; 1000 - small_size]);
    let (_, sealed3) = sealed_file(&fx.keys, "quota/third.md", &[3u8; 100]);
    assert!(matches!(
        remote.exec(&RemoteOp::Put {
            epoch: Some(fx.epoch.clone()),
            key: k2.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed3.clone(),
        }),
        Err(Fault::Quota(QuotaKind::Storage))
    ));
    fx.delete_scratch(&scratch);
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: k2,
                cond: Cond::IfNoneMatchAny,
                body: sealed3,
            }),
            Ok(Reply::Stored { .. })
        ),
        "a create passes once usage is back under"
    );
}

#[test]
fn hosted_quota_objects_stops_creates() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "limits": { "trial": { "objects": 2 } },
    })) else {
        return;
    };
    let mut remote = fx.bind();
    let (k1, sealed1) = sealed_file(&fx.keys, "quota/a.md", b"a");
    let v1 = match remote
        .exec(&RemoteOp::Put {
            epoch: Some(fx.epoch.clone()),
            key: k1.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed1,
        })
        .expect("the first create lands")
    {
        Reply::Stored {
            version: Some(version),
            ..
        } => version,
        _ => panic!("a store parses"),
    };
    let scratch = fx.put_scratch(b"the second object".to_vec());
    let (k3, sealed3) = sealed_file(&fx.keys, "quota/c.md", b"c");
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: k3.clone(),
                cond: Cond::IfNoneMatchAny,
                body: sealed3,
            }),
            Err(Fault::Quota(QuotaKind::Objects))
        ),
        "a third create is 507"
    );
    let (_, edit) = sealed_file(&fx.keys, "quota/a.md", b"a2");
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: k1.clone(),
                cond: Cond::IfMatch(v1),
                body: edit,
            }),
            Ok(Reply::Stored { .. })
        ),
        "the edit lands"
    );
    fx.delete_scratch(&scratch);
    let (_, sealed3) = sealed_file(&fx.keys, "quota/c.md", b"c");
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: k3,
                cond: Cond::IfNoneMatchAny,
                body: sealed3,
            }),
            Ok(Reply::Stored { .. })
        ),
        "a create passes once a slot frees"
    );
}

#[test]
fn hosted_quota_vaults_surfaces() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "limits": { "trial": { "vaults": 1 } },
    })) else {
        return;
    };
    let rpid = random_rpid().expect("os randomness for the vault id");
    assert_eq!(
        vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| {
            random_rpid().expect("os randomness for the vault id")
        })
        .expect_err("the second vault is quota"),
        FlowError::QuotaVaults,
        "past the vaults cap the flow surfaces quota"
    );
}
