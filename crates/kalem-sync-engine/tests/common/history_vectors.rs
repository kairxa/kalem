use std::collections::{BTreeMap, BTreeSet};

use kalem_sync_engine::{
    crypto::{
        derive,
        encoding::to_b64url,
        envelope::{Context, seal_p},
        ids::{bid, encode_id, iid, oid},
        secret::ProjectKey,
    },
    hist::{self, HistoryKey, Manifest, MaterializeError, Materialized},
    meta::Refusal,
    sim::oracle::history::{Checkpoint, Fault, Head, head},
    vault::VaultKeys,
};
use miniz_oxide::deflate::{compress_to_vec, compress_to_vec_zlib};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::{array_field, file, hex_field, seal_context};
use crate::common::history::{check_maps, open_fixture};

fn cases() -> Vec<Value> {
    file("history", include_str!("../vectors/history.json"))["cases"]
        .as_array()
        .unwrap()
        .clone()
}

fn authored() -> Value {
    serde_json::from_str(include_str!("../vectors/history-authored.json")).unwrap()
}

fn vault(scope: &str) -> VaultKeys {
    let vectors = file("derive", include_str!("../vectors/derive.json"));
    let row = vectors["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["value"] == "nameKey")
        .unwrap();
    let pk = ProjectKey::from_bytes(Zeroizing::new(array_field(row, "nameKey", "input")));
    VaultKeys {
        rpid: scope.to_owned(),
        content: derive::content_key(&pk),
        name: derive::name_key(&pk),
        ident: derive::ident_key(&pk),
        blob: derive::blob_key(&pk),
    }
}

fn production_maps(checkpoint: &Materialized, expected: &Value) {
    let archive: BTreeMap<_, _> = checkpoint
        .archive()
        .iter()
        .map(|(path, row)| {
            (
                path,
                json!([
                    row.blob.id(),
                    row.size,
                    row.live_key.as_ref().map(|k| k.id()),
                    row.ident.as_ref().map(|id| id.as_str())
                ]),
            )
        })
        .collect();
    let witnesses: BTreeMap<_, _> = checkpoint
        .witnesses()
        .iter()
        .map(|(id, stamp)| (encode_id(id), (stamp.counter, stamp.device.as_str())))
        .collect();
    assert_eq!(serde_json::to_value(&archive).unwrap(), expected["archive"]);
    assert_eq!(
        serde_json::to_value(&witnesses).unwrap(),
        expected["witnesses"]
    );
    assert_eq!(
        serde_json::to_value(checkpoint.coverage()).unwrap(),
        expected["coverage"]
    );
}

fn sealed_by_id(cases: &[Value], id: &str) -> (Context, Vec<u8>) {
    let row = cases.iter().find(|row| row["id"] == id).expect("case");
    (seal_context(row, id), hex_field(row, id, "object"))
}

fn prior(cases: &[Value], id: &str) -> (Materialized, Checkpoint) {
    let (context, bytes) = sealed_by_id(cases, id);
    let key = HistoryKey::parse(&context.key_string).unwrap();
    let keys = vault(&context.scope);
    let parent = (id == "prior-delta").then(|| prior(cases, "prior-full"));
    (
        Manifest::open(&keys, &key, &bytes)
            .unwrap()
            .materialize(parent.as_ref().map(|(production, _)| production))
            .unwrap(),
        open_fixture(&bytes, keys.content.expose(), &context)
            .unwrap()
            .checkpoint(parent.as_ref().map(|(_, reference)| reference))
            .unwrap(),
    )
}

#[test]
fn history_oracle_uses_only_wire_primitives() {
    let module = include_str!("../../src/sim/oracle/history.rs");
    let module = module.replace(
        "use crate::crypto::{\n    encoding::from_b64url,\n    envelope::{Context, open},\n    ids::encode_id,\n};",
        "",
    );
    let driver = include_str!("history.rs");
    let driver = driver
        .replace("use kalem_sync_engine::crypto::envelope::Context;", "")
        .replace(
            "use kalem_sync_engine::sim::oracle::history::{self, Checkpoint, Decoded, Fault};",
            "",
        );
    for source in [&module, &driver] {
        for forbidden in [
            "crate::",
            "kalem_sync_engine",
            "super::",
            "include!",
            "#[path",
            "extern crate",
        ] {
            assert!(
                !source.contains(forbidden),
                "History oracle dependency: {forbidden}"
            );
        }
    }
}

#[test]
fn history_pinned_reader_and_independent_cut_oracle() {
    let cases = cases();
    let expected = authored();
    let (before, oracle_before) = prior(&cases, "prior-delta");
    let head_record = before.head_evidence();
    drop(before);
    let mut seen = BTreeSet::new();
    for case in &cases {
        let id = case["id"].as_str().unwrap();
        assert!(seen.insert(id), "duplicate case {id}");
        let cut = &case["context"];
        if id == "latest-head-disappears" {
            assert!(case["object"].is_null());
            assert_eq!(cut["after"], json!([]));
            assert_eq!(oracle_before.identity["counter"], cut["latestHead"]);
            assert_eq!(
                head(
                    None,
                    cut["latestHead"].as_u64().unwrap(),
                    Some(&oracle_before),
                    &BTreeSet::new()
                ),
                Head::Hold
            );
            assert_eq!(case["expected"], "coverage_hold");
            continue;
        }
        let (context, bytes) = sealed_by_id(&cases, id);
        let key = HistoryKey::parse(&context.key_string).unwrap();
        let keys = vault(&context.scope);
        let content_key: [u8; 32] = array_field(case, id, "key");
        assert_eq!(keys.content.expose(), &content_key);
        let production = Manifest::open(&keys, &key, &bytes);
        let oracle = open_fixture(&bytes, &content_key, &context);
        match id {
            "authenticated-newer" | "malformed-version" => {
                let (refusal, fault) = if id == "authenticated-newer" {
                    (Refusal::Newer, Fault::Newer)
                } else {
                    (Refusal::Invalid, Fault::Invalid)
                };
                assert_eq!(production.err(), Some(refusal), "{id}");
                assert_eq!(oracle.err(), Some(fault), "{id}");
            }
            _ => {
                let production = production.unwrap_or_else(|e| panic!("{id}: {e}"));
                assert!(!hist::check_reason(&production.meta().reason).unwrap());
                assert_eq!(
                    production.meta().canonical_json(),
                    case["metaText"].as_str().unwrap().as_bytes(),
                    "{id}"
                );
                assert_eq!(
                    production.payload().canonical_json(),
                    case["payloadText"].as_str().unwrap().as_bytes(),
                    "{id}"
                );
                let parent = cut["parent"].as_str().map(|id| prior(&cases, id));
                let actual = production.materialize(parent.as_ref().map(|(p, _)| p));
                let reference = oracle.unwrap().checkpoint(parent.as_ref().map(|(_, o)| o));
                if id == "delta-needs-missing-parent" {
                    assert_eq!(actual.err(), Some(MaterializeError::MissingBase));
                    assert_eq!(reference.unwrap_err(), Fault::MissingBase);
                    assert_eq!(case["expected"], "incomplete");
                    continue;
                }
                let actual = actual.unwrap();
                let reference = reference.unwrap();
                let expected_maps = match id {
                    "prior-full" => &expected["publishedFull"],
                    "contradictory-head-rewrite" => &expected["contradictoryFull"],
                    "prior-delta"
                    | "full-keeps-missing-parent"
                    | "missing-required-blob"
                    | "equivalent-head-rewrite"
                    | "head-regression" => &expected["publishedDelta"],
                    _ => panic!("unhandled fixture {id}"),
                };
                check_maps(&reference, expected_maps);
                production_maps(&actual, expected_maps);
                let content_id = bid(&keys.blob, b"checkpoint text");
                assert_eq!(case["blobKey"], format!("b/{content_id}"));
                let inventory = if cut["blobPresent"] == true {
                    BTreeSet::from([content_id.as_str()])
                } else {
                    BTreeSet::new()
                };
                let previous = (cut["prior"] == "prior-delta").then_some(&oracle_before);
                let disposition = match head(
                    Some(&reference),
                    cut["latestHead"].as_u64().unwrap(),
                    previous,
                    &inventory,
                ) {
                    Head::Hold => "coverage_hold",
                    Head::WitnessesOnly => "incomplete",
                    Head::Complete => "complete",
                };
                assert_eq!(case["expected"], disposition, "{id}");
                if cut["prior"] == "prior-delta" {
                    let equal = cut["confirmLostSuccess"].as_bool().unwrap();
                    assert_eq!(reference == oracle_before, equal, "{id}");
                    assert_eq!(head_record.matches(&actual), equal, "{id}");
                }
            }
        }
    }
    assert_eq!(seen.len(), 11);
}

fn key_at(n: u64) -> HistoryKey {
    HistoryKey::parse(&format!("h/abcd2345/{n:013}")).unwrap()
}

const META: &str = r#"{"v":2,"kind":"hist","device":"abcd2345","counter":2,"time":15,"reason":"snapshot","title":null,"parent":null,"full":true,"deflate":false,"tx_id":"AAAAAAAAAAAAAAAAAAAAAA"}"#;
const EMPTY: &str = r#"{"files":{},"removed":[],"observations":"","coverage":{"fileMax":5000000,"omitted":{},"unknown":[]}}"#;
const BLOB: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
const LIMIT: usize = 67_108_864;

fn seal_raw(keys: &VaultKeys, ctx: &Context, meta: &str, payload: &[u8], nonce: u8) -> Vec<u8> {
    let mut bytes = (meta.len() as u32).to_be_bytes().to_vec();
    bytes.extend(meta.as_bytes());
    bytes.extend(payload);
    seal_p(keys.content.expose(), &[nonce; 19], ctx, &bytes).unwrap()
}

fn open_local(meta: &str, payload: &[u8]) -> Result<Manifest, Refusal> {
    let key = key_at(2);
    let keys = vault(BLOB);
    let ctx = Context::new("hist", BLOB, &key.wire_key());
    let bytes = seal_raw(&keys, &ctx, meta, payload, 7);
    Manifest::open(&keys, &key, &bytes)
}

fn materialize(
    meta: &str,
    payload: &Value,
    base: Option<&Materialized>,
) -> Result<Materialized, MaterializeError> {
    open_local(meta, payload.to_string().as_bytes())
        .unwrap()
        .materialize(base)
}

fn payload() -> Value {
    serde_json::from_str(EMPTY).unwrap()
}

fn packed(id: u8, counter: u64, device: &[u8; 8]) -> [u8; 32] {
    let mut row = [id; 32];
    row[16..24].copy_from_slice(&counter.to_be_bytes());
    row[24..].copy_from_slice(device);
    row
}

#[test]
fn history_version_is_authenticated_for_the_expected_kind() {
    let key = key_at(2);
    let keys = vault(BLOB);
    let context = Context::new("hist", BLOB, &key.wire_key());
    let newer = META.replace("\"v\":2", "\"v\":3");
    let bytes = seal_raw(&keys, &context, &newer, b"unrecognized payload", 2);
    assert_eq!(
        Manifest::open(&keys, &key, &bytes).err(),
        Some(Refusal::Newer)
    );
    assert_eq!(
        Manifest::open(&keys, &key_at(3), &bytes).err(),
        Some(Refusal::Invalid)
    );
    let other = vault("baaaaaaaaaaaaaaaaaaaaaaaaa");
    assert_eq!(
        Manifest::open(&other, &key, &bytes).err(),
        Some(Refusal::Invalid)
    );
    let wrong = seal_raw(
        &keys,
        &Context::new("file", BLOB, &key.wire_key()),
        &newer,
        EMPTY.as_bytes(),
        3,
    );
    assert_eq!(
        Manifest::open(&keys, &key, &wrong).err(),
        Some(Refusal::Invalid)
    );
    let mut trailing = bytes;
    trailing.push(0);
    assert_eq!(
        Manifest::open(&keys, &key, &trailing).err(),
        Some(Refusal::Invalid)
    );
    for version in ["0", "1", "2e0", "2.0", "9007199254740992", "\"3\""] {
        let bad = META.replace("\"v\":2", &format!("\"v\":{version}"));
        assert_eq!(
            open_local(&bad, EMPTY.as_bytes()).err(),
            Some(Refusal::Invalid),
            "{version}"
        );
    }
    let wrong_kind = newer.replace("\"hist\"", "\"file\"");
    assert_eq!(
        open_local(&wrong_kind, EMPTY.as_bytes()).err(),
        Some(Refusal::Invalid)
    );
}

#[test]
fn history_requires_supported_metadata() {
    assert!(open_local(META, EMPTY.as_bytes()).is_ok());
    for (from, to) in [
        ("\"kind\":\"hist\"", "\"kind\":\"file\""),
        ("\"counter\":2", "\"counter\":3"),
        ("\"counter\":2", "\"counter\":2e0"),
        ("\"device\":\"abcd2345\"", "\"device\":\"bcde2345\""),
        ("\"time\":15", "\"time\":1.5"),
        ("\"time\":15", "\"time\":9007199254740992"),
        ("\"parent\":null", "\"parent\":0"),
        ("\"parent\":null", "\"parent\":2"),
        ("\"parent\":null", "\"parent\":3"),
        ("\"parent\":null", "\"parent\":1.0"),
        ("\"full\":true", "\"full\":false"),
        ("\"full\":true", "\"full\":1"),
        ("\"deflate\":false", "\"deflate\":null"),
        ("\"title\":null", "\"title\":\" \""),
        ("\"title\":null", "\"title\":\" a\""),
        ("\"title\":null", "\"title\":7"),
        ("\"reason\":\"snapshot\"", "\"reason\":\"Bad\""),
        ("AAAAAAAAAAAAAAAAAAAAAA", "AAAAAAAAAAAAAAAAAAAAAA=="),
        ("AAAAAAAAAAAAAAAAAAAAAA", "AAAAAAAAAAAAAAAAAAAAAB"),
        ("AAAAAAAAAAAAAAAAAAAAAA", "AA"),
    ] {
        assert_eq!(
            open_local(&META.replace(from, to), EMPTY.as_bytes()).err(),
            Some(Refusal::Invalid),
            "{to}"
        );
    }
    let manifest = open_local(
        &META.replace("\"title\":null", "\"title\":\"Draft\""),
        EMPTY.as_bytes(),
    )
    .unwrap();
    assert_eq!(manifest.meta().title.as_deref(), Some("Draft"));
}

#[test]
fn history_payload_is_strict_ijson() {
    let valid_depth = format!(
        "{},\"future\":{}0{}}}",
        &EMPTY[..EMPTY.len() - 1],
        "[".repeat(31),
        "]".repeat(31)
    );
    assert!(open_local(META, valid_depth.as_bytes()).is_ok());
    let invalid_depth = format!(
        "{},\"future\":{}0{}}}",
        &EMPTY[..EMPTY.len() - 1],
        "[".repeat(32),
        "]".repeat(32)
    );
    for invalid in [
        EMPTY.replace("\"files\":{}", "\"files\":{},\"files\":{}"),
        EMPTY.replace(
            "\"omitted\":{}",
            r#""omitted":{"A":"excluded","\u0041":"excluded"}"#,
        ),
        EMPTY.replace(
            "\"files\":{}",
            &format!(r#""files":{{"x":["{BLOB}",0,null,null],"x":["{BLOB}",0,null,null]}}"#),
        ),
        EMPTY.replace("\"unknown\":[]", "\"unknown\":[],\"future\":1e400"),
        EMPTY.replace("\"unknown\":[]", r#""unknown":[],"future":"\ud800""#),
        format!("\u{feff}{EMPTY}"),
        format!("{EMPTY} true"),
        invalid_depth,
    ] {
        assert_eq!(
            open_local(META, invalid.as_bytes()).err(),
            Some(Refusal::Invalid),
            "{invalid}"
        );
    }
    assert_eq!(open_local(META, &[0xff]).err(), Some(Refusal::Invalid));
}

#[test]
fn history_archive_paths_and_identity_are_validated() {
    let keys = vault(BLOB);
    let mut p = payload();
    let id = iid(&keys.ident, "Scene_7");
    let path_id = oid(&keys.name, "docs/Story.md");
    p["files"] =
        json!({"docs/Story.md": [BLOB, 10, path_id, null], "Scene.md": [BLOB, 3, id, "Scene_7"]});
    assert!(materialize(META, &p, None).is_ok());
    for files in [
        json!({"docs/Story.md": [BLOB, 10, path_id, "Scene_7"]}),
        json!({"different.md": [BLOB, 10, path_id, null]}),
        json!({"different.md": [BLOB, 10, "bad", null]}),
        json!({"different.md": [BLOB, 10, null, "bad ident"]}),
        json!({"different.md": ["bad", 10, null, null]}),
        json!({"different.md": [BLOB, 10.0, null, null]}),
        json!({"different.md": [BLOB, 10, null]}),
        json!({"../outside": [BLOB, 10, null, null]}),
        json!({"e\u{301}.md": [BLOB, 10, null, null]}),
        json!({"a.md": [BLOB, 10, null, null], "A.md": [BLOB, 10, null, null]}),
        json!({"a-else": [BLOB, 10, null, null], "a/x": [BLOB, 10, null, null], "a": [BLOB, 10, null, null]}),
        json!({"Ch/x": [BLOB, 10, null, null], "ch/y": [BLOB, 10, null, null]}),
    ] {
        p["files"] = files;
        assert_eq!(
            open_local(META, p.to_string().as_bytes()).err(),
            Some(Refusal::Invalid),
            "{p}"
        );
    }
}

#[test]
fn history_whole_coverage_constrains_the_archive() {
    let mut p = payload();
    p["files"]["Story.md"] = json!([BLOB, 5_000_000, null, null]);
    assert!(materialize(META, &p, None).is_ok());
    p["coverage"]["fileMax"] = json!(4_999_999);
    assert_eq!(
        materialize(META, &p, None).err(),
        Some(MaterializeError::Invalid)
    );
    p["coverage"]["fileMax"] = json!(200_000_000);
    p["files"]["Story.md"][1] = json!(20 * 1024 * 1024);
    assert!(materialize(META, &p, None).is_ok());
    p["files"]["Story.md"][1] = json!(20 * 1024 * 1024 + 1);
    assert_eq!(
        materialize(META, &p, None).err(),
        Some(MaterializeError::Invalid)
    );
    p["files"]["Story.md"][1] = json!(0);
    p["coverage"]["omitted"]["Story.md"] = json!("excluded");
    assert_eq!(
        materialize(META, &p, None).err(),
        Some(MaterializeError::Invalid)
    );
    for coverage in [
        json!({"fileMax":0,"omitted":{},"unknown":[]}),
        json!({"fileMax":1,"omitted":{"A":"surprise"},"unknown":[]}),
        json!({"fileMax":1,"omitted":{"../A":"excluded"},"unknown":[]}),
        json!({"fileMax":1,"omitted":{},"unknown":["../A"]}),
        json!({"fileMax":1,"omitted":{},"unknown":["A","A"]}),
    ] {
        p["coverage"] = coverage;
        assert_eq!(
            open_local(META, p.to_string().as_bytes()).err(),
            Some(Refusal::Invalid),
            "{p}"
        );
    }
    for unsafe_path in ["../A", "/abs", "\\abs", "dir//A", "./A", "bad\u{7f}"] {
        p["coverage"] = json!({"fileMax":1,"omitted":{(unsafe_path):"unsupported"},"unknown":[]});
        assert_eq!(
            open_local(META, p.to_string().as_bytes()).err(),
            Some(Refusal::Invalid)
        );
        p["coverage"] = json!({"fileMax":1,"omitted":{},"unknown":[unsafe_path]});
        assert_eq!(
            open_local(META, p.to_string().as_bytes()).err(),
            Some(Refusal::Invalid)
        );
    }
    p["coverage"] =
        json!({"fileMax":1,"omitted":{"Notes: 1.md":"unsupported"},"unknown":["Notes: ideas"]});
    assert!(materialize(META, &p, None).is_ok());
    p["coverage"] =
        json!({"fileMax":1,"omitted":{".kalem/cache/item":"excluded"},"unknown":["","Images"]});
    assert!(materialize(META, &p, None).is_ok());
}

#[test]
fn history_packed_witnesses_sort_by_bytes_and_have_strict_fields() {
    let mut p = payload();
    let lo = packed(0, 0, b"abcd2345");
    let hi = packed(255, 9_007_199_254_740_991, b"abcd2345");
    assert!(encode_id(&[0; 16]) > encode_id(&[255; 16]));
    p["observations"] = json!(to_b64url(&[lo, hi].concat()));
    let actual = materialize(META, &p, None).unwrap();
    assert_eq!(actual.witnesses().len(), 2);
    assert_eq!(
        actual.witnesses()[&[255; 16]].counter,
        9_007_199_254_740_991
    );
    assert!(actual.archive().is_empty());
    for invalid in [
        to_b64url(&[hi, lo].concat()),
        to_b64url(&[lo, lo].concat()),
        to_b64url(&lo[..31]),
        to_b64url(&packed(0, 9_007_199_254_740_992, b"abcd2345")),
        to_b64url(&packed(0, 1, b"Abcd2345")),
        to_b64url(&packed(0, 1, b"abcd0189")),
        format!("{}=", to_b64url(&lo)),
    ] {
        p["observations"] = json!(invalid);
        assert_eq!(
            open_local(META, p.to_string().as_bytes()).err(),
            Some(Refusal::Invalid)
        );
    }
}

fn delta_meta() -> String {
    META.replace("\"parent\":null", "\"parent\":1")
        .replace("\"full\":true", "\"full\":false")
}

fn base(p: &Value) -> Materialized {
    let key = key_at(1);
    let keys = vault(BLOB);
    let ctx = Context::new("hist", BLOB, &key.wire_key());
    let bytes = seal_raw(
        &keys,
        &ctx,
        &META
            .replace("\"counter\":2", "\"counter\":1")
            .replace("\"deflate\":false", "\"deflate\":true"),
        &compress_to_vec(p.to_string().as_bytes(), 3),
        4,
    );
    Manifest::open(&keys, &key, &bytes)
        .unwrap()
        .materialize(None)
        .unwrap()
}

#[test]
fn history_delta_needs_exact_base_and_only_advances_witnesses() {
    let mut initial = payload();
    initial["files"] = json!({"Story.md":[BLOB,0,null,null],"Old.md":[BLOB,0,null,null]});
    initial["observations"] = json!(to_b64url(
        &[packed(0, 5, b"abcd2345"), packed(1, 7, b"abcd2345")].concat()
    ));
    let before = base(&initial);
    let mut update = payload();
    update["removed"] = json!(["Story.md", "Old.md"]);
    update["files"] = json!({"Story.md":[BLOB,1,null,null]});
    update["observations"] = json!(to_b64url(&packed(0, 5, b"bcde2345")));
    let delta = delta_meta();
    assert_eq!(
        materialize(&delta, &update, None).err(),
        Some(MaterializeError::MissingBase)
    );
    let wrong_counter = materialize(META, &initial, None).unwrap();
    assert_eq!(
        materialize(&delta, &update, Some(&wrong_counter)).err(),
        Some(MaterializeError::MissingBase)
    );
    let key = key_at(1);
    let outside = vault("baaaaaaaaaaaaaaaaaaaaaaaaa");
    let ctx = Context::new("hist", &outside.rpid, &key.wire_key());
    let bytes = seal_raw(
        &outside,
        &ctx,
        &META.replace("\"counter\":2", "\"counter\":1"),
        EMPTY.as_bytes(),
        4,
    );
    let wrong_scope = Manifest::open(&outside, &key, &bytes)
        .unwrap()
        .materialize(None)
        .unwrap();
    assert_eq!(
        materialize(&delta, &update, Some(&wrong_scope)).err(),
        Some(MaterializeError::MissingBase)
    );
    let ctx = Context::new("hist", BLOB, "h/bcde2345/0000000000001");
    let bytes = seal_raw(
        &vault(BLOB),
        &ctx,
        &META
            .replace("\"counter\":2", "\"counter\":1")
            .replace("abcd2345", "bcde2345"),
        EMPTY.as_bytes(),
        5,
    );
    let wrong_device = Manifest::open(
        &vault(BLOB),
        &HistoryKey::parse(&ctx.key_string).unwrap(),
        &bytes,
    )
    .unwrap()
    .materialize(None)
    .unwrap();
    assert_eq!(
        materialize(&delta, &update, Some(&wrong_device)).err(),
        Some(MaterializeError::MissingBase)
    );

    let result = materialize(&delta, &update, Some(&before)).unwrap();
    assert_eq!(result.archive().len(), 1);
    assert_eq!(result.archive()["Story.md"].size, 1);
    assert_eq!(result.witnesses().len(), 2);
    assert_eq!(result.witnesses()[&[0; 16]].device.as_str(), "bcde2345");
    assert_eq!(result.witnesses()[&[1; 16]].counter, 7);
    for stamp in [
        packed(0, 5, b"abcd2345"),
        packed(0, 5, b"aaaa2345"),
        packed(0, 4, b"bcde2345"),
    ] {
        update["observations"] = json!(to_b64url(&stamp));
        assert_eq!(
            materialize(&delta, &update, Some(&before)).err(),
            Some(MaterializeError::Invalid)
        );
    }
    update["removed"] = json!(["Story.md", "Story.md"]);
    assert_eq!(
        open_local(&delta, update.to_string().as_bytes()).err(),
        Some(Refusal::Invalid)
    );
    update["removed"] = json!(["../outside"]);
    assert_eq!(
        open_local(&delta, update.to_string().as_bytes()).err(),
        Some(Refusal::Invalid)
    );
    update["removed"] = json!(["Old.md"]);
    assert_eq!(
        open_local(META, update.to_string().as_bytes()).err(),
        Some(Refusal::Invalid)
    );
    update["removed"] = json!([]);
    update["observations"] = json!("");
    update["files"] = json!({"old.md":[BLOB,0,null,null]});
    assert_eq!(
        materialize(&delta, &update, Some(&before)).err(),
        Some(MaterializeError::Invalid)
    );
}

#[test]
fn history_canonical_payload_is_independent_of_wire_field_order() {
    let canonical = authored()["canonicalPayload"].as_str().unwrap().to_owned();
    let mut reordered: Value = serde_json::from_str(&canonical).unwrap();
    reordered["removed"] = json!(["à.md", "Z.md"]);
    reordered["coverage"]["unknown"] = json!(["Images", ""]);
    let manifest = open_local(&delta_meta(), reordered.to_string().as_bytes()).unwrap();
    assert_eq!(manifest.payload().canonical_json(), canonical.as_bytes());
    let encoded_meta = manifest.meta().canonical_json();
    let roundtrip = open_local(
        std::str::from_utf8(&encoded_meta).unwrap(),
        canonical.as_bytes(),
    )
    .unwrap();
    assert!(manifest.meta() == roundtrip.meta());
}

#[test]
fn history_rewrite_identity_ignores_representation_but_pins_each_logical_field() {
    let mut p = payload();
    p["files"]["Story.md"] = json!([BLOB, 1, null, null]);
    p["observations"] = json!(to_b64url(&packed(0, 10, b"abcd2345")));
    let with_parent = META.replace("\"parent\":null", "\"parent\":1");
    let initial = materialize(&with_parent, &p, None).unwrap();
    let evidence = initial.head_evidence();
    drop(initial);
    let keys = vault(BLOB);
    let key = key_at(2);
    let ctx = Context::new("hist", BLOB, &key.wire_key());
    let compressed_meta = with_parent.replace("\"deflate\":false", "\"deflate\":true");
    let bytes = seal_raw(
        &keys,
        &ctx,
        &compressed_meta,
        &compress_to_vec(p.to_string().as_bytes(), 6),
        8,
    );
    let opened = Manifest::open(&keys, &key, &bytes)
        .unwrap()
        .materialize(None)
        .unwrap();
    let reference = open_fixture(&bytes, keys.content.expose(), &ctx)
        .unwrap()
        .checkpoint(None)
        .unwrap();
    assert!(evidence.matches(&opened));
    let other_keys = vault("baaaaaaaaaaaaaaaaaaaaaaaaa");
    let other_context = Context::new("hist", &other_keys.rpid, &key.wire_key());
    let other_bytes = seal_raw(
        &other_keys,
        &other_context,
        &with_parent,
        p.to_string().as_bytes(),
        7,
    );
    let other = Manifest::open(&other_keys, &key, &other_bytes)
        .unwrap()
        .materialize(None)
        .unwrap();
    assert!(!evidence.matches(&other));
    assert!(evidence.digest != other.head_evidence().digest);
    assert_eq!(reference.archive["Story.md"], p["files"]["Story.md"]);
    assert_eq!(
        reference.witnesses[&encode_id(&[0; 16])],
        (10, "abcd2345".to_owned())
    );
    for (name, modified) in [
        (
            "tx_id",
            with_parent.replace("AAAAAAAAAAAAAAAAAAAAAA", "AQAAAAAAAAAAAAAAAAAAAA"),
        ),
        ("parent", META.to_owned()),
        ("reason", with_parent.replace("snapshot", "restore")),
        (
            "title",
            with_parent.replace("\"title\":null", "\"title\":\"Draft\""),
        ),
        ("time", with_parent.replace("\"time\":15", "\"time\":16")),
    ] {
        assert!(
            !evidence.matches(&materialize(&modified, &p, None).unwrap()),
            "{name}"
        );
    }
    for (name, field, changed) in [
        (
            "archive",
            "files",
            json!({"Story.md":[BLOB, 2, null, null]}),
        ),
        (
            "coverage",
            "coverage",
            json!({"fileMax":5000000, "omitted":{"Image.png":"excluded"},"unknown":[]}),
        ),
        (
            "witnesses",
            "observations",
            json!(to_b64url(&packed(0, 11, b"abcd2345"))),
        ),
    ] {
        let mut changed_payload = p.clone();
        changed_payload[field] = changed;
        assert!(
            !evidence.matches(&materialize(&with_parent, &changed_payload, None).unwrap()),
            "{name}"
        );
    }
}

#[test]
fn history_deflate_must_finish_one_raw_stream() {
    let compressed_meta = META.replace("\"deflate\":false", "\"deflate\":true");
    let compressed = compress_to_vec(EMPTY.as_bytes(), 6);
    assert!(open_local(&compressed_meta, &compressed).is_ok());
    for bytes in [
        compressed[..compressed.len() - 1].to_vec(),
        [compressed.as_slice(), b"tail"].concat(),
        [compressed.as_slice(), &compressed].concat(),
        compress_to_vec_zlib(EMPTY.as_bytes(), 6),
        EMPTY.as_bytes().to_vec(),
    ] {
        assert_eq!(
            open_local(&compressed_meta, &bytes).err(),
            Some(Refusal::Invalid)
        );
    }
}

#[test]
fn history_real_inflation_boundary() {
    let expected_cap = 64 * 1024 * 1024;
    assert_eq!(hist::HISTORY_INFLATED_MAX, expected_cap);
    let compressed_meta = META.replace("\"deflate\":false", "\"deflate\":true");
    let mut raw = EMPTY.as_bytes().to_vec();
    raw.resize(expected_cap, b' ');
    let exact = compress_to_vec(&raw, 6);
    assert!(open_local(&compressed_meta, &exact).is_ok());
    raw.push(b' ');
    let excess = compress_to_vec(&raw, 6);
    assert_eq!(
        open_local(&compressed_meta, &excess).err(),
        Some(Refusal::Invalid)
    );
}

#[test]
fn history_sealed_reader_cap_is_independent_of_writer_reserve() {
    let expected_cap = 16 * 1024 * 1024;
    assert_eq!(hist::HISTORY_READER_SEALED_MAX, expected_cap);
    assert_eq!(hist::writer_sealed_allowance(true, LIMIT), 3_800_000);
    assert_eq!(hist::writer_sealed_allowance(false, LIMIT), 15_938_355);
    assert_eq!(hist::writer_sealed_allowance(false, 3_000_001), 2_850_000);
    assert_eq!(hist::writer_sealed_allowance(true, 3_000_001), 2_850_000);
    let key = key_at(2);
    let keys = vault(BLOB);
    let ctx = Context::new("hist", BLOB, &key.wire_key());
    let length = expected_cap - (25 + 256 * 16 + 4 + META.len());
    let mut raw = EMPTY.as_bytes().to_vec();
    raw.resize(length, b' ');
    let exact = seal_raw(&keys, &ctx, META, &raw, 5);
    assert_eq!(exact.len(), expected_cap);
    assert!(Manifest::open(&keys, &key, &exact).is_ok());
    raw.push(b' ');
    let excess = seal_raw(&keys, &ctx, META, &raw, 6);
    assert_eq!(excess.len(), expected_cap + 1);
    assert_eq!(
        Manifest::open(&keys, &key, &excess).err(),
        Some(Refusal::Invalid)
    );
}

#[test]
fn history_real_archive_and_witness_row_boundaries() {
    let cap = 200_000;
    assert_eq!(hist::HISTORY_ROW_MAX, cap);
    let mut p = payload();
    p["files"] = Value::Object(
        (0..cap)
            .map(|i| (format!("{i:06}.md"), json!([BLOB, 0, null, null])))
            .collect(),
    );
    let mut packed_rows = Vec::with_capacity((cap + 1) * 32);
    let witness = |i: usize| {
        let mut row = packed(0, 0, b"abcd2345");
        row[..16].copy_from_slice(&(i as u128).to_be_bytes());
        row
    };
    for i in 0..cap {
        packed_rows.extend_from_slice(&witness(i));
    }
    p["observations"] = json!(to_b64url(&packed_rows));
    let before = base(&p);
    assert_eq!(
        (before.archive().len(), before.witnesses().len()),
        (cap, cap)
    );

    let mut delta = payload();
    delta["files"]["Extra.md"] = json!([BLOB, 0, null, null]);
    assert_eq!(
        materialize(&delta_meta(), &delta, Some(&before)).err(),
        Some(MaterializeError::Invalid)
    );
    delta["removed"] = json!(["000000.md"]);
    assert_eq!(
        materialize(&delta_meta(), &delta, Some(&before))
            .unwrap()
            .archive()
            .len(),
        cap
    );
    delta["observations"] = json!(to_b64url(&witness(cap)));
    assert_eq!(
        materialize(&delta_meta(), &delta, Some(&before)).err(),
        Some(MaterializeError::Invalid)
    );
    drop(before);

    p["observations"] = json!("");
    p["files"]["Extra.md"] = json!([BLOB, 0, null, null]);
    assert_eq!(
        open_local(META, p.to_string().as_bytes()).err(),
        Some(Refusal::Invalid)
    );
    let keys = vault(BLOB);
    let key = key_at(2);
    let ctx = Context::new("hist", &keys.rpid, &key.wire_key());
    let compressed = compress_to_vec(p.to_string().as_bytes(), 6);
    let compressed_meta = META.replace("\"deflate\":false", "\"deflate\":true");
    let sealed = seal_raw(&keys, &ctx, &compressed_meta, &compressed, 9);
    assert_eq!(
        Manifest::open(&keys, &key, &sealed).err(),
        Some(Refusal::Invalid)
    );
    p["files"] = json!({});
    packed_rows.extend_from_slice(&witness(cap));
    p["observations"] = json!(to_b64url(&packed_rows));
    assert_eq!(
        open_local(META, p.to_string().as_bytes()).err(),
        Some(Refusal::Invalid)
    );
}

#[path = "history_writer_vectors.rs"]
mod writer;
