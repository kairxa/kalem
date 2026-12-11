use std::path::Path;

use kalem_publish_client::errors::{PublishApiError, PublishErrorCode};
use kalem_publish_client::slug::{normalize_lang_tag, validate_new_site_slug};
use kalem_publish_client::wire::{
    CreateSiteRequest, SiteSummary, canonical_json, contract_supports_snapshot,
};
use rand::Rng;
use zeroize::Zeroizing;

use super::config::{self, PublishYamlBlock};
use super::http::{PublishHttp, SnapshotFetchResult};
use super::plan::{
    CompiledBundle, build_preflight_request, compile_publish_bundle_snapshot,
    extra_node_ids_from_pending, upload_missing_blobs,
};
pub(crate) use super::rebase::run_rollback;
use super::rebase::{StaleBaseDecision, best_effort_abort, handle_stale_base};
use super::state::{self, LocalPublishState, PendingPublishJournal};
use crate::core::export::publish_html::PublishProjectSnapshot;
#[cfg(test)]
use crate::core::project::Project;
use crate::core::publish_model::{
    PublishCreateSiteInput, PublishProgressEvent, PublishRunInput, PublishRunOutcome,
    PublishSiteLink, PublishUiError,
};

pub(crate) fn now_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn live_url_for(slug: &str, custom_domain: Option<&str>) -> String {
    if let Some(domain) = custom_domain.map(str::trim).filter(|d| !d.is_empty()) {
        format!("https://{domain}/")
    } else {
        format!("https://{slug}.kalem.page/")
    }
}

pub(crate) fn ensure_contract_012(http: &PublishHttp) -> Result<(), PublishApiError> {
    let meta = http.get_meta()?;
    if !contract_supports_snapshot(&meta.contract) {
        return Err(PublishApiError::ContractMismatch {
            server_contract: meta.contract,
        });
    }
    Ok(())
}

pub(crate) fn refresh_snapshot(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    project_root: &Path,
    site_id: &str,
) -> Result<LocalPublishState, PublishApiError> {
    ensure_contract_012(http)?;
    let prev = match state::read_state(project_root) {
        Ok(st) => st.filter(|s| s.site_id == site_id),
        Err(e) => {
            crate::core::log(&format!(
                "publish: ignoring unreadable local state during snapshot refresh: {e}"
            ));
            None
        }
    };
    let if_none_match = prev.as_ref().and_then(|p| p.etag.as_deref());
    match http.get_snapshot(token, site_id, if_none_match)? {
        SnapshotFetchResult::NotModified { etag } => {
            if let Some(mut existing) = prev {
                existing.last_synced_at = now_unix_ms();
                if etag.is_some() {
                    existing.etag = etag;
                }
                if let Err(e) = state::write_state(project_root, &existing) {
                    crate::core::log(&format!(
                        "publish: failed to persist refreshed snapshot cache: {e}"
                    ));
                }
                return Ok(existing);
            }
            match http.get_snapshot(token, site_id, None)? {
                SnapshotFetchResult::Modified { snapshot, etag } => {
                    let fresh =
                        LocalPublishState::from_snapshot(&snapshot, etag, now_unix_ms(), None);
                    if let Err(e) = state::write_state(project_root, &fresh) {
                        crate::core::log(&format!(
                            "publish: failed to persist snapshot cache: {e}"
                        ));
                    }
                    Ok(fresh)
                }
                SnapshotFetchResult::NotModified { .. } => Err(PublishApiError::InvalidResponse(
                    "unexpected 304 without If-None-Match".to_string(),
                )),
            }
        }
        SnapshotFetchResult::Modified { snapshot, etag } => {
            let fresh =
                LocalPublishState::from_snapshot(&snapshot, etag, now_unix_ms(), prev.as_ref());
            if let Err(e) = state::write_state(project_root, &fresh) {
                crate::core::log(&format!(
                    "publish: failed to persist updated snapshot cache: {e}"
                ));
            }
            Ok(fresh)
        }
    }
}

pub(crate) fn build_site_link(
    binding: &PublishYamlBlock,
    local_state: Option<&LocalPublishState>,
) -> PublishSiteLink {
    let custom_domain = local_state.and_then(|s| s.custom_domain.clone());
    let live_url = live_url_for(&binding.slug, custom_domain.as_deref());
    let storage_bytes = local_state
        .map(|s| {
            let html: u64 = s.live_nodes.values().filter_map(|n| n.html_bytes).sum();
            let assets: u64 = s.live_assets.values().map(|a| a.bytes).sum();
            html.saturating_add(assets)
        })
        .unwrap_or(0);
    PublishSiteLink {
        site_id: binding.site_id.clone(),
        slug: binding.slug.clone(),
        kind: binding.kind.clone(),
        lang: binding.lang.clone(),
        state: local_state
            .map(|s| s.state.clone())
            .unwrap_or_else(|| "draft".to_string()),
        live_url,
        custom_domain,
        active_release_id: local_state.and_then(|s| s.active_release_id.clone()),
        previous_release_id: local_state.and_then(|s| s.previous_release_id.clone()),
        can_undo: local_state
            .and_then(|s| s.previous_release_id.as_ref())
            .is_some(),
        last_synced_at: local_state.map(|s| s.last_synced_at),
        studio_node_count: local_state.map(|s| s.studio_node_count).unwrap_or(0),
        storage_bytes,
    }
}

pub(crate) struct ValidatedCreateSite {
    pub(crate) slug: String,
    pub(crate) title: String,
    pub(crate) author: String,
    pub(crate) lang: String,
    pub(crate) kind: String,
    pub(crate) cover_path: Option<String>,
}

pub(crate) fn validate_create_site_input(
    input: &PublishCreateSiteInput,
) -> Result<ValidatedCreateSite, PublishRunOutcome> {
    let slug = input.slug.trim().to_ascii_lowercase();
    if validate_new_site_slug(&slug).is_err() {
        return Err(PublishRunOutcome::Error {
            error: ui_error(
                "invalid",
                "Choose a valid site address (3-40 lowercase letters, digits, or hyphens).",
                false,
            ),
        });
    }
    let author = input.author.trim();
    if author.is_empty() || author.chars().count() > 120 {
        return Err(PublishRunOutcome::Error {
            error: ui_error("invalid", "Enter an author name (1-120 characters).", false),
        });
    }
    let title = input.title.trim();
    if title.is_empty() || title.chars().count() > 160 {
        return Err(PublishRunOutcome::Error {
            error: ui_error("invalid", "Enter a book title (1-160 characters).", false),
        });
    }
    let Some(lang) = normalize_lang_tag(&input.lang) else {
        return Err(PublishRunOutcome::Error {
            error: ui_error(
                "invalid",
                "Choose a valid language code (for example en or id).",
                false,
            ),
        });
    };
    let cover_path = match input
        .cover_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(rel) => match config::validate_relative_cover_path(rel) {
            Ok(clean) => Some(clean),
            Err(err) => {
                return Err(PublishRunOutcome::Error {
                    error: ui_error("invalid", &err.to_string(), false),
                });
            }
        },
    };
    let kind = if input.kind == "book" {
        "book".to_string()
    } else {
        "serial".to_string()
    };
    Ok(ValidatedCreateSite {
        slug,
        title: title.to_string(),
        author: author.to_string(),
        lang,
        kind,
        cover_path,
    })
}

pub(crate) fn create_site_remote(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    v: &ValidatedCreateSite,
    emit: &mut dyn FnMut(PublishProgressEvent),
) -> Result<SiteSummary, PublishRunOutcome> {
    if let Err(err) = ensure_contract_012(http) {
        return Err(PublishRunOutcome::Error {
            error: api_error_to_ui(&err, Vec::new()),
        });
    }

    emit(PublishProgressEvent {
        stage: "creating_site".to_string(),
        done: 0,
        total: 1,
        message: None,
    });

    match http.create_site(
        token,
        &CreateSiteRequest {
            slug: v.slug.clone(),
            title: v.title.clone(),
            lang: v.lang.clone(),
            kind: v.kind.clone(),
        },
    ) {
        Ok(s) => Ok(s),
        Err(PublishApiError::Api {
            code: PublishErrorCode::SlugTaken,
            ..
        }) => match try_adopt_lost_201_draft(http, token, &v.slug) {
            Ok(Some(adopted)) => Ok(adopted),
            Ok(None) => Err(PublishRunOutcome::SlugTaken),
            Err(err) => Err(PublishRunOutcome::Error {
                error: api_error_to_ui(&err, Vec::new()),
            }),
        },
        Err(err) => Err(PublishRunOutcome::Error {
            error: api_error_to_ui(&err, Vec::new()),
        }),
    }
}

pub(crate) fn yaml_block_for_new_site(
    site: &SiteSummary,
    v: &ValidatedCreateSite,
    input: &PublishCreateSiteInput,
) -> PublishYamlBlock {
    PublishYamlBlock {
        site_id: site.site_id.clone(),
        slug: site.slug.clone(),
        kind: v.kind.clone(),
        lang: v.lang.clone(),
        subtitle: input
            .subtitle
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        blurb: input
            .blurb
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        status: input.status.clone(),
        tags: input.tags.clone(),
        support_links: input.support_links.clone(),
        cover_path: v.cover_path.clone(),
    }
}

#[cfg(test)]
pub(crate) fn create_site_and_publish(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    project: &mut Project,
    input: &PublishCreateSiteInput,
    max_asset_bytes: u64,
    emit: &mut dyn FnMut(PublishProgressEvent),
) -> PublishRunOutcome {
    let v = match validate_create_site_input(input) {
        Ok(v) => v,
        Err(outcome) => return outcome,
    };
    let site_summary = match create_site_remote(http, token, &v, emit) {
        Ok(s) => s,
        Err(outcome) => return outcome,
    };
    let block = yaml_block_for_new_site(&site_summary, &v, input);
    if let Err(err) = config::write_binding(project, &block, Some(&v.title), Some(&v.author)) {
        return PublishRunOutcome::Error {
            error: ui_error("io", &err.to_string(), false),
        };
    }

    run_publish(
        http,
        token,
        project,
        &PublishRunInput {
            publish_node_ids: input.chapter_ids.clone(),
            remove_node_ids: Vec::new(),
            confirm_bring_online: true,
        },
        max_asset_bytes,
        emit,
    )
}

fn try_adopt_lost_201_draft(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    slug: &str,
) -> Result<Option<SiteSummary>, PublishApiError> {
    let sites = http.list_sites(token)?;
    Ok(sites
        .into_iter()
        .find(|s| s.slug == slug && s.state == "draft" && s.active_release_id.is_none()))
}

#[cfg(test)]
pub(crate) fn run_publish(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    project: &mut Project,
    input: &PublishRunInput,
    max_asset_bytes: u64,
    emit: &mut dyn FnMut(PublishProgressEvent),
) -> PublishRunOutcome {
    let snap = match PublishProjectSnapshot::from_project(project) {
        Ok(s) => s,
        Err(e) => {
            return PublishRunOutcome::Error {
                error: ui_error("io", &e.to_string(), false),
            };
        }
    };
    run_publish_snapshot(http, token, &snap, input, max_asset_bytes, emit)
}

fn input_has_unapplied_work(
    local_state: &LocalPublishState,
    book_meta: &crate::core::publish_model::PublishBookMeta,
    bundle: &CompiledBundle,
    input: &PublishRunInput,
) -> bool {
    if input
        .remove_node_ids
        .iter()
        .any(|id| local_state.live_nodes.contains_key(id))
    {
        return true;
    }
    let req = build_preflight_request(local_state, book_meta, bundle, input, now_unix_ms());
    !req.ops.upserts.is_empty()
        || !req.ops.moves.is_empty()
        || !req.ops.deletes.is_empty()
        || local_state.live_metadata.as_ref() != Some(&req.metadata)
}

fn new_journal_for_input(
    root: &Path,
    site_id: &str,
    local_state: &LocalPublishState,
    book_meta: &crate::core::publish_model::PublishBookMeta,
    bundle: &CompiledBundle,
    input: &PublishRunInput,
) -> Result<PendingPublishJournal, PublishRunOutcome> {
    let req = build_preflight_request(local_state, book_meta, bundle, input, now_unix_ms());
    let req_json = canonical_json(&serde_json::to_value(&req).unwrap_or(serde_json::Value::Null));
    let j = PendingPublishJournal {
        site_id: site_id.to_string(),
        client_release_id: req.client_release_id,
        request_json: req_json,
        release_id: None,
        uploaded_hashes: Vec::new(),
        created_at_ms: now_unix_ms(),
    };
    if let Err(e) = state::write_pending(root, &j) {
        return Err(PublishRunOutcome::Error {
            error: ui_error("io", &e.to_string(), false),
        });
    }
    Ok(j)
}

pub(crate) fn run_publish_snapshot(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    snap: &PublishProjectSnapshot,
    input: &PublishRunInput,
    max_asset_bytes: u64,
    emit: &mut dyn FnMut(PublishProgressEvent),
) -> PublishRunOutcome {
    let root = snap.root.clone();
    let Some(binding) = config::read_binding(&snap.project_file) else {
        return PublishRunOutcome::Error {
            error: ui_error(
                "invalid",
                "This book is not linked to a Kalem Publish site.",
                false,
            ),
        };
    };
    let book_meta = config::read_book_meta(&snap.project_file);

    let existing_pending = match state::read_pending(&root) {
        Ok(pending) => pending.filter(|p| p.site_id == binding.site_id),
        Err(e) => {
            return PublishRunOutcome::Error {
                error: ui_error(
                    "corrupt_state",
                    &format!("Local publish recovery journal is unreadable: {e}"),
                    false,
                ),
            };
        }
    };
    let prev_cached_state = match state::read_state(&root) {
        Ok(st) => st.filter(|s| s.site_id == binding.site_id),
        Err(e) if existing_pending.is_some() => {
            return PublishRunOutcome::Error {
                error: ui_error(
                    "corrupt_state",
                    &format!("Local publish state cache is unreadable during recovery: {e}"),
                    false,
                ),
            };
        }
        Err(e) => {
            crate::core::log(&format!(
                "publish: ignoring unreadable local state cache before refresh: {e}"
            ));
            None
        }
    };

    emit(PublishProgressEvent {
        stage: "syncing_snapshot".to_string(),
        done: 0,
        total: 1,
        message: None,
    });

    let mut local_state = match refresh_snapshot(http, token, &root, &binding.site_id) {
        Ok(s) => s,
        Err(err) => {
            return PublishRunOutcome::Error {
                error: api_error_to_ui(&err, Vec::new()),
            };
        }
    };

    if local_state.state == "taken_down" {
        return PublishRunOutcome::Error {
            error: ui_error(
                "taken_down",
                "This site has been taken down and cannot accept new publishes.",
                true,
            ),
        };
    }
    if local_state.state == "unpublished" && !input.confirm_bring_online {
        return PublishRunOutcome::OfflineSiteConfirm {
            remote_state: local_state.state.clone(),
        };
    }

    let extra_ids = existing_pending
        .as_ref()
        .map(|p| extra_node_ids_from_pending(&p.request_json))
        .unwrap_or_default();

    let compiled_bundle = match compile_publish_bundle_snapshot(
        snap,
        &book_meta,
        &local_state,
        input,
        &extra_ids,
        max_asset_bytes,
    ) {
        Ok(b) => b,
        Err(err) => return PublishRunOutcome::Error { error: err },
    };

    let mut replaying_pending = existing_pending.is_some();
    let mut pending_from_crash = existing_pending.is_some();
    let mut pre_base_cache = if replaying_pending {
        prev_cached_state
            .as_ref()
            .unwrap_or(&local_state)
            .to_local_base_cache()
    } else {
        local_state.to_local_base_cache()
    };

    let mut journal = if let Some(pending) = existing_pending {
        pending
    } else {
        match new_journal_for_input(
            &root,
            &binding.site_id,
            &local_state,
            &book_meta,
            &compiled_bundle,
            input,
        ) {
            Ok(j) => j,
            Err(outcome) => return outcome,
        }
    };

    let mut rebase_attempts = 0usize;
    let mut abort_retries = 0usize;

    loop {
        emit(PublishProgressEvent {
            stage: "preflight".to_string(),
            done: 0,
            total: 1,
            message: None,
        });

        let pre = match http.preflight_release_raw(token, &binding.site_id, &journal.request_json) {
            Ok(p) => p,
            Err(PublishApiError::Api {
                code: PublishErrorCode::StaleBase,
                ..
            }) => {
                match handle_stale_base(
                    http,
                    token,
                    &root,
                    &binding.site_id,
                    &mut local_state,
                    &mut pre_base_cache,
                    &mut journal,
                    &mut rebase_attempts,
                    5000,
                ) {
                    StaleBaseDecision::Retry => {
                        replaying_pending = false;
                        continue;
                    }
                    StaleBaseDecision::Done(outcome) => return outcome,
                }
            }
            Err(err) => {
                if !matches!(err, PublishApiError::Network(_) | PublishApiError::Timeout) {
                    state::clear_pending(&root);
                }
                return PublishRunOutcome::Error {
                    error: api_error_to_ui(&err, Vec::new()),
                };
            }
        };

        if pre.state == "committed" {
            state::clear_pending(&root);
            if pending_from_crash {
                let fresh = match refresh_snapshot(http, token, &root, &binding.site_id) {
                    Ok(s) => s,
                    Err(err) => {
                        return PublishRunOutcome::Error {
                            error: api_error_to_ui(&err, Vec::new()),
                        };
                    }
                };
                local_state = fresh;
                pending_from_crash = false;
                replaying_pending = false;
                if input_has_unapplied_work(&local_state, &book_meta, &compiled_bundle, input) {
                    pre_base_cache = local_state.to_local_base_cache();
                    journal = match new_journal_for_input(
                        &root,
                        &binding.site_id,
                        &local_state,
                        &book_meta,
                        &compiled_bundle,
                        input,
                    ) {
                        Ok(j) => j,
                        Err(outcome) => return outcome,
                    };
                    continue;
                }
            } else if let Ok(fresh) = refresh_snapshot(http, token, &root, &binding.site_id) {
                local_state = fresh;
            }
            let live_url = live_url_for(&binding.slug, local_state.custom_domain.as_deref());
            return PublishRunOutcome::Published {
                release_id: pre.release_id,
                live_url,
                published_count: compiled_bundle.touched_publish_count,
                removed_count: input.remove_node_ids.len() as u32,
                can_undo: local_state.previous_release_id.is_some(),
            };
        }
        if pre.state == "superseded" {
            state::clear_pending(&root);
            match handle_stale_base(
                http,
                token,
                &root,
                &binding.site_id,
                &mut local_state,
                &mut pre_base_cache,
                &mut journal,
                &mut rebase_attempts,
                5000,
            ) {
                StaleBaseDecision::Retry => {
                    replaying_pending = false;
                    continue;
                }
                StaleBaseDecision::Done(outcome) => return outcome,
            }
        }
        if pre.state == "aborted" {
            state::clear_pending(&root);
            replaying_pending = false;
            pending_from_crash = false;
            if abort_retries >= 1 {
                return PublishRunOutcome::Error {
                    error: ui_error(
                        "invalid_state",
                        "Release was aborted; please try again.",
                        false,
                    ),
                };
            }
            abort_retries += 1;
            pre_base_cache = local_state.to_local_base_cache();
            journal = match new_journal_for_input(
                &root,
                &binding.site_id,
                &local_state,
                &book_meta,
                &compiled_bundle,
                input,
            ) {
                Ok(j) => j,
                Err(outcome) => return outcome,
            };
            continue;
        }

        if replaying_pending
            && pre
                .missing_hashes
                .iter()
                .any(|h| !compiled_bundle.blobs.contains_key(h))
        {
            best_effort_abort(http, token, &root, &binding.site_id, &pre.release_id);
            state::clear_pending(&root);
            replaying_pending = false;
            pending_from_crash = false;
            if let Ok(fresh) = refresh_snapshot(http, token, &root, &binding.site_id) {
                local_state = fresh;
            }
            pre_base_cache = local_state.to_local_base_cache();
            journal = match new_journal_for_input(
                &root,
                &binding.site_id,
                &local_state,
                &book_meta,
                &compiled_bundle,
                input,
            ) {
                Ok(j) => j,
                Err(outcome) => return outcome,
            };
            continue;
        }

        journal.release_id = Some(pre.release_id.clone());
        if let Err(e) = state::write_pending(&root, &journal) {
            best_effort_abort(http, token, &root, &binding.site_id, &pre.release_id);
            return PublishRunOutcome::Error {
                error: ui_error("io", &e.to_string(), false),
            };
        }

        if let Err(err) = upload_missing_blobs(
            http,
            token,
            &binding.site_id,
            &pre.release_id,
            &pre.missing_hashes,
            &compiled_bundle,
            emit,
        ) {
            if matches!(
                err,
                PublishApiError::Api {
                    code: PublishErrorCode::StaleBase,
                    ..
                }
            ) {
                best_effort_abort(http, token, &root, &binding.site_id, &pre.release_id);
                match handle_stale_base(
                    http,
                    token,
                    &root,
                    &binding.site_id,
                    &mut local_state,
                    &mut pre_base_cache,
                    &mut journal,
                    &mut rebase_attempts,
                    5000,
                ) {
                    StaleBaseDecision::Retry => {
                        replaying_pending = false;
                        continue;
                    }
                    StaleBaseDecision::Done(outcome) => return outcome,
                }
            }
            if !matches!(err, PublishApiError::Network(_) | PublishApiError::Timeout) {
                best_effort_abort(http, token, &root, &binding.site_id, &pre.release_id);
                state::clear_pending(&root);
            }
            return PublishRunOutcome::Error {
                error: api_error_to_ui(&err, Vec::new()),
            };
        }

        emit(PublishProgressEvent {
            stage: "committing".to_string(),
            done: 0,
            total: 1,
            message: None,
        });

        match http.commit_release(token, &binding.site_id, &pre.release_id) {
            Ok(committed) => {
                finish_publish_state(http, token, &root, &binding.site_id, &compiled_bundle);
                state::clear_pending(&root);
                if pending_from_crash {
                    let fresh = match refresh_snapshot(http, token, &root, &binding.site_id) {
                        Ok(s) => s,
                        Err(err) => {
                            return PublishRunOutcome::Error {
                                error: api_error_to_ui(&err, Vec::new()),
                            };
                        }
                    };
                    local_state = fresh;
                    pending_from_crash = false;
                    replaying_pending = false;
                    if input_has_unapplied_work(&local_state, &book_meta, &compiled_bundle, input) {
                        pre_base_cache = local_state.to_local_base_cache();
                        journal = match new_journal_for_input(
                            &root,
                            &binding.site_id,
                            &local_state,
                            &book_meta,
                            &compiled_bundle,
                            input,
                        ) {
                            Ok(j) => j,
                            Err(outcome) => return outcome,
                        };
                        continue;
                    }
                }
                let live_url = live_url_for(&binding.slug, committed.site.custom_domain.as_deref());
                return PublishRunOutcome::Published {
                    release_id: committed.release.release_id,
                    live_url,
                    published_count: compiled_bundle.touched_publish_count,
                    removed_count: input.remove_node_ids.len() as u32,
                    can_undo: committed.site.previous_release_id.is_some(),
                };
            }
            Err(PublishApiError::Api {
                code: PublishErrorCode::InvalidState,
                ..
            }) => {
                if let Ok(fresh) = refresh_snapshot(http, token, &root, &binding.site_id) {
                    let already_landed = if fresh.last_commit_release_kalem.as_deref()
                        == Some(pre.release_id.as_str())
                    {
                        finish_publish_state(
                            http,
                            token,
                            &root,
                            &binding.site_id,
                            &compiled_bundle,
                        );
                        Some(pre.release_id)
                    } else if let Ok(replay) =
                        http.preflight_release_raw(token, &binding.site_id, &journal.request_json)
                        && replay.state == "committed"
                    {
                        Some(replay.release_id)
                    } else {
                        None
                    };
                    if let Some(landed_id) = already_landed {
                        state::clear_pending(&root);
                        local_state = fresh;
                        if pending_from_crash {
                            pending_from_crash = false;
                            replaying_pending = false;
                            if input_has_unapplied_work(
                                &local_state,
                                &book_meta,
                                &compiled_bundle,
                                input,
                            ) {
                                pre_base_cache = local_state.to_local_base_cache();
                                journal = match new_journal_for_input(
                                    &root,
                                    &binding.site_id,
                                    &local_state,
                                    &book_meta,
                                    &compiled_bundle,
                                    input,
                                ) {
                                    Ok(j) => j,
                                    Err(outcome) => return outcome,
                                };
                                continue;
                            }
                        }
                        let live_url =
                            live_url_for(&binding.slug, local_state.custom_domain.as_deref());
                        return PublishRunOutcome::Published {
                            release_id: landed_id,
                            live_url,
                            published_count: compiled_bundle.touched_publish_count,
                            removed_count: input.remove_node_ids.len() as u32,
                            can_undo: local_state.previous_release_id.is_some(),
                        };
                    }
                }
                state::clear_pending(&root);
                return PublishRunOutcome::Error {
                    error: ui_error(
                        "invalid_state",
                        "This release is no longer staging. Refresh and try publishing again.",
                        false,
                    ),
                };
            }
            Err(PublishApiError::Api {
                code: PublishErrorCode::StaleBase,
                ..
            }) => {
                if best_effort_abort(http, token, &root, &binding.site_id, &pre.release_id)
                    && let Ok(fresh) = refresh_snapshot(http, token, &root, &binding.site_id)
                    && fresh.last_commit_release_kalem.as_deref() == Some(pre.release_id.as_str())
                {
                    state::clear_pending(&root);
                    local_state = fresh;
                    if pending_from_crash {
                        pending_from_crash = false;
                        replaying_pending = false;
                        if input_has_unapplied_work(
                            &local_state,
                            &book_meta,
                            &compiled_bundle,
                            input,
                        ) {
                            pre_base_cache = local_state.to_local_base_cache();
                            journal = match new_journal_for_input(
                                &root,
                                &binding.site_id,
                                &local_state,
                                &book_meta,
                                &compiled_bundle,
                                input,
                            ) {
                                Ok(j) => j,
                                Err(outcome) => return outcome,
                            };
                            continue;
                        }
                    }
                    let live_url =
                        live_url_for(&binding.slug, local_state.custom_domain.as_deref());
                    return PublishRunOutcome::Published {
                        release_id: pre.release_id,
                        live_url,
                        published_count: compiled_bundle.touched_publish_count,
                        removed_count: input.remove_node_ids.len() as u32,
                        can_undo: local_state.previous_release_id.is_some(),
                    };
                }
                match handle_stale_base(
                    http,
                    token,
                    &root,
                    &binding.site_id,
                    &mut local_state,
                    &mut pre_base_cache,
                    &mut journal,
                    &mut rebase_attempts,
                    5000,
                ) {
                    StaleBaseDecision::Retry => {
                        replaying_pending = false;
                        continue;
                    }
                    StaleBaseDecision::Done(outcome) => return outcome,
                }
            }
            Err(err) => {
                let mut chap_titles = Vec::new();
                if matches!(
                    err,
                    PublishApiError::Api {
                        code: PublishErrorCode::GatedNodeNoImages
                            | PublishErrorCode::GatedNodeHasImages,
                        ..
                    }
                ) {
                    for ch in &compiled_bundle.plan.chapters {
                        if compiled_bundle
                            .chapters_by_id
                            .get(&ch.node_id)
                            .is_some_and(|c| c.has_images)
                        {
                            chap_titles.push(ch.title.clone());
                        }
                    }
                }
                let keep_journal =
                    matches!(err, PublishApiError::Network(_) | PublishApiError::Timeout)
                        || matches!(
                            err,
                            PublishApiError::Api { status, .. } if status >= 500 || status == 429
                        );
                if !keep_journal {
                    state::clear_pending(&root);
                }
                return PublishRunOutcome::Error {
                    error: api_error_to_ui(&err, chap_titles),
                };
            }
        }
    }
}

fn finish_publish_state(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    project_root: &Path,
    site_id: &str,
    bundle: &CompiledBundle,
) {
    if let Ok(mut fresh) = refresh_snapshot(http, token, project_root, site_id) {
        for (id, compiled) in &bundle.chapters_by_id {
            if let Some(node) = fresh.live_nodes.get_mut(id) {
                node.cached_plain_text = Some(compiled.plain_text.clone());
                node.asset_hashes = compiled.asset_hashes.clone();
            }
        }
        if let Err(e) = state::write_state(project_root, &fresh) {
            crate::core::log(&format!(
                "publish: failed to persist post-commit state cache: {e}"
            ));
        }
    }
}

pub(crate) fn new_client_release_id() -> String {
    let mut bytes = [0u8; 12];
    rand::rng().fill_bytes(&mut bytes);
    let mut out = String::from("rel_");
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub(crate) fn ui_error(code: &str, message: &str, hard_stop: bool) -> PublishUiError {
    PublishUiError {
        code: code.to_string(),
        message: message.to_string(),
        retry_after_secs: None,
        chapter_titles: Vec::new(),
        hard_stop,
    }
}

pub(crate) fn api_error_to_ui(
    err: &PublishApiError,
    chapter_titles: Vec<String>,
) -> PublishUiError {
    let hard_stop = matches!(
        err,
        PublishApiError::Api { code, .. } if code.is_hard_stop()
    ) || matches!(
        err,
        PublishApiError::ClientTooOld { .. } | PublishApiError::ContractMismatch { .. }
    );
    PublishUiError {
        code: err.code_str().to_string(),
        message: err.to_string(),
        retry_after_secs: err.retry_after_secs(),
        chapter_titles,
        hard_stop,
    }
}
