use comrak::nodes::{AstNode, ListType, NodeValue};
use comrak::{Arena, Options, parse_document};

use super::html::esc;
use super::ir::{self, Block, Inline};
use super::safe_url::normalize_safe_url;
use crate::critic::{self, CriticKind};
use crate::model::{
    CompileComments, CompileSuggestions, NodeKind, WebBreakStyle, WebCopyRequest, WebCopyResult,
    WebCopyScope,
};
use crate::project::Project;
use crate::store::Node;
use crate::{Error, Result};

struct CollectedScene {
    body: String,
    note_before: Option<String>,
    note_after: Option<String>,
}

const MAX_WEB_COPY_BYTES: usize = 8 * 1024 * 1024;

fn is_live_manuscript_node(store: &crate::store::DocStore, id: &str) -> bool {
    let mut cur = Some(id);
    let mut steps = 0usize;
    while let Some(cid) = cur {
        if cid == store.manuscript {
            return true;
        }
        steps += 1;
        if steps > 128 {
            return false;
        }
        let Ok(node) = store.get(cid) else {
            return false;
        };
        if node.in_trash {
            return false;
        }
        cur = node.parent.as_deref();
    }
    false
}

pub fn render_web_copy(project: &Project, req: &WebCopyRequest) -> Result<WebCopyResult> {
    let (title, scenes, excluded_scenes) = {
        let g = project.lock();
        match &req.scope {
            WebCopyScope::Scene { id } => {
                if !is_live_manuscript_node(&g.store, id) {
                    return Err(Error::Invalid(
                        "Copy for web only works on live manuscript scenes".into(),
                    ));
                }
                let node = g.store.get(id)?;
                if node.kind() != NodeKind::Doc {
                    return Err(Error::Invalid(
                        "Copy for web expects a scene for scene scope".into(),
                    ));
                }
                let meta = g.store.meta_of(id)?;
                if matches!(meta.doc_type.as_deref(), Some("comic" | "vn")) {
                    return Err(Error::Invalid(
                        "Copy for web works on prose scenes, not comic scripts".into(),
                    ));
                }
                let doc = node.doc()?;
                if doc.body.len() > MAX_WEB_COPY_BYTES {
                    return Err(Error::Invalid(
                        "Selection exceeds the 8 MB Copy for web limit".into(),
                    ));
                }
                let title = match node.parent.as_deref() {
                    Some(pid) if pid != g.store.manuscript => g
                        .store
                        .get(pid)
                        .map(Node::title)
                        .unwrap_or_else(|_| node.title()),
                    _ => node.title(),
                };
                (
                    title,
                    vec![CollectedScene {
                        body: doc.body.clone(),
                        note_before: meta.author_note_before,
                        note_after: meta.author_note_after,
                    }],
                    0u32,
                )
            }
            WebCopyScope::Folder { id } => {
                if !is_live_manuscript_node(&g.store, id) {
                    return Err(Error::Invalid(
                        "Copy for web only works on live manuscript folders".into(),
                    ));
                }
                let folder = g.store.get(id)?;
                if folder.kind() != NodeKind::Folder {
                    return Err(Error::Invalid(
                        "Copy for web expects a folder for folder scope".into(),
                    ));
                }
                let mut collected = Vec::new();
                let mut excluded = 0u32;
                let mut total_bytes = 0usize;
                collect_folder_scenes(
                    &g.store,
                    id,
                    &mut collected,
                    &mut excluded,
                    &mut total_bytes,
                )?;
                (folder.title(), collected, excluded)
            }
        }
    };

    let mut pending_suggestions = 0u32;
    let mut notes_before: Vec<String> = Vec::new();
    let mut notes_after: Vec<String> = Vec::new();
    for s in &scenes {
        pending_suggestions += critic::spans(&s.body)
            .into_iter()
            .filter(|sp| {
                matches!(
                    sp.kind,
                    CriticKind::Insert | CriticKind::Delete | CriticKind::Substitute
                )
            })
            .count() as u32;
        if let Some(nb) = &s.note_before
            && !nb.trim().is_empty()
        {
            notes_before.push(nb.clone());
        }
        if let Some(na) = &s.note_after
            && !na.trim().is_empty()
        {
            notes_after.push(na.clone());
        }
    }

    let notes_joined_before = notes_before.len() as u32;
    let notes_joined_after = notes_after.len() as u32;
    let joined_before = (!notes_before.is_empty()).then(|| notes_before.join("\n\n"));
    let joined_after = (!notes_after.is_empty()).then(|| notes_after.join("\n\n"));

    let (note_before_html, note_before_md, note_before_plain) = match &joined_before {
        Some(raw) => {
            let (h, m, p) = render_author_note(raw);
            (Some(h), Some(m), Some(p))
        }
        None => (None, None, None),
    };
    let (note_after_html, note_after_md, note_after_plain) = match &joined_after {
        Some(raw) => {
            let (h, m, p) = render_author_note(raw);
            (Some(h), Some(m), Some(p))
        }
        None => (None, None, None),
    };

    let mut html_scenes = Vec::new();
    let mut md_scenes = Vec::new();
    let mut plain_scenes = Vec::new();
    let mut all_notes: Vec<(u32, Vec<Block>)> = Vec::new();
    let mut images_omitted = 0u32;
    let mut total_ir_words = 0u32;
    let book_lang = project.snapshot()?.project.lang;

    for (idx, s) in scenes.iter().enumerate() {
        let mut plan_docs = Vec::new();
        let sid = format!("s{idx}");
        plan_docs.push(sid.clone());
        let input = ir::Input {
            id: "web".into(),
            title: title.clone(),
            author: None,
            lang: book_lang.clone(),
            plan: ir::Plan {
                items: vec![ir::PlanItem::Chapter(ir::PlanChapter {
                    title: None,
                    docs: plan_docs,
                })],
                excluded: 0,
            },
            bodies: std::collections::HashMap::from([(sid, s.body.clone())]),
            paths: std::collections::HashMap::new(),
            titles: std::collections::HashMap::new(),
            hashes: std::collections::HashMap::new(),
            chapter_nodes: Vec::new(),
            root: std::path::PathBuf::new(),
            suggestions: CompileSuggestions::Accept,
            comments: CompileComments::Drop,
            description: None,
            series: None,
            series_number: None,
            cover: None,
        };
        let book = ir::build(&input, false, &mut |_, _| {});
        total_ir_words = total_ir_words.saturating_add(ir::counted(&book).words);
        let note_offset = all_notes.len() as u32;
        for n in &book.notes {
            all_notes.push((note_offset + n.n, n.blocks.clone()));
        }
        if let Some(ir::Division::Chapter(ch)) = book.divisions.first()
            && let Some(sc) = ch.scenes.first()
        {
            let mut h = String::new();
            let mut m = String::new();
            let mut p = String::new();
            render_blocks_html(
                &sc.blocks,
                req.break_style,
                note_offset,
                &book_lang,
                &mut images_omitted,
                &mut h,
            );
            render_blocks_md(&sc.blocks, req.break_style, note_offset, &mut m);
            render_blocks_plain(&sc.blocks, req.break_style, note_offset, &mut p);
            if !h.trim().is_empty() {
                html_scenes.push(h.trim().to_string());
                md_scenes.push(m.trim().to_string());
                plain_scenes.push(p.trim().to_string());
            }
        }
    }

    let (html_break, md_break, plain_break) = break_tokens(req.break_style);
    let mut html_parts = Vec::new();
    let mut md_parts = Vec::new();
    let mut plain_parts = Vec::new();

    if req.include_title && !title.trim().is_empty() {
        let trimmed = title.trim();
        html_parts.push(format!("<h1>{}</h1>", esc(&title)));
        md_parts.push(format!("# {}", esc_md_text(trimmed)));
        plain_parts.push(trimmed.to_string());
    }
    if req.include_author_notes
        && let (Some(nh), Some(nm), Some(np)) =
            (&note_before_html, &note_before_md, &note_before_plain)
    {
        html_parts.push(format!("{nh}\n<hr />"));
        md_parts.push(format!("{nm}\n\n---"));
        plain_parts.push(format!("{np}\n\n---"));
    }

    let body_html = html_scenes.join(&format!("\n{html_break}\n"));
    let body_md = md_scenes.join(&format!("\n\n{md_break}\n\n"));
    let body_plain = plain_scenes.join(&format!("\n\n{plain_break}\n\n"));
    if !body_html.is_empty() {
        html_parts.push(body_html);
        md_parts.push(body_md);
        plain_parts.push(body_plain.clone());
    }

    if !all_notes.is_empty() {
        let mut fn_html = String::from("<hr />\n<ol>\n");
        let mut fn_md = String::new();
        let mut fn_plain = String::new();
        let mut dummy_img = 0u32;
        for (n, blocks) in &all_notes {
            let mut nh = String::new();
            let mut nm = String::new();
            let mut np = String::new();
            render_blocks_html(
                blocks,
                req.break_style,
                0,
                &book_lang,
                &mut dummy_img,
                &mut nh,
            );
            render_blocks_md(blocks, req.break_style, 0, &mut nm);
            render_blocks_plain(blocks, req.break_style, 0, &mut np);
            fn_html.push_str(&format!("  <li id=\"fn-{n}\">{}</li>\n", nh.trim()));
            if !fn_md.is_empty() {
                fn_md.push_str("\n\n");
                fn_plain.push_str("\n\n");
            }
            fn_md.push_str(&format!("[^{n}]: {}", nm.trim().replace('\n', "\n    ")));
            fn_plain.push_str(&format!("[{n}] {}", np.trim()));
        }
        fn_html.push_str("</ol>");
        html_parts.push(fn_html);
        md_parts.push(fn_md);
        plain_parts.push(fn_plain);
    }

    if req.include_author_notes
        && let (Some(nh), Some(nm), Some(np)) =
            (&note_after_html, &note_after_md, &note_after_plain)
    {
        html_parts.push(format!("<hr />\n{nh}"));
        md_parts.push(format!("---\n\n{nm}"));
        plain_parts.push(format!("---\n\n{np}"));
    }

    let html = html_parts.join("\n");
    let markdown = md_parts.join("\n\n");
    let plain = plain_parts.join("\n\n");
    let words = total_ir_words;

    Ok(WebCopyResult {
        title,
        html,
        markdown,
        plain,
        note_before_html,
        note_before_md,
        note_before_plain,
        note_after_html,
        note_after_md,
        note_after_plain,
        notes_joined_before,
        notes_joined_after,
        words,
        scenes: scenes.len() as u32,
        excluded_scenes,
        images_omitted,
        footnotes_count: all_notes.len() as u32,
        pending_suggestions,
    })
}

fn collect_folder_scenes(
    store: &crate::store::DocStore,
    folder_id: &str,
    out: &mut Vec<CollectedScene>,
    excluded: &mut u32,
    total_bytes: &mut usize,
) -> Result<()> {
    let folder = store.get(folder_id)?;
    for cid in &folder.children {
        let child = store.get(cid)?;
        match child.kind() {
            NodeKind::Doc => {
                let meta = store.meta_of(cid)?;
                if !meta.compile || matches!(meta.doc_type.as_deref(), Some("comic" | "vn")) {
                    *excluded += 1;
                    continue;
                }
                let doc = child.doc()?;
                *total_bytes = total_bytes.saturating_add(doc.body.len());
                if *total_bytes > MAX_WEB_COPY_BYTES {
                    return Err(Error::Invalid(
                        "Selection exceeds the 8 MB Copy for web limit".into(),
                    ));
                }
                out.push(CollectedScene {
                    body: doc.body.clone(),
                    note_before: meta.author_note_before,
                    note_after: meta.author_note_after,
                });
            }
            NodeKind::Folder => {
                if !child.front().compile_included() {
                    *excluded += count_folder_docs(store, cid);
                    continue;
                }
                collect_folder_scenes(store, cid, out, excluded, total_bytes)?;
            }
        }
    }
    Ok(())
}

fn count_folder_docs(store: &crate::store::DocStore, folder_id: &str) -> u32 {
    let Ok(folder) = store.get(folder_id) else {
        return 0;
    };
    let mut n = 0u32;
    for cid in &folder.children {
        if let Ok(child) = store.get(cid) {
            match child.kind() {
                NodeKind::Doc => n += 1,
                NodeKind::Folder => n += count_folder_docs(store, cid),
            }
        }
    }
    n
}

fn break_tokens(style: WebBreakStyle) -> (&'static str, &'static str, &'static str) {
    match style {
        WebBreakStyle::Stars => ("<p align=\"center\">* * *</p>", "* * *", "* * *"),
        WebBreakStyle::Asterism => ("<p align=\"center\">\u{2042}</p>", "\u{2042}", "\u{2042}"),
        WebBreakStyle::Rule => ("<hr />", "---", "---"),
    }
}

fn render_blocks_html(
    blocks: &[Block],
    brk: WebBreakStyle,
    note_offset: u32,
    book_lang: &str,
    images_omitted: &mut u32,
    out: &mut String,
) {
    for b in blocks {
        match b {
            Block::Para { c } => {
                out.push_str("<p>");
                render_inlines_html(c, note_offset, book_lang, out);
                out.push_str("</p>\n");
            }
            Block::Heading { level, c } => {
                let lvl = (*level).clamp(1, 6);
                out.push_str(&format!("<h{lvl}>"));
                render_inlines_html(c, note_offset, book_lang, out);
                out.push_str(&format!("</h{lvl}>\n"));
            }
            Block::Quote { c } => {
                out.push_str("<blockquote>\n");
                render_blocks_html(c, brk, note_offset, book_lang, images_omitted, out);
                out.push_str("</blockquote>\n");
            }
            Block::List {
                ordered,
                start,
                items,
            } => {
                if *ordered && *start != 1 {
                    out.push_str(&format!("<ol start=\"{start}\">\n"));
                } else if *ordered {
                    out.push_str("<ol>\n");
                } else {
                    out.push_str("<ul>\n");
                }
                for item in items {
                    out.push_str("<li>");
                    render_blocks_html(item, brk, note_offset, book_lang, images_omitted, out);
                    out.push_str("</li>\n");
                }
                out.push_str(if *ordered { "</ol>\n" } else { "</ul>\n" });
            }
            Block::CodeBlock { v } => {
                out.push_str("<pre><code>");
                out.push_str(&esc(v));
                out.push_str("</code></pre>\n");
            }
            Block::SceneBreak => {
                out.push_str(break_tokens(brk).0);
                out.push('\n');
            }
            Block::Image { .. } => {
                *images_omitted += 1;
            }
        }
    }
}

fn render_inlines_html(inlines: &[Inline], note_offset: u32, book_lang: &str, out: &mut String) {
    for i in inlines {
        match i {
            Inline::Text { v } => out.push_str(&esc(v)),
            Inline::Ruby { base, reading } => {
                let (rl, tl) = crate::furigana::html_lang_attrs(base, reading, book_lang);
                out.push_str(&format!(
                    "<ruby{rl}>{}<rp>(</rp><rt{tl}>{}</rt><rp>)</rp></ruby>",
                    esc(base),
                    esc(reading)
                ));
            }
            Inline::Emph { c } => {
                out.push_str("<em>");
                render_inlines_html(c, note_offset, book_lang, out);
                out.push_str("</em>");
            }
            Inline::Strong { c } => {
                out.push_str("<strong>");
                render_inlines_html(c, note_offset, book_lang, out);
                out.push_str("</strong>");
            }
            Inline::Strike { c } => {
                out.push_str("<del>");
                render_inlines_html(c, note_offset, book_lang, out);
                out.push_str("</del>");
            }
            Inline::Code { v } => {
                out.push_str("<code>");
                out.push_str(&esc(v));
                out.push_str("</code>");
            }
            Inline::Link { url, c, .. } => {
                if let Some(safe) = normalize_safe_url(url) {
                    out.push_str(&format!("<a href=\"{}\">", esc(&safe)));
                    render_inlines_html(c, note_offset, book_lang, out);
                    out.push_str("</a>");
                } else {
                    render_inlines_html(c, note_offset, book_lang, out);
                }
            }
            Inline::Br => out.push_str("<br />"),
            Inline::Note { n, .. } => {
                let num = note_offset + *n;
                out.push_str(&format!("<sup><a href=\"#fn-{num}\">[{num}]</a></sup>"));
            }
            Inline::Ins { c } | Inline::Comment { c, .. } => {
                render_inlines_html(c, note_offset, book_lang, out);
            }
            Inline::Del { .. } => {}
        }
    }
}

fn render_blocks_md(blocks: &[Block], brk: WebBreakStyle, note_offset: u32, out: &mut String) {
    let mut parts = Vec::new();
    for b in blocks {
        match b {
            Block::Para { c } => {
                let mut s = String::new();
                render_inlines_md(c, note_offset, &mut s);
                if !s.trim().is_empty() {
                    parts.push(s);
                }
            }
            Block::Heading { level, c } => {
                let mut s = String::new();
                render_inlines_md(c, note_offset, &mut s);
                parts.push(format!(
                    "{} {s}",
                    "#".repeat(usize::from((*level).clamp(1, 6)))
                ));
            }
            Block::Quote { c } => {
                let mut inner = String::new();
                render_blocks_md(c, brk, note_offset, &mut inner);
                parts.push(
                    inner
                        .lines()
                        .map(|l| format!("> {l}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
            Block::List {
                ordered,
                start,
                items,
            } => {
                let mut lines = Vec::new();
                for (i, item) in items.iter().enumerate() {
                    let mut inner = String::new();
                    render_blocks_md(item, brk, note_offset, &mut inner);
                    let prefix = if *ordered {
                        format!("{}. ", *start as usize + i)
                    } else {
                        "- ".to_string()
                    };
                    lines.push(format!("{prefix}{}", inner.trim()));
                }
                parts.push(lines.join("\n"));
            }
            Block::CodeBlock { v } => {
                let fence = "`".repeat(longest_backtick_run(v).max(2) + 1);
                parts.push(format!("{fence}\n{v}\n{fence}"));
            }
            Block::SceneBreak => parts.push(break_tokens(brk).1.to_string()),
            Block::Image { .. } => {}
        }
    }
    out.push_str(&parts.join("\n\n"));
}

fn esc_md_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '~' | '{' | '}' | '|' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

fn longest_backtick_run(s: &str) -> usize {
    let mut best = 0usize;
    let mut cur = 0usize;
    for b in s.bytes() {
        if b == b'`' {
            cur += 1;
            best = best.max(cur);
        } else {
            cur = 0;
        }
    }
    best
}

fn format_md_code_span(v: &str) -> String {
    let ticks = "`".repeat(longest_backtick_run(v) + 1);
    let pad = if v.starts_with('`')
        || v.ends_with('`')
        || (v.starts_with(' ') && v.ends_with(' ') && v.bytes().any(|b| b != b' '))
    {
        " "
    } else {
        ""
    };
    format!("{ticks}{pad}{v}{pad}{ticks}")
}

fn format_md_link_dest(url: &str) -> String {
    let mut out = String::with_capacity(url.len() + 2);
    out.push('<');
    for c in url.chars() {
        match c {
            '\\' | '<' | '>' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out.push('>');
    out
}

fn render_inlines_md(inlines: &[Inline], note_offset: u32, out: &mut String) {
    for i in inlines {
        match i {
            Inline::Text { v } => out.push_str(&esc_md_text(v)),
            Inline::Ruby { base, reading } => {
                out.push('{');
                out.push_str(base);
                out.push('|');
                out.push_str(reading);
                out.push('}');
            }
            Inline::Emph { c } => {
                out.push('*');
                render_inlines_md(c, note_offset, out);
                out.push('*');
            }
            Inline::Strong { c } => {
                out.push_str("**");
                render_inlines_md(c, note_offset, out);
                out.push_str("**");
            }
            Inline::Strike { c } => {
                out.push_str("~~");
                render_inlines_md(c, note_offset, out);
                out.push_str("~~");
            }
            Inline::Code { v } => {
                out.push_str(&format_md_code_span(v));
            }
            Inline::Link { url, c, .. } => {
                let mut label = String::new();
                render_inlines_md(c, note_offset, &mut label);
                if let Some(safe) = normalize_safe_url(url) {
                    let dest = format_md_link_dest(&safe);
                    out.push_str(&format!("[{label}]({dest})"));
                } else {
                    out.push_str(&label);
                }
            }
            Inline::Br => out.push_str("  \n"),
            Inline::Note { n, .. } => out.push_str(&format!("[^{}]", note_offset + *n)),
            Inline::Ins { c } | Inline::Comment { c, .. } => {
                render_inlines_md(c, note_offset, out);
            }
            Inline::Del { .. } => {}
        }
    }
}

fn render_blocks_plain(blocks: &[Block], brk: WebBreakStyle, note_offset: u32, out: &mut String) {
    let mut parts = Vec::new();
    for b in blocks {
        match b {
            Block::Para { c } | Block::Heading { c, .. } => {
                let mut s = String::new();
                render_inlines_plain(c, note_offset, &mut s);
                if !s.trim().is_empty() {
                    parts.push(s);
                }
            }
            Block::Quote { c } => {
                let mut inner = String::new();
                render_blocks_plain(c, brk, note_offset, &mut inner);
                if !inner.trim().is_empty() {
                    parts.push(inner);
                }
            }
            Block::List {
                ordered,
                start,
                items,
            } => {
                let mut lines = Vec::new();
                for (i, item) in items.iter().enumerate() {
                    let mut inner = String::new();
                    render_blocks_plain(item, brk, note_offset, &mut inner);
                    let prefix = if *ordered {
                        format!("{}. ", *start as usize + i)
                    } else {
                        "- ".to_string()
                    };
                    lines.push(format!("{prefix}{}", inner.trim()));
                }
                parts.push(lines.join("\n"));
            }
            Block::CodeBlock { v } => parts.push(v.clone()),
            Block::SceneBreak => parts.push(break_tokens(brk).2.to_string()),
            Block::Image { .. } => {}
        }
    }
    out.push_str(&parts.join("\n\n"));
}

fn render_inlines_plain(inlines: &[Inline], note_offset: u32, out: &mut String) {
    for i in inlines {
        match i {
            Inline::Text { v } | Inline::Code { v } => out.push_str(v),
            Inline::Ruby { base, reading } => {
                out.push_str(base);
                out.push_str(" (");
                out.push_str(reading);
                out.push(')');
            }
            Inline::Emph { c }
            | Inline::Strong { c }
            | Inline::Strike { c }
            | Inline::Link { c, .. }
            | Inline::Ins { c }
            | Inline::Comment { c, .. } => render_inlines_plain(c, note_offset, out),
            Inline::Br => out.push('\n'),
            Inline::Note { n, .. } => out.push_str(&format!("[{}]", note_offset + *n)),
            Inline::Del { .. } => {}
        }
    }
}

pub fn render_author_note(raw: &str) -> (String, String, String) {
    let (encoded, rubies) = crate::furigana::encode_nonchar(raw);
    let arena = Arena::new();
    let mut opts = Options::default();
    opts.extension.strikethrough = true;
    opts.extension.autolink = true;
    opts.render.r#unsafe = false;
    let root = parse_document(&arena, &encoded, &opts);

    let mut html_out = String::new();
    let mut md_out = String::new();
    let mut plain_out = String::new();
    render_note_blocks(root, &rubies, &mut html_out, &mut md_out, &mut plain_out);
    (
        html_out.trim().to_string(),
        md_out.trim().to_string(),
        plain_out.trim().to_string(),
    )
}

fn render_note_blocks<'a>(
    node: &'a AstNode<'a>,
    rubies: &[crate::furigana::RubyEntry],
    html: &mut String,
    md: &mut String,
    plain: &mut String,
) {
    for child in node.children() {
        match &child.data.borrow().value {
            NodeValue::Paragraph => {
                let (mut h, mut m, mut p) = (String::new(), String::new(), String::new());
                render_note_inlines(child, rubies, &mut h, &mut m, &mut p);
                if !h.is_empty() {
                    html.push_str(&format!("<p>{h}</p>\n"));
                    if !md.is_empty() {
                        md.push_str("\n\n");
                        plain.push_str("\n\n");
                    }
                    md.push_str(&m);
                    plain.push_str(&p);
                }
            }
            NodeValue::List(list) => {
                let ordered = list.list_type == ListType::Ordered;
                html.push_str(if ordered { "<ol>\n" } else { "<ul>\n" });
                if !md.is_empty() {
                    md.push_str("\n\n");
                    plain.push_str("\n\n");
                }
                for (i, item) in child.children().enumerate() {
                    let (mut ih, mut im, mut ip) = (String::new(), String::new(), String::new());
                    render_note_blocks(item, rubies, &mut ih, &mut im, &mut ip);
                    html.push_str(&format!("<li>{}</li>\n", ih.trim()));
                    let prefix = if ordered {
                        format!("{}. ", list.start + i)
                    } else {
                        "- ".to_string()
                    };
                    if i > 0 {
                        md.push('\n');
                        plain.push('\n');
                    }
                    md.push_str(&format!("{prefix}{}", im.trim()));
                    plain.push_str(&format!("{prefix}{}", ip.trim()));
                }
                html.push_str(if ordered { "</ol>\n" } else { "</ul>\n" });
            }
            NodeValue::BlockQuote => {
                let (mut bh, mut bm, mut bp) = (String::new(), String::new(), String::new());
                render_note_blocks(child, rubies, &mut bh, &mut bm, &mut bp);
                if !bh.is_empty() {
                    html.push_str(&format!("<blockquote>\n{bh}</blockquote>\n"));
                    if !md.is_empty() {
                        md.push_str("\n\n");
                        plain.push_str("\n\n");
                    }
                    md.push_str(
                        &bm.lines()
                            .map(|l| format!("> {l}"))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                    plain.push_str(&bp);
                }
            }
            NodeValue::HtmlBlock(_) => {}
            _ => render_note_blocks(child, rubies, html, md, plain),
        }
    }
}

fn render_note_inlines<'a>(
    node: &'a AstNode<'a>,
    rubies: &[crate::furigana::RubyEntry],
    html: &mut String,
    md: &mut String,
    plain: &mut String,
) {
    for child in node.children() {
        match &child.data.borrow().value {
            NodeValue::Text(t) => {
                for piece in crate::furigana::split_ruby_sentinels(t, rubies) {
                    match piece {
                        Ok(s) => {
                            html.push_str(&esc(s));
                            md.push_str(&esc_md_text(s));
                            plain.push_str(s);
                        }
                        Err(idx) => {
                            let e = &rubies[idx];
                            let (rl, tl) =
                                crate::furigana::html_lang_attrs(&e.base, &e.reading, "en");
                            html.push_str(&format!(
                                "<ruby{rl}>{}<rp>(</rp><rt{tl}>{}</rt><rp>)</rp></ruby>",
                                esc(&e.base),
                                esc(&e.reading)
                            ));
                            md.push_str(&format!("{{{}|{}}}", e.base, e.reading));
                            plain.push_str(&format!("{} ({})", e.base, e.reading));
                        }
                    }
                }
            }
            NodeValue::SoftBreak => {
                html.push_str("<br />");
                md.push('\n');
                plain.push('\n');
            }
            NodeValue::LineBreak => {
                html.push_str("<br />");
                md.push_str("  \n");
                plain.push('\n');
            }
            NodeValue::Emph => {
                html.push_str("<em>");
                md.push('*');
                render_note_inlines(child, rubies, html, md, plain);
                html.push_str("</em>");
                md.push('*');
            }
            NodeValue::Strong => {
                html.push_str("<strong>");
                md.push_str("**");
                render_note_inlines(child, rubies, html, md, plain);
                html.push_str("</strong>");
                md.push_str("**");
            }
            NodeValue::Strikethrough => {
                html.push_str("<del>");
                md.push_str("~~");
                render_note_inlines(child, rubies, html, md, plain);
                html.push_str("</del>");
                md.push_str("~~");
            }
            NodeValue::Code(c) => {
                let lit = crate::furigana::scrub_sentinels_to_source(&c.literal, rubies);
                html.push_str(&format!("<code>{}</code>", esc(&lit)));
                md.push_str(&format_md_code_span(&lit));
                plain.push_str(&lit);
            }
            NodeValue::Link(link) => {
                let (mut lh, mut lm, mut lp) = (String::new(), String::new(), String::new());
                render_note_inlines(child, rubies, &mut lh, &mut lm, &mut lp);
                let url = crate::furigana::scrub_sentinels_to_source(&link.url, rubies);
                if let Some(safe) = normalize_safe_url(&url) {
                    html.push_str(&format!("<a href=\"{}\">{lh}</a>", esc(&safe)));
                    md.push_str(&format!("[{lm}]({})", format_md_link_dest(&safe)));
                    plain.push_str(&lp);
                } else {
                    html.push_str(&lh);
                    md.push_str(&lm);
                    plain.push_str(&lp);
                }
            }
            NodeValue::HtmlInline(_) => {}
            _ => render_note_inlines(child, rubies, html, md, plain),
        }
    }
}
