use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::model::{DocMeta, DocRead, MetaPatch, WriteResult};

#[cfg(all(test, feature = "sync-test-hooks"))]
pub(crate) fn test_editor_handler()
-> impl Fn(tauri::ipc::Invoke<tauri::test::MockRuntime>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![doc_read, doc_write]
}

#[tauri::command]
pub async fn doc_read(state: State<'_, AppState>, id: String) -> Result<DocRead, IpcError> {
    state.with_project(|p| p.doc_read(&id))
}

#[tauri::command]
pub async fn doc_write(
    state: State<'_, AppState>,
    id: String,
    body: String,
    base_hash: String,
) -> Result<WriteResult, IpcError> {
    let write = || state.with_project(|p| p.doc_write(&id, &body, &base_hash));
    #[cfg(all(test, feature = "sync"))]
    {
        let timing = state.write_timing.lock().unwrap().take();
        if let Some(timing) = timing {
            let (result, breakdown) = crate::core::timing_hooks::waits::capture(write);
            timing.send(breakdown).unwrap();
            return result;
        }
    }
    write()
}

#[tauri::command]
pub async fn doc_set_meta(
    state: State<'_, AppState>,
    id: String,
    patch: MetaPatch,
) -> Result<DocMeta, IpcError> {
    state.with_project(|p| p.doc_set_meta(&id, &patch))
}

#[tauri::command]
pub async fn recovery_save(
    state: State<'_, AppState>,
    id: String,
    title: String,
    body: String,
) -> Result<String, IpcError> {
    state.with_project(|p| p.recovery_save(&id, &title, &body))
}
