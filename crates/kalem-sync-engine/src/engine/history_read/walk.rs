use super::*;

pub(in crate::engine) struct Walk {
    pub(super) head: HistoryKey,
    pub(super) lowest: HistoryKey,
    pub(super) next: Option<HistoryKey>,
    pub(super) chain: Vec<HistoryKey>,
    pub(in crate::engine) base: Option<Materialized>,
}

impl Walk {
    pub(in crate::engine) fn new(head: HistoryKey) -> Self {
        Self {
            head: head.clone(),
            lowest: head.clone(),
            next: Some(head),
            chain: Vec::new(),
            base: None,
        }
    }

    pub(in crate::engine) fn key(&self) -> Option<&HistoryKey> {
        self.next.as_ref().or_else(|| self.chain.last())
    }

    pub(in crate::engine) fn take_manifest(
        &mut self,
        manifest: Manifest,
        rows: &BTreeMap<HistoryKey, HistoryRow>,
    ) -> bool {
        if let Some(key) = self.next.take() {
            if !manifest.meta().full {
                if let Some(parent) = manifest
                    .meta()
                    .parent
                    .and_then(|counter| HistoryKey::new(key.device().clone(), counter))
                {
                    self.lowest = parent.min(key.clone());
                }
                let Some((previous, _)) = rows.range(..&key).next_back() else {
                    return false;
                };
                if previous.device() != key.device()
                    || manifest.meta().parent != Some(previous.counter())
                {
                    return false;
                }
                self.lowest.clone_from(previous);
                self.next = Some(previous.clone());
                self.chain.push(key);
                return true;
            }
        } else {
            self.chain.pop();
        }
        self.base = manifest.materialize(self.base.as_ref()).ok();
        self.base.is_some()
    }

    pub(super) fn holds(&self, key: &HistoryKey) -> bool {
        self.next.as_ref() == Some(key) || self.chain.contains(key)
    }
}

impl Engine {
    pub(super) fn begin_history_head(&mut self, now: Millis) -> bool {
        let state = &self.state.history;
        for (device, (key, row)) in latest_history_rows(&state.rows) {
            let probe =
                self.damage_awaits_probe(device) || self.history_read.damage_probe_due(device, now);
            if self.history_read.needs_update.contains_key(device)
                || self.writer_acknowledged(device)
                || (!probe
                    && (self.history_read.blocked.contains_key(device)
                        || (current_history_head(state, key, row)
                            && !(device == &self.state.device && self.open_own_tip()))))
                || state.heads.get(device).is_some_and(|head| {
                    head.evidence.scope != self.keys.rpid || key < &head.evidence.key
                })
            {
                continue;
            }
            self.history_read.parked = false;
            self.history_read.active = Some(Walk::new(key.clone()));
            return true;
        }
        false
    }

    pub(super) fn finish_history_head(&mut self, now: Millis) -> bool {
        let walk = self
            .history_read
            .active
            .take()
            .expect("active History walk");
        let materialized = walk.base.expect("a completed chain has a full");
        let state = &mut self.state.history;
        if let Some(old) = state.heads.get(walk.head.device())
            && old.evidence.key == walk.head
            && !old.evidence.matches(&materialized)
        {
            self.record_history_damage(
                now,
                walk.head.device(),
                Some(walk.lowest),
                BlockedHead::Contradiction,
            );
            return false;
        }
        let row = &state.rows[&walk.head];
        let version = row.version.clone();
        let archive_bids = crate::hist::archive_blob_ids(materialized.archive());
        let archive_complete = archive_bids.is_subset(&state.archive_rows);
        state.heads.insert(
            walk.head.device().clone(),
            HeadRecord {
                evidence: materialized.head_evidence(),
                version: version.clone(),
                row_hash: row.hash,
                archive_complete,
                archive_bids,
                marker: materialized.archive_marker().copied(),
            },
        );
        let mut counter = 0;
        let mut raised = false;
        #[cfg(test)]
        let skip_witness_join = self.mutant_skip_head_floor_join;
        #[cfg(not(test))]
        let skip_witness_join = false;
        if !skip_witness_join {
            for (&key, stamp) in materialized.witnesses() {
                raised |= state.observe(key, stamp);
                counter = counter.max(stamp.counter);
            }
        }
        self.mark_vouch_stale();
        self.clear_history_damage(walk.head.device());
        self.remember_own_history_tip(version, materialized);
        if raised {
            self.prune_older_consent();
            self.owe_live_save();
        }
        self.lift_history_clock(counter);
        self.bump_history_inventory(false);
        self.dirty();
        if !self.begin_history_head(now) {
            self.history_read.parked = true;
            self.accept_history_cursor();
        }
        self.recompute_hidden_rows();
        true
    }

    fn lift_history_clock(&mut self, counter: u64) {
        self.floor = self.floor.max(counter);
        self.state.lamport = self.state.lamport.max(counter);
        self.state.lease = self.state.lease.max(counter);
    }
}
