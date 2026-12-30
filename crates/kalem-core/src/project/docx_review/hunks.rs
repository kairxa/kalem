use std::collections::{HashMap, HashSet};
use std::time::Instant;

use similar::{ChangeTag, TextDiff};

use super::{SessionChange, SessionChangeOp, SessionMoveGroup, SessionScene};
use crate::Result;
use crate::model::{
    DocxApplyMode, DocxChangeItem, DocxChangeKind, DocxReviewScene, DocxSceneMatch,
};
use crate::ooxml::{DocxInline, DocxPara, DocxRevKind, OutputBudget};

pub(super) struct MappedPreview {
    pub text: String,
    pub segments: Vec<PreviewSeg>,
}

#[derive(Debug, Clone)]
pub(super) struct PreviewSeg {
    pub out_start: usize,
    pub out_end: usize,
    pub base_start: usize,
    pub is_edit: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn extract_tracked_runs(
    para: &DocxPara,
    para_idx: usize,
    base_text: &str,
    lossy: bool,
    lossy_reason: Option<&str>,
    match_kind: DocxSceneMatch,
    project_mismatch: bool,
    default_mode: DocxApplyMode,
    baseline_marks: &mut Vec<(String, String)>,
    remaining_hunks: &mut usize,
    budget: &mut OutputBudget,
    next_id: &mut impl FnMut() -> (String, usize),
    ui_changes: &mut Vec<DocxChangeItem>,
    sess_changes: &mut HashMap<String, SessionChange>,
    valid_ids: &mut HashSet<String>,
) -> Result<Vec<(usize, usize, String)>> {
    let mut tracked_ops: Vec<(usize, usize, String)> = Vec::new();
    let mut cursor = 0usize;
    let mut i = 0usize;
    while i < para.inlines.len() && *remaining_hunks > 0 {
        let DocxInline::Text { text, rev, .. } = &para.inlines[i] else {
            i += 1;
            continue;
        };
        let Some(r) = rev else {
            cursor = advance_cursor(base_text, cursor, text);
            i += 1;
            continue;
        };
        let kind_tag = match r.kind {
            DocxRevKind::Insert | DocxRevKind::MoveTo => "ins",
            DocxRevKind::Delete | DocxRevKind::MoveFrom => "del",
        };
        if let Some(pos) = baseline_marks
            .iter()
            .position(|(k, t)| k == kind_tag && t == text)
        {
            baseline_marks.remove(pos);
            if r.kind == DocxRevKind::Insert {
                cursor = advance_cursor(base_text, cursor, text);
            }
            i += 1;
            continue;
        }

        let mut merged_text = text.clone();
        let mut j = i + 1;
        while j < para.inlines.len() {
            if let DocxInline::Text {
                text: t2,
                rev: Some(r2),
                ..
            } = &para.inlines[j]
                && r2.kind == r.kind
                && r2.author == r.author
                && r2.move_name == r.move_name
            {
                merged_text.push_str(t2);
                j += 1;
            } else {
                break;
            }
        }

        if r.kind == DocxRevKind::Delete
            && j < para.inlines.len()
            && let DocxInline::Text {
                text: ins_t,
                rev: Some(r_ins),
                ..
            } = &para.inlines[j]
            && r_ins.kind == DocxRevKind::Insert
            && r_ins.author == r.author
        {
            let mut ins_merged = ins_t.clone();
            let mut k = j + 1;
            while k < para.inlines.len() {
                if let DocxInline::Text {
                    text: t3,
                    rev: Some(r3),
                    ..
                } = &para.inlines[k]
                    && r3.kind == DocxRevKind::Insert
                    && r3.author == r.author
                {
                    ins_merged.push_str(t3);
                    k += 1;
                } else {
                    break;
                }
            }
            if let Some((start, end)) = locate_in_text_verified(base_text, cursor, &merged_text) {
                cursor = end;
                budget.charge(merged_text.len() + ins_merged.len() + 64)?;
                tracked_ops.push((start, end, ins_merged.clone()));
                push_edit_card(
                    DocxChangeKind::TrackedSubstitute,
                    r.author.clone(),
                    r.date.clone(),
                    para_idx,
                    start,
                    end,
                    merged_text,
                    ins_merged,
                    base_text,
                    lossy,
                    lossy_reason,
                    match_kind,
                    project_mismatch,
                    next_id,
                    ui_changes,
                    sess_changes,
                    valid_ids,
                );
                *remaining_hunks = remaining_hunks.saturating_sub(1);
            }
            i = k;
            continue;
        }

        match r.kind {
            DocxRevKind::Insert => {
                let pos = clamp_char_boundary(base_text, cursor);
                budget.charge(merged_text.len() + 64)?;
                tracked_ops.push((pos, pos, merged_text.clone()));
                push_edit_card(
                    DocxChangeKind::TrackedInsert,
                    r.author.clone(),
                    r.date.clone(),
                    para_idx,
                    pos,
                    pos,
                    String::new(),
                    merged_text,
                    base_text,
                    lossy,
                    lossy_reason,
                    match_kind,
                    project_mismatch,
                    next_id,
                    ui_changes,
                    sess_changes,
                    valid_ids,
                );
                *remaining_hunks = remaining_hunks.saturating_sub(1);
            }
            DocxRevKind::Delete => {
                if let Some((start, end)) = locate_in_text_verified(base_text, cursor, &merged_text)
                {
                    cursor = end;
                    budget.charge(merged_text.len() + 64)?;
                    tracked_ops.push((start, end, String::new()));
                    push_edit_card(
                        DocxChangeKind::TrackedDelete,
                        r.author.clone(),
                        r.date.clone(),
                        para_idx,
                        start,
                        end,
                        merged_text,
                        String::new(),
                        base_text,
                        lossy,
                        lossy_reason,
                        match_kind,
                        project_mismatch,
                        next_id,
                        ui_changes,
                        sess_changes,
                        valid_ids,
                    );
                    *remaining_hunks = remaining_hunks.saturating_sub(1);
                }
            }
            DocxRevKind::MoveFrom | DocxRevKind::MoveTo => {
                let mg = r
                    .move_name
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("move-{}", r.id));
                budget.charge(merged_text.len() * 2 + 64)?;
                let (cid, doc_order) = next_id();
                let (op, before, after, pos, ambiguous) = if r.kind == DocxRevKind::MoveFrom {
                    let loc = locate_in_text_verified(base_text, cursor, &merged_text);
                    let unique = !merged_text.is_empty()
                        && base_text.matches(merged_text.as_str()).count() == 1;
                    let (bs, be) = loc.unwrap_or((cursor, cursor));
                    if loc.is_some() {
                        cursor = be;
                        tracked_ops.push((bs, be, String::new()));
                    }
                    (
                        SessionChangeOp::MoveOut {
                            para_idx,
                            byte_start: bs,
                            byte_end: be,
                            whole_para: false,
                            text: merged_text.clone(),
                            move_group: mg.clone(),
                        },
                        Some(merged_text.clone()),
                        None,
                        bs,
                        loc.is_none() || !unique,
                    )
                } else {
                    let pos = clamp_char_boundary(base_text, cursor);
                    let mut preview_ins = merged_text.clone();
                    if pos > 0
                        && !base_text[..pos].ends_with(char::is_whitespace)
                        && !preview_ins.starts_with(char::is_whitespace)
                    {
                        preview_ins.insert(0, ' ');
                    }
                    if pos < base_text.len()
                        && !base_text[pos..].starts_with(char::is_whitespace)
                        && !preview_ins.ends_with(char::is_whitespace)
                    {
                        preview_ins.push(' ');
                    }
                    tracked_ops.push((pos, pos, preview_ins));
                    (
                        SessionChangeOp::MoveIn {
                            para_idx: Some(para_idx),
                            after_para_idx: None,
                            byte_offset: pos,
                            whole_para: false,
                            text: merged_text.clone(),
                            move_group: mg.clone(),
                        },
                        None,
                        Some(merged_text.clone()),
                        pos,
                        false,
                    )
                };
                let advisory = ambiguous || lossy;
                let default_included = !advisory
                    && match_kind == DocxSceneMatch::Anchored
                    && !project_mismatch
                    && default_mode == DocxApplyMode::ApplyDirect;
                ui_changes.push(DocxChangeItem {
                    id: cid.clone(),
                    kind: DocxChangeKind::Move,
                    author: r.author.clone(),
                    date: r.date.clone(),
                    before,
                    after,
                    base: None,
                    live: None,
                    context_before: snippet_before(base_text, pos),
                    context_after: snippet_after(base_text, pos),
                    replies: Vec::new(),
                    move_group: Some(mg.clone()),
                    move_peer_scene_id: None,
                    move_peer_scene_title: None,
                    lossy,
                    structural: true,
                    advisory_only: advisory,
                    default_included,
                    reason: Some(if ambiguous {
                        "move_ambiguous".into()
                    } else if lossy {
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
                        move_group: Some(mg),
                        op,
                    },
                );
                *remaining_hunks = remaining_hunks.saturating_sub(1);
            }
        }
        i = j;
    }
    Ok(tracked_ops)
}

pub(super) fn apply_tracked_preview_mapped(
    base: &str,
    ops: &[(usize, usize, String)],
) -> MappedPreview {
    if ops.is_empty() {
        return MappedPreview {
            text: base.to_string(),
            segments: vec![PreviewSeg {
                out_start: 0,
                out_end: base.len(),
                base_start: 0,
                is_edit: false,
            }],
        };
    }
    let mut sorted = ops.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut out = String::with_capacity(base.len());
    let mut segments = Vec::new();
    let mut base_cur = 0usize;
    for (s, e, rep) in sorted {
        if s < base_cur || e > base.len() || s > e {
            continue;
        }
        if !base.is_char_boundary(s) || !base.is_char_boundary(e) {
            continue;
        }
        if s > base_cur {
            let out_s = out.len();
            out.push_str(&base[base_cur..s]);
            segments.push(PreviewSeg {
                out_start: out_s,
                out_end: out.len(),
                base_start: base_cur,
                is_edit: false,
            });
        }
        let out_s = out.len();
        out.push_str(&rep);
        segments.push(PreviewSeg {
            out_start: out_s,
            out_end: out.len(),
            base_start: s,
            is_edit: true,
        });
        base_cur = e;
    }
    if base_cur < base.len() {
        let out_s = out.len();
        out.push_str(&base[base_cur..]);
        segments.push(PreviewSeg {
            out_start: out_s,
            out_end: out.len(),
            base_start: base_cur,
            is_edit: false,
        });
    }
    MappedPreview {
        text: out,
        segments,
    }
}

pub(super) fn map_residual_range_to_base(
    preview: &MappedPreview,
    out_s: usize,
    out_e: usize,
) -> Option<(usize, usize)> {
    for seg in &preview.segments {
        if seg.is_edit {
            if out_s == out_e {
                if out_s >= seg.out_start && out_s <= seg.out_end {
                    return None;
                }
            } else if out_s < seg.out_end && seg.out_start < out_e {
                return None;
            }
        }
    }
    for seg in &preview.segments {
        if !seg.is_edit && out_s >= seg.out_start && out_e <= seg.out_end {
            let bs = seg.base_start + (out_s - seg.out_start);
            let be = seg.base_start + (out_e - seg.out_start);
            return Some((bs, be));
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn push_edit_card(
    kind: DocxChangeKind,
    author: Option<String>,
    date: Option<String>,
    para_idx: usize,
    byte_start: usize,
    byte_end: usize,
    old_text: String,
    new_text: String,
    base_text: &str,
    lossy: bool,
    lossy_reason: Option<&str>,
    match_kind: DocxSceneMatch,
    project_mismatch: bool,
    next_id: &mut impl FnMut() -> (String, usize),
    ui_changes: &mut Vec<DocxChangeItem>,
    sess_changes: &mut HashMap<String, SessionChange>,
    valid_ids: &mut HashSet<String>,
) {
    let (cid, doc_order) = next_id();
    let default_included = !project_mismatch && match_kind == DocxSceneMatch::Anchored && !lossy;
    ui_changes.push(DocxChangeItem {
        id: cid.clone(),
        kind,
        author,
        date,
        before: (!old_text.is_empty()).then_some(old_text.clone()),
        after: (!new_text.is_empty()).then_some(new_text.clone()),
        base: None,
        live: None,
        context_before: snippet_before(base_text, byte_start),
        context_after: snippet_after(base_text, byte_end),
        replies: Vec::new(),
        move_group: None,
        move_peer_scene_id: None,
        move_peer_scene_title: None,
        lossy,
        structural: false,
        advisory_only: false,
        default_included,
        reason: lossy.then(|| lossy_reason.unwrap_or("lossy_complex_markdown").into()),
    });
    valid_ids.insert(cid.clone());
    sess_changes.insert(
        cid.clone(),
        SessionChange {
            id: cid,
            doc_order,
            kind,
            lossy,
            structural: false,
            advisory_only: false,
            move_group: None,
            op: SessionChangeOp::InlineReplace {
                para_idx,
                byte_start,
                byte_end,
                old_text,
                new_text,
            },
        },
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn extract_untracked_hunks(
    base_text: &str,
    returned_text: &str,
    para_idx: usize,
    lossy: bool,
    lossy_reason: Option<&str>,
    match_kind: DocxSceneMatch,
    project_mismatch: bool,
    deadline: Instant,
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
    let hunks = collect_word_diff_hunks(base_text, returned_text, deadline);
    for (start, end, old, new) in hunks {
        if *remaining_hunks == 0 {
            break;
        }
        budget.charge(old.len() + new.len() + 64)?;
        push_edit_card(
            DocxChangeKind::UntrackedEdit,
            None,
            None,
            para_idx,
            start,
            end,
            old,
            new,
            base_text,
            lossy,
            lossy_reason,
            match_kind,
            project_mismatch,
            next_id,
            ui_changes,
            sess_changes,
            valid_ids,
        );
        *remaining_hunks = remaining_hunks.saturating_sub(1);
    }
    Ok(())
}

pub(super) fn collect_word_diff_hunks(
    old_text: &str,
    new_text: &str,
    deadline: Instant,
) -> Vec<(usize, usize, String, String)> {
    let diff = TextDiff::configure()
        .deadline(deadline)
        .diff_words(old_text, new_text);
    let mut out = Vec::new();
    let mut base_pos = 0usize;
    let mut pending_del = String::new();
    let mut pending_ins = String::new();
    let mut pending_start = 0usize;

    let flush = |out: &mut Vec<(usize, usize, String, String)>,
                 del: &mut String,
                 ins: &mut String,
                 start: usize,
                 end: usize| {
        if del.is_empty() && ins.is_empty() {
            return;
        }
        out.push((start, end, std::mem::take(del), std::mem::take(ins)));
    };

    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Equal => {
                flush(
                    &mut out,
                    &mut pending_del,
                    &mut pending_ins,
                    pending_start,
                    base_pos,
                );
                base_pos = (base_pos + change.value().len()).min(old_text.len());
                pending_start = base_pos;
            }
            ChangeTag::Delete => {
                if pending_del.is_empty() && pending_ins.is_empty() {
                    pending_start = base_pos;
                }
                pending_del.push_str(change.value());
                base_pos = (base_pos + change.value().len()).min(old_text.len());
            }
            ChangeTag::Insert => {
                if pending_del.is_empty() && pending_ins.is_empty() {
                    pending_start = base_pos;
                }
                pending_ins.push_str(change.value());
            }
        }
    }
    flush(
        &mut out,
        &mut pending_del,
        &mut pending_ins,
        pending_start,
        base_pos,
    );
    out
}

struct MoveHalf {
    scene_key: String,
    scene_title: String,
    change_id: String,
    doc_order: usize,
    para_idx: Option<usize>,
    after_para_idx: Option<usize>,
    start: usize,
    end: usize,
    whole_para: bool,
    text: String,
    advisory: bool,
}

pub(super) fn link_moves(
    review_scenes: &mut [DocxReviewScene],
    session_scenes: &mut HashMap<String, SessionScene>,
) -> HashMap<String, SessionMoveGroup> {
    let mut outs: HashMap<String, Vec<MoveHalf>> = HashMap::new();
    let mut ins: HashMap<String, Vec<MoveHalf>> = HashMap::new();

    for scene in session_scenes.values() {
        for ch in scene.changes.values() {
            match &ch.op {
                SessionChangeOp::MoveOut {
                    para_idx,
                    byte_start,
                    byte_end,
                    whole_para,
                    text,
                    move_group,
                } => {
                    outs.entry(move_group.clone()).or_default().push(MoveHalf {
                        scene_key: scene.key.clone(),
                        scene_title: scene.title.clone(),
                        change_id: ch.id.clone(),
                        doc_order: ch.doc_order,
                        para_idx: Some(*para_idx),
                        after_para_idx: None,
                        start: *byte_start,
                        end: *byte_end,
                        whole_para: *whole_para,
                        text: text.clone(),
                        advisory: ch.advisory_only,
                    });
                }
                SessionChangeOp::MoveIn {
                    para_idx,
                    after_para_idx,
                    byte_offset,
                    whole_para,
                    text,
                    move_group,
                } => {
                    ins.entry(move_group.clone()).or_default().push(MoveHalf {
                        scene_key: scene.key.clone(),
                        scene_title: scene.title.clone(),
                        change_id: ch.id.clone(),
                        doc_order: ch.doc_order,
                        para_idx: *para_idx,
                        after_para_idx: *after_para_idx,
                        start: *byte_offset,
                        end: *byte_offset,
                        whole_para: *whole_para,
                        text: text.clone(),
                        advisory: ch.advisory_only,
                    });
                }
                _ => {}
            }
        }
    }

    let all_groups: HashSet<String> = outs.keys().chain(ins.keys()).cloned().collect();
    let mut groups = HashMap::new();

    for mg in all_groups {
        let out_list = outs.get(&mg);
        let in_list = ins.get(&mg);
        let valid_pair = match (out_list, in_list) {
            (Some(ol), Some(il)) if ol.len() == 1 && il.len() == 1 => {
                let o = &ol[0];
                let d = &il[0];
                !o.advisory
                    && !d.advisory
                    && !o.text.trim().is_empty()
                    && o.text.trim() == d.text.trim()
                    && (o.whole_para || o.start < o.end)
            }
            _ => false,
        };

        if !valid_pair {
            let mut bad_ids: Vec<(String, String)> = Vec::new();
            if let Some(ol) = out_list {
                for h in ol {
                    bad_ids.push((h.scene_key.clone(), h.change_id.clone()));
                }
            }
            if let Some(il) = in_list {
                for h in il {
                    bad_ids.push((h.scene_key.clone(), h.change_id.clone()));
                }
            }
            for (skey, cid) in bad_ids {
                if let Some(ss) = session_scenes.get_mut(&skey)
                    && let Some(sc) = ss.changes.get_mut(&cid)
                {
                    sc.advisory_only = true;
                    sc.op = SessionChangeOp::Advisory;
                }
                for rs in review_scenes.iter_mut() {
                    if rs.key == skey {
                        for ch in &mut rs.changes {
                            if ch.id == cid {
                                ch.advisory_only = true;
                                ch.default_included = false;
                                ch.reason = Some("move_ambiguous".into());
                            }
                        }
                    }
                }
            }
            continue;
        }

        let o = &out_list.expect("checked")[0];
        let d = &in_list.expect("checked")[0];

        if o.scene_key == d.scene_key {
            if let Some(ss) = session_scenes.get_mut(&o.scene_key) {
                ss.changes.remove(&d.change_id);
                ss.valid_change_ids.remove(&d.change_id);
                for ch in ss.changes.values_mut() {
                    if let SessionChangeOp::Comment {
                        target: super::CommentTarget::Insert(ins_id),
                        ..
                    } = &mut ch.op
                        && *ins_id == d.change_id
                    {
                        *ins_id = o.change_id.clone();
                    }
                }
                if let Some(sc) = ss.changes.get_mut(&o.change_id) {
                    sc.move_group = None;
                    sc.op = SessionChangeOp::SameSceneMove {
                        from_para_idx: o.para_idx.expect("move out has para_idx"),
                        from_start: o.start,
                        from_end: o.end,
                        from_whole_para: o.whole_para,
                        to_para_idx: d.para_idx,
                        to_after_para_idx: d.after_para_idx,
                        to_offset: d.start,
                        to_whole_para: d.whole_para,
                        to_doc_order: d.doc_order,
                        text: o.text.clone(),
                    };
                }
            }
            for rs in review_scenes.iter_mut() {
                if rs.key == o.scene_key {
                    rs.changes.retain(|c| c.id != d.change_id);
                    for ch in &mut rs.changes {
                        if ch.id == o.change_id {
                            ch.move_group = None;
                            ch.before = Some(o.text.clone());
                            ch.after = Some(o.text.clone());
                        }
                    }
                }
            }
            continue;
        }

        groups.insert(
            mg.clone(),
            SessionMoveGroup {
                move_group: mg.clone(),
                source_scene_key: o.scene_key.clone(),
                source_scene_title: o.scene_title.clone(),
                dest_scene_key: d.scene_key.clone(),
                dest_scene_title: d.scene_title.clone(),
                source_change_id: o.change_id.clone(),
                dest_change_id: d.change_id.clone(),
            },
        );
        for rs in review_scenes.iter_mut() {
            for ch in &mut rs.changes {
                if ch.id == o.change_id {
                    ch.move_peer_scene_id = Some(d.scene_key.clone());
                    ch.move_peer_scene_title = Some(d.scene_title.clone());
                } else if ch.id == d.change_id {
                    ch.move_peer_scene_id = Some(o.scene_key.clone());
                    ch.move_peer_scene_title = Some(o.scene_title.clone());
                }
            }
        }
    }
    groups
}

pub(super) fn clamp_char_boundary(s: &str, mut pos: usize) -> usize {
    pos = pos.min(s.len());
    while pos > 0 && !s.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

fn advance_cursor(haystack: &str, from: usize, needle: &str) -> usize {
    let clamped = clamp_char_boundary(haystack, from);
    if needle.is_empty() || clamped >= haystack.len() {
        return clamped;
    }
    if let Some(rel) = haystack[clamped..].find(needle) {
        return clamped + rel + needle.len();
    }
    let trimmed = needle.trim();
    if !trimmed.is_empty()
        && let Some(rel) = haystack[clamped..].find(trimmed)
    {
        return clamped + rel + trimmed.len();
    }
    clamped
}

pub(super) fn locate_in_text_verified(
    haystack: &str,
    from: usize,
    needle: &str,
) -> Option<(usize, usize)> {
    let clamped = clamp_char_boundary(haystack, from);
    if needle.is_empty() {
        return Some((clamped, clamped));
    }
    if let Some(rel) = haystack[clamped..].find(needle) {
        return Some((clamped + rel, clamped + rel + needle.len()));
    }
    if haystack.matches(needle).count() == 1
        && let Some(abs) = haystack.find(needle)
    {
        return Some((abs, abs + needle.len()));
    }
    None
}

pub(super) fn snippet_before(text: &str, pos: usize) -> String {
    let p = clamp_char_boundary(text, pos);
    let mut start = p;
    for _ in 0..36 {
        let Some((idx, _)) = text[..start].char_indices().next_back() else {
            break;
        };
        start = idx;
    }
    text[start..p].to_string()
}

pub(super) fn snippet_after(text: &str, pos: usize) -> String {
    let p = clamp_char_boundary(text, pos);
    text[p..].chars().take(36).collect()
}

pub(super) fn norm_title(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_deleted_paragraph(
    b_idx: usize,
    base_text: &str,
    live_text: &str,
    live_deleted: bool,
    reversible_prose: bool,
    live_changed: bool,
    can_apply_direct: bool,
    default_mode: DocxApplyMode,
    remaining_hunks: &mut usize,
    budget: &mut OutputBudget,
    next_id: &mut impl FnMut() -> (String, usize),
    ui_changes: &mut Vec<DocxChangeItem>,
    sess_changes: &mut HashMap<String, SessionChange>,
    valid_ids: &mut HashSet<String>,
) -> Result<()> {
    if base_text.trim().is_empty() {
        return Ok(());
    }
    let para_ui_start = ui_changes.len();
    let is_ruby = super::fallback::para_has_ruby(None, live_text, base_text);
    let para_live_changed = live_deleted || (live_changed && live_text.trim() != base_text.trim());
    let lossy = !reversible_prose;
    budget.charge(base_text.len() + 64)?;
    let (cid, doc_order) = next_id();
    *remaining_hunks = remaining_hunks.saturating_sub(1);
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
        before: Some(base_text.to_string()),
        after: None,
        base: para_live_changed.then(|| base_text.to_string()),
        live: para_live_changed.then(|| live_text.to_string()),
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
    if is_ruby {
        super::fallback::enforce_ruby_advisory(para_ui_start, ui_changes, sess_changes);
    }
    Ok(())
}
