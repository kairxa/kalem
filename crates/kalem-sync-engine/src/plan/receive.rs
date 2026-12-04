use super::*;

#[allow(clippy::too_many_arguments)]
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 237 lines and complexity 31"
)]
pub(super) fn merge_fields(
    key: &Key,
    entry: &Entry,
    path: &str,
    placement: bool,
    hash: Option<B3>,
    size: Option<u64>,
    version: &Version,
    meta: &crate::meta::FileMeta,
    content: &[u8],
    out: &mut KeyDecision,
    at: Option<&str>,
    ctx: &PlanCtx,
    held: Option<Hold>,
    local: &LocalView,
    layout_objects: &BTreeMap<Key, LayoutObject>,
    local_bytes: &BTreeMap<String, Vec<u8>>,
) {
    let Base::Live {
        blake3: base_hash, ..
    } = entry.base
    else {
        return;
    };
    let local_moved = !placement && !same_path(path, &entry.path, local.case_insensitive);
    let remote_moved = if local_moved {
        remote_path_moved(&meta.path, &entry.path, local)
    } else {
        !same_path(&meta.path, &entry.path, local.case_insensitive)
    };
    let local_changed = hash != Some(base_hash);
    let remote_changed = meta.blake3 != base_hash;
    if let Some(cause) = held {
        if hash != Some(base_hash) {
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
        }
        let target = at.unwrap_or(&meta.path).to_owned();
        if target != path
            && let Some(hash) = hash
        {
            out.renames
                .push((key.clone(), path.to_owned(), target.clone(), hash));
        }
        if let Some(hash) = hash {
            out.writes.push((
                key.clone(),
                target,
                Body::inline(content.to_vec()),
                Expect::Is(hash),
            ));
        }
        out.adopts.push(adopt_file(key, version, meta));
        out.holds.push((key.clone(), cause));
        return;
    }
    let remote_placement_only = if remote_moved && meta.blake3 == base_hash {
        layout_name_with_s(key, entry, layout_objects).as_deref() == Some(meta.path.as_str())
    } else {
        false
    };
    let merged_path = if local_moved && !remote_moved {
        layout::send_path(path, layout_objects, local.case_insensitive)
    } else if !local_moved && remote_moved {
        at.unwrap_or(&meta.path).to_owned()
    } else if local_moved && remote_moved {
        if remote_placement_only {
            layout::send_path(path, layout_objects, local.case_insensitive)
        } else {
            at.unwrap_or(&meta.path).to_owned()
        }
    } else if placement {
        at.unwrap_or(&meta.path).to_owned()
    } else {
        path.to_owned()
    };
    if !local_changed && remote_changed {
        if merged_path != path
            && let Some(hash) = hash
        {
            out.renames
                .push((key.clone(), path.to_owned(), merged_path.clone(), hash));
        }
        if let Some(hash) = hash {
            out.writes.push((
                key.clone(),
                merged_path.clone(),
                Body::inline(content.to_vec()),
                Expect::Is(hash),
            ));
        }
        out.adopts.push(adopt_file(key, version, meta));
        if hash.is_some() {
            let sent = if merged_path == path {
                layout::send_path(path, layout_objects, local.case_insensitive)
            } else {
                merged_path.clone()
            };
            if sent != meta.path {
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Edit,
                    cond: Cond::IfMatch(version.clone()),
                    path: sent,
                    blake3: Some(meta.blake3),
                    size: Some(meta.size),
                    ident: entry.ident.clone(),
                    base: Some(meta.stamp.clone()),
                });
            }
        }
        return;
    }
    if local_changed && !remote_changed {
        if merged_path != path
            && let Some(hash) = hash
        {
            out.renames
                .push((key.clone(), path.to_owned(), merged_path.clone(), hash));
        }
        out.adopts.push(adopt_file(key, version, meta));
        if let Some(hash) = hash {
            let sent = if merged_path == path {
                layout::send_path(path, layout_objects, local.case_insensitive)
            } else {
                merged_path.clone()
            };
            if sent != meta.path || hash != meta.blake3 {
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Edit,
                    cond: Cond::IfMatch(version.clone()),
                    path: sent,
                    blake3: Some(hash),
                    size,
                    ident: entry.ident.clone(),
                    base: Some(meta.stamp.clone()),
                });
            }
        }
        return;
    }
    if !local_changed && !remote_changed {
        if merged_path != path
            && let Some(hash) = hash
        {
            out.renames
                .push((key.clone(), path.to_owned(), merged_path.clone(), hash));
        }
        out.adopts.push(adopt_file(key, version, meta));
        if merged_path != meta.path
            && let Some(hash) = hash
        {
            out.pushes.push(Push {
                key: key.clone(),
                reason: PushReason::Edit,
                cond: Cond::IfMatch(version.clone()),
                path: merged_path,
                blake3: Some(hash),
                size,
                ident: entry.ident.clone(),
                base: Some(meta.stamp.clone()),
            });
        }
        return;
    }
    let decision = clash::plan_clash(
        &meta.base,
        &meta.blake3,
        &hash.unwrap_or(base_hash),
        &ctx.resend,
        false,
    );
    match decision {
        clash::Clash::FastForward => {
            if merged_path != path
                && let Some(hash) = hash
            {
                out.renames
                    .push((key.clone(), path.to_owned(), merged_path.clone(), hash));
            }
            if let Some(hash) = hash {
                out.writes.push((
                    key.clone(),
                    merged_path.clone(),
                    Body::inline(content.to_vec()),
                    Expect::Is(hash),
                ));
            }
            out.adopts.push(adopt_file(key, version, meta));
        }
        clash::Clash::Adopt => {
            if merged_path != path
                && let Some(hash) = hash
            {
                out.renames
                    .push((key.clone(), path.to_owned(), merged_path.clone(), hash));
            }
            out.adopts.push(adopt_file(key, version, meta));
            if merged_path != meta.path
                && let Some(hash) = hash
            {
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Edit,
                    cond: Cond::IfMatch(version.clone()),
                    path: merged_path,
                    blake3: Some(hash),
                    size,
                    ident: entry.ident.clone(),
                    base: Some(meta.stamp.clone()),
                });
            }
        }
        clash::Clash::KeepOurs | clash::Clash::TakeTheirs => {
            out.copies.push(ApplyOp::Copy {
                original: path.to_owned(),
                bytes: Body::inline(content.to_vec()),
                secs: ctx.secs,
                origin: crate::local::CopyOrigin::OtherClash,
            });
            if merged_path != path
                && let Some(hash) = hash
            {
                out.renames
                    .push((key.clone(), path.to_owned(), merged_path.clone(), hash));
            }
            out.adopts.push(adopt_file(key, version, meta));
            if let Some(hash) = hash {
                let sent = if merged_path == path {
                    layout::send_path(path, layout_objects, local.case_insensitive)
                } else {
                    merged_path.clone()
                };
                out.pushes.push(Push {
                    key: key.clone(),
                    reason: PushReason::Clash,
                    cond: Cond::IfMatch(version.clone()),
                    path: sent,
                    blake3: Some(hash),
                    size,
                    ident: entry.ident.clone(),
                    base: Some(meta.stamp.clone()),
                });
            }
        }
    }
}

pub(super) fn never_moves(
    blocker: &str,
    local: &LocalView,
    state: &SyncState,
    remote: &RemoteView,
    vault: &VaultKeys,
    verdicts: &BTreeMap<String, scope::ScopeVerdict>,
    holder_map: &BTreeMap<Ident, String>,
) -> bool {
    if matches!(
        verdicts.get(blocker),
        Some(scope::ScopeVerdict::Shadowed | scope::ScopeVerdict::UnsafeName)
    ) {
        return true;
    }
    let broken_copy = local.files.get(blocker).is_some_and(|found| {
        matches!(found.ident, IdentOf::Unparseable { ident: Some(_) })
            && scope::is_non_holder(blocker, &found.ident, holder_map)
    });
    if broken_copy {
        return true;
    }
    state.entries.iter().any(|(key, entry)| {
        entry.path == blocker && matches!(entry.base, Base::Live { .. }) && read_held(remote, key)
    }) || holder_map.iter().any(|(ident, holder)| {
        if holder != blocker {
            return false;
        }
        let key = vault.key_of(holder, &IdentOf::Id(ident.clone()));
        !state.entries.contains_key(&key) && read_held(remote, &key)
    })
}

fn read_held(remote: &RemoteView, key: &Key) -> bool {
    matches!(
        remote.objects.get(key),
        Some(
            RemoteObject::Unopenable { .. }
                | RemoteObject::NeedsUpdate { .. }
                | RemoteObject::Unknown { .. }
        )
    )
}
