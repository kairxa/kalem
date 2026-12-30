use std::collections::{HashMap, HashSet};
use std::time::Instant;

use super::align::{ParaAlign, align_base_to_returned_smart, extract_para_comments, norm_para_key};
use super::hunks::{
    apply_tracked_preview_mapped, collect_word_diff_hunks, extract_tracked_runs,
    extract_untracked_hunks, map_residual_range_to_base, snippet_after, snippet_before,
};
use super::{
    CommentTarget, LiveSceneSnap, MAX_REVIEW_HUNKS, PER_SCENE_DIFF_BUDGET, SessionBlockMap,
    SessionChange, SessionChangeOp, SessionScene,
};
use crate::Result;
use crate::export::docx_manifest::parse_md_top_blocks;
use crate::model::{
    DocxApplyMode, DocxChangeItem, DocxChangeKind, DocxReviewScene, DocxSceneMatch,
};
use crate::ooxml::md::{RenderMode, render_paragraph_budgeted};
use crate::ooxml::{DocxInline, DocxPara, DocxRevKind, OutputBudget, ParsedDocx};

#[allow(clippy::too_many_arguments)]
pub(super) fn push_conflict_card(
    b_idx: usize,
    base_text: &str,
    live_text: &str,
    editor_text: String,
    author: Option<String>,
    date: Option<String>,
    lossy: bool,
    advisory_only: bool,
    remaining_hunks: &mut usize,
    budget: &mut OutputBudget,
    next_id: &mut impl FnMut() -> (String, usize),
    ui_changes: &mut Vec<DocxChangeItem>,
    sess_changes: &mut HashMap<String, SessionChange>,
    valid_ids: &mut HashSet<String>,
) -> Result<()> {
    if *remaining_hunks == 0 {
        return Ok(());
    }
    budget.charge(base_text.len() + live_text.len() + editor_text.len() + 64)?;
    let (cid, doc_order) = next_id();
    *remaining_hunks = remaining_hunks.saturating_sub(1);
    ui_changes.push(DocxChangeItem {
        id: cid.clone(),
        kind: DocxChangeKind::Conflict,
        author,
        date,
        before: Some(live_text.to_string()),
        after: Some(editor_text.clone()),
        base: Some(base_text.to_string()),
        live: Some(live_text.to_string()),
        context_before: String::new(),
        context_after: String::new(),
        replies: Vec::new(),
        move_group: None,
        move_peer_scene_id: None,
        move_peer_scene_title: None,
        lossy,
        structural: false,
        advisory_only,
        default_included: false,
        reason: Some("conflict_both_edited".into()),
    });
    valid_ids.insert(cid.clone());
    sess_changes.insert(
        cid.clone(),
        SessionChange {
            id: cid,
            doc_order,
            kind: DocxChangeKind::Conflict,
            lossy,
            structural: false,
            advisory_only,
            move_group: None,
            op: if advisory_only {
                SessionChangeOp::Advisory
            } else {
                SessionChangeOp::ConflictTakeEditor {
                    para_idx: b_idx,
                    editor_text,
                }
            },
        },
    );
    Ok(())
}

pub(super) fn live_is_reversible(live_text: &str) -> bool {
    let trimmed = live_text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if parse_md_top_blocks(trimmed).len() != 1 {
        return false;
    }
    if trimmed.starts_with('#')
        || trimmed.starts_with('>')
        || trimmed.starts_with("- ")
        || trimmed.starts_with("* ")
        || trimmed.starts_with("+ ")
        || trimmed.starts_with("```")
        || trimmed.starts_with("~~~")
    {
        return false;
    }
    if let Some((num, _)) = trimmed.split_once(". ")
        && !num.is_empty()
        && num.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    !(trimmed.contains("[^")
        || trimmed.contains("](")
        || trimmed.contains("![")
        || trimmed.contains('`')
        || trimmed.contains('\\')
        || trimmed.contains("{++")
        || trimmed.contains("{--")
        || trimmed.contains("{~~")
        || trimmed.contains("{>>")
        || trimmed.contains("{==")
        || !crate::furigana::spans(trimmed).is_empty())
}

pub(super) fn para_has_ruby(para: Option<&DocxPara>, live_text: &str, base_text: &str) -> bool {
    para.is_some_and(|p| {
        p.inlines
            .iter()
            .any(|i| matches!(i, DocxInline::Ruby { .. }))
    }) || !crate::furigana::spans(live_text).is_empty()
        || !crate::furigana::spans(base_text).is_empty()
}

pub(super) fn enforce_ruby_advisory(
    start_idx: usize,
    ui_changes: &mut [DocxChangeItem],
    sess_changes: &mut HashMap<String, SessionChange>,
) {
    for item in &mut ui_changes[start_idx..] {
        item.lossy = true;
        item.advisory_only = true;
        item.default_included = false;
        item.reason = Some("lossy_ruby".into());
        if let Some(sc) = sess_changes.get_mut(&item.id) {
            sc.lossy = true;
            sc.advisory_only = true;
            sc.op = SessionChangeOp::Advisory;
        }
    }
}

pub(super) fn is_consecutive_clean_live_pair(
    live_body: &str,
    first: &SessionBlockMap,
    second: &SessionBlockMap,
) -> bool {
    let (Some(li1), Some(li2)) = (first.live_block_index, second.live_block_index) else {
        return false;
    };
    if li2 != li1 + 1 {
        return false;
    }
    let (Some((_, end1)), Some((start2, _))) = (first.live_range, second.live_range) else {
        return false;
    };
    if end1 > start2 || start2 > live_body.len() {
        return false;
    }
    live_body
        .get(end1..start2)
        .is_some_and(|gap| gap.chars().all(|c| c == '\n' || c == '\r'))
}

pub(super) fn whole_para_move_meta(
    para: &DocxPara,
    want: DocxRevKind,
) -> Option<(String, Option<String>, Option<String>)> {
    let mut saw_text = false;
    let mut group: Option<String> = None;
    let mut author = None;
    let mut date = None;
    for inl in &para.inlines {
        let (text, rev) = match inl {
            DocxInline::Text { text, rev, .. } => (text.as_str(), rev),
            DocxInline::Ruby { base, rev, .. } => (base.as_str(), rev),
            _ => continue,
        };
        if text.trim().is_empty() {
            continue;
        }
        saw_text = true;
        let Some(r) = rev else {
            return None;
        };
        if r.kind != want {
            return None;
        }
        if group.is_none() {
            group = Some(
                r.move_name
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("move-{}", r.id)),
            );
            author = r.author.clone();
            date = r.date.clone();
        }
    }
    if !saw_text {
        return None;
    }
    if let Some(ppr) = &para.ppr_rev
        && ppr.kind == want
        && let Some(mn) = ppr.move_name.as_ref().filter(|s| !s.is_empty())
    {
        group = Some(mn.clone());
    }
    group.map(|g| (g, author, date))
}

pub(super) fn is_whole_para_rev(para: &DocxPara, want: DocxRevKind) -> bool {
    let mut saw_text = false;
    for inl in &para.inlines {
        let (text, rev) = match inl {
            DocxInline::Text { text, rev, .. } => (text.as_str(), rev),
            DocxInline::Ruby { base, rev, .. } => (base.as_str(), rev),
            _ => continue,
        };
        if text.trim().is_empty() {
            continue;
        }
        saw_text = true;
        if rev.as_ref().map(|r| r.kind) != Some(want) {
            return false;
        }
    }
    saw_text
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finish_scene(
    live: &LiveSceneSnap,
    source_title: &str,
    match_kind: DocxSceneMatch,
    default_mode: DocxApplyMode,
    can_apply_direct: bool,
    live_changed_since_export: bool,
    has_conflicts: bool,
    changes: Vec<DocxChangeItem>,
    blocks: Vec<SessionBlockMap>,
    sess_changes: HashMap<String, SessionChange>,
    valid_change_ids: HashSet<String>,
) -> (DocxReviewScene, SessionScene) {
    (
        DocxReviewScene {
            key: live.id.clone(),
            scene_id: Some(live.id.clone()),
            title: live.title.clone(),
            source_title: source_title.to_string(),
            match_kind,
            default_mode,
            can_apply_direct,
            live_changed_since_export,
            has_conflicts,
            changes,
            preview_body: None,
        },
        SessionScene {
            key: live.id.clone(),
            scene_id: Some(live.id.clone()),
            title: live.title.clone(),
            path: Some(live.path.clone()),
            expected_file_hash: Some(live.file_hash.clone()),
            match_kind,
            can_apply_direct,
            blocks,
            changes: sess_changes,
            valid_change_ids,
            unmatched_body: None,
        },
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn analyze_fallback_scene(
    live: &LiveSceneSnap,
    source_title: &str,
    paras: &[&DocxPara],
    parsed: &ParsedDocx,
    deadline: Instant,
    total_hunks: &mut usize,
    budget: &mut OutputBudget,
) -> Result<(DocxReviewScene, SessionScene)> {
    let scene_deadline = deadline.min(Instant::now() + PER_SCENE_DIFF_BUDGET);
    let live_blocks = parse_md_top_blocks(&live.body);
    let block_maps: Vec<SessionBlockMap> = live_blocks
        .iter()
        .enumerate()
        .map(|(idx, lb)| {
            let txt = live
                .body
                .get(lb.range.0..lb.range.1)
                .unwrap_or_default()
                .to_string();
            SessionBlockMap {
                live_block_index: Some(idx),
                live_range: Some(lb.range),
                live_text: txt.clone(),
                base_text: txt,
                reversible_prose: false,
            }
        })
        .collect();

    let mut ui_changes = Vec::new();
    let mut sess_changes = HashMap::new();
    let mut valid_ids = HashSet::new();
    let mut has_conflicts = false;
    let mut hunks_used = *total_hunks;
    let mut remaining_hunks = MAX_REVIEW_HUNKS.saturating_sub(*total_hunks);
    let mut next_id = || -> (String, usize) {
        hunks_used += 1;
        (format!("{}-fb{}", live.id, hunks_used), hunks_used)
    };
    let mut empty_baseline_comments = Vec::new();
    let mut empty_baseline_marks = Vec::new();
    let mut seen_scene_comments = HashSet::new();
    let empty_img = HashMap::new();
    let mut used_notes = Vec::new();
    let mut warns = Vec::new();

    let mut ret_accepted = Vec::with_capacity(paras.len());
    let mut ret_rejected = Vec::with_capacity(paras.len());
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

    let live_norm_owned: Vec<String> = block_maps
        .iter()
        .map(|b| norm_para_key(&b.live_text))
        .collect();
    let live_norm_refs: Vec<&str> = live_norm_owned.iter().map(String::as_str).collect();
    let ret_acc_norm: Vec<String> = ret_accepted.iter().map(|s| norm_para_key(s)).collect();
    let ret_acc_refs: Vec<&str> = ret_acc_norm.iter().map(String::as_str).collect();
    let ret_rej_norm: Vec<String> = ret_rejected.iter().map(|s| norm_para_key(s)).collect();
    let ret_rej_refs: Vec<&str> = ret_rej_norm.iter().map(String::as_str).collect();
    let alignment = align_base_to_returned_smart(
        &live_norm_refs,
        &ret_rej_refs,
        &ret_acc_refs,
        paras,
        scene_deadline,
    );

    for op in alignment {
        if remaining_hunks == 0 {
            break;
        }
        match op {
            ParaAlign::Pair {
                base: b_idx,
                ret: r_idx,
                ..
            } => {
                let para = paras[r_idx];
                let live_text = block_maps[b_idx].live_text.as_str();
                let para_ui_start = ui_changes.len();
                let is_ruby = para_has_ruby(Some(para), live_text, live_text);
                extract_para_comments(
                    para,
                    CommentTarget::Para(b_idx),
                    Some(live_text),
                    false,
                    parsed,
                    &mut empty_baseline_comments,
                    &mut seen_scene_comments,
                    DocxSceneMatch::TitleFallback,
                    false,
                    &mut remaining_hunks,
                    budget,
                    &mut next_id,
                    &mut ui_changes,
                    &mut sess_changes,
                    &mut valid_ids,
                )?;
                let start_len = ui_changes.len();
                let tracked = extract_tracked_runs(
                    para,
                    b_idx,
                    live_text,
                    true,
                    Some("lossy_table_or_ambiguous"),
                    DocxSceneMatch::TitleFallback,
                    false,
                    DocxApplyMode::ImportAsCriticMarkup,
                    &mut empty_baseline_marks,
                    &mut remaining_hunks,
                    budget,
                    &mut next_id,
                    &mut ui_changes,
                    &mut sess_changes,
                    &mut valid_ids,
                )?;
                let returned_text = ret_accepted[r_idx].as_str();
                let mapped = apply_tracked_preview_mapped(live_text, &tracked);
                let has_residual = norm_para_key(&mapped.text) != norm_para_key(returned_text);
                if has_residual {
                    if remaining_hunks == 0 {
                        has_conflicts = true;
                    } else if Instant::now() >= scene_deadline {
                        has_conflicts = true;
                        push_conflict_card(
                            b_idx,
                            live_text,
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
                    } else if tracked.is_empty() {
                        extract_untracked_hunks(
                            live_text,
                            returned_text,
                            b_idx,
                            true,
                            Some("lossy_table_or_ambiguous"),
                            DocxSceneMatch::TitleFallback,
                            false,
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
                                && live_text.get(bs..be) == Some(old_t.as_str())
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
                                live_text,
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
                                    has_conflicts = true;
                                    break;
                                }
                                budget.charge(old_t.len() + new_t.len() + 64)?;
                                let (cid, doc_order) = next_id();
                                remaining_hunks = remaining_hunks.saturating_sub(1);
                                ui_changes.push(DocxChangeItem {
                                    id: cid.clone(),
                                    kind: DocxChangeKind::UntrackedEdit,
                                    author: None,
                                    date: None,
                                    before: (!old_t.is_empty()).then_some(old_t.clone()),
                                    after: (!new_t.is_empty()).then_some(new_t.clone()),
                                    base: None,
                                    live: None,
                                    context_before: snippet_before(live_text, bs),
                                    context_after: snippet_after(live_text, be),
                                    replies: Vec::new(),
                                    move_group: None,
                                    move_peer_scene_id: None,
                                    move_peer_scene_title: None,
                                    lossy: true,
                                    structural: false,
                                    advisory_only: false,
                                    default_included: false,
                                    reason: Some("lossy_table_or_ambiguous".into()),
                                });
                                valid_ids.insert(cid.clone());
                                sess_changes.insert(
                                    cid.clone(),
                                    SessionChange {
                                        id: cid,
                                        doc_order,
                                        kind: DocxChangeKind::UntrackedEdit,
                                        lossy: true,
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
                if is_ruby {
                    enforce_ruby_advisory(para_ui_start, &mut ui_changes, &mut sess_changes);
                }
            }
            ParaAlign::Insert {
                after_base,
                ret: r_idx,
            } => {
                let text = ret_accepted[r_idx].trim();
                if text.is_empty() {
                    continue;
                }
                budget.charge(text.len() + 64)?;
                let (cid, doc_order) = next_id();
                remaining_hunks = remaining_hunks.saturating_sub(1);
                ui_changes.push(DocxChangeItem {
                    id: cid.clone(),
                    kind: DocxChangeKind::ParagraphInsert,
                    author: first_rev_author(paras[r_idx]),
                    date: first_rev_date(paras[r_idx]),
                    before: None,
                    after: Some(text.to_string()),
                    base: None,
                    live: None,
                    context_before: after_base
                        .and_then(|bi| block_maps.get(bi))
                        .map(|b| tail_chars(&b.live_text, 36))
                        .unwrap_or_default(),
                    context_after: String::new(),
                    replies: Vec::new(),
                    move_group: None,
                    move_peer_scene_id: None,
                    move_peer_scene_title: None,
                    lossy: true,
                    structural: true,
                    advisory_only: true,
                    default_included: false,
                    reason: Some("fallback_manual_review".into()),
                });
                valid_ids.insert(cid.clone());
                sess_changes.insert(
                    cid.clone(),
                    SessionChange {
                        id: cid,
                        doc_order,
                        kind: DocxChangeKind::ParagraphInsert,
                        lossy: true,
                        structural: true,
                        advisory_only: true,
                        move_group: None,
                        op: SessionChangeOp::Advisory,
                    },
                );
            }
            ParaAlign::Delete { base: b_idx } => {
                let bm = &block_maps[b_idx];
                if bm.live_text.trim().is_empty() {
                    continue;
                }
                budget.charge(bm.live_text.len() + 64)?;
                let (cid, doc_order) = next_id();
                remaining_hunks = remaining_hunks.saturating_sub(1);
                ui_changes.push(DocxChangeItem {
                    id: cid.clone(),
                    kind: DocxChangeKind::ParagraphDelete,
                    author: None,
                    date: None,
                    before: Some(bm.live_text.clone()),
                    after: None,
                    base: None,
                    live: None,
                    context_before: String::new(),
                    context_after: String::new(),
                    replies: Vec::new(),
                    move_group: None,
                    move_peer_scene_id: None,
                    move_peer_scene_title: None,
                    lossy: true,
                    structural: true,
                    advisory_only: true,
                    default_included: false,
                    reason: Some("fallback_manual_review".into()),
                });
                valid_ids.insert(cid.clone());
                sess_changes.insert(
                    cid.clone(),
                    SessionChange {
                        id: cid,
                        doc_order,
                        kind: DocxChangeKind::ParagraphDelete,
                        lossy: true,
                        structural: true,
                        advisory_only: true,
                        move_group: None,
                        op: SessionChangeOp::Advisory,
                    },
                );
            }
        }
    }

    drop(next_id);
    *total_hunks = hunks_used;
    Ok(finish_scene(
        live,
        source_title,
        DocxSceneMatch::TitleFallback,
        DocxApplyMode::ImportAsCriticMarkup,
        false,
        false,
        has_conflicts,
        ui_changes,
        block_maps,
        sess_changes,
        valid_ids,
    ))
}

pub(super) fn para_has_non_baseline_revs(para: &DocxPara, baseline: &[(String, String)]) -> bool {
    let mut bag = baseline.to_vec();
    for inl in &para.inlines {
        let (text, r) = match inl {
            DocxInline::Text {
                text, rev: Some(r), ..
            } => (text.as_str(), r),
            DocxInline::Ruby {
                base, rev: Some(r), ..
            } => (base.as_str(), r),
            _ => continue,
        };
        let tag = match r.kind {
            DocxRevKind::Insert | DocxRevKind::MoveTo => "ins",
            DocxRevKind::Delete | DocxRevKind::MoveFrom => "del",
        };
        if let Some(pos) = bag.iter().position(|(k, t)| k == tag && t == text) {
            bag.remove(pos);
        } else {
            return true;
        }
    }
    false
}

pub(super) fn first_rev_author(para: &DocxPara) -> Option<String> {
    para.inlines.iter().find_map(|inl| match inl {
        DocxInline::Text { rev: Some(r), .. } | DocxInline::Ruby { rev: Some(r), .. } => {
            r.author.clone()
        }
        _ => None,
    })
}

pub(super) fn first_rev_date(para: &DocxPara) -> Option<String> {
    para.inlines.iter().find_map(|inl| match inl {
        DocxInline::Text { rev: Some(r), .. } | DocxInline::Ruby { rev: Some(r), .. } => {
            r.date.clone()
        }
        _ => None,
    })
}

pub(super) fn tail_chars(s: &str, max: usize) -> String {
    let count = s.chars().count();
    s.chars().skip(count.saturating_sub(max)).collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_footnote_advisories(
    footnote_edits: &[(String, String, String)],
    live_body: &str,
    base_body: &str,
    remaining_hunks: &mut usize,
    budget: &mut OutputBudget,
    next_id: &mut impl FnMut() -> (String, usize),
    ui_changes: &mut Vec<DocxChangeItem>,
    sess_changes: &mut HashMap<String, SessionChange>,
    valid_ids: &mut HashSet<String>,
) -> Result<()> {
    for (fn_id, orig, edited) in footnote_edits {
        if *remaining_hunks == 0 {
            break;
        }
        let marker = format!("[^{fn_id}]");
        if live_body.contains(&marker) || base_body.contains(&marker) {
            budget.charge(orig.len() + edited.len() + 64)?;
            let (cid, doc_order) = next_id();
            *remaining_hunks = remaining_hunks.saturating_sub(1);
            ui_changes.push(DocxChangeItem {
                id: cid.clone(),
                kind: DocxChangeKind::FootnoteEdit,
                author: None,
                date: None,
                before: Some(orig.clone()),
                after: Some(edited.clone()),
                base: None,
                live: None,
                context_before: String::new(),
                context_after: String::new(),
                replies: Vec::new(),
                move_group: None,
                move_peer_scene_id: None,
                move_peer_scene_title: None,
                lossy: true,
                structural: false,
                advisory_only: true,
                default_included: false,
                reason: Some("footnote_advisory".into()),
            });
            valid_ids.insert(cid.clone());
            sess_changes.insert(
                cid.clone(),
                SessionChange {
                    id: cid,
                    doc_order,
                    kind: DocxChangeKind::FootnoteEdit,
                    lossy: true,
                    structural: false,
                    advisory_only: true,
                    move_group: None,
                    op: SessionChangeOp::Advisory,
                },
            );
        }
    }
    Ok(())
}

pub(super) fn build_block_maps(
    ms: &crate::export::docx_manifest::DocxManifestScene,
    live: &LiveSceneSnap,
    base_norm_refs: &[&str],
    live_changed: bool,
    scene_deadline: Instant,
) -> Vec<SessionBlockMap> {
    let live_md_blocks = crate::export::docx_manifest::parse_md_top_blocks(&live.body);
    let live_raw_slices: Vec<&str> = live_md_blocks
        .iter()
        .map(|lb| live.body.get(lb.range.0..lb.range.1).unwrap_or_default())
        .collect();
    let live_norm_owned: Vec<String> = live_raw_slices
        .iter()
        .map(|s| super::align::norm_para_key(s))
        .collect();
    let live_norm_refs: Vec<&str> = live_norm_owned.iter().map(String::as_str).collect();
    let base_to_live = if live_changed {
        super::align::align_slices_to_map(base_norm_refs, &live_norm_refs, scene_deadline)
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
    block_maps
}
