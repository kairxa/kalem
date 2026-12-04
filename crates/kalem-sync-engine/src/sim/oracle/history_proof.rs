use super::*;
use crate::sim::world::{AnchorSeen, AppendSeen, Op, ProofEvidence, Stated, TrueBytes, World};

pub const LISTINGS_MAX: usize = 1;

pub const PROOF_MAX_AGE_MS: u64 = 30 * 24 * 60 * 60 * 1000;

fn short(bid: &str) -> &str {
    &bid[..bid.len().min(6)]
}

pub(crate) fn oracle_archive_digest(
    epoch: &str,
    named: &BTreeSet<String>,
    tuples: &BTreeMap<&str, &(String, [u8; 32])>,
) -> Option<[u8; 32]> {
    let mut hash = blake3::Hasher::new_derive_key("kalem-sync History archive digest v1");
    let field = |hash: &mut blake3::Hasher, bytes: &[u8]| {
        hash.update(&(bytes.len() as u64).to_be_bytes());
        hash.update(bytes);
    };
    field(&mut hash, epoch.as_bytes());
    for bid in named {
        let (version, sealed) = tuples.get(bid.as_str())?;
        field(&mut hash, bid.as_bytes());
        field(&mut hash, version.as_bytes());
        hash.update(sealed);
    }
    Some(*hash.finalize().as_bytes())
}

fn stated_before<'a>(
    evidence: &'a ProofEvidence,
    append: &'a AppendSeen,
    bid: &'a str,
) -> impl Iterator<Item = &'a Stated> {
    evidence.stated.iter().filter(move |said| {
        said.dev == append.dev
            && said.bid == bid
            && said.seq < append.seq
            && said.session == append.session
            && said.epoch == append.epoch
    })
}

fn stated_map_before<'a>(
    evidence: &'a ProofEvidence,
    append: &'a AppendSeen,
) -> BTreeMap<&'a str, &'a Stated> {
    let mut latest = BTreeMap::new();
    for said in &evidence.stated {
        if said.dev == append.dev
            && said.seq < append.seq
            && said.session == append.session
            && said.epoch == append.epoch
        {
            latest.insert(said.bid.as_str(), said);
        }
    }
    latest
}

fn own_bytes<'a>(
    evidence: &'a ProofEvidence,
    append: &'a AppendSeen,
    bid: &'a str,
    (version, hash): &'a (String, [u8; 32]),
) -> impl Iterator<Item = (usize, &'a TrueBytes)> {
    evidence.truth.iter().enumerate().filter(move |(_, bytes)| {
        bytes.dev == append.dev
            && bytes.session == append.session
            && bytes.bid == bid
            && bytes.seq < append.seq
            && bytes.version == *version
            && bytes.hash == *hash
    })
}

fn earliest_anchor<'a>(evidence: &'a ProofEvidence, append: &AppendSeen) -> Option<&'a AnchorSeen> {
    evidence
        .anchors
        .iter()
        .filter(|anchor| {
            anchor.dev == append.dev
                && anchor.session == append.session
                && anchor.epoch == append.epoch
                && anchor.seq < append.seq
        })
        .min_by_key(|anchor| anchor.seq)
}

fn finding(check: &'static str, append: &AppendSeen, what: &str) -> Finding {
    Finding {
        check,
        detail: format!("d{} op {}: {what}", append.dev, append.op),
    }
}

pub(super) fn check_history_proof(summary: &Summary) -> Vec<Finding> {
    let Some(evidence) = &summary.history_proof else {
        return Vec::new();
    };
    let mut findings = Vec::new();
    let mut proven_by_append: Vec<BTreeMap<String, Vec<usize>>> =
        Vec::with_capacity(evidence.appends.len());
    let mut seen_pub_ids: BTreeSet<(usize, [u8; 16])> = BTreeSet::new();
    let mut seen_stagings: BTreeSet<(usize, u64)> = BTreeSet::new();
    let mut seen_oids: BTreeSet<(usize, String)> = BTreeSet::new();
    for (idx, append) in evidence.appends.iter().enumerate() {
        if let Some(why) = append.broken {
            findings.push(finding(
                "HP-promise",
                append,
                &format!("a stored append is {why}"),
            ));
            proven_by_append.push(BTreeMap::new());
            continue;
        }
        check_unique(
            &mut seen_pub_ids,
            &mut seen_stagings,
            &mut seen_oids,
            append,
            &mut findings,
        );
        let stated_map = stated_map_before(evidence, append);
        let stated_tuples: BTreeMap<&str, &(String, [u8; 32])> = stated_map
            .iter()
            .filter_map(|(&bid, said)| Some((bid, said.tuple.as_ref()?)))
            .collect();
        let vouch_sources: Vec<usize> = match append.epoch.as_deref() {
            Some(epoch) => (0..idx)
                .filter(|&j| {
                    let source = &evidence.appends[j];
                    source.broken.is_none()
                        && source.seq < append.seq
                        && source.epoch.as_deref() == Some(epoch)
                        && !source.named.is_empty()
                        && source.marker.is_some_and(|(digest, _)| {
                            oracle_archive_digest(epoch, &source.named, &stated_tuples)
                                == Some(digest)
                        })
                })
                .collect(),
            None => Vec::new(),
        };
        let mut proven_here: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for bid in &append.named {
            let last = stated_map.get(bid.as_str()).copied();
            let (own_ids, vouched_ids, own_fresh) = check_blob_promise(
                evidence,
                append,
                bid,
                last,
                &vouch_sources,
                &proven_by_append,
                &mut findings,
            );
            if !own_fresh
                && !vouched_ids.is_empty()
                && let Some(last) = last
            {
                findings.extend(anchor_check(evidence, append, bid, last));
            }
            findings.extend(dispute(evidence, append, bid));
            let mut combined = own_ids;
            for t in vouched_ids {
                if !combined.contains(&t) {
                    combined.push(t);
                }
            }
            proven_here.insert(bid.clone(), combined);
        }
        check_marker(
            evidence,
            append,
            &stated_tuples,
            &proven_here,
            &mut findings,
        );
        proven_by_append.push(proven_here);
    }
    for (dev, op) in &evidence.images {
        findings.push(Finding {
            check: "HP-image",
            detail: format!("d{dev} op {op}: the saved image does not write back the same"),
        });
    }
    for (dev, op) in &evidence.conditional_reads {
        findings.push(Finding {
            check: "HP-request",
            detail: format!("d{dev} op {op}: a conditional blob read"),
        });
    }
    let mut listings: BTreeMap<(usize, u64, Option<&str>), usize> = BTreeMap::new();
    for seen in &evidence.listings {
        if seen.mismatch_relist {
            continue;
        }
        *listings
            .entry((seen.dev, seen.session, seen.epoch.as_deref()))
            .or_default() += 1;
    }
    for ((dev, session, _), n) in listings {
        if n > LISTINGS_MAX {
            findings.push(Finding {
                check: "HP-request",
                detail: format!("d{dev} session {session}: {n} complete listings in one epoch"),
            });
        }
    }
    for (dev, hold) in &evidence.held {
        findings.push(Finding {
            check: "HP-live",
            detail: format!("d{dev} holds History ({hold}) at quiescence with no fault standing"),
        });
    }
    findings
}

fn check_unique(
    seen_pub_ids: &mut BTreeSet<(usize, [u8; 16])>,
    seen_stagings: &mut BTreeSet<(usize, u64)>,
    seen_oids: &mut BTreeSet<(usize, String)>,
    append: &AppendSeen,
    findings: &mut Vec<Finding>,
) {
    match append.pub_id {
        None => findings.push(finding(
            "HP-unique",
            append,
            "stored append carries no publication id",
        )),
        Some(pub_id) => {
            if !seen_pub_ids.insert((append.dev, pub_id)) {
                findings.push(finding(
                    "HP-unique",
                    append,
                    "duplicate publication id stored by the same device",
                ));
            }
        }
    }
    match &append.staged {
        None => findings.push(finding(
            "HP-unique",
            append,
            "stored append has no simulator staged checkpoint origin",
        )),
        Some(origin) => {
            if !seen_stagings.insert((append.dev, origin.staging_seq)) {
                findings.push(finding(
                    "HP-unique",
                    append,
                    "duplicate stored append for the same staged checkpoint",
                ));
            } else if !origin.repair && !seen_oids.insert((append.dev, origin.oid.clone())) {
                findings.push(finding(
                    "HP-unique",
                    append,
                    "duplicate stored append for the same checkpoint oid",
                ));
            }
        }
    }
}

fn check_blob_promise(
    evidence: &ProofEvidence,
    append: &AppendSeen,
    bid: &str,
    last: Option<&Stated>,
    vouch_sources: &[usize],
    proven_by_append: &[BTreeMap<String, Vec<usize>>],
    findings: &mut Vec<Finding>,
) -> (Vec<usize>, Vec<usize>, bool) {
    let Some(tuple) = last.and_then(|said| said.tuple.as_ref()) else {
        let what = format!(
            "names blob {} with no tuple stated to it this session and epoch",
            short(bid)
        );
        findings.push(finding("HP-promise", append, &what));
        return (Vec::new(), Vec::new(), false);
    };
    let own_ids: Vec<usize> = own_bytes(evidence, append, bid, tuple)
        .map(|(i, _)| i)
        .collect();
    let mut vouched_ids: Vec<usize> = Vec::new();
    for &j in vouch_sources {
        let Some(ids) = proven_by_append[j].get(bid) else {
            continue;
        };
        for &t in ids {
            let bytes = &evidence.truth[t];
            if bytes.version == tuple.0 && bytes.hash == tuple.1 && !vouched_ids.contains(&t) {
                vouched_ids.push(t);
            }
        }
    }
    let own_fresh = own_ids.iter().any(|&t| {
        let bytes = &evidence.truth[t];
        let age = append.at.saturating_sub(bytes.at);
        let widened = u64::try_from(bytes.skew.saturating_sub(append.skew)).unwrap_or(0);
        age < PROOF_MAX_AGE_MS + widened
    });
    let vouched_fresh = vouched_ids.iter().any(|&t| {
        let bytes = &evidence.truth[t];
        let age = append.at.saturating_sub(bytes.at);
        let wall_slack =
            u64::try_from(bytes.wall_skew.saturating_sub(append.min_wall_skew)).unwrap_or(0);
        let elapsed_slack = u64::try_from(append.max_skew.saturating_sub(append.skew)).unwrap_or(0);
        age < PROOF_MAX_AGE_MS + wall_slack + elapsed_slack
    });
    if own_ids.is_empty() && vouched_ids.is_empty() {
        let what = format!(
            "names blob {} whose stated tuple none of its true bytes hold",
            short(bid)
        );
        findings.push(finding("HP-promise", append, &what));
    } else if !own_fresh && !vouched_fresh {
        let what = format!(
            "names blob {} whose true bytes are all 30 days old or more",
            short(bid)
        );
        findings.push(finding("HP-promise", append, &what));
    }
    (own_ids, vouched_ids, own_fresh)
}

fn anchor_check(
    evidence: &ProofEvidence,
    append: &AppendSeen,
    bid: &str,
    last: &Stated,
) -> Option<Finding> {
    let Some(anchor) = earliest_anchor(evidence, append) else {
        let what = format!(
            "vouches for blob {} with no complete view in this session and epoch",
            short(bid)
        );
        return Some(finding("HP-anchor", append, &what));
    };
    if last.seq > anchor.seq || anchor.shown.contains(bid) {
        return None;
    }
    let what = format!(
        "vouches for blob {} from a pre-anchor statement not shown by the anchor",
        short(bid)
    );
    Some(finding("HP-anchor", append, &what))
}

fn check_marker(
    evidence: &ProofEvidence,
    append: &AppendSeen,
    stated_tuples: &BTreeMap<&str, &(String, [u8; 32])>,
    proven_here: &BTreeMap<String, Vec<usize>>,
    findings: &mut Vec<Finding>,
) {
    if append.named.is_empty() {
        return;
    }
    let Some(epoch) = append.epoch.as_deref() else {
        return;
    };
    let Some((digest, proved_at)) = append.marker else {
        findings.push(finding(
            "HP-marker",
            append,
            "non-empty append carries no archive marker",
        ));
        return;
    };
    if let Some(expected) = oracle_archive_digest(epoch, &append.named, stated_tuples)
        && expected != digest
    {
        findings.push(finding(
            "HP-marker",
            append,
            "archive marker digest does not match stated tuples in live epoch",
        ));
    }
    if proved_at > append.dev_wall {
        findings.push(finding(
            "HP-marker",
            append,
            "archive marker proved_at is later than the writer's wall clock",
        ));
    }
    for bid in &append.named {
        let Some(ids) = proven_here.get(bid) else {
            continue;
        };
        if ids.is_empty() {
            continue;
        }
        let backed = ids.iter().any(|&t| proved_at <= evidence.truth[t].dev_wall);
        if !backed {
            let what = format!(
                "archive marker proved_at is younger than blob {}'s true proof",
                short(bid)
            );
            findings.push(finding("HP-marker", append, &what));
        }
    }
}

fn dispute(evidence: &ProofEvidence, append: &AppendSeen, bid: &str) -> Option<Finding> {
    let mut previous: Option<&(String, [u8; 32])> = None;
    let mut changed = None;
    for said in stated_before(evidence, append, bid) {
        let Some(tuple) = &said.tuple else {
            continue;
        };
        if previous.is_some_and(|before| before != tuple) {
            changed = Some(said.seq);
        }
        previous = Some(tuple);
    }
    let (changed, last) = (changed?, previous?);
    let settled = own_bytes(evidence, append, bid, last).any(|(_, bytes)| bytes.seq > changed);
    let what = format!(
        "names blob {} after two tuples with no own bytes of it since",
        short(bid)
    );
    (!settled).then(|| finding("HP-dispute", append, &what))
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LiveOutcome {
    pub converged: bool,
    pub live: Vec<BTreeMap<String, Vec<u8>>>,
    pub remote: BTreeMap<String, Vec<u8>>,
    pub checks: BTreeSet<&'static str>,
}

pub fn hp_live_twins(
    seed: u64,
    ops: &[Op],
    before_quiescence: &dyn Fn(&mut World),
) -> [LiveOutcome; 2] {
    hp_live_twins_with(seed, ops, &|_| {}, before_quiescence)
}

pub fn hp_live_twins_with(
    seed: u64,
    ops: &[Op],
    setup: &dyn Fn(&mut World),
    before_quiescence: &dyn Fn(&mut World),
) -> [LiveOutcome; 2] {
    let honest = crate::sim::strip_proof_faults(ops);
    [true, false].map(|history| {
        let mut world = World::new_history_proof(seed, history);
        setup(&mut world);
        world.run(&honest);
        before_quiescence(&mut world);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let checks = super::check(&summary, &world.keys)
            .into_iter()
            .map(|finding| finding.check)
            .filter(|check| !check.starts_with("H-") && !check.starts_with("HP-"))
            .collect();
        LiveOutcome {
            converged,
            live: summary.live.clone(),
            remote: summary
                .remote
                .iter()
                .map(|(path, (_, bytes))| (path.clone(), bytes.clone()))
                .collect(),
            checks,
        }
    })
}

#[cfg(test)]
mod tests;
