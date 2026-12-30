use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use comrak::nodes::NodeValue;
use comrak::{Arena, Options, parse_document};
use serde::{Deserialize, Serialize};

use super::docx::{DocxExportAnchors, is_valid_export_id};
use super::ir::Input;
use crate::critic;
use crate::fs::{ProjectFs, StdFs, io_err};
use crate::model::{CompileComments, CompilePreset, CompileSuggestions};
use crate::ooxml::md::{RenderMode, format_comment_body, plain_text, render_paragraph};
use crate::ooxml::{
    self, DocxInline, DocxPara, DocxParaKind, DocxReadOptions, DocxRevKind, ParsedDocx,
};
use crate::safe_io::{self, OpenRegularOutcome};
use crate::{Error, Result, log};

pub const MANIFEST_VERSION: u32 = 1;
pub const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_MANIFEST_COUNT: usize = 25;
pub const MAX_MANIFEST_TOTAL_BYTES: u64 = 32 * 1024 * 1024;
pub const DOCX_EXPORTS_REL: &str = ".kalem/local/docx-exports";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LossyReason {
    Image,
    Footnote,
    HtmlComment,
    ExistingCritic,
    ComplexBlock,
    Ruby,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportOptionsSnap {
    pub comments: CompileComments,
    pub suggestions: CompileSuggestions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxManifestHeading {
    pub level: u8,
    pub title: String,
    pub node_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaselineMark {
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaselineComment {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxManifestBlock {
    pub text: String,
    pub plain: String,
    pub synthetic: bool,
    pub reversible_prose: bool,
    pub md_byte_range: Option<(usize, usize)>,
    pub lossy_reasons: Vec<LossyReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxManifestScene {
    pub anchor_token: String,
    pub scene_id: String,
    pub title: String,
    #[serde(default)]
    pub heading_index: Option<usize>,
    pub base_hash: String,
    pub base_body: String,
    pub blocks: Vec<DocxManifestBlock>,
    pub baseline_changes: Vec<BaselineMark>,
    pub baseline_comments: Vec<BaselineComment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxExportManifest {
    pub version: u32,
    pub export_id: String,
    pub project_id: String,
    pub exported_at: String,
    pub export_options: ExportOptionsSnap,
    pub headings: Vec<DocxManifestHeading>,
    pub footnotes: HashMap<String, String>,
    pub scenes: Vec<DocxManifestScene>,
}

pub fn segment_by_scene_bookmarks<'a>(
    parsed: &'a ParsedDocx,
) -> (
    Option<String>,
    HashMap<String, Vec<&'a DocxPara>>,
    HashSet<String>,
) {
    let mut export_id = None;
    let mut active: HashMap<String, String> = HashMap::new();
    let mut seen_tokens: HashSet<String> = HashSet::new();
    let mut conflicted: HashSet<String> = HashSet::new();
    let mut segments: HashMap<String, Vec<&'a DocxPara>> = HashMap::new();

    for para in &parsed.paras {
        for bm in &para.bookmarks_before {
            if bm.is_start {
                if let Some(eid) = bm.name.strip_prefix("_kalem_e_")
                    && is_valid_export_id(eid)
                    && export_id.is_none()
                {
                    export_id = Some(eid.to_string());
                } else if bm.name.starts_with("_kalem_s_") {
                    if !seen_tokens.insert(bm.name.clone()) {
                        conflicted.insert(bm.name.clone());
                    }
                    if !active.is_empty() {
                        conflicted.insert(bm.name.clone());
                        for other in active.values() {
                            conflicted.insert(other.clone());
                        }
                    }
                    active.insert(bm.id.clone(), bm.name.clone());
                }
            } else {
                active.remove(&bm.id);
            }
        }
        for inl in &para.inlines {
            match inl {
                DocxInline::BookmarkStart { id, name } => {
                    if let Some(eid) = name.strip_prefix("_kalem_e_")
                        && is_valid_export_id(eid)
                        && export_id.is_none()
                    {
                        export_id = Some(eid.to_string());
                    } else if name.starts_with("_kalem_s_") {
                        if !seen_tokens.insert(name.clone()) {
                            conflicted.insert(name.clone());
                        }
                        if !active.is_empty() {
                            conflicted.insert(name.clone());
                            for other in active.values() {
                                conflicted.insert(other.clone());
                            }
                        }
                        active.insert(id.clone(), name.clone());
                    }
                }
                DocxInline::BookmarkEnd { id } => {
                    active.remove(id);
                }
                _ => {}
            }
        }
        if active.len() == 1
            && let Some(token) = active.values().next()
            && !conflicted.contains(token)
        {
            segments.entry(token.clone()).or_default().push(para);
        }
        for bm in &para.bookmarks_after {
            if !bm.is_start {
                active.remove(&bm.id);
            }
        }
    }
    for tok in active.values() {
        conflicted.insert(tok.clone());
    }
    for tok in &conflicted {
        segments.remove(tok);
    }
    (export_id, segments, conflicted)
}

pub fn build_manifest(
    docx_bytes: &[u8],
    anchors: &DocxExportAnchors,
    input: &Input,
    preset: &CompilePreset,
    exported_at: &str,
) -> Result<DocxExportManifest> {
    let parsed = ooxml::read_docx_bytes(docx_bytes, DocxReadOptions { load_media: false })?;
    let (_, segments, _) = segment_by_scene_bookmarks(&parsed);

    let mut headings = Vec::new();
    let mut heading_before_token: HashMap<String, usize> = HashMap::new();
    let mut chapter_iter = input.chapter_nodes.iter();
    for para in &parsed.paras {
        for bm in &para.bookmarks_before {
            if bm.is_start && bm.name.starts_with("_kalem_s_") && !headings.is_empty() {
                heading_before_token
                    .entry(bm.name.clone())
                    .or_insert(headings.len() - 1);
            }
        }
        for inl in &para.inlines {
            if let DocxInline::BookmarkStart { name, .. } = inl
                && name.starts_with("_kalem_s_")
                && !headings.is_empty()
            {
                heading_before_token
                    .entry(name.clone())
                    .or_insert(headings.len() - 1);
            }
        }
        if let DocxParaKind::Heading(lvl) = para.kind {
            let text = plain_text(&para.inlines).trim().to_string();
            if text.is_empty() {
                continue;
            }
            let node_id = chapter_iter
                .clone()
                .find(|(_, t)| t.trim() == text)
                .and_then(|(id, _)| id.clone());
            if node_id.is_some() {
                let _ = chapter_iter.next();
            }
            headings.push(DocxManifestHeading {
                level: lvl,
                title: text,
                node_id,
            });
        }
    }

    let footnotes = parsed
        .footnotes
        .iter()
        .map(|(id, f)| (id.clone(), f.text.clone()))
        .collect();

    let mut scenes = Vec::with_capacity(anchors.scenes.len());
    for (token, scene_id) in &anchors.scenes {
        let base_body = input.bodies.get(scene_id).cloned().unwrap_or_default();
        let base_hash = input
            .hashes
            .get(scene_id)
            .cloned()
            .unwrap_or_else(|| crate::store::hash(base_body.as_bytes()));
        let title = input
            .titles
            .get(scene_id)
            .cloned()
            .unwrap_or_else(|| scene_id.clone());

        let md_blocks = parse_md_top_blocks(&base_body);
        let seg_paras = segments.get(token).map(Vec::as_slice).unwrap_or(&[]);
        let mut baseline_changes = Vec::new();
        let mut baseline_comments = Vec::new();
        let mut blocks = Vec::with_capacity(seg_paras.len());
        let empty_img = HashMap::new();
        let mut used_notes = Vec::new();
        let mut warns = Vec::new();

        let simple_one_to_one = seg_paras.len() == md_blocks.len();

        for (idx, para) in seg_paras.iter().enumerate() {
            collect_baseline_marks(para, &parsed, &mut baseline_changes, &mut baseline_comments);
            let rendered = render_paragraph(
                para,
                RenderMode::Accepted,
                &parsed.comments,
                &empty_img,
                &mut used_notes,
                &mut warns,
            );
            let plain = plain_text(&para.inlines);
            let (md_byte_range, lossy_reasons, synthetic) = if simple_one_to_one {
                let mb = &md_blocks[idx];
                (Some(mb.range), mb.lossy.clone(), mb.synthetic)
            } else {
                let found = md_blocks
                    .iter()
                    .find(|mb| mb.plain_hint == plain.trim() && !mb.plain_hint.is_empty());
                match found {
                    Some(mb) => (Some(mb.range), mb.lossy.clone(), mb.synthetic),
                    None => (None, vec![LossyReason::ComplexBlock], true),
                }
            };
            let raw_matches = md_byte_range
                .and_then(|(s, e)| base_body.get(s..e))
                .is_some_and(|raw| raw == rendered);
            let reversible_prose =
                !synthetic && lossy_reasons.is_empty() && md_byte_range.is_some() && raw_matches;
            blocks.push(DocxManifestBlock {
                text: rendered,
                plain,
                synthetic,
                reversible_prose,
                md_byte_range,
                lossy_reasons,
            });
        }

        scenes.push(DocxManifestScene {
            anchor_token: token.clone(),
            scene_id: scene_id.clone(),
            title,
            heading_index: heading_before_token.get(token).copied(),
            base_hash,
            base_body,
            blocks,
            baseline_changes,
            baseline_comments,
        });
    }

    Ok(DocxExportManifest {
        version: MANIFEST_VERSION,
        export_id: anchors.export_id.clone(),
        project_id: input.id.clone(),
        exported_at: exported_at.to_string(),
        export_options: ExportOptionsSnap {
            comments: preset.comments,
            suggestions: preset.suggestions,
        },
        headings,
        footnotes,
        scenes,
    })
}

fn collect_baseline_marks(
    para: &DocxPara,
    parsed: &ParsedDocx,
    changes: &mut Vec<BaselineMark>,
    comments: &mut Vec<BaselineComment>,
) {
    let mut seen_comments = HashSet::new();
    for inl in &para.inlines {
        match inl {
            DocxInline::Text {
                text, rev: Some(r), ..
            } => {
                let kind = match r.kind {
                    DocxRevKind::Insert | DocxRevKind::MoveTo => "ins",
                    DocxRevKind::Delete | DocxRevKind::MoveFrom => "del",
                };
                changes.push(BaselineMark {
                    kind: kind.to_string(),
                    text: text.clone(),
                });
            }
            DocxInline::Ruby {
                base, rev: Some(r), ..
            } => {
                let kind = match r.kind {
                    DocxRevKind::Insert | DocxRevKind::MoveTo => "ins",
                    DocxRevKind::Delete | DocxRevKind::MoveFrom => "del",
                };
                changes.push(BaselineMark {
                    kind: kind.to_string(),
                    text: base.clone(),
                });
            }
            DocxInline::CommentStart { id } | DocxInline::CommentRef { id } => {
                if seen_comments.insert(id.clone())
                    && let Some(c) = parsed.comments.get(id)
                {
                    comments.push(BaselineComment {
                        text: format_comment_body(c),
                    });
                }
            }
            _ => {}
        }
    }
}

pub struct MdBlockSpan {
    pub range: (usize, usize),
    pub plain_hint: String,
    pub synthetic: bool,
    pub lossy: Vec<LossyReason>,
}

pub fn parse_md_top_blocks(body: &str) -> Vec<MdBlockSpan> {
    let line_starts = line_byte_offsets(body);
    let arena = Arena::new();
    let mut opts = Options::default();
    opts.extension.strikethrough = true;
    opts.extension.footnotes = true;
    let root = parse_document(&arena, body, &opts);
    let mut out = Vec::new();
    for child in root.children() {
        let data = child.data.borrow();
        let sp = data.sourcepos;
        if sp.start.line == 0 || sp.end.line == 0 {
            continue;
        }
        let start = line_col_to_byte(body, &line_starts, sp.start.line, sp.start.column);
        let end = line_col_to_byte_end(body, &line_starts, sp.end.line, sp.end.column);
        if start > end || end > body.len() {
            continue;
        }
        let raw = &body[start..end];
        let mut lossy = Vec::new();
        let synthetic = !matches!(data.value, NodeValue::Paragraph);
        if synthetic {
            lossy.push(LossyReason::ComplexBlock);
        }
        if raw.contains("<!--") {
            lossy.push(LossyReason::HtmlComment);
        }
        if !critic::spans(raw).is_empty() {
            lossy.push(LossyReason::ExistingCritic);
        }
        if raw.contains("![") {
            lossy.push(LossyReason::Image);
        }
        if raw.contains("[^") {
            lossy.push(LossyReason::Footnote);
        }
        if !crate::furigana::spans(raw).is_empty() {
            lossy.push(LossyReason::Ruby);
        }
        let mut plain_hint = String::new();
        collect_ast_text(child, &mut plain_hint);
        out.push(MdBlockSpan {
            range: (start, end),
            plain_hint: plain_hint.trim().to_string(),
            synthetic,
            lossy,
        });
    }
    out
}

fn collect_ast_text<'a>(node: &'a comrak::nodes::AstNode<'a>, out: &mut String) {
    match &node.data.borrow().value {
        NodeValue::Text(t) => out.push_str(t),
        NodeValue::Code(comrak::nodes::NodeCode { literal, .. }) => out.push_str(literal),
        NodeValue::SoftBreak => out.push(' '),
        NodeValue::LineBreak => out.push('\n'),
        _ => {
            for c in node.children() {
                collect_ast_text(c, out);
            }
        }
    }
}

fn line_byte_offsets(s: &str) -> Vec<usize> {
    let mut offsets = vec![0usize];
    for (i, b) in s.bytes().enumerate() {
        if b == b'\n' {
            offsets.push(i + 1);
        }
    }
    offsets
}

fn line_col_to_byte(s: &str, starts: &[usize], line: usize, col: usize) -> usize {
    let base = starts
        .get(line.saturating_sub(1))
        .copied()
        .unwrap_or(s.len());
    (base + col.saturating_sub(1)).min(s.len())
}

fn line_col_to_byte_end(s: &str, starts: &[usize], line: usize, col: usize) -> usize {
    let base = starts
        .get(line.saturating_sub(1))
        .copied()
        .unwrap_or(s.len());
    (base + col).min(s.len())
}

fn dir_ident(path: &Path) -> Option<(u64, u64)> {
    safe_io::dir_identity(path).ok()
}

fn file_ident(path: &Path) -> Option<(u64, u64)> {
    safe_io::file_identity(path).ok()
}

struct VerifiedExportsDir {
    path: PathBuf,
    chain_idents: Vec<(PathBuf, Option<(u64, u64)>)>,
}

impl VerifiedExportsDir {
    fn still_valid(&self) -> bool {
        self.chain_idents
            .iter()
            .all(|(p, expect)| expect.is_some() && dir_ident(p) == *expect)
    }
}

fn verify_exports_dir(project_root: &Path, create: bool) -> Result<Option<VerifiedExportsDir>> {
    let segs = [".kalem", "local", "docx-exports"];
    let mut cur = project_root.to_path_buf();
    let mut chain = Vec::with_capacity(segs.len() + 1);
    let root_id = dir_ident(&cur).ok_or_else(|| {
        Error::Invalid(format!(
            "{}: expected a regular project directory",
            cur.display()
        ))
    })?;
    chain.push((cur.clone(), Some(root_id)));
    for seg in segs {
        cur.push(seg);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                    return Err(Error::Invalid(format!(
                        "{}: expected a regular directory",
                        cur.display()
                    )));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if !create {
                    return Ok(None);
                }
                safe_io::create_exclusive_dir(&cur).map_err(|err| io_err(&cur, err))?;
            }
            Err(e) => return Err(io_err(&cur, e)),
        }
        let id = dir_ident(&cur).ok_or_else(|| {
            Error::Invalid(format!("{}: expected a regular directory", cur.display()))
        })?;
        chain.push((cur.clone(), Some(id)));
    }
    Ok(Some(VerifiedExportsDir {
        path: cur,
        chain_idents: chain,
    }))
}

pub fn save_manifest(project_root: &Path, manifest: &DocxExportManifest) -> Result<()> {
    if !is_valid_export_id(&manifest.export_id) {
        return Err(Error::Invalid("invalid docx export id".into()));
    }
    let Some(dir) = verify_exports_dir(project_root, true)? else {
        return Ok(());
    };
    let bytes = serde_json::to_vec(manifest)
        .map_err(|e| Error::Invalid(format!("manifest serialisation failed: {e}")))?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(Error::Invalid(
            "docx export manifest exceeds 8 MB limit".into(),
        ));
    }
    if !dir.still_valid() {
        return Err(Error::Invalid(
            "docx manifest directory changed during save".into(),
        ));
    }
    let path = dir.path.join(format!("{}.json", manifest.export_id));
    if std::fs::symlink_metadata(&path)
        .ok()
        .is_some_and(|m| m.file_type().is_symlink())
    {
        return Err(Error::Invalid(
            "refusing to overwrite symlink manifest".into(),
        ));
    }
    let wrote = StdFs.write_replace_strict_guarded(&path, &bytes, &mut || dir.still_valid())?;
    if !wrote {
        return Err(Error::Invalid(
            "docx manifest directory changed during save".into(),
        ));
    }
    prune_manifests(&dir, &manifest.project_id);
    Ok(())
}

pub fn load_manifest(project_root: &Path, export_id: &str) -> Result<Option<DocxExportManifest>> {
    if !is_valid_export_id(export_id) {
        return Ok(None);
    }
    let Some(dir) = verify_exports_dir(project_root, false)? else {
        return Ok(None);
    };
    if !dir.still_valid() {
        return Ok(None);
    }
    let path = dir.path.join(format!("{export_id}.json"));
    let outcome = match safe_io::open_regular_no_follow(&path, MAX_MANIFEST_BYTES) {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(&path, e)),
    };
    if !dir.still_valid() {
        return Ok(None);
    }
    let file = match outcome {
        OpenRegularOutcome::File { file, .. } => file,
        OpenRegularOutcome::TooBig
        | OpenRegularOutcome::NotRegular
        | OpenRegularOutcome::NotDownloaded => return Ok(None),
    };
    let Some(bytes) = crate::ooxml::zip::read_bounded_stream(file, MAX_MANIFEST_BYTES)
        .map_err(|e| io_err(&path, e))?
    else {
        return Ok(None);
    };
    let manifest: DocxExportManifest = match serde_json::from_slice(&bytes) {
        Ok(m) => m,
        Err(e) => {
            log(&format!("docx manifest {export_id} ignored: {e}"));
            return Ok(None);
        }
    };
    if manifest.version != MANIFEST_VERSION || manifest.export_id != export_id {
        return Ok(None);
    }
    Ok(Some(manifest))
}

fn prune_manifests(dir: &VerifiedExportsDir, project_id: &str) {
    if !dir.still_valid() {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(&dir.path) else {
        return;
    };
    struct OwnedManifest {
        path: PathBuf,
        fid: Option<(u64, u64)>,
        size: u64,
        mtime: SystemTime,
    }
    let mut owned: Vec<OwnedManifest> = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Some(fid) = file_ident(&path) else {
            continue;
        };
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let Some(stem) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".json"))
        else {
            continue;
        };
        if !is_valid_export_id(stem) {
            continue;
        }
        let Ok(OpenRegularOutcome::File { file, size, .. }) =
            safe_io::open_regular_no_follow(&path, MAX_MANIFEST_BYTES)
        else {
            continue;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let Ok(fmeta) = file.metadata() else {
                continue;
            };
            if (fmeta.dev(), fmeta.ino()) != fid {
                continue;
            }
        }
        let Ok(Some(bytes)) = crate::ooxml::zip::read_bounded_stream(file, MAX_MANIFEST_BYTES)
        else {
            continue;
        };
        let Ok(m) = serde_json::from_slice::<DocxExportManifest>(&bytes) else {
            continue;
        };
        if m.version == MANIFEST_VERSION && m.export_id == stem && m.project_id == project_id {
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            owned.push(OwnedManifest {
                path,
                fid: Some(fid),
                size,
                mtime,
            });
        }
    }
    owned.sort_by_key(|o| o.mtime);
    let mut total_bytes: u64 = owned.iter().map(|o| o.size).sum();
    let mut count = owned.len();
    for item in owned {
        if count <= MAX_MANIFEST_COUNT && total_bytes <= MAX_MANIFEST_TOTAL_BYTES {
            break;
        }
        if !dir.still_valid() || file_ident(&item.path) != item.fid {
            continue;
        }
        if std::fs::remove_file(&item.path).is_ok() {
            count = count.saturating_sub(1);
            total_bytes = total_bytes.saturating_sub(item.size);
        }
    }
}
