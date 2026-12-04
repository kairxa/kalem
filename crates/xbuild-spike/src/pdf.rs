//! M5a: the Typst half of the spike. A minimal `World` (one in-memory source, Typst's
//! embedded fonts, optionally the system fonts; no files, no packages, no network) that
//! compiles Typst markup to PDF bytes. Kalem's real World lives in
//! `src-tauri/src/core/export/pdf/`; this only proves the crates cross-build and work.

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::fonts::FontStore;

struct SpikeWorld {
    library: LazyHash<Library>,
    fonts: FontStore,
    main: Source,
}

impl SpikeWorld {
    fn new(markup: &str, system_fonts: bool) -> Self {
        let mut fonts = FontStore::new();
        fonts.extend(typst_kit::fonts::embedded());
        if system_fonts {
            fonts.extend(typst_kit::fonts::system());
        }
        let id = RootedPath::new(
            VirtualRoot::Project,
            VirtualPath::new("/main.typ").expect("valid path"),
        )
        .intern();
        Self {
            library: LazyHash::new(Library::default()),
            fonts,
            main: Source::new(id, markup.to_owned()),
        }
    }
}

impl World for SpikeWorld {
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
        if id == self.main.id() {
            Ok(Bytes::from_string(self.main.clone()))
        } else {
            Err(FileError::AccessDenied)
        }
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }
    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        Datetime::from_ymd(2026, 10, 22)
    }
}

/// Compiles Typst markup to PDF bytes. Errors come back as their messages.
pub fn compile_pdf(markup: &str, system_fonts: bool) -> Result<(Vec<u8>, usize), String> {
    let world = SpikeWorld::new(markup, system_fonts);
    let doc: typst_layout::PagedDocument = typst::compile(&world).output.map_err(|errs| {
        errs.iter()
            .map(|e| e.message.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let pages = doc.pages().len();
    let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).map_err(|errs| {
        errs.iter()
            .map(|e| e.message.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    Ok((pdf, pages))
}

/// A narrow justified column of English and Indonesian prose (the Indonesian with soft
/// hyphens, U+00AD: Typst has no Indonesian patterns), A5 with a page number.
pub const SAMPLE: &str = "#set page(paper: \"a5\", numbering: \"1\")\n\
#set text(font: \"Libertinus Serif\", size: 11pt, lang: \"en\", hyphenate: true)\n\
#set par(justify: true, first-line-indent: 1.2em)\n\
#block(width: 4.2cm)[Notwithstanding the extraordinarily uncomfortable circumstances, \
the photographer photographed the incomprehensibility of the international \
correspondence, characteristically and unquestionably.]\n\n\
#block(width: 4.2cm)[#text(lang: \"id\")[Per\u{ad}ta\u{ad}nya\u{ad}an itu mem\u{ad}per\u{ad}ta\u{ad}nya\u{ad}kan \
ke\u{ad}ber\u{ad}lang\u{ad}sung\u{ad}an pe\u{ad}nye\u{ad}leng\u{ad}ga\u{ad}ra\u{ad}an \
per\u{ad}tun\u{ad}juk\u{ad}an ma\u{ad}sya\u{ad}ra\u{ad}kat.]]\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_a_pdf_with_embedded_fonts() {
        let (pdf, pages) = compile_pdf(SAMPLE, false).expect("compiles");
        assert!(pdf.starts_with(b"%PDF-"), "a PDF");
        assert_eq!(pages, 1);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("LibertinusSerif"), "Libertinus is embedded");
        assert!(text.contains("/FontFile"), "a font program is embedded");
    }

    #[test]
    fn a_bad_document_is_an_error_not_a_panic() {
        assert!(compile_pdf("#let x = ", false).is_err());
    }
}
