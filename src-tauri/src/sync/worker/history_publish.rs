use super::*;
use crate::sync::history_capture::{
    eligibility::{Eligibility, EligibleTree},
    reader::{CaptureReader, Park},
    replay::Queued,
};
use git2::Oid;
use kalem_sync_engine::{
    engine::{Engine, history_write::HistoryCheckpoint},
    hist::{ArchiveRow, HistoryCut},
    model::Key,
    remote::RemoteOp,
};

pub(in crate::sync) enum PublishTurn {
    More,
    Staged,
    Hold,
}

pub(in crate::sync) struct Publication {
    front: Queued,
    restart: bool,
    phase: Option<Build>,
}

enum Build {
    Select(Eligibility),
    Archive(Archive),
}

struct Archive {
    tree: EligibleTree,
    paths: std::vec::IntoIter<String>,
    rows: BTreeMap<String, ArchiveRow>,
    sizes: Vec<(Key, u64)>,
}

impl Publication {
    pub(in crate::sync) fn open(
        reader: &CaptureReader,
        front: Queued,
        limit: u64,
        restart: bool,
    ) -> Result<Self, Park> {
        let phase = Build::Select(Eligibility::new(
            reader.publication_tree(front.oid.0)?,
            limit,
        )?);
        Ok(Self {
            front,
            restart,
            phase: Some(phase),
        })
    }

    pub(super) fn matches(&self, front: Queued, restart: bool) -> bool {
        self.front == front && self.restart == restart
    }

    pub(in crate::sync) fn turn(
        &mut self,
        now: Millis,
        engine: &mut Engine,
        trial: bool,
    ) -> PublishTurn {
        let Some(phase) = self.phase.take() else {
            return PublishTurn::Hold;
        };
        match phase {
            Build::Select(mut selection) => match selection.turn() {
                Ok(false) => {
                    self.phase = Some(Build::Select(selection));
                    PublishTurn::More
                }
                Ok(true) => {
                    let tree = selection.finish().expect("complete History selection");
                    self.phase = Some(Build::Archive(Archive::new(tree)));
                    PublishTurn::More
                }
                Err(_) => PublishTurn::Hold,
            },
            Build::Archive(mut archive) => {
                let next = archive.turn(now, engine, self.front, self.restart, trial);
                if matches!(next, PublishTurn::More) {
                    self.phase = Some(Build::Archive(archive));
                }
                next
            }
        }
    }
}

impl Archive {
    fn new(tree: EligibleTree) -> Self {
        Self {
            paths: tree.files.keys().cloned().collect::<Vec<_>>().into_iter(),
            tree,
            rows: BTreeMap::new(),
            sizes: Vec::new(),
        }
    }

    fn turn(
        &mut self,
        now: Millis,
        engine: &mut Engine,
        front: Queued,
        restart: bool,
        trial: bool,
    ) -> PublishTurn {
        if let Some(path) = self.paths.next() {
            let Ok(bytes) = self.tree.blob(&path) else {
                return PublishTurn::Hold;
            };
            let identity = &self.tree.files[&path].identity;
            #[cfg(test)]
            crate::sync::command_timing_tests::at_phase(
                crate::sync::command_timing_tests::Phase::Blob(bytes.len()),
            );
            let Ok((row, sealed_size)) = engine.history_archive_row(&path, identity, &bytes) else {
                return PublishTurn::Hold;
            };
            self.sizes.push((row.blob.clone(), sealed_size));
            self.rows.insert(path, row);
            return PublishTurn::More;
        }
        let Ok(time) = u64::try_from(self.tree.time().seconds()) else {
            return PublishTurn::Hold;
        };
        let Some(time) = time.checked_mul(1000) else {
            return PublishTurn::Hold;
        };
        let trailers = crate::core::git::trailers(self.tree.message());
        let Some(reason) = trailers
            .get("Kalem-Reason")
            .or_else(|| trailers.get("Kalem-Kind"))
        else {
            return PublishTurn::Hold;
        };
        let checkpoint = HistoryCheckpoint {
            oid: &front.oid.0.to_string(),
            time,
            reason,
            title: trailers
                .get("Kalem-Title")
                .map(String::as_str)
                .filter(|title| !title.is_empty()),
            after_gap: front.gap.is_some(),
            restart,
            cut: HistoryCut {
                archive: std::mem::take(&mut self.rows),
                coverage: self.tree.coverage.clone(),
                witnesses: BTreeMap::new(),
            },
            blob_sizes: &self.sizes,
            trial,
        };
        if engine.stage_history(now, checkpoint) == Ok(true) {
            PublishTurn::Staged
        } else {
            PublishTurn::Hold
        }
    }
}

pub(in crate::sync) fn supply_history_blob(
    reader: &CaptureReader,
    now: Millis,
    engine: &mut Engine,
) -> bool {
    let Some(dependency) = engine.history_blob_needed(now) else {
        return false;
    };
    let Ok(oid) = Oid::from_str(dependency.oid) else {
        return false;
    };
    let Ok(bytes) = reader.publication_blob(oid, dependency.path, dependency.size) else {
        return false;
    };
    let key = dependency.key.clone();
    engine.supply_history_blob(now, &oid.to_string(), &key, &bytes)
}

impl<P: FnMut(&[u8], u64) -> Result<(), PersistFailed>> Driver<P> {
    pub(super) fn history_op(&self, op: &RemoteOp) -> bool {
        self.engine.is_history_operation(op)
    }

    pub(super) fn admit_history_handoff(
        &mut self,
        now: Millis,
        interval: Option<u64>,
        op: &RemoteOp,
    ) -> bool {
        if interval.is_some()
            && self
                .engine
                .history_handoff(now, &self.gov.lock(), interval, op)
        {
            return true;
        }
        self.outstanding = None;
        self.engine.defer_history_handoff();
        false
    }
}

impl Vault {
    pub(super) fn history_handoff_token(&self, op: &RemoteOp) -> Option<Option<u64>> {
        self.driver
            .as_ref()?
            .history_op(op)
            .then_some(self.history_grant)
    }

    pub(super) fn admit_history_handoff(
        &mut self,
        now: Millis,
        interval: Option<u64>,
        op: &RemoteOp,
    ) -> bool {
        let grant =
            interval.filter(|token| self.closing.is_none() && self.history_grant == Some(*token));
        self.wake = Wake::Now;
        self.driver
            .as_mut()
            .is_some_and(|driver| driver.admit_history_handoff(now, grant, op))
    }
}
