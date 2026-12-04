use tauri::State;

use super::AppState;
use crate::core::model::{GeneratedName, NameFilter, NamesInfo};
use crate::core::{IpcError, names};

#[tauri::command]
pub async fn names_info() -> Result<NamesInfo, IpcError> {
    Ok(names::info(names::data()))
}

#[tauri::command]
pub async fn names_generate(filter: NameFilter) -> Result<Vec<GeneratedName>, IpcError> {
    Ok(names::generate(
        names::data(),
        &filter,
        names::clock_seed(),
    )?)
}

#[tauri::command]
pub async fn names_shortlist(state: State<'_, AppState>) -> Result<Vec<GeneratedName>, IpcError> {
    state.with_project(|p| p.names_shortlist())
}

#[tauri::command]
pub async fn names_shortlist_set(
    state: State<'_, AppState>,
    names: Vec<GeneratedName>,
) -> Result<Vec<GeneratedName>, IpcError> {
    state.with_project(|p| p.names_shortlist_set(&names))
}

#[tauri::command]
pub async fn names_shortlist_toggle(
    state: State<'_, AppState>,
    name: GeneratedName,
    on: bool,
) -> Result<Vec<GeneratedName>, IpcError> {
    state.with_project(|p| p.names_shortlist_toggle(&name, on))
}
