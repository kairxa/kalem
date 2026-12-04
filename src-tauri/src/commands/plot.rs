use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::model::{BookPatch, PlotConfig, PlotlineDef, ProjectInfo};

#[tauri::command]
pub async fn plotlines_set(
    state: State<'_, AppState>,
    plotlines: Vec<PlotlineDef>,
) -> Result<ProjectInfo, IpcError> {
    state.with_project(|p| p.plotlines_set(&plotlines))
}

#[tauri::command]
pub async fn plot_set(
    state: State<'_, AppState>,
    plot: PlotConfig,
) -> Result<ProjectInfo, IpcError> {
    state.with_project(|p| p.plot_set(&plot))
}

#[tauri::command]
pub async fn book_set(
    state: State<'_, AppState>,
    patch: BookPatch,
) -> Result<ProjectInfo, IpcError> {
    state.with_project(|p| p.book_set(&patch))
}
