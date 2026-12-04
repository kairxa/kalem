use super::*;
use crate::crypto::ids::{decode_id, encode_id};
use crate::hist::{ArchiveMarker, Materialized, archive_blob_ids, archive_digest_ids};
use crate::model::WallMillis;

const MARKER_FUTURE_MAX_MS: u64 = crate::gov::DAY_MS;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(super) struct VouchedProof {
    pub(super) tuple: BlobTuple,
    proved_wall: WallMillis,
    observed_at: Millis,
    age_then: u64,
}

impl VouchedProof {
    fn age_at(&self, now: Millis) -> u64 {
        self.age_then
            .saturating_add(now.as_u64().saturating_sub(self.observed_at.as_u64()))
    }

    pub(super) fn fresh(&self, now: Millis) -> bool {
        young(self.age_at(now))
    }

    fn wall_at(&self, now: Millis, wall_now: WallMillis) -> WallMillis {
        self.proved_wall.min(wall_minus(wall_now, self.age_at(now)))
    }
}

fn marker_age_ms(proved_at: u64, wall_now: WallMillis) -> Option<(WallMillis, u64)> {
    let now_ms = wall_now.unix_ms();
    if proved_at > now_ms.saturating_add(MARKER_FUTURE_MAX_MS) {
        return None;
    }
    let clamped = proved_at.min(now_ms);
    Some((WallMillis::from_unix_ms(clamped), now_ms - clamped))
}

fn wall_minus(wall: WallMillis, delta_ms: u64) -> WallMillis {
    WallMillis::from_unix_ms(wall.unix_ms().saturating_sub(delta_ms))
}

fn marker_proved_at(wall: WallMillis) -> u64 {
    wall.unix_ms().min(crate::strict::INT_MAX)
}

impl Engine {
    pub(in crate::engine) fn mark_vouch_stale(&mut self) {
        self.blob_proofs.vouch_stale = true;
    }

    pub(in crate::engine) fn vouch_stale(&self) -> bool {
        if !self.blob_proofs.vouch_stale {
            return false;
        }
        if !self.blob_proofs.vouched.is_empty() {
            return true;
        }
        #[cfg(test)]
        let anchored = self.blob_proofs.anchored
            || self.publication_mutation == PublicationMutation::VouchWithoutAnchor;
        #[cfg(not(test))]
        let anchored = self.blob_proofs.anchored;
        self.epoch_confirmed
            && anchored
            && self
                .state
                .history
                .heads
                .values()
                .any(|head| head.marker.is_some() && !head.archive_bids.is_empty())
    }

    pub(in crate::engine) fn revouch(&mut self, now: Millis) {
        if !self.blob_proofs.vouch_stale {
            return;
        }
        self.blob_proofs.vouched.clear();
        self.blob_proofs.vouch_stale = false;
        #[cfg(test)]
        if self.publication_mutation == PublicationMutation::SkipVouching {
            return;
        }
        #[cfg(test)]
        let anchored = self.blob_proofs.anchored
            || self.publication_mutation == PublicationMutation::VouchWithoutAnchor;
        #[cfg(not(test))]
        let anchored = self.blob_proofs.anchored;
        if !self.epoch_confirmed || !anchored {
            return;
        }
        let Some(epoch) = self
            .state
            .history
            .live_epoch
            .as_ref()
            .filter(|epoch| Some(*epoch) == self.proof_epoch.as_ref())
        else {
            return;
        };
        let wall_now = self.calendar.wall_at(now);
        let said = &self.blob_proofs.said;
        let prev_seen = &self.blob_proofs.marker_seen;
        let mut next_seen: BTreeMap<(crate::model::B3, u64), (Millis, u64)> = BTreeMap::new();
        let mut vouched: BTreeMap<String, VouchedProof> = BTreeMap::new();
        for head in self.state.history.heads.values() {
            if head.evidence.scope != self.keys.rpid || head.archive_bids.is_empty() {
                continue;
            }
            let Some(marker) = head.marker else {
                continue;
            };
            let key = (marker.digest, marker.proved_at);
            let elapsed_floor = prev_seen.get(&key).map_or(0, |&(prev_obs, prev_age)| {
                prev_age.saturating_add(now.as_u64().saturating_sub(prev_obs.as_u64()))
            });
            let Some((proved_wall, wall_age)) = marker_age_ms(marker.proved_at, wall_now) else {
                if prev_seen.contains_key(&key) {
                    next_seen.insert(key, (now, elapsed_floor));
                }
                continue;
            };
            let age_then = wall_age.max(elapsed_floor);
            next_seen.insert(key, (now, age_then));
            #[cfg(test)]
            let ignore_age = self.publication_mutation == PublicationMutation::IgnoreAge;
            #[cfg(not(test))]
            let ignore_age = false;
            if !ignore_age && !young(age_then) {
                continue;
            }
            let recomputed = archive_digest_ids(epoch.as_str(), &head.archive_bids, |bid| {
                let Stated::Tuple(tuple) = said.get(bid)? else {
                    return None;
                };
                Some((tuple.version.as_str(), tuple.hash))
            });
            if recomputed != Some(marker.digest) {
                continue;
            }
            for id in &head.archive_bids {
                let bid = encode_id(id);
                let Some(Stated::Tuple(tuple)) = said.get(&bid) else {
                    continue;
                };
                let candidate = VouchedProof {
                    tuple: tuple.clone(),
                    proved_wall,
                    observed_at: now,
                    age_then,
                };
                match vouched.get_mut(&bid) {
                    Some(held) if held.age_then <= candidate.age_then => {}
                    _ => {
                        vouched.insert(bid, candidate);
                    }
                }
            }
        }
        self.blob_proofs.marker_seen = next_seen;
        self.blob_proofs.vouched = vouched;
    }

    pub(in crate::engine) fn history_anchor_needed(&self, cut: &Materialized, now: Millis) -> bool {
        if self.blob_proofs.anchored
            || self.blob_proofs.anchor_asked
            || !self.caps.needs_write_epoch
            || !self.epoch_confirmed
        {
            return false;
        }
        #[cfg(test)]
        if self.publication_mutation == PublicationMutation::SkipVouching {
            return false;
        }
        let wall_now = self.calendar.wall_at(now);
        cut.archive().values().any(|row| {
            let bid = row.blob.id();
            !self.blob_proven(bid, ProofUse::History { now })
                && !self.ledger_fresh(bid, now)
                && self.fresh_head_names(bid, now, wall_now)
        })
    }

    pub(in crate::engine) fn arm_anchor_relist(&mut self) {
        self.blob_proofs.anchor_asked = true;
        if self.relist_owed.is_none() {
            self.relist_owed = Some(RelistWhy::AnchorProofs);
        }
    }

    pub(in crate::engine) fn drop_anchor_relist(&mut self) {
        if self.relist_owed == Some(RelistWhy::AnchorProofs) {
            self.relist_owed = None;
            self.fetch_forced = true;
        }
    }

    fn ledger_fresh(&self, bid: &str, now: Millis) -> bool {
        self.blob_proofs
            .ledger
            .get(bid)
            .is_some_and(|entry| fresh(entry.proof.at, now))
    }

    fn fresh_head_names(&self, bid: &str, now: Millis, wall_now: WallMillis) -> bool {
        let Some(id) = decode_id(bid) else {
            return false;
        };
        self.state.history.heads.values().any(|head| {
            head.evidence.scope == self.keys.rpid
                && head.archive_bids.contains(&id)
                && head.marker.is_some_and(|m| {
                    marker_age_ms(m.proved_at, wall_now).is_some_and(|(_, wall_age)| {
                        let floor = self
                            .blob_proofs
                            .marker_seen
                            .get(&(m.digest, m.proved_at))
                            .map_or(0, |&(prev_obs, prev_age)| {
                                prev_age
                                    .saturating_add(now.as_u64().saturating_sub(prev_obs.as_u64()))
                            });
                        young(wall_age.max(floor))
                    })
                })
        })
    }

    pub(in crate::engine) fn archive_marker_of(
        &self,
        cut: &Materialized,
        now: Millis,
    ) -> Option<ArchiveMarker> {
        if !self.epoch_confirmed {
            return None;
        }
        let epoch = self
            .proof_epoch
            .as_ref()
            .filter(|epoch| Some(*epoch) == self.state.history.live_epoch.as_ref())?;
        let bids = archive_blob_ids(cut.archive());
        if bids.is_empty() {
            return None;
        }
        let wall_now = self.calendar.wall_at(now);
        let mut oldest: Option<WallMillis> = None;
        #[cfg(test)]
        let ignore_age = self.publication_mutation == PublicationMutation::IgnoreAge;
        #[cfg(not(test))]
        let ignore_age = false;
        let digest = archive_digest_ids(epoch.as_str(), &bids, |bid| {
            let Stated::Tuple(said) = self.blob_proofs.said.get(bid)? else {
                return None;
            };
            let own_wall = self
                .blob_proofs
                .ledger
                .get(bid)
                .filter(|entry| {
                    &entry.proof.tuple == said && (ignore_age || fresh(entry.proof.at, now))
                })
                .map(|entry| {
                    self.calendar
                        .wall_at(entry.proof.at)
                        .min(entry.wall_at)
                        .min(wall_now)
                });
            let vouched_wall = self
                .blob_proofs
                .vouched
                .get(bid)
                .filter(|vouched| &vouched.tuple == said && (ignore_age || vouched.fresh(now)))
                .map(|vouched| vouched.wall_at(now, wall_now));
            let blob_wall = match (own_wall, vouched_wall) {
                (Some(a), Some(b)) => a.max(b),
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => return None,
            };
            oldest = Some(oldest.map_or(blob_wall, |cur| cur.min(blob_wall)));
            Some((said.version.as_str(), said.hash))
        })?;
        #[cfg(test)]
        let proved_wall = if self.publication_mutation == PublicationMutation::ForgeMarkerTime {
            wall_now
        } else {
            oldest?.min(wall_now)
        };
        #[cfg(not(test))]
        let proved_wall = oldest?.min(wall_now);
        Some(ArchiveMarker {
            digest,
            proved_at: marker_proved_at(proved_wall),
        })
    }
}
