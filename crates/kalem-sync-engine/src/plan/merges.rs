use super::*;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn plan_merges(
    state: &SyncState,
    local: &LocalView,
    remote: &RemoteView,
    placed: &BTreeMap<Key, self::types::Placed>,
    _layout_objects: &BTreeMap<Key, LayoutObject>,
    ctx: &PlanCtx,
    local_bytes: &BTreeMap<String, Vec<u8>>,
    graced: &BTreeSet<Key>,
    unplaceable: &BTreeSet<Key>,
) -> (
    Vec<(ApplyOp, Key)>,
    Vec<(OpKeys, String, String, B3)>,
    Vec<(OpKeys, String, Body, Expect)>,
    Vec<Push>,
    Vec<(Key, Hold)>,
    Vec<Notice>,
) {
    let mut copies = Vec::new();
    let mut renames = Vec::new();
    let mut writes = Vec::new();
    let mut pushes = Vec::new();
    let mut holds = Vec::new();
    let mut notices = Vec::new();
    for (key, at) in placed {
        if at.kind != PlaceKind::Merge {
            continue;
        }
        if graced.contains(key) {
            continue;
        }
        if unplaceable.contains(key) {
            holds.push((key.clone(), Hold::Unplaced));
            notices.push(Notice::new(
                Some(key.clone()),
                KeyKind::MergeWaitsHeld,
                "a merge waits behind a held key".to_owned(),
            ));
            continue;
        }
        if state
            .parked
            .contains_key(&(key.clone(), crate::model::Lane::Writes))
        {
            holds.push((key.clone(), Hold::Unplaced));
            notices.push(Notice::new(
                Some(key.clone()),
                KeyKind::MergeWaitsParked,
                "a merge waits behind a parked key".to_owned(),
            ));
            continue;
        }
        let Some(entry) = state.entries.get(key) else {
            continue;
        };
        if remote
            .objects
            .get(key)
            .is_some_and(|object| object.version() != &entry.version)
        {
            continue;
        }
        let winner_key = placed
            .iter()
            .find(|(_, p)| p.kind == PlaceKind::Keep && fold_path(&p.path) == fold_path(&at.path))
            .map(|(k, _)| k.clone());
        let winner_open =
            winner_key
                .as_ref()
                .and_then(|winner_key| match remote.objects.get(winner_key) {
                    Some(RemoteObject::File { content, .. }) => Some(content.clone()),
                    _ => None,
                });
        let (Some(winner_key), Some(winner_open)) = (winner_key, winner_open) else {
            holds.push((key.clone(), Hold::Unplaced));
            notices.push(Notice::new(
                Some(key.clone()),
                KeyKind::MergeWaitsBytes,
                "a merge waits for the winner's bytes".to_owned(),
            ));
            continue;
        };
        let loser_bytes = local
            .files
            .keys()
            .find(|p| *p == &entry.path)
            .and_then(|p| local_bytes.get(p).cloned())
            .map(|bytes| (bytes, crate::local::CopyOrigin::LocalPreserved))
            .or_else(|| match remote.objects.get(key) {
                Some(RemoteObject::File { content, .. }) => {
                    Some((content.clone(), crate::local::CopyOrigin::OtherPreserved))
                }
                _ => None,
            });
        let loser_readable = local
            .files
            .get(&entry.path)
            .and_then(|found| found.blake3)
            .is_some();
        if loser_bytes.is_none() && loser_readable {
            holds.push((key.clone(), Hold::Unplaced));
            notices.push(Notice::new(
                Some(key.clone()),
                KeyKind::MergeWaitsBytes,
                "a merge waits for the loser's bytes".to_owned(),
            ));
            continue;
        }
        if let Some((loser_bytes, origin)) = loser_bytes {
            copies.push((
                ApplyOp::Copy {
                    original: entry.path.clone(),
                    bytes: Body::inline(loser_bytes),
                    secs: ctx.secs,
                    origin,
                },
                key.clone(),
            ));
        }
        let keys = OpKeys {
            planner: key.clone(),
            owner: winner_key.clone(),
            displaced: Some(key.clone()),
        };
        let winner = placed[&winner_key].path.clone();
        {
            let path = entry.path.clone();
            if local.files.contains_key(&path)
                && path != winner
                && let Some(found) = local.files.get(&path)
                && let Some(hash) = found.blake3
            {
                renames.push((keys.clone(), path.clone(), winner.clone(), hash));
            }
            if let Some(RemoteObject::File { content, .. }) = remote.objects.get(key) {
                let _ = content;
            }
            if let Some(found) = local.files.get(&path)
                && let Some(hash) = found.blake3
            {
                writes.push((keys, winner, Body::inline(winner_open), Expect::Is(hash)));
            }
        }
        pushes.push(Push {
            key: key.clone(),
            reason: PushReason::Merge,
            cond: Cond::IfMatch(entry.version.clone()),
            path: entry.path.clone(),
            blake3: None,
            size: None,
            ident: entry.ident.clone(),
            base: Some(entry.stamp.clone()),
        });
    }
    (copies, renames, writes, pushes, holds, notices)
}
