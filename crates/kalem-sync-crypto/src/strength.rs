use std::sync::OnceLock;

use zeroize::Zeroizing;

use super::unicode::{fold, pinned_nfc};

pub const PASSWORD_SCORE_CHARS: usize = 256;

const ID_COMMON_WORDS_RAW: &str = include_str!("../data/id-common-words.v1.txt");

fn indonesian_words() -> &'static [&'static str] {
    static WORDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    WORDS.get_or_init(|| {
        ID_COMMON_WORDS_RAW
            .lines()
            .filter(|line| !line.is_empty())
            .collect()
    })
}

#[must_use]
pub fn password_score(password: &str, login: &str) -> zxcvbn::Score {
    let nfc = Zeroizing::new(pinned_nfc(password));
    let end = nfc
        .char_indices()
        .nth(PASSWORD_SCORE_CHARS)
        .map_or(nfc.len(), |(i, _)| i);
    let capped = &nfc[..end];
    let folded = fold(login).filter(|folded| folded != login);
    let login_lower = login.to_lowercase();
    let folded_lower = folded.as_deref().map(str::to_lowercase);
    let words = indonesian_words();
    let mut inputs = Vec::with_capacity(words.len() + 3);
    inputs.push(login);
    if let Some(folded) = folded.as_deref()
        && folded_lower.as_deref() != Some(login_lower.as_str())
    {
        inputs.push(folded);
    }
    if login_lower != "kalem" && folded_lower.as_deref() != Some("kalem") {
        inputs.push("kalem");
    }
    for &word in words {
        if word != login_lower && folded_lower.as_deref() != Some(word) && word != "kalem" {
            inputs.push(word);
        }
    }
    zxcvbn::zxcvbn(capped, &inputs).score()
}

#[must_use]
pub fn password_is_strong(password: &str, login: &str) -> bool {
    password_score(password, login) == zxcvbn::Score::Four
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use sha2::{Digest, Sha256};

    use super::*;

    #[test]
    fn weak_and_strong() {
        assert!(!password_is_strong("password", "pena biru"));
        assert!(!password_is_strong("pena biru 123", "pena biru"));
        assert!(password_is_strong(
            "correct horse battery staple lantern",
            "pena biru"
        ));
    }

    #[test]
    fn common_indonesian_passwords_score_weak() {
        for weak in [
            "rahasia",
            "cinta123",
            "sayangku",
            "rahasia12345",
            "indonesia2024",
            "jakarta2024",
            "r4h4s1a!",
            "selamatpagi",
            "terimakasih",
        ] {
            assert!(
                !password_is_strong(weak, "pena biru"),
                "{weak:?} should not score strong"
            );
            assert!(
                u8::from(password_score(weak, "pena biru")) <= 2,
                "{weak:?} scored {:?}, expected <= 2",
                password_score(weak, "pena biru")
            );
        }
    }

    #[test]
    fn login_that_is_also_an_indonesian_word_or_kalem_keeps_top_rank() {
        let words = indonesian_words();
        let tail_word = "membekukan";
        assert!(
            words[9_000..].contains(&tail_word),
            "{tail_word:?} must sit near the tail of the Indonesian list"
        );
        let candidate = format!("{tail_word}94");
        assert_eq!(password_score(&candidate, tail_word), zxcvbn::Score::One);
        assert_eq!(
            password_score(&candidate, &tail_word.to_uppercase()),
            zxcvbn::Score::One
        );
        assert!(
            u8::from(password_score(&candidate, "pena biru"))
                > u8::from(password_score(&candidate, tail_word)),
            "a login word at the tail of the Indonesian list must keep rank 1 instead of being overwritten"
        );
        assert_eq!(password_score("kalem", "kalem"), zxcvbn::Score::Zero);
        assert_eq!(password_score("kalem", "Kalem"), zxcvbn::Score::Zero);
    }

    #[test]
    fn indonesian_wordlist_dataset_matches_schema_and_metadata() {
        let words = indonesian_words();
        assert_eq!(words.len(), 10_000);
        assert!(ID_COMMON_WORDS_RAW.len() < 256 * 1024);
        let mut seen = BTreeSet::new();
        for &word in words {
            assert!(
                (3..=24).contains(&word.len()),
                "word length out of bounds: {word:?}"
            );
            assert!(
                word.bytes().all(|b| b.is_ascii_lowercase()),
                "word must be lowercase ASCII: {word:?}"
            );
            assert!(seen.insert(word), "duplicate word: {word:?}");
        }
        let meta: serde_json::Value =
            serde_json::from_str(include_str!("../data/id-common-words.v1.meta.json"))
                .expect("metadata json");
        assert_eq!(meta["v"].as_u64(), Some(1));
        assert_eq!(meta["language"].as_str(), Some("id"));
        assert_eq!(meta["file"].as_str(), Some("id-common-words.v1.txt"));
        assert_eq!(meta["count"].as_u64(), Some(words.len() as u64));
        assert_eq!(
            meta["bytes"].as_u64(),
            Some(ID_COMMON_WORDS_RAW.len() as u64)
        );
        let digest = Sha256::digest(ID_COMMON_WORDS_RAW.as_bytes());
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(meta["sha256"].as_str(), Some(hex.as_str()));
        let sources = meta["sources"].as_array().expect("sources array");
        assert!(!sources.is_empty());
        for source in sources {
            let licence = source["licence"].as_str().expect("licence");
            assert!(
                matches!(
                    licence,
                    "CC0-1.0"
                        | "PDDL-1.0"
                        | "MIT"
                        | "BSD"
                        | "BSD-2-Clause"
                        | "BSD-3-Clause"
                        | "Apache-2.0"
                        | "CC-BY-4.0"
                        | "ODC-BY-1.0"
                        | "public-domain"
                        | "PD"
                ),
                "disallowed licence: {licence}"
            );
            let licence_url = source["licenceUrl"].as_str().expect("licenceUrl");
            assert!(
                licence_url.starts_with("https://"),
                "licenceUrl must be https: {licence_url}"
            );
        }
    }

    #[test]
    fn multi_word_indonesian_passphrase_stays_strong_and_l33t_completes() {
        assert!(password_is_strong(
            "dermaga pelita gerimis kenangan perahu",
            "pena biru"
        ));
        let l33t_heavy = "4@8(361!0$5+7%2".repeat(6);
        let _ = password_score(&l33t_heavy, "pena biru");
    }

    #[test]
    fn longer_than_256_chars_scores_its_prefix() {
        let long = "é".repeat(300);
        let prefix: String = "é".repeat(256);
        assert_eq!(
            password_score(&long, "pena biru"),
            password_score(&prefix, "pena biru")
        );
        assert!(password_score(&long, "pena biru") != zxcvbn::Score::Four);
    }

    #[test]
    fn folded_login_is_an_input_when_it_differs() {
        assert_eq!(password_score("strasse94", "Straße"), zxcvbn::Score::One);
        assert_eq!(password_score("strasse94", "pena biru"), zxcvbn::Score::Two);
    }

    #[test]
    fn an_nfd_password_scores_as_the_nfc_text_argon2_reads() {
        let nfd = "cafe\u{301} lantern harbour ferry tide";
        let nfc = "café lantern harbour ferry tide";
        assert_ne!(nfd, nfc, "the test input is really NFD");
        assert_eq!(
            password_score(nfd, "pena biru"),
            password_score(nfc, "pena biru")
        );
        assert_eq!(
            password_score(nfd, "pena biru"),
            password_score(&super::super::unicode::pinned_nfc(nfd), "pena biru")
        );
    }
}
