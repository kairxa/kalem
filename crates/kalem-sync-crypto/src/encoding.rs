const B32: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

#[must_use]
pub fn to_b32(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for &b in bytes {
        acc = (acc << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(B32[((acc >> bits) & 31) as usize] as char);
        }
        acc &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(B32[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}

#[must_use]
pub fn from_b32(s: &str) -> Option<Vec<u8>> {
    let mut out = vec![0u8; s.len() * 5 / 8];
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    let mut o = 0usize;
    for c in s.bytes() {
        let v = B32.iter().position(|&b| b == c)? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out[o] = ((acc >> bits) & 0xff) as u8;
            o += 1;
        }
        acc &= (1 << bits) - 1;
    }
    if acc != 0 || bits >= 5 {
        return None;
    }
    debug_assert_eq!(o, out.len());
    Some(out)
}

const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

#[must_use]
pub fn to_b64url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for &b in bytes {
        acc = (acc << 8) | u32::from(b);
        bits += 8;
        while bits >= 6 {
            bits -= 6;
            out.push(B64URL[((acc >> bits) & 63) as usize] as char);
        }
        acc &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(B64URL[((acc << (6 - bits)) & 63) as usize] as char);
    }
    out
}

#[must_use]
pub fn from_b64url(s: &str) -> Option<Vec<u8>> {
    let mut out = vec![0u8; s.len() * 6 / 8];
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    let mut o = 0usize;
    for c in s.bytes() {
        let v = B64URL.iter().position(|&b| b == c)? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out[o] = ((acc >> bits) & 0xff) as u8;
            o += 1;
        }
        acc &= (1 << bits) - 1;
    }
    if acc != 0 || bits >= 6 {
        return None;
    }
    debug_assert_eq!(o, out.len());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        for len in 0..40usize {
            let bytes: Vec<u8> = (0..len as u8)
                .map(|i| i.wrapping_mul(251).wrapping_add(1))
                .collect();
            let text = to_b32(&bytes);
            assert_eq!(
                from_b32(&text).as_deref(),
                Some(bytes.as_slice()),
                "len {len}"
            );
        }
    }

    #[test]
    fn strict_spellings() {
        assert_eq!(from_b32(""), Some(vec![]));
        assert_eq!(from_b32("ABCDEF"), None);
        assert_eq!(from_b32("abcd===="), None);
        assert_eq!(from_b32("abc"), None);
        assert_eq!(from_b32("ab!d"), None);
        assert_eq!(from_b32("aaaaaaaaaaaaaaaaaaaaaaaaab"), None);
        assert_eq!(from_b32("aaaaaaaaaaaaaaaaaaaaaaaaaa"), Some(vec![0u8; 16]));
    }

    #[test]
    fn b64url_roundtrip() {
        assert_eq!(to_b64url(b"hello"), "aGVsbG8");
        assert_eq!(to_b64url(&[0xfb, 0xff]), "-_8");
        assert_eq!(from_b64url("-_8"), Some(vec![0xfb, 0xff]));
        assert_eq!(from_b64url("+/8"), None);
        assert_eq!(to_b64url(&[0u8; 32]), "A".repeat(43));
        assert_eq!(to_b64url(&[]), "");
        for len in 0..40usize {
            let bytes: Vec<u8> = (0..len as u8)
                .map(|i| i.wrapping_mul(251).wrapping_add(1))
                .collect();
            let text = to_b64url(&bytes);
            assert_eq!(
                from_b64url(&text).as_deref(),
                Some(bytes.as_slice()),
                "len {len}"
            );
        }
    }

    #[test]
    fn b64url_strict_spellings() {
        assert_eq!(from_b64url(""), Some(vec![]));
        assert_eq!(from_b64url("aGVsbG8"), Some(b"hello".to_vec()));
        for bad in ["aGVsbG8=", "ab==", "a+b/", "a/b", "abcde", "a"] {
            assert_eq!(from_b64url(bad), None, "{bad:?}");
        }
        assert_eq!(from_b64url("AA"), Some(vec![0]));
        assert_eq!(from_b64url("AQ"), Some(vec![1]));
        assert_eq!(from_b64url("AB"), None);
    }
}
