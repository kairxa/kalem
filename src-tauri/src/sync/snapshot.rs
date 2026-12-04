// adr:e4-2b-2-lanes-snapshot
use kalem_sync_engine::crypto::unicode::LoginKind;
use kalem_sync_engine::engine::status::{
    HistoryExclusion, HistoryInventory, HistoryInventoryFreshness, HistoryPublicationStatus,
};
use kalem_sync_engine::engine::{
    AskId, Choice, RoundKind, RoundNotice, RoundStage, Status, WriteStop,
};
use kalem_sync_engine::hosted::StopKind;
use kalem_sync_engine::hosted::account::{AccountState, AccountView, NoticeCode, PauseScope};
use kalem_sync_engine::hosted::{HistoryReserveResource, Platform};
use kalem_sync_engine::local::Hint;
use kalem_sync_engine::model::Key;
use kalem_sync_engine::model::{Millis, WallMillis};
use kalem_sync_engine::plan::{self, Ask, Home, KeyKind};
use kalem_sync_engine::state::Pause;

use crate::core::Error;
use crate::core::sync_model::{
    BULK_TITLES_MAX, SyncAccountLimits, SyncAccountNotice, SyncAccountPause, SyncAccountStatus,
    SyncAccountUsage, SyncAccountView, SyncAsk, SyncAskId, SyncBulkCounts, SyncChoice, SyncHint,
    SyncHistoryCover, SyncHistoryExclusion, SyncHistoryExclusionReason, SyncHistoryInventory,
    SyncHistoryInventoryFreshness, SyncHistoryPublication, SyncHistoryReserve,
    SyncHistoryReserveResource, SyncHistoryWait, SyncHome, SyncHomeCount, SyncKeyKind,
    SyncKeyNotice, SyncKeys, SyncLoginKind, SyncNoticeCode, SyncPause, SyncPauseScope,
    SyncPlatform, SyncRoundKind, SyncRoundNotice, SyncStage, SyncStateError, SyncStop,
    SyncVaultStatus, SyncWriteStop,
};

pub trait SnapshotFacts {
    fn display_name(&self, key: &Key) -> Option<String>;
    fn node_id(&self, key: &Key) -> Option<String>;
    fn first_sync_cover(&self) -> SyncHistoryCover;
    fn bulk_details(&self) -> (Vec<String>, SyncBulkCounts);
}

pub struct StatusParts {
    pub vault: SyncVaultStatus,
    pub stop: Option<SyncStop>,
    pub notice_code: Option<SyncNoticeCode>,
}

#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub now: Millis,
    pub wall: WallMillis,
}

impl Reading {
    #[must_use]
    pub fn display(self, at: Millis) -> u64 {
        let left = i128::from(at.as_u64()) - i128::from(self.now.as_u64());
        u64::try_from((i128::from(self.wall.unix_ms()) + left).max(0)).unwrap_or(u64::MAX)
    }
}

pub fn status_parts(
    status: &Status,
    keys: SyncKeys,
    facts: &dyn SnapshotFacts,
    reading: Reading,
) -> StatusParts {
    let Status {
        pause,
        state_not_saved,
        state_error,
        notices,
        key_notices,
        stopped,
        notice_code,
        relist_paused,
        epoch_held,
        history_hold: _,
        history_wait,
        history_repair: _,
        history_can_restart,
        provisional,
        write_stop,
        hidden_rows,
        stage,
        counts,
        last_settled,
        local_pending,
        book_bytes,
        history_inventory,
        history_publication,
        thinning_until,
    } = status;
    StatusParts {
        vault: SyncVaultStatus {
            stage: (*stage).into(),
            pause: pause.as_ref().map(SyncPause::from),
            state_not_saved: *state_not_saved,
            state_error: state_error.map(state_error_of),
            paused_410: *relist_paused || *epoch_held,
            flush_refused: None,
            history_wait: history_wait.map(SyncHistoryWait::from),
            history_restart: (*history_can_restart).then_some(true),
            provisional: *provisional,
            write_stop: write_stop.map(SyncWriteStop::from),
            hidden_rows: *hidden_rows,
            round_notices: notices.iter().map(SyncRoundNotice::from).collect(),
            key_notices: key_notices.iter().map(|n| key_notice(n, facts)).collect(),
            counts: counts
                .iter()
                .map(|(home, n)| SyncHomeCount {
                    home: (*home).into(),
                    n: *n,
                })
                .collect(),
            last_settled: last_settled.map(WallMillis::unix_ms),
            local_pending: *local_pending,
            observed_save: None,
            book_bytes: *book_bytes,
            book_instance: None,
            binding_nonce: None,
            hosted_usage: None,
            history_inventory: (*history_inventory).into(),
            history_publication: history_publication_at(*history_publication, reading),
            thinning_until: thinning_until.map(|at| reading.display(at)),
            keys,
            keys_wait: None,
        },
        stop: stopped.map(SyncStop::from),
        notice_code: notice_code.as_ref().map(SyncNoticeCode::from),
    }
}

impl From<HistoryInventory> for SyncHistoryInventory {
    fn from(
        HistoryInventory {
            freshness,
            bytes,
            confirmed,
        }: HistoryInventory,
    ) -> Self {
        Self {
            freshness: match freshness {
                HistoryInventoryFreshness::Complete => SyncHistoryInventoryFreshness::Complete,
                HistoryInventoryFreshness::Cached => SyncHistoryInventoryFreshness::Cached,
                HistoryInventoryFreshness::Unknown => SyncHistoryInventoryFreshness::Unknown,
                HistoryInventoryFreshness::None => SyncHistoryInventoryFreshness::None,
            },
            bytes,
            confirmed,
        }
    }
}

fn history_publication_at(
    status: HistoryPublicationStatus,
    reading: Reading,
) -> SyncHistoryPublication {
    let HistoryPublicationStatus {
        enabled,
        pending,
        reopen_pending,
        reserve,
        first_blocked,
        exclusion,
    } = status;
    let active = reserve.filter(|pause| pause.retry_at > reading.now);
    SyncHistoryPublication {
        enabled,
        pending_uploads: u32::from(pending),
        reopen_pending,
        reserve: active.map(|pause| SyncHistoryReserve {
            resource: match pause.resource {
                HistoryReserveResource::Bytes => SyncHistoryReserveResource::Bytes,
                HistoryReserveResource::Objects => SyncHistoryReserveResource::Objects,
                HistoryReserveResource::Writes => SyncHistoryReserveResource::Writes,
            },
            until: pause.until.map(|at| reading.display(at)),
        }),
        first_blocked: first_blocked && (reserve.is_none() || active.is_some()),
        exclusion: exclusion.map(SyncHistoryExclusion::from),
        ..Default::default()
    }
}

impl From<HistoryExclusion> for SyncHistoryExclusion {
    fn from(summary: HistoryExclusion) -> Self {
        use SyncHistoryExclusionReason::{Excluded, TooLarge, Unknown, Unsupported};
        let HistoryExclusion {
            too_large,
            excluded,
            unsupported,
            unknown,
            file_max,
        } = summary;
        let reasons = [
            (too_large, TooLarge),
            (excluded, Excluded),
            (unsupported, Unsupported),
            (unknown, Unknown),
        ]
        .into_iter()
        .filter_map(|(present, reason)| present.then_some(reason))
        .collect();
        Self { reasons, file_max }
    }
}

impl From<kalem_sync_engine::engine::HistoryWait> for SyncHistoryWait {
    fn from(wait: kalem_sync_engine::engine::HistoryWait) -> Self {
        use kalem_sync_engine::engine::HistoryWait;
        match wait {
            HistoryWait::NeedsUpdate => Self::NeedsUpdate,
            HistoryWait::Damaged => Self::Damaged,
            HistoryWait::Capacity => Self::Capacity,
            HistoryWait::Reading => Self::Reading,
        }
    }
}

impl From<WriteStop> for SyncWriteStop {
    fn from(stop: WriteStop) -> Self {
        match stop {
            WriteStop::ClockExhausted => Self::ClockExhausted,
        }
    }
}

pub fn state_error_of(kind: std::io::ErrorKind) -> SyncStateError {
    match kind {
        std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => {
            SyncStateError::DiskFull
        }
        std::io::ErrorKind::PermissionDenied => SyncStateError::Denied,
        _ => SyncStateError::Other,
    }
}

pub fn key_notice(notice: &plan::Notice, facts: &dyn SnapshotFacts) -> SyncKeyNotice {
    let plan::Notice { key, kind, text: _ } = notice;
    SyncKeyNotice {
        kind: (*kind).into(),
        home: kind.home().into(),
        name: key.as_ref().and_then(|key| facts.display_name(key)),
        node_id: key.as_ref().and_then(|key| facts.node_id(key)),
    }
}

pub fn ask(ask: &Ask, question: u32, facts: &dyn SnapshotFacts) -> SyncAsk {
    match ask {
        Ask::FirstSync { n } => {
            let cover = facts.first_sync_cover();
            SyncAsk::FirstSync {
                id: SyncAskId::FirstSync,
                n: *n,
                question,
                covered: cover == SyncHistoryCover::Verified,
                uncovered: match cover {
                    SyncHistoryCover::Oversize { n } => n,
                    _ => 0,
                },
                cover,
            }
        }
        Ask::BulkDelete { n } => {
            let (mut titles, counts) = facts.bulk_details();
            titles.truncate(BULK_TITLES_MAX);
            SyncAsk::BulkDelete {
                id: SyncAskId::BulkDelete,
                question,
                n: *n,
                titles,
                counts: (*n > 0 && u64::from(counts.scenes) + u64::from(counts.folders) == *n)
                    .then_some(counts),
            }
        }
        Ask::RemoteMissing { key } => SyncAsk::RemoteMissing {
            id: SyncAskId::RemoteMissing {
                key: key.as_str().to_owned(),
            },
            question,
            name: facts.display_name(key),
        },
        Ask::OlderCopy { key, present } => SyncAsk::OlderCopy {
            id: SyncAskId::OlderCopy {
                key: key.as_str().to_owned(),
            },
            question,
            name: facts.display_name(key),
            present: *present,
        },
    }
}

pub fn account_view(view: &AccountView, checkout: bool) -> SyncAccountView {
    let AccountView {
        id: _,
        login_kind,
        state,
        trial_until,
        paid_until,
        code_until,
        delete_on,
        notice,
        paused,
        limits,
        usage,
    } = view;
    SyncAccountView {
        login_kind: (*login_kind).into(),
        state: (*state).into(),
        trial_until: trial_until.as_u64(),
        paid_until: paid_until.map(|at| at.as_u64()),
        code_until: code_until.map(|at| at.as_u64()),
        delete_on: delete_on.as_u64(),
        notice: notice.as_ref().map(|notice| SyncAccountNotice {
            code: SyncNoticeCode::from(&notice.code),
            day: notice.day.clone(),
            act_by: notice.act_by.clone(),
        }),
        paused: paused
            .iter()
            .map(|pause| SyncAccountPause {
                scope: pause.scope.into(),
                until: pause.until.as_u64(),
            })
            .collect(),
        limits: SyncAccountLimits {
            storage: limits.storage,
            objects: limits.objects,
            devices: limits.devices,
            vaults: limits.vaults,
        },
        usage: SyncAccountUsage {
            bytes: usage.bytes,
            objects: usage.objects,
            devices: usage.devices,
            vaults: usage.vaults,
        },
        checkout,
    }
}

impl From<LoginKind> for SyncLoginKind {
    fn from(kind: LoginKind) -> Self {
        match kind {
            LoginKind::Username => Self::Username,
            LoginKind::Number => Self::Number,
        }
    }
}

impl From<AccountState> for SyncAccountStatus {
    fn from(state: AccountState) -> Self {
        match state {
            AccountState::Trial => Self::Trial,
            AccountState::Active => Self::Active,
            AccountState::ReadOnly => Self::ReadOnly,
            AccountState::None => Self::None,
        }
    }
}

impl From<PauseScope> for SyncPauseScope {
    fn from(scope: PauseScope) -> Self {
        match scope {
            PauseScope::Writes => Self::Writes,
            PauseScope::Reads => Self::Reads,
        }
    }
}

impl From<Platform> for SyncPlatform {
    fn from(platform: Platform) -> Self {
        match platform {
            Platform::Windows => Self::Windows,
            Platform::MacOs => Self::MacOs,
            Platform::Linux => Self::Linux,
            Platform::Android => Self::Android,
            Platform::Ios => Self::Ios,
            Platform::Web => Self::Web,
        }
    }
}

impl From<StopKind> for SyncStop {
    fn from(stop: StopKind) -> Self {
        match stop {
            StopKind::Unauthorized => Self::Unauthorized,
            StopKind::ClientTooOld => Self::ClientTooOld,
            StopKind::ReadOnly => Self::ReadOnly,
            StopKind::Held => Self::Held,
        }
    }
}

impl From<&NoticeCode> for SyncNoticeCode {
    fn from(code: &NoticeCode) -> Self {
        match code {
            NoticeCode::BreachWarning => Self::BreachWarning,
            NoticeCode::HeavyUse => Self::HeavyUse,
            NoticeCode::Held => Self::Held,
            NoticeCode::RenewalRefund => Self::RenewalRefund,
            NoticeCode::Other(code) => Self::Other { code: code.clone() },
        }
    }
}

impl From<RoundStage> for SyncStage {
    fn from(stage: RoundStage) -> Self {
        match stage {
            RoundStage::Fetch => Self::Fetch,
            RoundStage::Local => Self::Local,
            RoundStage::Execute => Self::Execute,
            RoundStage::Idle => Self::Idle,
        }
    }
}

impl From<&Pause> for SyncPause {
    fn from(pause: &Pause) -> Self {
        match pause {
            Pause::BulkDelete { keys } => Self::BulkDelete {
                n: keys.len() as u64,
            },
            Pause::FirstSync { n } => Self::FirstSync { n: *n },
            Pause::DifferentBook => Self::DifferentBook,
            Pause::NoResend { status, app } => Self::NoResend {
                status: *status,
                app: app.clone(),
            },
        }
    }
}

impl From<Home> for SyncHome {
    fn from(home: Home) -> Self {
        match home {
            Home::LogOnly => Self::LogOnly,
            Home::Row => Self::Row,
            Home::Toast => Self::Toast,
            Home::Sheet => Self::Sheet,
            Home::Pill => Self::Pill,
            Home::RowAndPill => Self::RowAndPill,
            Home::PillAndScreen => Self::PillAndScreen,
            Home::FirstSyncLine => Self::FirstSyncLine,
        }
    }
}

impl From<&RoundNotice> for SyncRoundNotice {
    fn from(notice: &RoundNotice) -> Self {
        let RoundNotice { kind, text } = notice;
        Self {
            kind: (*kind).into(),
            home: kind.home().into(),
            text: text.clone(),
        }
    }
}

impl From<RoundKind> for SyncRoundKind {
    fn from(kind: RoundKind) -> Self {
        match kind {
            RoundKind::StaleVersion => Self::StaleVersion,
            RoundKind::OldCopy => Self::OldCopy,
            RoundKind::Fetch412 => Self::Fetch412,
            RoundKind::KeyMissedFetch => Self::KeyMissedFetch,
            RoundKind::FileStaleRescan => Self::FileStaleRescan,
            RoundKind::LostWriteResend => Self::LostWriteResend,
            RoundKind::PushFailedRetry => Self::PushFailedRetry,
            RoundKind::ApplyFailedRetry => Self::ApplyFailedRetry,
            RoundKind::SealFailed => Self::SealFailed,
            RoundKind::FailedApply => Self::FailedApply,
            RoundKind::EdgePaused => Self::EdgePaused,
            RoundKind::WritesParked413 => Self::WritesParked413,
            RoundKind::ReadsParkedUpdate => Self::ReadsParkedUpdate,
            RoundKind::RelistPause => Self::RelistPause,
            RoundKind::HistoryEvidenceCapacity => Self::HistoryEvidenceCapacity,
        }
    }
}

impl From<KeyKind> for SyncKeyKind {
    fn from(kind: KeyKind) -> Self {
        match kind {
            KeyKind::HeldRewrite => Self::HeldRewrite,
            KeyKind::HeldRewriteOwn => Self::HeldRewriteOwn,
            KeyKind::BrokenLocal => Self::BrokenLocal,
            KeyKind::Unparseable => Self::Unparseable,
            KeyKind::RepairedFromVault => Self::RepairedFromVault,
            KeyKind::UnsafeName => Self::UnsafeName,
            KeyKind::CaseTwins => Self::CaseTwins,
            KeyKind::FolderMerge => Self::FolderMerge,
            KeyKind::RenamedToFree => Self::RenamedToFree,
            KeyKind::CaseFolder => Self::CaseFolder,
            KeyKind::HeldNormaliser => Self::HeldNormaliser,
            KeyKind::LockedPath => Self::LockedPath,
            KeyKind::UnreadableFile => Self::UnreadableFile,
            KeyKind::FrozenBehindHeld => Self::FrozenBehindHeld,
            KeyKind::OccupiedTarget => Self::OccupiedTarget,
            KeyKind::ClaimWaitsHeld => Self::ClaimWaitsHeld,
            KeyKind::MergeWaitsHeld => Self::MergeWaitsHeld,
            KeyKind::RenameWaitsHeld => Self::RenameWaitsHeld,
            KeyKind::Unplaced => Self::Unplaced,
            KeyKind::Deferred => Self::Deferred,
            KeyKind::Shadowed => Self::Shadowed,
            KeyKind::Unopenable => Self::Unopenable,
            KeyKind::BlobParked => Self::BlobParked,
            KeyKind::ParkedSendsNothing => Self::ParkedSendsNothing,
            KeyKind::DifferentBook => Self::DifferentBook,
            KeyKind::RemoteLostObject => Self::RemoteLostObject,
            KeyKind::KeptFileWaitsBytes => Self::KeptFileWaitsBytes,
            KeyKind::StashToKept => Self::StashToKept,
            KeyKind::EditBeatDelete => Self::EditBeatDelete,
            KeyKind::KeptOverDelete => Self::KeptOverDelete,
            KeyKind::KeptOursCopy => Self::KeptOursCopy,
            KeyKind::KeptSynced => Self::KeptSynced,
            KeyKind::KeptOldId => Self::KeptOldId,
            KeyKind::ClaimWaitsLayout => Self::ClaimWaitsLayout,
            KeyKind::RenameWaitsKey => Self::RenameWaitsKey,
            KeyKind::MergeWaitsBytes => Self::MergeWaitsBytes,
            KeyKind::MergeWaitsParked => Self::MergeWaitsParked,
            KeyKind::DeleteWaitsBehind => Self::DeleteWaitsBehind,
            KeyKind::ContradictedWaitsFetch => Self::ContradictedWaitsFetch,
            KeyKind::StashHome => Self::StashHome,
            KeyKind::PlacedAfterGrace => Self::PlacedAfterGrace,
            KeyKind::IdentJoined => Self::IdentJoined,
            KeyKind::UploadedAgain => Self::UploadedAgain,
            KeyKind::FirstSyncInfo => Self::FirstSyncInfo,
            KeyKind::OldCopy => Self::OldCopy,
            KeyKind::FirstSyncProtection => Self::FirstSyncProtection,
            KeyKind::FailedApply => Self::FailedApply,
            KeyKind::NeedsUpdate => Self::NeedsUpdate,
            KeyKind::HistoryWait => Self::HistoryWait,
            KeyKind::OlderCopy => Self::OlderCopy,
        }
    }
}

impl From<&AskId> for SyncAskId {
    fn from(id: &AskId) -> Self {
        match id {
            AskId::RemoteMissing(key) => Self::RemoteMissing {
                key: key.as_str().to_owned(),
            },
            AskId::OlderCopy(key) => Self::OlderCopy {
                key: key.as_str().to_owned(),
            },
            AskId::BulkDelete => Self::BulkDelete,
            AskId::FirstSync => Self::FirstSync,
        }
    }
}

impl From<Choice> for SyncChoice {
    fn from(choice: Choice) -> Self {
        match choice {
            Choice::Reupload => Self::Reupload,
            Choice::UploadOlder => Self::UploadOlder,
            Choice::Dismiss => Self::Dismiss,
            Choice::KeepThem => Self::KeepThem,
            Choice::DeleteThem => Self::DeleteThem,
            Choice::KeepBoth => Self::KeepBoth,
            Choice::UseSynced => Self::UseSynced,
            Choice::UseThis => Self::UseThis,
        }
    }
}

fn answers(choice: Choice, id: &AskId) -> bool {
    match choice {
        Choice::Reupload => matches!(id, AskId::RemoteMissing(_)),
        Choice::UploadOlder => matches!(id, AskId::OlderCopy(_)),
        Choice::Dismiss => matches!(id, AskId::RemoteMissing(_) | AskId::OlderCopy(_)),
        Choice::KeepThem | Choice::DeleteThem => matches!(id, AskId::BulkDelete),
        Choice::KeepBoth | Choice::UseSynced | Choice::UseThis => matches!(id, AskId::FirstSync),
    }
}

pub enum Answer {
    Engine(AskId, Choice),
    Join,
    LeaveOff,
}

pub fn answer(id: &SyncAskId, choice: SyncChoice) -> Result<Answer, Error> {
    let engine_choice = match choice {
        SyncChoice::Reupload => Choice::Reupload,
        SyncChoice::UploadOlder => Choice::UploadOlder,
        SyncChoice::Dismiss => Choice::Dismiss,
        SyncChoice::KeepThem => Choice::KeepThem,
        SyncChoice::DeleteThem => Choice::DeleteThem,
        SyncChoice::KeepBoth => Choice::KeepBoth,
        SyncChoice::UseSynced => Choice::UseSynced,
        SyncChoice::UseThis => Choice::UseThis,
        SyncChoice::Join | SyncChoice::Cancel => {
            return match (id, choice) {
                (SyncAskId::JoinExisting { .. }, SyncChoice::Join) => Ok(Answer::Join),
                (SyncAskId::JoinExisting { .. }, SyncChoice::Cancel) => Ok(Answer::LeaveOff),
                _ => Err(Error::Invalid(
                    "join and cancel answer only the join question".into(),
                )),
            };
        }
    };
    let engine_id = match id {
        SyncAskId::FirstSync => AskId::FirstSync,
        SyncAskId::BulkDelete => AskId::BulkDelete,
        SyncAskId::RemoteMissing { key } => AskId::RemoteMissing(
            Key::parse(key).ok_or_else(|| Error::Invalid("not a sync key".into()))?,
        ),
        SyncAskId::OlderCopy { key } => AskId::OlderCopy(
            Key::parse(key).ok_or_else(|| Error::Invalid("not a sync key".into()))?,
        ),
        SyncAskId::JoinExisting { .. } => {
            return Err(Error::Invalid(
                "the join question takes join or cancel".into(),
            ));
        }
    };
    if !answers(engine_choice, &engine_id) {
        return Err(Error::Invalid(
            "that choice does not answer this question".into(),
        ));
    }
    Ok(Answer::Engine(engine_id, engine_choice))
}

pub fn hint(hint: &SyncHint, path_of: impl FnOnce(&str) -> Option<String>) -> Option<Hint> {
    match hint {
        SyncHint::SceneSwitch { node_id } => path_of(node_id).map(Hint::SceneSwitch),
        SyncHint::Hidden => Some(Hint::Hidden),
        SyncHint::Close => Some(Hint::Close),
        SyncHint::Open => Some(Hint::Open),
        SyncHint::Online => None,
    }
}

pub fn page_hint(hint: &Hint, node_of: impl FnOnce(&str) -> Option<String>) -> Option<SyncHint> {
    match hint {
        Hint::SceneSwitch(path) => node_of(path).map(|node_id| SyncHint::SceneSwitch { node_id }),
        Hint::Hidden => Some(SyncHint::Hidden),
        Hint::Close => Some(SyncHint::Close),
        Hint::Open => Some(SyncHint::Open),
        Hint::Retry => None,
    }
}

#[cfg(test)]
#[path = "snapshot_tests.rs"]
mod tests;
