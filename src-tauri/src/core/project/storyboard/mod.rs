pub mod export;
pub mod prune;
pub mod sketch;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use rand::RngExt;

use self::prune::{PendingRefreshToken, ensure_rough_leaf_not_link, ensure_roughs_dir_not_link};
use super::format::{
    COMIC_STATUSES, COMPILE_KEY, Front, MANUSCRIPT, PROJECT_FILE, ProjectFile, TYPE_KEY, TagEntry,
    project_from_yaml,
};
use super::{Inner, MetaPatch, Project, Shared, ids, parse_config};
use crate::core::assets::{self, ASSETS_DIR, MAX_INPUT, Refusal};
use crate::core::fs::TMP_SUFFIX;
use crate::core::model::{
    AssetInfo, BinderNode, ComicFormat, NodeKind, PageSide, PrevChapterEnd, RefreshApplyResult,
    RefreshDecision, RefreshReplacement, RoughAttachInput, RoughAttached, StoryboardDefaults,
};
use crate::core::storyboard::ast::BlockKind;
use crate::core::storyboard::local_store::{self, RoughRecord};
use crate::core::storyboard::roughs::{
    PreparedRough, ROUGH_MAX_BASE64_LEN, ROUGHS_DIR, is_valid_rough_asset_rel_path,
    is_valid_rough_rel_path, is_valid_sketch_rel_path, prepare_rough, rough_source_hash,
    sketch_id_from_rel_path,
};
use crate::core::storyboard::safe_io::{
    OpenRegularOutcome, is_unsafe_link_or_junction, norm_path, open_regular_no_follow,
    validate_linked_folder,
};
use crate::core::storyboard::scan::{HeldScan, ScanEntryStatus, is_kalem_export_subfolder};
use crate::core::storyboard::{self, config};
use crate::core::{Error, Result, log};

pub struct ScanChapterSnapshot {
    pub doc_path: String,
    pub body: String,
    pub project_id: String,
    pub project_root: PathBuf,
    pub format: ComicFormat,
    pub first_page_side: PageSide,
    pub first_folio: u32,
    pub existing_roughs: HashSet<String>,
}

pub(super) fn seed_comic_project(
    config: &mut ProjectFile,
    resolved_lang: &str,
) -> (String, String, Vec<u8>) {
    config.statuses = COMIC_STATUSES
        .iter()
        .map(|s| TagEntry::Id((*s).to_string()))
        .collect();
    config.extra.insert(
        config::STORYBOARD_KEY.into(),
        config::to_json_value(&StoryboardDefaults::default()),
    );
    let ch_id = ids::new_id(|s| s == config.id);
    let (ch_title, ch_file, body) = if resolved_lang == "id" {
        (
            "Bab 1",
            "bab-1.md",
            "\n## Page — Pembuka\n\n### Panel\n[wide] Adegan pembuka bab.\n\n## Page\n\n### Panel\n\n",
        )
    } else {
        (
            "Chapter 1",
            "chapter-1.md",
            "\n## Page — Opening\n\n### Panel\n[wide] Opening beat of the chapter.\n\n## Page\n\n### Panel\n\n",
        )
    };
    let mut ch_front = Front {
        id: Some(ch_id.clone()),
        title: Some(ch_title.into()),
        status: Some("outline".into()),
        ..Default::default()
    };
    ch_front
        .extra
        .insert(TYPE_KEY.into(), serde_json::Value::String("comic".into()));
    ch_front
        .extra
        .insert(COMPILE_KEY.into(), serde_json::Value::Bool(false));
    let mut bytes = ch_front.to_block();
    bytes.extend_from_slice(body.as_bytes());
    (ch_id, format!("{MANUSCRIPT}/{ch_file}"), bytes)
}

fn random_hex_token() -> String {
    let bytes: [u8; 16] = rand::rng().random();
    let mut out = String::with_capacity(32);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn matches_rough_hash12(name: &str, hash12: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some(stem) = lower.strip_suffix(".jpg") else {
        return false;
    };
    let suffix = format!("-{hash12}");
    if stem.ends_with(&suffix) {
        return true;
    }
    if let Some((before_num, num)) = stem.rsplit_once('-')
        && !num.is_empty()
        && num.bytes().all(|b| b.is_ascii_digit())
        && before_num.ends_with(&suffix)
    {
        return true;
    }
    false
}

fn read_input_bytes(input: RoughAttachInput) -> Result<(String, Vec<u8>)> {
    match input {
        RoughAttachInput::Bytes { name, data_b64 } => {
            if data_b64.len() > ROUGH_MAX_BASE64_LEN {
                return Err(Refusal::TooBig.err(None));
            }
            let bytes = assets::decode_base64(&data_b64)?;
            Ok((name, bytes))
        }
        RoughAttachInput::Path { path } => {
            let p = Path::new(&path);
            let opened = open_regular_no_follow(p, MAX_INPUT).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Error::NotFound(path.clone()),
                _ => crate::core::fs::io_err(p, e),
            })?;
            let mut file = match opened {
                OpenRegularOutcome::File { file, .. } => file,
                OpenRegularOutcome::TooBig => return Err(Refusal::TooBig.err(None)),
                OpenRegularOutcome::NotDownloaded => {
                    return Err(Error::Invalid(
                        "image is stored in the cloud and not downloaded yet".into(),
                    ));
                }
                OpenRegularOutcome::NotRegular => {
                    return Err(Error::Invalid("source must be a regular image file".into()));
                }
            };
            let bytes = file
                .read_all_bounded()
                .map_err(|_| Refusal::TooBig.err(None))?;
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "rough".into());
            Ok((name, bytes))
        }
    }
}

struct PreparedRefreshItem {
    file_name: String,
    target_block_index: u32,
    old_asset_path: Option<String>,
    page_anchor: Option<String>,
    source_size: u64,
    source_mtime_ms: u64,
    source_blake3: String,
    width: u32,
    height: u32,
    orientation: u8,
    hash12: String,
    prepared: Option<PreparedRough>,
}

impl Project {
    pub fn storyboard_set(&mut self, defaults: &StoryboardDefaults) -> Result<StoryboardDefaults> {
        self.lock().storyboard_set(defaults)
    }

    pub fn storyboard_prev_chapter_end(&self, doc_id: &str) -> Result<Option<PrevChapterEnd>> {
        self.lock().storyboard_prev_chapter_end(doc_id)
    }

    pub fn storyboard_roughs_list(&self) -> Result<Vec<AssetInfo>> {
        self.shared.storyboard_roughs_list()
    }

    pub fn storyboard_attach_rough(
        &self,
        doc_id: &str,
        input: RoughAttachInput,
    ) -> Result<RoughAttached> {
        self.shared.storyboard_attach_rough(doc_id, input)
    }

    pub fn storyboard_scan_snapshot(&self, doc_id: &str) -> Result<ScanChapterSnapshot> {
        self.shared.storyboard_scan_snapshot(doc_id)
    }

    pub fn storyboard_apply_refresh(
        &self,
        doc_id: &str,
        held_scan: &HeldScan,
        decisions: &[RefreshDecision],
        open_gen: u64,
    ) -> Result<RefreshApplyResult> {
        self.shared
            .storyboard_apply_refresh(doc_id, held_scan, decisions, open_gen)
    }

    pub fn storyboard_commit_refresh(
        &self,
        token: &str,
        open_gen: u64,
        store_dir: &Path,
    ) -> Result<()> {
        self.shared
            .storyboard_commit_refresh(token, open_gen, store_dir)
    }

    pub fn storyboard_sheet_save(
        &self,
        doc_id: &str,
        mode: storyboard::SheetMode,
        include_sfx: bool,
        out_path: &Path,
    ) -> Result<String> {
        self.shared
            .storyboard_sheet_save(doc_id, mode, include_sfx, out_path)
    }

    pub fn comic_export_pdf(
        &self,
        doc_id: &str,
        options: &crate::core::model::ComicPdfOptions,
        out_path: &Path,
        fonts: &typst_kit::fonts::FontStore,
    ) -> Result<crate::core::model::ComicPdfResult> {
        self.shared
            .comic_export_pdf(doc_id, options, out_path, fonts)
    }
}

impl Shared {
    pub fn storyboard_project_identity(&self) -> (String, PathBuf) {
        let g = self.inner();
        (g.config.id.clone(), g.disk.root.clone())
    }

    pub fn storyboard_roughs_list(&self) -> Result<Vec<AssetInfo>> {
        self.inner().storyboard_roughs_list()
    }

    pub fn storyboard_attach_rough(
        &self,
        doc_id: &str,
        input: RoughAttachInput,
    ) -> Result<RoughAttached> {
        let doc_path = {
            let g = self.inner();
            let node = g.store.get(doc_id)?;
            node.doc()?;
            node.path.clone()
        };
        let (name, raw) = read_input_bytes(input)?;
        if raw.is_empty() {
            return Err(Refusal::Empty.err(None));
        }
        if raw.len() as u64 > MAX_INPUT {
            return Err(Refusal::TooBig.err(None));
        }
        let hash = rough_source_hash(&raw);
        let hash12 = &hash[..12];

        {
            let mut g = self.inner();
            ensure_roughs_dir_not_link(&g.disk)?;
            if let Some(existing) = g.find_existing_rough(hash12)? {
                let asset = g.rough_info(&existing)?;
                self.token_lock
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .pin_attach(existing.clone());
                let rel_path = assets::relative(&doc_path, &existing);
                return Ok(RoughAttached {
                    asset,
                    rel_path,
                    deduped: true,
                });
            }
        }

        let prepared = prepare_rough(&name, &raw)?;
        let mut g = self.inner();
        let (asset_path, asset, deduped) = g.store_or_reuse_rough(hash12, Some(&prepared))?;
        self.token_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .pin_attach(asset_path.clone());
        let rel_path = assets::relative(&doc_path, &asset_path);
        Ok(RoughAttached {
            asset,
            rel_path,
            deduped,
        })
    }

    pub fn storyboard_scan_snapshot(&self, doc_id: &str) -> Result<ScanChapterSnapshot> {
        let g = self.inner();
        let node = g.store.get(doc_id)?;
        let entry = node.doc()?;
        let meta = g.store.meta_of(doc_id)?;
        let defaults = config::read(&g.config);
        let format = meta
            .comic
            .as_ref()
            .and_then(|c| c.format)
            .or_else(|| defaults.as_ref().map(|d| d.format))
            .unwrap_or(ComicFormat::Manga);
        let first_page_side = meta
            .comic
            .as_ref()
            .and_then(|c| c.first_page_side)
            .or_else(|| defaults.as_ref().map(|d| d.first_page_side))
            .unwrap_or_else(|| config::default_first_page_side(format));
        let first_folio = meta.comic.as_ref().and_then(|c| c.first_folio).unwrap_or(1);

        ensure_roughs_dir_not_link(&g.disk)?;
        let mut existing_roughs = HashSet::new();
        if g.disk.stat(ROUGHS_DIR)?.is_some_and(|e| e.is_dir) {
            for e in g.disk.list(ROUGHS_DIR)? {
                if e.is_dir || e.name.ends_with(TMP_SUFFIX) {
                    continue;
                }
                let rel = format!("{ROUGHS_DIR}/{}", e.name);
                if is_valid_rough_asset_rel_path(&rel) && !g.disk.is_link(&rel)? {
                    existing_roughs.insert(rel);
                }
            }
        }

        Ok(ScanChapterSnapshot {
            doc_path: node.path.clone(),
            body: entry.body.clone(),
            project_id: g.config.id.clone(),
            project_root: g.disk.root.clone(),
            format,
            first_page_side,
            first_folio,
            existing_roughs,
        })
    }

    fn prepare_refresh_item(
        &self,
        doc_path: &str,
        canon_folder: &Path,
        parsed: &storyboard::StoryboardDoc,
        held_scan: &HeldScan,
        dec: &RefreshDecision,
    ) -> Result<PreparedRefreshItem> {
        let e_idx = dec.entry_index as usize;
        let b_idx = dec.target_block_index as usize;
        let held = held_scan
            .entries
            .get(e_idx)
            .ok_or_else(|| Error::Invalid("invalid scan entry index".into()))?;
        if matches!(
            held.status,
            ScanEntryStatus::NotDownloaded | ScanEntryStatus::Rejected
        ) || held.source_blake3.is_empty()
        {
            return Err(Error::Invalid(format!(
                "cannot import rejected file {}",
                held.file_name
            )));
        }
        let block = parsed
            .blocks
            .get(b_idx)
            .ok_or_else(|| Error::Invalid("invalid target page block index".into()))?;
        if block.kind == BlockKind::Blank {
            return Err(Error::Invalid(
                "cannot attach a rough to a blank page".into(),
            ));
        }
        let old_asset_path = block
            .rough
            .as_ref()
            .and_then(|r| assets::resolve(doc_path, &r.path));
        let page_anchor = block.label.as_deref().map(assets::slug);

        let (revalidated_path, leaf_name) =
            if let Some((subdir, leaf)) = held.file_name.split_once('/') {
                if subdir.is_empty()
                    || leaf.is_empty()
                    || leaf.contains('/')
                    || subdir.contains('\\')
                    || leaf.contains('\\')
                    || subdir == "."
                    || subdir == ".."
                    || leaf == "."
                    || leaf == ".."
                    || !is_kalem_export_subfolder(subdir)
                {
                    return Err(Error::Invalid("invalid source subfolder path".into()));
                }
                let subdir_path = canon_folder.join(subdir);
                if is_unsafe_link_or_junction(&subdir_path).unwrap_or(true)
                    || !std::fs::symlink_metadata(&subdir_path)
                        .map_err(|e| crate::core::fs::io_err(&subdir_path, e))?
                        .is_dir()
                {
                    return Err(Error::Invalid(format!(
                        "source subfolder {} is no longer a safe directory",
                        subdir
                    )));
                }
                (subdir_path.join(leaf), leaf)
            } else {
                let leaf_os = held
                    .full_path
                    .file_name()
                    .ok_or_else(|| Error::Invalid("invalid source filename".into()))?;
                (canon_folder.join(leaf_os), held.file_name.as_str())
            };
        let opened = open_regular_no_follow(&revalidated_path, MAX_INPUT)
            .map_err(|e| crate::core::fs::io_err(&revalidated_path, e))?;
        let mut file = match opened {
            OpenRegularOutcome::File { file, .. } => file,
            _ => {
                return Err(Error::Invalid(format!(
                    "source file {} is no longer a readable regular file",
                    held.file_name
                )));
            }
        };
        let raw = file
            .read_all_bounded()
            .map_err(|_| Refusal::TooBig.err(None))?;
        let actual_blake3 = blake3::hash(&raw).to_hex().to_string();
        if actual_blake3 != held.source_blake3 {
            return Err(Error::Invalid(format!(
                "{} changed since scan; run Refresh roughs again",
                held.file_name
            )));
        }
        let rough_hash = rough_source_hash(&raw);
        let hash12 = rough_hash[..12].to_string();

        let already_present = {
            let g = self.inner();
            ensure_roughs_dir_not_link(&g.disk)?;
            g.find_existing_rough(&hash12)?.is_some()
        };
        let prepared = if already_present {
            None
        } else {
            Some(prepare_rough(leaf_name, &raw)?)
        };

        Ok(PreparedRefreshItem {
            file_name: held.file_name.clone(),
            target_block_index: dec.target_block_index,
            old_asset_path,
            page_anchor,
            source_size: held.source_size,
            source_mtime_ms: held.source_mtime_ms,
            source_blake3: held.source_blake3.clone(),
            width: held.width,
            height: held.height,
            orientation: held.orientation,
            hash12,
            prepared,
        })
    }

    pub fn storyboard_apply_refresh(
        &self,
        doc_id: &str,
        held_scan: &HeldScan,
        decisions: &[RefreshDecision],
        open_gen: u64,
    ) -> Result<RefreshApplyResult> {
        if held_scan.open_gen != open_gen || held_scan.doc_id != doc_id {
            return Err(Error::Invalid("scan session is no longer current".into()));
        }
        if decisions.is_empty() {
            return Err(Error::Invalid("no files selected to refresh".into()));
        }
        let (doc_path, body, project_root) = {
            let g = self.inner();
            let node = g.store.get(doc_id)?;
            let entry = node.doc()?;
            (node.path.clone(), entry.body.clone(), g.disk.root.clone())
        };
        let canon_folder = validate_linked_folder(&held_scan.folder, &project_root)?;
        let parsed = storyboard::parse(&body, &[]);

        let mut seen_entries = HashSet::new();
        let mut seen_targets = HashSet::new();
        let mut items = Vec::with_capacity(decisions.len());

        for dec in decisions {
            if !seen_entries.insert(dec.entry_index) || !seen_targets.insert(dec.target_block_index)
            {
                return Err(Error::Invalid(
                    "duplicate scan entry or target page in refresh decisions".into(),
                ));
            }
            items.push(self.prepare_refresh_item(
                &doc_path,
                &canon_folder,
                &parsed,
                held_scan,
                dec,
            )?);
        }

        let mut g = self.inner();
        ensure_roughs_dir_not_link(&g.disk)?;
        let mut replacements = Vec::with_capacity(items.len());
        let mut records = BTreeMap::new();
        let mut pinned_assets = HashSet::new();

        for item in &items {
            let (asset_path, _, _) =
                g.store_or_reuse_rough(&item.hash12, item.prepared.as_ref())?;
            let rel_path = assets::relative(&doc_path, &asset_path);
            pinned_assets.insert(asset_path.clone());
            records.insert(
                item.file_name.clone(),
                RoughRecord {
                    page_anchor: item.page_anchor.clone(),
                    page_index: item.target_block_index as usize,
                    source_size: item.source_size,
                    source_mtime_ms: item.source_mtime_ms,
                    source_blake3: item.source_blake3.clone(),
                    width: item.width,
                    height: item.height,
                    orientation: item.orientation,
                    asset_path: asset_path.clone(),
                },
            );
            replacements.push(RefreshReplacement {
                target_block_index: item.target_block_index,
                old_asset_path: item.old_asset_path.clone(),
                new_asset_path: asset_path,
                rel_path,
                file_name: item.file_name.clone(),
                expected_block_count: parsed.blocks.len() as u32,
                expected_label: parsed
                    .blocks
                    .get(item.target_block_index as usize)
                    .and_then(|b| b.label.clone()),
            });
        }

        let token = random_hex_token();
        self.token_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .register_refresh(
                token.clone(),
                PendingRefreshToken {
                    open_gen,
                    doc_id: doc_id.to_string(),
                    folder: held_scan.folder.clone(),
                    records,
                    pinned_assets,
                    created_at: Instant::now(),
                },
            );

        Ok(RefreshApplyResult {
            token,
            replacements,
        })
    }

    pub fn storyboard_commit_refresh(
        &self,
        token: &str,
        open_gen: u64,
        store_dir: &Path,
    ) -> Result<()> {
        let (project_id, project_root) = self.storyboard_project_identity();
        let entry = self
            .token_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take_refresh(token, open_gen)
            .ok_or_else(|| Error::Invalid("refresh token invalid or expired".into()))?;
        let (path, mut store) = local_store::load_std(store_dir, &project_id, &project_root)?;
        let ch = store.chapters.entry(entry.doc_id).or_default();
        let entry_folder = entry.folder.to_string_lossy().into_owned();
        if !ch.folder.is_empty() && norm_path(Path::new(&ch.folder)) != norm_path(&entry.folder) {
            return Ok(());
        }
        ch.folder = entry_folder;
        for (name, rec) in entry.records {
            ch.records.insert(name, rec);
        }
        local_store::save_std(store_dir, &path, &store)
    }

    pub fn storyboard_clear_tokens(&self) {
        self.token_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear_all();
    }

    pub fn storyboard_sheet_save(
        &self,
        doc_id: &str,
        mode: storyboard::SheetMode,
        include_sfx: bool,
        out_path: &Path,
    ) -> Result<String> {
        let ctx = self.storyboard_export_ctx(doc_id)?;

        crate::core::export::check_target(&ctx.project_root, out_path, crate::core::fs::canonical)?;
        let final_path = crate::core::export::force_extension(out_path, "txt");
        crate::core::export::check_target(
            &ctx.project_root,
            &final_path,
            crate::core::fs::canonical,
        )?;

        let parsed = storyboard::parse(&ctx.body, &ctx.codex_names);
        let laid = storyboard::layout(
            &parsed,
            ctx.format,
            ctx.first_page_side,
            ctx.first_folio,
            None,
        );
        let content = storyboard::format_sheet_with_options(&parsed, &laid, mode, include_sfx);
        let text = if mode == storyboard::SheetMode::Balloons || ctx.title.trim().is_empty() {
            content
        } else {
            format!("{}\n\n{content}", ctx.title)
        };
        crate::core::export::write_output(&crate::core::fs::StdFs, &final_path, text.as_bytes())?;
        Ok(final_path.to_string_lossy().into_owned())
    }

    pub fn comic_export_pdf(
        &self,
        doc_id: &str,
        options: &crate::core::model::ComicPdfOptions,
        out_path: &Path,
        fonts: &typst_kit::fonts::FontStore,
    ) -> Result<crate::core::model::ComicPdfResult> {
        let ctx = self.storyboard_export_ctx(doc_id)?;
        crate::core::export::check_target(&ctx.project_root, out_path, crate::core::fs::canonical)?;
        let final_path = crate::core::export::force_extension(out_path, "pdf");
        crate::core::export::check_target(
            &ctx.project_root,
            &final_path,
            crate::core::fs::canonical,
        )?;

        let pdf_input = crate::core::export::pdf::comic::ComicPdfInput {
            doc_id,
            doc_path: &ctx.doc_path,
            title: &ctx.title,
            lang: &ctx.lang,
            project_root: &ctx.project_root,
            roughs_dir_safe: ctx.roughs_dir_safe,
            format: ctx.format,
            first_page_side: ctx.first_page_side,
            first_folio: ctx.first_folio,
            body: &ctx.body,
            codex_names: &ctx.codex_names,
            options,
        };
        let (bytes, pages, warnings) =
            crate::core::export::pdf::comic::render_comic_pdf(&pdf_input, fonts)?;
        crate::core::export::write_output(&crate::core::fs::StdFs, &final_path, &bytes)?;
        Ok(crate::core::model::ComicPdfResult {
            path: final_path.to_string_lossy().into_owned(),
            pages,
            warnings,
        })
    }

    pub(super) fn storyboard_export_ctx(&self, doc_id: &str) -> Result<StoryboardExportCtx> {
        let g = self.inner();
        let node = g.store.get(doc_id)?;
        let entry = node.doc()?;
        let meta = g.store.meta_of(doc_id)?;
        let doc_path = node.path.clone();
        let defaults = config::read(&g.config);
        let format = meta
            .comic
            .as_ref()
            .and_then(|c| c.format)
            .or_else(|| defaults.as_ref().map(|d| d.format))
            .unwrap_or(ComicFormat::Manga);
        let first_page_side = meta
            .comic
            .as_ref()
            .and_then(|c| c.first_page_side)
            .or_else(|| defaults.as_ref().map(|d| d.first_page_side))
            .unwrap_or_else(|| config::default_first_page_side(format));
        let first_folio = meta.comic.as_ref().and_then(|c| c.first_folio).unwrap_or(1);
        let mut names = Vec::new();
        for e in &g.codex.entries {
            if e.kind == crate::core::model::CodexKind::Character {
                names.push(e.title.clone());
                for a in &e.aliases {
                    if !a.disabled {
                        names.push(a.text.clone());
                    }
                }
            }
        }
        let roughs_dir_safe = ensure_roughs_dir_not_link(&g.disk).is_ok();
        Ok(StoryboardExportCtx {
            title: meta.title,
            doc_path,
            lang: g.config.lang.clone(),
            body: entry.body.clone(),
            project_root: g.disk.root.clone(),
            roughs_dir_safe,
            format,
            first_page_side,
            first_folio,
            codex_names: names,
        })
    }
}

pub(crate) struct StoryboardExportCtx {
    pub(crate) title: String,
    pub(crate) doc_path: String,
    pub(crate) lang: String,
    pub(crate) body: String,
    pub(crate) project_root: PathBuf,
    pub(crate) roughs_dir_safe: bool,
    pub(crate) format: ComicFormat,
    pub(crate) first_page_side: PageSide,
    pub(crate) first_folio: u32,
    pub(crate) codex_names: Vec<String>,
}

impl Inner {
    pub(super) fn normalize_doc_type_patch(
        &self,
        id: &str,
        is_folder: bool,
        effective: &mut MetaPatch,
    ) -> Result<()> {
        if is_folder {
            effective.doc_type = None;
            effective.comic = None;
        } else if matches!(effective.doc_type, Some(None)) {
            let parent = self.store.get(id)?.parent.clone();
            if parent
                .as_deref()
                .and_then(|p| self.store.inherited_type_of(p))
                .is_some()
            {
                effective.doc_type = Some(Some("prose".into()));
            }
        }
        Ok(())
    }

    fn storyboard_roughs_list(&mut self) -> Result<Vec<AssetInfo>> {
        ensure_roughs_dir_not_link(&self.disk)?;
        if !self.disk.stat(ROUGHS_DIR)?.is_some_and(|e| e.is_dir) {
            return Ok(Vec::new());
        }
        let mut refs = self.rough_asset_refs();
        let sketch_refs: Vec<String> = refs
            .iter()
            .filter(|(p, c)| **c > 0 && is_valid_sketch_rel_path(p))
            .map(|(p, _)| p.clone())
            .collect();
        for sk_path in sketch_refs {
            if let Some(leaf) = prune::cached_sketch_underlay(self, &sk_path) {
                *refs.entry(format!("{ROUGHS_DIR}/{leaf}")).or_default() += 1;
            }
        }
        let mut out = Vec::new();
        for e in self.disk.list(ROUGHS_DIR)? {
            if e.is_dir || e.name.ends_with(TMP_SUFFIX) {
                continue;
            }
            let path = format!("{ROUGHS_DIR}/{}", e.name);
            if !is_valid_rough_asset_rel_path(&path) || self.disk.is_link(&path)? {
                continue;
            }
            let n = refs.get(&path).copied().unwrap_or(0);
            if is_valid_sketch_rel_path(&path) {
                out.push(self.sketch_info(&path, &e, n));
            } else {
                out.push(self.info(&path, &e, n));
            }
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    fn sketch_info(&mut self, path: &str, e: &crate::core::fs::Entry, refs: u32) -> AssetInfo {
        let cached = self
            .asset_probes
            .get(path)
            .filter(|(size, mtime, ..)| *size == e.size && *mtime == e.modified)
            .map(|(.., w, h)| (*w, *h));
        let (width, height) = cached.unwrap_or_else(|| {
            let stem = sketch_id_from_rel_path(path);
            let wh = if e.size <= crate::core::storyboard::sketch::MAX_SKETCH_BYTES as u64 {
                self.disk
                    .read_opt(path)
                    .ok()
                    .flatten()
                    .and_then(|b| crate::core::storyboard::sketch::parse_sketch(&b, stem).ok())
                    .map_or((0, 0), |doc| {
                        (
                            u32::try_from(doc.vb[0]).unwrap_or(0),
                            u32::try_from(doc.vb[1]).unwrap_or(0),
                        )
                    })
            } else {
                (0, 0)
            };
            self.asset_probes
                .insert(path.to_string(), (e.size, e.modified, wh.0, wh.1));
            wh
        });
        AssetInfo {
            path: path.to_string(),
            bytes: u32::try_from(e.size).unwrap_or(u32::MAX),
            width,
            height,
            format: "ksketch".to_string(),
            refs,
        }
    }

    fn rough_info(&mut self, path: &str) -> Result<AssetInfo> {
        let e = self
            .disk
            .stat(path)?
            .ok_or_else(|| Error::NotFound(path.to_string()))?;
        let refs = self.asset_refs().get(path).copied().unwrap_or(0);
        Ok(self.info(path, &e, refs))
    }

    fn find_existing_rough(&self, hash12: &str) -> Result<Option<String>> {
        if !self.disk.stat(ROUGHS_DIR)?.is_some_and(|e| e.is_dir) {
            return Ok(None);
        }
        let mut matches: Vec<String> = self
            .disk
            .list(ROUGHS_DIR)?
            .into_iter()
            .filter(|e| !e.is_dir && !e.name.ends_with(TMP_SUFFIX))
            .map(|e| e.name)
            .filter(|name| matches_rough_hash12(name, hash12))
            .collect();
        matches.sort();
        for name in matches {
            let rel = format!("{ROUGHS_DIR}/{name}");
            if !is_valid_rough_rel_path(&rel) || self.disk.is_link(&rel)? {
                continue;
            }
            if let Ok(bytes) = self.disk.read(&rel)
                && assets::probe(&bytes).is_some()
            {
                return Ok(Some(rel));
            }
        }
        Ok(None)
    }

    fn next_free_rough_path(&self, desired_file_name: &str) -> Result<String> {
        let stem = desired_file_name
            .strip_suffix(".jpg")
            .unwrap_or(desired_file_name);
        let first = format!("{ROUGHS_DIR}/{stem}.jpg");
        if self.disk.stat(&first)?.is_none() && !self.disk.is_link(&first)? {
            return Ok(first);
        }
        for n in 2u32.. {
            let cand = format!("{ROUGHS_DIR}/{stem}-{n}.jpg");
            if self.disk.stat(&cand)?.is_none() && !self.disk.is_link(&cand)? {
                return Ok(cand);
            }
        }
        Err(Error::Invalid("no free rough filename".into()))
    }

    fn store_or_reuse_rough(
        &mut self,
        hash12: &str,
        prepared: Option<&PreparedRough>,
    ) -> Result<(String, AssetInfo, bool)> {
        ensure_roughs_dir_not_link(&self.disk)?;
        if let Some(existing) = self.find_existing_rough(hash12)? {
            let info = self.rough_info(&existing)?;
            return Ok((existing, info, true));
        }
        let prep = prepared.ok_or_else(|| {
            Error::Invalid("existing rough disappeared before write; retry attach".into())
        })?;
        if self.disk.stat(ASSETS_DIR)?.is_none() {
            self.disk.mkdir(ASSETS_DIR)?;
        }
        if self.disk.stat(ROUGHS_DIR)?.is_none() {
            self.disk.mkdir(ROUGHS_DIR)?;
        }
        let rel = self.next_free_rough_path(&prep.file_name)?;
        ensure_rough_leaf_not_link(&self.disk, &rel)?;
        self.disk.write(&rel, &prep.bytes)?;
        let info = self.rough_info(&rel)?;
        Ok((rel, info, false))
    }

    fn storyboard_set(&mut self, defaults: &StoryboardDefaults) -> Result<StoryboardDefaults> {
        let want = config::validate(defaults)?;
        let raw = self.disk.read(PROJECT_FILE)?;
        let file = parse_config(&self.disk, &raw)?;
        let reads_back = |bytes: &Vec<u8>| {
            project_from_yaml(bytes).is_ok_and(|back| {
                let mut a = back.clone();
                let mut b = file.clone();
                let strip_known = |f: &mut super::format::ProjectFile| {
                    if let Some(serde_json::Value::Object(m)) =
                        f.extra.get_mut(config::STORYBOARD_KEY)
                    {
                        m.remove("format");
                        m.remove("first_page_side");
                        m.remove("page_target");
                        if m.is_empty() {
                            f.extra.remove(config::STORYBOARD_KEY);
                        }
                    } else {
                        f.extra.remove(config::STORYBOARD_KEY);
                    }
                };
                strip_known(&mut a);
                strip_known(&mut b);
                a == b && config::read(&back) == Some(want.clone())
            })
        };
        let bytes = config::edit(&raw, &want)
            .filter(reads_back)
            .unwrap_or_else(|| {
                log("kalem.yaml: storyboard lines not editable in place, rewriting the file");
                config::reserialise(&file, &want)
            });
        if bytes != raw {
            self.disk.write(PROJECT_FILE, &bytes)?;
        }
        self.config = parse_config(&self.disk, &bytes)?;
        Ok(config::read(&self.config).unwrap_or(want))
    }

    fn storyboard_prev_chapter_end(&self, doc_id: &str) -> Result<Option<PrevChapterEnd>> {
        self.store.get(doc_id)?;
        let tree = self.store.tree();
        let mut docs: Vec<&BinderNode> = Vec::new();
        collect_manuscript_docs(&tree.manuscript, &mut docs);
        let Some(pos) = docs.iter().position(|n| n.id == doc_id) else {
            return Ok(None);
        };
        let Some(prev) = docs[..pos]
            .iter()
            .rev()
            .find(|n| n.doc_type.as_deref() == Some("comic"))
        else {
            return Ok(None);
        };
        let node = self.store.get(&prev.id)?;
        let entry = node
            .doc()
            .map_err(|_| Error::Invalid(format!("{} is not a doc", prev.id)))?;
        let project_defaults = config::read(&self.config);
        let format = prev
            .comic
            .as_ref()
            .and_then(|c| c.format)
            .or_else(|| project_defaults.as_ref().map(|d| d.format))
            .unwrap_or(ComicFormat::Manga);
        let first_page_side = prev
            .comic
            .as_ref()
            .and_then(|c| c.first_page_side)
            .or_else(|| project_defaults.as_ref().map(|d| d.first_page_side))
            .unwrap_or_else(|| config::default_first_page_side(format));
        let first_folio = prev.comic.as_ref().and_then(|c| c.first_folio).unwrap_or(1);
        let parsed = storyboard::parse(&entry.body, &[]);
        let next = storyboard::chapter_end_next(&parsed, format, first_page_side, first_folio);
        Ok(Some(PrevChapterEnd {
            title: prev.title.clone(),
            side: next.side,
            folio: next.folio,
        }))
    }
}

fn collect_manuscript_docs<'a>(node: &'a BinderNode, out: &mut Vec<&'a BinderNode>) {
    match node.kind {
        NodeKind::Doc => out.push(node),
        NodeKind::Folder => {
            for child in &node.children {
                collect_manuscript_docs(child, out);
            }
        }
    }
}
