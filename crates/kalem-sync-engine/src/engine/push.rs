mod floors;

mod cycles;

mod seal;

use super::budget::BudgetSend;
use super::*;

impl Engine {
    #[allow(
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 241 lines"
    )]
    pub(super) fn poll_push(&mut self, now: Millis, gov: &Governor) -> Step {
        if self.fenced_writes_stopped(now) || self.history_plan_blocked() {
            self.sub = ExecSub::End;
            return self.poll_execute(now, gov);
        }
        if self.live_save_owed
            && (self.sending.is_some()
                || self.resend.is_some()
                || !self.queue.is_empty()
                || !self.cycle_staged.is_empty())
        {
            if self.state_dirty || self.state.strays != self.strays_now() {
                return self.emit_persist(PersistSlot::Park);
            }
            self.live_save_owed = false;
        }
        if self.verify_blob.is_some() {
            let Some(key) = self.sending_blob_key() else {
                self.verify_blob = None;
                return self.recover();
            };
            if self.state.parked.contains_key(&(key.clone(), Lane::Reads)) {
                self.drop_blob_verification(now);
                return self.poll_push(now, gov);
            }
            if !gov.admits(now, Lane::Reads) {
                return self.wait_on_held_push(now, gov);
            }
            if self
                .budget_hold(now, gov, &BudgetSend::read(&key))
                .is_some()
            {
                return self.wait_on_held_push(now, gov);
            }
            let op = if self.blob_ranges(&key) {
                self.range_op(&key)
            } else {
                self.verify_blob_op(key)
            };
            return self.emit_remote(op, Outstanding::Get(GetSlot::VerifyBlob));
        }
        if let Some(follow) = self.retry_blob_412.clone() {
            let bid = follow
                .meta
                .blob
                .as_ref()
                .map(|blob| blob.id.clone())
                .unwrap_or_default();
            let bkey = blob_key(&bid);
            if bkey
                .as_ref()
                .is_some_and(|key| self.state.parked.contains_key(&(key.clone(), Lane::Reads)))
            {
                self.hold_parked_blob_412(now, follow.fkey, follow.version, bid);
                return self.poll(now, gov, &mut || 0);
            }
            if !gov.admits(now, Lane::Reads) {
                return self.wait_on_held_push(now, gov);
            }
            if bkey
                .as_ref()
                .is_some_and(|key| self.budget_hold(now, gov, &BudgetSend::read(key)).is_some())
            {
                return self.wait_on_held_push(now, gov);
            }
            match bkey {
                Some(key) => {
                    let op = if self.blob_ranges(&key) {
                        self.range_op(&key)
                    } else {
                        RemoteOp::Get { key }
                    };
                    self.outstanding = Some(Outstanding::Get(GetSlot::Blob {
                        fkey: follow.fkey.clone(),
                        version: follow.version.clone(),
                        meta: Box::new(follow.meta.clone()),
                    }));
                    return Step::Io(Io::Remote(op));
                }
                None => {
                    self.retry_blob_412 = None;
                    self.unfetched.insert(follow.fkey.clone());
                    self.state.pending.insert(
                        follow.fkey.clone(),
                        Pending {
                            version: follow.version.clone(),
                            hold: None,
                        },
                    );
                    self.dirty();
                    self.sending = None;
                    return self.poll_push(now, gov);
                }
            }
        }
        if self.retry_get_412 {
            if !gov.admits(now, Lane::Reads) {
                return self.wait_on_held_push(now, gov);
            }
            let Some(sending) = self.sending.clone() else {
                self.retry_get_412 = false;
                return self.poll_push(now, gov);
            };
            if self
                .state
                .parked
                .contains_key(&(sending.push.key.clone(), Lane::Reads))
            {
                self.noresend_skip.insert(sending.push.key.clone());
                self.skip_until_change(&sending);
                self.sending = None;
                self.retry_get_412 = false;
                return self.poll_push(now, gov);
            }
            if self
                .budget_hold(now, gov, &BudgetSend::read(&sending.push.key))
                .is_some()
            {
                return self.wait_on_held_push(now, gov);
            }
            let key = sending.push.key.clone();
            let op = if self.row_ranges(&key) {
                self.range_op(&key)
            } else {
                RemoteOp::Get { key }
            };
            self.outstanding = Some(Outstanding::Get(GetSlot::After412));
            return Step::Io(Io::Remote(op));
        }
        if self.resend.is_some() {
            let resend = self.resend.clone().expect("resend");
            if self.resend_invalidated_by_floor(&resend) {
                return self.drop_invalidated_writes_and_rescan(now);
            }
            if !gov.admits(now, Lane::Writes) {
                return self.wait_on_held_push(now, gov);
            }
            if self.noresend_skip.contains(&resend.push.key) {
                self.push_suppressed_epoch
                    .insert(resend.push.path.clone(), self.change_epoch);
                if resend.local_path != resend.push.path {
                    self.push_suppressed_epoch
                        .insert(resend.local_path.clone(), self.change_epoch);
                }
                return Step::Wait(self.next_wake(now, gov));
            }
            let send = BudgetSend::write(&resend.push.key, resend.sealed.bytes().len() as u64);
            if self.budget_hold(now, gov, &send).is_some() {
                return self.wait_on_held_push(now, gov);
            }
            if self.sealed_quota_held(gov, &resend.push, resend.sealed.bytes().len() as u64, false)
            {
                self.note_quota_held(now, gov, &resend.push, &resend.local_path);
                self.resend = None;
                return self.poll_push(now, gov);
            }
            return self.emit_write(
                RemoteOp::Put {
                    key: resend.push.key.clone(),
                    cond: resend.push.cond.clone(),
                    body: resend.sealed.clone(),
                    epoch: resend.epoch.clone(),
                },
                PutSlot::Resend,
            );
        }
        if let Some(sending) = self.sending.clone() {
            return self.poll_sending(now, gov, sending);
        }
        if !self.cycle_staged.is_empty() {
            if self
                .cycle_staged
                .iter()
                .any(|staged| self.sending_invalidated_by_floor(staged))
            {
                return self.drop_invalidated_writes_and_rescan(now);
            }
            let staged = self.cycle_staged.pop_front().expect("non-empty cycle");
            self.sending = Some(staged.clone());
            return self.poll_sending(now, gov, staged);
        }
        if self
            .queue
            .iter()
            .any(|push| self.push_invalidated_by_floor(push))
        {
            return self.drop_invalidated_writes_and_rescan(now);
        }
        if let Some(push) = self.queue.pop_front() {
            if push.cond == Cond::IfNoneMatchAny
                && let Some(version) = self.contradicted_creates.get(&push.key)
            {
                let recheck = self.stale_rechecks.get(&push.key);
                if recheck.is_none_or(|(previous, _)| previous != version) {
                    self.stale_rechecks.insert(
                        push.key.clone(),
                        (version.clone(), Some(now.as_u64().saturating_add(60_000))),
                    );
                }
                self.push_suppressed_epoch
                    .insert(push.path.clone(), self.change_epoch);
                self.idle_claims_behind(&push);
                return self.poll_push(now, gov);
            }
            if self.cycle_held.contains(&push.key) {
                self.note_push_again(now, &push);
                return self.poll_push(now, gov);
            }
            if self.due_gated(&push) && !self.push_due(&push, now) {
                self.backstop_due(&push, now);
                self.drop_claims_behind_hold(now, &push);
                return self.poll_push(now, gov);
            }
            if plan::sender::is_claim(&push, &self.state) && self.cycle_fellow_unready(&push, now) {
                self.note_push_again(now, &push);
                return self.poll_push(now, gov);
            }
            if self
                .budget_hold(now, gov, &BudgetSend::write(&push.key, 0))
                .is_some()
            {
                self.queue.push_front(push);
                return self.wait_on_held_push(now, gov);
            }
            if push.blake3.is_some()
                && push.base.is_none()
                && !gov.quota_admits(class_of(&push.path), true, true, false)
            {
                self.note_quota_held(now, gov, &push, &push.path);
                return self.poll_push(now, gov);
            }
            if !gov.admits(now, Lane::Writes) {
                self.queue.push_front(push);
                return self.wait_on_held_push(now, gov);
            }
            if self.cfg.object_max.is_some() && plan::sender::is_claim(&push, &self.state) {
                let mut all: Vec<Push> = self.queue.iter().cloned().collect();
                all.push(push.clone());
                let in_cycle = plan::sender::claim_cycles(&all, &self.state);
                if in_cycle.contains(&push.key)
                    && self
                        .queue
                        .iter()
                        .any(|fellow| fellow.key != push.key && in_cycle.contains(&fellow.key))
                {
                    return self.start_cycle_probe(now, gov, push, &in_cycle);
                }
            }
            return self.start_push(now, gov, push);
        }
        self.sub = ExecSub::End;
        self.poll_execute(now, gov)
    }

    pub(super) fn poll_sending(&mut self, now: Millis, gov: &Governor, sending: Sending) -> Step {
        if self.sending_invalidated_by_floor(&sending) {
            return self.drop_invalidated_writes_and_rescan(now);
        }
        if !sending.read {
            if !gov.admits(now, Lane::Writes) {
                return self.wait_on_held_push(now, gov);
            }
            self.outstanding = Some(Outstanding::ReadPush);
            return Step::Io(Io::Local(LocalOp::Read(vec![sending.local_path.clone()])));
        }
        if sending.sealed.is_none() {
            self.seal_now(now);
        }
        if self.park_owed {
            self.park_owed = false;
            return self.emit_persist(PersistSlot::Park);
        }
        self.continue_sending(now, gov)
    }

    pub(super) fn continue_sending(&mut self, now: Millis, gov: &Governor) -> Step {
        let Some(sending) = self.sending.clone() else {
            return self.poll_push(now, gov);
        };
        if self.sending_invalidated_by_floor(&sending) {
            return self.drop_invalidated_writes_and_rescan(now);
        }
        if sending
            .stamp
            .as_ref()
            .is_some_and(|stamp| stamp.counter > self.lease_persisted)
        {
            return self.emit_persist(PersistSlot::Lease);
        }
        if sending.sealed.is_none() {
            self.sending = None;
            return self.poll_push(now, gov);
        }
        let aborting = sending
            .upload
            .as_ref()
            .is_some_and(|upload| upload.aborting.is_some());
        let lane_open = if aborting {
            gov.admits_abort(now)
        } else {
            gov.admits(now, Lane::Writes)
        };
        if !lane_open {
            return self.wait_on_held_push(now, gov);
        }
        let slot = if sending.sealed_is_blob {
            PutSlot::Blob
        } else {
            PutSlot::Push
        };
        let key = if sending.sealed_is_blob {
            match sending.blob_bid.as_deref().and_then(blob_key) {
                Some(key) => key,
                None => {
                    self.sending = None;
                    return self.poll_push(now, gov);
                }
            }
        } else {
            sending.push.key.clone()
        };
        let sealed_len = sending
            .sealed
            .as_ref()
            .map_or(0, |sealed| sealed.bytes().len() as u64);
        let send = BudgetSend::write(&key, if aborting { 0 } else { sealed_len });
        if self.budget_hold(now, gov, &send).is_some() {
            return self.wait_on_held_push(now, gov);
        }
        let cond = if sending.sealed_is_blob {
            Cond::IfNoneMatchAny
        } else {
            sending.push.cond.clone()
        };
        let sealed = sending.sealed.clone().expect("sealed");
        let admitted = aborting
            || sending
                .upload
                .as_ref()
                .is_some_and(|upload| upload.id.is_some());
        if !admitted
            && self.sealed_quota_held(
                gov,
                &sending.push,
                sealed.bytes().len() as u64,
                sending.sealed_is_blob,
            )
        {
            self.note_quota_held(now, gov, &sending.push, &sending.local_path);
            self.sending = None;
            return self.poll_push(now, gov);
        }
        if sealed.bytes().len() as u64 > self.caps.single_put_max {
            return self.emit_upload_step(sending, slot, key, cond);
        }
        self.emit_write(
            RemoteOp::Put {
                key,
                cond,
                body: sealed,
                epoch: sending.epoch.clone(),
            },
            slot,
        )
    }

    pub(super) fn emit_upload_step(
        &mut self,
        sending: Sending,
        slot: PutSlot,
        key: Key,
        cond: Cond,
    ) -> Step {
        let sealed = sending.sealed.clone().expect("sealed");
        let mut sending = sending;
        if sending.upload.is_none() {
            match UploadState::start(sealed.bytes(), self.caps.part_size) {
                Some(state) => {
                    sending.upload = Some(state);
                    self.sending = Some(sending.clone());
                }
                None => {
                    return self.emit_write(
                        RemoteOp::Put {
                            key,
                            cond,
                            body: sealed,
                            epoch: sending.epoch.clone(),
                        },
                        slot,
                    );
                }
            }
        }
        let upload = sending.upload.clone().expect("started");
        let Some(op) = Self::upload_op(
            &key,
            cond,
            &sealed,
            self.caps.part_size,
            &upload,
            sending.epoch.as_ref(),
        ) else {
            return self.recover();
        };
        self.emit_write(op, slot)
    }

    pub(super) fn upload_op(
        key: &Key,
        cond: Cond,
        sealed: &Sealed,
        part_size: u64,
        upload: &UploadState,
        epoch: Option<&ProofEpoch>,
    ) -> Option<RemoteOp> {
        if upload.aborting.is_some() {
            return Some(RemoteOp::UploadAbort {
                upload: upload.id.clone()?,
            });
        }
        if let Some(id) = upload.id.clone() {
            if upload.next > upload.parts {
                return Some(RemoteOp::UploadComplete {
                    upload: id,
                    epoch: epoch.cloned(),
                });
            }
            let at = usize::try_from(upload.next - 1).ok()?;
            let slices = slice_parts(sealed.bytes(), usize::try_from(part_size).ok()?)?;
            let part = slices.get(at)?;
            return Some(RemoteOp::UploadPart {
                upload: id,
                epoch: epoch.cloned(),
                n: upload.next,
                body: Body::inline(part.to_vec()),
                hash: part_hash(part),
            });
        }
        Some(RemoteOp::UploadCreate {
            epoch: epoch.cloned(),
            key: key.clone(),
            cond,
            size: sealed.bytes().len() as u64,
            parts: upload.parts,
            hash: upload.hash,
        })
    }

    pub(super) fn due_gated(&self, push: &Push) -> bool {
        if self.bind.first_sync && !self.first_done {
            return false;
        }
        if self.bulk_approved.contains(&push.key)
            || self.state.bulk_keep.contains(&push.key)
            || self.missing_reupload.contains(&push.key)
            || self.has_valid_older_consent(&push.key)
        {
            return false;
        }
        matches!(
            push.reason,
            PushReason::Edit | PushReason::Create | PushReason::Delete | PushReason::Clash
        )
    }

    pub(super) fn push_due(&self, push: &Push, now: Millis) -> bool {
        let Some(view) = self.local_view.as_ref() else {
            return true;
        };
        let holder_map = plan::scope::holders(view, &self.state, &self.keys);
        let verdicts = plan::scope::judge(view, &self.state);
        let path = plan::scope::local_for_key(
            &push.key,
            view,
            &self.state,
            &self.keys,
            &holder_map,
            &verdicts,
        )
        .unwrap_or_else(|| push.path.clone());
        match self.sched.due_at(&path) {
            Some(due) => due <= now.as_u64(),
            None => false,
        }
    }

    pub(super) fn backstop_due(&mut self, push: &Push, now: Millis) {
        let Some(view) = self.local_view.clone() else {
            return;
        };
        let holder_map = plan::scope::holders(&view, &self.state, &self.keys);
        let verdicts = plan::scope::judge(&view, &self.state);
        let path = plan::scope::local_for_key(
            &push.key,
            &view,
            &self.state,
            &self.keys,
            &holder_map,
            &verdicts,
        )
        .unwrap_or_else(|| push.path.clone());
        if self.sched.due_at(&path).is_none() {
            let backdated =
                Millis::from_u64(now.as_u64().saturating_sub(crate::sched::PUSH_IDLE_MS));
            self.sched
                .note_change(backdated, &path, SchedOrigin::Unknown);
        }
    }

    fn first_sync_remote_pair(
        &self,
        key: &Key,
        is_delete: bool,
    ) -> Option<&crate::state::FirstSyncRow> {
        let decision = self.state.first_sync.as_ref()?;
        if decision.answer != Some(FirstSyncAnswer::UseThis) {
            return None;
        }
        decision.compared.iter().find(|row| {
            row.local_key != row.remote_key
                && !row.tomb
                && if is_delete {
                    row.remote_key == key.as_str()
                } else {
                    row.local_key == key.as_str()
                }
        })
    }

    pub(super) fn first_sync_has_our_tomb(&self, row: &crate::state::FirstSyncRow) -> bool {
        let Some(key) = Key::parse(&row.remote_key) else {
            return false;
        };
        let Some(replacement) = self
            .state
            .first_sync
            .as_ref()
            .and_then(|d| d.replacements.get(&row.remote_key))
        else {
            return false;
        };
        let is_ours = |stamp: &Stamp| {
            stamp.counter == replacement.tomb_counter
                && stamp.device.as_str() == replacement.tomb_device
        };
        match self.remote_view.objects.get(&key) {
            Some(RemoteObject::Tomb { meta, .. }) => is_ours(&meta.stamp),
            Some(RemoteObject::File { version, meta, .. })
                if version.as_str() == row.remote_version
                    || (row.remote_path == meta.path
                        && row.remote_hash.as_deref()
                            == Some(meta.blake3.to_b64url().as_str())) =>
            {
                self.state
                    .entries
                    .get(&key)
                    .is_some_and(|entry| entry.base == Base::Tomb && is_ours(&entry.stamp))
            }
            Some(RemoteObject::Same { version }) => {
                self.state.entries.get(&key).is_some_and(|entry| {
                    (entry.version == *version || version.as_str() == row.remote_version)
                        && entry.base == Base::Tomb
                        && is_ours(&entry.stamp)
                })
            }
            _ => false,
        }
    }

    pub(super) fn confirm_first_sync_stage(&mut self, push: &Push, read_path: &str) {
        let Some(row) = self.first_sync_remote_pair(&push.key, false) else {
            return;
        };
        let Some(hash) = push.blake3 else {
            return;
        };
        if !matches!(push.cond, Cond::IfNoneMatchAny)
            || row.local_hash.as_deref() != Some(hash.to_b64url().as_str())
            || read_path != row.staging_path()
        {
            return;
        }
        if let Some(key) = Key::parse(&row.remote_key) {
            self.state.first_sync_cleanup.insert((key, hash));
            self.dirty();
            self.owe_park_persist();
        }
    }

    pub(super) fn complete_first_sync_stage(
        &mut self,
        now: Millis,
        mut replacement: crate::state::FirstSyncReplacement,
        staged: bool,
    ) {
        let Some(sending) = self.sending.as_ref() else {
            return;
        };
        if !staged {
            self.key_notices.push(plan::Notice::new(
                Some(sending.push.key.clone()),
                plan::KeyKind::UnreadableFile,
                "a replacement could not be staged".to_owned(),
            ));
            self.sending = None;
            return;
        }
        self.seal_now(now);
        let Some(sending) = self.sending.as_ref() else {
            return;
        };
        let Some(stamp) = sending.stamp.as_ref() else {
            return;
        };
        replacement.tomb_counter = stamp.counter;
        replacement.tomb_device = stamp.device.as_str().to_owned();
        if let Some(decision) = self.state.first_sync.as_mut() {
            decision
                .replacements
                .insert(sending.push.key.as_str().to_owned(), replacement);
            self.dirty();
            self.owe_park_persist();
        }
    }

    pub(super) fn start_push(&mut self, now: Millis, gov: &Governor, push: Push) -> Step {
        let Some(view) = self.local_view.clone() else {
            return self.poll_push(now, gov);
        };
        let holder_map = plan::scope::holders(&view, &self.state, &self.keys);
        let verdicts = plan::scope::judge(&view, &self.state);
        let mut local_path = plan::scope::local_for_key(
            &push.key,
            &view,
            &self.state,
            &self.keys,
            &holder_map,
            &verdicts,
        );
        if self.noresend_skip.contains(&push.key) {
            self.push_suppressed_epoch
                .insert(push.path.clone(), self.change_epoch);
            if let Some(path) = local_path.as_deref()
                && path != push.path
            {
                self.push_suppressed_epoch
                    .insert(path.to_owned(), self.change_epoch);
            }
            return self.poll_push(now, gov);
        }
        let tomb = push.blake3.is_none();
        let pair = self.first_sync_remote_pair(&push.key, tomb);
        if !tomb && let Some(pair) = pair {
            if !self.first_sync_has_our_tomb(pair) {
                return self.poll_push(now, gov);
            }
            local_path = Some(pair.staging_path());
        }
        let stage = if tomb && let Some(pair) = pair {
            let source = pair.local_path.clone();
            let Some(expect) = pair.local_hash.as_deref().and_then(B3::parse_b64url) else {
                return self.poll_push(now, gov);
            };
            let Some(file) = view.files.get(&source) else {
                return self.poll_push(now, gov);
            };
            let Some(replace) = self.queue.iter().find(|candidate| {
                candidate.key.as_str() == pair.local_key
                    && candidate.blake3 == Some(expect)
                    && matches!(candidate.cond, Cond::IfNoneMatchAny)
            }) else {
                return self.poll_push(now, gov);
            };
            Some((
                LocalOp::StageFirstSync {
                    source,
                    target: pair.staging_path(),
                    expect,
                },
                crate::state::FirstSyncReplacement {
                    tomb_counter: 0,
                    tomb_device: String::new(),
                    path: replace.path.clone(),
                    size: file.size,
                    ident: replace
                        .ident
                        .as_ref()
                        .map(|ident| ident.as_str().to_owned()),
                },
            ))
        } else {
            None
        };
        let loser_stands = local_path.as_deref().is_some_and(|path| {
            view.files
                .get(path)
                .is_some_and(|found| self.keys.key_of(path, &found.ident) == push.key)
        });
        let merge_tomb = tomb && push.reason == PushReason::Merge && !loser_stands;
        let occupied = local_path.is_some();
        match (local_path, tomb) {
            (Some(_), true) if !merge_tomb => self.poll_push(now, gov),
            (None, false) => self.poll_push(now, gov),
            (Some(path), false) => {
                let sending = Sending {
                    epoch: self.proof_epoch.clone(),
                    push,
                    local_path: path,
                    observed_change: self.change_epoch,
                    bytes: Vec::new(),
                    read: false,
                    sent_path: String::new(),
                    blob_bid: None,
                    blob_done: false,
                    sealed: None,
                    sealed_is_blob: false,
                    stamp: None,
                    commit_emitted: false,
                    after_412: None,
                    upload: None,
                };
                self.sending = Some(sending.clone());
                self.outstanding = Some(Outstanding::ReadPush);
                Step::Io(Io::Local(LocalOp::Read(vec![sending.local_path.clone()])))
            }
            (_, true) => {
                debug_assert!(merge_tomb || !occupied);
                self.sending = Some(Sending {
                    epoch: self.proof_epoch.clone(),
                    push,
                    local_path: String::new(),
                    observed_change: self.scan_change_epoch,
                    bytes: Vec::new(),
                    read: true,
                    sent_path: String::new(),
                    blob_bid: None,
                    blob_done: true,
                    sealed: None,
                    sealed_is_blob: false,
                    stamp: None,
                    commit_emitted: false,
                    after_412: None,
                    upload: None,
                });
                if let Some((op, replacement)) = stage {
                    self.outstanding = Some(Outstanding::StageFirstSync {
                        op: op.clone(),
                        replacement,
                    });
                    return Step::Io(Io::Local(op));
                }
                self.seal_now(now);
                self.continue_sending(now, gov)
            }
        }
    }
}
