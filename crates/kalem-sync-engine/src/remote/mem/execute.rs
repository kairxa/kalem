use super::*;

impl RemoteExec for MemRemote {
    fn caps(&self) -> Caps {
        match self.dialect {
            Dialect::Hosted => Caps {
                needs_write_epoch: self.epoch.is_some(),
                changes: true,
                current_on_412: true,
                hash_in_listing: true,
                conditions: Conditions::Honoured,
                single_put_max: self.single_put_max,
                part_size: self.part_size,
            },
            Dialect::ListOnly => Caps {
                needs_write_epoch: false,
                changes: false,
                current_on_412: false,
                hash_in_listing: false,
                conditions: Conditions::Honoured,
                single_put_max: self.single_put_max,
                part_size: self.part_size,
            },
        }
    }

    fn exec_proven(&mut self, op: &RemoteOp) -> RemoteResult {
        if let Some(epoch) = &self.epoch
            && matches!(
                op,
                RemoteOp::Put { .. }
                    | RemoteOp::HistoryAppend { .. }
                    | RemoteOp::HistoryBlobCreate { .. }
                    | RemoteOp::UploadCreate { .. }
                    | RemoteOp::UploadPart { .. }
                    | RemoteOp::UploadComplete { .. }
            )
        {
            match op.write_epoch() {
                None => return Err(Fault::MissingWriteEpoch).into(),
                Some(sent) if sent != epoch => return Err(Fault::StaleEpoch).into(),
                Some(_) => {}
            }
        }
        let mut charged = 0;
        let result = self.exec_charged(op, &mut charged);
        let epoch = if matches!(result, Err(Fault::Cancelled | Fault::Lost)) {
            None
        } else {
            self.epoch.clone()
        };
        RemoteResult {
            account_stamp: None,
            result,
            epoch,
            charged,
            budget_key: None,
        }
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        self.exec_charged(op, &mut 0)
    }
}

impl MemRemote {
    pub(super) fn exec_charged(
        &mut self,
        op: &RemoteOp,
        charged: &mut u64,
    ) -> Result<Reply, Fault> {
        self.land_delayed();
        if self.partitioned {
            return Err(Fault::Lost);
        }
        if let Some(code) = self.refuse_next.pop_front() {
            return Err(Fault::Refused(code));
        }
        if let Some(retry_after) = self.busy_next.pop_front() {
            return Err(Fault::Busy { retry_after });
        }
        if op.lane() == Lane::Writes
            && let Some(kind) = self.quota_next.pop_front()
        {
            return Err(Fault::Quota(kind));
        }
        if self.drop_next > 0 {
            self.drop_next -= 1;
            return Err(Fault::Lost);
        }
        let lose = self.lose_next > 0;
        self.lose_next = self.lose_next.saturating_sub(1);
        let reply = match op {
            RemoteOp::List { prefix, after } => {
                if let Some(status) = self.list_refusal {
                    return Err(Fault::NoResend { status, max: None });
                }
                self.list(*prefix, after.as_ref())
            }
            RemoteOp::Changes { since, prefix } => {
                if self.dialect == Dialect::ListOnly {
                    return Err(Fault::Refused(501));
                }
                if let Some(status) = self.changes_refusal {
                    return Err(Fault::NoResend { status, max: None });
                }
                self.changes(since.as_ref(), *prefix)?
            }
            RemoteOp::Get { key } => {
                if let Some((status, max)) = self.key_refusals.get(key) {
                    return Err(Fault::NoResend {
                        status: *status,
                        max: *max,
                    });
                }
                self.get(key)?
            }
            RemoteOp::Put {
                key, cond, body, ..
            } => self.put(key, cond, body)?,
            RemoteOp::HistoryAppend { .. } | RemoteOp::HistoryBlobCreate { .. } => {
                self.history_write(op)?
            }
            RemoteOp::UploadCreate {
                key,
                cond,
                size,
                parts,
                hash,
                ..
            } => {
                if let Some((status, max)) = self.key_refusals.get(key) {
                    return Err(Fault::NoResend {
                        status: *status,
                        max: *max,
                    });
                }
                self.upload_create(key, cond, *size, *parts, *hash)?
            }
            RemoteOp::UploadPart {
                upload,
                n,
                body,
                hash,
                ..
            } => {
                if let Some(key) = self.uploads.get(upload).map(|open| open.key.clone())
                    && let Some((status, max)) = self.key_refusals.get(&key)
                {
                    return Err(Fault::NoResend {
                        status: *status,
                        max: *max,
                    });
                }
                self.upload_part(upload, *n, body.bytes(), *hash)?
            }
            RemoteOp::UploadComplete { upload, .. } => {
                if let Some(key) = self.uploads.get(upload).map(|open| open.key.clone())
                    && let Some((status, max)) = self.key_refusals.get(&key)
                {
                    return Err(Fault::NoResend {
                        status: *status,
                        max: *max,
                    });
                }
                self.upload_complete(upload)?
            }
            RemoteOp::UploadAbort { upload } => self.upload_abort(upload)?,
            RemoteOp::GetRange { key, start, end } => {
                if let Some((status, max)) = self.key_refusals.get(key) {
                    return Err(Fault::NoResend {
                        status: *status,
                        max: *max,
                    });
                }
                self.get_range(key, *start, *end)?
            }
        };
        #[cfg(any(test, feature = "sim"))]
        let reply = {
            let mut reply = self.tell_receipt_lie(reply);
            self.tell_proof_lies(op, &mut reply);
            reply
        };
        let reply = Ok(reply);
        let sent = RemoteResult::body_charge(&reply);
        #[cfg(any(test, feature = "sim"))]
        if sent != 0
            && let Some(budget) = &mut self.budget
        {
            budget.charge(sent, self.model.stored_bytes())?;
        }
        *charged = sent;
        if lose {
            return Err(Fault::Lost);
        }
        reply
    }
}

impl MemRemote {
    #[cfg(any(test, feature = "sim"))]
    fn tell_receipt_lie(&mut self, mut reply: Reply) -> Reply {
        if let Reply::Stored {
            version,
            receipt: Some(receipt),
        } = &mut reply
            && let Some(lie) = self.receipt_lies.pop_front()
        {
            lie.tell(version, receipt);
        }
        reply
    }
}
