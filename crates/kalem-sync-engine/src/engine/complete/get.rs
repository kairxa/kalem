use super::super::*;

pub(super) fn fetched_version(result: &Result<Reply, Fault>) -> Option<Option<&Version>> {
    match result {
        Ok(Reply::Object { version, .. } | Reply::Range { version, .. }) => Some(Some(version)),
        Err(Fault::NotFound) => Some(None),
        _ => None,
    }
}

impl Engine {
    pub(in crate::engine) fn complete_get(
        &mut self,
        now: Millis,
        slot: GetSlot,
        result: Result<Reply, Fault>,
    ) {
        match slot {
            GetSlot::VerifyBlob => self.complete_verify_blob(now, result),
            GetSlot::Fetch(key) => self.complete_fetch_get(now, key, result, false),
            GetSlot::Confirm(key) => self.complete_fetch_get(now, key, result, true),
            GetSlot::Blob {
                fkey,
                version,
                meta,
            } => {
                if self.fetch.is_some() {
                    self.complete_blob_get(now, fkey, version, meta, result);
                } else {
                    self.complete_blob_412(now, fkey, version, *meta, result);
                }
            }
            GetSlot::After412 => self.complete_412_get(now, result),
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 178 lines"
    )]
    pub(in crate::engine) fn complete_fetch_get(
        &mut self,
        now: Millis,
        key: Key,
        result: Result<Reply, Fault>,
        confirm: bool,
    ) {
        if let Some(served) = fetched_version(&result) {
            let lagged_pending = served.is_some()
                && self.fetch.as_ref().is_some_and(|fetch| {
                    fetch.rows.get(&key).is_some_and(|row| {
                        served != Some(&row.version)
                            && self.state.pending.get(&key).is_some_and(|pending| {
                                pending.hold.is_none() && pending.version != row.version
                            })
                    })
                });
            if lagged_pending {
                let pending = &self.state.pending[&key].version;
                let fetch = self.fetch.as_mut().expect("pending read has a fetch");
                fetch.exact_pending_reads.remove(&key);
                fetch.fetched.remove(&key);
                if self.caps.needs_write_epoch {
                    fetch.exact_gaps.insert(key.clone());
                }
                if served != Some(pending) {
                    fetch.skipped.insert(
                        key.clone(),
                        RemoteObject::Unknown {
                            expected: pending.clone(),
                        },
                    );
                    self.range = None;
                    self.pop_get_slot();
                    self.after_get_slot();
                    return;
                }
                if self
                    .state
                    .entries
                    .get(&key)
                    .is_some_and(|entry| &entry.version == pending)
                {
                    fetch.skipped.insert(
                        key.clone(),
                        RemoteObject::Same {
                            version: pending.clone(),
                        },
                    );
                }
            } else if self.reconcile_get_version(now, &key, &key, served) {
                return;
            }
        }
        self.pop_get_slot();
        match result {
            Ok(Reply::Object {
                version,
                parts,
                body,
            }) => {
                if parts > 1 {
                    self.range_forced.insert(key.clone());
                    if let Some(fetch) = self.fetch.as_mut() {
                        if let Some(row) = fetch.rows.get_mut(&key) {
                            row.parts = parts;
                        }
                        fetch.get_queue.push_front(if confirm {
                            GetSlot::Confirm(key)
                        } else {
                            GetSlot::Fetch(key)
                        });
                    }
                } else {
                    self.open_fetched(&key, &version, body.bytes());
                }
            }
            Ok(Reply::Range {
                version,
                total,
                parts,
                hash,
                body,
            }) => match self.accumulate_range(&key, version, total, parts, hash, body.bytes()) {
                RangeStep::More | RangeStep::Restart => {
                    if let Some(fetch) = self.fetch.as_mut() {
                        fetch.get_queue.push_front(if confirm {
                            GetSlot::Confirm(key)
                        } else {
                            GetSlot::Fetch(key)
                        });
                    }
                }
                RangeStep::Done { version, bytes, .. } => {
                    self.open_fetched(&key, &version, &bytes);
                }
                RangeStep::Wait => {
                    self.note_unfetched(&key);
                }
            },
            Ok(_) => {
                self.note_unfetched(&key);
            }
            Err(Fault::NotFound) => {
                if let Some(fetch) = self.fetch.as_mut() {
                    fetch.retire_pending.insert(key.clone());
                    fetch.gone.insert(key.clone());
                    if self.state.entries.contains_key(&key) {
                        fetch.missing_seen.insert(key.clone());
                    }
                    if confirm {
                        if !fetch.feed_gone.contains(&key)
                            && (!fetch.complete_view || fetch.rows.contains_key(&key))
                        {
                            fetch.exact_gaps.insert(key.clone());
                        }
                        fetch.missing_confirmed.insert(key);
                    }
                }
            }
            Err(Fault::NoResend { status, max }) => {
                self.state.parked.insert(
                    (key.clone(), Lane::Reads),
                    crate::state::Park {
                        status,
                        max,
                        app: self.cfg.app_version.clone(),
                    },
                );
                self.dirty();
                self.owe_park_persist();
                self.notice(
                    RoundKind::ReadsParkedUpdate,
                    "reads parked until the app updates",
                );
                let version = self.row_or_pending_version(&key);
                if let (Some(fetch), Some(version)) = (self.fetch.as_mut(), version) {
                    fetch
                        .skipped
                        .insert(key.clone(), RemoteObject::Unopenable { version });
                }
            }
            Err(Fault::Budget {
                scope: BudgetScope::File,
                wait,
            }) => {
                self.hold_file(now, key.clone(), wait);
                if let Some(fetch) = self.fetch.as_mut() {
                    if confirm {
                        fetch.get_queue.push_front(GetSlot::Confirm(key));
                    } else {
                        fetch.get_queue.push_front(GetSlot::Fetch(key));
                    }
                }
            }
            Err(
                Fault::Cancelled
                | Fault::Lost
                | Fault::UnusableResponse
                | Fault::Busy { .. }
                | Fault::Refused(_)
                | Fault::CursorExpired
                | Fault::Edge
                | Fault::Stop(_)
                | Fault::Budget { .. }
                | Fault::HashMismatch
                | Fault::Quota(_)
                | Fault::UploadExpired
                | Fault::StaleEpoch
                | Fault::MissingWriteEpoch
                | Fault::StaleTip
                | Fault::StaleParent
                | Fault::ThinningBusy(_)
                | Fault::HistoryReserve { .. }
                | Fault::BrowseTooLarge,
            ) => {
                if let Some(fetch) = self.fetch.as_mut() {
                    if confirm {
                        fetch.get_queue.push_front(GetSlot::Confirm(key));
                    } else {
                        fetch.get_queue.push_front(GetSlot::Fetch(key));
                    }
                }
            }
        }
        self.after_get_slot();
    }

    pub(in crate::engine) fn pop_get_slot(&mut self) {
        if let Some(fetch) = self.fetch.as_mut() {
            fetch.get_queue.pop_front();
        }
    }

    pub(in crate::engine) fn after_get_slot(&mut self) {
        let done = self
            .fetch
            .as_ref()
            .is_some_and(|fetch| fetch.get_queue.is_empty());
        if done {
            let now = Millis::from_u64(self.fetch_start);
            self.finalise_view(now);
        }
    }

    pub(in crate::engine) fn note_unfetched(&mut self, key: &Key) {
        self.unfetched.insert(key.clone());
        if let Some(version) = self.row_or_pending_version(key) {
            self.state.pending.insert(
                key.clone(),
                Pending {
                    version,
                    hold: None,
                },
            );
            self.dirty();
        }
    }

    pub(in crate::engine) fn row_or_pending_version(&self, key: &Key) -> Option<Version> {
        self.fetch
            .as_ref()
            .and_then(|fetch| fetch.rows.get(key))
            .map(|row| row.version.clone())
            .or_else(|| {
                self.state
                    .pending
                    .get(key)
                    .map(|pending| pending.version.clone())
            })
    }

    #[allow(
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 161 lines"
    )]
    pub(in crate::engine) fn open_fetched(&mut self, key: &Key, version: &Version, bytes: &[u8]) {
        self.fetched_sealed.insert(
            (key.clone(), version.as_str().to_owned()),
            bytes.len() as u64,
        );
        let answered_first_sync =
            self.bind.first_sync && !self.first_done && self.first_sync_may_need_body();
        if let Some(fetch) = self.fetch.as_mut()
            && let Some(pending) = self.state.pending.get(key)
            && pending.hold.is_none()
            && &pending.version != version
        {
            if fetch
                .rows
                .get(key)
                .is_some_and(|row| &row.version == version)
            {
                fetch
                    .exact_pending_reads
                    .insert(key.clone(), (pending.version.clone(), version.clone()));
            } else if !fetch.rows.contains_key(key)
                && fetch.exact_gaps.contains(key)
                && self
                    .state
                    .entries
                    .get(key)
                    .is_some_and(|entry| &entry.version == version)
            {
                fetch.skipped.insert(
                    key.clone(),
                    RemoteObject::Unknown {
                        expected: pending.version.clone(),
                    },
                );
            }
        }
        let opened = vault::open(&self.keys, key, bytes);
        match opened {
            Ok(Opened::File(file)) => {
                self.observe_live(key, &file.meta.stamp, false);
                if let Some(entry) = self.state.entries.get(key)
                    && entry.version == *version
                    && !self.state.bulk_keep.contains(key)
                    && !answered_first_sync
                {
                    if self.has_history_heads()
                        && self.state.history.below_floor(key, &entry.stamp)
                        && self.doubts.get(key).is_some_and(|t0| {
                            t0.as_u64().saturating_add(60_000) <= self.fetch_start
                        })
                    {
                        self.rollback_reread_confirmed.insert(key.clone());
                    }
                    if self
                        .state
                        .pending
                        .get(key)
                        .is_some_and(|pending| pending.version == *version)
                        && let Some(fetch) = self.fetch.as_mut()
                    {
                        fetch.retire_pending.insert(key.clone());
                    }
                    return;
                }
                if let Some(blob) = file.meta.blob.as_ref() {
                    let bid = blob.id.clone();
                    self.pointer_bids
                        .insert((key.clone(), version.as_str().to_owned()), bid.clone());
                    if let Some(content) = self.blob_cache.get(&bid) {
                        let object = RemoteObject::File {
                            version: version.clone(),
                            meta: file.meta.clone(),
                            content: content.clone(),
                        };
                        self.index
                            .insert((key.clone(), version.as_str().to_owned()), object.clone());
                        if let Some(fetch) = self.fetch.as_mut() {
                            fetch.fetched.insert(key.clone(), object);
                        }
                    } else if self.blob_parked(key, version) {
                        self.note_unfetched(key);
                    } else {
                        let slot = GetSlot::Blob {
                            fkey: key.clone(),
                            version: version.clone(),
                            meta: Box::new(file.meta.clone()),
                        };
                        if let Some(fetch) = self.fetch.as_mut() {
                            fetch.get_queue.push_front(slot);
                        }
                    }
                    return;
                }
                let object = RemoteObject::File {
                    version: version.clone(),
                    meta: file.meta.clone(),
                    content: file.content.to_vec(),
                };
                self.index
                    .insert((key.clone(), version.as_str().to_owned()), object.clone());
                if let Some(fetch) = self.fetch.as_mut() {
                    fetch.fetched.insert(key.clone(), object);
                }
                self.check_resend_opened(key);
            }
            Ok(Opened::Tomb(meta)) => {
                self.observe_live(key, &meta.stamp, false);
                if let Some(entry) = self.state.entries.get(key)
                    && entry.version == *version
                    && !answered_first_sync
                {
                    if self.has_history_heads()
                        && self.state.history.below_floor(key, &entry.stamp)
                        && self.doubts.get(key).is_some_and(|t0| {
                            t0.as_u64().saturating_add(60_000) <= self.fetch_start
                        })
                    {
                        self.rollback_reread_confirmed.insert(key.clone());
                    }
                    if self
                        .state
                        .pending
                        .get(key)
                        .is_some_and(|pending| pending.version == *version)
                        && let Some(fetch) = self.fetch.as_mut()
                    {
                        fetch.retire_pending.insert(key.clone());
                    }
                    return;
                }
                let object = RemoteObject::Tomb {
                    version: version.clone(),
                    meta: meta.clone(),
                };
                self.index
                    .insert((key.clone(), version.as_str().to_owned()), object.clone());
                if let Some(fetch) = self.fetch.as_mut() {
                    fetch.fetched.insert(key.clone(), object);
                }
                self.check_resend_opened(key);
            }
            Err(Refusal::Newer) => {
                let object = RemoteObject::NeedsUpdate {
                    version: version.clone(),
                };
                self.index
                    .insert((key.clone(), version.as_str().to_owned()), object.clone());
                if let Some(fetch) = self.fetch.as_mut() {
                    fetch.fetched.insert(key.clone(), object);
                }
            }
            Err(Refusal::Invalid) => {
                let object = RemoteObject::Unopenable {
                    version: version.clone(),
                };
                self.index
                    .insert((key.clone(), version.as_str().to_owned()), object.clone());
                if let Some(fetch) = self.fetch.as_mut() {
                    fetch.fetched.insert(key.clone(), object);
                }
            }
        }
    }

    pub(super) fn check_resend_opened(&mut self, key: &Key) {
        let Some(resend) = self.resend.clone() else {
            return;
        };
        if resend.push.key != *key {
            return;
        }
        let opened_stamp = self
            .fetch
            .as_ref()
            .and_then(|fetch| fetch.fetched.get(key))
            .and_then(|object| match object {
                RemoteObject::File { meta, .. } => Some(meta.stamp.clone()),
                RemoteObject::Tomb { meta, .. } => Some(meta.stamp.clone()),
                _ => None,
            });
        if opened_stamp
            .as_ref()
            .is_some_and(|stamp| *stamp != resend.stamp)
        {
            self.salvage_unconfirmed();
            self.resend = None;
        }
    }
}
