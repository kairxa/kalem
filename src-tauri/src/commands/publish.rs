use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use tauri::{AppHandle, Emitter, Manager, State};

use super::AppState;
use crate::core::error::ErrorKind;
use crate::core::publish_model::{
    PublishAccountView, PublishBookMeta, PublishCreateSiteInput, PublishDeleteQuoteLinkOutcome,
    PublishPlanSummary, PublishQuoteLinkInput, PublishQuoteLinkOutcome,
    PublishQuoteLinksListOutcome, PublishRollbackOutcome, PublishRunInput, PublishRunOutcome,
    PublishStatusSnapshot, PublishStudioHandoffResult, PublishUpdateMetaInput,
};
use crate::core::{Error, IpcError, events};
use crate::net::browser::launch_browser;
use crate::publish::browser::check_published_site;
use crate::publish::http::PublishHttp;
use crate::publish::{auth, config, engine, platform_secret_store, state};

static ACTIVE_BOOK_OPS: LazyLock<Mutex<HashSet<PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));
static PUBLISH_SIGN_IN_LOCK: LazyLock<tauri::async_runtime::Mutex<()>> =
    LazyLock::new(|| tauri::async_runtime::Mutex::new(()));

struct BookPublishGuard {
    root: PathBuf,
}

impl BookPublishGuard {
    fn acquire(root: &Path) -> Result<Self, IpcError> {
        let mut active = ACTIVE_BOOK_OPS.lock().unwrap_or_else(|e| e.into_inner());
        let key = root.to_path_buf();
        if !active.insert(key.clone()) {
            return Err(IpcError {
                kind: ErrorKind::Busy,
                message: "Another Publish operation is already running for this book.".into(),
            });
        }
        Ok(Self { root: key })
    }
}

impl Drop for BookPublishGuard {
    fn drop(&mut self) {
        let mut active = ACTIVE_BOOK_OPS.lock().unwrap_or_else(|e| e.into_inner());
        active.remove(&self.root);
    }
}

fn is_book_busy(root: &Path) -> bool {
    ACTIVE_BOOK_OPS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(root)
}

fn io_err(e: impl std::fmt::Display) -> IpcError {
    IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    }
}

fn linked_binding(
    state: &State<'_, AppState>,
) -> Result<(PathBuf, config::PublishYamlBlock), IpcError> {
    state.with_project(|project| {
        let file = project.publish_project_file()?;
        let binding = config::read_binding(&file)
            .ok_or_else(|| Error::Invalid("project is not linked to a Publish site".into()))?;
        Ok((project.root(), binding))
    })
}

fn read_max_asset_bytes(data_dir: &Path) -> u64 {
    match state::read_account(data_dir) {
        Ok(acct) => acct
            .map(|a| a.snapshot.limits.max_asset_bytes)
            .unwrap_or(5_000_000),
        Err(e) => {
            crate::core::log(&format!(
                "publish: unreadable account cache, falling back to default asset limit: {e}"
            ));
            5_000_000
        }
    }
}

fn test_assertion_bypass() -> bool {
    !cfg!(feature = "sync")
        || (cfg!(any(debug_assertions, test))
            && std::env::var("KALEM_PUBLISH_TEST_ASSERTION").is_ok_and(|v| !v.trim().is_empty()))
}

async fn run_authed_api<T, F>(
    app: &AppHandle,
    state: &State<'_, AppState>,
    token: &zeroize::Zeroizing<String>,
    book_guard: Option<BookPublishGuard>,
    op: F,
) -> Result<T, IpcError>
where
    T: Send + 'static,
    F: FnOnce(
            &PublishHttp,
            &zeroize::Zeroizing<String>,
        ) -> Result<T, kalem_publish_client::errors::PublishApiError>
        + Send
        + 'static,
{
    let tok = zeroize::Zeroizing::new(token.as_str().to_string());
    let base = crate::publish::api_base_url();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(base);
        op(&http, &tok)
    })
    .await
    .map_err(io_err)?;
    match res {
        Ok(val) => Ok(val),
        Err(err) => {
            drop(book_guard);
            if err.is_unauthorized() {
                clear_if_unauthorized(app, state, token, true).await;
            }
            Err(io_err(err))
        }
    }
}

fn publish_data_dir(app: &AppHandle) -> Result<PathBuf, IpcError> {
    let base = app.path().app_local_data_dir().map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("app data directory unavailable: {e}"),
    })?;
    Ok(match crate::profile() {
        Some(p) => base.join("profiles").join(p),
        None => base,
    })
}

fn secret_store(app: &AppHandle) -> std::sync::Arc<dyn crate::net::secret_store::SecretStore> {
    let profile = crate::profile();
    let svc = crate::publish::publish_service_name(&app.config().identifier, profile.as_deref());
    platform_secret_store(&svc)
}

async fn require_session(
    app: &AppHandle,
    state: &State<'_, AppState>,
) -> Result<auth::AuthorizedSession, IpcError> {
    let data_dir = publish_data_dir(app)?;
    let store = secret_store(app);
    #[cfg(feature = "sync")]
    let sync_handle = super::sync::worker_handle(app, state);
    let bypass = test_assertion_bypass();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        auth::inspect_and_reconcile_session(
            store.as_ref(),
            &data_dir,
            || {
                #[cfg(feature = "sync")]
                {
                    sync_handle.as_ref().map(|w| w.current_account())
                }
                #[cfg(not(feature = "sync"))]
                {
                    None
                }
            },
            bypass,
        )
    })
    .await
    .map_err(io_err)?;
    match outcome {
        auth::SessionState::Active(session) => Ok(*session),
        auth::SessionState::Retired { revoked_token } => {
            if let Some(tok) = revoked_token {
                spawn_remote_sign_out(tok);
            }
            emit_status_best_effort(app, state).await;
            Err(IpcError {
                kind: ErrorKind::Invalid,
                message: "sync_sign_in_required".into(),
            })
        }
        auth::SessionState::SyncUnavailable => Err(IpcError {
            kind: ErrorKind::Io,
            message: "sync_unavailable".into(),
        }),
        auth::SessionState::KeychainError(message) => Err(IpcError {
            kind: ErrorKind::Io,
            message,
        }),
        auth::SessionState::SignedOut | auth::SessionState::CorruptAccount(_) => Err(IpcError {
            kind: ErrorKind::Invalid,
            message: "Sign in to Kalem Publish first.".into(),
        }),
    }
}

#[cfg(feature = "sync")]
fn sync_ready_for_publish(
    current_account: Option<&str>,
    snap: &crate::core::sync_model::SyncSnapshot,
) -> bool {
    current_account.is_some()
        && snap.keychain_ok
        && !matches!(
            snap.stop,
            Some(
                crate::core::sync_model::SyncStop::Unauthorized
                    | crate::core::sync_model::SyncStop::ClientTooOld
            )
        )
}

fn sync_signed_in_hint(_app: &AppHandle, _state: &State<'_, AppState>) -> bool {
    #[cfg(feature = "sync")]
    if let Some(worker) = super::sync::worker(_app, _state) {
        let acct = worker.current_account();
        return sync_ready_for_publish(acct.as_deref(), &worker.snapshot());
    }
    false
}

fn spawn_remote_sign_out(token: zeroize::Zeroizing<String>) {
    let base = crate::publish::api_base_url();
    std::thread::spawn(move || {
        let _ = PublishHttp::new(base).auth_sign_out(&token);
    });
}

#[cfg(feature = "sync")]
pub(super) async fn on_sync_account_retired(
    app: &AppHandle,
    state: &State<'_, AppState>,
    retired_account_id: String,
) {
    let Ok(data_dir) = publish_data_dir(app) else {
        return;
    };
    let store = secret_store(app);
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let (token, del_res) = auth::retire_sync_linked_session_if_account_matches(
            store.as_ref(),
            &data_dir,
            &retired_account_id,
        );
        if let Err(e) = del_res {
            crate::core::log(&format!(
                "publish: keychain delete failed during Sync account retirement: {e}"
            ));
        }
        if let Some(tok) = token {
            spawn_remote_sign_out(tok);
        }
    })
    .await;
    emit_status_best_effort(app, state).await;
}

async fn clear_if_unauthorized(
    app: &AppHandle,
    state: &State<'_, AppState>,
    token: &zeroize::Zeroizing<String>,
    emit: bool,
) {
    let Ok(data_dir) = publish_data_dir(app) else {
        return;
    };
    let store = secret_store(app);
    let failing = zeroize::Zeroizing::new(token.as_str().to_string());
    let cleared = tauri::async_runtime::spawn_blocking(move || {
        auth::clear_local_session_if_token_matches(store.as_ref(), &data_dir, &failing)
    })
    .await
    .unwrap_or(false);
    if emit && cleared {
        emit_status_best_effort(app, state).await;
    }
}

async fn build_status_snapshot(
    app: &AppHandle,
    app_state: &State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let data_dir = publish_data_dir(app)?;
    let store = secret_store(app);
    let sync_signed_in = sync_signed_in_hint(app, app_state);
    #[cfg(feature = "sync")]
    let sync_handle = super::sync::worker_handle(app, app_state);
    let bypass = test_assertion_bypass();
    let maybe_snap = {
        let guard = app_state.lock();
        guard.as_ref().and_then(|project| {
            crate::core::export::publish_html::PublishProjectSnapshot::from_project(project).ok()
        })
    };

    tauri::async_runtime::spawn_blocking(move || {
        let mut last_error = None;
        let session_state = auth::inspect_and_reconcile_session(
            store.as_ref(),
            &data_dir,
            || {
                #[cfg(feature = "sync")]
                {
                    sync_handle.as_ref().map(|w| w.current_account())
                }
                #[cfg(not(feature = "sync"))]
                {
                    None
                }
            },
            bypass,
        );
        let (signed_in, keychain_ok, local_account) = match session_state {
            auth::SessionState::Active(s) => (true, true, Some(s.account)),
            auth::SessionState::Retired { revoked_token } => {
                if let Some(tok) = revoked_token {
                    spawn_remote_sign_out(tok);
                }
                (false, true, None)
            }
            auth::SessionState::SignedOut | auth::SessionState::SyncUnavailable => {
                (false, true, None)
            }
            auth::SessionState::KeychainError(_) => (false, false, None),
            auth::SessionState::CorruptAccount(e) => {
                crate::core::log(&format!("publish: unreadable local account cache: {e}"));
                last_error = Some(engine::ui_error("corrupt_state", &e, false));
                (false, true, None)
            }
        };
        let max_asset_bytes = local_account
            .as_ref()
            .map(|a| a.snapshot.limits.max_asset_bytes)
            .unwrap_or_else(|| read_max_asset_bytes(&data_dir));
        let account_view = if signed_in {
            local_account
                .as_ref()
                .map(|a| auth::account_to_view(a, None))
        } else {
            None
        };

        let (site, book_meta, node_cues, doc_chapter_ids, busy) = if let Some(snap) = maybe_snap {
            let busy = is_book_busy(&snap.root);
            let binding = config::read_binding(&snap.project_file);
            let meta = config::read_book_meta(&snap.project_file);
            let local_state = binding
                .as_ref()
                .and_then(|b| match state::read_state(&snap.root) {
                    Ok(st) => st.filter(|s| s.site_id == b.site_id),
                    Err(e) => {
                        crate::core::log(&format!("publish: unreadable local state cache: {e}"));
                        if last_error.is_none() {
                            last_error =
                                Some(engine::ui_error("corrupt_state", &e.to_string(), false));
                        }
                        None
                    }
                });
            let site_link = binding
                .as_ref()
                .map(|b| engine::build_site_link(b, local_state.as_ref()));
            let (cues, doc_map) = if binding.is_some() {
                let (_, cues) = crate::publish::plan::compute_plan_and_cues_snapshot(
                    &snap,
                    local_state.as_ref(),
                    &meta,
                    max_asset_bytes,
                );
                let doc_map = crate::publish::quote_links::doc_chapter_id_map(
                    &snap.plan,
                    local_state.as_ref(),
                );
                (cues, doc_map)
            } else {
                (Default::default(), Default::default())
            };
            (site_link, Some(meta), cues, doc_map, busy)
        } else {
            (None, None, Default::default(), Default::default(), false)
        };

        PublishStatusSnapshot {
            signed_in,
            sync_signed_in,
            keychain_ok,
            account: account_view,
            site,
            book_meta,
            node_cues,
            doc_chapter_ids,
            busy,
            offline: false,
            last_error,
        }
    })
    .await
    .map_err(io_err)
}

pub(super) async fn emit_status_best_effort(app: &AppHandle, app_state: &State<'_, AppState>) {
    if let Ok(snap) = build_status_snapshot(app, app_state).await {
        let _ = app.emit(events::PUBLISH_STATE, snap);
    }
}

async fn emit_and_return_status(
    app: &AppHandle,
    app_state: &State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let snap = build_status_snapshot(app, app_state).await?;
    let _ = app.emit(events::PUBLISH_STATE, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn publish_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    build_status_snapshot(&app, &state).await
}

#[tauri::command]
pub async fn publish_account(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<PublishAccountView>, IpcError> {
    let data_dir = publish_data_dir(&app)?;
    let store = secret_store(&app);
    let session = match require_session(&app, &state).await {
        Ok(s) => s,
        Err(e) if e.kind == ErrorKind::Invalid => return Ok(None),
        Err(e) => return Err(e),
    };
    let base = crate::publish::api_base_url();
    let (view, cleared) = tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(base);
        auth::refresh_account_or_clear(
            &http,
            store.as_ref(),
            &data_dir,
            &session.token,
            Some(session.account),
        )
    })
    .await
    .map_err(io_err)?;
    if cleared {
        emit_status_best_effort(&app, &state).await;
    }
    Ok(view)
}

#[tauri::command]
#[cfg_attr(not(feature = "sync"), allow(unused_variables))]
pub async fn publish_sign_in_sync(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let _sign_in_guard = PUBLISH_SIGN_IN_LOCK.lock().await;
    #[cfg(any(debug_assertions, test))]
    if let Ok(raw_assertion) = std::env::var("KALEM_PUBLISH_TEST_ASSERTION")
        && !raw_assertion.trim().is_empty()
    {
        let data_dir = publish_data_dir(&app)?;
        let store = secret_store(&app);
        let base = crate::publish::api_base_url();
        let assertion = zeroize::Zeroizing::new(raw_assertion.trim().to_string());
        tauri::async_runtime::spawn_blocking(move || {
            let http = PublishHttp::new(base);
            auth::exchange_assertion_and_store(
                &http,
                store.as_ref(),
                &data_dir,
                &assertion,
                None,
                crate::core::publish_model::PublishAuthMode::SyncLinked,
            )
        })
        .await
        .map_err(io_err)?
        .map_err(io_err)?;
        return emit_and_return_status(&app, &state).await;
    }

    #[cfg(feature = "sync")]
    {
        if crate::publish::api_base_override().is_some() {
            return Err(IpcError {
                kind: ErrorKind::Invalid,
                message: "Refusing to mint a real Sync assertion against an overridden Publish endpoint; set KALEM_PUBLISH_TEST_ASSERTION instead.".into(),
            });
        }
        let data_dir = publish_data_dir(&app)?;
        let store = secret_store(&app);
        let gen_before = auth::auth_generation();
        let sync_handle = super::sync::worker_handle(&app, &state).ok_or_else(|| IpcError {
            kind: ErrorKind::Io,
            message: "sync_unavailable".into(),
        })?;
        let (epoch_before, sync_acct_before) = sync_handle.account_session();
        let preflight_base = crate::publish::api_base_url();
        tauri::async_runtime::spawn_blocking(move || {
            let preflight_http = PublishHttp::new(preflight_base);
            auth::preflight_min_client_check(&preflight_http, env!("CARGO_PKG_VERSION"))
        })
        .await
        .map_err(io_err)?
        .map_err(io_err)?;

        let assertion = super::sync::mint_publish_assertion(&app, &state)
            .await
            .map_err(|e| {
                let (kind, code) = auth::map_sync_assertion_error(e.kind, &e.message);
                IpcError {
                    kind,
                    message: code.into(),
                }
            })?;
        let exchange_base = crate::publish::api_base_url();
        let exchanged = tauri::async_runtime::spawn_blocking(move || {
            let http = PublishHttp::new(exchange_base);
            http.auth_exchange(&assertion, None)
        })
        .await
        .map_err(io_err)?
        .map_err(io_err)?;

        let stored = tauri::async_runtime::spawn_blocking(move || {
            let expected_id = exchanged.account_id.clone();
            let res = auth::store_exchanged_session_checked(
                store.as_ref(),
                &data_dir,
                &exchanged,
                crate::core::publish_model::PublishAuthMode::SyncLinked,
                Some(gen_before),
                || {
                    let (now_epoch, now_acct) = sync_handle.account_session();
                    now_epoch == epoch_before
                        && now_acct.as_deref() == Some(expected_id.as_str())
                        && sync_acct_before
                            .as_deref()
                            .is_none_or(|prev| prev == expected_id.as_str())
                },
            );
            match res {
                Ok(Some(_)) => Ok(true),
                Ok(None) => {
                    spawn_remote_sign_out(exchanged.token);
                    Ok(false)
                }
                Err(err) => {
                    spawn_remote_sign_out(exchanged.token);
                    Err(err)
                }
            }
        })
        .await
        .map_err(io_err)?
        .map_err(io_err)?;
        if !stored {
            return Err(IpcError {
                kind: ErrorKind::Invalid,
                message: "sync_sign_in_required".into(),
            });
        }
        emit_and_return_status(&app, &state).await
    }
    #[cfg(not(feature = "sync"))]
    {
        Err(IpcError {
            kind: ErrorKind::NotImplemented,
            message: "sync_unavailable".into(),
        })
    }
}

#[tauri::command]
pub async fn publish_sign_in_browser(
    _app: AppHandle,
    _state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    Err(IpcError {
        kind: ErrorKind::NotImplemented,
        message: "Browser sign-in is not available yet; sign in with your Kalem account instead."
            .into(),
    })
}

#[tauri::command]
pub async fn publish_sign_out(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let data_dir = publish_data_dir(&app)?;
    let store = secret_store(&app);
    let base = crate::publish::api_base_url();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(base);
        auth::sign_out_fail_closed(&http, store.as_ref(), &data_dir)
    })
    .await
    .map_err(io_err)?;
    if let Err(err) = res {
        emit_status_best_effort(&app, &state).await;
        return Err(io_err(err));
    }

    emit_and_return_status(&app, &state).await
}

#[tauri::command]
pub async fn publish_create_site(
    app: AppHandle,
    state: State<'_, AppState>,
    input: PublishCreateSiteInput,
) -> Result<PublishRunOutcome, IpcError> {
    let session = require_session(&app, &state).await?;
    let token = session.token;
    let max_asset_bytes = session.account.snapshot.limits.max_asset_bytes;
    let expected_root = state.with_project(|project| Ok(project.root()))?;
    let _book_guard = BookPublishGuard::acquire(&expected_root)?;
    let validated = match engine::validate_create_site_input(&input) {
        Ok(v) => v,
        Err(outcome) => return Ok(outcome),
    };
    let app_for_emit = app.clone();
    let token_create = zeroize::Zeroizing::new(token.as_str().to_string());
    let validated_for_create = engine::ValidatedCreateSite {
        slug: validated.slug.clone(),
        title: validated.title.clone(),
        author: validated.author.clone(),
        lang: validated.lang.clone(),
        kind: validated.kind.clone(),
        cover_path: validated.cover_path.clone(),
    };
    let create_base = crate::publish::api_base_url();
    let site_res = tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(create_base);
        let mut emit = |ev| {
            let _ = app_for_emit.emit(events::PUBLISH_PROGRESS, ev);
        };
        engine::create_site_remote(&http, &token_create, &validated_for_create, &mut emit)
    })
    .await
    .map_err(io_err)?;
    let site_summary = match site_res {
        Ok(s) => s,
        Err(outcome) => {
            drop(_book_guard);
            if matches!(&outcome, PublishRunOutcome::Error { error } if error.code == "unauthorized")
            {
                clear_if_unauthorized(&app, &state, &token, true).await;
            }
            return Ok(outcome);
        }
    };

    let block = engine::yaml_block_for_new_site(&site_summary, &validated, &input);
    let snap = state.with_project(|project| {
        if project.root() != expected_root {
            return Err(Error::Conflict(
                "active project changed while creating site; reopen the original book to publish"
                    .into(),
            ));
        }
        config::write_binding(
            project,
            &block,
            Some(&validated.title),
            Some(&validated.author),
        )?;
        crate::core::export::publish_html::PublishProjectSnapshot::from_project(project)
    })?;

    let app_for_emit = app.clone();
    let run_input = PublishRunInput {
        publish_node_ids: input.chapter_ids,
        remove_node_ids: Vec::new(),
        confirm_bring_online: true,
    };
    let token_run = zeroize::Zeroizing::new(token.as_str().to_string());
    let run_base = crate::publish::api_base_url();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(run_base);
        let mut emit = |ev| {
            let _ = app_for_emit.emit(events::PUBLISH_PROGRESS, ev);
        };
        engine::run_publish_snapshot(
            &http,
            &token_run,
            &snap,
            &run_input,
            max_asset_bytes,
            &mut emit,
        )
    })
    .await
    .map_err(io_err)?;
    drop(_book_guard);
    if matches!(&outcome, PublishRunOutcome::Error { error } if error.code == "unauthorized") {
        clear_if_unauthorized(&app, &state, &token, false).await;
    }
    emit_status_best_effort(&app, &state).await;
    Ok(outcome)
}

#[tauri::command]
pub async fn publish_update_metadata(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: PublishUpdateMetaInput,
) -> Result<PublishBookMeta, IpcError> {
    let updated = state.with_project(|project| config::apply_meta_patch(project, &patch))?;
    emit_status_best_effort(&app, &state).await;
    Ok(updated)
}

#[tauri::command]
pub async fn publish_plan(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishPlanSummary, IpcError> {
    let data_dir = publish_data_dir(&app)?;
    let max_asset_bytes = read_max_asset_bytes(&data_dir);
    let snap = state.with_project(|project| {
        crate::core::export::publish_html::PublishProjectSnapshot::from_project(project)
    })?;
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let binding = config::read_binding(&snap.project_file);
        let meta = config::read_book_meta(&snap.project_file);
        let local_state = match binding.as_ref() {
            Some(b) => state::read_state(&snap.root)?.filter(|s| s.site_id == b.site_id),
            None => None,
        };
        let (summary, _) = crate::publish::plan::compute_plan_and_cues_snapshot(
            &snap,
            local_state.as_ref(),
            &meta,
            max_asset_bytes,
        );
        Ok::<_, Error>(summary)
    })
    .await
    .map_err(io_err)??;
    Ok(summary)
}

#[tauri::command]
pub async fn publish_run(
    app: AppHandle,
    state: State<'_, AppState>,
    input: PublishRunInput,
) -> Result<PublishRunOutcome, IpcError> {
    let session = require_session(&app, &state).await?;
    let token = session.token;
    let max_asset_bytes = session.account.snapshot.limits.max_asset_bytes;
    let snap = state.with_project(|project| {
        crate::core::export::publish_html::PublishProjectSnapshot::from_project(project)
    })?;
    let _book_guard = BookPublishGuard::acquire(&snap.root)?;
    let app_for_emit = app.clone();
    let token_run = zeroize::Zeroizing::new(token.as_str().to_string());
    let base = crate::publish::api_base_url();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(base);
        let mut emit = |ev| {
            let _ = app_for_emit.emit(events::PUBLISH_PROGRESS, ev);
        };
        engine::run_publish_snapshot(&http, &token_run, &snap, &input, max_asset_bytes, &mut emit)
    })
    .await
    .map_err(io_err)?;
    drop(_book_guard);
    if matches!(&outcome, PublishRunOutcome::Error { error } if error.code == "unauthorized") {
        clear_if_unauthorized(&app, &state, &token, false).await;
    }
    emit_status_best_effort(&app, &state).await;
    Ok(outcome)
}

#[tauri::command]
pub async fn publish_rollback(
    app: AppHandle,
    state: State<'_, AppState>,
    confirm_whole_site: Option<bool>,
) -> Result<PublishRollbackOutcome, IpcError> {
    let token = require_session(&app, &state).await?.token;
    let (root, binding) = linked_binding(&state)?;
    let _book_guard = BookPublishGuard::acquire(&root)?;
    let confirm = confirm_whole_site.unwrap_or(false);
    let token_rb = zeroize::Zeroizing::new(token.as_str().to_string());
    let base = crate::publish::api_base_url();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(base);
        engine::run_rollback(&http, &token_rb, &root, &binding, confirm)
    })
    .await
    .map_err(io_err)?;
    drop(_book_guard);
    if matches!(&outcome, PublishRollbackOutcome::Error { error } if error.code == "unauthorized") {
        clear_if_unauthorized(&app, &state, &token, false).await;
    }
    emit_status_best_effort(&app, &state).await;
    Ok(outcome)
}

#[tauri::command]
pub async fn publish_unpublish(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let token = require_session(&app, &state).await?.token;
    let (root, binding) = linked_binding(&state)?;
    let book_guard = BookPublishGuard::acquire(&root)?;
    run_authed_api(&app, &state, &token, Some(book_guard), move |http, tok| {
        http.unpublish_site(tok, &binding.site_id)?;
        let _ = engine::refresh_snapshot(http, tok, &root, &binding.site_id);
        Ok(())
    })
    .await?;
    emit_and_return_status(&app, &state).await
}

#[tauri::command]
pub async fn publish_delete_site(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let token = require_session(&app, &state).await?.token;
    let (root, binding) = linked_binding(&state)?;
    let book_guard = BookPublishGuard::acquire(&root)?;
    run_authed_api(&app, &state, &token, Some(book_guard), move |http, tok| {
        http.delete_site(tok, &binding.site_id)
    })
    .await?;
    let _ = state.with_project(|project| {
        if project.root() == root {
            config::clear_binding(project)?;
        }
        Ok(())
    });
    state::clear_state(&root);
    emit_and_return_status(&app, &state).await
}

#[tauri::command]
pub async fn publish_unlink_site(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let expected_root = state.with_project(|project| Ok(project.root()))?;
    let _book_guard = BookPublishGuard::acquire(&expected_root)?;
    let root = state.with_project(|project| {
        if project.root() != expected_root {
            return Err(Error::Conflict(
                "active project changed during unlink".into(),
            ));
        }
        config::clear_binding(project)?;
        Ok(project.root())
    })?;
    state::clear_state(&root);
    drop(_book_guard);
    emit_and_return_status(&app, &state).await
}

#[tauri::command]
pub async fn publish_refresh_snapshot(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let token = require_session(&app, &state).await?.token;
    let (root, binding) = linked_binding(&state)?;
    let book_guard = BookPublishGuard::acquire(&root)?;
    run_authed_api(&app, &state, &token, Some(book_guard), move |http, tok| {
        engine::refresh_snapshot(http, tok, &root, &binding.site_id).map(|_| ())
    })
    .await?;
    emit_and_return_status(&app, &state).await
}

#[tauri::command]
pub async fn publish_studio_handoff(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStudioHandoffResult, IpcError> {
    let token = require_session(&app, &state).await?.token;
    let host = crate::publish::studio_host();
    run_authed_api(&app, &state, &token, None, move |http, tok| {
        auth::request_studio_handoff(http, tok, &host)
    })
    .await
}

#[tauri::command]
pub async fn publish_open_live_url(
    state: State<'_, AppState>,
    url: Option<String>,
) -> Result<(), IpcError> {
    let (binding, custom_domain) = state.with_project(|project| {
        let file = project.publish_project_file()?;
        let binding = config::read_binding(&file)
            .ok_or_else(|| Error::Invalid("project is not linked to a Publish site".into()))?;
        let domain = match state::read_state(&project.root()) {
            Ok(st) => st
                .filter(|s| s.site_id == binding.site_id)
                .and_then(|s| s.custom_domain),
            Err(e) => {
                crate::core::log(&format!(
                    "publish: unreadable local state cache when opening live URL: {e}"
                ));
                None
            }
        };
        Ok((binding, domain))
    })?;
    let target =
        url.unwrap_or_else(|| engine::live_url_for(&binding.slug, custom_domain.as_deref()));
    let valid_url = if target.contains("/q/") {
        crate::publish::browser::check_quote_link_open_url(
            &target,
            &binding.slug,
            custom_domain.as_deref(),
        )
    } else {
        check_published_site(&target, &binding.slug, custom_domain.as_deref())
    };
    if !valid_url {
        return Err(IpcError {
            kind: ErrorKind::Invalid,
            message: "Refused to open an unverified site URL.".into(),
        });
    }
    launch_browser(&target).map_err(|message| IpcError {
        kind: ErrorKind::Io,
        message,
    })
}

#[tauri::command]
pub async fn publish_create_quote_link(
    app: AppHandle,
    state: State<'_, AppState>,
    input: PublishQuoteLinkInput,
) -> Result<PublishQuoteLinkOutcome, IpcError> {
    let token = require_session(&app, &state).await?.token;
    let (snap, binding) = state.with_project(|project| {
        let snap =
            crate::core::export::publish_html::PublishProjectSnapshot::from_project(project)?;
        let binding = config::read_binding(&snap.project_file)
            .ok_or_else(|| Error::Invalid("project is not linked to a Publish site".into()))?;
        Ok((snap, binding))
    })?;
    let _book_guard = BookPublishGuard::acquire(&snap.root)?;
    let token_ql = zeroize::Zeroizing::new(token.as_str().to_string());
    let base = crate::publish::api_base_url();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(base);
        crate::publish::quote_links::create_quote_link_for_doc(
            &http,
            &token_ql,
            &snap.root,
            &binding.site_id,
            &binding.slug,
            &snap.plan,
            &input,
        )
    })
    .await
    .map_err(io_err)?;
    drop(_book_guard);
    if matches!(&outcome, PublishQuoteLinkOutcome::Error { error } if error.code == "unauthorized")
    {
        clear_if_unauthorized(&app, &state, &token, true).await;
    }
    Ok(outcome)
}

#[tauri::command]
pub async fn publish_list_quote_links(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishQuoteLinksListOutcome, IpcError> {
    let token = require_session(&app, &state).await?.token;
    let (_, binding) = linked_binding(&state)?;
    let token_ql = zeroize::Zeroizing::new(token.as_str().to_string());
    let base = crate::publish::api_base_url();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(base);
        crate::publish::quote_links::list_quote_links_for_site(
            &http,
            &token_ql,
            &binding.site_id,
            &binding.slug,
        )
    })
    .await
    .map_err(io_err)?;
    if matches!(&outcome, PublishQuoteLinksListOutcome::Error { error } if error.code == "unauthorized")
    {
        clear_if_unauthorized(&app, &state, &token, true).await;
    }
    Ok(outcome)
}

#[tauri::command]
pub async fn publish_delete_quote_link(
    app: AppHandle,
    state: State<'_, AppState>,
    quote_id: String,
) -> Result<PublishDeleteQuoteLinkOutcome, IpcError> {
    let token = require_session(&app, &state).await?.token;
    let (_, binding) = linked_binding(&state)?;
    let token_ql = zeroize::Zeroizing::new(token.as_str().to_string());
    let base = crate::publish::api_base_url();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(base);
        crate::publish::quote_links::delete_quote_link_for_site(
            &http,
            &token_ql,
            &binding.site_id,
            &quote_id,
        )
    })
    .await
    .map_err(io_err)?;
    if matches!(&outcome, PublishDeleteQuoteLinkOutcome::Error { error } if error.code == "unauthorized")
    {
        clear_if_unauthorized(&app, &state, &token, true).await;
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::PublishHttp;

    #[test]
    fn publish_http_construction_inside_spawn_blocking_does_not_panic_on_tokio_runtime() {
        tauri::async_runtime::block_on(async {
            tauri::async_runtime::spawn_blocking(|| {
                let _http = PublishHttp::new("http://127.0.0.1:9".to_string());
            })
            .await
            .expect("spawn_blocking PublishHttp construction must not panic");
        });
    }

    #[cfg(feature = "sync")]
    #[test]
    fn sync_readiness_predicate_rejects_signed_out_unauthorized_old_and_bad_keychain() {
        use super::sync_ready_for_publish;
        use crate::core::sync_model::{SyncSnapshot, SyncStop};

        let mut snap = SyncSnapshot::not_started();
        snap.keychain_ok = true;
        assert!(!sync_ready_for_publish(None, &snap));
        assert!(sync_ready_for_publish(Some("acc_1"), &snap));

        snap.keychain_ok = false;
        assert!(!sync_ready_for_publish(Some("acc_1"), &snap));

        snap.keychain_ok = true;
        snap.stop = Some(SyncStop::Unauthorized);
        assert!(!sync_ready_for_publish(Some("acc_1"), &snap));

        snap.stop = Some(SyncStop::ClientTooOld);
        assert!(!sync_ready_for_publish(Some("acc_1"), &snap));

        snap.stop = Some(SyncStop::Held);
        assert!(sync_ready_for_publish(Some("acc_1"), &snap));
    }

    #[cfg(feature = "sync")]
    #[test]
    fn map_sync_assertion_error_handles_prefixed_flow_failure_messages() {
        use crate::core::error::ErrorKind;
        use crate::publish::auth::map_sync_assertion_error;

        let cases = [
            (
                "Sync did not answer as hoped: sync stopped (Unauthorized)",
                ErrorKind::Busy,
                "sync_sign_in_required",
            ),
            (
                "Sync did not answer as hoped: sync stopped (ClientTooOld)",
                ErrorKind::Busy,
                "client_too_old",
            ),
            (
                "Sync did not answer as hoped: update Kalem",
                ErrorKind::Invalid,
                "client_too_old",
            ),
            (
                "Sync did not answer as hoped: the server is busy; retry later",
                ErrorKind::Busy,
                "unavailable",
            ),
            (
                "Sync did not answer as hoped: the network failed",
                ErrorKind::Io,
                "network",
            ),
            (
                "Sync did not answer as hoped: the request timed out",
                ErrorKind::Io,
                "timeout",
            ),
            (
                "Sync did not answer as hoped: the keychain would not answer (locked)",
                ErrorKind::Io,
                "keychain_unavailable",
            ),
            (
                "Sync did not answer as hoped: sync stopped (Held)",
                ErrorKind::Busy,
                "sync_unavailable",
            ),
            (
                "Sync is not running in this window",
                ErrorKind::Busy,
                "sync_unavailable",
            ),
        ];
        for (formatted, kind, expected) in cases {
            assert_eq!(
                map_sync_assertion_error(kind, formatted).1,
                expected,
                "unexpected mapping for {formatted}"
            );
        }
    }
}
