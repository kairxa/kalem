#[cfg(target_os = "android")]
use tauri::Manager;
use tauri::{AppHandle, State};

#[cfg(desktop)]
use std::path::PathBuf;

#[cfg(any(desktop, target_os = "android"))]
use super::assets::blocking;
use crate::commands::AppState;
#[cfg(target_os = "android")]
use crate::core::project::storyboard::export::prepare_android_share_file;
#[cfg(target_os = "android")]
use crate::core::quote_card::sanitize_quote_card_filename;
#[cfg(desktop)]
use crate::core::quote_card::save_quote_card_desktop;
#[cfg(any(desktop, target_os = "android"))]
use crate::core::quote_card::validate_and_decode_quote_card_png;
use crate::core::{Error, IpcError};

#[cfg(desktop)]
#[tauri::command]
pub async fn quote_card_save(
    state: State<'_, AppState>,
    out_path: String,
    png_base64: String,
) -> Result<String, IpcError> {
    let project_root = state.root().ok_or(Error::NoProject)?;
    blocking(move || {
        let bytes = validate_and_decode_quote_card_png(&png_base64)?;
        save_quote_card_desktop(Some(&project_root), &PathBuf::from(out_path), &bytes)
    })
    .await
}

#[cfg(not(desktop))]
#[tauri::command]
pub async fn quote_card_save(
    _state: State<'_, AppState>,
    _out_path: String,
    _png_base64: String,
) -> Result<String, IpcError> {
    Err(Error::Unavailable("saving a quote card to disk is only available on desktop").into())
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn quote_card_share(
    app: AppHandle,
    file_name: String,
    png_base64: String,
) -> Result<String, IpcError> {
    let handle = app.clone();
    blocking(move || {
        let bytes = validate_and_decode_quote_card_png(&png_base64)?;
        let safe_name = sanitize_quote_card_filename(&file_name);
        let cache_root = handle
            .path()
            .app_cache_dir()
            .map_err(|e| Error::Invalid(format!("app cache dir unavailable: {e}")))?;
        let share_path = prepare_android_share_file(&cache_root, &safe_name, &bytes)?;
        let path_str = share_path.to_string_lossy().into_owned();
        if let Err(err) = crate::mobile::share_file(&path_str, "image/png", &safe_name) {
            let _ = std::fs::remove_file(&share_path);
            if let Some(slot_dir) = share_path.parent() {
                let _ = std::fs::remove_dir(slot_dir);
            }
            return Err(Error::Invalid(err));
        }
        Ok(safe_name)
    })
    .await
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn quote_card_share(
    _app: AppHandle,
    _file_name: String,
    _png_base64: String,
) -> Result<String, IpcError> {
    Err(Error::Unavailable("sharing a quote card is only available on Android").into())
}
