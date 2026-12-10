use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read as _;
use std::path::Path;
use std::sync::Mutex;

use kalem_publish_client::errors::PublishApiError;
use kalem_publish_client::patch::build_minimal_ops;
use kalem_publish_client::wire::{
    ManifestAsset, ManifestNodeUpsert, PublishPreflightRequest, ReleaseMode, ScopeKind,
};
use similar::{ChangeTag, TextDiff};
use zeroize::Zeroizing;

use super::config;
use super::engine::{new_client_release_id, ui_error};
use super::http::PublishHttp;
use super::state::{self, LocalPublishState};
use crate::core::export::publish_assets::sanitize_raster_asset;
use crate::core::export::publish_html::{
    AssetCompileCache, CompiledAssetBlob, CompiledChapter, PublishChapterPlan, PublishPlan,
    PublishProjectSnapshot, compile_chapter,
};
use crate::core::fs::StdFs;
use crate::core::publish_model::{
    PublishBookMeta, PublishChapterItem, PublishChapterState, PublishNodeCue, PublishPlanSummary,
    PublishProgressEvent, PublishRunInput, PublishUiError,
};

const BLOB_UPLOAD_CONCURRENCY: usize = 3;

pub(crate) struct CompiledBundle {
    pub(crate) plan: PublishPlan,
    pub(crate) chapters_by_id: HashMap<String, CompiledChapter>,
    pub(crate) blobs: HashMap<String, (String, Vec<u8>)>,
    pub(crate) assets: Vec<ManifestAsset>,
    pub(crate) cover_hash: Option<String>,
    pub(crate) touched_publish_count: u32,
}

pub(crate) fn compute_plan_and_cues_snapshot(
    snap: &PublishProjectSnapshot,
    local_state: Option<&LocalPublishState>,
    book_meta: &PublishBookMeta,
    max_asset_bytes: u64,
) -> (PublishPlanSummary, BTreeMap<String, PublishNodeCue>) {
    let plan = &snap.plan;
    let root = &snap.root;
    let published_ids: HashSet<String> = plan.chapters.iter().map(|c| c.node_id.clone()).collect();
    let mut asset_cache = AssetCompileCache::default();
    let mut all_assets = BTreeMap::new();
    let mut warnings = Vec::new();
    let mut cues = BTreeMap::new();
    let mut chapters = Vec::new();
    let mut next_up_id: Option<String> = None;
    let mut edited_count = 0u32;
    let mut unpublished_count = 0u32;
    let mut live_unchanged_count = 0u32;
    let mut estimated_upload_bytes = 0u64;

    if local_state.is_some() {
        for cid in &plan.comic_node_ids {
            cues.insert(cid.clone(), PublishNodeCue::Studio);
        }
    }

    for ch in &plan.chapters {
        let mut body_refs: Vec<(&str, Option<&str>, &str)> = Vec::new();
        for sid in &ch.scene_ids {
            if let Some((rel_path, body)) = snap.scene_docs.get(sid) {
                body_refs.push((sid.as_str(), Some(rel_path.as_str()), body.as_str()));
            }
        }
        let compiled = match compile_chapter(
            ch,
            &body_refs,
            &published_ids,
            plan,
            &StdFs,
            root,
            max_asset_bytes,
            &mut asset_cache,
            &mut all_assets,
        ) {
            Ok(c) => c,
            Err(e) => {
                warnings.push(e.to_string());
                continue;
            }
        };

        let live_match = local_state.and_then(|s| s.live_nodes.get(&ch.node_id));
        match live_match {
            None => {
                let is_next = next_up_id.is_none();
                if is_next {
                    next_up_id = Some(ch.node_id.clone());
                }
                let ready = matches!(
                    ch.status
                        .as_deref()
                        .map(|s| s.to_ascii_lowercase())
                        .as_deref(),
                    Some("done" | "revised")
                );
                let state_kind = if is_next {
                    PublishChapterState::NextUp
                } else {
                    PublishChapterState::Unpublished
                };
                if is_next && ready {
                    estimated_upload_bytes =
                        estimated_upload_bytes.saturating_add(compiled.html_bytes);
                }
                unpublished_count += 1;
                cues.insert(ch.node_id.clone(), PublishNodeCue::Unpublished);
                chapters.push(PublishChapterItem {
                    node_id: ch.node_id.clone(),
                    parent_id: ch.parent_id.clone(),
                    parent_title: ch.parent_title.clone(),
                    title: ch.title.clone(),
                    slug: ch.slug.clone(),
                    status: ch.status.clone(),
                    word_count: compiled.word_count,
                    state: state_kind,
                    preselected: is_next && ready,
                    diff_summary: None,
                    has_images: compiled.has_images,
                });
            }
            Some(live) => {
                let changed = live.html_sha256.as_deref() != Some(compiled.html_sha256.as_str())
                    || live.title != ch.title
                    || live.parent_id != ch.parent_id
                    || live.sort_order != ch.sort_order
                    || live.slug != ch.slug;
                if changed {
                    edited_count += 1;
                    cues.insert(ch.node_id.clone(), PublishNodeCue::Edited);
                    let diff_summary = summarize_chapter_diff(live, ch, &compiled);
                    chapters.push(PublishChapterItem {
                        node_id: ch.node_id.clone(),
                        parent_id: ch.parent_id.clone(),
                        parent_title: ch.parent_title.clone(),
                        title: ch.title.clone(),
                        slug: ch.slug.clone(),
                        status: ch.status.clone(),
                        word_count: compiled.word_count,
                        state: PublishChapterState::Edited,
                        preselected: false,
                        diff_summary: Some(diff_summary),
                        has_images: compiled.has_images,
                    });
                } else {
                    live_unchanged_count += 1;
                    cues.insert(ch.node_id.clone(), PublishNodeCue::Live);
                    chapters.push(PublishChapterItem {
                        node_id: ch.node_id.clone(),
                        parent_id: ch.parent_id.clone(),
                        parent_title: ch.parent_title.clone(),
                        title: ch.title.clone(),
                        slug: ch.slug.clone(),
                        status: ch.status.clone(),
                        word_count: compiled.word_count,
                        state: PublishChapterState::LiveUnchanged,
                        preselected: false,
                        diff_summary: None,
                        has_images: compiled.has_images,
                    });
                }
            }
        }
    }

    let mut local_cover_hash: Option<String> = None;
    if let Some(cover_rel) = book_meta.cover_path.as_deref() {
        match read_cover_inside_root(&snap.root, cover_rel, max_asset_bytes) {
            Ok(raw) => match sanitize_raster_asset(&raw, max_asset_bytes) {
                Ok(sanitized) => {
                    local_cover_hash = Some(sanitized.sha256);
                }
                Err(err) => warnings.push(format!("Cover image warning: {err}")),
            },
            Err(err) => warnings.push(err.message),
        }
    }

    let metadata_changed = local_state
        .and_then(|s| s.live_metadata.as_ref())
        .is_some_and(|lm| {
            let local_wire = config::to_wire_metadata(book_meta, Some(lm), local_cover_hash);
            local_wire.title != lm.title
                || local_wire.subtitle != lm.subtitle
                || local_wire.author != lm.author
                || local_wire.lang != lm.lang
                || local_wire.blurb != lm.blurb
                || local_wire.kind != lm.kind
                || local_wire.status != lm.status
                || local_wire.tags != lm.tags
                || local_wire.support_links != lm.support_links
                || local_wire.cover_asset_hash != lm.cover_asset_hash
        });

    (
        PublishPlanSummary {
            chapters,
            next_up_id,
            edited_count,
            unpublished_count,
            live_unchanged_count,
            studio_node_count: local_state.map(|s| s.studio_node_count).unwrap_or(0),
            estimated_upload_bytes,
            metadata_changed,
            warnings,
        },
        cues,
    )
}

fn summarize_chapter_diff(
    live: &state::LiveNodeCache,
    ch: &PublishChapterPlan,
    compiled: &CompiledChapter,
) -> String {
    let mut parts = Vec::new();
    if live.title != ch.title {
        parts.push("title edited".to_string());
    }
    if live.asset_hashes != compiled.asset_hashes {
        parts.push("illustrations changed".to_string());
    }
    if let Some(old_text) = live.cached_plain_text.as_deref() {
        let diff = TextDiff::from_words(old_text, &compiled.plain_text);
        let mut added = 0i64;
        let mut removed = 0i64;
        for change in diff.iter_all_changes() {
            let words = change.value().split_whitespace().count() as i64;
            match change.tag() {
                ChangeTag::Insert => added += words,
                ChangeTag::Delete => removed += words,
                ChangeTag::Equal => {}
            }
        }
        let net = added - removed;
        if net > 0 {
            parts.push(format!("+{net} words"));
        } else if net < 0 {
            parts.push(format!("{net} words"));
        } else if added > 0 || removed > 0 {
            parts.push("small phrasing edits".to_string());
        }
    } else {
        let delta = i64::from(compiled.word_count) - i64::from(live.word_count);
        if delta > 0 {
            parts.push(format!("+{delta} words"));
        } else if delta < 0 {
            parts.push(format!("{delta} words"));
        } else if live.html_sha256.as_deref() != Some(compiled.html_sha256.as_str()) {
            parts.push("prose updated".to_string());
        }
    }
    if parts.is_empty() {
        "order updated".to_string()
    } else {
        parts.join(", ")
    }
}

pub(crate) fn extra_node_ids_from_pending(request_json: &str) -> Vec<String> {
    let Ok(req) = serde_json::from_str::<PublishPreflightRequest>(request_json) else {
        return Vec::new();
    };
    req.ops
        .upserts
        .into_iter()
        .filter(|node| node.kind == "chapter")
        .map(|node| node.node_id)
        .collect()
}

pub(crate) fn compile_publish_bundle_snapshot(
    snap: &PublishProjectSnapshot,
    book_meta: &PublishBookMeta,
    local_state: &LocalPublishState,
    input: &PublishRunInput,
    extra_node_ids: &[String],
    max_asset_bytes: u64,
) -> Result<CompiledBundle, PublishUiError> {
    let plan = snap.plan.clone();
    let root = &snap.root;
    let mut publish_set: HashSet<&str> =
        input.publish_node_ids.iter().map(String::as_str).collect();
    for id in extra_node_ids {
        publish_set.insert(id.as_str());
    }
    let remove_set: HashSet<&str> = input.remove_node_ids.iter().map(String::as_str).collect();

    let mut desired_chapter_ids: HashSet<String> = local_state
        .live_nodes
        .values()
        .filter(|n| n.kind == "chapter" && !remove_set.contains(n.node_id.as_str()))
        .map(|n| n.node_id.clone())
        .collect();
    for id in &publish_set {
        if !remove_set.contains(id) {
            desired_chapter_ids.insert((*id).to_string());
        }
    }

    let mut asset_cache = AssetCompileCache::default();
    let mut compiled_assets: BTreeMap<String, CompiledAssetBlob> = BTreeMap::new();
    let mut chapters_by_id = HashMap::new();
    let mut blobs: HashMap<String, (String, Vec<u8>)> = HashMap::new();
    let mut touched_publish_count = 0u32;

    for ch in &plan.chapters {
        if !publish_set.contains(ch.node_id.as_str()) {
            continue;
        }
        let mut body_refs: Vec<(&str, Option<&str>, &str)> = Vec::new();
        for sid in &ch.scene_ids {
            let (rel_path, body) = snap
                .scene_docs
                .get(sid)
                .ok_or_else(|| ui_error("io", "Missing scene content during publish", false))?;
            body_refs.push((sid.as_str(), Some(rel_path.as_str()), body.as_str()));
        }
        let compiled = compile_chapter(
            ch,
            &body_refs,
            &desired_chapter_ids,
            &plan,
            &StdFs,
            root,
            max_asset_bytes,
            &mut asset_cache,
            &mut compiled_assets,
        )
        .map_err(|e| ui_error("disallowed_html", &e.to_string(), false))?;

        blobs.insert(
            compiled.html_sha256.clone(),
            (
                "text/html; charset=utf-8".to_string(),
                compiled.html.as_bytes().to_vec(),
            ),
        );
        chapters_by_id.insert(ch.node_id.clone(), compiled);
        touched_publish_count += 1;
    }

    let mut cover_hash: Option<String> = None;
    if let Some(cover_rel) = book_meta.cover_path.as_deref().filter(|s| !s.is_empty()) {
        let raw = read_cover_inside_root(root, cover_rel, max_asset_bytes)?;
        let clean = sanitize_raster_asset(&raw, max_asset_bytes).map_err(|e| {
            ui_error(
                "disallowed_mime",
                &format!("Cover image refused: {e}"),
                false,
            )
        })?;
        cover_hash = Some(clean.sha256.clone());
        compiled_assets.insert(
            clean.sha256.clone(),
            CompiledAssetBlob {
                manifest: ManifestAsset {
                    hash: clean.sha256.clone(),
                    mime_type: clean.mime_type.to_string(),
                    bytes: clean.bytes.len() as u64,
                    width: clean.width,
                    height: clean.height,
                    alt: format!("{} cover", book_meta.title),
                    purpose: "cover".to_string(),
                },
                bytes: clean.bytes,
            },
        );
    }

    let mut assets = Vec::new();
    for blob in compiled_assets.values() {
        blobs.insert(
            blob.manifest.hash.clone(),
            (blob.manifest.mime_type.clone(), blob.bytes.clone()),
        );
        assets.push(blob.manifest.clone());
    }

    Ok(CompiledBundle {
        plan,
        chapters_by_id,
        blobs,
        assets,
        cover_hash,
        touched_publish_count,
    })
}

pub(crate) fn read_cover_inside_root(
    root: &Path,
    cover_rel: &str,
    max_asset_bytes: u64,
) -> Result<Vec<u8>, PublishUiError> {
    let clean_rel = config::validate_relative_cover_path(cover_rel)
        .map_err(|e| ui_error("invalid", &e.to_string(), false))?;
    let canon_root = std::fs::canonicalize(root)
        .map_err(|e| ui_error("io", &format!("Could not resolve book folder: {e}"), false))?;
    let candidate = root.join(&clean_rel);
    let canon_cover = std::fs::canonicalize(&candidate).map_err(|e| {
        ui_error(
            "invalid",
            &format!("Could not read cover image: {e}"),
            false,
        )
    })?;
    if !canon_cover.starts_with(&canon_root) {
        return Err(ui_error(
            "invalid",
            "Cover image must live inside the book folder.",
            false,
        ));
    }
    let meta = std::fs::metadata(&canon_cover).map_err(|e| {
        ui_error(
            "invalid",
            &format!("Could not read cover image: {e}"),
            false,
        )
    })?;
    if !meta.is_file() {
        return Err(ui_error(
            "invalid",
            "Cover image path is not a file.",
            false,
        ));
    }
    if meta.len() > max_asset_bytes {
        return Err(ui_error(
            "too_large",
            "Cover image exceeds the maximum allowed size.",
            false,
        ));
    }
    let file = std::fs::File::open(&canon_cover).map_err(|e| {
        ui_error(
            "invalid",
            &format!("Could not read cover image: {e}"),
            false,
        )
    })?;
    let mut raw = Vec::new();
    file.take(max_asset_bytes.saturating_add(1))
        .read_to_end(&mut raw)
        .map_err(|e| ui_error("io", &format!("Could not read cover image: {e}"), false))?;
    if (raw.len() as u64) > max_asset_bytes {
        return Err(ui_error(
            "too_large",
            "Cover image exceeds the maximum allowed size.",
            false,
        ));
    }
    Ok(raw)
}

pub(crate) fn build_preflight_request(
    local_state: &LocalPublishState,
    book_meta: &PublishBookMeta,
    bundle: &CompiledBundle,
    input: &PublishRunInput,
    now_ms: i64,
) -> PublishPreflightRequest {
    let remove_set: HashSet<&str> = input.remove_node_ids.iter().map(String::as_str).collect();
    let live_kalem: BTreeMap<String, ManifestNodeUpsert> = local_state
        .live_nodes
        .iter()
        .map(|(k, v)| (k.clone(), v.to_manifest_upsert()))
        .collect();

    let mut desired: BTreeMap<String, ManifestNodeUpsert> = live_kalem
        .iter()
        .filter(|(id, _)| !remove_set.contains(id.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    let mut needed_arcs: HashSet<String> = HashSet::new();
    for ch in &bundle.plan.chapters {
        if let Some(compiled) = bundle.chapters_by_id.get(&ch.node_id) {
            if let Some(pid) = &ch.parent_id {
                needed_arcs.insert(pid.clone());
            }
            let published_at = local_state
                .live_nodes
                .get(&ch.node_id)
                .and_then(|n| n.published_at)
                .or(Some(now_ms));
            desired.insert(
                ch.node_id.clone(),
                ManifestNodeUpsert {
                    node_id: ch.node_id.clone(),
                    parent_id: ch.parent_id.clone(),
                    kind: "chapter".to_string(),
                    slug: ch.slug.clone(),
                    title: ch.title.clone(),
                    sort_order: ch.sort_order,
                    word_count: compiled.word_count,
                    html_sha256: Some(compiled.html_sha256.clone()),
                    html_bytes: Some(compiled.html_bytes),
                    content_kind: None,
                    pages_sha256: None,
                    page_count: None,
                    reading_mode: None,
                    cover_offset: None,
                    published_at,
                    updated_at: now_ms,
                },
            );
        } else if let Some(existing) = desired.get(&ch.node_id)
            && let Some(pid) = &existing.parent_id
        {
            needed_arcs.insert(pid.clone());
        }
    }

    for arc in &bundle.plan.arcs {
        if needed_arcs.contains(&arc.node_id) {
            let published_at = local_state
                .live_nodes
                .get(&arc.node_id)
                .and_then(|n| n.published_at)
                .or(Some(now_ms));
            desired.insert(
                arc.node_id.clone(),
                ManifestNodeUpsert {
                    node_id: arc.node_id.clone(),
                    parent_id: None,
                    kind: "arc".to_string(),
                    slug: arc.slug.clone(),
                    title: arc.title.clone(),
                    sort_order: arc.sort_order,
                    word_count: 0,
                    html_sha256: None,
                    html_bytes: None,
                    content_kind: None,
                    pages_sha256: None,
                    page_count: None,
                    reading_mode: None,
                    cover_offset: None,
                    published_at,
                    updated_at: now_ms,
                },
            );
        }
    }

    let wire_meta = config::to_wire_metadata(
        book_meta,
        local_state.live_metadata.as_ref(),
        bundle.cover_hash.clone(),
    );
    let metadata_changed = local_state.live_metadata.as_ref() != Some(&wire_meta);
    let built = build_minimal_ops(
        local_state.active_release_id.as_deref(),
        &live_kalem,
        &desired,
        metadata_changed,
    );

    let base_release_id = local_state
        .last_commit_release_kalem
        .clone()
        .or_else(|| local_state.active_release_id.clone());

    PublishPreflightRequest {
        client_release_id: new_client_release_id(),
        base_release_id,
        scope_kind: if built.mode == ReleaseMode::Full {
            ScopeKind::Book
        } else {
            built.scope_kind
        },
        mode: built.mode,
        metadata: wire_meta,
        ops: built.ops,
        assets: bundle.assets.clone(),
    }
}

pub(crate) fn upload_missing_blobs(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    site_id: &str,
    release_id: &str,
    missing_hashes: &[String],
    bundle: &CompiledBundle,
    emit: &mut dyn FnMut(PublishProgressEvent),
) -> Result<(), PublishApiError> {
    if missing_hashes.is_empty() {
        return Ok(());
    }
    let total = missing_hashes.len() as u32;
    let mut done = 0u32;
    emit(PublishProgressEvent {
        stage: "uploading".to_string(),
        done,
        total,
        message: None,
    });

    for chunk in missing_hashes.chunks(BLOB_UPLOAD_CONCURRENCY) {
        let first_err: Mutex<Option<PublishApiError>> = Mutex::new(None);
        std::thread::scope(|s| {
            for hash in chunk {
                let Some((mime, bytes)) = bundle.blobs.get(hash) else {
                    let mut g = first_err.lock().unwrap_or_else(|p| p.into_inner());
                    if g.is_none() {
                        *g = Some(PublishApiError::InvalidResponse(format!(
                            "missing local blob payload for {hash}"
                        )));
                    }
                    continue;
                };
                let first_err_ref = &first_err;
                s.spawn(move || {
                    if let Err(err) =
                        http.put_blob_with_retry(token, site_id, release_id, hash, mime, bytes)
                    {
                        let mut g = first_err_ref.lock().unwrap_or_else(|p| p.into_inner());
                        if g.is_none() {
                            *g = Some(err);
                        }
                    }
                });
            }
        });
        if let Some(err) = first_err.into_inner().unwrap_or_else(|p| p.into_inner()) {
            return Err(err);
        }
        done = done.saturating_add(chunk.len() as u32);
        emit(PublishProgressEvent {
            stage: "uploading".to_string(),
            done,
            total,
            message: None,
        });
    }
    Ok(())
}
