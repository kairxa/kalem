use std::collections::BTreeSet;

use super::*;
use crate::local::LocalView;
use crate::model::{B3, Key};
use crate::state::{Applying, SyncState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    Adopt,
    Same,
    Writer,
}

#[must_use]
pub fn settle(record: &Applying, local: &LocalView, case_insensitive: bool) -> Settled {
    if record.place {
        return if local
            .files
            .iter()
            .any(|(path, found)| matches_placement(record, path, found.blake3, case_insensitive))
        {
            Settled::Same
        } else {
            Settled::Writer
        };
    }
    let mut last_match = false;
    let mut any_match = false;
    for (index, (path, hash)) in record.states.iter().enumerate() {
        let is_last = index + 1 == record.states.len();
        let found = local
            .files
            .iter()
            .find(|(p, _)| same_path(p, path, case_insensitive));
        let matches = match (found, hash) {
            (Some((_, entry)), wanted) => entry.blake3 == *wanted,
            (None, None) => local.complete,
            (None, Some(_)) => false,
        };
        if let Some((_, entry)) = found
            && entry.blake3.is_none()
        {
            continue;
        }
        if matches {
            any_match = true;
            if is_last {
                last_match = true;
            }
        }
    }
    if last_match {
        Settled::Adopt
    } else if any_match {
        Settled::Same
    } else {
        Settled::Writer
    }
}

fn placement_steps(record: &Applying) -> impl DoubleEndedIterator<Item = &[(String, Option<B3>)]> {
    record.states.chunks(2).filter(|step| {
        record.place
            && match step {
                [(from, before), (to, after)] => from != to && before == after,
                [_] => true,
                _ => false,
            }
    })
}

fn matches_placement_state(
    (at, recorded): &(String, Option<B3>),
    path: &str,
    hash: Option<B3>,
    case_insensitive: bool,
) -> bool {
    hash.is_some() && *recorded == hash && same_path(at, path, case_insensitive)
}

pub(super) fn matches_placement(
    record: &Applying,
    path: &str,
    hash: Option<B3>,
    case_insensitive: bool,
) -> bool {
    placement_steps(record)
        .flatten()
        .any(|state| matches_placement_state(state, path, hash, case_insensitive))
}

pub(super) fn holds_placement_respelled(
    record: &Applying,
    path: &str,
    bytes: &[u8],
    forms: &BTreeMap<B3, [B3; 2]>,
) -> bool {
    placement_steps(record).flatten().any(|(at, recorded)| {
        r5::respells(at, path)
            && recorded.is_some_and(|recorded| r5::is_eol_flip(bytes, recorded, forms))
    })
}

pub(super) fn placement_holder<'a>(
    record: &Applying,
    local: &'a LocalView,
    candidates: &[String],
) -> Option<&'a String> {
    placement_steps(record).rev().find_map(|step| {
        let target = step.last()?;
        let (path, found) = scope::entry_file(&target.0, local)?;
        (candidates.contains(path)
            && matches_placement_state(target, path, found.blake3, local.case_insensitive))
        .then_some(path)
    })
}

fn rename_only(record: &Applying) -> bool {
    !record.states.is_empty() && record.states.chunks(2).all(is_rename_step)
}

pub(super) fn matches_keep_respell(
    record: &Applying,
    entry: &Entry,
    path: &str,
    hash: B3,
    case_insensitive: bool,
) -> bool {
    !record.place
        && record.version == entry.version
        && rename_only(record)
        && record.states.as_chunks::<2>().0.iter().any(|pair| {
            same_path(&pair[0].0, &entry.path, case_insensitive)
                && matches_placement_state(&pair[1], path, Some(hash), case_insensitive)
        })
}

fn is_rename_step(step: &[(String, Option<B3>)]) -> bool {
    matches!(step, [(from, Some(before)), (to, Some(after))]
        if from != to && before == after)
}

fn matches_recorded_file(
    record: &Applying,
    path: &str,
    hash: Option<B3>,
    local: &LocalView,
) -> bool {
    record
        .states
        .iter()
        .any(|state| matches_placement_state(state, path, hash, local.case_insensitive))
}

pub(super) fn matches_edit_rename(
    record: &Applying,
    path: &str,
    hash: Option<B3>,
    entry: &Entry,
    local: &LocalView,
) -> bool {
    matches!(entry.base, Base::Live { blake3, .. } if hash != Some(blake3))
        && rename_only(record)
        && matches_recorded_file(record, path, hash, local)
}

pub(super) fn can_adopt(
    record: &Applying,
    entry: Option<&Entry>,
    object: Option<&RemoteObject>,
) -> bool {
    let carried = record.states.last().and_then(|(_, hash)| *hash);
    if carried.is_some()
        && entry.is_some_and(|entry| entry.version == record.version && entry.base == Base::Tomb)
    {
        return false;
    }
    if !rename_only(record) {
        return true;
    }
    match object {
        Some(RemoteObject::File { version, meta, .. }) if version == &record.version => {
            carried == Some(meta.blake3)
        }
        Some(RemoteObject::Tomb { version, .. }) if version == &record.version => false,
        _ => entry.is_none_or(
            |entry| matches!(entry.base, Base::Live { blake3, .. } if carried == Some(blake3)),
        ),
    }
}

pub(super) fn settles_unchanged(
    record: &Applying,
    path: &str,
    hash: Option<B3>,
    entry: &Entry,
    local: &LocalView,
) -> bool {
    if record.place {
        matches!(entry.base, Base::Live { blake3, .. } if hash == Some(blake3))
            && matches_placement(record, path, hash, local.case_insensitive)
    } else {
        matches!(entry.base, Base::Live { blake3, .. } if hash == Some(blake3))
            && matches_recorded_file(record, path, hash, local)
    }
}

#[must_use]
pub fn is_engine_made(
    key: &Key,
    local: &LocalView,
    applying: &std::collections::BTreeMap<Key, Applying>,
) -> bool {
    let Some(record) = applying.get(key) else {
        return false;
    };
    matches!(settle(record, local, false), Settled::Adopt | Settled::Same)
}

#[must_use]
pub fn obsolete(state: &SyncState, fresh: &BTreeSet<Key>, case_insensitive: bool) -> Vec<Key> {
    state
        .applying
        .iter()
        .filter(|(key, record)| {
            !fresh.contains(*key)
                && state.entries.get(*key).is_some_and(|entry| {
                    if record.place {
                        placement_confirmed(record, entry, case_insensitive)
                    } else {
                        entry.version != record.version && entry.stamp > record.stamp
                    }
                })
        })
        .map(|(key, _)| key.clone())
        .collect()
}

pub(crate) fn placement_confirmed(
    record: &Applying,
    entry: &Entry,
    case_insensitive: bool,
) -> bool {
    record.place
        && entry.version != record.version
        && entry.stamp > record.stamp
        && matches!(entry.base, Base::Live { blake3, .. } if
        placement_steps(record).filter_map(|step| step.last()).any(
            |(path, hash)| same_path(path, &entry.path, case_insensitive)
                && *hash == Some(blake3)
        ))
}

#[must_use]
pub fn placement_cleared_by_writer(
    record: &Applying,
    entry: Option<&Entry>,
    local: &LocalView,
    bytes: &BTreeMap<String, Vec<u8>>,
    forms: &BTreeMap<B3, [B3; 2]>,
) -> bool {
    if !record.place || !local.complete {
        return false;
    }
    let at_a_state = placement_steps(record).flatten().any(|state| {
        scope::entry_file(&state.0, local).is_some_and(|(path, found)| {
            found.blake3.is_none()
                || matches_placement_state(state, path, found.blake3, local.case_insensitive)
        })
    });
    let respelled = entry.is_some_and(|entry| entry.version == record.version)
        && bytes
            .iter()
            .any(|(path, ours)| holds_placement_respelled(record, path, ours, forms));
    !(at_a_state || respelled)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn plan_applying(
    state: &SyncState,
    local: &LocalView,
    remote: &RemoteView,
    ops: &[ApplyOp],
    owners: &[OpOwners],
    placed: &BTreeMap<Key, self::types::Placed>,
    adopts: &[(Key, Entry)],
    pushes: &[Push],
) -> (Vec<(Key, Applying)>, BTreeSet<Key>) {
    debug_assert_eq!(ops.len(), owners.len());
    let adopts: BTreeMap<_, _> = adopts.iter().map(|(key, entry)| (key, entry)).collect();
    let pushing: BTreeSet<_> = pushes.iter().map(|push| &push.key).collect();
    let mut linked = BTreeSet::new();
    let mut records: BTreeMap<Key, Applying> = BTreeMap::new();
    for (op, ownership) in ops.iter().zip(owners) {
        linked.extend(
            ownership
                .affected()
                .filter(|key| adopts.contains_key(key))
                .cloned(),
        );
        let OpOwners::File(keys) = ownership else {
            continue;
        };
        let (before, after) = match op {
            ApplyOp::Write {
                path,
                bytes,
                expect,
            } => (
                (
                    path,
                    match expect {
                        Expect::Absent => None,
                        Expect::Is(hash) => Some(*hash),
                    },
                ),
                (path, Some(B3::of(bytes.bytes()))),
            ),
            ApplyOp::Remove { path, expect, .. } => ((path, Some(*expect)), (path, None)),
            ApplyOp::Rename { from, to, expect } => ((from, Some(*expect)), (to, Some(*expect))),
            ApplyOp::Copy { .. } => unreachable!("copy has copy owners"),
        };
        for key in keys.affected() {
            let received = adopts
                .get(key)
                .map(|entry| (&entry.version, &entry.stamp, false));
            let placement_or_push = || {
                if key != &keys.owner || !matches!(op, ApplyOp::Rename { .. }) {
                    return None;
                }
                let object = remote.objects.get(key);
                if let Some(entry) = state.entries.get(key)
                    && object.is_none_or(|object| object.version() == &entry.version)
                    && (placed.get(key).is_some_and(|at| {
                        at.path == *after.0 && matches!(at.kind, PlaceKind::Move | PlaceKind::Split)
                    }) || state.applying.get(key).is_some_and(|record| {
                        matches_placement(record, before.0, before.1, local.case_insensitive)
                    }))
                {
                    return Some((&entry.version, &entry.stamp, true));
                }
                if !pushing.contains(key) {
                    return None;
                }
                match object {
                    Some(RemoteObject::File { version, meta, .. }) => {
                        Some((version, &meta.stamp, false))
                    }
                    Some(RemoteObject::Tomb { version, meta }) => {
                        Some((version, &meta.stamp, false))
                    }
                    _ => None,
                }
            };
            let Some((version, stamp, place)) = received.or_else(placement_or_push) else {
                continue;
            };
            let record = records.entry(key.clone()).or_insert_with(|| Applying {
                version: version.clone(),
                stamp: stamp.clone(),
                states: Vec::new(),
                place,
            });
            if place && !record.place {
                record.version = version.clone();
                record.stamp = stamp.clone();
                record.place = true;
            }
            record.states.push((before.0.clone(), before.1));
            if key == &keys.owner {
                record.states.push((after.0.clone(), after.1));
            } else {
                record.states.push((before.0.clone(), None));
            }
        }
    }
    (records.into_iter().collect(), linked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::{LocalEntry, LocalView};
    use crate::model::{DeviceId, IdentOf, Stamp, Version};
    use std::collections::BTreeMap;

    fn device() -> DeviceId {
        DeviceId::parse("abcdefgh").expect("a device")
    }

    fn record(states: Vec<(String, Option<B3>)>, place: bool) -> Applying {
        Applying {
            version: Version::new("9".to_owned()),
            stamp: Stamp {
                counter: 9,
                device: device(),
            },
            states,
            place,
        }
    }

    fn view(files: Vec<(&str, Option<B3>)>) -> LocalView {
        LocalView {
            files: files
                .into_iter()
                .map(|(path, blake3)| {
                    (
                        path.to_owned(),
                        LocalEntry {
                            size: 3,
                            blake3,
                            ident: IdentOf::Out,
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

    fn cleared(record: &Applying, local: &LocalView) -> bool {
        placement_cleared_by_writer(record, None, local, &BTreeMap::new(), &BTreeMap::new())
    }

    #[test]
    fn the_last_state_of_a_received_version_adopts() {
        let hash = B3::of(b"new");
        let seen = record(
            vec![
                ("a.md".to_owned(), Some(B3::of(b"old"))),
                ("b.md".to_owned(), Some(hash)),
            ],
            false,
        );
        let local = view(vec![("b.md", Some(hash))]);
        assert_eq!(settle(&seen, &local, false), Settled::Adopt);
    }

    #[test]
    fn another_recorded_state_counts_as_same() {
        let old = B3::of(b"old");
        let seen = record(
            vec![
                ("a.md".to_owned(), Some(old)),
                ("b.md".to_owned(), Some(B3::of(b"new"))),
            ],
            false,
        );
        let local = view(vec![("a.md", Some(old))]);
        assert_eq!(settle(&seen, &local, false), Settled::Same);
    }

    #[test]
    fn a_writer_change_matches_none() {
        let seen = record(vec![("a.md".to_owned(), Some(B3::of(b"old")))], false);
        let local = view(vec![("a.md", Some(B3::of(b"writer")))]);
        assert_eq!(settle(&seen, &local, false), Settled::Writer);
        let local = view(vec![("a.md", None)]);
        assert_eq!(settle(&seen, &local, false), Settled::Writer);
    }

    #[test]
    fn l44_absence_settles_a_state_only_on_a_complete_scan() {
        let seen = record(
            vec![
                ("a.md".to_owned(), Some(B3::of(b"old"))),
                ("a.md".to_owned(), None),
            ],
            false,
        );
        let mut local = view(vec![]);
        assert_eq!(settle(&seen, &local, false), Settled::Adopt);
        local.complete = false;
        assert_eq!(settle(&seen, &local, false), Settled::Writer);
        let local = LocalView {
            complete: false,
            ..view(vec![("a.md", Some(B3::of(b"old")))])
        };
        assert_eq!(settle(&seen, &local, false), Settled::Same);
    }

    #[test]
    fn a_placement_never_adopts_its_last_state() {
        let hash = B3::of(b"placed");
        let seen = record(vec![("b.md".to_owned(), Some(hash))], true);
        let local = view(vec![("b.md", Some(hash))]);
        assert_eq!(settle(&seen, &local, false), Settled::Same);
        let moved = view(vec![("elsewhere.md", Some(hash))]);
        assert!(cleared(&seen, &moved));
        let unreadable = view(vec![("b.md", None)]);
        assert!(!cleared(&seen, &unreadable));
    }

    #[test]
    fn l32_placement_settling_and_clearing_use_the_same_rename_states() {
        let hash = B3::of(b"placed");
        let replacement = B3::of(b"replacement");
        let seen = record(
            vec![
                ("folder/a.md".to_owned(), Some(hash)),
                ("folder/b.md".to_owned(), Some(hash)),
                ("folder/a.md".to_owned(), None),
                ("folder/a.md".to_owned(), Some(replacement)),
            ],
            true,
        );
        let mut local = view(vec![("folder/a.md", Some(replacement))]);
        assert_eq!(settle(&seen, &local, false), Settled::Writer);
        assert!(cleared(&seen, &local));

        local = view(vec![
            ("folder/a.md", Some(replacement)),
            ("FOLDER/b.md", Some(hash)),
        ]);
        local.case_insensitive = true;
        assert_eq!(settle(&seen, &local, true), Settled::Same);
        assert!(!cleared(&seen, &local));
    }

    #[test]
    fn l33_an_incomplete_scan_cannot_clear_a_placement() {
        let hash = B3::of(b"placed");
        let seen = record(
            vec![
                ("a.md".to_owned(), Some(hash)),
                ("b.md".to_owned(), Some(hash)),
            ],
            true,
        );
        let mut local = view(vec![]);
        local.complete = false;
        assert!(!cleared(&seen, &local));
        local.complete = true;
        assert!(cleared(&seen, &local));
    }

    fn key() -> Key {
        Key::parse("f/ct7ytug6xfyg4s72xms5cqcv2u").expect("a key")
    }

    fn state_with(record_version: &str, entry_version: Option<&str>, place: bool) -> SyncState {
        use crate::state::{Base, Entry};
        let mut state = SyncState {
            device: device(),
            lamport: 0,
            lease: 64,
            entries: BTreeMap::new(),
            pending: BTreeMap::new(),
            applying: BTreeMap::new(),
            strays: BTreeMap::new(),
            cursor: None,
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
            parked: BTreeMap::new(),
        };
        let counter = |version: &str| version.parse::<u64>().expect("a numbered version");
        let mut seen = record(vec![], place);
        seen.version = Version::new(record_version.to_owned());
        seen.stamp.counter = counter(record_version);
        state.applying.insert(key(), seen);
        if let Some(version) = entry_version {
            state.entries.insert(
                key(),
                Entry {
                    path: "a.md".to_owned(),
                    version: Version::new(version.to_owned()),
                    stamp: Stamp {
                        counter: counter(version),
                        device: device(),
                    },
                    base: Base::Live {
                        blake3: B3::of(b"a"),
                        size: 1,
                    },
                    ident: None,
                    sealed_size: None,
                },
            );
        }
        state
    }

    #[test]
    fn a_record_the_entry_left_behind_is_obsolete() {
        let state = state_with("4", Some("6"), false);
        assert_eq!(obsolete(&state, &BTreeSet::new(), false), vec![key()]);
    }

    #[test]
    fn a_record_ahead_of_its_entry_is_not_obsolete() {
        let state = state_with("5", Some("4"), false);
        assert!(obsolete(&state, &BTreeSet::new(), false).is_empty());
    }

    #[test]
    fn a_current_record_is_not_obsolete() {
        let state = state_with("4", Some("4"), false);
        assert!(obsolete(&state, &BTreeSet::new(), false).is_empty());
    }

    #[test]
    fn a_fresh_batch_keeps_its_record() {
        let state = state_with("4", Some("6"), false);
        assert!(obsolete(&state, &BTreeSet::from([key()]), false).is_empty());
    }

    #[test]
    fn a_record_with_no_entry_is_not_obsolete() {
        let state = state_with("4", None, false);
        assert!(obsolete(&state, &BTreeSet::new(), false).is_empty());
    }

    #[test]
    fn a_newer_entry_without_a_confirmed_placement_keeps_the_record() {
        let state = state_with("4", Some("6"), true);
        assert!(obsolete(&state, &BTreeSet::new(), false).is_empty());
    }

    #[test]
    fn l32_only_the_confirmed_rename_destination_retires_the_placement() {
        let mut state = state_with("4", Some("6"), true);
        let hash = B3::of(b"a");
        let seen = state.applying.get_mut(&key()).unwrap();
        seen.states = vec![
            ("a.md".to_owned(), Some(hash)),
            ("b.md".to_owned(), Some(hash)),
            ("c.md".to_owned(), None),
            ("c.md".to_owned(), Some(hash)),
        ];
        assert!(obsolete(&state, &BTreeSet::new(), false).is_empty());
        state.entries.get_mut(&key()).unwrap().path = "c.md".to_owned();
        assert!(obsolete(&state, &BTreeSet::new(), false).is_empty());
        state.entries.get_mut(&key()).unwrap().path = "b.md".to_owned();
        assert_eq!(obsolete(&state, &BTreeSet::new(), false), vec![key()]);
        assert!(obsolete(&state, &BTreeSet::from([key()]), false).is_empty());

        state.entries.get_mut(&key()).unwrap().version = Version::new("4".to_owned());
        assert!(obsolete(&state, &BTreeSet::new(), false).is_empty());
    }

    #[test]
    fn l33_a_confirmed_placement_retires_across_case_insensitive_directory_spellings() {
        let mut state = state_with("4", Some("6"), true);
        let hash = B3::of(b"a");
        state.applying.get_mut(&key()).unwrap().states = vec![
            ("folder/a.md".to_owned(), Some(hash)),
            ("folder/b.md".to_owned(), Some(hash)),
        ];
        state.entries.get_mut(&key()).unwrap().path = "FOLDER/b.md".to_owned();
        assert!(obsolete(&state, &BTreeSet::new(), false).is_empty());
        assert_eq!(obsolete(&state, &BTreeSet::new(), true), vec![key()]);
    }
}
