use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model::{Diff, RestoreResult};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncHistoryInventoryFreshness {
    Complete,
    Cached,
    #[default]
    Unknown,
    None,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncHistoryInventory {
    pub freshness: SyncHistoryInventoryFreshness,
    #[ts(type = "number | null")]
    pub bytes: Option<u64>,
    pub confirmed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncHistoryPublication {
    pub enabled: bool,
    pub pending_uploads: u32,
    pub reopen_pending: bool,
    pub reserve: Option<SyncHistoryReserve>,
    pub first_blocked: bool,
    pub exclusion: Option<SyncHistoryExclusion>,
    pub parked_oid: Option<String>,
    pub gap: bool,
    pub unprovable_signing_key: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncHistoryReserve {
    pub resource: SyncHistoryReserveResource,
    #[ts(type = "number | null")]
    pub until: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncHistoryReserveResource {
    Bytes,
    Objects,
    Writes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncHistoryExclusion {
    pub reasons: Vec<SyncHistoryExclusionReason>,
    #[ts(type = "number")]
    pub file_max: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncHistoryExclusionReason {
    TooLarge,
    Excluded,
    Unsupported,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncHistoryWait {
    NeedsUpdate,
    Damaged,
    Capacity,
    Reading,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOnlineBrowseFail {
    StaleBinding,
    SignedOut,
    Offline,
    StoppedUnauthorized,
    StoppedClientTooOld,
    StoppedHeld,
    RateLimited,
    CursorExpired,
    ChainBroken,
    ChainTooLong,
    NeedsUpdate,
    StaleInventory,
    BlobMissing,
    TooLarge,
    BinaryOrInvalidUtf8,
    Superseded,
    TimedOut,
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOnlineHistoryEntryStatus {
    Ready,
    Offline,
    RateLimited,
    Deferred,
    Unreadable,
    NeedsUpdate,
    Oversize,
    StaleInventory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncOnlineHistoryEntry {
    pub device: String,
    pub device_tag: String,
    pub is_this_device: bool,
    #[ts(type = "number")]
    pub counter: u64,
    pub status: SyncOnlineHistoryEntryStatus,
    #[ts(type = "number | null")]
    pub time: Option<u64>,
    pub reason: Option<String>,
    pub title: Option<String>,
    pub full: Option<bool>,
    #[ts(type = "number")]
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncOnlineHistoryDevice {
    pub device: String,
    pub device_tag: String,
    pub is_this_device: bool,
    #[ts(type = "number")]
    pub count: u64,
    #[ts(type = "number | null")]
    pub latest_time: Option<u64>,
    pub damaged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncOnlineHistoryList {
    pub binding_nonce: String,
    pub own_device: String,
    pub freshness: SyncHistoryInventoryFreshness,
    pub offline: bool,
    pub inventory_overflow: bool,
    #[ts(type = "number")]
    pub total_count: u64,
    pub has_more: bool,
    pub next_cursor: Option<String>,
    pub unopened_devices: u32,
    pub deferred_count: u32,
    pub devices: Vec<SyncOnlineHistoryDevice>,
    pub items: Vec<SyncOnlineHistoryEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOnlineHistoryListResult {
    Ok(SyncOnlineHistoryList),
    Fail { reason: SyncOnlineBrowseFail },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOnlineFileState {
    Live,
    Trashed,
    Deleted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOnlineFileKind {
    Scene,
    Codex,
    Research,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncOnlineHistoryFile {
    pub archive_path: String,
    pub title: String,
    pub kind: SyncOnlineFileKind,
    pub state: SyncOnlineFileState,
    pub live_doc_id: Option<String>,
    #[ts(type = "number")]
    pub size: u64,
    pub blob_available: bool,
    pub too_large_for_preview: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncOnlineHistoryOmitted {
    pub path: String,
    pub reason: SyncHistoryExclusionReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncOnlineHistorySnapshot {
    pub binding_nonce: String,
    pub device: String,
    pub device_tag: String,
    pub is_this_device: bool,
    #[ts(type = "number")]
    pub counter: u64,
    #[ts(type = "number")]
    pub time: u64,
    pub reason: String,
    pub title: Option<String>,
    pub snapshot_fingerprint: String,
    pub files: Vec<SyncOnlineHistoryFile>,
    pub files_truncated: bool,
    pub omitted: Vec<SyncOnlineHistoryOmitted>,
    pub omitted_truncated: bool,
    #[ts(type = "number")]
    pub file_max: u64,
    pub unknown_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOnlineHistorySnapshotResult {
    Ok(Box<SyncOnlineHistorySnapshot>),
    Fail { reason: SyncOnlineBrowseFail },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncOnlineHistoryCompare {
    pub archive_path: String,
    pub archived_title: Option<String>,
    pub blob_id: String,
    pub snapshot_fingerprint: String,
    pub live_doc_id: Option<String>,
    pub live_title: Option<String>,
    pub live_state: SyncOnlineFileState,
    pub expected_live_hash: Option<String>,
    pub local_history_on: bool,
    pub sync_paused: bool,
    pub missing_rough_refs: u32,
    pub is_body_only_metadata_note: bool,
    pub diff: Option<Diff>,
    pub diff_skipped_too_large: bool,
    pub archived_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOnlineHistoryCompareResult {
    Ok(Box<SyncOnlineHistoryCompare>),
    Fail { reason: SyncOnlineBrowseFail },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOnlineRestoreMode {
    ReplaceScene,
    SaveAsNewScene,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOnlineRestoreFail {
    Browse { reason: SyncOnlineBrowseFail },
    ChangedSinceCompare,
    UnprotectedTarget,
    TargetTrashedOrMissing,
    SyncPaused,
    CheckpointRequired,
    InvalidScene,
    Io,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOnlineHistoryRestoreResult {
    Ok {
        restore: Box<RestoreResult>,
        restored_doc_id: String,
        created_new: bool,
        post_commit_warning: bool,
        order_warning: bool,
        durability_warning: bool,
    },
    Fail {
        reason: SyncOnlineRestoreFail,
    },
}
