use super::*;

fn first_sync_answer_discarded(summary: &Summary, act: &WriterAct) -> bool {
    summary.answers.iter().any(|answer| {
        answer.dev == act.dev
            && answer.op >= act.op
            && answer.ask == AskKind::FirstSync
            && matches!(
                answer.choice,
                crate::engine::Choice::KeepBoth | crate::engine::Choice::UseSynced
            )
            && (summary.batches.iter().any(|batch| {
                batch.dev == act.dev
                    && batch.op >= answer.op
                    && batch.renames.iter().any(|(from, to)| {
                        from == &act.path && batch.writes.iter().any(|(path, _, _)| path == to)
                    })
            }) || first_sync_removed_tombed(summary, act, answer.op))
    })
}

fn p4_moved_by_key(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    let landed = ours_first_stored(summary, act);
    summary.acts.iter().any(|later| {
        later.dev != act.dev
            && later.op > act.op
            && landed.is_none_or(|first| later.op > first)
            && !later.deleted
            && !later.folder
            && later.key.as_deref() == Some(key)
            && later.path != act.path
            && (later.renamed
                || later.created
                || (later.ident.is_some()
                    && later
                        .op
                        .checked_sub(1)
                        .and_then(|before| summary.ident_snaps.get(before))
                        .and_then(|snap| snap.get(later.dev))
                        .and_then(|files| files.get(&later.path))
                        != later.ident.as_ref()))
            && summary.puts.iter().any(|put| {
                put.dev == later.dev
                    && put.stored
                    && !put.tomb
                    && !put.blob
                    && put.key == key
                    && put.op >= later.op
                    && (put.path == later.path
                        || (free_name_of(&later.path, &put.path)
                            && fold_held_before(summary, key, &later.path, put)))
            })
    })
}

#[allow(
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 236 lines"
)]
pub(super) fn check_p4(summary: &Summary, keys: &crate::vault::VaultKeys) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for act in summary
        .acts
        .iter()
        .filter(|act| (act.renamed || act.created) && !act.folder)
    {
        if act.path.contains('/') && act.from.as_deref() == Some(act.path.as_str()) {
            continue;
        }
        let split = p4_name_split(summary, keys, act);
        let superseded = summary.acts.iter().any(|later| {
            later.op > act.op
                && (later.deleted || later.renamed)
                && (later.path == act.path || later.from.as_deref() == Some(act.path.as_str()))
                && !(split
                    && later.renamed
                    && later.path == act.path
                    && later.key.as_deref() != act.key.as_deref())
        });
        let folder_moved = summary.acts.iter().any(|later| {
            later.op > act.op
                && later.folder
                && later.renamed
                && later.from.as_deref().is_some_and(|from| {
                    act.path.len() > from.len()
                        && act.path.starts_with(from)
                        && act.path.as_bytes()[from.len()] == b'/'
                })
        });
        if superseded || folder_moved || p4_moved_by_key(summary, act) {
            continue;
        }
        let lost = summary.crashes.iter().any(|crash| {
            crash.dev == act.dev && crash.lost_state && crash.op > act.op && crash.op <= act.op + 2
        });
        if lost {
            continue;
        }
        if first_sync_answer_discarded(summary, act) {
            continue;
        }
        if !crate::paths::path_ok(&act.path) {
            if let Some(from) = act.from.as_deref() {
                let from_fold = crate::crypto::unicode::fold_path(from);
                let stayed = summary.live.iter().enumerate().all(|(dev, files)| {
                    !summary.joined.get(dev).copied().unwrap_or(true)
                        || dev == act.dev
                        || files.contains_key(from)
                        || (dev_insensitive(summary, dev)
                            && files
                                .keys()
                                .any(|path| crate::crypto::unicode::fold_path(path) == from_fold))
                });
                if !stayed {
                    bad += 1;
                }
            }
            continue;
        }
        if collision_lost(summary, keys, act) {
            continue;
        }
        let fold = crate::crypto::unicode::fold_path(&act.path);
        let mut collision_keys = BTreeSet::new();
        if let Some(key) = act.key.as_deref() {
            collision_keys.insert(key);
        }
        for (other, (key, _)) in &summary.remote {
            if crate::crypto::unicode::fold_path(other) == fold {
                collision_keys.insert(key.as_str());
            }
        }
        let stale = summary.faults.iter().any(|(op, name, key)| {
            let on_key = match name.as_str() {
                "listlag" => key.is_none(),
                "serveold" | "hide" | "gone" => key
                    .as_deref()
                    .is_some_and(|key| collision_keys.contains(key)),
                _ => false,
            };
            on_key && op.saturating_sub(1) <= act.op && act.op <= op + 5
        });
        if stale {
            continue;
        }
        if rival_won_at_key(summary, act) {
            continue;
        }
        let pushed = summary.puts.iter().any(|put| {
            put.dev == act.dev
                && (put.stored || put.lost)
                && crate::crypto::unicode::fold_path(&put.path) == fold
        });
        let race_lost = summary.batches.iter().any(|batch| {
            batch.dev == act.dev
                && batch.op >= act.op
                && batch.copies.iter().any(|(original, markers)| {
                    crate::crypto::unicode::fold_path(original) == fold
                        && markers.is_superset(&act.added)
                        && rival_landed_first(summary, act, batch.op)
                })
        });
        if !pushed && race_lost {
            continue;
        }
        let everywhere = !split
            && summary.live.iter().enumerate().all(|(dev, files)| {
                !summary.joined.get(dev).copied().unwrap_or(true)
                    || files.contains_key(&act.path)
                    || (dev_insensitive(summary, dev)
                        && files
                            .keys()
                            .any(|path| crate::crypto::unicode::fold_path(path) == fold))
            });
        let dodged = act.key.as_deref().is_some_and(|act_key| {
            summary.puts.iter().any(|mine| {
                mine.key == act_key
                    && !mine.blob
                    && !mine.tomb
                    && mine.stored
                    && crate::crypto::unicode::fold_path(&mine.path) != fold
                    && summary.puts.iter().any(|holder| {
                        holder.key != act_key
                            && !holder.blob
                            && !holder.tomb
                            && holder.stored
                            && crate::crypto::unicode::fold_path(&holder.path) == fold
                            && (holder.key.as_str() < act_key
                                || holder.key
                                    == format!(
                                        "f/{}",
                                        crate::crypto::ids::oid(&keys.name, &holder.path)
                                    )
                                || summary
                                    .entries
                                    .get(act.dev)
                                    .and_then(|map| map.get(&holder.key))
                                    .is_some_and(|entry| {
                                        entry.live.is_some()
                                            && crate::crypto::unicode::fold_path(&entry.path)
                                                != fold
                                    })
                                || (holder.key.as_str() > act_key
                                    && summary
                                        .log
                                        .iter()
                                        .rfind(|version| version.key == holder.key)
                                        .is_some_and(|latest| latest.tomb && latest.op > act.op)))
                    })
            })
        });
        if dodged {
            continue;
        }
        if theft_stole_name(summary, act) {
            continue;
        }
        if rename_source_parked(summary, &act.path) {
            continue;
        }
        let joined_away = act.key.as_deref().is_some_and(|act_key| {
            summary.batches.iter().any(|batch| {
                let copy_stands = batch.copies.iter().any(|(original, markers)| {
                    original == &act.path
                        && !markers.is_empty()
                        && markers.is_superset(&act.added)
                        && summary
                            .copies
                            .get(act.dev)
                            .is_some_and(|copies| copies.is_superset(markers))
                });
                batch.dev == act.dev
                    && batch.op >= act.op
                    && batch.renames.iter().any(|(from, to)| {
                        from == &act.path
                            && batch.copies.iter().any(|(original, markers)| {
                                original == &act.path && markers.is_superset(&act.added)
                            })
                            && batch.writes.iter().any(|(written, hash, _)| {
                                written == to
                                    && summary.log.iter().any(|remote| {
                                        !remote.tomb
                                            && remote.blake3.as_ref() == Some(hash)
                                            && remote.dev as usize != batch.dev
                                            && remote.op <= batch.op
                                            && crate::crypto::unicode::fold_path(&remote.path)
                                                == crate::crypto::unicode::fold_path(to)
                                    })
                            })
                            && (copy_stands
                                || !summary.puts.iter().any(|put| {
                                    put.dev == act.dev
                                        && !put.tomb
                                        && !put.blob
                                        && !put.unopenable
                                        && crate::crypto::unicode::fold_path(&put.path) == fold
                                        && act.op <= put.op
                                        && put.op <= batch.op
                                }))
                            && !batch.entries.values().any(|(key, _, _)| key == act_key)
                    })
            })
        });
        if joined_away {
            continue;
        }
        let parked_on_lock = act.key.as_deref().is_some_and(|key| {
            summary
                .pending
                .get(act.dev)
                .is_some_and(|pending| pending.contains_key(key))
        }) && park_tried(summary, act.dev, &act.path);
        if parked_on_lock {
            continue;
        }
        if p4_held_broken_taken(summary, act) {
            continue;
        }
        if p4_recreated_over_tomb(summary, act)
            || p4_moved_inside_hold(summary, act)
            || p4_case_respell_tombed(summary, act)
        {
            continue;
        }
        if !everywhere {
            bad += 1;
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "P4",
            detail: format!("{bad} names did not stick"),
        });
    }
    findings
}

fn p4_case_respell_tombed(summary: &Summary, act: &WriterAct) -> bool {
    let (Some(key), Some(from)) = (act.key.as_deref(), act.from.as_deref()) else {
        return false;
    };
    act.renamed
        && act.added.is_empty()
        && from != act.path
        && crate::crypto::unicode::fold_path(from) == crate::crypto::unicode::fold_path(&act.path)
        && summary
            .log
            .iter()
            .rfind(|version| version.key == key)
            .is_some_and(|latest| latest.tomb && latest.dev as usize != act.dev)
        && summary.entries.iter().enumerate().all(|(dev, entries)| {
            !summary.joined.get(dev).copied().unwrap_or(true)
                || !entries.get(key).is_some_and(|entry| entry.live.is_some())
        })
}

fn p4_recreated_over_tomb(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    let Some(landed) = ours_first_seq(summary, act) else {
        return false;
    };
    summary.puts.iter().any(|rival| {
        rival.dev != act.dev
            && rival.stored
            && !rival.tomb
            && !rival.blob
            && rival.key == key
            && rival.path != act.path
            && put_seq(summary, rival) > landed
            && summary.puts.iter().any(|tomb| {
                tomb.dev == rival.dev
                    && tomb.stored
                    && tomb.tomb
                    && tomb.key == key
                    && tomb.op < rival.op
                    && summary.acts.iter().any(|again| {
                        again.dev == rival.dev
                            && !again.deleted
                            && !again.folder
                            && again.key.as_deref() == Some(key)
                            && again.path == rival.path
                            && tomb.op <= again.op
                            && again.op <= rival.op
                            && (again.created
                                || again.renamed
                                || (again.ident.is_some()
                                    && summary
                                        .ident_snaps
                                        .get(again.op)
                                        .and_then(|snap| snap.get(again.dev))
                                        .and_then(|files| files.get(&again.path))
                                        != again.ident.as_ref()))
                    })
            })
    })
}

fn p4_moved_inside_hold(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    let held = summary.faults.iter().any(|(op, name, faulted)| {
        matches!(name.as_str(), "corrupt" | "corruptrest" | "newer")
            && faulted.as_deref() == Some(key)
            && *op <= act.op
    });
    held && summary.batches.iter().any(|batch| {
        batch.dev == act.dev
            && batch.op >= act.op
            && !batch.entries.values().any(|(entry, _, _)| entry == key)
            && batch.renames.iter().any(|(from, to)| {
                *from == act.path
                    && summary.log.iter().any(|version| {
                        !version.tomb
                            && version.key == key
                            && version.op <= batch.op
                            && crate::crypto::unicode::fold_path(&version.path)
                                == crate::crypto::unicode::fold_path(to)
                    })
            })
    })
}

fn p4_held_broken_taken(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    let Some(broke) = summary
        .acts
        .iter()
        .filter(|other| {
            other.dev == act.dev
                && other.broke
                && !other.kalem
                && other.op <= act.op
                && other.key.as_deref() == Some(key)
                && !other.added.is_empty()
        })
        .max_by_key(|other| other.op)
    else {
        return false;
    };
    summary.batches.iter().any(|batch| {
        let edited = summary.acts.iter().any(|other| {
            other.dev == act.dev
                && other.key.as_deref() == Some(key)
                && other.op > broke.op
                && other.op <= batch.op
                && !other.renamed
                && !other.broke
                && (other.path == act.path || (other.op <= act.op && other.path == broke.path))
        });
        batch.dev == act.dev
            && batch.op >= act.op
            && !edited
            && batch.copies.iter().any(|(original, markers)| {
                original == &act.path
                    && markers.is_superset(&broke.added)
                    && summary
                        .copies
                        .get(act.dev)
                        .is_some_and(|copies| copies.is_superset(markers))
            })
            && batch.renames.iter().any(|(from, to)| {
                from == &act.path
                    && to != &act.path
                    && batch.writes.iter().any(|(written, hash, _)| {
                        written == to
                            && summary.log.iter().any(|version| {
                                !version.tomb
                                    && version.key == key
                                    && version.blake3.as_ref() == Some(hash)
                                    && version.dev as usize != act.dev
                                    && version.op <= batch.op
                            })
                    })
            })
    })
}

fn p4_name_split(summary: &Summary, keys: &VaultKeys, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    if summary
        .remote
        .get(&act.path)
        .is_some_and(|(held, _)| held == key)
    {
        return false;
    }
    let fold = crate::crypto::unicode::fold_path(&act.path);
    let at_name = |dev: usize| -> Option<String> {
        let files = summary.live.get(dev)?;
        files
            .iter()
            .find(|(path, _)| {
                *path == &act.path
                    || (dev_insensitive(summary, dev)
                        && crate::crypto::unicode::fold_path(path) == fold)
            })
            .map(|(path, bytes)| file_key(summary, keys, dev, path, bytes))
    };
    at_name(act.dev).is_some_and(|own| own == key)
        && (0..summary.live.len()).any(|dev| {
            dev != act.dev
                && summary.joined.get(dev).copied().unwrap_or(true)
                && at_name(dev).is_some_and(|other| other != key)
        })
}

fn theft_stole_name(summary: &Summary, act: &WriterAct) -> bool {
    let Some(act_key) = act.key.as_deref() else {
        return false;
    };
    let Some(act_ident) = act.ident.as_deref() else {
        return false;
    };
    let Some(rewrite) = summary.acts.iter().find(|later| {
        !later.kalem
            && later.dev == act.dev
            && later.path == act.path
            && later.op > act.op
            && later.ident.as_deref().is_some_and(|id| id != act_ident)
    }) else {
        return false;
    };
    let Some(stolen) = rewrite.ident.as_deref() else {
        return false;
    };
    let holder = summary.puts.iter().any(|put| {
        put.stored
            && !put.tomb
            && !put.blob
            && put.ident.as_deref() == Some(stolen)
            && summary.remote.values().any(|(key, _)| key == &put.key)
    });
    if !holder {
        return false;
    }
    let dodged = summary.batches.iter().any(|batch| {
        batch.dev == act.dev
            && batch.op > rewrite.op
            && batch.renames.iter().any(|(from, _)| from == &act.path)
    });
    if !dodged {
        return false;
    }
    summary
        .puts
        .iter()
        .any(|put| put.stored && put.tomb && put.key == act_key && put.op > rewrite.op)
}

fn rival_landed_first(summary: &Summary, act: &WriterAct, by_op: usize) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    summary.puts.iter().any(|put| {
        if put.dev == act.dev
            || !put.stored
            || put.tomb
            || put.blob
            || put.unopenable
            || put.key != key
            || put.op <= act.op
            || put.op > by_op
        {
            return false;
        }
        let own_seq = summary
            .log
            .iter()
            .find(|own| {
                own.key == put.key && own.stamp_c == put.stamp_c && own.stamp_d == put.stamp_d
            })
            .map(|own| own.seq)
            .unwrap_or_else(|| {
                summary
                    .log
                    .iter()
                    .position(|version| {
                        version.key == put.key
                            && version.dev == put.dev as u8
                            && version.op == put.op
                    })
                    .unwrap_or(usize::MAX)
            });
        let prev = summary
            .log
            .iter()
            .filter(|version| version.key == put.key)
            .rfind(|version| version.seq < own_seq);
        match prev {
            None => true,
            Some(prev) if prev.path != put.path => {
                writer_act_at_key(summary, put) && !placement_echo(summary, put)
            }
            _ => false,
        }
    })
}

fn rival_won_at_key(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    let live = summary
        .remote
        .iter()
        .find(|(_, (k, _))| k == key)
        .map(|(path, _)| path);
    summary.puts.iter().any(|put| {
        if put.dev == act.dev
            || !put.stored
            || put.tomb
            || put.blob
            || put.unopenable
            || put.key != key
        {
            return false;
        }
        let Some(live) = live else {
            return false;
        };
        let placed_on = summary.puts.iter().any(|later| {
            later.dev != act.dev
                && later.stored
                && !later.tomb
                && !later.blob
                && later.key == key
                && later.path == *live
                && later.op >= put.op
                && placement_echo(summary, later)
        });
        if put.path != *live && !placed_on {
            return false;
        }
        let followed = summary.puts.iter().any(|own| {
            own.dev == act.dev
                && own.stored
                && own.key == key
                && own.op > put.op
                && own.path == *live
                && own.base == Some((put.stamp_c, put.stamp_d.clone()))
        });
        if summary.puts.iter().any(|own| {
            own.dev == act.dev
                && own.stored
                && own.key == key
                && own.op > put.op
                && (own.path != *live || !followed)
        }) {
            return false;
        }
        let widened = put.path != *live
            || summary
                .puts
                .iter()
                .any(|own| own.dev == act.dev && own.stored && own.key == key && own.op > put.op);
        if widened
            && (put.op > act.op || !act.renamed)
            && !same_tick_race_followed(summary, act, put, live)
        {
            return false;
        }
        let own_seq = put_seq(summary, put);
        if ours_first_seq(summary, act).is_some_and(|first| own_seq > first) {
            return false;
        }
        let prev = summary
            .log
            .iter()
            .filter(|version| version.key == put.key)
            .rfind(|version| version.seq < own_seq);
        match prev {
            None => false,
            Some(prev) if prev.path != put.path => {
                writer_act_at_key(summary, put) && !placement_echo(summary, put)
            }
            _ => false,
        }
    })
}

fn collision_lost(summary: &Summary, keys: &crate::vault::VaultKeys, act: &WriterAct) -> bool {
    let fold = crate::crypto::unicode::fold_path(&act.path);
    let act_iid = sim_scope(&act.path) && act.ident.is_some();
    if let Some(act_key) = act.key.as_deref() {
        for (other, (key, _)) in &summary.remote {
            if other == &act.path || crate::crypto::unicode::fold_path(other) != fold {
                continue;
            }
            let rival_oid = *key == format!("f/{}", crate::crypto::ids::oid(&keys.name, other));
            if act_iid && (rival_oid || key.as_str() < act_key) {
                return true;
            }
        }
    }
    let dir = act.path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
    let dir_fold = crate::crypto::unicode::fold_path(dir);
    for other in summary.remote.keys() {
        let other_dir = other.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
        if other_dir != dir && crate::crypto::unicode::fold_path(other_dir) == dir_fold {
            return true;
        }
    }
    false
}
