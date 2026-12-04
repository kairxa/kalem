use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use tauri::{AppHandle, Emitter, State};

use super::AppState;
use crate::core::error::ErrorKind;
use crate::core::fs::{StdFs, io_err};
use crate::core::model::{CompileConfig, CompilePreset, CompileResult};
use crate::core::{Error, IpcError, events, export, log};

static JOBS: AtomicU32 = AtomicU32::new(0);

#[tauri::command]
pub async fn compile_config(state: State<'_, AppState>) -> Result<CompileConfig, IpcError> {
    state.with_project(|p| p.compile_config())
}

#[tauri::command]
pub async fn compile_config_set(
    state: State<'_, AppState>,
    config: CompileConfig,
) -> Result<CompileConfig, IpcError> {
    state.with_project(|p| p.compile_config_set(&config))
}

#[tauri::command]
pub async fn compile(
    app: AppHandle,
    state: State<'_, AppState>,
    preset: CompilePreset,
    path: String,
) -> Result<CompileResult, IpcError> {
    let _busy = crate::core::busy::hold();
    let target = PathBuf::from(&path);
    let input = state.with_project(|p| p.compile_input_for(&preset, &target))?;
    let job = JOBS.fetch_add(1, Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn_blocking(move || {
        let mut emit = |progress| {
            if let Err(e) = app.emit(events::COMPILE_PROGRESS, progress) {
                log(&format!("compile progress not emitted: {e}"));
            }
        };
        export::compile_to(
            &input,
            &preset,
            &target,
            &StdFs,
            export::pdf::system_fonts(),
            job,
            &mut emit,
        )
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("compile failed: {e}"),
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn compile_reveal(path: String) -> Result<(), IpcError> {
    Ok(reveal(Path::new(&path))?)
}

fn reveal(path: &Path) -> crate::core::Result<()> {
    if !path.is_file() {
        return Err(Error::NotFound(path.display().to_string()));
    }
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("explorer.exe");
        c.arg(format!("/select,{}", path.display()));
        c
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg("-R").arg(path);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path.parent().unwrap_or(path));
        c
    };
    cmd.spawn().map(drop).map_err(|e| io_err(path, e))
}

#[cfg(test)]
mod tests {
    #[test]
    fn revealing_a_missing_file_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let err = super::reveal(&dir.path().join("gone.pdf")).unwrap_err();
        assert!(matches!(err, crate::core::Error::NotFound(_)));
    }
}
