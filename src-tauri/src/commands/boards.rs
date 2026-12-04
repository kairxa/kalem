use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::model::{BoardData, BoardEdge, BoardInfo, BoardNode};

#[tauri::command]
pub async fn board_list(state: State<'_, AppState>) -> Result<Vec<BoardInfo>, IpcError> {
    state.with_project(|p| p.board_list())
}

#[tauri::command]
pub async fn board_read(state: State<'_, AppState>, id: String) -> Result<BoardData, IpcError> {
    state.with_project(|p| p.board_read(&id))
}

#[tauri::command]
pub async fn board_create(
    state: State<'_, AppState>,
    name: String,
    nodes: Option<Vec<BoardNode>>,
    edges: Option<Vec<BoardEdge>>,
) -> Result<BoardData, IpcError> {
    state.with_project(|p| {
        p.board_create(&name, nodes.unwrap_or_default(), edges.unwrap_or_default())
    })
}

#[tauri::command]
pub async fn board_save(
    state: State<'_, AppState>,
    id: String,
    nodes: Vec<BoardNode>,
    edges: Vec<BoardEdge>,
    expected_rev: Option<String>,
) -> Result<BoardData, IpcError> {
    state.with_project(|p| p.board_save(&id, nodes, edges, expected_rev.as_deref()))
}

#[tauri::command]
pub async fn board_rename(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Result<BoardInfo, IpcError> {
    state.with_project(|p| p.board_rename(&id, &name))
}

#[tauri::command]
pub async fn board_delete(state: State<'_, AppState>, id: String) -> Result<(), IpcError> {
    state.with_project(|p| p.board_delete(&id))
}
