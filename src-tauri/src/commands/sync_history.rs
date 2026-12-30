use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use tauri::{AppHandle, State};

use super::AppState;
use super::sync::worker;
use crate::core::IpcError;
use crate::core::model::DiffGranularity;
use crate::core::project::history::{OnlineCompareInput, OnlineRestoreInput};
use crate::core::sync_model::{
    SyncOnlineBrowseFail, SyncOnlineHistoryCompareResult, SyncOnlineHistoryListResult,
    SyncOnlineHistoryRestoreResult, SyncOnlineHistorySnapshot, SyncOnlineHistorySnapshotResult,
    SyncOnlineRestoreFail, SyncOnlineRestoreMode,
};
use crate::sync::worker::CancelFlag;
use crate::sync::worker::history_browse::{
    BrowseContext, DEFAULT_PAGE_SIZE, HistoryBrowseOp, HistoryBrowseReq, MAX_PAGE_SIZE,
};

const BROWSE_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_CONCURRENT_COMPARE: usize = 2;

struct WorkPool {
    avail: Mutex<usize>,
    wake: Condvar,
}

struct PoolPermit(&'static WorkPool);

impl Drop for PoolPermit {
    fn drop(&mut self) {
        let mut guard = self.0.avail.lock().unwrap_or_else(|p| p.into_inner());
        *guard += 1;
        self.0.wake.notify_one();
    }
}

fn compare_pool() -> &'static WorkPool {
    static POOL: OnceLock<WorkPool> = OnceLock::new();
    POOL.get_or_init(|| WorkPool {
        avail: Mutex::new(MAX_CONCURRENT_COMPARE),
        wake: Condvar::new(),
    })
}

fn acquire_compare_permit(cancel: &CancelFlag, deadline: Instant) -> Option<PoolPermit> {
    let pool = compare_pool();
    let mut guard = pool.avail.lock().unwrap_or_else(|p| p.into_inner());
    loop {
        if cancel.is_cancelled() || Instant::now() >= deadline {
            return None;
        }
        if *guard > 0 {
            *guard -= 1;
            return Some(PoolPermit(pool));
        }
        let left = deadline.saturating_duration_since(Instant::now());
        let (next, _) = pool
            .wake
            .wait_timeout(guard, left.min(Duration::from_millis(50)))
            .unwrap_or_else(|p| p.into_inner());
        guard = next;
    }
}

fn open_browse_session(
    app: &AppHandle,
    state: &AppState,
    binding_nonce: &str,
) -> Result<
    (
        Arc<crate::core::project::Shared>,
        Arc<crate::sync::worker::Handle>,
        u64,
    ),
    SyncOnlineBrowseFail,
> {
    let Some(shared) = state.lock().as_ref().map(|p| p.shared()) else {
        return Err(SyncOnlineBrowseFail::StaleBinding);
    };
    let Some(handle) = worker(app, state) else {
        return Err(SyncOnlineBrowseFail::Offline);
    };
    let (account_epoch, account) = handle.account_session();
    if account.is_none() {
        return Err(SyncOnlineBrowseFail::SignedOut);
    }
    if !handle.validate_active_binding(&shared, account_epoch, binding_nonce) {
        return Err(SyncOnlineBrowseFail::StaleBinding);
    }
    Ok((shared, handle, account_epoch))
}

fn wait_reply<T>(
    rx: mpsc::Receiver<T>,
    cancel: &CancelFlag,
    deadline: Instant,
    on_timeout: impl FnOnce() -> T,
    on_disconnect: impl FnOnce() -> T,
) -> T {
    let wait = deadline.saturating_duration_since(Instant::now());
    match rx.recv_timeout(wait) {
        Ok(val) => val,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            cancel.cancel();
            on_timeout()
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            cancel.cancel();
            on_disconnect()
        }
    }
}

#[tauri::command]
pub async fn sync_history_list(
    app: AppHandle,
    state: State<'_, AppState>,
    binding_nonce: String,
    cursor: Option<String>,
    limit: Option<u32>,
    device: Option<String>,
) -> Result<SyncOnlineHistoryListResult, IpcError> {
    let (shared, handle, account_epoch) = match open_browse_session(&app, &state, &binding_nonce) {
        Ok(session) => session,
        Err(reason) => return Ok(SyncOnlineHistoryListResult::Fail { reason }),
    };
    let cancel = CancelFlag::new();
    let deadline = Instant::now() + BROWSE_TIMEOUT;
    let (done, rx) = mpsc::channel();
    let req = HistoryBrowseReq {
        ctx: BrowseContext {
            shared,
            binding_nonce,
            account_epoch,
            cancel: cancel.clone(),
            deadline,
        },
        op: HistoryBrowseOp::List {
            cursor,
            limit: limit.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, MAX_PAGE_SIZE),
            device,
            done,
        },
    };
    if !handle.history_browse(req) {
        return Ok(SyncOnlineHistoryListResult::Fail {
            reason: SyncOnlineBrowseFail::Offline,
        });
    }
    let out = tauri::async_runtime::spawn_blocking(move || {
        wait_reply(
            rx,
            &cancel,
            deadline,
            || SyncOnlineHistoryListResult::Fail {
                reason: SyncOnlineBrowseFail::TimedOut,
            },
            || SyncOnlineHistoryListResult::Fail {
                reason: SyncOnlineBrowseFail::Superseded,
            },
        )
    })
    .await
    .unwrap_or(SyncOnlineHistoryListResult::Fail {
        reason: SyncOnlineBrowseFail::Superseded,
    });
    Ok(out)
}

#[tauri::command]
pub async fn sync_history_inspect(
    app: AppHandle,
    state: State<'_, AppState>,
    binding_nonce: String,
    device: String,
    counter: u64,
) -> Result<SyncOnlineHistorySnapshotResult, IpcError> {
    let (shared, handle, account_epoch) = match open_browse_session(&app, &state, &binding_nonce) {
        Ok(session) => session,
        Err(reason) => return Ok(SyncOnlineHistorySnapshotResult::Fail { reason }),
    };
    let cancel = CancelFlag::new();
    let deadline = Instant::now() + BROWSE_TIMEOUT;
    let (done, rx) = mpsc::channel();
    let req = HistoryBrowseReq {
        ctx: BrowseContext {
            shared: Arc::clone(&shared),
            binding_nonce: binding_nonce.clone(),
            account_epoch,
            cancel: cancel.clone(),
            deadline,
        },
        op: HistoryBrowseOp::Inspect {
            device,
            counter,
            done,
        },
    };
    if !handle.history_browse(req) {
        return Ok(SyncOnlineHistorySnapshotResult::Fail {
            reason: SyncOnlineBrowseFail::Offline,
        });
    }
    let out = tauri::async_runtime::spawn_blocking(move || {
        let data = match wait_reply(
            rx,
            &cancel,
            deadline,
            || Err(SyncOnlineBrowseFail::TimedOut),
            || Err(SyncOnlineBrowseFail::Superseded),
        ) {
            Ok(data) => data,
            Err(reason) => return SyncOnlineHistorySnapshotResult::Fail { reason },
        };
        if !handle.validate_active_binding(&shared, account_epoch, &binding_nonce) {
            return SyncOnlineHistorySnapshotResult::Fail {
                reason: SyncOnlineBrowseFail::StaleBinding,
            };
        }
        let (files, files_truncated) = shared.map_online_history_files(&data.files);
        SyncOnlineHistorySnapshotResult::Ok(Box::new(SyncOnlineHistorySnapshot {
            binding_nonce: data.binding_nonce,
            device: data.device,
            device_tag: data.device_tag,
            is_this_device: data.is_this_device,
            counter: data.counter,
            time: data.time,
            reason: data.reason,
            title: data.title,
            snapshot_fingerprint: data.snapshot_fingerprint,
            files,
            files_truncated,
            omitted: data.omitted,
            omitted_truncated: data.omitted_truncated,
            file_max: data.file_max,
            unknown_count: data.unknown_count,
        }))
    })
    .await
    .unwrap_or(SyncOnlineHistorySnapshotResult::Fail {
        reason: SyncOnlineBrowseFail::Superseded,
    });
    Ok(out)
}

#[tauri::command]
pub async fn sync_history_compare(
    app: AppHandle,
    state: State<'_, AppState>,
    binding_nonce: String,
    device: String,
    counter: u64,
    archive_path: String,
    granularity: DiffGranularity,
) -> Result<SyncOnlineHistoryCompareResult, IpcError> {
    let (shared, handle, account_epoch) = match open_browse_session(&app, &state, &binding_nonce) {
        Ok(session) => session,
        Err(reason) => return Ok(SyncOnlineHistoryCompareResult::Fail { reason }),
    };
    let cancel = CancelFlag::new();
    let deadline = Instant::now() + BROWSE_TIMEOUT;
    let (done, rx) = mpsc::channel();
    let req = HistoryBrowseReq {
        ctx: BrowseContext {
            shared: Arc::clone(&shared),
            binding_nonce: binding_nonce.clone(),
            account_epoch,
            cancel: cancel.clone(),
            deadline,
        },
        op: HistoryBrowseOp::ReadBlob {
            device,
            counter,
            archive_path: archive_path.clone(),
            done,
        },
    };
    if !handle.history_browse(req) {
        return Ok(SyncOnlineHistoryCompareResult::Fail {
            reason: SyncOnlineBrowseFail::Offline,
        });
    }
    let out = tauri::async_runtime::spawn_blocking(move || {
        let blob = match wait_reply(
            rx,
            &cancel,
            deadline,
            || Err(SyncOnlineBrowseFail::TimedOut),
            || Err(SyncOnlineBrowseFail::Superseded),
        ) {
            Ok(blob) => blob,
            Err(reason) => return SyncOnlineHistoryCompareResult::Fail { reason },
        };
        let Some(_permit) = acquire_compare_permit(&cancel, deadline) else {
            return SyncOnlineHistoryCompareResult::Fail {
                reason: if cancel.is_cancelled() {
                    SyncOnlineBrowseFail::Superseded
                } else {
                    SyncOnlineBrowseFail::TimedOut
                },
            };
        };
        if !handle.validate_active_binding(&shared, account_epoch, &binding_nonce) {
            return SyncOnlineHistoryCompareResult::Fail {
                reason: SyncOnlineBrowseFail::StaleBinding,
            };
        }
        match shared.compare_online_history_file(OnlineCompareInput {
            archive_path: &archive_path,
            raw_bytes: &blob.raw_bytes,
            ident: blob.ident.as_deref(),
            blob_id: &blob.blob_id,
            snapshot_fingerprint: &blob.snapshot_fingerprint,
            granularity,
        }) {
            Ok(cmp) => SyncOnlineHistoryCompareResult::Ok(Box::new(cmp)),
            Err(reason) => SyncOnlineHistoryCompareResult::Fail { reason },
        }
    })
    .await
    .unwrap_or(SyncOnlineHistoryCompareResult::Fail {
        reason: SyncOnlineBrowseFail::Superseded,
    });
    Ok(out)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn sync_history_restore_scene(
    app: AppHandle,
    state: State<'_, AppState>,
    binding_nonce: String,
    expected_instance: String,
    device: String,
    counter: u64,
    archive_path: String,
    mode: SyncOnlineRestoreMode,
    target_doc_id: Option<String>,
    expected_live_hash: Option<String>,
    expected_blob_id: String,
    expected_snapshot_fingerprint: String,
    allow_without_checkpoint: Option<bool>,
    copy_title_suffix: String,
    version_label: String,
) -> Result<SyncOnlineHistoryRestoreResult, IpcError> {
    let (shared, handle, account_epoch) = match open_browse_session(&app, &state, &binding_nonce) {
        Ok(session) => session,
        Err(reason) => {
            return Ok(SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::Browse { reason },
            });
        }
    };
    if shared.sync_save_stamp().instance != expected_instance {
        return Ok(SyncOnlineHistoryRestoreResult::Fail {
            reason: SyncOnlineRestoreFail::Browse {
                reason: SyncOnlineBrowseFail::StaleBinding,
            },
        });
    }
    let cancel = CancelFlag::new();
    let deadline = Instant::now() + BROWSE_TIMEOUT;
    let (done, rx) = mpsc::channel();
    let req = HistoryBrowseReq {
        ctx: BrowseContext {
            shared: Arc::clone(&shared),
            binding_nonce: binding_nonce.clone(),
            account_epoch,
            cancel: cancel.clone(),
            deadline,
        },
        op: HistoryBrowseOp::ReadBlob {
            device,
            counter,
            archive_path: archive_path.clone(),
            done,
        },
    };
    if !handle.history_browse(req) {
        return Ok(SyncOnlineHistoryRestoreResult::Fail {
            reason: SyncOnlineRestoreFail::Browse {
                reason: SyncOnlineBrowseFail::Offline,
            },
        });
    }
    let out = tauri::async_runtime::spawn_blocking(move || {
        let blob = match wait_reply(
            rx,
            &cancel,
            deadline,
            || Err(SyncOnlineBrowseFail::TimedOut),
            || Err(SyncOnlineBrowseFail::Superseded),
        ) {
            Ok(blob) => blob,
            Err(reason) => {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::Browse { reason },
                };
            }
        };
        let Some(_permit) = acquire_compare_permit(&cancel, deadline) else {
            return SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::Browse {
                    reason: if cancel.is_cancelled() {
                        SyncOnlineBrowseFail::Superseded
                    } else {
                        SyncOnlineBrowseFail::TimedOut
                    },
                },
            };
        };
        let auth_shared = Arc::clone(&shared);
        let auth_handle = Arc::clone(&handle);
        let auth_nonce = binding_nonce.clone();
        let authorize = move || {
            auth_shared.is_open()
                && auth_handle.validate_active_binding(&auth_shared, account_epoch, &auth_nonce)
        };
        shared.restore_online_history_scene(
            OnlineRestoreInput {
                expected_instance: &expected_instance,
                archive_path: &archive_path,
                raw_bytes: &blob.raw_bytes,
                ident: blob.ident.as_deref(),
                actual_blob_id: &blob.blob_id,
                actual_snapshot_fingerprint: &blob.snapshot_fingerprint,
                expected_blob_id: &expected_blob_id,
                expected_snapshot_fingerprint: &expected_snapshot_fingerprint,
                mode,
                target_doc_id: target_doc_id.as_deref(),
                expected_live_hash: expected_live_hash.as_deref(),
                allow_without_checkpoint: allow_without_checkpoint.unwrap_or(false),
                copy_title_suffix: &copy_title_suffix,
                version_label: &version_label,
            },
            authorize,
        )
    })
    .await
    .unwrap_or(SyncOnlineHistoryRestoreResult::Fail {
        reason: SyncOnlineRestoreFail::Browse {
            reason: SyncOnlineBrowseFail::Superseded,
        },
    });
    Ok(out)
}
