use tauri::State;

use super::AppState;
use crate::core::model::{
    CodexEntry, FamilyCreated, FamilyPlan, FamilyRelation, FamilyRequest, FamilySuggestion,
};
use crate::core::{IpcError, names};

#[tauri::command]
pub async fn family_suggest(request: FamilyRequest) -> Result<FamilySuggestion, IpcError> {
    Ok(names::family::suggest(
        names::data(),
        names::family::rules(),
        &request,
        names::clock_seed(),
    )?)
}

#[tauri::command]
pub async fn family_create(
    state: State<'_, AppState>,
    plan: FamilyPlan,
) -> Result<FamilyCreated, IpcError> {
    state.with_project(|p| p.family_create(&plan))
}

#[tauri::command]
pub async fn codex_family_link(
    state: State<'_, AppState>,
    from_id: String,
    relation: FamilyRelation,
    of_id: String,
) -> Result<Vec<CodexEntry>, IpcError> {
    state.with_project(|p| p.codex_family_link(&from_id, relation, &of_id))
}

#[tauri::command]
pub async fn codex_family_unlink(
    state: State<'_, AppState>,
    a_id: String,
    b_id: String,
    relation: Option<FamilyRelation>,
) -> Result<Vec<CodexEntry>, IpcError> {
    state.with_project(|p| p.codex_family_unlink(&a_id, &b_id, relation))
}
