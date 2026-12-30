use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, State};

use super::AppState;
use crate::core::error::ErrorKind;
use crate::core::model::{
    ProjectInfo, SeriesBookLink, SeriesBookStatus, SeriesCodexDetail, SeriesCodexSnapshot,
    SeriesCreateBookRequest, SeriesCreateBookResult, SeriesMutationResult, SeriesOverview,
    SeriesPullRequest, SeriesPullResult, SeriesRelocateResult, SeriesReorderEntry, SeriesSummary,
    SeriesTimelineSnapshot,
};
use crate::core::series::create::{create_series_book_staged, make_link};
use crate::core::series::pull::pull_codex_entry_guarded;
use crate::core::series::registry::{
    canonical_path_string, load_registry, same_book_path, save_registry,
};
use crate::core::series::scan::{
    inspect_book_dir, read_codex_detail_shared, scan_codex_shared, scan_overview_shared,
    scan_timeline_shared, summarize_series, summarize_series_shared,
};
use crate::core::{Error, IpcError};

fn registry_path(app: &AppHandle) -> Result<PathBuf, IpcError> {
    let dir = app.path().app_data_dir().map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("the app data folder is unknown: {e}"),
    })?;
    let name = match crate::profile() {
        Some(p) => format!("series-{p}.json"),
        None => "series.json".into(),
    };
    Ok(dir.join(name))
}

fn require_instance(expected: Option<&str>) -> Result<&str, IpcError> {
    expected
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| IpcError {
            kind: ErrorKind::Invalid,
            message: "missing_expected_instance".into(),
        })
}

#[tauri::command]
pub async fn series_list(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<SeriesSummary>, IpcError> {
    let path = registry_path(&app)?;
    let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
    let reg = load_registry(&path)?;
    let open_shared = state.lock().as_ref().map(|p| p.shared());
    Ok(reg
        .series
        .iter()
        .map(|s| summarize_series_shared(s, open_shared.as_ref()))
        .collect())
}

#[tauri::command]
pub async fn series_overview(
    app: AppHandle,
    state: State<'_, AppState>,
    series_id: String,
) -> Result<SeriesOverview, IpcError> {
    let path = registry_path(&app)?;
    let record = {
        let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
        let reg = load_registry(&path)?;
        reg.find(&series_id)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("series {series_id}")))?
    };
    let open_shared = state.lock().as_ref().map(|p| p.shared());
    let mut cache = state.series_cache.lock().unwrap_or_else(|p| p.into_inner());
    Ok(scan_overview_shared(
        &record,
        open_shared.as_ref(),
        &mut cache,
    ))
}

#[tauri::command]
pub async fn series_codex(
    app: AppHandle,
    state: State<'_, AppState>,
    series_id: String,
) -> Result<SeriesCodexSnapshot, IpcError> {
    let path = registry_path(&app)?;
    let record = {
        let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
        let reg = load_registry(&path)?;
        reg.find(&series_id)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("series {series_id}")))?
    };
    let open_shared = state.lock().as_ref().map(|p| p.shared());
    Ok(scan_codex_shared(&record, open_shared.as_ref()))
}

#[tauri::command]
pub async fn series_codex_read(
    app: AppHandle,
    state: State<'_, AppState>,
    series_id: String,
    project_id: String,
    entry_id: String,
) -> Result<SeriesCodexDetail, IpcError> {
    let path = registry_path(&app)?;
    let record = {
        let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
        let reg = load_registry(&path)?;
        reg.find(&series_id)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("series {series_id}")))?
    };
    let open_shared = state.lock().as_ref().map(|p| p.shared());
    Ok(read_codex_detail_shared(
        &record,
        &project_id,
        &entry_id,
        open_shared.as_ref(),
    )?)
}

#[tauri::command]
pub async fn series_timeline(
    app: AppHandle,
    state: State<'_, AppState>,
    series_id: String,
) -> Result<SeriesTimelineSnapshot, IpcError> {
    let path = registry_path(&app)?;
    let record = {
        let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
        let reg = load_registry(&path)?;
        reg.find(&series_id)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("series {series_id}")))?
    };
    let open_shared = state.lock().as_ref().map(|p| p.shared());
    Ok(scan_timeline_shared(&record, open_shared.as_ref()))
}

#[tauri::command]
pub async fn series_create(
    app: AppHandle,
    state: State<'_, AppState>,
    expected_instance: Option<String>,
    title: String,
    include_open_book: bool,
    book_number: Option<String>,
) -> Result<SeriesMutationResult, IpcError> {
    let path = registry_path(&app)?;
    let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
    let mut reg = load_registry(&path)?;
    let mut proj_guard = state.lock();

    let (adopt_id, first_book) = if include_open_book {
        let exp = require_instance(expected_instance.as_deref())?;
        let proj = proj_guard
            .as_ref()
            .ok_or_else(|| Error::Invalid("no open project".into()))?;
        let snap = proj.snapshot()?;
        if snap.open.as_ref().map(|o| o.instance.as_str()) != Some(exp) {
            return Err(Error::Conflict("project_changed".into()).into());
        }
        let adopt = snap
            .project
            .series_id
            .clone()
            .filter(|sid| reg.find(sid).is_none());
        let link = SeriesBookLink {
            project_id: snap.project.id.clone(),
            path: canonical_path_string(Path::new(&snap.project.root)),
            book_number: book_number.clone(),
            last_known_title: snap.project.title.clone(),
        };
        (adopt, Some(link))
    } else {
        (None, None)
    };

    let created = reg
        .create_series(&title, adopt_id.as_deref(), first_book)?
        .clone();
    save_registry(&path, &reg)?;

    let mut book_meta_sync_needed = false;
    let mut updated_project = None;
    if include_open_book && let Some(proj) = proj_guard.as_mut() {
        let num = created.books.first().and_then(|b| b.book_number.as_deref());
        let res = proj.series_meta_set(Some(&created.title), num, Some(&created.id));
        match res {
            Ok(info) => updated_project = Some(info),
            Err(_) => book_meta_sync_needed = true,
        }
    }
    state
        .series_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clear();
    let summary = summarize_series(&created, proj_guard.as_ref());
    Ok(SeriesMutationResult {
        series: summary,
        book_meta_sync_needed,
        project: updated_project,
    })
}

#[tauri::command]
pub async fn series_rename(
    app: AppHandle,
    state: State<'_, AppState>,
    expected_instance: Option<String>,
    series_id: String,
    title: String,
) -> Result<SeriesMutationResult, IpcError> {
    let path = registry_path(&app)?;
    let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
    let mut reg = load_registry(&path)?;
    let mut proj_guard = state.lock();

    let open_link = if let Some(proj) = proj_guard.as_ref() {
        let snap = proj.snapshot()?;
        reg.find(&series_id).and_then(|s| {
            s.books
                .iter()
                .find(|b| {
                    b.project_id == snap.project.id && same_book_path(&b.path, &snap.project.root)
                })
                .map(|b| {
                    (
                        snap.open.as_ref().map(|o| o.instance.clone()),
                        b.book_number.clone(),
                    )
                })
        })
    } else {
        None
    };

    if let Some((inst, _)) = &open_link {
        let exp = require_instance(expected_instance.as_deref())?;
        if inst.as_deref() != Some(exp) {
            return Err(Error::Conflict("project_changed".into()).into());
        }
    }

    let updated = reg.rename_series(&series_id, &title)?.clone();
    save_registry(&path, &reg)?;

    let mut book_meta_sync_needed = false;
    let mut updated_project = None;
    if let Some((_, num)) = open_link
        && let Some(proj) = proj_guard.as_mut()
    {
        let res = proj.series_meta_set(Some(&updated.title), num.as_deref(), Some(&updated.id));
        match res {
            Ok(info) => updated_project = Some(info),
            Err(_) => book_meta_sync_needed = true,
        }
    }
    state
        .series_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clear();
    let summary = summarize_series(&updated, proj_guard.as_ref());
    Ok(SeriesMutationResult {
        series: summary,
        book_meta_sync_needed,
        project: updated_project,
    })
}

#[tauri::command]
pub async fn series_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    series_id: String,
) -> Result<(), IpcError> {
    let path = registry_path(&app)?;
    let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
    let mut reg = load_registry(&path)?;
    reg.delete_series(&series_id)?;
    save_registry(&path, &reg)?;
    state
        .series_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clear();
    Ok(())
}

#[tauri::command]
pub async fn series_link_book(
    app: AppHandle,
    state: State<'_, AppState>,
    expected_instance: Option<String>,
    series_id: String,
    book_path: String,
    book_number: Option<String>,
) -> Result<SeriesMutationResult, IpcError> {
    let path = registry_path(&app)?;
    let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
    let mut reg = load_registry(&path)?;
    let mut proj_guard = state.lock();

    let insp = inspect_book_dir(Path::new(&book_path), None, "");
    if insp.status != SeriesBookStatus::Available {
        return Err(Error::NotAProject(PathBuf::from(&book_path)).into());
    }
    let canon = insp.canonical_root.expect("available");
    let pid = insp.found_id.expect("available");
    let canon_str = canon.to_string_lossy().into_owned();

    let is_open = if let Some(proj) = proj_guard.as_ref() {
        let snap = proj.snapshot()?;
        if snap.project.id == pid && same_book_path(&snap.project.root, &canon_str) {
            let exp = require_instance(expected_instance.as_deref())?;
            if snap.open.as_ref().map(|o| o.instance.as_str()) != Some(exp) {
                return Err(Error::Conflict("project_changed".into()).into());
            }
            true
        } else {
            false
        }
    } else {
        false
    };

    let link = SeriesBookLink {
        project_id: pid,
        path: canon_str,
        book_number: book_number.clone(),
        last_known_title: insp.title,
    };
    let updated = reg.link_book(&series_id, link)?.clone();
    save_registry(&path, &reg)?;

    let mut book_meta_sync_needed = false;
    let mut updated_project = None;
    if is_open && let Some(proj) = proj_guard.as_mut() {
        let num = updated.books.last().and_then(|b| b.book_number.as_deref());
        let res = proj.series_meta_set(Some(&updated.title), num, Some(&updated.id));
        match res {
            Ok(info) => updated_project = Some(info),
            Err(_) => book_meta_sync_needed = true,
        }
    }
    state
        .series_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clear();
    let summary = summarize_series(&updated, proj_guard.as_ref());
    Ok(SeriesMutationResult {
        series: summary,
        book_meta_sync_needed,
        project: updated_project,
    })
}

#[tauri::command]
pub async fn series_unlink_book(
    app: AppHandle,
    state: State<'_, AppState>,
    series_id: String,
    project_id: String,
) -> Result<SeriesSummary, IpcError> {
    let path = registry_path(&app)?;
    let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
    let mut reg = load_registry(&path)?;
    let updated = reg.unlink_book(&series_id, &project_id)?.clone();
    save_registry(&path, &reg)?;
    state
        .series_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clear();
    let proj_guard = state.lock();
    Ok(summarize_series(&updated, proj_guard.as_ref()))
}

#[tauri::command]
pub async fn series_reorder_books(
    app: AppHandle,
    state: State<'_, AppState>,
    expected_instance: Option<String>,
    series_id: String,
    ordered_books: Vec<SeriesReorderEntry>,
) -> Result<SeriesMutationResult, IpcError> {
    let path = registry_path(&app)?;
    let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
    let mut reg = load_registry(&path)?;
    let mut proj_guard = state.lock();

    let open_match = if let Some(proj) = proj_guard.as_ref() {
        let snap = proj.snapshot()?;
        reg.find(&series_id).and_then(|s| {
            s.books
                .iter()
                .find(|b| {
                    b.project_id == snap.project.id && same_book_path(&b.path, &snap.project.root)
                })
                .map(|_| {
                    (
                        snap.project.id.clone(),
                        snap.open.as_ref().map(|o| o.instance.clone()),
                    )
                })
        })
    } else {
        None
    };

    if let Some((_, ref inst)) = open_match {
        let exp = require_instance(expected_instance.as_deref())?;
        if inst.as_deref() != Some(exp) {
            return Err(Error::Conflict("project_changed".into()).into());
        }
    }

    let updated = reg.reorder_books(&series_id, &ordered_books)?.clone();
    save_registry(&path, &reg)?;

    let mut book_meta_sync_needed = false;
    let mut updated_project = None;
    if let Some((pid, _)) = open_match
        && let Some(proj) = proj_guard.as_mut()
    {
        let num = updated
            .books
            .iter()
            .find(|b| b.project_id == pid)
            .and_then(|b| b.book_number.as_deref());
        let res = proj.series_meta_set(Some(&updated.title), num, Some(&updated.id));
        match res {
            Ok(info) => updated_project = Some(info),
            Err(_) => book_meta_sync_needed = true,
        }
    }
    state
        .series_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clear();
    let summary = summarize_series(&updated, proj_guard.as_ref());
    Ok(SeriesMutationResult {
        series: summary,
        book_meta_sync_needed,
        project: updated_project,
    })
}

#[tauri::command]
pub async fn series_relocate_book(
    app: AppHandle,
    state: State<'_, AppState>,
    series_id: String,
    project_id: String,
    new_path: String,
    accept_new_id: bool,
) -> Result<SeriesRelocateResult, IpcError> {
    let path = registry_path(&app)?;
    let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
    let mut reg = load_registry(&path)?;
    let proj_guard = state.lock();

    let insp = inspect_book_dir(Path::new(&new_path), Some(&project_id), "");
    match insp.status {
        SeriesBookStatus::Available => {
            let canon = insp.canonical_root.expect("available");
            let canon_str = canon.to_string_lossy().into_owned();
            let rec = reg
                .find_mut(&series_id)
                .ok_or_else(|| Error::NotFound(format!("series {series_id}")))?;
            let book = rec
                .books
                .iter_mut()
                .find(|b| b.project_id == project_id)
                .ok_or_else(|| Error::NotFound(format!("book {project_id}")))?;
            book.path = canon_str;
            book.last_known_title = insp.title;
            let updated = rec.clone();
            save_registry(&path, &reg)?;
            state
                .series_cache
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clear();
            Ok(SeriesRelocateResult::Relocated {
                series: summarize_series(&updated, proj_guard.as_ref()),
                book_meta_sync_needed: false,
            })
        }
        SeriesBookStatus::IdMismatch => {
            let found_id = insp.found_id.unwrap_or_default();
            if !accept_new_id {
                return Ok(SeriesRelocateResult::IdMismatch {
                    found_id,
                    found_title: insp.title,
                });
            }
            let canon = insp.canonical_root.expect("id mismatch has root");
            let canon_str = canon.to_string_lossy().into_owned();
            for s in &reg.series {
                for b in &s.books {
                    if b.project_id == found_id
                        && !(s.id == series_id && b.project_id == project_id)
                    {
                        return Err(Error::Conflict("duplicate_project_id".into()).into());
                    }
                }
            }
            let rec = reg
                .find_mut(&series_id)
                .ok_or_else(|| Error::NotFound(format!("series {series_id}")))?;
            let book = rec
                .books
                .iter_mut()
                .find(|b| b.project_id == project_id)
                .ok_or_else(|| Error::NotFound(format!("book {project_id}")))?;
            book.project_id = found_id;
            book.path = canon_str;
            book.last_known_title = insp.title;
            let updated = rec.clone();
            save_registry(&path, &reg)?;
            state
                .series_cache
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clear();
            Ok(SeriesRelocateResult::Relocated {
                series: summarize_series(&updated, proj_guard.as_ref()),
                book_meta_sync_needed: false,
            })
        }
        SeriesBookStatus::Missing | SeriesBookStatus::Unreadable => {
            Err(Error::NotAProject(PathBuf::from(&new_path)).into())
        }
    }
}

#[tauri::command]
pub async fn series_sync_open_book_meta(
    app: AppHandle,
    state: State<'_, AppState>,
    expected_instance: String,
    series_id: String,
) -> Result<ProjectInfo, IpcError> {
    let path = registry_path(&app)?;
    let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
    let reg = load_registry(&path)?;
    let rec = reg
        .find(&series_id)
        .ok_or_else(|| Error::NotFound(format!("series {series_id}")))?;
    let mut proj_guard = state.lock();
    let proj = proj_guard
        .as_mut()
        .ok_or_else(|| Error::Invalid("no open project".into()))?;
    let snap = proj.snapshot()?;
    if snap.open.as_ref().map(|o| o.instance.as_str()) != Some(expected_instance.as_str()) {
        return Err(Error::Conflict("project_changed".into()).into());
    }
    let link = rec
        .books
        .iter()
        .find(|b| b.project_id == snap.project.id && same_book_path(&b.path, &snap.project.root))
        .ok_or_else(|| Error::NotFound("open book is not in this series".into()))?;
    let info =
        proj.series_meta_set(Some(&rec.title), link.book_number.as_deref(), Some(&rec.id))?;
    state
        .series_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clear();
    Ok(info)
}

#[tauri::command]
pub async fn series_pull_codex_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    req: SeriesPullRequest,
) -> Result<SeriesPullResult, IpcError> {
    let path = registry_path(&app)?;
    let record = {
        let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
        let reg = load_registry(&path)?;
        reg.find(&req.series_id)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("series {}", req.series_id)))?
    };
    let (shared, open_gen) = state.shared_with_gen()?;
    let open_gen_atomic = std::sync::Arc::clone(&state.open_gen_atomic);
    let shared_check = std::sync::Arc::clone(&shared);
    let is_authorized = move || {
        open_gen_atomic.load(std::sync::atomic::Ordering::SeqCst) == open_gen
            && shared_check.is_open()
    };
    let res = pull_codex_entry_guarded(&shared, &record, &req, &is_authorized)?;
    state
        .series_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clear();
    Ok(res)
}

#[tauri::command]
pub async fn series_create_book(
    app: AppHandle,
    state: State<'_, AppState>,
    req: SeriesCreateBookRequest,
) -> Result<SeriesCreateBookResult, IpcError> {
    let reg_path = registry_path(&app)?;
    let record = {
        let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
        let reg = load_registry(&reg_path)?;
        let rec = reg
            .find(&req.series_id)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("series {}", req.series_id)))?;
        if rec.books.len() >= crate::core::series::registry::MAX_BOOKS_PER_SERIES {
            return Err(Error::Invalid("series_books_limit_reached".into()).into());
        }
        rec
    };

    #[cfg(target_os = "android")]
    let dest = {
        let name = Path::new(&req.dest_path);
        if name.file_name() != Some(name.as_os_str()) {
            return Err(IpcError {
                kind: ErrorKind::Invalid,
                message: "the project folder must be a single name".into(),
            });
        }
        app.path()
            .app_local_data_dir()
            .map_err(|e| IpcError {
                kind: ErrorKind::Io,
                message: format!("the app data folder is unknown: {e}"),
            })?
            .join("projects")
            .join(name)
    };
    #[cfg(not(target_os = "android"))]
    let dest = PathBuf::from(&req.dest_path);

    let _reservation = state.lifecycle.try_reserve(&dest)?;
    let staged = create_series_book_staged(&record, &req, &dest)?;
    let published_path = staged.path.to_string_lossy().into_owned();
    let link = make_link(
        staged.project_id.clone(),
        &staged.path,
        req.book_number.clone(),
        req.title.trim().to_string(),
    );

    let reg_res = {
        let _io = state.series_io.lock().unwrap_or_else(|p| p.into_inner());
        load_registry(&reg_path).and_then(|mut reg| {
            let updated = reg.link_book(&req.series_id, link)?.clone();
            save_registry(&reg_path, &reg)?;
            Ok(updated)
        })
    };
    state
        .series_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clear();

    match reg_res {
        Ok(updated) => {
            let proj_guard = state.lock();
            Ok(SeriesCreateBookResult {
                path: published_path,
                project_id: staged.project_id,
                registered: true,
                seeded_entries: staged.seeded_entries,
                portraits_skipped: staged.portraits_skipped,
                seed_truncated: staged.seed_truncated,
                series: Some(summarize_series(&updated, proj_guard.as_ref())),
            })
        }
        Err(_) => Ok(SeriesCreateBookResult {
            path: published_path,
            project_id: staged.project_id,
            registered: false,
            seeded_entries: staged.seeded_entries,
            portraits_skipped: staged.portraits_skipped,
            seed_truncated: staged.seed_truncated,
            series: None,
        }),
    }
}
