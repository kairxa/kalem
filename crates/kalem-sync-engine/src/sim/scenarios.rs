mod history;
use history::{
    damaged_head_ops, floor_grid_ops, history_clock_ops, history_lies_ops, history_proof_ops,
};
pub use history::{strip_checkpoints, strip_clock_faults, strip_lies, strip_proof_faults};

mod fixtures;
pub use fixtures::{
    churn_minutes, hostile_round, hostile_setup, idle_deferred_setup, idle_hour, idle_setup,
    loop_hours, loop_setup, puts_touching,
};

use crate::sim::SplitMix64;
use crate::sim::oracle::{Finding, Summary, check};
use crate::sim::world::{FloorGate, GetFaultKind, Op, PageFaultKind, World};

pub const OPS_PER_SEED: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mix {
    Standard,
    Shifted,
    Split,
    Faults,
    HostedGov,
    DamagedHead,
    FloorGrid,
    HistoryProof,
    HistoryClock,
    HistoryLies,
}

#[rustfmt::skip]
const SHIFTED_PICKS: [u8; 100] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    2, 2, 2, 2,
    4, 4, 4, 4, 4,
    6, 6, 6, 4,
    2, 2, 2, 2, 2,
    3, 3, 3, 3, 3, 3,
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    3, 3, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 2, 2,
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    4, 4, 4, 5, 5,
    2, 2, 2, 2, 2, 2,
    4, 4, 4, 4, 4,
];

const SHIFTED_SEQUENCES: [u8; 20] = [1, 2, 1, 1, 2, 3, 2, 1, 1, 3, 3, 2, 3, 2, 1, 3, 1, 2, 3, 1];

impl Mix {
    fn salt(self) -> u64 {
        match self {
            Self::Standard | Self::Split => 0x71c9_4a2b_8d3e_f501,
            Self::HostedGov => 0x781b_e536_a4cd_091f,
            Self::FloorGrid => 0x59c6_f9a7_0439_8b15,
            Self::DamagedHead => 0x4c9e_21a7_b305_d8f3,
            Self::HistoryProof => 0x2b7d_93e1_6a4f_c085,
            Self::HistoryClock => 0x63c1_0f5e_b28a_4d97,
            Self::HistoryLies => 0x1f6e_a3c9_57d0_b428,
            Self::Shifted | Self::Faults => 0x5e1f_7a0d_c3b2_9467,
        }
    }

    fn sequence_odds(self) -> u64 {
        match self {
            Self::Standard => 22,
            Self::Shifted
            | Self::Faults
            | Self::HostedGov
            | Self::DamagedHead
            | Self::HistoryProof
            | Self::HistoryClock
            | Self::HistoryLies
            | Self::FloorGrid => 26,
            Self::Split => 22,
        }
    }

    fn pick(self, rng: &mut SplitMix64) -> u64 {
        match self {
            Self::Standard | Self::Split => rng.below(100),
            Self::Shifted
            | Self::Faults
            | Self::HostedGov
            | Self::DamagedHead
            | Self::HistoryProof
            | Self::HistoryClock
            | Self::HistoryLies
            | Self::FloorGrid => weighted(rng, &SHIFTED_PICKS),
        }
    }

    fn sequence(self, rng: &mut SplitMix64) -> u64 {
        match self {
            Self::Standard | Self::Split => rng.below(20),
            Self::Shifted
            | Self::Faults
            | Self::HostedGov
            | Self::DamagedHead
            | Self::HistoryProof
            | Self::HistoryClock
            | Self::HistoryLies
            | Self::FloorGrid => weighted(rng, &SHIFTED_SEQUENCES),
        }
    }
}

fn weighted(rng: &mut SplitMix64, weights: &[u8]) -> u64 {
    let total: u64 = weights.iter().map(|&w| u64::from(w)).sum();
    let mut left = rng.below(total);
    for (index, &weight) in weights.iter().enumerate() {
        if left < u64::from(weight) {
            return index as u64;
        }
        left -= u64::from(weight);
    }
    weights.len() as u64 - 1
}

#[must_use]
pub fn gen_ops(seed: u64, n: usize) -> Vec<Op> {
    gen_ops_mix(seed, n, Mix::Standard)
}

#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 246 lines"
)]
pub fn gen_ops_mix(seed: u64, n: usize, mix: Mix) -> Vec<Op> {
    if mix == Mix::HostedGov {
        return hosted_governor_ops(seed, n);
    }
    if mix == Mix::FloorGrid {
        return floor_grid_ops(seed, n);
    }
    if mix == Mix::DamagedHead {
        return damaged_head_ops(seed, n);
    }
    if mix == Mix::HistoryProof {
        return history_proof_ops(seed, n);
    }
    if mix == Mix::HistoryClock {
        return history_clock_ops(seed, n);
    }
    if mix == Mix::HistoryLies {
        return history_lies_ops(seed, n);
    }
    if mix == Mix::Faults {
        return fault_ops(seed, n);
    }
    let mut rng = SplitMix64::new(seed ^ mix.salt());
    let mut ops = vec![Op::Create { dev: 0, file: 0 }];
    ops.push(Op::Create { dev: 1, file: 1 });
    ops.push(Op::Create {
        dev: rng.below(2) as u8,
        file: 2 + rng.below(3) as u8,
    });
    ops.push(Op::Tick { ms: 7 });
    let mut joined = false;
    while ops.len() < n {
        if !joined && ops.len() > n / 3 {
            ops.push(Op::Join);
            joined = true;
            continue;
        }
        if rng.below(100) < mix.sequence_odds() {
            push_sequence(&mut rng, &mut ops, mix);
            continue;
        }
        let pick = mix.pick(&mut rng);
        let op = match pick {
            0..=16 => Op::Edit {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            17..=20 => Op::Create {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            21..=25 => Op::Rename {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
                to: rng.below(6) as u8,
            },
            26 => Op::CaseRename {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            27 => Op::FolderRename {
                dev: rng.below(3) as u8,
                folder: rng.below(2) as u8,
            },
            28 => Op::FolderMove {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
                folder: rng.below(2) as u8,
            },
            29 => Op::Swap {
                dev: rng.below(3) as u8,
                a: rng.below(8) as u8,
                b: rng.below(8) as u8,
            },
            30..=31 => Op::Trash {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            32 => Op::Restore {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            33 => Op::DeleteForGood {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            34 => Op::EditId {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            35..=40 => Op::ExtEdit {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            41 => Op::ExtStripId {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            42..=44 => Op::ExtBreak {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
                variant: rng.below(5) as u8,
            },
            45..=47 => Op::ExtNew {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
                kind: rng.below(6) as u8,
            },
            48 => Op::ExtLock {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            49 => Op::ExtUnlock {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            50 => Op::ExtDelete {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            51..=53 => Op::ExtRename {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
                to: rng.below(8) as u8,
            },
            54 => Op::ExtCopy {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
                to: rng.below(6) as u8,
            },
            55 => Op::Normalize {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            56 => Op::ExtLoop {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            57 => Op::BigFile {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            58 => Op::ConcurrentEdit {
                file: rng.below(8) as u8,
                spare: rng.below(3) as u8,
            },
            59..=66 => Op::Tick {
                ms: rng.below(10) as u8,
            },
            67 => Op::Hint {
                dev: rng.below(3) as u8,
                kind: rng.below(5) as u8,
            },
            68 => Op::LoseReply {
                n: rng.below(4) as u8,
            },
            69 => Op::DropRequest {
                n: rng.below(4) as u8,
            },
            70 => Op::DelayWrite {
                k: rng.below(3) as u8,
            },
            71 => Op::ListLag {
                on: rng.below(2) == 0,
            },
            72 => Op::Hide {
                file: rng.below(8) as u8,
            },
            73 => Op::Show {
                file: rng.below(8) as u8,
            },
            74 => Op::ServeOld {
                file: rng.below(8) as u8,
                on: rng.below(2) == 0,
            },
            75 => Op::Corrupt {
                file: rng.below(8) as u8,
            },
            76 => Op::ShortPages {
                len: rng.below(3) as u8,
            },
            77 => Op::Busy {
                n: rng.below(3) as u8,
            },
            78 => Op::Refused {
                code: rng.below(3) as u8,
            },
            79 => Op::ExpireCursors,
            80 => Op::Partition {
                on: rng.below(2) == 0,
            },
            81 => Op::DropPing {
                on: rng.below(2) == 0,
            },
            82 => Op::TornScan {
                dev: rng.below(3) as u8,
            },
            83 => Op::HookDead {
                dev: rng.below(3) as u8,
            },
            84..=86 => Op::Crash {
                dev: rng.below(3) as u8,
            },
            87 => match mix {
                Mix::Split => {
                    let dev = rng.below(3) as u8;
                    let n = rng.below(4) as u8;
                    Op::MidRound { dev, n, feed: n }
                }
                Mix::Standard
                | Mix::Shifted
                | Mix::Faults
                | Mix::HostedGov
                | Mix::DamagedHead
                | Mix::HistoryProof
                | Mix::HistoryClock
                | Mix::HistoryLies
                | Mix::FloorGrid => Op::CrashMid {
                    dev: rng.below(3) as u8,
                    n: rng.below(4) as u8,
                },
            },
            88 => Op::LoseState {
                dev: rng.below(3) as u8,
            },
            89..=91 => Op::Answer {
                kind: rng.below(3) as u8,
                choice: rng.below(3) as u8,
            },
            92 => Op::Retry {
                dev: rng.below(3) as u8,
            },
            93 => Op::Update {
                dev: rng.below(3) as u8,
            },
            94 => Op::Resolve {
                dev: rng.below(3) as u8,
                file: rng.below(8) as u8,
            },
            95 => Op::Gone {
                file: rng.below(8) as u8,
            },
            96 => Op::Ungone {
                file: rng.below(8) as u8,
            },
            97 => Op::ObjectMax {
                on: rng.below(2) == 0,
            },
            98 => Op::CorruptRest {
                file: rng.below(8) as u8,
            },
            _ => Op::Newer {
                file: rng.below(8) as u8,
            },
        };
        ops.push(op);
    }
    ops.truncate(n);
    ops
}

fn hosted_governor_ops(seed: u64, n: usize) -> Vec<Op> {
    use crate::sim::world::DownloadBurn;

    let mut rng = SplitMix64::new(seed ^ Mix::HostedGov.salt());
    let file = rng.below(8) as u8;
    let before_ms = [0, 500, 2_000, 10_000, 60_000, 120_000][rng.below(6) as usize];
    let skew = [-3_600_000, -600_000, -15_000, 0, 15_000, 600_000, 3_600_000];
    let mut ops = vec![
        Op::Create { dev: 0, file },
        Op::Tick { ms: 7 },
        Op::Join,
        Op::Tick { ms: 7 },
        Op::Retry { dev: 0 },
        Op::PlantHistory {
            dev: 0,
            size_class: rng.below(3) as u8,
        },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
        Op::ExpireCursors,
        Op::Retry { dev: 0 },
        Op::Tick { ms: 7 },
        Op::ExpireCursors,
        Op::Retry { dev: 0 },
        Op::ToMidnight { before_ms },
        Op::Retry { dev: 0 },
        Op::Retry { dev: 1 },
        Op::Retry { dev: 2 },
        Op::Tick { ms: 7 },
        Op::Skew {
            dev: 1,
            ms: 600_000,
        },
        Op::Account { dev: 1, ws: false },
        Op::BurnDay {
            dev: 1,
            used: 19_950 + rng.below(101),
        },
        Op::Skew {
            dev: 1,
            ms: -600_000,
        },
        Op::Skew {
            dev: 1,
            ms: skew[rng.below(7) as usize],
        },
        Op::Skew { dev: 1, ms: 0 },
        Op::Account { dev: 1, ws: false },
        Op::Tick { ms: 7 },
    ];

    if seed.is_multiple_of(4) {
        ops.extend([
            Op::ToMidnight { before_ms: 60_000 },
            Op::Skew { dev: 1, ms: 15_000 },
            Op::Account { dev: 1, ws: false },
            Op::BurnDownload(DownloadBurn::BelowMargin {
                deficit: 1 + rng.below(65_536),
            }),
            Op::Account { dev: 1, ws: true },
            Op::PlantHistory {
                dev: 0,
                size_class: 0,
            },
            Op::Tick { ms: 6 },
            Op::Tick { ms: 5 },
            Op::Tick { ms: 4 },
            Op::Tick { ms: 3 },
            Op::Tick { ms: 7 },
            Op::Skew { dev: 1, ms: 0 },
            Op::Account { dev: 1, ws: false },
        ]);
    }
    let burn = match seed % 3 {
        0 => DownloadBurn::NearMargin {
            slack: rng.below(4_097),
        },
        1 => DownloadBurn::BelowMargin {
            deficit: 1 + rng.below(65_536),
        },
        _ => DownloadBurn::NearExhaustion {
            left: rng.below(2_049),
        },
    };
    ops.extend([
        Op::BurnDownload(burn),
        Op::Account {
            dev: 1,
            ws: seed.is_multiple_of(2),
        },
        Op::GetFault {
            file: 0,
            kind: GetFaultKind::CutOff,
        },
        if matches!(burn, DownloadBurn::NearExhaustion { .. }) {
            Op::BigFile { dev: 0, file }
        } else {
            Op::Edit { dev: 0, file }
        },
        Op::Tick { ms: 7 },
        Op::PlantHistory {
            dev: 0,
            size_class: rng.below(3) as u8,
        },
        Op::Tick { ms: 7 },
        Op::Crash { dev: 1 },
        Op::BurnDay {
            dev: 0,
            used: 18_950 + rng.below(1_101),
        },
        Op::ToMidnight { before_ms: 0 },
    ]);
    let tail = n.saturating_sub(ops.len());
    ops.extend(gen_ops_mix(rng.next_u64(), tail, Mix::Shifted));
    ops.truncate(n);
    if let Some(last @ Op::BurnDownload(_)) = ops.last_mut() {
        *last = Op::Tick { ms: 6 };
    }
    ops
}

fn fault_ops(seed: u64, n: usize) -> Vec<Op> {
    let mut rng = SplitMix64::new(seed ^ 0xf17e_75f0_9b43_8e01);
    if rng.below(2) == 0 {
        let mut ops = gen_ops_mix(seed, n, Mix::Shifted);
        ops.truncate(n.saturating_sub(4));
        ops.extend([
            Op::ShortPages { len: 1 },
            Op::PageFault {
                list: true,
                page: 2 + rng.below(2) as u8,
                kind: PageFaultKind::Lost,
                n: 2,
            },
            Op::CrashInFetch {
                dev: 1,
                after_pages: 1,
            },
            Op::Retry { dev: 1 },
        ]);
        ops.truncate(n);
        return ops;
    }
    let file = rng.below(8) as u8;
    let other = (file + 1) % 8;
    let list_kind = [
        PageFaultKind::NotFound,
        PageFaultKind::Busy,
        PageFaultKind::RetryAfter(2),
        PageFaultKind::Lost,
    ][rng.below(4) as usize];
    let feed_kind = [
        PageFaultKind::NotFound,
        PageFaultKind::CursorExpired,
        PageFaultKind::Busy,
        PageFaultKind::RetryAfter(2),
        PageFaultKind::Lost,
    ][rng.below(5) as usize];
    let mut ops = vec![
        Op::Create { dev: 0, file },
        Op::Tick { ms: 7 },
        Op::GetFault {
            file: 0,
            kind: GetFaultKind::ReadPark,
        },
        Op::Edit { dev: 0, file },
        Op::Tick { ms: 7 },
        Op::Create {
            dev: 0,
            file: other,
        },
        Op::Tick { ms: 7 },
        Op::ShortPages { len: 1 },
        Op::DropPing { on: true },
        Op::Edit { dev: 0, file },
        Op::Edit {
            dev: 0,
            file: other,
        },
        Op::Tick { ms: 7 },
        Op::PageFault {
            list: false,
            page: 2,
            kind: feed_kind,
            n: 1 + rng.below(3) as u8,
        },
        Op::PageFault {
            list: true,
            page: 2,
            kind: list_kind,
            n: 1 + rng.below(3) as u8,
        },
        Op::CrashInFetch {
            dev: 1,
            after_pages: 1 + rng.below(2) as u8,
        },
        Op::Retry { dev: 1 },
        Op::Tick { ms: 7 },
        Op::GetFault {
            file: rng.below(2) as u8,
            kind: [GetFaultKind::NotFound, GetFaultKind::CutOff][rng.below(2) as usize],
        },
        Op::Update { dev: 1 },
        Op::Edit { dev: 0, file },
        Op::Edit {
            dev: 0,
            file: other,
        },
        Op::Crash { dev: 1 },
        Op::Tick { ms: 7 },
        Op::EpochBump,
        Op::Edit { dev: 0, file },
        Op::Tick { ms: 7 },
        Op::GetFault {
            file: rng.below(2) as u8,
            kind: GetFaultKind::Hot,
        },
        Op::Retry { dev: 0 },
        Op::Retry { dev: 1 },
        Op::Tick { ms: 7 },
        Op::DropPing { on: false },
    ];
    let tail = n.saturating_sub(ops.len());
    if tail > 0 {
        ops.extend(gen_ops_mix(seed, tail, Mix::Shifted));
    }
    ops.truncate(n);
    ops
}

fn push_sequence(rng: &mut SplitMix64, ops: &mut Vec<Op>, mix: Mix) {
    let dev = rng.below(3) as u8;
    let file = rng.below(8) as u8;
    let other = (file + 1 + rng.below(7) as u8) % 8;
    match mix.sequence(rng) {
        0 => {
            ops.push(Op::Trash { dev, file });
            ops.push(Op::DeleteForGood { dev, file });
        }
        1 => {
            ops.push(Op::Rename { dev, file, to: 0 });
            ops.push(Op::Tick { ms: 4 });
            ops.push(Op::Rename { dev, file, to: 1 });
        }
        2 => {
            ops.push(Op::Trash { dev, file });
            ops.push(Op::Restore { dev, file });
        }
        3 => {
            ops.push(Op::Trash { dev, file });
            ops.push(Op::Rename {
                dev,
                file: other,
                to: 4,
            });
        }
        4 => {
            ops.push(Op::Swap {
                dev,
                a: file,
                b: other,
            });
        }
        5 => {
            ops.push(Op::Partition { on: true });
            ops.push(Op::Rename { dev, file, to: 0 });
            ops.push(Op::Rename {
                dev: (dev + 1) % 3,
                file,
                to: 1,
            });
            ops.push(Op::Partition { on: false });
            ops.push(Op::Tick { ms: 7 });
        }
        6 => {
            ops.push(Op::DeleteForGood { dev, file });
            ops.push(Op::Rename {
                dev: (dev + 1) % 3,
                file,
                to: 2,
            });
        }
        7 => {
            ops.push(Op::Edit { dev, file });
            ops.push(Op::Rename {
                dev: (dev + 1) % 3,
                file,
                to: 3,
            });
        }
        8 => {
            ops.push(Op::Create { dev, file });
            ops.push(Op::Create {
                dev: (dev + 1) % 3,
                file,
            });
        }
        9 => {
            ops.push(Op::FolderRename { dev, folder: 0 });
            ops.push(Op::Create { dev: 0, file: 3 });
        }
        10 => {
            ops.push(Op::ExtBreak {
                dev,
                file,
                variant: rng.below(5) as u8,
            });
            ops.push(Op::ExtRename {
                dev,
                file,
                to: rng.below(8) as u8,
            });
        }
        11 => {
            ops.push(Op::ExtNew { dev, file, kind: 1 });
            ops.push(Op::DeleteForGood { dev, file: other });
        }
        12 => {
            let n = rng.below(4) as u8;
            ops.push(match mix {
                Mix::Split => Op::MidRound { dev, n, feed: n },
                Mix::Standard
                | Mix::Shifted
                | Mix::Faults
                | Mix::HostedGov
                | Mix::DamagedHead
                | Mix::HistoryProof
                | Mix::HistoryClock
                | Mix::HistoryLies
                | Mix::FloorGrid => Op::CrashMid { dev, n },
            });
            ops.push(Op::Edit {
                dev: (dev + 1) % 3,
                file,
            });
        }
        13 => {
            ops.push(Op::Rename { dev, file, to: 0 });
            ops.push(Op::Rename { dev, file, to: 1 });
        }
        14 => {
            ops.push(Op::EditId { dev, file });
        }
        15 => {
            ops.push(Op::ExtRename { dev, file, to: 4 });
        }
        16 => {
            ops.push(Op::ConcurrentEdit { file, spare: dev });
            ops.push(Op::Tick { ms: 7 });
        }
        17 => {
            ops.push(Op::LoseReply { n: 1 });
            ops.push(Op::Edit { dev, file });
        }
        18 => {
            ops.push(Op::ExtLock { dev, file });
            ops.push(Op::ExtNew {
                dev,
                file: other,
                kind: 0,
            });
            ops.push(Op::ExtUnlock { dev, file });
        }
        _ => {
            ops.push(Op::BigFile { dev, file });
            ops.push(Op::Tick { ms: 5 });
        }
    }
}

#[must_use]
pub fn run_seed(seed: u64, hosted: bool, ops: &[Op]) -> (bool, Vec<Finding>, Vec<String>) {
    let mut world = World::new(seed, hosted);
    world.run(ops);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    (converged, findings, world.trace.clone())
}
