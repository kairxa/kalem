mod history_checks;
use history_checks::check_history;
mod clock;
pub use clock::STORM_MAX;
use clock::check_clock;
mod history_proof;
pub(super) use history_checks::excused_history_hold;
use history_proof::check_history_proof;
pub use history_proof::{LISTINGS_MAX, LiveOutcome, hp_live_twins, hp_live_twins_with};

mod holds;
use holds::*;
pub(crate) use holds::{looks_broken, unknown_ident};

mod summary;
pub use summary::{EntryInfo, LogVersion, PutInfo, Summary};
pub(super) use summary::{removed_before, standing_predecessor};

use std::collections::{BTreeMap, BTreeSet};

use self::chains::check_chains;
use self::hygiene::{
    check_binding, check_client, check_copy_descent, check_frozen, check_noop, check_order,
    check_parks, check_scans, check_spelling, check_stamps, check_vanish,
};
use self::i1::{check_i1, check_i1b, check_i1c};
use self::i2::check_i2;
use self::layout::{check_bases, check_layout, check_waiting};
use self::p1_p2::{check_p1, check_p2};
use self::p3::check_p3;
use self::p4::check_p4;
use self::removes::check_removes;
use self::renames::check_renames;
use self::tombs::check_tombs;
use self::twins::{check_opaque, check_reids, check_twins};
use super::local;
use crate::model::B3;
use crate::sim::local::{sim_id_line, sim_scope};
use crate::sim::world::{
    AdoptionSeen, AnswerSeen, AskKind, BatchSeen, CrashSeen, DeferralSeen, DropCause, ExemptDrop,
    Marker, PutOpened, PutSeen, RefusalSeen, RequestSeen, ScanSeen, World, WriterAct, markers_of,
};
use crate::state::{Base, PendingHold};
use crate::vault::VaultKeys;
mod chains;
#[cfg(any(test, feature = "vectors", feature = "sim"))]
pub mod history;
mod hygiene;
mod i1;
mod i2;
mod layout;
mod p1_p2;
mod p3;
mod p4;
pub(super) mod read_path;
mod removes;
mod renames;
mod tombs;
mod twins;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Finding {
    pub check: &'static str,
    pub detail: String,
}

#[must_use]
pub fn redact(path: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("p{hash:016x}/{}", path.len())
}

#[must_use]
pub fn check(summary: &Summary, keys: &VaultKeys) -> Vec<Finding> {
    let mut findings = Vec::new();
    findings.extend(check_i1(summary));
    findings.extend(check_i1b(summary));
    findings.extend(check_i1c(summary));
    findings.extend(check_i2(summary, keys));
    findings.extend(check_layout(summary, keys));
    findings.extend(check_bases(summary, keys));
    findings.extend(check_waiting(summary, keys));
    findings.extend(check_removes(summary, keys));
    findings.extend(check_chains(summary));
    findings.extend(check_renames(summary));
    findings.extend(check_tombs(summary));
    findings.extend(check_twins(summary));
    findings.extend(check_reids(summary, keys));
    findings.extend(check_opaque(summary));
    findings.extend(check_p1(summary));
    findings.extend(check_p2(summary));
    findings.extend(check_p3(summary));
    findings.extend(check_p4(summary, keys));
    findings.extend(check_scans(summary));
    findings.extend(check_stamps(summary));
    findings.extend(check_binding(summary, keys));
    findings.extend(check_noop(summary));
    findings.extend(check_parks(summary));
    findings.extend(check_frozen(summary));
    findings.extend(check_order(summary));
    findings.extend(check_spelling(summary));
    findings.extend(check_client(summary));
    findings.extend(check_vanish(summary));
    findings.extend(check_copy_descent(summary));
    findings.extend(summary.read_path_findings.iter().cloned());
    findings.extend(check_history(summary));
    findings.extend(check_history_proof(summary));
    findings.extend(check_clock(summary));
    findings
}

fn stamp_less(a: (u64, &str), b: (u64, &str)) -> bool {
    a.0 < b.0 || (a.0 == b.0 && a.1.as_bytes() < b.1.as_bytes())
}

fn log_version_has_bytes_up_to_eol(
    version: &LogVersion,
    hash: B3,
    forms: Option<&[B3; 2]>,
) -> bool {
    version.blake3.is_some_and(|base| {
        hash == base
            || forms.is_some_and(|forms| forms.contains(&base))
            || version.eol_forms.is_some_and(|forms| forms.contains(&hash))
    })
}

fn descends(
    child_c: u64,
    child_d: &str,
    base: &Option<(u64, String)>,
    from_c: u64,
    from_d: &str,
) -> bool {
    if !stamp_less((from_c, from_d), (child_c, child_d)) {
        return false;
    }
    match base {
        None => true,
        Some((base_c, base_d)) => {
            (*base_c, base_d.as_str()) == (from_c, from_d)
                || stamp_less((from_c, from_d), (*base_c, base_d.as_str()))
        }
    }
}

fn proof_key_linked(
    keys: &crate::vault::VaultKeys,
    batch: &BatchSeen,
    path: &str,
    id: &Option<String>,
    proof: &str,
    chain: Option<&Vec<&LogVersion>>,
    proven: bool,
) -> bool {
    if !proven {
        return false;
    }
    if removes::removed_file_key(keys, path, id) != proof {
        return false;
    }
    let stamps: Vec<(u64, &String)> = batch
        .entries
        .values()
        .filter(|(key, _, _)| key == proof)
        .map(|(_, stamp_c, stamp_d)| (*stamp_c, stamp_d))
        .collect();
    if stamps.is_empty() {
        return true;
    }
    let Some(chain) = chain else {
        return false;
    };
    stamps.iter().any(|(stamp_c, stamp_d)| {
        chain.iter().filter(|version| version.tomb).any(|tomb| {
            tomb.op <= batch.op && chain_has(chain, *stamp_c, stamp_d, tomb.stamp_c, &tomb.stamp_d)
        })
    })
}

fn chain_has(chain: &[&LogVersion], from_c: u64, from_d: &str, to_c: u64, to_d: &str) -> bool {
    let mut want_c = to_c;
    let mut want_d = to_d;
    for _ in 0..chain.len() + 1 {
        if (want_c, want_d) == (from_c, from_d) {
            return true;
        }
        let Some(step) = chain
            .iter()
            .find(|version| version.stamp_c == want_c && version.stamp_d == want_d)
        else {
            return false;
        };
        match &step.base {
            Some((base_c, base_d)) => {
                want_c = *base_c;
                want_d = base_d;
            }
            None => return false,
        }
    }
    false
}

fn move_to_r_path(
    summary: &Summary,
    batch: &BatchSeen,
    key: &str,
    stamp: Option<(u64, &String)>,
    to: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    if key_paths.get(key) != Some(&to) {
        return false;
    }
    let latest = summary
        .log
        .iter()
        .rfind(|version| version.key == key && version.op <= batch.op);
    let r_newer = match stamp {
        Some((stamp_c, stamp_d)) => {
            latest.is_some_and(|latest| latest.stamp_c != stamp_c || latest.stamp_d != *stamp_d)
        }
        None => {
            latest.is_some_and(|latest| latest.dev as usize != batch.dev)
                && !batch.entries.values().any(|entry| entry.0 == key)
        }
    };
    r_newer || grace_settled(summary, batch, to)
}

fn rename_source_key<'a, 'b>(
    summary: &'a Summary,
    batch: &'b BatchSeen,
    from: &str,
) -> Option<(&'a String, Option<(u64, &'b String)>)> {
    let latest = summary
        .acts
        .iter()
        .rfind(|act| act.dev == batch.dev && act.op <= batch.op && act.path == from)?;
    let key = latest.key.as_ref()?;
    let act_op = latest.op;
    let written = summary.batches.iter().any(|other| {
        other.dev == batch.dev
            && other.op > act_op
            && other.op < batch.op
            && other.writes.iter().any(|(path, _, _)| path == from)
    });
    if written {
        return None;
    }
    Some((key, key_stamp(batch, key)))
}

fn key_stamp<'b>(batch: &'b BatchSeen, key: &str) -> Option<(u64, &'b String)> {
    let mut keyed = batch
        .entries
        .values()
        .filter(|entry| entry.0 == *key)
        .map(|(_, stamp_c, stamp_d)| (*stamp_c, stamp_d));
    let first = keyed.next();
    match first {
        Some(stamp) if keyed.next().is_none() => Some(stamp),
        _ => None,
    }
}

fn batch_entry_for<'a>(batch: &'a BatchSeen, from: &str) -> Option<&'a (String, u64, String)> {
    if let Some(keyed) = batch.entries.get(from) {
        return Some(keyed);
    }
    let fold = crate::crypto::unicode::fold_path(from);
    let mut at_fold = batch
        .entries
        .iter()
        .filter(|(path, _)| crate::crypto::unicode::fold_path(path) == fold);
    let (_, first) = at_fold.next()?;
    at_fold.next().is_none().then_some(first)
}

fn grace_settled(summary: &Summary, batch: &BatchSeen, path: &str) -> bool {
    let settled = |first: Option<u64>| {
        first.is_none_or(|t0| batch.at < t0 || batch.at >= t0.saturating_add(60_000))
    };
    let fold = crate::crypto::unicode::fold_path(path);
    let fold_ok = settled(
        summary
            .collision_first
            .get(batch.dev)
            .and_then(|seen| seen.get(&fold))
            .copied(),
    );
    if !fold_ok {
        return false;
    }
    let mut segments: Vec<&str> = path.split('/').collect();
    segments.pop();
    let mut prefix = String::new();
    for (i, segment) in segments.iter().enumerate() {
        if i > 0 {
            prefix.push('/');
        }
        prefix.push_str(segment);
        let dir = crate::crypto::unicode::fold_path(&prefix);
        let dir_ok = settled(
            summary
                .dirsplit_first
                .get(batch.dev)
                .and_then(|seen| seen.get(&dir))
                .copied(),
        );
        if !dir_ok {
            return false;
        }
    }
    true
}

fn tenant_holds(
    summary: &Summary,
    batch: &BatchSeen,
    from: &str,
    key: &str,
    key_paths: &BTreeMap<&str, &str>,
) -> bool {
    if key_paths
        .iter()
        .any(|(other, path)| *other != key && *path == from)
    {
        return true;
    }
    batch.entries.get(from).is_some_and(|(other, _, _)| {
        *other != key
            && summary
                .log
                .iter()
                .any(|version| version.key == *other && !version.tomb && version.op <= batch.op)
    })
}

fn dash_sibling(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = name.rsplit('.').next().unwrap_or(name);
    let base = name.strip_suffix(stem).unwrap_or(name);
    let base = base.strip_suffix('.').unwrap_or(base);
    match base.rfind('-') {
        Some(i) => base[i + 1..].parse::<u64>().is_ok_and(|n| n >= 2),
        None => false,
    }
}

fn dev_insensitive(summary: &Summary, dev: usize) -> bool {
    summary.insensitive.get(dev).copied().unwrap_or(false)
}

fn held_key_version(summary: &Summary, tomb: &LogVersion, path: &str, op: usize) -> bool {
    summary
        .hash_snaps
        .get(op)
        .and_then(|snap| snap.get(tomb.dev as usize))
        .and_then(|files| files.get(path))
        .is_some_and(|hash| {
            summary.log.iter().any(|version| {
                !version.tomb
                    && version.key == tomb.key
                    && version.seq < tomb.seq
                    && version.blake3 == Some(*hash)
            })
        })
}

fn tomb_path_meets(summary: &Summary, tomb: &LogVersion, path: &str, linked: bool) -> bool {
    path == tomb.path
        || (linked
            && dev_insensitive(summary, tomb.dev as usize)
            && crate::crypto::unicode::fold_path(path)
                == crate::crypto::unicode::fold_path(&tomb.path))
}

fn is_ancestor_dir(dir: &str, path: &str) -> bool {
    path.len() > dir.len() && path.starts_with(dir) && path.as_bytes().get(dir.len()) == Some(&b'/')
}

struct WriterOpWindow<'a> {
    dev: u8,
    key: &'a str,
    prev_path: &'a str,
    prev_markers: &'a BTreeSet<Marker>,
    prev_op: usize,
    prev_blake: Option<B3>,
    next_path: &'a str,
    next_op: usize,
    next_blake: Option<B3>,
}

fn markerless_byte_touch(summary: &Summary, window: &WriterOpWindow<'_>, act: &WriterAct) -> bool {
    if !act.added.is_empty()
        || act.created
        || act.renamed
        || act.deleted
        || act.folder
        || act.kalem
        || act.broke
        || act.key.as_deref() != Some(window.key)
    {
        return false;
    }
    let before = summary
        .hash_snaps
        .get(act.op)
        .and_then(|snaps| snaps.get(window.dev as usize))
        .and_then(|hashes| hashes.get(&act.path));
    let after = summary
        .hash_snaps
        .get(act.op + 1)
        .and_then(|snaps| snaps.get(window.dev as usize))
        .and_then(|hashes| hashes.get(&act.path));
    match (before, after) {
        (Some(before), Some(after)) => {
            before != after
                && window.next_blake == Some(*after)
                && window.prev_blake != Some(*after)
        }
        _ => false,
    }
}

fn writer_op_unadopted(summary: &Summary, window: WriterOpWindow<'_>) -> bool {
    let WriterOpWindow {
        dev,
        key,
        prev_path,
        prev_markers,
        prev_op,
        next_path,
        next_op,
        ..
    } = window;
    summary.acts.iter().any(|act| {
        let path_matched = act.path == next_path
            || act.path == prev_path
            || (dev_insensitive(summary, dev as usize)
                && (crate::crypto::unicode::fold_path(&act.path)
                    == crate::crypto::unicode::fold_path(next_path)
                    || crate::crypto::unicode::fold_path(&act.path)
                        == crate::crypto::unicode::fold_path(prev_path)));
        if act.dev as u8 != dev || (!path_matched && act.key.as_deref() != Some(key)) {
            return false;
        }
        if act.op > prev_op && act.op <= next_op {
            return true;
        }
        if act.op > prev_op || act.deleted {
            return false;
        }
        (!act.added.is_empty() && act.added.difference(prev_markers).next().is_some())
            || ((act.created || act.renamed) && prev_path != act.path && path_matched)
            || markerless_byte_touch(summary, &window, act)
    })
}

fn tomb_sent(summary: &Summary, dev: usize, key: &str, from_op: usize, to_op: usize) -> bool {
    summary.puts.iter().any(|put| {
        put.dev == dev
            && put.tomb
            && put.stored
            && put.key == key
            && from_op <= put.op
            && put.op <= to_op
    })
}

pub(super) fn rename_leaves_fold(renamed: &WriterAct) -> bool {
    use crate::crypto::unicode::fold_path;
    renamed
        .from
        .as_deref()
        .is_some_and(|from| fold_path(from) != fold_path(&renamed.path))
}

fn p3_rename_move_evidence(
    summary: &Summary,
    act: &WriterAct,
    renamed: &WriterAct,
    sender: usize,
    at_op: usize,
    at_path: &str,
) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    if renamed.dev != sender
        || !renamed.renamed
        || renamed.op > at_op
        || !rename_leaves_fold(renamed)
    {
        return false;
    }
    if !renamed.folder {
        return renamed.key.as_deref() == Some(key) && renamed.path == at_path;
    }
    let Some(from) = renamed.from.as_deref() else {
        return false;
    };
    let Some(ident) = act.ident.as_deref() else {
        return false;
    };
    let under = |dir: &str, snap: Option<&BTreeMap<String, String>>| {
        snap.is_some_and(|paths| {
            paths
                .iter()
                .any(|(path, id)| id == ident && path.starts_with(&format!("{dir}/")))
        })
    };
    at_path.starts_with(&format!("{}/", renamed.path))
        && under(
            from,
            summary
                .ident_snaps
                .get(renamed.op)
                .and_then(|snaps| snaps.get(sender)),
        )
        && under(
            &renamed.path,
            summary
                .ident_snaps
                .get(renamed.op + 1)
                .and_then(|snaps| snaps.get(sender)),
        )
}

fn p3_live_backing(put: &PutInfo) -> bool {
    put.stored && !put.tomb && !put.blob && !put.unopenable
}

fn p3_first_return<'a>(summary: &'a Summary, key: &str, op: usize) -> Option<(usize, &'a PutInfo)> {
    let tombed = summary
        .puts
        .iter()
        .position(|put| put.key == key && put.tomb && put.stored && put.op >= op);
    summary.puts.iter().enumerate().find(|(at, put)| {
        put.key == key
            && p3_live_backing(put)
            && put.op >= op
            && tombed.is_none_or(|tomb| *at > tomb)
    })
}

fn p3_dodge_of(pushed: &str, target: &str) -> bool {
    let (vstem, vext) = pushed.rsplit_once('.').unwrap_or((pushed, ""));
    let (wstem, wext) = target.rsplit_once('.').unwrap_or((target, ""));
    if vext != wext || vstem.len() <= wstem.len() {
        return false;
    }
    let Some(rest) = vstem.strip_prefix(wstem) else {
        return false;
    };
    let Some(num) = rest.strip_prefix('-') else {
        return false;
    };
    !num.is_empty() && num.chars().all(|c| c.is_ascii_digit())
}

fn p3_writer_rename_unsent(summary: &Summary, act: &WriterAct, key: &str, pushed: usize) -> bool {
    let moved = &summary.puts[pushed];
    summary.acts.iter().any(|renamed| {
        p3_rename_move_evidence(summary, act, renamed, moved.dev, moved.op, &moved.path)
            && !summary.puts.iter().enumerate().any(|(sent, version)| {
                version.dev == moved.dev
                    && version.key == key
                    && version.stored
                    && version.op >= renamed.op
                    && sent < pushed
            })
    })
}

fn p3_descends(summary: &Summary, key: &str, from: usize, to: usize) -> bool {
    let target = (summary.puts[to].stamp_c, summary.puts[to].stamp_d.clone());
    let mut at = from;
    for _ in 0..summary.puts.len() {
        let Some(base) = summary.puts[at].base.clone() else {
            return false;
        };
        if base == target {
            return true;
        }
        let Some(next) = summary.puts.iter().position(|put| {
            put.key == key
                && put.stored
                && !put.tomb
                && !put.blob
                && (put.stamp_c, put.stamp_d.clone()) == base
        }) else {
            return false;
        };
        at = next;
    }
    false
}

fn at_entry_path(summary: &Summary, dev: usize, path: &str) -> bool {
    summary
        .entries
        .get(dev)
        .is_some_and(|entries| entries.values().any(|entry| entry.path == path))
}

fn unknown_stays(summary: &Summary, dev: usize, path: &str) -> bool {
    summary
        .live
        .get(dev)
        .and_then(|files| files.get(path))
        .is_some_and(|bytes| {
            !at_entry_path(summary, dev, path)
                && (unknown_ident(path, bytes)
                    || summary
                        .locked
                        .get(dev)
                        .is_some_and(|set| set.contains(path)))
        })
}

fn first_sync_removed_tombed(summary: &Summary, act: &WriterAct, answer_op: usize) -> bool {
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    summary
        .log
        .iter()
        .rfind(|version| version.key == key)
        .is_some_and(|latest| {
            latest.tomb && latest.dev as usize != act.dev && latest.op <= answer_op
        })
        && !summary
            .puts
            .iter()
            .any(|put| put.key == key && put.stored && !put.tomb && put.op >= answer_op)
        && summary.batches.iter().any(|batch| {
            batch.dev == act.dev
                && batch.op == answer_op
                && batch
                    .removes
                    .iter()
                    .any(|(path, _, _, proof)| path == &act.path && proof == key)
        })
        && summary.entries.iter().enumerate().all(|(dev, entries)| {
            !summary.joined.get(dev).copied().unwrap_or(true)
                || !entries.get(key).is_some_and(|entry| entry.live.is_some())
        })
}

fn ours_first_stored(summary: &Summary, act: &WriterAct) -> Option<usize> {
    let key = act.key.as_deref()?;
    summary
        .puts
        .iter()
        .filter(|own| {
            own.dev == act.dev && own.stored && !own.tomb && own.key == key && own.op >= act.op
        })
        .map(|own| own.op)
        .min()
}

fn put_seq(summary: &Summary, put: &PutInfo) -> usize {
    summary
        .log
        .iter()
        .find(|own| own.key == put.key && own.stamp_c == put.stamp_c && own.stamp_d == put.stamp_d)
        .map(|own| own.seq)
        .unwrap_or_else(|| {
            summary
                .log
                .iter()
                .position(|version| {
                    version.key == put.key && version.dev == put.dev as u8 && version.op == put.op
                })
                .unwrap_or(usize::MAX)
        })
}

fn ours_first_seq(summary: &Summary, act: &WriterAct) -> Option<usize> {
    let key = act.key.as_deref()?;
    summary
        .puts
        .iter()
        .filter(|own| {
            own.dev == act.dev && own.stored && !own.tomb && own.key == key && own.op >= act.op
        })
        .map(|own| put_seq(summary, own))
        .min()
}

fn free_name_of(name: &str, dodge: &str) -> bool {
    let (dir, file) = name.rsplit_once('/').unwrap_or(("", name));
    let (dodge_dir, dodge_file) = dodge.rsplit_once('/').unwrap_or(("", dodge));
    if dir != dodge_dir {
        return false;
    }
    let (stem, ext) = file
        .rsplit_once('.')
        .map_or((file, None), |(s, e)| (s, Some(e)));
    let (dodge_stem, dodge_ext) = dodge_file
        .rsplit_once('.')
        .map_or((dodge_file, None), |(s, e)| (s, Some(e)));
    ext == dodge_ext
        && dodge_stem
            .strip_prefix(stem)
            .and_then(|rest| rest.strip_prefix('-'))
            .and_then(|n| n.parse::<u64>().ok())
            .is_some_and(|n| n >= 2)
}

fn fold_held_before(summary: &Summary, key: &str, path: &str, put: &PutInfo) -> bool {
    let seq = put_seq(summary, put);
    let fold = crate::crypto::unicode::fold_path(path);
    summary.log.iter().any(|version| {
        !version.tomb
            && version.key != key
            && version.seq < seq
            && crate::crypto::unicode::fold_path(&version.path) == fold
    })
}

fn same_tick_race_followed(summary: &Summary, act: &WriterAct, put: &PutInfo, live: &str) -> bool {
    if !act.renamed || !act.kalem || put.path != live {
        return false;
    }
    let Some(key) = act.key.as_deref() else {
        return false;
    };
    let rival_moved_first = summary.acts.iter().any(|rival| {
        rival.dev == put.dev
            && rival.kalem
            && rival.renamed
            && rival.key.as_deref() == Some(key)
            && rival.op <= act.op
    });
    if !rival_moved_first {
        return false;
    }
    summary.puts.iter().any(|own| {
        own.dev == act.dev
            && own.key == key
            && !own.stored
            && !own.lost
            && !own.tomb
            && !own.blob
            && !own.unopenable
            && own.at == put.at
            && own.stamp_c == put.stamp_c
    })
}

fn writer_act_at_key(summary: &Summary, put: &PutInfo) -> bool {
    summary.acts.iter().any(|act| {
        act.dev == put.dev
            && !act.deleted
            && act.key.as_deref() == Some(put.key.as_str())
            && act.op <= put.op
    })
}

fn placement_echo(summary: &Summary, put: &PutInfo) -> bool {
    summary.batches.iter().any(|batch| {
        batch.dev == put.dev
            && batch.op <= put.op
            && batch.renames.iter().any(|(from, to)| {
                to == &put.path
                    && batch
                        .entries
                        .get(from)
                        .is_some_and(|(key, _, _)| key == &put.key)
            })
    })
}

fn order_prev_fold(summary: &Summary, put: &PutInfo) -> Option<String> {
    let landed = summary
        .log
        .iter()
        .find(|own| own.key == put.key && own.stamp_c == put.stamp_c && own.stamp_d == put.stamp_d)
        .map(|own| own.seq);
    let prev = match landed {
        Some(at) => summary
            .log
            .iter()
            .rfind(|version| version.key == put.key && version.seq < at),
        None => summary
            .log
            .iter()
            .rfind(|version| version.key == put.key && version.op < put.op),
    };
    match prev {
        Some(version) if !version.tomb => Some(crate::crypto::unicode::fold_path(&version.path)),
        _ => None,
    }
}
