use super::*;

pub(super) fn check_i1(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut ever = BTreeSet::new();
    for act in &summary.acts {
        ever.extend(act.added.iter().copied());
    }
    for put in &summary.puts {
        ever.extend(put.markers.iter().copied());
    }
    let mut exempt = BTreeSet::new();
    for drop in &summary.drops {
        exempt.extend(drop.markers.iter().copied());
    }
    let mut live = BTreeSet::new();
    for (dev, files) in summary.live.iter().enumerate() {
        if !summary.joined.get(dev).copied().unwrap_or(true) {
            continue;
        }
        for bytes in files.values() {
            live.extend(markers_of(bytes));
        }
    }
    for (_, bytes) in summary.remote.values() {
        live.extend(markers_of(bytes));
    }
    let mut copies = BTreeSet::new();
    let mut kept = BTreeSet::new();
    for dev in 0..summary.live.len() {
        if !summary.joined.get(dev).copied().unwrap_or(true) {
            continue;
        }
        copies.extend(summary.copies.get(dev).cloned().unwrap_or_default());
        kept.extend(summary.kept.get(dev).cloned().unwrap_or_default());
    }
    let mut logged = BTreeSet::new();
    for version in &summary.log {
        logged.extend(version.markers.iter().copied());
    }
    let mut missing = 0;
    let mut kept_only = 0;
    for marker in &ever {
        if exempt.contains(marker) {
            continue;
        }
        let found = live.contains(marker) || copies.contains(marker) || kept.contains(marker);
        if !found {
            missing += 1;
        } else if !live.contains(marker)
            && !copies.contains(marker)
            && kept.contains(marker)
            && !logged.contains(marker)
        {
            kept_only += 1;
        }
    }
    if missing > 0 {
        findings.push(Finding {
            check: "I1",
            detail: format!("{missing} markers lost"),
        });
    }
    if kept_only > 0 {
        findings.push(Finding {
            check: "I1",
            detail: format!("{kept_only} markers only in kept, never logged"),
        });
    }
    findings
}

fn dropped_side_keys(summary: &Summary, batch: &BatchSeen, path: &str) -> BTreeSet<String> {
    let fold = crate::crypto::unicode::fold_path;
    let insensitive = dev_insensitive(summary, batch.dev);
    let meets = |a: &str, b: &str| a == b || (insensitive && fold(a) == fold(b));
    let mut paths: Vec<String> = vec![path.to_owned()];
    loop {
        let more: Vec<String> = batch
            .renames
            .iter()
            .filter(|(from, to)| {
                paths.iter().any(|at| meets(at, to)) && !paths.iter().any(|at| at == from)
            })
            .map(|(from, _)| from.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        paths.extend(more);
    }
    let held = |at: &str| paths.iter().any(|path| meets(path, at));
    let mut keys: BTreeSet<String> = BTreeSet::new();
    for (at, at_keys) in &batch.keys_at {
        if held(at) {
            keys.extend(at_keys.iter().cloned());
        }
    }
    for (at, (key, _, _)) in &batch.entries {
        if held(at) {
            keys.insert(key.clone());
        }
    }
    for (at, _, _, proof) in &batch.removes {
        if at == path {
            keys.insert(proof.clone());
        }
    }
    keys
}

fn id_put_back(summary: &Summary, batch: &BatchSeen, path: &str, id: Option<&str>) -> bool {
    let entry = batch.entries.get(path).or_else(|| {
        if !dev_insensitive(summary, batch.dev) {
            return None;
        }
        let mut matching = batch
            .entries
            .iter()
            .filter(|(at, _)| crate::plan::same_path(at, path, true));
        let (_, entry) = matching.next()?;
        matching.next().is_none().then_some(entry)
    });
    let Some((entry_key, _, _)) = entry else {
        return false;
    };
    batch.id_swaps.iter().any(|(at, from, to)| {
        at == path
            && id == Some(from.as_str())
            && !summary
                .log
                .iter()
                .any(|version| version.ident.as_deref() == Some(from.as_str()))
            && !summary.entries.iter().any(|entries| {
                entries
                    .values()
                    .any(|entry| entry.ident.as_deref() == Some(from.as_str()))
            })
            && summary.log.iter().any(|version| {
                version.key == *entry_key && version.ident.as_deref() == Some(to.as_str())
            })
    })
}

fn respelled_entry_version<'a>(
    summary: &'a Summary,
    batch: &BatchSeen,
    path: &str,
    keys: &BTreeSet<String>,
    id: Option<&str>,
) -> Option<&'a LogVersion> {
    let fold = crate::crypto::unicode::fold_path(path);
    let mut twins = batch
        .entries
        .iter()
        .filter(|(at, _)| crate::crypto::unicode::fold_path(at) == fold);
    let (Some((_, (key, stamp_c, stamp_d))), None) = (twins.next(), twins.next()) else {
        return None;
    };
    summary
        .log
        .iter()
        .find(|version| {
            version.key == *key && version.stamp_c == *stamp_c && version.stamp_d == *stamp_d
        })
        .filter(|version| {
            keys.contains(&version.key) || id.is_some_and(|id| version.ident.as_deref() == Some(id))
        })
}

pub(super) fn check_i1c(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for batch in &summary.batches {
        for (path, hash, _, id) in &batch.dropped {
            let base_version = batch.entries.get(path).and_then(|(key, stamp_c, stamp_d)| {
                summary.log.iter().find(|version| {
                    version.key == *key
                        && version.stamp_c == *stamp_c
                        && version.stamp_d == *stamp_d
                })
            });
            let base = base_version.and_then(|version| version.blake3);
            let keys = dropped_side_keys(summary, batch, path);
            let same_key = summary.log.iter().any(|version| {
                version.blake3 == Some(*hash)
                    && (keys.contains(&version.key)
                        || (id.is_some() && version.ident.as_ref() == id.as_ref()))
            });
            if base == Some(*hash) || same_key {
                continue;
            }
            if id_put_back(summary, batch, path, id.as_deref()) {
                continue;
            }
            let base_version = base_version
                .or_else(|| respelled_entry_version(summary, batch, path, &keys, id.as_deref()));
            if base_version.is_some_and(|base| {
                log_version_has_bytes_up_to_eol(base, *hash, batch.eol_forms.get(hash))
            }) {
                continue;
            }
            let copied = summary.batches.iter().any(|earlier| {
                earlier.dev == batch.dev
                    && (earlier.op, earlier.at) <= (batch.op, batch.at)
                    && earlier.copied.contains(hash)
            });
            if !copied {
                bad += 1;
            }
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "I1c",
            detail: format!("{bad} local sides dropped without a conflict copy"),
        });
    }
    findings
}

pub(super) fn check_i1b(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    for drop in &summary.drops {
        for dev in 0..summary.live.len() {
            if dev == drop.dev {
                continue;
            }
            if !summary.joined.get(dev).copied().unwrap_or(true) {
                continue;
            }
            let mut received = BTreeSet::new();
            for snap in summary.snapshots.iter().skip(drop.op) {
                if let Some(files) = snap.get(dev) {
                    received.extend(files.intersection(&drop.markers).copied());
                }
            }
            if received.is_empty() {
                continue;
            }
            let live_now: BTreeSet<Marker> = summary
                .live
                .get(dev)
                .map(|files| {
                    let mut out = BTreeSet::new();
                    for bytes in files.values() {
                        out.extend(markers_of(bytes));
                    }
                    out
                })
                .unwrap_or_default();
            let held: BTreeSet<Marker> = summary
                .checkpoints
                .get(dev)
                .cloned()
                .unwrap_or_default()
                .union(&summary.kept.get(dev).cloned().unwrap_or_default())
                .copied()
                .collect();
            let own_dropped: BTreeSet<Marker> = summary
                .drops
                .iter()
                .filter(|own| own.dev == dev && own.op > drop.op)
                .flat_map(|own| own.markers.iter().copied())
                .collect();
            let mut missing = 0;
            for marker in &received {
                if own_dropped.contains(marker) {
                    continue;
                }
                if !live_now.contains(marker) && !held.contains(marker) {
                    missing += 1;
                }
            }
            if missing > 0 {
                findings.push(Finding {
                    check: "I1b",
                    detail: format!("d{dev} dropped {missing} without checkpoint or kept"),
                });
            }
        }
    }
    findings
}
