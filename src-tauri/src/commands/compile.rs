use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use base64::Engine as _;
use tauri::{AppHandle, Emitter, State};

use super::AppState;
use crate::core::error::ErrorKind;
use crate::core::fs::{StdFs, io_err};
use crate::core::model::{
    CompileConfig, CompileFormat, CompilePreset, CompileResult, PdfPreviewResult,
};
use crate::core::{Error, IpcError, events, export, log};

static JOBS: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct PreviewSlotState {
    running: bool,
    pending: Option<(u64, tauri::async_runtime::Sender<PreviewPermit>)>,
}

pub(crate) struct PreviewCoordinator {
    seq: AtomicU64,
    slot: Mutex<PreviewSlotState>,
}

impl Default for PreviewCoordinator {
    fn default() -> Self {
        Self {
            seq: AtomicU64::new(0),
            slot: Mutex::new(PreviewSlotState::default()),
        }
    }
}

impl PreviewCoordinator {
    pub(super) fn bump(&self) {
        self.seq.fetch_add(1, Ordering::SeqCst);
        let mut st = self.slot.lock().unwrap_or_else(|p| p.into_inner());
        st.pending = None;
    }

    fn current(&self) -> u64 {
        self.seq.load(Ordering::SeqCst)
    }

    async fn acquire(self: &Arc<Self>) -> Option<PreviewPermit> {
        let my_seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let rx = {
            let mut st = self.slot.lock().unwrap_or_else(|p| p.into_inner());
            if self.seq.load(Ordering::SeqCst) != my_seq {
                return None;
            }
            if !st.running {
                st.running = true;
                return Some(PreviewPermit {
                    coord: Arc::clone(self),
                    seq: my_seq,
                    active: true,
                });
            }
            let (tx, rx) = tauri::async_runtime::channel(1);
            st.pending = Some((my_seq, tx));
            rx
        };
        let mut rx = rx;
        match rx.recv().await {
            Some(permit) if self.seq.load(Ordering::SeqCst) == my_seq => Some(permit),
            Some(permit) => {
                drop(permit);
                None
            }
            None => None,
        }
    }
}

struct PreviewPermit {
    coord: Arc<PreviewCoordinator>,
    seq: u64,
    active: bool,
}

impl Drop for PreviewPermit {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        let mut st = self.coord.slot.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((p_seq, tx)) = st.pending.take()
            && p_seq == self.coord.seq.load(Ordering::SeqCst)
        {
            let next = PreviewPermit {
                coord: Arc::clone(&self.coord),
                seq: p_seq,
                active: true,
            };
            match tx.try_send(next) {
                Ok(()) => return,
                Err(e) => {
                    let mut rejected = e.into_inner();
                    rejected.active = false;
                }
            }
        }
        st.running = false;
    }
}

fn superseded_preview(started: Instant) -> PdfPreviewResult {
    PdfPreviewResult {
        pdf_base64: String::new(),
        pages: 0,
        total_pages_estimated: 0,
        truncated: false,
        warnings: Vec::new(),
        superseded: true,
        ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
    }
}

#[tauri::command]
pub async fn compile_pdf_preview(
    state: State<'_, AppState>,
    preset: CompilePreset,
    max_pages: Option<u32>,
) -> Result<PdfPreviewResult, IpcError> {
    let started = Instant::now();
    if preset.format != CompileFormat::Pdf {
        return Err(Error::Invalid("PDF preview requires the PDF format".into()).into());
    }
    if let Some(ref interior) = preset.interior {
        export::pdf::validate_interior(interior, preset.page)?;
    }

    let coord = Arc::clone(&state.pdf_preview);
    let Some(permit) = coord.acquire().await else {
        return Ok(superseded_preview(started));
    };
    let my_seq = permit.seq;

    let (expected_instance, input, pre_truncated) = state.with_project(|p| {
        let inst = p.open_instance();
        let (inp, trunc) = p.compile_preview_input(
            &preset,
            export::pdf::MAX_PREVIEW_SCENES,
            export::pdf::MAX_PREVIEW_BODY_BYTES,
        )?;
        Ok((inst, inp, trunc))
    })?;
    if coord.current() != my_seq {
        return Ok(superseded_preview(started));
    }

    let pages_cap = max_pages.unwrap_or(24).clamp(1, 36);
    let coord_bg = Arc::clone(&coord);
    let rendered = tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        if coord_bg.current() != my_seq {
            return Ok(None);
        }
        let fonts = export::pdf::system_fonts();
        let out = export::pdf::render_preview_pdf_cancellable(
            &input,
            &preset,
            pages_cap,
            fonts,
            pre_truncated,
            || coord_bg.current() != my_seq,
        )?;
        Ok::<_, Error>(out)
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("PDF preview failed: {e}"),
    })??;

    let Some((pdf, pages, total_pages, truncated, warnings)) = rendered else {
        return Ok(superseded_preview(started));
    };
    let cur_instance = state.with_project(|p| Ok(p.open_instance())).ok();
    if coord.current() != my_seq || cur_instance.as_deref() != Some(expected_instance.as_str()) {
        return Ok(superseded_preview(started));
    }
    let pdf_base64 = base64::engine::general_purpose::STANDARD.encode(pdf);
    Ok(PdfPreviewResult {
        pdf_base64,
        pages,
        total_pages_estimated: total_pages,
        truncated,
        warnings,
        superseded: false,
        ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
    })
}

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
    use std::sync::Arc;

    #[test]
    fn revealing_a_missing_file_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let err = super::reveal(&dir.path().join("gone.pdf")).unwrap_err();
        assert!(matches!(err, crate::core::Error::NotFound(_)));
    }

    #[test]
    fn preview_coordinator_never_stalls_on_stale_handoff_or_cancel() {
        tauri::async_runtime::block_on(async {
            let coord = Arc::new(super::PreviewCoordinator::default());
            let a = coord.acquire().await.expect("A acquires immediately");

            let coord_b = Arc::clone(&coord);
            let b_task = tauri::async_runtime::spawn(async move { coord_b.acquire().await });
            while coord.current() < 2 {
                std::hint::spin_loop();
            }

            let coord_c = Arc::clone(&coord);
            let c_task = tauri::async_runtime::spawn(async move { coord_c.acquire().await });
            while coord.current() < 3 {
                std::hint::spin_loop();
            }

            drop(a);

            let b_res = b_task.await.unwrap();
            assert!(b_res.is_none(), "B superseded by C");
            let c_permit = c_task
                .await
                .unwrap()
                .expect("C must receive permit without stalling");
            assert_eq!(c_permit.seq, 3);
            drop(c_permit);

            let d_permit = coord
                .acquire()
                .await
                .expect("D acquires cleanly after C drops");
            assert_eq!(d_permit.seq, 4);

            let coord_e = Arc::clone(&coord);
            let e_task = tauri::async_runtime::spawn(async move { coord_e.acquire().await });
            while coord.current() < 5 {
                std::hint::spin_loop();
            }
            e_task.abort();
            let _ = e_task.await;
            drop(d_permit);

            let f_permit = coord
                .acquire()
                .await
                .expect("F acquires cleanly after cancelled waiter E");
            assert_eq!(f_permit.seq, 6);
            drop(f_permit);
        });

        tauri::async_runtime::block_on(async {
            use std::future::Future;
            use std::pin::pin;
            use std::task::{Context, Poll, Waker};

            let coord = Arc::new(super::PreviewCoordinator::default());
            let first = coord.acquire().await.expect("first permit");
            let waker = Waker::noop();
            let mut cx = Context::from_waker(waker);
            {
                let mut waiter_fut = pin!(coord.acquire());
                assert!(matches!(waiter_fut.as_mut().poll(&mut cx), Poll::Pending));
                assert_eq!(coord.current(), 2);
                drop(first);
            }
            let after = coord
                .acquire()
                .await
                .expect("post-send pre-receive drop must still release permit");
            assert_eq!(after.seq, 3);
            drop(after);
        });
    }
}
