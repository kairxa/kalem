use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::desktop;
use super::validate::{
    entry_size_limit, is_allowed_project_path, is_cutting_rel, is_text_path, sanitize_kalem_yaml,
    try_read_valid_style_for_export, validate_rel_path,
};
use super::zip_check::{
    self, BoundedWriter, MAX_ARCHIVE_ENTRIES, MAX_BACKUP_ZIP_BYTES, MAX_TEXT_TOTAL_BYTES,
    MAX_UNCOMPRESSED_BYTES,
};
use crate::cuttings::{
    CUTTINGS_DIR, CuttingKind, MAX_CUTTING_DIR_SCAN, MAX_CUTTING_FILE_BYTES, MAX_CUTTINGS_HARD,
    MAX_CUTTINGS_HARD_BYTES, parse_cutting_file,
};
use crate::project::format::{FOLDER_FILE, PROJECT_FILE};
use crate::safe_io::{
    OpenRegularOutcome, is_unsafe_link_or_junction, open_regular_no_follow, read_dir_bounded,
};
use crate::store::{DocStore, NodeData};
use crate::style::STYLE_FILE;
use crate::{Error, Result};

enum WalkItem {
    Dir(String),
    File { rel: String, abs: PathBuf },
}

pub(super) struct ExportedInventory {
    pub(super) files: HashSet<String>,
    pub(super) dirs: HashSet<String>,
    pub(super) skipped: Vec<String>,
}

#[derive(Default)]
struct KindBudget {
    cutting_count: usize,
    cutting_bytes: u64,
    scrivener_count: usize,
    scrivener_bytes: u64,
}

impl KindBudget {
    fn try_accept(&mut self, kind: CuttingKind, len: u64) -> bool {
        match kind {
            CuttingKind::Cutting => {
                if self.cutting_count >= MAX_CUTTINGS_HARD
                    || self.cutting_bytes.saturating_add(len) > MAX_CUTTINGS_HARD_BYTES
                {
                    return false;
                }
                self.cutting_count += 1;
                self.cutting_bytes = self.cutting_bytes.saturating_add(len);
                true
            }
            CuttingKind::ScrivenerVersion => {
                if self.scrivener_count >= MAX_CUTTINGS_HARD
                    || self.scrivener_bytes.saturating_add(len) > MAX_CUTTINGS_HARD_BYTES
                {
                    return false;
                }
                self.scrivener_count += 1;
                self.scrivener_bytes = self.scrivener_bytes.saturating_add(len);
                true
            }
        }
    }
}

fn collect_cuttings_items(
    dir: &Path,
    out: &mut Vec<WalkItem>,
    skipped: &mut Vec<String>,
) -> Result<()> {
    let (entries, truncated) =
        read_dir_bounded(dir, MAX_CUTTING_DIR_SCAN).map_err(|source| Error::Io {
            path: dir.to_path_buf(),
            source,
        })?;
    if truncated {
        skipped.push(format!("{CUTTINGS_DIR}/*"));
    }
    for entry in entries {
        let rel = format!("{CUTTINGS_DIR}/{}", entry.name);
        if !entry.is_file || !is_allowed_project_path(&rel, false) {
            skipped.push(rel);
            continue;
        }
        if validate_rel_path(&rel).is_err() {
            skipped.push(rel);
            continue;
        }
        out.push(WalkItem::File {
            rel,
            abs: dir.join(&entry.name),
        });
    }
    Ok(())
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
    if prefix == CUTTINGS_DIR {
        return collect_cuttings_items(dir, out, skipped);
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
            if at_root
                && (!desktop::is_allowed_root_name(&name)
                    || name == STYLE_FILE
                    || name == CUTTINGS_DIR)
            {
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
            if at_root
                && (!desktop::is_allowed_root_name(&name)
                    || name == STYLE_FILE
                    || name == CUTTINGS_DIR)
            {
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

pub(super) fn map_zip_err(err: zip::result::ZipError, path: &Path) -> Error {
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

fn try_read_valid_cutting_for_export(rel: &str, abs: &Path) -> Option<(Vec<u8>, CuttingKind)> {
    let name = rel.strip_prefix(&format!("{CUTTINGS_DIR}/"))?;
    let stem = name.strip_suffix(".md")?;
    let outcome = open_regular_no_follow(abs, MAX_CUTTING_FILE_BYTES).ok()?;
    let OpenRegularOutcome::File { mut file, .. } = outcome else {
        return None;
    };
    let raw = file.read_all_bounded().ok()?;
    let detail = parse_cutting_file(stem, &raw).ok()?;
    Some((raw, detail.item.kind))
}

pub(super) fn export_project_zip_with_inventory(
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
    let mut cutting_budget = KindBudget::default();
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
                if is_cutting_rel(&rel) {
                    let Some((raw, kind)) = try_read_valid_cutting_for_export(&rel, &abs) else {
                        exported.files.remove(&rel);
                        exported.skipped.push(rel);
                        continue;
                    };
                    let len = raw.len() as u64;
                    if !cutting_budget.try_accept(kind, len) {
                        exported.files.remove(&rel);
                        exported.skipped.push(rel);
                        continue;
                    }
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

pub(super) fn verify_live_nodes_exported(
    store: &DocStore,
    exported: &ExportedInventory,
) -> Result<()> {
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
