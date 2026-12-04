use std::fmt;

use crate::model::DeviceId;

mod codec;
mod preflight;
pub(crate) use codec::{
    open_saved_full, parse_saved_meta, publication_id, read_sealed_marker, seal_saved_payload,
};

pub use codec::writer::{
    HistoryCut, HistoryPublication, HistoryWrite, PreparedHistory, PreparedManifest,
    prepare_history,
};
pub use preflight::{
    CheckpointSize, HistoryServiceLimits, ManifestSize, PreflightStop, Representation, preflight,
};

pub use codec::{
    ARCHIVE_MARKER_META_MAX, ArchiveMarker, ArchiveRow, Coverage, HISTORY_INFLATED_MAX,
    HISTORY_PAID_SEALED_MAX, HISTORY_READER_SEALED_MAX, HISTORY_ROW_MAX, HISTORY_TRIAL_SEALED_MAX,
    HeadEvidence, Manifest, ManifestMeta, ManifestPayload, MaterializeError, Materialized,
    Omission, archive_blob_ids, archive_digest_ids, writer_sealed_allowance,
};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(Debug))]
pub struct HistoryKey {
    device: DeviceId,
    counter: u64,
}

pub(crate) const MAX_COUNTER: u64 = 9_999_999_999_999;

impl HistoryKey {
    #[must_use]
    pub fn new(device: DeviceId, counter: u64) -> Option<Self> {
        (1..=MAX_COUNTER)
            .contains(&counter)
            .then_some(Self { device, counter })
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (device, counter) = text.strip_prefix("h/")?.split_once('/')?;
        if counter.len() != 13 || !counter.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        HistoryKey::new(DeviceId::parse(device)?, counter.parse().ok()?)
    }

    #[must_use]
    pub fn device(&self) -> &DeviceId {
        &self.device
    }

    #[must_use]
    pub fn counter(&self) -> u64 {
        self.counter
    }

    #[must_use]
    pub fn wire_key(&self) -> String {
        format!("h/{}/{:013}", self.device.as_str(), self.counter)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistError {
    DeltaWithoutParent,
}

impl fmt::Display for HistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeltaWithoutParent => write!(f, "a delta manifest needs a parent"),
        }
    }
}

impl std::error::Error for HistError {}

pub fn check_parent_full(parent: Option<u64>, full: bool) -> Result<(), HistError> {
    if !full && parent.is_none() {
        return Err(HistError::DeltaWithoutParent);
    }
    Ok(())
}

pub const KNOWN_REASONS: [&str; 18] = [
    "idle",
    "interval",
    "blur",
    "close",
    "before_replace",
    "before_restore",
    "before_resolve",
    "manual",
    "before_delete",
    "before_revision_end",
    "before_research_remove",
    "before_apply",
    "before_sync",
    "snapshot",
    "restore",
    "replace",
    "resolve",
    "apply",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReasonError {
    Shape,
}

impl fmt::Display for ReasonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape => write!(f, "a reason is 1 to 32 of a-z_"),
        }
    }
}

impl std::error::Error for ReasonError {}

pub fn check_reason(reason: &str) -> Result<bool, ReasonError> {
    let ok = !reason.is_empty()
        && reason.len() <= 32
        && reason.bytes().all(|b| b == b'_' || b.is_ascii_lowercase());
    if !ok {
        return Err(ReasonError::Shape);
    }
    Ok(KNOWN_REASONS.contains(&reason))
}

#[cfg(test)]
mod tests {
    #[test]
    fn history_keys_have_one_spelling_and_positive_counters() {
        use super::HistoryKey;
        let address = "h/abcd2345/0000000000042";
        let key = HistoryKey::parse(address).expect("canonical key");
        assert_eq!(key.device().as_str(), "abcd2345");
        assert_eq!(key.counter(), 42);
        assert_eq!(key.wire_key(), address);
        for invalid in [
            "f/abcd2345/0000000000042",
            "h/Abcd2345/0000000000042",
            "h/abcd2345/0000000000000",
            "h/abcd2345/42",
            "h/abcd2345/10000000000000",
            "h/abcd2345/+000000000042",
            "h/abcd2345/0000000000042/x",
        ] {
            assert!(HistoryKey::parse(invalid).is_none(), "{invalid}");
        }
    }
    use super::*;

    #[test]
    fn parent_full_both_ways() {
        assert!(check_parent_full(None, true).is_ok());
        assert_eq!(
            check_parent_full(None, false),
            Err(HistError::DeltaWithoutParent)
        );
        assert!(check_parent_full(Some(41), false).is_ok());
        assert!(check_parent_full(Some(41), true).is_ok());
    }

    #[test]
    fn reason_is_an_open_set() {
        for reason in KNOWN_REASONS {
            assert_eq!(check_reason(reason), Ok(true), "{reason}");
        }
        let longest = "a".repeat(32);
        for reason in ["defrag", "before_sweep", "z", longest.as_str()] {
            assert_eq!(check_reason(reason), Ok(false), "{reason}");
        }
        let toolong = "a".repeat(33);
        for reason in [
            "",
            toolong.as_str(),
            "Idle",
            "IDLE",
            "before restore",
            "x1",
            "é",
        ] {
            assert_eq!(check_reason(reason), Err(ReasonError::Shape), "{reason:?}");
        }
    }

    #[test]
    fn launch_history_envelope_limits_hold() {
        let single_put_max = usize::try_from(crate::hosted::objects::SINGLE_PUT_MAX).unwrap();
        assert_eq!(HISTORY_INFLATED_MAX, 64 * 1024 * 1024);
        assert_eq!(HISTORY_ROW_MAX, 200_000);
        assert_eq!(HISTORY_TRIAL_SEALED_MAX, 4_000_000);
        assert_eq!(HISTORY_PAID_SEALED_MAX, 16 * 1024 * 1024);
        assert_eq!(HISTORY_READER_SEALED_MAX, HISTORY_PAID_SEALED_MAX);
        assert_eq!(ARCHIVE_MARKER_META_MAX, 100);
        assert_eq!(writer_sealed_allowance(true, 5_066_813), 3_800_000);
        assert_eq!(writer_sealed_allowance(false, single_put_max), 15_938_355);
        assert_eq!(writer_sealed_allowance(true, 2_000_000), 1_900_000);
        assert_eq!(writer_sealed_allowance(false, 10_000_000), 9_500_000);
    }
}
