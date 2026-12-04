use super::*;

#[must_use]
pub fn idle_setup() -> Vec<Op> {
    let mut ops = Vec::new();
    for file in 8..28 {
        ops.push(Op::Create { dev: 0, file });
    }
    for file in 28..48 {
        ops.push(Op::Create { dev: 1, file });
    }
    ops.push(Op::Tick { ms: 7 });
    ops.push(Op::Join);
    ops.push(Op::Create { dev: 2, file: 48 });
    ops.push(Op::Tick { ms: 7 });
    ops
}

#[must_use]
pub fn idle_hour() -> Vec<Op> {
    let mut ops = Vec::new();
    for _ in 0..30 {
        ops.push(Op::Tick { ms: 7 });
    }
    ops.push(Op::Crash { dev: 0 });
    ops.push(Op::Crash { dev: 1 });
    ops.push(Op::Crash { dev: 2 });
    for _ in 0..30 {
        ops.push(Op::Tick { ms: 7 });
    }
    ops
}

#[must_use]
pub fn idle_deferred_setup() -> Vec<Op> {
    let mut ops = Vec::new();
    for file in 8..16 {
        ops.push(Op::Create { dev: 0, file });
    }
    ops.push(Op::Tick { ms: 7 });
    ops.push(Op::Join);
    ops.push(Op::Tick { ms: 7 });
    ops.push(Op::ExtNew {
        dev: 0,
        file: 1,
        kind: 0,
    });
    ops.push(Op::Tick { ms: 5 });
    ops
}

#[must_use]
pub fn hostile_setup() -> Vec<Op> {
    vec![
        Op::Create { dev: 0, file: 0 },
        Op::Create { dev: 1, file: 1 },
        Op::Create { dev: 0, file: 2 },
        Op::Tick { ms: 7 },
        Op::Join,
        Op::Tick { ms: 7 },
    ]
}

#[must_use]
pub fn hostile_round(strip: bool) -> Vec<Op> {
    let mut ops = Vec::new();
    for dev in 0..3 {
        for file in 0..3 {
            if strip {
                ops.push(Op::ExtStripId { dev, file });
            } else {
                ops.push(Op::Normalize { dev, file });
            }
        }
    }
    ops.push(Op::Tick { ms: 9 });
    ops
}

#[must_use]
pub fn loop_setup() -> Vec<Op> {
    vec![
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::Join,
        Op::Tick { ms: 7 },
    ]
}

#[must_use]
pub fn loop_hours(hours: u64) -> Vec<Op> {
    let mut ops = Vec::new();
    for _ in 0..hours * 6 {
        ops.push(Op::ExtLoop { dev: 1, file: 0 });
        ops.push(Op::Tick { ms: 9 });
    }
    ops
}

#[must_use]
pub fn churn_minutes(minutes: u64, seed: u64) -> Vec<Op> {
    let mut rng = SplitMix64::new(seed ^ 0x3d2e_1c0b_9a89_7867);
    let mut ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Create { dev: 1, file: 1 },
        Op::Create { dev: 0, file: 2 },
        Op::Tick { ms: 7 },
    ];
    for _ in 0..minutes {
        match rng.below(5) {
            0 => ops.push(Op::Edit {
                dev: rng.below(2) as u8,
                file: rng.below(3) as u8,
            }),
            1 => ops.push(Op::Rename {
                dev: rng.below(2) as u8,
                file: rng.below(3) as u8,
                to: rng.below(4) as u8,
            }),
            2 => ops.push(Op::Trash {
                dev: rng.below(2) as u8,
                file: rng.below(3) as u8,
            }),
            3 => ops.push(Op::Restore {
                dev: rng.below(2) as u8,
                file: rng.below(3) as u8,
            }),
            _ => ops.push(Op::FolderMove {
                dev: rng.below(2) as u8,
                file: rng.below(3) as u8,
                folder: rng.below(2) as u8,
            }),
        }
        ops.push(Op::Tick { ms: 7 });
    }
    ops
}

#[must_use]
pub fn puts_touching(
    world: &World,
    dev: usize,
    markers: &std::collections::BTreeSet<crate::sim::Marker>,
) -> usize {
    world
        .puts
        .iter()
        .filter(|put| {
            put.dev == dev
                && !matches!(
                    put.opened,
                    crate::sim::world::PutOpened::Blob { .. }
                        | crate::sim::world::PutOpened::Unopenable
                )
                && !put.markers.is_disjoint(markers)
        })
        .count()
}
