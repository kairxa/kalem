use std::collections::{HashMap, HashSet};
use std::num::NonZeroUsize;

use serde_json::{Value as JsonValue, json};
use typst::foundations::{Bytes, Smart};
use typst::layout::PageRanges;
use typst_kit::fonts::FontStore;
use typst_layout::PagedDocument;
use unicode_segmentation::UnicodeSegmentation;

use super::fonts::{collect_rendered_strings, detect_missing_scripts, prose_font_stack};
use super::{BookWorld, MONO, image_path, images, messages, page_mm, prepare, typst_lang};
use crate::export::DEFAULT_FONT;
use crate::export::ir::{self, Block, Book, Division, Inline, Input, Plan, PlanChapter, PlanItem};
use crate::model::{
    ChapterAlign, ChapterStart, CompileParagraphs, CompilePreset, CompileWarning, HeaderStyle,
    InteriorPreset, PageNumberPos, PageSize, PdfInterior, SceneBreakStyle,
};
use crate::{Error, Result};

pub const STUDIO_TEMPLATE: &str = include_str!("studio.typ");

pub const MAX_PREVIEW_SCENES: usize = 16;
pub const MAX_PREVIEW_BODY_BYTES: usize = 96 * 1024;
pub const MAX_PREVIEW_BLOCKS: usize = 400;
pub const MAX_PREVIEW_INLINES: usize = 20_000;
pub const MAX_PREVIEW_FOOTNOTES: usize = 64;
pub const MAX_PREVIEW_IMAGES: usize = 8;
pub const MAX_PREVIEW_IMAGE_PIXELS: u64 = 16 * 1024 * 1024;
pub const MAX_PREVIEW_PDF_BYTES: usize = 8 * 1024 * 1024;

pub fn preset_defaults(preset: InteriorPreset) -> PdfInterior {
    match preset {
        InteriorPreset::Classic | InteriorPreset::Custom => PdfInterior {
            preset,
            font_size_tenths: 105,
            leading_pct: 145,
            mirrored_margins: true,
            inside_mm: 20,
            outside_mm: 15,
            top_mm: 18,
            bottom_mm: 20,
            chapter_align: ChapterAlign::Center,
            chapter_start: ChapterStart::Recto,
            header_style: HeaderStyle::BookAndChapter,
            page_number_pos: PageNumberPos::BottomOuter,
            large_initial: true,
            scene_break: SceneBreakStyle::Asterism,
            widow_orphan: true,
        },
        InteriorPreset::Modern => PdfInterior {
            preset,
            font_size_tenths: 105,
            leading_pct: 150,
            mirrored_margins: true,
            inside_mm: 19,
            outside_mm: 16,
            top_mm: 18,
            bottom_mm: 20,
            chapter_align: ChapterAlign::Left,
            chapter_start: ChapterStart::Any,
            header_style: HeaderStyle::TitleOnly,
            page_number_pos: PageNumberPos::TopOuter,
            large_initial: false,
            scene_break: SceneBreakStyle::Rule,
            widow_orphan: true,
        },
        InteriorPreset::Trade => PdfInterior {
            preset,
            font_size_tenths: 110,
            leading_pct: 142,
            mirrored_margins: true,
            inside_mm: 22,
            outside_mm: 16,
            top_mm: 19,
            bottom_mm: 21,
            chapter_align: ChapterAlign::Center,
            chapter_start: ChapterStart::Recto,
            header_style: HeaderStyle::AuthorAndTitle,
            page_number_pos: PageNumberPos::BottomOuter,
            large_initial: false,
            scene_break: SceneBreakStyle::Stars,
            widow_orphan: true,
        },
        InteriorPreset::Serial => PdfInterior {
            preset,
            font_size_tenths: 105,
            leading_pct: 145,
            mirrored_margins: false,
            inside_mm: 16,
            outside_mm: 16,
            top_mm: 18,
            bottom_mm: 20,
            chapter_align: ChapterAlign::Left,
            chapter_start: ChapterStart::Any,
            header_style: HeaderStyle::TitleOnly,
            page_number_pos: PageNumberPos::BottomCenter,
            large_initial: false,
            scene_break: SceneBreakStyle::Stars,
            widow_orphan: true,
        },
        InteriorPreset::Essay => PdfInterior {
            preset,
            font_size_tenths: 110,
            leading_pct: 155,
            mirrored_margins: true,
            inside_mm: 22,
            outside_mm: 18,
            top_mm: 20,
            bottom_mm: 22,
            chapter_align: ChapterAlign::Left,
            chapter_start: ChapterStart::Any,
            header_style: HeaderStyle::BookAndChapter,
            page_number_pos: PageNumberPos::BottomCenter,
            large_initial: false,
            scene_break: SceneBreakStyle::Fleuron,
            widow_orphan: true,
        },
    }
}

pub fn validate_interior(interior: &PdfInterior, page: PageSize) -> Result<PdfInterior> {
    if !(85..=140).contains(&interior.font_size_tenths) {
        return Err(Error::Invalid(
            "font size must be between 8.5 pt and 14.0 pt".into(),
        ));
    }
    if !(115..=180).contains(&interior.leading_pct) {
        return Err(Error::Invalid(
            "line spacing must be between 115% and 180%".into(),
        ));
    }
    if !(10..=35).contains(&interior.inside_mm) {
        return Err(Error::Invalid(
            "inside margin must be between 10 mm and 35 mm".into(),
        ));
    }
    if !(10..=30).contains(&interior.outside_mm) {
        return Err(Error::Invalid(
            "outside margin must be between 10 mm and 30 mm".into(),
        ));
    }
    if !(12..=35).contains(&interior.top_mm) {
        return Err(Error::Invalid(
            "top margin must be between 12 mm and 35 mm".into(),
        ));
    }
    if !(14..=35).contains(&interior.bottom_mm) {
        return Err(Error::Invalid(
            "bottom margin must be between 14 mm and 35 mm".into(),
        ));
    }
    let (w_mm, h_mm) = page_mm(page);
    let horiz = if interior.mirrored_margins {
        f64::from(interior.inside_mm) + f64::from(interior.outside_mm)
    } else {
        2.0 * f64::from(interior.outside_mm)
    };
    let vert = f64::from(interior.top_mm) + f64::from(interior.bottom_mm);
    if w_mm - horiz < 60.0 || h_mm - vert < 80.0 {
        return Err(Error::Invalid(
            "margins leave too little printable text area for this page size".into(),
        ));
    }
    Ok(interior.clone())
}

pub fn studio_text_pt(interior: &PdfInterior, page: PageSize) -> (f64, f64) {
    let (w_mm, h_mm) = page_mm(page);
    let horiz = if interior.mirrored_margins {
        f64::from(interior.inside_mm) + f64::from(interior.outside_mm)
    } else {
        2.0 * f64::from(interior.outside_mm)
    };
    let vert = f64::from(interior.top_mm) + f64::from(interior.bottom_mm);
    let pt = |mm: f64| mm * 72.0 / 25.4;
    (pt((w_mm - horiz).max(60.0)), pt((h_mm - vert).max(80.0)))
}

pub fn kdp_gutter_warning(
    interior: &PdfInterior,
    page: PageSize,
    pages: u32,
) -> Option<CompileWarning> {
    if !page.is_kdp_trim() || pages < 24 {
        return None;
    }
    let (min_mm, recommended_mm) = match pages {
        24..=150 => (9.6, 10u16),
        151..=300 => (12.7, 13),
        301..=500 => (15.9, 16),
        501..=700 => (19.1, 20),
        _ => (22.3, 23),
    };
    let bind_mm = if interior.mirrored_margins {
        interior.inside_mm
    } else {
        interior.outside_mm
    };
    (f64::from(bind_mm) < min_mm).then_some(CompileWarning::GutterNarrow {
        inside_mm: bind_mm,
        recommended_mm,
        pages,
    })
}

pub fn studio_book_json(
    book: &Book,
    preset: &CompilePreset,
    interior: &PdfInterior,
    font: &str,
    fonts: &FontStore,
) -> JsonValue {
    let lang = typst_lang(&book.lang);
    let mut v = serde_json::to_value(book).expect("the IR serialises");
    let hyphenate = lang == "id";
    let mut seen = HashSet::new();
    let text = studio_text_pt(interior, preset.page);
    images(&mut v["divisions"], book, text);
    prepare(&mut v["divisions"], hyphenate, &mut seen);
    if interior.large_initial {
        apply_large_initials(&mut v["divisions"]);
    }
    let mut notes = serde_json::Map::new();
    for n in &book.notes {
        let mut blocks = serde_json::to_value(&n.blocks).expect("the IR serialises");
        images(&mut blocks, book, text);
        prepare(&mut blocks, hyphenate, &mut seen);
        notes.insert(n.n.to_string(), blocks);
    }
    v["notes"] = JsonValue::Object(notes);
    let (width, height) = page_mm(preset.page);
    let mono: Vec<&str> = MONO
        .iter()
        .copied()
        .filter(|f| fonts.book().contains_family(&f.to_lowercase()))
        .collect();
    let (scene_break, scene_break_text) = match interior.scene_break {
        SceneBreakStyle::Asterism => ("asterism", "\u{2042}"),
        SceneBreakStyle::Stars => ("stars", "* * *"),
        SceneBreakStyle::Fleuron => ("fleuron", "\u{2767}"),
        SceneBreakStyle::Rule => ("rule", ""),
        SceneBreakStyle::Blank => ("blank", ""),
    };
    let chapter_align = match interior.chapter_align {
        ChapterAlign::Center => "center",
        ChapterAlign::Left => "left",
    };
    let chapter_start = match interior.chapter_start {
        ChapterStart::Any => "any",
        ChapterStart::Recto => "recto",
    };
    let header_style = match interior.header_style {
        HeaderStyle::BookAndChapter => "book_and_chapter",
        HeaderStyle::TitleOnly => "title_only",
        HeaderStyle::AuthorAndTitle => "author_and_title",
        HeaderStyle::None => "none",
    };
    let page_number_pos = match interior.page_number_pos {
        PageNumberPos::BottomCenter => "bottom_center",
        PageNumberPos::BottomOuter => "bottom_outer",
        PageNumberPos::TopOuter => "top_outer",
        PageNumberPos::None => "none",
    };
    let font_stack = prose_font_stack(font, &book.lang, fonts);
    v["cfg"] = json!({
        "width": width,
        "height": height,
        "mirrored_margins": interior.mirrored_margins,
        "inside_mm": interior.inside_mm,
        "outside_mm": interior.outside_mm,
        "top_mm": interior.top_mm,
        "bottom_mm": interior.bottom_mm,
        "font": font,
        "fonts": font_stack,
        "mono": mono,
        "size": f64::from(interior.font_size_tenths) / 10.0,
        "leading_pct": interior.leading_pct,
        "lang": lang,
        "book": preset.paragraphs == CompileParagraphs::Book,
        "chapter_level": book.chapter_level,
        "chapter_align": chapter_align,
        "chapter_start": chapter_start,
        "header_style": header_style,
        "page_number_pos": page_number_pos,
        "scene_break": scene_break,
        "scene_break_text": scene_break_text,
        "widow_orphan": interior.widow_orphan,
    });
    v
}

pub fn layout_studio(
    book: &Book,
    preset: &CompilePreset,
    interior: &PdfInterior,
    fonts: &FontStore,
) -> Result<(PagedDocument, Vec<CompileWarning>)> {
    let valid = validate_interior(interior, preset.page)?;
    let mut warnings = Vec::new();
    let mut font = preset.font.trim().to_string();
    if !fonts.book().contains_family(&font.to_lowercase()) {
        warnings.push(CompileWarning::FontMissing { font: font.clone() });
        font = DEFAULT_FONT.to_string();
    }
    let data = studio_book_json(book, preset, &valid, &font, fonts);
    let stack = prose_font_stack(&font, &book.lang, fonts);
    let mut rendered_texts = Vec::new();
    collect_rendered_strings(&data["title"], &mut rendered_texts);
    collect_rendered_strings(&data["divisions"], &mut rendered_texts);
    collect_rendered_strings(&data["notes"], &mut rendered_texts);
    for script in detect_missing_scripts(fonts, &stack, &rendered_texts) {
        warnings.push(CompileWarning::GlyphsMissing { script });
    }
    let images: Vec<(String, Bytes)> = book
        .assets
        .values()
        .map(|d| (image_path(&d.file), Bytes::new(d.bytes.clone())))
        .collect();
    let world = BookWorld::new_with_template(fonts, STUDIO_TEMPLATE, data.to_string(), &images);
    let doc = typst::compile::<PagedDocument>(&world)
        .output
        .map_err(|e| Error::Invalid(format!("PDF layout failed: {}", messages(&e))))?;
    Ok((doc, warnings))
}

pub fn render_studio(
    book: &Book,
    preset: &CompilePreset,
    interior: &PdfInterior,
    fonts: &FontStore,
) -> Result<(Vec<u8>, u32, Vec<CompileWarning>)> {
    let (doc, mut warnings) = layout_studio(book, preset, interior, fonts)?;
    let (pdf, pages) = super::export_paged_pdf(&doc, &format!("kalem-{}", book.id))?;
    if let Some(w) = kdp_gutter_warning(interior, preset.page, pages) {
        warnings.push(w);
    }
    Ok((pdf, pages, warnings))
}

pub fn truncate_input_for_preview(input: &Input) -> (Input, bool) {
    let mut truncated = false;
    let mut kept_ids: HashSet<String> = HashSet::new();
    let mut kept_bytes = 0usize;
    let mut kept_scenes = 0usize;

    let mut new_items = Vec::new();
    for item in &input.plan.items {
        match item {
            PlanItem::Part { title, chapters } => {
                let mut kept_chapters = Vec::new();
                for ch in chapters {
                    let mut docs = Vec::new();
                    for id in &ch.docs {
                        let body = input.bodies.get(id).map(String::as_str).unwrap_or("");
                        if kept_scenes >= MAX_PREVIEW_SCENES
                            || (kept_scenes > 0
                                && kept_bytes.saturating_add(body.len()) > MAX_PREVIEW_BODY_BYTES)
                        {
                            truncated = true;
                            continue;
                        }
                        kept_scenes += 1;
                        kept_bytes =
                            kept_bytes.saturating_add(body.len().min(MAX_PREVIEW_BODY_BYTES));
                        kept_ids.insert(id.clone());
                        docs.push(id.clone());
                    }
                    if !docs.is_empty() {
                        kept_chapters.push(PlanChapter {
                            title: ch.title.clone(),
                            docs,
                        });
                    }
                }
                if !kept_chapters.is_empty() {
                    new_items.push(PlanItem::Part {
                        title: title.clone(),
                        chapters: kept_chapters,
                    });
                }
            }
            PlanItem::Chapter(ch) => {
                let mut docs = Vec::new();
                for id in &ch.docs {
                    let body = input.bodies.get(id).map(String::as_str).unwrap_or("");
                    if kept_scenes >= MAX_PREVIEW_SCENES
                        || (kept_scenes > 0
                            && kept_bytes.saturating_add(body.len()) > MAX_PREVIEW_BODY_BYTES)
                    {
                        truncated = true;
                        continue;
                    }
                    kept_scenes += 1;
                    kept_bytes = kept_bytes.saturating_add(body.len().min(MAX_PREVIEW_BODY_BYTES));
                    kept_ids.insert(id.clone());
                    docs.push(id.clone());
                }
                if !docs.is_empty() {
                    new_items.push(PlanItem::Chapter(PlanChapter {
                        title: ch.title.clone(),
                        docs,
                    }));
                }
            }
        }
    }

    let mut bodies = HashMap::new();
    let mut paths = HashMap::new();
    for id in &kept_ids {
        if let Some(body) = input.bodies.get(id) {
            if body.len() > MAX_PREVIEW_BODY_BYTES {
                truncated = true;
                let mut end = MAX_PREVIEW_BODY_BYTES;
                while end > 0 && !body.is_char_boundary(end) {
                    end -= 1;
                }
                bodies.insert(id.clone(), body[..end].to_string());
            } else {
                bodies.insert(id.clone(), body.clone());
            }
        }
        if let Some(p) = input.paths.get(id) {
            paths.insert(id.clone(), p.clone());
        }
    }

    let out = Input {
        id: input.id.clone(),
        title: input.title.clone(),
        author: input.author.clone(),
        lang: input.lang.clone(),
        plan: Plan {
            items: new_items,
            excluded: input.plan.excluded,
        },
        bodies,
        paths,
        titles: HashMap::new(),
        hashes: HashMap::new(),
        chapter_nodes: Vec::new(),
        root: input.root.clone(),
        suggestions: input.suggestions,
        comments: input.comments,
        description: None,
        series: None,
        series_number: None,
        cover: None,
    };
    (out, truncated)
}

pub fn count_blocks_recursive(blk: &Block) -> usize {
    match blk {
        Block::Quote { c } => 1 + c.iter().map(count_blocks_recursive).sum::<usize>(),
        Block::List { items, .. } => {
            1 + items
                .iter()
                .flat_map(|i| i.iter())
                .map(count_blocks_recursive)
                .sum::<usize>()
        }
        _ => 1,
    }
}

fn collect_block_images(
    blk: &mut Block,
    assets: &std::collections::BTreeMap<String, crate::export::ir::ImageData>,
    used_assets: &mut HashSet<String>,
    image_count: &mut usize,
    pixel_total: &mut u64,
    truncated: &mut bool,
) -> bool {
    match blk {
        Block::Image { asset, .. } => {
            if let Some(a) = asset.as_ref() {
                if used_assets.contains(a) {
                    return true;
                }
                let ok = assets.get(a).is_some_and(|d| {
                    let px = u64::from(d.width) * u64::from(d.height);
                    *image_count < MAX_PREVIEW_IMAGES
                        && pixel_total.saturating_add(px) <= MAX_PREVIEW_IMAGE_PIXELS
                });
                if ok {
                    if let Some(d) = assets.get(a) {
                        *image_count += 1;
                        *pixel_total =
                            pixel_total.saturating_add(u64::from(d.width) * u64::from(d.height));
                    }
                    used_assets.insert(a.clone());
                    true
                } else {
                    *truncated = true;
                    false
                }
            } else {
                true
            }
        }
        Block::Quote { c } => {
            c.retain_mut(|inner| {
                collect_block_images(
                    inner,
                    assets,
                    used_assets,
                    image_count,
                    pixel_total,
                    truncated,
                )
            });
            true
        }
        Block::List { items, .. } => {
            for item in items {
                item.retain_mut(|inner| {
                    collect_block_images(
                        inner,
                        assets,
                        used_assets,
                        image_count,
                        pixel_total,
                        truncated,
                    )
                });
            }
            true
        }
        _ => true,
    }
}

#[cfg(test)]
pub(crate) fn cap_book_for_preview(book: &mut Book) -> bool {
    cap_book_for_preview_inner(book)
}

#[cfg(not(test))]
fn cap_book_for_preview(book: &mut Book) -> bool {
    cap_book_for_preview_inner(book)
}

fn cap_book_for_preview_inner(book: &mut Book) -> bool {
    let mut truncated = false;
    let mut block_budget = MAX_PREVIEW_BLOCKS;
    let mut inline_budget = MAX_PREVIEW_INLINES;
    let mut used_notes: HashSet<u32> = HashSet::new();
    let mut used_assets: HashSet<String> = HashSet::new();
    let mut image_count = 0usize;
    let mut pixel_total = 0u64;

    for div in &mut book.divisions {
        let chapters = match div {
            Division::Part { chapters, .. } => chapters.as_mut_slice(),
            Division::Chapter(c) => std::slice::from_mut(c),
        };
        for ch in chapters {
            for sc in &mut ch.scenes {
                let mut kept = Vec::new();
                for mut blk in std::mem::take(&mut sc.blocks) {
                    let b_cost = count_blocks_recursive(&blk);
                    if b_cost > block_budget || inline_budget == 0 {
                        truncated = true;
                        break;
                    }
                    if !collect_block_images(
                        &mut blk,
                        &book.assets,
                        &mut used_assets,
                        &mut image_count,
                        &mut pixel_total,
                        &mut truncated,
                    ) {
                        continue;
                    }
                    let count = count_block_inlines(&blk, &mut used_notes);
                    if count > inline_budget {
                        truncated = true;
                        break;
                    }
                    block_budget -= b_cost;
                    inline_budget -= count;
                    prune_note_refs(&mut blk, MAX_PREVIEW_FOOTNOTES as u32);
                    kept.push(blk);
                }
                sc.blocks = kept;
            }
        }
    }

    if book.notes.len() > MAX_PREVIEW_FOOTNOTES {
        truncated = true;
    }
    let mut kept_notes = Vec::new();
    for mut note in std::mem::take(&mut book.notes) {
        if note.n > MAX_PREVIEW_FOOTNOTES as u32 || !used_notes.contains(&note.n) {
            continue;
        }
        let mut kept_nb = Vec::new();
        for mut blk in note.blocks {
            let b_cost = count_blocks_recursive(&blk);
            let mut dummy = HashSet::new();
            let i_cost = count_block_inlines(&blk, &mut dummy);
            if b_cost > block_budget || i_cost > inline_budget {
                truncated = true;
                break;
            }
            if !collect_block_images(
                &mut blk,
                &book.assets,
                &mut used_assets,
                &mut image_count,
                &mut pixel_total,
                &mut truncated,
            ) {
                continue;
            }
            block_budget -= b_cost;
            inline_budget -= i_cost;
            kept_nb.push(blk);
        }
        note.blocks = kept_nb;
        kept_notes.push(note);
    }
    book.notes = kept_notes;
    book.assets.retain(|k, _| used_assets.contains(k));
    truncated
}

pub type PreviewPdfOutput = (Vec<u8>, u32, u32, bool, Vec<CompileWarning>);

pub fn render_preview_pdf(
    input: &Input,
    preset: &CompilePreset,
    max_pages: u32,
    fonts: &FontStore,
) -> Result<PreviewPdfOutput> {
    let (bounded_input, pre_truncated) = truncate_input_for_preview(input);
    render_preview_pdf_cancellable(
        &bounded_input,
        preset,
        max_pages,
        fonts,
        pre_truncated,
        || false,
    )?
    .ok_or_else(|| Error::Invalid("PDF preview cancelled".into()))
}

pub fn render_preview_pdf_cancellable(
    input: &Input,
    preset: &CompilePreset,
    max_pages: u32,
    fonts: &FontStore,
    pre_truncated: bool,
    cancelled: impl Fn() -> bool,
) -> Result<Option<PreviewPdfOutput>> {
    let clamped_pages = max_pages.clamp(1, 36);
    if let Some(ref interior) = preset.interior {
        validate_interior(interior, preset.page)?;
    }
    if cancelled() {
        return Ok(None);
    }
    let (bounded_input, trunc_in) = truncate_input_for_preview(input);
    let mut truncated = pre_truncated || trunc_in;
    let mut book = ir::build(&bounded_input, preset.front_matter, &mut |_, _| {});
    if cancelled() {
        return Ok(None);
    }
    if ir::load_images_bounded(
        &mut book,
        &crate::fs::StdFs,
        &bounded_input.root,
        MAX_PREVIEW_IMAGES,
        MAX_PREVIEW_IMAGE_PIXELS,
    ) {
        truncated = true;
    }
    if cancelled() {
        return Ok(None);
    }
    if cap_book_for_preview(&mut book) {
        truncated = true;
    }
    if cancelled() {
        return Ok(None);
    }

    let (doc, warnings) = match &preset.interior {
        Some(interior) => layout_studio(&book, preset, interior, fonts)?,
        None => super::layout(&book, preset, fonts)?,
    };
    if cancelled() {
        return Ok(None);
    }

    let total_pages = doc.pages().len() as u32;
    let export_pages = total_pages.min(clamped_pages).max(1);
    if total_pages > clamped_pages {
        truncated = true;
    }

    let range = Some(NonZeroUsize::new(1).expect("1 is nonzero"))
        ..=Some(NonZeroUsize::new(export_pages as usize).expect(">= 1 is nonzero"));
    let options = typst_pdf::PdfOptions {
        ident: Smart::Custom(format!("kalem-preview-{}", book.id)),
        creator: Smart::Custom(Some("Kalem".into())),
        timestamp: None,
        page_ranges: Some(PageRanges::new(vec![range])),
        tagged: false,
        ..Default::default()
    };
    let pdf = typst_pdf::pdf(&doc, &options)
        .map_err(|e| Error::Invalid(format!("PDF preview failed: {}", messages(&e))))?;
    if cancelled() {
        return Ok(None);
    }
    if pdf.len() > MAX_PREVIEW_PDF_BYTES {
        return Err(Error::Invalid(
            "PDF preview exceeded the 8 MB safety limit".into(),
        ));
    }
    Ok(Some((pdf, export_pages, total_pages, truncated, warnings)))
}

fn count_block_inlines(blk: &Block, used_notes: &mut HashSet<u32>) -> usize {
    match blk {
        Block::Para { c } | Block::Heading { c, .. } => count_inlines(c, used_notes),
        Block::Quote { c } => c.iter().map(|b| count_block_inlines(b, used_notes)).sum(),
        Block::List { items, .. } => items
            .iter()
            .flat_map(|i| i.iter())
            .map(|b| count_block_inlines(b, used_notes))
            .sum(),
        Block::CodeBlock { .. } | Block::SceneBreak | Block::Image { .. } => 1,
    }
}

fn count_inlines(inlines: &[Inline], used_notes: &mut HashSet<u32>) -> usize {
    let mut n = 0usize;
    for i in inlines {
        n += 1;
        match i {
            Inline::Note { n: id, .. } => {
                used_notes.insert(*id);
            }
            Inline::Emph { c }
            | Inline::Strong { c }
            | Inline::Strike { c }
            | Inline::Link { c, .. }
            | Inline::Ins { c }
            | Inline::Del { c, .. }
            | Inline::Comment { c, .. } => n += count_inlines(c, used_notes),
            _ => {}
        }
    }
    n
}

fn prune_note_refs(blk: &mut Block, max_note: u32) {
    match blk {
        Block::Para { c } | Block::Heading { c, .. } => prune_inlines_notes(c, max_note),
        Block::Quote { c } => c.iter_mut().for_each(|b| prune_note_refs(b, max_note)),
        Block::List { items, .. } => items
            .iter_mut()
            .flat_map(|i| i.iter_mut())
            .for_each(|b| prune_note_refs(b, max_note)),
        _ => {}
    }
}

fn prune_inlines_notes(inlines: &mut Vec<Inline>, max_note: u32) {
    inlines.retain(|i| !matches!(i, Inline::Note { n, .. } if *n > max_note));
    for i in inlines {
        match i {
            Inline::Emph { c }
            | Inline::Strong { c }
            | Inline::Strike { c }
            | Inline::Link { c, .. }
            | Inline::Ins { c }
            | Inline::Del { c, .. }
            | Inline::Comment { c, .. } => prune_inlines_notes(c, max_note),
            _ => {}
        }
    }
}

fn apply_large_initials(divisions: &mut JsonValue) {
    let Some(arr) = divisions.as_array_mut() else {
        return;
    };
    for div in arr {
        if div.get("t").and_then(JsonValue::as_str) == Some("part") {
            if let Some(chapters) = div.get_mut("chapters").and_then(JsonValue::as_array_mut) {
                for ch in chapters {
                    apply_chapter_initial(ch);
                }
            }
        } else {
            apply_chapter_initial(div);
        }
    }
}

fn apply_chapter_initial(chapter: &mut JsonValue) {
    let Some(first_scene) = chapter
        .get_mut("scenes")
        .and_then(JsonValue::as_array_mut)
        .and_then(|s| s.first_mut())
    else {
        return;
    };
    let Some(first_block) = first_scene
        .get_mut("blocks")
        .and_then(JsonValue::as_array_mut)
        .and_then(|b| b.first_mut())
    else {
        return;
    };
    if first_block.get("t").and_then(JsonValue::as_str) != Some("para") {
        return;
    }
    let Some(inlines) = first_block.get_mut("c").and_then(JsonValue::as_array_mut) else {
        return;
    };
    let total_chars: usize = inlines.iter().map(json_inline_chars).sum();
    if total_chars < 180 {
        return;
    }
    let Some(first) = inlines.first() else {
        return;
    };
    if first.get("t").and_then(JsonValue::as_str) != Some("text") {
        return;
    }
    let Some(v) = first.get("v").and_then(JsonValue::as_str) else {
        return;
    };
    let Some(first_g) = v.graphemes(true).next() else {
        return;
    };
    if !is_safe_initial_grapheme(first_g) {
        return;
    }
    let rest = &v[first_g.len()..];
    let lead = json!({ "t": "large_initial", "v": first_g });
    if rest.is_empty() {
        inlines[0] = lead;
    } else {
        let rest_owned = rest.to_string();
        inlines[0] = json!({ "t": "text", "v": rest_owned });
        inlines.insert(0, lead);
    }
}

fn json_inline_chars(v: &JsonValue) -> usize {
    match v.get("t").and_then(JsonValue::as_str) {
        Some("text" | "code") => v
            .get("v")
            .and_then(JsonValue::as_str)
            .map_or(0, |s| s.chars().filter(|&c| c != '\u{00AD}').count()),
        _ => v
            .get("c")
            .and_then(JsonValue::as_array)
            .map_or(0, |arr| arr.iter().map(json_inline_chars).sum()),
    }
}

fn is_safe_initial_grapheme(g: &str) -> bool {
    let Some(c) = g.chars().next() else {
        return false;
    };
    if !c.is_alphabetic() || c.is_numeric() {
        return false;
    }
    let u = c as u32;
    matches!(
        u,
        0x0041..=0x005A
            | 0x0061..=0x007A
            | 0x00C0..=0x024F
            | 0x1E00..=0x1EFF
            | 0x0370..=0x052F
    )
}
