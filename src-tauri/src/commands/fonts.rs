use std::sync::OnceLock;

use crate::core::IpcError;
use crate::core::error::ErrorKind;
use crate::core::model::SystemFont;

static FAMILIES: OnceLock<Vec<SystemFont>> = OnceLock::new();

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
