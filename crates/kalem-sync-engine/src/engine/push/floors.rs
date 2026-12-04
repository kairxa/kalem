use super::*;

impl Engine {
    pub(in crate::engine) fn has_valid_older_consent(&self, key: &Key) -> bool {
        self.older_consent.get(key).is_some_and(|given| {
            self.state
                .history
                .floor_for(key)
                .is_some_and(|floor| floor <= given)
        })
    }

    pub(in crate::engine) fn is_older_dismissed(&self, key: &Key) -> bool {
        self.dismissed_older.get(key).is_some_and(|given| {
            self.state
                .history
                .floor_for(key)
                .is_some_and(|floor| floor <= given)
        })
    }

    pub(in crate::engine) fn void_older_consent(&mut self, key: &Key) {
        self.older_consent.remove(key);
        self.dismissed_older.remove(key);
        self.rollback_reread_confirmed.remove(key);
        if matches!(&self.asked, Some(Ask::OlderCopy { key: asked, .. }) if asked == key) {
            self.asked = None;
        }
        if matches!(&self.pending_ask, Some(Ask::OlderCopy { key: asked, .. }) if asked == key) {
            self.pending_ask = None;
        }
    }

    pub(in crate::engine) fn prune_older_consent(&mut self) {
        let state = &self.state;
        let mut voided = Vec::new();
        self.older_consent.retain(|key, given| {
            let valid = state
                .history
                .floor_for(key)
                .is_some_and(|floor| floor <= given);
            if !valid {
                voided.push(key.clone());
            }
            valid
        });
        self.dismissed_older.retain(|key, given| {
            let valid = state
                .history
                .floor_for(key)
                .is_some_and(|floor| floor <= given);
            if !valid {
                voided.push(key.clone());
            }
            valid
        });
        for key in voided {
            if matches!(&self.asked, Some(Ask::OlderCopy { key: asked, .. }) if asked == &key) {
                self.asked = None;
            }
            if matches!(&self.pending_ask, Some(Ask::OlderCopy { key: asked, .. }) if asked == &key)
            {
                self.pending_ask = None;
            }
        }
    }

    pub(in crate::engine) fn push_needs_older_consent(&self, push: &Push) -> bool {
        self.has_history_heads()
            && plan::verify::floor_unmet(&push.key, &self.state, &self.remote_view)
            && !plan::verify::copy_known(&push.key, &self.state)
            && !self.has_valid_older_consent(&push.key)
    }

    pub(in crate::engine) fn push_invalidated_by_floor(&self, push: &Push) -> bool {
        if self.push_needs_older_consent(push) {
            return true;
        }
        let entry_covers_floor = self
            .state
            .entries
            .get(&push.key)
            .is_some_and(|entry| !self.state.history.below_floor(&push.key, &entry.stamp));
        if self.remote_view.objects.get(&push.key).is_some_and(|obj| {
            plan::verify::below_floor(&push.key, &self.state, obj)
                && self
                    .state
                    .entries
                    .get(&push.key)
                    .is_none_or(|entry| entry.version == *obj.version() || !entry_covers_floor)
        }) {
            return true;
        }
        push.base.as_ref().is_some_and(|base| {
            self.state.history.below_floor(&push.key, base)
                && !entry_covers_floor
                && self
                    .state
                    .entries
                    .get(&push.key)
                    .is_none_or(|entry| &entry.stamp != base)
        })
    }

    pub(in crate::engine) fn resend_invalidated_by_floor(&self, resend: &ResendState) -> bool {
        self.state
            .history
            .below_floor(&resend.push.key, &resend.stamp)
            || self.push_invalidated_by_floor(&resend.push)
    }

    pub(in crate::engine) fn sending_invalidated_by_floor(&self, sending: &Sending) -> bool {
        if sending
            .upload
            .as_ref()
            .is_some_and(|upload| upload.aborting.is_some())
        {
            return false;
        }
        sending
            .stamp
            .as_ref()
            .is_some_and(|stamp| self.state.history.below_floor(&sending.push.key, stamp))
            || self.push_invalidated_by_floor(&sending.push)
    }

    pub(in crate::engine) fn drop_invalidated_writes_and_rescan(&mut self, now: Millis) -> Step {
        #[cfg(any(test, feature = "sim"))]
        {
            self.recheck_write_drops += 1;
        }
        self.salvage_unconfirmed();
        if let Some(resend) = self.resend.take() {
            self.push_suppressed_epoch.remove(&resend.push.path);
            self.push_suppressed_epoch.remove(&resend.local_path);
        }
        if let Some(sending) = self.sending.take() {
            if let Some(id) = sending.upload.as_ref().and_then(|upload| upload.id.clone()) {
                self.capture_abandoned_upload(Some(id));
            }
            self.push_suppressed_epoch.remove(&sending.push.path);
            self.push_suppressed_epoch.remove(&sending.local_path);
        }
        for staged in self.cycle_staged.drain(..) {
            self.push_suppressed_epoch.remove(&staged.push.path);
            self.push_suppressed_epoch.remove(&staged.local_path);
        }
        let mut owed: Vec<(Key, Version)> = Vec::new();
        for push in self.queue.drain(..) {
            self.push_suppressed_epoch.remove(&push.path);
            if let Some(obj) = self.remote_view.objects.get(&push.key)
                && plan::verify::below_floor(&push.key, &self.state, obj)
            {
                owed.push((push.key, obj.version().clone()));
            }
        }
        for (key, version) in owed {
            self.record_owed_pending(&key, &version);
        }
        self.rescan_for_replan(now)
    }
}
