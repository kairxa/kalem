use super::recovery::{RecoveryClaimProgress, RecoveryProgress};
use super::*;
use hosted::KProjectScan;

#[derive(Default)]
pub(super) struct EnableProgress {
    pub(super) scope: Option<DiscoveryScope>,
    pub(super) ready_at: Option<Millis>,
    pub(super) scan: KProjectScan,
    pub(super) missed: bool,
    pub(super) claimed_vault: Option<String>,
    pub(super) claim_relist_attempts: u8,
    pub(super) claim_retried_after_gone: bool,
    pub(super) mint: MintBook,
    pub(super) mode: Option<EnrollmentMode>,
    pub(super) recovery: RecoveryProgress,
}

#[derive(PartialEq, Eq)]
pub(super) enum EnrollmentMode {
    Unbound,
    Recovery(String),
}

impl EnableProgress {
    pub(super) fn select(
        &mut self,
        govs: &Govs,
        gov: &SharedGovernor,
        account: &str,
        mode: EnrollmentMode,
    ) -> Result<DiscoveryScope, IpcError> {
        let scope = govs
            .discovery_scope_for(account, gov)
            .ok_or_else(super::recovery::open_changed)?;
        if self.scope.is_some_and(|held| held != scope)
            || self.mode.as_ref().is_some_and(|held| *held != mode)
        {
            return Err(super::recovery::open_changed());
        }
        self.scope = Some(scope);
        self.mode = Some(mode);
        Ok(scope)
    }
}

pub(super) struct RecoveryJoinJob {
    pub(super) question: u32,
    pub(super) submission: u32,
    pub(super) key: String,
    pub(super) account: String,
    pub(super) rpid: String,
    pub(super) excluded: String,
    pub(super) book: OpenBook,
    pub(super) context: u64,
    pub(super) vault_gone: bool,
    pub(super) progress: RecoveryClaimProgress,
}

pub(super) enum Job {
    Enable {
        request: Option<String>,
        allow_upload: bool,
        fresh_binding: bool,
        key: String,
        account: Option<String>,
        context: u64,
        vault_gone: bool,
        book: Option<OpenBook>,
        progress: Box<EnableProgress>,
    },
    RecoveryJoin(Box<RecoveryJoinJob>),
    Disable {
        request: Option<String>,
        key: String,
        shared: Option<Arc<Shared>>,
    },
    History(super::history_consent::ConsentJob),
    RestartHistory(super::history_replay::RestartHistoryJob),
    Fetch {
        book: Option<(String, String)>,
        folder: String,
        reservation: Option<kalem_core::lifecycle::RootReservation>,
    },
}

impl Worker {
    fn scope_context_matches(
        &self,
        account: &str,
        context: u64,
        scope: Option<DiscoveryScope>,
    ) -> bool {
        self.context_change == context
            && self.current_account().as_deref() == Some(account)
            && scope.is_none_or(|scope| self.govs.discovery_scope(account) == Some(scope))
    }

    fn job_ready(&self, index: usize, now: Millis) -> bool {
        let earlier_book_job_for = |key: &str| {
            self.jobs.iter().take(index).any(|prior| match prior {
                Job::Enable { key: earlier, .. } => earlier == key,
                Job::RecoveryJoin(join) => join.key == key,
                _ => false,
            })
        };
        match &self.jobs[index] {
            Job::Disable { key, .. } => !earlier_book_job_for(key),
            Job::Enable {
                key,
                book: Some(book),
                account: Some(account),
                context,
                vault_gone: false,
                progress,
                ..
            } => {
                if !book.shared.is_open()
                    || !self.scope_context_matches(account, *context, progress.scope)
                {
                    return true;
                }
                if earlier_book_job_for(key) {
                    return false;
                }
                progress.ready_at.is_none_or(|at| at <= now)
                    && !self
                        .vaults
                        .iter()
                        .any(|v| Arc::ptr_eq(&v.shared, &book.shared) && v.account != *account)
            }
            Job::RecoveryJoin(join) if !join.vault_gone => {
                if !join.book.shared.is_open()
                    || !self.scope_context_matches(&join.account, join.context, join.progress.scope)
                {
                    return true;
                }
                if earlier_book_job_for(&join.key) {
                    return false;
                }
                join.progress.ready_at.is_none_or(|at| at <= now)
            }
            _ => true,
        }
    }

    pub(super) fn has_ready_job(&self) -> bool {
        let now = self.now();
        (0..self.jobs.len()).any(|index| self.job_ready(index, now))
    }

    pub(super) fn enable_wait(&self, now: Millis) -> Option<Duration> {
        self.jobs
            .iter()
            .enumerate()
            .filter_map(|(index, job)| {
                let at = match job {
                    Job::Enable { progress, .. } => progress.ready_at?,
                    Job::RecoveryJoin(join) => join.progress.ready_at?,
                    _ => return None,
                };
                if at <= now && !self.job_ready(index, now) {
                    return None;
                }
                Some(Duration::from_millis(
                    at.as_u64().saturating_sub(now.as_u64()),
                ))
            })
            .min()
    }

    pub(super) fn next_job(&mut self) -> Option<Job> {
        let current = self.current_account();
        let mut closes = Vec::new();
        for job in self.jobs.iter().filter(|_| current.is_some()) {
            if let Job::Enable {
                book: Some(book),
                account,
                context,
                vault_gone: false,
                ..
            } = job
                && *context == self.context_change
                && account == &current
            {
                for (i, v) in self.vaults.iter().enumerate() {
                    if Arc::ptr_eq(&v.shared, &book.shared)
                        && Some(&v.account) != current.as_ref()
                        && v.closing.is_none()
                    {
                        closes.push(i);
                    }
                }
            }
        }
        closes.sort_unstable();
        closes.dedup();
        let now = self.now();
        let deadline = Instant::now() + self.tuning.close;
        for i in closes.into_iter().rev() {
            log(
                "sync: the book turns on under another account; its old driver runs its last round",
            );
            self.release_hold(i);
            self.begin_close(i, now, deadline, None);
        }
        let at = (0..self.jobs.len()).find(|&index| self.job_ready(index, now))?;
        self.jobs.remove(at)
    }

    pub(super) fn run_job(&mut self, job: Job) {
        match job {
            Job::Enable {
                request,
                allow_upload,
                fresh_binding,
                key,
                book,
                account,
                context,
                vault_gone,
                mut progress,
            } => {
                let started = Instant::now();
                crate::log_timing(format_args!("enable job started"));
                progress.ready_at = None;
                let outcome = if context != self.context_change
                    || account != self.current_account()
                    || book.is_none()
                    || progress.scope.is_some_and(|scope| {
                        account
                            .as_deref()
                            .and_then(|owner| self.govs.discovery_scope(owner))
                            != Some(scope)
                    }) {
                    Err(super::recovery::open_changed().into())
                } else if vault_gone {
                    Err(super::recovery::claim_gone().into())
                } else {
                    self.enabling_book = book.as_ref().map(|book| Arc::clone(&book.shared));
                    let outcome = self.enable_book(
                        &key,
                        book.clone(),
                        allow_upload,
                        fresh_binding,
                        &mut progress,
                    );
                    self.enabling_book = None;
                    outcome
                };
                self.enable = match outcome {
                    Ok(done) => done,
                    Err(JobFail::Elsewhere) => SyncEnable::Elsewhere,
                    Err(JobFail::Paced(at)) => {
                        progress.ready_at = Some(at);
                        self.jobs.push_front(Job::Enable {
                            request,
                            allow_upload,
                            fresh_binding,
                            key,
                            account,
                            context,
                            vault_gone,
                            book,
                            progress,
                        });
                        self.phase.store(PHASE_IDLE, Ordering::SeqCst);
                        return;
                    }
                    Err(JobFail::Error(error)) => {
                        if !vault_gone
                            && book.as_ref().is_some_and(|b| b.shared.is_open())
                            && let (Some(account), Some(scope)) = (&account, progress.scope)
                            && self.scope_context_matches(account, context, Some(scope))
                        {
                            self.govs.clear_project_metadata(account, scope, true);
                        }
                        log(&format!(
                            "sync: turning Sync on did not land ({:?})",
                            error.kind
                        ));
                        SyncEnable::Failed { error }
                    }
                };
                self.enable_done += 1;
                self.enable_request = request;
                crate::log_timing(format_args!(
                    "enable job finished in {}ms",
                    started.elapsed().as_millis()
                ));
            }
            Job::RecoveryJoin(join) => {
                self.run_recovery_join(join);
            }
            Job::Disable {
                key,
                shared,
                request,
            } => {
                self.enable = match self.disable_book(&key, shared.as_ref()) {
                    Ok(()) => SyncEnable::Idle,
                    Err(error) => SyncEnable::Failed { error },
                };
                self.enable_done += 1;
                self.enable_request = request;
            }
            Job::History(job) => {
                let result = self.apply_history_consent(&job);
                self.publish_now();
                let _ = job.done.send(result);
            }
            Job::RestartHistory(job) => {
                let result = self.apply_restart_history(&job);
                self.publish_now();
                let _ = job.done.send(result);
            }
            Job::Fetch {
                book,
                folder,
                reservation: _reservation,
            } => {
                self.fetch = match self.fetch_book(book, &folder) {
                    Ok(()) => SyncFetch::Ready { root: folder },
                    Err(JobFail::Elsewhere) => SyncFetch::Elsewhere { root: folder },
                    Err(JobFail::Paced(_)) => SyncFetch::Failed {
                        root: folder,
                        error: JobFail::pace_failure(),
                    },
                    Err(JobFail::Error(error)) => {
                        log(&format!(
                            "sync: getting a book from Sync did not land ({:?})",
                            error.kind
                        ));
                        SyncFetch::Failed {
                            root: folder,
                            error,
                        }
                    }
                };
                self.fetch_done += 1;
            }
        }
        self.phase.store(PHASE_IDLE, Ordering::SeqCst);
    }

    fn run_recovery_join(&mut self, mut join: Box<RecoveryJoinJob>) {
        join.progress.ready_at = None;
        let outcome = if !join.book.shared.is_open()
            || !self.scope_context_matches(&join.account, join.context, join.progress.scope)
        {
            Err(super::recovery::open_changed().into())
        } else if join.vault_gone {
            Err(super::recovery::claim_gone().into())
        } else {
            self.enabling_book = Some(Arc::clone(&join.book.shared));
            let outcome = self.claim_recovery(&mut join);
            self.enabling_book = None;
            outcome
        };
        self.enable = match outcome {
            Ok(()) => SyncEnable::Reopen,
            Err(JobFail::Elsewhere) => SyncEnable::Elsewhere,
            Err(JobFail::Paced(at)) => {
                join.progress.ready_at = Some(at);
                self.jobs.push_front(Job::RecoveryJoin(join));
                return;
            }
            Err(JobFail::Error(error)) => {
                if !join.vault_gone
                    && join.book.shared.is_open()
                    && let Some(scope) = join.progress.scope
                    && self.scope_context_matches(&join.account, join.context, Some(scope))
                {
                    self.govs.clear_project_metadata(&join.account, scope, true);
                }
                SyncEnable::Failed { error }
            }
        };
        self.answer_done = Some(SyncAnswerDone {
            question: join.question,
            submission: join.submission,
            result: SyncAnswerResult::Accepted,
        });
        self.publish_now();
    }
}
