use super::*;

pub(super) fn check_scans(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let Some((at, _)) = summary.quiesce_at else {
        return findings;
    };
    let floor = summary.now.saturating_sub(183_000);
    for dev in 0..summary.live.len() {
        if !summary.joined.get(dev).copied().unwrap_or(true) {
            continue;
        }
        let total = summary
            .scans
            .iter()
            .skip(at)
            .filter(|scan| scan.dev == dev)
            .count();
        if total > 40 {
            findings.push(Finding {
                check: "scans",
                detail: format!("d{dev} scanned {total} in quiescence"),
            });
        }
        let final_scans = summary
            .scans
            .iter()
            .filter(|scan| scan.dev == dev && scan.at >= floor)
            .count();
        let allowed = match (summary.hosted, read_history_head(summary, dev, floor)) {
            (true, true) => 3,
            (true, false) => 1,
            (false, _) => 4,
        };
        if final_scans > allowed {
            findings.push(Finding {
                check: "scans",
                detail: format!("d{dev} scanned {final_scans} past rest"),
            });
        }
    }
    findings
}

fn read_history_head(summary: &Summary, dev: usize, at: u64) -> bool {
    summary.requests.iter().any(|request| {
        request.dev == dev
            && request.at >= at
            && request.lane == crate::model::Lane::Reads
            && request
                .key
                .as_deref()
                .is_some_and(|key| key.starts_with("h/"))
    })
}

pub(super) fn check_stamps(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut seen = BTreeSet::new();
    let mut dup = 0;
    for version in &summary.log {
        if !seen.insert((version.stamp_d.clone(), version.stamp_c)) {
            dup += 1;
        }
    }
    if dup > 0 {
        findings.push(Finding {
            check: "X-stamp",
            detail: format!("{dup} stamps reused"),
        });
    }
    let mut by_key: BTreeMap<&str, Vec<&LogVersion>> = BTreeMap::new();
    for version in &summary.log {
        by_key
            .entry(version.key.as_str())
            .or_default()
            .push(version);
    }
    let mut bad_order = 0;
    let mut bad_base = 0;
    for chain in by_key.values() {
        for pair in chain.windows(2) {
            let (prev, next) = (pair[0], pair[1]);
            if !stamp_less((prev.stamp_c, &prev.stamp_d), (next.stamp_c, &next.stamp_d)) {
                bad_order += 1;
            }
        }
        for at in 1..chain.len() {
            let next = chain[at];
            let Some((base_c, base_d)) = &next.base else {
                continue;
            };
            let base = (*base_c, base_d.as_str());
            let standing = standing_predecessor(summary, chain, at);
            let on_standing =
                standing.is_some_and(|prev| base == (prev.stamp_c, prev.stamp_d.as_str()));
            let on_removed = chain[..at]
                .iter()
                .filter(|prev| standing.is_none_or(|standing| prev.seq > standing.seq))
                .any(|prev| {
                    removed_before(summary, prev.seq, next.seq)
                        && base == (prev.stamp_c, prev.stamp_d.as_str())
                });
            if !on_standing && !on_removed {
                bad_base += 1;
            }
        }
        if let Some(first) = chain.first()
            && first.base.is_some()
        {
            bad_base += 1;
        }
    }
    if bad_order > 0 {
        findings.push(Finding {
            check: "X-stamp",
            detail: format!("{bad_order} stamps out of order"),
        });
    }
    if bad_base > 0 {
        findings.push(Finding {
            check: "X-base",
            detail: format!("{bad_base} bases off the chain"),
        });
    }
    findings
}

pub(super) fn check_binding(summary: &Summary, keys: &VaultKeys) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for version in &summary.log {
        let Some(id) = version.key.strip_prefix("f/") else {
            continue;
        };
        match &version.ident {
            Some(ident) => {
                let want = format!("f/{}", crate::crypto::ids::iid(&keys.ident, ident));
                if want != version.key {
                    bad += 1;
                }
            }
            None => {
                let want = format!("f/{}", crate::crypto::ids::oid(&keys.name, &version.path));
                if want != version.key {
                    let _ = id;
                    bad += 1;
                }
            }
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "X-bind",
            detail: format!("{bad} objects off their key"),
        });
    }
    findings
}

pub(super) fn check_noop(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for (i, put) in summary.puts.iter().enumerate() {
        if put.blob || put.tomb || put.unopenable || !put.stored {
            continue;
        }
        let Some(hash) = put.blake3 else {
            continue;
        };
        let own = summary.log.iter().position(|version| {
            version.key == put.key
                && version.dev == put.dev as u8
                && version.op == put.op
                && version.path == put.path
        });
        let held = summary
            .log
            .iter()
            .enumerate()
            .rfind(|(at, version)| {
                version.key == put.key
                    && own.map_or(version.op <= put.op, |pos| {
                        *at < pos && !removed_before(summary, version.seq, summary.log[pos].seq)
                    })
            })
            .map(|(_, version)| version);
        let Some(held) = held else {
            continue;
        };
        if held.tomb || held.path != put.path || held.blake3 != Some(hash) {
            continue;
        }
        let resend = summary.puts[..i]
            .iter()
            .any(|prev| prev.key == put.key && prev.sealed_hash == put.sealed_hash);
        if !resend && !consented_restamp(summary, i) {
            bad += 1;
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "X-noop",
            detail: format!("{bad} no-op PUTs"),
        });
    }
    findings
}

fn consented_restamp(summary: &Summary, i: usize) -> bool {
    let put = &summary.puts[i];
    summary.answers.iter().any(|answer| {
        answer.dev == put.dev
            && answer.ask == super::super::world::AskKind::OlderCopy
            && answer.choice == crate::engine::Choice::UploadOlder
            && answer.keys.iter().any(|key| key == &put.key)
            && answer.op <= put.op
            && !summary.puts[..i].iter().any(|prev| {
                prev.dev == put.dev && prev.key == put.key && prev.stored && prev.op >= answer.op
            })
    })
}

pub(super) fn check_parks(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for refusal in &summary.refusals {
        let lane = match refusal.lane {
            crate::model::Lane::Reads => "reads",
            crate::model::Lane::Writes => "writes",
        };
        for request in &summary.requests {
            if request.dev != refusal.dev || request.op <= refusal.op {
                continue;
            }
            let same_lane = match request.lane {
                crate::model::Lane::Reads => lane == "reads",
                crate::model::Lane::Writes => lane == "writes",
            };
            if !same_lane {
                continue;
            }
            let same_key = match (&refusal.key, &request.key) {
                (Some(a), Some(b)) => a == b,
                (None, None) => true,
                _ => false,
            };
            if !same_key {
                continue;
            }
            let updated = summary
                .updates
                .iter()
                .any(|(op, dev)| *dev == refusal.dev && *op > refusal.op && *op <= request.op);
            if updated {
                continue;
            }
            let lost = summary.crashes.iter().any(|crash| {
                crash.dev == refusal.dev
                    && crash.lost_state
                    && crash.op > refusal.op
                    && crash.op <= request.op
            });
            if lost {
                continue;
            }
            let raised = summary.maxes.iter().any(|(op, max)| {
                if *op <= refusal.op || *op > request.op {
                    return false;
                }
                match (refusal.max, max) {
                    (Some(_), None) => true,
                    (Some(was), Some(now)) => *now > was,
                    (None, Some(_)) => true,
                    (None, None) => false,
                }
            });
            if raised {
                continue;
            }
            bad += 1;
            break;
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "X-park",
            detail: format!("{bad} parks resent too soon"),
        });
    }
    findings
}

fn frozen_winner_bytes(
    summary: &Summary,
    put: &PutInfo,
    scan: &ScanSeen,
    mates: &[&String],
) -> bool {
    let Some(smallest) = mates.iter().min() else {
        return false;
    };
    if put.path == ***smallest {
        return false;
    }
    let Some(id_line) = put.id_line.as_ref() else {
        return false;
    };
    let snaps = &summary.ident_snaps;
    let clamped = scan.op.min(snaps.len().saturating_sub(1));
    snaps
        .get(clamped)
        .and_then(|snap| snap.get(put.dev))
        .is_some_and(|paths| {
            paths.get(*smallest).is_some_and(|at| at == id_line)
                && paths.get(&put.path).is_none_or(|at| at != id_line)
        })
}

fn frozen_onesided_uncontested(
    summary: &Summary,
    put_idx: usize,
    put: &PutInfo,
    scan: &ScanSeen,
    mates: &[&String],
) -> bool {
    let fold = crate::crypto::unicode::fold_path(&put.path);
    let contested = summary.puts[..put_idx]
        .iter()
        .enumerate()
        .any(|(at, before)| {
            !before.blob
                && !before.tomb
                && crate::crypto::unicode::fold_path(&before.path) == fold
                && before.key < put.key
                && !summary.puts[at + 1..put_idx]
                    .iter()
                    .any(|tomb| tomb.tomb && tomb.stored && tomb.key == before.key)
        });
    if contested {
        return false;
    }
    let Some(id_line) = put.id_line.as_ref() else {
        return false;
    };
    let own_key = summary
        .entries
        .get(put.dev)
        .and_then(|entries| entries.get(&put.key))
        .is_some_and(|entry| entry.ident.as_deref() == Some(id_line.as_str()));
    if !own_key {
        return false;
    }
    let snaps = &summary.ident_snaps;
    let clamped = scan.op.min(snaps.len().saturating_sub(1));
    let Some(paths) = snaps.get(clamped).and_then(|snap| snap.get(put.dev)) else {
        return false;
    };
    let dir = put.path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
    let own_dir = mates.iter().any(|mate| {
        paths.get(*mate).is_some_and(|at| at == id_line)
            && mate.rsplit_once('/').map(|(d, _)| d).unwrap_or("") == dir
    });
    if own_dir {
        return true;
    }
    summary.puts[..put_idx].iter().any(|before| {
        !before.blob && before.path.rsplit_once('/').map(|(d, _)| d).unwrap_or("") == dir
    })
}

fn frozen_group_winner(
    summary: &Summary,
    put_idx: usize,
    put: &PutInfo,
    scan: &ScanSeen,
    mates: &[&String],
) -> bool {
    let Some(smallest) = mates.iter().min() else {
        return false;
    };
    if put.path != ***smallest {
        return false;
    }
    let clamped = scan.op.min(summary.hash_snaps.len().saturating_sub(1));
    let own_bytes = summary
        .hash_snaps
        .get(clamped)
        .and_then(|snap| snap.get(put.dev))
        .and_then(|paths| paths.get(&put.path))
        .is_some_and(|hash| put.blake3.as_ref() == Some(hash));
    let own_key = if sim_scope(&put.path) {
        put.ident == put.id_line
    } else {
        put.ident.is_none()
    };
    if !own_bytes || !own_key {
        return false;
    }
    let fold = crate::crypto::unicode::fold_path(&put.path);
    let other_twin =
        |path: &str| path != put.path && crate::crypto::unicode::fold_path(path) == fold;
    let entry_names_a_twin = summary.batches.iter().any(|batch| {
        batch.dev == put.dev
            && (batch.op, batch.at) <= (put.op, put.at)
            && batch.entries.keys().any(|path| other_twin(path))
    }) || summary.puts[..put_idx]
        .iter()
        .any(|before| before.dev == put.dev && !before.blob && other_twin(&before.path));
    !entry_names_a_twin
        && !summary.log.iter().any(|version| {
            version.key != put.key
                && version.op <= put.op
                && crate::crypto::unicode::fold_path(&version.path) == fold
                && put.sighted.contains(&version.key)
        })
}

pub(super) fn check_frozen(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for (put_idx, put) in summary.puts.iter().enumerate() {
        if put.blob || put.tomb || put.unopenable {
            continue;
        }
        if !crate::paths::path_ok(&put.path) {
            bad += 1;
            continue;
        }
        let scan = summary
            .scans
            .iter()
            .rfind(|scan| scan.dev == put.dev && scan.op <= put.op);
        if let Some(scan) = scan {
            let fold = crate::crypto::unicode::fold_path(&put.path);
            let mates: Vec<&String> = scan
                .files
                .iter()
                .filter(|path| crate::crypto::unicode::fold_path(path) == fold)
                .collect();
            if mates.len() > 1
                && !frozen_winner_bytes(summary, put, scan, &mates)
                && !frozen_onesided_uncontested(summary, put_idx, put, scan, &mates)
                && !frozen_group_winner(summary, put_idx, put, scan, &mates)
            {
                bad += 1;
            }
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "X-frozen",
            detail: format!("{bad} PUTs for frozen keys"),
        });
    }
    findings
}

fn order_own_seq(summary: &Summary, put: &PutInfo) -> usize {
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

fn order_vacater_confirmed(
    summary: &Summary,
    vacater: &PutInfo,
    fold: &str,
    own_seq: usize,
) -> bool {
    let landed_before = summary.log.iter().any(|version| {
        version.key == vacater.key
            && version.stamp_c == vacater.stamp_c
            && version.stamp_d == vacater.stamp_d
            && version.seq < own_seq
    });
    if landed_before {
        return true;
    }
    match summary
        .log
        .iter()
        .rfind(|version| version.key == vacater.key && version.seq < own_seq)
    {
        None => false,
        Some(version) => version.tomb || crate::crypto::unicode::fold_path(&version.path) != fold,
    }
}

fn order_cycle_excused(put: &PutInfo, jumped: &[&PutInfo], fold: &str) -> bool {
    jumped.iter().all(|vacater| {
        put.key.as_str() < vacater.key.as_str()
            && vacater.op == put.op
            && !vacater.tomb
            && vacater.stored
            && crate::crypto::unicode::fold_path(&vacater.path) != fold
    })
}

fn claim_fold_looked_free(summary: &Summary, put: &PutInfo, fold: &str) -> bool {
    let mut planned = false;
    for batch in &summary.batches {
        if batch.dev != put.dev || batch.op != put.op {
            continue;
        }
        planned = true;
        let taken = batch.entries.iter().any(|(path, (key, _, _))| {
            key != &put.key && crate::crypto::unicode::fold_path(path) == fold
        });
        if taken {
            return false;
        }
    }
    planned
}

fn order_converged_retry(summary: &Summary, claim: &PutInfo, vacater: &PutInfo) -> bool {
    if vacater.op == claim.op && !vacater.stored && !vacater.lost {
        return summary.puts.iter().any(|retry| {
            retry.dev == vacater.dev
                && retry.key == vacater.key
                && retry.tomb == vacater.tomb
                && retry.path == vacater.path
                && retry.stored
                && retry.op >= vacater.op
        });
    }
    if vacater.op == claim.op && vacater.stored {
        return summary.puts.iter().any(|attempt| {
            attempt.dev == vacater.dev
                && attempt.key == vacater.key
                && attempt.tomb == vacater.tomb
                && attempt.path == vacater.path
                && !attempt.stored
                && !attempt.lost
                && attempt.op == claim.op
        });
    }
    false
}

fn order_rejected_retry_clears(summary: &Summary, vacater: &PutInfo, fold: &str) -> bool {
    if vacater.stored || vacater.lost {
        return false;
    }
    let Some(retry) = summary.puts.iter().find(|retry| {
        retry.dev == vacater.dev
            && retry.key == vacater.key
            && retry.tomb == vacater.tomb
            && retry.path == vacater.path
            && retry.stored
            && retry.op >= vacater.op
    }) else {
        return false;
    };
    let vacates = if retry.tomb {
        crate::crypto::unicode::fold_path(&retry.path) == fold
    } else {
        order_prev_fold(summary, retry).as_deref() == Some(fold)
            && crate::crypto::unicode::fold_path(&retry.path) != fold
    };
    !vacates
}

pub(super) fn check_order(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for put in summary
        .puts
        .iter()
        .filter(|put| !put.tomb && !put.blob && !put.unopenable)
    {
        let own_seq = order_own_seq(summary, put);
        let prev = summary
            .log
            .iter()
            .rfind(|version| version.key == put.key && version.seq < own_seq);
        let claim = match prev {
            None => true,
            Some(prev) => {
                !prev.tomb
                    && crate::crypto::unicode::fold_path(&prev.path)
                        != crate::crypto::unicode::fold_path(&put.path)
            }
        };
        if !claim || !put.stored {
            continue;
        }
        let fold = crate::crypto::unicode::fold_path(&put.path);
        let free = claim_fold_looked_free(summary, put, &fold);
        let mut jumped: Vec<&PutInfo> = Vec::new();
        for vacater in summary.puts.iter().filter(|other| {
            other.dev == put.dev && other.key != put.key && !other.blob && !other.unopenable
        }) {
            let vacates = if vacater.tomb {
                crate::crypto::unicode::fold_path(&vacater.path) == fold
            } else {
                order_prev_fold(summary, vacater).as_deref() == Some(fold.as_str())
                    && crate::crypto::unicode::fold_path(&vacater.path) != fold
            };
            if !vacates || vacater.op > put.op {
                continue;
            }
            if !order_vacater_confirmed(summary, vacater, &fold, own_seq) {
                if free && !vacater.stored && !vacater.lost {
                    continue;
                }
                if order_converged_retry(summary, put, vacater) {
                    continue;
                }
                if order_rejected_retry_clears(summary, vacater, &fold) {
                    continue;
                }
                jumped.push(vacater);
            }
        }
        if !jumped.is_empty() && !order_cycle_excused(put, &jumped, &fold) {
            bad += 1;
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "X-order",
            detail: format!("{bad} claims jump the queue"),
        });
    }
    findings
}

pub(super) fn check_spelling(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for put in summary
        .puts
        .iter()
        .filter(|put| put.dev == 0 && !put.blob && !put.tomb && !put.unopenable)
    {
        let landed = summary
            .log
            .iter()
            .position(|v| v.key == put.key && v.stamp_c == put.stamp_c && v.stamp_d == put.stamp_d);
        let mut segments: Vec<&str> = put.path.split('/').collect();
        segments.pop();
        let mut prefix = String::new();
        for (i, segment) in segments.iter().enumerate() {
            if i > 0 {
                prefix.push('/');
            }
            prefix.push_str(segment);
            let fold = crate::crypto::unicode::fold_path(&prefix);
            let mut live: BTreeMap<&str, &str> = BTreeMap::new();
            for (pos, version) in summary.log.iter().enumerate().filter(|(_, v)| !v.tomb) {
                let dir = version.path.rsplit_once('/').map_or("", |(dir, _)| dir);
                let before = match landed {
                    Some(at) => pos < at && version.op <= put.op,
                    None => version.op < put.op,
                };
                if before && crate::crypto::unicode::fold_path(dir) == fold {
                    live.insert(version.key.as_str(), dir);
                }
            }
            let mut spellings: BTreeSet<&str> = BTreeSet::new();
            for spelling in live.values() {
                spellings.insert(spelling);
            }
            if !spellings.is_empty() && !spellings.contains(prefix.as_str()) {
                bad += 1;
                break;
            }
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "X-spell",
            detail: format!("d0 sent {bad} disk spellings"),
        });
    }
    findings
}

pub(super) fn check_client(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for put in summary
        .puts
        .iter()
        .filter(|put| !put.blob && !put.tomb && !put.unopenable)
    {
        match &put.ident {
            Some(ident) => {
                if !sim_scope(&put.path) || put.id_line.as_deref() != Some(ident.as_str()) {
                    bad += 1;
                }
            }
            None => {
                if sim_scope(&put.path) && put.id_line.is_some() {
                    bad += 1;
                }
            }
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "X-client",
            detail: format!("{bad} PUTs fail the client check"),
        });
    }
    findings
}

pub(super) fn check_vanish(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for put in summary
        .puts
        .iter()
        .filter(|put| put.tomb && put.ident.is_none() && put.stored)
    {
        let rename = summary.acts.iter().find(|act| {
            act.dev == put.dev && act.renamed && act.op <= put.op && !act.created && !act.folder
        });
        let Some(rename) = rename else {
            continue;
        };
        if rename.key.as_ref().is_some_and(|key| *key != put.key) {
            continue;
        }
        let created = summary.puts.iter().any(|prev| {
            prev.dev == put.dev
                && !prev.tomb
                && !prev.blob
                && !prev.unopenable
                && prev.stored
                && prev.op < put.op
                && prev.path == rename.path
        });
        if !created {
            bad += 1;
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "X-vanish",
            detail: format!("{bad} vanishes beat their create"),
        });
    }
    findings
}

pub(super) fn check_copy_descent(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for batch in &summary.batches {
        for (original, markers) in &batch.copies {
            let ours = batch.writes.iter().any(|(path, _, _)| path == original)
                || batch.removes.iter().any(|(path, _, _, _)| path == original);
            if ours {
                continue;
            }
            let renamed_write = batch.renames.iter().any(|(from, to)| {
                from == original && batch.writes.iter().any(|(path, _, _)| path == to)
            });
            let act_key = rename_source_key(summary, batch, original).map(|(key, _)| key);
            let entered = |key: &String| batch.entries.values().any(|(entry, _, _)| entry == key);
            for put in summary.puts.iter().filter(|put| {
                put.dev == batch.dev
                    && put.lost
                    && !put.blob
                    && put.op <= batch.op
                    && !put.markers.is_empty()
            }) {
                if !markers.is_superset(&put.markers) {
                    continue;
                }
                if renamed_write && !entered(&put.key) && act_key.is_none_or(|key| !entered(key)) {
                    continue;
                }
                let landed = summary.puts.iter().any(|stored| {
                    stored.stored
                        && !stored.blob
                        && stored.op <= batch.op
                        && stored.markers.is_superset(&put.markers)
                });
                if landed {
                    continue;
                }
                let crashed = summary.crashes.iter().any(|crash| {
                    crash.dev == batch.dev && crash.op > put.op && crash.op <= batch.op
                });
                if !crashed {
                    bad += 1;
                }
            }
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "X-copy",
            detail: format!("{bad} copies descend unconfirmed"),
        });
    }
    findings
}
