use super::*;
use crate::engine::history_read::{HistoryOpenError, Walk, current_history_head};
use crate::hist::Manifest;
use crate::state::history::intent::{PublishedCheckpoint, valid_oid};

const CAS_RETRIES: u8 = 3;

#[derive(Default)]
pub(super) enum ExactAppend {
    #[default]
    Unresolved,
    Walking(Box<Walk>),
    Absent,
    Competing,
    Ready,
}

impl Engine {
    pub(super) fn confirm_history_append(&mut self, body: &Sealed, version: Version) {
        let cut = self.history_write.cut.take().expect("confirmed cut");
        let key = cut.meta().key.clone();
        let row = HistoryRow {
            version: version.clone(),
            size: body.bytes().len() as u64,
            hash: *body.sha256(),
        };
        let marker = crate::hist::read_sealed_marker(&self.keys, &key, body.bytes());
        let history = &mut self.state.history;
        let archive_bids = crate::hist::archive_blob_ids(cut.archive());
        history.archive_rows.extend(archive_bids.iter().copied());
        let prior = history.rows.insert(key.clone(), row.clone());
        history.heads.insert(
            key.device().clone(),
            HeadRecord {
                evidence: cut.head_evidence(),
                version: version.clone(),
                row_hash: row.hash,
                archive_complete: true,
                archive_bids,
                marker,
            },
        );
        self.mark_vouch_stale();
        self.clear_history_damage(key.device());
        self.note_history_record_size(prior.map(|row| row.size), row.size);
        self.history_write.previous = Some((version, cut));
        self.record_history_publication();
        self.bump_history_inventory(false);
    }

    pub(super) fn note_staged_counter(&mut self, counter: u64) {
        self.state.history.staged_counter = self.state.history.staged_counter.max(counter);
    }

    pub(super) fn restage_history(&mut self) {
        if self.history_append_outstanding() {
            return;
        }
        if let Some(counter) = self
            .history_intent()
            .map(|intent| intent.meta.key.counter())
        {
            self.note_staged_counter(counter);
        }
        self.state.history.outbox = None;
        self.history_write.exact = ExactAppend::Unresolved;
        self.history_write.cut = None;
        self.history_write.blob = None;
        self.history_write.dependency_cursor = None;
        self.history_write.verify = None;
        self.history_write.absent_blob = None;
        self.dirty();
        self.owe_park_persist();
    }

    pub(super) fn wait_for_settled_round(&mut self, key: Key) {
        self.history_write.disproved = Some((key, self.history_write.settled_rounds));
    }

    pub(in crate::engine) fn note_settled_round(&mut self) {
        self.history_write.settled_rounds += 1;
    }

    pub(in crate::engine) fn history_read_waiting(&self) -> bool {
        self.history_exact_key().is_none()
            && self
                .history_write
                .verify
                .as_ref()
                .zip(self.history_write.disproved.as_ref())
                .is_some_and(|(key, (read, mark))| {
                    key == read && self.history_write.settled_rounds == *mark
                })
    }

    pub(super) fn history_slot_available(&self) -> bool {
        self.state.history.outbox.is_none()
            || (self.history_slot().is_some()
                && self.history_intent().is_none()
                && matches!(
                    self.history_write.exact,
                    ExactAppend::Absent | ExactAppend::Competing
                ))
    }

    pub(super) fn repair_source_ok(&self) -> bool {
        self.own_head_damaged()
            && self.history_wait() == Some(HistoryWait::Damaged)
            && !self.history_authority_held()
            && !self.clock_exhausted()
    }

    pub(in crate::engine) fn recheck_after_own_damage(&mut self) {
        if self.history_slot().is_some() && matches!(self.history_write.exact, ExactAppend::Ready) {
            self.recheck_history_append();
        }
    }

    pub(in crate::engine) fn history_repair_active(&self) -> bool {
        self.history_wait() == Some(HistoryWait::Damaged)
            && !self.history_authority_held()
            && !self.clock_exhausted()
            && self.history_intent().is_some_and(|intent| {
                (self.own_head_damaged() || intent.restart)
                    && !(self.own_head_damaged()
                        && self
                            .own_history_tip()
                            .is_some_and(|(tip, _)| tip == intent.meta.key))
            })
            && !self.history_inventory_full()
            && self.history_write.hold.is_none()
            && self.history_write.reserve_until.is_none()
    }

    pub fn history_repair_oid(&self, interval: u64) -> Option<&str> {
        self.repair_source_ok()
            .then(|| self.history_confirmed_oid(interval))
            .flatten()
    }

    pub(super) fn expire_history_reserve(&mut self, now: Millis) {
        if self
            .history_write
            .reserve_until
            .is_some_and(|until| until <= now)
        {
            self.history_write.reserve_until = None;
            self.history_write.reserve_status = None;
        }
        self.prune_history_budget_waits(now);
    }

    pub(in crate::engine) fn complete_reserve_reply(
        &mut self,
        now: Millis,
        epoch_changed: bool,
        result: &Result<Reply, Fault>,
    ) -> Option<bool> {
        let Err(fault @ Fault::HistoryReserve { .. }) = result else {
            return None;
        };
        match self.outstanding {
            Some(Outstanding::HistoryWrite(_)) if !epoch_changed => {
                self.finish(now, Done::Remote(Err(fault.clone())));
                Some(true)
            }
            Some(
                Outstanding::List
                | Outstanding::Changes
                | Outstanding::Get(_)
                | Outstanding::Put { .. }
                | Outstanding::HistoryGet(_),
            ) => {
                self.history_write.unexpected_reserve_until = Some(Millis::from_u64(
                    now.as_u64().saturating_add(crate::gov::BACKOFF_MIN_MS),
                ));
                self.outstanding = None;
                Some(false)
            }
            _ => None,
        }
    }

    pub(super) fn recheck_history_append(&mut self) {
        self.history_write.exact = ExactAppend::Unresolved;
        self.fetch_forced = true;
    }

    pub(super) fn note_append_sent(&mut self) {
        self.history_write.unsent_since_staged = false;
        self.history_write.cas_refused = false;
    }

    pub(super) fn recheck_refused_append(&mut self) {
        self.recheck_history_append();
        self.history_write.cas_refused = true;
    }

    pub(super) fn history_exact_key(&self) -> Option<&HistoryKey> {
        let intent = self.history_slot()?;
        match &self.history_write.exact {
            ExactAppend::Unresolved => Some(&intent.meta.key),
            ExactAppend::Walking(walk) => walk.key(),
            _ => None,
        }
    }

    pub(super) fn history_append_reconciled(&mut self, now: Millis) -> bool {
        let intent = self.history_slot().expect("pending History intent");
        let tip = self.own_history_tip();
        match self.history_write.exact {
            ExactAppend::Ready if intent.tip == tip => return true,
            ExactAppend::Ready => {
                if !self.history_append_may_be_out()
                    && self.publication_already_landed(tip.as_ref())
                {
                    self.record_history_publication();
                    return false;
                }
                self.recheck_history_append();
                return false;
            }
            ExactAppend::Unresolved => {
                if let Some((version, cut)) = &self.history_write.previous
                    && cut.meta().key == intent.meta.key
                    && tip.as_ref() == Some(&(intent.meta.key.clone(), version.clone()))
                    && self
                        .state
                        .history
                        .rows
                        .get(&intent.meta.key)
                        .is_some_and(|row| {
                            current_history_head(&self.state.history, &intent.meta.key, row)
                        })
                {
                    let evidence = cut.head_evidence();
                    self.compare_history_exact(evidence);
                }
                return false;
            }
            ExactAppend::Walking(_) => return false,
            ExactAppend::Absent | ExactAppend::Competing => {}
        }

        if self.history_intent().is_some() && self.history_ready(now) {
            self.retry_history_append(tip);
        }
        matches!(self.history_write.exact, ExactAppend::Ready)
    }

    pub(super) fn restage_uncovered_cut(&mut self) {
        if matches!(self.history_write.exact, ExactAppend::Ready)
            && !self.history_append_may_be_out()
            && let Some(intent) = self.history_intent()
        {
            let tip = intent.tip.clone();
            self.restage_saved_checkpoint(tip);
        } else {
            self.recheck_history_append();
        }
    }

    fn retry_history_append(&mut self, tip: Option<HistoryRef>) {
        if self.publication_already_landed(tip.as_ref()) {
            self.record_history_publication();
            return;
        }
        let intent = self.history_intent().expect("pending History intent");
        let repair = self.repair_source_ok();
        let restart = intent.restart;
        let covers = intent
            .materialize_full(&self.keys)
            .is_some_and(|cut| cut.covers(&self.state.history.floors));
        let (same_tip, parent, full) = (intent.tip == tip, intent.meta.parent, intent.meta.full);
        if !covers && same_tip {
            self.restage_saved_checkpoint(tip);
            return;
        }
        let resend = same_tip && (!repair || (full && covers));
        if resend
            && matches!(self.history_write.exact, ExactAppend::Absent)
            && !self.history_write.cas_refused
        {
            self.history_write.exact = ExactAppend::Ready;
            return;
        }
        if self.history_write.cas_retries == CAS_RETRIES {
            self.history_write.hold = Some(HistoryPublishHold::Conflict);
            return;
        }
        self.history_write.cas_retries += 1;
        if resend {
            self.history_write.exact = ExactAppend::Ready;
            return;
        }
        let Some(tip) = tip else {
            if repair || restart {
                if covers {
                    let mut full = self
                        .history_intent()
                        .expect("pending History intent")
                        .clone();
                    full.use_full_at(None);
                    self.save_history_intent(full);
                } else {
                    self.restage_saved_checkpoint(None);
                }
            } else {
                self.history_write.hold = Some(HistoryPublishHold::Conflict);
            }
            return;
        };
        match parent.cmp(&Some(tip.0.counter())) {
            std::cmp::Ordering::Equal if covers => {
                let mut full = self
                    .history_intent()
                    .expect("pending History intent")
                    .clone();
                full.use_full_at(Some(tip));
                self.save_history_intent(full);
            }
            std::cmp::Ordering::Equal if repair || !covers => {
                self.restage_saved_checkpoint(Some(tip))
            }
            std::cmp::Ordering::Less => self.restage_saved_checkpoint(Some(tip)),
            std::cmp::Ordering::Greater if repair || restart => {
                self.restage_saved_checkpoint(Some(tip))
            }
            std::cmp::Ordering::Equal | std::cmp::Ordering::Greater => {
                self.history_write.hold = Some(HistoryPublishHold::Conflict);
            }
        }
    }

    pub(super) fn history_publication_id(&self, interval: u64, oid: &str) -> [u8; 16] {
        let confirmed = self
            .state
            .history
            .published
            .as_ref()
            .map_or(0, |value| value.count);
        crate::hist::publication_id(&self.keys, &self.state.device, interval, oid, confirmed)
    }

    pub fn history_tip_matches_oid(&self, now: Millis, interval: u64, oid: &str) -> bool {
        if self.history_write.grant != Some(interval)
            || !self.can_stage_history(now)
            || !valid_oid(oid)
        {
            return false;
        }
        let pub_id = self.history_publication_id(interval, oid);
        self.own_tip_matches_publication(self.own_history_tip().as_ref(), pub_id, None, None)
    }

    pub fn confirm_landed_history_oid(&mut self, now: Millis, interval: u64, oid: &str) -> bool {
        if !self.history_tip_matches_oid(now, interval, oid) {
            return false;
        }
        self.record_landed_history_publication(interval, oid.to_owned());
        true
    }

    pub(super) fn record_history_publication(&mut self) {
        let intent = self.state.history.outbox.take().expect("confirmed intent");
        let ack_gaps = intent.ack_gaps;
        self.commit_history_publication(intent.interval, intent.oid, Some(intent.meta.key));
        if !ack_gaps.is_empty() {
            self.commit_acknowledged_gaps(ack_gaps);
        }
    }

    fn record_landed_history_publication(&mut self, interval: u64, oid: String) {
        let key = self
            .state
            .history
            .outbox
            .take()
            .map(|intent| intent.meta.key);
        self.commit_history_publication(interval, oid, key);
    }

    fn commit_history_publication(&mut self, interval: u64, oid: String, key: Option<HistoryKey>) {
        let history = &mut self.state.history;
        history.published = Some(PublishedCheckpoint {
            interval,
            oid,
            count: history
                .published
                .as_ref()
                .map_or(1, |value| value.count + 1),
        });
        if let Some(key) = key.and_then(|key| Key::parse_remote(&key.wire_key())) {
            self.retire_hash_resend(&key);
        }
        self.invalidate_history_proofs();
        self.history_write.cut = None;
        self.history_write.dependency_cursor = None;
        self.dirty();
        self.owe_live_save();
        self.owe_park_persist();
    }

    pub(super) fn own_tip_matches_publication(
        &self,
        tip: Option<&HistoryRef>,
        pub_id: [u8; 16],
        base_tip: Option<&HistoryRef>,
        max_key: Option<&HistoryKey>,
    ) -> bool {
        if self.own_head_damaged() {
            return false;
        }
        let Some((key, version)) = tip else {
            return false;
        };
        if base_tip.is_some_and(|(base, _)| key <= base) {
            return false;
        }
        if max_key.is_some_and(|max| key >= max) {
            return false;
        }
        self.history_write
            .previous
            .as_ref()
            .is_some_and(|(accepted, cut)| {
                accepted == version && &cut.meta().key == key && cut.meta().pub_id == Some(pub_id)
            })
    }

    fn publication_already_landed(&self, tip: Option<&HistoryRef>) -> bool {
        let Some(intent) = self.history_intent() else {
            return false;
        };
        let Some(pub_id) = intent.meta.pub_id else {
            return false;
        };
        self.own_tip_matches_publication(tip, pub_id, intent.tip.as_ref(), Some(&intent.meta.key))
    }

    fn history_append_may_be_out(&self) -> bool {
        !self.history_write.unsent_since_staged
    }

    fn restage_saved_checkpoint(&mut self, tip: Option<HistoryRef>) {
        let intent = self.history_intent().expect("pending History intent");
        let pub_id = intent
            .meta
            .pub_id
            .unwrap_or_else(|| self.history_publication_id(intent.interval, &intent.oid));
        let accepted = self.state.history.heads.get(&self.state.device);
        let Some(key) = next_history_key_above(
            &self.state.device,
            accepted.map(|head| &head.evidence.key),
            tip.as_ref().map(|(key, _)| key),
            Some(&intent.meta.key),
            self.state.history.staged_counter,
        ) else {
            self.history_write.hold = Some(HistoryPublishHold::CounterExhausted);
            return;
        };
        #[cfg(test)]
        let pub_id = if self.publication_mutation == PublicationMutation::NewPubIdOnRestage {
            let mut hash = blake3::Hasher::new();
            hash.update(&pub_id);
            hash.update(&key.counter().to_be_bytes());
            hash.finalize().as_bytes()[..16]
                .try_into()
                .expect("16-byte mutated pub_id")
        } else {
            pub_id
        };
        let Some(cut) = intent.materialize_full(&self.keys) else {
            self.history_write.hold = Some(HistoryPublishHold::InvalidIntent);
            return;
        };
        let restart = intent.restart;
        let ack_gaps = intent.ack_gaps.clone();
        let checkpoint = HistoryCheckpoint {
            oid: &intent.oid,
            time: intent.meta.time,
            reason: &intent.meta.reason,
            title: intent.meta.title.as_deref(),
            after_gap: true,
            restart,
            cut: HistoryCut {
                archive: cut.archive().clone(),
                witnesses: Default::default(),
                coverage: cut.coverage().clone(),
            },
            blob_sizes: &[],
            trial: intent.trial.unwrap_or(cut.coverage().file_max <= 5_000_000),
        };
        match self.prepare_history_intent(checkpoint, key, tip.as_ref(), pub_id, ack_gaps) {
            Ok(replacement) => self.save_history_intent(replacement),
            Err(_) => self.history_write.hold = Some(HistoryPublishHold::Preflight),
        }
    }

    pub(super) fn complete_history_exact_read(
        &mut self,
        now: Millis,
        wire: Key,
        result: Result<Reply, Fault>,
    ) {
        let Some(key) = self.history_exact_key().cloned() else {
            return;
        };
        if wire.as_str() != key.wire_key() {
            return;
        }
        let row = self.state.history.rows.get(&key);
        match result {
            Ok(Reply::Object {
                parts: 1,
                version,
                body,
            }) if row.is_some_and(|row| row.version == version) => {
                match self.open_history_segment(&key, row.expect("listed row"), body.bytes()) {
                    Ok(manifest) => self.advance_history_exact(key, manifest),
                    Err(HistoryOpenError::RowMismatch) => self.recheck_history_append(),
                    Err(HistoryOpenError::Refused(_)) => {
                        self.history_write.hold = Some(HistoryPublishHold::Conflict);
                    }
                }
            }
            Ok(Reply::Object { parts: 1, .. }) => self.recheck_history_append(),
            Err(Fault::NotFound)
                if row.is_none() && matches!(self.history_write.exact, ExactAppend::Unresolved) =>
            {
                self.history_write.exact = ExactAppend::Absent;
            }
            Err(Fault::NotFound) => self.recheck_history_append(),
            Err(fault) => {
                self.apply_history_fault(now, HistoryRequest::ExactRead { key: &wire }, &fault);
            }
            Ok(_) => self.history_write.hold = Some(HistoryPublishHold::Conflict),
        }
    }

    fn advance_history_exact(&mut self, key: HistoryKey, manifest: Manifest) {
        let mut walk = match std::mem::take(&mut self.history_write.exact) {
            ExactAppend::Walking(walk) => walk,
            _ => Box::new(Walk::new(key)),
        };
        if !walk.take_manifest(manifest, &self.state.history.rows) {
            self.history_write.hold = Some(HistoryPublishHold::Conflict);
        } else if walk.key().is_none() {
            let cut = walk.base.expect("complete History walk");
            self.compare_history_exact(cut.head_evidence());
        } else {
            self.history_write.exact = ExactAppend::Walking(walk);
        }
    }

    fn compare_history_exact(&mut self, evidence: crate::hist::HeadEvidence) {
        let intent = self.history_slot().expect("pending History intent");
        let Some(staged) = intent.materialize_full(&self.keys) else {
            self.history_write.hold = Some(HistoryPublishHold::InvalidIntent);
            return;
        };
        if evidence.matches(&staged) {
            self.record_history_publication();
        } else if evidence.tx_id != intent.meta.tx_id
            && self
                .own_history_tip()
                .is_some_and(|(tip, _)| tip >= evidence.key)
        {
            self.history_write.exact = ExactAppend::Competing;
        } else {
            self.history_write.hold = Some(HistoryPublishHold::Conflict);
        }
    }
}
