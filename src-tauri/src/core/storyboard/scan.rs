use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use unicode_normalization::UnicodeNormalization;

use super::ast::{BlockKind, PageBlock, StoryboardDoc};
use super::engine::SpreadLayout;
use super::local_store::{ChapterLinkState, RoughRecord};
use super::roughs::{is_supported_rough_ext, probe_oriented_dims};
use super::safe_io::{
    BoundedSeekFile, OpenRegularOutcome, is_unsafe_link_or_junction, open_regular_no_follow,
};
use super::sketch_render::KALEM_ROUGH_TEXT_PAYLOAD;
use crate::core::assets::{MAX_INPUT, resolve as resolve_asset, slug as asset_slug};
use crate::core::fs::io_err;
use crate::core::{Error, Result};

pub const MAX_DIR_ENTRIES: usize = 2_000;
pub const MAX_IMAGE_FILES: usize = 500;
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const MAX_PNG_MARKER_CHUNKS: usize = 16;
const MAX_PNG_MARKER_BYTES: u64 = 64 * 1024;
const MAX_PNG_TEXT_CHUNK_LEN: usize = 4_096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ScanEntryStatus {
    Matched,
    Unchanged,
    Conflict,
    Unmatched,
    NotDownloaded,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ScanEntrySummary {
    pub entry_index: u32,
    pub file_name: String,
    pub status: ScanEntryStatus,
    pub target_block_index: Option<u32>,
    pub width: u32,
    pub height: u32,
    pub orientation: u8,
    pub oriented_landscape: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RefreshScanPlan {
    pub scan_id: String,
    pub doc_id: String,
    pub folder: String,
    pub truncated: bool,
    pub entries: Vec<ScanEntrySummary>,
}

#[derive(Debug, Clone)]
pub struct HeldScanEntry {
    pub file_name: String,
    pub full_path: PathBuf,
    pub source_size: u64,
    pub source_mtime_ms: u64,
    pub source_blake3: String,
    pub width: u32,
    pub height: u32,
    pub orientation: u8,
    pub status: ScanEntryStatus,
    pub target_block_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct HeldScan {
    pub scan_id: String,
    pub open_gen: u64,
    pub doc_id: String,
    pub folder: PathBuf,
    pub entries: Vec<HeldScanEntry>,
}

fn nfc_lower(s: &str) -> String {
    s.nfc().collect::<String>().to_lowercase()
}

fn strip_copy_suffix(lower: &str) -> &str {
    let Some(without_close) = lower.strip_suffix(')') else {
        return lower;
    };
    let Some((prefix, num_str)) = without_close.rsplit_once(" (") else {
        return lower;
    };
    if !num_str.is_empty()
        && num_str.bytes().all(|b| b.is_ascii_digit())
        && let Ok(n) = num_str.parse::<u32>()
        && (2..=99).contains(&n)
        && n.to_string() == num_str
    {
        prefix
    } else {
        lower
    }
}

pub fn is_kalem_export_subfolder(name: &str) -> bool {
    if name.starts_with('.') || name.contains('/') || name.contains('\\') {
        return false;
    }
    let lower = nfc_lower(name);
    let base = strip_copy_suffix(&lower);
    base.ends_with(" - psds") || base.ends_with(" - roughs") || base.ends_with(" - draf")
}

pub fn revalidate_held_source_path<'a>(
    canon_folder: &Path,
    held: &'a HeldScanEntry,
) -> Result<(PathBuf, &'a str)> {
    if let Some((subdir, leaf)) = held.file_name.split_once('/') {
        if subdir.is_empty()
            || leaf.is_empty()
            || leaf.contains('/')
            || subdir.contains('\\')
            || leaf.contains('\\')
            || subdir == "."
            || subdir == ".."
            || leaf == "."
            || leaf == ".."
            || !is_kalem_export_subfolder(subdir)
        {
            return Err(Error::Invalid("invalid source subfolder path".into()));
        }
        let raw_leaf = held
            .full_path
            .file_name()
            .ok_or_else(|| Error::Invalid("invalid source filename".into()))?;
        let raw_subdir = held
            .full_path
            .parent()
            .and_then(|p| p.file_name())
            .ok_or_else(|| Error::Invalid("invalid source subfolder path".into()))?;
        let raw_subdir_nfc: String = raw_subdir.to_string_lossy().nfc().collect();
        let raw_leaf_nfc: String = raw_leaf.to_string_lossy().nfc().collect();
        if raw_subdir_nfc != subdir
            || raw_leaf_nfc != leaf
            || raw_subdir_nfc.contains('/')
            || raw_subdir_nfc.contains('\\')
            || raw_leaf_nfc.contains('/')
            || raw_leaf_nfc.contains('\\')
        {
            return Err(Error::Invalid("invalid source subfolder path".into()));
        }
        let subdir_path = canon_folder.join(raw_subdir);
        if is_unsafe_link_or_junction(&subdir_path).unwrap_or(true)
            || !std::fs::symlink_metadata(&subdir_path)
                .map_err(|e| io_err(&subdir_path, e))?
                .is_dir()
        {
            return Err(Error::Invalid(format!(
                "source subfolder {subdir} is no longer a safe directory"
            )));
        }
        return Ok((subdir_path.join(raw_leaf), leaf));
    }
    let leaf_os = held
        .full_path
        .file_name()
        .ok_or_else(|| Error::Invalid("invalid source filename".into()))?;
    Ok((canon_folder.join(leaf_os), held.file_name.as_str()))
}

fn has_kalem_export_png_marker(file: &mut BoundedSeekFile) -> bool {
    // adr:storyboard-drawing-export
    let found = scan_png_for_kalem_marker(file);
    let _ = file.seek(SeekFrom::Start(0));
    found
}

fn scan_png_for_kalem_marker(file: &mut BoundedSeekFile) -> bool {
    if file.seek(SeekFrom::Start(0)).is_err() {
        return false;
    }
    let mut sig = [0u8; 8];
    if file.read_exact(&mut sig).is_err() || &sig != PNG_SIGNATURE {
        return false;
    }
    let mut scanned: u64 = 8;
    for _ in 0..MAX_PNG_MARKER_CHUNKS {
        if scanned >= MAX_PNG_MARKER_BYTES {
            break;
        }
        let mut hdr = [0u8; 8];
        if file.read_exact(&mut hdr).is_err() {
            break;
        }
        let chunk_len = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
        let chunk_type = &hdr[4..8];
        scanned = scanned.saturating_add(8);
        if chunk_type == b"IDAT" || chunk_type == b"IEND" {
            break;
        }
        if chunk_type == b"tEXt" && chunk_len <= MAX_PNG_TEXT_CHUNK_LEN as u64 {
            let mut payload = vec![0u8; chunk_len as usize];
            if file.read_exact(&mut payload).is_err() {
                break;
            }
            if payload.as_slice() == KALEM_ROUGH_TEXT_PAYLOAD {
                return true;
            }
            let mut crc = [0u8; 4];
            if file.read_exact(&mut crc).is_err() {
                break;
            }
            scanned = scanned.saturating_add(chunk_len + 4);
        } else {
            let skip = match i64::try_from(chunk_len.saturating_add(4)) {
                Ok(v) => v,
                Err(_) => break,
            };
            if file.seek(SeekFrom::Current(skip)).is_err() {
                break;
            }
            scanned = scanned.saturating_add(chunk_len.saturating_add(4));
        }
    }
    false
}

fn extract_folio_range(file_name: &str) -> Option<(u32, u32)> {
    let leaf = file_name.rsplit('/').next().unwrap_or(file_name);
    let stem = leaf.rsplit_once('.').map_or(leaf, |(s, _)| s);
    let mut nums: Vec<u32> = Vec::new();
    let mut cur = String::new();
    for ch in stem.chars() {
        if ch.is_ascii_digit() {
            cur.push(ch);
        } else if !cur.is_empty() {
            if let Ok(v) = cur.parse::<u32>() {
                nums.push(v);
            }
            cur.clear();
        }
    }
    if !cur.is_empty()
        && let Ok(v) = cur.parse::<u32>()
    {
        nums.push(v);
    }
    if nums.is_empty() {
        return None;
    }
    let last = *nums.last()?;
    if nums.len() >= 2 {
        let prev = nums[nums.len() - 2];
        if prev + 1 == last
            && (stem.contains(&format!("{prev}-{last}"))
                || stem.contains(&format!("{prev:02}-{last:02}"))
                || stem.contains(&format!("{prev:03}-{last:03}")))
        {
            return Some((prev, last));
        }
    }
    Some((last, last))
}

fn block_index_for_asset(doc_path: &str, doc: &StoryboardDoc, asset_path: &str) -> Option<usize> {
    doc.blocks.iter().find_map(|b| {
        let rough = b.rough.as_ref()?;
        let resolved = resolve_asset(doc_path, &rough.path)?;
        (resolved == asset_path).then_some(b.index)
    })
}

fn block_index_for_folio(
    layout: &SpreadLayout,
    blocks: &[PageBlock],
    range: (u32, u32),
) -> Option<usize> {
    let mut hit = None;
    for row in &layout.rows {
        for slot in &row.slots {
            if let super::engine::SpreadSlot::Block {
                block_index,
                folio_start,
                folio_end,
                ..
            } = slot
                && (*folio_start, *folio_end) == range
                && blocks
                    .get(*block_index)
                    .is_some_and(|b| b.kind != BlockKind::Blank)
            {
                if hit.is_some() {
                    return None;
                }
                hit = Some(*block_index);
            }
        }
    }
    hit
}

fn block_index_for_anchor(doc: &StoryboardDoc, anchor: &str) -> Option<usize> {
    let mut hit = None;
    for b in &doc.blocks {
        if b.kind == BlockKind::Blank {
            continue;
        }
        let Some(label) = b.label.as_deref() else {
            continue;
        };
        if asset_slug(label) == anchor {
            if hit.is_some() {
                return None;
            }
            hit = Some(b.index);
        }
    }
    hit
}

fn match_target(
    file_name: &str,
    doc_path: &str,
    doc: &StoryboardDoc,
    layout: &SpreadLayout,
    record: Option<&RoughRecord>,
) -> (ScanEntryStatus, Option<usize>, Option<String>) {
    let by_record = record.and_then(|r| {
        block_index_for_asset(doc_path, doc, &r.asset_path).or_else(|| {
            r.page_anchor
                .as_deref()
                .and_then(|a| block_index_for_anchor(doc, a))
        })
    });
    let by_name = extract_folio_range(file_name)
        .and_then(|range| block_index_for_folio(layout, &doc.blocks, range));

    match (by_record, by_name) {
        (Some(r_idx), Some(n_idx)) if r_idx != n_idx => (
            ScanEntryStatus::Conflict,
            Some(r_idx),
            Some("record_vs_filename_mismatch".into()),
        ),
        (Some(r_idx), _) => (ScanEntryStatus::Matched, Some(r_idx), None),
        (None, Some(n_idx)) => (ScanEntryStatus::Matched, Some(n_idx), None),
        (None, None) => (ScanEntryStatus::Unmatched, None, None),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn scan_linked_folder(
    scan_id: String,
    open_gen: u64,
    doc_id: &str,
    doc_path: &str,
    folder: &Path,
    doc: &StoryboardDoc,
    layout: &SpreadLayout,
    link_state: Option<&ChapterLinkState>,
    existing_roughs: &HashSet<String>,
    cancel: &Arc<AtomicBool>,
    mut on_progress: impl FnMut(usize, usize),
) -> Result<(RefreshScanPlan, HeldScan)> {
    let dir_iter = std::fs::read_dir(folder).map_err(|e| io_err(folder, e))?;

    let mut records_by_key: HashMap<String, &RoughRecord> = HashMap::new();
    if let Some(state) = link_state {
        for (name, rec) in &state.records {
            records_by_key.insert(nfc_lower(name), rec);
        }
    }

    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    let mut export_subdirs: Vec<(String, PathBuf)> = Vec::new();
    let mut dir_count = 0usize;
    let mut truncated = false;
    for item in dir_iter {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Invalid("scan cancelled".into()));
        }
        dir_count += 1;
        if dir_count > MAX_DIR_ENTRIES {
            truncated = true;
            break;
        }
        let Ok(entry) = item else { continue };
        let name = entry
            .file_name()
            .to_string_lossy()
            .nfc()
            .collect::<String>();
        let path = entry.path();
        if entry.file_type().is_ok_and(|ft| ft.is_dir()) && is_kalem_export_subfolder(&name) {
            if !is_unsafe_link_or_junction(&path).unwrap_or(true) {
                export_subdirs.push((name, path));
            }
            continue;
        }
        let is_icloud_stub = name.starts_with('.') && name.ends_with(".icloud");
        if !is_icloud_stub && (name.starts_with('.') || !is_supported_rough_ext(&name)) {
            continue;
        }
        candidates.push((name, path));
    }
    export_subdirs.sort_by(|a, b| a.0.cmp(&b.0));
    for (subdir_name, subdir_path) in export_subdirs {
        if truncated {
            break;
        }
        if is_unsafe_link_or_junction(&subdir_path).unwrap_or(true) {
            continue;
        }
        let Ok(sub_iter) = std::fs::read_dir(&subdir_path) else {
            continue;
        };
        for item in sub_iter {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Invalid("scan cancelled".into()));
            }
            dir_count += 1;
            if dir_count > MAX_DIR_ENTRIES {
                truncated = true;
                break;
            }
            let Ok(entry) = item else { continue };
            if entry.file_type().is_ok_and(|ft| ft.is_dir()) {
                continue;
            }
            let leaf = entry
                .file_name()
                .to_string_lossy()
                .nfc()
                .collect::<String>();
            let is_icloud_stub = leaf.starts_with('.') && leaf.ends_with(".icloud");
            if !is_icloud_stub && (leaf.starts_with('.') || !is_supported_rough_ext(&leaf)) {
                continue;
            }
            candidates.push((format!("{subdir_name}/{leaf}"), entry.path()));
        }
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0));
    if candidates.len() > MAX_IMAGE_FILES {
        candidates.truncate(MAX_IMAGE_FILES);
        truncated = true;
    }

    let total = candidates.len();
    let mut summaries = Vec::with_capacity(total);
    let mut held_entries = Vec::with_capacity(total);
    let mut target_counts: HashMap<u32, usize> = HashMap::new();

    for (done, (name, full_path)) in candidates.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Invalid("scan cancelled".into()));
        }
        let key = nfc_lower(&name);
        let record = records_by_key.get(&key).copied();
        let entry_index = summaries.len();
        let (summary, held) = scan_one_candidate(
            entry_index,
            name,
            full_path,
            doc_path,
            doc,
            layout,
            record,
            existing_roughs,
        );
        if summary.status == ScanEntryStatus::Matched
            && let Some(t) = summary.target_block_index
        {
            *target_counts.entry(t).or_default() += 1;
        }
        summaries.push(summary);
        held_entries.push(held);
        on_progress(done + 1, total);
    }

    for (summary, held) in summaries.iter_mut().zip(&mut held_entries) {
        if summary.status == ScanEntryStatus::Matched
            && let Some(t) = summary.target_block_index
            && target_counts.get(&t).copied().unwrap_or(0) > 1
        {
            summary.status = ScanEntryStatus::Conflict;
            summary.reason = Some("duplicate_target_block".into());
            held.status = ScanEntryStatus::Conflict;
        }
    }

    let plan = RefreshScanPlan {
        scan_id: scan_id.clone(),
        doc_id: doc_id.to_string(),
        folder: folder.to_string_lossy().into_owned(),
        truncated,
        entries: summaries,
    };
    let held = HeldScan {
        scan_id,
        open_gen,
        doc_id: doc_id.to_string(),
        folder: folder.to_path_buf(),
        entries: held_entries,
    };
    Ok((plan, held))
}

fn rejected_pair(
    entry_index: usize,
    file_name: String,
    full_path: PathBuf,
    status: ScanEntryStatus,
    reason: String,
) -> (ScanEntrySummary, HeldScanEntry) {
    (
        ScanEntrySummary {
            entry_index: entry_index as u32,
            file_name: file_name.clone(),
            status,
            target_block_index: None,
            width: 0,
            height: 0,
            orientation: 1,
            oriented_landscape: false,
            reason: Some(reason),
        },
        HeldScanEntry {
            file_name,
            full_path,
            source_size: 0,
            source_mtime_ms: 0,
            source_blake3: String::new(),
            width: 0,
            height: 0,
            orientation: 1,
            status,
            target_block_index: None,
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn scan_one_candidate(
    entry_index: usize,
    name: String,
    full_path: PathBuf,
    doc_path: &str,
    doc: &StoryboardDoc,
    layout: &SpreadLayout,
    record: Option<&RoughRecord>,
    existing_roughs: &HashSet<String>,
) -> (ScanEntrySummary, HeldScanEntry) {
    let opened = match open_regular_no_follow(&full_path, MAX_INPUT) {
        Ok(o) => o,
        Err(e) => {
            return rejected_pair(
                entry_index,
                name,
                full_path,
                ScanEntryStatus::Rejected,
                e.to_string(),
            );
        }
    };
    let (mut file, size, mtime_ms) = match opened {
        OpenRegularOutcome::NotDownloaded => {
            return rejected_pair(
                entry_index,
                name,
                full_path,
                ScanEntryStatus::NotDownloaded,
                "not_downloaded".into(),
            );
        }
        OpenRegularOutcome::TooBig => {
            return rejected_pair(
                entry_index,
                name,
                full_path,
                ScanEntryStatus::Rejected,
                "too_big".into(),
            );
        }
        OpenRegularOutcome::NotRegular => {
            return rejected_pair(
                entry_index,
                name,
                full_path,
                ScanEntryStatus::Rejected,
                "not_regular".into(),
            );
        }
        OpenRegularOutcome::File {
            file,
            size,
            mtime_ms,
        } => (file, size, mtime_ms),
    };

    if has_kalem_export_png_marker(&mut file) {
        return rejected_pair(
            entry_index,
            name,
            full_path,
            ScanEntryStatus::Rejected,
            "kalem_export".into(),
        );
    }

    if let Some(rec) = record
        && existing_roughs.contains(&rec.asset_path)
        && let Some(anchored) = block_index_for_asset(doc_path, doc, &rec.asset_path)
        && rec.source_size == size
        && rec.source_mtime_ms == mtime_ms
    {
        return unchanged_pair(
            entry_index,
            name,
            full_path,
            size,
            mtime_ms,
            rec,
            anchored,
            &doc.blocks,
        );
    }

    let Ok(source_blake3) = file.stream_blake3() else {
        return rejected_pair(
            entry_index,
            name,
            full_path,
            ScanEntryStatus::Rejected,
            "too_big".into(),
        );
    };

    if let Some(rec) = record
        && existing_roughs.contains(&rec.asset_path)
        && let Some(anchored) = block_index_for_asset(doc_path, doc, &rec.asset_path)
        && rec.source_size == size
        && rec.source_blake3 == source_blake3
    {
        return unchanged_pair(
            entry_index,
            name,
            full_path,
            size,
            mtime_ms,
            rec,
            anchored,
            &doc.blocks,
        );
    }

    let (width, height, orientation) = probe_oriented_dims(&mut file).unwrap_or((0, 0, 1));
    let (status, target_block_index, reason) = match_target(&name, doc_path, doc, layout, record);
    (
        ScanEntrySummary {
            entry_index: entry_index as u32,
            file_name: name.clone(),
            status,
            target_block_index: target_block_index.map(|i| i as u32),
            width,
            height,
            orientation,
            oriented_landscape: is_landscape_on_page(
                width,
                height,
                &doc.blocks,
                target_block_index,
            ),
            reason,
        },
        HeldScanEntry {
            file_name: name,
            full_path,
            source_size: size,
            source_mtime_ms: mtime_ms,
            source_blake3,
            width,
            height,
            orientation,
            status,
            target_block_index,
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn unchanged_pair(
    entry_index: usize,
    name: String,
    full_path: PathBuf,
    size: u64,
    mtime_ms: u64,
    rec: &RoughRecord,
    anchored: usize,
    blocks: &[PageBlock],
) -> (ScanEntrySummary, HeldScanEntry) {
    (
        ScanEntrySummary {
            entry_index: entry_index as u32,
            file_name: name.clone(),
            status: ScanEntryStatus::Unchanged,
            target_block_index: Some(anchored as u32),
            width: rec.width,
            height: rec.height,
            orientation: rec.orientation,
            oriented_landscape: is_landscape_on_page(rec.width, rec.height, blocks, Some(anchored)),
            reason: None,
        },
        HeldScanEntry {
            file_name: name,
            full_path,
            source_size: size,
            source_mtime_ms: mtime_ms,
            source_blake3: rec.source_blake3.clone(),
            width: rec.width,
            height: rec.height,
            orientation: rec.orientation,
            status: ScanEntryStatus::Unchanged,
            target_block_index: Some(anchored),
        },
    )
}

fn is_landscape_on_page(
    width: u32,
    height: u32,
    blocks: &[PageBlock],
    target: Option<usize>,
) -> bool {
    if width == 0 || height == 0 {
        return false;
    }
    let Some(block) = target.and_then(|idx| blocks.get(idx)) else {
        return false;
    };
    block.kind == BlockKind::Page && f64::from(width) / f64::from(height) > 1.15
}
