use std::collections::{HashMap, HashSet};

use super::hunks::clamp_char_boundary;
use super::{CommentTarget, SessionChange, SessionChangeOp, SessionScene};
use crate::model::DocxApplyMode;
use crate::ooxml::md::{escape_critic_comment, escape_critic_text};
use crate::{Error, Result};

pub(super) struct ComposedScene {
    pub body: String,
    pub applied_changes: u32,
    pub applied_comments: u32,
    pub landed_change_ids: HashSet<String>,
}

struct ParaSpanEdit {
    orig_start: usize,
    orig_end: usize,
    doc_order: usize,
    replacement: String,
    is_critic: bool,
    is_move_insert: bool,
    change_id: String,
}

struct RenderedEdit {
    orig_start: usize,
    orig_end: usize,
    out_start: usize,
    out_end: usize,
    is_critic: bool,
}

struct ParaComment<'a> {
    doc_order: usize,
    anchor_span: Option<(usize, usize)>,
    anchor_text: Option<&'a str>,
    comment_body: &'a str,
    change_id: &'a str,
}

struct InsertItem<'a> {
    doc_order: usize,
    change_id: &'a str,
    text: &'a str,
}

pub(super) fn compose_scene_body(
    live_body: &str,
    scene: &SessionScene,
    mode: DocxApplyMode,
    included_ids: &HashSet<String>,
) -> Result<ComposedScene> {
    let mut selected: Vec<&SessionChange> = Vec::new();
    for id in included_ids {
        let Some(ch) = scene.changes.get(id) else {
            continue;
        };
        if ch.advisory_only {
            return Err(Error::Invalid("advisory_cannot_apply".into()));
        }
        if mode == DocxApplyMode::ImportAsCriticMarkup && ch.structural {
            return Err(Error::Invalid("structural_requires_direct".into()));
        }
        if mode == DocxApplyMode::ApplyDirect && ch.lossy {
            return Err(Error::Invalid("lossy_requires_direct".into()));
        }
        selected.push(ch);
    }
    selected.sort_by_key(|c| c.doc_order);

    if selected.is_empty() {
        return Ok(ComposedScene {
            body: live_body.to_string(),
            applied_changes: 0,
            applied_comments: 0,
            landed_change_ids: HashSet::new(),
        });
    }

    let mut inserts_after: HashMap<Option<usize>, Vec<InsertItem<'_>>> = HashMap::new();
    let mut insert_comments: HashMap<String, Vec<&SessionChange>> = HashMap::new();
    let mut by_para: HashMap<usize, Vec<&SessionChange>> = HashMap::new();
    let mut consumed_paras: HashSet<usize> = HashSet::new();
    let mut merge_end_paras: HashMap<usize, usize> = HashMap::new();
    let mut same_scene_parts: HashMap<usize, Vec<(&SessionChange, bool)>> = HashMap::new();
    let mut whole_para_deletes: Vec<(usize, String)> = Vec::new();
    let mut whole_para_move_insert_dest: HashMap<usize, String> = HashMap::new();
    let mut whole_para_move_para_dest: HashMap<usize, usize> = HashMap::new();
    let mut whole_para_moved_sources: HashSet<usize> = HashSet::new();

    for ch in &selected {
        match &ch.op {
            SessionChangeOp::ParagraphInsert {
                after_para_idx,
                text,
            } => {
                inserts_after
                    .entry(*after_para_idx)
                    .or_default()
                    .push(InsertItem {
                        doc_order: ch.doc_order,
                        change_id: &ch.id,
                        text,
                    });
            }
            SessionChangeOp::MoveIn {
                para_idx,
                after_para_idx,
                whole_para,
                text,
                ..
            } => {
                if *whole_para {
                    inserts_after
                        .entry(*after_para_idx)
                        .or_default()
                        .push(InsertItem {
                            doc_order: ch.doc_order,
                            change_id: &ch.id,
                            text,
                        });
                } else if let Some(pi) = para_idx {
                    by_para.entry(*pi).or_default().push(ch);
                } else {
                    return Err(Error::Invalid("anchor_missing".into()));
                }
            }
            SessionChangeOp::MoveOut {
                para_idx,
                whole_para,
                ..
            } => {
                if *whole_para {
                    if !consumed_paras.insert(*para_idx) {
                        return Err(Error::Invalid("overlapping_edits".into()));
                    }
                    whole_para_deletes.push((*para_idx, ch.id.clone()));
                    whole_para_moved_sources.insert(*para_idx);
                } else {
                    by_para.entry(*para_idx).or_default().push(ch);
                }
            }
            SessionChangeOp::SameSceneMove {
                from_para_idx,
                from_whole_para,
                to_para_idx,
                to_after_para_idx,
                to_whole_para,
                to_doc_order,
                text,
                ..
            } => {
                if *from_whole_para {
                    if !consumed_paras.insert(*from_para_idx) {
                        return Err(Error::Invalid("overlapping_edits".into()));
                    }
                    whole_para_deletes.push((*from_para_idx, ch.id.clone()));
                    whole_para_moved_sources.insert(*from_para_idx);
                    if *to_whole_para {
                        whole_para_move_insert_dest.insert(*from_para_idx, ch.id.clone());
                    } else if let Some(tpi) = to_para_idx {
                        whole_para_move_para_dest.insert(*from_para_idx, *tpi);
                    }
                } else {
                    same_scene_parts
                        .entry(*from_para_idx)
                        .or_default()
                        .push((ch, true));
                    by_para.entry(*from_para_idx).or_default();
                }
                if *to_whole_para {
                    inserts_after
                        .entry(*to_after_para_idx)
                        .or_default()
                        .push(InsertItem {
                            doc_order: *to_doc_order,
                            change_id: &ch.id,
                            text,
                        });
                } else if let Some(tpi) = to_para_idx {
                    same_scene_parts.entry(*tpi).or_default().push((ch, false));
                    by_para.entry(*tpi).or_default();
                } else {
                    return Err(Error::Invalid("anchor_missing".into()));
                }
            }
            SessionChangeOp::ParagraphMerge {
                para_idx,
                end_para_idx,
                ..
            } => {
                if !consumed_paras.insert(*para_idx) || !consumed_paras.insert(*end_para_idx) {
                    return Err(Error::Invalid("overlapping_edits".into()));
                }
                merge_end_paras.insert(*end_para_idx, *para_idx);
                by_para.entry(*para_idx).or_default().push(ch);
            }
            SessionChangeOp::ParagraphDelete { para_idx }
            | SessionChangeOp::ParagraphSplit { para_idx, .. } => {
                if !consumed_paras.insert(*para_idx) {
                    return Err(Error::Invalid("overlapping_edits".into()));
                }
                by_para.entry(*para_idx).or_default().push(ch);
            }
            SessionChangeOp::InlineReplace { para_idx, .. }
            | SessionChangeOp::ConflictTakeEditor { para_idx, .. } => {
                by_para.entry(*para_idx).or_default().push(ch);
            }
            SessionChangeOp::Comment { target, .. } => match target {
                CommentTarget::Para(pi) => {
                    let dest = merge_end_paras.get(pi).copied().unwrap_or(*pi);
                    by_para.entry(dest).or_default().push(ch);
                }
                CommentTarget::Insert(ins_id) => {
                    insert_comments.entry(ins_id.clone()).or_default().push(ch);
                }
            },
            SessionChangeOp::Advisory => {}
        }
    }

    for (&p_idx, list) in &by_para {
        let has_struct = list.iter().any(|c| {
            matches!(
                c.op,
                SessionChangeOp::ParagraphSplit { .. }
                    | SessionChangeOp::ParagraphMerge { .. }
                    | SessionChangeOp::ParagraphDelete { .. }
            )
        });
        let has_inline = list.iter().any(|c| {
            matches!(
                c.op,
                SessionChangeOp::InlineReplace { .. }
                    | SessionChangeOp::ConflictTakeEditor { .. }
                    | SessionChangeOp::MoveOut { .. }
                    | SessionChangeOp::MoveIn { .. }
            )
        }) || same_scene_parts.contains_key(&p_idx);
        if (has_struct && has_inline)
            || (!has_struct && consumed_paras.contains(&p_idx) && has_inline)
        {
            return Err(Error::Invalid("overlapping_edits".into()));
        }
    }

    let mut relocated_comment_ids: HashSet<String> = HashSet::new();
    let mut orphan_moved_comments: Vec<&SessionChange> = Vec::new();
    for src_idx in whole_para_moved_sources {
        if let Some(list) = by_para.remove(&src_idx) {
            for ch in list {
                if matches!(ch.op, SessionChangeOp::Comment { .. }) {
                    if let Some(dest_cid) = whole_para_move_insert_dest.get(&src_idx) {
                        insert_comments
                            .entry(dest_cid.clone())
                            .or_default()
                            .push(ch);
                    } else if let Some(&dest_pi) = whole_para_move_para_dest.get(&src_idx) {
                        relocated_comment_ids.insert(ch.id.clone());
                        by_para.entry(dest_pi).or_default().push(ch);
                    } else {
                        let neighbor = (0..src_idx)
                            .rev()
                            .chain((src_idx + 1)..scene.blocks.len())
                            .find(|&idx| {
                                !consumed_paras.contains(&idx)
                                    && scene.blocks.get(idx).and_then(|b| b.live_range).is_some()
                            });
                        if let Some(n_idx) = neighbor {
                            relocated_comment_ids.insert(ch.id.clone());
                            by_para.entry(n_idx).or_default().push(ch);
                        } else {
                            orphan_moved_comments.push(ch);
                        }
                    }
                }
            }
        }
    }

    let mut applied_edits = 0u32;
    let mut applied_comments = 0u32;
    let mut landed_ids: HashSet<String> = HashSet::new();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut deleted_ranges: Vec<(usize, usize)> = Vec::new();

    for (p_idx, cid) in whole_para_deletes {
        let (b_start, b_end) = verified_para_range(live_body, scene, p_idx)?;
        deleted_ranges.push((b_start, b_end));
        if landed_ids.insert(cid) {
            applied_edits += 1;
        }
    }

    for (para_idx, list) in by_para {
        let (b_start, b_end) = verified_para_range(live_body, scene, para_idx)?;
        let live_para = &live_body[b_start..b_end];

        let para_comments: Vec<ParaComment<'_>> = list
            .iter()
            .filter_map(|c| match &c.op {
                SessionChangeOp::Comment {
                    anchor_span,
                    anchor_text,
                    comment_body,
                    ..
                } => {
                    let relocated = relocated_comment_ids.contains(&c.id);
                    Some(ParaComment {
                        doc_order: c.doc_order,
                        anchor_span: if relocated { None } else { *anchor_span },
                        anchor_text: if relocated {
                            None
                        } else {
                            anchor_text.as_deref()
                        },
                        comment_body: comment_body.as_str(),
                        change_id: &c.id,
                    })
                }
                _ => None,
            })
            .collect();

        if let Some(merge_ch) = list
            .iter()
            .find(|c| matches!(c.op, SessionChangeOp::ParagraphMerge { .. }))
            && let SessionChangeOp::ParagraphMerge {
                end_para_idx,
                merged_text,
                ..
            } = &merge_ch.op
        {
            let (_, second_end) = verified_para_range(live_body, scene, *end_para_idx)?;
            if b_start > second_end {
                return Err(Error::Invalid("invalid_utf8_range".into()));
            }
            let mut text = merged_text.clone();
            append_trailing_comments(
                &mut text,
                &para_comments,
                &mut applied_comments,
                &mut landed_ids,
            );
            edits.push((b_start, second_end, text));
            applied_edits += 1;
            landed_ids.insert(merge_ch.id.clone());
            continue;
        }

        if let Some(del_ch) = list
            .iter()
            .find(|c| matches!(c.op, SessionChangeOp::ParagraphDelete { .. }))
        {
            deleted_ranges.push((b_start, b_end));
            applied_edits += 1;
            landed_ids.insert(del_ch.id.clone());
            continue;
        }

        if let Some(split_ch) = list
            .iter()
            .find(|c| matches!(c.op, SessionChangeOp::ParagraphSplit { .. }))
            && let SessionChangeOp::ParagraphSplit { parts, .. } = &split_ch.op
        {
            let mut text = parts.join("\n\n");
            append_trailing_comments(
                &mut text,
                &para_comments,
                &mut applied_comments,
                &mut landed_ids,
            );
            edits.push((b_start, b_end, text));
            applied_edits += 1;
            landed_ids.insert(split_ch.id.clone());
            continue;
        }

        if let Some(conf_ch) = list
            .iter()
            .find(|c| matches!(c.op, SessionChangeOp::ConflictTakeEditor { .. }))
            && let SessionChangeOp::ConflictTakeEditor { editor_text, .. } = &conf_ch.op
        {
            let mut text = match mode {
                DocxApplyMode::ApplyDirect => editor_text.clone(),
                DocxApplyMode::ImportAsCriticMarkup => format!(
                    "{{~~{}~>{}~~}}",
                    escape_critic_text(live_para),
                    escape_critic_text(editor_text)
                ),
            };
            append_trailing_comments(
                &mut text,
                &para_comments,
                &mut applied_comments,
                &mut landed_ids,
            );
            edits.push((b_start, b_end, text));
            applied_edits += 1;
            landed_ids.insert(conf_ch.id.clone());
            continue;
        }

        let mut span_edits: Vec<ParaSpanEdit> = Vec::new();
        for ch in &list {
            match &ch.op {
                SessionChangeOp::InlineReplace {
                    byte_start,
                    byte_end,
                    old_text,
                    new_text,
                    ..
                } => {
                    let (rs, re) = verify_or_relocate(live_para, *byte_start, *byte_end, old_text)
                        .ok_or_else(|| Error::Invalid("span_mismatch".into()))?;
                    let (replacement, is_critic) = render_inline_piece(mode, old_text, new_text);
                    span_edits.push(ParaSpanEdit {
                        orig_start: rs,
                        orig_end: re,
                        doc_order: ch.doc_order,
                        replacement,
                        is_critic,
                        is_move_insert: false,
                        change_id: ch.id.clone(),
                    });
                }
                SessionChangeOp::MoveOut {
                    byte_start,
                    byte_end,
                    text,
                    ..
                } => {
                    let (rs, re) = verify_or_relocate(live_para, *byte_start, *byte_end, text)
                        .ok_or_else(|| Error::Invalid("span_mismatch".into()))?;
                    span_edits.push(ParaSpanEdit {
                        orig_start: rs,
                        orig_end: re,
                        doc_order: ch.doc_order,
                        replacement: String::new(),
                        is_critic: false,
                        is_move_insert: false,
                        change_id: ch.id.clone(),
                    });
                }
                SessionChangeOp::MoveIn {
                    byte_offset, text, ..
                } => {
                    let pos = clamp_char_boundary(live_para, *byte_offset);
                    span_edits.push(ParaSpanEdit {
                        orig_start: pos,
                        orig_end: pos,
                        doc_order: ch.doc_order,
                        replacement: text.clone(),
                        is_critic: false,
                        is_move_insert: true,
                        change_id: ch.id.clone(),
                    });
                }
                _ => {}
            }
        }
        if let Some(parts) = same_scene_parts.get(&para_idx) {
            for &(ch, is_src) in parts {
                if let SessionChangeOp::SameSceneMove {
                    from_start,
                    from_end,
                    to_offset,
                    to_doc_order,
                    text,
                    ..
                } = &ch.op
                {
                    if is_src {
                        let (rs, re) = verify_or_relocate(live_para, *from_start, *from_end, text)
                            .ok_or_else(|| Error::Invalid("span_mismatch".into()))?;
                        span_edits.push(ParaSpanEdit {
                            orig_start: rs,
                            orig_end: re,
                            doc_order: ch.doc_order,
                            replacement: String::new(),
                            is_critic: false,
                            is_move_insert: false,
                            change_id: ch.id.clone(),
                        });
                    } else {
                        let pos = clamp_char_boundary(live_para, *to_offset);
                        span_edits.push(ParaSpanEdit {
                            orig_start: pos,
                            orig_end: pos,
                            doc_order: *to_doc_order,
                            replacement: text.clone(),
                            is_critic: false,
                            is_move_insert: true,
                            change_id: ch.id.clone(),
                        });
                    }
                }
            }
        }

        let base_para = scene
            .blocks
            .get(para_idx)
            .map(|b| b.base_text.as_str())
            .unwrap_or("");
        let (para_text, newly_landed_edits, newly_landed_comments) =
            compose_paragraph_immutable(live_para, base_para, span_edits, para_comments, mode)?;
        for cid in newly_landed_edits {
            if landed_ids.insert(cid) {
                applied_edits += 1;
            }
        }
        for cid in newly_landed_comments {
            if landed_ids.insert(cid) {
                applied_comments += 1;
            }
        }
        edits.push((b_start, b_end, para_text));
    }

    deleted_ranges.sort_by_key(|r| r.0);
    let mut coalesced: Vec<(usize, usize)> = Vec::new();
    for (ds, de) in deleted_ranges {
        if let Some(last) = coalesced.last_mut()
            && live_body
                .get(last.1..ds)
                .is_some_and(|gap| gap.chars().all(|c| c == '\n' || c == '\r'))
        {
            last.1 = de;
        } else {
            coalesced.push((ds, de));
        }
    }

    let mut deleted_replacements: Vec<Vec<InsertItem<'_>>> =
        (0..coalesced.len()).map(|_| Vec::new()).collect();
    let mut standalone_inserts: Vec<(Option<usize>, Vec<InsertItem<'_>>)> = Vec::new();

    for (after_idx, list) in inserts_after {
        let hit_ci = match after_idx {
            Some(pi) => {
                let (ps, pe) = verified_para_range(live_body, scene, pi)?;
                coalesced.iter().position(|&(ds, de)| ps >= ds && pe <= de)
            }
            None => coalesced.iter().position(|&(ds, _)| ds == 0),
        };
        if let Some(ci) = hit_ci {
            deleted_replacements[ci].extend(list);
        } else {
            standalone_inserts.push((after_idx, list));
        }
    }

    for (ci, (ds, de)) in coalesced.into_iter().enumerate() {
        let mut rep_items = std::mem::take(&mut deleted_replacements[ci]);
        if !rep_items.is_empty() {
            rep_items.sort_by_key(|item| item.doc_order);
            let joined = render_insert_items(
                &rep_items,
                &insert_comments,
                &mut applied_edits,
                &mut applied_comments,
                &mut landed_ids,
            );
            edits.push((ds, de, joined));
            continue;
        }
        let mut s = ds;
        let mut e = de;
        if live_body[e..].starts_with("\n\n") {
            e += 2;
        } else if s >= 2 && live_body[..s].ends_with("\n\n") {
            s -= 2;
        } else if live_body[e..].starts_with('\n') {
            e += 1;
        } else if s >= 1 && live_body[..s].ends_with('\n') {
            s -= 1;
        }
        edits.push((s, e, String::new()));
    }

    for (after_idx, mut list) in standalone_inserts {
        list.sort_by_key(|item| item.doc_order);
        let joined = render_insert_items(
            &list,
            &insert_comments,
            &mut applied_edits,
            &mut applied_comments,
            &mut landed_ids,
        );
        let insert_at = match after_idx {
            Some(pi) => scene
                .blocks
                .get(pi)
                .and_then(|b| b.live_range)
                .map(|(_, e)| e)
                .ok_or_else(|| Error::Invalid("anchor_missing".into()))?,
            None => 0,
        };
        let insert_at = clamp_char_boundary(live_body, insert_at);
        let rep = if insert_at == 0 {
            if live_body.is_empty() {
                joined
            } else {
                format!("{joined}\n\n")
            }
        } else {
            format!("\n\n{joined}")
        };
        edits.push((insert_at, insert_at, rep));
    }

    edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut out = live_body.to_string();
    let mut last_start = usize::MAX;
    for (s, e, rep) in edits {
        if e > last_start || e > out.len() || s > e {
            return Err(Error::Invalid("overlapping_edits".into()));
        }
        if !out.is_char_boundary(s) || !out.is_char_boundary(e) {
            return Err(Error::Invalid("invalid_utf8_range".into()));
        }
        out.replace_range(s..e, &rep);
        last_start = s;
    }

    if !orphan_moved_comments.is_empty() {
        orphan_moved_comments.sort_by_key(|c| c.doc_order);
        for ch in orphan_moved_comments {
            if let SessionChangeOp::Comment { comment_body, .. } = &ch.op {
                let clean = escape_critic_comment(comment_body);
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push(' ');
                }
                out.push_str(&format!("{{>>{clean}<<}}"));
                if landed_ids.insert(ch.id.clone()) {
                    applied_comments += 1;
                }
            }
        }
    }

    if mode == DocxApplyMode::ImportAsCriticMarkup
        && applied_edits + applied_comments > 0
        && crate::critic::spans(&out).is_empty()
    {
        return Err(Error::Invalid("critic_verification_failed".into()));
    }

    Ok(ComposedScene {
        body: out,
        applied_changes: applied_edits,
        applied_comments,
        landed_change_ids: landed_ids,
    })
}

fn verified_para_range(
    live_body: &str,
    scene: &SessionScene,
    para_idx: usize,
) -> Result<(usize, usize)> {
    let block = scene
        .blocks
        .get(para_idx)
        .ok_or_else(|| Error::Invalid("anchor_missing".into()))?;
    let (b_start, b_end) = block
        .live_range
        .ok_or_else(|| Error::Invalid("anchor_missing".into()))?;
    if b_end > live_body.len()
        || b_start > b_end
        || !live_body.is_char_boundary(b_start)
        || !live_body.is_char_boundary(b_end)
    {
        return Err(Error::Invalid("invalid_utf8_range".into()));
    }
    Ok((b_start, b_end))
}

fn render_inline_piece(mode: DocxApplyMode, old_t: &str, new_t: &str) -> (String, bool) {
    match mode {
        DocxApplyMode::ApplyDirect => (new_t.to_string(), false),
        DocxApplyMode::ImportAsCriticMarkup => match (old_t.is_empty(), new_t.is_empty()) {
            (true, false) => (format!("{{++{}++}}", escape_critic_text(new_t)), true),
            (false, true) => (format!("{{--{}--}}", escape_critic_text(old_t)), true),
            (false, false) => (
                format!(
                    "{{~~{}~>{}~~}}",
                    escape_critic_text(old_t),
                    escape_critic_text(new_t)
                ),
                true,
            ),
            (true, true) => (String::new(), false),
        },
    }
}

fn render_insert_items(
    list: &[InsertItem<'_>],
    insert_comments: &HashMap<String, Vec<&SessionChange>>,
    applied_edits: &mut u32,
    applied_comments: &mut u32,
    landed_ids: &mut HashSet<String>,
) -> String {
    let mut pieces: Vec<String> = Vec::with_capacity(list.len());
    for item in list {
        let mut text = item.text.to_string();
        if let Some(c_list) = insert_comments.get(item.change_id) {
            for ch in c_list {
                if let SessionChangeOp::Comment { comment_body, .. } = &ch.op {
                    let clean = escape_critic_comment(comment_body);
                    text.push_str(&format!(" {{>>{clean}<<}}"));
                    if landed_ids.insert(ch.id.clone()) {
                        *applied_comments += 1;
                    }
                }
            }
        }
        pieces.push(text);
        if landed_ids.insert(item.change_id.to_string()) {
            *applied_edits += 1;
        }
    }
    pieces.join("\n\n")
}

fn compose_paragraph_immutable(
    live_para: &str,
    base_para: &str,
    mut span_edits: Vec<ParaSpanEdit>,
    mut comments: Vec<ParaComment<'_>>,
    mode: DocxApplyMode,
) -> Result<(String, Vec<String>, Vec<String>)> {
    span_edits.sort_by(|a, b| {
        a.orig_start
            .cmp(&b.orig_start)
            .then_with(|| a.orig_end.cmp(&b.orig_end))
            .then_with(|| a.doc_order.cmp(&b.doc_order))
    });

    let mut out = String::with_capacity(live_para.len());
    let mut rendered: Vec<RenderedEdit> = Vec::with_capacity(span_edits.len());
    let mut landed_edits = Vec::with_capacity(span_edits.len());
    let mut cursor = 0usize;

    for ed in span_edits {
        if ed.orig_start < cursor || ed.orig_end > live_para.len() || ed.orig_start > ed.orig_end {
            return Err(Error::Invalid("overlapping_edits".into()));
        }
        if ed.orig_start > cursor {
            out.push_str(&live_para[cursor..ed.orig_start]);
        }
        let mut piece = ed.replacement;
        if ed.is_move_insert {
            if !out.is_empty()
                && !out.ends_with(char::is_whitespace)
                && !piece.starts_with(char::is_whitespace)
            {
                piece.insert(0, ' ');
            }
            if ed.orig_end < live_para.len()
                && !live_para[ed.orig_end..].starts_with(char::is_whitespace)
                && !piece.ends_with(char::is_whitespace)
            {
                piece.push(' ');
            }
        }
        let out_start = out.len();
        out.push_str(&piece);
        let out_end = out.len();
        rendered.push(RenderedEdit {
            orig_start: ed.orig_start,
            orig_end: ed.orig_end,
            out_start,
            out_end,
            is_critic: ed.is_critic,
        });
        landed_edits.push(ed.change_id);
        cursor = ed.orig_end;
    }
    if cursor < live_para.len() {
        out.push_str(&live_para[cursor..]);
    }

    let mut landed_comments = Vec::with_capacity(comments.len());
    if !comments.is_empty() {
        let live_matches_base = live_para == base_para;
        let existing_critic = crate::critic::spans(live_para);
        let overlaps_critic = |s: usize, e: usize| -> bool {
            existing_critic.iter().any(|sp| {
                if s == e {
                    sp.from < s && s < sp.to
                } else {
                    s < sp.to && sp.from < e
                }
            })
        };
        comments.sort_by_key(|c| c.doc_order);
        let mut comment_ops: Vec<(usize, usize, String, String, usize)> = Vec::new();
        for cm in comments {
            let clean = escape_critic_comment(cm.comment_body);
            let bare_comment = format!("{{>>{clean}<<}}");
            let resolved_orig = if let Some(at) = cm.anchor_text.filter(|a| !a.is_empty()) {
                cm.anchor_span
                    .filter(|&(os, oe)| {
                        oe <= live_para.len()
                            && live_para.is_char_boundary(os)
                            && live_para.is_char_boundary(oe)
                            && !overlaps_critic(os, oe)
                            && ((live_matches_base && os <= oe)
                                || (os < oe
                                    && live_para.get(os..oe) == Some(at)
                                    && !splits_word(live_para, os, oe)))
                    })
                    .or_else(|| {
                        (live_para.matches(at).count() == 1)
                            .then(|| live_para.find(at).map(|abs| (abs, abs + at.len())))
                            .flatten()
                            .filter(|&(s, e)| {
                                !overlaps_critic(s, e)
                                    && (live_matches_base || !splits_word(live_para, s, e))
                            })
                    })
            } else {
                cm.anchor_span.and_then(|(os, _)| {
                    (live_matches_base
                        && os <= live_para.len()
                        && live_para.is_char_boundary(os)
                        && !overlaps_critic(os, os))
                    .then_some((os, os))
                })
            };
            if let Some((os, oe)) = resolved_orig {
                let overlapping_edit = rendered.iter().find(|r| {
                    if os == oe {
                        os >= r.orig_start && os <= r.orig_end
                    } else {
                        os < r.orig_end && r.orig_start < oe
                    }
                });
                if let Some(re) = overlapping_edit {
                    if mode == DocxApplyMode::ImportAsCriticMarkup && re.is_critic {
                        comment_ops.push((
                            re.out_end,
                            re.out_end,
                            bare_comment.clone(),
                            bare_comment,
                            cm.doc_order,
                        ));
                    } else {
                        comment_ops.push((
                            re.out_end,
                            re.out_end,
                            format!(" {bare_comment}"),
                            bare_comment,
                            cm.doc_order,
                        ));
                    }
                } else if os < oe
                    && let Some((ms, me)) = map_untouched_span(live_para, &rendered, os, oe)
                    && let Some(slice) = out.get(ms..me)
                {
                    let wrapped = format!("{{=={}==}}{bare_comment}", escape_critic_text(slice));
                    comment_ops.push((ms, me, wrapped, bare_comment, cm.doc_order));
                } else {
                    let pos = map_point(live_para, &rendered, oe);
                    comment_ops.push((
                        pos,
                        pos,
                        format!(" {bare_comment}"),
                        bare_comment,
                        cm.doc_order,
                    ));
                }
            } else {
                comment_ops.push((
                    out.len(),
                    out.len(),
                    format!(" {bare_comment}"),
                    bare_comment,
                    cm.doc_order,
                ));
            }
            landed_comments.push(cm.change_id.to_string());
        }

        comment_ops.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| b.4.cmp(&a.4))
        });
        let mut last_s = usize::MAX;
        for (cs, ce, rep, bare_comment, _) in comment_ops {
            if ce <= last_s
                && ce <= out.len()
                && out.is_char_boundary(cs)
                && out.is_char_boundary(ce)
            {
                out.replace_range(cs..ce, &rep);
                last_s = cs;
            } else {
                out.push(' ');
                out.push_str(&bare_comment);
            }
        }
    }

    let trimmed = if !live_para.is_empty()
        && rendered
            .iter()
            .any(|r| r.out_start == r.out_end && !r.is_critic)
    {
        out.trim().to_string()
    } else {
        out
    };
    Ok((trimmed, landed_edits, landed_comments))
}

fn map_untouched_span(
    live_para: &str,
    rendered: &[RenderedEdit],
    os: usize,
    oe: usize,
) -> Option<(usize, usize)> {
    if oe > live_para.len() || os >= oe {
        return None;
    }
    let mut delta: isize = 0;
    for r in rendered {
        if r.orig_end <= os {
            delta += (r.out_end - r.out_start) as isize - (r.orig_end - r.orig_start) as isize;
        } else if r.orig_start < oe {
            return None;
        }
    }
    let ms = (os as isize + delta).try_into().ok()?;
    let me = (oe as isize + delta).try_into().ok()?;
    Some((ms, me))
}

fn map_point(live_para: &str, rendered: &[RenderedEdit], pos: usize) -> usize {
    let clamped = pos.min(live_para.len());
    let mut delta: isize = 0;
    for r in rendered {
        if r.orig_end <= clamped {
            delta += (r.out_end - r.out_start) as isize - (r.orig_end - r.orig_start) as isize;
        } else if r.orig_start < clamped {
            return r.out_end;
        }
    }
    (clamped as isize + delta).max(0) as usize
}

fn append_trailing_comments(
    text: &mut String,
    comments: &[ParaComment<'_>],
    applied_comments: &mut u32,
    landed_ids: &mut HashSet<String>,
) {
    for cm in comments {
        let clean = escape_critic_comment(cm.comment_body);
        text.push_str(&format!(" {{>>{clean}<<}}"));
        if landed_ids.insert(cm.change_id.to_string()) {
            *applied_comments += 1;
        }
    }
}

fn splits_word(s: &str, start: usize, end: usize) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let left_split = start > 0
        && s.get(..start)
            .and_then(|p| p.chars().next_back())
            .is_some_and(is_word)
        && s.get(start..)
            .and_then(|p| p.chars().next())
            .is_some_and(is_word);
    let right_split = end < s.len()
        && s.get(..end)
            .and_then(|p| p.chars().next_back())
            .is_some_and(is_word)
        && s.get(end..)
            .and_then(|p| p.chars().next())
            .is_some_and(is_word);
    left_split || right_split
}

fn verify_or_relocate(
    para_text: &str,
    start: usize,
    end: usize,
    old_text: &str,
) -> Option<(usize, usize)> {
    if end <= para_text.len()
        && start <= end
        && para_text.is_char_boundary(start)
        && para_text.is_char_boundary(end)
        && para_text.get(start..end) == Some(old_text)
    {
        return Some((start, end));
    }
    if !old_text.is_empty() && para_text.matches(old_text).count() == 1 {
        let abs = para_text.find(old_text)?;
        return Some((abs, abs + old_text.len()));
    }
    None
}
