use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::calendar::{CalendarConfig, CustomCalendar, DateInput};
use crate::core::timeline::{
    ParsedWhen, TimelineCodexPatch, TimelineEvent, TimelineEventPatch, TimelineScenePatch,
    TimelineSnapshot,
};

#[tauri::command]
pub async fn timeline_snapshot(
    state: State<'_, AppState>,
    lang: Option<String>,
) -> Result<TimelineSnapshot, IpcError> {
    state.with_project(|p| {
        p.timeline_set_lang(lang.as_deref());
        p.timeline_snapshot()
    })
}

#[tauri::command]
pub async fn timeline_parse(
    state: State<'_, AppState>,
    text: String,
) -> Result<ParsedWhen, IpcError> {
    state.with_project(|p| p.timeline_parse(&text))
}

#[tauri::command]
pub async fn timeline_compose(
    state: State<'_, AppState>,
    input: DateInput,
) -> Result<ParsedWhen, IpcError> {
    state.with_project(|p| p.timeline_compose(&input))
}

#[tauri::command]
pub async fn timeline_format(
    state: State<'_, AppState>,
    calendar: CalendarConfig,
    whens: Vec<String>,
) -> Result<Vec<String>, IpcError> {
    state.with_project(|p| p.timeline_format(&calendar, &whens))
}

#[tauri::command]
pub async fn timeline_presets() -> Result<Vec<CustomCalendar>, IpcError> {
    Ok(crate::core::project::timeline::calendar_presets())
}

#[tauri::command]
pub async fn timeline_calendar_set(
    state: State<'_, AppState>,
    calendar: CalendarConfig,
    secondary: Option<CalendarConfig>,
) -> Result<TimelineSnapshot, IpcError> {
    state.with_project(|p| p.timeline_calendar_set(&calendar, secondary.as_ref()))
}

#[tauri::command]
pub async fn timeline_event_create(
    state: State<'_, AppState>,
    event: TimelineEvent,
) -> Result<TimelineSnapshot, IpcError> {
    state.with_project(|p| p.timeline_event_create(&event))
}

#[tauri::command]
pub async fn timeline_event_update(
    state: State<'_, AppState>,
    id: String,
    patch: TimelineEventPatch,
) -> Result<TimelineSnapshot, IpcError> {
    state.with_project(|p| p.timeline_event_update(&id, &patch))
}

#[tauri::command]
pub async fn timeline_event_restore(
    state: State<'_, AppState>,
    id: String,
) -> Result<TimelineSnapshot, IpcError> {
    state.with_project(|p| p.timeline_event_restore(&id))
}

#[tauri::command]
pub async fn timeline_event_delete(
    state: State<'_, AppState>,
    id: String,
) -> Result<TimelineSnapshot, IpcError> {
    state.with_project(|p| p.timeline_event_delete(&id))
}

#[tauri::command]
pub async fn timeline_scene_set(
    state: State<'_, AppState>,
    id: String,
    patch: TimelineScenePatch,
) -> Result<TimelineSnapshot, IpcError> {
    state.with_project(|p| p.timeline_scene_set(&id, &patch))
}

#[tauri::command]
pub async fn timeline_codex_set(
    state: State<'_, AppState>,
    id: String,
    patch: TimelineCodexPatch,
) -> Result<TimelineSnapshot, IpcError> {
    state.with_project(|p| p.timeline_codex_set(&id, &patch))
}
