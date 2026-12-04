use kalem_sync_engine::crypto::ids::bid;
use kalem_sync_engine::hosted::{Method, Request};
use kalem_sync_engine::meta::BlobMeta;
use kalem_sync_engine::model::{Key, Version};
use kalem_sync_engine::remote::{Cond, Current, Fault, Prefix, RemoteExec, RemoteOp, Reply};
use kalem_sync_engine::sim::contract::ContractControl;
use kalem_sync_engine::vault::seal_blob;

use crate::sync::hosted::account;
use crate::sync::stub::{Answer, Stub};

use super::{Fx, sealed_file};

const DAY: u64 = 86_400_000;

#[test]
fn hosted_get_charges_and_resumes() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    fx.http.set_tap();
    let content = b"lanterns on the water, again and again";
    let (key, sealed) = sealed_file(&fx.keys, "get/read.md", content);
    let sealed_len = sealed.bytes().len() as u64;
    let mut remote = fx.bind();
    let version = match remote
        .exec(&RemoteOp::Put {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed.clone(),
        })
        .expect("the PUT lands")
    {
        Reply::Stored {
            version: Some(version),
            ..
        } => version,
        _ => panic!("a store parses"),
    };
    let before = account(&fx.http, &fx.gov, fx.now, fx.token()).expect("account answers");
    assert_eq!(before.usage.downloaded_today, 0, "nothing downloaded yet");
    match remote
        .exec(&RemoteOp::Get { key: key.clone() })
        .expect("the GET lands")
    {
        Reply::Object {
            version: got,
            parts,
            body,
        } => {
            assert!(got == version, "the GET serves the version");
            assert_eq!(parts, 1, "a PUT object has one part");
            assert_eq!(body.bytes(), sealed.bytes(), "the GET serves the bytes");
        }
        _ => panic!("an object parses"),
    };
    match remote
        .exec(&RemoteOp::GetRange {
            key: key.clone(),
            start: 0,
            end: 9,
        })
        .expect("the range lands")
    {
        Reply::Range { total, body, .. } => {
            assert_eq!(total, sealed_len, "the range serves the total");
            assert_eq!(
                body.bytes(),
                &sealed.bytes()[0..10],
                "the range serves its span"
            );
        }
        _ => panic!("a range parses"),
    }
    let after = account(&fx.http, &fx.gov, fx.now, fx.token()).expect("account answers");
    assert_eq!(
        after.usage.downloaded_today,
        sealed_len + 10,
        "the 200 and the 206 both charge"
    );
    let mut whole = 0;
    let mut ranged = 0;
    for tapped in fx.http.take_tap() {
        if tapped.method == "GET" && tapped.path.contains("/o/") {
            assert!(
                !tapped
                    .headers
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case("if-none-match")),
                "a GET sends no If-None-Match"
            );
            if tapped
                .headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("range"))
            {
                ranged += 1;
            } else {
                whole += 1;
            }
        }
    }
    assert_eq!(
        (whole, ranged),
        (1, 1),
        "one whole GET and one range went out"
    );
    let reproved = account(&fx.http, &fx.gov, fx.now, fx.token()).expect("account answers");
    assert_eq!(reproved.usage.downloaded_today, sealed_len + 10);
}

#[test]
fn hosted_put_conditions_and_hash() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let (key, sealed) = sealed_file(&fx.keys, "put/verse.md", b"first");
    let mut remote = fx.bind();
    let v1 = match remote
        .exec(&RemoteOp::Put {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed.clone(),
        })
        .expect("the create lands")
    {
        Reply::Stored {
            version: Some(version),
            ..
        } => version,
        _ => panic!("a store parses"),
    };
    match remote
        .exec(&RemoteOp::Put {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed.clone(),
        })
        .expect("a 412 is an answer")
    {
        Reply::Precondition { current } => match current {
            Current::Known(Some(row)) => {
                assert!(row.version == v1, "the current row crosses");
                assert_eq!(row.parts, 1, "the row names one part");
            }
            _ => panic!("a hosted 412 carries the row"),
        },
        _ => panic!("a clash 412s"),
    }
    let (_, sealed2) = sealed_file(&fx.keys, "put/verse.md", b"second");
    let stale = Version::new("999".to_owned());
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: key.clone(),
                cond: Cond::IfMatch(stale),
                body: sealed2.clone(),
            }),
            Ok(Reply::Precondition { .. })
        ),
        "a stale match 412s"
    );
    match remote
        .exec(&RemoteOp::Put {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfMatch(v1),
            body: sealed2,
        })
        .expect("the replace lands")
    {
        Reply::Stored {
            version: Some(_), ..
        } => {}
        _ => panic!("a replace parses"),
    }
    let content = b"shared-bytes";
    let blob_key = Key::parse(&format!("b/{}", bid(&fx.keys.blob, content))).expect("a blob key");
    let meta = BlobMeta {
        size: content.len() as u64,
        deflate: false,
    };
    let blob = seal_blob(&fx.keys, &blob_key, &meta, content).expect("a test seal");
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: blob_key.clone(),
                cond: Cond::IfNoneMatchAny,
                body: blob.clone(),
            }),
            Ok(Reply::Stored { .. })
        ),
        "the blob lands"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: blob_key.clone(),
                cond: Cond::IfNoneMatchAny,
                body: blob,
            }),
            Ok(Reply::Precondition { .. })
        ),
        "the re-upload 412s"
    );
    assert!(
        fx.fake
            .seen()
            .iter()
            .all(|row| !(row.method == "GET" && row.route.as_deref() == Some("get"))),
        "no GET follows the blob 412"
    );
    let both = Request::new(
        Method::Put,
        format!("/v1/vaults/{}/o/{}", fx.vault, key.as_str()),
    )
    .header("If-Match", "\"1\"".to_owned())
    .header("If-None-Match", "*".to_owned())
    .header("Content-Length", "5".to_owned())
    .header("Kalem-Vault-Epoch", fx.epoch.as_str().to_owned())
    .header("Kalem-Hash", "0".repeat(64))
    .bytes(b"wrong".to_vec());
    assert_eq!(
        fx.http
            .send(&both, Some(fx.token()))
            .expect("an answer")
            .status(),
        400,
        "both conditions are 400"
    );
    let neither = Request::new(
        Method::Put,
        format!("/v1/vaults/{}/o/{}", fx.vault, key.as_str()),
    )
    .header("Content-Length", "5".to_owned())
    .header("Kalem-Vault-Epoch", fx.epoch.as_str().to_owned())
    .header("Kalem-Hash", "0".repeat(64))
    .bytes(b"wrong".to_vec());
    assert_eq!(
        fx.http
            .send(&neither, Some(fx.token()))
            .expect("an answer")
            .status(),
        428,
        "no condition is 428"
    );
}

#[test]
fn hosted_hash_mismatch_reseal_once_then_park() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let (key, sealed) = sealed_file(&fx.keys, "hash/fragile.md", b"careful");
    let wrong = Request::new(
        Method::Put,
        format!("/v1/vaults/{}/o/{}", fx.vault, key.as_str()),
    )
    .header("If-None-Match", "*".to_owned())
    .header("Content-Length", sealed.bytes().len().to_string())
    .header("Kalem-Vault-Epoch", fx.epoch.as_str().to_owned())
    .header("Kalem-Hash", "0".repeat(64))
    .bytes(sealed.bytes().to_vec());
    let res = fx.http.send(&wrong, Some(fx.token())).expect("an answer");
    assert_eq!(res.status(), 400, "a wrong hash answers 400");
    let body: serde_json::Value = serde_json::from_slice(res.body()).expect("JSON");
    assert_eq!(
        body["error"], "hash_mismatch",
        "the mismatch names its code"
    );
    let mut remote = fx.bind();
    assert!(
        matches!(
            remote.exec(&RemoteOp::Put {
                epoch: Some(fx.epoch.clone()),
                key: key.clone(),
                cond: Cond::IfNoneMatchAny,
                body: sealed.clone(),
            }),
            Ok(Reply::Stored { .. })
        ),
        "the correct attempt lands"
    );
    match remote.exec(&RemoteOp::Get { key }).expect("the GET lands") {
        Reply::Object { body, .. } => {
            assert_eq!(body.bytes(), sealed.bytes(), "the key reads back")
        }
        _ => panic!("an object parses"),
    }
}

#[test]
fn hosted_range_416_parks_key() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let (key, sealed) = sealed_file(&fx.keys, "range/short.md", b"short");
    let size = sealed.bytes().len() as u64;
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
    assert!(
        matches!(
            remote.exec(&RemoteOp::GetRange {
                key: key.clone(),
                start: size,
                end: size
            }),
            Err(Fault::NoResend { status: 416, .. })
        ),
        "a start past the size is a 416"
    );
    let req = Request::new(
        Method::Get,
        format!("/v1/vaults/{}/o/{}", fx.vault, key.as_str()),
    )
    .header("Range", "bytes=nonsense".to_owned());
    let res = fx.http.send(&req, Some(fx.token())).expect("an answer");
    assert_eq!(res.status(), 416, "a malformed range is a 416");
    assert!(
        res.header("Content-Range").is_some(),
        "the 416 sizes the object"
    );
}

#[test]
fn hosted_410_relists_and_paces() {
    let Some(fx) = Fx::setup(serde_json::json!({ "goneDays": 2 })) else {
        return;
    };
    let (key, sealed) = sealed_file(&fx.keys, "expire/old.md", b"old");
    let mut remote = fx.bind();
    remote.set_expire_advance_ms(3 * DAY);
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
        "the PUT lands"
    );
    let cursor = match remote
        .exec(&RemoteOp::List {
            prefix: Prefix::F,
            after: None,
        })
        .expect("the listing lands")
    {
        Reply::Listed {
            cursor: Some(cursor),
            ..
        } => cursor,
        _ => panic!("a first-page cursor"),
    };
    remote.control_expire();
    assert!(
        matches!(
            remote.exec(&RemoteOp::Changes {
                since: Some(cursor),
                prefix: Prefix::F
            }),
            Err(Fault::CursorExpired)
        ),
        "an expired cursor answers 410"
    );
    let cursor = match remote
        .exec(&RemoteOp::List {
            prefix: Prefix::F,
            after: None,
        })
        .expect("the relist lands")
    {
        Reply::Listed {
            cursor: Some(cursor),
            ..
        } => cursor,
        _ => panic!("a fresh cursor"),
    };
    assert!(
        remote
            .exec(&RemoteOp::Changes {
                since: Some(cursor),
                prefix: Prefix::F
            })
            .is_ok(),
        "a fresh listing clears the expiry"
    );
    remote.control_expire();
    let stale = kalem_sync_engine::model::Cursor::new("1".to_owned());
    assert!(
        matches!(
            remote.exec(&RemoteOp::Changes {
                since: Some(stale),
                prefix: Prefix::F
            }),
            Err(Fault::CursorExpired)
        ),
        "a second expiry 410s again"
    );
}

#[test]
fn hosted_changes_short_pages_scan_max() {
    let Some(fx) = Fx::setup(serde_json::json!({ "changesScanMax": 2 })) else {
        return;
    };
    let mut remote = fx.bind();
    for name in [
        "scan-a.md",
        "scan-b.md",
        "scan-c.md",
        "scan-d.md",
        "scan-e.md",
    ] {
        let (key, sealed) = sealed_file(&fx.keys, &format!("scan/{name}"), b"scanned");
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
            "the PUT lands"
        );
    }
    let mut calls = 0;
    let mut since = None;
    let mut count = 0;
    loop {
        match remote
            .exec(&RemoteOp::Changes {
                since,
                prefix: Prefix::F,
            })
            .expect("the feed pages")
        {
            Reply::Changes {
                items,
                cursor,
                more,
            } => {
                calls += 1;
                if calls == 1 {
                    assert!(more, "the first short page says more");
                }
                count += items.len();
                if !more {
                    break;
                }
                since = Some(cursor);
            }
            _ => panic!("a feed parses"),
        }
    }
    assert!(calls >= 3, "short pages take several calls");
    assert_eq!(count, 5, "paging on covers every key");
}

#[test]
fn hosted_413_parks_per_key_and_direction() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "limits": { "trial": { "fileMax": 1000 } },
    })) else {
        return;
    };
    let big = vec![7u8; 70_000];
    let (key, sealed) = sealed_file(&fx.keys, "big/huge.md", &big);
    assert!(sealed.bytes().len() > 66_000, "the sealed body overshoots");
    let mut remote = fx.bind();
    match remote.exec(&RemoteOp::Put {
        epoch: Some(fx.epoch.clone()),
        key,
        cond: Cond::IfNoneMatchAny,
        body: sealed,
    }) {
        Err(Fault::NoResend { status: 413, max }) => {
            assert!(max.is_some(), "the 413 names its max");
        }
        _ => panic!("an oversize PUT is a 413"),
    }
    let (key, sealed) = sealed_file(&fx.keys, "big/small.md", b"small");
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
        "under the max passes"
    );
    let stub = Stub::start(|_| Answer::json(413, r#"{"error":"too_large","max":66597}"#));
    let door = crate::sync::http::Http::for_test(stub.base(), super::timeouts());
    let gov = super::gov_hosted();
    let mut probe = crate::sync::hosted::HostedRemote::bind(
        &door,
        &gov,
        "aaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
        "ks1_probe",
        kalem_sync_engine::model::Millis::from_u64(super::NOW),
    );
    let (key, _) = sealed_file(&fx.keys, "big/probe.md", b"probe");
    assert!(
        matches!(
            probe.exec(&RemoteOp::Get { key }),
            Err(Fault::NoResend { status: 413, .. })
        ),
        "a 413 on GET parks too"
    );
    assert!(
        matches!(
            probe.exec(&RemoteOp::List {
                prefix: Prefix::F,
                after: None
            }),
            Err(Fault::NoResend { status: 413, .. })
        ),
        "a 413 on List parks too"
    );
}

#[test]
fn hosted_lost_response_maps_lost() {
    let Some(mut fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let (key, _) = sealed_file(&fx.keys, "lost/gone.md", b"gone");
    let mut remote = fx.bind();
    fx.fake.kill();
    assert!(
        matches!(remote.exec(&RemoteOp::Get { key }), Err(Fault::Lost)),
        "no answer is Lost"
    );
}

#[test]
fn hosted_live_write_fence_and_response_proofs() {
    use kalem_sync_engine::hosted::StopKind;
    use kalem_sync_engine::hosted::objects::{VAULT_EPOCH_HEADER, get_response, response_epoch};
    use kalem_sync_engine::model::ProofEpoch;

    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let mut remote = fx.bind();
    let (key, body) = sealed_file(&fx.keys, "fence/verse.md", b"first");
    let put = |epoch| RemoteOp::Put {
        epoch,
        key: key.clone(),
        cond: Cond::IfNoneMatchAny,
        body: body.clone(),
    };
    assert!(matches!(
        remote.exec(&put(None)),
        Err(Fault::Stop(StopKind::ClientTooOld))
    ));
    let stale = remote.exec_proven(&put(ProofEpoch::parse("earlier-epoch")));
    assert!(stale.epoch.as_ref() == Some(&fx.epoch));
    assert!(matches!(stale.result, Err(Fault::StaleEpoch)));
    let missing = remote.exec_proven(&RemoteOp::Get { key: key.clone() });
    assert!(missing.epoch.as_ref() == Some(&fx.epoch));
    assert!(matches!(missing.result, Err(Fault::NotFound)));
    let stored = remote.exec_proven(&put(Some(fx.epoch.clone())));
    assert!(stored.epoch.as_ref() == Some(&fx.epoch));
    let Ok(Reply::Stored {
        version: Some(version),
        ..
    }) = stored.result
    else {
        panic!("the matching proof admits the live write");
    };
    let clash = remote.exec_proven(&put(Some(fx.epoch.clone())));
    assert!(clash.epoch.as_ref() == Some(&fx.epoch));
    assert!(matches!(clash.result, Ok(Reply::Precondition { .. })));
    let req = Request::new(
        Method::Get,
        format!("/v1/vaults/{}/o/{}", fx.vault, key.as_str()),
    )
    .header("If-None-Match", format!("\"{}\"", version.as_str()));
    let unchanged = fx
        .http
        .send(&req, Some(fx.token()))
        .expect("conditional GET");
    assert!(matches!(
        get_response(&unchanged),
        Err(kalem_sync_engine::hosted::HostedError::Unusable(304))
    ));
    assert!(response_epoch(&unchanged).as_ref() == Some(&fx.epoch));
    assert_eq!(
        unchanged.header(VAULT_EPOCH_HEADER),
        Some(fx.epoch.as_str())
    );
}
