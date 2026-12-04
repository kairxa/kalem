use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use tauri::State;

use super::AppState;
use super::assets::blocking;
use crate::core::IpcError;
use crate::core::assets::decode_base64;
use crate::core::model::{
    ResearchAdded, ResearchCreated, ResearchListing, ResearchRemoved, WebClipResult,
};
use crate::core::research::net::{Fetch, HttpFetch, Limits};

static JOBS: LazyLock<Mutex<HashMap<u32, Arc<AtomicBool>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn jobs() -> std::sync::MutexGuard<'static, HashMap<u32, Arc<AtomicBool>>> {
    JOBS.lock().unwrap_or_else(|p| p.into_inner())
}

#[tauri::command]
pub async fn research_list(state: State<'_, AppState>) -> Result<ResearchListing, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.research_list()).await
}

#[tauri::command]
pub async fn research_import(
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<ResearchAdded, IpcError> {
    let _busy = crate::core::busy::hold();
    let shared = state.shared()?;
    blocking(move || shared.research_import(&paths)).await
}

#[tauri::command]
pub async fn research_add(
    state: State<'_, AppState>,
    name: String,
    data: String,
    instance: Option<String>,
) -> Result<ResearchAdded, IpcError> {
    let _busy = crate::core::busy::hold();
    let shared = state.shared()?;
    blocking(move || {
        let bytes = decode_base64(&data)?;
        shared.research_add_in(instance.as_deref(), &name, &bytes)
    })
    .await
}

#[tauri::command]
pub async fn research_note_create(
    state: State<'_, AppState>,
    title: String,
) -> Result<ResearchCreated, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.research_note_create(&title)).await
}

#[tauri::command]
pub async fn research_open(state: State<'_, AppState>, path: String) -> Result<(), IpcError> {
    if !crate::core::research::openable(&path) {
        return Err(crate::core::Error::Invalid(format!("{path} would run, not open")).into());
    }
    let shared = state.shared()?;
    let file = blocking(move || shared.research_locate(&path)).await?;
    launch(&file, false)
}

#[tauri::command]
pub async fn research_reveal(state: State<'_, AppState>, path: String) -> Result<(), IpcError> {
    let shared = state.shared()?;
    let file = blocking(move || shared.research_locate(&path)).await?;
    launch(&file, true)
}

fn launch(file: &std::path::Path, reveal: bool) -> Result<(), IpcError> {
    use std::process::Command;
    let mut cmd;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        cmd = Command::new(std::path::Path::new(&windows).join("explorer.exe"));
        if reveal {
            cmd.raw_arg(format!("/select,\"{}\"", file.display()));
        } else {
            cmd.raw_arg(format!("\"{}\"", file.display()));
        }
    }
    #[cfg(target_os = "macos")]
    {
        cmd = Command::new("/usr/bin/open");
        if reveal {
            cmd.arg("-R");
        }
        cmd.arg(file);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        cmd = Command::new("xdg-open");
        cmd.arg(if reveal {
            file.parent().unwrap_or(file)
        } else {
            file
        });
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| IpcError::from(crate::core::fs::io_err(file, e)))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[tauri::command]
pub async fn research_remove(
    state: State<'_, AppState>,
    path: String,
) -> Result<ResearchRemoved, IpcError> {
    let shared = state.shared()?;
    blocking(move || shared.research_remove(&path)).await
}

#[tauri::command]
pub async fn web_clip(
    state: State<'_, AppState>,
    url: String,
    images: bool,
    job: u32,
) -> Result<WebClipResult, IpcError> {
    if cfg!(target_os = "android") {
        return Err(crate::core::Error::NotImplemented("web clips on Android").into());
    }
    let _busy = crate::core::busy::hold();
    let shared = state.shared()?;
    let cancel = Arc::new(AtomicBool::new(false));
    jobs().insert(job, cancel.clone());
    let out = blocking(move || {
        let fetch: Arc<dyn Fetch> = match HttpFetch::new(Limits::default(), true) {
            Ok(f) => Arc::new(f),
            Err(f) => {
                return Ok(WebClipResult::Failed {
                    reason: f.reason,
                    detail: f.detail,
                });
            }
        };
        shared.web_clip(&fetch, &url, images, &cancel)
    })
    .await;
    jobs().remove(&job);
    out
}

#[tauri::command]
pub async fn web_clip_cancel(state: State<'_, AppState>, job: u32) -> Result<(), IpcError> {
    state.shared()?;
    if let Some(flag) = jobs().get(&job) {
        flag.store(true, Ordering::SeqCst);
    }
    Ok(())
}

#[tauri::command]
pub async fn web_clip_text(
    state: State<'_, AppState>,
    url: String,
    title: String,
    text: String,
) -> Result<WebClipResult, IpcError> {
    if cfg!(target_os = "android") {
        return Err(crate::core::Error::NotImplemented("web clips on Android").into());
    }
    let shared = state.shared()?;
    blocking(move || shared.web_clip_text(&url, &title, &text)).await
}
