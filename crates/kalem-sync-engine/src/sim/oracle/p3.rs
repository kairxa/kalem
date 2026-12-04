use super::*;

mod links;
use links::{p3_act_names_key, p3_copy_dodged, p3_tomb_holders, p3_tomb_parked_on_lock};

#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 183 lines and complexity 28"
)]
pub(super) fn check_p3(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for act in summary.acts.iter().filter(|act| act.deleted) {
        let kept = summary.answers.iter().any(|answer| {
            answer.dev == act.dev
                && answer.op > act.op
                && answer.ask == AskKind::Bulk
                && answer.choice == crate::engine::Choice::KeepThem
                && act
                    .key
                    .as_ref()
                    .is_some_and(|key| answer.keys.contains(key))
        });
        if kept {
            continue;
        }
        let kept_elsewhere = summary.answers.iter().any(|answer| {
            answer.dev != act.dev
                && answer.op > act.op
                && answer.ask == AskKind::Bulk
                && answer.choice == crate::engine::Choice::KeepThem
                && act
                    .key
                    .as_ref()
                    .is_some_and(|key| answer.keys.contains(key))
                && !summary.batches.iter().any(|batch| {
                    batch.dev == answer.dev
                        && batch.op > act.op
                        && batch.op <= answer.op
                        && batch
                            .removes
                            .iter()
                            .any(|(path, _, _, _)| path == &act.path)
                })
        });
        if kept_elsewhere {
            continue;
        }
        let touched = summary.acts.iter().any(|later| {
            later.op > act.op
                && later.path == act.path
                && (!later.added.is_empty() || later.renamed || later.created)
                && act.key.as_deref().is_none_or(|key| {
                    p3_first_return(summary, key, act.op)
                        .is_none_or(|(_, first)| later.op <= first.op)
                })
        });
        if touched {
            continue;
        }
        let before: BTreeSet<Marker> = summary
            .snapshots
            .get(act.op)
            .and_then(|snap| snap.get(act.dev))
            .cloned()
            .unwrap_or_default();
        let mut returned: BTreeSet<Marker> = act
            .key
            .as_deref()
            .and_then(|key| {
                summary
                    .log
                    .iter()
                    .rfind(|version| version.key == key)
                    .map(|version| version.markers.clone())
            })
            .unwrap_or_default();
        if let Some(key) = act.key.as_deref() {
            for put in &summary.puts {
                if put.key == key && put.stored && !put.tomb && !put.blob && put.op >= act.op {
                    returned.extend(put.markers.iter().copied());
                }
            }
        }
        let unadopted = summary.acts.iter().any(|other| {
            other.dev != act.dev
                && other.op < act.op
                && (other.path == act.path || p3_act_names_key(summary, act, other))
                && !other.added.is_empty()
                && other
                    .added
                    .difference(&before)
                    .any(|marker| returned.contains(marker))
        });
        if unadopted {
            continue;
        }
        let deferred = summary.deferrals.iter().any(|seen| {
            seen.dev == act.dev
                && seen.vanish == act.path
                && unknown_stays(summary, act.dev, &seen.unknown)
        });
        if deferred {
            continue;
        }
        let taken = act.ident.as_ref().is_some_and(|ident| {
            summary.live.iter().enumerate().any(|(dev, files)| {
                summary.joined.get(dev).copied().unwrap_or(true)
                    && files.iter().any(|(path, bytes)| {
                        sim_id_line(path, bytes)
                            .as_ref()
                            .is_some_and(|id| id.as_str() == ident)
                            && !at_entry_path(summary, dev, path)
                            && (looks_broken(path, bytes)
                                || summary
                                    .locked
                                    .get(dev)
                                    .is_some_and(|set| set.contains(path)))
                    })
            })
        });
        if taken {
            continue;
        }
        if p3_tomb_parked_on_lock(summary, act) {
            continue;
        }
        if p3_lost_with_state(summary, act) {
            continue;
        }
        if p3_stateless_delete(summary, act) {
            continue;
        }
        if p3_edit_beat_delete(summary, act) {
            continue;
        }
        if p3_stale_delete_unadopted(summary, act) {
            continue;
        }
        if p3_key_brought_back(summary, act) {
            continue;
        }
        if p3_other_device_brought_back(summary, act) {
            continue;
        }
        if p3_move_beat_tomb(summary, act) {
            continue;
        }
        if p3_twin_delete(summary, act) {
            continue;
        }
        if p3_deleted_stale_copy(summary, act) {
            continue;
        }
        if p3_tomb_unopenable(summary, act) {
            continue;
        }
        if p3_copy_survives(summary, act) {
            continue;
        }
        if p3_tomb_frozen(summary, act) {
            continue;
        }
        if p3_copy_took_key_after_crash(summary, act) {
            continue;
        }
        let present = match act.key.as_deref() {
            Some(key) => {
                summary
                    .log
                    .iter()
                    .rfind(|version| version.key == key)
                    .is_some_and(|version| !version.tomb)
                    || summary.entries.iter().enumerate().any(|(dev, entries)| {
                        summary.joined.get(dev).copied().unwrap_or(true)
                            && entries.get(key).is_some_and(|entry| entry.live.is_some())
                    })
            }
            None => summary.live.iter().enumerate().any(|(dev, files)| {
                summary.joined.get(dev).copied().unwrap_or(true) && files.contains_key(&act.path)
            }),
        };
        if present {
            bad += 1;
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "P3",
            detail: format!("{bad} deletes came back"),
        });
    }
    findings
}

fn p3_lost_with_state(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    summary.crashes.iter().any(|crash| {
        crash.dev == act.dev
            && crash.lost_state
            && crash.op > act.op
            && !tomb_sent(summary, act.dev, key, act.op, crash.op)
    })
}

fn p3_edit_beat_delete(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    let before: BTreeSet<Marker> = summary
        .snapshots
        .get(act.op)
        .and_then(|snap| snap.get(act.dev))
        .cloned()
        .unwrap_or_default();
    summary.puts.iter().enumerate().any(|(sent, newer)| {
        newer.dev != act.dev
            && newer.stored
            && !newer.tomb
            && !newer.blob
            && newer.key == key
            && newer.op >= act.op
            && !tomb_sent(summary, act.dev, key, act.op, newer.op)
            && newer.blake3.as_ref().is_some_and(|hash| {
                summary.batches.iter().any(|batch| {
                    batch.dev == act.dev
                        && batch.op >= newer.op
                        && batch.writes.iter().any(|(_, written, _)| written == hash)
                })
            })
            && (newer.markers.iter().any(|marker| !before.contains(marker))
                || p3_writer_rename_unsent(summary, act, key, sent))
    })
}

fn p3_key_brought_back(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    summary.acts.iter().any(|later| {
        later.dev == act.dev
            && later.op > act.op
            && !later.deleted
            && later.key.as_deref() == Some(key)
            && (!later.added.is_empty() || later.renamed || later.created)
    })
}

fn p3_other_device_brought_back(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    let Some((pushed, first)) = p3_first_return(summary, key, act.op) else {
        return false;
    };
    let before: BTreeSet<Marker> = summary
        .snapshots
        .get(act.op)
        .and_then(|snap| snap.get(act.dev))
        .cloned()
        .unwrap_or_default();
    summary.acts.iter().any(|writer| {
        writer.dev != act.dev
            && !writer.deleted
            && p3_act_names_key(summary, act, writer)
            && first.dev == writer.dev
            && first.op > writer.op
            && (first
                .markers
                .intersection(&writer.added)
                .any(|marker| !before.contains(marker))
                || (!writer.folder
                    && writer.renamed
                    && rename_leaves_fold(writer)
                    && (first.path == writer.path || p3_dodge_of(&first.path, &writer.path))
                    && !summary.puts.iter().enumerate().any(|(sent, version)| {
                        version.dev == writer.dev
                            && version.key == key
                            && version.stored
                            && version.op >= writer.op
                            && sent < pushed
                    })
                    && !summary.puts.iter().any(|tomb| {
                        tomb.key == key && tomb.stored && tomb.tomb && tomb.op > first.op
                    })))
    })
}

fn p3_tomb_unopenable(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    let Some(holders) = p3_tomb_holders(summary, key) else {
        return false;
    };
    !holders.is_empty()
        && holders.iter().all(|&dev| {
            summary
                .pending
                .get(dev)
                .and_then(|pending| pending.get(key))
                .is_some_and(|reason| reason.as_deref() == Some("unopenable"))
                && summary.key_notices.get(dev).is_some_and(|notices| {
                    notices
                        .iter()
                        .any(|(at, text)| at == key && text == "the object cannot be opened")
                })
        })
}

fn p3_deleted_stale_copy(summary: &Summary, act: &WriterAct) -> bool {
    let (Some(key), Some(ident)) = (act.key.as_deref(), act.ident.as_deref()) else {
        return false;
    };
    let Some(latest) = summary.log.iter().rfind(|version| version.key == key) else {
        return false;
    };
    if latest.tomb || latest.path == act.path {
        return false;
    }
    let stored = || {
        summary
            .puts
            .iter()
            .filter(|put| put.key == key && put.stored)
    };
    let mut preceded_delete = None;
    if stored().any(|put| put.op >= act.op) {
        let Some(base) = stored().rfind(|put| put.op < act.op) else {
            return false;
        };
        preceded_delete = Some(base);
        let fold = crate::crypto::unicode::fold_path;
        if !p3_live_backing(base)
            || base.path == act.path
            || base.blake3.is_none()
            || stored().filter(|put| put.op >= act.op).any(|put| {
                !p3_live_backing(put)
                    || put.blake3 != base.blake3
                    || put.path == base.path
                    || fold(&put.path) != fold(&base.path)
            })
        {
            return false;
        }
    }
    let backed = |path: &str| {
        if let Some(base) = preceded_delete {
            return path == base.path;
        }
        summary
            .puts
            .iter()
            .any(|put| put.key == key && p3_live_backing(put) && put.path == path)
    };
    summary.ident_snaps.get(act.op + 1).is_some_and(|snaps| {
        snaps.iter().enumerate().any(|(dev, files)| {
            summary.joined.get(dev).copied().unwrap_or(true)
                && files
                    .iter()
                    .any(|(path, id)| id == ident && path != &act.path && backed(path))
        })
    }) && !summary.puts.iter().any(|put| {
        put.dev == act.dev
            && put.key == key
            && put.stored
            && put.path == act.path
            && put.op >= preceded_delete.map_or(latest.op, |base| base.op)
    })
}

fn p3_stateless_delete(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    summary.crashes.iter().any(|crash| {
        crash.dev == act.dev
            && crash.lost_state
            && crash.op < act.op
            && !summary.requests.iter().any(|request| {
                request.dev == act.dev
                    && crash.op <= request.op
                    && request.op <= act.op
                    && !(request.listing && request.lost)
            })
            && !tomb_sent(summary, act.dev, key, act.op, usize::MAX)
            && summary.batches.iter().any(|batch| {
                batch.dev == act.dev
                    && batch.op >= act.op
                    && batch.writes.iter().any(|(_, written, _)| {
                        summary.puts.iter().any(|version| {
                            version.key == key
                                && version.stored
                                && !version.tomb
                                && !version.blob
                                && version.blake3 == Some(*written)
                        })
                    })
            })
    })
}

fn p3_stale_delete_unadopted(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    if summary
        .crashes
        .iter()
        .any(|crash| crash.dev == act.dev && crash.lost_state)
    {
        return false;
    }
    let before: BTreeSet<Marker> = summary
        .snapshots
        .get(act.op)
        .and_then(|snap| snap.get(act.dev))
        .cloned()
        .unwrap_or_default();
    summary.puts.iter().enumerate().any(|(at, landed)| {
        landed.dev != act.dev
            && landed.stored
            && !landed.tomb
            && !landed.blob
            && !landed.unopenable
            && landed.key == key
            && landed.op < act.op
            && (landed.markers.iter().any(|marker| !before.contains(marker))
                || p3_writer_rename_unsent(summary, act, key, at))
            && !tomb_sent(summary, act.dev, key, landed.op, usize::MAX)
            && !summary.batches.iter().any(|batch| {
                batch.dev == act.dev
                    && batch.op < act.op
                    && batch
                        .stamps
                        .get(key)
                        .is_some_and(|stamp| *stamp == (landed.stamp_c, landed.stamp_d.clone()))
            })
            && !summary.batches.iter().any(|batch| {
                batch.dev == act.dev
                    && batch.op < act.op
                    && batch.writes.iter().any(|(path, written, _)| {
                        path == &landed.path && Some(*written) == landed.blake3
                    })
            })
            && landed.blake3.is_some_and(|hash| {
                summary.batches.iter().any(|batch| {
                    batch.dev == act.dev
                        && batch.op >= act.op
                        && batch
                            .writes
                            .iter()
                            .any(|(path, written, _)| path == &landed.path && *written == hash)
                        && batch.stamps.get(key).is_some_and(|held| {
                            summary.puts[..at].iter().any(|older| {
                                older.key == key
                                    && older.stored
                                    && (older.stamp_c, older.stamp_d.clone()) == *held
                            })
                        })
                })
            })
    })
}

fn p3_move_beat_tomb(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    let Some(ident) = act.ident.as_deref() else {
        return false;
    };
    summary.puts.iter().enumerate().any(|(pushed, moved)| {
        let pushed_at = summary
            .log
            .iter()
            .find(|version| {
                version.key == key
                    && version.stamp_c == moved.stamp_c
                    && version.stamp_d == moved.stamp_d
            })
            .map_or(u64::MAX, |version| version.at);
        moved.dev != act.dev
            && moved.stored
            && !moved.tomb
            && !moved.blob
            && moved.key == key
            && summary.puts[..pushed].iter().any(|tomb| {
                tomb.tomb
                    && tomb.stored
                    && tomb.dev == act.dev
                    && tomb.key == key
                    && tomb.op >= act.op
                    && (moved.base.is_none()
                        || moved.base == Some((tomb.stamp_c, tomb.stamp_d.clone())))
            })
            && summary.batches.iter().any(|batch| {
                batch.dev == act.dev
                    && batch.op >= moved.op
                    && batch.writes.iter().any(|(_, written, _)| {
                        moved.blake3 == Some(*written)
                            || summary.puts.iter().enumerate().any(|(later, version)| {
                                later > pushed
                                    && version.key == key
                                    && version.stored
                                    && !version.tomb
                                    && !version.blob
                                    && version.blake3 == Some(*written)
                                    && p3_descends(summary, key, later, pushed)
                            })
                    })
            })
            && summary.acts.iter().any(|renamed| {
                p3_rename_move_evidence(summary, act, renamed, moved.dev, moved.op, &moved.path)
                    && !summary.puts.iter().enumerate().any(|(sent, version)| {
                        version.dev == moved.dev
                            && version.key == key
                            && version.stored
                            && version.op >= renamed.op
                            && sent < pushed
                    })
                    && !summary.batches.iter().any(|batch| {
                        batch.dev == moved.dev
                            && renamed.op <= batch.op
                            && batch.op <= moved.op
                            && (batch
                                .dropped
                                .iter()
                                .any(|(_, _, _, id)| id.as_deref() == Some(ident))
                                || batch
                                    .writes
                                    .iter()
                                    .any(|(_, _, id)| id.as_deref() == Some(ident))
                                || (batch.at <= pushed_at
                                    && batch
                                        .sources
                                        .values()
                                        .any(|(_, id)| id.as_deref() == Some(ident))))
                    })
            })
    })
}

fn p3_tomb_frozen(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    if p3_first_return(summary, key, act.op).is_some() {
        return false;
    }
    let Some(holders) = p3_tomb_holders(summary, key) else {
        return false;
    };
    !holders.is_empty()
        && holders.iter().all(|&dev| {
            let Some(entry) = summary
                .entries
                .get(dev)
                .and_then(|entries| entries.get(key))
            else {
                return false;
            };
            let fold = crate::crypto::unicode::fold_path(&entry.path);
            frozen_behind_shadow(summary, dev, key)
                && summary.acts.iter().any(|writer| {
                    writer.dev == dev
                        && !writer.deleted
                        && !writer.folder
                        && crate::crypto::unicode::fold_path(&writer.path) == fold
                })
        })
}

fn p3_copy_took_key_after_crash(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    let Some((pushed, ret)) = p3_first_return(summary, key, act.op) else {
        return false;
    };
    if ret.dev == act.dev || tomb_sent(summary, act.dev, key, act.op, ret.op) {
        return false;
    }
    let held = summary.puts[..pushed]
        .iter()
        .rfind(|put| put.key == key && put.stored && !put.tomb && !put.blob);
    if held.is_none_or(|held| held.blake3 != ret.blake3) {
        return false;
    }
    let copied = summary.acts.iter().any(|made| {
        made.dev == ret.dev
            && !made.kalem
            && !made.renamed
            && !made.deleted
            && !made.folder
            && made.key.as_deref() == Some(key)
            && made.path == ret.path
            && made.op < ret.op
    });
    copied
        && summary.acts.iter().any(|moved| {
            moved.dev == ret.dev
                && moved.renamed
                && !moved.folder
                && moved.key.as_deref() == Some(key)
                && moved.path != ret.path
                && moved.op < ret.op
                && !summary.puts[..pushed].iter().any(|put| {
                    put.dev == ret.dev && put.key == key && put.stored && put.op >= moved.op
                })
                && summary
                    .crashes
                    .iter()
                    .any(|crash| crash.dev == ret.dev && moved.op < crash.op && crash.op <= ret.op)
                && summary.puts.iter().any(|put| {
                    put.dev == ret.dev
                        && put.key != key
                        && put.stored
                        && !put.tomb
                        && put.path == moved.path
                        && summary
                            .log
                            .iter()
                            .rfind(|version| version.key == put.key)
                            .is_some_and(|latest| !latest.tomb)
                })
        })
}

fn p3_copy_survives(summary: &Summary, act: &WriterAct) -> bool {
    let (Some(key), Some(ident)) = (act.key.as_deref(), act.ident.as_deref()) else {
        return false;
    };
    let Some((_, ret)) = p3_first_return(summary, key, act.op) else {
        return false;
    };
    if ret.dev != act.dev || ret.path == act.path {
        return false;
    }
    let reads_copy = |op: usize, copy: &str| {
        summary
            .ident_snaps
            .get(op)
            .and_then(|snaps| snaps.get(act.dev))
            .is_some_and(|files| files.get(copy).is_some_and(|id| id == ident))
    };
    summary.acts.iter().any(|made| {
        made.dev == act.dev
            && made.op < act.op
            && made.key.as_deref() == Some(key)
            && !made.deleted
            && !made.renamed
            && (made.path == ret.path || p3_copy_dodged(summary, key, ident, &made.path, ret))
            && (made.op + 1..=act.op + 1).all(|op| reads_copy(op, &made.path))
    })
}

fn p3_twin_delete(summary: &Summary, act: &WriterAct) -> bool {
    let (Some(key), Some(ident)) = (act.key.as_deref(), act.ident.as_deref()) else {
        return false;
    };
    let snap = |op: usize| {
        summary
            .ident_snaps
            .get(op)
            .and_then(|snaps| snaps.get(act.dev))
    };
    let reads = |op: usize| {
        snap(op).is_some_and(|files| files.get(&act.path).is_some_and(|id| id == ident))
    };
    let elsewhere = |op: usize| {
        snap(op).is_some_and(|files| {
            files
                .iter()
                .any(|(path, id)| id == ident && path != &act.path)
        })
    };
    let Some(born) = (0..=act.op).rev().find(|op| !reads(*op)) else {
        return false;
    };
    let words = |op: usize| -> BTreeSet<Marker> {
        summary
            .snapshots
            .get(op)
            .and_then(|snap| snap.get(act.dev))
            .cloned()
            .unwrap_or_default()
    };
    let after = words(act.op + 1);
    let own: Vec<Marker> = words(act.op)
        .into_iter()
        .filter(|marker| !after.contains(marker))
        .collect();
    (born..=act.op + 1).all(elsewhere)
        && !summary.puts.iter().any(|put| {
            put.dev == act.dev
                && put.key == key
                && put.stored
                && put.path == act.path
                && put.op >= born
        })
        && !summary.batches.iter().any(|batch| {
            batch.dev == act.dev
                && born <= batch.op
                && batch.op <= act.op
                && (batch
                    .writes
                    .iter()
                    .any(|(path, _, id)| path == &act.path && id.as_deref() == Some(ident))
                    || batch.renames.iter().any(|(_, to)| to == &act.path))
        })
        && !summary.remote.values().any(|(_, bytes)| {
            let live = markers_of(bytes);
            own.iter().any(|marker| live.contains(marker))
        })
}
