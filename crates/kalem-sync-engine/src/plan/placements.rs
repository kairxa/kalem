use super::*;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 200 lines and complexity 27"
)]
pub(super) fn plan_placements(
    state: &SyncState,
    local: &LocalView,
    remote: &RemoteView,
    vault: &VaultKeys,
    ctx: &PlanCtx,
    placed: &BTreeMap<Key, self::types::Placed>,
    layout_objects: &BTreeMap<Key, LayoutObject>,
    found: &BTreeSet<String>,
    holder_map: &BTreeMap<Ident, String>,
    verdicts: &BTreeMap<String, scope::ScopeVerdict>,
    local_bytes: &BTreeMap<String, Vec<u8>>,
    config: &Config,
    unplaceable: &BTreeSet<Key>,
    planned_pushes: &[Push],
) -> (
    Vec<(Key, String, String, B3)>,
    Vec<(Key, String, Body, Expect)>,
    Vec<Push>,
    Vec<(Key, Hold)>,
    Vec<Notice>,
) {
    let mut renames = Vec::new();
    let mut writes = Vec::new();
    let mut pushes = Vec::new();
    let mut holds = Vec::new();
    let mut notices = Vec::new();
    for (key, at) in placed {
        if at.kind == PlaceKind::Merge {
            continue;
        }
        if unplaceable.contains(key) {
            continue;
        }
        let Some(entry) = state.entries.get(key) else {
            continue;
        };
        if let Some(exiled) = scope::exile_of(key, local, state, vault) {
            let waits = layout::dir_prefix_folds(&entry.path).iter().any(|prefix| {
                let id = dir_collision(prefix);
                found.contains(&id)
                    && !ctx
                        .collisions
                        .get(&id)
                        .is_some_and(|t0| settled(*t0, ctx.now))
            });
            if !waits
                && remote
                    .objects
                    .get(key)
                    .is_none_or(|object| object.version() == &entry.version)
                && !is_held(&exiled, local, state, key, ctx, holder_map)
                && let Some(hash) = local.files.get(&exiled).and_then(|found| found.blake3)
            {
                renames.push((key.clone(), exiled, entry.path.clone(), hash));
            }
            continue;
        }
        if entry.path == at.path {
            continue;
        }
        if remote
            .objects
            .get(key)
            .is_some_and(|object| object.version() != &entry.version)
        {
            continue;
        }
        if at.kind == PlaceKind::Keep {
            let layout_path = layout_objects
                .get(key)
                .map(|o| o.path.as_str())
                .unwrap_or(&entry.path);
            let waits = layout::dir_prefix_folds(layout_path).iter().any(|prefix| {
                let id = dir_collision(prefix);
                found.contains(&id)
                    && !ctx
                        .collisions
                        .get(&id)
                        .is_some_and(|t0| settled(*t0, ctx.now))
            });
            if waits {
                continue;
            }
        }
        let fold = fold_path(
            &layout_objects
                .get(key)
                .map(|o| o.path.clone())
                .unwrap_or_default(),
        );
        let id = file_collision(&fold);
        if found.contains(&id) {
            let settled_now = ctx
                .collisions
                .get(&id)
                .is_some_and(|t0| settled(*t0, ctx.now));
            if !settled_now {
                continue;
            }
        }
        if let Some(RemoteObject::Tomb { .. }) = remote.objects.get(key) {
            continue;
        }
        {
            let local_path = scope::local_for_key(key, local, state, vault, holder_map, verdicts);
            if let (Some(path), Base::Live { .. }) = (local_path, entry.base)
                && !same_path(&path, &entry.path, local.case_insensitive)
                && fold_path(&at.path) != fold_path(&path)
            {
                continue;
            }
        }
        if scope::another_live_entry_at(key, &at.path, state, local) {
            holds.push((key.clone(), Hold::Unplaced));
            continue;
        }
        let local_path = scope::local_for_key(key, local, state, vault, holder_map, verdicts);
        match local_path {
            Some(path) => {
                let at_target = path == at.path;
                if at_target
                    && !(local.files[&path].blake3.is_some_and(|hash| {
                        matches!(entry.base, Base::Live { blake3, .. } if hash == blake3)
                            && state.applying.get(key).is_some_and(|record| {
                                applying::matches_placement(
                                    record,
                                    &path,
                                    Some(hash),
                                    local.case_insensitive,
                                ) || (at.kind == PlaceKind::Keep
                                    && applying::matches_keep_respell(
                                        record,
                                        entry,
                                        &path,
                                        hash,
                                        local.case_insensitive,
                                    ))
                            })
                    }) && !planned_pushes.iter().any(|push| &push.key == key))
                {
                    continue;
                }
                if let Some(hash) = local.files.get(&path).and_then(|found| found.blake3)
                    && matches!(entry.base, Base::Live { blake3, .. } if hash != blake3)
                    && state.applying.get(key).is_some_and(|record| {
                        applying::matches_placement(
                            record,
                            &path,
                            Some(hash),
                            local.case_insensitive,
                        )
                    })
                {
                    continue;
                }
                if is_held(&path, local, state, key, ctx, holder_map) {
                    holds.push((key.clone(), Hold::Unplaced));
                    continue;
                }
                if local_bytes
                    .get(&path)
                    .is_some_and(|bytes| blob_is_parked(bytes, state, vault, config))
                {
                    holds.push((key.clone(), Hold::Frozen));
                    notices.push(Notice::new(
                        Some(key.clone()),
                        KeyKind::BlobParked,
                        "its blob is parked until it fits".to_owned(),
                    ));
                    continue;
                }
                if (config.scope)(&path) != (config.scope)(&at.path) {
                    let rekeys = if (config.scope)(&at.path) {
                        local_bytes
                            .get(&path)
                            .and_then(|bytes| (config.id_line)(&at.path, bytes))
                            .is_some_and(|id| vault.key_of(&at.path, &IdentOf::Id(id)) != *key)
                    } else {
                        vault.key_of(&at.path, &IdentOf::Out) != *key
                    };
                    if rekeys {
                        holds.push((key.clone(), Hold::Unplaced));
                        notices.push(Notice::new(
                            Some(key.clone()),
                            KeyKind::CaseFolder,
                            "a folder differs from another only by capitals".to_owned(),
                        ));
                        continue;
                    }
                }
                if let Some(found) = local.files.get(&path)
                    && let Some(hash) = found.blake3
                {
                    let same = same_path(&path, &at.path, true) && local.case_insensitive;
                    if !at_target && !same {
                        renames.push((key.clone(), path.clone(), at.path.clone(), hash));
                    }
                    pushes.push(Push {
                        key: key.clone(),
                        reason: PushReason::Place,
                        cond: Cond::IfMatch(entry.version.clone()),
                        path: at.path.clone(),
                        blake3: Some(hash),
                        size: Some(found.size),
                        ident: entry.ident.clone(),
                        base: Some(entry.stamp.clone()),
                    });
                    notices.push(Notice::new(
                        Some(key.clone()),
                        KeyKind::PlacedAfterGrace,
                        "placed after the grace".to_owned(),
                    ));
                }
            }
            None => {
                let _ = &mut writes;
                let _ = &mut holds;
            }
        }
    }
    (renames, writes, pushes, holds, notices)
}

pub(super) fn batch_lands_at(
    path: &str,
    renames: &[(ApplyOp, OpOwners)],
    writes: &[(ApplyOp, OpOwners)],
) -> bool {
    let fold = fold_path(path);
    renames
        .iter()
        .any(|(op, _)| matches!(op, ApplyOp::Rename { to, .. } if fold_path(to) == fold))
        || writes.iter().any(|(op, _)| {
            matches!(op, ApplyOp::Write { path: at, expect: Expect::Absent, .. } if fold_path(at) == fold)
        })
}
