use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use git2::Oid;
use unicode_normalization::UnicodeNormalization;

use super::super::assets::doc_assets;
use super::super::conflicts::safe_path;
use super::super::format::{CONFLICTS_DIR, RECOVERY_DIR};
use super::super::history::{NO_VERSION, Slot, git_err};
use super::super::trash::{Held, KEPT_DIR, Keep, keep_as};
use super::super::{Disk, Inner, Project, Shared};
use crate::core::assets::ASSETS_DIR;
use crate::core::fs::TMP_SUFFIX;
use crate::core::git::Store;
use crate::core::model::{
    CheckpointReason, DocChange, PruneRoughsResult, UnusedRoughInfo, VersionKind,
};
use crate::core::research::RESEARCH_DIR;
use crate::core::storyboard::local_store::RoughRecord;
use crate::core::storyboard::roughs::{ROUGHS_DIR, is_valid_rough_rel_path};
use crate::core::{Error, Result, log};

pub const DEFAULT_PRUNE_MIN_AGE_SECS: u64 = 24 * 60 * 60;
const ATTACH_PIN_TTL: Duration = Duration::from_secs(5 * 60);
const REFRESH_TOKEN_TTL: Duration = Duration::from_secs(30 * 60);
const REF_SCAN_MAX_BYTES: u64 = 8 * 1024 * 1024;

#[cfg(test)]
thread_local! {
    static AFTER_PRUNE_CHECKPOINT: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn set_after_prune_checkpoint_hook(f: impl FnOnce() + 'static) {
    AFTER_PRUNE_CHECKPOINT.with(|cell| *cell.borrow_mut() = Some(Box::new(f)));
}

#[derive(Debug, Clone)]
pub struct PendingRefreshToken {
    pub open_gen: u64,
    pub doc_id: String,
    pub folder: PathBuf,
    pub records: BTreeMap<String, RoughRecord>,
    pub pinned_assets: HashSet<String>,
    pub created_at: Instant,
}

#[derive(Debug, Default)]
pub struct PendingRoughTokens {
    attach_pins: HashMap<String, Instant>,
    refresh_tokens: HashMap<String, PendingRefreshToken>,
}

impl PendingRoughTokens {
    fn purge_expired(&mut self, now: Instant) {
        self.attach_pins
            .retain(|_, ts| now.saturating_duration_since(*ts) <= ATTACH_PIN_TTL);
        self.refresh_tokens
            .retain(|_, tok| now.saturating_duration_since(tok.created_at) <= REFRESH_TOKEN_TTL);
    }

    pub fn pin_attach(&mut self, asset_path: String) {
        let now = Instant::now();
        self.purge_expired(now);
        self.attach_pins.insert(asset_path, now);
    }

    pub fn register_refresh(&mut self, token: String, entry: PendingRefreshToken) {
        let now = Instant::now();
        self.purge_expired(now);
        self.refresh_tokens.retain(|_, v| v.doc_id != entry.doc_id);
        self.refresh_tokens.insert(token, entry);
    }

    pub fn take_refresh(&mut self, token: &str, open_gen: u64) -> Option<PendingRefreshToken> {
        let now = Instant::now();
        self.purge_expired(now);
        let matches = self
            .refresh_tokens
            .get(token)
            .is_some_and(|e| e.open_gen == open_gen);
        if matches {
            self.refresh_tokens.remove(token)
        } else {
            None
        }
    }

    pub fn protected_paths(&mut self) -> HashSet<String> {
        let now = Instant::now();
        self.purge_expired(now);
        let mut out: HashSet<String> = self.attach_pins.keys().cloned().collect();
        for tok in self.refresh_tokens.values() {
            out.extend(tok.pinned_assets.iter().cloned());
        }
        out
    }

    pub fn clear_all(&mut self) {
        self.attach_pins.clear();
        self.refresh_tokens.clear();
    }
}

pub(super) fn ensure_roughs_dir_not_link(disk: &Disk) -> Result<()> {
    if disk.is_link(ASSETS_DIR)?
        || crate::core::storyboard::safe_io::is_unsafe_link_or_junction(&disk.root.join(ASSETS_DIR))
            .unwrap_or(true)
    {
        return Err(Error::Invalid(format!("{ASSETS_DIR} cannot be a symlink")));
    }
    if disk.is_link(ROUGHS_DIR)?
        || crate::core::storyboard::safe_io::is_unsafe_link_or_junction(&disk.root.join(ROUGHS_DIR))
            .unwrap_or(true)
    {
        return Err(Error::Invalid(format!("{ROUGHS_DIR} cannot be a symlink")));
    }
    if let Ok(root_c) = std::fs::canonicalize(&disk.root) {
        for sub in [ASSETS_DIR, ROUGHS_DIR] {
            let candidate = disk.root.join(sub);
            if let Ok(sub_c) = std::fs::canonicalize(&candidate)
                && !sub_c.starts_with(&root_c)
            {
                return Err(Error::Invalid(format!(
                    "{sub} resolves outside the project folder"
                )));
            }
        }
    }
    Ok(())
}

pub(super) fn ensure_rough_leaf_not_link(disk: &Disk, rel: &str) -> Result<()> {
    if !is_valid_rough_rel_path(rel) {
        return Err(Error::Invalid(format!("invalid rough path: {rel}")));
    }
    if disk.is_link(rel)?
        || crate::core::storyboard::safe_io::is_unsafe_link_or_junction(&disk.root.join(rel))
            .unwrap_or(true)
    {
        return Err(Error::Invalid(format!(
            "rough file cannot be a symlink: {rel}"
        )));
    }
    Ok(())
}

fn scan_markdown_dir_refs(disk: &Disk, root_dir: &str, out: &mut HashSet<String>) {
    if !matches!(disk.is_link(root_dir), Ok(false)) {
        return;
    }
    if !matches!(disk.stat(root_dir), Ok(Some(e)) if e.is_dir) {
        return;
    }
    let mut dirs = vec![root_dir.to_string()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = disk.list(&dir) else {
            continue;
        };
        for e in entries {
            let rel = format!("{dir}/{}", e.name);
            if !matches!(disk.is_link(&rel), Ok(false)) {
                continue;
            }
            if e.is_dir {
                dirs.push(rel);
                continue;
            }
            if !e.name.to_ascii_lowercase().ends_with(".md") || e.size > REF_SCAN_MAX_BYTES {
                continue;
            }
            if let Ok(bytes) = disk.read(&rel)
                && let Ok(text) = std::str::from_utf8(&bytes)
            {
                for a in doc_assets(&rel, text) {
                    if a.starts_with("_assets/roughs/") {
                        out.insert(a);
                    }
                }
            }
        }
    }
}

pub(super) fn all_rough_refs(g: &Inner) -> HashSet<String> {
    let mut out: HashSet<String> = g
        .asset_refs()
        .into_iter()
        .filter(|(k, count)| *count > 0 && k.starts_with("_assets/roughs/"))
        .map(|(k, _)| k)
        .collect();
    scan_markdown_dir_refs(&g.disk, RESEARCH_DIR, &mut out);
    scan_markdown_dir_refs(&g.disk, CONFLICTS_DIR, &mut out);
    scan_markdown_dir_refs(&g.disk, RECOVERY_DIR, &mut out);
    out
}

fn rough_ref_key(rel: &str) -> String {
    if cfg!(any(target_os = "windows", target_os = "macos")) {
        rel.nfc().collect::<String>().to_lowercase()
    } else {
        rel.to_string()
    }
}

fn age_secs_of(modified: Option<SystemTime>, now: SystemTime) -> u64 {
    modified
        .and_then(|t| now.duration_since(t).ok())
        .map_or(0, |d| d.as_secs())
}

impl Shared {
    pub fn storyboard_unused_roughs(
        &self,
        exclude: &[String],
        min_age_secs: u64,
    ) -> Result<Vec<UnusedRoughInfo>> {
        let g = self.inner();
        ensure_roughs_dir_not_link(&g.disk)?;
        if !g.disk.stat(ROUGHS_DIR)?.is_some_and(|e| e.is_dir) {
            return Ok(Vec::new());
        }
        let pending = self
            .token_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .protected_paths();
        let protected: HashSet<String> = all_rough_refs(&g)
            .into_iter()
            .chain(exclude.iter().cloned())
            .chain(pending)
            .map(|p| rough_ref_key(&p))
            .collect();

        let now = SystemTime::now();
        let mut out = Vec::new();
        for e in g.disk.list(ROUGHS_DIR)? {
            if e.is_dir || e.name.ends_with(TMP_SUFFIX) {
                continue;
            }
            let rel = format!("{ROUGHS_DIR}/{}", e.name);
            if !is_valid_rough_rel_path(&rel) || g.disk.is_link(&rel)? {
                continue;
            }
            if protected.contains(&rough_ref_key(&rel)) {
                continue;
            }
            let age_secs = age_secs_of(e.modified, now);
            out.push(UnusedRoughInfo {
                path: rel,
                bytes: u32::try_from(e.size).unwrap_or(u32::MAX),
                age_secs,
                eligible: age_secs >= min_age_secs,
            });
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    pub fn storyboard_prune_unused_roughs(
        &self,
        paths: &[String],
        exclude: &[String],
        min_age_secs: u64,
    ) -> Result<PruneRoughsResult> {
        let mut unique_paths = Vec::new();
        let mut seen = HashSet::new();
        for p in paths {
            if seen.insert(p.clone()) {
                unique_paths.push(p.clone());
            }
        }
        if unique_paths.is_empty() {
            let history_on = matches!(&*self.store(), Slot::On(_));
            return Ok(PruneRoughsResult {
                deleted: Vec::new(),
                kept: Vec::new(),
                skipped: Vec::new(),
                history_on,
                checkpoint: None,
            });
        }

        let mut slot = self.store();
        let checkpoint = match &*slot {
            Slot::Off(_) => None,
            Slot::On(_) => {
                self.inner().flush_past_rows();
                self.commit_locked(
                    &mut slot,
                    VersionKind::Checkpoint,
                    Some(CheckpointReason::BeforeDelete),
                    None,
                    true,
                )?
            }
        };
        let history_on = matches!(&*slot, Slot::On(_));
        let held_oids: Option<HashMap<String, Oid>> = match &*slot {
            Slot::On(store) => match store.head() {
                Some(head) => {
                    let tree = store.tree_of(head).map_err(git_err)?;
                    let files = store.files_at(tree).map_err(git_err)?;
                    Some(
                        files
                            .into_iter()
                            .filter(|(p, _)| p.starts_with("_assets/roughs/"))
                            .collect(),
                    )
                }
                None => None,
            },
            Slot::Off(_) => None,
        };
        let keep_dir = format!("{KEPT_DIR}/{}", self.now().format("%Y-%m-%d %H.%M.%S"));
        let keep_policy = match &held_oids {
            Some(oids) => Keep::new(
                Held::These(oids.keys().cloned().collect()),
                keep_dir.clone(),
            ),
            None => Keep::new(Held::Nothing, keep_dir.clone()),
        };

        #[cfg(test)]
        if let Some(hook) = AFTER_PRUNE_CHECKPOINT.with(|cell| cell.borrow_mut().take()) {
            hook();
        }

        let mut g = self.inner();
        g.rescan();
        ensure_roughs_dir_not_link(&g.disk)?;
        let pending = self
            .token_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .protected_paths();
        let protected: HashSet<String> = all_rough_refs(&g)
            .into_iter()
            .chain(exclude.iter().cloned())
            .chain(pending)
            .map(|p| rough_ref_key(&p))
            .collect();
        let live_names: HashSet<String> = if g.disk.stat(ROUGHS_DIR)?.is_some_and(|e| e.is_dir) {
            g.disk
                .list(ROUGHS_DIR)?
                .into_iter()
                .filter(|e| !e.is_dir && !e.name.ends_with(TMP_SUFFIX))
                .map(|e| e.name)
                .collect()
        } else {
            HashSet::new()
        };

        let now = SystemTime::now();
        let mut deleted = Vec::new();
        let mut kept = Vec::new();
        let mut skipped = Vec::new();

        for rel in unique_paths {
            if !is_valid_rough_rel_path(&rel) {
                skipped.push(rel);
                continue;
            }
            if ensure_rough_leaf_not_link(&g.disk, &rel).is_err() {
                skipped.push(rel);
                continue;
            }
            let leaf = rel.strip_prefix("_assets/roughs/").unwrap_or("");
            if !live_names.contains(leaf) || protected.contains(&rough_ref_key(&rel)) {
                skipped.push(rel);
                continue;
            }
            let Some(entry) = g.disk.stat(&rel)? else {
                skipped.push(rel);
                continue;
            };
            if !entry.is_file || age_secs_of(entry.modified, now) < min_age_secs {
                skipped.push(rel);
                continue;
            }
            let verified_in_history = if keep_policy.holds(&rel)
                && let Some(expected_oid) = held_oids.as_ref().and_then(|m| m.get(&rel))
                && let Ok(bytes) = g.disk.read(&rel)
            {
                Oid::hash_object(git2::ObjectType::Blob, &bytes).ok() == Some(*expected_oid)
            } else {
                false
            };

            if verified_in_history {
                g.disk.remove_file(&rel)?;
                deleted.push(rel);
            } else {
                let to = keep_as(&mut g.disk, &rel, &keep_dir, &rel)?;
                kept.push(to);
            }
        }

        Ok(PruneRoughsResult {
            deleted,
            kept,
            skipped,
            history_on,
            checkpoint,
        })
    }

    pub(in super::super) fn restore_scene_with_roughs(
        &self,
        store: &mut Store,
        v: Oid,
        doc_id: &str,
    ) -> Result<Vec<DocChange>> {
        let body = Self::body_at(store, v, doc_id)?
            .ok_or_else(|| Error::NotFound(format!("this scene in {NO_VERSION}")))?;
        let changed: Vec<DocChange> = self
            .inner()
            .write_body(doc_id, &body)?
            .into_iter()
            .collect();
        let text = String::from_utf8_lossy(&body);
        if let Err(e) = self.restore_missing_roughs(store, v, doc_id, &text) {
            log(&format!(
                "scene restore rough recovery skipped for {doc_id}: {e}"
            ));
        }
        Ok(changed)
    }

    fn restore_missing_roughs(
        &self,
        store: &Store,
        v: Oid,
        doc_id: &str,
        body: &str,
    ) -> Result<()> {
        let doc_path = self.inner().store.get(doc_id)?.path.clone();
        let needed: BTreeSet<String> = doc_assets(&doc_path, body)
            .into_iter()
            .filter(|p| is_valid_rough_rel_path(p))
            .collect();
        if needed.is_empty() {
            return Ok(());
        }
        let target_tree = store.tree_of(v).map_err(git_err)?;
        let blobs: Vec<(String, Oid)> = store
            .files_at(target_tree)
            .map_err(git_err)?
            .into_iter()
            .filter(|(p, _)| needed.contains(p))
            .collect();
        if blobs.is_empty() {
            return Ok(());
        }

        let mut g = self.inner();
        ensure_roughs_dir_not_link(&g.disk)?;
        for (path, oid) in blobs {
            if !safe_path(&g.disk, &path)? || ensure_rough_leaf_not_link(&g.disk, &path).is_err() {
                log(&format!("{path} not restored: path runs through a link"));
                continue;
            }
            if g.disk.stat(&path)?.is_some() {
                continue;
            }
            let bytes = store.blob(oid).map_err(git_err)?;
            if g.disk.stat(ASSETS_DIR)?.is_none() {
                g.disk.mkdir(ASSETS_DIR)?;
            }
            if g.disk.stat(ROUGHS_DIR)?.is_none() {
                g.disk.mkdir(ROUGHS_DIR)?;
            }
            g.disk.write(&path, &bytes)?;
        }
        Ok(())
    }
}

impl Project {
    pub fn storyboard_unused_roughs(
        &self,
        exclude: &[String],
        min_age_secs: u64,
    ) -> Result<Vec<UnusedRoughInfo>> {
        self.shared.storyboard_unused_roughs(exclude, min_age_secs)
    }

    pub fn storyboard_prune_unused_roughs(
        &self,
        paths: &[String],
        exclude: &[String],
        min_age_secs: u64,
    ) -> Result<PruneRoughsResult> {
        self.shared
            .storyboard_prune_unused_roughs(paths, exclude, min_age_secs)
    }
}
