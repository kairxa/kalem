use std::fmt;

use zeroize::Zeroizing;

use super::secret::{RecoveryR, ct_eq_bytes};

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[must_use]
pub fn recovery_check(r: &[u8; 16]) -> u16 {
    let h = blake3::hash(r);
    let b = h.as_bytes();
    (u16::from(b[0]) << 2) | (u16::from(b[1]) >> 6)
}

#[must_use]
pub fn encode_recovery(r: &RecoveryR) -> Zeroizing<String> {
    let bytes = r.expose();
    let n = Zeroizing::new(u128::from_be_bytes(*bytes));
    let mut chars = Zeroizing::new([0u8; 28]);
    for (i, slot) in chars.iter_mut().enumerate().take(26) {
        *slot = CROCKFORD[((*n >> (5 * (25 - i))) & 31) as usize];
    }
    let check = recovery_check(bytes);
    chars[26] = CROCKFORD[(check >> 5) as usize];
    chars[27] = CROCKFORD[(check & 31) as usize];
    let mut out = String::with_capacity(34);
    for (i, ch) in chars.iter().enumerate() {
        if i > 0 && i % 4 == 0 {
            out.push('-');
        }
        out.push(*ch as char);
    }
    Zeroizing::new(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryError {
    Char,
    Length,
    FirstChar,
    Check,
}

impl fmt::Display for RecoveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Char => write!(f, "not a recovery-key character"),
            Self::Length => write!(f, "not 28 characters"),
            Self::FirstChar => write!(f, "first character above 7"),
            Self::Check => write!(f, "check characters do not match"),
        }
    }
}

impl std::error::Error for RecoveryError {}

pub fn decode_recovery(text: &str) -> Result<RecoveryR, RecoveryError> {
    let mut vals: Zeroizing<Vec<u8>> = Zeroizing::new(Vec::with_capacity(28));
    for ch in text.chars() {
        if ch == ' ' || ch == '-' {
            continue;
        }
        let mut c = if ch.is_ascii_lowercase() {
            ch.to_ascii_uppercase()
        } else {
            ch
        };
        if c == 'I' || c == 'L' {
            c = '1';
        }
        if c == 'O' {
            c = '0';
        }
        let ascii = u8::try_from(c).map_err(|_| RecoveryError::Char)?;
        let v = CROCKFORD
            .iter()
            .position(|&b| b == ascii)
            .map(|v| v as u8)
            .ok_or(RecoveryError::Char)?;
        vals.push(v);
    }
    if vals.len() != 28 {
        return Err(RecoveryError::Length);
    }
    if vals[0] > 7 {
        return Err(RecoveryError::FirstChar);
    }
    let mut n = Zeroizing::new(0u128);
    for &v in &vals[..26] {
        *n = (*n << 5) | u128::from(v);
    }
    let r = Zeroizing::new(n.to_be_bytes());
    let check = recovery_check(&r);
    let given = [vals[26], vals[27]];
    let expected = [(check >> 5) as u8, (check & 31) as u8];
    if !ct_eq_bytes(&given, &expected) {
        return Err(RecoveryError::Check);
    }
    Ok(RecoveryR::from_bytes(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_zero_encodes() {
        let r = RecoveryR::from_bytes(Zeroizing::new([0u8; 16]));
        assert_eq!(encode_recovery(&r).len(), 34);
    }

    #[test]
    fn encoded_key_is_wiped_on_drop() {
        let r = RecoveryR::from_bytes(Zeroizing::new([0u8; 16]));
        let shown: Zeroizing<String> = encode_recovery(&r);
        assert_eq!(shown.len(), 34);
    }

    #[test]
    fn decode_order_char_before_length() {
        assert_eq!(decode_recovery("!").map(|_| ()), Err(RecoveryError::Char));
        assert_eq!(
            decode_recovery("0000").map(|_| ()),
            Err(RecoveryError::Length)
        );
    }
}
