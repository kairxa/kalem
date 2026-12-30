use std::collections::BTreeMap;

use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::model::{
    MergeCompileChoice, MergeSeparator, SceneSplitResult, SceneUndoResult, ScenesMergePreview,
    ScenesMergeResult,
};

#[tauri::command]
pub async fn scene_split(
    state: State<'_, AppState>,
    expected_instance: String,
    id: String,
    split_utf16: u32,
    new_title: String,
    expected_body_hash: String,
    expected_file_hash: Option<String>,
) -> Result<SceneSplitResult, IpcError> {
    let shared = state.shared()?;
    tauri::async_runtime::spawn_blocking(move || {
        shared.scene_split(
            &expected_instance,
            &id,
            split_utf16,
            &new_title,
            &expected_body_hash,
            expected_file_hash.as_deref(),
        )
    })
    .await
    .map_err(|_| IpcError {
        kind: crate::core::error::ErrorKind::Internal,
        message: "scene split worker failed".into(),
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn scenes_merge_preview(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<ScenesMergePreview, IpcError> {
    let shared = state.shared()?;
    tauri::async_runtime::spawn_blocking(move || shared.scenes_merge_preview(&ids))
        .await
        .map_err(|_| IpcError {
            kind: crate::core::error::ErrorKind::Internal,
            message: "merge preview worker failed".into(),
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn scenes_merge(
    state: State<'_, AppState>,
    expected_instance: String,
    ids: Vec<String>,
    separator: MergeSeparator,
    compile_choice: Option<MergeCompileChoice>,
    expected_body_hashes: BTreeMap<String, String>,
    expected_file_hashes: BTreeMap<String, String>,
) -> Result<ScenesMergeResult, IpcError> {
    let shared = state.shared()?;
    tauri::async_runtime::spawn_blocking(move || {
        shared.scenes_merge(
            &expected_instance,
            &ids,
            separator,
            compile_choice,
            &expected_body_hashes,
            &expected_file_hashes,
        )
    })
    .await
    .map_err(|_| IpcError {
        kind: crate::core::error::ErrorKind::Internal,
        message: "scenes merge worker failed".into(),
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn scene_undo_last(
    state: State<'_, AppState>,
    expected_instance: String,
    undo_token: String,
) -> Result<SceneUndoResult, IpcError> {
    let shared = state.shared()?;
    tauri::async_runtime::spawn_blocking(move || {
        shared.scene_undo_last(&expected_instance, &undo_token)
    })
    .await
    .map_err(|_| IpcError {
        kind: crate::core::error::ErrorKind::Internal,
        message: "scene undo worker failed".into(),
    })?
    .map_err(Into::into)
}
