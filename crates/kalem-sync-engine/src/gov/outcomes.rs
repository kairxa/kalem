use super::*;

impl Governor {
    pub fn report(&mut self, now: Millis, outcome: Outcome, rng: &mut dyn FnMut() -> u64) {
        let at = now.as_u64();
        let before = self.trace.map(|_| self.backoffs());
        match outcome {
            Outcome::Success { lane } => {
                self.reset_budget_fallbacks(lane);
                let state = self.state_mut(lane);
                state.finish_early_retry(at);
                state.reset();
                self.edge_until[Self::edge_index(Some(lane))] = None;
                self.edge_failures = 0;
            }
            Outcome::JsonError { lane, retry_after } => {
                let state = self.state_mut(lane);
                state.finish_early_retry(at);
                Self::backoff(state, at, retry_after, rng);
            }
            Outcome::Edge => {
                self.reads.finish_early_retry(at);
                self.writes.finish_early_retry(at);
                self.reads.credit = false;
                self.writes.credit = false;
                if self.policy == Policy::Hosted {
                    let until = Self::edge_wait(&mut self.edge_failures, at, rng);
                    self.edge_until[0] = Some(until);
                    self.edge_until[1] = Some(until);
                } else {
                    self.backoff_lanes(at, rng);
                }
            }
            Outcome::Network { lane } => {
                let source = self.state_mut(lane);
                let previous_level = source.failures.max(u32::from(source.until.is_some()));
                source.failures = previous_level.saturating_add(1);
                let level = source.failures;
                for state in [&mut self.reads, &mut self.writes] {
                    state.finish_early_retry(at);
                    Self::pause_network(state, at, level, rng);
                }
            }
            Outcome::UnusableResponse => {
                self.reads.finish_early_retry(at);
                self.writes.finish_early_retry(at);
                self.backoff_lanes(at, rng);
            }
            Outcome::Neutral { lane } => {
                let state = self.state_mut(lane);
                state.finish_early_retry(at);
                state.credit = false;
            }
        }
        if let Some(before) = before {
            self.trace_backoffs(at, before);
        }
    }

    fn backoff_lanes(&mut self, now: u64, rng: &mut dyn FnMut() -> u64) {
        Self::backoff(&mut self.reads, now, None, rng);
        Self::backoff(&mut self.writes, now, None, rng);
    }

    fn pause_network(state: &mut ClassState, now: u64, level: u32, rng: &mut dyn FnMut() -> u64) {
        state.credit = false;
        let deadline = Self::backoff_deadline(now, BACKOFF_MIN_MS, level, rng);
        state.until = state.until.max(state.server_until).max(Some(deadline));
    }

    fn backoff(
        state: &mut ClassState,
        now: u64,
        retry_after: Option<u64>,
        rng: &mut dyn FnMut() -> u64,
    ) {
        state.credit = false;
        state.failures = state.failures.saturating_add(1);
        let base = retry_after
            .map(|secs| secs.saturating_mul(1_000))
            .unwrap_or(0)
            .max(BACKOFF_MIN_MS);
        let deadline = Self::backoff_deadline(now, base, state.failures, rng);
        state.server_until = state.server_until.max(Some(deadline));
        state.until = state.server_until;
    }

    fn backoff_deadline(now: u64, base: u64, failures: u32, rng: &mut dyn FnMut() -> u64) -> u64 {
        let shifts = failures.saturating_sub(1).min(31);
        let nominal = base.saturating_mul(1 << shifts).min(BACKOFF_MAX_MS);
        let jittered = nominal.saturating_mul(80 + rng() % 41) / 100;
        now.saturating_add(jittered)
    }

    pub(super) fn backoffs(&self) -> [(u32, Option<u64>, Option<u64>); 3] {
        let states = [&self.reads, &self.writes, &self.account];
        std::array::from_fn(|i| (states[i].failures, states[i].until, self.edge_until[i]))
    }

    pub(super) fn trace_backoffs(&self, now: u64, before: [(u32, Option<u64>, Option<u64>); 3]) {
        let Some(trace) = self.trace else { return };
        for ((lane, old), (level, ordinary, edge)) in ["reads", "writes", "account"]
            .into_iter()
            .zip(before)
            .zip(self.backoffs())
        {
            let wait = |ordinary: Option<u64>, edge: Option<u64>| {
                ordinary.max(edge).map_or(0, |end| end.saturating_sub(now))
            };
            let ms = wait(ordinary, edge);
            let old_ms = wait(old.1, old.2);
            if old_ms != ms || (ms != 0 && old != (level, ordinary, edge)) {
                trace(format_args!(
                    "backoff lane={lane} level={level} wait={ms}ms"
                ));
            }
        }
    }

    fn edge_wait(failures: &mut u32, now: u64, rng: &mut dyn FnMut() -> u64) -> u64 {
        *failures = failures.saturating_add(1);
        let shifts = failures.saturating_sub(1).min(31);
        let nominal = EDGE_MIN_MS.saturating_mul(1 << shifts).min(EDGE_MAX_MS);
        let jittered = nominal.saturating_mul(80 + rng() % 41) / 100;
        now.saturating_add(jittered)
    }

    pub fn report_account(
        &mut self,
        now: Millis,
        outcome: AccountOutcome,
        rng: &mut dyn FnMut() -> u64,
    ) {
        let stamp = self.receipts.stamp(|| now);
        self.report_account_stamped(stamp, outcome, rng);
    }

    pub fn report_account_stamped(
        &mut self,
        stamp: AccountStamp,
        outcome: AccountOutcome,
        rng: &mut dyn FnMut() -> u64,
    ) {
        let now = stamp.at;
        let at = now.as_u64();
        if self.policy == Policy::Hosted {
            self.spend(at, None);
        }
        let before = self.trace.map(|_| self.backoffs());
        match outcome {
            AccountOutcome::Success => {
                self.account = ClassState::default();
                self.edge_until[Self::edge_index(None)] = None;
                self.edge_failures = 0;
            }
            AccountOutcome::JsonError { retry_after } => {
                Self::backoff(&mut self.account, at, retry_after, rng);
            }
            AccountOutcome::DownloadBudget { wait, retry_after } => {
                self.note_download_exhausted(stamp, wait);
                Self::backoff(&mut self.account, at, retry_after, rng);
            }
            AccountOutcome::Quota(kind) => {
                self.note_quota_stamped(stamp, kind);
                self.account.credit = false;
            }
            AccountOutcome::Edge => {
                self.reads.cancel_early_retry();
                self.writes.cancel_early_retry();
                self.reads.credit = false;
                self.writes.credit = false;
                self.account.credit = false;
                if self.policy == Policy::Hosted {
                    let until = Self::edge_wait(&mut self.edge_failures, at, rng);
                    self.edge_until = [Some(until), Some(until), Some(until)];
                } else {
                    self.backoff_lanes(at, rng);
                    Self::backoff(&mut self.account, at, None, rng);
                }
            }
            AccountOutcome::Network | AccountOutcome::UnusableResponse => {
                self.reads.cancel_early_retry();
                self.writes.cancel_early_retry();
                if outcome == AccountOutcome::Network {
                    Self::pause_network(&mut self.reads, at, 1, rng);
                    Self::pause_network(&mut self.writes, at, 1, rng);
                    self.account.failures = self.account.failures.saturating_add(1);
                    let level = self.account.failures;
                    Self::pause_network(&mut self.account, at, level, rng);
                } else {
                    self.backoff_lanes(at, rng);
                    Self::backoff(&mut self.account, at, None, rng);
                }
            }
            AccountOutcome::Neutral => {
                self.account.credit = false;
            }
            AccountOutcome::Stop(kind) => {
                self.note_stop_stamped(stamp, kind);
                self.account.credit = false;
            }
        }
        if let Some(before) = before {
            self.trace_backoffs(at, before);
        }
    }

    pub(super) fn spend(&mut self, now: u64, lane: Option<Lane>) {
        self.pace_milli = self.pace_refilled(now);
        self.pace_at = Some(self.pace_at.map_or(now, |at| at.max(now)));
        self.pace_milli[0] = self.pace_milli[0].saturating_sub(1_000);
        if lane == Some(Lane::Writes) {
            self.pace_milli[1] = self.pace_milli[1].saturating_sub(1_000);
        }
        self.roll_request_day(Millis::from_u64(now));
        self.day_used = self.day_used.saturating_add(1);
    }

    pub fn report_remote(
        &mut self,
        now: Millis,
        op: &RemoteOp,
        result: &Result<Reply, Fault>,
        rng: &mut dyn FnMut() -> u64,
    ) {
        self.report_remote_charged(
            now,
            op,
            result,
            crate::remote::RemoteResult::body_charge(result),
            rng,
        );
    }

    pub fn report_judged(
        &mut self,
        now: Millis,
        op: &RemoteOp,
        judged: &crate::engine::receipt::Judged,
        rng: &mut dyn FnMut() -> u64,
    ) {
        if let Some(stamp) = judged.account_stamp() {
            self.report_remote_stamped(now, stamp, op, judged.result(), rng);
        } else {
            self.report_remote_charged(now, op, judged.result(), judged.charged(), rng);
        }
    }

    pub fn report_remote_result(
        &mut self,
        now: Millis,
        op: &RemoteOp,
        result: &crate::remote::RemoteResult,
        rng: &mut dyn FnMut() -> u64,
    ) {
        if let Some(stamp) = result.account_stamp {
            self.report_remote_stamped(now, stamp, op, &result.result, rng);
        } else {
            self.report_remote_charged(now, op, &result.result, result.charged, rng);
        }
    }

    pub fn report_remote_charged(
        &mut self,
        now: Millis,
        op: &RemoteOp,
        result: &Result<Reply, Fault>,
        charged: u64,
        rng: &mut dyn FnMut() -> u64,
    ) {
        if charged != 0 && self.policy == Policy::Hosted {
            self.receipts.charge(|| now, None, charged);
        }
        let stamp = self.receipts.stamp(|| now);
        self.report_remote_stamped(now, stamp, op, result, rng);
    }

    pub(super) fn report_remote_stamped(
        &mut self,
        now: Millis,
        stamp: AccountStamp,
        op: &RemoteOp,
        result: &Result<Reply, Fault>,
        rng: &mut dyn FnMut() -> u64,
    ) {
        if matches!(result, Err(Fault::MissingWriteEpoch)) {
            return;
        }
        let lane = op.lane();
        self.state_mut(lane).finish_early_retry(now.as_u64());
        if self.policy == Policy::Hosted {
            self.spend(now.as_u64(), Some(lane));
        }
        match result {
            Err(Fault::MissingWriteEpoch) => {}
            Ok(Reply::Precondition { .. }) => self.report(now, Outcome::Neutral { lane }, rng),
            Ok(_) => self.report(now, Outcome::Success { lane }, rng),
            Err(Fault::Lost) => self.report(now, Outcome::Network { lane }, rng),
            Err(Fault::Cancelled) => self.report(now, Outcome::Neutral { lane }, rng),
            Err(Fault::UnusableResponse) => self.report(now, Outcome::UnusableResponse, rng),
            Err(Fault::Busy { retry_after }) => self.report(
                now,
                Outcome::JsonError {
                    lane,
                    retry_after: *retry_after,
                },
                rng,
            ),
            Err(Fault::Refused(_)) => self.report(
                now,
                Outcome::JsonError {
                    lane,
                    retry_after: None,
                },
                rng,
            ),
            Err(Fault::NotFound)
                if matches!(op, RemoteOp::List { .. } | RemoteOp::Changes { .. }) =>
            {
                self.report(
                    now,
                    Outcome::JsonError {
                        lane,
                        retry_after: None,
                    },
                    rng,
                );
            }
            Err(Fault::CursorExpired) if matches!(op, RemoteOp::List { .. }) => {
                self.report(
                    now,
                    Outcome::JsonError {
                        lane,
                        retry_after: None,
                    },
                    rng,
                );
            }
            Err(Fault::NotFound | Fault::CursorExpired | Fault::NoResend { .. }) => {
                self.report(now, Outcome::Neutral { lane }, rng);
            }
            Err(Fault::Budget { scope, wait }) => {
                if *scope == BudgetScope::Download {
                    self.note_download_exhausted(stamp, *wait);
                }
                self.note_budget_pause(now, lane, *scope, *wait, rng);
            }
            Err(Fault::Edge) => self.report(now, Outcome::Edge, rng),
            Err(Fault::Stop(kind)) => {
                self.note_stop_stamped(stamp, *kind);
                self.state_mut(lane).credit = false;
            }
            Err(Fault::HashMismatch) => self.report(
                now,
                Outcome::JsonError {
                    lane,
                    retry_after: None,
                },
                rng,
            ),
            Err(Fault::Quota(kind)) => {
                self.note_quota_stamped(stamp, *kind);
                self.state_mut(lane).credit = false;
            }
            Err(Fault::ThinningBusy(_)) if !op.is_fenced_write() => {
                self.report(
                    now,
                    Outcome::JsonError {
                        lane,
                        retry_after: None,
                    },
                    rng,
                );
            }
            Err(
                Fault::UploadExpired
                | Fault::BrowseTooLarge
                | Fault::StaleEpoch
                | Fault::StaleTip
                | Fault::StaleParent
                | Fault::ThinningBusy(_)
                | Fault::HistoryReserve { .. },
            ) => {
                self.report(now, Outcome::Neutral { lane }, rng);
            }
        }
    }
}

impl Governor {
    fn note_budget_pause(
        &mut self,
        now: Millis,
        lane: Lane,
        scope: BudgetScope,
        wait: BudgetWait,
        rng: &mut dyn FnMut() -> u64,
    ) {
        let at = now.as_u64();
        let wait = match wait {
            BudgetWait::For(ms) => Some(ms),
            BudgetWait::Unusable => self.budget_fallback(scope, rng),
        };
        if let Some(ms) = wait {
            self.hold_budget(now, scope, ms);
        }
        self.state_mut(lane).credit = false;
        if let Some(trace) = self.trace
            && let Some(ms) = wait
        {
            trace(format_args!(
                "backoff budget={} at={at} wait={ms}ms",
                scope.as_str()
            ));
        }
    }

    fn budget_fallback(&mut self, scope: BudgetScope, rng: &mut dyn FnMut() -> u64) -> Option<u64> {
        let i = Self::budget_index(scope)?;
        let count = &mut self.budget_fallbacks[i];
        *count = count.saturating_add(1);
        Some(Self::backoff_deadline(0, BACKOFF_MIN_MS, *count, rng))
    }

    fn reset_budget_fallbacks(&mut self, lane: Lane) {
        match lane {
            Lane::Reads => self.budget_fallbacks[0] = 0,
            Lane::Writes => {
                self.budget_fallbacks[1] = 0;
                self.budget_fallbacks[2] = 0;
            }
        }
    }
}
