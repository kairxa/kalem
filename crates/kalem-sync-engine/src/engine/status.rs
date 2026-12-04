use super::*;
use crate::hosted::HistoryReserveResource;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HistoryInventoryFreshness {
    Complete,
    Cached,
    #[default]
    Unknown,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryInventory {
    pub freshness: HistoryInventoryFreshness,
    pub bytes: Option<u64>,
    pub confirmed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryReserveStatus {
    pub resource: HistoryReserveResource,
    pub until: Option<Millis>,
    pub retry_at: Millis,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryExclusion {
    pub too_large: bool,
    pub excluded: bool,
    pub unsupported: bool,
    pub unknown: bool,
    pub file_max: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryPublicationStatus {
    pub enabled: bool,
    pub pending: bool,
    pub reopen_pending: bool,
    pub reserve: Option<HistoryReserveStatus>,
    pub first_blocked: bool,
    pub exclusion: Option<HistoryExclusion>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Status {
    pub pause: Option<Pause>,
    pub state_not_saved: bool,
    pub state_error: Option<std::io::ErrorKind>,
    pub notices: Vec<RoundNotice>,
    pub key_notices: Vec<plan::Notice>,
    pub stopped: Option<crate::hosted::StopKind>,
    pub notice_code: Option<NoticeCode>,
    pub relist_paused: bool,
    pub epoch_held: bool,
    pub history_hold: Option<HistoryHold>,
    pub history_wait: Option<HistoryWait>,
    pub history_repair: bool,
    pub history_can_restart: bool,
    pub provisional: bool,
    pub write_stop: Option<WriteStop>,
    pub hidden_rows: u32,
    pub stage: RoundStage,
    pub counts: BTreeMap<plan::Home, u64>,
    pub last_settled: Option<crate::model::WallMillis>,
    pub local_pending: bool,
    pub book_bytes: u64,
    pub history_inventory: HistoryInventory,
    pub history_publication: HistoryPublicationStatus,
    pub thinning_until: Option<Millis>,
}

impl Engine {
    pub(super) fn history_inventory_status(&self) -> HistoryInventory {
        use HistoryInventoryFreshness::{Cached, Complete, None as Empty, Unknown};

        let state = &self.state.history;
        let accepted_bytes = self.accepted_inventory_bytes();
        let bytes = accepted_bytes.or(self.history_read.cached_inventory_bytes);
        let current = accepted_bytes.is_some()
            && self.epoch_confirmed
            && self.history_cursor_accepted()
            && self.history_hold().is_none()
            && !self.thin_recheck_owed
            && !self.fetch_forced
            && !self.sched.hint_pending()
            && !self.relist_paused
            && !self.epoch_held
            && self.relist_owed.is_none()
            && !matches!(self.state.pause, Some(Pause::NoResend { .. }))
            && !state.rebuild_view
            && self.stage != Stage::Fetch;
        let freshness = match (current, bytes) {
            (true, Some(0)) => Empty,
            (true, Some(_)) => Complete,
            (false, Some(_)) => Cached,
            (_, None) => Unknown,
        };
        HistoryInventory {
            freshness,
            bytes,
            confirmed: !state.heads.is_empty(),
        }
    }

    pub(super) fn accepted_inventory_bytes(&self) -> Option<u64> {
        self.state
            .history
            .has_accepted_inventory()
            .then(|| u64::try_from(self.history_read.record_bytes).unwrap_or(u64::MAX))
    }

    pub(super) fn note_history_record_size(&mut self, old: Option<u64>, new: u64) {
        self.history_read.record_bytes -= u128::from(old.unwrap_or(0));
        self.history_read.record_bytes += u128::from(new);
    }

    #[must_use]
    pub fn state(&self) -> &SyncState {
        &self.state
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn active_apply(&self) -> Option<(&Plan, &RemoteView)> {
        self.plan.as_ref().map(|plan| (plan, &self.remote_view))
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn sim_budget_hold(
        &self,
        now: Millis,
        gov: &Governor,
        lane: Lane,
        declared: u64,
        key: &Key,
    ) -> Option<Millis> {
        self.budget_hold(
            now,
            gov,
            &budget::BudgetSend {
                lane,
                declared,
                key: Some(key.clone()),
            },
        )
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn sim_before_apply(&self) -> bool {
        self.sub == ExecSub::Apply
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn sim_cancel_staged_put(&mut self) {
        assert!(matches!(self.outstanding, Some(Outstanding::Put { .. })));
        self.outstanding = None;
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn sim_older_copy_ask(&self) -> Option<&Key> {
        match &self.asked {
            Some(Ask::OlderCopy { key, .. }) => Some(key),
            _ => None,
        }
    }

    #[cfg(feature = "tomb-proof-for-tests")]
    pub fn observe_local_apply(&self, op: &LocalOp, local: &mut dyn Local) {
        if let (LocalOp::Apply(batch), Some(plan)) = (op, self.plan.as_ref()) {
            local.observe_apply(&batch.ops, &plan.owners, plan.copied_pair_removes());
        }
    }

    #[must_use]
    pub fn local_pending(&self) -> bool {
        self.needs_reconciliation
            || self
                .sched
                .pending_paths()
                .any(|path| !crate::paths::never_sync(path))
    }

    #[must_use]
    pub fn status(&self, gov: &Governor) -> Status {
        let key_notices = self.status_key_notices();
        let mut seen: BTreeSet<(plan::Home, Option<&Key>)> = BTreeSet::new();
        let mut counts: BTreeMap<plan::Home, u64> = BTreeMap::new();
        for notice in &key_notices {
            let home = notice.kind.home();
            if notice.key.is_none() || seen.insert((home, notice.key.as_ref())) {
                *counts.entry(home).or_insert(0) += 1;
            }
        }
        let mut book_bytes = 0u64;
        for entry in self.state.entries.values() {
            if let Base::Live { size, .. } = entry.base {
                book_bytes = book_bytes.saturating_add(size);
            }
        }
        let history_inventory = self.history_inventory_status();
        Status {
            pause: self.state.pause.clone(),
            state_not_saved: self.persist_blocked,
            state_error: self.persist_error,
            notices: self.notices.clone(),
            key_notices,
            stopped: gov.stopped(),
            notice_code: self.account_notice.clone(),
            relist_paused: self.relist_paused,
            epoch_held: self.epoch_held,
            history_hold: self.history_hold(),
            history_wait: self.history_wait(),
            history_repair: self.history_repair_active(),
            history_can_restart: self.can_restart_history(),
            provisional: self.state.provisional,
            write_stop: self.clock_exhausted().then_some(WriteStop::ClockExhausted),
            hidden_rows: if self.view_complete_cut
                && self.has_history_heads()
                && self.history_heads_covered()
            {
                self.hidden_rows
            } else {
                0
            },
            stage: if self.epoch_held {
                RoundStage::Idle
            } else {
                RoundStage::from(self.stage)
            },
            counts,
            last_settled: self.calendar.last_settled,
            local_pending: self.local_pending()
                || self
                    .unobserved_changes
                    .keys()
                    .any(|path| !crate::paths::never_sync(path)),
            book_bytes,
            history_inventory,
            history_publication: self.history_publication_status(history_inventory.confirmed),
            thinning_until: self.thinning_until,
        }
    }

    pub(super) fn clock_exhausted(&self) -> bool {
        self.state.lamport >= crate::strict::INT_MAX
    }

    #[must_use]
    pub fn first_sync_paths(&self) -> Vec<String> {
        self.first_sync_paths.clone()
    }

    #[must_use]
    pub fn bulk_paths(&self) -> Vec<String> {
        let Some(Pause::BulkDelete { keys }) = &self.state.pause else {
            return Vec::new();
        };
        keys.iter()
            .filter_map(|key| self.state.entries.get(key).map(|entry| entry.path.clone()))
            .collect()
    }

    pub(super) fn status_key_notices(&self) -> Vec<plan::Notice> {
        let mut out = self.key_notices.clone();
        for (key, paths) in &self.failed_keys {
            if !paths
                .iter()
                .any(|path| self.apply_failed_cooldown.contains_key(path))
            {
                continue;
            }
            let protection = self.first_choice.is_some()
                && paths.iter().any(|path| {
                    matches!(
                        self.apply_failed_cooldown.get(path),
                        Some((_, crate::local::LocalFail::Protection))
                    )
                });
            let (kind, text) = if protection {
                (
                    plan::KeyKind::FirstSyncProtection,
                    "a first-sync replacement could not keep the earlier bytes",
                )
            } else {
                (plan::KeyKind::FailedApply, FAILED_APPLY)
            };
            let notice = plan::Notice::new(Some(key.clone()), kind, text.to_owned());
            if !out.contains(&notice) {
                out.push(notice);
            }
        }
        out
    }

    #[must_use]
    pub fn has_failed_park(&self) -> bool {
        !self.apply_failed_cooldown.is_empty()
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn has_young_collision(&self, now: Millis) -> bool {
        let horizon = plan::layout::GRACE_MILLIS + SCAN_EVERY_MS;
        self.collisions
            .values()
            .any(|first| first.as_u64().saturating_add(horizon) > now.as_u64())
    }

    #[cfg(any(test, feature = "sim"))]
    #[must_use]
    pub fn recheck_gate_counts(&self) -> (u64, u64, u64) {
        (
            self.recheck_apply_aborts,
            self.recheck_write_drops,
            self.recheck_adopt_rejects,
        )
    }

    pub(super) fn hosted(&self) -> bool {
        self.caps.changes
    }

    pub(super) fn notice(&mut self, kind: RoundKind, text: &str) {
        if self.notices.len() >= 32 {
            self.notices.remove(0);
        }
        self.notices.push(RoundNotice {
            kind,
            text: text.to_owned(),
        });
    }

    pub(super) fn notice_once(&mut self, kind: RoundKind, text: &str) {
        if !self.notices.iter().any(|held| held.text == text) {
            self.notice(kind, text);
        }
    }

    pub(super) fn clear_notice(&mut self, text: &str) {
        self.notices.retain(|held| held.text != text);
    }

    pub fn has_retry_tap(&self) -> bool {
        self.retry_pending
    }

    pub fn take_retry_tap(&mut self) -> bool {
        std::mem::replace(&mut self.retry_pending, false)
    }

    pub fn apply_retry(&mut self) {
        if self.persist_blocked {
            self.persist_until = Some(0);
            self.persist_delay = 0;
        }
        let released = self.sched.retry_release();
        for path in released {
            self.sched.mark_due_now(&path);
        }
        self.apply_failed_cooldown.clear();
        self.retry_open = true;
        self.fetch_forced = true;
        self.thinning_until = None;
        self.reset_stale_upload_retry();
        if self.epoch_held {
            self.epoch_held = false;
            self.epoch_reconciling = true;
            self.proof_epoch = None;
            self.view_complete_cut = false;
            self.remote_live_keys.clear();
            self.hidden_rows = 0;
            self.salvage_unconfirmed();
            self.resend = None;
            self.abort_round();
            self.fetch = None;
            self.void_epoch_proofs();
        }
        self.retry_history();
        self.arm_history_gap_relist();
        self.relist_paused = false;
        self.clear_notice(RELIST_PAUSED);
        self.quota_held.clear();
        self.nearcap_held.clear();
    }

    pub fn take_bulk_grant(&mut self) -> bool {
        std::mem::take(&mut self.bulk_grant_owed)
    }

    pub fn take_quota_delete(&mut self) -> bool {
        std::mem::replace(&mut self.quota_delete, false)
    }

    pub fn event(&mut self, now: Millis, event: Event) {
        self.forget_held_push();
        match event {
            Event::Local(LocalEvent::Changed { path, by }) => {
                self.change_epoch = self.change_epoch.saturating_add(1);
                self.path_changes.insert(path.clone(), self.change_epoch);
                self.apply_failed_cooldown.remove(&path);
                self.quota_held.remove(&path);
                self.nearcap_held.remove(&path);
                self.sched.note_change(now, &path, SchedOrigin::from(by));
                self.change_origins
                    .insert(path.clone(), SchedOrigin::from(by));
                self.hook_events
                    .entry(path)
                    .and_modify(|old| {
                        if by == Origin::Kalem {
                            *old = Origin::Kalem;
                        }
                    })
                    .or_insert(by);
            }
            Event::Local(LocalEvent::HookDead) => {
                self.needs_reconciliation = true;
                self.sched.note_hook_dead();
                self.hook_events.clear();
                self.catch_up = true;
            }
            Event::Hint(hint) => {
                if hint == Hint::Retry {
                    self.retry_pending = true;
                }
                self.sched.hint(&hint);
            }
            Event::RemoteMoved => {
                self.sched.remote_moved(now);
            }
            Event::Answer(id, choice) => {
                self.answer(id, choice);
            }
            Event::AppUpdated { version } => {
                self.retry_updated_history();
                if version != self.cfg.app_version {
                    self.cfg.app_version.clone_from(&version);
                    if !self.state.parked.is_empty() {
                        self.state.parked.clear();
                        self.dirty();
                    }
                    if matches!(self.state.pause, Some(Pause::NoResend { .. })) {
                        self.state.pause = None;
                        self.noresend_skip.clear();
                        self.dirty();
                    }
                    self.relist_paused = false;
                    self.clear_notice(RELIST_PAUSED);
                    if let Some(fetch) = self.fetch.as_mut() {
                        fetch.rebuild_view = false;
                    }
                    self.state.history.rebuild_view = true;
                    self.dirty();
                    self.owe_live_save();
                }
            }
            Event::ObjectMaxChanged { max } => {
                self.note_object_max(max);
            }
            Event::Account(view) => {
                self.account_notice = view.notice.as_ref().map(|notice| notice.code.clone());
                self.quota_held.clear();
                self.nearcap_held.clear();
                self.note_object_max(Some(view.limits.object_max));
            }
            Event::Meta(_) => {}
        }
    }

    pub(super) fn note_object_max(&mut self, max: Option<u64>) {
        if max == self.cfg.object_max {
            return;
        }
        self.cfg.object_max = max;
        let released: Vec<(Key, Lane)> = self
            .state
            .parked
            .iter()
            .filter(|((_, lane), park)| {
                *lane == Lane::Writes
                    && park
                        .max
                        .is_some_and(|held| max.is_some_and(|now| now > held))
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in released {
            self.state.parked.remove(&key);
            self.dirty();
        }
        if self.state_dirty {
            self.fetch_forced = true;
        }
    }

    pub fn answer(&mut self, id: AskId, choice: Choice) -> bool {
        if self.ask_pending() {
            return false;
        }
        match (id, choice) {
            (AskId::BulkDelete, Choice::DeleteThem) => {
                let Some(Pause::BulkDelete { keys }) = self.state.pause.clone() else {
                    return false;
                };
                self.bulk_approved = keys.into_iter().collect();
                self.state.bulk_keep.clear();
                self.state.pause = None;
                self.asked = None;
                self.fetch_forced = true;
                self.dirty();
            }
            (AskId::BulkDelete, Choice::KeepThem) => {
                let Some(Pause::BulkDelete { keys }) = self.state.pause.clone() else {
                    return false;
                };
                self.state.bulk_keep = keys.into_iter().collect();
                self.bulk_approved.clear();
                self.state.pause = None;
                self.asked = None;
                self.fetch_forced = true;
                self.dirty();
            }
            (AskId::FirstSync, Choice::KeepBoth) => {
                return self.answer_first(FirstSyncAnswer::KeepBoth);
            }
            (AskId::FirstSync, Choice::UseSynced) => {
                return self.answer_first(FirstSyncAnswer::UseSynced);
            }
            (AskId::FirstSync, Choice::UseThis) => {
                return self.answer_first(FirstSyncAnswer::UseThis);
            }
            (AskId::RemoteMissing(key), Choice::Reupload) => {
                if self.asked != Some(Ask::RemoteMissing { key: key.clone() }) {
                    return false;
                }
                self.missing_reupload.insert(key);
                self.asked = None;
                self.fetch_forced = true;
            }
            (AskId::RemoteMissing(key), Choice::Dismiss) => {
                if self.asked != Some(Ask::RemoteMissing { key: key.clone() }) {
                    return false;
                }
                self.dismissed_missing.insert(key);
                self.asked = None;
            }
            (AskId::OlderCopy(key), Choice::UploadOlder) => {
                if !matches!(&self.asked, Some(Ask::OlderCopy { key: asked, .. }) if asked == &key)
                {
                    return false;
                }
                let Some(floor) = self.state.history.floor_for(&key).cloned() else {
                    return false;
                };
                self.older_consent.insert(key.clone(), floor);
                self.dismissed_older.remove(&key);
                self.asked = None;
                self.fetch_forced = true;
            }
            (AskId::OlderCopy(key), Choice::Dismiss) => {
                if !matches!(&self.asked, Some(Ask::OlderCopy { key: asked, .. }) if asked == &key)
                {
                    return false;
                }
                if let Some(floor) = self.state.history.floor_for(&key).cloned() {
                    self.dismissed_older.insert(key, floor);
                }
                self.asked = None;
            }
            _ => return false,
        }
        true
    }

    pub fn accept_first_sync(
        &mut self,
        answer: FirstSyncAnswer,
        persist: &mut PersistFn<'_>,
    ) -> bool {
        let Some(state) = self.accepted_first_state(answer) else {
            return false;
        };
        if persist(state.to_json().as_bytes(), self.floor).is_err() {
            return false;
        }
        self.start_first_answer(answer, state);
        true
    }

    fn accepted_first_state(&self, answer: FirstSyncAnswer) -> Option<SyncState> {
        if !matches!(self.asked, Some(Ask::FirstSync { .. }))
            || self.ask_pending()
            || !matches!(self.state.pause, Some(Pause::FirstSync { .. }))
        {
            return None;
        }
        let mut state = self.state.clone();
        let decision = state.first_sync.as_mut()?;
        if decision.compared.is_empty() {
            return None;
        }
        decision.answer = Some(answer);
        state.pause = None;
        Some(state)
    }

    fn ask_pending(&self) -> bool {
        self.pending_ask.is_some()
    }

    pub fn ask_is_current(&self, ask: &Ask) -> bool {
        !self.ask_pending() && self.asked.as_ref() == Some(ask)
    }

    fn start_first_answer(&mut self, answer: FirstSyncAnswer, state: SyncState) {
        self.state = state;
        self.first_choice = Some(answer);
        self.asked = None;
        self.pending_ask = None;
        self.fetch_forced = true;
        self.dirty();
    }

    fn answer_first(&mut self, answer: FirstSyncAnswer) -> bool {
        let Some(state) = self.accepted_first_state(answer) else {
            return false;
        };
        self.start_first_answer(answer, state);
        true
    }
}
