use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rand::RngExt;

use super::fs_scan::has_ancestor_project_file;
use super::pull::build_entry_file;
use super::scan::{
    MAX_CODEX_BYTES_PER_BOOK, inspect_book_dir, read_validated_portrait, scan_sibling_codex_entries,
};
use crate::codex::kinds::KindRef;
use crate::fs::io_err;
use crate::model::{
    CodexKind, FamilyLink, SeriesBookLink, SeriesBookStatus, SeriesCreateBookRequest, SeriesRecord,
};
use crate::project::Project;
use crate::project::format::{PROJECT_FILE, to_yaml};
use crate::project::ids;
use crate::project::naming::{stem_for_title, unique_name};
use crate::safe_io::{self, is_noreplace_unsupported, remove_dir_no_follow, rename_dir_noreplace};
use crate::{Error, Result};

const MAX_SEED_ASSETS_TOTAL: u64 = 32 * 1024 * 1024;

pub struct StagedBookOutcome {
    pub path: PathBuf,
    pub project_id: String,
    pub seeded_entries: u32,
    pub portraits_skipped: u32,
    pub seed_truncated: bool,
}

struct StagingCleanup(Option<PathBuf>);

impl Drop for StagingCleanup {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = remove_dir_no_follow(&p);
        }
    }
}

pub fn create_series_book_staged(
    record: &SeriesRecord,
    req: &SeriesCreateBookRequest,
    dest: &Path,
) -> Result<StagedBookOutcome> {
    let title = req.title.trim();
    if title.is_empty() || title.contains(['\n', '\r']) {
        return Err(Error::Invalid("invalid book title".into()));
    }
    let clean_num = super::clean_book_number(req.book_number.as_deref())?;
    if std::fs::symlink_metadata(dest).is_ok() {
        return Err(Error::AlreadyExists(dest.to_path_buf()));
    }
    let parent = dest
        .parent()
        .ok_or_else(|| Error::Invalid("destination path has no parent directory".into()))?;
    if let Ok(pmeta) = std::fs::symlink_metadata(parent)
        && (pmeta.file_type().is_symlink() || !pmeta.file_type().is_dir())
    {
        return Err(Error::Invalid(
            "destination parent must be a real directory".into(),
        ));
    }
    let mut existing_anc = parent;
    while !existing_anc.exists() {
        let Some(up) = existing_anc.parent() else {
            break;
        };
        existing_anc = up;
    }
    let mut cur_anc = Some(existing_anc);
    while let Some(anc) = cur_anc {
        let skip_sys =
            cfg!(target_os = "macos") && matches!(anc.to_str(), Some("/var" | "/tmp" | "/etc"));
        if !skip_sys
            && let Ok(ameta) = std::fs::symlink_metadata(anc)
            && ameta.file_type().is_symlink()
        {
            return Err(Error::Invalid(
                "destination parent traverses a symlink".into(),
            ));
        }
        cur_anc = anc.parent();
    }
    if let Ok(canon_existing) = std::fs::canonicalize(existing_anc)
        && has_ancestor_project_file(&canon_existing)
    {
        return Err(Error::Invalid("cannot_nest_book_inside_project".into()));
    }
    std::fs::create_dir_all(parent).map_err(|e| io_err(parent, e))?;
    let canon_parent = std::fs::canonicalize(parent).map_err(|e| io_err(parent, e))?;
    if has_ancestor_project_file(&canon_parent) {
        return Err(Error::Invalid("cannot_nest_book_inside_project".into()));
    }
    let leaf = dest
        .file_name()
        .ok_or_else(|| Error::Invalid("destination path has no folder name".into()))?;
    let final_dest = canon_parent.join(leaf);
    if std::fs::symlink_metadata(&final_dest).is_ok() {
        return Err(Error::AlreadyExists(final_dest));
    }

    let mut rng = rand::rng();
    let stage_dir = {
        let mut chosen = None;
        for _ in 0..32 {
            let suffix: u64 = rng.random();
            let cand = canon_parent.join(format!(".kalem-series-stage-{suffix:016x}"));
            match safe_io::create_exclusive_dir(&cand) {
                Ok(()) => {
                    chosen = Some(cand);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(io_err(&cand, e)),
            }
        }
        chosen.ok_or_else(|| Error::AlreadyExists(canon_parent.clone()))?
    };
    let mut cleanup = StagingCleanup(Some(stage_dir.clone()));
    let book_stage = stage_dir.join("book");

    let mut seeded_entries = 0u32;
    let mut portraits_skipped = 0u32;
    let mut seed_truncated = false;
    let project_id = {
        let mut project = Project::create_options(&book_stage, title, None, req.lang.as_deref())?;
        {
            let shared = project.shared();
            let mut g = shared.lock_inner();
            g.series_meta_set(Some(&record.title), clean_num.as_deref(), Some(&record.id))?;
        }
        if let Some(src_pid) = req.seed_from_project_id.as_deref()
            && (req.seed_calendar || req.seed_codex)
        {
            let src_link = record
                .books
                .iter()
                .find(|b| b.project_id == src_pid)
                .ok_or_else(|| Error::NotFound(format!("seed book {src_pid}")))?;
            let insp = inspect_book_dir(
                Path::new(&src_link.path),
                Some(&src_link.project_id),
                &src_link.last_known_title,
            );
            if insp.status != SeriesBookStatus::Available {
                return Err(Error::NotFound("seed book is unavailable".into()));
            }
            let src_root = insp.canonical_root.expect("available");
            let src_cfg = insp.config.expect("available");

            if req.seed_calendar {
                project.publish_update_project_file(|cfg| {
                    if let Some(c) = src_cfg.extra.get("calendar") {
                        cfg.extra.insert("calendar".into(), c.clone());
                    }
                    if let Some(sc) = src_cfg.extra.get("secondary_calendar") {
                        cfg.extra.insert("secondary_calendar".into(), sc.clone());
                    }
                })?;
            }

            if req.seed_codex {
                let mut budget = MAX_CODEX_BYTES_PER_BOOK;
                let mut trunc = false;
                let entries = scan_sibling_codex_entries(
                    &src_root,
                    &src_cfg,
                    src_link,
                    &insp.title,
                    &mut budget,
                    &mut trunc,
                );
                seed_truncated = trunc;
                {
                    let mut seen_src = std::collections::HashSet::new();
                    for e in &entries {
                        if !seen_src.insert(e.entry_id.as_str()) {
                            return Err(Error::Invalid("duplicate_source_codex_id".into()));
                        }
                    }
                }
                let src_kinds = src_cfg.codex_kind_defs();
                if !src_kinds.is_empty() {
                    let shared = project.shared();
                    let mut g = shared.lock_inner();
                    let raw = g.disk.read(PROJECT_FILE)?;
                    let (out, cfg) = g.codex_kinds_serialize(&raw, &src_kinds)?;
                    if out != raw {
                        g.disk.write(PROJECT_FILE, &out)?;
                    }
                    g.config = cfg;
                }

                let mut id_map: HashMap<String, String> = HashMap::new();
                {
                    let shared = project.shared();
                    let g = shared.lock_inner();
                    let mut used: std::collections::HashSet<String> =
                        g.store.nodes.keys().cloned().collect();
                    for e in &entries {
                        let dest_id = if !used.contains(&e.entry_id) {
                            e.entry_id.clone()
                        } else {
                            ids::new_id(|c| used.contains(c))
                        };
                        used.insert(dest_id.clone());
                        id_map.insert(e.entry_id.clone(), dest_id);
                    }
                }

                let mut remaining_asset_budget = MAX_SEED_ASSETS_TOTAL;
                let shared = project.shared();
                let mut g = shared.lock_inner();
                for e in &entries {
                    let dest_id = id_map[&e.entry_id].clone();
                    let kind_ref = match (e.kind, e.custom_kind.as_deref()) {
                        (CodexKind::Custom, Some(cid)) => KindRef::Custom(cid.to_string()),
                        (k, _) => KindRef::Builtin(k),
                    };
                    let mut dest_portrait = None;
                    if let Some(sp) = e.portrait.as_deref() {
                        match read_validated_portrait(&src_root, sp, &mut remaining_asset_budget) {
                            Ok(Some((fname, bytes))) => match g.asset_add_locked(&fname, &bytes) {
                                Ok(added) => {
                                    dest_portrait = Some(added.asset.path);
                                }
                                Err(_) => portraits_skipped += 1,
                            },
                            _ => portraits_skipped += 1,
                        }
                    }
                    let portrait_focus = dest_portrait.as_ref().and(e.portrait_focus);
                    let family: Vec<FamilyLink> = e
                        .family
                        .iter()
                        .filter_map(|fl| {
                            id_map.get(&fl.of).map(|mapped| FamilyLink {
                                of: mapped.clone(),
                                relation: fl.relation,
                            })
                        })
                        .collect();
                    let name_val = e.name.as_ref().and_then(|n| serde_json::to_value(n).ok());
                    let file_bytes = build_entry_file(
                        &dest_id,
                        &e.title,
                        kind_ref.kind(),
                        &e.aliases,
                        e.summary.as_deref(),
                        e.tint,
                        dest_portrait.as_deref(),
                        portrait_focus,
                        e.link,
                        name_val.as_ref(),
                        &family,
                        &e.meta,
                        &e.body,
                    )?;
                    let dir = kind_ref.folder();
                    g.ensure_dir(&dir)?;
                    let fname = unique_name(&stem_for_title(&e.title), ".md", &g.disk.names(&dir)?);
                    g.disk.write(&format!("{dir}/{fname}"), &file_bytes)?;
                    seeded_entries += 1;
                }
                let _ = to_yaml(&g.config);
            }
        }
        project.snapshot()?.project.id
    };

    match rename_dir_noreplace(&book_stage, &final_dest) {
        Ok(()) => {
            #[cfg(unix)]
            let _ = safe_io::sync_dir_path(&canon_parent);
            drop(cleanup.0.take().map(|p| remove_dir_no_follow(&p)));
            Ok(StagedBookOutcome {
                path: final_dest,
                project_id,
                seeded_entries,
                portraits_skipped,
                seed_truncated,
            })
        }
        Err(e) if is_noreplace_unsupported(&e) => Err(Error::Invalid(
            "cannot create book here because this filesystem does not support atomic moves".into(),
        )),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(Error::AlreadyExists(final_dest))
        }
        Err(e) => Err(io_err(&final_dest, e)),
    }
}

pub fn make_link(
    project_id: String,
    path: &Path,
    book_number: Option<String>,
    title: String,
) -> SeriesBookLink {
    SeriesBookLink {
        project_id,
        path: super::registry::canonical_path_string(path),
        book_number,
        last_known_title: title,
    }
}
