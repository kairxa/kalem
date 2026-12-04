use super::*;

impl Engine {
    #[must_use]
    pub fn history_interval(&self) -> Option<u64> {
        self.history_write.grant
    }

    #[cfg(any(test, feature = "sim"))]
    #[must_use]
    pub fn history_cut_uncovered(&self) -> bool {
        self.history_write
            .cut
            .as_ref()
            .is_some_and(|cut| !cut.covers(&self.state.history.floors))
    }

    #[cfg(any(test, feature = "sim"))]
    #[must_use]
    pub fn history_waits_on_unproven_read(&self) -> bool {
        self.history_read_waiting()
    }

    #[cfg(any(test, feature = "sim"))]
    #[must_use]
    pub fn history_read_key(&self) -> Option<&Key> {
        self.history_write.verify.as_ref()
    }

    pub(super) fn history_cut_needs_anchor(&self, now: Millis) -> bool {
        self.history_write
            .cut
            .as_ref()
            .is_some_and(|cut| self.history_anchor_needed(cut, now))
    }

    pub(super) fn history_vouch_wake(&self, now: Millis, gov: &Governor) -> Option<Option<Millis>> {
        if self.history_exact_key().is_some() {
            return None;
        }
        if self.history_cut_needs_anchor(now) {
            let reads = gov
                .admits(now, Lane::Reads)
                .then_some(now)
                .or_else(|| gov.wait_until(now, Lane::Reads));
            return Some(reads.map(|at| self.page_retry_after.map_or(at, |retry| retry.max(at))));
        }
        self.vouch_stale().then_some(Some(now))
    }

    pub fn history_confirmed_oid(&self, interval: u64) -> Option<&str> {
        let confirmed = self.state.history.published.as_ref()?;
        (!self.live_save_owed && confirmed.interval == interval).then_some(confirmed.oid.as_str())
    }

    pub fn history_confirmed_count(&self) -> u64 {
        self.state
            .history
            .published
            .as_ref()
            .map_or(0, |value| value.count)
    }

    pub fn can_restart_history(&self) -> bool {
        self.history_write.grant.is_some()
            && self.history_wait() == Some(HistoryWait::Damaged)
            && !self.history_authority_held()
            && !self.history_repair_active()
            && !self.clock_exhausted()
            && !self.history_inventory_full()
            && self.history_write.hold.is_none()
            && self.history_write.reserve_until.is_none()
            && (self.own_head_damaged() || self.state.history.exact_gaps.is_empty())
    }

    pub fn history_pending_oid(&self) -> Option<&str> {
        Some(self.history_intent()?.oid.as_str())
    }

    pub(super) fn history_intent(&self) -> Option<&HistoryIntent> {
        self.history_slot()
            .filter(|intent| Some(intent.interval) == self.history_write.grant)
    }

    pub(super) fn history_slot(&self) -> Option<&HistoryIntent> {
        self.history_write.grant?;
        self.state.history.outbox.as_ref().filter(|intent| {
            intent.vault == self.keys.rpid && intent.meta.key.device() == &self.state.device
        })
    }

    pub(super) fn own_history_tip(&self) -> Option<HistoryRef> {
        self.state.history.rows.iter().rev().find_map(|(key, row)| {
            (key.device() == &self.state.device).then(|| (key.clone(), row.version.clone()))
        })
    }

    pub(in crate::engine) fn own_tip_needs_open(&self) -> bool {
        self.history_write.grant.is_some()
            && self.own_history_tip().is_some_and(|(key, version)| {
                self.history_write
                    .previous
                    .as_ref()
                    .is_none_or(|(accepted, cut)| cut.meta().key != key || *accepted != version)
            })
    }

    pub(super) fn history_inventory_full(&self) -> bool {
        self.state.history.rows.len() >= crate::state::ROW_LIMIT
    }

    pub(super) fn history_ready(&self, now: Millis) -> bool {
        self.history_cut_ready(now)
            && !self.history_inventory_full()
            && self.history_write.hold.is_none()
            && (self.history_ordinary_ready() || self.repair_source_ok())
    }

    pub(super) fn history_ordinary_ready(&self) -> bool {
        !self.history_plan_blocked()
            && !self.own_tip_needs_open()
            && (self.history_hold().is_none()
                || (self.history_damaged_only()
                    && !self.own_head_damaged()
                    && self.state.history.exact_gaps.is_empty()))
    }

    pub fn can_stage_history(&self, now: Millis) -> bool {
        self.history_write.grant.is_some()
            && self.history_slot_available()
            && !self.live_save_owed
            && self.history_ready(now)
    }
}
