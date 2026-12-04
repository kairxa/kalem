use super::*;
use crate::hist::HistoryKey;
use crate::remote::HistoryRef;

struct DelayedHistoryAppend {
    #[cfg(any(test, feature = "sim"))]
    id: u64,
    remaining: u64,
    epoch: Option<ProofEpoch>,
    key: HistoryKey,
    wire: Key,
    tip: Option<HistoryRef>,
    parent: Option<HistoryRef>,
    bytes: Vec<u8>,
}

#[cfg(any(test, feature = "sim"))]
pub(crate) struct LandedDelayedHistory {
    pub(crate) id: u64,
    pub(crate) key: HistoryKey,
    pub(crate) bytes: Vec<u8>,
}

#[derive(Default)]
pub(super) struct HistoryDelays {
    #[cfg(any(test, feature = "sim"))]
    next_id: u64,
    queue: VecDeque<u64>,
    pending: VecDeque<DelayedHistoryAppend>,
    #[cfg(any(test, feature = "sim"))]
    last_id: Option<u64>,
    #[cfg(any(test, feature = "sim"))]
    landed: Vec<LandedDelayedHistory>,
}

impl HistoryDelays {
    pub(super) fn clear(&mut self) {
        self.queue.clear();
        self.pending.clear();
        #[cfg(any(test, feature = "sim"))]
        {
            self.last_id = None;
        }
    }
}

impl MemRemote {
    pub fn delay_history_append(&mut self, lag: u64) {
        self.history_delays.queue.push_back(lag);
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn take_delayed_history_id(&mut self) -> Option<u64> {
        self.history_delays.last_id.take()
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn take_landed_delayed_history(&mut self) -> Vec<LandedDelayedHistory> {
        std::mem::take(&mut self.history_delays.landed)
    }

    pub(super) fn land_delayed_history(&mut self) {
        #[cfg(any(test, feature = "sim"))]
        {
            self.history_delays.last_id = None;
        }
        if self.history_delays.pending.is_empty() {
            return;
        }
        let mut due = Vec::new();
        let mut keep = VecDeque::with_capacity(self.history_delays.pending.len());
        while let Some(mut delayed) = self.history_delays.pending.pop_front() {
            delayed.remaining = delayed.remaining.saturating_sub(1);
            if delayed.remaining == 0 {
                due.push(delayed);
            } else {
                keep.push_back(delayed);
            }
        }
        self.history_delays.pending = keep;
        for delayed in due {
            if let Some(live_epoch) = &self.epoch
                && delayed.epoch.as_ref() != Some(live_epoch)
            {
                continue;
            }
            if self.model.get(&delayed.wire).is_some() {
                continue;
            }
            if self
                .check_history_cas(&delayed.key, &delayed.tip, &delayed.parent)
                .is_err()
            {
                continue;
            }
            let bytes = delayed.bytes;
            if self
                .commit(&delayed.wire, &Cond::IfNoneMatchAny, bytes.clone(), None)
                .is_ok()
            {
                #[cfg(any(test, feature = "sim"))]
                self.history_delays.landed.push(LandedDelayedHistory {
                    id: delayed.id,
                    key: delayed.key,
                    bytes,
                });
            }
        }
    }

    pub(super) fn history_write(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        if self.dialect != Dialect::Hosted {
            return Err(Fault::Refused(501));
        }
        match op {
            RemoteOp::HistoryBlobCreate { key, body, .. } => {
                self.put(key, &Cond::IfNoneMatchAny, body)
            }
            RemoteOp::HistoryAppend {
                epoch,
                key,
                tip,
                parent,
                body,
            } => self.history_append(epoch.as_ref(), key, tip, parent, body),
            _ => unreachable!("only History writes reach here"),
        }
    }

    fn history_append(
        &mut self,
        epoch: Option<&ProofEpoch>,
        key: &HistoryKey,
        tip: &Option<HistoryRef>,
        parent: &Option<HistoryRef>,
        body: &Sealed,
    ) -> Result<Reply, Fault> {
        let wire = Key::parse_remote(&key.wire_key()).ok_or(Fault::Refused(400))?;
        self.check_put_admission(&wire, body)?;
        if let Err(current) = self.model.check(&wire, &Cond::IfNoneMatchAny) {
            return Ok(Reply::Precondition {
                current: self.current(current),
            });
        }
        self.check_history_cas(key, tip, parent)?;
        self.check_put_hash(body)?;
        let bytes = body.bytes().to_vec();
        if let Some(lag) = self.history_delays.queue.pop_front() {
            #[cfg(any(test, feature = "sim"))]
            let id = {
                self.history_delays.next_id += 1;
                self.history_delays.next_id
            };
            self.history_delays.pending.push_back(DelayedHistoryAppend {
                #[cfg(any(test, feature = "sim"))]
                id,
                remaining: lag,
                epoch: epoch.cloned(),
                key: key.clone(),
                wire,
                tip: tip.clone(),
                parent: parent.clone(),
                bytes,
            });
            #[cfg(any(test, feature = "sim"))]
            {
                self.history_delays.last_id = Some(id);
            }
            return Err(Fault::Lost);
        }
        match self.commit(&wire, &Cond::IfNoneMatchAny, bytes, None) {
            Ok(version) => Ok(Reply::Stored {
                receipt: self.receipt(&wire),
                version: Some(version),
            }),
            Err(current) => Ok(Reply::Precondition {
                current: self.current(current),
            }),
        }
    }

    fn check_history_cas(
        &self,
        key: &HistoryKey,
        tip: &Option<HistoryRef>,
        parent: &Option<HistoryRef>,
    ) -> Result<(), Fault> {
        let live_tip = self.history_tip(key);
        if let Some((tip_key, _)) = tip
            && key <= tip_key
        {
            return Err(Fault::StaleTip);
        }
        if live_tip != *tip {
            return Err(Fault::StaleTip);
        }
        if let Some(parent) = parent
            && live_tip.as_ref() != Some(parent)
        {
            return Err(Fault::StaleParent);
        }
        Ok(())
    }

    fn history_tip(&self, key: &HistoryKey) -> Option<HistoryRef> {
        let prefix = format!("h/{}/", key.device().as_str());
        self.model
            .objects
            .iter()
            .filter(|(stored, _)| stored.as_str().starts_with(&prefix))
            .filter_map(|(stored, object)| {
                HistoryKey::parse(stored.as_str()).map(|tip| (tip, object.version.clone()))
            })
            .max_by_key(|(tip, _)| tip.counter())
    }
}
