use std::path::PathBuf;
use std::rc::Rc;

use git2::Oid;

use super::eligibility::Eligibility;
use super::reader::{CaptureReader, Discovery, Interval, Park, TreeScan};
use super::replay::{Anchor, Replay, Unverified};
use crate::core::git::MAX_FILE;
use crate::core::git::checkpoint::CheckpointContext;

pub(in crate::sync) struct Walk {
    root: PathBuf,
    git_dir: PathBuf,
    start: Option<Anchor>,
    phase: Phase,
}

#[derive(Default)]
enum Phase {
    #[default]
    Open,
    Tip(CaptureReader),
    Ancestry(Interval),
    Check(Interval, Anchor, Box<Eligibility>),
    Retry(Interval, Anchor),
}

impl Walk {
    pub(in crate::sync) fn new(root: PathBuf, git_dir: PathBuf, start: Option<Oid>) -> Self {
        Self {
            root,
            git_dir,
            start: start.map(Anchor),
            phase: Phase::Open,
        }
    }

    pub(in crate::sync) fn publication_reader(
        &self,
        context: &Rc<CheckpointContext>,
    ) -> Result<CaptureReader, Park> {
        CaptureReader::open(&self.root, &self.git_dir, Rc::clone(context))
    }

    pub(in crate::sync) fn turn(
        &mut self,
        context: &Rc<CheckpointContext>,
        state: &mut Replay,
    ) -> bool {
        if state.is_full() {
            self.phase = Phase::Open;
            return false;
        }
        match std::mem::take(&mut self.phase) {
            Phase::Open => match CaptureReader::open(&self.root, &self.git_dir, Rc::clone(context))
            {
                Ok(reader) => self.keep(Phase::Tip(reader)),
                Err(_) => self.unverified(state),
            },
            Phase::Tip(reader) => self.read_tip(reader, state),
            Phase::Ancestry(mut walk) => match walk.discovery_turn() {
                Ok(Discovery::Walking) => self.keep(Phase::Ancestry(walk)),
                Ok(Discovery::Version(oid, scan)) => {
                    if state.parked.is_some_and(|parked| parked.oid.0 != oid) {
                        return self.unverified(state);
                    }
                    state.unreadable = None;
                    self.check(walk, Anchor(oid), scan, state)
                }
                Ok(Discovery::Done) => self.keep(Phase::Open),
                Err(_) => self.unverified(state),
            },
            Phase::Check(walk, oid, mut check) => match check.turn() {
                Ok(true) => {
                    state.record_ready(oid);
                    self.keep(Phase::Ancestry(walk))
                }
                Ok(false) => self.keep(Phase::Check(walk, oid, check)),
                Err(reason) => self.park(walk, oid, &reason, state),
            },
            Phase::Retry(walk, oid) => {
                let scan = walk.retry_tree(oid.0);
                self.check(walk, oid, scan, state)
            }
        }
    }

    fn read_tip(&mut self, reader: CaptureReader, state: &mut Replay) -> bool {
        let after = state.replay_cursor.or(self.start);
        let parked_tail = state
            .parked
            .is_some_and(|parked| Some(parked.oid) == state.replay_end);
        let end = if state.replay_end.is_some() && state.replay_end != after && !parked_tail {
            state.replay_end
        } else {
            let Ok(end) = reader.tip() else {
                return self.unverified(state);
            };
            let tip = end.map(Anchor);
            if parked_tail && (tip.is_none() || tip == after) {
                state.replay_end
            } else {
                tip
            }
        };
        if end == after {
            state.unreadable = None;
            return false;
        }
        if end.is_none() {
            return self.unverified(state);
        }
        state.replay_end = end;
        self.keep(Phase::Ancestry(
            reader.resume_interval(after.map(|oid| oid.0), end.map(|oid| oid.0)),
        ))
    }

    fn check(
        &mut self,
        walk: Interval,
        oid: Anchor,
        scan: Result<TreeScan, Park>,
        state: &mut Replay,
    ) -> bool {
        match scan.and_then(|scan| Eligibility::new(scan, MAX_FILE)) {
            Ok(check) => self.keep(Phase::Check(walk, oid, Box::new(check))),
            Err(reason) => self.park(walk, oid, &reason, state),
        }
    }

    fn park(&mut self, walk: Interval, oid: Anchor, reason: &Park, state: &mut Replay) -> bool {
        let retried = state.parked.is_some_and(|parked| parked.oid == oid);
        if state.record_parked(oid, reason, walk.has_successor()) {
            return self.keep(Phase::Ancestry(walk));
        }
        if !retried {
            return self.keep(Phase::Retry(walk, oid));
        }
        false
    }

    fn unverified(&self, state: &mut Replay) -> bool {
        state.unreadable = Some(Unverified {
            after: state.replay_cursor.or(self.start),
            through: state.replay_end,
        });
        false
    }

    fn keep(&mut self, phase: Phase) -> bool {
        self.phase = phase;
        true
    }
}
