use std::collections::HashSet;
use std::io;
use std::path::PathBuf;

use super::guarded_write::{
    GuardedOutcome, create_new_guarded, replace_guarded, verify_raw_disk_target,
};
use super::{Inner, Project, Shared, ids};
use crate::cuttings::{
    CUTTINGS_DIR, CuttingCreateRequest, CuttingDetail, CuttingItem, CuttingKind, CuttingsListing,
    MAX_CUTTING_DIR_SCAN, MAX_CUTTING_FILE_BYTES, MAX_CUTTINGS_HARD, MAX_CUTTINGS_HARD_BYTES,
    MAX_CUTTINGS_SOFT, MAX_CUTTINGS_SOFT_BYTES, is_valid_cutting_filename, is_valid_cutting_id,
    parse_cutting_file, serialize_cutting_file,
};
use crate::safe_io::{
    OpenRegularOutcome, dir_identity, is_unsafe_link_or_junction, open_regular_no_follow,
    read_dir_bounded, remove_file_verified_in,
};
use crate::store::hash;
use crate::watch::Expect;
use crate::{Error, Result};

fn cutting_rel(id: &str) -> String {
    format!("{CUTTINGS_DIR}/{id}.md")
}

fn clean_cutting_title(raw: &str, body: &str) -> Result<String> {
    let trimmed = raw.trim();
    let candidate = if trimmed.is_empty() {
        derive_title_from_body(body)
    } else {
        trimmed.to_owned()
    };
    if candidate.is_empty() || candidate.chars().count() > 160 {
        return Err(Error::Invalid("invalid_cutting_title".into()));
    }
    if candidate.chars().any(char::is_control) {
        return Err(Error::Invalid("invalid_cutting_title".into()));
    }
    Ok(candidate)
}

fn derive_title_from_body(body: &str) -> String {
    let words: Vec<&str> = body.split_whitespace().take(7).collect();
    if words.is_empty() {
        return "Untitled cutting".to_owned();
    }
    let joined = words.join(" ");
    let mut out: String = joined.chars().take(60).collect();
    if joined.chars().count() > 60 {
        out.push('…');
    }
    out
}

fn clean_source_title(raw: Option<String>) -> Result<Option<String>> {
    let Some(s) = raw else {
        return Ok(None);
    };
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > 160 || trimmed.chars().any(char::is_control) {
        return Err(Error::Invalid("invalid_cutting_source_title".into()));
    }
    Ok(Some(trimmed.to_owned()))
}

struct ScanSummary {
    listing: CuttingsListing,
    existing_ids: HashSet<String>,
    cutting_count: usize,
    cutting_bytes: u64,
    scrivener_count: usize,
    scrivener_bytes: u64,
}

impl Inner {
    fn cuttings_dir_abs(&self) -> Result<PathBuf> {
        self.disk.checked_abs(CUTTINGS_DIR)
    }

    fn verify_cuttings_dir_safe(&self) -> Result<Option<PathBuf>> {
        let abs = self.cuttings_dir_abs()?;
        match std::fs::symlink_metadata(&abs) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(Error::Io { path: abs, source }),
            Ok(meta) => {
                if is_unsafe_link_or_junction(&abs).unwrap_or(true) || !meta.file_type().is_dir() {
                    return Err(Error::Invalid("cuttings_dir_unsafe".into()));
                }
                Ok(Some(abs))
            }
        }
    }

    fn scan_cuttings(&self) -> Result<ScanSummary> {
        let mut summary = ScanSummary {
            listing: CuttingsListing {
                items: Vec::new(),
                skipped_invalid: 0,
                skipped_unreadable: 0,
                scan_truncated: false,
                quota_exceeded: false,
            },
            existing_ids: HashSet::new(),
            cutting_count: 0,
            cutting_bytes: 0,
            scrivener_count: 0,
            scrivener_bytes: 0,
        };
        let Some(dir_abs) = self.verify_cuttings_dir_safe()? else {
            return Ok(summary);
        };
        let (entries, truncated) =
            read_dir_bounded(&dir_abs, MAX_CUTTING_DIR_SCAN).map_err(|source| Error::Io {
                path: dir_abs.clone(),
                source,
            })?;
        summary.listing.scan_truncated = truncated;
        for entry in entries {
            let Some(stem) = entry
                .is_file
                .then(|| is_valid_cutting_filename(&entry.name))
                .flatten()
            else {
                summary.listing.skipped_invalid = summary.listing.skipped_invalid.saturating_add(1);
                continue;
            };
            summary.existing_ids.insert(stem.to_owned());
            let abs = dir_abs.join(&entry.name);
            let opened = match open_regular_no_follow(&abs, MAX_CUTTING_FILE_BYTES) {
                Ok(o) => o,
                Err(_) => {
                    summary.listing.skipped_unreadable =
                        summary.listing.skipped_unreadable.saturating_add(1);
                    continue;
                }
            };
            let mut file = match opened {
                OpenRegularOutcome::File { file, .. } => file,
                OpenRegularOutcome::TooBig | OpenRegularOutcome::NotRegular => {
                    summary.listing.skipped_invalid =
                        summary.listing.skipped_invalid.saturating_add(1);
                    continue;
                }
                OpenRegularOutcome::NotDownloaded => {
                    summary.listing.skipped_unreadable =
                        summary.listing.skipped_unreadable.saturating_add(1);
                    continue;
                }
            };
            let Ok(raw) = file.read_all_bounded() else {
                summary.listing.skipped_unreadable =
                    summary.listing.skipped_unreadable.saturating_add(1);
                continue;
            };
            let Ok(detail) = parse_cutting_file(stem, &raw) else {
                summary.listing.skipped_invalid = summary.listing.skipped_invalid.saturating_add(1);
                continue;
            };
            let len = raw.len() as u64;
            let (cnt, bytes) = match detail.item.kind {
                CuttingKind::Cutting => (&mut summary.cutting_count, &mut summary.cutting_bytes),
                CuttingKind::ScrivenerVersion => {
                    (&mut summary.scrivener_count, &mut summary.scrivener_bytes)
                }
            };
            if *cnt >= MAX_CUTTINGS_HARD || bytes.saturating_add(len) > MAX_CUTTINGS_HARD_BYTES {
                summary.listing.scan_truncated = true;
                continue;
            }
            *cnt += 1;
            *bytes = bytes.saturating_add(len);
            summary.listing.items.push(detail.item);
        }
        summary.listing.items.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        summary.listing.quota_exceeded = summary.cutting_count >= MAX_CUTTINGS_SOFT
            || summary.cutting_bytes >= MAX_CUTTINGS_SOFT_BYTES;
        Ok(summary)
    }

    pub(super) fn cuttings_list(&self) -> Result<CuttingsListing> {
        Ok(self.scan_cuttings()?.listing)
    }

    pub(super) fn cutting_read(&self, id: &str) -> Result<CuttingDetail> {
        if !is_valid_cutting_id(id) {
            return Err(Error::Invalid("invalid_cutting_id".into()));
        }
        let Some(dir_abs) = self.verify_cuttings_dir_safe()? else {
            return Err(Error::NotFound(id.to_owned()));
        };
        let abs = dir_abs.join(format!("{id}.md"));
        let opened = match open_regular_no_follow(&abs, MAX_CUTTING_FILE_BYTES) {
            Ok(o) => o,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(Error::NotFound(id.to_owned()));
            }
            Err(source) => return Err(Error::Io { path: abs, source }),
        };
        let mut file = match opened {
            OpenRegularOutcome::File { file, .. } => file,
            OpenRegularOutcome::TooBig => return Err(Error::Invalid("cutting_too_large".into())),
            OpenRegularOutcome::NotRegular | OpenRegularOutcome::NotDownloaded => {
                return Err(Error::Invalid("cutting_unreadable".into()));
            }
        };
        let raw = file
            .read_all_bounded()
            .map_err(|source| Error::Io { path: abs, source })?;
        parse_cutting_file(id, &raw)
            .map_err(|message| self.disk.format_err(&cutting_rel(id), message))
    }

    pub(super) fn cutting_create(
        &mut self,
        expected_instance: &str,
        req: CuttingCreateRequest,
    ) -> Result<CuttingItem> {
        if self.open.instance != expected_instance {
            return Err(Error::Invalid("project_changed".into()));
        }
        if req.body.trim().is_empty() {
            return Err(Error::Invalid("cutting_body_empty".into()));
        }
        let title = clean_cutting_title(req.title.as_deref().unwrap_or(""), &req.body)?;
        let source_title = clean_source_title(req.source_title)?;
        let summary = self.scan_cuttings()?;
        if summary.cutting_count >= MAX_CUTTINGS_SOFT
            || summary.cutting_bytes >= MAX_CUTTINGS_SOFT_BYTES
        {
            return Err(Error::Invalid("cuttings_quota_exceeded".into()));
        }
        let id = format!(
            "cut_{}",
            ids::new_id(|cand| summary.existing_ids.contains(&format!("cut_{cand}")))
        );
        let created_at = (self.clock)()
            .to_utc()
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let bytes = serialize_cutting_file(
            &id,
            req.kind,
            &title,
            req.source_scene_id.as_deref(),
            source_title.as_deref(),
            &created_at,
            &req.body,
        )
        .map_err(Error::Invalid)?;
        if summary.cutting_bytes.saturating_add(bytes.len() as u64) > MAX_CUTTINGS_SOFT_BYTES {
            return Err(Error::Invalid("cuttings_quota_exceeded".into()));
        }
        if self.verify_cuttings_dir_safe()?.is_none() {
            self.disk.mkdir_durable(CUTTINGS_DIR)?;
        }
        let _ = self.verify_cuttings_dir_safe()?;
        let rel = cutting_rel(&id);
        let durability_warning = match create_new_guarded(&mut self.disk, &rel, &bytes, &mut |d| {
            d.stat(&rel).ok().flatten().is_none()
        })? {
            GuardedOutcome::Written { durability_warning } => durability_warning,
            GuardedOutcome::Stale => return Err(Error::Conflict("cutting_already_exists".into())),
        };
        let mut parsed = parse_cutting_file(&id, &bytes).map_err(Error::Invalid)?;
        parsed.item.durability_warning = durability_warning;
        Ok(parsed.item)
    }

    pub(super) fn cutting_rename(
        &mut self,
        expected_instance: &str,
        id: &str,
        title: &str,
    ) -> Result<CuttingItem> {
        if self.open.instance != expected_instance {
            return Err(Error::Invalid("project_changed".into()));
        }
        if !is_valid_cutting_id(id) {
            return Err(Error::Invalid("invalid_cutting_id".into()));
        }
        let Some(dir_abs) = self.verify_cuttings_dir_safe()? else {
            return Err(Error::NotFound(id.to_owned()));
        };
        let abs = dir_abs.join(format!("{id}.md"));
        let opened = match open_regular_no_follow(&abs, MAX_CUTTING_FILE_BYTES) {
            Ok(o) => o,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(Error::NotFound(id.to_owned()));
            }
            Err(source) => return Err(Error::Io { path: abs, source }),
        };
        let mut file = match opened {
            OpenRegularOutcome::File { file, .. } => file,
            OpenRegularOutcome::TooBig => return Err(Error::Invalid("cutting_too_large".into())),
            OpenRegularOutcome::NotRegular | OpenRegularOutcome::NotDownloaded => {
                return Err(Error::Invalid("cutting_unreadable".into()));
            }
        };
        let raw = file
            .read_all_bounded()
            .map_err(|source| Error::Io { path: abs, source })?;
        let pre_hash = hash(&raw);
        let rel = cutting_rel(id);
        let mut detail = parse_cutting_file(id, &raw).map_err(|m| self.disk.format_err(&rel, m))?;
        let clean = title.trim();
        if clean.is_empty() || clean.chars().count() > 160 || clean.chars().any(char::is_control) {
            return Err(Error::Invalid("invalid_cutting_title".into()));
        }
        detail.item.title = clean.to_owned();
        let out_bytes = serialize_cutting_file(
            &detail.item.id,
            detail.item.kind,
            &detail.item.title,
            detail.item.source_scene_id.as_deref(),
            detail.item.source_title.as_deref(),
            &detail.item.created_at,
            &detail.body,
        )
        .map_err(Error::Invalid)?;
        let durability_warning =
            match replace_guarded(&mut self.disk, &rel, &out_bytes, &mut |d| {
                verify_raw_disk_target(d, &rel, &pre_hash)
                    .ok()
                    .flatten()
                    .is_some()
            })? {
                GuardedOutcome::Written { durability_warning } => durability_warning,
                GuardedOutcome::Stale => return Err(Error::Conflict("cutting_changed".into())),
            };
        let mut parsed = parse_cutting_file(id, &out_bytes).map_err(Error::Invalid)?;
        parsed.item.durability_warning = durability_warning;
        Ok(parsed.item)
    }

    pub(super) fn cutting_delete(
        &mut self,
        expected_instance: &str,
        id: &str,
    ) -> Result<CuttingDetail> {
        if self.open.instance != expected_instance {
            return Err(Error::Invalid("project_changed".into()));
        }
        if !is_valid_cutting_id(id) {
            return Err(Error::Invalid("invalid_cutting_id".into()));
        }
        let Some(dir_abs) = self.verify_cuttings_dir_safe()? else {
            return Err(Error::NotFound(id.to_owned()));
        };
        let dir_id = dir_identity(&dir_abs).map_err(|source| Error::Io {
            path: dir_abs.clone(),
            source,
        })?;
        let filename = format!("{id}.md");
        let abs = dir_abs.join(&filename);
        let opened = match open_regular_no_follow(&abs, MAX_CUTTING_FILE_BYTES) {
            Ok(o) => o,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(Error::NotFound(id.to_owned()));
            }
            Err(source) => return Err(Error::Io { path: abs, source }),
        };
        let mut file = match opened {
            OpenRegularOutcome::File { file, .. } => file,
            OpenRegularOutcome::TooBig => return Err(Error::Invalid("cutting_too_large".into())),
            OpenRegularOutcome::NotRegular | OpenRegularOutcome::NotDownloaded => {
                return Err(Error::Invalid("cutting_unreadable".into()));
            }
        };
        let file_id = file.handle_identity().map_err(|source| Error::Io {
            path: abs.clone(),
            source,
        })?;
        let raw = file.read_all_bounded().map_err(|source| Error::Io {
            path: abs.clone(),
            source,
        })?;
        let rel = cutting_rel(id);
        let detail = parse_cutting_file(id, &raw).map_err(|m| self.disk.format_err(&rel, m))?;
        drop(file);
        remove_file_verified_in(&dir_abs, &filename, dir_id, file_id).map_err(|source| {
            if source.kind() == io::ErrorKind::InvalidData {
                Error::Conflict("cutting_changed".into())
            } else {
                Error::Io {
                    path: abs.clone(),
                    source,
                }
            }
        })?;
        self.disk.writes.record(abs, Expect::Absent);
        self.disk.changed();
        self.disk.notify(&rel);
        Ok(detail)
    }

    pub(super) fn cutting_restore(
        &mut self,
        expected_instance: &str,
        detail: CuttingDetail,
    ) -> Result<CuttingItem> {
        if self.open.instance != expected_instance {
            return Err(Error::Invalid("project_changed".into()));
        }
        if !is_valid_cutting_id(&detail.item.id) {
            return Err(Error::Invalid("invalid_cutting_id".into()));
        }
        let bytes = serialize_cutting_file(
            &detail.item.id,
            detail.item.kind,
            &detail.item.title,
            detail.item.source_scene_id.as_deref(),
            detail.item.source_title.as_deref(),
            &detail.item.created_at,
            &detail.body,
        )
        .map_err(Error::Invalid)?;
        let summary = self.scan_cuttings()?;
        let (cnt, used) = match detail.item.kind {
            CuttingKind::Cutting => (summary.cutting_count, summary.cutting_bytes),
            CuttingKind::ScrivenerVersion => (summary.scrivener_count, summary.scrivener_bytes),
        };
        if cnt >= MAX_CUTTINGS_HARD
            || used.saturating_add(bytes.len() as u64) > MAX_CUTTINGS_HARD_BYTES
        {
            return Err(Error::Invalid("cuttings_quota_exceeded".into()));
        }
        if self.verify_cuttings_dir_safe()?.is_none() {
            self.disk.mkdir_durable(CUTTINGS_DIR)?;
        }
        let _ = self.verify_cuttings_dir_safe()?;
        let rel = cutting_rel(&detail.item.id);
        match create_new_guarded(&mut self.disk, &rel, &bytes, &mut |d| {
            d.stat(&rel).ok().flatten().is_none()
        })? {
            GuardedOutcome::Written { .. } => {}
            GuardedOutcome::Stale => return Err(Error::Conflict("cutting_already_exists".into())),
        }
        let parsed = parse_cutting_file(&detail.item.id, &bytes).map_err(Error::Invalid)?;
        Ok(parsed.item)
    }
}

impl Project {
    pub fn cuttings_list(&self) -> Result<CuttingsListing> {
        self.lock().cuttings_list()
    }

    pub fn cutting_read(&self, id: &str) -> Result<CuttingDetail> {
        self.lock().cutting_read(id)
    }

    pub fn cutting_create(
        &self,
        expected_instance: &str,
        req: CuttingCreateRequest,
    ) -> Result<CuttingItem> {
        self.lock().cutting_create(expected_instance, req)
    }

    pub fn cutting_rename(
        &self,
        expected_instance: &str,
        id: &str,
        title: &str,
    ) -> Result<CuttingItem> {
        self.lock().cutting_rename(expected_instance, id, title)
    }

    pub fn cutting_delete(&self, expected_instance: &str, id: &str) -> Result<CuttingDetail> {
        self.lock().cutting_delete(expected_instance, id)
    }

    pub fn cutting_restore(
        &self,
        expected_instance: &str,
        detail: CuttingDetail,
    ) -> Result<CuttingItem> {
        self.lock().cutting_restore(expected_instance, detail)
    }
}

impl Shared {
    pub fn cuttings_list(&self) -> Result<CuttingsListing> {
        self.inner().cuttings_list()
    }

    pub fn cutting_read(&self, id: &str) -> Result<CuttingDetail> {
        self.inner().cutting_read(id)
    }

    pub fn cutting_create(
        &self,
        expected_instance: &str,
        req: CuttingCreateRequest,
    ) -> Result<CuttingItem> {
        self.inner().cutting_create(expected_instance, req)
    }

    pub fn cutting_rename(
        &self,
        expected_instance: &str,
        id: &str,
        title: &str,
    ) -> Result<CuttingItem> {
        self.inner().cutting_rename(expected_instance, id, title)
    }

    pub fn cutting_delete(&self, expected_instance: &str, id: &str) -> Result<CuttingDetail> {
        self.inner().cutting_delete(expected_instance, id)
    }

    pub fn cutting_restore(
        &self,
        expected_instance: &str,
        detail: CuttingDetail,
    ) -> Result<CuttingItem> {
        self.inner().cutting_restore(expected_instance, detail)
    }
}
