use super::*;

#[allow(clippy::too_many_arguments)]
#[must_use]
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 827 lines and complexity 82"
)]
pub fn plan(
    state: &SyncState,
    local: &LocalView,
    remote: &RemoteView,
    vault: &VaultKeys,
    config: &Config,
    ctx: &PlanCtx,
    local_bytes: &BTreeMap<String, Vec<u8>>,
) -> Plan {
    let opaque = opaque::opaque_for(state, vault, Some(local));
    if first::is_different_book(
        local.project_id.as_deref(),
        ctx.remote_project_id.as_deref(),
    ) {
        let mut empty = Plan::empty(opaque);
        empty.pause = Some(Pause::DifferentBook);
        empty.notices.push(Notice::new(
            None,
            KeyKind::DifferentBook,
            "this is a different book".to_owned(),
        ));
        return empty;
    }
    if ctx.first_sync {
        return plan_first_sync(state, local, remote, vault, config, ctx, local_bytes);
    }
    let verdicts = scope::judge(local, state);
    let holder_map = scope::holders(local, state, vault);
    let mut frozen: BTreeSet<Key> = BTreeSet::new();
    for (path, verdict) in &verdicts {
        if matches!(
            verdict,
            scope::ScopeVerdict::UnsafeName | scope::ScopeVerdict::Shadowed
        ) && let Some(found) = local.files.get(path)
        {
            frozen.insert(vault.key_of(path, &found.ident));
        }
    }
    let mut layout_objects: BTreeMap<Key, LayoutObject> = BTreeMap::new();
    for (key, object) in &remote.objects {
        if r1_gate(key, state, object, vault, config, false).is_some() {
            continue;
        }
        if is_doubt(key, state, remote, ctx.require_base, local.case_insensitive) {
            if let Some(entry) = state.entries.get(key) {
                layout_objects.insert(
                    key.clone(),
                    LayoutObject {
                        path: entry.path.clone(),
                        ident: entry.ident.clone(),
                        children: Vec::new(),
                    },
                );
            }
            continue;
        }
        if let RemoteObject::File { meta, content, .. } = object {
            let children = if is_folder_file(&meta.path) && meta.path.starts_with("trash/") {
                layout::folder_children(content)
            } else {
                Vec::new()
            };
            layout_objects.insert(
                key.clone(),
                LayoutObject {
                    path: meta.path.clone(),
                    ident: meta.ident.clone(),
                    children,
                },
            );
        }
        if matches!(object, RemoteObject::Same { .. })
            && let Some(entry) = state.entries.get(key)
            && matches!(entry.base, Base::Live { .. })
        {
            layout_objects.insert(
                key.clone(),
                LayoutObject {
                    path: entry.path.clone(),
                    ident: entry.ident.clone(),
                    children: Vec::new(),
                },
            );
        }
    }
    let placed = layout::layout(&layout_objects);
    let found = collisions(&layout_objects);
    let mut graced: BTreeSet<Key> = BTreeSet::new();
    for id in &found {
        let t0 = ctx.collisions.get(id);
        let settled_now = t0.is_some_and(|seen| settled(*seen, ctx.now));
        if settled_now {
            continue;
        }
        let fold = id
            .strip_prefix("f:")
            .or_else(|| id.strip_prefix("d:"))
            .unwrap_or(id);
        for (key, object) in &layout_objects {
            if id.starts_with("f:") && fold_path(&object.path) == *fold {
                graced.insert(key.clone());
            }
            if id.starts_with("d:") {
                let dirs = object.path.split('/').collect::<Vec<_>>();
                let mut prefix = String::new();
                for (index, segment) in dirs.iter().enumerate() {
                    if index + 1 >= dirs.len() {
                        break;
                    }
                    if prefix.is_empty() {
                        prefix.push_str(&fold_path(segment));
                    } else {
                        prefix.push('/');
                        prefix.push_str(&fold_path(segment));
                    }
                    if prefix == *fold {
                        graced.insert(key.clone());
                        break;
                    }
                }
            }
        }
        let _ = (file_collision(""), dir_collision(""));
    }
    let entry_paths: BTreeSet<String> = state.entries.values().map(|e| e.path.clone()).collect();
    let mut remote_paths: BTreeMap<Key, String> = BTreeMap::new();
    for (key, object) in &remote.objects {
        if verify::below_floor(key, state, object) {
            continue;
        }
        match object {
            RemoteObject::File { meta, .. } => {
                remote_paths.insert(key.clone(), meta.path.clone());
            }
            RemoteObject::Tomb { meta, .. } => {
                remote_paths.insert(key.clone(), meta.path.clone());
            }
            _ => {}
        }
    }
    let taken: BTreeSet<String> = local.files.keys().map(|p| fold_path(p)).collect();
    let (unstashed, kept_stashes) = batch::plan_unstash(local, state, &remote_paths, &taken);
    let mut keys: BTreeSet<Key> = BTreeSet::new();
    keys.extend(state.entries.keys().cloned());
    keys.extend(remote.objects.keys().cloned());
    for (path, found) in &local.files {
        if verdicts.get(path) == Some(&scope::ScopeVerdict::Shadowed) {
            keys.insert(vault.key_of(path, &found.ident));
            continue;
        }
        if scope::is_non_holder(path, &found.ident, &holder_map)
            || scope::is_exile(path, local, state, vault)
        {
            continue;
        }
        if matches!(
            found.ident,
            IdentOf::NoId | IdentOf::Unparseable { ident: None }
        ) && state.entries.iter().any(|(key, entry)| {
            same_path(&entry.path, path, local.case_insensitive)
                && matches!(entry.base, Base::Live { .. })
                && entry.ident.as_ref().is_some_and(|ident| {
                    vault.key_of(&entry.path, &IdentOf::Id(ident.clone())) == *key
                })
        }) {
            continue;
        }
        keys.insert(vault.key_of(path, &found.ident));
    }
    let mut copies: Vec<ApplyOp> = Vec::new();
    let mut renames: Vec<(OpKeys, String, String, B3)> = Vec::new();
    let mut removes: Vec<ApplyOp> = Vec::new();
    let mut writes: Vec<(OpKeys, String, Body, Expect)> = Vec::new();
    let mut pushes: Vec<Push> = Vec::new();
    let mut adopts: Vec<(Key, Entry)> = Vec::new();
    let mut pendings: Vec<(Key, Pending)> = Vec::new();
    let mut holds: Vec<(Key, Hold)> = Vec::new();
    let mut notices: Vec<Notice> = Vec::new();
    let mut ask: Option<Ask> = None;
    let mut key_change_old: BTreeSet<Key> = BTreeSet::new();
    let mut opaque_gain_old: BTreeSet<Key> = BTreeSet::new();
    let mut reid_drops: BTreeSet<Key> = BTreeSet::new();
    let mut remove_keys: BTreeMap<String, Key> = BTreeMap::new();
    let mut copy_keys: BTreeMap<String, BTreeSet<Key>> = BTreeMap::new();
    for key in &keys {
        if graced.contains(key) {
            let is_loser = placed.get(key).is_some_and(|p| p.kind != PlaceKind::Keep);
            if is_loser {
                holds.push((key.clone(), Hold::Unplaced));
                if let Some(object) = remote.objects.get(key) {
                    pendings.push((
                        key.clone(),
                        Pending {
                            version: object.version().clone(),
                            hold: None,
                        },
                    ));
                }
                continue;
            }
        }
        let decision = plan_key(
            key,
            state,
            local,
            remote,
            vault,
            config,
            ctx,
            local_bytes,
            &holder_map,
            &verdicts,
            &entry_paths,
            &placed,
            &layout_objects,
            &frozen,
        );
        for op in &decision.removes {
            if let ApplyOp::Remove { path, .. } = op {
                remove_keys.insert(path.clone(), key.clone());
            }
        }
        for op in &decision.copies {
            if let ApplyOp::Copy { original, .. } = op {
                copy_keys
                    .entry(original.clone())
                    .or_default()
                    .insert(key.clone());
            }
        }
        copies.extend(decision.copies);
        renames.extend(
            decision
                .renames
                .into_iter()
                .map(|(key, from, to, expect)| (OpKeys::single(&key), from, to, expect)),
        );
        removes.extend(decision.removes);
        writes.extend(
            decision
                .writes
                .into_iter()
                .map(|(key, path, body, expect)| {
                    let mut keys = OpKeys::single(&key);
                    if matches!(expect, Expect::Is(_)) {
                        keys.displaced = decision.reid_drop.clone();
                    }
                    (keys, path, body, expect)
                }),
        );
        pushes.extend(decision.pushes);
        adopts.extend(decision.adopts);
        pendings.extend(decision.pendings);
        holds.extend(decision.holds);
        notices.extend(decision.notices);
        if decision.key_change {
            key_change_old.insert(key.clone());
        }
        if decision.opaque_gain {
            opaque_gain_old.insert(key.clone());
        }
        if let Some(drop) = decision.reid_drop {
            reid_drops.insert(drop);
        }
        if decision.ask.is_some() && ask.is_none() {
            ask = decision.ask;
        }
    }
    pushes.retain(|push| !reid_drops.contains(&push.key));
    for (key, hold) in &holds {
        if *hold == Hold::Unparseable && !adopts.iter().any(|(adopted, _)| adopted == key) {
            name_wait(&mut pendings, state, remote, key, PendingHold::Unparseable);
        }
    }
    for key in kept_stashes {
        notices.push(Notice::new(
            Some(key),
            KeyKind::StashToKept,
            "a stash moved to kept".to_owned(),
        ));
    }
    let mut unplaceable: BTreeSet<Key> = frozen.clone();
    for (key, hold) in &holds {
        if matches!(hold, Hold::NeedsUpdate | Hold::Unopenable | Hold::Frozen) {
            unplaceable.insert(key.clone());
        }
    }
    let (place_renames, place_writes, place_pushes, place_holds, place_notices) = plan_placements(
        state,
        local,
        remote,
        vault,
        ctx,
        &placed,
        &layout_objects,
        &found,
        &holder_map,
        &verdicts,
        local_bytes,
        config,
        &unplaceable,
        &pushes,
    );
    renames.extend(
        place_renames
            .into_iter()
            .map(|(key, from, to, expect)| (OpKeys::single(&key), from, to, expect)),
    );
    for (key, path, body, expect) in place_writes {
        writes.push((OpKeys::single(&key), path, body, expect));
    }
    pushes.extend(place_pushes);
    holds.extend(place_holds);
    notices.extend(place_notices);
    let (merge_copies, merge_renames, merge_writes, merge_pushes, merge_holds, merge_notices) =
        plan_merges(
            state,
            local,
            remote,
            &placed,
            &layout_objects,
            ctx,
            local_bytes,
            &graced,
            &unplaceable,
        );
    for (op, key) in merge_copies {
        if let ApplyOp::Copy { original, .. } = &op {
            copy_keys.entry(original.clone()).or_default().insert(key);
        }
        copies.push(op);
    }
    renames.extend(merge_renames);
    for (key, path, body, expect) in merge_writes {
        writes.push((key, path, body, expect));
    }
    pushes.extend(merge_pushes);
    holds.extend(merge_holds);
    notices.extend(merge_notices);
    let mut held_vacate_folds: BTreeSet<String> = BTreeSet::new();
    pushes.retain(|push| {
        let mut record = |push: &Push| {
            if let Some(entry) = state.entries.get(&push.key) {
                let freed = fold_path(&entry.path);
                if sender::vacates(push, state, &freed) {
                    held_vacate_folds.insert(freed);
                }
            }
        };
        if state
            .parked
            .contains_key(&(push.key.clone(), crate::model::Lane::Writes))
        {
            holds.push((push.key.clone(), Hold::Frozen));
            notices.push(Notice::new(
                Some(push.key.clone()),
                KeyKind::ParkedSendsNothing,
                "a parked key sends nothing".to_owned(),
            ));
            record(push);
            return false;
        }
        if push.blake3.is_some()
            && let Some(found) =
                scope::local_for_key(&push.key, local, state, vault, &holder_map, &verdicts)
            && let Some(bytes) = local_bytes.get(&found)
            && blob_is_parked(bytes, state, vault, config)
        {
            holds.push((push.key.clone(), Hold::Frozen));
            notices.push(Notice::new(
                Some(push.key.clone()),
                KeyKind::BlobParked,
                "its blob is parked until it fits".to_owned(),
            ));
            record(push);
            return false;
        }
        true
    });
    let remove_pairs: Vec<(String, B3)> = removes
        .iter()
        .filter_map(|op| match op {
            ApplyOp::Remove { path, expect, .. } => Some((path.clone(), *expect)),
            _ => None,
        })
        .collect();
    let (mut reused, kept_writes) = batch::reuse(&writes, &remove_pairs);
    for (keys, from, _, _) in &mut reused {
        keys.displaced = remove_keys.get(from).cloned();
    }
    let reuse_donors: BTreeSet<(String, String)> = reused
        .iter()
        .map(|(_, from, to, _)| (from.clone(), to.clone()))
        .collect();
    renames.extend(reused);
    writes = kept_writes;
    let mut stash_map: BTreeMap<String, Key> = BTreeMap::new();
    for unstash in &unstashed {
        stash_map.insert(unstash.from.clone(), unstash.key.clone());
        renames.insert(
            0,
            (
                OpKeys::single(&unstash.key),
                unstash.from.clone(),
                unstash.to.clone(),
                unstash.expect,
            ),
        );
    }
    plan_claim_renames(
        &mut pushes,
        &mut renames,
        &mut writes,
        &mut copies,
        &mut copy_keys,
        &mut notices,
        &mut holds,
        &held_vacate_folds,
        state,
        local,
        remote,
        vault,
        ctx,
        local_bytes,
        &layout_objects,
        &placed,
        &holder_map,
        &verdicts,
    );
    let mut parked_keys: BTreeSet<Key> = BTreeSet::new();
    if !ctx.apply_failed_cooldown.is_empty() {
        renames.retain(|(key, from, to, _)| {
            if batch::is_stash_path(from) {
                return true;
            }
            if ctx.apply_failed_cooldown.contains(from) || ctx.apply_failed_cooldown.contains(to) {
                parked_keys.insert(key.planner.clone());
                return false;
            }
            true
        });
        writes.retain(|(key, path, _, _)| {
            if ctx.apply_failed_cooldown.contains(path) {
                parked_keys.insert(key.planner.clone());
                return false;
            }
            true
        });
        removes.retain(|op| match op {
            ApplyOp::Remove { path, .. } => {
                if ctx.apply_failed_cooldown.contains(path) {
                    if let Some(key) = remove_keys.get(path) {
                        parked_keys.insert(key.clone());
                    }
                    return false;
                }
                true
            }
            _ => true,
        });
        copies.retain(|op| match op {
            ApplyOp::Copy { original, .. } => {
                if ctx.apply_failed_cooldown.contains(original) {
                    if let Some(keys) = copy_keys.get(original) {
                        parked_keys.extend(keys.iter().cloned());
                    }
                    return false;
                }
                true
            }
            _ => true,
        });
        if !parked_keys.is_empty() {
            let write_keys: BTreeMap<String, Key> = writes
                .iter()
                .map(|(keys, path, _, _)| (path.clone(), keys.planner.clone()))
                .collect();
            adopts.retain(|(k, _)| !parked_keys.contains(k));
            pushes.retain(|push| !parked_keys.contains(&push.key));
            writes.retain(|(k, _, _, _)| !parked_keys.contains(&k.planner));
            renames.retain(|(k, from, _, _)| {
                batch::is_stash_path(from) || !parked_keys.contains(&k.planner)
            });
            removes.retain(|op| match op {
                ApplyOp::Remove { path, .. } => remove_keys
                    .get(path)
                    .is_none_or(|key| !parked_keys.contains(key)),
                _ => true,
            });
            copies.retain(|op| match op {
                ApplyOp::Copy { original, .. } => write_keys
                    .get(original)
                    .or_else(|| remove_keys.get(original))
                    .is_none_or(|key| !parked_keys.contains(key)),
                _ => true,
            });
        }
    }
    let mut planned: BTreeMap<String, Key> = BTreeMap::new();
    let mut file_dropped: BTreeSet<usize> = BTreeSet::new();
    let mut frozen_sources: BTreeSet<String> = BTreeSet::new();
    let mut kept_index: Vec<usize>;
    let mut occupied_keys: BTreeSet<Key>;
    let mut vacated: BTreeSet<String>;
    loop {
        vacated = renames
            .iter()
            .enumerate()
            .filter(|(index, _)| !file_dropped.contains(index))
            .map(|(_, (_, from, _, _))| from.clone())
            .collect();
        planned.clear();
        kept_index = Vec::new();
        occupied_keys = BTreeSet::new();
        let mut grew = false;
        for (index, (keys, from, to, _)) in renames.iter().enumerate() {
            let key = &keys.planner;
            if file_dropped.contains(&index) {
                occupied_keys.insert(key.clone());
                continue;
            }
            if batch::is_stash_path(from) {
                planned.entry(fold_path(to)).or_insert(key.clone());
                kept_index.push(index);
                continue;
            }
            if batch::occupied(to, local, &vacated, &BTreeMap::new(), key, None) {
                file_dropped.insert(index);
                grew = true;
                occupied_keys.insert(key.clone());
                if batch::blockers(to, local, &vacated, None)
                    .iter()
                    .any(|blocker| {
                        never_moves(blocker, local, state, remote, vault, &verdicts, &holder_map)
                            || frozen_sources.contains(blocker)
                    })
                {
                    name_frozen_wait(&mut pendings, state, remote, key);
                    frozen_sources.insert(from.clone());
                }
                continue;
            }
            if batch::occupied(to, local, &vacated, &planned, key, None) {
                occupied_keys.insert(key.clone());
                continue;
            }
            planned.entry(fold_path(to)).or_insert(key.clone());
            kept_index.push(index);
        }
        if !grew {
            break;
        }
    }
    let kept_set: BTreeSet<usize> = kept_index.into_iter().collect();
    renames = renames
        .into_iter()
        .enumerate()
        .filter(|(index, _)| kept_set.contains(index))
        .map(|(_, rename)| rename)
        .collect();
    let mut kept_writes: Vec<(OpKeys, String, Body, Expect)> = Vec::new();
    for (keys, path, body, expect) in writes {
        let key = &keys.planner;
        let except = if matches!(expect, Expect::Is(_)) {
            Some(path.as_str())
        } else {
            None
        };
        if batch::occupied(&path, local, &vacated, &planned, key, except) {
            occupied_keys.insert(key.clone());
            if batch::blockers(&path, local, &vacated, except)
                .iter()
                .any(|blocker| {
                    never_moves(blocker, local, state, remote, vault, &verdicts, &holder_map)
                        || frozen_sources.contains(blocker)
                })
            {
                name_frozen_wait(&mut pendings, state, remote, key);
            }
            continue;
        }
        planned.entry(fold_path(&path)).or_insert(key.clone());
        kept_writes.push((keys, path, body, expect));
    }
    writes = kept_writes;
    for key in &occupied_keys {
        holds.push((key.clone(), Hold::Unplaced));
        notices.push(Notice::new(
            Some(key.clone()),
            KeyKind::OccupiedTarget,
            "a target is occupied".to_owned(),
        ));
    }
    adopts.retain(|(k, _)| !occupied_keys.contains(k));
    writes.retain(|(k, _, _, _)| !occupied_keys.contains(&k.planner));
    pushes.retain(|push| !occupied_keys.contains(&push.key));
    copies.retain(|op| match op {
        ApplyOp::Copy { original, .. } => !copy_keys.get(original).is_some_and(|keys| {
            !keys.is_empty() && keys.iter().all(|key| occupied_keys.contains(key))
        }),
        _ => true,
    });
    let mut blocked: BTreeMap<Key, Hold> = BTreeMap::new();
    for (key, hold) in &holds {
        blocked.entry(key.clone()).or_insert(*hold);
    }
    for key in &parked_keys {
        blocked.entry(key.clone()).or_insert(Hold::Unplaced);
    }
    let remote_folds: BTreeSet<String> = layout_objects
        .values()
        .map(|o| fold_path(&o.path))
        .collect();
    let (ordered, waiting) = sender::order(pushes, state, &blocked, &remote_folds);
    pushes = ordered;
    for (push, hold) in waiting {
        holds.push((push.key.clone(), hold));
        notices.push(Notice::new(
            Some(push.key.clone()),
            KeyKind::ClaimWaitsHeld,
            "a claim waits behind a held key".to_owned(),
        ));
    }
    removes.retain(|op| match op {
        ApplyOp::Remove { path, expect, .. } => !renames.iter().any(|(_, from, to, hash)| {
            from == path && hash == expect && reuse_donors.contains(&(from.clone(), to.clone()))
        }),
        _ => true,
    });
    for (keys, from, _, _) in &renames {
        stash_map
            .entry(from.clone())
            .or_insert_with(|| keys.planner.clone());
    }
    let (ordered_renames, _) =
        batch::order_tagged_renames(&renames, &stash_map, &ctx.blocked_sources, |keys| {
            keys.displaced = None;
        });
    let rename_ops = ordered_renames
        .into_iter()
        .map(|(keys, from, to, expect)| {
            (ApplyOp::Rename { from, to, expect }, OpOwners::File(keys))
        })
        .collect();
    let write_ops = writes
        .into_iter()
        .map(|(keys, path, bytes, expect)| {
            (
                ApplyOp::Write {
                    path,
                    bytes,
                    expect,
                },
                OpOwners::File(keys),
            )
        })
        .collect();
    let remove_ops = removes
        .into_iter()
        .map(|op| {
            let ApplyOp::Remove { path, .. } = &op else {
                unreachable!("remove op")
            };
            let keys = OpKeys::single(&remove_keys[path]);
            (op, OpOwners::File(keys))
        })
        .collect();
    let copy_ops = copies
        .into_iter()
        .map(|op| {
            let ApplyOp::Copy { original, .. } = &op else {
                unreachable!("copy op")
            };
            let owners = copy_keys[original].clone();
            (op, OpOwners::Copy(owners))
        })
        .collect();
    let merge_tombs: BTreeSet<Key> = pushes
        .iter()
        .filter(|push| push.reason == PushReason::Merge)
        .map(|push| push.key.clone())
        .collect();
    let (ops, owners) = batch::order_owned_ops(copy_ops, rename_ops, remove_ops, write_ops);
    let (applying, linked) = plan_applying(
        state, local, remote, &ops, &owners, &placed, &adopts, &pushes,
    );
    let adopted: BTreeSet<Key> = adopts.iter().map(|(k, _)| k.clone()).collect();
    for (key, object) in &remote.objects {
        if adopted.contains(key) && !linked.contains(key) {
            continue;
        }
        if pendings.iter().any(|(k, _)| k == key) {
            continue;
        }
        if let Some(entry) = state.entries.get(key)
            && object.version() == &entry.version
        {
            continue;
        }
        pendings.push((
            key.clone(),
            Pending {
                version: object.version().clone(),
                hold: None,
            },
        ));
    }
    let mut after = state.clone();
    for (key, record) in &applying {
        after.applying.insert(key.clone(), record.clone());
    }
    after.opaque_hold.extend(opaque::placed_into_scope(
        state,
        &ops,
        &owners,
        config.scope,
    ));
    let opaque_after = opaque::opaque_for(&after, vault, Some(local));
    let local_hashes: BTreeMap<String, Option<B3>> = local
        .files
        .iter()
        .map(|(path, entry)| (path.clone(), entry.blake3))
        .collect();
    let entry_ident_at: BTreeMap<String, Option<String>> = state
        .entries
        .values()
        .map(|entry| {
            (
                entry.path.clone(),
                entry.ident.as_ref().map(|i| i.as_str().to_owned()),
            )
        })
        .collect();
    let counted = bulk::count(
        state,
        &ops,
        &pushes,
        &local_hashes,
        &entry_ident_at,
        &merge_tombs,
        &key_change_old,
        &opaque_gain_old,
        &owners,
        remote,
    );
    let counted: Vec<_> = counted
        .into_iter()
        .filter(|found| {
            !ctx.bulk_approved.contains(&found.key) && !ctx.bulk_keep.contains(&found.key)
        })
        .collect();
    let live_entries = state
        .entries
        .values()
        .filter(|e| matches!(e.base, Base::Live { .. }))
        .count();
    if bulk::trips(counted.len(), live_entries) {
        let (ask_bulk, pause) = bulk::ask(&counted);
        for (key, entry) in &adopts {
            if !pendings.iter().any(|(k, _)| k == key) {
                pendings.push((
                    key.clone(),
                    Pending {
                        version: entry.version.clone(),
                        hold: None,
                    },
                ));
            }
        }
        return Plan {
            apply: ApplyBatch {
                first_sync_prior: Default::default(),
                checkpoint: false,
                ops: Vec::new(),
                opaque: opaque.clone(),
            },
            owners: Vec::new(),
            linked: BTreeSet::new(),
            applying: Vec::new(),
            push: Vec::new(),
            adopt: Vec::new(),
            pending: pendings,
            hold: holds,
            ask: Some(ask_bulk),
            pause: Some(pause),
            notices,
            opaque_after: opaque,
            first_sync_paths: Vec::new(),
            first_sync_set: None,
        };
    }
    if let Some(ask) = ask {
        let _ = &ask;
        return Plan {
            apply: ApplyBatch {
                first_sync_prior: Default::default(),
                checkpoint: ops.iter().any(|op| !matches!(op, ApplyOp::Copy { .. })),
                ops,
                opaque: opaque_after.clone(),
            },
            owners,
            linked,
            applying,
            push: pushes,
            adopt: adopts,
            pending: pendings,
            hold: holds,
            ask: Some(ask),
            pause: None,
            notices,
            opaque_after,
            first_sync_paths: Vec::new(),
            first_sync_set: None,
        };
    }
    Plan {
        apply: ApplyBatch {
            first_sync_prior: Default::default(),
            checkpoint: ops.iter().any(|op| !matches!(op, ApplyOp::Copy { .. })),
            ops,
            opaque: opaque_after.clone(),
        },
        owners,
        linked,
        applying,
        push: pushes,
        adopt: adopts,
        pending: pendings,
        hold: holds,
        ask: None,
        pause: None,
        notices,
        opaque_after,
        first_sync_paths: Vec::new(),
        first_sync_set: None,
    }
}
