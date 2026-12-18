use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Recheck {
    Account,
    Meta,
}

pub(super) fn recheck_kind(stop: Option<StopKind>) -> Option<Recheck> {
    match stop {
        Some(StopKind::ReadOnly) | Some(StopKind::Held) => Some(Recheck::Account),
        Some(StopKind::ClientTooOld) => Some(Recheck::Meta),
        _ => None,
    }
}

enum RecheckOut {
    View,
    Checkout(bool),
    Flow(FlowError),
}

impl Worker {
    pub(in crate::worker) fn live_due(&self) -> bool {
        let Some(ctx) = self.ctx.as_ref() else {
            return false;
        };
        #[cfg(any(test, target_os = "android"))]
        if ctx.live.as_ref().is_none_or(Live::is_paused) {
            return false;
        }
        ctx.live.is_some()
            && (self.focus_pending
                || ctx
                    .last_live
                    .is_none_or(|at| at.elapsed() >= self.tuning.live_tick))
    }

    pub(in crate::worker) fn is_backgrounded(&self) -> bool {
        #[cfg(any(test, target_os = "android"))]
        {
            self.app_background
        }
        #[cfg(not(any(test, target_os = "android")))]
        {
            false
        }
    }

    #[cfg(any(test, target_os = "android"))]
    pub(in crate::worker) fn app_background(&mut self, now: Millis) {
        self.app_background = true;
        for vault in &mut self.vaults {
            if vault.closing.is_none()
                && let Some(driver) = vault.driver.as_mut()
            {
                driver.engine_mut().event(now, Event::Hint(Hint::Hidden));
                vault.wake = Wake::Now;
            }
        }
        let actions = self
            .ctx
            .as_mut()
            .and_then(|ctx| ctx.live.as_mut())
            .map(|live| live.note_background(now))
            .unwrap_or_default();
        self.fan_out(now, actions);
    }

    #[cfg(any(test, target_os = "android"))]
    pub(in crate::worker) fn app_foreground(&mut self, now: Millis) {
        let was_background = std::mem::replace(&mut self.app_background, false);
        if matches!(self.lock_state, LockState::Busy { .. }) {
            self.take_lock();
        }
        if !self.keychain_ok {
            self.keychain_ok = self.doors.keychain_ok();
        }
        for vault in &mut self.vaults {
            if vault.closing.is_none() {
                if let Some(driver) = vault.driver.as_mut() {
                    if was_background {
                        driver.engine_mut().event(now, Event::RemoteMoved);
                        vault.wake = Wake::Now;
                    }
                } else {
                    vault.want_open = true;
                }
            }
        }
        let actions = self
            .ctx
            .as_mut()
            .and_then(|ctx| ctx.live.as_mut())
            .map(|live| live.note_foreground(now))
            .unwrap_or_default();
        self.fan_out(now, actions);
    }

    pub(in crate::worker) fn step_live(&mut self) -> Option<Msg> {
        let now = self.now();
        if !self.door_ready(now) {
            return None;
        }
        let up = self
            .ctx
            .as_ref()
            .and_then(|ctx| ctx.live.as_ref())
            .is_some_and(Live::is_up);
        let phase = if up { PHASE_READ } else { PHASE_DIAL };
        self.phase.store(phase, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if let Ok(msg) = self.rx.try_recv() {
            self.phase.store(PHASE_IDLE, Ordering::SeqCst);
            return Some(msg);
        }
        self.reserve(now);
        let focus = std::mem::take(&mut self.focus_pending);
        let actions = match self.ctx.as_mut().and_then(|ctx| ctx.live.as_mut()) {
            Some(live) if focus => live.note_focus(now),
            Some(live) => live.step(now),
            None => Vec::new(),
        };
        let ticket_net = self
            .ctx
            .as_mut()
            .and_then(|ctx| ctx.live.as_mut())
            .map(|live| live.take_net())
            .unwrap_or_default();
        for outcome in ticket_net {
            let net = match &outcome {
                Ok(()) => Net::Ok,
                Err(error) => Self::net_of_flow(error),
            };
            self.note_net(now, net);
        }

        if let Some(ctx) = self.ctx.as_mut() {
            ctx.last_live = Some(Instant::now());
        }
        self.phase.store(PHASE_IDLE, Ordering::SeqCst);
        let fan_now = self.now();
        self.fan_out(fan_now, actions);
        None
    }

    pub(in crate::worker) fn fan_out(&mut self, now: Millis, actions: Vec<Action>) {
        for action in actions {
            match action {
                Action::RemoteMoved { vault } => {
                    for v in &mut self.vaults {
                        if v.rpid == vault
                            && let Some(driver) = v.driver.as_mut()
                        {
                            driver.engine_mut().event(now, Event::RemoteMoved);
                            v.wake = Wake::Now;
                        }
                    }
                }
                Action::Account(..) => {
                    if let Some(ctx) = self.ctx.as_ref() {
                        let account = ctx.account.clone();
                        self.note_account_view(&account, ctx.gov.session(), now);
                    }
                }
                Action::NoticesRev(rev) => {
                    if let Some(ctx) = self.ctx.as_mut() {
                        ctx.notices_rev = Some(rev);
                    }
                }
                Action::Down => {
                    if let Some(poll) = self.ctx.as_mut().and_then(|ctx| ctx.poll.as_mut()) {
                        let soon = Millis::from_u64(now.as_u64().saturating_add(POLL_DOWN_MS));
                        if soon < poll.next_at {
                            poll.next_at = soon;
                        }
                    }
                }
                Action::Up => self.network_recovered(now),
                Action::Stopped(_) => {}
                Action::Off => {
                    if let Some(ctx) = self.ctx.as_mut() {
                        ctx.live_off = true;
                    }
                }
            }
        }
    }

    pub(in crate::worker) fn poll_vaults_when_due(&mut self) {
        let now = self.now();
        let due = self
            .ctx
            .as_ref()
            .and_then(|ctx| ctx.poll.as_ref())
            .is_some_and(|poll| poll.next_at <= now);
        let slot_open = self
            .last_poll
            .is_none_or(|last| now.as_u64().saturating_sub(last.as_u64()) >= POLL_DOWN_MS);
        if !due || !slot_open || !self.door_ready(now) {
            return;
        }
        let account = self.ctx.as_ref().map(|ctx| ctx.account.clone());
        self.read_lane();
        let stands = self.ctx.as_ref().is_some_and(|ctx| {
            account.as_deref() == Some(ctx.account.as_str())
                && self.current_account().as_deref() == Some(ctx.account.as_str())
        });
        if !stands {
            return;
        }
        self.reserve(now);
        let Some(ctx) = self.ctx.as_mut() else {
            return;
        };
        let Some(poll) = ctx.poll.as_mut() else {
            return;
        };
        self.last_poll = Some(now);
        let up = ctx.live.as_ref().is_some_and(Live::is_up);
        let every = if up { POLL_UP_MS } else { POLL_DOWN_MS };
        poll.next_at = Millis::from_u64(now.as_u64().saturating_add(every));
        if ctx.not_saved {
            log("sync recovery: poll refused; reservation not saved");
            return;
        }
        self.phase.store(PHASE_VAULT, Ordering::SeqCst);
        let out = hosted::vaults_poll(&ctx.door, &ctx.gov, now, &ctx.token, poll.etag.as_deref());
        self.phase.store(PHASE_IDLE, Ordering::SeqCst);
        if self.net_fail_since.is_some() {
            let event = match &out {
                Err(FlowError::Refused { .. }) => "refused",
                Err(FlowError::Cancelled) => "cancelled",
                Err(_) => "admitted; failed",
                Ok(_) => "admitted; answered",
            };
            log(&format!("sync recovery: poll {event}"));
        }
        let net = match &out {
            Ok(_) => Net::Ok,
            Err(error) => Self::net_of_flow(error),
        };
        let moved = match &out {
            Ok(VaultsOut::Page(page)) => {
                poll.etag = page.etag.clone();
                moved_vaults(&mut poll.cursors, &page.vaults)
            }
            Ok(VaultsOut::NotModified) | Err(_) => Vec::new(),
        };
        if let Ok(VaultsOut::Page(page)) = out
            && let Some(account) = account
        {
            self.note_vault_usage(&account, &page.vaults, self.reading());
        }
        self.note_net(now, net);
        let actions = moved
            .into_iter()
            .map(|vault| Action::RemoteMoved { vault })
            .collect();
        self.fan_out(now, actions);
    }

    pub(in crate::worker) fn recheck_when_due(&mut self) {
        let now = self.now();
        let (account, gov) = match self.ctx.as_ref() {
            Some(ctx) => (ctx.account.clone(), ctx.gov.clone()),
            None => {
                let Some(current) = self.current_account() else {
                    return;
                };
                if self.account_state.is_none() {
                    return;
                }
                let Some(gov) = self.govs.get(&current) else {
                    return;
                };
                (current, gov)
            }
        };
        let Some(kind) = recheck_kind(gov.lock().stopped()) else {
            if let Some(ctx) = self.ctx.as_mut() {
                ctx.next_recheck = None;
            }
            return;
        };
        let every = u64::try_from(self.tuning.recheck.as_millis()).unwrap_or(u64::MAX);
        let due = self
            .last_recheck
            .is_none_or(|at| now.as_u64() >= at.as_u64().saturating_add(every));
        if !due {
            if let Some(at) = self
                .last_recheck
                .map(|at| Millis::from_u64(at.as_u64().saturating_add(every)))
                && let Some(ctx) = self.ctx.as_mut()
            {
                ctx.next_recheck = Some(at);
            }
            return;
        }
        if self.ctx.is_some() {
            self.recheck_with_ctx(&account, &gov, kind, now, every);
        } else {
            self.recheck_without_ctx(&account, &gov, kind, now);
        }
    }

    fn recheck_with_ctx(
        &mut self,
        account: &str,
        gov: &SharedGovernor,
        kind: Recheck,
        now: Millis,
        every: u64,
    ) {
        if !self.door_ready(now) {
            return;
        }
        self.read_lane();
        let stands = self.ctx.as_ref().is_some_and(|ctx| ctx.account == account);
        if !stands {
            return;
        }
        self.reserve(now);
        let Some(ctx) = self
            .ctx
            .as_ref()
            .filter(|ctx| ctx.account == account && ctx.gov.session() == gov.session())
        else {
            return;
        };
        let token = ctx.token.clone();
        self.phase.store(PHASE_VAULT, Ordering::SeqCst);
        let out = match kind {
            Recheck::Account => match hosted::account_stamped(&ctx.door, gov, now, &token) {
                Ok(_) => RecheckOut::View,
                Err(error) => RecheckOut::Flow(error),
            },
            Recheck::Meta => match hosted::meta(&ctx.door, gov, now) {
                Ok(meta) => RecheckOut::Checkout(meta.checkout),
                Err(error) => RecheckOut::Flow(error),
            },
        };
        self.phase.store(PHASE_IDLE, Ordering::SeqCst);
        self.note_recheck(account, gov.session(), out, now);
        self.last_recheck = Some(now);
        if let Some(ctx) = self.ctx.as_mut()
            && ctx.account == account
        {
            ctx.next_recheck = Some(Millis::from_u64(now.as_u64().saturating_add(every)));
        }
    }

    fn recheck_without_ctx(
        &mut self,
        account: &str,
        gov: &SharedGovernor,
        kind: Recheck,
        now: Millis,
    ) {
        if self.cancel.is_shut() {
            return;
        }
        let Some(token) = self.doors.token(account) else {
            self.last_recheck = Some(now);
            return;
        };
        let door = self.doors.http();
        self.cancel.install(&door.cancel_flag());
        if door.cancel_flag().is_cancelled() {
            return;
        }
        self.read_lane();
        if self.ctx.is_some() || self.current_account().as_deref() != Some(account) {
            return;
        }
        self.phase.store(PHASE_VAULT, Ordering::SeqCst);
        let out = match kind {
            Recheck::Account => match hosted::account_stamped(&door, gov, now, &token) {
                Ok(_) => RecheckOut::View,
                Err(error) => RecheckOut::Flow(error),
            },
            Recheck::Meta => match hosted::meta(&door, gov, now) {
                Ok(meta) => RecheckOut::Checkout(meta.checkout),
                Err(error) => RecheckOut::Flow(error),
            },
        };
        self.phase.store(PHASE_IDLE, Ordering::SeqCst);
        self.note_recheck(account, gov.session(), out, now);
        self.last_recheck = Some(now);
    }

    fn note_recheck(&mut self, account: &str, session: SessionId, out: RecheckOut, now: Millis) {
        if !self.govs.is_current(account, session) {
            return;
        }
        let net = match out {
            RecheckOut::View => {
                self.note_account_view(account, session, now);
                Net::Ok
            }
            RecheckOut::Checkout(checkout) => {
                self.govs.note_checkout_for(
                    account,
                    session,
                    crate::account::CHECKOUT_ALLOWED && checkout,
                );
                Net::Quiet
            }
            RecheckOut::Flow(error) => Self::net_of_flow(&error),
        };
        self.note_net(now, net);
    }
}
