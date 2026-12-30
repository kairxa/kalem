use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use crate::model::{
    CheckpointReason, DocChange, DocxApplyMode, DocxReviewApplyRequest, DocxReviewApplyResult,
    DocxSceneMatch, NodeKind, VersionKind,
};
use crate::project::format::{FOLDER_FILE, FolderFile, Front, from_yaml};
use crate::project::frontmatter;
use crate::project::guarded_write::{
    GuardedOutcome, MAX_GUARDED_READ_BYTES, create_new_guarded, head_contains_exact,
    replace_guarded, verify_doc_disk_target, verify_raw_disk_target,
};
use crate::project::history::Slot;
use crate::project::naming::{stem_for_title, unique_name};
use crate::project::{Shared, ids};
use crate::store::hash;
use crate::{Error, Result};

use super::{
    DocxReviewSession, SessionChangeOp, SessionChapterRename, SessionMoveGroup, compose_scene_body,
};

pub enum ApplyOutcome {
    Refused(Error),
    Done(Box<Result<DocxReviewApplyResult>>),
}

struct PreparedSceneWrite {
    scene_id: String,
    title: String,
    path: String,
    expected_file_hash: String,
    current_disk_bytes: Vec<u8>,
    out_bytes: Vec<u8>,
    applied_changes: u32,
    applied_comments: u32,
    includes_rename: bool,
    landed_change_ids: HashSet<String>,
}

struct PreparedChapterRename {
    node_id: String,
    title: String,
    path: String,
    expected_file_hash: String,
    current_disk_bytes: Vec<u8>,
    out_bytes: Vec<u8>,
}

struct PreparedNewScene {
    id: String,
    title: String,
    path: String,
    out_bytes: Vec<u8>,
}

pub fn apply_docx_review(
    shared: &Arc<Shared>,
    session: &DocxReviewSession,
    req: &DocxReviewApplyRequest,
) -> Result<DocxReviewApplyResult> {
    match apply_docx_review_checked(shared, session, req, &|| true) {
        ApplyOutcome::Refused(e) => Err(e),
        ApplyOutcome::Done(r) => *r,
    }
}

pub fn apply_docx_review_checked(
    shared: &Arc<Shared>,
    session: &DocxReviewSession,
    req: &DocxReviewApplyRequest,
    is_still_open: &(dyn Fn() -> bool + Sync),
) -> ApplyOutcome {
    if req.review_token != session.review_token || req.expected_instance != session.project_instance
    {
        return ApplyOutcome::Refused(Error::Invalid("review_session_inactive".into()));
    }
    if !is_still_open() {
        return ApplyOutcome::Refused(Error::Invalid("project_changed".into()));
    }

    let mut seen_scene_keys = HashSet::new();
    let mut decision_order: Vec<String> = Vec::new();
    let mut accepted_scene_decisions: HashMap<String, (DocxApplyMode, HashSet<String>, bool)> =
        HashMap::new();

    for dec in &req.decisions {
        if !seen_scene_keys.insert(dec.key.clone()) {
            return ApplyOutcome::Refused(Error::Invalid("duplicate_decision".into()));
        }
        let Some(s_scene) = session.scenes.get(&dec.key) else {
            return ApplyOutcome::Refused(Error::Invalid("unknown_scene".into()));
        };
        let mut inc = HashSet::new();
        for cid in &dec.included_changes {
            if !s_scene.valid_change_ids.contains(cid) {
                return ApplyOutcome::Refused(Error::Invalid("unknown_change".into()));
            }
            if !inc.insert(cid.clone()) {
                return ApplyOutcome::Refused(Error::Invalid("duplicate_change".into()));
            }
            if let Some(sc) = s_scene.changes.get(cid) {
                if sc.advisory_only {
                    return ApplyOutcome::Refused(Error::Invalid("advisory_cannot_apply".into()));
                }
                if dec.mode == DocxApplyMode::ImportAsCriticMarkup && sc.structural {
                    return ApplyOutcome::Refused(Error::Invalid(
                        "structural_requires_direct".into(),
                    ));
                }
                if dec.mode == DocxApplyMode::ApplyDirect {
                    if sc.lossy {
                        return ApplyOutcome::Refused(Error::Invalid(
                            "lossy_requires_direct".into(),
                        ));
                    }
                    if !matches!(sc.op, SessionChangeOp::Comment { .. })
                        && let Some(p_idx) = op_para_idx(&sc.op)
                        && let Some(bm) = s_scene.blocks.get(p_idx)
                        && !bm.reversible_prose
                    {
                        return ApplyOutcome::Refused(Error::Invalid(
                            "non_reversible_requires_suggestions".into(),
                        ));
                    }
                }
            }
        }
        if dec.mode == DocxApplyMode::ApplyDirect
            && !inc.is_empty()
            && (!session.manifest_found
                || session.project_mismatch
                || !s_scene.can_apply_direct
                || matches!(
                    s_scene.match_kind,
                    DocxSceneMatch::TitleFallback
                        | DocxSceneMatch::AnchorLost
                        | DocxSceneMatch::Unmatched
                        | DocxSceneMatch::DeletedInKalem
                ))
        {
            return ApplyOutcome::Refused(Error::Invalid("direct_not_allowed".into()));
        }
        if session.project_mismatch && s_scene.scene_id.is_some() && !inc.is_empty() {
            return ApplyOutcome::Refused(Error::Invalid("project_mismatch_existing".into()));
        }
        decision_order.push(dec.key.clone());
        accepted_scene_decisions.insert(dec.key.clone(), (dec.mode, inc, dec.import_as_new));
    }

    let mut accepted_renames: Vec<&SessionChapterRename> = Vec::new();
    let mut seen_rename_ids = HashSet::new();
    for rid in &req.accepted_chapter_renames {
        if !seen_rename_ids.insert(rid.clone()) {
            return ApplyOutcome::Refused(Error::Invalid("duplicate_rename".into()));
        }
        if session.project_mismatch {
            return ApplyOutcome::Refused(Error::Invalid("project_mismatch_existing".into()));
        }
        let Some(r) = session.chapter_renames.get(rid) else {
            return ApplyOutcome::Refused(Error::Invalid("unknown_rename".into()));
        };
        accepted_renames.push(r);
    }

    let mutates_anything = accepted_scene_decisions
        .iter()
        .any(|(k, (_, inc, as_new))| {
            (!inc.is_empty() && session.scenes.get(k).is_some_and(|s| s.scene_id.is_some()))
                || (*as_new && session.scenes.get(k).is_some_and(|s| s.scene_id.is_none()))
        })
        || !accepted_renames.is_empty();

    let mut slot = shared.store();
    if mutates_anything && matches!(*slot, Slot::Off(_)) {
        return ApplyOutcome::Refused(Error::Invalid("history_required".into()));
    }

    let mut skipped_stale: Vec<String> = Vec::new();
    let mut skipped_cyclic_moves: Vec<String> = Vec::new();
    let mut not_attempted: Vec<String> = Vec::new();
    let mut prepared_scenes: HashMap<String, PreparedSceneWrite> = HashMap::new();
    let mut prepared_renames: Vec<PreparedChapterRename> = Vec::new();
    let mut prepared_new: Vec<PreparedNewScene> = Vec::new();
    let mut ms_folder_preimage: Option<(String, String, Vec<u8>, FolderFile)> = None;

    let mut active_move_groups: Vec<&SessionMoveGroup> = Vec::new();
    for mg in session.move_groups.values() {
        let src_inc = accepted_scene_decisions
            .get(&mg.source_scene_key)
            .is_some_and(|(m, inc, _)| {
                *m == DocxApplyMode::ApplyDirect && inc.contains(&mg.source_change_id)
            });
        let dst_inc = accepted_scene_decisions
            .get(&mg.dest_scene_key)
            .is_some_and(|(m, inc, _)| {
                *m == DocxApplyMode::ApplyDirect && inc.contains(&mg.dest_change_id)
            });
        if src_inc || dst_inc {
            if src_inc && dst_inc {
                active_move_groups.push(mg);
            } else {
                if let Some((_, inc, _)) = accepted_scene_decisions.get_mut(&mg.source_scene_key) {
                    inc.remove(&mg.source_change_id);
                }
                if let Some((_, inc, _)) = accepted_scene_decisions.get_mut(&mg.dest_scene_key) {
                    inc.remove(&mg.dest_change_id);
                }
                not_attempted.push(format!(
                    "{} → {}",
                    mg.source_scene_title, mg.dest_scene_title
                ));
            }
        }
    }

    let (ordered_scene_keys, cyclic_groups) =
        topological_scene_order(&accepted_scene_decisions, &active_move_groups);
    for mg in &cyclic_groups {
        skipped_cyclic_moves.push(format!(
            "{} → {}",
            mg.source_scene_title, mg.dest_scene_title
        ));
        if let Some((_, inc, _)) = accepted_scene_decisions.get_mut(&mg.source_scene_key) {
            inc.remove(&mg.source_change_id);
        }
        if let Some((_, inc, _)) = accepted_scene_decisions.get_mut(&mg.dest_scene_key) {
            inc.remove(&mg.dest_change_id);
        }
    }

    let acyclic_move_groups: Vec<&SessionMoveGroup> = active_move_groups
        .into_iter()
        .filter(|mg| !cyclic_groups.iter().any(|c| c.move_group == mg.move_group))
        .collect();

    let doc_renames_by_id: HashMap<String, &SessionChapterRename> = accepted_renames
        .iter()
        .filter(|r| r.kind == NodeKind::Doc)
        .map(|r| (r.node_id.clone(), *r))
        .collect();
    let mut consolidated_rename_ids: HashSet<String> = HashSet::new();

    {
        let g = shared.inner();
        if !is_still_open() || g.open.instance != req.expected_instance {
            return ApplyOutcome::Refused(Error::Invalid("project_changed".into()));
        }

        let mut stale_scene_keys: HashSet<String> = HashSet::new();
        for (key, (_, inc, _)) in &accepted_scene_decisions {
            if inc.is_empty() {
                continue;
            }
            let Some(s_scene) = session.scenes.get(key) else {
                continue;
            };
            let (Some(scene_id), Some(path), Some(exp_hash)) = (
                s_scene.scene_id.as_deref(),
                s_scene.path.as_deref(),
                s_scene.expected_file_hash.as_deref(),
            ) else {
                continue;
            };
            let valid = g.store.nodes.get(scene_id).is_some_and(|n| {
                !n.in_trash
                    && n.kind() == NodeKind::Doc
                    && n.path == path
                    && !matches!(
                        g.store
                            .meta_of(scene_id)
                            .ok()
                            .and_then(|m| m.doc_type)
                            .as_deref(),
                        Some("comic" | "vn")
                    )
            }) && verify_doc_disk_target(&g.disk, path, exp_hash, scene_id)
                .ok()
                .flatten()
                .is_some();
            if !valid {
                stale_scene_keys.insert(key.clone());
                skipped_stale.push(s_scene.title.clone());
            }
        }

        for mg in &acyclic_move_groups {
            if stale_scene_keys.contains(&mg.source_scene_key)
                || stale_scene_keys.contains(&mg.dest_scene_key)
            {
                if let Some((_, inc, _)) = accepted_scene_decisions.get_mut(&mg.source_scene_key) {
                    inc.remove(&mg.source_change_id);
                }
                if let Some((_, inc, _)) = accepted_scene_decisions.get_mut(&mg.dest_scene_key) {
                    inc.remove(&mg.dest_change_id);
                }
            }
        }

        let mut new_scene_keys: Vec<String> = session
            .returned_scene_order
            .iter()
            .filter(|k| {
                accepted_scene_decisions
                    .get(*k)
                    .is_some_and(|(_, _, as_new)| *as_new)
            })
            .cloned()
            .collect();
        for key in &decision_order {
            if accepted_scene_decisions
                .get(key)
                .is_some_and(|(_, _, as_new)| *as_new)
                && !new_scene_keys.contains(key)
            {
                new_scene_keys.push(key.clone());
            }
        }
        for key in &new_scene_keys {
            let Some(s_scene) = session.scenes.get(key) else {
                continue;
            };
            if s_scene.scene_id.is_none()
                && let Some(body) = s_scene.unmatched_body.as_deref()
            {
                let mut taken: HashSet<String> = g.store.nodes.keys().cloned().collect();
                for p in &prepared_new {
                    taken.insert(p.id.clone());
                }
                let id = ids::new_id(|s| taken.contains(s));
                let mut siblings = g.disk.names("manuscript").unwrap_or_default();
                for p in &prepared_new {
                    if let Some(name) = p.path.rsplit('/').next() {
                        siblings.push(name.to_string());
                    }
                }
                let stem = stem_for_title(&s_scene.title);
                let name = unique_name(&stem, ".md", &siblings);
                let path = format!("manuscript/{name}");
                let front = Front {
                    id: Some(id.clone()),
                    title: Some(s_scene.title.clone()),
                    ..Default::default()
                };
                let mut out_bytes = front.to_block();
                out_bytes.extend_from_slice(body.as_bytes());
                if !body.is_empty() && !body.ends_with('\n') {
                    out_bytes.push(b'\n');
                }
                prepared_new.push(PreparedNewScene {
                    id,
                    title: s_scene.title.clone(),
                    path,
                    out_bytes,
                });
            }
        }

        for key in &decision_order {
            let Some((mode, inc, _)) = accepted_scene_decisions.get(key) else {
                continue;
            };
            let Some(s_scene) = session.scenes.get(key) else {
                continue;
            };
            if s_scene.scene_id.is_none() || inc.is_empty() || stale_scene_keys.contains(key) {
                continue;
            }
            let (Some(scene_id), Some(path), Some(exp_hash)) = (
                s_scene.scene_id.as_deref(),
                s_scene.path.as_deref(),
                s_scene.expected_file_hash.as_deref(),
            ) else {
                continue;
            };
            let current_disk_bytes = match verify_doc_disk_target(&g.disk, path, exp_hash, scene_id)
            {
                Ok(Some(bytes)) => bytes,
                Ok(None) => {
                    skipped_stale.push(s_scene.title.clone());
                    continue;
                }
                Err(e) => return ApplyOutcome::Refused(e),
            };
            let (split, old_front) = match frontmatter::parse(&current_disk_bytes) {
                Ok(parsed) => parsed,
                Err(m) => return ApplyOutcome::Refused(g.disk.format_err(path, m)),
            };
            let live_body = match std::str::from_utf8(split.body) {
                Ok(b) => b,
                Err(_) => {
                    return ApplyOutcome::Refused(
                        g.disk.format_err(path, "body is not UTF-8".into()),
                    );
                }
            };
            let composed = match compose_scene_body(live_body, s_scene, *mode, inc) {
                Ok(c) => c,
                Err(e) => return ApplyOutcome::Refused(e),
            };
            if composed.applied_changes == 0 && composed.applied_comments == 0 {
                continue;
            }

            let mut out_bytes = Vec::with_capacity(split.prefix.len() + composed.body.len());
            out_bytes.extend_from_slice(split.prefix);
            out_bytes.extend_from_slice(composed.body.as_bytes());

            let mut includes_rename = false;
            if let Some(rename) = doc_renames_by_id.get(scene_id) {
                let mut new_front = old_front.clone();
                new_front.title = Some(rename.new_title.clone());
                let renamed = match frontmatter::edit_doc_lines(&out_bytes, &old_front, &new_front)
                {
                    Some(patched) => patched,
                    None => {
                        let cand =
                            [new_front.to_block().as_slice(), composed.body.as_bytes()].concat();
                        match frontmatter::parse(&cand) {
                            Ok((sb, back))
                                if back == new_front && sb.body == composed.body.as_bytes() =>
                            {
                                cand
                            }
                            _ => {
                                return ApplyOutcome::Refused(Error::Invalid(
                                    "frontmatter_verify_failed".into(),
                                ));
                            }
                        }
                    }
                };
                out_bytes = renamed;
                includes_rename = true;
                consolidated_rename_ids.insert(rename.id.clone());
            }

            prepared_scenes.insert(
                key.clone(),
                PreparedSceneWrite {
                    scene_id: scene_id.to_string(),
                    title: s_scene.title.clone(),
                    path: path.to_string(),
                    expected_file_hash: exp_hash.to_string(),
                    current_disk_bytes,
                    out_bytes,
                    applied_changes: composed.applied_changes,
                    applied_comments: composed.applied_comments,
                    includes_rename,
                    landed_change_ids: composed.landed_change_ids,
                },
            );
        }

        for r in accepted_renames {
            if consolidated_rename_ids.contains(&r.id) {
                continue;
            }
            let Some(node) = g.store.nodes.get(&r.node_id) else {
                skipped_stale.push(r.current_title.clone());
                continue;
            };
            if node.in_trash || node.kind() != r.kind || node.path != r.node_path {
                skipped_stale.push(r.current_title.clone());
                continue;
            }
            let current_disk_bytes =
                match verify_raw_disk_target(&g.disk, &r.path, &r.expected_file_hash) {
                    Ok(Some(bytes)) => bytes,
                    Ok(None) => {
                        skipped_stale.push(r.current_title.clone());
                        continue;
                    }
                    Err(e) => return ApplyOutcome::Refused(e),
                };
            let out_bytes = match r.kind {
                NodeKind::Doc => {
                    let (s, old) = match frontmatter::parse(&current_disk_bytes) {
                        Ok(p) => p,
                        Err(m) => return ApplyOutcome::Refused(g.disk.format_err(&r.path, m)),
                    };
                    if old.id.as_deref() != Some(r.node_id.as_str()) {
                        skipped_stale.push(r.current_title.clone());
                        continue;
                    }
                    let mut new = old.clone();
                    new.title = Some(r.new_title.clone());
                    match frontmatter::edit_doc_lines(&current_disk_bytes, &old, &new) {
                        Some(patched) => patched,
                        None => {
                            let cand = [new.to_block().as_slice(), s.body].concat();
                            match frontmatter::parse(&cand) {
                                Ok((sb, back)) if back == new && sb.body == s.body => cand,
                                _ => {
                                    return ApplyOutcome::Refused(Error::Invalid(
                                        "frontmatter_verify_failed".into(),
                                    ));
                                }
                            }
                        }
                    }
                }
                NodeKind::Folder => {
                    let mut file: FolderFile = match from_yaml(&current_disk_bytes) {
                        Ok(f) => f,
                        Err(m) => return ApplyOutcome::Refused(g.disk.format_err(&r.path, m)),
                    };
                    if file.front.id.as_deref() != Some(r.node_id.as_str()) {
                        skipped_stale.push(r.current_title.clone());
                        continue;
                    }
                    file.front.title = Some(r.new_title.clone());
                    file.to_bytes()
                }
            };
            prepared_renames.push(PreparedChapterRename {
                node_id: r.node_id.clone(),
                title: r.current_title.clone(),
                path: r.path.clone(),
                expected_file_hash: r.expected_file_hash.clone(),
                current_disk_bytes,
                out_bytes,
            });
        }

        if !prepared_new.is_empty() {
            let ms_path = format!("manuscript/{FOLDER_FILE}");
            match g
                .disk
                .read_regular_max_opt(&ms_path, MAX_GUARDED_READ_BYTES)
            {
                Ok(Some(raw)) => {
                    let parsed: FolderFile = match from_yaml(&raw) {
                        Ok(f) => f,
                        Err(_) => {
                            return ApplyOutcome::Refused(Error::Invalid(
                                "order_update_failed".into(),
                            ));
                        }
                    };
                    ms_folder_preimage = Some((ms_path, hash(&raw), raw, parsed));
                }
                Ok(None) => {}
                Err(e) => return ApplyOutcome::Refused(e),
            }
        }
    }

    let checkpoint = if !prepared_scenes.is_empty()
        || !prepared_renames.is_empty()
        || !prepared_new.is_empty()
    {
        let mut cp = match shared.checkpoint_if_on(&mut slot, CheckpointReason::BeforeApply) {
            Ok(v) => v,
            Err(e) => return ApplyOutcome::Refused(e),
        };
        if let Slot::On(ref mut store) = *slot {
            let all_present = |store: &mut crate::git::Store| -> bool {
                prepared_scenes
                    .values()
                    .all(|ps| head_contains_exact(store, &ps.path, &ps.current_disk_bytes))
                    && prepared_renames
                        .iter()
                        .all(|pr| head_contains_exact(store, &pr.path, &pr.current_disk_bytes))
                    && ms_folder_preimage
                        .as_ref()
                        .is_none_or(|(p, _, bytes, _)| head_contains_exact(store, p, bytes))
            };
            if !all_present(store) {
                cp = match shared.commit_locked(
                    &mut slot,
                    VersionKind::Checkpoint,
                    Some(CheckpointReason::BeforeApply),
                    None,
                    true,
                ) {
                    Ok(v) => v,
                    Err(e) => return ApplyOutcome::Refused(e),
                };
            }
            if let Slot::On(ref mut store) = *slot
                && !all_present(store)
            {
                return ApplyOutcome::Refused(Error::Invalid("checkpoint_incomplete".into()));
            }
        }
        cp
    } else {
        None
    };

    let mut applied_scenes = 0u32;
    let mut applied_changes = 0u32;
    let mut applied_comments = 0u32;
    let mut renamed_chapters = 0u32;
    let mut created_scenes: Vec<String> = Vec::new();
    let mut failed_scenes: Vec<String> = Vec::new();
    let mut partial_moves: Vec<String> = Vec::new();
    let mut durability_warnings: Vec<String> = Vec::new();
    let mut changed: Vec<DocChange> = Vec::new();
    let mut landed_ops: HashSet<(String, String)> = HashSet::new();

    let tree = {
        let mut g = shared.inner();
        if !is_still_open() || g.open.instance != req.expected_instance {
            return ApplyOutcome::Done(Box::new(Err(Error::Invalid("project_changed".into()))));
        }

        let mut io_aborted = false;
        for key in &ordered_scene_keys {
            let Some(ps) = prepared_scenes.get(key) else {
                continue;
            };
            if io_aborted {
                not_attempted.push(ps.title.clone());
                continue;
            }
            let missing_required_dest = acyclic_move_groups.iter().any(|mg| {
                mg.source_scene_key == *key
                    && ps.landed_change_ids.contains(&mg.source_change_id)
                    && !landed_ops.contains(&(mg.dest_scene_key.clone(), mg.dest_change_id.clone()))
            });
            if missing_required_dest {
                not_attempted.push(ps.title.clone());
                continue;
            }
            let path = ps.path.clone();
            let exp_hash = ps.expected_file_hash.clone();
            let scene_id = ps.scene_id.clone();
            let res = replace_guarded(&mut g.disk, &path, &ps.out_bytes, &mut |disk| {
                is_still_open()
                    && verify_doc_disk_target(disk, &path, &exp_hash, &scene_id)
                        .ok()
                        .flatten()
                        .is_some()
            });
            match res {
                Ok(GuardedOutcome::Written { durability_warning }) => {
                    if durability_warning {
                        durability_warnings.push(ps.title.clone());
                    }
                    if g.set_doc(&ps.scene_id, &ps.path, &ps.out_bytes).is_err() {
                        g.rescan();
                    }
                    if let Ok(node) = g.store.get(&ps.scene_id)
                        && let Ok(doc) = node.doc()
                    {
                        changed.push(DocChange {
                            id: ps.scene_id.clone(),
                            hash: doc.hash.clone(),
                            counts: doc.counts,
                        });
                    }
                    applied_scenes += 1;
                    applied_changes += ps.applied_changes;
                    applied_comments += ps.applied_comments;
                    if ps.includes_rename {
                        renamed_chapters += 1;
                    }
                    for cid in &ps.landed_change_ids {
                        landed_ops.insert((key.clone(), cid.clone()));
                    }
                }
                Ok(GuardedOutcome::Stale) => {
                    skipped_stale.push(ps.title.clone());
                }
                Err(_) => {
                    failed_scenes.push(ps.title.clone());
                    io_aborted = true;
                }
            }
        }

        for mg in &acyclic_move_groups {
            let dest_landed =
                landed_ops.contains(&(mg.dest_scene_key.clone(), mg.dest_change_id.clone()));
            let src_landed =
                landed_ops.contains(&(mg.source_scene_key.clone(), mg.source_change_id.clone()));
            if dest_landed && !src_landed {
                partial_moves.push(format!(
                    "{} → {}",
                    mg.source_scene_title, mg.dest_scene_title
                ));
            }
        }

        for pr in &prepared_renames {
            if io_aborted {
                not_attempted.push(pr.title.clone());
                continue;
            }
            let path = pr.path.clone();
            let exp_hash = pr.expected_file_hash.clone();
            let res = replace_guarded(&mut g.disk, &path, &pr.out_bytes, &mut |disk| {
                is_still_open()
                    && verify_raw_disk_target(disk, &path, &exp_hash)
                        .ok()
                        .flatten()
                        .is_some()
            });
            match res {
                Ok(GuardedOutcome::Written { durability_warning }) => {
                    if durability_warning {
                        durability_warnings.push(pr.title.clone());
                    }
                    let _ = g.refresh(&pr.node_id);
                    renamed_chapters += 1;
                }
                Ok(GuardedOutcome::Stale) => {
                    skipped_stale.push(pr.title.clone());
                }
                Err(_) => {
                    failed_scenes.push(pr.title.clone());
                    io_aborted = true;
                }
            }
        }

        if !prepared_new.is_empty() {
            let mut added_ids = Vec::new();
            for pn in &prepared_new {
                if io_aborted {
                    not_attempted.push(pn.title.clone());
                    continue;
                }
                let res = create_new_guarded(&mut g.disk, &pn.path, &pn.out_bytes, &mut |_| {
                    is_still_open()
                });
                match res {
                    Ok(GuardedOutcome::Written { durability_warning }) => {
                        if durability_warning {
                            durability_warnings.push(pn.title.clone());
                        }
                        added_ids.push(pn.id.clone());
                        created_scenes.push(pn.id.clone());
                    }
                    Ok(GuardedOutcome::Stale) => {
                        skipped_stale.push(pn.title.clone());
                    }
                    Err(_) => {
                        failed_scenes.push(pn.title.clone());
                        io_aborted = true;
                    }
                }
            }
            if !added_ids.is_empty() {
                if let Some((ref ms_path, ref exp_hash, _, ref base_ffile)) = ms_folder_preimage {
                    let mut ffile = base_ffile.clone();
                    for id in &added_ids {
                        if !ffile.order.contains(id) {
                            ffile.order.push(id.clone());
                        }
                    }
                    let out = ffile.to_bytes();
                    let p = ms_path.clone();
                    let h = exp_hash.clone();
                    match replace_guarded(&mut g.disk, &p, &out, &mut |disk| {
                        is_still_open()
                            && verify_raw_disk_target(disk, &p, &h)
                                .ok()
                                .flatten()
                                .is_some()
                    }) {
                        Ok(GuardedOutcome::Written { durability_warning }) => {
                            if durability_warning {
                                durability_warnings.push("manuscript/_folder.yaml".into());
                            }
                        }
                        Ok(GuardedOutcome::Stale) => {
                            skipped_stale.push("manuscript/_folder.yaml".into());
                        }
                        Err(_) => {
                            failed_scenes.push("manuscript/_folder.yaml".into());
                        }
                    }
                } else {
                    let ms_id = g.store.manuscript.clone();
                    let mut order = g
                        .store
                        .get(&ms_id)
                        .map(|n| n.children.clone())
                        .unwrap_or_default();
                    for id in &added_ids {
                        if !order.contains(id) {
                            order.push(id.clone());
                        }
                    }
                    let ffile = FolderFile {
                        front: Front {
                            id: Some(ms_id),
                            ..Default::default()
                        },
                        order,
                    };
                    let p = format!("manuscript/{FOLDER_FILE}");
                    match create_new_guarded(&mut g.disk, &p, &ffile.to_bytes(), &mut |_| {
                        is_still_open()
                    }) {
                        Ok(GuardedOutcome::Written { durability_warning }) => {
                            if durability_warning {
                                durability_warnings.push("manuscript/_folder.yaml".into());
                            }
                        }
                        Ok(GuardedOutcome::Stale) => {
                            skipped_stale.push("manuscript/_folder.yaml".into());
                        }
                        Err(_) => {
                            failed_scenes.push("manuscript/_folder.yaml".into());
                        }
                    }
                }
                g.rescan();
            }
        }

        if !prepared_renames.is_empty()
            || !created_scenes.is_empty()
            || !consolidated_rename_ids.is_empty()
        {
            g.rescan();
        }
        g.store.tree()
    };

    let mut commit_warning = None;
    let version = if applied_scenes > 0 || renamed_chapters > 0 || !created_scenes.is_empty() {
        let title = format!("Editorial edits from {}", session.source_name);
        match shared.commit_if_on(&mut slot, VersionKind::Apply, Some(&title)) {
            Ok(v) => v,
            Err(_) => {
                commit_warning = Some("commit_failed".into());
                None
            }
        }
    } else {
        None
    };

    drop(slot);
    shared.emit_codex();

    ApplyOutcome::Done(Box::new(Ok(DocxReviewApplyResult {
        applied_scenes,
        applied_changes,
        applied_comments,
        renamed_chapters,
        created_scenes,
        skipped_stale,
        skipped_cyclic_moves,
        not_attempted,
        failed_scenes,
        partial_moves,
        durability_warnings,
        commit_warning,
        checkpoint,
        version,
        changed,
        tree,
    })))
}

fn op_para_idx(op: &SessionChangeOp) -> Option<usize> {
    match op {
        SessionChangeOp::InlineReplace { para_idx, .. }
        | SessionChangeOp::ParagraphDelete { para_idx }
        | SessionChangeOp::ParagraphSplit { para_idx, .. }
        | SessionChangeOp::ParagraphMerge { para_idx, .. }
        | SessionChangeOp::MoveOut { para_idx, .. }
        | SessionChangeOp::ConflictTakeEditor { para_idx, .. } => Some(*para_idx),
        SessionChangeOp::MoveIn { para_idx, .. } => *para_idx,
        SessionChangeOp::SameSceneMove { from_para_idx, .. } => Some(*from_para_idx),
        SessionChangeOp::Comment { .. }
        | SessionChangeOp::ParagraphInsert { .. }
        | SessionChangeOp::Advisory => None,
    }
}

fn topological_scene_order<'a>(
    decisions: &HashMap<String, (DocxApplyMode, HashSet<String>, bool)>,
    move_groups: &[&'a SessionMoveGroup],
) -> (Vec<String>, Vec<&'a SessionMoveGroup>) {
    let mut keys: Vec<String> = decisions.keys().cloned().collect();
    keys.sort();

    let mut adj: HashMap<String, Vec<String>> = HashMap::new();
    let mut indeg: HashMap<String, usize> = keys.iter().map(|k| (k.clone(), 0)).collect();
    for mg in move_groups {
        if mg.dest_scene_key != mg.source_scene_key
            && indeg.contains_key(&mg.dest_scene_key)
            && indeg.contains_key(&mg.source_scene_key)
        {
            adj.entry(mg.dest_scene_key.clone())
                .or_default()
                .push(mg.source_scene_key.clone());
            *indeg.entry(mg.source_scene_key.clone()).or_insert(0) += 1;
        }
    }

    let mut q: VecDeque<String> = keys
        .iter()
        .filter(|k| indeg.get(*k).copied().unwrap_or(0) == 0)
        .cloned()
        .collect();
    let mut ordered = Vec::with_capacity(keys.len());
    while let Some(u) = q.pop_front() {
        ordered.push(u.clone());
        if let Some(nbrs) = adj.get(&u) {
            let mut nexts = nbrs.clone();
            nexts.sort();
            for v in nexts {
                if let Some(d) = indeg.get_mut(&v) {
                    *d = d.saturating_sub(1);
                    if *d == 0 {
                        q.push_back(v);
                    }
                }
            }
        }
    }

    let ordered_set: HashSet<String> = ordered.iter().cloned().collect();
    let mut cyclic = Vec::new();
    for &mg in move_groups {
        if !ordered_set.contains(&mg.source_scene_key) || !ordered_set.contains(&mg.dest_scene_key)
        {
            cyclic.push(mg);
        }
    }
    for k in keys {
        if !ordered_set.contains(&k) {
            ordered.push(k);
        }
    }
    (ordered, cyclic)
}
