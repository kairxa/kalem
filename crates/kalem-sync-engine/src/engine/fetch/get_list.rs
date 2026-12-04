use super::*;

impl Engine {
    pub(super) fn reconcile_blob_rows(&mut self) {
        if self.fetch.is_none() {
            return;
        }
        self.observe_fetch_blobs();
        if self.caps.needs_write_epoch {
            let proven: BTreeSet<String> = self
                .blob_cache
                .keys()
                .filter(|bid| self.blob_proven(bid, ProofUse::Live))
                .cloned()
                .collect();
            self.blob_cache.retain(|bid, _| proven.contains(bid));
        }
    }

    pub(in crate::engine) fn reconcile_get_version(
        &mut self,
        now: Millis,
        key: &Key,
        file: &Key,
        served: Option<&Version>,
    ) -> bool {
        if !self.caps.needs_write_epoch {
            return false;
        }
        let Some(fetch) = self.fetch.as_mut() else {
            return false;
        };
        let expected = if key.is_blob() {
            fetch.blob_rows.get(key).map(|row| &row.version)
        } else {
            fetch.rows.get(key).map(|row| &row.version).or_else(|| {
                self.state
                    .pending
                    .get(key)
                    .filter(|_| !fetch.complete_view && !fetch.feed_gone.contains(key))
                    .map(|pending| &pending.version)
            })
        };
        let Some(expected) = expected else {
            return false;
        };
        if (expected.as_str().is_empty() && served.is_none()) || served == Some(expected) {
            return false;
        }
        if key.is_file()
            && !self.epoch_reconciling
            && self.state.history.rows.is_empty()
            && self.state.history.heads.is_empty()
            && fetch.history_rows.is_empty()
        {
            if fetch.rows.contains_key(key) || self.state.history.exact_gaps.contains_key(file) {
                self.hold_mismatched_get(file);
                return true;
            }
            fetch.exact_gaps.insert(file.clone());
            return false;
        }
        self.range = None;
        if fetch.mismatches.insert(key.clone()) {
            if !fetch.take_restart() {
                self.exhaust_fetch_restarts(now);
                return true;
            }
            fetch.mode = FetchMode::Changes;
            fetch.feed_since.clone_from(&fetch.feed_cursor);
            fetch.get_queue.clear();
        } else {
            self.hold_mismatched_get(file);
        }
        true
    }

    fn hold_mismatched_get(&mut self, file: &Key) {
        self.range = None;
        let version = {
            let Some(fetch) = self.fetch.as_mut() else {
                return;
            };
            fetch.exact_gaps.insert(file.clone());
            fetch.get_queue.pop_front();
            fetch
                .rows
                .get(file)
                .map(|row| row.version.clone())
                .or_else(|| {
                    self.state
                        .pending
                        .get(file)
                        .map(|pending| pending.version.clone())
                })
        };
        if let Some(version) = version {
            let object = self.view_object(file, &version);
            if let Some(fetch) = self.fetch.as_mut() {
                fetch.skipped.insert(file.clone(), object);
            }
        }
        self.note_unfetched(file);
        self.after_get_slot();
    }

    pub(in crate::engine) fn verify_blob_op(&self, key: Key) -> RemoteOp {
        RemoteOp::Get { key }
    }

    pub(super) fn drop_replaced_resend(&mut self) {
        let Some(resend) = self.resend.as_ref() else {
            return;
        };
        let Some(row) = self
            .fetch
            .as_ref()
            .and_then(|fetch| fetch.rows.get(&resend.push.key))
        else {
            return;
        };
        if Self::resend_matches_row(resend, row)
            || matches!(&resend.push.cond, Cond::IfMatch(base) if *base == row.version)
        {
            return;
        }
        self.salvage_unconfirmed();
        self.resend = None;
    }

    fn resend_matches_row(resend: &ResendState, row: &RowVer) -> bool {
        row.hash.as_ref() == Some(resend.sealed.sha256())
            && row.size == resend.sealed.bytes().len() as u64
            && row.parts == 1
    }

    fn salvaged_matches_row(info: &SalvagedWrite, key: &Key, row: &RowVer) -> bool {
        info.push.key == *key
            && info
                .descriptor
                .matches_descriptor(row.hash, row.size, row.parts)
    }

    fn can_skip_resend_get(&self, key: &Key, row: &RowVer) -> bool {
        if self.state.bulk_keep.contains(key)
            || (self.bind.first_sync && !self.first_done && self.first_sync_may_need_body())
        {
            return false;
        }
        self.resend
            .as_ref()
            .is_some_and(|resend| resend.push.key == *key && Self::resend_matches_row(resend, row))
            || self
                .resend_info
                .as_ref()
                .is_some_and(|info| Self::salvaged_matches_row(info, key, row))
    }

    pub(in crate::engine) fn matching_resend_version(
        &self,
        fetch: &FetchState,
        resend: &ResendState,
    ) -> Option<Version> {
        let row = fetch.rows.get(&resend.push.key)?;
        (Self::resend_matches_row(resend, row)
            && self.consistent_resend_row(fetch, &resend.push.key, row))
        .then(|| row.version.clone())
    }

    pub(in crate::engine) fn matching_salvaged_version(
        &self,
        fetch: &FetchState,
        info: &SalvagedWrite,
    ) -> Option<Version> {
        let key = &info.push.key;
        let row = fetch.rows.get(key)?;
        (Self::salvaged_matches_row(info, key, row) && self.consistent_resend_row(fetch, key, row))
            .then(|| row.version.clone())
    }

    fn consistent_resend_row(&self, fetch: &FetchState, key: &Key, row: &RowVer) -> bool {
        !fetch.exact_gaps.contains(key)
            && !self.unfetched.contains(key)
            && !fetch.skipped.contains_key(key)
            && fetch
                .fetched
                .get(key)
                .is_none_or(|object| object.version() == &row.version)
    }

    pub(in crate::engine) fn pending_norow_skip(&self, pending: &Pending) -> Option<RemoteObject> {
        match &pending.hold {
            Some(crate::state::PendingHold::NeedsUpdate { app })
                if *app == self.cfg.app_version =>
            {
                Some(RemoteObject::NeedsUpdate {
                    version: pending.version.clone(),
                })
            }
            Some(crate::state::PendingHold::Unopenable) if !self.retry_open => {
                Some(RemoteObject::Unopenable {
                    version: pending.version.clone(),
                })
            }
            _ => None,
        }
    }

    pub(in crate::engine) fn blob_parked(&self, key: &Key, version: &Version) -> bool {
        self.pointer_bids
            .get(&(key.clone(), version.as_str().to_owned()))
            .and_then(|bid| blob_key(bid))
            .is_some_and(|bkey| self.state.parked.contains_key(&(bkey, Lane::Reads)))
    }

    pub(in crate::engine) fn norow_pending(
        &self,
        key: &Key,
        pending: &Pending,
        queue: &mut VecDeque<GetSlot>,
        skipped: &mut BTreeMap<Key, RemoteObject>,
    ) {
        if self.state.parked.contains_key(&(key.clone(), Lane::Reads))
            || self.blob_parked(key, &pending.version)
        {
            skipped.insert(
                key.clone(),
                RemoteObject::Unopenable {
                    version: pending.version.clone(),
                },
            );
        } else if let Some(held) = self.pending_norow_skip(pending) {
            skipped.insert(key.clone(), held);
        } else {
            queue.push_back(GetSlot::Fetch(key.clone()));
        }
    }

    pub(in crate::engine) fn first_sync_may_need_body(&self) -> bool {
        self.first_choice.is_some()
    }

    pub(in crate::engine) fn doubt_recheck_due(&self, key: &Key, now: Millis) -> bool {
        self.hosted()
            && self.doubts.contains_key(key)
            && !self.stale_doubts.contains(key)
            && !self.state.parked.contains_key(&(key.clone(), Lane::Reads))
            && self
                .doubts
                .get(key)
                .is_some_and(|t0| t0.as_u64().saturating_add(60_000) <= now.as_u64())
            && self
                .doubt_checked
                .get(key)
                .is_none_or(|checked| checked.saturating_add(60_000) <= now.as_u64())
    }

    pub(in crate::engine) fn cached_known_rollback(
        &self,
        key: &Key,
        pending: &Pending,
    ) -> Option<RemoteObject> {
        if pending.hold.is_some()
            || self.doubt_versions.get(key) != Some(&pending.version)
            || self.state.parked.contains_key(&(key.clone(), Lane::Reads))
            || self.blob_parked(key, &pending.version)
        {
            return None;
        }
        let object = self.view_object(key, &pending.version);
        plan::verify::known_copy_rollback(key, &self.state, &object).then_some(object)
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 240 lines and complexity 33"
    )]
    pub(in crate::engine) fn build_get_list(&mut self, now: Millis) {
        let (rows, gone, complete): (BTreeMap<Key, RowVer>, BTreeSet<Key>, bool) =
            match self.fetch.as_ref() {
                Some(fetch) => (fetch.rows.clone(), fetch.gone.clone(), fetch.complete_view),
                None => return,
            };
        let mut keys: BTreeSet<Key> = rows.keys().cloned().collect();
        keys.extend(self.state.entries.keys().cloned());
        keys.extend(self.state.pending.keys().cloned());
        keys.extend(self.stale_rechecks.keys().cloned());
        let mut queue: VecDeque<GetSlot> = VecDeque::new();
        let mut skipped: BTreeMap<Key, RemoteObject> = BTreeMap::new();
        let mut missing_confirm: Vec<Key> = Vec::new();
        let mut drop_pending = BTreeSet::new();
        let mut missing_seen = BTreeSet::new();
        let mut missing_confirmed = BTreeSet::new();
        for key in &keys {
            let listed = rows.get(key);
            if listed.is_some_and(|row| self.can_skip_resend_get(key, row)) {
                continue;
            }
            let entry = self.state.entries.get(key).cloned();
            let pending = self.state.pending.get(key).cloned();
            if self
                .stale_recheck_at(key)
                .is_some_and(|at| at <= now.as_u64())
            {
                if let Some((_, due)) = self.stale_rechecks.get_mut(key) {
                    *due = None;
                }
                if !gone.contains(key)
                    && let Some(pending) = &pending
                {
                    self.norow_pending(key, pending, &mut queue, &mut skipped);
                    continue;
                }
            }
            match (listed, entry) {
                (None, None) => {
                    let Some(pending) = pending else {
                        continue;
                    };
                    if complete {
                        drop_pending.insert(key.clone());
                        continue;
                    }
                    self.norow_pending(key, &pending, &mut queue, &mut skipped);
                }
                (None, Some(entry)) => {
                    if !gone.contains(key) && !complete {
                        if self.state.remote_missing.contains(key)
                            && !self.missing_seen.contains_key(key)
                            && !self.state.parked.contains_key(&(key.clone(), Lane::Reads))
                        {
                            queue.push_back(GetSlot::Confirm(key.clone()));
                        } else if let Some(pending) = pending {
                            if self.cached_known_rollback(key, &pending).is_some() {
                                if self.doubt_recheck_due(key, now) {
                                    self.doubt_checked.insert(key.clone(), now.as_u64());
                                    queue.push_back(GetSlot::Fetch(key.clone()));
                                }
                            } else {
                                self.norow_pending(key, &pending, &mut queue, &mut skipped);
                            }
                        } else if ((self.bind.first_sync
                            && !self.first_done
                            && self.first_sync_may_need_body())
                            || self.state.bulk_keep.contains(key))
                            && !self
                                .index
                                .contains_key(&(key.clone(), entry.version.as_str().to_owned()))
                            && !self.state.parked.contains_key(&(key.clone(), Lane::Reads))
                            && !self.blob_parked(key, &entry.version)
                        {
                            queue.push_back(GetSlot::Fetch(key.clone()));
                        } else if self.has_history_heads() && self.doubt_recheck_due(key, now) {
                            self.doubt_checked.insert(key.clone(), now.as_u64());
                            queue.push_back(GetSlot::Fetch(key.clone()));
                        }
                        continue;
                    }
                    if gone.contains(key) {
                        missing_confirmed.insert(key.clone());
                    }
                    missing_seen.insert(key.clone());
                    if pending.is_some() {
                        if self.state.parked.contains_key(&(key.clone(), Lane::Reads)) {
                            if let Some(pending) = pending {
                                skipped.insert(
                                    key.clone(),
                                    RemoteObject::Unopenable {
                                        version: pending.version,
                                    },
                                );
                            }
                        } else {
                            queue.push_back(GetSlot::Fetch(key.clone()));
                        }
                        continue;
                    }
                    if self.state.parked.contains_key(&(key.clone(), Lane::Reads)) {
                        skipped.insert(
                            key.clone(),
                            RemoteObject::Unopenable {
                                version: entry.version.clone(),
                            },
                        );
                        continue;
                    }
                    let t0 = self
                        .missing_seen
                        .get(key)
                        .map_or(self.fetch_start, |seen| seen.as_u64());
                    if self.hosted()
                        && !gone.contains(key)
                        && !self.missing_confirmed.contains(key)
                        && t0.saturating_add(60_000) <= now.as_u64()
                    {
                        missing_confirm.push(key.clone());
                    }
                }
                (Some(row), entry) => {
                    let retired_echo = (!self.hosted() || !complete)
                        && self.is_retired_own_echo(key, &row.version, now);
                    let verify_pending = entry.as_ref().is_some_and(|entry| {
                        (entry.version == row.version || retired_echo)
                            && pending.as_ref().is_some_and(|pending| {
                                pending.hold.is_none()
                                    && pending.version != row.version
                                    && !self.is_retired_own_echo(key, &pending.version, now)
                            })
                    });
                    let older_recheck =
                        self.has_history_heads() && self.doubt_recheck_due(key, now);
                    if let Some(entry) = entry
                        && (entry.version == row.version || retired_echo)
                        && !verify_pending
                        && !older_recheck
                        && !self.state.bulk_keep.contains(key)
                        && !(self.bind.first_sync
                            && !self.first_done
                            && self.first_sync_may_need_body()
                            && !self
                                .index
                                .contains_key(&(key.clone(), entry.version.as_str().to_owned())))
                    {
                        continue;
                    }
                    if self.state.parked.contains_key(&(key.clone(), Lane::Reads)) {
                        skipped.insert(
                            key.clone(),
                            RemoteObject::Unopenable {
                                version: row.version.clone(),
                            },
                        );
                        continue;
                    }
                    let retry_reget = self.retry_open
                        && pending.as_ref().is_some_and(|pending| {
                            pending.version == row.version
                                && matches!(
                                    pending.hold,
                                    Some(crate::state::PendingHold::Unopenable)
                                )
                        });
                    let update_reget = pending.as_ref().is_some_and(|pending| {
                        pending.version == row.version
                            && matches!(
                                &pending.hold,
                                Some(crate::state::PendingHold::NeedsUpdate { app })
                                    if *app != self.cfg.app_version
                            )
                    });
                    if let Some(pending) = pending {
                        match &pending.hold {
                            Some(crate::state::PendingHold::NeedsUpdate { app })
                                if *app == self.cfg.app_version
                                    && pending.version == row.version =>
                            {
                                skipped.insert(
                                    key.clone(),
                                    RemoteObject::NeedsUpdate {
                                        version: row.version.clone(),
                                    },
                                );
                                continue;
                            }
                            Some(crate::state::PendingHold::Unopenable)
                                if pending.version == row.version && !self.retry_open =>
                            {
                                skipped.insert(
                                    key.clone(),
                                    RemoteObject::Unopenable {
                                        version: row.version.clone(),
                                    },
                                );
                                continue;
                            }
                            _ => {}
                        }
                    }
                    let retired_complete = self.hosted()
                        && complete
                        && self.is_retired_own_echo(key, &row.version, now);
                    let recheck = self.doubt_recheck_due(key, now);
                    if !verify_pending
                        && !recheck
                        && !retry_reget
                        && !update_reget
                        && !retired_complete
                        && self
                            .index
                            .contains_key(&(key.clone(), row.version.as_str().to_owned()))
                    {
                        continue;
                    }
                    if recheck {
                        self.doubt_checked.insert(key.clone(), now.as_u64());
                    }
                    queue.push_back(GetSlot::Fetch(key.clone()));
                }
            }
        }
        for key in missing_confirm {
            queue.push_back(GetSlot::Confirm(key));
        }
        if let Some(fetch) = self.fetch.as_mut() {
            fetch.get_queue = queue;
            fetch.skipped = skipped;
            fetch.retire_pending.extend(drop_pending);
            fetch.missing_seen.extend(missing_seen);
            fetch.missing_confirmed.extend(missing_confirmed);
        }
    }
}
