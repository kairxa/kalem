use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::model::{Collection, CollectionSaved, FieldDef, ProjectInfo, SmartQuery};

#[tauri::command]
pub async fn collections_list(state: State<'_, AppState>) -> Result<Vec<Collection>, IpcError> {
    state.with_project(|p| p.collections_list())
}

#[tauri::command]
pub async fn collection_save(
    state: State<'_, AppState>,
    collection: Collection,
) -> Result<CollectionSaved, IpcError> {
    state.with_project(|p| p.collection_save(&collection))
}

#[tauri::command]
pub async fn collection_delete(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<Collection>, IpcError> {
    state.with_project(|p| p.collection_delete(&id))
}

#[tauri::command]
pub async fn collection_eval(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<String>, IpcError> {
    state.with_project(|p| p.collection_eval(&id))
}

#[tauri::command]
pub async fn collection_preview(
    state: State<'_, AppState>,
    query: SmartQuery,
) -> Result<Vec<String>, IpcError> {
    state.with_project(|p| p.collection_preview(&query))
}

#[tauri::command]
pub async fn fields_set(
    state: State<'_, AppState>,
    fields: Vec<FieldDef>,
) -> Result<ProjectInfo, IpcError> {
    state.with_project(|p| p.fields_set(&fields))
}
