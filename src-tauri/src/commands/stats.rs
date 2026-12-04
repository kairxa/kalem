use tauri::{AppHandle, State};
use tauri_plugin_store::StoreExt;

use super::AppState;
use crate::core::model::{ProjectInfo, SessionMode, SessionStatus, StatsSeries, Targets};
use crate::core::stats::{device_id, valid_device_id};
use crate::core::{IpcError, log};

const DEVICE_KEY: &str = "id";

#[tauri::command]
pub async fn targets_set(
    state: State<'_, AppState>,
    targets: Targets,
) -> Result<ProjectInfo, IpcError> {
    state.with_project(|p| p.targets_set(&targets))
}

#[tauri::command]
pub async fn session_status(
    state: State<'_, AppState>,
    mode: SessionMode,
) -> Result<SessionStatus, IpcError> {
    state.with_project(|p| p.session_status(mode))
}

#[tauri::command]
pub async fn stats_series(state: State<'_, AppState>, days: u32) -> Result<StatsSeries, IpcError> {
    Ok(state.shared()?.stats_series(days)?)
}

fn device_store() -> String {
    match crate::profile() {
        Some(p) => format!("device-{p}.json"),
        None => "device.json".into(),
    }
}

pub(super) fn device(app: &AppHandle) -> String {
    let store = match app.store(device_store()) {
        Ok(s) => s,
        Err(e) => {
            log(&format!("device store unavailable: {e}"));
            return new_device_id();
        }
    };
    if let Some(id) = store
        .get(DEVICE_KEY)
        .and_then(|v| v.as_str().map(str::to_string))
        .filter(|id| valid_device_id(id))
    {
        return id;
    }
    let id = new_device_id();
    store.set(DEVICE_KEY, serde_json::Value::String(id.clone()));
    if let Err(e) = store.save() {
        log(&format!("device id not saved: {e}"));
    }
    id
}

fn new_device_id() -> String {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default();
    let suffix: String = crate::core::project::ids::new_id(|_| false)
        .chars()
        .take(4)
        .collect();
    device_id(&host, &suffix)
}
