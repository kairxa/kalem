use std::path::PathBuf;

use tauri::State;

use super::AppState;
use crate::core::error::ErrorKind;
use crate::core::model::{AssetAdded, AssetInfo};
use crate::core::{IpcError, assets};

#[tauri::command]
pub async fn assets_list(state: State<'_, AppState>) -> Result<Vec<AssetInfo>, IpcError> {
    Ok(state.shared()?.assets_list()?)
}

#[tauri::command]
pub async fn asset_add(
    state: State<'_, AppState>,
    name: String,
    data: String,
) -> Result<AssetAdded, IpcError> {
    let shared = state.shared()?;
    blocking(move || {
        let bytes = assets::decode_base64(&data)?;
        shared.asset_add(&name, &bytes)
    })
    .await
}

#[tauri::command]
pub async fn asset_import(
    state: State<'_, AppState>,
    path: String,
) -> Result<AssetAdded, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.asset_import(&PathBuf::from(path))).await
}

pub(super) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> crate::core::Result<T> + Send + 'static,
) -> Result<T, IpcError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("the command didn't finish: {e}"),
        })?
        .map_err(Into::into)
}
