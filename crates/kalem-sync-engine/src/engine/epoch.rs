use super::*;
use crate::hosted::StopKind;

impl Engine {
    pub fn finish_remote(&mut self, now: Millis, response: RemoteResult) -> bool {
        let judged = self.judge_remote(response);
        self.finish_judged(now, judged)
    }

    pub fn finish_judged(&mut self, now: Millis, judged: super::receipt::Judged) -> bool {
        self.forget_held_push();
        let mut response = judged.into_response();
        let changed = self
            .proof_epoch
            .as_ref()
            .zip(response.epoch.as_ref())
            .is_some_and(|(expected, received)| expected != received);
        if let Some(accepted) = self.complete_reserve_reply(now, changed, &response.result) {
            return accepted;
        }
        let fenced = matches!(
            self.outstanding,
            Some(Outstanding::Put { fenced: true, .. })
        ) || matches!(self.outstanding.as_ref(), Some(Outstanding::HistoryWrite(op)) if op.is_fenced_write());
        if !fenced && matches!(response.result, Err(Fault::ThinningBusy(_))) {
            response.result = Err(Fault::Busy { retry_after: None });
        }
        match self.outstanding.as_ref() {
            Some(Outstanding::EpochCleanup) => {
                self.outstanding = None;
                match response.result {
                    Ok(Reply::Aborted)
                    | Err(Fault::UploadExpired | Fault::NotFound | Fault::NoResend { .. }) => {
                        self.stale_upload = None;
                        self.budget.stale_upload_retry_at = None;
                        self.budget.stale_upload_misses = 0;
                    }
                    Err(Fault::HistoryReserve { wait, .. }) => {
                        let backoff = self.next_stale_upload_backoff();
                        let server = wait.unwrap_or(0).min(crate::gov::BACKOFF_MAX_MS);
                        self.defer_stale_upload(now, backoff.max(server));
                    }
                    Err(Fault::Cancelled) => {}
                    Err(Fault::Budget { scope, wait })
                        if !Governor::budget_paces(scope, Lane::Writes) =>
                    {
                        let ms = match wait {
                            crate::remote::BudgetWait::For(ms) => {
                                ms.clamp(crate::gov::BACKOFF_MIN_MS, crate::gov::BACKOFF_MAX_MS)
                            }
                            crate::remote::BudgetWait::Unusable => self.next_stale_upload_backoff(),
                        };
                        self.defer_stale_upload(now, ms);
                    }
                    Err(
                        Fault::Lost
                        | Fault::UnusableResponse
                        | Fault::Busy { .. }
                        | Fault::Refused(_)
                        | Fault::Edge
                        | Fault::HashMismatch
                        | Fault::Budget { .. }
                        | Fault::Stop(StopKind::Unauthorized | StopKind::ClientTooOld),
                    ) => {}
                    Ok(_) | Err(_) => {
                        let ms = self.next_stale_upload_backoff();
                        self.defer_stale_upload(now, ms);
                    }
                }
                return false;
            }
            Some(
                Outstanding::List
                | Outstanding::Changes
                | Outstanding::Get(_)
                | Outstanding::Put { .. }
                | Outstanding::HistoryGet(_)
                | Outstanding::HistoryWrite(_),
            ) => {}
            _ => return false,
        }
        if let Err(Fault::ThinningBusy(wait)) = response.result {
            let until = Millis::from_u64(now.as_u64().saturating_add(wait));
            self.hold_for_thinning(now, until, changed);
            return false;
        }
        if !matches!(response.result, Err(Fault::Cancelled))
            && (changed || matches!(response.result, Err(Fault::StaleEpoch)))
        {
            let upload = match response.result {
                Ok(Reply::UploadCreated { upload, .. }) => Some(upload),
                _ => None,
            };
            self.hold_epoch(upload);
            return false;
        }
        if matches!(response.result, Err(Fault::MissingWriteEpoch)) {
            if self.awaiting_write_epoch() {
                self.salvage_unconfirmed();
                self.resend = None;
                self.abort_round();
                self.fetch_forced = true;
            } else {
                self.hold_epoch(None);
            }
            return false;
        }
        if matches!(self.outstanding, Some(Outstanding::HistoryWrite(_)))
            && response.epoch != self.proof_epoch
            && (response.result.is_ok() || matches!(response.result, Err(Fault::NotFound)))
        {
            response.result = Err(Fault::UnusableResponse);
        }
        let page = matches!(
            (self.outstanding.as_ref(), &response.result),
            (Some(Outstanding::List), Ok(Reply::Listed { .. }))
                | (Some(Outstanding::Changes), Ok(Reply::Changes { .. }))
        );
        if page && let Some(fetch) = self.fetch.as_mut() {
            fetch.thin_recheck_proven = response.epoch.is_some();
        }
        if page && response.epoch.is_some() {
            if self.proof_epoch.is_none() {
                self.proof_epoch = response.epoch;
            }
            self.epoch_confirmed =
                !self.epoch_reconciling && self.state.history.live_epoch == self.proof_epoch;
        }
        self.finish(now, Done::Remote(response.result));
        true
    }

    pub(super) fn hold_for_thinning(&mut self, now: Millis, until: Millis, changed: bool) {
        let min = Millis::from_u64(now.as_u64().saturating_add(crate::gov::BACKOFF_MIN_MS));
        let max = Millis::from_u64(now.as_u64().saturating_add(crate::gov::BACKOFF_MAX_MS));
        self.thinning_until = self.thinning_until.max(Some(until.clamp(min, max)));
        self.thin_recheck_owed = true;
        if matches!(self.outstanding, Some(Outstanding::HistoryWrite(_))) {
            self.invalidate_history_proofs();
        }
        if changed {
            self.hold_epoch(None);
        } else {
            self.capture_abandoned_upload(None);
            if self
                .sending
                .as_ref()
                .is_some_and(|send| send.upload.is_some())
            {
                self.salvage_unconfirmed();
            }
            self.abort_round();
        }
    }

    pub(in crate::engine) fn capture_abandoned_upload(&mut self, upload: Option<String>) {
        let next = upload
            .or_else(|| {
                self.sending
                    .as_ref()
                    .and_then(|send| send.upload.as_ref())
                    .and_then(|upload| upload.id.clone())
            })
            .or_else(|| self.stale_upload.clone());
        if next != self.stale_upload {
            self.budget.stale_upload_retry_at = None;
            self.budget.stale_upload_misses = 0;
        }
        self.stale_upload = next;
    }

    pub(in crate::engine) fn stale_upload_due(&self, now: Millis) -> bool {
        self.stale_upload.is_some() && self.budget.stale_upload_retry_at.is_none_or(|at| at <= now)
    }

    pub(in crate::engine) fn stale_upload_wait(
        &self,
        now: Millis,
        gov: &Governor,
    ) -> Option<Millis> {
        let gov_wait = gov.wait_until_abort(now);
        if !gov.admits_abort(now) && gov_wait.is_none() {
            return None;
        }
        let retry_wait = self.budget.stale_upload_retry_at.filter(|at| *at > now);
        gov_wait.max(retry_wait)
    }

    pub(in crate::engine) fn reset_stale_upload_retry(&mut self) {
        self.budget.stale_upload_retry_at = None;
        self.budget.stale_upload_misses = 0;
    }

    fn next_stale_upload_backoff(&mut self) -> u64 {
        self.budget.stale_upload_misses = self.budget.stale_upload_misses.saturating_add(1);
        let shifts = self.budget.stale_upload_misses.saturating_sub(1).min(31);
        crate::gov::BACKOFF_MIN_MS
            .saturating_mul(1 << shifts)
            .min(crate::gov::BACKOFF_MAX_MS)
    }

    fn defer_stale_upload(&mut self, now: Millis, ms: u64) {
        let until = crate::gov::hold_end(now, ms);
        if self
            .budget
            .stale_upload_retry_at
            .is_none_or(|standing| until > standing)
        {
            self.budget.stale_upload_retry_at = Some(until);
        }
    }

    pub(in crate::engine) fn hold_epoch(&mut self, upload: Option<String>) {
        #[cfg(test)]
        let keep_old_session =
            self.publication_mutation == PublicationMutation::KeepOldMultipartSession;
        #[cfg(not(test))]
        let keep_old_session = false;
        if !keep_old_session {
            self.capture_abandoned_upload(upload);
        }
        self.outstanding = None;
        self.range = None;
        self.epoch_held = true;
        self.epoch_confirmed = false;
        self.view_ready = false;
        self.void_epoch_proofs();
        for key in std::mem::take(&mut self.contradicted_creates).keys() {
            self.stale_rechecks.remove(key);
        }
    }

    pub(in crate::engine) fn salvage_unconfirmed(&mut self) {
        if let Some(write) = self
            .resend
            .as_ref()
            .map(ResendState::salvage)
            .or_else(|| self.sending.as_ref().and_then(Sending::salvage))
        {
            self.resend_info = Some(write);
        }
    }

    pub(in crate::engine) fn void_epoch_proofs(&mut self) {
        #[cfg(test)]
        let retag_old_proof = self.publication_mutation == PublicationMutation::RetagOldProof;
        #[cfg(not(test))]
        let retag_old_proof = false;
        if !retag_old_proof {
            self.void_blob_statements();
        }
        self.invalidate_history_proofs();
        if !self.state.history.archive_rows.is_empty() {
            self.state.history.archive_rows.clear();
            self.dirty();
        }
        self.blob_cache.clear();
        self.uploaded_blobs.clear();
        self.index.clear();
        self.pointer_bids.clear();
        self.passed.clear();
        self.reset_history_walk();
        self.bump_history_inventory(true);
    }
}
