use super::*;

fn p1_displaced(prev: &LogVersion, next: &LogVersion) -> bool {
    if !stamp_less(
        (prev.stamp_c, prev.stamp_d.as_str()),
        (next.stamp_c, next.stamp_d.as_str()),
    ) {
        return true;
    }
    match &next.base {
        None => false,
        Some((base_c, base_d)) => {
            if stamp_less(
                (prev.stamp_c, prev.stamp_d.as_str()),
                (*base_c, base_d.as_str()),
            ) {
                return false;
            }
            !prev.markers.is_subset(&next.markers)
        }
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 172 lines"
)]
fn p1_excused(summary: &Summary, prev: &LogVersion, next: &LogVersion) -> bool {
    let acted = writer_op_unadopted(
        summary,
        WriterOpWindow {
            dev: next.dev,
            key: &prev.key,
            prev_path: &prev.path,
            prev_markers: &prev.markers,
            prev_op: prev.op,
            prev_blake: prev.blake3,
            next_path: &next.path,
            next_op: next.op,
            next_blake: next.blake3,
        },
    );
    let mut copied: BTreeSet<Marker> = summary
        .batches
        .iter()
        .filter(|batch| batch.dev == next.dev as usize && batch.op <= next.op)
        .flat_map(|batch| {
            batch
                .copies
                .iter()
                .flat_map(|(_, markers)| markers.iter().copied())
        })
        .collect();
    copied.extend(
        summary
            .kept
            .get(next.dev as usize)
            .cloned()
            .unwrap_or_default(),
    );
    let kept_markers = prev.markers.difference(&copied).next().is_none();
    let full_copy = kept_markers
        && next
            .base
            .as_ref()
            .is_some_and(|(base_c, base_d)| *base_c == prev.stamp_c && *base_d == prev.stamp_d);
    let r_added_nothing = acted
        && prev.blake3.is_some()
        && summary
            .batches
            .iter()
            .filter(|batch| batch.dev == next.dev as usize && batch.op < next.op)
            .max_by_key(|batch| batch.op)
            .and_then(|batch| {
                batch.entries.values().find_map(|(key, stamp_c, stamp_d)| {
                    (key == &next.key).then_some((stamp_c, stamp_d))
                })
            })
            .and_then(|(stamp_c, stamp_d)| {
                summary.log.iter().find(|version| {
                    version.key == next.key
                        && version.stamp_c == *stamp_c
                        && version.stamp_d == *stamp_d
                })
            })
            .is_some_and(|base| base.blake3 == prev.blake3);
    let exempted = summary.drops.iter().any(|drop| {
        drop.dev as u8 == next.dev && drop.op <= next.op && !drop.markers.is_disjoint(&prev.markers)
    });
    let crashed = summary.crashes.iter().any(|crash| {
        crash.dev as u8 == next.dev
            && crash.op > prev.op
            && crash.op <= next.op
            && summary.puts.iter().any(|put| {
                put.dev as u8 == next.dev
                    && put.lost
                    && !put.tomb
                    && !put.blob
                    && !put.unopenable
                    && put.key == next.key
                    && put.op > prev.op
                    && put.op <= crash.op
                    && descends(
                        prev.stamp_c,
                        &prev.stamp_d,
                        &prev.base,
                        put.stamp_c,
                        &put.stamp_d,
                    )
            })
    });
    let paired = summary.answers.iter().any(|answer| {
        answer.dev == next.dev as usize
            && answer.op == next.op
            && answer.ask == AskKind::FirstSync
            && answer.choice == crate::engine::Choice::UseThis
            && (answer.keys.is_empty() || answer.keys.contains(&next.key))
    });
    let dropped: BTreeSet<Marker> = prev.markers.difference(&next.markers).copied().collect();
    let moved_recreate = !dropped.is_empty()
        && next
            .base
            .as_ref()
            .is_some_and(|(base_c, base_d)| *base_c == prev.stamp_c && *base_d == prev.stamp_d)
        && summary.acts.iter().any(|moved| {
            !moved.kalem
                && moved.renamed
                && moved.dev as u8 == next.dev
                && moved.from.as_deref() == Some(prev.path.as_str())
                && moved.key.as_deref().is_some_and(|key| key != next.key)
                && summary.acts.iter().any(|fresh| {
                    fresh.dev as u8 == next.dev
                        && !fresh.deleted
                        && fresh.path == prev.path
                        && moved.op < fresh.op
                        && fresh.op <= next.op
                        && fresh.key.as_deref() == Some(next.key.as_str())
                })
                && summary
                    .live
                    .get(next.dev as usize)
                    .and_then(|files| files.get(&moved.path))
                    .is_some_and(|bytes| {
                        let held = markers_of(bytes);
                        dropped.iter().all(|marker| held.contains(marker))
                    })
        });
    let switched = !dropped.is_empty()
        && summary.crashes.iter().any(|crash| {
            crash.dev == next.dev as usize && prev.op < crash.op && crash.op <= next.op
        })
        && summary.acts.iter().any(|fork| {
            fork.dev as u8 == next.dev
                && !fork.deleted
                && fork.path == next.path
                && fork.key.as_deref() == Some(next.key.as_str())
                && prev.op < fork.op
                && fork.op <= next.op
        })
        && next
            .base
            .as_ref()
            .is_some_and(|(base_c, base_d)| *base_c == prev.stamp_c && *base_d == prev.stamp_d)
        && !summary
            .log
            .iter()
            .any(|version| version.key == next.key && prev.op < version.op && version.op < next.op)
        && summary
            .snapshots
            .get(next.op)
            .and_then(|snaps| snaps.get(next.dev as usize))
            .is_some_and(|live| dropped.iter().all(|marker| live.contains(marker)));
    let reided = !dropped.is_empty()
        && summary.batches.iter().any(|batch| {
            batch.dev == next.dev as usize
                && batch.op <= next.op
                && batch
                    .writes
                    .iter()
                    .any(|(path, hash, _)| path == &prev.path && Some(*hash) == prev.blake3)
        })
        && summary.puts.iter().any(|put| {
            put.dev == next.dev as usize
                && !put.tomb
                && put.stored
                && put.base.is_none()
                && put.key != next.key
                && put.path == prev.path
                && put.op <= next.op
                && dropped.is_subset(&put.markers)
        });
    (acted && kept_markers)
        || full_copy
        || r_added_nothing
        || exempted
        || crashed
        || paired
        || moved_recreate
        || switched
        || reided
}

fn p1_kept_elsewhere(summary: &Summary, prev: &LogVersion, next: &LogVersion) -> bool {
    let displaced: Vec<&Marker> = prev.markers.difference(&next.markers).collect();
    !displaced.is_empty()
        && displaced.iter().all(|marker| {
            summary
                .remote
                .values()
                .any(|(key, bytes)| key != &prev.key && markers_of(bytes).contains(*marker))
        })
}

pub(super) fn check_p1(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut by_key: BTreeMap<&str, Vec<&LogVersion>> = BTreeMap::new();
    for version in &summary.log {
        if !version.tomb {
            by_key
                .entry(version.key.as_str())
                .or_default()
                .push(version);
        }
    }
    let mut bad = 0;
    let mut kept = 0;
    for chain in by_key.values() {
        for at in 1..chain.len() {
            let next = chain[at];
            let Some(prev) = standing_predecessor(summary, chain, at) else {
                continue;
            };
            if p1_displaced(prev, next) && !p1_excused(summary, prev, next) {
                if p1_kept_elsewhere(summary, prev, next) {
                    kept += 1;
                } else {
                    bad += 1;
                }
            }
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "P1",
            detail: format!("{bad} displacements without cause"),
        });
    }
    if kept > 0 {
        findings.push(Finding {
            check: "P1-kept",
            detail: format!("{kept} displacements kept in another key"),
        });
    }
    findings
}

pub(super) fn check_p2(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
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
    let mut exempt = BTreeSet::new();
    for drop in &summary.drops {
        exempt.extend(drop.markers.iter().copied());
    }
    let mut displaced = BTreeSet::new();
    let mut by_key: BTreeMap<&str, Vec<&LogVersion>> = BTreeMap::new();
    for version in &summary.log {
        if !version.tomb {
            by_key
                .entry(version.key.as_str())
                .or_default()
                .push(version);
        }
    }
    for chain in by_key.values() {
        for pair in chain.windows(2) {
            let (prev, next) = (pair[0], pair[1]);
            if p1_displaced(prev, next) && p1_excused(summary, prev, next) {
                displaced.extend(prev.markers.iter().copied());
            }
        }
    }
    let mut clashed: BTreeMap<usize, BTreeSet<Marker>> = BTreeMap::new();
    for batch in &summary.batches {
        for (path, markers) in &batch.copies {
            let clash = summary.puts.iter().any(|put| {
                !put.stored
                    && !put.blob
                    && put.dev == batch.dev
                    && put.path == *path
                    && put.op <= batch.op
            });
            if clash {
                clashed
                    .entry(batch.dev)
                    .or_default()
                    .extend(markers.iter().copied());
            }
        }
    }
    let mut bad = 0;
    for dev in 0..summary.live.len() {
        if !summary.joined.get(dev).copied().unwrap_or(true) {
            continue;
        }
        let held: BTreeSet<Marker> = summary
            .copies
            .get(dev)
            .cloned()
            .unwrap_or_default()
            .union(&summary.kept.get(dev).cloned().unwrap_or_default())
            .copied()
            .collect();
        for marker in held.difference(&live) {
            if exempt.contains(marker)
                || displaced.contains(marker)
                || clashed.get(&dev).is_some_and(|set| set.contains(marker))
            {
                continue;
            }
            let answered = summary.answers.iter().any(|answer| {
                answer.dev == dev
                    && matches!(
                        answer.choice,
                        crate::engine::Choice::KeepBoth | crate::engine::Choice::KeepThem
                    )
                    && summary
                        .snapshots
                        .get(answer.op)
                        .and_then(|snap| snap.get(dev))
                        .is_some_and(|snap| snap.contains(marker))
            });
            if answered {
                continue;
            }
            let paired = summary.batches.iter().any(|batch| {
                batch.dev == dev
                    && batch.copies.iter().any(|(original, markers)| {
                        markers.contains(marker) && batch_covers(batch, original)
                    })
            });
            if paired {
                continue;
            }
            let k2 = summary.batches.iter().any(|batch| {
                batch.dev == dev
                    && batch
                        .copies
                        .iter()
                        .any(|(_, markers)| markers.contains(marker))
                    && summary.puts.iter().any(|put| {
                        put.dev == dev
                            && put.lost
                            && !put.blob
                            && put.markers.contains(marker)
                            && summary.crashes.iter().any(|crash| {
                                crash.dev == dev && crash.op > put.op && crash.op <= batch.op
                            })
                    })
            });
            if k2 {
                continue;
            }
            bad += 1;
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "P2",
            detail: format!("{bad} copied markers without cause"),
        });
    }
    findings
}

fn batch_covers(batch: &BatchSeen, original: &str) -> bool {
    let mut targets = BTreeSet::from([original.to_owned()]);
    for _ in 0..batch.renames.len() + 1 {
        let mut grown = false;
        for (from, to) in &batch.renames {
            if targets.contains(from) && targets.insert(to.clone()) {
                grown = true;
            }
        }
        if !grown {
            break;
        }
    }
    batch
        .writes
        .iter()
        .any(|(path, _, _)| targets.contains(path))
        || batch
            .removes
            .iter()
            .any(|(path, _, _, _)| targets.contains(path))
}
