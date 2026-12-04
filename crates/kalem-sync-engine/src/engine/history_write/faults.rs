use super::*;
use crate::engine::blob_proof::Descriptor;
use crate::remote::BudgetWait;

pub(super) enum HistoryRequest<'a> {
    Append { key: &'a Key },
    Create { key: &'a Key, sent: Descriptor },
    DependencyRead { key: &'a Key },
    ExactRead { key: &'a Key },
}

impl HistoryRequest<'_> {
    fn key(&self) -> &Key {
        match self {
            Self::Append { key }
            | Self::Create { key, .. }
            | Self::DependencyRead { key }
            | Self::ExactRead { key } => key,
        }
    }

    fn writes(&self) -> bool {
        matches!(self, Self::Append { .. } | Self::Create { .. })
    }

    fn lane(&self) -> Lane {
        if self.writes() {
            Lane::Writes
        } else {
            Lane::Reads
        }
    }
}

pub(super) fn history_stopped(gov: &Governor) -> bool {
    gov.stopped().is_some() || gov.quota_holds()
}

pub(super) fn history_op_key(op: &RemoteOp) -> Option<Key> {
    match op {
        RemoteOp::Get { key } | RemoteOp::HistoryBlobCreate { key, .. } => Some(key.clone()),
        RemoteOp::HistoryAppend { key, .. } => Key::parse_remote(&key.wire_key()),
        _ => None,
    }
}

pub(super) enum NextHistoryRequest<'a> {
    Outstanding(&'a RemoteOp),
    ExactRead(&'a HistoryKey),
    DependencyRead(&'a Key),
    Create(&'a Key, &'a Sealed),
    Append(&'a HistoryIntent),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FaultAction {
    Recheck,
    Resend,
    WaitUntil(BudgetScope, BudgetWait),
    WaitStop,
    WaitRound,
    ResendOnce,
    Hold,
}

fn transient_refusal(status: u16) -> bool {
    status == 429 || (500..=599).contains(&status)
}

pub(super) fn history_fault_action(request: &HistoryRequest<'_>, fault: &Fault) -> FaultAction {
    let writes = request.writes();
    let unanswered = if writes {
        FaultAction::Recheck
    } else {
        FaultAction::Resend
    };
    match (request, fault) {
        (_, Fault::Budget { scope, .. }) if Governor::budget_paces(*scope, request.lane()) => {
            FaultAction::Resend
        }
        (_, Fault::Budget { scope, wait }) => FaultAction::WaitUntil(*scope, *wait),
        (HistoryRequest::Create { .. }, Fault::Busy { .. } | Fault::Refused(429)) => {
            FaultAction::Resend
        }
        (
            _,
            Fault::Lost
            | Fault::Busy { .. }
            | Fault::Cancelled
            | Fault::Edge
            | Fault::UnusableResponse,
        ) => unanswered,
        (_, Fault::Refused(status)) if transient_refusal(*status) => unanswered,
        (_, Fault::Stop(_) | Fault::Quota(_)) if Governor::records_stop(fault) => {
            FaultAction::WaitStop
        }
        (_, Fault::Stop(_) | Fault::Quota(_)) => unanswered,
        (HistoryRequest::DependencyRead { .. }, Fault::Refused(200)) => FaultAction::WaitRound,
        (HistoryRequest::ExactRead { .. }, Fault::Refused(200)) => FaultAction::Resend,
        (_, Fault::HashMismatch) if writes => FaultAction::ResendOnce,
        _ => FaultAction::Hold,
    }
}

impl Engine {
    pub(super) fn retire_hash_resend(&mut self, key: &Key) {
        self.history_write.hash_resent.remove(key);
    }

    pub(super) fn next_history_request(&self, now: Millis) -> Option<NextHistoryRequest<'_>> {
        if let Some(Outstanding::HistoryWrite(op)) = self.outstanding.as_ref() {
            return Some(NextHistoryRequest::Outstanding(op));
        }
        if let Some(key) = self.history_exact_key() {
            return Some(NextHistoryRequest::ExactRead(key));
        }
        if let Some(key) = &self.history_write.verify {
            return Some(NextHistoryRequest::DependencyRead(key));
        }
        if let Some(dep) = self.history_dependency(now) {
            return self
                .history_write
                .blob
                .as_ref()
                .filter(|(key, _)| key == dep.key)
                .map(|(key, body)| NextHistoryRequest::Create(key, body));
        }
        self.history_intent().map(NextHistoryRequest::Append)
    }

    pub(super) fn history_operation_lane(&self) -> Lane {
        if self.history_exact_key().is_some() || self.history_write.verify.is_some() {
            Lane::Reads
        } else {
            Lane::Writes
        }
    }

    pub(in crate::engine) fn hold_history_key(
        &mut self,
        now: Millis,
        key: Key,
        scope: BudgetScope,
        wait: BudgetWait,
    ) {
        let ms = match (scope, wait) {
            (BudgetScope::File, BudgetWait::For(ms)) => ms,
            (_, BudgetWait::For(ms)) => {
                ms.clamp(crate::gov::BACKOFF_MIN_MS, crate::gov::BACKOFF_MAX_MS)
            }
            (_, BudgetWait::Unusable) => self.budget.file_fallback_ms(key.clone()),
        };
        let hold = crate::gov::hold_end(now, ms);
        if self
            .history_write
            .budget_waits
            .get(&key)
            .is_none_or(|end| hold > *end)
        {
            self.history_write.budget_waits.insert(key, hold);
        }
    }

    pub(in crate::engine) fn history_budget_hold(&self, now: Millis, key: &Key) -> Option<Millis> {
        crate::gov::standing(self.history_write.budget_waits.get(key).copied(), now)
    }

    pub(in crate::engine) fn history_budget_wait_ends(
        &self,
        now: Millis,
    ) -> impl Iterator<Item = Millis> + '_ {
        self.history_write
            .budget_waits
            .values()
            .filter_map(move |hold| crate::gov::standing(Some(*hold), now))
    }

    pub(in crate::engine) fn prune_history_budget_waits(&mut self, now: Millis) {
        self.history_write
            .budget_waits
            .retain(|_, hold| *hold > now);
    }

    pub(in crate::engine) fn history_budget_key(op: &RemoteOp) -> Option<Key> {
        history_op_key(op)
    }

    pub(super) fn apply_history_fault(
        &mut self,
        now: Millis,
        request: HistoryRequest<'_>,
        fault: &Fault,
    ) {
        match (history_fault_action(&request, fault), request) {
            (FaultAction::Recheck, HistoryRequest::Create { key, sent }) => {
                self.note_lost_blob_send(key.id(), sent);
                self.history_write.absent_blob = None;
                self.history_write.verify = Some(key.clone());
                self.fetch_forced = true;
            }
            (FaultAction::Recheck, _) => self.recheck_history_append(),
            (FaultAction::WaitRound, HistoryRequest::DependencyRead { key }) => {
                self.wait_for_settled_round(key.clone());
            }
            (FaultAction::WaitUntil(scope, wait), request) => {
                self.hold_history_key(now, request.key().clone(), scope, wait);
            }
            (FaultAction::ResendOnce, request) => {
                if !self.history_write.hash_resent.insert(request.key().clone()) {
                    self.history_write.hold = Some(HistoryPublishHold::Conflict);
                }
            }
            (FaultAction::Resend | FaultAction::WaitStop | FaultAction::WaitRound, _) => {}
            (FaultAction::Hold, _) => self.history_write.hold = Some(HistoryPublishHold::Conflict),
        }
    }
}
