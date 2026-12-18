#[cfg(not(target_os = "android"))]
use std::path::PathBuf;
#[cfg(not(target_os = "android"))]
use std::sync::Arc;
#[cfg(not(target_os = "android"))]
use std::sync::atomic::{AtomicU32, Ordering};

#[cfg(not(target_os = "android"))]
use tauri::Emitter;
use tauri::{AppHandle, State};

use super::AppState;
use crate::core::IpcError;
#[cfg(not(target_os = "android"))]
use crate::core::error::ErrorKind;
#[cfg(not(target_os = "android"))]
use crate::core::fs::StdFs;
#[cfg(not(target_os = "android"))]
use crate::core::model::ImportProgress;
use crate::core::model::{ImportKind, ImportResult};
#[cfg(not(target_os = "android"))]
use crate::core::project::Project;
#[cfg(not(target_os = "android"))]
use crate::core::{events, import, log};

#[cfg(not(target_os = "android"))]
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
    #[cfg(target_os = "android")]
    {
        let _ = (app, state, kind, source, dest, lang);
        Err(crate::core::Error::Invalid("import is only available on desktop".into()).into())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _busy = crate::core::busy::hold();
        let dest_path = PathBuf::from(&dest);
        let _reservation = state.lifecycle.try_reserve(&dest_path)?;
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
}
