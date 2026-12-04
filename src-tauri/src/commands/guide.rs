use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use super::AppState;
use crate::core::IpcError;
use crate::core::error::ErrorKind;
use crate::core::fs::StdFs;
use crate::core::guide;
use crate::core::model::ProjectSnapshot;

#[tauri::command]
pub async fn guide_open(
    app: AppHandle,
    state: State<'_, AppState>,
    lang: String,
) -> Result<ProjectSnapshot, IpcError> {
    super::history::refresh_sync_roots();
    let lang = if lang == "id" {
        "id".to_string()
    } else {
        "en".to_string()
    };
    let base = guide_base(&app)?;
    let fs: std::sync::Arc<dyn crate::core::fs::ProjectFs> = std::sync::Arc::new(StdFs);
    let project =
        tauri::async_runtime::spawn_blocking(move || guide::open_or_create(&fs, &base, &lang))
            .await
            .map_err(|e| IpcError {
                kind: ErrorKind::Io,
                message: format!("the guide didn't open: {e}"),
            })??;
    super::project::replace_open(&app, &state, project).await
}

pub(super) fn guide_base(app: &AppHandle) -> Result<PathBuf, IpcError> {
    let mut base = app.path().app_local_data_dir().map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("the app data folder is unknown: {e}"),
    })?;
    if let Some(p) = crate::profile() {
        base = base.join("profiles").join(p);
    }
    Ok(base)
}
