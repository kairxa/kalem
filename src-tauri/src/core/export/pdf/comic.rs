use std::collections::BTreeSet;
use std::io::{BufReader, Read};
use std::path::Path;

use image::{ImageDecoder, ImageFormat};
use serde_json::{Value as JsonValue, json};
use typst::foundations::Bytes;
use typst_kit::fonts::FontStore;

use super::{DEFAULT_FONT, compile_template, page_mm, typst_lang};
use crate::core::Result;
use crate::core::assets::resolve;
use crate::core::model::{
    ComicFormat, ComicPdfMode, ComicPdfOptions, CompileWarning, PageSide, PageSize,
};
use crate::core::storyboard::{
    self, BlockKind, GhostKind, PageBlock, RevealStatus, ScriptLineKind, SpreadRowKind, SpreadSlot,
    StoryboardDoc,
    roughs::is_valid_rough_rel_path,
    safe_io::{OpenRegularOutcome, open_regular_no_follow},
};

pub const COMIC_TEMPLATE: &str = include_str!("comic.typ");
const MAX_ROUGH_DIM: u32 = 4096;

const CJK_FALLBACK_FONTS: [&str; 15] = [
    "Noto Serif CJK JP",
    "Noto Sans CJK JP",
    "Noto Serif CJK SC",
    "Noto Sans CJK SC",
    "Noto Serif CJK KR",
    "Noto Sans CJK KR",
    "Yu Mincho",
    "Yu Gothic",
    "Hiragino Mincho ProN",
    "Hiragino Sans",
    "PingFang SC",
    "Meiryo",
    "MS Mincho",
    "SimSun",
    "Malgun Gothic",
];

pub struct ComicPdfInput<'a> {
    pub doc_id: &'a str,
    pub doc_path: &'a str,
    pub title: &'a str,
    pub lang: &'a str,
    pub project_root: &'a Path,
    pub roughs_dir_safe: bool,
    pub format: ComicFormat,
    pub first_page_side: PageSide,
    pub first_folio: u32,
    pub body: &'a str,
    pub codex_names: &'a [String],
    pub options: &'a ComicPdfOptions,
}

struct PdfLabels {
    panel: &'static str,
    page_prefix: &'static str,
    spread_prefix: &'static str,
    side_left: &'static str,
    side_right: &'static str,
    turn: &'static str,
    reveal_ok: &'static str,
    reveal_warn: &'static str,
    blank_page: &'static str,
    prev_chapter: &'static str,
    straddle_end: &'static str,
    draw_letter: &'static str,
    straddle_warn: &'static str,
    format_manga: &'static str,
    format_comic: &'static str,
    format_webtoon: &'static str,
    pages_unit: &'static str,
}

fn labels_for(lang: &str) -> PdfLabels {
    if lang == "id" {
        PdfLabels {
            panel: "Panel",
            page_prefix: "hlm.",
            spread_prefix: "hlm.",
            side_left: "Ki",
            side_right: "Ka",
            turn: "BALIK",
            reveal_ok: "[kejutan OK]",
            reveal_warn: "[kejutan PERINGATAN]",
            blank_page: "Halaman kosong",
            prev_chapter: "Bab sebelumnya",
            straddle_end: "Akhir bentangan",
            draw_letter: "[ ] Gambar   [ ] Teks",
            straddle_warn: "Bentangan melintasi lipatan halaman (dimulai di sisi akhir).",
            format_manga: "Manga (Ka->Ki)",
            format_comic: "Komik (Ki->Ka)",
            format_webtoon: "Webtoon",
            pages_unit: "halaman",
        }
    } else {
        PdfLabels {
            panel: "Panel",
            page_prefix: "p.",
            spread_prefix: "pp.",
            side_left: "L",
            side_right: "R",
            turn: "TURN",
            reveal_ok: "[reveal OK]",
            reveal_warn: "[reveal WARN]",
            blank_page: "Blank page",
            prev_chapter: "Previous chapter",
            straddle_end: "Spread end",
            draw_letter: "[ ] Draw   [ ] Letter",
            straddle_warn: "Spread straddles a page turn (starts on trailing side).",
            format_manga: "Manga (R->L)",
            format_comic: "Comic (L->R)",
            format_webtoon: "Webtoon",
            pages_unit: "pages",
        }
    }
}

fn font_stack(fonts: &FontStore) -> Vec<String> {
    let mut stack = vec![DEFAULT_FONT.to_string()];
    for fam in CJK_FALLBACK_FONTS {
        if fonts.book().contains_family(&fam.to_lowercase()) {
            stack.push(fam.to_string());
        }
    }
    stack
}

fn script_of(ch: char) -> Option<&'static str> {
    let cp = ch as u32;
    match cp {
        0x3000..=0x30FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFF00..=0xFFEF
        | 0x20000..=0x323AF => Some("CJK"),
        0xAC00..=0xD7AF | 0x1100..=0x11FF => Some("Hangul"),
        0x0600..=0x06FF | 0x0750..=0x077F => Some("Arabic"),
        0x0590..=0x05FF => Some("Hebrew"),
        0x0400..=0x04FF => Some("Cyrillic"),
        0x0370..=0x03FF => Some("Greek"),
        0x0E00..=0x0E7F => Some("Thai"),
        0x0900..=0x097F => Some("Devanagari"),
        _ => None,
    }
}

fn active_fonts_cover(fonts: &FontStore, stack: &[String], ch: char) -> bool {
    let cp = ch as u32;
    for fam in stack {
        let lower = fam.to_lowercase();
        if let Some(idx) = fonts.book().select(&lower, Default::default())
            && let Some(font) = fonts.font(idx)
            && font.info().coverage.contains(cp)
        {
            return true;
        }
    }
    let s = ch.to_string();
    if let Some(idx) = fonts.book().select_fallback(None, Default::default(), &s)
        && let Some(font) = fonts.font(idx)
        && font.info().coverage.contains(cp)
    {
        return true;
    }
    false
}

fn collect_rendered_strings<'a>(v: &'a JsonValue, out: &mut Vec<&'a str>) {
    match v {
        JsonValue::String(s) => out.push(s.as_str()),
        JsonValue::Array(a) => {
            for item in a {
                collect_rendered_strings(item, out);
            }
        }
        JsonValue::Object(m) => {
            for (k, item) in m {
                if k != "rough_file" && k != "underlay_file" && k != "kind" {
                    collect_rendered_strings(item, out);
                }
            }
        }
        _ => {}
    }
}

fn detect_missing_scripts(fonts: &FontStore, stack: &[String], texts: &[&str]) -> Vec<String> {
    let mut missing = BTreeSet::new();
    for text in texts {
        for ch in text.chars() {
            if let Some(script) = script_of(ch)
                && !missing.contains(script)
                && !active_fonts_cover(fonts, stack, ch)
            {
                missing.insert(script);
            }
        }
    }
    missing.into_iter().map(String::from).collect()
}

fn load_valid_rough_rel(
    project_root: &Path,
    roughs_dir_safe: bool,
    resolved: &str,
) -> Option<Vec<u8>> {
    if !roughs_dir_safe || !is_valid_rough_rel_path(resolved) {
        return None;
    }
    let abs = project_root.join(resolved);
    let OpenRegularOutcome::File { mut file, .. } =
        open_regular_no_follow(&abs, crate::core::assets::MAX_INPUT).ok()?
    else {
        return None;
    };
    let mut buf = Vec::new();
    if file.read_to_end(&mut buf).is_err() || buf.is_empty() {
        return None;
    }
    let reader = image::ImageReader::new(BufReader::new(std::io::Cursor::new(&buf)))
        .with_guessed_format()
        .ok()?;
    if reader.format() != Some(ImageFormat::Jpeg) {
        return None;
    }
    let mut decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w > MAX_ROUGH_DIM || h > MAX_ROUGH_DIM {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(64 * 1024 * 1024);
    decoder.set_limits(limits).ok()?;
    let _ = image::DynamicImage::from_decoder(decoder).ok()?;
    Some(buf)
}

fn load_valid_rough(
    project_root: &Path,
    roughs_dir_safe: bool,
    doc_path: &str,
    raw_path: &str,
) -> Option<Vec<u8>> {
    let resolved = resolve(doc_path, raw_path)?;
    load_valid_rough_rel(project_root, roughs_dir_safe, &resolved)
}

fn load_valid_sketch(
    project_root: &Path,
    roughs_dir_safe: bool,
    resolved: &str,
) -> Option<storyboard::sketch::SketchDoc> {
    if !roughs_dir_safe {
        return None;
    }
    let stem = storyboard::roughs::sketch_id_from_rel_path(resolved)?;
    let abs = project_root.join(resolved);
    let OpenRegularOutcome::File { mut file, .. } =
        open_regular_no_follow(&abs, storyboard::sketch::MAX_SKETCH_BYTES as u64).ok()?
    else {
        return None;
    };
    let buf = file.read_all_bounded().ok()?;
    storyboard::sketch::parse_sketch(&buf, Some(stem)).ok()
}

fn line_json(ln: &storyboard::ScriptLine) -> JsonValue {
    let kind = match ln.kind {
        ScriptLineKind::Dialogue => "dialogue",
        ScriptLineKind::Caption => "caption",
        ScriptLineKind::Sfx => "sfx",
        ScriptLineKind::Beat => "beat",
        ScriptLineKind::Blank => "blank",
        ScriptLineKind::Masked => "masked",
    };
    let clean = storyboard::strip_lettering_markup(&ln.text);
    let (prefix, text) = match ln.kind {
        ScriptLineKind::Dialogue => {
            let speaker = ln.speaker.as_deref().unwrap_or("");
            let sep = if ln.delimiter.as_deref() == Some("：") {
                "："
            } else {
                ": "
            };
            let pfx = if speaker.is_empty() {
                None
            } else {
                match &ln.modifier {
                    Some(m) => Some(format!("{speaker} ({m}){sep}")),
                    None => Some(format!("{speaker}{sep}")),
                }
            };
            (pfx, clean)
        }
        ScriptLineKind::Caption => (Some("CAPTION: ".to_string()), clean),
        ScriptLineKind::Sfx => (Some("SFX: ".to_string()), clean),
        ScriptLineKind::Beat => {
            let mut rendered = String::new();
            for cue in &ln.cues {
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
            (None, rendered)
        }
        ScriptLineKind::Blank | ScriptLineKind::Masked => (None, clean),
    };
    json!({
        "kind": kind,
        "prefix": prefix,
        "text": text,
    })
}

fn panels_json(block: &PageBlock, labels: &PdfLabels) -> Vec<JsonValue> {
    block
        .panels
        .iter()
        .map(|p| {
            let lines: Vec<JsonValue> = p
                .lines
                .iter()
                .filter(|ln| ln.kind != ScriptLineKind::Blank && ln.kind != ScriptLineKind::Masked)
                .map(line_json)
                .collect();
            let summary = p
                .lines
                .iter()
                .find(|ln| ln.kind != ScriptLineKind::Blank && ln.kind != ScriptLineKind::Masked)
                .map(|ln| storyboard::strip_lettering_markup(&ln.text))
                .unwrap_or_default();
            json!({
                "heading": match &p.label {
                    Some(lbl) if !lbl.trim().is_empty() => format!("{} {} — {}", labels.panel, p.index + 1, lbl.trim()),
                    _ => format!("{} {}", labels.panel, p.index + 1),
                },
                "summary": summary,
                "lines": lines,
            })
        })
        .collect()
}

fn folio_heading(
    folio_start: u32,
    folio_end: u32,
    label: Option<&str>,
    labels: &PdfLabels,
) -> String {
    let base = if folio_start == folio_end {
        format!("{} {folio_start}", labels.page_prefix)
    } else {
        format!("{} {folio_start}–{folio_end}", labels.spread_prefix)
    };
    match label.map(str::trim).filter(|s| !s.is_empty()) {
        Some(lbl) => format!("{base} — {lbl}"),
        None => base,
    }
}

fn badge_for(
    side: PageSide,
    reveal: Option<RevealStatus>,
    turn_after: bool,
    labels: &PdfLabels,
) -> String {
    let mut parts = Vec::new();
    parts.push(match side {
        PageSide::Left => labels.side_left,
        PageSide::Right => labels.side_right,
    });
    if let Some(r) = reveal {
        parts.push(match r {
            RevealStatus::Pass => labels.reveal_ok,
            RevealStatus::Warn => labels.reveal_warn,
        });
    }
    if turn_after {
        parts.push(labels.turn);
    }
    parts.join(" · ")
}

pub(crate) fn build_rows_json(
    input: &ComicPdfInput<'_>,
    parsed: &StoryboardDoc,
    laid: &storyboard::SpreadLayout,
    images: &mut Vec<(String, Bytes)>,
    skipped: &mut u32,
) -> Vec<JsonValue> {
    let lang = typst_lang(input.lang);
    let labels = labels_for(&lang);
    let want_pairs = input.options.spread_pairs && !laid.script_only;
    let mut rows_out = Vec::new();
    for row in &laid.rows {
        let ordered: Vec<&SpreadSlot> = if row.kind == SpreadRowKind::Pair && row.slots.len() == 2 {
            if laid.lead_side == PageSide::Right {
                vec![&row.slots[1], &row.slots[0]]
            } else {
                vec![&row.slots[0], &row.slots[1]]
            }
        } else {
            row.slots.iter().collect()
        };

        let warning = if row.kind == SpreadRowKind::Diag {
            Some(labels.straddle_warn)
        } else {
            None
        };

        let mut slots_json = Vec::new();
        for slot in ordered {
            match slot {
                SpreadSlot::Ghost { ghost, .. } => {
                    if want_pairs {
                        let label = match ghost {
                            GhostKind::OpeningBlank => labels.prev_chapter,
                            GhostKind::StraddleEnd => labels.straddle_end,
                        };
                        slots_json.push(json!({ "kind": "ghost", "label": label }));
                    }
                }
                SpreadSlot::Block {
                    block_index,
                    folio_start,
                    folio_end,
                    side,
                    reveal,
                    ..
                } => {
                    let Some(blk) = parsed.blocks.get(*block_index) else {
                        continue;
                    };
                    let mut vb_w: Option<i32> = None;
                    let mut vb_h: Option<i32> = None;
                    let mut underlay_file: Option<String> = None;
                    let mut underlay_opacity: u8 = 0;
                    let rough_file = if let Some(rough) = &blk.rough {
                        let resolved = resolve(input.doc_path, &rough.path);
                        if let Some(ref rel) = resolved
                            && storyboard::roughs::is_valid_sketch_rel_path(rel)
                        {
                            if let Some(sketch) =
                                load_valid_sketch(input.project_root, input.roughs_dir_safe, rel)
                            {
                                let svg =
                                    storyboard::sketch_render::render_sketch_svg(&sketch, false);
                                let vpath = format!("/roughs/rough-{}.svg", images.len());
                                images.push((vpath.clone(), Bytes::new(svg.into_bytes())));
                                vb_w = Some(sketch.vb[0]);
                                vb_h = Some(sketch.vb[1]);
                                underlay_opacity = sketch.underlay_opacity;
                                if input.options.include_sketch_underlay
                                    && sketch.underlay_visible
                                    && sketch.underlay_opacity > 0
                                    && let Some(ref leaf) = sketch.underlay
                                {
                                    let u_rel = format!("_assets/roughs/{leaf}");
                                    if let Some(u_bytes) = load_valid_rough_rel(
                                        input.project_root,
                                        input.roughs_dir_safe,
                                        &u_rel,
                                    ) {
                                        let u_vpath =
                                            format!("/roughs/underlay-{}.jpg", images.len());
                                        images.push((u_vpath.clone(), Bytes::new(u_bytes)));
                                        underlay_file = Some(u_vpath);
                                    }
                                }
                                Some(vpath)
                            } else {
                                *skipped += 1;
                                None
                            }
                        } else if let Some(bytes) = load_valid_rough(
                            input.project_root,
                            input.roughs_dir_safe,
                            input.doc_path,
                            &rough.path,
                        ) {
                            let vpath = format!("/roughs/rough-{}.jpg", images.len());
                            images.push((vpath.clone(), Bytes::new(bytes)));
                            Some(vpath)
                        } else {
                            *skipped += 1;
                            None
                        }
                    } else {
                        None
                    };
                    let card = json!({
                        "kind": "block",
                        "heading": folio_heading(*folio_start, *folio_end, blk.label.as_deref(), &labels),
                        "badge": badge_for(*side, *reveal, row.turn_after, &labels),
                        "is_blank": blk.kind == BlockKind::Blank,
                        "rough_file": rough_file,
                        "vb_w": vb_w,
                        "vb_h": vb_h,
                        "underlay_file": underlay_file,
                        "underlay_opacity": underlay_opacity,
                        "panels": panels_json(blk, &labels),
                    });
                    if want_pairs {
                        slots_json.push(card);
                    } else {
                        rows_out.push(json!({ "warning": warning, "slots": [card] }));
                    }
                }
            }
        }
        if want_pairs && !slots_json.is_empty() {
            rows_out.push(json!({ "warning": warning, "slots": slots_json }));
        }
    }
    rows_out
}

fn build_script_blocks_json(
    parsed: &StoryboardDoc,
    laid: &storyboard::SpreadLayout,
    labels: &PdfLabels,
) -> Vec<JsonValue> {
    let mut out = Vec::new();
    for row in &laid.rows {
        for slot in &row.slots {
            if let SpreadSlot::Block {
                block_index,
                folio_start,
                folio_end,
                side,
                reveal,
                ..
            } = slot
                && let Some(blk) = parsed.blocks.get(*block_index)
            {
                out.push(json!({
                    "heading": folio_heading(*folio_start, *folio_end, blk.label.as_deref(), labels),
                    "badge": badge_for(*side, *reveal, row.turn_after, labels),
                    "is_blank": blk.kind == BlockKind::Blank,
                    "panels": panels_json(blk, labels),
                }));
            }
        }
    }
    out
}

fn pdf_dimensions(page: PageSize, mode: ComicPdfMode, spread_pairs: bool) -> (f64, f64) {
    let (w, h) = page_mm(page);
    if mode == ComicPdfMode::RoughStoryboard && spread_pairs {
        (h, w)
    } else {
        (w, h)
    }
}

pub fn render_comic_pdf(
    input: &ComicPdfInput<'_>,
    fonts: &FontStore,
) -> Result<(Vec<u8>, u32, Vec<CompileWarning>)> {
    let parsed = storyboard::parse(input.body, input.codex_names);
    let laid = storyboard::layout(
        &parsed,
        input.format,
        input.first_page_side,
        input.first_folio,
        None,
    );
    let lang = typst_lang(input.lang);
    let labels = labels_for(&lang);
    let stack = font_stack(fonts);

    let mut images: Vec<(String, Bytes)> = Vec::new();
    let mut images_skipped: u32 = 0;

    let (script_blocks, rows) = match input.options.mode {
        ComicPdfMode::ArtistScript => (
            build_script_blocks_json(&parsed, &laid, &labels),
            Vec::new(),
        ),
        ComicPdfMode::RoughStoryboard => (
            Vec::new(),
            build_rows_json(input, &parsed, &laid, &mut images, &mut images_skipped),
        ),
    };

    let (width, height) = pdf_dimensions(
        input.options.page,
        input.options.mode,
        input.options.spread_pairs,
    );
    let mode_str = match input.options.mode {
        ComicPdfMode::ArtistScript => "artist_script",
        ComicPdfMode::RoughStoryboard => "rough_storyboard",
    };
    let format_str = match input.format {
        ComicFormat::Manga => labels.format_manga,
        ComicFormat::Comic => labels.format_comic,
        ComicFormat::Webtoon => labels.format_webtoon,
    };
    let data = json!({
        "title": input.title,
        "meta_line": format!("{format_str} · {} {}", laid.page_count, labels.pages_unit),
        "labels": {
            "blank_page": labels.blank_page,
            "draw_letter": labels.draw_letter,
        },
        "cfg": {
            "mode": mode_str,
            "width": width,
            "height": height,
            "fonts": stack,
            "lang": lang,
        },
        "script_blocks": script_blocks,
        "rows": rows,
    });

    let mut warnings = Vec::new();
    let mut rendered_texts = Vec::new();
    collect_rendered_strings(&data["title"], &mut rendered_texts);
    collect_rendered_strings(&data["script_blocks"], &mut rendered_texts);
    collect_rendered_strings(&data["rows"], &mut rendered_texts);
    for script in detect_missing_scripts(fonts, &stack, &rendered_texts) {
        warnings.push(CompileWarning::GlyphsMissing { script });
    }
    if images_skipped > 0 {
        warnings.push(CompileWarning::ImagesSkipped {
            count: images_skipped,
        });
    }

    let (pdf, pages) = compile_template(
        COMIC_TEMPLATE,
        &data,
        fonts,
        &images,
        &format!("kalem-comic-{}", input.doc_id),
    )?;
    Ok((pdf, pages, warnings))
}
