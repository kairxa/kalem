use std::collections::{HashMap, HashSet};
use std::time::Instant;

use super::align::{
    ParaAlign, align_base_to_returned_smart, align_slices_to_map, extract_para_comments,
    norm_para_key,
};
use super::fallback::{
    finish_scene, first_rev_author, first_rev_date, is_consecutive_clean_live_pair,
    is_whole_para_rev, live_is_reversible, para_has_non_baseline_revs, push_conflict_card,
    push_footnote_advisories, tail_chars, whole_para_move_meta,
};
use super::hunks::{
    apply_tracked_preview_mapped, collect_word_diff_hunks, extract_tracked_runs,
    extract_untracked_hunks, map_residual_range_to_base, snippet_after, snippet_before,
};
use super::{
    CommentTarget, LiveSceneSnap, MAX_REVIEW_HUNKS, PER_SCENE_DIFF_BUDGET, SessionBlockMap,
    SessionChange, SessionChangeOp, SessionScene,
};
use crate::Result;
use crate::export::docx_manifest::{DocxManifestScene, parse_md_top_blocks};
use crate::model::{
    DocxApplyMode, DocxChangeItem, DocxChangeKind, DocxReviewScene, DocxSceneMatch,
};
use crate::ooxml::md::{RenderMode, render_paragraph_budgeted};
use crate::ooxml::{DocxPara, DocxRevKind, OutputBudget, ParsedDocx};

#[allow(clippy::too_many_arguments)]
pub(super) fn analyze_manifest_scene(
    ms: &DocxManifestScene,
    live: &LiveSceneSnap,
    paras: &[&DocxPara],
    parsed: &ParsedDocx,
    match_kind: DocxSceneMatch,
    project_mismatch: bool,
    footnote_edits: &[(String, String, String)],
    deadline: Instant,
    total_hunks: &mut usize,
    budget: &mut OutputBudget,
) -> Result<(DocxReviewScene, SessionScene)> {
    let scene_deadline = deadline.min(Instant::now() + PER_SCENE_DIFF_BUDGET);
    let live_changed = live.body != ms.base_body;
    let live_md_blocks = parse_md_top_blocks(&live.body);

    let base_norm_owned: Vec<String> = ms.blocks.iter().map(|b| norm_para_key(&b.text)).collect();
    let base_norm_refs: Vec<&str> = base_norm_owned.iter().map(String::as_str).collect();

    let live_raw_slices: Vec<&str> = live_md_blocks
        .iter()
        .map(|lb| live.body.get(lb.range.0..lb.range.1).unwrap_or_default())
        .collect();
    let live_norm_owned: Vec<String> = live_raw_slices.iter().map(|s| norm_para_key(s)).collect();
    let live_norm_refs: Vec<&str> = live_norm_owned.iter().map(String::as_str).collect();

    let base_to_live = if live_changed {
        align_slices_to_map(&base_norm_refs, &live_norm_refs, scene_deadline)
    } else {
        (0..ms.blocks.len()).map(|i| Some((i, false))).collect()
    };

    let mut block_maps: Vec<SessionBlockMap> = Vec::with_capacity(ms.blocks.len());
    for (idx, mb) in ms.blocks.iter().enumerate() {
        let (live_block_index, live_range, live_text, ambiguous_live) = if !live_changed {
            let txt = mb
                .md_byte_range
                .and_then(|(s, e)| live.body.get(s..e))
                .unwrap_or(&mb.text)
                .to_string();
            (Some(idx), mb.md_byte_range, txt, false)
        } else if let Some((li, amb)) = base_to_live.get(idx).copied().flatten()
            && let Some(lb) = live_md_blocks.get(li)
        {
            let txt = live
                .body
                .get(lb.range.0..lb.range.1)
                .unwrap_or_default()
                .to_string();
            (Some(li), Some(lb.range), txt, amb)
        } else {
            (None, None, String::new(), true)
        };
        let exact_raw = live_range
            .and_then(|(s, e)| live.body.get(s..e))
            .is_some_and(|raw| raw == mb.text);
        let live_rev = exact_raw || (!live_text.is_empty() && live_is_reversible(&live_text));
        block_maps.push(SessionBlockMap {
            live_block_index,
            live_range,
            live_text,
            base_text: mb.text.clone(),
            reversible_prose: mb.reversible_prose && !ambiguous_live && live_rev,
        });
    }

    let can_apply_direct = match_kind == DocxSceneMatch::Anchored && !project_mismatch;
    let default_mode = if can_apply_direct && !live_changed {
        DocxApplyMode::ApplyDirect
    } else {
        DocxApplyMode::ImportAsCriticMarkup
    };

    let mut ui_changes = Vec::new();
    let mut sess_changes = HashMap::new();
    let mut valid_ids = HashSet::new();
    let mut has_conflicts = false;
    let mut hunks_used = *total_hunks;
    let mut remaining_hunks = MAX_REVIEW_HUNKS.saturating_sub(*total_hunks);
    let mut next_id = || -> (String, usize) {
        hunks_used += 1;
        (format!("{}-c{}", live.id, hunks_used), hunks_used)
    };

    let mut baseline_comment_bag: Vec<String> = ms
        .baseline_comments
        .iter()
        .map(|c| c.text.clone())
        .collect();
    let mut baseline_mark_bag: Vec<(String, String)> = ms
        .baseline_changes
        .iter()
        .map(|m| (m.kind.clone(), m.text.clone()))
        .collect();
    let mut seen_scene_comments: HashSet<String> = HashSet::new();

    let empty_img = HashMap::new();
    let mut used_notes = Vec::new();
    let mut warns = Vec::new();

    let mut ret_accepted: Vec<String> = Vec::with_capacity(paras.len());
    let mut ret_rejected: Vec<String> = Vec::with_capacity(paras.len());
    for para in paras {
        ret_accepted.push(render_paragraph_budgeted(
            para,
            RenderMode::Accepted,
            &parsed.comments,
            &empty_img,
            &mut used_notes,
            &mut warns,
            budget,
        )?);
        ret_rejected.push(render_paragraph_budgeted(
            para,
            RenderMode::Rejected,
            &parsed.comments,
            &empty_img,
            &mut used_notes,
            &mut warns,
            budget,
        )?);
    }

    if paras.is_empty() && match_kind == DocxSceneMatch::AnchorLost {
        drop(next_id);
        *total_hunks = hunks_used;
        return Ok(finish_scene(
            live,
            &ms.title,
            match_kind,
            default_mode,
            can_apply_direct,
            live_changed,
            false,
            ui_changes,
            block_maps,
            sess_changes,
            valid_ids,
        ));
    }

    let ret_acc_norm: Vec<String> = ret_accepted.iter().map(|s| norm_para_key(s)).collect();
    let ret_acc_refs: Vec<&str> = ret_acc_norm.iter().map(String::as_str).collect();
    let ret_rej_norm: Vec<String> = ret_rejected.iter().map(|s| norm_para_key(s)).collect();
    let ret_rej_refs: Vec<&str> = ret_rej_norm.iter().map(String::as_str).collect();
    let alignment = align_base_to_returned_smart(
        &base_norm_refs,
        &ret_rej_refs,
        &ret_acc_refs,
        paras,
        scene_deadline,
    );

    let mut skip_ret: HashSet<usize> = HashSet::new();
    let mut skip_base: HashSet<usize> = HashSet::new();

    for (op_idx, op) in alignment.iter().enumerate() {
        if remaining_hunks == 0 {
            break;
        }
        match *op {
            ParaAlign::Pair {
                base: b_idx,
                ret: r_idx,
                ambiguous,
            } => {
                if skip_ret.contains(&r_idx) || skip_base.contains(&b_idx) {
                    continue;
                }
                let para = paras[r_idx];
                let bm = &block_maps[b_idx];
                let live_deleted = bm.live_range.is_none();
                let lossy = !bm.reversible_prose || para.from_table || ambiguous;
                let lossy_reason = if para.from_table || ambiguous {
                    Some("lossy_table_or_ambiguous")
                } else if !bm.reversible_prose {
                    Some("lossy_complex_markdown")
                } else {
                    None
                };
                let base_text = bm.base_text.as_str();
                let live_text = bm.live_text.as_str();
                let para_live_changed =
                    live_deleted || (live_changed && live_text.trim() != base_text.trim());
                let returned_text = ret_accepted[r_idx].as_str();

                extract_para_comments(
                    para,
                    CommentTarget::Para(b_idx),
                    Some(base_text),
                    live_deleted,
                    parsed,
                    &mut baseline_comment_bag,
                    &mut seen_scene_comments,
                    match_kind,
                    project_mismatch,
                    &mut remaining_hunks,
                    budget,
                    &mut next_id,
                    &mut ui_changes,
                    &mut sess_changes,
                    &mut valid_ids,
                )?;
                if remaining_hunks == 0 {
                    break;
                }

                if para_live_changed {
                    let has_tracked = para_has_non_baseline_revs(para, &baseline_mark_bag)
                        || para.ppr_rev.is_some();
                    if has_tracked || returned_text.trim() != base_text.trim() {
                        let editor_text = if let Some(ppr) = &para.ppr_rev
                            && ppr.kind == DocxRevKind::Insert
                            && r_idx + 1 < paras.len()
                        {
                            skip_ret.insert(r_idx + 1);
                            format!("{returned_text}\n\n{}", ret_accepted[r_idx + 1])
                        } else {
                            returned_text.to_string()
                        };
                        push_conflict_card(
                            b_idx,
                            base_text,
                            live_text,
                            editor_text,
                            first_rev_author(para),
                            first_rev_date(para),
                            lossy || live_deleted,
                            live_deleted,
                            &mut remaining_hunks,
                            budget,
                            &mut next_id,
                            &mut ui_changes,
                            &mut sess_changes,
                            &mut valid_ids,
                        )?;
                        has_conflicts = true;
                    }
                    continue;
                }

                if returned_text.trim().is_empty() && !base_text.trim().is_empty() {
                    if let Some((mg, author, date)) =
                        whole_para_move_meta(para, DocxRevKind::MoveFrom)
                    {
                        budget.charge(base_text.len() * 2 + 64)?;
                        let (cid, doc_order) = next_id();
                        remaining_hunks = remaining_hunks.saturating_sub(1);
                        let advisory = lossy;
                        let default_included = !advisory
                            && can_apply_direct
                            && default_mode == DocxApplyMode::ApplyDirect;
                        ui_changes.push(DocxChangeItem {
                            id: cid.clone(),
                            kind: DocxChangeKind::Move,
                            author,
                            date,
                            before: Some(base_text.to_string()),
                            after: None,
                            base: None,
                            live: None,
                            context_before: String::new(),
                            context_after: String::new(),
                            replies: Vec::new(),
                            move_group: Some(mg.clone()),
                            move_peer_scene_id: None,
                            move_peer_scene_title: None,
                            lossy,
                            structural: true,
                            advisory_only: advisory,
                            default_included,
                            reason: Some(if lossy {
                                lossy_reason.unwrap_or("lossy_complex_markdown").into()
                            } else {
                                "direct_only".into()
                            }),
                        });
                        valid_ids.insert(cid.clone());
                        sess_changes.insert(
                            cid.clone(),
                            SessionChange {
                                id: cid,
                                doc_order,
                                kind: DocxChangeKind::Move,
                                lossy,
                                structural: true,
                                advisory_only: advisory,
                                move_group: Some(mg.clone()),
                                op: SessionChangeOp::MoveOut {
                                    para_idx: b_idx,
                                    byte_start: 0,
                                    byte_end: base_text.len(),
                                    whole_para: true,
                                    text: base_text.to_string(),
                                    move_group: mg,
                                },
                            },
                        );
                        continue;
                    }
                    if is_whole_para_rev(para, DocxRevKind::Delete) {
                        budget.charge(base_text.len() + 64)?;
                        let (cid, doc_order) = next_id();
                        remaining_hunks = remaining_hunks.saturating_sub(1);
                        let default_included = can_apply_direct
                            && default_mode == DocxApplyMode::ApplyDirect
                            && !lossy;
                        ui_changes.push(DocxChangeItem {
                            id: cid.clone(),
                            kind: DocxChangeKind::ParagraphDelete,
                            author: first_rev_author(para),
                            date: first_rev_date(para),
                            before: Some(base_text.to_string()),
                            after: None,
                            base: None,
                            live: None,
                            context_before: String::new(),
                            context_after: String::new(),
                            replies: Vec::new(),
                            move_group: None,
                            move_peer_scene_id: None,
                            move_peer_scene_title: None,
                            lossy,
                            structural: true,
                            advisory_only: false,
                            default_included,
                            reason: Some(if lossy {
                                lossy_reason.unwrap_or("lossy_complex_markdown").into()
                            } else {
                                "direct_only".into()
                            }),
                        });
                        valid_ids.insert(cid.clone());
                        sess_changes.insert(
                            cid.clone(),
                            SessionChange {
                                id: cid,
                                doc_order,
                                kind: DocxChangeKind::ParagraphDelete,
                                lossy,
                                structural: true,
                                advisory_only: false,
                                move_group: None,
                                op: SessionChangeOp::ParagraphDelete { para_idx: b_idx },
                            },
                        );
                        continue;
                    }
                }

                if let Some(ppr) = &para.ppr_rev
                    && r_idx + 1 < paras.len()
                {
                    let next_rendered = ret_accepted[r_idx + 1].as_str();
                    match ppr.kind {
                        DocxRevKind::Insert => {
                            skip_ret.insert(r_idx + 1);
                            extract_para_comments(
                                paras[r_idx + 1],
                                CommentTarget::Para(b_idx),
                                None,
                                live_deleted,
                                parsed,
                                &mut baseline_comment_bag,
                                &mut seen_scene_comments,
                                match_kind,
                                project_mismatch,
                                &mut remaining_hunks,
                                budget,
                                &mut next_id,
                                &mut ui_changes,
                                &mut sess_changes,
                                &mut valid_ids,
                            )?;
                            if remaining_hunks == 0 {
                                break;
                            }
                            budget.charge(
                                base_text.len() + returned_text.len() + next_rendered.len() + 64,
                            )?;
                            let (cid, doc_order) = next_id();
                            remaining_hunks = remaining_hunks.saturating_sub(1);
                            let default_included = can_apply_direct
                                && default_mode == DocxApplyMode::ApplyDirect
                                && !lossy;
                            ui_changes.push(DocxChangeItem {
                                id: cid.clone(),
                                kind: DocxChangeKind::ParagraphSplit,
                                author: ppr.author.clone(),
                                date: ppr.date.clone(),
                                before: Some(base_text.to_string()),
                                after: Some(format!("{returned_text}\n\n{next_rendered}")),
                                base: None,
                                live: None,
                                context_before: String::new(),
                                context_after: String::new(),
                                replies: Vec::new(),
                                move_group: None,
                                move_peer_scene_id: None,
                                move_peer_scene_title: None,
                                lossy,
                                structural: true,
                                advisory_only: false,
                                default_included,
                                reason: Some(if lossy {
                                    lossy_reason.unwrap_or("lossy_complex_markdown").into()
                                } else {
                                    "direct_only".into()
                                }),
                            });
                            valid_ids.insert(cid.clone());
                            sess_changes.insert(
                                cid.clone(),
                                SessionChange {
                                    id: cid,
                                    doc_order,
                                    kind: DocxChangeKind::ParagraphSplit,
                                    lossy,
                                    structural: true,
                                    advisory_only: false,
                                    move_group: None,
                                    op: SessionChangeOp::ParagraphSplit {
                                        para_idx: b_idx,
                                        parts: vec![
                                            returned_text.to_string(),
                                            next_rendered.to_string(),
                                        ],
                                    },
                                },
                            );
                            continue;
                        }
                        DocxRevKind::Delete
                            if b_idx + 1 < block_maps.len()
                                && alignment.get(op_idx + 1).is_some_and(|next| {
                                    matches!(
                                        next,
                                        ParaAlign::Pair { base, ret, .. }
                                            if *base == b_idx + 1 && *ret == r_idx + 1
                                    )
                                })
                                && !matches!(
                                    paras[r_idx + 1].ppr_rev.as_ref().map(|r| r.kind),
                                    Some(DocxRevKind::Insert)
                                ) =>
                        {
                            let next_bm = &block_maps[b_idx + 1];
                            let next_deleted = next_bm.live_range.is_none();
                            let next_live_changed = next_deleted
                                || (live_changed
                                    && next_bm.live_text.trim() != next_bm.base_text.trim());
                            let consecutive_clean =
                                is_consecutive_clean_live_pair(&live.body, bm, next_bm);
                            skip_base.insert(b_idx + 1);
                            skip_ret.insert(r_idx + 1);
                            extract_para_comments(
                                paras[r_idx + 1],
                                CommentTarget::Para(b_idx),
                                None,
                                live_deleted,
                                parsed,
                                &mut baseline_comment_bag,
                                &mut seen_scene_comments,
                                match_kind,
                                project_mismatch,
                                &mut remaining_hunks,
                                budget,
                                &mut next_id,
                                &mut ui_changes,
                                &mut sess_changes,
                                &mut valid_ids,
                            )?;
                            if remaining_hunks == 0 {
                                break;
                            }
                            let merged = format!("{returned_text} {next_rendered}")
                                .trim()
                                .to_string();
                            if next_live_changed || !consecutive_clean {
                                has_conflicts = true;
                                push_conflict_card(
                                    b_idx,
                                    &format!("{}\n\n{}", base_text, next_bm.base_text),
                                    &format!("{}\n\n{}", live_text, next_bm.live_text),
                                    merged,
                                    ppr.author.clone(),
                                    ppr.date.clone(),
                                    true,
                                    true,
                                    &mut remaining_hunks,
                                    budget,
                                    &mut next_id,
                                    &mut ui_changes,
                                    &mut sess_changes,
                                    &mut valid_ids,
                                )?;
                                continue;
                            }
                            let merge_lossy = lossy || !next_bm.reversible_prose;
                            budget.charge(
                                base_text.len() + next_bm.base_text.len() + merged.len() + 64,
                            )?;
                            let (cid, doc_order) = next_id();
                            remaining_hunks = remaining_hunks.saturating_sub(1);
                            let default_included = can_apply_direct
                                && default_mode == DocxApplyMode::ApplyDirect
                                && !merge_lossy;
                            ui_changes.push(DocxChangeItem {
                                id: cid.clone(),
                                kind: DocxChangeKind::ParagraphMerge,
                                author: ppr.author.clone(),
                                date: ppr.date.clone(),
                                before: Some(format!("{}\n\n{}", base_text, next_bm.base_text)),
                                after: Some(merged.clone()),
                                base: None,
                                live: None,
                                context_before: String::new(),
                                context_after: String::new(),
                                replies: Vec::new(),
                                move_group: None,
                                move_peer_scene_id: None,
                                move_peer_scene_title: None,
                                lossy: merge_lossy,
                                structural: true,
                                advisory_only: false,
                                default_included,
                                reason: Some(if merge_lossy {
                                    lossy_reason.unwrap_or("lossy_complex_markdown").into()
                                } else {
                                    "direct_only".into()
                                }),
                            });
                            valid_ids.insert(cid.clone());
                            sess_changes.insert(
                                cid.clone(),
                                SessionChange {
                                    id: cid,
                                    doc_order,
                                    kind: DocxChangeKind::ParagraphMerge,
                                    lossy: merge_lossy,
                                    structural: true,
                                    advisory_only: false,
                                    move_group: None,
                                    op: SessionChangeOp::ParagraphMerge {
                                        para_idx: b_idx,
                                        end_para_idx: b_idx + 1,
                                        merged_text: merged,
                                    },
                                },
                            );
                            continue;
                        }
                        _ => {}
                    }
                }

                let start_len = ui_changes.len();
                let tracked_ops = extract_tracked_runs(
                    para,
                    b_idx,
                    base_text,
                    lossy,
                    lossy_reason,
                    match_kind,
                    project_mismatch,
                    default_mode,
                    &mut baseline_mark_bag,
                    &mut remaining_hunks,
                    budget,
                    &mut next_id,
                    &mut ui_changes,
                    &mut sess_changes,
                    &mut valid_ids,
                )?;

                let mapped = apply_tracked_preview_mapped(base_text, &tracked_ops);
                let has_residual = norm_para_key(&mapped.text) != norm_para_key(returned_text);

                if has_residual && remaining_hunks > 0 && Instant::now() < scene_deadline {
                    if tracked_ops.is_empty() {
                        extract_untracked_hunks(
                            base_text,
                            returned_text,
                            b_idx,
                            lossy,
                            lossy_reason,
                            match_kind,
                            project_mismatch,
                            scene_deadline,
                            &mut remaining_hunks,
                            budget,
                            &mut next_id,
                            &mut ui_changes,
                            &mut sess_changes,
                            &mut valid_ids,
                        )?;
                    } else {
                        let residual_hunks =
                            collect_word_diff_hunks(&mapped.text, returned_text, scene_deadline);
                        let mut translated: Vec<(usize, usize, String, String)> = Vec::new();
                        let mut collided = false;
                        for (rs, re, old_t, new_t) in residual_hunks {
                            if let Some((bs, be)) = map_residual_range_to_base(&mapped, rs, re)
                                && base_text.get(bs..be) == Some(old_t.as_str())
                            {
                                translated.push((bs, be, old_t, new_t));
                            } else {
                                collided = true;
                                break;
                            }
                        }
                        if collided {
                            let removed: Vec<String> = ui_changes[start_len..]
                                .iter()
                                .map(|c| c.id.clone())
                                .collect();
                            for rid in &removed {
                                sess_changes.remove(rid);
                                valid_ids.remove(rid);
                            }
                            ui_changes.truncate(start_len);
                            remaining_hunks = remaining_hunks.saturating_add(removed.len());
                            has_conflicts = true;
                            push_conflict_card(
                                b_idx,
                                base_text,
                                live_text,
                                returned_text.to_string(),
                                first_rev_author(para),
                                first_rev_date(para),
                                true,
                                false,
                                &mut remaining_hunks,
                                budget,
                                &mut next_id,
                                &mut ui_changes,
                                &mut sess_changes,
                                &mut valid_ids,
                            )?;
                        } else {
                            for (bs, be, old_t, new_t) in translated {
                                if remaining_hunks == 0 {
                                    break;
                                }
                                budget.charge(old_t.len() + new_t.len() + 64)?;
                                let (cid, doc_order) = next_id();
                                remaining_hunks = remaining_hunks.saturating_sub(1);
                                let default_included = !project_mismatch
                                    && match_kind == DocxSceneMatch::Anchored
                                    && !lossy;
                                ui_changes.push(DocxChangeItem {
                                    id: cid.clone(),
                                    kind: DocxChangeKind::UntrackedEdit,
                                    author: None,
                                    date: None,
                                    before: (!old_t.is_empty()).then_some(old_t.clone()),
                                    after: (!new_t.is_empty()).then_some(new_t.clone()),
                                    base: None,
                                    live: None,
                                    context_before: snippet_before(base_text, bs),
                                    context_after: snippet_after(base_text, be),
                                    replies: Vec::new(),
                                    move_group: None,
                                    move_peer_scene_id: None,
                                    move_peer_scene_title: None,
                                    lossy,
                                    structural: false,
                                    advisory_only: false,
                                    default_included,
                                    reason: lossy.then(|| {
                                        lossy_reason.unwrap_or("lossy_complex_markdown").into()
                                    }),
                                });
                                valid_ids.insert(cid.clone());
                                sess_changes.insert(
                                    cid.clone(),
                                    SessionChange {
                                        id: cid,
                                        doc_order,
                                        kind: DocxChangeKind::UntrackedEdit,
                                        lossy,
                                        structural: false,
                                        advisory_only: false,
                                        move_group: None,
                                        op: SessionChangeOp::InlineReplace {
                                            para_idx: b_idx,
                                            byte_start: bs,
                                            byte_end: be,
                                            old_text: old_t,
                                            new_text: new_t,
                                        },
                                    },
                                );
                            }
                        }
                    }
                }
            }
            ParaAlign::Insert {
                after_base,
                ret: r_idx,
            } => {
                if skip_ret.contains(&r_idx) {
                    continue;
                }
                let text = ret_accepted[r_idx].trim();
                if text.is_empty() {
                    continue;
                }
                let para = paras[r_idx];
                let anchor_deleted = after_base
                    .and_then(|bi| block_maps.get(bi))
                    .is_some_and(|b| b.live_range.is_none());
                let resolved_after = after_base.and_then(|bi| {
                    (0..=bi)
                        .rev()
                        .find(|&idx| block_maps.get(idx).and_then(|b| b.live_range).is_some())
                });

                if let Some((mg, author, date)) = whole_para_move_meta(para, DocxRevKind::MoveTo) {
                    budget.charge(text.len() * 2 + 64)?;
                    let (cid, doc_order) = next_id();
                    remaining_hunks = remaining_hunks.saturating_sub(1);
                    let lossy = para.from_table;
                    let advisory = lossy || anchor_deleted;
                    let default_included = !advisory
                        && can_apply_direct
                        && default_mode == DocxApplyMode::ApplyDirect
                        && !live_changed;
                    ui_changes.push(DocxChangeItem {
                        id: cid.clone(),
                        kind: DocxChangeKind::Move,
                        author,
                        date,
                        before: None,
                        after: Some(text.to_string()),
                        base: None,
                        live: None,
                        context_before: resolved_after
                            .and_then(|bi| block_maps.get(bi))
                            .map(|b| tail_chars(&b.base_text, 36))
                            .unwrap_or_default(),
                        context_after: String::new(),
                        replies: Vec::new(),
                        move_group: Some(mg.clone()),
                        move_peer_scene_id: None,
                        move_peer_scene_title: None,
                        lossy,
                        structural: true,
                        advisory_only: advisory,
                        default_included,
                        reason: Some(if anchor_deleted {
                            "paragraph_deleted_locally".into()
                        } else if lossy {
                            "lossy_table_or_ambiguous".into()
                        } else {
                            "direct_only".into()
                        }),
                    });
                    valid_ids.insert(cid.clone());
                    sess_changes.insert(
                        cid.clone(),
                        SessionChange {
                            id: cid.clone(),
                            doc_order,
                            kind: DocxChangeKind::Move,
                            lossy,
                            structural: true,
                            advisory_only: advisory,
                            move_group: Some(mg.clone()),
                            op: SessionChangeOp::MoveIn {
                                para_idx: None,
                                after_para_idx: resolved_after,
                                byte_offset: 0,
                                whole_para: true,
                                text: text.to_string(),
                                move_group: mg,
                            },
                        },
                    );
                    if remaining_hunks > 0 {
                        extract_para_comments(
                            para,
                            CommentTarget::Insert(cid),
                            None,
                            advisory,
                            parsed,
                            &mut baseline_comment_bag,
                            &mut seen_scene_comments,
                            match_kind,
                            project_mismatch,
                            &mut remaining_hunks,
                            budget,
                            &mut next_id,
                            &mut ui_changes,
                            &mut sess_changes,
                            &mut valid_ids,
                        )?;
                    }
                    continue;
                }

                budget.charge(text.len() + 64)?;
                let (cid, doc_order) = next_id();
                remaining_hunks = remaining_hunks.saturating_sub(1);
                let lossy = para.from_table;
                let advisory = anchor_deleted;
                let default_included = !advisory
                    && can_apply_direct
                    && default_mode == DocxApplyMode::ApplyDirect
                    && !lossy
                    && !live_changed;
                ui_changes.push(DocxChangeItem {
                    id: cid.clone(),
                    kind: DocxChangeKind::ParagraphInsert,
                    author: first_rev_author(para),
                    date: first_rev_date(para),
                    before: None,
                    after: Some(text.to_string()),
                    base: None,
                    live: None,
                    context_before: after_base
                        .and_then(|bi| block_maps.get(bi))
                        .map(|b| tail_chars(&b.base_text, 36))
                        .unwrap_or_default(),
                    context_after: String::new(),
                    replies: Vec::new(),
                    move_group: None,
                    move_peer_scene_id: None,
                    move_peer_scene_title: None,
                    lossy,
                    structural: true,
                    advisory_only: advisory,
                    default_included,
                    reason: Some(if anchor_deleted {
                        "paragraph_deleted_locally".into()
                    } else if lossy {
                        "lossy_table_or_ambiguous".into()
                    } else {
                        "direct_only".into()
                    }),
                });
                valid_ids.insert(cid.clone());
                sess_changes.insert(
                    cid.clone(),
                    SessionChange {
                        id: cid.clone(),
                        doc_order,
                        kind: DocxChangeKind::ParagraphInsert,
                        lossy,
                        structural: true,
                        advisory_only: advisory,
                        move_group: None,
                        op: if advisory {
                            SessionChangeOp::Advisory
                        } else {
                            SessionChangeOp::ParagraphInsert {
                                after_para_idx: resolved_after,
                                text: text.to_string(),
                            }
                        },
                    },
                );
                if remaining_hunks > 0 {
                    extract_para_comments(
                        para,
                        CommentTarget::Insert(cid),
                        None,
                        advisory,
                        parsed,
                        &mut baseline_comment_bag,
                        &mut seen_scene_comments,
                        match_kind,
                        project_mismatch,
                        &mut remaining_hunks,
                        budget,
                        &mut next_id,
                        &mut ui_changes,
                        &mut sess_changes,
                        &mut valid_ids,
                    )?;
                }
            }
            ParaAlign::Delete { base: b_idx } => {
                if skip_base.contains(&b_idx) {
                    continue;
                }
                let bm = &block_maps[b_idx];
                if bm.base_text.trim().is_empty() {
                    continue;
                }
                let live_deleted = bm.live_range.is_none();
                let para_live_changed =
                    live_deleted || (live_changed && bm.live_text.trim() != bm.base_text.trim());
                let lossy = !bm.reversible_prose;
                budget.charge(bm.base_text.len() + 64)?;
                let (cid, doc_order) = next_id();
                remaining_hunks = remaining_hunks.saturating_sub(1);
                let advisory = live_deleted;
                let default_included = !advisory
                    && can_apply_direct
                    && default_mode == DocxApplyMode::ApplyDirect
                    && !lossy
                    && !para_live_changed;
                ui_changes.push(DocxChangeItem {
                    id: cid.clone(),
                    kind: DocxChangeKind::ParagraphDelete,
                    author: None,
                    date: None,
                    before: Some(bm.base_text.clone()),
                    after: None,
                    base: para_live_changed.then(|| bm.base_text.clone()),
                    live: para_live_changed.then(|| bm.live_text.clone()),
                    context_before: String::new(),
                    context_after: String::new(),
                    replies: Vec::new(),
                    move_group: None,
                    move_peer_scene_id: None,
                    move_peer_scene_title: None,
                    lossy,
                    structural: true,
                    advisory_only: advisory,
                    default_included,
                    reason: Some(if live_deleted {
                        "paragraph_deleted_locally".into()
                    } else if para_live_changed {
                        "conflict_both_edited".into()
                    } else if lossy {
                        "lossy_complex_markdown".into()
                    } else {
                        "direct_only".into()
                    }),
                });
                valid_ids.insert(cid.clone());
                sess_changes.insert(
                    cid.clone(),
                    SessionChange {
                        id: cid,
                        doc_order,
                        kind: DocxChangeKind::ParagraphDelete,
                        lossy,
                        structural: true,
                        advisory_only: advisory,
                        move_group: None,
                        op: if advisory {
                            SessionChangeOp::Advisory
                        } else {
                            SessionChangeOp::ParagraphDelete { para_idx: b_idx }
                        },
                    },
                );
            }
        }
    }

    push_footnote_advisories(
        footnote_edits,
        &live.body,
        &ms.base_body,
        &mut remaining_hunks,
        budget,
        &mut next_id,
        &mut ui_changes,
        &mut sess_changes,
        &mut valid_ids,
    )?;

    drop(next_id);
    *total_hunks = hunks_used;
    Ok(finish_scene(
        live,
        &ms.title,
        match_kind,
        default_mode,
        can_apply_direct,
        live_changed,
        has_conflicts,
        ui_changes,
        block_maps,
        sess_changes,
        valid_ids,
    ))
}
