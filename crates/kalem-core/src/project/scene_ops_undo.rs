use super::{
    MergeUndo, SceneUndoOp, SplitUndo, ensure_checkpoint_covers, ensure_folder_ready,
    remove_file_by_verified_identity,
};
use crate::model::{CheckpointReason, RestoredSceneBody, SceneUndoResult};
use crate::project::collections::COLLECTIONS_FILE;
use crate::project::guarded_write::{
    GuardedOutcome, MAX_GUARDED_READ_BYTES, create_new_guarded, replace_guarded,
    verify_raw_disk_target,
};
use crate::project::{Inner, Project, Shared, frontmatter};
use crate::safe_io::file_identity;
use crate::store::hash;
use crate::watch::CoreEvent;
use crate::{Error, Result};

fn restored_body_from_bytes(id: &str, bytes: &[u8]) -> Result<RestoredSceneBody> {
    let s = frontmatter::split_doc(bytes);
    let body = std::str::from_utf8(s.body)
        .map_err(|_| Error::Invalid("restored body is not valid UTF-8".into()))?
        .to_owned();
    let h = hash(s.body);
    Ok(RestoredSceneBody {
        id: id.to_owned(),
        body,
        hash: h,
    })
}

fn verify_split_undo_preimages(g: &Inner, split: &SplitUndo) -> Result<Vec<(String, Vec<u8>)>> {
    let _ = ensure_folder_ready(g, &split.parent_id)?;
    let Some(orig_now) =
        verify_raw_disk_target(&g.disk, &split.original_path, &split.original_post_hash)?
    else {
        return Err(Error::Conflict("scene_changed_since_operation".into()));
    };
    let Some(new_now) = verify_raw_disk_target(&g.disk, &split.new_path, &split.new_post_hash)?
    else {
        return Err(Error::Conflict("scene_changed_since_operation".into()));
    };
    let mut required = vec![
        (split.original_path.clone(), orig_now),
        (split.new_path.clone(), new_now),
    ];
    if let Some(ref post_hash) = split.parent_folder_post_hash {
        let Some(folder_now) =
            verify_raw_disk_target(&g.disk, &split.parent_folder_path, post_hash)?
        else {
            return Err(Error::Conflict("scene_changed_since_operation".into()));
        };
        required.push((split.parent_folder_path.clone(), folder_now));
    }
    Ok(required)
}

fn verify_merge_undo_preimages(g: &Inner, merge: &MergeUndo) -> Result<Vec<(String, Vec<u8>)>> {
    let Some(target_now) =
        verify_raw_disk_target(&g.disk, &merge.target_path, &merge.target_post_hash)?
    else {
        return Err(Error::Conflict("scene_changed_since_operation".into()));
    };
    let mut required = vec![(merge.target_path.clone(), target_now)];
    if let Some(ref post_hash) = merge.collections_post_hash {
        let Some(col_now) = verify_raw_disk_target(&g.disk, COLLECTIONS_FILE, post_hash)? else {
            return Err(Error::Conflict("scene_changed_since_operation".into()));
        };
        required.push((COLLECTIONS_FILE.to_owned(), col_now));
    }
    for src in &merge.sources {
        let _ = ensure_folder_ready(g, &src.parent_id)?;
        if g.disk
            .read_regular_max_opt(&src.original_path, MAX_GUARDED_READ_BYTES)?
            .is_some()
        {
            return Err(Error::Conflict("scene_changed_since_operation".into()));
        }
        let Some(trashed_now) =
            verify_raw_disk_target(&g.disk, &src.trashed_path, &src.trashed_post_hash)?
        else {
            return Err(Error::Conflict("scene_changed_since_operation".into()));
        };
        required.push((src.trashed_path.clone(), trashed_now));
    }
    let mut checked_folders = std::collections::HashSet::new();
    for src in merge.sources.iter().rev() {
        if checked_folders.insert(src.parent_folder_path.clone())
            && let Some(ref post_hash) = src.parent_folder_post_hash
        {
            let Some(folder_now) =
                verify_raw_disk_target(&g.disk, &src.parent_folder_path, post_hash)?
            else {
                return Err(Error::Conflict("scene_changed_since_operation".into()));
            };
            required.push((src.parent_folder_path.clone(), folder_now));
        }
    }
    Ok(required)
}

impl Shared {
    pub fn scene_undo_last(
        &self,
        expected_instance: &str,
        undo_token: &str,
    ) -> Result<SceneUndoResult> {
        let mut slot = self.store();
        let (record, required_owned) = {
            let g = self.inner();
            if !self.is_open() || g.open.instance != expected_instance {
                return Err(Error::Invalid("project_changed".into()));
            }
            let Some(rec) = g.scene_undo.clone() else {
                return Err(Error::Conflict("undo_expired".into()));
            };
            if rec.token != undo_token {
                return Err(Error::Conflict("undo_expired".into()));
            }
            let req = match &rec.op {
                SceneUndoOp::Split(s) => verify_split_undo_preimages(&g, s)?,
                SceneUndoOp::Merge(m) => verify_merge_undo_preimages(&g, m)?,
            };
            (rec, req)
        };

        let required_refs: Vec<(&str, &[u8])> = required_owned
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect();
        let mut checkpoint_events = Vec::new();
        let mut collections_event = None;
        let result: Result<SceneUndoResult> = (|| {
            ensure_checkpoint_covers(
                self,
                &mut slot,
                CheckpointReason::BeforeRestore,
                &required_refs,
                &mut checkpoint_events,
            )?;
            let mut g = self.inner();
            if !self.is_open() || g.open.instance != expected_instance {
                return Err(Error::Invalid("project_changed".into()));
            }
            if g.scene_undo.as_ref().map(|r| r.token.as_str()) != Some(undo_token) {
                return Err(Error::Conflict("undo_expired".into()));
            }
            match &record.op {
                SceneUndoOp::Split(s) => {
                    let _ = verify_split_undo_preimages(&g, s)?;
                }
                SceneUndoOp::Merge(m) => {
                    let _ = verify_merge_undo_preimages(&g, m)?;
                }
            }
            g.scene_undo = None;
            match record.op {
                SceneUndoOp::Split(split) => execute_split_undo(&mut g, split),
                SceneUndoOp::Merge(merge) => {
                    execute_merge_undo(&mut g, merge, &mut collections_event)
                }
            }
        })();

        drop(slot);
        for ev in checkpoint_events {
            self.emit(ev);
        }
        let result = result?;
        if let Some(ev) = collections_event {
            self.emit(ev);
        }
        self.emit_codex();
        Ok(result)
    }
}

fn execute_split_undo(g: &mut Inner, split: SplitUndo) -> Result<SceneUndoResult> {
    let mut durability_warnings = Vec::new();
    let orig_outcome = replace_guarded(
        &mut g.disk,
        &split.original_path,
        &split.original_pre_bytes,
        &mut |d| {
            verify_raw_disk_target(d, &split.original_path, &split.original_post_hash)
                .ok()
                .flatten()
                .is_some()
        },
    )?;
    match orig_outcome {
        GuardedOutcome::Written { durability_warning } => {
            if durability_warning {
                durability_warnings.push(split.original_path.clone());
                g.rescan();
                let body = restored_body_from_bytes(&split.original_id, &split.original_pre_bytes)?;
                return Ok(SceneUndoResult {
                    restored_ids: vec![split.original_id],
                    removed_ids: Vec::new(),
                    bodies: vec![body],
                    partial_failures: Vec::new(),
                    durability_warnings,
                    tree: g.store.tree(),
                });
            }
        }
        GuardedOutcome::Stale => {
            return Err(Error::Conflict("scene_changed_since_operation".into()));
        }
    }

    let mut partial_failures = Vec::new();
    if let (Some(pre_bytes), Some(post_hash)) = (
        &split.parent_folder_pre_bytes,
        &split.parent_folder_post_hash,
    ) {
        match replace_guarded(
            &mut g.disk,
            &split.parent_folder_path,
            pre_bytes,
            &mut |d| {
                verify_raw_disk_target(d, &split.parent_folder_path, post_hash)
                    .ok()
                    .flatten()
                    .is_some()
            },
        ) {
            Ok(GuardedOutcome::Written {
                durability_warning: false,
            }) => {}
            Ok(GuardedOutcome::Written {
                durability_warning: true,
            }) => {
                durability_warnings.push(split.parent_folder_path.clone());
                g.rescan();
                let body = restored_body_from_bytes(&split.original_id, &split.original_pre_bytes)?;
                return Ok(SceneUndoResult {
                    restored_ids: vec![split.original_id],
                    removed_ids: Vec::new(),
                    bodies: vec![body],
                    partial_failures,
                    durability_warnings,
                    tree: g.store.tree(),
                });
            }
            Ok(GuardedOutcome::Stale) | Err(_) => {
                partial_failures.push(split.parent_folder_path.clone());
                g.rescan();
                let body = restored_body_from_bytes(&split.original_id, &split.original_pre_bytes)?;
                return Ok(SceneUndoResult {
                    restored_ids: vec![split.original_id],
                    removed_ids: Vec::new(),
                    bodies: vec![body],
                    partial_failures,
                    durability_warnings,
                    tree: g.store.tree(),
                });
            }
        }
    }

    let mut removed_ids = Vec::new();
    match verify_raw_disk_target(&g.disk, &split.new_path, &split.new_post_hash) {
        Ok(Some(_)) => match g.disk.checked_abs(&split.new_path).and_then(|new_abs| {
            file_identity(&new_abs)
                .map_err(|source| Error::Io {
                    path: new_abs,
                    source,
                })
                .and_then(|fid| remove_file_by_verified_identity(g, &split.new_path, fid))
        }) {
            Ok(()) => removed_ids.push(split.new_id),
            Err(_) => partial_failures.push(split.new_path),
        },
        Ok(None) | Err(_) => partial_failures.push(split.new_path),
    }
    g.rescan();
    let body = restored_body_from_bytes(&split.original_id, &split.original_pre_bytes)?;
    Ok(SceneUndoResult {
        restored_ids: vec![split.original_id],
        removed_ids,
        bodies: vec![body],
        partial_failures,
        durability_warnings,
        tree: g.store.tree(),
    })
}

fn finish_partial_merge_undo(
    g: &mut Inner,
    restored_paths: Vec<(String, String, Vec<u8>)>,
    mut partial_failures: Vec<String>,
    durability_warnings: Vec<String>,
) -> Result<SceneUndoResult> {
    g.rescan();
    let mut restored_ids = Vec::with_capacity(restored_paths.len());
    let mut bodies = Vec::with_capacity(restored_paths.len());
    for (_orig_id, path, pre_bytes) in restored_paths {
        if let Some(node) = g
            .store
            .nodes
            .values()
            .find(|n| !n.in_trash && n.path == path)
        {
            let live_id = node.id.clone();
            bodies.push(restored_body_from_bytes(&live_id, &pre_bytes)?);
            restored_ids.push(live_id);
        } else {
            partial_failures.push(path);
        }
    }
    Ok(SceneUndoResult {
        restored_ids,
        removed_ids: Vec::new(),
        bodies,
        partial_failures,
        durability_warnings,
        tree: g.store.tree(),
    })
}

fn execute_merge_undo(
    g: &mut Inner,
    merge: MergeUndo,
    collections_event: &mut Option<CoreEvent>,
) -> Result<SceneUndoResult> {
    let mut durability_warnings = Vec::new();
    let mut partial_failures = Vec::new();
    let mut restored_paths: Vec<(String, String, Vec<u8>)> = Vec::new();

    for src in &merge.sources {
        let res = create_new_guarded(&mut g.disk, &src.original_path, &src.pre_bytes, &mut |d| {
            d.stat(&src.original_path).ok().flatten().is_none()
        });
        match res {
            Ok(GuardedOutcome::Written { durability_warning }) => {
                restored_paths.push((
                    src.id.clone(),
                    src.original_path.clone(),
                    src.pre_bytes.clone(),
                ));
                if durability_warning {
                    durability_warnings.push(src.original_path.clone());
                    return finish_partial_merge_undo(
                        g,
                        restored_paths,
                        partial_failures,
                        durability_warnings,
                    );
                }
            }
            Ok(GuardedOutcome::Stale) => {
                if restored_paths.is_empty() {
                    return Err(Error::Conflict("scene_changed_since_operation".into()));
                }
                partial_failures.push(src.original_path.clone());
                return finish_partial_merge_undo(
                    g,
                    restored_paths,
                    partial_failures,
                    durability_warnings,
                );
            }
            Err(e) => {
                if restored_paths.is_empty() {
                    return Err(e);
                }
                partial_failures.push(src.original_path.clone());
                return finish_partial_merge_undo(
                    g,
                    restored_paths,
                    partial_failures,
                    durability_warnings,
                );
            }
        }
    }

    let target_res = replace_guarded(
        &mut g.disk,
        &merge.target_path,
        &merge.target_pre_bytes,
        &mut |d| {
            verify_raw_disk_target(d, &merge.target_path, &merge.target_post_hash)
                .ok()
                .flatten()
                .is_some()
        },
    );
    match target_res {
        Ok(GuardedOutcome::Written { durability_warning }) => {
            restored_paths.insert(
                0,
                (
                    merge.target_id.clone(),
                    merge.target_path.clone(),
                    merge.target_pre_bytes.clone(),
                ),
            );
            if durability_warning {
                durability_warnings.push(merge.target_path.clone());
                return finish_partial_merge_undo(
                    g,
                    restored_paths,
                    partial_failures,
                    durability_warnings,
                );
            }
        }
        Ok(GuardedOutcome::Stale) => {
            if restored_paths.is_empty() {
                return Err(Error::Conflict("scene_changed_since_operation".into()));
            }
            partial_failures.push(merge.target_path.clone());
            return finish_partial_merge_undo(
                g,
                restored_paths,
                partial_failures,
                durability_warnings,
            );
        }
        Err(e) => {
            if restored_paths.is_empty() {
                return Err(e);
            }
            partial_failures.push(merge.target_path.clone());
            return finish_partial_merge_undo(
                g,
                restored_paths,
                partial_failures,
                durability_warnings,
            );
        }
    }

    if let (Some(pre_bytes), Some(post_hash)) =
        (&merge.collections_pre_bytes, &merge.collections_post_hash)
    {
        match replace_guarded(&mut g.disk, COLLECTIONS_FILE, pre_bytes, &mut |d| {
            verify_raw_disk_target(d, COLLECTIONS_FILE, post_hash)
                .ok()
                .flatten()
                .is_some()
        }) {
            Ok(GuardedOutcome::Written { durability_warning }) => {
                if let Ok(list) = g.collections_list() {
                    *collections_event = Some(CoreEvent::Collections(list));
                }
                if durability_warning {
                    durability_warnings.push(COLLECTIONS_FILE.to_owned());
                    return finish_partial_merge_undo(
                        g,
                        restored_paths,
                        partial_failures,
                        durability_warnings,
                    );
                }
            }
            Ok(GuardedOutcome::Stale) | Err(_) => {
                partial_failures.push(COLLECTIONS_FILE.to_owned());
                return finish_partial_merge_undo(
                    g,
                    restored_paths,
                    partial_failures,
                    durability_warnings,
                );
            }
        }
    }

    let mut folder_first_pre: std::collections::HashMap<String, Option<Vec<u8>>> =
        std::collections::HashMap::new();
    let mut folder_last_post: std::collections::HashMap<String, Option<String>> =
        std::collections::HashMap::new();
    for src in &merge.sources {
        folder_first_pre
            .entry(src.parent_folder_path.clone())
            .or_insert_with(|| src.parent_folder_pre_bytes.clone());
        folder_last_post.insert(
            src.parent_folder_path.clone(),
            src.parent_folder_post_hash.clone(),
        );
    }
    for (folder_path, pre_opt) in folder_first_pre {
        if let (Some(pre_bytes), Some(post_hash)) = (
            pre_opt,
            folder_last_post.get(&folder_path).and_then(|o| o.as_ref()),
        ) {
            match replace_guarded(&mut g.disk, &folder_path, &pre_bytes, &mut |d| {
                verify_raw_disk_target(d, &folder_path, post_hash)
                    .ok()
                    .flatten()
                    .is_some()
            }) {
                Ok(GuardedOutcome::Written {
                    durability_warning: false,
                }) => {}
                Ok(GuardedOutcome::Written {
                    durability_warning: true,
                }) => {
                    durability_warnings.push(folder_path);
                    return finish_partial_merge_undo(
                        g,
                        restored_paths,
                        partial_failures,
                        durability_warnings,
                    );
                }
                Ok(GuardedOutcome::Stale) | Err(_) => {
                    partial_failures.push(folder_path);
                    return finish_partial_merge_undo(
                        g,
                        restored_paths,
                        partial_failures,
                        durability_warnings,
                    );
                }
            }
        }
    }

    for src in &merge.sources {
        match verify_raw_disk_target(&g.disk, &src.trashed_path, &src.trashed_post_hash) {
            Ok(Some(_)) => {
                if g.disk
                    .checked_abs(&src.trashed_path)
                    .and_then(|abs| {
                        file_identity(&abs)
                            .map_err(|source| Error::Io { path: abs, source })
                            .and_then(|fid| {
                                remove_file_by_verified_identity(g, &src.trashed_path, fid)
                            })
                    })
                    .is_err()
                {
                    partial_failures.push(src.trashed_path.clone());
                }
            }
            Ok(None) | Err(_) => partial_failures.push(src.trashed_path.clone()),
        }
    }
    finish_partial_merge_undo(g, restored_paths, partial_failures, durability_warnings)
}

impl Project {
    pub fn scene_undo_last(
        &self,
        expected_instance: &str,
        undo_token: &str,
    ) -> Result<SceneUndoResult> {
        self.shared.scene_undo_last(expected_instance, undo_token)
    }
}
