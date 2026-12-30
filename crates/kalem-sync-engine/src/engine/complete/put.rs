use super::super::*;

fn sent_descriptor(sending: &Sending) -> Option<blob_proof::Descriptor> {
    let (hash, size, parts) = sending.committing_descriptor()?;
    Some((hash?, size, parts))
}

impl Engine {
    fn confirm_blob_send(
        &mut self,
        now: Millis,
        sending: Sending,
        bid: String,
        proof: Option<ByteProof>,
    ) {
        if let Some(key) = blob_key(&bid) {
            self.hash_retries.remove(&key);
        }
        self.uploaded_blobs.insert(bid.clone());
        if let Some(proof) = proof {
            self.admit_blob_proof(&bid, proof);
        }
        self.blob_cache.insert(bid, sending.bytes.clone());
        self.seal_pointer(now, sending);
    }

    fn note_lost_blob_commit(&mut self, sent: &Sending) {
        if let (Some(bid), Some(lost)) = (sent.blob_bid.as_deref(), sent_descriptor(sent)) {
            self.note_lost_blob_send(bid, lost);
        }
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 509 lines and complexity 44"
    )]
    pub(in crate::engine) fn complete_put(
        &mut self,
        now: Millis,
        slot: PutSlot,
        result: Result<Reply, Fault>,
    ) {
        match slot {
            PutSlot::Push => {
                let Some(sending) = self.sending.clone() else {
                    return;
                };
                let committing = sending.is_committing();
                let keep_cycle = match &result {
                    Ok(Reply::Stored {
                        version: Some(_), ..
                    }) => true,
                    Ok(Reply::Stored { version: None, .. }) => !committing,
                    Ok(Reply::UploadCreated { .. } | Reply::PartStored { .. }) => {
                        sending.upload.is_some()
                    }
                    Err(Fault::Cancelled | Fault::Lost | Fault::UnusableResponse) => true,
                    _ => false,
                };
                if !keep_cycle {
                    self.hold_staged_cycle(now, &sending.push.key);
                }
                match result {
                    Ok(Reply::Stored {
                        version: Some(version),
                        ..
                    }) if committing => {
                        self.hash_retries.remove(&sending.push.key);
                        self.confirm_sending(now, &sending, &version);
                        self.sending = None;
                    }
                    Ok(Reply::Stored { version: None, .. }) if committing => {
                        self.hash_retries.remove(&sending.push.key);
                        self.retry_get_412 = true;
                    }
                    Ok(Reply::Stored { .. }) => {}
                    Ok(Reply::Precondition { current }) => {
                        self.hash_retries.remove(&sending.push.key);
                        self.push_412(now, sending, current, false);
                    }
                    Ok(Reply::UploadCreated { upload: id, .. }) => {
                        match self.sending.as_mut().and_then(|live| live.upload.as_mut()) {
                            Some(upload) if upload.id.is_none() && upload.aborting.is_none() => {
                                upload.id = Some(id);
                            }
                            Some(_) => {}
                            None => {
                                self.sending = None;
                            }
                        }
                    }
                    Ok(Reply::PartStored { n }) => {
                        match self.sending.as_mut().and_then(|live| live.upload.as_mut()) {
                            Some(upload)
                                if upload.id.is_some()
                                    && upload.aborting.is_none()
                                    && n == upload.next =>
                            {
                                upload.next += 1;
                                upload.mismatches = 0;
                            }
                            Some(_) => {}
                            None => {
                                self.sending = None;
                            }
                        }
                    }
                    Ok(Reply::Aborted) => {
                        if let Some(then) = self
                            .sending
                            .as_ref()
                            .and_then(|live| live.upload.as_ref())
                            .and_then(|upload| upload.aborting)
                        {
                            let key = sending.push.key.clone();
                            self.abort_landed(now, &sending, &key, then);
                        } else {
                            self.sending = None;
                        }
                    }
                    Ok(_) => {
                        self.hash_retries.remove(&sending.push.key);
                        self.sending = None;
                    }
                    Err(Fault::Cancelled | Fault::Lost | Fault::UnusableResponse) => {
                        if sending.upload.is_some() {
                            self.notice(
                                RoundKind::LostWriteResend,
                                "a write was lost, resending it",
                            );
                        } else {
                            self.notice(
                                RoundKind::LostWriteResend,
                                "a write was lost, resending it",
                            );
                            self.resend = Some(ResendState {
                                epoch: sending.epoch.clone(),
                                push: sending.push.clone(),
                                local_path: sending.local_path.clone(),
                                observed_change: sending.observed_change,
                                sent_path: sending.sent_path.clone(),
                                sealed: sending.sealed.clone().expect("sealed"),
                                stamp: sending.stamp.clone().expect("stamped"),
                                blake3: sending.push.blake3,
                            });
                            self.sending = None;
                        }
                    }
                    Err(Fault::Budget {
                        scope: BudgetScope::File,
                        wait,
                    }) => {
                        self.hold_file(now, sending.push.key.clone(), wait);
                        if sending.upload.is_none() {
                            self.queue.push_front(sending.push.clone());
                            self.sending = None;
                        }
                    }
                    Err(
                        Fault::Busy { .. }
                        | Fault::Refused(_)
                        | Fault::Edge
                        | Fault::Stop(_)
                        | Fault::Budget { .. },
                    ) => {
                        if sending.upload.is_some() {
                        } else {
                            self.queue.push_front(sending.push.clone());
                            self.sending = None;
                        }
                    }
                    Err(Fault::Quota(_)) => {
                        self.quota_refused(now, &sending);
                    }
                    Err(Fault::HashMismatch) => {
                        self.push_mismatch(now, &sending, &sending.push.key);
                    }
                    Err(Fault::UploadExpired) => {
                        if sending.upload.is_none() {
                            self.queue.push_front(sending.push.clone());
                            self.sending = None;
                        } else {
                            self.push_expired(now, &sending, &sending.push.key);
                        }
                    }
                    Err(Fault::NoResend { status, max }) => {
                        self.hash_retries.remove(&sending.push.key);
                        self.state.parked.insert(
                            (sending.push.key.clone(), Lane::Writes),
                            crate::state::Park {
                                status,
                                max,
                                app: self.cfg.app_version.clone(),
                            },
                        );
                        self.dirty();
                        self.owe_park_persist();
                        self.notice(RoundKind::WritesParked413, "writes parked until they fit");
                        self.drop_claims_behind_hold(now, &sending.push);
                        self.sending = None;
                    }
                    Err(
                        Fault::NotFound
                        | Fault::CursorExpired
                        | Fault::StaleEpoch
                        | Fault::MissingWriteEpoch
                        | Fault::StaleTip
                        | Fault::StaleParent
                        | Fault::ThinningBusy(_)
                        | Fault::HistoryReserve { .. }
                        | Fault::BrowseTooLarge,
                    ) => {
                        self.hash_retries.remove(&sending.push.key);
                        self.notice(RoundKind::PushFailedRetry, "a push failed, retrying it");
                        self.sending = None;
                    }
                }
            }
            PutSlot::Blob => {
                let Some(sending) = self.sending.clone() else {
                    return;
                };
                let committing = sending.is_committing();
                let bid = sending.blob_bid.clone().unwrap_or_default();
                let keep_cycle = match &result {
                    Ok(Reply::Stored { .. } | Reply::Precondition { .. }) => true,
                    Ok(Reply::UploadCreated { .. } | Reply::PartStored { .. }) => {
                        sending.upload.is_some()
                    }
                    Err(
                        Fault::Cancelled
                        | Fault::Lost
                        | Fault::UnusableResponse
                        | Fault::Busy { .. }
                        | Fault::Refused(_),
                    ) => true,
                    _ => false,
                };
                if !keep_cycle {
                    self.hold_staged_cycle(now, &sending.push.key);
                }
                match result {
                    Ok(Reply::Precondition { current }) if sending.epoch.is_some() => {
                        if let Current::Known(Some(row)) = current
                            && Some(&row.key) == blob_key(&bid).as_ref()
                        {
                            let sent = sending.committing_descriptor();
                            let said = row.hash.map(|hash| (hash, row.size, row.parts));
                            let echo =
                                sent_descriptor(&sending)
                                    .zip(said)
                                    .and_then(|(sent, said)| {
                                        self.echo_proof(
                                            &row.key,
                                            sent,
                                            (&row.key, &row.version, said),
                                            now,
                                        )
                                    });
                            if let Some(proof) = echo {
                                self.confirm_blob_send(now, sending, bid, Some(proof));
                                return;
                            }
                            if sent.is_some() && self.blob_proven(&bid, ProofUse::Live) {
                                self.seal_pointer(now, sending);
                            } else {
                                if row.parts > 1 {
                                    self.range_forced.insert(row.key);
                                }
                                self.verify_blob = Some(row.version);
                            }
                        } else {
                            self.drop_read_held_send(now);
                        }
                    }
                    Ok(Reply::Stored { version, receipt }) if committing => {
                        let proof = sent_descriptor(&sending)
                            .zip(blob_key(&bid))
                            .zip(version.zip(receipt))
                            .and_then(|((sent, key), (version, receipt))| {
                                let descriptor = (receipt.hash, receipt.size, receipt.parts);
                                ByteProof::of_write(
                                    &key,
                                    sent,
                                    (&receipt.key, &version, descriptor),
                                    now,
                                )
                            });
                        self.confirm_blob_send(now, sending, bid, proof);
                    }
                    Ok(Reply::Stored { .. }) => {}
                    Ok(Reply::Precondition { .. }) => {
                        self.confirm_blob_send(now, sending, bid, None);
                    }
                    Ok(Reply::UploadCreated { upload: id, .. }) => {
                        match self.sending.as_mut().and_then(|live| live.upload.as_mut()) {
                            Some(upload) if upload.id.is_none() && upload.aborting.is_none() => {
                                upload.id = Some(id);
                            }
                            Some(_) => {}
                            None => {
                                if let Some(bkey) = blob_key(&bid) {
                                    self.hash_retries.remove(&bkey);
                                }
                                self.sending = None;
                            }
                        }
                    }
                    Ok(Reply::PartStored { n }) => {
                        match self.sending.as_mut().and_then(|live| live.upload.as_mut()) {
                            Some(upload)
                                if upload.id.is_some()
                                    && upload.aborting.is_none()
                                    && n == upload.next =>
                            {
                                upload.next += 1;
                                upload.mismatches = 0;
                            }
                            Some(_) => {}
                            None => {
                                if let Some(bkey) = blob_key(&bid) {
                                    self.hash_retries.remove(&bkey);
                                }
                                self.sending = None;
                            }
                        }
                    }
                    Ok(Reply::Aborted) => {
                        if let Some(then) = self
                            .sending
                            .as_ref()
                            .and_then(|live| live.upload.as_ref())
                            .and_then(|upload| upload.aborting)
                        {
                            if let Some(bkey) = blob_key(&bid) {
                                self.abort_landed(now, &sending, &bkey, then);
                            } else {
                                self.sending = None;
                            }
                        } else {
                            if let Some(bkey) = blob_key(&bid) {
                                self.hash_retries.remove(&bkey);
                            }
                            self.sending = None;
                        }
                    }
                    Ok(_) => {
                        if let Some(bkey) = blob_key(&bid) {
                            self.hash_retries.remove(&bkey);
                        }
                        self.sending = None;
                    }
                    Err(Fault::Cancelled | Fault::Lost | Fault::UnusableResponse) => {
                        self.note_lost_blob_commit(&sending);
                        self.notice(RoundKind::LostWriteResend, "a write was lost, resending it");
                    }
                    Err(Fault::Budget {
                        scope: BudgetScope::File,
                        wait,
                    }) => {
                        if let Some(bkey) = blob_key(&bid) {
                            self.hold_file(now, bkey, wait);
                        }
                    }
                    Err(Fault::Edge) => {
                        self.note_lost_blob_commit(&sending);
                    }
                    Err(
                        Fault::Busy { .. }
                        | Fault::Refused(_)
                        | Fault::Stop(_)
                        | Fault::Budget { .. },
                    ) => {}
                    Err(Fault::Quota(_)) => {
                        self.quota_refused(now, &sending);
                    }
                    Err(Fault::HashMismatch) => {
                        if let Some(bkey) = blob_key(&bid) {
                            self.push_mismatch(now, &sending, &bkey);
                        } else {
                            self.sending = None;
                        }
                    }
                    Err(Fault::UploadExpired) => {
                        if sending.upload.is_some()
                            && let Some(bkey) = blob_key(&bid)
                        {
                            self.push_expired(now, &sending, &bkey);
                        } else if sending.upload.is_some() {
                            self.sending = None;
                        }
                    }
                    Err(Fault::NoResend { status, max }) => {
                        if let Some(bkey) = blob_key(&bid) {
                            self.hash_retries.remove(&bkey);
                            self.state.parked.insert(
                                (bkey, Lane::Writes),
                                crate::state::Park {
                                    status,
                                    max,
                                    app: self.cfg.app_version.clone(),
                                },
                            );
                            self.dirty();
                            self.owe_park_persist();
                            self.notice(RoundKind::WritesParked413, "writes parked until they fit");
                        }
                        self.drop_claims_behind_hold(now, &sending.push);
                        self.sending = None;
                    }
                    Err(
                        Fault::NotFound
                        | Fault::CursorExpired
                        | Fault::StaleEpoch
                        | Fault::MissingWriteEpoch
                        | Fault::StaleTip
                        | Fault::StaleParent
                        | Fault::ThinningBusy(_)
                        | Fault::HistoryReserve { .. }
                        | Fault::BrowseTooLarge,
                    ) => {
                        if let Some(bkey) = blob_key(&bid) {
                            self.hash_retries.remove(&bkey);
                        }
                        self.notice(RoundKind::PushFailedRetry, "a push failed, retrying it");
                        self.sending = None;
                    }
                }
            }
            PutSlot::Resend => {
                let Some(resend) = self.resend.clone() else {
                    return;
                };
                if !matches!(
                    result,
                    Ok(Reply::Stored {
                        version: Some(_),
                        ..
                    }) | Err(Fault::Cancelled
                        | Fault::Lost
                        | Fault::UnusableResponse
                        | Fault::Busy { .. }
                        | Fault::Refused(_))
                ) {
                    self.hold_staged_cycle(now, &resend.push.key);
                }
                match result {
                    Ok(Reply::Stored {
                        version: Some(version),
                        ..
                    }) => {
                        self.hash_retries.remove(&resend.push.key);
                        self.confirm_resend(now, &resend, &version, true);
                    }
                    Ok(Reply::Stored { version: None, .. }) => {
                        self.hash_retries.remove(&resend.push.key);
                        let sending = Sending {
                            epoch: resend.epoch.clone(),
                            push: resend.push.clone(),
                            local_path: resend.local_path.clone(),
                            observed_change: resend.observed_change,
                            bytes: Vec::new(),
                            read: true,
                            sent_path: resend.sent_path.clone(),
                            blob_bid: None,
                            blob_done: true,
                            sealed: Some(resend.sealed.clone()),
                            sealed_is_blob: false,
                            stamp: Some(resend.stamp.clone()),
                            commit_emitted: true,
                            after_412: None,
                            upload: None,
                        };
                        self.resend = None;
                        self.sending = Some(sending);
                        self.retry_get_412 = true;
                    }
                    Ok(Reply::Precondition { current }) => {
                        let sending = Sending {
                            epoch: resend.epoch.clone(),
                            push: resend.push.clone(),
                            local_path: resend.local_path.clone(),
                            observed_change: resend.observed_change,
                            bytes: Vec::new(),
                            read: true,
                            sent_path: resend.sent_path.clone(),
                            blob_bid: None,
                            blob_done: true,
                            sealed: Some(resend.sealed.clone()),
                            sealed_is_blob: false,
                            stamp: Some(resend.stamp.clone()),
                            commit_emitted: true,
                            after_412: None,
                            upload: None,
                        };
                        self.resend = None;
                        self.sending = Some(sending.clone());
                        self.push_412(now, sending, current, true);
                    }
                    Ok(_) => {
                        self.hash_retries.remove(&resend.push.key);
                        self.resend = None;
                    }
                    Err(Fault::Cancelled | Fault::Lost | Fault::UnusableResponse) => {}
                    Err(Fault::Budget {
                        scope: BudgetScope::File,
                        wait,
                    }) => {
                        self.hold_file(now, resend.push.key.clone(), wait);
                    }
                    Err(
                        Fault::Busy { .. }
                        | Fault::Refused(_)
                        | Fault::Edge
                        | Fault::Stop(_)
                        | Fault::Budget { .. }
                        | Fault::UploadExpired
                        | Fault::StaleEpoch
                        | Fault::MissingWriteEpoch
                        | Fault::StaleTip
                        | Fault::StaleParent
                        | Fault::ThinningBusy(_)
                        | Fault::HistoryReserve { .. },
                    ) => {}
                    Err(Fault::Quota(_)) => {
                        self.file_quota_held(now, &resend.push, &resend.local_path);
                        self.salvage_unconfirmed();
                        self.resend = None;
                    }
                    Err(Fault::HashMismatch) => {
                        let key = resend.push.key.clone();
                        let count = self.hash_retries.get(&key).copied().unwrap_or(0) + 1;
                        if count >= 2 {
                            self.hash_retries.remove(&key);
                            self.state.parked.insert(
                                (key, Lane::Writes),
                                crate::state::Park {
                                    status: 400,
                                    max: None,
                                    app: self.cfg.app_version.clone(),
                                },
                            );
                            self.dirty();
                            self.owe_park_persist();
                            self.notice(RoundKind::WritesParked413, "writes parked until they fit");
                            self.salvage_unconfirmed();
                            self.resend = None;
                        } else {
                            self.hash_retries.insert(key, count);
                            self.queue.push_front(resend.push.clone());
                            self.resend = None;
                        }
                    }
                    Err(Fault::NoResend { status, max }) => {
                        self.hash_retries.remove(&resend.push.key);
                        self.state.parked.insert(
                            (resend.push.key.clone(), Lane::Writes),
                            crate::state::Park {
                                status,
                                max,
                                app: self.cfg.app_version.clone(),
                            },
                        );
                        self.dirty();
                        self.owe_park_persist();
                        self.notice(RoundKind::WritesParked413, "writes parked until they fit");
                        self.salvage_unconfirmed();
                        self.resend = None;
                    }
                    Err(Fault::NotFound | Fault::CursorExpired | Fault::BrowseTooLarge) => {
                        self.hash_retries.remove(&resend.push.key);
                        self.notice(RoundKind::PushFailedRetry, "a push failed, retrying it");
                        self.resend = None;
                    }
                }
            }
        }
    }

    pub(in crate::engine) fn push_mismatch(&mut self, now: Millis, sending: &Sending, key: &Key) {
        let part = sending.upload.as_ref().is_some_and(|upload| {
            upload.id.is_some() && upload.aborting.is_none() && upload.next <= upload.parts
        });
        if part {
            let upload = self
                .sending
                .as_mut()
                .and_then(|live| live.upload.as_mut())
                .expect("a part in flight");
            upload.mismatches += 1;
            if upload.mismatches >= 2 {
                upload.aborting = Some(AbortThen::ObjectRule);
            }
            return;
        }
        if sending
            .upload
            .as_ref()
            .is_some_and(|upload| upload.aborting.is_some())
        {
            return;
        }
        self.object_mismatch(now, sending, key);
    }

    pub(in crate::engine) fn park_400(&mut self, now: Millis, push: &Push, key: &Key) {
        self.hash_retries.remove(key);
        self.state.parked.insert(
            (key.clone(), Lane::Writes),
            crate::state::Park {
                status: 400,
                max: None,
                app: self.cfg.app_version.clone(),
            },
        );
        self.dirty();
        self.owe_park_persist();
        self.notice(RoundKind::WritesParked413, "writes parked until they fit");
        self.drop_claims_behind_hold(now, push);
        self.sending = None;
    }

    pub(in crate::engine) fn abort_landed(
        &mut self,
        now: Millis,
        sending: &Sending,
        key: &Key,
        then: AbortThen,
    ) {
        self.salvage_unconfirmed();
        match then {
            AbortThen::ObjectRule => self.object_mismatch(now, sending, key),
            AbortThen::QuotaHold => {
                self.file_quota_held(now, &sending.push, &sending.local_path);
                self.sending = None;
            }
            AbortThen::Park => self.park_400(now, &sending.push, key),
        }
    }

    pub(in crate::engine) fn file_quota_held(
        &mut self,
        now: Millis,
        push: &Push,
        local_path: &str,
    ) {
        self.quota_held.insert(push.path.clone());
        if !local_path.is_empty() {
            self.quota_held.insert(local_path.to_owned());
        }
        self.drop_claims_behind_hold(now, push);
    }

    pub(in crate::engine) fn quota_refused(&mut self, now: Millis, sending: &Sending) {
        let abort_first = sending
            .upload
            .as_ref()
            .is_some_and(|upload| upload.id.is_some() && upload.aborting.is_none());
        if abort_first
            && let Some(live) = self.sending.as_mut()
            && let Some(upload) = live.upload.as_mut()
        {
            upload.aborting = Some(AbortThen::QuotaHold);
            return;
        }
        self.file_quota_held(now, &sending.push, &sending.local_path);
        self.sending = None;
    }

    pub(in crate::engine) fn object_mismatch(&mut self, now: Millis, sending: &Sending, key: &Key) {
        let count = self.hash_retries.get(key).copied().unwrap_or(0) + 1;
        if count >= 2 {
            let open = sending
                .upload
                .as_ref()
                .is_some_and(|upload| upload.id.is_some() && upload.aborting.is_none());
            if open
                && let Some(live) = self.sending.as_mut()
                && let Some(upload) = live.upload.as_mut()
            {
                upload.aborting = Some(AbortThen::Park);
                return;
            }
            self.park_400(now, &sending.push, key);
        } else {
            self.hash_retries.insert(key.clone(), count);
            self.salvage_unconfirmed();
            if let Some(live) = self.sending.as_mut() {
                live.commit_emitted = false;
                live.sealed = None;
                live.stamp = None;
                live.upload = None;
            }
        }
    }

    pub(in crate::engine) fn push_expired(&mut self, now: Millis, sending: &Sending, key: &Key) {
        if let Some(then) = sending.upload.as_ref().and_then(|upload| upload.aborting) {
            self.abort_landed(now, sending, key, then);
            return;
        }
        if sending
            .upload
            .as_ref()
            .is_some_and(|upload| upload.id.is_none())
        {
            return;
        }
        self.salvage_unconfirmed();
        if self.upload_recreated.contains(key) {
            self.note_push_again(now, &sending.push);
            self.sending = None;
            return;
        }
        self.upload_recreated.insert(key.clone());
        if let Some(live) = self.sending.as_mut() {
            live.upload = None;
            live.commit_emitted = false;
        }
    }
}
