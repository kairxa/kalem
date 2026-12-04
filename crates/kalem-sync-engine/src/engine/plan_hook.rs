mod first_sync;

use super::*;
use crate::local::Expect;
use crate::plan::types::OpOwners;

impl Engine {
    // adr:e4-l15-first-cover
    #[allow(
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 221 lines"
    )]
    pub(super) fn maybe_plan(&mut self, now: Millis) {
        let (Some(local), ready) = (self.local_view.clone(), self.view_ready) else {
            return;
        };
        if !ready || !self.local_ready {
            return;
        }
        let history_held = self.history_plan_blocked();
        if !history_held {
            for path in self.sched.due_paths(now) {
                self.sched.evaluate(&path);
            }
            self.repeating = self.sched.held_paths();
        }
        let first_sync = self.bind.first_sync && !self.first_done;
        let cover = first_sync
            && self.first_choice.is_none()
            && !matches!(self.state.pause, Some(Pause::FirstSync { .. }));
        self.refresh_eol_forms(&local);
        let mut ctx = PlanCtx {
            now: Millis::from_u64(self.fetch_start),
            collisions: self.collisions.clone(),
            scan_index: self.scan_index,
            unknown_seen: self.unknown_seen.clone(),
            vanish_seen: self.vanish_seen.clone(),
            vanish_bare: self.vanish_bare.clone(),
            vacated_entries: self.vacated_entries.clone(),
            eol_forms: self.eol_forms.clone(),
            vanish_candidates: self.vanish_candidates.clone(),
            repeating: self.repeating.clone(),
            resend: self
                .resend_info
                .as_ref()
                .map(|info| info.descriptor.clone()),
            replanned_412: self.replanned_412.clone(),
            remote_project_id: self.bind.remote_project_id.clone(),
            first_sync,
            first_sync_settled: if cover {
                self.first_sync_settled.clone()
            } else {
                BTreeSet::new()
            },
            secs: self.calendar.wall_at(now).unix_secs(),
            doubts: self.doubts.clone(),
            stale_doubts: self.stale_doubts.clone(),
            missing_seen: self.missing_seen.clone(),
            opaque_seen: self.opaque_seen.clone(),
            bulk_approved: self.bulk_approved.clone(),
            bulk_keep: self.state.bulk_keep.clone(),
            first_answer: self.first_choice,
            missing_reupload: self.missing_reupload.clone(),
            older_consent: self
                .older_consent
                .keys()
                .filter(|key| self.has_valid_older_consent(key))
                .cloned()
                .collect(),
            rollback_reread_confirmed: self.rollback_reread_confirmed.clone(),
            origins: self.change_origins.clone(),
            apply_failed_cooldown: self.apply_failed_cooldown.keys().cloned().collect(),
            blocked_sources: self.blocked_sources.clone(),
            require_base: self.relying_on_damage_exception(),
        };
        self.opaque_seen = std::mem::take(&mut self.opaque_next);
        let mut plan = plan::plan(
            &self.state,
            &local,
            &self.remote_view,
            &self.keys,
            &self.cfg,
            &ctx,
            &self.local_bytes,
        );
        if history_held {
            self.post_plan(now, plan, &local);
            return;
        }
        if first_sync
            && (self.first_sync_has_unopened_key()
                || (self.first_choice.is_none()
                    && !local.complete
                    && (matches!(plan.ask, Some(Ask::FirstSync { .. }))
                        || matches!(self.state.pause, Some(Pause::FirstSync { .. })))))
        {
            self.asked = None;
            self.pending_ask = None;
            plan.ask = None;
            plan.pause = None;
            plan.apply.ops.clear();
            plan.owners.clear();
            plan.linked.clear();
            plan.apply.checkpoint = false;
            plan.applying.clear();
            plan.push.clear();
            plan.adopt.clear();
            self.post_plan(now, plan, &local);
            return;
        }
        if first_sync && self.first_choice.is_some() {
            let comparison_unread = self.state.first_sync.as_ref().is_some_and(|decision| {
                decision.compared.iter().any(|row| {
                    Key::parse(&row.remote_key).is_some_and(|key| {
                        self.unfetched.contains(&key)
                            || matches!(
                                self.remote_view.objects.get(&key),
                                Some(RemoteObject::Unknown { .. })
                            )
                    })
                })
            });
            let Some(compared) = plan.first_sync_set.as_ref().filter(|_| !comparison_unread) else {
                plan.apply.ops.clear();
                plan.owners.clear();
                plan.linked.clear();
                plan.apply.first_sync_prior.clear();
                plan.apply.checkpoint = false;
                plan.applying.clear();
                plan.push.clear();
                plan.adopt.clear();
                self.post_plan(now, plan, &local);
                return;
            };
            let matches = self.state.first_sync.as_ref().is_some_and(|previous| {
                compared
                    .iter()
                    .all(|row| self.first_sync_row_matches(&previous.compared, row))
            });
            if !matches {
                self.first_choice = None;
                self.state.first_sync = None;
                self.dirty();
                self.owe_park_persist();
                ctx.first_answer = None;
                plan = plan::plan(
                    &self.state,
                    &local,
                    &self.remote_view,
                    &self.keys,
                    &self.cfg,
                    &ctx,
                    &self.local_bytes,
                );
            }
        }
        if first_sync && self.first_choice == Some(FirstSyncAnswer::UseThis) {
            self.resume_first_sync_replacements(&mut plan, &local);
        }
        if first_sync {
            self.clear_resolved_first_sync_pause(&plan, &local);
        }
        if first_sync && self.first_sync_quiet(&plan) {
            #[cfg(test)]
            self.log_settled_ended(&ctx, &local);
            self.first_done = true;
            if self.state.provisional {
                self.state.provisional = false;
                self.dirty();
                self.owe_park_persist();
            }
            if let Some(decision) = self.state.first_sync.take() {
                for row in &decision.compared {
                    if !decision.replacements.contains_key(&row.remote_key) {
                        continue;
                    }
                    let (Some(local_key), Some(remote_key), Some(hash)) = (
                        Key::parse(&row.local_key),
                        Key::parse(&row.remote_key),
                        row.local_hash.as_deref().and_then(B3::parse_b64url),
                    ) else {
                        continue;
                    };
                    let vault_hash = match self.remote_view.objects.get(&local_key) {
                        Some(RemoteObject::File { meta, .. }) => Some(meta.blake3),
                        Some(RemoteObject::Same { version }) => self
                            .state
                            .entries
                            .get(&local_key)
                            .filter(|entry| &entry.version == version)
                            .and_then(|entry| match entry.base {
                                Base::Live { blake3, .. } => Some(blake3),
                                Base::Tomb => None,
                            }),
                        _ => None,
                    };
                    if vault_hash == Some(hash) {
                        self.state.first_sync_cleanup.insert((remote_key, hash));
                    }
                }
                self.dirty();
                self.owe_park_persist();
            }
            self.clear_first_sync_pause();
            if !self.round_fetched {
                self.fetch_forced = true;
            }
            ctx.first_sync = false;
            let plan = plan::plan(
                &self.state,
                &local,
                &self.remote_view,
                &self.keys,
                &self.cfg,
                &ctx,
                &self.local_bytes,
            );
            self.post_plan(now, plan, &local);
            return;
        }
        if first_sync && !ctx.first_sync_settled.is_empty() {
            ctx.first_sync_settled.clear();
            plan = plan::plan(
                &self.state,
                &local,
                &self.remote_view,
                &self.keys,
                &self.cfg,
                &ctx,
                &self.local_bytes,
            );
        }
        self.post_plan(now, plan, &local);
    }

    #[cfg(test)]
    pub(super) fn log_settled_ended(&mut self, ctx: &PlanCtx, local: &crate::local::LocalView) {
        let keys: Vec<Key> = ctx
            .first_sync_settled
            .iter()
            .filter(|key| {
                self.state.entries.get(*key).is_some_and(|entry| {
                    matches!(entry.base, Base::Live { .. })
                        && plan::first_sync_reopens(key, entry, local, &self.keys)
                })
            })
            .cloned()
            .collect();
        self.settled_ended.extend(keys);
    }

    // adr:e4-l15-first-cover
    pub(super) fn first_sync_quiet(&self, plan: &Plan) -> bool {
        if self.first_sync_has_unopened_key() {
            return false;
        }
        if self.first_choice.is_none() && plan.ask.is_some() {
            return false;
        }
        if !plan.apply.ops.is_empty() || !plan.push.is_empty() {
            return false;
        }
        if self.first_choice.is_some()
            && plan.notices.iter().any(|notice| {
                notice.kind == plan::KeyKind::UnreadableFile
                    && notice.key.as_ref().is_some_and(|key| {
                        self.state.first_sync.as_ref().is_some_and(|decision| {
                            decision
                                .compared
                                .iter()
                                .any(|row| row.remote_key == key.as_str())
                        })
                    })
            })
        {
            return false;
        }
        if let Some(choice) = self.first_choice
            && plan.first_sync_set.as_ref().is_some_and(|rows| {
                rows.iter().any(|row| {
                    (choice != FirstSyncAnswer::KeepBoth
                        || row.tomb
                        || row.local_key == row.remote_key)
                        && [&row.local_path, &row.remote_path].into_iter().any(|path| {
                            matches!(
                                self.apply_failed_cooldown.get(path),
                                Some((_, crate::local::LocalFail::Protection))
                            )
                        })
                })
            })
        {
            return false;
        }
        plan.adopt.iter().all(|(key, entry)| {
            self.state.entries.get(key).is_some_and(|at| {
                let Entry {
                    path,
                    version,
                    stamp,
                    base,
                    ident,
                    sealed_size: _,
                } = entry;
                at.path == *path
                    && at.version == *version
                    && at.stamp == *stamp
                    && at.base == *base
                    && at.ident == *ident
            })
        })
    }

    pub(super) fn plan_key_notices(notices: &[plan::Notice]) -> Vec<plan::Notice> {
        let mut seen = BTreeSet::new();
        notices
            .iter()
            .filter(|notice| notice.key.is_some())
            .filter(|notice| seen.insert((notice.key.clone(), notice.text.clone())))
            .cloned()
            .collect()
    }

    fn guarded_install_open(&self) -> bool {
        self.bind.first_sync
            && !self.first_done
            && (self.state.provisional || self.guarded_offer)
            && self.state.pause.is_none()
    }

    fn strip_guarded_install(&self, plan: &mut Plan, local: &LocalView) {
        let allowed_owner = |op: &ApplyOp, owners: &OpOwners| {
            let (
                ApplyOp::Write {
                    expect: Expect::Absent,
                    ..
                },
                OpOwners::File(keys),
            ) = (op, owners)
            else {
                return None;
            };
            let key = &keys.owner;
            (keys.displaced.is_none()
                && keys.planner == *key
                && !self.state.entries.contains_key(key)
                && matches!(
                    self.remote_view.objects.get(key),
                    Some(RemoteObject::File { .. })
                ))
            .then(|| key.clone())
        };
        let ops = std::mem::take(&mut plan.apply.ops);
        let owners = std::mem::take(&mut plan.owners);
        let dropped: BTreeSet<_> = ops
            .iter()
            .zip(&owners)
            .filter(|(op, owners)| allowed_owner(op, owners).is_none())
            .flat_map(|(_, owners)| owners.affected().cloned())
            .collect();
        let mut kept = BTreeSet::new();
        for (op, owners) in ops.into_iter().zip(owners) {
            if let Some(key) = allowed_owner(&op, &owners)
                && !dropped.contains(&key)
            {
                kept.insert(key);
                plan.apply.ops.push(op);
                plan.owners.push(owners);
            }
        }
        plan.adopt
            .retain(|(key, _)| !plan.linked.contains(key) || kept.contains(key));
        plan.linked.retain(|key| kept.contains(key));
        let receipts = plan.applying.len();
        plan.applying.retain(|(key, _)| kept.contains(key));
        if plan.applying.len() != receipts {
            let mut after = self.state.clone();
            after.applying.extend(plan.applying.iter().cloned());
            plan.opaque_after = plan::opaque::opaque_for(&after, &self.keys, Some(local));
            plan.apply.opaque = plan.opaque_after.clone();
        }
        plan.apply.checkpoint = !plan.apply.ops.is_empty();
        plan.apply.first_sync_prior.clear();
        plan.push.clear();
        plan.ask = None;
        plan.pause = None;
        plan.first_sync_set = None;
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 254 lines and complexity 42"
    )]
    pub(super) fn post_plan(
        &mut self,
        now: Millis,
        mut plan: Plan,
        local: &crate::local::LocalView,
    ) {
        let history_held = self.history_plan_blocked();
        let history_pending_can_settle = self.has_history_heads() || self.history_plan_deferred();
        plan.push.retain(|push| {
            if self.push_needs_older_consent(push) {
                plan.hold.push((push.key.clone(), plan::Hold::Deferred));
                plan.notices.push(plan::Notice::new(
                    Some(push.key.clone()),
                    plan::KeyKind::OlderCopy,
                    "only an older copy is left".to_owned(),
                ));
                return false;
            }
            if history_held {
                plan.notices.push(plan::Notice::new(
                    Some(push.key.clone()),
                    plan::KeyKind::HistoryWait,
                    "the local change is waiting for History coverage".to_owned(),
                ));
            }
            true
        });
        self.key_notices = Self::plan_key_notices(&plan.notices);
        for (key, entry) in &plan.adopt {
            if plan.linked.contains(key) {
                continue;
            }
            if self.state.history.below_floor(key, &entry.stamp) {
                #[cfg(any(test, feature = "sim"))]
                {
                    self.recheck_adopt_rejects += 1;
                }
                self.record_owed_pending(key, &entry.version);
                continue;
            }
            self.absorb(&entry.stamp);
            self.retire_placement_on_adopt(key, entry, local.case_insensitive);
            if self
                .state
                .applying
                .get(key)
                .is_some_and(|record| !record.place)
            {
                self.state.applying.remove(key);
            }
            self.put_entry(now, key, entry.clone());
            self.clear_confirmed_salvage(key, &entry.stamp);
            self.state.pending.remove(key);
            self.clear_doubt(key);
            self.note_key_landed(key);
            self.dirty();
        }
        self.publish_plan_pending(&plan);
        let stale: Vec<Key> = self
            .state
            .pending
            .iter()
            .filter(|(key, pending)| {
                let Some(entry) = self.state.entries.get(*key) else {
                    return history_pending_can_settle
                        && pending.hold.is_none()
                        && self.entryless_pending_settled(key, &pending.version, &plan);
                };
                entry.version == pending.version
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in stale {
            self.state.pending.remove(&key);
            self.dirty();
        }
        self.recompute_hidden_rows();
        if history_held {
            self.defer_history_plan();
            if !self.history_authority_held() || !self.guarded_install_open() {
                self.plan = Some(plan);
                self.queue.clear();
                self.sub = ExecSub::End;
                self.stage = Stage::Execute;
                return;
            }
            if !self.state.provisional {
                self.state.provisional = true;
                self.dirty();
            }
            self.strip_guarded_install(&mut plan, local);
        } else {
            self.finish_history_release();
        }
        self.first_sync_paths = if plan
            .first_sync_set
            .as_ref()
            .is_some_and(|rows| rows.iter().all(|row| row.local_hash.is_some()))
        {
            plan.first_sync_paths.clone()
        } else {
            Vec::new()
        };
        if matches!(plan.ask, Some(Ask::FirstSync { .. }))
            && let Some(compared) = &plan.first_sync_set
            && self.state.first_sync.as_ref().is_none_or(|previous| {
                previous.compared.len() != compared.len()
                    || compared.iter().any(|row| {
                        !previous.compared.contains(row)
                            && !previous.compared.iter().any(|old| old.same_comparison(row))
                    })
            })
        {
            self.state.first_sync = Some(crate::state::FirstSyncDecision {
                compared: compared.clone(),
                answer: None,
                replacements: BTreeMap::new(),
            });
            self.asked = None;
            self.dirty();
            self.owe_park_persist();
        }
        self.opaque_after = plan.opaque_after.clone();
        for key in plan::opaque::placed_into_scope(
            &self.state,
            &plan.apply.ops,
            &plan.owners,
            self.cfg.scope,
        ) {
            if self.state.opaque_hold.insert(key) {
                self.dirty();
            }
        }
        self.cycle_probe = None;
        self.cycle_staged.clear();
        let fresh = plan.applying.iter().map(|(key, _)| key.clone()).collect();
        for key in plan::applying::obsolete(&self.state, &fresh, local.case_insensitive) {
            self.state.applying.remove(&key);
            self.dirty();
        }
        if let Some(pause) = &plan.pause
            && self.state.pause.as_ref() != Some(pause)
        {
            if matches!(pause, Pause::BulkDelete { .. }) {
                self.asked = None;
            }
            self.state.pause = Some(pause.clone());
            self.dirty();
            self.owe_park_persist();
        }
        if let Some(Ask::RemoteMissing { key }) = &plan.ask
            && self.state.remote_missing.insert(key.clone())
        {
            self.dirty();
            self.owe_park_persist();
        }
        if matches!(&self.asked, Some(Ask::RemoteMissing { key }) if !self.state.remote_missing.contains(key))
        {
            self.asked = None;
        }
        if matches!(&self.asked, Some(Ask::OlderCopy { .. }))
            && plan.ask.as_ref() != self.asked.as_ref()
        {
            self.asked = None;
        }
        if let Some(ask) = &plan.ask {
            let dismissed = matches!(ask, Ask::RemoteMissing { key } if self.dismissed_missing.contains(key))
                || matches!(ask, Ask::OlderCopy { key, .. } if self.is_older_dismissed(key));
            if dismissed {
                self.asked = Some(ask.clone());
            } else if self.asked.as_ref() != Some(ask) {
                self.asked = Some(ask.clone());
                self.pending_ask = Some(ask.clone());
            }
        }
        let gated = matches!(
            self.state.pause,
            Some(Pause::BulkDelete { .. } | Pause::FirstSync { .. } | Pause::DifferentBook)
        ) || matches!(
            plan.pause,
            Some(Pause::BulkDelete { .. } | Pause::FirstSync { .. } | Pause::DifferentBook)
        );
        for path in self.sched.due_paths(now) {
            if plan.push.iter().any(|push| {
                if push.path == path {
                    return true;
                }
                self.local_view
                    .as_ref()
                    .and_then(|view| {
                        let holder_map = plan::scope::holders(view, &self.state, &self.keys);
                        let verdicts = plan::scope::judge(view, &self.state);
                        plan::scope::local_for_key(
                            &push.key,
                            view,
                            &self.state,
                            &self.keys,
                            &holder_map,
                            &verdicts,
                        )
                    })
                    .as_deref()
                    == Some(path.as_str())
            }) {
                continue;
            }
            if Self::settled_at(&self.state, &path, local) {
                self.note_settled(&path);
                continue;
            }
            if gated || self.sched.is_held(&path) {
                continue;
            }
            if self
                .resend
                .as_ref()
                .is_some_and(|resend| resend.local_path == path)
            {
                continue;
            }
            if self.vanish_pending(&path, local) && !self.vanish_held(&path, local, &plan) {
                continue;
            }
            self.push_suppressed_epoch.insert(path, self.change_epoch);
        }
        self.post_apply_scan = false;
        if gated {
            self.plan = Some(plan);
            self.queue.clear();
            self.sub = ExecSub::End;
            self.stage = Stage::Execute;
            return;
        }
        for (key, record) in &plan.applying {
            self.state.applying.insert(key.clone(), record.clone());
            self.dirty();
        }
        self.queue = plan.push.iter().cloned().collect();
        self.sub = ExecSub::Pre;
        self.stage = Stage::Execute;
        self.plan = Some(plan);
    }

    fn publish_plan_pending(&mut self, plan: &Plan) {
        for (key, pending) in &plan.pending {
            match self.remote_view.objects.get(key) {
                Some(RemoteObject::Unknown { .. }) => continue,
                Some(RemoteObject::Same { version })
                    if version == &pending.version
                        && self
                            .state
                            .entries
                            .get(key)
                            .is_some_and(|entry| &entry.version != version) =>
                {
                    continue;
                }
                _ => {}
            }
            if self
                .state
                .entries
                .get(key)
                .is_some_and(|entry| entry.version == pending.version)
            {
                continue;
            }
            if self.state.parked.contains_key(&(key.clone(), Lane::Reads)) {
                continue;
            }
            if self.blob_parked(key, &pending.version) {
                continue;
            }
            if self.unfetched.contains(key) {
                self.state.pending.insert(
                    key.clone(),
                    Pending {
                        version: pending.version.clone(),
                        hold: None,
                    },
                );
                self.dirty();
                continue;
            }
            if self.state.pending.get(key) != Some(pending) {
                self.state.pending.insert(key.clone(), pending.clone());
                self.dirty();
            }
        }
    }

    fn entryless_pending_settled(&self, key: &Key, version: &Version, plan: &Plan) -> bool {
        let Some(object) = self.remote_view.objects.get(key) else {
            return false;
        };
        self.caps.needs_write_epoch
            && (!self.bind.first_sync || self.first_done)
            && object.version() == version
            && matches!(
                self.index.get(&(key.clone(), version.as_str().to_owned())),
                Some(RemoteObject::File { .. } | RemoteObject::Tomb { .. })
            )
            && !self.unfetched.contains(key)
            && plan.ask.is_none()
            && plan.pause.is_none()
            && !plan.pending.iter().any(|(named, _)| named == key)
            && !plan.adopt.iter().any(|(named, _)| named == key)
            && !plan.applying.iter().any(|(named, _)| named == key)
            && !plan.hold.iter().any(|(named, _)| named == key)
            && !plan.push.iter().any(|push| &push.key == key)
    }

    pub(super) fn vanish_pending(&self, path: &str, local: &crate::local::LocalView) -> bool {
        let holder_map = plan::scope::holders(local, &self.state, &self.keys);
        let verdicts = plan::scope::judge(local, &self.state);
        self.state.entries.iter().any(|(key, entry)| {
            entry.path == *path
                && matches!(entry.base, Base::Live { .. })
                && self.remote_view.objects.contains_key(key)
                && plan::scope::local_for_key(
                    key,
                    local,
                    &self.state,
                    &self.keys,
                    &holder_map,
                    &verdicts,
                )
                .is_none()
        })
    }

    pub(super) fn vanish_held(
        &self,
        path: &str,
        local: &crate::local::LocalView,
        plan: &Plan,
    ) -> bool {
        let holder_map = plan::scope::holders(local, &self.state, &self.keys);
        let verdicts = plan::scope::judge(local, &self.state);
        self.state.entries.iter().any(|(key, entry)| {
            entry.path == *path
                && matches!(entry.base, Base::Live { .. })
                && plan::scope::local_for_key(
                    key,
                    local,
                    &self.state,
                    &self.keys,
                    &holder_map,
                    &verdicts,
                )
                .is_none()
                && (matches!(
                    self.remote_view.objects.get(key),
                    Some(RemoteObject::Unknown { .. })
                ) || plan.notices.iter().any(|notice| {
                    notice.key.as_ref() == Some(key)
                        && notice.kind == plan::KeyKind::RenameWaitsHeld
                }) || plan.hold.iter().any(|(held, cause)| {
                    held == key
                        && matches!(
                            *cause,
                            Hold::Unparseable | Hold::Unopenable | Hold::NeedsUpdate
                        )
                }))
        })
    }

    pub(super) fn note_confirmed(&mut self, path: &str, observed_change: u64) {
        if self
            .unobserved_changes
            .get(path)
            .is_some_and(|&change| change <= observed_change)
        {
            self.unobserved_changes.remove(path);
        }
        if self.changed_after(path, observed_change) {
            return;
        }
        self.path_changes.remove(path);
        self.sched.note_confirmed(path);
        self.change_origins.remove(path);
    }

    pub(super) fn note_settled(&mut self, path: &str) {
        if let Some(change) = self.path_changes.remove(path)
            && change > self.scan_change_epoch
        {
            self.unobserved_changes.insert(path.to_owned(), change);
        }
        self.sched.note_settled(path);
        self.change_origins.remove(path);
    }

    fn changed_after(&self, path: &str, observed_change: u64) -> bool {
        self.path_changes
            .get(path)
            .is_some_and(|&change| change > observed_change)
    }

    pub(super) fn settled_at(
        state: &SyncState,
        path: &str,
        local: &crate::local::LocalView,
    ) -> bool {
        let found = local.files.get(path);
        let entry = state.entries.values().find(|entry| entry.path == *path);
        match (entry, found) {
            (Some(entry), Some(found)) => match &entry.base {
                Base::Live { blake3, .. } => found.blake3 == Some(*blake3),
                Base::Tomb => false,
            },
            (Some(entry), None) => local.complete && matches!(entry.base, Base::Tomb),
            (None, None) => local.complete,
            (None, Some(_)) => false,
        }
    }
}
