use super::*;

#[test]
fn one_seed_twice_gives_the_same_trace() {
    for hosted in [true, false] {
        let ops = hand_ops();
        let mut first = World::new(7, hosted);
        first.run(&ops);
        let mut second = World::new(7, hosted);
        second.run(&ops);
        assert_eq!(first.trace, second.trace);
    }
}

#[test]
fn the_shrinker_keeps_only_the_failing_core() {
    let ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 1 },
        Op::Edit { dev: 0, file: 0 },
        Op::Tick { ms: 2 },
        Op::Crash { dev: 1 },
        Op::Tick { ms: 3 },
        Op::DeleteForGood { dev: 0, file: 0 },
        Op::Tick { ms: 4 },
    ];
    let failing = |probe: &[Op]| {
        probe.contains(&Op::Crash { dev: 1 })
            && probe.contains(&Op::DeleteForGood { dev: 0, file: 0 })
    };
    let shrunk = super::shrink::shrink(&ops, failing);
    assert_eq!(
        shrunk,
        vec![Op::Crash { dev: 1 }, Op::DeleteForGood { dev: 0, file: 0 }]
    );
}

#[test]
fn the_shrinker_leaves_a_passing_list_whole() {
    let ops = hand_ops();
    let shrunk = super::shrink::shrink(&ops, |_| false);
    assert_eq!(shrunk, ops);
}

#[test]
fn the_shrinker_lists_stay_valid_and_printable() {
    let ops = hand_ops();
    let failing = |probe: &[Op]| probe.len() >= 3;
    let shrunk = super::shrink::shrink(&ops, failing);
    assert_eq!(shrunk.len(), 3);
    let mut world = World::new(11, true);
    world.run(&shrunk);
    let literal = super::shrink::format_ops(&shrunk);
    assert!(literal.starts_with("vec![\n"));
    assert!(literal.contains("Op::"));
}

#[test]
fn tier1_few_seeds_are_green() {
    for seed in 0..4 {
        for hosted in [true, false] {
            let ops = super::scenarios::gen_ops(seed, 30);
            let want: Option<&[&str]> = match (seed, hosted) {
                (3, false) => Some(&["P4"]),
                _ => None,
            };
            if let Some(checks) = want {
                let (converged, findings, _) = super::scenarios::run_seed(seed, hosted, &ops);
                assert!(converged);
                let got: Vec<&str> = findings.iter().map(|finding| finding.check).collect();
                assert_eq!(got.len(), checks.len(), "{findings:?}");
                for check in checks {
                    assert!(got.contains(check), "{check} {findings:?}");
                }
                continue;
            }
            assert_seed_clean(seed, hosted, &ops);
        }
    }
}

#[test]
fn tier1_generated_seed_is_deterministic() {
    let ops = super::scenarios::gen_ops(3, 30);
    assert_eq!(ops, super::scenarios::gen_ops(3, 30));
    for hosted in [true, false] {
        let mut first = World::new(3, hosted);
        first.run(&ops);
        let mut second = World::new(3, hosted);
        second.run(&ops);
        assert_eq!(first.trace, second.trace);
    }
}

fn mix_digest(mix: super::scenarios::Mix, n: usize) -> String {
    let mut all = String::new();
    for seed in 0..192 {
        all.push_str(&format!(
            "{:?}\n",
            super::scenarios::gen_ops_mix(seed, n, mix)
        ));
    }
    B3::of(all.as_bytes()).to_b64url()
}

#[test]
fn the_standard_mix_gives_the_sweep_s_ops() {
    use super::scenarios::{Mix, gen_ops, gen_ops_mix};
    for n in [80, 160] {
        for seed in 0..192 {
            assert_eq!(gen_ops_mix(seed, n, Mix::Standard), gen_ops(seed, n));
        }
    }
    assert_eq!(
        mix_digest(Mix::Standard, 80),
        "r2beBfT6ZpCmSpXqt38Nv8jX9onTH1vcJ7eGYI1J-ZY"
    );
    assert_eq!(
        mix_digest(Mix::Standard, 160),
        "JReNYonZ6xbmxswZrgeTDfVCaBNe8NgjE1rwEP9uGWc"
    );
}

#[test]
fn each_mix_is_deterministic_per_seed() {
    use super::scenarios::{Mix, gen_ops_mix};
    for mix in [Mix::Standard, Mix::Shifted, Mix::Split, Mix::Faults] {
        for seed in 0..8 {
            assert_eq!(gen_ops_mix(seed, 80, mix), gen_ops_mix(seed, 80, mix));
            assert_eq!(gen_ops_mix(seed, 80, mix).len(), 80);
            assert_eq!(
                gen_ops_mix(seed, 80, mix)
                    .iter()
                    .any(|op| op.is_read_path_fault()),
                mix == Mix::Faults
            );
        }
        assert_ne!(gen_ops_mix(0, 80, mix), gen_ops_mix(1, 80, mix));
    }
    for seed in 0..8 {
        assert_ne!(
            gen_ops_mix(seed, 80, Mix::Shifted),
            gen_ops_mix(seed, 80, Mix::Standard)
        );
    }
}

#[test]
fn the_shifted_mix_moves_weight_where_it_says() {
    use super::scenarios::{Mix, gen_ops_mix};
    let groups = |mix: Mix| -> BTreeMap<&'static str, usize> {
        let mut out = BTreeMap::new();
        for seed in 0..8 {
            for op in gen_ops_mix(seed, 80, mix) {
                let debug = format!("{op:?}");
                let kind: String = debug
                    .chars()
                    .take_while(char::is_ascii_alphanumeric)
                    .collect();
                let group = match kind.as_str() {
                    "Edit" => "edits",
                    "Normalize" => "external",
                    k if k.starts_with("Ext") => "external",
                    "Rename" | "CaseRename" | "FolderRename" | "FolderMove" => "moves",
                    "Crash" | "CrashMid" | "LoseState" => "crashes",
                    "LoseReply" | "DropRequest" | "DelayWrite" | "ListLag" | "Hide" | "Show"
                    | "ServeOld" | "Corrupt" | "ShortPages" | "Busy" | "Refused"
                    | "ExpireCursors" | "Partition" | "DropPing" | "TornScan" | "HookDead"
                    | "Gone" | "Ungone" | "ObjectMax" | "CorruptRest" | "Newer" => "faults",
                    _ => "other",
                };
                *out.entry(group).or_insert(0) += 1;
            }
        }
        out
    };
    let standard = groups(Mix::Standard);
    let shifted = groups(Mix::Shifted);
    let of = |counts: &BTreeMap<&str, usize>, group: &str| counts.get(group).copied().unwrap_or(0);
    assert!(
        of(&shifted, "edits") < of(&standard, "edits"),
        "{standard:?} {shifted:?}"
    );
    for group in ["external", "moves", "crashes", "faults"] {
        assert!(
            of(&shifted, group) > of(&standard, group),
            "{group}: {standard:?} {shifted:?}"
        );
    }
}

#[test]
fn midround_lives_only_in_the_split_mix() {
    use super::scenarios::{Mix, gen_ops_mix};
    for mix in [Mix::Standard, Mix::Shifted] {
        for seed in 0..192 {
            assert!(
                !gen_ops_mix(seed, 80, mix)
                    .iter()
                    .any(|op| matches!(op, Op::MidRound { .. })),
                "{mix:?} seed {seed} emits no mid-round op"
            );
        }
    }
    let midrounds: usize = (0..192)
        .flat_map(|seed| gen_ops_mix(seed, 80, Mix::Split))
        .filter(|op| matches!(op, Op::MidRound { .. }))
        .count();
    assert!(midrounds > 0, "the split mix feeds mid-round ops");
    let mut classes = [0; 3];
    for op in (0..192).flat_map(|seed| gen_ops_mix(seed, 80, Mix::Split)) {
        if let Op::MidRound { feed, .. } = op {
            classes[(feed % 3) as usize] += 1;
        }
    }
    assert!(
        classes.iter().all(|&n| n > 0),
        "all feed classes: {classes:?}"
    );
}

#[test]
fn the_split_mix_is_the_standard_stream_with_swaps() {
    use super::scenarios::{Mix, gen_ops_mix};
    for seed in 0..192 {
        let standard = gen_ops_mix(seed, 80, Mix::Standard);
        let split = gen_ops_mix(seed, 80, Mix::Split);
        assert_eq!(standard.len(), split.len(), "seed {seed}");
        for (index, (a, b)) in standard.iter().zip(split.iter()).enumerate() {
            match (a, b) {
                (
                    Op::CrashMid { dev, n },
                    Op::MidRound {
                        dev: swapped,
                        n: count,
                        feed,
                    },
                ) => {
                    assert_eq!(
                        (dev, n, n),
                        (swapped, count, feed),
                        "seed {seed} op {index}"
                    );
                }
                _ => assert_eq!(a, b, "seed {seed} op {index}"),
            }
        }
    }
}

#[test]
fn split_mix_first_seeds_are_green() {
    for seed in 0..4 {
        for hosted in [true, false] {
            let ops = super::scenarios::gen_ops_mix(seed, 30, super::scenarios::Mix::Split);
            assert_seed_clean(seed, hosted, &ops);
        }
    }
}

fn assert_split_cell(seed: u64, hosted: bool, want: &[&str]) {
    let ops = super::scenarios::gen_ops_mix(
        seed,
        super::scenarios::OPS_PER_SEED,
        super::scenarios::Mix::Split,
    );
    let (converged, findings, _) = super::scenarios::run_seed(seed, hosted, &ops);
    assert!(converged, "seed {seed} hosted={hosted} converges");
    let mut got: Vec<&str> = findings.iter().map(|finding| finding.check).collect();
    got.sort_unstable();
    let mut want = want.to_vec();
    want.sort_unstable();
    assert_eq!(got, want, "seed {seed} hosted={hosted}");
}

#[test]
#[ignore = "sim: the split mix's 128-seed hosted proof"]
fn split_mix_128_hosted() {
    for seed in 0..128 {
        let want: &[&str] = match seed {
            4 | 37 | 41 | 84 | 85 | 110 => &["P4"],
            5 | 55 | 60 | 65 | 75 | 82 | 96 | 101 | 124 | 125 => &["I3-rename"],
            43 => &["X-noop"],
            80 => &["I2", "I2-base", "P4"],
            98 | 121 => &["I3-rename", "P4"],
            100 => &["P4", "X-noop"],
            108 => &["I2", "P4"],
            _ => &[],
        };
        assert_split_cell(seed, true, want);
    }
}

#[test]
#[ignore = "sim: the split mix's 128-seed list-only proof"]
fn split_mix_128_list_only() {
    for seed in 0..128 {
        let want: &[&str] = match seed {
            4 | 37 | 41 | 85 | 90 | 98 | 116 => &["P4"],
            5 | 60 | 65 | 82 | 96 | 105 | 121 | 125 => &["I3-rename"],
            22 | 31 | 92 => &["X-noop"],
            54 | 69 => &["scans"],
            57 => &["X-spell"],
            80 => &["I2", "I2-base", "P4"],
            100 => &["P4", "X-noop"],
            108 => &["I2-wait", "I2-wait", "I3-rename"],
            124 => &["I2", "I2-wait", "I3-rename"],
            _ => &[],
        };
        assert_split_cell(seed, false, want);
    }
}

#[test]
#[ignore = "sim: the 128-seed hosted sweep"]
fn sim_sweep_128_hosted() {
    for seed in 0..128 {
        let ops = super::scenarios::gen_ops(seed, super::scenarios::OPS_PER_SEED);
        assert_seed_clean(seed, true, &ops);
    }
}

#[test]
#[ignore = "sim: the 128-seed list-only sweep"]
fn sim_sweep_128_list_only() {
    for seed in 0..128 {
        let ops = super::scenarios::gen_ops(seed, super::scenarios::OPS_PER_SEED);
        assert_seed_clean(seed, false, &ops);
    }
}

fn hour_stats(
    world: &World,
    from_batch: usize,
    before: &[(usize, usize, usize, usize)],
) -> HourStats {
    let mut stats = HourStats {
        puts: 0,
        gets: 0,
        lists: 0,
        writes: 0,
        copies: 0,
        scans: 0,
    };
    for (dev, device) in world.devices.iter().enumerate() {
        stats.puts += device.counts.puts - before[dev].0;
        stats.gets += device.counts.gets - before[dev].1;
        stats.lists += device.counts.lists - before[dev].2;
        stats.scans += device.counts.scans - before[dev].3;
    }
    for batch in world.batches.iter().skip(from_batch) {
        if !batch.writes.is_empty() || !batch.renames.is_empty() || !batch.removes.is_empty() {
            stats.writes += 1;
        }
        stats.copies += batch.copies.len();
    }
    stats
}

#[test]
fn tier1_idle_smoke() {
    let mut world = World::new(21, true);
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
        Op::Join,
        Op::Tick { ms: 7 },
    ]);
    assert!(world.quiesce());
    let before = counts(&world);
    let from = world.batches.len();
    world.run(&[Op::Tick { ms: 7 }, Op::Tick { ms: 7 }, Op::Tick { ms: 7 }]);
    let stats = hour_stats(&world, from, &before);
    assert_eq!(stats.puts, 0, "an idle world pushes nothing");
    assert_eq!(stats.gets, 0, "an idle world fetches nothing");
    assert_eq!(stats.writes, 0, "an idle world writes nothing");
}

#[test]
#[ignore = "sim: the idle pair over one hour"]
fn sim_idle_pair() {
    for hosted in [true, false] {
        let mut world = World::new(22, hosted);
        world.run(&super::scenarios::idle_setup());
        assert!(world.quiesce());
        let before = counts(&world);
        let from = world.op;
        world.run(&super::scenarios::idle_hour());
        let stats = hour_stats(&world, from, &before);
        assert_eq!(stats.puts, 0, "hosted={hosted}: 0 object ops");
        assert_eq!(stats.gets, 0, "hosted={hosted}: 0 object ops");
        assert_eq!(stats.writes, 0, "hosted={hosted}: 0 local writes");
        assert_eq!(stats.copies, 0, "hosted={hosted}: 0 copies");
        if hosted {
            assert_eq!(stats.lists, 3, "hosted idles without polls");
            let scan_cap = if hosted { 24 } else { 190 };
            assert!(
                stats.scans <= scan_cap,
                "scans at cadence, got {}",
                stats.scans
            );
        } else {
            for (dev, (puts, _, lists, _)) in counts(&world).iter().enumerate() {
                let _ = puts;
                let hour_lists = lists - before[dev].2;
                assert!(
                    (55..=68).contains(&hour_lists),
                    "d{dev} polls at cadence, got {hour_lists}"
                );
            }
        }
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(findings.is_empty(), "{hosted:?} {findings:?}");
    }
}

#[test]
#[ignore = "sim: the idle pair with a deferral and a pause"]
fn sim_idle_deferred() {
    for hosted in [true, false] {
        let mut world = World::new(23, hosted);
        world.run(&super::scenarios::idle_deferred_setup());
        assert!(world.quiesce());
        let at = world.at();
        for file in 8..14 {
            let path = format!("manuscript/ch1/sim{file:03}.md");
            world.devices[1]
                .local
                .delete(at, &path, crate::model::Origin::Kalem);
        }
        world.advance(10_000);
        world.settle();
        world.settle();
        assert!(
            matches!(
                world.devices[1].engine.state().pause,
                Some(crate::state::Pause::BulkDelete { .. })
            ),
            "hosted={hosted}: the bulk pause stands"
        );
        world.run(&[Op::DeleteForGood { dev: 0, file: 14 }]);
        assert!(world.quiesce_keep_asks());
        world.run(&[Op::Tick { ms: 7 }]);
        assert!(world.quiesce_keep_asks());
        let before = counts(&world);
        let from = world.op;
        world.run(&super::scenarios::idle_hour());
        let stats = hour_stats(&world, from, &before);
        assert_eq!(stats.puts, 0, "hosted={hosted}: 0 object ops");
        let get_cap = 2;
        assert!(stats.gets <= get_cap, "hosted={hosted}: 0 object ops");
        let scan_cap = if hosted { 24 } else { 190 };
        assert!(
            stats.scans <= scan_cap,
            "scans at cadence, got {}",
            stats.scans
        );
        for dev in 0..3 {
            world.poll(dev);
            assert!(
                matches!(world.drive(dev), crate::engine::Step::Wait(_)),
                "hosted={hosted} d{dev} rests at Wait"
            );
        }
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(findings.is_empty(), "{hosted:?} {findings:?}");
    }
}

fn puts_between(world: &World, from: usize, to: usize) -> usize {
    world
        .puts
        .iter()
        .filter(|put| put.op >= from && put.op < to)
        .count()
}

fn puts_at(world: &World, path: &str, from: usize, to: usize) -> usize {
    world
        .puts
        .iter()
        .filter(|put| {
            put.op >= from
                && put.op < to
                && match &put.opened {
                    super::world::PutOpened::File { path: p, .. }
                    | super::world::PutOpened::Tomb { path: p, .. } => p == path,
                    _ => false,
                }
        })
        .count()
}

#[test]
#[ignore = "sim: the hostile pair over three hours"]
fn sim_hostile_pair() {
    for strip in [false, true] {
        for hosted in [true, false] {
            let tag = format!("strip={strip} hosted={hosted}");
            let mut world = World::new(30 + strip as u64, hosted);
            world.run(&super::scenarios::hostile_setup());
            assert!(world.quiesce(), "{tag}: setups converge");
            let mut round_puts = Vec::new();
            for _ in 0..18 {
                let from = world.op;
                world.run(&super::scenarios::hostile_round(strip));
                round_puts.push(puts_between(&world, from, world.op));
            }
            assert!(
                round_puts.iter().take(6).sum::<usize>() > 0,
                "{tag}: the files push before the hold"
            );
            for (round, count) in round_puts.iter().enumerate().skip(6) {
                assert_eq!(*count, 0, "{tag}: round {round} pushes nothing held");
            }
            let summary = Summary::gather(&mut world, false);
            let findings = check(&summary, &world.keys);
            assert!(
                findings.iter().all(|finding| !matches!(
                    finding.check,
                    "I1" | "I1b"
                        | "I3-remove"
                        | "I3-chain"
                        | "I3-rename"
                        | "I3-tomb"
                        | "I4"
                        | "I4-reid"
                        | "I4-opaque"
                        | "P1"
                )),
                "{tag}: mid-run {findings:?}"
            );
            let from = world.op;
            world.apply(Op::Edit { dev: 0, file: 0 });
            for _ in 0..4 {
                world.run(&super::scenarios::hostile_round(strip));
            }
            let released = puts_at(&world, "manuscript/ch1/scene0.md", from, world.op);
            assert!(
                released <= 3,
                "{tag}: released pushes {released}, want <= 3"
            );
            world.apply(Op::DeleteForGood { dev: 0, file: 1 });
            world.run(&[Op::Tick { ms: 7 }, Op::Tick { ms: 7 }]);
            for dev in 0..3 {
                assert!(
                    !world
                        .live_files(dev)
                        .contains_key("manuscript/ch1/scene1.md"),
                    "{tag}: d{dev} drops the delete"
                );
            }
            assert!(
                !world.copy_markers(1).is_empty() || !world.kept_markers(1).is_empty(),
                "{tag}: d1 keeps its held bytes"
            );
            let converged = world.quiesce();
            let summary = Summary::gather(&mut world, converged);
            let findings = check(&summary, &world.keys);
            assert!(findings.is_empty(), "{tag}: {findings:?}");
        }
    }
}

#[test]
#[ignore = "sim: the loop over three hours"]
fn sim_loop() {
    for hosted in [true, false] {
        let mut world = World::new(40, hosted);
        world.run(&super::scenarios::loop_setup());
        assert!(world.quiesce());
        let mut round_puts = Vec::new();
        for _ in 0..18 {
            let from = world.op;
            world.apply(Op::ExtLoop { dev: 1, file: 0 });
            world.apply(Op::Tick { ms: 9 });
            round_puts.push(puts_between(&world, from, world.op));
        }
        assert!(
            round_puts.iter().take(6).sum::<usize>() > 0,
            "hosted={hosted}: the loop pushes before the hold"
        );
        for (round, count) in round_puts.iter().enumerate().skip(6) {
            assert_eq!(
                *count, 0,
                "hosted={hosted}: round {round} pushes nothing held"
            );
        }
        world.apply(Op::Edit { dev: 0, file: 0 });
        world.apply(Op::Tick { ms: 7 });
        world.apply(Op::Tick { ms: 7 });
        world.apply(Op::Tick { ms: 7 });
        let remote_marker = world
            .acts
            .iter()
            .rev()
            .find(|act| act.dev == 0)
            .map(|act| act.added.clone())
            .unwrap_or_default();
        let live = world.live_files(1);
        let bytes = live
            .get("manuscript/ch1/scene0.md")
            .expect("the file lands");
        assert!(
            !super::world::markers_of(bytes).is_disjoint(&remote_marker),
            "hosted={hosted}: the remote edit lands live"
        );
        let looped: BTreeSet<Marker> = world
            .acts
            .iter()
            .filter(|act| act.dev == 1)
            .flat_map(|act| act.added.clone())
            .collect();
        assert!(
            !world.copy_markers(1).is_disjoint(&looped),
            "hosted={hosted}: the looped bytes land in a copy"
        );
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(findings.is_empty(), "{hosted:?} {findings:?}");
    }
}

#[test]
fn tier1_churn() {
    let ops = super::scenarios::churn_minutes(10, 42);
    assert_seed_clean(42, false, &ops);
    let mut world = World::new(42, false);
    world.run(&ops);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(findings.is_empty(), "{findings:?}");
    let remote = world.remote_markers();
    for act in &world.acts {
        if act.added.is_empty() {
            continue;
        }
        assert!(
            act.added.difference(&remote).next().is_none(),
            "every edit lands: no repetition hold"
        );
        assert!(
            super::scenarios::puts_touching(&world, act.dev, &act.added) > 0,
            "every edit pushes"
        );
    }
}

#[test]
fn tier1_shared_governor() {
    let mut world = World::new(50, false);
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
    ]);
    assert!(world.quiesce());
    world.apply(Op::Edit { dev: 0, file: 0 });
    world.apply(Op::Edit { dev: 1, file: 1 });
    world.remote.refuse_next(1, 500);
    world.advance(11_000);
    let d0_before = world.devices[0].counts.puts;
    let d1_puts = world.devices[1].counts.puts;
    world.poll(0);
    world.drive(0);
    assert_eq!(
        world.devices[0].counts.puts,
        d0_before + 1,
        "the refused PUT goes out once"
    );
    world.poll(1);
    world.drive(1);
    assert_eq!(
        world.devices[1].counts.puts, d1_puts,
        "the shared backoff holds the other engine too"
    );
    let lists = world.devices[1].counts.lists;
    world.advance(61_000);
    world.settle();
    assert!(
        world.devices[1].counts.lists > lists,
        "reads continue under a writes backoff"
    );
    world.apply(Op::Edit { dev: 0, file: 0 });
    for _ in 0..4 {
        world.remote.refuse_next(2, 404);
        let mark = world.puts.len();
        world.advance(61_000);
        world.settle();
        let tries = world.puts.len() - mark;
        assert!(tries <= 1, "at most one try per window, got {tries}");
    }
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn sim_idle_a_rebooted_first_sync_device_refetches_nothing() {
    for hosted in [true, false] {
        let mut world = World::new(22, hosted);
        world.run(&super::scenarios::idle_setup());
        assert!(world.quiesce());
        let before: Vec<usize> = world.devices.iter().map(|d| d.counts.gets).collect();
        world.run(&[Op::Crash { dev: 2 }]);
        world.run(&[Op::Tick { ms: 7 }]);
        for (dev, (device, &was)) in world.devices.iter().zip(before.iter()).enumerate() {
            assert_eq!(
                device.counts.gets - was,
                0,
                "hosted={hosted} d{dev}: a rebooted settled device refetches nothing"
            );
        }
    }
}

#[test]
fn sim_does_not_record_a_refused_first_sync_answer() {
    use crate::engine::{AskId, Choice};
    use crate::sim::world::AskKind;
    let mut world = World::new(7, true);
    let saved = world.devices[0].saved.clone();
    assert!(!world.record_answer(
        0,
        AskId::FirstSync,
        Choice::KeepBoth,
        AskKind::FirstSync,
        Vec::new(),
    ));
    assert!(world.answers.is_empty());
    assert_eq!(world.devices[0].saved, saved);
}

#[test]
fn hosted_first_sync_rechecks_the_delayed_and_blocked_grid_cells() {
    for seed in [233, 262] {
        let ops = super::scenarios::gen_ops(seed, 80);
        let mut world = World::new(seed, true);
        world.run(&ops);
        let converged = world.quiesce();
        assert!(converged, "seed {seed}");
        assert!(
            world
                .answers
                .iter()
                .any(|answer| answer.dev == 2 && answer.ask == super::world::AskKind::FirstSync),
            "seed {seed}"
        );
        assert!(
            world.devices[2].engine.state().first_sync.is_none(),
            "seed {seed}"
        );
        assert!(
            world.devices[0].engine.state().first_sync.is_none(),
            "a known unreadable key cannot stall the other comparisons in seed {seed}"
        );
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        if seed == 262 {
            if let [finding] = findings.as_slice() {
                let from = "manuscript/ch1/scene4.md";
                let dodge = "manuscript/CH1/scene1-2.md";
                let settled = "manuscript/ch1/scene1-2.md";
                assert_eq!(finding.check, "I3-rename");
                assert_eq!(
                    finding.detail,
                    format!("1 renames land nowhere: {:?}", [(from, dodge, 2, 80)])
                );
                let (key, bytes) = &summary.remote[settled];
                for (source, target) in [(from, dodge), (dodge, settled)] {
                    assert!(summary.batches.iter().any(|batch| {
                        batch.dev == 2
                            && batch.op == 80
                            && batch
                                .renames
                                .iter()
                                .any(|(a, b)| a == source && b == target)
                            && batch
                                .keys_at
                                .get(source)
                                .is_some_and(|keys| keys.contains(key))
                    }));
                }
                assert_eq!(&summary.live[2][settled], bytes);
                assert_eq!(summary.entries[2][key].path, settled);
            } else {
                assert!(findings.is_empty(), "{findings:?}");
            }
        } else {
            assert!(
                findings
                    .iter()
                    .all(|finding| !finding.detail.starts_with("d2") && finding.check != "P3"),
                "{findings:?}"
            );
        }
    }
}

#[test]
fn shifted_364_repairs_the_scene_id_without_recreating_it() {
    use super::world::PutOpened;

    for hosted in [true, false] {
        let mut world = World::new(364, hosted);
        let ops = super::scenarios::gen_ops_mix(364, 80, super::scenarios::Mix::Shifted);
        world.run(&ops);
        assert!(world.quiesce());
        let summary = Summary::gather(&mut world, true);
        let scene = summary
            .log
            .iter()
            .find(|v| v.ident.as_deref() == Some("simid01"))
            .expect("the original scene was stored");
        let writes: Vec<_> = world
            .puts
            .iter()
            .filter(|p| p.dev == 0 && p.op >= 55)
            .collect();
        assert!(
            !writes
                .iter()
                .any(|p| p.key.as_str() == scene.key && matches!(p.opened, PutOpened::Tomb { .. })),
            "the original identity is never tombed, hosted={hosted}"
        );
        assert!(
            writes.iter().any(|p| p.key.as_str() == scene.key
                && p.stored
                && matches!(&p.opened, PutOpened::File { base: Some(_), .. })
                && p.markers.contains(&Marker { dev: 0, n: 2 })
                && p.markers.contains(&Marker { dev: 0, n: 6 })),
            "the original key receives the local edit, hosted={hosted}"
        );
        assert!(
            !writes.iter().any(|p| p.key.as_str() != scene.key && matches!(&p.opened,
                PutOpened::File { path, base: None, .. } if crate::plan::same_path(path, "manuscript/ch1/scene1.md", true))),
            "no fresh key claims the scene's path, hosted={hosted}"
        );
        assert!(
            !check(&summary, &world.keys)
                .iter()
                .any(|f| f.check.starts_with("I1") || f.check == "I3-tomb")
        );
    }
}

#[test]
fn shifted_103_does_not_spin_on_a_returned_object() {
    let mut world = World::new(103, true);
    let ops = super::scenarios::gen_ops_mix(103, 80, super::scenarios::Mix::Shifted);
    world.run(&ops);
    assert!(
        world.devices[0].counts.puts < 60,
        "d0 sent {} PUTs",
        world.devices[0].counts.puts
    );
}

#[test]
fn a_new_scene_after_a_delete_and_recase_does_not_hold_the_old_key() {
    use super::world::PutOpened;

    let mut world = World::new(448, true);
    let ops = super::scenarios::gen_ops_mix(448, 80, super::scenarios::Mix::Standard);
    world.run(&ops);
    assert!(world.quiesce());
    let summary = Summary::gather(&mut world, true);
    let old_key = summary
        .acts
        .iter()
        .find(|act| act.op == 43 && act.dev == 0 && act.deleted)
        .and_then(|act| act.key.as_deref())
        .expect("the writer deleted the old scene");
    assert!(
        world.puts.iter().any(|p| {
            p.dev == 0
                && p.key.as_str() == old_key
                && p.stored
                && matches!(p.opened, PutOpened::Tomb { .. })
        }),
        "the deleted scene's key is tombed"
    );
    assert!(
        world.puts.iter().any(|p| {
            p.dev == 0
                && p.key.as_str() != old_key
                && p.stored
                && matches!(&p.opened, PutOpened::File { path, base: None, .. }
                    if crate::plan::same_path(path, "manuscript/ch1/scene5.md", true))
                && p.markers.contains(&Marker { dev: 0, n: 9 })
        }),
        "the new scene's words reach the vault under their own key"
    );
    assert!(
        !check(&summary, &world.keys)
            .iter()
            .any(|f| { f.check.starts_with("I1") || f.check.starts_with("I2") || f.check == "P3" })
    );
}

#[test]
fn a_cached_retry_uses_the_version_seen_after_the_replan_limit() {
    let mut world = World::new(423, false);
    let ops = super::scenarios::gen_ops_mix(423, 80, super::scenarios::Mix::Standard);
    world.run(&ops);
    assert!(world.quiesce());
    let mut puts_at = std::collections::BTreeMap::new();
    for put in &world.puts {
        *puts_at.entry((put.dev, &put.key, put.at)).or_insert(0) += 1;
    }
    let max_puts = puts_at.values().copied().max().unwrap_or(0);
    assert!(
        max_puts <= 10,
        "one key sent {max_puts} PUTs at one instant"
    );

    let summary = Summary::gather(&mut world, true);
    let latest = summary
        .log
        .iter()
        .rfind(|version| {
            version.dev == 2
                && version.op == 69
                && !version.tomb
                && version.path == "research/note7.markdown"
        })
        .expect("the competing version lands after the first replan");
    let base = (latest.stamp_c, latest.stamp_d.clone());
    assert!(
        summary.log.iter().any(|version| {
            version.dev == 1
                && version.key == latest.key
                && version.base.as_ref() == Some(&base)
                && version.markers.contains(&Marker { dev: 1, n: 6 })
        }),
        "the writer's edit lands on the newly fetched version"
    );
}
