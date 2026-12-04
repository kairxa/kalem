use super::*;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct SameNamePair {
    pub local_path: String,
    pub local_key: Key,
    pub remote_key: Key,
    pub fold: String,
}

#[must_use]
pub fn same_name_pairs(
    state: &SyncState,
    local: &LocalView,
    remote: &RemoteView,
    vault: &VaultKeys,
) -> Vec<SameNamePair> {
    let mut out = Vec::new();
    let mut remote_folds: BTreeMap<String, Vec<Key>> = BTreeMap::new();
    for (key, object) in &remote.objects {
        if verify::below_floor(key, state, object) {
            continue;
        }
        let path = match object {
            types::RemoteObject::File { meta, .. } => meta.path.clone(),
            types::RemoteObject::Tomb { meta, .. } => meta.path.clone(),
            types::RemoteObject::Same { .. } => match state.entries.get(key) {
                Some(entry) => entry.path.clone(),
                None => continue,
            },
            types::RemoteObject::NeedsUpdate { .. }
            | types::RemoteObject::Unopenable { .. }
            | RemoteObject::Unknown { .. } => continue,
        };
        remote_folds
            .entry(fold_path(&path))
            .or_default()
            .push(key.clone());
    }
    let remote_keys: BTreeSet<Key> = remote.objects.keys().cloned().collect();
    let local_keys: BTreeSet<Key> = local
        .files
        .iter()
        .map(|(path, entry)| vault.key_of(path, &entry.ident))
        .collect();
    for (path, entry) in &local.files {
        let fold = fold_path(path);
        let Some(keys) = remote_folds.get(&fold) else {
            continue;
        };
        let local_key = vault.key_of(path, &entry.ident);
        for remote_key in keys {
            if remote_key == &local_key {
                continue;
            }
            if remote_keys.contains(&local_key) {
                continue;
            }
            if local_keys.contains(remote_key) {
                continue;
            }
            if !matches!(entry.ident, IdentOf::Id(_)) {
                continue;
            }
            out.push(SameNamePair {
                local_path: path.clone(),
                local_key: local_key.clone(),
                remote_key: remote_key.clone(),
                fold: fold.clone(),
            });
        }
    }
    out.sort_by(|a, b| a.local_path.cmp(&b.local_path));
    out
}

#[must_use]
pub fn differs_only_in_id_line(ours: &[u8], theirs: &[u8]) -> bool {
    let ours_text = String::from_utf8_lossy(ours);
    let theirs_text = String::from_utf8_lossy(theirs);
    let mut ours_lines: Vec<&str> = ours_text.lines().collect();
    let mut theirs_lines: Vec<&str> = theirs_text.lines().collect();
    if ours_lines.len() != theirs_lines.len() {
        return false;
    }
    let mut id_diff = 0;
    for (a, b) in ours_lines.drain(..).zip(theirs_lines.drain(..)) {
        if a == b {
            continue;
        }
        let a_id = a.trim_start().starts_with("id:")
            || a.trim_start().starts_with("\"id\":")
            || a.trim_start().starts_with("'id':");
        let b_id = b.trim_start().starts_with("id:")
            || b.trim_start().starts_with("\"id\":")
            || b.trim_start().starts_with("'id':");
        if a_id && b_id {
            id_diff += 1;
        } else {
            return false;
        }
    }
    id_diff > 0
}

#[must_use]
pub fn is_different_book(local_project_id: Option<&str>, remote_project_id: Option<&str>) -> bool {
    match (local_project_id, remote_project_id) {
        (Some(local), Some(remote)) => local != remote,
        _ => false,
    }
}
