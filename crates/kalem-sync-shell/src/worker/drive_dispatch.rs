use super::*;

impl Worker {
    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 280 lines and complexity 33"
    )]
    pub(in crate::worker) fn handle(&mut self, msg: Msg) {
        let now = self.now();
        match msg {
            #[cfg(test)]
            Msg::SetJoinTargetForTest(rpid) => {
                self.join.as_mut().expect("a join question stands").rpid = rpid;
            }
            #[cfg(test)]
            Msg::Settled(done) => self.settled.push(done),
            Msg::CleanOpenRecovery { shared, account } => {
                if self.lock_state == LockState::Held && shared.is_open() {
                    self.clean_open_recovery(&shared, &account);
                }
            }
            Msg::Open {
                shared,
                account,
                rpid,
                key,
                saw_state,
                revive,
            } => self.add_book(
                shared,
                Added {
                    account,
                    rpid,
                    key,
                    saw_state,
                },
                revive,
            ),
            Msg::WrongBook { shared, rpid } => {
                if shared.is_open() {
                    self.wrong_book = Some(super::recovery::WrongBook { shared, rpid });
                }
            }
            Msg::Close {
                shared,
                deadline,
                done,
            } => {
                if self
                    .wrong_book
                    .as_ref()
                    .is_some_and(|wrong| Arc::ptr_eq(&wrong.shared, &shared))
                {
                    self.wrong_book = None;
                }
                if self
                    .enabling_book
                    .as_ref()
                    .is_some_and(|active| Arc::ptr_eq(active, &shared))
                {
                    self.enabling_book = None;
                }
                for job in &mut self.jobs {
                    if let Job::Enable { book, .. } = job
                        && book
                            .as_ref()
                            .is_some_and(|b| Arc::ptr_eq(&b.shared, &shared))
                    {
                        *book = None;
                    }
                }
                if self
                    .join
                    .as_ref()
                    .is_some_and(|join| Arc::ptr_eq(&join.book.shared, &shared))
                {
                    self.join = None;
                }
                let held: Vec<usize> = (0..self.vaults.len())
                    .filter(|&i| Arc::ptr_eq(&self.vaults[i].shared, &shared))
                    .collect();
                if held.is_empty() {
                    let _ = done.send(());
                }
                let ack = Ack::after(held.len(), done);
                for i in held.into_iter().rev() {
                    self.begin_close(i, now, deadline, Some(ack.clone()));
                }
            }
            Msg::Shutdown { deadline, done } => {
                self.cancel_active_browse_all(
                    kalem_core::sync_model::SyncOnlineBrowseFail::Superseded,
                );
                self.revoke_active_bindings(None);
                self.shutting.get_or_insert_with(Vec::new).push(done);
                for i in (0..self.vaults.len()).rev() {
                    self.begin_close(i, now, deadline, None);
                }
                if self.vaults.is_empty() {
                    self.ack_shutdown();
                }
            }
            #[cfg(any(test, windows, target_os = "linux", target_os = "android"))]
            Msg::NetworkDown => {
                self.os_reported_down = true;
                if !self.published.offline {
                    self.emit_due = Some(Instant::now());
                    self.publish();
                }
            }
            #[cfg(any(test, windows, target_os = "linux", target_os = "android"))]
            Msg::NetworkRestored => {
                let retry = if let Some(ctx) = &self.ctx {
                    ctx.gov.lock().network_restored(now)
                } else {
                    crate::log_timing(format_args!(
                        "early retry refused reason=no active sync context"
                    ));
                    false
                };
                if retry {
                    self.wake_network_waiters(false);
                }
                self.recovery_hint(now, "os");
            }
            #[cfg(any(test, target_os = "android"))]
            Msg::AppBackground => self.app_background(now),
            #[cfg(any(test, target_os = "android"))]
            Msg::AppForeground => self.app_foreground(now),
            Msg::Hint(SyncHint::Online) => self.recovery_hint(now, "webview"),
            Msg::Hint(hint) => {
                if let Some(vault) = self.open_book_mut()
                    && let Some(driver) = vault.driver.as_mut()
                {
                    let shared = Arc::clone(&vault.shared);
                    if let Some(hint) = snapshot::hint(&hint, |node| shared.sync_node_path(node)) {
                        driver.engine_mut().event(now, Event::Hint(hint));
                        vault.wake = Wake::Now;
                    }
                }
            }
            Msg::Focus => {
                if matches!(self.lock_state, LockState::Busy { .. }) {
                    self.take_lock();
                }
                self.focus_pending = true;
                if !self.keychain_ok {
                    self.keychain_ok = self.doors.keychain_ok();
                }
                for vault in &mut self.vaults {
                    if vault.driver.is_none() && vault.closing.is_none() {
                        vault.want_open = true;
                    }
                }
            }
            Msg::Retry => {
                self.retry_pending = self.vaults.iter().any(|vault| vault.driver.is_some());
                for vault in &mut self.vaults {
                    if let Some(driver) = vault.driver.as_mut() {
                        driver.engine_mut().event(now, Event::Hint(Hint::Retry));
                        vault.wake = Wake::Now;
                    }
                }
            }
            Msg::Answer(answer) => {
                if let Some(result) = self.answer(&answer) {
                    self.answer_done = Some(SyncAnswerDone {
                        question: answer.question,
                        submission: answer.submission,
                        result,
                    });
                }
            }
            Msg::Enable {
                fresh_binding,
                key,
                book,
                request,
                allow_upload,
            } => {
                crate::log_timing(format_args!("enable received"));
                self.enable = SyncEnable::Working;
                self.enable_request = None;
                self.jobs.push_back(Job::Enable {
                    request,
                    allow_upload,
                    fresh_binding,
                    key,
                    book,
                    account: self.current_account(),
                    context: self.context_change,
                    vault_gone: false,
                    progress: Default::default(),
                });
            }
            Msg::Disable {
                key,
                shared,
                request,
            } => {
                self.enable = SyncEnable::Working;
                self.enable_request = None;
                self.jobs.push_back(Job::Disable {
                    key,
                    shared,
                    request,
                });
            }
            Msg::FetchBook { book, folder } => {
                self.fetch = SyncFetch::Fetching {
                    root: folder.clone(),
                };
                self.jobs.push_back(Job::Fetch {
                    book,
                    folder,
                    reservation: None,
                });
            }
            Msg::FetchBookReserved {
                book,
                folder,
                reservation,
            } => {
                self.fetch = SyncFetch::Fetching {
                    root: folder.clone(),
                };
                self.jobs.push_back(Job::Fetch {
                    book,
                    folder,
                    reservation,
                });
            }
            Msg::CheckRootDeletable {
                key,
                project_id,
                done,
            } => {
                let res = self.check_root_deletable(&key, &project_id);
                let _ = done.send(res);
            }
            Msg::HistoryConsent {
                shared,
                binding_nonce,
                on,
                done,
            } => {
                self.queue_history_consent(shared, &binding_nonce, on, done);
            }
            Msg::RestartHistory {
                shared,
                binding_nonce,
                done,
            } => {
                self.queue_restart_history(shared, &binding_nonce, done);
            }
            Msg::HistoryBrowse(req) => self.enqueue_history_browse(req),
            Msg::SignedIn {
                account,
                device_id,
                session,
            } => {
                if !self.govs.is_current(&account, session) {
                    return;
                }
                self.context_change = self.context_change.wrapping_add(1);
                self.rebuild_account(&account);
                self.store_hosted_id(&account, &device_id);
                self.account_state = Some(SyncAccountState {
                    view: None,
                    kit_pending: self.doors.kit_pending(&account),
                    keys_store: SyncKeysStore::Keychain,
                    kit_saved_day: self.doors.kit_saved_day(&account),
                });
                self.clear_net();
                self.keychain_ok = true;
                self.delete_on = None;
                self.delete_on_seq = 0;
                self.account_usage_stamp = None;
                self.note_account_view(&account, session, now);
            }
            Msg::SignedOut { account } => {
                self.context_change = self.context_change.wrapping_add(1);
                self.drop_account(&account);
                self.account_state = None;
                self.delete_on = None;
                self.delete_on_seq = 0;
                self.account_usage_stamp = None;
                self.clear_net();
            }
            Msg::Account { account, session } => {
                self.note_account_view(&account, session, now);
            }
            Msg::VaultUsage {
                account,
                rows,
                observed,
            } => {
                self.note_vault_usage(&account, &rows, observed);
            }
            Msg::VaultGone { account, rpid } => {
                for job in &mut self.jobs {
                    match job {
                        Job::Enable {
                            key,
                            account: Some(owner),
                            vault_gone,
                            ..
                        } if owner == &account
                            && matches!(
                                store::binding_of(self.fs.as_ref(), &self.paths, owner, key),
                                Ok(Some(binding)) if binding.rpid == rpid
                            ) =>
                        {
                            *vault_gone = true;
                        }
                        Job::RecoveryJoin(join)
                            if join.account == account
                                && (join.rpid == rpid || join.excluded == rpid) =>
                        {
                            join.vault_gone = true;
                        }
                        _ => {}
                    }
                }
                self.vault_gone(&account, &rpid);
            }
            Msg::AccountGone { account } => {
                self.context_change = self.context_change.wrapping_add(1);
                self.account_gone(&account);
            }
            Msg::KitPending {
                account,
                pending,
                kit_day,
            } => {
                if self.current_account().as_deref() == Some(account.as_str())
                    && let Some(state) = self.account_state.as_mut()
                {
                    state.kit_pending = pending;
                    state.kit_saved_day = kit_day;
                }
            }
            #[cfg(test)]
            Msg::DeleteOn {
                account,
                session,
                delete_on,
                seq,
            } => {
                let winning = self
                    .govs
                    .with_view(&account, session, |stamp, _, _, _| stamp.sequence() == seq);
                if self.current_account().as_deref() == Some(account.as_str())
                    && winning == Some(true)
                    && seq != self.delete_on_seq
                {
                    self.delete_on = delete_on;
                    self.delete_on_seq = seq;
                }
            }
            Msg::KeychainFailed => {
                self.keychain_ok = false;
            }
            Msg::Refresh => {}
            Msg::Resumed => self.resumed(),
            Msg::HistoryWake => {
                self.history_woken.store(false, Ordering::SeqCst);
                self.wake_history();
            }
            Msg::Wake => {
                self.woken.store(false, Ordering::SeqCst);
                for vault in &mut self.vaults {
                    if vault.driver.is_some() {
                        vault.wake = Wake::Now;
                    }
                }
            }
        }
    }

    pub(in crate::worker) fn next_question(&mut self) -> u32 {
        self.question = self
            .question
            .checked_add(1)
            .expect("question counter exhausted");
        self.question
    }

    fn answer(&mut self, sent: &AnswerSubmission) -> Option<SyncAnswerResult> {
        use SyncAnswerResult::{Accepted, RefusedOther, RefusedStale};
        let Some(shared) = sent.shared.as_ref().filter(|shared| shared.is_open()) else {
            return Some(RefusedStale);
        };
        if sent.worker_session != self.session {
            return Some(RefusedStale);
        }
        let account = self.current_account();
        if let Some(join) = self
            .join
            .as_ref()
            .filter(|join| join.question == sent.question)
        {
            if !Arc::ptr_eq(&join.book.shared, shared)
                || account.as_ref() != Some(&join.account)
                || !matches!(&sent.id, SyncAskId::JoinExisting { handle, .. } if *handle == join.handle)
            {
                return Some(RefusedStale);
            }
            match snapshot::answer(&sent.id, sent.choice) {
                Ok(Answer::Join) => {
                    return self
                        .join_existing(sent.question, sent.submission)
                        .then_some(Accepted);
                }
                Ok(Answer::LeaveOff) => {
                    self.join = None;
                }
                _ => return Some(RefusedOther),
            }
            return Some(Accepted);
        }
        let Some(vault) = self.open_book_mut() else {
            return Some(RefusedStale);
        };
        if !Arc::ptr_eq(&vault.shared, shared) || account.as_ref() != Some(&vault.account) {
            return Some(RefusedStale);
        }
        let (Some(driver), Some((question, ask))) = (vault.driver.as_mut(), vault.ask.as_ref())
        else {
            return Some(RefusedStale);
        };
        if *question != sent.question || !driver.engine().ask_is_current(ask) {
            return Some(RefusedStale);
        }
        let Ok(Answer::Engine(aid, choice)) = snapshot::answer(&sent.id, sent.choice) else {
            return Some(RefusedOther);
        };
        if !ask_matches(ask, &aid) {
            return Some(RefusedStale);
        }
        if choice == Choice::UseSynced
            && first_sync_cover_of(&vault.shared, &driver.engine().first_sync_paths())
                != SyncHistoryCover::Verified
        {
            return Some(RefusedOther);
        }
        use kalem_sync_engine::plan::FirstSyncAnswer;
        let first = match choice {
            Choice::KeepBoth => Some(FirstSyncAnswer::KeepBoth),
            Choice::UseSynced => Some(FirstSyncAnswer::UseSynced),
            Choice::UseThis => Some(FirstSyncAnswer::UseThis),
            _ => None,
        };
        if let Some(first) = first {
            if !driver.accept_first_sync(first) {
                return Some(RefusedOther);
            }
        } else if !driver.engine_mut().answer(aid, choice) {
            return Some(RefusedStale);
        }
        vault.ask = None;
        vault.wake = Wake::Now;
        Some(Accepted)
    }

    pub(super) fn check_root_deletable(
        &self,
        key: &str,
        project_id: &str,
    ) -> Result<(), kalem_core::IpcError> {
        if !self.accepts_jobs() {
            return Err(kalem_core::Error::Unavailable("Sync is not ready yet").into());
        }
        let vault_busy = self.vaults.iter().any(|v| {
            v.key.as_deref() == Some(key) || store::root_key(&v.shared.sync_root()) == key
        });
        let enabling_busy = self
            .enabling_book
            .as_ref()
            .is_some_and(|shared| store::root_key(&shared.sync_root()) == key);
        let join_busy = self.join.as_ref().is_some_and(|j| j.key == key);
        let reopen_busy = self.reopen_pending.contains(key);
        let fetch_busy = matches!(
            &self.fetch,
            SyncFetch::Fetching { root } if store::root_key(Path::new(root)) == key
        );
        let job_busy = self.jobs.iter().any(|job| match job {
            Job::Enable { key: k, .. } => k == key,
            Job::RecoveryJoin(j) => j.key == key,
            Job::Disable { key: k, .. } => k == key,
            Job::History(job) => store::root_key(&job.shared.sync_root()) == key,
            Job::RestartHistory(job) => store::root_key(&job.shared.sync_root()) == key,
            Job::Fetch { folder, .. } => store::root_key(Path::new(folder)) == key,
        });
        if vault_busy || enabling_busy || join_busy || reopen_busy || fetch_busy || job_busy {
            return Err(kalem_core::Error::Busy(PathBuf::from(key)).into());
        }
        store::check_root_unbound_static(
            self.fs.as_ref(),
            &self.paths,
            key,
            project_id,
            self.current_account().as_deref(),
        )
    }
}
