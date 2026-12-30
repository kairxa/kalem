use std::sync::OnceLock;

use serde_json::{Value as JsonValue, json};
use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration, Smart};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::fonts::FontStore;
use typst_layout::PagedDocument;

use super::DEFAULT_FONT;
use super::hyphen_id;
use super::ir::Book;
use crate::model::{CompileParagraphs, CompilePreset, CompileWarning, PageSize};
use crate::{Error, Result};

pub mod comic;
mod fonts;
pub mod studio;

pub use studio::{
    MAX_PREVIEW_BODY_BYTES, MAX_PREVIEW_SCENES, preset_defaults, render_preview_pdf,
    render_preview_pdf_cancellable, validate_interior,
};

pub const TEMPLATE: &str = include_str!("template.typ");

const BUNDLED: [&[u8]; 4] = [
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src-tauri/resources/fonts/LibertinusSerif-Regular.otf"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src-tauri/resources/fonts/LibertinusSerif-Italic.otf"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src-tauri/resources/fonts/LibertinusSerif-Bold.otf"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src-tauri/resources/fonts/LibertinusSerif-BoldItalic.otf"
    )),
];

const MONO: [&str; 6] = [
    "Cascadia Mono",
    "Consolas",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Courier New",
    DEFAULT_FONT,
];

fn bundled_store() -> FontStore {
    let mut store = FontStore::new();
    for data in BUNDLED {
        for font in Font::iter(Bytes::new(data)) {
            let info = font.info().clone();
            store.push((font, info));
        }
    }
    store
}

pub fn bundled_fonts() -> &'static FontStore {
    static STORE: OnceLock<FontStore> = OnceLock::new();
    STORE.get_or_init(bundled_store)
}

pub fn system_fonts() -> &'static FontStore {
    static STORE: OnceLock<FontStore> = OnceLock::new();
    STORE.get_or_init(|| {
        let mut store = bundled_store();
        store.extend(typst_kit::fonts::system());
        store
    })
}

pub fn layout(
    book: &Book,
    preset: &CompilePreset,
    fonts: &FontStore,
) -> Result<(PagedDocument, Vec<CompileWarning>)> {
    let mut warnings = Vec::new();
    let mut font = preset.font.trim().to_string();
    if !fonts.book().contains_family(&font.to_lowercase()) {
        warnings.push(CompileWarning::FontMissing { font: font.clone() });
        font = DEFAULT_FONT.to_string();
    }
    let data = book_json(book, preset, &font, fonts);
    let stack = fonts::prose_font_stack(&font, &book.lang, fonts);
    let mut rendered_texts = Vec::new();
    fonts::collect_rendered_strings(&data["title"], &mut rendered_texts);
    fonts::collect_rendered_strings(&data["divisions"], &mut rendered_texts);
    fonts::collect_rendered_strings(&data["notes"], &mut rendered_texts);
    for script in fonts::detect_missing_scripts(fonts, &stack, &rendered_texts) {
        warnings.push(CompileWarning::GlyphsMissing { script });
    }
    Ok((layout_data(&data, fonts, book)?, warnings))
}

pub fn layout_data(data: &JsonValue, fonts: &FontStore, book: &Book) -> Result<PagedDocument> {
    let images: Vec<(String, Bytes)> = book
        .assets
        .values()
        .map(|d| (image_path(&d.file), Bytes::new(d.bytes.clone())))
        .collect();
    let world = BookWorld::new(fonts, data.to_string(), &images);
    typst::compile::<PagedDocument>(&world)
        .output
        .map_err(|e| Error::Invalid(format!("PDF layout failed: {}", messages(&e))))
}

pub fn render(
    book: &Book,
    preset: &CompilePreset,
    fonts: &FontStore,
) -> Result<(Vec<u8>, u32, Vec<CompileWarning>)> {
    if let Some(ref interior) = preset.interior {
        return studio::render_studio(book, preset, interior, fonts);
    }
    let (doc, warnings) = layout(book, preset, fonts)?;
    let (pdf, pages) = export_paged_pdf(&doc, &format!("kalem-{}", book.id))?;
    Ok((pdf, pages, warnings))
}

pub(crate) fn compile_template(
    template: &'static str,
    data: &JsonValue,
    fonts: &FontStore,
    images: &[(String, Bytes)],
    ident: &str,
) -> Result<(Vec<u8>, u32)> {
    let world = BookWorld::new_with_template(fonts, template, data.to_string(), images);
    let doc = typst::compile::<PagedDocument>(&world)
        .output
        .map_err(|e| Error::Invalid(format!("PDF layout failed: {}", messages(&e))))?;
    export_paged_pdf(&doc, ident)
}

fn export_paged_pdf(doc: &PagedDocument, ident: &str) -> Result<(Vec<u8>, u32)> {
    let options = typst_pdf::PdfOptions {
        ident: Smart::Custom(ident.to_string()),
        creator: Smart::Custom(Some("Kalem".into())),
        timestamp: None,
        ..Default::default()
    };
    let pdf = typst_pdf::pdf(doc, &options)
        .map_err(|e| Error::Invalid(format!("PDF not written: {}", messages(&e))))?;
    Ok((pdf, doc.pages().len() as u32))
}

fn messages(errors: &[SourceDiagnostic]) -> String {
    errors
        .iter()
        .map(|e| e.message.to_string())
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn page_mm(page: PageSize) -> (f64, f64) {
    match page {
        PageSize::A5 => (148.0, 210.0),
        PageSize::A4 => (210.0, 297.0),
        PageSize::Letter => (215.9, 279.4),
        PageSize::Trade => (152.4, 228.6),
        PageSize::Kdp5x8 => (127.0, 203.2),
        PageSize::Kdp525x8 => (133.35, 203.2),
        PageSize::Kdp55x85 => (139.7, 215.9),
        PageSize::Id13x19 => (130.0, 190.0),
        PageSize::Id14x20 => (140.0, 200.0),
    }
}

pub fn text_pt(page: PageSize) -> (f64, f64) {
    let (w, h) = page_mm(page);
    let (top, bottom, x) = margins_mm(page);
    let pt = |mm: f64| mm * 72.0 / 25.4;
    (pt(w - 2.0 * x), pt(h - top - bottom))
}

fn image_path(file: &str) -> String {
    format!("/assets/{file}")
}

fn margins_mm(page: PageSize) -> (f64, f64, f64) {
    match page {
        PageSize::A5 => (18.0, 20.0, 16.0),
        PageSize::A4 => (25.0, 27.0, 25.0),
        PageSize::Letter => (25.4, 27.0, 25.4),
        PageSize::Trade => (19.0, 21.0, 17.0),
        PageSize::Kdp5x8 | PageSize::Kdp525x8 | PageSize::Id13x19 => (17.0, 19.0, 15.0),
        PageSize::Kdp55x85 | PageSize::Id14x20 => (18.0, 20.0, 16.0),
    }
}

fn typst_lang(lang: &str) -> String {
    let base = lang
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if (2..=3).contains(&base.len()) && base.bytes().all(|b| b.is_ascii_lowercase()) {
        base
    } else {
        "en".into()
    }
}

pub fn book_json(book: &Book, preset: &CompilePreset, font: &str, fonts: &FontStore) -> JsonValue {
    let lang = typst_lang(&book.lang);
    let mut v = serde_json::to_value(book).expect("the IR serialises");
    let hyphenate = lang == "id";
    let mut seen = std::collections::HashSet::new();
    let text = text_pt(preset.page);
    images(&mut v["divisions"], book, text);
    prepare(&mut v["divisions"], hyphenate, &mut seen);
    let mut notes = serde_json::Map::new();
    for n in book.notes.iter() {
        let mut blocks = serde_json::to_value(&n.blocks).expect("the IR serialises");
        images(&mut blocks, book, text);
        prepare(&mut blocks, hyphenate, &mut seen);
        notes.insert(n.n.to_string(), blocks);
    }
    v["notes"] = JsonValue::Object(notes);
    let (width, height) = page_mm(preset.page);
    let (top, bottom, x) = margins_mm(preset.page);
    let mono: Vec<&str> = MONO
        .iter()
        .copied()
        .filter(|f| fonts.book().contains_family(&f.to_lowercase()))
        .collect();
    let font_stack = fonts::prose_font_stack(font, &book.lang, fonts);
    v["cfg"] = json!({
        "width": width, "height": height, "top": top, "bottom": bottom, "x": x,
        "font": font,
        "fonts": font_stack,
        "mono": mono,
        "size": if matches!(preset.page, PageSize::A4 | PageSize::Letter) { 11.5 } else { 10.5 },
        "lang": lang,
        "book": preset.paragraphs == CompileParagraphs::Book,
        "running_heads": preset.running_heads,
        "page_numbers": preset.page_numbers,
        "chapter_level": book.chapter_level,
        "scene_break": "\u{2042}",
    });
    v
}

fn images(v: &mut JsonValue, book: &Book, (text_w, text_h): (f64, f64)) {
    match v {
        JsonValue::Array(a) => {
            a.retain(|x| {
                x.get("t").and_then(JsonValue::as_str) != Some("image")
                    || x.get("asset")
                        .and_then(JsonValue::as_str)
                        .is_some_and(|p| book.assets.contains_key(p))
            });
            a.iter_mut().for_each(|x| images(x, book, (text_w, text_h)));
        }
        JsonValue::Object(o) => {
            if o.get("t").and_then(JsonValue::as_str) == Some("image") {
                let asset = o.get("asset").and_then(JsonValue::as_str).unwrap_or("");
                if let Some(d) = book.assets.get(asset) {
                    let (w, _) = super::ir::fit_pt(d.width, d.height, text_w, text_h);
                    o.insert("file".into(), image_path(&d.file).into());
                    o.insert("width_pt".into(), ((w * 100.0).round() / 100.0).into());
                }
                return;
            }
            for (_, x) in o.iter_mut() {
                images(x, book, (text_w, text_h));
            }
        }
        _ => {}
    }
}

fn prepare(v: &mut JsonValue, hyphenate: bool, seen: &mut std::collections::HashSet<u64>) {
    match v {
        JsonValue::Array(a) => a.iter_mut().for_each(|x| prepare(x, hyphenate, seen)),
        JsonValue::Object(o) => {
            match o.get("t").and_then(JsonValue::as_str) {
                Some("text") if hyphenate => {
                    if let Some(JsonValue::String(s)) = o.get_mut("v") {
                        *s = hyphen_id::soft_hyphenate(s);
                    }
                    return;
                }
                Some("link") => {
                    if let Some(c) = o.get_mut("c") {
                        prepare(c, false, seen);
                    }
                    return;
                }
                Some("note") => {
                    let n = o.get("n").and_then(JsonValue::as_u64).unwrap_or(0);
                    o.insert("first".into(), seen.insert(n).into());
                    return;
                }
                Some("comment") => {
                    o.remove("text");
                }
                _ => {}
            }
            for (_, x) in o.iter_mut() {
                prepare(x, hyphenate, seen);
            }
        }
        _ => {}
    }
}

struct BookWorld<'a> {
    library: LazyHash<Library>,
    fonts: &'a FontStore,
    main: Source,
    data_id: FileId,
    data: Bytes,
    images: Vec<(FileId, Bytes)>,
}

impl<'a> BookWorld<'a> {
    fn new(fonts: &'a FontStore, data: String, images: &[(String, Bytes)]) -> Self {
        Self::new_with_template(fonts, TEMPLATE, data, images)
    }

    fn new_with_template(
        fonts: &'a FontStore,
        template: &'static str,
        data: String,
        images: &[(String, Bytes)],
    ) -> Self {
        let path = |p: &str| {
            RootedPath::new(
                VirtualRoot::Project,
                VirtualPath::new(p).expect("a valid path"),
            )
            .intern()
        };
        BookWorld {
            library: LazyHash::new(Library::default()),
            fonts,
            main: Source::new(path("/main.typ"), template.to_string()),
            data_id: path("/book.json"),
            data: Bytes::from_string(data),
            images: images.iter().map(|(p, b)| (path(p), b.clone())).collect(),
        }
    }
}

impl World for BookWorld<'_> {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }
    fn main(&self) -> FileId {
        self.main.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.data_id {
            return Ok(self.data.clone());
        }
        match self.images.iter().find(|(i, _)| *i == id) {
            Some((_, b)) => Ok(b.clone()),
            None => Err(FileError::AccessDenied),
        }
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }
    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        Datetime::from_ymd(2026, 1, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_codes() {
        assert_eq!(typst_lang("id"), "id");
        assert_eq!(typst_lang("en-GB"), "en");
        assert_eq!(typst_lang("x"), "en");
    }

    #[test]
    fn the_bundled_faces_cover_the_marks_the_template_prints() {
        let fonts = bundled_fonts();
        assert!(fonts.book().contains_family("libertinus serif"));
        let regular = fonts.font(0).unwrap();
        for c in ['\u{2042}', '\u{ad}', '\u{2014}'] {
            assert!(regular.info().coverage.contains(c as u32), "{c:?}");
        }
    }
}
