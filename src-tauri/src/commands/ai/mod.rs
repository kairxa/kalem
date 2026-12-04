use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use tauri::{AppHandle, Emitter, Manager};

use super::AppState;
use super::assets::blocking;
use crate::core::ai::book::{self, Book};
use crate::core::ai::events::{AI_MEMORY_PROGRESS, AI_TASK_PROGRESS};
use crate::core::ai::http::{Endpoints, Net, Timeouts};
use crate::core::ai::model::{
    AiCodexCandidate, AiPlaceItem, AiPlaced, AiRange, AiResolved, AiSend, AiTask, AiTaskAnswer,
    AiTaskEstimate, AiUnmarked,
};
use crate::core::ai::model::{
    AiConsent, AiMcpInfo, AiMemoryBuilt, AiMemoryEstimate, AiMemoryScope, AiMemoryStatus,
    AiModelList, AiModelRef, AiOpenrouterHosts, AiOverview, AiProviderId, AiProviderStatus,
    AiSettingsPatch, AiSignedOut, AiSigninResult, AiTestResult, AiThink, SceneMemory,
};
use crate::core::ai::oauth::Browser;
use crate::core::ai::secrets::{KeyringStore, service_for};
use crate::core::ai::{Ai, mcp_info, memory};
use crate::core::ai::{codex_suggest, tasks, writes};
use crate::core::fs::StdFs;
use crate::core::model::Version;
use crate::core::{Error, IpcError};

struct SystemBrowser;

impl Browser for SystemBrowser {
    #[cfg(windows)]
    fn open(&self, url: &str) -> Result<(), String> {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (verb, file) = (wide("open"), wide(url));
        // SAFETY: both strings are NUL-terminated and live across the call.
        let h = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if h as usize > 32 {
            Ok(())
        } else {
            Err("the browser didn't open".into())
        }
    }

    #[cfg(not(windows))]
    fn open(&self, url: &str) -> Result<(), String> {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(program)
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|_| "the browser didn't open".into())
    }
}

static AI: OnceLock<Arc<Ai>> = OnceLock::new();

fn ai_dir(app: &AppHandle) -> Result<PathBuf, Error> {
    let base = app.path().app_data_dir().map_err(|e| Error::Io {
        path: "app data".into(),
        source: std::io::Error::other(format!("no app data folder: {e}")),
    })?;
    Ok(match crate::profile() {
        Some(p) => base.join("profiles").join(p),
        None => base,
    })
}

fn ai(app: &AppHandle) -> Result<Arc<Ai>, Error> {
    if let Some(a) = AI.get() {
        return Ok(a.clone());
    }
    let dir = ai_dir(app)?;
    let profile = crate::profile();
    let made = Ai::new(
        dir,
        Arc::new(StdFs),
        Arc::new(KeyringStore::new(&service_for(
            &app.config().identifier,
            profile.as_deref(),
        ))),
        Net::new(Endpoints::default(), Timeouts::default(), true),
        Arc::new(SystemBrowser),
    );
    Ok(AI.get_or_init(|| Arc::new(made)).clone())
}

fn project_id(app: &AppHandle) -> Result<String, Error> {
    let state = app.state::<AppState>();
    let guard = state.lock();
    let p = guard.as_ref().ok_or(Error::NoProject)?;
    Ok(p.snapshot()?.project.id)
}

fn open_book(app: &AppHandle) -> Result<(Book, PathBuf), Error> {
    let state = app.state::<AppState>();
    let guard = state.lock();
    let p = guard.as_ref().ok_or(Error::NoProject)?;
    Ok((book::from_project(p, &StdFs)?, p.root()))
}

#[tauri::command]
pub async fn ai_overview(app: AppHandle) -> Result<AiOverview, IpcError> {
    blocking(move || ai(&app)?.overview()).await
}

#[tauri::command]
pub async fn ai_settings_set(
    app: AppHandle,
    patch: AiSettingsPatch,
) -> Result<AiOverview, IpcError> {
    blocking(move || ai(&app)?.settings_set(&patch)).await
}

#[tauri::command]
pub async fn ai_key_set(
    app: AppHandle,
    provider: AiProviderId,
    key: String,
) -> Result<AiProviderStatus, IpcError> {
    blocking(move || ai(&app)?.key_set(provider, &key)).await
}

#[tauri::command]
pub async fn ai_key_clear(
    app: AppHandle,
    provider: AiProviderId,
) -> Result<AiProviderStatus, IpcError> {
    blocking(move || ai(&app)?.key_clear(provider)).await
}

#[tauri::command]
pub async fn ai_signin(
    app: AppHandle,
    provider: AiProviderId,
    job: u32,
) -> Result<AiSigninResult, IpcError> {
    blocking(move || ai(&app)?.signin(provider, job)).await
}

#[tauri::command]
pub async fn ai_signin_cancel(app: AppHandle, job: u32) -> Result<(), IpcError> {
    blocking(move || {
        ai(&app)?.signins.cancel(job);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn ai_signout(app: AppHandle, provider: AiProviderId) -> Result<AiSignedOut, IpcError> {
    blocking(move || ai(&app)?.signout(provider)).await
}

#[tauri::command]
pub async fn ai_models(
    app: AppHandle,
    provider: AiProviderId,
    refresh: bool,
) -> Result<AiModelList, IpcError> {
    blocking(move || ai(&app)?.models(provider, refresh)).await
}

#[tauri::command]
pub async fn ai_openrouter_hosts(
    app: AppHandle,
    model: String,
) -> Result<AiOpenrouterHosts, IpcError> {
    blocking(move || Ok(ai(&app)?.openrouter_hosts(&model))).await
}

#[tauri::command]
pub async fn ai_test(app: AppHandle, model: AiModelRef) -> Result<AiTestResult, IpcError> {
    blocking(move || ai(&app)?.test(&model)).await
}

#[tauri::command]
pub async fn ai_consent(app: AppHandle, provider: AiProviderId) -> Result<AiConsent, IpcError> {
    blocking(move || ai(&app)?.consent(&project_id(&app)?, provider)).await
}

#[tauri::command]
pub async fn ai_consent_grant(
    app: AppHandle,
    provider: AiProviderId,
    sends: Vec<AiSend>,
) -> Result<AiConsent, IpcError> {
    blocking(move || {
        let (project, lore) = {
            let state = app.state::<AppState>();
            let guard = state.lock();
            let p = guard.as_ref().ok_or(Error::NoProject)?;
            let lore = p
                .codex_list()?
                .iter()
                .any(|e| e.kind == crate::core::model::CodexKind::Lore);
            (p.snapshot()?.project.id, lore)
        };
        ai(&app)?.consent_grant(&project, provider, &sends, lore)
    })
    .await
}

#[tauri::command]
pub async fn ai_consent_revoke(
    app: AppHandle,
    provider: AiProviderId,
) -> Result<AiConsent, IpcError> {
    blocking(move || ai(&app)?.consent_revoke(&project_id(&app)?, provider)).await
}

#[tauri::command]
pub async fn ai_memory_status(app: AppHandle) -> Result<AiMemoryStatus, IpcError> {
    blocking(move || {
        let (book, root) = open_book(&app)?;
        ai(&app)?.memory_status(&book, &root)
    })
    .await
}

#[tauri::command]
pub async fn ai_memory_estimate(
    app: AppHandle,
    model: AiModelRef,
    scope: AiMemoryScope,
) -> Result<AiMemoryEstimate, IpcError> {
    blocking(move || {
        let (book, root) = open_book(&app)?;
        ai(&app)?.memory_estimate(&book, &root, &model, scope)
    })
    .await
}

#[tauri::command]
pub async fn ai_memory_build(
    app: AppHandle,
    model: AiModelRef,
    scope: AiMemoryScope,
    job: u32,
) -> Result<AiMemoryBuilt, IpcError> {
    let _busy = crate::core::busy::hold();
    blocking(move || {
        let (book, root) = open_book(&app)?;
        let emitter = app.clone();
        let mut progress = move |p| {
            let _ = emitter.emit(AI_MEMORY_PROGRESS, p);
        };
        let known_now = || {
            let state = app.state::<AppState>();
            let guard = state.lock();
            let p = guard.as_ref().filter(|p| p.root() == root)?;
            book::known_ids(p).ok().flatten()
        };
        ai(&app)?.memory_build(&book, &root, &model, scope, job, &known_now, &mut progress)
    })
    .await
}

#[tauri::command]
pub async fn ai_memory_cancel(app: AppHandle, job: u32) -> Result<(), IpcError> {
    blocking(move || {
        ai(&app)?.memory_cancel(job);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn ai_memory_read(app: AppHandle, id: String) -> Result<Option<SceneMemory>, IpcError> {
    blocking(move || {
        let root = app.state::<AppState>().root().ok_or(Error::NoProject)?;
        Ok(memory::read(&StdFs, &root, &id))
    })
    .await
}

#[tauri::command]
pub async fn ai_memory_clear(app: AppHandle) -> Result<AiMemoryStatus, IpcError> {
    blocking(move || {
        let (book, root) = open_book(&app)?;
        ai(&app)?.memory_clear(&book, &root)
    })
    .await
}

#[tauri::command]
pub async fn ai_task_estimate(
    app: AppHandle,
    model: AiModelRef,
    task: AiTask,
    think: Option<AiThink>,
) -> Result<AiTaskEstimate, IpcError> {
    blocking(move || {
        let (book, root) = open_book(&app)?;
        ai(&app)?.task_estimate_at(&book, &root, &model, &task, think)
    })
    .await
}

#[tauri::command]
pub async fn ai_task_run(
    app: AppHandle,
    model: AiModelRef,
    task: AiTask,
    think: Option<AiThink>,
    job: u32,
) -> Result<AiTaskAnswer, IpcError> {
    let _busy = crate::core::busy::hold();
    blocking(move || {
        let (book, root) = open_book(&app)?;
        let emitter = app.clone();
        let mut progress = move |p| {
            let _ = emitter.emit(AI_TASK_PROGRESS, p);
        };
        ai(&app)?.run_task_at(&book, &root, &model, &task, think, job, &mut progress)
    })
    .await
}

#[tauri::command]
pub async fn ai_task_cancel(app: AppHandle, job: u32) -> Result<(), IpcError> {
    blocking(move || {
        ai(&app)?.task_cancel(job);
        Ok(())
    })
    .await
}

fn with_project<T>(
    app: &AppHandle,
    f: impl FnOnce(&crate::core::project::Project) -> crate::core::Result<T>,
) -> Result<T, Error> {
    let state = app.state::<AppState>();
    let guard = state.lock();
    let p = guard.as_ref().ok_or(Error::NoProject)?;
    f(p)
}

#[tauri::command]
pub async fn ai_place(
    app: AppHandle,
    doc: String,
    base_hash: String,
    items: Vec<AiPlaceItem>,
    title: String,
    range: Option<AiRange>,
) -> Result<AiPlaced, IpcError> {
    blocking(move || {
        with_project(&app, |p| {
            writes::place(p, &doc, &base_hash, &items, &title, range.as_ref())
        })
    })
    .await
}

#[tauri::command]
pub async fn ai_resolve(
    app: AppHandle,
    doc: String,
    base_hash: String,
    body: String,
    accepted: bool,
    title: String,
) -> Result<AiResolved, IpcError> {
    blocking(move || {
        with_project(&app, |p| {
            writes::resolve(p, &doc, &base_hash, &body, accepted, &title)
        })
    })
    .await
}

#[tauri::command]
pub async fn ai_commit(app: AppHandle, title: String) -> Result<Option<Version>, IpcError> {
    blocking(move || with_project(&app, |p| writes::commit(p, &title))).await
}

#[tauri::command]
pub async fn ai_unmark(
    app: AppHandle,
    ids: Vec<String>,
    title: String,
) -> Result<AiUnmarked, IpcError> {
    blocking(move || with_project(&app, |p| writes::unmark(p, &ids, &title))).await
}

#[tauri::command]
pub async fn ai_codex_candidates(app: AppHandle) -> Result<Vec<AiCodexCandidate>, IpcError> {
    blocking(move || {
        let (book, root) = open_book(&app)?;
        let (_, all) = tasks::memories(&StdFs, &root, &book);
        let dismissed = codex_suggest::dismissed(&StdFs, &root);
        Ok(codex_suggest::candidates(&book, &all, &dismissed))
    })
    .await
}

#[tauri::command]
pub async fn ai_codex_dismiss(app: AppHandle, names: Vec<String>) -> Result<(), IpcError> {
    blocking(move || {
        let root = app.state::<AppState>().root().ok_or(Error::NoProject)?;
        codex_suggest::dismiss(&StdFs, &root, &names)
    })
    .await
}

#[tauri::command]
pub async fn ai_mcp_info(app: AppHandle) -> Result<AiMcpInfo, IpcError> {
    let name = if cfg!(windows) {
        "kalem-mcp.exe"
    } else {
        "kalem-mcp"
    };
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(name)))
        .unwrap_or_else(|| PathBuf::from(name));
    let exists = exe.is_file();
    let project = app
        .state::<AppState>()
        .root()
        .map(|r| r.to_string_lossy().into_owned());
    Ok(mcp_info::info(
        &exe.to_string_lossy(),
        exists,
        project.as_deref(),
    ))
}
