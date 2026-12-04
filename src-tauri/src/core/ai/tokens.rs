pub(crate) fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0x20000..=0x2FA1F
        | 0x3040..=0x309F
        | 0x30A0..=0x30FF
        | 0xAC00..=0xD7AF)
}

pub fn tokens(s: &str) -> u32 {
    let (mut cjk, mut other) = (0u64, 0u64);
    for c in s.chars() {
        if is_cjk(c) {
            cjk += 1;
        } else {
            other += 1;
        }
    }
    (other.div_ceil(4) + cjk).min(u32::MAX as u64) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_cases() {
        let table = crate::core::ai::tests::contract();
        let cases = table["tokens"].as_array().unwrap();
        assert!(cases.len() >= 16);
        for c in cases {
            let text = c["text"].as_str().unwrap();
            assert_eq!(
                tokens(text) as u64,
                c["tokens"].as_u64().unwrap(),
                "{text:?}"
            );
        }
    }
}
