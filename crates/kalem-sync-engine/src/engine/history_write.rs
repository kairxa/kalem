use super::status::{HistoryExclusion, HistoryPublicationStatus, HistoryReserveStatus};
use super::*;

mod faults;
mod recovery;
mod view;
use crate::hist::{
    ArchiveRow, Coverage, HistoryCut, HistoryKey, HistoryPublication, HistoryServiceLimits,
    HistoryWrite, Materialized, Omission, PreflightStop, prepare_history,
};
use crate::model::DeviceId;
use crate::remote::HistoryRef;
use crate::state::history::intent::HistoryIntent;
use crate::state::{HeadRecord, HistoryRow};
use faults::{HistoryRequest, NextHistoryRequest, history_stopped};
use recovery::ExactAppend;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryPublishHold {
    CounterExhausted,
    Capacity,
    Conflict,
    ClosedInterval,
    InvalidIntent,
    Preflight,
    Reserve,
}

pub struct HistoryCheckpoint<'a> {
    pub oid: &'a str,
    pub time: u64,
    pub reason: &'a str,
    pub title: Option<&'a str>,
    pub after_gap: bool,
    pub restart: bool,
    pub cut: HistoryCut,
    pub blob_sizes: &'a [(Key, u64)],
    pub trial: bool,
}

#[derive(Default)]
pub(super) struct HistoryWriter {
    grant: Option<u64>,
    pub(super) unexpected_reserve_until: Option<Millis>,
    reserve_until: Option<Millis>,
    reserve_status: Option<HistoryReserveStatus>,
    exclusion: Option<HistoryExclusion>,
    hold: Option<HistoryPublishHold>,
    cut: Option<Materialized>,
    previous: Option<(Version, Materialized)>,
    blob: Option<(Key, Sealed)>,
    dependency_cursor: Option<String>,
    verify: Option<Key>,
    recheck_blobs: bool,
    absent_blob: Option<Key>,
    exact: ExactAppend,
    cas_retries: u8,
    unsent_since_staged: bool,
    cas_refused: bool,
    disproved: Option<(Key, u64)>,
    settled_rounds: u64,
    budget_waits: BTreeMap<Key, Millis>,
    hash_resent: BTreeSet<Key>,
}

pub struct HistoryDependency<'a> {
    pub oid: &'a str,
    pub path: &'a str,
    pub key: &'a Key,
    pub size: u64,
}

pub(super) fn shrinks(bytes: &[u8]) -> bool {
    miniz_oxide::deflate::compress_to_vec(bytes, 6).len() < bytes.len()
}

#[must_use]
pub fn next_history_key(
    device: &DeviceId,
    accepted: Option<&HistoryKey>,
    listed: Option<&HistoryKey>,
    staged: Option<&HistoryKey>,
) -> Option<HistoryKey> {
    next_history_key_above(device, accepted, listed, staged, 0)
}

pub(super) fn next_history_key_above(
    device: &DeviceId,
    accepted: Option<&HistoryKey>,
    listed: Option<&HistoryKey>,
    staged: Option<&HistoryKey>,
    floor: u64,
) -> Option<HistoryKey> {
    let high_water = [accepted, listed, staged]
        .into_iter()
        .flatten()
        .filter(|key| key.device() == device)
        .map(HistoryKey::counter)
        .chain(std::iter::once(floor))
        .max()
        .unwrap_or(0);
    HistoryKey::new(device.clone(), high_water.saturating_add(1))
}

impl HistoryExclusion {
    fn from_coverage(coverage: &Coverage) -> Option<Self> {
        if coverage.omitted.is_empty() && coverage.unknown.is_empty() {
            return None;
        }
        let mut summary = Self {
            too_large: false,
            excluded: false,
            unsupported: false,
            unknown: !coverage.unknown.is_empty(),
            file_max: coverage.file_max,
        };
        for reason in coverage.omitted.values() {
            match reason {
                Omission::TooLarge => summary.too_large = true,
                Omission::Excluded => summary.excluded = true,
                Omission::Unsupported => summary.unsupported = true,
            }
        }
        Some(summary)
    }
}

impl Engine {
    pub fn set_history_interval(&mut self, interval: Option<u64>) {
        if self.history_write.grant == interval {
            return;
        }
        self.history_write.grant = interval;
        self.history_write.reserve_status = None;
        self.invalidate_history_proofs();
        self.history_write.cut = None;
        self.history_write.previous = None;
        self.history_write.blob = None;
        self.history_write.dependency_cursor = None;
        if matches!(self.outstanding, Some(Outstanding::HistoryWrite(_))) {
            self.outstanding = None;
        }
        if interval.is_some() {
            self.fetch_forced = true;
        }
    }

    pub(super) fn invalidate_history_proofs(&mut self) {
        self.history_write.exact = ExactAppend::Unresolved;
        self.history_write.verify = None;
        self.history_write.absent_blob = None;
        self.history_write.recheck_blobs = self.state.history.outbox.is_some();
    }

    pub fn history_publish_hold(&self, now: Millis) -> Option<HistoryPublishHold> {
        if self.state.history.outbox.is_some() && self.history_intent().is_none() {
            Some(HistoryPublishHold::ClosedInterval)
        } else if self.history_write.grant.is_some() && self.history_inventory_full() {
            Some(HistoryPublishHold::Capacity)
        } else if self.history_write.reserve_until.is_some_and(|at| at > now) {
            Some(HistoryPublishHold::Reserve)
        } else {
            self.history_write.hold
        }
    }

    pub(super) fn history_publication_status(&self, confirmed: bool) -> HistoryPublicationStatus {
        let enabled = self.history_write.grant.is_some();
        let pending = self.history_intent().is_some();
        let reserve = self.history_write.reserve_status;
        let first_blocked = enabled
            && !confirmed
            && (reserve.is_some()
                || self.history_write.hold == Some(HistoryPublishHold::Preflight));
        HistoryPublicationStatus {
            enabled,
            pending,
            reopen_pending: self.state.history.outbox.as_ref().is_some_and(|intent| {
                intent.vault == self.keys.rpid
                    && intent.meta.key.device() == &self.state.device
                    && !pending
            }),
            reserve,
            first_blocked,
            exclusion: self.history_write.exclusion,
        }
    }

    pub(super) fn remember_own_history_tip(&mut self, version: Version, cut: Materialized) {
        if self.history_write.grant.is_some() && cut.meta().key.device() == &self.state.device {
            self.history_write.previous = Some((version, cut));
        }
    }

    pub(super) fn history_cut_ready(&self, now: Millis) -> bool {
        self.caps.needs_write_epoch
            && self.booted
            && self.stage == Stage::Idle
            && self.state.pause.is_none()
            && !self.relist_paused
            && !self.epoch_held
            && !self.persist_blocked
            && !self.fetch_forced
            && self.page_retry_after.is_none()
            && !self.fetch_needed(now)
            && !self.sched.hint_pending()
            && !self.fenced_writes_stopped(now)
    }

    pub fn history_archive_row(
        &self,
        path: &str,
        identity: &crate::model::IdentOf,
        bytes: &[u8],
    ) -> Result<(ArchiveRow, u64), vault::SealFail> {
        use crate::model::IdentOf;
        let blob = blob_key(&bid(&self.keys.blob, bytes)).expect("canonical blob key");
        let size = if self.blob_proven(blob.id(), ProofUse::Live) {
            0
        } else {
            self.seal_dependency(&blob, bytes)?.bytes().len() as u64
        };
        let ident = match identity {
            IdentOf::Id(ident) | IdentOf::Unparseable { ident: Some(ident) } => Some(ident.clone()),
            _ => None,
        };
        let live_key = (*identity != IdentOf::Out).then(|| self.keys.key_of(path, identity));
        Ok((
            ArchiveRow {
                blob,
                size: bytes.len() as u64,
                live_key,
                ident,
            },
            size,
        ))
    }

    pub fn stage_history(
        &mut self,
        now: Millis,
        checkpoint: HistoryCheckpoint<'_>,
    ) -> Result<bool, PreflightStop> {
        if !self.can_stage_history(now) {
            return Ok(false);
        }
        let interval = self
            .history_write
            .grant
            .expect("staging requires an active interval");
        if self.confirm_landed_history_oid(now, interval, checkpoint.oid) {
            if checkpoint.restart {
                let gaps = self.damaged_foreign_boundaries();
                if !gaps.is_empty() {
                    self.commit_acknowledged_gaps(gaps);
                }
            }
            return Ok(true);
        }
        let tip = self.own_history_tip();
        let accepted = self.state.history.heads.get(&self.state.device);
        let staged = self.history_slot().map(|entry| &entry.meta.key);
        let key = next_history_key_above(
            &self.state.device,
            accepted.map(|head| &head.evidence.key),
            tip.as_ref().map(|(key, _)| key),
            staged,
            self.state.history.staged_counter,
        );
        let Some(key) = key else {
            self.history_write.hold = Some(HistoryPublishHold::CounterExhausted);
            return Ok(false);
        };
        let pub_id = self.history_publication_id(interval, checkpoint.oid);
        self.history_write.exclusion = HistoryExclusion::from_coverage(&checkpoint.cut.coverage);
        let ack_gaps = if checkpoint.restart {
            self.damaged_foreign_boundaries()
        } else {
            BTreeMap::new()
        };
        match self.prepare_history_intent(checkpoint, key, tip.as_ref(), pub_id, ack_gaps) {
            Ok(intent) => {
                self.save_history_intent(intent);
                self.history_write.cas_retries = 0;
                Ok(true)
            }
            Err(reason) => {
                self.history_write.hold = Some(HistoryPublishHold::Preflight);
                Err(reason)
            }
        }
    }

    fn save_history_intent(&mut self, intent: HistoryIntent) {
        self.note_staged_counter(intent.meta.key.counter());
        self.state.history.outbox = Some(intent);
        self.history_write.exact = ExactAppend::Ready;
        self.history_write.cut = None;
        self.history_write.blob = None;
        self.history_write.dependency_cursor = None;
        self.history_write.verify = None;
        self.history_write.absent_blob = None;
        self.history_write.unsent_since_staged = true;
        self.history_write.cas_refused = false;
        self.dirty();
        self.owe_live_save();
    }

    fn prepare_history_intent(
        &self,
        mut checkpoint: HistoryCheckpoint<'_>,
        key: HistoryKey,
        tip: Option<&HistoryRef>,
        pub_id: [u8; 16],
        ack_gaps: BTreeMap<DeviceId, crate::state::history::damage::DamageBoundary>,
    ) -> Result<HistoryIntent, PreflightStop> {
        let previous = self
            .history_write
            .previous
            .as_ref()
            .filter(|_| !self.own_head_damaged() && !checkpoint.restart)
            .and_then(|(version, cut)| {
                (tip == Some(&(cut.meta().key.clone(), version.clone()))).then_some(cut)
            });
        let publication = if checkpoint.restart || self.own_head_damaged() {
            HistoryPublication::TipRecovery
        } else if checkpoint.after_gap {
            HistoryPublication::AfterGap
        } else if previous.is_none() && tip.is_some() {
            HistoryPublication::TipRecovery
        } else {
            HistoryPublication::Continuous
        };
        let floors = &self.state.history.floors;
        checkpoint.cut.witnesses.clone_from(floors);
        let limits = HistoryServiceLimits {
            trial: checkpoint.trial,
            single_put_max: self
                .caps
                .single_put_max
                .min(self.cfg.object_max.unwrap_or(u64::MAX)),
        };
        let prepared = prepare_history(
            &self.keys,
            &HistoryWrite {
                key,
                time: checkpoint.time,
                reason: checkpoint.reason,
                title: checkpoint.title,
                parent: tip.map(|(key, _)| key),
                previous,
                confirmed: self
                    .state
                    .history
                    .published
                    .as_ref()
                    .map_or(0, |value| value.count),
                publication,
                floors,
                history_only_blob_sizes: checkpoint.blob_sizes,
                pub_id: Some(pub_id),
            },
            &checkpoint.cut,
            &limits,
        )?;
        let mut intent = HistoryIntent::new(
            self.keys.rpid.clone(),
            self.history_write
                .grant
                .expect("staging requires an active interval"),
            checkpoint.oid.to_owned(),
            tip.cloned(),
            &prepared,
        )
        .ok_or(PreflightStop::InvalidManifest)?;
        intent.trial = Some(checkpoint.trial);
        intent.restart = checkpoint.restart;
        intent.ack_gaps = ack_gaps;
        Ok(intent)
    }

    fn history_send_blocked(&self, now: Millis, gov: &Governor, lane: Lane) -> bool {
        !self.history_operation_ready(now)
            || (self.history_exact_key().is_none() && !self.history_entry_admitted())
            || self.live_save_owed
            || self
                .history_write
                .reserve_until
                .is_some_and(|until| until > now)
            || (self.history_append_outstanding() && !self.history_append_valid(now))
            || history_stopped(gov)
            || !gov.admits(now, lane)
    }

    fn history_operation_ready(&self, now: Millis) -> bool {
        if self.history_exact_key().is_some() {
            self.history_cut_ready(now) && self.history_write.hold.is_none()
        } else {
            self.history_intent().is_some() && self.history_ready(now)
        }
    }

    fn history_entry_admitted(&self) -> bool {
        let Some(intent) = self.history_intent() else {
            return false;
        };
        self.history_ordinary_ready()
            || (self.repair_source_ok()
                && intent.meta.full
                && intent.tip == self.own_history_tip()
                && self
                    .history_write
                    .cut
                    .as_ref()
                    .is_some_and(|cut| cut.covers(&self.state.history.floors)))
    }

    fn history_append_outstanding(&self) -> bool {
        matches!(
            self.outstanding,
            Some(Outstanding::HistoryWrite(RemoteOp::HistoryAppend { .. }))
        )
    }

    fn history_append_valid(&self, now: Millis) -> bool {
        !self.vouch_stale()
            && self
                .history_intent()
                .is_some_and(|intent| intent.tip == self.own_history_tip())
            && self
                .history_write
                .cut
                .as_ref()
                .is_some_and(|cut| cut.covers(&self.state.history.floors))
            && self.history_dependency(now).is_none()
    }

    pub fn history_handoff(
        &self,
        now: Millis,
        gov: &Governor,
        interval: Option<u64>,
        op: &RemoteOp,
    ) -> bool {
        matches!(self.outstanding.as_ref(), Some(Outstanding::HistoryWrite(pending)) if pending == op)
            && interval == self.history_write.grant
            && !self.history_send_blocked(now, gov, op.lane())
            && self.budget_hold(now, gov, &self.budget_send(op)).is_none()
    }

    pub fn is_history_operation(&self, op: &RemoteOp) -> bool {
        matches!(
            op,
            RemoteOp::HistoryAppend { .. } | RemoteOp::HistoryBlobCreate { .. }
        ) || matches!(self.outstanding.as_ref(), Some(Outstanding::HistoryWrite(pending)) if pending == op)
    }

    pub(super) fn poll_history_write(&mut self, now: Millis, gov: &Governor) -> Option<Step> {
        self.history_slot()?;
        self.expire_history_reserve(now);
        if !self.history_operation_ready(now) {
            return None;
        }
        if self.live_save_owed {
            return Some(self.emit_persist(PersistSlot::Park));
        }
        let ready = self.history_append_reconciled(now);
        if self.live_save_owed {
            return Some(self.emit_persist(PersistSlot::Park));
        }
        if !ready {
            return if self.history_exact_key().is_some() {
                self.emit_history_write(now, gov)
            } else {
                None
            };
        }
        if self.history_write.cut.is_none() {
            self.history_write.cut = self.history_intent()?.materialize_full(&self.keys);
        }
        let Some(cut) = &self.history_write.cut else {
            self.history_write.hold = Some(HistoryPublishHold::InvalidIntent);
            return None;
        };
        if !cut.covers(&self.state.history.floors) {
            self.restage_uncovered_cut();
            return None;
        }
        self.revouch(now);
        if self.history_cut_needs_anchor(now) {
            if !self.page_retry_after.is_some_and(|at| at > now)
                && !self.history_send_blocked(now, gov, Lane::Reads)
            {
                self.arm_anchor_relist();
                return Some(self.poll_idle(now, gov));
            }
            return None;
        }
        self.clear_proved_dependency(now);
        self.check_history_blob(now);
        self.emit_history_write(now, gov)
    }

    fn clear_proved_dependency(&mut self, now: Millis) {
        let key = self
            .history_write
            .blob
            .as_ref()
            .map(|(key, _)| key)
            .or(self.history_write.verify.as_ref());
        if key.is_some_and(|key| self.blob_proven(key.id(), ProofUse::History { now })) {
            self.history_write.blob = None;
            self.history_write.verify = None;
        }
    }

    fn history_blob_recheck_needed(&self, key: &Key, now: Millis) -> bool {
        self.history_write.absent_blob.as_ref() != Some(key)
            && ((self.history_write.recheck_blobs && !self.ledger_holds(key.id()))
                || self.ledger_aged(key.id(), now))
    }

    fn check_history_blob(&mut self, now: Millis) {
        #[cfg(test)]
        if self
            .history_dependency(now)
            .is_some_and(|dep| self.plant_aged_hold(dep.key.id(), now))
        {
            self.history_write.hold = Some(HistoryPublishHold::Conflict);
            return;
        }
        if self.history_write.verify.is_none()
            && let Some(dep) = self.history_dependency(now)
            && self.history_blob_recheck_needed(dep.key, now)
        {
            self.history_write.verify = Some(dep.key.clone());
        }
    }

    pub(super) fn emit_history_write(&mut self, now: Millis, gov: &Governor) -> Option<Step> {
        let lane = self.history_operation_lane();
        if self.history_send_blocked(now, gov, lane) {
            return None;
        }
        let Some(op) = self.history_candidate(now)? else {
            self.history_write.hold = Some(HistoryPublishHold::InvalidIntent);
            return None;
        };
        if self.budget_hold(now, gov, &self.budget_send(&op)).is_some() {
            return None;
        }
        if matches!(op, RemoteOp::HistoryAppend { .. }) {
            self.note_append_sent();
        }
        Some(self.emit_remote(op.clone(), Outstanding::HistoryWrite(op)))
    }

    fn history_candidate(&self, now: Millis) -> Option<Option<RemoteOp>> {
        Some(match self.next_history_request(now)? {
            NextHistoryRequest::Outstanding(op) => Some(op.clone()),
            NextHistoryRequest::ExactRead(key) => Some(RemoteOp::Get {
                key: Key::parse_remote(&key.wire_key()).expect("canonical History key"),
            }),
            NextHistoryRequest::DependencyRead(_) if self.history_read_waiting() => return None,
            NextHistoryRequest::DependencyRead(key) => Some(RemoteOp::Get { key: key.clone() }),
            NextHistoryRequest::Create(key, body) => Some(RemoteOp::HistoryBlobCreate {
                epoch: self.proof_epoch.clone(),
                key: key.clone(),
                body: body.clone(),
            }),
            NextHistoryRequest::Append(intent) => {
                let marker = self
                    .history_write
                    .cut
                    .as_ref()
                    .and_then(|cut| self.archive_marker_of(cut, now));
                intent
                    .seal_candidate(&self.keys, marker.as_ref())
                    .filter(|body| self.history_body_fits(body))
                    .map(|body| RemoteOp::HistoryAppend {
                        epoch: self.proof_epoch.clone(),
                        key: intent.meta.key.clone(),
                        tip: intent.tip.clone(),
                        parent: intent.parent.clone(),
                        body,
                    })
            }
        })
    }

    fn history_dependency(&self, now: Millis) -> Option<HistoryDependency<'_>> {
        let intent = self.history_intent()?;
        let cut = self.history_write.cut.as_ref()?;
        let missing = |(_, row): &(&String, &ArchiveRow)| {
            !self.blob_proven(row.blob.id(), ProofUse::History { now })
        };
        let (path, row) = if let Some(cursor) = &self.history_write.dependency_cursor {
            cut.archive()
                .range::<String, _>((
                    std::ops::Bound::Included(cursor),
                    std::ops::Bound::Unbounded,
                ))
                .find(missing)
                .or_else(|| {
                    cut.archive()
                        .range::<String, _>((
                            std::ops::Bound::Unbounded,
                            std::ops::Bound::Excluded(cursor),
                        ))
                        .find(missing)
                })
        } else {
            cut.archive().iter().find(missing)
        }?;
        Some(HistoryDependency {
            oid: &intent.oid,
            path,
            key: &row.blob,
            size: row.size,
        })
    }

    pub fn history_blob_needed(&self, now: Millis) -> Option<HistoryDependency<'_>> {
        if self.history_exact_key().is_some()
            || !self.history_ready(now)
            || !self.history_entry_admitted()
            || self.live_save_owed
            || self.vouch_stale()
            || self.history_cut_needs_anchor(now)
            || self.history_write.blob.is_some()
            || self.history_write.verify.is_some()
            || self
                .history_write
                .reserve_until
                .is_some_and(|until| until > now)
        {
            return None;
        }
        self.history_dependency(now)
            .filter(|dep| !self.history_blob_recheck_needed(dep.key, now))
    }

    pub fn defer_history_handoff(&mut self) {
        if matches!(self.outstanding, Some(Outstanding::HistoryWrite(_))) {
            self.outstanding = None;
        }
    }

    pub fn supply_history_blob(&mut self, now: Millis, oid: &str, key: &Key, bytes: &[u8]) -> bool {
        if self.history_exact_key().is_some()
            || !self.history_ready(now)
            || !self.history_entry_admitted()
            || self.history_write.blob.is_some()
        {
            return false;
        }
        let Some(dep) = self.history_dependency(now) else {
            return false;
        };
        if dep.oid != oid || dep.key != key || dep.size != bytes.len() as u64 {
            return false;
        }
        let Ok(sealed) = self.seal_dependency(key, bytes) else {
            return false;
        };
        if !self.history_body_fits(&sealed) {
            self.restage_history();
            return false;
        }
        self.history_write.dependency_cursor = Some(dep.path.to_owned());
        self.history_write.blob = Some((key.clone(), sealed));
        true
    }

    fn history_body_fits(&self, sealed: &Sealed) -> bool {
        let size = sealed.bytes().len() as u64;
        size <= self.caps.single_put_max && self.cfg.object_max.is_none_or(|max| size <= max)
    }

    pub(super) fn seal_dependency(
        &self,
        key: &Key,
        bytes: &[u8],
    ) -> Result<Sealed, vault::SealFail> {
        vault::seal_blob(
            &self.keys,
            key,
            &BlobMeta {
                size: bytes.len() as u64,
                deflate: shrinks(bytes),
            },
            bytes,
        )
    }

    pub(super) fn history_write_wake(&self, now: Millis, gov: &Governor) -> Option<Millis> {
        self.history_slot()?;
        if !self.history_operation_ready(now) {
            return None;
        }
        if self.live_save_owed {
            return Some(now);
        }
        if let Some(at) = self.history_write.reserve_until.filter(|at| *at > now) {
            return Some(at);
        }
        if history_stopped(gov) {
            return None;
        }
        if let Some(wake) = self.history_vouch_wake(now, gov) {
            return wake;
        }
        if let Some(Some(op)) = self.history_candidate(now)
            && let Some(at) = self.budget_hold(now, gov, &self.budget_send(&op))
        {
            return Some(at);
        }
        let lane = self.history_operation_lane();
        if self.history_read_waiting() {
            return None;
        }
        if matches!(lane, Lane::Reads)
            || self.history_write.cut.is_none()
            || self.history_write.blob.is_some()
            || self
                .history_dependency(now)
                .is_none_or(|dep| self.history_blob_recheck_needed(dep.key, now))
        {
            return gov
                .admits(now, lane)
                .then_some(now)
                .or_else(|| gov.wait_until(now, lane));
        }
        None
    }
}

impl Engine {
    pub(super) fn complete_history_write(
        &mut self,
        now: Millis,
        op: RemoteOp,
        result: Result<Reply, Fault>,
    ) {
        if self.history_slot().is_none() {
            return;
        }
        if let Err(Fault::HistoryReserve { resource, wait }) = result {
            let at = now.as_u64();
            let until = wait.map(|wait| Millis::from_u64(at.saturating_add(wait)));
            let earliest = Millis::from_u64(at.saturating_add(crate::gov::BACKOFF_MIN_MS));
            let latest = Millis::from_u64(at.saturating_add(crate::gov::BACKOFF_MAX_MS));
            let retry_at = until.unwrap_or(earliest).clamp(earliest, latest);
            self.history_write.reserve_until = Some(retry_at);
            self.history_write.reserve_status = Some(HistoryReserveStatus {
                resource,
                until,
                retry_at,
            });
            return;
        }
        match op {
            RemoteOp::HistoryAppend { key, body, .. } => match result {
                Ok(Reply::Stored {
                    version: Some(version),
                    ..
                }) if !version.as_str().is_empty() => {
                    let read_back = self.own_head_damaged()
                        || self
                            .history_intent()
                            .is_some_and(|intent| intent.restart || !intent.ack_gaps.is_empty());
                    #[cfg(test)]
                    let read_back = read_back
                        && self.publication_mutation != PublicationMutation::CreditBlocked201;
                    if read_back {
                        self.recheck_history_append();
                    } else {
                        self.confirm_history_append(&body, version);
                    }
                }
                Ok(Reply::Precondition { .. }) | Err(Fault::StaleParent | Fault::StaleTip) => {
                    self.recheck_refused_append();
                }
                Err(fault) => {
                    let wire = Key::parse_remote(&key.wire_key()).expect("canonical History key");
                    self.apply_history_fault(now, HistoryRequest::Append { key: &wire }, &fault);
                }
                Ok(_) => self.history_write.hold = Some(HistoryPublishHold::Conflict),
            },
            RemoteOp::HistoryBlobCreate { key, body, .. } => {
                self.complete_history_blob(now, key, &body, result);
            }
            RemoteOp::Get { key } => {
                if key.is_blob() {
                    self.complete_history_blob_read(now, key, result);
                } else {
                    self.complete_history_exact_read(now, key, result);
                }
            }
            _ => unreachable!("only History publication operations are staged here"),
        }
    }

    fn complete_history_blob(
        &mut self,
        now: Millis,
        key: Key,
        body: &Sealed,
        result: Result<Reply, Fault>,
    ) {
        let sent = (*body.sha256(), body.bytes().len() as u64, 1);
        match result {
            Ok(Reply::Stored {
                version: Some(version),
                receipt: Some(receipt),
            }) => {
                #[cfg(test)]
                let sent = if self.publication_mutation == PublicationMutation::TrustReceipts {
                    (receipt.hash, receipt.size, receipt.parts)
                } else {
                    sent
                };
                let said = (
                    &receipt.key,
                    &version,
                    (receipt.hash, receipt.size, receipt.parts),
                );
                match ByteProof::of_write(&key, sent, said, now) {
                    Some(proof) => self.prove_history_blob(key, proof),
                    None => self.history_write.verify = Some(key),
                }
            }
            Ok(Reply::Stored { .. }) => self.history_write.verify = Some(key),
            Ok(Reply::Precondition {
                current: Current::Known(Some(row)),
            }) if row.key == key => {
                let said = row.hash.map(|hash| (hash, row.size, row.parts));
                match said.and_then(|said| {
                    self.echo_proof(&key, sent, (&row.key, &row.version, said), now)
                }) {
                    Some(proof) => self.prove_history_blob(key, proof),
                    None => {
                        if self.blob_proven(key.id(), ProofUse::History { now }) {
                            self.clear_history_blob_work();
                        } else {
                            self.history_write.verify = Some(key);
                        }
                    }
                }
            }
            Ok(Reply::Precondition { .. }) => self.history_write.verify = Some(key),
            Err(fault) => {
                self.apply_history_fault(now, HistoryRequest::Create { key: &key, sent }, &fault);
            }
            Ok(_) => self.history_write.hold = Some(HistoryPublishHold::Conflict),
        }
    }

    fn history_blob_size(&self, key: &Key) -> Option<u64> {
        let cut = self.history_write.cut.as_ref()?;
        cut.archive()
            .values()
            .find(|row| &row.blob == key)
            .map(|row| row.size)
    }

    fn complete_history_blob_read(&mut self, now: Millis, key: Key, result: Result<Reply, Fault>) {
        let expected = self.history_blob_size(&key);
        match result {
            Ok(Reply::Object {
                version,
                body,
                parts,
            }) if let Some(size) = expected
                && let Some(hash) = object_hash(body.bytes(), parts, self.caps.part_size) =>
            {
                match ByteProof::of_read(
                    &self.keys,
                    &key,
                    &Expected::Size(size),
                    (version, hash),
                    body.bytes(),
                    now,
                ) {
                    Some((proof, _)) => self.prove_history_blob(key, proof),
                    None => self.wait_for_settled_round(key),
                }
            }
            Err(Fault::NotFound) => {
                if expected.is_some() {
                    self.history_write.absent_blob = Some(key);
                    self.history_write.verify = None;
                }
            }
            Err(fault) => {
                let read = HistoryRequest::DependencyRead { key: &key };
                self.apply_history_fault(now, read, &fault);
            }
            Ok(_) => self.history_write.hold = Some(HistoryPublishHold::Conflict),
        }
    }

    fn prove_history_blob(&mut self, key: Key, proof: ByteProof) {
        self.retire_hash_resend(&key);
        self.admit_blob_proof(key.id(), proof);
        self.clear_history_blob_work();
    }

    fn clear_history_blob_work(&mut self) {
        self.history_write.disproved = None;
        self.history_write.verify = None;
        self.history_write.absent_blob = None;
        self.history_write.blob = None;
    }
}

#[cfg(test)]
mod tests;
