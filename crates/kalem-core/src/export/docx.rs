use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

use docx_rs::{
    AlignmentType, BookmarkStart, BreakType, Comment, Delete, Docx, Footer, Footnote, Header,
    Hyperlink, HyperlinkType, Insert, LineSpacing, LineSpacingType, PageMargin, PageNum, Paragraph,
    ParagraphChild, Pic, Run, RunFonts, SpecialIndentType, Style, StyleType, VertAlignType,
};

use super::ir::{self, Block, Book, Inline, chapters};
use crate::model::{CompileParagraphs, CompilePreset, PageSize};
use crate::{Error, Result};

const BODY_SIZE: usize = 24;
const INDENT: i32 = 720;
const SPACED_AFTER: u32 = 240;
const MARGIN: i32 = 1440;
const MONO: &str = "Courier New";
const BODY: &str = "BodyText";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxExportAnchors {
    pub export_id: String,
    pub scenes: Vec<(String, String)>,
}

pub fn export_id_for_book(book: &Book, preset: &CompilePreset) -> String {
    let mut h = blake3::Hasher::new();
    h.update(b"kalem-docx-export-v2\0");
    h.update(book.id.as_bytes());
    h.update(b"\0");
    h.update(book.title.as_bytes());
    h.update(b"\0");
    if let Some(author) = &book.author {
        h.update(author.as_bytes());
    }
    if let Some(desc) = &book.description {
        h.update(b"\0desc\0");
        h.update(desc.as_bytes());
    }
    if let Some(series) = &book.series {
        h.update(b"\0series\0");
        h.update(series.as_bytes());
    }
    if let Some(n) = &book.series_number {
        h.update(b"\0snum\0");
        h.update(n.as_bytes());
    }
    if let Ok(preset_json) = serde_json::to_vec(preset) {
        h.update(b"\0preset\0");
        h.update(&preset_json);
    }
    for (part, ch) in chapters(book) {
        h.update(b"\0ch\0");
        if let Some(p) = part {
            h.update(p.as_bytes());
        }
        if let Some(title) = &ch.title {
            h.update(title.as_bytes());
        }
        for sc in &ch.scenes {
            h.update(b"\0sc\0");
            h.update(sc.id.as_bytes());
            h.update(b"\0src\0");
            h.update(sc.source_hash.as_bytes());
            h.update(format!("{:?}", sc.blocks).as_bytes());
        }
    }
    for note in &book.notes {
        h.update(b"\0note\0");
        h.update(format!("{note:?}").as_bytes());
    }
    let mut asset_keys: Vec<&String> = book.assets.keys().collect();
    asset_keys.sort();
    for k in asset_keys {
        h.update(b"\0asset\0");
        h.update(k.as_bytes());
        let a = &book.assets[k];
        h.update(a.mime.as_bytes());
        h.update(blake3::hash(&a.bytes).as_bytes());
    }
    h.finalize().to_hex()[..12].to_string()
}

pub fn is_valid_export_id(s: &str) -> bool {
    s.len() == 12
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn render(book: &Book, preset: &CompilePreset) -> Result<Vec<u8>> {
    render_with_export_id(book, preset, None).map(|(bytes, _)| bytes)
}

pub fn render_with_export_id(
    book: &Book,
    preset: &CompilePreset,
    export_id: Option<&str>,
) -> Result<(Vec<u8>, Option<DocxExportAnchors>)> {
    let emit_anchors = export_id.filter(|_| preset.scene_anchors_enabled());
    if let Some(eid) = emit_anchors
        && !is_valid_export_id(eid)
    {
        return Err(Error::Invalid("invalid docx export id".into()));
    }
    let (text_w, text_h) = text_pt(preset.page);
    let mut w = Writer {
        preset,
        paras: Vec::new(),
        first: true,
        noted: std::collections::HashSet::new(),
        text_w,
        text_h,
        author: book.author.clone().unwrap_or_else(|| "Kalem".into()),
        in_note: false,
        comments: 0,
        book_lang: book.lang.clone(),
        run_hps: BODY_SIZE,
        rubies: Vec::new(),
    };
    if book.title_page {
        w.paras.push(
            Paragraph::new()
                .style("Title")
                .add_run(Run::new().add_text(&book.title)),
        );
        if let Some(a) = &book.author {
            w.paras.push(
                Paragraph::new()
                    .align(AlignmentType::Center)
                    .add_run(Run::new().add_text(a)),
            );
        }
    }
    let mut anchored_scenes: Vec<(String, String)> = Vec::new();
    let mut next_bm_id = 2usize;
    let level = book.chapter_level;
    for (part, chapter) in chapters(book) {
        if let Some(p) = part {
            w.heading(1, vec![Child::run(Run::new().add_text(p))], true);
        }
        match &chapter.title {
            Some(t) => w.heading(level, vec![Child::run(Run::new().add_text(t))], true),
            None => w
                .paras
                .push(Paragraph::new().page_break_before(true).style(BODY)),
        }
        w.first = true;
        for (i, scene) in chapter.scenes.iter().enumerate() {
            if i > 0 {
                w.scene_break();
            }
            let start_idx = w.paras.len();
            w.blocks(book, &scene.blocks, 0);
            if emit_anchors.is_some() {
                if w.paras.len() == start_idx {
                    w.paras.push(Paragraph::new().style(BODY));
                }
                let end_idx = w.paras.len() - 1;
                let token = format!("_kalem_s_{:04}", anchored_scenes.len() + 1);
                let bm_id = next_bm_id;
                next_bm_id += 1;
                w.paras[start_idx].children.insert(
                    0,
                    ParagraphChild::BookmarkStart(BookmarkStart::new(bm_id, &token)),
                );
                let last_para = std::mem::take(&mut w.paras[end_idx]);
                w.paras[end_idx] = last_para.add_bookmark_end(bm_id);
                anchored_scenes.push((token, scene.id.clone()));
            }
        }
    }
    if let Some(eid) = emit_anchors {
        if w.paras.is_empty() {
            w.paras.push(Paragraph::new().style(BODY));
        }
        let doc_marker = format!("_kalem_e_{eid}");
        w.paras[0].children.insert(
            0,
            ParagraphChild::BookmarkStart(BookmarkStart::new(1, &doc_marker)),
        );
        w.paras[0]
            .children
            .insert(1, ParagraphChild::BookmarkEnd(docx_rs::BookmarkEnd::new(1)));
    }

    let (width, height) = page_twips(preset.page);
    let fonts = RunFonts::new()
        .ascii(&preset.font)
        .hi_ansi(&preset.font)
        .cs(&preset.font);
    let spacing = LineSpacing::new()
        .line(480)
        .line_rule(LineSpacingType::Auto);
    let mut doc = Docx::new()
        .page_size(width, height)
        .page_margin(PageMargin {
            top: MARGIN,
            left: MARGIN,
            bottom: MARGIN,
            right: MARGIN,
            header: 720,
            footer: 720,
            gutter: 0,
        })
        .default_fonts(fonts.clone())
        .default_size(BODY_SIZE)
        .add_style(
            Style::new(BODY, StyleType::Paragraph)
                .name("Body Text")
                .based_on("Normal")
                .fonts(fonts.clone())
                .size(BODY_SIZE)
                .line_spacing(spacing.clone()),
        )
        .add_style(
            Style::new("Title", StyleType::Paragraph)
                .name("Title")
                .based_on("Normal")
                .fonts(fonts.clone())
                .size(40)
                .align(AlignmentType::Center)
                .line_spacing(LineSpacing::new().before(2880).after(480)),
        )
        .add_style(footnote_ref_style());
    for (n, size) in [(1usize, 32usize), (2, 28), (3, 24)] {
        doc = doc.add_style(
            Style::new(format!("Heading{n}"), StyleType::Paragraph)
                .name(format!("Heading {n}"))
                .based_on("Normal")
                .next(BODY)
                .fonts(fonts.clone())
                .size(size)
                .bold()
                .align(if n < 3 {
                    AlignmentType::Center
                } else {
                    AlignmentType::Left
                })
                .outline_lvl(n - 1),
        );
    }
    for p in std::mem::take(&mut w.paras) {
        doc = doc.add_paragraph(p);
    }
    if preset.running_heads {
        let surname = book
            .author
            .as_deref()
            .and_then(|a| a.split_whitespace().last())
            .map(|s| format!("{s} / "))
            .unwrap_or_default();
        let head = format!("{surname}{} / ", book.title.to_uppercase());
        doc = doc.header(
            Header::new().add_paragraph(
                Paragraph::new()
                    .align(AlignmentType::Right)
                    .add_run(Run::new().add_text(head))
                    .add_page_num(PageNum::new()),
            ),
        );
    } else if preset.page_numbers {
        doc = doc.footer(
            Footer::new().add_paragraph(
                Paragraph::new()
                    .align(AlignmentType::Center)
                    .add_page_num(PageNum::new()),
            ),
        );
    }
    if book.title_page && (preset.running_heads || preset.page_numbers) {
        doc = doc.first_header(Header::new()).title_pg();
        if !preset.running_heads {
            doc = doc.first_footer(Footer::new());
        }
    }
    let mut out = Cursor::new(Vec::new());
    doc.build()
        .pack(&mut out)
        .map_err(|e| Error::Invalid(format!("DOCX not written: {e}")))?;
    let bytes = out.into_inner();
    let tidied = tidy(&bytes, w.comments > 0, &w.rubies)
        .map_err(|e| Error::Invalid(format!("DOCX not written: {e}")))?;
    let anchors = emit_anchors.map(|eid| DocxExportAnchors {
        export_id: eid.to_string(),
        scenes: anchored_scenes,
    });
    Ok((tidied, anchors))
}

pub fn text_pt(page: PageSize) -> (f64, f64) {
    let (w, h) = page_twips(page);
    (
        f64::from(w as i32 - 2 * MARGIN) / 20.0,
        f64::from(h as i32 - 2 * MARGIN) / 20.0,
    )
}

pub fn emu(pt: f64) -> u32 {
    (pt * 12700.0).round() as u32
}

struct DocxRubyEntry {
    base: String,
    reading: String,
    fmt: Fmt,
    base_hps: usize,
    lang: String,
}

fn tidy(docx: &[u8], comments: bool, rubies: &[DocxRubyEntry]) -> zip::result::ZipResult<Vec<u8>> {
    let mut zin = zip::ZipArchive::new(Cursor::new(docx))?;
    let mut entries = Vec::new();
    for i in 0..zin.len() {
        let mut f = zin.by_index(i)?;
        let mut data = Vec::new();
        f.read_to_end(&mut data)?;
        entries.push((f.name().to_string(), f.compression(), f.is_dir(), data));
    }
    if !comments {
        entries.retain(|(name, ..)| {
            name != "word/comments.xml" && name != "word/commentsExtended.xml"
        });
    }
    let mut renames: Vec<(String, String)> = Vec::new();
    for (name, _, _, data) in &mut entries {
        let Some(stem) = name
            .strip_prefix("word/media/")
            .and_then(|n| n.strip_suffix(".png"))
        else {
            continue;
        };
        let ext = if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "jpeg"
        } else if data.starts_with(b"GIF8") {
            "gif"
        } else {
            continue;
        };
        let new = format!("{stem}.{ext}");
        renames.push((format!("media/{stem}.png"), format!("media/{new}")));
        *name = format!("word/media/{new}");
    }
    let max_comment = entries
        .iter()
        .find(|(n, ..)| n == "word/comments.xml")
        .map(|(_, _, _, d)| {
            let text = String::from_utf8_lossy(d);
            text.split("<w:comment w:id=\"")
                .skip(1)
                .filter_map(|r| r.split('"').next()?.parse::<u64>().ok())
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0);
    for (name, _, _, data) in &mut entries {
        if name == "[Content_Types].xml" && !comments {
            let text = String::from_utf8_lossy(data).into_owned();
            *data = drop_elements(
                &text,
                "<Override ",
                &["/word/comments.xml\"", "/word/commentsExtended.xml\""],
            )
            .into_bytes();
        } else if name == "word/_rels/document.xml.rels" && !comments {
            let text = String::from_utf8_lossy(data).into_owned();
            *data = drop_elements(
                &text,
                "<Relationship ",
                &["Target=\"commentsExtended.xml\"", "Target=\"comments.xml\""],
            )
            .into_bytes();
        } else if name == "word/comments.xml" {
            *data = undated(&String::from_utf8_lossy(data)).into_bytes();
        }
        if name.ends_with(".rels") && !renames.is_empty() {
            let mut text = String::from_utf8_lossy(data).into_owned();
            for (from, to) in &renames {
                text = text.replace(&format!("\"{from}\""), &format!("\"{to}\""));
            }
            *data = text.into_bytes();
        }
        if name == "word/document.xml" || name == "word/footnotes.xml" {
            let mut text = String::from_utf8_lossy(data).into_owned();
            let mut next_id = max_comment + 1;
            if text.contains("<w:ins ") || text.contains("<w:del ") {
                text = undated(&text);
                let footnotes = name == "word/footnotes.xml";
                let (renumbered, after) = renumber_changes(&text, next_id, footnotes);
                text = renumbered;
                next_id = after;
            }
            if name == "word/document.xml" && text.contains("<w:bookmarkStart ") {
                text = renumber_bookmarks(&text, next_id);
            }
            if !rubies.is_empty() && text.contains(crate::furigana::RUBY_OPEN) {
                text = expand_docx_rubies(&text, rubies);
            }
            *data = text.into_bytes();
        }
        if name == "word/document.xml" {
            let text = String::from_utf8_lossy(data).into_owned();
            let marks = ["<wp:docPr id=\"1\" name=\"Figure\"", "<pic:cNvPr id=\"0\""];
            let mut out = String::with_capacity(text.len());
            let mut rest: &str = &text;
            let mut n = 0;
            while let Some((at, k)) = marks
                .iter()
                .enumerate()
                .filter_map(|(k, m)| rest.find(m).map(|at| (at, k)))
                .min()
            {
                n += 1;
                out.push_str(&rest[..at]);
                out.push_str(&match k {
                    0 => format!("<wp:docPr id=\"{n}\" name=\"Figure {n}\""),
                    _ => format!("<pic:cNvPr id=\"{n}\""),
                });
                rest = &rest[at + marks[k].len()..];
            }
            out.push_str(rest);
            *data = out.into_bytes();
        }
    }
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, method, is_dir, data) in entries {
        let opts = zip::write::SimpleFileOptions::default().compression_method(method);
        if is_dir {
            z.add_directory(name.trim_end_matches('/'), opts)?;
        } else {
            z.start_file(name, opts)?;
            z.write_all(&data)?;
        }
    }
    Ok(z.finish()?.into_inner())
}

fn drop_elements(xml: &str, open: &str, needles: &[&str]) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find(open) {
        let end = rest[at..].find('>').map_or(rest.len(), |e| at + e + 1);
        out.push_str(&rest[..at]);
        let element = &rest[at..end];
        if !needles.iter().any(|n| element.contains(n)) {
            out.push_str(element);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn undated(xml: &str) -> String {
    xml.replace(" w:date=\"1970-01-01T00:00:00Z\"", "")
}

fn renumber_changes(xml: &str, from: u64, footnotes: bool) -> (String, u64) {
    let mut n = if footnotes { from + 1_000_000 } else { from };
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    loop {
        let next = ["<w:ins w:id=\"", "<w:del w:id=\""]
            .iter()
            .filter_map(|m| rest.find(m).map(|at| (at, m.len())))
            .min();
        let Some((at, len)) = next else { break };
        let value_end = rest[at + len..]
            .find('"')
            .map_or(rest.len(), |e| at + len + e);
        out.push_str(&rest[..at + len]);
        out.push_str(&n.to_string());
        n += 1;
        rest = &rest[value_end..];
    }
    out.push_str(rest);
    (out, n)
}

fn renumber_bookmarks(xml: &str, from: u64) -> String {
    let mut next_id = from;
    let mut mapping: HashMap<String, String> = HashMap::new();
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    loop {
        let next = ["<w:bookmarkStart w:id=\"", "<w:bookmarkEnd w:id=\""]
            .iter()
            .filter_map(|m| rest.find(m).map(|at| (at, m.len())))
            .min();
        let Some((at, len)) = next else { break };
        let value_end = rest[at + len..]
            .find('"')
            .map_or(rest.len(), |e| at + len + e);
        let old = &rest[at + len..value_end];
        let mapped = mapping.entry(old.to_string()).or_insert_with(|| {
            let assigned = next_id.to_string();
            next_id += 1;
            assigned
        });
        out.push_str(&rest[..at + len]);
        out.push_str(mapped);
        rest = &rest[value_end..];
    }
    out.push_str(rest);
    out
}

fn attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn ruby_xml(entry: &DocxRubyEntry) -> String {
    let base_hps = entry.base_hps.max(12);
    let rt_hps = (base_hps / 2).max(8);
    let raise_hps = base_hps.saturating_sub(2).max(12);
    let is_kana = crate::furigana::is_kana_only(&entry.reading);
    let is_cjk_rt = is_kana || crate::furigana::has_han(&entry.reading);
    let align = if is_cjk_rt {
        "distributeSpace"
    } else {
        "center"
    };
    let lid = if is_kana {
        "ja-JP"
    } else if crate::furigana::has_han(&entry.base) {
        "zh-CN"
    } else if entry.lang.eq_ignore_ascii_case("id") {
        "id-ID"
    } else {
        "en-US"
    };
    let mut base_rpr = String::new();
    let mut rt_rpr = String::new();
    if entry.fmt.bold {
        base_rpr.push_str("<w:b/>");
        rt_rpr.push_str("<w:b/>");
    }
    if entry.fmt.italic {
        base_rpr.push_str("<w:i/>");
        rt_rpr.push_str("<w:i/>");
    }
    if entry.fmt.strike {
        base_rpr.push_str("<w:strike/>");
    }
    base_rpr.push_str(&format!(
        "<w:sz w:val=\"{base_hps}\"/><w:szCs w:val=\"{base_hps}\"/>"
    ));
    rt_rpr.push_str(&format!(
        "<w:sz w:val=\"{rt_hps}\"/><w:szCs w:val=\"{rt_hps}\"/>"
    ));
    let t_tag = if entry.fmt.del { "w:delText" } else { "w:t" };
    format!(
        "<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val=\"{align}\"/><w:hps w:val=\"{rt_hps}\"/><w:hpsRaise w:val=\"{raise_hps}\"/><w:hpsBaseText w:val=\"{base_hps}\"/><w:lid w:val=\"{lid}\"/></w:rubyPr><w:rt><w:r><w:rPr>{rt_rpr}</w:rPr><{t_tag} xml:space=\"preserve\">{}</{t_tag}></w:r></w:rt><w:rubyBase><w:r><w:rPr>{base_rpr}</w:rPr><{t_tag} xml:space=\"preserve\">{}</{t_tag}></w:r></w:rubyBase></w:ruby></w:r>",
        attr(&entry.reading),
        attr(&entry.base),
    )
}

fn expand_docx_rubies(xml: &str, rubies: &[DocxRubyEntry]) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut emit_cursor = 0usize;
    let mut search_cursor = 0usize;
    let marker = format!("{}KRUBY", crate::furigana::RUBY_OPEN);
    while let Some(rel) = xml[search_cursor..].find(&marker) {
        let m_pos = search_cursor + rel;
        let after_m = m_pos + marker.len();
        let Some(close_rel) = xml[after_m..].find(crate::furigana::RUBY_CLOSE) else {
            break;
        };
        let hex = &xml[after_m..after_m + close_rel];
        let Ok(idx) = usize::from_str_radix(hex, 16) else {
            search_cursor = after_m;
            continue;
        };
        let Some(entry) = rubies.get(idx) else {
            search_cursor = after_m;
            continue;
        };
        let Some(run_start_rel) = xml[emit_cursor..m_pos]
            .rfind("<w:r>")
            .or_else(|| xml[emit_cursor..m_pos].rfind("<w:r "))
        else {
            search_cursor = after_m;
            continue;
        };
        let run_start = emit_cursor + run_start_rel;
        let Some(run_end_rel) = xml[after_m + close_rel..].find("</w:r>") else {
            break;
        };
        let run_end = after_m + close_rel + run_end_rel + "</w:r>".len();
        let run_xml = &xml[run_start..run_end];
        let token = format!(
            "{}KRUBY{idx:06x}{}",
            crate::furigana::RUBY_OPEN,
            crate::furigana::RUBY_CLOSE
        );
        if !run_xml.contains(&format!(">{token}</w:t>"))
            && !run_xml.contains(&format!(">{token}</w:delText>"))
        {
            search_cursor = after_m;
            continue;
        }
        out.push_str(&xml[emit_cursor..run_start]);
        out.push_str(&ruby_xml(entry));
        emit_cursor = run_end;
        search_cursor = run_end;
    }
    out.push_str(&xml[emit_cursor..]);
    out
}

fn footnote_ref_style() -> Style {
    let mut s = Style::new("FootnoteReference", StyleType::Character).name("footnote reference");
    s.run_property = s.run_property.vert_align(VertAlignType::SuperScript);
    s
}

pub fn page_twips(page: PageSize) -> (u32, u32) {
    match page {
        PageSize::A5 => (8391, 11906),
        PageSize::A4 => (11906, 16838),
        PageSize::Letter => (12240, 15840),
        PageSize::Trade => (8640, 12960),
        PageSize::Kdp5x8 => (7200, 11520),
        PageSize::Kdp525x8 => (7560, 11520),
        PageSize::Kdp55x85 => (7920, 12240),
        PageSize::Id13x19 => (7370, 10772),
        PageSize::Id14x20 => (7937, 11339),
    }
}

struct Writer<'a> {
    preset: &'a CompilePreset,
    paras: Vec<Paragraph>,
    first: bool,
    noted: std::collections::HashSet<u32>,
    text_w: f64,
    text_h: f64,
    author: String,
    in_note: bool,
    comments: u32,
    book_lang: String,
    run_hps: usize,
    rubies: Vec<DocxRubyEntry>,
}

impl Writer<'_> {
    fn heading(&mut self, level: u8, children: Vec<Child>, page_break: bool) {
        let style = format!("Heading{}", level.clamp(1, 3));
        let mut p = Paragraph::new().style(&style).page_break_before(page_break);
        for c in children {
            if !matches!(c, Child::Link(..)) {
                p = c.add_to(p);
            }
        }
        self.paras.push(p);
        self.first = true;
    }

    fn scene_break(&mut self) {
        self.paras.push(
            Paragraph::new()
                .style(BODY)
                .align(AlignmentType::Center)
                .add_run(Run::new().add_text("#")),
        );
        self.first = true;
    }

    fn body(&self, depth: i32) -> Paragraph {
        let left = (depth > 0).then_some(INDENT * depth);
        let p = Paragraph::new().style(BODY);
        match self.preset.paragraphs {
            CompileParagraphs::Book if !self.first && depth == 0 => {
                p.indent(left, Some(SpecialIndentType::FirstLine(INDENT)), None, None)
            }
            CompileParagraphs::Book => match left {
                Some(_) => p.indent(left, None, None, None),
                None => p,
            },
            CompileParagraphs::Spaced => {
                let p = p.line_spacing(
                    LineSpacing::new()
                        .line(480)
                        .line_rule(LineSpacingType::Auto)
                        .after(SPACED_AFTER),
                );
                match left {
                    Some(_) => p.indent(left, None, None, None),
                    None => p,
                }
            }
        }
    }

    fn blocks(&mut self, book: &Book, blocks: &[Block], depth: i32) {
        for b in blocks {
            match b {
                Block::Para { c } => {
                    let mut p = self.body(depth);
                    for child in self.inlines(book, c, Fmt::default()) {
                        p = child.add_to(p);
                    }
                    self.paras.push(p);
                    self.first = false;
                }
                Block::Heading { level, c } => {
                    let prev_hps = self.run_hps;
                    self.run_hps = match (*level).clamp(1, 3) {
                        1 => 32,
                        2 => 28,
                        _ => 24,
                    };
                    let children = self.inlines(book, c, Fmt::default());
                    self.run_hps = prev_hps;
                    self.heading(*level, children, false);
                }
                Block::Quote { c } => {
                    self.first = true;
                    self.blocks(book, c, depth + 1);
                    self.first = true;
                }
                Block::List {
                    ordered,
                    start,
                    items,
                } => {
                    for (i, item) in items.iter().enumerate() {
                        let marker = if *ordered {
                            format!("{}.\t", *start as usize + i)
                        } else {
                            "\u{2022}\t".to_string()
                        };
                        let at = self.paras.len();
                        self.first = true;
                        self.blocks(book, item, depth + 1);
                        if let Some(p) = self.paras.get_mut(at) {
                            p.children.insert(
                                0,
                                docx_rs::ParagraphChild::Run(Box::new(
                                    Run::new().add_text(&marker),
                                )),
                            );
                        }
                    }
                    self.first = true;
                }
                Block::CodeBlock { v } => {
                    for line in v.split('\n') {
                        self.paras.push(
                            Paragraph::new()
                                .style(BODY)
                                .add_run(mono(Run::new().add_text(line))),
                        );
                    }
                    self.first = true;
                }
                Block::SceneBreak => self.scene_break(),
                Block::Image {
                    alt,
                    asset: Some(a),
                    ..
                } => {
                    let Some(d) = book.assets.get(a) else {
                        continue;
                    };
                    let (w, h) = ir::fit_pt(d.width, d.height, self.text_w, self.text_h);
                    let pic = Pic::new_with_dimensions(d.bytes.clone(), d.width, d.height)
                        .size(emu(w), emu(h));
                    self.paras.push(
                        Paragraph::new()
                            .style(BODY)
                            .align(AlignmentType::Center)
                            .add_run(Run::new().add_image(pic)),
                    );
                    if !alt.is_empty() {
                        self.paras.push(
                            Paragraph::new()
                                .style(BODY)
                                .align(AlignmentType::Center)
                                .add_run(Run::new().italic().add_text(alt)),
                        );
                    }
                    self.first = true;
                }
                Block::Image { .. } => {}
            }
        }
    }

    fn inlines(&mut self, book: &Book, c: &[Inline], f: Fmt) -> Vec<Child> {
        let mut out = Vec::new();
        for i in c {
            match i {
                Inline::Text { v } => out.push(Child::run(f.text(v))),
                Inline::Ruby { base, reading } => {
                    let idx = self.rubies.len();
                    self.rubies.push(DocxRubyEntry {
                        base: base.clone(),
                        reading: reading.clone(),
                        fmt: f,
                        base_hps: self.run_hps,
                        lang: self.book_lang.clone(),
                    });
                    let token = format!(
                        "{}KRUBY{idx:06x}{}",
                        crate::furigana::RUBY_OPEN,
                        crate::furigana::RUBY_CLOSE
                    );
                    out.push(Child::run(f.text(&token)));
                }
                Inline::Emph { c } => out.extend(self.inlines(book, c, Fmt { italic: true, ..f })),
                Inline::Strong { c } => out.extend(self.inlines(book, c, Fmt { bold: true, ..f })),
                Inline::Strike { c } => {
                    out.extend(self.inlines(book, c, Fmt { strike: true, ..f }))
                }
                Inline::Code { v } => out.push(Child::run(mono(f.text(v)))),
                Inline::Link { url, c, .. } => {
                    let runs = flat_runs(self.inlines(book, c, f));
                    if let Some(safe) = super::safe_url::normalize_safe_url(url) {
                        out.push(Child::Link(safe, runs));
                    } else {
                        for r in runs {
                            out.push(Child::run(r));
                        }
                    }
                }
                Inline::Ins { c } => {
                    let runs = flat_runs(self.inlines(book, c, f));
                    out.push(Child::Ins(self.author.clone(), runs));
                }
                Inline::Del { c, .. } => {
                    let runs = flat_runs(self.inlines(book, c, Fmt { del: true, ..f }));
                    out.push(Child::Del(self.author.clone(), runs));
                }
                Inline::Comment { c, .. } if self.in_note => {
                    out.extend(self.inlines(book, c, f));
                }
                Inline::Comment { id, text, c } => {
                    let comment = Comment::new(*id as usize)
                        .author(attr(&self.author))
                        .add_paragraph(Paragraph::new().add_run(Run::new().add_text(text)));
                    self.comments += 1;
                    out.push(Child::CommentStart(Box::new(comment)));
                    out.extend(self.inlines(book, c, f));
                    out.push(Child::CommentEnd(*id as usize));
                }
                Inline::Br => out.push(Child::run(Run::new().add_break(BreakType::TextWrapping))),
                Inline::Note { n, .. } => {
                    if self.noted.insert(*n) {
                        let content = book
                            .notes
                            .iter()
                            .find(|x| x.n == *n)
                            .map(|x| self.note_paragraphs(book, &x.blocks))
                            .unwrap_or_default();
                        let note = Footnote {
                            id: *n as usize,
                            content,
                        };
                        out.push(Child::run(Run::new().add_footnote_reference(note)));
                    } else {
                        out.push(Child::run(
                            Run::new()
                                .style("FootnoteReference")
                                .add_text(n.to_string()),
                        ));
                    }
                }
            }
        }
        out
    }

    fn note_paragraphs(&mut self, book: &Book, blocks: &[Block]) -> Vec<Paragraph> {
        let mut sub = Writer {
            preset: self.preset,
            paras: Vec::new(),
            first: true,
            noted: std::mem::take(&mut self.noted),
            text_w: self.text_w,
            text_h: self.text_h,
            author: self.author.clone(),
            in_note: true,
            comments: 0,
            book_lang: self.book_lang.clone(),
            run_hps: 20,
            rubies: std::mem::take(&mut self.rubies),
        };
        sub.blocks(book, blocks, 0);
        self.noted = sub.noted;
        self.rubies = sub.rubies;
        sub.paras
            .into_iter()
            .map(|p| {
                p.line_spacing(
                    LineSpacing::new()
                        .line(240)
                        .line_rule(LineSpacingType::Auto),
                )
                .size(20)
            })
            .collect()
    }
}

#[derive(Clone, Copy, Default)]
struct Fmt {
    italic: bool,
    bold: bool,
    strike: bool,
    del: bool,
}

impl Fmt {
    fn text(self, v: &str) -> Run {
        let r = if self.del {
            Run::new().add_delete_text(v)
        } else {
            Run::new().add_text(v)
        };
        self.run(r)
    }

    fn run(self, mut r: Run) -> Run {
        if self.italic {
            r = r.italic();
        }
        if self.bold {
            r = r.bold();
        }
        if self.strike {
            r = r.strike();
        }
        r
    }
}

enum Child {
    Run(Box<Run>),
    Link(String, Vec<Run>),
    Ins(String, Vec<Run>),
    Del(String, Vec<Run>),
    CommentStart(Box<Comment>),
    CommentEnd(usize),
}

fn flat_runs(children: Vec<Child>) -> Vec<Run> {
    let mut out = Vec::new();
    for c in children {
        match c {
            Child::Run(r) => out.push(*r),
            Child::Link(_, runs) | Child::Ins(_, runs) => out.extend(runs),
            Child::Del(..) | Child::CommentStart(_) | Child::CommentEnd(_) => {}
        }
    }
    out
}

impl Child {
    fn run(r: Run) -> Self {
        Child::Run(Box::new(r))
    }

    fn add_to(self, p: Paragraph) -> Paragraph {
        match self {
            Child::Run(r) => p.add_run(*r),
            Child::Link(url, runs) => {
                let mut h = Hyperlink::new(url, HyperlinkType::External);
                for r in runs {
                    h = h.add_run(r.underline("single").color("1F4E79"));
                }
                p.add_hyperlink(h)
            }
            Child::Ins(author, runs) => {
                let mut ins = Insert::new_with_empty().author(author);
                for r in runs {
                    ins = ins.add_run(r);
                }
                p.add_insert(ins)
            }
            Child::Del(author, runs) => {
                let mut del = Delete::new().author(author);
                for r in runs {
                    del = del.add_run(r);
                }
                p.add_delete(del)
            }
            Child::CommentStart(c) => p.add_comment_start(*c),
            Child::CommentEnd(id) => p.add_comment_end(id),
        }
    }
}

fn mono(r: Run) -> Run {
    r.fonts(RunFonts::new().ascii(MONO).hi_ansi(MONO).cs(MONO))
}
