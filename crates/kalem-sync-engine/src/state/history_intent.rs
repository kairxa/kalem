use std::collections::BTreeMap;

use zeroize::Zeroizing;

use crate::crypto::encoding::{from_b64url, to_b64url};
use crate::crypto::envelope::META_MAX;
use crate::hist::{
    HISTORY_PAID_SEALED_MAX, HistoryKey, ManifestMeta, Materialized, PreparedHistory,
};
use crate::model::{DeviceId, Version};
use crate::remote::HistoryRef;
use crate::state::history::damage::{
    DamageBoundary, decode_acknowledged_gaps, encode_acknowledged_gaps,
};
use crate::strict;
use crate::vault::DEFLATE_LEVEL;

const PAYLOAD_MAX: usize = HISTORY_PAID_SEALED_MAX;
const ENCODED_MAX: usize = PAYLOAD_MAX.div_ceil(3) * 4;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct HistoryIntent {
    pub vault: String,
    pub interval: u64,
    pub oid: String,
    pub tip: Option<HistoryRef>,
    pub parent: Option<HistoryRef>,
    pub meta: ManifestMeta,
    pub deflated: Zeroizing<Vec<u8>>,
    pub equivalent_full: Option<SavedFull>,
    pub trial: Option<bool>,
    pub restart: bool,
    pub ack_gaps: BTreeMap<DeviceId, DamageBoundary>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct SavedFull {
    pub deflate: bool,
    pub deflated: Zeroizing<Vec<u8>>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct PublishedCheckpoint {
    pub interval: u64,
    pub oid: String,
    pub count: u64,
}

impl PublishedCheckpoint {
    pub(super) fn to_value(&self) -> serde_json::Value {
        serde_json::json!({"interval": self.interval, "oid": self.oid, "count": self.count})
    }

    pub(super) fn parse(raw: &str) -> Option<Self> {
        let fields = strict::object_raw(raw)?;
        let interval = strict::integer(&fields, "interval").filter(|value| *value > 0)?;
        let count = strict::integer(&fields, "count").filter(|value| *value > 0)?;
        let oid = strict::string(&fields, "oid").filter(|value| valid_oid(value))?;
        Some(Self {
            interval,
            oid,
            count,
        })
    }
}

impl HistoryIntent {
    pub fn new(
        vault: String,
        interval: u64,
        oid: String,
        tip: Option<HistoryRef>,
        prepared: &PreparedHistory,
    ) -> Option<Self> {
        let candidate = prepared.candidate();
        let meta = candidate.meta().clone();
        let full = prepared.equivalent_full();
        let deflated = stash_payload(candidate);
        let equivalent_full = (!meta.full).then(|| SavedFull {
            deflate: full.meta().deflate,
            deflated: stash_payload(full),
        });
        let parent = (!meta.full).then(|| tip.clone()).flatten();
        let intent = Self {
            vault,
            interval,
            oid,
            tip,
            parent,
            meta,
            deflated,
            equivalent_full,
            trial: None,
            restart: false,
            ack_gaps: BTreeMap::new(),
        };
        intent.valid().then_some(intent)
    }

    pub fn use_full_at(&mut self, tip: Option<HistoryRef>) {
        if let Some(full) = self.equivalent_full.take() {
            self.meta.full = true;
            self.meta.deflate = full.deflate;
            self.deflated = full.deflated;
        }
        self.meta.parent = tip.as_ref().map(|(key, _)| key.counter());
        self.tip = tip;
        self.parent = None;
    }

    pub fn materialize_full(&self, keys: &crate::vault::VaultKeys) -> Option<Materialized> {
        let mut meta = self.meta.clone();
        let bytes = if let Some(full) = &self.equivalent_full {
            meta.full = true;
            meta.deflate = full.deflate;
            &full.deflated
        } else {
            &self.deflated
        };
        crate::hist::open_saved_full(keys, meta, bytes)
    }

    pub fn seal_candidate(
        &self,
        keys: &crate::vault::VaultKeys,
        marker: Option<&crate::hist::ArchiveMarker>,
    ) -> Option<crate::vault::Sealed> {
        crate::hist::seal_saved_payload(keys, &self.meta, &self.deflated, marker)
    }

    pub(super) fn to_value(&self) -> serde_json::Value {
        let mut value = serde_json::json!({
            "vault": self.vault,
            "interval": self.interval,
            "oid": self.oid,
            "key": self.meta.key.wire_key(),
            "meta": serde_json::from_slice::<serde_json::Value>(&self.meta.canonical_json())
                .expect("canonical History metadata"),
            "tip": ref_wire(self.tip.as_ref()),
            "parent": ref_wire(self.parent.as_ref()),
            "deflated": to_b64url(&self.deflated),
            "equivalentFull": self.equivalent_full.as_ref().map(|full| serde_json::json!({
                "deflate": full.deflate,
                "deflated": to_b64url(&full.deflated),
            })),
        });
        if let Some(trial) = self.trial {
            value["trial"] = serde_json::json!(trial);
        }
        if self.restart {
            value["restart"] = serde_json::json!(true);
        }
        if !self.ack_gaps.is_empty() {
            value["ackGaps"] = serde_json::json!(encode_acknowledged_gaps(&self.ack_gaps));
        }
        value
    }

    pub(super) fn parse(raw: &str) -> Option<Self> {
        let wire = strict::object_raw(raw)?;
        let key = HistoryKey::parse(&strict::string(&wire, "key")?)?;
        let meta = strict::raw(&wire, "meta")?.as_bytes();
        let meta = crate::hist::parse_saved_meta(meta, &key)?;
        let intent = Self {
            vault: strict::string(&wire, "vault")?,
            interval: strict::integer(&wire, "interval")?,
            oid: strict::string(&wire, "oid")?,
            tip: parse_ref(strict::raw(&wire, "tip")?)?,
            parent: parse_ref(strict::raw(&wire, "parent")?)?,
            meta,
            deflated: decode_payload(strict::raw(&wire, "deflated")?)?,
            equivalent_full: parse_full(strict::raw(&wire, "equivalentFull")?)?,
            trial: strict::boolean(&wire, "trial"),
            restart: strict::boolean(&wire, "restart").unwrap_or(false),
            ack_gaps: if strict::boolean(&wire, "restart") == Some(true) {
                strict::raw(&wire, "ackGaps").map_or_else(BTreeMap::new, decode_acknowledged_gaps)
            } else {
                BTreeMap::new()
            },
        };
        intent.valid().then_some(intent)
    }

    fn valid(&self) -> bool {
        let tip_counter = self.tip.as_ref().map(|(key, _)| key.counter());
        let tip_valid = self.tip.as_ref().is_none_or(|(key, version)| {
            key.device() == self.meta.key.device()
                && key.counter() < self.meta.key.counter()
                && valid_etag(version.as_str())
        });
        (1..=strict::INT_MAX).contains(&self.interval)
            && crate::crypto::ids::decode_id(&self.vault).is_some()
            && valid_oid(&self.oid)
            && tip_valid
            && tip_counter == self.meta.parent
            && self.deflated.len() <= PAYLOAD_MAX
            && if self.meta.full {
                self.parent.is_none() && self.equivalent_full.is_none()
            } else {
                self.parent.is_some()
                    && self.parent == self.tip
                    && self
                        .equivalent_full
                        .as_ref()
                        .is_some_and(|full| full.deflated.len() <= PAYLOAD_MAX)
            }
    }
}

pub(crate) fn valid_oid(oid: &str) -> bool {
    oid.len() == 40
        && oid
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_etag(version: &str) -> bool {
    !version.is_empty() && version.len() <= META_MAX
}

fn ref_wire(reference: Option<&HistoryRef>) -> Option<(String, &str)> {
    reference.map(|(key, version)| (key.wire_key(), version.as_str()))
}

fn parse_ref(raw: &str) -> Option<Option<HistoryRef>> {
    if raw == "null" {
        return Some(None);
    }
    let (key, version): (String, String) = serde_json::from_str(raw).ok()?;
    Some(Some((HistoryKey::parse(&key)?, Version::new(version))))
}

fn parse_full(raw: &str) -> Option<Option<SavedFull>> {
    if raw == "null" {
        return Some(None);
    }
    let wire = strict::object_raw(raw)?;
    Some(Some(SavedFull {
        deflate: strict::boolean(&wire, "deflate")?,
        deflated: decode_payload(strict::raw(&wire, "deflated")?)?,
    }))
}

fn decode_payload(raw: &str) -> Option<Zeroizing<Vec<u8>>> {
    // adr:sync-runtime-quirks
    if raw.len() > ENCODED_MAX + 2 {
        return None;
    }
    let bytes = Zeroizing::new(from_b64url(&strict::string_raw(raw)?)?);
    (!bytes.is_empty() && bytes.len() <= PAYLOAD_MAX).then_some(bytes)
}

fn stash_payload(manifest: &crate::hist::PreparedManifest) -> Zeroizing<Vec<u8>> {
    let bytes = if manifest.meta().deflate {
        manifest.payload().to_vec()
    } else {
        miniz_oxide::deflate::compress_to_vec(manifest.payload(), DEFLATE_LEVEL)
    };
    Zeroizing::new(bytes)
}
