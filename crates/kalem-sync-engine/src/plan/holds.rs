use super::*;

pub(super) fn hold_of(
    path: &str,
    local: &LocalView,
    state: &SyncState,
    key: &Key,
    ctx: &PlanCtx,
    holder_map: &BTreeMap<Ident, String>,
    verdicts: &BTreeMap<String, scope::ScopeVerdict>,
) -> Hold {
    if ctx.repeating.contains(path) {
        return Hold::Repeating;
    }
    match verdicts.get(path) {
        Some(scope::ScopeVerdict::Shadowed) => return Hold::Shadowed,
        Some(scope::ScopeVerdict::UnsafeName) => return Hold::UnsafeName,
        _ => {}
    }
    if state
        .parked
        .contains_key(&(key.clone(), crate::model::Lane::Writes))
    {
        return Hold::Unparseable;
    }
    let _ = (local, holder_map);
    Hold::Unparseable
}

pub(super) fn held_lands_theirs(
    out: &mut KeyDecision,
    key: &Key,
    path: &str,
    target: String,
    hash: B3,
    content: Vec<u8>,
) {
    if target != path {
        out.renames
            .push((key.clone(), path.to_owned(), target.clone(), hash));
    }
    out.writes
        .push((key.clone(), target, Body::inline(content), Expect::Is(hash)));
}

pub(super) fn name_frozen_wait(
    pendings: &mut Vec<(Key, Pending)>,
    state: &SyncState,
    remote: &RemoteView,
    key: &Key,
) {
    name_wait(pendings, state, remote, key, PendingHold::Frozen);
}

pub(super) fn name_wait(
    pendings: &mut Vec<(Key, Pending)>,
    state: &SyncState,
    remote: &RemoteView,
    key: &Key,
    hold: PendingHold,
) {
    if pendings.iter().any(|(named, _)| named == key) {
        return;
    }
    let Some(object) = remote.objects.get(key) else {
        return;
    };
    if state
        .entries
        .get(key)
        .is_some_and(|entry| entry.version == *object.version())
    {
        return;
    }
    pendings.push((
        key.clone(),
        Pending {
            version: object.version().clone(),
            hold: Some(hold),
        },
    ));
}
