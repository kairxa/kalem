use super::*;

pub(super) fn plan_tomb_without_local(
    key: &Key,
    entry: &Entry,
    remote: Option<&RemoteObject>,
    at: &Option<String>,
    out: &mut KeyDecision,
) {
    match remote {
        Some(RemoteObject::File {
            version,
            meta,
            content,
        }) => {
            if version != &entry.version {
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
                    KeyKind::EditBeatDelete,
                    "an edit beat a delete".to_owned(),
                ));
            }
        }
        Some(RemoteObject::Tomb { version, meta }) => {
            out.adopts.push(adopt_tomb(key, version, meta));
        }
        None
        | Some(RemoteObject::Same { .. })
        | Some(RemoteObject::NeedsUpdate { .. })
        | Some(RemoteObject::Unopenable { .. } | RemoteObject::Unknown { .. }) => {}
    }
}

pub(super) fn plan_without_entry_or_local(
    key: &Key,
    remote: Option<&RemoteObject>,
    at: &Option<String>,
    out: &mut KeyDecision,
) {
    match remote {
        Some(RemoteObject::File {
            version,
            meta,
            content,
        }) => {
            let target = at.clone().unwrap_or_else(|| meta.path.clone());
            out.writes.push((
                key.clone(),
                target,
                Body::inline(content.clone()),
                Expect::Absent,
            ));
            out.adopts.push(adopt_file(key, version, meta));
        }
        Some(RemoteObject::Tomb { version, meta }) => {
            out.adopts.push(adopt_tomb(key, version, meta));
        }
        _ => {}
    }
}

pub(super) fn remote_is_same_tomb(remote: Option<&RemoteObject>, entry: Option<&Entry>) -> bool {
    match (remote, entry) {
        (Some(RemoteObject::Tomb { version, .. }), Some(entry)) => version == &entry.version,
        (Some(RemoteObject::Tomb { .. }), None) => true,
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn plan_tomb_entry(
    key: &Key,
    entry: &Entry,
    path: &str,
    found: Option<&crate::local::LocalEntry>,
    remote: Option<&RemoteObject>,
    ctx: &PlanCtx,
    out: &mut KeyDecision,
    at: Option<&str>,
    held: Option<Hold>,
    layout_objects: &BTreeMap<Key, LayoutObject>,
    local_bytes: &BTreeMap<String, Vec<u8>>,
    case_insensitive: bool,
) {
    if let Some(cause) = held {
        match remote {
            Some(RemoteObject::File {
                version,
                meta,
                content,
            }) if version != &entry.version => {
                let Some(hash) = found.and_then(|e| e.blake3) else {
                    out.holds.push((key.clone(), cause));
                    return;
                };
                let Some(ours) = local_bytes.get(path) else {
                    out.holds.push((key.clone(), cause));
                    return;
                };
                out.copies.push(ApplyOp::Copy {
                    original: path.to_owned(),
                    bytes: Body::inline(ours.clone()),
                    secs: ctx.secs,
                    origin: crate::local::CopyOrigin::LocalPreserved,
                });
                let target = at.unwrap_or(&meta.path).to_owned();
                held_lands_theirs(out, key, path, target, hash, content.clone());
                out.adopts.push(adopt_file(key, version, meta));
                out.holds.push((key.clone(), cause));
            }
            _ => {
                out.holds.push((key.clone(), cause));
            }
        }
        return;
    }
    match remote {
        None => {
            if let Some(found) = found
                && let Some(hash) = found.blake3
            {
                let sent = layout::send_path(path, layout_objects, case_insensitive);
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Create,
                    cond: Cond::IfMatch(entry.version.clone()),
                    path: sent,
                    blake3: Some(hash),
                    size: Some(found.size),
                    ident: entry.ident.clone(),
                    base: None,
                });
            }
        }
        Some(RemoteObject::Tomb { version, .. }) if version == &entry.version => {
            if let Some(found) = found
                && let Some(hash) = found.blake3
            {
                let sent = layout::send_path(path, layout_objects, case_insensitive);
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Create,
                    cond: Cond::IfMatch(entry.version.clone()),
                    path: sent,
                    blake3: Some(hash),
                    size: Some(found.size),
                    ident: entry.ident.clone(),
                    base: None,
                });
            }
        }
        Some(RemoteObject::Same { version }) if version == &entry.version => {
            if let Some(found) = found
                && let Some(hash) = found.blake3
            {
                let sent = layout::send_path(path, layout_objects, case_insensitive);
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Create,
                    cond: Cond::IfMatch(entry.version.clone()),
                    path: sent,
                    blake3: Some(hash),
                    size: Some(found.size),
                    ident: entry.ident.clone(),
                    base: None,
                });
            }
        }
        Some(RemoteObject::File {
            version,
            meta,
            content,
        }) => {
            if version == &entry.version {
                return;
            }
            let hash = found.and_then(|e| e.blake3);
            clash_keep_ours(
                key,
                path,
                hash,
                found.map(|e| e.size),
                version,
                meta,
                content,
                out,
                ctx,
                layout_objects,
                case_insensitive,
            );
        }
        Some(RemoteObject::Tomb { version, meta }) if version != &entry.version => {
            out.adopts.push(adopt_tomb(key, version, meta));
            if let Some(found) = found
                && let Some(hash) = found.blake3
            {
                let sent = layout::send_path(path, layout_objects, case_insensitive);
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Create,
                    cond: Cond::IfMatch(version.clone()),
                    path: sent,
                    blake3: Some(hash),
                    size: Some(found.size),
                    ident: entry.ident.clone(),
                    base: None,
                });
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_newer_file(
    key: &Key,
    entry: &Entry,
    path: &str,
    hash: Option<B3>,
    version: &Version,
    meta: &crate::meta::FileMeta,
    content: &[u8],
    out: &mut KeyDecision,
    at: Option<&str>,
    _ctx: &PlanCtx,
    held: bool,
    local: &LocalView,
) {
    let target = at.unwrap_or(&meta.path).to_owned();
    let pure_move = matches!(entry.base, Base::Live { blake3, .. } if meta.blake3 == blake3);
    let blocked = held
        && pure_move
        && target != path
        && batch::occupied(
            &target,
            local,
            &BTreeSet::from([path.to_owned()]),
            &BTreeMap::new(),
            key,
            None,
        );
    if target != path
        && !blocked
        && let Some(hash) = hash
    {
        out.renames
            .push((key.clone(), path.to_owned(), target.clone(), hash));
    }
    if let Base::Live { blake3, .. } = entry.base
        && meta.blake3 != blake3
        && let Some(hash) = hash
    {
        out.writes.push((
            key.clone(),
            target,
            Body::inline(content.to_vec()),
            Expect::Is(hash),
        ));
    }
    out.adopts.push(adopt_file(key, version, meta));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn clash_keep_ours(
    key: &Key,
    path: &str,
    hash: Option<B3>,
    size: Option<u64>,
    version: &Version,
    meta: &crate::meta::FileMeta,
    content: &[u8],
    out: &mut KeyDecision,
    ctx: &PlanCtx,
    layout_objects: &BTreeMap<Key, LayoutObject>,
    case_insensitive: bool,
) {
    out.copies.push(ApplyOp::Copy {
        original: path.to_owned(),
        bytes: Body::inline(content.to_vec()),
        secs: ctx.secs,
        origin: crate::local::CopyOrigin::OtherClash,
    });
    out.adopts.push(adopt_file(key, version, meta));
    if let Some(hash) = hash {
        out.pushes.push(Push {
            key: key.clone(),
            reason: PushReason::Clash,
            cond: Cond::IfMatch(version.clone()),
            path: layout::send_path(path, layout_objects, case_insensitive),
            blake3: Some(hash),
            size,
            ident: meta.ident.clone(),
            base: Some(meta.stamp.clone()),
        });
    }
    out.notices.push(Notice::new(
        Some(key.clone()),
        KeyKind::KeptOursCopy,
        "kept ours with theirs as a copy".to_owned(),
    ));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn one_ident_one_file(
    key: &Key,
    path: &str,
    hash: Option<B3>,
    version: &Version,
    meta: &crate::meta::FileMeta,
    content: &[u8],
    out: &mut KeyDecision,
    ctx: &PlanCtx,
    at: Option<&str>,
    local_bytes: &BTreeMap<String, Vec<u8>>,
) {
    let target = at.unwrap_or(&meta.path).to_owned();
    let Some(hash) = hash else {
        out.holds.push((key.clone(), Hold::Unparseable));
        return;
    };
    let equal = hash == meta.blake3;
    let ours = if equal {
        None
    } else {
        let Some(ours) = local_bytes.get(path) else {
            out.holds.push((key.clone(), Hold::Unparseable));
            return;
        };
        Some(ours)
    };
    if target != path {
        out.renames
            .push((key.clone(), path.to_owned(), target.clone(), hash));
    }
    if equal {
        out.adopts.push(adopt_file(key, version, meta));
        return;
    }
    let ours = ours.expect("a differing join keeps our bytes");
    out.copies.push(ApplyOp::Copy {
        original: path.to_owned(),
        bytes: Body::inline(ours.clone()),
        secs: ctx.secs,
        origin: crate::local::CopyOrigin::LocalPreserved,
    });
    out.writes.push((
        key.clone(),
        target,
        Body::inline(content.to_vec()),
        Expect::Is(hash),
    ));
    out.adopts.push(adopt_file(key, version, meta));
    out.notices.push(Notice::new(
        Some(key.clone()),
        KeyKind::IdentJoined,
        "one ident joined one file".to_owned(),
    ));
}
