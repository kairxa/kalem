mod common;

use common::{array_field, hex, hex_field, sha256_hex, spec, str_field, u64_field};
use kalem_sync_engine::crypto::derive as schedule;
use kalem_sync_engine::crypto::envelope::{
    Context, OpenReason, aad, header, open, seal, seal_p, seal_with_prefix,
};
use kalem_sync_engine::crypto::ids::{bid, decode_id, encode_id, iid, oid, project_claim};
use kalem_sync_engine::crypto::kdf::{KDF_FLOOR, KdfError, KdfParams, argon2id, check_floor};
use kalem_sync_engine::crypto::multipart::{multipart_hash, part_hash};
use kalem_sync_engine::crypto::recovery::{
    RecoveryError, decode_recovery, encode_recovery, recovery_check,
};
use kalem_sync_engine::crypto::secret::{
    AccountKey, BlobKey, IdentKey, NameKey, ProjectClaimKey, ProjectKey, RecoveryR, RecoveryUnseal,
    UnlockKey,
};
use kalem_sync_engine::crypto::unicode::{LoginKind, fold, fold_login, fold_path, skeleton};
use kalem_sync_engine::crypto::wrap::{open_device_label, open_wrap_pw, open_wrap_rec};
use serde_json::Value;

fn file(name: &str, text: &str) -> Value {
    let v: Value = serde_json::from_str(text).expect("valid vector JSON");
    assert_eq!(
        v.get("contract").and_then(Value::as_str),
        Some("0.15"),
        "{name}: contract"
    );
    v
}

#[test]
fn all_vectors_use_current_contract_version() {
    for (name, text) in [
        ("fold", include_str!("vectors/fold.json")),
        ("skeleton", include_str!("vectors/skeleton.json")),
        ("salt", include_str!("vectors/salt.json")),
        ("argon2id", include_str!("vectors/argon2id.json")),
        ("derive", include_str!("vectors/derive.json")),
        ("recovery", include_str!("vectors/recovery.json")),
        ("ids", include_str!("vectors/ids.json")),
        ("seal", include_str!("vectors/seal.json")),
        ("open-fail", include_str!("vectors/open-fail.json")),
        ("multipart", include_str!("vectors/multipart.json")),
        ("history", include_str!("vectors/history.json")),
        (
            "history-writer",
            include_str!("vectors/history-writer.json"),
        ),
    ] {
        file(name, text);
    }
    assert_eq!(
        sha256_hex(include_bytes!(
            "vectors/third_party/xchacha20_poly1305_test.json"
        )),
        "a79de072571b90eb40c3a63ce0c7f75dcb4b62323c8870228e1f61dcc61d63a9"
    );
}

#[path = "common/history_vectors.rs"]
mod history_vectors;

#[test]
fn fold_vectors() {
    let v = file("fold", include_str!("vectors/fold.json"));
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 40);
    for case in cases {
        let name = str_field(case, "fold", "name");
        let input = str_field(case, name, "input");
        let folded = fold(input);
        match str_field(case, name, "result") {
            "ok" => {
                let expected = str_field(case, name, "fold");
                assert_eq!(folded.as_deref(), Some(expected), "{name}");
                assert_eq!(
                    folded.unwrap().as_bytes(),
                    hex_field(case, name, "foldUtf8").as_slice(),
                    "{name}: utf8"
                );
            }
            "login_invalid" => assert_eq!(folded, None, "{name}"),
            r => panic!("{name}: unknown result {r}"),
        }
        let username = fold_login(LoginKind::Username, input).is_some();
        assert_eq!(
            username,
            str_field(case, name, "username") == "ok",
            "{name}: username"
        );
    }
}

#[test]
fn skeleton_vectors() {
    let v = file("skeleton", include_str!("vectors/skeleton.json"));
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 16);
    for case in cases {
        let name = str_field(case, "skeleton", "name");
        for side in ['a', 'b'] {
            let typed = str_field(case, name, &format!("{side}"));
            let folded = str_field(
                case,
                name,
                &format!("fold{side}", side = side.to_uppercase()),
            );
            assert_eq!(fold(typed).as_deref(), Some(folded), "{name}.{side}: fold");
            let skel = str_field(
                case,
                name,
                &format!("skeleton{side}", side = side.to_uppercase()),
            );
            assert_eq!(skeleton(folded), skel, "{name}.{side}: skeleton");
        }
        let collide = case["collide"].as_bool().expect("collide");
        let a = str_field(case, name, "skeletonA");
        let b = str_field(case, name, "skeletonB");
        assert_eq!(a == b, collide, "{name}: collide");
    }
}

#[test]
fn salt_vectors() {
    let v = file("salt", include_str!("vectors/salt.json"));
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 8);
    for case in cases {
        let name = str_field(case, "salt", "name");
        let own = case["own"].as_bool().expect("own");
        let folded = if own {
            assert!(case["login"].is_null(), "{name}: own login is null");
            assert_eq!(str_field(case, name, "fold"), "", "{name}: own fold");
            String::new()
        } else {
            let login = str_field(case, name, "login");
            let folded = fold(login).expect("fixture logins fold");
            assert_eq!(folded, str_field(case, name, "fold"), "{name}: fold");
            folded
        };
        let server_salt: [u8; 16] = array_field(case, name, "serverSalt");
        assert_eq!(
            schedule::salt_input(&folded, &server_salt),
            hex_field(case, name, "input"),
            "{name}: input"
        );
        assert_eq!(
            schedule::salt(&folded, &server_salt).as_slice(),
            hex_field(case, name, "salt").as_slice(),
            "{name}: salt"
        );
    }
}

#[test]
fn argon2id_vectors() {
    let v = file("argon2id", include_str!("vectors/argon2id.json"));
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 17);
    for case in cases {
        let name = str_field(case, "argon2id", "name");
        if case.get("type").and_then(Value::as_str) == Some("params") {
            let params = params_args(case, name);
            let salt_ok = u64_field(case, name, "saltLen") == 16;
            let verdict = match (check_floor(&params), salt_ok) {
                (Ok(()), true) => None,
                (Err(KdfError::TooWeak), true) => Some("too_weak"),
                _ => Some("invalid"),
            };
            assert_eq!(
                verdict,
                case["reason"].as_str(),
                "{name}: verdict (expected {})",
                str_field(case, name, "result")
            );
            assert_eq!(
                verdict.is_none(),
                str_field(case, name, "result") == "valid",
                "{name}: result"
            );
            continue;
        }
        let password = hex_field(case, name, "password");
        let salt: [u8; 16] = array_field(case, name, "salt");
        let params = KdfParams {
            m: u64_field(case, name, "m") as u32,
            t: u64_field(case, name, "t") as u32,
            p: u64_field(case, name, "p") as u32,
        };
        let tag = hex_field(case, name, "tag");
        if case["passwordText"].is_null() {
            let secret = hex_field(case, name, "secret");
            let ad = hex_field(case, name, "ad");
            let mut builder = argon2::ParamsBuilder::new();
            builder
                .m_cost(params.m)
                .t_cost(params.t)
                .p_cost(params.p)
                .output_len(32);
            if !ad.is_empty() {
                builder.data(argon2::AssociatedData::new(&ad).expect("short AD"));
            }
            let params = argon2::Params::try_from(builder).expect("RFC params");
            let argon = argon2::Argon2::new_with_secret(
                &secret,
                argon2::Algorithm::Argon2id,
                argon2::Version::V0x13,
                params,
            )
            .expect("short secret");
            let mut out = [0u8; 32];
            argon
                .hash_password_into(&password, &salt, &mut out)
                .expect("RFC hash");
            assert_eq!(out.as_slice(), tag.as_slice(), "{name}");
            assert!(matches!(
                argon2id(&password, &salt, &params_args(case, name)),
                Err(KdfError::TooWeak)
            ));
            continue;
        }
        let params = KdfParams::new(
            "argon2id",
            u64_field(case, name, "version") as u32,
            params.m,
            params.t,
            params.p,
        )
        .unwrap_or_else(|e| panic!("{name}: vector params parse: {e}"));
        assert_eq!(params, KDF_FLOOR, "{name}: our settings");
        assert_eq!(u64_field(case, name, "tagLength"), 32, "{name}: tagLength");
        assert!(
            hex_field(case, name, "secret").is_empty(),
            "{name}: no secret"
        );
        assert!(hex_field(case, name, "ad").is_empty(), "{name}: no AD");
        let text = str_field(case, name, "passwordText");
        assert_eq!(
            schedule::password_bytes(text).as_slice(),
            password.as_slice(),
            "{name}: password bytes"
        );
        let folded = if case["login"].is_null() {
            assert_eq!(case["own"], true, "{name}: null login means own storage");
            String::new()
        } else {
            fold(str_field(case, name, "login")).expect("fixture logins fold")
        };
        let server_salt: [u8; 16] = array_field(case, name, "serverSalt");
        assert_eq!(
            schedule::salt(&folded, &server_salt).as_slice(),
            salt.as_slice(),
            "{name}: salt"
        );
        let master = schedule::master(text, &salt, &params, None).expect("above the floor");
        assert_eq!(master.expose().as_slice(), tag.as_slice(), "{name}: master");
        assert_eq!(
            schedule::auth_key(&master).expose().as_slice(),
            hex_field(case, name, "authKey").as_slice(),
            "{name}: authKey"
        );
        assert_eq!(
            schedule::unlock_key(&master).expose().as_slice(),
            hex_field(case, name, "unlockKey").as_slice(),
            "{name}: unlockKey"
        );
    }
}

fn params_args(case: &Value, name: &str) -> KdfParams {
    KdfParams {
        m: u64_field(case, name, "m") as u32,
        t: u64_field(case, name, "t") as u32,
        p: u64_field(case, name, "p") as u32,
    }
}

#[test]
fn derive_vectors() {
    let v = file("derive", include_str!("vectors/derive.json"));
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 10);
    for case in cases {
        let value = str_field(case, "derive", "value");
        let ctx = str_field(case, value, "ctx");
        let input = hex_field(case, value, "input");
        let full = schedule::derive(ctx, &input);
        assert_eq!(
            full.as_slice(),
            hex_field(case, value, "derive").as_slice(),
            "{value}: derive"
        );
        let length = u64_field(case, value, "length") as usize;
        assert_eq!(
            &full[..length],
            hex_field(case, value, "output").as_slice(),
            "{value}: output"
        );
        if value == "identKey" {
            let pk =
                ProjectKey::from_bytes(zeroize::Zeroizing::new(array_field(case, value, "input")));
            assert_eq!(
                schedule::ident_key(&pk).expose().as_slice(),
                hex_field(case, value, "output").as_slice(),
                "{value}: ident_key"
            );
        }
        if value == "projectClaimKey" {
            let ak =
                AccountKey::from_bytes(zeroize::Zeroizing::new(array_field(case, value, "input")));
            assert_eq!(
                schedule::project_claim_key(&ak).expose().as_slice(),
                hex_field(case, value, "output").as_slice(),
                "{value}: project_claim_key"
            );
        }
    }
}

#[test]
fn recovery_vectors() {
    let v = file("recovery", include_str!("vectors/recovery.json"));
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 27);
    for case in cases {
        let name = case.get("name").and_then(Value::as_str).unwrap_or("decode");
        match str_field(case, name, "type") {
            "encode" => {
                let r: [u8; 16] = array_field(case, name, "r");
                let key = RecoveryR::from_bytes(zeroize::Zeroizing::new(r));
                assert_eq!(
                    blake3::hash(&r).as_bytes().as_slice(),
                    hex_field(case, name, "blake3").as_slice(),
                    "{name}: blake3"
                );
                assert_eq!(
                    u64::from(recovery_check(&r)),
                    u64_field(case, name, "check"),
                    "{name}: check"
                );
                assert_eq!(
                    encode_recovery(&key).as_str(),
                    str_field(case, name, "display"),
                    "{name}: display"
                );
            }
            "decode" => {
                let input = str_field(case, name, "input");
                match str_field(case, name, "result") {
                    "ok" => {
                        let r = decode_recovery(input).expect("decodes");
                        assert_eq!(
                            r.expose().as_slice(),
                            hex_field(case, name, "r").as_slice(),
                            "{input:?}"
                        );
                    }
                    "error" => {
                        let expected = match str_field(case, name, "error") {
                            "char" => RecoveryError::Char,
                            "length" => RecoveryError::Length,
                            "first_char" => RecoveryError::FirstChar,
                            "check" => RecoveryError::Check,
                            e => panic!("{name}: unknown error {e}"),
                        };
                        assert_eq!(
                            decode_recovery(input).map(|_| ()),
                            Err(expected),
                            "{input:?}"
                        );
                    }
                    r => panic!("{name}: unknown result {r}"),
                }
            }
            t => panic!("{name}: unknown type {t}"),
        }
    }
}

#[test]
fn ids_vectors() {
    let v = file("ids", include_str!("vectors/ids.json"));
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 62);
    for case in cases {
        let name = case.get("name").and_then(Value::as_str).unwrap_or("ids");
        match str_field(case, name, "type") {
            "foldPath" => {
                let path = str_field(case, name, "path");
                let folded = fold_path(path);
                assert_eq!(folded, str_field(case, name, "foldPath"), "{name}");
                assert_eq!(
                    folded.as_bytes(),
                    hex_field(case, name, "foldPathUtf8").as_slice(),
                    "{name}: utf8"
                );
            }
            "oid" => {
                let key = NameKey::from_bytes(zeroize::Zeroizing::new(array_field(
                    case, name, "nameKey",
                )));
                let path = str_field(case, name, "path");
                assert_eq!(
                    fold_path(path),
                    str_field(case, name, "foldPath"),
                    "{name}: foldPath"
                );
                assert_eq!(oid(&key, path), str_field(case, name, "oid"), "{name}: oid");
            }
            "iid" => {
                let key = IdentKey::from_bytes(zeroize::Zeroizing::new(array_field(
                    case, name, "identKey",
                )));
                let ident = str_field(case, name, "ident");
                assert_eq!(
                    iid(&key, ident),
                    str_field(case, name, "iid"),
                    "{name}: iid"
                );
            }
            "projectClaim" => {
                let key = ProjectClaimKey::from_bytes(zeroize::Zeroizing::new(array_field(
                    case,
                    name,
                    "projectClaimKey",
                )));
                let project_id = str_field(case, name, "projectId");
                assert_eq!(
                    project_claim(&key, project_id),
                    str_field(case, name, "projectClaim"),
                    "{name}: projectClaim"
                );
            }
            "bid" => {
                let key = BlobKey::from_bytes(zeroize::Zeroizing::new(array_field(
                    case, name, "blobKey",
                )));
                let content = spec(&case["content"]);
                assert_eq!(
                    bid(&key, &content),
                    str_field(case, name, "bid"),
                    "{name}: bid"
                );
            }
            "id" => {
                let bytes: [u8; 16] = array_field(case, name, "bytes");
                assert_eq!(encode_id(&bytes), str_field(case, name, "id"), "{name}: id");
            }
            "idDecode" => {
                let text = str_field(case, name, "text");
                match str_field(case, name, "result") {
                    "ok" => assert_eq!(
                        decode_id(text).as_ref().map(|b| b.as_slice()),
                        Some(hex_field(case, name, "bytes").as_slice()),
                        "{text:?}"
                    ),
                    "invalid" => assert_eq!(decode_id(text), None, "{text:?}"),
                    r => panic!("{name}: unknown result {r}"),
                }
            }
            t => panic!("{name}: unknown type {t}"),
        }
    }
}

fn seal_context(case: &Value, id: &str) -> Context {
    Context::new(
        str_field(case, id, "purpose"),
        str_field(case, id, "scope"),
        str_field(case, id, "keyString"),
    )
}

fn seal_case_object(seals: &Value, id: &str) -> Vec<u8> {
    let case = seals["cases"]
        .as_array()
        .expect("seal cases")
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no seal case {id}"));
    if !case["object"].is_null() {
        return hex_field(case, id, "object");
    }
    let key: [u8; 32] = array_field(case, id, "key");
    let prefix: [u8; 19] = array_field(case, id, "prefix");
    let ctx = seal_context(case, id);
    let meta = hex_field(case, id, "meta");
    let payload = spec(&case["payload"]);
    let object = seal_with_prefix(&key, &prefix, &ctx, &meta, &payload).expect("seals");
    assert_eq!(
        object.len() as u64,
        u64_field(case, id, "objectLength"),
        "{id}: rebuilt length"
    );
    assert_eq!(
        sha256_hex(&object),
        str_field(case, id, "objectSha256"),
        "{id}: rebuilt sha256"
    );
    object
}

#[test]
fn seal_vectors() {
    let v = file("seal", include_str!("vectors/seal.json"));
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 21);
    for case in cases {
        let id = str_field(case, "seal", "id");
        let key: [u8; 32] = array_field(case, id, "key");
        let prefix: [u8; 19] = array_field(case, id, "prefix");
        let ctx = seal_context(case, id);
        let hdr = header(&prefix);
        assert_eq!(
            hdr.as_slice(),
            hex_field(case, id, "header").as_slice(),
            "{id}: header"
        );
        assert_eq!(
            str_field(case, id, "scope").as_bytes(),
            hex_field(case, id, "scopeUtf8").as_slice(),
            "{id}: scopeUtf8"
        );
        assert_eq!(
            aad(&hdr, &ctx).expect("AAD fits").as_slice(),
            hex_field(case, id, "aad").as_slice(),
            "{id}: aad"
        );
        let meta = hex_field(case, id, "meta");
        assert_eq!(
            std::str::from_utf8(&meta).expect("meta is UTF-8"),
            str_field(case, id, "metaText"),
            "{id}: metaText"
        );
        let payload = spec(&case["payload"]);
        assert_eq!(
            payload.len() as u64,
            u64_field(case, id, "payloadLength"),
            "{id}: payloadLength"
        );
        let object = seal_with_prefix(&key, &prefix, &ctx, &meta, &payload).expect("seals");
        let p_len = 4 + meta.len() + payload.len();
        assert_eq!(
            p_len as u64,
            u64_field(case, id, "pLength"),
            "{id}: pLength"
        );
        assert_eq!(
            p_len.div_ceil(65_536) as u64,
            u64_field(case, id, "chunks"),
            "{id}: chunks"
        );
        assert_eq!(
            object.len() as u64,
            u64_field(case, id, "objectLength"),
            "{id}: objectLength"
        );
        assert_eq!(
            sha256_hex(&object),
            str_field(case, id, "objectSha256"),
            "{id}: objectSha256"
        );
        if !case["object"].is_null() {
            assert_eq!(
                object.as_slice(),
                hex_field(case, id, "object").as_slice(),
                "{id}: object"
            );
        }
        let opened = open(&object, &key, &ctx).unwrap_or_else(|e| panic!("{id}: opens: {e}"));
        assert_eq!(opened.meta.as_slice(), meta.as_slice(), "{id}: meta");
        assert_eq!(
            opened.payload.as_slice(),
            payload.as_slice(),
            "{id}: payload"
        );
        if !case["content"].is_null() {
            let content = spec(&case["content"]);
            let inflated = miniz_oxide::inflate::decompress_to_vec(&payload).expect("inflates");
            assert_eq!(inflated.as_slice(), content.as_slice(), "{id}: content");
        }
    }
}

fn open_reason(s: &str) -> OpenReason {
    match s {
        "truncated" => OpenReason::Truncated,
        "magic" => OpenReason::Magic,
        "version" => OpenReason::Version,
        "chunk_log2" => OpenReason::ChunkLog2,
        "too_many_chunks" => OpenReason::TooManyChunks,
        "tag" => OpenReason::Tag,
        "meta_length" => OpenReason::MetaLength,
        "meta_json" => OpenReason::MetaJson,
        "meta_v" | "newer" => OpenReason::MetaV,
        r => panic!("unknown reason {r}"),
    }
}

#[test]
fn open_fail_vectors() {
    let seals = file("seal", include_str!("vectors/seal.json"));
    let v = file("open-fail", include_str!("vectors/open-fail.json"));
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 40);
    for case in cases {
        let id = str_field(case, "open-fail", "id");
        let key: [u8; 32] = array_field(case, id, "key");
        let prefix: [u8; 19] = array_field(case, id, "prefix");
        let ctx = seal_context(case, id);
        let object = if case["base"].is_null() {
            seal_p(&key, &prefix, &ctx, &spec(&case["p"])).expect("bad P still seals")
        } else {
            let base = str_field(case, id, "base");
            let mut object = seal_case_object(&seals, base);
            for m in case["mutations"].as_array().expect("mutations") {
                let op = str_field(m, id, "op");
                match op {
                    "flip" => {
                        let at = u64_field(m, id, "offset") as usize;
                        let bit = u64_field(m, id, "bit");
                        object[at] ^= 1 << bit;
                    }
                    "set" => {
                        let at = u64_field(m, id, "offset") as usize;
                        let bytes = hex_field(m, id, "hex");
                        object[at..at + bytes.len()].copy_from_slice(&bytes);
                    }
                    "truncate" => object.truncate(u64_field(m, id, "length") as usize),
                    "append" => object.extend_from_slice(&hex_field(m, id, "hex")),
                    "swap" => {
                        let a = u64_field(m, id, "a") as usize;
                        let b = u64_field(m, id, "b") as usize;
                        let len = u64_field(m, id, "length") as usize;
                        assert!(a + len <= b, "{id}: swap order");
                        for i in 0..len {
                            object.swap(a + i, b + i);
                        }
                    }
                    "reseal" => {
                        use chacha20poly1305::aead::{Aead, KeyInit, Payload as AeadPayload};
                        let base_case = seals["cases"]
                            .as_array()
                            .expect("seal cases")
                            .iter()
                            .find(|c| c["id"] == case["base"])
                            .expect("base case");
                        let base_key: [u8; 32] = array_field(base_case, base, "key");
                        let base_prefix: [u8; 19] = array_field(base_case, base, "prefix");
                        let base_ctx = seal_context(base_case, base);
                        let base_meta = hex_field(base_case, base, "meta");
                        let base_payload = spec(&base_case["payload"]);
                        let mut p = Vec::with_capacity(4 + base_meta.len() + base_payload.len());
                        p.extend_from_slice(&(base_meta.len() as u32).to_be_bytes());
                        p.extend_from_slice(&base_meta);
                        p.extend_from_slice(&base_payload);
                        let chunk = u64_field(m, id, "chunk") as usize;
                        let last = m["last"].as_bool().expect("last");
                        let plain: Vec<u8> = p.chunks(65_536).nth(chunk).expect("chunk").to_vec();
                        let base_ad = aad(&header(&base_prefix), &base_ctx).expect("base AAD");
                        let mut nonce = [0u8; 24];
                        nonce[..19].copy_from_slice(&base_prefix);
                        nonce[19..23].copy_from_slice(&(chunk as u32).to_be_bytes());
                        nonce[23] = u8::from(last);
                        let array: chacha20poly1305::Key = base_key.into();
                        let cipher = chacha20poly1305::XChaCha20Poly1305::new(&array);
                        let narray: chacha20poly1305::XNonce = nonce.into();
                        let sealed = cipher
                            .encrypt(
                                &narray,
                                AeadPayload {
                                    msg: &plain,
                                    aad: &base_ad,
                                },
                            )
                            .expect("reseal");
                        let at = 25 + 65_552 * chunk;
                        assert!(object.len() >= at + sealed.len(), "{id}: reseal fits");
                        object.splice(at..at + sealed.len(), sealed);
                    }
                    o => panic!("{id}: unknown op {o}"),
                }
            }
            object
        };
        assert_eq!(
            object.len() as u64,
            u64_field(case, id, "objectLength"),
            "{id}: objectLength"
        );
        assert_eq!(
            sha256_hex(&object),
            str_field(case, id, "objectSha256"),
            "{id}: objectSha256"
        );
        if !case["object"].is_null() {
            assert_eq!(
                object.as_slice(),
                hex_field(case, id, "object").as_slice(),
                "{id}: object"
            );
        }
        let reason = str_field(case, id, "reason");
        let expected = open_reason(reason);
        let expected_chunk = if case["chunk"].is_null() {
            None
        } else {
            Some(case["chunk"].as_u64().expect("chunk") as u32)
        };
        match open(&object, &key, &ctx) {
            Ok(_) => panic!("{id}: must fail, opened"),
            Err(e) => {
                assert_eq!((e.reason, e.chunk), (expected, expected_chunk), "{id}");
                if expected == OpenReason::MetaV {
                    assert_eq!(e.newer, reason == "newer", "{id}: authenticated newer");
                }
            }
        }
    }
}

#[test]
fn multipart_vectors() {
    let v = file("multipart", include_str!("vectors/multipart.json"));
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 7);
    for case in cases {
        let name = str_field(case, "multipart", "name");
        let part_size = u64_field(case, name, "partSize") as usize;
        let content = spec(&case["content"]);
        assert_eq!(
            content.len() as u64,
            u64_field(case, name, "size"),
            "{name}: size"
        );
        let parts: Vec<&[u8]> = if u64_field(case, name, "parts") == 1 {
            vec![&content]
        } else {
            content.chunks(part_size).collect()
        };
        let digests: Vec<[u8; 32]> = parts.iter().map(|p| part_hash(p)).collect();
        assert_eq!(
            digests.len() as u64,
            u64_field(case, name, "parts"),
            "{name}: parts"
        );
        let expected = case["partSha256"].as_array().expect("partSha256");
        assert_eq!(digests.len(), expected.len(), "{name}: part count");
        for (got, want) in digests.iter().zip(expected) {
            assert_eq!(
                got.as_slice(),
                hex(want.as_str().expect("sha")).as_slice(),
                "{name}: part"
            );
        }
        assert_eq!(
            multipart_hash(&digests).expect("parts").as_slice(),
            hex_field(case, name, "hash").as_slice(),
            "{name}: hash"
        );
    }
}

#[test]
fn wycheproof_xchacha20_poly1305() {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload as AeadPayload};
    let v: Value = serde_json::from_str(include_str!(
        "vectors/third_party/xchacha20_poly1305_test.json"
    ))
    .expect("wycheproof");
    assert_eq!(v["algorithm"], "XCHACHA20-POLY1305");
    let mut n = 0;
    for group in v["testGroups"].as_array().expect("groups") {
        for t in group["tests"].as_array().expect("tests") {
            let id = t["tcId"].as_u64().expect("tcId");
            let key = hex(t["key"].as_str().expect("key"));
            let iv = hex(t["iv"].as_str().expect("iv"));
            let aad = hex(t["aad"].as_str().expect("aad"));
            let msg = hex(t["msg"].as_str().expect("msg"));
            let mut ct = hex(t["ct"].as_str().expect("ct"));
            ct.extend_from_slice(&hex(t["tag"].as_str().expect("tag")));
            let valid = t["result"].as_str().expect("result") == "valid";
            if iv.len() != 24 || key.len() != 32 {
                assert!(!valid, "tc{id}: off-size vectors are invalid");
                n += 1;
                continue;
            }
            let key_array: chacha20poly1305::Key = <[u8; 32]>::try_from(key).expect("32").into();
            let cipher = chacha20poly1305::XChaCha20Poly1305::new(&key_array);
            let iv_array: chacha20poly1305::XNonce = <[u8; 24]>::try_from(iv).expect("24").into();
            match cipher.decrypt(
                &iv_array,
                AeadPayload {
                    msg: &ct,
                    aad: &aad,
                },
            ) {
                Ok(plain) => {
                    assert!(valid, "tc{id}: must fail, decrypted");
                    assert_eq!(plain.as_slice(), msg.as_slice(), "tc{id}: msg");
                    let sealed = cipher
                        .encrypt(
                            &iv_array,
                            AeadPayload {
                                msg: &msg,
                                aad: &aad,
                            },
                        )
                        .expect("encrypts");
                    assert_eq!(sealed.as_slice(), ct.as_slice(), "tc{id}: ct");
                }
                Err(_) => assert!(!valid, "tc{id}: valid vector failed"),
            }
            n += 1;
        }
    }
    assert_eq!(n, 315);
}

#[test]
fn seal_open_roundtrip_and_tamper() {
    use kalem_sync_engine::crypto::secret::random_array;
    use zeroize::Zeroizing;
    let key: Zeroizing<[u8; 32]> = random_array().expect("random");
    let ctx = Context::new(
        "file",
        "3cgsrdpukeqcwpu2q56j5p5ffy",
        "f/ed7mdckwczcdaiozg5foeqj4ni",
    );
    let meta = br#"{"v":1,"kind":"file","path":"Bab 1/Adegan.md"}"#;
    for size in [0usize, 1, 1_000, 70_000] {
        let payload: Vec<u8> = (0..size as u64).map(|i| (i % 251) as u8).collect();
        let object = seal(&key, &ctx, meta, &payload).expect("seals");
        let again = seal(&key, &ctx, meta, &payload).expect("seals");
        assert_ne!(object, again);
        let opened = open(&object, &key, &ctx).expect("opens");
        assert_eq!(opened.meta.as_slice(), &meta[..]);
        assert_eq!(opened.payload.as_slice(), payload.as_slice());
        let mut offsets = vec![
            0usize,
            4,
            5,
            6,
            24,
            25,
            26,
            object.len() - 1,
            object.len() - 17,
        ];
        if object.len() > 70_000 {
            offsets.extend([40_000, 65_577, 65_578]);
        }
        offsets.sort_unstable();
        offsets.dedup();
        for at in offsets {
            let mut bad = object.clone();
            bad[at] ^= 0x01;
            assert!(
                open(&bad, &key, &ctx).is_err(),
                "size {size} offset {at} must fail"
            );
        }
        for bad_ctx in [
            Context::new(
                "blob",
                "3cgsrdpukeqcwpu2q56j5p5ffy",
                "f/ed7mdckwczcdaiozg5foeqj4ni",
            ),
            Context::new(
                "file",
                "other-scope-aaaaaaaaaaaaaaaa",
                "f/ed7mdckwczcdaiozg5foeqj4ni",
            ),
            Context::new("file", "3cgsrdpukeqcwpu2q56j5p5ffy", "f/other"),
        ] {
            assert!(
                open(&object, &key, &bad_ctx).is_err(),
                "size {size}: wrong AAD must fail"
            );
        }
        let mut bad_key = *key;
        bad_key[0] ^= 0x01;
        assert!(
            open(&object, &bad_key, &ctx).is_err(),
            "size {size}: wrong key must fail"
        );
    }
}

#[test]
fn recovery_roundtrip_and_variants() {
    use kalem_sync_engine::crypto::secret::random_array;
    use zeroize::Zeroizing;
    for _ in 0..8 {
        let r: Zeroizing<[u8; 16]> = random_array().expect("random");
        let key = RecoveryR::from_bytes(Zeroizing::new(*r));
        let display = encode_recovery(&key);
        assert_eq!(decode_recovery(&display).expect("roundtrip").expose(), &*r);
        assert_eq!(
            decode_recovery(&display.to_ascii_lowercase())
                .expect("lowercase")
                .expose(),
            &*r
        );
        assert_eq!(
            decode_recovery(&display.replace('-', " "))
                .expect("spaces")
                .expose(),
            &*r
        );
        assert_eq!(
            decode_recovery(&display.replace('-', ""))
                .expect("bare")
                .expose(),
            &*r
        );
        let subbed = display.replace('1', "I").replace('0', "O");
        assert_eq!(decode_recovery(&subbed).expect("look-alikes").expose(), &*r);
        let bare: String = display.chars().filter(|&c| c != '-').collect();
        let mut bad: Vec<char> = bare.chars().collect();
        bad[0] = '8';
        assert_eq!(
            decode_recovery(&bad.into_iter().collect::<String>()).map(|_| ()),
            Err(RecoveryError::FirstChar)
        );
    }
}

#[test]
#[ignore = "timing: argon2id 64 MiB t=3 p=4 under 1 s on desktop"]
fn argon2id_timing() {
    use std::time::Instant;
    let folded = fold("Pena Biru").expect("folds");
    let salt = schedule::salt(&folded, &[0x42u8; 16]);
    let start = Instant::now();
    let _ =
        schedule::master("kata sandi yang cukup panjang", &salt, &KDF_FLOOR, None).expect("hashes");
    let elapsed = start.elapsed();
    println!("argon2id 64 MiB t=3 p=4: {elapsed:?}");
    assert!(
        elapsed < std::time::Duration::from_secs(1),
        "argon2id over its 1 s desktop budget: {elapsed:?}"
    );
}

fn seal_case<'a>(seals: &'a Value, id: &str) -> &'a Value {
    seals["cases"]
        .as_array()
        .expect("seal cases")
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no seal case {id}"))
}

#[test]
fn open_known_wrap_pw() {
    let seals = file("seal", include_str!("vectors/seal.json"));
    let case = seal_case(&seals, "wrap-pw");
    let unlock =
        UnlockKey::from_bytes(zeroize::Zeroizing::new(array_field(case, "wrap-pw", "key")));
    let scope = str_field(case, "wrap-pw", "scope");
    let object = hex_field(case, "wrap-pw", "object");
    let back = open_wrap_pw(&unlock, scope, &object).expect("opens");
    let expected = hex("ac4abb2eedbb40e6c7ea19bd7a6c565a04af5a16814f39516fe581a352783daf");
    assert_eq!(back.expose().as_slice(), expected.as_slice());
}

#[test]
fn open_known_wrap_rec() {
    let seals = file("seal", include_str!("vectors/seal.json"));
    let case = seal_case(&seals, "wrap-rec");
    let unseal = RecoveryUnseal::from_bytes(zeroize::Zeroizing::new(array_field(
        case, "wrap-rec", "key",
    )));
    let scope = str_field(case, "wrap-rec", "scope");
    let object = hex_field(case, "wrap-rec", "object");
    let back = open_wrap_rec(&unseal, scope, &object).expect("opens");
    let expected = hex("ac4abb2eedbb40e6c7ea19bd7a6c565a04af5a16814f39516fe581a352783daf");
    assert_eq!(back.expose().as_slice(), expected.as_slice());
}

#[test]
fn open_known_device_label() {
    let seals = file("seal", include_str!("vectors/seal.json"));
    let case = seal_case(&seals, "device-hosted");
    let account = AccountKey::from_bytes(zeroize::Zeroizing::new(array_field(
        case,
        "device-hosted",
        "key",
    )));
    let account_id = str_field(case, "device-hosted", "scope");
    let device_id = str_field(case, "device-hosted", "keyString");
    let object = hex_field(case, "device-hosted", "object");
    let back = open_device_label(&account, account_id, device_id, &object).expect("opens");
    assert_eq!(back, "Laptop Kerja");
}

#[test]
fn open_known_wrap_wrong_scope_fails() {
    let seals = file("seal", include_str!("vectors/seal.json"));
    let fails = file("open-fail", include_str!("vectors/open-fail.json"));
    let case = fails["cases"]
        .as_array()
        .expect("open-fail cases")
        .iter()
        .find(|c| c["id"] == "wrap-wrong-scope")
        .expect("wrap-wrong-scope");
    let unlock = UnlockKey::from_bytes(zeroize::Zeroizing::new(array_field(
        case,
        "wrap-wrong-scope",
        "key",
    )));
    let scope = str_field(case, "wrap-wrong-scope", "scope");
    assert_eq!(scope, "own");
    let object = seal_case_object(&seals, "wrap-pw");
    let err = open_wrap_pw(&unlock, scope, &object)
        .map(|_| ())
        .expect_err("must fail");
    assert_eq!((err.reason, err.chunk), (OpenReason::Tag, Some(0)));
}
