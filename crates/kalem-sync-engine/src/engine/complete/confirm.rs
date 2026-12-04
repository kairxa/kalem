use super::super::*;

impl Engine {
    pub(in crate::engine) fn confirm_sending(
        &mut self,
        now: Millis,
        sending: &Sending,
        version: &Version,
    ) {
        let stamp = sending.stamp.clone().expect("stamped");
        let sealed_len = sending
            .sealed
            .as_ref()
            .map(|sealed| sealed.bytes().len() as u64);
        let confirmed = self.confirm_push(
            now,
            &Confirmed {
                push: &sending.push,
                sent_path: &sending.sent_path,
                local_path: &sending.local_path,
                stamp: &stamp,
                version,
                sealed_len,
                observed_change: sending.observed_change,
            },
            true,
        );
        if !confirmed {
            self.salvage_unconfirmed();
            self.hold_staged_cycle(now, &sending.push.key);
            self.rescan_after_rejected_confirm();
            return;
        }
        self.dirty();
    }

    pub(in crate::engine) fn confirm_resend(
        &mut self,
        now: Millis,
        resend: &ResendState,
        version: &Version,
        own_ack: bool,
    ) {
        let confirmed = self.confirm_push(
            now,
            &Confirmed {
                push: &resend.push,
                sent_path: &resend.sent_path,
                local_path: &resend.local_path,
                stamp: &resend.stamp,
                version,
                sealed_len: Some(resend.sealed.bytes().len() as u64),
                observed_change: resend.observed_change,
            },
            own_ack,
        );
        if !confirmed {
            self.salvage_unconfirmed();
            self.resend = None;
            self.rescan_after_rejected_confirm();
            return;
        }
        self.resend = None;
    }

    pub(in crate::engine) fn clear_confirmed_salvage(&mut self, key: &Key, stamp: &Stamp) {
        if self
            .resend_info
            .as_ref()
            .is_some_and(|info| &info.push.key == key && &info.descriptor.stamp == stamp)
        {
            self.resend_info = None;
        }
    }

    pub(in crate::engine) fn confirm_salvaged_row(
        &mut self,
        now: Millis,
        fetch: &FetchState,
        heads_ready: bool,
    ) {
        let Some(info) = self.resend_info.clone() else {
            return;
        };
        let Some(version) = self.matching_salvaged_version(fetch, &info) else {
            return;
        };
        let done = Confirmed {
            push: &info.push,
            stamp: &info.descriptor.stamp,
            version: &version,
            sealed_len: Some(info.descriptor.size),
            sent_path: &info.sent_path,
            local_path: &info.local_path,
            observed_change: info.observed_change,
        };
        if !heads_ready {
            self.record_owed_pending(&info.push.key, &version);
        }
        if !heads_ready || !self.confirm_push(now, &done, false) {
            self.unfetched.insert(info.push.key);
        }
    }

    fn confirm_push(&mut self, now: Millis, done: &Confirmed<'_>, own_ack: bool) -> bool {
        let push = done.push;
        if self.state.history.below_floor(&push.key, done.stamp) {
            #[cfg(any(test, feature = "sim"))]
            {
                self.recheck_adopt_rejects += 1;
            }
            self.record_owed_pending(&push.key, done.version);
            return false;
        }
        if push.blake3.is_none() && push.base.is_some() {
            self.quota_delete = true;
            self.quota_held.clear();
            self.nearcap_held.clear();
        }
        let entry = Self::entry_for_push(
            push,
            done.sent_path,
            done.stamp,
            done.version,
            done.sealed_len,
        );
        self.observe_live(&push.key, done.stamp, own_ack);
        self.void_older_consent(&push.key);
        if self.view_complete_cut
            && let Some(id) = crate::crypto::ids::decode_id(push.key.id())
        {
            self.remote_live_keys.insert(id);
        }
        if let Some(old) = self.state.entries.get(&push.key)
            && old.version != *done.version
            && old.stamp.device == self.state.device
        {
            let retired = self.passed.entry(push.key.clone()).or_default();
            retired.retain(|(seen, _)| seen != old.version.as_str());
            if retired.len() >= 64 {
                retired.pop_front();
            }
            retired.push_back((old.version.as_str().to_owned(), now));
        }
        if let Some(versions) = self.passed.get_mut(&push.key) {
            versions.retain(|(seen, _)| seen != done.version.as_str());
        }
        self.store_entry(now, &push.key, entry);
        self.first_round_progress = true;
        self.confirm_first_sync_stage(push, done.local_path);
        self.clear_remote_missing(&push.key);
        self.note_confirmed(done.local_path, done.observed_change);
        self.state.pending.remove(&push.key);
        self.clear_doubt(&push.key);
        self.note_key_landed(&push.key);
        self.clear_confirmed_salvage(&push.key, done.stamp);
        self.retire_confirmed_placement(push);
        self.recompute_hidden_rows();
        self.dirty();
        true
    }

    fn retire_confirmed_placement(&mut self, push: &Push) {
        let case_insensitive = self
            .local_view
            .as_ref()
            .is_some_and(|local| local.case_insensitive);
        if push.reason == PushReason::Place
            || self.state.applying.get(&push.key).is_some_and(|record| {
                self.state.entries.get(&push.key).is_some_and(|entry| {
                    plan::applying::placement_confirmed(record, entry, case_insensitive)
                })
            })
        {
            self.state.applying.remove(&push.key);
        }
    }

    pub(super) fn clear_remote_missing(&mut self, key: &Key) {
        self.missing_seen.remove(key);
        self.missing_confirmed.remove(key);
        self.missing_reupload.remove(key);
        self.dismissed_missing.remove(key);
        if self.state.remote_missing.remove(key) {
            self.dirty();
        }
    }

    fn entry_for_push(
        push: &Push,
        sent_path: &str,
        stamp: &Stamp,
        version: &Version,
        sealed_len: Option<u64>,
    ) -> Entry {
        let base = match push.blake3 {
            Some(blake3) => Base::Live {
                blake3,
                size: push.size.unwrap_or(0),
            },
            None => Base::Tomb,
        };
        Entry {
            path: sent_path.to_owned(),
            version: version.clone(),
            stamp: stamp.clone(),
            base,
            ident: push.ident.clone(),
            sealed_size: sealed_len,
        }
    }

    pub(in crate::engine) fn clear_doubt(&mut self, key: &Key) {
        self.doubts.remove(key);
        self.doubt_versions.remove(key);
        self.stale_doubts.remove(key);
        self.doubt_checked.remove(key);
        self.rollback_reread_confirmed.remove(key);
        self.contradicted_creates.remove(key);
    }

    pub(in crate::engine) fn note_key_landed(&mut self, key: &Key) {
        if self.state.bulk_keep.remove(key) {
            self.dirty();
        }
    }

    pub(in crate::engine) fn put_entry(&mut self, now: Millis, key: &Key, entry: Entry) {
        self.observe_live(key, &entry.stamp, false);
        self.store_entry(now, key, entry);
    }

    fn store_entry(&mut self, now: Millis, key: &Key, mut entry: Entry) {
        self.count_upload(now, key, &entry);
        if self.state.entries.get(key).is_none_or(|old| {
            old.version != entry.version || old.path != entry.path || old.base != entry.base
        }) {
            self.vacated_entries.remove(key);
            self.stale_rechecks.remove(key);
        }
        if entry.sealed_size.is_none() {
            let from_row = self
                .fetch
                .as_ref()
                .and_then(|fetch| fetch.rows.get(key))
                .filter(|row| row.version == entry.version)
                .map(|row| row.size);
            let from_body = self
                .fetched_sealed
                .get(&(key.clone(), entry.version.as_str().to_owned()))
                .copied();
            entry.sealed_size = from_row.or(from_body);
        }
        let held = entry.ident.is_none() && match entry.base {
            Base::Live { blake3, .. } => entry.stamp.device != self.state.device
                || (self.state.opaque_hold.contains(key)
                    && self.state.entries.get(key).is_some_and(
                        |old| matches!(old.base, Base::Live { blake3: was, .. } if was == blake3),
                    )),
            Base::Tomb => false,
        };
        if held {
            self.state.opaque_hold.insert(key.clone());
        } else {
            self.state.opaque_hold.remove(key);
        }
        self.state.entries.insert(key.clone(), entry);
    }

    pub(in crate::engine) fn absorb(&mut self, stamp: &Stamp) {
        if stamp.counter > self.state.lamport {
            self.state.lamport = stamp.counter;
            self.dirty();
        }
    }

    pub(in crate::engine) fn confirm_sending_412(
        &mut self,
        now: Millis,
        sending: &Sending,
        version: &Version,
    ) {
        let stamp = sending.stamp.clone().expect("stamped");
        let sealed_len = sending
            .sealed
            .as_ref()
            .map(|sealed| sealed.bytes().len() as u64);
        let confirmed = self.confirm_push(
            now,
            &Confirmed {
                push: &sending.push,
                sent_path: &sending.sent_path,
                local_path: &sending.local_path,
                stamp: &stamp,
                version,
                sealed_len,
                observed_change: sending.observed_change,
            },
            false,
        );
        if !confirmed {
            self.salvage_unconfirmed();
            self.rescan_after_rejected_confirm();
        }
    }
}
