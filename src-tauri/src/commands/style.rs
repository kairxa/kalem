use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::style::StyleReadResult;

#[tauri::command]
pub async fn style_read(state: State<'_, AppState>) -> Result<StyleReadResult, IpcError> {
    state.with_project(|p| p.style_read())
}

#[tauri::command]
pub async fn style_write(
    state: State<'_, AppState>,
    expected_instance: String,
    expected_rev: Option<String>,
    words: Vec<String>,
) -> Result<StyleReadResult, IpcError> {
    state.with_project(|p| p.style_write(&expected_instance, expected_rev.as_deref(), words))
}
