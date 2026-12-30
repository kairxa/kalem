// adr:e4-2b-2-lanes-snapshot
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::IpcError;

mod online_history;
pub use online_history::*;

pub const BULK_TITLES_MAX: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncSnapshot {
    pub run: SyncRun,
    pub worker_session: u32,
    pub stop: Option<SyncStop>,
    pub notice_code: Option<SyncNoticeCode>,
    pub account: Option<SyncAccountState>,
    pub book: Option<SyncVaultStatus>,
    pub ask: Option<SyncAsk>,
    pub answer_done: Option<SyncAnswerDone>,
    pub enable: SyncEnable,
    #[ts(type = "number")]
    pub enable_done: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub enable_request: Option<String>,
    pub fetch: SyncFetch,
    #[ts(type = "number")]
    pub fetch_done: u64,
    pub limits_now: Option<SyncLimitsNow>,
    pub offline: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub backoff_until: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub retry_throttled: Option<u32>,
    pub bound: bool,
    #[ts(type = "number | null")]
    pub deleted_on: Option<u64>,
    pub keychain_ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notices_rev: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub live_off: Option<bool>,
}

impl SyncSnapshot {
    pub fn not_started() -> Self {
        Self {
            run: SyncRun::Off {
                reason: SyncOffReason::NotStarted,
            },
            worker_session: 0,
            stop: None,
            notice_code: None,
            account: None,
            book: None,
            ask: None,
            answer_done: None,
            enable: SyncEnable::Idle,
            enable_done: 0,
            enable_request: None,
            fetch: SyncFetch::Idle,
            fetch_done: 0,
            limits_now: None,
            offline: false,
            backoff_until: None,
            retry_throttled: None,
            bound: false,
            deleted_on: None,
            keychain_ok: true,
            notices_rev: None,
            live_off: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncLimitsNow {
    #[ts(type = "number | null")]
    pub day_paused_until: Option<u64>,
    pub quota: bool,
    pub near_cap: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncRun {
    Off { reason: SyncOffReason },
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOffReason {
    NotStarted,
    OtherWindow,
    KeysUnavailable,
    NoLockSupport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncStop {
    Unauthorized,
    ClientTooOld,
    ReadOnly,
    Held,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncNoticeCode {
    BreachWarning,
    HeavyUse,
    Held,
    RenewalRefund,
    Other { code: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncAccountState {
    pub view: Option<SyncAccountView>,
    pub kit_pending: bool,
    pub keys_store: SyncKeysStore,
    pub kit_saved_day: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncKeysStore {
    Keychain,
    Prompt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncAccount {
    pub present: bool,
    pub view: Option<SyncAccountView>,
    pub kit_pending: bool,
    pub keys_store: SyncKeysStore,
    pub unavailable: Option<SyncUnavailable>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncUnavailable {
    Offline,
    Stopped,
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncAccountView {
    pub login_kind: SyncLoginKind,
    pub state: SyncAccountStatus,
    #[ts(type = "number")]
    pub trial_until: u64,
    #[ts(type = "number | null")]
    pub paid_until: Option<u64>,
    #[ts(type = "number | null")]
    pub code_until: Option<u64>,
    #[ts(type = "number")]
    pub delete_on: u64,
    pub notice: Option<SyncAccountNotice>,
    pub paused: Vec<SyncAccountPause>,
    pub limits: SyncAccountLimits,
    pub usage: SyncAccountUsage,
    pub checkout: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncLoginKind {
    Username,
    Number,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncAccountStatus {
    Trial,
    Active,
    ReadOnly,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncAccountNotice {
    pub code: SyncNoticeCode,
    pub day: String,
    pub act_by: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncAccountPause {
    pub scope: SyncPauseScope,
    #[ts(type = "number")]
    pub until: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncPauseScope {
    Writes,
    Reads,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncAccountLimits {
    #[ts(type = "number")]
    pub storage: u64,
    #[ts(type = "number")]
    pub objects: u64,
    #[ts(type = "number")]
    pub devices: u64,
    #[ts(type = "number")]
    pub vaults: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncAccountUsage {
    #[ts(type = "number")]
    pub bytes: u64,
    #[ts(type = "number")]
    pub objects: u64,
    #[ts(type = "number")]
    pub devices: u64,
    #[ts(type = "number")]
    pub vaults: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncDevices {
    Listed { devices: Vec<SyncDevice> },
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncDevice {
    pub id: String,
    pub platform: SyncPlatform,
    pub label: Option<String>,
    pub added_day: String,
    pub seen_day: String,
    pub this: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncPlatform {
    Windows,
    MacOs,
    Linux,
    Android,
    Ios,
    Web,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncDeviceLabel {
    Ok,
    Gone,
    TooLong,
    KeysUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncDeviceRemove {
    Removed,
    KitPending,
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncRedeem {
    Redeemed { account: Box<SyncAccountView> },
    CodeUnknown,
    CodeUsed,
    NotApplicable,
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncBilling {
    Listed { rows: Vec<SyncBillingRow> },
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncBillingRow {
    pub status: String,
    #[ts(type = "number")]
    pub until: u64,
    #[ts(type = "number | null")]
    pub ended_at: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncSignout {
    SignedOut { revoked: bool, keys_removed: bool },
    KitPending,
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SyncLogin {
    pub kind: SyncLoginKind,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncChallengeStart {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncChallengePoll {
    Passed,
    Pending,
    Gone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncSignup {
    SignedUp { account: Box<SyncAccountView> },
    LoginTaken,
    LoginInvalid,
    Closing,
    NoChallenge,
    KdfRefused,
    TooWeak,
    KitPending,
    KeysNotSaved,
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncSignin {
    SignedIn { account: SyncAccountView },
    BadCredentials,
    DeviceLimit { devices: Vec<SyncLimitDevice> },
    KdfRefused,
    Invalid,
    KitPending,
    KeysNotSaved,
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncLimitDevice {
    pub id: String,
    pub platform: SyncPlatform,
    pub added_day: String,
    pub seen_day: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncRecoverBegin {
    Begun,
    BadCredentials,
    KeyInvalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncRecoverFinish {
    Finished { account: Box<SyncAccountView> },
    Ticket,
    NoRecovery,
    TooWeak,
    Unknown,
    KitPending,
    KeysNotSaved,
    KeysUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncPassword {
    Changed,
    BadCredentials,
    KdfRefused,
    TooWeak,
    KeysUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncRotate {
    Rotated,
    BadCredentials,
    KdfRefused,
    Unknown,
    KitPending,
    KeysUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncAccountDelete {
    Deleted,
    BadCredentials,
    KdfRefused,
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncKit {
    pub login: String,
    pub key: String,
    pub unconfirmed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncKeysChoice {
    Retry,
    Discard,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncKeysRetry {
    Retried { account: Box<SyncAccountView> },
    Discarded { orphaned: bool },
    Invalid,
    KitPending,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncPassphrase {
    pub words: [String; 5],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncRootTool {
    Dropbox,
    Syncthing,
    Onedrive,
    GoogleDrive,
    Icloud,
    Nextcloud,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SyncRootCheck {
    pub tool: SyncRootTool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncStrength {
    pub score: u8,
    pub strong: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncBooks {
    Listed { books: Vec<SyncBook>, partial: bool },
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncBook {
    pub handle: SyncBookHandle,
    pub title: Option<String>,
    pub project_id: Option<String>,
    pub unreadable: Option<SyncBookUnreadable>,
    pub here: Option<String>,
    pub on: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncBookUnreadable {
    UpdateKalem,
    Damaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncBookRemove {
    Removed {
        #[ts(type = "number")]
        purge_on: u64,
    },
    Gone,
    BadCredentials,
    KdfRefused,
    Unknown,
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncNotices {
    pub rev: String,
    pub notices: Vec<SyncNotice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncNotice {
    pub id: String,
    pub kind: SyncNoticeKind,
    pub severity: SyncNoticeSeverity,
    pub published_on: String,
    pub effective_on: String,
    pub title_en: String,
    pub title_id: String,
    pub body_en: String,
    pub body_id: String,
    pub has_link: bool,
    pub dismissed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncNoticeKind {
    Limits,
    Price,
    Terms,
    Collection,
    Feature,
    Shutdown,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncNoticeSeverity {
    Info,
    Change,
    Urgent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncSizes {
    #[ts(type = "number | null")]
    pub book: Option<u64>,
    #[ts(type = "number | null")]
    pub history: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncMostSyncedRow {
    pub book: String,
    pub file: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, TS)]
#[ts(export)]
pub struct SyncMostSynced {
    pub today: Vec<SyncMostSyncedRow>,
    pub week: Vec<SyncMostSyncedRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncReportContext {
    pub version: String,
    pub platform: SyncPlatform,
    pub run: SyncRun,
    pub stop: Option<SyncStop>,
    pub notice_code: Option<SyncNoticeCode>,
    pub stage: Option<SyncStage>,
    pub pause: Option<SyncPause>,
    pub keys: Option<SyncKeys>,
    pub signed_in: bool,
    pub books: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub live_off: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncOpen {
    Opened,
    NoCustomer,
    Hidden,
    Refused,
    Unknown,
    KeysUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncVaultStatus {
    pub stage: SyncStage,
    pub pause: Option<SyncPause>,
    pub state_not_saved: bool,
    pub state_error: Option<SyncStateError>,
    pub paused_410: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub flush_refused: Option<bool>,
    pub history_wait: Option<SyncHistoryWait>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub history_restart: Option<bool>,
    pub provisional: bool,
    pub write_stop: Option<SyncWriteStop>,
    pub hidden_rows: u32,
    pub round_notices: Vec<SyncRoundNotice>,
    pub key_notices: Vec<SyncKeyNotice>,
    pub counts: Vec<SyncHomeCount>,
    #[ts(type = "number | null")]
    pub last_settled: Option<u64>,
    #[ts(type = "number")]
    pub book_bytes: u64,
    pub book_instance: Option<String>,
    pub binding_nonce: Option<String>,
    pub hosted_usage: Option<SyncHostedVaultUsage>,
    pub history_inventory: SyncHistoryInventory,
    pub history_publication: SyncHistoryPublication,
    #[ts(type = "number | null")]
    pub thinning_until: Option<u64>,
    pub keys: SyncKeys,
    pub keys_wait: Option<SyncKeysWait>,
    pub local_pending: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub observed_save: Option<super::model::SyncSaveStamp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncHostedVaultUsage {
    #[ts(type = "number")]
    pub bytes: u64,
    #[ts(type = "number")]
    pub objects: u64,
    #[ts(type = "number")]
    pub observed_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncWriteStop {
    ClockExhausted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncStateError {
    DiskFull,
    Denied,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncKeysWait {
    SignedOut,
    OtherAccount,
    Store,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncStage {
    Fetch,
    Local,
    Execute,
    Idle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncPause {
    BulkDelete {
        #[ts(type = "number")]
        n: u64,
    },
    FirstSync {
        #[ts(type = "number")]
        n: u64,
    },
    DifferentBook,
    NoResend {
        status: u16,
        app: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncHome {
    LogOnly,
    Row,
    Toast,
    Sheet,
    Pill,
    RowAndPill,
    PillAndScreen,
    FirstSyncLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncHomeCount {
    pub home: SyncHome,
    #[ts(type = "number")]
    pub n: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncRoundNotice {
    pub kind: SyncRoundKind,
    pub home: SyncHome,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncRoundKind {
    StaleVersion,
    OldCopy,
    Fetch412,
    KeyMissedFetch,
    FileStaleRescan,
    LostWriteResend,
    PushFailedRetry,
    ApplyFailedRetry,
    SealFailed,
    FailedApply,
    EdgePaused,
    WritesParked413,
    ReadsParkedUpdate,
    RelistPause,
    HistoryEvidenceCapacity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncKeyNotice {
    pub kind: SyncKeyKind,
    pub home: SyncHome,
    pub name: Option<String>,
    pub node_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncKeyKind {
    FirstSyncProtection,
    HeldRewrite,
    HeldRewriteOwn,
    BrokenLocal,
    Unparseable,
    RepairedFromVault,
    UnsafeName,
    CaseTwins,
    FolderMerge,
    RenamedToFree,
    CaseFolder,
    HeldNormaliser,
    LockedPath,
    UnreadableFile,
    FrozenBehindHeld,
    OccupiedTarget,
    ClaimWaitsHeld,
    MergeWaitsHeld,
    RenameWaitsHeld,
    Unplaced,
    Deferred,
    Shadowed,
    Unopenable,
    BlobParked,
    ParkedSendsNothing,
    DifferentBook,
    RemoteLostObject,
    KeptFileWaitsBytes,
    StashToKept,
    EditBeatDelete,
    KeptOverDelete,
    KeptOursCopy,
    KeptSynced,
    KeptOldId,
    ClaimWaitsLayout,
    RenameWaitsKey,
    MergeWaitsBytes,
    MergeWaitsParked,
    DeleteWaitsBehind,
    ContradictedWaitsFetch,
    StashHome,
    PlacedAfterGrace,
    IdentJoined,
    UploadedAgain,
    FirstSyncInfo,
    OldCopy,
    FailedApply,
    NeedsUpdate,
    HistoryWait,
    OlderCopy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncKeys {
    Ok,
    Waiting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncHistoryCover {
    Verified,
    HistoryOff,
    Oversize { n: u32 },
    Unverified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncAnswerResult {
    Accepted,
    RefusedStale,
    RefusedOther,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncAnswerDone {
    pub question: u32,
    pub submission: u32,
    pub result: SyncAnswerResult,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncAsk {
    FirstSync {
        id: SyncAskId,
        question: u32,
        #[ts(type = "number")]
        n: u64,
        covered: bool,
        uncovered: u32,
        cover: SyncHistoryCover,
    },
    BulkDelete {
        id: SyncAskId,
        question: u32,
        #[ts(type = "number")]
        n: u64,
        titles: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        counts: Option<SyncBulkCounts>,
    },
    RemoteMissing {
        id: SyncAskId,
        question: u32,
        name: Option<String>,
    },
    OlderCopy {
        id: SyncAskId,
        question: u32,
        name: Option<String>,
        present: bool,
    },
    JoinExisting {
        id: SyncAskId,
        question: u32,
        title: String,
        project_id: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncBulkCounts {
    pub scenes: u32,
    pub folders: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncAskId {
    FirstSync,
    BulkDelete,
    RemoteMissing {
        key: String,
    },
    OlderCopy {
        key: String,
    },
    JoinExisting {
        handle: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        question: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        worker_session: Option<u32>,
    },
}

#[cfg(any(test, feature = "test-hooks"))]
impl SyncAskId {
    pub fn join_for_test() -> Self {
        Self::JoinExisting {
            handle: "fixture-discovery".into(),
            question: None,
            worker_session: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SyncChoice {
    Reupload,
    UploadOlder,
    Dismiss,
    KeepThem,
    DeleteThem,
    KeepBoth,
    UseSynced,
    UseThis,
    Join,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncEnable {
    Idle,
    Working,
    NeedsUpload,
    Reopen,
    Elsewhere,
    Failed { error: IpcError },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncFetch {
    Idle,
    Fetching { root: String },
    Ready { root: String },
    Elsewhere { root: String },
    Failed { root: String, error: IpcError },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SyncHint {
    Online,
    SceneSwitch { node_id: String },
    Hidden,
    Close,
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(transparent)]
#[ts(export)]
pub struct SyncBookHandle(pub String);

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::error::ErrorKind;

    #[test]
    fn the_not_started_snapshot_is_sync_off_and_empty() {
        assert_eq!(
            serde_json::to_value(SyncSnapshot::not_started()).unwrap(),
            json!({
                "run": {"kind": "off", "reason": "not_started"},
                "worker_session": 0,
                "stop": null,
                "notice_code": null,
                "account": null,
                "book": null,
                "ask": null,
                "answer_done": null,
                "enable": {"kind": "idle"},
                "enable_done": 0,
                "fetch": {"kind": "idle"},
                "fetch_done": 0,
                "limits_now": null,
                "offline": false,
                "bound": false,
                "deleted_on": null,
                "keychain_ok": true,
            })
        );
    }

    #[test]
    fn a_full_snapshot_has_the_documented_shape() {
        let snapshot = SyncSnapshot {
            run: SyncRun::Running,
            worker_session: 7,
            stop: Some(SyncStop::ClientTooOld),
            notice_code: Some(SyncNoticeCode::Other {
                code: "later_code".into(),
            }),
            account: Some(SyncAccountState {
                view: Some(SyncAccountView {
                    login_kind: SyncLoginKind::Username,
                    state: SyncAccountStatus::Trial,
                    trial_until: 1_793_500_000_000,
                    paid_until: None,
                    code_until: None,
                    delete_on: 1_794_709_600_000,
                    notice: Some(SyncAccountNotice {
                        code: SyncNoticeCode::BreachWarning,
                        day: "2027-01-04".into(),
                        act_by: Some("2027-01-11".into()),
                    }),
                    paused: vec![SyncAccountPause {
                        scope: SyncPauseScope::Writes,
                        until: 1_793_600_000_000,
                    }],
                    limits: SyncAccountLimits {
                        storage: 100_000_000,
                        objects: 20_000,
                        devices: 3,
                        vaults: 100,
                    },
                    usage: SyncAccountUsage {
                        bytes: 10_000,
                        objects: 2,
                        devices: 1,
                        vaults: 2,
                    },
                    checkout: true,
                }),
                kit_pending: true,
                keys_store: SyncKeysStore::Keychain,
                kit_saved_day: Some("2027-01-04".into()),
            }),
            book: Some(SyncVaultStatus {
                stage: SyncStage::Execute,
                pause: Some(SyncPause::NoResend {
                    status: 422,
                    app: "0.1.0".into(),
                }),
                state_not_saved: true,
                state_error: Some(SyncStateError::Denied),
                paused_410: true,
                flush_refused: None,
                history_wait: None,
                history_restart: None,
                provisional: false,
                write_stop: None,
                hidden_rows: 0,
                round_notices: vec![SyncRoundNotice {
                    kind: SyncRoundKind::Fetch412,
                    home: SyncHome::LogOnly,
                    text: "fetched as missing".into(),
                }],
                key_notices: vec![SyncKeyNotice {
                    kind: SyncKeyKind::KeptOursCopy,
                    home: SyncHome::LogOnly,
                    name: Some("Rooftop".into()),
                    node_id: Some("k7f3q2xd".into()),
                }],
                counts: vec![SyncHomeCount {
                    home: SyncHome::RowAndPill,
                    n: 2,
                }],
                last_settled: Some(1_700_000_000_000),
                local_pending: false,
                observed_save: None,
                book_bytes: 5_000_000_000,
                book_instance: None,
                binding_nonce: None,
                hosted_usage: None,
                history_inventory: Default::default(),
                history_publication: Default::default(),
                thinning_until: None,
                keys: SyncKeys::Waiting,
                keys_wait: Some(SyncKeysWait::OtherAccount),
            }),
            ask: Some(SyncAsk::FirstSync {
                id: SyncAskId::FirstSync,
                question: 1,
                n: 3,
                covered: false,
                uncovered: 1,
                cover: SyncHistoryCover::Oversize { n: 1 },
            }),
            answer_done: None,
            enable: SyncEnable::Failed {
                error: IpcError {
                    kind: ErrorKind::Io,
                    message: "not saved".into(),
                },
            },
            enable_done: 2,
            enable_request: None,
            fetch: SyncFetch::Failed {
                root: "/books/new".into(),
                error: IpcError {
                    kind: ErrorKind::AlreadyExists,
                    message: "not empty".into(),
                },
            },
            fetch_done: 3,
            limits_now: Some(SyncLimitsNow {
                day_paused_until: Some(1_800_000_000_000),
                quota: true,
                near_cap: true,
            }),
            offline: true,
            backoff_until: Some(1_794_700_060_000),
            retry_throttled: Some(2),
            bound: true,
            deleted_on: Some(1_794_709_600_000),
            keychain_ok: false,
            notices_rev: Some("2027-01-05.1".into()),
            live_off: Some(true),
        };
        assert_eq!(
            serde_json::to_value(snapshot).unwrap(),
            json!({
                "run": {"kind": "running"},
                "stop": "client_too_old",
                "notice_code": {"kind": "other", "code": "later_code"},
                "account": {
                    "view": {
                        "login_kind": "username",
                        "state": "trial",
                        "trial_until": 1_793_500_000_000u64,
                        "paid_until": null,
                        "code_until": null,
                        "delete_on": 1_794_709_600_000u64,
                        "notice": {
                            "code": {"kind": "breach_warning"},
                            "day": "2027-01-04",
                            "act_by": "2027-01-11",
                        },
                        "paused": [{"scope": "writes", "until": 1_793_600_000_000u64}],
                        "limits": {"storage": 100_000_000u64, "objects": 20_000u64, "devices": 3u64, "vaults": 100u64},
                        "usage": {"bytes": 10_000u64, "objects": 2u64, "devices": 1u64, "vaults": 2u64},
                        "checkout": true,
                    },
                    "kit_pending": true,
                    "keys_store": "keychain",
                    "kit_saved_day": "2027-01-04",
                },
                "book": {
                    "stage": "execute",
                    "pause": {"kind": "no_resend", "status": 422, "app": "0.1.0"},
                    "state_not_saved": true,
                    "state_error": "denied",
                    "paused_410": true,
                    "history_wait": null,
                    "provisional": false,
                    "write_stop": null,
                    "hidden_rows": 0,
                    "round_notices": [
                        {"kind": "fetch412", "home": "log_only", "text": "fetched as missing"}
                    ],
                    "key_notices": [
                        {"kind": "kept_ours_copy", "home": "log_only", "name": "Rooftop", "node_id": "k7f3q2xd"}
                    ],
                    "counts": [{"home": "row_and_pill", "n": 2}],
                    "last_settled": 1_700_000_000_000u64,
                    "local_pending": false,
                    "book_bytes": 5_000_000_000u64,
                    "book_instance": null,
                    "binding_nonce": null,
                    "hosted_usage": null,
                    "history_inventory": {"freshness": "unknown", "bytes": null, "confirmed": false},
                    "history_publication": {
                        "enabled": false, "pending_uploads": 0, "reopen_pending": false,
                        "reserve": null, "first_blocked": false, "exclusion": null,
                        "parked_oid": null, "gap": false, "unprovable_signing_key": false
                    },
                    "thinning_until": null,
                    "keys": "waiting",
                    "keys_wait": "other_account",
                },
                "ask": {"kind": "first_sync", "id": {"kind": "first_sync"}, "question": 1, "n": 3, "covered": false, "uncovered": 1, "cover": {"kind": "oversize", "n": 1}},
                "answer_done": null,
                "enable": {"kind": "failed", "error": {"kind": "io", "message": "not saved"}},
                "enable_done": 2,
                "worker_session": 7,
                "fetch": {
                    "kind": "failed",
                    "root": "/books/new",
                    "error": {"kind": "already_exists", "message": "not empty"},
                },
                "fetch_done": 3,
                "limits_now": {"day_paused_until": 1_800_000_000_000u64, "quota": true, "near_cap": true},
                "offline": true,
                "backoff_until": 1_794_700_060_000u64,
                "retry_throttled": 2,
                "bound": true,
                "deleted_on": 1_794_709_600_000u64,
                "keychain_ok": false,
                "notices_rev": "2027-01-05.1",
                "live_off": true,
            })
        );
    }

    #[test]
    fn every_ask_carries_an_id_the_answer_reads_back() {
        let asks = [
            SyncAsk::FirstSync {
                id: SyncAskId::FirstSync,
                question: 1,
                n: 1,
                covered: true,
                uncovered: 0,
                cover: SyncHistoryCover::Verified,
            },
            SyncAsk::BulkDelete {
                id: SyncAskId::BulkDelete,
                question: 1,
                n: 12,
                titles: vec!["One".into()],
                counts: None,
            },
            SyncAsk::RemoteMissing {
                id: SyncAskId::RemoteMissing {
                    key: "f/aaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                },
                question: 1,
                name: None,
            },
            SyncAsk::OlderCopy {
                id: SyncAskId::OlderCopy {
                    key: "f/aaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                },
                question: 1,
                name: None,
                present: true,
            },
            SyncAsk::JoinExisting {
                id: SyncAskId::join_for_test(),
                project_id: "fixture-project".into(),
                question: 1,
                title: "The Book".into(),
            },
        ];
        for ask in asks {
            let value = serde_json::to_value(&ask).unwrap();
            let id: SyncAskId = serde_json::from_value(value["id"].clone()).unwrap();
            let expected = match ask {
                SyncAsk::FirstSync { id, .. }
                | SyncAsk::BulkDelete { id, .. }
                | SyncAsk::RemoteMissing { id, .. }
                | SyncAsk::OlderCopy { id, .. }
                | SyncAsk::JoinExisting { id, .. } => id,
            };
            assert_eq!(id, expected);
            assert_eq!(value["kind"], serde_json::to_value(&id).unwrap()["kind"]);
        }
    }

    #[test]
    fn the_ticket_and_the_challenge_never_leave_rust() {
        fn fields_of(source: &str) -> Vec<String> {
            let mut fields = Vec::new();
            for line in source.lines() {
                let line = line.trim();
                let Some(rest) = line.strip_prefix("pub ") else {
                    continue;
                };
                let Some(name) = rest.split([':', ' ', '(', '{', ',']).next() else {
                    continue;
                };
                if !name.is_empty() && name != "struct" && name != "enum" {
                    fields.push(name.to_owned());
                }
            }
            fields
        }
        let banned = [
            "ticket",
            "challenge_id",
            "challengeId",
            "token",
            "auth_key",
            "authKey",
            "wrap",
            "wrap_pw",
            "wrapPw",
            "wrap_rec",
            "wrapRec",
            "account_key",
            "accountKey",
            "rpid",
            "url",
            "link",
        ];
        let mut sources = vec![
            include_str!("sync_model.rs").to_owned(),
            include_str!("sync_model/online_history.rs").to_owned(),
        ];
        let dir = crate::workspace_root().join("src/lib/ipc/types");
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("failed to read IPC types dir {}: {e}", dir.display()));
        let mut ts_files = 0usize;
        for entry in entries {
            let entry = entry.expect("IPC types dir entry");
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with("Sync") || !name.ends_with(".ts") {
                continue;
            }
            ts_files += 1;
            sources.push(
                std::fs::read_to_string(entry.path())
                    .unwrap_or_else(|e| panic!("failed to read {}: {e}", entry.path().display())),
            );
        }
        assert!(
            ts_files > 0,
            "expected at least one Sync*.ts file in {}",
            dir.display()
        );
        for (n, source) in sources.iter().enumerate() {
            for field in fields_of(source) {
                assert!(
                    !banned.contains(&field.as_str()),
                    "a secret crosses the IPC: {field}"
                );
            }
            for banned in &banned {
                for line in source.lines() {
                    let line = line.trim();
                    if line.starts_with("//") || line.starts_with('*') || line.starts_with("/*") {
                        continue;
                    }
                    if line.contains("has_link") {
                        if n == 0 && line.starts_with("pub ") {
                            assert!(
                                line.contains("has_link: bool"),
                                "a secret crosses the IPC: has_link is not a bool"
                            );
                        }
                        continue;
                    }
                    if line.contains(&format!("{banned}:"))
                        || line.contains(&format!("{banned} ?:"))
                    {
                        panic!("a secret crosses the IPC: {banned}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_challenge_start_answers_an_empty_object() {
        assert_eq!(
            serde_json::to_value(SyncChallengeStart {}).unwrap(),
            json!({})
        );
        let login: SyncLogin = serde_json::from_value(json!({
            "kind": "username",
            "value": "layang-layang",
        }))
        .unwrap();
        assert_eq!(login.kind, SyncLoginKind::Username);
        assert_eq!(login.value, "layang-layang");
        let choice: SyncKeysChoice = serde_json::from_value(json!("retry")).unwrap();
        assert_eq!(choice, SyncKeysChoice::Retry);
    }

    #[test]
    fn the_account_snapshots_serialize() {
        let built = fixtures_value();
        let path = crate::workspace_root().join("src/dev/sync-fixtures.json");
        if std::env::var("KALEM_SYNC_FIXTURES_WRITE").is_ok_and(|value| value == "1") {
            let text = serde_json::to_string_pretty(&built).unwrap() + "\n";
            std::fs::write(&path, text).unwrap();
            return;
        }
        let committed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for key in ["snapshots", "replies"] {
            if built[key] != committed[key] {
                if key == "snapshots" {
                    panic!("sync fixtures differ in snapshots; regenerate by hand");
                }
                let ours = built[key].as_object().unwrap();
                let theirs = committed[key].as_object().unwrap();
                for name in ours.keys().chain(theirs.keys()) {
                    if ours.get(name) != theirs.get(name) {
                        panic!("sync fixtures differ in replies.{name}; regenerate by hand");
                    }
                }
            }
        }
        assert_eq!(built, committed, "sync fixtures match; regenerate by hand");
    }

    fn fid(letter: char) -> String {
        format!("{letter}{}", "a".repeat(25))
    }

    fn fixture_view() -> SyncAccountView {
        SyncAccountView {
            login_kind: SyncLoginKind::Username,
            state: SyncAccountStatus::Trial,
            trial_until: 1_793_500_000_000,
            paid_until: None,
            code_until: None,
            delete_on: 1_794_709_600_000,
            notice: None,
            paused: vec![],
            limits: SyncAccountLimits {
                storage: 100_000_000,
                objects: 20_000,
                devices: 3,
                vaults: 100,
            },
            usage: SyncAccountUsage {
                bytes: 0,
                objects: 0,
                devices: 1,
                vaults: 0,
            },
            checkout: true,
        }
    }

    fn fixture_devices() -> Vec<SyncDevice> {
        vec![
            SyncDevice {
                id: fid('d'),
                platform: SyncPlatform::Linux,
                label: Some("Harbour desk".into()),
                added_day: "2027-01-04".into(),
                seen_day: "2027-01-05".into(),
                this: true,
            },
            SyncDevice {
                id: fid('e'),
                platform: SyncPlatform::Windows,
                label: None,
                added_day: "2027-01-04".into(),
                seen_day: "2027-01-05".into(),
                this: false,
            },
        ]
    }

    fn fixture_books() -> Vec<SyncBook> {
        vec![
            SyncBook {
                handle: SyncBookHandle("b0000000000000001".into()),
                title: Some("The Lantern Ferry".into()),
                project_id: Some("lantern-ferry".into()),
                unreadable: None,
                here: Some("/books/lantern-ferry".into()),
                on: true,
            },
            SyncBook {
                handle: SyncBookHandle("b0000000000000002".into()),
                title: Some("Harbour Nights".into()),
                project_id: Some("harbour-nights".into()),
                unreadable: None,
                here: None,
                on: false,
            },
        ]
    }

    fn fixture_notices() -> Vec<SyncNotice> {
        vec![
            SyncNotice {
                id: "n-price".into(),
                kind: SyncNoticeKind::Price,
                severity: SyncNoticeSeverity::Change,
                published_on: "2027-01-04".into(),
                effective_on: "2027-02-01".into(),
                title_en: "Prices change".into(),
                title_id: "Harga berubah".into(),
                body_en: "New prices soon.".into(),
                body_id: "Harga baru segera.".into(),
                has_link: true,
                dismissed: false,
            },
            SyncNotice {
                id: "n-shutdown".into(),
                kind: SyncNoticeKind::Shutdown,
                severity: SyncNoticeSeverity::Urgent,
                published_on: "2027-01-04".into(),
                effective_on: "2027-01-04".into(),
                title_en: "Downtime".into(),
                title_id: "Gangguan".into(),
                body_en: "An hour tonight.".into(),
                body_id: "Sejam malam ini.".into(),
                has_link: false,
                dismissed: true,
            },
        ]
    }

    fn fixtures_value() -> serde_json::Value {
        fn value(v: &impl serde::Serialize) -> serde_json::Value {
            serde_json::to_value(v).unwrap()
        }
        let view = fixture_view();
        let mut signin_view = view.clone();
        signin_view.checkout = false;
        let signed_out = SyncSnapshot {
            run: SyncRun::Running,
            worker_session: 1,
            stop: None,
            notice_code: None,
            account: None,
            book: None,
            ask: None,
            answer_done: None,
            enable: SyncEnable::Idle,
            enable_done: 0,
            enable_request: None,
            fetch: SyncFetch::Idle,
            fetch_done: 0,
            limits_now: None,
            offline: false,
            backoff_until: None,
            retry_throttled: None,
            bound: false,
            deleted_on: None,
            keychain_ok: true,
            notices_rev: None,
            live_off: None,
        };
        let mut signed_in = signed_out.clone();
        signed_in.account = Some(SyncAccountState {
            view: Some(signin_view.clone()),
            kit_pending: false,
            keys_store: SyncKeysStore::Keychain,
            kit_saved_day: Some("2027-01-15".into()),
        });
        let mut replies = serde_json::Map::new();
        let mut put = |name: &str, v: serde_json::Value| {
            replies.insert(name.to_owned(), v);
        };
        for name in [
            "sync_hint",
            "sync_focus",
            "sync_retry",
            "sync_answer",
            "sync_root_check",
            "sync_enable",
            "sync_disable",
            "sync_history_consent",
            "sync_restart_history",
            "sync_fetch_book",
            "sync_kit_done",
            "sync_kit_save",
            "sync_notice_dismiss",
        ] {
            put(name, serde_json::Value::Null);
        }
        put(
            "sync_root_warning",
            value(&crate::model::RootWarning {
                open: crate::model::ProjectOpenContext {
                    instance: "sample-open".into(),
                    binding: crate::model::OpenBinding::MatchingOn,
                },
                suppressed: false,
            }),
        );
        put(
            "sync_strength",
            value(&SyncStrength {
                score: 4,
                strong: true,
            }),
        );
        put(
            "sync_account",
            value(&SyncAccount {
                present: true,
                view: Some(view.clone()),
                kit_pending: false,
                keys_store: SyncKeysStore::Keychain,
                unavailable: None,
            }),
        );
        put(
            "sync_devices",
            serde_json::json!({
                "listed": SyncDevices::Listed { devices: fixture_devices() },
                "keys_unavailable": SyncDevices::KeysUnavailable,
            }),
        );
        put(
            "sync_device_label",
            serde_json::json!({
                "ok": SyncDeviceLabel::Ok,
                "gone": SyncDeviceLabel::Gone,
                "too_long": SyncDeviceLabel::TooLong,
                "keys_unavailable": SyncDeviceLabel::KeysUnavailable,
            }),
        );
        put(
            "sync_device_remove",
            serde_json::json!({
                "removed": SyncDeviceRemove::Removed,
                "kit_pending": SyncDeviceRemove::KitPending,
                "keys_unavailable": SyncDeviceRemove::KeysUnavailable,
            }),
        );
        put(
            "sync_redeem",
            serde_json::json!({
                "redeemed": SyncRedeem::Redeemed { account: Box::new(view.clone()) },
                "code_unknown": SyncRedeem::CodeUnknown,
                "code_used": SyncRedeem::CodeUsed,
                "not_applicable": SyncRedeem::NotApplicable,
                "keys_unavailable": SyncRedeem::KeysUnavailable,
            }),
        );
        put(
            "sync_billing",
            serde_json::json!({
                "listed": SyncBilling::Listed {
                    rows: vec![
                        SyncBillingRow {
                            status: "active".into(),
                            until: 1_796_100_000_000,
                            ended_at: None,
                        },
                        SyncBillingRow {
                            status: "refunded".into(),
                            until: 1_793_500_000_000,
                            ended_at: Some(1_793_000_000_000),
                        },
                    ],
                },
                "keys_unavailable": SyncBilling::KeysUnavailable,
            }),
        );
        put(
            "sync_signout",
            serde_json::json!({
                "signed_out": SyncSignout::SignedOut { revoked: true, keys_removed: true },
                "kit_pending": SyncSignout::KitPending,
                "keys_unavailable": SyncSignout::KeysUnavailable,
            }),
        );
        put("sync_signup_start", value(&SyncChallengeStart {}));
        put(
            "sync_challenge_poll",
            serde_json::json!({
                "passed": SyncChallengePoll::Passed,
                "pending": SyncChallengePoll::Pending,
                "gone": SyncChallengePoll::Gone,
            }),
        );
        put(
            "sync_signup_finish",
            serde_json::json!({
                "signed_up": SyncSignup::SignedUp { account: Box::new(view.clone()) },
                "login_taken": SyncSignup::LoginTaken,
                "login_invalid": SyncSignup::LoginInvalid,
                "closing": SyncSignup::Closing,
                "no_challenge": SyncSignup::NoChallenge,
                "kdf_refused": SyncSignup::KdfRefused,
                "too_weak": SyncSignup::TooWeak,
                "kit_pending": SyncSignup::KitPending,
                "keys_not_saved": SyncSignup::KeysNotSaved,
                "keys_unavailable": SyncSignup::KeysUnavailable,
            }),
        );
        let signin_variants = serde_json::json!({
            "signed_in": SyncSignin::SignedIn {
                account: signin_view.clone(),
            },
            "bad_credentials": SyncSignin::BadCredentials,
            "device_limit": SyncSignin::DeviceLimit {
                devices: vec![
                    SyncLimitDevice {
                        id: fid('d'),
                        platform: SyncPlatform::Linux,
                        added_day: "2027-01-04".into(),
                        seen_day: "2027-01-05".into(),
                    },
                    SyncLimitDevice {
                        id: fid('e'),
                        platform: SyncPlatform::Windows,
                        added_day: "2027-01-04".into(),
                        seen_day: "2027-01-05".into(),
                    },
                ],
            },
            "kdf_refused": SyncSignin::KdfRefused,
            "invalid": SyncSignin::Invalid,
            "kit_pending": SyncSignin::KitPending,
            "keys_not_saved": SyncSignin::KeysNotSaved,
            "keys_unavailable": SyncSignin::KeysUnavailable,
        });
        put("sync_signin", signin_variants.clone());
        put("sync_signin_replace", signin_variants);
        put(
            "sync_recover_begin",
            serde_json::json!({
                "begun": SyncRecoverBegin::Begun,
                "bad_credentials": SyncRecoverBegin::BadCredentials,
                "key_invalid": SyncRecoverBegin::KeyInvalid,
            }),
        );
        put(
            "sync_recover_finish",
            serde_json::json!({
                "finished": SyncRecoverFinish::Finished { account: Box::new(view.clone()) },
                "ticket": SyncRecoverFinish::Ticket,
                "no_recovery": SyncRecoverFinish::NoRecovery,
                "too_weak": SyncRecoverFinish::TooWeak,
                "unknown": SyncRecoverFinish::Unknown,
                "kit_pending": SyncRecoverFinish::KitPending,
                "keys_not_saved": SyncRecoverFinish::KeysNotSaved,
                "keys_unavailable": SyncRecoverFinish::KeysUnavailable,
            }),
        );
        put(
            "sync_password_change",
            serde_json::json!({
                "changed": SyncPassword::Changed,
                "bad_credentials": SyncPassword::BadCredentials,
                "kdf_refused": SyncPassword::KdfRefused,
                "too_weak": SyncPassword::TooWeak,
                "keys_unavailable": SyncPassword::KeysUnavailable,
            }),
        );
        put(
            "sync_recovery_rotate",
            serde_json::json!({
                "rotated": SyncRotate::Rotated,
                "bad_credentials": SyncRotate::BadCredentials,
                "kdf_refused": SyncRotate::KdfRefused,
                "unknown": SyncRotate::Unknown,
                "kit_pending": SyncRotate::KitPending,
                "keys_unavailable": SyncRotate::KeysUnavailable,
            }),
        );
        put(
            "sync_account_delete",
            serde_json::json!({
                "deleted": SyncAccountDelete::Deleted,
                "bad_credentials": SyncAccountDelete::BadCredentials,
                "kdf_refused": SyncAccountDelete::KdfRefused,
                "keys_unavailable": SyncAccountDelete::KeysUnavailable,
            }),
        );
        put(
            "sync_kit",
            serde_json::json!({
                "some": SyncKit {
                    login: "layang-layang".into(),
                    key: "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG".into(),
                    unconfirmed: false,
                },
                "none": None::<SyncKit>,
            }),
        );
        put(
            "sync_keys_retry",
            serde_json::json!({
                "retried": SyncKeysRetry::Retried { account: Box::new(view.clone()) },
                "discarded": SyncKeysRetry::Discarded { orphaned: true },
                "invalid": SyncKeysRetry::Invalid,
                "kit_pending": SyncKeysRetry::KitPending,
            }),
        );
        put(
            "sync_passphrase",
            value(&SyncPassphrase {
                words: [
                    "abacus".into(),
                    "lantern".into(),
                    "harbour".into(),
                    "ferry".into(),
                    "tide".into(),
                ],
            }),
        );
        put(
            "sync_challenge_open",
            serde_json::json!({
                "opened": SyncOpen::Opened,
                "refused": SyncOpen::Refused,
            }),
        );
        put(
            "sync_legal_open",
            serde_json::json!({
                "opened": SyncOpen::Opened,
                "refused": SyncOpen::Refused,
            }),
        );
        put(
            "sync_portal_open",
            serde_json::json!({
                "opened": SyncOpen::Opened,
                "no_customer": SyncOpen::NoCustomer,
                "refused": SyncOpen::Refused,
                "keys_unavailable": SyncOpen::KeysUnavailable,
            }),
        );
        put(
            "sync_checkout_open",
            serde_json::json!({
                "opened": SyncOpen::Opened,
                "hidden": SyncOpen::Hidden,
                "refused": SyncOpen::Refused,
            }),
        );
        put(
            "sync_notice_open",
            serde_json::json!({
                "opened": SyncOpen::Opened,
                "refused": SyncOpen::Refused,
                "unknown": SyncOpen::Unknown,
            }),
        );
        put(
            "sync_books",
            serde_json::json!({
                "listed": SyncBooks::Listed {
                    books: fixture_books(),
                    partial: false,
                },
                "keys_unavailable": SyncBooks::KeysUnavailable,
            }),
        );
        put(
            "sync_book_remove",
            serde_json::json!({
                "removed": SyncBookRemove::Removed { purge_on: 1_799_707_200_000 },
                "gone": SyncBookRemove::Gone,
                "bad_credentials": SyncBookRemove::BadCredentials,
                "kdf_refused": SyncBookRemove::KdfRefused,
                "unknown": SyncBookRemove::Unknown,
                "keys_unavailable": SyncBookRemove::KeysUnavailable,
            }),
        );
        put(
            "sync_notices",
            value(&SyncNotices {
                rev: "2027-01-05.1".into(),
                notices: fixture_notices(),
            }),
        );
        put(
            "sync_sizes",
            value(&SyncSizes {
                book: Some(424_242),
                history: Some(1_048_576),
            }),
        );
        put(
            "sync_most_synced",
            value(&SyncMostSynced {
                today: vec![
                    SyncMostSyncedRow {
                        book: "Kapal Lentera · The Lantern Ferry".into(),
                        file: "Harbor Arrival".into(),
                        count: 14,
                    },
                    SyncMostSyncedRow {
                        book: "Kapal Lentera · The Lantern Ferry".into(),
                        file: "The Pier at Dawn".into(),
                        count: 5,
                    },
                    SyncMostSyncedRow {
                        book: "Kapal Lentera · The Lantern Ferry".into(),
                        file: "kalem.yaml".into(),
                        count: 2,
                    },
                ],
                week: vec![
                    SyncMostSyncedRow {
                        book: "Kapal Lentera · The Lantern Ferry".into(),
                        file: "Harbor Arrival".into(),
                        count: 42,
                    },
                    SyncMostSyncedRow {
                        book: "Kapal Lentera · The Lantern Ferry".into(),
                        file: "The Pier at Dawn".into(),
                        count: 19,
                    },
                    SyncMostSyncedRow {
                        book: "Kapal Lentera · The Lantern Ferry".into(),
                        file: "kalem.yaml".into(),
                        count: 7,
                    },
                ],
            }),
        );
        put(
            "sync_report_context",
            value(&SyncReportContext {
                version: "0.0.0-fixture".to_owned(),
                platform: SyncPlatform::Linux,
                run: SyncRun::Running,
                stop: Some(SyncStop::Unauthorized),
                notice_code: Some(SyncNoticeCode::BreachWarning),
                stage: Some(SyncStage::Execute),
                pause: None,
                keys: Some(SyncKeys::Ok),
                signed_in: true,
                books: 1,
                live_off: None,
            }),
        );
        put(
            "sync_history_list",
            value(&SyncOnlineHistoryListResult::Ok(SyncOnlineHistoryList {
                binding_nonce: "fixture-binding".into(),
                own_device: "abcdefgh".into(),
                freshness: SyncHistoryInventoryFreshness::Complete,
                offline: false,
                inventory_overflow: false,
                total_count: 1,
                has_more: false,
                next_cursor: None,
                unopened_devices: 0,
                deferred_count: 0,
                devices: vec![SyncOnlineHistoryDevice {
                    device: "abcdefgh".into(),
                    device_tag: "GHJK".into(),
                    is_this_device: true,
                    count: 1,
                    latest_time: Some(1_800_000_000_000),
                    damaged: false,
                }],
                items: vec![SyncOnlineHistoryEntry {
                    device: "abcdefgh".into(),
                    device_tag: "GHJK".into(),
                    is_this_device: true,
                    counter: 1,
                    status: SyncOnlineHistoryEntryStatus::Ready,
                    time: Some(1_800_000_000_000),
                    reason: Some("snapshot".into()),
                    title: Some("Before the rooftop rewrite".into()),
                    full: Some(true),
                    size: 512,
                }],
            })),
        );
        put(
            "sync_history_inspect",
            value(&SyncOnlineHistorySnapshotResult::Ok(Box::new(
                SyncOnlineHistorySnapshot {
                    binding_nonce: "fixture-binding".into(),
                    device: "abcdefgh".into(),
                    device_tag: "GHJK".into(),
                    is_this_device: true,
                    counter: 1,
                    time: 1_800_000_000_000,
                    reason: "snapshot".into(),
                    title: Some("Before the rooftop rewrite".into()),
                    snapshot_fingerprint: "snap-fp-1".into(),
                    files: vec![SyncOnlineHistoryFile {
                        archive_path: "manuscript/scene-1.md".into(),
                        title: "Harbor Arrival".into(),
                        kind: SyncOnlineFileKind::Scene,
                        state: SyncOnlineFileState::Live,
                        live_doc_id: Some("doc-1".into()),
                        size: 256,
                        blob_available: true,
                        too_large_for_preview: false,
                    }],
                    files_truncated: false,
                    omitted: vec![],
                    omitted_truncated: false,
                    file_max: 20 * 1024 * 1024,
                    unknown_count: 0,
                },
            ))),
        );
        put(
            "sync_history_compare",
            value(&SyncOnlineHistoryCompareResult::Ok(Box::new(
                SyncOnlineHistoryCompare {
                    archive_path: "manuscript/scene-1.md".into(),
                    archived_title: Some("Harbor Arrival".into()),
                    blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                    snapshot_fingerprint: "snap-fp-1".into(),
                    live_doc_id: Some("doc-1".into()),
                    live_title: Some("Harbor Arrival".into()),
                    live_state: SyncOnlineFileState::Live,
                    expected_live_hash: Some("live-hash-1".into()),
                    local_history_on: true,
                    sync_paused: false,
                    missing_rough_refs: 0,
                    is_body_only_metadata_note: false,
                    diff: Some(crate::model::Diff {
                        ops: vec![crate::model::DiffOp {
                            kind: crate::model::DiffOpKind::Equal,
                            text: "The ferry turned.".into(),
                        }],
                        inserted: crate::model::Counts::default(),
                        deleted: crate::model::Counts::default(),
                    }),
                    diff_skipped_too_large: false,
                    archived_text: None,
                },
            ))),
        );
        put(
            "sync_history_restore_scene",
            value(&SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::Browse {
                    reason: SyncOnlineBrowseFail::StaleBinding,
                },
            }),
        );
        serde_json::json!({
            "snapshots": {
                "signed_out": signed_out,
                "signed_in": signed_in,
            },
            "replies": replies,
        })
    }

    #[test]
    fn the_event_lane_args_read_what_the_page_sends() {
        let hint: SyncHint =
            serde_json::from_value(json!({"kind": "scene_switch", "node_id": "k7f3q2xd"})).unwrap();
        assert_eq!(
            hint,
            SyncHint::SceneSwitch {
                node_id: "k7f3q2xd".into()
            }
        );
        for (text, hint) in [
            ("hidden", SyncHint::Hidden),
            ("close", SyncHint::Close),
            ("open", SyncHint::Open),
        ] {
            assert_eq!(
                serde_json::from_value::<SyncHint>(json!({"kind": text})).unwrap(),
                hint
            );
        }
        assert!(serde_json::from_value::<SyncHint>(json!({"kind": "retry"})).is_err());
        assert!(
            serde_json::from_value::<SyncHint>(
                json!({"kind": "scene_switch", "path": "manuscript/a.md"})
            )
            .is_err()
        );
        let id: SyncAskId = serde_json::from_value(
            json!({"kind": "remote_missing", "key": "f/aaaaaaaaaaaaaaaaaaaaaaaaaa"}),
        )
        .unwrap();
        assert_eq!(
            id,
            SyncAskId::RemoteMissing {
                key: "f/aaaaaaaaaaaaaaaaaaaaaaaaaa".into()
            }
        );
        let choice: SyncChoice = serde_json::from_value(json!("use_synced")).unwrap();
        assert_eq!(choice, SyncChoice::UseSynced);
        let book: SyncBookHandle = serde_json::from_value(json!("b1")).unwrap();
        assert_eq!(book, SyncBookHandle("b1".into()));
        assert_eq!(serde_json::to_value(&book).unwrap(), json!("b1"));
    }
}
