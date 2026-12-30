use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use kalem_publish_client::html_check::{
    EXTERNAL_REL, is_valid_id, is_valid_mailto_href, validate_canonical_html,
};
use kalem_publish_client::sha256_hex;
use kalem_publish_client::slug::{is_valid_strict_https_url, slugify_node_title};
use kalem_publish_client::wire::ManifestAsset;

use crate::publish_assets::{AssetRefusal, SanitizedAsset, sanitize_raster_asset};
use kalem_core::export::ir::{self, Block, Inline, Note};
use kalem_core::fs::ProjectFs;
use kalem_core::model::{BinderNode, NodeKind};
use kalem_core::project::Project;

pub const PUBLISH_COMPILER_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishArcNode {
    pub node_id: String,
    pub title: String,
    pub slug: String,
    pub sort_order: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishChapterPlan {
    pub node_id: String,
    pub parent_id: Option<String>,
    pub parent_title: Option<String>,
    pub title: String,
    pub slug: String,
    pub sort_order: u32,
    pub status: Option<String>,
    pub scene_ids: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PublishPlan {
    pub arcs: Vec<PublishArcNode>,
    pub chapters: Vec<PublishChapterPlan>,
    pub comic_node_ids: Vec<String>,
    pub doc_to_chapter: HashMap<String, String>,
    pub path_to_chapter: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct PublishProjectSnapshot {
    pub root: PathBuf,
    pub project_file: kalem_core::project::format::ProjectFile,
    pub plan: PublishPlan,
    pub scene_docs: HashMap<String, (String, String)>,
}

impl PublishProjectSnapshot {
    pub fn from_project(project: &Project) -> kalem_core::Result<Self> {
        project.project_snapshot_with(|root, project_file, manuscript, read_doc| {
            let plan = PublishPlan::from_manuscript(manuscript);
            let mut scene_docs = HashMap::new();
            for ch in &plan.chapters {
                for sid in &ch.scene_ids {
                    if let Some(doc) = read_doc(sid) {
                        scene_docs.insert(sid.clone(), doc);
                    }
                }
            }
            Self {
                root: root.to_path_buf(),
                project_file,
                plan,
                scene_docs,
            }
        })
    }
}

impl PublishPlan {
    pub fn build(project: &mut Project) -> kalem_core::Result<Self> {
        Ok(Self::from_manuscript(&project.binder_tree()?.manuscript))
    }

    #[must_use]
    pub fn from_manuscript(manuscript: &BinderNode) -> Self {
        let mut plan = Self::default();
        let mut root_slugs: HashSet<String> = HashSet::new();
        let mut root_sort = 0u32;

        for child in &manuscript.children {
            match child.kind {
                NodeKind::Doc => {
                    if is_comic_doc(child) {
                        plan.comic_node_ids.push(child.id.clone());
                        continue;
                    }
                    if !is_publishable_prose(child) {
                        continue;
                    }
                    let slug = unique_slug(&child.title, &child.id, &mut root_slugs);
                    let chapter_id = child.id.clone();
                    plan.doc_to_chapter
                        .insert(child.id.clone(), chapter_id.clone());
                    plan.path_to_chapter
                        .insert(normalize_rel_path(&child.path), chapter_id.clone());
                    plan.chapters.push(PublishChapterPlan {
                        node_id: chapter_id,
                        parent_id: None,
                        parent_title: None,
                        title: chapter_title(&child.title),
                        slug,
                        sort_order: root_sort,
                        status: child.status.clone(),
                        scene_ids: vec![child.id.clone()],
                    });
                    root_sort += 1;
                }
                NodeKind::Folder => {
                    collect_comics(child, &mut plan.comic_node_ids);
                    if !child.compile {
                        continue;
                    }
                    let is_arc = child
                        .children
                        .iter()
                        .any(|c| c.kind == NodeKind::Folder && c.compile);
                    if is_arc {
                        let arc_slug = unique_slug(&child.title, &child.id, &mut root_slugs);
                        let mut arc_child_slugs = HashSet::new();
                        let mut arc_chapters = Vec::new();
                        let mut child_sort = 0u32;

                        for sub in &child.children {
                            match sub.kind {
                                NodeKind::Doc if is_publishable_prose(sub) => {
                                    let slug =
                                        unique_slug(&sub.title, &sub.id, &mut arc_child_slugs);
                                    let cid = sub.id.clone();
                                    plan.doc_to_chapter.insert(sub.id.clone(), cid.clone());
                                    plan.path_to_chapter
                                        .insert(normalize_rel_path(&sub.path), cid.clone());
                                    arc_chapters.push(PublishChapterPlan {
                                        node_id: cid,
                                        parent_id: Some(child.id.clone()),
                                        parent_title: Some(chapter_title(&child.title)),
                                        title: chapter_title(&sub.title),
                                        slug,
                                        sort_order: child_sort,
                                        status: sub.status.clone(),
                                        scene_ids: vec![sub.id.clone()],
                                    });
                                    child_sort += 1;
                                }
                                NodeKind::Folder if sub.compile => {
                                    let mut scene_ids = Vec::new();
                                    let mut scene_paths = Vec::new();
                                    flatten_prose_scenes(sub, &mut scene_ids, &mut scene_paths);
                                    if !scene_ids.is_empty() {
                                        let slug =
                                            unique_slug(&sub.title, &sub.id, &mut arc_child_slugs);
                                        let cid = sub.id.clone();
                                        for sid in &scene_ids {
                                            plan.doc_to_chapter.insert(sid.clone(), cid.clone());
                                        }
                                        for sp in scene_paths {
                                            plan.path_to_chapter.insert(sp, cid.clone());
                                        }
                                        arc_chapters.push(PublishChapterPlan {
                                            node_id: cid,
                                            parent_id: Some(child.id.clone()),
                                            parent_title: Some(chapter_title(&child.title)),
                                            title: chapter_title(&sub.title),
                                            slug,
                                            sort_order: child_sort,
                                            status: sub.status.clone(),
                                            scene_ids,
                                        });
                                        child_sort += 1;
                                    }
                                }
                                _ => {}
                            }
                        }

                        if !arc_chapters.is_empty() {
                            plan.arcs.push(PublishArcNode {
                                node_id: child.id.clone(),
                                title: chapter_title(&child.title),
                                slug: arc_slug,
                                sort_order: root_sort,
                            });
                            plan.chapters.extend(arc_chapters);
                            root_sort += 1;
                        }
                    } else {
                        let mut scene_ids = Vec::new();
                        let mut scene_paths = Vec::new();
                        flatten_prose_scenes(child, &mut scene_ids, &mut scene_paths);
                        if !scene_ids.is_empty() {
                            let slug = unique_slug(&child.title, &child.id, &mut root_slugs);
                            let cid = child.id.clone();
                            for sid in &scene_ids {
                                plan.doc_to_chapter.insert(sid.clone(), cid.clone());
                            }
                            for sp in scene_paths {
                                plan.path_to_chapter.insert(sp, cid.clone());
                            }
                            plan.chapters.push(PublishChapterPlan {
                                node_id: cid,
                                parent_id: None,
                                parent_title: None,
                                title: chapter_title(&child.title),
                                slug,
                                sort_order: root_sort,
                                status: child.status.clone(),
                                scene_ids,
                            });
                            root_sort += 1;
                        }
                    }
                }
            }
        }
        plan
    }
}

fn is_comic_doc(node: &BinderNode) -> bool {
    node.kind == NodeKind::Doc && node.doc_type.as_deref() == Some("comic")
}

fn is_publishable_prose(node: &BinderNode) -> bool {
    node.kind == NodeKind::Doc
        && node.compile
        && !matches!(node.doc_type.as_deref(), Some("comic" | "vn"))
}

fn collect_comics(folder: &BinderNode, out: &mut Vec<String>) {
    for c in &folder.children {
        if is_comic_doc(c) {
            out.push(c.id.clone());
        } else if c.kind == NodeKind::Folder {
            collect_comics(c, out);
        }
    }
}

fn flatten_prose_scenes(folder: &BinderNode, ids: &mut Vec<String>, paths: &mut Vec<String>) {
    for c in &folder.children {
        match c.kind {
            NodeKind::Doc if is_publishable_prose(c) => {
                ids.push(c.id.clone());
                paths.push(normalize_rel_path(&c.path));
            }
            NodeKind::Folder if c.compile => flatten_prose_scenes(c, ids, paths),
            _ => {}
        }
    }
}

fn chapter_title(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "Untitled".to_string()
    } else {
        trimmed.chars().take(200).collect()
    }
}

fn normalize_rel_path(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches("./").to_string()
}

fn unique_slug(title: &str, fallback_id: &str, used: &mut HashSet<String>) -> String {
    let base = slugify_node_title(title, fallback_id);
    if used.insert(base.clone()) {
        return base;
    }
    for n in 2..=10_000u32 {
        let suffix = format!("-{n}");
        let max_prefix = 80usize.saturating_sub(suffix.len());
        let prefix = base[..base.len().min(max_prefix)].trim_end_matches('-');
        let cand = format!("{prefix}{suffix}");
        if used.insert(cand.clone()) {
            return cand;
        }
    }
    base
}

#[derive(Debug, Clone)]
pub struct CompiledAssetBlob {
    pub manifest: ManifestAsset,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CompiledChapter {
    pub node_id: String,
    pub html: String,
    pub html_sha256: String,
    pub html_bytes: u64,
    pub word_count: u32,
    pub has_images: bool,
    pub asset_hashes: Vec<String>,
    pub plain_text: String,
}

#[derive(Debug, Clone)]
pub enum ChapterCompileError {
    AssetFailed {
        chapter_title: String,
        asset_path: String,
        reason: AssetRefusal,
    },
    HtmlRejected {
        chapter_title: String,
        reason: String,
    },
}

impl std::fmt::Display for ChapterCompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AssetFailed {
                chapter_title,
                asset_path,
                reason,
            } => write!(f, "{chapter_title}: image {asset_path} — {reason}"),
            Self::HtmlRejected {
                chapter_title,
                reason,
            } => write!(f, "{chapter_title}: {reason}"),
        }
    }
}

impl std::error::Error for ChapterCompileError {}

#[derive(Default)]
pub struct AssetCompileCache {
    pub by_rel_path: HashMap<String, SanitizedAsset>,
}

#[allow(clippy::too_many_arguments)]
pub fn compile_chapter(
    chapter: &PublishChapterPlan,
    scene_bodies: &[(&str, Option<&str>, &str)],
    lang: &str,
    published_chapter_ids: &HashSet<String>,
    plan: &PublishPlan,
    fs: &dyn ProjectFs,
    project_root: &Path,
    max_asset_bytes: u64,
    asset_cache: &mut AssetCompileCache,
    out_assets: &mut BTreeMap<String, CompiledAssetBlob>,
) -> Result<CompiledChapter, ChapterCompileError> {
    let (scenes, notes) = ir::parse_chapter_scenes(scene_bodies);
    let mut blocks: Vec<Block> = Vec::new();
    for (idx, scene) in scenes.into_iter().enumerate() {
        if idx > 0 && !blocks.is_empty() && !scene.blocks.is_empty() {
            blocks.push(Block::SceneBreak);
        }
        blocks.extend(scene.blocks);
    }

    let plain_text = collect_plain_text(&blocks, &notes);
    let word_count = count_words(&plain_text);

    let mut emitter = HtmlEmitter {
        chapter_title: &chapter.title,
        lang,
        published_chapter_ids,
        plan,
        fs: Some(fs),
        project_root,
        max_asset_bytes,
        asset_cache,
        out_assets,
        used_heading_ids: HashSet::new(),
        heading_counter: 0,
        note_numbers: notes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.clone(), (i + 1) as u32))
            .collect(),
        note_ref_counts: HashMap::new(),
        note_first_ref_id: HashMap::new(),
        chapter_asset_hashes: BTreeSet::new(),
        out: String::new(),
    };

    emitter.emit_blocks(&blocks)?;
    emitter.emit_footnotes(&notes)?;

    let html = emitter.out;
    let html_bytes = html.len() as u64;
    let checked = validate_canonical_html(html.as_bytes()).map_err(|e| {
        ChapterCompileError::HtmlRejected {
            chapter_title: chapter.title.clone(),
            reason: e.to_string(),
        }
    })?;
    let html_sha256 = sha256_hex(html.as_bytes());

    Ok(CompiledChapter {
        node_id: chapter.node_id.clone(),
        html,
        html_sha256,
        html_bytes,
        word_count,
        has_images: checked.has_images,
        asset_hashes: checked.asset_hashes,
        plain_text,
    })
}

pub fn render_blocks_to_canonical_html(blocks: &[Block], notes: &[Note]) -> Result<String, String> {
    let empty_plan = PublishPlan::default();
    let empty_ids = HashSet::new();
    let mut cache = AssetCompileCache::default();
    let mut assets = BTreeMap::new();
    let mut emitter = HtmlEmitter {
        chapter_title: "test",
        lang: "en",
        published_chapter_ids: &empty_ids,
        plan: &empty_plan,
        fs: None,
        project_root: Path::new("."),
        max_asset_bytes: 5_000_000,
        asset_cache: &mut cache,
        out_assets: &mut assets,
        used_heading_ids: HashSet::new(),
        heading_counter: 0,
        note_numbers: notes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.clone(), (i + 1) as u32))
            .collect(),
        note_ref_counts: HashMap::new(),
        note_first_ref_id: HashMap::new(),
        chapter_asset_hashes: BTreeSet::new(),
        out: String::new(),
    };
    emitter.emit_blocks(blocks).map_err(|e| e.to_string())?;
    emitter.emit_footnotes(notes).map_err(|e| e.to_string())?;
    validate_canonical_html(emitter.out.as_bytes()).map_err(|e| e.to_string())?;
    Ok(emitter.out)
}

struct HtmlEmitter<'a> {
    chapter_title: &'a str,
    lang: &'a str,
    published_chapter_ids: &'a HashSet<String>,
    plan: &'a PublishPlan,
    fs: Option<&'a dyn ProjectFs>,
    project_root: &'a Path,
    max_asset_bytes: u64,
    asset_cache: &'a mut AssetCompileCache,
    out_assets: &'a mut BTreeMap<String, CompiledAssetBlob>,
    used_heading_ids: HashSet<String>,
    heading_counter: u32,
    note_numbers: HashMap<String, u32>,
    note_ref_counts: HashMap<u32, u32>,
    note_first_ref_id: HashMap<u32, String>,
    chapter_asset_hashes: BTreeSet<String>,
    out: String,
}

impl HtmlEmitter<'_> {
    fn emit_blocks(&mut self, blocks: &[Block]) -> Result<(), ChapterCompileError> {
        for block in blocks {
            self.emit_block(block)?;
        }
        Ok(())
    }

    fn emit_block(&mut self, block: &Block) -> Result<(), ChapterCompileError> {
        match block {
            Block::Para { c } => {
                self.out.push_str("<p>");
                self.emit_inlines(c, false, &mut Vec::new());
                self.out.push_str("</p>");
            }
            Block::Heading { level, c } => {
                let lvl = (*level).clamp(1, 6);
                let id = self.next_heading_id(c);
                self.out.push_str(&format!("<h{lvl} id=\""));
                push_attr_escaped(&mut self.out, &id);
                self.out.push_str("\">");
                self.emit_inlines(c, false, &mut Vec::new());
                self.out.push_str(&format!("</h{lvl}>"));
            }
            Block::Quote { c } => {
                self.out.push_str("<blockquote>");
                self.emit_blocks(c)?;
                self.out.push_str("</blockquote>");
            }
            Block::List { ordered, items, .. } => {
                let tag = if *ordered { "ol" } else { "ul" };
                self.out.push('<');
                self.out.push_str(tag);
                self.out.push('>');
                for item in items {
                    self.out.push_str("<li>");
                    self.emit_blocks(item)?;
                    self.out.push_str("</li>");
                }
                self.out.push_str("</");
                self.out.push_str(tag);
                self.out.push('>');
            }
            Block::CodeBlock { v } => {
                self.out.push_str("<pre><code>");
                push_text_escaped(&mut self.out, &preprocess_text(v));
                self.out.push_str("</code></pre>");
            }
            Block::SceneBreak => {
                self.out.push_str("<hr class=\"kp-scene-break\">");
            }
            Block::Image {
                alt, title, asset, ..
            } => {
                let Some(rel_asset) = asset.as_deref() else {
                    return Ok(());
                };
                let sanitized = self.resolve_asset(rel_asset)?;
                let clamped_alt = clamp_utf16(&preprocess_text(alt), 500);
                self.chapter_asset_hashes.insert(sanitized.sha256.clone());

                let entry = self
                    .out_assets
                    .entry(sanitized.sha256.clone())
                    .or_insert_with(|| CompiledAssetBlob {
                        manifest: ManifestAsset {
                            hash: sanitized.sha256.clone(),
                            mime_type: sanitized.mime_type.to_string(),
                            bytes: sanitized.bytes.len() as u64,
                            width: sanitized.width,
                            height: sanitized.height,
                            alt: clamped_alt.clone(),
                            purpose: "node".to_string(),
                        },
                        bytes: sanitized.bytes.clone(),
                    });
                if entry.manifest.alt.is_empty() && !clamped_alt.is_empty() {
                    entry.manifest.alt = clamped_alt.clone();
                }

                self.out
                    .push_str("<figure class=\"kp-figure\"><img src=\"/_assets/");
                self.out.push_str(&sanitized.sha256);
                self.out.push_str("\" alt=\"");
                push_attr_escaped(&mut self.out, &clamped_alt);
                self.out.push_str(&format!(
                    "\" width=\"{}\" height=\"{}\" loading=\"lazy\">",
                    sanitized.width, sanitized.height
                ));
                let clean_caption = preprocess_text(title);
                if !clean_caption.trim().is_empty() {
                    self.out.push_str("<figcaption>");
                    push_text_escaped(&mut self.out, clean_caption.trim());
                    self.out.push_str("</figcaption>");
                }
                self.out.push_str("</figure>");
            }
        }
        Ok(())
    }

    fn resolve_asset(&mut self, rel_asset: &str) -> Result<SanitizedAsset, ChapterCompileError> {
        if let Some(cached) = self.asset_cache.by_rel_path.get(rel_asset) {
            return Ok(cached.clone());
        }
        let Some(fs) = self.fs else {
            return Err(ChapterCompileError::AssetFailed {
                chapter_title: self.chapter_title.to_string(),
                asset_path: rel_asset.to_string(),
                reason: AssetRefusal::CorruptImage,
            });
        };
        let full_path = self.project_root.join(rel_asset);
        let raw = fs
            .read(&full_path)
            .map_err(|_| ChapterCompileError::AssetFailed {
                chapter_title: self.chapter_title.to_string(),
                asset_path: rel_asset.to_string(),
                reason: AssetRefusal::CorruptImage,
            })?;
        let sanitized = sanitize_raster_asset(&raw, self.max_asset_bytes).map_err(|reason| {
            ChapterCompileError::AssetFailed {
                chapter_title: self.chapter_title.to_string(),
                asset_path: rel_asset.to_string(),
                reason,
            }
        })?;
        self.asset_cache
            .by_rel_path
            .insert(rel_asset.to_string(), sanitized.clone());
        Ok(sanitized)
    }

    fn next_heading_id(&mut self, inlines: &[Inline]) -> String {
        self.heading_counter += 1;
        let text = ir::inlines_text(inlines, false);
        let raw_slug = ascii_heading_slug(&text);
        let base_suffix = if raw_slug.is_empty() {
            self.heading_counter.to_string()
        } else {
            raw_slug
        };
        let first = format!("k-h-{base_suffix}");
        if is_valid_id(&first) && self.used_heading_ids.insert(first.clone()) {
            return first;
        }
        for n in 2..=10_000u32 {
            let suffix = format!("-{n}");
            let max_prefix = 60usize.saturating_sub(suffix.len());
            let prefix = base_suffix[..base_suffix.len().min(max_prefix)].trim_end_matches('-');
            let cand = if prefix.is_empty() {
                format!("k-h-{}", self.heading_counter + n)
            } else {
                format!("k-h-{prefix}{suffix}")
            };
            if is_valid_id(&cand) && self.used_heading_ids.insert(cand.clone()) {
                return cand;
            }
        }
        format!("k-h-{}", self.heading_counter)
    }

    fn emit_inlines(
        &mut self,
        inlines: &[Inline],
        inside_link: bool,
        hoisted_notes: &mut Vec<String>,
    ) {
        for inline in inlines {
            match inline {
                Inline::Text { v } => {
                    push_text_escaped(&mut self.out, &preprocess_text(v));
                }
                Inline::Ruby { base, reading } => {
                    let (rl, tl) = kalem_core::furigana::html_lang_attrs(base, reading, self.lang);
                    self.out.push_str("<ruby");
                    self.out.push_str(rl);
                    self.out.push('>');
                    push_text_escaped(&mut self.out, &preprocess_text(base));
                    self.out.push_str("<rp>(</rp><rt");
                    self.out.push_str(tl);
                    self.out.push('>');
                    push_text_escaped(&mut self.out, &preprocess_text(reading));
                    self.out.push_str("</rt><rp>)</rp></ruby>");
                }
                Inline::Emph { c } => {
                    self.out.push_str("<em>");
                    self.emit_inlines(c, inside_link, hoisted_notes);
                    self.out.push_str("</em>");
                }
                Inline::Strong { c } => {
                    self.out.push_str("<strong>");
                    self.emit_inlines(c, inside_link, hoisted_notes);
                    self.out.push_str("</strong>");
                }
                Inline::Strike { c } => {
                    self.out.push_str("<s>");
                    self.emit_inlines(c, inside_link, hoisted_notes);
                    self.out.push_str("</s>");
                }
                Inline::Code { v } => {
                    self.out.push_str("<code>");
                    push_text_escaped(&mut self.out, &preprocess_text(v));
                    self.out.push_str("</code>");
                }
                Inline::Br => {
                    self.out.push_str("<br>");
                }
                Inline::Link { url, c, .. } => {
                    if inside_link {
                        self.emit_inlines(c, true, hoisted_notes);
                        continue;
                    }
                    let resolved = self.resolve_link_href(url);
                    let mut local_hoisted = Vec::new();
                    match resolved {
                        Some((href, is_external)) => {
                            self.out.push_str("<a href=\"");
                            push_attr_escaped(&mut self.out, &href);
                            if is_external {
                                self.out.push_str("\" rel=\"");
                                self.out.push_str(EXTERNAL_REL);
                            }
                            self.out.push_str("\">");
                            self.emit_inlines(c, true, &mut local_hoisted);
                            self.out.push_str("</a>");
                        }
                        None => {
                            self.emit_inlines(c, false, &mut local_hoisted);
                        }
                    }
                    for note_id in local_hoisted {
                        self.emit_note_ref(&note_id);
                    }
                }
                Inline::Note { id, .. } => {
                    if inside_link {
                        hoisted_notes.push(id.clone());
                    } else {
                        self.emit_note_ref(id);
                    }
                }
                Inline::Ins { c } => {
                    self.emit_inlines(c, inside_link, hoisted_notes);
                }
                Inline::Del { .. } => {}
                Inline::Comment { c, .. } => {
                    self.emit_inlines(c, inside_link, hoisted_notes);
                }
            }
        }
    }

    fn emit_note_ref(&mut self, note_id: &str) {
        let Some(&num) = self.note_numbers.get(note_id) else {
            return;
        };
        let count = self.note_ref_counts.entry(num).or_insert(0);
        *count += 1;
        let ref_id = if *count == 1 {
            let id = format!("k-fn-ref{num}");
            self.note_first_ref_id.insert(num, id.clone());
            id
        } else {
            format!("k-fn-ref{num}-{}", *count)
        };
        self.out.push_str(&format!(
            "<sup><a id=\"{ref_id}\" href=\"#fn-{num}\">{num}</a></sup>"
        ));
    }

    fn resolve_link_href(&self, raw: &str) -> Option<(String, bool)> {
        let clean = preprocess_text(raw);
        let trimmed = clean.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(frag) = trimmed.strip_prefix('#') {
            return is_valid_id(frag).then(|| (trimmed.to_string(), false));
        }
        if is_valid_mailto_href(trimmed) {
            return Some((trimmed.to_string(), false));
        }
        if is_valid_strict_https_url(trimmed) {
            return Some((trimmed.to_string(), true));
        }
        if let Some(doc_id) = trimmed.strip_prefix("doc:") {
            let target = self.plan.doc_to_chapter.get(doc_id)?;
            return self
                .published_chapter_ids
                .contains(target)
                .then(|| (format!("/c/{target}"), false));
        }
        let norm_path = normalize_rel_path(trimmed);
        if let Some(target) = self.plan.path_to_chapter.get(&norm_path) {
            return self
                .published_chapter_ids
                .contains(target)
                .then(|| (format!("/c/{target}"), false));
        }
        None
    }

    fn emit_footnotes(&mut self, notes: &[Note]) -> Result<(), ChapterCompileError> {
        let used_notes: Vec<(u32, &Note)> = notes
            .iter()
            .filter_map(|n| {
                let num = *self.note_numbers.get(&n.id)?;
                self.note_first_ref_id
                    .contains_key(&num)
                    .then_some((num, n))
            })
            .collect();
        if used_notes.is_empty() {
            return Ok(());
        }
        self.out
            .push_str("<hr><section class=\"kp-footnotes\"><ol>");
        for (num, note) in used_notes {
            let back_id = self
                .note_first_ref_id
                .get(&num)
                .cloned()
                .unwrap_or_else(|| format!("k-fn-ref{num}"));
            self.out.push_str(&format!("<li id=\"fn-{num}\">"));
            if note.blocks.is_empty() {
                self.out.push_str(&format!(
                    "<p><a class=\"kp-backlink\" href=\"#{back_id}\">↩︎</a></p>"
                ));
            } else {
                let last_idx = note.blocks.len() - 1;
                for (idx, b) in note.blocks.iter().enumerate() {
                    if idx == last_idx
                        && let Block::Para { c } = b
                    {
                        self.out.push_str("<p>");
                        self.emit_inlines(c, false, &mut Vec::new());
                        self.out.push_str(&format!(
                            " <a class=\"kp-backlink\" href=\"#{back_id}\">↩︎</a></p>"
                        ));
                    } else {
                        self.emit_block(b)?;
                        if idx == last_idx {
                            self.out.push_str(&format!(
                                "<p><a class=\"kp-backlink\" href=\"#{back_id}\">↩︎</a></p>"
                            ));
                        }
                    }
                }
            }
            self.out.push_str("</li>");
        }
        self.out.push_str("</ol></section>");
        Ok(())
    }
}

fn preprocess_text(input: &str) -> String {
    let stripped = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    if !stripped.contains('\r') {
        return stripped.to_string();
    }
    let mut out = String::with_capacity(stripped.len());
    let mut chars = stripped.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

fn push_text_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '\u{00A0}' => out.push_str("&nbsp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
}

fn push_attr_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '\u{00A0}' => out.push_str("&nbsp;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

fn clamp_utf16(text: &str, max_units: usize) -> String {
    let mut units = 0usize;
    let mut out = String::new();
    for ch in text.chars() {
        let len = ch.len_utf16();
        if units + len > max_units {
            break;
        }
        units += len;
        out.push(ch);
    }
    out
}

fn ascii_heading_slug(text: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in text.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
            if out.len() >= 60 {
                break;
            }
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() && out.len() < 59 {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn collect_plain_text(blocks: &[Block], notes: &[Note]) -> String {
    let mut out = ir::blocks_text(blocks);
    for note in notes {
        let nt = ir::blocks_text(&note.blocks);
        if !nt.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&nt);
        }
    }
    out
}

fn count_words(text: &str) -> u32 {
    text.split_whitespace().count().min(u32::MAX as usize) as u32
}

#[cfg(test)]
#[path = "publish_html_tests.rs"]
mod tests;
