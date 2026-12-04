use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use tauri::{AppHandle, Emitter, State};

use super::AppState;
use crate::core::error::ErrorKind;
use crate::core::fs::StdFs;
use crate::core::model::{ImportKind, ImportProgress, ImportResult};
use crate::core::project::Project;
use crate::core::{IpcError, events, import, log};

static JOBS: AtomicU32 = AtomicU32::new(0);

#[tauri::command]
pub async fn import_project(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: ImportKind,
    source: String,
    dest: String,
    lang: String,
) -> Result<ImportResult, IpcError> {
    let _busy = crate::core::busy::hold();
    let job = JOBS.fetch_add(1, Ordering::SeqCst) + 1;
    let handle = app.clone();
    let (report, project) = tauri::async_runtime::spawn_blocking(move || {
        let mut emit = |stage, done, total| {
            let p = ImportProgress {
                job,
                stage,
                done,
                total,
            };
            if let Err(e) = handle.emit(events::IMPORT_PROGRESS, p) {
                log(&format!("import progress not emitted: {e}"));
            }
        };
        let dest = PathBuf::from(dest);
        let report = import::import(
            Arc::new(StdFs),
            kind,
            &PathBuf::from(source),
            &dest,
            &lang,
            &mut emit,
        )?;
        super::history::refresh_sync_roots();
        let project = Project::open(&dest)?;
        Ok::<_, crate::core::Error>((report, project))
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("import failed: {e}"),
    })??;
    let snapshot = super::project::replace_open(&app, &state, project).await?;
    Ok(ImportResult { snapshot, report })
}
