use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use crate::core::error::ErrorKind;
use crate::core::fs::StdFs;
use crate::core::model::{ThemeFile, ThemesListing};
use crate::core::{IpcError, themes};

fn themes_dir(app: &AppHandle) -> Result<PathBuf, IpcError> {
    let base = app.path().app_config_dir().map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("no app config folder: {e}"),
    })?;
    Ok(match crate::profile() {
        Some(p) => base.join("profiles").join(p).join("themes"),
        None => base.join("themes"),
    })
}

#[tauri::command]
pub async fn themes_list(app: AppHandle) -> Result<ThemesListing, IpcError> {
    let dir = themes_dir(&app)?;
    Ok(themes::list(&StdFs, &dir)?)
}

#[tauri::command]
pub async fn theme_import(
    app: AppHandle,
    path: String,
    replace: Option<bool>,
) -> Result<ThemeFile, IpcError> {
    let dir = themes_dir(&app)?;
    Ok(themes::import(
        &StdFs,
        &dir,
        Path::new(&path),
        replace.unwrap_or(false),
    )?)
}

#[tauri::command]
pub async fn theme_remove(app: AppHandle, file: String) -> Result<ThemesListing, IpcError> {
    let dir = themes_dir(&app)?;
    Ok(themes::remove(&StdFs, &dir, &file)?)
}
