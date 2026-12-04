use super::*;

impl Engine {
    pub(super) fn dirty(&mut self) {
        self.state_dirty = true;
        self.dirty_gen = self.dirty_gen.wrapping_add(1);
    }

    pub(super) fn owe_live_save(&mut self) {
        self.live_save_owed = true;
        self.live_save_gen = self.live_save_gen.wrapping_add(1);
    }

    pub(super) fn owe_park_persist(&mut self) {
        self.park_owed = true;
    }

    pub(super) fn emit_persist(&mut self, slot: PersistSlot) -> Step {
        let strays = self.strays_now();
        if self.state.strays != strays {
            self.state.strays = strays;
            self.dirty();
        }
        self.state.eol_forms = self.based_eol_forms();
        self.outstanding = Some(Outstanding::Persist(slot));
        self.persist_lease = self.state.lease.max(self.floor);
        self.persist_generations = (self.dirty_gen, self.live_save_gen);
        Step::Persist {
            state: self.state.to_json().into_bytes(),
            floor: self.floor,
        }
    }

    pub(super) fn strays_now(&self) -> BTreeMap<String, u64> {
        let Some(view) = self.local_view.as_ref() else {
            return self.state.strays.clone();
        };
        let holder_map = plan::scope::holders(view, &self.state, &self.keys);
        let entry_paths: BTreeSet<&str> = self
            .state
            .entries
            .values()
            .map(|e| e.path.as_str())
            .collect();
        let mut out = BTreeMap::new();
        for (path, entry) in &view.files {
            if entry_paths.contains(path.as_str()) {
                continue;
            }
            if plan::scope::is_non_holder(path, &entry.ident, &holder_map) {
                continue;
            }
            let unknown = entry.blake3.is_none()
                || matches!(entry.ident, crate::model::IdentOf::NoId)
                || matches!(
                    entry.ident,
                    crate::model::IdentOf::Unparseable { ident: None }
                );
            if unknown {
                out.insert(path.clone(), entry.size);
            }
        }
        out
    }

    pub(super) fn complete_persist(
        &mut self,
        now: Millis,
        slot: PersistSlot,
        result: Result<(), PersistFailed>,
    ) {
        match result {
            Ok(()) => {
                self.lease_persisted = self.lease_persisted.max(self.persist_lease);
                let (dirty_gen, live_save_gen) = self.persist_generations;
                if self.dirty_gen == dirty_gen {
                    self.state_dirty = false;
                }
                if self.live_save_gen == live_save_gen {
                    self.live_save_owed = false;
                }
                self.persist_blocked = false;
                self.persist_error = None;
                self.persist_delay = 0;
                self.persist_until = None;
                match slot {
                    PersistSlot::Pre
                    | PersistSlot::Post
                    | PersistSlot::Park
                    | PersistSlot::Retry => {}
                    PersistSlot::Lease => {}
                    PersistSlot::End => {
                        self.end_round(now);
                    }
                }
            }
            Err(failed) => {
                self.persist_blocked = true;
                self.persist_error = Some(failed.0);
                self.persist_delay = if self.persist_delay == 0 {
                    PERSIST_FIRST_MS
                } else {
                    (self.persist_delay.saturating_mul(2)).min(PERSIST_MAX_MS)
                };
                self.persist_until = Some(now.as_u64().saturating_add(self.persist_delay));
            }
        }
    }
}
