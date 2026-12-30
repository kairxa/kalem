use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tauri::State;

use super::{AppState, DocxReviewSlot};
use crate::core::error::ErrorKind;
use crate::core::export::web_copy;
use crate::core::model::{
    DocxReviewApplyRequest, DocxReviewApplyResult, DocxReviewPlan, WebCopyRequest, WebCopyResult,
};
use crate::core::ooxml::{self, DocxReadOptions};
use crate::core::project::docx_review::{
    ApplyOutcome, DocxReviewSession, apply_docx_review_checked, inspect_snapshot,
    snapshot_for_docx_review,
};
use crate::core::{Error, IpcError};

struct InFlightGuard {
    slot: Arc<Mutex<DocxReviewSlot>>,
    open_gen_atomic: Arc<AtomicU64>,
    open_gen: u64,
    session: Option<DocxReviewSession>,
    restore_on_finish: bool,
    released: bool,
}

impl InFlightGuard {
    fn new(
        slot: Arc<Mutex<DocxReviewSlot>>,
        open_gen_atomic: Arc<AtomicU64>,
        open_gen: u64,
        session: DocxReviewSession,
    ) -> Self {
        Self {
            slot,
            open_gen_atomic,
            open_gen,
            session: Some(session),
            restore_on_finish: false,
            released: false,
        }
    }

    fn finish_refused(mut self) {
        self.restore_on_finish = true;
        self.release();
    }

    fn finish_done(mut self) {
        self.restore_on_finish = false;
        self.session = None;
        self.release();
    }

    fn release(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        let mut slot = self.slot.lock().unwrap_or_else(|p| p.into_inner());
        slot.in_flight = false;
        if self.restore_on_finish
            && self.open_gen_atomic.load(Ordering::SeqCst) == self.open_gen
            && slot.session.is_none()
            && let Some(sess) = self.session.take()
        {
            slot.open_gen = self.open_gen;
            slot.session = Some(sess);
        }
    }
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.release();
    }
}

fn install_review_session(
    state: &AppState,
    open_gen: u64,
    my_inspect_gen: u64,
    expected_instance: &str,
    current_instance: Option<&str>,
    session: DocxReviewSession,
) -> Result<(), IpcError> {
    let mut slot = state.docx_review.lock().unwrap_or_else(|p| p.into_inner());
    let cur_open_gen = state.open_gen_now();
    if cur_open_gen != open_gen
        || current_instance != Some(expected_instance)
        || slot.inspect_gen != my_inspect_gen
        || slot.in_flight
    {
        return Err(Error::Invalid("project_changed".into()).into());
    }
    slot.open_gen = open_gen;
    slot.session = Some(session);
    Ok(())
}

fn claim_review_session(
    state: &AppState,
    open_gen: u64,
    req: &DocxReviewApplyRequest,
) -> Result<(DocxReviewSession, InFlightGuard), IpcError> {
    let mut slot = state.docx_review.lock().unwrap_or_else(|p| p.into_inner());
    if slot.in_flight {
        return Err(Error::Invalid("review_apply_in_flight".into()).into());
    }
    let session = match slot.session.as_ref() {
        Some(s)
            if slot.open_gen == open_gen
                && s.review_token == req.review_token
                && s.project_instance == req.expected_instance =>
        {
            slot.in_flight = true;
            slot.session.take().expect("checked Some")
        }
        _ => {
            return Err(Error::Invalid("review_session_inactive".into()).into());
        }
    };
    let guard = InFlightGuard::new(
        Arc::clone(&state.docx_review),
        Arc::clone(&state.open_gen_atomic),
        open_gen,
        session.clone(),
    );
    Ok((session, guard))
}

#[tauri::command]
pub async fn docx_review_inspect(
    state: State<'_, AppState>,
    path: String,
) -> Result<DocxReviewPlan, IpcError> {
    let my_inspect_gen = {
        let mut slot = state.docx_review.lock().unwrap_or_else(|p| p.into_inner());
        slot.inspect_gen = slot.inspect_gen.wrapping_add(1);
        slot.inspect_gen
    };
    let (open_gen, snap) = state.with_project(|p| {
        let snap = snapshot_for_docx_review(p)?;
        let og = state.open_gen_now();
        Ok((og, snap))
    })?;
    let expected_instance = snap.project_instance.clone();
    let target = PathBuf::from(&path);
    let source_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "edited.docx".into());

    let (plan, session) = tauri::async_runtime::spawn_blocking(move || {
        let parsed = ooxml::read_docx_file(&target, DocxReadOptions { load_media: false })?;
        inspect_snapshot(&snap, &parsed, &source_name)
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("docx inspect failed: {e}"),
    })??;

    let current_instance = state.with_project(|p| Ok(p.open_instance())).ok();
    install_review_session(
        &state,
        open_gen,
        my_inspect_gen,
        &expected_instance,
        current_instance.as_deref(),
        session,
    )?;
    Ok(plan)
}

#[tauri::command]
pub async fn docx_review_apply(
    state: State<'_, AppState>,
    req: DocxReviewApplyRequest,
) -> Result<DocxReviewApplyResult, IpcError> {
    let _busy = crate::core::busy::hold();
    let (shared, open_gen) = state.shared_with_gen()?;
    let (session, guard) = claim_review_session(&state, open_gen, &req)?;

    let og_atomic = Arc::clone(&state.open_gen_atomic);
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let is_still_open = move || og_atomic.load(Ordering::SeqCst) == open_gen;
        let out = apply_docx_review_checked(&shared, &session, &req, &is_still_open);
        match out {
            ApplyOutcome::Refused(err) => {
                guard.finish_refused();
                Err(err.into())
            }
            ApplyOutcome::Done(res) => {
                guard.finish_done();
                (*res).map_err(Into::into)
            }
        }
    })
    .await;

    match outcome {
        Ok(res) => res,
        Err(e) => Err(IpcError {
            kind: ErrorKind::Io,
            message: format!("docx review apply failed: {e}"),
        }),
    }
}

#[tauri::command]
pub async fn docx_review_discard(
    state: State<'_, AppState>,
    review_token: String,
) -> Result<(), IpcError> {
    let current_instance = state.with_project(|p| Ok(p.open_instance())).ok();
    let mut slot = state.docx_review.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(s) = slot.session.as_ref()
        && s.review_token == review_token
        && current_instance.as_deref() == Some(s.project_instance.as_str())
    {
        slot.session = None;
    }
    Ok(())
}

#[tauri::command]
pub async fn web_copy_render(
    state: State<'_, AppState>,
    req: WebCopyRequest,
) -> Result<WebCopyResult, IpcError> {
    state.with_project(|p| web_copy::render_web_copy(p, &req))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Barrier;

    fn dummy_session(token: &str, inst: &str) -> DocxReviewSession {
        DocxReviewSession {
            review_token: token.into(),
            project_instance: inst.into(),
            source_name: "ed.docx".into(),
            source_blake3: "abc".into(),
            manifest_found: true,
            project_mismatch: false,
            scenes: HashMap::new(),
            returned_scene_order: Vec::new(),
            chapter_renames: HashMap::new(),
            move_groups: HashMap::new(),
        }
    }

    #[test]
    fn concurrent_close_and_install_never_deadlocks_and_guard_clears_in_flight() {
        let state = Arc::new(AppState::default());
        let barrier = Arc::new(Barrier::new(2));

        let s1 = Arc::clone(&state);
        let b1 = Arc::clone(&barrier);
        let closer = std::thread::spawn(move || {
            b1.wait();
            for _ in 0..200 {
                s1.bump_open_gen_and_clear_storyboard(None);
            }
        });

        let s2 = Arc::clone(&state);
        let b2 = Arc::clone(&barrier);
        let installer = std::thread::spawn(move || {
            b2.wait();
            for _ in 0..200 {
                let og = s2.open_gen_now();
                let ig = s2.docx_review.lock().unwrap().inspect_gen;
                let _ = install_review_session(
                    &s2,
                    og,
                    ig,
                    "inst-1",
                    Some("inst-1"),
                    dummy_session("tok-1", "inst-1"),
                );
            }
        });

        closer.join().unwrap();
        installer.join().unwrap();

        let og = state.open_gen_now();
        let ig = state.docx_review.lock().unwrap().inspect_gen;
        install_review_session(
            &state,
            og,
            ig,
            "inst-1",
            Some("inst-1"),
            dummy_session("tok-2", "inst-1"),
        )
        .unwrap();

        let req = DocxReviewApplyRequest {
            review_token: "tok-2".into(),
            expected_instance: "inst-1".into(),
            decisions: vec![],
            accepted_chapter_renames: vec![],
        };
        let (_sess, guard) = claim_review_session(&state, og, &req).unwrap();
        assert!(state.docx_review.lock().unwrap().in_flight);
        drop(guard);
        assert!(
            !state.docx_review.lock().unwrap().in_flight,
            "dropping in-flight guard on cancellation must release slot"
        );
    }
}
