use std::path::{Path, PathBuf};
use std::sync::Arc;

use kalem_sync_engine::crypto::secret::Zeroizing;
use tauri::{AppHandle, Emitter, Manager, State};

use super::AppState;
use crate::core::error::ErrorKind;
use crate::core::project::Shared;
use crate::core::sync_model::{
    SyncAccount, SyncAccountDelete, SyncAskId, SyncBilling, SyncBookHandle, SyncBookRemove,
    SyncBooks, SyncChallengePoll, SyncChallengeStart, SyncChoice, SyncDeviceLabel,
    SyncDeviceRemove, SyncDevices, SyncHint, SyncKeysChoice, SyncKeysRetry, SyncKit, SyncLogin,
    SyncMostSynced, SyncNotices, SyncOpen, SyncPassphrase, SyncPassword, SyncRecoverBegin,
    SyncRecoverFinish, SyncRedeem, SyncReportContext, SyncRotate, SyncSignin, SyncSignout,
    SyncSignup, SyncSizes, SyncSnapshot, SyncStrength,
};
use crate::core::{IpcError, events, log};
use crate::sync::account::{self, Lane, Reply, Req};
use crate::sync::store::root_key;
use crate::sync::worker::{AnswerSubmission, Emit, Govs, Handle, Msg, OpenBook, Start};

pub(super) fn worker(app: &AppHandle, state: &AppState) -> Option<Arc<Handle>> {
    if !crate::sync::runtime_available(&app.config().identifier) {
        return None;
    }
    let handle = state.sync.start(|| {
        let Ok(base) = app.path().app_local_data_dir() else {
            log("sync: the app data folder is unknown; Sync stays off");
            return None;
        };
        let handle = app.clone();
        let emit: Emit = Arc::new(move |snapshot: &SyncSnapshot| {
            if let Err(e) = handle.emit(events::SYNC_STATUS, snapshot) {
                log(&format!("sync status not emitted: {e}"));
            }
        });
        let profile = crate::profile();
        Some(Start::production(
            &base,
            profile.as_deref(),
            &app.config().identifier,
            emit,
        ))
    })?;
    let govs = state.sync.govs();
    let feed = Arc::clone(&handle);
    let _ = state.sync.account(|| lane_start(app, &govs, feed));
    Some(handle)
}

fn lane_start(app: &AppHandle, govs: &Govs, worker: Arc<Handle>) -> Option<account::Start> {
    let Ok(base) = app.path().app_local_data_dir() else {
        log("sync: the app data folder is unknown; Sync stays off");
        return None;
    };
    let profile = crate::profile();
    Some(account::Start::production(
        &base,
        profile.as_deref(),
        &app.config().identifier,
        govs.clone(),
        worker,
    ))
}

fn status(worker: Option<&Handle>) -> SyncSnapshot {
    worker.map_or_else(SyncSnapshot::not_started, Handle::snapshot)
}

fn send(worker: Option<&Handle>, msg: Msg) {
    if let Some(worker) = worker {
        worker.send(msg);
    }
}

fn send_job(worker: Option<&Handle>, msg: Msg) -> Result<(), IpcError> {
    if worker.is_some_and(|worker| worker.try_send(msg)) {
        Ok(())
    } else {
        Err(not_running_here())
    }
}

#[tauri::command]
pub async fn sync_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncSnapshot, IpcError> {
    Ok(status(worker(&app, &state).as_deref()))
}

#[tauri::command]
pub async fn sync_hint(
    app: AppHandle,
    state: State<'_, AppState>,
    hint: SyncHint,
) -> Result<(), IpcError> {
    send(worker(&app, &state).as_deref(), Msg::Hint(hint));
    Ok(())
}

#[tauri::command]
pub async fn sync_focus(app: AppHandle, state: State<'_, AppState>) -> Result<(), IpcError> {
    send(worker(&app, &state).as_deref(), Msg::Focus);
    Ok(())
}

#[tauri::command]
pub async fn sync_retry(app: AppHandle, state: State<'_, AppState>) -> Result<(), IpcError> {
    send(worker(&app, &state).as_deref(), Msg::Retry);
    Ok(())
}

#[tauri::command]
pub async fn sync_answer(
    app: AppHandle,
    state: State<'_, AppState>,
    id: SyncAskId,
    choice: SyncChoice,
    worker_session: Option<u32>,
    question: Option<u32>,
    submission: Option<u32>,
) -> Result<(), IpcError> {
    let shared = state.lock().as_ref().map(|project| project.shared());
    let legacy_scope = match &id {
        SyncAskId::JoinExisting {
            worker_session,
            question,
            ..
        } => (*worker_session, *question),
        _ => (None, None),
    };
    let answer = AnswerSubmission {
        id,
        choice,
        worker_session: worker_session.or(legacy_scope.0).unwrap_or(0),
        question: question.or(legacy_scope.1).unwrap_or(0),
        submission: submission.unwrap_or(0),
        shared,
    };
    send_job(worker(&app, &state).as_deref(), Msg::Answer(answer))
}

async fn open_at(state: &AppState, root: String) -> (String, Option<OpenBook>) {
    let open = state.lock().as_ref().map(|p| (p.root(), p.shared()));
    let resolved = tauri::async_runtime::spawn_blocking(move || {
        let key = root_key(Path::new(&root));
        let book = open
            .filter(|(open_root, _): &(PathBuf, Arc<Shared>)| root_key(open_root) == key)
            .map(|(_, shared)| {
                let (project_id, title) = shared.sync_book();
                OpenBook {
                    shared,
                    project_id,
                    title,
                }
            });
        (key, book)
    })
    .await;
    resolved.unwrap_or_default()
}

#[tauri::command]
pub async fn sync_root_check(
    root: String,
) -> Result<Option<crate::core::sync_model::SyncRootCheck>, IpcError> {
    use crate::core::fs::StdFs;
    use crate::core::project::syncroot;
    use crate::core::sync_model::SyncRootCheck;

    if !Path::new(&root).is_absolute() {
        return Err(IpcError {
            kind: ErrorKind::Invalid,
            message: "Expected an absolute book folder".into(),
        });
    }
    tauri::async_runtime::spawn_blocking(move || {
        syncroot::detect_tool(
            &StdFs,
            Path::new(&root),
            &|key| std::env::var(key).ok(),
            &super::history::onedrive_registry_roots(),
            cfg!(windows),
        )
        .map(|tool| SyncRootCheck { tool })
    })
    .await
    .map_err(|_| IpcError {
        kind: ErrorKind::Io,
        message: "Could not check for another sync tool".into(),
    })
}

#[tauri::command]
pub async fn sync_root_warning(
    app: AppHandle,
    state: State<'_, AppState>,
    instance: String,
    suppress: bool,
) -> Result<crate::core::model::RootWarning, IpcError> {
    super::project::root_warning(&app, &state, &instance, suppress)
}

#[tauri::command]
pub async fn sync_enable(
    app: AppHandle,
    state: State<'_, AppState>,
    root: String,
    request: Option<String>,
    allow_upload: Option<bool>,
    fresh_binding: Option<bool>,
) -> Result<(), IpcError> {
    let worker = worker(&app, &state);
    let (key, book) = open_at(&state, root).await;
    send_job(
        worker.as_deref(),
        Msg::Enable {
            key,
            book,
            request,
            allow_upload: allow_upload.unwrap_or(false),
            fresh_binding: fresh_binding.unwrap_or(false),
        },
    )
}

#[tauri::command]
pub async fn sync_disable(
    app: AppHandle,
    state: State<'_, AppState>,
    root: String,
    request: Option<String>,
) -> Result<(), IpcError> {
    let worker = worker(&app, &state);
    let (key, book) = open_at(&state, root).await;
    let shared = book.map(|book| book.shared);
    send_job(
        worker.as_deref(),
        Msg::Disable {
            key,
            shared,
            request,
        },
    )
}

#[tauri::command]
pub async fn sync_history_consent(
    app: AppHandle,
    state: State<'_, AppState>,
    binding_nonce: String,
    on: bool,
) -> Result<(), IpcError> {
    let shared = state
        .lock()
        .as_ref()
        .map(|project| project.shared())
        .ok_or_else(stale_binding)?;
    let handle = worker(&app, &state);
    let (done, reply) = std::sync::mpsc::channel();
    send_job(
        handle.as_deref(),
        Msg::HistoryConsent {
            shared,
            binding_nonce,
            on,
            done,
        },
    )?;
    tauri::async_runtime::spawn_blocking(move || {
        reply.recv().unwrap_or_else(|_| Err(not_running_here()))
    })
    .await
    .map_err(|_| mismatch())?
}

#[tauri::command]
pub async fn sync_restart_history(
    app: AppHandle,
    state: State<'_, AppState>,
    binding_nonce: String,
) -> Result<(), IpcError> {
    let shared = state
        .lock()
        .as_ref()
        .map(|project| project.shared())
        .ok_or_else(stale_binding)?;
    let handle = worker(&app, &state);
    let (done, reply) = std::sync::mpsc::channel();
    send_job(
        handle.as_deref(),
        Msg::RestartHistory {
            shared,
            binding_nonce,
            done,
        },
    )?;
    tauri::async_runtime::spawn_blocking(move || {
        reply.recv().unwrap_or_else(|_| Err(not_running_here()))
    })
    .await
    .map_err(|_| mismatch())?
}

#[cfg(any(test, target_os = "android"))]
fn resolve_android_fetch_folder(
    base: &Path,
    folder: &str,
    lifecycle: Option<&Arc<crate::core::lifecycle::ProjectLifecycle>>,
) -> Result<(PathBuf, Option<crate::core::lifecycle::RootReservation>), IpcError> {
    let trimmed = folder.trim();
    let name = Path::new(trimmed);
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains(['/', '\\', '\0'])
        || name.file_name() != Some(name.as_os_str())
    {
        return Err(IpcError {
            kind: ErrorKind::Invalid,
            message: "the book folder must be a single name".into(),
        });
    }
    let projects = base.join("projects");
    let available = |candidate: &Path| match std::fs::symlink_metadata(candidate) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Ok(meta) if meta.is_dir() => {
            std::fs::read_dir(candidate).is_ok_and(|mut entries| entries.next().is_none())
        }
        _ => false,
    };
    let try_pick = |candidate: PathBuf| -> Result<
        Option<(PathBuf, Option<crate::core::lifecycle::RootReservation>)>,
        IpcError,
    > {
        if !available(&candidate) {
            return Ok(None);
        }
        if let Some(life) = lifecycle {
            match life.try_reserve(&candidate) {
                Ok(res) => return Ok(Some((candidate, Some(res)))),
                Err(crate::core::Error::Busy(_)) => return Ok(None),
                Err(e) => return Err(e.into()),
            }
        }
        Ok(Some((candidate, None)))
    };
    if let Some(hit) = try_pick(projects.join(trimmed))? {
        return Ok(hit);
    }
    for n in 2..=999u32 {
        if let Some(hit) = try_pick(projects.join(format!("{trimmed}-{n}")))? {
            return Ok(hit);
        }
    }
    Err(IpcError {
        kind: ErrorKind::AlreadyExists,
        message: "too many books with that folder name".into(),
    })
}

#[tauri::command]
pub async fn sync_fetch_book(
    app: AppHandle,
    state: State<'_, AppState>,
    book: SyncBookHandle,
    folder: String,
) -> Result<(), IpcError> {
    #[cfg(target_os = "android")]
    let (folder, reservation) = {
        let base = app.path().app_local_data_dir().map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("the app data folder is unknown: {e}"),
        })?;
        let (path, res) = resolve_android_fetch_folder(&base, &folder, Some(&state.lifecycle))?;
        (path.to_string_lossy().into_owned(), res)
    };
    #[cfg(not(target_os = "android"))]
    let reservation = Some(state.lifecycle.try_reserve(Path::new(&folder))?);
    let worker = worker(&app, &state);
    let book = worker.as_deref().and_then(|w| w.book(&book));
    send_job(
        worker.as_deref(),
        Msg::FetchBookReserved {
            book,
            folder,
            reservation,
        },
    )
}

fn account_lane(app: &AppHandle, state: &AppState) -> Option<Arc<Lane>> {
    let worker = worker(app, state)?;
    let govs = state.sync.govs();
    state.sync.account(|| lane_start(app, &govs, worker))
}

fn not_running_here() -> IpcError {
    IpcError {
        kind: ErrorKind::Busy,
        message: "Sync is not running in this window".into(),
    }
}

fn mismatch() -> IpcError {
    IpcError {
        kind: ErrorKind::Internal,
        message: "Sync answered another request".into(),
    }
}

async fn ask(lane: &Arc<Lane>, req: Req) -> Result<Reply, IpcError> {
    let lane = Arc::clone(lane);
    tauri::async_runtime::spawn_blocking(move || lane.call(req))
        .await
        .map_err(|_| IpcError {
            kind: ErrorKind::Internal,
            message: "Sync did not answer".into(),
        })?
}

#[cfg(all(feature = "publish", not(target_os = "android")))]
pub(super) fn worker_handle(
    app: &AppHandle,
    state: &AppState,
) -> Option<Arc<crate::sync::worker::Handle>> {
    worker(app, state)
}

#[cfg(all(feature = "publish", not(target_os = "android")))]
pub(super) async fn mint_publish_assertion(
    app: &AppHandle,
    state: &AppState,
) -> Result<Zeroizing<String>, IpcError> {
    let lane = account_lane(app, state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::PublishAssertion).await? {
        Reply::PublishAssertion(assertion) => Ok(assertion.into_zeroizing()),
        _ => Err(mismatch()),
    }
}

async fn ask_auth(
    app: &AppHandle,
    state: &State<'_, AppState>,
    lane: &Arc<Lane>,
    req: Req,
) -> Result<Reply, IpcError> {
    #[cfg(all(feature = "publish", not(target_os = "android")))]
    {
        let handle = worker(app, state);
        let prev = handle.as_ref().map(|w| w.account_session());
        let res = ask(lane, req).await;
        let now = handle.as_ref().map(|w| w.account_session());
        if let (Some((prev_epoch, prev_acct)), Some((now_epoch, now_acct))) = (prev, now) {
            if let Some(ref retired_id) = prev_acct
                && (now_acct.as_deref() != Some(retired_id.as_str()) || now_epoch != prev_epoch)
            {
                super::publish::on_sync_account_retired(app, state, retired_id.clone()).await;
            } else if now_acct != prev_acct || now_epoch != prev_epoch {
                super::publish::emit_status_best_effort(app, state).await;
            }
        }
        res
    }
    #[cfg(not(all(feature = "publish", not(target_os = "android"))))]
    {
        let _ = (app, state);
        ask(lane, req).await
    }
}

#[tauri::command]
pub async fn sync_account(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncAccount, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::Account).await? {
        Reply::Account(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_devices(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncDevices, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::Devices).await? {
        Reply::Devices(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_device_label(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    label: String,
) -> Result<SyncDeviceLabel, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::DeviceLabel { id, label }).await? {
        Reply::DeviceLabel(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_device_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<SyncDeviceRemove, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask_auth(&app, &state, &lane, Req::DeviceRemove { id }).await? {
        Reply::DeviceRemove(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_redeem(
    app: AppHandle,
    state: State<'_, AppState>,
    code: String,
) -> Result<SyncRedeem, IpcError> {
    let code = Zeroizing::new(code);
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::Redeem { code }).await? {
        Reply::Redeem(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_billing(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncBilling, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::Billing).await? {
        Reply::Billing(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_signout(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncSignout, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask_auth(&app, &state, &lane, Req::Signout).await? {
        Reply::Signout(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_signup_start(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncChallengeStart, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::SignupStart).await? {
        Reply::SignupStart(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_challenge_poll(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncChallengePoll, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::ChallengePoll).await? {
        Reply::ChallengePoll(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_signup_finish(
    app: AppHandle,
    state: State<'_, AppState>,
    login: SyncLogin,
    password: String,
) -> Result<SyncSignup, IpcError> {
    let password = Zeroizing::new(password);
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask_auth(&app, &state, &lane, Req::SignupFinish { login, password }).await? {
        Reply::SignupFinish(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_signin(
    app: AppHandle,
    state: State<'_, AppState>,
    login: String,
    password: String,
) -> Result<SyncSignin, IpcError> {
    let password = Zeroizing::new(password);
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask_auth(&app, &state, &lane, Req::Signin { login, password }).await? {
        Reply::Signin(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_signin_replace(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<SyncSignin, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask_auth(&app, &state, &lane, Req::SigninReplace { id }).await? {
        Reply::SigninReplace(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_recover_begin(
    app: AppHandle,
    state: State<'_, AppState>,
    login: String,
    recovery_key: String,
) -> Result<SyncRecoverBegin, IpcError> {
    let recovery_key = Zeroizing::new(recovery_key);
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(
        &lane,
        Req::RecoverBegin {
            login,
            recovery_key,
        },
    )
    .await?
    {
        Reply::RecoverBegin(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_recover_finish(
    app: AppHandle,
    state: State<'_, AppState>,
    new_password: String,
) -> Result<SyncRecoverFinish, IpcError> {
    let new_password = Zeroizing::new(new_password);
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask_auth(&app, &state, &lane, Req::RecoverFinish { new_password }).await? {
        Reply::RecoverFinish(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_password_change(
    app: AppHandle,
    state: State<'_, AppState>,
    current_password: String,
    new_password: String,
    sign_out_others: bool,
) -> Result<SyncPassword, IpcError> {
    let current_password = Zeroizing::new(current_password);
    let new_password = Zeroizing::new(new_password);
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(
        &lane,
        Req::PasswordChange {
            current_password,
            new_password,
            sign_out_others,
        },
    )
    .await?
    {
        Reply::PasswordChange(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_recovery_rotate(
    app: AppHandle,
    state: State<'_, AppState>,
    password: String,
) -> Result<SyncRotate, IpcError> {
    let password = Zeroizing::new(password);
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::RecoveryRotate { password }).await? {
        Reply::RecoveryRotate(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_account_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    password: String,
) -> Result<SyncAccountDelete, IpcError> {
    let password = Zeroizing::new(password);
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask_auth(&app, &state, &lane, Req::AccountDelete { password }).await? {
        Reply::AccountDelete(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_kit(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<SyncKit>, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::Kit).await? {
        Reply::Kit(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_kit_done(app: AppHandle, state: State<'_, AppState>) -> Result<(), IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::KitDone).await? {
        Reply::KitDone => Ok(()),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_kit_save(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<(), IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::KitSave { path }).await? {
        Reply::KitSave => Ok(()),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_strength(login: String, password: String) -> Result<SyncStrength, IpcError> {
    use kalem_sync_engine::crypto::strength::password_score;
    let password = Zeroizing::new(password);
    let score = u8::from(password_score(&password, &login));
    Ok(SyncStrength {
        score,
        strong: score == 4,
    })
}

#[tauri::command]
pub async fn sync_keys_retry(
    app: AppHandle,
    state: State<'_, AppState>,
    choice: SyncKeysChoice,
) -> Result<SyncKeysRetry, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask_auth(&app, &state, &lane, Req::KeysRetry { choice }).await? {
        Reply::KeysRetry(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_passphrase(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncPassphrase, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::Passphrase).await? {
        Reply::Passphrase(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_challenge_open(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncOpen, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::ChallengeOpen).await? {
        Reply::ChallengeOpen(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_legal_open(
    app: AppHandle,
    document: String,
    indonesian: bool,
) -> Result<SyncOpen, IpcError> {
    if !crate::sync::runtime_available(&app.config().identifier) {
        return Err(not_running_here());
    }
    Ok(if crate::sync::open_legal(&document, indonesian) {
        SyncOpen::Opened
    } else {
        SyncOpen::Refused
    })
}

#[tauri::command]
pub async fn sync_portal_open(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncOpen, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::PortalOpen).await? {
        Reply::PortalOpen(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_checkout_open(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncOpen, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::CheckoutOpen).await? {
        Reply::CheckoutOpen(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_notice_open(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<SyncOpen, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::NoticeOpen { id }).await? {
        Reply::NoticeOpen(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_books(app: AppHandle, state: State<'_, AppState>) -> Result<SyncBooks, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::Books).await? {
        Reply::Books(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_book_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    handle: SyncBookHandle,
    password: String,
) -> Result<SyncBookRemove, IpcError> {
    let password = Zeroizing::new(password);
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::BookRemove { handle, password }).await? {
        Reply::BookRemove(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_notices(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncNotices, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::Notices).await? {
        Reply::Notices(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_notice_dismiss(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::NoticeDismiss { id }).await? {
        Reply::NoticeDismiss => Ok(()),
        _ => Err(mismatch()),
    }
}

async fn sizes_paths(
    app: &AppHandle,
    state: &AppState,
    instance: Option<String>,
) -> Result<(Option<PathBuf>, Option<PathBuf>), IpcError> {
    let open = state.lock().as_ref().map(|p| (p.root(), p.shared()));
    let repos = super::project::repos_root(app);
    tauri::async_runtime::spawn_blocking(move || {
        let Some((root, shared)) = open else {
            return if instance.is_some() {
                Err(stale_binding())
            } else {
                Ok((None, None))
            };
        };
        if instance.is_some_and(|instance| shared.sync_save_stamp().instance != instance) {
            return Err(stale_binding());
        }
        let history = repos.and_then(|repos| {
            let (id, _) = shared.sync_book();
            history_dir(&root, &id, &repos)
        });
        Ok((Some(root), history))
    })
    .await
    .map_err(|_| mismatch())?
}

fn stale_binding() -> IpcError {
    IpcError {
        kind: ErrorKind::Invalid,
        message: "This book's Sync binding changed".into(),
    }
}

fn history_dir(root: &Path, project_id: &str, repos: &Path) -> Option<PathBuf> {
    let w = crate::core::git::Where {
        fs: Arc::new(crate::core::fs::StdFs),
        root,
        project_id,
        repos_root: repos,
    };
    match crate::core::git::existing_store(&w) {
        Ok(Some(store)) => Some(match store {
            crate::core::git::ExistingStore::Device(dir)
            | crate::core::git::ExistingStore::Project(dir) => dir,
        }),
        Ok(None) | Err(_) => None,
    }
}

#[tauri::command]
pub async fn sync_sizes(
    app: AppHandle,
    state: State<'_, AppState>,
    binding_nonce: Option<String>,
) -> Result<SyncSizes, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    let handle = worker(&app, &state).ok_or_else(not_running_here)?;
    let bound_instance = |nonce: &str| {
        handle
            .snapshot()
            .book
            .filter(|book| book.binding_nonce.as_deref() == Some(nonce))
            .and_then(|book| book.book_instance)
            .ok_or_else(stale_binding)
    };
    let instance = binding_nonce.as_deref().map(bound_instance).transpose()?;
    let (root, git_dir) = sizes_paths(&app, &state, instance.clone()).await?;
    match ask(&lane, Req::Sizes { root, git_dir }).await? {
        Reply::Sizes(answer) => {
            if binding_nonce.as_deref().map(bound_instance).transpose()? != instance {
                return Err(stale_binding());
            }
            Ok(answer)
        }
        _ => Err(mismatch()),
    }
}

#[tauri::command]
pub async fn sync_most_synced(
    app: AppHandle,
    state: State<'_, AppState>,
    binding_nonce: Option<String>,
) -> Result<SyncMostSynced, IpcError> {
    use crate::sync::most_synced::{Refused, for_session, still_current};

    let handle = worker(&app, &state).ok_or_else(not_running_here)?;
    let bound = |nonce: &str| {
        handle
            .snapshot()
            .book
            .is_some_and(|book| book.binding_nonce.as_deref() == Some(nonce))
    };
    if binding_nonce.as_deref().is_some_and(|nonce| !bound(nonce)) {
        return Err(stale_binding());
    }
    let open = state
        .lock()
        .as_ref()
        .map(crate::core::project::Project::shared);
    let reader = Arc::clone(&handle);
    let nonce = binding_nonce.clone();
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let wall = (crate::sync::worker::wall_clock())();
        for_session(&reader, open, nonce.as_deref(), wall)
    })
    .await
    .map_err(|_| mismatch())?;
    let current = state.sync.get();
    match answer.and_then(|read| still_current(current.as_deref(), read)) {
        Err(Refused::StaleBinding) => Err(stale_binding()),
        Err(Refused::AccountChanged) => Err(IpcError {
            kind: ErrorKind::Invalid,
            message: "The Sync account changed".into(),
        }),
        Ok(_) if binding_nonce.as_deref().is_some_and(|nonce| !bound(nonce)) => {
            Err(stale_binding())
        }
        Ok(list) => Ok(list),
    }
}

#[tauri::command]
pub async fn sync_report_context(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SyncReportContext, IpcError> {
    let lane = account_lane(&app, &state).ok_or_else(not_running_here)?;
    match ask(&lane, Req::ReportContext).await? {
        Reply::ReportContext(answer) => Ok(answer),
        _ => Err(mismatch()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFFERED: &str = "abacus lantern harbour ferry tide";
    const NUMBER_LOGIN: &str = "1234567890123456";

    #[test]
    fn a_turn_on_keys_the_open_book_by_its_canonical_root() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("kitab");
        let project = crate::core::project::Project::create(&root, "Kitab").unwrap();
        std::fs::create_dir_all(tmp.path().join("lain")).unwrap();
        let state = AppState::default();
        *state.lock() = Some(project);
        let spelled = tmp.path().join("lain").join("..").join("kitab");
        let (key, book) =
            tauri::async_runtime::block_on(open_at(&state, spelled.to_string_lossy().into()));
        assert_eq!(key, root_key(&root));
        assert_eq!(key, std::fs::canonicalize(&root).unwrap().to_string_lossy());
        assert!(book.is_some(), "the spelling finds the open book");
        if let Some(project) = state.lock().take() {
            project.close().unwrap();
        }
    }

    #[test]
    fn without_a_worker_the_lanes_answer_not_started() {
        assert_eq!(status(None), SyncSnapshot::not_started());
        send(None, Msg::Focus);
        assert!(matches!(send_job(None, Msg::Focus), Err(err) if err.kind == ErrorKind::Busy));
    }

    #[cfg(feature = "sync-test-hooks")]
    #[test]
    fn close_project_quits_the_worker_first_and_is_idempotent() {
        use crate::sync::worker_tests as w;
        let rig = w::rig(w::RigOpts::default());
        let state = super::AppState::default();
        let handle = state
            .sync
            .start(|| Some(rig.host.start_parts()))
            .expect("the worker starts");
        let (_tmp, _root, mut project, id) = w::book("Kitab");
        w::open_and_settle_on(&handle, &rig.host, &project);
        let puts = rig.host.count("Put");
        w::write_scene(&mut project, &id, "Gerimis.\n");
        std::thread::sleep(std::time::Duration::from_millis(200));
        let shared = project.shared();
        *state.lock() = Some(project);
        state.close_project();
        assert!(rig.host.count("Put") > puts, "quit's drain pushed the edit");
        assert!(!shared.is_open(), "then the project closed");
        assert!(state.lock().is_none());
        assert!(state.sync.get().is_none(), "quit took the handle");
        assert!(rig.host.seen.lock().unwrap().doors[0].is_cancelled());
        state.close_project();
        let again = state
            .sync
            .start(|| Some(rig.host.start_parts()))
            .expect("a None handle respawns");
        assert!(!std::sync::Arc::ptr_eq(&handle, &again));
        assert!(w::wait_for(std::time::Duration::from_secs(20), || {
            again.snapshot().run == crate::core::sync_model::SyncRun::Running
        }));
        state.sync.shutdown();
    }

    #[test]
    fn sync_args_match_the_checked_in_table() {
        fn camel(snake: &str) -> String {
            let mut out = String::new();
            let mut upper = false;
            for c in snake.chars() {
                if c == '_' {
                    upper = true;
                } else if upper {
                    out.extend(c.to_uppercase());
                    upper = false;
                } else {
                    out.push(c);
                }
            }
            out
        }
        fn params_of(source: &str, name: &str) -> (Vec<String>, Vec<String>) {
            let start = source
                .find(&format!("pub async fn {name}("))
                .unwrap_or_else(|| panic!("sync.rs defines {name}"));
            let mut depth = 0;
            let mut end = start;
            for (i, c) in source[start..].char_indices() {
                match c {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            end = start + i;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let open = source[start..].find('(').map(|i| start + i + 1).unwrap();
            let list = &source[open..end];
            let mut required = Vec::new();
            let mut optional = Vec::new();
            let mut depth = 0;
            for param in list.split(|c| {
                match c {
                    '<' => depth += 1,
                    '>' => depth -= 1,
                    _ => {}
                }
                c == ',' && depth == 0
            }) {
                let Some((arg, ty)) = param.trim().split_once(':') else {
                    continue;
                };
                let arg = arg.trim();
                if arg == "app" || arg == "state" || arg.contains(' ') || arg.is_empty() {
                    continue;
                }
                if ty.trim_start().starts_with("Option<") {
                    optional.push(camel(arg));
                } else {
                    required.push(camel(arg));
                }
            }
            required.sort();
            optional.sort();
            (required, optional)
        }
        let source = format!(
            "{}\n{}",
            include_str!("sync.rs"),
            include_str!("sync_history.rs")
        );
        let source = source.as_str();
        let table: serde_json::Value =
            serde_json::from_str(include_str!("../../../src/lib/ipc/sync-args.json"))
                .expect("sync-args.json parses");
        let map = table.as_object().expect("the table is an object");
        let mut names: Vec<&str> = map
            .keys()
            .filter(|name| !name.starts_with('_'))
            .map(String::as_str)
            .collect();
        names.sort_unstable();
        let mut listed = super::super::SYNC_COMMANDS.to_vec();
        listed.sort_unstable();
        assert_eq!(names, listed, "the table names every command");
        for name in names {
            let (required, optional) = params_of(source, name);
            let entry = &map[name];
            let mut want_required: Vec<String> = entry["required"]
                .as_array()
                .expect("required is an array")
                .iter()
                .map(|v| v.as_str().expect("a name").to_owned())
                .collect();
            want_required.sort();
            let mut want_optional: Vec<String> = entry["optional"]
                .as_array()
                .expect("optional is an array")
                .iter()
                .map(|v| v.as_str().expect("a name").to_owned())
                .collect();
            want_optional.sort();
            assert_eq!(required, want_required, "{name}'s required args");
            assert_eq!(optional, want_optional, "{name}'s optional args");
        }
    }

    #[test]
    fn the_sizes_probe_finds_the_project_and_device_stores() {
        let home = tempfile::tempdir().unwrap();
        let repos = home.path().join("repos");
        std::fs::create_dir_all(&repos).unwrap();
        let root = home.path().join("kitab");
        let project_git = root.join(".git");
        std::fs::create_dir_all(project_git.join("objects")).unwrap();
        let device = repos.join("kitab-id.git");
        std::fs::create_dir_all(&device).unwrap();
        assert_eq!(history_dir(&root, "kitab-id", &repos), Some(device));
        let root2 = home.path().join("kitab-dua");
        let project_git2 = root2.join(".git");
        std::fs::create_dir_all(project_git2.join("objects")).unwrap();
        assert_eq!(
            history_dir(&root2, "kitab-dua-id", &repos),
            Some(project_git2)
        );
        let root3 = home.path().join("kitab-tiga");
        std::fs::create_dir_all(&root3).unwrap();
        let plain3 = repos.join("kitab-tiga-id.git");
        std::fs::create_dir_all(&plain3).unwrap();
        assert_eq!(history_dir(&root3, "kitab-tiga-id", &repos), Some(plain3));
        let orig = home.path().join("asal");
        let copy = home.path().join("salinan");
        std::fs::create_dir_all(&orig).unwrap();
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(orig.join("kalem.yaml"), b"id: sama-id\ntitle: Sama\n").unwrap();
        let plain = repos.join("sama-id.git");
        std::fs::create_dir_all(&plain).unwrap();
        std::fs::write(
            plain.join("config"),
            format!("[core]\n\tworktree = {}\n", orig.to_string_lossy()),
        )
        .unwrap();
        let here = crate::core::git::norm_path(&copy.to_string_lossy());
        let tag = crate::core::store::hash(here.as_bytes())[..8].to_owned();
        let tagged = repos.join(format!("sama-id-{tag}.git"));
        std::fs::create_dir_all(&tagged).unwrap();
        assert_eq!(history_dir(&copy, "sama-id", &repos), Some(tagged));
        assert_eq!(history_dir(&orig, "sama-id", &repos), Some(plain));
        let root4 = home.path().join("baru");
        std::fs::create_dir_all(&root4).unwrap();
        assert_eq!(history_dir(&root4, "baru-id", &repos), None);
        std::fs::write(root4.join(".git"), b"gitdir: elsewhere\n").unwrap();
        assert_eq!(history_dir(&root4, "baru-id", &repos), None);
    }

    #[test]
    fn the_sync_command_set_is_listed() {
        assert_eq!(
            super::super::SYNC_COMMANDS,
            [
                "sync_status",
                "sync_hint",
                "sync_focus",
                "sync_retry",
                "sync_answer",
                "sync_root_check",
                "sync_root_warning",
                "sync_enable",
                "sync_disable",
                "sync_history_consent",
                "sync_restart_history",
                "sync_fetch_book",
                "sync_account",
                "sync_devices",
                "sync_device_label",
                "sync_device_remove",
                "sync_redeem",
                "sync_billing",
                "sync_signout",
                "sync_signup_start",
                "sync_challenge_poll",
                "sync_signup_finish",
                "sync_signin",
                "sync_signin_replace",
                "sync_recover_begin",
                "sync_recover_finish",
                "sync_password_change",
                "sync_recovery_rotate",
                "sync_account_delete",
                "sync_kit",
                "sync_kit_done",
                "sync_kit_save",
                "sync_strength",
                "sync_keys_retry",
                "sync_passphrase",
                "sync_challenge_open",
                "sync_legal_open",
                "sync_portal_open",
                "sync_checkout_open",
                "sync_notice_open",
                "sync_books",
                "sync_book_remove",
                "sync_notices",
                "sync_notice_dismiss",
                "sync_sizes",
                "sync_most_synced",
                "sync_report_context",
                "sync_history_list",
                "sync_history_inspect",
                "sync_history_compare",
                "sync_history_restore_scene",
            ]
        );
    }

    #[test]
    fn sync_strength_scores_like_the_scorer() {
        use kalem_sync_engine::crypto::strength::{password_is_strong, password_score};
        for (login, password) in [
            ("reader", "password"),
            ("reader", "aa"),
            ("reader", "abc"),
            ("reader", "lalala12"),
            ("pena biru", "pena biru 123"),
            ("reader", "lentera123"),
            ("reader", OFFERED),
            ("layang-layang", "hujan-gerimis-pagi-42"),
            ("bunga-rampai", OFFERED),
            ("taken-reader", OFFERED),
            ("kuntum-melati", OFFERED),
            ("pena-biru", OFFERED),
            ("layang-layang", OFFERED),
            ("layang-layang", "aa"),
            ("", OFFERED),
            ("", "aa"),
            ("", "lentera malam hari tenang-desc"),
            ("#number", OFFERED),
            ("kunang-kunang", "hujan-gerimis-pagi-42"),
            ("cahaya-bulan", "hujan-gerimis-pagi-42"),
            ("layang-layang", "lentera malam hari tenang-desc"),
            ("layang-layang", "pantai-senja-angin-43"),
            ("", "layang-layang 123"),
            ("layang-layang", "layang-layang 123"),
        ] {
            let score_login = if login == "#number" {
                NUMBER_LOGIN
            } else {
                login
            };
            let want = SyncStrength {
                score: u8::from(password_score(password, score_login)),
                strong: password_is_strong(password, score_login),
            };
            let got = tauri::async_runtime::block_on(super::sync_strength(
                score_login.to_owned(),
                password.to_owned(),
            ))
            .expect("strength answers");
            assert_eq!(got, want, "strength for {password:?}");
        }
        let weak = tauri::async_runtime::block_on(super::sync_strength(
            "reader".to_owned(),
            "password".to_owned(),
        ))
        .expect("strength answers");
        assert_eq!((weak.score, weak.strong), (0, false));
        let offered = tauri::async_runtime::block_on(super::sync_strength(
            "reader".to_owned(),
            OFFERED.to_owned(),
        ))
        .expect("strength answers");
        assert_eq!((offered.score, offered.strong), (4, true));
        let metered = tauri::async_runtime::block_on(super::sync_strength(
            "".to_owned(),
            "layang-layang 123".to_owned(),
        ))
        .expect("strength answers");
        assert_eq!((metered.score, metered.strong), (4, true));
        let enforced = tauri::async_runtime::block_on(super::sync_strength(
            "layang-layang".to_owned(),
            "layang-layang 123".to_owned(),
        ))
        .expect("strength answers");
        assert_eq!((enforced.score, enforced.strong), (2, false));
        for digits in ["0000000000000000", "9999888877776666", "1029384756102938"] {
            let verdict = tauri::async_runtime::block_on(super::sync_strength(
                digits.to_owned(),
                OFFERED.to_owned(),
            ))
            .expect("strength answers");
            assert_eq!(
                (verdict.score, verdict.strong),
                (4, true),
                "the offer against {digits}"
            );
        }
    }

    #[test]
    fn the_strength_table_matches_the_scorer() {
        use kalem_sync_engine::crypto::strength::{password_is_strong, password_score};
        let cases: Vec<serde_json::Value> = [
            ("reader", "password"),
            ("reader", "aa"),
            ("reader", "abc"),
            ("reader", "lalala12"),
            ("pena biru", "pena biru 123"),
            ("reader", "lentera123"),
            ("reader", OFFERED),
            ("layang-layang", "hujan-gerimis-pagi-42"),
            ("bunga-rampai", OFFERED),
            ("taken-reader", OFFERED),
            ("kuntum-melati", OFFERED),
            ("pena-biru", OFFERED),
            ("layang-layang", OFFERED),
            ("layang-layang", "aa"),
            ("", OFFERED),
            ("", "aa"),
            ("", "lentera malam hari tenang-desc"),
            ("#number", OFFERED),
            ("kunang-kunang", "hujan-gerimis-pagi-42"),
            ("cahaya-bulan", "hujan-gerimis-pagi-42"),
            ("layang-layang", "lentera malam hari tenang-desc"),
            ("layang-layang", "pantai-senja-angin-43"),
            ("", "layang-layang 123"),
            ("layang-layang", "layang-layang 123"),
        ]
        .iter()
        .map(|(login, password)| {
            let score_login = if *login == "#number" {
                NUMBER_LOGIN
            } else {
                login
            };
            serde_json::json!({
                "login": login,
                "password": password,
                "score": u8::from(password_score(password, score_login)),
                "strong": password_is_strong(password, score_login),
            })
        })
        .collect();
        let built = serde_json::json!({
            "_comment": "Commit 3a-3 (R6): the engine scorer's verdicts for mock-sync.ts' fixed strength inputs, so the meter walks run on Rust's scores. Regen by hand with KALEM_SYNC_FIXTURES_WRITE=1 (see commands::sync::tests); the gate only compares.",
            "cases": cases,
        });
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/dev/sync-strength.json");
        if std::env::var("KALEM_SYNC_FIXTURES_WRITE").is_ok_and(|value| value == "1") {
            let text = serde_json::to_string_pretty(&built).unwrap() + "\n";
            std::fs::write(&path, text).unwrap();
            return;
        }
        let committed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            built, committed,
            "strength table matches; regenerate by hand"
        );
    }

    #[test]
    fn android_fetch_folder_resolves_single_name_and_deduplicates() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        for bad in ["", "  ", ".", "..", "a/b", "a\\b", "a\0b", "/abs", "a/../b"] {
            assert_eq!(
                super::resolve_android_fetch_folder(base, bad, None)
                    .unwrap_err()
                    .kind,
                ErrorKind::Invalid,
                "rejected {bad:?}"
            );
        }
        let (first, _) = super::resolve_android_fetch_folder(base, "Lantern", None).unwrap();
        assert_eq!(first, base.join("projects/Lantern"));
        std::fs::create_dir_all(&first).unwrap();
        assert_eq!(
            super::resolve_android_fetch_folder(base, "Lantern", None)
                .unwrap()
                .0,
            first
        );
        std::fs::write(first.join("kalem.yaml"), "id: x\n").unwrap();
        let (second, _) = super::resolve_android_fetch_folder(base, "Lantern", None).unwrap();
        assert_eq!(second, base.join("projects/Lantern-2"));
        std::fs::create_dir_all(&second).unwrap();
        std::fs::write(second.join("kalem.yaml"), "id: y\n").unwrap();
        let (third, _) = super::resolve_android_fetch_folder(base, "Lantern", None).unwrap();
        assert_eq!(third, base.join("projects/Lantern-3"));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(base.join("missing-target"), &third).unwrap();
            let (fourth, _) = super::resolve_android_fetch_folder(base, "Lantern", None).unwrap();
            assert_eq!(fourth, base.join("projects/Lantern-4"));
        }
    }
}
