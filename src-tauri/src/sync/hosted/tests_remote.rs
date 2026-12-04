mod history;

use super::*;
use crate::sync::http::{Http, Timeouts};
use crate::sync::stub::{Answer, Stub};
use kalem_sync_engine::crypto::derive::{blob_key, content_key, ident_key, name_key};
use kalem_sync_engine::crypto::secret::ProjectKey;
use kalem_sync_engine::meta::{FileMeta, RULE};
use kalem_sync_engine::model::{B3, DeviceId, IdentOf, Stamp};
use kalem_sync_engine::vault::VaultKeys;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn wall(at: Millis) -> Option<kalem_sync_engine::model::WallMillis> {
    Some(kalem_sync_engine::model::WallMillis::from_unix_ms(
        at.as_u64(),
    ))
}

pub(super) fn timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(5),
        first_byte_base: Duration::from_millis(300),
        first_byte_per_mb: Duration::ZERO,
        stall: Duration::from_millis(300),
        poll: Duration::from_millis(5),
    }
}

pub(super) fn door(stub: &Stub) -> Http {
    Http::for_test(stub.base(), timeouts())
}

pub(super) const VAULT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";

fn fkey(letter: char) -> Key {
    Key::parse(&format!("f/{letter}{}", "a".repeat(25))).expect("a test key")
}

fn bind_remote(stub: &Stub) -> (HostedRemote, SharedGovernor) {
    remote_on(
        stub,
        &SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted),
    )
}

pub(super) fn remote_on(stub: &Stub, gov: &SharedGovernor) -> (HostedRemote, SharedGovernor) {
    let http = door(stub);
    (
        HostedRemote::bind(&http, gov, VAULT.to_owned(), TOKEN, Millis::from_u64(NOW)),
        gov.clone(),
    )
}

#[test]
fn cancelled_remote_op_leaves_shared_governor_unbacked_off() {
    use kalem_sync_engine::gov::Policy;
    use kalem_sync_engine::model::Lane;

    let stub = Stub::start(|_| panic!("a cancelled door sends nothing"));
    let now = Millis::from_u64(NOW);
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let mut remote = HostedRemote::bind(&http, &gov, VAULT.to_owned(), TOKEN, now);
    let op = RemoteOp::Get { key: fkey('a') };
    http.cancel_flag().cancel();
    let reply = remote.exec_proven(&op);
    let mut shared = gov.lock();
    shared.report_remote_charged(now, &op, &reply.result, reply.charged, &mut || 20);
    assert!(shared.admits(now, Lane::Reads));
    assert!(shared.admits(now, Lane::Writes));
    assert!(shared.admits_account(now, AccountCall::Token));
    assert!(matches!(reply.result, Err(Fault::Cancelled)));
    assert!(stub.seen().is_empty());
}

#[test]
fn cutoff_response_preserves_vault_epoch() {
    use kalem_sync_engine::hosted::objects::VAULT_EPOCH_HEADER;

    let stub = Stub::start(|_| {
        Answer::status(200)
            .header(VAULT_EPOCH_HEADER, "new-epoch")
            .body(b"{\"cursor\":\"30\",\"more\":false,\"items\":[]}".to_vec())
            .truncate_after(6)
    });
    let (mut remote, _) = bind_remote(&stub);
    let reply = remote.exec_proven(&RemoteOp::Changes {
        since: None,
        prefix: kalem_sync_engine::remote::Prefix::All,
    });
    assert!(matches!(reply.result, Err(Fault::UnusableResponse)));
    assert_eq!(
        reply.epoch.as_ref().map(|epoch| epoch.as_str()),
        Some("new-epoch")
    );
}

pub(super) fn auth_key() -> AuthKey {
    AuthKey::from_bytes(random_array::<32>().expect("os randomness"))
}

pub(super) fn recovery_auth() -> RecoveryAuth {
    RecoveryAuth::from_bytes(random_array::<32>().expect("os randomness"))
}

pub(super) fn account_key() -> AccountKey {
    AccountKey::from_bytes(random_array::<32>().expect("os randomness"))
}

pub(super) fn project_key() -> ProjectKey {
    ProjectKey::from_bytes(random_array::<32>().expect("os randomness"))
}

pub(super) fn kdf() -> KdfParams {
    KdfParams::new("argon2id", 19, 65536, 3, 4).expect("the floor")
}

pub(super) fn vault_keys() -> VaultKeys {
    let pk = project_key();
    VaultKeys {
        rpid: VAULT.to_owned(),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    }
}

pub(super) fn sealed_file(keys: &VaultKeys, path: &str, content: &[u8]) -> (Key, Sealed) {
    let key = keys.key_of(path, &IdentOf::NoId);
    let meta = FileMeta {
        path: path.to_owned(),
        stamp: Stamp {
            counter: 1,
            device: DeviceId::parse("abcdefgh").expect("a test device"),
        },
        base: None,
        size: content.len() as u64,
        blake3: B3::of(content),
        deflate: false,
        blob: None,
        ident: None,
        rule: RULE,
    };
    let sealed =
        kalem_sync_engine::vault::seal_file(keys, &key, &meta, content).expect("a test seal");
    (key, sealed)
}

pub(super) fn must<T>(result: Result<T, HostedError>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("a fixture parses: {error}"),
    }
}

fn descriptor(key: &Key, version: &str, body: &[u8]) -> String {
    serde_json::json!({
        "key": key.as_str(),
        "version": version,
        "size": body.len(),
        "hash": hex256(&part_hash(body)),
        "parts": 1,
        "modified": NOW,
    })
    .to_string()
}

#[test]
fn caps_carry_the_compiled_sizes() {
    let stub = Stub::start(|_| Answer::json(200, "{}"));
    let (remote, _) = bind_remote(&stub);
    assert_eq!(
        remote.caps(),
        Caps {
            needs_write_epoch: true,
            changes: true,
            current_on_412: true,
            hash_in_listing: true,
            conditions: Conditions::Honoured,
            single_put_max: SINGLE_PUT_MAX,
            part_size: PART_SIZE,
        }
    );
    assert_eq!(SINGLE_PUT_MAX, 67_108_864);
    assert_eq!(PART_SIZE, 16_777_216);
}

#[test]
fn list_sends_its_page_and_reads_it() {
    let key = fkey('b');
    let body = b"sealed-bytes";
    let page = serde_json::json!({
            "items": [serde_json::from_str::<serde_json::Value>(&descriptor(&key, "1043", body)).expect("json")],
            "next": serde_json::Value::Null,
            "cursor": "cursor-9",
        })
        .to_string();
    let stub = Stub::start(move |_| Answer::json(200, &page));
    let (mut remote, _) = bind_remote(&stub);
    let reply = remote
        .exec(&RemoteOp::List {
            prefix: kalem_sync_engine::remote::Prefix::F,
            after: None,
        })
        .expect("the stub answers");
    match reply {
        Reply::Listed {
            items,
            next,
            cursor,
        } => {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].key.as_str(), key.as_str());
            assert!(next.is_none());
            assert_eq!(
                cursor.map(|c| c.as_str().to_owned()),
                Some("cursor-9".to_owned())
            );
        }
        _ => panic!("a listing parses"),
    }
    let seen = stub.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "GET");
    assert_eq!(
        seen[0].path,
        format!("/v1/vaults/{VAULT}/objects?prefix=f%2F&limit=1000")
    );
    assert!(seen[0].header("authorization").is_some());
    assert!(seen[0].header("kalem-client").is_some());
}

#[test]
fn changes_sends_since_and_reads_the_feed() {
    let key = fkey('c');
    let feed = serde_json::json!({
            "changes": [serde_json::from_str::<serde_json::Value>(&descriptor(&key, "1044", b"sealed")).expect("json")],
            "cursor": "cursor-10",
            "more": false,
        })
        .to_string();
    let stub = Stub::start(move |_| Answer::json(200, &feed));
    let (mut remote, _) = bind_remote(&stub);
    let since = kalem_sync_engine::model::Cursor::new("cursor-9".to_owned());
    let reply = remote
        .exec(&RemoteOp::Changes {
            since: Some(since),
            prefix: kalem_sync_engine::remote::Prefix::F,
        })
        .expect("the stub answers");
    match reply {
        Reply::Changes { items, more, .. } => {
            assert_eq!(items.len(), 1);
            assert!(!more);
        }
        _ => panic!("a feed parses"),
    }
    let seen = stub.seen();
    assert_eq!(
        seen[0].path,
        format!("/v1/vaults/{VAULT}/changes?since=cursor-9&prefix=f%2F&limit=1000")
    );
}

#[test]
fn get_sends_no_conditions_and_verifies_the_hash() {
    let key = fkey('d');
    let body = b"sealed-object-bytes";
    let hash = hex256(&part_hash(body));
    let stub = Stub::start(move |_| {
        Answer::status(200)
            .header("ETag", "\"1045\"")
            .header("Kalem-Parts", "1")
            .header("Kalem-Hash", &hash)
            .body(body.to_vec())
    });
    let (mut remote, _) = bind_remote(&stub);
    let reply = remote
        .exec(&RemoteOp::Get { key: key.clone() })
        .expect("the stub answers");
    match reply {
        Reply::Object {
            version,
            parts,
            body,
        } => {
            assert_eq!(version.as_str(), "1045");
            assert_eq!(parts, 1);
            assert_eq!(body.bytes(), b"sealed-object-bytes");
        }
        _ => panic!("an object parses"),
    }
    let seen = stub.seen();
    assert_eq!(seen[0].method, "GET");
    assert_eq!(
        seen[0].path,
        format!("/v1/vaults/{VAULT}/o/{}", key.as_str())
    );
    assert_eq!(seen[0].header("if-none-match"), None);
    assert_eq!(seen[0].header("range"), None);
}

#[test]
fn put_sends_its_condition_and_hash() {
    let keys = vault_keys();
    let (key, sealed) = sealed_file(&keys, "scene.md", b"lanterns on the water");
    let answer = format!(
        "{{\"object\":{}}}",
        descriptor(&key, "1046", sealed.bytes())
    );
    let stub = Stub::start(move |_| Answer::json(201, &answer));
    let (mut remote, _) = bind_remote(&stub);
    let version = Version::new("1045".to_owned());
    let reply = remote
        .exec(&RemoteOp::Put {
            epoch: None,
            key: key.clone(),
            cond: Cond::IfMatch(version),
            body: sealed.clone(),
        })
        .expect("the stub answers");
    match reply {
        Reply::Stored { version, .. } => {
            assert_eq!(
                version.map(|v| v.as_str().to_owned()),
                Some("1046".to_owned())
            );
        }
        _ => panic!("a store parses"),
    }
    let seen = stub.seen();
    assert_eq!(seen[0].method, "PUT");
    assert_eq!(
        seen[0].path,
        format!("/v1/vaults/{VAULT}/o/{}", key.as_str())
    );
    assert_eq!(seen[0].header("if-match"), Some("\"1045\""));
    assert_eq!(
        seen[0].header("content-length"),
        Some(sealed.bytes().len().to_string().as_str())
    );
    assert_eq!(
        seen[0].header("kalem-hash"),
        Some(hex256(sealed.sha256()).as_str())
    );
    assert_eq!(seen[0].body, sealed.bytes());
}

#[test]
fn put_runs_the_clash_path_on_412() {
    let keys = vault_keys();
    let (key, sealed) = sealed_file(&keys, "scene.md", b"lanterns");
    let current = descriptor(&key, "1047", b"theirs-sealed");
    let stub = Stub::start(move |_| {
        Answer::json(
            412,
            &format!("{{\"error\":\"precondition_failed\",\"current\":{current}}}"),
        )
    });
    let (mut remote, _) = bind_remote(&stub);
    let reply = remote
        .exec(&RemoteOp::Put {
            epoch: None,
            key,
            cond: Cond::IfNoneMatchAny,
            body: sealed,
        })
        .expect("a 412 is an answer");
    match reply {
        Reply::Precondition { current } => match current {
            Current::Known(Some(listed)) => {
                assert_eq!(listed.version.as_str(), "1047");
            }
            _ => panic!("the current object crosses"),
        },
        _ => panic!("a 412 becomes a precondition"),
    }
}

#[test]
fn ranges_step_closed_spans() {
    let key = fkey('e');
    let part = vec![0x41u8; 100];
    let hash = hex256(&part_hash(&part));
    let stub = Stub::start(move |seen| {
        assert_eq!(seen.header("range"), Some("bytes=0-99"));
        Answer::status(206)
            .header("ETag", "\"1048\"")
            .header("Content-Range", "bytes 0-99/250")
            .header("Kalem-Parts", "2")
            .header("Kalem-Hash", &hash)
            .body(part.clone())
    });
    let (mut remote, _) = bind_remote(&stub);
    let reply = remote
        .exec(&RemoteOp::GetRange {
            key: key.clone(),
            start: 0,
            end: 99,
        })
        .expect("the stub answers");
    match reply {
        Reply::Range {
            version,
            total,
            parts,
            body,
            ..
        } => {
            assert_eq!(version.as_str(), "1048");
            assert_eq!(total, 250);
            assert_eq!(parts, 2);
            assert_eq!(body.bytes(), &[0x41u8; 100]);
        }
        _ => panic!("a range parses"),
    }
}

#[test]
fn a_clipped_span_reads() {
    let key = fkey('e');
    let part = vec![0x41u8; 50];
    let hash = hex256(&part_hash(&part));
    let stub = Stub::start(move |seen| {
        assert_eq!(seen.header("range"), Some("bytes=0-99"));
        Answer::status(206)
            .header("ETag", "\"1048\"")
            .header("Content-Range", "bytes 0-49/50")
            .header("Kalem-Parts", "1")
            .header("Kalem-Hash", &hash)
            .body(part.clone())
    });
    let (mut remote, _) = bind_remote(&stub);
    let reply = remote
        .exec(&RemoteOp::GetRange {
            key: key.clone(),
            start: 0,
            end: 99,
        })
        .expect("a clipped span reads");
    match reply {
        Reply::Range {
            version,
            total,
            body,
            ..
        } => {
            assert_eq!(version.as_str(), "1048");
            assert_eq!(total, 50);
            assert_eq!(body.bytes(), &[0x41u8; 50]);
        }
        _ => panic!("a clipped span reads"),
    }
}

#[test]
fn control_page_len_zero_drops_the_feed_page() {
    let key = fkey('c');
    let feed = serde_json::json!({
            "changes": [serde_json::from_str::<serde_json::Value>(&descriptor(&key, "1044", b"sealed")).expect("json")],
            "cursor": "cursor-10",
            "more": true,
        })
        .to_string();
    let page = serde_json::json!({
            "items": [serde_json::from_str::<serde_json::Value>(&descriptor(&key, "1044", b"sealed")).expect("json")],
            "next": serde_json::Value::Null,
            "cursor": "cursor-9",
        })
        .to_string();
    let stub = Stub::start(move |seen| {
        if seen.path.contains("/changes?") {
            Answer::json(200, &feed)
        } else {
            Answer::json(200, &page)
        }
    });
    let (mut remote, _) = bind_remote(&stub);
    remote.control_page_len(0);
    let reply = remote
        .exec(&RemoteOp::Changes {
            since: None,
            prefix: kalem_sync_engine::remote::Prefix::F,
        })
        .expect("the stub answers");
    match reply {
        Reply::Changes { items, more, .. } => {
            assert!(items.is_empty(), "the feed returns nothing");
            assert!(more, "the feed still advances");
        }
        _ => panic!("a feed parses"),
    }
    let reply = remote
        .exec(&RemoteOp::List {
            prefix: kalem_sync_engine::remote::Prefix::F,
            after: None,
        })
        .expect("the stub answers");
    match reply {
        Reply::Listed { items, .. } => {
            assert_eq!(items.len(), 1, "listings treat zero as one");
        }
        _ => panic!("a listing parses"),
    }
    let seen = stub.seen();
    for arrival in &seen {
        assert!(
            arrival.path.ends_with("limit=1"),
            "the control sends the minimum page"
        );
    }
}

#[test]
fn a_mismatched_span_refuses() {
    let key = fkey('f');
    let stub = Stub::start(|_| {
        Answer::status(206)
            .header("ETag", "\"1048\"")
            .header("Content-Range", "bytes 100-199/250")
            .header("Kalem-Parts", "2")
            .header(
                "Kalem-Hash",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            )
            .body(vec![0x41u8; 100])
    });
    let (mut remote, _) = bind_remote(&stub);
    let err = match remote.exec(&RemoteOp::GetRange {
        key,
        start: 0,
        end: 99,
    }) {
        Err(error) => error,
        Ok(_) => panic!("another span refuses"),
    };
    assert_eq!(err, Fault::Refused(206));
}

#[test]
fn uploads_create_part_complete_and_abort() {
    let key = fkey('g');
    let key_text = key.as_str().to_owned();
    let bodies = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let worker = Arc::clone(&bodies);
    let stub = Stub::start(move |seen| {
        worker
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(seen.body.clone());
        if seen.method == "POST" && seen.path.ends_with("/uploads") {
            return Answer::json(201, r#"{"upload":"ab12cd34","partSize":16777216}"#);
        }
        if seen.method == "PUT" {
            return Answer::json(200, r#"{"n":1}"#);
        }
        if seen.path.ends_with("/complete") {
            let object = serde_json::json!({
                "key": key_text,
                "version": "1049",
                "size": 100u64,
                "hash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "parts": 2u32,
                "modified": NOW,
            });
            return Answer::json(200, &serde_json::json!({ "object": object }).to_string());
        }
        Answer::status(204)
    });
    let (mut remote, _) = bind_remote(&stub);
    let create = remote
        .exec(&RemoteOp::UploadCreate {
            epoch: None,
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            size: 20_000_000,
            parts: 2,
            hash: [0xabu8; 32],
        })
        .expect("the stub answers");
    match create {
        Reply::UploadCreated { upload, part_size } => {
            assert_eq!(upload, "ab12cd34");
            assert_eq!(part_size, 16_777_216);
        }
        _ => panic!("a create parses"),
    }
    let part = remote
        .exec(&RemoteOp::UploadPart {
            epoch: None,
            upload: "ab12cd34".to_owned(),
            n: 1,
            body: Body::inline(vec![0x42u8; 100]),
            hash: [0xabu8; 32],
        })
        .expect("the stub answers");
    assert!(matches!(part, Reply::PartStored { n: 1 }));
    let complete = remote
        .exec(&RemoteOp::UploadComplete {
            epoch: None,
            upload: "ab12cd34".to_owned(),
        })
        .expect("the stub answers");
    match complete {
        Reply::Stored { version, .. } => {
            assert_eq!(
                version.map(|v| v.as_str().to_owned()),
                Some("1049".to_owned())
            );
        }
        _ => panic!("a complete parses as a PUT"),
    }
    let abort = remote
        .exec(&RemoteOp::UploadAbort {
            upload: "ab12cd34".to_owned(),
        })
        .expect("the stub answers");
    assert!(matches!(abort, Reply::Aborted));
    let seen = stub.seen();
    assert_eq!(seen.len(), 4);
    assert_eq!(seen[0].method, "POST");
    assert!(seen[0].path.ends_with("/uploads"));
    let created: serde_json::Value =
        serde_json::from_slice(&seen[0].body).expect("the create body is JSON");
    assert_eq!(created["ifNoneMatch"], "*");
    assert_eq!(created["size"], 20_000_000u64);
    assert_eq!(seen[1].method, "PUT");
    assert!(seen[1].path.ends_with("/uploads/ab12cd34/1"));
    assert_eq!(seen[2].method, "POST");
    assert!(seen[2].path.ends_with("/uploads/ab12cd34/complete"));
    assert_eq!(seen[3].method, "DELETE");
    assert!(seen[3].path.ends_with("/uploads/ab12cd34"));
}

#[test]
fn create_carries_a_changed_part_size_raw() {
    let key = fkey('h');
    let stub = Stub::start(move |_| Answer::json(201, r#"{"upload":"u9","partSize":1}"#));
    let (mut remote, _) = bind_remote(&stub);
    let reply = remote
        .exec(&RemoteOp::UploadCreate {
            epoch: None,
            key,
            cond: Cond::IfNoneMatchAny,
            size: 70_000_000,
            parts: 5,
            hash: [0xabu8; 32],
        })
        .expect("the stub answers");
    match reply {
        Reply::UploadCreated { upload, part_size } => {
            assert_eq!(upload, "u9");
            assert_eq!(part_size, 1);
        }
        _ => panic!("a create parses"),
    }
}

#[test]
fn create_runs_the_clash_path_on_412() {
    let key = fkey('i');
    let current = descriptor(&key, "1050", b"theirs");
    let stub = Stub::start(move |_| {
        Answer::json(
            412,
            &format!("{{\"error\":\"precondition_failed\",\"current\":{current}}}"),
        )
    });
    let (mut remote, _) = bind_remote(&stub);
    let reply = remote
        .exec(&RemoteOp::UploadCreate {
            epoch: None,
            key,
            cond: Cond::IfNoneMatchAny,
            size: 70_000_000,
            parts: 5,
            hash: [0xabu8; 32],
        })
        .expect("a 412 is an answer");
    assert!(matches!(
        reply,
        Reply::Precondition {
            current: Current::Known(_)
        }
    ));
}

#[test]
fn exec_sends_through_the_raw_send_even_stopped() {
    use kalem_sync_engine::hosted::StopKind;
    let key = fkey('j');
    let hash = hex256(&part_hash(b"ping"));
    let stub = Stub::start(move |_| {
        Answer::status(200)
            .header("ETag", "\"1\"")
            .header("Kalem-Parts", "1")
            .header("Kalem-Hash", &hash)
            .body(b"ping".to_vec())
    });
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    gov.lock().set_stop(StopKind::Unauthorized);
    let (mut remote, _) = remote_on(&stub, &gov);
    let reply = remote
        .exec(&RemoteOp::Get { key })
        .expect("exec never refuses");
    assert!(matches!(reply, Reply::Object { .. }));
    assert_eq!(stub.seen().len(), 1);
    assert_eq!(gov.lock().day_used(Millis::from_u64(NOW)), 0);
}

pub(super) fn canned(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Response {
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
fn facts_translate_as_facts() {
    let res = canned(200, &[], b"");
    let now = Millis::from_u64(NOW);
    assert_eq!(
        fault_of(HostedError::NotFound, &res, wall(now)),
        Fault::NotFound
    );
    assert_eq!(
        fault_of(HostedError::CursorExpired, &res, wall(now)),
        Fault::CursorExpired
    );
    assert_eq!(
        fault_of(HostedError::UploadExpired, &res, wall(now)),
        Fault::UploadExpired
    );
    assert_eq!(
        fault_of(HostedError::HashMismatch, &res, wall(now)),
        Fault::HashMismatch
    );
    assert_eq!(
        fault_of(
            HostedError::Edge {
                status: 503,
                retry_after: None
            },
            &res,
            wall(now)
        ),
        Fault::Edge
    );
    assert_eq!(
        fault_of(
            HostedError::Busy {
                retry_after: Some(7)
            },
            &res,
            wall(now)
        ),
        Fault::Busy {
            retry_after: Some(7)
        }
    );
    assert_eq!(
        fault_of(
            HostedError::NoResend {
                status: 413,
                max: Some(100)
            },
            &res,
            wall(now)
        ),
        Fault::NoResend {
            status: 413,
            max: Some(100)
        }
    );
    assert_eq!(
        fault_of(HostedError::Refused(500), &res, wall(now)),
        Fault::Refused(500)
    );
}

#[test]
fn stops_and_quotas_translate_by_kind() {
    use kalem_sync_engine::hosted::{BudgetScope, QuotaKind, StopKind};
    let res = canned(200, &[], b"");
    let now = Millis::from_u64(NOW);
    for kind in [
        StopKind::Unauthorized,
        StopKind::ClientTooOld,
        StopKind::ReadOnly,
        StopKind::Held,
    ] {
        assert_eq!(
            fault_of(HostedError::Stop(kind), &res, wall(now)),
            Fault::Stop(kind),
            "{kind:?}"
        );
    }
    for kind in [QuotaKind::Storage, QuotaKind::Objects, QuotaKind::Vaults] {
        assert_eq!(
            fault_of(HostedError::Quota(kind), &res, wall(now)),
            Fault::Quota(kind),
            "{kind:?}"
        );
    }
    let _ = BudgetScope::Reads;
}

#[test]
fn budget_until_converts_with_date() {
    use kalem_sync_engine::hosted::BudgetScope;
    let res = canned(429, &[("Date", "Tue, 05 Jan 2027 12:00:00 GMT")], b"");
    let now = Millis::from_u64(1799150400000 - 3600 * 1000);
    let fault = fault_of(
        HostedError::Budget {
            scope: BudgetScope::Writes,
            until: Some(Millis::from_u64(1799150400000 + 3600 * 1000)),
            key: None,
            retry_after: Some(60),
        },
        &res,
        wall(now),
    );
    assert_eq!(
        fault,
        Fault::Budget {
            scope: BudgetScope::Writes,
            wait: kalem_sync_engine::remote::BudgetWait::For(3_600_000),
        }
    );
}

#[test]
fn t_fix1_a_file_pause_holds_only_for_the_requests_own_key() {
    use kalem_sync_engine::hist::HistoryKey;
    use kalem_sync_engine::hosted::BudgetScope;
    use kalem_sync_engine::model::{DeviceId, ProofEpoch};
    use kalem_sync_engine::remote::{Body, BudgetWait, Prefix};

    const DATE: &str = "Tue, 05 Jan 2027 12:00:00 GMT";
    const DATE_MS: u64 = 1_799_150_400_000;
    const TWO_H: u64 = 7_200_000;

    let file_key = Key::parse_remote("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let blob_key = Key::parse_remote("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let other_key = Key::parse_remote("f/baaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let hkey = HistoryKey::new(DeviceId::parse("dbbbbbbb").unwrap(), 1).unwrap();
    let seg_key = Key::parse_remote(&hkey.wire_key()).unwrap();
    let epoch = ProofEpoch::parse("epoch-1");
    let (_, sealed) = sealed_file(&vault_keys(), "manuscript/a.md", b"sealed-body");

    let run = |op: RemoteOp, body_json: String| {
        let stub = Stub::start(move |_| {
            Answer::status(429)
                .header("Date", DATE)
                .header("Content-Type", "application/json")
                .body(body_json.as_bytes().to_vec())
        });
        let (mut remote, _) = bind_remote(&stub);
        remote.exec_proven(&op)
    };
    let pause_json = |named: Option<&str>| match named {
        Some(k) => format!(
            r#"{{"error":"budget","scope":"file","until":{},"key":"{k}"}}"#,
            DATE_MS + TWO_H
        ),
        None => format!(
            r#"{{"error":"budget","scope":"file","until":{}}}"#,
            DATE_MS + TWO_H
        ),
    };

    let keyed_cases: Vec<(&str, RemoteOp, Key)> = vec![
        (
            "Get(f)",
            RemoteOp::Get {
                key: file_key.clone(),
            },
            file_key.clone(),
        ),
        (
            "Get(b)",
            RemoteOp::Get {
                key: blob_key.clone(),
            },
            blob_key.clone(),
        ),
        (
            "Get(h)",
            RemoteOp::Get {
                key: seg_key.clone(),
            },
            seg_key.clone(),
        ),
        (
            "GetRange",
            RemoteOp::GetRange {
                key: blob_key.clone(),
                start: 0,
                end: 9,
            },
            blob_key.clone(),
        ),
        (
            "Put",
            RemoteOp::Put {
                epoch: epoch.clone(),
                key: file_key.clone(),
                cond: Cond::IfNoneMatchAny,
                body: sealed.clone(),
            },
            file_key.clone(),
        ),
        (
            "HistoryBlobCreate",
            RemoteOp::HistoryBlobCreate {
                epoch: epoch.clone(),
                key: blob_key.clone(),
                body: sealed.clone(),
            },
            blob_key.clone(),
        ),
        (
            "HistoryAppend",
            RemoteOp::HistoryAppend {
                epoch: epoch.clone(),
                key: hkey,
                tip: None,
                parent: None,
                body: sealed.clone(),
            },
            seg_key.clone(),
        ),
        (
            "UploadCreate",
            RemoteOp::UploadCreate {
                epoch: epoch.clone(),
                key: file_key.clone(),
                cond: Cond::IfNoneMatchAny,
                size: 100,
                parts: 2,
                hash: [7u8; 32],
            },
            file_key.clone(),
        ),
    ];

    for (label, op, own) in keyed_cases {
        let own_res = run(op.clone(), pause_json(Some(own.as_str())));
        assert!(
            own_res.result
                == Err(Fault::Budget {
                    scope: BudgetScope::File,
                    wait: BudgetWait::For(TWO_H),
                }),
            "{label}: own key keeps 2h wait"
        );
        assert!(
            own_res.budget_key.as_ref() == Some(&own),
            "{label}: carries own key"
        );

        let foreign_res = run(op.clone(), pause_json(Some(other_key.as_str())));
        assert!(
            foreign_res.result
                == Err(Fault::Budget {
                    scope: BudgetScope::File,
                    wait: BudgetWait::Unusable,
                }),
            "{label}: foreign key drops wait to Unusable"
        );
        assert!(
            foreign_res.budget_key.is_none(),
            "{label}: foreign drops budget_key"
        );

        let keyless_res = run(op, pause_json(None));
        assert!(
            keyless_res.result == Err(Fault::Refused(429)),
            "{label}: File pause with no key backs off on lane"
        );
    }

    let upload_cases = [
        (
            "UploadPart",
            RemoteOp::UploadPart {
                epoch: epoch.clone(),
                upload: "up-1".to_owned(),
                n: 1,
                body: Body::inline(vec![1u8; 16]),
                hash: [3u8; 32],
            },
        ),
        (
            "UploadComplete",
            RemoteOp::UploadComplete {
                epoch,
                upload: "up-1".to_owned(),
            },
        ),
    ];
    for (label, op) in upload_cases {
        let res = run(op.clone(), pause_json(Some(other_key.as_str())));
        assert!(
            res.result
                == Err(Fault::Budget {
                    scope: BudgetScope::File,
                    wait: BudgetWait::For(TWO_H),
                }),
            "{label}: carries wait to engine judgment"
        );
        assert!(
            res.budget_key.as_ref() == Some(&other_key),
            "{label}: carries named key to engine judgment"
        );
        let keyless_res = run(op, pause_json(None));
        assert!(
            keyless_res.result == Err(Fault::Refused(429)),
            "{label}: File pause with no key backs off on lane"
        );
    }

    let keyless_ops = [
        (
            "List",
            RemoteOp::List {
                prefix: Prefix::All,
                after: None,
            },
        ),
        (
            "Changes",
            RemoteOp::Changes {
                since: None,
                prefix: Prefix::All,
            },
        ),
        (
            "UploadAbort",
            RemoteOp::UploadAbort {
                upload: "up-1".to_owned(),
            },
        ),
    ];
    for (label, op) in keyless_ops {
        for named in [Some(other_key.as_str()), None] {
            let res = run(op.clone(), pause_json(named));
            assert!(
                res.result == Err(Fault::Refused(429)),
                "{label} (named={named:?}): keyless File pause backs off on lane"
            );
            assert!(res.budget_key.is_none());
        }
    }
}

#[test]
fn t_fix2_c1_multipart_and_cleanup_file_pauses_through_adapter() {
    use crate::core::model::NodeKind;
    use crate::core::project::Project;
    use crate::sync::worker::fresh_state;
    use crate::sync::{Driver, Next};
    use kalem_sync_engine::engine::Binding;
    use kalem_sync_engine::gov::Policy;
    use kalem_sync_engine::hosted::objects::VAULT_EPOCH_HEADER;
    use kalem_sync_engine::model::DeviceId;
    use kalem_sync_engine::plan::Config;
    use kalem_sync_engine::remote::{Caps, Conditions, RemoteExec};
    use std::sync::atomic::{AtomicUsize, Ordering};

    const DATE: &str = "Tue, 05 Jan 2027 12:00:00 GMT";
    const DATE_MS: u64 = 1_799_150_400_000;
    const TWO_H: u64 = 7_200_000;
    let foreign = fkey('z');
    let caps = Caps {
        needs_write_epoch: true,
        changes: true,
        current_on_412: true,
        hash_in_listing: true,
        conditions: Conditions::Honoured,
        single_put_max: 400,
        part_size: 100,
    };
    let make_cfg = |blob_threshold: u64| {
        Config::new(
            1,
            String::from("t-fix2"),
            crate::core::project::syncapply::in_scope,
            crate::sync::id_line_ident,
            blob_threshold,
            None,
        )
    };
    let make_incompressible = |len: usize| -> String {
        let mut seed: u32 = 0x2545_f491;
        (0..len)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                char::from(b'!' + u8::try_from(seed % 94).unwrap())
            })
            .collect()
    };

    for reserve in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(dir.path(), "Kitab").unwrap();
        let parent = project.binder_tree().unwrap().manuscript.id.clone();
        let scene = project
            .node_create(&parent, NodeKind::Doc, "Big", None, None)
            .unwrap();
        let read = project.doc_read(&scene.id).unwrap();
        project
            .doc_write(&scene.id, &make_incompressible(600), &read.hash)
            .unwrap();
        project.close().unwrap();

        let abort_calls = Arc::new(AtomicUsize::new(0));
        let abort_calls_in = abort_calls.clone();
        let foreign_str = foreign.as_str().to_owned();
        let stub = Stub::start(move |req| {
            if req.method == "GET" && req.path.contains("/objects") {
                return Answer::status(200)
                    .header(VAULT_EPOCH_HEADER, "ep-1")
                    .header("Content-Type", "application/json")
                    .body(br#"{"items":[],"next":null,"cursor":"1"}"#.to_vec());
            }
            if req.method == "GET" && req.path.contains("/changes") {
                return Answer::status(200)
                    .header(VAULT_EPOCH_HEADER, "ep-1")
                    .header("Content-Type", "application/json")
                    .body(br#"{"cursor":"1","more":false,"changes":[]}"#.to_vec());
            }
            if req.method == "PUT" && req.path.contains("/o/") {
                let key = req.path.split("/o/").nth(1).unwrap();
                let hash = req.header("kalem-hash").unwrap_or("");
                let size = req.body.len();
                return Answer::status(201)
                    .header(VAULT_EPOCH_HEADER, "ep-1")
                    .header("Content-Type", "application/json")
                    .body(
                        format!(
                            r#"{{"object":{{"key":"{key}","version":"v1","size":{size},"parts":1,"hash":"{hash}","modified":1}}}}"#
                        )
                        .into_bytes(),
                    );
            }
            if req.method == "POST" && req.path.ends_with("/uploads") {
                return Answer::status(201)
                    .header(VAULT_EPOCH_HEADER, "ep-2")
                    .header("Content-Type", "application/json")
                    .body(br#"{"upload":"up-stale","partSize":100}"#.to_vec());
            }
            if req.method == "DELETE" && req.path.ends_with("/uploads/up-stale") {
                let attempt = abort_calls_in.fetch_add(1, Ordering::SeqCst);
                if reserve {
                    let answer = |resource| {
                        Answer::json(
                            429,
                            &format!(r#"{{"error":"history_reserve","resource":"{resource}"}}"#),
                        )
                        .header("Date", DATE)
                        .header(VAULT_EPOCH_HEADER, "ep-2")
                    };
                    return match attempt {
                        0 | 2 => answer("bytes"),
                        1 => answer("writes").header("Retry-After", "2"),
                        3 => answer("writes").header("Retry-After", "20"),
                        4 => answer("bytes").header("Retry-After", "7200"),
                        5 => Answer::status(204).header(VAULT_EPOCH_HEADER, "ep-2"),
                        _ => panic!("a completed abort must not repeat"),
                    };
                }
                return Answer::status(429)
                    .header("Date", DATE)
                    .header(VAULT_EPOCH_HEADER, "ep-2")
                    .header("Content-Type", "application/json")
                    .body(
                        format!(
                            r#"{{"error":"budget","scope":"file","until":{},"key":"{foreign_str}"}}"#,
                            DATE_MS + TWO_H
                        )
                        .into_bytes(),
                    );
            }
            panic!("unexpected request: {} {}", req.method, req.path);
        });

        let mut now = Millis::from_u64(NOW);
        let gov = SharedGovernor::with_policy(Policy::Hosted);
        let (mut remote, _) = remote_on(&stub, &gov);
        let mut driver = Driver::open_split_at(
            dir.path(),
            fresh_state(DeviceId::parse("daaaaaaa").unwrap()),
            0,
            vault_keys(),
            Binding {
                remote_project_id: None,
                first_sync: true,
            },
            make_cfg(1_000_000),
            caps,
            gov.clone(),
            |_, _| Ok(()),
            0x7b,
        )
        .expect("driver");

        let mut checked = false;
        let mut delays = Vec::new();
        for _ in 0..40 {
            match driver.next(now) {
                Next::Remote(op) => {
                    let is_abort = matches!(op, RemoteOp::UploadAbort { .. });
                    let raw = remote.exec_proven(&op);
                    driver.finish_proven(now, raw);
                    if is_abort {
                        if reserve && abort_calls.load(Ordering::SeqCst) == 6 {
                            assert!(matches!(driver.next(now), Next::Wait(None)));
                            checked = true;
                            break;
                        }
                        let Next::Wait(Some(wake)) = driver.next(now) else {
                            panic!("cleanup abort must wait after a pause");
                        };
                        assert!(wake > now, "wake must be strictly in the future");
                        let before = Millis::from_u64(wake.as_u64() - 1);
                        assert!(
                            matches!(driver.next(before), Next::Wait(Some(w)) if w == wake),
                            "no resend before the backoff wake"
                        );
                        delays.push(wake.as_u64() - now.as_u64());
                        assert_eq!(abort_calls.load(Ordering::SeqCst), delays.len());
                        if !reserve {
                            checked = true;
                            break;
                        }
                        now = wake;
                    }
                }
                Next::Wait(Some(until)) => {
                    now = Millis::from_u64(until.as_u64().max(now.as_u64() + 1));
                }
                Next::Wait(None) | Next::Ask(_) => panic!("unexpected driver stop"),
            }
        }
        assert!(checked, "never finished the EpochCleanup UploadAbort check");
        if reserve {
            assert_eq!(delays, [2_000, 4_000, 8_000, 20_000, 3_600_000]);
        }
    }

    for (is_blob, target_step, matching) in [
        (false, "part", false),
        (false, "complete", false),
        (false, "part", true),
        (true, "part", false),
        (true, "complete", false),
        (true, "complete", true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(dir.path(), "Kitab").unwrap();
        if is_blob {
            std::fs::create_dir_all(dir.path().join("research")).unwrap();
            let mut bytes = Vec::with_capacity(70_000);
            let mut seed: u32 = 0x1357_9bdf;
            for _ in 0..70_000 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                bytes.push((seed & 0xff) as u8);
            }
            std::fs::write(dir.path().join("research/photo.bin"), &bytes).unwrap();
        } else {
            let parent = project.binder_tree().unwrap().manuscript.id.clone();
            let scene = project
                .node_create(&parent, NodeKind::Doc, "Big", None, None)
                .unwrap();
            let read = project.doc_read(&scene.id).unwrap();
            project
                .doc_write(&scene.id, &make_incompressible(600), &read.hash)
                .unwrap();
        }
        project.close().unwrap();

        let part_size = if is_blob { 32_768 } else { 100 };
        let single_put_max = if is_blob { 65_536 } else { 400 };
        let case_caps = Caps {
            single_put_max,
            part_size,
            ..caps
        };

        let target_key = Arc::new(Mutex::new(None::<Key>));
        let target_key_in = target_key.clone();
        let foreign_str = foreign.as_str().to_owned();
        let stub = Stub::start(move |req| {
            if req.method == "GET" && req.path.contains("/objects") {
                return Answer::status(200)
                    .header(VAULT_EPOCH_HEADER, "ep-1")
                    .header("Content-Type", "application/json")
                    .body(br#"{"items":[],"next":null,"cursor":"1"}"#.to_vec());
            }
            if req.method == "GET" && req.path.contains("/changes") {
                return Answer::status(200)
                    .header(VAULT_EPOCH_HEADER, "ep-1")
                    .header("Content-Type", "application/json")
                    .body(br#"{"cursor":"1","more":false,"changes":[]}"#.to_vec());
            }
            if req.method == "PUT" && req.path.contains("/o/") {
                let key = req.path.split("/o/").nth(1).unwrap();
                let hash = req.header("kalem-hash").unwrap_or("");
                let size = req.body.len();
                return Answer::status(201)
                    .header(VAULT_EPOCH_HEADER, "ep-1")
                    .header("Content-Type", "application/json")
                    .body(
                        format!(
                            r#"{{"object":{{"key":"{key}","version":"v1","size":{size},"parts":1,"hash":"{hash}","modified":1}}}}"#
                        )
                        .into_bytes(),
                    );
            }
            if req.method == "POST" && req.path.ends_with("/uploads") {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&req.body)
                    && let Some(k) = v.get("key").and_then(|s| s.as_str())
                    && let Some(parsed) = Key::parse_remote(k)
                {
                    *target_key_in.lock().unwrap() = Some(parsed);
                }
                return Answer::status(201)
                    .header(VAULT_EPOCH_HEADER, "ep-1")
                    .header("Content-Type", "application/json")
                    .body(format!(r#"{{"upload":"up-99","partSize":{part_size}}}"#).into_bytes());
            }
            if req.method == "PUT" && req.path.contains("/uploads/up-99/") {
                if target_step == "part" {
                    let named = if matching {
                        target_key_in
                            .lock()
                            .unwrap()
                            .as_ref()
                            .expect("key")
                            .as_str()
                            .to_owned()
                    } else {
                        foreign_str.clone()
                    };
                    return Answer::status(429)
                        .header("Date", DATE)
                        .header(VAULT_EPOCH_HEADER, "ep-1")
                        .header("Content-Type", "application/json")
                        .body(
                            format!(
                                r#"{{"error":"budget","scope":"file","until":{},"key":"{named}"}}"#,
                                DATE_MS + TWO_H
                            )
                            .into_bytes(),
                        );
                }
                let n: u32 = req.path.rsplit('/').next().unwrap().parse().unwrap();
                return Answer::status(200)
                    .header(VAULT_EPOCH_HEADER, "ep-1")
                    .header("Content-Type", "application/json")
                    .body(format!(r#"{{"n":{n}}}"#).into_bytes());
            }
            if req.method == "POST" && req.path.ends_with("/uploads/up-99/complete") {
                let named = if matching {
                    target_key_in
                        .lock()
                        .unwrap()
                        .as_ref()
                        .expect("key")
                        .as_str()
                        .to_owned()
                } else {
                    foreign_str.clone()
                };
                return Answer::status(429)
                    .header("Date", DATE)
                    .header(VAULT_EPOCH_HEADER, "ep-1")
                    .header("Content-Type", "application/json")
                    .body(
                        format!(
                            r#"{{"error":"budget","scope":"file","until":{},"key":"{named}"}}"#,
                            DATE_MS + TWO_H
                        )
                        .into_bytes(),
                    );
            }
            panic!("unexpected request: {} {}", req.method, req.path);
        });

        let mut now = Millis::from_u64(NOW);
        let gov = SharedGovernor::with_policy(Policy::Hosted);
        let (mut remote, _) = remote_on(&stub, &gov);
        let mut driver = Driver::open_split_at(
            dir.path(),
            fresh_state(DeviceId::parse("daaaaaaa").unwrap()),
            0,
            vault_keys(),
            Binding {
                remote_project_id: None,
                first_sync: true,
            },
            make_cfg(if is_blob { 500 } else { 1_000_000 }),
            case_caps,
            gov.clone(),
            |_, _| Ok(()),
            0x7b,
        )
        .expect("driver");

        let mut hit = false;
        for _ in 0..80 {
            match driver.next(now) {
                Next::Remote(op) => {
                    let is_checked = (target_step == "part"
                        && matches!(op, RemoteOp::UploadPart { .. }))
                        || (target_step == "complete"
                            && matches!(op, RemoteOp::UploadComplete { .. }));
                    let raw = remote.exec_proven(&op);
                    driver.finish_proven(now, raw);
                    if is_checked {
                        let created_key = target_key
                            .lock()
                            .unwrap()
                            .clone()
                            .expect("upload create saw key");
                        if is_blob {
                            assert!(created_key.is_blob(), "blob upload targets b/ key");
                        } else {
                            assert!(created_key.is_file(), "pointer upload targets f/ key");
                        }
                        let Next::Wait(Some(wake)) = driver.next(now) else {
                            panic!("expected wait after File pause");
                        };
                        let waited = wake.as_u64() - now.as_u64();
                        if matching {
                            assert_eq!(
                                waited, TWO_H,
                                "is_blob={is_blob} step={target_step}: matching key holds 2h"
                            );
                        } else {
                            assert_eq!(
                                waited, 2_000,
                                "is_blob={is_blob} step={target_step}: foreign key takes 2s fallback, not 2h"
                            );
                        }
                        hit = true;
                        break;
                    }
                }
                Next::Wait(Some(until)) => {
                    now = Millis::from_u64(until.as_u64().max(now.as_u64() + 1));
                }
                Next::Wait(None) | Next::Ask(_) => panic!("unexpected driver stop"),
            }
        }
        assert!(
            hit,
            "never hit is_blob={is_blob} step={target_step} matching={matching}"
        );
    }
}

#[test]
fn budget_without_a_date_falls_back_to_retry_after() {
    use kalem_sync_engine::hosted::BudgetScope;
    let res = canned(429, &[("Retry-After", "3600")], b"");
    let now = Millis::from_u64(NOW);
    let fault = fault_of(
        HostedError::Budget {
            scope: BudgetScope::Writes,
            until: Some(Millis::from_u64(NOW + 999_999_999)),
            key: None,
            retry_after: Some(3600),
        },
        &res,
        wall(now),
    );
    assert_eq!(
        fault,
        Fault::Budget {
            scope: BudgetScope::Writes,
            wait: kalem_sync_engine::remote::BudgetWait::For(3_600_000),
        }
    );
    let fault = fault_of(
        HostedError::Budget {
            scope: BudgetScope::Reads,
            until: None,
            key: None,
            retry_after: Some(3600),
        },
        &res,
        wall(now),
    );
    assert_eq!(
        fault,
        Fault::Budget {
            scope: BudgetScope::Reads,
            wait: kalem_sync_engine::remote::BudgetWait::For(3_600_000),
        }
    );
}

#[test]
fn budget_without_a_date_or_wait_holds_degenerately() {
    use kalem_sync_engine::hosted::BudgetScope;
    let res = canned(429, &[], b"");
    let now = Millis::from_u64(NOW);
    let fault = fault_of(
        HostedError::Budget {
            scope: BudgetScope::Reads,
            until: None,
            key: None,
            retry_after: None,
        },
        &res,
        wall(now),
    );
    assert_eq!(
        fault,
        Fault::Budget {
            scope: BudgetScope::Reads,
            wait: kalem_sync_engine::remote::BudgetWait::Unusable,
        }
    );
    let fault = fault_of(
        HostedError::Budget {
            scope: BudgetScope::Large,
            until: Some(Millis::from_u64(NOW + 1000)),
            key: None,
            retry_after: None,
        },
        &res,
        wall(now),
    );
    assert_eq!(
        fault,
        Fault::Budget {
            scope: BudgetScope::Large,
            wait: kalem_sync_engine::remote::BudgetWait::For(1_000),
        }
    );
}

#[test]
fn the_budget_key_drops_at_translation() {
    use kalem_sync_engine::hosted::BudgetScope;
    let res = canned(
        429,
        &[
            ("Date", "Tue, 05 Jan 2027 12:00:00 GMT"),
            ("Retry-After", "60"),
        ],
        b"",
    );
    let fault = fault_of(
        HostedError::Budget {
            scope: BudgetScope::File,
            until: Some(Millis::from_u64(1799150400000)),
            key: Some(fkey('k')),
            retry_after: Some(60),
        },
        &res,
        wall(Millis::from_u64(1799150400000)),
    );
    assert!(matches!(
        fault,
        Fault::Budget {
            scope: BudgetScope::File,
            ..
        }
    ));
}

#[test]
fn impossible_answers_back_off_never_corrupt() {
    let res = canned(200, &[], b"");
    let now = Millis::from_u64(NOW);
    assert_eq!(
        fault_of(
            HostedError::Precondition {
                current: Current::Unknown
            },
            &res,
            wall(now)
        ),
        Fault::Refused(412)
    );
    assert_eq!(
        fault_of(
            HostedError::Flow {
                status: 409,
                code: "login_taken".to_owned(),
                body: Vec::new(),
            },
            &res,
            wall(now)
        ),
        Fault::Refused(409)
    );
}

#[test]
fn bodyless_answers_lose_without_asserting() {
    let res = canned(200, &[], b"");
    let now = Millis::from_u64(NOW);
    assert_eq!(
        fault_of(HostedError::NoJsonBody { status: 500 }, &res, wall(now)),
        Fault::UnusableResponse
    );
    assert_eq!(
        fault_of(HostedError::NoJsonBody { status: 401 }, &res, wall(now)),
        Fault::UnusableResponse
    );
}

#[test]
fn stub_negatives_fail_or_map_as_the_edge() {
    let key = fkey('l');
    let stub = Stub::start(|_| {
        Answer::status(200)
            .header("ETag", "1045")
            .header("Kalem-Parts", "1")
            .header(
                "Kalem-Hash",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            )
            .body(b"sealed".to_vec())
    });
    let (mut remote, _) = bind_remote(&stub);
    let err = match remote.exec(&RemoteOp::Get { key: key.clone() }) {
        Err(error) => error,
        Ok(_) => panic!("an unquoted ETag refuses"),
    };
    assert_eq!(err, Fault::Refused(200));
    let keys = vault_keys();
    let (pkey, sealed) = sealed_file(&keys, "scene.md", b"lanterns");
    let stub = Stub::start(|_| Answer::json(412, r#"{"error":"precondition_failed"}"#));
    let (mut remote, _) = bind_remote(&stub);
    let reply = remote
        .exec(&RemoteOp::Put {
            epoch: None,
            key: pkey,
            cond: Cond::IfNoneMatchAny,
            body: sealed,
        })
        .expect("a 412 is an answer");
    assert!(matches!(
        reply,
        Reply::Precondition {
            current: Current::Unknown
        }
    ));
    let stub = Stub::start(|_| {
        Answer::status(200)
            .header("ETag", "\"1045\"")
            .header("Kalem-Parts", "1")
            .header(
                "Kalem-Hash",
                "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            )
            .body(b"sealed".to_vec())
    });
    let (mut remote, _) = bind_remote(&stub);
    let err = match remote.exec(&RemoteOp::Get { key: key.clone() }) {
        Err(error) => error,
        Ok(_) => panic!("a wrong hash refuses"),
    };
    assert_eq!(err, Fault::Refused(200));
    let stub = Stub::start(|seen| match seen.header("range") {
        None => Answer::status(200)
            .header("ETag", "\"1045\"")
            .body(b"0123456789".to_vec())
            .truncate_after(4),
        Some(_) => Answer::status(206)
            .header("ETag", "\"1045\"")
            .header("Content-Range", "bytes 4-9/10")
            .header("Kalem-Parts", "1")
            .header(
                "Kalem-Hash",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            )
            .body(b"".to_vec()),
    });
    let (mut remote, _) = bind_remote(&stub);
    let err = match remote.exec(&RemoteOp::Get { key: key.clone() }) {
        Err(error) => error,
        Ok(_) => panic!("a short body fails"),
    };
    assert_eq!(err, Fault::UnusableResponse);
    let stub = Stub::start(|_| Answer::status(429).body(b"<html>edge</html>".to_vec()));
    let (mut remote, _) = bind_remote(&stub);
    let err = match remote.exec(&RemoteOp::Get { key }) {
        Err(error) => error,
        Ok(_) => panic!("a JSON-less 429 maps as the edge"),
    };
    assert_eq!(err, Fault::Edge);
}

#[test]
fn door_405_backs_off_like_5xx() {
    let keys = vault_keys();
    let (key, sealed) = sealed_file(&keys, "scene.md", b"lanterns");
    let stub = Stub::start(|_| Answer::json(405, r#"{"error":"method"}"#));
    let (mut remote, _) = bind_remote(&stub);
    let err = match remote.exec(&RemoteOp::Put {
        epoch: None,
        key,
        cond: Cond::IfNoneMatchAny,
        body: sealed,
    }) {
        Err(error) => error,
        Ok(_) => panic!("a 405 backs off"),
    };
    assert_eq!(err, Fault::Refused(405));
}

#[test]
fn door_500_backs_off_like_5xx() {
    let stub = Stub::start(|_| Answer::json(500, r#"{"error":"internal"}"#));
    let (mut remote, _) = bind_remote(&stub);
    let err = match remote.exec(&RemoteOp::Get { key: fkey('m') }) {
        Err(error) => error,
        Ok(_) => panic!("a 500 backs off"),
    };
    assert_eq!(err, Fault::Refused(500));
}

#[test]
fn door_large_budget_pauses_big_uploads() {
    use kalem_sync_engine::hosted::BudgetScope;
    let stub = Stub::start(|_| {
        Answer::json(
            429,
            r#"{"error":"budget","scope":"large","until":1799150400000}"#,
        )
        .header("Date", "Tue, 05 Jan 2027 11:00:00 GMT")
    });
    let (mut remote, _) = bind_remote(&stub);
    remote.set_now(Millis::from_u64(1799150400000 - 3600 * 1000));
    let err = match remote.exec(&RemoteOp::UploadPart {
        epoch: None,
        upload: "ab12".to_owned(),
        n: 3,
        body: Body::inline(vec![0x43u8; 100]),
        hash: [0xabu8; 32],
    }) {
        Err(error) => error,
        Ok(_) => panic!("a large budget pauses"),
    };
    assert_eq!(
        err,
        Fault::Budget {
            scope: BudgetScope::Large,
            wait: kalem_sync_engine::remote::BudgetWait::For(3_600_000),
        }
    );
}

#[test]
fn door_download_budget_computes_from_retry_after() {
    use kalem_sync_engine::hosted::BudgetScope;
    let stub = Stub::start(|_| {
        Answer::json(429, r#"{"error":"download_budget"}"#).header("Retry-After", "45296")
    });
    let (mut remote, _) = bind_remote(&stub);
    let err = match remote.exec(&RemoteOp::Get { key: fkey('n') }) {
        Err(error) => error,
        Ok(_) => panic!("a download budget pauses reads"),
    };
    assert_eq!(
        err,
        Fault::Budget {
            scope: BudgetScope::Download,
            wait: kalem_sync_engine::remote::BudgetWait::For(45_296_000),
        }
    );
}

#[test]
fn door_download_budget_until_wins_over_retry_after() {
    use kalem_sync_engine::hosted::BudgetScope;
    let stub = Stub::start(|_| {
        Answer::json(429, r#"{"error":"download_budget","until":1799150400000}"#)
            .header("Date", "Tue, 05 Jan 2027 11:00:00 GMT")
            .header("Retry-After", "45296")
    });
    let (mut remote, _) = bind_remote(&stub);
    remote.set_now(Millis::from_u64(1799150400000 - 3600 * 1000));
    let err = match remote.exec(&RemoteOp::Get { key: fkey('n') }) {
        Err(error) => error,
        Ok(_) => panic!("a download budget pauses reads"),
    };
    assert_eq!(
        err,
        Fault::Budget {
            scope: BudgetScope::Download,
            wait: kalem_sync_engine::remote::BudgetWait::For(3_600_000),
        }
    );
}

#[test]
fn stub_edge_answer_pauses_both_lanes() {
    use kalem_sync_engine::gov::Policy;
    use kalem_sync_engine::model::Lane;
    for status in [403, 429, 503] {
        let stub = Stub::start(move |_| Answer::status(status).body(b"<html>edge</html>".to_vec()));
        let gov = SharedGovernor::with_policy(Policy::Hosted);
        let (mut remote, gov) = remote_on(&stub, &gov);
        let err = match remote.exec(&RemoteOp::Get { key: fkey('o') }) {
            Err(error) => error,
            Ok(_) => panic!("status {status} maps as the edge"),
        };
        assert_eq!(err, Fault::Edge, "{status}");
        let now = Millis::from_u64(NOW);
        gov.lock().report_remote(
            now,
            &RemoteOp::Get { key: fkey('o') },
            &Err(Fault::Edge),
            &mut || 0,
        );
        let gov = gov.lock();
        assert!(!gov.admits(now, Lane::Reads), "{status}");
        assert!(!gov.admits(now, Lane::Writes), "{status}");
    }
}

#[test]
fn stub_bodyless_pauses_both_lanes() {
    use kalem_sync_engine::gov::Policy;
    use kalem_sync_engine::model::Lane;
    for (status, body) in [(500, b"" as &[u8]), (401, b"not json"), (200, b"")] {
        let body = body.to_vec();
        let stub = Stub::start(move |_| Answer::status(status).body(body.clone()));
        let gov = SharedGovernor::with_policy(Policy::Hosted);
        let (mut remote, gov) = remote_on(&stub, &gov);
        let err = match remote.exec(&RemoteOp::Get { key: fkey('p') }) {
            Err(error) => error,
            Ok(_) => panic!("status {status} loses"),
        };
        assert_eq!(
            err,
            if status == 200 {
                Fault::Refused(200)
            } else {
                Fault::UnusableResponse
            },
            "{status}"
        );
        if err == Fault::UnusableResponse {
            let now = Millis::from_u64(NOW);
            gov.lock().report_remote(
                now,
                &RemoteOp::Get { key: fkey('p') },
                &Err(Fault::UnusableResponse),
                &mut || 0,
            );
            let gov = gov.lock();
            assert!(!gov.admits(now, Lane::Reads), "{status}");
            assert!(!gov.admits(now, Lane::Writes), "{status}");
        }
    }
}

#[test]
fn control_page_len_caps_listings_and_feed() {
    let stub = Stub::start(|_| Answer::json(200, r#"{"items":[],"next":null,"cursor":"c"}"#));
    let (mut remote, _) = bind_remote(&stub);
    remote.control_page_len(3);
    remote
        .exec(&RemoteOp::List {
            prefix: kalem_sync_engine::remote::Prefix::F,
            after: None,
        })
        .expect("the stub answers");
    assert!(stub.seen()[0].path.ends_with("limit=3"));
    let stub = Stub::start(|_| Answer::json(200, r#"{"changes":[],"cursor":"c","more":false}"#));
    let (mut remote, _) = bind_remote(&stub);
    remote.control_page_len(0);
    remote
        .exec(&RemoteOp::Changes {
            since: None,
            prefix: kalem_sync_engine::remote::Prefix::F,
        })
        .expect("the stub answers");
    assert!(stub.seen()[0].path.ends_with("limit=1"));
    remote.control_page_len(99999);
    remote
        .exec(&RemoteOp::Changes {
            since: None,
            prefix: kalem_sync_engine::remote::Prefix::F,
        })
        .expect("the stub answers");
    assert!(stub.seen()[1].path.ends_with("limit=1000"));
}

#[test]
fn control_server_delete_removes_and_reports() {
    let key = fkey('q');
    let body = b"doomed-object";
    let hash = hex256(&part_hash(body));
    let stub = Stub::start(move |seen| {
        if seen.method == "DELETE" {
            assert_eq!(seen.header("if-match"), Some("\"5\""));
            return Answer::status(204);
        }
        Answer::status(200)
            .header("ETag", "\"5\"")
            .header("Kalem-Parts", "1")
            .header("Kalem-Hash", &hash)
            .body(body.to_vec())
    });
    let (mut remote, _) = bind_remote(&stub);
    assert!(remote.control_server_delete(&key));
    let seen = stub.seen();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].method, "DELETE");
    let stub = Stub::start(|_| Answer::json(404, r#"{"error":"not_found"}"#));
    let (mut remote, _) = bind_remote(&stub);
    assert!(!remote.control_server_delete(&key));
}

#[test]
fn control_expire_writes_deletes_and_advances() {
    let stub = Stub::start(|seen| {
        if seen.method == "PUT" {
            assert_eq!(seen.header("if-none-match"), Some("*"));
            assert_eq!(seen.body, vec![0u8; 32]);
            assert_eq!(
                seen.header("kalem-hash"),
                Some(hex256(&part_hash(&[0u8; 32])).as_str())
            );
            return Answer::json(
                201,
                r#"{"object":{"key":"x/aaaaaaaaaaaaaaaaaaaaaaaaaa","version":"9","size":32,"hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","parts":1,"modified":1799150400000}}"#,
            );
        }
        if seen.method == "DELETE" {
            assert_eq!(seen.header("if-match"), Some("\"9\""));
            return Answer::status(204);
        }
        assert_eq!(seen.method, "POST");
        assert_eq!(seen.path, "/test/advance");
        let sent: serde_json::Value = serde_json::from_slice(&seen.body).expect("the body is JSON");
        assert_eq!(sent["ms"], 172_800_000u64);
        Answer::status(204)
    });
    let (mut remote, _) = bind_remote(&stub);
    remote.set_expire_advance_ms(172_800_000);
    remote.control_expire();
    let seen = stub.seen();
    assert_eq!(seen.len(), 3);
    assert!(
        seen[0]
            .path
            .starts_with(&format!("/v1/vaults/{VAULT}/o/x/"))
    );
    assert_eq!(
        seen[0].path.len(),
        "/v1/vaults/".len() + 26 + "/o/x/".len() + 26
    );
}

#[test]
#[should_panic(expected = "set_expire_advance_ms")]
fn control_expire_needs_its_advance() {
    let stub = Stub::start(|_| Answer::status(204));
    let (mut remote, _) = bind_remote(&stub);
    remote.control_expire();
}

#[test]
fn hosted_proofs_require_the_epoch_header() {
    let stub = Stub::start(|_| Answer::json(200, r#"{"items":[],"next":null,"cursor":"1"}"#));
    let (mut remote, _) = bind_remote(&stub);
    let page = remote.exec_proven(&RemoteOp::List {
        prefix: kalem_sync_engine::remote::Prefix::F,
        after: None,
    });
    assert!(page.epoch.is_none());
    assert!(matches!(page.result, Err(Fault::UnusableResponse)));

    let (key, body) = sealed_file(&vault_keys(), "scene.md", b"content");
    let put = remote.exec_proven(&RemoteOp::Put {
        epoch: None,
        key,
        body,
        cond: Cond::IfNoneMatchAny,
    });
    assert!(matches!(put.result, Err(Fault::MissingWriteEpoch)));
    assert_eq!(
        stub.seen().len(),
        1,
        "no write without a reconciliation proof"
    );
}

#[test]
fn history_refusals_keep_their_typed_meaning() {
    for (status, code, fault) in [
        (409, "stale_epoch", Fault::StaleEpoch),
        (409, "stale_tip", Fault::StaleTip),
        (409, "stale_parent", Fault::StaleParent),
        (503, "thinning_busy", Fault::ThinningBusy(7000)),
        (
            503,
            "busy",
            Fault::Busy {
                retry_after: Some(7),
            },
        ),
    ] {
        let res = Response::new(
            status,
            vec![("Retry-After".to_owned(), "7".to_owned())],
            serde_json::json!({"error": code}).to_string().into_bytes(),
        );
        assert_eq!(
            fault_of(map_error(&res), &res, wall(Millis::from_u64(NOW))),
            fault
        );
    }
}

#[test]
fn missing_hosted_pages_back_off_before_the_first_proof() {
    use kalem_sync_engine::engine::{Binding, Done, Engine, Io, Step};
    use kalem_sync_engine::gov::{Governor, Policy};
    use kalem_sync_engine::local::Local;
    use kalem_sync_engine::plan::Config;
    use kalem_sync_engine::remote::Prefix;
    use kalem_sync_engine::sim::local::{MemLocal, MemLocalConfig};

    let stub = Stub::start(|_| Answer::json(404, r#"{"error":"not_found"}"#));
    let (mut remote, _) = bind_remote(&stub);
    let mut engine = Engine::new(
        crate::sync::worker::fresh_state(DeviceId::parse("devaaaaa").unwrap()),
        0,
        vault_keys(),
        Binding {
            remote_project_id: None,
            first_sync: false,
        },
        remote.caps(),
        Config::new(
            RULE,
            "test".to_owned(),
            |_| true,
            |_, _| None,
            1_000_000,
            None,
        ),
    )
    .unwrap_or_else(|_| panic!("the engine opens"));
    let mut local = MemLocal::new(MemLocalConfig {
        seed: 7,
        case_insensitive: false,
        history: true,
        project_id: None,
    });
    let mut governor = Governor::with_policy(Policy::Hosted);
    let mut now = Millis::from_u64(NOW);
    let end = NOW + 3_600_000;
    let mut reads = 0;
    let mut immediate_wake = None;
    for _ in 0..500 {
        match engine.poll(now, &governor, &mut || 0) {
            Step::Io(Io::Remote(op @ RemoteOp::Changes { .. })) => {
                reads += 1;
                assert!(
                    reads <= 20,
                    "the missing vault spent {reads} reads within an hour"
                );
                remote.set_now(now);
                let answer = remote.exec_proven(&op);
                governor.report_remote(now, &op, &answer.result, &mut || 0);
                engine.finish_remote(now, answer);
            }
            Step::Io(Io::Local(op)) => engine.finish(now, Done::Local(local.exec(&op))),
            Step::Persist { .. } => engine.finish(now, Done::Persisted(Ok(()))),
            Step::Wait(Some(at)) => {
                if at <= now {
                    immediate_wake.get_or_insert((reads, now.as_u64() - NOW));
                }
                now = at;
                if at.as_u64() >= end {
                    break;
                }
            }
            _ => panic!("the absent vault can only retry its feed or do local work"),
        }
    }
    assert!(
        immediate_wake.is_none(),
        "a failed read woke at the same time: {immediate_wake:?} (reads, elapsed ms)",
    );
    assert!(now.as_u64() >= end, "the simulation spans a full hour");
    assert!(reads > 1, "the feed retries");
    assert_eq!(reads, stub.seen().len());
    let list = remote.exec_proven(&RemoteOp::List {
        prefix: Prefix::F,
        after: None,
    });
    assert!(matches!(list.result, Err(Fault::Refused(404))));
}

#[test]
fn proof_bearing_statuses_require_the_epoch_header() {
    use kalem_sync_engine::model::ProofEpoch;
    use kalem_sync_engine::remote::Prefix;

    let (key, body) = sealed_file(&vault_keys(), "scene.md", b"content");
    let epoch = ProofEpoch::parse("proof");
    let put = RemoteOp::Put {
        epoch: epoch.clone(),
        key: key.clone(),
        body,
        cond: Cond::IfNoneMatchAny,
    };
    let get = RemoteOp::Get { key: key.clone() };
    let changes = RemoteOp::Changes {
        since: None,
        prefix: Prefix::F,
    };
    let complete = RemoteOp::UploadComplete {
        epoch,
        upload: "test-upload".to_owned(),
    };
    let range = RemoteOp::GetRange {
        key,
        start: 0,
        end: 0,
    };

    for (name, op, answer) in [
        (
            "412",
            put,
            Answer::json(412, r#"{"error":"precondition","current":null}"#),
        ),
        (
            "GET 404",
            get,
            Answer::json(404, r#"{"error":"not_found"}"#),
        ),
        (
            "410",
            changes,
            Answer::json(410, r#"{"error":"cursor_expired"}"#),
        ),
        (
            "expired upload",
            complete,
            Answer::json(404, r#"{"error":"upload_expired"}"#),
        ),
        (
            "206",
            range,
            Answer::status(206)
                .header("ETag", "\"7\"")
                .header("Content-Range", "bytes 0-0/2")
                .header("Kalem-Parts", "2")
                .header("Kalem-Hash", &hex256(&part_hash(b"ab")))
                .body(b"a".to_vec()),
        ),
    ] {
        let answer = Mutex::new(Some(answer));
        let stub = Stub::start(move |_| answer.lock().unwrap().take().unwrap());
        let (mut remote, _) = bind_remote(&stub);
        let reply = remote.exec_proven(&op);
        assert!(reply.epoch.is_none());
        assert!(
            matches!(reply.result, Err(Fault::UnusableResponse)),
            "{name} requires proof"
        );
    }
}

#[test]
fn stale_history_replies_to_live_writes_are_paced_refusals() {
    use kalem_sync_engine::model::ProofEpoch;

    for code in ["stale_tip", "stale_parent"] {
        let body = serde_json::json!({ "error": code }).to_string();
        let stub = Stub::start(move |_| Answer::json(409, &body));
        let (mut remote, governor) = bind_remote(&stub);
        let op = RemoteOp::UploadComplete {
            epoch: ProofEpoch::parse("proof"),
            upload: "test-upload".to_owned(),
        };
        let result = remote.exec_proven(&op).result;
        assert!(matches!(result, Err(Fault::Refused(409))));
        let now = Millis::from_u64(NOW);
        let mut governor = governor.lock();
        governor.report_remote(now, &op, &result, &mut || 0);
        assert!(!governor.admits(now, op.lane()));
    }
}

#[test]
fn thinning_busy_waits_at_least_two_seconds() {
    for retry_after in [None, Some("0"), Some("1"), Some("2"), Some("7")] {
        let mut headers = vec![];
        if let Some(wait) = retry_after {
            headers.push(("Retry-After".to_owned(), wait.to_owned()));
        }
        let res = Response::new(503, headers, br#"{"error":"thinning_busy"}"#.to_vec());
        let expected = if retry_after == Some("7") { 7000 } else { 2000 };
        assert_eq!(
            fault_of(map_error(&res), &res, wall(Millis::from_u64(NOW))),
            Fault::ThinningBusy(expected)
        );
    }
}
