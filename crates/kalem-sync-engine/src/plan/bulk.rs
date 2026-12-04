use std::collections::{BTreeMap, BTreeSet};

use crate::local::ApplyOp;
use crate::model::{B3, Key};
use crate::state::{Base, SyncState};

use super::types::{Ask, Push, PushReason, RemoteObject, RemoteView};

pub const BULK_MAX: u64 = 50;
pub const BULK_FRACTION: u64 = 5;
pub const BULK_FLOOR: u64 = 5;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Counted {
    pub key: Key,
    pub vanish: bool,
}

#[allow(clippy::too_many_arguments)]
#[must_use]
#[allow(
    clippy::cognitive_complexity,
    reason = "legibility ratchet: existing function with complexity 27"
)]
pub fn count(
    state: &SyncState,
    ops: &[ApplyOp],
    pushes: &[Push],
    local_hashes: &BTreeMap<String, Option<B3>>,
    entry_ident_at: &BTreeMap<String, Option<String>>,
    merge_tombs: &BTreeSet<Key>,
    key_change_old: &BTreeSet<Key>,
    opaque_gain_old: &BTreeSet<Key>,
    owners: &[super::OpOwners],
    remote: &RemoteView,
) -> Vec<Counted> {
    let mut out: Vec<Counted> = Vec::new();
    let mut landed: BTreeSet<B3> = BTreeSet::new();
    let mut landed_paths: BTreeSet<String> = BTreeSet::new();
    for op in ops {
        match op {
            ApplyOp::Write { path, bytes, .. } => {
                landed.insert(B3::of(bytes.bytes()));
                landed_paths.insert(path.clone());
            }
            ApplyOp::Rename {
                from: _,
                to,
                expect,
            } => {
                landed.insert(*expect);
                landed_paths.insert(to.clone());
            }
            ApplyOp::Copy { .. } | ApplyOp::Remove { .. } => {}
        }
    }
    for (op, ownership) in ops.iter().zip(owners) {
        let super::OpOwners::File(keys) = ownership else {
            continue;
        };
        match op {
            ApplyOp::Remove { path, expect, .. } => {
                if landed.contains(expect) {
                    continue;
                }
                let ident = state
                    .entries
                    .get(&keys.owner)
                    .and_then(|e| e.ident.as_ref().map(|i| i.as_str().to_owned()))
                    .or_else(|| entry_ident_at.get(path).and_then(|i| i.clone()));
                if let Some(ident) = ident {
                    let mut moved = false;
                    for landed_path in &landed_paths {
                        if landed_path != path
                            && entry_ident_at.get(landed_path).and_then(|i| i.as_ref())
                                == Some(&ident)
                        {
                            moved = true;
                            break;
                        }
                    }
                    if moved {
                        continue;
                    }
                }
                out.push(Counted {
                    key: keys.owner.clone(),
                    vanish: false,
                });
                let _ = local_hashes;
            }
            ApplyOp::Write {
                path,
                bytes,
                expect,
            } => {
                let overwrites = match expect {
                    crate::local::Expect::Absent => None,
                    crate::local::Expect::Is(found) => Some(*found),
                };
                if let Some(old) = overwrites
                    && B3::of(bytes.bytes()) != old
                    && !landed.contains(&old)
                {
                    {
                        let key = keys.displaced.as_ref().unwrap_or(&keys.owner).clone();
                        let iid = state
                            .entries
                            .get(&key)
                            .is_some_and(|entry| entry.ident.is_some())
                            || matches!(
                                remote.objects.get(&key),
                                Some(RemoteObject::File { meta, .. }) if meta.ident.is_some()
                            );
                        if iid {
                            continue;
                        }
                        let null_base = matches!(
                            remote.objects.get(&key),
                            Some(RemoteObject::File { meta, .. }) if meta.base.is_none()
                        );
                        if !null_base {
                            continue;
                        }
                        let elsewhere = local_hashes
                            .iter()
                            .any(|(p, h)| p != path && *h == Some(old));
                        if !elsewhere {
                            out.push(Counted { key, vanish: false });
                        }
                    }
                }
            }
            ApplyOp::Copy { .. } | ApplyOp::Rename { .. } => {}
        }
    }
    for push in pushes {
        if push.blake3.is_some() {
            continue;
        }
        if push.reason == PushReason::Merge || merge_tombs.contains(&push.key) {
            continue;
        }
        if opaque_gain_old.contains(&push.key) {
            continue;
        }
        if key_change_old.contains(&push.key)
            && let Some(entry) = state.entries.get(&push.key)
            && let Base::Live { blake3, .. } = entry.base
            && local_hashes.values().any(|h| *h == Some(blake3))
        {
            continue;
        }
        if matches!(
            push.reason,
            PushReason::Delete | PushReason::KeepThem | PushReason::Repair
        ) {
            out.push(Counted {
                key: push.key.clone(),
                vanish: true,
            });
        }
    }
    out
}

#[must_use]
pub fn trips(counted: usize, live_entries: usize) -> bool {
    let n = counted as u64;
    if n > BULK_MAX {
        return true;
    }
    if n >= BULK_FLOOR && live_entries > 0 {
        return n.saturating_mul(BULK_FRACTION) > live_entries as u64;
    }
    false
}

#[must_use]
pub fn ask(counted: &[Counted]) -> (Ask, crate::state::Pause) {
    let keys: Vec<Key> = counted.iter().map(|c| c.key.clone()).collect();
    (
        Ask::BulkDelete {
            n: counted.len() as u64,
        },
        crate::state::Pause::BulkDelete { keys },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::{ApplyOp, Expect, TombProof};
    use crate::model::{B3, DeviceId, Stamp, Version};
    use crate::remote::{Body, Cond};
    use crate::state::{Base, Entry};
    use std::collections::{BTreeMap, BTreeSet};

    fn device() -> DeviceId {
        DeviceId::parse("abcdefgh").expect("a device")
    }

    fn key(n: u8) -> Key {
        let mut id = "a".repeat(25);
        id.push(char::from(b'a' + (n % 26)));
        let id = format!(
            "{}{}",
            "a".repeat(25),
            if n.is_multiple_of(2) { "a" } else { "e" }
        );
        Key::parse(&format!("f/{id}")).expect("a key")
    }

    fn state_with(live: usize) -> SyncState {
        let mut entries = BTreeMap::new();
        if live > 0 {
            let id = format!("{}{}", "c".repeat(25), "a");
            entries.insert(
                Key::parse(&format!("f/{id}")).expect("a key"),
                Entry {
                    path: "manuscript/0.md".to_owned(),
                    version: Version::new("1".to_owned()),
                    stamp: Stamp {
                        counter: 1,
                        device: device(),
                    },
                    base: Base::Live {
                        blake3: B3::of(b"body 0"),
                        size: 6,
                    },
                    ident: None,
                    sealed_size: None,
                },
            );
        }
        SyncState {
            device: device(),
            lamport: 0,
            lease: 64,
            cursor: None,
            entries,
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
    fn edges_fifty_fifty_one_percent_and_floor() {
        assert!(!trips(50, 1000));
        assert!(trips(51, 1000));
        assert!(trips(6, 25));
        assert!(!trips(5, 25));
        assert!(trips(5, 20));
        assert!(!trips(4, 10));
        assert!(!trips(0, 0));
    }

    #[test]
    fn trash_then_empty_counts_and_a_double_rename_does_not() {
        let _ = key(0);
        let old = B3::of(b"old");
        let ops = vec![ApplyOp::Remove {
            path: "manuscript/a.md".to_owned(),
            expect: old,
            proof: TombProof::new(&key(0)),
        }];
        let mut state = state_with(1);
        state.entries.clear();
        let k = Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key");
        state.entries.insert(
            k.clone(),
            Entry {
                path: "manuscript/a.md".to_owned(),
                version: Version::new("1".to_owned()),
                stamp: Stamp {
                    counter: 1,
                    device: device(),
                },
                base: Base::Live {
                    blake3: old,
                    size: 3,
                },
                ident: None,
                sealed_size: None,
            },
        );
        let counted = count(
            &state,
            &ops,
            &[],
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeSet::new(),
            &BTreeSet::new(),
            &BTreeSet::new(),
            &[super::super::OpOwners::File(super::super::OpKeys::single(
                &k,
            ))],
            &RemoteView::empty(),
        );
        assert_eq!(counted.len(), 1);
        let ops = vec![
            ApplyOp::Remove {
                path: "manuscript/a.md".to_owned(),
                expect: old,
                proof: TombProof::new(&key(0)),
            },
            ApplyOp::Write {
                path: "manuscript/b.md".to_owned(),
                bytes: Body::inline(b"old".to_vec()),
                expect: Expect::Absent,
            },
        ];
        let counted = count(
            &state,
            &ops,
            &[],
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeSet::new(),
            &BTreeSet::new(),
            &BTreeSet::new(),
            &vec![super::super::OpOwners::File(super::super::OpKeys::single(&k)); 2],
            &RemoteView::empty(),
        );
        assert!(counted.is_empty(), "a move is never counted");
    }

    #[test]
    fn an_ident_less_rename_and_a_merge_tomb_are_not_counted() {
        let old = B3::of(b"bytes");
        let k = Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key");
        let mut state = state_with(0);
        state.entries.insert(
            k.clone(),
            Entry {
                path: "research/a.bin".to_owned(),
                version: Version::new("1".to_owned()),
                stamp: Stamp {
                    counter: 1,
                    device: device(),
                },
                base: Base::Live {
                    blake3: old,
                    size: 5,
                },
                ident: None,
                sealed_size: None,
            },
        );
        let push = Push {
            key: k.clone(),
            reason: PushReason::Delete,
            cond: Cond::IfMatch(Version::new("1".to_owned())),
            path: "research/a.bin".to_owned(),
            blake3: None,
            size: None,
            ident: None,
            base: None,
        };
        let local = BTreeMap::from([("research/b.bin".to_owned(), Some(old))]);
        let counted = count(
            &state,
            &[],
            std::slice::from_ref(&push),
            &local,
            &BTreeMap::new(),
            &BTreeSet::new(),
            &BTreeSet::from([k.clone()]),
            &BTreeSet::new(),
            &[],
            &RemoteView::empty(),
        );
        assert!(counted.is_empty());
        let merge = Push {
            reason: PushReason::Merge,
            ..push
        };
        let counted = count(
            &state,
            &[],
            &[merge],
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeSet::from([k]),
            &BTreeSet::new(),
            &BTreeSet::new(),
            &[],
            &RemoteView::empty(),
        );
        assert!(counted.is_empty());
    }
}
