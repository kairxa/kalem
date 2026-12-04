use super::{HISTORY_INFLATED_MAX, HISTORY_ROW_MAX, writer_sealed_allowance};

pub struct HistoryServiceLimits {
    pub trial: bool,
    pub single_put_max: u64,
}

#[derive(Clone, Copy)]
pub struct ManifestSize {
    pub inflated: usize,
    pub sealed: usize,
}

pub struct CheckpointSize {
    pub archive_rows: usize,
    pub witness_rows: usize,
    pub full: ManifestSize,
    pub delta: Option<ManifestSize>,
    pub largest_history_blob: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Representation {
    Full,
    Delta,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PreflightStop {
    ParkArchiveRows,
    HoldWitnessRows,
    HoldFullInflated,
    HoldFullSealed,
    HoldBlobSinglePut,
    HoldWitnessCoverage,
    InvalidManifest,
    MissingBase,
    Random,
}

pub fn preflight(
    size: &CheckpointSize,
    limits: &HistoryServiceLimits,
) -> Result<Representation, PreflightStop> {
    check_row_counts(size.archive_rows, size.witness_rows)?;
    if size.full.inflated > HISTORY_INFLATED_MAX {
        return Err(PreflightStop::HoldFullInflated);
    }
    let single_put = usize::try_from(limits.single_put_max).unwrap_or(usize::MAX);
    let allowance = writer_sealed_allowance(limits.trial, single_put);
    if size.full.sealed > allowance {
        return Err(PreflightStop::HoldFullSealed);
    }
    if size.largest_history_blob > limits.single_put_max {
        return Err(PreflightStop::HoldBlobSinglePut);
    }
    if size
        .delta
        .is_some_and(|delta| delta.inflated <= HISTORY_INFLATED_MAX && delta.sealed <= allowance)
    {
        Ok(Representation::Delta)
    } else {
        Ok(Representation::Full)
    }
}

pub(super) fn check_row_counts(
    archive_rows: usize,
    witness_rows: usize,
) -> Result<(), PreflightStop> {
    if witness_rows > HISTORY_ROW_MAX {
        return Err(PreflightStop::HoldWitnessRows);
    }
    if archive_rows > HISTORY_ROW_MAX {
        return Err(PreflightStop::ParkArchiveRows);
    }
    Ok(())
}
