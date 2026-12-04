use super::*;

pub(super) fn removed_file_key(keys: &VaultKeys, path: &str, id: &Option<String>) -> String {
    match id {
        Some(id) if sim_scope(path) => format!("f/{}", crate::crypto::ids::iid(&keys.ident, id)),
        _ => keys
            .key_of(path, &crate::model::IdentOf::NoId)
            .as_str()
            .to_owned(),
    }
}

fn placed_base_remove(
    summary: &Summary,
    keys: &VaultKeys,
    batch: &BatchSeen,
    path: &str,
    id: &Option<String>,
    proof: &str,
    chain: Option<&Vec<&LogVersion>>,
) -> bool {
    let (Some(id), Some(chain), Some(stamp)) = (id, chain, batch.stamps.get(proof)) else {
        return false;
    };
    if format!("f/{}", crate::crypto::ids::iid(&keys.ident, id)) != proof {
        return false;
    }
    let Some(base) = chain
        .iter()
        .find(|row| !row.tomb && row.stamp_c == stamp.0 && row.stamp_d == stamp.1)
    else {
        return false;
    };
    let Some((_, dropped_hash, _, _)) = batch.dropped.iter().find(|(at, hash, _, dropped_id)| {
        at == path
            && dropped_id.as_ref() == Some(id)
            && log_version_has_bytes_up_to_eol(base, *hash, batch.eol_forms.get(hash))
    }) else {
        return false;
    };
    if !chain.iter().any(|tomb| {
        tomb.tomb
            && (tomb.op, tomb.at) <= (batch.op, batch.at)
            && chain_has(chain, stamp.0, &stamp.1, tomb.stamp_c, &tomb.stamp_d)
    }) {
        return false;
    }
    let fold = crate::crypto::unicode::fold_path;
    let target = fold(path);
    let Some(placement) = summary
        .batches
        .iter()
        .take_while(|earlier| !std::ptr::eq(*earlier, batch))
        .filter(|earlier| {
            earlier.dev == batch.dev
                && earlier.stamps.get(proof) == Some(stamp)
                && summary
                    .log
                    .iter()
                    .rfind(|row| row.key == proof && (row.op, row.at) <= (earlier.op, earlier.at))
                    .is_some_and(|row| {
                        row.seq == base.seq
                            || (row.tomb
                                && chain_has(chain, stamp.0, &stamp.1, row.stamp_c, &row.stamp_d))
                    })
                && earlier.renames.iter().any(|(from, to)| {
                    fold(to) == target
                        && earlier
                            .keys_at
                            .get(to)
                            .is_some_and(|keys| keys.contains(proof))
                        && earlier
                            .sources
                            .get(from)
                            .is_some_and(|(source_hash, source_id)| {
                                source_id.as_ref() == Some(id)
                                    && (source_hash == dropped_hash
                                        || log_version_has_bytes_up_to_eol(
                                            base,
                                            *source_hash,
                                            earlier.eol_forms.get(source_hash),
                                        ))
                            })
                })
        })
        .last()
    else {
        return false;
    };
    !summary.acts.iter().any(|act| {
        act.dev == batch.dev
            && act.renamed
            && placement.op < act.op
            && act.op <= batch.op
            && rename_leaves_fold(act)
            && if act.folder {
                target.starts_with(&format!("{}/", fold(&act.path)))
            } else {
                fold(&act.path) == target
            }
    })
}

fn ident_unknown(
    summary: &Summary,
    keys: &crate::vault::VaultKeys,
    batch: &BatchSeen,
    id: &str,
) -> bool {
    let key = format!("f/{}", crate::crypto::ids::iid(&keys.ident, id));
    !batch.entries.values().any(|(entry, _, _)| *entry == key)
        && !summary.log.iter().any(|version| {
            version.key == key
                && (version.op < batch.op || (version.op == batch.op && version.at < batch.at))
        })
}

fn remove_entry<'a>(
    summary: &Summary,
    keys: &VaultKeys,
    batch: &'a BatchSeen,
    path: &str,
    id: &Option<String>,
    by_key: &BTreeMap<&str, Vec<&LogVersion>>,
) -> Option<&'a (String, u64, String)> {
    batch.entries.get(path).or_else(|| {
        let folded = crate::crypto::unicode::fold_path(path);
        batch.entries.iter().find_map(|(entry_path, keyed)| {
            if crate::crypto::unicode::fold_path(entry_path) != folded {
                return None;
            }
            let verified = match id {
                Some(id) => {
                    by_key.get(keyed.0.as_str()).is_some_and(|chain| {
                        chain
                            .iter()
                            .any(|version| version.ident.as_ref() == Some(id))
                    }) || (batch.copies.iter().any(|(at, _)| at == path)
                        && ident_unknown(summary, keys, batch, id))
                }
                None => keys.key_of(path, &crate::model::IdentOf::NoId).as_str() == keyed.0,
            };
            verified.then_some(keyed)
        })
    })
}

pub(super) fn check_removes(summary: &Summary, keys: &crate::vault::VaultKeys) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut by_key: BTreeMap<&str, Vec<&LogVersion>> = BTreeMap::new();
    for version in &summary.log {
        by_key
            .entry(version.key.as_str())
            .or_default()
            .push(version);
    }
    let mut bad_tomb = 0;
    let mut bad_held = 0;
    let mut synced_idents = BTreeSet::new();
    for version in &summary.log {
        if let Some(ident) = &version.ident {
            synced_idents.insert(ident.as_str());
        }
    }
    for batch in &summary.batches {
        for (path, markers, id, proof) in &batch.removes {
            let linked = remove_entry(summary, keys, batch, path, id, &by_key);
            let paired = batch
                .paired_removes
                .contains(&(path.clone(), proof.clone()))
                && by_key.get(proof.as_str()).is_some_and(|chain| {
                    chain.iter().any(|tomb| {
                        tomb.tomb
                            && (tomb.op, tomb.at) <= (batch.op, batch.at)
                            && crate::crypto::unicode::fold_path(&tomb.path)
                                == crate::crypto::unicode::fold_path(path)
                            && batch.stamps.get(proof).is_none_or(|(counter, device)| {
                                chain_has(chain, *counter, device, tomb.stamp_c, &tomb.stamp_d)
                            })
                    })
                });
            let mut extra: BTreeSet<Marker> = BTreeSet::new();
            match linked.filter(|_| !paired) {
                None => {
                    let copied = batch.copies.iter().any(|(original, _)| original == path);
                    let fresh = id
                        .as_ref()
                        .is_some_and(|id| !synced_idents.contains(id.as_str()));
                    let proven = summary.log.iter().any(|version| {
                        version.tomb && version.key == *proof && version.op <= batch.op
                    });
                    let proof_linked = copied
                        && proof_key_linked(
                            keys,
                            batch,
                            path,
                            id,
                            proof,
                            by_key.get(proof.as_str()),
                            proven,
                        );
                    if !(paired
                        || copied && fresh && proven
                        || proof_linked
                        || placed_base_remove(
                            summary,
                            keys,
                            batch,
                            path,
                            id,
                            proof,
                            by_key.get(proof.as_str()),
                        ))
                    {
                        bad_tomb += 1;
                    }
                    for (original, kept) in &batch.copies {
                        if original == path {
                            extra.extend(kept.iter().copied());
                        }
                    }
                }
                Some((key, stamp_c, stamp_d)) => {
                    if proof != key {
                        let proven = summary.log.iter().any(|version| {
                            version.tomb && version.key == *proof && version.op <= batch.op
                        });
                        let proof_linked = proof_key_linked(
                            keys,
                            batch,
                            path,
                            id,
                            proof,
                            by_key.get(proof.as_str()),
                            proven,
                        );
                        if !proof_linked {
                            bad_tomb += 1;
                        }
                    } else {
                        let mut cited = false;
                        if let Some(chain) = by_key.get(key.as_str()) {
                            for tomb in chain.iter().filter(|version| version.tomb) {
                                if tomb.op <= batch.op
                                    && chain_has(
                                        chain,
                                        *stamp_c,
                                        stamp_d,
                                        tomb.stamp_c,
                                        &tomb.stamp_d,
                                    )
                                {
                                    cited = true;
                                    break;
                                }
                            }
                        }
                        if !cited {
                            bad_tomb += 1;
                        }
                    }
                }
            }
            let mut held: BTreeSet<Marker> = summary
                .checkpoints
                .get(batch.dev)
                .cloned()
                .unwrap_or_default()
                .union(&summary.kept.get(batch.dev).cloned().unwrap_or_default())
                .copied()
                .collect();
            held.extend(extra);
            if markers.difference(&held).next().is_some() {
                bad_held += 1;
            }
        }
    }
    if bad_tomb > 0 {
        findings.push(Finding {
            check: "I3-remove",
            detail: format!("{bad_tomb} removes cite no descending tomb"),
        });
    }
    if bad_held > 0 {
        findings.push(Finding {
            check: "I3-remove",
            detail: format!("{bad_held} removes kept nothing"),
        });
    }
    findings
}
