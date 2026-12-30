use super::*;
use crate::snapshot::FromEngine as _;

impl Worker {
    pub(super) fn note_vault_usage(
        &mut self,
        account: &str,
        rows: &[VaultRow],
        observed: snapshot::Reading,
    ) {
        if self.current_account().as_deref() != Some(account) {
            return;
        }
        let usage = self.vault_usage.entry(account.to_owned()).or_default();
        for row in rows {
            if usage
                .get(&row.id)
                .is_none_or(|(held, _)| *held <= observed.now)
            {
                usage.insert(
                    row.id.clone(),
                    (
                        observed.now,
                        SyncHostedVaultUsage {
                            bytes: row.bytes,
                            objects: row.objects,
                            observed_at: observed.wall.unix_ms(),
                        },
                    ),
                );
            }
        }
    }

    fn scope_book_status(&self, book: &mut SyncVaultStatus, vault: &Vault, offline: bool) {
        book.book_instance = Some(vault.book_instance.clone());
        book.binding_nonce = Some(vault.binding_nonce.clone());
        book.flush_refused = vault.shared.flush_refused().then_some(true);
        if self.current_account().as_deref() == Some(vault.account.as_str()) {
            book.hosted_usage = self
                .vault_usage
                .get(&vault.account)
                .and_then(|usage| usage.get(&vault.rpid))
                .map(|(_, usage)| *usage);
        }
        use kalem_core::sync_model::SyncHistoryInventoryFreshness::{Cached, Complete, None};
        if offline && matches!(book.history_inventory.freshness, Complete | None) {
            book.history_inventory.freshness = Cached;
        }
        if let Some(replay) = &vault.history_replay {
            replay.report_into(&mut book.history_publication);
            if replay.restart_pending() {
                book.history_restart = Option::None;
            }
        }
    }

    pub(in crate::worker) fn publish(&mut self) {
        let next = self.build();
        let driven: Vec<DrivenVault> = self
            .vaults
            .iter()
            .map(|vault| DrivenVault {
                shared: Arc::downgrade(&vault.shared),
                nonce: vault.binding_nonce.clone(),
                account: vault.account.clone(),
                rpid: vault.rpid.clone(),
            })
            .collect();
        let mut published = lock(&self.driven);
        if *published != driven {
            *published = driven;
        }
        drop(published);
        self.sync_active_bindings();
        if next != self.published {
            let book_reply = next.enable_done != self.published.enable_done;
            *lock(&self.out) = next.clone();
            self.published = next;
            if book_reply {
                crate::log_timing(format_args!("book job reply published"));
            }
            if self.emit_due.is_none() {
                self.emit_due = Some(Instant::now() + self.tuning.emit_after);
            }
        }
        if self.shutting.is_some() {
            self.emit_due = None;
            return;
        }
        if let Some(at) = self.emit_due
            && Instant::now() >= at
        {
            self.emit_due = None;
            (self.emit)(&self.published);
        }
    }

    pub(in crate::worker) fn build(&self) -> SyncSnapshot {
        let mut snap = SyncSnapshot::not_started();
        snap.worker_session = self.session;
        snap.answer_done = self.answer_done;
        snap.retry_throttled = self.retry_throttled;
        snap.run = match self.lock_state {
            LockState::Untried => SyncRun::Off {
                reason: SyncOffReason::NotStarted,
            },
            LockState::Held => SyncRun::Running,
            LockState::Busy { .. } => SyncRun::Off {
                reason: SyncOffReason::OtherWindow,
            },
            LockState::Unsupported => SyncRun::Off {
                reason: SyncOffReason::NoLockSupport,
            },
        };
        snap.enable = self.enable.clone();
        snap.enable_done = self.enable_done;
        snap.enable_request.clone_from(&self.enable_request);
        snap.fetch = self.fetch.clone();
        snap.fetch_done = self.fetch_done;
        snap.keychain_ok = self.keychain_ok;
        snap.bound = self.vaults.iter().any(|v| v.closing.is_none());
        if self.lock_state != LockState::Held {
            return snap;
        }
        let now = self.now();
        let reading = snapshot::Reading {
            now,
            wall: self.wall_now(),
        };
        let ctx = self.ctx.as_ref();
        let stop_gov = ctx.map(|ctx| ctx.gov.clone()).or_else(|| {
            self.current_account()
                .as_deref()
                .and_then(|current| self.govs.get(current))
        });
        snap.stop = stop_gov
            .as_ref()
            .and_then(|gov| gov.lock().stopped().map(SyncStop::from_engine));
        snap.limits_now = stop_gov.as_ref().and_then(|gov| {
            let gov = gov.lock();
            let paused = gov.day_spent(now);
            let quota = gov.quota_holds();
            let near_cap = gov.near_cap();
            (paused || quota || near_cap).then(|| SyncLimitsNow {
                day_paused_until: paused.then(|| gov.request_midnight_wall(now).unix_ms()),
                quota,
                near_cap,
            })
        });
        let retrying = self.ctx.is_some() || self.vaults.iter().any(|v| v.driver.is_some());
        snap.offline = retrying && (self.os_reported_down || self.outage_confirmed(now));
        snap.notices_rev = ctx.and_then(|ctx| ctx.notices_rev.clone());
        snap.live_off = ctx.and_then(|ctx| ctx.live_off.then_some(true));
        snap.account = self.account_state.clone();
        snap.ask = self.join.as_ref().map(|join| SyncAsk::JoinExisting {
            id: SyncAskId::JoinExisting {
                handle: join.handle.clone(),
                question: Some(join.question),
                worker_session: Some(self.session),
            },
            question: join.question,
            title: join.title.clone(),
            project_id: join.book.project_id.clone(),
        });
        if self.wrong_book.as_ref().is_some_and(|wrong| {
            wrong.shared.is_open()
                && !self.vaults.iter().any(|v| {
                    Arc::ptr_eq(&v.shared, &wrong.shared)
                        && v.closing.is_none()
                        && v.driver.is_some()
                })
        }) {
            let mut book = waiting_status(SyncKeys::Ok, None, None);
            book.pause = Some(SyncPause::DifferentBook);
            snap.book = Some(book);
            snap.deleted_on = deleted_on(&snap.stop, self.delete_on, reading.wall);
            return snap;
        }
        let not_saved = ctx.is_some_and(|ctx| ctx.not_saved);
        let not_saved_error = ctx.and_then(|ctx| ctx.not_saved_error);
        let Some(vault) = self.open_book_index().map(|i| &self.vaults[i]) else {
            snap.deleted_on = deleted_on(&snap.stop, self.delete_on, reading.wall);
            return snap;
        };
        match vault.driver.as_ref() {
            Some(driver) => {
                let facts = Facts {
                    shared: &vault.shared,
                    driver,
                };
                let parts = snapshot::status_parts(&driver.status(), vault.keys, &facts, reading);
                let mut book = parts.vault;
                book.observed_save = driver.observed_save();
                book.state_not_saved |= not_saved;
                if book.state_error.is_none() {
                    book.state_error = not_saved_error.map(snapshot::state_error_of);
                }
                if let Some(ctx) = ctx
                    && (vault.network_wait || self.net_fail_since.is_some())
                    && let Wake::At(at) = vault.wake
                    && at > now
                {
                    use kalem_sync_engine::model::Lane as VaultLane;
                    let gov = ctx.gov.lock();
                    if [VaultLane::Reads, VaultLane::Writes]
                        .into_iter()
                        .any(|lane| !gov.admits(now, lane) && gov.wait_until(now, lane) == Some(at))
                    {
                        snap.backoff_until = Some(reading.display(at));
                    }
                }
                snap.book = Some(book);
                snap.stop = parts.stop;
                snap.notice_code = parts.notice_code;
                if let Some((question, ask)) = vault.ask.as_ref() {
                    snap.ask = Some(snapshot::ask(ask, *question, &facts));
                }
            }
            None => {
                let wait = match self.current_account().as_deref() {
                    None => Some(SyncKeysWait::SignedOut),
                    Some(current) if current != vault.account => Some(SyncKeysWait::OtherAccount),
                    Some(_) if vault.keys_remote => None,
                    Some(_) => Some(SyncKeysWait::Store),
                };
                let error = not_saved_error
                    .map(snapshot::state_error_of)
                    .or(vault.device_error);
                snap.book = Some(waiting_status(vault.keys, error, wait));
            }
        }
        if let Some(book) = &mut snap.book {
            self.scope_book_status(book, vault, snap.offline);
        }
        snap.deleted_on = deleted_on(&snap.stop, self.delete_on, reading.wall);
        snap
    }
}

pub(super) fn deleted_on(
    stop: &Option<SyncStop>,
    cached: Option<u64>,
    wall: WallMillis,
) -> Option<u64> {
    match (stop, cached) {
        (Some(SyncStop::Unauthorized), Some(day)) if wall.unix_ms() >= day => Some(day),
        _ => None,
    }
}
