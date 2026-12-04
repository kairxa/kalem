use super::*;

pub(super) fn key_change_new_key(
    old_key: &Key,
    state: &SyncState,
    local: &LocalView,
    vault: &VaultKeys,
    holder_map: &BTreeMap<Ident, String>,
) -> Option<Key> {
    let entry = state.entries.get(old_key)?;
    let Base::Live { blake3, .. } = entry.base else {
        return None;
    };
    for (path, found) in &local.files {
        if found.blake3 != Some(blake3) {
            continue;
        }
        if scope::is_non_holder(path, &found.ident, holder_map)
            || scope::is_exile(path, local, state, vault)
        {
            continue;
        }
        let key = vault.key_of(path, &found.ident);
        if key != *old_key {
            return Some(key);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub(super) fn put_back_id(
    old_key: &Key,
    entry: &Entry,
    path: &str,
    found: &crate::local::LocalEntry,
    state: &SyncState,
    view: &RemoteView,
    local: &LocalView,
    vault: &VaultKeys,
    config: &Config,
    ctx: &PlanCtx,
    local_bytes: &BTreeMap<String, Vec<u8>>,
) -> Option<Vec<u8>> {
    let old_id = entry.ident.as_ref()?;
    if !matches!(entry.base, Base::Live { .. })
        || ctx.vanish_bare.contains(old_key)
        || ctx.vacated_entries.get(old_key) == Some(&entry.path)
    {
        return None;
    }
    let IdentOf::Id(new_id) = &found.ident else {
        return None;
    };
    let new_key = vault.key_of(path, &found.ident);
    if new_key == *old_key
        || state.entries.contains_key(&new_key)
        || view.objects.contains_key(&new_key)
        || matches!(origin_at(ctx, path), SchedOrigin::Kalem)
    {
        return None;
    }
    let elsewhere = local.files.iter().any(|(other_path, other)| {
        other_path != path
            && matches!(
                &other.ident,
                IdentOf::Id(id) | IdentOf::Unparseable { ident: Some(id) } if id == new_id
            )
    });
    if elsewhere {
        return None;
    }
    let bytes = local_bytes.get(path)?;
    let (start, end) = id_value_spans(bytes)
        .into_iter()
        .find(|(start, end)| &bytes[*start..*end] == new_id.as_str().as_bytes())?;
    let old = old_id.as_str().as_bytes();
    let carries = |part: &[u8]| part.windows(old.len()).any(|window| window == old);
    if !carries(&bytes[..start]) && !carries(&bytes[end..]) {
        return None;
    }
    let mut back = Vec::with_capacity(bytes.len());
    back.extend_from_slice(&bytes[..start]);
    back.extend_from_slice(old);
    back.extend_from_slice(&bytes[end..]);
    ((config.id_line)(path, &back).as_ref() == Some(old_id)).then_some(back)
}

pub(super) fn another_entrys_own_file_at(
    key: &Key,
    path: &str,
    state: &SyncState,
    local: &LocalView,
    vault: &VaultKeys,
) -> bool {
    local.files.get(path).is_some_and(|found| {
        let at_key = vault.key_of(path, &found.ident);
        at_key != *key
            && state
                .entries
                .get(&at_key)
                .is_some_and(|other| other.path == path && matches!(other.base, Base::Live { .. }))
    })
}
