use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rand::RngExt;
use tauri::{AppHandle, Emitter, Manager, State};

use super::AppState;
use super::assets::blocking;
use crate::core::events::STORYBOARD_SCAN_PROGRESS;
use crate::core::model::{
    AssetInfo, CombineMode, DrawingExportOptions, DrawingExportResult, DrawingShareResult,
    ExportRoughsResult, PrevChapterEnd, PruneRoughsResult, RefreshApplyResult, RefreshDecision,
    RoughAttachInput, RoughAttached, SketchCreated, SketchReadOutcome, SketchReadResult,
    SketchSaveResult, SpreadSeed, StoryboardDefaults, StoryboardScanProgress, UnusedRoughInfo,
};
use crate::core::project::storyboard::prune::DEFAULT_PRUNE_MIN_AGE_SECS;
use crate::core::storyboard::local_store;
use crate::core::storyboard::safe_io::validate_linked_folder;
use crate::core::storyboard::scan::{RefreshScanPlan, scan_linked_folder};
use crate::core::storyboard::sketch::{SketchAspect, SketchDoc, SketchKind};
use crate::core::storyboard::{self, layout};
use crate::core::{Error, IpcError};

const MAX_HELD_SCANS: usize = 4;

fn storyboard_store_dir(app: &AppHandle) -> Result<PathBuf, Error> {
    let base = app
        .path()
        .app_local_data_dir()
        .map_err(|e| Error::Invalid(format!("app local data dir unavailable: {e}")))?;
    Ok(local_store::store_dir(&base, crate::profile().as_deref()))
}

fn new_scan_id() -> String {
    let bytes: [u8; 8] = rand::rng().random();
    let mut out = String::with_capacity(16);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[tauri::command]
pub fn project_storyboard_set(
    state: State<'_, AppState>,
    defaults: StoryboardDefaults,
) -> Result<StoryboardDefaults, IpcError> {
    state.with_project(|p| p.storyboard_set(&defaults))
}

#[tauri::command]
pub fn storyboard_prev_chapter_end(
    state: State<'_, AppState>,
    doc_id: String,
) -> Result<Option<PrevChapterEnd>, IpcError> {
    state.with_project(|p| p.storyboard_prev_chapter_end(&doc_id))
}

#[tauri::command]
pub async fn storyboard_roughs_list(
    state: State<'_, AppState>,
) -> Result<Vec<AssetInfo>, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.storyboard_roughs_list()).await
}

#[tauri::command]
pub async fn storyboard_attach_rough(
    state: State<'_, AppState>,
    doc_id: String,
    input: RoughAttachInput,
) -> Result<RoughAttached, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.storyboard_attach_rough(&doc_id, input)).await
}

#[tauri::command]
pub async fn storyboard_linked_folder_get(
    app: AppHandle,
    state: State<'_, AppState>,
    doc_id: String,
) -> Result<Option<String>, IpcError> {
    let shared = state.shared()?;
    let store_dir = storyboard_store_dir(&app)?;
    let io_lock = Arc::clone(&state.storyboard_store_io);
    blocking(move || {
        let (project_id, project_root) = shared.storyboard_project_identity();
        let _guard = io_lock.lock().unwrap_or_else(|p| p.into_inner());
        let (_, store) = local_store::load_std(&store_dir, &project_id, &project_root)?;
        Ok(store
            .chapters
            .get(&doc_id)
            .map(|c| c.folder.clone())
            .filter(|f| !f.is_empty()))
    })
    .await
}

#[cfg(desktop)]
#[tauri::command]
pub async fn storyboard_pick_linked_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    doc_id: String,
) -> Result<Option<String>, IpcError> {
    use tauri_plugin_dialog::DialogExt;

    let shared = state.shared()?;
    let store_dir = storyboard_store_dir(&app)?;
    let io_lock = Arc::clone(&state.storyboard_store_io);
    let handle = app.clone();
    blocking(move || {
        let (project_id, project_root) = shared.storyboard_project_identity();
        let picked = handle.dialog().file().blocking_pick_folder();
        let Some(fp) = picked else {
            return Ok(None);
        };
        let path = fp
            .into_path()
            .map_err(|_| Error::Invalid("selected folder is not a local filesystem path".into()))?;
        let canon = validate_linked_folder(&path, &project_root)?;
        let folder_str = canon.to_string_lossy().into_owned();
        let _guard = io_lock.lock().unwrap_or_else(|p| p.into_inner());
        let (store_path, mut store) =
            local_store::load_std(&store_dir, &project_id, &project_root)?;
        let ch = store.chapters.entry(doc_id).or_default();
        if ch.folder != folder_str {
            ch.folder = folder_str.clone();
            ch.records.clear();
        }
        local_store::save_std(&store_dir, &store_path, &store)?;
        Ok(Some(folder_str))
    })
    .await
}

#[cfg(not(desktop))]
#[tauri::command]
pub async fn storyboard_pick_linked_folder(
    _app: AppHandle,
    _state: State<'_, AppState>,
    _doc_id: String,
) -> Result<Option<String>, IpcError> {
    Err(Error::Unavailable("linked rough folders are only available on desktop").into())
}

#[tauri::command]
pub async fn storyboard_clear_linked_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    doc_id: String,
) -> Result<(), IpcError> {
    let shared = state.shared()?;
    let store_dir = storyboard_store_dir(&app)?;
    let io_lock = Arc::clone(&state.storyboard_store_io);
    blocking(move || {
        let (project_id, project_root) = shared.storyboard_project_identity();
        let _guard = io_lock.lock().unwrap_or_else(|p| p.into_inner());
        let (store_path, mut store) =
            local_store::load_std(&store_dir, &project_id, &project_root)?;
        if store.chapters.remove(&doc_id).is_some() {
            local_store::save_std(&store_dir, &store_path, &store)?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn storyboard_scan_linked_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    doc_id: String,
) -> Result<RefreshScanPlan, IpcError> {
    let (shared, open_gen) = state.shared_with_gen()?;
    let store_dir = storyboard_store_dir(&app)?;
    let io_lock = Arc::clone(&state.storyboard_store_io);
    let rt = Arc::clone(&state.storyboard);
    let scan_id = new_scan_id();
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut g = rt.lock().unwrap_or_else(|p| p.into_inner());
        if g.open_gen != open_gen {
            return Err(Error::NoProject.into());
        }
        g.active_cancels
            .insert(scan_id.clone(), Arc::clone(&cancel));
    }
    let handle = app.clone();
    let scan_id_ret = scan_id.clone();
    let rt_cleanup = Arc::clone(&rt);
    let res = blocking(move || {
        let snap = shared.storyboard_scan_snapshot(&doc_id)?;
        let link_state = {
            let _guard = io_lock.lock().unwrap_or_else(|p| p.into_inner());
            let (_, store) =
                local_store::load_std(&store_dir, &snap.project_id, &snap.project_root)?;
            store.chapters.get(&doc_id).cloned()
        };
        let Some(ref ch_state) = link_state else {
            return Err(Error::Invalid(
                "no linked folder configured for this chapter".into(),
            ));
        };
        if ch_state.folder.is_empty() {
            return Err(Error::Invalid(
                "no linked folder configured for this chapter".into(),
            ));
        }
        let folder = validate_linked_folder(&PathBuf::from(&ch_state.folder), &snap.project_root)?;
        let parsed = storyboard::parse(&snap.body, &[]);
        let spread_layout = layout(
            &parsed,
            snap.format,
            snap.first_page_side,
            snap.first_folio,
            None,
        );
        let (plan, held) = scan_linked_folder(
            scan_id.clone(),
            open_gen,
            &doc_id,
            &snap.doc_path,
            &folder,
            &parsed,
            &spread_layout,
            Some(ch_state),
            &snap.existing_roughs,
            &cancel,
            |done, total| {
                let _ = handle.emit(
                    STORYBOARD_SCAN_PROGRESS,
                    StoryboardScanProgress {
                        scan_id: scan_id.clone(),
                        doc_id: doc_id.clone(),
                        done: done as u32,
                        total: total as u32,
                    },
                );
            },
        )?;
        let mut g = rt.lock().unwrap_or_else(|p| p.into_inner());
        g.active_cancels.remove(&scan_id);
        if g.open_gen != open_gen {
            return Err(Error::Invalid("project changed during scan".into()));
        }
        if g.scans.len() >= MAX_HELD_SCANS
            && let Some(oldest) = g
                .scans
                .iter()
                .min_by_key(|(_, (seq, _))| *seq)
                .map(|(k, _)| k.clone())
        {
            g.scans.remove(&oldest);
        }
        g.scan_seq = g.scan_seq.wrapping_add(1);
        let seq = g.scan_seq;
        g.scans.insert(scan_id, (seq, held));
        Ok(plan)
    })
    .await;

    if res.is_err() {
        let mut g = rt_cleanup.lock().unwrap_or_else(|p| p.into_inner());
        g.active_cancels.remove(&scan_id_ret);
    }
    res
}

#[tauri::command]
pub fn storyboard_scan_cancel(state: State<'_, AppState>, scan_id: String) -> Result<(), IpcError> {
    let g = state.storyboard.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(flag) = g.active_cancels.get(&scan_id) {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub async fn storyboard_apply_refresh(
    state: State<'_, AppState>,
    doc_id: String,
    scan_id: String,
    decisions: Vec<RefreshDecision>,
) -> Result<RefreshApplyResult, IpcError> {
    let (shared, open_gen) = state.shared_with_gen()?;
    let held = {
        let g = state.storyboard.lock().unwrap_or_else(|p| p.into_inner());
        g.scans
            .get(&scan_id)
            .map(|(_, s)| s)
            .filter(|s| s.open_gen == open_gen && s.doc_id == doc_id)
            .cloned()
            .ok_or_else(|| Error::Invalid("scan result expired; run Refresh roughs again".into()))?
    };
    blocking(move || shared.storyboard_apply_refresh(&doc_id, &held, &decisions, open_gen)).await
}

#[tauri::command]
pub async fn storyboard_commit_refresh(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
) -> Result<(), IpcError> {
    let (shared, open_gen) = state.shared_with_gen()?;
    let store_dir = storyboard_store_dir(&app)?;
    let io_lock = Arc::clone(&state.storyboard_store_io);
    blocking(move || {
        let _guard = io_lock.lock().unwrap_or_else(|p| p.into_inner());
        shared.storyboard_commit_refresh(&token, open_gen, &store_dir)
    })
    .await
}

#[tauri::command]
pub async fn storyboard_unused_roughs(
    state: State<'_, AppState>,
    exclude: Vec<String>,
) -> Result<Vec<UnusedRoughInfo>, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.storyboard_unused_roughs(&exclude, DEFAULT_PRUNE_MIN_AGE_SECS)).await
}

#[tauri::command]
pub async fn storyboard_prune_unused_roughs(
    state: State<'_, AppState>,
    paths: Vec<String>,
    exclude: Vec<String>,
) -> Result<PruneRoughsResult, IpcError> {
    let shared = state.shared()?;
    blocking(move || {
        shared.storyboard_prune_unused_roughs(&paths, &exclude, DEFAULT_PRUNE_MIN_AGE_SECS)
    })
    .await
}

#[tauri::command]
pub async fn storyboard_sheet_save(
    state: State<'_, AppState>,
    doc_id: String,
    mode: storyboard::SheetMode,
    include_sfx: Option<bool>,
    out_path: String,
) -> Result<String, IpcError> {
    let shared = state.shared()?;
    let with_sfx = include_sfx.unwrap_or(false);
    blocking(move || {
        shared.storyboard_sheet_save(&doc_id, mode, with_sfx, &PathBuf::from(out_path))
    })
    .await
}

#[tauri::command]
pub async fn comic_export_pdf(
    state: State<'_, AppState>,
    doc_id: String,
    options: crate::core::model::ComicPdfOptions,
    out_path: String,
) -> Result<crate::core::model::ComicPdfResult, IpcError> {
    #[cfg(not(desktop))]
    {
        let _ = (state, doc_id, options, out_path);
        Err(Error::Unavailable("Comic PDF export is only available on desktop").into())
    }
    #[cfg(desktop)]
    {
        let shared = state.shared()?;
        blocking(move || {
            let fonts = crate::core::export::pdf::system_fonts();
            shared.comic_export_pdf(&doc_id, &options, &PathBuf::from(out_path), fonts)
        })
        .await
    }
}

#[tauri::command]
pub async fn storyboard_sketch_read(
    state: State<'_, AppState>,
    rel_path: String,
) -> Result<SketchReadOutcome, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.storyboard_sketch_read(&rel_path)).await
}

#[tauri::command]
pub async fn storyboard_sketch_create(
    state: State<'_, AppState>,
    kind: SketchKind,
    aspect: SketchAspect,
    underlay: Option<String>,
    seed_from: Option<SpreadSeed>,
    clone_from: Option<String>,
) -> Result<SketchCreated, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.storyboard_sketch_create(kind, aspect, underlay, seed_from, clone_from))
        .await
}

#[tauri::command]
pub async fn storyboard_sketch_save(
    state: State<'_, AppState>,
    rel_path: String,
    sketch: SketchDoc,
    expected_hash: String,
) -> Result<SketchSaveResult, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.storyboard_sketch_save(&rel_path, sketch, &expected_hash)).await
}

#[tauri::command]
pub async fn storyboard_sketch_keep_recovery(
    state: State<'_, AppState>,
    rel_path: String,
    local_sketch: SketchDoc,
) -> Result<String, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.storyboard_sketch_keep_recovery(&rel_path, local_sketch)).await
}

#[tauri::command]
pub async fn storyboard_sketch_combine(
    state: State<'_, AppState>,
    rel_path: String,
    conflict_id: String,
    revision: Option<String>,
    mode: CombineMode,
    local_sketch: Option<SketchDoc>,
) -> Result<SketchReadResult, IpcError> {
    let shared = state.shared()?;
    blocking(move || {
        shared.storyboard_sketch_combine(
            &rel_path,
            &conflict_id,
            revision.as_deref(),
            mode,
            local_sketch,
        )
    })
    .await
}

#[tauri::command]
pub async fn storyboard_sketch_resolve_live(
    state: State<'_, AppState>,
    rel_path: String,
    local_sketch: SketchDoc,
    disk_hash: String,
    mode: CombineMode,
) -> Result<SketchReadResult, IpcError> {
    let shared = state.shared()?;
    blocking(move || {
        shared.storyboard_sketch_resolve_live(&rel_path, local_sketch, &disk_hash, mode)
    })
    .await
}

#[tauri::command]
pub async fn storyboard_sketch_combine_recovery(
    state: State<'_, AppState>,
    rel_path: String,
    recovery_name: String,
    local_sketch: Option<SketchDoc>,
) -> Result<SketchReadResult, IpcError> {
    let shared = state.shared()?;
    blocking(move || {
        shared.storyboard_sketch_combine_recovery(&rel_path, &recovery_name, local_sketch)
    })
    .await
}

#[cfg(desktop)]
#[tauri::command]
pub async fn storyboard_export_roughs_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    doc_id: String,
    include_underlay: bool,
) -> Result<Option<ExportRoughsResult>, IpcError> {
    use tauri_plugin_dialog::DialogExt;

    let shared = state.shared()?;
    let handle = app.clone();
    blocking(move || {
        let picked = handle.dialog().file().blocking_pick_folder();
        let Some(fp) = picked else {
            return Ok(None);
        };
        let path = fp
            .into_path()
            .map_err(|_| Error::Invalid("selected folder is not a local filesystem path".into()))?;
        shared
            .storyboard_export_roughs_to_parent(&doc_id, &path, include_underlay)
            .map(Some)
    })
    .await
}

#[cfg(not(desktop))]
#[tauri::command]
pub async fn storyboard_export_roughs_folder(
    _app: AppHandle,
    _state: State<'_, AppState>,
    _doc_id: String,
    _include_underlay: bool,
) -> Result<Option<ExportRoughsResult>, IpcError> {
    Err(Error::Unavailable("exporting roughs to a folder is only available on desktop").into())
}

#[cfg(desktop)]
#[tauri::command]
pub async fn storyboard_export_drawing_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    doc_id: String,
    options: DrawingExportOptions,
    lang: Option<String>,
) -> Result<Option<DrawingExportResult>, IpcError> {
    use tauri_plugin_dialog::DialogExt;

    let shared = state.shared()?;
    let store_dir = storyboard_store_dir(&app).ok();
    let io_lock = Arc::clone(&state.storyboard_store_io);
    let handle = app.clone();
    blocking(move || {
        let mut picker = handle.dialog().file();
        if let Some(ref sdir) = store_dir {
            let (project_id, project_root) = shared.storyboard_project_identity();
            let linked = {
                let _guard = io_lock.lock().unwrap_or_else(|p| p.into_inner());
                local_store::load_std(sdir, &project_id, &project_root)
                    .ok()
                    .and_then(|(_, store)| store.chapters.get(&doc_id).map(|c| c.folder.clone()))
                    .filter(|f| !f.is_empty())
            };
            if let Some(dir_str) = linked {
                let dir = PathBuf::from(dir_str);
                if dir.is_dir() {
                    picker = picker.set_directory(&dir);
                }
            }
        }
        let picked = picker.blocking_pick_folder();
        let Some(fp) = picked else {
            return Ok(None);
        };
        let path = fp
            .into_path()
            .map_err(|_| Error::Invalid("selected folder is not a local filesystem path".into()))?;
        shared
            .storyboard_export_drawing_to_parent(&doc_id, &path, &options, lang.as_deref())
            .map(Some)
    })
    .await
}

#[cfg(not(desktop))]
#[tauri::command]
pub async fn storyboard_export_drawing_folder(
    _app: AppHandle,
    _state: State<'_, AppState>,
    _doc_id: String,
    _options: DrawingExportOptions,
    _lang: Option<String>,
) -> Result<Option<DrawingExportResult>, IpcError> {
    Err(Error::Unavailable("exporting drawing folders is only available on desktop").into())
}

#[cfg(desktop)]
#[tauri::command]
pub async fn storyboard_export_drawing_page(
    state: State<'_, AppState>,
    doc_id: String,
    block_index: u32,
    options: DrawingExportOptions,
    out_path: String,
) -> Result<DrawingExportResult, IpcError> {
    let shared = state.shared()?;
    blocking(move || {
        shared.storyboard_export_drawing_page(
            &doc_id,
            block_index,
            &options,
            &PathBuf::from(out_path),
        )
    })
    .await
}

#[cfg(not(desktop))]
#[tauri::command]
pub async fn storyboard_export_drawing_page(
    _state: State<'_, AppState>,
    _doc_id: String,
    _block_index: u32,
    _options: DrawingExportOptions,
    _out_path: String,
) -> Result<DrawingExportResult, IpcError> {
    Err(Error::Unavailable("exporting a page to disk is only available on desktop").into())
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn storyboard_share_drawing_page(
    app: AppHandle,
    state: State<'_, AppState>,
    doc_id: String,
    block_index: u32,
    options: DrawingExportOptions,
) -> Result<DrawingShareResult, IpcError> {
    use crate::core::model::DrawingExportFormat;
    use crate::core::project::storyboard::export::prepare_android_share_file;

    let shared = state.shared()?;
    let handle = app.clone();
    blocking(move || {
        let (file_name, bytes, clamped_to_screen) =
            shared.storyboard_render_drawing_page_bytes(&doc_id, block_index, &options, true)?;
        let cache_root = handle
            .path()
            .app_cache_dir()
            .map_err(|e| Error::Invalid(format!("app cache dir unavailable: {e}")))?;
        let share_path = prepare_android_share_file(&cache_root, &file_name, &bytes)?;
        let path_str = share_path.to_string_lossy().into_owned();
        let mime = match options.format {
            DrawingExportFormat::Psd => "image/vnd.adobe.photoshop",
            DrawingExportFormat::Png => "image/png",
        };
        crate::mobile::share_file(&path_str, mime, &file_name).map_err(Error::Invalid)?;
        Ok(DrawingShareResult {
            file_name,
            bytes: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
            clamped_to_screen,
        })
    })
    .await
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn storyboard_share_drawing_page(
    _app: AppHandle,
    _state: State<'_, AppState>,
    _doc_id: String,
    _block_index: u32,
    _options: DrawingExportOptions,
) -> Result<DrawingShareResult, IpcError> {
    Err(Error::Unavailable("sharing a page is only available on Android").into())
}
