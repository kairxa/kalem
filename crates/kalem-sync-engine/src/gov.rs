mod account;

mod admission;

mod calendar;

mod hold;

mod outcomes;

mod receipts;
mod session;
pub(crate) use hold::{hold_end, standing};
pub use receipts::{AccountReceipt, AccountStamp, ReceiptScope};
pub use session::SessionId;

use std::sync::{Arc, Mutex, MutexGuard};

use crate::hosted::account::{AccountState, AccountView, NoticeCode, PauseScope};
use crate::hosted::{BudgetScope, QuotaKind, StopKind};
use crate::model::{Class, Lane, Millis, WallMillis, WallSample};
use crate::remote::{BudgetWait, Fault, RemoteOp, Reply};

pub const BACKOFF_MIN_MS: u64 = 2_000;
pub const BACKOFF_MAX_MS: u64 = 3_600_000;
pub const RETRY_TAP_MS: u64 = 60_000;
pub const EDGE_MIN_MS: u64 = 60_000;
pub const EDGE_MAX_MS: u64 = 1_800_000;
pub const PACE_TOTAL_PER_SEC: u64 = 8;
pub const PACE_WRITES_PER_SEC: u64 = 4;
pub const PACE_BURST: u64 = 300;
pub const DAY_BUDGET: u64 = 20_000;
pub const DAY_MS: u64 = 86_400_000;
pub const LARGE_UPLOAD_BYTES: u64 = 2_097_152;
pub const BULK_PER_OBJECT: u64 = 3;
pub const BULK_BASE: u64 = 1_000;
const MIN_DOWNLOAD_BUDGET: u64 = 300_000_000;
const MAX_LIVE_OBJECT: u64 = 200_114_413;
pub(crate) const LIVE_METADATA_MARGIN: u64 = 8 * 1024;
pub const NEAR_CAP_MARGIN_BYTES: u64 = 5_000_000;

#[derive(Clone, Copy, Debug)]
struct DownloadHeadroom {
    until: u64,
    remaining: u64,
    day: Option<u64>,
    baseline: u64,
    budget_floor: u64,
    margin: u64,
    exhausted: bool,
}

impl DownloadHeadroom {
    fn at(mut self, now: u64, server_at: WallMillis) -> Self {
        if self.exhausted && now < self.until {
            return self;
        }
        if self.exhausted || self.day != Some(calendar::download_day(server_at)) {
            self.remaining = self.budget_floor;
            self.day = None;
            self.baseline = 0;
            self.exhausted = false;
        }
        self.until = now.saturating_add(DAY_MS - server_at.unix_ms() % DAY_MS);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Success {
        lane: Lane,
    },
    JsonError {
        lane: Lane,
        retry_after: Option<u64>,
    },
    Edge,
    Network {
        lane: Lane,
    },
    UnusableResponse,
    Neutral {
        lane: Lane,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ClassState {
    failures: u32,
    until: Option<u64>,
    server_until: Option<u64>,
    credit: bool,
    early_retry: Option<EarlyRetry>,
    last_early_retry: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EarlyRetry {
    Ready,
    Cancelled,
}

impl ClassState {
    fn network_waiting(&self, now: u64) -> bool {
        self.until.is_some_and(|until| until > now)
            && self.server_until.is_none_or(|until| until <= now)
    }

    fn early_retry_active(&self, now: u64) -> bool {
        self.early_retry == Some(EarlyRetry::Ready)
            && self.network_waiting(now)
            && self
                .last_early_retry
                .is_some_and(|at| now < at.saturating_add(RETRY_TAP_MS))
    }

    fn finish_early_retry(&mut self, now: u64) {
        if self.early_retry.take().is_some() {
            self.last_early_retry = self.last_early_retry.max(Some(now));
        }
    }

    fn cancel_early_retry(&mut self) {
        if self.early_retry.is_some() {
            self.early_retry = Some(EarlyRetry::Cancelled);
        }
    }

    fn reset(&mut self) {
        *self = Self {
            last_early_retry: self.last_early_retry,
            ..Self::default()
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountOutcome {
    Success,
    JsonError {
        retry_after: Option<u64>,
    },
    DownloadBudget {
        wait: BudgetWait,
        retry_after: Option<u64>,
    },
    Quota(QuotaKind),
    Edge,
    Network,
    UnusableResponse,
    Neutral,
    Stop(StopKind),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Policy {
    #[default]
    E2,
    Hosted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountCall {
    Meta,
    Token,
    Open,
    Poll,
    VaultCreate,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct StopSet(u8);

impl StopSet {
    const UNAUTHORIZED: u8 = 1;
    const CLIENT_TOO_OLD: u8 = 2;
    const READ_ONLY: u8 = 4;
    const HELD: u8 = 8;

    fn bit(kind: StopKind) -> u8 {
        match kind {
            StopKind::Unauthorized => Self::UNAUTHORIZED,
            StopKind::ClientTooOld => Self::CLIENT_TOO_OLD,
            StopKind::ReadOnly => Self::READ_ONLY,
            StopKind::Held => Self::HELD,
        }
    }

    fn contains(self, kind: StopKind) -> bool {
        self.0 & Self::bit(kind) != 0
    }

    fn set(&mut self, kind: StopKind) {
        self.0 |= Self::bit(kind);
    }

    fn clear(&mut self, kind: StopKind) {
        self.0 &= !Self::bit(kind);
    }
}

#[derive(Clone, Debug)]
pub struct Governor {
    reads: ClassState,
    writes: ClassState,
    account: ClassState,
    last_tap: Option<u64>,
    policy: Policy,
    stops: StopSet,
    edge_failures: u32,
    edge_until: [Option<u64>; 3],
    budget_until: [Option<Millis>; 3],
    budget_fallbacks: [u32; 3],
    quota_storage: bool,
    quota_objects: bool,
    near_cap: bool,
    pace_milli: [u64; 2],
    pace_at: Option<u64>,
    day: Option<u64>,
    day_used: u64,
    day_allowance: u64,
    reserved: Option<(u64, u64)>,
    reserve_until: Option<Millis>,
    reserve_delay: u64,
    download_headroom: DownloadHeadroom,
    server: Option<WallSample>,
    wall: Option<WallSample>,
    account_order: account::AccountOrder,
    receipts: ReceiptScope,
    session: SessionId,
    trace: Option<fn(std::fmt::Arguments<'_>)>,
}

impl Default for Governor {
    fn default() -> Self {
        Self {
            reads: ClassState::default(),
            writes: ClassState::default(),
            account: ClassState::default(),
            last_tap: None,
            policy: Policy::E2,
            stops: StopSet::default(),
            edge_failures: 0,
            edge_until: [None, None, None],
            budget_until: [None, None, None],
            budget_fallbacks: [0, 0, 0],
            quota_storage: false,
            quota_objects: false,
            near_cap: false,
            pace_milli: [PACE_BURST * 1_000, PACE_BURST * 1_000],
            pace_at: None,
            day: None,
            day_used: 0,
            day_allowance: DAY_BUDGET,
            reserved: None,
            reserve_until: None,
            reserve_delay: 0,
            server: None,
            wall: None,
            account_order: account::AccountOrder::default(),
            receipts: ReceiptScope::default(),
            session: SessionId::default(),
            download_headroom: DownloadHeadroom {
                until: 0,
                remaining: MIN_DOWNLOAD_BUDGET,
                day: None,
                baseline: 0,
                budget_floor: MIN_DOWNLOAD_BUDGET,
                margin: MAX_LIVE_OBJECT + LIVE_METADATA_MARGIN,
                exhausted: false,
            },
            trace: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SharedGovernor {
    inner: Arc<Mutex<Governor>>,
    receipts: ReceiptScope,
    session: SessionId,
}

impl Default for SharedGovernor {
    fn default() -> Self {
        Self::with_policy(Policy::E2)
    }
}

impl SharedGovernor {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_policy(policy: Policy) -> Self {
        let mut governor = Governor::with_policy(policy);
        governor.session = SessionId::next();
        Self {
            receipts: governor.receipts.clone(),
            session: governor.session,
            inner: Arc::new(Mutex::new(governor)),
        }
    }

    pub fn receipts(&self) -> &ReceiptScope {
        &self.receipts
    }

    #[must_use]
    pub fn with_trace(self, trace: fn(std::fmt::Arguments<'_>)) -> Self {
        self.lock().trace = Some(trace);
        self
    }

    #[must_use]
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    pub fn lock(&self) -> MutexGuard<'_, Governor> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Governor {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_policy(policy: Policy) -> Self {
        Self {
            policy,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn policy(&self) -> Policy {
        self.policy
    }

    fn state(&self, lane: Lane) -> &ClassState {
        match lane {
            Lane::Reads => &self.reads,
            Lane::Writes => &self.writes,
        }
    }

    fn state_mut(&mut self, lane: Lane) -> &mut ClassState {
        match lane {
            Lane::Reads => &mut self.reads,
            Lane::Writes => &mut self.writes,
        }
    }

    fn edge_index(lane: Option<Lane>) -> usize {
        match lane {
            Some(Lane::Reads) => 0,
            Some(Lane::Writes) => 1,
            None => 2,
        }
    }

    fn budget_index(scope: BudgetScope) -> Option<usize> {
        match scope {
            BudgetScope::Reads | BudgetScope::Download => Some(0),
            BudgetScope::Writes => Some(1),
            BudgetScope::Large => Some(2),
            BudgetScope::File => None,
        }
    }

    fn lane_budget_index(lane: Lane) -> usize {
        match lane {
            Lane::Reads => 0,
            Lane::Writes => 1,
        }
    }

    #[must_use]
    pub fn budget_paces(scope: BudgetScope, lane: Lane) -> bool {
        Self::budget_index(scope) == Some(Self::lane_budget_index(lane))
    }

    fn stop_refuses_lane(&self, lane: Lane) -> bool {
        self.stops.contains(StopKind::ClientTooOld)
            || self.stops.contains(StopKind::Unauthorized)
            || (lane == Lane::Writes
                && (self.stops.contains(StopKind::ReadOnly) || self.stops.contains(StopKind::Held)))
    }

    fn stop_refuses_account(&self, call: AccountCall) -> bool {
        if self.stops.contains(StopKind::ClientTooOld) && call != AccountCall::Meta {
            return true;
        }
        if self.stops.contains(StopKind::Unauthorized)
            && matches!(
                call,
                AccountCall::Token | AccountCall::Poll | AccountCall::VaultCreate
            )
        {
            return true;
        }
        if call == AccountCall::VaultCreate
            && (self.stops.contains(StopKind::ReadOnly) || self.stops.contains(StopKind::Held))
        {
            return true;
        }
        false
    }

    fn roll_request_day(&mut self, now: Millis) {
        let today = self.request_day(now);
        if self.day.is_none_or(|day| today > day) {
            self.day = Some(today);
            self.day_used = 0;
            self.day_allowance = DAY_BUDGET;
        }
    }

    fn day_count(&self, now: u64) -> (u64, u64) {
        if self.day == Some(self.request_day(Millis::from_u64(now))) {
            (self.day_used, self.day_allowance)
        } else {
            (0, DAY_BUDGET)
        }
    }

    fn day_admits(&self, now: u64) -> bool {
        let (used, allowance) = self.day_count(now);
        if used >= allowance {
            return false;
        }
        self.reserve_admits(now, used)
    }

    fn reserve_admits(&self, now: u64, used: u64) -> bool {
        self.reserved.is_none_or(|(day, reserved)| {
            day != self.request_day(Millis::from_u64(now)) || used < reserved
        })
    }

    #[must_use]
    pub(crate) fn history_read_wait(&self, now: Millis, bytes: u64) -> Option<Millis> {
        let at = now.as_u64();
        if self.policy != Policy::Hosted {
            return None;
        }
        let (used, _) = self.day_count(at);
        if used >= DAY_BUDGET - BULK_BASE {
            return Some(self.request_midnight_due(now));
        }
        let headroom = self.download_headroom_at(now);
        (bytes.saturating_add(headroom.margin) > headroom.remaining)
            .then(|| Millis::from_u64(headroom.until))
    }

    pub fn set_stop(&mut self, kind: StopKind) {
        self.stops.set(kind);
    }

    pub fn clear_stop(&mut self, kind: StopKind) {
        self.stops.clear(kind);
        self.account_order.clear_stop(kind);
    }

    #[must_use]
    pub fn stopped(&self) -> Option<StopKind> {
        [
            StopKind::ClientTooOld,
            StopKind::Unauthorized,
            StopKind::Held,
            StopKind::ReadOnly,
        ]
        .into_iter()
        .find(|kind| self.stops.contains(*kind))
    }

    pub fn add_day_allowance(&mut self, now: Millis, objects: u64) {
        if self.policy != Policy::Hosted {
            return;
        }
        self.roll_request_day(now);
        self.day_allowance = self
            .day_allowance
            .saturating_add(objects.saturating_mul(BULK_PER_OBJECT))
            .saturating_add(BULK_BASE);
    }

    pub fn set_reserved(&mut self, day: u64, reserved: u64) {
        self.reserved = Some((day, reserved));
        self.reserve_until = None;
        self.reserve_delay = 0;
    }

    pub fn note_reserve_failed(&mut self, now: Millis, day: u64, bound: u64) {
        if self
            .reserved
            .is_none_or(|(reserved_day, _)| reserved_day != day)
        {
            self.reserve_delay = 0;
        }
        self.reserved = Some((day, bound));
        self.reserve_delay = (2 * self.reserve_delay).clamp(2_000, 600_000);
        let until = now
            .as_u64()
            .saturating_add(self.reserve_delay)
            .min(self.request_midnight_due(now).as_u64());
        self.reserve_until = Some(Millis::from_u64(until));
    }

    pub fn resume_day(&mut self, now: Millis, utc_day: u64, used: u64) {
        if utc_day < self.request_day(now) {
            return;
        }
        if self.day == Some(utc_day) {
            self.day_used = self.day_used.max(used);
        } else {
            self.day = Some(utc_day);
            self.day_used = used;
            self.day_allowance = DAY_BUDGET;
        }
    }

    #[must_use]
    pub fn day_used(&self, now: Millis) -> u64 {
        self.day_count(now.as_u64()).0
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn set_day_used(&mut self, now: Millis, used: u64) {
        let (_, allowance) = self.day_count(now.as_u64());
        self.day = Some(self.request_day(now));
        self.day_allowance = allowance;
        self.day_used = used;
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn day_allowance(&self, now: Millis) -> u64 {
        self.day_count(now.as_u64()).1
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn sim_retry_credit(&self, lane: Lane) -> bool {
        self.state(lane).credit
    }

    #[cfg(feature = "sim")]
    #[doc(hidden)]
    #[must_use]
    pub fn transport_budgets_for_test(&self, now: Millis) -> (u64, u64) {
        (
            self.pace_refilled(now.as_u64())[0],
            self.download_headroom_at(now).remaining,
        )
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn sim_budget_until(&self, now: Millis) -> Option<Millis> {
        (0..3).filter_map(|i| self.budget_end(i, now)).max()
    }

    #[must_use]
    pub fn day_paused(&self, now: Millis) -> bool {
        self.policy == Policy::Hosted && !self.day_admits(now.as_u64())
    }

    #[must_use]
    pub fn day_spent(&self, now: Millis) -> bool {
        if self.policy != Policy::Hosted {
            return false;
        }
        let (used, allowance) = self.day_count(now.as_u64());
        used >= allowance
    }

    #[must_use]
    pub fn records_stop(fault: &Fault) -> bool {
        match fault {
            Fault::Stop(_) | Fault::Quota(QuotaKind::Storage | QuotaKind::Objects) => true,
            Fault::Quota(QuotaKind::Vaults) => false,
            _ => false,
        }
    }

    #[must_use]
    pub fn quota_holds(&self) -> bool {
        self.quota_storage || self.quota_objects
    }

    #[must_use]
    pub fn near_cap(&self) -> bool {
        self.near_cap
    }

    pub fn network_restored(&mut self, now: Millis) -> bool {
        let at = now.as_u64();
        let mut granted = false;
        for (lane, name) in [(Lane::Reads, "reads"), (Lane::Writes, "writes")] {
            let state = self.state(lane);
            let refusal = if self.stop_refuses_lane(lane) {
                Some("stop")
            } else if let Some(reason) = self.timed_pause_reason(at, lane) {
                Some(reason)
            } else if state.server_until.is_some_and(|until| until > at) {
                Some("server wait")
            } else if !state.network_waiting(at) {
                Some("no network wait")
            } else if state
                .last_early_retry
                .is_some_and(|last| at < last.saturating_add(RETRY_TAP_MS))
            {
                Some("cooldown")
            } else {
                let state = self.state_mut(lane);
                state.early_retry = Some(EarlyRetry::Ready);
                state.last_early_retry = Some(at);
                granted = true;
                None
            };
            if let Some(trace) = self.trace {
                match refusal {
                    Some(reason) => trace(format_args!(
                        "early retry lane={name} refused reason={reason}"
                    )),
                    None => trace(format_args!(
                        "early retry lane={name} granted reason=network wait"
                    )),
                }
            }
        }
        granted
    }

    pub fn retry(&mut self, now: Millis) -> bool {
        let at = now.as_u64();
        if self
            .last_tap
            .is_some_and(|last| at < last.saturating_add(RETRY_TAP_MS))
        {
            return false;
        }
        self.last_tap = Some(at);
        self.reserve_until = None;
        self.reads.credit = true;
        self.writes.credit = true;
        self.account.credit = true;
        self.quota_storage = false;
        self.quota_objects = false;
        self.near_cap = false;
        self.account_order.clear_quotas();
        self.roll_request_day(now);
        if self.day_used >= self.day_allowance {
            self.day_allowance = self.day_used.saturating_add(DAY_BUDGET);
        }
        true
    }
}

#[cfg(test)]
mod tests;
