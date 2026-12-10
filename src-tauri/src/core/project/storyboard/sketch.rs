use std::fs::OpenOptions;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};

use image::{ImageDecoder, ImageFormat};

use super::prune::{ensure_rough_leaf_not_link, ensure_roughs_dir_not_link};
use super::{Project, Shared};
use crate::core::assets::{self, ASSETS_DIR};
use crate::core::model::{
    CheckpointReason, CombineMode, ConflictFileKind, ConflictOutcome, ConflictRefusal,
    DiffGranularity, ExportRoughsResult, Resolution, SketchConflictCopy, SketchCreated,
    SketchReadOutcome, SketchReadResult, SketchRecoveryCopy, SketchSaveResult, SketchSavedEvent,
    SpreadSeed,
};
use crate::core::project::conflicts::{self, keep_recovery, safe_path};
use crate::core::project::format::{CONFLICTS_DIR, RECOVERY_DIR};
use crate::core::storyboard::ast::BlockKind;
use crate::core::storyboard::engine::SpreadSlot;
use crate::core::storyboard::roughs::{
    ROUGH_MAX_DIM, ROUGHS_DIR, is_valid_rough_rel_path, sketch_id_from_rel_path,
};
use crate::core::storyboard::safe_io::{
    OpenRegularOutcome, is_unsafe_link_or_junction, open_regular_no_follow, validate_linked_folder,
};
use crate::core::storyboard::sketch::{
    MAX_SKETCH_BYTES, SketchAspect, SketchDoc, SketchKind, clone_sketch_with_fresh_id,
    is_valid_underlay_leaf, new_sketch_id, normalize_tombstones, parse_sketch,
    prepare_sketch_for_save, seed_spread_sketch, serialize_sketch, validate_sketch,
};
use crate::core::storyboard::sketch_merge::merge_sketches;
use crate::core::storyboard::sketch_render::render_sketch_png;
use crate::core::storyboard::{self};
use crate::core::watch::CoreEvent;
use crate::core::{Error, Result};

pub(super) fn read_sketch_bytes_no_follow(abs: &Path) -> Result<Option<Vec<u8>>> {
    match open_regular_no_follow(abs, MAX_SKETCH_BYTES as u64) {
        Ok(OpenRegularOutcome::File { mut file, .. }) => {
            let bytes = file
                .read_all_bounded()
                .map_err(|_| Error::Invalid("sketch file exceeds 2 MiB size limit".into()))?;
            Ok(Some(bytes))
        }
        Ok(OpenRegularOutcome::TooBig) => Err(Error::Invalid(
            "sketch file exceeds 2 MiB size limit".into(),
        )),
        Ok(OpenRegularOutcome::NotDownloaded) => Err(Error::Invalid(
            "sketch file is stored in the cloud and not downloaded yet".into(),
        )),
        Ok(OpenRegularOutcome::NotRegular) => Err(Error::Invalid(
            "sketch file must be a regular file (not a symlink)".into(),
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(crate::core::fs::io_err(abs, e)),
    }
}

fn load_valid_jpeg_for_export(project_root: &Path, rel: &str) -> Option<Vec<u8>> {
    if !is_valid_rough_rel_path(rel) {
        return None;
    }
    let abs = project_root.join(rel);
    let OpenRegularOutcome::File { mut file, .. } =
        open_regular_no_follow(&abs, crate::core::assets::MAX_INPUT).ok()?
    else {
        return None;
    };
    let buf = file.read_all_bounded().ok()?;
    if buf.is_empty() {
        return None;
    }
    let reader = image::ImageReader::new(BufReader::new(std::io::Cursor::new(&buf)))
        .with_guessed_format()
        .ok()?;
    if reader.format() != Some(ImageFormat::Jpeg) {
        return None;
    }
    let mut decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w > ROUGH_MAX_DIM || h > ROUGH_MAX_DIM {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(64 * 1024 * 1024);
    limits.reserve(decoder.total_bytes()).ok()?;
    decoder.set_limits(limits).ok()?;
    let _ = image::DynamicImage::from_decoder(decoder).ok()?;
    Some(buf)
}

fn list_sketch_recovery_copies(
    disk: &crate::core::project::Disk,
    stem: &str,
) -> Vec<SketchRecoveryCopy> {
    if !matches!(disk.is_link(RECOVERY_DIR), Ok(false))
        || !matches!(disk.stat(RECOVERY_DIR), Ok(Some(e)) if e.is_dir)
    {
        return Vec::new();
    }
    let prefix = format!("live-{stem}-");
    let Ok(entries) = disk.list(RECOVERY_DIR) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in entries {
        if e.is_dir {
            continue;
        }
        if !e.name.starts_with(&prefix) || !e.name.ends_with(".json") {
            continue;
        }
        let rel = format!("{RECOVERY_DIR}/{}", e.name);
        if !matches!(disk.is_link(&rel), Ok(false))
            || is_unsafe_link_or_junction(&disk.root.join(&rel)).unwrap_or(true)
        {
            continue;
        }
        out.push(SketchRecoveryCopy {
            path: rel,
            name: e.name,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn refusal_to_error(reason: ConflictRefusal) -> Error {
    match reason {
        ConflictRefusal::WrongOpen => Error::NoProject,
        ConflictRefusal::Stale => Error::Conflict("conflict comparison is stale".into()),
        ConflictRefusal::Invalid | ConflictRefusal::UnsafeTarget => {
            Error::Invalid("conflict resolution refused as invalid or unsafe".into())
        }
        ConflictRefusal::Deferred => Error::Waiting("conflict resolution deferred"),
        ConflictRefusal::Retry => Error::Unavailable("conflict resolution needs another try"),
    }
}

fn outcome_to_loaded(outcome: SketchReadOutcome) -> Result<SketchReadResult> {
    match outcome {
        SketchReadOutcome::Loaded {
            sketch,
            rev_hash,
            ref_count,
            conflict_copies,
            recovery_copies,
        } => Ok(SketchReadResult {
            sketch,
            rev_hash,
            ref_count,
            conflict_copies,
            recovery_copies,
        }),
        SketchReadOutcome::Missing { rel_path, .. } => Err(Error::NotFound(rel_path)),
    }
}

fn create_timestamped_export_dir(parent: &Path) -> Result<PathBuf> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    for n in 1u32..=99 {
        let name = if n == 1 {
            format!("kalem-roughs-{stamp}")
        } else {
            format!("kalem-roughs-{stamp}-{n}")
        };
        let candidate = parent.join(&name);
        if is_unsafe_link_or_junction(&candidate).unwrap_or(true) {
            continue;
        }
        match std::fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(crate::core::fs::io_err(&candidate, e)),
        }
    }
    Err(Error::AlreadyExists(
        parent.join(format!("kalem-roughs-{stamp}")),
    ))
}

pub(crate) fn write_export_file_new(out_path: &Path, bytes: &[u8]) -> Result<()> {
    if is_unsafe_link_or_junction(out_path).unwrap_or(true) {
        return Err(Error::Invalid(format!(
            "refusing to write through symlink: {}",
            out_path.display()
        )));
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out_path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Error::AlreadyExists(out_path.to_path_buf())
            } else {
                crate::core::fs::io_err(out_path, e)
            }
        })?;
    file.write_all(bytes)
        .map_err(|e| crate::core::fs::io_err(out_path, e))?;
    file.sync_all()
        .map_err(|e| crate::core::fs::io_err(out_path, e))?;
    Ok(())
}

impl Shared {
    pub fn storyboard_sketch_read(&self, rel_path: &str) -> Result<SketchReadOutcome> {
        let stem = sketch_id_from_rel_path(rel_path)
            .ok_or_else(|| Error::Invalid(format!("invalid sketch path: {rel_path}")))?;
        let g = self.inner();
        ensure_roughs_dir_not_link(&g.disk)?;
        ensure_rough_leaf_not_link(&g.disk, rel_path)?;

        let conflict_copies: Vec<SketchConflictCopy> =
            conflicts::list(&g.disk, &g.store, &g.clock)?
                .into_iter()
                .filter(|c| c.kind == ConflictFileKind::Sketch && c.path == rel_path)
                .map(|c| SketchConflictCopy {
                    id: c.id,
                    source: c.source,
                    found_at: c.found_at,
                })
                .collect();
        let recovery_copies = list_sketch_recovery_copies(&g.disk, stem);

        if g.disk.stat(rel_path)?.is_none() {
            return Ok(SketchReadOutcome::Missing {
                rel_path: rel_path.to_string(),
                conflict_copies,
                recovery_copies,
            });
        }
        let abs = g.disk.root.join(rel_path);
        let Some(bytes) = read_sketch_bytes_no_follow(&abs)? else {
            return Ok(SketchReadOutcome::Missing {
                rel_path: rel_path.to_string(),
                conflict_copies,
                recovery_copies,
            });
        };
        let rev_hash = crate::core::store::hash(&bytes);
        let sketch = parse_sketch(&bytes, Some(stem))?;
        let ref_count = g
            .rough_asset_occurrences()
            .get(rel_path)
            .copied()
            .unwrap_or(0);
        Ok(SketchReadOutcome::Loaded {
            sketch,
            rev_hash,
            ref_count,
            conflict_copies,
            recovery_copies,
        })
    }

    pub fn storyboard_sketch_create(
        &self,
        kind: SketchKind,
        aspect: SketchAspect,
        underlay: Option<String>,
        seed_from: Option<SpreadSeed>,
        clone_from: Option<String>,
    ) -> Result<SketchCreated> {
        if seed_from.is_some() && clone_from.is_some() {
            return Err(Error::Invalid(
                "seed_from and clone_from cannot both be set".into(),
            ));
        }

        let (created, assets_list) = {
            let mut g = self.inner();
            ensure_roughs_dir_not_link(&g.disk)?;
            if g.disk.stat(ASSETS_DIR)?.is_none() {
                g.disk.mkdir(ASSETS_DIR)?;
            }
            if g.disk.stat(ROUGHS_DIR)?.is_none() {
                g.disk.mkdir(ROUGHS_DIR)?;
            }

            let clone_raw = if let Some(ref src_rel) = clone_from {
                let src_stem = sketch_id_from_rel_path(src_rel)
                    .ok_or_else(|| Error::Invalid(format!("invalid clone source: {src_rel}")))?;
                ensure_rough_leaf_not_link(&g.disk, src_rel)?;
                let raw = read_sketch_bytes_no_follow(&g.disk.root.join(src_rel))?
                    .ok_or_else(|| Error::NotFound(src_rel.clone()))?;
                let _ = parse_sketch(&raw, Some(src_stem))?;
                Some(raw)
            } else {
                None
            };

            let seed_docs = if let Some(ref seed) = seed_from {
                let read_opt_side = |opt: &Option<String>| -> Result<Option<SketchDoc>> {
                    let Some(ref p) = *opt else {
                        return Ok(None);
                    };
                    let s = sketch_id_from_rel_path(p)
                        .ok_or_else(|| Error::Invalid(format!("invalid seed sketch: {p}")))?;
                    ensure_rough_leaf_not_link(&g.disk, p)?;
                    let raw = read_sketch_bytes_no_follow(&g.disk.root.join(p))?
                        .ok_or_else(|| Error::NotFound(p.clone()))?;
                    Ok(Some(parse_sketch(&raw, Some(s))?))
                };
                let lead = read_opt_side(&seed.leading)?;
                let trail = read_opt_side(&seed.trailing)?;
                Some((lead, trail, seed.is_rtl))
            } else {
                None
            };

            if let Some(ref leaf) = underlay
                && !is_valid_underlay_leaf(leaf)
            {
                return Err(Error::Invalid(format!("invalid sketch underlay: {leaf}")));
            }

            let mut result: Option<SketchCreated> = None;
            for _ in 0..16 {
                let id = new_sketch_id();
                let rel_path = format!("{ROUGHS_DIR}/{id}.ksketch.json");
                let (sketch, bytes) = if let Some(ref raw) = clone_raw {
                    let cloned = clone_sketch_with_fresh_id(raw, &id)?;
                    let doc = parse_sketch(&cloned, Some(&id))?;
                    (doc, cloned)
                } else if let Some((ref lead, ref trail, is_rtl)) = seed_docs {
                    let doc = seed_spread_sketch(
                        id.clone(),
                        aspect,
                        lead.as_ref(),
                        trail.as_ref(),
                        is_rtl,
                    )?;
                    let serialized = serialize_sketch(&doc)?;
                    (doc, serialized)
                } else {
                    let mut doc = SketchDoc::empty(id.clone(), kind, aspect);
                    if let Some(ref leaf) = underlay {
                        doc.underlay = Some(leaf.clone());
                        doc.underlay_rev = 1;
                    }
                    let serialized = serialize_sketch(&doc)?;
                    (doc, serialized)
                };

                match g.disk.write_new(&rel_path, &bytes) {
                    Ok(()) => {
                        let rev_hash = crate::core::store::hash(&bytes);
                        self.token_lock
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .pin_attach(rel_path.clone());
                        result = Some(SketchCreated {
                            rel_path,
                            rev_hash,
                            sketch,
                        });
                        break;
                    }
                    Err(Error::AlreadyExists(_)) => continue,
                    Err(e) => return Err(e),
                }
            }
            let created = result.ok_or_else(|| {
                Error::Invalid("could not allocate a unique sketch filename".into())
            })?;
            let assets_list = g.assets_list().ok();
            (created, assets_list)
        };

        if let Some(assets) = assets_list {
            self.emit(CoreEvent::Assets(assets));
        }
        self.emit(CoreEvent::SketchSaved(SketchSavedEvent {
            path: created.rel_path.clone(),
            rev_hash: created.rev_hash.clone(),
        }));
        Ok(created)
    }

    pub fn storyboard_sketch_save(
        &self,
        rel_path: &str,
        mut sketch: SketchDoc,
        expected_hash: &str,
    ) -> Result<SketchSaveResult> {
        let stem = sketch_id_from_rel_path(rel_path)
            .ok_or_else(|| Error::Invalid(format!("invalid sketch path: {rel_path}")))?;
        let bytes = prepare_sketch_for_save(&mut sketch, stem)?;

        let rev_hash = {
            let mut g = self.inner();
            ensure_roughs_dir_not_link(&g.disk)?;
            ensure_rough_leaf_not_link(&g.disk, rel_path)?;
            let current = read_sketch_bytes_no_follow(&g.disk.root.join(rel_path))?
                .ok_or_else(|| Error::NotFound(rel_path.to_string()))?;
            let disk_hash = crate::core::store::hash(&current);
            if disk_hash != expected_hash {
                return Err(Error::Conflict("sketch changed on disk".into()));
            }
            g.disk.write(rel_path, &bytes)?;
            g.sketch_underlays.remove(rel_path);
            g.asset_probes.remove(rel_path);
            crate::core::store::hash(&bytes)
        };

        self.emit(CoreEvent::SketchSaved(SketchSavedEvent {
            path: rel_path.to_string(),
            rev_hash: rev_hash.clone(),
        }));
        Ok(SketchSaveResult {
            rev_hash,
            bytes: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
        })
    }

    pub fn storyboard_sketch_keep_recovery(
        &self,
        rel_path: &str,
        mut local_sketch: SketchDoc,
    ) -> Result<String> {
        let stem = sketch_id_from_rel_path(rel_path)
            .ok_or_else(|| Error::Invalid(format!("invalid sketch path: {rel_path}")))?;
        let bytes = prepare_sketch_for_save(&mut local_sketch, stem)?;
        let mut g = self.inner();
        let secs = (g.clock)().timestamp().max(0) as u64;
        let name = format!("live-{stem}-{secs}.ksketch.json");
        keep_recovery(&mut g.disk, &name, &bytes)
    }

    pub fn storyboard_sketch_combine(
        &self,
        rel_path: &str,
        conflict_id: &str,
        revision: Option<&str>,
        mode: CombineMode,
        local_sketch: Option<SketchDoc>,
    ) -> Result<SketchReadResult> {
        let stem = sketch_id_from_rel_path(rel_path)
            .ok_or_else(|| Error::Invalid(format!("invalid sketch path: {rel_path}")))?;
        let instance = self.inner().open.instance.clone();
        let eff_revision = match revision {
            Some(rev) => {
                let g = self.inner();
                let list = conflicts::list(&g.disk, &g.store, &g.clock)?;
                let info = list
                    .into_iter()
                    .find(|c| c.id == conflict_id)
                    .ok_or_else(|| Error::NotFound(conflict_id.to_string()))?;
                if info.kind != ConflictFileKind::Sketch || info.path != rel_path {
                    return Err(Error::Invalid("conflict does not match sketch path".into()));
                }
                rev.to_string()
            }
            None => {
                let cmp = self.conflict_compare(&instance, conflict_id, DiffGranularity::Word)?;
                if cmp.detail.info.kind != ConflictFileKind::Sketch
                    || cmp.detail.info.path != rel_path
                {
                    return Err(Error::Invalid("conflict does not match sketch path".into()));
                }
                cmp.revision
            }
        };

        let resolution = {
            let mut g = self.inner();
            ensure_roughs_dir_not_link(&g.disk)?;
            ensure_rough_leaf_not_link(&g.disk, rel_path)?;
            let copy_rel = format!("{CONFLICTS_DIR}/{conflict_id}");
            if conflict_id.contains('/') || !safe_path(&g.disk, &copy_rel)? {
                return Err(Error::Invalid("invalid conflict copy path".into()));
            }
            let theirs_bytes = read_sketch_bytes_no_follow(&g.disk.root.join(&copy_rel))?
                .ok_or_else(|| Error::NotFound(conflict_id.to_string()))?;
            let mine_bytes = read_sketch_bytes_no_follow(&g.disk.root.join(rel_path))?;

            match mode {
                CombineMode::KeepMine => match local_sketch {
                    Some(mut local) => {
                        let bytes = prepare_sketch_for_save(&mut local, stem)?;
                        let text = String::from_utf8(bytes)
                            .map_err(|_| Error::Invalid("invalid sketch UTF-8".into()))?;
                        Resolution::Merged { text }
                    }
                    None => Resolution::Mine,
                },
                CombineMode::KeepTheirs => {
                    if let Some(mut local) = local_sketch {
                        let local_bytes = prepare_sketch_for_save(&mut local, stem)?;
                        if mine_bytes.as_deref() != Some(local_bytes.as_slice()) {
                            let secs = (g.clock)().timestamp().max(0) as u64;
                            let name = format!("live-{stem}-{secs}.ksketch.json");
                            let _ = keep_recovery(&mut g.disk, &name, &local_bytes)?;
                        }
                    }
                    Resolution::Theirs
                }
                CombineMode::Combine => {
                    let theirs_doc = parse_sketch(&theirs_bytes, Some(stem))?;
                    let mine_doc = match (local_sketch, mine_bytes.as_deref()) {
                        (Some(mut local), Some(raw)) => {
                            normalize_tombstones(&mut local.tombstones)?;
                            validate_sketch(&local, Some(stem))?;
                            let disk_doc = parse_sketch(raw, Some(stem))?;
                            merge_sketches(&local, &disk_doc)?
                        }
                        (Some(mut local), None) => {
                            normalize_tombstones(&mut local.tombstones)?;
                            validate_sketch(&local, Some(stem))?;
                            local
                        }
                        (None, Some(raw)) => parse_sketch(raw, Some(stem))?,
                        (None, None) => return Err(Error::NotFound(rel_path.to_string())),
                    };
                    let merged = merge_sketches(&mine_doc, &theirs_doc)?;
                    let bytes = serialize_sketch(&merged)?;
                    let text = String::from_utf8(bytes)
                        .map_err(|_| Error::Invalid("invalid sketch UTF-8".into()))?;
                    Resolution::Merged { text }
                }
            }
        };

        match self.conflict_choose(&instance, conflict_id, &eff_revision, &resolution) {
            ConflictOutcome::Applied { .. } | ConflictOutcome::CleanupPending { .. } => {
                outcome_to_loaded(self.storyboard_sketch_read(rel_path)?)
            }
            ConflictOutcome::Refused { reason, .. } => Err(refusal_to_error(reason)),
        }
    }

    pub fn storyboard_sketch_resolve_live(
        &self,
        rel_path: &str,
        mut local_sketch: SketchDoc,
        disk_hash: &str,
        mode: CombineMode,
    ) -> Result<SketchReadResult> {
        let stem = sketch_id_from_rel_path(rel_path)
            .ok_or_else(|| Error::Invalid(format!("invalid sketch path: {rel_path}")))?;
        let local_bytes = prepare_sketch_for_save(&mut local_sketch, stem)?;

        match mode {
            CombineMode::KeepTheirs => {
                let mut g = self.inner();
                ensure_roughs_dir_not_link(&g.disk)?;
                ensure_rough_leaf_not_link(&g.disk, rel_path)?;
                let current = read_sketch_bytes_no_follow(&g.disk.root.join(rel_path))?
                    .ok_or_else(|| Error::NotFound(rel_path.to_string()))?;
                if crate::core::store::hash(&current) != disk_hash {
                    return Err(Error::Conflict("sketch changed on disk".into()));
                }
                let secs = (g.clock)().timestamp().max(0) as u64;
                let name = format!("live-{stem}-{secs}.ksketch.json");
                let _ = keep_recovery(&mut g.disk, &name, &local_bytes)?;
                drop(g);
                outcome_to_loaded(self.storyboard_sketch_read(rel_path)?)
            }
            CombineMode::KeepMine | CombineMode::Combine => {
                let rev_hash = {
                    let mut slot = self.store();
                    self.checkpoint_if_on(&mut slot, CheckpointReason::BeforeResolve)?;
                    let mut g = self.inner();
                    ensure_roughs_dir_not_link(&g.disk)?;
                    ensure_rough_leaf_not_link(&g.disk, rel_path)?;
                    let current = read_sketch_bytes_no_follow(&g.disk.root.join(rel_path))?
                        .ok_or_else(|| Error::NotFound(rel_path.to_string()))?;
                    if crate::core::store::hash(&current) != disk_hash {
                        return Err(Error::Conflict("sketch changed on disk".into()));
                    }
                    let final_bytes = match mode {
                        CombineMode::KeepMine => {
                            if current != local_bytes {
                                let secs = (g.clock)().timestamp().max(0) as u64;
                                let name = format!("previous-{stem}-{secs}.ksketch.json");
                                let _ = keep_recovery(&mut g.disk, &name, &current)?;
                            }
                            local_bytes
                        }
                        CombineMode::Combine => {
                            let theirs = parse_sketch(&current, Some(stem))?;
                            let merged = merge_sketches(&local_sketch, &theirs)?;
                            serialize_sketch(&merged)?
                        }
                        CombineMode::KeepTheirs => unreachable!(),
                    };
                    g.disk.write(rel_path, &final_bytes)?;
                    g.sketch_underlays.remove(rel_path);
                    g.asset_probes.remove(rel_path);
                    crate::core::store::hash(&final_bytes)
                };
                self.emit(CoreEvent::SketchSaved(SketchSavedEvent {
                    path: rel_path.to_string(),
                    rev_hash,
                }));
                outcome_to_loaded(self.storyboard_sketch_read(rel_path)?)
            }
        }
    }

    pub fn storyboard_sketch_combine_recovery(
        &self,
        rel_path: &str,
        recovery_name: &str,
        local_sketch: Option<SketchDoc>,
    ) -> Result<SketchReadResult> {
        let stem = sketch_id_from_rel_path(rel_path)
            .ok_or_else(|| Error::Invalid(format!("invalid sketch path: {rel_path}")))?;
        let live_prefix = format!("live-{stem}-");
        let prev_prefix = format!("previous-{stem}-");
        if recovery_name.is_empty()
            || recovery_name.contains('/')
            || recovery_name.contains('\\')
            || recovery_name.contains("..")
            || recovery_name.starts_with('.')
            || !recovery_name.ends_with(".json")
            || (!recovery_name.starts_with(&live_prefix)
                && !recovery_name.starts_with(&prev_prefix))
        {
            return Err(Error::Invalid(format!(
                "invalid sketch recovery name: {recovery_name}"
            )));
        }

        let (rev_hash, assets_list) = {
            let mut slot = self.store();
            self.checkpoint_if_on(&mut slot, CheckpointReason::BeforeResolve)?;
            let mut g = self.inner();
            ensure_roughs_dir_not_link(&g.disk)?;
            ensure_rough_leaf_not_link(&g.disk, rel_path)?;
            let rec_rel = format!("{RECOVERY_DIR}/{recovery_name}");
            if !safe_path(&g.disk, &rec_rel)? {
                return Err(Error::Invalid("invalid recovery copy path".into()));
            }
            let rec_bytes = read_sketch_bytes_no_follow(&g.disk.root.join(&rec_rel))?
                .ok_or_else(|| Error::NotFound(recovery_name.to_string()))?;
            let rec_doc = parse_sketch(&rec_bytes, Some(stem))?;
            let disk_bytes = read_sketch_bytes_no_follow(&g.disk.root.join(rel_path))?;
            let created_on_disk = disk_bytes.is_none();

            let mut merged = match disk_bytes.as_deref() {
                Some(raw) => {
                    let disk_doc = parse_sketch(raw, Some(stem))?;
                    merge_sketches(&disk_doc, &rec_doc)?
                }
                None => rec_doc,
            };
            if let Some(mut local) = local_sketch {
                normalize_tombstones(&mut local.tombstones)?;
                validate_sketch(&local, Some(stem))?;
                merged = merge_sketches(&local, &merged)?;
            }

            let final_bytes = serialize_sketch(&merged)?;
            g.disk.write(rel_path, &final_bytes)?;
            let _ = g.disk.remove_file(&rec_rel);
            g.sketch_underlays.remove(rel_path);
            g.asset_probes.remove(rel_path);
            let assets = if created_on_disk {
                g.assets_list().ok()
            } else {
                None
            };
            (crate::core::store::hash(&final_bytes), assets)
        };
        if let Some(assets) = assets_list {
            self.emit(CoreEvent::Assets(assets));
        }
        self.emit(CoreEvent::SketchSaved(SketchSavedEvent {
            path: rel_path.to_string(),
            rev_hash,
        }));
        outcome_to_loaded(self.storyboard_sketch_read(rel_path)?)
    }

    pub(in crate::core::project) fn emit_sketch_conflict_resolved(
        &self,
        path: &str,
        after: Option<&str>,
        conflicts: Vec<crate::core::model::ConflictInfo>,
    ) {
        let (assets, sketch_event) = {
            let mut g = self.inner();
            g.sketch_underlays.remove(path);
            g.asset_probes.remove(path);
            let assets = g.assets_list().ok();
            let rev_hash = after.map(str::to_string).or_else(|| {
                g.disk
                    .read_opt(path)
                    .ok()
                    .flatten()
                    .map(|b| crate::core::store::hash(&b))
            });
            let ev = rev_hash.map(|rev_hash| SketchSavedEvent {
                path: path.to_string(),
                rev_hash,
            });
            (assets, ev)
        };
        if let Some(assets) = assets {
            self.emit(CoreEvent::Assets(assets));
        }
        if let Some(ev) = sketch_event {
            self.emit(CoreEvent::SketchSaved(ev));
        }
        self.emit(CoreEvent::Conflicts(conflicts));
    }

    pub fn storyboard_export_roughs_to_parent(
        &self,
        doc_id: &str,
        parent_dir: &Path,
        include_underlay: bool,
    ) -> Result<ExportRoughsResult> {
        let ctx = self.storyboard_export_ctx(doc_id)?;
        let canon_parent = validate_linked_folder(parent_dir, &ctx.project_root)?;
        let out_dir = create_timestamped_export_dir(&canon_parent)?;
        self.export_roughs_into_dir(&ctx, &out_dir, include_underlay)
    }

    pub(crate) fn export_roughs_into_dir(
        &self,
        ctx: &super::StoryboardExportCtx,
        out_dir: &Path,
        include_underlay: bool,
    ) -> Result<ExportRoughsResult> {
        let parsed = storyboard::parse(&ctx.body, &ctx.codex_names);
        let laid = storyboard::layout(
            &parsed,
            ctx.format,
            ctx.first_page_side,
            ctx.first_folio,
            None,
        );

        let mut written = 0u32;
        let mut skipped = 0u32;

        for row in &laid.rows {
            for slot in &row.slots {
                let SpreadSlot::Block {
                    block_index,
                    folio_start,
                    folio_end,
                    ..
                } = slot
                else {
                    continue;
                };
                let Some(blk) = parsed.blocks.get(*block_index) else {
                    continue;
                };
                if blk.kind == BlockKind::Blank {
                    continue;
                }
                let Some(rough) = &blk.rough else {
                    continue;
                };
                if !ctx.roughs_dir_safe {
                    skipped += 1;
                    continue;
                }
                let Some(resolved) = assets::resolve(&ctx.doc_path, &rough.path) else {
                    skipped += 1;
                    continue;
                };
                let folio_stem = if folio_start == folio_end {
                    format!("p{folio_start:02}")
                } else {
                    format!("p{folio_start:02}-{folio_end:02}")
                };

                if let Some(stem) = sketch_id_from_rel_path(&resolved) {
                    let abs = ctx.project_root.join(&resolved);
                    let Some(raw) = read_sketch_bytes_no_follow(&abs).ok().flatten() else {
                        skipped += 1;
                        continue;
                    };
                    let Ok(sketch) = parse_sketch(&raw, Some(stem)) else {
                        skipped += 1;
                        continue;
                    };
                    let underlay_bytes = if include_underlay
                        && sketch.underlay_visible
                        && sketch.underlay_opacity > 0
                        && let Some(ref leaf) = sketch.underlay
                    {
                        load_valid_jpeg_for_export(
                            &ctx.project_root,
                            &format!("{ROUGHS_DIR}/{leaf}"),
                        )
                    } else {
                        None
                    };
                    let png =
                        render_sketch_png(&sketch, underlay_bytes.as_deref(), include_underlay)?;
                    let out_path = out_dir.join(format!("{folio_stem}.png"));
                    write_export_file_new(&out_path, &png)?;
                    written += 1;
                } else if is_valid_rough_rel_path(&resolved) {
                    let Some(jpg) = load_valid_jpeg_for_export(&ctx.project_root, &resolved) else {
                        skipped += 1;
                        continue;
                    };
                    let out_path = out_dir.join(format!("{folio_stem}.jpg"));
                    write_export_file_new(&out_path, &jpg)?;
                    written += 1;
                } else {
                    skipped += 1;
                }
            }
        }

        Ok(ExportRoughsResult {
            folder_path: out_dir.to_string_lossy().into_owned(),
            written,
            skipped,
        })
    }
}

impl Project {
    pub fn storyboard_sketch_read(&self, rel_path: &str) -> Result<SketchReadOutcome> {
        self.shared.storyboard_sketch_read(rel_path)
    }

    pub fn storyboard_sketch_create(
        &self,
        kind: SketchKind,
        aspect: SketchAspect,
        underlay: Option<String>,
        seed_from: Option<SpreadSeed>,
        clone_from: Option<String>,
    ) -> Result<SketchCreated> {
        self.shared
            .storyboard_sketch_create(kind, aspect, underlay, seed_from, clone_from)
    }

    pub fn storyboard_sketch_save(
        &self,
        rel_path: &str,
        sketch: SketchDoc,
        expected_hash: &str,
    ) -> Result<SketchSaveResult> {
        self.shared
            .storyboard_sketch_save(rel_path, sketch, expected_hash)
    }

    pub fn storyboard_sketch_keep_recovery(
        &self,
        rel_path: &str,
        local_sketch: SketchDoc,
    ) -> Result<String> {
        self.shared
            .storyboard_sketch_keep_recovery(rel_path, local_sketch)
    }

    pub fn storyboard_sketch_combine(
        &self,
        rel_path: &str,
        conflict_id: &str,
        revision: Option<&str>,
        mode: CombineMode,
        local_sketch: Option<SketchDoc>,
    ) -> Result<SketchReadResult> {
        self.shared
            .storyboard_sketch_combine(rel_path, conflict_id, revision, mode, local_sketch)
    }

    pub fn storyboard_sketch_resolve_live(
        &self,
        rel_path: &str,
        local_sketch: SketchDoc,
        disk_hash: &str,
        mode: CombineMode,
    ) -> Result<SketchReadResult> {
        self.shared
            .storyboard_sketch_resolve_live(rel_path, local_sketch, disk_hash, mode)
    }

    pub fn storyboard_sketch_combine_recovery(
        &self,
        rel_path: &str,
        recovery_name: &str,
        local_sketch: Option<SketchDoc>,
    ) -> Result<SketchReadResult> {
        self.shared
            .storyboard_sketch_combine_recovery(rel_path, recovery_name, local_sketch)
    }

    pub fn storyboard_export_roughs_to_parent(
        &self,
        doc_id: &str,
        parent_dir: &Path,
        include_underlay: bool,
    ) -> Result<ExportRoughsResult> {
        self.shared
            .storyboard_export_roughs_to_parent(doc_id, parent_dir, include_underlay)
    }
}
