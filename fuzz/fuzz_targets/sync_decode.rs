#![no_main]

use kalem_sync_crypto::derive::{blob_key, content_key, ident_key, name_key};
use kalem_sync_crypto::envelope::{self, Context, PREFIX_LEN};
use kalem_sync_crypto::ids::{iid, oid};
use kalem_sync_crypto::secret::{AccountKey, ProjectKey};
use kalem_sync_engine::hist::{HistoryKey, Manifest, ManifestMeta};
use kalem_sync_engine::meta::{self, BlobMeta, BlobRef, FileMeta, TombMeta};
use kalem_sync_engine::model::{B3, DeviceId, Ident, Key, Stamp};
use kalem_sync_engine::vault::{self, VaultKeys};
use libfuzzer_sys::fuzz_target;
use zeroize::Zeroizing;

const PREFIX: [u8; PREFIX_LEN] = [0x42u8; PREFIX_LEN];
const RPID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";

struct TestEnv {
    account: AccountKey,
    keys: VaultKeys,
    file_key: Key,
    ident_key: Key,
    blob_key: Key,
    device: DeviceId,
    hist_full_key: HistoryKey,
    hist_delta_key: HistoryKey,
}

fn test_env() -> TestEnv {
    let account = AccountKey::from_bytes(Zeroizing::new([0x77u8; 32]));
    let pk = ProjectKey::from_bytes(Zeroizing::new([0x5au8; 32]));
    let keys = VaultKeys {
        rpid: RPID.to_owned(),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    };
    let file_id = oid(&keys.name, "manuscript/scene.md");
    let file_key = Key::parse(&format!("f/{file_id}")).expect("valid file key");
    let ident_id = iid(&keys.ident, "scn_01");
    let ident_key = Key::parse(&format!("f/{ident_id}")).expect("valid ident key");
    let blob_key = Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").expect("valid blob key");
    let device = DeviceId::parse("abcdefgh").expect("valid device id");
    let hist_full_key = HistoryKey::new(device.clone(), 1).expect("valid full history key");
    let hist_delta_key = HistoryKey::new(device.clone(), 2).expect("valid delta history key");
    TestEnv {
        account,
        keys,
        file_key,
        ident_key,
        blob_key,
        device,
        hist_full_key,
        hist_delta_key,
    }
}

fn frame_meta_payload(rest: &[u8]) -> Vec<u8> {
    if rest.len() < 2 {
        return rest.to_vec();
    }
    let split = usize::from(u16::from_be_bytes([rest[0], rest[1]])).min(rest.len() - 2);
    let (meta, payload) = rest[2..].split_at(split);
    let mut framed = Vec::with_capacity(4 + meta.len() + payload.len());
    framed.extend_from_slice(&(meta.len() as u32).to_be_bytes());
    framed.extend_from_slice(meta);
    framed.extend_from_slice(payload);
    framed
}

fn seal_meta_and_payload(
    key: &[u8; 32],
    ctx: &Context,
    meta: &[u8],
    payload: &[u8],
) -> Option<Vec<u8>> {
    let mut framed = Vec::with_capacity(4 + meta.len() + payload.len());
    framed.extend_from_slice(&(meta.len() as u32).to_be_bytes());
    framed.extend_from_slice(meta);
    framed.extend_from_slice(payload);
    envelope::seal_p(key, &PREFIX, ctx, &framed).ok()
}

fn fuzz_manifest_payload(env: &TestEnv, flags: u8, rest: &[u8]) {
    let deflated = (flags & 2) != 0;
    let full = (flags & 4) != 0;
    let key = if full {
        &env.hist_full_key
    } else {
        &env.hist_delta_key
    };
    let meta = ManifestMeta {
        key: key.clone(),
        time: 1_764_547_200,
        reason: "manual".to_owned(),
        title: if (flags & 8) != 0 {
            Some("Draft".to_owned())
        } else {
            None
        },
        parent: if full { None } else { Some(1) },
        full,
        deflate: deflated,
        tx_id: [0x22u8; 16],
        pub_id: if (flags & 16) != 0 {
            Some([0x33u8; 16])
        } else {
            None
        },
    };
    let meta_bytes = meta.canonical_json();
    let ctx = Context::new("hist", RPID, &key.wire_key());
    if let Some(sealed) = seal_meta_and_payload(env.keys.content.expose(), &ctx, &meta_bytes, rest)
    {
        if let Ok(opened) = Manifest::open(&env.keys, key, &sealed) {
            let _ = opened.materialize(None);
        }
    }
}

fn fuzz_file_and_tomb(env: &TestEnv, flags: u8, rest: &[u8]) {
    let stamp = Stamp {
        counter: 1,
        device: env.device.clone(),
    };
    let variant = (flags >> 1) % 4;
    let (key, meta_bytes) = match variant {
        0 | 1 => {
            let deflated = variant == 1;
            let use_ident = (flags & 8) != 0;
            let declared_size = if rest.len() >= 2 && deflated {
                u64::from(u16::from_be_bytes([rest[0], rest[1]])) * 32
            } else {
                rest.len() as u64
            };
            let file = FileMeta {
                path: "manuscript/scene.md".to_owned(),
                stamp,
                base: None,
                size: declared_size,
                blake3: B3::of(rest),
                deflate: deflated,
                blob: None,
                ident: if use_ident {
                    Ident::parse("scn_01")
                } else {
                    None
                },
                rule: meta::RULE,
            };
            let target = if use_ident {
                &env.ident_key
            } else {
                &env.file_key
            };
            (target, meta::build_file(&file))
        }
        2 => {
            let file = FileMeta {
                path: "manuscript/scene.md".to_owned(),
                stamp,
                base: None,
                size: 1_048_576,
                blake3: B3::of(rest),
                deflate: false,
                blob: Some(BlobRef {
                    id: "aaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
                    size: 1_048_576,
                }),
                ident: None,
                rule: meta::RULE,
            };
            (&env.file_key, meta::build_file(&file))
        }
        _ => {
            let tomb = TombMeta {
                path: "manuscript/scene.md".to_owned(),
                stamp,
                base: None,
                ident: None,
                rule: meta::RULE,
            };
            (&env.file_key, meta::build_tomb(&tomb))
        }
    };
    let ctx = Context::new("file", RPID, key.as_str());
    if let Some(sealed) = seal_meta_and_payload(env.keys.content.expose(), &ctx, &meta_bytes, rest)
    {
        let _ = vault::open(&env.keys, key, &sealed);
    }
}

fuzz_target!(|data: &[u8]| {
    if data.len() < 2 {
        return;
    }
    let mode = data[0] % 8;
    let flags = data[1];
    let framed_flag = (flags & 1) == 1;
    let rest = &data[2..];
    let env = test_env();

    match mode {
        0 => {
            let _ = vault::open(&env.keys, &env.file_key, rest);
            let _ = vault::open_blob(&env.keys, &env.blob_key, rest);
            let _ = vault::open_project(&env.account, RPID, rest);
            let _ = Manifest::open(&env.keys, &env.hist_full_key, rest);
        }
        1 => {
            let ctx = Context::new("file", RPID, env.file_key.as_str());
            let p = if framed_flag {
                frame_meta_payload(rest)
            } else {
                rest.to_vec()
            };
            if let Ok(sealed) = envelope::seal_p(env.keys.content.expose(), &PREFIX, &ctx, &p) {
                let _ = vault::open(&env.keys, &env.file_key, &sealed);
            }
        }
        2 => {
            let ctx = Context::new("blob", RPID, env.blob_key.as_str());
            let p = if framed_flag {
                frame_meta_payload(rest)
            } else {
                rest.to_vec()
            };
            if let Ok(sealed) = envelope::seal_p(env.keys.content.expose(), &PREFIX, &ctx, &p) {
                let _ = vault::open_blob(&env.keys, &env.blob_key, &sealed);
            }
        }
        3 => {
            let ctx = Context::new("project", RPID, "k/project");
            let p = if framed_flag {
                frame_meta_payload(rest)
            } else {
                rest.to_vec()
            };
            if let Ok(sealed) = envelope::seal_p(env.account.expose(), &PREFIX, &ctx, &p) {
                let _ = vault::open_project(&env.account, RPID, &sealed);
            }
        }
        4 => {
            let ctx = Context::new("hist", RPID, &env.hist_full_key.wire_key());
            let p = if framed_flag {
                frame_meta_payload(rest)
            } else {
                rest.to_vec()
            };
            if let Ok(sealed) = envelope::seal_p(env.keys.content.expose(), &PREFIX, &ctx, &p) {
                let _ = Manifest::open(&env.keys, &env.hist_full_key, &sealed);
            }
        }
        5 => {
            fuzz_manifest_payload(&env, flags, rest);
        }
        6 => {
            fuzz_file_and_tomb(&env, flags, rest);
        }
        _ => {
            let deflated = (flags & 2) != 0;
            let (declared_size, payload) = if rest.len() >= 2 {
                (
                    u64::from(u16::from_be_bytes([rest[0], rest[1]])) * 64,
                    &rest[2..],
                )
            } else {
                (rest.len() as u64, rest)
            };
            let meta_bytes = meta::build_blob(&BlobMeta {
                size: declared_size,
                deflate: deflated,
            });
            let ctx = Context::new("blob", RPID, env.blob_key.as_str());
            if let Some(sealed) =
                seal_meta_and_payload(env.keys.content.expose(), &ctx, &meta_bytes, payload)
            {
                let _ = vault::open_blob(&env.keys, &env.blob_key, &sealed);
            }
        }
    }
});
