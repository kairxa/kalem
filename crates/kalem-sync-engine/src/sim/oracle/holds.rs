use super::*;

pub(crate) fn looks_broken(path: &str, bytes: &[u8]) -> bool {
    if std::str::from_utf8(bytes).is_err() {
        return true;
    }
    if !sim_scope(path) {
        return false;
    }
    if path.rsplit('/').next().unwrap_or(path) == "_folder.yaml" {
        return false;
    }
    !bytes.starts_with(b"---")
}

pub(super) fn rot_keys(summary: &Summary) -> BTreeSet<String> {
    summary
        .faults
        .iter()
        .filter(|(_, name, key)| key.is_some() && (name == "corruptrest" || name == "newer"))
        .filter_map(|(_, _, key)| key.clone())
        .collect()
}

pub(super) fn rot_unopenable(
    summary: &Summary,
    dev: usize,
    key: &str,
    rot: &BTreeSet<String>,
) -> bool {
    if !rot.contains(key) {
        return false;
    }
    let held = summary
        .pending
        .get(dev)
        .and_then(|pending| pending.get(key))
        .is_some_and(|hold| hold.as_deref() == Some("unopenable"));
    if !held {
        return false;
    }
    let Some(fault_op) = summary
        .faults
        .iter()
        .filter_map(|(op, name, fault_key)| {
            if name == "corruptrest" && fault_key.as_deref() == Some(key) {
                Some(*op)
            } else {
                None
            }
        })
        .max()
    else {
        return false;
    };
    !summary
        .log
        .iter()
        .any(|version| version.key == key && version.op > fault_op)
}

pub(super) fn frozen_behind_shadow(summary: &Summary, dev: usize, key: &str) -> bool {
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
        if !sim_id_line(path, bytes).is_some_and(|id| id.as_str() == ident) {
            return false;
        }
        if !crate::paths::path_ok(path) {
            return true;
        }
        let Some(group) = groups.get(&crate::crypto::unicode::fold_path(path)) else {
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

pub(super) fn frozen_behind_broken_non_holder(summary: &Summary, dev: usize, key: &str) -> bool {
    if !frozen_labelled(summary, dev, key) {
        return false;
    }
    let ident = key_ident(summary, dev, key);
    let Some(onto) = remote_path_for(summary, key) else {
        return false;
    };
    let fold = crate::crypto::unicode::fold_path(onto);
    let Some(files) = summary.live.get(dev) else {
        return false;
    };
    files.iter().any(|(path, bytes)| {
        crate::crypto::unicode::fold_path(path) == fold
            && looks_broken(path, bytes)
            && sim_id_line(path, bytes).is_some_and(|id| ident.as_deref() != Some(id.as_str()))
            && non_holder(summary, dev, path)
    })
}

pub(super) fn frozen_behind_held_occupant(summary: &Summary, dev: usize, key: &str) -> bool {
    if !frozen_labelled(summary, dev, key) {
        return false;
    }
    let Some(onto) = remote_path_for(summary, key) else {
        return false;
    };
    let fold = crate::crypto::unicode::fold_path(onto);
    let (Some(files), Some(entries), Some(pending)) = (
        summary.live.get(dev),
        summary.entries.get(dev),
        summary.pending.get(dev),
    ) else {
        return false;
    };
    entries.iter().any(|(other, entry)| {
        other != key
            && entry.live.is_some()
            && crate::crypto::unicode::fold_path(&entry.path) == fold
            && files.contains_key(&entry.path)
            && pending
                .get(other)
                .is_some_and(|hold| matches!(hold.as_deref(), Some("unopenable" | "needsupdate")))
    })
}

pub(super) fn frozen_wait_copy_paths(
    world: &World,
    live: &[BTreeMap<String, Vec<u8>>],
    remote: &BTreeMap<String, (String, Vec<u8>)>,
) -> Vec<BTreeMap<String, String>> {
    let opened: BTreeSet<_> = remote.values().map(|(key, _)| key.as_str()).collect();
    let standing: BTreeMap<_, _> = world.remote.file_versions().collect();
    world
        .devices
        .iter()
        .enumerate()
        .map(|(dev, device)| {
            device
                .engine
                .state()
                .pending
                .iter()
                .filter_map(|(key, pending)| {
                    if pending.hold != Some(PendingHold::Frozen)
                        || opened.contains(key.as_str())
                        || standing.get(key).copied() != Some(&pending.version)
                    {
                        return None;
                    }
                    let write = world
                        .write_log()
                        .iter()
                        .rev()
                        .find(|write| &write.key == key && write.version == pending.version)?;
                    let Ok(crate::vault::Opened::File(file)) =
                        crate::vault::open(&world.keys, key, &write.bytes)
                    else {
                        return None;
                    };
                    let peer_has_copy = world.devices.iter().enumerate().any(|(peer, device)| {
                        peer != dev
                            && device.joined
                            && device.engine.state().entries.get(key).is_some_and(|entry| {
                                entry.version == pending.version
                                    && live[peer]
                                        .get(&entry.path)
                                        .is_some_and(|bytes| B3::of(bytes) == file.meta.blake3)
                            })
                    });
                    peer_has_copy.then(|| (key.as_str().to_owned(), file.meta.path))
                })
                .collect()
        })
        .collect()
}

pub(super) fn frozen_behind_unopened_holder(
    summary: &Summary,
    keys: &VaultKeys,
    dev: usize,
    key: &str,
) -> bool {
    if !frozen_labelled(summary, dev, key) {
        return false;
    }
    let Some(onto) = remote_path_for(summary, key).or_else(|| {
        summary
            .frozen_wait_copy_paths
            .get(dev)?
            .get(key)
            .map(String::as_str)
    }) else {
        return false;
    };
    let (Some(files), Some(entries), Some(pending)) = (
        summary.live.get(dev),
        summary.entries.get(dev),
        summary.pending.get(dev),
    ) else {
        return false;
    };
    let fold = crate::crypto::unicode::fold_path(onto);
    files.iter().any(|(path, bytes)| {
        if crate::crypto::unicode::fold_path(path) != fold {
            return false;
        }
        let Some(ident) = sim_id_line(path, bytes) else {
            return false;
        };
        let holder = keys.key_of(path, &crate::model::IdentOf::Id(ident));
        let holder = holder.as_str();
        holder != key
            && !entries.contains_key(holder)
            && !non_holder(summary, dev, path)
            && pending
                .get(holder)
                .is_some_and(|hold| matches!(hold.as_deref(), Some("unopenable" | "needsupdate")))
    })
}

const FROZEN_NOTICE: &str = "the key is frozen behind a held name";

pub(super) const OCCUPIED_NOTICE: &str = "a target is occupied";

pub(super) const PARKED_NOTICE: &str =
    "a file is locked or can't be written; sync retries when it changes";

const BROKEN_NOTICE: &str = "a broken edit stays local";
pub(super) const CASE_FOLDER_NOTICE: &str = "a folder differs from another only by capitals";

pub(super) fn frozen_labelled(summary: &Summary, dev: usize, key: &str) -> bool {
    summary
        .pending
        .get(dev)
        .and_then(|pending| pending.get(key))
        .is_some_and(|hold| hold.as_deref() == Some("frozen"))
        && (key_noticed(summary, dev, key, FROZEN_NOTICE)
            || key_noticed(summary, dev, key, OCCUPIED_NOTICE))
}

fn key_ident(summary: &Summary, dev: usize, key: &str) -> Option<String> {
    summary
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
        })
}

pub(super) fn file_key(
    summary: &Summary,
    keys: &VaultKeys,
    dev: usize,
    path: &str,
    bytes: &[u8],
) -> String {
    match sim_id_line(path, bytes) {
        Some(id) => keys
            .key_of(path, &crate::model::IdentOf::Id(id))
            .as_str()
            .to_owned(),
        None => {
            let at = path_key(summary, dev, path);
            if at.is_empty() {
                keys.key_of(path, &crate::model::IdentOf::NoId)
                    .as_str()
                    .to_owned()
            } else {
                at
            }
        }
    }
}

pub(super) fn locked_key_file(summary: &Summary, keys: &VaultKeys, dev: usize, key: &str) -> bool {
    if !key_noticed(summary, dev, key, PARKED_NOTICE) {
        return false;
    }
    let (Some(locked), Some(files)) = (summary.locked.get(dev), summary.live.get(dev)) else {
        return false;
    };
    locked.iter().any(|path| {
        files
            .get(path)
            .is_some_and(|bytes| file_key(summary, keys, dev, path, bytes) == key)
    })
}

pub(crate) fn unknown_ident(path: &str, bytes: &[u8]) -> bool {
    if !sim_scope(path) {
        return false;
    }
    if looks_broken(path, bytes) {
        return sim_id_line(path, bytes).is_none();
    }
    sim_id_line(path, bytes).is_none()
}

pub(super) fn non_holder(summary: &Summary, dev: usize, path: &str) -> bool {
    let files = summary.live.get(dev).cloned().unwrap_or_default();
    let Some(bytes) = files.get(path) else {
        return false;
    };
    let Some(id) = sim_id_line(path, bytes).map(|id| id.as_str().to_owned()) else {
        return false;
    };
    let entry_paths: BTreeSet<String> = summary
        .entries
        .get(dev)
        .map(|entries| entries.values().map(|entry| entry.path.clone()).collect())
        .unwrap_or_default();
    if entry_paths.contains(path) {
        return false;
    }
    files.iter().any(|(other, bytes)| {
        other != path
            && sim_id_line(other, bytes).map(|id| id.as_str().to_owned()) == Some(id.clone())
    })
}

pub(super) fn path_key(summary: &Summary, dev: usize, path: &str) -> String {
    let entries = summary.entries.get(dev);
    if let Some(key) = entries.and_then(|entries| {
        entries
            .iter()
            .find(|(_, entry)| entry.path == path)
            .map(|(key, _)| key.clone())
    }) {
        return key;
    }
    if dev_insensitive(summary, dev)
        && let Some(key) = entries.and_then(|entries| {
            entries
                .iter()
                .find(|(_, entry)| {
                    crate::crypto::unicode::fold_path(&entry.path)
                        == crate::crypto::unicode::fold_path(path)
                })
                .map(|(key, _)| key.clone())
        })
    {
        return key;
    }
    String::new()
}

pub(super) fn break_left(summary: &Summary, dev: usize, path: &str, ident: Option<&str>) -> bool {
    summary.acts.iter().any(|act| {
        act.broke
            && (ident.is_some_and(|id| act.ident.as_deref() == Some(id))
                || (act.dev == dev && act.path == path))
    })
}

pub(super) fn rewrite_left(summary: &Summary, dev: usize, path: &str, ident: &str) -> bool {
    summary.acts.iter().any(|act| {
        !act.kalem
            && act.dev == dev
            && act.path == path
            && act.ident.as_deref().is_some_and(|id| id != ident)
    })
}

pub(super) fn rename_source_parked(summary: &Summary, path: &str) -> bool {
    summary.batches.iter().any(|batch| {
        batch.renames.iter().any(|(from, to)| {
            to == path
                && summary
                    .locked
                    .get(batch.dev)
                    .is_some_and(|locked| locked.contains(from))
        })
    })
}

pub(super) fn park_tried(summary: &Summary, dev: usize, path: &str) -> bool {
    if !summary
        .locked
        .get(dev)
        .is_some_and(|locked| locked.contains(path))
    {
        return false;
    }
    summary.batches.iter().any(|batch| {
        batch.dev == dev
            && (batch.writes.iter().any(|(p, _, _)| p == path)
                || batch
                    .renames
                    .iter()
                    .any(|(from, to)| from == path || to == path)
                || batch.removes.iter().any(|(p, _, _, _)| p == path))
    })
}

pub(super) fn failed_parked(summary: &Summary, dev: usize, path: &str) -> bool {
    summary
        .entries
        .get(dev)
        .is_some_and(|entries| entries.values().any(|entry| entry.path == path))
        && park_tried(summary, dev, path)
}

pub(super) fn r_key_parked(summary: &Summary, dev: usize, path: &str) -> bool {
    let Some((key, _)) = summary.remote.get(path) else {
        return false;
    };
    if !summary
        .pending
        .get(dev)
        .is_some_and(|pending| pending.contains_key(key))
    {
        return false;
    }
    park_tried(summary, dev, path)
}

pub(super) fn remote_path_for<'a>(summary: &'a Summary, key: &str) -> Option<&'a str> {
    summary
        .remote
        .iter()
        .find(|(_, (k, _))| k == key)
        .map(|(path, _)| path.as_str())
}

pub(super) fn key_noticed(summary: &Summary, dev: usize, key: &str, text: &str) -> bool {
    summary
        .key_notices
        .get(dev)
        .is_some_and(|notices| notices.iter().any(|(k, t)| k == key && t == text))
}

fn held_on(summary: &Summary, dev: usize, key: &str, entry: &EntryInfo) -> bool {
    let Some(ident) = entry.ident.as_deref() else {
        return false;
    };
    let Some(files) = summary.live.get(dev) else {
        return false;
    };
    let fold = crate::crypto::unicode::fold_path(&entry.path);
    let reads_ident = |found: &str, bytes: &[u8]| {
        sim_id_line(found, bytes)
            .as_ref()
            .is_some_and(|id| id.as_str() == ident)
    };
    let broken = key_noticed(summary, dev, key, BROKEN_NOTICE)
        && files.iter().any(|(found, bytes)| {
            looks_broken(found, bytes)
                && reads_ident(found, bytes)
                && break_left(summary, dev, found, Some(ident))
                && (crate::crypto::unicode::fold_path(found) == fold
                    || summary.acts.iter().any(|act| {
                        act.dev == dev
                            && act.renamed
                            && crate::crypto::unicode::fold_path(&act.path)
                                == crate::crypto::unicode::fold_path(found)
                            && act.ident.as_deref() == Some(ident)
                    }))
        });
    let frozen = key_noticed(summary, dev, key, FROZEN_NOTICE)
        && files
            .iter()
            .filter(|(found, bytes)| reads_ident(found, bytes))
            .count()
            >= 2;
    broken || frozen
}

pub(super) fn held_with_notice_on_every_holder(summary: &Summary, key: &str) -> bool {
    let mut holders = 0;
    for dev in 0..summary.live.len() {
        if !summary.joined.get(dev).copied().unwrap_or(true) {
            continue;
        }
        let Some(entry) = summary
            .entries
            .get(dev)
            .and_then(|entries| entries.get(key))
        else {
            continue;
        };
        if entry.live.is_none() {
            continue;
        }
        holders += 1;
        if !held_on(summary, dev, key, entry) {
            return false;
        }
    }
    holders > 0
}
