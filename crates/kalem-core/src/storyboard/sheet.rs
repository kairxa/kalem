use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::ast::{BlockKind, ScriptLineKind, StoryboardDoc};
use super::engine::SpreadLayout;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SheetMode {
    Balloons,
    Lettering,
    Full,
}

pub fn strip_lettering_markup(input: &str) -> String {
    let mut s = strip_html_comments(input);
    s = resolve_critic_inline(&s);
    s = crate::furigana::strip_to_base(&s);
    s = strip_footnotes(&s);
    s = strip_markdown_links(&s);
    s = strip_inline_code(&s);
    s = strip_emphasis(&s);
    s.split('\n')
        .map(|line| {
            let t = line.trim_end_matches([' ', '\t']);
            let t = t.strip_suffix('\\').unwrap_or(t);
            t.trim_matches([' ', '\t'])
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn strip_html_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        if let Some(end) = after.find("-->") {
            rest = &after[end + 3..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn resolve_critic_inline(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let rest = &input[i..];
        if let Some(after) = rest.strip_prefix("{++")
            && let Some(end) = after.find("++}")
        {
            out.push_str(&after[..end]);
            i += 3 + end + 3;
            continue;
        }
        if let Some(after) = rest.strip_prefix("{--")
            && let Some(end) = after.find("--}")
        {
            i += 3 + end + 3;
            continue;
        }
        if let Some(after) = rest.strip_prefix("{~~")
            && let Some(end) = after.find("~~}")
            && let Some(arrow) = after[..end].find("~>")
        {
            out.push_str(&after[arrow + 2..end]);
            i += 3 + end + 3;
            continue;
        }
        if let Some(after) = rest.strip_prefix("{==")
            && let Some(end) = after.find("==}")
        {
            out.push_str(&after[..end]);
            i += 3 + end + 3;
            continue;
        }
        if let Some(after) = rest.strip_prefix("{>>")
            && let Some(end) = after.find("<<}")
        {
            i += 3 + end + 3;
            continue;
        }
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn strip_footnotes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let rest = &input[i..];
        if let Some(after) = rest.strip_prefix("[^")
            && let Some(close) = after.find(']')
            && close > 0
            && !after[..close].contains([' ', '\t', '\n', '['])
            && !after[close + 1..].starts_with(':')
        {
            i += 2 + close + 1;
            continue;
        }
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn strip_markdown_links(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let rest = &input[i..];
        if let Some(after) = rest.strip_prefix("[[")
            && let Some(close) = after.find("]]")
        {
            let inner = &after[..close];
            let label = inner.split_once('|').map_or(inner, |(_, l)| l);
            out.push_str(label);
            i += 2 + close + 2;
            continue;
        }
        if let Some(after) = rest.strip_prefix('[')
            && let Some(close_bracket) = after.find("](")
        {
            let label = &after[..close_bracket];
            let url_part = &after[close_bracket + 2..];
            if let Some(close_paren) = url_part.find(')')
                && !label.contains('\n')
            {
                out.push_str(label);
                i += 1 + close_bracket + 2 + close_paren + 1;
                continue;
            }
        }
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn strip_inline_code(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let n = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            let mut j = i + n;
            let mut found = None;
            while j < bytes.len() {
                if bytes[j] == b'`' {
                    let m = bytes[j..].iter().take_while(|&&b| b == b'`').count();
                    if m == n {
                        found = Some(j);
                        break;
                    }
                    j += m;
                } else {
                    j += 1;
                }
            }
            if let Some(end) = found {
                out.push_str(&input[i + n..end]);
                i = end + n;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn strip_delim_pair(input: &str, delim: &str, require_word_edge: bool) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let rest = &input[i..];
        if let Some(after) = rest.strip_prefix(delim)
            && !after.starts_with([' ', '\t', '\n'])
        {
            let prev_ok = if require_word_edge {
                out.chars().last().is_none_or(|c| !c.is_alphanumeric())
            } else {
                true
            };
            if prev_ok && let Some(end) = find_closing_delim(after, delim, require_word_edge) {
                let inner = &after[..end];
                if !inner.is_empty() && !inner.ends_with([' ', '\t', '\n']) {
                    out.push_str(inner);
                    i += delim.len() + end + delim.len();
                    continue;
                }
            }
        }
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn find_closing_delim(after: &str, delim: &str, require_word_edge: bool) -> Option<usize> {
    let mut pos = 0;
    while let Some(rel) = after[pos..].find(delim) {
        let idx = pos + rel;
        let next_pos = idx + delim.len();
        let next_ok = if require_word_edge {
            after[next_pos..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_alphanumeric())
        } else {
            true
        };
        if idx > 0 && next_ok && !after[..idx].ends_with([' ', '\t', '\n']) {
            return Some(idx);
        }
        pos = next_pos;
    }
    None
}

fn strip_emphasis(input: &str) -> String {
    let mut s = strip_delim_pair(input, "***", false);
    s = strip_delim_pair(&s, "___", true);
    s = strip_delim_pair(&s, "**", false);
    s = strip_delim_pair(&s, "__", true);
    s = strip_delim_pair(&s, "~~", false);
    s = strip_delim_pair(&s, "*", false);
    s = strip_delim_pair(&s, "_", true);
    s
}

pub fn format_sheet(doc: &StoryboardDoc, layout: &SpreadLayout, mode: SheetMode) -> String {
    format_sheet_with_options(doc, layout, mode, false)
}

pub fn format_sheet_with_options(
    doc: &StoryboardDoc,
    layout: &SpreadLayout,
    mode: SheetMode,
    include_sfx: bool,
) -> String {
    if mode == SheetMode::Balloons {
        let mut balloons: Vec<String> = Vec::new();
        for block in &doc.blocks {
            if block.kind == BlockKind::Blank {
                continue;
            }
            for panel in &block.panels {
                for line in &panel.lines {
                    let keep = match line.kind {
                        ScriptLineKind::Dialogue | ScriptLineKind::Caption => true,
                        ScriptLineKind::Sfx => include_sfx,
                        ScriptLineKind::Blank | ScriptLineKind::Masked | ScriptLineKind::Beat => {
                            false
                        }
                    };
                    if keep {
                        let clean = strip_lettering_markup(&line.text);
                        if !clean.is_empty() {
                            balloons.push(clean);
                        }
                    }
                }
            }
        }
        return balloons.join("\n\n");
    }

    let mut block_folios: Vec<(u32, u32)> = vec![(0, 0); doc.blocks.len()];
    for row in &layout.rows {
        for slot in &row.slots {
            if let super::engine::SpreadSlot::Block {
                block_index,
                folio_start,
                folio_end,
                ..
            } = slot
                && let Some(entry) = block_folios.get_mut(*block_index)
            {
                *entry = (*folio_start, *folio_end);
            }
        }
    }

    let mut sections: Vec<String> = Vec::new();
    for block in &doc.blocks {
        if block.kind == BlockKind::Blank {
            continue;
        }
        let (f0, f1) = block_folios
            .get(block.index)
            .copied()
            .unwrap_or((block.index as u32 + 1, block.index as u32 + 1));
        let heading = if f0 == f1 {
            match &block.label {
                Some(label) => format!("PAGE {f0} — {label}"),
                None => format!("PAGE {f0}"),
            }
        } else {
            match &block.label {
                Some(label) => format!("PAGES {f0}–{f1} — {label}"),
                None => format!("PAGES {f0}–{f1}"),
            }
        };

        let mut panel_chunks: Vec<String> = Vec::new();
        for (p_idx, panel) in block.panels.iter().enumerate() {
            let mut out_lines: Vec<String> = Vec::new();
            for line in &panel.lines {
                match line.kind {
                    ScriptLineKind::Blank | ScriptLineKind::Masked => {}
                    ScriptLineKind::Beat => {
                        if mode == SheetMode::Full {
                            let clean = strip_lettering_markup(&line.text);
                            let mut rendered = String::new();
                            for cue in &line.cues {
                                if !rendered.is_empty() {
                                    rendered.push(' ');
                                }
                                rendered.push('[');
                                rendered.push_str(cue);
                                rendered.push(']');
                            }
                            if !clean.is_empty() {
                                if !rendered.is_empty() {
                                    rendered.push(' ');
                                }
                                rendered.push_str(&clean);
                            }
                            if !rendered.is_empty() {
                                out_lines.push(rendered);
                            }
                        }
                    }
                    ScriptLineKind::Dialogue => {
                        let clean = strip_lettering_markup(&line.text);
                        if clean.is_empty() {
                            continue;
                        }
                        let speaker = line.speaker.as_deref().unwrap_or("");
                        let delim = line.delimiter.as_deref().unwrap_or(":");
                        let sep = if delim == "：" { "：" } else { ": " };
                        let head = match &line.modifier {
                            Some(m) => format!("{speaker} ({m}){sep}{clean}"),
                            None => format!("{speaker}{sep}{clean}"),
                        };
                        out_lines.push(head);
                    }
                    ScriptLineKind::Caption => {
                        let clean = strip_lettering_markup(&line.text);
                        if !clean.is_empty() {
                            out_lines.push(format!("CAPTION: {clean}"));
                        }
                    }
                    ScriptLineKind::Sfx => {
                        let clean = strip_lettering_markup(&line.text);
                        if !clean.is_empty() {
                            out_lines.push(format!("SFX: {clean}"));
                        }
                    }
                }
            }
            if !out_lines.is_empty() {
                let mut block_text = format!("PANEL {}\n", p_idx + 1);
                block_text.push_str(&out_lines.join("\n"));
                panel_chunks.push(block_text);
            }
        }

        if !panel_chunks.is_empty() {
            let mut page_text = heading;
            page_text.push('\n');
            page_text.push_str(&panel_chunks.join("\n\n"));
            sections.push(page_text);
        }
    }

    sections.join("\n\n")
}
