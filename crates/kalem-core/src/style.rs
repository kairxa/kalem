use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use serde_saphyr::{Budget, DuplicateKeyPolicy, MergeKeyPolicy, Options};
use ts_rs::TS;

pub const STYLE_FILE: &str = "style.yaml";
pub const MAX_STYLE_BYTES: u64 = 65_536;
pub const MAX_STYLE_WORDS: usize = 500;
pub const MAX_WORD_CHARS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StyleStatus {
    Ok,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StyleReadResult {
    pub status: StyleStatus,
    pub words: Vec<String>,
    pub rev: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
}

impl StyleReadResult {
    pub fn empty() -> Self {
        Self {
            status: StyleStatus::Ok,
            words: Vec::new(),
            rev: None,
            error: None,
        }
    }

    pub fn invalid(rev: Option<String>, error: String) -> Self {
        Self {
            status: StyleStatus::Invalid,
            words: Vec::new(),
            rev,
            error: Some(error),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StyleFile {
    #[serde(default)]
    pub words: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

fn style_yaml_options() -> Options {
    let mut options = Options::default();
    options.strict_booleans = true;
    options.merge_keys = MergeKeyPolicy::Error;
    options.duplicate_keys = DuplicateKeyPolicy::Error;
    let mut budget = Budget::default();
    budget.max_reader_input_bytes = Some(MAX_STYLE_BYTES as usize);
    budget.max_anchors = 0;
    budget.max_aliases = 0;
    budget.max_merge_keys = 0;
    budget.max_inclusion_depth = 0;
    budget.max_documents = 1;
    budget.max_depth = 8;
    budget.flow_nesting_limit = 8;
    budget.max_events = 2_000;
    budget.max_nodes = 2_000;
    budget.max_total_scalar_bytes = MAX_STYLE_BYTES as usize;
    options.budget = Some(budget);
    options
}

pub fn normalize_words(raw: &[String]) -> std::result::Result<Vec<String>, String> {
    if raw.len() > MAX_STYLE_WORDS {
        return Err(format!("style.yaml allows at most {MAX_STYLE_WORDS} words"));
    }
    let mut out = Vec::with_capacity(raw.len());
    let mut seen = HashSet::with_capacity(raw.len());
    for word in raw {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().any(|c| c.is_control()) {
            return Err("style.yaml words cannot contain control characters".into());
        }
        if trimmed.chars().count() > MAX_WORD_CHARS {
            return Err(format!(
                "style.yaml words must be at most {MAX_WORD_CHARS} characters"
            ));
        }
        let key = trimmed.to_lowercase();
        if seen.insert(key) {
            out.push(trimmed.to_owned());
        }
    }
    if out.len() > MAX_STYLE_WORDS {
        return Err(format!("style.yaml allows at most {MAX_STYLE_WORDS} words"));
    }
    Ok(out)
}

pub fn parse_style_yaml(bytes: &[u8]) -> std::result::Result<StyleFile, String> {
    if bytes.len() as u64 > MAX_STYLE_BYTES {
        return Err(format!(
            "style.yaml exceeds maximum size ({MAX_STYLE_BYTES} bytes)"
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|e| format!("invalid UTF-8: {e}"))?;
    if text.trim().is_empty() {
        return Ok(StyleFile::default());
    }
    let mut file: StyleFile = serde_saphyr::from_str_with_options(text, style_yaml_options())
        .map_err(|e| e.to_string())?;
    file.words = normalize_words(&file.words)?;
    Ok(file)
}

pub fn serialize_style_yaml(file: &StyleFile) -> std::result::Result<Vec<u8>, String> {
    let normalized = StyleFile {
        words: normalize_words(&file.words)?,
        extra: file.extra.clone(),
    };
    let yaml = serde_saphyr::to_string(&normalized).map_err(|e| e.to_string())?;
    let bytes = yaml.into_bytes();
    if bytes.len() as u64 > MAX_STYLE_BYTES {
        return Err(format!(
            "style.yaml exceeds maximum size ({MAX_STYLE_BYTES} bytes)"
        ));
    }
    parse_style_yaml(&bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_valid_style_yaml_round_trip() {
        assert_eq!(parse_style_yaml(b"").unwrap(), StyleFile::default());
        assert_eq!(parse_style_yaml(b"   \n").unwrap(), StyleFile::default());

        let parsed = parse_style_yaml(
            b"words:\n  - just\n  - Really\n  - just\n  - \"\"\ncustom_flag: true\n",
        )
        .unwrap();
        assert_eq!(parsed.words, vec!["just", "Really"]);
        assert_eq!(
            parsed.extra.get("custom_flag"),
            Some(&JsonValue::Bool(true))
        );

        let bytes = serialize_style_yaml(&parsed).unwrap();
        let back = parse_style_yaml(&bytes).unwrap();
        assert_eq!(back, parsed);
    }

    #[test]
    fn rejects_yaml_bombs_anchors_aliases_merges_and_duplicates() {
        let alias_bomb = b"a: &a [x, x]\nwords: [*a, *a]\n";
        assert!(parse_style_yaml(alias_bomb).is_err());

        let merge_key = b"base: &b\n  k: 1\n<<: *b\nwords: []\n";
        assert!(parse_style_yaml(merge_key).is_err());

        let duplicate = b"words:\n  - one\nwords:\n  - two\n";
        assert!(parse_style_yaml(duplicate).is_err());
    }

    #[test]
    fn rejects_deep_nesting_oversize_and_excess_words() {
        let deep = format!("extra: {}{}\n", "[".repeat(12), "]".repeat(12));
        assert!(parse_style_yaml(deep.as_bytes()).is_err());

        let oversized = vec![b' '; (MAX_STYLE_BYTES as usize) + 1];
        assert!(parse_style_yaml(&oversized).is_err());

        let too_many: Vec<String> = (0..=MAX_STYLE_WORDS).map(|i| format!("word{i}")).collect();
        assert!(normalize_words(&too_many).is_err());

        let too_long = vec!["a".repeat(MAX_WORD_CHARS + 1)];
        assert!(normalize_words(&too_long).is_err());

        let with_ctrl = vec!["bad\nword".into()];
        assert!(normalize_words(&with_ctrl).is_err());
    }

    #[test]
    fn serialize_rejects_extra_exceeding_parser_budget() {
        let mut extra = BTreeMap::new();
        let mut v = JsonValue::String("leaf".into());
        for _ in 0..12 {
            v = JsonValue::Array(vec![v]);
        }
        extra.insert("deep".into(), v);
        let file = StyleFile {
            words: vec!["just".into()],
            extra,
        };
        assert!(serialize_style_yaml(&file).is_err());
    }
}
