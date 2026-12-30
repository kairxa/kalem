pub mod desktop;
pub mod validate;
pub mod zip_check;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_adversarial;

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use rand::RngExt;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use self::validate::{
    check_prefix_conflicts, check_unix_mode, collect_reserved_ids, entry_size_limit, folded_key,
    is_allowed_project_path, is_os_junk, is_text_path, sanitize_kalem_yaml,
    try_read_valid_style_for_export, validate_project_contents, validate_raw_zip_name,
    validate_rel_path,
};
use self::zip_check::{
    BoundedWriter, MAX_ARCHIVE_ENTRIES, MAX_BACKUP_ZIP_BYTES, MAX_TEXT_TOTAL_BYTES,
    MAX_UNCOMPRESSED_BYTES, PreflightEntry, preflight_zip, verify_archive_parity,
};
use crate::project::collections::COLLECTIONS_FILE;
use crate::project::format::{
    CONFLICTS_DIR, FOLDER_FILE, GITATTRIBUTES, GITIGNORE, KALEM_DIR, MANUSCRIPT, PROJECT_FILE,
    TRASH,
};
use crate::project::{Project, Shared, ids};
use crate::safe_io::{
    OpenRegularOutcome, is_exists_err, is_unsafe_link_or_junction, open_regular_no_follow,
    rename_dir_noreplace,
};
use crate::stats::{self, Row, STATS_DIR};
use crate::store::{DocStore, NodeData};
use crate::style::STYLE_FILE;
use crate::timeline::TIMELINE_FILE;
use crate::{Error, Result};

pub const STAGING_DIR_NAME: &str = ".kalem-backup-staging";
const STALE_AGE: Duration = Duration::from_secs(3600);
const MAX_DEST_TRIES: usize = 1_000;

static ACTIVE_STAGING: LazyLock<Mutex<HashSet<PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

pub struct StagingGuard {
    path: PathBuf,
    is_dir: bool,
    #[cfg(unix)]
    dir_identity: Option<(u64, u64)>,
}

impl StagingGuard {
    pub fn file(path: PathBuf) -> Self {
        ACTIVE_STAGING
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(path.clone());
        Self {
            path,
            is_dir: false,
            #[cfg(unix)]
            dir_identity: None,
        }
    }

    pub fn dir(path: PathBuf) -> Self {
        ACTIVE_STAGING
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(path.clone());
        Self {
            path,
            is_dir: true,
            #[cfg(unix)]
            dir_identity: None,
        }
    }

    #[cfg(unix)]
    pub fn dir_verified(path: PathBuf, identity: (u64, u64)) -> Self {
        ACTIVE_STAGING
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(path.clone());
        Self {
            path,
            is_dir: true,
            dir_identity: Some(identity),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        if self.is_dir {
            #[cfg(unix)]
            if let Some(id) = self.dir_identity
                && let Some(parent) = self.path.parent()
                && let Some(name) = self.path.file_name().and_then(|n| n.to_str())
            {
                let _ = crate::safe_io::remove_dir_verified_in(parent, name, Some(id));
            } else {
                let _ = fs::remove_dir_all(&self.path);
            }
            #[cfg(not(unix))]
            let _ = crate::safe_io::remove_dir_no_follow(&self.path);
        } else {
            let _ = fs::remove_file(&self.path);
        }
        ACTIVE_STAGING
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.path);
    }
}

pub fn random_hex16() -> String {
    let mut rng = rand::rng();
    let v: u64 = rng.random();
    format!("{v:016x}")
}

pub fn sweep_stale_staging(staging_root: &Path) {
    if is_unsafe_link_or_junction(staging_root).unwrap_or(true) {
        return;
    }
    let Ok(entries) = fs::read_dir(staging_root) else {
        return;
    };
    let active = ACTIVE_STAGING
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        if active.contains(&path) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let ft = meta.file_type();
        if ft.is_symlink() || !(ft.is_dir() || ft.is_file()) {
            continue;
        }
        if !desktop::is_owned_staging_entry(&entry.file_name(), ft.is_dir()) {
            continue;
        }
        let stale = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .is_some_and(|age| age >= STALE_AGE);
        if !stale {
            continue;
        }
        if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
            let _ = fs::remove_dir_all(&path);
        } else {
            let _ = fs::remove_file(&path);
        }
    }
}

enum WalkItem {
    Dir(String),
    File { rel: String, abs: PathBuf },
}

fn collect_export_items(
    project_root: &Path,
    dir: &Path,
    prefix: &str,
    depth: usize,
    out: &mut Vec<WalkItem>,
    skipped: &mut Vec<String>,
) -> Result<()> {
    if depth > zip_check::MAX_PATH_DEPTH {
        return Err(Error::Invalid(
            "project directory exceeds backup depth limit".into(),
        ));
    }
    if is_unsafe_link_or_junction(dir).map_err(|source| Error::Io {
        path: dir.to_path_buf(),
        source,
    })? {
        return Err(Error::Invalid(format!(
            "cannot back up symlink or junction: {}",
            dir.display()
        )));
    }
    let mut children: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(dir).map_err(|source| Error::Io {
        path: dir.to_path_buf(),
        source,
    })? {
        let entry = entry.map_err(|source| Error::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| Error::Invalid("non-UTF-8 filename in project".into()))?;
        children.push((name, entry.path()));
    }
    children.sort_by(|a, b| a.0.cmp(&b.0));

    let at_root = prefix.is_empty();
    let mut had_child = false;
    for (name, abs) in children {
        let rel = if at_root {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if at_root && desktop::is_ignored_root_entry(&name) {
            continue;
        }
        if is_unsafe_link_or_junction(&abs).map_err(|source| Error::Io {
            path: abs.clone(),
            source,
        })? {
            if at_root && (!desktop::is_allowed_root_name(&name) || name == STYLE_FILE) {
                skipped.push(name);
                continue;
            }
            return Err(Error::Invalid(format!(
                "cannot back up symlink or junction: {rel}"
            )));
        }
        let meta = fs::symlink_metadata(&abs).map_err(|source| Error::Io {
            path: abs.clone(),
            source,
        })?;
        let ft = meta.file_type();
        if ft.is_dir() {
            if !is_allowed_project_path(&rel, true) {
                if at_root {
                    skipped.push(name);
                }
                continue;
            }
            validate_rel_path(&rel)?;
            had_child = true;
            let before = out.len();
            collect_export_items(project_root, &abs, &rel, depth + 1, out, skipped)?;
            if out.len() == before {
                out.push(WalkItem::Dir(rel));
            }
        } else if ft.is_file() {
            if !is_allowed_project_path(&rel, false) {
                if at_root {
                    skipped.push(name);
                }
                continue;
            }
            validate_rel_path(&rel)?;
            had_child = true;
            out.push(WalkItem::File { rel, abs });
        } else {
            if at_root && (!desktop::is_allowed_root_name(&name) || name == STYLE_FILE) {
                skipped.push(name);
                continue;
            }
            return Err(Error::Invalid(format!(
                "cannot back up special file: {rel}"
            )));
        }
    }
    let _ = (project_root, had_child);
    Ok(())
}

fn map_zip_err(err: zip::result::ZipError, path: &Path) -> Error {
    match err {
        zip::result::ZipError::Io(source) if source.kind() == io::ErrorKind::FileTooLarge => {
            Error::BackupTooLarge
        }
        zip::result::ZipError::Io(source) => Error::Io {
            path: path.to_path_buf(),
            source,
        },
        other => Error::Invalid(format!("zip write error: {other}")),
    }
}

pub fn export_project_zip(project_root: &Path, out_zip: &Path) -> Result<()> {
    export_project_zip_with_inventory(project_root, out_zip).map(|_| ())
}

pub fn export_project_zip_with_skipped(project_root: &Path, out_zip: &Path) -> Result<Vec<String>> {
    export_project_zip_with_inventory(project_root, out_zip).map(|inv| inv.skipped)
}

struct ExportedInventory {
    files: HashSet<String>,
    dirs: HashSet<String>,
    skipped: Vec<String>,
}

fn export_project_zip_with_inventory(
    project_root: &Path,
    out_zip: &Path,
) -> Result<ExportedInventory> {
    let mut items = Vec::new();
    let mut skipped = Vec::new();
    collect_export_items(project_root, project_root, "", 0, &mut items, &mut skipped)?;
    if items.len() > MAX_ARCHIVE_ENTRIES {
        return Err(Error::BackupTooLarge);
    }

    let mut exported = ExportedInventory {
        files: HashSet::with_capacity(items.len()),
        dirs: HashSet::with_capacity(items.len()),
        skipped,
    };
    for item in &items {
        let rel = match item {
            WalkItem::Dir(rel) => {
                exported.dirs.insert(rel.clone());
                rel.as_str()
            }
            WalkItem::File { rel, .. } => {
                exported.files.insert(rel.clone());
                rel.as_str()
            }
        };
        let mut cur = rel;
        while let Some((parent, _)) = cur.rsplit_once('/') {
            exported.dirs.insert(parent.to_owned());
            cur = parent;
        }
    }

    let mut open_opts = OpenOptions::new();
    open_opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open_opts.mode(0o600);
    }
    let file = open_opts.open(out_zip).map_err(|source| Error::Io {
        path: out_zip.to_path_buf(),
        source,
    })?;
    let mut zip = ZipWriter::new(BoundedWriter::new(file, MAX_BACKUP_ZIP_BYTES));
    let mut total_uncompressed = 0u64;
    let mut total_text = 0u64;
    let mut buf = vec![0u8; 64 * 1024];

    for item in items {
        match item {
            WalkItem::Dir(rel) => {
                let dir_name = format!("{rel}/");
                let opts =
                    SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
                zip.add_directory(dir_name, opts)
                    .map_err(|e| map_zip_err(e, out_zip))?;
            }
            WalkItem::File { rel, abs } => {
                if rel == STYLE_FILE {
                    let Some(raw) = try_read_valid_style_for_export(&abs) else {
                        exported.files.remove(STYLE_FILE);
                        exported.skipped.push(STYLE_FILE.to_owned());
                        continue;
                    };
                    let len = raw.len() as u64;
                    total_uncompressed = total_uncompressed.saturating_add(len);
                    total_text = total_text.saturating_add(len);
                    if total_uncompressed > MAX_UNCOMPRESSED_BYTES
                        || total_text > MAX_TEXT_TOTAL_BYTES
                    {
                        return Err(Error::BackupTooLarge);
                    }
                    let opts = SimpleFileOptions::default()
                        .compression_method(CompressionMethod::Deflated);
                    zip.start_file(&rel, opts)
                        .map_err(|e| map_zip_err(e, out_zip))?;
                    zip.write_all(&raw).map_err(|source| Error::Io {
                        path: out_zip.to_path_buf(),
                        source,
                    })?;
                    continue;
                }
                let max_this = entry_size_limit(&rel);
                let opened =
                    open_regular_no_follow(&abs, max_this).map_err(|source| Error::Io {
                        path: abs.clone(),
                        source,
                    })?;
                let mut reader = match opened {
                    OpenRegularOutcome::File { file, .. } => file,
                    OpenRegularOutcome::TooBig => return Err(Error::BackupTooLarge),
                    OpenRegularOutcome::NotRegular | OpenRegularOutcome::NotDownloaded => {
                        return Err(Error::Invalid(format!(
                            "cannot back up non-regular or offline file: {rel}"
                        )));
                    }
                };
                let method = if desktop::store_only_ext(&rel) {
                    CompressionMethod::Stored
                } else {
                    CompressionMethod::Deflated
                };
                let opts = SimpleFileOptions::default().compression_method(method);
                zip.start_file(&rel, opts)
                    .map_err(|e| map_zip_err(e, out_zip))?;
                if rel == PROJECT_FILE {
                    let raw = reader.read_all_bounded().map_err(|source| Error::Io {
                        path: abs.clone(),
                        source,
                    })?;
                    let (_, sanitized) = sanitize_kalem_yaml(&raw, None)?;
                    let len = sanitized.len() as u64;
                    total_uncompressed = total_uncompressed.saturating_add(len);
                    total_text = total_text.saturating_add(len);
                    if total_uncompressed > MAX_UNCOMPRESSED_BYTES
                        || total_text > MAX_TEXT_TOTAL_BYTES
                    {
                        return Err(Error::BackupTooLarge);
                    }
                    if let Err(source) = zip.write_all(&sanitized) {
                        if source.kind() == io::ErrorKind::FileTooLarge {
                            return Err(Error::BackupTooLarge);
                        }
                        return Err(Error::Io {
                            path: out_zip.to_path_buf(),
                            source,
                        });
                    }
                } else {
                    let text_file = is_text_path(&rel);
                    let mut written = 0u64;
                    loop {
                        let n = reader.read(&mut buf).map_err(|source| Error::Io {
                            path: abs.clone(),
                            source,
                        })?;
                        if n == 0 {
                            break;
                        }
                        written = written.saturating_add(n as u64);
                        total_uncompressed = total_uncompressed.saturating_add(n as u64);
                        if text_file {
                            total_text = total_text.saturating_add(n as u64);
                        }
                        if written > max_this
                            || total_uncompressed > MAX_UNCOMPRESSED_BYTES
                            || total_text > MAX_TEXT_TOTAL_BYTES
                        {
                            return Err(Error::BackupTooLarge);
                        }
                        if let Err(source) = zip.write_all(&buf[..n]) {
                            if source.kind() == io::ErrorKind::FileTooLarge {
                                return Err(Error::BackupTooLarge);
                            }
                            return Err(Error::Io {
                                path: out_zip.to_path_buf(),
                                source,
                            });
                        }
                    }
                }
            }
        }
    }

    let bw = zip.finish().map_err(|e| map_zip_err(e, out_zip))?;
    if bw.overflowed() {
        return Err(Error::BackupTooLarge);
    }
    let out_file = bw.into_inner();
    out_file.sync_all().map_err(|source| Error::Io {
        path: out_zip.to_path_buf(),
        source,
    })?;
    Ok(exported)
}

struct PlannedEntry {
    index: usize,
    rel: String,
    is_dir: bool,
    expected_size: u64,
}

fn plan_archive_entries(
    preflight: &[PreflightEntry],
) -> Result<(Vec<PlannedEntry>, HashSet<String>)> {
    let mut non_junk: Vec<(usize, String, bool, u64)> = Vec::new();
    for (idx, item) in preflight.iter().enumerate() {
        check_unix_mode(item.unix_mode)?;
        let (norm, is_dir) = validate_raw_zip_name(&item.raw_name)?;
        if is_os_junk(&norm) {
            continue;
        }
        non_junk.push((idx, norm, is_dir, item.uncompressed_size));
    }

    let has_flat_root = non_junk
        .iter()
        .any(|(_, norm, is_dir, _)| !*is_dir && norm == PROJECT_FILE);
    let wrapper: Option<String> = if has_flat_root {
        None
    } else {
        let mut first_segs: HashSet<&str> = HashSet::new();
        for (_, norm, _, _) in &non_junk {
            if let Some(first) = norm.split('/').next() {
                first_segs.insert(first);
            }
        }
        if first_segs.len() != 1 {
            return Err(Error::NotAProject(PROJECT_FILE.into()));
        }
        let wrap = first_segs.into_iter().next().unwrap().to_owned();
        let target = format!("{wrap}/{PROJECT_FILE}");
        if !non_junk
            .iter()
            .any(|(_, norm, is_dir, _)| !*is_dir && norm == &target)
        {
            return Err(Error::NotAProject(PROJECT_FILE.into()));
        }
        Some(wrap)
    };

    let mut planned = Vec::new();
    let mut seen_folded: HashSet<String> = HashSet::new();
    let mut file_paths: Vec<String> = Vec::new();
    let mut dir_paths: Vec<String> = Vec::new();
    let mut dirs_set: HashSet<String> = HashSet::new();

    for (idx, norm, is_dir, expected_size) in non_junk {
        let rel = match &wrapper {
            None => norm,
            Some(w) => {
                if norm == *w && is_dir {
                    continue;
                }
                let Some(rest) = norm.strip_prefix(&format!("{w}/")) else {
                    return Err(Error::NotAProject(PROJECT_FILE.into()));
                };
                rest.to_owned()
            }
        };
        validate_rel_path(&rel)?;
        let folded = folded_key(&rel);
        if !seen_folded.insert(folded) {
            return Err(Error::Invalid(format!(
                "duplicate case/unicode-folded path in archive: {rel}"
            )));
        }
        if !is_allowed_project_path(&rel, is_dir) {
            return Err(Error::Invalid(format!(
                "forbidden path in backup archive: {rel}"
            )));
        }
        if is_dir {
            dir_paths.push(rel.clone());
            dirs_set.insert(rel.clone());
        } else {
            file_paths.push(rel.clone());
        }
        planned.push(PlannedEntry {
            index: idx,
            rel,
            is_dir,
            expected_size,
        });
    }

    check_prefix_conflicts(&file_paths, &dir_paths)?;
    Ok((planned, dirs_set))
}

fn should_capture_for_validation(rel: &str) -> bool {
    if matches!(
        rel,
        PROJECT_FILE | COLLECTIONS_FILE | TIMELINE_FILE | STYLE_FILE
    ) {
        return true;
    }
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if (rel.starts_with(&format!("{MANUSCRIPT}/"))
        || rel.starts_with(&format!("{TRASH}/"))
        || rel.starts_with("codex/"))
        && (name == FOLDER_FILE || name.ends_with(".md"))
    {
        return true;
    }
    rel.starts_with("research/") && crate::research::is_note_ext(&crate::research::ext_of(name))
}

fn stream_entry_bounded<R: Read, W: Write>(
    reader: R,
    mut writer: W,
    limit: u64,
    expected_size: u64,
    mut capture: Option<&mut Vec<u8>>,
) -> Result<u64> {
    let mut limited = reader.take(limit.saturating_add(1));
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = limited
            .read(&mut buf)
            .map_err(|e| Error::Invalid(format!("archive entry read or CRC error: {e}")))?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > limit {
            return Err(Error::BackupTooLarge);
        }
        writer.write_all(&buf[..n]).map_err(|source| Error::Io {
            path: "backup-extract".into(),
            source,
        })?;
        if let Some(cap) = capture.as_deref_mut() {
            cap.extend_from_slice(&buf[..n]);
        }
    }
    if total != expected_size {
        return Err(Error::Invalid(
            "archive entry uncompressed size mismatch".into(),
        ));
    }
    Ok(total)
}

pub fn validate_backup_zip(zip_path: &Path) -> Result<()> {
    let mut file = File::open(zip_path).map_err(|source| Error::Io {
        path: zip_path.to_path_buf(),
        source,
    })?;
    let preflight = preflight_zip(&mut file)?;
    let (planned, dirs_set) = plan_archive_entries(&preflight)?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| Error::Invalid(format!("invalid zip archive: {e}")))?;
    verify_archive_parity(&mut archive, &preflight)?;

    let all_planned_paths: Vec<String> = planned.iter().map(|p| p.rel.clone()).collect();
    let mut total_uncompressed = 0u64;
    let mut total_text = 0u64;
    let mut parsed_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    for plan in planned {
        if plan.is_dir {
            continue;
        }
        let single_max = entry_size_limit(&plan.rel);
        let remaining_total = MAX_UNCOMPRESSED_BYTES.saturating_sub(total_uncompressed);
        let text_file = is_text_path(&plan.rel);
        let remaining_text = if text_file {
            MAX_TEXT_TOTAL_BYTES.saturating_sub(total_text)
        } else {
            u64::MAX
        };
        let limit = single_max.min(remaining_total).min(remaining_text);
        let entry = archive
            .by_index(plan.index)
            .map_err(|e| Error::Invalid(format!("cannot read zip entry: {e}")))?;
        let mut captured = Vec::new();
        let need_capture = should_capture_for_validation(&plan.rel);
        let written = stream_entry_bounded(
            entry,
            io::sink(),
            limit,
            plan.expected_size,
            need_capture.then_some(&mut captured),
        )?;
        total_uncompressed = total_uncompressed.saturating_add(written);
        if text_file {
            total_text = total_text.saturating_add(written);
        }
        if need_capture {
            parsed_files.insert(plan.rel, captured);
        }
    }

    let _ = validate_project_contents(&parsed_files, &dirs_set, &all_planned_paths)?;
    Ok(())
}

pub fn import_project_zip<F>(
    zip_path: &Path,
    staging_root: &Path,
    projects_root: &Path,
    is_sync_bound: F,
) -> Result<PathBuf>
where
    F: FnMut(&Path) -> Result<bool>,
{
    let (path, _reservation) =
        import_project_zip_reserved(zip_path, staging_root, projects_root, None, is_sync_bound)?;
    Ok(path)
}

pub fn import_project_zip_reserved<F>(
    zip_path: &Path,
    staging_root: &Path,
    projects_root: &Path,
    lifecycle: Option<&std::sync::Arc<crate::lifecycle::ProjectLifecycle>>,
    mut is_sync_bound: F,
) -> Result<(PathBuf, Option<crate::lifecycle::RootReservation>)>
where
    F: FnMut(&Path) -> Result<bool>,
{
    fs::create_dir_all(staging_root).map_err(|source| Error::Io {
        path: staging_root.to_path_buf(),
        source,
    })?;
    fs::create_dir_all(projects_root).map_err(|source| Error::Io {
        path: projects_root.to_path_buf(),
        source,
    })?;

    let job_dir = staging_root.join(format!("job-{}", random_hex16()));
    let _job_guard = desktop::create_verified_dir(&job_dir)?;
    let book_dir = job_dir.join("book");
    fs::create_dir_all(&book_dir).map_err(|source| Error::Io {
        path: book_dir.clone(),
        source,
    })?;

    let mut file = File::open(zip_path).map_err(|source| Error::Io {
        path: zip_path.to_path_buf(),
        source,
    })?;
    let preflight = preflight_zip(&mut file)?;
    let (planned, dirs_set) = plan_archive_entries(&preflight)?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| Error::Invalid(format!("invalid zip archive: {e}")))?;
    verify_archive_parity(&mut archive, &preflight)?;

    let all_planned_paths: Vec<String> = planned.iter().map(|p| p.rel.clone()).collect();
    let mut total_uncompressed = 0u64;
    let mut total_text = 0u64;
    let mut parsed_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    for plan in planned {
        let dest_path = book_dir.join(&plan.rel);
        if plan.is_dir {
            fs::create_dir_all(&dest_path).map_err(|source| Error::Io {
                path: dest_path,
                source,
            })?;
            continue;
        }
        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent).map_err(|source| Error::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let single_max = entry_size_limit(&plan.rel);
        let remaining_total = MAX_UNCOMPRESSED_BYTES.saturating_sub(total_uncompressed);
        let text_file = is_text_path(&plan.rel);
        let remaining_text = if text_file {
            MAX_TEXT_TOTAL_BYTES.saturating_sub(total_text)
        } else {
            u64::MAX
        };
        let limit = single_max.min(remaining_total).min(remaining_text);
        let entry = archive
            .by_index(plan.index)
            .map_err(|e| Error::Invalid(format!("cannot read zip entry: {e}")))?;
        let out_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest_path)
            .map_err(|source| Error::Io {
                path: dest_path.clone(),
                source,
            })?;
        let mut captured = Vec::new();
        let need_capture = should_capture_for_validation(&plan.rel);
        let written = stream_entry_bounded(
            entry,
            out_file,
            limit,
            plan.expected_size,
            need_capture.then_some(&mut captured),
        )?;
        total_uncompressed = total_uncompressed.saturating_add(written);
        if text_file {
            total_text = total_text.saturating_add(written);
        }
        if need_capture {
            parsed_files.insert(plan.rel, captured);
        }
    }

    let (config, seen_ids) =
        validate_project_contents(&parsed_files, &dirs_set, &all_planned_paths)?;
    let reserved_ids = collect_reserved_ids(&config, &all_planned_paths);
    let old_id = config.id.clone();
    let fresh_id = ids::new_id(|cand| {
        cand == old_id || seen_ids.contains(cand) || reserved_ids.contains(cand)
    });
    let kalem_raw = parsed_files
        .get(PROJECT_FILE)
        .ok_or_else(|| Error::NotAProject(PROJECT_FILE.into()))?;
    let (_, sanitized_yaml) = sanitize_kalem_yaml(kalem_raw, Some(&fresh_id))?;
    drop(parsed_files);

    fs::write(book_dir.join(PROJECT_FILE), &sanitized_yaml).map_err(|source| Error::Io {
        path: book_dir.join(PROJECT_FILE),
        source,
    })?;
    fs::write(book_dir.join(".gitignore"), GITIGNORE.as_bytes()).map_err(|source| Error::Io {
        path: book_dir.join(".gitignore"),
        source,
    })?;
    fs::write(book_dir.join(".gitattributes"), GITATTRIBUTES.as_bytes()).map_err(|source| {
        Error::Io {
            path: book_dir.join(".gitattributes"),
            source,
        }
    })?;
    fs::create_dir_all(book_dir.join(TRASH)).map_err(|source| Error::Io {
        path: book_dir.join(TRASH),
        source,
    })?;
    fs::create_dir_all(book_dir.join(KALEM_DIR)).map_err(|source| Error::Io {
        path: book_dir.join(KALEM_DIR),
        source,
    })?;

    let proj = Project::open(&book_dir)?;
    if !proj.view_complete() {
        let _ = proj.close();
        return Err(Error::Invalid(
            "restored backup failed project integrity verification".into(),
        ));
    }
    proj.close()?;

    let base_slug = desktop::safe_restore_slug(&config.title);

    for attempt in 0..MAX_DEST_TRIES {
        let name = if attempt == 0 {
            base_slug.clone()
        } else {
            format!("{base_slug}-{}", attempt + 1)
        };
        let candidate = projects_root.join(&name);
        let reservation = match lifecycle {
            Some(life) => match life.try_reserve(&candidate) {
                Ok(r) => Some(r),
                Err(Error::Busy(_)) => continue,
                Err(e) => return Err(e),
            },
            None => None,
        };
        if is_sync_bound(&candidate)? {
            continue;
        }
        match rename_dir_noreplace(&book_dir, &candidate) {
            Ok(()) => return Ok((candidate, reservation)),
            Err(e) if is_exists_err(&e) => continue,
            Err(source) if crate::safe_io::is_noreplace_unsupported(&source) => {
                return Err(Error::Invalid(
                    "cannot restore to this folder because the filesystem does not support safe atomic moves; choose a local folder instead".into(),
                ));
            }
            Err(source) => {
                return Err(Error::Io {
                    path: candidate,
                    source,
                });
            }
        }
    }

    Err(Error::AlreadyExists(projects_root.join(&base_slug)))
}

impl super::Inner {
    fn append_rows_strict_once(
        &mut self,
        device: &str,
        rows: Vec<Row>,
    ) -> std::result::Result<(), Vec<Row>> {
        if !matches!(self.disk.stat(PROJECT_FILE), Ok(Some(_))) {
            return Err(rows);
        }
        let path = stats::csv_path(device);
        let result = (|| -> Result<()> {
            if self
                .disk
                .stat(&path)?
                .is_some_and(|e| e.size >= stats::CSV_ROTATE)
            {
                self.rotate_csv(device, &path)?;
            }
            let mut text = String::new();
            let existing = self.disk.read_opt(&path)?;
            match &existing {
                None => {
                    self.disk.mkdir(STATS_DIR)?;
                    text.push_str(stats::CSV_HEADER);
                }
                Some(b) if b.iter().all(u8::is_ascii_whitespace) => {
                    text.push_str(stats::CSV_HEADER)
                }
                Some(b) if !b.ends_with(b"\n") => text.push('\n'),
                Some(_) => {}
            }
            text.extend(rows.iter().map(Row::to_csv));
            let mut whole = existing.unwrap_or_default();
            whole.extend_from_slice(text.as_bytes());
            self.disk.install_appended(&path, &whole)
        })();
        match result {
            Ok(()) => {
                self.session.flushed(&rows);
                Ok(())
            }
            Err(_) => Err(rows),
        }
    }

    pub(super) fn flush_stats_strict(&mut self) -> Result<()> {
        let mut rows = self.session.drain();
        if rows.is_empty() {
            return Ok(());
        }
        let Some(device) = self.device.clone() else {
            self.session.requeue(rows);
            return Err(Error::Io {
                path: self.disk.root.join(PROJECT_FILE),
                source: io::Error::other("stats device is not configured"),
            });
        };
        let delays = self.disk.fs.retry_delays().to_vec();
        for delay in std::iter::once(None).chain(delays.into_iter().map(Some)) {
            if let Some(d) = delay {
                std::thread::sleep(d);
            }
            match self.append_rows_strict_once(&device, rows) {
                Ok(()) => return Ok(()),
                Err(failed) => rows = failed,
            }
        }
        self.session.requeue(rows);
        Err(Error::Io {
            path: self.disk.root.join(PROJECT_FILE),
            source: io::Error::other("could not flush writing stats before backup"),
        })
    }

    fn ensure_no_live_conflicts(&self) -> Result<()> {
        let listed = super::conflicts::list(&self.disk, &self.store, &self.clock)?;
        if !listed.is_empty() {
            return Err(Error::Conflict(
                "unresolved conflicts exist; resolve them before saving a backup".into(),
            ));
        }
        if self.disk.stat(CONFLICTS_DIR)?.is_some() {
            for entry in self.disk.list(CONFLICTS_DIR)? {
                if !entry.name.starts_with(".notice-") {
                    return Err(Error::Conflict(
                        "unresolved conflicts exist; resolve them before saving a backup".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

fn verify_live_nodes_exported(store: &DocStore, exported: &ExportedInventory) -> Result<()> {
    for node in store.nodes.values() {
        if node.path.is_empty() {
            continue;
        }
        match &node.data {
            NodeData::Doc(_) => {
                if !exported.files.contains(&node.path) {
                    return Err(Error::Invalid(format!(
                        "live document `{}` would be omitted from backup",
                        node.path
                    )));
                }
            }
            NodeData::Folder {
                synthetic: false, ..
            } => {
                let folder_yaml = format!("{}/{FOLDER_FILE}", node.path);
                if !exported.dirs.contains(&node.path) || !exported.files.contains(&folder_yaml) {
                    return Err(Error::Invalid(format!(
                        "live folder `{}` would be omitted from backup",
                        node.path
                    )));
                }
            }
            NodeData::Folder {
                synthetic: true, ..
            } => {}
        }
    }
    Ok(())
}

impl Shared {
    pub fn export_backup_snapshot(
        &self,
        expected_instance: &str,
        out_zip_path: &Path,
    ) -> Result<Vec<String>> {
        let _slot = self.store();
        let mut inner = self.inner();
        if !self.is_open() {
            return Err(Error::NoProject);
        }
        if inner.open.instance != expected_instance {
            return Err(Error::Invalid(
                "open project changed before backup completed".into(),
            ));
        }
        inner.ensure_no_live_conflicts()?;
        inner.flush_stats_strict()?;
        let root = inner.disk.root.clone();
        let exported = export_project_zip_with_inventory(&root, out_zip_path)?;
        verify_live_nodes_exported(&inner.store, &exported)?;
        validate_backup_zip(out_zip_path)?;
        let skipped = exported.skipped;
        drop(inner);
        drop(_slot);
        Ok(skipped)
    }
}
