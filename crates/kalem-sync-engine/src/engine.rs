mod drive;
pub use drive::{DRIVE_BOUND, drive, drive_bounded};

mod init;
mod interface;
pub use interface::{
    AskId, Binding, Choice, Done, Event, HistoryHold, HistoryWait, Io, PersistFailed, PersistFn,
    Refused, RoundKind, RoundNotice, RoundStage, Step, WriteStop,
};

mod blob_proof;
use blob_proof::{ByteProof, Expected, ProofUse, object_hash};
mod budget;
mod calendar;
mod complete;
mod fetch;
use fetch::RelistWhy;
#[cfg(test)]
mod harness;
mod history_read;
pub use history_read::{BrowseAdmit, DeviceHeadHealth, HistoryBrowseOpenError, HistoryRowInfo};
pub mod history_write;
mod local_apply;
mod persist;
mod plan_hook;
mod poll;
mod push;
pub mod receipt;
#[cfg(test)]
pub(crate) use blob_proof::ProofPlant;
#[cfg(test)]
mod scenarios;
pub mod status;
pub use status::Status;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::crypto::{ids::bid, multipart::part_hash, unicode::fold_path};
use crate::gov::{Governor, Policy};
use crate::hosted::BudgetScope;
use crate::hosted::account::{AccountView, MetaView, NoticeCode};
use crate::hosted::objects::{parts_hash, slice_parts};
use crate::local::{
    ApplyOp, Hint, HistoryIo, Local, LocalEvent, LocalOp, LocalReply, LocalView, Scope,
};
use crate::meta::{self, BlobMeta, BlobRef, FileMeta, Refusal, TombMeta};
use crate::model::{B3, Cursor, Key, Lane, Millis, Origin, ProofEpoch, Stamp, Version};
use crate::plan::{
    self, Ask, Config, FirstSyncAnswer, Hold, Plan, PlanCtx, Push, PushReason, RemoteObject,
    RemoteView,
};
use crate::remote::{self, Body, Caps, Cond, Current, Fault, RemoteOp, RemoteResult, Reply};
use crate::sched::{SCAN_EVERY_MS, SchedOrigin, Scheduler, class_of};
use crate::state::{Base, Entry, Pause, Pending, SyncState};
use crate::vault::{self, Opened, Sealed, VaultKeys};

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
enum Stage {
    Fetch,
    Local,
    Execute,
    Idle,
}

impl From<Stage> for RoundStage {
    fn from(stage: Stage) -> Self {
        match stage {
            Stage::Fetch => Self::Fetch,
            Stage::Local => Self::Local,
            Stage::Execute => Self::Execute,
            Stage::Idle => Self::Idle,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
enum ExecSub {
    Pre,
    Apply,
    Post,
    Push,
    End,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
enum Outstanding {
    Scan,
    ReadAll,
    ReadPush,
    StageFirstSync {
        op: LocalOp,
        replacement: crate::state::FirstSyncReplacement,
    },
    CleanFirstSync(Vec<(Key, B3)>),
    ReadCycle,
    Apply,
    List,
    Changes,
    Get(GetSlot),
    HistoryGet(RemoteOp),
    HistoryWrite(RemoteOp),
    HistoryLocal(HistoryIo),
    Put {
        slot: PutSlot,
        fenced: bool,
        sent: Option<receipt::SentWrite>,
    },
    EpochCleanup,
    Persist(PersistSlot),
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
enum GetSlot {
    VerifyBlob,
    Fetch(Key),
    Blob {
        fkey: Key,
        version: Version,
        meta: Box<FileMeta>,
    },
    Confirm(Key),
    After412,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
enum PutSlot {
    Push,
    Blob,
    Resend,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
enum PersistSlot {
    Pre,
    Post,
    Lease,
    Park,
    End,
    Retry,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
enum FetchMode {
    Changes,
    List,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
struct RowVer {
    version: Version,
    hash: Option<[u8; 32]>,
    parts: u32,
    size: u64,
}

use fetch::FetchState;

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
struct Sending {
    epoch: Option<ProofEpoch>,
    push: Push,
    local_path: String,
    observed_change: u64,
    bytes: Vec<u8>,
    read: bool,
    sent_path: String,
    blob_bid: Option<String>,
    blob_done: bool,
    sealed: Option<Sealed>,
    sealed_is_blob: bool,
    stamp: Option<Stamp>,
    commit_emitted: bool,
    after_412: Option<Current>,
    upload: Option<UploadState>,
}

impl Sending {
    fn is_committing(&self) -> bool {
        match self.upload.as_ref() {
            None => true,
            Some(upload) => {
                upload.id.is_some() && upload.next > upload.parts && upload.aborting.is_none()
            }
        }
    }

    fn committing_descriptor(&self) -> Option<(Option<[u8; 32]>, u64, u32)> {
        let sealed = self.sealed.as_ref()?;
        let (hash, parts) = match self.upload.as_ref() {
            None => return Some(sealed.single_descriptor()),
            Some(upload)
                if upload.id.is_some()
                    && upload.next > upload.parts
                    && upload.aborting.is_none() =>
            {
                (upload.hash, upload.parts)
            }
            Some(_) => return None,
        };
        Some((Some(hash), sealed.bytes().len() as u64, parts))
    }
}

struct Confirmed<'a> {
    push: &'a Push,
    sent_path: &'a str,
    local_path: &'a str,
    stamp: &'a Stamp,
    version: &'a Version,
    sealed_len: Option<u64>,
    observed_change: u64,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
struct UploadState {
    id: Option<String>,
    parts: u32,
    hash: [u8; 32],
    next: u32,
    mismatches: u32,
    aborting: Option<AbortThen>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
enum AbortThen {
    ObjectRule,
    QuotaHold,
    Park,
}

impl UploadState {
    fn start(bytes: &[u8], part_size: u64) -> Option<Self> {
        let slices = slice_parts(bytes, usize::try_from(part_size).ok()?)?;
        if slices.len() < 2 {
            return None;
        }
        let parts = u32::try_from(slices.len()).ok()?;
        let hash = parts_hash(&slices)?;
        Some(Self {
            id: None,
            parts,
            hash,
            next: 1,
            mismatches: 0,
            aborting: None,
        })
    }
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
struct CycleProbe {
    members: Vec<ProbeMember>,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
struct ProbeMember {
    push: Push,
    local_path: Option<String>,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
struct BlobFollow {
    fkey: Key,
    version: Version,
    meta: FileMeta,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
struct RangeProgress {
    key: Key,
    first: Option<RangeFirst>,
    buf: Vec<u8>,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
struct RangeFirst {
    version: Version,
    total: u64,
    parts: u32,
    hash: [u8; 32],
}

enum RangeStep {
    More,
    Done {
        version: Version,
        bytes: Vec<u8>,
        hash: [u8; 32],
    },
    Restart,
    Wait,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
struct ResendState {
    epoch: Option<ProofEpoch>,
    push: Push,
    local_path: String,
    observed_change: u64,
    sent_path: String,
    sealed: Sealed,
    stamp: Stamp,
    blake3: Option<B3>,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
struct SalvagedWrite {
    descriptor: plan::Resend,
    push: Push,
    sent_path: String,
    local_path: String,
    observed_change: u64,
}

impl ResendState {
    fn salvage(&self) -> SalvagedWrite {
        SalvagedWrite {
            descriptor: plan::Resend {
                stamp: self.stamp.clone(),
                blake3: self.blake3,
                sha256: *self.sealed.sha256(),
                size: self.sealed.bytes().len() as u64,
                parts: 1,
            },
            push: self.push.clone(),
            sent_path: self.sent_path.clone(),
            local_path: self.local_path.clone(),
            observed_change: self.observed_change,
        }
    }
}

impl Sending {
    fn salvage(&self) -> Option<SalvagedWrite> {
        if !self.commit_emitted || self.sealed_is_blob {
            return None;
        }
        let sealed = self.sealed.as_ref()?;
        let (sha256, parts) = self.upload.as_ref().map_or_else(
            || (*sealed.sha256(), 1),
            |upload| (upload.hash, upload.parts),
        );
        Some(SalvagedWrite {
            descriptor: plan::Resend {
                stamp: self.stamp.clone()?,
                blake3: self.push.blake3,
                sha256,
                size: sealed.bytes().len() as u64,
                parts,
            },
            push: self.push.clone(),
            sent_path: self.sent_path.clone(),
            local_path: self.local_path.clone(),
            observed_change: self.observed_change,
        })
    }
}

fn blob_key(bid: &str) -> Option<Key> {
    Key::parse(&format!("b/{bid}"))
}

fn ident_tag(ident: &crate::model::IdentOf) -> String {
    match ident {
        crate::model::IdentOf::Out => "out".to_owned(),
        crate::model::IdentOf::Id(found) => format!("id:{}", found.as_str()),
        crate::model::IdentOf::NoId => "noid".to_owned(),
        crate::model::IdentOf::Unparseable { ident } => match ident {
            Some(found) => format!("un:{}", found.as_str()),
            None => "un".to_owned(),
        },
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum PublicationMutation {
    #[default]
    Clean,
    RetagOldProof,
    KeepOldMultipartSession,
    CreditBlocked201,
    TrustReceipts,
    NoDispute,
    RefuseUnusable,
    IgnoreAge,
    AgedHolds,
    KeepOmitted,
    ForgeMarkerTime,
    VouchWithoutAnchor,
    SkipVouching,
    NewPubIdOnRestage,
}
const PERSIST_FIRST_MS: u64 = 2_000;
const PERSIST_MAX_MS: u64 = 600_000;
const LEASE_STEP: u64 = 64;

const FAILED_APPLY: &str = "a file is locked or can't be written; sync retries when it changes";

const SYNC_PAUSED: &str = "Sync paused";

const CURSOR_RELIST_WINDOW_MS: u64 = 3_600_000;

const RELIST_PAUSED: &str = "sync paused after too many relists";

pub struct Engine {
    state: SyncState,
    floor: u64,
    lease_persisted: u64,
    persist_lease: u64,
    persist_generations: (u64, u64),
    keys: VaultKeys,
    bind: Binding,
    caps: Caps,
    cfg: Config,
    sched: Scheduler,
    stage: Stage,
    sub: ExecSub,
    outstanding: Option<Outstanding>,
    proof_epoch: Option<ProofEpoch>,
    epoch_reconciling: bool,
    epoch_confirmed: bool,
    live_save_owed: bool,
    live_save_gen: u64,
    blob_proofs: blob_proof::BlobProofs,
    history_read: history_read::HistoryRead,
    epoch_held: bool,
    stale_upload: Option<String>,
    thinning_until: Option<Millis>,
    history_write: history_write::HistoryWriter,
    thin_recheck_owed: bool,
    verify_blob: Option<Version>,
    booted: bool,
    fetch: Option<FetchState>,
    index: BTreeMap<(Key, String), RemoteObject>,
    blob_cache: BTreeMap<String, Vec<u8>>,
    uploaded_blobs: BTreeSet<String>,
    pointer_bids: BTreeMap<(Key, String), String>,
    remote_view: RemoteView,
    view_ready: bool,
    fetch_start: u64,
    view_time: u64,
    unfetched: BTreeSet<Key>,
    local_view: Option<LocalView>,
    scanned: bool,
    local_bytes: BTreeMap<String, Vec<u8>>,
    local_ready: bool,
    prev_files: BTreeMap<String, (Option<B3>, String)>,
    prev_unknown: BTreeSet<String>,
    prev_absent: BTreeSet<Key>,
    hook_events: BTreeMap<String, Origin>,
    change_origins: BTreeMap<String, SchedOrigin>,
    catch_up: bool,
    scanned_once: bool,
    collisions: BTreeMap<String, Millis>,
    scan_index: u64,
    unknown_seen: BTreeMap<String, u64>,
    vanish_seen: BTreeMap<Key, u64>,
    vanish_bare: BTreeSet<Key>,
    vacated_entries: BTreeMap<Key, String>,
    eol_forms: BTreeMap<B3, [B3; 2]>,
    vanish_candidates: BTreeSet<Key>,
    repeating: BTreeSet<String>,
    resend_info: Option<SalvagedWrite>,
    replanned_412: BTreeSet<Key>,
    doubts: BTreeMap<Key, Millis>,
    doubt_versions: BTreeMap<Key, Version>,
    passed: BTreeMap<Key, VecDeque<(String, Millis)>>,
    stale_doubts: BTreeSet<Key>,
    stale_rechecks: BTreeMap<Key, (Version, Option<u64>)>,
    contradicted_creates: BTreeMap<Key, Version>,
    missing_seen: BTreeMap<Key, Millis>,
    missing_confirmed: BTreeSet<Key>,
    opaque_seen: BTreeSet<String>,
    opaque_next: BTreeSet<String>,
    opaque_after: crate::local::Opaque,
    doubt_checked: BTreeMap<Key, u64>,
    post_apply_scan: bool,
    plan: Option<Plan>,
    queue: VecDeque<Push>,
    sending: Option<Sending>,
    cycle_probe: Option<CycleProbe>,
    cycle_staged: VecDeque<Sending>,
    cycle_held: BTreeSet<Key>,
    resend: Option<ResendState>,
    retry_get_412: bool,
    retry_blob_412: Option<BlobFollow>,
    first_choice: Option<FirstSyncAnswer>,
    first_done: bool,
    guarded_offer: bool,
    // adr:e4-l15-first-cover
    first_sync_settled: BTreeSet<Key>,
    #[cfg(test)]
    pub(crate) settled_ended: Vec<Key>,
    bulk_approved: BTreeSet<Key>,
    missing_reupload: BTreeSet<Key>,
    dismissed_missing: BTreeSet<Key>,
    older_consent: BTreeMap<Key, Stamp>,
    dismissed_older: BTreeMap<Key, Stamp>,
    rollback_reread_confirmed: BTreeSet<Key>,
    view_complete_cut: bool,
    remote_live_keys: BTreeSet<[u8; 16]>,
    hidden_rows: u32,
    asked: Option<Ask>,
    pending_ask: Option<Ask>,
    retry_open: bool,
    retry_pending: bool,
    fetch_forced: bool,
    page_retry_after: Option<Millis>,
    round_fetched: bool,
    noresend_skip: BTreeSet<Key>,
    change_epoch: u64,
    path_changes: BTreeMap<String, u64>,
    unobserved_changes: BTreeMap<String, u64>,
    scan_change_epoch: u64,
    needs_reconciliation: bool,
    push_suppressed_epoch: BTreeMap<String, u64>,
    apply_failed_cooldown: BTreeMap<String, (u64, crate::local::LocalFail)>,
    failed_keys: BTreeMap<Key, BTreeSet<String>>,
    blocked_sources: BTreeSet<String>,
    unstash_owed: bool,
    first_recheck: bool,
    first_cleanup_blocked: bool,
    round_first_recheck: bool,
    first_round_progress: bool,
    state_dirty: bool,
    dirty_gen: u64,
    park_owed: bool,
    persist_blocked: bool,
    persist_error: Option<std::io::ErrorKind>,
    persist_delay: u64,
    persist_until: Option<u64>,
    notices: Vec<RoundNotice>,
    key_notices: Vec<plan::Notice>,
    calendar: calendar::Calendar,
    first_sync_paths: Vec<String>,
    budget: budget::BudgetHolds,
    range: Option<RangeProgress>,
    hash_retries: BTreeMap<Key, u32>,
    upload_recreated: BTreeSet<Key>,
    range_restarted: BTreeSet<Key>,
    range_forced: BTreeSet<Key>,
    account_notice: Option<NoticeCode>,
    gov_hosted: bool,
    cursor_relist_at: Option<u64>,
    bulk_grant_owed: bool,
    relist_owed: Option<RelistWhy>,
    relist_paused: bool,
    quota_held: BTreeSet<String>,
    nearcap_held: BTreeSet<String>,
    quota_delete: bool,
    fetched_sealed: BTreeMap<(Key, String), u64>,
    #[cfg(any(test, feature = "sim"))]
    recheck_apply_aborts: u64,
    #[cfg(any(test, feature = "sim"))]
    recheck_write_drops: u64,
    #[cfg(any(test, feature = "sim"))]
    recheck_adopt_rejects: u64,
    #[cfg(test)]
    pub(super) mutant_skip_head_floor_join: bool,
    #[cfg(test)]
    publication_mutation: PublicationMutation,
}

fn plan_settles(plan: &plan::Plan) -> bool {
    let rows: BTreeSet<&Key> = plan
        .notices
        .iter()
        .filter(|notice| matches!(notice.kind.home(), plan::Home::Row | plan::Home::RowAndPill))
        .filter_map(|notice| notice.key.as_ref())
        .collect();
    plan.ask.is_none() && plan.hold.iter().all(|(key, _)| rows.contains(key))
}
