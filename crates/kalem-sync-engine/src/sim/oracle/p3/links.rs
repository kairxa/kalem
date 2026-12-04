use super::*;

fn same_file_path(summary: &Summary, dev: usize, a: &str, b: &str) -> bool {
    use crate::crypto::unicode::fold_path;
    a == b || (dev_insensitive(summary, dev) && fold_path(a) == fold_path(b))
}

pub(super) fn p3_act_names_key(summary: &Summary, act: &WriterAct, writer: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    if writer.key.as_deref() == Some(key) {
        return true;
    }
    let Some(ident) = act.ident.as_ref() else {
        return false;
    };
    writer.ident.is_none()
        && !writer.folder
        && !writer.renamed
        && !writer.deleted
        && summary
            .ident_snaps
            .get(writer.op)
            .and_then(|snap| snap.get(writer.dev))
            .and_then(|files| files.get(&writer.path))
            == Some(ident)
        && summary.adoptions.iter().any(|adopted| {
            adopted.dev == writer.dev
                && adopted.op >= writer.op
                && same_file_path(summary, writer.dev, &adopted.path, &writer.path)
        })
}

pub(super) fn p3_tomb_holders(summary: &Summary, key: &str) -> Option<Vec<usize>> {
    if !summary
        .log
        .iter()
        .rfind(|version| version.key == key)
        .is_some_and(|latest| latest.tomb)
    {
        return None;
    }
    Some(
        summary
            .entries
            .iter()
            .enumerate()
            .filter(|(dev, entries)| {
                summary.joined.get(*dev).copied().unwrap_or(true)
                    && entries.get(key).is_some_and(|entry| entry.live.is_some())
            })
            .map(|(dev, _)| dev)
            .collect(),
    )
}

pub(super) fn p3_tomb_parked_on_lock(summary: &Summary, act: &WriterAct) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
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
            let at_entry = |path: &str| same_file_path(summary, dev, path, &entry.path);
            summary.live.get(dev).is_some_and(|files| {
                files.keys().any(|path| {
                    at_entry(path)
                        && summary
                            .locked
                            .get(dev)
                            .is_some_and(|locked| locked.contains(path))
                })
            }) && summary
                .pending
                .get(dev)
                .is_some_and(|pending| pending.contains_key(key))
                && summary.batches.iter().any(|batch| {
                    batch.dev == dev
                        && batch.op >= act.op
                        && batch
                            .removes
                            .iter()
                            .any(|(path, _, _, proof)| proof == key && at_entry(path))
                })
        })
}

pub(super) fn p3_copy_dodged(
    summary: &Summary,
    key: &str,
    ident: &str,
    copy: &str,
    ret: &PutInfo,
) -> bool {
    free_name_of(copy, &ret.path)
        && fold_held_before(summary, key, copy, ret)
        && summary.batches.iter().any(|batch| {
            batch.dev == ret.dev
                && (batch.op, batch.at) <= (ret.op, ret.at)
                && batch
                    .renames
                    .iter()
                    .any(|(from, to)| from == copy && *to == ret.path)
                && batch.sources.get(copy).is_some_and(|(hash, id)| {
                    id.as_deref() == Some(ident) && ret.blake3 == Some(*hash)
                })
        })
}
