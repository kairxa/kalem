use super::*;

impl World {
    pub fn poll(&mut self, dev: usize) {
        if !self.awake(dev) {
            return;
        }
        let at = self.dev_at(dev);
        let events = self.devices[dev].local.poll(at);
        for event in events {
            self.devices[dev].engine.event(at, Event::Local(event));
        }
    }

    pub(super) fn poll_step(&mut self, dev: usize) -> Step {
        let at = self.dev_at(dev);
        if self.devices[dev].engine.has_retry_tap() {
            self.apply_retry_tap(dev, at);
        }
        let next = self.rng.next_u64();
        let mut rng = {
            let mut state = next;
            move || {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state
            }
        };
        self.clock_turn(dev);
        self.history_proof_grant(dev);
        let gov = Self::device_governor(&self.hosted_gov, &self.clock, &self.gov, dev);
        let step = self.devices[dev].engine.poll(at, gov, &mut rng);
        if !self.devices[dev].engine.state().history.heads.is_empty() {
            self.history_coverage.observe_heads(
                dev,
                &self.keys,
                &self.devices[dev].engine.state().history,
            );
        }
        step
    }

    fn apply_retry_tap(&mut self, dev: usize, at: Millis) {
        let (before, paused) = if self.hosted_gov.is_some() {
            let gov = self.gov_for(dev);
            (gov.day_allowance(at), gov.day_paused(at))
        } else {
            (0, false)
        };
        if self.gov_mut_for(dev).retry(at) {
            if self.hosted_gov.is_some() {
                self.check_hosted_budget(dev, BudgetEvent::Retry { paused, before });
            }
            let held = self.read_path.is_some() && {
                let status = self.devices[dev].engine.status(self.gov_for(dev));
                status.relist_paused || status.epoch_held
            };
            self.devices[dev].engine.take_retry_tap();
            self.devices[dev].engine.apply_retry();
            self.observe_read_path_retry(dev, held);
        }
    }

    pub fn step(&mut self, dev: usize) -> Option<Step> {
        #[cfg(test)]
        let before = self.devices[dev].engine.settled_ended.len();
        let staged = self.poll_step(dev);
        let terminal = self.run_staged(dev, staged);
        #[cfg(test)]
        {
            let op = self.op;
            let ended = &self.devices[dev].engine.settled_ended;
            let new: Vec<_> = ended[before.min(ended.len())..].to_vec();
            self.cover_log
                .extend(new.into_iter().map(|key| (dev, op, key)));
        }
        terminal
    }

    fn apply_evidence(
        &self,
        dev: usize,
        batch: &crate::local::ApplyBatch,
        keys_at: &mut BTreeMap<String, BTreeSet<String>>,
    ) -> BTreeSet<(String, String)> {
        use crate::local::{ApplyOp, Expect};
        use crate::plan::{RemoteObject, types::OpOwners};

        let device = &self.devices[dev];
        let state = device.engine.state();
        let (plan, remote) = device.engine.active_apply().expect("Apply has a plan");
        assert_eq!(
            batch.ops.len(),
            plan.owners.len(),
            "L35: one ownership per op"
        );
        let linked: BTreeSet<_> = plan
            .owners
            .iter()
            .flat_map(OpOwners::affected)
            .filter(|key| plan.adopt.iter().any(|(adopted, _)| adopted == *key))
            .cloned()
            .collect();
        assert!(
            linked == plan.linked,
            "L35: all operation adopts wait for Apply"
        );
        for (key, receipt) in &plan.applying {
            if receipt.place || linked.contains(key) {
                continue;
            }
            let (pairs, rest) = receipt.states.as_chunks::<2>();
            assert!(
                plan.push.iter().any(|push| &push.key == key)
                    && !pairs.is_empty()
                    && rest.is_empty()
                    && pairs.iter().all(|pair| {
                        pair[0].0 != pair[1].0 && pair[0].1.is_some() && pair[0].1 == pair[1].1
                    }),
                "L35: a received receipt needs an adopt or a rename and push",
            );
        }
        let mut protected: BTreeSet<_> = device
            .local
            .list_prefix(".kalem/conflicts/")
            .iter()
            .filter_map(|path| device.local.get(path).map(B3::of))
            .collect();
        let mut carried = BTreeMap::new();
        for (op, ownership) in batch.ops.iter().zip(&plan.owners) {
            let add = |keys_at: &mut BTreeMap<String, BTreeSet<String>>, path: &str, key: &Key| {
                keys_at
                    .entry(path.to_owned())
                    .or_default()
                    .insert(key.as_str().to_owned());
            };
            let OpOwners::File(keys) = ownership else {
                let ApplyOp::Copy { bytes, .. } = op else {
                    panic!("L35: file op needs an owner")
                };
                assert!(
                    ownership.affected().next().is_some(),
                    "L35: copy needs an owner"
                );
                protected.insert(B3::of(bytes.bytes()));
                continue;
            };
            let (path, expected, written) = match op {
                ApplyOp::Rename { from, to, expect } => {
                    add(keys_at, from, &keys.owner);
                    add(keys_at, to, &keys.owner);
                    if let Some(displaced) = keys.displaced.as_ref() {
                        add(keys_at, from, displaced);
                    }
                    if let Some(before) = carried
                        .remove(from.as_str())
                        .or_else(|| device.local.get(from))
                        && B3::of(before) == *expect
                    {
                        carried.insert(to.as_str(), before);
                    }
                    continue;
                }
                ApplyOp::Remove { path, expect, .. } => (path, *expect, None),
                ApplyOp::Write {
                    path,
                    expect: Expect::Is(expect),
                    bytes,
                } => (path, *expect, Some(bytes.bytes())),
                ApplyOp::Write {
                    path,
                    expect: Expect::Absent,
                    ..
                } => {
                    add(keys_at, path, &keys.owner);
                    continue;
                }
                ApplyOp::Copy { .. } => panic!("L35: copy needs copy owners"),
            };
            add(keys_at, path, &keys.owner);
            if let Some(displaced) = keys.displaced.as_ref() {
                add(keys_at, path, displaced);
            }
            if protected.contains(&expected) || batch.first_sync_prior.contains_key(path) {
                continue;
            }
            let before = carried
                .get(path.as_str())
                .copied()
                .or_else(|| device.local.get(path));
            let Some(before) = before.filter(|bytes| B3::of(bytes) == expected) else {
                continue;
            };
            if written.is_some_and(|after| {
                after == before || id_value_swap(path, before, after).is_some()
            }) {
                continue;
            }
            let based = state.entries.get(&keys.owner).is_some_and(|entry| {
                matches!(entry.base, Base::Live { blake3, .. } if blake3 == expected
                    || blake3 == B3::of(&crate::plan::eol_to_lf(before))
                    || blake3 == B3::of(&crate::plan::eol_to_crlf(before))
                    || state.eol_forms.get(&blake3).is_some_and(|forms| forms.contains(&expected)))
            });
            let received = match remote.objects.get(&keys.owner) {
                Some(RemoteObject::File { meta, .. }) => {
                    meta.blake3 == expected
                        || meta.base.as_ref().is_some_and(|base| {
                            base.device == state.device
                                && self.prior_file_in_log(&keys.owner, base, expected)
                        })
                }
                Some(RemoteObject::Tomb { meta, .. }) if written.is_none() => meta
                    .base
                    .as_ref()
                    .is_some_and(|base| self.prior_file_in_log(&keys.owner, base, expected)),
                _ => false,
            };
            assert!(
                based || received,
                "L35: unprotected replacement seed={} op={} device={dev} path={} expected={} owner={}",
                self.seed,
                self.op,
                crate::sim::oracle::redact(path),
                expected.to_b64url(),
                keys.owner.as_str()
            );
        }
        plan.copied_pair_removes()
    }

    fn prior_file_in_log(&self, key: &Key, base: &Stamp, expected: B3) -> bool {
        self.write_log().iter().rev().any(|row| {
            row.key == *key
                && matches!(
                    crate::vault::open(&self.keys, &row.key, &row.bytes),
                    Ok(crate::vault::Opened::File(file))
                        if file.meta.stamp == *base && file.meta.blake3 == expected
                )
        })
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 485 lines and complexity 50"
    )]
    pub(super) fn run_staged(&mut self, dev: usize, step: Step) -> Option<Step> {
        let at = self.dev_at(dev);
        match step {
            Step::Io(Io::Local(op)) => {
                if matches!(op, LocalOp::Scan { .. }) {
                    self.devices[dev].counts.scans += 1;
                }
                let batch = match &op {
                    LocalOp::Apply(batch) => Some(batch.clone()),
                    _ => None,
                };
                let removing: BTreeMap<String, (BTreeSet<Marker>, Option<String>)> = match &batch {
                    Some(batch) => batch
                        .ops
                        .iter()
                        .filter_map(|op| match op {
                            crate::local::ApplyOp::Remove { path, .. } => {
                                let (markers, id) = self.devices[dev]
                                    .local
                                    .get(path)
                                    .map(|bytes| {
                                        (
                                            markers_of(bytes),
                                            sim_id_line(path, bytes)
                                                .map(|id| id.as_str().to_owned()),
                                        )
                                    })
                                    .unwrap_or_default();
                                Some((path.clone(), (markers, id)))
                            }
                            _ => None,
                        })
                        .collect(),
                    None => BTreeMap::new(),
                };
                let replacing: BTreeMap<String, (BTreeSet<Marker>, Option<String>)> = match &batch {
                    Some(batch) => batch
                        .ops
                        .iter()
                        .filter_map(|op| match op {
                            crate::local::ApplyOp::Remove { path, .. }
                            | crate::local::ApplyOp::Write {
                                path,
                                expect: crate::local::Expect::Is(_),
                                ..
                            } => Some((
                                path.clone(),
                                self.devices[dev]
                                    .local
                                    .get(path)
                                    .map(|bytes| {
                                        (
                                            markers_of(bytes),
                                            sim_id_line(path, bytes)
                                                .map(|id| id.as_str().to_owned()),
                                        )
                                    })
                                    .unwrap_or_default(),
                            )),
                            _ => None,
                        })
                        .collect(),
                    None => BTreeMap::new(),
                };
                let eol_forms: BTreeMap<String, [B3; 2]> = match &batch {
                    Some(batch) => batch
                        .ops
                        .iter()
                        .filter_map(|op| match op {
                            crate::local::ApplyOp::Remove { path, .. }
                            | crate::local::ApplyOp::Write {
                                path,
                                expect: crate::local::Expect::Is(_),
                                ..
                            } => self.devices[dev].local.get(path).map(|bytes| {
                                (
                                    path.clone(),
                                    [
                                        B3::of(&crate::plan::eol_to_lf(bytes)),
                                        B3::of(&crate::plan::eol_to_crlf(bytes)),
                                    ],
                                )
                            }),
                            _ => None,
                        })
                        .collect(),
                    None => BTreeMap::new(),
                };
                let sources: BTreeMap<String, (B3, Option<String>)> = match &batch {
                    Some(batch) => batch
                        .ops
                        .iter()
                        .filter_map(|op| match op {
                            crate::local::ApplyOp::Rename { from, .. } => {
                                self.devices[dev].local.get(from).map(|bytes| {
                                    (
                                        from.clone(),
                                        (
                                            B3::of(bytes),
                                            sim_id_line(from, bytes)
                                                .map(|id| id.as_str().to_owned()),
                                        ),
                                    )
                                })
                            }
                            _ => None,
                        })
                        .collect(),
                    None => BTreeMap::new(),
                };
                let swapping: BTreeMap<String, (String, String)> = match &batch {
                    Some(batch) => batch
                        .ops
                        .iter()
                        .filter_map(|op| match op {
                            crate::local::ApplyOp::Write {
                                path,
                                bytes,
                                expect: crate::local::Expect::Is(expect),
                                ..
                            } => self.devices[dev]
                                .local
                                .get(path)
                                .filter(|before| B3::of(before) == *expect)
                                .and_then(|before| {
                                    id_value_swap(path, before, bytes.bytes())
                                        .map(|swap| (path.clone(), swap))
                                }),
                            _ => None,
                        })
                        .collect(),
                    None => BTreeMap::new(),
                };
                let entries: BTreeMap<String, (String, u64, String)> = match &batch {
                    Some(_) => self.devices[dev]
                        .engine
                        .state()
                        .entries
                        .iter()
                        .map(|(key, entry)| {
                            (
                                entry.path.clone(),
                                (
                                    key.as_str().to_owned(),
                                    entry.stamp.counter,
                                    entry.stamp.device.as_str().to_owned(),
                                ),
                            )
                        })
                        .collect(),
                    None => BTreeMap::new(),
                };
                let mut keys_at: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
                let mut stamps: BTreeMap<String, (u64, String)> = BTreeMap::new();
                let paired_removes = if let Some(batch) = &batch {
                    let state = self.devices[dev].engine.state();
                    for (key, entry) in &state.entries {
                        keys_at
                            .entry(entry.path.clone())
                            .or_default()
                            .insert(key.as_str().to_owned());
                        stamps.insert(
                            key.as_str().to_owned(),
                            (entry.stamp.counter, entry.stamp.device.as_str().to_owned()),
                        );
                    }
                    self.apply_evidence(dev, batch, &mut keys_at)
                } else {
                    BTreeSet::new()
                };
                let reply = self.devices[dev].local.exec(&op);
                match &reply {
                    Ok(LocalReply::Scanned(view)) => {
                        let files: BTreeSet<String> = view.files.keys().cloned().collect();
                        for adopted in self.devices[dev].local.take_adoptions() {
                            self.adoptions.push(AdoptionSeen {
                                op: self.op,
                                dev,
                                path: adopted.path,
                                before: adopted.before,
                            });
                        }
                        self.record_deferrals(dev, &files, view.complete);
                        self.scans.push(ScanSeen {
                            op: self.op,
                            dev,
                            at: self.now,
                            files,
                            complete: view.complete,
                        });
                    }
                    Ok(LocalReply::Applied(outcomes)) => {
                        self.devices[dev].counts.first_sync_protection_refused += outcomes
                            .iter()
                            .filter(|outcome| {
                                matches!(
                                    outcome,
                                    crate::local::Outcome::Failed(
                                        crate::local::LocalFail::Protection
                                    )
                                )
                            })
                            .count();
                        let batch = batch.expect("an apply batch ran");
                        for op in &batch.ops {
                            if let crate::local::ApplyOp::Copy { secs, .. } = op {
                                self.clock_copy(dev, *secs);
                            }
                        }
                        let mut seen = BatchSeen {
                            op: self.op,
                            dev,
                            at: self.now,
                            copies: Vec::new(),
                            renames: Vec::new(),
                            failed_renames: Vec::new(),
                            removes: Vec::new(),
                            paired_removes,
                            writes: Vec::new(),
                            order: Vec::new(),
                            entries,
                            keys_at,
                            stamps,
                            sources,
                            stales: 0,
                            copied: Vec::new(),
                            dropped: Vec::new(),
                            eol_forms: BTreeMap::new(),
                            id_swaps: Vec::new(),
                        };
                        for op in &batch.ops {
                            match op {
                                crate::local::ApplyOp::Copy {
                                    original, bytes, ..
                                } => {
                                    seen.copies
                                        .push((original.clone(), markers_of(bytes.bytes())));
                                    seen.copied.push(B3::of(bytes.bytes()));
                                    seen.order.push('C');
                                }
                                crate::local::ApplyOp::Rename { from, to, .. } => {
                                    seen.renames.push((from.clone(), to.clone()));
                                    seen.order.push('R');
                                }
                                crate::local::ApplyOp::Remove { path, proof, .. } => {
                                    let (markers, id) =
                                        removing.get(path).cloned().unwrap_or_default();
                                    seen.removes.push((
                                        path.clone(),
                                        markers,
                                        id,
                                        proof.key().as_str().to_owned(),
                                    ));
                                    seen.order.push('D');
                                }
                                crate::local::ApplyOp::Write { path, bytes, .. } => {
                                    let id = sim_id_line(path, bytes.bytes())
                                        .map(|id| id.as_str().to_owned());
                                    seen.writes.push((path.clone(), B3::of(bytes.bytes()), id));
                                    seen.order.push('W');
                                }
                            }
                        }
                        for outcome in outcomes {
                            if matches!(outcome, crate::local::Outcome::Stale(_)) {
                                seen.stales += 1;
                            }
                        }
                        let op_owners: Vec<Option<String>> = self.devices[dev]
                            .engine
                            .active_apply()
                            .map(|(plan, _)| {
                                plan.owners
                                    .iter()
                                    .map(|ownership| match ownership {
                                        crate::plan::types::OpOwners::File(keys) => {
                                            Some(keys.owner.as_str().to_owned())
                                        }
                                        crate::plan::types::OpOwners::Copy(_) => None,
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        for (idx, (op, outcome)) in batch.ops.iter().zip(outcomes).enumerate() {
                            if matches!(outcome, crate::local::Outcome::Failed(_))
                                && let crate::local::ApplyOp::Rename { from, to, .. } = op
                                && let Some(owner) = op_owners.get(idx).and_then(Clone::clone)
                            {
                                seen.failed_renames.push((from.clone(), to.clone(), owner));
                            }
                            if !matches!(outcome, crate::local::Outcome::Done(_)) {
                                continue;
                            }
                            let (path, hash) = match op {
                                crate::local::ApplyOp::Remove { path, expect, .. }
                                | crate::local::ApplyOp::Write {
                                    path,
                                    expect: crate::local::Expect::Is(expect),
                                    ..
                                } => (path, *expect),
                                _ => continue,
                            };
                            let (markers, id) = replacing.get(path).cloned().unwrap_or_default();
                            seen.dropped.push((path.clone(), hash, markers, id));
                            if let Some(forms) = eol_forms.get(path) {
                                seen.eol_forms.insert(hash, *forms);
                            }
                            if matches!(op, crate::local::ApplyOp::Write { .. })
                                && let Some((from, to)) = swapping.get(path)
                            {
                                seen.id_swaps.push((path.clone(), from.clone(), to.clone()));
                            }
                        }
                        self.batches.push(seen);
                    }
                    Ok(LocalReply::FirstSyncStaged(true)) => {
                        self.devices[dev].counts.first_sync_staged += 1;
                    }
                    _ => {}
                }
                self.devices[dev]
                    .engine
                    .finish(at, crate::engine::Done::Local(reply));
                self.observe_read_path_pending(dev);
                None
            }
            Step::Io(Io::Remote(op)) => {
                let put_body = match &op {
                    RemoteOp::HistoryAppend { .. } => {
                        assert!(
                            self.history_proof.is_some(),
                            "History sends only in the HistoryProof mix"
                        );
                        None
                    }
                    RemoteOp::Put { key, body, .. }
                    | RemoteOp::HistoryBlobCreate { key, body, .. } => {
                        self.devices[dev].counts.puts += 1;
                        Some((key.clone(), body.bytes().to_vec()))
                    }
                    RemoteOp::Get { .. } => {
                        self.devices[dev].counts.gets += 1;
                        None
                    }
                    RemoteOp::List { .. } | RemoteOp::Changes { .. } => {
                        self.devices[dev].counts.lists += 1;
                        None
                    }
                    RemoteOp::UploadCreate { .. }
                    | RemoteOp::UploadPart { .. }
                    | RemoteOp::UploadComplete { .. }
                    | RemoteOp::UploadAbort { .. } => {
                        self.devices[dev].counts.uploads += 1;
                        None
                    }
                    RemoteOp::GetRange { .. } => {
                        self.devices[dev].counts.ranges += 1;
                        None
                    }
                };
                let lane = op.lane();
                let request_key = op.sim_request_key();
                self.observe_read_path_send(dev, &op);
                if self.devices[dev].engine.history_authority_held()
                    && let RemoteOp::Put { key, .. } | RemoteOp::UploadCreate { key, .. } = &op
                    && key.as_str().starts_with("f/")
                {
                    self.held_f_puts.push((dev, key.as_str().to_owned()));
                }
                self.check_hosted_reserve(dev, &op);
                if self.hosted_gov.is_some() {
                    self.remote.begin_budget_request(self.now, at);
                }
                self.history_proof_before(dev, &op);
                let response = match self.clock_pause_reply(&op) {
                    Some(paused) => paused,
                    None => self.exec_read_path(dev, &op),
                };
                let at = self.history_proof_delay(dev).unwrap_or(at);
                self.clock_reply(dev, &op, at, &response);
                self.history_proof_after(dev, &op, &response.result);
                self.observe_hosted_response(dev, &op, &response);
                let result = &response.result;
                let reply_evidence = self.read_path_reply(dev, &op, result);
                if let (RemoteOp::Get { key }, Ok(Reply::Object { body, .. })) = (&op, result)
                    && key.as_str().starts_with("h/")
                {
                    self.history_coverage.observe_segment(key, body.bytes());
                }
                match result {
                    Ok(Reply::Listed { items, .. }) => {
                        for item in items {
                            self.sighted[dev].insert(item.key.as_str().to_owned());
                        }
                    }
                    Ok(Reply::Changes { items, .. }) => {
                        for item in items {
                            if let Change::Now(listed) = item {
                                self.sighted[dev].insert(listed.key.as_str().to_owned());
                            }
                        }
                    }
                    Ok(Reply::Object { .. }) | Ok(Reply::Range { .. }) => {
                        if let Some(key) = &request_key {
                            self.sighted[dev].insert(key.clone());
                        }
                    }
                    _ => {}
                }
                self.requests.push(RequestSeen {
                    op: self.op,
                    dev,
                    at: self.now,
                    lane,
                    key: request_key.clone(),
                    listing: matches!(op, RemoteOp::List { .. } | RemoteOp::Changes { .. }),
                    lost: matches!(result, Err(Fault::Lost)),
                });
                if let Err(Fault::NoResend { status, max }) = result {
                    self.refusals.push(RefusalSeen {
                        op: self.op,
                        dev,
                        lane,
                        key: request_key,
                        status: *status,
                        max: *max,
                    });
                }
                if let Some((key, bytes)) = put_body {
                    let stored = matches!(result, Ok(Reply::Stored { .. }));
                    let lost = matches!(result, Err(Fault::Lost));
                    let (opened, markers) = self.open_put(&key, &bytes);
                    let sighted = self.sighted[dev].clone();
                    self.sighted[dev].insert(key.as_str().to_owned());
                    let history_witness = self.history_coverage.witness(dev, &key);
                    self.puts.push(PutSeen {
                        op: self.op,
                        at: self.now,
                        dev,
                        key,
                        sealed_len: bytes.len(),
                        sealed_hash: B3::of(&bytes),
                        opened,
                        markers,
                        stored,
                        lost,
                        sighted,
                        history_witness,
                    });
                }
                let next = self.rng.next_u64();
                let mut rng = {
                    let mut state = next;
                    move || {
                        state ^= state << 13;
                        state ^= state >> 7;
                        state ^= state << 17;
                        state
                    }
                };
                if let Ok(reply) = result {
                    self.observe_hosted_first_sync(dev, reply);
                }
                let expired = matches!(result, Err(Fault::CursorExpired));
                let allowance = self
                    .hosted_gov
                    .as_ref()
                    .map_or(0, |_| self.gov_for(dev).day_allowance(at));
                let judged = self.devices[dev].engine.judge_remote(response);
                let account_stamp = judged.account_stamp();
                self.gov_mut_for(dev)
                    .report_judged(at, &op, &judged, &mut rng);
                if let RemoteOp::Put { key, .. } = &op
                    && self
                        .floor_on_put_reply
                        .as_ref()
                        .is_some_and(|(writer, target, _)| *writer == dev && target == key)
                {
                    let (_, key, stamp) = self.floor_on_put_reply.take().unwrap();
                    self.devices[dev].engine.sim_observe_live(&key, &stamp);
                }
                let landed = self.devices[dev].engine.finish_judged(at, judged);
                self.history_proof_landed(landed);
                if self.hosted_gov.is_none() {
                    self.observe_read_path_reply(dev, landed, reply_evidence);
                    if self.devices[dev].engine.take_bulk_grant() {
                        self.gov_mut_for(dev).add_day_allowance(at, 0);
                    }
                } else {
                    let granted = self.devices[dev].engine.take_bulk_grant();
                    if granted {
                        self.gov_mut_for(dev).add_day_allowance(at, 0);
                    }
                    self.observe_hosted_relist(dev, expired, granted, allowance);
                    self.observe_read_path_reply(dev, landed, reply_evidence);
                }
                if self.devices[dev].engine.take_quota_delete() {
                    self.gov_mut_for(dev).note_quota_delete(at, account_stamp);
                }
                None
            }
            Step::Persist { state, floor } => {
                self.observe_read_path_persist(dev, &state);
                self.history_proof_persist(dev, &state);
                self.devices[dev].counts.persists += 1;
                self.devices[dev].saved = (state, floor);
                self.devices[dev]
                    .engine
                    .finish(at, crate::engine::Done::Persisted(Ok(())));
                None
            }
            terminal @ (Step::Ask(_) | Step::Wait(_)) => {
                self.observe_read_path_wait(dev, &terminal);
                Some(terminal)
            }
        }
    }

    fn open_put(&self, key: &Key, bytes: &[u8]) -> (PutOpened, BTreeSet<Marker>) {
        if key.as_str().starts_with("b/") {
            match crate::vault::open_blob(&self.keys, key, bytes) {
                Ok(opened) => (
                    PutOpened::Blob {
                        size: opened.meta.size,
                    },
                    markers_of(&opened.content),
                ),
                Err(_) => (PutOpened::Blob { size: 0 }, BTreeSet::new()),
            }
        } else {
            match crate::vault::open(&self.keys, key, bytes) {
                Ok(crate::vault::Opened::File(file)) => {
                    let markers = markers_of(&file.content);
                    let id_line = sim_id_line(&file.meta.path, &file.content)
                        .map(|id| id.as_str().to_owned());
                    (
                        PutOpened::File {
                            path: file.meta.path.clone(),
                            stamp: file.meta.stamp.clone(),
                            base: file.meta.base.clone(),
                            blake3: file.meta.blake3,
                            ident: file.meta.ident.clone(),
                            id_line,
                            blob: file.meta.blob.as_ref().map(|blob| blob.id.clone()),
                        },
                        markers,
                    )
                }
                Ok(crate::vault::Opened::Tomb(tomb)) => (
                    PutOpened::Tomb {
                        path: tomb.path.clone(),
                        stamp: tomb.stamp.clone(),
                        base: tomb.base.clone(),
                        ident: tomb.ident.clone(),
                    },
                    BTreeSet::new(),
                ),
                Err(_) => (PutOpened::Unopenable, BTreeSet::new()),
            }
        }
    }

    pub fn drive(&mut self, dev: usize) -> Step {
        if !self.awake(dev) {
            return Step::Wait(None);
        }
        self.begin_read_path_drive(dev);
        for _ in 0..2000 {
            if let Some(terminal) = self.step(dev) {
                return terminal;
            }
        }
        self.observe_read_path_bound(dev);
        DRIVE_BOUND_HITS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let at = self.dev_at(dev);
        self.devices[dev].engine.abort_round();
        Step::Wait(self.devices[dev].engine.wake(at, self.gov_for(dev)))
    }

    pub(super) fn ping_pass(&mut self) -> bool {
        if !self.hosted || self.drop_ping {
            self.pinged_len = self.remote.write_log().len();
            return false;
        }
        if self.remote.write_log().len() != self.pinged_len {
            self.pinged_len = self.remote.write_log().len();
            if self.pings.on_commit(self.at()) {
                for dev in 0..self.devices.len() {
                    if self.devices[dev].joined && self.awake(dev) {
                        let at = self.dev_at(dev);
                        self.devices[dev].engine.event(at, Event::RemoteMoved);
                    }
                }
                return true;
            }
        }
        false
    }

    pub fn pass(&mut self) -> Vec<(usize, Ask)> {
        for dev in 0..self.devices.len() {
            if self.devices[dev].joined {
                self.poll(dev);
            }
        }
        let mut asks = Vec::new();
        for dev in 0..self.devices.len() {
            if self.devices[dev].joined
                && let Step::Ask(ask) = self.drive(dev)
            {
                asks.push((dev, ask));
            }
        }
        self.ping_pass();
        asks
    }

    pub fn settle(&mut self) {
        for _ in 0..8 {
            let mut quiet = true;
            for dev in 0..self.devices.len() {
                if !self.devices[dev].joined {
                    continue;
                }
                self.poll(dev);
                if !matches!(self.drive(dev), Step::Wait(_) | Step::Ask(_)) {
                    quiet = false;
                }
            }
            if self.ping_pass() {
                quiet = false;
            }
            if quiet {
                return;
            }
        }
    }
}
