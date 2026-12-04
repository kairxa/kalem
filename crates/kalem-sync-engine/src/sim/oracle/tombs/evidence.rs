use super::*;

pub(super) fn held_other_version(
    summary: &Summary,
    tomb: &LogVersion,
    path: &str,
    op: usize,
) -> bool {
    summary
        .hash_snaps
        .get(op)
        .and_then(|snap| snap.get(tomb.dev as usize))
        .and_then(|files| files.get(path))
        .is_some_and(|hash| {
            summary.log.iter().any(|version| {
                !version.tomb
                    && version.key != tomb.key
                    && version.seq < tomb.seq
                    && version.blake3 == Some(*hash)
            })
        })
}

pub(super) fn copied_after_act(
    summary: &Summary,
    tomb: &LogVersion,
    act: &WriterAct,
    replaced: &BTreeSet<Marker>,
) -> bool {
    let dev = tomb.dev as usize;
    let insensitive = dev_insensitive(summary, dev);
    let same = |a: &str, b: &str| {
        a == b
            || (insensitive
                && crate::crypto::unicode::fold_path(a) == crate::crypto::unicode::fold_path(b))
    };
    let standing = summary
        .copies
        .get(dev)
        .is_some_and(|copies| replaced.is_subset(copies));
    standing
        && summary.batches.iter().any(|batch| {
            batch.dev == dev
                && act.op <= batch.op
                && batch.copies.iter().any(|(original, kept)| {
                    replaced.is_subset(kept)
                        && (same(original, &act.path)
                            || summary.batches.iter().any(|dodge| {
                                dodge.dev == dev
                                    && act.op <= dodge.op
                                    && dodge.op <= batch.op
                                    && dodge.renames.iter().any(|(from, to)| {
                                        same(from, &act.path) && same(to, original)
                                    })
                            }))
                })
        })
}

pub(super) fn adopted_and_created(
    summary: &Summary,
    tomb: &LogVersion,
    replaced: &BTreeSet<Marker>,
) -> bool {
    let Some(bytes) = summary
        .log
        .iter()
        .find(|version| {
            !version.tomb
                && version.key == tomb.key
                && tomb.base.as_ref() == Some(&(version.stamp_c, version.stamp_d.clone()))
        })
        .and_then(|version| version.blake3)
    else {
        return false;
    };
    let dev = tomb.dev as usize;
    let fold = crate::crypto::unicode::fold_path(&tomb.path);
    summary.adoptions.iter().any(|adoption| {
        adoption.dev == dev
            && adoption.before == bytes
            && crate::crypto::unicode::fold_path(&adoption.path) == fold
            && summary.puts.iter().any(|put| {
                put.dev as u8 == tomb.dev
                    && put.stored
                    && !put.tomb
                    && put.base.is_none()
                    && put.key != tomb.key
                    && adoption.op <= put.op
                    && replaced.is_subset(&put.markers)
                    && (put.path == adoption.path
                        || summary.batches.iter().any(|batch| {
                            batch.dev == dev
                                && adoption.op <= batch.op
                                && batch.op <= put.op
                                && batch
                                    .renames
                                    .iter()
                                    .any(|(from, to)| *from == adoption.path && *to == put.path)
                        }))
            })
    })
}

pub(super) fn dodge_chain(
    summary: &Summary,
    dev: usize,
    start: &str,
    from_op: usize,
    to_op: usize,
) -> Vec<String> {
    let mut at = start.to_owned();
    let mut ends = Vec::new();
    for batch in summary
        .batches
        .iter()
        .filter(|batch| batch.dev == dev && from_op <= batch.op && batch.op <= to_op)
    {
        for (from, to) in &batch.renames {
            if *from == at {
                at.clone_from(to);
                ends.push(to.clone());
            }
        }
    }
    ends
}

pub(super) fn pushed_as_target(
    summary: &Summary,
    tomb: &LogVersion,
    moved: &WriterAct,
    replaced: &BTreeSet<Marker>,
) -> bool {
    let dev = tomb.dev as usize;
    let insensitive = dev_insensitive(summary, dev);
    let Some(stood) = summary
        .hash_snaps
        .get(moved.op)
        .and_then(|snap| snap.get(dev))
        .and_then(|files| files.get(&moved.path))
    else {
        return false;
    };
    summary
        .log
        .iter()
        .filter(|version| {
            !version.tomb
                && version.key != tomb.key
                && version.seq < tomb.seq
                && version.blake3 == Some(*stood)
        })
        .any(|target| {
            summary.puts.iter().any(|put| {
                put.dev == dev
                    && put.stored
                    && !put.tomb
                    && put.key == target.key
                    && moved.op <= put.op
                    && replaced.is_subset(&put.markers)
                    && (put.path == moved.path
                        || (insensitive
                            && crate::crypto::unicode::fold_path(&put.path)
                                == crate::crypto::unicode::fold_path(&moved.path)))
            })
        })
}

pub(super) fn moved_off_base(summary: &Summary, tomb: &LogVersion, act: &WriterAct) -> bool {
    let replaced = summary
        .log
        .iter()
        .find(|replaced| {
            !replaced.tomb
                && replaced.key == tomb.key
                && tomb.base.as_ref() == Some(&(replaced.stamp_c, replaced.stamp_d.clone()))
        })
        .and_then(|replaced| replaced.blake3);
    let moved = act.from.as_deref().and_then(|from| {
        summary
            .hash_snaps
            .get(act.op)
            .and_then(|snap| snap.get(tomb.dev as usize))
            .and_then(|files| files.get(from))
    });
    match (replaced, moved) {
        (Some(replaced), Some(moved)) => replaced != *moved,
        _ => false,
    }
}

pub(super) fn held_tomb_bytes(summary: &Summary, tomb: &LogVersion, path: &str, op: usize) -> bool {
    crate::crypto::unicode::fold_path(path) == crate::crypto::unicode::fold_path(&tomb.path)
        && held_key_version(summary, tomb, path, op)
}

pub(super) fn adopted_after_move(
    summary: &Summary,
    tomb: &LogVersion,
    moved: &WriterAct,
    replaced: &BTreeSet<Marker>,
) -> bool {
    summary.puts.iter().any(|put| {
        put.dev as u8 == tomb.dev
            && put.stored
            && !put.tomb
            && put.base.is_none()
            && put.key != tomb.key
            && moved.op < put.op
            && replaced.is_subset(&put.markers)
            && (put.path == moved.path
                || summary.batches.iter().any(|batch| {
                    batch.dev as u8 == tomb.dev
                        && moved.op <= batch.op
                        && batch.op <= put.op
                        && batch
                            .renames
                            .iter()
                            .any(|(from, to)| *from == moved.path && *to == put.path)
                }))
    })
}

pub(super) fn joined_with_copy(
    summary: &Summary,
    tomb: &LogVersion,
    act: &WriterAct,
    replaced: &BTreeSet<Marker>,
) -> bool {
    let dev = tomb.dev as usize;
    let standing = summary
        .copies
        .get(dev)
        .is_some_and(|copies| replaced.is_subset(copies));
    standing
        && summary.batches.iter().any(|batch| {
            batch.dev == dev
                && act.op <= batch.op
                && batch.op <= tomb.op
                && batch.copies.iter().any(|(original, kept)| {
                    replaced.is_subset(kept)
                        && (*original == act.path
                            || summary.batches.iter().any(|dodge| {
                                dodge.dev == dev
                                    && act.op <= dodge.op
                                    && dodge.op <= batch.op
                                    && dodge
                                        .renames
                                        .iter()
                                        .any(|(from, to)| *from == act.path && to == original)
                            }))
                })
        })
}

pub(super) fn placed_into_scope(summary: &Summary, tomb: &LogVersion) -> bool {
    let folded = crate::crypto::unicode::fold_path(&tomb.path);
    !sim_scope(&tomb.path)
        && summary.batches.iter().any(|batch| {
            batch.dev as u8 == tomb.dev
                && batch.op <= tomb.op
                && batch
                    .renames
                    .iter()
                    .map(|(_, to)| to)
                    .chain(batch.writes.iter().map(|(path, _, _)| path))
                    .any(|path| {
                        sim_scope(path) && crate::crypto::unicode::fold_path(path) == folded
                    })
        })
}

pub(super) fn placement_under_tomb(summary: &Summary, tomb: &LogVersion) -> Option<String> {
    let (r, s) = peer_version_under_tomb(summary, tomb)?;
    (s.blake3 == r.blake3 && s.path != r.path).then(|| s.path.clone())
}

pub(super) fn eol_respell_under_tomb(summary: &Summary, tomb: &LogVersion) -> Option<String> {
    let (r, s) = peer_version_under_tomb(summary, tomb)?;
    let fold = crate::crypto::unicode::fold_path;
    let forms_hold = |of: &LogVersion, other: &LogVersion| {
        of.eol_forms
            .zip(other.blake3)
            .is_some_and(|(forms, hash)| forms.contains(&hash))
    };
    (s.path != r.path && fold(&s.path) == fold(&r.path) && (forms_hold(s, r) || forms_hold(r, s)))
        .then(|| s.path.clone())
}

fn peer_version_under_tomb<'a>(
    summary: &'a Summary,
    tomb: &LogVersion,
) -> Option<(&'a LogVersion, &'a LogVersion)> {
    let (stamp_c, stamp_d) = tomb.base.as_ref()?;
    let r = summary.log.iter().find(|version| {
        version.key == tomb.key && version.stamp_c == *stamp_c && version.stamp_d == *stamp_d
    })?;
    if r.tomb || r.path != tomb.path || r.dev == tomb.dev || r.blake3.is_none() {
        return None;
    }
    let (s_c, s_d) = r.base.as_ref()?;
    let s = summary.log.iter().find(|version| {
        version.key == tomb.key && version.stamp_c == *s_c && version.stamp_d == *s_d
    })?;
    (!s.tomb).then_some((r, s))
}

pub(super) fn moved_from_tomb(
    summary: &Summary,
    tomb: &LogVersion,
    s_path: Option<&str>,
    act: &WriterAct,
) -> bool {
    let linked = act.ident == tomb.ident;
    act.from.as_deref().is_some_and(|from| {
        tomb_path_meets(summary, tomb, from, linked)
            || (linked
                && s_path.is_some_and(|s_path| {
                    let mut under = tomb.clone();
                    under.path = s_path.to_owned();
                    tomb_path_meets(summary, &under, from, true)
                }))
    })
}

pub(super) fn delete_confirmed(summary: &Summary, act: &WriterAct, tomb_op: usize) -> bool {
    let scans: Vec<&ScanSeen> = summary
        .scans
        .iter()
        .filter(|scan| scan.dev == act.dev)
        .collect();
    scans.windows(2).any(|pair| {
        pair[0].complete
            && pair[1].complete
            && !pair[0].files.contains(&act.path)
            && !pair[1].files.contains(&act.path)
            && act.op <= pair[0].op
            && pair[1].op <= tomb_op
    })
}
