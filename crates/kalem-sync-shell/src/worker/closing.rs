use super::*;

impl Worker {
    pub(super) fn open_waiting(&mut self) {
        let waiting: Vec<Arc<Shared>> = self
            .vaults
            .iter()
            .filter(|v| v.want_open && v.driver.is_none() && v.closing.is_none())
            .filter(|v| {
                !self
                    .vaults
                    .iter()
                    .any(|o| Arc::ptr_eq(&o.shared, &v.shared) && o.closing.is_some())
            })
            .map(|v| Arc::clone(&v.shared))
            .collect();
        for shared in waiting {
            if let Some(vault) = self.vault_of_mut(&shared)
                && vault.want_open
                && vault.driver.is_none()
                && vault.closing.is_none()
            {
                vault.want_open = false;
                self.open_vault(&shared);
            }
        }
    }

    pub(super) fn begin_close(
        &mut self,
        i: usize,
        now: Millis,
        deadline: Instant,
        done: Option<Ack>,
    ) {
        let shared = Arc::clone(&self.vaults[i].shared);
        self.cancel_active_browse_for(
            &shared,
            kalem_core::sync_model::SyncOnlineBrowseFail::StaleBinding,
        );
        self.revoke_active_bindings(Some(&shared));
        let vault = &mut self.vaults[i];
        if let Some(closing) = vault.closing.as_mut() {
            closing.deadline = closing.deadline.min(deadline);
            closing.acks.extend(done);
            closing.merged = true;
            return;
        }
        if let Some(replay) = &mut vault.history_replay {
            replay.wake(now);
        }
        vault.closing = Some(Closing {
            deadline,
            acks: done.into_iter().collect(),
            merged: false,
        });
        match vault.driver.as_mut() {
            Some(driver) => {
                driver.engine_mut().set_history_interval(None);
                driver.engine_mut().event(now, Event::Hint(Hint::Close));
                vault.wake = Wake::Now;
            }
            None => self.close_vault(i),
        }
    }

    pub(super) fn close_vault(&mut self, i: usize) {
        let mut vault = self.vaults.remove(i);
        self.cancel_active_browse_for(
            &vault.shared,
            kalem_core::sync_model::SyncOnlineBrowseFail::StaleBinding,
        );
        self.revoke_active_bindings(Some(&vault.shared));
        let acks = vault.closing.take().map(|c| c.acks).unwrap_or_default();
        drop(vault);
        for ack in acks {
            ack.fire();
        }
        if self.vaults.is_empty() {
            self.ack_shutdown();
        }
    }

    pub(super) fn ack_shutdown(&mut self) {
        if let Some(acks) = self.shutting.as_mut() {
            for ack in acks.drain(..) {
                let _ = ack.send(());
            }
        }
    }

    pub(super) fn drop_closed_books(&mut self) {
        while let Some(i) = self
            .vaults
            .iter()
            .position(|v| v.closing.is_none() && !v.shared.is_open())
        {
            log("sync: a book closed without its drain; its driver drops");
            self.close_vault(i);
        }
    }

    pub(super) fn due_vault(&self, now: Millis) -> Option<usize> {
        let mut due = self.vaults.iter().enumerate().filter_map(|(index, vault)| {
            let driver = vault.driver.as_ref()?;
            let ready = vault.closing.is_some()
                || match vault.wake {
                    Wake::Now => true,
                    Wake::At(at) => at <= now,
                    Wake::Idle => false,
                };
            ready.then_some((index, vault.closing.is_some(), driver))
        });
        let (first, closing, driver) = due.next()?;
        if closing || driver.live_work_due(now) {
            return Some(first);
        }
        Some(
            due.find(|(_, closing, driver)| *closing || driver.live_work_due(now))
                .map_or(first, |(index, _, _)| index),
        )
    }
}
