mod compare;
pub use compare::{SameNamePair, differs_only_in_id_line, is_different_book, same_name_pairs};

mod answers;
pub use answers::keep_them_reid;
use answers::{apply_first_answer, same_under_first_sync_tomb};

use std::collections::{BTreeMap, BTreeSet};

use crate::crypto::unicode::fold_path;
use crate::local::LocalView;
use crate::model::{IdentOf, Key};
use crate::state::SyncState;
use crate::vault::VaultKeys;

use super::types::RemoteView;
use super::*;

fn first_sync_push_ident(found: &IdentOf) -> Option<Ident> {
    match found {
        IdentOf::Id(found) | IdentOf::Unparseable { ident: Some(found) } => Some(found.clone()),
        _ => None,
    }
}

// adr:e4-l15-first-cover
pub(crate) fn first_sync_reopens(
    key: &Key,
    entry: &Entry,
    local: &LocalView,
    vault: &VaultKeys,
) -> bool {
    local.files.iter().any(|(path, found)| {
        path != &entry.path
            && vault.key_of(path, &found.ident) == *key
            && found.blake3.is_some_and(|hash| match &entry.base {
                Base::Live { blake3, .. } => hash != *blake3,
                Base::Tomb => true,
            })
    })
}

// adr:e4-l15-first-cover
#[allow(clippy::too_many_arguments)]
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 763 lines and complexity 79"
)]
pub(super) fn plan_first_sync(
    state: &SyncState,
    local: &LocalView,
    remote: &RemoteView,
    vault: &VaultKeys,
    config: &Config,
    ctx: &PlanCtx,
    local_bytes: &BTreeMap<String, Vec<u8>>,
) -> Plan {
    let mut r1_held: BTreeSet<Key> = BTreeSet::new();
    for (key, object) in &remote.objects {
        if r1_gate(key, state, object, vault, config, false).is_some() {
            r1_held.insert(key.clone());
        }
    }
    let verdicts = scope::judge(local, state);
    let holder_map = scope::holders(local, state, vault);
    let mut skipped: BTreeSet<String> = BTreeSet::new();
    for (path, verdict) in &verdicts {
        if matches!(
            verdict,
            scope::ScopeVerdict::UnsafeName | scope::ScopeVerdict::Shadowed
        ) {
            skipped.insert(path.clone());
        }
    }
    for (path, found) in &local.files {
        if scope::is_non_holder(path, &found.ident, &holder_map) {
            skipped.insert(path.clone());
        }
    }
    let mut holds: Vec<(Key, Hold)> = Vec::new();
    for path in &skipped {
        if let Some(found) = local.files.get(path) {
            holds.push((vault.key_of(path, &found.ident), Hold::Frozen));
        }
    }
    let mut send_objects: BTreeMap<Key, LayoutObject> = BTreeMap::new();
    for (key, object) in &remote.objects {
        if r1_held.contains(key) {
            continue;
        }
        if let RemoteObject::File { meta, .. } = object {
            send_objects.insert(
                key.clone(),
                LayoutObject {
                    path: meta.path.clone(),
                    ident: meta.ident.clone(),
                    children: Vec::new(),
                },
            );
        }
        if matches!(object, RemoteObject::Same { .. })
            && let Some(entry) = state.entries.get(key)
            && matches!(entry.base, Base::Live { .. })
        {
            send_objects.insert(
                key.clone(),
                LayoutObject {
                    path: entry.path.clone(),
                    ident: entry.ident.clone(),
                    children: Vec::new(),
                },
            );
        }
    }
    let mut settled: BTreeMap<Key, Entry> = BTreeMap::new();
    for (key, record) in &state.applying {
        if remote
            .objects
            .get(key)
            .is_some_and(|object| super::verify::below_floor(key, state, object))
        {
            continue;
        }
        if applying::settle(record, local, local.case_insensitive) != applying::Settled::Adopt
            || !applying::can_adopt(record, state.entries.get(key), remote.objects.get(key))
        {
            continue;
        }
        if let Some((path, hash)) = record.states.last() {
            let base = match hash {
                Some(found) => Base::Live {
                    blake3: *found,
                    size: local.files.get(path).map(|e| e.size).unwrap_or(0),
                },
                None => Base::Tomb,
            };
            let ident = remote.objects.get(key).and_then(|object| match object {
                RemoteObject::File { meta, .. } => meta.ident.clone(),
                RemoteObject::Tomb { meta, .. } => meta.ident.clone(),
                RemoteObject::Same { .. } => {
                    state.entries.get(key).and_then(|entry| entry.ident.clone())
                }
                RemoteObject::NeedsUpdate { .. }
                | RemoteObject::Unopenable { .. }
                | RemoteObject::Unknown { .. } => None,
            });
            settled.insert(
                key.clone(),
                Entry {
                    path: path.clone(),
                    version: record.version.clone(),
                    stamp: record.stamp.clone(),
                    base,
                    ident,
                    sealed_size: None,
                },
            );
        }
    }
    let pairs: Vec<first::SameNamePair> = first::same_name_pairs(state, local, remote, vault)
        .into_iter()
        .filter(|p| {
            !settled.contains_key(&p.local_key)
                && !settled.contains_key(&p.remote_key)
                && !r1_held.contains(&p.local_key)
                && !r1_held.contains(&p.remote_key)
                && !skipped.contains(&p.local_path)
                && !(state.entries.contains_key(&p.local_key)
                    && state.entries.get(&p.remote_key).is_some_and(|entry| {
                        remote
                            .objects
                            .get(&p.remote_key)
                            .is_some_and(|object| object.version() == &entry.version)
                    }))
        })
        .collect();
    let mut differing = pairs.len();
    let mut adopts: Vec<(Key, Entry)> = Vec::new();
    let mut pushes: Vec<Push> = Vec::new();
    let mut copies: Vec<(ApplyOp, OpOwners)> = Vec::new();
    let mut renames: Vec<(ApplyOp, OpOwners)> = Vec::new();
    let mut removes: Vec<(ApplyOp, OpOwners)> = Vec::new();
    let mut writes: Vec<(ApplyOp, OpOwners)> = Vec::new();
    let mut pendings: Vec<(Key, Pending)> = Vec::new();
    let mut notices: Vec<Notice> = Vec::new();
    let mut differ_files: Vec<(Key, String)> = Vec::new();
    let mut differ_tombs: Vec<(Key, String)> = Vec::new();
    let mut keys: BTreeSet<Key> = BTreeSet::new();
    keys.extend(remote.objects.keys().cloned());
    for (path, found) in &local.files {
        if scope::is_exile(path, local, state, vault) {
            continue;
        }
        keys.insert(vault.key_of(path, &found.ident));
    }
    let mut taken: BTreeSet<String> = local.files.keys().map(|p| fold_path(p)).collect();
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
    let placed = layout::layout(&send_objects);
    let mut vault_folds: BTreeSet<String> = BTreeSet::new();
    for object in remote.objects.values() {
        match object {
            RemoteObject::File { meta, .. } => {
                vault_folds.insert(fold_path(&meta.path));
            }
            RemoteObject::Tomb { meta, .. } => {
                vault_folds.insert(fold_path(&meta.path));
            }
            _ => {}
        }
    }
    for at in placed.values() {
        vault_folds.insert(fold_path(&at.path));
    }
    for key in &keys {
        let object = remote.objects.get(key);
        if let Some(object) = object
            && let Some(held) = r1_gate(key, state, object, vault, config, false)
        {
            pendings.push((key.clone(), held.pending));
            for hold in held.holds {
                holds.push((key.clone(), hold));
            }
            notices.push(Notice::new(
                Some(key.clone()),
                held.kind,
                held.notice.to_owned(),
            ));
            continue;
        }
        if let Some(entry) = settled.get(key) {
            let fetched_newer = remote
                .objects
                .get(key)
                .is_some_and(|object| object.version() != &entry.version);
            if !fetched_newer {
                adopts.push((key.clone(), entry.clone()));
                continue;
            }
            let mut again = state.clone();
            again.entries.insert(key.clone(), entry.clone());
            again.applying.remove(key);
            let entry_paths: BTreeSet<String> =
                again.entries.values().map(|e| e.path.clone()).collect();
            let re = plan_key(
                key,
                &again,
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
                &send_objects,
                &frozen,
            );
            if re.ask.is_some() {
                adopts.push((key.clone(), entry.clone()));
                continue;
            }
            let vacated: BTreeSet<String> = re
                .renames
                .iter()
                .map(|(_, from, _, _)| fold_path(from))
                .collect();
            let mut occupied = false;
            for (_, _, to, _) in &re.renames {
                if taken.contains(&fold_path(to)) && !vacated.contains(&fold_path(to)) {
                    occupied = true;
                }
            }
            for (_, path, _, expect) in &re.writes {
                if matches!(expect, Expect::Absent) && taken.contains(&fold_path(path)) {
                    occupied = true;
                }
            }
            if occupied {
                adopts.push((key.clone(), entry.clone()));
                holds.push((key.clone(), Hold::Unplaced));
                notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::OccupiedTarget,
                    "a target is occupied".to_owned(),
                ));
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
            if re.adopts.is_empty() {
                adopts.push((key.clone(), entry.clone()));
            }
            if !re.pendings.iter().any(|(k, _)| k == key)
                && let Some(object) = remote.objects.get(key)
            {
                pendings.push((
                    key.clone(),
                    Pending {
                        version: object.version().clone(),
                        hold: None,
                    },
                ));
            }
            copies.extend(
                re.copies
                    .into_iter()
                    .map(|op| (op, OpOwners::Copy(BTreeSet::from([key.clone()])))),
            );
            for (key, from, to, expect) in re.renames {
                taken.insert(fold_path(&to));
                renames.push((
                    ApplyOp::Rename { from, to, expect },
                    OpOwners::File(OpKeys::single(&key)),
                ));
            }
            removes.extend(
                re.removes
                    .into_iter()
                    .map(|op| (op, OpOwners::File(OpKeys::single(key)))),
            );
            for (key, path, bytes, expect) in re.writes {
                taken.insert(fold_path(&path));
                let mut keys = OpKeys::single(&key);
                if matches!(expect, Expect::Is(_)) {
                    keys.displaced = re.reid_drop.clone();
                }
                writes.push((
                    ApplyOp::Write {
                        path,
                        bytes,
                        expect,
                    },
                    OpOwners::File(keys),
                ));
            }
            pushes.extend(re.pushes);
            adopts.extend(re.adopts);
            pendings.extend(re.pendings);
            holds.extend(re.holds);
            notices.extend(re.notices);
            continue;
        }
        if let Some(entry) = state.entries.get(key) {
            if let Some((op, tomb)) = same_under_first_sync_tomb(
                key,
                entry,
                object,
                state,
                local,
                vault,
                ctx,
                local_bytes,
                &holder_map,
                &verdicts,
            ) {
                removes.push((op, OpOwners::File(OpKeys::single(key))));
                adopts.push((key.clone(), tomb));
                continue;
            }
            let covered =
                ctx.first_sync_settled.contains(key) && matches!(entry.base, Base::Live { .. });
            let uncovered = !covered && first_sync_reopens(key, entry, local, vault);
            if !uncovered {
                continue;
            }
        }
        let paired = pairs
            .iter()
            .any(|p| &p.local_key == key || &p.remote_key == key);
        if paired {
            continue;
        }
        let local_path = local
            .files
            .keys()
            .find(|p| vault.key_of(p, &local.files[p.as_str()].ident) == *key);
        if local_path
            .as_ref()
            .is_some_and(|p| skipped.contains(p.as_str()))
        {
            continue;
        }
        match (local_path, object) {
            (
                Some(path),
                Some(RemoteObject::File {
                    version,
                    meta,
                    content,
                }),
            ) => {
                let found = &local.files[path.as_str()];
                if found.blake3 == Some(meta.blake3)
                    && same_path(path, &meta.path, local.case_insensitive)
                {
                    adopts.push(adopt_file(key, version, meta));
                } else if found.blake3 == Some(meta.blake3)
                    && meta.stamp.device == state.device
                    && !state.entries.contains_key(key)
                {
                    let adopted = adopt_file(key, version, meta).1;
                    let mut again = state.clone();
                    again.entries.insert(key.clone(), adopted.clone());
                    let entry_paths: BTreeSet<String> =
                        again.entries.values().map(|e| e.path.clone()).collect();
                    let re = plan_key(
                        key,
                        &again,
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
                        &send_objects,
                        &frozen,
                    );
                    if re.ask.is_some() {
                        adopts.push((key.clone(), adopted));
                        let _ = content;
                        continue;
                    }
                    adopts.push((key.clone(), adopted));
                    copies.extend(
                        re.copies
                            .into_iter()
                            .map(|op| (op, OpOwners::Copy(BTreeSet::from([key.clone()])))),
                    );
                    for (key, from, to, expect) in re.renames {
                        taken.insert(fold_path(&to));
                        renames.push((
                            ApplyOp::Rename { from, to, expect },
                            OpOwners::File(OpKeys::single(&key)),
                        ));
                    }
                    removes.extend(
                        re.removes
                            .into_iter()
                            .map(|op| (op, OpOwners::File(OpKeys::single(key)))),
                    );
                    for (key, path, bytes, expect) in re.writes {
                        taken.insert(fold_path(&path));
                        let mut keys = OpKeys::single(&key);
                        if matches!(expect, Expect::Is(_)) {
                            keys.displaced = re.reid_drop.clone();
                        }
                        writes.push((
                            ApplyOp::Write {
                                path,
                                bytes,
                                expect,
                            },
                            OpOwners::File(keys),
                        ));
                    }
                    pushes.extend(re.pushes);
                    adopts.extend(re.adopts);
                    pendings.extend(re.pendings);
                    holds.extend(re.holds);
                    notices.extend(re.notices);
                    let _ = content;
                } else {
                    differing += 1;
                    differ_files.push((key.clone(), path.to_string()));
                    let _ = content;
                }
            }
            (Some(path), Some(RemoteObject::Tomb { .. })) => {
                differing += 1;
                differ_tombs.push((key.clone(), path.to_string()));
            }
            (Some(path), None) => {
                if let Some(found) = local.files.get(path.as_str())
                    && let Some(hash) = found.blake3
                {
                    let sent = layout::send_path(path, &send_objects, local.case_insensitive);
                    let sent_fold = fold_path(&sent);
                    let held = send_objects.iter().any(|(other, object)| {
                        other != key && fold_path(&object.path) == sent_fold
                    });
                    if !held {
                        pushes.push(Push {
                            key: key.clone(),
                            reason: PushReason::Create,
                            cond: Cond::IfNoneMatchAny,
                            path: sent,
                            blake3: Some(hash),
                            size: Some(found.size),
                            ident: first_sync_push_ident(&found.ident),
                            base: None,
                        });
                        continue;
                    }
                    let free_taken: BTreeSet<String> = taken.union(&vault_folds).cloned().collect();
                    let free = free_name(&sent, &free_taken);
                    taken.insert(fold_path(&free));
                    let new_key = vault.key_of(&free, &found.ident);
                    renames.push((
                        ApplyOp::Rename {
                            from: path.to_string(),
                            to: free.clone(),
                            expect: hash,
                        },
                        OpOwners::File(OpKeys::single(&new_key)),
                    ));
                    let cond = match (state.entries.get(&new_key), remote.objects.get(&new_key)) {
                        (Some(entry), _) => Cond::IfMatch(entry.version.clone()),
                        (None, Some(RemoteObject::Tomb { version, .. })) => {
                            Cond::IfMatch(version.clone())
                        }
                        (None, Some(RemoteObject::File { version, .. })) => {
                            Cond::IfMatch(version.clone())
                        }
                        (None, _) => Cond::IfNoneMatchAny,
                    };
                    pushes.push(Push {
                        key: new_key.clone(),
                        reason: PushReason::Create,
                        cond,
                        path: free,
                        blake3: Some(hash),
                        size: Some(found.size),
                        ident: first_sync_push_ident(&found.ident),
                        base: None,
                    });
                    notices.push(Notice::new(
                        Some(new_key),
                        KeyKind::RenamedToFree,
                        "renamed to a free name before its claim".to_owned(),
                    ));
                }
            }
            (
                None,
                Some(RemoteObject::File {
                    version,
                    meta,
                    content,
                }),
            ) => {
                let target_fold = fold_path(&meta.path);
                let entry_occupied = state.entries.values().any(|entry| {
                    !matches!(entry.base, Base::Tomb) && fold_path(&entry.path) == target_fold
                });
                if taken.contains(&target_fold) || entry_occupied {
                    if batch::blockers(&meta.path, local, &BTreeSet::new(), None)
                        .iter()
                        .any(|blocker| {
                            never_moves(
                                blocker,
                                local,
                                state,
                                remote,
                                vault,
                                &verdicts,
                                &holder_map,
                            )
                        })
                    {
                        name_frozen_wait(&mut pendings, state, remote, key);
                    }
                    holds.push((key.clone(), Hold::Unplaced));
                    notices.push(Notice::new(
                        Some(key.clone()),
                        KeyKind::OccupiedTarget,
                        "a target is occupied".to_owned(),
                    ));
                } else {
                    taken.insert(fold_path(&meta.path));
                    writes.push((
                        ApplyOp::Write {
                            path: meta.path.clone(),
                            bytes: Body::inline(content.clone()),
                            expect: Expect::Absent,
                        },
                        OpOwners::File(OpKeys::single(key)),
                    ));
                    adopts.push(adopt_file(key, version, meta));
                }
            }
            (Some(path), Some(RemoteObject::Same { .. })) if state.entries.contains_key(key) => {
                differing += 1;
                if matches!(
                    state.entries.get(key).map(|entry| &entry.base),
                    Some(Base::Tomb)
                ) {
                    differ_tombs.push((key.clone(), path.to_string()));
                } else {
                    differ_files.push((key.clone(), path.to_string()));
                }
            }
            _ => {}
        }
    }
    let first_sync_set = local
        .complete
        .then(|| {
            differ_files
                .iter()
                .map(|(key, path)| (key, path, key))
                .chain(differ_tombs.iter().map(|(key, path)| (key, path, key)))
                .chain(
                    pairs
                        .iter()
                        .map(|pair| (&pair.local_key, &pair.local_path, &pair.remote_key)),
                )
                .map(|(local_key, path, remote_key)| {
                    let object = &remote.objects[remote_key];
                    let (remote_path, remote_hash, tomb) = match object {
                        RemoteObject::File { meta, .. } => {
                            (meta.path.as_str(), Some(meta.blake3), false)
                        }
                        RemoteObject::Tomb { meta, .. } => (meta.path.as_str(), None, true),
                        _ => state
                            .entries
                            .get(remote_key)
                            .map_or(("", None, false), |entry| match entry.base {
                                Base::Live { blake3, .. } => {
                                    (entry.path.as_str(), Some(blake3), false)
                                }
                                Base::Tomb => (entry.path.as_str(), None, true),
                            }),
                    };
                    crate::state::FirstSyncRow {
                        local_key: local_key.as_str().to_owned(),
                        local_path: path.clone(),
                        local_hash: local
                            .files
                            .get(path)
                            .and_then(|file| file.blake3)
                            .map(|hash| hash.to_b64url()),
                        remote_key: remote_key.as_str().to_owned(),
                        remote_path: remote_path.to_owned(),
                        remote_version: object.version().as_str().to_owned(),
                        remote_hash: remote_hash.map(|hash| hash.to_b64url()),
                        tomb,
                    }
                })
                .collect::<BTreeSet<_>>()
        })
        .filter(|rows| rows.len() == differing);
    let mut first_sync_prior = BTreeMap::new();
    if differing > 0
        && let Some(answer) = ctx.first_answer
    {
        apply_first_answer(
            answer,
            local,
            remote,
            ctx,
            local_bytes,
            &send_objects,
            &pairs,
            &differ_files,
            &differ_tombs,
            &mut copies,
            &mut renames,
            &mut removes,
            &mut writes,
            &mut pushes,
            &mut adopts,
            &mut holds,
            &mut notices,
            &mut first_sync_prior,
        );
    }
    if !ctx.apply_failed_cooldown.is_empty() {
        let mut freed = BTreeSet::new();
        let mut stripped = BTreeSet::new();
        renames.retain(|(op, owners)| {
            let ApplyOp::Rename { from, to, .. } = op else {
                unreachable!("rename op")
            };
            if !batch::is_stash_path(from)
                && (ctx.apply_failed_cooldown.contains(from)
                    || ctx.apply_failed_cooldown.contains(to))
            {
                freed.insert(to.clone());
                stripped.extend(owners.affected().cloned());
                return false;
            }
            true
        });
        let parked =
            |path: &String| ctx.apply_failed_cooldown.contains(path) || freed.contains(path);
        for ops in [&mut writes, &mut removes, &mut copies] {
            ops.retain(|(op, owners)| {
                let held = match op {
                    ApplyOp::Remove { path, .. } => ctx.apply_failed_cooldown.contains(path),
                    ApplyOp::Write { path, .. } => parked(path),
                    ApplyOp::Copy { original, .. } => parked(original),
                    ApplyOp::Rename { .. } => unreachable!("rename handled above"),
                };
                if held {
                    stripped.extend(owners.affected().cloned());
                }
                !held
            });
        }
        adopts.retain(|(key, entry)| !stripped.contains(key) && !parked(&entry.path));
        pushes.retain(|push| !parked(&push.path));
    }
    let (ops, owners) = batch::order_owned_ops(copies, renames, removes, writes);
    let mut blocked: BTreeMap<Key, Hold> = BTreeMap::new();
    for (key, hold) in &holds {
        blocked.entry(key.clone()).or_insert(*hold);
    }
    let (ordered, waiting) = sender::order(pushes, state, &blocked, &BTreeSet::new());
    pushes = ordered;
    for (push, hold) in waiting {
        holds.push((push.key.clone(), hold));
        notices.push(Notice::new(
            Some(push.key.clone()),
            KeyKind::ClaimWaitsHeld,
            "a claim waits behind a held key".to_owned(),
        ));
    }
    let (applying, linked) = plan_applying(
        state,
        local,
        remote,
        &ops,
        &owners,
        &BTreeMap::new(),
        &adopts,
        &pushes,
    );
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
    let adopted: BTreeSet<Key> = adopts.iter().map(|(k, _)| k.clone()).collect();
    for (key, object) in &remote.objects {
        if pendings.iter().any(|(k, _)| k == key) {
            continue;
        }
        if adopted.contains(key) && !linked.contains(key) {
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
    if differing > 0 && ctx.first_answer.is_none() {
        notices.push(Notice::new(
            None,
            KeyKind::FirstSyncInfo,
            "first sync asks".to_owned(),
        ));
        let mut asked_paths: BTreeSet<String> = BTreeSet::new();
        asked_paths.extend(differ_files.iter().map(|(_, path)| path.clone()));
        asked_paths.extend(differ_tombs.iter().map(|(_, path)| path.clone()));
        asked_paths.extend(pairs.iter().map(|pair| pair.local_path.clone()));
        let first_sync_paths: Vec<String> = asked_paths.into_iter().collect();
        return Plan {
            apply: ApplyBatch {
                first_sync_prior: Default::default(),
                checkpoint: !ops.is_empty(),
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
            ask: Some(Ask::FirstSync {
                n: differing as u64,
            }),
            pause: Some(Pause::FirstSync {
                n: differing as u64,
            }),
            notices,
            opaque_after,
            first_sync_paths,
            first_sync_set,
        };
    }
    let _ = ctx;
    Plan {
        apply: ApplyBatch {
            first_sync_prior,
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
        first_sync_set,
    }
}

#[must_use]
pub fn keep_both_is_forward(pushes: &[Push]) -> bool {
    pushes.iter().all(|push| push.blake3.is_some())
}

#[cfg(test)]
mod tests;
