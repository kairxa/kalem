use std::collections::{HashMap, HashSet};

use crate::critic;

use super::{
    DocxComment, DocxFootnote, DocxInline, DocxPara, DocxParaKind, DocxRevKind, DocxWarning,
    DocxWarningKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderMode {
    Accepted,
    Rejected,
    CriticMarkup,
}

pub fn plain_text(inlines: &[DocxInline]) -> String {
    let mut out = String::new();
    for item in inlines {
        match item {
            DocxInline::Text { text, rev, .. } => {
                if !matches!(
                    rev.as_ref().map(|r| r.kind),
                    Some(DocxRevKind::Delete | DocxRevKind::MoveFrom)
                ) {
                    out.push_str(text);
                }
            }
            DocxInline::Ruby { base, rev, .. } => {
                if !matches!(
                    rev.as_ref().map(|r| r.kind),
                    Some(DocxRevKind::Delete | DocxRevKind::MoveFrom)
                ) {
                    out.push_str(base);
                }
            }
            DocxInline::LineBreak { rev } => {
                if !matches!(
                    rev.as_ref().map(|r| r.kind),
                    Some(DocxRevKind::Delete | DocxRevKind::MoveFrom)
                ) {
                    out.push('\n');
                }
            }
            DocxInline::Link { children, .. } => out.push_str(&plain_text(children)),
            _ => {}
        }
    }
    out
}

pub fn format_comment_body(comment: &DocxComment) -> String {
    let mut chunks = Vec::new();
    chunks.push(single_comment_text(
        comment.author.as_deref(),
        &comment.text,
    ));
    for reply in &comment.replies {
        chunks.push(single_comment_text(reply.author.as_deref(), &reply.text));
    }
    let joined = chunks.join(" / ");
    escape_critic_comment(&joined)
}

fn single_comment_text(author: Option<&str>, text: &str) -> String {
    let one_line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match author.map(str::trim).filter(|a| !a.is_empty()) {
        Some(a) => format!("{a}: {one_line}"),
        None => one_line,
    }
}

pub fn escape_critic_comment(s: &str) -> String {
    let single: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    single.replace("<<}", "<< }")
}

pub fn escape_critic_text(s: &str) -> String {
    let mut out = s.to_string();
    for (pat, rep) in [
        ("{++", "{ ++"),
        ("++}", "++ }"),
        ("{--", "{ --"),
        ("--}", "-- }"),
        ("{~~", "{ ~~"),
        ("~~}", "~~ }"),
        ("~>", "~ >"),
        ("{==", "{ =="),
        ("==}", "== }"),
        ("{>>", "{ >>"),
        ("<<}", "<< }"),
    ] {
        if out.contains(pat) {
            out = out.replace(pat, rep);
        }
    }
    out
}

pub fn render_paragraph_budgeted(
    para: &DocxPara,
    mode: RenderMode,
    comments: &HashMap<String, DocxComment>,
    image_map: &HashMap<String, String>,
    used_notes: &mut Vec<(String, bool)>,
    warnings: &mut Vec<DocxWarning>,
    budget: &mut super::OutputBudget,
) -> crate::Result<String> {
    if para.kind == DocxParaKind::SceneBreak {
        budget.charge(3)?;
        return Ok("---".to_string());
    }
    let mut comment_cache: HashMap<String, String> = HashMap::new();
    let inner = render_inlines_budgeted(
        &para.inlines,
        mode,
        comments,
        image_map,
        used_notes,
        warnings,
        &mut comment_cache,
        budget,
    )?;
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    Ok(match para.kind {
        DocxParaKind::Heading(lvl) => {
            let hashes = "#".repeat(usize::from(lvl.clamp(1, 6)));
            format!("{hashes} {trimmed}")
        }
        DocxParaKind::Quote => trimmed
            .lines()
            .map(|l| format!("> {l}"))
            .collect::<Vec<_>>()
            .join("\n"),
        DocxParaKind::ListItem(info) => {
            let indent = "  ".repeat(usize::from(info.level));
            let bullet = if info.ordered { "1. " } else { "- " };
            format!("{indent}{bullet}{trimmed}")
        }
        DocxParaKind::Normal | DocxParaKind::Title | DocxParaKind::Subtitle => trimmed.to_string(),
        DocxParaKind::SceneBreak => "---".to_string(),
    })
}

pub fn render_paragraph(
    para: &DocxPara,
    mode: RenderMode,
    comments: &HashMap<String, DocxComment>,
    image_map: &HashMap<String, String>,
    used_notes: &mut Vec<(String, bool)>,
    warnings: &mut Vec<DocxWarning>,
) -> String {
    let mut budget = super::OutputBudget::new(super::MAX_MD_OUTPUT_BYTES);
    render_paragraph_budgeted(
        para,
        mode,
        comments,
        image_map,
        used_notes,
        warnings,
        &mut budget,
    )
    .unwrap_or_default()
}

pub fn render_inlines(
    inlines: &[DocxInline],
    mode: RenderMode,
    comments: &HashMap<String, DocxComment>,
    image_map: &HashMap<String, String>,
    used_notes: &mut Vec<(String, bool)>,
    warnings: &mut Vec<DocxWarning>,
) -> String {
    let mut cache = HashMap::new();
    let mut budget = super::OutputBudget::new(super::MAX_MD_OUTPUT_BYTES);
    render_inlines_budgeted(
        inlines,
        mode,
        comments,
        image_map,
        used_notes,
        warnings,
        &mut cache,
        &mut budget,
    )
    .unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
fn render_inlines_budgeted(
    inlines: &[DocxInline],
    mode: RenderMode,
    comments: &HashMap<String, DocxComment>,
    image_map: &HashMap<String, String>,
    used_notes: &mut Vec<(String, bool)>,
    warnings: &mut Vec<DocxWarning>,
    comment_cache: &mut HashMap<String, String>,
    budget: &mut super::OutputBudget,
) -> crate::Result<String> {
    let mut out = String::new();
    let mut open_comments: HashSet<String> = HashSet::new();
    let mut emitted_comments: HashSet<String> = HashSet::new();
    let mut expected_spans = 0usize;

    let mut i = 0usize;
    while i < inlines.len() {
        match &inlines[i] {
            DocxInline::Text {
                text,
                bold,
                italic,
                strike,
                underline,
                code,
                rev,
            } => {
                let mut merged = text.clone();
                let mut j = i + 1;
                while j < inlines.len() {
                    if let DocxInline::Text {
                        text: t2,
                        bold: b2,
                        italic: i2,
                        strike: s2,
                        underline: u2,
                        code: c2,
                        rev: r2,
                    } = &inlines[j]
                        && b2 == bold
                        && i2 == italic
                        && s2 == strike
                        && u2 == underline
                        && c2 == code
                        && r2 == rev
                    {
                        merged.push_str(t2);
                        j += 1;
                    } else {
                        break;
                    }
                }
                i = j;
                let styled = style_text(&merged, *bold, *italic || *underline, *strike, *code);
                match (mode, rev.as_ref().map(|r| r.kind)) {
                    (RenderMode::Accepted, Some(DocxRevKind::Delete | DocxRevKind::MoveFrom)) => {}
                    (RenderMode::Accepted, _) => {
                        budget.charge(styled.len())?;
                        out.push_str(&styled);
                    }
                    (RenderMode::Rejected, Some(DocxRevKind::Insert | DocxRevKind::MoveTo)) => {}
                    (RenderMode::Rejected, _) => {
                        budget.charge(styled.len())?;
                        out.push_str(&styled);
                    }
                    (RenderMode::CriticMarkup, Some(DocxRevKind::Insert | DocxRevKind::MoveTo)) => {
                        let esc = escape_critic_text(&styled);
                        budget.charge(esc.len() + 6)?;
                        out.push_str("{++");
                        out.push_str(&esc);
                        out.push_str("++}");
                        expected_spans += 1;
                    }
                    (
                        RenderMode::CriticMarkup,
                        Some(DocxRevKind::Delete | DocxRevKind::MoveFrom),
                    ) => {
                        let esc = escape_critic_text(&styled);
                        budget.charge(esc.len() + 6)?;
                        out.push_str("{--");
                        out.push_str(&esc);
                        out.push_str("--}");
                        expected_spans += 1;
                    }
                    (RenderMode::CriticMarkup, None) => {
                        budget.charge(styled.len())?;
                        out.push_str(&styled);
                    }
                }
            }
            DocxInline::Ruby {
                base,
                reading,
                bold,
                italic,
                strike,
                underline,
                rev,
            } => {
                i += 1;
                let styled = style_ruby(base, reading, *bold, *italic || *underline, *strike);
                match (mode, rev.as_ref().map(|r| r.kind)) {
                    (RenderMode::Accepted, Some(DocxRevKind::Delete | DocxRevKind::MoveFrom)) => {}
                    (RenderMode::Accepted, _) => {
                        budget.charge(styled.len())?;
                        out.push_str(&styled);
                    }
                    (RenderMode::Rejected, Some(DocxRevKind::Insert | DocxRevKind::MoveTo)) => {}
                    (RenderMode::Rejected, _) => {
                        budget.charge(styled.len())?;
                        out.push_str(&styled);
                    }
                    (RenderMode::CriticMarkup, Some(DocxRevKind::Insert | DocxRevKind::MoveTo)) => {
                        let esc = escape_critic_text(&styled);
                        budget.charge(esc.len() + 6)?;
                        out.push_str("{++");
                        out.push_str(&esc);
                        out.push_str("++}");
                        expected_spans += 1;
                    }
                    (
                        RenderMode::CriticMarkup,
                        Some(DocxRevKind::Delete | DocxRevKind::MoveFrom),
                    ) => {
                        let esc = escape_critic_text(&styled);
                        budget.charge(esc.len() + 6)?;
                        out.push_str("{--");
                        out.push_str(&esc);
                        out.push_str("--}");
                        expected_spans += 1;
                    }
                    (RenderMode::CriticMarkup, None) => {
                        budget.charge(styled.len())?;
                        out.push_str(&styled);
                    }
                }
            }
            DocxInline::LineBreak { rev } => {
                i += 1;
                if (mode == RenderMode::Accepted
                    && matches!(
                        rev.as_ref().map(|r| r.kind),
                        Some(DocxRevKind::Delete | DocxRevKind::MoveFrom)
                    ))
                    || (mode == RenderMode::Rejected
                        && matches!(
                            rev.as_ref().map(|r| r.kind),
                            Some(DocxRevKind::Insert | DocxRevKind::MoveTo)
                        ))
                {
                    continue;
                }
                out.push_str("  \n");
            }
            DocxInline::Link { url, children } => {
                i += 1;
                let label = render_inlines_budgeted(
                    children,
                    mode,
                    comments,
                    image_map,
                    used_notes,
                    warnings,
                    comment_cache,
                    budget,
                )?;
                if label.is_empty() {
                    continue;
                }
                let esc_label = label.replace('[', "\\[").replace(']', "\\]");
                budget.charge(url.len() + 4)?;
                out.push_str(&format!("[{esc_label}]({url})"));
            }
            DocxInline::Image { alt, target, .. } => {
                i += 1;
                if let Some(t) = target
                    && let Some(asset_file) = image_map.get(t.as_ref())
                {
                    let clean_alt = alt.replace(['[', ']', '\n', '\r'], " ");
                    out.push_str(&crate::import::asset_image(clean_alt.trim(), asset_file));
                }
            }
            DocxInline::FootnoteRef { id, is_endnote } => {
                i += 1;
                let label = note_label(id, *is_endnote);
                if !used_notes
                    .iter()
                    .any(|(nid, end)| nid == id && *end == *is_endnote)
                {
                    used_notes.push((id.clone(), *is_endnote));
                }
                out.push_str(&format!("[^{label}]"));
            }
            DocxInline::CommentStart { id } => {
                i += 1;
                if mode == RenderMode::CriticMarkup
                    && let Some(c) = comments.get(id)
                    && !c.done
                    && open_comments.is_empty()
                {
                    open_comments.insert(id.clone());
                    out.push_str("{==");
                }
            }
            DocxInline::CommentEnd { id } => {
                i += 1;
                if mode == RenderMode::CriticMarkup
                    && open_comments.remove(id)
                    && let Some(c) = comments.get(id)
                    && !c.done
                {
                    emitted_comments.insert(id.clone());
                    let body = comment_cache
                        .entry(id.clone())
                        .or_insert_with(|| format_comment_body(c));
                    budget.charge(body.len() + 9)?;
                    out.push_str("==}{>>");
                    out.push_str(body);
                    out.push_str("<<}");
                    expected_spans += 2;
                }
            }
            DocxInline::CommentRef { id } => {
                i += 1;
                if mode == RenderMode::CriticMarkup
                    && !emitted_comments.contains(id)
                    && !open_comments.contains(id)
                    && let Some(c) = comments.get(id)
                    && !c.done
                {
                    emitted_comments.insert(id.clone());
                    let body = comment_cache
                        .entry(id.clone())
                        .or_insert_with(|| format_comment_body(c));
                    budget.charge(body.len() + 6)?;
                    out.push_str("{>>");
                    out.push_str(body);
                    out.push_str("<<}");
                    expected_spans += 1;
                }
            }
            DocxInline::BookmarkStart { .. } | DocxInline::BookmarkEnd { .. } => {
                i += 1;
            }
        }
    }

    for id in open_comments {
        if let Some(c) = comments.get(&id)
            && !c.done
        {
            let body = comment_cache
                .entry(id.clone())
                .or_insert_with(|| format_comment_body(c));
            budget.charge(body.len() + 9)?;
            out.push_str("==}{>>");
            out.push_str(body);
            out.push_str("<<}");
            expected_spans += 2;
        }
    }

    if mode == RenderMode::CriticMarkup && expected_spans > 0 {
        let parsed = critic::spans(&out);
        if parsed.len() < expected_spans {
            warnings.push(DocxWarning {
                kind: DocxWarningKind::CriticFallback,
                detail: Some("some Word markup could not be safely represented".into()),
            });
            return render_inlines_budgeted(
                inlines,
                RenderMode::Accepted,
                comments,
                image_map,
                used_notes,
                warnings,
                comment_cache,
                budget,
            );
        }
    }
    Ok(out)
}

pub fn note_label(id: &str, is_endnote: bool) -> String {
    let clean: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if is_endnote {
        format!("en{clean}")
    } else {
        clean
    }
}

pub fn append_notes_section_budgeted(
    body: &mut String,
    used_notes: &[(String, bool)],
    footnotes: &HashMap<String, DocxFootnote>,
    endnotes: &HashMap<String, DocxFootnote>,
    budget: &mut super::OutputBudget,
) -> crate::Result<()> {
    let mut seen: std::collections::HashSet<(&str, bool)> = std::collections::HashSet::new();
    let mut defs = Vec::new();
    for (id, is_endnote) in used_notes {
        if !seen.insert((id.as_str(), *is_endnote)) {
            continue;
        }
        let src = if *is_endnote { endnotes } else { footnotes };
        if let Some(note) = src.get(id) {
            let label = note_label(id, *is_endnote);
            let text = note.text.trim().replace('\n', "\n    ");
            let entry = format!("[^{label}]: {text}");
            budget.charge(entry.len() + 2)?;
            defs.push(entry);
        }
    }
    if !defs.is_empty() {
        if !body.is_empty() && !body.ends_with("\n\n") {
            if !body.ends_with('\n') {
                body.push('\n');
            }
            body.push('\n');
        }
        body.push_str(&defs.join("\n\n"));
        body.push('\n');
    }
    Ok(())
}

pub fn append_notes_section(
    body: &mut String,
    used_notes: &[(String, bool)],
    footnotes: &HashMap<String, DocxFootnote>,
    endnotes: &HashMap<String, DocxFootnote>,
) {
    let mut unlimited = super::OutputBudget::new(usize::MAX);
    let _ = append_notes_section_budgeted(body, used_notes, footnotes, endnotes, &mut unlimited);
}

fn style_text(text: &str, bold: bool, italic: bool, strike: bool, code: bool) -> String {
    if text.trim().is_empty() {
        return text.to_string();
    }
    let lead_len = text.len() - text.trim_start().len();
    let trail_len = text.len() - text.trim_end().len();
    let lead = &text[..lead_len];
    let core = &text[lead_len..text.len() - trail_len];
    let trail = &text[text.len() - trail_len..];

    let inner = if code {
        let ticks = if core.contains('`') { "``" } else { "`" };
        format!("{ticks}{core}{ticks}")
    } else {
        let mut s = escape_md_text(core);
        if strike {
            s = format!("~~{s}~~");
        }
        match (bold, italic) {
            (true, true) => s = format!("***{s}***"),
            (true, false) => s = format!("**{s}**"),
            (false, true) => s = format!("*{s}*"),
            (false, false) => {}
        }
        s
    };
    format!("{lead}{inner}{trail}")
}

fn style_ruby(base: &str, reading: &str, bold: bool, italic: bool, strike: bool) -> String {
    let mut s = if crate::furigana::is_valid_part(base, crate::furigana::MAX_BASE_CHARS)
        && crate::furigana::is_valid_part(reading, crate::furigana::MAX_READING_CHARS)
    {
        format!("{{{base}|{reading}}}")
    } else {
        escape_md_text(base)
    };
    if strike {
        s = format!("~~{s}~~");
    }
    match (bold, italic) {
        (true, true) => format!("***{s}***"),
        (true, false) => format!("**{s}**"),
        (false, true) => format!("*{s}*"),
        (false, false) => s,
    }
}

fn escape_md_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (idx, c) in s.char_indices() {
        if matches!(c, '\\' | '*' | '_' | '[' | ']' | '`')
            || (c == '{' && crate::furigana::parse_at(s, idx).is_some())
        {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
