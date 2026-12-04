use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::model::{HitRef, ReplaceResult, SearchQuery, SearchResults};

#[tauri::command]
pub async fn regex_check(pattern: String) -> Result<Option<String>, IpcError> {
    Ok(crate::core::search::regex_check(&pattern))
}

#[tauri::command]
pub async fn search(
    state: State<'_, AppState>,
    query: SearchQuery,
) -> Result<SearchResults, IpcError> {
    Ok(state.shared()?.search(&query)?)
}

#[tauri::command]
pub async fn replace_preview(
    state: State<'_, AppState>,
    query: SearchQuery,
    replacement: String,
) -> Result<SearchResults, IpcError> {
    Ok(state.shared()?.replace_preview(&query, &replacement)?)
}

#[tauri::command]
pub async fn replace_apply(
    state: State<'_, AppState>,
    query: SearchQuery,
    replacement: String,
    hits: Option<Vec<HitRef>>,
) -> Result<ReplaceResult, IpcError> {
    Ok(state
        .shared()?
        .replace_apply(&query, &replacement, hits.as_deref())?)
}
