mod remote_rows;
use remote_rows::*;

mod eol;
pub(crate) use eol::eol_forms_of;
#[cfg(any(test, feature = "sim"))]
pub(crate) use eol::{eol_to_crlf, eol_to_lf};
pub(super) use eol::{is_eol_flip, respells, same_against_tomb};

mod identity;
use identity::*;

use super::*;

#[allow(clippy::too_many_arguments)]
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 1009 lines and complexity 74"
)]
pub(super) fn plan_r5(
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
    out: &mut KeyDecision,
) {
    let entry = state.entries.get(key);
    let local_path = scope::local_for_key(key, local, state, vault, holder_map, verdicts);
    let remote_object = remote.objects.get(key);
    let view_complete = remote.complete;
    let at = placed.get(key).map(|p| p.path.clone());
    let held_path = |path: &str| is_held(path, local, state, key, ctx, holder_map);
    if let Some(entry) = entry
        && entry.ident.is_some()
        && let Some(path) = &local_path
        && path == &entry.path
        && scope::is_unknown(path, local, holder_map)
    {
        match remote_object {
            Some(RemoteObject::File {
                version,
                meta,
                content,
            }) if version != &entry.version => {
                if local.files.get(path).and_then(|e| e.blake3).is_none() {
                    out.holds.push((key.clone(), Hold::Unparseable));
                    return;
                }
                if let Some(found) = local.files.get(path)
                    && let Base::Live { blake3, .. } = entry.base
                    && found.blake3 == Some(blake3)
                {
                    if meta.blake3 != blake3 || meta.path != *path {
                        let target = at.clone().unwrap_or_else(|| meta.path.clone());
                        if target != *path
                            && let Some(hash) = found.blake3
                        {
                            out.renames
                                .push((key.clone(), path.clone(), target.clone(), hash));
                        }
                        if meta.blake3 != blake3 {
                            out.writes.push((
                                key.clone(),
                                target,
                                Body::inline(content.clone()),
                                Expect::Is(blake3),
                            ));
                        }
                        out.adopts.push(adopt_file(key, version, meta));
                    }
                    return;
                }
                let Some(ours) = local_bytes.get(path) else {
                    out.holds.push((key.clone(), Hold::Unparseable));
                    return;
                };
                out.copies.push(ApplyOp::Copy {
                    original: path.clone(),
                    bytes: Body::inline(ours.clone()),
                    secs: ctx.secs,
                    origin: crate::local::CopyOrigin::LocalPreserved,
                });
                let target = at.clone().unwrap_or_else(|| meta.path.clone());
                if target != *path
                    && let Some(found) = local.files.get(path)
                    && let Some(hash) = found.blake3
                {
                    out.renames
                        .push((key.clone(), path.clone(), target.clone(), hash));
                }
                if let Some(found) = local.files.get(path)
                    && let Some(hash) = found.blake3
                {
                    out.writes.push((
                        key.clone(),
                        target,
                        Body::inline(content.clone()),
                        Expect::Is(hash),
                    ));
                }
                out.adopts.push(adopt_file(key, version, meta));
                out.holds.push((key.clone(), Hold::Unparseable));
                out.notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::RepairedFromVault,
                    "a broken file was repaired from the vault".to_owned(),
                ));
            }
            Some(RemoteObject::Tomb { version, meta }) if version != &entry.version => {
                if local.files.get(path).and_then(|e| e.blake3).is_none() {
                    out.holds.push((key.clone(), Hold::Unparseable));
                    return;
                }
                let Some(ours) = local_bytes.get(path) else {
                    out.holds.push((key.clone(), Hold::Unparseable));
                    return;
                };
                out.copies.push(ApplyOp::Copy {
                    original: path.clone(),
                    bytes: Body::inline(ours.clone()),
                    secs: ctx.secs,
                    origin: crate::local::CopyOrigin::LocalPreserved,
                });
                if let Some(found) = local.files.get(path)
                    && let Some(hash) = found.blake3
                {
                    out.removes.push(ApplyOp::Remove {
                        path: path.clone(),
                        expect: hash,
                        proof: batch::proof(key),
                    });
                }
                out.adopts.push(adopt_tomb(key, version, meta));
                out.holds.push((key.clone(), Hold::Unparseable));
            }
            _ => {
                out.holds.push((key.clone(), Hold::Unparseable));
            }
        }
        return;
    }
    if let Some(path) = &local_path
        && let Some(found) = local.files.get(path)
        && let IdentOf::Unparseable {
            ident: Some(wanted),
        } = &found.ident
        && holder_map.get(wanted).is_some_and(|h| h == path)
    {
        match entry {
            Some(entry) if matches!(entry.base, Base::Live { .. }) => {
                out.holds.push((key.clone(), Hold::Unparseable));
                out.notices.push(Notice::new(
                    Some(key.clone()),
                    KeyKind::BrokenLocal,
                    "a broken edit stays local".to_owned(),
                ));
            }
            _ => {
                let bytes = local_bytes.get(path).map(Vec::as_slice);
                if !send_check(path, bytes, Some(wanted), config) {
                    out.holds.push((key.clone(), Hold::Unparseable));
                    return;
                }
                let Some(hash) = found.blake3 else {
                    out.holds.push((key.clone(), Hold::Unparseable));
                    return;
                };
                match (entry, remote_object) {
                    (
                        None,
                        Some(RemoteObject::File {
                            version,
                            meta,
                            content,
                        }),
                    ) => {
                        one_ident_one_file(
                            key,
                            path,
                            Some(hash),
                            version,
                            meta,
                            content,
                            out,
                            ctx,
                            at.as_deref(),
                            local_bytes,
                        );
                        return;
                    }
                    (
                        Some(entry),
                        Some(RemoteObject::File {
                            version,
                            meta,
                            content,
                        }),
                    ) if version != &entry.version => {
                        let Some(ours) = local_bytes.get(path) else {
                            out.holds.push((key.clone(), Hold::Unparseable));
                            return;
                        };
                        out.copies.push(ApplyOp::Copy {
                            original: path.to_owned(),
                            bytes: Body::inline(ours.clone()),
                            secs: ctx.secs,
                            origin: crate::local::CopyOrigin::LocalPreserved,
                        });
                        let target = at.clone().unwrap_or_else(|| meta.path.clone());
                        held_lands_theirs(out, key, path, target, hash, content.clone());
                        out.adopts.push(adopt_file(key, version, meta));
                        out.holds.push((key.clone(), Hold::Unparseable));
                        return;
                    }
                    (Some(entry), Some(RemoteObject::Tomb { version, meta }))
                        if version != &entry.version =>
                    {
                        out.adopts.push(adopt_tomb(key, version, meta));
                        out.holds.push((key.clone(), Hold::Unparseable));
                        return;
                    }
                    _ => {}
                }
                let sent = layout::send_path(path, layout_objects, local.case_insensitive);
                let cond = match (entry, remote_object) {
                    (Some(entry), _) => Cond::IfMatch(entry.version.clone()),
                    (None, Some(RemoteObject::Tomb { version, .. })) => {
                        Cond::IfMatch(version.clone())
                    }
                    _ => Cond::IfNoneMatchAny,
                };
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Create,
                    cond,
                    path: sent,
                    blake3: Some(hash),
                    size: Some(found.size),
                    ident: Some(wanted.clone()),
                    base: None,
                });
                return;
            }
        }
    }
    let view = remote;
    match (entry, local_path.clone(), remote_object) {
        (Some(entry), Some(path), remote) => {
            let found = local.files.get(&path);
            let hash = found.and_then(|e| e.blake3);
            let record = state.applying.get(key);
            let placement = record.is_some_and(|record| {
                applying::matches_placement(record, &path, hash, local.case_insensitive)
                    || applying::matches_edit_rename(record, &path, hash, entry, local)
            });
            let settled_same = record.is_some_and(|record| {
                applying::settles_unchanged(record, &path, hash, entry, local)
            });
            let same = settled_same
                || found.is_some_and(|e| is_same(&path, e.blake3, entry, local.case_insensitive))
                || scope::exile_of(key, local, state, vault).as_deref() == Some(path.as_str());
            let held = held_path(&path);
            let remote_same = match (remote, &entry.base) {
                (None, _) => !view_complete,
                (Some(object), _) => object.version() == &entry.version,
            };
            let non_holder_here = found.is_some_and(|e| {
                scope::is_non_holder(&path, &e.ident, holder_map)
                    && same_path(&path, &entry.path, local.case_insensitive)
            });
            if matches!(entry.base, Base::Tomb) {
                plan_tomb_entry(
                    key,
                    entry,
                    &path,
                    found,
                    remote,
                    ctx,
                    out,
                    at.as_deref(),
                    held.then(|| hold_of(&path, local, state, key, ctx, holder_map, verdicts)),
                    layout_objects,
                    local_bytes,
                    local.case_insensitive,
                );
                return;
            }
            if same && remote_same {
                return;
            }
            if !same && remote_same {
                if non_holder_here {
                    out.holds.push((key.clone(), Hold::Unparseable));
                    return;
                }
                if held {
                    out.holds.push((
                        key.clone(),
                        hold_of(&path, local, state, key, ctx, holder_map, verdicts),
                    ));
                    return;
                }
                if let Some(wanted) = &entry.ident {
                    let bytes = local_bytes.get(&path).map(Vec::as_slice);
                    if !send_check(&path, bytes, Some(wanted), config) {
                        out.holds.push((key.clone(), Hold::Unparseable));
                        return;
                    }
                } else {
                    let bytes = local_bytes.get(&path).map(Vec::as_slice);
                    if !send_check(&path, bytes, None, config) {
                        out.holds.push((key.clone(), Hold::Unparseable));
                        return;
                    }
                }
                if let Some(hash) = hash {
                    let sent = if placement {
                        let target = at.as_ref().unwrap_or(&entry.path);
                        if !same_path(&path, target, local.case_insensitive) {
                            if local_bytes
                                .get(&path)
                                .is_some_and(|bytes| blob_is_parked(bytes, state, vault, config))
                            {
                                out.holds.push((key.clone(), Hold::Frozen));
                                out.notices.push(Notice::new(
                                    Some(key.clone()),
                                    KeyKind::BlobParked,
                                    "its blob is parked until it fits".to_owned(),
                                ));
                                return;
                            }
                            if scope::another_live_entry_at(key, target, state, local) {
                                out.holds.push((key.clone(), Hold::Unplaced));
                                return;
                            }
                            out.renames
                                .push((key.clone(), path.clone(), target.clone(), hash));
                        }
                        target.clone()
                    } else {
                        layout::send_path(&path, layout_objects, local.case_insensitive)
                    };
                    out.pushes.push(Push {
                        key: key.clone(),
                        reason: PushReason::Edit,
                        cond: Cond::IfMatch(entry.version.clone()),
                        path: sent,
                        blake3: Some(hash),
                        size: found.map(|e| e.size),
                        ident: entry.ident.clone(),
                        base: Some(entry.stamp.clone()),
                    });
                }
                return;
            }
            match remote {
                Some(RemoteObject::File {
                    version,
                    meta,
                    content,
                }) if version != &entry.version => {
                    if hash.is_none() {
                        out.holds.push((key.clone(), Hold::Unparseable));
                        return;
                    }
                    if same {
                        let broken = found.is_some_and(|e| {
                            e.blake3.is_none()
                                || matches!(e.ident, IdentOf::Unparseable { .. })
                                || scope::is_non_holder(&path, &e.ident, holder_map)
                                || (matches!(e.ident, IdentOf::NoId) && entry.ident.is_some())
                        });
                        apply_newer_file(
                            key,
                            entry,
                            &path,
                            hash,
                            version,
                            meta,
                            content,
                            out,
                            at.as_deref(),
                            ctx,
                            held && broken,
                            local,
                        );
                    } else {
                        merge_fields(
                            key,
                            entry,
                            &path,
                            placement,
                            hash,
                            found.map(|e| e.size),
                            version,
                            meta,
                            content,
                            out,
                            at.as_deref(),
                            ctx,
                            held.then(|| {
                                hold_of(&path, local, state, key, ctx, holder_map, verdicts)
                            }),
                            local,
                            layout_objects,
                            local_bytes,
                        );
                    }
                }
                Some(RemoteObject::Tomb { version, meta }) if version != &entry.version => {
                    if same {
                        if ctx.bulk_keep.contains(key) && !held && !non_holder_here {
                            if let (Some(hash), Some(found)) = (hash, found) {
                                let sent = layout::send_path(
                                    &path,
                                    layout_objects,
                                    local.case_insensitive,
                                );
                                out.pushes.push(Push {
                                    key: key.clone(),
                                    reason: PushReason::KeepThem,
                                    cond: Cond::IfMatch(version.clone()),
                                    path: sent,
                                    blake3: Some(hash),
                                    size: Some(found.size),
                                    ident: entry.ident.clone(),
                                    base: Some(meta.stamp.clone()),
                                });
                                out.notices.push(Notice::new(
                                    Some(key.clone()),
                                    KeyKind::KeptOverDelete,
                                    "kept over a delete".to_owned(),
                                ));
                            } else {
                                out.holds.push((key.clone(), Hold::Unplaced));
                                out.notices.push(Notice::new(
                                    Some(key.clone()),
                                    KeyKind::KeptFileWaitsBytes,
                                    "a kept file waits for its bytes".to_owned(),
                                ));
                            }
                            return;
                        }
                        if let Base::Live { blake3, .. } = entry.base {
                            out.removes.push(ApplyOp::Remove {
                                path: path.clone(),
                                expect: blake3,
                                proof: batch::proof(key),
                            });
                            out.adopts.push(adopt_tomb(key, version, meta));
                        }
                    } else if hash.is_none() {
                        out.holds.push((key.clone(), Hold::Unparseable));
                    } else if held || non_holder_here {
                        let Some(ours) = local_bytes.get(&path) else {
                            out.holds.push((
                                key.clone(),
                                hold_of(&path, local, state, key, ctx, holder_map, verdicts),
                            ));
                            return;
                        };
                        out.copies.push(ApplyOp::Copy {
                            original: path.clone(),
                            bytes: Body::inline(ours.clone()),
                            secs: ctx.secs,
                            origin: crate::local::CopyOrigin::LocalPreserved,
                        });
                        if let Some(hash) = hash {
                            out.removes.push(ApplyOp::Remove {
                                path: path.clone(),
                                expect: hash,
                                proof: batch::proof(key),
                            });
                        }
                        out.adopts.push(adopt_tomb(key, version, meta));
                        out.holds.push((
                            key.clone(),
                            hold_of(&path, local, state, key, ctx, holder_map, verdicts),
                        ));
                    } else if let Some(hash) = hash
                        && same_against_tomb(
                            (&path, hash),
                            entry,
                            local_bytes.get(&path).map(Vec::as_slice),
                            placement,
                            record,
                            &ctx.eol_forms,
                        )
                    {
                        out.removes.push(ApplyOp::Remove {
                            path: path.clone(),
                            expect: hash,
                            proof: batch::proof(key),
                        });
                        out.adopts.push(adopt_tomb(key, version, meta));
                    } else {
                        let sent = layout::send_path(&path, layout_objects, local.case_insensitive);
                        out.pushes.push(Push {
                            key: key.clone(),
                            reason: PushReason::Clash,
                            cond: Cond::IfMatch(version.clone()),
                            path: sent,
                            blake3: hash,
                            size: found.map(|e| e.size),
                            ident: entry.ident.clone(),
                            base: Some(meta.stamp.clone()),
                        });
                        out.notices.push(Notice::new(
                            Some(key.clone()),
                            KeyKind::EditBeatDelete,
                            "an edit beat a delete".to_owned(),
                        ));
                    }
                }
                _ => {}
            }
        }
        (Some(entry), None, remote) => {
            if matches!(entry.base, Base::Tomb) {
                plan_tomb_without_local(key, entry, remote, &at, out);
                return;
            }
            if ctx.bulk_keep.contains(key) {
                match remote {
                    Some(RemoteObject::File {
                        version,
                        meta,
                        content,
                    }) => {
                        let reid_geometry = entry.ident.is_some()
                            && local.files.get(&entry.path).is_some_and(|at_path| {
                                let at_key = vault.key_of(&entry.path, &at_path.ident);
                                at_key != *key && !state.entries.contains_key(&at_key)
                            });
                        if reid_geometry {
                            let readable = local
                                .files
                                .get(&entry.path)
                                .and_then(|at_path| at_path.blake3)
                                .and_then(|hash| {
                                    local_bytes
                                        .get(&entry.path)
                                        .map(|bytes| (hash, bytes.clone()))
                                });
                            let new_key = local
                                .files
                                .get(&entry.path)
                                .map(|at_path| vault.key_of(&entry.path, &at_path.ident));
                            if let (Some(new_key), Some((new_hash, new_bytes))) =
                                (new_key, readable)
                            {
                                for op in keep_them_reid(
                                    key,
                                    version,
                                    meta,
                                    content,
                                    &entry.path,
                                    &new_bytes,
                                    new_hash,
                                    ctx.secs,
                                ) {
                                    match op {
                                        ApplyOp::Copy { .. } => out.copies.push(op),
                                        ApplyOp::Rename { .. } => {}
                                        ApplyOp::Remove { .. } => out.removes.push(op),
                                        ApplyOp::Write {
                                            path,
                                            bytes,
                                            expect,
                                        } => {
                                            out.writes.push((key.clone(), path, bytes, expect));
                                        }
                                    }
                                }
                                out.adopts.push(adopt_file(key, version, meta));
                                out.reid_drop = Some(new_key);
                                out.notices.push(Notice::new(
                                    Some(key.clone()),
                                    KeyKind::KeptOldId,
                                    "kept the old id".to_owned(),
                                ));
                            } else {
                                out.holds.push((key.clone(), Hold::Unplaced));
                                out.notices.push(Notice::new(
                                    Some(key.clone()),
                                    KeyKind::KeptFileWaitsBytes,
                                    "a kept file waits for its bytes".to_owned(),
                                ));
                            }
                            return;
                        }
                        let target = at.clone().unwrap_or_else(|| meta.path.clone());
                        out.writes.push((
                            key.clone(),
                            target,
                            Body::inline(content.clone()),
                            Expect::Absent,
                        ));
                        out.adopts.push(adopt_file(key, version, meta));
                        out.notices.push(Notice::new(
                            Some(key.clone()),
                            KeyKind::KeptSynced,
                            "kept the synced file".to_owned(),
                        ));
                        return;
                    }
                    Some(RemoteObject::Tomb { version, meta }) if version != &entry.version => {
                        out.adopts.push(adopt_tomb(key, version, meta));
                        return;
                    }
                    Some(RemoteObject::Same { .. })
                    | Some(RemoteObject::Tomb { .. })
                    | Some(RemoteObject::NeedsUpdate { .. })
                    | Some(RemoteObject::Unopenable { .. } | RemoteObject::Unknown { .. }) => {
                        out.holds.push((key.clone(), Hold::Unplaced));
                        out.notices.push(Notice::new(
                            Some(key.clone()),
                            KeyKind::KeptFileWaitsBytes,
                            "a kept file waits for its bytes".to_owned(),
                        ));
                        return;
                    }
                    None => {}
                }
            }
            let entry_file = scope::entry_file(&entry.path, local);
            match remote {
                None => {
                    let _ = view_complete;
                }
                Some(object) if object.version() == &entry.version => {
                    if !local.complete {
                        return;
                    }
                    let adopted =
                        adoption_new_key(key, state, local, vault, holder_map, local_bytes);
                    if !ctx.vanish_candidates.contains(key) && adopted.is_none() {
                        return;
                    }
                    if adopted.is_none()
                        && let Some(unknown) =
                            deferred_by(key, state, local, ctx, holder_map, entry_paths)
                    {
                        out.holds.push((key.clone(), Hold::Deferred));
                        out.notices.push(Notice::new(
                            Some(key.clone()),
                            KeyKind::DeleteWaitsBehind,
                            format!("a delete waits behind {unknown}"),
                        ));
                        return;
                    }
                    let reid_new = local.files.get(&entry.path).and_then(|found| {
                        let at_path = vault.key_of(&entry.path, &found.ident);
                        (at_path != *key).then_some(at_path)
                    });
                    let reid_is_iid_gain = local.files.get(&entry.path).is_some_and(|found| {
                        matches!(found.ident, IdentOf::Id(_))
                            && vault.key_of(&entry.path, &found.ident) != *key
                    });
                    if let Some((path, found)) = entry_file
                        && let Some(hash) = found.blake3
                        && let Some(back) = put_back_id(
                            key,
                            entry,
                            path,
                            found,
                            state,
                            view,
                            local,
                            vault,
                            config,
                            ctx,
                            local_bytes,
                        )
                    {
                        out.writes.push((
                            key.clone(),
                            path.clone(),
                            Body::inline(back),
                            Expect::Is(hash),
                        ));
                        out.reid_drop = Some(vault.key_of(path, &found.ident));
                        return;
                    }
                    if reid_new.is_some()
                        && entry.ident.is_some()
                        && !matches!(origin_at(ctx, &entry.path), SchedOrigin::Kalem)
                    {
                        out.holds.push((key.clone(), Hold::Unparseable));
                        out.notices.push(Notice::new(
                            Some(key.clone()),
                            held_rewrite_kind(origin_at(ctx, &entry.path)),
                            "another program rewrote the id line".to_owned(),
                        ));
                        return;
                    }
                    let change_new = adopted
                        .or_else(|| key_change_new_key(key, state, local, vault, holder_map))
                        .or(reid_new);
                    let is_key_change = change_new.is_some();
                    if let Some(new_key) = change_new {
                        let new_path = scope::local_for_key(
                            &new_key, local, state, vault, holder_map, verdicts,
                        );
                        let can = new_path.as_ref().is_some_and(|p| {
                            new_key_can_push(
                                &new_key, p, local, state, view, ctx, holder_map, verdicts, vault,
                                config,
                            )
                        });
                        if !can {
                            out.holds.push((key.clone(), Hold::Frozen));
                            out.notices.push(Notice::new(
                                Some(key.clone()),
                                KeyKind::RenameWaitsHeld,
                                "a rename waits behind a held file".to_owned(),
                            ));
                            return;
                        }
                        let new_entry = state.entries.get(&new_key);
                        if new_entry.is_none() {
                            let new_path = new_path.unwrap_or_default();
                            if fold_path(&new_path) != fold_path(&entry.path) {
                                out.holds.push((key.clone(), Hold::Frozen));
                                out.notices.push(Notice::new(
                                    Some(key.clone()),
                                    KeyKind::RenameWaitsKey,
                                    "a rename waits for its new key".to_owned(),
                                ));
                                return;
                            }
                        }
                    }
                    if is_key_change {
                        out.key_change = true;
                        if entry.ident.is_none() && reid_is_iid_gain {
                            out.opaque_gain = true;
                        }
                    }
                    out.pushes.push(Push {
                        key: key.clone(),
                        reason: PushReason::Delete,
                        cond: Cond::IfMatch(entry.version.clone()),
                        path: entry.path.clone(),
                        blake3: None,
                        size: None,
                        ident: entry.ident.clone(),
                        base: Some(entry.stamp.clone()),
                    });
                }
                Some(RemoteObject::File {
                    version,
                    meta,
                    content,
                }) if version != &entry.version => {
                    if local.complete
                        && ctx.vanish_candidates.contains(key)
                        && let Some((path, found)) = entry_file
                        && let Some(hash) = found.blake3
                        && let Some(back) = put_back_id(
                            key,
                            entry,
                            path,
                            found,
                            state,
                            view,
                            local,
                            vault,
                            config,
                            ctx,
                            local_bytes,
                        )
                    {
                        out.writes.push((
                            key.clone(),
                            path.clone(),
                            Body::inline(back),
                            Expect::Is(hash),
                        ));
                        out.reid_drop = Some(vault.key_of(path, &found.ident));
                        return;
                    }
                    let target = at.clone().unwrap_or_else(|| meta.path.clone());
                    let rewritten = entry.ident.is_some()
                        && fold_path(&target) == fold_path(&entry.path)
                        && local.files.get(&entry.path).is_some_and(|found| {
                            let new_key = vault.key_of(&entry.path, &found.ident);
                            new_key != *key
                                && external_rewrite(
                                    &new_key,
                                    &entry.path,
                                    Some(found),
                                    state,
                                    vault,
                                    ctx,
                                    local_bytes,
                                )
                        });
                    if rewritten {
                        out.holds.push((key.clone(), Hold::Unparseable));
                        out.notices.push(Notice::new(
                            Some(key.clone()),
                            held_rewrite_kind(origin_at(ctx, &entry.path)),
                            "another program rewrote the id line".to_owned(),
                        ));
                    } else if let Base::Live {
                        blake3: base_hash, ..
                    } = entry.base
                        && (respells(&meta.path, &entry.path)
                            || layout_name_with_s(key, entry, layout_objects).as_deref()
                                == Some(meta.path.as_str()))
                        && ((meta.blake3 == base_hash && meta.path != entry.path)
                            || is_eol_flip(content, base_hash, &ctx.eol_forms))
                        && adoption_new_key(key, state, local, vault, holder_map, local_bytes)
                            .is_none()
                        && key_change_new_key(key, state, local, vault, holder_map).is_none()
                        && (!local
                            .files
                            .keys()
                            .any(|at| same_path(at, &entry.path, local.case_insensitive))
                            || (ctx.vanish_bare.contains(key)
                                && another_entrys_own_file_at(
                                    key,
                                    &entry.path,
                                    state,
                                    local,
                                    vault,
                                )))
                    {
                        if !local.complete || !ctx.vanish_candidates.contains(key) {
                            return;
                        }
                        if let Some(unknown) =
                            deferred_by(key, state, local, ctx, holder_map, entry_paths)
                        {
                            out.holds.push((key.clone(), Hold::Deferred));
                            out.notices.push(Notice::new(
                                Some(key.clone()),
                                KeyKind::DeleteWaitsBehind,
                                format!("a delete waits behind {unknown}"),
                            ));
                            return;
                        }
                        out.pushes.push(Push {
                            key: key.clone(),
                            reason: PushReason::Delete,
                            cond: Cond::IfMatch(version.clone()),
                            path: meta.path.clone(),
                            blake3: None,
                            size: None,
                            ident: entry.ident.clone(),
                            base: Some(meta.stamp.clone()),
                        });
                    } else {
                        out.writes.push((
                            key.clone(),
                            target,
                            Body::inline(content.clone()),
                            Expect::Absent,
                        ));
                        out.adopts.push(adopt_file(key, version, meta));
                        out.notices.push(Notice::new(
                            Some(key.clone()),
                            KeyKind::EditBeatDelete,
                            "an edit beat a delete".to_owned(),
                        ));
                    }
                }
                Some(RemoteObject::Tomb { version, meta }) if version != &entry.version => {
                    out.adopts.push(adopt_tomb(key, version, meta));
                }
                _ => {}
            }
        }
        (entry, Some(path), remote) => {
            let is_tomb = entry.is_some_and(|e| matches!(e.base, Base::Tomb));
            let found = local.files.get(&path);
            let hash = found.and_then(|e| e.blake3);
            if entry.is_none()
                && let Some(found) = found
                && matches!(
                    found.ident,
                    IdentOf::NoId | IdentOf::Unparseable { ident: None }
                )
                && vault.key_of(&path, &found.ident) == *key
            {
                let seen = ctx.opaque_seen.contains(&path)
                    || state
                        .strays
                        .get(&path)
                        .is_some_and(|size| *size == found.size);
                if !seen {
                    return;
                }
                let bytes = local_bytes.get(&path).map(Vec::as_slice);
                if !send_check(&path, bytes, None, config) {
                    out.holds.push((key.clone(), Hold::Unparseable));
                    return;
                }
            }
            match remote {
                None | Some(RemoteObject::Tomb { .. })
                    if remote.is_none() || remote_is_same_tomb(remote, entry) =>
                {
                    if held_path(&path) {
                        out.holds.push((
                            key.clone(),
                            hold_of(&path, local, state, key, ctx, holder_map, verdicts),
                        ));
                        return;
                    }
                    if let Some(hash) = hash {
                        let sent = layout::send_path(&path, layout_objects, local.case_insensitive);
                        let cond = match (entry, remote) {
                            (Some(entry), _) => Cond::IfMatch(entry.version.clone()),
                            (None, Some(RemoteObject::Tomb { version, .. })) => {
                                Cond::IfMatch(version.clone())
                            }
                            _ => Cond::IfNoneMatchAny,
                        };
                        if let Some(found) = found
                            && scope::is_non_holder(&path, &found.ident, holder_map)
                        {
                            out.holds.push((key.clone(), Hold::Unparseable));
                            return;
                        }
                        let owner = state.entries.iter().find(|(other, e)| {
                            *other != key
                                && e.ident.is_some()
                                && same_path(&e.path, &path, local.case_insensitive)
                        });
                        if let (Some((owner_key, owner)), Some(found)) = (owner, found)
                            && put_back_id(
                                owner_key,
                                owner,
                                &path,
                                found,
                                state,
                                view,
                                local,
                                vault,
                                config,
                                ctx,
                                local_bytes,
                            )
                            .is_some()
                        {
                            return;
                        }
                        if external_rewrite(key, &path, found, state, vault, ctx, local_bytes) {
                            out.holds.push((key.clone(), Hold::Unparseable));
                            out.notices.push(Notice::new(
                                Some(key.clone()),
                                held_rewrite_kind(origin_at(ctx, &path)),
                                "another program rewrote the id line".to_owned(),
                            ));
                            return;
                        }
                        out.pushes.push(Push {
                            key: key.clone(),
                            reason: PushReason::Create,
                            cond,
                            path: sent,
                            blake3: Some(hash),
                            size: found.map(|e| e.size),
                            ident: entry.and_then(|e| e.ident.clone()).or_else(|| match found {
                                Some(e) => match &e.ident {
                                    IdentOf::Id(found) => Some(found.clone()),
                                    _ => None,
                                },
                                None => None,
                            }),
                            base: None,
                        });
                    }
                }
                Some(RemoteObject::File {
                    version,
                    meta,
                    content,
                }) => {
                    if is_tomb {
                        clash_keep_ours(
                            key,
                            &path,
                            hash,
                            found.map(|e| e.size),
                            version,
                            meta,
                            content,
                            out,
                            ctx,
                            layout_objects,
                            local.case_insensitive,
                        );
                    } else if entry.is_none() {
                        let is_iid = found.is_some_and(|e| {
                            matches!(e.ident, IdentOf::Id(_))
                                && vault.key_of(&path, &e.ident) == *key
                        });
                        if is_iid {
                            one_ident_one_file(
                                key,
                                &path,
                                hash,
                                version,
                                meta,
                                content,
                                out,
                                ctx,
                                at.as_deref(),
                                local_bytes,
                            );
                        } else {
                            clash_keep_ours(
                                key,
                                &path,
                                hash,
                                found.map(|e| e.size),
                                version,
                                meta,
                                content,
                                out,
                                ctx,
                                layout_objects,
                                local.case_insensitive,
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        (None, None, remote) => plan_without_entry_or_local(key, remote, &at, out),
    }
}
