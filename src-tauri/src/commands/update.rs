#[cfg(desktop)]
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};

use semver::Version;
use tauri::{AppHandle, Emitter, Manager};

#[cfg(desktop)]
use super::AppState;
use crate::core::error::ErrorKind;
#[cfg(desktop)]
use crate::core::update::Source;
use crate::core::update::{self, Engine, UpdateRestart, UpdateSettingsPatch, UpdateStatus};
use crate::core::{IpcError, events, log};
#[cfg(desktop)]
use crate::update_source::{EXITING, LAST, PluginSource, failure_of};

static ENGINE: OnceLock<Arc<Engine>> = OnceLock::new();

pub(super) fn dir(app: &AppHandle) -> std::path::PathBuf {
    let base = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("kalem-update"));
    match crate::profile() {
        Some(p) => base.join("profiles").join(p),
        None => base,
    }
}

fn running(app: &AppHandle) -> Version {
    let v = app.package_info().version.to_string();
    Version::parse(&v).unwrap_or_else(|_| Version::new(0, 0, 0))
}

fn engine(app: &AppHandle) -> Arc<Engine> {
    ENGINE
        .get_or_init(|| {
            let handle = app.clone();
            Engine::new(
                Arc::new(crate::core::fs::StdFs),
                dir(app),
                running(app),
                crate::current_flavour(),
                update::disabled_here(crate::preview_build()),
                Box::new(chrono::Utc::now),
                Box::new(move |status: &UpdateStatus| {
                    if handle.emit(events::UPDATE_CHANGED, status).is_err() {
                        log("update: event not sent");
                    }
                }),
            )
        })
        .clone()
}

#[tauri::command]
pub async fn update_status(app: AppHandle) -> Result<UpdateStatus, IpcError> {
    Ok(engine(&app).status())
}

#[tauri::command]
pub async fn update_settings_set(
    app: AppHandle,
    patch: UpdateSettingsPatch,
) -> Result<UpdateStatus, IpcError> {
    Ok(engine(&app).set_settings(patch))
}

#[cfg(desktop)]
#[tauri::command]
pub async fn update_check(app: AppHandle, manual: bool) -> Result<UpdateStatus, IpcError> {
    let engine = engine(&app);
    let source: Arc<dyn Source> = Arc::new(PluginSource::new(app.clone()));
    tauri::async_runtime::spawn_blocking(move || engine.check(source, manual))
        .await
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("the check didn't finish: {e}"),
        })
}

#[cfg(desktop)]
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<UpdateStatus, IpcError> {
    let engine = engine(&app);
    let handle = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        let reopen = state.root().map(|r| r.to_string_lossy().into_owned());
        let update = LAST.lock().unwrap_or_else(|p| p.into_inner()).clone();
        update::install_sequence(
            &engine,
            reopen,
            crate::core::busy::any(),
            update::InstallSteps {
                close: Box::new(|| state.close_project()),
                save: Box::new(|| save_stores(&handle)),
                run: Box::new(move |bytes| match update {
                    Some(u) => u.install(bytes).map_err(|e| {
                        log(&format!(
                            "update: install failed ({})",
                            update::failure_word(failure_of(&e))
                        ));
                    }),
                    None => Err(()),
                }),
                hook_ran: Box::new(|| EXITING.load(Ordering::SeqCst)),
            },
        )
        .map(|o| (o, engine.status()))
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("the installer didn't start: {e}"),
    })?;
    match outcome {
        Err(update::InstallRefusal::NotReady) => Err(IpcError {
            kind: ErrorKind::Invalid,
            message: "no update is ready to install".into(),
        }),
        Err(update::InstallRefusal::Busy) => Err(IpcError {
            kind: ErrorKind::Busy,
            message: "a long job is still running".into(),
        }),
        Ok((update::InstallOutcome::FailedBeforeHook(status), _)) => Ok(status),
        Ok((update::InstallOutcome::FailedAfterHook, status)) => {
            app.request_restart();
            Ok(status)
        }
        Ok((update::InstallOutcome::Started, status)) => Ok(status),
    }
}

#[cfg(mobile)]
#[tauri::command]
pub async fn update_check(app: AppHandle, manual: bool) -> Result<UpdateStatus, IpcError> {
    let _ = manual;
    Ok(engine(&app).status())
}

#[cfg(mobile)]
#[tauri::command]
pub async fn update_install() -> Result<UpdateStatus, IpcError> {
    Err(IpcError {
        kind: ErrorKind::Invalid,
        message: "no update is ready to install".into(),
    })
}

#[tauri::command]
pub async fn update_take_restart(app: AppHandle) -> Result<Option<UpdateRestart>, IpcError> {
    Ok(engine(&app).take_restart())
}

#[cfg(desktop)]
fn save_stores(app: &AppHandle) {
    use tauri_plugin_window_state::{AppHandleExt, StateFlags};
    if app.save_window_state(StateFlags::all()).is_err() {
        log("update: window state not saved");
    }
}
