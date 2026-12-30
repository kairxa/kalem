use super::super::*;

impl Engine {
    pub(in crate::engine) fn open_412_fetched(
        &mut self,
        now: Millis,
        key: &Key,
        version: &Version,
        bytes: &[u8],
    ) {
        self.fetched_sealed.insert(
            (key.clone(), version.as_str().to_owned()),
            bytes.len() as u64,
        );
        match vault::open(&self.keys, key, bytes) {
            Ok(Opened::File(file)) => {
                self.observe_live(key, &file.meta.stamp, false);
                if let Some(blob) = file.meta.blob.as_ref() {
                    let bid = blob.id.clone();
                    if let Some(content) = self.blob_cache.get(&bid) {
                        let object = RemoteObject::File {
                            version: version.clone(),
                            meta: file.meta.clone(),
                            content: content.clone(),
                        };
                        self.apply_412_object(now, key, version, &object);
                    } else {
                        self.retry_blob_412 = Some(BlobFollow {
                            fkey: key.clone(),
                            version: version.clone(),
                            meta: file.meta.clone(),
                        });
                    }
                    return;
                }
                let object = RemoteObject::File {
                    version: version.clone(),
                    meta: file.meta.clone(),
                    content: file.content.to_vec(),
                };
                self.apply_412_object(now, key, version, &object);
            }
            Ok(Opened::Tomb(meta)) => {
                self.observe_live(key, &meta.stamp, false);
                let object = RemoteObject::Tomb {
                    version: version.clone(),
                    meta: meta.clone(),
                };
                self.apply_412_object(now, key, version, &object);
            }
            Err(Refusal::Newer) => {
                let object = RemoteObject::NeedsUpdate {
                    version: version.clone(),
                };
                self.index
                    .insert((key.clone(), version.as_str().to_owned()), object.clone());
                self.remote_view.objects.insert(key.clone(), object);
                self.state.pending.insert(
                    key.clone(),
                    Pending {
                        version: version.clone(),
                        hold: Some(crate::state::PendingHold::NeedsUpdate {
                            app: self.cfg.app_version.clone(),
                        }),
                    },
                );
                self.dirty();
                self.sending = None;
            }
            Err(Refusal::Invalid) => {
                let object = RemoteObject::Unopenable {
                    version: version.clone(),
                };
                self.index
                    .insert((key.clone(), version.as_str().to_owned()), object.clone());
                self.remote_view.objects.insert(key.clone(), object);
                self.state.pending.insert(
                    key.clone(),
                    Pending {
                        version: version.clone(),
                        hold: Some(crate::state::PendingHold::Unopenable),
                    },
                );
                self.dirty();
                self.sending = None;
            }
        }
    }

    pub(in crate::engine) fn complete_412_get(
        &mut self,
        now: Millis,
        result: Result<Reply, Fault>,
    ) {
        self.retry_get_412 = false;
        let Some(sending) = self.sending.clone() else {
            return;
        };
        let key = sending.push.key.clone();
        match result {
            Ok(Reply::Object {
                version,
                parts,
                body,
            }) => {
                if parts > 1 {
                    self.range_forced.insert(key.clone());
                    self.retry_get_412 = true;
                } else {
                    self.open_412_fetched(now, &key, &version, body.bytes());
                }
            }
            Ok(Reply::Range {
                version: served,
                total,
                parts,
                hash,
                body,
            }) => match self.accumulate_range(&key, served, total, parts, hash, body.bytes()) {
                RangeStep::More | RangeStep::Restart => {
                    self.retry_get_412 = true;
                }
                RangeStep::Done { version, bytes, .. } => {
                    self.open_412_fetched(now, &key, &version, &bytes);
                }
                RangeStep::Wait => {
                    self.note_push_again(now, &sending.push);
                    self.sending = None;
                }
            },
            Ok(_) => {
                self.sending = None;
            }
            Err(Fault::NotFound) => {
                self.stale_doubts.insert(key.clone());
                if sending.epoch.is_some()
                    && sending.push.cond == Cond::IfNoneMatchAny
                    && let Some(Current::Known(Some(row))) = &sending.after_412
                {
                    self.contradicted_creates
                        .insert(key.clone(), row.version.clone());
                }
                self.state.pending.insert(
                    key.clone(),
                    Pending {
                        version: Version::new(String::new()),
                        hold: None,
                    },
                );
                self.dirty();
                self.notice(RoundKind::Fetch412, "a 412-key fetched as missing");
                self.skip_until_change(&sending);
                self.idle_claims_behind(&sending.push);
                self.sending = None;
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
                let version = match &sending.after_412 {
                    Some(Current::Known(Some(listed))) => Some(listed.version.clone()),
                    _ => None,
                }
                .or_else(|| {
                    self.state
                        .pending
                        .get(&key)
                        .map(|pending| pending.version.clone())
                })
                .or_else(|| {
                    self.state
                        .entries
                        .get(&key)
                        .map(|entry| entry.version.clone())
                });
                if let Some(version) = version {
                    self.remote_view
                        .objects
                        .insert(key.clone(), RemoteObject::Unopenable { version });
                }
                self.sending = None;
            }
            Err(Fault::Budget {
                scope: BudgetScope::File,
                wait,
            }) => {
                self.hold_file(now, key.clone(), wait);
                self.retry_get_412 = true;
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
                self.retry_get_412 = true;
            }
        }
    }

    pub(in crate::engine) fn apply_412_object(
        &mut self,
        now: Millis,
        key: &Key,
        version: &Version,
        object: &RemoteObject,
    ) {
        let named = self
            .sending
            .as_ref()
            .and_then(|sending| match &sending.push.cond {
                Cond::IfMatch(named) => Some(named.clone()),
                Cond::IfNoneMatchAny => None,
            });
        let stale = plan::verify::below_floor(key, &self.state, object)
            || named.as_ref() == Some(version)
            || {
                let (stamp, base) = match object {
                    RemoteObject::File { meta, .. } => (&meta.stamp, &meta.base),
                    RemoteObject::Tomb { meta, .. } => (&meta.stamp, &meta.base),
                    _ => return,
                };
                match self.state.entries.get(key) {
                    Some(entry) => !plan::verify::descends(
                        stamp,
                        base,
                        &entry.stamp,
                        self.relying_on_damage_exception(),
                    ),
                    None => false,
                }
            };
        self.index
            .insert((key.clone(), version.as_str().to_owned()), object.clone());
        self.remote_view.objects.insert(key.clone(), object.clone());
        if stale {
            self.stale_doubts.insert(key.clone());
            self.state.pending.insert(
                key.clone(),
                Pending {
                    version: version.clone(),
                    hold: None,
                },
            );
            self.dirty();
            self.notice(RoundKind::StaleVersion, "a version proved stale");
            if let Some(sending) = self.sending.take() {
                if self.hosted()
                    && let Some(Current::Known(Some(row))) = &sending.after_412
                    && &row.version != version
                {
                    match self.stale_rechecks.get_mut(key) {
                        Some((asked, due)) if asked == &row.version => {
                            if due.is_some_and(|at| at <= now.as_u64()) {
                                *due = None;
                            }
                        }
                        _ => {
                            self.stale_rechecks.insert(
                                key.clone(),
                                (
                                    row.version.clone(),
                                    Some(now.as_u64().saturating_add(60_000)),
                                ),
                            );
                        }
                    }
                }
                self.skip_until_change(&sending);
                self.idle_claims_behind(&sending.push);
            }
            return;
        }
        self.sending = None;
        if self.replanned_412.contains(key) {
            self.state.pending.insert(
                key.clone(),
                Pending {
                    version: version.clone(),
                    hold: None,
                },
            );
            self.dirty();
            return;
        }
        self.replan_key(now, key);
    }

    pub(super) fn push_412(
        &mut self,
        now: Millis,
        sending: Sending,
        current: Current,
        was_resend: bool,
    ) {
        let key = sending.push.key.clone();
        let wrong_key = matches!(&current, Current::Known(Some(row)) if row.key != key);
        let current = if wrong_key { Current::Unknown } else { current };
        let present = match &current {
            Current::Known(row) => row.is_some(),
            Current::Unknown => !wrong_key && matches!(sending.push.cond, Cond::IfNoneMatchAny),
        };
        if present
            && (self.missing_confirmed.contains(&key) || self.state.remote_missing.contains(&key))
        {
            self.clear_remote_missing(&key);
        }
        self.hash_retries.remove(&key);
        let resend = sending
            .committing_descriptor()
            .and_then(|(hash, size, parts)| {
                Some(plan::Resend {
                    stamp: sending.stamp.clone()?,
                    blake3: sending.push.blake3,
                    sha256: hash?,
                    size,
                    parts,
                })
            });
        let entry_version = self
            .state
            .entries
            .get(&key)
            .map(|entry| entry.version.clone());
        let outcome = plan::clash::after_412(&current, &resend, entry_version.as_ref());
        match outcome {
            plan::clash::After412::Adopted { version } => {
                self.confirm_sending_412(now, &sending, &version);
                self.sending = None;
            }
            plan::clash::After412::DropDoubt => {
                self.clear_doubt(&key);
                if let Some(entry) = self.state.entries.get(&key).cloned() {
                    self.remote_view.objects.insert(
                        key.clone(),
                        RemoteObject::Same {
                            version: entry.version,
                        },
                    );
                }
                self.sending = None;
                self.replan_key(now, &key);
            }
            plan::clash::After412::Missing => {
                self.remote_view.objects.remove(&key);
                self.rollback_reread_confirmed.remove(&key);
                if self.view_complete_cut
                    && let Some(id) = crate::crypto::ids::decode_id(key.id())
                {
                    self.remote_live_keys.remove(&id);
                }
                self.state.pending.remove(&key);
                self.missing_seen
                    .entry(key.clone())
                    .or_insert_with(|| Millis::from_u64(now.as_u64()));
                self.dirty();
                self.sending = None;
                self.replan_key(now, &key);
            }
            plan::clash::After412::Get => {
                if matches!(self.state.pause, Some(Pause::NoResend { .. }))
                    || self.noresend_skip.contains(&key)
                {
                    self.noresend_skip.insert(key);
                    self.skip_until_change(&sending);
                    self.sending = None;
                    return;
                }
                let mut sending = sending;
                sending.after_412 = Some(current);
                if sending.upload.is_some() {
                    self.salvage_unconfirmed();
                }
                sending.upload = None;
                sending.commit_emitted = was_resend;
                self.sending = Some(sending);
                self.retry_get_412 = true;
            }
        }
    }

    pub(in crate::engine) fn replan_key(&mut self, now: Millis, key: &Key) {
        if !self.replanned_412.insert(key.clone()) {
            return;
        }
        self.maybe_plan(now);
    }
}
