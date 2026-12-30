use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::cuttings::{CuttingCreateRequest, CuttingDetail, CuttingItem, CuttingsListing};

#[tauri::command]
pub async fn cuttings_list(state: State<'_, AppState>) -> Result<CuttingsListing, IpcError> {
    let shared = state.shared()?;
    tauri::async_runtime::spawn_blocking(move || shared.cuttings_list())
        .await
        .map_err(|_| IpcError {
            kind: crate::core::error::ErrorKind::Internal,
            message: "cuttings list worker failed".into(),
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn cutting_read(
    state: State<'_, AppState>,
    id: String,
) -> Result<CuttingDetail, IpcError> {
    let shared = state.shared()?;
    tauri::async_runtime::spawn_blocking(move || shared.cutting_read(&id))
        .await
        .map_err(|_| IpcError {
            kind: crate::core::error::ErrorKind::Internal,
            message: "cutting read worker failed".into(),
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn cutting_create(
    state: State<'_, AppState>,
    expected_instance: String,
    req: CuttingCreateRequest,
) -> Result<CuttingItem, IpcError> {
    let shared = state.shared()?;
    tauri::async_runtime::spawn_blocking(move || shared.cutting_create(&expected_instance, req))
        .await
        .map_err(|_| IpcError {
            kind: crate::core::error::ErrorKind::Internal,
            message: "cutting create worker failed".into(),
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn cutting_rename(
    state: State<'_, AppState>,
    expected_instance: String,
    id: String,
    title: String,
) -> Result<CuttingItem, IpcError> {
    let shared = state.shared()?;
    tauri::async_runtime::spawn_blocking(move || {
        shared.cutting_rename(&expected_instance, &id, &title)
    })
    .await
    .map_err(|_| IpcError {
        kind: crate::core::error::ErrorKind::Internal,
        message: "cutting rename worker failed".into(),
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cutting_delete(
    state: State<'_, AppState>,
    expected_instance: String,
    id: String,
) -> Result<CuttingDetail, IpcError> {
    let shared = state.shared()?;
    tauri::async_runtime::spawn_blocking(move || shared.cutting_delete(&expected_instance, &id))
        .await
        .map_err(|_| IpcError {
            kind: crate::core::error::ErrorKind::Internal,
            message: "cutting delete worker failed".into(),
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn cutting_restore(
    state: State<'_, AppState>,
    expected_instance: String,
    detail: CuttingDetail,
) -> Result<CuttingItem, IpcError> {
    let shared = state.shared()?;
    tauri::async_runtime::spawn_blocking(move || shared.cutting_restore(&expected_instance, detail))
        .await
        .map_err(|_| IpcError {
            kind: crate::core::error::ErrorKind::Internal,
            message: "cutting restore worker failed".into(),
        })?
        .map_err(Into::into)
}
