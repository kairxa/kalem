use super::*;
use crate::model::B3;
use crate::state::history_damage::{DamageBoundary, DamagedBackoff};

fn writer_rows<'a>(
    state: &'a HistoryState,
    device: &'a DeviceId,
    from: Option<&HistoryKey>,
) -> impl Iterator<Item = (&'a HistoryKey, &'a HistoryRow)> + 'a {
    let start = from
        .cloned()
        .unwrap_or_else(|| HistoryKey::new(device.clone(), 1).expect("first History counter"));
    state
        .rows
        .range(start..)
        .take_while(move |(key, _)| key.device() == device)
}

fn damage_boundary(
    state: &HistoryState,
    scope: &str,
    epoch: Option<&ProofEpoch>,
    device: &DeviceId,
    from: Option<HistoryKey>,
) -> DamageBoundary {
    let mut hash = blake3::Hasher::new_derive_key("kalem-sync History damage boundary v1");
    hash_text(&mut hash, scope);
    hash_text(&mut hash, epoch.map_or("", ProofEpoch::as_str));
    if let Some(head) = state.heads.get(device) {
        hash.update(&[1]);
        hash.update(&head.evidence.key.counter().to_le_bytes());
        hash.update(&head.evidence.tx_id);
        hash.update(&head.evidence.parent.unwrap_or(0).to_le_bytes());
        hash.update(head.evidence.digest.as_bytes());
        hash.update(&head.row_hash);
        hash_text(&mut hash, head.version.as_str());
    } else {
        hash.update(&[0]);
    }
    if let Some(from) = &from {
        for (key, row) in writer_rows(state, device, Some(from)) {
            hash_row(&mut hash, key, row);
        }
    } else if let Some((key, row)) = writer_rows(state, device, None).last() {
        hash_row(&mut hash, key, row);
    }
    DamageBoundary {
        from,
        digest: B3::from_bytes(*hash.finalize().as_bytes()),
    }
}

fn hash_text(hash: &mut blake3::Hasher, text: &str) {
    hash.update(&(text.len() as u64).to_le_bytes());
    hash.update(text.as_bytes());
}

fn hash_row(hash: &mut blake3::Hasher, key: &HistoryKey, row: &HistoryRow) {
    hash.update(&key.counter().to_le_bytes());
    hash.update(&row.size.to_le_bytes());
    hash.update(&row.hash);
    hash_text(hash, row.version.as_str());
}

fn foreign_scope(state: &HistoryState, device: &DeviceId, scope: &str) -> bool {
    state
        .heads
        .get(device)
        .is_some_and(|head| head.evidence.scope != scope)
}

fn writer_has_evidence(state: &HistoryState, device: &DeviceId) -> bool {
    state.heads.contains_key(device) || writer_rows(state, device, None).next().is_some()
}

impl HistoryRead {
    pub(super) fn restore_damage(&mut self, state: &mut HistoryState, scope: &str) {
        self.blocked.extend(
            state
                .heads
                .iter()
                .filter(|(_, head)| head.evidence.scope != scope)
                .map(|(device, _)| (device.clone(), BlockedHead::ForeignScope)),
        );
        let mut records = std::mem::take(&mut state.damaged_backoff);
        records.retain(|device, _| {
            !foreign_scope(state, device, scope)
                && (state.inventory_overflow || writer_has_evidence(state, device))
        });
        for (device, record) in &mut records {
            let boundary = damage_boundary(
                state,
                scope,
                state.live_epoch.as_ref(),
                device,
                record.boundary.from.clone(),
            );
            if record.boundary != boundary {
                record.boundary = boundary;
                record.delay_ms = 0;
            }
            if !record.awaiting_probe() {
                self.blocked.insert(device.clone(), record.kind);
            }
        }
        state.damaged_backoff = records;
        let mut gaps = std::mem::take(&mut state.acknowledged_gaps);
        gaps.retain(|device, boundary| {
            !foreign_scope(state, device, scope)
                && (state.inventory_overflow
                    || (writer_has_evidence(state, device)
                        && damage_boundary(
                            state,
                            scope,
                            state.live_epoch.as_ref(),
                            device,
                            boundary.from.clone(),
                        ) == *boundary))
        });
        state.acknowledged_gaps = gaps;
    }

    fn damage_due(&self, device: &DeviceId, now: Millis) -> bool {
        self.damage_retry_at
            .get(device)
            .is_some_and(|&at| at <= now)
    }

    pub(super) fn damage_probe_due(&self, device: &DeviceId, now: Millis) -> bool {
        matches!(
            self.blocked.get(device),
            Some(BlockedHead::Unreadable | BlockedHead::Contradiction)
        ) && self.damage_due(device, now)
    }
}

impl Engine {
    pub(in crate::engine) fn anchor_history_damage(&mut self, now: Millis) {
        if std::mem::replace(&mut self.history_read.damage_clock_ready, true) {
            return;
        }
        let wall = self.calendar.wall_at(now);
        self.history_read.damage_retry_at.extend(
            self.state
                .history
                .damaged_backoff
                .iter()
                .filter(|(_, record)| !record.awaiting_probe())
                .map(|(device, record)| (device.clone(), record.restore_deadline(now, wall))),
        );
    }

    pub(super) fn reset_history_damage(&mut self) {
        self.history_read
            .blocked
            .retain(|_, kind| !kind.is_damage());
        self.history_read.damage_retry_at.clear();
        self.history_read.failed_probes.clear();
        let mut reset = false;
        for record in self.state.history.damaged_backoff.values_mut() {
            reset |= !record.awaiting_probe();
            record.delay_ms = 0;
        }
        if reset {
            self.dirty();
            self.owe_park_persist();
        }
        self.bump_history_inventory(false);
    }

    pub(super) fn retain_history_damage(&mut self) {
        let state = &self.state.history;
        self.history_read
            .failed_probes
            .retain(|key, row| state.rows.get(key) == Some(row));
        let mut dropped = Vec::new();
        let mut changed = Vec::new();
        for (device, record) in &state.damaged_backoff {
            if !writer_has_evidence(state, device) {
                dropped.push(device.clone());
                continue;
            }
            let boundary = damage_boundary(
                state,
                &self.keys.rpid,
                self.proof_epoch.as_ref(),
                device,
                record.boundary.from.clone(),
            );
            if record.boundary != boundary {
                changed.push((device.clone(), boundary));
            }
        }
        for device in dropped {
            self.clear_history_damage(&device);
            self.persist_history_damage();
        }
        for (device, boundary) in changed {
            self.suspend_history_damage(&device);
            let record = self
                .state
                .history
                .damaged_backoff
                .get_mut(&device)
                .expect("known damage");
            record.boundary = boundary;
            record.delay_ms = 0;
            self.persist_history_damage();
        }
        let stale_gaps: Vec<_> = self
            .state
            .history
            .acknowledged_gaps
            .iter()
            .filter(|(device, boundary)| {
                foreign_scope(&self.state.history, device, &self.keys.rpid)
                    || !writer_has_evidence(&self.state.history, device)
                    || damage_boundary(
                        &self.state.history,
                        &self.keys.rpid,
                        self.proof_epoch.as_ref(),
                        device,
                        boundary.from.clone(),
                    ) != **boundary
            })
            .map(|(device, _)| device.clone())
            .collect();
        if !stale_gaps.is_empty() {
            for device in stale_gaps {
                self.state.history.acknowledged_gaps.remove(&device);
            }
            self.persist_history_damage();
        }
    }

    fn suspend_history_damage(&mut self, device: &DeviceId) {
        if self
            .history_read
            .blocked
            .get(device)
            .is_some_and(|kind| kind.is_damage())
        {
            self.history_read.blocked.remove(device);
        }
        self.history_read.damage_retry_at.remove(device);
    }

    pub(in crate::engine) fn clear_history_damage(&mut self, device: &DeviceId) {
        self.suspend_history_damage(device);
        self.state.history.damaged_backoff.remove(device);
        self.state.history.acknowledged_gaps.remove(device);
        self.bump_history_inventory(false);
    }

    pub(super) fn writer_acknowledged(&self, device: &DeviceId) -> bool {
        let state = &self.state.history;
        state.acknowledged_gaps.get(device).is_some_and(|boundary| {
            !foreign_scope(state, device, &self.keys.rpid)
                && writer_has_evidence(state, device)
                && damage_boundary(
                    state,
                    &self.keys.rpid,
                    self.proof_epoch.as_ref(),
                    device,
                    boundary.from.clone(),
                ) == *boundary
        })
    }

    pub(in crate::engine) fn damaged_foreign_boundaries(
        &self,
    ) -> BTreeMap<DeviceId, DamageBoundary> {
        self.history_read
            .blocked
            .iter()
            .filter(|(device, kind)| *device != &self.state.device && kind.is_damage())
            .filter_map(|(device, _)| {
                self.state
                    .history
                    .damaged_backoff
                    .get(device)
                    .filter(|record| !record.awaiting_probe())
                    .map(|record| (device.clone(), record.boundary.clone()))
            })
            .collect()
    }

    pub(in crate::engine) fn commit_acknowledged_gaps(
        &mut self,
        gaps: BTreeMap<DeviceId, DamageBoundary>,
    ) {
        let mut changed = false;
        for (device, boundary) in gaps {
            if device == self.state.device
                || foreign_scope(&self.state.history, &device, &self.keys.rpid)
                || !writer_has_evidence(&self.state.history, &device)
            {
                continue;
            }
            let current = damage_boundary(
                &self.state.history,
                &self.keys.rpid,
                self.proof_epoch.as_ref(),
                &device,
                boundary.from.clone(),
            );
            if current != boundary {
                continue;
            }
            self.clear_history_damage(&device);
            self.state
                .history
                .acknowledged_gaps
                .insert(device, boundary);
            changed = true;
        }
        if changed {
            self.dirty();
            self.accept_history_cursor();
            self.recompute_hidden_rows();
        }
    }

    pub(in crate::engine) fn history_damaged_only(&self) -> bool {
        let state = &self.state.history;
        if !self.has_history_heads()
            || self.history_read.capacity
            || state.inventory_overflow
            || !self.history_read.needs_update.is_empty()
            || self.history_read.needs_feed
            || state.walk_cursor.is_none()
            || self.history_read.active.is_some()
            || self.history_read.save_retry.is_some()
            || self.history_read.blocked.is_empty()
            || !self
                .history_read
                .blocked
                .values()
                .all(|kind| kind.is_damage())
            || state
                .damaged_backoff
                .values()
                .any(DamagedBackoff::awaiting_probe)
        {
            return false;
        }
        let latest = latest_history_rows(&state.rows);
        let resolved_or_damaged = |device: &DeviceId| {
            self.history_read
                .blocked
                .get(device)
                .is_some_and(|kind| kind.is_damage())
                || self.writer_acknowledged(device)
        };
        state.heads.iter().all(|(device, head)| {
            head.evidence.scope == self.keys.rpid
                && (latest
                    .get(device)
                    .is_some_and(|(key, row)| current_history_head(state, key, row))
                    || resolved_or_damaged(device))
        }) && latest.iter().all(|(device, (key, row))| {
            current_history_head(state, key, row) || resolved_or_damaged(device)
        })
    }

    pub(super) fn park_damage_for_update(&mut self, device: &DeviceId) {
        self.suspend_history_damage(device);
        if let Some(record) = self.state.history.damaged_backoff.get_mut(device) {
            record.delay_ms = 0;
            self.persist_history_damage();
        }
    }

    fn persist_history_damage(&mut self) {
        self.dirty();
        if self.stage == Stage::Idle {
            self.owe_park_persist();
        }
    }

    pub(super) fn record_history_damage(
        &mut self,
        now: Millis,
        device: &DeviceId,
        from: Option<HistoryKey>,
        kind: BlockedHead,
    ) {
        self.history_read.needs_confirmation = false;
        if foreign_scope(&self.state.history, device, &self.keys.rpid) {
            self.history_read
                .blocked
                .insert(device.clone(), BlockedHead::ForeignScope);
            self.bump_history_inventory(false);
            return;
        }
        let state = &mut self.state.history;
        let boundary = damage_boundary(
            state,
            &self.keys.rpid,
            self.proof_epoch.as_ref(),
            device,
            from,
        );
        let wall = self.calendar.wall_at(now);
        let record =
            DamagedBackoff::schedule(kind, boundary, wall, state.damaged_backoff.get(device));
        self.history_read.blocked.insert(device.clone(), kind);
        self.history_read.damage_retry_at.insert(
            device.clone(),
            Millis::from_u64(now.as_u64().saturating_add(record.delay_ms)),
        );
        state.damaged_backoff.insert(device.clone(), record);
        self.persist_history_damage();
        if kind.is_damage() && device == &self.state.device {
            self.recheck_after_own_damage();
        }
        self.bump_history_inventory(false);
    }

    fn writer_regressed(&self, device: &DeviceId) -> bool {
        if self.writer_acknowledged(device) {
            return false;
        }
        let state = &self.state.history;
        state.heads.get(device).is_some_and(|head| {
            head.evidence.scope == self.keys.rpid
                && writer_rows(state, device, Some(&head.evidence.key))
                    .next()
                    .is_none()
        })
    }

    fn regressed_writers(&self) -> impl Iterator<Item = &DeviceId> {
        self.state
            .history
            .heads
            .keys()
            .filter(|device| self.writer_regressed(device))
    }

    pub(super) fn damage_awaits_probe(&self, device: &DeviceId) -> bool {
        self.state
            .history
            .damaged_backoff
            .get(device)
            .is_some_and(DamagedBackoff::awaiting_probe)
            && !self.history_read.needs_update.contains_key(device)
    }

    pub(super) fn any_damage_awaits_read(&self) -> bool {
        self.state
            .history
            .damaged_backoff
            .keys()
            .any(|device| self.damage_awaits_probe(device) && !self.writer_regressed(device))
    }

    pub(super) fn regression_refresh_due(&self, now: Millis) -> bool {
        self.regressed_writers().any(|device| {
            !self.history_read.blocked.contains_key(device)
                || self.history_read.damage_due(device, now)
        })
    }

    pub(super) fn confirm_regressed_heads(&mut self, now: Millis) {
        let writers: Vec<_> = self
            .regressed_writers()
            .filter(|device| {
                !self.history_read.blocked.contains_key(*device)
                    || self.history_read.damage_due(device, now)
            })
            .cloned()
            .collect();
        for writer in writers {
            self.record_history_damage(now, &writer, None, BlockedHead::Regression);
        }
    }

    pub(super) fn history_damage_wake(&self, now: Millis, gov: &Governor) -> Option<Millis> {
        let reads = if gov.admits(now, Lane::Reads) {
            now
        } else {
            gov.wait_until(now, Lane::Reads)?
        };
        let reserve = gov.history_read_wait(now, 0).unwrap_or(now);
        let parked = self
            .history_read
            .damage_retry_at
            .iter()
            .map(|(device, &at)| {
                let fetch =
                    if self.history_read.blocked.get(device) == Some(&BlockedHead::Regression) {
                        self.page_retry_after.unwrap_or(now)
                    } else {
                        now
                    };
                at.max(reads).max(reserve).max(fetch).max(now)
            })
            .min();
        let unconfirmed = self
            .regressed_writers()
            .any(|device| !self.history_read.blocked.contains_key(device))
            .then(|| {
                let fetch = self.page_retry_after.unwrap_or(now);
                reads.max(reserve).max(fetch).max(now)
            });
        match (parked, unconfirmed) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    pub(super) fn retry_history_row(&mut self, now: Millis, key: HistoryKey, row: HistoryRow) {
        if self.history_read.failed_probes.get(&key) == Some(&row) {
            self.history_read.failed_probes.remove(&key);
            self.block_history_head(now);
        } else {
            self.history_read.failed_probes.insert(key, row);
            self.history_row_changed();
        }
    }

    pub(in crate::engine) fn drop_damage_relist(&mut self) {
        if self.relist_owed == Some(RelistWhy::DamagedHistory) {
            self.relist_owed = None;
        }
    }

    pub(super) fn reprobe_cached_segment(&self, key: &HistoryKey) -> bool {
        self.state
            .history
            .damaged_backoff
            .get(key.device())
            .is_some_and(|damage| {
                damage.boundary.from.as_ref() == Some(key) && damage.kind != BlockedHead::Regression
            })
    }
}
