use sha2::{Digest, Sha256};

use super::*;
use crate::crypto::ids::decode_id;
use crate::hist::{HISTORY_READER_SEALED_MAX, HistoryKey, Manifest, Materialized};
use crate::model::DeviceId;
use crate::state::history_damage::BlockedHead;
use crate::state::{GapReason, HeadRecord, HistoryRow, HistoryState, ROW_LIMIT};

mod browse;
mod damage;
mod walk;
pub use browse::{BrowseAdmit, DeviceHeadHealth, HistoryBrowseOpenError, HistoryRowInfo};
pub(super) use walk::Walk;

const SEGMENT_CAP: u64 = 256 * 1024 * 1024;
const CAPACITY: &str = "History evidence capacity reached";

#[derive(Debug)]
pub(super) enum HistoryOpenError {
    RowMismatch,
    Refused(Refusal),
}

#[derive(Default)]
pub(super) struct HistoryRead {
    active: Option<Walk>,
    blocked: BTreeMap<DeviceId, BlockedHead>,
    damage_retry_at: BTreeMap<DeviceId, Millis>,
    damage_clock_ready: bool,
    failed_probes: BTreeMap<HistoryKey, HistoryRow>,
    needs_update: BTreeMap<DeviceId, (HistoryKey, HistoryRow)>,
    capacity: bool,
    parked: bool,
    sweep: bool,
    needs_feed: bool,
    needs_confirmation: bool,
    authority_waiting: bool,
    release_fetch_done: bool,
    save_retry: Option<HistoryIo>,
    io_retry_at: Option<Millis>,
    io_delay: u64,
    pub(super) record_bytes: u128,
    pub(super) cached_inventory_bytes: Option<u64>,
    pub(super) inventory_gen: u64,
    pub(super) cursor_reset_gen: u64,
}

impl HistoryRead {
    pub(super) fn resume(hosted: bool, state: &mut HistoryState, scope: &str) -> Self {
        let mut read = Self {
            sweep: hosted,
            record_bytes: state.version_record_bytes(),
            ..Self::default()
        };
        if hosted {
            read.restore_damage(state, scope);
        }
        read
    }
}

pub(super) fn history_relist_reason(state: &HistoryState) -> Option<RelistWhy> {
    if state.inventory_overflow {
        Some(RelistWhy::Overflow)
    } else if state
        .exact_gaps
        .values()
        .any(|reason| *reason == GapReason::Mismatch)
    {
        Some(RelistWhy::Mismatch)
    } else {
        None
    }
}

fn latest_history_rows(
    rows: &BTreeMap<HistoryKey, HistoryRow>,
) -> BTreeMap<&DeviceId, (&HistoryKey, &HistoryRow)> {
    rows.iter()
        .map(|(key, row)| (key.device(), (key, row)))
        .collect()
}

pub(super) fn current_history_head(
    state: &HistoryState,
    key: &HistoryKey,
    row: &HistoryRow,
) -> bool {
    state.heads.get(key.device()).is_some_and(|head| {
        head.evidence.key == *key && head.version == row.version && head.row_hash == row.hash
    })
}

impl Engine {
    pub(super) fn reset_history_walk(&mut self) {
        self.history_read.active = None;
        self.history_read.needs_confirmation = false;
        if self.history_read.save_retry.take().is_some() {
            self.reset_history_io_wait();
        }
    }

    pub(super) fn history_hold(&self) -> Option<HistoryHold> {
        if self.history_read.capacity || self.state.history.inventory_overflow {
            Some(HistoryHold::Capacity)
        } else if !self.history_read.needs_update.is_empty() {
            Some(HistoryHold::NeedsUpdate)
        } else if !self.history_read.blocked.is_empty() {
            Some(HistoryHold::Head)
        } else if !self.state.history.exact_gaps.is_empty() {
            Some(HistoryHold::LiveEvidence)
        } else if self.history_read.needs_feed {
            Some(HistoryHold::Inventory)
        } else {
            None
        }
    }

    pub(super) fn has_history_heads(&self) -> bool {
        self.state.history.has_heads()
    }

    pub(super) fn history_heads_covered(&self) -> bool {
        !self.history_read.capacity
            && !self.state.history.inventory_overflow
            && self.history_read.needs_update.is_empty()
            && self.history_read.blocked.is_empty()
            && self.state.history.damaged_backoff.is_empty()
            && !self.history_read.needs_feed
            && self.history_heads_current()
    }

    pub(crate) fn history_authority_held(&self) -> bool {
        self.caps.needs_write_epoch
            && (self.history_read.capacity
                || self.state.history.inventory_overflow
                || (self.has_history_heads()
                    && !self.history_heads_covered()
                    && !self.history_damaged_only()))
    }

    pub(super) fn relying_on_damage_exception(&self) -> bool {
        self.caps.needs_write_epoch && self.history_damaged_only()
    }

    pub(super) fn own_head_damaged(&self) -> bool {
        self.history_read
            .blocked
            .get(&self.state.device)
            .is_some_and(|kind| kind.is_damage())
    }

    pub fn history_is_damaged(&self) -> bool {
        self.history_wait() == Some(HistoryWait::Damaged)
    }

    pub(super) fn history_wait(&self) -> Option<HistoryWait> {
        if !self.caps.needs_write_epoch
            || (!self.history_read.capacity
                && !self.state.history.inventory_overflow
                && (!self.has_history_heads() || self.history_heads_covered()))
        {
            return None;
        }
        Some(if !self.history_read.needs_update.is_empty() {
            HistoryWait::NeedsUpdate
        } else if self.history_read.capacity || self.state.history.inventory_overflow {
            HistoryWait::Capacity
        } else if self.relying_on_damage_exception() {
            HistoryWait::Damaged
        } else {
            HistoryWait::Reading
        })
    }

    pub(super) fn history_release_needs_fetch(&self) -> bool {
        self.history_release_ready()
            && !self.history_read.release_fetch_done
            && self.state.pending.iter().any(|(key, pending)| {
                pending.hold.is_none()
                    && !pending.version.as_str().is_empty()
                    && !self
                        .state
                        .entries
                        .get(key)
                        .is_some_and(|entry| entry.version == pending.version)
                    && !matches!(
                        self.index
                            .get(&(key.clone(), pending.version.as_str().to_owned())),
                        Some(RemoteObject::File { .. } | RemoteObject::Tomb { .. })
                    )
            })
    }

    pub(super) fn history_plan_blocked(&self) -> bool {
        self.history_authority_held() || self.history_release_needs_fetch()
    }

    pub(super) fn history_release_ready(&self) -> bool {
        self.history_read.authority_waiting && !self.history_authority_held()
    }

    pub(super) fn defer_history_plan(&mut self) {
        self.history_read.authority_waiting = true;
        self.history_read.release_fetch_done = false;
    }

    pub(super) fn note_history_release_fetch(&mut self) {
        if self.history_release_ready() {
            self.history_read.release_fetch_done = true;
        }
    }

    pub(super) fn finish_history_release(&mut self) {
        self.history_read.authority_waiting = false;
    }

    pub(super) fn history_plan_deferred(&self) -> bool {
        self.history_read.authority_waiting
    }

    pub(super) fn retry_history(&mut self) {
        self.reset_history_damage();
        self.release_history_inventory();
    }

    fn release_history_inventory(&mut self) {
        self.history_read.capacity = false;
        self.history_read.parked = false;
        self.history_read.needs_feed = false;
        self.clear_notice(CAPACITY);
    }

    pub(super) fn retry_updated_history(&mut self) {
        if !self.history_read.needs_update.is_empty() {
            self.history_read.needs_update.clear();
            self.history_read.parked = false;
            self.fetch_forced = true;
            self.bump_history_inventory(false);
        }
    }

    pub(super) fn arm_history_gap_relist(&mut self) {
        if self.relist_owed.is_none() {
            self.relist_owed = history_relist_reason(&self.state.history);
        }
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn sim_observe_live(&mut self, key: &Key, stamp: &Stamp) {
        self.observe_live(key, stamp, false);
    }

    pub(super) fn observe_live(&mut self, key: &Key, stamp: &Stamp, own_ack: bool) {
        self.absorb(stamp);
        if !self.state.history.below_floor(key, stamp) {
            self.void_older_consent(key);
        }
        if self.caps.needs_write_epoch
            && self.proof_epoch.is_some()
            && let Some(id) = decode_id(key.id())
            && self.state.history.observe(id, stamp)
        {
            self.floor = self.floor.max(stamp.counter);
            self.prune_older_consent();
            self.dirty();
            if !own_ack || stamp.counter > self.state.lease {
                self.owe_live_save();
            }
        }
    }

    fn reconcile_archive_rows(&mut self, fetch: &FetchState) {
        let state = &mut self.state.history;
        let mut changed = false;
        let listed: BTreeSet<_> = fetch
            .blob_rows
            .keys()
            .filter_map(|key| decode_id(key.id()))
            .collect();
        if fetch.complete_view {
            let old = state.archive_rows.len();
            state.archive_rows.retain(|id| listed.contains(id));
            changed = old != state.archive_rows.len();
        }
        for key in &fetch.blob_gone {
            if let Some(id) = decode_id(key.id()) {
                changed |= state.archive_rows.remove(&id);
            }
        }
        for id in listed {
            changed |= state.archive_rows.insert(id);
        }
        if changed || fetch.complete_view {
            for head in state.heads.values_mut() {
                let complete = head.archive_bids.is_subset(&state.archive_rows);
                changed |= head.archive_complete != complete;
                head.archive_complete = complete;
            }
        }
        if changed {
            self.dirty();
            self.bump_history_inventory(false);
        }
    }

    pub(super) fn reconcile_history_inventory(&mut self, now: Millis, fetch: &FetchState) {
        if !self.caps.needs_write_epoch || self.proof_epoch.is_none() {
            return;
        }
        let Some(cursor) = fetch.feed_cursor.as_ref() else {
            return;
        };
        let previous_bytes = self.accepted_inventory_bytes();
        self.reconcile_archive_rows(fetch);
        let state = &mut self.state.history;
        let advanced = state.walk_cursor.as_ref() != Some(cursor);
        let overflow = state.inventory_overflow;
        let epoch_changed = state.live_epoch != self.proof_epoch;
        let mut changed = false;
        let mut row_removed = false;
        if fetch.complete_view {
            state.inventory_overflow = false;
            state.rows.retain(|key, row| {
                let wire = Key::parse_remote(&key.wire_key()).expect("canonical History key");
                let keep = fetch.history_rows.get(&wire).and_then(Option::as_ref) == Some(row);
                changed |= !keep;
                row_removed |= !keep;
                keep
            });
        }
        for (key, row) in &fetch.history_rows {
            let key = HistoryKey::parse(key.as_str()).expect("canonical History key");
            if let Some(row) = row {
                if state.rows.len() >= ROW_LIMIT && !state.rows.contains_key(&key) {
                    state.inventory_overflow = true;
                } else if state.rows.get(&key) != Some(row) {
                    state.rows.insert(key, row.clone());
                    changed = true;
                }
            } else {
                let removed = state.rows.remove(&key).is_some();
                changed |= removed;
                row_removed |= removed;
            }
        }
        if changed {
            self.history_read.record_bytes = state.version_record_bytes();
        }
        self.history_read.cached_inventory_bytes =
            previous_bytes.or(self.history_read.cached_inventory_bytes);
        let referenced = state.segments.len();
        state
            .segments
            .retain(|key, row| state.rows.get(key) == Some(row));
        let segments_removed = state.segments.len() != referenced;
        self.history_read.sweep |= segments_removed;
        state.inventory_overflow |= fetch.history_overflow;
        let listing_advanced = fetch
            .listing_cursor
            .as_ref()
            .is_some_and(|cursor| state.listing_cursor.as_ref() != Some(cursor));
        if listing_advanced {
            state.listing_cursor.clone_from(&fetch.listing_cursor);
        }
        if advanced {
            state.walk_cursor = Some(cursor.clone());
        }
        self.history_read.needs_confirmation = false;
        self.history_read.parked = false;
        self.history_read.needs_feed = false;
        let overflow_changed = state.inventory_overflow != overflow;
        if self.resend_info.is_some() {
            let heads_ready = self.history_heads_current()
                || (!changed
                    && self.state.history.live_epoch == self.proof_epoch
                    && self.history_damaged_only());
            self.confirm_salvaged_row(now, fetch, heads_ready);
        }
        for (key, row) in &fetch.rows {
            if let Some(entry) = self.state.entries.get(key)
                && entry.version == row.version
            {
                let stamp = entry.stamp.clone();
                self.observe_live(key, &stamp, false);
            }
        }
        let (gaps_changed, mismatch_added) = self.reconcile_live_gaps(fetch, now);
        if changed
            || advanced
            || listing_advanced
            || segments_removed
            || overflow_changed
            || gaps_changed
        {
            self.dirty();
        }
        if changed {
            if self.history_cursor_accepted() && !self.history_heads_current() {
                self.state.history.accepted_cursor = None;
                self.owe_live_save();
            }
            let latest = latest_history_rows(&self.state.history.rows);
            self.history_read.needs_update.retain(|device, (key, row)| {
                latest
                    .get(device)
                    .is_some_and(|&latest| latest == (&*key, &*row))
            });
            self.reset_history_walk();
            self.release_history_inventory();
        }
        if changed || overflow_changed || epoch_changed {
            self.bump_history_inventory(row_removed || overflow_changed || epoch_changed);
        }
        if !self.state.history.inventory_overflow {
            if changed || overflow_changed || self.state.history.live_epoch != self.proof_epoch {
                self.retain_history_damage();
            }
            if fetch.complete_view {
                self.confirm_regressed_heads(now);
            }
        }
        if !fetch.complete_view
            && (mismatch_added || (overflow_changed && self.state.history.inventory_overflow))
        {
            self.arm_history_gap_relist();
        }
        if !self.has_history_heads()
            || (!changed && self.history_hold().is_none() && self.history_heads_current())
        {
            self.accept_history_cursor();
        }
    }

    fn history_heads_current(&self) -> bool {
        let state = &self.state.history;
        let latest = latest_history_rows(&state.rows);
        !state.inventory_overflow
            && state.heads.iter().all(|(device, head)| {
                head.evidence.scope == self.keys.rpid
                    && (latest
                        .get(device)
                        .is_some_and(|(key, row)| current_history_head(state, key, row))
                        || self.writer_acknowledged(device))
            })
            && latest.iter().all(|(device, (key, row))| {
                current_history_head(state, key, row) || self.writer_acknowledged(device)
            })
    }

    fn reconcile_live_gaps(&mut self, fetch: &FetchState, now: Millis) -> (bool, bool) {
        let prior = &self.state.history.exact_gaps;
        let keys: BTreeSet<&Key> = prior
            .keys()
            .chain(fetch.rows.keys())
            .chain(fetch.fetched.keys())
            .chain(fetch.skipped.keys())
            .chain(&fetch.exact_gaps)
            .chain(&self.unfetched)
            .collect();
        let gaps: BTreeMap<_, _> = keys
            .into_iter()
            .filter_map(|key| {
                self.live_gap_reason(fetch, key, now)
                    .map(|reason| (key.clone(), reason))
            })
            .collect();
        let mismatch_added = gaps
            .iter()
            .any(|(key, reason)| *reason == GapReason::Mismatch && prior.get(key) != Some(reason));
        let changed = prior != &gaps;
        self.state.history.exact_gaps = gaps;
        (changed, mismatch_added)
    }

    fn live_gap_reason(&self, fetch: &FetchState, key: &Key, now: Millis) -> Option<GapReason> {
        let row = fetch.rows.get(key);
        if fetch.feed_gone.contains(key) || (fetch.complete_view && row.is_none()) {
            return None;
        }
        if fetch.exact_gaps.contains(key) {
            return Some(GapReason::Mismatch);
        }
        if self.retired_own_echo_row(fetch, key, now) {
            return self.state.history.exact_gaps.get(key).copied();
        }
        if fetch.skipped.contains_key(key) || self.unfetched.contains(key) {
            return Some(if fetch.complete_view {
                GapReason::Held
            } else {
                self.state
                    .history
                    .exact_gaps
                    .get(key)
                    .copied()
                    .unwrap_or(GapReason::Held)
            });
        }
        let opened = |object: &RemoteObject| match object {
            RemoteObject::File { meta, .. } => meta.rule <= self.cfg.rule,
            RemoteObject::Tomb { meta, .. } => meta.rule <= self.cfg.rule,
            _ => false,
        };
        if let Some(object) = fetch.fetched.get(key) {
            let expected = row
                .map(|row| &row.version)
                .or_else(|| self.state.pending.get(key).map(|pending| &pending.version));
            return (!opened(object)
                || expected.is_some_and(|version| version != object.version()))
            .then_some(GapReason::Held);
        }
        if let Some(row) = row {
            let exact = self
                .state
                .entries
                .get(key)
                .is_some_and(|entry| entry.version == row.version)
                || self
                    .index
                    .get(&(key.clone(), row.version.as_str().to_owned()))
                    .is_some_and(opened);
            return (!exact).then_some(GapReason::Held);
        }
        self.state.history.exact_gaps.get(key).copied()
    }

    pub(super) fn history_cursor_accepted(&self) -> bool {
        let state = &self.state.history;
        state.accepted_cursor == state.walk_cursor && state.accepted_epoch == self.proof_epoch
    }

    fn accept_history_cursor(&mut self) -> bool {
        if !self.state.history.exact_gaps.is_empty()
            || self.state.history.inventory_overflow
            || !self.history_read.blocked.is_empty()
            || !self.state.history.damaged_backoff.is_empty()
            || !self.history_read.needs_update.is_empty()
            || self.history_cursor_accepted()
            || !self.history_heads_current()
        {
            return false;
        }
        let state = &mut self.state.history;
        state.accepted_epoch.clone_from(&self.proof_epoch);
        state.accepted_cursor.clone_from(&state.walk_cursor);
        self.owe_live_save();
        self.dirty();
        true
    }

    fn open_own_tip(&self) -> bool {
        self.own_tip_needs_open()
            && !self.history_read.blocked.contains_key(&self.state.device)
            && !self
                .history_read
                .needs_update
                .contains_key(&self.state.device)
    }

    fn history_probes_suppressed(&self) -> bool {
        self.awaiting_write_epoch()
            || self.state.history.walk_cursor.is_none()
            || self.history_read.capacity
            || self.history_read.needs_feed
            || matches!(self.state.pause, Some(Pause::NoResend { .. }))
    }

    pub(super) fn history_wake(&self, now: Millis, gov: &Governor) -> Option<Millis> {
        let state = &self.state.history;
        if self.stage != Stage::Idle
            || self.persist_blocked
            || self.fetch_needed(now)
            || self.sched.hint_pending()
        {
            return None;
        }
        let retry = self.history_read.io_retry_at.unwrap_or(now).max(now);
        if self.history_read.sweep && !self.state_dirty {
            return Some(retry);
        }
        if self.history_probes_suppressed() {
            return None;
        }
        if self.history_read.save_retry.is_some()
            && !self.history_cursor_accepted()
            && !state.inventory_overflow
        {
            return Some(retry);
        }
        if state.rows.is_empty() && state.heads.is_empty() && !state.inventory_overflow {
            return None;
        }
        if retry > now {
            return Some(retry);
        }
        if self.history_reader_stationary() {
            return self.history_damage_wake(now, gov);
        }
        if let Some(end) = self.history_next_hold(now, gov) {
            return Some(end);
        }
        gov.history_read_wait(now, self.history_next_size())
            .or_else(|| {
                if gov.admits(now, Lane::Reads) {
                    Some(now)
                } else {
                    gov.wait_until(now, Lane::Reads)
                }
            })
    }

    fn history_next_hold(&self, now: Millis, gov: &Governor) -> Option<Millis> {
        let key = self.history_read.active.as_ref().and_then(Walk::key)?;
        let row = self.state.history.rows.get(key)?;
        if self.state.history.segments.get(key) == Some(row) && !self.reprobe_cached_segment(key) {
            return None;
        }
        let read = Key::parse_remote(&key.wire_key())?;
        self.budget_hold(now, gov, &budget::BudgetSend::read(&read))
    }

    fn history_next_size(&self) -> u64 {
        self.history_read
            .active
            .as_ref()
            .and_then(Walk::key)
            .and_then(|key| self.state.history.rows.get(key))
            .map_or(0, |row| row.size)
    }

    fn history_reader_stationary(&self) -> bool {
        self.history_read.active.is_none()
            && (self.history_read.parked || self.history_cursor_accepted())
            && !self.open_own_tip()
            && !self.any_damage_awaits_read()
    }

    pub(super) fn poll_history(&mut self, now: Millis, gov: &Governor) -> Option<Step> {
        let state = &self.state.history;
        if self.history_read.io_retry_at.is_some_and(|at| at > now) {
            return None;
        }
        if self.history_read.sweep && !self.state_dirty {
            return Some(self.history_local(HistoryIo::Sweep(state.segment_names())));
        }
        if self.history_probes_suppressed() {
            return None;
        }
        if state.inventory_overflow {
            self.stop_history_capacity();
            return None;
        }
        if self.history_read.active.is_none()
            && self.regression_refresh_due(now)
            && !self.page_retry_after.is_some_and(|at| at > now)
            && gov.admits(now, Lane::Reads)
            && gov.history_read_wait(now, 0).is_none()
        {
            self.relist_owed = Some(RelistWhy::DamagedHistory);
            return Some(self.poll_idle(now, gov));
        }
        if self.history_reader_stationary()
            && !self
                .history_damage_wake(now, gov)
                .is_some_and(|at| at <= now)
        {
            return None;
        }
        if let Some(op) = self.history_read.save_retry.take() {
            return Some(self.history_local(op));
        }
        loop {
            if self.history_read.active.is_none() && !self.begin_history_head(now) {
                self.history_read.parked = true;
                return self
                    .accept_history_cursor()
                    .then(|| self.emit_persist(PersistSlot::Park));
            }
            let walk = self
                .history_read
                .active
                .as_ref()
                .expect("active History walk");
            let Some(key) = walk.key().cloned() else {
                if self.history_read.needs_confirmation {
                    self.fetch_forced = true;
                    return Some(self.poll_idle(now, gov));
                }
                if self.finish_history_head(now) {
                    return Some(self.emit_persist(PersistSlot::Park));
                }
                continue;
            };
            let Some(row) = self.state.history.rows.get(&key).cloned() else {
                self.block_history_head(now);
                continue;
            };
            if row.size > HISTORY_READER_SEALED_MAX as u64 {
                self.block_history_head(now);
                continue;
            }
            if self.state.history.segments.get(&key) == Some(&row)
                && !self.reprobe_cached_segment(&key)
            {
                return Some(self.history_local(HistoryIo::Read {
                    name: row.segment_id(&key),
                    size: row.size,
                }));
            }
            if !gov.admits(now, Lane::Reads) || gov.history_read_wait(now, row.size).is_some() {
                return None;
            }
            if self.history_next_hold(now, gov).is_some() {
                return None;
            }
            let has_room = self.make_segment_room(&key, row.size);
            if !has_room {
                self.stop_history_capacity();
            }
            if self.history_read.sweep {
                return Some(self.emit_persist(PersistSlot::Park));
            }
            if !has_room {
                return None;
            }
            let key = Key::parse_remote(&key.wire_key()).expect("canonical History key");
            let op = RemoteOp::Get { key };
            self.history_read.needs_confirmation = true;
            return Some(self.emit_remote(op.clone(), Outstanding::HistoryGet(op)));
        }
    }

    fn block_history_head(&mut self, now: Millis) {
        if let Some(walk) = self.history_read.active.take() {
            if let Some(key) = walk.key() {
                self.history_read.failed_probes.remove(key);
            }
            self.record_history_damage(
                now,
                walk.head.device(),
                Some(walk.lowest),
                BlockedHead::Unreadable,
            );
        }
    }

    fn block_history_update(&mut self) {
        if let Some(walk) = self.history_read.active.take() {
            let row = self.state.history.rows[&walk.head].clone();
            if let Some(key) = walk.key() {
                self.history_read.failed_probes.remove(key);
            }
            self.park_damage_for_update(walk.head.device());
            self.history_read
                .needs_update
                .insert(walk.head.device().clone(), (walk.head, row));
            self.bump_history_inventory(false);
        }
    }

    fn history_row_changed(&mut self) {
        self.history_read.active = None;
        self.history_read.needs_feed = true;
        self.fetch_forced = true;
    }

    fn stop_history_capacity(&mut self) {
        self.history_read.capacity = true;
        self.notice_once(RoundKind::HistoryEvidenceCapacity, CAPACITY);
    }

    fn make_segment_room(&mut self, key: &HistoryKey, size: u64) -> bool {
        let segments = &self.state.history.segments;
        let existing = segments.get(key).map_or(0, |row| row.size);
        let mut used = segments
            .values()
            .fold(0_u64, |used, row| used.saturating_add(row.size))
            .saturating_sub(existing);
        let active = self
            .history_read
            .active
            .as_ref()
            .expect("active History walk");
        if used.saturating_add(size) <= SEGMENT_CAP {
            return true;
        }
        let latest = latest_history_rows(&self.state.history.rows);
        let (completed, incomplete): (Vec<_>, Vec<_>) = segments
            .keys()
            .filter(|cached| *cached != key && !active.holds(cached))
            .cloned()
            .partition(|cached| {
                latest
                    .get(cached.device())
                    .is_some_and(|(key, row)| current_history_head(&self.state.history, key, row))
            });
        for cached in completed.into_iter().chain(incomplete) {
            let removed = self
                .state
                .history
                .segments
                .remove(&cached)
                .expect("selected cached segment");
            used -= removed.size;
            self.history_read.sweep = true;
            if used.saturating_add(size) <= SEGMENT_CAP {
                break;
            }
        }
        if self.history_read.sweep {
            self.dirty();
        }
        used.saturating_add(size) <= SEGMENT_CAP
    }

    fn history_local(&mut self, op: HistoryIo) -> Step {
        self.outstanding = Some(Outstanding::HistoryLocal(op.clone()));
        Step::Io(Io::Local(LocalOp::History(op)))
    }

    pub(super) fn complete_history_get(&mut self, now: Millis, result: Result<Reply, Fault>) {
        let Some(key) = self
            .history_read
            .active
            .as_ref()
            .and_then(Walk::key)
            .cloned()
        else {
            return;
        };
        let row = &self.state.history.rows[&key];
        match result {
            Ok(Reply::Object {
                version,
                parts: 1,
                body,
            }) if version == row.version => {
                match self.open_history_segment(&key, row, body.bytes()) {
                    Ok(_) => {
                        self.history_read.failed_probes.remove(&key);
                        let op = HistoryIo::Save {
                            name: row.segment_id(&key),
                            bytes: body.bytes().into(),
                        };
                        self.outstanding = Some(Outstanding::HistoryLocal(op));
                    }
                    Err(HistoryOpenError::Refused(Refusal::Newer)) => self.block_history_update(),
                    Err(HistoryOpenError::Refused(Refusal::Invalid)) => {
                        self.block_history_head(now)
                    }
                    Err(HistoryOpenError::RowMismatch) => {
                        self.retry_history_row(now, key, row.clone())
                    }
                }
            }
            Ok(Reply::Object { .. }) | Err(Fault::NotFound) => {
                self.retry_history_row(now, key, row.clone())
            }
            Err(Fault::NoResend { .. }) => self.block_history_head(now),
            Err(Fault::Budget {
                scope: crate::hosted::BudgetScope::File,
                wait,
            }) => {
                let read = Key::parse_remote(&key.wire_key()).expect("canonical History key");
                self.hold_history_key(now, read, crate::hosted::BudgetScope::File, wait);
            }
            _ => {}
        }
    }

    pub(super) fn complete_history_local(
        &mut self,
        now: Millis,
        op: HistoryIo,
        result: Result<LocalReply, crate::local::LocalError>,
    ) {
        if matches!(op, HistoryIo::Sweep(_)) {
            self.history_read.sweep = !matches!(result, Ok(LocalReply::HistorySwept(true)));
            if self.history_read.sweep {
                self.defer_history_io(now);
            } else {
                self.reset_history_io_wait();
            }
            return;
        }
        let Some(key) = self
            .history_read
            .active
            .as_ref()
            .and_then(Walk::key)
            .cloned()
        else {
            return;
        };
        let row = self.state.history.rows[&key].clone();
        match (op, result) {
            (HistoryIo::Read { .. }, Ok(LocalReply::HistoryRead(bytes))) => {
                match bytes.map(|bytes| self.open_history_segment(&key, &row, &bytes)) {
                    Some(Ok(manifest)) => {
                        self.reset_history_io_wait();
                        self.history_read.failed_probes.remove(&key);
                        if !self
                            .history_read
                            .active
                            .as_mut()
                            .expect("active History walk")
                            .take_manifest(manifest, &self.state.history.rows)
                        {
                            self.block_history_head(now);
                        }
                    }
                    Some(Err(HistoryOpenError::Refused(Refusal::Newer))) => {
                        self.block_history_update()
                    }
                    _ => {
                        self.state.history.segments.remove(&key);
                        self.history_read.sweep = true;
                        self.dirty();
                        self.owe_park_persist();
                    }
                }
            }
            (HistoryIo::Save { bytes, .. }, Ok(LocalReply::HistorySaved(true))) => {
                self.reset_history_io_wait();
                let manifest = self
                    .open_history_segment(&key, &row, &bytes)
                    .expect("verified segment");
                self.state.history.segments.insert(key, row);
                self.dirty();
                self.owe_park_persist();
                if !self
                    .history_read
                    .active
                    .as_mut()
                    .expect("active History walk")
                    .take_manifest(manifest, &self.state.history.rows)
                {
                    self.block_history_head(now);
                }
            }
            (op @ HistoryIo::Save { .. }, _) => {
                self.history_read.save_retry = Some(op);
                self.defer_history_io(now);
            }
            _ => self.defer_history_io(now),
        }
    }

    fn defer_history_io(&mut self, now: Millis) {
        let delay = self
            .history_read
            .io_delay
            .saturating_mul(2)
            .clamp(2_000, 60_000);
        self.history_read.io_delay = delay;
        self.history_read.io_retry_at = Some(Millis::from_u64(now.as_u64().saturating_add(delay)));
    }

    fn reset_history_io_wait(&mut self) {
        self.history_read.io_retry_at = None;
        self.history_read.io_delay = 0;
    }

    pub(super) fn open_history_segment(
        &self,
        key: &HistoryKey,
        row: &HistoryRow,
        bytes: &[u8],
    ) -> Result<Manifest, HistoryOpenError> {
        if bytes.len() as u64 != row.size || Sha256::digest(bytes).as_slice() != row.hash {
            return Err(HistoryOpenError::RowMismatch);
        }
        Manifest::open(&self.keys, key, bytes).map_err(HistoryOpenError::Refused)
    }
}

#[cfg(test)]
mod tests;
