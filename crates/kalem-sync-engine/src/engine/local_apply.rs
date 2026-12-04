use super::*;

impl Engine {
    pub(super) fn poll_local(&mut self, now: Millis, gov: &Governor) -> Step {
        if !self.view_ready {
            self.stage = Stage::Fetch;
            return self.poll(now, gov, &mut || 0);
        }
        self.poll_local_scan(now)
    }

    pub(super) fn poll_local_scan(&mut self, now: Millis) -> Step {
        if !self.scanned {
            self.sched.scan_started(now);
            self.scan_change_epoch = self.change_epoch;
            let opaque = self.scan_opaque();
            self.outstanding = Some(Outstanding::Scan);
            return Step::Io(Io::Local(LocalOp::Scan {
                scope: Scope::All,
                opaque,
            }));
        }
        let view = self.local_view.as_ref().expect("scanned");
        let mut paths: Vec<String> = view.files.keys().cloned().collect();
        paths.sort();
        self.outstanding = Some(Outstanding::ReadAll);
        Step::Io(Io::Local(LocalOp::Read(paths)))
    }

    pub(super) fn poll_execute(&mut self, now: Millis, gov: &Governor) -> Step {
        let Some(plan) = self.plan.clone() else {
            self.stage = Stage::Idle;
            return Step::Wait(self.next_wake(now, gov));
        };
        match self.sub {
            ExecSub::Pre => {
                if !plan.apply.ops.is_empty() && self.apply_invalidated_by_floor(&plan) {
                    return self.abort_apply_and_rescan(now, &plan);
                }
                if plan.applying.is_empty() && (!self.live_save_owed || plan.apply.ops.is_empty()) {
                    self.sub = ExecSub::Apply;
                    return self.poll_execute(now, gov);
                }
                self.sub = ExecSub::Apply;
                self.emit_persist(PersistSlot::Pre)
            }
            ExecSub::Apply => {
                if plan.apply.ops.is_empty() {
                    self.sub = ExecSub::Push;
                    return self.poll_execute(now, gov);
                }
                if self.apply_invalidated_by_floor(&plan) {
                    return self.abort_apply_and_rescan(now, &plan);
                }
                if self.live_save_owed {
                    return self.emit_persist(PersistSlot::Pre);
                }
                self.sub = ExecSub::Post;
                self.outstanding = Some(Outstanding::Apply);
                Step::Io(Io::Local(LocalOp::Apply(plan.apply.clone())))
            }
            ExecSub::Post => {
                self.sub = ExecSub::Push;
                if self.state_dirty {
                    return self.emit_persist(PersistSlot::Post);
                }
                self.poll_execute(now, gov)
            }
            ExecSub::Push => {
                if std::mem::take(&mut self.post_apply_scan) {
                    self.scanned = false;
                    self.local_bytes.clear();
                    self.local_ready = false;
                    self.stage = Stage::Local;
                    return self.poll_local_scan(now);
                }
                self.poll_push(now, gov)
            }
            ExecSub::End => {
                if self.state_dirty || self.live_save_owed {
                    return self.emit_persist(PersistSlot::End);
                }
                self.end_round(now);
                Step::Wait(self.next_wake(now, gov))
            }
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 163 lines"
    )]
    pub(super) fn complete_scan(&mut self, now: Millis, mut view: crate::local::LocalView) {
        self.scan_index = self.scan_index.saturating_add(1);
        let holder_map = plan::scope::holders(&view, &self.state, &self.keys);
        let entry_paths: BTreeSet<&str> = self
            .state
            .entries
            .values()
            .map(|e| e.path.as_str())
            .collect();
        let mut unknown: BTreeSet<String> = BTreeSet::new();
        for (path, entry) in &view.files {
            if plan::scope::is_non_holder(path, &entry.ident, &holder_map) {
                continue;
            }
            let is_unknown = entry.blake3.is_none()
                || matches!(entry.ident, crate::model::IdentOf::NoId)
                || matches!(
                    entry.ident,
                    crate::model::IdentOf::Unparseable { ident: None }
                );
            if is_unknown {
                unknown.insert(path.clone());
                self.unknown_seen
                    .entry(path.clone())
                    .or_insert(self.scan_index);
            }
        }
        self.unknown_seen.retain(|path, _| unknown.contains(path));
        self.opaque_next = unknown
            .iter()
            .filter(|path| !entry_paths.contains(path.as_str()))
            .cloned()
            .collect();
        if view.complete {
            let verdicts = plan::scope::judge(&view, &self.state);
            let mut absent: BTreeSet<Key> = BTreeSet::new();
            for key in self.state.entries.keys() {
                if plan::scope::local_for_key(
                    key,
                    &view,
                    &self.state,
                    &self.keys,
                    &holder_map,
                    &verdicts,
                )
                .is_none()
                {
                    absent.insert(key.clone());
                    if !self.vanish_seen.contains_key(key) {
                        self.vanish_seen.insert(key.clone(), self.scan_index);
                        let bare = self.state.entries.get(key).is_some_and(|entry| {
                            !view
                                .files
                                .keys()
                                .any(|at| plan::same_path(at, &entry.path, view.case_insensitive))
                        });
                        if bare {
                            self.vanish_bare.insert(key.clone());
                        }
                    }
                }
            }
            self.vanish_seen.retain(|key, _| absent.contains(key));
            let seen = &self.vanish_seen;
            self.vanish_bare.retain(|key| seen.contains_key(key));
            self.vacated_entries.retain(|key, path| {
                self.state.entries.get(key).is_some_and(|entry| {
                    entry.path == *path
                        && matches!(entry.base, Base::Live { .. })
                        && !view.files.iter().any(|(at, file)| {
                            matches!(&file.ident, crate::model::IdentOf::Id(id)
                                if Some(id) == entry.ident.as_ref())
                                && plan::same_path(at, path, view.case_insensitive)
                        })
                })
            });
            let new_vanish = absent.difference(&self.prev_absent).next().is_some();
            let new_unknown = unknown.difference(&self.prev_unknown).next().is_some();
            if new_vanish || new_unknown {
                self.sched.arm_new_candidate();
            }
            self.vanish_candidates = std::mem::replace(&mut self.prev_absent, absent);
            self.prev_unknown = unknown;
        } else {
            self.prev_absent.clear();
            self.vanish_candidates.clear();
        }
        let backdate = !self.scanned_once;
        self.scanned_once = true;
        let mut current: BTreeMap<String, (Option<B3>, String)> = BTreeMap::new();
        for (path, entry) in &view.files {
            current.insert(path.clone(), (entry.blake3, ident_tag(&entry.ident)));
        }
        let mut paths: BTreeSet<String> = self.prev_files.keys().cloned().collect();
        paths.extend(current.keys().cloned());
        for path in &paths {
            if self.prev_files.get(path) == current.get(path) {
                continue;
            }
            if let Some(by) = self.hook_events.get(path) {
                self.change_origins
                    .entry(path.clone())
                    .or_insert(SchedOrigin::from(*by));
            } else {
                let seen = if self.catch_up || !path.starts_with(".kalem/") {
                    SchedOrigin::Unknown
                } else {
                    SchedOrigin::Other
                };
                self.change_origins.insert(path.clone(), seen);
            }
            if self.sched.due_at(path).is_some() {
                continue;
            }
            let origin = match self.hook_events.get(path) {
                Some(Origin::Kalem) => SchedOrigin::Kalem,
                Some(Origin::Other) => SchedOrigin::Other,
                None if self.catch_up => SchedOrigin::Unknown,
                None if path.starts_with(".kalem/") => SchedOrigin::Other,
                None => SchedOrigin::Unknown,
            };
            let at = if backdate {
                Millis::from_u64(now.as_u64().saturating_sub(crate::sched::PUSH_IDLE_MS))
            } else {
                now
            };
            self.sched.note_change(at, path, origin);
        }
        self.prev_files = current;
        self.hook_events.clear();
        self.catch_up = self.sched.hook_died_since_scan();
        let mut remembered = self.state.adopted_reports.clone();
        for reported in &view.adopted {
            remembered.insert(reported.path.clone(), reported.clone());
        }
        if view.complete {
            remembered.retain(|path, reported| {
                let live_oid_at_path = self.state.entries.values().any(|entry| {
                    entry.ident.is_none()
                        && matches!(entry.base, Base::Live { .. })
                        && plan::same_path(path, &entry.path, view.case_insensitive)
                });
                live_oid_at_path
                    && view.files.get(path).is_some_and(|found| {
                        matches!(
                            &found.ident,
                            crate::model::IdentOf::Id(id)
                            | crate::model::IdentOf::Unparseable { ident: Some(id) }
                            if id.as_str() == reported.id
                        )
                    })
            });
        }
        if remembered != self.state.adopted_reports {
            self.state.adopted_reports = remembered;
            self.dirty();
        }
        view.adopted = self.state.adopted_reports.values().cloned().collect();
        self.mark_settled_at_rest(&view);
        self.unobserved_changes.retain(|path, change| {
            *change > self.scan_change_epoch || !Self::settled_at(&self.state, path, &view)
        });
        self.local_view = Some(view);
        self.scanned = true;
    }

    // adr:e4-l15-first-cover
    pub(super) fn mark_settled_at_rest(&mut self, view: &crate::local::LocalView) {
        if !self.bind.first_sync || self.first_done || !view.complete {
            return;
        }
        let unreadable = view.files.values().any(|found| {
            found.blake3.is_none() && !matches!(found.ident, crate::model::IdentOf::Out)
        });
        if unreadable {
            return;
        }
        let mut holders: BTreeMap<Key, Option<(&str, &crate::local::LocalEntry)>> = BTreeMap::new();
        for (path, found) in &view.files {
            holders
                .entry(self.keys.key_of(path, &found.ident))
                .and_modify(|holder| *holder = None)
                .or_insert(Some((path.as_str(), found)));
        }
        let mut covered = Vec::new();
        for (key, holder) in &holders {
            let Some((path, found)) = holder else {
                continue;
            };
            let Some(entry) = self.state.entries.get(key) else {
                continue;
            };
            let Base::Live { blake3, .. } = &entry.base else {
                continue;
            };
            if !plan::same_path(path, &entry.path, view.case_insensitive) {
                continue;
            }
            if found.blake3 != Some(*blake3) {
                continue;
            }
            covered.push(key.clone());
        }
        self.first_sync_settled.extend(covered);
    }

    pub(super) fn complete_read_all(&mut self, now: Millis, files: Vec<crate::local::ReadFile>) {
        let mut bytes = BTreeMap::new();
        for file in files {
            if let Some(content) = file.bytes {
                bytes.insert(file.path, content.bytes().to_vec());
            }
        }
        self.local_bytes = bytes;
        self.local_ready = true;
        self.clear_writer_moved_placements();
        if self.plan.is_none() {
            self.maybe_plan(now);
        } else {
            self.stage = Stage::Execute;
        }
    }

    fn clear_writer_moved_placements(&mut self) {
        let Some(view) = self.local_view.as_ref() else {
            return;
        };
        let moved: Vec<Key> = self
            .state
            .applying
            .iter()
            .filter(|(key, record)| {
                plan::applying::placement_cleared_by_writer(
                    record,
                    self.state.entries.get(*key),
                    view,
                    &self.local_bytes,
                    &self.eol_forms,
                )
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in moved {
            self.state.applying.remove(&key);
            self.dirty();
        }
    }

    pub(super) fn complete_read_push(&mut self, files: Vec<crate::local::ReadFile>) {
        let Some(sending) = self.sending.as_mut() else {
            return;
        };
        let found = files.iter().find(|file| file.path == sending.local_path);
        match found.and_then(|file| file.bytes.as_ref().map(|body| body.bytes().to_vec())) {
            Some(bytes) => {
                if let Some(forms) = plan::eol_forms_of(&bytes) {
                    self.eol_forms.insert(B3::of(&bytes), forms);
                }
                sending.bytes = bytes;
                sending.read = true;
            }
            None => {
                self.sending = None;
            }
        }
    }

    pub(super) fn complete_apply_error(&mut self) {
        if let Some(plan) = &self.plan {
            let mut unprotected = BTreeSet::new();
            for (op, owners) in plan.apply.ops.iter().zip(&plan.owners) {
                if let ApplyOp::Copy { original, .. } = op {
                    unprotected.extend(owners.affected());
                    self.push_suppressed_epoch
                        .insert(original.clone(), self.change_epoch);
                }
            }
            self.queue.retain(|push| {
                if unprotected.contains(&push.key) {
                    self.push_suppressed_epoch
                        .insert(push.path.clone(), self.change_epoch);
                    false
                } else {
                    true
                }
            });
        }
        self.notice(RoundKind::ApplyFailedRetry, "an apply failed, retrying it");
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 221 lines and complexity 43"
    )]
    pub(super) fn complete_apply(&mut self, now: Millis, outcomes: Vec<crate::local::Outcome>) {
        let Some(plan) = self.plan.clone() else {
            return;
        };
        let mut stash_in: BTreeMap<String, String> = BTreeMap::new();
        let mut stash_out_done: BTreeSet<String> = BTreeSet::new();
        for (op, outcome) in plan.apply.ops.iter().zip(outcomes.iter()) {
            if let ApplyOp::Rename { from, to, .. } = op {
                let done = matches!(outcome, crate::local::Outcome::Done(_));
                if plan::batch::is_stash_path(to) && done {
                    stash_in.insert(to.clone(), from.clone());
                }
                if plan::batch::is_stash_path(from) && done {
                    stash_out_done.insert(from.clone());
                }
            }
        }
        let mut stranded: Vec<(String, String)> = Vec::new();
        for (stash, victim) in &stash_in {
            if !stash_out_done.contains(stash) {
                stranded.push((stash.clone(), victim.clone()));
            }
        }
        let stash_home: BTreeSet<String> = stranded
            .iter()
            .flat_map(|(stash, victim)| [stash.clone(), victim.clone()])
            .collect();
        let cycle =
            plan.apply.ops.iter().any(
                |op| matches!(op, ApplyOp::Rename { to, .. } if plan::batch::is_stash_path(to)),
            );
        let case_insensitive = self
            .local_view
            .as_ref()
            .is_some_and(|view| view.case_insensitive);
        let mut failed: BTreeSet<Key> = BTreeSet::new();
        let mut failed_vacates: BTreeSet<String> = BTreeSet::new();
        let mut failed_places: BTreeSet<String> = BTreeSet::new();
        let mut stale_keys: BTreeSet<Key> = BTreeSet::new();
        let mut ran = BTreeSet::new();
        let mut copy_failed = BTreeSet::new();
        let mut uncertain_local = false;
        let mut completed = false;
        let reported_len = outcomes.len();
        let outcomes = outcomes
            .iter()
            .chain(std::iter::repeat(&crate::local::Outcome::Stale(None)));
        for (idx, ((op, owners), outcome)) in plan
            .apply
            .ops
            .iter()
            .zip(&plan.owners)
            .zip(outcomes)
            .enumerate()
        {
            let touches_live_file = !matches!(op, ApplyOp::Copy { .. });
            if matches!(outcome, crate::local::Outcome::Done(_)) {
                completed = true;
                let dependent_send = matches!(op, ApplyOp::Write { .. })
                    && self
                        .queue
                        .iter()
                        .any(|push| owners.affected().any(|key| key == &push.key));
                self.post_apply_scan |= dependent_send;
            } else {
                uncertain_local |= touches_live_file;
            }
            let paths: Vec<String> = match op {
                ApplyOp::Write { path, .. } | ApplyOp::Remove { path, .. } => vec![path.clone()],
                ApplyOp::Rename { from, to, .. } => vec![from.clone(), to.clone()],
                ApplyOp::Copy { original, .. } => {
                    if !matches!(outcome, crate::local::Outcome::Done(_)) {
                        copy_failed.extend(owners.affected().cloned());
                        vec![original.clone()]
                    } else {
                        Vec::new()
                    }
                }
            };
            match outcome {
                crate::local::Outcome::Done(_) => {
                    self.first_round_progress |= !paths.is_empty();
                    for path in &paths {
                        self.sched.note_done(path);
                    }
                    ran.extend(owners.affected().cloned());
                    match op {
                        ApplyOp::Rename { from, to, .. } => {
                            self.blocked_sources.remove(from);
                            if let Some(view) = self.local_view.as_mut()
                                && let Some(file) = view.files.remove(from)
                            {
                                if !plan::same_path(from, to, view.case_insensitive)
                                    && let crate::model::IdentOf::Id(id) = &file.ident
                                {
                                    for (key, entry) in &self.state.entries {
                                        if matches!(entry.base, Base::Live { .. })
                                            && entry.ident.as_ref().is_some_and(|old| old != id)
                                            && plan::same_path(
                                                &entry.path,
                                                from,
                                                view.case_insensitive,
                                            )
                                        {
                                            self.vacated_entries
                                                .insert(key.clone(), entry.path.clone());
                                        }
                                    }
                                }
                                view.files.insert(to.clone(), file);
                            }
                        }
                        ApplyOp::Remove { path, .. } => {
                            if let Some(view) = self.local_view.as_mut() {
                                view.files.remove(path);
                            }
                        }
                        _ => {}
                    }
                }
                crate::local::Outcome::Stale(_) => {
                    let blocked = idx < reported_len
                        && op_dependent_stale(
                            op,
                            case_insensitive,
                            &failed_vacates,
                            &failed_places,
                        );
                    if blocked {
                        record_failed_op(
                            op,
                            case_insensitive,
                            &mut failed_vacates,
                            &mut failed_places,
                        );
                        for key in owners.affected().cloned() {
                            self.failed_keys
                                .entry(key.clone())
                                .or_default()
                                .extend(paths.iter().cloned());
                            failed.insert(key);
                        }
                        self.queue
                            .retain(|push| !paths.iter().any(|path| path == &push.path));
                    } else {
                        for path in &paths {
                            if self.sched.note_stale(path) {
                                self.notice(
                                    RoundKind::FileStaleRescan,
                                    "a file went stale twice, rescanning",
                                );
                            }
                        }
                        for key in owners.affected().cloned() {
                            failed.insert(key.clone());
                            stale_keys.insert(key);
                        }
                    }
                }
                crate::local::Outcome::Failed(fail) => {
                    record_failed_op(
                        op,
                        case_insensitive,
                        &mut failed_vacates,
                        &mut failed_places,
                    );
                    let parked_paths: Vec<String> = paths
                        .iter()
                        .filter(|path| !stash_home.contains(*path))
                        .cloned()
                        .collect();
                    for path in &parked_paths {
                        self.apply_failed_cooldown
                            .insert(path.clone(), (now.as_u64(), *fail));
                        self.sched.note_done(path);
                    }
                    if cycle
                        && matches!(fail, crate::local::LocalFail::Locked)
                        && let ApplyOp::Rename { from, .. } = op
                        && !plan::batch::is_stash_path(from)
                    {
                        self.blocked_sources.insert(from.clone());
                    }
                    self.notice(RoundKind::FailedApply, FAILED_APPLY);
                    for key in owners.affected().cloned() {
                        self.failed_keys
                            .entry(key.clone())
                            .or_default()
                            .extend(paths.iter().cloned());
                        failed.insert(key);
                    }
                    for key in self.keys_at_paths(&paths) {
                        self.failed_keys
                            .entry(key)
                            .or_default()
                            .extend(paths.iter().cloned());
                    }
                    self.queue
                        .retain(|push| !paths.iter().any(|path| path == &push.path));
                }
            }
        }
        self.queue.retain(|push| !copy_failed.contains(&push.key));
        self.post_apply_scan |= uncertain_local && !self.queue.is_empty();
        if !stranded.is_empty() {
            self.unstash_owed = true;
        }
        let mut below_floor_rejected = false;
        for (key, entry) in &plan.adopt {
            if failed.contains(key) {
                continue;
            }
            if self.state.history.below_floor(key, &entry.stamp) {
                #[cfg(any(test, feature = "sim"))]
                {
                    self.recheck_adopt_rejects += 1;
                }
                failed.insert(key.clone());
                below_floor_rejected = true;
                self.record_owed_pending(key, &entry.version);
                continue;
            }
            self.absorb(&entry.stamp);
            self.retire_placement_on_adopt(key, entry, case_insensitive);
            self.put_entry(now, key, entry.clone());
            self.state.pending.remove(key);
            self.clear_doubt(key);
            self.note_key_landed(key);
            self.dirty();
        }
        for (key, record) in &plan.applying {
            if failed.contains(key) {
                if stale_keys.contains(key) || ran.contains(key) {
                    self.state.applying.insert(key.clone(), record.clone());
                    self.dirty();
                } else {
                    self.state.applying.remove(key);
                    self.dirty();
                }
                continue;
            }
            if record.place {
                self.state.applying.insert(key.clone(), record.clone());
            } else {
                self.state.applying.remove(key);
            }
            self.dirty();
        }
        if below_floor_rejected {
            self.rescan_after_rejected_confirm();
            return;
        }
        self.post_apply_scan |= completed && self.state_dirty;
    }

    pub(super) fn apply_invalidated_by_floor(&self, plan: &Plan) -> bool {
        if plan.adopt.iter().any(|(key, entry)| {
            plan.linked.contains(key) && self.state.history.below_floor(key, &entry.stamp)
        }) {
            return true;
        }
        if plan.applying.iter().any(|(key, record)| {
            !record.place && self.state.history.below_floor(key, &record.stamp)
        }) {
            return true;
        }
        for (op, owners) in plan.apply.ops.iter().zip(&plan.owners) {
            if matches!(op, ApplyOp::Rename { from, .. } if plan::batch::is_stash_path(from)) {
                continue;
            }
            let invalid = match owners {
                plan::types::OpOwners::File(keys) => std::iter::once(&keys.planner)
                    .chain(keys.affected())
                    .any(|key| {
                        self.remote_view
                            .objects
                            .get(key)
                            .is_some_and(|obj| plan::verify::below_floor(key, &self.state, obj))
                    }),
                plan::types::OpOwners::Copy(keys) => keys.iter().any(|key| {
                    self.remote_view.objects.get(key).is_some_and(|obj| {
                        let preserves_rollback =
                            matches!(
                                op,
                                ApplyOp::Copy {
                                    origin: crate::local::CopyOrigin::OtherPreserved,
                                    ..
                                }
                            ) && plan::verify::known_copy_rollback(key, &self.state, obj);
                        !preserves_rollback && plan::verify::below_floor(key, &self.state, obj)
                    })
                }),
            };
            if invalid {
                return true;
            }
        }
        false
    }

    pub(super) fn abort_apply_and_rescan(&mut self, now: Millis, plan: &Plan) -> Step {
        #[cfg(any(test, feature = "sim"))]
        {
            self.recheck_apply_aborts += 1;
        }
        for (key, entry) in &plan.adopt {
            if plan.linked.contains(key) {
                self.record_owed_pending(key, &entry.version);
            }
        }
        for (key, record) in &plan.applying {
            if !record.place {
                self.record_owed_pending(key, &record.version);
            }
            if self.state.applying.get(key) == Some(record) {
                self.state.applying.remove(key);
                self.dirty();
            }
        }
        let mut owner_versions: Vec<(Key, Version)> = Vec::new();
        for owners in &plan.owners {
            let mut push_key = |key: &Key| {
                if let Some(obj) = self.remote_view.objects.get(key) {
                    owner_versions.push((key.clone(), obj.version().clone()));
                }
            };
            match owners {
                plan::types::OpOwners::File(keys) => {
                    push_key(&keys.planner);
                    push_key(&keys.owner);
                    if let Some(displaced) = &keys.displaced {
                        push_key(displaced);
                    }
                }
                plan::types::OpOwners::Copy(keys) => {
                    for key in keys {
                        push_key(key);
                    }
                }
            }
        }
        for (key, version) in owner_versions {
            self.record_owed_pending(&key, &version);
        }
        self.rescan_for_replan(now)
    }

    pub(super) fn retire_placement_on_adopt(
        &mut self,
        key: &Key,
        entry: &Entry,
        case_insensitive: bool,
    ) {
        if let Some(record) = self.state.applying.get(key)
            && record.place
            && if entry.stamp.device == self.state.device {
                plan::applying::placement_confirmed(record, entry, case_insensitive)
            } else {
                record.version != entry.version
            }
        {
            self.state.applying.remove(key);
        }
    }

    pub(super) fn record_owed_pending(&mut self, key: &Key, version: &Version) {
        if version.as_str().is_empty() {
            return;
        }
        if self
            .state
            .entries
            .get(key)
            .is_some_and(|entry| &entry.version == version)
        {
            return;
        }
        if self.state.parked.contains_key(&(key.clone(), Lane::Reads))
            || self.blob_parked(key, version)
        {
            return;
        }
        if self
            .state
            .pending
            .get(key)
            .is_none_or(|pending| &pending.version != version)
        {
            self.state.pending.insert(
                key.clone(),
                Pending {
                    version: version.clone(),
                    hold: None,
                },
            );
            self.dirty();
        }
    }

    pub(super) fn rescan_for_replan(&mut self, now: Millis) -> Step {
        self.plan = None;
        self.queue.clear();
        self.cycle_probe = None;
        self.cycle_staged.clear();
        self.cycle_held.clear();
        self.post_apply_scan = false;
        self.sub = ExecSub::Pre;
        self.scanned = false;
        self.local_bytes.clear();
        self.local_ready = false;
        self.stage = Stage::Local;
        self.date_doubts();
        self.date_collisions();
        if self.live_save_owed || self.state_dirty {
            return self.emit_persist(PersistSlot::Park);
        }
        self.poll_local_scan(now)
    }

    pub(super) fn rescan_after_rejected_confirm(&mut self) {
        if self.stage != Stage::Execute {
            return;
        }
        self.plan = None;
        self.queue.clear();
        self.cycle_probe = None;
        self.cycle_staged.clear();
        self.cycle_held.clear();
        self.post_apply_scan = false;
        self.sub = ExecSub::Pre;
        self.scanned = false;
        self.local_bytes.clear();
        self.local_ready = false;
        self.stage = Stage::Local;
        self.date_doubts();
        self.date_collisions();
        if self.live_save_owed || self.state_dirty {
            self.owe_park_persist();
        }
    }

    pub(super) fn keys_at_paths(&self, paths: &[String]) -> Vec<Key> {
        let mut out: Vec<Key> = Vec::new();
        for (key, entry) in &self.state.entries {
            if matches!(entry.base, Base::Live { .. })
                && paths.contains(&entry.path)
                && !out.contains(key)
            {
                out.push(key.clone());
            }
        }
        if let Some(view) = self.local_view.as_ref() {
            for path in paths {
                if let Some(found) = view.files.get(path) {
                    let key = self.keys.key_of(path, &found.ident);
                    if !out.contains(&key) {
                        out.push(key);
                    }
                }
            }
        }
        out
    }

    pub(super) fn based_eol_forms(&self) -> BTreeMap<B3, [B3; 2]> {
        self.state
            .entries
            .values()
            .filter_map(|entry| match entry.base {
                Base::Live { blake3, .. } => {
                    self.eol_forms.get(&blake3).map(|forms| (blake3, *forms))
                }
                Base::Tomb => None,
            })
            .collect()
    }

    pub(super) fn refresh_eol_forms(&mut self, local: &LocalView) {
        let mut next: BTreeMap<B3, [B3; 2]> = BTreeMap::new();
        for (path, bytes) in &self.local_bytes {
            if let Some(hash) = local.files.get(path).and_then(|file| file.blake3)
                && let Some(forms) = self.eol_forms.get(&hash)
            {
                next.insert(hash, *forms);
                continue;
            }
            if let Some(forms) = plan::eol_forms_of(bytes) {
                next.insert(B3::of(bytes), forms);
            }
        }
        for object in self.remote_view.objects.values() {
            if let RemoteObject::File { meta, content, .. } = object {
                if let Some(forms) = self.eol_forms.get(&meta.blake3) {
                    next.insert(meta.blake3, *forms);
                    continue;
                }
                if let Some(forms) = plan::eol_forms_of(content) {
                    next.insert(B3::of(content), forms);
                }
            }
        }
        for entry in self.state.entries.values() {
            if let Base::Live { blake3, .. } = entry.base
                && let Some(forms) = self.eol_forms.get(&blake3)
            {
                next.entry(blake3).or_insert(*forms);
            }
        }
        self.eol_forms = next;
    }
}

fn apply_path_key(path: &str, case_insensitive: bool) -> String {
    if case_insensitive {
        crate::crypto::unicode::fold_path(path)
    } else {
        path.to_owned()
    }
}

fn op_dependent_stale(
    op: &ApplyOp,
    case_insensitive: bool,
    failed_vacates: &BTreeSet<String>,
    failed_places: &BTreeSet<String>,
) -> bool {
    match op {
        ApplyOp::Write {
            path,
            expect: crate::local::Expect::Absent,
            ..
        } => failed_vacates.contains(&apply_path_key(path, case_insensitive)),
        ApplyOp::Write {
            path,
            expect: crate::local::Expect::Is(_),
            ..
        }
        | ApplyOp::Remove { path, .. } => {
            failed_places.contains(&apply_path_key(path, case_insensitive))
        }
        ApplyOp::Rename { from, .. } => {
            failed_places.contains(&apply_path_key(from, case_insensitive))
        }
        ApplyOp::Copy { .. } => false,
    }
}

fn record_failed_op(
    op: &ApplyOp,
    case_insensitive: bool,
    failed_vacates: &mut BTreeSet<String>,
    failed_places: &mut BTreeSet<String>,
) {
    match op {
        ApplyOp::Rename { from, to, .. } => {
            failed_vacates.insert(apply_path_key(from, case_insensitive));
            failed_places.insert(apply_path_key(to, case_insensitive));
        }
        ApplyOp::Remove { path, .. } => {
            failed_vacates.insert(apply_path_key(path, case_insensitive));
        }
        ApplyOp::Write { path, .. } => {
            failed_places.insert(apply_path_key(path, case_insensitive));
        }
        ApplyOp::Copy { .. } => {}
    }
}
