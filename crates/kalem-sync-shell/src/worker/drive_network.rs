use super::*;

impl Worker {
    pub(in crate::worker) fn new_live(
        &mut self,
        door: &Http,
        gov: &SharedGovernor,
        token: &str,
        now: Millis,
    ) -> Option<Live> {
        let live = self.doors.live(door, gov, token, self.rng.next_u64(), now);
        #[cfg(any(test, target_os = "android"))]
        let mut live = live;
        #[cfg(any(test, target_os = "android"))]
        if self.app_background
            && let Some(channel) = live.as_mut()
        {
            let _ = channel.note_background(now);
        }
        live
    }

    pub(in crate::worker) fn door_ready(&mut self, now: Millis) -> bool {
        let Some(ctx) = self.ctx.as_ref() else {
            return false;
        };
        if !ctx.door.cancel_flag().is_cancelled() {
            return true;
        }
        if self.cancel.is_shut() {
            return false;
        }
        let door = self.doors.http();
        self.cancel.install(&door.cancel_flag());
        if door.cancel_flag().is_cancelled() {
            return false;
        }
        let (account, gov, token) = (ctx.account.clone(), ctx.gov.clone(), ctx.token.clone());
        let live = self.new_live(&door, &gov, &token, now);
        let Some(ctx) = self.ctx.as_mut() else {
            return false;
        };
        ctx.live = live;
        ctx.last_live = None;
        for vault in &mut self.vaults {
            if vault.account == account && vault.driver.is_some() {
                vault.remote = Some(self.doors.remote(&door, &gov, &vault.rpid, &token, now));
            }
        }
        ctx.door = door;
        log("sync: a cancelled door was rebuilt");
        true
    }

    pub(in crate::worker) fn reserve(&mut self, now: Millis) {
        self.sync_gov_wall(now);
        let Some(ctx) = self.ctx.as_mut() else {
            return;
        };
        if !self.retry_pending && ctx.gov.lock().reserve_until(now).is_some_and(|at| at > now) {
            return;
        }
        let error = match ctx.owner.borrow_mut().reserve(&ctx.gov, now) {
            Ok(()) => None,
            Err(StoreError::NotSaved { kind }) => Some(kind),
            Err(_) => Some(std::io::ErrorKind::Other),
        };
        if error.is_some() && !ctx.not_saved {
            log("sync: the device file's day bound was not saved; Sync holds its requests");
        }
        ctx.not_saved = error.is_some();
        ctx.not_saved_error = error;
    }

    pub(in crate::worker) fn note_net(&mut self, now: Millis, net: Net) {
        match net {
            Net::Ok => self.network_recovered(now),
            Net::Lost => {
                let restart = !self.outage_confirmed(now)
                    && self.net_fail_last.is_some_and(|last| {
                        now.as_u64().saturating_sub(last.as_u64()) > 2 * POLL_DOWN_MS
                    });
                if restart || self.net_fail_since.is_none() {
                    self.net_fail_since = Some(now);
                    self.net_fails = 1;
                } else {
                    self.net_fails = self.net_fails.saturating_add(1);
                }
                self.net_fail_last = Some(now);
            }
            Net::Quiet => {}
        }
    }

    pub(super) fn outage_confirmed(&self, now: Millis) -> bool {
        self.net_fails >= 2
            && self.net_fail_since.is_some_and(|since| {
                now.as_u64().saturating_sub(since.as_u64()) >= OFFLINE_AFTER_MS
            })
    }

    pub(in crate::worker) fn is_offline(&self, now: Millis) -> bool {
        self.os_reported_down || self.outage_confirmed(now)
    }

    pub(super) fn recovery_hint(&mut self, now: Millis, source: &'static str) {
        if self.net_fail_since.is_none() || self.recovery_hint_used {
            return;
        }
        let Some(ctx) = self.ctx.as_mut() else { return };
        let Some(poll) = ctx.poll.as_mut() else {
            return;
        };
        if !self.vaults.iter().any(|v| {
            v.account == ctx.account
                && v.closing.is_none()
                && (v.network_wait
                    || v.driver
                        .as_ref()
                        .is_some_and(|d| d.engine().local_pending()))
        }) {
            return;
        }
        let slot = self.last_poll.map_or(now.as_u64(), |last| {
            now.as_u64().max(last.as_u64().saturating_add(POLL_DOWN_MS))
        });
        if slot < poll.next_at.as_u64() {
            self.recovery_hint_used = true;
            poll.next_at = Millis::from_u64(slot);
            log(&format!(
                "sync recovery: {source} wake; poll slot in {} ms",
                slot - now.as_u64()
            ));
        }
    }

    pub(in crate::worker) fn network_recovered(&mut self, now: Millis) {
        let recovering = self.net_fail_since.is_some();
        self.clear_net();
        if !recovering {
            return;
        }
        let Some(ctx) = self.ctx.as_ref() else { return };
        let gov = ctx.gov.lock();
        let wait = |lane| {
            gov.wait_until(now, lane)
                .map_or(0, |at| at.as_u64().saturating_sub(now.as_u64()))
        };
        log(&format!(
            "sync recovery: service answered; read wait {} ms; write wait {} ms",
            wait(kalem_sync_engine::model::Lane::Reads),
            wait(kalem_sync_engine::model::Lane::Writes)
        ));
        drop(gov);
        self.wake_network_waiters(true);
    }

    pub(super) fn wake_network_waiters(&mut self, answered: bool) {
        let Some(ctx) = self.ctx.as_ref() else { return };
        for vault in &mut self.vaults {
            if vault.account != ctx.account || vault.closing.is_some() {
                continue;
            }
            if let Some(driver) = &vault.driver {
                if !answered || vault.network_wait || driver.engine().local_pending() {
                    if answered {
                        vault.network_wait = false;
                    }
                    vault.wake = Wake::Now;
                }
            } else if answered && vault.network_wait {
                vault.want_open = true;
            }
        }
    }

    pub(in crate::worker) fn clear_net(&mut self) {
        self.net_fail_since = None;
        self.net_fails = 0;
        self.net_fail_last = None;
        self.os_reported_down = false;
        self.recovery_hint_used = false;
    }

    pub(in crate::worker) fn net_of_flow(error: &FlowError) -> Net {
        match error {
            FlowError::Timeout | FlowError::Network | FlowError::Transient => Net::Lost,
            FlowError::Stopped(_)
            | FlowError::Clash
            | FlowError::QuotaVaults
            | FlowError::UpdateKalem => Net::Ok,
            FlowError::Cancelled | FlowError::Refused { .. } | FlowError::Failed { .. } => {
                Net::Quiet
            }
        }
    }
}
