use super::*;

fn twin_formed(summary: &Summary, dev: usize, paths: &[&str]) -> usize {
    let id = |snap: &Vec<BTreeMap<String, String>>, path: &str| {
        snap.get(dev).and_then(|ids| ids.get(path)).cloned()
    };
    let mut formed = 0;
    for (index, snap) in summary.ident_snaps.iter().enumerate() {
        let first = id(snap, paths[0]);
        let twins = first.is_some() && paths.iter().all(|path| id(snap, path) == first);
        if !twins {
            formed = index;
        }
    }
    formed
}

fn write_landed(summary: &Summary, dev: usize, op: usize, path: &str, hash: &B3) -> bool {
    match summary
        .hash_snaps
        .get(op + 1)
        .and_then(|snap| snap.get(dev))
    {
        Some(files) => files.get(path) == Some(hash),
        None => summary
            .live
            .get(dev)
            .and_then(|files| files.get(path))
            .is_some_and(|bytes| B3::of(bytes) == *hash),
    }
}

pub(super) fn check_twins(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    for dev in 0..summary.live.len() {
        if !summary.joined.get(dev).copied().unwrap_or(true) {
            continue;
        }
        let files = summary.live.get(dev).cloned().unwrap_or_default();
        let mut groups: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for (path, bytes) in &files {
            if !sim_scope(path) {
                continue;
            }
            if let Some(id) = sim_id_line(path, bytes) {
                groups
                    .entry(id.as_str().to_owned())
                    .or_default()
                    .push(path.as_str());
            }
        }
        let mut bad = 0;
        for (ident, paths) in &groups {
            if paths.len() < 2 {
                continue;
            }
            let broken = paths
                .iter()
                .filter(|path| looks_broken(path, files.get(**path).expect("a file")));
            if broken.count() + 1 < paths.len() {
                let formed = twin_formed(summary, dev, paths);
                let locked_held = paths.iter().any(|path| {
                    summary
                        .locked
                        .get(dev)
                        .is_some_and(|locked| locked.contains(*path))
                }) && !summary.batches.iter().any(|batch| {
                    batch.dev == dev
                        && batch.op >= formed
                        && batch.writes.iter().any(|(written, hash, _)| {
                            paths.contains(&written.as_str())
                                && write_landed(summary, dev, batch.op, written, hash)
                                && !batch.dropped.iter().any(|(path, _, _, replaced)| {
                                    path == written && replaced.as_deref() == Some(ident.as_str())
                                })
                        })
                });
                if locked_held {
                    continue;
                }
                bad += 1;
            }
        }
        if bad > 0 {
            findings.push(Finding {
                check: "I4",
                detail: format!("d{dev} holds {bad} ident twins"),
            });
        }
    }
    findings
}

fn adopted_own_write_moved(
    summary: &Summary,
    dev: usize,
    batch_op: usize,
    flip_op: usize,
    path: &str,
    old_key: &str,
) -> bool {
    summary.puts.iter().any(|put| {
        put.dev == dev
            && put.stored
            && !put.tomb
            && put.key == old_key
            && put.path != path
            && batch_op <= put.op
            && put.op <= flip_op
    })
}

fn arrived_after_left(
    summary: &Summary,
    dev: usize,
    flip_op: usize,
    path: &str,
    was: &str,
) -> bool {
    summary.acts.iter().any(|left| {
        if left.dev != dev || !left.renamed || left.op > flip_op {
            return false;
        }
        let Some(from) = left.from.as_deref() else {
            return false;
        };
        let moved_to = if from == path {
            left.path.clone()
        } else if is_ancestor_dir(from, path) {
            format!("{}{}", left.path, &path[from.len()..])
        } else {
            return false;
        };
        let carried = left.ident.as_deref() == Some(was)
            || summary
                .ident_snaps
                .get(left.op + 1)
                .and_then(|snap| snap.get(dev))
                .is_some_and(|ids| ids.get(&moved_to).map(String::as_str) == Some(was));
        let vacated = (left.op + 1..=flip_op).any(|k| {
            summary
                .hash_snaps
                .get(k)
                .and_then(|snap| snap.get(dev))
                .is_some_and(|hashes| !hashes.contains_key(path))
        });
        carried && vacated
    })
}

pub(super) fn check_reids(summary: &Summary, keys: &crate::vault::VaultKeys) -> Vec<Finding> {
    let mut findings = Vec::new();
    for dev in 0..summary.live.len() {
        if !summary.joined.get(dev).copied().unwrap_or(true) {
            continue;
        }
        let mut bad = 0;
        for op in 0..summary.ident_snaps.len().saturating_sub(1) {
            let before = summary.ident_snaps[op]
                .get(dev)
                .cloned()
                .unwrap_or_default();
            let after = summary.ident_snaps[op + 1]
                .get(dev)
                .cloned()
                .unwrap_or_default();
            for (path, id) in &after {
                let Some(was) = before.get(path) else {
                    continue;
                };
                if was == id {
                    continue;
                }
                if summary.acts.iter().any(|act| {
                    act.dev == dev
                        && act.op == op
                        && (act.path == *path
                            || act.from.as_deref() == Some(path.as_str())
                            || is_ancestor_dir(&act.path, path)
                            || act
                                .from
                                .as_deref()
                                .is_some_and(|from| is_ancestor_dir(from, path)))
                }) {
                    continue;
                }
                let folded = crate::crypto::unicode::fold_path(path);
                if summary.batches.iter().any(|batch| {
                    batch.dev == dev
                        && batch.op == op
                        && (batch
                            .writes
                            .iter()
                            .any(|(w, _, _)| crate::crypto::unicode::fold_path(w) == folded)
                            || batch
                                .renames
                                .iter()
                                .any(|(_, to)| crate::crypto::unicode::fold_path(to) == folded))
                }) {
                    continue;
                }
                if summary.crashes.iter().any(|crash| {
                    crash.dev == dev && crash.op.saturating_sub(1) <= op && op <= crash.op + 1
                }) {
                    continue;
                }
                let fresh = !before.values().any(|old| old == id);
                let twinned = before
                    .iter()
                    .any(|(other, old)| other != path && old == was && sim_scope(other))
                    || after
                        .iter()
                        .any(|(other, old)| other != path && old == was && sim_scope(other));
                let holder_now = summary.entries.get(dev).is_some_and(|entries| {
                    entries.values().any(|entry| {
                        entry.path == *path && entry.ident.as_deref() == Some(was.as_str())
                    })
                });
                let holder = if holder_now {
                    let old_key = format!("f/{}", crate::crypto::ids::iid(&keys.ident, was));
                    summary
                        .batches
                        .iter()
                        .filter(|batch| batch.dev == dev && batch.op <= op)
                        .max_by_key(|batch| batch.op)
                        .map(|batch| {
                            batch
                                .entries
                                .get(path)
                                .is_some_and(|(key, _, _)| key == &old_key)
                                && !adopted_own_write_moved(
                                    summary, dev, batch.op, op, path, &old_key,
                                )
                        })
                        .unwrap_or(true)
                } else {
                    false
                };
                let holder = holder && !arrived_after_left(summary, dev, op, path, was);
                if fresh && twinned && !holder {
                    continue;
                }
                bad += 1;
            }
        }
        if bad > 0 {
            findings.push(Finding {
                check: "I4-reid",
                detail: format!("d{dev} re-ids {bad} without cause"),
            });
        }
    }
    findings
}

fn adoption_recorded(summary: &Summary, batch: &BatchSeen, path: &str, hash: &B3) -> bool {
    let fold = crate::crypto::unicode::fold_path(path);
    let insensitive = dev_insensitive(summary, batch.dev);
    summary.adoptions.iter().any(|adoption| {
        adoption.dev == batch.dev
            && adoption.op >= batch.op
            && adoption.before == *hash
            && (adoption.path == path
                || (insensitive && crate::crypto::unicode::fold_path(&adoption.path) == fold))
            && !summary.acts.iter().any(|act| {
                act.dev == batch.dev
                    && act.op > batch.op
                    && act.op <= adoption.op
                    && crate::crypto::unicode::fold_path(&act.path) == fold
            })
    })
}

pub(super) fn check_opaque(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut adopted: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (index, batch) in summary.batches.iter().enumerate() {
        for (nth, (path, hash, id)) in batch.writes.iter().enumerate() {
            if id.is_some() {
                continue;
            }
            if adoption_recorded(summary, batch, path, hash) {
                adopted.insert((index, nth));
            }
            for op in (batch.op + 1)..summary.hash_snaps.len() {
                let same = summary.hash_snaps[op]
                    .get(batch.dev)
                    .and_then(|snap| snap.get(path))
                    == Some(hash);
                if !same {
                    break;
                }
                let gained = summary.ident_snaps[op]
                    .get(batch.dev)
                    .and_then(|snap| snap.get(path))
                    .is_some();
                if gained {
                    let acted = summary.acts.iter().any(|act| {
                        act.dev == batch.dev
                            && act.path == *path
                            && act.op > batch.op
                            && act.op <= op
                    });
                    if !acted {
                        adopted.insert((index, nth));
                    }
                    break;
                }
            }
        }
    }
    for adoption in &summary.adoptions {
        let opaque = summary.log.iter().any(|version| {
            !version.tomb && version.ident.is_none() && version.blake3 == Some(adoption.before)
        });
        if !opaque {
            continue;
        }
        let fold = crate::crypto::unicode::fold_path(&adoption.path);
        let latest = summary
            .batches
            .iter()
            .enumerate()
            .filter(|(_, batch)| batch.dev == adoption.dev && batch.op <= adoption.op)
            .flat_map(|(index, batch)| {
                batch
                    .writes
                    .iter()
                    .enumerate()
                    .map(move |(nth, write)| (index, nth, batch, write))
            })
            .rfind(|(_, _, _, (path, hash, id))| {
                id.is_none()
                    && *hash == adoption.before
                    && crate::crypto::unicode::fold_path(path) == fold
            });
        if let Some((index, nth, batch, _)) = latest {
            let changed = summary.acts.iter().any(|act| {
                act.dev == batch.dev
                    && act.op > batch.op
                    && act.op <= adoption.op
                    && !act.renamed
                    && !act.folder
                    && crate::crypto::unicode::fold_path(&act.path) == fold
            });
            if !changed {
                adopted.insert((index, nth));
            }
        }
    }
    let bad = adopted.len();
    if bad > 0 {
        findings.push(Finding {
            check: "I4-opaque",
            detail: format!("{bad} received files adopted unchanged"),
        });
    }
    findings
}
