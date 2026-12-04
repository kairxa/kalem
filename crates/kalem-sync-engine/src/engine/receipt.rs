use super::*;

pub struct Judged(RemoteResult);

impl Judged {
    pub fn result(&self) -> &Result<Reply, Fault> {
        &self.0.result
    }

    pub fn charged(&self) -> u64 {
        self.0.charged
    }

    pub(crate) fn account_stamp(&self) -> Option<crate::gov::AccountStamp> {
        self.0.account_stamp
    }

    pub(super) fn into_response(self) -> RemoteResult {
        self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(super) struct SentWrite {
    key: Key,
    descriptor: ([u8; 32], u64, u32),
}

impl SentWrite {
    fn single(key: Key, body: &Sealed) -> Self {
        Self {
            key,
            descriptor: (*body.sha256(), body.bytes().len() as u64, 1),
        }
    }
}

impl Engine {
    pub fn judge_remote(&self, mut response: RemoteResult) -> Judged {
        self.judge_write_receipt(&mut response.result);
        self.judge_unrecorded_stop(&mut response.result);
        self.judge_file_budget(&mut response);
        Judged(response)
    }

    pub(super) fn outstanding_key(&self) -> Option<Key> {
        match self.outstanding.as_ref()? {
            Outstanding::Get(GetSlot::Fetch(key) | GetSlot::Confirm(key)) => Some(key.clone()),
            Outstanding::Get(GetSlot::Blob { meta, .. }) => {
                meta.blob.as_ref().and_then(|blob| blob_key(&blob.id))
            }
            Outstanding::Get(GetSlot::VerifyBlob) => self.sending_blob_key(),
            Outstanding::Get(GetSlot::After412) => self
                .sending
                .as_ref()
                .map(|sending| sending.push.key.clone()),
            Outstanding::Put {
                slot: PutSlot::Push,
                ..
            } => self.sending.as_ref().and_then(|sending| {
                (!sending
                    .upload
                    .as_ref()
                    .is_some_and(|upload| upload.aborting.is_some()))
                .then(|| sending.push.key.clone())
            }),
            Outstanding::Put {
                slot: PutSlot::Blob,
                ..
            } => {
                if self
                    .sending
                    .as_ref()
                    .and_then(|sending| sending.upload.as_ref())
                    .is_some_and(|upload| upload.aborting.is_some())
                {
                    None
                } else {
                    self.sending_blob_key()
                }
            }
            Outstanding::Put {
                slot: PutSlot::Resend,
                ..
            } => self.resend.as_ref().map(|resend| resend.push.key.clone()),
            Outstanding::HistoryGet(op) | Outstanding::HistoryWrite(op) => {
                Self::history_budget_key(op)
            }
            Outstanding::List
            | Outstanding::Changes
            | Outstanding::EpochCleanup
            | Outstanding::Scan
            | Outstanding::ReadAll
            | Outstanding::ReadPush
            | Outstanding::StageFirstSync { .. }
            | Outstanding::CleanFirstSync(_)
            | Outstanding::ReadCycle
            | Outstanding::Apply
            | Outstanding::HistoryLocal(_)
            | Outstanding::Persist(_) => None,
        }
    }

    fn judge_file_budget(&self, response: &mut RemoteResult) {
        let Some(named) = response.budget_key.as_ref() else {
            return;
        };
        let Err(Fault::Budget {
            scope: crate::hosted::BudgetScope::File,
            wait,
        }) = &mut response.result
        else {
            return;
        };
        match self.outstanding_key() {
            Some(target) if &target == named => {}
            Some(_) => *wait = crate::remote::BudgetWait::Unusable,
            None => response.result = Err(Fault::Refused(429)),
        }
    }

    fn judge_unrecorded_stop(&self, result: &mut Result<Reply, Fault>) {
        let history = matches!(
            self.outstanding,
            Some(Outstanding::HistoryWrite(_) | Outstanding::HistoryGet(_))
        );
        if history
            && let Err(fault @ (Fault::Stop(_) | Fault::Quota(_))) = result
            && !Governor::records_stop(fault)
        {
            *result = Err(Fault::UnusableResponse);
        }
    }

    pub(super) fn sent_write(&self, op: &RemoteOp, slot: &PutSlot) -> Option<SentWrite> {
        match op {
            RemoteOp::Put { key, body, .. } => Some(SentWrite::single(key.clone(), body)),
            RemoteOp::UploadComplete { .. } => {
                let sending = self.sending.as_ref()?;
                let key = match slot {
                    PutSlot::Blob => sending.blob_bid.as_deref().and_then(blob_key)?,
                    PutSlot::Push | PutSlot::Resend => sending.push.key.clone(),
                };
                let (hash, size, parts) = sending.committing_descriptor()?;
                Some(SentWrite {
                    key,
                    descriptor: (hash?, size, parts),
                })
            }
            _ => None,
        }
    }

    fn outstanding_write(&self) -> Option<SentWrite> {
        match self.outstanding.as_ref()? {
            Outstanding::Put { sent, .. } => sent.clone(),
            Outstanding::HistoryWrite(RemoteOp::HistoryBlobCreate { key, body, .. }) => {
                Some(SentWrite::single(key.clone(), body))
            }
            Outstanding::HistoryWrite(RemoteOp::HistoryAppend { key, body, .. }) => {
                Some(SentWrite::single(Key::parse_remote(&key.wire_key())?, body))
            }
            _ => None,
        }
    }

    fn judge_write_receipt(&self, result: &mut Result<Reply, Fault>) {
        #[cfg(test)]
        if self.publication_mutation == super::PublicationMutation::TrustReceipts {
            return;
        }
        let Ok(Reply::Stored {
            receipt: Some(receipt),
            ..
        }) = result
        else {
            return;
        };
        if self
            .outstanding_write()
            .is_some_and(|sent| !receipt.states(&sent.key, sent.descriptor))
        {
            *result = Err(Fault::UnusableResponse);
            #[cfg(test)]
            if self.publication_mutation == super::PublicationMutation::RefuseUnusable {
                *result = Err(Fault::Refused(409));
            }
        }
    }
}
