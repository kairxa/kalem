use super::*;
use crate::state::Applying;

pub(crate) fn eol_to_lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some(i) = rest.windows(2).position(|pair| pair == b"\r\n") {
        out.extend_from_slice(&rest[..i]);
        out.push(b'\n');
        rest = &rest[i + 2..];
    }
    out.extend_from_slice(rest);
    out
}

pub(crate) fn eol_to_crlf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + bytes.len() / 16);
    let mut prev_cr = false;
    for &byte in bytes {
        if byte == b'\n' && !prev_cr {
            out.push(b'\r');
        }
        prev_cr = byte == b'\r';
        out.push(byte);
    }
    out
}

pub(crate) fn eol_forms_of(bytes: &[u8]) -> Option<[B3; 2]> {
    let (mut crlf, mut lone, mut prev_cr) = (false, false, false);
    for &byte in bytes {
        if byte == b'\n' {
            if prev_cr {
                crlf = true;
            } else {
                lone = true;
            }
            if crlf && lone {
                break;
            }
        }
        prev_cr = byte == b'\r';
    }
    (crlf && lone).then(|| [B3::of(&eol_to_lf(bytes)), B3::of(&eol_to_crlf(bytes))])
}

pub(in crate::plan) fn is_eol_flip(bytes: &[u8], base: B3, forms: &BTreeMap<B3, [B3; 2]>) -> bool {
    let hash = B3::of(bytes);
    hash == base
        || B3::of(&eol_to_lf(bytes)) == base
        || B3::of(&eol_to_crlf(bytes)) == base
        || forms.get(&base).is_some_and(|forms| forms.contains(&hash))
}

pub(in crate::plan) fn respells(a: &str, b: &str) -> bool {
    fold_path(a) == fold_path(b)
}

pub(in crate::plan) fn same_against_tomb(
    (path, hash): (&str, B3),
    entry: &Entry,
    ours: Option<&[u8]>,
    placement: bool,
    record: Option<&Applying>,
    forms: &BTreeMap<B3, [B3; 2]>,
) -> bool {
    let Base::Live {
        blake3: base_hash, ..
    } = entry.base
    else {
        return false;
    };
    let flip = ours.filter(|ours| is_eol_flip(ours, base_hash, forms));
    if respells(path, &entry.path) {
        return hash == base_hash || flip.is_some();
    }
    flip.is_some_and(|ours| {
        placement
            || record.is_some_and(|record| {
                applying::holds_placement_respelled(record, path, ours, forms)
            })
    })
}
