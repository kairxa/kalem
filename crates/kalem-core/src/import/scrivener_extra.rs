use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use roxmltree::{Document, Node};
use serde_json::Value as JsonValue;

use super::rtf;
use super::scrivener::{check_xml_depth, child, children, text_of};
use super::{Plan, plain_segment, through_link};
use crate::fs::ProjectFs;
use crate::model::{CountUnit, FieldDef, FieldType, ImportIssueKind, Ink, Targets};
use crate::project::format::{RESERVED_FIELDS, is_field_key};
use crate::safe_io::{OpenRegularOutcome, dir_identity, open_regular_no_follow, read_dir_bounded};

const MAX_TARGET_VALUE: u32 = 10_000_000;
const MAX_CUSTOM_FIELDS: usize = 64;
const MAX_CHOICE_OPTIONS: usize = 100;
const MAX_SNAPSHOT_DIR_SCAN: usize = 2_000;
const MAX_IMPORTED_SNAPSHOTS: usize = 500;
const MAX_INDEX_XML_BYTES: u64 = 4 * 1024 * 1024;
const MAX_TOTAL_INDEX_XML_BYTES: u64 = 16 * 1024 * 1024;
const MAX_XML_DEPTH: usize = 256;
const MAX_SNAPSHOT_RTF_BYTES: u64 = 1024 * 1024;
const MAX_TOTAL_SNAPSHOT_RTF_BYTES: u64 = 32 * 1024 * 1024;
const MAX_TOTAL_SNAPSHOT_MD_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ImportedCollection {
    pub name: String,
    pub color: Ink,
    pub uuids: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ImportedCutting {
    pub title: String,
    pub source_uuid: Option<String>,
    pub created_at: String,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct CustomFieldMap {
    pub scriv_id: String,
    pub key: String,
    pub field_type: FieldType,
    pub is_checkbox: bool,
    pub options: Vec<String>,
}

const INK_RGB: &[(Ink, (f64, f64, f64))] = &[
    (Ink::Nezumi, (0.48, 0.47, 0.46)),
    (Ink::Ai, (0.20, 0.36, 0.56)),
    (Ink::Fuji, (0.48, 0.39, 0.62)),
    (Ink::Koke, (0.34, 0.49, 0.33)),
    (Ink::Kaki, (0.78, 0.42, 0.22)),
    (Ink::Kuchiba, (0.64, 0.48, 0.26)),
    (Ink::Akari, (0.82, 0.64, 0.24)),
    (Ink::Shu, (0.74, 0.24, 0.22)),
];

pub fn ink_name(ink: Ink) -> &'static str {
    match ink {
        Ink::Nezumi => "nezumi",
        Ink::Ai => "ai",
        Ink::Fuji => "fuji",
        Ink::Koke => "koke",
        Ink::Kaki => "kaki",
        Ink::Kuchiba => "kuchiba",
        Ink::Akari => "akari",
        Ink::Shu => "shu",
    }
}

pub fn parse_rgb_ink(raw: &str) -> Option<Ink> {
    let parts: Vec<f64> = raw
        .split_whitespace()
        .map(|s| s.parse::<f64>().ok())
        .collect::<Option<Vec<_>>>()?;
    if !(parts.len() == 3 || parts.len() == 4) {
        return None;
    }
    if parts.iter().any(|v| !v.is_finite() || *v < 0.0 || *v > 1.0) {
        return None;
    }
    let (r, g, b) = (parts[0], parts[1], parts[2]);
    let mut best = Ink::Nezumi;
    let mut best_dist = f64::INFINITY;
    for &(ink, (ir, ig, ib)) in INK_RGB {
        let d = (r - ir).powi(2) + (g - ig).powi(2) + (b - ib).powi(2);
        if d < best_dist {
            best_dist = d;
            best = ink;
        }
    }
    Some(best)
}

pub fn parse_targets(root: Node, plan: &mut Plan) -> Option<Targets> {
    let pt = child(root, "ProjectTargets")?;
    let parse_one = |tag: &str| -> Option<(u32, CountUnit)> {
        let node = child(pt, tag)?;
        let val = text_of(node).parse::<u32>().ok()?;
        if val == 0 || val > MAX_TARGET_VALUE {
            return None;
        }
        let unit = match node
            .attribute("Type")
            .or_else(|| node.attribute("CountType"))
            .unwrap_or("Words")
        {
            s if s.eq_ignore_ascii_case("Characters") => CountUnit::Chars,
            _ => CountUnit::Words,
        };
        Some((val, unit))
    };
    let draft = parse_one("DraftTarget");
    let session = parse_one("SessionTarget");
    match (draft, session) {
        (Some((p, pu)), Some((s, su))) if pu == su => Some(Targets {
            project: Some(p),
            session: Some(s),
            unit: pu,
        }),
        (Some((p, pu)), Some((_, _))) => {
            plan.issue(ImportIssueKind::Unsupported, "session_target_unit", None);
            Some(Targets {
                project: Some(p),
                session: None,
                unit: pu,
            })
        }
        (Some((p, pu)), None) => Some(Targets {
            project: Some(p),
            session: None,
            unit: pu,
        }),
        (None, Some((s, su))) => Some(Targets {
            project: None,
            session: Some(s),
            unit: su,
        }),
        (None, None) => None,
    }
}

pub fn parse_collections(root: Node, plan: &mut Plan) -> Vec<ImportedCollection> {
    let Some(cols) = child(root, "Collections") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut saw_search = false;
    for col in children(cols, "Collection") {
        let kind = col.attribute("Type").unwrap_or("");
        match kind {
            "Binder" | "SearchResults" | "Search Results" => continue,
            "Arbitrary" => {
                let name = child(col, "Title")
                    .map(text_of)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Collection".into());
                let color = col
                    .attribute("Color")
                    .and_then(parse_rgb_ink)
                    .unwrap_or(Ink::Fuji);
                let mut uuids = Vec::new();
                if let Some(list) = child(col, "BinderUUIDs") {
                    for u in children(list, "BinderUUID") {
                        let s = text_of(u);
                        if !s.is_empty() && !uuids.contains(&s) {
                            uuids.push(s);
                        }
                    }
                }
                if !uuids.is_empty() {
                    out.push(ImportedCollection { name, color, uuids });
                }
            }
            _ => {
                saw_search = true;
            }
        }
    }
    if saw_search {
        plan.issue(
            ImportIssueKind::Unsupported,
            "saved_search_collections",
            None,
        );
    }
    out
}

fn sanitize_field_key(raw: &str, used: &mut HashSet<String>) -> Option<String> {
    let mut base = String::new();
    for ch in raw.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            base.push(ch);
        } else if !base.ends_with('_') {
            base.push('_');
        }
    }
    let base = base.trim_matches('_').to_string();
    if base.is_empty() {
        return None;
    }
    let needs_prefix = !base.as_bytes()[0].is_ascii_lowercase()
        || base == "beat"
        || RESERVED_FIELDS.iter().any(|(k, _)| *k == base);
    let mut stem = if needs_prefix {
        format!("scriv_{base}")
    } else {
        base
    };
    if stem.len() > 32 {
        stem.truncate(32);
        stem = stem.trim_end_matches('_').to_string();
    }
    if !is_field_key(&stem) {
        return None;
    }
    if used.insert(stem.clone()) {
        return Some(stem);
    }
    for n in 2..=999u32 {
        let suffix = format!("_{n}");
        let max_stem = 32usize.saturating_sub(suffix.len());
        let mut cand = stem[..stem.len().min(max_stem)]
            .trim_end_matches('_')
            .to_string();
        cand.push_str(&suffix);
        if is_field_key(&cand) && used.insert(cand.clone()) {
            return Some(cand);
        }
    }
    None
}

pub fn parse_custom_metadata_settings(
    root: Node,
    plan: &mut Plan,
) -> (Vec<FieldDef>, Vec<CustomFieldMap>) {
    let Some(settings) = child(root, "CustomMetaDataSettings") else {
        return (Vec::new(), Vec::new());
    };
    let mut used: HashSet<String> = RESERVED_FIELDS
        .iter()
        .map(|(k, _)| (*k).to_string())
        .collect();
    used.insert("beat".into());

    let mut defs = Vec::new();
    let mut maps = Vec::new();
    let mut partial = false;

    for field in children(settings, "MetaDataField") {
        let Some(scriv_id) = field.attribute("ID").filter(|s| !s.trim().is_empty()) else {
            partial = true;
            continue;
        };
        let title = child(field, "Title").map(text_of).filter(|s| !s.is_empty());
        let Some(title) = title else {
            continue;
        };
        if defs.len() >= MAX_CUSTOM_FIELDS {
            partial = true;
            continue;
        }
        let raw_type = field.attribute("Type").unwrap_or("Text");
        let (field_type, is_checkbox, options) = match raw_type {
            "Text" => (FieldType::Text, false, Vec::new()),
            "Number" => (FieldType::Number, false, Vec::new()),
            "Date" => (FieldType::Date, false, Vec::new()),
            "Checkbox" => (
                FieldType::Choice,
                true,
                vec!["Yes".to_owned(), "No".to_owned()],
            ),
            "List" => {
                let mut opts = Vec::new();
                if let Some(lo) = child(field, "ListOptions") {
                    for opt in children(lo, "Option") {
                        let t = text_of(opt);
                        if !t.is_empty() && !opts.contains(&t) && opts.len() < MAX_CHOICE_OPTIONS {
                            opts.push(t);
                        }
                    }
                    if opts.is_empty() {
                        for line in text_of(lo).lines() {
                            let t = line.trim();
                            if !t.is_empty()
                                && !opts.iter().any(|x| x == t)
                                && opts.len() < MAX_CHOICE_OPTIONS
                            {
                                opts.push(t.to_owned());
                            }
                        }
                    }
                }
                (FieldType::Choice, false, opts)
            }
            _ => {
                partial = true;
                continue;
            }
        };
        let Some(key) = sanitize_field_key(&title, &mut used) else {
            partial = true;
            continue;
        };
        defs.push(FieldDef {
            key: key.clone(),
            name: Some(title),
            field_type,
            options: options.clone(),
            reserved: false,
        });
        maps.push(CustomFieldMap {
            scriv_id: scriv_id.to_owned(),
            key,
            field_type,
            is_checkbox,
            options,
        });
    }

    if partial {
        plan.issue(
            ImportIssueKind::Unsupported,
            "custom_metadata_partial",
            None,
        );
    }
    (defs, maps)
}

pub fn extract_doc_custom_meta(
    meta_node: Node,
    maps: &[CustomFieldMap],
    out_meta: &mut std::collections::BTreeMap<String, JsonValue>,
) {
    let Some(custom) = child(meta_node, "CustomMetaData") else {
        return;
    };
    for item in children(custom, "MetaDataItem") {
        let Some(fid) = child(item, "FieldID").map(text_of) else {
            continue;
        };
        let Some(val) = child(item, "Value").map(text_of) else {
            continue;
        };
        if val.is_empty() {
            continue;
        }
        let Some(spec) = maps.iter().find(|m| m.scriv_id == fid) else {
            continue;
        };
        let parsed = match spec.field_type {
            FieldType::Number => val
                .parse::<i64>()
                .map(JsonValue::from)
                .or_else(|_| {
                    val.parse::<f64>()
                        .ok()
                        .and_then(serde_json::Number::from_f64)
                        .map(JsonValue::Number)
                        .ok_or(())
                })
                .ok(),
            FieldType::Choice if spec.is_checkbox => {
                if matches!(val.to_ascii_lowercase().as_str(), "1" | "yes" | "true") {
                    Some(JsonValue::String("Yes".into()))
                } else if matches!(val.to_ascii_lowercase().as_str(), "0" | "no" | "false") {
                    Some(JsonValue::String("No".into()))
                } else {
                    None
                }
            }
            FieldType::Choice => {
                if spec.options.is_empty() || spec.options.iter().any(|o| o == &val) {
                    Some(JsonValue::String(val))
                } else {
                    None
                }
            }
            FieldType::Date => normalize_custom_date(&val).map(JsonValue::String),
            FieldType::Text => Some(JsonValue::String(val)),
            _ => None,
        };
        if let Some(jv) = parsed {
            out_meta.insert(spec.key.clone(), jv);
        }
    }
}

struct SnapshotCandidate {
    created_at: String,
    title: String,
    source_uuid: String,
    rtf_path: PathBuf,
    rtf_name: String,
}

fn normalize_custom_date(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.len() < 10 {
        return None;
    }
    let bytes = s.as_bytes();
    if !bytes[0..4].iter().all(u8::is_ascii_digit)
        || bytes[4] != b'-'
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || bytes[7] != b'-'
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    let year: u32 = s[0..4].parse().ok()?;
    let month: u32 = s[5..7].parse().ok()?;
    let day: u32 = s[8..10].parse().ok()?;
    let is_leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap {
                29
            } else {
                28
            }
        }
        _ => return None,
    };
    if year == 0 || day == 0 || day > max_day {
        return None;
    }
    if s.len() == 10 {
        return Some(s.to_owned());
    }
    if bytes[10] == b'T' || bytes[10] == b' ' {
        return Some(s[..10].to_owned());
    }
    None
}

fn normalize_snapshot_date(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 19
        && trimmed.as_bytes()[4] == b'-'
        && trimmed.as_bytes()[7] == b'-'
        && (trimmed.as_bytes()[10] == b' ' || trimmed.as_bytes()[10] == b'T')
    {
        let date_part = &trimmed[..10];
        let time_part = &trimmed[11..19].replace('-', ":");
        return format!("{date_part}T{time_part}Z");
    }
    "1970-01-01T00:00:00Z".to_owned()
}

fn date_key_from_rtf_stem(stem: &str) -> String {
    stem.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn parse_snapshot_index(
    snap_dir: &Path,
    total_index_bytes: &mut u64,
) -> HashMap<String, (String, String)> {
    let mut by_digits = HashMap::new();
    let idx_path = snap_dir.join("index.xml");
    let Ok(OpenRegularOutcome::File { mut file, .. }) =
        open_regular_no_follow(&idx_path, MAX_INDEX_XML_BYTES)
    else {
        return by_digits;
    };
    let Ok(raw) = file.read_all_bounded() else {
        return by_digits;
    };
    *total_index_bytes = total_index_bytes.saturating_add(raw.len() as u64);
    if *total_index_bytes > MAX_TOTAL_INDEX_XML_BYTES {
        return by_digits;
    }
    let text = String::from_utf8_lossy(&raw);
    let text = text.trim_start_matches('\u{feff}');
    if !check_xml_depth(text, MAX_XML_DEPTH) {
        return by_digits;
    }
    let Ok(doc) = Document::parse(text) else {
        return by_digits;
    };
    for snap in doc.descendants().filter(|n| n.has_tag_name("Snapshot")) {
        let raw_date = child(snap, "Date").map(text_of).unwrap_or_default();
        let title = child(snap, "Title").map(text_of).unwrap_or_default();
        let digits: String = raw_date
            .chars()
            .filter(|c| c.is_ascii_digit())
            .take(14)
            .collect();
        if digits.len() >= 8 {
            by_digits.insert(digits, (normalize_snapshot_date(&raw_date), title));
        }
    }
    by_digits
}

pub fn read_snapshots(fs: &dyn ProjectFs, source: &Path) -> (Vec<ImportedCutting>, usize) {
    if through_link(fs, source, &["Snapshots"]) {
        return (Vec::new(), 0);
    }
    let snaps_root = source.join("Snapshots");
    if dir_identity(&snaps_root).is_err() {
        return (Vec::new(), 0);
    }
    let Ok((top_entries, _top_trunc)) = read_dir_bounded(&snaps_root, MAX_SNAPSHOT_DIR_SCAN) else {
        return (Vec::new(), 0);
    };
    let mut seen_uuids = HashSet::new();
    let mut total_index_bytes = 0u64;
    let mut candidates = Vec::new();

    for entry in top_entries {
        if !entry.is_dir || !plain_segment(&entry.name) {
            continue;
        }
        let Some(uuid) = entry.name.strip_suffix(".snapshots") else {
            continue;
        };
        if !plain_segment(uuid) {
            continue;
        }
        let folded = uuid.to_lowercase();
        if !seen_uuids.insert(folded) {
            continue;
        }
        if through_link(fs, &snaps_root, &[&entry.name]) {
            continue;
        }
        let snap_dir = snaps_root.join(&entry.name);
        if dir_identity(&snap_dir).is_err() {
            continue;
        }
        let index_map = parse_snapshot_index(&snap_dir, &mut total_index_bytes);
        let Ok((files, _)) = read_dir_bounded(&snap_dir, MAX_SNAPSHOT_DIR_SCAN) else {
            continue;
        };
        for f in files {
            if !f.is_file || !plain_segment(&f.name) {
                continue;
            }
            let Some(stem) = f
                .name
                .strip_suffix(".rtf")
                .or_else(|| f.name.strip_suffix(".RTF"))
            else {
                continue;
            };
            let digits = date_key_from_rtf_stem(stem);
            let lookup_key: String = digits.chars().take(14).collect();
            let (created_at, xml_title) = index_map
                .get(&lookup_key)
                .cloned()
                .unwrap_or_else(|| (normalize_snapshot_date(stem), String::new()));
            let title = if xml_title.trim().is_empty() {
                format!("Snapshot {}", &created_at[..10])
            } else {
                xml_title
            };
            candidates.push(SnapshotCandidate {
                created_at,
                title,
                source_uuid: uuid.to_owned(),
                rtf_path: snap_dir.join(&f.name),
                rtf_name: f.name,
            });
        }
    }

    candidates.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.rtf_name.cmp(&a.rtf_name))
    });
    let total_found = candidates.len();
    if total_found > MAX_IMPORTED_SNAPSHOTS {
        candidates.truncate(MAX_IMPORTED_SNAPSHOTS);
    }

    let mut total_rtf_bytes = 0u64;
    let mut total_md_bytes = 0usize;
    let mut out = Vec::new();
    for cand in candidates {
        let Ok(OpenRegularOutcome::File { mut file, .. }) =
            open_regular_no_follow(&cand.rtf_path, MAX_SNAPSHOT_RTF_BYTES)
        else {
            continue;
        };
        let Ok(raw) = file.read_all_bounded() else {
            continue;
        };
        if total_rtf_bytes.saturating_add(raw.len() as u64) > MAX_TOTAL_SNAPSHOT_RTF_BYTES {
            break;
        }
        total_rtf_bytes = total_rtf_bytes.saturating_add(raw.len() as u64);
        let conv = rtf::to_markdown(&raw, &HashMap::new(), &mut |_| None);
        let body = conv.markdown.trim().to_owned();
        if body.is_empty() {
            continue;
        }
        if total_md_bytes.saturating_add(body.len()) > MAX_TOTAL_SNAPSHOT_MD_BYTES {
            break;
        }
        total_md_bytes = total_md_bytes.saturating_add(body.len());
        out.push(ImportedCutting {
            title: cand.title,
            source_uuid: Some(cand.source_uuid),
            created_at: cand.created_at,
            body,
        });
    }
    (out, total_found)
}
