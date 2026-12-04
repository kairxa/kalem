use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::model::{
    ConflictCompare, ConflictDetail, ConflictInfo, ConflictList, ConflictOutcome, ConflictRefusal,
    ConflictResolved, DiffGranularity, Resolution,
};

#[tauri::command]
pub async fn conflicts_list(state: State<'_, AppState>) -> Result<Vec<ConflictInfo>, IpcError> {
    Ok(state.shared()?.conflicts_list()?)
}

#[tauri::command]
pub async fn conflict_read(
    state: State<'_, AppState>,
    instance: Option<String>,
    id: String,
    granularity: DiffGranularity,
) -> Result<ConflictDetail, IpcError> {
    Ok(state
        .shared()?
        .conflict_read_in(instance.as_deref(), &id, granularity)?)
}

#[tauri::command]
pub async fn conflict_resolve(
    state: State<'_, AppState>,
    instance: Option<String>,
    id: String,
    resolution: Resolution,
) -> Result<ConflictResolved, IpcError> {
    Ok(state
        .shared()?
        .conflict_resolve_in(instance.as_deref(), &id, &resolution)?)
}

#[tauri::command]
pub async fn conflicts_open(
    state: State<'_, AppState>,
    instance: String,
) -> Result<ConflictList, IpcError> {
    Ok(state.shared()?.conflicts_scoped(Some(&instance))?)
}

#[tauri::command]
pub async fn conflict_acknowledge(
    state: State<'_, AppState>,
    instance: String,
    id: String,
) -> Result<ConflictList, IpcError> {
    Ok(state.shared()?.acknowledge_conflict(&instance, &id)?)
}

#[tauri::command]
pub async fn conflict_compare(
    state: State<'_, AppState>,
    instance: String,
    id: String,
    granularity: DiffGranularity,
) -> Result<ConflictCompare, IpcError> {
    Ok(state
        .shared()?
        .conflict_compare(&instance, &id, granularity)?)
}

#[tauri::command]
pub async fn conflict_choose(
    state: State<'_, AppState>,
    instance: String,
    id: String,
    revision: String,
    resolution: Resolution,
    prepared_only: Option<bool>,
) -> Result<ConflictOutcome, IpcError> {
    Ok(match state.shared() {
        Ok(shared) if prepared_only == Some(true) => {
            shared.conflict_finish(&instance, &id, &revision, &resolution)
        }
        Ok(shared) => shared.conflict_choose(&instance, &id, &revision, &resolution),
        Err(_) => ConflictOutcome::Refused {
            instance,
            reason: ConflictRefusal::WrongOpen,
        },
    })
}

#[tauri::command]
pub async fn conflict_discard(
    state: State<'_, AppState>,
    instance: String,
    id: String,
    revision: String,
    resolution: Resolution,
) -> Result<ConflictCompare, IpcError> {
    Ok(state
        .shared()?
        .conflict_discard(&instance, &id, &revision, &resolution)?)
}
