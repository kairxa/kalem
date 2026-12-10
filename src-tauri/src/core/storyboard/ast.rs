use serde::{Deserialize, Serialize};

use super::classify::{
    classify_script_line, ends_with_hard_break, is_continuation_indent, parse_block_header,
    parse_panel_header, parse_spread_meta_line, parse_standalone_image, trim_ascii_ws,
};
use super::mask::{
    Line, MaskInfo, build_mask, detect_newline, has_git_conflict_markers, split_lines,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoughSide {
    Leading,
    Trailing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Newline {
    Lf,
    CrLf,
}

impl Newline {
    pub fn as_str(self) -> &'static str {
        match self {
            Newline::Lf => "\n",
            Newline::CrLf => "\r\n",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Page,
    Spread,
    Blank,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpreadMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trail_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough_side: Option<RoughSide>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoughRef {
    pub alt: String,
    pub path: String,
    pub from: usize,
    pub to: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptLineKind {
    Blank,
    Masked,
    Beat,
    Dialogue,
    Sfx,
    Caption,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptLine {
    pub kind: ScriptLineKind,
    pub raw: String,
    pub eol: String,
    pub from: usize,
    pub to: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cues: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delimiter: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub continuation_raws: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelBlock {
    pub index: usize,
    pub raw_header: String,
    pub header_eol: String,
    pub label: Option<String>,
    pub from: usize,
    pub to: usize,
    pub lines: Vec<ScriptLine>,
    pub has_reveal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageBlock {
    pub index: usize,
    pub kind: BlockKind,
    pub raw_header: String,
    pub header_eol: String,
    pub label: Option<String>,
    pub from: usize,
    pub to: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread_meta: Option<SpreadMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread_meta_raw: Option<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<RoughRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough_underlay: Option<RoughRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prior_rough_leading: Option<RoughRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prior_rough_trailing: Option<RoughRef>,
    pub leading_lines: Vec<(String, String)>,
    pub panels: Vec<PanelBlock>,
    pub has_reveal: bool,
    pub critic_crosses_boundary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticKind {
    UnterminatedComment,
    CriticCrossesBlock,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    pub from: usize,
    pub to: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryboardDoc {
    pub has_bom: bool,
    pub newline: Newline,
    pub preamble: String,
    pub blocks: Vec<PageBlock>,
    pub diagnostics: Vec<Diagnostic>,
    pub has_conflict_markers: bool,
}

pub fn serialize_spread_meta(meta: &SpreadMeta) -> String {
    let sanitize = |s: &Option<String>| {
        s.as_ref().map(|v| {
            v.chars()
                .filter(|&c| c != '\r' && c != '\n')
                .collect::<String>()
        })
    };
    let clean = SpreadMeta {
        lead_label: sanitize(&meta.lead_label),
        trail_label: sanitize(&meta.trail_label),
        rough_side: meta.rough_side,
    };
    let json = serde_json::to_string(&clean).unwrap_or_else(|_| "{}".to_string());
    let escaped = json
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('-', "\\u002d");
    format!("<!-- spread-meta: {escaped} -->")
}

pub fn parse(body: &str, codex_names: &[String]) -> StoryboardDoc {
    let (has_bom, src, base) = match body.strip_prefix('\u{FEFF}') {
        Some(rest) => (true, rest, '\u{FEFF}'.len_utf8()),
        None => (false, body, 0),
    };
    let newline = detect_newline(src);
    let lines = split_lines(src, base);
    let mask = build_mask(src, &lines, base);
    let has_conflict_markers = has_git_conflict_markers(&lines, &mask.masked, base);

    let mut diagnostics = Vec::new();
    if let Some(pos) = mask.unterminated_comment {
        diagnostics.push(Diagnostic {
            kind: DiagnosticKind::UnterminatedComment,
            from: pos,
            to: body.len(),
        });
    }

    let mut crossing_spans: Vec<(usize, usize)> = Vec::new();
    for &(span_from, span_to, is_critic) in &mask.protected_spans {
        let inner = &src[span_from - base..span_to - base];
        if inner.lines().any(|l| parse_block_header(l).is_some()) {
            crossing_spans.push((span_from, span_to));
            if is_critic {
                diagnostics.push(Diagnostic {
                    kind: DiagnosticKind::CriticCrossesBlock,
                    from: span_from,
                    to: span_to,
                });
            }
        }
    }

    let mut header_indices: Vec<(usize, BlockKind, Option<String>)> = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        let rel = line.from - base;
        let is_masked = rel < mask.masked.len() && mask.masked[rel];
        if !is_masked && let Some((kind, label)) = parse_block_header(line.text) {
            header_indices.push((idx, kind, label));
        }
    }

    let preamble = if let Some(&(first_idx, _, _)) = header_indices.first() {
        src[..lines[first_idx].from - base].to_string()
    } else {
        src.to_string()
    };

    let mut blocks = Vec::with_capacity(header_indices.len());
    for (block_idx, &(line_idx, kind, ref label)) in header_indices.iter().enumerate() {
        let end_line_idx = header_indices
            .get(block_idx + 1)
            .map_or(lines.len(), |&(next_idx, _, _)| next_idx);
        blocks.push(parse_block(
            block_idx,
            kind,
            label.clone(),
            &lines[line_idx..end_line_idx],
            base,
            &mask,
            &crossing_spans,
            codex_names,
        ));
    }

    StoryboardDoc {
        has_bom,
        newline,
        preamble,
        blocks,
        diagnostics,
        has_conflict_markers,
    }
}

#[allow(clippy::too_many_arguments)]
fn parse_block(
    block_idx: usize,
    kind: BlockKind,
    label: Option<String>,
    block_lines: &[Line<'_>],
    base: usize,
    mask: &MaskInfo,
    crossing_spans: &[(usize, usize)],
    codex_names: &[String],
) -> PageBlock {
    let header = &block_lines[0];
    let block_from = header.from;
    let block_to = block_lines.last().map_or(header.to, |l| l.to);

    let mut spread_meta = None;
    let mut spread_meta_raw = None;
    let mut cursor = 1usize;
    if kind == BlockKind::Spread
        && cursor < block_lines.len()
        && let Some(meta) = parse_spread_meta_line(block_lines[cursor].text)
    {
        spread_meta = Some(meta);
        spread_meta_raw = Some((
            block_lines[cursor].text.to_string(),
            block_lines[cursor].eol.to_string(),
        ));
        cursor += 1;
    }

    let mut panel_starts: Vec<(usize, Option<String>)> = Vec::new();
    for (offset, line) in block_lines[cursor..].iter().enumerate() {
        let rel = line.from - base;
        let is_masked = rel < mask.masked.len() && mask.masked[rel];
        if !is_masked && let Some(panel_label) = parse_panel_header(line.text) {
            panel_starts.push((cursor + offset, panel_label));
        }
    }

    let leading_end = panel_starts
        .first()
        .map_or(block_lines.len(), |&(idx, _)| idx);
    let mut rough = None;
    let mut rough_underlay = None;
    let mut prior_rough_leading = None;
    let mut prior_rough_trailing = None;
    let mut leading_lines = Vec::new();

    for line in &block_lines[cursor..leading_end] {
        let rel = line.from - base;
        let is_masked = rel < mask.masked.len() && mask.masked[rel];
        if !is_masked && let Some(img) = parse_standalone_image(line.text, line.from, line.to) {
            match img.alt.as_str() {
                "rough" if rough.is_none() => rough = Some(img),
                "rough underlay" if rough_underlay.is_none() => rough_underlay = Some(img),
                "prior rough (leading)" if prior_rough_leading.is_none() => {
                    prior_rough_leading = Some(img);
                }
                "prior rough (trailing)" if prior_rough_trailing.is_none() => {
                    prior_rough_trailing = Some(img);
                }
                _ => {}
            }
        }
        leading_lines.push((line.text.to_string(), line.eol.to_string()));
    }

    let mut panels = Vec::with_capacity(panel_starts.len());
    let mut block_has_reveal = false;
    for (p_idx, &(p_start, ref p_label)) in panel_starts.iter().enumerate() {
        let p_end = panel_starts
            .get(p_idx + 1)
            .map_or(block_lines.len(), |&(next, _)| next);
        let panel = parse_panel(
            p_idx,
            p_label.clone(),
            &block_lines[p_start..p_end],
            base,
            mask,
            codex_names,
        );
        if panel.has_reveal {
            block_has_reveal = true;
        }
        panels.push(panel);
    }

    let critic_crosses_boundary = crossing_spans
        .iter()
        .any(|&(sf, st)| sf < block_to && st > block_from);

    PageBlock {
        index: block_idx,
        kind,
        raw_header: header.text.to_string(),
        header_eol: header.eol.to_string(),
        label,
        from: block_from,
        to: block_to,
        spread_meta,
        spread_meta_raw,
        rough,
        rough_underlay,
        prior_rough_leading,
        prior_rough_trailing,
        leading_lines,
        panels,
        has_reveal: block_has_reveal,
        critic_crosses_boundary,
    }
}

fn parse_panel(
    p_idx: usize,
    label: Option<String>,
    p_lines: &[Line<'_>],
    base: usize,
    mask: &MaskInfo,
    codex_names: &[String],
) -> PanelBlock {
    let p_header = &p_lines[0];
    let mut script_lines: Vec<ScriptLine> = Vec::new();
    let mut panel_has_reveal = false;

    for line in &p_lines[1..] {
        let rel = line.from - base;
        let is_masked = rel < mask.masked.len() && mask.masked[rel];
        if try_append_continuation(&mut script_lines, line, is_masked, mask, codex_names) {
            continue;
        }
        let parsed = if is_masked {
            ScriptLine {
                kind: ScriptLineKind::Masked,
                raw: line.text.to_string(),
                eol: line.eol.to_string(),
                from: line.from,
                to: line.to,
                cues: Vec::new(),
                speaker: None,
                modifier: None,
                delimiter: None,
                text: trim_ascii_ws(line.text).to_string(),
                continuation_raws: Vec::new(),
            }
        } else {
            classify_script_line(line, codex_names)
        };
        if parsed.cues.iter().any(|c| c == "reveal") {
            panel_has_reveal = true;
        }
        script_lines.push(parsed);
    }

    PanelBlock {
        index: p_idx,
        raw_header: p_header.text.to_string(),
        header_eol: p_header.eol.to_string(),
        label,
        from: p_header.from,
        to: p_lines.last().map_or(p_header.to, |l| l.to),
        lines: script_lines,
        has_reveal: panel_has_reveal,
    }
}

fn try_append_continuation(
    script_lines: &mut [ScriptLine],
    line: &Line<'_>,
    is_masked: bool,
    mask: &MaskInfo,
    codex_names: &[String],
) -> bool {
    let Some(prev) = script_lines.last_mut() else {
        return false;
    };
    if !matches!(prev.kind, ScriptLineKind::Blank | ScriptLineKind::Masked) {
        let continues_open_span = mask
            .protected_spans
            .iter()
            .any(|&(sf, st, _)| sf >= prev.from && sf < prev.to && st > prev.to && line.from < st);
        if continues_open_span {
            prev.text.push('\n');
            prev.text.push_str(trim_ascii_ws(line.text));
            prev.to = line.to;
            prev.continuation_raws
                .push((line.text.to_string(), line.eol.to_string()));
            return true;
        }
    }
    if is_masked
        || !matches!(
            prev.kind,
            ScriptLineKind::Dialogue | ScriptLineKind::Caption | ScriptLineKind::Sfx
        )
    {
        return false;
    }
    let prev_raw_tail = prev
        .continuation_raws
        .last()
        .map_or(prev.raw.as_str(), |(r, _)| r.as_str());
    let prev_hard = ends_with_hard_break(prev_raw_tail);
    let cur_trimmed = trim_ascii_ws(line.text);
    if cur_trimmed.is_empty() || (!prev_hard && !is_continuation_indent(line.text)) {
        return false;
    }
    let candidate = classify_script_line(line, codex_names);
    if matches!(
        candidate.kind,
        ScriptLineKind::Dialogue | ScriptLineKind::Caption | ScriptLineKind::Sfx
    ) {
        return false;
    }
    if prev_hard {
        let stripped = prev.text.trim_end_matches([' ', '\t']);
        if let Some(without_bs) = stripped.strip_suffix('\\') {
            prev.text = without_bs.to_string();
        }
    }
    prev.text.push('\n');
    prev.text.push_str(cur_trimmed);
    prev.to = line.to;
    prev.continuation_raws
        .push((line.text.to_string(), line.eol.to_string()));
    true
}

pub fn serialize(doc: &StoryboardDoc) -> String {
    let mut out = String::new();
    if doc.has_bom {
        out.push('\u{FEFF}');
    }
    out.push_str(&doc.preamble);
    for block in &doc.blocks {
        out.push_str(&block.raw_header);
        out.push_str(&block.header_eol);
        if let Some((raw, eol)) = &block.spread_meta_raw {
            out.push_str(raw);
            out.push_str(eol);
        } else if let Some(meta) = &block.spread_meta {
            out.push_str(&serialize_spread_meta(meta));
            out.push_str(doc.newline.as_str());
        }
        for (raw, eol) in &block.leading_lines {
            out.push_str(raw);
            out.push_str(eol);
        }
        for panel in &block.panels {
            out.push_str(&panel.raw_header);
            out.push_str(&panel.header_eol);
            for line in &panel.lines {
                out.push_str(&line.raw);
                out.push_str(&line.eol);
                for (cont_raw, cont_eol) in &line.continuation_raws {
                    out.push_str(cont_raw);
                    out.push_str(cont_eol);
                }
            }
        }
    }
    out
}

pub fn strip_for_ai(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    for chunk in body.split_inclusive('\n') {
        let trimmed = chunk.trim_end_matches(['\r', '\n']);
        let t = trim_ascii_ws(trimmed);
        if let Some(inner) = t.strip_prefix("<!--").and_then(|s| s.strip_suffix("-->"))
            && trim_ascii_ws(inner).starts_with("spread-meta:")
        {
            continue;
        }
        if let Some(img) = parse_standalone_image(trimmed, 0, trimmed.len())
            && (img.alt == "rough"
                || img.alt == "rough underlay"
                || img.alt.starts_with("prior rough"))
        {
            continue;
        }
        out.push_str(chunk);
    }
    out
}
