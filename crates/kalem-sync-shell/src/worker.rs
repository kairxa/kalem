// adr:e4-2b-3-worker
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use kalem_sync_engine::crypto::derive::{blob_key, content_key, ident_key, name_key};
use kalem_sync_engine::crypto::secret::{AccountKey, ProjectKey, Zeroizing, random_array};
use kalem_sync_engine::engine::{AskId, Binding as EngineBinding, Choice, Event, PersistFailed};
use kalem_sync_engine::gov::{AccountStamp, SessionId, SharedGovernor};
use kalem_sync_engine::hosted::StopKind;
use kalem_sync_engine::hosted::account::AccountView;
use kalem_sync_engine::local::Hint;
use kalem_sync_engine::meta::ProjectMeta;
use kalem_sync_engine::model::{DeviceId, IdentOf, Key, Millis, WallMillis};
use kalem_sync_engine::plan::{Ask, Config};
use kalem_sync_engine::remote::{Caps, Cond, Fault, RemoteExec, RemoteOp, RemoteResult, Reply};
use kalem_sync_engine::shared::SplitMix64;
use kalem_sync_engine::state::{Pause, SyncState};
use kalem_sync_engine::vault::{self, VaultKeys};

use super::account::{Lane, Req};

pub(super) type LaneLink = Arc<Mutex<Option<Arc<Lane>>>>;
use super::hosted::{self, FlowError, HostedRemote, KProjectWrite, VaultRow, VaultsOut};
pub use super::http::CancelFlag;
use super::http::{Http, Timeouts};
use super::keys::{
    SecretStore, account_key_user, decode_account_key, kit_day_of, probe_worker as probe_keychain,
    production_store, recovery_pending_user, recovery_unconfirmed_user, service_for, token_user,
};
use super::live::{Action, Live};
use super::local::Waker;
use super::snapshot::{self, Answer, SnapshotFacts};
use super::store::{self, Binding as StoreBinding, DeviceOwner, Lookup, StoreError, SyncPaths};
use super::{Driver, Next, OpenError, id_line_ident};
use kalem_core::IpcError;
use kalem_core::error::ErrorKind;
use kalem_core::fs::{ProjectFs, StdFs};
use kalem_core::log;
use kalem_core::project::Shared;
use kalem_core::project::format::PROJECT_FILE;
use kalem_core::sync_model::{
    SyncAccountState, SyncAnswerDone, SyncAnswerResult, SyncAsk, SyncAskId, SyncBookHandle,
    SyncChoice, SyncEnable, SyncFetch, SyncHint, SyncHistoryCover, SyncHostedVaultUsage, SyncKeys,
    SyncKeysStore, SyncKeysWait, SyncLimitsNow, SyncOffReason, SyncPause, SyncRun, SyncSnapshot,
    SyncStage, SyncStateError, SyncStop, SyncVaultStatus,
};
mod book_enrollment;
mod books;
mod closing;
mod cover;
mod doors;
mod drive;
mod govs;
mod handle;
pub mod history_browse;
mod history_browse_cache;
mod history_browse_walk;
mod history_consent;
mod history_publish;
mod history_replay;
#[cfg(test)]
pub(crate) use self::history_replay::{supply_attempts, supply_restages};
mod jobs;
mod recovery;
mod resume;
mod slot;
pub use self::books::JobFail;
#[allow(unused_imports)]
pub use self::cover::first_sync_cover;
use self::cover::{Facts, ask_matches, first_sync_cover_of, moved_vaults, waiting_status};
pub use self::doors::wall_clock;
pub use self::doors::{
    AdoptOut, BookAccess, MintBook, MintOut, RecoveryProof, ReservedBook, ResumeOut, ResumeTarget,
};
pub use self::doors::{Doors, HostedDoors, OpenBook, VaultRemote};
#[allow(unused_imports)]
pub use self::doors::{FoundBook, VaultAccess, VaultKeysOut};
pub(crate) use self::doors::{WallClock, elapsed_clock, flow_failure, keys_missing};
#[cfg(any(test, feature = "test-hooks"))]
pub use self::drive::fresh_state;
#[cfg(not(any(test, feature = "test-hooks")))]
pub(crate) use self::drive::fresh_state;
pub(crate) use self::drive::hand_get;
use self::drive::{AccountCtx, Ack, Added, Closing, Join, Lanes, Net, Poll, Vault, Wake, Worker};
pub(crate) use self::govs::DiscoveryScope;
pub use self::govs::Govs;
pub use self::handle::Handle;
use self::handle::{AccountSlot, current_account_of};
pub(crate) use self::handle::{
    ActiveBinding, ActiveBindings, ActiveBrowseCancel, DoorCancel, Driven, DrivenVault,
};
#[cfg(any(test, feature = "test-hooks"))]
pub use self::history_consent::{timing_full_wake, timing_history_off};
#[cfg(any(test, feature = "test-hooks"))]
pub use self::history_publish::{Publication, PublishTurn, supply_history_blob};
use self::jobs::Job;
pub use self::slot::Slot;
use self::slot::{LockGuard, LockState};
use super::account;

pub const CLOSE_BOUND: Duration = Duration::from_secs(5);
pub const QUIT_BOUND: Duration = Duration::from_secs(12);
pub const LIVE_TICK: Duration = Duration::from_secs(2);
pub const EMIT_AFTER: Duration = Duration::from_millis(500);
const LOCK_RETRIES: [Duration; 4] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
];
const IDLE_CAP: Duration = Duration::from_secs(60);
const REWAIT_LIMIT: u8 = 3;
const REWAIT_PAUSE_MS: u64 = 1_000;
const POLL_DOWN_MS: u64 = 60_000;
const POLL_UP_MS: u64 = 15 * 60_000;
const BLOB_THRESHOLD: u64 = 1024 * 1024;
const RECHECK_EVERY: Duration = Duration::from_secs(3_600);
const OFFLINE_AFTER_MS: u64 = 60_000;

const PHASE_IDLE: u8 = 0;
const PHASE_VAULT: u8 = 1;
const PHASE_DIAL: u8 = 2;
pub(crate) const PHASE_READ: u8 = 3;

pub type Clock = Arc<dyn Fn() -> Millis + Send + Sync>;
pub type Emit = Arc<dyn Fn(&SyncSnapshot) + Send + Sync>;
type Persist = Box<dyn FnMut(&[u8], u64) -> Result<(), PersistFailed>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Clone)]
pub struct Tuning {
    pub close: Duration,
    pub quit: Duration,
    pub live_tick: Duration,
    pub emit_after: Duration,
    pub lock_retries: Vec<Duration>,
    pub try_lock: fn(&File) -> Result<(), TryLockError>,
    pub recheck: Duration,
    pub resume_probe: Option<Duration>,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            close: CLOSE_BOUND,
            quit: QUIT_BOUND,
            live_tick: LIVE_TICK,
            emit_after: EMIT_AFTER,
            lock_retries: LOCK_RETRIES.to_vec(),
            try_lock: File::try_lock,
            recheck: RECHECK_EVERY,
            resume_probe: Some(resume::RESUME_PROBE),
        }
    }
}

pub struct Start {
    pub paths: SyncPaths,
    pub doors: Box<dyn Doors + Send>,
    pub fs: Arc<dyn ProjectFs>,
    pub emit: Emit,
    pub clock: Clock,
    pub wall: WallClock,
    pub tuning: Tuning,
}

impl Start {
    #[must_use]
    pub fn production(
        app_local_data: &Path,
        profile: Option<&str>,
        identifier: &str,
        emit: Emit,
    ) -> Self {
        let secrets = production_store(&service_for(identifier, profile));
        Self {
            paths: SyncPaths::new(app_local_data, profile),
            doors: Box::new(HostedDoors::production(secrets)),
            fs: Arc::new(StdFs),
            emit,
            clock: elapsed_clock(),
            wall: wall_clock(),
            tuning: Tuning::default(),
        }
    }
}

pub struct AnswerSubmission {
    pub id: SyncAskId,
    pub choice: SyncChoice,
    pub worker_session: u32,
    pub question: u32,
    pub submission: u32,
    pub shared: Option<Arc<Shared>>,
}

pub enum Msg {
    #[cfg(test)]
    SetJoinTargetForTest(String),
    #[cfg(test)]
    Settled(Sender<()>),
    CleanOpenRecovery {
        shared: Arc<Shared>,
        account: String,
    },
    Open {
        shared: Arc<Shared>,
        account: String,
        rpid: String,
        key: Option<String>,
        saw_state: Option<bool>,
        revive: bool,
    },
    WrongBook {
        shared: Arc<Shared>,
        rpid: String,
    },
    Close {
        shared: Arc<Shared>,
        deadline: Instant,
        done: Sender<()>,
    },
    Hint(SyncHint),
    #[cfg(any(test, windows, target_os = "linux", target_os = "android"))]
    NetworkDown,
    #[cfg(any(test, windows, target_os = "linux", target_os = "android"))]
    NetworkRestored,
    #[cfg(any(test, target_os = "android"))]
    AppBackground,
    #[cfg(any(test, target_os = "android"))]
    AppForeground,
    Focus,
    Retry,
    Answer(AnswerSubmission),
    Enable {
        request: Option<String>,
        allow_upload: bool,
        fresh_binding: bool,
        key: String,
        book: Option<OpenBook>,
    },
    Disable {
        request: Option<String>,
        key: String,
        shared: Option<Arc<Shared>>,
    },
    HistoryConsent {
        shared: Arc<Shared>,
        binding_nonce: String,
        on: bool,
        done: Sender<Result<(), IpcError>>,
    },
    RestartHistory {
        shared: Arc<Shared>,
        binding_nonce: String,
        done: Sender<Result<(), IpcError>>,
    },
    HistoryBrowse(history_browse::HistoryBrowseReq),
    FetchBook {
        book: Option<(String, String)>,
        folder: String,
    },
    FetchBookReserved {
        book: Option<(String, String)>,
        folder: String,
        reservation: Option<kalem_core::lifecycle::RootReservation>,
    },
    CheckRootDeletable {
        key: String,
        project_id: String,
        done: Sender<Result<(), IpcError>>,
    },
    #[cfg_attr(not(test), allow(dead_code))]
    SignedIn {
        account: String,
        device_id: String,
        session: SessionId,
    },
    SignedOut {
        account: String,
    },
    Account {
        account: String,
        session: SessionId,
    },
    VaultUsage {
        account: String,
        rows: Vec<VaultRow>,
        observed: snapshot::Reading,
    },
    #[cfg_attr(not(test), allow(dead_code))]
    VaultGone {
        account: String,
        rpid: String,
    },
    AccountGone {
        account: String,
    },
    #[cfg_attr(not(test), allow(dead_code))]
    KitPending {
        account: String,
        pending: bool,
        kit_day: Option<String>,
    },
    #[cfg(test)]
    DeleteOn {
        account: String,
        session: SessionId,
        delete_on: Option<u64>,
        seq: u64,
    },
    KeychainFailed,
    Refresh,
    Wake,
    HistoryWake,
    Resumed,
    Shutdown {
        deadline: Instant,
        done: Sender<()>,
    },
}

pub trait Feed: Send + Sync {
    fn running(&self) -> bool;
    fn current_account(&self) -> Option<String>;
    fn signed_in(&self, account: &str, device_id: &str, gov: SharedGovernor);
    fn signed_out(&self, account: &str);
    fn account_gone(&self, account: &str);
    fn account_changed(&self, account: &str, session: SessionId);
    #[cfg(test)]
    fn account_view(&self, account: &str, view: &AccountView) -> u64;
    fn kit_pending(&self, account: &str, pending: bool, kit_day: Option<String>);
    #[cfg(test)]
    fn delete_on(&self, account: &str, delete_on: Option<u64>, seq: u64);
    fn keychain_failed(&self);
    fn refresh(&self);
    fn vault_usage(&self, account: &str, rows: &[VaultRow], observed: snapshot::Reading);
    fn book_handle(&self, account: &str, rpid: &str) -> SyncBookHandle;
    fn book(&self, handle: &SyncBookHandle) -> Option<(String, String)>;
    fn vault_gone(&self, account: &str, rpid: &str);
    fn snapshot(&self) -> SyncSnapshot;
    fn driven_books(&self) -> u32;
}
