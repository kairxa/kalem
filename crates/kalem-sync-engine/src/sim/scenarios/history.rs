use super::*;

pub(super) fn floor_grid_ops(seed: u64, n: usize) -> Vec<Op> {
    let mut rng = SplitMix64::new(seed ^ Mix::FloorGrid.salt());
    let start = rng.below(8) as u8;
    let files = [start, (start + 1) % 8, (start + 2) % 8, (start + 3) % 8];
    let gate = match seed % 3 {
        0 => FloorGate::Apply,
        1 => FloorGate::Write,
        _ => FloorGate::Adopt,
    };
    let mut ops = Vec::new();
    for file in files {
        ops.push(Op::Create { dev: 0, file });
    }
    ops.extend([
        Op::Tick { ms: 7 },
        Op::FloorMidRound {
            file: files[0],
            gate,
        },
        Op::Tick { ms: 7 },
        Op::FloorRestore(files[1]),
        Op::Tick { ms: 7 },
        Op::FloorHide(files[2]),
        Op::JoinGuarded,
        Op::Tick { ms: 7 },
        Op::FloorJump(files[3]),
    ]);
    while ops.len() < n {
        let dev = rng.below(3) as u8;
        ops.push(match rng.below(8) {
            0 => Op::Crash { dev },
            1 => Op::Retry { dev },
            2..=4 => Op::Tick {
                ms: 5 + rng.below(3) as u8,
            },
            _ => Op::Edit {
                dev,
                file: files[3],
            },
        });
    }
    ops.truncate(n);
    ops
}

pub(super) fn damaged_head_ops(seed: u64, n: usize) -> Vec<Op> {
    let mut rng = SplitMix64::new(seed ^ Mix::DamagedHead.salt());
    let f0 = rng.below(8) as u8;
    let f1 = (f0 + 1 + rng.below(7) as u8) % 8;
    let f2 = (f1 + 1 + rng.below(6) as u8) % 8;
    let head_fault = |which: u64, dev: u8| match which % 3 {
        0 => Op::DamageHead { dev },
        1 => Op::NewerHead { dev },
        _ => Op::DeleteHead { dev },
    };
    let stay_damaged = !seed.is_multiple_of(2);
    let join_under_fault = rng.below(2) == 0;
    let mut ops = vec![
        Op::Create { dev: 0, file: f0 },
        Op::Create { dev: 1, file: f1 },
        Op::Tick { ms: 7 },
        Op::PlantWitnessedHistory {
            dev: 0,
            size_class: rng.below(3) as u8,
        },
        Op::Tick { ms: 7 },
    ];
    if !join_under_fault {
        ops.extend([Op::JoinGuarded, Op::Tick { ms: 7 }]);
    }
    let first_dev = rng.below(2) as u8;
    ops.extend([head_fault(rng.below(3), first_dev), Op::Tick { ms: 7 }]);
    if join_under_fault {
        ops.extend([Op::JoinGuarded, Op::Tick { ms: 7 }]);
    }
    ops.extend([
        Op::Edit { dev: 0, file: f0 },
        Op::Edit { dev: 1, file: f1 },
        Op::Tick { ms: 5 },
        Op::Retry { dev: 0 },
        Op::Retry { dev: 1 },
        Op::Retry { dev: 2 },
        Op::Crash {
            dev: rng.below(3) as u8,
        },
        Op::Tick { ms: 6 },
        Op::RepairHead { dev: first_dev },
        Op::Tick { ms: 7 },
        Op::Create {
            dev: rng.below(3) as u8,
            file: f2,
        },
        Op::Tick { ms: 7 },
        Op::PlantWitnessedHistory {
            dev: 1,
            size_class: rng.below(3) as u8,
        },
        Op::Tick { ms: 7 },
    ]);
    let second_dev = rng.below(2) as u8;
    let closing_fault = head_fault(seed / 2 + rng.below(3), second_dev);
    let closing_len = if stay_damaged { 14 } else { 12 };
    while ops.len() + closing_len < n {
        let pick = rng.below(100);
        let op = match pick {
            0..=24 => Op::Edit {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            25..=34 => Op::Create {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            35..=44 => Op::Rename {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
                to: rng.below(6) as u8,
            },
            45..=52 => Op::PlantWitnessedHistory {
                dev: rng.below(2) as u8,
                size_class: rng.below(3) as u8,
            },
            53..=62 => head_fault(rng.below(3), rng.below(2) as u8),
            63..=72 => Op::RepairHead {
                dev: rng.below(2) as u8,
            },
            73..=78 => Op::BigFile {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            79..=84 => Op::Crash {
                dev: rng.below(3) as u8,
            },
            85..=88 => Op::ExpireCursors,
            89..=92 => Op::EpochBump,
            93..=96 => Op::Retry {
                dev: rng.below(3) as u8,
            },
            _ => Op::Tick {
                ms: 4 + rng.below(4) as u8,
            },
        };
        ops.push(op);
    }
    if stay_damaged {
        ops.extend([
            Op::RepairHead { dev: 0 },
            Op::RepairHead { dev: 1 },
            Op::Tick { ms: 7 },
            Op::PlantWitnessedHistory {
                dev: 0,
                size_class: rng.below(3) as u8,
            },
            Op::Tick { ms: 7 },
            closing_fault,
            Op::Tick { ms: 7 },
            Op::Edit { dev: 0, file: f0 },
            Op::Edit { dev: 1, file: f1 },
            Op::Crash {
                dev: rng.below(3) as u8,
            },
            Op::Retry { dev: 0 },
            Op::Retry { dev: 1 },
            Op::Update { dev: 2 },
            Op::Tick { ms: 7 },
        ]);
    } else {
        ops.extend([
            Op::PlantWitnessedHistory {
                dev: 0,
                size_class: rng.below(3) as u8,
            },
            Op::Tick { ms: 7 },
            closing_fault,
            Op::Tick { ms: 7 },
            Op::Edit { dev: 0, file: f0 },
            Op::Edit { dev: 1, file: f1 },
            Op::Crash {
                dev: rng.below(3) as u8,
            },
            Op::Retry { dev: 0 },
            Op::Retry { dev: 1 },
            Op::Update { dev: 2 },
            Op::Tick { ms: 7 },
            Op::Tick { ms: 6 },
        ]);
    }
    ops.truncate(n);
    ops
}

pub(super) fn history_proof_ops(seed: u64, n: usize) -> Vec<Op> {
    const LAGS: [u8; 6] = [1, 2, 4, 6, 9, 14];
    proof_ops(seed, n, Mix::HistoryProof, &|roll, _, rng| match roll {
        97..=99 => Some(Op::DelayHistoryAppend {
            lag: LAGS[rng.below(LAGS.len() as u64) as usize],
        }),
        _ => None,
    })
}

const WALL_STEPS: [i64; 10] = [
    -3 * 86_400_000,
    -32_400_000,
    -3_600_000,
    -600_000,
    -120_000,
    120_000,
    600_000,
    3_600_000,
    32_400_000,
    3 * 86_400_000,
];

const SLEEPS: [u64; 5] = [40_000, 300_000, 3_600_000, 32_400_000, 2 * 86_400_000];

const PAUSES: [u32; 5] = [1, 5, 30, 300, 3_600];

pub(super) fn history_clock_ops(seed: u64, n: usize) -> Vec<Op> {
    proof_ops(seed, n, Mix::HistoryClock, &|roll, dev, rng| {
        Some(match roll {
            90..=91 | 97 => Op::WallStep {
                dev,
                ms: WALL_STEPS[rng.below(WALL_STEPS.len() as u64) as usize],
            },
            44..=45 | 98 => Op::Sleep {
                dev,
                ms: SLEEPS[rng.below(SLEEPS.len() as u64) as usize],
            },
            46..=47 | 99 => Op::ServerPause {
                scope: rng.below(4) as u8,
                secs: PAUSES[rng.below(PAUSES.len() as u64) as usize],
            },
            _ => return None,
        })
    })
}

pub(super) fn history_lies_ops(seed: u64, n: usize) -> Vec<Op> {
    proof_ops(seed, n, Mix::HistoryLies, &|roll, _, rng| {
        let file = rng.below(8) as u8;
        Some(match roll {
            90..=91 | 97 => Op::RevertTuple {
                file,
                reject: rng.below(2) == 1,
            },
            44..=45 | 98 => Op::WrongVersionGet { file },
            _ => return None,
        })
    })
}

fn proof_ops(
    seed: u64,
    n: usize,
    mix: Mix,
    alt: &dyn Fn(u64, u8, &mut SplitMix64) -> Option<Op>,
) -> Vec<Op> {
    let mut rng = SplitMix64::new(seed ^ mix.salt());
    let mut ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Create { dev: 1, file: 1 },
        Op::BigFile { dev: 0, file: 2 },
        Op::Tick { ms: 7 },
        Op::Checkpoint { dev: 0, gap: false },
        Op::Tick { ms: 7 },
        Op::Checkpoint { dev: 1, gap: false },
        Op::Tick { ms: 7 },
    ];
    let closing = [
        Op::Tick { ms: 7 },
        Op::Checkpoint { dev: 0, gap: true },
        Op::Checkpoint { dev: 1, gap: true },
        Op::Checkpoint { dev: 2, gap: true },
        Op::Tick { ms: 7 },
    ];
    while ops.len() + closing.len() < n {
        let dev = rng.below(3) as u8;
        let file = rng.below(8) as u8;
        let roll = rng.below(100);
        if (94..=96).contains(&roll) && ops.len() + closing.len() + 2 <= n {
            ops.push(Op::AgeTo {
                dev,
                offset: rng.below(7) as i8 - 3,
            });
            ops.push(Op::Checkpoint { dev, gap: true });
            continue;
        }
        if let Some(op) = alt(roll, dev, &mut rng) {
            ops.push(op);
            continue;
        }
        ops.push(match roll {
            0..=17 => Op::Edit { dev, file },
            18..=21 => Op::Create { dev, file },
            22..=24 => Op::BigFile { dev, file },
            25..=37 => Op::Checkpoint {
                dev,
                gap: rng.below(4) == 0,
            },
            38..=47 => Op::Tick {
                ms: 4 + rng.below(4) as u8,
            },
            48..=51 => Op::Crash { dev },
            52..=53 => Op::EpochBump,
            54..=56 => Op::Retry { dev },
            57..=60 => Op::MisstateHash { file },
            61..=63 => Op::FeedReplay { file },
            64..=66 => Op::OmitDelete {
                file,
                replay: rng.below(2) == 0,
            },
            67..=68 => Op::SwapBytes { file },
            69..=72 => Op::FeedTwice {
                file,
                wrong_first: rng.below(2) == 0,
            },
            73..=76 => Op::LyingReceipt {
                kind: rng.below(5) as u8,
            },
            77..=80 => Op::Contradict412 {
                kind: rng.below(3) as u8,
            },
            81 => Op::LongVersions,
            82..=84 => Op::TickDays {
                n: 1 + rng.below(3) as u8,
            },
            85..=87 => Op::LoseReply { n: 1 },
            88..=89 => Op::LoseState { dev },
            90..=91 => Op::ClockSkew {
                dev,
                ms: [-90_000, -2_000, 0, 1_500, 120_000][rng.below(5) as usize],
            },
            92..=93 => Op::DelayReply {
                ms: 1 + rng.below(4),
            },
            _ => Op::Tick { ms: 7 },
        });
    }
    ops.extend(closing);
    ops.truncate(n);
    ops
}

#[must_use]
pub fn strip_proof_faults(ops: &[Op]) -> Vec<Op> {
    ops.iter()
        .map(|op| match op {
            Op::MisstateHash { .. }
            | Op::FeedReplay { .. }
            | Op::OmitDelete { .. }
            | Op::SwapBytes { .. }
            | Op::FeedTwice { .. }
            | Op::LyingReceipt { .. }
            | Op::Contradict412 { .. }
            | Op::LongVersions
            | Op::DropWithReceipt
            | Op::SnapshotRemote
            | Op::RestoreRemote
            | Op::ClockSkew { .. }
            | Op::DelayReply { .. }
            | Op::DelayHistoryAppend { .. }
            | Op::AgeTo { .. } => Op::Tick { ms: 0 },
            other => *other,
        })
        .collect()
}

#[must_use]
pub fn strip_clock_faults(ops: &[Op]) -> Vec<Op> {
    ops.iter()
        .map(|op| match op {
            Op::WallStep { .. } | Op::Sleep { .. } | Op::ServerPause { .. } => Op::Tick { ms: 0 },
            other => *other,
        })
        .collect()
}

#[must_use]
pub fn strip_lies(ops: &[Op]) -> Vec<Op> {
    ops.iter()
        .map(|op| match op {
            Op::RevertTuple { .. } | Op::WrongVersionGet { .. } => Op::Tick { ms: 0 },
            other => *other,
        })
        .collect()
}

#[must_use]
pub fn strip_checkpoints(ops: &[Op]) -> Vec<Op> {
    ops.iter()
        .map(|op| match op {
            Op::Checkpoint { .. } => Op::Tick { ms: 0 },
            other => *other,
        })
        .collect()
}
