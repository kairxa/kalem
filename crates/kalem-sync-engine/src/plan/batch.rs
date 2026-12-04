use std::collections::{BTreeMap, BTreeSet};

use crate::crypto::unicode::fold_path;
use crate::local::{ApplyOp, Expect, LocalView, TombProof};
use crate::model::{B3, Ident, Key};
use crate::paths::{free_name, parent_dir};
use crate::remote::Body;
use crate::state::SyncState;

#[must_use]
pub fn is_stash_path(path: &str) -> bool {
    path.starts_with(".kalem/kept/stash/")
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Unstash {
    pub key: Key,
    pub from: String,
    pub to: String,
    pub expect: B3,
}

#[must_use]
pub fn plan_unstash(
    local: &LocalView,
    state: &SyncState,
    remote_paths: &BTreeMap<Key, String>,
    taken: &BTreeSet<String>,
) -> (Vec<Unstash>, Vec<Key>) {
    let mut out: Vec<Unstash> = Vec::new();
    let mut kept: Vec<Key> = Vec::new();
    let mut taken = taken.clone();
    let mut keys: Vec<Key> = local.stashes.keys().cloned().collect();
    keys.sort();
    for key in keys {
        let expect = local.stashes[&key];
        let from = format!(".kalem/kept/stash/{}", key.id());
        let wanted = state
            .entries
            .get(&key)
            .map(|entry| entry.path.clone())
            .or_else(|| remote_paths.get(&key).cloned());
        match wanted {
            Some(path) => {
                let to = if taken.contains(&fold_path(&path)) {
                    free_name(&path, &taken)
                } else {
                    path
                };
                taken.insert(fold_path(&to));
                out.push(Unstash {
                    key,
                    from,
                    to,
                    expect,
                });
            }
            None => kept.push(key),
        }
    }
    (out, kept)
}

#[allow(clippy::type_complexity)]
#[must_use]
pub fn order_renames(
    renames: &[(String, String, B3)],
    stash_for: &BTreeMap<String, Key>,
    blocked: &BTreeSet<String>,
) -> (Vec<(String, String, B3)>, Option<(String, String)>) {
    let tagged: Vec<_> = renames
        .iter()
        .cloned()
        .map(|(from, to, expect)| ((), from, to, expect))
        .collect();
    let (ordered, stash) = order_tagged_renames(&tagged, stash_for, blocked, |_| {});
    (
        ordered
            .into_iter()
            .map(|((), from, to, expect)| (from, to, expect))
            .collect(),
        stash,
    )
}

#[allow(clippy::type_complexity)]
pub(super) fn order_tagged_renames<T: Clone>(
    renames: &[(T, String, String, B3)],
    stash_for: &BTreeMap<String, Key>,
    blocked: &BTreeSet<String>,
    clear_displaced: fn(&mut T),
) -> (Vec<(T, String, String, B3)>, Option<(String, String)>) {
    if renames.is_empty() {
        return (Vec::new(), None);
    }
    let mut by_from: BTreeMap<String, (T, String, B3)> = BTreeMap::new();
    for (keys, from, to, expect) in renames {
        by_from.insert(from.clone(), (keys.clone(), to.clone(), *expect));
    }
    let mut remaining = by_from;
    let mut ordered: Vec<(T, String, String, B3)> = Vec::new();
    loop {
        let mut progress = false;
        let mut cands: Vec<String> = remaining.keys().cloned().collect();
        cands.sort();
        for from in cands {
            let (keys, to, expect) = remaining[&from].clone();
            let blocked = remaining
                .keys()
                .any(|other| other != &from && fold_path(other) == fold_path(&to));
            if !blocked {
                ordered.push((keys, from.clone(), to, expect));
                remaining.remove(&from);
                progress = true;
            }
        }
        if remaining.is_empty() {
            return (ordered, None);
        }
        if !progress {
            break;
        }
    }
    let mut cands: Vec<String> = remaining.keys().cloned().collect();
    cands.sort();
    let victim = cands
        .iter()
        .find(|cand| blocked.contains(*cand))
        .cloned()
        .unwrap_or_else(|| cands[0].clone());
    let (victim_keys, victim_to, victim_expect) =
        remaining.remove(&victim).expect("a cycle member");
    let stash = stash_for.get(&victim).map_or_else(
        || format!(".kalem/kept/stash/{}", fold_path(&victim).len()),
        |key| format!(".kalem/kept/stash/{}", key.id()),
    );
    let rest: Vec<(T, String, String, B3)> = remaining
        .into_iter()
        .map(|(from, (keys, to, expect))| (keys, from, to, expect))
        .collect();
    let (mut tail, _) = order_tagged_renames(&rest, stash_for, blocked, clear_displaced);
    let mut ordered_all = vec![(
        victim_keys.clone(),
        victim.clone(),
        stash.clone(),
        victim_expect,
    )];
    ordered_all.append(&mut tail);
    let mut unstash_keys = victim_keys;
    clear_displaced(&mut unstash_keys);
    ordered_all.push((unstash_keys, stash.clone(), victim_to, victim_expect));
    let mut full = ordered;
    full.extend(ordered_all);
    (full, Some((victim, stash)))
}

#[must_use]
pub fn occupied(
    target: &str,
    local: &LocalView,
    vacated: &BTreeSet<String>,
    planned: &BTreeMap<String, Key>,
    key: &Key,
    except: Option<&str>,
) -> bool {
    let fold = fold_path(target);
    let overwrite_beside_twin = except.is_some() && !local.case_insensitive;
    if !overwrite_beside_twin {
        for path in local.files.keys() {
            if Some(path.as_str()) == except {
                continue;
            }
            if fold_path(path) == fold && !vacated.contains(path) {
                return true;
            }
        }
    }
    planned
        .get(&fold)
        .is_some_and(|planned_by| planned_by != key)
}

#[allow(clippy::type_complexity)]
#[must_use]
pub fn reuse<T: Clone>(
    writes: &[(T, String, Body, Expect)],
    removes: &[(String, B3)],
) -> (Vec<(T, String, String, B3)>, Vec<(T, String, Body, Expect)>) {
    let mut reused: Vec<(T, String, String, B3)> = Vec::new();
    let mut kept_writes: Vec<(T, String, Body, Expect)> = Vec::new();
    let mut used: BTreeSet<String> = BTreeSet::new();
    for (key, path, bytes, expect) in writes {
        let hash = B3::of(bytes.bytes());
        let donor = removes
            .iter()
            .find(|(from, want)| *want == hash && !used.contains(from) && from != path);
        match donor {
            Some((from, _)) => {
                if fold_path(from) == fold_path(path) {
                    kept_writes.push((
                        key.clone(),
                        path.clone(),
                        Body::inline(bytes.bytes().to_vec()),
                        *expect,
                    ));
                } else {
                    used.insert(from.clone());
                    reused.push((key.clone(), from.clone(), path.clone(), hash));
                }
            }
            None => kept_writes.push((
                key.clone(),
                path.clone(),
                Body::inline(bytes.bytes().to_vec()),
                *expect,
            )),
        }
    }
    (reused, kept_writes)
}

#[must_use]
pub fn blockers(
    target: &str,
    local: &LocalView,
    vacated: &BTreeSet<String>,
    except: Option<&str>,
) -> Vec<String> {
    let fold = fold_path(target);
    let overwrite_beside_twin = except.is_some() && !local.case_insensitive;
    if overwrite_beside_twin {
        return Vec::new();
    }
    local
        .files
        .keys()
        .filter(|path| {
            Some(path.as_str()) != except && fold_path(path) == fold && !vacated.contains(*path)
        })
        .cloned()
        .collect()
}

#[must_use]
pub fn one_op_per_source(ops: &[ApplyOp]) -> bool {
    let mut sources: BTreeSet<&str> = BTreeSet::new();
    ops.iter().all(|op| match op {
        ApplyOp::Rename { from, .. } => sources.insert(from.as_str()),
        ApplyOp::Remove { path, .. } => sources.insert(path.as_str()),
        ApplyOp::Copy { .. } | ApplyOp::Write { .. } => true,
    })
}

#[must_use]
pub fn order_ops(
    copies: Vec<ApplyOp>,
    renames: Vec<ApplyOp>,
    removes: Vec<ApplyOp>,
    writes: Vec<ApplyOp>,
) -> Vec<ApplyOp> {
    let mut out = Vec::with_capacity(copies.len() + renames.len() + removes.len() + writes.len());
    out.extend(copies);
    out.extend(renames);
    out.extend(removes);
    out.extend(writes);
    debug_assert!(
        one_op_per_source(&out),
        "a batch holds one op per source path (DQ-A35)"
    );
    out
}

pub(super) fn order_owned_ops(
    copies: Vec<(ApplyOp, super::OpOwners)>,
    renames: Vec<(ApplyOp, super::OpOwners)>,
    removes: Vec<(ApplyOp, super::OpOwners)>,
    writes: Vec<(ApplyOp, super::OpOwners)>,
) -> (Vec<ApplyOp>, Vec<super::OpOwners>) {
    let (ops, owners): (Vec<_>, Vec<_>) = copies
        .into_iter()
        .chain(renames)
        .chain(removes)
        .chain(writes)
        .unzip();
    debug_assert!(
        one_op_per_source(&ops),
        "a batch holds one op per source path (DQ-A35)"
    );
    (ops, owners)
}

#[must_use]
pub fn prefixes_hold_one_ident(
    ops: &[ApplyOp],
    start: &BTreeMap<String, Option<Ident>>,
    ident_of_write: &BTreeMap<String, Option<Ident>>,
) -> bool {
    let mut live = start.clone();
    for op in ops {
        match op {
            ApplyOp::Copy { .. } => {}
            ApplyOp::Rename { from, to, .. } => {
                if let Some(held) = live.remove(from) {
                    live.insert(to.clone(), held);
                }
            }
            ApplyOp::Remove { path, .. } => {
                live.remove(path);
            }
            ApplyOp::Write { path, .. } => {
                live.insert(
                    path.clone(),
                    ident_of_write.get(path).and_then(|i| i.clone()),
                );
            }
        }
        let mut seen: BTreeSet<Ident> = BTreeSet::new();
        for held in live.values().flatten() {
            if !seen.insert(held.clone()) {
                return false;
            }
        }
    }
    true
}

#[must_use]
pub fn proof(key: &Key) -> TombProof {
    TombProof::new(key)
}

#[must_use]
pub fn emptied_dirs(paths: &[String]) -> Vec<String> {
    let mut dirs: BTreeSet<String> = BTreeSet::new();
    for path in paths {
        let mut dir = parent_dir(path).to_owned();
        while !dir.is_empty() {
            dirs.insert(dir.clone());
            dir = parent_dir(&dir).to_owned();
        }
    }
    let mut out: Vec<String> = dirs.into_iter().collect();
    out.sort_by_key(|d| std::cmp::Reverse(d.len()));
    out.into_iter()
        .filter(|d| d != "trash" && d != "manuscript" && !d.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::{LocalEntry, LocalView};
    use crate::model::{DeviceId, IdentOf, Stamp, Version};
    use crate::state::{Base, Entry};
    use std::collections::{BTreeMap, BTreeSet};

    fn device() -> DeviceId {
        DeviceId::parse("abcdefgh").expect("a device")
    }

    fn view(files: Vec<&str>, stashes: Vec<(&str, B3)>) -> LocalView {
        LocalView {
            files: files
                .into_iter()
                .map(|path| {
                    (
                        path.to_owned(),
                        LocalEntry {
                            size: 3,
                            blake3: Some(B3::of(b"x")),
                            ident: IdentOf::Out,
                        },
                    )
                })
                .collect(),
            stashes: stashes
                .into_iter()
                .map(|(id, hash)| (Key::parse(&format!("f/{id}")).expect("a key"), hash))
                .collect(),
            project_id: None,
            complete: true,
            case_insensitive: false,
            adopted: Vec::new(),
        }
    }

    fn state_with(entries: Vec<(&str, &str)>) -> SyncState {
        SyncState {
            device: device(),
            lamport: 0,
            lease: 64,
            cursor: None,
            entries: entries
                .into_iter()
                .map(|(id, path)| {
                    (
                        Key::parse(&format!("f/{id}")).expect("a key"),
                        Entry {
                            path: path.to_owned(),
                            version: Version::new("1".to_owned()),
                            stamp: Stamp {
                                counter: 1,
                                device: device(),
                            },
                            base: Base::Live {
                                blake3: B3::of(b"x"),
                                size: 1,
                            },
                            ident: None,
                            sealed_size: None,
                        },
                    )
                })
                .collect(),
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
    fn unstashing_prefers_the_entry_then_the_remote_then_a_free_name() {
        let id = "a".repeat(26);
        let local = view(
            vec!["manuscript/taken.md"],
            vec![(id.as_str(), B3::of(b"s"))],
        );
        let state = state_with(vec![(id.as_str(), "manuscript/taken.md")]);
        let (unstashed, kept) = plan_unstash(
            &local,
            &state,
            &BTreeMap::new(),
            &BTreeSet::from([fold_path("manuscript/taken.md")]),
        );
        assert!(kept.is_empty());
        assert_eq!(unstashed.len(), 1);
        assert_ne!(unstashed[0].to, "manuscript/taken.md");
        let (unstashed, kept) = plan_unstash(
            &local,
            &state_with(vec![]),
            &BTreeMap::new(),
            &BTreeSet::new(),
        );
        assert!(unstashed.is_empty());
        assert_eq!(kept.len(), 1);
        let demo = Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key");
        let _ = proof(&demo);
    }

    #[test]
    fn renames_order_topologically_and_cycles_stash() {
        let a = B3::of(b"a");
        let b = B3::of(b"b");
        let (ordered, stash) = order_renames(
            &[
                ("a.md".to_owned(), "b.md".to_owned(), a),
                ("b.md".to_owned(), "c.md".to_owned(), b),
            ],
            &BTreeMap::new(),
            &BTreeSet::new(),
        );
        assert!(stash.is_none());
        assert_eq!(ordered[0].0, "b.md");
        let (ordered, stash) = order_renames(
            &[
                ("a.md".to_owned(), "b.md".to_owned(), a),
                ("b.md".to_owned(), "a.md".to_owned(), b),
            ],
            &BTreeMap::new(),
            &BTreeSet::new(),
        );
        assert!(stash.is_some());
        assert_eq!(ordered.len(), 3);
        assert!(ordered[0].1.starts_with(".kalem/kept/stash/"));
        assert_eq!(ordered[2].1, "b.md");
    }

    #[test]
    fn an_occupied_target_waits() {
        let local = view(vec!["manuscript/Taken.md"], vec![]);
        let key = Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key");
        let other = Key::parse(&format!("f/{}e", "a".repeat(25))).expect("a key");
        assert!(occupied(
            "manuscript/taken.md",
            &local,
            &BTreeSet::new(),
            &BTreeMap::new(),
            &key,
            None
        ));
        assert!(!occupied(
            "manuscript/taken.md",
            &local,
            &BTreeSet::from(["manuscript/Taken.md".to_owned()]),
            &BTreeMap::new(),
            &key,
            None
        ));
        assert!(occupied(
            "manuscript/taken.md",
            &local,
            &BTreeSet::from(["manuscript/TAKEN.md".to_owned()]),
            &BTreeMap::new(),
            &key,
            None
        ));
        assert!(!occupied(
            "manuscript/Taken.md",
            &local,
            &BTreeSet::new(),
            &BTreeMap::new(),
            &key,
            Some("manuscript/Taken.md")
        ));
        let planned = BTreeMap::from([(fold_path("manuscript/n.md"), other.clone())]);
        assert!(occupied(
            "manuscript/n.md",
            &local,
            &BTreeSet::new(),
            &planned,
            &key,
            None
        ));
        let planned = BTreeMap::from([(fold_path("manuscript/n.md"), key.clone())]);
        assert!(!occupied(
            "manuscript/n.md",
            &local,
            &BTreeSet::new(),
            &planned,
            &key,
            None
        ));
        let planned = BTreeMap::from([(fold_path("manuscript/Taken.md"), other)]);
        assert!(occupied(
            "manuscript/Taken.md",
            &local,
            &BTreeSet::new(),
            &planned,
            &key,
            Some("manuscript/Taken.md")
        ));
    }

    #[test]
    fn l35_a_reuse_cycle_displaces_the_donor_only_on_the_hop_into_the_stash() {
        let a = Key::parse(&format!("f/{}", "a".repeat(26))).unwrap();
        let b = Key::parse(&format!("f/{}e", "a".repeat(25))).unwrap();
        let keys = super::super::OpKeys {
            planner: a.clone(),
            owner: a.clone(),
            displaced: Some(b.clone()),
        };
        let other = super::super::OpKeys::single(&b);
        let hash = B3::of(b"file");
        let renames = [
            (keys, "a.md".to_owned(), "b.md".to_owned(), hash),
            (other, "b.md".to_owned(), "a.md".to_owned(), hash),
        ];
        let (ordered, stash) = order_tagged_renames(
            &renames,
            &BTreeMap::from([("a.md".to_owned(), a.clone())]),
            &BTreeSet::new(),
            |keys| keys.displaced = None,
        );
        let (_, stash) = stash.unwrap();
        assert_eq!(ordered[0].2, stash);
        assert_eq!(ordered[0].0.displaced.as_ref(), Some(&b));
        assert_eq!(ordered[2].1, stash);
        assert_eq!(ordered[2].0.owner, a);
        assert!(ordered[2].0.displaced.is_none());
    }

    #[test]
    fn reuse_turns_equal_bytes_into_a_rename() {
        let hash = B3::of(b"same");
        let key = Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key");
        let (reused, kept) = reuse(
            &[(
                key.clone(),
                "b.md".to_owned(),
                Body::inline(b"same".to_vec()),
                Expect::Absent,
            )],
            &[("a.md".to_owned(), hash)],
        );
        assert_eq!(reused.len(), 1);
        assert_eq!(reused[0].0, key, "a reuse keeps its write's key");
        assert!(kept.is_empty());
        let (reused, kept) = reuse(
            &[(
                key,
                "a.md".to_owned(),
                Body::inline(b"same".to_vec()),
                Expect::Absent,
            )],
            &[("a.md".to_owned(), hash)],
        );
        assert!(reused.is_empty());
        assert_eq!(kept.len(), 1);
    }

    #[test]
    fn every_batch_prefix_holds_one_file_per_ident() {
        let id = Ident::parse("x1").expect("an id");
        let start = BTreeMap::from([
            ("a.md".to_owned(), Some(id.clone())),
            ("b.md".to_owned(), None),
        ]);
        let ops = vec![ApplyOp::Rename {
            from: "a.md".to_owned(),
            to: "c.md".to_owned(),
            expect: B3::of(b"x"),
        }];
        assert!(prefixes_hold_one_ident(&ops, &start, &BTreeMap::new()));
        let ops = vec![ApplyOp::Write {
            path: "b.md".to_owned(),
            bytes: Body::inline(b"y".to_vec()),
            expect: Expect::Is(B3::of(b"x")),
        }];
        let writes = BTreeMap::from([("b.md".to_owned(), Some(id))]);
        assert!(!prefixes_hold_one_ident(&ops, &start, &writes));
        assert_eq!(order_ops(vec![], vec![], vec![], vec![]).len(), 0);
        assert!(
            emptied_dirs(&["manuscript/ch1/a.md".to_owned()])
                .contains(&"manuscript/ch1".to_owned())
        );
    }

    fn rename_and_remove(from: &str, path: &str) -> (ApplyOp, ApplyOp) {
        let key = Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key");
        (
            ApplyOp::Rename {
                from: from.to_owned(),
                to: "manuscript/ch1/b.md".to_owned(),
                expect: B3::of(b"x"),
            },
            ApplyOp::Remove {
                path: path.to_owned(),
                expect: B3::of(b"x"),
                proof: proof(&key),
            },
        )
    }

    #[test]
    fn a_batch_holds_one_op_per_source_path() {
        let (rename, remove) = rename_and_remove("manuscript/ch1/a.md", "manuscript/ch1/a.md");
        assert!(!one_op_per_source(&[rename.clone(), remove]));
        assert!(!one_op_per_source(&[rename.clone(), rename.clone()]));
        let (_, elsewhere) = rename_and_remove("manuscript/ch1/a.md", "manuscript/ch1/c.md");
        let copy = ApplyOp::Copy {
            original: "manuscript/ch1/a.md".to_owned(),
            bytes: Body::inline(b"x".to_vec()),
            secs: 1,
            origin: crate::local::CopyOrigin::LocalPreserved,
        };
        let claim = ApplyOp::Write {
            path: "manuscript/ch1/a.md".to_owned(),
            bytes: Body::inline(b"y".to_vec()),
            expect: Expect::Absent,
        };
        assert!(one_op_per_source(&[copy, rename, elsewhere, claim]));
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "one op per source path")]
    fn the_batch_order_asserts_one_op_per_source_path() {
        let (rename, remove) = rename_and_remove("manuscript/ch1/a.md", "manuscript/ch1/a.md");
        let _ = order_ops(vec![], vec![rename], vec![remove], vec![]);
    }
}
