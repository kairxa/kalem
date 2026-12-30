use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use git2::Oid;
use unicode_normalization::UnicodeNormalization;

use super::super::assets::doc_rough_assets;
use super::super::conflicts::safe_path;
use super::super::format::{CONFLICTS_DIR, RECOVERY_DIR};
use super::super::history::{NO_VERSION, Slot, git_err};
use super::super::trash::{Held, KEPT_DIR, Keep, keep_as};
use super::super::{Disk, Inner, Project, Shared};
use crate::assets::{self, ASSETS_DIR};
use crate::fs::TMP_SUFFIX;
use crate::git::Store;
use crate::model::{
    CheckpointReason, DocChange, PruneRoughsResult, SketchSavedEvent, UnusedRoughInfo, VersionKind,
};
use crate::research::RESEARCH_DIR;
use crate::storyboard::local_store::RoughRecord;
use crate::storyboard::roughs::{
    ROUGHS_DIR, is_valid_rough_asset_rel_path, is_valid_rough_rel_path, is_valid_sketch_rel_path,
};
use crate::storyboard::sketch::{
    MAX_SKETCH_BYTES, clone_sketch_with_fresh_id, extract_sketch_underlay_streaming, new_sketch_id,
};
use crate::{Error, Result, log};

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
        || crate::storyboard::safe_io::is_unsafe_link_or_junction(&disk.root.join(ASSETS_DIR))
            .unwrap_or(true)
    {
        return Err(Error::Invalid(format!("{ASSETS_DIR} cannot be a symlink")));
    }
    if disk.is_link(ROUGHS_DIR)?
        || crate::storyboard::safe_io::is_unsafe_link_or_junction(&disk.root.join(ROUGHS_DIR))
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
    if !is_valid_rough_asset_rel_path(rel) {
        return Err(Error::Invalid(format!("invalid rough path: {rel}")));
    }
    if disk.is_link(rel)?
        || crate::storyboard::safe_io::is_unsafe_link_or_junction(&disk.root.join(rel))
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
                for a in doc_rough_assets(&rel, text) {
                    out.insert(a);
                }
            }
        }
    }
}

pub(super) fn cached_sketch_underlay(g: &mut Inner, rel: &str) -> Option<String> {
    if !is_valid_sketch_rel_path(rel) || !matches!(g.disk.is_link(rel), Ok(false)) {
        return None;
    }
    let Ok(Some(e)) = g.disk.stat(rel) else {
        return None;
    };
    if !e.is_file || e.size > MAX_SKETCH_BYTES as u64 {
        return None;
    }
    if let Some((size, mtime, underlay)) = g.sketch_underlays.get(rel)
        && *size == e.size
        && *mtime == e.modified
    {
        return underlay.clone();
    }
    let underlay = g
        .disk
        .read_opt(rel)
        .ok()
        .flatten()
        .and_then(|bytes| extract_sketch_underlay_streaming(&bytes));
    g.sketch_underlays
        .insert(rel.to_string(), (e.size, e.modified, underlay.clone()));
    underlay
}

fn scan_json_dir_underlays(disk: &Disk, root_dir: &str, out: &mut HashSet<String>) {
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
            if !matches!(disk.is_link(&rel), Ok(false))
                || crate::storyboard::safe_io::is_unsafe_link_or_junction(&disk.root.join(&rel))
                    .unwrap_or(true)
            {
                continue;
            }
            if e.is_dir {
                dirs.push(rel);
                continue;
            }
            if !e.name.to_ascii_lowercase().ends_with(".json") || e.size > MAX_SKETCH_BYTES as u64 {
                continue;
            }
            if let Ok(bytes) = disk.read(&rel)
                && let Some(leaf) = extract_sketch_underlay_streaming(&bytes)
            {
                out.insert(format!("{ROUGHS_DIR}/{leaf}"));
            }
        }
    }
}

pub(super) fn all_rough_refs(g: &Inner) -> HashSet<String> {
    let mut out: HashSet<String> = g
        .rough_asset_refs()
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(k, _)| k)
        .collect();
    scan_markdown_dir_refs(&g.disk, RESEARCH_DIR, &mut out);
    scan_markdown_dir_refs(&g.disk, CONFLICTS_DIR, &mut out);
    scan_markdown_dir_refs(&g.disk, RECOVERY_DIR, &mut out);
    out
}

fn collect_protected_roughs(
    g: &mut Inner,
    exclude: &[String],
    pending: HashSet<String>,
) -> HashSet<String> {
    let seeds: HashSet<String> = all_rough_refs(g)
        .into_iter()
        .chain(exclude.iter().cloned())
        .chain(pending)
        .collect();
    let mut transitive: HashSet<String> = HashSet::new();
    for rel in &seeds {
        if is_valid_sketch_rel_path(rel)
            && let Some(leaf) = cached_sketch_underlay(g, rel)
        {
            transitive.insert(format!("{ROUGHS_DIR}/{leaf}"));
        }
    }
    scan_json_dir_underlays(&g.disk, CONFLICTS_DIR, &mut transitive);
    scan_json_dir_underlays(&g.disk, RECOVERY_DIR, &mut transitive);
    seeds
        .into_iter()
        .chain(transitive)
        .map(|p| rough_ref_key(&p))
        .collect()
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
        let mut g = self.inner();
        ensure_roughs_dir_not_link(&g.disk)?;
        if !g.disk.stat(ROUGHS_DIR)?.is_some_and(|e| e.is_dir) {
            return Ok(Vec::new());
        }
        let pending = self
            .token_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .protected_paths();
        let protected = collect_protected_roughs(&mut g, exclude, pending);

        let now = SystemTime::now();
        let mut out = Vec::new();
        for e in g.disk.list(ROUGHS_DIR)? {
            if e.is_dir || e.name.ends_with(TMP_SUFFIX) {
                continue;
            }
            let rel = format!("{ROUGHS_DIR}/{}", e.name);
            if !is_valid_rough_asset_rel_path(&rel) || g.disk.is_link(&rel)? {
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
        let protected = collect_protected_roughs(&mut g, exclude, pending);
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
            if !is_valid_rough_asset_rel_path(&rel) {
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
    ) -> Result<(Vec<DocChange>, Vec<SketchSavedEvent>, bool)> {
        let body = Self::body_at(store, v, doc_id)?
            .ok_or_else(|| Error::NotFound(format!("this scene in {NO_VERSION}")))?;
        let text = String::from_utf8_lossy(&body).into_owned();
        let (final_body, rewritten, restored_sketches, any_asset) =
            match self.restore_missing_roughs(store, v, doc_id, &text) {
                Ok(out) => out,
                Err(e) => {
                    log(&format!(
                        "scene restore rough recovery skipped for {doc_id}: {e}"
                    ));
                    (text, false, Vec::new(), false)
                }
            };
        let body_bytes = if rewritten {
            final_body.as_bytes()
        } else {
            &body
        };
        let changed: Vec<DocChange> = self
            .inner()
            .write_body(doc_id, body_bytes)?
            .into_iter()
            .collect();
        Ok((changed, restored_sketches, any_asset))
    }

    fn restore_missing_roughs(
        &self,
        store: &Store,
        v: Oid,
        doc_id: &str,
        body: &str,
    ) -> Result<(String, bool, Vec<SketchSavedEvent>, bool)> {
        let doc_path = self.inner().store.get(doc_id)?.path.clone();
        let needed: BTreeSet<String> = doc_rough_assets(&doc_path, body)
            .into_iter()
            .filter(|p| is_valid_rough_asset_rel_path(p))
            .collect();
        if needed.is_empty() {
            return Ok((body.to_string(), false, Vec::new(), false));
        }
        let target_tree = store.tree_of(v).map_err(git_err)?;
        let target_files: HashMap<String, Oid> = store
            .files_at(target_tree)
            .map_err(git_err)?
            .into_iter()
            .collect();

        let mut g = self.inner();
        ensure_roughs_dir_not_link(&g.disk)?;
        let mut other_refs: HashSet<String> = HashSet::new();
        for n in g.store.nodes.values() {
            if n.id == doc_id {
                continue;
            }
            if let Ok(d) = n.doc() {
                other_refs.extend(doc_rough_assets(&n.path, &d.body));
            }
        }
        if g.has_templates_dir().unwrap_or(false) {
            for t in g.templates().unwrap_or_default() {
                other_refs.extend(doc_rough_assets(&t.info.id, &t.body));
            }
        }

        let mut final_body = body.to_string();
        let mut rewritten = false;
        let mut restored_sketches = Vec::new();
        let mut any_asset = false;
        let mut underlays_to_restore: BTreeSet<String> = BTreeSet::new();

        for path in needed {
            if !safe_path(&g.disk, &path).unwrap_or(false)
                || ensure_rough_leaf_not_link(&g.disk, &path).is_err()
            {
                log(&format!("{path} not restored: path runs through a link"));
                continue;
            }
            let Some(&oid) = target_files.get(&path) else {
                continue;
            };
            if is_valid_sketch_rel_path(&path) {
                let bytes = match store.blob(oid).map_err(git_err) {
                    Ok(b) => b,
                    Err(e) => {
                        log(&format!("{path} not restored: {e}"));
                        continue;
                    }
                };
                if let Some(leaf) = extract_sketch_underlay_streaming(&bytes) {
                    underlays_to_restore.insert(format!("{ROUGHS_DIR}/{leaf}"));
                }
                if let Err(e) = ensure_roughs_dirs(&mut g.disk) {
                    log(&format!("{path} not restored: {e}"));
                    continue;
                }
                let on_disk = match g.disk.read_opt(&path) {
                    Ok(cur) => cur,
                    Err(e) => {
                        log(&format!("{path} not restored: {e}"));
                        continue;
                    }
                };
                match on_disk {
                    None => {
                        if let Err(e) = g.disk.write(&path, &bytes) {
                            log(&format!("{path} not restored: {e}"));
                            continue;
                        }
                        g.sketch_underlays.remove(&path);
                        g.asset_probes.remove(&path);
                        restored_sketches.push(SketchSavedEvent {
                            path,
                            rev_hash: crate::store::hash(&bytes),
                        });
                        any_asset = true;
                    }
                    Some(cur) if cur == bytes => {}
                    Some(_) if !other_refs.contains(&path) => {
                        if let Err(e) = g.disk.write(&path, &bytes) {
                            log(&format!("{path} not restored: {e}"));
                            continue;
                        }
                        g.sketch_underlays.remove(&path);
                        g.asset_probes.remove(&path);
                        restored_sketches.push(SketchSavedEvent {
                            path,
                            rev_hash: crate::store::hash(&bytes),
                        });
                        any_asset = true;
                    }
                    Some(_) => {
                        let (new_rel, cloned_bytes) =
                            match clone_restored_sketch_new(&mut g.disk, &bytes) {
                                Ok(pair) => pair,
                                Err(e) => {
                                    log(&format!("{path} not restored as fresh clone: {e}"));
                                    continue;
                                }
                            };
                        final_body =
                            rewrite_rough_link_in_body(&final_body, &doc_path, &path, &new_rel);
                        rewritten = true;
                        restored_sketches.push(SketchSavedEvent {
                            path: new_rel,
                            rev_hash: crate::store::hash(&cloned_bytes),
                        });
                        any_asset = true;
                    }
                }
            } else {
                if !matches!(g.disk.stat(&path), Ok(None)) {
                    continue;
                }
                let bytes = match store.blob(oid).map_err(git_err) {
                    Ok(b) => b,
                    Err(e) => {
                        log(&format!("{path} not restored: {e}"));
                        continue;
                    }
                };
                if let Err(e) = ensure_roughs_dirs(&mut g.disk) {
                    log(&format!("{path} not restored: {e}"));
                    continue;
                }
                if let Err(e) = g.disk.write(&path, &bytes) {
                    log(&format!("{path} not restored: {e}"));
                    continue;
                }
                any_asset = true;
            }
        }

        for u_path in underlays_to_restore {
            if !is_valid_rough_rel_path(&u_path)
                || !safe_path(&g.disk, &u_path).unwrap_or(false)
                || ensure_rough_leaf_not_link(&g.disk, &u_path).is_err()
            {
                continue;
            }
            if !matches!(g.disk.stat(&u_path), Ok(None)) {
                continue;
            }
            let Some(&oid) = target_files.get(&u_path) else {
                continue;
            };
            let bytes = match store.blob(oid).map_err(git_err) {
                Ok(b) => b,
                Err(e) => {
                    log(&format!("{u_path} not restored: {e}"));
                    continue;
                }
            };
            if let Err(e) = ensure_roughs_dirs(&mut g.disk) {
                log(&format!("{u_path} not restored: {e}"));
                continue;
            }
            if let Err(e) = g.disk.write(&u_path, &bytes) {
                log(&format!("{u_path} not restored: {e}"));
                continue;
            }
            any_asset = true;
        }

        Ok((final_body, rewritten, restored_sketches, any_asset))
    }
}

fn ensure_roughs_dirs(disk: &mut Disk) -> Result<()> {
    if disk.stat(ASSETS_DIR)?.is_none() {
        disk.mkdir(ASSETS_DIR)?;
    }
    if disk.stat(ROUGHS_DIR)?.is_none() {
        disk.mkdir(ROUGHS_DIR)?;
    }
    Ok(())
}

fn clone_restored_sketch_new(disk: &mut Disk, raw_bytes: &[u8]) -> Result<(String, Vec<u8>)> {
    for _ in 0..16 {
        let fresh_id = new_sketch_id();
        let new_rel = format!("{ROUGHS_DIR}/{fresh_id}.ksketch.json");
        let cloned = clone_sketch_with_fresh_id(raw_bytes, &fresh_id)?;
        match disk.write_new(&new_rel, &cloned) {
            Ok(()) => return Ok((new_rel, cloned)),
            Err(Error::AlreadyExists(_)) => continue,
            Err(e) => return Err(e),
        }
    }
    Err(Error::Invalid(
        "could not allocate a unique filename for restored sketch".into(),
    ))
}

fn rewrite_rough_link_in_body(body: &str, doc_path: &str, old_rel: &str, new_rel: &str) -> String {
    let spans = assets::image_spans(body);
    let new_link = assets::relative(doc_path, new_rel);
    let mut out = body.to_string();
    for span in spans.into_iter().rev() {
        if assets::resolve(doc_path, &span.dest).as_deref() == Some(old_rel) {
            let replacement = format!("![{}]({new_link})", span.alt);
            out.replace_range(span.start..span.end, &replacement);
        }
    }
    out
}

pub(in crate::project) type RestoreOutcome =
    (Vec<DocChange>, Vec<crate::model::SketchSavedEvent>, bool);

pub(in crate::project) type RestoreNowOutcome = (
    crate::model::RestoreResult,
    Vec<crate::model::SketchSavedEvent>,
    bool,
);

pub(in crate::project) fn read_restore_old(disk: &Disk, path: &str) -> Result<Option<Vec<u8>>> {
    let cap = if path == crate::style::STYLE_FILE {
        crate::style::MAX_STYLE_BYTES
    } else {
        64 * 1024 * 1024
    };
    disk.read_regular_max_opt(path, cap)
}

pub(in crate::project) fn record_restored_asset(
    g: &mut Inner,
    path: &str,
    bytes: Option<&[u8]>,
    restored_sketches: &mut Vec<crate::model::SketchSavedEvent>,
    assets_changed: &mut bool,
) {
    if path.starts_with("_assets/") {
        *assets_changed = true;
        g.sketch_underlays.remove(path);
        g.asset_probes.remove(path);
    }
    if let Some(raw) = bytes
        && is_valid_sketch_rel_path(path)
    {
        restored_sketches.push(crate::model::SketchSavedEvent {
            path: path.to_string(),
            rev_hash: crate::store::hash(raw),
        });
    }
}

impl Shared {
    pub(in crate::project) fn emit_restore_events(
        &self,
        restored_sketches: Vec<crate::model::SketchSavedEvent>,
        assets_changed: bool,
        whole_project: bool,
    ) {
        if assets_changed || !restored_sketches.is_empty() {
            let assets = self.inner().assets_list().ok();
            if let Some(assets) = assets {
                self.emit(crate::watch::CoreEvent::Assets(assets));
            }
        }
        for ev in restored_sketches {
            self.emit(crate::watch::CoreEvent::SketchSaved(ev));
        }
        if whole_project {
            self.emit(crate::watch::CoreEvent::Style);
            self.emit(crate::watch::CoreEvent::Cuttings);
        }
    }
}

const INTERNAL_DIRS: [&str; 5] = [
    CONFLICTS_DIR,
    RECOVERY_DIR,
    ".kalem/local",
    ".kalem/cache",
    ".kalem/ai",
];

pub(in crate::project) fn internal_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let under = |dir: &str| {
        lower
            .strip_prefix(dir)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    under(".git") || INTERNAL_DIRS.iter().any(|dir| under(dir))
}

pub(in crate::project) fn remove_empty_dirs(g: &mut Inner, file: &str) {
    let mut dir = file.rsplit_once('/').map(|(d, _)| d.to_string());
    while let Some(d) = dir {
        if !d.contains('/') || internal_path(&d) || !matches!(safe_path(&g.disk, &d), Ok(true)) {
            break;
        }
        match g.disk.list(&d) {
            Ok(entries) if entries.is_empty() => {
                if let Err(e) = g.disk.remove_dir(&d) {
                    crate::log(&format!("{d} not removed: {e}"));
                    break;
                }
            }
            _ => break,
        }
        dir = d.rsplit_once('/').map(|(p, _)| p.to_string());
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
