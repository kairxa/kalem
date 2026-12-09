use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::model::{PrevChapterEnd, StoryboardDefaults};

#[tauri::command]
pub fn project_storyboard_set(
    state: State<'_, AppState>,
    defaults: StoryboardDefaults,
) -> Result<StoryboardDefaults, IpcError> {
    state.with_project(|p| p.storyboard_set(&defaults))
}

#[tauri::command]
pub fn storyboard_prev_chapter_end(
    state: State<'_, AppState>,
    doc_id: String,
) -> Result<Option<PrevChapterEnd>, IpcError> {
    state.with_project(|p| p.storyboard_prev_chapter_end(&doc_id))
}
