use super::*;

pub(super) fn dirsplit_fold_intermediate(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    r_path: &str,
) -> bool {
    if from == to || to == r_path {
        return false;
    }
    let fold = crate::crypto::unicode::fold_path(to);
    if crate::crypto::unicode::fold_path(from) != fold
        || crate::crypto::unicode::fold_path(r_path) != fold
    {
        return false;
    }
    let (Some((from_dir, _)), Some((to_dir, to_name)), Some((r_dir, r_name))) = (
        from.rsplit_once('/'),
        to.rsplit_once('/'),
        r_path.rsplit_once('/'),
    ) else {
        return false;
    };
    if from_dir != to_dir || to_name != r_name || to_dir == r_dir {
        return false;
    }
    let Some(seen) = summary.dirsplit_first.get(batch.dev) else {
        return false;
    };
    let to_segs: Vec<&str> = to_dir.split('/').collect();
    let r_segs: Vec<&str> = r_dir.split('/').collect();
    if to_segs.len() != r_segs.len() {
        return false;
    }
    let mut prefix = String::new();
    let mut diff_seen = false;
    for (i, (to_seg, r_seg)) in to_segs.iter().zip(r_segs.iter()).enumerate() {
        if i > 0 {
            prefix.push('/');
        }
        prefix.push_str(to_seg);
        if to_seg != r_seg {
            diff_seen = true;
            let dir = crate::crypto::unicode::fold_path(&prefix);
            let in_grace = seen
                .get(&dir)
                .is_some_and(|t0| batch.at >= *t0 && batch.at < t0.saturating_add(60_000));
            if !in_grace {
                return false;
            }
        }
    }
    diff_seen
}

pub(super) fn same_fold_intermediate_carry(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
    sources: &[(&String, Option<(u64, &String)>)],
) -> bool {
    if crate::crypto::unicode::fold_path(from) != crate::crypto::unicode::fold_path(to) {
        return false;
    }
    if key_paths.values().any(|path| *path == to) {
        return false;
    }
    summary.log.iter().any(|version| {
        if version.tomb
            || version.op != batch.op
            || version.at != batch.at
            || !(version.path == from
                || dirsplit_fold_intermediate(summary, batch, from, to, &version.path))
            || !sources
                .iter()
                .any(|(key, _)| key.as_str() == version.key.as_str())
        {
            return false;
        }
        let Some(hash) = version.blake3 else {
            return false;
        };
        if !batch
            .writes
            .iter()
            .any(|(path, written, _)| path == to && *written == hash)
        {
            return false;
        }
        if key_paths.get(version.key.as_str()) == Some(&to) {
            return false;
        }
        let Some(final_path) = summary
            .log
            .iter()
            .rfind(|later| later.key == version.key)
            .filter(|final_version| !final_version.tomb)
            .map(|final_version| final_version.path.as_str())
        else {
            return false;
        };
        if summary
            .remote
            .get(final_path)
            .is_none_or(|(key, _)| key != &version.key)
        {
            return false;
        }
        summary.live.iter().enumerate().all(|(dev, files)| {
            !summary.joined.get(dev).copied().unwrap_or(true) || files.contains_key(final_path)
        })
    })
}

pub(super) fn masked_source_follow(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    let Some(mask) = summary
        .acts
        .iter()
        .rfind(|act| act.dev == batch.dev && act.op <= batch.op && act.path == from)
    else {
        return false;
    };
    if mask.kalem || !mask.renamed || mask.from.is_none() {
        return false;
    }
    let Some(mask_key) = mask.key.as_deref() else {
        return false;
    };
    let Some(masked) = summary
        .acts
        .iter()
        .rfind(|act| act.dev == batch.dev && act.op < mask.op && act.path == from)
    else {
        return false;
    };
    if !masked.kalem {
        return false;
    }
    let Some(key) = masked.key.as_deref() else {
        return false;
    };
    if mask_key == key {
        return false;
    }
    let written = summary.batches.iter().any(|other| {
        other.dev == batch.dev
            && other.op > mask.op
            && (other.op, other.at) < (batch.op, batch.at)
            && other.writes.iter().any(|(path, _, _)| path == from)
    });
    if written {
        return false;
    }
    let moved_away = summary.acts.iter().any(|act| {
        act.dev == batch.dev
            && act.kalem
            && act.op > mask.op
            && act.op <= batch.op
            && act.from.as_deref() == Some(from)
    });
    if moved_away {
        return false;
    }
    let pushed_mask = summary
        .puts
        .iter()
        .any(|put| put.key == mask_key && (put.stored || put.lost));
    if pushed_mask {
        return false;
    }
    if !move_to_r_path(summary, batch, key, key_stamp(batch, key), to, key_paths) {
        return false;
    }
    let Some((source_hash, source_id)) = batch.sources.get(from) else {
        return false;
    };
    let Some(final_version) = summary.log.iter().rfind(|version| version.key == key) else {
        return false;
    };
    if final_version.tomb
        || final_version.path != to
        || final_version.dev as usize != batch.dev
        || final_version.blake3 != Some(*source_hash)
    {
        return false;
    }
    if mask.ident == final_version.ident {
        return false;
    }
    let mask_hash = summary
        .hash_snaps
        .get(mask.op + 1)
        .and_then(|snap| snap.get(batch.dev))
        .and_then(|files| files.get(from));
    let Some(mask_hash) = mask_hash else {
        return false;
    };
    if source_hash != mask_hash {
        let adopted = summary.adoptions.iter().any(|adoption| {
            adoption.dev == batch.dev
                && adoption.path == from
                && adoption.op > mask.op
                && adoption.op <= batch.op
                && adoption.before == *mask_hash
        });
        if !adopted || source_id.as_ref() != final_version.ident.as_ref() {
            return false;
        }
    }
    let Some((base_c, base_d)) = final_version.base.as_ref() else {
        return false;
    };
    let Some(previous) = summary.log.iter().find(|version| {
        version.key == key && version.stamp_c == *base_c && version.stamp_d == *base_d
    }) else {
        return false;
    };
    summary.drops.iter().any(|drop| {
        drop.dev == batch.dev
            && drop.op == mask.op
            && drop.cause == DropCause::Delete
            && previous.markers.is_subset(&drop.markers)
    })
}

pub(super) fn shadowed_live_applies(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
    sources: &[(&String, Option<(u64, &String)>)],
) -> bool {
    let Some(at) = batch.keys_at.get(from) else {
        return false;
    };
    let Some((source_hash, source_id)) = batch.sources.get(from) else {
        return false;
    };
    at.iter().any(|key| {
        if sources.iter().any(|(tried, _)| *tried == key) {
            return false;
        }
        let latest = summary
            .log
            .iter()
            .rfind(|version| version.key == *key && version.op <= batch.op);
        let Some(latest) = latest else {
            return false;
        };
        if latest.tomb {
            return false;
        }
        if key_paths.get(key.as_str()) != Some(&to) {
            return false;
        }
        if !(latest.op == batch.op && latest.dev as usize != batch.dev) {
            return false;
        }
        let stamp_ok = match batch.stamps.get(key.as_str()) {
            None => true,
            Some((counter, device)) => latest.stamp_c != *counter || latest.stamp_d != *device,
        } || grace_settled(summary, batch, to);
        if !stamp_ok {
            return false;
        }
        source_id.as_ref().is_some_and(|id| {
            summary.log.iter().any(|version| {
                version.key == *key
                    && version.op <= batch.op
                    && version.ident.as_deref() == Some(id.as_str())
            })
        }) || summary.log.iter().any(|version| {
            version.key == *key
                && version.op <= batch.op
                && !version.tomb
                && version.blake3.as_ref() == Some(source_hash)
        })
    })
}

pub(super) fn splits_prefix<'a>(paths: impl Iterator<Item = &'a &'a str>, path: &str) -> bool {
    let paths: Vec<&str> = paths.copied().collect();
    let mut segments: Vec<&str> = path.split('/').collect();
    segments.pop();
    (1..=segments.len()).any(|depth| {
        let fold = crate::crypto::unicode::fold_path(&segments[..depth].join("/"));
        let spellings: BTreeSet<String> = paths
            .iter()
            .filter_map(|live| {
                let parts: Vec<&str> = live.split('/').collect();
                (parts.len() > depth)
                    .then(|| parts[..depth].join("/"))
                    .filter(|prefix| crate::crypto::unicode::fold_path(prefix) == fold)
            })
            .collect();
        spellings.len() > 1
    })
}

pub(super) fn placed_new_file(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    summary.acts.iter().any(|act| {
        act.dev == batch.dev
            && act.op <= batch.op
            && act.path == *from
            && !act.deleted
            && act.key.as_ref().is_some_and(|key| {
                summary
                    .log
                    .iter()
                    .find(|version| version.key == *key && version.op <= act.op)
                    .is_none()
                    && tenant_holds(summary, batch, from, key, key_paths)
            })
    }) && grace_settled(summary, batch, from)
}

pub(super) fn dodge_first_claim(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    summary.puts.iter().any(|put| {
        put.dev == batch.dev
            && put.path.as_str() == to
            && put.op >= batch.op
            && put.stored
            && !put.tomb
            && !put.blob
            && !put.unopenable
            && !summary
                .acts
                .iter()
                .any(|act| act.op <= batch.op && act.key.as_ref() == Some(&put.key) && act.kalem)
            && !summary
                .log
                .iter()
                .any(|version| version.key == put.key && version.op < batch.op)
            && tenant_holds(summary, batch, from, &put.key, key_paths)
    })
}

pub(super) fn first_sync_takes_vault_path(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    if !summary.answers.iter().any(|answer| {
        answer.dev == batch.dev
            && answer.op <= batch.op
            && answer.ask == AskKind::FirstSync
            && matches!(
                answer.choice,
                crate::engine::Choice::KeepBoth | crate::engine::Choice::UseSynced
            )
    }) {
        return false;
    }
    if !batch.writes.iter().any(|(path, _, _)| path == to) {
        return false;
    }
    let from_fold = crate::crypto::unicode::fold_path(from);
    summary.acts.iter().any(|act| {
        act.dev == batch.dev
            && act.op <= batch.op
            && act.key.as_ref().is_some_and(|key| {
                key_paths.get(key.as_str()) == Some(&to)
                    && act.path.as_str() != to
                    && crate::crypto::unicode::fold_path(&act.path) == from_fold
            })
    })
}

pub(super) fn dodge_race_claim(summary: &Summary, batch: &BatchSeen, from: &str, to: &str) -> bool {
    if !dash_sibling(to) {
        return false;
    }
    let chained = summary.batches.iter().any(|later| {
        later.dev == batch.dev
            && (later.op > batch.op || (later.op == batch.op && later.at > batch.at))
            && later
                .renames
                .iter()
                .any(|(next_from, _)| next_from.as_str() == to)
    });
    if chained {
        return false;
    }
    let Some(put) = summary.puts.iter().find(|put| {
        put.dev == batch.dev
            && put.path.as_str() == to
            && put.op >= batch.op
            && put.stored
            && !put.tomb
            && !put.blob
            && !put.unopenable
    }) else {
        return false;
    };
    if batch
        .entries
        .get(from)
        .is_some_and(|(key, _, _)| key != &put.key)
    {
        return false;
    }
    let fold = crate::crypto::unicode::fold_path(to);
    !summary.log.iter().any(|version| {
        !version.tomb
            && version.op < batch.op
            && crate::crypto::unicode::fold_path(&version.path) == fold
    })
}

pub(super) fn dodge_reid_chain(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    if !dash_sibling(to) {
        return false;
    }
    let sourced =
        batch_entry_for(batch, from).is_some() || rename_source_key(summary, batch, from).is_some();
    if !sourced {
        return false;
    }
    summary.batches.iter().any(|later| {
        later.dev == batch.dev
            && (later.op > batch.op || (later.op == batch.op && later.at > batch.at))
            && summary.puts.iter().any(|put| {
                later.renames.iter().any(|(next_from, next_to)| {
                    next_from.as_str() == to && put.path.as_str() == next_to.as_str()
                }) && put.dev == batch.dev
                    && put.op >= batch.op
                    && put.stored
                    && !put.tomb
                    && !put.blob
                    && !put.unopenable
                    && !summary.acts.iter().any(|act| {
                        act.op <= batch.op && act.key.as_ref() == Some(&put.key) && act.kalem
                    })
                    && !summary
                        .log
                        .iter()
                        .any(|version| version.key == put.key && version.op < batch.op)
                    && tenant_holds(summary, batch, from, &put.key, key_paths)
            })
    })
}

pub(super) fn revert_stale_entry(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
) -> bool {
    if batch.writes.iter().any(|(path, _, _)| path.as_str() == to) {
        return false;
    }
    let Some((key, stamp_c, stamp_d)) = batch.entries.get(to) else {
        return false;
    };
    let Some(latest) = summary
        .log
        .iter()
        .rfind(|version| version.key == *key && version.op <= batch.op)
    else {
        return false;
    };
    if latest.tomb
        || (latest.stamp_c, &latest.stamp_d) == (*stamp_c, stamp_d)
        || latest.path.as_str() == to
        || crate::crypto::unicode::fold_path(&latest.path) != crate::crypto::unicode::fold_path(to)
    {
        return false;
    }
    let from_fold = crate::crypto::unicode::fold_path(from);
    summary.puts.iter().any(|put| {
        put.dev == batch.dev
            && put.key == *key
            && put.op == batch.op
            && !put.stored
            && !put.lost
            && !put.tomb
            && !put.blob
            && !put.unopenable
            && crate::crypto::unicode::fold_path(&put.path) == from_fold
    })
}

pub(super) fn dodge_fold_claim(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    if !dash_sibling(to) {
        return false;
    }
    let fold = crate::crypto::unicode::fold_path(to);
    let Some(file_ident) = summary
        .ident_snaps
        .get(batch.op)
        .and_then(|snap| snap.get(batch.dev))
        .and_then(|paths| paths.get(from))
    else {
        return false;
    };
    summary.puts.iter().any(|put| {
        put.dev == batch.dev
            && crate::crypto::unicode::fold_path(&put.path) == fold
            && put.path.as_str() != to
            && put.op >= batch.op
            && put.stored
            && !put.tomb
            && !put.blob
            && !put.unopenable
            && put.ident.as_ref().is_some_and(|ident| ident == file_ident)
            && !summary
                .acts
                .iter()
                .any(|act| act.op <= batch.op && act.key.as_ref() == Some(&put.key) && act.kalem)
            && !summary
                .log
                .iter()
                .any(|version| version.key == put.key && version.op < batch.op)
            && tenant_holds(summary, batch, from, &put.key, key_paths)
    })
}

pub(super) fn dodge_moved_claim(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    grace_settled(summary, batch, from)
        && summary.puts.iter().any(|put| {
            put.dev == batch.dev
                && put.path.as_str() == to
                && put.op >= batch.op
                && put.stored
                && !put.tomb
                && !put.blob
                && !put.unopenable
                && batch.entries.values().any(|(key, _, _)| key == &put.key)
                && summary
                    .log
                    .iter()
                    .rfind(|version| version.key == put.key && version.op < batch.op)
                    .is_some_and(|before| !before.tomb && before.path != from)
                && put.ident.as_ref().is_some_and(|ident| {
                    summary.ident_snaps.iter().take(batch.op + 1).any(|snap| {
                        snap.get(batch.dev)
                            .and_then(|paths| paths.get(from))
                            .is_some_and(|at| at == ident)
                    })
                })
                && tenant_holds(summary, batch, from, &put.key, key_paths)
        })
}

pub(super) fn dodge_chain_respelt(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    let fold_from = crate::crypto::unicode::fold_path(from);
    let Some(source) = summary.acts.iter().rfind(|act| {
        act.dev == batch.dev
            && act.op <= batch.op
            && crate::crypto::unicode::fold_path(&act.path) == fold_from
    }) else {
        return false;
    };
    let Some(key) = source.key.as_ref() else {
        return false;
    };
    let written = summary.batches.iter().any(|other| {
        other.dev == batch.dev
            && other.op > source.op
            && other.op < batch.op
            && other
                .writes
                .iter()
                .any(|(path, _, _)| crate::crypto::unicode::fold_path(path) == fold_from)
    });
    if written {
        return false;
    }
    if !grace_settled(summary, batch, from) {
        return false;
    }
    let tenant = key_paths.iter().any(|(other, path)| {
        *other != key.as_str() && crate::crypto::unicode::fold_path(path) == fold_from
    }) || batch.entries.iter().any(|(path, (other, _, _))| {
        *other != *key
            && crate::crypto::unicode::fold_path(path) == fold_from
            && summary
                .log
                .iter()
                .any(|version| version.key == *other && !version.tomb && version.op <= batch.op)
    });
    if !tenant {
        return false;
    }
    let fold_to = crate::crypto::unicode::fold_path(to);
    summary.batches.iter().any(|later| {
        later.dev == batch.dev
            && (later.op, later.at) > (batch.op, batch.at)
            && later.renames.iter().any(|(next_from, next_to)| {
                crate::crypto::unicode::fold_path(next_from) == fold_to
                    && summary
                        .log
                        .iter()
                        .rfind(|version| version.key == *key && version.op <= later.op)
                        .is_some_and(|latest| !latest.tomb && latest.path == *next_to)
            })
    })
}

pub(super) fn dodge_chain_to_r(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    let Some((key, _)) = rename_source_key(summary, batch, from) else {
        return false;
    };
    if !grace_settled(summary, batch, from) {
        return false;
    }
    if !tenant_holds(summary, batch, from, key, key_paths) {
        return false;
    }
    summary.batches.iter().any(|later| {
        later.dev == batch.dev
            && (later.op, later.at) > (batch.op, batch.at)
            && later.renames.iter().any(|(next_from, next_to)| {
                next_from == to
                    && summary
                        .log
                        .iter()
                        .rfind(|version| version.key == *key && version.op <= later.op)
                        .is_some_and(|latest| !latest.tomb && latest.path == *next_to)
            })
    })
}

pub(super) fn dodge_left_by_tomb(
    summary: &Summary,
    batch_idx: usize,
    batch: &BatchSeen,
    from: &str,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    if !free_name_of(from, to) {
        return false;
    }
    let Some((key, _)) = rename_source_key(summary, batch, from) else {
        return false;
    };
    if batch.stamps.contains_key(key.as_str())
        || batch.entries.contains_key(from)
        || !tenant_holds(summary, batch, from, key, key_paths)
    {
        return false;
    }
    let Some((moved, _)) = batch.sources.get(from) else {
        return false;
    };
    let refused_create = summary.puts.iter().any(|put| {
        put.dev == batch.dev
            && put.key == *key
            && put.base.is_none()
            && !put.tomb
            && !put.blob
            && !put.stored
            && !put.lost
            && (put.op, put.at) <= (batch.op, batch.at)
    });
    let stored_since = summary.puts.iter().any(|put| {
        put.dev == batch.dev && put.key == *key && put.stored && !put.tomb && put.op >= batch.op
    });
    refused_create
        && !stored_since
        && summary.batches.iter().skip(batch_idx + 1).any(|later| {
            later.dev == batch.dev
                && later
                    .removes
                    .iter()
                    .any(|(path, _, _, proof)| path == to && proof == key)
                && later.copies.iter().any(|(original, _)| original == to)
                && later
                    .dropped
                    .iter()
                    .any(|(path, hash, _, _)| path == to && hash == moved)
                && summary
                    .log
                    .iter()
                    .rfind(|version| version.key == *key && version.op <= later.op)
                    .is_some_and(|latest| latest.tomb)
        })
}

pub(super) fn vacate_claim(summary: &Summary, batch: &BatchSeen, from: &str, to: &str) -> bool {
    let key = batch.entries.get(from).map(|(key, _, _)| key);
    summary.puts.iter().any(|put| {
        put.dev == batch.dev
            && !put.tomb
            && !put.blob
            && !put.unopenable
            && put.path == *to
            && put.op >= batch.op
            && key.is_none_or(|key| put.key == *key)
    })
}

pub(super) fn on_rename_cycle(batch: &BatchSeen, from: &str, to: &str) -> bool {
    let mut seen = BTreeSet::from([to.to_owned()]);
    let mut next = to.to_owned();
    for _ in 0..batch.renames.len() {
        let Some(link) = batch.renames.iter().find(|(f, _)| *f == next) else {
            return false;
        };
        if link.1 == from {
            return true;
        }
        if !seen.insert(link.1.clone()) {
            return false;
        }
        next = link.1.clone();
    }
    false
}
