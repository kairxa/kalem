use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::Result;
use crate::fs::io_err;
use crate::model::SeriesBookStatus;
use crate::ooxml::zip::read_bounded_stream;
use crate::project::format::{PROJECT_FILE, ProjectFile, project_from_yaml};
use crate::safe_io::{self, OpenRegularOutcome};

pub const MAX_YAML_READ_BYTES: u64 = 512 * 1024;
pub const MAX_CODEX_FILE_BYTES: u64 = 256 * 1024;
pub const MAX_CODEX_ENTRIES_PER_BOOK: usize = 500;
pub const MAX_CODEX_BYTES_PER_BOOK: u64 = 8 * 1024 * 1024;
pub const MAX_SCENES_PER_BOOK: usize = 1_000;
pub const MAX_SCENE_FRONT_BYTES: u64 = 16 * 1024;
pub const MAX_MS_BYTES_PER_BOOK: u64 = 32 * 1024 * 1024;
pub const MAX_TIMELINE_YAML_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_TIMELINE_EVENTS_PER_BOOK: usize = 500;
pub const MAX_REQUEST_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_AGGREGATE_TIMELINE_ITEMS: usize = 2_000;
pub const MAX_PORTRAIT_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_DIR_ENTRIES_VISITED: usize = 4_096;
pub const MAX_DIRS_PER_BOOK: usize = 256;

pub struct InspectedBook {
    pub status: SeriesBookStatus,
    pub canonical_root: Option<PathBuf>,
    pub title: String,
    pub config: Option<ProjectFile>,
    pub found_id: Option<String>,
    pub yaml_bytes: u64,
}

fn unreadable(title: &str, canonical_root: Option<PathBuf>, yaml_bytes: u64) -> InspectedBook {
    InspectedBook {
        status: SeriesBookStatus::Unreadable,
        canonical_root,
        title: title.to_string(),
        config: None,
        found_id: None,
        yaml_bytes,
    }
}

pub fn inspect_book_dir(
    path: &Path,
    expected_id: Option<&str>,
    fallback_title: &str,
) -> InspectedBook {
    inspect_book_dir_bounded(path, expected_id, fallback_title, MAX_YAML_READ_BYTES)
}

pub fn inspect_book_dir_bounded(
    path: &Path,
    expected_id: Option<&str>,
    fallback_title: &str,
    remaining_budget: u64,
) -> InspectedBook {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return InspectedBook {
            status: SeriesBookStatus::Missing,
            canonical_root: None,
            title: fallback_title.to_string(),
            config: None,
            found_id: None,
            yaml_bytes: 0,
        };
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return unreadable(fallback_title, None, 0);
    }
    let Ok(canon) = std::fs::canonicalize(path) else {
        return InspectedBook {
            status: SeriesBookStatus::Missing,
            canonical_root: None,
            title: fallback_title.to_string(),
            config: None,
            found_id: None,
            yaml_bytes: 0,
        };
    };
    if !canon.is_dir() {
        return unreadable(fallback_title, None, 0);
    }
    let yaml_cap = MAX_YAML_READ_BYTES.min(remaining_budget);
    if yaml_cap == 0 {
        return unreadable(fallback_title, Some(canon), 0);
    }
    let yaml_path = canon.join(PROJECT_FILE);
    let bytes = match read_regular_bounded(&yaml_path, yaml_cap) {
        Ok(Some(b)) => b,
        _ => return unreadable(fallback_title, Some(canon), 0),
    };
    let yaml_bytes = bytes.len() as u64;
    let Ok(cfg) = project_from_yaml(&bytes) else {
        return unreadable(fallback_title, Some(canon), yaml_bytes);
    };
    if cfg.id.trim().is_empty() {
        return unreadable(fallback_title, Some(canon), yaml_bytes);
    }
    let title = if cfg.title.trim().is_empty() {
        canon
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| fallback_title.to_string())
    } else {
        cfg.title.clone()
    };
    let found_id = Some(cfg.id.clone());
    if let Some(exp) = expected_id
        && cfg.id != exp
    {
        return InspectedBook {
            status: SeriesBookStatus::IdMismatch,
            canonical_root: Some(canon),
            title,
            config: Some(cfg),
            found_id,
            yaml_bytes,
        };
    }
    InspectedBook {
        status: SeriesBookStatus::Available,
        canonical_root: Some(canon),
        title,
        config: Some(cfg),
        found_id,
        yaml_bytes,
    }
}

pub(crate) fn read_regular_bounded(path: &Path, cap: u64) -> std::io::Result<Option<Vec<u8>>> {
    let outcome = safe_io::open_regular_no_follow(path, cap)?;
    let OpenRegularOutcome::File { file, .. } = outcome else {
        return Ok(None);
    };
    read_bounded_stream(file, cap)
}

pub(crate) fn read_regular_prefix_bounded(
    path: &Path,
    max_file_bytes: u64,
    prefix_bytes: u64,
) -> std::io::Result<Option<(Vec<u8>, bool)>> {
    let outcome = safe_io::open_regular_no_follow(path, max_file_bytes)?;
    let OpenRegularOutcome::File { file, .. } = outcome else {
        return Ok(None);
    };
    let mut buf = Vec::new();
    let take_cap = prefix_bytes.saturating_add(1);
    file.take(take_cap).read_to_end(&mut buf)?;
    let hit_cap = buf.len() as u64 > prefix_bytes;
    if hit_cap {
        buf.truncate(prefix_bytes as usize);
    }
    Ok(Some((buf, hit_cap)))
}

pub(crate) fn dir_fingerprint(root: &Path) -> u64 {
    let mut acc = 0u64;
    let mut fold_meta = |p: &Path| {
        if let Ok(m) = std::fs::symlink_metadata(p)
            && !m.file_type().is_symlink()
            && let Ok(t) = m.modified()
            && let Ok(d) = t.duration_since(UNIX_EPOCH)
        {
            acc = acc
                .wrapping_mul(31)
                .wrapping_add(d.as_secs())
                .wrapping_add(u64::from(d.subsec_nanos()));
        }
    };
    for sub in ["", "kalem.yaml", "manuscript", "codex", "timeline.yaml"] {
        let p = if sub.is_empty() {
            root.to_path_buf()
        } else {
            root.join(sub)
        };
        fold_meta(&p);
    }
    let ms = root.join("manuscript");
    if let Ok(rd) = std::fs::read_dir(&ms) {
        let mut subdirs: Vec<PathBuf> = rd
            .take(64)
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                std::fs::symlink_metadata(p)
                    .ok()
                    .is_some_and(|m| !m.file_type().is_symlink() && m.file_type().is_dir())
            })
            .collect();
        subdirs.sort();
        for sd in subdirs {
            fold_meta(&sd);
        }
    }
    acc
}

pub(crate) fn collect_md_files_bounded(
    dir: &Path,
    project_root: &Path,
    limit: usize,
    out: &mut Vec<PathBuf>,
    truncated: &mut bool,
) {
    struct WalkState<'a> {
        root: &'a Path,
        limit: usize,
        dirs_visited: usize,
        entries_visited: usize,
        out: &'a mut Vec<PathBuf>,
        truncated: &'a mut bool,
    }

    fn walk(dir: &Path, depth: usize, st: &mut WalkState<'_>) {
        if depth > 16
            || st.out.len() >= st.limit
            || st.dirs_visited >= MAX_DIRS_PER_BOOK
            || st.entries_visited >= MAX_DIR_ENTRIES_VISITED
        {
            *st.truncated = true;
            return;
        }
        let Ok(dmeta) = std::fs::symlink_metadata(dir) else {
            return;
        };
        if dmeta.file_type().is_symlink() || !dmeta.file_type().is_dir() {
            return;
        }
        st.dirs_visited += 1;
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<(String, PathBuf)> = Vec::new();
        for entry in rd {
            if st.entries_visited >= MAX_DIR_ENTRIES_VISITED {
                *st.truncated = true;
                break;
            }
            st.entries_visited += 1;
            let Ok(e) = entry else {
                continue;
            };
            let Some(name) = e.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            entries.push((name, e.path()));
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, path) in entries {
            if st.out.len() >= st.limit {
                *st.truncated = true;
                return;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.file_type().is_dir() {
                walk(&path, depth + 1, st);
            } else if meta.file_type().is_file()
                && name.ends_with(".md")
                && let Ok(canon) = std::fs::canonicalize(&path)
                && canon.starts_with(st.root)
            {
                st.out.push(path);
            }
        }
    }

    let mut st = WalkState {
        root: project_root,
        limit,
        dirs_visited: 0,
        entries_visited: 0,
        out,
        truncated,
    };
    walk(dir, 0, &mut st);
}

pub(crate) fn read_validated_portrait(
    source_root: &Path,
    portrait_rel: &str,
    remaining_budget: &mut u64,
) -> Result<Option<(String, Vec<u8>)>> {
    let cap = (*remaining_budget).min(MAX_PORTRAIT_BYTES);
    if cap == 0 {
        return Ok(None);
    }
    let trimmed = portrait_rel.trim().replace('\\', "/");
    let Some(file_name) = trimmed.strip_prefix("_assets/") else {
        return Ok(None);
    };
    if file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains("..")
        || !crate::assets::is_image_path(file_name)
    {
        return Ok(None);
    }
    let assets_dir = source_root.join("_assets");
    let Ok(ameta) = std::fs::symlink_metadata(&assets_dir) else {
        return Ok(None);
    };
    if ameta.file_type().is_symlink() || !ameta.file_type().is_dir() {
        return Ok(None);
    }
    let Ok(canon_assets) = std::fs::canonicalize(&assets_dir) else {
        return Ok(None);
    };
    if !canon_assets.starts_with(source_root) {
        return Ok(None);
    }
    let abs = assets_dir.join(file_name);
    let Ok(fmeta) = std::fs::symlink_metadata(&abs) else {
        return Ok(None);
    };
    if fmeta.file_type().is_symlink() || !fmeta.file_type().is_file() {
        return Ok(None);
    }
    let Ok(canon_file) = std::fs::canonicalize(&abs) else {
        return Ok(None);
    };
    if !canon_file.starts_with(&canon_assets) || !canon_file.starts_with(source_root) {
        return Ok(None);
    }
    let bytes = match read_regular_bounded(&abs, cap) {
        Ok(Some(b)) => b,
        Ok(None) => return Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(&abs, e)),
    };
    *remaining_budget = remaining_budget.saturating_sub(bytes.len() as u64);
    if crate::assets::probe(&bytes).is_none() {
        return Ok(None);
    }
    Ok(Some((file_name.to_string(), bytes)))
}

pub(crate) fn has_ancestor_project_file(dir: &Path) -> bool {
    dir.ancestors()
        .any(|anc| std::fs::symlink_metadata(anc.join(PROJECT_FILE)).is_ok())
}
