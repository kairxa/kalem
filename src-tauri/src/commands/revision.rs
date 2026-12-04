use tauri::State;

use super::AppState;
use super::assets::blocking;
use crate::core::IpcError;
use crate::core::model::{Diff, DiffGranularity, RevisionEnded, RevisionMarks, RevisionStatus};

#[tauri::command]
pub async fn revision_status(state: State<'_, AppState>) -> Result<RevisionStatus, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.revision_status()).await
}

#[tauri::command]
pub async fn revision_start(state: State<'_, AppState>) -> Result<RevisionStatus, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.revision_start()).await
}

#[tauri::command]
pub async fn revision_end(state: State<'_, AppState>) -> Result<RevisionEnded, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.revision_end()).await
}

#[tauri::command]
pub async fn revision_marks(
    state: State<'_, AppState>,
    id: String,
    body: String,
) -> Result<RevisionMarks, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.revision_marks(&id, &body)).await
}

#[tauri::command]
pub async fn revision_compare(
    state: State<'_, AppState>,
    id: String,
    round: u32,
    granularity: DiffGranularity,
) -> Result<Diff, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.revision_compare(&id, round, granularity)).await
}
