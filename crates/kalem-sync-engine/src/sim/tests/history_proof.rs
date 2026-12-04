use super::*;
use crate::engine::ProofPlant;
use crate::sim::world::image_round_trips;

const SEED: u64 = 3;

fn run(ops: &[Op], plant: Option<ProofPlant>) -> (World, Summary, Vec<&'static str>) {
    let mut world = World::new_history_proof(SEED, true);
    world.enable_read_path_checks();
    if let Some(plant) = plant {
        world.devices[0].engine.plant_proof_violation(plant);
    }
    world.run(ops);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let hp = check(&summary, &world.keys)
        .into_iter()
        .map(|finding| finding.check)
        .filter(|check| check.starts_with("HP-"))
        .collect();
    (world, summary, hp)
}

fn appends(summary: &Summary) -> usize {
    summary
        .history_proof
        .as_ref()
        .map_or(0, |e| e.appends.len())
}

const SETTLE: [Op; 3] = [Op::Tick { ms: 7 }, Op::Tick { ms: 7 }, Op::Tick { ms: 8 }];

fn big_then(faults: &[Op]) -> Vec<Op> {
    let mut ops = vec![Op::BigFile { dev: 0, file: 2 }];
    ops.extend(SETTLE);
    for fault in faults {
        ops.push(*fault);
        ops.extend(SETTLE);
    }
    ops.push(Op::Checkpoint { dev: 0, gap: false });
    ops.extend(SETTLE);
    ops
}

#[test]
fn hp_promise_catches_a_receipt_trusted_for_bytes_it_does_not_state() {
    let mut ops = vec![Op::Create { dev: 0, file: 0 }];
    ops.extend(SETTLE);
    ops.extend([
        Op::LyingReceipt { kind: 1 },
        Op::Checkpoint { dev: 0, gap: false },
    ]);
    ops.extend(SETTLE);
    let (_, summary, clean) = run(&ops, None);
    assert!(appends(&summary) > 0, "the checkpoint must publish");
    assert!(clean.is_empty(), "{clean:?}");
    let (_, _, planted) = run(&ops, Some(ProofPlant::TrustReceipts));
    assert!(planted.contains(&"HP-promise"), "{planted:?}");
}

#[test]
fn hp_dispute_catches_a_restated_tuple_that_settles_a_dispute() {
    let ops = big_then(&[Op::MisstateHash { file: 0 }, Op::MisstateHash { file: 0 }]);
    let (_, summary, clean) = run(&ops, None);
    assert!(appends(&summary) > 0, "the checkpoint must publish");
    assert!(clean.is_empty(), "{clean:?}");
    let (_, _, planted) = run(&ops, Some(ProofPlant::NoDispute));
    assert_eq!(planted, ["HP-dispute"]);
}

#[test]
fn hp_live_catches_a_lying_receipt_held_as_a_conflict() {
    let mut ops = vec![Op::Create { dev: 0, file: 0 }];
    ops.extend(SETTLE);
    ops.extend([
        Op::LyingReceipt { kind: 1 },
        Op::Checkpoint { dev: 0, gap: false },
    ]);
    ops.extend(SETTLE);
    let (_, summary, clean) = run(&ops, None);
    assert!(appends(&summary) > 0, "the checkpoint must publish");
    assert!(clean.is_empty(), "{clean:?}");
    let (_, _, planted) = run(&ops, Some(ProofPlant::RefuseUnusable));
    assert_eq!(planted, ["HP-live"]);
}

#[test]
fn hp_image_and_hp_request_catch_their_planted_records() {
    let mut ops = vec![Op::LongVersions, Op::BigFile { dev: 0, file: 2 }];
    ops.extend(SETTLE);
    ops.extend([Op::LongVersions, Op::Create { dev: 1, file: 1 }]);
    ops.extend(SETTLE);
    ops.push(Op::Checkpoint { dev: 1, gap: false });
    ops.extend(SETTLE);
    let (world, summary, clean) = run(&ops, None);
    assert!(appends(&summary) > 0, "the checkpoint must publish");
    assert!(clean.is_empty(), "{clean:?}");
    let image = world.devices[1].saved.0.clone();
    assert!(image_round_trips(&image));
    let text = String::from_utf8(image).unwrap();
    assert!(
        text.contains("#$%&'()*+,-./0123456789"),
        "a long version reached the image"
    );
    assert!(!image_round_trips(format!("{text} ").as_bytes()));
    let mut world = World::new_history_proof(SEED, true);
    world.enable_read_path_checks();
    world.run(&ops);
    let converged = world.quiesce();
    world.plant_proof_records();
    let summary = Summary::gather(&mut world, converged);
    let hp: Vec<_> = check(&summary, &world.keys)
        .into_iter()
        .map(|finding| finding.check)
        .filter(|check| check.starts_with("HP-"))
        .collect();
    assert_eq!(hp, ["HP-image", "HP-request"]);
}

#[test]
fn the_history_proof_mix_publishes_and_history_leaves_live_sync_alone() {
    for seed in 0..4 {
        let ops = scenarios::gen_ops_mix(seed, 80, scenarios::Mix::HistoryProof);
        let mut world = World::new_history_proof(seed, true);
        world.run(&ops);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(appends(&summary) > 0, "seed {seed} publishes");
        assert!(
            !findings.iter().any(|f| f.check.starts_with("HP-")),
            "seed {seed}: {findings:?}"
        );
        let [on, off] = crate::sim::hp_live_twins(seed, &ops, &|_| {});
        assert!(
            !on.live.iter().all(BTreeMap::is_empty),
            "seed {seed} has files"
        );
        assert_eq!(on, off, "seed {seed}");
    }
}

#[test]
fn hp_live_twin_records_catch_a_live_difference_no_check_sees() {
    let ops = scenarios::gen_ops_mix(0, 80, scenarios::Mix::HistoryProof);
    let plant = |world: &mut World| {
        if world.history_proof_evidence().is_some() {
            world.run(&[Op::Edit { dev: 0, file: 0 }]);
        }
    };
    let [on, off] = crate::sim::hp_live_twins(0, &ops, &plant);
    assert_eq!((on.converged, &on.checks), (off.converged, &off.checks));
    assert_ne!(on, off, "the planted edit is caught");
}

#[test]
fn a_checkpoint_staged_before_its_live_write_lands_publishes_with_no_hold() {
    let mut ops = vec![Op::Create { dev: 0, file: 0 }];
    ops.extend(SETTLE);
    ops.extend([
        Op::Edit { dev: 0, file: 0 },
        Op::Checkpoint { dev: 0, gap: false },
    ]);
    ops.extend(SETTLE);
    let (_, summary, hp) = run(&ops, None);
    assert!(hp.is_empty(), "{hp:?}");
    let evidence = summary.history_proof.as_ref().unwrap();
    assert!(evidence.held.is_empty(), "{:?}", evidence.held);
    assert!(appends(&summary) > 0, "the version publishes");
}

#[test]
fn a_read_served_swapped_bytes_waits_and_publishes_once_the_server_is_honest() {
    let mut ops = vec![Op::Create { dev: 0, file: 0 }];
    ops.extend(SETTLE);
    ops.push(Op::Checkpoint { dev: 0, gap: false });
    ops.extend(SETTLE);
    ops.extend([
        Op::TickDays { n: 31 },
        Op::SwapBytes { file: 0 },
        Op::Crash { dev: 0 },
    ]);
    ops.extend(SETTLE);
    ops.push(Op::Checkpoint { dev: 0, gap: true });
    ops.extend(SETTLE);
    let (_, summary, hp) = run(&ops, None);
    assert!(hp.is_empty(), "{hp:?}");
    let evidence = summary.history_proof.as_ref().unwrap();
    assert!(
        !evidence.served_swapped.is_empty(),
        "History read the swapped bytes"
    );
    assert!(evidence.held.is_empty(), "{:?}", evidence.held);
    assert!(
        evidence.held_excused.is_empty(),
        "{:?}",
        evidence.held_excused
    );
    assert!(appends(&summary) >= 2, "the second version publishes");
}

#[test]
fn a_history_head_read_past_rest_scans_in_its_three_rounds() {
    let ops = [
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 5 },
        Op::Edit { dev: 0, file: 1 },
        Op::LoseState { dev: 0 },
        Op::Tick { ms: 7 },
        Op::LoseState { dev: 1 },
        Op::BigFile { dev: 0, file: 5 },
        Op::EpochBump,
        Op::Edit { dev: 1, file: 6 },
        Op::Tick { ms: 7 },
        Op::Checkpoint { dev: 0, gap: true },
        Op::Checkpoint { dev: 1, gap: true },
    ];
    let mut world = World::new_history_proof(117, true);
    world.enable_read_path_checks();
    world.run(&ops[..7]);
    world.devices[0]
        .engine
        .plant_proof_violation(ProofPlant::SkipVouching);
    world.devices[1]
        .engine
        .plant_proof_violation(ProofPlant::SkipVouching);
    world.run(&ops[7..]);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(converged);
    assert!(findings.is_empty(), "{findings:?}");
    let floor = summary.now - 183_000;
    let late_scans = summary
        .scans
        .iter()
        .filter(|scan| scan.dev == 1 && scan.at >= floor)
        .count();
    assert_eq!(late_scans, 3, "the head's three rounds land past rest");
    assert!(
        summary.requests.iter().any(|request| request.dev == 1
            && request.at >= floor
            && request
                .key
                .as_deref()
                .is_some_and(|key| key.starts_with("h/"))),
        "device 1 read a History head there"
    );
}

#[test]
fn a_drop_still_armed_at_quiescence_is_disarmed_by_the_heal() {
    let ops = [
        Op::BigFile { dev: 0, file: 4 },
        Op::Tick { ms: 7 },
        Op::DropWithReceipt,
        Op::Create { dev: 0, file: 4 },
    ];
    let mut world = World::new_history_proof(56, true);
    world.enable_read_path_checks();
    world.run(&ops);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(converged);
    assert!(findings.is_empty(), "{findings:?}");
    let evidence = summary.history_proof.as_ref().unwrap();
    assert_eq!(evidence.counts.dropped, 0, "the armed drop never fires");
}

#[test]
fn l1_a_dropped_write_and_a_remote_restore_fire_with_no_hp_finding() {
    let mut ops = vec![Op::Create { dev: 0, file: 0 }];
    ops.extend(SETTLE);
    ops.push(Op::Checkpoint { dev: 0, gap: false });
    ops.extend(SETTLE);
    ops.extend([
        Op::SnapshotRemote,
        Op::DropWithReceipt,
        Op::Create { dev: 1, file: 1 },
    ]);
    ops.extend(SETTLE);
    ops.push(Op::Checkpoint { dev: 1, gap: false });
    ops.extend(SETTLE);
    ops.extend([
        Op::RestoreRemote,
        Op::Retry { dev: 0 },
        Op::Retry { dev: 1 },
    ]);
    ops.extend(SETTLE);
    ops.push(Op::Checkpoint { dev: 0, gap: false });
    ops.extend(SETTLE);
    let (_, summary, clean) = run(&ops, None);
    assert!(clean.is_empty(), "{clean:?}");
    let evidence = summary.history_proof.as_ref().unwrap();
    assert_eq!((evidence.counts.dropped, evidence.counts.restores), (1, 1));
    assert!(
        evidence.stated.iter().any(|said| said
            .tuple
            .as_ref()
            .is_some_and(|(version, _)| version.starts_with("restore1-"))),
        "a device was stated the restored vault"
    );
    assert!(appends(&summary) > 0, "History publishes");
}

#[test]
fn an_echo_of_a_first_create_is_read_and_not_excused() {
    let mut ops = vec![Op::Create { dev: 0, file: 0 }];
    ops.extend(SETTLE);
    ops.push(Op::Checkpoint { dev: 0, gap: false });
    ops.extend(SETTLE);
    ops.extend([Op::EpochBump, Op::Retry { dev: 0 }, Op::Retry { dev: 1 }]);
    ops.extend(SETTLE);
    ops.extend([
        Op::Contradict412 { kind: 2 },
        Op::Checkpoint { dev: 1, gap: false },
    ]);
    ops.extend(SETTLE);
    let (_, summary, clean) = run(&ops, None);
    assert!(clean.is_empty(), "{clean:?}");
    let evidence = summary.history_proof.as_ref().unwrap();
    assert!(
        evidence.appends.iter().any(|append| append.dev == 1),
        "device 1's checkpoint must publish"
    );
    assert!(evidence.echoed.is_empty(), "no echo after a lost send");
    let requests: Vec<bool> = evidence
        .blob_requests
        .iter()
        .filter(|request| request.dev == 1)
        .map(|request| request.create)
        .collect();
    assert_eq!(requests, [true, false, true, false]);
}

#[test]
fn every_receipt_lie_on_a_history_create_publishes_with_no_hp_finding() {
    for kind in 0..5 {
        let mut ops = vec![Op::Create { dev: 0, file: 0 }];
        ops.extend(SETTLE);
        ops.extend([
            Op::LyingReceipt { kind },
            Op::Checkpoint { dev: 0, gap: false },
        ]);
        ops.extend(SETTLE);
        let (_, summary, clean) = run(&ops, None);
        assert!(
            appends(&summary) > 0,
            "lie {kind}: the checkpoint must publish"
        );
        assert!(clean.is_empty(), "lie {kind}: {clean:?}");
        let misversioned = !summary
            .history_proof
            .as_ref()
            .unwrap()
            .misversioned
            .is_empty();
        assert_eq!(misversioned, kind == 4, "lie {kind}");
    }
}

#[test]
fn live_receipt_lies_raise_no_finding() {
    for seed in [10, 12] {
        let ops: Vec<Op> = scenarios::gen_ops_mix(seed, 80, scenarios::Mix::HistoryProof)
            .into_iter()
            .map(|op| match op {
                Op::LyingReceipt { .. } => op,
                other => scenarios::strip_proof_faults(&[other])[0],
            })
            .collect();
        let mut world = World::new_history_proof(seed, true);
        world.enable_read_path_checks();
        world.run(&ops);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(findings.is_empty(), "seed {seed}: {findings:?}");
    }
}

#[test]
fn a_door_rejected_receipt_states_nothing_to_the_oracle() {
    let mut ops = vec![
        Op::LyingReceipt { kind: 1 },
        Op::BigFile { dev: 0, file: 2 },
    ];
    ops.extend(SETTLE);
    ops.push(Op::Checkpoint { dev: 0, gap: false });
    ops.extend(SETTLE);
    let (_, summary, hp) = run(&ops, None);
    assert!(appends(&summary) > 0, "the checkpoint must publish");
    assert!(hp.is_empty(), "{hp:?}");
}

fn aged(file: Op, offset: i8, then: &[Op]) -> Vec<Op> {
    let mut ops = vec![file];
    ops.extend(SETTLE);
    ops.push(Op::Checkpoint { dev: 0, gap: false });
    ops.extend(SETTLE);
    ops.push(Op::AgeTo { dev: 0, offset });
    ops.extend(then);
    ops.push(Op::Checkpoint { dev: 0, gap: true });
    ops.extend(SETTLE);
    ops
}

const SMALL: Op = Op::Create { dev: 0, file: 0 };
const BIG: Op = Op::BigFile { dev: 0, file: 2 };

fn blob_requests_after(world: &World, from: usize) -> (usize, usize) {
    let evidence = world.history_proof_evidence().expect("the mix is on");
    let after = |create: bool| {
        evidence
            .blob_requests
            .iter()
            .filter(|seen| seen.dev == 0 && seen.op >= from && seen.create == create)
            .count()
    };
    (after(true), after(false))
}

#[test]
fn hp_promise_catches_a_proof_named_past_30_days() {
    let ops = aged(SMALL, 1, &[]);
    let (_, summary, clean) = run(&ops, None);
    assert!(appends(&summary) >= 2, "both checkpoints publish");
    assert!(clean.is_empty(), "{clean:?}");
    let (_, summary, planted) = run(&ops, Some(ProofPlant::IgnoreAge));
    assert!(appends(&summary) >= 2, "both checkpoints publish");
    assert!(planted.contains(&"HP-promise"), "{planted:?}");
}

#[test]
fn hp_promise_judges_age_by_the_writers_own_bytes() {
    let ops = aged(BIG, 1, &[]);
    let (_, summary, clean) = run(&ops, None);
    assert!(appends(&summary) >= 2, "both checkpoints publish");
    assert!(clean.is_empty(), "{clean:?}");
    let (_, _, planted) = run(&ops, Some(ProofPlant::IgnoreAge));
    assert!(planted.contains(&"HP-promise"), "{planted:?}");
}

#[test]
fn hp_promise_catches_a_named_blob_a_complete_listing_left_out() {
    let mut ops = vec![Op::Create { dev: 0, file: 0 }];
    ops.extend(SETTLE);
    ops.push(Op::Checkpoint { dev: 0, gap: false });
    ops.extend(SETTLE);
    ops.extend([
        Op::OmitDelete {
            file: 0,
            replay: false,
        },
        Op::ExpireCursors,
    ]);
    ops.extend(SETTLE);
    ops.push(Op::Create { dev: 0, file: 1 });
    ops.extend(SETTLE);
    ops.push(Op::Checkpoint { dev: 0, gap: false });
    ops.extend(SETTLE);
    let (_, summary, clean) = run(&ops, None);
    assert!(clean.is_empty(), "{clean:?}");
    let evidence = summary.history_proof.as_ref().unwrap();
    let mine: Vec<_> = evidence.appends.iter().filter(|a| a.dev == 0).collect();
    assert!(mine.len() >= 2, "both checkpoints publish");
    assert!(
        mine[0].named.intersection(&mine[1].named).next().is_some(),
        "the delta's cut names a blob of its parent's"
    );
    assert!(
        evidence
            .stated
            .iter()
            .any(|said| said.dev == 0 && said.tuple.is_none()),
        "the omission is stated"
    );
    let (_, _, planted) = run(&ops, Some(ProofPlant::KeepOmitted));
    assert!(planted.contains(&"HP-promise"), "{planted:?}");
}

#[test]
fn hp_live_catches_an_aged_proof_that_holds_history() {
    let ops = aged(SMALL, 0, &[]);
    let (_, _, clean) = run(&ops, None);
    assert!(clean.is_empty(), "{clean:?}");
    let (_, _, planted) = run(&ops, Some(ProofPlant::AgedHolds));
    assert!(planted.contains(&"HP-live"), "{planted:?}");
}

#[test]
fn the_age_boundary_names_a_proof_until_30_days_then_proves_it_again_by_one_read() {
    let cases = [
        (SMALL, -1, (0, 0)),
        (SMALL, 0, (0, 2)),
        (SMALL, 1, (0, 2)),
        (BIG, -1, (0, 0)),
        (BIG, 0, (0, 1)),
    ];
    for (file, offset, requests) in cases {
        let ops = aged(file, offset, &[]);
        let tail = SETTLE.len() + 1;
        let mut world = World::new_history_proof(SEED, true);
        world.run(&ops[..ops.len() - tail]);
        let from = world.op;
        world.run(&ops[ops.len() - tail..]);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let hp: Vec<_> = check(&summary, &world.keys)
            .into_iter()
            .filter(|finding| finding.check.starts_with("HP-"))
            .collect();
        assert!(hp.is_empty(), "{file:?} offset {offset}: {hp:?}");
        assert!(
            appends(&summary) >= 2,
            "{file:?} offset {offset}: both publish"
        );
        assert_eq!(
            blob_requests_after(&world, from),
            requests,
            "{file:?} offset {offset}"
        );
    }
}

#[test]
fn a_reply_landing_across_the_age_boundary_holds_nothing() {
    let ops = aged(SMALL, -2, &[Op::DelayReply { ms: 5 }]);
    let (world, summary, hp) = run(&ops, None);
    assert!(hp.is_empty(), "{hp:?}");
    assert!(appends(&summary) >= 2, "both checkpoints publish");
    assert!(
        world.devices[0]
            .engine
            .history_publish_hold(crate::model::Millis::from_u64(world.now))
            .is_none()
    );
}

#[test]
fn a_skewed_clock_ages_proofs_on_its_own_time() {
    for ms in [-90_000, 120_000] {
        let mut ops = vec![Op::ClockSkew { dev: 0, ms }];
        ops.extend(aged(SMALL, 1, &[]));
        let (_, summary, hp) = run(&ops, None);
        assert!(hp.is_empty(), "skew {ms}: {hp:?}");
        assert!(appends(&summary) >= 2, "skew {ms}: both publish");
        let mut late = vec![Op::ClockSkew { dev: 0, ms }];
        late.extend(aged(SMALL, 1, &[Op::TickDays { n: 1 }]));
        let (_, _, planted) = run(&late, Some(ProofPlant::IgnoreAge));
        assert!(planted.contains(&"HP-promise"), "skew {ms}: {planted:?}");
    }
}

#[test]
fn s_c3_a_reverted_tuple_is_disputed() {
    let ops = big_then(&[Op::RevertTuple {
        file: 0,
        reject: false,
    }]);
    let (world, summary, clean) = run(&ops, None);
    assert_eq!(world.remote.lies_told().0, 1, "told once");
    assert!(appends(&summary) > 0, "the checkpoint publishes");
    assert!(clean.is_empty(), "{clean:?}");
    let (_, _, planted) = run(&ops, Some(ProofPlant::NoDispute));
    assert!(planted.contains(&"HP-dispute"), "{planted:?}");
}

#[test]
fn s_c3_the_lies_mix_converges_with_no_finding() {
    let (seed, ops) = (0..16)
        .map(|seed| {
            (
                seed,
                crate::sim::gen_ops_mix(seed, 80, crate::sim::Mix::HistoryLies),
            )
        })
        .find(|(_, ops)| {
            ops.iter()
                .any(|op| matches!(op, Op::RevertTuple { reject: true, .. }))
        })
        .expect("a seed draws a rejected page");
    let mut world = World::new_history_proof(seed, true);
    world.enable_read_path_checks();
    world.run(&ops);
    let converged = world.quiesce();
    assert!(world.remote.lies_told().0 > 0, "lies told");
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn hp_marker_catches_a_forged_marker_timestamp() {
    let mut ops = vec![Op::BigFile { dev: 0, file: 2 }];
    ops.extend(SETTLE);
    ops.push(Op::TickDays { n: 1 });
    ops.push(Op::Checkpoint { dev: 0, gap: false });
    ops.extend(SETTLE);
    let (_, summary, clean) = run(&ops, None);
    assert!(appends(&summary) > 0, "the checkpoint must publish");
    assert!(clean.is_empty(), "{clean:?}");
    let (_, summary, planted) = run(&ops, Some(ProofPlant::ForgeMarkerTime));
    assert!(appends(&summary) > 0, "the planted checkpoint publishes");
    assert!(planted.contains(&"HP-marker"), "{planted:?}");
}

#[test]
fn hp_anchor_catches_vouching_from_a_pre_anchor_feed_without_a_listing() {
    let mut before_crash = vec![Op::Create { dev: 0, file: 0 }];
    before_crash.extend(SETTLE);
    before_crash.push(Op::Checkpoint { dev: 0, gap: false });
    before_crash.extend(SETTLE);
    before_crash.push(Op::Crash { dev: 0 });
    let mut after_crash = vec![Op::FeedReplay { file: 0 }, Op::FeedReplay { file: 1 }];
    after_crash.extend(SETTLE);
    after_crash.push(Op::Checkpoint { dev: 0, gap: true });
    after_crash.extend(SETTLE);

    let run_split = |plant: Option<ProofPlant>| {
        let mut world = World::new_history_proof(SEED, true);
        world.enable_read_path_checks();
        world.run(&before_crash);
        if let Some(plant) = plant {
            world.devices[0].engine.plant_proof_violation(plant);
        }
        world.run(&after_crash);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let hp: Vec<_> = check(&summary, &world.keys)
            .into_iter()
            .map(|f| f.check)
            .filter(|check| check.starts_with("HP-"))
            .collect();
        (summary, hp)
    };
    let (summary, clean) = run_split(None);
    assert!(appends(&summary) >= 2, "both checkpoints must publish");
    assert!(clean.is_empty(), "{clean:?}");
    let (summary, planted) = run_split(Some(ProofPlant::VouchWithoutAnchor));
    assert!(appends(&summary) >= 2, "the planted checkpoint publishes");
    assert!(planted.contains(&"HP-anchor"), "{planted:?}");
}

#[test]
fn hp_cost_restart_and_peer_marker_publish_with_zero_blob_requests() {
    let mut before_crash = vec![Op::Create { dev: 0, file: 0 }];
    before_crash.extend(SETTLE);
    before_crash.push(Op::Checkpoint { dev: 0, gap: false });
    before_crash.extend(SETTLE);
    before_crash.push(Op::Crash { dev: 0 });
    before_crash.extend(SETTLE);
    let mut after_crash = vec![Op::Checkpoint { dev: 0, gap: true }];
    after_crash.extend(SETTLE);

    let run_restart = |skip: bool| {
        let mut world = World::new_history_proof(SEED, true);
        world.enable_read_path_checks();
        world.run(&before_crash);
        if skip {
            world.devices[0]
                .engine
                .plant_proof_violation(ProofPlant::SkipVouching);
        }
        let from = world.op;
        world.run(&after_crash);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let hp: Vec<_> = check(&summary, &world.keys)
            .into_iter()
            .filter(|f| f.check.starts_with("HP-"))
            .collect();
        assert!(hp.is_empty(), "skip={skip}: {hp:?}");
        assert!(appends(&summary) >= 2, "skip={skip}: both publish");
        blob_requests_after(&world, from)
    };

    assert_eq!(
        run_restart(false),
        (0, 0),
        "restart with marked own head sends no blob requests"
    );
    let (creates, reads) = run_restart(true);
    assert!(
        creates > 0 && reads > 0,
        "without vouching, restart re-checks blobs: creates={creates} reads={reads}"
    );

    let mut peer_ops = vec![Op::Create { dev: 0, file: 0 }];
    peer_ops.extend(SETTLE);
    peer_ops.push(Op::Checkpoint { dev: 0, gap: false });
    peer_ops.extend(SETTLE);
    peer_ops.push(Op::Checkpoint { dev: 1, gap: false });
    peer_ops.extend(SETTLE);

    let peer_reqs = |skip_d1: bool| {
        let mut world = World::new_history_proof(SEED, true);
        world.enable_read_path_checks();
        if skip_d1 {
            world.devices[1]
                .engine
                .plant_proof_violation(ProofPlant::SkipVouching);
        }
        world.run(&peer_ops);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let hp: Vec<_> = check(&summary, &world.keys)
            .into_iter()
            .filter(|f| f.check.starts_with("HP-"))
            .collect();
        assert!(hp.is_empty(), "skip={skip_d1}: {hp:?}");
        let evidence = summary.history_proof.as_ref().unwrap();
        assert!(
            evidence.appends.iter().any(|a| a.dev == 1),
            "skip={skip_d1}: d1 publishes"
        );
        evidence.blob_requests.iter().filter(|r| r.dev == 1).count()
    };
    assert_eq!(peer_reqs(false), 0, "peer marker skips all blob requests");
    assert!(
        peer_reqs(true) > 0,
        "skipping vouching re-checks peer blobs"
    );
}

#[test]
fn b1_m3_pre_anchor_disputes_and_lost_anchor_retries_raise_no_finding() {
    for (mix, seed) in [
        (crate::sim::Mix::HistoryLies, 66),
        (crate::sim::Mix::HistoryProof, 217),
        (crate::sim::Mix::HistoryProof, 429),
    ] {
        let ops = crate::sim::gen_ops_mix(seed, 80, mix);
        let mut world = World::new_history_proof(seed, true);
        world.enable_read_path_checks();
        world.run(&ops);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(converged, "{mix:?} seed {seed}");
        assert!(findings.is_empty(), "{mix:?} seed {seed}: {findings:?}");
    }
}

#[test]
fn s_c3_a_get_at_another_version_publishes_with_no_hp_finding() {
    let ops = big_then(&[
        Op::WrongVersionGet { file: 0 },
        Op::TickDays { n: 31 },
        Op::Checkpoint { dev: 0, gap: false },
    ]);
    let (world, summary, clean) = run(&ops, None);
    assert!(
        world.remote.lies_told().1 > 0,
        "the GET was served at another version"
    );
    assert!(appends(&summary) > 0, "the checkpoint publishes");
    assert!(clean.is_empty(), "{clean:?}");
}

#[test]
fn issue_18_history_clock_seeds_147_331_467_pass_all_delays() {
    for seed in [147u64, 331, 467] {
        let ops = crate::sim::gen_ops_mix(seed, 80, crate::sim::Mix::HistoryClock);
        for delay in [0u64, 1_000, 61_000, 122_000] {
            let mut world = World::new_history_proof(seed, true);
            world.enable_clock_faults();
            world.enable_read_path_checks();
            world.run(&ops);
            if delay > 0 {
                world.advance(delay);
                world.settle();
            }
            let converged = world.quiesce();
            let summary = Summary::gather(&mut world, converged);
            let findings = check(&summary, &world.keys);
            assert!(converged, "seed {seed} delay {delay}");
            assert!(
                findings.is_empty(),
                "seed {seed} delay {delay}: {findings:?}"
            );
        }
    }
}

#[test]
fn hp_unique_catches_new_pub_id_on_restage_after_late_commit() {
    let mut ops = vec![Op::Create { dev: 0, file: 0 }];
    ops.extend(SETTLE);
    ops.push(Op::DelayHistoryAppend { lag: 7 });
    ops.push(Op::Checkpoint { dev: 0, gap: false });
    ops.push(Op::Edit { dev: 0, file: 0 });
    ops.extend(SETTLE);

    let (_, clean_summary, clean_hp) = run(&ops, None);
    let clean_ev = clean_summary.history_proof.as_ref().unwrap();
    let clean_d0: Vec<_> = clean_ev.appends.iter().filter(|a| a.dev == 0).collect();
    assert_eq!(
        clean_ev.counts.late_commits, 1,
        "delayed earlier attempt must commit late"
    );
    assert_eq!(
        clean_d0.len(),
        1,
        "clean engine publishes the checkpoint once despite late commit after restage"
    );
    assert!(clean_hp.is_empty(), "{clean_hp:?}");

    let (planted_world, planted_summary, planted_hp) =
        run(&ops, Some(ProofPlant::NewPubIdOnRestage));
    let planted_ev = planted_summary.history_proof.as_ref().unwrap();
    let planted_d0: Vec<_> = planted_ev.appends.iter().filter(|a| a.dev == 0).collect();
    assert_eq!(planted_ev.counts.late_commits, 1);
    assert_eq!(
        planted_d0.len(),
        2,
        "planted regression must store a duplicate append"
    );
    let distinct_pub_ids: BTreeSet<[u8; 16]> = planted_d0.iter().filter_map(|a| a.pub_id).collect();
    assert_eq!(
        distinct_pub_ids.len(),
        2,
        "the two stored appends carry distinct pub_ids, so only the independent check catches it"
    );
    assert_eq!(planted_hp, ["HP-unique"]);
    let unique_details: Vec<_> = check(&planted_summary, &planted_world.keys)
        .into_iter()
        .filter(|f| f.check == "HP-unique")
        .map(|f| f.detail)
        .collect();
    assert!(
        unique_details
            .iter()
            .all(|d| d.contains("same staged checkpoint")),
        "must fail on the independent staged-checkpoint check, not pub_id: {unique_details:?}"
    );
}

#[test]
fn history_proof_mix_exercises_history_late_commits_with_no_findings() {
    let mut late_commits = 0u64;
    for seed in 0..16u64 {
        let ops = scenarios::gen_ops_mix(seed, 80, scenarios::Mix::HistoryProof);
        let mut world = World::new_history_proof(seed, true);
        world.enable_read_path_checks();
        world.run(&ops);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(converged, "seed {seed}");
        assert!(findings.is_empty(), "seed {seed}: {findings:?}");
        late_commits += summary.history_proof.as_ref().unwrap().counts.late_commits;
    }
    assert!(
        late_commits > 0,
        "randomized HistoryProof mix must actively land delayed History appends"
    );
}
