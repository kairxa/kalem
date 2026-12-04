use std::collections::BTreeMap;

use serde_json::value::RawValue;
use zeroize::Zeroizing;

use super::*;
use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
use crate::crypto::secret::ProjectKey;
use crate::hosted::{BudgetScope, QuotaKind, RequestBody, StopKind};
use crate::meta::{FileMeta, RULE};
use crate::model::{B3, DeviceId, Stamp, Version};
use crate::remote::{Change, Current, Listed, WriteReceipt};
use crate::vault::{VaultKeys, seal_file};

const VAULT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";

const UPLOAD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbb";

const HELLO_HASH: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

const PART_HASH: &str = "75e517f9ec719dbbaba02de850c6debeb7289f30a771d136e2fd5342c76b360a";

const MULTI_HASH: &str = "85250d9f917e7b2cd1138baf6ee4da979492309fc0dac9f8b6b36e72922868a2";

fn key(text: &str) -> Key {
    Key::parse(text).expect("test key parses")
}

fn res(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Response {
    Response::new(
        status,
        headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body.to_vec(),
    )
}

fn json(status: u16, body: &str) -> Response {
    res(status, &[], body.as_bytes())
}

fn err(status: u16, code: &str) -> Response {
    json(status, &format!(r#"{{"error":{code:?}}}"#))
}

fn descriptor(key: &str) -> String {
    format!(
        r#"{{"key":{key:?},"version":"1043","size":5,"hash":"{HELLO_HASH}","parts":1,"modified":1793500000000}}"#
    )
}

fn hello_receipt(key_text: &str, parts: u32) -> Option<WriteReceipt> {
    Some(WriteReceipt {
        key: key(key_text),
        hash: crate::hosted::parse_hex256(HELLO_HASH).unwrap(),
        size: 5,
        parts,
    })
}

fn sent(req: &Request) -> BTreeMap<String, Box<RawValue>> {
    match req.body() {
        RequestBody::Json(body) => strict::object(body.as_bytes()).expect("built bodies are JSON"),
        _ => panic!("expected a JSON body"),
    }
}

fn header(req: &Request, name: &str) -> Option<String> {
    req.headers()
        .iter()
        .find(|(held, _)| held == name)
        .map(|(_, value)| value.clone())
}

fn vault_keys() -> VaultKeys {
    let pk = ProjectKey::from_bytes(Zeroizing::new([0x5au8; 32]));
    VaultKeys {
        rpid: "a".repeat(26),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    }
}

fn sealed(content: &[u8]) -> Sealed {
    let keys = vault_keys();
    let path = "scenes/ch1.md";
    let key = keys.key_of(path, &crate::model::IdentOf::NoId);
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
    seal_file(&keys, &key, &meta, content).expect("a sealed test file")
}

#[test]
fn list_request_spells_path_prefix_after_limit() {
    let req = list_request(
        VAULT,
        Prefix::F,
        Some(&key("f/baaaaaaaaaaaaaaaaaaaaaaaaa")),
        PAGE_LIMIT,
    );
    assert_eq!(req.method(), Method::Get);
    assert_eq!(
        req.path(),
        format!(
            "/v1/vaults/{VAULT}/objects?prefix=f%2F&after=f%2Fbaaaaaaaaaaaaaaaaaaaaaaaaa&limit=1000"
        )
    );
    assert!(req.headers().is_empty());
    assert_eq!(req.body(), &RequestBody::None);
}

#[test]
fn list_request_omits_after_and_clamps_limit() {
    let req = list_request(VAULT, Prefix::B, None, PAGE_LIMIT);
    assert_eq!(
        req.path(),
        format!("/v1/vaults/{VAULT}/objects?prefix=b%2F&limit=1000")
    );
    let low = list_request(VAULT, Prefix::F, None, 0);
    assert!(low.path().ends_with("limit=1"), "{}", low.path());
    let high = list_request(VAULT, Prefix::F, None, 5000);
    assert!(high.path().ends_with("limit=1000"), "{}", high.path());
    let small = list_request(VAULT, Prefix::F, None, 2);
    assert!(small.path().ends_with("limit=2"), "{}", small.path());
}

#[test]
fn changes_request_spells_since_prefix_limit() {
    let req = changes_request(VAULT, Some(&Cursor::new("7".to_owned())), Prefix::F, 1000);
    assert_eq!(req.method(), Method::Get);
    assert_eq!(
        req.path(),
        format!("/v1/vaults/{VAULT}/changes?since=7&prefix=f%2F&limit=1000")
    );
    assert!(req.headers().is_empty());
    assert_eq!(req.body(), &RequestBody::None);
}

#[test]
fn changes_request_omits_since_and_encodes_opaque_cursors() {
    let req = changes_request(VAULT, None, Prefix::F, 1000);
    assert_eq!(
        req.path(),
        format!("/v1/vaults/{VAULT}/changes?prefix=f%2F&limit=1000")
    );
    let opaque = changes_request(
        VAULT,
        Some(&Cursor::new("a&b=c+d%e fé".to_owned())),
        Prefix::F,
        1000,
    );
    assert_eq!(
        opaque.path(),
        format!(
            "/v1/vaults/{VAULT}/changes?since=a%26b%3Dc%2Bd%25e%20f%C3%A9&prefix=f%2F&limit=1000"
        )
    );
}

#[test]
fn get_request_spells_object_path() {
    let req = get_request(VAULT, &key("f/baaaaaaaaaaaaaaaaaaaaaaaaa"));
    assert_eq!(req.method(), Method::Get);
    assert_eq!(
        req.path(),
        format!("/v1/vaults/{VAULT}/o/f/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert!(req.headers().is_empty());
    assert_eq!(req.body(), &RequestBody::None);
}

#[test]
fn put_request_carries_condition_hash_and_length() {
    let body = sealed(b"kalem-sync-e3-3a put body bytes");
    let req = put_request(
        VAULT,
        &key("f/baaaaaaaaaaaaaaaaaaaaaaaaa"),
        &Cond::IfMatch(Version::new("1043".to_owned())),
        &body,
    );
    assert_eq!(req.method(), Method::Put);
    assert_eq!(
        req.path(),
        format!("/v1/vaults/{VAULT}/o/f/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(header(&req, "If-Match").as_deref(), Some("\"1043\""));
    assert_eq!(header(&req, "If-None-Match"), None);
    assert_eq!(
        header(&req, "Content-Length").as_deref(),
        Some(body.bytes().len().to_string()).as_deref()
    );
    assert_eq!(
        header(&req, "Kalem-Hash").as_deref(),
        Some(hex256(body.sha256())).as_deref()
    );
    assert_eq!(
        header(&req, "Kalem-Hash").as_deref(),
        Some(hex256(&part_hash(body.bytes()))).as_deref()
    );
    assert_eq!(req.body(), &RequestBody::Bytes(body.bytes().to_vec()));
}

#[test]
fn put_request_sends_star_for_a_create() {
    let body = sealed(b"create me");
    let req = put_request(
        VAULT,
        &key("f/baaaaaaaaaaaaaaaaaaaaaaaaa"),
        &Cond::IfNoneMatchAny,
        &body,
    );
    assert_eq!(header(&req, "If-None-Match").as_deref(), Some("*"));
    assert_eq!(header(&req, "If-Match"), None);
}

#[test]
fn range_request_spells_one_closed_span() {
    let req = range_request(
        VAULT,
        &key("b/baaaaaaaaaaaaaaaaaaaaaaaaa"),
        0,
        PART_SIZE - 1,
    );
    assert_eq!(req.method(), Method::Get);
    assert_eq!(
        req.path(),
        format!("/v1/vaults/{VAULT}/o/b/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(header(&req, "Range").as_deref(), Some("bytes=0-16777215"));
}

#[test]
fn resume_request_spells_open_ended_range() {
    let req = resume_request(VAULT, &key("b/baaaaaaaaaaaaaaaaaaaaaaaaa"), 4096);
    assert_eq!(req.method(), Method::Get);
    assert_eq!(header(&req, "Range").as_deref(), Some("bytes=4096-"));
}

#[test]
fn upload_create_request_carries_bare_condition_size_and_hash() {
    let req = upload_create_request(
        VAULT,
        &key("f/baaaaaaaaaaaaaaaaaaaaaaaaa"),
        &Cond::IfMatch(Version::new("1043".to_owned())),
        40_000_000,
        3,
        &[0xABu8; 32],
    );
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), format!("/v1/vaults/{VAULT}/uploads"));
    let map = sent(&req);
    let fields: Vec<&str> = map.keys().map(String::as_str).collect();
    assert_eq!(fields, ["hash", "ifMatch", "key", "parts", "size"]);
    assert_eq!(
        strict::string(&map, "key").as_deref(),
        Some("f/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(strict::string(&map, "ifMatch").as_deref(), Some("1043"));
    assert_eq!(strict::raw(&map, "ifNoneMatch"), None);
    assert_eq!(strict::integer(&map, "size"), Some(40_000_000));
    assert_eq!(strict::integer(&map, "parts"), Some(3));
    assert_eq!(
        strict::string(&map, "hash").as_deref(),
        Some("abababababababababababababababababababababababababababababababab")
    );
}

#[test]
fn upload_create_request_carries_star_for_a_create() {
    let req = upload_create_request(
        VAULT,
        &key("f/baaaaaaaaaaaaaaaaaaaaaaaaa"),
        &Cond::IfNoneMatchAny,
        40_000_000,
        3,
        &[0u8; 32],
    );
    let map = sent(&req);
    assert_eq!(strict::string(&map, "ifNoneMatch").as_deref(), Some("*"));
    assert_eq!(strict::raw(&map, "ifMatch"), None);
}

#[test]
fn upload_part_request_numbers_hashes_and_sizes() {
    let part = b"part-two-bytes";
    let hash = part_hash(part);
    let req = upload_part_request(VAULT, UPLOAD, 2, part, &hash);
    assert_eq!(req.method(), Method::Put);
    assert_eq!(req.path(), format!("/v1/vaults/{VAULT}/uploads/{UPLOAD}/2"));
    assert_eq!(header(&req, "Content-Length").as_deref(), Some("14"));
    assert_eq!(header(&req, "Kalem-Hash").as_deref(), Some(PART_HASH));
    assert_eq!(req.body(), &RequestBody::Bytes(part.to_vec()));
    let stale = [0xabu8; 32];
    let req = upload_part_request(VAULT, UPLOAD, 2, part, &stale);
    assert_eq!(
        header(&req, "Kalem-Hash").as_deref(),
        Some(hex256(&stale).as_str()),
        "a stale hash goes out as given"
    );
}

#[test]
fn upload_complete_and_abort_spell_their_routes() {
    let complete = upload_complete_request(VAULT, UPLOAD);
    assert_eq!(complete.method(), Method::Post);
    assert_eq!(
        complete.path(),
        format!("/v1/vaults/{VAULT}/uploads/{UPLOAD}/complete")
    );
    assert_eq!(complete.body(), &RequestBody::None);
    let abort = upload_abort_request(VAULT, UPLOAD);
    assert_eq!(abort.method(), Method::Delete);
    assert_eq!(abort.path(), format!("/v1/vaults/{VAULT}/uploads/{UPLOAD}"));
    assert_eq!(abort.body(), &RequestBody::None);
}

#[test]
fn list_response_parses_its_page() {
    let body = format!(
        r#"{{"items":[{}],"next":null,"cursor":"cursor-1"}}"#,
        descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    let reply = list_response(&json(200, &body)).expect("page parses");
    assert_eq!(
        reply,
        Reply::Listed {
            items: vec![Listed {
                key: key("f/baaaaaaaaaaaaaaaaaaaaaaaaa"),
                version: Version::new("1043".to_owned()),
                size: 5,
                hash: Some(part_hash(b"hello")),
                parts: 1,
            }],
            next: None,
            cursor: Some(Cursor::new("cursor-1".to_owned())),
        }
    );
}

#[test]
fn list_response_refuses_a_short_page_and_maps_errors() {
    assert_eq!(
        list_response(&json(200, r#"{"items":[],"next":null}"#)),
        Err(HostedError::Refused(200))
    );
    assert_eq!(
        list_response(&err(404, "not_found")),
        Err(HostedError::NotFound)
    );
    assert_eq!(
        list_response(&err(400, "invalid")),
        Err(HostedError::NoResend {
            status: 400,
            max: None
        })
    );
}

#[test]
fn changes_response_parses_and_maps_410() {
    let body = format!(
        r#"{{"changes":[{},{{"key":"f/aaaaaaaaaaaaaaaaaaaaaaaaaa","version":"1042","gone":true}}],"cursor":"cursor-9","more":false}}"#,
        descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    let reply = changes_response(&json(200, &body)).expect("feed parses");
    assert_eq!(
        reply,
        Reply::Changes {
            items: vec![
                Change::Now(Listed {
                    key: key("f/baaaaaaaaaaaaaaaaaaaaaaaaa"),
                    version: Version::new("1043".to_owned()),
                    size: 5,
                    hash: Some(part_hash(b"hello")),
                    parts: 1,
                }),
                Change::Gone(key("f/aaaaaaaaaaaaaaaaaaaaaaaaaa")),
            ],
            cursor: Cursor::new("cursor-9".to_owned()),
            more: false,
        }
    );
    assert_eq!(
        changes_response(&err(410, "cursor_expired")),
        Err(HostedError::CursorExpired)
    );
}

#[test]
fn get_response_parses_verified_bytes() {
    let response = res(
        200,
        &[
            ("ETag", "\"1043\""),
            ("Kalem-Hash", HELLO_HASH),
            ("Kalem-Parts", "1"),
        ],
        b"hello",
    );
    match get_response(&response).expect("object parses") {
        Reply::Object {
            version,
            parts,
            body,
        } => {
            assert_eq!(version, Version::new("1043".to_owned()));
            assert_eq!(parts, 1);
            assert_eq!(body.bytes(), b"hello");
        }
        _ => panic!("expected an object"),
    }
}

#[test]
fn get_response_refuses_unquoted_etag_wrong_hash_and_miscounted_parts() {
    let bare = res(
        200,
        &[
            ("ETag", "1043"),
            ("Kalem-Hash", HELLO_HASH),
            ("Kalem-Parts", "1"),
        ],
        b"hello",
    );
    assert_eq!(get_response(&bare), Err(HostedError::Refused(200)));
    let wrong = res(
        200,
        &[
            ("ETag", "\"1043\""),
            ("Kalem-Hash", PART_HASH),
            ("Kalem-Parts", "1"),
        ],
        b"hello",
    );
    assert_eq!(get_response(&wrong), Err(HostedError::Refused(200)));
    let multi = res(
        200,
        &[
            ("ETag", "\"1043\""),
            ("Kalem-Hash", HELLO_HASH),
            ("Kalem-Parts", "3"),
        ],
        b"hello",
    );
    assert_eq!(get_response(&multi), Err(HostedError::Refused(200)));
    assert_eq!(
        get_response(&err(404, "not_found")),
        Err(HostedError::NotFound)
    );
}

#[test]
fn get_response_fails_a_stray_206_closed() {
    let stray = res(
        206,
        &[
            ("ETag", "\"1043\""),
            ("Content-Range", "bytes 0-4/5"),
            ("Kalem-Parts", "1"),
            ("Kalem-Hash", HELLO_HASH),
        ],
        b"hello",
    );
    assert_eq!(
        get_response(&stray),
        Err(HostedError::NoJsonBody { status: 206 })
    );
}

#[test]
fn put_response_parses_created_and_replaced() {
    for status in [200, 201] {
        let body = format!(
            r#"{{"object":{}}}"#,
            descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert_eq!(
            put_response(&json(status, &body)),
            Ok(Reply::Stored {
                receipt: hello_receipt("f/baaaaaaaaaaaaaaaaaaaaaaaaa", 1),
                version: Some(Version::new("1043".to_owned())),
            }),
            "status {status}"
        );
    }
    let multi = descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa").replace("\"parts\":1", "\"parts\":2");
    assert_eq!(
        put_response(&json(201, &format!(r#"{{"object":{multi}}}"#))),
        Err(HostedError::Unusable(201))
    );
}

#[test]
fn put_response_translates_412_through_the_clash_path() {
    let body = format!(
        r#"{{"error":"precondition_failed","current":{}}}"#,
        descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    match put_response(&json(412, &body)).expect("412 translates") {
        Reply::Precondition {
            current: Current::Known(Some(listed)),
        } => {
            assert_eq!(listed.key, key("f/baaaaaaaaaaaaaaaaaaaaaaaaa"));
            assert_eq!(listed.version, Version::new("1043".to_owned()));
        }
        _ => panic!("expected a known current"),
    }
    assert_eq!(
        put_response(&json(
            412,
            r#"{"error":"precondition_failed","current":null}"#
        )),
        Ok(Reply::Precondition {
            current: Current::Known(None),
        })
    );
    assert_eq!(
        put_response(&json(412, r#"{"error":"precondition_failed"}"#)),
        Ok(Reply::Precondition {
            current: Current::Unknown,
        })
    );
}

#[test]
fn put_response_maps_a_bodyless_412_as_no_json_body() {
    assert_eq!(
        put_response(&res(412, &[], b"")),
        Err(HostedError::NoJsonBody { status: 412 })
    );
    assert_eq!(
        put_response(&res(412, &[], b"<html>edge</html>")),
        Err(HostedError::NoJsonBody { status: 412 })
    );
}

#[test]
fn put_response_maps_hash_quota_and_stops() {
    assert_eq!(
        put_response(&err(400, "hash_mismatch")),
        Err(HostedError::HashMismatch)
    );
    assert_eq!(
        put_response(&json(413, r#"{"error":"too_large","max":67108864}"#)),
        Err(HostedError::NoResend {
            status: 413,
            max: Some(67_108_864),
        })
    );
    assert_eq!(
        put_response(&err(428, "precondition_required")),
        Err(HostedError::NoResend {
            status: 428,
            max: None
        })
    );
    assert_eq!(
        put_response(&json(
            402,
            r#"{"error":"payment_required","state":"read_only"}"#
        )),
        Err(HostedError::Stop(StopKind::ReadOnly))
    );
    assert_eq!(
        put_response(&err(507, "quota_storage")),
        Err(HostedError::Quota(QuotaKind::Storage))
    );
}

#[test]
fn put_response_refuses_a_202_with_an_object() {
    let body = format!(
        r#"{{"object":{}}}"#,
        descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(
        put_response(&json(202, &body)),
        Err(HostedError::NoJsonBody { status: 202 })
    );
}

#[test]
fn range_response_parses_its_part() {
    let bytes: Vec<u8> = (0..40u8).collect();
    let response = res(
        206,
        &[
            ("ETag", "\"1043\""),
            ("Content-Range", "bytes 0-15/40"),
            ("Kalem-Parts", "3"),
            ("Kalem-Hash", MULTI_HASH),
        ],
        &bytes[0..16],
    );
    let part = range_response(&response).expect("range parses");
    assert_eq!(part.version, Version::new("1043".to_owned()));
    assert_eq!(part.total, 40);
    assert_eq!(part.parts, 3);
    assert_eq!(part.start, 0);
    assert_eq!(part.end, 15);
    assert_eq!(part.body.bytes(), &bytes[0..16]);
    let slices = slice_parts(&bytes, 16).expect("three slices");
    assert_eq!(parts_hash(&slices), Some(part.hash));
}

#[test]
fn range_response_refuses_short_bodies_and_416_forms() {
    let short = res(
        206,
        &[
            ("ETag", "\"1043\""),
            ("Content-Range", "bytes 0-15/40"),
            ("Kalem-Parts", "3"),
            ("Kalem-Hash", MULTI_HASH),
        ],
        &[0u8; 15],
    );
    assert_eq!(range_response(&short), Err(HostedError::Refused(206)));
    let form = res(
        206,
        &[
            ("ETag", "\"1043\""),
            ("Content-Range", "bytes */40"),
            ("Kalem-Parts", "3"),
            ("Kalem-Hash", MULTI_HASH),
        ],
        &[0u8; 16],
    );
    assert_eq!(range_response(&form), Err(HostedError::Refused(206)));
    assert_eq!(
        range_response(&res(
            416,
            &[("Content-Range", "bytes */40")],
            br#"{"error":"range"}"#
        )),
        Err(HostedError::NoResend {
            status: 416,
            max: None
        })
    );
}

#[test]
fn upload_create_response_parses_upload_and_part_size() {
    let created = upload_create_response(&json(
        201,
        &format!(r#"{{"upload":"{UPLOAD}","partSize":16777216}}"#),
    ))
    .expect("create parses");
    assert_eq!(created.upload, UPLOAD);
    assert_eq!(created.part_size, 16_777_216);
    assert_eq!(
        upload_create_response(&json(201, r#"{"partSize":16777216}"#)),
        Err(HostedError::Refused(201))
    );
    assert_eq!(
        upload_create_response(&json(201, r#"{"upload":"","partSize":16777216}"#)),
        Err(HostedError::Refused(201))
    );
    assert_eq!(
        upload_create_response(&json(
            201,
            &format!(r#"{{"upload":"{UPLOAD}","partSize":0}}"#)
        )),
        Err(HostedError::Refused(201))
    );
    let clash = format!(
        r#"{{"error":"precondition_failed","current":{}}}"#,
        descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert!(matches!(
        upload_create_response(&json(412, &clash)),
        Err(HostedError::Precondition { .. })
    ));
    assert_eq!(
        upload_create_response(&json(413, r#"{"error":"too_large","max":200114413}"#)),
        Err(HostedError::NoResend {
            status: 413,
            max: Some(200_114_413),
        })
    );
}

#[test]
fn upload_part_response_checks_the_ack_number() {
    assert_eq!(
        upload_part_response(&json(200, r#"{"n":2}"#), 2),
        Ok(PartStored { n: 2 })
    );
    assert_eq!(
        upload_part_response(&json(200, r#"{"n":3}"#), 2),
        Err(HostedError::Refused(200))
    );
    assert_eq!(
        upload_part_response(&json(200, r#"{"n":0}"#), 2),
        Err(HostedError::Refused(200))
    );
    assert_eq!(
        upload_part_response(&json(200, r#"{"n":9007199254740991}"#), 2),
        Err(HostedError::Refused(200))
    );
    assert_eq!(
        upload_part_response(&json(200, r#"{}"#), 2),
        Err(HostedError::Refused(200))
    );
    assert_eq!(
        upload_part_response(&err(400, "hash_mismatch"), 2),
        Err(HostedError::HashMismatch)
    );
    assert_eq!(
        upload_part_response(&err(404, "upload_expired"), 2),
        Err(HostedError::UploadExpired)
    );
}

#[test]
fn upload_complete_response_answers_as_a_put() {
    let body = format!(
        r#"{{"object":{}}}"#,
        descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    let multipart = format!(
        r#"{{"object":{}}}"#,
        descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa").replace(r#""parts":1"#, r#""parts":2"#)
    );
    for status in [200, 201] {
        for (name, body, parts) in [("single", &body, 1), ("multipart", &multipart, 2)] {
            assert_eq!(
                upload_complete_response(&json(status, body)),
                Ok(Reply::Stored {
                    receipt: hello_receipt("f/baaaaaaaaaaaaaaaaaaaaaaaaa", parts),
                    version: Some(Version::new("1043".to_owned())),
                }),
                "status {status} {name}"
            );
        }
        assert_eq!(
            upload_complete_response(&json(status, r#"{"object":{}}"#)),
            Err(HostedError::Unusable(status))
        );
    }
    let clash = format!(
        r#"{{"error":"precondition_failed","current":{}}}"#,
        descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert!(matches!(
        upload_complete_response(&json(412, &clash)),
        Ok(Reply::Precondition { .. })
    ));
    assert_eq!(
        upload_complete_response(&err(404, "upload_expired")),
        Err(HostedError::UploadExpired)
    );
}

#[test]
fn upload_abort_response_accepts_204() {
    assert_eq!(upload_abort_response(&res(204, &[], b"")), Ok(()));
    assert_eq!(
        upload_abort_response(&res(204, &[], b"{}")),
        Err(HostedError::Refused(204))
    );
    assert_eq!(
        upload_abort_response(&err(404, "upload_expired")),
        Err(HostedError::UploadExpired)
    );
}

#[test]
fn part_count_is_ceil_with_nothing_for_nothing() {
    assert_eq!(part_count(40, 16), Some(3));
    assert_eq!(part_count(32, 16), Some(2));
    assert_eq!(part_count(1, 16), Some(1));
    assert_eq!(part_count(67_108_865, 16_777_216), Some(5));
    assert_eq!(part_count(0, 16), None);
    assert_eq!(part_count(40, 0), None);
    assert_eq!(part_count(u64::MAX, 1), None);
}

#[test]
fn slice_parts_splits_at_part_size() {
    let bytes: Vec<u8> = (0..40u8).collect();
    let slices = slice_parts(&bytes, 16).expect("three slices");
    assert_eq!(slices.len(), 3);
    assert_eq!(slices[0], &bytes[0..16]);
    assert_eq!(slices[1], &bytes[16..32]);
    assert_eq!(slices[2], &bytes[32..40]);
    let even: Vec<u8> = (0..32u8).collect();
    let halves = slice_parts(&even, 16).expect("two slices");
    assert_eq!(halves, vec![&even[0..16], &even[16..32]]);
    assert_eq!(slice_parts(&[], 16), None);
    assert_eq!(slice_parts(&bytes, 0), None);
}

#[test]
fn parts_hash_follows_the_multipart_rule() {
    assert_eq!(
        parts_hash(&[b"hello".as_slice()]).map(|hash| hex256(&hash)),
        Some(HELLO_HASH.to_owned())
    );
    let bytes: Vec<u8> = (0..40u8).collect();
    let slices = slice_parts(&bytes, 16).expect("three slices");
    assert_eq!(
        parts_hash(&slices).map(|hash| hex256(&hash)),
        Some(MULTI_HASH.to_owned())
    );
    assert_eq!(parts_hash(&[]), None);
}

#[test]
fn hex256_spells_lowercase_digits() {
    let counting: [u8; 32] = std::array::from_fn(|i| i as u8);
    assert_eq!(
        hex256(&counting),
        "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f"
    );
    assert_eq!(
        hex256(&[0xABu8; 32]),
        "abababababababababababababababababababababababababababababababab"
    );
}

#[test]
fn object_errors_carry_no_content() {
    let marker = "canary-content-marker";
    let key_text = "f/caaaaaaaaaaaaaaaaaaaaaaaaa";
    let errors = [
        put_response(&err(404, "not_found")).expect_err("an object-path error"),
        put_response(&json(413, r#"{"error":"too_large","max":5}"#))
            .expect_err("an object-path error"),
        put_response(&err(400, "hash_mismatch")).expect_err("an object-path error"),
        range_response(&res(206, &[], marker.as_bytes())).expect_err("an object-path error"),
        upload_create_response(&json(201, r#"{"upload":"","partSize":1}"#))
            .expect_err("an object-path error"),
        upload_part_response(&err(404, "upload_expired"), 1).expect_err("an object-path error"),
        upload_abort_response(&res(204, &[], marker.as_bytes())).expect_err("an object-path error"),
    ];
    for error in errors {
        let shown = format!("{error}");
        let debug = format!("{error:?}");
        assert!(!shown.contains(marker), "{shown}");
        assert!(!shown.contains(key_text), "{shown}");
        assert!(!debug.contains(marker), "{debug}");
        assert!(!debug.contains(key_text), "{debug}");
    }
    let keyed = [
        HostedError::Budget {
            scope: BudgetScope::File,
            until: None,
            key: Some(key(key_text)),
            retry_after: None,
        },
        HostedError::Precondition {
            current: Current::Known(Some(Listed {
                key: key(key_text),
                version: Version::new("1043".to_owned()),
                size: 5,
                hash: Some(part_hash(b"hello")),
                parts: 1,
            })),
        },
    ];
    for error in keyed {
        let shown = format!("{error}");
        assert!(!shown.contains(marker), "{shown}");
        assert!(!shown.contains(key_text), "{shown}");
    }
}

#[test]
fn b7_every_door_refuses_a_bad_version_and_keeps_a_long_one() {
    let legal: Vec<char> = (0x21u8..=0x7e)
        .filter(|byte| *byte != b'"')
        .map(char::from)
        .collect();
    let every: String = legal[..64].iter().collect();
    let rest: String = legal[64..].iter().collect();
    let long = "7".repeat(64);
    let file = "f/baaaaaaaaaaaaaaaaaaaaaaaaa";
    let with = |version: &str| {
        descriptor(file).replace(r#""version":"1043""#, &format!(r#""version":{version:?}"#))
    };
    let etag_get = |etag: &str| {
        res(
            200,
            &[
                ("ETag", etag),
                ("Kalem-Hash", HELLO_HASH),
                ("Kalem-Parts", "1"),
            ],
            b"hello",
        )
    };
    let etag_range = |etag: &str| {
        res(
            206,
            &[
                ("ETag", etag),
                ("Content-Range", "bytes 0-4/5"),
                ("Kalem-Parts", "1"),
                ("Kalem-Hash", HELLO_HASH),
            ],
            b"hello",
        )
    };
    let history = key_remote("h/abcdefgh/0000000000001");
    let history_row = |version: &str| with(version).replace(file, "h/abcdefgh/0000000000001");
    for good in [long.as_str(), every.as_str(), rest.as_str()] {
        let want = Version::from_wire(good).expect("a legal version");
        assert_eq!(
            get_response(&etag_get(&format!("\"{good}\""))).map(|reply| match reply {
                Reply::Object { version, .. } => version,
                _ => unreachable!(),
            }),
            Ok(want.clone())
        );
        assert_eq!(
            get_response(&res(304, &[("ETag", &format!("\"{good}\""))], b"")),
            Err(HostedError::Unusable(304)),
            "B3: no read is conditional, so a 304 is unusable"
        );
        assert_eq!(
            range_response(&etag_range(&format!("\"{good}\""))).map(|part| part.version),
            Ok(want.clone())
        );
        let page = format!(r#"{{"items":[{}],"next":null,"cursor":"c"}}"#, with(good));
        assert!(
            matches!(list_response(&json(200, &page)), Ok(Reply::Listed { items, .. }) if items[0].version == want)
        );
        let gone = format!(r#"{{"key":{file:?},"version":{good:?},"gone":true}}"#);
        let feed = format!(
            r#"{{"changes":[{},{gone}],"cursor":"c","more":false}}"#,
            with(good)
        );
        assert!(
            matches!(changes_response(&json(200, &feed)), Ok(Reply::Changes { items, .. }) if items.len() == 2)
        );
        let stored = format!(r#"{{"object":{}}}"#, with(good));
        assert!(matches!(
            put_response(&json(201, &stored)),
            Ok(Reply::Stored { version: Some(version), receipt: Some(_) }) if version == want
        ));
        let appended = format!(r#"{{"object":{}}}"#, history_row(good));
        assert!(matches!(
            history_append_response(&json(201, &appended), &history),
            Ok(Reply::Stored { version: Some(version), .. }) if version == want
        ));
        let clash = format!(
            r#"{{"error":"precondition_failed","current":{}}}"#,
            with(good)
        );
        assert!(matches!(
            put_response(&json(412, &clash)),
            Ok(Reply::Precondition { current: Current::Known(Some(row)) }) if row.version == want
        ));
    }
    let past = "7".repeat(65);
    for bad in [past.as_str(), "", "10\"43"] {
        let tag = format!("\"{bad}\"");
        assert_eq!(
            get_response(&etag_get(&tag)),
            Err(HostedError::Refused(200)),
            "{bad:?}"
        );
        assert_eq!(
            range_response(&etag_range(&tag)).map(|_| ()),
            Err(HostedError::Refused(206)),
            "{bad:?}"
        );
        let page = format!(r#"{{"items":[{}],"next":null,"cursor":"c"}}"#, with(bad));
        assert_eq!(
            list_response(&json(200, &page)),
            Err(HostedError::Refused(200)),
            "{bad:?}"
        );
        let row = format!(r#"{{"changes":[{}],"cursor":"c","more":false}}"#, with(bad));
        assert_eq!(
            changes_response(&json(200, &row)),
            Err(HostedError::Refused(200)),
            "{bad:?}"
        );
        let gone = format!(
            r#"{{"changes":[{{"key":{file:?},"version":{bad:?},"gone":true}}],"cursor":"c","more":false}}"#
        );
        assert_eq!(
            changes_response(&json(200, &gone)),
            Err(HostedError::Refused(200)),
            "{bad:?}"
        );
        let stored = format!(r#"{{"object":{}}}"#, with(bad));
        assert_eq!(
            put_response(&json(201, &stored)),
            Err(HostedError::Unusable(201)),
            "{bad:?}"
        );
        assert_eq!(
            upload_complete_response(&json(201, &stored)),
            Err(HostedError::Unusable(201)),
            "{bad:?}"
        );
        let appended = format!(r#"{{"object":{}}}"#, history_row(bad));
        assert_eq!(
            history_append_response(&json(201, &appended), &history),
            Err(HostedError::Unusable(201)),
            "{bad:?}"
        );
        let clash = format!(
            r#"{{"error":"precondition_failed","current":{}}}"#,
            with(bad)
        );
        assert_eq!(
            put_response(&json(412, &clash)),
            Ok(Reply::Precondition {
                current: Current::Unknown
            }),
            "{bad:?}"
        );
    }
}

#[test]
fn b1_an_append_receipt_for_another_key_is_unusable() {
    let history = key_remote("h/abcdefgh/0000000000001");
    let other = descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa")
        .replace("f/baaaaaaaaaaaaaaaaaaaaaaaaa", "h/abcdefgh/0000000000002");
    assert_eq!(
        history_append_response(&json(201, &format!(r#"{{"object":{other}}}"#)), &history),
        Err(HostedError::Unusable(201))
    );
}

fn key_remote(text: &str) -> Key {
    Key::parse_remote(text).expect("test key parses")
}
