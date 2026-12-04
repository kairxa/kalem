use super::*;

const FIRST_DAMAGE_WAIT: u64 = 120_000;
const MAX_DAMAGE_WAIT: u64 = 3_600_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BlockedHead {
    Unreadable,
    Regression,
    Contradiction,
    ForeignScope,
}

impl BlockedHead {
    pub(crate) fn is_damage(self) -> bool {
        self != Self::ForeignScope
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct DamageBoundary {
    pub(crate) from: Option<HistoryKey>,
    pub(crate) digest: B3,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct DamagedBackoff {
    pub(crate) kind: BlockedHead,
    pub(crate) boundary: DamageBoundary,
    pub(crate) delay_ms: u64,
    pub(crate) retry_at_wall: WallMillis,
}

impl DamagedBackoff {
    pub(crate) fn schedule(
        kind: BlockedHead,
        boundary: DamageBoundary,
        wall: WallMillis,
        prior: Option<&Self>,
    ) -> Self {
        let delay_ms = prior
            .filter(|prior| prior.boundary == boundary && !prior.awaiting_probe())
            .map_or(FIRST_DAMAGE_WAIT, |prior| {
                (prior.delay_ms * 2).min(MAX_DAMAGE_WAIT)
            });
        let retry_at_wall = WallMillis::from_unix_ms(wall.unix_ms().saturating_add(delay_ms));
        Self {
            kind,
            boundary,
            delay_ms,
            retry_at_wall,
        }
    }

    pub(crate) fn awaiting_probe(&self) -> bool {
        self.delay_ms == 0
    }

    pub(crate) fn restore_deadline(&self, now: Millis, wall: WallMillis) -> Millis {
        let sample = crate::model::WallSample { elapsed: now, wall };
        crate::model::WallSample::elapsed_until(
            Some(sample),
            now,
            self.retry_at_wall,
            self.delay_ms,
        )
    }
}

type DamageWire = (String, String, Option<String>, String, u64, u64);

pub(super) fn encode_damage(records: &BTreeMap<DeviceId, DamagedBackoff>) -> Vec<DamageWire> {
    records
        .iter()
        .filter_map(|(device, record)| {
            let kind = match record.kind {
                BlockedHead::Unreadable => "unreadable",
                BlockedHead::Regression => "regression",
                BlockedHead::Contradiction => "contradiction",
                BlockedHead::ForeignScope => return None,
            };
            Some((
                device.as_str().to_owned(),
                kind.to_owned(),
                record.boundary.from.as_ref().map(HistoryKey::wire_key),
                record.boundary.digest.to_b64url(),
                record.delay_ms,
                record.retry_at_wall.unix_ms(),
            ))
        })
        .collect()
}

fn decode_damage_row(raw: &serde_json::value::RawValue) -> Option<(DeviceId, DamagedBackoff)> {
    let (device, kind, from, digest, delay_ms, retry_at_wall): DamageWire =
        serde_json::from_str(raw.get()).ok()?;
    let kind = match kind.as_str() {
        "unreadable" => BlockedHead::Unreadable,
        "regression" => BlockedHead::Regression,
        "contradiction" => BlockedHead::Contradiction,
        _ => return None,
    };
    let device = DeviceId::parse(&device)?;
    let from = match (kind, from) {
        (BlockedHead::Regression, None) => None,
        (BlockedHead::Regression, Some(_)) | (_, None) => return None,
        (_, Some(key)) => Some(HistoryKey::parse(&key).filter(|key| key.device() == &device)?),
    };
    if delay_ms != 0 && !(FIRST_DAMAGE_WAIT..=MAX_DAMAGE_WAIT).contains(&delay_ms) {
        return None;
    }
    Some((
        device,
        DamagedBackoff {
            kind,
            boundary: DamageBoundary {
                from,
                digest: B3::parse_b64url(&digest)?,
            },
            delay_ms,
            retry_at_wall: WallMillis::from_unix_ms(retry_at_wall),
        },
    ))
}

pub(super) fn decode_damage(raw: &str) -> BTreeMap<DeviceId, DamagedBackoff> {
    let Ok(entries) = serde_json::from_str::<Vec<Box<serde_json::value::RawValue>>>(raw) else {
        return BTreeMap::new();
    };
    entries
        .iter()
        .take(ROW_LIMIT)
        .filter_map(|row| decode_damage_row(row))
        .collect()
}

type AckGapWire = (String, Option<String>, String);

pub(super) fn encode_acknowledged_gaps(
    gaps: &BTreeMap<DeviceId, DamageBoundary>,
) -> Vec<AckGapWire> {
    gaps.iter()
        .map(|(device, boundary)| {
            (
                device.as_str().to_owned(),
                boundary.from.as_ref().map(HistoryKey::wire_key),
                boundary.digest.to_b64url(),
            )
        })
        .collect()
}

fn decode_acknowledged_gap_row(
    raw: &serde_json::value::RawValue,
) -> Option<(DeviceId, DamageBoundary)> {
    let (device, from, digest): AckGapWire = serde_json::from_str(raw.get()).ok()?;
    let device = DeviceId::parse(&device)?;
    let from = match from {
        None => None,
        Some(key) => Some(HistoryKey::parse(&key).filter(|key| key.device() == &device)?),
    };
    Some((
        device,
        DamageBoundary {
            from,
            digest: B3::parse_b64url(&digest)?,
        },
    ))
}

pub(super) fn decode_acknowledged_gaps(raw: &str) -> BTreeMap<DeviceId, DamageBoundary> {
    let Ok(entries) = serde_json::from_str::<Vec<Box<serde_json::value::RawValue>>>(raw) else {
        return BTreeMap::new();
    };
    entries
        .iter()
        .take(ROW_LIMIT)
        .filter_map(|row| decode_acknowledged_gap_row(row))
        .collect()
}
