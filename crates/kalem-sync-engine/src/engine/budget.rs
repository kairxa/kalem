use super::*;
use crate::gov::{hold_end, standing};
use crate::remote::BudgetWait;

#[derive(Default)]
pub(super) struct BudgetHolds {
    file_holds: BTreeMap<Key, Millis>,
    file_hold_misses: BTreeMap<Key, u32>,
    push_held: bool,
    pub(super) stale_upload_retry_at: Option<Millis>,
    pub(super) stale_upload_misses: u32,
}

impl BudgetHolds {
    pub(super) fn file_fallback_ms(&mut self, key: Key) -> u64 {
        let misses = self.file_hold_misses.entry(key).or_insert(0);
        *misses = misses.saturating_add(1);
        let shifts = misses.saturating_sub(1).min(31);
        crate::gov::BACKOFF_MIN_MS
            .saturating_mul(1 << shifts)
            .min(crate::gov::BACKOFF_MAX_MS)
    }

    pub(super) fn reset_key_misses(&mut self, key: &Key) {
        self.file_hold_misses.remove(key);
    }

    #[cfg(test)]
    pub(super) fn no_misses(&self) -> bool {
        self.file_hold_misses.is_empty()
    }
}

#[derive(Clone)]
pub(super) struct BudgetSend {
    pub(super) lane: Lane,
    pub(super) declared: u64,
    pub(super) key: Option<Key>,
}

impl BudgetSend {
    pub(super) fn read(key: &Key) -> Self {
        Self {
            lane: Lane::Reads,
            declared: 0,
            key: Some(key.clone()),
        }
    }

    pub(super) fn write(key: &Key, declared: u64) -> Self {
        Self {
            lane: Lane::Writes,
            declared,
            key: Some(key.clone()),
        }
    }
}

impl Engine {
    pub(super) fn budget_hold(
        &self,
        now: Millis,
        gov: &Governor,
        send: &BudgetSend,
    ) -> Option<Millis> {
        let governed = gov.budget_hold(now, send.lane, send.declared);
        let keyed = send.key.as_ref().and_then(|key| {
            let file = standing(self.budget.file_holds.get(key).copied(), now);
            file.max(self.history_budget_hold(now, key))
        });
        governed.max(keyed)
    }

    pub(super) fn budget_send(&self, op: &RemoteOp) -> BudgetSend {
        let upload = || {
            self.upload_budget_send().unwrap_or(BudgetSend {
                lane: Lane::Writes,
                declared: 0,
                key: None,
            })
        };
        match op {
            RemoteOp::List { .. } | RemoteOp::Changes { .. } => BudgetSend {
                lane: Lane::Reads,
                declared: 0,
                key: None,
            },
            RemoteOp::Get { key } | RemoteOp::GetRange { key, .. } => BudgetSend::read(key),
            RemoteOp::Put { key, body, .. } | RemoteOp::HistoryBlobCreate { key, body, .. } => {
                BudgetSend::write(key, body.bytes().len() as u64)
            }
            RemoteOp::HistoryAppend { body, .. } => BudgetSend {
                lane: Lane::Writes,
                declared: body.bytes().len() as u64,
                key: Self::history_budget_key(op),
            },
            RemoteOp::UploadCreate { key, size, .. } => BudgetSend::write(key, *size),
            RemoteOp::UploadPart { .. } | RemoteOp::UploadComplete { .. } => upload(),
            RemoteOp::UploadAbort { .. } => BudgetSend {
                declared: 0,
                ..upload()
            },
        }
    }

    fn upload_budget_send(&self) -> Option<BudgetSend> {
        let sending = self.sending.as_ref()?;
        sending.upload.as_ref()?;
        let key = if sending.sealed_is_blob {
            self.sending_blob_key()?
        } else {
            sending.push.key.clone()
        };
        Some(BudgetSend::write(
            &key,
            sending.sealed.as_ref()?.bytes().len() as u64,
        ))
    }

    pub(super) fn budget_gate(&self, now: Millis, gov: &Governor, step: Step) -> Step {
        match &step {
            Step::Io(Io::Remote(op)) => match self.budget_hold(now, gov, &self.budget_send(op)) {
                Some(end) => Step::Wait(Some(end)),
                None => step,
            },
            _ => step,
        }
    }

    pub(super) fn hold_file(&mut self, now: Millis, key: Key, wait: BudgetWait) {
        let ms = match wait {
            BudgetWait::For(ms) => ms,
            BudgetWait::Unusable => self.budget.file_fallback_ms(key.clone()),
        };
        let hold = hold_end(now, ms);
        if self
            .budget
            .file_holds
            .get(&key)
            .is_none_or(|end| hold > *end)
        {
            self.budget.file_holds.insert(key, hold);
        }
    }

    #[cfg(test)]
    pub(super) fn file_hold_end(&self, now: Millis, key: &Key) -> Option<Millis> {
        standing(self.budget.file_holds.get(key).copied(), now)
    }

    pub(super) fn prune_file_holds(&mut self, now: Millis) {
        self.budget.file_holds.retain(|_, hold| *hold > now);
    }

    pub(super) fn file_hold_ends(&self, now: Millis) -> impl Iterator<Item = Millis> + '_ {
        self.budget
            .file_holds
            .values()
            .filter_map(move |hold| standing(Some(*hold), now))
            .chain(self.history_budget_wait_ends(now))
    }

    pub(super) fn wait_on_held_push(&mut self, now: Millis, gov: &Governor) -> Step {
        self.budget.push_held = true;
        Step::Wait(self.next_wake(now, gov))
    }

    pub(super) fn forget_held_push(&mut self) {
        self.budget.push_held = false;
    }

    pub(super) fn push_held(&self) -> bool {
        self.budget.push_held
    }

    pub(super) fn start_poll(&mut self) {
        self.forget_held_push();
    }
}
