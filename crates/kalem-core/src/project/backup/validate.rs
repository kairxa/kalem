use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use serde_json::Value as JsonValue;
use unicode_normalization::UnicodeNormalization;

use super::zip_check::{MAX_PATH_DEPTH, MAX_PATH_LEN, MAX_SINGLE_FILE_BYTES, MAX_YAML_BYTES};
use crate::codex::{self, kinds};
use crate::cuttings::{
    CUTTINGS_DIR, CuttingKind, MAX_CUTTING_FILE_BYTES, MAX_CUTTINGS_HARD, MAX_CUTTINGS_HARD_BYTES,
    is_valid_cutting_filename, parse_cutting_file,
};
use crate::model::CodexKind;
use crate::project::collections::COLLECTIONS_FILE;
use crate::project::format::{
    self, FOLDER_FILE, FORMAT_VERSION, FolderFile, KALEM_DIR, MANUSCRIPT, PROJECT_FILE,
    ProjectFile, TRASH,
};
use crate::project::{frontmatter, ids, naming};
use crate::research;
use crate::style::{MAX_STYLE_BYTES, STYLE_FILE, parse_style_yaml};
use crate::timeline::TIMELINE_FILE;
use crate::{Error, Result};

const WINDOWS_FORBIDDEN: &[char] = &['<', '>', '"', '|', '?', '*'];

pub fn is_os_junk(raw: &str) -> bool {
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() {
        return false;
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.first() == Some(&"__MACOSX") {
        return true;
    }
    let last = parts.last().copied().unwrap_or("");
    last.eq_ignore_ascii_case(".DS_Store")
        || last.eq_ignore_ascii_case("Thumbs.db")
        || last.eq_ignore_ascii_case("desktop.ini")
        || last.starts_with("._")
}

pub fn validate_segment(seg: &str) -> Result<()> {
    if seg.is_empty()
        || seg == "."
        || seg == ".."
        || seg
            .chars()
            .any(|c| c.is_control() || WINDOWS_FORBIDDEN.contains(&c))
        || !naming::plain_segment(seg, true)
    {
        return Err(Error::Invalid(format!(
            "invalid archive path segment: {seg}"
        )));
    }
    Ok(())
}

pub fn validate_raw_zip_name(raw_bytes: &[u8]) -> Result<(String, bool)> {
    let raw = std::str::from_utf8(raw_bytes)
        .map_err(|_| Error::Invalid("archive entry name is not valid UTF-8".into()))?;
    if raw.is_empty()
        || raw.len() > MAX_PATH_LEN
        || raw.starts_with('/')
        || raw.contains('\\')
        || raw.contains('\0')
        || raw.chars().any(char::is_control)
    {
        return Err(Error::Invalid("unsafe archive path".into()));
    }
    let is_dir = raw.ends_with('/');
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() || trimmed.contains("//") {
        return Err(Error::Invalid("empty or malformed archive path".into()));
    }
    let segments: Vec<&str> = trimmed.split('/').collect();
    if segments.len() > MAX_PATH_DEPTH {
        return Err(Error::Invalid("archive path exceeds maximum depth".into()));
    }
    if segments[0].len() >= 2 && segments[0].as_bytes()[1] == b':' {
        return Err(Error::Invalid("drive-prefixed archive path".into()));
    }
    for seg in &segments {
        validate_segment(seg)?;
    }
    Ok((trimmed.to_owned(), is_dir))
}

pub fn validate_rel_path(rel: &str) -> Result<()> {
    if rel.is_empty() || rel.len() > MAX_PATH_LEN {
        return Err(Error::Invalid("relative archive path out of bounds".into()));
    }
    let segments: Vec<&str> = rel.split('/').collect();
    if segments.len() > MAX_PATH_DEPTH {
        return Err(Error::Invalid("relative archive path exceeds depth".into()));
    }
    for seg in &segments {
        validate_segment(seg)?;
    }
    Ok(())
}

pub fn is_yaml_capped_path(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    matches!(
        rel,
        PROJECT_FILE | COLLECTIONS_FILE | TIMELINE_FILE | STYLE_FILE
    ) || name == FOLDER_FILE
}

pub fn is_cutting_rel(rel: &str) -> bool {
    rel.strip_prefix(&format!("{CUTTINGS_DIR}/"))
        .is_some_and(|rest| !rest.contains('/') && is_valid_cutting_filename(rest).is_some())
}

pub fn entry_size_limit(rel: &str) -> u64 {
    if rel == STYLE_FILE {
        MAX_STYLE_BYTES
    } else if is_cutting_rel(rel) {
        MAX_CUTTING_FILE_BYTES
    } else if is_yaml_capped_path(rel) {
        MAX_YAML_BYTES
    } else {
        MAX_SINGLE_FILE_BYTES
    }
}

pub fn try_read_valid_style_for_export(abs: &Path) -> Option<Vec<u8>> {
    let outcome = crate::safe_io::open_regular_no_follow(abs, MAX_STYLE_BYTES).ok()?;
    let crate::safe_io::OpenRegularOutcome::File { mut file, .. } = outcome else {
        return None;
    };
    let raw = file.read_all_bounded().ok()?;
    parse_style_yaml(&raw).ok()?;
    Some(raw)
}

fn is_private_or_junk_segment(seg: &str) -> bool {
    let lower = seg.to_ascii_lowercase();
    seg.starts_with('.') || matches!(lower.as_str(), "thumbs.db" | "desktop.ini" | "__macosx")
}

pub fn is_excluded_temp_or_conflict(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".kalem-tmp")
        || lower.ends_with(".tmp")
        || lower.ends_with(".kra-autosave.kra")
        || lower.ends_with('~')
        || lower.contains(".sync-conflict-")
        || crate::conflicts::by_name(name).is_some()
}

pub fn is_allowed_project_path(rel: &str, is_dir: bool) -> bool {
    let segs: Vec<&str> = rel.split('/').collect();
    if segs.is_empty() {
        return false;
    }
    for (idx, seg) in segs.iter().enumerate() {
        if idx == 0 && *seg == KALEM_DIR {
            continue;
        }
        if is_private_or_junk_segment(seg) {
            return false;
        }
    }
    if !is_dir
        && let Some(last) = segs.last()
        && is_excluded_temp_or_conflict(last)
    {
        return false;
    }
    if segs.len() == 1 {
        let name = segs[0];
        if is_dir {
            return matches!(
                name,
                MANUSCRIPT
                    | TRASH
                    | KALEM_DIR
                    | CUTTINGS_DIR
                    | "codex"
                    | "research"
                    | "_assets"
                    | "templates"
            );
        }
        return matches!(
            name,
            PROJECT_FILE | COLLECTIONS_FILE | TIMELINE_FILE | STYLE_FILE
        );
    }
    match segs[0] {
        MANUSCRIPT | TRASH | "codex" | "research" | "_assets" | "templates" => true,
        CUTTINGS_DIR => segs.len() == 2 && !is_dir && is_valid_cutting_filename(segs[1]).is_some(),
        KALEM_DIR => is_allowed_kalem_path(&segs[1..], is_dir),
        _ => false,
    }
}

fn is_allowed_kalem_path(rest: &[&str], is_dir: bool) -> bool {
    match rest {
        ["stats"] => is_dir,
        ["stats", file] => !is_dir && file.to_ascii_lowercase().ends_with(".csv"),
        ["revisions"] => is_dir,
        ["revisions", ..] => true,
        ["names-shortlist.yaml"] => !is_dir,
        ["import-report.md"] => !is_dir,
        _ => false,
    }
}

pub fn is_text_path(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let ext = research::ext_of(name);
    research::is_note_ext(&ext) || matches!(ext.as_str(), "yaml" | "yml" | "csv" | "canvas")
}

pub fn check_unix_mode(unix_mode: Option<u32>) -> Result<()> {
    let Some(mode) = unix_mode else {
        return Ok(());
    };
    let ftype = mode & 0o170_000;
    if matches!(ftype, 0 | 0o100_000 | 0o040_000) {
        return Ok(());
    }
    Err(Error::Invalid("unsupported file type in archive".into()))
}

pub fn folded_key(rel: &str) -> String {
    rel.nfc().collect::<String>().to_lowercase()
}

pub fn check_prefix_conflicts(file_paths: &[String], dir_paths: &[String]) -> Result<()> {
    let mut dirs: HashSet<String> = HashSet::new();
    for d in dir_paths {
        dirs.insert(folded_key(d));
    }
    for f in file_paths {
        let mut cur = f.as_str();
        while let Some((parent, _)) = cur.rsplit_once('/') {
            dirs.insert(folded_key(parent));
            cur = parent;
        }
    }
    for f in file_paths {
        if dirs.contains(&folded_key(f)) {
            return Err(Error::Invalid(
                "file-versus-directory conflict in archive".into(),
            ));
        }
    }
    Ok(())
}

pub fn sanitize_kalem_yaml(bytes: &[u8], new_id: Option<&str>) -> Result<(ProjectFile, Vec<u8>)> {
    if bytes.len() as u64 > MAX_YAML_BYTES {
        return Err(Error::Invalid("kalem.yaml exceeds maximum size".into()));
    }
    let mut config = format::project_from_yaml(bytes).map_err(|message| Error::Format {
        path: PROJECT_FILE.into(),
        message,
    })?;
    if config.format != FORMAT_VERSION {
        return Err(Error::UnsupportedVersion(format!(
            "unsupported project format version {}",
            config.format
        )));
    }
    config.extra.remove("publish");
    if let Some(id) = new_id {
        config.id = id.to_owned();
    }
    let out = format::to_yaml(&config).into_bytes();
    if out.len() as u64 > MAX_YAML_BYTES {
        return Err(Error::BackupTooLarge);
    }
    let round_trip = format::project_from_yaml(&out).map_err(|message| Error::Format {
        path: PROJECT_FILE.into(),
        message,
    })?;
    if round_trip.extra.contains_key("publish") || round_trip.id != config.id {
        return Err(Error::Invalid(
            "kalem.yaml round-trip verification failed".into(),
        ));
    }
    Ok((config, out))
}

pub fn collect_reserved_ids(config: &ProjectFile, rel_paths: &[String]) -> HashSet<String> {
    let mut reserved = HashSet::new();
    reserved.insert(research::NOTES_FOLDER_ID.to_owned());
    reserved.insert(codex::folder_id(CodexKind::Custom).to_owned());
    for k in codex::KINDS {
        reserved.insert(kinds::KindRef::Builtin(k).folder_id());
    }
    for def in config.codex_kind_defs() {
        if kinds::is_custom_id(&def.id) {
            reserved.insert(kinds::KindRef::Custom(def.id).folder_id());
        }
    }
    let custom_prefix = format!("{}/", kinds::CUSTOM_DIR);
    for rel in rel_paths {
        if let Some(rest) = rel.strip_prefix(&custom_prefix) {
            let dir = rest.split('/').next().unwrap_or("");
            if kinds::is_custom_id(dir) {
                reserved.insert(kinds::KindRef::Custom(dir.to_owned()).folder_id());
            }
        }
    }
    reserved
}

pub fn validate_project_contents(
    files: &BTreeMap<String, Vec<u8>>,
    dirs: &HashSet<String>,
    all_planned_paths: &[String],
) -> Result<(ProjectFile, HashSet<String>)> {
    let kalem_bytes = files
        .get(PROJECT_FILE)
        .ok_or_else(|| Error::NotAProject(PROJECT_FILE.into()))?;
    let (config, _) = sanitize_kalem_yaml(kalem_bytes, None)?;

    let has_manuscript = dirs.contains(MANUSCRIPT)
        || all_planned_paths
            .iter()
            .any(|k| k == MANUSCRIPT || k.starts_with(&format!("{MANUSCRIPT}/")));
    if !has_manuscript {
        return Err(Error::NotAProject(MANUSCRIPT.into()));
    }

    let reserved = collect_reserved_ids(&config, all_planned_paths);
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut cutting_counts: (usize, u64) = (0, 0);
    let mut scrivener_counts: (usize, u64) = (0, 0);

    for (rel, bytes) in files {
        if is_cutting_rel(rel) {
            if bytes.len() as u64 > MAX_CUTTING_FILE_BYTES {
                return Err(Error::BackupTooLarge);
            }
            let name = rel.strip_prefix(&format!("{CUTTINGS_DIR}/")).unwrap_or(rel);
            let stem = name.strip_suffix(".md").unwrap_or(name);
            let detail = parse_cutting_file(stem, bytes).map_err(|message| Error::Format {
                path: rel.into(),
                message,
            })?;
            let (cnt, total) = match detail.item.kind {
                CuttingKind::Cutting => &mut cutting_counts,
                CuttingKind::ScrivenerVersion => &mut scrivener_counts,
            };
            *cnt += 1;
            *total = total.saturating_add(bytes.len() as u64);
            if *cnt > MAX_CUTTINGS_HARD || *total > MAX_CUTTINGS_HARD_BYTES {
                return Err(Error::BackupTooLarge);
            }
            continue;
        }
        validate_single_file(rel, bytes, &reserved, &mut seen_ids)?;
    }
    Ok((config, seen_ids))
}

fn record_explicit_id(
    id: &str,
    path: &str,
    reserved: &HashSet<String>,
    seen: &mut HashSet<String>,
) -> Result<()> {
    if !ids::is_valid(id) {
        return Err(Error::Format {
            path: path.into(),
            message: format!("invalid node id `{id}`"),
        });
    }
    if reserved.contains(id) {
        return Err(Error::Invalid(format!(
            "node id `{id}` collides with a reserved folder id"
        )));
    }
    if !seen.insert(id.to_owned()) {
        return Err(Error::Invalid(format!("duplicate node id `{id}`")));
    }
    Ok(())
}

fn validate_markdown_doc(
    rel: &str,
    bytes: &[u8],
    reserved: &HashSet<String>,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let _ = std::str::from_utf8(bytes).map_err(|_| Error::Format {
        path: rel.into(),
        message: "document is not valid UTF-8".into(),
    })?;
    let (_, front) = frontmatter::parse(bytes).map_err(|message| Error::Format {
        path: rel.into(),
        message,
    })?;
    if let Some(id) = front.id.as_deref() {
        record_explicit_id(id, rel, reserved, seen)?;
    }
    Ok(())
}

fn validate_folder_yaml(
    rel: &str,
    bytes: &[u8],
    reserved: &HashSet<String>,
    seen: &mut HashSet<String>,
) -> Result<()> {
    if bytes.len() as u64 > MAX_YAML_BYTES {
        return Err(Error::BackupTooLarge);
    }
    let folder: FolderFile = format::from_yaml(bytes).map_err(|message| Error::Format {
        path: rel.into(),
        message,
    })?;
    if let Some(id) = folder.front.id.as_deref() {
        record_explicit_id(id, rel, reserved, seen)?;
    }
    Ok(())
}

fn validate_single_file(
    rel: &str,
    bytes: &[u8],
    reserved: &HashSet<String>,
    seen: &mut HashSet<String>,
) -> Result<()> {
    if rel == COLLECTIONS_FILE {
        if bytes.len() as u64 > MAX_YAML_BYTES {
            return Err(Error::BackupTooLarge);
        }
        let val: JsonValue = format::strict_from_yaml(bytes).map_err(|message| Error::Format {
            path: rel.into(),
            message,
        })?;
        if !matches!(val, JsonValue::Null | JsonValue::Array(_)) {
            return Err(Error::Format {
                path: rel.into(),
                message: "collections.yaml must be a list or empty".into(),
            });
        }
        return Ok(());
    }
    if rel == STYLE_FILE {
        if bytes.len() as u64 > MAX_STYLE_BYTES {
            return Err(Error::BackupTooLarge);
        }
        parse_style_yaml(bytes).map_err(|message| Error::Format {
            path: rel.into(),
            message,
        })?;
        return Ok(());
    }
    if rel == TIMELINE_FILE {
        if bytes.len() as u64 > MAX_YAML_BYTES {
            return Err(Error::BackupTooLarge);
        }
        if !bytes.iter().all(u8::is_ascii_whitespace) {
            let _: crate::timeline::TimelineFile =
                format::from_yaml(bytes).map_err(|message| Error::Format {
                    path: rel.into(),
                    message,
                })?;
        }
        return Ok(());
    }
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if (rel.starts_with(&format!("{MANUSCRIPT}/"))
        || rel.starts_with(&format!("{TRASH}/"))
        || rel.starts_with("codex/"))
        && name == FOLDER_FILE
    {
        return validate_folder_yaml(rel, bytes, reserved, seen);
    }
    if (rel.starts_with(&format!("{MANUSCRIPT}/"))
        || rel.starts_with(&format!("{TRASH}/"))
        || rel.starts_with("codex/"))
        && name.ends_with(".md")
    {
        return validate_markdown_doc(rel, bytes, reserved, seen);
    }
    if rel.starts_with("research/") && research::is_note_ext(&research::ext_of(name)) {
        return validate_markdown_doc(rel, bytes, reserved, seen);
    }
    Ok(())
}

pub fn read_bounded_project_identity(project_dir: &Path) -> Option<(String, String)> {
    let yaml_path = project_dir.join(PROJECT_FILE);
    let outcome = crate::safe_io::open_regular_no_follow(&yaml_path, MAX_YAML_BYTES).ok()?;
    let crate::safe_io::OpenRegularOutcome::File { mut file, .. } = outcome else {
        return None;
    };
    let bytes = file.read_all_bounded().ok()?;
    let cfg = format::project_from_yaml(&bytes).ok()?;
    if cfg.format != FORMAT_VERSION || !ids::is_valid(&cfg.id) || cfg.title.trim().is_empty() {
        return None;
    }
    Some((cfg.id, cfg.title))
}

pub fn read_bounded_project_title(project_dir: &Path) -> Option<String> {
    read_bounded_project_identity(project_dir).map(|(_, title)| title)
}
