use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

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

fn require_token(
    store: &dyn crate::net::secret_store::SecretStore,
) -> Result<zeroize::Zeroizing<String>, IpcError> {
    auth::load_token(store)
        .map_err(|msg| IpcError {
            kind: ErrorKind::Io,
            message: msg,
        })?
        .ok_or_else(|| IpcError {
            kind: ErrorKind::Invalid,
            message: "Sign in to Kalem Publish first.".into(),
        })
}

fn sync_signed_in_hint(_app: &AppHandle, _state: &State<'_, AppState>) -> bool {
    #[cfg(all(feature = "sync", any(debug_assertions, test)))]
    {
        let federation_ready =
            std::env::var("KALEM_PUBLISH_TEST_ASSERTION").is_ok_and(|v| !v.trim().is_empty());
        if federation_ready && let Some(worker) = super::sync::worker(_app, _state) {
            return worker.snapshot().account.is_some();
        }
    }
    false
}

async fn build_status_snapshot(
    app: &AppHandle,
    app_state: &State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let data_dir = publish_data_dir(app)?;
    let store = secret_store(app);
    let sync_signed_in = sync_signed_in_hint(app, app_state);
    let maybe_snap = {
        let guard = app_state.lock();
        guard.as_ref().and_then(|project| {
            crate::core::export::publish_html::PublishProjectSnapshot::from_project(project).ok()
        })
    };

    tauri::async_runtime::spawn_blocking(move || {
        let (token_opt, keychain_ok) = match auth::load_token(store.as_ref()) {
            Ok(tok) => (tok, true),
            Err(_) => (None, false),
        };
        let mut last_error = None;
        let local_account = match state::read_account(&data_dir) {
            Ok(acct) => acct,
            Err(e) => {
                crate::core::log(&format!("publish: unreadable local account cache: {e}"));
                last_error = Some(engine::ui_error("corrupt_state", &e.to_string(), false));
                None
            }
        };
        let account_view = local_account
            .as_ref()
            .map(|a| auth::account_to_view(a, None));
        let max_asset_bytes = account_view
            .as_ref()
            .map(|a| a.max_asset_bytes)
            .unwrap_or(5_000_000);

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
            signed_in: token_opt.is_some(),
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
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })
}

async fn emit_status_best_effort(app: &AppHandle, app_state: &State<'_, AppState>) {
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
pub async fn publish_account(app: AppHandle) -> Result<Option<PublishAccountView>, IpcError> {
    let data_dir = publish_data_dir(&app)?;
    let store = secret_store(&app);
    let Some(token) = auth::load_token(store.as_ref()).map_err(|message| IpcError {
        kind: ErrorKind::Io,
        message,
    })?
    else {
        return Ok(None);
    };
    let http = PublishHttp::new(crate::publish::api_base_url());
    let local = match state::read_account(&data_dir) {
        Ok(acct) => acct,
        Err(e) => {
            crate::core::log(&format!(
                "publish: ignoring unreadable account cache during refresh: {e}"
            ));
            None
        }
    };
    let view = tauri::async_runtime::spawn_blocking(move || match http.get_account(&token) {
        Ok(fresh) => {
            if let Some(mut acct) = local {
                acct.snapshot = fresh.clone();
                if let Err(e) = state::write_account(&data_dir, &acct) {
                    crate::core::log(&format!(
                        "publish: failed to persist refreshed account cache: {e}"
                    ));
                }
                Some(auth::account_to_view(&acct, Some(&fresh)))
            } else {
                None
            }
        }
        Err(_) => local.as_ref().map(|a| auth::account_to_view(a, None)),
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?;
    Ok(view)
}

#[tauri::command]
pub async fn publish_sign_in_sync(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    #[cfg(any(debug_assertions, test))]
    if let Ok(raw_assertion) = std::env::var("KALEM_PUBLISH_TEST_ASSERTION")
        && !raw_assertion.trim().is_empty()
    {
        let data_dir = publish_data_dir(&app)?;
        let store = secret_store(&app);
        let http = PublishHttp::new(crate::publish::api_base_url());
        let assertion = zeroize::Zeroizing::new(raw_assertion.trim().to_string());
        tauri::async_runtime::spawn_blocking(move || {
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
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: e.to_string(),
        })?
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: e.to_string(),
        })?;
        return emit_and_return_status(&app, &state).await;
    }

    Err(IpcError {
        kind: ErrorKind::Io,
        message: "Sign in with your Kalem Sync account requires server federation activation; use Sign in in browser instead.".into(),
    })
}

#[tauri::command]
pub async fn publish_sign_in_browser(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let data_dir = publish_data_dir(&app)?;
    let store = secret_store(&app);
    let http = PublishHttp::new(crate::publish::api_base_url());
    let connect_host = crate::publish::connect_host();

    tauri::async_runtime::spawn_blocking(move || {
        auth::browser_pkce_sign_in_with_opener(
            &http,
            store.as_ref(),
            &data_dir,
            &connect_host,
            Duration::from_secs(180),
            launch_browser,
        )
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?;

    emit_and_return_status(&app, &state).await
}

#[tauri::command]
pub async fn publish_sign_out(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let data_dir = publish_data_dir(&app)?;
    let store = secret_store(&app);
    let http = PublishHttp::new(crate::publish::api_base_url());
    tauri::async_runtime::spawn_blocking(move || {
        auth::sign_out_fail_closed(&http, store.as_ref(), &data_dir)
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?
    .map_err(|message| IpcError {
        kind: ErrorKind::Io,
        message,
    })?;

    emit_and_return_status(&app, &state).await
}

#[tauri::command]
pub async fn publish_create_site(
    app: AppHandle,
    state: State<'_, AppState>,
    input: PublishCreateSiteInput,
) -> Result<PublishRunOutcome, IpcError> {
    let data_dir = publish_data_dir(&app)?;
    let store = secret_store(&app);
    let token = require_token(store.as_ref())?;
    let expected_root = state.with_project(|project| Ok(project.root()))?;
    let _book_guard = BookPublishGuard::acquire(&expected_root)?;
    let max_asset_bytes = match state::read_account(&data_dir) {
        Ok(acct) => acct
            .map(|a| a.snapshot.limits.max_asset_bytes)
            .unwrap_or(5_000_000),
        Err(e) => {
            crate::core::log(&format!(
                "publish: unreadable account cache, falling back to default asset limit: {e}"
            ));
            5_000_000
        }
    };
    let validated = match engine::validate_create_site_input(&input) {
        Ok(v) => v,
        Err(outcome) => return Ok(outcome),
    };
    let http = PublishHttp::new(crate::publish::api_base_url());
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
    let site_res = tauri::async_runtime::spawn_blocking(move || {
        let mut emit = |ev| {
            let _ = app_for_emit.emit(events::PUBLISH_PROGRESS, ev);
        };
        engine::create_site_remote(&http, &token_create, &validated_for_create, &mut emit)
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?;
    let site_summary = match site_res {
        Ok(s) => s,
        Err(outcome) => return Ok(outcome),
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

    let http = PublishHttp::new(crate::publish::api_base_url());
    let app_for_emit = app.clone();
    let run_input = PublishRunInput {
        publish_node_ids: input.chapter_ids,
        remove_node_ids: Vec::new(),
        confirm_bring_online: true,
    };
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let mut emit = |ev| {
            let _ = app_for_emit.emit(events::PUBLISH_PROGRESS, ev);
        };
        engine::run_publish_snapshot(&http, &token, &snap, &run_input, max_asset_bytes, &mut emit)
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?;
    drop(_book_guard);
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
    let max_asset_bytes = match state::read_account(&data_dir) {
        Ok(acct) => acct
            .map(|a| a.snapshot.limits.max_asset_bytes)
            .unwrap_or(5_000_000),
        Err(e) => {
            crate::core::log(&format!(
                "publish: unreadable account cache, falling back to default asset limit: {e}"
            ));
            5_000_000
        }
    };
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
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })??;
    Ok(summary)
}

#[tauri::command]
pub async fn publish_run(
    app: AppHandle,
    state: State<'_, AppState>,
    input: PublishRunInput,
) -> Result<PublishRunOutcome, IpcError> {
    let data_dir = publish_data_dir(&app)?;
    let store = secret_store(&app);
    let token = require_token(store.as_ref())?;
    let max_asset_bytes = match state::read_account(&data_dir) {
        Ok(acct) => acct
            .map(|a| a.snapshot.limits.max_asset_bytes)
            .unwrap_or(5_000_000),
        Err(e) => {
            crate::core::log(&format!(
                "publish: unreadable account cache, falling back to default asset limit: {e}"
            ));
            5_000_000
        }
    };
    let snap = state.with_project(|project| {
        crate::core::export::publish_html::PublishProjectSnapshot::from_project(project)
    })?;
    let _book_guard = BookPublishGuard::acquire(&snap.root)?;
    let http = PublishHttp::new(crate::publish::api_base_url());
    let app_for_emit = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let mut emit = |ev| {
            let _ = app_for_emit.emit(events::PUBLISH_PROGRESS, ev);
        };
        engine::run_publish_snapshot(&http, &token, &snap, &input, max_asset_bytes, &mut emit)
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?;
    drop(_book_guard);
    emit_status_best_effort(&app, &state).await;
    Ok(outcome)
}

#[tauri::command]
pub async fn publish_rollback(
    app: AppHandle,
    state: State<'_, AppState>,
    confirm_whole_site: Option<bool>,
) -> Result<PublishRollbackOutcome, IpcError> {
    let store = secret_store(&app);
    let token = require_token(store.as_ref())?;
    let (root, binding) = state.with_project(|project| {
        let file = project.publish_project_file()?;
        let binding = config::read_binding(&file)
            .ok_or_else(|| Error::Invalid("project is not linked to a Publish site".into()))?;
        Ok((project.root(), binding))
    })?;
    let _book_guard = BookPublishGuard::acquire(&root)?;
    let http = PublishHttp::new(crate::publish::api_base_url());
    let confirm = confirm_whole_site.unwrap_or(false);
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        engine::run_rollback(&http, &token, &root, &binding, confirm)
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?;
    drop(_book_guard);
    emit_status_best_effort(&app, &state).await;
    Ok(outcome)
}

#[tauri::command]
pub async fn publish_unpublish(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let store = secret_store(&app);
    let token = require_token(store.as_ref())?;
    let (root, binding) = state.with_project(|project| {
        let file = project.publish_project_file()?;
        let binding = config::read_binding(&file)
            .ok_or_else(|| Error::Invalid("project is not linked to a Publish site".into()))?;
        Ok((project.root(), binding))
    })?;
    let _book_guard = BookPublishGuard::acquire(&root)?;
    let http = PublishHttp::new(crate::publish::api_base_url());
    tauri::async_runtime::spawn_blocking(move || {
        http.unpublish_site(&token, &binding.site_id)?;
        let _ = engine::refresh_snapshot(&http, &token, &root, &binding.site_id);
        Ok::<(), kalem_publish_client::errors::PublishApiError>(())
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?;
    drop(_book_guard);
    emit_and_return_status(&app, &state).await
}

#[tauri::command]
pub async fn publish_delete_site(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishStatusSnapshot, IpcError> {
    let store = secret_store(&app);
    let token = require_token(store.as_ref())?;
    let (root, binding) = state.with_project(|project| {
        let file = project.publish_project_file()?;
        let binding = config::read_binding(&file)
            .ok_or_else(|| Error::Invalid("project is not linked to a Publish site".into()))?;
        Ok((project.root(), binding))
    })?;
    let _book_guard = BookPublishGuard::acquire(&root)?;
    let http = PublishHttp::new(crate::publish::api_base_url());
    tauri::async_runtime::spawn_blocking(move || http.delete_site(&token, &binding.site_id))
        .await
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: e.to_string(),
        })?
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: e.to_string(),
        })?;
    let _ = state.with_project(|project| {
        if project.root() == root {
            config::clear_binding(project)?;
        }
        Ok(())
    });
    state::clear_state(&root);
    drop(_book_guard);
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
    let store = secret_store(&app);
    let token = require_token(store.as_ref())?;
    let (root, binding) = state.with_project(|project| {
        let file = project.publish_project_file()?;
        let binding = config::read_binding(&file)
            .ok_or_else(|| Error::Invalid("project is not linked to a Publish site".into()))?;
        Ok((project.root(), binding))
    })?;
    let _book_guard = BookPublishGuard::acquire(&root)?;
    let http = PublishHttp::new(crate::publish::api_base_url());
    tauri::async_runtime::spawn_blocking(move || {
        engine::refresh_snapshot(&http, &token, &root, &binding.site_id)
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?;
    drop(_book_guard);
    emit_and_return_status(&app, &state).await
}

#[tauri::command]
pub async fn publish_studio_handoff(
    app: AppHandle,
) -> Result<PublishStudioHandoffResult, IpcError> {
    let store = secret_store(&app);
    let token = require_token(store.as_ref())?;
    let http = PublishHttp::new(crate::publish::api_base_url());
    let host = crate::publish::studio_host();
    tauri::async_runtime::spawn_blocking(move || auth::request_studio_handoff(&http, &token, &host))
        .await
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: e.to_string(),
        })?
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: e.to_string(),
        })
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
    let store = secret_store(&app);
    let token = require_token(store.as_ref())?;
    let (snap, binding) = state.with_project(|project| {
        let snap =
            crate::core::export::publish_html::PublishProjectSnapshot::from_project(project)?;
        let binding = config::read_binding(&snap.project_file)
            .ok_or_else(|| Error::Invalid("project is not linked to a Publish site".into()))?;
        Ok((snap, binding))
    })?;
    let _book_guard = BookPublishGuard::acquire(&snap.root)?;
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(crate::publish::api_base_url());
        crate::publish::quote_links::create_quote_link_for_doc(
            &http,
            &token,
            &snap.root,
            &binding.site_id,
            &binding.slug,
            &snap.plan,
            &input,
        )
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })?;
    drop(_book_guard);
    Ok(outcome)
}

#[tauri::command]
pub async fn publish_list_quote_links(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PublishQuoteLinksListOutcome, IpcError> {
    let store = secret_store(&app);
    let token = require_token(store.as_ref())?;
    let binding = state.with_project(|project| {
        let file = project.publish_project_file()?;
        config::read_binding(&file)
            .ok_or_else(|| Error::Invalid("project is not linked to a Publish site".into()))
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(crate::publish::api_base_url());
        crate::publish::quote_links::list_quote_links_for_site(
            &http,
            &token,
            &binding.site_id,
            &binding.slug,
        )
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })
}

#[tauri::command]
pub async fn publish_delete_quote_link(
    app: AppHandle,
    state: State<'_, AppState>,
    quote_id: String,
) -> Result<PublishDeleteQuoteLinkOutcome, IpcError> {
    let store = secret_store(&app);
    let token = require_token(store.as_ref())?;
    let binding = state.with_project(|project| {
        let file = project.publish_project_file()?;
        config::read_binding(&file)
            .ok_or_else(|| Error::Invalid("project is not linked to a Publish site".into()))
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        let http = PublishHttp::new(crate::publish::api_base_url());
        crate::publish::quote_links::delete_quote_link_for_site(
            &http,
            &token,
            &binding.site_id,
            &quote_id,
        )
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: e.to_string(),
    })
}
