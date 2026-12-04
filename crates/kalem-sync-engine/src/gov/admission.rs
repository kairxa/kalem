use super::*;

impl Governor {
    #[must_use]
    pub fn reserve_until(&self, now: Millis) -> Option<Millis> {
        if self
            .reserved
            .is_some_and(|(day, _)| day == self.request_day(now))
        {
            self.reserve_until
        } else {
            None
        }
    }

    pub(super) fn day_wait(&self, now: Millis) -> Option<u64> {
        let midnight = self.request_midnight_due(now).as_u64();
        if self.day_spent(now) {
            return Some(midnight);
        }
        let at = now.as_u64();
        (!self.reserve_admits(at, self.day_used(now))).then(|| {
            self.reserve_until(now)
                .map_or(at, |until| until.as_u64())
                .min(midnight)
                .max(at)
        })
    }

    pub(super) fn pace_refilled(&self, now: u64) -> [u64; 2] {
        let elapsed = self.pace_at.map_or(0, |at| now.saturating_sub(at));
        let cap = PACE_BURST * 1_000;
        [
            (self.pace_milli[0] + elapsed * PACE_TOTAL_PER_SEC).min(cap),
            (self.pace_milli[1] + elapsed * PACE_WRITES_PER_SEC).min(cap),
        ]
    }

    fn pace_admits(&self, now: u64, lane: Lane) -> bool {
        let pace = self.pace_refilled(now);
        if pace[0] < 1_000 {
            return false;
        }
        lane == Lane::Reads || pace[1] >= 1_000
    }

    fn pace_wait(&self, now: u64, lane: Lane) -> Option<u64> {
        let pace = self.pace_refilled(now);
        let mut wait = None;
        if pace[0] < 1_000 {
            let miss = 1_000 - pace[0];
            let ms = miss.div_ceil(PACE_TOTAL_PER_SEC);
            wait = Some(now.saturating_add(ms));
        }
        if lane == Lane::Writes && pace[1] < 1_000 {
            let miss = 1_000 - pace[1];
            let ms = miss.div_ceil(PACE_WRITES_PER_SEC);
            let at = now.saturating_add(ms);
            wait = Some(wait.map_or(at, |best: u64| best.max(at)));
        }
        wait
    }

    #[must_use]
    pub fn admits(&self, now: Millis, lane: Lane) -> bool {
        if self.stop_refuses_lane(lane) {
            return false;
        }
        self.admits_timed(now, lane)
    }

    fn admits_timed(&self, now: Millis, lane: Lane) -> bool {
        let at = now.as_u64();
        let state = self.state(lane);
        let backed_off =
            state.until.is_some_and(|until| until > at) && !state.early_retry_active(at);
        (self.policy != Policy::Hosted || self.reserve_admits(at, self.day_used(now)))
            && ((!backed_off && self.timed_pause_reason(at, lane).is_none()) || state.credit)
    }

    pub(super) fn timed_pause_reason(&self, at: u64, lane: Lane) -> Option<&'static str> {
        if self.edge_until[Self::edge_index(Some(lane))].is_some_and(|until| until > at) {
            return Some("edge wait");
        }
        if self.lane_budget_end(Millis::from_u64(at), lane).is_some() {
            return Some("budget wait");
        }
        if self.policy == Policy::Hosted {
            if !self.pace_admits(at, lane) {
                return Some("pace wait");
            }
            if !self.day_admits(at) {
                return Some("day wait");
            }
        }
        None
    }

    #[must_use]
    pub fn admits_abort(&self, now: Millis) -> bool {
        !self.stop_refuses_abort() && self.admits_timed(now, Lane::Writes)
    }

    fn stop_refuses_abort(&self) -> bool {
        self.stops.contains(StopKind::ClientTooOld) || self.stops.contains(StopKind::Unauthorized)
    }

    #[must_use]
    pub fn wait_until_abort(&self, now: Millis) -> Option<Millis> {
        if self.stop_refuses_abort() {
            return None;
        }
        self.wait_until_timed(now, Lane::Writes)
    }

    #[must_use]
    pub fn budget_hold(&self, now: Millis, lane: Lane, declared: u64) -> Option<Millis> {
        if self.state(lane).credit {
            return None;
        }
        let large = (declared > LARGE_UPLOAD_BYTES)
            .then(|| Self::budget_index(BudgetScope::Large).and_then(|i| self.budget_end(i, now)))
            .flatten();
        self.lane_budget_end(now, lane).max(large)
    }

    fn lane_budget_end(&self, now: Millis, lane: Lane) -> Option<Millis> {
        self.budget_end(Self::lane_budget_index(lane), now)
    }

    pub(super) fn near_cap_used(bytes: u64, storage: u64) -> bool {
        let margin = NEAR_CAP_MARGIN_BYTES.max(storage / 20);
        bytes >= storage.saturating_sub(margin)
    }

    #[must_use]
    pub fn quota_admits(
        &self,
        class: Class,
        adds_bytes: bool,
        create: bool,
        tombstone: bool,
    ) -> bool {
        if tombstone {
            return true;
        }
        if self.quota_objects && create {
            return false;
        }
        if self.quota_storage && adds_bytes {
            return false;
        }
        if self.near_cap && adds_bytes && class != Class::C0 {
            return false;
        }
        true
    }

    #[must_use]
    pub fn wait_until(&self, now: Millis, lane: Lane) -> Option<Millis> {
        if self.stop_refuses_lane(lane) {
            return None;
        }
        self.wait_until_timed(now, lane)
    }

    fn wait_until_timed(&self, now: Millis, lane: Lane) -> Option<Millis> {
        let at = now.as_u64();
        let mut wait: Option<u64> = None;
        let mut take = |until: Option<u64>| {
            if let Some(end) = until
                && end > at
            {
                wait = Some(wait.map_or(end, |best: u64| best.max(end)));
            }
        };
        let state = self.state(lane);
        if !state.early_retry_active(at) {
            take(state.until);
        }
        take(self.edge_until[Self::edge_index(Some(lane))]);
        take(self.lane_budget_end(now, lane).map(|end| end.as_u64()));
        let day = if self.policy == Policy::Hosted {
            if !self.pace_admits(at, lane) {
                take(self.pace_wait(at, lane));
            }
            self.day_wait(now)
        } else {
            None
        };
        take(day);
        wait.or(day).map(Millis::from_u64)
    }

    #[must_use]
    pub fn admits_account(&self, now: Millis, call: AccountCall) -> bool {
        if self.stop_refuses_account(call) {
            return false;
        }
        let at = now.as_u64();
        let backed_off = self.account.until.is_some_and(|until| until > at);
        let edge_paused = self.edge_until[Self::edge_index(None)].is_some_and(|until| until > at);
        let mut held = backed_off || edge_paused;
        if self.policy == Policy::Hosted {
            let pace = self.pace_refilled(at);
            held = held || pace[0] < 1_000;
            if call == AccountCall::Poll {
                if !self.reserve_admits(at, self.day_used(now)) {
                    return false;
                }
                held = held || self.day_spent(now);
            }
        }
        !held || self.account.credit
    }

    #[must_use]
    pub fn account_pace_only(&self, now: Millis, call: AccountCall) -> bool {
        let at = now.as_u64();
        matches!(call, AccountCall::Token | AccountCall::VaultCreate)
            && self.policy == Policy::Hosted
            && !self.stop_refuses_account(call)
            && !self.day_spent(now)
            && self.account.until.is_none_or(|until| until <= at)
            && self.edge_until[Self::edge_index(None)].is_none_or(|until| until <= at)
            && self.pace_wait(at, Lane::Reads).is_some()
    }

    #[must_use]
    pub fn wait_until_account(&self, now: Millis, call: AccountCall) -> Option<Millis> {
        if self.stop_refuses_account(call) {
            return None;
        }
        let at = now.as_u64();
        let mut wait: Option<u64> = None;
        let mut take = |until: Option<u64>| {
            if let Some(end) = until
                && end > at
            {
                wait = Some(wait.map_or(end, |best: u64| best.max(end)));
            }
        };
        take(self.account.until);
        take(self.edge_until[Self::edge_index(None)]);
        if self.policy == Policy::Hosted {
            let pace = self.pace_refilled(at);
            if pace[0] < 1_000 {
                let miss = 1_000 - pace[0];
                take(Some(at.saturating_add(miss.div_ceil(PACE_TOTAL_PER_SEC))));
            }
        }
        let day = (self.policy == Policy::Hosted && call == AccountCall::Poll)
            .then(|| self.day_wait(now))
            .flatten();
        take(day);
        wait.or(day).map(Millis::from_u64)
    }
}
