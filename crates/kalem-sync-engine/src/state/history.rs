use std::collections::{BTreeMap, BTreeSet};

use crate::{
    crypto::{
        encoding::{from_b64url, to_b64url},
        ids::{decode_id, encode_id},
    },
    hist::{ArchiveMarker, HeadEvidence, HistoryKey},
    model::{B3, Cursor, DeviceId, Key, Millis, ProofEpoch, Stamp, Version, WallMillis},
    strict::{self, INT_MAX},
};

use super::StateError;

#[path = "history_intent.rs"]
pub(crate) mod intent;
use intent::{HistoryIntent, PublishedCheckpoint};

#[path = "history_damage.rs"]
pub(crate) mod damage;
use damage::{
    DamageBoundary, DamagedBackoff, decode_acknowledged_gaps, decode_damage,
    encode_acknowledged_gaps, encode_damage,
};

pub(crate) const ROW_LIMIT: usize = 200_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GapReason {
    Mismatch,
    Held,
}

#[derive(Clone, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct HistoryState {
    pub(crate) outbox: Option<HistoryIntent>,
    pub(crate) staged_counter: u64,
    pub(crate) published: Option<PublishedCheckpoint>,
    pub live_epoch: Option<ProofEpoch>,
    pub accepted_cursor: Option<Cursor>,
    pub accepted_epoch: Option<ProofEpoch>,
    pub walk_cursor: Option<Cursor>,
    pub listing_cursor: Option<Cursor>,
    pub floors: BTreeMap<[u8; 16], Stamp>,
    pub heads: BTreeMap<DeviceId, HeadRecord>,
    pub(crate) archive_rows: BTreeSet<[u8; 16]>,
    pub(crate) rows: BTreeMap<HistoryKey, HistoryRow>,
    pub(crate) segments: BTreeMap<HistoryKey, HistoryRow>,
    pub(crate) inventory_overflow: bool,
    pub(crate) exact_gaps: BTreeMap<Key, GapReason>,
    pub(crate) rebuild_view: bool,
    pub(crate) damaged_backoff: BTreeMap<DeviceId, DamagedBackoff>,
    pub(crate) acknowledged_gaps: BTreeMap<DeviceId, DamageBoundary>,
}

impl HistoryState {
    #[must_use]
    pub fn clock_bound(&self) -> u64 {
        self.floors
            .values()
            .map(|stamp| stamp.counter)
            .max()
            .unwrap_or(0)
    }

    #[must_use]
    pub fn segment_names(&self) -> std::collections::BTreeSet<String> {
        self.segments
            .iter()
            .map(|(key, row)| row.segment_id(key))
            .collect()
    }

    pub(crate) fn has_accepted_inventory(&self) -> bool {
        self.accepted_cursor.is_some()
            && self.accepted_cursor == self.walk_cursor
            && self.accepted_epoch.is_some()
            && self.accepted_epoch == self.live_epoch
            && !self.inventory_overflow
    }

    pub(crate) fn version_record_bytes(&self) -> u128 {
        self.rows.values().map(|row| u128::from(row.size)).sum()
    }

    pub(crate) fn has_heads(&self) -> bool {
        !self.rows.is_empty() || !self.heads.is_empty()
    }

    pub(crate) fn floor_for(&self, key: &Key) -> Option<&Stamp> {
        key.is_file()
            .then(|| decode_id(key.id()).and_then(|id| self.floors.get(&id)))
            .flatten()
    }

    pub(crate) fn below_floor(&self, key: &Key, stamp: &Stamp) -> bool {
        self.floor_for(key).is_some_and(|floor| stamp < floor)
    }

    pub(crate) fn clear_head_markers(&mut self) {
        for head in self.heads.values_mut() {
            head.marker = None;
        }
    }

    pub(crate) fn observe(&mut self, key: [u8; 16], stamp: &Stamp) -> bool {
        if self.floors.get(&key).is_some_and(|best| best >= stamp) {
            return false;
        }
        self.floors.insert(key, stamp.clone());
        true
    }

    pub(super) fn to_value(&self) -> serde_json::Value {
        let mut packed = Vec::with_capacity(self.floors.len() * 32);
        for (key, stamp) in &self.floors {
            packed.extend_from_slice(key);
            packed.extend_from_slice(&stamp.counter.to_be_bytes());
            packed.extend_from_slice(stamp.device.as_str().as_bytes());
        }
        let heads: Vec<_> = self
            .heads
            .values()
            .map(|record| {
                let mut head = serde_json::json!({
                    "scope": record.evidence.scope,
                    "key": record.evidence.key.wire_key(),
                    "version": record.version.as_str(),
                    "txId": to_b64url(&record.evidence.tx_id),
                    "parent": record.evidence.parent,
                    "digest": record.evidence.digest.to_b64url(),
                    "rowHash": to_b64url(&record.row_hash),
                    "archiveComplete": record.archive_complete,
                    "archiveBlobs": record.archive_bids.iter().map(encode_id).collect::<Vec<_>>(),
                });
                if let Some(marker) = &record.marker {
                    head["archiveDigest"] = serde_json::json!(marker.digest.to_b64url());
                    head["archiveProvedAt"] = serde_json::json!(marker.proved_at);
                }
                head
            })
            .collect();
        let mut wire = serde_json::json!({
            "liveEpoch": self.live_epoch.as_ref().map(ProofEpoch::as_str),
            "acceptedCursor": self.accepted_cursor.as_ref().map(Cursor::as_str),
            "acceptedEpoch": self.accepted_epoch.as_ref().map(ProofEpoch::as_str),
            "walkCursor": self.walk_cursor.as_ref().map(Cursor::as_str),
            "listingCursor": self.listing_cursor.as_ref().map(Cursor::as_str),
            "floors": to_b64url(&packed),
            "heads": heads,
            "archiveRows": self.archive_rows.iter().map(encode_id).collect::<Vec<_>>(),
            "rows": encode_rows(&self.rows),
            "segments": encode_rows(&self.segments),
            "inventoryOverflow": self.inventory_overflow,
            "rebuildView": self.rebuild_view,
            "exactGaps": self.exact_gaps.keys().map(Key::as_str).collect::<Vec<_>>(),
            "heldGaps": self.exact_gaps.iter()
                .filter(|(_, reason)| **reason == GapReason::Held)
                .map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
        });
        if let Some(intent) = &self.outbox {
            wire["outbox"] = intent.to_value();
        }
        if self.staged_counter > 0 {
            wire["stagedCounter"] = serde_json::json!(self.staged_counter);
        }
        if let Some(published) = &self.published {
            wire["published"] = published.to_value();
        }
        if !self.damaged_backoff.is_empty() {
            wire["damagedBackoff"] = serde_json::json!(encode_damage(&self.damaged_backoff));
        }
        if !self.acknowledged_gaps.is_empty() {
            wire["acknowledgedGaps"] =
                serde_json::json!(encode_acknowledged_gaps(&self.acknowledged_gaps));
        }
        wire
    }

    pub(super) fn parse(raw: &str) -> Result<Self, StateError> {
        #[allow(
            clippy::cognitive_complexity,
            reason = "legibility ratchet: existing function with complexity 35"
        )]
        fn decode(raw: &str) -> Option<HistoryState> {
            let wire = strict::object_raw(raw)?;
            let mut floors = BTreeMap::new();
            let packed = from_b64url(&strict::string(&wire, "floors")?)?;
            let (rows, remainder) = packed.as_chunks::<32>();
            if !remainder.is_empty() {
                return None;
            }
            for row in rows {
                let key = row[..16].try_into().ok()?;
                let counter = u64::from_be_bytes(row[16..24].try_into().ok()?);
                if counter > INT_MAX
                    || floors
                        .last_key_value()
                        .is_some_and(|(last, _)| last >= &key)
                {
                    return None;
                }
                let device = DeviceId::parse(std::str::from_utf8(&row[24..]).ok()?)?;
                floors.insert(key, Stamp { counter, device });
            }
            let mut heads = BTreeMap::new();
            for head in strict::array(&wire, "heads")? {
                let head = strict::object_raw(head.get())?;
                let key = HistoryKey::parse(&strict::string(&head, "key")?)?;
                let parent = match strict::raw(&head, "parent")? {
                    "null" => None,
                    token => Some(strict::integer_raw(token)?),
                };
                if parent.is_some_and(|parent| parent == 0 || parent >= key.counter()) {
                    return None;
                }
                let device = key.device().clone();
                let record = HeadRecord {
                    version: Version::new(strict::string(&head, "version")?),
                    row_hash: from_b64url(&strict::string(&head, "rowHash")?)?
                        .try_into()
                        .ok()?,
                    archive_complete: match strict::raw(&head, "archiveComplete") {
                        None => true,
                        Some(_) => strict::boolean(&head, "archiveComplete")?,
                    },
                    archive_bids: parse_blob_ids(&head, "archiveBlobs")?,
                    marker: parse_head_marker(&head),
                    evidence: HeadEvidence {
                        scope: strict::string(&head, "scope")?,
                        key,
                        tx_id: from_b64url(&strict::string(&head, "txId")?)?
                            .try_into()
                            .ok()?,
                        digest: B3::parse_b64url(&strict::string(&head, "digest")?)?,
                        parent,
                    },
                };
                if heads.insert(device, record).is_some() {
                    return None;
                }
            }
            let epoch = |field| match strict::raw(&wire, field)? {
                "null" => Some(None),
                token => Some(Some(ProofEpoch::parse(&strict::string_raw(token)?)?)),
            };
            let cursor = |field| match strict::raw(&wire, field)? {
                "null" => Some(None),
                token => Some(Some(Cursor::new(strict::string_raw(token)?))),
            };
            let mut exact_gaps = BTreeMap::new();
            if strict::raw(&wire, "exactGaps").is_some() {
                for key in strict::array(&wire, "exactGaps")? {
                    let key = Key::parse(&strict::string_raw(key.get())?).filter(Key::is_file)?;
                    if exact_gaps.insert(key, GapReason::Mismatch).is_some() {
                        return None;
                    }
                }
            }
            if strict::raw(&wire, "heldGaps").is_some() {
                for key in strict::array(&wire, "heldGaps")? {
                    let key = Key::parse(&strict::string_raw(key.get())?).filter(Key::is_file)?;
                    let reason = exact_gaps.get_mut(&key)?;
                    if *reason == GapReason::Held {
                        return None;
                    }
                    *reason = GapReason::Held;
                }
            }
            Some(HistoryState {
                outbox: match strict::raw(&wire, "outbox") {
                    Some(token) => Some(HistoryIntent::parse(token)?),
                    None => None,
                },
                staged_counter: strict::integer(&wire, "stagedCounter")
                    .filter(|&n| n < crate::hist::MAX_COUNTER)
                    .unwrap_or(0),
                published: match strict::raw(&wire, "published") {
                    Some(token) => Some(PublishedCheckpoint::parse(token)?),
                    None => None,
                },
                live_epoch: epoch("liveEpoch")?,
                accepted_epoch: epoch("acceptedEpoch")?,
                accepted_cursor: cursor("acceptedCursor")?,
                walk_cursor: cursor("walkCursor")?,
                listing_cursor: cursor("listingCursor")?,
                floors,
                heads,
                archive_rows: parse_blob_ids(&wire, "archiveRows")?,
                rows: decode_rows(strict::raw(&wire, "rows")?)?,
                segments: decode_rows(strict::raw(&wire, "segments")?)?,
                inventory_overflow: strict::boolean(&wire, "inventoryOverflow")?,
                exact_gaps,
                damaged_backoff: strict::raw(&wire, "damagedBackoff")
                    .map_or_else(BTreeMap::new, decode_damage),
                acknowledged_gaps: strict::raw(&wire, "acknowledgedGaps")
                    .map_or_else(BTreeMap::new, decode_acknowledged_gaps),
                rebuild_view: if strict::raw(&wire, "rebuildView").is_some() {
                    strict::boolean(&wire, "rebuildView")?
                } else {
                    false
                },
            })
        }

        decode(raw).ok_or(StateError::BadField("historyRead"))
    }
}

fn parse_blob_ids(
    map: &BTreeMap<String, Box<serde_json::value::RawValue>>,
    field: &str,
) -> Option<BTreeSet<[u8; 16]>> {
    match strict::raw(map, field) {
        None => Some(BTreeSet::new()),
        Some(raw) => strict::array_raw(raw)?
            .into_iter()
            .map(|item| {
                let id = strict::string_raw(item.get())?;
                decode_id(&id)
            })
            .collect(),
    }
}

fn parse_head_marker(
    map: &BTreeMap<String, Box<serde_json::value::RawValue>>,
) -> Option<ArchiveMarker> {
    let digest = B3::parse_b64url(&strict::string(map, "archiveDigest")?)?;
    let proved_at = strict::integer(map, "archiveProvedAt")?;
    Some(ArchiveMarker { digest, proved_at })
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct HeadRecord {
    pub evidence: HeadEvidence,
    pub version: Version,
    pub archive_complete: bool,
    pub(crate) archive_bids: BTreeSet<[u8; 16]>,
    pub(crate) row_hash: [u8; 32],
    pub(crate) marker: Option<ArchiveMarker>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct HistoryRow {
    pub version: Version,
    pub hash: [u8; 32],
    pub size: u64,
}

impl HistoryRow {
    pub(crate) fn segment_id(&self, key: &HistoryKey) -> String {
        let mut hash = blake3::Hasher::new_derive_key("kalem-sync History segment v1");
        hash.update(key.wire_key().as_bytes());
        hash.update(&self.hash);
        hash.update(self.version.as_str().as_bytes());
        hash.finalize().to_hex().to_string()
    }
}

type RowWire = (String, String, String, u64);

fn encode_rows(rows: &BTreeMap<HistoryKey, HistoryRow>) -> Vec<RowWire> {
    rows.iter()
        .map(|(key, row)| {
            (
                key.wire_key(),
                row.version.as_str().to_owned(),
                to_b64url(&row.hash),
                row.size,
            )
        })
        .collect()
}

fn decode_rows(text: &str) -> Option<BTreeMap<HistoryKey, HistoryRow>> {
    let mut result = BTreeMap::new();
    let rows: Vec<RowWire> = serde_json::from_str(text).ok()?;
    if rows.len() > ROW_LIMIT {
        return None;
    }
    for (key, version, hash, size) in rows {
        if version.is_empty()
            || result
                .insert(
                    HistoryKey::parse(&key)?,
                    HistoryRow {
                        version: Version::new(version),
                        hash: from_b64url(&hash)?.try_into().ok()?,
                        size,
                    },
                )
                .is_some()
        {
            return None;
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outbox_image() -> serde_json::Value {
        let payload = miniz_oxide::deflate::compress_to_vec(
            br#"{"files":{},"removed":[],"observations":"","coverage":{"fileMax":1,"omitted":{},"unknown":[]}}"#,
            3,
        );
        serde_json::json!({
            "vault": "aaaaaaaaaaaaaaaaaaaaaaaaaa",
            "interval": 9,
            "oid": "0123456789abcdef0123456789abcdef01234567",
            "key": "h/abcdefgh/0000000000001",
            "tip": null,
            "parent": null,
            "meta": {
                "v": 2, "kind": "hist", "device": "abcdefgh", "counter": 1,
                "time": 0, "reason": "manual", "title": null, "parent": null,
                "full": true, "deflate": false, "tx_id": to_b64url(&[4; 16]),
            },
            "deflated": to_b64url(&payload),
            "equivalentFull": null,
        })
    }

    #[test]
    fn c3_outbox_round_trips_in_the_vault_image() {
        let mut wire = HistoryState::default().to_value();
        wire["outbox"] = outbox_image();
        let loaded = HistoryState::parse(&wire.to_string()).unwrap();
        assert_eq!(loaded.to_value()["outbox"], wire["outbox"]);
    }

    #[test]
    fn c3_outbox_refuses_oversized_or_inconsistent_intents() {
        let mut wire = HistoryState::default().to_value();
        wire["outbox"] = outbox_image();
        wire["outbox"]["deflated"] = "A"
            .repeat(crate::hist::HISTORY_PAID_SEALED_MAX * 4 / 3 + 3)
            .into();
        assert!(HistoryState::parse(&wire.to_string()).is_err());

        wire["outbox"] = outbox_image();
        wire["outbox"]["meta"]["full"] = false.into();
        assert!(HistoryState::parse(&wire.to_string()).is_err());
    }

    #[test]
    fn c3b_history_rows_require_nonempty_versions() {
        let key = HistoryKey::new(DeviceId::parse("abcdefgh").unwrap(), 1).unwrap();
        let row = (key.wire_key(), "", to_b64url(&[0; 32]), 1);
        assert!(decode_rows(&serde_json::to_string(&[row]).unwrap()).is_none());
    }

    #[test]
    fn c3b_history_rows_reject_inventory_above_the_limit() {
        let device = DeviceId::parse("abcdefgh").unwrap();
        let hash = to_b64url(&[0; 32]);
        let rows: Vec<_> = (1..=200_001)
            .map(|n| {
                (
                    HistoryKey::new(device.clone(), n).unwrap().wire_key(),
                    "v",
                    &hash,
                    1,
                )
            })
            .collect();
        assert!(decode_rows(&serde_json::to_string(&rows).unwrap()).is_none());
    }

    #[test]
    fn b7_head_record_marker_roundtrips_and_malformed_marker_reads_absent() {
        let device = DeviceId::parse("abcdefgh").unwrap();
        let key = HistoryKey::new(device.clone(), 1).unwrap();
        let marker = ArchiveMarker {
            digest: B3::from_bytes([0xab; 32]),
            proved_at: 1_767_225_600_123,
        };
        let mut state = HistoryState::default();
        state.heads.insert(
            device.clone(),
            HeadRecord {
                evidence: HeadEvidence {
                    scope: "aaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                    key,
                    tx_id: [1; 16],
                    parent: None,
                    digest: B3::from_bytes([2; 32]),
                },
                version: Version::new("v1".into()),
                archive_complete: true,
                archive_bids: BTreeSet::from([[5; 16]]),
                row_hash: [6; 32],
                marker: Some(marker),
            },
        );
        let wire = state.to_value();
        let loaded = HistoryState::parse(&wire.to_string()).unwrap();
        assert_eq!(loaded.heads[&device].marker, Some(marker));
        assert_eq!(loaded.to_value(), wire);

        for bad in [
            |h: &mut serde_json::Value| {
                h.as_object_mut().unwrap().remove("archiveProvedAt");
            },
            |h: &mut serde_json::Value| {
                h.as_object_mut().unwrap().remove("archiveDigest");
            },
            |h: &mut serde_json::Value| {
                h["archiveDigest"] = "not-valid-b64url!".into();
            },
            |h: &mut serde_json::Value| {
                h["archiveProvedAt"] = (-5).into();
            },
            |h: &mut serde_json::Value| {
                h["archiveProvedAt"] = "not-a-number".into();
            },
        ] {
            let mut mutated = wire.clone();
            bad(&mut mutated["heads"][0]);
            let parsed = HistoryState::parse(&mutated.to_string()).unwrap();
            assert_eq!(parsed.heads[&device].marker, None);
        }
    }
}
