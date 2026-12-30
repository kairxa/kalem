pub mod config;
pub mod critic;
pub mod docx;
pub mod docx_manifest;
pub mod epub;
pub mod html;
pub mod hyphen_id;
pub mod ir;
pub mod md;
pub mod pdf;
pub mod safe_url;
pub mod web_copy;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::fs::{ProjectFs, io_err, unique_tmp};
use crate::model::{
    CompileComments, CompileConfig, CompileFormat, CompileParagraphs, CompilePreset,
    CompileProgress, CompileResult, CompileScope, CompileStage, CompileSuggestions, CompileWarning,
    PageSize,
};
use crate::{Error, Result};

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
        interior: None,
        scene_anchors: None,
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
        cover: None,
        description: None,
        series: None,
        series_number: None,
    }
}

pub struct Output {
    pub bytes: Vec<u8>,
    pub pages: Option<u32>,
    pub warnings: Vec<CompileWarning>,
    pub files: Vec<(String, Vec<u8>)>,
    pub docx_anchors: Option<docx::DocxExportAnchors>,
}

pub fn render(
    book: &ir::Book,
    preset: &CompilePreset,
    fonts: &typst_kit::fonts::FontStore,
    modified: &str,
    stem: &str,
) -> Result<Output> {
    let mut warnings = Vec::new();
    let images_skipped =
        book.images_skipped + u32::from(preset.format == CompileFormat::Epub && book.cover_skipped);
    if images_skipped > 0 {
        warnings.push(CompileWarning::ImagesSkipped {
            count: images_skipped,
        });
    }
    let skipped = ir::comments_in_notes(book);
    if preset.format == CompileFormat::Docx && skipped > 0 {
        warnings.push(CompileWarning::CommentsSkipped { count: skipped });
    }
    let mut files = Vec::new();
    let mut docx_anchors = None;
    let (bytes, pages) = match preset.format {
        CompileFormat::Md => {
            let dir = md::images_dir(stem);
            files = md::image_files(book, &dir);
            (md::render(book, &dir), None)
        }
        CompileFormat::Html => (html::render(book, preset), None),
        CompileFormat::Docx => {
            let eid = preset
                .scene_anchors_enabled()
                .then(|| docx::export_id_for_book(book, preset));
            let (bytes, anchors) = docx::render_with_export_id(book, preset, eid.as_deref())?;
            docx_anchors = anchors;
            (bytes, None)
        }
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
        docx_anchors,
    })
}

const BLOCKED_EXPORT_DIRS: &[&str] = &[
    "manuscript",
    "trash",
    "codex",
    "templates",
    "_assets",
    ".kalem",
    ".git",
    "research",
    "cuttings",
];

const BLOCKED_ROOT_FILES: &[&str] = &[
    "kalem.yaml",
    "collections.yaml",
    "timeline.yaml",
    "style.yaml",
    "_folder.yaml",
    ".gitignore",
    ".gitattributes",
];

pub fn force_extension(path: &Path, ext: &str) -> PathBuf {
    let suffix = format!(".{ext}");
    let s = path.to_string_lossy();
    let trimmed = s.trim_end_matches(['.', ' ']);
    if trimmed
        .to_ascii_lowercase()
        .ends_with(&suffix.to_ascii_lowercase())
        && trimmed.len() == s.len()
    {
        return path.to_path_buf();
    }
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn canonical_deepest(path: &Path, canonical: &impl Fn(&Path) -> Option<PathBuf>) -> PathBuf {
    let lex = lexical(path);
    let mut cur = lex.as_path();
    let mut tail: Vec<&std::ffi::OsStr> = Vec::new();
    loop {
        if let Some(found) = canonical(cur) {
            let mut out = found;
            for seg in tail.into_iter().rev() {
                out.push(seg);
            }
            return out;
        }
        let Some(name) = cur.file_name() else {
            return lex;
        };
        tail.push(name);
        let Some(parent) = cur.parent() else {
            return lex;
        };
        cur = parent;
    }
}

fn norm_segment(seg: &str, case_insensitive: bool, windows: bool) -> String {
    let base = if windows {
        seg.trim_end_matches(['.', ' '])
    } else {
        seg
    };
    if case_insensitive {
        base.to_ascii_lowercase()
    } else {
        base.to_string()
    }
}

fn has_ntfs_stream(path: &Path) -> bool {
    let s = path.to_string_lossy().replace('\\', "/");
    let rest = s.strip_prefix("//?/").unwrap_or(&s);
    let after_drive = if rest.len() >= 2
        && rest.as_bytes()[0].is_ascii_alphabetic()
        && rest.as_bytes()[1] == b':'
    {
        &rest[2..]
    } else {
        rest
    };
    after_drive.contains(':')
}

fn is_short_name_collision(seg_lower: &str, blocked: &str) -> bool {
    let (stem_part, ext_part) = seg_lower.rsplit_once('.').unwrap_or((seg_lower, ""));
    let Some((prefix, digits)) = stem_part.split_once('~') else {
        return false;
    };
    if prefix.is_empty() || digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let blocked_lower = blocked.to_ascii_lowercase();
    let trimmed_dot = blocked_lower.trim_start_matches('.');
    let (b_stem, b_ext) = trimmed_dot
        .rsplit_once('.')
        .map_or((trimmed_dot, ""), |(s, e)| (s, e));
    let b_stem_clean: String = b_stem.chars().filter(|c| *c != '.' && *c != ' ').collect();
    let ext_matches = ext_part.is_empty() || b_ext.starts_with(ext_part);
    b_stem_clean.starts_with(prefix) && ext_matches
}

fn norm_components(path: &Path, case_insensitive: bool, windows: bool) -> Vec<String> {
    let s = path.to_string_lossy().replace('\\', "/");
    let stripped = s.strip_prefix("//?/").unwrap_or(&s);
    stripped
        .split('/')
        .filter(|seg| !seg.is_empty())
        .map(|seg| norm_segment(seg, case_insensitive, windows))
        .collect()
}

fn check_candidate_segs(
    root: &Path,
    root_segs: &[String],
    target_segs: &[String],
    canonical: &impl Fn(&Path) -> Option<PathBuf>,
    case_insensitive: bool,
    windows: bool,
) -> Result<()> {
    if target_segs.len() > root_segs.len() && target_segs[..root_segs.len()] == *root_segs {
        let rel = &target_segs[root_segs.len()..];
        let first = &rel[0];
        for inside in BLOCKED_EXPORT_DIRS {
            let want = norm_segment(inside, case_insensitive, windows);
            if first == &want || (windows && is_short_name_collision(first, inside)) {
                return Err(Error::Invalid(format!(
                    "an exported file can't go inside the project's {inside}/ folder"
                )));
            }
        }
        if rel.len() == 1 {
            for cfg_file in BLOCKED_ROOT_FILES {
                let want = norm_segment(cfg_file, case_insensitive, windows);
                if first == &want || (windows && is_short_name_collision(first, cfg_file)) {
                    return Err(Error::Invalid(format!(
                        "an exported file can't overwrite the project's {cfg_file} file"
                    )));
                }
            }
        }
    }

    for inside in BLOCKED_EXPORT_DIRS {
        let canon_blocked = canonical_deepest(&root.join(inside), canonical);
        let blocked_segs = norm_components(&canon_blocked, case_insensitive, windows);
        if target_segs.len() >= blocked_segs.len()
            && target_segs[..blocked_segs.len()] == blocked_segs[..]
        {
            return Err(Error::Invalid(format!(
                "an exported file can't go inside the project's {inside}/ folder"
            )));
        }
    }
    Ok(())
}

pub fn check_target_for(
    root: &Path,
    path: &Path,
    canonical: impl Fn(&Path) -> Option<PathBuf>,
    case_insensitive: bool,
    windows: bool,
) -> Result<()> {
    let raw = path.to_string_lossy();
    let raw_bytes = raw.as_bytes();
    let is_win_abs = windows
        && raw_bytes.len() >= 3
        && raw_bytes[0].is_ascii_alphabetic()
        && raw_bytes[1] == b':'
        && (raw_bytes[2] == b'\\' || raw_bytes[2] == b'/');
    let is_abs = path.is_absolute() || is_win_abs;
    let trailing_sep = raw.ends_with('/') || raw.ends_with('\\');
    if !is_abs || trailing_sep || path.file_name().is_none() {
        return Err(Error::Invalid(format!(
            "not an absolute file path: {}",
            path.display()
        )));
    }
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(Error::Invalid(format!(
            "invalid export path: {}",
            path.display()
        )));
    }
    if windows && has_ntfs_stream(path) {
        return Err(Error::Invalid(format!(
            "invalid export path: {}",
            path.display()
        )));
    }

    let canon_root = canonical_deepest(root, &canonical);
    let root_segs = norm_components(&canon_root, case_insensitive, windows);

    let canon_target = canonical_deepest(path, &canonical);
    let target_segs = norm_components(&canon_target, case_insensitive, windows);
    check_candidate_segs(
        root,
        &root_segs,
        &target_segs,
        &canonical,
        case_insensitive,
        windows,
    )?;

    if let (Some(parent), Some(leaf)) = (path.parent(), path.file_name()) {
        let parent_joined = canonical_deepest(parent, &canonical).join(leaf);
        let joined_segs = norm_components(&parent_joined, case_insensitive, windows);
        if joined_segs != target_segs {
            check_candidate_segs(
                root,
                &root_segs,
                &joined_segs,
                &canonical,
                case_insensitive,
                windows,
            )?;
        }
    }

    Ok(())
}

pub fn check_target(
    root: &Path,
    path: &Path,
    canonical: impl Fn(&Path) -> Option<PathBuf>,
) -> Result<()> {
    check_target_for(root, path, canonical, true, cfg!(target_os = "windows"))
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
    let tmp = unique_tmp(fs, path)?;
    if let Err(e) = fs.write_synced(&tmp, bytes) {
        if !fs.is_link(&tmp).unwrap_or(true) {
            let _ = fs.remove_file(&tmp);
        }
        return Err(io_err(&tmp, e));
    }
    if let Err(e) = fs.rename(&tmp, path) {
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
    if preset.format != CompileFormat::Pdf && preset.page.is_pdf_only() {
        return Err(Error::Invalid(
            "book trim sizes are only available for PDF export".into(),
        ));
    }
    if let Some(ref interior) = preset.interior {
        if preset.format != CompileFormat::Pdf {
            return Err(Error::Invalid(
                "Book Studio interior settings apply only to PDF export".into(),
            ));
        }
        pdf::validate_interior(interior, preset.page)?;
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
    let for_epub = preset.format == CompileFormat::Epub;
    ir::load_images_for(&mut book, fs, &input.root, for_epub);
    if for_epub {
        ir::load_cover(&mut book, fs, &input.root);
    }
    progress(CompileStage::Writing, book.docs, book.docs);
    let modified = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "book".into());
    let out = render(&book, preset, fonts, &modified, &stem)?;
    write_all(fs, path, &out)?;
    if let Some(ref anchors) = out.docx_anchors
        && !input.root.as_os_str().is_empty()
    {
        match docx_manifest::build_manifest(&out.bytes, anchors, input, preset, &modified)
            .and_then(|m| docx_manifest::save_manifest(&input.root, &m))
        {
            Ok(()) => {}
            Err(e) => crate::log(&format!("docx export manifest not saved: {e}")),
        }
    }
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
