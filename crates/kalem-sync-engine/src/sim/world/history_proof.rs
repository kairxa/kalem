use super::*;
use crate::crypto::envelope::Context;
use crate::engine::history_write::{HistoryCheckpoint, HistoryPublishHold};
use crate::hist::{Coverage, HistoryCut};
use crate::model::Version;
use crate::remote::Current;
use crate::remote::mem::{Contradict, ReceiptLie, protocol_hash};
use crate::sim::oracle::history;

mod mismatch;
mod records;
use mismatch::{ReadEvent, ReadMismatchTracker};
use records::{InFlight, PendingDelayedAppend, RangeParts, TrueObject};

const INTERVAL: u64 = 1;

pub(super) const DAY: u64 = crate::gov::DAY_MS;

const HALF_DAY: i64 = 43_200_000;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct TrueBytes {
    pub dev: usize,
    pub bid: String,
    pub version: String,
    pub hash: [u8; 32],
    pub session: u64,
    pub skew: i64,
    pub dev_wall: u64,
    pub wall_skew: i64,
    pub at: u64,
    pub seq: u64,
    pub kind: Truth,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Truth {
    Held,
    Acknowledged,
    Echoed,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Stated {
    pub dev: usize,
    pub bid: String,
    pub tuple: Option<(String, [u8; 32])>,
    pub session: u64,
    pub epoch: Option<String>,
    pub seq: u64,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct StagedOrigin {
    pub oid: String,
    pub staging_seq: u64,
    pub repair: bool,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct AppendSeen {
    pub dev: usize,
    pub op: usize,
    pub session: u64,
    pub epoch: Option<String>,
    pub at: u64,
    pub seq: u64,
    pub skew: i64,
    pub dev_wall: u64,
    pub min_wall_skew: i64,
    pub max_skew: i64,
    pub staged: Option<StagedOrigin>,
    pub pub_id: Option<[u8; 16]>,
    pub marker: Option<([u8; 32], u64)>,
    pub named: BTreeSet<String>,
    pub broken: Option<&'static str>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct AnchorSeen {
    pub dev: usize,
    pub session: u64,
    pub epoch: Option<String>,
    pub seq: u64,
    pub shown: BTreeSet<String>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ListingSeen {
    pub dev: usize,
    pub session: u64,
    pub epoch: Option<String>,
    pub op: usize,
    pub mismatch_relist: bool,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct BlobRequest {
    pub dev: usize,
    pub op: usize,
    pub create: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ProofCounts {
    pub checkpoints: u64,
    pub staged: u64,
    pub appends: u64,
    pub late_commits: u64,
    pub blob_creates: u64,
    pub blob_reads: u64,
    pub faults: u64,
    pub aged: u64,
    pub dropped: u64,
    pub restores: u64,
}

#[derive(Clone, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ProofEvidence {
    pub truth: Vec<TrueBytes>,
    pub stated: Vec<Stated>,
    pub appends: Vec<AppendSeen>,
    pub anchors: Vec<AnchorSeen>,
    pub listings: Vec<ListingSeen>,
    pub conditional_reads: Vec<(usize, usize)>,
    pub images: Vec<(usize, usize)>,
    pub held: Vec<(usize, &'static str)>,
    pub held_excused: Vec<(usize, &'static str)>,
    pub served_swapped: BTreeSet<(usize, u64, String)>,
    pub echoed: BTreeSet<(usize, String)>,
    pub misversioned: BTreeSet<(usize, String)>,
    pub blob_requests: Vec<BlobRequest>,
    pub counts: ProofCounts,
}

pub(super) struct HistoryProof {
    sessions: [u64; DEVICE_COUNT],
    wanted: [bool; DEVICE_COUNT],
    gap: [bool; DEVICE_COUNT],
    cuts: [BTreeMap<String, BTreeMap<String, Vec<u8>>>; DEVICE_COUNT],
    active_staged: [Option<StagedOrigin>; DEVICE_COUNT],
    saved_staged: [Option<StagedOrigin>; DEVICE_COUNT],
    sent_staged: Option<StagedOrigin>,
    sent_seq: u64,
    pending_delayed: BTreeMap<u64, PendingDelayedAppend>,
    seq: u64,
    long: u8,
    before: Option<(Key, TrueObject)>,
    reply: InFlight,
    skew: [i64; DEVICE_COUNT],
    min_wall_skew: [i64; DEVICE_COUNT],
    max_skew: [i64; DEVICE_COUNT],
    delay: u64,
    sent_at: u64,
    sent_wall: u64,
    device_epoch: [Option<String>; DEVICE_COUNT],
    sent_epoch: Option<String>,
    drop_next: bool,
    snapshot: Option<crate::remote::mem::RemoteSnapshot>,
    lost_seals: BTreeSet<(usize, u64, [u8; 32])>,
    listing: [Option<(u64, BTreeSet<String>)>; DEVICE_COUNT],
    chains: BTreeMap<(String, u64), history::Checkpoint>,
    ranges: BTreeMap<(usize, Key), RangeParts>,
    mismatches: [ReadMismatchTracker; DEVICE_COUNT],
    evidence: ProofEvidence,
}

fn door_chars() -> Vec<char> {
    (0x21u8..=0x7e)
        .filter(|byte| *byte != b'"')
        .map(char::from)
        .collect()
}

impl World {
    pub fn enable_history_proof(&mut self) {
        assert!(self.hosted, "HistoryProof is hosted-only");
        self.history_proof = Some(HistoryProof {
            sessions: [0; DEVICE_COUNT],
            wanted: [false; DEVICE_COUNT],
            gap: [false; DEVICE_COUNT],
            cuts: std::array::from_fn(|_| BTreeMap::new()),
            active_staged: std::array::from_fn(|_| None),
            saved_staged: std::array::from_fn(|_| None),
            sent_staged: None,
            sent_seq: 0,
            pending_delayed: BTreeMap::new(),
            seq: 0,
            long: 0,
            before: None,
            reply: InFlight::default(),
            skew: [0; DEVICE_COUNT],
            min_wall_skew: [0; DEVICE_COUNT],
            max_skew: [0; DEVICE_COUNT],
            delay: 0,
            sent_at: 0,
            sent_wall: 0,
            device_epoch: std::array::from_fn(|_| None),
            sent_epoch: None,
            drop_next: false,
            snapshot: None,
            lost_seals: BTreeSet::new(),
            listing: std::array::from_fn(|_| None),
            chains: BTreeMap::new(),
            ranges: BTreeMap::new(),
            mismatches: std::array::from_fn(|_| ReadMismatchTracker::default()),
            evidence: ProofEvidence::default(),
        });
    }

    pub(super) fn disarm_drop_with_receipt(&mut self) {
        if let Some(state) = self.history_proof.as_mut() {
            state.drop_next = false;
            state.pending_delayed.clear();
        }
    }

    pub(super) fn history_proof_crash(&mut self, dev: usize) {
        if let Some(state) = self.history_proof.as_mut() {
            state.active_staged[dev] = state.saved_staged[dev].clone();
        }
    }

    pub(super) fn history_proof_lose_state(&mut self, dev: usize) {
        if let Some(state) = self.history_proof.as_mut() {
            state.active_staged[dev] = None;
            state.saved_staged[dev] = None;
        }
    }

    #[must_use]
    pub fn history_proof_evidence(&self) -> Option<&ProofEvidence> {
        self.history_proof.as_ref().map(|state| &state.evidence)
    }

    pub(super) fn apply_history_proof_op(&mut self, op: Op) {
        if let Op::TickDays { n } = op {
            for _ in 0..n {
                self.advance(DAY);
                self.settle();
            }
            return;
        }
        if self.history_proof.is_none() {
            return;
        }
        let blob = |remote: &MemRemote, file: u8| {
            let keys = remote.blob_keys();
            (!keys.is_empty()).then(|| keys[usize::from(file) % keys.len()].clone())
        };
        let applied = match op {
            Op::Checkpoint { dev, gap } => {
                let dev = usize::from(dev) % DEVICE_COUNT;
                if let Some(state) = self.history_proof.as_mut()
                    && self.devices[dev].joined
                {
                    state.wanted[dev] = true;
                    state.gap[dev] |= gap;
                    state.evidence.counts.checkpoints += 1;
                }
                return;
            }
            Op::MisstateHash { file } => {
                blob(&self.remote, file).is_some_and(|key| self.remote.misstate_hash(&key))
            }
            Op::FeedReplay { file } => {
                blob(&self.remote, file).is_some_and(|key| self.remote.relist_in_place(&key))
            }
            Op::OmitDelete { file, replay } => blob(&self.remote, file)
                .is_some_and(|key| self.remote.delete_silently(&key, replay)),
            Op::SwapBytes { file } => blob(&self.remote, file).is_some_and(|key| {
                let mut bytes = self.remote.true_bytes(&key).unwrap_or_default();
                if let Some(last) = bytes.last_mut() {
                    *last ^= 1;
                }
                self.remote.swap_bytes_silently(&key, bytes)
            }),
            Op::FeedTwice { file, wrong_first } => blob(&self.remote, file)
                .is_some_and(|key| self.remote.feed_twice(&key, wrong_first)),
            Op::RevertTuple { file, reject } => blob(&self.remote, file)
                .is_some_and(|key| self.remote.revert_tuple_once(&key, reject)),
            Op::WrongVersionGet { file } => {
                blob(&self.remote, file).is_some_and(|key| self.remote.wrong_version_get_once(&key))
            }
            Op::LyingReceipt { kind } => {
                let lies = ReceiptLie::ALL;
                self.remote
                    .lie_in_next_receipt(lies[usize::from(kind) % lies.len()]);
                true
            }
            Op::Contradict412 { kind } => {
                let kinds = Contradict::ALL;
                self.remote
                    .contradict_next_412(kinds[usize::from(kind) % kinds.len()]);
                true
            }
            Op::DropWithReceipt => self.history_proof.as_mut().is_some_and(|state| {
                state.drop_next = true;
                true
            }),
            Op::SnapshotRemote => {
                let snapshot = self.remote.snapshot_objects();
                self.history_proof.as_mut().is_some_and(|state| {
                    state.snapshot = Some(snapshot);
                    true
                })
            }
            Op::RestoreRemote => {
                self.drain_delayed_history_commits();
                let Some(state) = self.history_proof.as_mut() else {
                    return;
                };
                let Some(snapshot) = state.snapshot.take() else {
                    return;
                };
                let prefix = format!("restore{}", state.evidence.counts.restores + 1);
                let before = self.remote.proof_epoch().cloned();
                self.remote.restore_to(&snapshot, &prefix);
                let restored = self.remote.proof_epoch() != before.as_ref();
                if let Some(state) = self.history_proof.as_mut() {
                    state.pending_delayed.clear();
                    state.evidence.counts.restores += u64::from(restored);
                }
                restored
            }
            Op::LongVersions => {
                let Some(state) = self.history_proof.as_mut() else {
                    return;
                };
                let chars = door_chars();
                let start = usize::from(state.long) * 60 % chars.len();
                let prefix: String = chars.iter().cycle().skip(start).take(60).collect();
                state.long = state.long.wrapping_add(1);
                self.remote.mint_long_versions(prefix);
                true
            }
            Op::ClockSkew { dev, ms } => {
                let Some(state) = self.history_proof.as_mut() else {
                    return;
                };
                let dev = usize::from(dev) % DEVICE_COUNT;
                let ms = ms.clamp(-HALF_DAY, HALF_DAY);
                state.skew[dev] = ms;
                true
            }
            Op::DelayReply { ms } => {
                let Some(state) = self.history_proof.as_mut() else {
                    return;
                };
                state.delay = ms.min(60_000);
                true
            }
            Op::DelayHistoryAppend { lag } => {
                self.remote.delay_history_append(u64::from(lag));
                true
            }
            Op::AgeTo { dev, offset } => {
                self.age_to(usize::from(dev) % DEVICE_COUNT, offset);
                return;
            }
            _ => unreachable!("only HistoryProof ops reach this dispatcher"),
        };
        if applied && let Some(state) = self.history_proof.as_mut() {
            state.evidence.counts.faults += 1;
        }
        if applied
            && matches!(
                op,
                Op::MisstateHash { .. }
                    | Op::FeedReplay { .. }
                    | Op::FeedTwice { .. }
                    | Op::RevertTuple { .. }
            )
        {
            for dev in 0..self.devices.len() {
                if self.devices[dev].joined {
                    let at = self.dev_at(dev);
                    self.devices[dev].engine.event(at, Event::RemoteMoved);
                }
            }
        }
    }

    fn age_to(&mut self, dev: usize, offset: i8) {
        if self.history_proof.is_none() || !self.devices[dev].joined {
            return;
        }
        let now = self.dev_at(dev);
        let mut files = self.live_files(dev);
        files.retain(|path, _| crate::paths::path_ok(path));
        let engine = &self.devices[dev].engine;
        let oldest = files
            .iter()
            .filter_map(|(path, bytes)| {
                let (row, _) = engine
                    .history_archive_row(path, &IdentOf::Out, bytes)
                    .ok()?;
                engine.blob_proof_at(row.blob.id())
            })
            .min();
        let Some(oldest) = oldest else {
            return;
        };
        let target = oldest
            .as_u64()
            .saturating_add(DAY * 30)
            .saturating_add_signed(i64::from(offset));
        if target > now.as_u64() {
            self.advance(target - now.as_u64());
            if let Some(state) = self.history_proof.as_mut() {
                state.evidence.counts.aged += 1;
            }
        }
    }

    pub(super) fn history_proof_skew(&self, dev: usize) -> i64 {
        self.history_proof
            .as_ref()
            .map_or(0, |state| state.skew[dev])
    }

    pub(super) fn dev_wall_skew(&self, dev: usize) -> i64 {
        if self.clock.is_some() {
            self.clock_wall_skew(dev)
        } else {
            self.hosted_gov_skew(dev) + self.history_proof_skew(dev)
        }
    }

    pub(super) fn record_skew_bounds(&mut self, dev: usize) {
        let wall_skew = self.dev_wall_skew(dev);
        let Some(state) = self.history_proof.as_mut() else {
            return;
        };
        state.min_wall_skew[dev] = state.min_wall_skew[dev].min(wall_skew);
        state.max_skew[dev] = state.max_skew[dev].max(state.skew[dev]);
    }

    pub(super) fn history_proof_delay(&mut self, dev: usize) -> Option<Millis> {
        let state = self.history_proof.as_mut()?;
        let ms = std::mem::take(&mut state.delay);
        (ms > 0).then(|| {
            self.now += ms;
            self.dev_at(dev)
        })
    }

    fn checkpoint(&mut self, dev: usize) {
        let now = self.dev_at(dev);
        let time = self.dev_wall(dev).unix_ms();
        let wanted = self
            .history_proof
            .as_ref()
            .is_some_and(|state| state.wanted[dev]);
        if !wanted || !self.devices[dev].engine.can_stage_history(now) {
            return;
        }
        let mut files = self.live_files(dev);
        files.retain(|path, _| crate::paths::path_ok(path));
        let Some(state) = self.history_proof.as_mut() else {
            return;
        };
        state.wanted[dev] = false;
        let after_gap = std::mem::take(&mut state.gap[dev]);
        let engine = &mut self.devices[dev].engine;
        if files.is_empty() {
            return;
        }
        let mut archive = BTreeMap::new();
        let mut sizes = Vec::new();
        for (path, bytes) in &files {
            let Ok((row, size)) = engine.history_archive_row(path, &IdentOf::Out, bytes) else {
                return;
            };
            sizes.push((row.blob.clone(), size));
            archive.insert(path.clone(), row);
        }
        state.seq += 1;
        let staging_seq = state.seq;
        let oid = format!("{staging_seq:040x}");
        let staged = engine.stage_history(
            now,
            HistoryCheckpoint {
                oid: &oid,
                time,
                reason: "manual",
                title: None,
                after_gap,
                restart: false,
                cut: HistoryCut {
                    archive,
                    witnesses: BTreeMap::new(),
                    coverage: Coverage {
                        file_max: 5_000_000,
                        omitted: Default::default(),
                        unknown: Default::default(),
                    },
                },
                blob_sizes: &sizes,
                trial: false,
            },
        ) == Ok(true);
        if staged {
            state.evidence.counts.staged += 1;
            state.active_staged[dev] = Some(StagedOrigin {
                oid: oid.clone(),
                staging_seq,
                repair: false,
            });
            state.cuts[dev] = BTreeMap::from([(oid, files)]);
        }
    }

    pub(super) fn history_proof_grant(&mut self, dev: usize) {
        let at = self.dev_at(dev);
        let wall_skew = self.dev_wall_skew(dev);
        let Some(state) = self.history_proof.as_mut() else {
            return;
        };
        let engine = &mut self.devices[dev].engine;
        if engine.history_interval() != Some(INTERVAL) {
            state.sessions[dev] += 1;
            state.min_wall_skew[dev] = wall_skew;
            state.max_skew[dev] = state.skew[dev];
            engine.set_history_interval(Some(INTERVAL));
        } else {
            state.min_wall_skew[dev] = state.min_wall_skew[dev].min(wall_skew);
            state.max_skew[dev] = state.max_skew[dev].max(state.skew[dev]);
        }
        if state.wanted[dev] {
            self.checkpoint(dev);
        }
        let Some(state) = self.history_proof.as_mut() else {
            return;
        };
        let engine = &mut self.devices[dev].engine;
        let Some(need) = engine.history_blob_needed(at) else {
            return;
        };
        let (oid, path, key) = (need.oid.to_owned(), need.path.to_owned(), need.key.clone());
        let Some(bytes) = state.cuts[dev].get(&oid).and_then(|files| files.get(&path)) else {
            return;
        };
        let bytes = bytes.clone();
        engine.supply_history_blob(at, &oid, &key, &bytes);
    }

    pub(super) fn history_proof_persist(&mut self, dev: usize, image: &[u8]) {
        let op = self.op;
        if let Some(state) = self.history_proof.as_mut() {
            state.saved_staged[dev] = state.active_staged[dev].clone();
            if !image_round_trips(image) {
                state.evidence.images.push((dev, op));
            }
        }
    }

    pub(in crate::sim) fn history_proof_holds(&mut self) {
        let Some(state) = self.history_proof.as_mut() else {
            return;
        };
        state.evidence.held.clear();
        state.evidence.held_excused.clear();
        let ats: Vec<Millis> = (0..self.devices.len())
            .map(|dev| self.dev_at(dev))
            .collect();
        let Some(state) = self.history_proof.as_mut() else {
            return;
        };
        for (dev, device) in self.devices.iter().enumerate() {
            if !device.joined {
                continue;
            }
            let at = ats[dev];
            let waiting = device.engine.history_waits_on_unproven_read();
            let hold = device.engine.history_publish_hold(at);
            let uncovered = device.engine.history_cut_uncovered();
            let reason = hold_reason(hold, uncovered);
            if !waiting && reason.is_none() {
                continue;
            }
            let session = state.sessions[dev];
            let swapped = swap_excused(
                &state.evidence,
                (dev, session),
                device.engine.history_read_key(),
            );
            if waiting {
                state
                    .evidence
                    .held
                    .push((dev, "waiting on a read that did not prove"));
            } else if hold == Some(HistoryPublishHold::Conflict) && !uncovered && swapped {
                state.evidence.held_excused.push((dev, "swapped bytes"));
            } else if let Some(why) = reason {
                state.evidence.held.push((dev, why));
            }
        }
    }
}

fn hold_reason(hold: Option<HistoryPublishHold>, uncovered: bool) -> Option<&'static str> {
    use HistoryPublishHold as H;
    Some(match (hold, uncovered) {
        (None | Some(H::Capacity | H::Reserve | H::ClosedInterval), false) => return None,
        (None | Some(H::Capacity | H::Reserve | H::ClosedInterval), true) => "cut uncovered",
        (Some(H::Conflict), true) => "Conflict, cut also uncovered",
        (Some(H::Conflict), false) => "Conflict",
        (Some(H::CounterExhausted), true) => "CounterExhausted, cut also uncovered",
        (Some(H::CounterExhausted), false) => "CounterExhausted",
        (Some(H::InvalidIntent), true) => "InvalidIntent, cut also uncovered",
        (Some(H::InvalidIntent), false) => "InvalidIntent",
        (Some(H::Preflight), true) => "Preflight, cut also uncovered",
        (Some(H::Preflight), false) => "Preflight",
    })
}

fn swap_excused(
    evidence: &ProofEvidence,
    (dev, session): (usize, u64),
    read: Option<&Key>,
) -> bool {
    read.is_some_and(|key| {
        let swapped = (dev, session, key.id().to_owned());
        evidence.served_swapped.contains(&swapped)
    })
}

#[cfg(test)]
impl World {
    pub(in crate::sim) fn plant_proof_records(&mut self) {
        self.history_proof_persist(1, b"{\"not\": \"an image\"}");
        let list = RemoteOp::List {
            prefix: crate::remote::Prefix::All,
            after: None,
        };
        let reply = Ok(Reply::Listed {
            items: Vec::new(),
            next: None,
            cursor: Some(crate::model::Cursor::new("v1.0.0.0".to_owned())),
        });
        for _ in 0..2 {
            self.history_proof_before(0, &list);
            self.history_proof_after(0, &list, &reply);
            self.history_proof_landed(true);
        }
    }
}

#[must_use]
pub fn image_round_trips(image: &[u8]) -> bool {
    SyncState::parse(image).is_ok_and(|state| state.to_json().as_bytes() == image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m5_a_swap_excuses_a_hold_only_on_the_swapped_blob() {
        let swapped = Key::parse_remote(&format!("b/{}", "a".repeat(26))).unwrap();
        let other = Key::parse_remote(&format!("b/{}a", "b".repeat(25))).unwrap();
        let mut evidence = ProofEvidence::default();
        evidence
            .served_swapped
            .insert((0, 2, swapped.id().to_owned()));
        assert!(swap_excused(&evidence, (0, 2), Some(&swapped)));
        assert!(
            !swap_excused(&evidence, (0, 2), Some(&other)),
            "another blob"
        );
        assert!(
            !swap_excused(&evidence, (0, 3), Some(&swapped)),
            "another session"
        );
        assert!(
            !swap_excused(&evidence, (1, 2), Some(&swapped)),
            "another device"
        );
        assert!(!swap_excused(&evidence, (0, 2), None), "no read held");
    }

    #[test]
    fn m2_hp_live_names_an_uncovered_cut_and_every_proof_hold() {
        use HistoryPublishHold as H;
        let benign = [
            None,
            Some(H::Capacity),
            Some(H::Reserve),
            Some(H::ClosedInterval),
        ];
        for hold in benign {
            assert_eq!(hold_reason(hold, false), None, "{hold:?}");
            assert_eq!(hold_reason(hold, true), Some("cut uncovered"), "{hold:?}");
        }
        for hold in [
            H::Conflict,
            H::CounterExhausted,
            H::InvalidIntent,
            H::Preflight,
        ] {
            let why = hold_reason(Some(hold), false).expect("a proof hold");
            let also = hold_reason(Some(hold), true).expect("a proof hold");
            assert!(
                !why.contains("uncovered") && also.starts_with(why),
                "{hold:?}"
            );
            assert!(also.ends_with(", cut also uncovered"), "{hold:?}");
        }
    }
}
