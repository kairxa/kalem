pub mod history;

use serde_json::Value;

pub fn hex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "odd hex: {s}");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

pub fn spec(v: &Value) -> Vec<u8> {
    let obj = v.as_object().expect("a byte spec is an object");
    if let Some(s) = obj.get("hex") {
        return hex(s.as_str().expect("hex is a string"));
    }
    if let Some(n) = obj.get("mod251") {
        let n = n.as_u64().expect("mod251 is a number");
        return (0..n).map(|i| (i % 251) as u8).collect();
    }
    let parts = obj
        .get("concat")
        .expect("a known byte spec")
        .as_array()
        .expect("concat is a list");
    parts.iter().flat_map(spec).collect()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn str_field<'a>(case: &'a Value, id: &str, field: &str) -> &'a str {
    case.get(field)
        .unwrap_or_else(|| panic!("{id}: no {field}"))
        .as_str()
        .unwrap_or_else(|| panic!("{id}.{field}: not a string"))
}

pub fn hex_field(case: &Value, id: &str, field: &str) -> Vec<u8> {
    hex(str_field(case, id, field))
}

pub fn u64_field(case: &Value, id: &str, field: &str) -> u64 {
    case.get(field)
        .unwrap_or_else(|| panic!("{id}: no {field}"))
        .as_u64()
        .unwrap_or_else(|| panic!("{id}.{field}: not a number"))
}

pub fn array_field<const N: usize>(case: &Value, id: &str, field: &str) -> [u8; N] {
    let bytes = hex_field(case, id, field);
    assert_eq!(bytes.len(), N, "{id}.{field}: length");
    let mut out = [0u8; N];
    out.copy_from_slice(&bytes);
    out
}
