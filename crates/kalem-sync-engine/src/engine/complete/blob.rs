use super::super::*;
use super::get::fetched_version;

impl Engine {
    pub(super) fn complete_verify_blob(&mut self, now: Millis, result: Result<Reply, Fault>) {
        let key = self.sending_blob_key();
        let (Some(key), Some(expected)) = (key, self.verify_blob.clone()) else {
            self.verify_blob = None;
            return;
        };
        let bytes = match result {
            Ok(Reply::Object {
                version,
                parts,
                body,
            }) if version == expected => {
                if parts > 1 {
                    self.range_forced.insert(key);
                    return;
                }
                Some((version, part_hash(body.bytes()), body))
            }
            Ok(Reply::Range {
                version,
                total,
                parts,
                hash,
                body,
            }) if version == expected => {
                match self.accumulate_range(&key, version, total, parts, hash, body.bytes()) {
                    RangeStep::More | RangeStep::Restart => return,
                    RangeStep::Done {
                        version,
                        bytes,
                        hash,
                    } => Some((version, hash, Body::inline(bytes))),
                    RangeStep::Wait => None,
                }
            }
            Err(Fault::Budget {
                scope: BudgetScope::File,
                wait,
            }) => {
                self.hold_file(now, key, wait);
                return;
            }
            Err(Fault::NoResend { status, max }) => {
                self.park_blob_reads(key.clone(), status, max);
                None
            }
            Err(Fault::NotFound) => None,
            Err(
                Fault::Cancelled
                | Fault::Lost
                | Fault::UnusableResponse
                | Fault::Busy { .. }
                | Fault::Refused(_)
                | Fault::Edge
                | Fault::Budget { .. }
                | Fault::Stop(_),
            ) => return,
            _ => None,
        };
        let (Some((version, hash, body)), Some(sending)) = (bytes, self.sending.as_ref()) else {
            self.drop_blob_verification(now);
            return;
        };
        let expected = Expected::Content(&sending.bytes);
        let proof = ByteProof::of_read(
            &self.keys,
            &key,
            &expected,
            (version.clone(), hash),
            body.bytes(),
            now,
        );
        if let Some((proof, _)) = proof {
            self.verify_blob = None;
            self.range = None;
            let sending = self
                .sending
                .take()
                .expect("a blob verification follows its send");
            self.admit_blob_proof(key.id(), proof);
            self.seal_pointer(now, sending);
        } else {
            self.observe_read(&key, (&version, hash));
            self.drop_blob_verification(now);
        }
    }

    fn park_blob_reads(&mut self, key: Key, status: u16, max: Option<u64>) {
        self.state.parked.insert(
            (key, Lane::Reads),
            crate::state::Park {
                status,
                max,
                app: self.cfg.app_version.clone(),
            },
        );
        self.dirty();
        self.owe_park_persist();
        self.notice(
            RoundKind::ReadsParkedUpdate,
            "reads parked until the app updates",
        );
    }

    pub(in crate::engine) fn drop_blob_verification(&mut self, now: Millis) {
        self.verify_blob = None;
        self.range = None;
        self.drop_read_held_send(now);
    }

    pub(super) fn drop_read_held_send(&mut self, now: Millis) {
        if let Some(sending) = self.sending.take() {
            self.skip_until_change(&sending);
            self.drop_claims_behind_hold(now, &sending.push);
            self.hold_staged_cycle(now, &sending.push.key);
        }
    }

    pub(in crate::engine) fn hold_parked_blob_412(
        &mut self,
        now: Millis,
        key: Key,
        version: Version,
        bid: String,
    ) {
        self.pointer_bids
            .insert((key.clone(), version.as_str().to_owned()), bid);
        self.unfetched.insert(key.clone());
        self.state.pending.insert(
            key,
            Pending {
                version,
                hold: None,
            },
        );
        self.dirty();
        self.owe_park_persist();
        self.drop_read_held_send(now);
        self.retry_blob_412 = None;
        self.range = None;
    }

    pub(in crate::engine) fn complete_blob_412(
        &mut self,
        now: Millis,
        fkey: Key,
        version: Version,
        meta: FileMeta,
        result: Result<Reply, Fault>,
    ) {
        let bid = meta
            .blob
            .as_ref()
            .map(|blob| blob.id.clone())
            .unwrap_or_default();
        match result {
            Ok(Reply::Object {
                version: served,
                parts,
                body,
            }) => {
                if parts > 1 {
                    if let Some(bkey) = blob_key(&bid) {
                        self.range_forced.insert(bkey);
                    }
                    return;
                }
                self.retry_blob_412 = None;
                let served = (served, part_hash(body.bytes()));
                self.join_blob_412(now, &fkey, &version, &meta, body.bytes(), served);
            }
            Ok(Reply::Range {
                version: served,
                total,
                parts,
                hash,
                body,
            }) => {
                let Some(bkey) = blob_key(&bid) else {
                    self.retry_blob_412 = None;
                    self.unfetched.insert(fkey.clone());
                    self.state.pending.insert(
                        fkey.clone(),
                        Pending {
                            version,
                            hold: None,
                        },
                    );
                    self.dirty();
                    self.sending = None;
                    return;
                };
                match self.accumulate_range(&bkey, served, total, parts, hash, body.bytes()) {
                    RangeStep::More | RangeStep::Restart => {}
                    RangeStep::Done {
                        bytes,
                        version: served,
                        hash,
                    } => {
                        self.retry_blob_412 = None;
                        self.join_blob_412(now, &fkey, &version, &meta, &bytes, (served, hash));
                    }
                    RangeStep::Wait => {
                        self.retry_blob_412 = None;
                        self.unfetched.insert(fkey.clone());
                        self.state.pending.insert(
                            fkey.clone(),
                            Pending {
                                version,
                                hold: None,
                            },
                        );
                        self.dirty();
                        self.sending = None;
                    }
                }
            }
            Ok(_) => {
                self.retry_blob_412 = None;
                self.sending = None;
            }
            Err(Fault::NotFound) => {
                self.retry_blob_412 = None;
                self.unfetched.insert(fkey.clone());
                self.state.pending.insert(
                    fkey.clone(),
                    Pending {
                        version,
                        hold: None,
                    },
                );
                self.dirty();
                self.sending = None;
            }
            Err(Fault::NoResend { status, max }) => {
                if let Some(bkey) = blob_key(&bid) {
                    self.park_blob_reads(bkey, status, max);
                }
                self.hold_parked_blob_412(now, fkey, version, bid);
            }
            Err(Fault::Budget {
                scope: BudgetScope::File,
                wait,
            }) => {
                if let Some(bkey) = blob_key(&bid) {
                    self.hold_file(now, bkey, wait);
                }
            }
            Err(
                Fault::Cancelled
                | Fault::Lost
                | Fault::UnusableResponse
                | Fault::Busy { .. }
                | Fault::Refused(_)
                | Fault::CursorExpired
                | Fault::Edge
                | Fault::Stop(_)
                | Fault::Budget { .. }
                | Fault::HashMismatch
                | Fault::Quota(_)
                | Fault::UploadExpired
                | Fault::StaleEpoch
                | Fault::MissingWriteEpoch
                | Fault::StaleTip
                | Fault::StaleParent
                | Fault::ThinningBusy(_)
                | Fault::HistoryReserve { .. }
                | Fault::BrowseTooLarge,
            ) => {}
        }
    }

    pub(in crate::engine) fn join_blob_412(
        &mut self,
        now: Millis,
        fkey: &Key,
        version: &Version,
        meta: &FileMeta,
        bytes: &[u8],
        served: (Version, [u8; 32]),
    ) {
        let bid = meta
            .blob
            .as_ref()
            .map(|blob| blob.id.clone())
            .unwrap_or_default();
        let expected = Expected::Blake3(&meta.blake3);
        let bkey = blob_key(&bid);
        let verified = bkey.as_ref().and_then(|bkey| {
            ByteProof::of_read(&self.keys, bkey, &expected, served.clone(), bytes, now)
        });
        match verified {
            Some((proof, opened)) => {
                let content = opened.content.to_vec();
                self.admit_blob_proof(&bid, proof);
                self.blob_cache.insert(bid.clone(), content.clone());
                let object = RemoteObject::File {
                    version: version.clone(),
                    meta: meta.clone(),
                    content,
                };
                self.apply_412_object(now, fkey, version, &object);
            }
            None => {
                if let Some(bkey) = &bkey {
                    self.observe_read(bkey, (&served.0, served.1));
                }
                self.unfetched.insert(fkey.clone());
                self.state.pending.insert(
                    fkey.clone(),
                    Pending {
                        version: version.clone(),
                        hold: None,
                    },
                );
                self.dirty();
                self.sending = None;
            }
        }
    }

    pub(in crate::engine) fn complete_blob_get(
        &mut self,
        now: Millis,
        fkey: Key,
        version: Version,
        meta: Box<FileMeta>,
        result: Result<Reply, Fault>,
    ) {
        let bid = meta
            .blob
            .as_ref()
            .map(|blob| blob.id.clone())
            .unwrap_or_default();
        if let Some(key) = blob_key(&bid)
            && let Some(served) = fetched_version(&result)
            && self.reconcile_get_version(now, &key, &fkey, served)
        {
            return;
        }
        self.pop_get_slot();
        match result {
            Ok(Reply::Object {
                version: served,
                parts,
                body,
            }) => {
                let Some(bkey) = blob_key(&bid) else {
                    self.note_unfetched(&fkey);
                    self.after_get_slot();
                    return;
                };
                if parts > 1 {
                    self.range_forced.insert(bkey);
                    if let Some(fetch) = self.fetch.as_mut() {
                        fetch.get_queue.push_front(GetSlot::Blob {
                            fkey,
                            version,
                            meta,
                        });
                    }
                } else {
                    let served = (served, part_hash(body.bytes()));
                    self.join_blob(now, &fkey, &version, &meta, body.bytes(), served);
                }
            }
            Ok(Reply::Range {
                version: served,
                total,
                parts,
                hash,
                body,
            }) => {
                let Some(bkey) = blob_key(&bid) else {
                    self.note_unfetched(&fkey);
                    self.after_get_slot();
                    return;
                };
                match self.accumulate_range(&bkey, served, total, parts, hash, body.bytes()) {
                    RangeStep::More | RangeStep::Restart => {
                        if let Some(fetch) = self.fetch.as_mut() {
                            fetch.get_queue.push_front(GetSlot::Blob {
                                fkey,
                                version,
                                meta,
                            });
                        }
                    }
                    RangeStep::Done {
                        bytes,
                        version: served,
                        hash,
                    } => {
                        self.join_blob(now, &fkey, &version, &meta, &bytes, (served, hash));
                    }
                    RangeStep::Wait => {
                        self.note_unfetched(&fkey);
                    }
                }
            }
            Ok(_) => {
                self.note_unfetched(&fkey);
            }
            Err(Fault::NotFound) => {
                self.note_unfetched(&fkey);
            }
            Err(Fault::NoResend { status, max }) => {
                if let Some(bkey) = blob_key(&bid) {
                    self.state.parked.insert(
                        (bkey, Lane::Reads),
                        crate::state::Park {
                            status,
                            max,
                            app: self.cfg.app_version.clone(),
                        },
                    );
                    self.dirty();
                    self.owe_park_persist();
                    self.notice(
                        RoundKind::ReadsParkedUpdate,
                        "reads parked until the app updates",
                    );
                }
                self.note_unfetched(&fkey);
            }
            Err(Fault::Budget {
                scope: BudgetScope::File,
                wait,
            }) => {
                if let Some(bkey) = meta.blob.as_ref().and_then(|blob| blob_key(&blob.id)) {
                    self.hold_file(now, bkey, wait);
                }
                if let Some(fetch) = self.fetch.as_mut() {
                    fetch.get_queue.push_front(GetSlot::Blob {
                        fkey,
                        version,
                        meta,
                    });
                }
            }
            Err(
                Fault::Cancelled
                | Fault::Lost
                | Fault::UnusableResponse
                | Fault::Busy { .. }
                | Fault::Refused(_)
                | Fault::CursorExpired
                | Fault::Edge
                | Fault::Stop(_)
                | Fault::Budget { .. }
                | Fault::HashMismatch
                | Fault::Quota(_)
                | Fault::UploadExpired
                | Fault::StaleEpoch
                | Fault::MissingWriteEpoch
                | Fault::StaleTip
                | Fault::StaleParent
                | Fault::ThinningBusy(_)
                | Fault::HistoryReserve { .. }
                | Fault::BrowseTooLarge,
            ) => {
                if let Some(fetch) = self.fetch.as_mut() {
                    fetch.get_queue.push_front(GetSlot::Blob {
                        fkey,
                        version,
                        meta,
                    });
                }
            }
        }
        self.after_get_slot();
    }

    pub(in crate::engine) fn join_blob(
        &mut self,
        now: Millis,
        fkey: &Key,
        version: &Version,
        meta: &FileMeta,
        bytes: &[u8],
        served: (Version, [u8; 32]),
    ) {
        let bid = meta
            .blob
            .as_ref()
            .map(|blob| blob.id.clone())
            .unwrap_or_default();
        let Some(bkey) = blob_key(&bid) else {
            self.note_unfetched(fkey);
            return;
        };
        let expected = Expected::Blake3(&meta.blake3);
        match ByteProof::of_read(&self.keys, &bkey, &expected, served.clone(), bytes, now) {
            Some((proof, opened)) => {
                let content = opened.content.to_vec();
                self.admit_blob_proof(&bid, proof);
                self.blob_cache.insert(bid.clone(), content.clone());
                let object = RemoteObject::File {
                    version: version.clone(),
                    meta: meta.clone(),
                    content,
                };
                self.index
                    .insert((fkey.clone(), version.as_str().to_owned()), object.clone());
                if let Some(fetch) = self.fetch.as_mut() {
                    fetch.fetched.insert(fkey.clone(), object);
                }
                self.check_resend_opened(fkey);
            }
            None => {
                self.observe_read(&bkey, (&served.0, served.1));
                self.note_unfetched(fkey);
            }
        }
    }
}
