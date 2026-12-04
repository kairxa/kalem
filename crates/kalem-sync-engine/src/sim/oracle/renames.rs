mod evidence;
use evidence::*;

use super::*;

fn blind_dodge_chain(
    summary: &Summary,
    batch: &BatchSeen,
    to: &str,
    occupied_before: &BTreeSet<String>,
) -> bool {
    let fold = crate::crypto::unicode::fold_path(to);
    if occupied_before.contains(&fold) {
        return false;
    }
    if batch
        .entries
        .keys()
        .any(|path| crate::crypto::unicode::fold_path(path) == fold)
    {
        return false;
    }
    summary.batches.iter().any(|later| {
        later.dev == batch.dev
            && (later.op, later.at) > (batch.op, batch.at)
            && later.renames.iter().any(|(next_from, next_to)| {
                crate::crypto::unicode::fold_path(next_from) == fold
                    && (summary.puts.iter().any(|put| {
                        put.dev == batch.dev
                            && put.path == *next_to
                            && put.op >= batch.op
                            && put.stored
                            && !put.tomb
                            && !put.blob
                            && !put.unopenable
                    }) || summary.puts.iter().any(|put| {
                        put.dev == batch.dev
                            && put.path == *to
                            && put.op >= batch.op
                            && put.stored
                            && !put.tomb
                            && !put.blob
                            && !put.unopenable
                            && summary
                                .log
                                .iter()
                                .rfind(|version| version.key == put.key && version.op <= later.op)
                                .is_some_and(|latest| !latest.tomb && latest.path == *next_to)
                    }))
            })
    })
}

fn seeded_join(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    let Some(key) = key_paths.iter().find_map(|(k, p)| (*p == to).then_some(*k)) else {
        return false;
    };
    let adopted = batch.writes.iter().any(|(path, blake3, _)| {
        path == to
            && summary.log.iter().any(|version| {
                version.key == key && version.op <= batch.op && version.blake3 == Some(*blake3)
            })
    });
    if !adopted {
        return false;
    }
    let Some(file_ident) = summary
        .ident_snaps
        .get(batch.op)
        .and_then(|snap| snap.get(batch.dev))
        .and_then(|paths| paths.get(from))
    else {
        return false;
    };
    summary.log.iter().any(|version| {
        version.key == key && version.op <= batch.op && version.ident.as_ref() == Some(file_ident)
    })
}

fn rename_lost_to_a_race(summary: &Summary, b: &BatchSeen, to: &str) -> bool {
    let race = summary
        .puts
        .iter()
        .find(|p| p.dev == b.dev && p.op == b.op && !p.stored && !p.lost && p.path.as_str() == to);
    let Some(race) = race else { return false };
    let Some((seen_c, seen_hash)) = race.base.as_ref() else {
        return false;
    };
    let saw_r = summary
        .log
        .iter()
        .any(|v| v.op < b.op && v.key == race.key && v.stamp_c == *seen_c);
    let saw_entry = summary.batches.iter().any(|e| {
        e.dev == b.dev
            && e.op <= b.op
            && e.entries
                .values()
                .any(|(key, stamp, hash)| key == &race.key && stamp == seen_c && hash == seen_hash)
    });
    if !saw_r || !saw_entry {
        return false;
    }
    let adopted = summary.batches.iter().any(|e| {
        e.dev == b.dev
            && e.op >= b.op
            && e.entries
                .values()
                .any(|(key, stamp, _)| key == &race.key && *stamp > *seen_c)
    });
    if !adopted {
        return false;
    }
    summary
        .batches
        .iter()
        .any(|e| e.dev == b.dev && e.op >= b.op && e.renames.iter().any(|(from, _)| from == to))
}

#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 315 lines and complexity 51"
)]
pub(super) fn check_renames(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    let mut bad_pairs: Vec<(String, String, usize, usize)> = Vec::new();
    for (batch_idx, batch) in summary.batches.iter().enumerate() {
        let mut live_paths: BTreeSet<&str> = BTreeSet::new();
        let mut key_paths: BTreeMap<&str, &str> = BTreeMap::new();
        for version in summary.log.iter().filter(|version| version.op <= batch.op) {
            if version.tomb {
                key_paths.remove(version.key.as_str());
            } else {
                key_paths.insert(version.key.as_str(), version.path.as_str());
            }
        }
        for path in key_paths.values() {
            live_paths.insert(path);
        }
        let mut free_paths: BTreeSet<&str> = BTreeSet::new();
        {
            let mut paths: BTreeMap<&str, &str> = BTreeMap::new();
            for version in summary.log.iter().filter(|version| version.op <= batch.op) {
                if version.op == batch.op && version.dev as usize == batch.dev {
                    continue;
                }
                if version.tomb {
                    paths.remove(version.key.as_str());
                } else {
                    paths.insert(version.key.as_str(), version.path.as_str());
                }
            }
            free_paths.extend(paths.values().copied());
        }
        let occupied_before: BTreeSet<String> = {
            let mut paths: BTreeMap<&str, &str> = BTreeMap::new();
            for version in summary.log.iter().filter(|version| version.op < batch.op) {
                if version.tomb {
                    paths.remove(version.key.as_str());
                } else {
                    paths.insert(version.key.as_str(), version.path.as_str());
                }
            }
            paths
                .values()
                .map(|path| crate::crypto::unicode::fold_path(path))
                .collect()
        };
        let vacated: BTreeSet<&str> = batch
            .renames
            .iter()
            .map(|(from, _)| from.as_str())
            .chain(batch.removes.iter().map(|(path, _, _, _)| path.as_str()))
            .collect();
        for (from, to) in &batch.renames {
            if to.starts_with(".kalem/kept/stash/") || from.starts_with(".kalem/kept/stash/") {
                continue;
            }
            let mut sources: Vec<(&String, Option<(u64, &String)>)> = batch_entry_for(batch, from)
                .map(|(key, stamp_c, stamp_d)| vec![(key, Some((*stamp_c, stamp_d)))])
                .unwrap_or_default();
            if let Some((key, stamp)) = rename_source_key(summary, batch, from) {
                let known = sources.iter().any(|(k, _)| *k == key);
                if !known {
                    sources.push((key, stamp));
                }
            }
            for act in summary.acts.iter().filter(|act| {
                act.op <= batch.op && act.from.as_deref() == Some(from.as_str()) && act.path == *to
            }) {
                if let Some(key) = act.key.as_ref() {
                    let known = sources.iter().any(|(k, _)| *k == key);
                    if !known {
                        sources.push((key, key_stamp(batch, key)));
                    }
                }
            }
            for earlier in summary.batches.iter().filter(|other| {
                other.dev == batch.dev
                    && (other.op, other.at) < (batch.op, batch.at)
                    && other.writes.iter().any(|(path, _, _)| path == from)
            }) {
                for (path, hash, _) in &earlier.writes {
                    if path != from {
                        continue;
                    }
                    for version in summary.log.iter().filter(|version| {
                        !version.tomb
                            && version.op <= earlier.op
                            && version.blake3.as_ref() == Some(hash)
                    }) {
                        let known = sources.iter().any(|(k, _)| *k == &version.key);
                        if !known {
                            sources.push((&version.key, key_stamp(batch, &version.key)));
                        }
                    }
                }
            }
            for earlier in summary
                .batches
                .iter()
                .enumerate()
                .filter(|&(other_idx, other)| {
                    other.dev == batch.dev
                        && (other.op, other.at, other_idx) < (batch.op, batch.at, batch_idx)
                        && other.renames.iter().any(|(_, next_to)| next_to == from)
                })
                .map(|(_, other)| other)
            {
                for (a, _) in earlier
                    .renames
                    .iter()
                    .filter(|(_, next_to)| next_to == from)
                {
                    if let Some((key, stamp_c, stamp_d)) = batch_entry_for(earlier, a) {
                        let known = sources.iter().any(|(k, _)| *k == key);
                        if !known {
                            sources.push((key, Some((*stamp_c, stamp_d))));
                        }
                    }
                    if let Some((key, stamp)) = rename_source_key(summary, earlier, a) {
                        let known = sources.iter().any(|(k, _)| *k == key);
                        if !known {
                            sources.push((key, stamp));
                        }
                    }
                }
            }
            let to_r = sources
                .iter()
                .any(|(key, stamp)| move_to_r_path(summary, batch, key, *stamp, to, &key_paths));
            if to_r {
                continue;
            }
            if masked_source_follow(summary, batch, from, to, &key_paths) {
                continue;
            }
            if shadowed_live_applies(summary, batch, from, to, &key_paths, &sources) {
                continue;
            }
            if crate::crypto::unicode::fold_path(from) == crate::crypto::unicode::fold_path(to)
                && let Some((to_key, _, _)) = batch.entries.get(to)
                && batch_entry_for(batch, from).is_some_and(|(from_key, _, _)| from_key == to_key)
                && grace_settled(summary, batch, to)
            {
                continue;
            }
            if from != to
                && crate::plan::same_path(from, to, true)
                && !super::local::sim_scope(from)
                && super::local::sim_scope(to)
                && !dev_insensitive(summary, batch.dev)
                && let Some((to_key, stamp_c, stamp_d)) = batch.entries.get(to)
                && key_paths.get(to_key.as_str()) == Some(&to.as_str())
                && summary.acts.iter().any(|act| {
                    act.dev == batch.dev
                        && act.renamed
                        && act.op <= batch.op
                        && act.path == *from
                        && act.from.as_deref() == Some(to.as_str())
                        && act.ident.is_some()
                        && summary.log.iter().any(|version| {
                            version.key == *to_key
                                && version.stamp_c == *stamp_c
                                && version.stamp_d == *stamp_d
                                && version.ident == act.ident
                        })
                })
                && (grace_settled(summary, batch, to) || !splits_prefix(key_paths.values(), to))
            {
                continue;
            }
            if crate::crypto::unicode::fold_path(from) == crate::crypto::unicode::fold_path(to)
                && key_paths.iter().any(|(key, path)| {
                    (*path == to.as_str()
                        || dirsplit_fold_intermediate(summary, batch, from, to, path))
                        && batch.entries.values().any(|(entry_key, stamp_c, stamp_d)| {
                            entry_key.as_str() == *key
                                && summary
                                    .log
                                    .iter()
                                    .rfind(|version| {
                                        version.key.as_str() == *key && version.op <= batch.op
                                    })
                                    .is_some_and(|latest| {
                                        latest.stamp_c != *stamp_c || latest.stamp_d != *stamp_d
                                    })
                        })
                })
            {
                continue;
            }
            if crate::crypto::unicode::fold_path(from) == crate::crypto::unicode::fold_path(to)
                && !key_paths.values().any(|path| *path == to.as_str())
                && summary.log.iter().any(|version| {
                    !version.tomb
                        && version.op == batch.op
                        && (version.path == *to
                            || (!key_paths
                                .values()
                                .any(|path| *path == version.path.as_str())
                                && dirsplit_fold_intermediate(
                                    summary,
                                    batch,
                                    from,
                                    to,
                                    &version.path,
                                )))
                })
            {
                continue;
            }
            if same_fold_intermediate_carry(summary, batch, from, to, &key_paths, &sources) {
                continue;
            }
            if !key_paths.values().any(|path| *path == to.as_str())
                && summary.log.iter().any(|version| {
                    !version.tomb
                        && version.op < batch.op
                        && version.path == *to
                        && !summary.log.iter().any(|later| {
                            later.key == version.key
                                && later.op < batch.op
                                && later.seq > version.seq
                        })
                })
            {
                continue;
            }
            if crate::crypto::unicode::fold_path(from) == crate::crypto::unicode::fold_path(to)
                && rename_source_key(summary, batch, from).is_some()
                && grace_settled(summary, batch, to)
                && summary.puts.iter().any(|put| {
                    put.dev == batch.dev
                        && put.path == *to
                        && put.op >= batch.op
                        && put.stored
                        && !put.tomb
                        && !put.blob
                        && !put.unopenable
                        && !batch.entries.values().any(|(key, _, _)| key == &put.key)
                        && !summary
                            .acts
                            .iter()
                            .any(|act| act.op <= batch.op && act.key.as_ref() == Some(&put.key))
                        && !summary
                            .log
                            .iter()
                            .any(|version| version.key == put.key && version.op < batch.op)
                })
            {
                continue;
            }
            if seeded_join(summary, batch, from, to, &key_paths) {
                continue;
            }
            if dash_sibling(to) && !free_paths.contains(to.as_str()) {
                let placed = summary
                    .collision_first
                    .get(batch.dev)
                    .and_then(|seen| seen.get(&crate::crypto::unicode::fold_path(from)))
                    .is_some_and(|t0| batch.at >= t0.saturating_add(60_000));
                if placed
                    || vacate_claim(summary, batch, from, to)
                    || placed_new_file(summary, batch, from, &key_paths)
                    || dodge_first_claim(summary, batch, from, to, &key_paths)
                    || dodge_moved_claim(summary, batch, from, to, &key_paths)
                    || dodge_chain_to_r(summary, batch, from, to, &key_paths)
                    || dodge_chain_respelt(summary, batch, from, to, &key_paths)
                    || dodge_left_by_tomb(summary, batch_idx, batch, from, to, &key_paths)
                {
                    continue;
                }
            }
            if dodge_race_claim(summary, batch, from, to) {
                continue;
            }
            if dodge_reid_chain(summary, batch, from, to, &key_paths) {
                continue;
            }
            if rename_lost_to_a_race(summary, batch, to) {
                continue;
            }
            if dodge_fold_claim(summary, batch, from, to, &key_paths) {
                continue;
            }
            if revert_stale_entry(summary, batch, from, to) {
                continue;
            }
            if dash_sibling(to)
                && free_paths.contains(to.as_str())
                && blind_dodge_chain(summary, batch, to, &occupied_before)
            {
                continue;
            }
            if vacated.contains(to.as_str()) && !on_rename_cycle(batch, from, to) {
                continue;
            }
            if first_sync_takes_vault_path(summary, batch, from, to, &key_paths) {
                continue;
            }
            if live_paths.contains(to.as_str())
                && batch.copies.iter().any(|(original, _)| original == from)
                && batch.writes.iter().any(|(path, _, _)| path == to)
            {
                continue;
            }
            bad += 1;
            bad_pairs.push((from.clone(), to.clone(), batch.dev, batch.op));
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "I3-rename",
            detail: format!("{bad} renames land nowhere: {bad_pairs:?}"),
        });
    }
    findings
}
