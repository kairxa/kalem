use std::sync::{Mutex, OnceLock};

use base64::Engine;
use tauri::{AppHandle, Manager};

use crate::core::IpcError;
use crate::core::error::ErrorKind;
use crate::core::fonts::imported;
use crate::core::model::{ImportedFont, SystemFont};

static FAMILIES: OnceLock<Vec<SystemFont>> = OnceLock::new();
static IMPORTED_LOCK: Mutex<()> = Mutex::new(());

#[tauri::command]
pub async fn fonts_list() -> Result<Vec<SystemFont>, IpcError> {
    if let Some(list) = FAMILIES.get() {
        return Ok(list.clone());
    }
    let list = tauri::async_runtime::spawn_blocking(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        crate::core::fonts::families(&db)
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("font scan failed: {e}"),
    })?;
    Ok(FAMILIES.get_or_init(|| list).clone())
}

async fn with_imported<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&std::path::Path) -> crate::core::Result<T> + Send + 'static,
) -> Result<T, IpcError> {
    super::assets::blocking(move || {
        let _lock = IMPORTED_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let base = app
            .path()
            .app_local_data_dir()
            .map_err(|e| crate::core::Error::Invalid(format!("no app data folder: {e}")))?;
        let dir = imported::private_dir(&base, crate::profile().as_deref())?;
        f(&dir)
    })
    .await
}

#[tauri::command]
pub async fn imported_fonts_list(app: AppHandle) -> Result<Vec<ImportedFont>, IpcError> {
    with_imported(app, imported::list).await
}

#[tauri::command]
pub async fn font_import(app: AppHandle, data: String) -> Result<ImportedFont, IpcError> {
    with_imported(app, move |dir| imported::import(dir, &data)).await
}

#[tauri::command]
pub async fn font_read(app: AppHandle, id: String) -> Result<String, IpcError> {
    with_imported(app, move |dir| {
        imported::read(dir, &id)
            .map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes))
    })
    .await
}

#[tauri::command]
pub async fn font_remove(app: AppHandle, id: String) -> Result<(), IpcError> {
    with_imported(app, move |dir| imported::remove(dir, &id)).await
}
