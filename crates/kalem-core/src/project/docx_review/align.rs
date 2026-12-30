use std::collections::{HashMap, HashSet};
use std::time::Instant;

use similar::{Algorithm, DiffOp, TextDiff};

use super::hunks::{clamp_char_boundary, locate_in_text_verified};
use super::{CommentTarget, SessionChange, SessionChangeOp};
use crate::Result;
use crate::model::{DocxChangeItem, DocxChangeKind, DocxCommentReply, DocxSceneMatch};
use crate::ooxml::md::format_comment_body;
use crate::ooxml::{DocxInline, DocxPara, DocxRevKind, OutputBudget, ParsedDocx};

#[derive(Debug, Clone)]
pub(super) enum ParaAlign {
    Pair {
        base: usize,
        ret: usize,
        ambiguous: bool,
    },
    Insert {
        after_base: Option<usize>,
        ret: usize,
    },
    Delete {
        base: usize,
    },
}

pub(super) fn align_slices_to_map(
    base: &[&str],
    other: &[&str],
    deadline: Instant,
) -> Vec<Option<(usize, bool)>> {
    let mut map = vec![None; base.len()];
    let diff = TextDiff::configure()
        .algorithm(Algorithm::Patience)
        .deadline(deadline)
        .diff_slices(base, other);
    for op in diff.ops() {
        match *op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                for k in 0..len {
                    map[old_index + k] = Some((new_index + k, false));
                }
            }
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                if old_len == 1 && new_len == 1 {
                    map[old_index] = Some((new_index, false));
                } else if old_len == new_len && old_len <= 64 {
                    for k in 0..old_len {
                        let sim = token_jaccard(base[old_index + k], other[new_index + k]);
                        map[old_index + k] = Some((new_index + k, sim < 0.35));
                    }
                } else {
                    let paired = old_len.min(new_len);
                    for k in 0..paired {
                        map[old_index + k] = Some((new_index + k, true));
                    }
                }
            }
            DiffOp::Delete { .. } | DiffOp::Insert { .. } => {}
        }
    }
    map
}

pub(super) fn align_base_to_returned_smart(
    base: &[&str],
    ret_rejected: &[&str],
    ret_accepted: &[&str],
    paras: &[&DocxPara],
    deadline: Instant,
) -> Vec<ParaAlign> {
    let mut ops = Vec::new();
    let diff = TextDiff::configure()
        .algorithm(Algorithm::Patience)
        .deadline(deadline)
        .diff_slices(base, ret_rejected);
    let mut last_base: Option<usize> = None;
    for op in diff.ops() {
        match *op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                for k in 0..len {
                    ops.push(ParaAlign::Pair {
                        base: old_index + k,
                        ret: new_index + k,
                        ambiguous: false,
                    });
                    last_base = Some(old_index + k);
                }
            }
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                let is_tracked_split = old_len == 1
                    && new_len == 2
                    && paras
                        .get(new_index)
                        .and_then(|p| p.ppr_rev.as_ref())
                        .is_some_and(|r| r.kind == DocxRevKind::Insert);
                if (old_len == 1 && new_len == 1) || is_tracked_split {
                    ops.push(ParaAlign::Pair {
                        base: old_index,
                        ret: new_index,
                        ambiguous: false,
                    });
                    last_base = Some(old_index);
                } else if old_len == 2
                    && new_len == 1
                    && paras
                        .get(new_index)
                        .and_then(|p| p.ppr_rev.as_ref())
                        .is_some_and(|r| r.kind == DocxRevKind::Delete)
                {
                    ops.push(ParaAlign::Pair {
                        base: old_index,
                        ret: new_index,
                        ambiguous: false,
                    });
                    last_base = Some(old_index + 1);
                } else if old_len == new_len && old_len <= 64 {
                    for k in 0..old_len {
                        let b = base[old_index + k];
                        let r_rej = ret_rejected[new_index + k];
                        let r_acc = ret_accepted[new_index + k];
                        let sim = token_jaccard(b, r_rej).max(token_jaccard(b, r_acc));
                        let cross_best = (0..old_len)
                            .filter(|&j| j != k)
                            .map(|j| {
                                token_jaccard(b, ret_rejected[new_index + j])
                                    .max(token_jaccard(b, ret_accepted[new_index + j]))
                            })
                            .fold(0.0f32, f32::max);
                        let clear = sim >= 0.35 && sim > cross_best + 0.05;
                        ops.push(ParaAlign::Pair {
                            base: old_index + k,
                            ret: new_index + k,
                            ambiguous: !clear,
                        });
                        last_base = Some(old_index + k);
                    }
                } else if old_len <= 64 && new_len <= 64 {
                    align_replace_by_similarity(
                        base,
                        ret_rejected,
                        ret_accepted,
                        old_index,
                        old_len,
                        new_index,
                        new_len,
                        &mut last_base,
                        &mut ops,
                    );
                } else {
                    let paired = old_len.min(new_len);
                    for k in 0..paired {
                        ops.push(ParaAlign::Pair {
                            base: old_index + k,
                            ret: new_index + k,
                            ambiguous: true,
                        });
                        last_base = Some(old_index + k);
                    }
                    for k in paired..old_len {
                        ops.push(ParaAlign::Delete {
                            base: old_index + k,
                        });
                        last_base = Some(old_index + k);
                    }
                    for k in paired..new_len {
                        ops.push(ParaAlign::Insert {
                            after_base: last_base,
                            ret: new_index + k,
                        });
                    }
                }
            }
            DiffOp::Delete {
                old_index, old_len, ..
            } => {
                for k in 0..old_len {
                    ops.push(ParaAlign::Delete {
                        base: old_index + k,
                    });
                    last_base = Some(old_index + k);
                }
            }
            DiffOp::Insert {
                new_index, new_len, ..
            } => {
                for k in 0..new_len {
                    ops.push(ParaAlign::Insert {
                        after_base: last_base,
                        ret: new_index + k,
                    });
                }
            }
        }
    }
    ops
}

#[allow(clippy::too_many_arguments)]
fn align_replace_by_similarity(
    base: &[&str],
    ret_rejected: &[&str],
    ret_accepted: &[&str],
    old_index: usize,
    old_len: usize,
    new_index: usize,
    new_len: usize,
    last_base: &mut Option<usize>,
    ops: &mut Vec<ParaAlign>,
) {
    let mut bi = 0usize;
    let mut ri = 0usize;
    while bi < old_len && ri < new_len {
        let mut best_pair: Option<(usize, usize, f32)> = None;
        for b_off in bi..old_len {
            for r_off in ri..new_len {
                let b_str = base[old_index + b_off];
                let sim = token_jaccard(b_str, ret_rejected[new_index + r_off])
                    .max(token_jaccard(b_str, ret_accepted[new_index + r_off]));
                if sim >= 0.45 && best_pair.is_none_or(|(_, _, bs)| sim > bs) {
                    best_pair = Some((b_off, r_off, sim));
                }
            }
        }
        let Some((b_hit, r_hit, sim)) = best_pair else {
            break;
        };
        for b_del in bi..b_hit {
            ops.push(ParaAlign::Delete {
                base: old_index + b_del,
            });
            *last_base = Some(old_index + b_del);
        }
        for r_ins in ri..r_hit {
            ops.push(ParaAlign::Insert {
                after_base: *last_base,
                ret: new_index + r_ins,
            });
        }
        ops.push(ParaAlign::Pair {
            base: old_index + b_hit,
            ret: new_index + r_hit,
            ambiguous: sim < 0.5,
        });
        *last_base = Some(old_index + b_hit);
        bi = b_hit + 1;
        ri = r_hit + 1;
    }
    for b_del in bi..old_len {
        ops.push(ParaAlign::Delete {
            base: old_index + b_del,
        });
        *last_base = Some(old_index + b_del);
    }
    for r_ins in ri..new_len {
        ops.push(ParaAlign::Insert {
            after_base: *last_base,
            ret: new_index + r_ins,
        });
    }
}

fn token_jaccard(a: &str, b: &str) -> f32 {
    let ta: HashSet<&str> = a.split_whitespace().collect();
    let tb: HashSet<&str> = b.split_whitespace().collect();
    if ta.is_empty() && tb.is_empty() {
        return 1.0;
    }
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count();
    let union = ta.len() + tb.len() - inter;
    if union == 0 {
        0.0
    } else {
        inter as f32 / union as f32
    }
}

pub(super) fn norm_para_key(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[allow(clippy::too_many_arguments)]
pub(super) fn extract_para_comments(
    para: &DocxPara,
    target: CommentTarget,
    base_text: Option<&str>,
    live_deleted: bool,
    parsed: &ParsedDocx,
    baseline_comments: &mut Vec<String>,
    seen_scene_comments: &mut HashSet<String>,
    match_kind: DocxSceneMatch,
    project_mismatch: bool,
    remaining_hunks: &mut usize,
    budget: &mut OutputBudget,
    next_id: &mut impl FnMut() -> (String, usize),
    ui_changes: &mut Vec<DocxChangeItem>,
    sess_changes: &mut HashMap<String, SessionChange>,
    valid_ids: &mut HashSet<String>,
) -> Result<()> {
    let mut open_comments: Vec<(String, usize, String)> = Vec::new();
    let mut cursor: usize = 0;

    for inl in &para.inlines {
        if *remaining_hunks == 0 {
            break;
        }
        match inl {
            DocxInline::CommentStart { id } => {
                if !open_comments.iter().any(|(oid, _, _)| oid == id) {
                    open_comments.push((id.clone(), cursor, String::new()));
                }
            }
            DocxInline::Text { text, rev, .. } => {
                let in_base = !matches!(
                    rev.as_ref().map(|r| r.kind),
                    Some(DocxRevKind::Insert | DocxRevKind::MoveTo)
                );
                let in_accepted = !matches!(
                    rev.as_ref().map(|r| r.kind),
                    Some(DocxRevKind::Delete | DocxRevKind::MoveFrom)
                );
                if in_base
                    && let Some(bt) = base_text
                    && let Some((_, end)) = locate_in_text_verified(bt, cursor, text)
                {
                    cursor = end;
                }
                if in_accepted {
                    for (_, _, buf) in &mut open_comments {
                        budget.charge(text.len())?;
                        buf.push_str(text);
                    }
                }
            }
            DocxInline::CommentEnd { id } => {
                if let Some(pos) = open_comments.iter().position(|(oid, _, _)| oid == id) {
                    let (_, anchor_start_cursor, anchor) = open_comments.remove(pos);
                    let anchor_opt = (!anchor.trim().is_empty()).then_some(anchor);
                    let anchor_span = resolve_anchor_span(
                        base_text,
                        anchor_start_cursor,
                        cursor,
                        anchor_opt.as_deref(),
                    );
                    if seen_scene_comments.insert(id.clone()) {
                        push_comment_card(
                            id,
                            anchor_opt,
                            anchor_span,
                            target.clone(),
                            live_deleted,
                            parsed,
                            baseline_comments,
                            match_kind,
                            project_mismatch,
                            remaining_hunks,
                            budget,
                            next_id,
                            ui_changes,
                            sess_changes,
                            valid_ids,
                        )?;
                    }
                }
            }
            DocxInline::CommentRef { id }
                if !open_comments.iter().any(|(oid, _, _)| oid == id)
                    && seen_scene_comments.insert(id.clone()) =>
            {
                let pos = (cursor > 0)
                    .then(|| {
                        base_text.map(|bt| {
                            let p = clamp_char_boundary(bt, cursor);
                            (p, p)
                        })
                    })
                    .flatten();
                push_comment_card(
                    id,
                    None,
                    pos,
                    target.clone(),
                    live_deleted,
                    parsed,
                    baseline_comments,
                    match_kind,
                    project_mismatch,
                    remaining_hunks,
                    budget,
                    next_id,
                    ui_changes,
                    sess_changes,
                    valid_ids,
                )?;
            }
            _ => {}
        }
    }
    for (id, anchor_start_cursor, anchor_buf) in open_comments {
        if *remaining_hunks == 0 {
            break;
        }
        if seen_scene_comments.insert(id.clone()) {
            let anchor_opt = (!anchor_buf.trim().is_empty()).then_some(anchor_buf);
            let anchor_span = resolve_anchor_span(
                base_text,
                anchor_start_cursor,
                cursor,
                anchor_opt.as_deref(),
            );
            push_comment_card(
                &id,
                anchor_opt,
                anchor_span,
                target.clone(),
                live_deleted,
                parsed,
                baseline_comments,
                match_kind,
                project_mismatch,
                remaining_hunks,
                budget,
                next_id,
                ui_changes,
                sess_changes,
                valid_ids,
            )?;
        }
    }
    Ok(())
}

fn resolve_anchor_span(
    base_text: Option<&str>,
    start_cursor: usize,
    end_cursor: usize,
    anchor: Option<&str>,
) -> Option<(usize, usize)> {
    let bt = base_text?;
    let s = clamp_char_boundary(bt, start_cursor);
    let e = clamp_char_boundary(bt, end_cursor.max(start_cursor));
    if let Some(a) = anchor
        && !a.is_empty()
        && let Some(loc) = locate_in_text_verified(bt, s, a)
    {
        return Some(loc);
    }
    Some((s, e))
}

#[allow(clippy::too_many_arguments)]
fn push_comment_card(
    comment_id: &str,
    anchor: Option<String>,
    anchor_span: Option<(usize, usize)>,
    target: CommentTarget,
    live_deleted: bool,
    parsed: &ParsedDocx,
    baseline_comments: &mut Vec<String>,
    match_kind: DocxSceneMatch,
    project_mismatch: bool,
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
    let Some(c) = parsed.comments.get(comment_id) else {
        return Ok(());
    };
    if c.done {
        return Ok(());
    }
    let raw_est = c.text.len()
        + c.author.as_deref().map_or(0, str::len)
        + c.date.as_deref().map_or(0, str::len)
        + c.replies
            .iter()
            .map(|r| {
                r.text.len()
                    + r.author.as_deref().map_or(0, str::len)
                    + r.date.as_deref().map_or(0, str::len)
                    + 32
            })
            .sum::<usize>()
        + anchor.as_deref().map_or(0, str::len)
        + 64;
    budget.charge(raw_est * 2)?;

    let body = format_comment_body(c);
    if let Some(pos) = baseline_comments.iter().position(|b| b == &body) {
        baseline_comments.remove(pos);
        return Ok(());
    }
    let (cid, doc_order) = next_id();
    *remaining_hunks = remaining_hunks.saturating_sub(1);
    let replies = c
        .replies
        .iter()
        .map(|r| DocxCommentReply {
            author: r.author.clone(),
            date: r.date.clone(),
            text: r.text.clone(),
        })
        .collect();
    let advisory_only = live_deleted;
    let default_included =
        !advisory_only && !project_mismatch && match_kind != DocxSceneMatch::Unmatched;
    let reason = live_deleted.then(|| "paragraph_deleted_locally".into());
    ui_changes.push(DocxChangeItem {
        id: cid.clone(),
        kind: DocxChangeKind::Comment,
        author: c.author.clone(),
        date: c.date.clone(),
        before: anchor.clone(),
        after: Some(c.text.clone()),
        base: None,
        live: None,
        context_before: String::new(),
        context_after: String::new(),
        replies,
        move_group: None,
        move_peer_scene_id: None,
        move_peer_scene_title: None,
        lossy: false,
        structural: false,
        advisory_only,
        default_included,
        reason,
    });
    valid_ids.insert(cid.clone());
    sess_changes.insert(
        cid.clone(),
        SessionChange {
            id: cid,
            doc_order,
            kind: DocxChangeKind::Comment,
            lossy: false,
            structural: false,
            advisory_only,
            move_group: None,
            op: if advisory_only {
                SessionChangeOp::Advisory
            } else {
                SessionChangeOp::Comment {
                    target,
                    anchor_span,
                    anchor_text: anchor,
                    comment_body: body,
                }
            },
        },
    );
    Ok(())
}
