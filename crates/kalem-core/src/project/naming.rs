use std::path::{Component, Path};

use unicode_normalization::UnicodeNormalization;

pub const MAX_STEM: usize = 80;

const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];
pub const UNTITLED: &str = "untitled";

pub fn stem_for_title(title: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in title.nfc() {
        if FORBIDDEN.contains(&c) || c.is_control() && !c.is_whitespace() {
            continue;
        }
        if c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    let mut stem: String = out.trim_start_matches('.').chars().take(MAX_STEM).collect();
    while stem.ends_with(['.', ' ']) {
        stem.pop();
    }
    if stem.is_empty() || stem == "_folder" {
        return UNTITLED.to_string();
    }
    let base_len = stem.find('.').unwrap_or(stem.len());
    if RESERVED.contains(&stem[..base_len].to_lowercase().as_str()) {
        stem.insert(base_len, '_');
    }
    stem
}

pub fn is_reserved_device(segment: &str) -> bool {
    let base = segment
        .split('.')
        .next()
        .unwrap_or(segment)
        .trim_end_matches(' ');
    RESERVED.iter().any(|r| r.eq_ignore_ascii_case(base))
}

pub fn windows_unsafe_segment(segment: &str) -> bool {
    segment.contains(['\\', ':']) || segment.ends_with(['.', ' ']) || is_reserved_device(segment)
}

pub fn plain_segment(segment: &str, windows: bool) -> bool {
    if segment.is_empty()
        || segment.contains(['/', '\0'])
        || windows && windows_unsafe_segment(segment)
    {
        return false;
    }
    let mut parts = Path::new(segment).components();
    matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(n)), None) if n == segment
    )
}

pub fn safe_part(s: &str) -> String {
    let out: String = s
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();
    if out.is_empty() { "x".into() } else { out }
}

pub fn unique_name(stem: &str, ext: &str, siblings: &[String]) -> String {
    let lower: Vec<String> = siblings
        .iter()
        .map(|s| s.nfc().collect::<String>().to_lowercase())
        .collect();
    let free = |name: &str| !lower.contains(&name.to_lowercase());
    let first = format!("{stem}{ext}");
    if free(&first) {
        return first;
    }
    (2..)
        .map(|n| format!("{stem}-{n}{ext}"))
        .find(|name| free(name))
        .expect("an unbounded range always finds a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_titles_are_kept() {
        assert_eq!(stem_for_title("Rooftop"), "Rooftop");
        assert_eq!(stem_for_title("Bab 1 Pulang"), "Bab 1 Pulang");
    }

    #[test]
    fn forbidden_chars_and_whitespace() {
        assert_eq!(stem_for_title("Bab 1: Pulang?"), "Bab 1 Pulang");
        assert_eq!(stem_for_title(" a/b\\c *d* \"e\" <f> |g| "), "abc d e f g");
        assert_eq!(stem_for_title("line\none\ttab"), "line one tab");
        assert_eq!(stem_for_title("bell\u{7}"), "bell");
    }

    #[test]
    fn dots_and_empties() {
        assert_eq!(stem_for_title("...hidden"), "hidden");
        assert_eq!(stem_for_title("The end..."), "The end");
        assert_eq!(stem_for_title("???"), UNTITLED);
        assert_eq!(stem_for_title("   "), UNTITLED);
        assert_eq!(stem_for_title("_folder"), UNTITLED);
    }

    #[test]
    fn reserved_names() {
        assert_eq!(stem_for_title("CON"), "CON_");
        assert_eq!(stem_for_title("nul.txt"), "nul_.txt");
        assert_eq!(stem_for_title("Lpt1"), "Lpt1_");
        assert_eq!(stem_for_title("Console"), "Console");
    }

    #[test]
    fn nfc_and_non_latin() {
        let nfd = "Caf\u{65}\u{301} Mélancolie";
        let stem = stem_for_title(nfd);
        assert_eq!(stem, "Café Mélancolie");
        assert!(stem.contains('\u{e9}'));
        assert_eq!(stem_for_title("駅のホーム"), "駅のホーム");
        assert_eq!(stem_for_title("Satō: Yūki"), "Satō Yūki");
    }

    #[test]
    fn capped_at_80_chars() {
        let long = "あ".repeat(200);
        assert_eq!(stem_for_title(&long).chars().count(), MAX_STEM);
        let spaced = format!("{}  end", "x".repeat(79));
        assert_eq!(stem_for_title(&spaced), "x".repeat(79));
    }

    #[test]
    fn safe_parts_never_hold_separators() {
        assert_eq!(safe_part("k7f3q2xd"), "k7f3q2xd");
        assert_eq!(safe_part("x/../../evil"), "xevil");
        assert_eq!(safe_part("2024-01-01T10:00"), "2024-01-01T1000");
        assert_eq!(safe_part("../"), "x");
    }

    #[test]
    fn shared_contract_table() {
        let raw = include_str!("../../../../src-tauri/tests/fixtures/contract/stems.json");
        let table: serde_json::Value = serde_json::from_str(raw).unwrap();
        for case in table["cases"].as_array().unwrap() {
            let (title, stem) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
            assert_eq!(stem_for_title(title), stem, "{title:?}");
        }
    }

    #[test]
    fn collisions_get_a_suffix() {
        let sib = vec!["Rooftop.md".to_string(), "rooftop-2.md".to_string()];
        assert_eq!(unique_name("Rooftop", ".md", &sib), "Rooftop-3.md");
        assert_eq!(unique_name("Station", ".md", &sib), "Station.md");
        assert_eq!(unique_name("Rooftop", "", &sib), "Rooftop");
    }
}
