use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use serde_saphyr::{Budget, DuplicateKeyPolicy, MergeKeyPolicy, Options};
use ts_rs::TS;

use crate::counts::count;
use crate::project::frontmatter;

pub const CUTTINGS_DIR: &str = "cuttings";
pub const MAX_CUTTING_FILE_BYTES: u64 = 512 * 1024;
pub const MAX_CUTTING_FRONT_BYTES: usize = 8 * 1024;
pub const MAX_CUTTINGS_SOFT: usize = 500;
pub const MAX_CUTTINGS_HARD: usize = 1_000;
pub const MAX_CUTTINGS_SOFT_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_CUTTINGS_HARD_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_CUTTING_DIR_SCAN: usize = 2_000;
pub const MAX_CUTTING_TITLE_CHARS: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CuttingKind {
    #[default]
    Cutting,
    ScrivenerVersion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CuttingItem {
    pub id: String,
    pub kind: CuttingKind,
    pub title: String,
    pub source_scene_id: Option<String>,
    pub source_title: Option<String>,
    pub created_at: String,
    pub words: u32,
    pub preview: String,
    #[ts(type = "number")]
    pub file_bytes: u64,
    #[serde(default)]
    pub durability_warning: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CuttingDetail {
    pub item: CuttingItem,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CuttingsListing {
    pub items: Vec<CuttingItem>,
    pub skipped_invalid: u32,
    pub skipped_unreadable: u32,
    pub scan_truncated: bool,
    pub quota_exceeded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CuttingCreateRequest {
    #[serde(default)]
    pub kind: CuttingKind,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub source_scene_id: Option<String>,
    #[serde(default)]
    pub source_title: Option<String>,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct CuttingFront {
    id: String,
    #[serde(default)]
    kind: CuttingKind,
    title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_scene_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_title: Option<String>,
    created_at: String,
    #[serde(flatten)]
    extra: BTreeMap<String, JsonValue>,
}

pub fn is_valid_cutting_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("cut_") else {
        return false;
    };
    rest.len() == 8
        && rest
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

pub fn is_valid_cutting_filename(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".md")?;
    is_valid_cutting_id(stem).then_some(stem)
}

fn cutting_yaml_options() -> Options {
    let mut options = Options::default();
    options.strict_booleans = true;
    options.merge_keys = MergeKeyPolicy::Error;
    options.duplicate_keys = DuplicateKeyPolicy::Error;
    let mut budget = Budget::default();
    budget.max_reader_input_bytes = Some(MAX_CUTTING_FRONT_BYTES);
    budget.max_anchors = 0;
    budget.max_aliases = 0;
    budget.max_merge_keys = 0;
    budget.max_inclusion_depth = 0;
    budget.max_documents = 1;
    budget.max_depth = 6;
    budget.flow_nesting_limit = 6;
    budget.max_events = 500;
    budget.max_nodes = 500;
    budget.max_total_scalar_bytes = MAX_CUTTING_FRONT_BYTES;
    options.budget = Some(budget);
    options
}

pub fn clean_cutting_title(raw: Option<&str>, body: &str) -> String {
    let candidate = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| body.lines().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or("Untitled cutting");
    let cleaned: String = candidate
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut truncated: String = collapsed.chars().take(MAX_CUTTING_TITLE_CHARS).collect();
    if truncated.trim().is_empty() {
        truncated = "Untitled cutting".to_string();
    }
    truncated
}

pub fn preview_of(body: &str) -> String {
    let collapsed: String = body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(3)
        .collect::<Vec<_>>()
        .join(" ");
    collapsed.chars().take(180).collect()
}

fn validate_opt_text(
    s: Option<&str>,
    max_chars: usize,
    label: &str,
) -> Result<Option<String>, String> {
    let Some(raw) = s else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().any(char::is_control) {
        return Err(format!("{label} cannot contain control characters"));
    }
    if trimmed.chars().count() > max_chars {
        return Err(format!("{label} exceeds {max_chars} characters"));
    }
    Ok(Some(trimmed.to_string()))
}

pub fn parse_cutting_file(expected_id: &str, bytes: &[u8]) -> Result<CuttingDetail, String> {
    if !is_valid_cutting_id(expected_id) {
        return Err("invalid cutting id".into());
    }
    if bytes.len() as u64 > MAX_CUTTING_FILE_BYTES {
        return Err("cutting exceeds 512 KiB limit".into());
    }
    let split = frontmatter::split(bytes);
    if !split.has_frontmatter {
        return Err("cutting is missing YAML frontmatter".into());
    }
    let yaml_bytes = split.yaml;
    if yaml_bytes.len() > MAX_CUTTING_FRONT_BYTES {
        return Err("cutting frontmatter exceeds size limit".into());
    }
    let yaml_str = std::str::from_utf8(yaml_bytes).map_err(|e| format!("invalid UTF-8: {e}"))?;
    let front: CuttingFront = serde_saphyr::from_str_with_options(yaml_str, cutting_yaml_options())
        .map_err(|e| e.to_string())?;
    if front.id != expected_id {
        return Err("cutting frontmatter id does not match filename".into());
    }
    let title = front.title.trim();
    if title.is_empty()
        || title.chars().any(char::is_control)
        || title.chars().count() > MAX_CUTTING_TITLE_CHARS
    {
        return Err("invalid cutting title".into());
    }
    let source_scene_id =
        validate_opt_text(front.source_scene_id.as_deref(), 64, "source_scene_id")?;
    let source_title = validate_opt_text(
        front.source_title.as_deref(),
        MAX_CUTTING_TITLE_CHARS,
        "source_title",
    )?;
    let created_at = front.created_at.trim();
    if created_at.is_empty() || created_at.len() > 64 || created_at.chars().any(char::is_control) {
        return Err("invalid cutting created_at".into());
    }
    let body = std::str::from_utf8(split.body)
        .map_err(|e| format!("invalid body UTF-8: {e}"))?
        .to_string();
    let words = count(&body).words;
    let preview = preview_of(&body);
    Ok(CuttingDetail {
        item: CuttingItem {
            id: front.id,
            kind: front.kind,
            title: title.to_string(),
            source_scene_id,
            source_title,
            created_at: created_at.to_string(),
            words,
            preview,
            file_bytes: bytes.len() as u64,
            durability_warning: false,
        },
        body,
    })
}

pub fn serialize_cutting_file(
    id: &str,
    kind: CuttingKind,
    title: &str,
    source_scene_id: Option<&str>,
    source_title: Option<&str>,
    created_at: &str,
    body: &str,
) -> Result<Vec<u8>, String> {
    if !is_valid_cutting_id(id) {
        return Err("invalid cutting id".into());
    }
    let front = CuttingFront {
        id: id.to_string(),
        kind,
        title: clean_cutting_title(Some(title), body),
        source_scene_id: validate_opt_text(source_scene_id, 64, "source_scene_id")?,
        source_title: validate_opt_text(source_title, MAX_CUTTING_TITLE_CHARS, "source_title")?,
        created_at: created_at.trim().to_string(),
        extra: BTreeMap::new(),
    };
    let yaml = serde_saphyr::to_string(&front).map_err(|e| e.to_string())?;
    let mut out = String::with_capacity(yaml.len() + body.len() + 16);
    out.push_str("---\n");
    out.push_str(&yaml);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("---\n");
    out.push_str(body);
    let bytes = out.into_bytes();
    if bytes.len() as u64 > MAX_CUTTING_FILE_BYTES {
        return Err("cutting_too_large".into());
    }
    parse_cutting_file(id, &bytes)?;
    Ok(bytes)
}
