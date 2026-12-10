use chrono::{DateTime, FixedOffset, TimeZone};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use super::format::{CONFLICTS_DIR, FOLDER_FILE, RECOVERY_DIR, from_yaml};
use super::{Disk, frontmatter};
use crate::core::conflicts::{
    by_name, file_kind, needs_same_id, onedrive_candidates, ours, stored_name,
};
use crate::core::model::{
    ConflictCause, ConflictFileKind, ConflictInfo, ConflictOwner, ConflictSource,
};
use crate::core::stats::{Clock, iso};
use crate::core::store::DocStore;
use crate::core::{Error, Result, log};

mod resolve;

#[cfg(feature = "sync")]
use resolve::pending;
pub(super) use resolve::safe_path;
use resolve::{JOURNAL_PREFIX, Progress, journal_name, parent_id};

#[derive(Debug, Serialize, Deserialize)]
struct Sidecar {
    path: String,
    source: ConflictSource,
    found_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sync_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner: Option<ConflictOwner>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cause: Option<ConflictCause>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    identity: Option<String>,
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

fn split(rel: &str) -> (&str, &str) {
    rel.rsplit_once('/').unwrap_or(("", rel))
}

fn file_id(disk: &Disk, rel: &str) -> Option<String> {
    if rel.ends_with(".json") {
        let entry = disk.stat(rel).ok()??;
        if entry.is_dir || entry.size > crate::core::storyboard::sketch::MAX_SKETCH_BYTES as u64 {
            return None;
        }
    }
    let bytes = disk.read_opt(rel).ok()??;
    bytes_id(rel, &bytes)
}

pub(crate) fn bytes_id(name: &str, bytes: &[u8]) -> Option<String> {
    if name.ends_with(".md") {
        frontmatter::parse(bytes).ok()?.1.id
    } else if name.ends_with(".json") {
        crate::core::storyboard::sketch::extract_sketch_id_streaming(bytes)
    } else {
        from_yaml::<serde_json::Value>(bytes)
            .ok()?
            .get("id")?
            .as_str()
            .map(str::to_string)
    }
}

pub fn detect(disk: &Disk, rel: &str) -> Option<(ConflictSource, String)> {
    if rel.split('/').any(|part| part.starts_with('.')) {
        return None;
    }
    let (dir, name) = split(rel);
    if let Some((source, original)) = by_name(name) {
        return Some((source, join(dir, &original)));
    }
    if !disk.onedrive || disk.kalem_sync {
        return None;
    }
    for cand in onedrive_candidates(name) {
        let original = join(dir, &cand);
        if file_kind(&original) == ConflictFileKind::Other {
            continue;
        }
        if !disk
            .stat(&original)
            .ok()
            .flatten()
            .is_some_and(|e| !e.is_dir)
        {
            continue;
        }
        if needs_same_id(&cand) {
            let mine = file_id(disk, &original);
            if mine.is_none() || mine != file_id(disk, rel) {
                continue;
            }
        }
        return Some((ConflictSource::Onedrive, original));
    }
    None
}

fn free_copy_path(
    disk: &mut Disk,
    original: &str,
    source: ConflictSource,
    secs: u64,
) -> Result<String> {
    disk.mkdir(CONFLICTS_DIR)?;
    let (_, orig_name) = split(original);
    let (stem, ext) = stored_name(orig_name, source, secs);
    let taken = disk.names(CONFLICTS_DIR)?;
    let name = (1..)
        .map(|n| match n {
            1 => format!("{stem}{ext}"),
            n => format!("{stem}-{n}{ext}"),
        })
        .find(|n| {
            let lower = |s: &str| s.to_lowercase();
            !taken.iter().any(|t| {
                lower(t) == lower(n)
                    || lower(t) == lower(&format!("{n}.json"))
                    || *t == journal_name(n)
            })
        })
        .expect("an unbounded range always finds a free name");
    Ok(format!("{CONFLICTS_DIR}/{name}"))
}

#[cfg(all(test, feature = "sync"))]
pub(crate) fn put_copy_for_tests(
    disk: &mut Disk,
    original: &str,
    bytes: &[u8],
    secs: u64,
    owner: ConflictOwner,
    cause: ConflictCause,
) -> Result<(String, bool)> {
    put_copy(disk, original, bytes, secs, owner, cause)
}

#[cfg(feature = "sync")]
pub(super) fn put_copy(
    disk: &mut Disk,
    original: &str,
    bytes: &[u8],
    secs: u64,
    owner: ConflictOwner,
    cause: ConflictCause,
) -> Result<(String, bool)> {
    let source = ConflictSource::KalemSync;
    let want: String = original.nfc().collect();
    let hash = kalem_sync_engine::model::B3::of(bytes).to_b64url();
    if disk.stat(CONFLICTS_DIR)?.is_some() {
        for name in disk.names(CONFLICTS_DIR)? {
            let Some(copy) = name.strip_suffix(".json") else {
                continue;
            };
            let Ok(raw) = disk.read(&format!("{CONFLICTS_DIR}/{name}")) else {
                continue;
            };
            let Ok(sidecar) = serde_json::from_slice::<Sidecar>(&raw) else {
                continue;
            };
            if sidecar.source != source || sidecar.path != want {
                continue;
            }
            let copy = format!("{CONFLICTS_DIR}/{copy}");
            let exists = match disk.stat(&copy) {
                Ok(entry) => entry.is_some(),
                Err(_) => continue,
            };
            let same_hash = sidecar.sync_hash.as_ref() == Some(&hash);
            if !exists {
                if same_hash {
                    disk.write_sync_payload(&copy, bytes)?;
                    sync_copy_dirs(disk)?;
                    return Ok((copy, true));
                }
                if pending(disk, split(&copy).1)?.is_none() {
                    let _ = disk.remove_file(&format!("{CONFLICTS_DIR}/{name}"));
                }
            } else if (same_hash || sidecar.sync_hash.is_none())
                && disk.read_opt(&copy).ok().flatten().as_deref() == Some(bytes)
            {
                sync_copy_dirs(disk)?;
                return Ok((copy, false));
            }
        }
    }
    let to = free_copy_path(disk, original, source, secs)?;
    let id = match file_kind(original) {
        ConflictFileKind::Doc | ConflictFileKind::Folder => {
            file_id(disk, original).or_else(|| bytes_id(original, bytes))
        }
        _ => None,
    };
    let found = FixedOffset::east_opt(0)
        .and_then(|off| {
            off.timestamp_opt(secs.min(i64::MAX as u64) as i64, 0)
                .single()
        })
        .unwrap_or_default();
    let sidecar = Sidecar {
        path: want,
        source,
        found_at: iso(found),
        id,
        sync_hash: Some(hash),
        owner: Some(owner),
        cause: Some(cause),
        parent_id: parent_id(disk, original, file_kind(original)),
        identity: Some(format!("{:032x}", rand::random::<u128>())),
    };
    let json = serde_json::to_string_pretty(&sidecar).expect("plain data");
    disk.write(&format!("{to}.json"), json.as_bytes())?;
    disk.write_sync_payload(&to, bytes)?;
    sync_copy_dirs(disk)?;
    log(&format!(
        "sync conflict copy of {} kept as {}",
        crate::core::shown::path(original),
        crate::core::shown::path(&to)
    ));
    Ok((to, true))
}

#[cfg(feature = "sync")]
fn sync_copy_dirs(disk: &Disk) -> Result<()> {
    let dir = disk.checked_abs(CONFLICTS_DIR)?;
    for path in [dir.as_path(), disk.checked_abs(".kalem")?.as_path()] {
        disk.fs
            .sync_dir(path)
            .map_err(|error| super::io_err(path, error))?;
    }
    Ok(())
}

fn move_aside(
    disk: &mut Disk,
    rel: &str,
    source: ConflictSource,
    original: &str,
    now: DateTime<FixedOffset>,
) -> Result<String> {
    let to = free_copy_path(disk, original, source, now.timestamp().max(0) as u64)?;
    let id = match file_kind(original) {
        ConflictFileKind::Doc | ConflictFileKind::Folder => {
            file_id(disk, original).or_else(|| file_id(disk, rel))
        }
        _ => None,
    };
    let sidecar = Sidecar {
        path: original.nfc().collect(),
        source,
        found_at: iso(now),
        id,
        sync_hash: None,
        owner: None,
        cause: Some(ConflictCause::Clash),
        parent_id: parent_id(disk, original, file_kind(original)),
        identity: Some(format!("{:032x}", rand::random::<u128>())),
    };
    let json = serde_json::to_string_pretty(&sidecar).expect("plain data");
    disk.write(&format!("{to}.json"), json.as_bytes())?;
    disk.rename(rel, &to)?;
    log(&format!(
        "sync conflict copy {} moved to {}",
        disk.shown(rel),
        disk.shown(&to)
    ));
    Ok(to)
}

pub fn sweep_paths(
    disk: &mut Disk,
    rels: &[String],
    now: DateTime<FixedOffset>,
) -> Vec<(String, String)> {
    let mut moved = Vec::new();
    for rel in rels {
        if !disk.stat(rel).ok().flatten().is_some_and(|e| !e.is_dir) {
            continue;
        }
        if let Some((source, original)) = detect(disk, rel) {
            match move_aside(disk, rel, source, &original, now) {
                Ok(copy) => moved.push((rel.clone(), copy)),
                Err(e) => log(&format!(
                    "conflict copy {} not moved: {}",
                    disk.shown(rel),
                    disk.shown_err(&e)
                )),
            }
        }
    }
    moved
}

pub fn sweep_all(disk: &mut Disk, now: DateTime<FixedOffset>) -> Vec<String> {
    fn files(disk: &Disk, dir: &str, out: &mut Vec<String>) {
        let Ok(entries) = disk.list(dir) else { return };
        for e in entries {
            if e.name.starts_with('.') {
                continue;
            }
            let rel = join(dir, &e.name);
            if e.is_dir {
                files(disk, &rel, out);
            } else {
                out.push(rel);
            }
        }
    }
    let mut all = Vec::new();
    files(disk, "", &mut all);
    sweep_paths(disk, &all, now)
        .into_iter()
        .map(|(_, copy)| copy)
        .collect()
}

fn followed(store: &DocStore, s: &Sidecar) -> String {
    let Some(id) = &s.id else {
        return s.path.clone();
    };
    let folder = match file_kind(&s.path) {
        ConflictFileKind::Folder => true,
        ConflictFileKind::Doc => false,
        _ => return s.path.clone(),
    };
    if let Some(n) = store.nodes.get(id) {
        if folder != (n.kind() == crate::core::model::NodeKind::Folder) {
            return String::new();
        }
        return if folder {
            join(&n.path, FOLDER_FILE)
        } else {
            n.path.clone()
        };
    }
    let at_old = if folder {
        store.id_by_path(split(&s.path).0)
    } else {
        store.id_by_path(&s.path)
    };
    match at_old {
        Some(other) if other != id => String::new(),
        _ => s.path.clone(),
    }
}

const NOTICE_PREFIX: &str = ".notice-";

fn notice_name(id: &str) -> String {
    format!("{NOTICE_PREFIX}{}", crate::core::store::hash(id.as_bytes()))
}

pub fn list(disk: &Disk, store: &DocStore, clock: &Clock) -> Result<Vec<ConflictInfo>> {
    if disk.stat(CONFLICTS_DIR)?.is_none() {
        return Ok(Vec::new());
    }
    let entries = disk.list(CONFLICTS_DIR)?;
    let names: std::collections::HashSet<&str> = entries
        .iter()
        .filter(|e| !e.is_dir)
        .map(|e| e.name.as_str())
        .collect();
    let offset = *clock().offset();
    let mut out: Vec<(DateTime<FixedOffset>, ConflictInfo)> = Vec::new();
    for name in &names {
        if name.starts_with(NOTICE_PREFIX) {
            continue;
        }
        if name.starts_with(JOURNAL_PREFIX) && name.ends_with(".json") {
            let raw = disk.read(&join(CONFLICTS_DIR, name))?;
            let mut progress: Progress = serde_json::from_slice(&raw)
                .map_err(|_| Error::Invalid("the saved resolution does not read".into()))?;
            let found = DateTime::parse_from_rfc3339(&progress.info.found_at)
                .map_err(|_| Error::Invalid("the saved resolution date does not read".into()))?;
            if !names.contains(progress.info.id.as_str()) {
                progress.info.notice_unread = None;
            } else if let Ok(Some(record)) =
                disk.read_opt(&join(CONFLICTS_DIR, &format!("{}.json", progress.info.id)))
            {
                progress.info.notice_unread =
                    notice_unread(disk, &names, &progress.info.id, &record);
            }
            out.push((found, progress.info));
            continue;
        }
        if names.contains(journal_name(name).as_str()) {
            continue;
        }
        if name
            .strip_suffix(".json")
            .is_some_and(|copy| names.contains(copy))
        {
            continue;
        }
        let sidecar = format!("{name}.json");
        let (path, kind, source, found, owner, cause, stored_id, notice_unread) =
            if names.contains(sidecar.as_str()) {
                let raw = disk.read(&format!("{CONFLICTS_DIR}/{sidecar}"))?;
                let Ok(s) = serde_json::from_slice::<Sidecar>(&raw) else {
                    log(&format!("{CONFLICTS_DIR}/{sidecar} unreadable"));
                    continue;
                };
                let Ok(found) = DateTime::parse_from_rfc3339(&s.found_at) else {
                    continue;
                };
                (
                    followed(store, &s),
                    file_kind(&s.path),
                    s.source,
                    found,
                    s.owner,
                    s.cause,
                    s.id,
                    notice_unread(disk, &names, name, &raw),
                )
            } else if let Some((doc, secs)) = ours(name) {
                let path = store
                    .nodes
                    .get(&doc)
                    .map(|n| n.path.clone())
                    .unwrap_or_default();
                let found = offset
                    .timestamp_opt(secs.min(i64::MAX as u64) as i64, 0)
                    .single()
                    .unwrap_or_default();
                (
                    path,
                    ConflictFileKind::Doc,
                    ConflictSource::Kalem,
                    found,
                    Some(ConflictOwner::Other),
                    Some(ConflictCause::Clash),
                    Some(doc),
                    None,
                )
            } else {
                continue;
            };
        let node_id = match kind {
            ConflictFileKind::Doc => {
                stored_id.or_else(|| store.id_by_path(&path).map(str::to_string))
            }
            ConflictFileKind::Folder => {
                stored_id.or_else(|| store.id_by_path(split(&path).0).map(str::to_string))
            }
            _ => None,
        };
        let fallback = match split(&path).1 {
            "" => match ours(name) {
                Some((id, _)) => name
                    .split(&format!(".{id}."))
                    .next()
                    .unwrap_or(name)
                    .to_string(),
                None => name.to_string(),
            },
            file => file.to_string(),
        };
        let title = node_id
            .as_ref()
            .and_then(|id| store.nodes.get(id))
            .map(|n| n.title())
            .unwrap_or(fallback);
        out.push((
            found,
            ConflictInfo {
                id: name.to_string(),
                path: path.nfc().collect(),
                doc_id: node_id,
                title,
                kind,
                source,
                found_at: iso(found),
                owner,
                cause,
                notice_unread,
            },
        ));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
    Ok(out.into_iter().map(|(_, i)| i).collect())
}

fn notice_unread(
    disk: &Disk,
    names: &std::collections::HashSet<&str>,
    id: &str,
    record: &[u8],
) -> Option<bool> {
    let name = notice_name(id);
    let path = join(CONFLICTS_DIR, &name);
    let read = names.contains(name.as_str())
        && disk.is_link(&path).is_ok_and(|linked| !linked)
        && disk
            .read(&path)
            .is_ok_and(|receipt| receipt == crate::core::store::hash(record).as_bytes());
    (!read).then_some(true)
}

pub(super) fn is_onedrive_copy(disk: &Disk, dir: &str, name: &str) -> bool {
    !onedrive_candidates(name).is_empty()
        && matches!(
            detect(disk, &join(dir, name)),
            Some((ConflictSource::Onedrive, _))
        )
}

pub(crate) fn keep_recovery(disk: &mut Disk, id: &str, bytes: &[u8]) -> Result<String> {
    if !safe_path(disk, RECOVERY_DIR)? {
        return Err(Error::Invalid("the copy has no safe place to write".into()));
    }
    disk.mkdir(RECOVERY_DIR)?;
    let (stem, ext) = match id.rfind('.') {
        Some(i) if i > 0 => id.split_at(i),
        _ => (id, ""),
    };
    let (path, existing) = (1..)
        .find_map(|n| {
            let name = if n == 1 {
                id.to_string()
            } else {
                format!("{stem}-{n}{ext}")
            };
            let path = join(RECOVERY_DIR, &name);
            let found = safe_path(disk, &path).and_then(|safe| {
                if safe {
                    disk.read_opt(&path)
                } else {
                    Ok(Some(Vec::new()))
                }
            });
            match found {
                Ok(Some(found)) if found != bytes || disk.is_link(&path).unwrap_or(true) => None,
                other => Some((path, other)),
            }
        })
        .expect("a free recovery name");
    if existing?.is_none() {
        disk.write(&path, bytes)?;
    }
    resolve::sync_directory(disk, RECOVERY_DIR)?;
    resolve::sync_directory(disk, ".kalem")?;
    Ok(path)
}
