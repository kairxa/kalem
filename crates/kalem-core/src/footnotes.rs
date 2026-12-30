use std::collections::{HashMap, HashSet};

use comrak::nodes::{AstNode, NodeValue};
use comrak::{Arena, Options, parse_document};

use crate::critic::{self, CriticKind};
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootnoteDefSpan {
    pub raw_label: String,
    pub norm_label: String,
    pub start: usize,
    pub end: usize,
    pub label_start: usize,
    pub label_end: usize,
    pub refs_in_def: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootnoteRefSpan {
    pub raw_label: String,
    pub norm_label: String,
    pub start: usize,
    pub end: usize,
    pub label_start: usize,
    pub label_end: usize,
    pub in_def: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct FootnoteAnalysis {
    pub defs: Vec<FootnoteDefSpan>,
    pub refs: Vec<FootnoteRefSpan>,
    pub unresolved_refs: Vec<FootnoteRefSpan>,
    pub defined_norms: HashSet<String>,
}

fn fold_unicode_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            'ß' | 'ẞ' => out.push_str("ss"),
            'İ' => out.push_str("i\u{0307}"),
            'ς' | 'Σ' => out.push('σ'),
            'µ' => out.push('μ'),
            'ſ' => out.push('s'),
            'ι' => out.push('ι'),
            'K' => out.push('k'),
            'Å' => out.push('å'),
            'ﬀ' => out.push_str("ff"),
            'ﬁ' => out.push_str("fi"),
            'ﬂ' => out.push_str("fl"),
            'ﬃ' => out.push_str("ffi"),
            'ﬄ' => out.push_str("ffl"),
            'ﬅ' | 'ﬆ' => out.push_str("st"),
            'ŉ' => out.push_str("\u{02bc}n"),
            'ǰ' => out.push_str("j\u{030c}"),
            'ẖ' => out.push_str("h\u{0331}"),
            'ẗ' => out.push_str("t\u{0308}"),
            'ẘ' => out.push_str("w\u{030a}"),
            'ẙ' => out.push_str("y\u{030a}"),
            'ẚ' => out.push_str("a\u{02be}"),
            _ => {
                for lc in ch.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out
}

pub fn normalize_footnote_label(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    fold_unicode_case(&collapsed)
}

pub fn cm_utf16_to_body_byte(body: &str, split_utf16: u32) -> Result<usize> {
    let target = split_utf16 as usize;
    let bytes = body.as_bytes();
    let mut i = 0usize;
    let mut u16_pos = 0usize;
    while i < bytes.len() {
        if u16_pos == target {
            return Ok(i);
        }
        if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
            u16_pos += 1;
            i += 2;
            continue;
        }
        let ch = body[i..]
            .chars()
            .next()
            .ok_or_else(|| Error::Invalid("invalid_split_offset".into()))?;
        let step = ch.len_utf16();
        if u16_pos + step > target {
            return Err(Error::Invalid("invalid_split_offset".into()));
        }
        u16_pos += step;
        i += ch.len_utf8();
    }
    if u16_pos == target {
        Ok(bytes.len())
    } else {
        Err(Error::Invalid("invalid_split_offset".into()))
    }
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    starts
}

fn sourcepos_to_bytes(
    text: &str,
    starts: &[usize],
    sp: comrak::nodes::Sourcepos,
) -> Option<(usize, usize)> {
    if sp.start.line == 0 || sp.end.line == 0 {
        return None;
    }
    let s_line = starts.get(sp.start.line - 1).copied()?;
    let e_line = starts.get(sp.end.line - 1).copied()?;
    let start = (s_line + sp.start.column.saturating_sub(1)).min(text.len());
    let mut end = (e_line + sp.end.column).min(text.len());
    if end < text.len()
        && text.as_bytes()[end] == b'\r'
        && text.as_bytes().get(end + 1) == Some(&b'\n')
    {
        end += 2;
    } else if end < text.len() && text.as_bytes()[end] == b'\n' {
        end += 1;
    }
    let start = clamp_char_boundary(text, start);
    let end = clamp_char_boundary(text, end);
    (start <= end).then_some((start, end))
}

fn clamp_char_boundary(s: &str, mut pos: usize) -> usize {
    pos = pos.min(s.len());
    while pos > 0 && !s.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

fn comrak_dialect_options() -> Options<'static> {
    let mut o = Options::default();
    o.extension.strikethrough = true;
    o.extension.autolink = true;
    o.extension.footnotes = true;
    o.extension.table = false;
    o.parse.leave_footnote_definitions = true;
    o
}

fn mask_critic_excluded(body: &str) -> String {
    let spans = critic::spans(body);
    let mut out = body.as_bytes().to_vec();
    for sp in spans {
        if matches!(sp.kind, CriticKind::Comment | CriticKind::Delete) {
            for b in &mut out[sp.from..sp.to] {
                if *b != b'\n' && *b != b'\r' {
                    *b = b' ';
                }
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| body.to_string())
}

fn is_escaped_at(bytes: &[u8], pos: usize) -> bool {
    let mut count = 0usize;
    let mut i = pos;
    while i > 0 {
        i -= 1;
        if bytes[i] == b'\\' {
            count += 1;
        } else {
            break;
        }
    }
    count % 2 == 1
}

fn scan_code_exclusions(text: &str) -> Vec<(usize, usize)> {
    let starts = line_starts(text);
    let arena = Arena::new();
    let root = parse_document(&arena, text, &comrak_dialect_options());
    let mut excluded = Vec::new();
    for node in root.descendants() {
        let data = node.data.borrow();
        if matches!(data.value, NodeValue::CodeBlock(_) | NodeValue::Code(_))
            && let Some(range) = sourcepos_to_bytes(text, &starts, data.sourcepos)
        {
            excluded.push(range);
        }
    }
    excluded
}

fn in_ranges(ranges: &[(usize, usize)], pos: usize) -> bool {
    ranges.iter().any(|&(s, e)| pos >= s && pos < e)
}

fn parse_top_level_defs(
    masked: &str,
    code_ranges: &[(usize, usize)],
) -> Result<Vec<FootnoteDefSpan>> {
    let bytes = masked.as_bytes();
    let starts = line_starts(masked);
    let mut defs: Vec<FootnoteDefSpan> = Vec::new();
    let mut seen_norms: HashSet<String> = HashSet::new();

    let mut li = 0usize;
    while li < starts.len() {
        let ls = starts[li];
        let le = starts.get(li + 1).copied().unwrap_or(masked.len());
        if in_ranges(code_ranges, ls) {
            li += 1;
            continue;
        }
        let line = &masked[ls..le];
        let indent = line.bytes().take_while(|&b| b == b' ').count();
        if indent <= 3 && line[indent..].starts_with("[^") {
            let after_open = ls + indent + 2;
            if let Some(close_rel) = masked[after_open..le].find("]:") {
                let raw_label = &masked[after_open..after_open + close_rel];
                if !raw_label.trim().is_empty()
                    && !raw_label.contains('[')
                    && !raw_label.contains(']')
                    && !raw_label.contains('\n')
                    && !raw_label.contains('\r')
                {
                    let norm_label = normalize_footnote_label(raw_label);
                    if !seen_norms.insert(norm_label.clone()) {
                        return Err(Error::Invalid("ambiguous_duplicate_footnotes".into()));
                    }
                    let mut end_li = li + 1;
                    let mut last_content_end = le;
                    while end_li < starts.len() {
                        let next_s = starts[end_li];
                        let next_e = starts.get(end_li + 1).copied().unwrap_or(masked.len());
                        let next_line = &masked[next_s..next_e];
                        let trimmed = next_line.trim();
                        if trimmed.is_empty() {
                            end_li += 1;
                            continue;
                        }
                        if next_line.starts_with("    ") || next_line.starts_with('\t') {
                            last_content_end = next_e;
                            end_li += 1;
                            continue;
                        }
                        break;
                    }
                    let def_end = last_content_end;
                    defs.push(FootnoteDefSpan {
                        raw_label: raw_label.to_string(),
                        norm_label,
                        start: ls,
                        end: def_end,
                        label_start: after_open,
                        label_end: after_open + close_rel,
                        refs_in_def: Vec::new(),
                    });
                    li = end_li;
                    continue;
                }
            }
        }
        li += 1;
    }
    let _ = bytes;
    Ok(defs)
}

pub fn parse_footnotes(body: &str) -> Result<FootnoteAnalysis> {
    let masked = mask_critic_excluded(body);
    let code_ranges = scan_code_exclusions(&masked);
    let mut defs = parse_top_level_defs(&masked, &code_ranges)?;
    let defined_norms: HashSet<String> = defs.iter().map(|d| d.norm_label.clone()).collect();

    let mut refs = Vec::new();
    let mut unresolved_refs = Vec::new();
    let bytes = masked.as_bytes();
    let mut i = 0usize;
    while i + 3 < bytes.len() {
        if bytes[i] == b'['
            && bytes[i + 1] == b'^'
            && !is_escaped_at(bytes, i)
            && !in_ranges(&code_ranges, i)
            && let Some(rel_close) = masked[i + 2..].find(']')
        {
            let label_start = i + 2;
            let label_end = label_start + rel_close;
            let raw_label = &masked[label_start..label_end];
            let after_bracket = label_end + 1;
            let is_def_head = bytes.get(after_bracket) == Some(&b':')
                && defs
                    .iter()
                    .any(|d| d.label_start == label_start && d.label_end == label_end);
            if !is_def_head
                && !raw_label.trim().is_empty()
                && !raw_label.contains('[')
                && !raw_label.contains('\n')
                && !raw_label.contains('\r')
            {
                let norm_label = normalize_footnote_label(raw_label);
                let in_def = defs
                    .iter()
                    .find(|d| i >= d.start && after_bracket <= d.end)
                    .map(|d| d.norm_label.clone());
                let span = FootnoteRefSpan {
                    raw_label: raw_label.to_string(),
                    norm_label: norm_label.clone(),
                    start: i,
                    end: after_bracket,
                    label_start,
                    label_end,
                    in_def: in_def.clone(),
                };
                if defined_norms.contains(&norm_label) {
                    if let Some(ref owner) = in_def
                        && let Some(def) = defs.iter_mut().find(|d| &d.norm_label == owner)
                    {
                        def.refs_in_def.push(norm_label);
                    }
                    refs.push(span);
                } else {
                    unresolved_refs.push(span);
                }
                i = after_bracket;
                continue;
            }
        }
        i += 1;
    }

    Ok(FootnoteAnalysis {
        defs,
        refs,
        unresolved_refs,
        defined_norms,
    })
}

pub fn transitive_closure(defs: &[FootnoteDefSpan], seeds: &HashSet<String>) -> HashSet<String> {
    let by_norm: HashMap<&str, &FootnoteDefSpan> =
        defs.iter().map(|d| (d.norm_label.as_str(), d)).collect();
    let mut visited = HashSet::new();
    let mut stack: Vec<String> = seeds.iter().cloned().collect();
    while let Some(cur) = stack.pop() {
        if !visited.insert(cur.clone()) {
            continue;
        }
        if let Some(def) = by_norm.get(cur.as_str()) {
            for next in &def.refs_in_def {
                if !visited.contains(next) {
                    stack.push(next.clone());
                }
            }
        }
    }
    visited
}

pub fn validate_split_offset(body: &str, split_byte: usize) -> Result<()> {
    if split_byte == 0 || split_byte >= body.len() || !body.is_char_boundary(split_byte) {
        return Err(Error::Invalid("invalid_split_offset".into()));
    }
    let critic_spans = critic::spans(body);
    for sp in &critic_spans {
        if sp.from < split_byte && split_byte < sp.to {
            return Err(Error::Invalid("split_inside_critic_markup".into()));
        }
    }
    for (idx, sp) in critic_spans.iter().enumerate() {
        if critic::anchored(&critic_spans, idx) && split_byte == sp.from {
            return Err(Error::Invalid("split_inside_critic_markup".into()));
        }
    }

    let analysis = parse_footnotes(body)?;
    for def in &analysis.defs {
        if def.start < split_byte && split_byte < def.end {
            return Err(Error::Invalid("split_inside_markup".into()));
        }
    }
    for r in analysis.refs.iter().chain(&analysis.unresolved_refs) {
        if r.start < split_byte && split_byte < r.end {
            return Err(Error::Invalid("split_inside_markup".into()));
        }
    }
    for sp in crate::furigana::spans(body) {
        if sp.from < split_byte && split_byte < sp.to {
            return Err(Error::Invalid("split_inside_markup".into()));
        }
    }

    let masked = mask_critic_excluded(body);
    let starts = line_starts(&masked);
    let arena = Arena::new();
    let root = parse_document(&arena, &masked, &comrak_dialect_options());
    check_ast_split_safety(root, &masked, &starts, split_byte)
}

fn check_ast_split_safety<'a>(
    root: &'a AstNode<'a>,
    text: &str,
    starts: &[usize],
    split_byte: usize,
) -> Result<()> {
    for node in root.descendants() {
        let data = node.data.borrow();
        let forbidden = matches!(
            data.value,
            NodeValue::Heading(_)
                | NodeValue::List(_)
                | NodeValue::Item(_)
                | NodeValue::BlockQuote
                | NodeValue::CodeBlock(_)
                | NodeValue::Code(_)
                | NodeValue::Link(_)
                | NodeValue::Image(_)
                | NodeValue::Emph
                | NodeValue::Strong
                | NodeValue::Strikethrough
                | NodeValue::FootnoteDefinition(_)
                | NodeValue::FootnoteReference(_)
        );
        if forbidden
            && let Some((s, e)) = sourcepos_to_bytes(text, starts, data.sourcepos)
            && s < split_byte
            && split_byte < e
        {
            return Err(Error::Invalid("split_inside_markup".into()));
        }
    }
    Ok(())
}

fn is_scene_break_line(line: &str) -> bool {
    let t = line.trim();
    matches!(t, "* * *" | "***" | "---" | "\u{2042}" | "\u{2767}")
}

fn trim_boundary_blank_lines_end(s: &str) -> &str {
    let mut end = s.len();
    loop {
        let slice = &s[..end];
        if let Some(before) = slice.strip_suffix("\r\n") {
            let last_line = before.rsplit(['\n', '\r']).next().unwrap_or(before);
            if last_line.trim().is_empty() || is_scene_break_line(last_line) {
                end = before.len() - last_line.len();
                continue;
            }
            end = before.len();
            continue;
        }
        if let Some(before) = slice.strip_suffix('\n') {
            let last_line = before.rsplit('\n').next().unwrap_or(before);
            if last_line.trim().is_empty() || is_scene_break_line(last_line) {
                end = before.len() - last_line.len();
                continue;
            }
            end = before.len();
            continue;
        }
        let last_line = slice.rsplit('\n').next().unwrap_or(slice);
        if last_line.trim().is_empty() || is_scene_break_line(last_line) {
            let next_end = slice.len() - last_line.len();
            if next_end < end {
                end = next_end;
                continue;
            }
        }
        break;
    }
    &s[..end]
}

fn trim_boundary_blank_lines_start(s: &str) -> &str {
    let mut start = 0usize;
    loop {
        let slice = &s[start..];
        let Some(nl) = slice.find('\n') else {
            if slice.trim().is_empty() || is_scene_break_line(slice) {
                return "";
            }
            break;
        };
        let line = &slice[..nl];
        if line.trim().is_empty() || is_scene_break_line(line) {
            start += nl + 1;
            continue;
        }
        break;
    }
    &s[start..]
}

fn remove_ranges(text: &str, ranges: &[(usize, usize)]) -> String {
    let mut sorted = ranges.to_vec();
    sorted.sort_by_key(|r| r.0);
    let mut out = String::with_capacity(text.len());
    let mut cur = 0usize;
    for (s, e) in sorted {
        if s < cur || e > text.len() || s > e {
            continue;
        }
        out.push_str(&text[cur..s]);
        cur = e;
    }
    if cur < text.len() {
        out.push_str(&text[cur..]);
    }
    out
}

pub fn split_body_with_footnotes(body: &str, split_byte: usize) -> Result<(String, String)> {
    validate_split_offset(body, split_byte)?;
    let nl = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let analysis = parse_footnotes(body)?;

    let mut refs_left: HashSet<String> = HashSet::new();
    let mut refs_right: HashSet<String> = HashSet::new();
    for r in &analysis.refs {
        if r.in_def.is_some() {
            continue;
        }
        if r.end <= split_byte {
            refs_left.insert(r.norm_label.clone());
        } else {
            refs_right.insert(r.norm_label.clone());
        }
    }

    let needed_left = transitive_closure(&analysis.defs, &refs_left);
    let needed_right = transitive_closure(&analysis.defs, &refs_right);

    let all_def_ranges: Vec<(usize, usize)> =
        analysis.defs.iter().map(|d| (d.start, d.end)).collect();
    let left_def_ranges: Vec<(usize, usize)> = all_def_ranges
        .iter()
        .copied()
        .filter(|&(s, e)| e <= split_byte && s < e)
        .collect();
    let right_def_ranges: Vec<(usize, usize)> = all_def_ranges
        .iter()
        .copied()
        .filter(|&(s, e)| s >= split_byte && s < e)
        .map(|(s, e)| (s - split_byte, e - split_byte))
        .collect();

    let raw_left_prose = remove_ranges(&body[..split_byte], &left_def_ranges);
    let raw_right_prose = remove_ranges(&body[split_byte..], &right_def_ranges);

    let left_prose = trim_boundary_blank_lines_end(&raw_left_prose);
    let right_prose = trim_boundary_blank_lines_start(&raw_right_prose);

    if left_prose.trim().is_empty() || right_prose.trim().is_empty() {
        return Err(Error::Invalid("split_empty_half".into()));
    }

    let mut left_defs = Vec::new();
    let mut right_defs = Vec::new();
    for def in &analysis.defs {
        let in_l = needed_left.contains(&def.norm_label);
        let in_r = needed_right.contains(&def.norm_label);
        let raw_def = body[def.start..def.end].trim_end_matches(['\r', '\n']);
        if in_l || (!in_r && def.end <= split_byte) {
            left_defs.push(raw_def);
        }
        if in_r || (!in_l && def.start >= split_byte) {
            right_defs.push(raw_def);
        }
    }

    let build_part = |prose: &str, defs: &[&str]| -> String {
        let mut out = prose.to_string();
        if !defs.is_empty() {
            out.push_str(nl);
            out.push_str(nl);
            out.push_str(&defs.join(&format!("{nl}{nl}")));
        }
        out
    };

    Ok((
        build_part(left_prose, &left_defs),
        build_part(right_prose, &right_defs),
    ))
}

pub fn disambiguate_footnotes_for_merge(bodies: &[String]) -> Result<(Vec<String>, u32)> {
    let mut analyses = Vec::with_capacity(bodies.len());
    for b in bodies {
        analyses.push(parse_footnotes(b)?);
    }

    let mut reserved: HashSet<String> = HashSet::new();
    let mut unresolved_by_scene: Vec<HashSet<String>> = Vec::with_capacity(analyses.len());
    for a in &analyses {
        let mut u = HashSet::new();
        for d in &a.defs {
            reserved.insert(d.norm_label.clone());
        }
        for r in &a.refs {
            reserved.insert(r.norm_label.clone());
        }
        for r in &a.unresolved_refs {
            reserved.insert(r.norm_label.clone());
            u.insert(r.norm_label.clone());
        }
        unresolved_by_scene.push(u);
    }

    let mut claimed_defs: HashSet<String> = HashSet::new();
    let mut renamed_count = 0u32;
    let mut out_bodies = Vec::with_capacity(bodies.len());

    for (idx, (body, analysis)) in bodies.iter().zip(&analyses).enumerate() {
        let mut rename_map: HashMap<String, String> = HashMap::new();
        for def in &analysis.defs {
            let other_has_unresolved = unresolved_by_scene
                .iter()
                .enumerate()
                .any(|(j, set)| j != idx && set.contains(&def.norm_label));
            let needs_rename = claimed_defs.contains(&def.norm_label) || other_has_unresolved;
            if needs_rename {
                let mut suffix = 2u32;
                let fresh = loop {
                    let cand = format!("{}-{suffix}", def.raw_label);
                    let norm_cand = normalize_footnote_label(&cand);
                    if !reserved.contains(&norm_cand) {
                        reserved.insert(norm_cand.clone());
                        claimed_defs.insert(norm_cand);
                        break cand;
                    }
                    suffix += 1;
                };
                rename_map.insert(def.norm_label.clone(), fresh);
                renamed_count += 1;
            } else {
                claimed_defs.insert(def.norm_label.clone());
            }
        }

        if rename_map.is_empty() {
            out_bodies.push(body.clone());
            continue;
        }

        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        for def in &analysis.defs {
            if let Some(new_lbl) = rename_map.get(&def.norm_label) {
                edits.push((def.label_start, def.label_end, new_lbl.clone()));
            }
        }
        for r in &analysis.refs {
            if let Some(new_lbl) = rename_map.get(&r.norm_label) {
                edits.push((r.label_start, r.label_end, new_lbl.clone()));
            }
        }
        edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        let mut rewritten = body.clone();
        for (s, e, rep) in edits {
            rewritten.replace_range(s..e, &rep);
        }
        out_bodies.push(rewritten);
    }

    Ok((out_bodies, renamed_count))
}
