pub mod config;
pub mod critic;
pub mod docx;
pub mod epub;
pub mod html;
pub mod hyphen_id;
pub mod ir;
pub mod md;
pub mod pdf;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::core::fs::{ProjectFs, io_err, tmp_path};
use crate::core::model::{
    CompileComments, CompileConfig, CompileFormat, CompileParagraphs, CompilePreset,
    CompileProgress, CompileResult, CompileScope, CompileStage, CompileSuggestions, CompileWarning,
    PageSize,
};
use crate::core::{Error, Result};

pub const DEFAULT_FONT: &str = "Libertinus Serif";
pub const DOCX_FONT: &str = "Times New Roman";

pub fn default_preset(format: CompileFormat) -> CompilePreset {
    let mut p = CompilePreset {
        format,
        scope: CompileScope::Manuscript,
        front_matter: true,
        paragraphs: CompileParagraphs::Book,
        page: PageSize::A5,
        font: DEFAULT_FONT.to_string(),
        running_heads: false,
        page_numbers: false,
        comments: CompileComments::Drop,
        suggestions: CompileSuggestions::Accept,
    };
    match format {
        CompileFormat::Md => p.paragraphs = CompileParagraphs::Spaced,
        CompileFormat::Html | CompileFormat::Epub => {}
        CompileFormat::Docx => {
            p.page = PageSize::A4;
            p.font = DOCX_FONT.to_string();
            p.running_heads = true;
            p.page_numbers = true;
        }
        CompileFormat::Pdf => {
            p.running_heads = true;
            p.page_numbers = true;
        }
    }
    p
}

pub fn default_config() -> CompileConfig {
    CompileConfig {
        author: None,
        last: None,
        presets: CompileFormat::ALL.into_iter().map(default_preset).collect(),
    }
}

pub struct Output {
    pub bytes: Vec<u8>,
    pub pages: Option<u32>,
    pub warnings: Vec<CompileWarning>,
    pub files: Vec<(String, Vec<u8>)>,
}

pub fn render(
    book: &ir::Book,
    preset: &CompilePreset,
    fonts: &typst_kit::fonts::FontStore,
    modified: &str,
    stem: &str,
) -> Result<Output> {
    let mut warnings = Vec::new();
    if book.images_skipped > 0 {
        warnings.push(CompileWarning::ImagesSkipped {
            count: book.images_skipped,
        });
    }
    let skipped = ir::comments_in_notes(book);
    if preset.format == CompileFormat::Docx && skipped > 0 {
        warnings.push(CompileWarning::CommentsSkipped { count: skipped });
    }
    let mut files = Vec::new();
    let (bytes, pages) = match preset.format {
        CompileFormat::Md => {
            let dir = md::images_dir(stem);
            files = md::image_files(book, &dir);
            (md::render(book, &dir), None)
        }
        CompileFormat::Html => (html::render(book, preset), None),
        CompileFormat::Docx => (docx::render(book, preset)?, None),
        CompileFormat::Epub => (epub::render(book, preset, modified)?, None),
        CompileFormat::Pdf => {
            let (bytes, pages, w) = pdf::render(book, preset, fonts)?;
            warnings.extend(w);
            (bytes, Some(pages))
        }
    };
    Ok(Output {
        bytes,
        pages,
        warnings,
        files,
    })
}

pub fn check_target(
    root: &Path,
    path: &Path,
    canonical: impl Fn(&Path) -> Option<PathBuf>,
) -> Result<()> {
    if !path.is_absolute() || path.file_name().is_none() {
        return Err(Error::Invalid(format!(
            "not an absolute file path: {}",
            path.display()
        )));
    }
    let folder = lexical(path.parent().unwrap_or(path));
    let folder = canonical(&folder).unwrap_or(folder);
    let root = lexical(root);
    let root = canonical(&root).unwrap_or(root);
    for inside in ["manuscript", "trash", "codex", "templates"] {
        if folder.starts_with(root.join(inside)) {
            return Err(Error::Invalid(format!(
                "a compiled file can't go inside the project's {inside}/ folder"
            )));
        }
    }
    Ok(())
}

pub(crate) fn lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(c);
                }
            }
            c => out.push(c),
        }
    }
    out
}

pub fn write_output(fs: &dyn ProjectFs, path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = tmp_path(path);
    let result = fs
        .write_synced(&tmp, bytes)
        .map_err(|e| io_err(&tmp, e))
        .and_then(|()| fs.rename(&tmp, path));
    if let Err(e) = result {
        let _ = fs.remove_file(&tmp);
        return Err(match e {
            Error::Busy(p) => io_err(
                &p,
                std::io::Error::other("the file is held by another program"),
            ),
            e => e,
        });
    }
    Ok(())
}

fn write_all(fs: &dyn ProjectFs, path: &Path, out: &Output) -> Result<()> {
    let base = path.parent().unwrap_or(Path::new(""));
    let mut written: Vec<PathBuf> = Vec::new();
    let mut made: Vec<PathBuf> = Vec::new();
    let result = (|| -> Result<()> {
        for (rel, bytes) in &out.files {
            let target = base.join(rel);
            if let Some(dir) = target.parent()
                && fs.stat(dir).map_err(|e| io_err(dir, e))?.is_none()
            {
                fs.create_dir_all(dir).map_err(|e| io_err(dir, e))?;
                made.push(dir.to_path_buf());
            }
            write_output(fs, &target, bytes)?;
            written.push(target);
        }
        write_output(fs, path, &out.bytes)
    })();
    if let Err(e) = result {
        for f in &written {
            let _ = fs.remove_file(f);
        }
        for d in made.iter().rev() {
            let _ = fs.remove_dir(d);
        }
        return Err(e);
    }
    Ok(())
}

pub struct Throttle {
    last: Option<Instant>,
    every: Duration,
}

impl Throttle {
    pub fn new(every: Duration) -> Self {
        Throttle { last: None, every }
    }

    pub fn due(&mut self, done: u32, total: u32) -> bool {
        let now = Instant::now();
        let due = done == 0
            || done == total
            || self
                .last
                .is_none_or(|t| now.duration_since(t) >= self.every);
        if due {
            self.last = Some(now);
        }
        due
    }
}

pub fn compile_to(
    input: &ir::Input,
    preset: &CompilePreset,
    path: &Path,
    fs: &dyn ProjectFs,
    fonts: &typst_kit::fonts::FontStore,
    job: u32,
    emit: &mut dyn FnMut(CompileProgress),
) -> Result<CompileResult> {
    let started = Instant::now();
    if input.plan.docs().is_empty() {
        return Err(Error::Invalid("nothing to compile".into()));
    }
    let mut throttle = Throttle::new(Duration::from_millis(50));
    let mut progress = |stage, done, total| {
        emit(CompileProgress {
            job,
            stage,
            done,
            total,
        })
    };
    let mut book = ir::build(input, preset.front_matter, &mut |done, total| {
        if throttle.due(done, total) {
            progress(CompileStage::Reading, done, total);
        }
    });
    ir::load_images(&mut book, fs, &input.root);
    progress(CompileStage::Writing, book.docs, book.docs);
    let modified = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "book".into());
    let out = render(&book, preset, fonts, &modified, &stem)?;
    write_all(fs, path, &out)?;
    progress(CompileStage::Done, book.docs, book.docs);
    Ok(CompileResult {
        path: path.to_string_lossy().into_owned(),
        format: preset.format,
        bytes: u32::try_from(out.bytes.len()).unwrap_or(u32::MAX),
        docs: book.docs,
        excluded: book.excluded,
        pages: out.pages,
        warnings: out.warnings,
        files: 1 + out.files.len() as u32,
        ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_list_every_format_in_order() {
        let c = default_config();
        let formats: Vec<_> = c.presets.iter().map(|p| p.format).collect();
        assert_eq!(formats, CompileFormat::ALL.to_vec());
        assert_eq!(c.presets[2].font, DOCX_FONT);
        assert!(c.presets[4].running_heads && c.presets[4].page_numbers);
    }
}
