use std::collections::{BTreeMap, BTreeSet};

use crate::crypto::unicode::fold_path;
use crate::local::{ApplyOp, LocalView, Opaque};
use crate::model::{B3, IdentOf, Key};
use crate::plan::layout;
use crate::plan::types::{LayoutObject, RemoteObject, RemoteView};
use crate::state::{Base, SyncState};
use crate::vault::VaultKeys;

#[must_use]
pub fn opaque_set(state: &SyncState, vault: &VaultKeys) -> Opaque {
    opaque_set_of(state, Some(vault))
}

#[must_use]
pub fn opaque_set_keyless(state: &SyncState) -> Opaque {
    opaque_set_of(state, None)
}

fn opaque_set_of(state: &SyncState, vault: Option<&VaultKeys>) -> Opaque {
    let mut out: Opaque = BTreeMap::new();
    for (key, entry) in &state.entries {
        if entry.ident.is_some() {
            continue;
        }
        if entry.stamp.device == state.device && !state.opaque_hold.contains(key) {
            continue;
        }
        if let Base::Live { blake3, .. } = entry.base {
            out.entry(entry.path.clone()).or_default().insert(blake3);
        }
    }
    for (key, record) in &state.applying {
        if record.stamp.device == state.device && !state.opaque_hold.contains(key) {
            continue;
        }
        let at_oid = vault.is_none_or(|vault| {
            record.states.iter().any(|(path, _)| {
                vault.key_of(path, &IdentOf::NoId) == *key
                    || vault.key_of(path, &IdentOf::Out) == *key
            })
        });
        if !at_oid {
            continue;
        }
        for (path, hash) in &record.states {
            let Some(found) = hash else { continue };
            out.entry(path.clone()).or_default().insert(*found);
        }
    }
    if out.is_empty() {
        return out;
    }
    let objects: BTreeMap<Key, LayoutObject> = state
        .entries
        .iter()
        .filter(|(_, entry)| matches!(entry.base, Base::Live { .. }))
        .map(|(key, entry)| {
            (
                key.clone(),
                LayoutObject {
                    path: entry.path.clone(),
                    ident: entry.ident.clone(),
                    children: Vec::new(),
                },
            )
        })
        .collect();
    let spellings = layout::settle_spellings(&objects);
    let held: Vec<(String, BTreeSet<B3>)> = out
        .iter()
        .map(|(path, hashes)| (path.clone(), hashes.clone()))
        .collect();
    for (path, hashes) in held {
        let spelled = layout::respell(&path, &spellings);
        if spelled != path {
            out.entry(spelled).or_default().extend(hashes);
        }
    }
    out
}

#[must_use]
pub fn opaque_for(state: &SyncState, vault: &VaultKeys, local: Option<&LocalView>) -> Opaque {
    spelled_on_disk(opaque_set(state, vault), local)
}

#[must_use]
pub fn unentried_on_disk(
    state: &SyncState,
    remote: &RemoteView,
    local: Option<&LocalView>,
) -> Opaque {
    let mut out: Opaque = BTreeMap::new();
    for (key, object) in &remote.objects {
        if state.entries.contains_key(key) {
            continue;
        }
        if let RemoteObject::File { meta, .. } = object
            && meta.ident.is_none()
        {
            out.entry(meta.path.clone())
                .or_default()
                .insert(meta.blake3);
        }
    }
    spelled_on_disk(out, local)
}

fn spelled_on_disk(mut out: Opaque, local: Option<&LocalView>) -> Opaque {
    let Some(local) = local else {
        return out;
    };
    if out.is_empty() {
        return out;
    }
    let mut by_fold: BTreeMap<String, BTreeSet<B3>> = BTreeMap::new();
    for (path, hashes) in &out {
        by_fold
            .entry(fold_path(path))
            .or_default()
            .extend(hashes.iter().copied());
    }
    for (path, found) in &local.files {
        if let Some(hash) = found.blake3
            && by_fold
                .get(&fold_path(path))
                .is_some_and(|hashes| hashes.contains(&hash))
        {
            out.entry(path.clone()).or_default().insert(hash);
        }
    }
    if !local.case_insensitive {
        return out;
    }
    let mut dirs: BTreeMap<String, &str> = BTreeMap::new();
    for path in local.files.keys() {
        for (at, _) in path.match_indices('/') {
            dirs.entry(fold_path(&path[..at])).or_insert(&path[..at]);
        }
    }
    let held: Vec<(String, BTreeSet<B3>)> = out
        .iter()
        .map(|(path, hashes)| (path.clone(), hashes.clone()))
        .collect();
    for (path, hashes) in held {
        let deepest = path
            .match_indices('/')
            .filter_map(|(at, _)| dirs.get(&fold_path(&path[..at])).map(|dir| (at, *dir)))
            .next_back();
        if let Some((at, dir)) = deepest {
            let on_disk = format!("{dir}{}", &path[at..]);
            if on_disk != path {
                out.entry(on_disk).or_default().extend(hashes);
            }
        }
    }
    out
}

#[must_use]
pub fn placed_into_scope(
    state: &SyncState,
    ops: &[ApplyOp],
    owners: &[super::OpOwners],
    scope: fn(&str) -> bool,
) -> Vec<Key> {
    let mut out = Vec::new();
    for (op, ownership) in ops.iter().zip(owners) {
        let (ApplyOp::Rename { from, to, expect }, super::OpOwners::File(keys)) = (op, ownership)
        else {
            continue;
        };
        if scope(from) || !scope(to) {
            continue;
        }
        let found = state
            .entries
            .get_key_value(&keys.owner)
            .filter(|(_, entry)| {
                entry.path == *from
                    && entry.ident.is_none()
                    && matches!(entry.base, Base::Live { blake3, .. } if blake3 == *expect)
            });
        if let Some((key, _)) = found {
            out.push(key.clone());
        }
    }
    out
}

#[must_use]
pub fn held_opaque(opaque: &Opaque, path: &str, hash: &B3) -> bool {
    opaque.get(path).is_some_and(|set| set.contains(hash))
}

pub fn merge_into(into: &mut Opaque, from: &Opaque) {
    for (path, hashes) in from {
        into.entry(path.clone())
            .or_default()
            .extend(hashes.iter().copied());
    }
}

#[must_use]
pub fn empty() -> BTreeMap<String, BTreeSet<B3>> {
    BTreeMap::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
    use crate::crypto::secret::ProjectKey;
    use crate::model::{DeviceId, Ident, Stamp, Version};
    use crate::state::{Applying, Base, Entry};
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

    fn device(text: &str) -> DeviceId {
        DeviceId::parse(text).expect("a device")
    }

    #[test]
    fn the_set_holds_received_opaque_bases_and_states() {
        let vault = vault();
        let other = device("bbbbbbbb");
        let hash = B3::of(b"opaque");
        let key = vault.key_of("research/note.md", &IdentOf::NoId);
        let state = SyncState {
            device: device("aaaaaaaa"),
            lamport: 0,
            lease: 64,
            cursor: None,
            entries: BTreeMap::from([(
                key.clone(),
                Entry {
                    path: "research/note.md".to_owned(),
                    version: Version::new("1".to_owned()),
                    stamp: Stamp {
                        counter: 1,
                        device: other.clone(),
                    },
                    base: Base::Live {
                        blake3: hash,
                        size: 6,
                    },
                    ident: None,
                    sealed_size: None,
                },
            )]),
            pending: BTreeMap::new(),
            applying: BTreeMap::from([(
                key.clone(),
                Applying {
                    version: Version::new("2".to_owned()),
                    stamp: Stamp {
                        counter: 2,
                        device: other,
                    },
                    states: vec![("research/note.md".to_owned(), Some(hash))],
                    place: false,
                },
            )]),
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
        };
        let set = opaque_set(&state, &vault);
        assert!(held_opaque(&set, "research/note.md", &hash));
        let mut ours = state;
        ours.entries.get_mut(&key).expect("an entry").stamp.device = device("aaaaaaaa");
        ours.applying.get_mut(&key).expect("a record").stamp.device = device("aaaaaaaa");
        let set = opaque_set(&ours, &vault);
        assert!(!held_opaque(&set, "research/note.md", &hash));
        let mut identified = ours;
        identified.entries.get_mut(&key).expect("an entry").ident = Ident::parse("x1");
        identified
            .entries
            .get_mut(&key)
            .expect("an entry")
            .stamp
            .device = device("bbbbbbbb");
        let set = opaque_set(&identified, &vault);
        assert!(!held_opaque(&set, "research/note.md", &hash));
        assert!(empty().is_empty());
    }

    #[test]
    fn the_set_holds_every_state_of_a_placed_opaque_record() {
        let vault = vault();
        let other = device("bbbbbbbb");
        let hash = B3::of(b"opaque");
        let key = vault.key_of("research/n.md", &IdentOf::NoId);
        let moved = vault.key_of("research/n-2.md", &IdentOf::NoId);
        assert_ne!(key, moved, "the placement moves keys");
        let state = SyncState {
            device: device("aaaaaaaa"),
            lamport: 0,
            lease: 64,
            cursor: None,
            entries: BTreeMap::from([(
                key.clone(),
                Entry {
                    path: "research/n.md".to_owned(),
                    version: Version::new("1".to_owned()),
                    stamp: Stamp {
                        counter: 1,
                        device: other.clone(),
                    },
                    base: Base::Live {
                        blake3: hash,
                        size: 6,
                    },
                    ident: None,
                    sealed_size: None,
                },
            )]),
            pending: BTreeMap::new(),
            applying: BTreeMap::from([(
                key.clone(),
                Applying {
                    version: Version::new("1".to_owned()),
                    stamp: Stamp {
                        counter: 1,
                        device: other,
                    },
                    states: vec![
                        ("research/n.md".to_owned(), Some(hash)),
                        ("research/n-2.md".to_owned(), Some(hash)),
                    ],
                    place: true,
                },
            )]),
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
        };
        let set = opaque_set(&state, &vault);
        assert!(held_opaque(&set, "research/n.md", &hash));
        assert!(
            held_opaque(&set, "research/n-2.md", &hash),
            "the placement target stays held"
        );
    }

    fn entry(path: &str, by: &DeviceId, hash: B3, ident: Option<&str>) -> Entry {
        Entry {
            path: path.to_owned(),
            version: Version::new("1".to_owned()),
            stamp: Stamp {
                counter: 1,
                device: by.clone(),
            },
            base: Base::Live {
                blake3: hash,
                size: 6,
            },
            ident: ident.and_then(Ident::parse),
            sealed_size: None,
        }
    }

    fn state_of(entries: Vec<(Key, Entry)>) -> SyncState {
        SyncState {
            device: device("aaaaaaaa"),
            lamport: 0,
            lease: 64,
            cursor: None,
            entries: entries.into_iter().collect(),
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

    #[test]
    fn the_keyless_set_holds_everything_the_keyed_one_does_and_more() {
        let vault = vault();
        let other = device("bbbbbbbb");
        let hash = B3::of(b"opaque");
        let plain = vault.key_of("research/n.md", &IdentOf::NoId);
        let scene = vault.key_of(
            "manuscript/ch1/a.md",
            &IdentOf::Id(Ident::parse("a1").expect("an id")),
        );
        let mut state = state_of(vec![(
            plain.clone(),
            entry("research/n.md", &other, hash, None),
        )]);
        let record = |path: &str, found: B3| Applying {
            version: Version::new("1".to_owned()),
            stamp: Stamp {
                counter: 1,
                device: other.clone(),
            },
            states: vec![(path.to_owned(), Some(found))],
            place: false,
        };
        state
            .applying
            .insert(plain.clone(), record("research/n.md", hash));
        let scene_hash = B3::of(b"scene");
        state
            .applying
            .insert(scene, record("manuscript/ch1/a.md", scene_hash));
        let keyed = opaque_set(&state, &vault);
        let keyless = opaque_set_keyless(&state);
        assert!(
            !held_opaque(&keyed, "manuscript/ch1/a.md", &scene_hash),
            "the keys leave an id-keyed record out"
        );
        assert!(
            held_opaque(&keyless, "manuscript/ch1/a.md", &scene_hash),
            "without keys it counts"
        );
        for (path, hashes) in &keyed {
            for found in hashes {
                assert!(
                    held_opaque(&keyless, path, found),
                    "the keyless set holds {path}"
                );
            }
        }
    }

    #[test]
    fn the_set_holds_a_received_file_at_the_layout_spelling() {
        let vault = vault();
        let other = device("bbbbbbbb");
        let hash = B3::of(b"opaque");
        let scene = vault.key_of(
            "manuscript/ch1/a.md",
            &IdentOf::Id(Ident::parse("a1").expect("an id")),
        );
        let key = vault.key_of("Manuscript/ch1/x.md", &IdentOf::NoId);
        let state = state_of(vec![
            (
                scene,
                entry("manuscript/ch1/a.md", &other, B3::of(b"a"), Some("a1")),
            ),
            (key, entry("Manuscript/ch1/x.md", &other, hash, None)),
        ]);
        let set = opaque_set(&state, &vault);
        assert!(held_opaque(&set, "Manuscript/ch1/x.md", &hash));
        assert!(
            held_opaque(&set, "manuscript/ch1/x.md", &hash),
            "held at the layout's spelling: {set:?}"
        );
        assert!(!held_opaque(&set, "manuscript/ch1/a.md", &hash));
    }

    #[test]
    fn the_set_holds_a_received_file_at_an_insensitive_disk_spelling() {
        let vault = vault();
        let other = device("bbbbbbbb");
        let hash = B3::of(b"opaque");
        let key = vault.key_of("Manuscript/ch1/x.md", &IdentOf::NoId);
        let state = state_of(vec![(
            key,
            entry("Manuscript/ch1/x.md", &other, hash, None),
        )]);
        let mut local = LocalView {
            files: BTreeMap::from([(
                "manuscript/CH1/b.md".to_owned(),
                crate::local::LocalEntry {
                    size: 1,
                    blake3: Some(B3::of(b"b")),
                    ident: IdentOf::NoId,
                },
            )]),
            stashes: BTreeMap::new(),
            project_id: None,
            complete: true,
            case_insensitive: true,
            adopted: Vec::new(),
        };
        let set = opaque_for(&state, &vault, Some(&local));
        assert!(held_opaque(&set, "Manuscript/ch1/x.md", &hash));
        assert!(
            held_opaque(&set, "manuscript/CH1/x.md", &hash),
            "held at the disk's spelling: {set:?}"
        );
        local.case_insensitive = false;
        let set = opaque_for(&state, &vault, Some(&local));
        assert_eq!(
            set.len(),
            1,
            "a case-sensitive disk keeps the path: {set:?}"
        );
    }

    #[test]
    fn the_set_holds_a_received_file_at_a_fold_twin_with_its_bytes() {
        let vault = vault();
        let other = device("bbbbbbbb");
        let hash = B3::of(b"opaque");
        let key = vault.key_of("Manuscript/ch1/x.md", &IdentOf::NoId);
        let state = state_of(vec![(
            key,
            entry("Manuscript/ch1/x.md", &other, hash, None),
        )]);
        let file = |hash: B3| crate::local::LocalEntry {
            size: 1,
            blake3: Some(hash),
            ident: IdentOf::NoId,
        };
        let local = LocalView {
            files: BTreeMap::from([
                ("manuscript/CH1/x.md".to_owned(), file(hash)),
                ("manuscript/CH1/y.md".to_owned(), file(hash)),
                ("MANUSCRIPT/ch1/x.md".to_owned(), file(B3::of(b"edited"))),
            ]),
            stashes: BTreeMap::new(),
            project_id: None,
            complete: true,
            case_insensitive: false,
            adopted: Vec::new(),
        };
        let set = opaque_for(&state, &vault, Some(&local));
        assert!(
            held_opaque(&set, "manuscript/CH1/x.md", &hash),
            "held where it stands: {set:?}"
        );
        assert!(
            !set.contains_key("manuscript/CH1/y.md"),
            "another fold stays out: {set:?}"
        );
        assert!(
            !set.contains_key("MANUSCRIPT/ch1/x.md"),
            "other bytes stay out: {set:?}"
        );
    }

    #[test]
    fn the_set_holds_a_flagged_own_entry_whatever_the_stamp() {
        let vault = vault();
        let own = device("aaaaaaaa");
        let hash = B3::of(b"opaque");
        let key = vault.key_of("manuscript/ch1/x.md", &IdentOf::NoId);
        let mut state = state_of(vec![(
            key.clone(),
            entry("manuscript/ch1/x.md", &own, hash, None),
        )]);
        assert!(
            opaque_set(&state, &vault).is_empty(),
            "an own unflagged entry is not held"
        );
        state.opaque_hold.insert(key);
        assert!(
            held_opaque(&opaque_set(&state, &vault), "manuscript/ch1/x.md", &hash),
            "a flagged own entry is held"
        );
    }

    #[test]
    fn a_rename_into_the_scope_flags_its_id_less_key() {
        fn scope(path: &str) -> bool {
            path.starts_with("manuscript/")
        }
        let vault = vault();
        let own = device("aaaaaaaa");
        let hash = B3::of(b"opaque");
        let key = vault.key_of("Manuscript/ch1/x.md", &IdentOf::Out);
        let scene = vault.key_of(
            "Manuscript/ch1/y.md",
            &IdentOf::Id(Ident::parse("y1").expect("an id")),
        );
        let state = state_of(vec![
            (key.clone(), entry("Manuscript/ch1/x.md", &own, hash, None)),
            (
                scene.clone(),
                entry("Manuscript/ch1/y.md", &own, hash, Some("y1")),
            ),
        ]);
        let rename = |from: &str, to: &str, expect: B3| ApplyOp::Rename {
            from: from.to_owned(),
            to: to.to_owned(),
            expect,
        };
        let owner = |key| super::super::OpOwners::File(super::super::OpKeys::single(key));
        assert_eq!(
            placed_into_scope(
                &state,
                &[rename("Manuscript/ch1/x.md", "manuscript/ch1/x.md", hash)],
                &[owner(&key)],
                scope
            ),
            vec![key.clone()],
            "into the scope flags the key"
        );
        assert!(
            placed_into_scope(
                &state,
                &[
                    rename("Manuscript/ch1/x.md", "Manuscript/ch2/x.md", hash),
                    rename("Manuscript/ch1/y.md", "manuscript/ch1/y.md", hash),
                    rename(
                        "Manuscript/ch1/x.md",
                        "manuscript/ch1/x.md",
                        B3::of(b"edited")
                    ),
                ],
                &[owner(&key), owner(&scene), owner(&key)],
                scope
            )
            .is_empty(),
            "out of scope, an id, or other bytes flag nothing"
        );
    }

    #[test]
    fn an_unentried_id_less_version_is_held_where_it_stands() {
        let vault = vault();
        let other = device("bbbbbbbb");
        let hash = B3::of(b"opaque");
        let meta = |path: &str, ident: Option<Ident>| crate::meta::FileMeta {
            path: path.to_owned(),
            stamp: Stamp {
                counter: 3,
                device: other.clone(),
            },
            base: None,
            size: 6,
            blake3: hash,
            deflate: false,
            blob: None,
            ident,
            rule: crate::meta::RULE,
        };
        let file = |path: &str, ident: Option<Ident>| RemoteObject::File {
            version: Version::new("7".to_owned()),
            meta: meta(path, ident),
            content: b"opaque".to_vec(),
        };
        let entried = vault.key_of("research/held.md", &IdentOf::NoId);
        let state = state_of(vec![(
            entried.clone(),
            entry("research/held.md", &other, hash, None),
        )]);
        let tomb = vault.key_of("manuscript/ch1/gone.md", &IdentOf::NoId);
        let remote = RemoteView {
            objects: BTreeMap::from([
                (
                    vault.key_of("manuscript/ch1/x.md", &IdentOf::NoId),
                    file("manuscript/ch1/x.md", None),
                ),
                (
                    vault.key_of(
                        "manuscript/ch1/y.md",
                        &IdentOf::Id(Ident::parse("y1").expect("an id")),
                    ),
                    file("manuscript/ch1/y.md", Ident::parse("y1")),
                ),
                (entried, file("research/held.md", None)),
                (
                    tomb,
                    RemoteObject::Tomb {
                        version: Version::new("8".to_owned()),
                        meta: crate::meta::TombMeta {
                            path: "manuscript/ch1/gone.md".to_owned(),
                            stamp: Stamp {
                                counter: 4,
                                device: other.clone(),
                            },
                            base: None,
                            ident: None,
                            rule: crate::meta::RULE,
                        },
                    },
                ),
            ]),
            complete: true,
        };
        let set = unentried_on_disk(&state, &remote, None);
        assert_eq!(
            set,
            BTreeMap::from([("manuscript/ch1/x.md".to_owned(), BTreeSet::from([hash]))]),
            "only the unentried id-less version is held"
        );
        let local_file = |hash: B3| crate::local::LocalEntry {
            size: 6,
            blake3: Some(hash),
            ident: IdentOf::NoId,
        };
        let local = LocalView {
            files: BTreeMap::from([
                ("manuscript/CH1/x.md".to_owned(), local_file(hash)),
                ("manuscript/ch1/gone.md".to_owned(), local_file(hash)),
                (
                    "Manuscript/ch1/x.md".to_owned(),
                    local_file(B3::of(b"edited")),
                ),
            ]),
            stashes: BTreeMap::new(),
            project_id: None,
            complete: true,
            case_insensitive: false,
            adopted: Vec::new(),
        };
        let set = unentried_on_disk(&state, &remote, Some(&local));
        assert!(
            held_opaque(&set, "manuscript/CH1/x.md", &hash),
            "held where it stands: {set:?}"
        );
        assert!(
            !set.contains_key("Manuscript/ch1/x.md") && !set.contains_key("manuscript/ch1/gone.md"),
            "other bytes and a tomb's fold stay out: {set:?}"
        );
    }
}
