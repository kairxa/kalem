use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use tauri::{AppHandle, Emitter, Manager};

use super::assets::blocking;
use crate::core::packs::{HttpPackSource, PackEngine, PackId, PacksStatus};
use crate::core::thesaurus::ThesaurusResult;
use crate::core::{IpcError, events, log};

static ENGINE: OnceLock<Arc<PackEngine>> = OnceLock::new();

fn packs_root(app: &AppHandle) -> Result<PathBuf, IpcError> {
    let base = app
        .path()
        .app_local_data_dir()
        .map_err(|e| crate::core::Error::Io {
            path: PathBuf::from("app_local_data_dir"),
            source: std::io::Error::other(e.to_string()),
        })?;
    #[cfg(desktop)]
    if let Some(p) = crate::profile() {
        return Ok(base.join("profiles").join(p));
    }
    Ok(base)
}

fn pubkey_from_config(app: &AppHandle) -> String {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|v| v.get("pubkey"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

fn engine(app: &AppHandle) -> Result<Arc<PackEngine>, IpcError> {
    if let Some(existing) = ENGINE.get() {
        return Ok(existing.clone());
    }
    let root = packs_root(app)?;
    let handle = app.clone();
    let created = PackEngine::new(
        Arc::new(crate::core::fs::StdFs),
        root,
        pubkey_from_config(app),
        Box::new(chrono::Utc::now),
        Box::new(move |status: &PacksStatus| {
            if handle.emit(events::PACKS_CHANGED, status).is_err() {
                log("packs: event not sent");
            }
        }),
    );
    Ok(ENGINE.get_or_init(|| created).clone())
}

#[tauri::command]
pub async fn packs_status(app: AppHandle) -> Result<PacksStatus, IpcError> {
    let engine = engine(&app)?;
    blocking(move || Ok(engine.status())).await
}

#[tauri::command]
pub async fn pack_download(app: AppHandle, id: PackId) -> Result<PacksStatus, IpcError> {
    let engine = engine(&app)?;
    let source = Arc::new(HttpPackSource::production());
    blocking(move || Ok(engine.start_download(id, source))).await
}

#[tauri::command]
pub async fn pack_cancel(app: AppHandle, id: PackId) -> Result<PacksStatus, IpcError> {
    Ok(engine(&app)?.cancel(id))
}

#[tauri::command]
pub async fn pack_import(
    app: AppHandle,
    id: PackId,
    path: String,
    signature_path: Option<String>,
) -> Result<PacksStatus, IpcError> {
    let engine = engine(&app)?;
    let pack = PathBuf::from(path);
    let sig = signature_path.map(PathBuf::from);
    blocking(move || engine.import_local(id, &pack, sig.as_deref())).await
}

#[tauri::command]
pub async fn pack_remove(app: AppHandle, id: PackId) -> Result<PacksStatus, IpcError> {
    let engine = engine(&app)?;
    blocking(move || engine.remove(id)).await
}

#[tauri::command]
pub async fn pack_wasm_bytes(app: AppHandle, id: PackId) -> Result<String, IpcError> {
    let engine = engine(&app)?;
    blocking(move || engine.read_wasm_base64(id)).await
}

#[tauri::command]
pub async fn pack_grammar_json(app: AppHandle, id: PackId) -> Result<String, IpcError> {
    let engine = engine(&app)?;
    blocking(move || engine.read_grammar_json(id)).await
}

#[tauri::command]
pub async fn pack_dict_add(app: AppHandle, word: String) -> Result<PacksStatus, IpcError> {
    let engine = engine(&app)?;
    blocking(move || engine.add_custom_word(&word)).await
}

#[tauri::command]
pub async fn pack_dict_remove(app: AppHandle, word: String) -> Result<PacksStatus, IpcError> {
    let engine = engine(&app)?;
    blocking(move || engine.remove_custom_word(&word)).await
}

#[tauri::command]
pub async fn pack_rule_ignore(app: AppHandle, rule: String) -> Result<PacksStatus, IpcError> {
    let engine = engine(&app)?;
    blocking(move || engine.ignore_rule(&rule)).await
}

#[tauri::command]
pub async fn pack_rule_restore(app: AppHandle, rule: String) -> Result<PacksStatus, IpcError> {
    let engine = engine(&app)?;
    blocking(move || engine.restore_rule(&rule)).await
}

#[tauri::command]
pub async fn thesaurus_lookup(
    app: AppHandle,
    word: String,
    lang: Option<String>,
) -> Result<ThesaurusResult, IpcError> {
    let engine = engine(&app)?;
    blocking(move || engine.lookup_thesaurus(&word, lang.as_deref())).await
}
