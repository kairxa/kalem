use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::model::{BinderTree, CreatedNode, MetaPatch, NodeKind};

#[tauri::command]
pub async fn binder_tree(state: State<'_, AppState>) -> Result<BinderTree, IpcError> {
    state.with_project(|p| p.binder_tree())
}

#[tauri::command]
pub async fn node_create(
    state: State<'_, AppState>,
    parent: String,
    kind: NodeKind,
    title: String,
    index: Option<u32>,
    template: Option<String>,
    meta: Option<MetaPatch>,
) -> Result<CreatedNode, IpcError> {
    state.with_project(|p| {
        p.node_create_meta(
            &parent,
            kind,
            &title,
            index,
            template.as_deref(),
            meta.as_ref(),
        )
    })
}

#[tauri::command]
pub async fn node_move(
    state: State<'_, AppState>,
    id: String,
    parent: String,
    index: u32,
) -> Result<BinderTree, IpcError> {
    state.with_project(|p| p.node_move(&id, &parent, index))
}

#[tauri::command]
pub async fn node_rename(
    state: State<'_, AppState>,
    id: String,
    title: String,
) -> Result<BinderTree, IpcError> {
    state.with_project(|p| p.node_rename(&id, &title))
}

#[tauri::command]
pub async fn node_rename_file(
    state: State<'_, AppState>,
    id: String,
) -> Result<BinderTree, IpcError> {
    state.with_project(|p| p.node_rename_file(&id))
}

#[tauri::command]
pub async fn node_trash(state: State<'_, AppState>, id: String) -> Result<BinderTree, IpcError> {
    state.with_project(|p| p.node_trash(&id))
}

#[tauri::command]
pub async fn node_restore(state: State<'_, AppState>, id: String) -> Result<BinderTree, IpcError> {
    state.with_project(|p| p.node_restore(&id))
}

#[tauri::command]
pub async fn trash_delete(
    state: State<'_, AppState>,
    id: String,
) -> Result<crate::core::model::TrashDeleted, IpcError> {
    Ok(state.shared()?.trash_delete(&id)?)
}

#[tauri::command]
pub async fn trash_empty(
    state: State<'_, AppState>,
) -> Result<crate::core::model::TrashDeleted, IpcError> {
    Ok(state.shared()?.trash_empty()?)
}
