use super::*;

impl Engine {
    pub(in crate::engine) fn seal_now(&mut self, now: Millis) {
        let Some(mut sending) = self.sending.clone() else {
            return;
        };
        if sending
            .push
            .blake3
            .is_some_and(|hash| hash != B3::of(&sending.bytes))
        {
            let path = sending.local_path.clone();
            self.sending = None;
            self.sched.note_change(now, &path, SchedOrigin::Unknown);
            return;
        }
        if !self.seal_checks(&mut sending) {
            self.skip_until_change(&sending);
            self.sending = None;
            return;
        }
        if sending.push.blake3.is_some() && sending.bytes.len() as u64 >= self.cfg.blob_threshold {
            let bid = bid(&self.keys.blob, &sending.bytes);
            sending.blob_bid = Some(bid.clone());
            if self.blob_known(&sending.push.key, &bid) {
                sending.blob_done = true;
                self.sending = Some(sending);
                self.seal_pointer_inner(now);
                return;
            }
            if let Some(bkey) = blob_key(&bid)
                && self.state.parked.contains_key(&(bkey, Lane::Writes))
            {
                self.skip_until_change(&sending);
                self.sending = None;
                return;
            }
            let Some(bkey) = blob_key(&bid) else {
                self.skip_until_change(&sending);
                self.sending = None;
                return;
            };
            match self.seal_dependency(&bkey, &sending.bytes) {
                Ok(sealed) => {
                    if let Some(max) = self.cfg.object_max
                        && sealed.bytes().len() as u64 > max
                    {
                        let push = sending.push.clone();
                        self.park_over_max(now, bkey, max, &push);
                        return;
                    }
                    sending.sealed = Some(sealed);
                    sending.sealed_is_blob = true;
                    self.sending = Some(sending);
                }
                Err(_) => {
                    self.notice(RoundKind::SealFailed, "sealing failed, dropping the push");
                    self.skip_until_change(&sending);
                    self.sending = None;
                }
            }
            return;
        }
        self.sending = Some(sending);
        self.seal_pointer_inner(now);
    }

    pub(in crate::engine) fn blob_known(&self, key: &Key, bid: &str) -> bool {
        if self.proof_epoch.is_some() {
            return self.blob_proven(bid, ProofUse::Live);
        }
        if self.blob_cache.contains_key(bid) || self.uploaded_blobs.contains(bid) {
            return true;
        }
        self.state
            .entries
            .get(key)
            .and_then(|entry| {
                self.pointer_bids
                    .get(&(key.clone(), entry.version.as_str().to_owned()))
            })
            .is_some_and(|known| known == bid)
    }

    pub(in crate::engine) fn sending_blob_key(&self) -> Option<Key> {
        self.sending
            .as_ref()?
            .blob_bid
            .as_deref()
            .and_then(blob_key)
    }

    pub(in crate::engine) fn seal_checks(&mut self, sending: &mut Sending) -> bool {
        let Some(view) = self.local_view.clone() else {
            return false;
        };
        if sending.push.blake3.is_none() {
            sending.sent_path = sending.push.path.clone();
            return true;
        }
        if let Some(pair) = self.first_sync_remote_pair(&sending.push.key, false)
            && sending.local_path == pair.staging_path()
        {
            if !self.first_sync_has_our_tomb(pair)
                || !plan::send_check(
                    &pair.local_path,
                    Some(&sending.bytes),
                    sending.push.ident.as_ref(),
                    &self.cfg,
                )
            {
                return false;
            }
            sending.sent_path.clone_from(&sending.push.path);
            return true;
        }
        let found = view.files.get(&sending.local_path).cloned();
        let Some(found) = found else {
            return false;
        };
        if self.keys.key_of(&sending.local_path, &found.ident) != sending.push.key {
            return false;
        }
        if let Some(ident) = sending.push.ident.as_ref() {
            let holder_map = plan::scope::holders(&view, &self.state, &self.keys);
            if holder_map.get(ident) != Some(&sending.local_path) {
                return false;
            }
        }
        if !plan::send_check(
            &sending.local_path,
            Some(&sending.bytes),
            sending.push.ident.as_ref(),
            &self.cfg,
        ) {
            return false;
        }
        let sent_path = plan::layout::send_path(
            &sending.local_path,
            &self.layout_objects_now(),
            view.case_insensitive,
        );
        sending.sent_path = sent_path.clone();
        let placed = sending.push.reason == PushReason::Place;
        if !matches!(
            sending.push.reason,
            PushReason::KeepThem | PushReason::Reupload | PushReason::Doubt
        ) && let Some(entry) = self.state.entries.get(&sending.push.key)
            && let Base::Live { blake3, .. } = entry.base
            && blake3 == B3::of(&sending.bytes)
            && if placed {
                entry.path == sent_path
            } else {
                plan::same_path(&entry.path, &sent_path, view.case_insensitive)
            }
        {
            return false;
        }
        true
    }

    pub(in crate::engine) fn seal_pointer_inner(&mut self, now: Millis) {
        let Some(mut sending) = self.sending.clone() else {
            return;
        };
        let floor_counter = self
            .state
            .history
            .floor_for(&sending.push.key)
            .map_or(0, |stamp| stamp.counter);
        let counter = self.state.lamport.max(floor_counter).saturating_add(1);
        if counter > crate::strict::INT_MAX {
            self.sending = None;
            self.skip_until_change(&sending);
            self.drop_claims_behind_hold(now, &sending.push);
            self.notice_once(
                RoundKind::SealFailed,
                "the vault clock has no remaining stamps",
            );
            return;
        }
        let stamp = Stamp {
            counter,
            device: self.state.device.clone(),
        };
        if counter > self.state.lease {
            let blocks = (counter - self.state.lease).div_ceil(LEASE_STEP);
            self.state.lease = self
                .state
                .lease
                .saturating_add(blocks * LEASE_STEP)
                .min(crate::strict::INT_MAX);
            self.floor = self.floor.max(self.state.lease);
            self.dirty();
        }
        self.state.lamport = stamp.counter;
        self.dirty();
        sending.stamp = Some(stamp.clone());
        sending.commit_emitted = false;
        let sealed = if sending.push.blake3.is_none() {
            let meta = TombMeta {
                path: sending.push.path.clone(),
                stamp,
                base: sending.push.base.clone(),
                ident: sending.push.ident.clone(),
                rule: meta::RULE,
            };
            vault::seal_tomb(&self.keys, &sending.push.key, &meta)
        } else if let Some(bid) = sending.blob_bid.clone() {
            let meta = FileMeta {
                path: sending.sent_path.clone(),
                stamp,
                base: sending.push.base.clone(),
                size: sending.bytes.len() as u64,
                blake3: B3::of(&sending.bytes),
                deflate: false,
                blob: Some(BlobRef {
                    id: bid,
                    size: sending.bytes.len() as u64,
                }),
                ident: sending.push.ident.clone(),
                rule: meta::RULE,
            };
            vault::seal_file(&self.keys, &sending.push.key, &meta, &[])
        } else {
            let meta = FileMeta {
                path: sending.sent_path.clone(),
                stamp,
                base: sending.push.base.clone(),
                size: sending.bytes.len() as u64,
                blake3: B3::of(&sending.bytes),
                deflate: history_write::shrinks(&sending.bytes),
                blob: None,
                ident: sending.push.ident.clone(),
                rule: meta::RULE,
            };
            vault::seal_file(&self.keys, &sending.push.key, &meta, &sending.bytes)
        };
        match sealed {
            Ok(sealed) => {
                if let Some(park) = self
                    .state
                    .parked
                    .get(&(sending.push.key.clone(), Lane::Writes))
                    .cloned()
                {
                    match park.max {
                        Some(max) if (sealed.bytes().len() as u64) <= max => {
                            self.state
                                .parked
                                .remove(&(sending.push.key.clone(), Lane::Writes));
                            self.dirty();
                            self.owe_park_persist();
                        }
                        _ => {
                            self.skip_until_change(&sending);
                            self.sending = None;
                            return;
                        }
                    }
                }
                if let Some(max) = self.cfg.object_max
                    && sealed.bytes().len() as u64 > max
                {
                    let key = sending.push.key.clone();
                    let push = sending.push.clone();
                    self.park_over_max(now, key, max, &push);
                    return;
                }
                sending.sealed = Some(sealed);
                sending.sealed_is_blob = false;
                self.sending = Some(sending);
            }
            Err(_) => {
                self.notice(RoundKind::SealFailed, "sealing failed, dropping the push");
                self.skip_until_change(&sending);
                self.sending = None;
            }
        }
    }

    pub(in crate::engine) fn seal_pointer(&mut self, now: Millis, sending: Sending) {
        let mut sending = sending;
        sending.blob_done = true;
        sending.sealed = None;
        sending.sealed_is_blob = false;
        sending.upload = None;
        self.sending = Some(sending);
        self.seal_pointer_inner(now);
    }
}
