use super::*;

#[allow(clippy::too_many_arguments)]
#[allow(
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 366 lines"
)]
pub(super) fn apply_first_answer(
    answer: FirstSyncAnswer,
    local: &LocalView,
    remote: &RemoteView,
    ctx: &PlanCtx,
    local_bytes: &BTreeMap<String, Vec<u8>>,
    send_objects: &BTreeMap<Key, LayoutObject>,
    pairs: &[first::SameNamePair],
    differ_files: &[(Key, String)],
    differ_tombs: &[(Key, String)],
    copies: &mut Vec<(ApplyOp, OpOwners)>,
    renames: &mut Vec<(ApplyOp, OpOwners)>,
    removes: &mut Vec<(ApplyOp, OpOwners)>,
    writes: &mut Vec<(ApplyOp, OpOwners)>,
    pushes: &mut Vec<Push>,
    adopts: &mut Vec<(Key, Entry)>,
    holds: &mut Vec<(Key, Hold)>,
    notices: &mut Vec<Notice>,
    first_sync_prior: &mut BTreeMap<String, String>,
) {
    let ours = |path: &str| -> Option<(B3, Vec<u8>)> {
        let hash = local.files.get(path)?.blake3?;
        let bytes = local_bytes.get(path)?;
        (B3::of(bytes) == hash).then(|| (hash, bytes.clone()))
    };
    let mut unreadable_keys: Vec<Key> = Vec::new();
    for (key, path) in differ_files {
        let Some(RemoteObject::File {
            version,
            meta,
            content,
        }) = remote.objects.get(key)
        else {
            continue;
        };
        let Some((hash, ours_bytes)) = ours(path) else {
            unreadable_keys.push(key.clone());
            continue;
        };
        match answer {
            FirstSyncAnswer::KeepBoth | FirstSyncAnswer::UseSynced => {
                if *path != meta.path {
                    let vacated = renames.iter().any(
                        |(op, _)| matches!(op, ApplyOp::Rename { from, .. } if from == &meta.path),
                    );
                    if (local.files.contains_key(&meta.path) && !vacated)
                        || batch_lands_at(&meta.path, renames, writes)
                    {
                        holds.push((key.clone(), Hold::Unplaced));
                        notices.push(Notice::new(
                            Some(key.clone()),
                            KeyKind::OccupiedTarget,
                            "a target is occupied".to_owned(),
                        ));
                        continue;
                    }
                    renames.push((
                        ApplyOp::Rename {
                            from: path.clone(),
                            to: meta.path.clone(),
                            expect: hash,
                        },
                        OpOwners::File(OpKeys::single(key)),
                    ));
                }
                if answer == FirstSyncAnswer::KeepBoth {
                    copies.push((
                        ApplyOp::Copy {
                            original: meta.path.clone(),
                            bytes: Body::inline(ours_bytes),
                            secs: ctx.secs,
                            origin: crate::local::CopyOrigin::FirstSyncLocal,
                        },
                        OpOwners::Copy(BTreeSet::from([key.clone()])),
                    ));
                } else {
                    first_sync_prior.insert(meta.path.clone(), path.clone());
                }
                writes.push((
                    ApplyOp::Write {
                        path: meta.path.clone(),
                        bytes: Body::inline(content.clone()),
                        expect: Expect::Is(hash),
                    },
                    OpOwners::File(OpKeys::single(key)),
                ));
                adopts.push(adopt_file(key, version, meta));
                notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::FirstSyncInfo,
                    "first sync took the synced copy".to_owned(),
                ));
            }
            FirstSyncAnswer::UseThis => {
                if *path != meta.path {
                    let vacated = renames.iter().any(
                        |(op, _)| matches!(op, ApplyOp::Rename { from, .. } if from == &meta.path),
                    );
                    if (local.files.contains_key(&meta.path) && !vacated)
                        || batch_lands_at(&meta.path, renames, writes)
                    {
                        holds.push((key.clone(), Hold::Unplaced));
                        notices.push(Notice::new(
                            Some(key.clone()),
                            KeyKind::OccupiedTarget,
                            "a target is occupied".to_owned(),
                        ));
                        continue;
                    }
                    renames.push((
                        ApplyOp::Rename {
                            from: path.clone(),
                            to: meta.path.clone(),
                            expect: hash,
                        },
                        OpOwners::File(OpKeys::single(key)),
                    ));
                }
                let found = &local.files[path.as_str()];
                pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Edit,
                    cond: Cond::IfMatch(version.clone()),
                    path: layout::send_path(&meta.path, send_objects, local.case_insensitive),
                    blake3: Some(hash),
                    size: Some(found.size),
                    ident: first_sync_push_ident(&found.ident),
                    base: Some(meta.stamp.clone()),
                });
                notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::FirstSyncInfo,
                    "first sync took this copy".to_owned(),
                ));
            }
        }
    }
    for (key, path) in differ_tombs {
        let Some(RemoteObject::Tomb { version, meta }) = remote.objects.get(key) else {
            continue;
        };
        let Some((hash, ours_bytes)) = ours(path) else {
            unreadable_keys.push(key.clone());
            continue;
        };
        match answer {
            FirstSyncAnswer::KeepBoth => {
                copies.push((
                    ApplyOp::Copy {
                        original: path.clone(),
                        bytes: Body::inline(ours_bytes),
                        secs: ctx.secs,
                        origin: crate::local::CopyOrigin::FirstSyncLocal,
                    },
                    OpOwners::Copy(BTreeSet::from([key.clone()])),
                ));
                removes.push((
                    ApplyOp::Remove {
                        path: path.clone(),
                        expect: hash,
                        proof: batch::proof(key),
                    },
                    OpOwners::File(OpKeys::single(key)),
                ));
                adopts.push(adopt_tomb(key, version, meta));
                notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::FirstSyncInfo,
                    "first sync kept both".to_owned(),
                ));
            }
            FirstSyncAnswer::UseSynced => {
                first_sync_prior.insert(path.clone(), path.clone());
                removes.push((
                    ApplyOp::Remove {
                        path: path.clone(),
                        expect: hash,
                        proof: batch::proof(key),
                    },
                    OpOwners::File(OpKeys::single(key)),
                ));
                adopts.push(adopt_tomb(key, version, meta));
                notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::FirstSyncInfo,
                    "first sync took the synced copy".to_owned(),
                ));
            }
            FirstSyncAnswer::UseThis => {
                let found = &local.files[path.as_str()];
                pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Create,
                    cond: Cond::IfMatch(version.clone()),
                    path: layout::send_path(path, send_objects, local.case_insensitive),
                    blake3: Some(hash),
                    size: Some(found.size),
                    ident: first_sync_push_ident(&found.ident),
                    base: None,
                });
                notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::FirstSyncInfo,
                    "first sync took this copy".to_owned(),
                ));
            }
        }
    }
    for pair in pairs {
        match remote.objects.get(&pair.remote_key) {
            Some(RemoteObject::File {
                version,
                meta,
                content,
            }) => match answer {
                FirstSyncAnswer::KeepBoth => {
                    notices.push(Notice::new(
                        Some(pair.remote_key.clone()),
                        KeyKind::ClaimWaitsLayout,
                        "a pair waits for layout".to_owned(),
                    ));
                }
                FirstSyncAnswer::UseSynced => {
                    let Some((hash, _)) = ours(&pair.local_path) else {
                        unreadable_keys.push(pair.remote_key.clone());
                        continue;
                    };
                    if pair.local_path != meta.path {
                        if local.files.contains_key(&meta.path) {
                            holds.push((pair.remote_key.clone(), Hold::Unplaced));
                            notices.push(Notice::new(
                                Some(pair.remote_key.clone()),
                                KeyKind::OccupiedTarget,
                                "a target is occupied".to_owned(),
                            ));
                            continue;
                        }
                        renames.push((
                            ApplyOp::Rename {
                                from: pair.local_path.clone(),
                                to: meta.path.clone(),
                                expect: hash,
                            },
                            OpOwners::File(OpKeys {
                                planner: pair.remote_key.clone(),
                                owner: pair.remote_key.clone(),
                                displaced: Some(pair.local_key.clone()),
                            }),
                        ));
                    }
                    first_sync_prior.insert(meta.path.clone(), pair.local_path.clone());
                    writes.push((
                        ApplyOp::Write {
                            path: meta.path.clone(),
                            bytes: Body::inline(content.clone()),
                            expect: Expect::Is(hash),
                        },
                        OpOwners::File(OpKeys {
                            planner: pair.remote_key.clone(),
                            owner: pair.remote_key.clone(),
                            displaced: Some(pair.local_key.clone()),
                        }),
                    ));
                    adopts.push(adopt_file(&pair.remote_key, version, meta));
                    notices.push(Notice::new(
                        Some(pair.remote_key.clone()),
                        KeyKind::FirstSyncInfo,
                        "first sync took the synced copy".to_owned(),
                    ));
                }
                FirstSyncAnswer::UseThis => {
                    pushes.push(Push {
                        key: pair.remote_key.clone(),
                        reason: PushReason::Delete,
                        cond: Cond::IfMatch(version.clone()),
                        path: meta.path.clone(),
                        blake3: None,
                        size: None,
                        ident: meta.ident.clone(),
                        base: Some(meta.stamp.clone()),
                    });
                    let found = &local.files[pair.local_path.as_str()];
                    if let Some(hash) = found.blake3 {
                        pushes.push(Push {
                            key: pair.local_key.clone(),
                            reason: PushReason::Create,
                            cond: Cond::IfNoneMatchAny,
                            path: layout::send_path(
                                &pair.local_path,
                                send_objects,
                                local.case_insensitive,
                            ),
                            blake3: Some(hash),
                            size: Some(found.size),
                            ident: first_sync_push_ident(&found.ident),
                            base: None,
                        });
                    }
                    notices.push(Notice::new(
                        Some(pair.remote_key.clone()),
                        KeyKind::FirstSyncInfo,
                        "first sync took this copy".to_owned(),
                    ));
                }
            },
            Some(RemoteObject::Tomb { version, meta }) => {
                if answer == FirstSyncAnswer::UseThis {
                    let found = &local.files[pair.local_path.as_str()];
                    if let Some(hash) = found.blake3 {
                        pushes.push(Push {
                            key: pair.local_key.clone(),
                            reason: PushReason::Create,
                            cond: Cond::IfNoneMatchAny,
                            path: layout::send_path(
                                &pair.local_path,
                                send_objects,
                                local.case_insensitive,
                            ),
                            blake3: Some(hash),
                            size: Some(found.size),
                            ident: first_sync_push_ident(&found.ident),
                            base: None,
                        });
                    }
                    adopts.push(adopt_tomb(&pair.remote_key, version, meta));
                    notices.push(Notice::new(
                        Some(pair.remote_key.clone()),
                        KeyKind::FirstSyncInfo,
                        "first sync took this copy".to_owned(),
                    ));
                    continue;
                }
                let Some((hash, ours_bytes)) = ours(&pair.local_path) else {
                    unreadable_keys.push(pair.remote_key.clone());
                    continue;
                };
                if answer == FirstSyncAnswer::KeepBoth {
                    copies.push((
                        ApplyOp::Copy {
                            original: pair.local_path.clone(),
                            bytes: Body::inline(ours_bytes),
                            secs: ctx.secs,
                            origin: crate::local::CopyOrigin::FirstSyncLocal,
                        },
                        OpOwners::Copy(BTreeSet::from([pair.remote_key.clone()])),
                    ));
                } else {
                    first_sync_prior.insert(pair.local_path.clone(), pair.local_path.clone());
                }
                removes.push((
                    ApplyOp::Remove {
                        path: pair.local_path.clone(),
                        expect: hash,
                        proof: batch::proof(&pair.remote_key),
                    },
                    OpOwners::File(OpKeys {
                        planner: pair.remote_key.clone(),
                        owner: pair.remote_key.clone(),
                        displaced: Some(pair.local_key.clone()),
                    }),
                ));
                adopts.push(adopt_tomb(&pair.remote_key, version, meta));
                notices.push(Notice::new(
                    Some(pair.remote_key.clone()),
                    KeyKind::FirstSyncInfo,
                    "first sync took the synced copy".to_owned(),
                ));
            }
            _ => {
                notices.push(Notice::new(
                    Some(pair.remote_key.clone()),
                    KeyKind::ClaimWaitsLayout,
                    "a pair waits for layout".to_owned(),
                ));
            }
        }
    }
    for key in unreadable_keys {
        holds.push((key.clone(), Hold::Unparseable));
        notices.push(Notice::new(
            Some(key.clone()),
            KeyKind::UnreadableFile,
            "an unreadable file waits".to_owned(),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn same_under_first_sync_tomb(
    key: &Key,
    entry: &Entry,
    remote: Option<&RemoteObject>,
    state: &SyncState,
    local: &LocalView,
    vault: &VaultKeys,
    ctx: &PlanCtx,
    local_bytes: &BTreeMap<String, Vec<u8>>,
    holder_map: &BTreeMap<Ident, String>,
    verdicts: &BTreeMap<String, scope::ScopeVerdict>,
) -> Option<(ApplyOp, Entry)> {
    let Some(RemoteObject::Tomb { version, meta }) = remote else {
        return None;
    };
    let Base::Live { blake3: base, .. } = entry.base else {
        return None;
    };
    if ctx.first_answer != Some(FirstSyncAnswer::KeepBoth)
        || version == &entry.version
        || !verify::descends(&meta.stamp, &meta.base, &entry.stamp, ctx.require_base)
    {
        return None;
    }
    let path = scope::local_for_key(key, local, state, vault, holder_map, verdicts)?;
    if matches!(
        verdicts.get(&path),
        Some(scope::ScopeVerdict::UnsafeName | scope::ScopeVerdict::Shadowed)
    ) || is_held(&path, local, state, key, ctx, holder_map)
    {
        return None;
    }
    let hash = local.files.get(&path)?.blake3?;
    if hash == base {
        return None;
    }
    let bytes = local_bytes
        .get(&path)
        .filter(|bytes| B3::of(bytes) == hash)?;
    let record = state.applying.get(key);
    let placement = record.is_some_and(|record| {
        applying::matches_placement(record, &path, Some(hash), local.case_insensitive)
            || applying::matches_edit_rename(record, &path, Some(hash), entry, local)
    });
    r5::same_against_tomb(
        (&path, hash),
        entry,
        Some(bytes),
        placement,
        record,
        &ctx.eol_forms,
    )
    .then(|| {
        (
            ApplyOp::Remove {
                path,
                expect: hash,
                proof: batch::proof(key),
            },
            adopt_tomb(key, version, meta).1,
        )
    })
}

#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn keep_them_reid(
    old_key: &Key,
    old_version: &Version,
    old_meta: &crate::meta::FileMeta,
    old_content: &[u8],
    new_path: &str,
    new_bytes: &[u8],
    new_hash: B3,
    secs: u64,
) -> Vec<ApplyOp> {
    let mut ops = Vec::new();
    if !first::differs_only_in_id_line(new_bytes, old_content) {
        ops.push(ApplyOp::Copy {
            original: new_path.to_owned(),
            bytes: Body::inline(new_bytes.to_vec()),
            secs,
            origin: crate::local::CopyOrigin::FirstSyncLocal,
        });
    }
    ops.push(ApplyOp::Write {
        path: new_path.to_owned(),
        bytes: Body::inline(old_content.to_vec()),
        expect: Expect::Is(new_hash),
    });
    let _ = (old_key, old_version, old_meta);
    ops
}
