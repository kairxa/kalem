use std::collections::{BTreeMap, BTreeSet};

use crate::crypto::unicode::fold_path;
use crate::local::LocalView;
use crate::model::{Ident, IdentOf, Key};
use crate::paths::{fold_groups, group_winner, path_ok};
use crate::state::{Base, SyncState};

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum ScopeVerdict {
    Sync,
    Shadowed,
    UnsafeName,
}

#[must_use]
pub fn groups(local: &LocalView) -> BTreeMap<String, Vec<String>> {
    let paths: Vec<String> = local.files.keys().cloned().collect();
    fold_groups(&paths)
}

#[must_use]
pub fn judge(local: &LocalView, state: &SyncState) -> BTreeMap<String, ScopeVerdict> {
    let mut out: BTreeMap<String, ScopeVerdict> = BTreeMap::new();
    for path in local.files.keys() {
        if !path_ok(path) {
            out.insert(path.clone(), ScopeVerdict::UnsafeName);
        } else {
            out.insert(path.clone(), ScopeVerdict::Sync);
        }
    }
    let entry_paths: BTreeSet<String> = state
        .entries
        .values()
        .map(|entry| entry.path.clone())
        .collect();
    for group in groups(local).values() {
        let held = group.iter().find(|path| entry_paths.contains(*path));
        let winner = group_winner(group, held.map(String::as_str));
        for path in group {
            if Some(path.as_str()) != winner && out[path] == ScopeVerdict::Sync {
                out.insert(path.clone(), ScopeVerdict::Shadowed);
            }
        }
    }
    out
}

fn path_key(path: &str) -> Vec<&str> {
    path.strip_suffix(".md")
        .unwrap_or(path)
        .split('/')
        .collect()
}

fn parseable(ident: &IdentOf) -> bool {
    matches!(ident, IdentOf::Id(_) | IdentOf::NoId)
}

#[must_use]
pub fn holders(
    local: &LocalView,
    state: &SyncState,
    keys: &crate::vault::VaultKeys,
) -> BTreeMap<Ident, String> {
    let mut by_ident: BTreeMap<Ident, Vec<String>> = BTreeMap::new();
    for (path, entry) in &local.files {
        let held = match &entry.ident {
            IdentOf::Id(found) => Some(found.clone()),
            IdentOf::Unparseable { ident: Some(found) } => Some(found.clone()),
            IdentOf::Out | IdentOf::NoId | IdentOf::Unparseable { ident: None } => None,
        };
        if let Some(found) = held {
            let _ = keys;
            by_ident.entry(found).or_default().push(path.clone());
        }
    }
    let entry_for: BTreeMap<&Ident, _> = state
        .entries
        .iter()
        .filter_map(|(key, entry)| entry.ident.as_ref().map(|ident| (ident, (key, entry))))
        .collect();
    let mut out = BTreeMap::new();
    for (ident, mut paths) in by_ident {
        if paths.len() == 1 {
            out.insert(ident, paths.pop().expect("one path"));
            continue;
        }
        if let Some((key, entry)) = entry_for.get(&ident)
            && let Some(wanted) = state
                .applying
                .get(key)
                .and_then(|record| super::applying::placement_holder(record, local, &paths))
                .or_else(|| paths.contains(&entry.path).then_some(&entry.path))
        {
            out.insert(ident, wanted.clone());
            continue;
        }
        paths.sort_by(|a, b| {
            let pa = local
                .files
                .get(a)
                .map(|e| parseable(&e.ident))
                .unwrap_or(false);
            let pb = local
                .files
                .get(b)
                .map(|e| parseable(&e.ident))
                .unwrap_or(false);
            pb.cmp(&pa).then_with(|| path_key(a).cmp(&path_key(b)))
        });
        out.insert(ident, paths[0].clone());
    }
    out
}

#[must_use]
pub fn is_non_holder(path: &str, ident: &IdentOf, holder_map: &BTreeMap<Ident, String>) -> bool {
    let held = match ident {
        IdentOf::Id(found) => Some(found),
        IdentOf::Unparseable { ident: Some(found) } => Some(found),
        IdentOf::Out | IdentOf::NoId | IdentOf::Unparseable { ident: None } => None,
    };
    match held {
        Some(found) => holder_map.get(found).is_some_and(|holder| holder != path),
        None => false,
    }
}

#[must_use]
pub fn is_unknown(path: &str, local: &LocalView, holder_map: &BTreeMap<Ident, String>) -> bool {
    let Some(entry) = local.files.get(path) else {
        return false;
    };
    if entry.blake3.is_none() {
        return true;
    }
    if is_non_holder(path, &entry.ident, holder_map) {
        return true;
    }
    matches!(
        entry.ident,
        IdentOf::NoId | IdentOf::Unparseable { ident: None }
    )
}

pub(super) fn entry_file<'a>(
    entry_path: &str,
    local: &'a LocalView,
) -> Option<(&'a String, &'a crate::local::LocalEntry)> {
    if let Some(found) = local.files.get_key_value(entry_path) {
        return Some(found);
    }
    if !local.case_insensitive {
        return None;
    }
    local
        .files
        .iter()
        .find(|(path, _)| super::same_path(path, entry_path, true))
}

#[must_use]
pub fn exile_of(
    key: &Key,
    local: &LocalView,
    state: &SyncState,
    keys: &crate::vault::VaultKeys,
) -> Option<String> {
    if local.case_insensitive {
        return None;
    }
    let entry = state.entries.get(key)?;
    let crate::state::Base::Live { blake3: base, .. } = entry.base else {
        return None;
    };
    let ident = entry.ident.as_ref()?;
    if keys.key_of(&entry.path, &IdentOf::Id(ident.clone())) != *key
        || local.files.contains_key(&entry.path)
    {
        return None;
    }
    let fold = fold_path(&entry.path);
    let mut twins = local
        .files
        .iter()
        .filter(|(path, _)| *path != &entry.path && fold_path(path) == fold);
    let (path, found) = twins.next()?;
    if twins.next().is_some() {
        return None;
    }
    (found.ident == IdentOf::Out
        && found.blake3 == Some(base)
        && super::same_path(path, &entry.path, true))
    .then(|| path.clone())
}

#[must_use]
pub fn is_exile(
    path: &str,
    local: &LocalView,
    state: &SyncState,
    keys: &crate::vault::VaultKeys,
) -> bool {
    !local.case_insensitive
        && local
            .files
            .get(path)
            .is_some_and(|found| found.ident == IdentOf::Out)
        && state.entries.iter().any(|(key, entry)| {
            super::same_path(path, &entry.path, true)
                && exile_of(key, local, state, keys).as_deref() == Some(path)
        })
}

#[must_use]
pub fn local_for_key(
    key: &Key,
    local: &LocalView,
    state: &SyncState,
    keys: &crate::vault::VaultKeys,
    holder_map: &BTreeMap<Ident, String>,
    verdicts: &BTreeMap<String, ScopeVerdict>,
) -> Option<String> {
    let entry = state.entries.get(key);
    if let Some(entry) = entry
        && let Some(ident) = &entry.ident
        && keys.key_of(&entry.path, &IdentOf::Id(ident.clone())) == *key
    {
        if let Some(holder) = holder_map.get(ident) {
            return Some(holder.clone());
        }
        if let Some((at, found)) = entry_file(&entry.path, local)
            && (is_unknown(at, local, holder_map) || is_non_holder(at, &found.ident, holder_map))
        {
            return Some(at.clone());
        }
        return exile_of(key, local, state, keys);
    }
    for (ident, holder) in holder_map {
        if keys.key_of(holder, &IdentOf::Id(ident.clone())) == *key {
            return Some(holder.clone());
        }
    }
    let mut candidates: Vec<String> = Vec::new();
    for (path, found) in &local.files {
        if verdicts.get(path) == Some(&ScopeVerdict::Shadowed) {
            continue;
        }
        if is_non_holder(path, &found.ident, holder_map) {
            continue;
        }
        if is_exile(path, local, state, keys) {
            continue;
        }
        let has_ident = matches!(
            found.ident,
            IdentOf::Id(_) | IdentOf::Unparseable { ident: Some(_) }
        );
        if has_ident {
            continue;
        }
        if keys.key_of(path, &found.ident) == *key {
            candidates.push(path.clone());
        } else if let Some(entry) = entry
            && fold_path(path) == fold_path(&entry.path)
            && entry.ident.is_none()
        {
            candidates.push(path.clone());
        }
    }
    if candidates.is_empty() {
        if let Some(entry) = entry
            && let Some(found) = local.files.get(&entry.path)
            && matches!(
                found.ident,
                IdentOf::NoId | IdentOf::Unparseable { .. } | IdentOf::Out
            )
        {
            return Some(entry.path.clone());
        }
        return None;
    }
    candidates.sort();
    let winner = group_winner(&candidates, entry.map(|e| e.path.as_str()));
    winner.map(str::to_owned)
}

pub(super) fn another_live_entry_at(
    key: &Key,
    path: &str,
    state: &SyncState,
    local: &LocalView,
) -> bool {
    state.entries.iter().any(|(other, entry)| {
        other != key
            && matches!(entry.base, Base::Live { .. })
            && super::same_path(&entry.path, path, local.case_insensitive)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
    use crate::crypto::secret::ProjectKey;
    use crate::model::{B3, DeviceId};
    use crate::vault::VaultKeys;
    use std::collections::{BTreeMap, BTreeSet};
    use zeroize::Zeroizing;

    fn vault() -> VaultKeys {
        let pk = ProjectKey::from_bytes(Zeroizing::new([0x5au8; 32]));
        VaultKeys {
            rpid: "a".repeat(26),
            content: content_key(&pk),
            name: name_key(&pk),
            blob: blob_key(&pk),
            ident: ident_key(&pk),
        }
    }

    fn device() -> DeviceId {
        DeviceId::parse("abcdefgh").expect("a test device")
    }

    fn state() -> SyncState {
        SyncState {
            device: device(),
            lamport: 0,
            lease: 64,
            cursor: None,
            entries: BTreeMap::new(),
            pending: BTreeMap::new(),
            applying: BTreeMap::new(),
            strays: BTreeMap::new(),
            parked: BTreeMap::new(),
            pause: None,
            bulk_keep: BTreeSet::new(),
            opaque_hold: BTreeSet::new(),
            first_sync: None,
            first_sync_cleanup: Default::default(),
            remote_missing: Default::default(),
            adopted_reports: BTreeMap::new(),
            eol_forms: BTreeMap::new(),
            activity: Default::default(),
            history: Default::default(),
            provisional: false,
        }
    }

    fn view(files: Vec<(&str, IdentOf)>) -> LocalView {
        LocalView {
            files: files
                .into_iter()
                .map(|(path, ident)| {
                    (
                        path.to_owned(),
                        crate::local::LocalEntry {
                            size: 3,
                            blake3: Some(B3::of(b"hey")),
                            ident,
                        },
                    )
                })
                .collect(),
            stashes: BTreeMap::new(),
            project_id: None,
            complete: true,
            case_insensitive: false,
            adopted: Vec::new(),
        }
    }

    fn ident_of(text: &str) -> IdentOf {
        IdentOf::Id(Ident::parse(text).expect("an ident"))
    }

    #[test]
    fn unsafe_names_and_shadows_are_held() {
        let local = view(vec![
            ("manuscript/ok.md", ident_of("a1")),
            ("manuscript/bad<.md", ident_of("b2")),
            ("manuscript/Twin.md", ident_of("c3")),
            ("manuscript/twin.md", ident_of("d4")),
        ]);
        let judged = judge(&local, &state());
        assert_eq!(judged["manuscript/bad<.md"], ScopeVerdict::UnsafeName);
        assert_eq!(judged["manuscript/Twin.md"], ScopeVerdict::Sync);
        assert_eq!(judged["manuscript/twin.md"], ScopeVerdict::Shadowed);
    }

    #[test]
    fn the_entry_path_wins_its_fold_group() {
        let keys = vault();
        let _ = keys;
        let mut state = state();
        state.entries.insert(
            Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key"),
            crate::state::Entry {
                path: "manuscript/twin.md".to_owned(),
                version: crate::model::Version::new("1".to_owned()),
                stamp: crate::model::Stamp {
                    counter: 1,
                    device: device(),
                },
                base: crate::state::Base::Live {
                    blake3: B3::of(b"hey"),
                    size: 3,
                },
                ident: Ident::parse("d4"),
                sealed_size: None,
            },
        );
        let local = view(vec![
            ("manuscript/Twin.md", ident_of("c3")),
            ("manuscript/twin.md", ident_of("d4")),
        ]);
        let judged = judge(&local, &state);
        assert_eq!(judged["manuscript/twin.md"], ScopeVerdict::Sync);
        assert_eq!(judged["manuscript/Twin.md"], ScopeVerdict::Shadowed);
    }

    #[test]
    fn two_holders_elect_one_and_the_other_has_no_key() {
        let keys = vault();
        let local = view(vec![
            ("manuscript/a.md", ident_of("dup1")),
            ("manuscript/b.md", ident_of("dup1")),
        ]);
        let held = holders(&local, &state(), &keys);
        let id = Ident::parse("dup1").expect("an ident");
        assert_eq!(held[&id], "manuscript/a.md");
        assert!(!is_non_holder("manuscript/a.md", &ident_of("dup1"), &held));
        assert!(is_non_holder("manuscript/b.md", &ident_of("dup1"), &held));
    }

    #[test]
    fn l33_only_a_matching_placement_destination_wins_over_the_entry_path() {
        use crate::model::{Stamp, Version};
        use crate::state::{Applying, Base, Entry};

        let keys = vault();
        let entry_path = "manuscript/a.md";
        let dodge_path = "manuscript/b.md";
        let respelled_dodge = "Manuscript/b.md";
        let id = Ident::parse("dup1").expect("an ident");
        let ident = IdentOf::Id(id.clone());
        let key = keys.key_of(entry_path, &ident);
        let hash = B3::of(b"hey");
        let version = Version::new("1".to_owned());
        let stamp = Stamp {
            counter: 1,
            device: device(),
        };
        let mut state = state();
        state.entries.insert(
            key.clone(),
            Entry {
                path: entry_path.to_owned(),
                version: version.clone(),
                stamp: stamp.clone(),
                base: Base::Live {
                    blake3: hash,
                    size: 3,
                },
                ident: Some(id.clone()),
                sealed_size: None,
            },
        );
        state.applying.insert(
            key.clone(),
            Applying {
                version,
                stamp,
                states: vec![
                    (entry_path.to_owned(), Some(hash)),
                    (dodge_path.to_owned(), Some(hash)),
                ],
                place: true,
            },
        );

        let local = view(vec![
            (entry_path, ident.clone()),
            (dodge_path, ident.clone()),
        ]);
        assert_eq!(holders(&local, &state, &keys)[&id], dodge_path);

        let mut local = view(vec![(entry_path, ident.clone()), (respelled_dodge, ident)]);
        assert_eq!(holders(&local, &state, &keys)[&id], entry_path);
        local.case_insensitive = true;
        assert_eq!(holders(&local, &state, &keys)[&id], respelled_dodge);

        state.applying.get_mut(&key).unwrap().place = false;
        assert_eq!(holders(&local, &state, &keys)[&id], entry_path);

        let source = "manuscript/source.md";
        let receipt = state.applying.get_mut(&key).unwrap();
        receipt.place = true;
        receipt.states[0].0 = source.to_owned();
        let ident = IdentOf::Id(id.clone());
        local = view(vec![(entry_path, ident.clone()), (source, ident)]);
        assert_eq!(holders(&local, &state, &keys)[&id], entry_path);
    }
}
