use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_store::{Store, StoreExt};

use super::AppState;
use crate::core::error::ErrorKind;
use crate::core::fs::{ProjectFs, StdFs};
use crate::core::model::{
    AppCapabilities, BackupExportResult, BackupImportResult, OpenProgress, ProjectSnapshot,
    ProjectTemplate, RecentProject,
};
use crate::core::project::format::PROJECT_FILE;
use crate::core::project::{HistoryConfig, Project};
use crate::core::watch::CoreEvent;
use crate::core::{IpcError, events, guide, log, recent, warm};

const RECENT_KEY: &str = "projects";
const REOPEN_KEY: &str = "reopen";
static RECENT_WRITE: Mutex<()> = Mutex::new(());

fn recent_store() -> String {
    match crate::profile() {
        Some(p) => format!("recent-{p}.json"),
        None => "recent.json".into(),
    }
}

#[tauri::command]
pub async fn project_create(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    title: String,
    template: Option<ProjectTemplate>,
    lang: Option<String>,
) -> Result<ProjectSnapshot, IpcError> {
    super::history::refresh_sync_roots();
    #[cfg(target_os = "android")]
    let path = {
        let name = Path::new(&path);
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
    let _reservation = state.lifecycle.try_reserve(Path::new(&path))?;
    let project = Project::create_options(Path::new(&path), &title, template, lang.as_deref())?;
    replace_open(&app, &state, project).await
}

#[tauri::command]
pub async fn project_open(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<ProjectSnapshot, IpcError> {
    super::history::refresh_sync_roots();
    let _reservation = state.lifecycle.try_reserve(Path::new(&path))?;
    #[cfg(feature = "sync")]
    let worker = super::sync::worker(&app, &state);
    #[cfg(feature = "sync")]
    let open_book = state.lock().as_ref().map(|p| (p.root(), p.shared()));
    let handle = app.clone();
    let guide_base = super::guide::guide_base(&app).ok();
    let (drained, project, after) = tauri::async_runtime::spawn_blocking(move || {
        let root = PathBuf::from(path);
        #[allow(unused_mut)]
        let mut drained: Option<Arc<crate::core::project::Shared>> = None;
        #[cfg(feature = "sync")]
        if let (Some(worker), Some((open_root, shared))) = (&worker, &open_book)
            && same_folder(open_root, &root)
        {
            worker.drain(shared);
            drained = Some(Arc::clone(shared));
        }
        if let Some(base) = guide_base
            && let Some(lang) = guide::guide_lang_at(&base, &root)
        {
            let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
            return (drained, guide::open_or_create(&fs, &base, lang), None);
        }
        warm_files(&handle, &root);
        #[cfg(feature = "sync")]
        if let Some(worker) = worker {
            let (project, after) = open_bound(worker, &root, drained.as_ref());
            return (drained, project, after);
        }
        (drained, Project::open(&root), None)
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("the project didn't open: {e}"),
    })?;
    replace_open_drained(&app, &state, project?, drained.as_ref(), after).await
}

#[cfg(feature = "sync")]
fn open_bound(
    worker: Arc<crate::sync::worker::Handle>,
    root: &Path,
    drained: Option<&Arc<crate::core::project::Shared>>,
) -> (crate::core::Result<Project>, AfterOpen) {
    let (bound, project) = crate::sync::bind::open(&worker, root);
    let Some(bound) = bound else {
        return (project, None);
    };
    if project.is_err()
        && let Some(still_open) = drained
    {
        crate::sync::bind::redrive(&worker, still_open, &bound);
    }
    let after: AfterOpen = Some(Box::new(move |shared| {
        crate::sync::bind::drive(&worker, shared, &bound);
    }));
    (project, after)
}

type AfterOpen = Option<Box<dyn FnOnce(&Arc<crate::core::project::Shared>) + Send>>;

#[cfg(feature = "sync")]
pub(super) fn same_folder(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

const OPEN_PROGRESS_AFTER: Duration = Duration::from_millis(300);
const OPEN_PROGRESS_EVERY: Duration = Duration::from_millis(100);

fn warm_files(app: &AppHandle, root: &Path) {
    if !root.join(PROJECT_FILE).is_file() {
        return;
    }
    let started = Instant::now();
    let files = warm::project_files(&StdFs, root);
    let send = |done, total| {
        if let Err(e) = app.emit(events::OPEN_PROGRESS, OpenProgress { done, total }) {
            log(&format!("open progress not emitted: {e}"));
        }
    };
    let throttle = Mutex::new(warm::Throttle::new(
        started,
        OPEN_PROGRESS_AFTER,
        OPEN_PROGRESS_EVERY,
    ));
    warm::warm(
        &files,
        warm::THREADS,
        |p| {
            let _ = StdFs.read(p);
        },
        |done, total| {
            let now = Instant::now();
            if throttle
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .offer(now)
            {
                send(done, total);
            }
        },
    );
    if throttle.lock().unwrap_or_else(|p| p.into_inner()).finish() {
        let total = files.len() as u32;
        send(total, total);
    }
    let took = started.elapsed();
    if took > Duration::from_secs(1) {
        log(&format!(
            "read the project's {} files first in {:.1} s (a folder that downloads them?)",
            files.len(),
            took.as_secs_f64()
        ));
    }
}

#[tauri::command]
pub async fn project_flush(state: State<'_, AppState>) -> Result<(), IpcError> {
    let shared = {
        let open = state.lock();
        open.as_ref().map(|p| p.shared())
    };
    let Some(shared) = shared else {
        return Ok(());
    };
    tauri::async_runtime::spawn_blocking(move || shared.flush())
        .await
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("the project didn't flush: {e}"),
        })??;
    Ok(())
}

#[tauri::command]
pub async fn project_close(app: AppHandle, state: State<'_, AppState>) -> Result<(), IpcError> {
    let (project, ticket) = {
        let mut open = state.lock();
        let ticket = open.as_ref().map(|_| state.close_begun());
        if let Some(project) = open.as_ref() {
            project.retire_conflicts();
        }
        let taken = open.take();
        state.bump_open_gen_and_clear_storyboard(taken.as_ref());
        (taken, ticket)
    };
    if let (Some(project), Some(ticket)) = (project, ticket) {
        close_old(&state, project, ticket, None).await;
    }
    let _ = update_recent_store(&app, |_, reopen| {
        *reopen = recent::closed(reopen);
    });
    Ok(())
}

pub(super) async fn close_old(
    #[cfg_attr(not(feature = "sync"), allow(unused_variables))] state: &AppState,
    project: Project,
    ticket: super::CloseTicket,
    #[cfg_attr(not(feature = "sync"), allow(unused_variables))] drained: Option<
        &Arc<crate::core::project::Shared>,
    >,
) {
    #[cfg(feature = "sync")]
    let worker = state
        .sync
        .get()
        .filter(|_| !drained.is_some_and(|d| Arc::ptr_eq(d, &project.shared())));
    let closed = tauri::async_runtime::spawn_blocking(move || {
        let _ticket = ticket;
        #[cfg(feature = "sync")]
        if let Some(worker) = &worker {
            worker.drain(&project.shared());
        }
        project.close()
    })
    .await;
    match closed {
        Ok(Ok(())) => {}
        Ok(Err(e)) => log(&format!("project not closed cleanly: {e}")),
        Err(e) => log(&format!("project not closed cleanly: {e}")),
    }
}

const STARTUP_DIR_WAIT: Duration = Duration::from_secs(2);

#[tauri::command]
pub async fn project_startup(app: AppHandle) -> Result<Option<recent::StartupProject>, IpcError> {
    #[cfg(target_os = "android")]
    {
        let recover_app = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            super::project_delete::recover_delete_quarantine(&recover_app);
        })
        .await;
    }
    let state = load_reopen(&app);
    let last_exists = match (&state.trying, &state.last) {
        (None, Some(path)) => match dir_exists_within(path, STARTUP_DIR_WAIT) {
            Some(exists) => exists,
            None => {
                log("not reopening the last project at start: its folder didn't answer in time");
                return Ok(None);
            }
        },
        _ => false,
    };
    let (answer, next) = recent::startup(&state, |_| last_exists);
    let saved = update_recent_store(&app, |_, reopen| {
        *reopen = next.clone();
    })
    .is_ok();
    if !saved && matches!(answer, Some((_, recent::StartupOutcome::Open))) {
        log("not reopening the last project at start: its mark couldn't be saved");
        return Ok(None);
    }
    Ok(answer.map(|(path, outcome)| {
        if outcome != recent::StartupOutcome::Open {
            log(&format!(
                "not reopening the last project at start: {outcome:?}"
            ));
        }
        recent::StartupProject {
            title: recent::title_for(&load_recent(&app), &path),
            path,
            outcome,
        }
    }))
}

#[tauri::command]
pub async fn project_startup_done(app: AppHandle, opened: bool) -> Result<(), IpcError> {
    let _ = update_recent_store(&app, |_, reopen| {
        *reopen = recent::startup_done(reopen, opened);
    });
    Ok(())
}

#[tauri::command]
pub async fn recent_projects(app: AppHandle) -> Result<Vec<RecentProject>, IpcError> {
    tauri::async_runtime::spawn_blocking(move || list_recent_projects(&app))
        .await
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("listing recent projects failed: {e}"),
        })
}

pub(super) fn list_recent_projects(app: &AppHandle) -> Vec<RecentProject> {
    #[allow(unused_mut)]
    let mut list = recent::existing(load_recent(app), |p| Path::new(p).is_dir());
    #[cfg(target_os = "android")]
    append_android_local_projects(app, &mut list);
    for item in &mut list {
        item.deletable = false;
    }
    #[cfg(target_os = "android")]
    if let Ok(base) = app.path().app_local_data_dir() {
        let projects_dir = base.join("projects");
        let guide_base = super::guide::guide_base(app).ok();
        for item in &mut list {
            item.deletable = super::project_delete::is_deletable_local_book_for_app(
                app,
                &projects_dir,
                guide_base.as_deref(),
                Path::new(&item.path),
            );
        }
    }
    list
}

#[cfg(target_os = "android")]
fn append_android_local_projects(app: &AppHandle, list: &mut Vec<RecentProject>) {
    let Ok(base) = app.path().app_local_data_dir() else {
        return;
    };
    append_local_projects_from_dir(&base.join("projects"), list);
}

#[cfg(any(target_os = "android", test))]
fn append_local_projects_from_dir(projects_dir: &std::path::Path, list: &mut Vec<RecentProject>) {
    let Ok(entries) = std::fs::read_dir(projects_dir) else {
        return;
    };
    let mut known: std::collections::HashSet<String> =
        list.iter().map(|r| r.path.clone()).collect();
    let mut discovered: Vec<(u64, RecentProject)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with('.') {
            continue;
        }
        if kalem_core::safe_io::is_unsafe_link_or_junction(&path).unwrap_or(true) {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.file_type().is_dir() {
            continue;
        }
        let Some(path_str) = path.to_str().map(str::to_owned) else {
            continue;
        };
        if known.contains(&path_str) {
            continue;
        }
        let Some(title) = crate::core::project::backup::validate::read_bounded_project_title(&path)
        else {
            continue;
        };
        let modified_time = meta.modified().ok().unwrap_or(std::time::UNIX_EPOCH);
        let modified = modified_time
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        known.insert(path_str.clone());
        discovered.push((
            modified,
            RecentProject {
                path: path_str,
                title,
                opened_at: crate::core::recent::iso8601(modified_time),
                deletable: false,
            },
        ));
    }
    discovered.sort_by_key(|a| std::cmp::Reverse(a.0));
    list.extend(discovered.into_iter().map(|(_, item)| item));
}

#[cfg(target_os = "android")]
struct SaveTokenGuard(Option<String>);

#[cfg(target_os = "android")]
impl SaveTokenGuard {
    fn new(token: String) -> Self {
        Self(Some(token))
    }

    fn take(&mut self) -> Option<String> {
        self.0.take()
    }
}

#[cfg(target_os = "android")]
impl Drop for SaveTokenGuard {
    fn drop(&mut self) {
        if let Some(token) = self.0.take() {
            crate::mobile::discard_save_token(&token);
        }
    }
}

#[cfg(target_os = "android")]
fn map_android_bridge_err(code: &str, context: &str) -> IpcError {
    match code {
        "too_large" => crate::core::Error::BackupTooLarge.into(),
        "invalid_uri" | "invalid_token" | "busy" => {
            crate::core::Error::Invalid(format!("{context}: {code}")).into()
        }
        _ => crate::core::Error::Io {
            path: PathBuf::from("android-backup"),
            source: std::io::Error::other(format!("{context}: {code}")),
        }
        .into(),
    }
}

#[tauri::command]
#[cfg(target_os = "android")]
pub async fn project_export_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    expected_instance: String,
) -> Result<BackupExportResult, IpcError> {
    let (suggested_name, app_dir) = {
        let open = state.lock();
        let Some(proj) = open.as_ref() else {
            return Err(crate::core::Error::NoProject.into());
        };
        let snap = proj.snapshot()?;
        let inst = snap
            .open
            .as_ref()
            .map(|o| o.instance.as_str())
            .unwrap_or("");
        if inst != expected_instance {
            return Err(crate::core::Error::Invalid(
                "open project changed before backup started".into(),
            )
            .into());
        }
        let slug = crate::core::project::naming::safe_part(&snap.project.title);
        let suggested = if slug.is_empty() {
            "kalem-backup.zip".to_owned()
        } else {
            format!("{slug}-backup.zip")
        };
        let dir = app.path().app_local_data_dir().map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("the app data folder is unknown: {e}"),
        })?;
        (suggested, dir)
    };

    let expected = expected_instance.clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<BackupExportResult, IpcError> {
        let _busy = crate::core::busy::hold();
        let token_opt = crate::mobile::pick_backup_save_uri(&suggested_name)
            .map_err(|code| map_android_bridge_err(&code, "backup picker"))?;
        let Some(token) = token_opt else {
            return Ok(BackupExportResult::Cancelled);
        };
        let mut token_guard = SaveTokenGuard::new(token);

        let staging_root = app_dir.join(crate::core::project::backup::STAGING_DIR_NAME);
        std::fs::create_dir_all(&staging_root).map_err(|source| crate::core::Error::Io {
            path: staging_root.clone(),
            source,
        })?;
        crate::core::project::backup::sweep_stale_staging(&staging_root);

        let staged_zip = staging_root.join(format!(
            "export-{}.zip",
            crate::core::project::backup::random_hex16()
        ));
        let staged_guard = crate::core::project::backup::StagingGuard::file(staged_zip);

        let (shared, _reservation) = {
            let app_state = app_handle.state::<AppState>();
            let open = app_state.lock();
            let Some(proj) = open.as_ref() else {
                return Err(crate::core::Error::NoProject.into());
            };
            let res = app_state.lifecycle.try_reserve(&proj.root())?;
            (proj.shared(), res)
        };
        shared.export_backup_snapshot(&expected, staged_guard.path())?;

        let token = token_guard
            .take()
            .ok_or_else(|| crate::core::Error::Invalid("backup save token missing".into()))?;
        let path_str = staged_guard
            .path()
            .to_str()
            .ok_or_else(|| crate::core::Error::Invalid("invalid staging path".into()))?;
        crate::mobile::write_staged_backup_to_token(&token, path_str)
            .map_err(|code| map_android_bridge_err(&code, "backup write"))?;
        Ok(BackupExportResult::Saved)
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("backup export task failed: {e}"),
    })?
}

#[tauri::command]
#[cfg(not(target_os = "android"))]
pub async fn project_export_backup(
    _app: AppHandle,
    _state: State<'_, AppState>,
    _expected_instance: String,
) -> Result<BackupExportResult, IpcError> {
    Err(crate::core::Error::Unavailable("backup is only available on Android").into())
}

#[tauri::command]
#[cfg(target_os = "android")]
pub async fn project_import_backup(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<BackupImportResult, IpcError> {
    super::history::refresh_sync_roots();
    let app_dir = app.path().app_local_data_dir().map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("the app data folder is unknown: {e}"),
    })?;
    #[cfg(feature = "sync")]
    let worker = super::sync::worker(&app, &state);
    let lifecycle = Arc::clone(&state.lifecycle);

    let promoted = tauri::async_runtime::spawn_blocking(
        move || -> Result<Option<(PathBuf, Option<crate::core::lifecycle::RootReservation>)>, IpcError> {
            let _busy = crate::core::busy::hold();
            let staging_root = app_dir.join(crate::core::project::backup::STAGING_DIR_NAME);
            let projects_root = app_dir.join("projects");
            std::fs::create_dir_all(&staging_root).map_err(|source| crate::core::Error::Io {
                path: staging_root.clone(),
                source,
            })?;
            crate::core::project::backup::sweep_stale_staging(&staging_root);

            let staged_zip = staging_root.join(format!(
                "import-{}.zip",
                crate::core::project::backup::random_hex16()
            ));
            let staged_guard = crate::core::project::backup::StagingGuard::file(staged_zip);
            let path_str = staged_guard
                .path()
                .to_str()
                .ok_or_else(|| crate::core::Error::Invalid("invalid staging path".into()))?;
            let picked = crate::mobile::pick_and_stage_backup_import(
                path_str,
                crate::core::project::backup::zip_check::MAX_BACKUP_ZIP_BYTES,
            )
            .map_err(|code| map_android_bridge_err(&code, "backup import"))?;
            if !picked {
                return Ok(None);
            }

            let dest = crate::core::project::backup::import_project_zip_reserved(
                staged_guard.path(),
                &staging_root,
                &projects_root,
                Some(&lifecycle),
                |cand| {
                    #[cfg(feature = "sync")]
                    if let Some(w) = &worker {
                        return match w.lookup(cand) {
                            kalem_sync_shell::store::Lookup::Bound(_) => Ok(true),
                            kalem_sync_shell::store::Lookup::Unbound => Ok(false),
                            kalem_sync_shell::store::Lookup::Unknown => {
                                Err(crate::core::Error::Io {
                                    path: cand.to_path_buf(),
                                    source: std::io::Error::other("sync binding state is unknown"),
                                })
                            }
                        };
                    }
                    #[cfg(not(feature = "sync"))]
                    let _ = cand;
                    Ok(false)
                },
            )?;
            Ok(Some(dest))
        },
    )
        .await
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("backup import task failed: {e}"),
        })??;

    let Some((promoted_path, _reservation)) = promoted else {
        return Ok(BackupImportResult::Cancelled);
    };

    let open_path = promoted_path.clone();
    let project = tauri::async_runtime::spawn_blocking(move || Project::open(&open_path))
        .await
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("restored backup could not be opened: {e}"),
        })??;
    let (snapshot, recent_saved) = replace_open_with_status(&app, &state, project).await?;
    Ok(BackupImportResult::Restored {
        snapshot: Box::new(snapshot),
        warning: (!recent_saved).then(|| "recent_not_saved".to_owned()),
    })
}

#[tauri::command]
#[cfg(not(target_os = "android"))]
pub async fn project_import_backup(
    _app: AppHandle,
    _state: State<'_, AppState>,
) -> Result<BackupImportResult, IpcError> {
    Err(crate::core::Error::Unavailable("backup is only available on Android").into())
}

#[tauri::command]
#[cfg_attr(not(feature = "sync"), allow(unused_variables))]
pub async fn app_capabilities(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppCapabilities, IpcError> {
    #[cfg(feature = "sync")]
    super::sync::worker(&app, &state);
    Ok(capabilities(&app.config().identifier))
}

fn capabilities(_identifier: &str) -> AppCapabilities {
    AppCapabilities {
        #[cfg(feature = "sync")]
        sync: crate::sync::identity_available(_identifier),
        #[cfg(not(feature = "sync"))]
        sync: false,
        publish: cfg!(all(feature = "publish", not(target_os = "android"))),
        #[cfg(feature = "sync")]
        preview: crate::sync::preview(_identifier),
        #[cfg(not(feature = "sync"))]
        preview: None,
    }
}

pub(super) async fn replace_open(
    app: &AppHandle,
    state: &AppState,
    project: Project,
) -> Result<ProjectSnapshot, IpcError> {
    let (snapshot, _) = replace_open_drained_status(app, state, project, None, None).await?;
    Ok(snapshot)
}

#[cfg(target_os = "android")]
async fn replace_open_with_status(
    app: &AppHandle,
    state: &AppState,
    project: Project,
) -> Result<(ProjectSnapshot, bool), IpcError> {
    replace_open_drained_status(app, state, project, None, None).await
}

async fn replace_open_drained(
    app: &AppHandle,
    state: &AppState,
    project: Project,
    drained: Option<&Arc<crate::core::project::Shared>>,
    after: AfterOpen,
) -> Result<ProjectSnapshot, IpcError> {
    let (snapshot, _) = replace_open_drained_status(app, state, project, drained, after).await?;
    Ok(snapshot)
}

async fn replace_open_drained_status(
    app: &AppHandle,
    state: &AppState,
    mut project: Project,
    drained: Option<&Arc<crate::core::project::Shared>>,
    after: AfterOpen,
) -> Result<(ProjectSnapshot, bool), IpcError> {
    project.set_device(&super::stats::device(app));
    let snapshot = project.snapshot()?;
    let handle = app.clone();
    project.start_watching(Arc::new(move |event| emit(&handle, event)));
    match repos_root(app) {
        Some(root) => project.set_history(history_config(root)),
        None => log("app data folder unknown: history is off for this project"),
    }
    let shared = project.shared();
    let (old, ticket) = {
        let mut guard = state.lock();
        let ticket = guard.as_ref().map(|_| state.close_begun());
        if let Some(old) = guard.as_ref() {
            old.retire_conflicts();
        }
        let taken = guard.replace(project);
        state.bump_open_gen_and_clear_storyboard(taken.as_ref());
        (taken, ticket)
    };
    if let (Some(old), Some(ticket)) = (old, ticket) {
        close_old(state, old, ticket, drained).await;
    }
    if let Some(after) = after {
        after(&shared);
    }
    let root = snapshot.project.root.clone();
    let title = snapshot.project.title.clone();
    let recent_saved = match update_recent_store(app, |list, reopen| {
        *list = recent::touch_live(
            std::mem::take(list),
            &root,
            &title,
            SystemTime::now(),
            |p| Path::new(p).is_dir(),
        );
        *reopen = recent::opened(reopen, &root);
    }) {
        Ok(()) => true,
        Err(e) => {
            log(&format!("recent projects not saved: {}", e.message));
            false
        }
    };
    Ok((snapshot, recent_saved))
}

pub(crate) fn repos_root(app: &AppHandle) -> Option<PathBuf> {
    let base = app.path().app_local_data_dir().ok()?;
    Some(match crate::profile() {
        Some(p) => base.join("profiles").join(p).join("repos"),
        None => base.join("repos"),
    })
}

fn history_config(repos_root: PathBuf) -> HistoryConfig {
    let secs = |name: &str| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|s| *s > 0)
            .map(Duration::from_secs)
    };
    let mut cfg = HistoryConfig::new(repos_root);
    if let Some(d) = secs("KALEM_CHECKPOINT_IDLE_SECS") {
        cfg.idle = d;
    }
    if let Some(d) = secs("KALEM_CHECKPOINT_INTERVAL_SECS") {
        cfg.interval = d;
    }
    cfg
}

fn emit(app: &AppHandle, event: CoreEvent) {
    let result = match event {
        CoreEvent::External(change) => app.emit(events::EXTERNAL_CHANGE, change),
        CoreEvent::Reloaded(snapshot) => app.emit(events::PROJECT_RELOADED, *snapshot),
        CoreEvent::Collections(list) => app.emit(events::COLLECTIONS_CHANGED, list),
        CoreEvent::Committed(c) => app.emit(events::COMMITTED, c),
        CoreEvent::Conflicts(list) => app.emit(events::SYNC_CONFLICT, list),
        CoreEvent::ConflictArrival(event) => app.emit(events::CONFLICT_ARRIVAL, event),
        CoreEvent::Codex(list) => app.emit(events::CODEX_CHANGED, list),
        CoreEvent::Mentions(m) => app.emit(events::MENTIONS_UPDATED, m),
        CoreEvent::Assets(list) => app.emit(events::ASSETS_CHANGED, list),
        CoreEvent::Revisions(status) => app.emit(events::REVISIONS_CHANGED, status),
        CoreEvent::Research(listing) => app.emit(events::RESEARCH_CHANGED, listing),
        CoreEvent::Timeline => app.emit(events::TIMELINE_CHANGED, ()),
        CoreEvent::SketchSaved(ev) => app.emit(events::SKETCH_SAVED, ev),
    };
    if let Err(e) = result {
        log(&format!("event not emitted: {e}"));
    }
}

fn recent_storage(app: &AppHandle) -> tauri_plugin_store::Result<Arc<Store<tauri::Wry>>> {
    app.store_builder(recent_store())
        .disable_auto_save()
        .build()
}

#[cfg(feature = "sync")]
pub(super) fn root_warning(
    app: &AppHandle,
    state: &AppState,
    instance: &str,
    suppress: bool,
) -> Result<crate::core::model::RootWarning, IpcError> {
    use crate::core::Error;
    use crate::core::model::{OpenBinding, RootWarning};

    let project = state.lock();
    let project = project.as_ref().ok_or(Error::NoProject)?;
    let (open, key) = project.root_warning_context();
    if open.instance != instance {
        return Err(Error::NoProject.into());
    }
    if suppress && open.binding != OpenBinding::MatchingOn {
        return Err(
            Error::Invalid("this open did not qualify for the Sync root warning".into()).into(),
        );
    }
    let Some(key) = key else {
        return Ok(RootWarning {
            open,
            suppressed: false,
        });
    };
    let key = format!("root warning {key}");
    let _write = RECENT_WRITE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let save_error = |_| Error::Unavailable("the Sync root warning setting could not be saved");
    let store = recent_storage(app).map_err(save_error)?;
    let before = store.get(&key);
    let suppressed = before
        .as_ref()
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if !suppress || suppressed {
        return Ok(RootWarning { open, suppressed });
    }
    store.set(&key, true);
    if let Err(error) = store.save() {
        if let Some(value) = before {
            store.set(&key, value);
        } else {
            store.delete(&key);
        }
        return Err(save_error(error).into());
    }
    Ok(RootWarning {
        open,
        suppressed: true,
    })
}

pub(super) fn update_recent_store<R>(
    app: &AppHandle,
    f: impl FnOnce(&mut Vec<RecentProject>, &mut recent::Reopen) -> R,
) -> Result<R, IpcError> {
    let _write = RECENT_WRITE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let store = recent_storage(app).map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("recent store unavailable: {e}"),
    })?;
    let before_recent = store.get(RECENT_KEY);
    let before_reopen = store.get(REOPEN_KEY);
    let mut list: Vec<RecentProject> = before_recent
        .clone()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    let mut reopen: recent::Reopen = before_reopen
        .clone()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    let out = f(&mut list, &mut reopen);
    let recent_val = serde_json::to_value(&list).map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?;
    let reopen_val = serde_json::to_value(&reopen).map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?;
    store.set(RECENT_KEY, recent_val);
    store.set(REOPEN_KEY, reopen_val);
    if let Err(e) = store.save() {
        match before_recent {
            Some(v) => store.set(RECENT_KEY, v),
            None => {
                store.delete(RECENT_KEY);
            }
        }
        match before_reopen {
            Some(v) => store.set(REOPEN_KEY, v),
            None => {
                store.delete(REOPEN_KEY);
            }
        }
        return Err(IpcError {
            kind: ErrorKind::Io,
            message: format!("recent store not saved: {e}"),
        });
    }
    Ok(out)
}

fn load_recent(app: &AppHandle) -> Vec<RecentProject> {
    recent_storage(app)
        .ok()
        .and_then(|s| s.get(RECENT_KEY))
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

fn load_reopen(app: &AppHandle) -> recent::Reopen {
    recent_storage(app)
        .ok()
        .and_then(|s| s.get(REOPEN_KEY))
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

fn dir_exists_within(path: &str, wait: Duration) -> Option<bool> {
    let (tx, rx) = std::sync::mpsc::channel();
    let path = PathBuf::from(path);
    std::thread::spawn(move || {
        let _ = tx.send(path.is_dir());
    });
    rx.recv_timeout(wait).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn app_capabilities_answers_the_compiled_sync_bit() {
        let got = super::capabilities("ink.kalem");
        #[cfg(feature = "sync")]
        assert_eq!(got.sync, !crate::sync::preview_build());
        #[cfg(not(feature = "sync"))]
        assert!(!got.sync);
        assert!(got.preview.is_none());
        assert!(serde_json::to_value(got).unwrap().get("preview").is_none());
    }

    #[test]
    fn app_capabilities_is_a_base_command() {
        assert!(super::super::COMMANDS.contains(&"app_capabilities"));
    }

    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use crate::core::fs::{Entry, ProjectFs, StdFs, WatchFn, WatchGuard};
    use crate::core::model::NodeKind;
    use crate::core::project::Project;

    #[derive(Default)]
    struct SlowAppend {
        armed: AtomicBool,
        released: AtomicBool,
        entered: Mutex<Option<mpsc::Sender<()>>>,
    }

    impl ProjectFs for SlowAppend {
        fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            StdFs.read(path)
        }
        fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
            let stats = path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("devtest.csv"));
            if stats && self.armed.load(Ordering::SeqCst) {
                if let Some(tx) = self.entered.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                let start = std::time::Instant::now();
                while !self.released.load(Ordering::SeqCst)
                    && start.elapsed() < Duration::from_secs(20)
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            StdFs.write_synced(path, data)
        }
        fn rename_once(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            StdFs.rename_once(from, to)
        }
        fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
            StdFs.sync_dir(dir)
        }
        fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
            StdFs.create_dir_all(path)
        }
        fn append(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
            StdFs.append(path, data)
        }
        fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>> {
            StdFs.list(dir)
        }
        fn remove_file(&self, path: &Path) -> std::io::Result<()> {
            StdFs.remove_file(path)
        }
        fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
            StdFs.remove_dir(path)
        }
        fn stat(&self, path: &Path) -> std::io::Result<Option<Entry>> {
            StdFs.stat(path)
        }
        fn is_link(&self, path: &Path) -> std::io::Result<bool> {
            StdFs.is_link(path)
        }
        fn remove_link(&self, path: &Path) -> std::io::Result<()> {
            StdFs.remove_link(path)
        }
        fn watch(&self, root: &Path, on_change: WatchFn) -> std::io::Result<WatchGuard> {
            StdFs.watch(root, on_change)
        }
    }

    fn slow_book() -> (
        tempfile::TempDir,
        std::path::PathBuf,
        Project,
        Arc<SlowAppend>,
        mpsc::Receiver<()>,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("book");
        let fs = Arc::new(SlowAppend::default());
        let mut project = Project::create_with(fs.clone(), &root, "Kitab").unwrap();
        project.set_device("devtest");
        let parent = project.binder_tree().unwrap().manuscript.id.clone();
        let node = project
            .node_create(&parent, NodeKind::Doc, "Perjalanan", None, None)
            .unwrap();
        let read = project.doc_read(&node.id).unwrap();
        project
            .doc_write(&node.id, "Hujan turun.\n", &read.hash)
            .unwrap();
        let (tx, entered) = mpsc::channel();
        *fs.entered.lock().unwrap() = Some(tx);
        fs.armed.store(true, Ordering::SeqCst);
        (tmp, root, project, fs, entered)
    }

    fn stats_written(root: &Path) -> bool {
        std::fs::read_to_string(root.join(".kalem/stats/devtest.csv"))
            .is_ok_and(|text| text.lines().count() >= 2)
    }

    #[test]
    fn close_project_waits_for_a_close_in_progress() {
        let state = Arc::new(super::AppState::default());
        let (_tmp, root, project, fs, entered) = slow_book();
        let switching = Arc::clone(&state);
        let ticket = switching.close_begun();
        let old = std::thread::spawn(move || {
            tauri::async_runtime::block_on(super::close_old(&switching, project, ticket, None));
        });
        entered
            .recv_timeout(Duration::from_secs(20))
            .expect("the old book's close flushes its rows");
        let quitting = Arc::clone(&state);
        let quit = std::thread::spawn(move || quitting.close_project());
        std::thread::sleep(Duration::from_millis(300));
        assert!(!quit.is_finished(), "exit waits for the close in progress");
        fs.released.store(true, Ordering::SeqCst);
        quit.join().unwrap();
        assert!(stats_written(&root), "the close's rows landed before exit");
        old.join().unwrap();
    }

    #[test]
    fn a_second_close_project_waits_for_the_first() {
        let state = Arc::new(super::AppState::default());
        let (_tmp, root, project, fs, entered) = slow_book();
        *state.lock() = Some(project);
        let updating = Arc::clone(&state);
        let first = std::thread::spawn(move || updating.close_project());
        entered
            .recv_timeout(Duration::from_secs(20))
            .expect("the first close flushes its rows");
        let exiting = Arc::clone(&state);
        let second = std::thread::spawn(move || exiting.close_project());
        std::thread::sleep(Duration::from_millis(300));
        assert!(!second.is_finished(), "the second waits for the first");
        fs.released.store(true, Ordering::SeqCst);
        second.join().unwrap();
        assert!(stats_written(&root));
        first.join().unwrap();
    }

    #[cfg(feature = "sync-test-hooks")]
    #[test]
    fn close_old_skips_the_drain_a_reopen_already_ran() {
        use crate::sync::worker_tests as w;
        let mut opts = w::RigOpts::default();
        opts.tuning.close = Duration::from_secs(2);
        let rig = w::rig(opts);
        let state = super::AppState::default();
        let handle = state
            .sync
            .start(|| Some(rig.host.start_parts()))
            .expect("the worker starts");
        let (_tmp, _root, mut project, id) = w::book("Kitab");
        w::open_and_settle_on(&handle, &rig.host, &project);
        let entered = w::arm_gate(&rig.host);
        w::write_scene(&mut project, &id, "Gerimis.\n");
        handle.send(crate::sync::worker::Msg::Hint(
            crate::core::sync_model::SyncHint::SceneSwitch { node_id: id },
        ));
        entered
            .recv_timeout(Duration::from_secs(20))
            .expect("the worker enters the op");
        let shared = project.shared();
        let start = std::time::Instant::now();
        tauri::async_runtime::block_on(super::close_old(
            &state,
            project,
            state.close_begun(),
            Some(&shared),
        ));
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "no second drain for the drained book"
        );
        assert!(!shared.is_open());
        w::release_gate(&rig.host);
        state.sync.shutdown();
    }

    #[cfg(all(feature = "sync-test-hooks", unix))]
    #[test]
    fn a_same_root_reopen_that_fails_drives_the_open_book_again() {
        use std::os::unix::fs::PermissionsExt;

        use crate::sync::store::{self, Binding};
        use crate::sync::worker_tests as w;
        let rig = w::rig(w::RigOpts::default());
        let state = super::AppState::default();
        let handle = state
            .sync
            .start(|| Some(rig.host.start_parts()))
            .expect("the worker starts");
        let (_tmp, root, project, _id) = w::book("Kitab");
        let binding = Binding {
            rpid: w::RPID.to_owned(),
            project_id: project.shared().sync_book().0,
            off: false,
            settled: false,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        };
        let fs = crate::core::fs::StdFs;
        w::bind_for_test(
            &fs,
            &rig.host.paths,
            w::ACCOUNT,
            &store::root_key(&root),
            binding,
        )
        .unwrap();
        let (reopened, after) = super::open_bound(Arc::clone(&handle), &root, None);
        let reopened = reopened.expect("the bound book opens");
        let after = after.expect("a bound open drives after the close");
        after(&reopened.shared());
        let patience = Duration::from_secs(20);
        assert!(w::wait_for(patience, || handle.snapshot().book.is_some()));
        assert!(handle.drain(&reopened.shared()));
        assert!(
            w::wait_for(patience, || handle.snapshot().book.is_none()),
            "the drain dropped the driver"
        );
        let yaml = root.join(crate::core::project::format::PROJECT_FILE);
        std::fs::set_permissions(&yaml, std::fs::Permissions::from_mode(0o000)).unwrap();
        let shared = reopened.shared();
        let (failed, _) = super::open_bound(Arc::clone(&handle), &root, Some(&shared));
        std::fs::set_permissions(&yaml, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(failed.is_err(), "the reopen failed");
        assert!(
            w::wait_for(patience, || handle.snapshot().book.is_some()),
            "the still-open book drives again"
        );
        drop(project);
        reopened.close().unwrap();
        state.sync.shutdown();
    }

    #[cfg(feature = "sync-test-hooks")]
    #[test]
    fn close_old_drains_the_book_before_it_closes() {
        use crate::sync::worker_tests as w;
        let rig = w::rig(w::RigOpts::default());
        let state = super::AppState::default();
        let handle = state
            .sync
            .start(|| Some(rig.host.start_parts()))
            .expect("the worker starts");
        let (_tmp, _root, mut project, id) = w::book("Kitab");
        w::open_and_settle_on(&handle, &rig.host, &project);
        let puts = rig.host.count("Put");
        w::write_scene(&mut project, &id, "Gerimis.\n");
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(rig.host.count("Put"), puts, "the edit is not due yet");
        let shared = project.shared();
        tauri::async_runtime::block_on(super::close_old(
            &state,
            project,
            state.close_begun(),
            None,
        ));
        assert!(rig.host.count("Put") > puts, "the drain pushed the edit");
        assert!(!shared.is_open(), "then the project closed");
        assert!(handle.snapshot().book.is_none(), "and the driver dropped");
        state.sync.shutdown();
    }

    #[test]
    fn android_local_project_discovery_finds_eleventh_book_and_skips_hidden_and_symlinks() {
        let tmp = tempfile::TempDir::new().unwrap();
        let projects_dir = tmp.path().join("projects");
        std::fs::create_dir_all(&projects_dir).unwrap();
        let mut list = Vec::new();
        for i in 0..10 {
            let dir = projects_dir.join(format!("Book{i}"));
            let proj = crate::core::project::Project::create(&dir, &format!("Book {i}")).unwrap();
            proj.close().unwrap();
            list.push(crate::core::model::RecentProject {
                path: dir.to_string_lossy().into_owned(),
                title: format!("Book {i}"),
                opened_at: "2026-01-01T00:00:00Z".into(),
                deletable: false,
            });
        }
        let eleventh = projects_dir.join("Book10");
        let p11 = crate::core::project::Project::create(&eleventh, "Eleventh Novel").unwrap();
        p11.close().unwrap();

        let hidden = projects_dir.join(".hidden-book");
        let ph = crate::core::project::Project::create(&hidden, "Hidden").unwrap();
        ph.close().unwrap();

        #[cfg(unix)]
        {
            let outside = tmp.path().join("outside");
            let po = crate::core::project::Project::create(&outside, "Outside").unwrap();
            po.close().unwrap();
            std::os::unix::fs::symlink(&outside, projects_dir.join("LinkedBook")).unwrap();
        }

        super::append_local_projects_from_dir(&projects_dir, &mut list);
        assert_eq!(list.len(), 11);
        assert_eq!(list[10].title, "Eleventh Novel");
    }
}
