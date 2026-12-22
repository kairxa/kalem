use super::*;

#[test]
fn s699_records_lost_and_answered_pages() {
    for hosted in [true, false] {
        let mut world = World::new(581, hosted);
        world.remote.set_partitioned(true);
        world.lose_state(0);
        world.drive(0);
        let lost = world.requests.last().expect("partitioned boot page");
        assert_eq!(lost.dev, 0);
        assert!(lost.listing && lost.lost, "hosted={hosted}");

        world.remote.set_partitioned(false);
        let start = world.requests.len();
        world.advance(61_000);
        world.drive(0);
        let answered = world.requests[start..]
            .iter()
            .find(|request| request.dev == 0)
            .expect("boot page after the partition lifts");
        assert!(answered.listing && !answered.lost, "hosted={hosted}");
    }
}

#[test]
fn s699_records_get_put_and_upload_as_non_pages() {
    use crate::{engine::Event, model::Lane};

    let mut world = World::new(581, true);
    world.remote.set_single_put_max(1_024);
    world.remote.set_part_size(1_024);
    world.crash(0);
    world.apply(Op::Create { dev: 0, file: 0 });
    world.advance(11_000);
    let mut get = false;
    let mut put = false;
    let mut upload = false;
    let mut drive = |world: &mut World, dev: usize| {
        for _ in 0..2000 {
            let start = world.requests.len();
            let counts = world.devices[dev].counts;
            if world.step(dev).is_some() {
                return;
            }
            let next = world.devices[dev].counts;
            if next.gets > counts.gets || next.puts > counts.puts || next.uploads > counts.uploads {
                let [request] = &world.requests[start..] else {
                    panic!("one invocation should record one request");
                };
                let lane = if next.gets > counts.gets {
                    Lane::Reads
                } else {
                    Lane::Writes
                };
                assert_eq!((request.dev, request.lane), (dev, lane));
                assert!(!request.listing, "GET, PUT and upload calls are not pages");
                get |= next.gets > counts.gets;
                put |= next.puts > counts.puts;
                upload |= next.uploads > counts.uploads;
            }
        }
        panic!("the world did not settle");
    };
    drive(&mut world, 0);
    let now = world.at();
    world.devices[1].engine.event(now, Event::RemoteMoved);
    world.advance(2_000);
    drive(&mut world, 1);
    world.apply(Op::BigFile { dev: 0, file: 0 });
    world.advance(11_000);
    drive(&mut world, 0);
    assert!(
        get && put && upload,
        "GET={get}, PUT={put}, upload={upload}"
    );
}

fn check_s699_seed_581(hosted: bool) {
    let path = "trash/scene2.md";
    let mut world = World::new(581, hosted);
    let ops = scenarios::gen_ops_mix(581, 80, scenarios::Mix::Standard);
    assert!(matches!(ops[54], Op::Partition { on: true }));
    assert!(matches!(ops[72], Op::Partition { on: false }));
    world.run(&ops);
    let converged = world.quiesce();
    assert!(converged, "hosted={hosted}");
    let mut summary = Summary::gather(&mut world, converged);
    assert!(
        summary
            .crashes
            .iter()
            .any(|row| row.dev == 0 && row.op == 55 && row.lost_state)
    );
    let delete = summary
        .acts
        .iter()
        .find(|act| act.dev == 0 && act.op == 58 && act.deleted && act.kalem && act.path == path)
        .expect("writer's delete after the reset");
    let key = delete.key.as_deref().expect("deleted scene key");

    let live = summary
        .puts
        .iter()
        .find(|put| {
            put.key == key && put.dev == 0 && put.op == 49 && put.stored && !put.tomb && !put.blob
        })
        .expect("original live version");
    assert!(
        !summary
            .puts
            .iter()
            .any(|put| put.key == key && put.stored && put.tomb)
    );
    let (live_key, bytes) = &summary.remote[path];
    assert_eq!(live_key, key);
    let hash = B3::of(bytes);
    assert_eq!(live.blake3, Some(hash));
    assert!(summary.batches.iter().any(|batch| {
        batch.dev == 0
            && batch.op >= delete.op
            && batch
                .writes
                .iter()
                .any(|(written, content, _)| written == path && *content == hash)
    }));

    let findings = check(&summary, &world.keys);
    assert!(!names(&findings, "P3"), "hosted={hosted}: {findings:?}");
    let mut window = summary
        .requests
        .iter_mut()
        .filter(|request| request.dev == 0 && (55..=delete.op).contains(&request.op));
    let request = window.next().expect("partitioned boot page");
    assert!(window.next().is_none(), "only one request in the window");
    assert_eq!(request.op, 55);
    assert!(request.listing && request.lost);
    request.lost = false;
    assert!(
        names(&check(&summary, &world.keys), "P3"),
        "hosted={hosted}"
    );
}

#[test]
fn s699_seed_581_hosted() {
    check_s699_seed_581(true);
}

#[test]
fn s699_seed_581_list_only() {
    check_s699_seed_581(false);
}

#[test]
fn the_answer_sweep_applies_each_choice_and_observes_protection() {
    use crate::engine::Choice;
    use crate::model::Origin;
    use crate::plan::FirstSyncAnswer;
    use crate::sim::world::AskKind;

    let path = "manuscript/ch1/scene0.md";
    for (answer, choice, refuse) in [
        (FirstSyncAnswer::UseSynced, Choice::UseSynced, false),
        (FirstSyncAnswer::UseThis, Choice::UseThis, false),
        (FirstSyncAnswer::UseSynced, Choice::UseSynced, true),
    ] {
        let mut world = World::new(7, true);
        world.run(&[Op::Create { dev: 0, file: 0 }, Op::Tick { ms: 7 }]);
        let synced = world.remote_files()[path].clone();
        world.apply(Op::Partition { on: true });
        world.apply(Op::Join);
        let ours = b"---\nid: local007\n---\nour copy\n".to_vec();
        let at = world.at();
        world.devices[2]
            .local
            .write(at, path, ours.clone(), Origin::Kalem);
        world.apply(Op::Partition { on: false });
        world.apply(Op::Tick { ms: 7 });
        if refuse {
            world.devices[2].local.fail_first_sync_protection();
        }
        assert!(world.answer_first_sync(answer));
        assert!(
            world.answers.iter().any(|row| {
                row.dev == 2 && row.ask == AskKind::FirstSync && row.choice == choice
            })
        );

        let counts = world.devices[2].counts;
        assert_eq!(
            counts.first_sync_staged > 0,
            answer == FirstSyncAnswer::UseThis
        );
        assert_eq!(counts.first_sync_protection_refused, usize::from(refuse));
        if refuse {
            assert_eq!(world.live_files(2)[path], ours);
        }

        assert!(world.quiesce());
        let expected = match answer {
            FirstSyncAnswer::UseThis => &ours,
            FirstSyncAnswer::UseSynced => &synced,
            FirstSyncAnswer::KeepBoth => unreachable!(),
        };
        assert_eq!(&world.live_files(2)[path], expected);
        assert_eq!(&world.remote_files()[path], expected);
    }
}

#[test]
fn a_missing_remote_vanish_does_not_repeat_another_keys_refused_put() {
    let mut world = World::new(690, true);
    let ops = scenarios::gen_ops_mix(690, 80, scenarios::Mix::Standard);
    world.run(&ops[..67]);
    let puts = world
        .puts
        .iter()
        .filter(|put| {
            put.dev == 1
                && put.op == 66
                && put.at == 146_000
                && !put.stored
                && matches!(
                    &put.opened,
                    world::PutOpened::File { path, .. } if path == "manuscript/CH1/scene3.md"
                )
        })
        .count();
    assert!(
        (1..=3).contains(&puts),
        "the missing scene1 cannot keep scene3's refused write armed: {puts} PUTs"
    );
}

#[test]
fn a_dodged_rewrite_does_not_give_its_id_to_a_new_file() {
    let mut world = World::new(134, true);
    world.run(&scenarios::gen_ops_mix(134, 80, scenarios::Mix::Standard));
    let path = "manuscript/ch1/scene0.md";
    assert!(world.batches.iter().any(|batch| {
        batch.dev == 1
            && batch.op == 34
            && batch
                .renames
                .iter()
                .any(|(from, to)| from == path && to == "manuscript/ch1/scene0-2.md")
    }));
    assert!(
        world
            .acts
            .iter()
            .any(|act| { act.dev == 1 && act.op == 35 && act.path == path && act.broke })
    );
    assert!(!world.batches.iter().any(|batch| {
        batch.dev == 1
            && batch
                .id_swaps
                .iter()
                .any(|(at, _, id)| at == path && id == "simid00")
    }));
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(converged && findings.is_empty(), "{findings:?}");
}

#[test]
fn a_locked_fresh_file_does_not_erase_dodge_evidence() {
    use crate::{engine::Event, local::LocalEvent, model::Origin};

    let mut world = World::new(134, true);
    let ops = scenarios::gen_ops_mix(134, 80, scenarios::Mix::Standard);
    world.run(&ops[..35]);
    let path = "manuscript/ch1/scene0.md";
    assert!(world.batches.iter().any(|batch| {
        batch.dev == 1 && batch.op == 34 && batch.renames.iter().any(|(from, _)| from == path)
    }));
    assert!(world.devices[1].local.get(path).is_none());
    let broken = b"~~~\nid: simid00\n~~~\nFresh words\n".to_vec();
    let now = world.at();
    world.devices[1]
        .local
        .write(now, path, broken.clone(), Origin::Other);
    let scans = world.devices[1].counts.scans;
    world.devices[1]
        .engine
        .event(now, Event::Local(LocalEvent::HookDead));
    world.apply(Op::ExtLock { dev: 1, file: 0 });
    assert!(world.devices[1].counts.scans > scans);
    assert_eq!(world.devices[1].local.get(path), Some(broken.as_slice()));

    let scans = world.devices[1].counts.scans;
    world.apply(Op::ExtUnlock { dev: 1, file: 0 });
    let now = world.at();
    world.devices[1].engine.event(
        now,
        Event::Local(LocalEvent::Changed {
            path: path.to_owned(),
            by: Origin::Other,
        }),
    );
    world.devices[1]
        .engine
        .event(now, Event::Local(LocalEvent::HookDead));
    world.drive(1);
    world.advance(11_000);
    world.drive(1);
    assert!(world.devices[1].counts.scans > scans);
    assert!(
        world
            .adoptions
            .iter()
            .any(|row| row.dev == 1 && row.path == path)
    );
    assert!(
        !world.batches.iter().any(|batch| {
            batch.dev == 1
                && batch
                    .id_swaps
                    .iter()
                    .any(|(at, _, id)| at == path && id == "simid00")
        }),
        "the new file must keep its own ID"
    );
}

#[test]
fn l32_seed_70_keeps_the_edits_on_dodged_collision_losers() {
    l32_seed_70(true);
}

#[test]
fn l32_seed_70_keeps_the_edits_without_write_epochs() {
    l32_seed_70(false);
}

fn l32_seed_70(epoch: bool) {
    let mut ops = scenarios::gen_ops_mix(70, 80, scenarios::Mix::Standard);
    if !epoch {
        ops.insert(46, Op::Retry { dev: 1 });
    }
    let mut world = World::new_with_epoch(70, true, epoch);
    world.run(&ops);
    world.advance(61_000);
    world.settle();
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(
        converged && findings.iter().all(|f| !matches!(f.check, "I1" | "I1c")),
        "epoch={epoch}: {findings:?}"
    );
}

#[test]
fn l32_seed_171_retires_the_confirmed_placement_receipt() {
    let ops = scenarios::gen_ops_mix(171, 80, scenarios::Mix::Standard);
    let mut world = World::new(171, false);
    world.run(&ops);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(
        converged && findings.iter().all(|f| f.check != "I2-wait"),
        "{findings:?}"
    );
}

#[test]
fn an_after_412_read_at_the_deadline_spends_the_hosted_recheck() {
    let mut world = World::new(298, true);
    let ops = scenarios::gen_ops_mix(298, 80, scenarios::Mix::Standard);
    world.run(&ops[..60]);
    let before = world.devices[2].counts;
    world.apply(ops[60]);
    let after = world.devices[2].counts;
    assert!(
        after.gets > before.gets,
        "the refused push followed with a GET"
    );
    world.run(&ops[61..]);
    world.advance(61_000);
    world.settle();
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(converged && findings.is_empty(), "{findings:?}");
    assert_eq!(
        after.lists, before.lists,
        "the deadline needs no extra feed"
    );
}

#[test]
fn frozen_case_placements_release_when_both_local_targets_are_vacated() {
    use crate::model::{Ident, IdentOf, Millis, Origin};
    use crate::state::PendingHold;

    for delay in [61_000, 122_000] {
        let mut world = World::new(568, false);
        world.run(&scenarios::gen_ops_mix(568, 80, scenarios::Mix::Standard));
        world.advance(delay);
        world.settle();
        assert!(world.quiesce());
        let paths = [
            (
                "manuscript/ch1/scene1.md",
                "manuscript/ch1/other1.md",
                "simid01",
            ),
            (
                "manuscript/ch1/scene3.md",
                "manuscript/ch1/other3.md",
                "simid03",
            ),
        ];
        let keys = paths.map(|(path, _, id)| {
            world
                .keys
                .key_of(path, &IdentOf::Id(Ident::parse(id).unwrap()))
        });
        for _ in 0..12 {
            world.advance(61_000);
            world.settle();
        }
        for key in &keys {
            let state = world.devices[1].engine.state();
            assert_eq!(state.pending[key].hold, Some(PendingHold::Frozen));
            assert!(state.entries[key].path.starts_with("manuscript/CH1/"));
        }
        let before = world.live_files(1);
        for (path, target, _) in paths {
            world.devices[1]
                .local
                .rename(Millis::from_u64(world.now), path, target, Origin::Kalem);
        }
        world.advance(61_000);
        world.settle();
        let after = world.live_files(1);
        let state = world.devices[1].engine.state();
        for ((path, target, _), key) in paths.into_iter().zip(keys) {
            assert!(!state.pending.contains_key(&key));
            assert_eq!(state.entries[&key].path, path);
            assert_eq!(after[target], before[path], "preserve the competing file");
        }
    }
}

#[test]
fn sim_hand_run_quiesces_clean() {
    for hosted in [true, false] {
        let mut world = World::new(7, hosted);
        world.run(&hand_ops());
        let converged = world.quiesce();
        assert!(converged);
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert_eq!(findings.len(), 1, "{hosted:?} {findings:?}");
        assert_eq!(findings[0].check, "I3-tomb", "{findings:?}");
    }
}

#[test]
fn sim_s1_blank_block_adopts() {
    let ops = vec![Op::ExtNew {
        dev: 0,
        file: 2,
        kind: 0,
    }];
    for hosted in [true, false] {
        assert_seed_clean(1, hosted, &ops);
    }
}

#[test]
fn sim_s2_broken_file_without_an_id_syncs_opaque() {
    let ops = vec![Op::ExtNew {
        dev: 1,
        file: 7,
        kind: 3,
    }];
    for hosted in [true, false] {
        assert_seed_clean(3, hosted, &ops);
    }
}

#[test]
fn sim_s3_superseded_pending_clears() {
    let ops = vec![
        Op::Edit { dev: 0, file: 7 },
        Op::Join,
        Op::Tick { ms: 8 },
        Op::Create { dev: 2, file: 7 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(3, hosted, &ops);
    }
}

#[test]
fn sim_s5_edit_after_case_only_rename_keeps_its_bytes() {
    let ops = vec![
        Op::ExtEdit { dev: 0, file: 1 },
        Op::FolderRename { dev: 0, folder: 0 },
        Op::ExtEdit { dev: 0, file: 1 },
    ];
    for hosted in [true, false] {
        let mut world = World::new(0, hosted);
        world.run(&ops);
        let live = world.live_files(0);
        let bytes = live
            .get("manuscript/CH1/scene1.md")
            .expect("the renamed file lives");
        let markers = super::world::markers_of(bytes);
        assert_eq!(
            markers,
            BTreeSet::from([Marker { dev: 0, n: 0 }, Marker { dev: 0, n: 1 }]),
            "hosted={hosted}: both edits survive the rename"
        );
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(findings.is_empty(), "hosted={hosted}: {findings:?}");
    }
}

#[test]
fn sim_s6_hosted_merges_a_folder_clash_after_its_grace() {
    let ops = vec![
        Op::Rename {
            dev: 0,
            file: 2,
            to: 4,
        },
        Op::Rename {
            dev: 1,
            file: 2,
            to: 2,
        },
    ];
    for hosted in [true, false] {
        assert_seed_clean(0, hosted, &ops);
    }
}

#[test]
fn sim_s7_trash_ops_leave_the_trash_root_without_a_folder_file() {
    s7_trash_ops_leave_the_trash_root_without_a_folder_file(true);
}

#[test]
fn sim_s7_list_only_trash_leaves_the_trash_root_without_a_folder_file() {
    s7_trash_ops_leave_the_trash_root_without_a_folder_file(false);
}

fn s7_trash_ops_leave_the_trash_root_without_a_folder_file(hosted: bool) {
    let ops = vec![
        Op::Join,
        Op::Create { dev: 2, file: 5 },
        Op::Create { dev: 0, file: 4 },
        Op::Trash { dev: 2, file: 5 },
        Op::Trash { dev: 0, file: 4 },
    ];
    let mut world = World::new(0, hosted);
    world.run(&ops);
    for (dev, device) in world.devices.iter().enumerate() {
        assert!(
            device.local.get("trash/_folder.yaml").is_none(),
            "hosted={hosted} dev={dev}: no Trash writes the trash root's folder file"
        );
    }
    for dev in [2, 0] {
        assert!(
            world.devices[dev]
                .local
                .get("manuscript/ch1/_folder.yaml")
                .is_some(),
            "hosted={hosted} dev={dev}: a real Trash touches the folder the scene left"
        );
    }
    let converged = world.quiesce();
    assert!(converged, "hosted={hosted}");
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(findings.is_empty(), "hosted={hosted} {findings:?}");
}

#[test]
fn sim_trash_of_a_missing_scene_writes_no_folder_file() {
    let ops = vec![Op::Join, Op::Trash { dev: 0, file: 4 }];
    for hosted in [true, false] {
        let mut world = World::new(0, hosted);
        world.run(&ops);
        assert!(
            world.devices[0]
                .local
                .get("manuscript/ch1/_folder.yaml")
                .is_none(),
            "hosted={hosted}: a no-op Trash touches no folder file"
        );
        assert!(
            world.devices[0].local.get("trash/_folder.yaml").is_none(),
            "hosted={hosted}: a no-op Trash never writes the trash root"
        );
    }
}

#[test]
fn sim_trash_and_restore_of_a_research_note_write_no_folder_file() {
    let ops = vec![
        Op::Create { dev: 0, file: 6 },
        Op::Trash { dev: 0, file: 6 },
        Op::Restore { dev: 0, file: 6 },
    ];
    for hosted in [true, false] {
        let mut world = World::new(0, hosted);
        world.run(&ops);
        assert!(
            world.devices[0].local.get("research/note6.md").is_some(),
            "hosted={hosted}: the note is back (setup)"
        );
        assert!(
            world.devices[0]
                .local
                .get("research/_folder.yaml")
                .is_none(),
            "hosted={hosted}: no research folder file from Trash or Restore"
        );
    }
}

#[test]
fn sim_restore_touches_the_folders_live_directory() {
    let ops = vec![
        Op::Create { dev: 1, file: 1 },
        Op::Create { dev: 1, file: 2 },
        Op::Trash { dev: 1, file: 1 },
        Op::FolderRename { dev: 1, folder: 0 },
        Op::Restore { dev: 1, file: 1 },
    ];
    for hosted in [true, false] {
        let mut world = World::new(0, hosted);
        world.run(&ops);
        assert!(
            world.devices[1]
                .local
                .get("manuscript/CH1/scene2.md")
                .is_some(),
            "hosted={hosted}: the folder reads CH1 (setup)"
        );
        let touched = world.devices[1]
            .local
            .get("manuscript/CH1/_folder.yaml")
            .map(|bytes| String::from_utf8_lossy(bytes).matches("# touched").count());
        assert_eq!(
            touched,
            Some(2),
            "hosted={hosted}: the Restore touches the live directory"
        );
        assert!(
            world.devices[1]
                .local
                .get("manuscript/ch1/_folder.yaml")
                .is_none(),
            "hosted={hosted}: no folder file at the stale spelling"
        );
    }
}

#[test]
fn sim_s8_create_race_loser_keeps_bytes_in_a_copy() {
    let ops = vec![
        Op::ExtEdit { dev: 0, file: 1 },
        Op::FolderRename { dev: 0, folder: 0 },
        Op::Create { dev: 0, file: 2 },
        Op::Create { dev: 1, file: 2 },
        Op::Rename {
            dev: 1,
            file: 2,
            to: 2,
        },
    ];
    for hosted in [true, false] {
        assert_seed_clean(0, hosted, &ops);
    }
}

#[test]
fn sim_s9_a_respelling_to_the_key_s_path_is_a_layout_move() {
    let ops = vec![
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
        Op::Edit { dev: 1, file: 1 },
        Op::FolderRename { dev: 0, folder: 0 },
        Op::Join,
        Op::Rename {
            dev: 2,
            file: 1,
            to: 0,
        },
    ];
    for hosted in [true, false] {
        assert_seed_clean(1, hosted, &ops);
    }
}

#[test]
fn sim_s10_a_late_joiner_keeps_a_new_file_it_never_held() {
    let ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Create { dev: 1, file: 1 },
        Op::Create { dev: 1, file: 4 },
        Op::Tick { ms: 7 },
        Op::Trash { dev: 0, file: 1 },
        Op::BigFile { dev: 2, file: 0 },
        Op::Tick { ms: 5 },
        Op::Trash { dev: 1, file: 0 },
        Op::Gone { file: 4 },
        Op::Join,
        Op::Edit { dev: 2, file: 4 },
        Op::ExtEdit { dev: 1, file: 0 },
        Op::Crash { dev: 1 },
        Op::ExtRename {
            dev: 2,
            file: 0,
            to: 2,
        },
    ];
    for hosted in [true, false] {
        assert_seed_clean(2, hosted, &ops);
    }
}

#[test]
fn sim_s11_a_merge_may_remove_a_copied_binder_file_it_never_synced() {
    let ops = vec![
        Op::Tick { ms: 7 },
        Op::Restore { dev: 0, file: 1 },
        Op::Join,
        Op::ExtNew {
            dev: 0,
            file: 7,
            kind: 2,
        },
        Op::Rename {
            dev: 0,
            file: 7,
            to: 3,
        },
        Op::CrashMid { dev: 0, n: 2 },
        Op::Rename {
            dev: 2,
            file: 5,
            to: 2,
        },
        Op::CrashMid { dev: 2, n: 1 },
        Op::Rename {
            dev: 1,
            file: 2,
            to: 2,
        },
        Op::Edit { dev: 2, file: 3 },
        Op::Gone { file: 0 },
        Op::Crash { dev: 1 },
        Op::Tick { ms: 4 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(2, hosted, &ops);
    }
}

#[test]
fn sim_s12_a_retry_reopens_a_corrupt_fetch() {
    let ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::Edit { dev: 0, file: 0 },
        Op::Corrupt { file: 0 },
        Op::Corrupt { file: 1 },
        Op::Corrupt { file: 2 },
        Op::Corrupt { file: 3 },
        Op::Tick { ms: 7 },
    ];
    for hosted in [true, false] {
        let mut world = World::new(3, hosted);
        world.run(&ops);
        assert!(
            world.devices[1]
                .engine
                .state()
                .pending
                .values()
                .any(|pending| matches!(pending.hold, Some(crate::state::PendingHold::Unopenable))),
            "hosted={hosted}: d1 waits on a corrupt fetch"
        );
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(converged && findings.is_empty(), "{hosted:?} {findings:?}");
    }
}

#[test]
fn sim_s13_a_held_broken_edit_keeps_its_stale_base() {
    let ops = vec![
        Op::Create { dev: 0, file: 6 },
        Op::Tick { ms: 7 },
        Op::ExtBreak {
            dev: 1,
            file: 6,
            variant: 4,
        },
        Op::Edit { dev: 1, file: 6 },
    ];
    assert_seed_clean(3, false, &ops);
}

#[test]
fn sim_s14_a_respelling_cites_its_key_s_tomb() {
    let ops = vec![
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
        Op::FolderRename { dev: 0, folder: 0 },
        Op::DeleteForGood { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(3, hosted, &ops);
    }
}

#[test]
fn sim_s15_quiescence_releases_a_413_park_by_clearing_the_max() {
    let ops = vec![
        Op::ObjectMax { on: true },
        Op::BigFile { dev: 0, file: 2 },
        Op::Tick { ms: 9 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(3, hosted, &ops);
    }
}

#[test]
fn sim_s16_a_delayed_write_confirms_its_copy() {
    let ops = vec![
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 4 },
        Op::DelayWrite { k: 0 },
        Op::DeleteForGood { dev: 0, file: 1 },
        Op::ExtStripId { dev: 1, file: 1 },
        Op::CrashMid { dev: 1, n: 1 },
        Op::ExtEdit { dev: 0, file: 2 },
        Op::ExtBreak {
            dev: 1,
            file: 1,
            variant: 3,
        },
    ];
    assert_seed_clean(3, true, &ops);
}

#[test]
fn sim_s18_a_keep_ours_copy_traces_to_an_older_unadopted_op() {
    let ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::Edit { dev: 0, file: 0 },
        Op::Join,
        Op::Create { dev: 2, file: 0 },
        Op::Crash { dev: 0 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(0, hosted, &ops);
    }
}

#[test]
fn sim_s19_a_losing_round_s_copy_traces_to_the_displacement() {
    let ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 9 },
        Op::Edit { dev: 0, file: 0 },
        Op::Join,
        Op::Create { dev: 1, file: 0 },
        Op::Create { dev: 2, file: 0 },
        Op::Crash { dev: 0 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(0, hosted, &ops);
    }
}

#[test]
fn sim_s20_a_writer_op_counts_at_its_key_across_a_rename() {
    let ops = vec![
        Op::Join,
        Op::Edit { dev: 2, file: 2 },
        Op::Tick { ms: 7 },
        Op::ConcurrentEdit { file: 2, spare: 0 },
        Op::Tick { ms: 7 },
        Op::BigFile { dev: 1, file: 2 },
        Op::ObjectMax { on: true },
        Op::Rename {
            dev: 2,
            file: 2,
            to: 1,
        },
        Op::Tick { ms: 8 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(6, hosted, &ops);
    }
}

#[test]
fn sim_s21_a_follow_rename_mirrors_the_writer_s_move() {
    let ops = vec![
        Op::Create { dev: 0, file: 3 },
        Op::Tick { ms: 7 },
        Op::ExtRename {
            dev: 0,
            file: 3,
            to: 7,
        },
        Op::Create { dev: 0, file: 3 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(1, hosted, &ops);
    }
}

#[test]
fn sim_s22_a_fetched_break_excuses_the_holder_s_bytes() {
    let ops = vec![
        Op::ExtBreak {
            dev: 0,
            file: 6,
            variant: 4,
        },
        Op::Tick { ms: 8 },
        Op::Edit { dev: 1, file: 6 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(3, hosted, &ops);
    }
}

#[test]
fn sim_s23_a_key_change_places_and_tombs() {
    let ops = vec![
        Op::Edit { dev: 0, file: 7 },
        Op::Tick { ms: 8 },
        Op::Tick { ms: 6 },
        Op::EditId { dev: 1, file: 7 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(3, hosted, &ops);
    }
}

#[test]
fn sim_s24_an_id_theft_dodges_then_merges() {
    let ops = vec![
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
        Op::DelayWrite { k: 0 },
        Op::Tick { ms: 6 },
        Op::ExtBreak {
            dev: 1,
            file: 1,
            variant: 3,
        },
        Op::BigFile { dev: 0, file: 2 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(3, hosted, &ops);
    }
}

#[test]
fn sim_s25_a_folder_respelling_settles_a_collision() {
    let ops = vec![
        Op::Join,
        Op::ExtEdit { dev: 0, file: 2 },
        Op::ExtBreak {
            dev: 1,
            file: 5,
            variant: 2,
        },
        Op::Create { dev: 2, file: 5 },
        Op::FolderRename { dev: 0, folder: 0 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(3, hosted, &ops);
    }
}

#[test]
fn sim_s27_a_follower_respells_onto_r_s_newer_path() {
    let ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 8 },
        Op::Join,
        Op::CrashMid { dev: 2, n: 0 },
        Op::ExtBreak {
            dev: 1,
            file: 5,
            variant: 2,
        },
        Op::Create { dev: 2, file: 5 },
        Op::FolderRename { dev: 0, folder: 0 },
        Op::ConcurrentEdit { file: 0, spare: 0 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(3, hosted, &ops);
    }
}

#[test]
fn sim_s29_a_create_moves_to_layout_past_its_folder_rename() {
    let ops = vec![
        Op::ExtEdit { dev: 1, file: 1 },
        Op::FolderRename { dev: 1, folder: 0 },
        Op::ConcurrentEdit { file: 2, spare: 1 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(5, hosted, &ops);
    }
}

#[test]
fn sim_s30_a_push_edit_and_folder_rename_converge() {
    let ops = vec![
        Op::Create { dev: 1, file: 0 },
        Op::Tick { ms: 8 },
        Op::Tick { ms: 7 },
        Op::ExtEdit { dev: 1, file: 1 },
        Op::FolderRename { dev: 1, folder: 0 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(5, hosted, &ops);
    }
}

#[test]
fn sim_s31_a_scope_crossing_vanish_follows_its_create() {
    let ops = vec![
        Op::ExtEdit { dev: 1, file: 5 },
        Op::ExtEdit { dev: 1, file: 7 },
        Op::Tick { ms: 2 },
        Op::Tick { ms: 8 },
        Op::ExtRename {
            dev: 0,
            file: 7,
            to: 4,
        },
    ];
    assert_seed_clean(5, true, &ops);
}

#[test]
fn sim_s32_a_post_crash_dodge_and_respells_land() {
    let ops = vec![
        Op::Tick { ms: 7 },
        Op::ExtBreak {
            dev: 0,
            file: 3,
            variant: 1,
        },
        Op::Create { dev: 1, file: 4 },
        Op::Crash { dev: 1 },
        Op::Create { dev: 1, file: 3 },
        Op::FolderRename { dev: 1, folder: 0 },
    ];
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(5, hosted, &ops);
        assert!(
            converged && !names(&findings, "I3-rename"),
            "seed 5 hosted={hosted}: {findings:?}"
        );
    }
}

#[test]
fn sim_s17_an_external_id_rewrite_holds_in_place() {
    let ops = vec![
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 6 },
        Op::ExtBreak {
            dev: 1,
            file: 1,
            variant: 3,
        },
    ];
    for hosted in [true, false] {
        assert_seed_clean(3, hosted, &ops);
    }
}

#[test]
fn sim_edit_id_skips_a_scene_whose_frontmatter_does_not_close() {
    let path = "manuscript/ch1/scene4.md";
    for broken in [
        &b"---\nid: simid04\n---m:1.0\n"[..],
        &b"~~~\nid: simid04\n~~~\nm:1.0\n"[..],
    ] {
        let mut world = World::new(5, true);
        let at = world.at();
        world.devices[1]
            .local
            .write(at, path, broken.to_vec(), crate::model::Origin::Other);
        let counters = (world.devices[1].id_edits, world.devices[1].edits);
        world.apply(Op::EditId { dev: 1, file: 4 });
        let after = world.devices[1]
            .local
            .get(path)
            .unwrap_or_default()
            .to_vec();
        let text = String::from_utf8_lossy(&after).into_owned();
        assert!(!text.contains("simedit"), "{text:?}");
        assert!(
            super::world::markers_of(&after).contains(&Marker { dev: 1, n: 0 }),
            "{text:?}"
        );
        assert_eq!(
            (world.devices[1].id_edits, world.devices[1].edits),
            counters,
            "{text:?}: no counter moves"
        );
    }
}

#[test]
fn sim_edit_id_still_rewrites_a_readable_scene() {
    let mut world = World::new(5, true);
    world.apply(Op::Create { dev: 1, file: 4 });
    world.apply(Op::Edit { dev: 1, file: 4 });
    let path = "manuscript/ch1/scene4.md";
    let before = super::world::markers_of(world.devices[1].local.get(path).expect("created"));
    let id_edits = world.devices[1].id_edits;
    world.apply(Op::EditId { dev: 1, file: 4 });
    let after = world.devices[1]
        .local
        .get(path)
        .expect("still there")
        .to_vec();
    let text = String::from_utf8_lossy(&after).into_owned();
    assert!(
        text.contains(&format!("id: simedit{id_edits:04}")),
        "{text:?}"
    );
    let markers = super::world::markers_of(&after);
    assert!(markers.is_superset(&before), "{text:?}");
    assert_eq!(markers.len(), before.len() + 1, "{text:?}");
    assert_eq!(world.devices[1].id_edits, id_edits + 1);
}

#[test]
fn sim_s17_correct_case_a_kalem_reid_dodges() {
    let ops = vec![
        Op::Edit { dev: 0, file: 7 },
        Op::Tick { ms: 6 },
        Op::Update { dev: 1 },
        Op::EditId { dev: 1, file: 7 },
        Op::Create { dev: 0, file: 7 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(3, hosted, &ops);
    }
}

#[test]
fn sim_s36_a_dodge_chain_lands_on_r_s_path() {
    let ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Edit { dev: 1, file: 6 },
        Op::Rename {
            dev: 1,
            file: 6,
            to: 1,
        },
        Op::Tick { ms: 7 },
        Op::ExtRename {
            dev: 0,
            file: 0,
            to: 1,
        },
        Op::Tick { ms: 2 },
        Op::Rename {
            dev: 1,
            file: 0,
            to: 4,
        },
        Op::CrashMid { dev: 1, n: 2 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(4, hosted, &ops);
    }
}

#[test]
fn sim_s38_a_push_of_the_winner_s_bytes_at_r_s_path() {
    let ops = vec![
        Op::Create { dev: 0, file: 6 },
        Op::Tick { ms: 8 },
        Op::Hint { dev: 1, kind: 4 },
        Op::Crash { dev: 0 },
        Op::Partition { on: true },
        Op::Tick { ms: 4 },
        Op::Join,
        Op::Retry { dev: 2 },
        Op::Edit { dev: 2, file: 3 },
        Op::Tick { ms: 7 },
        Op::FolderRename { dev: 2, folder: 0 },
        Op::ExtNew {
            dev: 1,
            file: 4,
            kind: 0,
        },
        Op::ExtBreak {
            dev: 2,
            file: 3,
            variant: 1,
        },
    ];
    let (converged, findings, _) = super::scenarios::run_seed(7, true, &ops);
    assert!(
        converged && !names(&findings, "X-frozen"),
        "seed 7 hosted: {findings:?}"
    );
}

#[test]
fn sim_s40_a_twin_s_reconcile_re_id_keeps_a_stale_base() {
    let ops = vec![
        Op::Join,
        Op::Edit { dev: 2, file: 3 },
        Op::Tick { ms: 7 },
        Op::FolderRename { dev: 2, folder: 0 },
        Op::ExtBreak {
            dev: 2,
            file: 3,
            variant: 1,
        },
    ];
    for hosted in [true, false] {
        assert_seed_clean(7, hosted, &ops);
    }
}

#[test]
fn sim_s41_quiescence_answers_a_late_first_sync() {
    let ops = vec![
        Op::Hint { dev: 1, kind: 4 },
        Op::Partition { on: true },
        Op::Rename {
            dev: 0,
            file: 4,
            to: 2,
        },
        Op::Join,
        Op::Rename {
            dev: 2,
            file: 2,
            to: 1,
        },
    ];
    for hosted in [true, false] {
        assert_seed_clean(7, hosted, &ops);
    }
}

#[test]
fn sim_s693_an_external_write_at_another_folder_spelling_records_the_drop() {
    use super::world::Op;
    let ops = vec![
        Op::ExtNew {
            dev: 1,
            file: 3,
            kind: 0,
        },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
        Op::FolderRename { dev: 0, folder: 0 },
        Op::ExtNew {
            dev: 0,
            file: 3,
            kind: 0,
        },
    ];
    let mut world = World::new(55, true);
    world.run(&ops);
    let drop = world.drops.iter().find(|drop| drop.dev == 0);
    assert!(drop.is_some_and(|drop| drop.markers == BTreeSet::from([Marker { dev: 1, n: 0 }])));
}

#[test]
fn sim_s693_a_sensitive_disk_write_at_another_spelling_records_no_drop() {
    use super::world::Op;
    let ops = vec![
        Op::ExtNew {
            dev: 0,
            file: 3,
            kind: 0,
        },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
        Op::FolderRename { dev: 1, folder: 0 },
        Op::ExtNew {
            dev: 1,
            file: 3,
            kind: 0,
        },
    ];
    let mut world = World::new(55, true);
    world.run(&ops);
    assert!(world.drops.iter().all(|drop| drop.dev != 1));
}
#[test]
fn sim_s44_first_sync_onesided_twins_push_clean() {
    let ops = super::scenarios::gen_ops(7, super::scenarios::OPS_PER_SEED);
    let mut world = World::new(7, false);
    world.run(&ops);
    let converged = world.quiesce();
    let summary = super::oracle::Summary::gather(&mut world, converged);
    let findings = super::oracle::check(&summary, &world.keys);
    assert!(
        !findings.iter().any(|f| f.check == "X-frozen"),
        "X-frozen fired: {findings:?}"
    );
}

#[test]
fn sim_s45_pairing_pushed_re_id_holds_its_base() {
    let ops = super::scenarios::gen_ops(7, super::scenarios::OPS_PER_SEED);
    let mut world = World::new(7, false);
    world.run(&ops);
    let converged = world.quiesce();
    let summary = super::oracle::Summary::gather(&mut world, converged);
    let findings = super::oracle::check(&summary, &world.keys);
    let bases: Vec<&super::oracle::Finding> =
        findings.iter().filter(|f| f.check == "I2-base").collect();
    assert!(bases.is_empty(), "I2-base findings: {findings:?}");
}

#[test]
fn sim_s46_uncontested_onesided_copy_pushes_clean() {
    use super::world::Op;
    let ops = vec![
        Op::Partition { on: true },
        Op::Join,
        Op::Edit { dev: 2, file: 3 },
        Op::FolderRename { dev: 2, folder: 0 },
        Op::ExtBreak {
            dev: 2,
            file: 3,
            variant: 1,
        },
    ];
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(7, hosted, &ops);
        assert!(converged, "hosted={hosted} did not converge");
        assert!(findings.is_empty(), "hosted={hosted}: {findings:?}");
    }
}
#[test]
fn sim_s47_a_swap_records_its_renames() {
    use super::world::Op;
    let ops = vec![
        Op::Join,
        Op::ExtEdit { dev: 0, file: 0 },
        Op::BigFile { dev: 2, file: 4 },
        Op::Tick { ms: 5 },
        Op::Tick { ms: 7 },
        Op::Swap { dev: 1, a: 0, b: 4 },
    ];
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(7, hosted, &ops);
        assert!(converged, "hosted={hosted} did not converge");
        assert!(
            !findings.iter().any(|f| f.check == "I4-reid"),
            "hosted={hosted}: {findings:?}"
        );
    }
}
#[test]
fn sim_s47_swap_records_two_rename_acts() {
    use super::world::Op;
    let ops = vec![
        Op::Join,
        Op::ExtEdit { dev: 0, file: 0 },
        Op::BigFile { dev: 2, file: 4 },
        Op::Tick { ms: 5 },
        Op::Tick { ms: 7 },
        Op::Swap { dev: 1, a: 0, b: 4 },
    ];
    let mut world = World::new(7, false);
    world.run(&ops);
    let swaps: Vec<_> = world
        .acts
        .iter()
        .filter(|act| act.dev == 1 && act.op == 5 && act.renamed)
        .collect();
    assert_eq!(swaps.len(), 2);
    let paths: Vec<(&str, Option<&str>)> = swaps
        .iter()
        .map(|act| (act.path.as_str(), act.from.as_deref()))
        .collect();
    assert!(paths.contains(&("manuscript/ch1/scene4.md", Some("manuscript/ch1/scene0.md"))));
    assert!(paths.contains(&("manuscript/ch1/scene0.md", Some("manuscript/ch1/scene4.md"))));
}
#[test]
fn sim_t8_a_self_adoption_keeps_its_name() {
    use super::world::{Op, PutOpened};
    use crate::model::IdentOf;
    let path = "manuscript/ch1/ext3-0.md";
    let ops = vec![
        Op::Join,
        Op::ExtNewLocked {
            dev: 0,
            file: 3,
            kind: 0,
        },
        Op::Tick { ms: 5 },
        Op::Tick { ms: 6 },
        Op::ExtUnlockNew {
            dev: 0,
            file: 3,
            kind: 0,
            n: 0,
        },
        Op::Tick { ms: 7 },
    ];
    for hosted in [true, false] {
        let mut world = World::new(7, hosted);
        world.run(&ops);
        let oid = world.keys.key_of(path, &IdentOf::NoId);
        assert!(
            world.puts.iter().any(|put| {
                put.dev == 0
                    && put.op < 4
                    && put.key == oid
                    && put.stored
                    && matches!(&put.opened, PutOpened::File { ident: None, .. })
            }),
            "hosted={hosted}: the holder pushed the file id-less first"
        );
        assert!(
            world
                .adoptions
                .iter()
                .any(|seen| seen.dev == 0 && seen.path == path && seen.op >= 4),
            "hosted={hosted}: the holder adopted at the unlock"
        );
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(converged, "hosted={hosted} did not converge");
        assert!(findings.is_empty(), "hosted={hosted}: {findings:?}");
        let mut held = 0;
        for dev in 0..3 {
            if !world.devices[dev].joined {
                continue;
            }
            held += 1;
            let live = world.live_files(dev);
            assert!(
                live.contains_key(path),
                "hosted={hosted} d{dev} holds {path}: {live:?}"
            );
            assert!(
                live.keys().all(|p| !p.contains("-2")),
                "hosted={hosted} d{dev} holds no spare name: {live:?}"
            );
        }
        assert!(held >= 2, "hosted={hosted}: the story joined");
        let first = world.live_files(0).get(path).cloned().expect("d0 holds it");
        for dev in 1..3 {
            if !world.devices[dev].joined {
                continue;
            }
            assert_eq!(
                world.live_files(dev).get(path),
                Some(&first),
                "hosted={hosted} d{dev} ends on the holder's bytes"
            );
        }
    }
}

#[test]
fn sim_s48_a_swap_cycle_claims_in_key_order() {
    use super::world::Op;
    let ops = vec![
        Op::Join,
        Op::ExtEdit { dev: 0, file: 0 },
        Op::BigFile { dev: 2, file: 4 },
        Op::Tick { ms: 5 },
        Op::Tick { ms: 7 },
        Op::Swap { dev: 1, a: 0, b: 4 },
    ];
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(7, hosted, &ops);
        assert!(converged, "hosted={hosted} did not converge");
        assert!(findings.is_empty(), "hosted={hosted}: {findings:?}");
    }
}

#[test]
fn sim_s50_a_folder_move_supersedes_the_create_it_covers() {
    use super::world::Op;
    let ops = vec![
        Op::Create { dev: 1, file: 0 },
        Op::Tick { ms: 7 },
        Op::FolderRename { dev: 1, folder: 0 },
    ];
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(5, hosted, &ops);
        assert!(converged, "hosted={hosted} did not converge");
        assert!(
            !findings.iter().any(|f| f.check == "P4"),
            "hosted={hosted}: {findings:?}"
        );
    }
}

#[test]
fn sim_s51_a_dodge_behind_a_smaller_holder_sticks() {
    for hosted in [true, false] {
        let ops = super::scenarios::gen_ops(5, super::scenarios::OPS_PER_SEED);
        let (converged, findings, _) = super::scenarios::run_seed(5, hosted, &ops);
        assert!(converged, "hosted={hosted} did not converge");
        assert!(
            !findings.iter().any(|f| f.check == "P4"),
            "hosted={hosted}: {findings:?}"
        );
    }
}

#[test]
fn sim_s49_a_smaller_onesided_claim_goes_at_a_free_name() {
    let ops = super::scenarios::gen_ops(7, super::scenarios::OPS_PER_SEED);
    let mut world = World::new(7, false);
    world.run(&ops);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = super::oracle::check(&summary, &world.keys);
    assert!(
        !findings.iter().any(|f| f.check == "X-order"),
        "X-order fired: {findings:?}"
    );
}

#[test]
fn sim_s37_a_locked_download_parks() {
    use super::world::Op;
    let ops = vec![
        Op::Join,
        Op::Create { dev: 2, file: 7 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
        Op::ExtLock { dev: 0, file: 7 },
        Op::Edit { dev: 2, file: 7 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(4, hosted, &ops);
    }
}

#[test]
fn sim_s52_a_first_sync_vacate_lands() {
    let ops = super::scenarios::gen_ops(7, super::scenarios::OPS_PER_SEED);
    let mut world = World::new(7, false);
    world.run(&ops);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = super::oracle::check(&summary, &world.keys);
    assert!(
        !findings.iter().any(|f| f.check == "I3-rename"),
        "I3-rename fired: {findings:?}"
    );
}

#[test]
fn sim_s39_a_case_sensitive_folder_respelling_syncs() {
    use super::world::Op;
    let ops = vec![
        Op::Join,
        Op::Edit { dev: 2, file: 3 },
        Op::Tick { ms: 7 },
        Op::FolderRename { dev: 2, folder: 0 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(7, hosted, &ops);
    }
}

#[test]
fn sim_s55_s56_a_same_key_file_behind_a_download_syncs() {
    use super::world::Op;
    let ops = vec![
        Op::Hint { dev: 1, kind: 4 },
        Op::Partition { on: true },
        Op::Join,
        Op::Edit { dev: 0, file: 3 },
        Op::Edit { dev: 2, file: 3 },
        Op::Rename {
            dev: 0,
            file: 3,
            to: 3,
        },
    ];
    for hosted in [true, false] {
        assert_seed_clean(7, hosted, &ops);
    }
}

#[test]
fn sim_s56_a_move_of_a_download_pushes() {
    use super::world::Op;
    let ops = vec![
        Op::Edit { dev: 1, file: 1 },
        Op::Tick { ms: 5 },
        Op::Join,
        Op::Rename {
            dev: 2,
            file: 1,
            to: 0,
        },
        Op::Tick { ms: 7 },
        Op::Edit { dev: 0, file: 1 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(1, hosted, &ops);
    }
}

#[test]
fn sim_s60_a_recreate_over_an_adopted_tomb_syncs() {
    let ops = super::scenarios::gen_ops(6, super::scenarios::OPS_PER_SEED);
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(6, hosted, &ops);
        assert!(
            converged
                && !findings
                    .iter()
                    .any(|f| f.check == "I2" || f.check == "I2-base"),
            "seed 6 maps: {findings:?}"
        );
    }
}

#[test]
fn sim_s60_a_broken_edit_at_a_respelled_fold_syncs() {
    use super::world::Op;
    let ops = vec![
        Op::Create { dev: 0, file: 3 },
        Op::Tick { ms: 9 },
        Op::FolderRename { dev: 0, folder: 0 },
        Op::ExtBreak {
            dev: 0,
            file: 3,
            variant: 4,
        },
    ];
    for hosted in [true, false] {
        assert_seed_clean(6, hosted, &ops);
    }
}

#[test]
fn sim_s61_a_backoff_parked_push_drops_when_the_file_changes() {
    use super::world::Op;
    let ops = vec![
        Op::Rename {
            dev: 0,
            file: 2,
            to: 1,
        },
        Op::DelayWrite { k: 1 },
        Op::BigFile { dev: 0, file: 5 },
        Op::Tick { ms: 5 },
        Op::Join,
        Op::Edit { dev: 2, file: 3 },
        Op::ConcurrentEdit { file: 5, spare: 2 },
        Op::Tick { ms: 7 },
    ];
    for hosted in [true, false] {
        assert_seed_clean(6, hosted, &ops);
    }
}

#[test]
fn sim_s62_a_rotation_landing_at_a_respelled_fold_syncs() {
    use super::world::Op;
    let ops = vec![
        Op::Create { dev: 1, file: 4 },
        Op::Tick { ms: 7 },
        Op::ConcurrentEdit { file: 2, spare: 0 },
        Op::Tick { ms: 7 },
        Op::Swap { dev: 1, a: 2, b: 4 },
        Op::FolderRename { dev: 0, folder: 0 },
    ];
    assert_seed_clean(6, false, &ops);
}

#[test]
fn sim_s62_a_claim_behind_a_parked_vacate_waits() {
    use super::world::Op;
    let ops = vec![
        Op::Create { dev: 1, file: 4 },
        Op::Tick { ms: 7 },
        Op::ConcurrentEdit { file: 2, spare: 0 },
        Op::Swap { dev: 1, a: 2, b: 4 },
        Op::BigFile { dev: 1, file: 2 },
        Op::ObjectMax { on: true },
        Op::Tick { ms: 8 },
    ];
    assert_seed_clean(6, false, &ops);
}

#[test]
fn sim_s62_an_over_max_vacate_holds_its_cycle() {
    use super::world::Op;
    let ops = vec![
        Op::Create { dev: 1, file: 4 },
        Op::ConcurrentEdit { file: 2, spare: 0 },
        Op::Tick { ms: 7 },
        Op::Swap { dev: 1, a: 2, b: 4 },
        Op::BigFile { dev: 1, file: 2 },
        Op::ObjectMax { on: true },
        Op::Tick { ms: 9 },
    ];
    assert_seed_clean(6, false, &ops);
}

#[test]
fn sim_s63_a_stale_remove_leaves_no_applying_record() {
    use super::world::Op;
    let ops = vec![
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
        Op::Rename {
            dev: 1,
            file: 0,
            to: 1,
        },
        Op::Join,
        Op::Crash { dev: 2 },
        Op::Retry { dev: 0 },
        Op::Partition { on: true },
        Op::Resolve { dev: 2, file: 2 },
        Op::Tick { ms: 7 },
        Op::DeleteForGood { dev: 1, file: 1 },
        Op::Edit { dev: 2, file: 1 },
    ];
    assert_seed_clean(8, true, &ops);
}

#[test]
fn sim_s170_an_external_replace_with_loss_records_the_drop() {
    use super::world::Op;
    let ops = vec![
        Op::ExtNew {
            dev: 0,
            file: 3,
            kind: 1,
        },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
        Op::ExtNew {
            dev: 1,
            file: 3,
            kind: 1,
        },
    ];
    let mut world = World::new(55, true);
    world.run(&ops);
    let drop = world.drops.iter().find(|drop| drop.dev == 1);
    assert!(drop.is_some_and(|drop| drop.markers == BTreeSet::from([Marker { dev: 0, n: 0 }])));
}

#[test]
fn sim_s170_a_pure_append_records_no_drop() {
    use super::world::Op;
    let ops = vec![Op::Create { dev: 0, file: 0 }, Op::Edit { dev: 0, file: 0 }];
    let mut world = World::new(55, true);
    world.run(&ops);
    assert!(world.drops.is_empty());
}

#[test]
fn sim_s170_a_true_create_records_no_drop() {
    use super::world::Op;
    let ops = vec![Op::ExtNew {
        dev: 0,
        file: 3,
        kind: 1,
    }];
    let mut world = World::new(55, true);
    world.run(&ops);
    assert!(world.drops.is_empty());
}

#[test]
fn sim_s175_live_files_adopt_nothing() {
    let mut world = World::new(62, true);
    let at = world.at();
    world.devices[0].local.write(
        at,
        "manuscript/ch1/idless.md",
        b"---\ntitle: x\n---\nbody\n".to_vec(),
        crate::model::Origin::Other,
    );
    let path = "manuscript/ch1/idless.md";
    let before = world.devices[0].local.get(path).map(<[u8]>::to_vec);
    let _ = world.live_files(0);
    let after = world.devices[0].local.get(path).map(<[u8]>::to_vec);
    assert!(before.is_some());
    assert_eq!(before, after);
}

#[test]
fn sim_dq1_a_crash_between_a_first_sync_ask_and_its_answer_syncs() {
    use super::world::Op;
    let ops = vec![
        Op::Hint { dev: 1, kind: 4 },
        Op::Partition { on: true },
        Op::Join,
        Op::Edit { dev: 0, file: 3 },
        Op::Edit { dev: 2, file: 3 },
        Op::Rename {
            dev: 0,
            file: 3,
            to: 3,
        },
        Op::Partition { on: false },
        Op::Tick { ms: 7 },
        Op::ExtCopy {
            dev: 2,
            file: 3,
            to: 3,
        },
    ];
    for hosted in [true, false] {
        let mut world = World::new(7, hosted);
        world.run(&ops);
        assert!(
            matches!(
                world.devices[2].engine.state().pause,
                Some(crate::state::Pause::FirstSync { .. })
            ),
            "hosted={hosted}: the first-sync ask stands before the crash"
        );
        world.apply(Op::Crash { dev: 2 });
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(
            converged && findings.is_empty(),
            "hosted={hosted} converged={converged} findings={findings:?}"
        );
        let one_batch = summary.batches.iter().any(|batch| {
            if batch.dev != 2 {
                return false;
            }
            let dodge = batch
                .renames
                .iter()
                .position(|(from, _)| from == "manuscript/ch2/moved3.md");
            let answer = batch.renames.iter().position(|(from, to)| {
                from == "manuscript/ch1/scene3.md" && to == "manuscript/ch2/moved3.md"
            });
            matches!((dodge, answer), (Some(d), Some(a)) if d < a)
        });
        assert!(
            one_batch,
            "hosted={hosted}: the dodge runs before the answer's rename in one batch"
        );
    }
}

#[test]
fn sim_s64_a_parked_rename_waits_quiet_and_retries_on_cadence() {
    let ops = super::scenarios::gen_ops(9, super::scenarios::OPS_PER_SEED);
    let (converged, findings, _) = super::scenarios::run_seed(9, true, &ops);
    assert!(
        converged && findings.is_empty(),
        "seed 9 hosted converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_s77_a_list_only_failed_park_retries_on_its_own_clock() {
    let ops = super::scenarios::gen_ops(9, super::scenarios::OPS_PER_SEED);
    let (converged, findings, _) = super::scenarios::run_seed(9, false, &ops);
    assert!(
        converged && findings.is_empty(),
        "seed 9 list-only converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_s65a_an_external_break_excuses_the_rewrite_push() {
    for hosted in [true, false] {
        let ops = super::scenarios::gen_ops(10, super::scenarios::OPS_PER_SEED);
        let (converged, findings, _) = super::scenarios::run_seed(10, hosted, &ops);
        let checks: Vec<&str> = findings.iter().map(|finding| finding.check).collect();
        assert!(
            converged && !checks.contains(&"P1") && checks.iter().all(|check| *check == "I2-wait"),
            "hosted={hosted} converged={converged} findings={findings:?}"
        );
    }
}

#[test]
fn sim_s67_a_failed_rename_parks_its_missing_target() {
    for hosted in [true, false] {
        let ops = super::scenarios::gen_ops(13, super::scenarios::OPS_PER_SEED);
        let (converged, findings, _) = super::scenarios::run_seed(13, hosted, &ops);
        assert!(
            converged && findings.is_empty(),
            "hosted={hosted} converged={converged} findings={findings:?}"
        );
    }
}

#[test]
fn sim_s66_a_later_same_path_push_keeps_the_race_loss_excuse() {
    let ops = super::scenarios::gen_ops(11, super::scenarios::OPS_PER_SEED);
    let (converged, findings, _) = super::scenarios::run_seed(11, true, &ops);
    assert!(
        converged && findings.is_empty(),
        "hosted converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_s65b_a_squatter_dodges_and_the_download_lands() {
    for hosted in [true, false] {
        let ops = super::scenarios::gen_ops(10, super::scenarios::OPS_PER_SEED);
        let (converged, findings, _) = super::scenarios::run_seed(10, hosted, &ops);
        assert!(
            converged && findings.is_empty(),
            "hosted={hosted} converged={converged} findings={findings:?}"
        );
    }
}

#[test]
fn sim_s70_a_hidden_key_beaten_create_holds_instead_of_respinning() {
    let ops = super::scenarios::gen_ops(14, super::scenarios::OPS_PER_SEED);
    let mut world = World::new(14, true);
    world.run(&ops[..30]);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    assert!(converged, "the slice converges");
    let storm = summary.puts.iter().filter(|p| !p.stored && !p.lost).count();
    assert!(storm < 100, "a hidden 412-key holds: {storm} blind PUTs");
    assert!(
        summary.entries[0].contains_key("f/dkvgyg3gsdmq4koctcunggohfa"),
        "d0 adopts DK once quiesce unhides it"
    );
}

#[test]
fn sim_s76_a_crash_losing_lamport_reuses_no_stamp() {
    let ops = super::scenarios::gen_ops(16, super::scenarios::OPS_PER_SEED);
    let mut world = World::new(16, true);
    world.run(&ops);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    assert!(converged, "the seed converges");
    assert!(
        !names(&check(&summary, &world.keys), "X-stamp"),
        "no stamp is reused after the crash"
    );
}

#[test]
fn sim_s390_a_crash_after_lost_state_keeps_the_device_files_floor() {
    for hosted in [true, false] {
        let mut world = World::new(142, hosted);
        world.run(&[Op::Create { dev: 1, file: 0 }, Op::Tick { ms: 7 }]);
        let floor = world.devices[1].saved.1;
        assert!(floor > 0, "d1 persisted a floor before losing state");
        world.lose_state(1);
        world.crash(1);
        assert!(
            world.devices[1].engine.state().lamport >= floor,
            "the reboot counts above the kept floor (hosted={hosted})"
        );
        world.run(&[Op::Create { dev: 1, file: 1 }, Op::Tick { ms: 7 }]);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let device = world.devices[1].engine.state().device.as_str().to_owned();
        let minted = summary
            .log
            .iter()
            .filter(|version| version.stamp_d == device)
            .count();
        assert!(minted >= 2, "d1 pushes before and after the crash");
        assert!(
            !names(&check(&summary, &world.keys), "X-stamp"),
            "no stamp is reused after lost state and a crash (hosted={hosted})"
        );
    }
    let ops = super::scenarios::gen_ops(142, super::scenarios::OPS_PER_SEED);
    let (_, findings, _) = super::scenarios::run_seed(142, true, &ops);
    assert!(
        !names(&findings, "X-stamp"),
        "seed 142h reuses no stamp: {findings:?}"
    );
}

#[test]
fn sim_s82_a_folder_rename_keeps_the_stayer_it_lands_beside() {
    let ops = super::scenarios::gen_ops(17, super::scenarios::OPS_PER_SEED);
    let (converged, findings, _) = super::scenarios::run_seed(17, false, &ops);
    assert!(converged, "the seed converges");
    assert!(
        !names(&findings, "P1"),
        "no displacement without cause: {findings:?}"
    );
    assert!(!names(&findings, "I1"), "no markers lost: {findings:?}");
    assert!(
        !names(&findings, "I3-rename"),
        "no dodge with nowhere to land: {findings:?}"
    );
}

#[test]
fn sim_s83_d0_sends_the_vault_spelling_it_knew() {
    for (seed, hosted, hi) in [
        (17, true, 30),
        (18, false, 80),
        (24, false, 15),
        (24, false, 80),
        (31, true, 80),
    ] {
        let ops = super::scenarios::gen_ops(seed, super::scenarios::OPS_PER_SEED);
        let mut world = World::new(seed, hosted);
        world.run(&ops[..hi]);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(converged, "seed {seed} hi={hi} converges");
        assert!(
            !names(&findings, "X-spell"),
            "seed {seed} hosted={hosted} hi={hi}: no disk spellings: {findings:?}"
        );
    }
}

fn parked_edit_world(hosted: bool) -> (World, String, BTreeSet<Marker>) {
    let mut world = World::new(7, hosted);
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 8 },
    ]);
    let key = world.devices[0]
        .engine
        .state()
        .entries
        .iter()
        .find(|(_, entry)| entry.path == "manuscript/ch1/scene0.md")
        .map(|(key, _)| key.clone())
        .expect("d0 synced the scene (setup)");
    world.remote.refuse_key(&key, 400, None);
    world.run(&[Op::Edit { dev: 0, file: 0 }, Op::Tick { ms: 7 }]);
    world.remote.clear_key_refusal(&key);
    let path = "manuscript/ch1/scene0.md".to_owned();
    assert!(
        world.devices[1].local.get(&path).is_some(),
        "d1 holds the scene (setup)"
    );
    let ours = super::world::markers_of(world.devices[0].local.get(&path).expect("d0's scene"));
    assert!(
        !world.devices[0].engine.state().parked.is_empty(),
        "d0's edit parked on the refusal (setup)"
    );
    (world, path, ours)
}

#[test]
fn sim_s399_a_held_edit_loses_to_a_changed_remote_after_a_copy() {
    for hosted in [true, false] {
        let (mut world, path, ours) = parked_edit_world(hosted);
        world.run(&[
            Op::Edit { dev: 1, file: 0 },
            Op::Tick { ms: 7 },
            Op::Tick { ms: 8 },
        ]);
        assert!(
            !world.devices[0].engine.state().parked.is_empty(),
            "still parked (setup)"
        );
        let theirs =
            super::world::markers_of(world.devices[1].local.get(&path).expect("d1's scene"));
        assert_eq!(
            world.devices[0]
                .local
                .get(&path)
                .map(super::world::markers_of),
            Some(theirs),
            "the held file takes d1's bytes (hosted={hosted})"
        );
        assert!(
            world.copy_markers(0).is_superset(&ours),
            "d0's edit lives in a conflict copy (hosted={hosted})"
        );
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(!names(&findings, "I1c"), "{findings:?}");
    }
}

#[test]
fn sim_s399_a_held_edit_loses_to_a_newer_tomb_after_a_copy() {
    for hosted in [true, false] {
        let (mut world, path, ours) = parked_edit_world(hosted);
        world.run(&[
            Op::ExtDelete { dev: 1, file: 0 },
            Op::Tick { ms: 7 },
            Op::Tick { ms: 8 },
            Op::Tick { ms: 8 },
        ]);
        assert!(
            world.puts.iter().any(|put| put.dev == 1
                && put.stored
                && matches!(&put.opened, super::world::PutOpened::Tomb { path: at, .. } if *at == path)),
            "d1's vanish landed (setup, hosted={hosted})"
        );
        assert!(
            !world.devices[0].engine.state().parked.is_empty(),
            "still parked (setup)"
        );
        assert!(
            world.copy_markers(0).is_superset(&ours),
            "d0's edit lives in a conflict copy (hosted={hosted})"
        );
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(!names(&findings, "I1c"), "{findings:?}");
    }
}

#[test]
fn sim_s399_a_one_scan_absence_pushes_no_vanish() {
    for hosted in [true, false] {
        let mut world = World::new(7, hosted);
        world.run(&[Op::Create { dev: 0, file: 0 }, Op::Tick { ms: 7 }]);
        let path = "manuscript/ch1/scene0.md";
        let bytes = world.devices[0]
            .local
            .get(path)
            .expect("d0's scene")
            .to_vec();
        let complete = |world: &World| {
            world
                .scans
                .iter()
                .filter(|scan| scan.dev == 0 && scan.complete)
                .count()
        };
        let tombs = |world: &World| {
            world
                .puts
                .iter()
                .filter(|put| {
                    put.dev == 0
                        && put.stored
                        && matches!(&put.opened, super::world::PutOpened::Tomb { path: at, .. } if at == path)
                })
                .count()
        };
        let before = complete(&world);
        let at = world.at();
        world.devices[0]
            .local
            .delete(at, path, crate::model::Origin::Other);
        world.poll(0);
        let mut seen_once = false;
        for _ in 0..400 {
            let step = world.step(0);
            let scans = complete(&world) - before;
            if scans == 1 {
                seen_once = true;
                assert_eq!(
                    tombs(&world),
                    0,
                    "a vanish went out after one complete scan (hosted={hosted})"
                );
            }
            if scans >= 2 {
                break;
            }
            if step.is_some() {
                world.advance(500);
            }
        }
        assert!(seen_once, "one complete scan saw the scene gone (setup)");
        let at = world.at();
        world.devices[0]
            .local
            .write(at, path, bytes, crate::model::Origin::Other);
        world.poll(0);
        world.run(&[Op::Tick { ms: 7 }]);
    }
}

#[test]
fn sim_p3_phantom_move_over_a_tomb_is_fixed() {
    let ops = vec![
        Op::ExtEdit { dev: 1, file: 4 },
        Op::DropPing { on: true },
        Op::Join,
        Op::FolderRename { dev: 1, folder: 0 },
        Op::ExtEdit { dev: 2, file: 1 },
        Op::Tick { ms: 9 },
        Op::Update { dev: 0 },
        Op::DeleteForGood { dev: 0, file: 4 },
    ];
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(296, hosted, &ops);
        assert!(
            converged && !names(&findings, "P3"),
            "hosted={hosted} converged={converged} findings={findings:?}"
        );
    }
}

#[test]
fn sim_e31_a_swap_with_a_locked_member_loses_no_edit() {
    use super::world::Op;
    let ops = vec![
        Op::Create { dev: 0, file: 3 },
        Op::Create { dev: 0, file: 5 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
        Op::Swap { dev: 0, a: 3, b: 5 },
        Op::Edit { dev: 1, file: 3 },
        Op::ExtLock { dev: 1, file: 5 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
    ];
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(1, hosted, &ops);
        assert!(converged, "hosted={hosted} did not converge");
        assert!(
            !findings.iter().any(|f| f.check == "I1"),
            "hosted={hosted}: {findings:?}"
        );
        assert!(
            !findings.iter().any(|f| f.check == "I2-wait"),
            "hosted={hosted}: {findings:?}"
        );
        assert!(
            !findings.iter().any(|f| f.check == "scans"),
            "hosted={hosted}: {findings:?}"
        );
    }
    let mut unlocked = ops;
    unlocked.push(Op::ExtUnlock { dev: 1, file: 5 });
    unlocked.push(Op::Tick { ms: 7 });
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(1, hosted, &unlocked);
        assert!(converged, "hosted={hosted} did not converge");
        assert!(findings.is_empty(), "hosted={hosted}: {findings:?}");
    }
}

#[test]
fn sim_6d_a_folder_move_at_a_respelled_landing_records_its_key() {
    let ops = vec![
        Op::Create { dev: 0, file: 1 },
        Op::FolderRename { dev: 0, folder: 0 },
        Op::Create { dev: 0, file: 7 },
        Op::FolderMove {
            dev: 0,
            file: 7,
            folder: 1,
        },
    ];
    let mut world = World::new(6, true);
    world.run(&ops);
    assert!(
        world.devices[0]
            .local
            .get("manuscript/CH1/note7.markdown")
            .is_some(),
        "the move lands at the disk's spelling (setup)"
    );
    let act = world
        .acts
        .iter()
        .find(|act| {
            act.dev == 0 && act.renamed && act.from.as_deref() == Some("research/note7.markdown")
        })
        .expect("the FolderMove records an act");
    assert!(
        act.key.is_some(),
        "the move's act carries its key (path {}): key {:?}",
        act.path,
        act.key
    );
    assert_eq!(
        act.ident.as_deref(),
        Some("simid07"),
        "the move's act carries its ident (path {})",
        act.path
    );
}

#[test]
fn sim_18h_a_folder_case_respell_does_not_undo_a_trash() {
    let ops = vec![
        Op::Create { dev: 0, file: 3 },
        Op::Create { dev: 0, file: 5 },
        Op::Join,
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
        Op::Trash { dev: 2, file: 5 },
        Op::FolderRename { dev: 1, folder: 0 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
    ];
    for hosted in [true, false] {
        let mut world = World::new(3, hosted);
        world.run(&ops);
        let converged = world.quiesce();
        assert!(converged, "hosted={hosted} did not converge");
        for dev in 0..3 {
            let files = world.live_files(dev);
            assert!(
                files.contains_key("trash/scene5.md"),
                "hosted={hosted} d{dev}: the trash sticks: {:?}",
                files.keys().collect::<Vec<_>>()
            );
            assert!(
                !files
                    .keys()
                    .any(|p| p != "trash/scene5.md" && p.rsplit('/').next() == Some("scene5.md")),
                "hosted={hosted} d{dev}: no scene5 outside the trash: {:?}",
                files.keys().collect::<Vec<_>>()
            );
        }
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(
            !findings.iter().any(|f| f.check == "P4"),
            "hosted={hosted}: {findings:?}"
        );
    }
}

#[test]
fn sim_l2d_an_insensitive_device_places_its_minority_spelling() {
    let ops = vec![
        Op::Create { dev: 1, file: 0 },
        Op::Create { dev: 1, file: 1 },
        Op::Create { dev: 0, file: 2 },
        Op::Tick { ms: 7 },
        Op::Partition { on: true },
        Op::FolderRename { dev: 1, folder: 0 },
        Op::Create { dev: 0, file: 3 },
        Op::Partition { on: false },
        Op::Tick { ms: 7 },
        Op::ExtBreak {
            dev: 1,
            file: 3,
            variant: 4,
        },
    ];
    for hosted in [true, false] {
        assert_seed_clean(2, hosted, &ops);
    }
}

#[test]
fn sim_pin_s38_a_line_ending_rewrite_loses_to_the_delete() {
    let ops = vec![
        Op::Create { dev: 0, file: 4 },
        Op::Tick { ms: 7 },
        Op::DeleteForGood { dev: 1, file: 4 },
        Op::Tick { ms: 7 },
        Op::Normalize { dev: 0, file: 4 },
    ];
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(38, hosted, &ops);
        let checks: Vec<&str> = findings.iter().map(|finding| finding.check).collect();
        assert!(
            converged && !checks.contains(&"P3") && !checks.contains(&"I1c"),
            "hosted={hosted} converged={converged} findings={findings:?}"
        );
    }
}

#[test]
fn sim_p3_excuses_a_tomb_that_rotted_at_rest() {
    let ops = vec![
        Op::Rename {
            dev: 0,
            file: 3,
            to: 1,
        },
        Op::Edit { dev: 0, file: 5 },
        Op::Tick { ms: 7 },
        Op::Resolve { dev: 1, file: 4 },
        Op::ExtDelete { dev: 1, file: 5 },
        Op::CrashMid { dev: 1, n: 0 },
        Op::Hint { dev: 0, kind: 3 },
        Op::CorruptRest { file: 3 },
    ];
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(227, hosted, &ops);
        assert!(
            converged && !names(&findings, "P3"),
            "hosted={hosted} converged={converged} findings={findings:?}"
        );
    }
}

#[test]
fn sim_p3_excuses_a_delete_whose_same_id_copy_stays() {
    let ops = vec![
        Op::Edit { dev: 0, file: 6 },
        Op::ExtCopy {
            dev: 0,
            file: 6,
            to: 3,
        },
        Op::DeleteForGood { dev: 0, file: 6 },
    ];
    let (converged, findings, _) = super::scenarios::run_seed(615, true, &ops);
    assert!(
        converged && !names(&findings, "P3"),
        "converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_p4_excuses_a_case_respell_that_lost_to_a_delete() {
    let ops = vec![
        Op::Edit { dev: 1, file: 3 },
        Op::Tick { ms: 5 },
        Op::CaseRename { dev: 1, file: 3 },
        Op::Tick { ms: 5 },
        Op::DeleteForGood { dev: 0, file: 3 },
    ];
    let (converged, findings, _) = super::scenarios::run_seed(115, true, &ops);
    assert!(
        converged && !names(&findings, "P4") && !names(&findings, "I3-tomb"),
        "converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_p3_reads_the_return_after_the_deletes_tomb() {
    let ops = vec![
        Op::Create { dev: 1, file: 4 },
        Op::Tick { ms: 7 },
        Op::Edit { dev: 0, file: 2 },
        Op::Tick { ms: 7 },
        Op::Join,
        Op::FolderRename { dev: 1, folder: 0 },
        Op::DeleteForGood { dev: 2, file: 2 },
        Op::Tick { ms: 7 },
        Op::Edit { dev: 0, file: 2 },
    ];
    let (converged, findings, _) = super::scenarios::run_seed(504, true, &ops);
    assert!(
        converged && !names(&findings, "P3"),
        "converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_i3_tomb_links_a_key_change_at_s_path_under_a_placement() {
    let ops = vec![
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
        Op::Join,
        Op::FolderRename { dev: 2, folder: 0 },
        Op::Tick { ms: 7 },
        Op::EditId { dev: 1, file: 1 },
    ];
    let (converged, findings, _) = super::scenarios::run_seed(305, true, &ops);
    assert!(
        converged && !names(&findings, "I3-tomb"),
        "converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_p3_a_case_respell_loses_to_a_newer_tomb() {
    let ops = vec![
        Op::Edit { dev: 0, file: 0 },
        Op::Create { dev: 1, file: 4 },
        Op::Tick { ms: 7 },
        Op::Join,
        Op::Resolve { dev: 0, file: 6 },
        Op::Trash { dev: 1, file: 0 },
        Op::Trash { dev: 2, file: 4 },
        Op::Create { dev: 2, file: 2 },
        Op::Create { dev: 0, file: 2 },
        Op::Crash { dev: 1 },
        Op::FolderRename { dev: 2, folder: 0 },
        Op::Tick { ms: 5 },
        Op::DeleteForGood { dev: 1, file: 0 },
    ];
    let (converged, findings, _) = super::scenarios::run_seed(401, false, &ops);
    assert!(
        converged && !names(&findings, "P3") && !names(&findings, "I3-remove"),
        "converged={converged} findings={findings:?}"
    );
}

fn s791_core(hosted: bool) -> Vec<Op> {
    let mut ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
        Op::ListLag { on: true },
        Op::DeleteForGood { dev: 1, file: 0 },
        Op::Tick { ms: 9 },
        Op::Normalize { dev: 0, file: 0 },
        Op::FolderRename { dev: 0, folder: 0 },
    ];
    if hosted {
        ops.insert(3, Op::Crash { dev: 1 });
    }
    ops
}

#[test]
fn sim_p3_a_line_ending_flip_at_a_case_respelled_path_loses_to_a_newer_tomb() {
    let failed: Vec<String> = [false, true]
        .into_iter()
        .filter_map(|hosted| {
            let mut world = World::new(791, hosted);
            world.run(&s791_core(hosted));
            let converged = world.quiesce();
            let summary = Summary::gather(&mut world, converged);
            let findings = check(&summary, &world.keys);
            let stuck = delete_stuck(&summary, "manuscript/ch1/scene0.md");
            (!converged || !findings.is_empty() || !stuck).then(|| {
                format!("hosted={hosted} converged={converged} stuck={stuck} findings={findings:?}")
            })
        })
        .collect();
    assert!(failed.is_empty(), "{failed:#?}");
}

fn delete_stuck(summary: &Summary, scene: &str) -> bool {
    let fold = crate::crypto::unicode::fold_path(scene);
    let at_scene = |path: &str| crate::crypto::unicode::fold_path(path) == fold;
    let keys: BTreeSet<&str> = summary
        .log
        .iter()
        .filter(|version| at_scene(&version.path))
        .map(|version| version.key.as_str())
        .collect();
    !keys.is_empty()
        && keys.iter().all(|key| {
            summary
                .log
                .iter()
                .rfind(|version| version.key == *key)
                .is_some_and(|latest| latest.tomb)
        })
        && summary
            .live
            .iter()
            .all(|live| !live.keys().any(|path| at_scene(path)))
}

#[test]
fn sim_a_line_ending_flip_at_a_respelled_name_loses_to_a_newer_tomb() {
    let mut ops = s791_core(false);
    ops[7] = Op::CaseRename { dev: 0, file: 0 };
    let mut world = World::new(791, false);
    world.run(&ops);
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(
        converged && findings.is_empty() && delete_stuck(&summary, "manuscript/ch1/scene0.md"),
        "converged={converged} findings={findings:?} log={:?}",
        summary
            .log
            .iter()
            .map(|v| (v.seq, v.dev, v.path.as_str(), v.tomb))
            .collect::<Vec<_>>()
    );
}

#[test]
fn sim_a_line_ending_flip_at_a_respelled_remote_loses_to_a_writer_delete() {
    let ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Create { dev: 1, file: 1 },
        Op::Tick { ms: 7 },
        Op::Crash { dev: 1 },
        Op::Normalize { dev: 0, file: 0 },
        Op::CaseRename { dev: 0, file: 0 },
        Op::Tick { ms: 1 },
        Op::DeleteForGood { dev: 1, file: 0 },
    ];
    let mut failed = Vec::new();
    for hosted in [false, true] {
        let mut world = World::new(791, hosted);
        world.run(&ops);
        let converged = world.quiesce();
        let summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        let log: Vec<_> = summary
            .log
            .iter()
            .map(|v| (v.seq, v.dev, v.path.as_str(), v.tomb))
            .collect();
        assert!(
            summary
                .log
                .iter()
                .any(|v| v.dev == 0 && !v.tomb && v.path == "manuscript/ch1/Scene0.md"),
            "hosted={hosted}: R stands at the respelled name: {log:?}"
        );
        assert!(
            summary
                .acts
                .iter()
                .any(|act| act.dev == 1 && act.deleted && act.path == "manuscript/ch1/scene0.md"),
            "hosted={hosted}: d1 deletes the old spelling unseen"
        );
        if !converged || !findings.is_empty() || !delete_stuck(&summary, "manuscript/ch1/scene0.md")
        {
            failed.push(format!(
                "hosted={hosted} converged={converged} findings={findings:?} log={log:?}"
            ));
        }
    }
    assert!(failed.is_empty(), "the delete must stick: {failed:#?}");
}

#[test]
fn sim_p4_excuses_a_name_a_first_sync_removed_with_its_tomb() {
    let ops = super::scenarios::gen_ops_mix(377, 80, super::scenarios::Mix::Shifted);
    let (converged, findings, _) = super::scenarios::run_seed(377, true, &ops);
    assert!(
        converged && !names(&findings, "P4"),
        "converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_p3_excuses_a_tomb_frozen_behind_a_held_name() {
    let ops = vec![
        Op::Create { dev: 0, file: 2 },
        Op::Tick { ms: 7 },
        Op::Join,
        Op::FolderRename { dev: 2, folder: 0 },
        Op::ConcurrentEdit { file: 2, spare: 1 },
        Op::Rename {
            dev: 0,
            file: 5,
            to: 1,
        },
        Op::Tick { ms: 7 },
        Op::DeleteForGood { dev: 1, file: 2 },
        Op::Tick { ms: 9 },
    ];
    let (converged, findings, _) = super::scenarios::run_seed(396, false, &ops);
    assert!(
        converged && !names(&findings, "P3"),
        "converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_p3_counts_an_id_strip_at_the_keys_path_as_the_keys_edit() {
    let ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::Join,
        Op::Trash { dev: 1, file: 0 },
        Op::DeleteForGood { dev: 1, file: 0 },
        Op::ExtBreak {
            dev: 2,
            file: 0,
            variant: 1,
        },
    ];
    let (converged, findings, _) = super::scenarios::run_seed(95, false, &ops);
    assert!(
        converged && !names(&findings, "P3"),
        "converged={converged} findings={findings:?}"
    );
    let mut broken = ops.clone();
    broken[5] = Op::ExtBreak {
        dev: 2,
        file: 0,
        variant: 0,
    };
    let (converged, findings, _) = super::scenarios::run_seed(95, false, &broken);
    assert!(
        converged && !names(&findings, "P3"),
        "a broken fence reconcile gave back: {findings:?}"
    );
}

#[test]
fn sim_p3_excuses_a_copy_that_took_the_key_after_a_crash() {
    let ops = vec![
        Op::Create { dev: 1, file: 2 },
        Op::Tick { ms: 7 },
        Op::ExtCopy {
            dev: 1,
            file: 2,
            to: 4,
        },
        Op::Trash { dev: 1, file: 2 },
        Op::Join,
        Op::DeleteForGood { dev: 2, file: 2 },
        Op::Crash { dev: 1 },
    ];
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(19, hosted, &ops);
        assert!(
            converged && !names(&findings, "P3"),
            "hosted={hosted} converged={converged} findings={findings:?}"
        );
    }
}

fn mixed_normalise_core() -> Vec<Op> {
    vec![
        Op::Join,
        Op::BigFile { dev: 2, file: 2 },
        Op::Edit { dev: 2, file: 6 },
        Op::Tick { ms: 5 },
        Op::DeleteForGood { dev: 2, file: 6 },
        Op::Update { dev: 1 },
        Op::Normalize { dev: 1, file: 6 },
    ]
}

#[test]
fn sim_p3_a_normalised_mixed_file_loses_to_the_delete() {
    for hosted in [true, false] {
        let (converged, findings, _) =
            super::scenarios::run_seed(235, hosted, &mixed_normalise_core());
        assert!(
            converged && !names(&findings, "P3") && !names(&findings, "I1c"),
            "hosted={hosted} converged={converged} findings={findings:?}"
        );
        let mut edited = mixed_normalise_core();
        edited[6] = Op::Edit { dev: 1, file: 6 };
        let (converged, findings, _) = super::scenarios::run_seed(235, hosted, &edited);
        assert!(
            converged && !names(&findings, "P3") && !names(&findings, "I1c"),
            "hosted={hosted} edit guard: converged={converged} findings={findings:?}"
        );
    }
}

#[test]
fn sim_i1c_a_mixed_file_re_lined_under_a_newer_tomb_owes_no_copy() {
    let ops = vec![
        Op::Join,
        Op::BigFile { dev: 2, file: 2 },
        Op::Edit { dev: 2, file: 6 },
        Op::Tick { ms: 5 },
        Op::Update { dev: 1 },
        Op::DeleteForGood { dev: 2, file: 6 },
        Op::Tick { ms: 5 },
        Op::Normalize { dev: 1, file: 6 },
    ];
    for hosted in [true, false] {
        let (converged, findings, _) = super::scenarios::run_seed(235, hosted, &ops);
        assert!(
            converged && !names(&findings, "I1c") && !names(&findings, "P3"),
            "hosted={hosted} converged={converged} findings={findings:?}"
        );
    }
}

#[test]
fn sim_p3_a_delete_beats_an_exile_to_a_case_variant_root() {
    let ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 5 },
        Op::Join,
        Op::DeleteForGood { dev: 0, file: 0 },
        Op::ExtRename {
            dev: 2,
            file: 0,
            to: 6,
        },
    ];
    let (converged, findings, _) = super::scenarios::run_seed(69, true, &ops);
    for check in ["P3", "I2", "I3-rename", "I3-tomb"] {
        assert!(
            converged && !names(&findings, check),
            "{check}: converged={converged} findings={findings:?}"
        );
    }
    for hosted in [true, false] {
        let ops = super::scenarios::gen_ops_mix(69, 80, super::scenarios::Mix::Standard);
        let (converged, findings, _) = super::scenarios::run_seed(69, hosted, &ops);
        assert!(
            converged && !names(&findings, "P3"),
            "full 69 hosted={hosted}: converged={converged} findings={findings:?}"
        );
    }
}

#[test]
fn sim_an_exile_with_no_delete_goes_back_and_converges() {
    let ops = vec![
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 5 },
        Op::Join,
        Op::ExtRename {
            dev: 2,
            file: 0,
            to: 6,
        },
        Op::Tick { ms: 5 },
    ];
    let (converged, findings, _) = super::scenarios::run_seed(69, true, &ops);
    assert!(
        converged && findings.is_empty(),
        "converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_i3_an_exiles_rename_back_is_a_layout_move() {
    let ops = super::scenarios::gen_ops_mix(345, 80, super::scenarios::Mix::Standard);
    let (converged, findings, _) = super::scenarios::run_seed(345, false, &ops);
    assert!(
        converged
            && !findings
                .iter()
                .any(|f| f.check == "I3-rename" && f.detail.contains("Manuscript/")),
        "converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_l2_a_hosted_split_heals_at_the_next_rounds() {
    let ops = vec![
        Op::Create { dev: 1, file: 3 },
        Op::LoseReply { n: 3 },
        Op::FolderRename { dev: 1, folder: 1 },
        Op::Join,
        Op::Rename {
            dev: 2,
            file: 5,
            to: 0,
        },
        Op::Rename {
            dev: 0,
            file: 5,
            to: 1,
        },
        Op::Tick { ms: 7 },
        Op::FolderRename { dev: 2, folder: 0 },
        Op::Edit { dev: 2, file: 5 },
    ];
    let mut world = World::new(110, true);
    world.run(&ops);
    let converged = world.quiesce();
    for _ in 0..14 {
        world.advance(61_000);
        world.settle();
    }
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(
        converged && !names(&findings, "L2"),
        "converged={converged} findings={findings:?}"
    );
}

#[test]
fn sim_l2_a_case_folder_straggler_says_why_it_stays() {
    let ops = vec![
        Op::Edit { dev: 0, file: 1 },
        Op::ExtBreak {
            dev: 1,
            file: 2,
            variant: 4,
        },
        Op::ExtRename {
            dev: 1,
            file: 2,
            to: 6,
        },
    ];
    let (converged, findings, _) = super::scenarios::run_seed(272, false, &ops);
    assert!(
        converged && !names(&findings, "L2"),
        "converged={converged} findings={findings:?}"
    );
}

#[test]
fn a_broken_id_after_a_folder_recase_reopens_with_its_unsent_words() {
    use crate::model::{IdentOf, Origin};
    use crate::state::SyncState;

    for hosted in [true, false] {
        let mut world = World::new(364, hosted);
        let old = "manuscript/ch1/scene.md";
        let path = "manuscript/CH1/scene.md";
        let original = b"---\nid: simid01\n---\noriginal words\n";
        let id = super::super::sim_id_line(old, original).expect("original ID");
        let key = world.keys.key_of(old, &IdentOf::Id(id));
        let now = crate::model::Millis::from_u64(world.now);
        world.devices[0]
            .local
            .write(now, old, original.to_vec(), Origin::Kalem);
        assert!(world.quiesce());
        let saved = SyncState::parse(&world.devices[0].saved.0).expect("stored state");
        assert_eq!(saved.entries[&key].path, old);
        let start = world.write_log().len();

        let now = crate::model::Millis::from_u64(world.now);
        world.devices[0].local.rename_folder(
            now,
            "manuscript/ch1",
            "manuscript/CH1",
            Origin::Kalem,
        );
        world.devices[0].local.write(
            now,
            path,
            b"---\nxx: simid01\n---\noriginal words\nunsent words\n".to_vec(),
            Origin::Other,
        );
        world.crash(0);
        assert!(world.quiesce());
        let live = world.remote_files();
        let remote = live
            .values()
            .find(|bytes| {
                bytes
                    .windows(b"unsent words".len())
                    .any(|w| w == b"unsent words")
            })
            .expect("unsent words reached the vault");
        let ident = super::super::sim_id_line(path, remote).expect("repaired ID");
        assert_eq!(ident.as_str(), "simid01");
        assert!(
            remote.ends_with(b"original words\nunsent words\n"),
            "{remote:?}"
        );
        assert!(
            remote
                .windows(b"xx: simid01".len())
                .any(|w| w == b"xx: simid01")
        );
        let changes = &world.write_log()[start..];
        assert!(!changes.is_empty());
        assert!(changes.iter().all(|w| {
            w.key == key
                && matches!(
                    crate::vault::open(&world.keys, &w.key, &w.bytes),
                    Ok(crate::vault::Opened::File(_))
                )
        }));
    }
}

#[test]
fn l35_receiptless_rescan_keeps_hosted_seed_477_converged() {
    let mut world = World::new(477, true);
    world.run(&scenarios::gen_ops_mix(477, 80, scenarios::Mix::Standard));
    let done = world.quiesce();
    let summary = Summary::gather(&mut world, done);
    let findings = check(&summary, &world.keys);
    assert!(done && findings.is_empty(), "{findings:?}");
}

#[test]
fn l35_rescan_after_partial_apply_preserves_both_sides_in_hosted_seed_247() {
    let mut world = World::new(247, true);
    world.run(&scenarios::gen_ops_mix(247, 80, scenarios::Mix::Standard));
    let done = world.quiesce();
    let summary = Summary::gather(&mut world, done);
    let findings = check(&summary, &world.keys);
    assert!(done && findings.is_empty(), "{findings:?}");
}

#[test]
fn l35_oracle_keeps_the_remote_bytes_and_key_together_after_a_dodge() {
    let mut world = World::new(127, false);
    world.run(&scenarios::gen_ops_mix(127, 80, scenarios::Mix::Shifted));
    let done = world.quiesce();
    let summary = Summary::gather(&mut world, done);
    let path = "manuscript/ch1/scene4.md";
    let ident = crate::model::Ident::parse("simid04").unwrap();
    let key = world.keys.key_of(path, &crate::model::IdentOf::Id(ident));
    assert_eq!(summary.remote[path].0, key.as_str());
    assert!(summary.locked[2].contains("research/rmoved4.markdown"));
    assert!(summary.pending[2].contains_key(key.as_str()));
    let findings = check(&summary, &world.keys);
    assert!(done && findings.is_empty(), "{findings:?}");
}

#[test]
fn l35_oracle_checks_the_copied_first_sync_pair_against_its_tomb() {
    for hosted in [true, false] {
        let mut world = World::new(227, hosted);
        world.run(&scenarios::gen_ops_mix(227, 80, scenarios::Mix::Shifted));
        world.advance(61_000);
        world.settle();
        let done = world.quiesce();
        let mut summary = Summary::gather(&mut world, done);
        let findings = check(&summary, &world.keys);
        assert!(
            done && findings.iter().all(|f| f.check != "I3-remove"),
            "hosted={hosted}: {findings:?}"
        );
        assert!(
            summary
                .batches
                .iter()
                .any(|batch| !batch.paired_removes.is_empty())
        );
        for batch in &mut summary.batches {
            batch.paired_removes.clear();
        }
        assert!(
            check(&summary, &world.keys)
                .iter()
                .any(|f| f.check == "I3-remove")
        );
    }
}

#[test]
fn l35_a_mixed_eol_base_can_match_an_unedited_tomb_source() {
    let mut world = World::new(523, true);
    world.run(&scenarios::gen_ops_mix(523, 80, scenarios::Mix::Standard));
    let done = world.quiesce();
    let summary = Summary::gather(&mut world, done);
    let findings = check(&summary, &world.keys);
    assert!(done && findings.is_empty(), "{findings:?}");
}

#[test]
fn hosted_collision_floor_still_reports_a_blocked_placement() {
    use crate::model::Key;
    use crate::sim::{Mix, gen_ops_mix};

    let mut world = World::new(519, true);
    world.run(&gen_ops_mix(519, 80, Mix::Standard));
    let scene = Key::parse("f/7h2gpjqp6i4gcicmnwnzxz2oae").expect("scene5 key");
    world.remote.refuse_key(&scene, 403, None);
    let start = world.now;
    assert!(world.quiesce());
    assert_eq!(world.now - start, 22 * 61_000);
    let summary = Summary::gather(&mut world, true);
    let findings = check(&summary, &world.keys);
    assert!(names(&findings, "I2"), "{findings:?}");
}

#[test]
fn hosted_dir_collision_quiesces_after_its_scan() {
    use crate::sim::{Mix, gen_ops_mix};

    for delay in [0, 1_000] {
        let mut world = World::new(99, true);
        world.run(&gen_ops_mix(99, 80, Mix::Standard));
        if delay > 0 {
            world.advance(delay);
            world.settle();
        }
        assert!(world.quiesce(), "delay={delay}");
        let summary = Summary::gather(&mut world, true);
        let findings = check(&summary, &world.keys);
        assert!(findings.is_empty(), "delay={delay}: {findings:?}");
    }
}

#[test]
fn s718_wait_behind_a_holder_needs_a_live_copy_when_the_vault_body_is_unreadable() {
    use crate::model::{Key, Origin};
    use crate::sim::{Mix, gen_ops_mix};

    let waiting = Key::parse("f/pdy5d7of53fpe2at5mobn2p6jm").expect("the waiting key");
    for delay in [61_000, 122_000] {
        let mut world = World::new(282, false);
        world.run(&gen_ops_mix(282, 80, Mix::Shifted));
        world.advance(delay);
        world.settle();
        assert!(world.quiesce());
        let summary = Summary::gather(&mut world, true);
        assert!(summary.frozen_wait_copy_paths[1].contains_key(waiting.as_str()));
        assert!(!names(&check(&summary, &world.keys), "I2-wait"));

        let now = world.at();
        for peer in [0, 2] {
            let path = world.devices[peer].engine.state().entries[&waiting]
                .path
                .clone();
            world.devices[peer].local.delete(now, &path, Origin::Other);
        }
        let summary = Summary::gather(&mut world, true);
        assert!(!summary.frozen_wait_copy_paths[1].contains_key(waiting.as_str()));
        assert!(names(&check(&summary, &world.keys), "I2-wait"));
    }
}

#[test]
fn a_rename_waiting_behind_a_held_key_does_not_start_repeated_rounds() {
    use crate::sim::{Mix, gen_ops_mix};

    let mut world = World::new(181, false);
    world.run(&gen_ops_mix(181, 80, Mix::Standard));
    let key = "f/65joy6rpytkpgrzr2bg4guifki";
    let repeated = world
        .puts
        .iter()
        .filter(|put| put.dev == 1 && put.key.as_str() == key && put.at == 790_000)
        .count();
    assert!(
        repeated <= 2,
        "{repeated} attempts for the same key and tick"
    );
    assert!(world.quiesce());
}

#[test]
fn first_refused_put_cannot_displace_an_unconfirmed_write() {
    for (seed, hosted) in [(21, true), (48, false), (48, true)] {
        let mut world = World::new(seed, hosted);
        world.enable_read_path_checks();
        world.run(&scenarios::gen_ops_mix(seed, 80, scenarios::Mix::Faults));
        assert!(world.quiesce(), "seed={seed} hosted={hosted}");
    }
}

#[test]
fn c5_step2_stripping_device_floors_fires_h_floor() {
    let mut world = World::new(7, true);
    world.enable_damaged_head(false);
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::PlantWitnessedHistory {
            dev: 0,
            size_class: 0,
        },
        Op::Tick { ms: 7 },
    ]);
    assert!(world.quiesce());
    let mut summary = Summary::gather(&mut world, true);
    let clean = check(&summary, &world.keys);
    assert!(!names(&clean, "H-floor"), "{clean:?}");
    assert!(
        !summary.history_witnesses.is_empty(),
        "independent decoder must read at least one witness"
    );

    summary.history_floors[0].clear();
    let stripped = check(&summary, &world.keys);
    assert!(names(&stripped, "H-floor"), "{stripped:?}");
}

#[test]
fn c5_step2_hiding_history_wait_status_fires_h_hold() {
    let mut world = World::new(9, true);
    world.enable_damaged_head(false);
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::PlantWitnessedHistory {
            dev: 0,
            size_class: 0,
        },
        Op::Tick { ms: 7 },
        Op::NewerHead { dev: 0 },
        Op::Edit { dev: 1, file: 0 },
        Op::Tick { ms: 7 },
    ]);
    assert!(world.quiesce());
    let mut summary = Summary::gather(&mut world, true);
    assert!(summary.injected_head_fault);
    assert!(summary.history_held[0]);
    let clean = check(&summary, &world.keys);
    assert!(!names(&clean, "H-hold"), "{clean:?}");
    assert!(!names(&clean, "I2"), "{clean:?}");
    assert!(!names(&clean, "H-quiet"), "{clean:?}");

    summary.history_wait[0] = None;
    let hidden = check(&summary, &world.keys);
    assert!(names(&hidden, "H-hold"), "{hidden:?}");
}

#[test]
fn c5_step2_without_injected_fault_hold_excuse_does_not_apply() {
    let mut world = World::new(11, true);
    world.enable_damaged_head(false);
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::PlantWitnessedHistory {
            dev: 0,
            size_class: 0,
        },
        Op::Tick { ms: 7 },
        Op::NewerHead { dev: 0 },
        Op::Tick { ms: 7 },
    ]);
    assert!(world.quiesce());
    let mut summary = Summary::gather(&mut world, true);
    assert!(summary.injected_head_fault);
    summary.injected_head_fault = false;
    let unexcused = check(&summary, &world.keys);
    assert!(names(&unexcused, "H-hold"), "{unexcused:?}");
}

#[test]
fn c5_step2_damaged_live_key_under_honest_head_fires_h_hold_if_authority_held() {
    let mut world = World::new(13, true);
    world.enable_damaged_head(false);
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::PlantWitnessedHistory {
            dev: 0,
            size_class: 0,
        },
        Op::Tick { ms: 7 },
        Op::CorruptRest { file: 0 },
        Op::Tick { ms: 7 },
    ]);
    assert!(world.quiesce());
    let mut summary = Summary::gather(&mut world, true);
    assert!(!summary.injected_head_fault);
    summary.history_held[0] = true;
    summary.history_wait[0] = Some(crate::engine::HistoryWait::Damaged);
    let findings = check(&summary, &world.keys);
    assert!(names(&findings, "H-hold"), "{findings:?}");
}

#[test]
fn c5_step2_held_device_f_put_fires_h_quiet() {
    let mut world = World::new(15, true);
    world.enable_damaged_head(false);
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::PlantWitnessedHistory {
            dev: 0,
            size_class: 0,
        },
        Op::Tick { ms: 7 },
    ]);
    assert!(world.quiesce());
    let mut summary = Summary::gather(&mut world, true);
    assert!(!names(&check(&summary, &world.keys), "H-quiet"));
    summary
        .held_f_puts
        .push((0, "f/aaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned()));
    assert!(names(&check(&summary, &world.keys), "H-quiet"));
}

#[test]
fn c5_step8_h_stamp_catches_equal_and_older_writes_after_coverage() {
    let mut world = World::new(7, true);
    world.enable_damaged_head(false);
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
        Op::PlantWitnessedHistory {
            dev: 0,
            size_class: 0,
        },
        Op::Tick { ms: 7 },
        Op::Edit { dev: 0, file: 0 },
        Op::Tick { ms: 7 },
    ]);
    assert!(world.quiesce());
    let mut summary = Summary::gather(&mut world, true);
    assert!(!names(&check(&summary, &world.keys), "H-stamp"));
    assert!(summary.puts.iter().any(|put| put.history_witness.is_none()));
    let index = summary
        .puts
        .iter()
        .rposition(|put| put.history_witness.is_some())
        .expect("the post-coverage edit must carry witness evidence");
    let witness = summary.puts[index].history_witness.clone().unwrap();
    for counter in [witness.0, witness.0 - 1] {
        let put = &mut summary.puts[index];
        put.stamp_c = counter;
        put.stamp_d.clone_from(&witness.1);
        assert!(names(&check(&summary, &world.keys), "H-stamp"));
    }
}

#[test]
fn c5_step8a_s_floor_grid_seed_27_fork_converges_on_the_newest_copy() {
    let path = "manuscript/ch1/scene0.md";
    let ops = crate::sim::scenarios::gen_ops_mix(27, 80, crate::sim::scenarios::Mix::FloorGrid);
    let restore_op = ops
        .iter()
        .position(|op| matches!(op, Op::FloorRestore(_)))
        .expect("FloorGrid restores one row");
    let mut world = World::new(27, true);
    world.enable_read_path_checks();
    world.run(&ops);
    assert!(world.quiesce(), "FloorGrid seed 27 must converge");
    let summary = Summary::gather(&mut world, true);
    let rows: Vec<_> = summary.log.iter().filter(|row| row.path == path).collect();
    let restored = rows
        .iter()
        .find(|row| row.op == restore_op && row.dev == 0 && !row.tomb)
        .expect("device 0's edit at the restore op, the reverted row");
    let last = rows.last().unwrap();
    assert_eq!(last.dev, 0, "the key's last row is device 0's");
    let consented = rows
        .iter()
        .rev()
        .find(|row| row.dev == 1)
        .expect("device 1's consented older upload");
    assert_eq!(
        last.base,
        Some((consented.stamp_c, consented.stamp_d.clone())),
        "sealed on device 1's stamp"
    );
    assert!(last.stamp_c > consented.stamp_c);
    assert!(last.blake3.is_some());
    assert_eq!(
        last.blake3, restored.blake3,
        "the restore op's text (the newest copy) is the current version"
    );
}

fn floor_grid_adopt_f6_is_one_unstored_resend(seed: u64) {
    assert_eq!(seed % 3, 2, "an Adopt cell");
    let ops = crate::sim::scenarios::gen_ops_mix(seed, 80, crate::sim::scenarios::Mix::FloorGrid);
    let mid = ops
        .iter()
        .position(|op| matches!(op, Op::FloorMidRound { .. }))
        .unwrap();
    let mut world = World::new(seed, true);
    world.enable_read_path_checks();
    world.run(&ops);
    assert!(world.quiesce(), "seed {seed}");
    let summary = Summary::gather(&mut world, true);
    let f6: Vec<_> = check(&summary, &world.keys)
        .into_iter()
        .filter(|finding| finding.check == "F6")
        .collect();
    assert!(f6.len() <= 1, "seed {seed}: {}", f6.len());
    for finding in &f6 {
        assert!(
            finding.detail.starts_with(&format!("op {mid} d0:")),
            "seed {seed}: {}",
            finding.detail
        );
    }
    let restore = summary
        .restores
        .iter()
        .find(|restore| restore.op == mid)
        .expect("the Adopt fixture's restore");
    for row in summary
        .log
        .iter()
        .filter(|row| row.op == mid && row.dev == 0)
    {
        assert!(
            restore.from <= row.seq && row.seq < restore.to,
            "seed {seed}: device 0 stored a row at op {mid} that the restore did not remove"
        );
    }
}

#[test]
fn c5_step8_floor_grid_adopt_f6_is_one_unstored_resend() {
    for seed in [2, 5] {
        floor_grid_adopt_f6_is_one_unstored_resend(seed);
    }
}

#[test]
fn sim_a_line_ending_flip_at_a_respelled_placement_loses_to_a_newer_tomb() {
    use crate::state::Base;
    let ops = scenarios::gen_ops_mix(171, 80, scenarios::Mix::Standard);
    let mut world = World::new(171, false);
    world.run(&ops[..46]);
    let state = world.devices[0].engine.state();
    let (key, record) = state
        .applying
        .iter()
        .find(|(_, record)| record.place)
        .expect("d0 holds a placement record");
    let key = key.clone();
    assert_eq!(
        record
            .states
            .iter()
            .map(|(path, _)| path.as_str())
            .collect::<Vec<_>>(),
        ["manuscript/ch1/scene4.md", "manuscript/CH1/scene4-2.md"],
        "the placement of scene4"
    );
    let version = |world: &World, dev: usize| {
        world.devices[dev]
            .engine
            .state()
            .entries
            .get(&key)
            .map(|entry| {
                (
                    entry.version.clone(),
                    matches!(entry.base, Base::Live { .. }),
                )
            })
    };
    let before = version(&world, 0);
    assert_eq!(before.as_ref().map(|(v, _)| v), Some(&record.version));
    assert_eq!(version(&world, 1), before, "d1 holds the same version");
    world.rename_file(
        0,
        "manuscript/ch1/scene4-2.md",
        "manuscript/ch1/Scene4-2.md",
        true,
    );
    world.normalize_at(0, "manuscript/ch1/Scene4-2.md");
    world.delete_good(1, "manuscript/CH1/scene4-2.md", true);
    for _ in 0..6 {
        if version(&world, 1).is_some_and(|(_, live)| !live) {
            break;
        }
        world.advance(11_000);
        world.drive(1);
    }
    assert!(
        version(&world, 1).is_some_and(|(_, live)| !live),
        "d1's tomb lands while d0 waits"
    );
    assert_eq!(version(&world, 0), before, "d0 pushed nothing in between");
    let converged = world.quiesce();
    let mut summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(!names(&findings, "I3-remove"), "{findings:?}");
    let latest = summary.log.iter().rfind(|v| v.key == key.as_str());
    let held: Vec<_> = summary
        .live
        .iter()
        .flat_map(|live| live.keys())
        .filter(|path| path.to_lowercase().contains("scene4-2"))
        .collect();
    assert!(
        converged && !names(&findings, "P3") && latest.is_some_and(|v| v.tomb) && held.is_empty(),
        "the delete sticks: converged={converged} findings={findings:?} latest={:?} held={held:?}",
        latest.map(|v| (v.seq, v.dev, v.path.as_str(), v.tomb))
    );

    let remove = summary
        .batches
        .iter_mut()
        .find(|batch| {
            batch.dev == 0
                && batch
                    .removes
                    .iter()
                    .any(|(_, _, _, proof)| proof == key.as_str())
        })
        .expect("d0 applied the tomb");
    let (_, hash, _, _) = remove
        .dropped
        .iter_mut()
        .find(|(path, ..)| path.to_lowercase().ends_with("/scene4-2.md"))
        .expect("the placed file was removed");
    *hash = B3::of(b"writer's edited bytes");
    assert!(names(&check(&summary, &world.keys), "I3-remove"));
}

#[test]
fn first_sync_keeps_a_newer_tomb_when_the_respelled_flip_has_a_saved_base() {
    use crate::model::{Millis, Origin};
    use crate::state::{Base, Pause};

    let path = "manuscript/ch1/scene0.md";
    let respelled = "manuscript/CH1/scene0.md";
    let other = "manuscript/ch1/scene1.md";
    let mut world = World::new(326, true);
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        Op::Create { dev: 0, file: 1 },
    ]);
    assert!(world.quiesce());
    let base = world.devices[0].local.get(path).expect("scene0").to_vec();
    let mut differing = world.devices[0].local.get(other).expect("scene1").to_vec();
    differing.extend_from_slice(b"local words\n");
    world.devices[2].local.write(
        Millis::from_u64(world.now),
        path,
        base.clone(),
        Origin::Kalem,
    );
    world.devices[2]
        .local
        .write(Millis::from_u64(world.now), other, differing, Origin::Kalem);
    world.join();
    assert!(world.quiesce_keep_asks());
    let state = world.devices[2].engine.state();
    assert!(matches!(state.pause, Some(Pause::FirstSync { .. })));
    let key = state
        .entries
        .iter()
        .find(|(_, entry)| {
            entry.path == path
                && matches!(entry.base, Base::Live { blake3, .. } if blake3 == B3::of(&base))
        })
        .expect("d2 saved the scene's base while the other file still asks")
        .0
        .clone();

    world.rename_file(2, path, respelled, true);
    world.normalize_at(2, respelled);
    let flipped = world.devices[2]
        .local
        .get(respelled)
        .expect("respelled scene");
    assert_ne!(flipped, base);
    world.delete_good(0, path, true);
    assert!(world.quiesce_keep_asks());
    let before = Summary::gather(&mut world, true);
    assert!(
        before
            .log
            .iter()
            .rfind(|row| row.key == key.as_str())
            .is_some_and(|row| row.tomb)
    );

    assert!(world.answer_first_sync(crate::plan::FirstSyncAnswer::KeepBoth));
    let converged = world.quiesce();
    let summary = Summary::gather(&mut world, converged);
    let findings = check(&summary, &world.keys);
    assert!(findings.is_empty(), "{findings:?}");
    assert!(
        summary
            .log
            .iter()
            .rfind(|row| row.key == key.as_str())
            .is_some_and(|row| row.tomb)
    );
    assert!(world.devices[2].local.get(respelled).is_none());
    assert!(
        !summary
            .batches
            .iter()
            .any(|batch| { batch.dev == 2 && batch.copies.iter().any(|(at, _)| at == respelled) }),
        "the flip is dropped without a conflict copy"
    );
}

#[test]
fn s704_excuses_standard_571_only_while_the_respell_keeps_the_base_bytes() {
    let fold = crate::crypto::unicode::fold_path;
    let ops = scenarios::gen_ops_mix(571, 80, scenarios::Mix::Standard);
    for delay in [0, 1_000, 61_000, 122_000] {
        let mut world = World::new(571, false);
        world.run(&ops);
        if delay > 0 {
            world.advance(delay);
            world.settle();
        }
        let converged = world.quiesce();
        let mut summary = Summary::gather(&mut world, converged);
        let findings = check(&summary, &world.keys);
        assert!(
            converged && !names(&findings, "P3"),
            "delay={delay} {findings:?}"
        );
        let delete = summary
            .acts
            .iter()
            .find(|act| act.deleted && act.dev == 0 && act.path == "trash/scene0.md")
            .expect("d0 deleted the same-id copy");
        let (key, op) = (delete.key.clone().expect("the copy's key"), delete.op);
        let stored = |put: &&PutInfo| put.key == key && put.stored;
        let base = summary
            .puts
            .iter()
            .filter(stored)
            .rfind(|put| put.op < op)
            .expect("the stored base");
        let (base_path, base_hash) = (base.path.clone(), base.blake3);
        let later: Vec<usize> = (0..summary.puts.len())
            .filter(|&at| stored(&&summary.puts[at]) && summary.puts[at].op >= op)
            .collect();
        let [respell] = later[..] else {
            panic!("delay={delay}: one version stored after the delete: {later:?}");
        };
        let put = &summary.puts[respell];
        assert!(
            put.dev == 2
                && put.path != base_path
                && fold(&put.path) == fold(&base_path)
                && put.blake3 == base_hash,
            "delay={delay}: d2's case-only respell with the base's bytes"
        );
        let (dev, at, path) = (put.dev, put.op, put.path.clone());
        let edited = Some(B3::of(b"one real byte change"));
        summary.puts[respell].blake3 = edited;
        for row in summary.log.iter_mut().filter(|row| {
            row.key == key && row.op == at && usize::from(row.dev) == dev && row.path == path
        }) {
            row.blake3 = edited;
        }
        assert!(
            names(&check(&summary, &world.keys), "P3"),
            "delay={delay}: an edited respell after the delete is a return"
        );
    }
}

#[test]
fn no_head_doubt_over_another_lineage_uploads_unchanged_bytes() {
    for hosted in [true, false] {
        let mut world = World::new(23, hosted);
        world.run(&[Op::Create { dev: 0, file: 0 }, Op::Tick { ms: 7 }]);
        assert!(world.quiesce(), "hosted={hosted}: initial create quiesces");
        assert!(
            !world.devices[0].engine.state().history.has_heads(),
            "hosted={hosted}: vault has no History heads"
        );
        let path = "manuscript/ch1/scene0.md";
        let snapshot = world.remote.snapshot_objects();
        let from = world.remote.write_log().len();

        world.apply(Op::Edit { dev: 0, file: 0 });
        world.advance(61_000);
        world.drive(0);
        let d0_newest = world.live_files(0).get(path).cloned().expect("d0 live");
        let (scene_key, d0_stamp) = world.devices[0]
            .engine
            .state()
            .entries
            .iter()
            .find(|(_, entry)| entry.path == path)
            .map(|(k, entry)| (k.clone(), entry.stamp.clone()))
            .expect("d0 entry");

        let to = world.remote.write_log().len();
        assert!(
            to > from,
            "hosted={hosted}: d0 uploaded its edit before restore"
        );
        world.remote.restore_to(&snapshot, "no-head-fork");
        world.restores.push(super::world::RestoreSeen {
            op: world.op,
            from,
            to,
        });

        for _ in 0..2 {
            let at = world.dev_at(1);
            world.devices[1]
                .engine
                .event(at, crate::engine::Event::Hint(crate::local::Hint::Retry));
            world.advance(61_000);
            world.drive(1);
        }

        world.apply(Op::Edit { dev: 1, file: 0 });
        world.advance(61_000);
        world.drive(1);
        let d1_other = world.live_files(1).get(path).cloned().expect("d1 live");
        assert_ne!(d0_newest, d1_other);
        assert!(
            world.remote.write_log().len() > to,
            "hosted={hosted}: d1 uploaded its forked lineage"
        );
        let d1_stamp = world.devices[1].engine.state().entries[&scene_key]
            .stamp
            .clone();
        assert!(
            d1_stamp > d0_stamp,
            "hosted={hosted}: d1 stamp must exceed d0 floor so d0 takes PushReason::Doubt"
        );

        world.advance(61_000);
        world.settle();
        world.advance(61_000);
        assert!(
            world.quiesce(),
            "hosted={hosted}: no-head fork with unchanged local bytes must converge"
        );
        for dev in 0..world.devices.len() {
            if !world.devices[dev].joined {
                continue;
            }
            assert_eq!(
                world.live_files(dev).get(path),
                Some(&d0_newest),
                "hosted={hosted}: device {dev} converges on d0's newest copy"
            );
        }
        let d1_markers = super::world::markers_of(&d1_other);
        assert!(
            d1_markers.is_subset(&world.copy_markers(0)),
            "hosted={hosted}: d0 preserves d1's lineage as a conflict copy"
        );
        let summary = Summary::gather(&mut world, true);
        let findings = check(&summary, &world.keys);
        assert!(findings.is_empty(), "hosted={hosted}: {findings:?}");
    }
}
