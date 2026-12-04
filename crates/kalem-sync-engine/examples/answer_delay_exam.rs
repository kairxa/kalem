use kalem_sync_engine::plan::FirstSyncAnswer;
use kalem_sync_engine::sim::{Mix, Summary, World, check, gen_ops_mix, world::DRIVE_BOUND_HITS};
use std::sync::atomic::Ordering;

fn main() {
    let lo = var("TMP_LO", 0);
    let n = usize::try_from(var("TMP_N", 80)).expect("TMP_N fits");
    let mix = match std::env::var("TMP_MIX").as_deref() {
        Ok("shifted") => Mix::Shifted,
        Ok("faults") => Mix::Faults,
        Ok("hosted_gov") => Mix::HostedGov,
        Ok("floor_grid") => Mix::FloorGrid,
        Ok("damaged_head") => Mix::DamagedHead,
        Ok("history_proof") => Mix::HistoryProof,
        Ok("history_clock") => Mix::HistoryClock,
        Ok("history_lies") => Mix::HistoryLies,
        Ok("standard") | Err(_) => Mix::Standard,
        Ok(other) => {
            panic!(
                "TMP_MIX must be standard, shifted, faults, hosted_gov, damaged_head, floor_grid, history_proof, history_clock, or history_lies, got {other}"
            )
        }
    };
    let hi = var(
        "TMP_HI",
        if matches!(
            mix,
            Mix::HostedGov
                | Mix::DamagedHead
                | Mix::FloorGrid
                | Mix::HistoryProof
                | Mix::HistoryClock
                | Mix::HistoryLies
        ) {
            128
        } else {
            0
        },
    );
    let first_answer = match std::env::var("TMP_FIRST_ANSWER").as_deref() {
        Ok("synced") => Some((FirstSyncAnswer::UseSynced, false)),
        Ok("this") => Some((FirstSyncAnswer::UseThis, false)),
        Ok("protection") => Some((FirstSyncAnswer::UseSynced, true)),
        Err(_) => None,
        Ok(other) => panic!("unknown TMP_FIRST_ANSWER {other:?}"),
    };
    if matches!(
        mix,
        Mix::Faults
            | Mix::HostedGov
            | Mix::DamagedHead
            | Mix::FloorGrid
            | Mix::HistoryProof
            | Mix::HistoryClock
            | Mix::HistoryLies
    ) && std::env::var_os("TMP_DELAY_MS").is_none()
    {
        for delay in [0, 1_000, 61_000, 122_000] {
            eprintln!("TMP-delay mix={mix:?} ms={delay}");
            run_exam(lo..hi, mix, n, delay, first_answer);
        }
    } else {
        run_exam(lo..hi, mix, n, var("TMP_DELAY_MS", 0), first_answer);
    }
}

fn var(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn run_exam(
    seeds: std::ops::Range<u64>,
    mix: Mix,
    n: usize,
    delay: u64,
    first_answer: Option<(FirstSyncAnswer, bool)>,
) {
    for seed in seeds {
        for hosted in [true, false] {
            if matches!(
                mix,
                Mix::HostedGov
                    | Mix::DamagedHead
                    | Mix::FloorGrid
                    | Mix::HistoryProof
                    | Mix::HistoryClock
                    | Mix::HistoryLies
            ) && !hosted
            {
                continue;
            }
            if std::env::var("TMP_HOSTED").is_ok_and(|wanted| wanted != hosted.to_string()) {
                continue;
            }
            let before = DRIVE_BOUND_HITS.load(Ordering::Relaxed);
            let mut ops = gen_ops_mix(seed, n, mix);
            match std::env::var("TMP_STRIP").as_deref() {
                Ok("faults") => ops = kalem_sync_engine::sim::strip_proof_faults(&ops),
                Ok("checkpoints") => ops = kalem_sync_engine::sim::strip_checkpoints(&ops),
                Ok("both") => {
                    ops = kalem_sync_engine::sim::strip_checkpoints(
                        &kalem_sync_engine::sim::strip_proof_faults(&ops),
                    );
                }
                Ok("clock") => ops = kalem_sync_engine::sim::strip_clock_faults(&ops),
                Ok("lies") => ops = kalem_sync_engine::sim::strip_lies(&ops),
                _ => {}
            }
            let proof = matches!(
                mix,
                Mix::HistoryProof | Mix::HistoryClock | Mix::HistoryLies
            );
            let mut world = if proof {
                World::new_history_proof(seed, true)
            } else {
                World::new(seed, hosted)
            };
            if mix == Mix::HistoryClock {
                world.enable_clock_faults();
            }
            if mix == Mix::HostedGov {
                world.enable_hosted_governor();
            }
            if mix == Mix::DamagedHead {
                world.enable_damaged_head(seed.is_multiple_of(2));
            }
            if matches!(
                mix,
                Mix::Faults
                    | Mix::HostedGov
                    | Mix::DamagedHead
                    | Mix::FloorGrid
                    | Mix::HistoryProof
                    | Mix::HistoryClock
                    | Mix::HistoryLies
            ) || var("TMP_READ_PATH", 0) > 0
            {
                world.enable_read_path_checks();
            }
            world.run(&ops);
            delay_before_quiescence(&mut world, delay);
            if let Some((answer, refuse)) = first_answer {
                let accepted = try_first_answer(&mut world, answer, refuse);
                eprintln!(
                    "TMP-answer mix={mix:?} seed={seed} hosted={hosted} answer={answer:?} refuse={refuse} accepted={accepted}"
                );
            }
            let converged = world.quiesce();
            if first_answer.is_some() {
                let staged: usize = world
                    .devices
                    .iter()
                    .map(|d| d.counts.first_sync_staged)
                    .sum();
                let refused: usize = world
                    .devices
                    .iter()
                    .map(|d| d.counts.first_sync_protection_refused)
                    .sum();
                eprintln!(
                    "TMP-protection mix={mix:?} seed={seed} hosted={hosted} staged={staged} refused={refused}"
                );
            }
            let hits = DRIVE_BOUND_HITS.load(Ordering::Relaxed) - before;
            eprintln!("TMP-bound mix={mix:?} seed={seed} hosted={hosted} hits={hits}");
            let summary = Summary::gather(&mut world, converged);
            if matches!(
                mix,
                Mix::HostedGov
                    | Mix::DamagedHead
                    | Mix::FloorGrid
                    | Mix::HistoryProof
                    | Mix::HistoryClock
                    | Mix::HistoryLies
            ) {
                let missing = writer_markers_without_copy(&summary);
                eprintln!("TMP-writer-copy seed={seed} missing={missing}");
            }
            if mix == Mix::DamagedHead {
                let (apply_aborts, write_drops, adopt_rejects) = world.recheck_gate_counts();
                let dh = world.damaged_head_counts();
                let held_devs = summary
                    .history_held
                    .iter()
                    .enumerate()
                    .filter(|&(dev, &held)| summary.joined[dev] && held)
                    .count();
                eprintln!(
                    "TMP-gates seed={seed} apply_aborts={apply_aborts} write_drops={write_drops} adopt_rejects={adopt_rejects}"
                );
                eprintln!(
                    "TMP-damaged-head seed={seed} planted={} damaged={} newer={} deleted={} repaired={} repaired_q={} guarded={} held_devs={} witnesses={}",
                    dh.planted,
                    dh.damaged,
                    dh.newer,
                    dh.deleted,
                    dh.repaired,
                    dh.repaired_in_quiescence,
                    dh.guarded_joins,
                    held_devs,
                    summary.history_witnesses.len()
                );
            }
            if mix == Mix::HistoryLies {
                let (reverted, misversioned) = world.remote.lies_told();
                eprintln!(
                    "TMP-lies seed={seed} reverted={reverted} misversioned_gets={misversioned}"
                );
            }
            if mix == Mix::HistoryClock
                && let Some(clock) = world.clock_evidence()
            {
                let c = clock.counts;
                eprintln!(
                    "TMP-clock seed={seed} back={} forward={} sleeps={} armed={} served={} reanchored={}",
                    c.back, c.forward, c.sleeps, c.armed, c.served, c.reanchored
                );
            }
            if proof && let Some(evidence) = world.history_proof_evidence() {
                let c = evidence.counts;
                let old_named = evidence
                    .appends
                    .iter()
                    .flat_map(|a| a.named.iter().map(move |bid| (a, bid)))
                    .filter(|(a, bid)| {
                        evidence
                            .truth
                            .iter()
                            .filter(|t| t.bid == **bid && t.seq < a.seq)
                            .map(|t| a.at.saturating_sub(t.at))
                            .min()
                            .is_some_and(|age| age > 29 * 86_400_000)
                    })
                    .count();
                eprintln!(
                    "TMP-history-proof seed={seed} checkpoints={} staged={} appends={} late_commits={} blob_creates={} blob_reads={} faults={} aged={} dropped={} restores={} old_named={old_named} named={} echoed={} misversioned={} held_uncovered={} held_swapped={} listings={}",
                    c.checkpoints,
                    c.staged,
                    c.appends,
                    c.late_commits,
                    c.blob_creates,
                    c.blob_reads,
                    c.faults,
                    c.aged,
                    c.dropped,
                    c.restores,
                    evidence
                        .appends
                        .iter()
                        .map(|a| a.named.len())
                        .sum::<usize>(),
                    evidence.echoed.len(),
                    evidence.misversioned.len(),
                    evidence
                        .held
                        .iter()
                        .filter(|(_, why)| why.contains("uncovered"))
                        .count(),
                    evidence
                        .held_excused
                        .iter()
                        .filter(|(_, why)| *why == "swapped bytes")
                        .count(),
                    evidence.listings.len()
                );
                let clocks = mix == Mix::HistoryClock;
                let [on, off] = kalem_sync_engine::sim::hp_live_twins_with(
                    seed,
                    &ops,
                    &|twin| {
                        if clocks {
                            twin.enable_clock_faults();
                        }
                    },
                    &|twin| delay_before_quiescence(twin, delay),
                );
                let live = (0..on.live.len())
                    .filter(|d| on.live[*d] != off.live[*d])
                    .count();
                eprintln!(
                    "TMP-hp-live seed={seed} twins={} converged=({},{}) live_devices_differ={live} remote_differs={} checks_on={:?} checks_off={:?}",
                    if on == off { "same" } else { "DIFF" },
                    on.converged,
                    off.converged,
                    on.remote != off.remote,
                    on.checks,
                    off.checks
                );
            }
            if mix == Mix::FloorGrid {
                let (apply_aborts, write_drops, adopt_rejects) = world.recheck_gate_counts();
                let rows = world.floor_counts();
                let older_answers = summary
                    .answers
                    .iter()
                    .filter(|answer| {
                        answer.ask == kalem_sync_engine::sim::world::AskKind::OlderCopy
                            && answer.choice == kalem_sync_engine::engine::Choice::UploadOlder
                    })
                    .count();
                eprintln!(
                    "TMP-gates seed={seed} apply_aborts={apply_aborts} write_drops={write_drops} adopt_rejects={adopt_rejects}"
                );
                eprintln!(
                    "TMP-floor-grid seed={seed} concealed={} hidden={} rolled_back={} guarded={} counter_jumps={} older_answers={older_answers}",
                    rows.concealed,
                    rows.hidden,
                    rows.rolled_back,
                    rows.guarded_joins,
                    rows.counter_jumps
                );
            }
            let findings: Vec<_> = check(&summary, &world.keys)
                .iter()
                .map(|finding| {
                    format!(
                        "Finding {{ check: {:?}, detail: {:?} }}",
                        finding.check, finding.detail
                    )
                })
                .collect();
            let counts: Vec<_> = world
                .devices
                .iter()
                .map(|d| (d.counts.puts, d.counts.gets, d.counts.scans))
                .collect();
            let mut at_tick = std::collections::BTreeMap::new();
            for put in &world.puts {
                *at_tick
                    .entry((put.dev, put.key.as_str(), put.at))
                    .or_insert(0usize) += 1;
            }
            let storms: Vec<_> = at_tick.into_iter().filter(|(_, n)| *n > 10).collect();
            eprintln!(
                "TMP-requests mix={mix:?} seed={seed} hosted={hosted} counts={counts:?} storms={storms:?}"
            );
            eprintln!(
                "TMP-exam mix={mix:?} n={n} seed={seed} hosted={hosted} converged={converged} findings=[{}]",
                findings.join(", ")
            );
            if var("TMP_TRACE", 0) > 0 {
                for line in &world.trace {
                    eprintln!("TMP-trace {line}");
                }
            }
            if var("TMP_LATE", 0) > 0 {
                for _ in 0..12 {
                    world.advance(61_000);
                    world.settle();
                }
                let late = Summary::gather(&mut world, converged);
                for finding in check(&late, &world.keys) {
                    eprintln!("TMP-late {:?} {:?}", finding.check, finding.detail);
                }
            }
        }
    }
}

fn writer_markers_without_copy(summary: &Summary) -> usize {
    use kalem_sync_engine::sim::world::markers_of;
    use std::collections::BTreeSet;

    let discarded: BTreeSet<_> = summary
        .drops
        .iter()
        .flat_map(|drop| drop.markers.iter().copied())
        .collect();
    let written: BTreeSet<_> = summary
        .acts
        .iter()
        .flat_map(|act| act.added.iter().copied())
        .collect();
    let mut copies = BTreeSet::new();
    for (dev, files) in summary.live.iter().enumerate() {
        if summary.joined[dev] {
            copies.extend(files.values().flat_map(|bytes| markers_of(bytes)));
            copies.extend(summary.copies[dev].iter().copied());
        }
    }
    copies.extend(
        summary
            .remote
            .values()
            .flat_map(|(_, bytes)| markers_of(bytes)),
    );
    written
        .difference(&discarded)
        .filter(|marker| !copies.contains(marker))
        .count()
}

fn try_first_answer(world: &mut World, answer: FirstSyncAnswer, refuse: bool) -> bool {
    if refuse {
        for device in &mut world.devices {
            device.local.fail_first_sync_protection();
        }
    }
    world.answer_first_sync(answer)
}

fn delay_before_quiescence(world: &mut World, delay: u64) {
    if delay > 0 {
        world.advance(delay);
        world.settle();
    }
}

#[test]
fn the_exam_advances_before_quiescence_only_at_nonzero_delay() {
    let mut world = World::new(0, false);
    let start = world.now;
    delay_before_quiescence(&mut world, 0);
    assert_eq!(world.now, start);
    delay_before_quiescence(&mut world, 61_000);
    assert_eq!(world.now, start + 61_000);
}

#[test]
fn c5_step8_writer_copy_counts_the_words_of_a_row_a_restore_removed() {
    use kalem_sync_engine::sim::oracle::LogVersion;
    use kalem_sync_engine::sim::world::{Marker, RestoreSeen, WriterAct};
    use std::collections::BTreeSet;

    let marker = Marker { dev: 0, n: 1 };
    let removed = LogVersion {
        seq: 1,
        key: "f/k".to_owned(),
        path: "manuscript/ch1/a.md".to_owned(),
        stamp_c: 21,
        stamp_d: "d0d0d0d0".to_owned(),
        base: Some((5, "d0d0d0d0".to_owned())),
        ident: None,
        markers: BTreeSet::from([marker]),
        tomb: false,
        dev: 0,
        op: 1,
        at: 0,
        blake3: None,
        eol_forms: None,
    };
    let mut summary = Summary {
        converged: true,
        log: vec![removed],
        restores: vec![RestoreSeen {
            op: 1,
            from: 1,
            to: 2,
        }],
        acts: vec![WriterAct {
            op: 1,
            dev: 0,
            path: "manuscript/ch1/a.md".to_owned(),
            from: None,
            key: None,
            ident: None,
            broke: false,
            added: BTreeSet::from([marker]),
            kalem: true,
            deleted: false,
            renamed: false,
            created: false,
            folder: false,
        }],
        live: vec![Default::default()],
        copies: vec![BTreeSet::new()],
        joined: vec![true],
        ..Default::default()
    };
    assert_eq!(writer_markers_without_copy(&summary), 1);
    summary.copies[0].insert(marker);
    assert_eq!(writer_markers_without_copy(&summary), 0);
}
