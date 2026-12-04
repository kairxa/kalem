use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::model::{
    Alias, CodexCreated, CodexEntry, CodexKind, CodexKindMade, CodexKindMove, CodexKindPatch,
    CodexPatch, CodexPattern, GeneratedName, Ink, Mention, ProjectInfo, TemplateInfo,
};

#[tauri::command]
pub async fn codex_list(state: State<'_, AppState>) -> Result<Vec<CodexEntry>, IpcError> {
    state.with_project(|p| p.codex_list())
}

#[tauri::command]
pub async fn codex_create(
    state: State<'_, AppState>,
    kind: CodexKind,
    custom_kind: Option<String>,
    title: String,
    aliases: Vec<Alias>,
    template: Option<String>,
) -> Result<CodexCreated, IpcError> {
    state.with_project(|p| {
        p.codex_create_of(
            kind,
            custom_kind.as_deref(),
            &title,
            &aliases,
            template.as_deref(),
        )
    })
}

#[tauri::command]
pub async fn codex_kind_create(
    state: State<'_, AppState>,
    name: String,
    color: Ink,
) -> Result<CodexKindMade, IpcError> {
    state.with_project(|p| p.codex_kind_create(&name, color))
}

#[tauri::command]
pub async fn codex_kind_set(
    state: State<'_, AppState>,
    id: String,
    patch: CodexKindPatch,
) -> Result<ProjectInfo, IpcError> {
    state.with_project(|p| p.codex_kind_set(&id, &patch))
}

#[tauri::command]
pub async fn codex_kind_delete(
    state: State<'_, AppState>,
    id: String,
    move_to: Option<CodexKindMove>,
) -> Result<ProjectInfo, IpcError> {
    state.with_project(|p| p.codex_kind_delete(&id, move_to.as_ref()))
}

#[tauri::command]
pub async fn codex_set(
    state: State<'_, AppState>,
    id: String,
    patch: CodexPatch,
) -> Result<CodexEntry, IpcError> {
    state.with_project(|p| p.codex_set(&id, &patch))
}

#[tauri::command]
pub async fn codex_from_name(
    state: State<'_, AppState>,
    name: GeneratedName,
) -> Result<CodexCreated, IpcError> {
    state.with_project(|p| p.codex_from_name(&name))
}

#[tauri::command]
pub async fn codex_patterns(state: State<'_, AppState>) -> Result<Vec<CodexPattern>, IpcError> {
    state.with_project(|p| p.codex_patterns())
}

#[tauri::command]
pub async fn mentions(
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<Vec<Mention>, IpcError> {
    state.with_project(|p| p.mentions(&entry_id))
}

#[tauri::command]
pub async fn templates_list(state: State<'_, AppState>) -> Result<Vec<TemplateInfo>, IpcError> {
    state.with_project(|p| p.templates_list())
}

#[tauri::command]
pub async fn template_save(
    state: State<'_, AppState>,
    from: String,
    title: String,
) -> Result<Vec<TemplateInfo>, IpcError> {
    state.with_project(|p| p.template_save(&from, &title))
}
