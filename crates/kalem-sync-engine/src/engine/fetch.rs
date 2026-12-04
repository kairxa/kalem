mod get_list;

mod page;

mod ranges;

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RelistWhy {
    ExpiredCursor,
    DamagedHistory,
    Mismatch,
    Overflow,
    AnchorProofs,
}

enum PageVerdict {
    Retry,
    Abandon,
    Restart,
    PauseForUpdate(u16),
    PauseAfterRelist,
}

impl Engine {
    pub(super) fn poll_fetch(&mut self, now: Millis, gov: &Governor) -> Step {
        if let Some((op, out)) = self.next_fetch_marked() {
            if self.fetch.as_ref().is_some_and(|fetch| fetch.damage_probe)
                && matches!(op, RemoteOp::Changes { .. } | RemoteOp::List { .. })
                && gov.history_read_wait(now, 0).is_some()
            {
                self.defer_damage_probe();
                return self.poll_idle(now, gov);
            }
            let held = self.budget_hold(now, gov, &self.budget_send(&op)).is_some();
            let retry = self.page_retry_after.filter(|until| *until > now);
            if retry.is_none() && !held && gov.admits(now, Lane::Reads) {
                return self.emit_remote(op, out);
            }
            if !self.local_ready {
                return self.poll_local_scan(now);
            }
            if let Some(until) = retry {
                return Step::Wait(Some(
                    until.max(gov.wait_until(now, Lane::Reads).unwrap_or(until)),
                ));
            }
            if self.awaiting_write_epoch() {
                return Step::Wait(gov.wait_until(now, Lane::Reads));
            }
            return Step::Wait(self.next_wake(now, gov));
        }
        self.stage = Stage::Local;
        self.poll(now, gov, &mut || 0)
    }

    fn defer_damage_probe(&mut self) {
        self.drop_damage_relist();
        self.fetch = None;
        self.stage = Stage::Idle;
    }

    fn list_prefix(&self) -> remote::Prefix {
        if self.hosted() {
            remote::Prefix::All
        } else {
            remote::Prefix::F
        }
    }

    pub(super) fn starting_feed_cursor(&self) -> Option<Cursor> {
        if self.state.history.rebuild_view
            || (self.caps.needs_write_epoch && self.state.history.live_epoch.is_none())
        {
            return None;
        }
        self.state.cursor.clone()
    }

    pub(super) fn next_fetch_marked(&mut self) -> Option<(RemoteOp, Outstanding)> {
        let op = self.next_fetch_op()?;
        let out = match &op {
            RemoteOp::List { .. } => Outstanding::List,
            RemoteOp::Changes { .. } => Outstanding::Changes,
            RemoteOp::Get { key } | RemoteOp::GetRange { key, .. } => {
                let slot = self
                    .fetch
                    .as_ref()
                    .and_then(|fetch| fetch.get_queue.front().cloned())
                    .filter(|slot| match slot {
                        GetSlot::Fetch(found) | GetSlot::Confirm(found) => found == key,
                        GetSlot::Blob { meta, .. } => {
                            meta.blob
                                .as_ref()
                                .and_then(|blob| blob_key(&blob.id))
                                .as_ref()
                                == Some(key)
                        }
                        GetSlot::After412 | GetSlot::VerifyBlob => false,
                    })?;
                Outstanding::Get(slot)
            }
            _ => return None,
        };
        Some((op, out))
    }

    pub(super) fn next_fetch_op(&mut self) -> Option<RemoteOp> {
        loop {
            let fetch = self.fetch.as_ref()?;
            let (mode, list_after, feed_since, slot) = (
                fetch.mode,
                fetch.list_after.clone(),
                fetch.feed_since.clone(),
                fetch.get_queue.front().cloned(),
            );
            if let Some(slot) = slot {
                match slot {
                    GetSlot::Fetch(key) | GetSlot::Confirm(key) => {
                        if self.row_ranges(&key) {
                            return Some(self.range_op(&key));
                        }
                        return Some(RemoteOp::Get { key });
                    }
                    GetSlot::Blob {
                        fkey,
                        version,
                        meta,
                    } => {
                        let bid = meta.blob.as_ref().map(|blob| blob.id.clone());
                        match bid.as_deref().and_then(blob_key) {
                            Some(key) => {
                                if self.blob_ranges(&key) {
                                    return Some(self.range_op(&key));
                                }
                                return Some(RemoteOp::Get { key });
                            }
                            None => {
                                self.drop_blob_slot(&fkey, &version);
                                continue;
                            }
                        }
                    }
                    GetSlot::After412 | GetSlot::VerifyBlob => {
                        if let Some(fetch) = self.fetch.as_mut() {
                            fetch.get_queue.pop_front();
                        }
                        continue;
                    }
                }
            }
            return match mode {
                FetchMode::List => Some(RemoteOp::List {
                    prefix: self.list_prefix(),
                    after: list_after,
                }),
                FetchMode::Changes => Some(RemoteOp::Changes {
                    prefix: remote::Prefix::All,
                    since: feed_since,
                }),
            };
        }
    }

    pub(super) fn drop_blob_slot(&mut self, fkey: &Key, version: &Version) {
        if let Some(fetch) = self.fetch.as_mut() {
            fetch.get_queue.pop_front();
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
        self.after_get_slot();
    }

    pub(super) fn scan_opaque(&self) -> crate::local::Opaque {
        let mut opaque =
            plan::opaque::opaque_for(&self.state, &self.keys, self.local_view.as_ref());
        let unentried = plan::opaque::unentried_on_disk(
            &self.state,
            &self.remote_view,
            self.local_view.as_ref(),
        );
        for (path, hashes) in unentried.iter().chain(&self.opaque_after) {
            opaque
                .entry(path.clone())
                .or_default()
                .extend(hashes.iter().copied());
        }
        opaque
    }

    pub(super) fn emit_remote(&mut self, op: RemoteOp, out: Outstanding) -> Step {
        self.outstanding = Some(out);
        Step::Io(Io::Remote(op))
    }

    pub(super) fn reemit(&mut self, out: Outstanding) -> Step {
        match out {
            Outstanding::Scan => {
                let opaque = self.scan_opaque();
                Step::Io(Io::Local(LocalOp::Scan {
                    scope: Scope::All,
                    opaque,
                }))
            }
            Outstanding::ReadAll => {
                let Some(view) = self.local_view.as_ref() else {
                    return self.recover();
                };
                let mut paths: Vec<String> = view.files.keys().cloned().collect();
                paths.sort();
                Step::Io(Io::Local(LocalOp::Read(paths)))
            }
            Outstanding::ReadPush => {
                let Some(sending) = self.sending.as_ref() else {
                    return self.recover();
                };
                Step::Io(Io::Local(LocalOp::Read(vec![sending.local_path.clone()])))
            }
            Outstanding::StageFirstSync { op, .. } => Step::Io(Io::Local(op)),
            Outstanding::CleanFirstSync(files) => Step::Io(Io::Local(LocalOp::CleanFirstSync(
                files
                    .into_iter()
                    .map(|(key, hash)| {
                        (
                            crate::state::first_sync_staging_path(key.as_str(), &hash.to_b64url()),
                            hash,
                        )
                    })
                    .collect(),
            ))),
            Outstanding::ReadCycle => {
                let Some(probe) = self.cycle_probe.as_ref() else {
                    return self.recover();
                };
                let paths: Vec<String> = probe
                    .members
                    .iter()
                    .filter_map(|member| member.local_path.clone())
                    .collect();
                if paths.is_empty() {
                    return self.recover();
                }
                Step::Io(Io::Local(LocalOp::Read(paths)))
            }
            Outstanding::Apply => {
                let Some(plan) = self.plan.as_ref() else {
                    return self.recover();
                };
                Step::Io(Io::Local(LocalOp::Apply(plan.apply.clone())))
            }
            Outstanding::List => {
                let Some(fetch) = self.fetch.as_ref() else {
                    return self.recover();
                };
                Step::Io(Io::Remote(RemoteOp::List {
                    prefix: self.list_prefix(),
                    after: fetch.list_after.clone(),
                }))
            }
            Outstanding::Changes => {
                let since = self
                    .fetch
                    .as_ref()
                    .and_then(|fetch| fetch.feed_since.clone());
                Step::Io(Io::Remote(RemoteOp::Changes {
                    prefix: remote::Prefix::All,
                    since,
                }))
            }
            Outstanding::Get(slot) => self.reemit_get(slot),
            Outstanding::HistoryGet(op) => Step::Io(Io::Remote(op)),
            Outstanding::HistoryWrite(_) => unreachable!("History has its own admission gate"),
            Outstanding::HistoryLocal(op) => Step::Io(Io::Local(LocalOp::History(op))),
            Outstanding::Put { slot, .. } => self.reemit_put(slot),
            Outstanding::EpochCleanup => {
                let upload = self.stale_upload.clone().expect("upload cleanup");
                self.emit_remote(RemoteOp::UploadAbort { upload }, Outstanding::EpochCleanup)
            }
            Outstanding::Persist(slot) => {
                self.outstanding = Some(Outstanding::Persist(slot));
                Step::Persist {
                    state: self.state.to_json().into_bytes(),
                    floor: self.floor,
                }
            }
        }
    }

    pub(super) fn reemit_get(&mut self, slot: GetSlot) -> Step {
        let op = match &slot {
            GetSlot::VerifyBlob => {
                let Some(key) = self.sending_blob_key() else {
                    return self.recover();
                };
                self.reemit_range(&key)
                    .unwrap_or_else(|| self.verify_blob_op(key))
            }
            GetSlot::Fetch(key) | GetSlot::Confirm(key) => {
                if let Some(op) = self.reemit_range(key) {
                    op
                } else {
                    RemoteOp::Get { key: key.clone() }
                }
            }
            GetSlot::Blob { meta, .. } => {
                let bid = meta
                    .blob
                    .as_ref()
                    .map(|blob| blob.id.clone())
                    .unwrap_or_default();
                let Some(key) = blob_key(&bid) else {
                    return self.recover();
                };
                if let Some(op) = self.reemit_range(&key) {
                    op
                } else {
                    RemoteOp::Get { key }
                }
            }
            GetSlot::After412 => {
                let Some(sending) = self.sending.as_ref() else {
                    return self.recover();
                };
                let key = sending.push.key.clone();
                if let Some(op) = self.reemit_range(&key) {
                    op
                } else {
                    RemoteOp::Get { key }
                }
            }
        };
        self.outstanding = Some(Outstanding::Get(slot));
        Step::Io(Io::Remote(op))
    }

    pub(super) fn reemit_put(&mut self, slot: PutSlot) -> Step {
        match slot {
            PutSlot::Push => {
                let Some(sending) = self.sending.as_ref() else {
                    return self.recover();
                };
                let (Some(sealed), Some(_)) = (sending.sealed.as_ref(), sending.stamp.as_ref())
                else {
                    return self.recover();
                };
                if let Some(upload) = sending.upload.as_ref() {
                    let Some(op) = Self::upload_op(
                        &sending.push.key,
                        sending.push.cond.clone(),
                        sealed,
                        self.caps.part_size,
                        upload,
                        sending.epoch.as_ref(),
                    ) else {
                        return self.recover();
                    };
                    return self.emit_write(op, PutSlot::Push);
                }
                self.emit_write(
                    RemoteOp::Put {
                        key: sending.push.key.clone(),
                        cond: sending.push.cond.clone(),
                        body: sealed.clone(),
                        epoch: sending.epoch.clone(),
                    },
                    PutSlot::Push,
                )
            }
            PutSlot::Blob => {
                let Some(sending) = self.sending.as_ref() else {
                    return self.recover();
                };
                let (Some(sealed), Some(bid)) =
                    (sending.sealed.as_ref(), sending.blob_bid.as_ref())
                else {
                    return self.recover();
                };
                let Some(key) = blob_key(bid) else {
                    return self.recover();
                };
                if let Some(upload) = sending.upload.as_ref() {
                    let Some(op) = Self::upload_op(
                        &key,
                        Cond::IfNoneMatchAny,
                        sealed,
                        self.caps.part_size,
                        upload,
                        sending.epoch.as_ref(),
                    ) else {
                        return self.recover();
                    };
                    return self.emit_write(op, PutSlot::Blob);
                }
                self.emit_write(
                    RemoteOp::Put {
                        key,
                        cond: Cond::IfNoneMatchAny,
                        body: sealed.clone(),
                        epoch: sending.epoch.clone(),
                    },
                    PutSlot::Blob,
                )
            }
            PutSlot::Resend => {
                let Some(resend) = self.resend.as_ref() else {
                    return self.recover();
                };
                self.emit_write(
                    RemoteOp::Put {
                        key: resend.push.key.clone(),
                        cond: resend.push.cond.clone(),
                        body: resend.sealed.clone(),
                        epoch: resend.epoch.clone(),
                    },
                    PutSlot::Resend,
                )
            }
        }
    }

    pub(super) fn recover(&mut self) -> Step {
        self.outstanding = None;
        Step::Wait(Some(Millis::from_u64(0)))
    }
}

impl RowVer {
    pub(super) fn of(row: &remote::Listed) -> Self {
        Self {
            version: row.version.clone(),
            hash: row.hash,
            parts: row.parts,
            size: row.size,
        }
    }
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
pub(super) struct FetchState {
    pub(super) complete_view: bool,
    pub(super) thin_recheck: bool,
    pub(super) thin_recheck_proven: bool,
    pub(super) mode: FetchMode,
    pub(super) list_after: Option<Key>,
    pub(super) feed_since: Option<Cursor>,
    pub(super) rows: BTreeMap<Key, RowVer>,
    pub(super) gone: BTreeSet<Key>,
    pub(super) get_queue: VecDeque<GetSlot>,
    pub(super) fetched: BTreeMap<Key, RemoteObject>,
    pub(super) skipped: BTreeMap<Key, RemoteObject>,
    pub(super) listing_cursor: Option<Cursor>,
    pub(super) feed_cursor: Option<Cursor>,
    pub(super) blob_rows: BTreeMap<Key, RowVer>,
    pub(super) blob_gone: BTreeSet<Key>,
    pub(super) blob_disputed: BTreeSet<Key>,
    pub(super) history_rows: BTreeMap<Key, Option<crate::state::HistoryRow>>,
    pub(super) history_overflow: bool,
    pub(super) mismatches: BTreeSet<Key>,
    pub(super) exact_gaps: BTreeSet<Key>,
    pub(super) feed_gone: BTreeSet<Key>,
    pub(super) page_fails: u32,
    pub(super) rebuild_view: bool,
    pub(super) damage_probe: bool,
    pub(super) retire_pending: BTreeSet<Key>,
    pub(super) exact_pending_reads: BTreeMap<Key, (Version, Version)>,
    pub(super) missing_seen: BTreeSet<Key>,
    pub(super) missing_confirmed: BTreeSet<Key>,
    pub(super) restarts_left: u8,
}

impl FetchState {
    pub(super) fn new(mode: FetchMode, complete_view: bool) -> Self {
        Self {
            complete_view,
            mode,
            thin_recheck: false,
            thin_recheck_proven: false,
            list_after: None,
            feed_since: None,
            rows: BTreeMap::new(),
            gone: BTreeSet::new(),
            get_queue: VecDeque::new(),
            fetched: BTreeMap::new(),
            skipped: BTreeMap::new(),
            listing_cursor: None,
            feed_cursor: None,
            blob_rows: BTreeMap::new(),
            blob_gone: BTreeSet::new(),
            blob_disputed: BTreeSet::new(),
            history_rows: BTreeMap::new(),
            history_overflow: false,
            mismatches: BTreeSet::new(),
            exact_gaps: BTreeSet::new(),
            feed_gone: BTreeSet::new(),
            page_fails: 0,
            rebuild_view: false,
            damage_probe: false,
            retire_pending: BTreeSet::new(),
            exact_pending_reads: BTreeMap::new(),
            missing_seen: BTreeSet::new(),
            missing_confirmed: BTreeSet::new(),
            restarts_left: 3,
        }
    }

    fn take_restart(&mut self) -> bool {
        let Some(left) = self.restarts_left.checked_sub(1) else {
            return false;
        };
        self.restarts_left = left;
        true
    }

    pub(super) fn second_row(prior: &RowVer, version: &Version, hash: Option<[u8; 32]>) -> bool {
        prior.hash.is_some() && hash.is_some() && (&prior.version, prior.hash) != (version, hash)
    }

    pub(super) fn take_row(&mut self, marker: remote::Listed) {
        let row = RowVer::of(&marker);
        if marker.key.is_file() {
            self.gone.remove(&marker.key);
            self.feed_gone.remove(&marker.key);
            self.retire_pending.remove(&marker.key);
            self.missing_seen.remove(&marker.key);
            self.missing_confirmed.remove(&marker.key);
            if self
                .rows
                .get(&marker.key)
                .is_some_and(|prior| prior.version != row.version)
            {
                self.fetched.remove(&marker.key);
                self.skipped.remove(&marker.key);
                self.mismatches.remove(&marker.key);
            }
            self.rows.insert(marker.key, row);
        } else if marker.key.is_blob() {
            if let Some(prior) = self.blob_rows.get(&marker.key) {
                if prior.version != row.version {
                    self.mismatches.remove(&marker.key);
                }
                if Self::second_row(prior, &row.version, row.hash) {
                    self.blob_disputed.insert(marker.key.clone());
                }
            }
            self.blob_gone.remove(&marker.key);
            self.blob_rows.insert(marker.key, row);
        } else if let Some(hash) = row.hash {
            self.note_history_row(
                marker.key,
                Some(crate::state::HistoryRow {
                    version: row.version,
                    hash,
                    size: row.size,
                }),
            );
        }
    }

    fn note_history_row(&mut self, key: Key, row: Option<crate::state::HistoryRow>) {
        if crate::hist::HistoryKey::parse(key.as_str()).is_none() {
            return;
        }
        if self.complete_view && row.is_none() {
            self.history_rows.remove(&key);
            return;
        }
        if self.history_rows.len() >= crate::state::ROW_LIMIT
            && !self.history_rows.contains_key(&key)
        {
            self.history_overflow = true;
        } else {
            self.history_rows.insert(key, row);
        }
    }
}
