#![no_main]

use kalem_sync_crypto::derive::recovery_unseal;
use kalem_sync_crypto::encoding::{from_b32, from_b64url};
use kalem_sync_crypto::envelope::{self, CHUNK, Context, PREFIX_LEN};
use kalem_sync_crypto::ids::{decode_id, is_ident};
use kalem_sync_crypto::recovery::decode_recovery;
use kalem_sync_crypto::secret::{AccountKey, RecoveryR, UnlockKey};
use kalem_sync_crypto::strict;
use kalem_sync_crypto::unicode::{LoginKind, fold_login, fold_path, skeleton};
use kalem_sync_crypto::wrap;
use libfuzzer_sys::fuzz_target;
use zeroize::Zeroizing;

const PURPOSES: [&str; 8] = [
    "file", "blob", "hist", "lock", "project", "device", "wrap-pw", "wrap-rec",
];
const KEY: [u8; 32] = [0x5au8; 32];
const PREFIX: [u8; PREFIX_LEN] = [0x3cu8; PREFIX_LEN];
const SCOPE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";

fn pick_context(selector: u8) -> Context {
    let purpose = PURPOSES[(selector as usize) % PURPOSES.len()];
    let key_string = match purpose {
        "file" => "f/aaaaaaaaaaaaaaaaaaaaaaaaaa",
        "blob" => "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
        "hist" => "h/abcdefgh/0000000000000001",
        "lock" => "lock/gc",
        "project" => "k/project",
        "device" => "abcdefgh",
        _ => "",
    };
    Context::new(purpose, SCOPE, key_string)
}

fn frame_u16(rest: &[u8]) -> Vec<u8> {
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

fn fuzz_multichunk(selector: u8, rest: &[u8]) {
    let ctx = pick_context(selector);
    let straddle = (selector & 1) == 1;
    let corrupt = (selector & 2) == 2;
    let mut p = Vec::with_capacity(CHUNK + rest.len().min(4096) + 64);
    if straddle {
        let pad_len = CHUNK - 20;
        let mut meta = Vec::with_capacity(pad_len + 32);
        meta.extend_from_slice(br#"{"v":1,"pad":""#);
        meta.resize(meta.len() + pad_len, b'a');
        meta.extend_from_slice(br#""}"#);
        p.extend_from_slice(&(meta.len() as u32).to_be_bytes());
        p.extend_from_slice(&meta);
        p.extend_from_slice(&rest[..rest.len().min(4096)]);
    } else {
        let meta = br#"{"v":1,"kind":"file"}"#;
        p.extend_from_slice(&(meta.len() as u32).to_be_bytes());
        p.extend_from_slice(meta);
        p.extend_from_slice(&rest[..rest.len().min(4096)]);
        if p.len() <= CHUNK {
            p.resize(CHUNK + 37, rest.first().copied().unwrap_or(0));
        }
    }
    if let Ok(mut sealed) = envelope::seal_p(&KEY, &PREFIX, &ctx, &p) {
        let _ = envelope::open(&sealed, &KEY, &ctx);
        if corrupt && !sealed.is_empty() {
            let idx = usize::from(rest.first().copied().unwrap_or(0)) % sealed.len();
            sealed[idx] ^= 0x01;
            let _ = envelope::open(&sealed, &KEY, &ctx);
        }
    }
}

fn fuzz_envelope_raw_and_sealed(mode: u8, selector: u8, rest: &[u8]) {
    let ctx = pick_context(selector);
    match mode {
        0 => {
            let _ = envelope::open(rest, &KEY, &ctx);
        }
        1 => {
            if let Ok(sealed) = envelope::seal_p(&KEY, &PREFIX, &ctx, rest) {
                let _ = envelope::open(&sealed, &KEY, &ctx);
            }
        }
        2 => {
            let framed = frame_u16(rest);
            if let Ok(sealed) = envelope::seal_p(&KEY, &PREFIX, &ctx, &framed) {
                let _ = envelope::open(&sealed, &KEY, &ctx);
            }
            let unlock = UnlockKey::from_bytes(Zeroizing::new(KEY));
            let pw_ctx = Context::new("wrap-pw", SCOPE, "");
            if let Ok(sealed) = envelope::seal_p(unlock.expose(), &PREFIX, &pw_ctx, &framed) {
                let _ = wrap::open_wrap_pw(&unlock, SCOPE, &sealed);
            }
            let unseal = recovery_unseal(&RecoveryR::from_bytes(Zeroizing::new([0x11u8; 16])));
            let rec_ctx = Context::new("wrap-rec", SCOPE, "");
            if let Ok(sealed) = envelope::seal_p(unseal.expose(), &PREFIX, &rec_ctx, &framed) {
                let _ = wrap::open_wrap_rec(&unseal, SCOPE, &sealed);
            }
            let account = AccountKey::from_bytes(Zeroizing::new(KEY));
            let dev_ctx = Context::new("device", SCOPE, "abcdefgh");
            if let Ok(sealed) = envelope::seal_p(account.expose(), &PREFIX, &dev_ctx, &framed) {
                let _ = wrap::open_device_label(&account, SCOPE, "abcdefgh", &sealed);
            }
        }
        3 => {
            fuzz_multichunk(selector, rest);
        }
        _ => {
            let limit = usize::from(selector);
            let _ = envelope::is_history_ijson(rest, limit);
            let _ = strict::object(rest);
            if let Ok(text) = std::str::from_utf8(rest) {
                let _ = decode_recovery(text);
                let _ = decode_id(text);
                let _ = is_ident(text);
                let _ = from_b32(text);
                let _ = from_b64url(text);
                let _ = fold_login(LoginKind::Username, text);
                let _ = fold_login(LoginKind::Number, text);
                let _ = fold_path(text);
                let _ = skeleton(text);
            }
        }
    }
}

fuzz_target!(|data: &[u8]| {
    if data.len() < 2 {
        return;
    }
    let mode = data[0] % 5;
    let selector = data[1];
    let rest = &data[2..];
    fuzz_envelope_raw_and_sealed(mode, selector, rest);
});
