use super::*;

fn rot_pending(summary: &Summary, dev: usize, path: &str, rot: &BTreeSet<String>) -> bool {
    let Some(pending) = summary.pending.get(dev) else {
        return false;
    };
    summary
        .log
        .iter()
        .rfind(|version| !version.tomb && version.path == path)
        .is_some_and(|latest| rot.contains(&latest.key) && pending.contains_key(&latest.key))
}

fn rot_file_pending(summary: &Summary, dev: usize, path: &str, rot: &BTreeSet<String>) -> bool {
    let files = summary.live.get(dev).cloned().unwrap_or_default();
    let Some(bytes) = files.get(path) else {
        return false;
    };
    if summary.remote.contains_key(path) {
        return false;
    }
    let Some(id) = sim_id_line(path, bytes).map(|id| id.as_str().to_owned()) else {
        return false;
    };
    let Some(entries) = summary.entries.get(dev) else {
        return false;
    };
    let Some(pending) = summary.pending.get(dev) else {
        return false;
    };
    entries.iter().any(|(key, entry)| {
        entry.ident.as_deref() == Some(id.as_str())
            && rot.contains(key)
            && pending.contains_key(key)
    })
}

fn rot_ident_pending(summary: &Summary, dev: usize, path: &str, rot: &BTreeSet<String>) -> bool {
    let files = summary.live.get(dev).cloned().unwrap_or_default();
    let Some(bytes) = files.get(path) else {
        return false;
    };
    let Some(id) = sim_id_line(path, bytes).map(|id| id.as_str().to_owned()) else {
        return false;
    };
    summary
        .log
        .iter()
        .rev()
        .filter(|version| !version.tomb)
        .filter(|version| version.ident.as_deref() == Some(id.as_str()))
        .any(|version| rot_unopenable(summary, dev, &version.key, rot))
}

fn frozen_entry_blocked(summary: &Summary, keys: &VaultKeys, dev: usize, path: &str) -> bool {
    let key = path_key(summary, dev, path);
    !key.is_empty()
        && (frozen_behind_broken_non_holder(summary, dev, &key)
            || frozen_behind_held_occupant(summary, dev, &key)
            || frozen_behind_unopened_holder(summary, keys, dev, &key))
}

fn frozen_pending(summary: &Summary, dev: usize, path: &str) -> bool {
    summary
        .log
        .iter()
        .rfind(|version| !version.tomb && version.path == path)
        .is_some_and(|latest| frozen_behind_shadow(summary, dev, &latest.key))
}

#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 153 lines and complexity 26"
)]
pub(super) fn check_i2(summary: &Summary, keys: &VaultKeys) -> Vec<Finding> {
    let mut findings = Vec::new();
    if !summary.converged {
        findings.push(Finding {
            check: "I2",
            detail: "the world did not converge".to_owned(),
        });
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
        let files = summary.live.get(dev).cloned().unwrap_or_default();
        let entry_paths: BTreeSet<String> = summary
            .entries
            .get(dev)
            .map(|entries| entries.values().map(|entry| entry.path.clone()).collect())
            .unwrap_or_default();
        let folds: BTreeMap<String, Vec<String>> = {
            let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for path in files.keys() {
                groups
                    .entry(crate::crypto::unicode::fold_path(path))
                    .or_default()
                    .push(path.clone());
            }
            groups
        };
        let shadowed: BTreeSet<String> = folds
            .values()
            .filter(|group| group.len() > 1)
            .flatten()
            .cloned()
            .collect();
        let mut paths: BTreeSet<String> = files.keys().cloned().collect();
        for path in summary.remote.keys() {
            paths.insert(path.clone());
        }
        let mut bad = 0;
        let mut first = String::new();
        for path in &paths {
            let left = files.get(path);
            let right = summary.remote.get(path).map(|(_, bytes)| bytes);
            if left == right {
                continue;
            }
            if dev == 0 && dir_fold_equal(&files, &summary.remote, path) {
                continue;
            }
            if !crate::paths::path_ok(path) {
                continue;
            }
            if shadowed.contains(path) {
                continue;
            }
            if let Some(bytes) = files.get(path)
                && looks_broken(path, bytes)
                && summary.entries.get(dev).is_some_and(|entries| {
                    entries.values().any(|entry| {
                        crate::crypto::unicode::fold_path(&entry.path)
                            == crate::crypto::unicode::fold_path(path)
                            && entry.ident.as_ref().is_some_and(|ident| {
                                sim_id_line(path, bytes)
                                    .as_ref()
                                    .is_some_and(|id| id.as_str() == ident)
                            })
                            && break_left(summary, dev, path, entry.ident.as_deref())
                    })
                })
            {
                continue;
            }
            if entry_paths.contains(path)
                && let Some(bytes) = files.get(path)
                && !looks_broken(path, bytes)
                && summary
                    .entries
                    .get(dev)
                    .and_then(|entries| entries.values().find(|entry| entry.path == *path))
                    .is_some_and(|entry| {
                        entry.ident.as_ref().is_some_and(|ident| {
                            sim_id_line(path, bytes)
                                .as_ref()
                                .is_some_and(|id| id.as_str() != ident)
                                && rewrite_left(summary, dev, path, ident)
                        })
                    })
            {
                continue;
            }
            if non_holder(summary, dev, path) {
                continue;
            }
            if rot.contains(path_key(summary, dev, path).as_str()) {
                continue;
            }
            if rot_pending(summary, dev, path, &rot) {
                continue;
            }
            if rot_file_pending(summary, dev, path, &rot) {
                continue;
            }
            if rot_ident_pending(summary, dev, path, &rot) {
                continue;
            }
            if frozen_pending(summary, dev, path) || frozen_entry_blocked(summary, keys, dev, path)
            {
                continue;
            }
            if left.is_none()
                && summary.deferrals.iter().any(|seen| {
                    seen.dev == dev
                        && seen.vanish == *path
                        && unknown_stays(summary, dev, &seen.unknown)
                })
            {
                continue;
            }
            if held_occupant(summary, dev, path) {
                continue;
            }
            if left
                .map(|bytes| file_key(summary, keys, dev, path, bytes))
                .into_iter()
                .chain(summary.remote.get(path).map(|(key, _)| key.clone()))
                .any(|key| locked_key_file(summary, keys, dev, &key))
            {
                continue;
            }
            if failed_parked(summary, dev, path)
                || r_key_parked(summary, dev, path)
                || rename_source_parked(summary, path)
                || locked_rename_source(summary, dev, path)
            {
                continue;
            }
            bad += 1;
            if first.is_empty() {
                first = redact(path);
            }
        }
        if bad > 0 {
            findings.push(Finding {
                check: "I2",
                detail: format!("d{dev} differs on {bad}, first {first}"),
            });
        }
    }
    findings
}

fn dir_fold_equal(
    files: &BTreeMap<String, Vec<u8>>,
    remote: &BTreeMap<String, (String, Vec<u8>)>,
    path: &str,
) -> bool {
    let left = files.get(path);
    let fold = crate::crypto::unicode::fold_path(path);
    for (other, (_, bytes)) in remote {
        if crate::crypto::unicode::fold_path(other) == fold && Some(bytes) == left {
            return true;
        }
    }
    if left.is_some() {
        return false;
    }
    files.iter().any(|(other, bytes)| {
        other != path
            && crate::crypto::unicode::fold_path(other) == fold
            && remote.get(path).map(|(_, held)| held) == Some(bytes)
    })
}

fn locked_rename_source(summary: &Summary, dev: usize, path: &str) -> bool {
    if !summary
        .live
        .get(dev)
        .is_some_and(|files| files.contains_key(path))
    {
        return false;
    }
    if summary.remote.contains_key(path) {
        return false;
    }
    if !summary
        .locked
        .get(dev)
        .is_some_and(|locked| locked.contains(path))
    {
        return false;
    }
    summary.batches.iter().any(|batch| {
        batch.dev == dev
            && batch.renames.iter().any(|(from, to)| {
                from == path
                    && summary.pending.get(dev).is_some_and(|pending| {
                        pending
                            .keys()
                            .any(|key| remote_path_for(summary, key) == Some(to.as_str()))
                    })
            })
    })
}

fn held_occupant(summary: &Summary, dev: usize, path: &str) -> bool {
    let files = summary.live.get(dev).cloned().unwrap_or_default();
    let fold = crate::crypto::unicode::fold_path(path);
    let entry_paths: BTreeSet<&str> = summary
        .entries
        .get(dev)
        .map(|entries| entries.values().map(|entry| entry.path.as_str()).collect())
        .unwrap_or_default();
    let mut group: Vec<String> = files
        .keys()
        .filter(|other| crate::crypto::unicode::fold_path(other) == fold)
        .cloned()
        .collect();
    group.sort();
    let held = group
        .iter()
        .find(|other| entry_paths.contains(other.as_str()));
    let winner = crate::paths::group_winner(&group, held.map(String::as_str));
    files.keys().any(|other| {
        other != path
            && crate::crypto::unicode::fold_path(other) == fold
            && (!crate::paths::path_ok(other)
                || looks_broken(other, files.get(other).expect("a file"))
                || (group.len() >= 2
                    && winner != Some(other.as_str())
                    && !looks_broken(other, files.get(other).expect("a file"))
                    && sim_id_line(other, files.get(other).expect("a file")).is_some()))
    })
}
