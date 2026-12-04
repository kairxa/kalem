use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use miniz_oxide::deflate::compress_to_vec;
use zeroize::Zeroizing;

use super::{
    ARCHIVE_MARKER_META_MAX, ArchiveMarker, ArchiveRow, Coverage, HISTORY_INFLATED_MAX, HistoryKey,
    Manifest, ManifestMeta, ManifestPayload, Materialized, Omission, Stamp, VaultKeys,
    canonical_payload, check_reason, history_context, read_meta, read_payload,
};
use crate::{
    crypto::{envelope, secret::random_array},
    hist::preflight::check_row_counts,
    hist::{
        CheckpointSize, HistoryServiceLimits, ManifestSize, PreflightStop, Representation,
        preflight,
    },
    model::Key,
    vault::{DEFLATE_LEVEL, SealFail, Sealed, seal_with},
};

#[derive(Clone)]
pub struct HistoryCut {
    pub archive: BTreeMap<String, ArchiveRow>,
    pub witnesses: BTreeMap<[u8; 16], Stamp>,
    pub coverage: Coverage,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HistoryPublication {
    Continuous,
    AfterGap,
    TipRecovery,
    ParentRecovery,
}

pub struct HistoryWrite<'a> {
    pub key: HistoryKey,
    pub time: u64,
    pub reason: &'a str,
    pub title: Option<&'a str>,
    pub parent: Option<&'a HistoryKey>,
    pub previous: Option<&'a Materialized>,
    pub confirmed: u64,
    pub publication: HistoryPublication,
    pub floors: &'a BTreeMap<[u8; 16], Stamp>,
    pub history_only_blob_sizes: &'a [(Key, u64)],
    pub pub_id: Option<[u8; 16]>,
}

pub struct PreparedManifest {
    scope: String,
    meta: ManifestMeta,
    payload: Zeroizing<Vec<u8>>,
    size: ManifestSize,
}

impl PreparedManifest {
    #[must_use]
    pub fn meta(&self) -> &ManifestMeta {
        &self.meta
    }

    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    #[must_use]
    pub fn size(&self) -> ManifestSize {
        self.size
    }

    pub fn seal(&self, keys: &VaultKeys) -> Result<Sealed, SealFail> {
        self.seal_with_marker(keys, None)
    }

    pub fn seal_with_marker(
        &self,
        keys: &VaultKeys,
        marker: Option<&ArchiveMarker>,
    ) -> Result<Sealed, SealFail> {
        if keys.rpid != self.scope {
            return Err(SealFail::KeyMismatch);
        }
        seal_with(
            keys.content.expose(),
            &history_context(&self.scope, &self.meta.key),
            &self.meta.sealed_json(marker),
            &self.payload,
        )
        .map_err(SealFail::Seal)
    }
}

pub struct PreparedHistory {
    full: PreparedManifest,
    delta: Option<PreparedManifest>,
    cut: Materialized,
}

impl PreparedHistory {
    #[must_use]
    pub fn candidate(&self) -> &PreparedManifest {
        self.delta.as_ref().unwrap_or(&self.full)
    }

    #[must_use]
    pub fn equivalent_full(&self) -> &PreparedManifest {
        &self.full
    }

    #[must_use]
    pub fn cut(&self) -> &Materialized {
        &self.cut
    }
}

pub fn prepare_history(
    keys: &VaultKeys,
    write: &HistoryWrite<'_>,
    cut: &HistoryCut,
    limits: &HistoryServiceLimits,
) -> Result<PreparedHistory, PreflightStop> {
    let (cut, largest_history_blob) =
        apply_single_put_limit(cut, write.history_only_blob_sizes, limits.single_put_max);
    let archive_rows = cut.archive.len();
    let witness_rows = cut.witnesses.len();
    check_row_counts(archive_rows, witness_rows)?;
    let delta_base = delta_base(&keys.rpid, write)?;
    let meta = new_full_meta(write)?;
    let (full, cut) = prepare_full(keys, meta, &cut)?;
    if !cut.covers(write.floors)
        || write
            .previous
            .is_some_and(|previous| !cut.covers(previous.witnesses()))
    {
        return Err(PreflightStop::HoldWitnessCoverage);
    }
    let delta = delta_base.and_then(|base| prepare_delta(&full, base, &cut));
    let representation = preflight(
        &CheckpointSize {
            archive_rows,
            witness_rows,
            full: full.size(),
            delta: delta.as_ref().map(PreparedManifest::size),
            largest_history_blob,
        },
        limits,
    )?;
    let delta = if representation == Representation::Delta {
        delta
    } else {
        None
    };
    Ok(PreparedHistory { full, delta, cut })
}

fn apply_single_put_limit<'a>(
    cut: &'a HistoryCut,
    sizes: &[(Key, u64)],
    single_put_max: u64,
) -> (Cow<'a, HistoryCut>, u64) {
    let mut largest = 0;
    let mut oversized = BTreeSet::new();
    for (key, size) in sizes {
        if *size > single_put_max {
            oversized.insert(key);
        } else {
            largest = largest.max(*size);
        }
    }
    if oversized.is_empty() {
        return (Cow::Borrowed(cut), largest);
    }
    let mut eligible = cut.clone();
    eligible.archive.retain(|path, row| {
        if oversized.contains(&row.blob) {
            eligible
                .coverage
                .omitted
                .insert(path.clone(), Omission::TooLarge);
            false
        } else {
            true
        }
    });
    (Cow::Owned(eligible), largest)
}

fn delta_base<'a>(
    scope: &str,
    write: &HistoryWrite<'a>,
) -> Result<Option<&'a Materialized>, PreflightStop> {
    let parent = write.parent;
    if parent.is_some_and(|key| {
        key.device() != write.key.device() || key.counter() >= write.key.counter()
    }) || (parent.is_none()
        && write.confirmed != 0
        && write.publication == HistoryPublication::Continuous)
    {
        return Err(PreflightStop::InvalidManifest);
    }
    if write
        .previous
        .is_some_and(|base| base.scope != scope || parent != Some(&base.meta().key))
    {
        return Err(PreflightStop::MissingBase);
    }
    let needs_full = parent.is_none()
        || write.confirmed % 50 == 49
        || write.publication != HistoryPublication::Continuous;
    if needs_full {
        Ok(None)
    } else {
        write.previous.map(Some).ok_or(PreflightStop::MissingBase)
    }
}

fn new_full_meta(write: &HistoryWrite<'_>) -> Result<ManifestMeta, PreflightStop> {
    if check_reason(write.reason) != Ok(true) {
        return Err(PreflightStop::InvalidManifest);
    }
    let meta = ManifestMeta {
        key: write.key.clone(),
        time: write.time,
        reason: write.reason.to_owned(),
        title: write.title.map(str::to_owned),
        parent: write.parent.map(HistoryKey::counter),
        full: true,
        deflate: false,
        tx_id: *random_array().map_err(|_| PreflightStop::Random)?,
        pub_id: write.pub_id,
    };
    read_meta(&meta.canonical_json(), &meta.key).ok_or(PreflightStop::InvalidManifest)
}

fn prepare_full(
    keys: &VaultKeys,
    meta: ManifestMeta,
    cut: &HistoryCut,
) -> Result<(PreparedManifest, Materialized), PreflightStop> {
    let json = Zeroizing::new(canonical_payload(
        &cut.archive,
        &BTreeSet::new(),
        &cut.witnesses,
        &cut.coverage,
    ));
    if json.len() > HISTORY_INFLATED_MAX {
        return Err(PreflightStop::HoldFullInflated);
    }
    let payload = read_payload(&json, keys, true).ok_or(PreflightStop::InvalidManifest)?;
    if payload.files != cut.archive {
        return Err(PreflightStop::InvalidManifest);
    }
    let full =
        encode_representation(&keys.rpid, meta, json).ok_or(PreflightStop::InvalidManifest)?;
    let materialized = Manifest {
        scope: keys.rpid.clone(),
        meta: full.meta.clone(),
        payload,
        archive_marker: None,
    }
    .materialize(None)
    .map_err(|_| PreflightStop::InvalidManifest)?;
    Ok((full, materialized))
}

fn prepare_delta(
    full: &PreparedManifest,
    base: &Materialized,
    current: &Materialized,
) -> Option<PreparedManifest> {
    let payload = ManifestPayload {
        files: current
            .archive()
            .iter()
            .filter(|(path, row)| base.archive().get(*path) != Some(*row))
            .map(|(path, row)| (path.clone(), row.clone()))
            .collect(),
        removed: base
            .archive()
            .keys()
            .filter(|path| !current.archive().contains_key(*path))
            .cloned()
            .collect(),
        observations: current
            .witnesses()
            .iter()
            .filter(|(key, stamp)| base.witnesses().get(*key).is_none_or(|old| old < *stamp))
            .map(|(key, stamp)| (*key, stamp.clone()))
            .collect(),
        coverage: current.coverage().clone(),
    };
    let meta = ManifestMeta {
        full: false,
        ..full.meta.clone()
    };
    encode_representation(&full.scope, meta, Zeroizing::new(payload.canonical_json()))
}

fn encode_representation(
    scope: &str,
    mut meta: ManifestMeta,
    json: Zeroizing<Vec<u8>>,
) -> Option<PreparedManifest> {
    let inflated = json.len();
    if inflated > HISTORY_INFLATED_MAX {
        return None;
    }
    let deflated = Zeroizing::new(compress_to_vec(&json, DEFLATE_LEVEL));
    meta.deflate = deflated.len() < inflated;
    let payload = if meta.deflate { deflated } else { json };
    let sealed = envelope::sealed_len(
        meta.canonical_json().len() + ARCHIVE_MARKER_META_MAX,
        payload.len(),
    )?;
    Some(PreparedManifest {
        scope: scope.to_owned(),
        meta,
        payload,
        size: ManifestSize { inflated, sealed },
    })
}

#[cfg(test)]
mod tests;
