use super::*;

#[derive(Clone, Default)]
pub(super) struct AccountOrder {
    latest: Option<(AccountStamp, AccountView)>,
    usage_stamp: Option<AccountStamp>,
    pub(super) server: Option<AccountStamp>,
    pub(super) quota_storage: Option<AccountStamp>,
    pub(super) quota_objects: Option<AccountStamp>,
    quota_release: Option<AccountStamp>,
    pub(super) read_only: Option<AccountStamp>,
    pub(super) held: Option<AccountStamp>,
    pub(super) download_exhausted: Option<AccountStamp>,
}

impl std::fmt::Debug for AccountOrder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AccountOrder")
            .field("adopted", &self.latest.as_ref().map(|(stamp, _)| stamp))
            .finish_non_exhaustive()
    }
}

impl AccountOrder {
    pub(super) fn note_stop(&mut self, stamp: AccountStamp, kind: StopKind) {
        match kind {
            StopKind::ReadOnly => self.read_only = self.read_only.max(Some(stamp)),
            StopKind::Held => self.held = self.held.max(Some(stamp)),
            StopKind::Unauthorized | StopKind::ClientTooOld => {}
        }
    }

    pub(super) fn clear_stop(&mut self, kind: StopKind) {
        match kind {
            StopKind::ReadOnly => self.read_only = None,
            StopKind::Held => self.held = None,
            StopKind::Unauthorized | StopKind::ClientTooOld => {}
        }
    }

    pub(super) fn clear_quotas(&mut self) {
        self.quota_storage = None;
        self.quota_objects = None;
    }
}

impl Governor {
    #[must_use]
    pub fn account_stamp(&self) -> Option<AccountStamp> {
        self.latest_account().map(|(stamp, _)| stamp)
    }

    #[must_use]
    pub fn account_usage_stamp(&self) -> Option<AccountStamp> {
        self.account_order.usage_stamp
    }

    pub fn latest_account(&self) -> Option<(AccountStamp, &AccountView)> {
        self.account_order
            .latest
            .as_ref()
            .map(|(stamp, view)| (*stamp, view))
    }

    pub(super) fn newer_account_shows(
        &self,
        stamp: AccountStamp,
        shows: impl FnOnce(&AccountView) -> bool,
    ) -> bool {
        self.latest_account()
            .is_some_and(|(latest, view)| latest > stamp && shows(view))
    }

    pub(super) fn newer_usage_shows(
        &self,
        stamp: AccountStamp,
        shows: impl FnOnce(&AccountView) -> bool,
    ) -> bool {
        self.account_order
            .usage_stamp
            .is_some_and(|usage| usage > stamp)
            && self.latest_account().is_some_and(|(_, view)| shows(view))
    }

    pub fn note_stop_stamped(&mut self, stamp: AccountStamp, kind: StopKind) {
        let superseded = self.newer_account_shows(stamp, |view| match kind {
            StopKind::ReadOnly => matches!(view.state, AccountState::Trial | AccountState::Active),
            StopKind::Held => {
                !matches!(&view.notice, Some(notice) if notice.code == NoticeCode::Held)
            }
            StopKind::Unauthorized | StopKind::ClientTooOld => false,
        });
        if !superseded {
            self.stops.set(kind);
            self.account_order.note_stop(stamp, kind);
        }
    }

    pub(super) fn note_quota_stamped(&mut self, stamp: AccountStamp, kind: QuotaKind) {
        if self
            .account_order
            .quota_release
            .is_some_and(|delete| delete > stamp)
        {
            return;
        }
        match kind {
            QuotaKind::Storage
                if !self.newer_usage_shows(stamp, |view| {
                    !Self::near_cap_used(view.usage.bytes, view.limits.storage)
                }) =>
            {
                self.quota_storage = true;
                self.account_order.quota_storage =
                    self.account_order.quota_storage.max(Some(stamp));
            }
            QuotaKind::Objects
                if !self
                    .newer_usage_shows(stamp, |view| view.usage.objects < view.limits.objects) =>
            {
                self.quota_objects = true;
                self.account_order.quota_objects =
                    self.account_order.quota_objects.max(Some(stamp));
            }
            QuotaKind::Storage | QuotaKind::Objects | QuotaKind::Vaults => {}
        }
    }

    pub fn note_quota_delete(&mut self, now: Millis, receipt: Option<AccountStamp>) {
        let stamp = receipt.unwrap_or_else(|| self.receipts.stamp(|| now));
        self.account_order.quota_release = self.account_order.quota_release.max(Some(stamp));
        if self
            .account_order
            .quota_storage
            .is_none_or(|held| stamp > held)
        {
            self.quota_storage = false;
            self.account_order.quota_storage = None;
        }
        if self
            .account_order
            .quota_objects
            .is_none_or(|held| stamp > held)
        {
            self.quota_objects = false;
            self.account_order.quota_objects = None;
        }
        if self.account_usage_stamp().is_none_or(|usage| stamp > usage) {
            self.near_cap = false;
        }
    }

    pub(super) fn note_download_exhausted(&mut self, stamp: AccountStamp, wait: BudgetWait) {
        let BudgetWait::For(ms) = wait else { return };
        if self.newer_usage_shows(stamp, |view| {
            view.usage.downloaded_today < view.usage.download_budget
        }) {
            return;
        }
        let current = self.download_headroom_at(stamp.at);
        let headroom = &mut self.download_headroom;
        let until = stamp.at.as_u64().saturating_add(ms);
        headroom.until = if current.remaining == 0 && current.exhausted {
            current.until.max(until)
        } else {
            until
        };
        headroom.remaining = 0;
        headroom.exhausted = true;
        self.account_order.download_exhausted =
            self.account_order.download_exhausted.max(Some(stamp));
    }

    pub fn note_account_stamped(
        &mut self,
        receipt: &AccountReceipt,
        view: &AccountView,
        server_now: Option<WallMillis>,
    ) -> bool {
        self.adopt_account(receipt, view, server_now, true)
    }

    pub fn note_account_grant(
        &mut self,
        receipt: &AccountReceipt,
        view: &AccountView,
        server_now: Option<WallMillis>,
    ) -> bool {
        self.adopt_account(receipt, view, server_now, false)
    }

    fn adopt_account(
        &mut self,
        receipt: &AccountReceipt,
        view: &AccountView,
        server_now: Option<WallMillis>,
        metered: bool,
    ) -> bool {
        let stamp = receipt.stamp;
        let now = stamp.at;
        let adopts_decision = self.account_stamp().is_none_or(|held| stamp > held);
        let adopts_usage = metered && self.account_usage_stamp().is_none_or(|held| stamp > held);
        if !adopts_decision && !adopts_usage {
            let server_at = server_now.unwrap_or_else(|| self.server_at(now)).unix_ms();
            self.hold_account_pauses(now, view, server_at);
            return false;
        }
        if let Some(server_now) = server_now {
            self.calibrate_server_stamped(stamp, server_now);
        }
        let server_at = server_now.unwrap_or_else(|| self.server_at(now));
        self.hold_account_pauses(now, view, server_at.unix_ms());
        let (decision, shown) = if adopts_decision {
            let mut shown = view.clone();
            if !metered && let Some((_, previous)) = self.latest_account() {
                shown.usage = previous.usage.clone();
                shown.usage.devices = view.usage.devices;
            }
            (stamp, shown)
        } else {
            let (decision, winner) = self.latest_account().expect("a newer decision stands");
            let mut shown = winner.clone();
            shown.usage = view.usage.clone();
            shown.usage.devices = winner.usage.devices;
            (decision, shown)
        };
        if adopts_usage {
            self.adopt_usage(receipt, &shown, server_at);
            self.account_order.usage_stamp = Some(stamp);
        } else {
            self.download_headroom.budget_floor = view.limits.download_floor;
            self.download_headroom.margin =
                view.limits.object_max.saturating_add(LIVE_METADATA_MARGIN);
        }
        if let Some(usage) = self.account_usage_stamp() {
            self.adopt_capacity(usage, &shown);
        }
        self.account_order.latest = Some((decision, shown));
        if !adopts_decision {
            return true;
        }
        if matches!(view.state, AccountState::Trial | AccountState::Active)
            && self.account_order.read_only.is_none_or(|held| stamp > held)
        {
            self.stops.clear(StopKind::ReadOnly);
            self.account_order.read_only = None;
        }
        let held = matches!(&view.notice, Some(notice) if notice.code == NoticeCode::Held);
        if !held && self.account_order.held.is_none_or(|s| stamp > s) {
            self.stops.clear(StopKind::Held);
            self.account_order.held = None;
        }
        true
    }

    fn adopt_usage(&mut self, receipt: &AccountReceipt, view: &AccountView, server_at: WallMillis) {
        let stamp = receipt.stamp;
        let now = stamp.at;
        let at = now.as_u64();
        let day = calendar::download_day(server_at);
        let old = self.download_headroom;
        let new_until = at.saturating_add(DAY_MS - server_at.unix_ms() % DAY_MS);
        let pause_exhausted = old.remaining == 0
            && at < old.until
            && self
                .budget_end(0, now)
                .is_some_and(|until| until.as_u64() >= old.until);
        let newer_exhaustion = self
            .account_order
            .download_exhausted
            .is_some_and(|ex| stamp < ex)
            && at < old.until;
        let exhausted = pause_exhausted || newer_exhaustion;
        self.download_headroom = DownloadHeadroom {
            until: if exhausted { old.until } else { new_until },
            remaining: if exhausted {
                0
            } else {
                view.usage
                    .download_budget
                    .saturating_sub(view.usage.downloaded_today)
            },
            day: if exhausted { old.day } else { Some(day) },
            baseline: if exhausted {
                old.baseline
            } else {
                receipt.total(&self.receipts, day)
            },
            budget_floor: view.limits.download_floor,
            margin: view.limits.object_max.saturating_add(LIVE_METADATA_MARGIN),
            exhausted,
        };
    }

    fn adopt_capacity(&mut self, stamp: AccountStamp, view: &AccountView) {
        self.near_cap = self
            .account_order
            .quota_release
            .is_none_or(|delete| stamp > delete)
            && Self::near_cap_used(view.usage.bytes, view.limits.storage);
        if !self.near_cap
            && self
                .account_order
                .quota_storage
                .is_none_or(|held| stamp > held)
        {
            self.quota_storage = false;
            self.account_order.quota_storage = None;
        }
        if view.usage.objects < view.limits.objects
            && self
                .account_order
                .quota_objects
                .is_none_or(|held| stamp > held)
        {
            self.quota_objects = false;
            self.account_order.quota_objects = None;
        }
    }

    pub fn note_account(
        &mut self,
        now: Millis,
        view: &AccountView,
        server_now: Option<WallMillis>,
    ) -> bool {
        let receipt = self.receipts.account(|| now, false);
        self.note_account_stamped(&receipt, view, server_now)
    }

    pub(super) fn download_headroom_at(&self, now: Millis) -> DownloadHeadroom {
        let server = self.server_at(now);
        let day = calendar::download_day(server);
        let mut headroom = self.download_headroom.at(now.as_u64(), server);
        let baseline = if headroom.day == Some(day) {
            headroom.baseline
        } else {
            0
        };
        headroom.remaining = headroom
            .remaining
            .saturating_sub(self.receipts.total(day).saturating_sub(baseline));
        headroom
    }

    fn hold_account_pauses(&mut self, now: Millis, view: &AccountView, server_at: u64) {
        for pause in &view.paused {
            let wait = pause.until.as_u64().saturating_sub(server_at);
            let scope = match pause.scope {
                PauseScope::Reads => BudgetScope::Reads,
                PauseScope::Writes => BudgetScope::Writes,
            };
            if wait > 0 {
                self.hold_budget(now, scope, wait);
            }
        }
    }
}
