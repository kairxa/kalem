use std::path::Path;

use kalem_publish_client::errors::{PublishApiError, PublishErrorCode};
use kalem_publish_client::patch::{RebaseOutcome, RebaseRefusal, analyze_stale_base_rebase};
use kalem_publish_client::wire::{
    PublishPreflightRequest, ReleaseMode, RollbackRequest, canonical_json,
};
use zeroize::Zeroizing;

use super::config::PublishYamlBlock;
use super::engine::{
    api_error_to_ui, live_url_for, new_client_release_id, now_unix_ms, refresh_snapshot, ui_error,
};
use super::http::{PublishHttp, SnapshotFetchResult};
use super::state::{self, LocalPublishState, PendingPublishJournal};
use crate::core::publish_model::{PublishClashChapter, PublishRollbackOutcome, PublishRunOutcome};

const MAX_AUTO_REBASES: usize = 2;

pub(crate) fn best_effort_abort(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    project_root: &Path,
    site_id: &str,
    release_id: &str,
) -> bool {
    match http.abort_release(token, site_id, release_id) {
        Ok(()) => false,
        Err(PublishApiError::Api {
            code: PublishErrorCode::AlreadyCommitted,
            ..
        }) => {
            let _ = refresh_snapshot(http, token, project_root, site_id);
            true
        }
        Err(_) => false,
    }
}

pub(crate) enum StaleBaseDecision {
    Retry,
    Done(PublishRunOutcome),
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_stale_base(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    project_root: &Path,
    site_id: &str,
    local_state: &mut LocalPublishState,
    pre_base_cache: &mut kalem_publish_client::patch::LocalBaseCache,
    journal: &mut PendingPublishJournal,
    rebase_attempts: &mut usize,
    max_nodes: usize,
) -> StaleBaseDecision {
    let fresh_snap = match http.get_snapshot(token, site_id, None) {
        Ok(SnapshotFetchResult::Modified { snapshot, etag }) => {
            let fresh_state =
                LocalPublishState::from_snapshot(&snapshot, etag, now_unix_ms(), Some(local_state));
            if let Err(e) = state::write_state(project_root, &fresh_state) {
                return StaleBaseDecision::Done(PublishRunOutcome::Error {
                    error: ui_error("io", &e.to_string(), false),
                });
            }
            *local_state = fresh_state;
            *snapshot
        }
        Ok(SnapshotFetchResult::NotModified { .. }) => {
            state::clear_pending(project_root);
            return StaleBaseDecision::Done(PublishRunOutcome::Error {
                error: ui_error(
                    "stale_base",
                    "Site changed remotely; refresh and try again.",
                    false,
                ),
            });
        }
        Err(err) => {
            if !matches!(err, PublishApiError::Network(_) | PublishApiError::Timeout) {
                state::clear_pending(project_root);
            }
            return StaleBaseDecision::Done(PublishRunOutcome::Error {
                error: api_error_to_ui(&err, Vec::new()),
            });
        }
    };

    if *rebase_attempts >= MAX_AUTO_REBASES {
        state::clear_pending(project_root);
        return StaleBaseDecision::Done(PublishRunOutcome::Clash {
            chapters: Vec::new(),
            metadata_changed: false,
            remote_state: fresh_snap.state,
        });
    }

    let Ok(mut attempted_req) =
        serde_json::from_str::<PublishPreflightRequest>(&journal.request_json)
    else {
        state::clear_pending(project_root);
        return StaleBaseDecision::Done(PublishRunOutcome::Clash {
            chapters: Vec::new(),
            metadata_changed: false,
            remote_state: fresh_snap.state,
        });
    };

    match analyze_stale_base_rebase(
        pre_base_cache,
        &fresh_snap,
        &attempted_req.ops,
        attempted_req.scope_kind,
        max_nodes,
    ) {
        RebaseOutcome::Clean(rebased) => {
            *rebase_attempts += 1;
            attempted_req.client_release_id = new_client_release_id();
            attempted_req.base_release_id = rebased.new_base_release_id;
            attempted_req.ops = rebased.ops;
            attempted_req.scope_kind = rebased.scope_kind;
            attempted_req.mode = ReleaseMode::Patch;
            let req_json = canonical_json(
                &serde_json::to_value(&attempted_req).unwrap_or(serde_json::Value::Null),
            );
            *pre_base_cache = local_state.to_local_base_cache();
            *journal = PendingPublishJournal {
                site_id: site_id.to_string(),
                client_release_id: attempted_req.client_release_id,
                request_json: req_json,
                release_id: None,
                uploaded_hashes: Vec::new(),
                created_at_ms: now_unix_ms(),
            };
            if let Err(e) = state::write_pending(project_root, journal) {
                return StaleBaseDecision::Done(PublishRunOutcome::Error {
                    error: ui_error("io", &e.to_string(), false),
                });
            }
            StaleBaseDecision::Retry
        }
        RebaseOutcome::Refused(refusal) => {
            state::clear_pending(project_root);
            match refusal {
                RebaseRefusal::RemoteOfflineOrTakenDown { remote_state } => {
                    if remote_state == "taken_down" {
                        StaleBaseDecision::Done(PublishRunOutcome::Error {
                            error: ui_error(
                                "taken_down",
                                "This site has been taken down and cannot accept publishes.",
                                true,
                            ),
                        })
                    } else {
                        StaleBaseDecision::Done(PublishRunOutcome::OfflineSiteConfirm {
                            remote_state,
                        })
                    }
                }
                RebaseRefusal::MetadataChanged => {
                    StaleBaseDecision::Done(PublishRunOutcome::Clash {
                        chapters: Vec::new(),
                        metadata_changed: true,
                        remote_state: fresh_snap.state,
                    })
                }
                RebaseRefusal::StructuralClash(chaps) => {
                    StaleBaseDecision::Done(PublishRunOutcome::Clash {
                        chapters: chaps
                            .into_iter()
                            .map(|c| PublishClashChapter {
                                node_id: c.node_id,
                                title: c.title,
                            })
                            .collect(),
                        metadata_changed: false,
                        remote_state: fresh_snap.state,
                    })
                }
                RebaseRefusal::UnhydratedLocalCache | RebaseRefusal::DryRunConflict(_) => {
                    StaleBaseDecision::Done(PublishRunOutcome::Clash {
                        chapters: Vec::new(),
                        metadata_changed: false,
                        remote_state: fresh_snap.state,
                    })
                }
            }
        }
    }
}

pub(crate) fn run_rollback(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    project_root: &Path,
    binding: &PublishYamlBlock,
    confirm_whole_site: bool,
) -> PublishRollbackOutcome {
    let expected = match state::read_state(project_root) {
        Ok(st) => st
            .filter(|s| s.site_id == binding.site_id)
            .and_then(|s| s.active_release_id),
        Err(e) => {
            return PublishRollbackOutcome::Error {
                error: ui_error(
                    "corrupt_state",
                    &format!("Local publish state cache is unreadable: {e}"),
                    false,
                ),
            };
        }
    };
    let req = RollbackRequest {
        expected_release_id: expected,
        confirm_whole_site: confirm_whole_site.then_some(true),
    };
    match http.rollback_site(token, &binding.site_id, &req) {
        Ok(res) => {
            let _ = refresh_snapshot(http, token, project_root, &binding.site_id);
            let live_url = live_url_for(&binding.slug, res.site.custom_domain.as_deref());
            PublishRollbackOutcome::RolledBack {
                release_id: res.release.release_id,
                live_url,
            }
        }
        Err(PublishApiError::Api {
            code: PublishErrorCode::RollbackCrossesSource,
            ..
        }) => PublishRollbackOutcome::ConfirmWholeSite,
        Err(err) => PublishRollbackOutcome::Error {
            error: api_error_to_ui(&err, Vec::new()),
        },
    }
}
