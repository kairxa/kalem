use super::super::*;

impl Engine {
    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 248 lines and complexity 40"
    )]
    pub(in crate::engine) fn finalise_view(&mut self, now: Millis) {
        let Some(fetch) = self.fetch.clone() else {
            return;
        };
        if fetch.thin_recheck && fetch.thin_recheck_proven {
            self.thin_recheck_owed = false;
            self.thinning_until = None;
        }
        self.fetch_forced = false;
        self.page_retry_after = None;
        self.retry_open = false;
        self.sched
            .fetch_started(Millis::from_u64(self.fetch_start), self.hosted());
        if fetch.complete_view {
            self.relist_owed = None;
            if fetch.rebuild_view && self.state.history.rebuild_view {
                self.state.history.rebuild_view = false;
                self.dirty();
                self.owe_live_save();
            }
        }
        let fetch_start = Millis::from_u64(self.fetch_start);
        for key in &fetch.missing_seen {
            self.missing_seen.entry(key.clone()).or_insert(fetch_start);
        }
        self.missing_confirmed
            .extend(fetch.missing_confirmed.iter().cloned());
        for key in &fetch.retire_pending {
            if self.state.pending.remove(key).is_some() {
                self.dirty();
            }
        }
        if let Some(resend) = self.resend.clone()
            && let Some(version) = self.matching_resend_version(&fetch, &resend)
        {
            self.confirm_resend(now, &resend, &version, false);
        }
        for (key, row) in &fetch.rows {
            if !fetch.exact_gaps.contains(key)
                && !fetch.fetched.contains_key(key)
                && !fetch.skipped.contains_key(key)
                && self.state.entries.get(key).is_some_and(|entry| {
                    entry.version == row.version
                        || ((!self.hosted() || !fetch.complete_view)
                            && self.is_retired_own_echo(key, &row.version, now))
                })
                && self.state.pending.get(key).is_some_and(|pending| {
                    pending.hold.is_none() && self.is_retired_own_echo(key, &pending.version, now)
                })
            {
                self.state.pending.remove(key);
                self.dirty();
            }
        }
        self.reconcile_history_inventory(now, &fetch);
        self.note_history_release_fetch();
        for key in &fetch.feed_gone {
            if self.contradicted_creates.remove(key).is_some() {
                self.stale_rechecks.remove(key);
            }
        }
        let confirms_epoch = self.caps.needs_write_epoch
            && self.proof_epoch.is_some()
            && fetch.feed_cursor.is_some()
            && (!self.epoch_reconciling || fetch.complete_view);
        if confirms_epoch {
            self.epoch_confirmed = true;
            self.epoch_reconciling = false;
            self.owe_live_save();
            if self.state.history.live_epoch != self.proof_epoch {
                self.state.history.live_epoch.clone_from(&self.proof_epoch);
                self.state.history.clear_head_markers();
                self.dirty();
            }
            self.mark_vouch_stale();
        }
        let mut objects = BTreeMap::new();
        let mut keys: BTreeSet<Key> = fetch.rows.keys().cloned().collect();
        keys.extend(self.state.entries.keys().cloned());
        keys.extend(self.state.pending.keys().cloned());
        for key in &keys {
            if self.unfetched.contains(key)
                && self
                    .resend_info
                    .as_ref()
                    .is_some_and(|info| info.push.key == *key)
                && let Some(row) = fetch.rows.get(key)
            {
                objects.insert(
                    key.clone(),
                    RemoteObject::Unknown {
                        expected: row.version.clone(),
                    },
                );
                continue;
            }
            if let Some(object) = fetch.fetched.get(key) {
                objects.insert(key.clone(), object.clone());
                continue;
            }
            if let Some(object) = fetch.skipped.get(key) {
                objects.insert(key.clone(), object.clone());
                continue;
            }
            let row = fetch.rows.get(key);
            let entry = self.state.entries.get(key);
            match (row, entry) {
                (Some(row), Some(entry))
                    if entry.version == row.version
                        || self.retired_own_echo_row(&fetch, key, now) =>
                {
                    objects.insert(key.clone(), self.cached_or_same(key, entry));
                }
                (Some(row), _) => {
                    if let Some(object) = self
                        .index
                        .get(&(key.clone(), row.version.as_str().to_owned()))
                    {
                        objects.insert(key.clone(), object.clone());
                    } else if fetch.exact_gaps.contains(key) {
                        objects.insert(key.clone(), self.view_object(key, &row.version));
                        self.record_owed_pending(key, &row.version);
                    } else {
                        self.notice(RoundKind::KeyMissedFetch, "a key missed its fetch");
                    }
                }
                (None, Some(entry)) => {
                    if fetch.gone.contains(key) || self.missing_confirmed.contains(key) {
                    } else if !fetch.complete_view && !self.state.pending.contains_key(key) {
                        objects.insert(key.clone(), self.cached_or_same(key, entry));
                    } else if fetch.complete_view {
                    } else if let Some(object) = self
                        .state
                        .pending
                        .get(key)
                        .and_then(|pending| self.cached_known_rollback(key, pending))
                    {
                        objects.insert(key.clone(), object);
                    }
                }
                (None, None) => {}
            }
        }
        self.remote_view = RemoteView {
            objects,
            complete: true,
        };
        if fetch.complete_view {
            self.view_complete_cut = true;
            self.remote_live_keys = fetch
                .rows
                .keys()
                .filter(|key| !fetch.gone.contains(*key))
                .filter_map(|key| crate::crypto::ids::decode_id(key.id()))
                .collect();
        } else if self.view_complete_cut {
            for key in fetch.gone.iter().chain(&fetch.feed_gone) {
                if let Some(id) = crate::crypto::ids::decode_id(key.id()) {
                    self.remote_live_keys.remove(&id);
                }
            }
            for key in fetch.rows.keys() {
                if !fetch.gone.contains(key)
                    && let Some(id) = crate::crypto::ids::decode_id(key.id())
                {
                    self.remote_live_keys.insert(id);
                }
            }
        }
        self.rollback_reread_confirmed.retain(|key| {
            self.remote_view.objects.get(key).is_some_and(|object| {
                matches!(object, RemoteObject::Same { .. })
                    || (plan::verify::known_copy_rollback(key, &self.state, object)
                        && self.doubt_versions.get(key) == Some(object.version()))
            })
        });
        let met_keys: Vec<Key> = self
            .remote_view
            .objects
            .iter()
            .filter_map(|(key, object)| match object {
                RemoteObject::File { meta, .. }
                    if !self.state.history.below_floor(key, &meta.stamp) =>
                {
                    Some(key.clone())
                }
                RemoteObject::Tomb { meta, .. }
                    if !self.state.history.below_floor(key, &meta.stamp) =>
                {
                    Some(key.clone())
                }
                _ => None,
            })
            .collect();
        for key in met_keys {
            self.void_older_consent(&key);
        }
        self.recompute_hidden_rows();
        self.view_time = self.fetch_start;
        let cursor = if self.hosted() {
            fetch.feed_cursor.as_ref().or(fetch.listing_cursor.as_ref())
        } else {
            fetch.listing_cursor.as_ref()
        };
        let excused_echo = self.hosted()
            && !fetch.complete_view
            && fetch
                .rows
                .keys()
                .any(|key| self.retired_own_echo_row(&fetch, key, now));
        if !excused_echo
            && let Some(cursor) = cursor
            && (!self.caps.needs_write_epoch || self.state.cursor.as_ref() != Some(cursor))
        {
            self.state.cursor = Some(cursor.clone());
            if self.caps.needs_write_epoch {
                self.owe_live_save();
            }
            self.dirty();
        }
        for key in fetch.rows.keys().chain(fetch.fetched.keys()) {
            self.clear_remote_missing(key);
        }
        self.date_doubts();
        for (key, (old, read)) in &fetch.exact_pending_reads {
            if !fetch.gone.contains(key)
                && fetch.rows.get(key).is_some_and(|row| &row.version == read)
                && self
                    .state
                    .pending
                    .get(key)
                    .is_some_and(|pending| pending.hold.is_none() && &pending.version == old)
            {
                self.state.pending.remove(key);
                self.dirty();
            }
        }
        self.date_collisions();
        if self.history_authority_held() {
            for (key, object) in &fetch.fetched {
                if matches!(
                    object,
                    RemoteObject::File { .. } | RemoteObject::Tomb { .. }
                ) {
                    self.record_owed_pending(key, object.version());
                }
            }
        }

        let pending = self.state.pending.clone();
        let keep = self.state.bulk_keep.clone();
        let entries = self.state.entries.clone();
        let fetched: BTreeSet<(Key, String)> = fetch
            .fetched
            .iter()
            .filter(|(_, object)| {
                matches!(
                    object,
                    RemoteObject::File { .. } | RemoteObject::Tomb { .. }
                )
            })
            .map(|(key, object)| (key.clone(), object.version().as_str().to_owned()))
            .collect();
        let first_sync = self.bind.first_sync && !self.first_done;
        self.index.retain(|(key, version), _| {
            if keep.contains(key) {
                return true;
            }
            if fetched.contains(&(key.clone(), version.clone())) {
                return true;
            }
            if let Some(entry) = entries.get(key)
                && entry.version.as_str() == version
            {
                return first_sync;
            }
            pending
                .get(key)
                .is_some_and(|pend| pend.version.as_str() == version)
        });
        self.consume_retired_own_echoes(&fetch, now);
        self.plan_after_fetch(now);
    }

    pub(in crate::engine) fn is_retired_own_echo(
        &self,
        key: &Key,
        version: &Version,
        now: Millis,
    ) -> bool {
        self.state
            .entries
            .get(key)
            .is_some_and(|entry| entry.version != *version)
            && self.passed.get(key).is_some_and(|versions| {
                versions.iter().any(|(seen, retired_at)| {
                    seen == version.as_str()
                        && now.as_u64() >= retired_at.as_u64()
                        && now.as_u64() < retired_at.as_u64().saturating_add(60_000)
                })
            })
    }

    pub(in crate::engine) fn retired_own_echo_row(
        &self,
        fetch: &FetchState,
        key: &Key,
        now: Millis,
    ) -> bool {
        (!self.hosted() || !fetch.complete_view)
            && !fetch.exact_gaps.contains(key)
            && !fetch.fetched.contains_key(key)
            && !fetch.skipped.contains_key(key)
            && fetch
                .rows
                .get(key)
                .is_some_and(|row| self.is_retired_own_echo(key, &row.version, now))
    }

    fn consume_retired_own_echoes(&mut self, fetch: &FetchState, now: Millis) {
        let excused: Vec<(Key, String)> = fetch
            .rows
            .iter()
            .filter(|(key, _)| self.retired_own_echo_row(fetch, key, now))
            .map(|(key, row)| (key.clone(), row.version.as_str().to_owned()))
            .collect();
        for (key, version) in excused {
            if let Some(versions) = self.passed.get_mut(&key) {
                versions.retain(|(seen, _)| seen != &version);
            }
        }
        self.passed.retain(|_, versions| {
            versions.retain(|(_, retired_at)| {
                now.as_u64() >= retired_at.as_u64()
                    && now.as_u64() < retired_at.as_u64().saturating_add(60_000)
            });
            !versions.is_empty()
        });
    }

    fn is_older_own_version(&self, key: &Key, object: &RemoteObject) -> bool {
        self.has_history_heads()
            && matches!(object, RemoteObject::Same { .. })
            && plan::verify::floor_unmet(key, &self.state, &self.remote_view)
            && !plan::verify::copy_known(key, &self.state)
    }

    pub(in crate::engine) fn date_older_own_versions(&mut self, at: Millis) {
        if !self.has_history_heads() {
            return;
        }
        for (key, object) in &self.remote_view.objects {
            if !self.is_older_own_version(key, object) {
                continue;
            }
            let fresh = self
                .doubt_versions
                .get(key)
                .is_some_and(|doubted| doubted != object.version());
            if fresh || !self.doubts.contains_key(key) {
                self.doubts.insert(key.clone(), at);
                self.stale_doubts.remove(key);
                self.rollback_reread_confirmed.remove(key);
            }
            self.doubt_versions
                .insert(key.clone(), object.version().clone());
        }
    }

    pub(in crate::engine) fn recompute_hidden_rows(&mut self) {
        if !self.view_complete_cut || !self.has_history_heads() || !self.history_heads_covered() {
            self.hidden_rows = 0;
            return;
        }
        let local_ids: BTreeSet<[u8; 16]> = self
            .local_view
            .as_ref()
            .map(|local| {
                local
                    .files
                    .iter()
                    .filter_map(|(path, found)| {
                        let key = self.keys.key_of(path, &found.ident);
                        crate::crypto::ids::decode_id(key.id())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut count: u32 = 0;
        for id in self.state.history.floors.keys() {
            if self.remote_live_keys.contains(id) || local_ids.contains(id) {
                continue;
            }
            let wire = format!("f/{}", crate::crypto::ids::encode_id(id));
            if let Some(key) = Key::parse(&wire)
                && (self.state.entries.contains_key(&key) || self.state.pending.contains_key(&key))
            {
                continue;
            }
            count = count.saturating_add(1);
        }
        self.hidden_rows = count;
    }

    pub(in crate::engine) fn date_doubts(&mut self) {
        let mut seen: BTreeSet<Key> = BTreeSet::new();
        let mut revived: Vec<Key> = Vec::new();
        for (key, object) in &self.remote_view.objects {
            let repair_known_copy = plan::verify::known_copy_rollback(key, &self.state, object);
            if !repair_known_copy && plan::verify::below_floor(key, &self.state, object) {
                continue;
            }
            if self.is_older_own_version(key, object) {
                seen.insert(key.clone());
                let fresh = self
                    .doubt_versions
                    .get(key)
                    .is_some_and(|doubted| doubted != object.version());
                if fresh || !self.doubts.contains_key(key) {
                    self.doubts
                        .insert(key.clone(), Millis::from_u64(self.fetch_start));
                    self.stale_doubts.remove(key);
                    self.rollback_reread_confirmed.remove(key);
                }
                self.doubt_versions
                    .insert(key.clone(), object.version().clone());
                continue;
            }
            if self.stale_doubts.contains(key)
                && self
                    .state
                    .entries
                    .get(key)
                    .is_some_and(|entry| object.version() == &entry.version)
            {
                revived.push(key.clone());
                continue;
            }
            let (stamp, base) = match object {
                RemoteObject::File { meta, .. } => (Some(&meta.stamp), Some(&meta.base)),
                RemoteObject::Tomb { meta, .. } => (Some(&meta.stamp), Some(&meta.base)),
                _ => (None, None),
            };
            let (Some(stamp), Some(base)) = (stamp, base) else {
                continue;
            };
            let Some(entry) = self.state.entries.get(key) else {
                if self.stale_doubts.contains(key) && self.state.pending.contains_key(key) {
                    revived.push(key.clone());
                }
                continue;
            };
            if object.version() == &entry.version {
                continue;
            }
            seen.insert(key.clone());
            let case_insensitive = self
                .local_view
                .as_ref()
                .is_some_and(|local| local.case_insensitive);
            let silent = plan::verify::same_stamp(stamp, &entry.stamp)
                && match (object, &entry.base) {
                    (RemoteObject::File { meta, .. }, Base::Live { blake3, .. }) => {
                        meta.blake3 == *blake3
                            && plan::same_path(&meta.path, &entry.path, case_insensitive)
                    }
                    (RemoteObject::Tomb { .. }, Base::Tomb) => true,
                    _ => false,
                };
            if silent
                || plan::verify::descends(
                    stamp,
                    base,
                    &entry.stamp,
                    self.relying_on_damage_exception(),
                )
            {
                continue;
            }
            let fresh = self
                .doubt_versions
                .get(key)
                .is_some_and(|doubted| doubted != object.version());
            if fresh || !self.doubts.contains_key(key) {
                self.doubts
                    .insert(key.clone(), Millis::from_u64(self.fetch_start));
                self.stale_doubts.remove(key);
                self.rollback_reread_confirmed.remove(key);
            }
            self.doubt_versions
                .insert(key.clone(), object.version().clone());
            if repair_known_copy
                && self.doubts[key].as_u64().saturating_add(60_000) <= self.fetch_start
                && self.fetch.as_ref().and_then(|fetch| fetch.fetched.get(key)) == Some(object)
            {
                self.rollback_reread_confirmed.insert(key.clone());
            }
        }
        let cleared: Vec<Key> = self
            .doubts
            .keys()
            .filter(|key| {
                if seen.contains(*key) {
                    return false;
                }
                match (
                    self.state.entries.get(*key),
                    self.remote_view.objects.get(*key),
                ) {
                    (Some(entry), Some(object)) => entry.version == *object.version(),
                    _ => false,
                }
            })
            .cloned()
            .collect();
        for key in cleared {
            self.clear_doubt(&key);
        }
        for key in revived {
            self.clear_doubt(&key);
            if !self.state.entries.contains_key(&key)
                || self
                    .state
                    .pending
                    .get(&key)
                    .is_some_and(|pending| pending.version.as_str().is_empty())
            {
                self.state.pending.remove(&key);
            }
            self.dirty();
        }
    }

    pub(in crate::engine) fn date_collisions(&mut self) {
        let mut layout_objects = BTreeMap::new();
        for (key, object) in &self.remote_view.objects {
            if plan::verify::below_floor(key, &self.state, object) {
                continue;
            }
            match object {
                RemoteObject::File { meta, .. } => {
                    layout_objects.insert(
                        key.clone(),
                        plan::types::LayoutObject {
                            path: meta.path.clone(),
                            ident: meta.ident.clone(),
                            children: Vec::new(),
                        },
                    );
                }
                RemoteObject::Same { .. } => {
                    if let Some(entry) = self.state.entries.get(key)
                        && matches!(entry.base, Base::Live { .. })
                    {
                        layout_objects.insert(
                            key.clone(),
                            plan::types::LayoutObject {
                                path: entry.path.clone(),
                                ident: entry.ident.clone(),
                                children: Vec::new(),
                            },
                        );
                    }
                }
                _ => {}
            }
        }
        let ids = plan::layout::collisions(&layout_objects);
        for id in &ids {
            self.collisions
                .entry(id.clone())
                .or_insert_with(|| Millis::from_u64(self.fetch_start));
        }
        self.collisions.retain(|id, _| ids.contains(id));
    }

    pub(in crate::engine) fn layout_objects_now(&self) -> BTreeMap<Key, plan::types::LayoutObject> {
        let mut out = BTreeMap::new();
        for (key, object) in &self.remote_view.objects {
            if plan::verify::below_floor(key, &self.state, object) {
                if let Some(entry) = self.state.entries.get(key)
                    && matches!(entry.base, Base::Live { .. })
                    && !self.state.history.below_floor(key, &entry.stamp)
                {
                    out.insert(
                        key.clone(),
                        plan::types::LayoutObject {
                            path: entry.path.clone(),
                            ident: entry.ident.clone(),
                            children: Vec::new(),
                        },
                    );
                }
                continue;
            }
            match object {
                RemoteObject::File { meta, .. } => {
                    out.insert(
                        key.clone(),
                        plan::types::LayoutObject {
                            path: meta.path.clone(),
                            ident: meta.ident.clone(),
                            children: Vec::new(),
                        },
                    );
                }
                RemoteObject::Same { .. } => {
                    if let Some(entry) = self.state.entries.get(key)
                        && matches!(entry.base, Base::Live { .. })
                    {
                        out.insert(
                            key.clone(),
                            plan::types::LayoutObject {
                                path: entry.path.clone(),
                                ident: entry.ident.clone(),
                                children: Vec::new(),
                            },
                        );
                    }
                }
                _ => {}
            }
        }
        out
    }
}
