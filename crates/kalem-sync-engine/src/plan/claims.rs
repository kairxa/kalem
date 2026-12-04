use super::*;

enum ClaimAction {
    Keep,
    Reuse(String),
    Wait,
    Rename {
        free: String,
        key: Key,
        ours: String,
    },
    Merge {
        holder: Key,
        theirs: Vec<u8>,
        ours: String,
    },
}

#[allow(clippy::too_many_arguments)]
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 285 lines and complexity 39"
)]
pub(super) fn plan_claim_renames(
    pushes: &mut Vec<Push>,
    renames: &mut Vec<(OpKeys, String, String, B3)>,
    writes: &mut Vec<(OpKeys, String, Body, Expect)>,
    copies: &mut Vec<ApplyOp>,
    copy_keys: &mut BTreeMap<String, BTreeSet<Key>>,
    notices: &mut Vec<Notice>,
    holds: &mut Vec<(Key, Hold)>,
    held_vacate_folds: &BTreeSet<String>,
    state: &SyncState,
    local: &LocalView,
    remote: &RemoteView,
    vault: &VaultKeys,
    ctx: &PlanCtx,
    local_bytes: &BTreeMap<String, Vec<u8>>,
    layout_objects: &BTreeMap<Key, LayoutObject>,
    placed: &BTreeMap<Key, self::types::Placed>,
    holder_map: &BTreeMap<Ident, String>,
    verdicts: &BTreeMap<String, scope::ScopeVerdict>,
) {
    if pushes.is_empty() {
        return;
    }
    let mut layout_holds: BTreeMap<String, Vec<Key>> = BTreeMap::new();
    for (key, object) in layout_objects {
        layout_holds
            .entry(fold_path(&object.path))
            .or_default()
            .push(key.clone());
    }
    let mut batch_holds: BTreeMap<String, Vec<Key>> = BTreeMap::new();
    for (keys, _, to, _) in renames.iter() {
        batch_holds
            .entry(fold_path(to))
            .or_default()
            .push(keys.planner.clone());
    }
    for (keys, path, _, _) in writes.iter() {
        batch_holds
            .entry(fold_path(path))
            .or_default()
            .push(keys.planner.clone());
    }
    let mut loser_holds: BTreeMap<String, Vec<Key>> = BTreeMap::new();
    for (key, at) in placed {
        if at.kind == PlaceKind::Keep {
            continue;
        }
        loser_holds
            .entry(fold_path(&at.path))
            .or_default()
            .push(key.clone());
    }
    let mut entry_holds: BTreeMap<String, Vec<Key>> = BTreeMap::new();
    for (key, entry) in &state.entries {
        if matches!(entry.base, Base::Tomb) {
            continue;
        }
        entry_holds
            .entry(fold_path(&entry.path))
            .or_default()
            .push(key.clone());
    }
    let in_cycle = sender::claim_cycles(pushes, state);
    let mut free_taken: BTreeSet<String> = BTreeSet::new();
    for path in local.files.keys() {
        free_taken.insert(fold_path(path));
    }
    for (key, object) in &remote.objects {
        match object {
            RemoteObject::File { meta, .. } => {
                free_taken.insert(fold_path(&meta.path));
            }
            RemoteObject::Tomb { meta, .. } => {
                free_taken.insert(fold_path(&meta.path));
            }
            RemoteObject::Same { .. } => {
                if let Some(entry) = state.entries.get(key) {
                    free_taken.insert(fold_path(&entry.path));
                }
            }
            RemoteObject::NeedsUpdate { .. }
            | RemoteObject::Unopenable { .. }
            | RemoteObject::Unknown { .. } => {}
        }
    }
    for at in placed.values() {
        free_taken.insert(fold_path(&at.path));
    }
    let mut push_holds: BTreeMap<String, BTreeSet<&Key>> = BTreeMap::new();
    for push in pushes.iter().filter(|push| push.blake3.is_some()) {
        push_holds
            .entry(fold_path(&push.path))
            .or_default()
            .insert(&push.key);
    }
    let mut actions: Vec<ClaimAction> = Vec::new();
    for push in pushes.iter() {
        if !sender::is_claim(push, state) || push.blake3.is_none() {
            actions.push(ClaimAction::Keep);
            continue;
        }
        let fold = fold_path(&push.path);
        let mut holders: Vec<Key> = Vec::new();
        for held in [&layout_holds, &batch_holds, &loser_holds, &entry_holds] {
            if let Some(keys) = held.get(&fold) {
                holders.extend(keys.iter().filter(|k| *k != &push.key).cloned());
            }
        }
        if holders.is_empty() {
            actions.push(ClaimAction::Keep);
            continue;
        }
        if held_vacate_folds.contains(&fold) {
            actions.push(ClaimAction::Keep);
            continue;
        }
        if pushes
            .iter()
            .any(|other| sender::vacates(other, state, &fold))
        {
            actions.push(ClaimAction::Keep);
            continue;
        }
        if in_cycle.contains(&push.key) && holders.iter().any(|h| in_cycle.contains(h)) {
            actions.push(ClaimAction::Keep);
            continue;
        }
        let view_held = [&layout_holds, &batch_holds, &loser_holds]
            .iter()
            .filter_map(|held| held.get(&fold))
            .flat_map(|keys| keys.iter())
            .any(|k| k != &push.key);
        if !view_held {
            actions.push(ClaimAction::Wait);
            continue;
        }
        if !local.complete
            && holders.iter().any(|holder| {
                state.entries.get(holder).is_some_and(|entry| {
                    remote
                        .objects
                        .get(holder)
                        .is_some_and(|object| object.version() == &entry.version)
                        && adoption_new_key(holder, state, local, vault, holder_map, local_bytes)
                            .is_some_and(|key| key == push.key)
                })
            })
        {
            actions.push(ClaimAction::Wait);
            continue;
        }
        let ours = scope::local_for_key(&push.key, local, state, vault, holder_map, verdicts);
        if is_folder_file(&push.path) {
            let theirs = remote
                .objects
                .iter()
                .filter(|(key, object)| {
                    *key != &push.key
                        && matches!(object, RemoteObject::File { meta, .. } if fold_path(&meta.path) == fold)
                })
                .min_by(|a, b| a.0.cmp(b.0))
                .and_then(|(holder, object)| match object {
                    RemoteObject::File { content, .. } => Some((holder.clone(), content.clone())),
                    _ => None,
                });
            let readable = ours.as_ref().is_some_and(|ours| {
                local.files.get(ours).and_then(|e| e.blake3).is_some()
                    && local_bytes.contains_key(ours)
            });
            if let (Some((holder, theirs)), Some(ours), true) = (theirs, ours.clone(), readable) {
                actions.push(ClaimAction::Merge {
                    holder,
                    theirs,
                    ours,
                });
                continue;
            }
        }
        let Some(ours) = ours else {
            actions.push(ClaimAction::Keep);
            continue;
        };
        let Some(found) = local.files.get(&ours) else {
            actions.push(ClaimAction::Keep);
            continue;
        };
        if found.blake3.is_none() {
            actions.push(ClaimAction::Keep);
            continue;
        }
        if crate::paths::is_numbered_sibling(&ours, &push.path) {
            let ours_fold = fold_path(&ours);
            let reserved = [&layout_holds, &batch_holds, &loser_holds, &entry_holds]
                .iter()
                .filter_map(|holds| holds.get(&ours_fold))
                .flatten()
                .any(|key| key != &push.key)
                || push_holds.get(&ours_fold).is_some_and(|keys| {
                    keys.iter().any(|key| **key != push.key)
                })
                || placed.iter().any(|(key, at)| key != &push.key && fold_path(&at.path) == ours_fold)
                || remote.objects.iter().any(|(key, object)| {
                    key != &push.key
                        && matches!(object, RemoteObject::Tomb { meta, .. } if fold_path(&meta.path) == ours_fold)
                })
                || local.files.keys().any(|path| path != &ours && fold_path(path) == ours_fold);
            if !reserved {
                actions.push(ClaimAction::Reuse(ours));
                continue;
            }
        }
        let free = free_name(&push.path, &free_taken);
        free_taken.insert(fold_path(&free));
        actions.push(ClaimAction::Rename {
            key: vault.key_of(&free, &found.ident),
            free,
            ours,
        });
    }
    let mut drop: Vec<usize> = Vec::new();
    for (index, action) in actions.into_iter().enumerate() {
        match action {
            ClaimAction::Keep => {}
            ClaimAction::Reuse(path) => pushes[index].path = path,
            ClaimAction::Wait => {
                holds.push((pushes[index].key.clone(), Hold::Unplaced));
                drop.push(index);
            }
            ClaimAction::Rename { free, key, ours } => {
                let Some(hash) = local.files.get(&ours).and_then(|e| e.blake3) else {
                    continue;
                };
                renames.push((OpKeys::single(&key), ours.clone(), free.clone(), hash));
                notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::RenamedToFree,
                    "renamed to a free name before its claim".to_owned(),
                ));
                let claimed = pushes[index].key.clone();
                for (wkey, wpath, _, expect) in writes.iter_mut() {
                    if wkey.planner == claimed && *wpath == ours && matches!(expect, Expect::Is(_))
                    {
                        *wpath = free.clone();
                    }
                }
                pushes[index].path = free;
                if pushes[index].key != key {
                    pushes[index].cond = match (state.entries.get(&key), remote.objects.get(&key)) {
                        (Some(entry), _) => Cond::IfMatch(entry.version.clone()),
                        (None, Some(RemoteObject::Tomb { version, .. })) => {
                            Cond::IfMatch(version.clone())
                        }
                        (None, Some(RemoteObject::File { version, .. })) => {
                            Cond::IfMatch(version.clone())
                        }
                        (None, _) => Cond::IfNoneMatchAny,
                    };
                    pushes[index].key = key;
                }
            }
            ClaimAction::Merge {
                holder,
                theirs,
                ours,
            } => {
                let (Some(hash), Some(ours_bytes)) = (
                    local.files.get(&ours).and_then(|e| e.blake3),
                    local_bytes.get(&ours),
                ) else {
                    continue;
                };
                let claiming = pushes[index].key.clone();
                copy_keys
                    .entry(ours.clone())
                    .or_default()
                    .insert(claiming.clone());
                copies.push(ApplyOp::Copy {
                    original: ours.clone(),
                    bytes: Body::inline(ours_bytes.clone()),
                    secs: ctx.secs,
                    origin: crate::local::CopyOrigin::LocalPreserved,
                });
                writes.push((
                    OpKeys {
                        planner: claiming.clone(),
                        owner: holder,
                        displaced: Some(claiming),
                    },
                    ours,
                    Body::inline(theirs),
                    Expect::Is(hash),
                ));
                notices.push(Notice::new(
                    Some(pushes[index].key.clone()),
                    KeyKind::FolderMerge,
                    "a folder claim merged into the taken fold".to_owned(),
                ));
                drop.push(index);
            }
        }
    }
    for index in drop.into_iter().rev() {
        pushes.remove(index);
    }
}
