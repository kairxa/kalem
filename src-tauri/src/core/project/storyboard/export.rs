use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rand::RngExt;

use super::sketch::{read_sketch_bytes_no_follow, write_export_file_new};
use super::{Project, Shared, StoryboardExportCtx};
use crate::core::assets;
use crate::core::export as core_export;
use crate::core::fs::{ProjectFs, StdFs, canonical, io_err};
use crate::core::model::{
    ComicFormat, DrawingExportFolderMode, DrawingExportFormat, DrawingExportOptions,
    DrawingExportResult, DrawingExportSize,
};
use crate::core::storyboard::ast::{BlockKind, PageBlock};
use crate::core::storyboard::engine::{SpreadLayout, SpreadSlot};
use crate::core::storyboard::roughs::{
    ROUGHS_DIR, is_valid_rough_rel_path, sketch_id_from_rel_path,
};
use crate::core::storyboard::safe_io::{
    OpenRegularOutcome, is_unsafe_link_or_junction, open_regular_no_follow, validate_linked_folder,
};
use crate::core::storyboard::sketch::{SketchAspect, SketchDoc, SketchKind, parse_sketch};
use crate::core::storyboard::sketch_psd::{render_external_rough_psd, render_sketch_psd};
use crate::core::storyboard::sketch_render::{
    render_external_rough_png, render_sketch_png_with_options,
};
use crate::core::storyboard::{self};
use crate::core::{Error, Result};

pub const MAX_EXPORT_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_SHARE_BYTES: usize = 64 * 1024 * 1024;
const MAX_SHARE_CACHE_ENTRIES: usize = 8;
const MAX_SHARE_CACHE_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
const SHARE_CACHE_TTL_SECS: u64 = 3_600;
const MAX_CHAPTER_TITLE_CHARS: usize = 80;

pub(crate) fn map_export_folder_error(err: Error) -> Error {
    match err {
        Error::NotFound(_) => Error::NotFound("Export folder was not found".into()),
        Error::Invalid(ref msg) => {
            if msg.contains("symlink") || msg.contains("junction") {
                Error::Invalid("Choose a real folder, not a symlink or shortcut".into())
            } else if msg.contains("absolute") {
                Error::Invalid("Choose a valid local export folder".into())
            } else {
                Error::Invalid(
                    "Choose a folder inside your home directory, outside this Kalem project".into(),
                )
            }
        }
        other => other,
    }
}

fn is_windows_reserved_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or(name);
    let upper = base.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub fn sanitize_chapter_title(raw: &str) -> String {
    let mut filtered = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || ch.is_control() {
            continue;
        }
        filtered.push(ch);
    }
    let collapsed = filtered.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches(['.', ' ']);
    let mut truncated: String = trimmed.chars().take(MAX_CHAPTER_TITLE_CHARS).collect();
    truncated = truncated.trim_matches(['.', ' ']).to_string();
    if truncated.is_empty() {
        return String::new();
    }
    if is_windows_reserved_name(&truncated) {
        let mut prefixed = String::with_capacity(truncated.len() + 1);
        prefixed.push('_');
        prefixed.push_str(&truncated);
        truncated = prefixed.chars().take(MAX_CHAPTER_TITLE_CHARS).collect();
    }
    truncated
}

pub fn chapter_export_folder_name(
    title: &str,
    format: DrawingExportFormat,
    lang: Option<&str>,
) -> String {
    let is_id = lang.is_some_and(|l| l.eq_ignore_ascii_case("id"));
    let clean = sanitize_chapter_title(title);
    let base = if clean.is_empty() {
        if is_id { "Bab" } else { "Chapter" }
    } else {
        clean.as_str()
    };
    match format {
        DrawingExportFormat::Psd => format!("{base} - PSDs"),
        DrawingExportFormat::Png => {
            if is_id {
                format!("{base} - Draf")
            } else {
                format!("{base} - Roughs")
            }
        }
    }
}

fn resolve_chapter_export_dir(
    canon_parent: &Path,
    title: &str,
    format: DrawingExportFormat,
    mode: DrawingExportFolderMode,
    lang: Option<&str>,
) -> Result<(PathBuf, String, bool)> {
    let base_name = chapter_export_folder_name(title, format, lang);
    match mode {
        DrawingExportFolderMode::AddMissing => {
            let candidate = canon_parent.join(&base_name);
            if is_unsafe_link_or_junction(&candidate).unwrap_or(true) {
                return Err(Error::Invalid(format!(
                    "refusing to export into symlink or junction: {base_name}"
                )));
            }
            match std::fs::create_dir(&candidate) {
                Ok(()) => Ok((candidate, base_name, true)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if is_unsafe_link_or_junction(&candidate).unwrap_or(true) {
                        return Err(Error::Invalid(format!(
                            "refusing to export into symlink or junction: {base_name}"
                        )));
                    }
                    let meta = std::fs::symlink_metadata(&candidate)
                        .map_err(|err| io_err(&candidate, err))?;
                    if !meta.is_dir() {
                        return Err(Error::Invalid(format!(
                            "a file already exists at {base_name}"
                        )));
                    }
                    Ok((candidate, base_name, false))
                }
                Err(e) => Err(io_err(&candidate, e)),
            }
        }
        DrawingExportFolderMode::FreshCopy => {
            for n in 1u32..=99 {
                let name = if n == 1 {
                    base_name.clone()
                } else {
                    format!("{base_name} ({n})")
                };
                let candidate = canon_parent.join(&name);
                if is_unsafe_link_or_junction(&candidate).unwrap_or(true) {
                    continue;
                }
                match std::fs::create_dir(&candidate) {
                    Ok(()) => return Ok((candidate, name, true)),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(io_err(&candidate, e)),
                }
            }
            Err(Error::AlreadyExists(canon_parent.join(&base_name)))
        }
    }
}

fn compute_folio_pad(laid: &SpreadLayout, blocks: &[PageBlock]) -> usize {
    let mut max_folio = 10u32;
    for row in &laid.rows {
        for slot in &row.slots {
            if let SpreadSlot::Block {
                block_index,
                folio_end,
                ..
            } = slot
                && blocks
                    .get(*block_index)
                    .is_some_and(|b| b.kind != BlockKind::Blank)
            {
                max_folio = max_folio.max(*folio_end);
            }
        }
    }
    max_folio.to_string().len()
}

fn folio_file_name(
    folio_start: u32,
    folio_end: u32,
    pad: usize,
    format: DrawingExportFormat,
) -> String {
    let stem = if folio_start == folio_end {
        format!("p{folio_start:0pad$}")
    } else {
        format!("p{folio_start:0pad$}-{folio_end:0pad$}")
    };
    match format {
        DrawingExportFormat::Psd => format!("{stem}.psd"),
        DrawingExportFormat::Png => format!("{stem}-rough.png"),
    }
}

fn read_bounded_rough_bytes(project_root: &Path, rel: &str) -> Option<Vec<u8>> {
    if !is_valid_rough_rel_path(rel) {
        return None;
    }
    let abs = project_root.join(rel);
    let OpenRegularOutcome::File { mut file, .. } =
        open_regular_no_follow(&abs, assets::MAX_INPUT).ok()?
    else {
        return None;
    };
    let buf = file.read_all_bounded().ok()?;
    (!buf.is_empty()).then_some(buf)
}

fn aspect_for_format(format: ComicFormat) -> SketchAspect {
    match format {
        ComicFormat::Comic => SketchAspect::ComicUs,
        ComicFormat::Manga | ComicFormat::Webtoon => SketchAspect::MangaB5,
    }
}

enum RenderedBlock {
    Rendered {
        bytes: Vec<u8>,
        clamped_to_screen: bool,
    },
    Skipped,
}

fn render_block_drawing(
    ctx: &StoryboardExportCtx,
    blk: &PageBlock,
    options: &DrawingExportOptions,
    android_share: bool,
) -> Result<RenderedBlock> {
    if blk.kind == BlockKind::Blank {
        return Ok(RenderedBlock::Skipped);
    }
    let aspect = aspect_for_format(ctx.format);
    let kind = if blk.kind == BlockKind::Spread {
        SketchKind::Spread
    } else {
        SketchKind::Page
    };

    let Some(rough) = &blk.rough else {
        if !options.include_empty_pages || android_share {
            return Ok(RenderedBlock::Skipped);
        }
        let empty = SketchDoc::empty(String::new(), kind, aspect);
        let bytes = match options.format {
            DrawingExportFormat::Psd => render_sketch_psd(&empty, None, options)?,
            DrawingExportFormat::Png => render_sketch_png_with_options(&empty, None, options)?,
        };
        return Ok(RenderedBlock::Rendered {
            bytes,
            clamped_to_screen: false,
        });
    };

    if !ctx.roughs_dir_safe {
        return Ok(RenderedBlock::Skipped);
    }
    let Some(resolved) = assets::resolve(&ctx.doc_path, &rough.path) else {
        return Ok(RenderedBlock::Skipped);
    };

    if let Some(stem) = sketch_id_from_rel_path(&resolved) {
        let abs = ctx.project_root.join(&resolved);
        let Some(raw) = read_sketch_bytes_no_follow(&abs).ok().flatten() else {
            return Ok(RenderedBlock::Skipped);
        };
        let Ok(sketch) = parse_sketch(&raw, Some(stem)) else {
            return Ok(RenderedBlock::Skipped);
        };
        // adr:storyboard-drawing-export
        let underlay_bytes = if options.include_underlay
            && let Some(ref leaf) = sketch.underlay
        {
            read_bounded_rough_bytes(&ctx.project_root, &format!("{ROUGHS_DIR}/{leaf}"))
        } else {
            None
        };
        let mut eff_opts = options.clone();
        let clamped_to_screen = if android_share
            && sketch.kind == SketchKind::Spread
            && underlay_bytes.is_some()
            && eff_opts.size == DrawingExportSize::Print300
        {
            eff_opts.size = DrawingExportSize::Screen1600;
            true
        } else {
            false
        };
        let bytes = match eff_opts.format {
            DrawingExportFormat::Psd => {
                render_sketch_psd(&sketch, underlay_bytes.as_deref(), &eff_opts)?
            }
            DrawingExportFormat::Png => {
                render_sketch_png_with_options(&sketch, underlay_bytes.as_deref(), &eff_opts)?
            }
        };
        return Ok(RenderedBlock::Rendered {
            bytes,
            clamped_to_screen,
        });
    }

    if is_valid_rough_rel_path(&resolved) {
        let Some(jpg) = read_bounded_rough_bytes(&ctx.project_root, &resolved) else {
            return Ok(RenderedBlock::Skipped);
        };
        let mut eff_opts = options.clone();
        let clamped_to_screen = if android_share
            && kind == SketchKind::Spread
            && eff_opts.size == DrawingExportSize::Print300
        {
            eff_opts.size = DrawingExportSize::Screen1600;
            true
        } else {
            false
        };
        let bytes = match eff_opts.format {
            DrawingExportFormat::Psd => render_external_rough_psd(&jpg, kind, aspect, &eff_opts)?,
            DrawingExportFormat::Png => render_external_rough_png(&jpg, kind, aspect, &eff_opts)?,
        };
        return Ok(RenderedBlock::Rendered {
            bytes,
            clamped_to_screen,
        });
    }

    Ok(RenderedBlock::Skipped)
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
        {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn sweep_share_cache(share_root: &Path, incoming_bytes: u64) {
    let Ok(entries) = std::fs::read_dir(share_root) else {
        return;
    };
    let now = SystemTime::now();
    let ttl = Duration::from_secs(SHARE_CACHE_TTL_SECS);
    let mut kept: Vec<(PathBuf, SystemTime, u64)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if is_unsafe_link_or_junction(&path).unwrap_or(true) {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let expired = now.duration_since(modified).is_ok_and(|age| age > ttl);
        if expired {
            if meta.is_dir() {
                let _ = std::fs::remove_dir_all(&path);
            } else {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }
        let size = if meta.is_dir() {
            dir_size_bytes(&path)
        } else {
            meta.len()
        };
        kept.push((path, modified, size));
    }

    kept.sort_by_key(|(_, modified, _)| *modified);
    let mut total: u64 = kept.iter().map(|(_, _, sz)| *sz).sum();
    let mut remaining = kept.len();
    for (path, _, sz) in kept {
        if remaining < MAX_SHARE_CACHE_ENTRIES
            && total.saturating_add(incoming_bytes) <= MAX_SHARE_CACHE_TOTAL_BYTES
        {
            break;
        }
        if path.is_dir() {
            let _ = std::fs::remove_dir_all(&path);
        } else {
            let _ = std::fs::remove_file(&path);
        }
        total = total.saturating_sub(sz);
        remaining = remaining.saturating_sub(1);
    }
}

pub fn prepare_android_share_file(
    cache_root: &Path,
    file_name: &str,
    bytes: &[u8],
) -> Result<PathBuf> {
    prepare_android_share_file_with(&StdFs, cache_root, file_name, bytes)
}

pub(crate) fn prepare_android_share_file_with(
    fs: &dyn ProjectFs,
    cache_root: &Path,
    file_name: &str,
    bytes: &[u8],
) -> Result<PathBuf> {
    if bytes.is_empty() || bytes.len() > MAX_SHARE_BYTES {
        return Err(Error::Invalid("share_file_too_large".into()));
    }
    if file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
    {
        return Err(Error::Invalid("invalid share file name".into()));
    }
    let share_root = cache_root.join("share");
    if is_unsafe_link_or_junction(&share_root).unwrap_or(true) {
        return Err(Error::Invalid(
            "refusing to write share cache through symlink".into(),
        ));
    }
    fs.create_dir_all(&share_root)
        .map_err(|e| io_err(&share_root, e))?;
    if is_unsafe_link_or_junction(&share_root).unwrap_or(true) {
        return Err(Error::Invalid(
            "refusing to write share cache through symlink".into(),
        ));
    }
    sweep_share_cache(&share_root, bytes.len() as u64);

    for _ in 0..16 {
        let nonce_bytes: [u8; 4] = rand::rng().random();
        let nonce = format!(
            "{:02x}{:02x}{:02x}{:02x}",
            nonce_bytes[0], nonce_bytes[1], nonce_bytes[2], nonce_bytes[3]
        );
        let slot_dir = share_root.join(&nonce);
        match std::fs::create_dir(&slot_dir) {
            Ok(()) => {
                let out_path = slot_dir.join(file_name);
                if let Err(e) = write_export_file_new(fs, &out_path, bytes) {
                    let _ = fs.remove_dir(&slot_dir);
                    return Err(e);
                }
                return Ok(out_path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(io_err(&slot_dir, e)),
        }
    }
    Err(Error::Invalid("could not allocate share cache slot".into()))
}

impl Shared {
    pub fn storyboard_export_drawing_to_parent(
        &self,
        doc_id: &str,
        parent_dir: &Path,
        options: &DrawingExportOptions,
        lang: Option<&str>,
    ) -> Result<DrawingExportResult> {
        self.storyboard_export_drawing_to_parent_with(&StdFs, doc_id, parent_dir, options, lang)
    }

    pub(crate) fn storyboard_export_drawing_to_parent_with(
        &self,
        fs: &dyn ProjectFs,
        doc_id: &str,
        parent_dir: &Path,
        options: &DrawingExportOptions,
        lang: Option<&str>,
    ) -> Result<DrawingExportResult> {
        let ctx = self.storyboard_export_ctx(doc_id)?;
        let canon_parent = validate_linked_folder(parent_dir, &ctx.project_root)
            .map_err(map_export_folder_error)?;
        let eff_lang = lang.or(Some(ctx.lang.as_str()));
        let (out_dir, folder_name, created_dir) = resolve_chapter_export_dir(
            &canon_parent,
            &ctx.title,
            options.format,
            options.folder_mode,
            eff_lang,
        )?;

        let parsed = storyboard::parse(&ctx.body, &ctx.codex_names);
        let laid = storyboard::layout(
            &parsed,
            ctx.format,
            ctx.first_page_side,
            ctx.first_folio,
            None,
        );
        let pad = compute_folio_pad(&laid, &parsed.blocks);

        let mut written = 0u32;
        let mut existing = 0u32;
        let mut skipped = 0u32;
        let mut first_written: Option<PathBuf> = None;
        let mut first_existing: Option<PathBuf> = None;

        for row in &laid.rows {
            for slot in &row.slots {
                let SpreadSlot::Block {
                    block_index,
                    folio_start,
                    folio_end,
                    ..
                } = slot
                else {
                    continue;
                };
                let Some(blk) = parsed.blocks.get(*block_index) else {
                    continue;
                };
                if blk.kind == BlockKind::Blank {
                    continue;
                }
                if blk.rough.is_none() && !options.include_empty_pages {
                    continue;
                }
                let file_name = folio_file_name(*folio_start, *folio_end, pad, options.format);
                let out_path = out_dir.join(&file_name);

                if options.folder_mode == DrawingExportFolderMode::AddMissing
                    && (fs.is_link(&out_path).unwrap_or(false)
                        || fs.stat(&out_path).ok().flatten().is_some())
                {
                    if is_unsafe_link_or_junction(&out_path).unwrap_or(true) {
                        skipped += 1;
                        continue;
                    }
                    existing += 1;
                    if first_existing.is_none() {
                        first_existing = Some(out_path);
                    }
                    continue;
                }

                let bytes = match render_block_drawing(&ctx, blk, options, false) {
                    Ok(RenderedBlock::Rendered { bytes, .. }) => bytes,
                    Ok(RenderedBlock::Skipped) => {
                        if blk.rough.is_some() {
                            skipped += 1;
                        }
                        continue;
                    }
                    Err(Error::Invalid(_)) | Err(Error::NotFound(_)) => {
                        skipped += 1;
                        continue;
                    }
                    Err(e) => {
                        if created_dir && written == 0 {
                            let _ = fs.remove_dir(&out_dir);
                        }
                        return Err(e);
                    }
                };
                if bytes.len() > MAX_EXPORT_BYTES {
                    if created_dir && written == 0 {
                        let _ = fs.remove_dir(&out_dir);
                    }
                    return Err(Error::Invalid(format!(
                        "exported file exceeds 128 MiB limit: {file_name}"
                    )));
                }
                match write_export_file_new(fs, &out_path, &bytes) {
                    Ok(()) => {
                        written += 1;
                        if first_written.is_none() {
                            first_written = Some(out_path);
                        }
                    }
                    Err(Error::AlreadyExists(_))
                        if options.folder_mode == DrawingExportFolderMode::AddMissing =>
                    {
                        existing += 1;
                        if first_existing.is_none() {
                            first_existing = Some(out_path);
                        }
                    }
                    Err(e) => {
                        if created_dir && written == 0 {
                            let _ = fs.remove_dir(&out_dir);
                        }
                        return Err(e);
                    }
                }
            }
        }

        if written == 0 && existing == 0 {
            if created_dir {
                let _ = fs.remove_dir(&out_dir);
            }
            return Err(Error::Invalid("nothing_to_export".into()));
        }

        let first_file = first_written
            .or(first_existing)
            .map(|p| p.to_string_lossy().into_owned());
        Ok(DrawingExportResult {
            output_path: out_dir.to_string_lossy().into_owned(),
            folder_name,
            first_file,
            written,
            existing,
            skipped,
        })
    }

    pub fn storyboard_render_drawing_page_bytes(
        &self,
        doc_id: &str,
        block_index: u32,
        options: &DrawingExportOptions,
        android_share: bool,
    ) -> Result<(String, Vec<u8>, bool)> {
        let ctx = self.storyboard_export_ctx(doc_id)?;
        let parsed = storyboard::parse(&ctx.body, &ctx.codex_names);
        let laid = storyboard::layout(
            &parsed,
            ctx.format,
            ctx.first_page_side,
            ctx.first_folio,
            None,
        );
        let pad = compute_folio_pad(&laid, &parsed.blocks);
        let target_idx = block_index as usize;
        let blk = parsed
            .blocks
            .get(target_idx)
            .ok_or_else(|| Error::NotFound(format!("page block {block_index}")))?;
        if blk.kind == BlockKind::Blank {
            return Err(Error::Invalid("cannot export a blank spacer page".into()));
        }

        let mut folios = (block_index + 1, block_index + 1);
        for row in &laid.rows {
            for slot in &row.slots {
                if let SpreadSlot::Block {
                    block_index: idx,
                    folio_start,
                    folio_end,
                    ..
                } = slot
                    && *idx == target_idx
                {
                    folios = (*folio_start, *folio_end);
                }
            }
        }

        let file_name = folio_file_name(folios.0, folios.1, pad, options.format);
        let RenderedBlock::Rendered {
            bytes,
            clamped_to_screen,
        } = render_block_drawing(&ctx, blk, options, android_share)?
        else {
            return Err(Error::Invalid("nothing_to_export".into()));
        };
        Ok((file_name, bytes, clamped_to_screen))
    }

    pub fn storyboard_export_drawing_page(
        &self,
        doc_id: &str,
        block_index: u32,
        options: &DrawingExportOptions,
        out_path: &Path,
    ) -> Result<DrawingExportResult> {
        self.storyboard_export_drawing_page_with(&StdFs, doc_id, block_index, options, out_path)
    }

    pub(crate) fn storyboard_export_drawing_page_with(
        &self,
        fs: &dyn ProjectFs,
        doc_id: &str,
        block_index: u32,
        options: &DrawingExportOptions,
        out_path: &Path,
    ) -> Result<DrawingExportResult> {
        let ctx = self.storyboard_export_ctx(doc_id)?;
        let ext = match options.format {
            DrawingExportFormat::Psd => "psd",
            DrawingExportFormat::Png => "png",
        };
        let final_path = core_export::force_extension(out_path, ext);
        let parent = final_path
            .parent()
            .ok_or_else(|| Error::Invalid("missing parent directory".into()))?;
        let file_name_os = final_path
            .file_name()
            .ok_or_else(|| Error::Invalid("missing file name".into()))?;
        let canon_parent =
            validate_linked_folder(parent, &ctx.project_root).map_err(map_export_folder_error)?;
        // adr:storyboard-drawing-export
        let safe_final_path = canon_parent.join(file_name_os);
        core_export::check_target(&ctx.project_root, &safe_final_path, canonical)?;
        if is_unsafe_link_or_junction(&safe_final_path).unwrap_or(true) {
            return Err(Error::Invalid(
                "refusing to export through a symlink or junction".into(),
            ));
        }

        let (_, bytes, _) =
            self.storyboard_render_drawing_page_bytes(doc_id, block_index, options, false)?;
        if bytes.len() > MAX_EXPORT_BYTES {
            return Err(Error::Invalid("exported file exceeds 128 MiB limit".into()));
        }
        core_export::write_output(fs, &safe_final_path, &bytes)?;

        let out_str = safe_final_path.to_string_lossy().into_owned();
        let file_label = file_name_os.to_string_lossy().into_owned();
        Ok(DrawingExportResult {
            output_path: out_str.clone(),
            folder_name: file_label,
            first_file: Some(out_str),
            written: 1,
            existing: 0,
            skipped: 0,
        })
    }
}

impl Project {
    pub fn storyboard_export_drawing_to_parent(
        &self,
        doc_id: &str,
        parent_dir: &Path,
        options: &DrawingExportOptions,
        lang: Option<&str>,
    ) -> Result<DrawingExportResult> {
        self.shared
            .storyboard_export_drawing_to_parent(doc_id, parent_dir, options, lang)
    }

    #[cfg(test)]
    pub(crate) fn storyboard_export_drawing_to_parent_with(
        &self,
        fs: &dyn ProjectFs,
        doc_id: &str,
        parent_dir: &Path,
        options: &DrawingExportOptions,
        lang: Option<&str>,
    ) -> Result<DrawingExportResult> {
        self.shared
            .storyboard_export_drawing_to_parent_with(fs, doc_id, parent_dir, options, lang)
    }

    pub fn storyboard_export_drawing_page(
        &self,
        doc_id: &str,
        block_index: u32,
        options: &DrawingExportOptions,
        out_path: &Path,
    ) -> Result<DrawingExportResult> {
        self.shared
            .storyboard_export_drawing_page(doc_id, block_index, options, out_path)
    }

    #[cfg(test)]
    pub(crate) fn storyboard_export_drawing_page_with(
        &self,
        fs: &dyn ProjectFs,
        doc_id: &str,
        block_index: u32,
        options: &DrawingExportOptions,
        out_path: &Path,
    ) -> Result<DrawingExportResult> {
        self.shared
            .storyboard_export_drawing_page_with(fs, doc_id, block_index, options, out_path)
    }

    pub fn storyboard_render_drawing_page_bytes(
        &self,
        doc_id: &str,
        block_index: u32,
        options: &DrawingExportOptions,
        android_share: bool,
    ) -> Result<(String, Vec<u8>, bool)> {
        self.shared.storyboard_render_drawing_page_bytes(
            doc_id,
            block_index,
            options,
            android_share,
        )
    }
}
