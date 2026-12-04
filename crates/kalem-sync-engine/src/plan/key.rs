use super::*;

pub(super) fn adopt_file(
    key: &Key,
    version: &Version,
    meta: &crate::meta::FileMeta,
) -> (Key, Entry) {
    (
        key.clone(),
        Entry {
            path: meta.path.clone(),
            version: version.clone(),
            stamp: meta.stamp.clone(),
            base: Base::Live {
                blake3: meta.blake3,
                size: meta.size,
            },
            ident: meta.ident.clone(),
            sealed_size: None,
        },
    )
}

pub(super) fn adopt_tomb(
    key: &Key,
    version: &Version,
    meta: &crate::meta::TombMeta,
) -> (Key, Entry) {
    (
        key.clone(),
        Entry {
            path: meta.path.clone(),
            version: version.clone(),
            stamp: meta.stamp.clone(),
            base: Base::Tomb,
            ident: meta.ident.clone(),
            sealed_size: None,
        },
    )
}

#[allow(clippy::too_many_arguments)]
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 761 lines and complexity 58"
)]
pub(super) fn plan_key(
    key: &Key,
    state: &SyncState,
    local: &LocalView,
    remote: &RemoteView,
    vault: &VaultKeys,
    config: &Config,
    ctx: &PlanCtx,
    local_bytes: &BTreeMap<String, Vec<u8>>,
    holder_map: &BTreeMap<Ident, String>,
    verdicts: &BTreeMap<String, scope::ScopeVerdict>,
    entry_paths: &BTreeSet<String>,
    placed: &BTreeMap<Key, self::types::Placed>,
    layout_objects: &BTreeMap<Key, LayoutObject>,
    frozen: &BTreeSet<Key>,
) -> KeyDecision {
    let mut out = KeyDecision {
        copies: Vec::new(),
        renames: Vec::new(),
        removes: Vec::new(),
        writes: Vec::new(),
        pushes: Vec::new(),
        adopts: Vec::new(),
        pendings: Vec::new(),
        holds: Vec::new(),
        notices: Vec::new(),
        ask: None,
        key_change: false,
        opaque_gain: false,
        reid_drop: None,
    };
    let entry = state.entries.get(key);
    let local_path = scope::local_for_key(key, local, state, vault, holder_map, verdicts);
    let remote_object = remote.objects.get(key);
    let repair_known_copy =
        remote_object.is_some_and(|object| verify::known_copy_rollback(key, state, object));
    if !ctx.first_sync && local.stashes.contains_key(key) {
        out.holds.push((key.clone(), Hold::Unplaced));
        out.notices.push(Notice::new(
            Some(key.clone()),
            KeyKind::StashHome,
            "a stashed file is on its way home".to_owned(),
        ));
        return out;
    }
    if frozen.contains(key) {
        out.holds.push((key.clone(), Hold::Frozen));
        out.notices.push(Notice::new(
            Some(key.clone()),
            KeyKind::FrozenBehindHeld,
            "the key is frozen behind a held name".to_owned(),
        ));
        name_frozen_wait(&mut out.pendings, state, remote, key);
        return out;
    }
    if let Some(object) = remote_object
        && let Some(held) = r1_gate(key, state, object, vault, config, repair_known_copy)
    {
        out.pendings.push((key.clone(), held.pending));
        for hold in held.holds {
            out.holds.push((key.clone(), hold));
        }
        out.notices.push(Notice::new(
            Some(key.clone()),
            held.kind,
            held.notice.to_owned(),
        ));
        return out;
    }
    if state.history.has_heads()
        && verify::floor_unmet(key, state, remote)
        && !verify::copy_known(key, state)
        && let Some(entry) = entry
        && let Some(RemoteObject::Same { version }) = remote_object
        && version == &entry.version
    {
        if ctx.older_consent.contains(key) {
            if let Some(path) = &local_path
                && let Some(found) = local.files.get(path)
                && let Some(hash) = found.blake3
                && is_same(path, Some(hash), entry, local.case_insensitive)
                && !is_held(path, local, state, key, ctx, holder_map)
            {
                let bytes = local_bytes.get(path).map(Vec::as_slice);
                if !send_check(path, bytes, entry.ident.as_ref(), config) {
                    out.holds.push((key.clone(), Hold::Unparseable));
                    return out;
                }
                let sent = layout::send_path(path, layout_objects, local.case_insensitive);
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Reupload,
                    cond: Cond::IfMatch(entry.version.clone()),
                    path: sent,
                    blake3: Some(hash),
                    size: Some(found.size),
                    ident: entry.ident.clone(),
                    base: Some(entry.stamp.clone()),
                });
                return out;
            }
        } else {
            let has_local_side = local_path.is_some() || matches!(entry.base, Base::Live { .. });
            out.holds.push((key.clone(), Hold::Frozen));
            if ctx.rollback_reread_confirmed.contains(key) {
                if has_local_side {
                    out.ask = Some(Ask::OlderCopy {
                        key: key.clone(),
                        present: true,
                    });
                }
                out.notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::OlderCopy,
                    "only an older copy is left".to_owned(),
                ));
            } else {
                out.notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::OldCopy,
                    "the storage served an old copy".to_owned(),
                ));
            }
            return out;
        }
    }
    if repair_known_copy && let (Some(entry), Some(object)) = (entry, remote_object) {
        out.pendings.push((
            key.clone(),
            Pending {
                version: object.version().clone(),
                hold: None,
            },
        ));
        let escalated = ctx
            .doubts
            .get(key)
            .is_some_and(|since| ctx.now.as_u64() >= since.as_u64().saturating_add(60_000));
        if !ctx.stale_doubts.contains(key)
            && escalated
            && ctx.rollback_reread_confirmed.contains(key)
            && matches!(entry.base, Base::Live { .. })
            && !state
                .parked
                .contains_key(&(key.clone(), crate::model::Lane::Writes))
            && !state.applying.contains_key(key)
            && let Some(path) = &local_path
            && let Some(found) = local.files.get(path)
            && let Some(hash) = found.blake3
            && !is_held(path, local, state, key, ctx, holder_map)
        {
            let bytes = local_bytes.get(path).map(Vec::as_slice);
            if !send_check(path, bytes, entry.ident.as_ref(), config) {
                out.holds.push((key.clone(), Hold::Unparseable));
                return out;
            }
            if let RemoteObject::File { meta, content, .. } = object
                && meta.blake3 != hash
            {
                out.copies.push(ApplyOp::Copy {
                    original: path.clone(),
                    bytes: Body::inline(content.clone()),
                    secs: ctx.secs,
                    origin: crate::local::CopyOrigin::OtherPreserved,
                });
            }
            out.pushes.push(Push {
                key: key.clone(),
                reason: PushReason::Reupload,
                cond: Cond::IfMatch(object.version().clone()),
                path: layout::send_path(path, layout_objects, local.case_insensitive),
                blake3: Some(hash),
                size: Some(found.size),
                ident: entry.ident.clone(),
                base: Some(entry.stamp.clone()),
            });
        } else {
            out.notices.push(Notice::new(
                Some(key.clone()),
                KeyKind::OldCopy,
                "the storage served an old copy".to_owned(),
            ));
        }
        return out;
    }
    if let Some(record) = state.applying.get(key) {
        match applying::settle(record, local, local.case_insensitive) {
            applying::Settled::Adopt if applying::can_adopt(record, entry, remote_object) => {
                if let Some(object) = remote_object
                    && object.version() == &record.version
                {
                    match object {
                        RemoteObject::File { version, meta, .. } => {
                            out.adopts.push(adopt_file(key, version, meta));
                        }
                        RemoteObject::Tomb { version, meta } => {
                            out.adopts.push(adopt_tomb(key, version, meta));
                        }
                        _ => {}
                    }
                    return out;
                }
                if let Some((path, hash)) = record.states.last() {
                    let base = match hash {
                        Some(found) => Base::Live {
                            blake3: *found,
                            size: local.files.get(path).map(|e| e.size).unwrap_or(0),
                        },
                        None => Base::Tomb,
                    };
                    let adopted = Entry {
                        path: path.clone(),
                        version: record.version.clone(),
                        stamp: record.stamp.clone(),
                        base,
                        ident: entry.and_then(|e| e.ident.clone()),
                        sealed_size: None,
                    };
                    let fetched_newer =
                        remote_object.is_some_and(|o| o.version() != &record.version);
                    if fetched_newer {
                        let mut again = state.clone();
                        again.entries.insert(key.clone(), adopted.clone());
                        again.applying.remove(key);
                        let re = plan_key(
                            key,
                            &again,
                            local,
                            remote,
                            vault,
                            config,
                            ctx,
                            local_bytes,
                            holder_map,
                            verdicts,
                            entry_paths,
                            placed,
                            layout_objects,
                            frozen,
                        );
                        if re.adopts.is_empty() {
                            out.adopts.push((key.clone(), adopted));
                        }
                        out.copies.extend(re.copies);
                        out.renames.extend(re.renames);
                        out.removes.extend(re.removes);
                        out.writes.extend(re.writes);
                        out.pushes.extend(re.pushes);
                        out.adopts.extend(re.adopts);
                        out.pendings.extend(re.pendings);
                        out.holds.extend(re.holds);
                        out.notices.extend(re.notices);
                        out.key_change |= re.key_change;
                        out.opaque_gain |= re.opaque_gain;
                        if out.ask.is_none() {
                            out.ask = re.ask;
                        }
                        return out;
                    }
                    out.adopts.push((key.clone(), adopted));
                    return out;
                }
            }
            applying::Settled::Adopt | applying::Settled::Same => {}
            applying::Settled::Writer => {}
        }
    }
    if entry.is_none() && ctx.stale_doubts.contains(key) {
        out.holds.push((key.clone(), Hold::Frozen));
        out.notices.push(Notice::new(
            Some(key.clone()),
            KeyKind::ContradictedWaitsFetch,
            "a contradicted key waits for the fetch".to_owned(),
        ));
        return out;
    }
    let target = placed.get(key).map(|p| p.path.clone());
    if let Some(object) = remote_object {
        let stamp = match object {
            RemoteObject::File { meta, .. } => Some(&meta.stamp),
            RemoteObject::Tomb { meta, .. } => Some(&meta.stamp),
            _ => None,
        };
        if let Some(found) = stamp
            && clash::own_write(found, entry, &ctx.resend, &state.device, state.lease)
        {
            match object {
                RemoteObject::File { version, meta, .. } => {
                    out.adopts.push(adopt_file(key, version, meta));
                }
                RemoteObject::Tomb { version, meta } => {
                    out.adopts.push(adopt_tomb(key, version, meta));
                }
                _ => {}
            }
            return out;
        }
    }
    if let Some(entry) = entry
        && let Some(path) = &local_path
        && let Some(found) = local.files.get(path)
        && let Some(object) = remote_object
    {
        let settled_same = state.applying.get(key).is_some_and(|record| {
            applying::settles_unchanged(record, path, found.blake3, entry, local)
        });
        let local_same = settled_same || is_same(path, found.blake3, entry, local.case_insensitive);
        if local_same {
            match object {
                RemoteObject::File { version, meta, .. }
                    if matches!(entry.base, Base::Live { blake3, .. } if meta.blake3 == blake3)
                        && same_path(&meta.path, &entry.path, local.case_insensitive)
                        && meta.stamp >= entry.stamp
                        && object.version() != &entry.version =>
                {
                    out.adopts.push(adopt_file(key, version, meta));
                    return out;
                }
                RemoteObject::Tomb { version, meta }
                    if matches!(entry.base, Base::Tomb)
                        && same_path(&meta.path, &entry.path, local.case_insensitive)
                        && meta.stamp >= entry.stamp
                        && object.version() != &entry.version =>
                {
                    out.adopts.push(adopt_tomb(key, version, meta));
                    return out;
                }
                _ => {}
            }
        }
    }
    if let Some(entry) = entry
        && let Base::Live { .. } | Base::Tomb = entry.base
        && let Some(object) = remote_object
        && object.version() != &entry.version
    {
        let (stamp, base) = match object {
            RemoteObject::File { meta, .. } => (&meta.stamp, &meta.base),
            RemoteObject::Tomb { meta, .. } => (&meta.stamp, &meta.base),
            _ => return out,
        };
        let same_bytes = match (object, &entry.base) {
            (RemoteObject::File { meta, .. }, Base::Live { blake3, .. }) => {
                meta.blake3 == *blake3 && same_path(&meta.path, &entry.path, local.case_insensitive)
            }
            (RemoteObject::Tomb { .. }, Base::Tomb) => true,
            _ => false,
        };
        if verify::same_stamp(stamp, &entry.stamp) && same_bytes {
            match object {
                RemoteObject::File { version, meta, .. } => {
                    out.adopts.push(adopt_file(key, version, meta));
                }
                RemoteObject::Tomb { version, meta } => {
                    out.adopts.push(adopt_tomb(key, version, meta));
                }
                _ => {}
            }
            return out;
        }
        if !verify::descends(stamp, base, &entry.stamp, ctx.require_base) {
            if ctx.stale_doubts.contains(key) {
                out.pendings.push((
                    key.clone(),
                    Pending {
                        version: object.version().clone(),
                        hold: None,
                    },
                ));
                out.notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::OldCopy,
                    "the storage served an old copy".to_owned(),
                ));
                return out;
            }
            let t0 = ctx.doubts.get(key).copied().unwrap_or(ctx.now);
            let escalated = ctx.doubts.contains_key(key)
                && ctx.now.as_u64() >= t0.as_u64().saturating_add(60_000);
            if !escalated {
                out.pendings.push((
                    key.clone(),
                    Pending {
                        version: object.version().clone(),
                        hold: None,
                    },
                ));
                out.notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::OldCopy,
                    "the storage served an old copy".to_owned(),
                ));
                return out;
            }
            match (&entry.base, object) {
                (
                    Base::Live { .. },
                    RemoteObject::File {
                        version,
                        meta,
                        content,
                    },
                ) => {
                    let found = local_path.as_ref().and_then(|p| local.files.get(p));
                    let hash = found.and_then(|e| e.blake3);
                    let held_here = local_path
                        .as_ref()
                        .is_some_and(|p| is_held(p, local, state, key, ctx, holder_map));
                    match (local_path.as_ref(), hash) {
                        (Some(path), Some(hash)) if !held_here => {
                            let bytes = local_bytes.get(path).map(Vec::as_slice);
                            if !send_check(path, bytes, entry.ident.as_ref(), config) {
                                out.holds.push((key.clone(), Hold::Unparseable));
                                return out;
                            }
                            if meta.blake3 != hash {
                                out.copies.push(ApplyOp::Copy {
                                    original: path.clone(),
                                    bytes: Body::inline(content.clone()),
                                    secs: ctx.secs,
                                    origin: crate::local::CopyOrigin::OtherPreserved,
                                });
                            }
                            let sent =
                                layout::send_path(path, layout_objects, local.case_insensitive);
                            out.pushes.push(Push {
                                key: key.clone(),
                                reason: PushReason::Doubt,
                                cond: Cond::IfMatch(version.clone()),
                                path: sent,
                                blake3: Some(hash),
                                size: found.map(|e| e.size),
                                ident: entry.ident.clone(),
                                base: Some(meta.stamp.clone()),
                            });
                        }
                        (Some(path), Some(hash)) => {
                            debug_assert!(held_here);
                            let Some(ours) = local_bytes.get(path) else {
                                out.holds.push((
                                    key.clone(),
                                    hold_of(path, local, state, key, ctx, holder_map, verdicts),
                                ));
                                return out;
                            };
                            out.copies.push(ApplyOp::Copy {
                                original: path.clone(),
                                bytes: Body::inline(ours.clone()),
                                secs: ctx.secs,
                                origin: crate::local::CopyOrigin::LocalPreserved,
                            });
                            held_lands_theirs(
                                &mut out,
                                key,
                                path,
                                target.clone().unwrap_or_else(|| meta.path.clone()),
                                hash,
                                content.clone(),
                            );
                            out.adopts.push(adopt_file(key, version, meta));
                            out.holds.push((
                                key.clone(),
                                hold_of(path, local, state, key, ctx, holder_map, verdicts),
                            ));
                        }
                        _ => {
                            out.pendings.push((
                                key.clone(),
                                Pending {
                                    version: version.clone(),
                                    hold: None,
                                },
                            ));
                            out.notices.push(Notice::new(
                                Some(key.clone()),
                                KeyKind::OldCopy,
                                "the storage served an old copy".to_owned(),
                            ));
                        }
                    }
                    return out;
                }
                (
                    Base::Tomb,
                    RemoteObject::File {
                        version,
                        meta,
                        content,
                    },
                ) => {
                    let found = local_path.as_ref().and_then(|p| local.files.get(p));
                    let hash = found.and_then(|e| e.blake3);
                    let held_here = local_path
                        .as_ref()
                        .is_some_and(|p| is_held(p, local, state, key, ctx, holder_map));
                    match (local_path.as_ref(), hash) {
                        (None, _) => {
                            let at = target.clone().unwrap_or_else(|| meta.path.clone());
                            out.writes.push((
                                key.clone(),
                                at,
                                Body::inline(content.clone()),
                                Expect::Absent,
                            ));
                            out.adopts.push(adopt_file(key, version, meta));
                        }
                        (Some(path), Some(hash)) if !held_here => {
                            let bytes = local_bytes.get(path).map(Vec::as_slice);
                            if !send_check(path, bytes, entry.ident.as_ref(), config) {
                                out.holds.push((key.clone(), Hold::Unparseable));
                                return out;
                            }
                            if meta.blake3 != hash {
                                out.copies.push(ApplyOp::Copy {
                                    original: path.clone(),
                                    bytes: Body::inline(content.clone()),
                                    secs: ctx.secs,
                                    origin: crate::local::CopyOrigin::OtherPreserved,
                                });
                            }
                            let sent =
                                layout::send_path(path, layout_objects, local.case_insensitive);
                            out.pushes.push(Push {
                                key: key.clone(),
                                reason: PushReason::Doubt,
                                cond: Cond::IfMatch(version.clone()),
                                path: sent,
                                blake3: Some(hash),
                                size: found.map(|e| e.size),
                                ident: entry.ident.clone(),
                                base: Some(meta.stamp.clone()),
                            });
                        }
                        (Some(path), Some(hash)) => {
                            debug_assert!(held_here);
                            let Some(ours) = local_bytes.get(path) else {
                                out.holds.push((
                                    key.clone(),
                                    hold_of(path, local, state, key, ctx, holder_map, verdicts),
                                ));
                                return out;
                            };
                            out.copies.push(ApplyOp::Copy {
                                original: path.clone(),
                                bytes: Body::inline(ours.clone()),
                                secs: ctx.secs,
                                origin: crate::local::CopyOrigin::LocalPreserved,
                            });
                            held_lands_theirs(
                                &mut out,
                                key,
                                path,
                                target.clone().unwrap_or_else(|| meta.path.clone()),
                                hash,
                                content.clone(),
                            );
                            out.adopts.push(adopt_file(key, version, meta));
                            out.holds.push((
                                key.clone(),
                                hold_of(path, local, state, key, ctx, holder_map, verdicts),
                            ));
                        }
                        _ => {
                            out.pendings.push((
                                key.clone(),
                                Pending {
                                    version: version.clone(),
                                    hold: None,
                                },
                            ));
                            out.notices.push(Notice::new(
                                Some(key.clone()),
                                KeyKind::OldCopy,
                                "the storage served an old copy".to_owned(),
                            ));
                        }
                    }
                    return out;
                }
                (Base::Live { .. }, RemoteObject::Tomb { meta, .. }) => {
                    let found = local_path.as_ref().and_then(|p| local.files.get(p));
                    let hash = found.and_then(|e| e.blake3);
                    match (local_path.as_ref(), hash) {
                        (Some(path), Some(hash)) => {
                            if is_held(path, local, state, key, ctx, holder_map) {
                                out.holds.push((
                                    key.clone(),
                                    hold_of(path, local, state, key, ctx, holder_map, verdicts),
                                ));
                                out.notices.push(Notice::new(
                                    Some(key.clone()),
                                    KeyKind::OldCopy,
                                    "the storage served an old copy".to_owned(),
                                ));
                                return out;
                            }
                            let bytes = local_bytes.get(path).map(Vec::as_slice);
                            if !send_check(path, bytes, entry.ident.as_ref(), config) {
                                out.holds.push((key.clone(), Hold::Unparseable));
                                return out;
                            }
                            let sent =
                                layout::send_path(path, layout_objects, local.case_insensitive);
                            out.pushes.push(Push {
                                key: key.clone(),
                                reason: PushReason::Doubt,
                                cond: Cond::IfMatch(object.version().clone()),
                                path: sent,
                                blake3: Some(hash),
                                size: found.map(|e| e.size),
                                ident: entry.ident.clone(),
                                base: Some(meta.stamp.clone()),
                            });
                        }
                        _ => {
                            out.pendings.push((
                                key.clone(),
                                Pending {
                                    version: object.version().clone(),
                                    hold: None,
                                },
                            ));
                            out.notices.push(Notice::new(
                                Some(key.clone()),
                                KeyKind::OldCopy,
                                "the storage served an old copy".to_owned(),
                            ));
                        }
                    }
                    return out;
                }
                (Base::Tomb, RemoteObject::Tomb { version, meta }) => {
                    out.adopts.push(adopt_tomb(key, version, meta));
                    return out;
                }
                _ => return out,
            }
        }
    }
    if let Some(entry) = entry
        && remote_object.is_none()
        && remote.complete
    {
        let t0 = ctx.missing_seen.get(key);
        match t0 {
            None => return out,
            Some(seen) => {
                if ctx.now.as_u64() < seen.as_u64().saturating_add(60_000) {
                    return out;
                }
            }
        }
        if state.history.has_heads()
            && verify::floor_unmet(key, state, remote)
            && !verify::copy_known(key, state)
        {
            if ctx.older_consent.contains(key) {
                if let Some(path) = &local_path
                    && let Some(found) = local.files.get(path)
                    && let Some(hash) = found.blake3
                {
                    if is_held(path, local, state, key, ctx, holder_map) {
                        out.holds.push((
                            key.clone(),
                            hold_of(path, local, state, key, ctx, holder_map, verdicts),
                        ));
                        return out;
                    }
                    let bytes = local_bytes.get(path).map(Vec::as_slice);
                    if !send_check(path, bytes, entry.ident.as_ref(), config) {
                        out.holds.push((key.clone(), Hold::Unparseable));
                        return out;
                    }
                    let sent = layout::send_path(path, layout_objects, local.case_insensitive);
                    out.pushes.push(Push {
                        key: key.clone(),
                        reason: PushReason::Reupload,
                        cond: Cond::IfNoneMatchAny,
                        path: sent,
                        blake3: Some(hash),
                        size: Some(found.size),
                        ident: entry.ident.clone(),
                        base: None,
                    });
                } else {
                    out.holds.push((key.clone(), Hold::Unplaced));
                    out.notices.push(Notice::new(
                        Some(key.clone()),
                        KeyKind::OlderCopy,
                        "only an older copy is left".to_owned(),
                    ));
                }
            } else {
                out.holds.push((key.clone(), Hold::Unplaced));
                if local_path.is_some() {
                    out.ask = Some(Ask::OlderCopy {
                        key: key.clone(),
                        present: false,
                    });
                }
                out.notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::OlderCopy,
                    "only an older copy is left".to_owned(),
                ));
            }
            return out;
        }
        let touched = match (&local_path, &entry.base) {
            (Some(path), Base::Live { .. }) => local
                .files
                .get(path)
                .is_some_and(|found| !is_same(path, found.blake3, entry, local.case_insensitive)),
            (Some(_), Base::Tomb) => true,
            (None, Base::Live { .. }) => false,
            (None, Base::Tomb) => false,
        };
        if touched {
            if let Some(path) = &local_path
                && let Some(found) = local.files.get(path)
                && let Some(hash) = found.blake3
            {
                let sent = layout::send_path(path, layout_objects, local.case_insensitive);
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Reupload,
                    cond: Cond::IfNoneMatchAny,
                    path: sent,
                    blake3: Some(hash),
                    size: Some(found.size),
                    ident: entry.ident.clone(),
                    base: None,
                });
            }
        } else if ctx.missing_reupload.contains(key) {
            if let Some(path) = &local_path
                && let Some(found) = local.files.get(path)
                && let Some(hash) = found.blake3
            {
                let sent = layout::send_path(path, layout_objects, local.case_insensitive);
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Reupload,
                    cond: Cond::IfNoneMatchAny,
                    path: sent,
                    blake3: Some(hash),
                    size: Some(found.size),
                    ident: entry.ident.clone(),
                    base: None,
                });
                out.notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::UploadedAgain,
                    "the missing file is uploaded again".to_owned(),
                ));
            } else {
                out.holds.push((key.clone(), Hold::Unplaced));
            }
        } else {
            out.holds.push((key.clone(), Hold::Unplaced));
            out.ask = Some(Ask::RemoteMissing { key: key.clone() });
            out.notices.push(Notice::new(
                Some(key.clone()),
                KeyKind::RemoteLostObject,
                "the remote lost an object".to_owned(),
            ));
        }
        return out;
    }
    if !local.complete
        && local_path.is_none()
        && let Some(entry) = entry
        && matches!(entry.base, Base::Live { .. })
        && matches!(remote_object, Some(RemoteObject::Tomb { version, .. }) if version != &entry.version)
    {
        return out;
    }
    plan_r5(
        key,
        state,
        local,
        remote,
        vault,
        config,
        ctx,
        local_bytes,
        holder_map,
        verdicts,
        entry_paths,
        placed,
        layout_objects,
        &mut out,
    );
    out
}

pub(super) fn layout_name_with_s(
    key: &Key,
    entry: &Entry,
    layout_objects: &BTreeMap<Key, LayoutObject>,
) -> Option<String> {
    let mut with_s = layout_objects.clone();
    with_s.insert(
        key.clone(),
        LayoutObject {
            path: entry.path.clone(),
            ident: entry.ident.clone(),
            children: Vec::new(),
        },
    );
    layout::layout(&with_s)
        .get(key)
        .map(|placed| placed.path.clone())
}
