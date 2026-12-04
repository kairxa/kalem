use super::*;

impl Engine {
    pub(super) fn emit_write(&mut self, op: RemoteOp, slot: PutSlot) -> Step {
        if matches!(slot, PutSlot::Push)
            && matches!(op, RemoteOp::Put { .. } | RemoteOp::UploadComplete { .. })
            && let Some(sending) = self.sending.as_mut()
        {
            sending.commit_emitted = true;
        }
        let fenced = op.is_fenced_write();
        let sent = self.sent_write(&op, &slot);
        self.emit_remote(op, Outstanding::Put { slot, fenced, sent })
    }

    pub fn poll(&mut self, now: Millis, gov: &Governor, rng: &mut dyn FnMut() -> u64) -> Step {
        self.start_poll();
        self.calendar.take(gov);
        self.anchor_history_damage(now);
        let step = self.poll_step(now, gov, rng);
        self.budget_gate(now, gov, step)
    }

    fn poll_step(&mut self, now: Millis, gov: &Governor, _rng: &mut dyn FnMut() -> u64) -> Step {
        if let Some(retry) = self.history_write.unexpected_reserve_until.take()
            && retry > now
        {
            self.history_write.unexpected_reserve_until = Some(retry);
            return Step::Wait(Some(retry));
        }
        self.gov_hosted = gov.policy() == Policy::Hosted;
        if !gov.quota_holds() {
            self.quota_held.clear();
        }
        if !gov.near_cap() {
            self.nearcap_held.clear();
        }
        if !self.epoch_held
            && (self
                .resend
                .as_ref()
                .is_some_and(|send| send.epoch != self.proof_epoch)
                || self
                    .sending
                    .iter()
                    .chain(&self.cycle_staged)
                    .any(|send| send.epoch != self.proof_epoch))
        {
            self.hold_epoch(None);
        }
        if self.stale_upload_due(now) && gov.admits_abort(now) {
            return self.reemit(Outstanding::EpochCleanup);
        }
        if self.epoch_held {
            return if self.stale_upload.is_some() {
                Step::Wait(self.stale_upload_wait(now, gov))
            } else {
                Step::Wait(None)
            };
        }
        if matches!(self.outstanding, Some(Outstanding::HistoryWrite(_))) {
            if let Some(step) = self.emit_history_write(now, gov) {
                return step;
            }
            self.outstanding = None;
        }
        if let Some(Outstanding::HistoryGet(op)) = &self.outstanding
            && self.budget_hold(now, gov, &self.budget_send(op)).is_some()
        {
            self.outstanding = None;
        }
        if let Some(out) = self.outstanding.clone() {
            return self.reemit(out);
        }
        if self.park_owed && !self.persist_blocked {
            self.park_owed = false;
            return self.emit_persist(PersistSlot::Park);
        }
        if let Some(ask) = self.pending_ask.clone()
            && !self.history_plan_blocked()
        {
            self.pending_ask = None;
            return Step::Ask(ask);
        }
        if self.persist_blocked {
            if self
                .persist_until
                .is_some_and(|until| until <= now.as_u64())
            {
                return self.emit_persist(PersistSlot::Retry);
            }
            return Step::Wait(self.next_wake(now, gov));
        }
        if !self.first_cleanup_blocked && !self.state.first_sync_cleanup.is_empty() {
            let files = self.state.first_sync_cleanup.iter().cloned().collect();
            let out = Outstanding::CleanFirstSync(files);
            self.outstanding = Some(out.clone());
            return self.reemit(out);
        }
        match self.stage {
            Stage::Idle => self.poll_idle(now, gov),
            Stage::Fetch => self.poll_fetch(now, gov),
            Stage::Local => self.poll_local(now, gov),
            Stage::Execute => self.poll_execute(now, gov),
        }
    }

    pub(super) fn poll_idle(&mut self, now: Millis, gov: &Governor) -> Step {
        if self.idle_paused() {
            return Step::Wait(None);
        }
        let first_recheck = std::mem::take(&mut self.first_recheck);
        let fetch = !first_recheck && self.fetch_needed(now) && gov.admits(now, Lane::Reads);
        let scan = self.sched.scan_due(now);
        let release_needs_fetch = self.history_release_needs_fetch();
        let push =
            !fetch && !release_needs_fetch && self.push_armed(now) && gov.admits(now, Lane::Writes);
        let unstash = std::mem::replace(&mut self.unstash_owed, false);
        let history_release = self.history_release_ready() && !release_needs_fetch;
        if !self.booted || fetch || scan || push || unstash || first_recheck || history_release {
            self.start_round(now, fetch);
            self.round_first_recheck = first_recheck;
            return self.poll(now, gov, &mut || 0);
        }
        if !self.fetch_needed(now)
            && !self.sched.hint_pending()
            && let Some(step) = self.poll_history(now, gov)
        {
            return step;
        }
        if let Some(step) = self.poll_history_write(now, gov) {
            return step;
        }
        Step::Wait(self.next_wake(now, gov))
    }

    fn idle_paused(&self) -> bool {
        self.relist_paused || matches!(self.state.pause, Some(Pause::DifferentBook))
    }

    #[must_use]
    pub fn live_work_due(&self, now: Millis, gov: &Governor) -> bool {
        if self
            .history_write
            .unexpected_reserve_until
            .is_some_and(|retry| retry > now)
        {
            return false;
        }
        if self.stale_upload_due(now) && gov.admits_abort(now) {
            return true;
        }
        if self.epoch_held {
            return false;
        }
        if self.persist_blocked {
            return self
                .persist_until
                .is_some_and(|until| until <= now.as_u64());
        }
        if self.idle_paused() {
            return false;
        }
        self.stage != Stage::Idle
            || (self.pending_ask.is_some() && !self.history_plan_blocked())
            || (self.history_release_ready() && !self.history_release_needs_fetch())
            || self.park_owed
            || !self.booted
            || (self.fetch_needed(now) && gov.admits(now, Lane::Reads))
            || (!self.history_release_needs_fetch()
                && self.push_armed(now)
                && gov.admits(now, Lane::Writes))
            || self.sched.scan_due(now)
    }

    pub(super) fn push_armed(&self, now: Millis) -> bool {
        self.sched
            .due_paths(now)
            .iter()
            .any(|path| self.push_path_actionable(now, path))
    }

    pub(super) fn push_path_actionable(&self, now: Millis, path: &str) -> bool {
        if self.clock_exhausted()
            || self.awaiting_write_epoch()
            || self.writes_paused(now)
            || self.history_authority_held()
            || matches!(
                self.state.pause,
                Some(Pause::BulkDelete { .. } | Pause::FirstSync { .. } | Pause::DifferentBook)
            )
        {
            return false;
        }
        if self.sched.is_held(path)
            || self.apply_failed_cooldown.contains_key(path)
            || self.quota_held.contains(path)
            || self.nearcap_held.contains(path)
        {
            return false;
        }
        self.push_suppressed_epoch
            .get(path)
            .is_none_or(|dropped| *dropped != self.change_epoch)
    }

    pub(super) fn fenced_writes_stopped(&self, now: Millis) -> bool {
        self.clock_exhausted() || self.awaiting_write_epoch() || self.writes_paused(now)
    }

    pub(super) fn awaiting_write_epoch(&self) -> bool {
        self.caps.needs_write_epoch && !self.epoch_confirmed
    }

    pub(super) fn writes_paused(&self, now: Millis) -> bool {
        self.thin_recheck_owed || self.thinning_until.is_some_and(|until| until > now)
    }

    fn thin_recheck_due(&self, now: Millis) -> bool {
        !self.epoch_held
            && self.thin_recheck_owed
            && self.thinning_until.is_none_or(|until| until <= now)
    }

    pub(super) fn skip_until_change(&mut self, sending: &Sending) {
        self.push_suppressed_epoch
            .insert(sending.push.path.clone(), self.change_epoch);
        if !sending.local_path.is_empty() && sending.local_path != sending.push.path {
            self.push_suppressed_epoch
                .insert(sending.local_path.clone(), self.change_epoch);
        }
    }

    pub(super) fn drop_claims_behind_hold(&mut self, now: Millis, vacater: &Push) {
        let mut kept = VecDeque::with_capacity(self.queue.len());
        let mut dropped = Vec::new();
        for push in self.queue.drain(..) {
            let released = plan::sender::is_claim(&push, &self.state)
                && plan::sender::vacates(vacater, &self.state, &fold_path(&push.path));
            if !released {
                kept.push_back(push);
                continue;
            }
            dropped.push(push);
        }
        self.queue = kept;
        for push in &dropped {
            self.note_push_again(now, push);
        }
    }

    pub(super) fn idle_claims_behind(&mut self, vacater: &Push) {
        let mut kept = VecDeque::with_capacity(self.queue.len());
        for push in self.queue.drain(..) {
            let released = plan::sender::is_claim(&push, &self.state)
                && plan::sender::vacates(vacater, &self.state, &fold_path(&push.path));
            if released {
                self.push_suppressed_epoch
                    .insert(push.path.clone(), self.change_epoch);
            } else {
                kept.push_back(push);
            }
        }
        self.queue = kept;
    }

    pub(super) fn hold_staged_cycle(&mut self, now: Millis, member: &Key) {
        if self.cycle_staged.is_empty() {
            return;
        }
        self.cycle_held.insert(member.clone());
        let staged: Vec<Sending> = self.cycle_staged.drain(..).collect();
        for sending in &staged {
            self.cycle_held.insert(sending.push.key.clone());
            self.note_push_again(now, &sending.push);
        }
    }

    pub(super) fn park_over_max(&mut self, now: Millis, key: Key, max: u64, push: &Push) {
        self.state.parked.insert(
            (key, Lane::Writes),
            crate::state::Park {
                status: 413,
                max: Some(max),
                app: self.cfg.app_version.clone(),
            },
        );
        self.dirty();
        self.owe_park_persist();
        self.notice(RoundKind::WritesParked413, "writes parked until they fit");
        self.drop_claims_behind_hold(now, push);
        self.sending = None;
    }

    pub(super) fn note_push_again(&mut self, now: Millis, push: &Push) {
        let view = self.local_view.clone();
        let path = view
            .as_ref()
            .and_then(|seen| {
                let holder_map = plan::scope::holders(seen, &self.state, &self.keys);
                let verdicts = plan::scope::judge(seen, &self.state);
                plan::scope::local_for_key(
                    &push.key,
                    seen,
                    &self.state,
                    &self.keys,
                    &holder_map,
                    &verdicts,
                )
            })
            .unwrap_or_else(|| push.path.clone());
        self.sched.note_change(now, &path, SchedOrigin::Unknown);
    }

    pub(super) fn sealed_old_size(&self, push: &Push) -> Option<u64> {
        match &push.cond {
            Cond::IfNoneMatchAny => Some(0),
            Cond::IfMatch(version) => self
                .state
                .entries
                .get(&push.key)
                .filter(|entry| &entry.version == version)
                .and_then(|entry| entry.sealed_size),
        }
    }

    pub(super) fn plaintext_adds(&self, push: &Push) -> bool {
        let Cond::IfMatch(version) = &push.cond else {
            return true;
        };
        let old = self
            .state
            .entries
            .get(&push.key)
            .filter(|entry| &entry.version == version)
            .and_then(|entry| match entry.base {
                Base::Live { size, .. } => Some(size),
                Base::Tomb => None,
            });
        match (push.size, old) {
            (Some(new), Some(old)) => new > old,
            _ => true,
        }
    }

    pub(super) fn sealed_quota_held(
        &self,
        gov: &Governor,
        push: &Push,
        sealed_len: u64,
        is_blob: bool,
    ) -> bool {
        let (adds, create, tombstone) = if is_blob {
            (true, true, false)
        } else if push.blake3.is_none() {
            (false, false, true)
        } else {
            let adds = match self.sealed_old_size(push) {
                Some(old) => sealed_len > old,
                None => self.plaintext_adds(push),
            };
            (adds, push.base.is_none(), false)
        };
        !gov.quota_admits(class_of(&push.path), adds, create, tombstone)
    }

    pub(super) fn note_quota_held(
        &mut self,
        now: Millis,
        gov: &Governor,
        push: &Push,
        local_path: &str,
    ) {
        let held = if gov.quota_holds() {
            &mut self.quota_held
        } else {
            &mut self.nearcap_held
        };
        held.insert(push.path.clone());
        if !local_path.is_empty() {
            held.insert(local_path.to_owned());
        }
        self.drop_claims_behind_hold(now, push);
    }

    pub(super) fn cycle_fellow_unready(&self, push: &Push, now: Millis) -> bool {
        let mut all: Vec<Push> = self.queue.iter().cloned().collect();
        all.push(push.clone());
        let in_cycle = plan::sender::claim_cycles(&all, &self.state);
        if !in_cycle.contains(&push.key) {
            return false;
        }
        self.queue.iter().any(|fellow| {
            fellow.key != push.key
                && in_cycle.contains(&fellow.key)
                && self.due_gated(fellow)
                && !self.push_due(fellow, now)
        })
    }

    pub(super) fn fetch_needed(&self, now: Millis) -> bool {
        if matches!(
            self.state.pause,
            Some(Pause::NoResend { .. } | Pause::DifferentBook)
        ) {
            return false;
        }
        if self.page_retry_after.is_some_and(|until| until > now) {
            return false;
        }
        if self.thin_recheck_due(now)
            || !self.booted
            || self.fetch_forced
            || self.relist_owed.is_some()
            || self.state.history.rebuild_view
            || self.history_release_needs_fetch()
        {
            return true;
        }
        if self.hosted() {
            if self.sched.fetch_due(now, true) {
                return true;
            }
            if self.stale_rechecks.keys().any(|key| {
                self.stale_recheck_at(key)
                    .is_some_and(|at| at <= now.as_u64())
            }) {
                return true;
            }
            self.doubts
                .keys()
                .any(|key| self.doubt_recheck_due(key, now))
        } else {
            self.sched.fetch_due(now, false)
        }
    }

    pub(super) fn stale_recheck_at(&self, key: &Key) -> Option<u64> {
        let (_, due) = self.stale_rechecks.get(key)?;
        if self.state.parked.contains_key(&(key.clone(), Lane::Reads)) {
            return None;
        }
        *due
    }

    pub(super) fn cached_view_time(&self, now: Millis) -> u64 {
        if self.hosted() && !self.sched.hint_pending() {
            now.as_u64()
        } else {
            self.view_time
        }
    }

    pub(super) fn start_round(&mut self, now: Millis, fetch: bool) {
        self.round_fetched = fetch;
        self.round_first_recheck = false;
        self.first_round_progress = false;
        self.first_cleanup_blocked = false;
        self.apply_failed_cooldown
            .retain(|_, (at, _)| at.saturating_add(SCAN_EVERY_MS) > now.as_u64());
        let parked = &self.apply_failed_cooldown;
        self.failed_keys
            .retain(|_, paths| paths.iter().any(|path| parked.contains_key(path)));
        self.sched.consume_stale();
        self.fetch_forced |= !self.booted;
        self.booted = true;
        self.plan = None;
        self.queue.clear();
        self.sending = None;
        self.cycle_probe = None;
        self.cycle_staged.clear();
        self.cycle_held.clear();
        self.retry_get_412 = false;
        self.retry_blob_412 = None;
        self.range = None;
        self.upload_recreated.clear();
        self.range_restarted.clear();
        self.fetched_sealed.clear();
        self.sub = ExecSub::Pre;
        self.local_ready = false;
        self.scanned = false;
        self.fetch_start = if fetch {
            now.as_u64()
        } else {
            self.cached_view_time(now)
        };
        if fetch {
            self.replanned_412.clear();
            let damage_probe = self.relist_owed == Some(RelistWhy::DamagedHistory);
            let mode = if self.hosted()
                && !self.epoch_reconciling
                && (damage_probe || self.relist_owed.is_none())
            {
                FetchMode::Changes
            } else {
                FetchMode::List
            };
            let since = if damage_probe {
                None
            } else {
                self.starting_feed_cursor()
            };
            let complete_view = mode == FetchMode::List || since.is_none();
            let mut attempt = FetchState::new(mode, complete_view);
            attempt.thin_recheck = self.thin_recheck_due(now);
            attempt.feed_since = since;
            attempt.rebuild_view = self.state.history.rebuild_view;
            attempt.damage_probe = damage_probe;
            self.fetch = Some(attempt);
            self.unfetched.clear();
            self.view_ready = false;
            self.stage = Stage::Fetch;
        } else {
            self.build_cached_view();
            self.date_older_own_versions(Millis::from_u64(self.fetch_start));
            self.view_ready = true;
            self.stage = Stage::Local;
        }
    }

    pub(super) fn cached_or_same(&self, key: &Key, entry: &Entry) -> RemoteObject {
        if self.bind.first_sync
            && !self.first_done
            && let Some(object) = self
                .index
                .get(&(key.clone(), entry.version.as_str().to_owned()))
        {
            object.clone()
        } else {
            RemoteObject::Same {
                version: entry.version.clone(),
            }
        }
    }

    pub(super) fn view_object(&self, key: &Key, version: &Version) -> RemoteObject {
        if let Some(entry) = self.state.entries.get(key)
            && &entry.version == version
        {
            return self.cached_or_same(key, entry);
        }
        if let Some(object) = self.index.get(&(key.clone(), version.as_str().to_owned())) {
            return object.clone();
        }
        if let Some(pending) = self.state.pending.get(key)
            && &pending.version == version
        {
            if self.state.parked.contains_key(&(key.clone(), Lane::Reads))
                || self.blob_parked(key, version)
            {
                return RemoteObject::Unopenable {
                    version: version.clone(),
                };
            }
            if let Some(held) = self.pending_norow_skip(pending) {
                return held;
            }
        }
        RemoteObject::Unknown {
            expected: version.clone(),
        }
    }

    pub(super) fn build_cached_view(&mut self) {
        let mut versions = BTreeMap::new();
        for (key, entry) in &self.state.entries {
            if !self.missing_confirmed.contains(key) {
                versions.insert(key.clone(), entry.version.clone());
            }
        }
        for (key, pending) in &self.state.pending {
            if self.missing_confirmed.contains(key) {
                continue;
            }
            if !pending.version.as_str().is_empty() {
                versions.insert(key.clone(), pending.version.clone());
            }
        }
        self.remote_view = RemoteView {
            objects: versions
                .into_iter()
                .map(|(key, version)| {
                    let object = self.view_object(&key, &version);
                    (key, object)
                })
                .collect(),
            complete: true,
        };
    }

    pub fn abort_round(&mut self) {
        self.forget_held_push();
        self.fetch = None;
        self.verify_blob = None;
        self.plan = None;
        self.queue.clear();
        self.sending = None;
        self.cycle_probe = None;
        self.cycle_staged.clear();
        self.retry_get_412 = false;
        self.retry_blob_412 = None;
        self.range = None;
        self.outstanding = None;
        self.post_apply_scan = false;
        self.sub = ExecSub::Pre;
        self.stage = Stage::Idle;
    }

    pub fn wake(&self, now: Millis, gov: &Governor) -> Option<Millis> {
        self.next_wake(now, gov)
    }

    pub(super) fn end_round(&mut self, now: Millis) {
        let writes_deferred = self.clock_exhausted()
            || self.awaiting_write_epoch()
            || self.writes_paused(now)
            || self.history_plan_deferred();
        let gated = writes_deferred
            || matches!(
                self.state.pause,
                Some(Pause::BulkDelete { .. } | Pause::FirstSync { .. } | Pause::DifferentBook)
            );
        self.first_recheck = !gated
            && self.bind.first_sync
            && !self.first_done
            && self.first_choice.is_some()
            && (!self.round_first_recheck || self.first_round_progress)
            && self.plan.as_ref().is_some_and(|plan| {
                plan.ask.is_none() && (!plan.apply.ops.is_empty() || !plan.push.is_empty())
            });
        let quiet = !gated && self.plan.as_ref().is_some_and(plan_settles);
        if quiet {
            self.calendar.last_settled = Some(self.calendar.wall_at(now));
            self.note_settled_round();
            if !self.catch_up && self.local_view.as_ref().is_some_and(|view| view.complete) {
                self.needs_reconciliation = false;
            }
        }
        self.plan = None;
        self.queue.clear();
        self.sending = None;
        self.cycle_probe = None;
        self.cycle_staged.clear();
        self.retry_get_412 = false;
        self.retry_blob_412 = None;
        self.stage = Stage::Idle;
        self.sub = ExecSub::Pre;
        if !writes_deferred {
            self.sched.consume_immediate();
        }
    }

    #[allow(
        clippy::cognitive_complexity,
        reason = "legibility ratchet: existing function with complexity 31"
    )]
    pub(super) fn next_wake(&self, now: Millis, gov: &Governor) -> Option<Millis> {
        if let Some(retry) = self
            .history_write
            .unexpected_reserve_until
            .filter(|retry| *retry > now)
        {
            return Some(retry);
        }
        let mut at: Option<u64> = None;
        let mut take = |time: u64| {
            at = Some(at.map_or(time, |best| best.min(time)));
        };
        let round_held = self.push_held();
        if !self.history_release_needs_fetch()
            && gov.admits(now, Lane::Writes)
            && !round_held
            && let Some(wake) = self
                .sched
                .next_push_wake(now, |path| self.push_path_actionable(now, path))
        {
            take(wake.as_u64());
        }
        let fetch_paused = matches!(
            self.state.pause,
            Some(Pause::NoResend { .. } | Pause::DifferentBook)
        );
        if !fetch_paused && let Some(until) = self.thinning_until.filter(|until| *until > now) {
            take(until.as_u64());
        }
        if !fetch_paused && let Some(until) = self.page_retry_after.filter(|until| *until > now) {
            take(until.as_u64());
        } else if !fetch_paused && !round_held && gov.admits(now, Lane::Reads) {
            if self.sched.fetch_due(now, self.hosted()) {
                take(now.as_u64());
            } else if let Some(fetch) = self.sched.next_fetch(self.hosted()) {
                take(fetch);
            }
            if self.thin_recheck_due(now)
                || self.fetch_forced
                || self.relist_owed.is_some()
                || self.state.history.rebuild_view
                || self.history_release_needs_fetch()
            {
                take(now.as_u64());
            }
            if self.hosted() {
                for key in self.stale_rechecks.keys() {
                    if let Some(at) = self.stale_recheck_at(key) {
                        take(at);
                    }
                }
                for (key, t0) in &self.doubts {
                    if self.stale_doubts.contains(key) {
                        continue;
                    }
                    if self.state.parked.contains_key(&(key.clone(), Lane::Reads)) {
                        continue;
                    }
                    let due = t0.as_u64().saturating_add(60_000);
                    let checked = self
                        .doubt_checked
                        .get(key)
                        .map(|at| at.saturating_add(60_000))
                        .unwrap_or(0);
                    take(due.max(checked));
                }
            }
        }
        if !round_held && let Some(wake) = self.sched.next_scan_wake(now) {
            take(wake.as_u64());
        }
        for lane in [Lane::Reads, Lane::Writes] {
            if let Some(until) = gov.wait_until(now, lane) {
                take(until.as_u64());
            }
        }
        if self.stale_upload_due(now) && gov.admits_abort(now) {
            take(now.as_u64());
        } else if self.stale_upload.is_some() {
            if let Some(until) = self.stale_upload_wait(now, gov) {
                take(until.as_u64());
            }
        } else if self
            .sending
            .as_ref()
            .and_then(|live| live.upload.as_ref())
            .is_some_and(|upload| upload.aborting.is_some())
            && let Some(until) = gov.wait_until_abort(now)
        {
            take(until.as_u64());
        }
        let sealed = (self.sending.as_ref().and_then(|live| live.sealed.as_ref()))
            .into_iter()
            .chain(self.resend.as_ref().map(|resend| &resend.sealed));
        for sealed in sealed {
            if let Some(until) = gov.budget_hold(now, Lane::Writes, sealed.bytes().len() as u64) {
                take(until.as_u64());
            }
        }
        for until in self.file_hold_ends(now) {
            take(until.as_u64());
        }
        if let Some(until) = self
            .history_wake(now, gov)
            .into_iter()
            .chain(self.history_write_wake(now, gov))
            .min()
        {
            take(until.as_u64());
        }
        if let Some(until) = self.persist_until {
            take(until);
        }
        let different_book = matches!(self.state.pause, Some(Pause::DifferentBook));
        if (self.park_owed
            || self.unstash_owed
            || self.first_recheck
            || (self.history_release_ready() && !self.history_release_needs_fetch()))
            && self.stage == Stage::Idle
            && !self.persist_blocked
            && !different_book
        {
            take(now.as_u64());
        }
        debug_assert!(
            at.is_some()
                || self.relist_paused
                || self.epoch_held
                || self.state.pause.is_some()
                || self.persist_blocked
                || gov.stopped().is_some()
                || self.history_hold().is_some()
                || !(self.fetch_needed(now)
                    || self.push_armed(now)
                    || self.sched.scan_due(now)
                    || self.stale_upload.is_some()),
            "actionable work needs a wake"
        );
        at.map(|time| Millis::from_u64(time.max(now.as_u64())))
    }
}
