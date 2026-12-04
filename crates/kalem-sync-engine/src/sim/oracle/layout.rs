use super::*;

fn frozen_behind_foreign_shadow(summary: &Summary, dev: usize, key: &str) -> bool {
    if !frozen_labelled(summary, dev, key) {
        return false;
    }
    let ident = summary
        .entries
        .get(dev)
        .and_then(|entries| entries.get(key))
        .and_then(|entry| entry.ident.clone())
        .or_else(|| {
            summary
                .log
                .iter()
                .rev()
                .find(|version| version.key == key && !version.tomb)
                .and_then(|latest| latest.ident.clone())
        });
    let Some(ident) = ident else {
        return false;
    };
    let Some(onto) = remote_path_for(summary, key) else {
        return false;
    };
    let fold = crate::crypto::unicode::fold_path(onto);
    let Some(files) = summary.live.get(dev) else {
        return false;
    };
    let entry_paths: BTreeSet<&str> = summary
        .entries
        .get(dev)
        .map(|entries| entries.values().map(|entry| entry.path.as_str()).collect())
        .unwrap_or_default();
    let paths: Vec<String> = files.keys().cloned().collect();
    let groups = crate::paths::fold_groups(&paths);
    files.iter().any(|(path, bytes)| {
        if crate::crypto::unicode::fold_path(path) != fold {
            return false;
        }
        if !sim_id_line(path, bytes).is_some_and(|id| id.as_str() != ident) {
            return false;
        }
        if !crate::paths::path_ok(path) {
            return true;
        }
        let Some(group) = groups.get(&fold) else {
            return false;
        };
        if group.len() < 2 {
            return false;
        }
        let held = group
            .iter()
            .find(|candidate| entry_paths.contains(candidate.as_str()));
        crate::paths::group_winner(group, held.map(String::as_str)) != Some(path.as_str())
    })
}

fn swap_partner_parked(summary: &Summary, dev: usize, key: &str) -> bool {
    if !key_noticed(summary, dev, key, PARKED_NOTICE) {
        return false;
    }
    let waits = summary
        .pending
        .get(dev)
        .is_some_and(|pending| pending.contains_key(key))
        || summary
            .applying_keys
            .get(dev)
            .is_some_and(|applying| applying.contains(key));
    if !waits {
        return false;
    }
    let Some(onto) = remote_path_for(summary, key) else {
        return false;
    };
    summary.entries.get(dev).is_some_and(|entries| {
        entries.iter().any(|(other, entry)| {
            other != key
                && entry.live.is_some()
                && entry.path == onto
                && failed_parked(summary, dev, &entry.path)
        })
    })
}

fn id_arrived_quietly(summary: &Summary, dev: usize, path: &str, id: &str) -> bool {
    !summary
        .acts
        .iter()
        .any(|act| act.dev == dev && act.path == path && act.ident.as_deref() == Some(id))
}

fn locked_rename_into(summary: &Summary, dev: usize, target: &str) -> bool {
    summary.batches.iter().any(|batch| {
        batch.dev == dev
            && batch.renames.iter().any(|(from, to)| {
                to == target
                    && summary
                        .live
                        .get(dev)
                        .is_some_and(|files| files.contains_key(from))
                    && !summary.remote.contains_key(from)
                    && summary
                        .locked
                        .get(dev)
                        .is_some_and(|locked| locked.contains(from))
            })
    })
}

fn held_occupant_wait(summary: &Summary, dev: usize, key: &str) -> bool {
    if !key_noticed(summary, dev, key, OCCUPIED_NOTICE) {
        return false;
    }
    let Some(entries) = summary.entries.get(dev) else {
        return false;
    };
    let Some(entry) = entries.get(key) else {
        return false;
    };
    let Some(onto) = remote_path_for(summary, key) else {
        return false;
    };
    if onto == entry.path {
        return false;
    }
    if crate::crypto::unicode::fold_path(onto) != crate::crypto::unicode::fold_path(&entry.path) {
        return false;
    }
    let Some(files) = summary.live.get(dev) else {
        return false;
    };
    let onto_fold = crate::crypto::unicode::fold_path(onto);
    if !files
        .keys()
        .any(|other| crate::crypto::unicode::fold_path(other) == onto_fold)
    {
        return false;
    }
    if files.keys().any(|other| {
        crate::crypto::unicode::fold_path(other) == onto_fold && !crate::paths::path_ok(other)
    }) {
        return true;
    }
    if !crate::paths::path_ok(onto) {
        return true;
    }
    let entry_paths: BTreeSet<&str> = entries.values().map(|e| e.path.as_str()).collect();
    let paths: Vec<String> = files.keys().cloned().collect();
    let groups = crate::paths::fold_groups(&paths);
    let Some(group) = groups.get(&crate::crypto::unicode::fold_path(onto)) else {
        return false;
    };
    if group.len() < 2 {
        return false;
    }
    let held = group
        .iter()
        .find(|path| entry_paths.contains(path.as_str()));
    crate::paths::group_winner(group, held.map(String::as_str)) != Some(onto)
}

fn id_pairing_pushed(summary: &Summary, dev: usize, id: &str) -> bool {
    let mut named = false;
    for put in &summary.puts {
        if put.ident.as_deref() == Some(id) || put.id_line.as_deref() == Some(id) {
            named = true;
            let paired = put.dev == dev
                && summary.answers.iter().any(|answer| {
                    answer.dev == dev && answer.op == put.op && answer.ask == AskKind::FirstSync
                });
            if !paired {
                return false;
            }
        }
    }
    named
}

fn id_is_fresh(summary: &Summary, id: &str) -> bool {
    !summary
        .puts
        .iter()
        .any(|put| put.ident.as_deref() == Some(id) || put.id_line.as_deref() == Some(id))
        && !summary.entries.iter().any(|entries| {
            entries
                .values()
                .any(|entry| entry.ident.as_deref() == Some(id))
        })
}

fn split_waits_behind_shadow(
    summary: &Summary,
    keys: &VaultKeys,
    spellings: &BTreeSet<String>,
) -> bool {
    spellings.iter().any(|target| {
        summary
            .remote
            .iter()
            .filter_map(|(path, (key, _))| {
                spellings
                    .iter()
                    .filter(|spelling| *spelling != target)
                    .find_map(|spelling| {
                        path.strip_prefix(spelling.as_str())
                            .filter(|rest| rest.starts_with('/'))
                    })
                    .map(|rest| (key, format!("{target}{rest}")))
            })
            .all(|(key, respelt)| {
                (0..summary.live.len()).any(|dev| {
                    if dev_insensitive(summary, dev)
                        || !key_noticed(summary, dev, key, OCCUPIED_NOTICE)
                    {
                        return false;
                    }
                    let Some(files) = summary.live.get(dev) else {
                        return false;
                    };
                    let Some(bytes) = files.get(&respelt) else {
                        return false;
                    };
                    let ident = match sim_id_line(&respelt, bytes) {
                        Some(id) => crate::model::IdentOf::Id(id),
                        None => crate::model::IdentOf::NoId,
                    };
                    let shadow = keys.key_of(&respelt, &ident);
                    let fold = crate::crypto::unicode::fold_path(&respelt);
                    shadow.as_str() != key
                        && files
                            .keys()
                            .filter(|other| crate::crypto::unicode::fold_path(other) == fold)
                            .count()
                            > 1
                        && key_noticed(
                            summary,
                            dev,
                            shadow.as_str(),
                            "the key is frozen behind a held name",
                        )
                })
            })
    })
}

fn split_waits_behind_held(summary: &Summary, spellings: &BTreeSet<String>) -> bool {
    spellings.iter().any(|target| {
        summary
            .remote
            .iter()
            .filter_map(|(path, (key, _))| {
                spellings
                    .iter()
                    .filter(|spelling| *spelling != target)
                    .find_map(|spelling| {
                        path.strip_prefix(spelling.as_str())
                            .filter(|rest| rest.starts_with('/'))
                    })
                    .map(|_| key)
            })
            .all(|key| held_with_notice_on_every_holder(summary, key))
    })
}

fn split_heals_at_rescan(summary: &Summary, spellings: &BTreeSet<String>) -> bool {
    if !summary.hosted {
        return false;
    }
    let Some(any) = spellings.iter().next() else {
        return false;
    };
    let fold = crate::crypto::unicode::fold_path(any);
    spellings.iter().any(|target| {
        let stragglers: Vec<&String> = summary
            .remote
            .iter()
            .filter_map(|(path, (key, _))| {
                spellings
                    .iter()
                    .filter(|spelling| *spelling != target)
                    .find_map(|spelling| {
                        path.strip_prefix(spelling.as_str())
                            .filter(|rest| rest.starts_with('/'))
                    })
                    .map(|_| key)
            })
            .collect();
        !stragglers.is_empty()
            && stragglers.iter().all(|key| {
                (0..summary.live.len()).any(|dev| {
                    summary.joined.get(dev).copied().unwrap_or(true)
                        && summary
                            .entries
                            .get(dev)
                            .and_then(|entries| entries.get(key.as_str()))
                            .is_some_and(|entry| entry.live.is_some())
                }) && (0..summary.live.len()).all(|dev| {
                    if !summary.joined.get(dev).copied().unwrap_or(true) {
                        return true;
                    }
                    let quiet = !summary
                        .pending
                        .get(dev)
                        .is_some_and(|p| p.contains_key(key.as_str()))
                        && !summary
                            .parked
                            .get(dev)
                            .is_some_and(|p| p.iter().any(|(k, _)| k == *key))
                        && !summary
                            .key_notices
                            .get(dev)
                            .is_some_and(|n| n.iter().any(|(k, _)| k == *key));
                    let holds = summary
                        .entries
                        .get(dev)
                        .and_then(|entries| entries.get(key.as_str()))
                        .is_some_and(|entry| entry.live.is_some());
                    let unscanned = !holds
                        || summary
                            .dirsplit_first
                            .get(dev)
                            .and_then(|seen| seen.get(&fold))
                            .is_none_or(|t0| {
                                !summary.scans.iter().any(|scan| {
                                    scan.dev == dev && scan.at >= t0.saturating_add(60_000)
                                })
                            });
                    quiet && unscanned
                })
            })
    })
}

fn split_waits_behind_case_folder(summary: &Summary, spellings: &BTreeSet<String>) -> bool {
    spellings.iter().any(|target| {
        let stragglers: Vec<(&String, &String, &Vec<u8>)> = summary
            .remote
            .iter()
            .filter_map(|(path, (key, bytes))| {
                spellings
                    .iter()
                    .filter(|spelling| *spelling != target)
                    .find_map(|spelling| {
                        path.strip_prefix(spelling.as_str())
                            .filter(|rest| rest.starts_with('/'))
                    })
                    .map(|rest| (path, key, bytes, rest))
            })
            .filter(|(path, _, bytes, rest)| {
                !super::local::sim_scope(path)
                    && sim_id_line(path, bytes).is_some()
                    && super::local::sim_scope(&format!("{target}{rest}"))
            })
            .map(|(path, key, bytes, _)| (path, key, bytes))
            .collect();
        let spelled_otherwise = summary
            .remote
            .keys()
            .filter(|path| {
                spellings.iter().filter(|s| *s != target).any(|spelling| {
                    path.strip_prefix(spelling.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
                })
            })
            .count();
        !stragglers.is_empty()
            && stragglers.len() == spelled_otherwise
            && stragglers.iter().all(|(_, key, _)| {
                let mut holders = 0;
                (0..summary.live.len()).all(|dev| {
                    if !summary.joined.get(dev).copied().unwrap_or(true)
                        || !summary
                            .entries
                            .get(dev)
                            .and_then(|entries| entries.get(key.as_str()))
                            .is_some_and(|entry| entry.live.is_some())
                    {
                        return true;
                    }
                    holders += 1;
                    key_noticed(summary, dev, key, CASE_FOLDER_NOTICE)
                        || key_noticed(summary, dev, key, "a rename waits behind a held file")
                }) && holders > 0
            })
    })
}

pub(super) fn check_layout(summary: &Summary, keys: &VaultKeys) -> Vec<Finding> {
    let mut findings = Vec::new();
    let paths: Vec<String> = summary.remote.keys().cloned().collect();
    let mut folds: BTreeMap<String, usize> = BTreeMap::new();
    for path in &paths {
        *folds
            .entry(crate::crypto::unicode::fold_path(path))
            .or_default() += 1;
    }
    let shared = folds.values().filter(|count| **count > 1).count();
    if shared > 0 {
        findings.push(Finding {
            check: "L1",
            detail: format!("{shared} folds shared"),
        });
    }
    let mut dirs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for path in &paths {
        let mut segments: Vec<&str> = path.split('/').collect();
        segments.pop();
        let mut prefix = String::new();
        for (i, segment) in segments.iter().enumerate() {
            if i > 0 {
                prefix.push('/');
            }
            prefix.push_str(segment);
            dirs.entry(crate::crypto::unicode::fold_path(&prefix))
                .or_default()
                .insert(prefix.clone());
        }
    }
    let split = dirs
        .values()
        .filter(|spellings| {
            spellings.len() > 1
                && !split_waits_behind_shadow(summary, keys, spellings)
                && !split_waits_behind_held(summary, spellings)
                && !split_heals_at_rescan(summary, spellings)
                && !split_waits_behind_case_folder(summary, spellings)
        })
        .count();
    if split > 0 {
        findings.push(Finding {
            check: "L2",
            detail: format!("{split} directories split"),
        });
    }
    findings
}

pub(super) fn check_bases(summary: &Summary, keys: &VaultKeys) -> Vec<Finding> {
    let mut findings = Vec::new();
    let rot = rot_keys(summary);
    for dev in 0..summary.live.len() {
        if !summary.joined.get(dev).copied().unwrap_or(true) {
            continue;
        }
        if excused_history_hold(summary, dev) {
            continue;
        }
        let files = summary.live.get(dev).cloned().unwrap_or_default();
        let mut bad = 0;
        if let Some(entries) = summary.entries.get(dev) {
            let live_paths: BTreeSet<&str> = entries
                .values()
                .filter(|entry| entry.live.is_some())
                .map(|entry| entry.path.as_str())
                .collect();
            let live_folds: BTreeSet<String> = if dev_insensitive(summary, dev) {
                entries
                    .values()
                    .filter(|entry| entry.live.is_some())
                    .map(|entry| crate::crypto::unicode::fold_path(&entry.path))
                    .collect()
            } else {
                BTreeSet::new()
            };
            for (key, entry) in entries.iter() {
                match entry.live {
                    Some(hash) => {
                        let found = files.get(&entry.path).map(|bytes| B3::of(bytes));
                        let ok = found == Some(hash)
                            || (dev == 0
                                && files.iter().any(|(path, bytes)| {
                                    crate::crypto::unicode::fold_path(path)
                                        == crate::crypto::unicode::fold_path(&entry.path)
                                        && B3::of(bytes) == hash
                                }));
                        let held_rot = !ok
                            && rot.contains(key)
                            && summary
                                .pending
                                .get(dev)
                                .is_some_and(|pending| pending.contains_key(key));
                        let held_broken = !ok
                            && entry.ident.as_ref().is_some_and(|ident| {
                                files
                                    .iter()
                                    .filter(|(found, _)| {
                                        crate::crypto::unicode::fold_path(found)
                                            == crate::crypto::unicode::fold_path(&entry.path)
                                    })
                                    .any(|(found, bytes)| {
                                        looks_broken(found, bytes)
                                            && sim_id_line(found, bytes)
                                                .as_ref()
                                                .is_some_and(|id| id.as_str() == ident)
                                            && break_left(summary, dev, found, Some(ident))
                                    })
                            });
                        let held_rewrite = !ok
                            && entry.ident.as_ref().is_some_and(|ident| {
                                files.get(&entry.path).is_some_and(|bytes| {
                                    !looks_broken(&entry.path, bytes)
                                        && sim_id_line(&entry.path, bytes)
                                            .as_ref()
                                            .is_some_and(|id| id.as_str() != ident)
                                }) && rewrite_left(summary, dev, &entry.path, ident)
                            });
                        let held_reid = !ok
                            && entry.ident.as_ref().is_some_and(|ident| {
                                files.get(&entry.path).is_some_and(|bytes| {
                                    !looks_broken(&entry.path, bytes)
                                        && sim_id_line(&entry.path, bytes).as_ref().is_some_and(
                                            |id| {
                                                id.as_str() != ident
                                                    && (id_is_fresh(summary, id.as_str())
                                                        || id_pairing_pushed(
                                                            summary,
                                                            dev,
                                                            id.as_str(),
                                                        ))
                                                    && id_arrived_quietly(
                                                        summary,
                                                        dev,
                                                        &entry.path,
                                                        id.as_str(),
                                                    )
                                            },
                                        )
                                }) && files.iter().any(|(path, bytes)| {
                                    path != &entry.path
                                        && sim_id_line(path, bytes)
                                            .as_ref()
                                            .is_some_and(|id| id.as_str() == ident)
                                })
                            });
                        let held_parked = !ok && failed_parked(summary, dev, &entry.path);
                        let held_frozen = !ok
                            && (frozen_behind_broken_non_holder(summary, dev, key)
                                || frozen_behind_held_occupant(summary, dev, key)
                                || frozen_behind_unopened_holder(summary, keys, dev, key));
                        let held_locked_source = !ok
                            && summary
                                .pending
                                .get(dev)
                                .is_some_and(|pending| pending.contains_key(key))
                            && remote_path_for(summary, key)
                                .is_some_and(|onto| locked_rename_into(summary, dev, onto));
                        let held_locked_key = !ok && locked_key_file(summary, keys, dev, key);
                        let held_swap_parked = !ok && swap_partner_parked(summary, dev, key);
                        if !ok
                            && !held_broken
                            && !held_rewrite
                            && !held_reid
                            && !held_parked
                            && !held_locked_source
                            && !held_rot
                            && !held_frozen
                            && !held_locked_key
                            && !held_swap_parked
                        {
                            bad += 1;
                        }
                    }
                    None => {
                        if files.contains_key(&entry.path)
                            && !live_paths.contains(entry.path.as_str())
                            && !live_folds.contains(&crate::crypto::unicode::fold_path(&entry.path))
                            && !failed_parked(summary, dev, &entry.path)
                        {
                            bad += 1;
                        }
                    }
                }
            }
        }
        if bad > 0 {
            findings.push(Finding {
                check: "I2-base",
                detail: format!("d{dev} has {bad} entries off their bytes"),
            });
        }
    }
    findings
}

fn unparseable_rewrite_held(summary: &Summary, dev: usize, key: &str) -> bool {
    let Some(entry) = summary
        .entries
        .get(dev)
        .and_then(|entries| entries.get(key))
    else {
        return false;
    };
    let Some(ident) = entry.ident.as_deref() else {
        return false;
    };
    summary
        .live
        .get(dev)
        .and_then(|files| files.get(&entry.path))
        .is_some_and(|bytes| {
            !looks_broken(&entry.path, bytes)
                && sim_id_line(&entry.path, bytes)
                    .as_ref()
                    .is_some_and(|id| id.as_str() != ident)
        })
        && rewrite_left(summary, dev, &entry.path, ident)
}

fn rename_source_parked_on(
    summary: &Summary,
    keys: &VaultKeys,
    dev: usize,
    key: &str,
    path: &str,
) -> bool {
    summary.batches.iter().any(|batch| {
        batch.dev == dev
            && batch.failed_renames.iter().any(|(from, to, owner)| {
                owner == key
                    && to == path
                    && !summary.remote.contains_key(from)
                    && summary
                        .locked
                        .get(dev)
                        .is_some_and(|locked| locked.contains(from))
                    && summary
                        .live
                        .get(dev)
                        .and_then(|files| files.get(from))
                        .is_some_and(|bytes| {
                            batch
                                .sources
                                .get(from)
                                .is_some_and(|(hash, _)| B3::of(bytes) == *hash)
                                || file_key(summary, keys, dev, from, bytes) == key
                        })
            })
    })
}

fn key_parked_by_lock(
    summary: &Summary,
    keys: &VaultKeys,
    dev: usize,
    key: &str,
    visited: &mut BTreeSet<String>,
) -> bool {
    if !visited.insert(key.to_owned()) {
        return false;
    }
    let direct = summary
        .entries
        .get(dev)
        .and_then(|entries| entries.get(key))
        .is_some_and(|entry| failed_parked(summary, dev, &entry.path))
        || remote_path_for(summary, key).is_some_and(|path| {
            park_tried(summary, dev, path) || rename_source_parked_on(summary, keys, dev, key, path)
        })
        || locked_key_file(summary, keys, dev, key);
    if direct {
        return true;
    }
    remote_path_for(summary, key).is_some_and(|path| {
        summary
            .live
            .get(dev)
            .and_then(|files| files.get(path))
            .is_some_and(|bytes| {
                let occupant = file_key(summary, keys, dev, path, bytes);
                occupant != key
                    && summary
                        .pending
                        .get(dev)
                        .is_some_and(|pending| pending.contains_key(&occupant))
                    && key_parked_by_lock(summary, keys, dev, &occupant, visited)
            })
    })
}

pub(super) fn check_waiting(summary: &Summary, keys: &VaultKeys) -> Vec<Finding> {
    let mut findings = Vec::new();
    if !summary.converged {
        return findings;
    }
    let rot = rot_keys(summary);
    for dev in 0..summary.live.len() {
        if !summary.joined.get(dev).copied().unwrap_or(true) {
            continue;
        }
        if excused_history_hold(summary, dev) {
            continue;
        }
        if summary
            .pause
            .get(dev)
            .and_then(|pause| pause.clone())
            .is_some()
        {
            findings.push(Finding {
                check: "I2-wait",
                detail: format!("d{dev} still pauses"),
            });
        }
        let parks = summary.parked.get(dev).cloned().unwrap_or_default().len();
        if parks > 0 {
            findings.push(Finding {
                check: "I2-wait",
                detail: format!("d{dev} still parks {parks}"),
            });
        }
        if summary.applying.get(dev).copied().unwrap_or(0) > 0 {
            let parked_all = summary.applying_keys.get(dev).is_some_and(|applying| {
                !applying.is_empty()
                    && applying.iter().all(|key| {
                        locked_key_file(summary, keys, dev, key)
                            || summary
                                .entries
                                .get(dev)
                                .and_then(|entries| entries.get(key))
                                .is_some_and(|entry| failed_parked(summary, dev, &entry.path))
                            || remote_path_for(summary, key)
                                .is_some_and(|path| r_key_parked(summary, dev, path))
                            || (summary
                                .pending
                                .get(dev)
                                .is_some_and(|pending| pending.contains_key(key))
                                && remote_path_for(summary, key).is_some_and(|onto| {
                                    rename_source_parked_on(summary, keys, dev, key, onto)
                                }))
                    })
            });
            if !parked_all {
                findings.push(Finding {
                    check: "I2-wait",
                    detail: format!("d{dev} still records applying"),
                });
            }
        }
        if summary.stashes.get(dev).copied().unwrap_or(0) > 0 {
            findings.push(Finding {
                check: "I2-wait",
                detail: format!("d{dev} still stashes"),
            });
        }
        let mut waiting = 0;
        if let Some(pending) = summary.pending.get(dev) {
            for (key, hold) in pending {
                match hold.as_deref() {
                    Some("needsupdate" | "unopenable") if rot.contains(key) => {}
                    Some("unparseable") if unparseable_rewrite_held(summary, dev, key) => {}
                    Some("frozen")
                        if frozen_behind_shadow(summary, dev, key)
                            || frozen_behind_foreign_shadow(summary, dev, key)
                            || frozen_behind_broken_non_holder(summary, dev, key)
                            || frozen_behind_held_occupant(summary, dev, key)
                            || frozen_behind_unopened_holder(summary, keys, dev, key) => {}
                    _ => {
                        let parked =
                            key_parked_by_lock(summary, keys, dev, key, &mut BTreeSet::new())
                                || held_occupant_wait(summary, dev, key);
                        let standing_ask = hold.as_deref() == Some("frozen")
                            && summary.first_sync.get(dev).copied().unwrap_or(false)
                            && !summary.answers.iter().any(|answer| {
                                answer.dev == dev && answer.ask == AskKind::FirstSync
                            });
                        if !parked && !standing_ask {
                            waiting += 1;
                        }
                    }
                }
            }
        }
        if waiting > 0 {
            findings.push(Finding {
                check: "I2-wait",
                detail: format!("d{dev} still waits on {waiting}"),
            });
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::ids::oid;
    use crate::sim::world::BatchSeen;

    fn test_keys() -> VaultKeys {
        let pk =
            crate::crypto::secret::ProjectKey::from_bytes(zeroize::Zeroizing::new([0x5au8; 32]));
        VaultKeys {
            rpid: "a".repeat(26),
            content: crate::crypto::derive::content_key(&pk),
            name: crate::crypto::derive::name_key(&pk),
            blob: crate::crypto::derive::blob_key(&pk),
            ident: crate::crypto::derive::ident_key(&pk),
        }
    }

    fn key_for(keys: &VaultKeys, path: &str) -> String {
        format!("f/{}", oid(&keys.name, path))
    }

    fn rename_batch(
        dev: usize,
        from: &str,
        to: &str,
        failed_owner: Option<&str>,
        source_bytes: &[u8],
    ) -> BatchSeen {
        BatchSeen {
            op: 0,
            dev,
            at: 0,
            copies: Vec::new(),
            renames: vec![(from.to_owned(), to.to_owned())],
            failed_renames: failed_owner
                .map(|owner| vec![(from.to_owned(), to.to_owned(), owner.to_owned())])
                .unwrap_or_default(),
            removes: Vec::new(),
            paired_removes: BTreeSet::new(),
            writes: Vec::new(),
            order: Vec::new(),
            entries: BTreeMap::new(),
            keys_at: BTreeMap::new(),
            stamps: BTreeMap::new(),
            sources: BTreeMap::from([(from.to_owned(), (B3::of(source_bytes), None))]),
            stales: 0,
            copied: Vec::new(),
            dropped: Vec::new(),
            eol_forms: BTreeMap::new(),
            id_swaps: Vec::new(),
        }
    }

    #[test]
    fn check_waiting_does_not_excuse_pending_from_another_devices_locked_rename() {
        let keys = test_keys();
        let key_a = key_for(&keys, "research/a.txt");
        let key_b = key_for(&keys, "research/b.txt");
        let mut live_a = BTreeMap::new();
        live_a.insert("research/b.txt".to_owned(), b"occupant".to_vec());
        let mut live_b = BTreeMap::new();
        live_b.insert("research/src.txt".to_owned(), b"src".to_vec());
        let mut remote = BTreeMap::new();
        remote.insert("research/b.txt".to_owned(), (key_a.clone(), Vec::new()));
        remote.insert("research/c.txt".to_owned(), (key_b.clone(), Vec::new()));
        let mut pending_a = BTreeMap::new();
        pending_a.insert(key_a, None);
        pending_a.insert(key_b.clone(), None);
        let summary = Summary {
            converged: true,
            joined: vec![true, true],
            live: vec![live_a, live_b],
            entries: vec![BTreeMap::new(), BTreeMap::new()],
            pending: vec![pending_a, BTreeMap::new()],
            remote,
            locked: vec![
                BTreeSet::new(),
                BTreeSet::from(["research/src.txt".to_owned()]),
            ],
            batches: vec![rename_batch(
                1,
                "research/src.txt",
                "research/c.txt",
                Some(&key_b),
                b"src",
            )],
            ..Default::default()
        };
        let findings = check_waiting(&summary, &keys);
        assert!(
            findings
                .iter()
                .any(|f| f.check == "I2-wait" && f.detail == "d0 still waits on 2"),
            "another device's lock must not excuse d0: {findings:?}"
        );
    }

    #[test]
    fn check_waiting_excuses_same_device_transitive_locked_chain() {
        let keys = test_keys();
        let key_a = key_for(&keys, "research/a.txt");
        let key_b = key_for(&keys, "research/b.txt");
        let mut live_a = BTreeMap::new();
        live_a.insert("research/b.txt".to_owned(), b"occupant".to_vec());
        live_a.insert("research/src.txt".to_owned(), b"src".to_vec());
        let mut remote = BTreeMap::new();
        remote.insert("research/b.txt".to_owned(), (key_a.clone(), Vec::new()));
        remote.insert("research/c.txt".to_owned(), (key_b.clone(), Vec::new()));
        let mut pending_a = BTreeMap::new();
        pending_a.insert(key_a, None);
        pending_a.insert(key_b.clone(), None);
        let summary = Summary {
            converged: true,
            joined: vec![true],
            live: vec![live_a],
            entries: vec![BTreeMap::new()],
            pending: vec![pending_a],
            remote,
            locked: vec![BTreeSet::from(["research/src.txt".to_owned()])],
            batches: vec![rename_batch(
                0,
                "research/src.txt",
                "research/c.txt",
                Some(&key_b),
                b"src",
            )],
            ..Default::default()
        };
        let findings = check_waiting(&summary, &keys);
        assert!(
            findings.is_empty(),
            "same-device lock chain should excuse: {findings:?}"
        );
    }

    #[test]
    fn check_waiting_does_not_excuse_successful_historical_rename_with_reused_locked_source() {
        let keys = test_keys();
        let key_a = key_for(&keys, "research/a.txt");
        let key_b = key_for(&keys, "research/b.txt");
        let mut live_a = BTreeMap::new();
        live_a.insert("research/b.txt".to_owned(), b"occupant".to_vec());
        live_a.insert("research/src.txt".to_owned(), b"reused-unrelated".to_vec());
        let mut remote = BTreeMap::new();
        remote.insert("research/b.txt".to_owned(), (key_a.clone(), Vec::new()));
        remote.insert("research/c.txt".to_owned(), (key_b.clone(), Vec::new()));
        let mut pending_a = BTreeMap::new();
        pending_a.insert(key_a, None);
        pending_a.insert(key_b, None);
        let summary = Summary {
            converged: true,
            joined: vec![true],
            live: vec![live_a],
            entries: vec![BTreeMap::new()],
            pending: vec![pending_a],
            remote,
            locked: vec![BTreeSet::from(["research/src.txt".to_owned()])],
            batches: vec![rename_batch(
                0,
                "research/src.txt",
                "research/c.txt",
                None,
                b"old-src",
            )],
            ..Default::default()
        };
        let findings = check_waiting(&summary, &keys);
        assert!(
            findings
                .iter()
                .any(|f| f.check == "I2-wait" && f.detail == "d0 still waits on 2"),
            "successful historical rename must not excuse later stuck chain: {findings:?}"
        );
    }

    #[test]
    fn check_waiting_does_not_excuse_different_key_reusing_failed_rename_destination() {
        let keys = test_keys();
        let key_old = key_for(&keys, "research/old.txt");
        let key_other = key_for(&keys, "research/other.txt");
        let mut live_a = BTreeMap::new();
        live_a.insert("research/src.txt".to_owned(), b"src".to_vec());
        let mut remote = BTreeMap::new();
        remote.insert("research/c.txt".to_owned(), (key_other.clone(), Vec::new()));
        let mut pending_a = BTreeMap::new();
        pending_a.insert(key_other.clone(), None);
        let summary = Summary {
            converged: true,
            joined: vec![true],
            live: vec![live_a],
            entries: vec![BTreeMap::new()],
            pending: vec![pending_a],
            applying: vec![1],
            applying_keys: vec![BTreeSet::from([key_other])],
            remote,
            locked: vec![BTreeSet::from(["research/src.txt".to_owned()])],
            batches: vec![rename_batch(
                0,
                "research/src.txt",
                "research/c.txt",
                Some(&key_old),
                b"src",
            )],
            ..Default::default()
        };
        let findings = check_waiting(&summary, &keys);
        assert!(
            findings
                .iter()
                .any(|f| f.check == "I2-wait" && f.detail == "d0 still records applying"),
            "another key's failed rename into c.txt must not excuse key_other's applying receipt: {findings:?}"
        );
        assert!(
            findings
                .iter()
                .any(|f| f.check == "I2-wait" && f.detail == "d0 still waits on 1"),
            "another key's failed rename into c.txt must not excuse key_other: {findings:?}"
        );
    }

    #[test]
    fn check_waiting_flags_unlocked_occupant_cycle() {
        let keys = test_keys();
        let key_a = key_for(&keys, "research/a.txt");
        let key_b = key_for(&keys, "research/b.txt");
        let mut live_a = BTreeMap::new();
        live_a.insert("research/a.txt".to_owned(), b"a".to_vec());
        live_a.insert("research/b.txt".to_owned(), b"b".to_vec());
        let mut remote = BTreeMap::new();
        remote.insert("research/b.txt".to_owned(), (key_a.clone(), Vec::new()));
        remote.insert("research/a.txt".to_owned(), (key_b.clone(), Vec::new()));
        let mut pending_a = BTreeMap::new();
        pending_a.insert(key_a, None);
        pending_a.insert(key_b, None);
        let summary = Summary {
            converged: true,
            joined: vec![true],
            live: vec![live_a],
            entries: vec![BTreeMap::new()],
            pending: vec![pending_a],
            remote,
            locked: vec![BTreeSet::new()],
            ..Default::default()
        };
        let findings = check_waiting(&summary, &keys);
        assert!(
            findings
                .iter()
                .any(|f| f.check == "I2-wait" && f.detail == "d0 still waits on 2"),
            "unlocked cycle must terminate and report waiting: {findings:?}"
        );
    }
}
