use super::*;
use crate::crypto::envelope::{self, Context};
use crate::engine::harness::{Harness, config, device, scene, vault_keys};
use crate::hist::{ArchiveRow, Coverage, ManifestMeta, ManifestPayload};
use crate::model::Ident;
use crate::remote::RemoteExec;

#[path = "damage_tests.rs"]
mod damage_tests;

fn plant(
    h: &mut Harness,
    counter: u64,
    parent: Option<u64>,
    full: bool,
    stamp: u64,
) -> (Key, Version) {
    plant_archive(h, counter, parent, full, stamp, 1)
}

fn plant_archive(
    h: &mut Harness,
    counter: u64,
    parent: Option<u64>,
    full: bool,
    stamp: u64,
    size: u64,
) -> (Key, Version) {
    plant_archive_witness(h, counter, parent, full, stamp, size, [1; 16])
}

fn plant_archive_witness(
    h: &mut Harness,
    counter: u64,
    parent: Option<u64>,
    full: bool,
    stamp: u64,
    size: u64,
    witness: [u8; 16],
) -> (Key, Version) {
    let key = HistoryKey::new(device("dbbbbbbb"), counter).unwrap();
    plant_history_key(h, key, parent, full, stamp, size, witness)
}

fn plant_history_key(
    h: &mut Harness,
    key: HistoryKey,
    parent: Option<u64>,
    full: bool,
    stamp: u64,
    size: u64,
    witness: [u8; 16],
) -> (Key, Version) {
    let counter = key.counter();
    let meta = ManifestMeta {
        key: key.clone(),
        time: counter,
        reason: "snapshot".into(),
        title: None,
        parent,
        full,
        deflate: false,
        tx_id: [counter as u8; 16],
        pub_id: None,
    };
    let payload = ManifestPayload {
        files: BTreeMap::from([(
            "Story.md".into(),
            ArchiveRow {
                blob: Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap(),
                size,
                live_key: None,
                ident: None,
            },
        )]),
        removed: BTreeSet::new(),
        observations: BTreeMap::from([(
            witness,
            Stamp {
                counter: stamp,
                device: key.device().clone(),
            },
        )]),
        coverage: Coverage {
            file_max: 5_000_000,
            omitted: BTreeMap::new(),
            unknown: BTreeSet::new(),
        },
    };
    let wire = key.wire_key();
    let sealed = envelope::seal(
        h.keys.content.expose(),
        &Context::new("hist", &h.keys.rpid, &wire),
        &meta.canonical_json(),
        &payload.canonical_json(),
    )
    .unwrap();
    let key = Key::parse_remote(&wire).unwrap();
    let version = h.remote.plant_history(&key, sealed);
    (key, version)
}

fn start() -> (Harness, usize) {
    let mut h = Harness::new(true);
    h.remote = remote::mem::MemRemote::hosted_with_epoch();
    let dev = h.add_device(false);
    (h, dev)
}

fn refresh(h: &mut Harness, dev: usize) {
    h.ping(dev);
    h.advance(1_200);
    h.drive(dev);
}

#[test]
fn history_cut_equivalent_rewrite_survives_restart_without_segments() {
    for equivalent in [true, false] {
        let (mut h, dev) = start();
        let (base, _) = plant(&mut h, 1, None, true, 11);
        let (_, original) = plant(&mut h, 2, Some(1), false, 12);
        h.drive(dev);
        let mut state = h.saved_state(dev);
        assert_eq!(state.history.floors[&[1; 16]].counter, 12);
        assert_eq!(state.history.accepted_cursor, state.history.walk_cursor);
        assert_eq!(state.history.heads[&device("dbbbbbbb")].version, original);
        state.history.segments.clear();
        h.saved[dev].0 = state.to_json().into_bytes();
        h.crash(dev);
        assert!(h.remote.server_delete(&base));
        let (_, rewritten) =
            plant_archive(&mut h, 2, Some(1), true, 12, if equivalent { 1 } else { 2 });
        h.drive(dev);
        let history = h.saved_state(dev).history;
        assert_eq!(history.floors[&[1; 16]].counter, 12);
        assert_eq!(history.accepted_cursor == history.walk_cursor, equivalent);
        assert_eq!(
            history.heads[&device("dbbbbbbb")].version,
            if equivalent { rewritten } else { original }
        );
    }
}

#[test]
fn history_cut_retains_a_missing_or_regressed_head_and_its_floor() {
    let (mut h, dev) = start();
    let (_, _) = plant(&mut h, 1, None, true, 11);
    let (latest, _) = plant(&mut h, 2, Some(1), true, 12);
    h.drive(dev);
    let accepted = h.saved_state(dev).history.accepted_cursor;
    assert!(h.remote.server_delete(&latest));
    refresh(&mut h, dev);
    let history = h.saved_state(dev).history;
    assert_eq!(history.floors[&[1; 16]].counter, 12);
    assert_eq!(history.heads[&device("dbbbbbbb")].evidence.key.counter(), 2);
    assert_eq!(history.accepted_cursor, accepted);
    assert_ne!(history.walk_cursor, accepted);
}

#[test]
fn history_cut_reuses_checked_segments_across_410_budget_and_restart() {
    let (mut h, dev) = start();
    h.drive(dev);
    plant(&mut h, 1, None, true, 11);
    plant(&mut h, 2, Some(1), false, 12);
    plant(&mut h, 3, Some(2), false, 13);
    h.remote.set_page_len(1);
    h.remote.expire_cursors();
    h.ping(dev);
    h.advance(1_200);
    let mut gets = Vec::new();
    let mut pauses = 0;
    for _ in 0..120 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Get { key })) = &step
            && key.as_str().starts_with("h/")
        {
            gets.push(key.clone());
            if pauses < 2 && h.saved_state(dev).history.segments.len() == pauses + 1 {
                gets.pop();
                pauses += 1;
                let fault = Err(Fault::Budget {
                    scope: BudgetScope::Reads,
                    wait: crate::remote::BudgetWait::For(86_400_000),
                });
                let op = RemoteOp::Get { key: key.clone() };
                h.gov.report_remote(h.at(), &op, &fault, &mut || 5);
                let now = h.at();
                h.devices[dev].engine.finish(now, Done::Remote(fault));
                assert_eq!(h.saved_state(dev).history.segments.len(), pauses);
                if pauses == 2 {
                    h.crash(dev);
                }
                h.advance(86_400_001);
                continue;
            }
        }
        if h.run_staged(dev, step).is_some() {
            if h.saved_state(dev)
                .history
                .floors
                .get(&[1; 16])
                .is_some_and(|s| s.counter == 13)
            {
                break;
            }
            h.advance(1_200);
        }
    }
    assert_eq!(pauses, 2);
    assert_eq!(gets.len(), 3);
    assert_eq!(gets.iter().collect::<BTreeSet<_>>().len(), 3);
    let history = h.saved_state(dev).history;
    assert_eq!(history.floors[&[1; 16]].counter, 13);
    assert!(history.listing_cursor.is_some());
    assert_eq!(history.accepted_cursor, history.walk_cursor);
}

#[test]
fn history_cut_failed_head_save_keeps_old_durable_cut() {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 12);
    for _ in 0..60 {
        let step = h.poll_step(dev);
        if let Step::Persist { state, .. } = &step
            && !SyncState::parse(state).unwrap().history.heads.is_empty()
        {
            h.fail_persist[dev] = 1;
            h.run_staged(dev, step);
            assert!(h.devices[dev].engine.status(&h.gov).state_not_saved);
            let durable = h.saved_state(dev).history;
            assert!(durable.heads.is_empty());
            assert!(durable.floors.is_empty());
            assert_ne!(durable.accepted_cursor, durable.walk_cursor);
            h.crash(dev);
            h.advance(2_000);
            h.drive(dev);
            assert_eq!(h.saved_state(dev).history.floors[&[1; 16]].counter, 12);
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("head save did not run");
}

#[test]
fn history_cut_e4_rewrite_requires_cold_catchup() {
    let (h, _) = start();
    let state = SyncState::parse(include_bytes!("e4-vault.json")).unwrap();
    assert!(state.cursor.is_some());
    assert_eq!(state.history, crate::state::HistoryState::default());
    let mut engine = Engine::new(
        state,
        64,
        vault_keys(),
        Binding {
            remote_project_id: Some("p1".into()),
            first_sync: false,
        },
        h.remote.caps(),
        config("0.1.0-alpha.5"),
    )
    .unwrap();
    let step = engine.poll(h.at(), &h.gov, &mut || 4);
    assert!(matches!(
        step,
        Step::Io(Io::Remote(RemoteOp::Changes {
            prefix: remote::Prefix::All,
            since: None,
        }))
    ));
}

#[test]
fn history_cut_saved_epoch_mismatch_requires_retry_and_relist() {
    let (mut h, dev) = start();
    h.drive(dev);
    let old = h
        .saved_state(dev)
        .history
        .live_epoch
        .expect("accepted epoch is saved");
    h.crash(dev);
    let now = h.at();
    assert!(matches!(
        h.poll_step(dev),
        Step::Io(Io::Remote(RemoteOp::Changes { since: Some(_), .. }))
    ));
    let changed = ProofEpoch::parse("different").unwrap();
    assert_ne!(old, changed);
    assert!(!h.devices[dev].engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: Some(changed.clone()),
            result: Ok(Reply::Changes {
                items: vec![],
                cursor: Cursor::new("wrong-cut".into()),
                more: false
            }),
            budget_key: None,
        }
    ));
    let status = h.devices[dev].engine.status(&h.gov);
    assert!(status.epoch_held);
    assert!(!status.relist_paused);
    assert_eq!(h.saved_state(dev).history.live_epoch, Some(old));
    h.devices[dev].engine.apply_retry();
    assert!(matches!(
        h.poll_step(dev),
        Step::Io(Io::Remote(RemoteOp::List {
            prefix: remote::Prefix::All,
            ..
        }))
    ));
}

#[test]
fn history_cut_relist_overlays_short_pages_from_the_first_cursor() {
    let (mut h, dev) = start();
    h.drive(dev);
    let epoch = h.saved_state(dev).history.live_epoch;
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.start_round(now, true);
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::Changes { .. }))
    ));
    engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: epoch.clone(),
            result: Err(Fault::CursorExpired),
            budget_key: None,
        },
    );
    let first = Cursor::new("z-before-list".into());
    let after = Key::parse_remote("k/project").unwrap();
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::List { after: None, .. }))
    ));
    engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: epoch.clone(),
            result: Ok(Reply::Listed {
                items: vec![],
                next: Some(after.clone()),
                cursor: Some(first.clone()),
            }),
            budget_key: None,
        },
    );
    assert!(
        matches!(engine.poll(now, &h.gov, &mut || 5), Step::Io(Io::Remote(RemoteOp::List { after: Some(got), .. })) if got == after)
    );
    engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: epoch.clone(),
            result: Ok(Reply::Listed {
                items: vec![],
                next: None,
                cursor: None,
            }),
            budget_key: None,
        },
    );
    assert!(
        matches!(engine.poll(now, &h.gov, &mut || 5), Step::Io(Io::Remote(RemoteOp::Changes { since: Some(got), prefix: remote::Prefix::All })) if got == first)
    );
    let empty_page = Cursor::new("a-short-empty".into());
    engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: epoch.clone(),
            result: Ok(Reply::Changes {
                items: vec![],
                cursor: empty_page.clone(),
                more: true,
            }),
            budget_key: None,
        },
    );
    assert!(
        matches!(engine.poll(now, &h.gov, &mut || 5), Step::Io(Io::Remote(RemoteOp::Changes { since: Some(got), .. })) if got == empty_page)
    );
    let end = Cursor::new("w-observed-end".into());
    engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch,
            result: Ok(Reply::Changes {
                items: vec![],
                cursor: end.clone(),
                more: false,
            }),
            budget_key: None,
        },
    );
    assert_eq!(engine.state.history.listing_cursor, Some(first));
    assert_eq!(engine.state.history.accepted_cursor, Some(end));
}

#[test]
fn history_cut_reconciles_a_live_get_that_outran_its_row() {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 10);
    let key = h.key_of("notes/Story.md", None);
    let first = h.plant_file(&key, "notes/Story.md", None, b"first".to_vec());
    for _ in 0..30 {
        let step = h.poll_step(dev);
        if matches!(&step, Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == &key) {
            let later = h.plant_rule2(&key, "notes/Story.md", None, b"replacement".to_vec());
            assert_ne!(first, later);
            h.run_staged(dev, step);
            assert!(matches!(
                h.poll_step(dev),
                Step::Io(Io::Remote(RemoteOp::Changes {
                    since: Some(_),
                    prefix: remote::Prefix::All
                }))
            ));
            h.drive(dev);
            let state = h.saved_state(dev);
            assert_eq!(state.pending[&key].version, later);
            assert!(
                state.history.accepted_cursor.is_none(),
                "the newer envelope leaves the cut incomplete"
            );
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("the live object's GET never ran");
}

#[test]
fn an_unproved_live_row_survives_restart_and_requires_exact_history_relist() {
    let (mut h, dev) = start();
    h.drive(dev);
    let accepted = h.saved_state(dev).history.accepted_cursor;
    let key = h.key_of("notes/Story.md", None);
    let first = h.plant_file(&key, "notes/Story.md", None, b"first".to_vec());
    h.ping(dev);
    h.advance(1_200);
    let mut raced = false;
    for _ in 0..30 {
        let step = h.poll_step(dev);
        if matches!(&step, Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == &key) {
            let bytes = b"later";
            let meta = FileMeta {
                path: "notes/Story.md".into(),
                stamp: Stamp {
                    counter: 2,
                    device: device("dbbbbbbb"),
                },
                base: Some(Stamp {
                    counter: 1,
                    device: device("dbbbbbbb"),
                }),
                size: 5,
                blake3: B3::of(bytes),
                deflate: false,
                blob: None,
                ident: None,
                rule: meta::RULE,
            };
            let body = vault::seal_file(&h.keys, &key, &meta, bytes).unwrap();
            assert!(matches!(
                h.remote.exec(&RemoteOp::Put {
                    key: key.clone(),
                    cond: Cond::IfMatch(first.clone()),
                    body,
                    epoch: None,
                }),
                Ok(Reply::Stored { .. })
            ));
            raced = true;
        }
        if h.run_staged(dev, step).is_some() || raced {
            break;
        }
    }
    assert!(raced);
    for _ in 0..20 {
        let step = h.poll_step(dev);
        if matches!(&step, Step::Io(Io::Remote(RemoteOp::List { .. }))) {
            break;
        }
        if h.run_staged(dev, step).is_some() {
            break;
        }
    }
    let state = h.saved_state(dev);
    assert_eq!(
        state.history.exact_gaps,
        BTreeMap::from([(key.clone(), GapReason::Mismatch)])
    );
    assert_eq!(state.history.accepted_cursor, accepted);

    h.crash(dev);
    let engine = &mut h.devices[dev].engine;
    let mut empty = FetchState::new(FetchMode::Changes, false);
    empty.feed_cursor = engine.state().cursor.clone();
    engine.reconcile_history_inventory(Millis::from_u64(0), &empty);
    assert_eq!(
        engine.state.history.exact_gaps,
        BTreeMap::from([(key, GapReason::Mismatch)])
    );
    assert_eq!(engine.state.history.accepted_cursor, accepted);

    plant(&mut h, 1, None, true, 10);
    refresh(&mut h, dev);
    let state = h.saved_state(dev);
    assert!(state.history.exact_gaps.is_empty());
    assert!(state.history.heads.contains_key(&device("dbbbbbbb")));
    assert_ne!(state.history.accepted_cursor, accepted);
    assert_eq!(state.history.accepted_cursor, state.history.walk_cursor);
}

#[test]
fn history_cut_gives_live_reads_priority_and_checks_for_missed_hints() {
    let (mut h, dev) = start();
    let (head, _) = plant(&mut h, 1, None, true, 10);
    let path = "manuscript/Story.md";
    let ident = "s1scene1";
    let body = scene(ident, "live");
    let key = h.key_of(path, Some(ident));
    h.plant_file(&key, path, Ident::parse(ident), body.clone());
    h.write(dev, path, body, Origin::Other);
    let mut reads = Vec::new();
    let mut rewrote = false;
    for _ in 0..70 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Get { key })) = &step {
            reads.push(key.clone());
        }
        let saving = matches!(
            &step,
            Step::Io(Io::Local(LocalOp::History(HistoryIo::Save { .. })))
        );
        let wait = h.run_staged(dev, step);
        if saving && !rewrote {
            plant(&mut h, 1, None, true, 11);
            rewrote = true;
        }
        if !h.saved[dev].0.is_empty()
            && h.saved_state(dev)
                .history
                .floors
                .get(&[1; 16])
                .is_some_and(|stamp| stamp.counter == 11)
        {
            break;
        }
        if let Some(Step::Wait(Some(at))) = wait {
            h.advance(at.as_u64().saturating_sub(h.at().as_u64()).max(1));
        } else if wait.is_some() {
            break;
        }
    }
    assert!(rewrote);
    assert_eq!(reads, [key, head.clone(), head]);
    assert_eq!(h.saved_state(dev).history.floors[&[1; 16]].counter, 11);
}

#[test]
fn history_cut_corrupt_segments_are_refetched() {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 11);
    h.drive(dev);
    let mut state = h.saved_state(dev);
    let name = state.history.segment_names().into_iter().next().unwrap();
    h.devices[dev]
        .local
        .exec(&LocalOp::History(HistoryIo::Save {
            name,
            bytes: std::sync::Arc::from(&b"corrupt"[..]),
        }))
        .unwrap();
    plant(&mut h, 2, Some(1), false, 12);
    let before = h.counts[dev].gets;
    refresh(&mut h, dev);
    assert_eq!(h.counts[dev].gets - before, 2);
    state = h.saved_state(dev);
    assert_eq!(state.history.floors[&[1; 16]].counter, 12);
    assert_eq!(state.history.accepted_cursor, state.history.walk_cursor);
}

#[test]
fn history_cut_evicts_completed_segments_before_stopping_active_capacity() {
    let (mut h, dev) = start();
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let device = device("dbbbbbbb");
    let head = HistoryKey::new(device.clone(), 18).unwrap();
    let pending = HistoryKey::new(device.clone(), 1).unwrap();
    let rows: Vec<_> = (2..=18)
        .map(|n| {
            (
                HistoryKey::new(device.clone(), n).unwrap(),
                HistoryRow {
                    version: Version::new(format!("v{n}")),
                    hash: [n as u8; 32],
                    size: 16 * 1024 * 1024,
                },
            )
        })
        .collect();
    engine.state.history.segments.extend(rows.clone());
    engine.history_read.active = Some(Walk {
        head,
        lowest: pending.clone(),
        next: Some(pending.clone()),
        chain: rows[1..].iter().map(|(key, _)| key.clone()).collect(),
        base: None,
    });
    assert!(!engine.make_segment_room(&pending, 16 * 1024 * 1024));
    assert!(!engine.state.history.segments.contains_key(&rows[0].0));
    assert_eq!(engine.state.history.segments.len(), 16);
    engine.state.history.floors.insert(
        [1; 16],
        Stamp {
            counter: 12,
            device,
        },
    );
    engine.stop_history_capacity();
    assert!(engine.poll_history(now, &h.gov).is_none());
    assert_eq!(engine.state.history.floors[&[1; 16]].counter, 12);
    assert!(
        engine
            .status(&h.gov)
            .notices
            .iter()
            .any(|notice| notice.kind == RoundKind::HistoryEvidenceCapacity)
    );
}

#[test]
fn history_cut_unfiltered_feed_and_relist_void_blob_existence() {
    for relist in [false, true] {
        let (mut h, dev) = start();
        let key = Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
        let version = h.remote.plant_history(&key, b"fixture".to_vec());
        h.drive(dev);
        h.devices[dev]
            .engine
            .plant_blob_proof(key.id().to_owned(), version);
        assert!(h.devices[dev].engine.blob_known(&key, key.id()));
        assert!(h.remote.server_delete(&key));
        if relist {
            h.remote.expire_cursors();
        }
        refresh(&mut h, dev);
        assert!(!h.devices[dev].engine.blob_known(&key, key.id()));
        assert_eq!(h.saved_state(dev).history.listing_cursor.is_some(), relist);
    }
}

#[test]
fn a_present_412_and_missing_get_pace_the_create_without_caching_an_object() {
    let (mut h, dev) = start();
    h.drive(dev);
    let path = "research/Story.txt";
    let key = h.key_of(path, None);
    h.write(dev, path, b"local".to_vec(), Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    for _ in 0..40 {
        let step = h.poll_step(dev);
        if !matches!(&step, Step::Io(Io::Remote(RemoteOp::Put { key: sent, cond: Cond::IfNoneMatchAny, .. })) if sent == &key)
        {
            assert!(h.run_staged(dev, step).is_none());
            continue;
        }
        let push = h.devices[dev].engine.sending.as_ref().unwrap().push.clone();
        let version = h.plant_file(&key, path, None, b"vault".to_vec());
        h.remote.set_hidden(&key, true);
        h.run_staged(dev, step);
        let get = h.poll_step(dev);
        assert!(matches!(&get, Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == &key));
        h.run_staged(dev, get);

        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        assert_eq!(engine.contradicted_creates.get(&key), Some(&version));
        assert!(engine.stale_recheck_at(&key).is_none());
        assert!(
            !engine
                .index
                .contains_key(&(key.clone(), version.as_str().to_owned()))
        );
        engine.queue.push_front(push);
        let next = engine.poll_push(now, &h.gov);
        assert!(!matches!(next, Step::Io(Io::Remote(RemoteOp::Put { .. }))));
        assert_eq!(engine.stale_recheck_at(&key), Some(now.as_u64() + 60_000));
        return;
    }
    panic!("the create never ran");
}

#[test]
fn history_cut_verified_412_does_not_storm_when_get_is_missing() {
    use crate::sim::{Mix, World, gen_ops_mix};
    let mut world = World::new(522, true);
    world.run(&gen_ops_mix(522, 80, Mix::Standard));
    assert!(world.quiesce());
    let mut counts = BTreeMap::new();
    for put in world.puts {
        if !put.stored && !put.lost {
            *counts.entry((put.dev, put.key, put.at)).or_insert(0) += 1;
        }
    }
    assert!(counts.values().all(|&count| count <= 2));
}

#[test]
fn hosted_live_reconciliation_preserves_the_existing_convergence_cases() {
    use crate::sim::{Mix, Summary, World, check, gen_ops_mix};

    for (seed, mix, delay) in [
        (124, Mix::Standard, 0),
        (202, Mix::Standard, 61_000),
        (248, Mix::Standard, 0),
        (326, Mix::Standard, 0),
        (222, Mix::Shifted, 0),
        (279, Mix::Shifted, 61_000),
    ] {
        let mut world = World::new(seed, true);
        world.run(&gen_ops_mix(seed, 80, mix));
        if delay > 0 {
            world.advance(delay);
            world.settle();
        }
        assert!(world.quiesce(), "{mix:?} {seed} did not converge");
        assert!(
            world.requests.len() < 1_000,
            "{mix:?} {seed} repeated reads or writes after a contradictory reply"
        );
        let summary = Summary::gather(&mut world, true);
        let findings = check(&summary, &world.keys);
        assert!(
            findings.iter().all(|finding| !matches!(
                finding.check,
                "I2" | "I2-base" | "I2-wait" | "I4" | "P3"
            )),
            "{mix:?} {seed}: {findings:?}"
        );
    }
}

#[test]
fn history_cut_reconciles_a_blob_version_before_joining_the_pointer() {
    let (mut h, dev) = start();
    h.drive(dev);
    let now = h.at();
    let key = h.key_of("research/blob.txt", None);
    let blob = Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let version = Version::new("selected".into());
    let cursor = Cursor::new("last-cut-page".into());
    let meta = Box::new(FileMeta {
        path: "research/blob.txt".into(),
        stamp: Stamp {
            device: device("dbbbbbbb"),
            counter: 12,
        },
        base: None,
        size: 1,
        blake3: B3::of(b"x"),
        deflate: false,
        blob: Some(BlobRef {
            id: blob.id().into(),
            size: 1,
        }),
        ident: None,
        rule: crate::meta::RULE,
    });
    let engine = &mut h.devices[dev].engine;
    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch.feed_cursor = Some(cursor.clone());
    fetch.blob_rows.insert(
        blob.clone(),
        RowVer {
            version: version.clone(),
            size: 1,
            parts: 1,
            hash: None,
        },
    );
    fetch.get_queue.push_back(GetSlot::Blob {
        fkey: key.clone(),
        version: version.clone(),
        meta: meta.clone(),
    });
    engine.fetch = Some(fetch);
    engine.stage = Stage::Fetch;
    engine.complete_blob_get(
        now,
        key,
        version,
        meta,
        Ok(Reply::Object {
            version: Version::new("new-row".into()),
            parts: 1,
            body: Body::inline(vec![]),
        }),
    );
    assert!(matches!(engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::Changes { since: Some(got), .. })) if got == cursor));
}

#[test]
fn history_cut_resuming_a_walk_yields_to_ready_live_reads() {
    let (mut h, dev) = start();
    let (head, _) = plant(&mut h, 1, None, true, 12);
    for _ in 0..30 {
        let step = h.poll_step(dev);
        if matches!(&step, Step::Io(Io::Remote(RemoteOp::Get { key })) if key == &head) {
            let now = h.at();
            h.devices[dev]
                .engine
                .finish(now, Done::Remote(Err(Fault::Lost)));
            let key = h.key_of("research/Fresh.txt", None);
            h.plant_file(
                &key,
                "research/Fresh.txt",
                None,
                b"ready live bytes".to_vec(),
            );
            h.ping(dev);
            h.advance(1_200);
            let step = h.poll_step(dev);
            assert!(matches!(
                &step,
                Step::Io(Io::Remote(RemoteOp::Changes { .. }))
            ));
            h.run_staged(dev, step);
            let step = h.poll_step(dev);
            assert!(
                matches!(&step, Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == &key)
            );
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("the History read did not become ready");
}

#[test]
fn c3b_complete_absence_resolves_a_gap_but_incremental_silence_does_not() {
    let (mut h, dev) = start();
    h.drive(dev);
    let key = h.key_of("notes/vanished.md", None);
    let engine = &mut h.devices[dev].engine;
    let accepted = engine.state.history.accepted_cursor.clone();
    engine
        .state
        .history
        .exact_gaps
        .insert(key.clone(), GapReason::Mismatch);

    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch.feed_cursor = Some(Cursor::new("incremental-cut".into()));
    engine.reconcile_history_inventory(Millis::from_u64(0), &fetch);
    assert!(engine.state.history.exact_gaps.contains_key(&key));
    assert_eq!(engine.state.history.accepted_cursor, accepted);

    fetch.complete_view = true;
    fetch.feed_cursor = Some(Cursor::new("complete-cut".into()));
    engine.reconcile_history_inventory(Millis::from_u64(0), &fetch);
    assert!(engine.state.history.exact_gaps.is_empty());
    assert_eq!(engine.state.history.accepted_cursor, fetch.feed_cursor);
}

#[test]
fn c3b_epoch_retry_confirms_live_fence_while_history_holds_a_gap() {
    let (mut h, dev) = start();
    h.drive(dev);
    let accepted = h.saved_state(dev).history.accepted_cursor;
    let key = h.key_of("notes/raced.md", None);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.hold_epoch(None);
    engine.apply_retry();
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 0),
        Step::Io(Io::Remote(RemoteOp::List { .. }))
    ));
    let epoch = ProofEpoch::parse("new-epoch").unwrap();
    engine.proof_epoch = Some(epoch.clone());
    engine.outstanding = None;
    let mut fetch = FetchState::new(FetchMode::Changes, true);
    fetch.feed_cursor = Some(Cursor::new("new-epoch-cut".into()));
    fetch.rows.insert(key.clone(), review_row("listed"));
    fetch.mismatches.insert(key.clone());
    fetch.get_queue.push_back(GetSlot::Fetch(key.clone()));
    engine.fetch = Some(fetch);
    assert!(engine.reconcile_get_version(now, &key, &key, Some(&Version::new("raced".into()))));

    h.drive(dev);
    let saved = h.saved_state(dev);
    assert_eq!(saved.history.live_epoch, Some(epoch));
    assert_eq!(saved.cursor, saved.history.walk_cursor);
    assert_eq!(saved.history.accepted_cursor, accepted);
    assert!(saved.history.exact_gaps.contains_key(&key));
    assert_eq!(saved.pending[&key].version.as_str(), "listed");
    assert!(!h.devices[dev].engine.awaiting_write_epoch());
}

#[test]
fn c3b_e4_matching_entry_contributes_its_authenticated_stamp() {
    e4_catchup_observes_the_current_stamp(false);
}

#[test]
fn c3c_e4_catchup_opens_a_restore_incarnations_fresh_version() {
    e4_catchup_observes_the_current_stamp(true);
}

fn e4_catchup_observes_the_current_stamp(restored: bool) {
    let (mut h, dev) = start();
    let path = "notes/Story.md";
    let key = h.key_of(path, None);
    let version = h.plant_file(&key, path, None, b"first".to_vec());
    let fixture = include_str!("e4-vault.json");
    let mut json: serde_json::Value = serde_json::from_str(fixture).unwrap();
    json["entries"][key.as_str()] = serde_json::json!({
        "path": path,
        "version": if restored { "previous-incarnation" } else { version.as_str() },
        "stamp": [if restored { 99 } else { 1 }, "dbbbbbbb"],
        "base": {"blake3": B3::of(b"first").to_b64url(), "size": 5},
        "ident": null
    });
    let fixture = serde_json::to_vec(&json).unwrap();
    let state = SyncState::parse(&fixture).unwrap();
    assert!(state.history.floors.is_empty());
    h.devices[dev].engine = Engine::new(
        state,
        64,
        vault_keys(),
        Binding {
            remote_project_id: Some("p1".into()),
            first_sync: false,
        },
        h.remote.caps(),
        config("0.1.0-alpha.5"),
    )
    .unwrap();
    h.drive(dev);
    let state = h.saved_state(dev);
    assert!(state.history.accepted_cursor.is_some());
    assert_eq!(
        state.history.floors.get(&decode_id(key.id()).unwrap()),
        Some(&Stamp {
            counter: 1,
            device: device("dbbbbbbb")
        })
    );
}

#[test]
fn c3b_fenced_put_waits_for_a_new_durable_live_cut() {
    let (mut h, dev) = start();
    let path = "research/Local.txt";
    let key = h.key_of(path, None);
    h.write(dev, path, b"first draft".to_vec(), Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    h.drive(dev);
    let saved = h.saved_state(dev);
    assert!(saved.entries.contains_key(&key));
    h.write(dev, path, b"second draft".to_vec(), Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    h.devices[dev].engine.fetch_forced = true;
    h.devices[dev].engine.lease_persisted = 128;
    assert!(matches!(
        h.poll_step(dev),
        Step::Io(Io::Remote(RemoteOp::Changes { since: Some(_), .. }))
    ));
    let now = h.at();
    let cursor = Cursor::new("quiet-new-cut".into());
    assert!(h.devices[dev].engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: saved.history.live_epoch.clone(),
            result: Ok(Reply::Changes {
                items: vec![],
                cursor: cursor.clone(),
                more: false
            }),
            budget_key: None,
        },
    ));
    for _ in 0..40 {
        let step = h.poll_step(dev);
        match &step {
            Step::Persist { state, .. } => {
                let state = SyncState::parse(state).unwrap();
                assert_eq!(state.cursor, Some(cursor.clone()));
                assert_eq!(state.history.accepted_cursor, Some(cursor));
                assert_eq!(state.history.live_epoch, saved.history.live_epoch);
                h.fail_persist[dev] = 1;
                h.run_staged(dev, step);
                assert!(matches!(h.poll_step(dev), Step::Wait(_)));
                assert_eq!(h.saved_state(dev).cursor, saved.cursor);
                h.advance(2_001);
                let retry = h.poll_step(dev);
                assert!(matches!(retry, Step::Persist { .. }));
                h.run_staged(dev, retry);
                assert!(h.commit_remote_without_finish(dev).write_epoch().is_some());
                return;
            }
            Step::Io(Io::Remote(RemoteOp::Put { .. })) => {
                panic!("PUT escaped before the live cut save")
            }
            _ => assert!(h.run_staged(dev, step).is_none()),
        }
    }
    panic!("local work did not reach its live cut save");
}

fn review_row(version: &str) -> RowVer {
    RowVer {
        version: Version::new(version.into()),
        hash: None,
        parts: 1,
        size: 1,
    }
}

#[test]
fn c3b_412_open_joins_the_authenticated_stamp() {
    let (mut h, dev) = start();
    h.drive(dev);
    let key = h.key_of("notes/412.md", None);
    let version = h.plant_file(&key, "notes/412.md", None, b"other".to_vec());
    let Ok(Reply::Object { body, .. }) = h.remote.exec(&RemoteOp::Get { key: key.clone() }) else {
        panic!("sealed conflict fixture");
    };
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.open_412_fetched(now, &key, &version, body.bytes());
    assert_eq!(
        engine
            .state
            .history
            .floors
            .get(&decode_id(key.id()).unwrap()),
        Some(&Stamp {
            counter: 1,
            device: device("dbbbbbbb")
        })
    );
}

#[test]
fn c3b_pending_get_checks_the_version_during_incremental_silence() {
    let (mut h, dev) = start();
    h.drive(dev);
    let key = h.key_of("notes/pending.md", None);
    let engine = &mut h.devices[dev].engine;
    engine.state.pending.insert(
        key.clone(),
        Pending {
            version: Version::new("pending".into()),
            hold: None,
        },
    );
    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch.feed_cursor = Some(Cursor::new("incremental-cut".into()));
    fetch.get_queue.push_back(GetSlot::Fetch(key.clone()));
    engine.fetch = Some(fetch);
    assert!(!engine.reconcile_get_version(
        Millis::from_u64(0),
        &key,
        &key,
        Some(&Version::new("different".into()))
    ));
    assert!(engine.fetch.as_ref().unwrap().exact_gaps.contains(&key));
}

#[test]
fn c3b_second_version_mismatch_discards_the_range_prefix() {
    let (mut h, dev) = start();
    let engine = &mut h.devices[dev].engine;
    let key = Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let file = Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let mut fetch = FetchState::new(FetchMode::Changes, true);
    fetch.blob_rows.insert(key.clone(), review_row("expected"));
    fetch.mismatches.insert(key.clone());
    engine.fetch = Some(fetch);
    engine.range = Some(RangeProgress {
        key: key.clone(),
        first: None,
        buf: vec![1],
    });
    assert!(engine.reconcile_get_version(
        Millis::from_u64(0),
        &key,
        &file,
        Some(&Version::new("different".into()))
    ));
    assert!(engine.range.is_none());
}

#[test]
fn c3b_segment_eviction_prefers_a_completed_device() {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 10);
    h.drive(dev);
    let engine = &mut h.devices[dev].engine;
    let completed = HistoryKey::new(device("dbbbbbbb"), 1).unwrap();
    let incomplete = HistoryKey::new(device("daaaaaaa"), 1).unwrap();
    let next = HistoryKey::new(device("dccccccc"), 1).unwrap();
    assert!(engine.state.history.heads.contains_key(completed.device()));
    let row = HistoryRow {
        version: Version::new("cached".into()),
        hash: [0; 32],
        size: SEGMENT_CAP / 2,
    };
    engine
        .state
        .history
        .segments
        .insert(completed.clone(), row.clone());
    engine
        .state
        .history
        .segments
        .insert(incomplete.clone(), row);
    engine.history_read.active = Some(Walk {
        head: next.clone(),
        lowest: next.clone(),
        next: Some(next.clone()),
        chain: vec![],
        base: None,
    });
    assert!(engine.make_segment_room(&next, 1));
    assert!(!engine.state.history.segments.contains_key(&completed));
    assert!(engine.state.history.segments.contains_key(&incomplete));
}

#[test]
fn c3b_capacity_stop_saves_dropped_references_before_sweeping() {
    let (mut h, dev) = start();
    h.drive(dev);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let device = device("dbbbbbbb");
    let dropped = HistoryKey::new(device.clone(), 1).unwrap();
    let active = HistoryKey::new(device.clone(), 2).unwrap();
    let next = HistoryKey::new(device, 3).unwrap();
    let row = |size| HistoryRow {
        version: Version::new("cached".into()),
        hash: [0; 32],
        size,
    };
    engine.state.history.rows.insert(next.clone(), row(8));
    engine
        .state
        .history
        .segments
        .insert(dropped.clone(), row(1));
    engine
        .state
        .history
        .segments
        .insert(active.clone(), row(SEGMENT_CAP - 1));
    engine.state.history.walk_cursor = Some(Cursor::new("unaccepted".into()));
    engine.history_read.parked = false;
    engine.history_read.active = Some(Walk {
        head: active.clone(),
        lowest: next.clone(),
        next: Some(next),
        chain: vec![active.clone()],
        base: None,
    });
    let Some(Step::Persist { state, .. }) = engine.poll_history(now, &h.gov) else {
        panic!("capacity stop did not save the evicted references");
    };
    let state = SyncState::parse(&state).unwrap();
    assert!(!state.history.segments.contains_key(&dropped));
    assert!(state.history.segments.contains_key(&active));
    engine.finish(now, Done::Persisted(Ok(())));
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 0),
        Step::Io(Io::Local(LocalOp::History(HistoryIo::Sweep(keep))))
            if keep == state.history.segment_names()
    ));
}

#[test]
fn c3c_list_page_two_404_cannot_complete_a_relist() {
    c3c_page_two_404(true);
}

#[test]
fn c3c_changes_page_two_404_cannot_complete_a_relist() {
    c3c_page_two_404(false);
}

fn c3c_page_two_404(list: bool) {
    let (mut h, dev) = start();
    let (head, _) = plant(&mut h, 1, None, true, 11);
    h.drive(dev);
    let gap = h.key_of("notes/unresolved.md", None);
    let engine = &mut h.devices[dev].engine;
    engine
        .state
        .history
        .exact_gaps
        .insert(gap.clone(), GapReason::Mismatch);
    let prior = engine.state.clone();
    let epoch = prior.history.live_epoch.clone();
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.start_round(now, true);
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::Changes { .. }))
    ));
    let land = |engine: &mut Engine, result| {
        assert!(engine.finish_remote(
            now,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch: epoch.clone(),
                result,
                budget_key: None,
            }
        ));
    };
    land(engine, Err(Fault::CursorExpired));
    let anchor = Cursor::new("list-anchor".into());
    let after = Key::parse_remote("k/project").unwrap();
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::List { after: None, .. }))
    ));
    land(
        engine,
        Ok(Reply::Listed {
            items: vec![],
            next: list.then(|| after.clone()),
            cursor: Some(anchor.clone()),
        }),
    );
    let next = Cursor::new("short-changes-page".into());
    if !list {
        assert!(matches!(
            engine.poll(now, &h.gov, &mut || 5),
            Step::Io(Io::Remote(RemoteOp::Changes { since: Some(got), .. })) if got == anchor
        ));
        land(
            engine,
            Ok(Reply::Changes {
                items: vec![],
                cursor: next.clone(),
                more: true,
            }),
        );
    }
    let assert_page_two = |engine: &mut Engine| {
        let step = engine.poll(now, &h.gov, &mut || 5);
        assert!(
            if list {
                matches!(step, Step::Io(Io::Remote(RemoteOp::List { after: Some(got), .. })) if got == after)
            } else {
                matches!(step, Step::Io(Io::Remote(RemoteOp::Changes { since: Some(got), .. })) if got == next)
            },
            "page two must be retried"
        );
    };
    for _ in 0..2 {
        assert_page_two(engine);
        land(engine, Err(Fault::NotFound));
        assert_eq!(engine.state.cursor, prior.cursor);
        assert_eq!(engine.state.history.walk_cursor, prior.history.walk_cursor);
        assert_eq!(
            engine.state.history.accepted_cursor,
            prior.history.accepted_cursor
        );
        assert_eq!(engine.state.history.rows, prior.history.rows);
        assert!(engine.state.history.exact_gaps.contains_key(&gap));
    }
    assert!(
        engine
            .state
            .history
            .rows
            .contains_key(&HistoryKey::parse(head.as_str()).unwrap())
    );
}

#[test]
fn c3c_pending_404_holds_the_history_cut_until_inventory_confirms_absence() {
    let (mut h, dev) = start();
    h.drive(dev);
    let saved = h.saved_state(dev);
    let key = h.key_of("notes/missing.md", None);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.state.pending.insert(
        key.clone(),
        Pending {
            version: Version::new("pending".into()),
            hold: None,
        },
    );
    engine.start_round(now, true);
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::Changes { since: Some(_), .. }))
    ));
    let cursor = Cursor::new("silent-cut".into());
    let land = |engine: &mut Engine, result| {
        assert!(engine.finish_remote(
            now,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch: saved.history.live_epoch.clone(),
                result,
                budget_key: None,
            }
        ));
    };
    land(
        engine,
        Ok(Reply::Changes {
            items: vec![],
            cursor: cursor.clone(),
            more: false,
        }),
    );
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == key
    ));
    land(engine, Err(Fault::NotFound));
    assert_eq!(engine.state.cursor, Some(cursor));
    assert!(engine.state.history.exact_gaps.contains_key(&key));
    assert_eq!(
        engine.state.history.accepted_cursor,
        saved.history.accepted_cursor
    );

    engine.abort_round();
    engine.start_round(now, true);
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::List { after: None, .. }))
    ));
    let anchor = Cursor::new("relist-anchor".into());
    land(
        engine,
        Ok(Reply::Listed {
            items: vec![],
            next: None,
            cursor: Some(anchor.clone()),
        }),
    );
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::Changes { since: Some(got), .. })) if got == anchor
    ));
    let confirmed = Cursor::new("confirmed-absence".into());
    land(
        engine,
        Ok(Reply::Changes {
            items: vec![],
            cursor: confirmed.clone(),
            more: false,
        }),
    );
    assert!(!engine.state.history.exact_gaps.contains_key(&key));
    assert_eq!(engine.state.history.accepted_cursor, Some(confirmed));
}

fn c3c_warm_edit() -> (Harness, usize, Key) {
    let (mut h, dev) = start();
    let path = "research/Local.txt";
    let key = h.key_of(path, None);
    h.write(dev, path, b"first draft".to_vec(), Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    h.drive(dev);
    assert!(h.saved_state(dev).entries.contains_key(&key));
    h.write(dev, path, b"second draft".to_vec(), Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    h.devices[dev].engine.lease_persisted = 128;
    (h, dev, key)
}

fn c3c_assert_floor_saved_before_put(h: &mut Harness, dev: usize, key: &Key, local: &Key) {
    let id = decode_id(key.id()).unwrap();
    let observed = h.devices[dev].engine.state.history.floors[&id].clone();
    assert!(!h.saved_state(dev).history.floors.contains_key(&id));
    for _ in 0..40 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Put { key, epoch, .. })) = &step {
            assert_eq!(key, local);
            assert!(epoch.is_some());
            assert_eq!(
                h.saved_state(dev).history.floors.get(&id),
                Some(&observed),
                "PUT escaped before saving the observed floor"
            );
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("the cached edit did not send");
}

#[test]
fn c3c_open_fetched_abort_saves_the_floor_before_a_cached_put() {
    let (mut h, dev, local) = c3c_warm_edit();
    let path = "notes/A.md";
    let key = h.key_of(path, None);
    let version = h.plant_file(&key, path, None, b"remote".to_vec());
    let Ok(object @ Reply::Object { .. }) = h.remote.exec(&RemoteOp::Get { key: key.clone() })
    else {
        panic!("sealed fetch fixture");
    };
    let now = h.at();
    let epoch = h.saved_state(dev).history.live_epoch;
    let engine = &mut h.devices[dev].engine;
    engine.start_round(now, true);
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::Changes { .. }))
    ));
    let later = Key::parse("f/zzzzzzzzzzzzzzzzzzzzzzzzzy").unwrap();
    let items = [key.clone(), later]
        .into_iter()
        .map(|key| {
            remote::Change::Now(remote::Listed {
                key,
                version: version.clone(),
                size: 1,
                hash: None,
                parts: 1,
            })
        })
        .collect();
    assert!(engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: epoch.clone(),
            result: Ok(Reply::Changes {
                items,
                cursor: Cursor::new("incomplete-cut".into()),
                more: false
            }),
            budget_key: None,
        }
    ));
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == key
    ));
    assert!(engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch,
            result: Ok(object),
            budget_key: None,
        }
    ));
    assert!(!engine.fetch.as_ref().unwrap().get_queue.is_empty());
    engine.abort_round();
    engine.start_round(now, false);
    c3c_assert_floor_saved_before_put(&mut h, dev, &key, &local);
}

#[test]
fn c3c_412_floor_is_durable_before_a_later_put() {
    let (mut h, dev, local) = c3c_warm_edit();
    let path = "notes/412.md";
    let key = h.key_of(path, None);
    let version = h.plant_file(&key, path, None, b"remote".to_vec());
    let Ok(Reply::Object { body, .. }) = h.remote.exec(&RemoteOp::Get { key: key.clone() }) else {
        panic!("sealed conflict fixture");
    };
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.open_412_fetched(now, &key, &version, body.bytes());
    engine.start_round(now, false);
    c3c_assert_floor_saved_before_put(&mut h, dev, &key, &local);
}

#[test]
fn c3c_quiet_exact_cut_does_not_save_before_an_unrelated_put() {
    let (mut h, dev, local) = c3c_warm_edit();
    let now = h.at();
    let prior = h.saved_state(dev);
    let engine = &mut h.devices[dev].engine;
    engine.start_round(now, true);
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::Changes { .. }))
    ));
    assert!(engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: prior.history.live_epoch,
            result: Ok(Reply::Changes {
                items: vec![],
                cursor: prior.cursor.unwrap(),
                more: false
            }),
            budget_key: None,
        }
    ));
    for _ in 0..40 {
        let step = h.poll_step(dev);
        match step {
            Step::Io(Io::Remote(RemoteOp::Put { key, .. })) => {
                assert_eq!(key, local);
                return;
            }
            Step::Persist { .. } => panic!("an unchanged cut forced a persist"),
            _ => assert!(h.run_staged(dev, step).is_none()),
        }
    }
    panic!("the local edit did not send");
}

#[test]
fn readpath_first_list_404_never_finalises() {
    let mut h = Harness::new(false);
    let dev = h.add_device(false);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.start_round(now, true);
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 5),
        Step::Io(Io::Remote(RemoteOp::List { after: None, .. }))
    ));
    assert!(engine.finish_remote(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: None,
            result: Err(Fault::NotFound),
            budget_key: None,
        }
    ));
    assert!(engine.fetch.is_some(), "the raw 404 cannot commit");
    assert!(!engine.view_ready);
    assert!(engine.remote_view.objects.is_empty());
}

#[test]
fn readpath_epoch_hold_and_retry_void_existence_and_walk_proofs() {
    let (mut h, dev) = start();
    h.drive(dev);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.plant_blob_proof("cached".into(), Version::new("v1".into()));
    let file = Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let version = Version::new("v1".into());
    engine.plant_blob_proof("verified".into(), version.clone());
    engine.blob_cache.insert("cached".into(), vec![1]);
    engine.uploaded_blobs.insert("uploaded".into());
    engine
        .pointer_bids
        .insert((file.clone(), "v1".into()), "cached".into());
    engine.index.insert(
        (file, "v1".into()),
        RemoteObject::Same {
            version: version.clone(),
        },
    );
    let head = HistoryKey::new(device("dbbbbbbb"), 1).unwrap();
    engine.history_read.active = Some(Walk {
        next: Some(head.clone()),
        lowest: head.clone(),
        head,
        chain: vec![],
        base: None,
    });
    engine.hold_epoch(Some("upload".into()));
    assert!(engine.no_blob_proven());
    assert!(engine.blob_cache.is_empty());
    assert!(engine.uploaded_blobs.is_empty());
    assert!(engine.index.is_empty());
    assert!(engine.pointer_bids.is_empty());
    assert_eq!(engine.ledger_version("cached"), Some(&version));
    assert!(engine.history_read.active.is_none());
    engine.hold_epoch(None);
    engine.apply_retry();
    assert_eq!(engine.ledger_version("cached"), Some(&version));
    assert_eq!(engine.stale_upload.as_deref(), Some("upload"));
    assert!(matches!(
        engine.poll(now, &h.gov, &mut || 0),
        Step::Io(Io::Remote(RemoteOp::UploadAbort { upload })) if upload == "upload"
    ));
}

#[test]
fn readpath_own_ack_within_the_durable_lease_needs_no_barrier() {
    let (mut h, dev) = start();
    h.drive(dev);
    let key = h.key_of("notes/own.md", None);
    let engine = &mut h.devices[dev].engine;
    engine.lease_persisted = 8;
    engine.state.lease = engine.lease_persisted;
    let mut stamp = Stamp {
        counter: 8,
        device: engine.state.device.clone(),
    };
    engine.observe_live(&key, &stamp, true);
    assert_eq!(
        engine.state.history.floors[&decode_id(key.id()).unwrap()],
        stamp
    );
    assert!(!engine.live_save_owed);

    stamp.counter += 1;
    engine.observe_live(&key, &stamp, true);
    assert!(engine.live_save_owed);
}

#[test]
fn readpath_gap_relist_remains_owed_after_two_failed_lists() {
    let (mut h, dev) = start();
    h.drive(dev);
    let key = h.key_of("notes/missing.md", None);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine
        .state
        .history
        .exact_gaps
        .insert(key, GapReason::Mismatch);
    engine.arm_history_gap_relist();
    engine.start_round(now, true);
    assert!(matches!(
        engine.next_fetch_op(),
        Some(RemoteOp::List { after: None, .. })
    ));
    for _ in 0..2 {
        engine.complete_page(now, Err(Fault::Lost), true);
    }
    engine.start_round(now, true);
    assert!(matches!(
        engine.next_fetch_op(),
        Some(RemoteOp::List { after: None, .. })
    ));
}

#[test]
fn readpath_format_hold_applies_only_to_the_pending_version() {
    let (mut h, dev) = start();
    h.drive(dev);
    let key = h.key_of("notes/versioned.md", None);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.state.pending.insert(
        key.clone(),
        Pending {
            version: Version::new("old".into()),
            hold: Some(crate::state::PendingHold::NeedsUpdate {
                app: engine.cfg.app_version.clone(),
            }),
        },
    );
    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch.rows.insert(key.clone(), review_row("new"));
    engine.fetch = Some(fetch);
    engine.build_get_list(now);
    assert!(matches!(
        engine.fetch.as_ref().unwrap().get_queue.front(),
        Some(GetSlot::Fetch(got)) if got == &key
    ));
}

#[test]
fn readpath_a_transient_history_save_retries_and_accepts_the_cut() {
    let (mut h, dev) = start();
    let (wire, _) = plant(&mut h, 1, None, true, 11);
    let key = HistoryKey::parse(wire.as_str()).unwrap();
    let now = h.at();
    let mut failed = false;
    for _ in 0..50 {
        let step = h.poll_step(dev);
        if matches!(
            step,
            Step::Io(Io::Local(LocalOp::History(HistoryIo::Save { .. })))
        ) {
            h.devices[dev]
                .engine
                .finish(now, Done::Local(Ok(LocalReply::HistorySaved(false))));
            failed = true;
            break;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    assert!(failed, "the segment save ran");
    let Step::Wait(Some(at)) = h.poll_step(dev) else {
        panic!("a failed segment save must schedule a retry");
    };
    assert!(at > now);
    h.advance(at.as_u64() - now.as_u64());
    h.drive(dev);
    let history = h.saved_state(dev).history;
    assert!(
        history.segments.contains_key(&key),
        "the retry saved the segment"
    );
    assert_eq!(history.accepted_cursor, history.walk_cursor);
    assert_eq!(history.floors[&[1; 16]].counter, 11);
}

#[test]
fn readpath_a_permanent_history_row_mismatch_is_visible() {
    let (mut h, dev) = start();
    let (wire, _) = plant(&mut h, 1, None, true, 11);
    h.remote.set_corrupt(&wire, true);
    h.drive(dev);
    let status = h.devices[dev].engine.status(&h.gov);
    assert_eq!(status.history_hold, Some(HistoryHold::Head));
    assert_eq!(status.history_wait, Some(HistoryWait::Damaged));
    assert_eq!(h.counts[dev].gets, 2);
    assert_ne!(
        h.saved_state(dev).history.accepted_cursor,
        h.saved_state(dev).history.walk_cursor
    );
}

#[test]
fn readpath_a_transient_history_sweep_waits_before_retry() {
    let (mut h, dev) = start();
    h.drive(dev);
    h.devices[dev].engine.history_read.sweep = true;
    let now = h.at();
    assert!(matches!(
        h.poll_step(dev),
        Step::Io(Io::Local(LocalOp::History(HistoryIo::Sweep(_))))
    ));
    h.devices[dev].engine.finish(
        now,
        Done::Local(Err(crate::local::LocalError::CheckpointFailed)),
    );
    let Step::Wait(Some(at)) = h.poll_step(dev) else {
        panic!("the failed sweep must wait instead of immediately re-emitting");
    };
    assert!(at > now);
    h.advance(at.as_u64() - now.as_u64());
    h.drive(dev);
    assert!(!h.devices[dev].engine.history_read.sweep);
}

#[test]
fn batch_b_view_update_keeps_the_active_request_and_requires_a_new_complete_view() {
    let (mut h, dev) = start();
    h.drive(dev);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let prior = engine.state.cursor.clone().expect("initial cut");
    engine.start_round(now, true);
    engine.event(
        now,
        Event::AppUpdated {
            version: "1.1.0".into(),
        },
    );

    assert_eq!(engine.state.cursor.as_ref(), Some(&prior));
    assert!(matches!(engine.next_fetch_op(),
        Some(RemoteOp::Changes { since: Some(since), .. }) if since == prior));
    engine.finalise_view(now);
    assert!(engine.fetch_needed(now));

    engine.start_round(now, true);
    assert!(matches!(
        engine.next_fetch_op(),
        Some(RemoteOp::Changes { since: None, .. })
    ));
    engine.event(
        now,
        Event::AppUpdated {
            version: "1.2.0".into(),
        },
    );
    engine.finalise_view(now);
    assert!(
        engine.fetch_needed(now),
        "the second update still needs its own view"
    );
    engine.start_round(now, true);
    engine.finalise_view(now);
    assert!(!engine.fetch_needed(now));
}

#[test]
fn batch_b_view_confirm_404_holds_the_history_cut_until_complete_absence() {
    let (mut h, dev) = start();
    let path = "notes/Remote.md";
    let key = h.key_of(path, None);
    h.plant_file(&key, path, None, b"original".to_vec());
    h.drive(dev);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let accepted = engine.state.history.accepted_cursor.clone();
    engine
        .state
        .history
        .exact_gaps
        .insert(key.clone(), GapReason::Mismatch);
    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch.get_queue.push_back(GetSlot::Confirm(key.clone()));
    fetch.feed_cursor = Some(Cursor::new("confirmation".into()));
    engine.fetch = Some(fetch);
    engine.complete_get(now, GetSlot::Confirm(key.clone()), Err(Fault::NotFound));

    assert!(engine.state.history.exact_gaps.contains_key(&key));
    assert_eq!(engine.state.history.accepted_cursor, accepted);

    let mut fetch = FetchState::new(FetchMode::List, true);
    let cut = Cursor::new("complete".into());
    fetch.feed_cursor = Some(cut.clone());
    engine.fetch = Some(fetch);
    engine.finalise_view(now);
    assert!(!engine.state.history.exact_gaps.contains_key(&key));
    assert_eq!(engine.state.history.accepted_cursor, Some(cut));
}

#[test]
fn batch_b_view_pending_get_404_does_not_retire_on_abort() {
    let (mut h, dev) = start();
    h.drive(dev);
    let key = h.key_of("notes/missing.md", None);
    let other = h.key_of("notes/next.md", None);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.state.pending.insert(
        key.clone(),
        Pending {
            version: Version::new("pending".into()),
            hold: None,
        },
    );
    let mut fetch = FetchState::new(FetchMode::List, true);
    fetch
        .get_queue
        .extend([GetSlot::Fetch(key.clone()), GetSlot::Fetch(other)]);
    engine.fetch = Some(fetch);
    engine.complete_get(now, GetSlot::Fetch(key.clone()), Err(Fault::NotFound));
    engine.abort_round();
    assert!(engine.state.pending.contains_key(&key));
}

#[test]
fn batch_b_view_pending_absence_does_not_retire_on_abort() {
    let (mut h, dev) = start();
    h.drive(dev);
    let key = h.key_of("notes/missing.md", None);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.state.pending.insert(
        key.clone(),
        Pending {
            version: Version::new("pending".into()),
            hold: None,
        },
    );
    engine.fetch = Some(FetchState::new(FetchMode::List, true));
    engine.build_get_list(now);
    engine.abort_round();
    assert!(engine.state.pending.contains_key(&key));
}

#[test]
fn batch_b_gap_a_read_park_survives_silence_and_restart_without_a_relist() {
    let (mut h, dev) = start();
    h.drive(dev);
    let key = h.key_of("notes/parked.md", None);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let accepted = engine.state.history.accepted_cursor.clone();
    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch.rows.insert(key.clone(), review_row("parked-v2"));
    fetch.feed_cursor = Some(Cursor::new("read-parked-cut".into()));
    fetch.get_queue.push_back(GetSlot::Fetch(key.clone()));
    engine.fetch = Some(fetch);
    engine.complete_get(
        now,
        GetSlot::Fetch(key.clone()),
        Err(Fault::NoResend {
            status: 400,
            max: None,
        }),
    );
    assert_eq!(engine.state.history.accepted_cursor, accepted);
    assert!(engine.relist_owed.is_none());

    h.saved[dev].0 = engine.state.to_json().into_bytes();
    h.crash(dev);
    let engine = &mut h.devices[dev].engine;
    assert!(
        !engine.state.history.exact_gaps.is_empty(),
        "the gap is durable"
    );
    assert!(engine.relist_owed.is_none(), "Held never relists at boot");
    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch.feed_cursor = Some(Cursor::new("unrelated-cut".into()));
    engine.fetch = Some(fetch);
    engine.finalise_view(now);
    assert_eq!(engine.state.history.accepted_cursor, accepted);
    assert!(!engine.state.history.exact_gaps.is_empty());
    assert!(engine.relist_owed.is_none());
}

#[test]
fn batch_b_gap_a_held_gap_wakes_no_relist_on_an_unrelated_history_change() {
    let (mut h, dev) = start();
    h.drive(dev);
    let parked = h.key_of("notes/parked.md", None);
    let (wire, _) = plant(&mut h, 1, None, true, 11);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch.rows.insert(parked.clone(), review_row("parked-v2"));
    fetch.get_queue.push_back(GetSlot::Fetch(parked.clone()));
    fetch.feed_cursor = Some(Cursor::new("read-parked-cut".into()));
    engine.fetch = Some(fetch);
    engine.complete_get(
        now,
        GetSlot::Fetch(parked),
        Err(Fault::NoResend {
            status: 400,
            max: None,
        }),
    );

    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch.feed_cursor = Some(Cursor::new("history-cut".into()));
    fetch.history_rows.insert(
        wire,
        Some(HistoryRow {
            version: Version::new("history-v1".into()),
            hash: [0; 32],
            size: 1,
        }),
    );
    engine.fetch = Some(fetch);
    engine.finalise_view(now);
    assert_eq!(engine.history_hold(), Some(HistoryHold::LiveEvidence));
    assert!(engine.relist_owed.is_none());
}

#[test]
fn batch_b_gap_reobserving_a_mismatch_does_not_rearm_the_relist() {
    let (mut h, dev) = start();
    h.drive(dev);
    let key = h.key_of("notes/mismatch.md", None);
    let (wire, _) = plant(&mut h, 1, None, true, 11);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    for (n, complete_view) in [false, true, false].into_iter().enumerate() {
        let mut fetch = FetchState::new(FetchMode::Changes, complete_view);
        fetch.rows.insert(key.clone(), review_row("lagged"));
        fetch.exact_gaps.insert(key.clone());
        fetch.feed_cursor = Some(Cursor::new(format!("cut-{n}")));
        if n == 2 {
            fetch.history_rows.insert(
                wire.clone(),
                Some(HistoryRow {
                    version: Version::new("history-v1".into()),
                    hash: [0; 32],
                    size: 1,
                }),
            );
        }
        engine.fetch = Some(fetch);
        engine.finalise_view(now);
        assert_eq!(engine.relist_owed.is_some(), n == 0);
    }
}

mod readpath_commit {
    use super::*;

    #[test]
    fn readpath_commit_holds_the_listed_version_when_get_serves_old_bytes() {
        let (mut h, dev) = start();
        let writer = h.add_device(false);
        let path = "research/Story.txt";
        let key = h.key_of(path, None);
        h.write(writer, path, b"initial".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(writer);
        h.drive(dev);
        let old = h.saved_state(dev).entries[&key].version.clone();
        h.write(writer, path, b"remote edit".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(writer);
        let listed = h.saved_state(writer).entries[&key].version.clone();
        assert_ne!(old, listed);
        h.remote.set_serve_old(&key, true);

        refresh(&mut h, dev);
        let engine = &h.devices[dev].engine;
        assert!(matches!(engine.remote_view.objects.get(&key),
        Some(RemoteObject::Unknown { expected }) if expected == &listed));
        let saved = h.saved_state(dev);
        assert_eq!(saved.entries[&key].version, old);
        assert_eq!(saved.pending[&key].version, listed);
        assert_eq!(saved.history.exact_gaps[&key], GapReason::Mismatch);

        h.crash(dev);
        h.write(dev, path, b"local edit".to_vec(), Origin::Kalem);
        let before = h.counts[dev].puts;
        h.advance(11_000);
        h.drive(dev);
        assert_eq!(h.counts[dev].puts, before);
        assert_eq!(
            h.saved_state(dev).history.exact_gaps[&key],
            GapReason::Mismatch
        );
    }

    #[test]
    fn readpath_commit_ignores_a_retired_own_echo_in_both_dialects() {
        for hosted in [true, false] {
            let mut h = Harness::new(hosted);
            let dev = h.add_device(false);
            let path = "research/Story.txt";
            let key = h.key_of(path, None);
            h.write(dev, path, b"older".to_vec(), Origin::Kalem);
            h.advance(11_000);
            h.drive(dev);
            let old = h.saved_state(dev).entries[&key].version.clone();
            h.write(dev, path, b"newer".to_vec(), Origin::Kalem);
            h.advance(11_000);
            h.drive(dev);
            let newer = h.saved_state(dev).entries[&key].version.clone();
            assert_ne!(old, newer);
            let now = h.at();
            let engine = &mut h.devices[dev].engine;
            engine.state.pending.insert(
                key.clone(),
                Pending {
                    version: old.clone(),
                    hold: None,
                },
            );
            let mode = if hosted {
                FetchMode::Changes
            } else {
                FetchMode::List
            };
            let mut fetch = FetchState::new(mode, !hosted);
            fetch.feed_cursor = hosted.then(|| Cursor::new("echo".into()));
            fetch.rows.insert(key.clone(), review_row(old.as_str()));
            engine.fetch = Some(fetch);
            engine.finalise_view(now);
            assert!(!engine.state.pending.contains_key(&key), "hosted={hosted}");
            assert!(!engine.state.history.exact_gaps.contains_key(&key));
            assert_eq!(engine.remote_view.objects[&key].version(), &newer);
            assert!(!engine.fetch_forced);
        }
    }

    fn pending_read_fixture(hosted: bool) -> (Harness, usize, usize, Key, Version, Version) {
        let mut h = if hosted {
            let (h, _) = start();
            h
        } else {
            let mut h = Harness::new(false);
            h.add_device(false);
            h
        };
        let dev = 0;
        let writer = h.add_device(false);
        let path = "research/Story.txt";
        let key = h.key_of(path, None);
        h.write(dev, path, b"older".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(dev);
        h.drive(writer);
        let old = h.saved_state(dev).entries[&key].version.clone();
        h.write(dev, path, b"newer".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(dev);
        let newer = h.saved_state(dev).entries[&key].version.clone();
        assert_ne!(old, newer);
        (h, dev, writer, key, old, newer)
    }

    #[test]
    fn exact_pending_read_list_only_after_crash() {
        let (mut h, dev, _, key, old, newer) = pending_read_fixture(false);
        let mut saved = h.saved_state(dev);
        saved.pending.insert(
            key.clone(),
            Pending {
                version: old,
                hold: None,
            },
        );
        h.saved[dev].0 = saved.to_json().into_bytes();
        h.crash(dev);
        let gets = h.counts[dev].gets;
        h.drive(dev);
        assert_eq!(h.counts[dev].gets - gets, 1);
        let engine = &h.devices[dev].engine;
        assert!(!h.saved_state(dev).pending.contains_key(&key));
        assert!(engine.state.history.exact_gaps.is_empty());
        assert!(matches!(engine.remote_view.objects.get(&key),
            Some(RemoteObject::Same { version }) if version == &newer));
    }

    #[test]
    fn exact_pending_read_hosted_after_one_relist() {
        let (mut h, dev, _, key, old, newer) = pending_read_fixture(true);
        refresh(&mut h, dev);
        let mut saved = h.saved_state(dev);
        saved.pending.insert(
            key.clone(),
            Pending {
                version: old,
                hold: None,
            },
        );
        h.saved[dev].0 = saved.to_json().into_bytes();
        h.crash(dev);
        let (mut gets, mut relists) = (0, 0);
        for _ in 0..100 {
            let step = h.poll_step(dev);
            match &step {
                Step::Io(Io::Remote(RemoteOp::Get { key: got })) if got == &key => gets += 1,
                Step::Io(Io::Remote(RemoteOp::List { after: None, .. })) => relists += 1,
                _ => {}
            }
            if h.run_staged(dev, step).is_some() && h.devices[dev].engine.relist_owed.is_none() {
                break;
            }
        }
        assert_eq!(relists, 1);
        assert_eq!(gets, 2, "silent feed recheck and exact relist read");
        let engine = &h.devices[dev].engine;
        assert!(!h.saved_state(dev).pending.contains_key(&key));
        assert!(engine.state.history.exact_gaps.is_empty());
        assert!(matches!(engine.remote_view.objects.get(&key),
            Some(RemoteObject::Same { version }) if version == &newer));
    }

    fn pending_read_with_lag(
        h: &mut Harness,
        dev: usize,
        key: &Key,
        listed: &Version,
        pending: &Version,
    ) {
        let now = h.at();
        let response = h.remote.exec(&RemoteOp::Get { key: key.clone() });
        let engine = &mut h.devices[dev].engine;
        engine.start_round(now, true);
        engine.state.pending.insert(
            key.clone(),
            Pending {
                version: pending.clone(),
                hold: None,
            },
        );
        let fetch = engine.fetch.as_mut().unwrap();
        fetch.rows.insert(key.clone(), review_row(listed.as_str()));
        engine.rows_done(now);
        assert!(
            matches!(
                engine.fetch.as_ref().and_then(|fetch| fetch.get_queue.front()),
                Some(GetSlot::Fetch(got)) if got == key
            ),
            "List alone did not resolve the pending version"
        );
        engine.complete_get(now, GetSlot::Fetch(key.clone()), response);
    }

    #[test]
    fn exact_pending_read_keeps_pending_when_list_lags() {
        let (mut h, _, reader, key, old, newer) = pending_read_fixture(false);
        pending_read_with_lag(&mut h, reader, &key, &old, &newer);
        let engine = &h.devices[reader].engine;
        assert_eq!(engine.state.pending[&key].version, newer);
        assert!(matches!(engine.remote_view.objects.get(&key),
            Some(RemoteObject::File { version, .. }) if version == &newer));
    }

    #[test]
    fn exact_pending_read_keeps_third_version_unknown_and_accepts_a_matching_double_fault() {
        let (mut h, writer, reader, key, old, newer) = pending_read_fixture(false);
        h.write(
            writer,
            "research/Story.txt",
            b"newest".to_vec(),
            Origin::Kalem,
        );
        h.advance(11_000);
        h.drive(writer);
        pending_read_with_lag(&mut h, reader, &key, &old, &newer);
        let engine = &h.devices[reader].engine;
        assert_eq!(engine.state.pending[&key].version, newer);
        assert!(matches!(engine.remote_view.objects.get(&key),
            Some(RemoteObject::Unknown { expected }) if expected == &newer));

        let (mut h, _, reader, key, old, newer) = pending_read_fixture(false);
        h.remote.set_serve_old(&key, true);
        pending_read_with_lag(&mut h, reader, &key, &old, &newer);
        let engine = &h.devices[reader].engine;
        assert!(!engine.state.pending.contains_key(&key));
        assert!(matches!(engine.remote_view.objects.get(&key),
            Some(RemoteObject::Same { version }) if version == &old));
    }

    #[test]
    fn exact_pending_read_revives_an_entryless_412_before_retirement() {
        let (mut h, dev) = start();
        h.drive(dev);
        let path = "notes/Appeared.md";
        let key = h.key_of(path, None);
        let version = h.plant_file(&key, path, None, b"appeared".to_vec());
        let response = h.remote.exec(&RemoteOp::Get { key: key.clone() });

        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        engine.start_round(now, true);
        engine.state.pending.insert(
            key.clone(),
            Pending {
                version: Version::new("superseded".into()),
                hold: None,
            },
        );
        engine.stale_doubts.insert(key.clone());
        engine
            .fetch
            .as_mut()
            .unwrap()
            .rows
            .insert(key.clone(), review_row(version.as_str()));
        engine.rows_done(now);
        engine.complete_get(now, GetSlot::Fetch(key.clone()), response);

        assert!(
            !engine.stale_doubts.contains(&key),
            "the exact read revived the key"
        );
        assert!(!engine.state.pending.contains_key(&key));
        assert!(matches!(engine.remote_view.objects.get(&key),
            Some(RemoteObject::File { version: read, .. }) if read == &version));
    }

    #[test]
    fn readpath_serve_old_heals_without_an_upload() {
        let (mut h, dev) = start();
        let writer = h.add_device(false);
        let path = "research/Story.txt";
        let key = h.key_of(path, None);
        h.write(writer, path, b"initial".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(writer);
        h.drive(dev);
        let old = h.saved_state(dev).entries[&key].version.clone();
        h.write(writer, path, b"remote edit".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(writer);
        let listed = h.saved_state(writer).entries[&key].version.clone();
        assert_ne!(old, listed);

        let before = h.counts[dev];
        h.remote.set_serve_old(&key, true);
        h.ping(dev);
        h.advance(1_200);
        for _ in 0..80 {
            let step = h.poll_step(dev);
            assert!(h.run_staged(dev, step).is_none());
            if h.devices[dev].engine.relist_owed.is_some() {
                break;
            }
        }
        let engine = &h.devices[dev].engine;
        assert_eq!(engine.state.entries[&key].version, old);
        assert_eq!(engine.state.history.exact_gaps[&key], GapReason::Mismatch);
        assert!(engine.relist_owed.is_some());

        h.remote.set_serve_old(&key, false);
        h.drive(dev);
        let saved = h.saved_state(dev);
        assert_eq!(saved.entries[&key].version, listed);
        assert!(!saved.pending.contains_key(&key));
        assert!(!saved.history.exact_gaps.contains_key(&key));
        assert_eq!(h.local_files(dev)[path], b"remote edit");
        assert_eq!(h.counts[dev].puts, before.puts);
        assert_eq!(h.counts[dev].uploads, before.uploads);
    }

    #[test]
    fn readpath_matching_lag_and_serve_old_heal_after_one_412() {
        let mut h = Harness::new(false);
        let dev = h.add_device(false);
        let writer = h.add_device(false);
        let path = "research/Story.txt";
        let key = h.key_of(path, None);
        h.write(writer, path, b"initial".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(writer);
        h.drive(dev);
        let old = h.saved_state(dev).entries[&key].version.clone();

        h.remote.set_list_lag(true);
        h.write(writer, path, b"same edit".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(writer);
        let newer = h.saved_state(writer).entries[&key].version.clone();
        assert_ne!(old, newer);
        h.devices[dev].engine.state.pending.insert(
            key.clone(),
            Pending {
                version: newer.clone(),
                hold: None,
            },
        );
        h.remote.set_serve_old(&key, true);
        h.write(dev, path, b"same edit".to_vec(), Origin::Kalem);
        h.advance(60_000);

        let before = h.counts[dev];
        let mut rejected = 0;
        for _ in 0..80 {
            let step = h.poll_step(dev);
            if let Step::Io(Io::Remote(
                op @ RemoteOp::Put {
                    key: sent, cond, ..
                },
            )) = &step
                && sent == &key
            {
                assert_eq!(cond, &Cond::IfMatch(old.clone()));
                assert!(!h.devices[dev].engine.state.pending.contains_key(&key));
                h.remote.set_serve_old(&key, false);
                let response = h.remote.exec_proven(op);
                assert!(matches!(response.result, Ok(Reply::Precondition { .. })));
                let now = h.at();
                h.devices[dev].engine.finish_remote(now, response);
                rejected += 1;
            } else if h.run_staged(dev, step).is_some() {
                break;
            }
        }

        assert_eq!(rejected, 1);
        assert!(h.counts[dev].lists > before.lists);
        assert!(h.counts[dev].gets > before.gets);
        let saved = h.saved_state(dev);
        assert_eq!(saved.entries[&key].version, newer);
        assert!(!saved.pending.contains_key(&key));
    }

    #[test]
    fn readpath_retired_own_echo_heals_after_one_relist() {
        let (mut h, dev) = start();
        let path = "research/Story.txt";
        let key = h.key_of(path, None);
        h.write(dev, path, b"older".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(dev);
        let old = h.saved_state(dev).entries[&key].version.clone();
        h.write(dev, path, b"newer".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(dev);
        let newer = h.saved_state(dev).entries[&key].version.clone();
        assert_ne!(old, newer);

        let now = h.at();
        let got = h.remote.exec(&RemoteOp::Get { key: key.clone() });
        assert!(matches!(&got, Ok(Reply::Object { version, .. }) if version == &newer));
        let engine = &mut h.devices[dev].engine;
        engine.state.pending.insert(
            key.clone(),
            Pending {
                version: old.clone(),
                hold: None,
            },
        );
        let mut fetch = FetchState::new(FetchMode::Changes, false);
        fetch.feed_cursor = engine.state.cursor.clone();
        fetch.rows.insert(key.clone(), review_row(old.as_str()));
        fetch.get_queue.push_back(GetSlot::Fetch(key.clone()));
        engine.fetch = Some(fetch);
        engine.complete_get(now, GetSlot::Fetch(key.clone()), got);
        assert_eq!(engine.state.history.exact_gaps[&key], GapReason::Mismatch);
        assert!(engine.relist_owed.is_some());

        let mut relists = 0;
        for _ in 0..80 {
            let step = h.poll_step(dev);
            if matches!(&step, Step::Io(Io::Remote(RemoteOp::List { .. }))) {
                relists += 1;
            }
            if h.run_staged(dev, step).is_some() {
                break;
            }
        }
        assert_eq!(relists, 1);
        let saved = h.saved_state(dev);
        assert_eq!(saved.entries[&key].version, newer);
        assert!(!saved.pending.contains_key(&key));
        assert!(!saved.history.exact_gaps.contains_key(&key));
        assert!(h.devices[dev].engine.relist_owed.is_none());
    }

    #[test]
    fn readpath_commit_second_mismatch_with_history_head_holds_unknown_not_unopenable() {
        let (mut h, dev) = start();
        let writer = h.add_device(false);
        let path = "research/Story.txt";
        let key = h.key_of(path, None);
        h.write(writer, path, b"initial".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(writer);
        h.drive(dev);
        plant(&mut h, 1, None, true, 10);
        refresh(&mut h, dev);
        assert!(h.devices[dev].engine.has_history_heads());

        h.write(writer, path, b"remote edit".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(writer);
        let listed = h.saved_state(writer).entries[&key].version.clone();
        h.remote.set_serve_old(&key, true);

        refresh(&mut h, dev);
        let engine = &h.devices[dev].engine;
        assert!(matches!(
            engine.remote_view.objects.get(&key),
            Some(RemoteObject::Unknown { expected }) if expected == &listed
        ));
        let saved = h.saved_state(dev);
        assert_eq!(saved.pending[&key].version, listed);
        assert_eq!(saved.pending[&key].hold, None);
        assert_eq!(saved.history.exact_gaps[&key], GapReason::Mismatch);
    }

    #[test]
    fn readpath_commit_void_epoch_clears_retired_own_echo_memory() {
        let (mut h, dev) = start();
        let path = "research/Story.txt";
        let key = h.key_of(path, None);
        h.write(dev, path, b"older".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(dev);
        let old = h.saved_state(dev).entries[&key].version.clone();
        h.write(dev, path, b"newer".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(dev);
        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        assert!(engine.is_retired_own_echo(&key, &old, now));
        engine.void_epoch_proofs();
        assert!(!engine.is_retired_own_echo(&key, &old, now));
    }

    #[test]
    fn readpath_commit_holds_listed_v3_when_get_serves_intermediate_v2_and_for_entryless_reader() {
        for seed_v1 in [true, false] {
            let (mut h, dev) = start();
            let writer = h.add_device(false);
            let path = "research/Story.txt";
            let key = h.key_of(path, None);
            h.drive(dev);
            h.write(writer, path, b"v1".to_vec(), Origin::Kalem);
            h.advance(11_000);
            h.drive(writer);
            let v1 = h.saved_state(writer).entries[&key].version.clone();
            if seed_v1 {
                refresh(&mut h, dev);
                assert_eq!(h.saved_state(dev).entries[&key].version, v1);
            } else {
                assert!(!h.saved_state(dev).entries.contains_key(&key));
            }
            h.write(writer, path, b"v2".to_vec(), Origin::Kalem);
            h.advance(11_000);
            h.drive(writer);
            let v2 = h.saved_state(writer).entries[&key].version.clone();
            h.write(writer, path, b"v3".to_vec(), Origin::Kalem);
            h.advance(11_000);
            h.drive(writer);
            let v3 = h.saved_state(writer).entries[&key].version.clone();
            assert_ne!(v1, v2);
            assert_ne!(v2, v3);
            h.remote.set_serve_old(&key, true);

            for round in 0..2 {
                if round == 1 {
                    let now = h.at();
                    let engine = &mut h.devices[dev].engine;
                    let mut fetch = FetchState::new(FetchMode::Changes, false);
                    fetch.feed_cursor = engine.state.cursor.clone();
                    fetch.get_queue.push_back(GetSlot::Fetch(key.clone()));
                    engine.fetch = Some(fetch);
                    engine.range_restarted.insert(key.clone());
                    engine.complete_get(
                        now,
                        GetSlot::Fetch(key.clone()),
                        Ok(Reply::Range {
                            version: v3.clone(),
                            total: 100,
                            parts: 2,
                            hash: [0; 32],
                            body: crate::remote::Body::inline(b"bad".to_vec()),
                        }),
                    );
                    assert_eq!(
                        engine.state.history.exact_gaps.get(&key),
                        Some(&GapReason::Mismatch),
                        "seed_v1={seed_v1}: failed range read must preserve Mismatch"
                    );
                }
                refresh(&mut h, dev);
                let engine = &h.devices[dev].engine;
                assert!(
                    matches!(
                        engine.remote_view.objects.get(&key),
                        Some(RemoteObject::Unknown { expected }) if expected == &v3
                    ),
                    "seed_v1={seed_v1} round={round}: listed V3 must stay Unknown when GET serves V2"
                );
                let saved = h.saved_state(dev);
                assert_eq!(
                    saved.pending[&key].version, v3,
                    "seed_v1={seed_v1} round={round}"
                );
                assert_eq!(
                    saved.history.exact_gaps[&key],
                    GapReason::Mismatch,
                    "seed_v1={seed_v1} round={round}"
                );
                if seed_v1 {
                    assert_eq!(saved.entries[&key].version, v1);
                    assert_eq!(h.local_files(dev).get(path), Some(&b"v1".to_vec()));
                } else {
                    assert!(!saved.entries.contains_key(&key));
                    assert!(!h.local_files(dev).contains_key(path));
                }
            }

            h.remote.set_serve_old(&key, false);
            refresh(&mut h, dev);
            let saved = h.saved_state(dev);
            assert_eq!(saved.entries[&key].version, v3, "seed_v1={seed_v1}");
            assert!(!saved.pending.contains_key(&key), "seed_v1={seed_v1}");
            assert!(
                !saved.history.exact_gaps.contains_key(&key),
                "seed_v1={seed_v1}"
            );
            assert_eq!(
                h.local_files(dev).get(path),
                Some(&b"v3".to_vec()),
                "seed_v1={seed_v1}"
            );
        }
    }

    #[test]
    fn readpath_commit_verifies_persistent_rollback_to_retired_own_version() {
        for restart_after_echo in [false, true] {
            let (mut h, dev) = start();
            let path = "research/Story.txt";
            let key = h.key_of(path, None);
            h.write(dev, path, b"version A".to_vec(), Origin::Kalem);
            h.advance(11_000);
            h.drive(dev);
            let entry_a = h.saved_state(dev).entries[&key].clone();
            let ver_a = entry_a.version.clone();
            let meta_a = FileMeta {
                path: path.into(),
                stamp: entry_a.stamp.clone(),
                base: None,
                size: b"version A".len() as u64,
                blake3: B3::of(b"version A"),
                deflate: false,
                blob: None,
                ident: None,
                rule: meta::RULE,
            };
            let sealed_a = vault::seal_file(&h.keys, &key, &meta_a, b"version A").unwrap();
            h.write(dev, path, b"version B".to_vec(), Origin::Kalem);
            h.advance(11_000);
            h.drive(dev);
            let ver_b = h.saved_state(dev).entries[&key].version.clone();
            assert_ne!(ver_a, ver_b);

            let rolled_ver = match h.remote.exec(&RemoteOp::Put {
                key: key.clone(),
                cond: Cond::IfMatch(ver_b.clone()),
                body: sealed_a,
                epoch: None,
            }) {
                Ok(Reply::Stored {
                    version: Some(version),
                    ..
                }) => version,
                other => panic!("expected rolled store, got {other:?}"),
            };
            assert_ne!(rolled_ver, ver_b);
            let retired_at = h.at();
            h.devices[dev]
                .engine
                .passed
                .entry(key.clone())
                .or_default()
                .push_back((rolled_ver.as_str().to_owned(), retired_at));

            let gets_before = h.counts[dev].gets;
            refresh(&mut h, dev);
            assert_eq!(h.counts[dev].gets, gets_before);
            assert_eq!(
                h.devices[dev].engine.remote_view.objects[&key].version(),
                &ver_b
            );
            assert_eq!(h.remote_files().get(path), Some(&b"version A".to_vec()));

            if restart_after_echo {
                h.crash(dev);
            }
            refresh(&mut h, dev);
            assert_eq!(
                h.counts[dev].gets,
                gets_before + 1,
                "restart_after_echo={restart_after_echo}"
            );
            assert_eq!(
                h.devices[dev].engine.remote_view.objects[&key].version(),
                &rolled_ver,
                "restart_after_echo={restart_after_echo}: persistent rollback must be fetched and exposed to the planner"
            );
            assert!(
                h.devices[dev].engine.doubts.contains_key(&key)
                    || h.remote_files().get(path) == Some(&b"version B".to_vec()),
                "restart_after_echo={restart_after_echo}: persistent rollback must be doubted or repaired rather than hidden behind B"
            );

            let now = h.at();
            h.devices[dev]
                .engine
                .passed
                .entry(key.clone())
                .or_default()
                .push_back((ver_a.as_str().to_owned(), now));
            assert!(h.devices[dev].engine.is_retired_own_echo(&key, &ver_a, now));
            assert!(!h.devices[dev].engine.is_retired_own_echo(
                &key,
                &ver_a,
                Millis::from_u64(now.as_u64() + 60_000)
            ));
        }
    }

    #[test]
    fn readpath_commit_cursor_expired_recovery_list_excusing_echo_replaces_cursor_without_relist_pause()
     {
        let (mut h, dev) = start();
        let path = "research/Story.txt";
        let key = h.key_of(path, None);
        h.devices[dev].engine.gov_hosted = true;
        h.write(dev, path, b"version A".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(dev);
        let entry_a = h.saved_state(dev).entries[&key].clone();
        let meta_a = FileMeta {
            path: path.into(),
            stamp: entry_a.stamp.clone(),
            base: None,
            size: b"version A".len() as u64,
            blake3: B3::of(b"version A"),
            deflate: false,
            blob: None,
            ident: None,
            rule: meta::RULE,
        };
        let sealed_a = vault::seal_file(&h.keys, &key, &meta_a, b"version A").unwrap();
        h.write(dev, path, b"version B".to_vec(), Origin::Kalem);
        h.advance(11_000);
        h.drive(dev);
        let ver_b = h.saved_state(dev).entries[&key].version.clone();

        let rolled_ver = match h.remote.exec(&RemoteOp::Put {
            key: key.clone(),
            cond: Cond::IfMatch(ver_b.clone()),
            body: sealed_a,
            epoch: None,
        }) {
            Ok(Reply::Stored {
                version: Some(version),
                ..
            }) => version,
            other => panic!("expected rolled store, got {other:?}"),
        };
        h.devices[dev].engine.index.insert(
            (key.clone(), rolled_ver.as_str().to_owned()),
            RemoteObject::File {
                version: rolled_ver.clone(),
                meta: meta_a,
                content: b"version A".to_vec(),
            },
        );
        let retired_at = h.at();
        let stale_cursor = Cursor::new("v1.999999.0.0".into());
        h.devices[dev].engine.state.cursor = Some(stale_cursor.clone());
        h.devices[dev]
            .engine
            .passed
            .entry(key.clone())
            .or_default()
            .push_back((rolled_ver.as_str().to_owned(), retired_at));

        let expected_cursor = match h.remote.exec(&RemoteOp::List {
            prefix: crate::remote::Prefix::All,
            after: None,
        }) {
            Ok(Reply::Listed {
                cursor: Some(cursor),
                ..
            }) => cursor,
            other => panic!("expected listing cursor, got {other:?}"),
        };
        let lists_before = h.counts[dev].lists;
        let gets_before = h.counts[dev].gets;
        refresh(&mut h, dev);
        assert!(!h.devices[dev].engine.relist_paused);
        assert_eq!(
            h.counts[dev].lists,
            lists_before + 3,
            "recovery must be one expired Changes + one List + one tail Changes (no second complete listing)"
        );
        assert_eq!(
            h.counts[dev].gets,
            gets_before + 1,
            "hosted complete listing must still GET a cached retired own version"
        );
        assert_eq!(
            h.saved_state(dev).cursor.as_ref(),
            Some(&expected_cursor),
            "recovery List must persist the server's fresh cursor"
        );
        assert_eq!(
            h.devices[dev].engine.remote_view.objects[&key].version(),
            &rolled_ver
        );
        assert!(
            h.devices[dev].engine.doubts.contains_key(&key)
                || h.remote_files().get(path) == Some(&b"version B".to_vec())
        );
        let lists_after = h.counts[dev].lists;
        refresh(&mut h, dev);
        assert_eq!(
            h.counts[dev].lists,
            lists_after + 1,
            "subsequent refresh must use the fresh cursor in one incremental Changes call"
        );
        assert!(!h.devices[dev].engine.relist_paused);
    }

    #[test]
    fn complete_apply_dependent_stale_after_failed_drops_receipt_without_stale_rescan() {
        let (mut h, dev) = start();
        let path_a = "research/a.txt";
        let path_b = "research/b.txt";
        let key_a = h.key_of(path_a, None);
        let key_new = h.key_of("research/new.txt", None);
        let hash_a = B3::of(b"a");
        let hash_new = B3::of(b"new");
        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        assert!(!engine.sched.note_stale(path_a));
        let record_a = crate::state::Applying {
            version: Version::new("10".into()),
            stamp: Stamp {
                counter: 10,
                device: device("dbbbbbbb"),
            },
            states: vec![
                (path_a.to_owned(), Some(hash_a)),
                (path_b.to_owned(), Some(hash_a)),
            ],
            place: false,
        };
        let record_new = crate::state::Applying {
            version: Version::new("11".into()),
            stamp: Stamp {
                counter: 11,
                device: device("dbbbbbbb"),
            },
            states: vec![
                (path_a.to_owned(), None),
                (path_a.to_owned(), Some(hash_new)),
            ],
            place: false,
        };
        engine
            .state
            .applying
            .insert(key_a.clone(), record_a.clone());
        engine
            .state
            .applying
            .insert(key_new.clone(), record_new.clone());
        let mut plan = crate::plan::Plan::empty(BTreeMap::new());
        plan.apply.ops = vec![
            crate::local::ApplyOp::Rename {
                from: path_a.to_owned(),
                to: path_b.to_owned(),
                expect: hash_a,
            },
            crate::local::ApplyOp::Write {
                path: path_a.to_owned(),
                bytes: crate::remote::Body::inline(b"new".to_vec()),
                expect: crate::local::Expect::Absent,
            },
        ];
        plan.owners = vec![
            crate::plan::types::OpOwners::File(crate::plan::types::OpKeys {
                planner: key_a.clone(),
                owner: key_a.clone(),
                displaced: None,
            }),
            crate::plan::types::OpOwners::File(crate::plan::types::OpKeys {
                planner: key_new.clone(),
                owner: key_new.clone(),
                displaced: None,
            }),
        ];
        plan.applying = vec![(key_a.clone(), record_a), (key_new.clone(), record_new)];
        engine.plan = Some(plan);
        engine.complete_apply(
            now,
            vec![
                crate::local::Outcome::Failed(crate::local::LocalFail::Locked),
                crate::local::Outcome::Stale(Some(hash_a)),
            ],
        );
        assert!(!engine.state.applying.contains_key(&key_a));
        assert!(!engine.state.applying.contains_key(&key_new));
        assert!(engine.failed_keys.contains_key(&key_new));
        assert!(
            !engine
                .notices
                .iter()
                .any(|notice| notice.kind == RoundKind::FileStaleRescan)
        );
    }

    #[test]
    fn complete_apply_shared_rename_destination_preserves_genuine_stale_source_rescan() {
        let (mut h, dev) = start();
        let path_a = "research/a.txt";
        let path_b = "research/b.txt";
        let path_c = "research/c.txt";
        let key_a = h.key_of(path_a, None);
        let key_b = h.key_of(path_b, None);
        let hash_a = B3::of(b"a");
        let hash_a_edited = B3::of(b"a-edited");
        let hash_b = B3::of(b"b");
        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        assert!(!engine.sched.note_stale(path_a));
        let record_b = crate::state::Applying {
            version: Version::new("10".into()),
            stamp: Stamp {
                counter: 10,
                device: device("dbbbbbbb"),
            },
            states: vec![
                (path_b.to_owned(), Some(hash_b)),
                (path_c.to_owned(), Some(hash_b)),
            ],
            place: false,
        };
        let record_a = crate::state::Applying {
            version: Version::new("11".into()),
            stamp: Stamp {
                counter: 11,
                device: device("dbbbbbbb"),
            },
            states: vec![
                (path_a.to_owned(), Some(hash_a)),
                (path_b.to_owned(), Some(hash_a)),
            ],
            place: false,
        };
        engine
            .state
            .applying
            .insert(key_b.clone(), record_b.clone());
        engine
            .state
            .applying
            .insert(key_a.clone(), record_a.clone());
        let mut plan = crate::plan::Plan::empty(BTreeMap::new());
        plan.apply.ops = vec![
            crate::local::ApplyOp::Rename {
                from: path_b.to_owned(),
                to: path_c.to_owned(),
                expect: hash_b,
            },
            crate::local::ApplyOp::Rename {
                from: path_a.to_owned(),
                to: path_b.to_owned(),
                expect: hash_a,
            },
        ];
        plan.owners = vec![
            crate::plan::types::OpOwners::File(crate::plan::types::OpKeys {
                planner: key_b.clone(),
                owner: key_b.clone(),
                displaced: None,
            }),
            crate::plan::types::OpOwners::File(crate::plan::types::OpKeys {
                planner: key_a.clone(),
                owner: key_a.clone(),
                displaced: None,
            }),
        ];
        plan.applying = vec![(key_b.clone(), record_b), (key_a.clone(), record_a)];
        engine.plan = Some(plan);
        engine.complete_apply(
            now,
            vec![
                crate::local::Outcome::Failed(crate::local::LocalFail::Locked),
                crate::local::Outcome::Stale(Some(hash_a_edited)),
            ],
        );
        assert!(!engine.state.applying.contains_key(&key_b));
        assert!(engine.state.applying.contains_key(&key_a));
        assert!(!engine.failed_keys.contains_key(&key_a));
        assert!(
            engine
                .notices
                .iter()
                .any(|notice| notice.kind == RoundKind::FileStaleRescan)
        );
    }
}

#[test]
fn apply_waits_for_durable_floor_save_before_mutating_disk() {
    let (mut h, dev) = start();
    let path = "notes/Story.md";
    let key = h.key_of(path, None);
    h.plant_file(&key, path, None, b"remote".to_vec());
    let floor_key = h.key_of("notes/Other.md", None);
    let stamp = Stamp {
        counter: 12,
        device: device("dbbbbbbb"),
    };
    for _ in 0..50 {
        let step = h.poll_step(dev);
        if matches!(step, Step::Persist { .. }) && h.devices[dev].engine.sub == ExecSub::Apply {
            assert!(h.devices[dev].local.get(path).is_none());
            h.devices[dev]
                .engine
                .observe_live(&floor_key, &stamp, false);
            assert!(h.run_staged(dev, step).is_none());
            let save = h.poll_step(dev);
            assert!(
                matches!(save, Step::Persist { .. }),
                "expected floor save before Apply, got {save:?}"
            );
            h.fail_persist[dev] = 1;
            h.run_staged(dev, save);
            assert!(h.devices[dev].local.get(path).is_none());
            assert!(matches!(h.poll_step(dev), Step::Wait(_)));
            h.advance(2_000);
            let save = h.poll_step(dev);
            assert!(matches!(save, Step::Persist { .. }));
            h.run_staged(dev, save);
            assert_eq!(
                h.saved_state(dev).history.floors[&decode_id(floor_key.id()).unwrap()],
                stamp
            );
            let apply = h.poll_step(dev);
            assert!(matches!(apply, Step::Io(Io::Local(LocalOp::Apply(_)))));
            h.run_staged(dev, apply);
            assert!(h.devices[dev].local.get(path).is_some());
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("the pre-Apply save did not run");
}

fn require_live_save_generation(site: &str) {
    for before_emit in [false, true] {
        let (mut h, dev) = start();
        h.drive(dev);
        let key = h.key_of("notes/observed.md", None);
        let now = h.at();
        if site == "walked head" {
            plant(&mut h, 1, None, true, 12);
            h.ping(dev);
            h.advance(1_200);
            for _ in 0..60 {
                let step = h.poll_step(dev);
                assert!(h.run_staged(dev, step).is_none());
                if h.devices[dev]
                    .engine
                    .history_read
                    .active
                    .as_ref()
                    .is_some_and(|walk| walk.key().is_none())
                {
                    break;
                }
            }
        }
        let engine = &mut h.devices[dev].engine;
        let raise = |engine: &mut Engine| match site {
            "live object" => engine.observe_live(
                &key,
                &Stamp {
                    counter: 12,
                    device: device("dbbbbbbb"),
                },
                false,
            ),
            "walked head" => {
                engine
                    .state
                    .history
                    .exact_gaps
                    .insert(key.clone(), GapReason::Mismatch);
                assert!(engine.finish_history_head(now));
                assert_eq!(engine.state.history.floors[&[1; 16]].counter, 12);
            }
            "feed cursor" => {
                let cursor = crate::model::Cursor::new("v1.0.3.0".to_owned());
                let mut fetch = FetchState::new(FetchMode::Changes, false);
                fetch.listing_cursor = Some(cursor.clone());
                engine.fetch = Some(fetch);
                engine.finalise_view(now);
                assert_eq!(engine.state.cursor.as_ref(), Some(&cursor));
            }
            _ => unreachable!(),
        };

        if before_emit {
            raise(engine);
            assert!(engine.live_save_owed, "{site}");
            engine.emit_persist(PersistSlot::Park);
        } else {
            engine.emit_persist(PersistSlot::Park);
            raise(engine);
        }
        engine.complete_persist(now, PersistSlot::Park, Ok(()));
        assert_eq!(engine.live_save_owed, !before_emit, "{site}");
    }
}

#[test]
fn raise_during_outstanding_save_keeps_the_debt_live_observation() {
    require_live_save_generation("live object");
}

#[test]
fn raise_during_outstanding_save_keeps_the_debt_walked_head() {
    require_live_save_generation("walked head");
}

#[test]
fn raise_during_outstanding_save_keeps_the_debt_feed_cursor() {
    require_live_save_generation("feed cursor");
}

#[test]
fn walked_head_floor_is_live_at_once_and_shares_the_cursor_save() {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 12);
    for _ in 0..60 {
        let step = h.poll_step(dev);
        if let Step::Persist { state, .. } = &step {
            let image = SyncState::parse(state).unwrap().history;
            if !image.heads.is_empty() {
                let live = &h.devices[dev].engine.state.history;
                assert_eq!(live.floors[&[1; 16]].counter, 12);
                assert_eq!(live.heads, image.heads);
                assert_eq!(live.floors, image.floors);
                assert!(live.accepted_cursor.is_some());
                assert_eq!(live.accepted_cursor, image.accepted_cursor);
                assert_ne!(
                    h.saved_state(dev).history.accepted_cursor,
                    image.accepted_cursor
                );
                h.run_staged(dev, step);
                assert_eq!(h.saved_state(dev).history, image);
                return;
            }
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("head save did not run");
}

#[test]
fn failed_head_save_blocks_apply_put_and_history_get() {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 12);
    for _ in 0..60 {
        let step = h.poll_step(dev);
        if let Step::Persist { state, .. } = &step
            && !SyncState::parse(state).unwrap().history.heads.is_empty()
        {
            h.fail_persist[dev] = 1;
            h.run_staged(dev, step);
            assert!(matches!(h.poll_step(dev), Step::Wait(_)));
            h.advance(2_000);
            let retry = h.poll_step(dev);
            assert!(matches!(retry, Step::Persist { .. }));
            h.run_staged(dev, retry);
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("head save did not run");
}

#[test]
fn crash_before_head_save_rewalks_to_the_same_cut() {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 12);
    for _ in 0..60 {
        let step = h.poll_step(dev);
        if let Step::Persist { state, .. } = &step {
            let image = SyncState::parse(state).unwrap().history;
            if !image.heads.is_empty() {
                assert_ne!(
                    h.saved_state(dev).history.accepted_cursor,
                    image.accepted_cursor
                );
                h.crash(dev);
                h.advance(2_000);
                h.drive(dev);
                let durable = h.saved_state(dev).history;
                assert_eq!(durable.heads, image.heads);
                assert_eq!(durable.floors, image.floors);
                assert_eq!(durable.accepted_cursor, image.accepted_cursor);
                return;
            }
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("head save did not run");
}

#[test]
fn apply_without_records_or_save_debt_does_not_emit_an_extra_save() {
    let (mut h, dev) = start();
    let path = "notes/Story.md";
    let key = h.key_of(path, None);
    h.plant_file(&key, path, None, b"remote".to_vec());
    for _ in 0..50 {
        let step = h.poll_step(dev);
        if matches!(step, Step::Persist { .. }) && h.devices[dev].engine.sub == ExecSub::Apply {
            assert!(h.run_staged(dev, step).is_none());
            let engine = &mut h.devices[dev].engine;
            assert!(!engine.live_save_owed);
            let plan = engine.plan.as_mut().expect("remote file plan");
            assert!(!plan.apply.ops.is_empty());
            plan.applying.clear();
            engine.sub = ExecSub::Pre;
            assert!(matches!(
                h.poll_step(dev),
                Step::Io(Io::Local(LocalOp::Apply(_)))
            ));
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("the pre-Apply save did not run");
}

#[test]
fn floor_blocks_below_floor_remote_apply_and_adopt() {
    for tomb in [false, true] {
        let (mut h, dev) = start();
        let path = "notes/Story.md";
        let key = h.key_of(path, None);
        let id = decode_id(key.id()).unwrap();
        let stamp = |counter| Stamp {
            counter,
            device: device("dbbbbbbb"),
        };
        let live = |h: &Harness, counter, base: Option<u64>, body: &[u8]| {
            crate::vault::seal_file(
                &h.keys,
                &key,
                &crate::meta::FileMeta {
                    path: path.to_owned(),
                    stamp: stamp(counter),
                    base: base.map(stamp),
                    size: body.len() as u64,
                    blake3: B3::of(body),
                    deflate: false,
                    blob: None,
                    ident: None,
                    rule: crate::meta::RULE,
                },
                body,
            )
            .unwrap()
        };
        let store = |h: &mut Harness, cond, body| {
            let reply = h.remote.exec(&RemoteOp::Put {
                epoch: None,
                key: key.clone(),
                cond,
                body,
            });
            let Ok(Reply::Stored {
                version: Some(version),
                ..
            }) = reply
            else {
                panic!("fixture write refused: {reply:?}");
            };
            version
        };

        let initial = live(&h, 10, None, b"local copy");
        let initial = store(&mut h, crate::remote::Cond::IfNoneMatchAny, initial);
        h.drive(dev);
        assert_eq!(h.saved_state(dev).entries[&key].stamp, stamp(10));
        assert_eq!(h.devices[dev].local.get(path).unwrap(), b"local copy");
        let engine = &mut h.devices[dev].engine;
        engine.observe_live(&key, &stamp(12), false);
        let floor_save = engine.emit_persist(PersistSlot::Park);
        assert!(h.run_staged(dev, floor_save).is_none());
        assert_eq!(h.saved_state(dev).history.floors[&id], stamp(12));

        let too_old = if tomb {
            crate::vault::seal_tomb(
                &h.keys,
                &key,
                &crate::meta::TombMeta {
                    path: path.to_owned(),
                    stamp: stamp(11),
                    base: Some(stamp(10)),
                    ident: None,
                    rule: crate::meta::RULE,
                },
            )
            .unwrap()
        } else {
            live(&h, 11, Some(10), b"stale remote bytes")
        };
        let too_old = store(
            &mut h,
            crate::remote::Cond::IfMatch(initial.clone()),
            too_old,
        );
        refresh(&mut h, dev);
        assert_eq!(h.devices[dev].local.get(path).unwrap(), b"local copy");
        let entry = &h.saved_state(dev).entries[&key];
        assert_eq!(entry.stamp, stamp(10));
        assert_eq!(entry.version, initial);

        let current = live(&h, 12, Some(10), b"current remote bytes");
        store(&mut h, crate::remote::Cond::IfMatch(too_old), current);
        refresh(&mut h, dev);
        assert_eq!(
            h.devices[dev].local.get(path).unwrap(),
            b"current remote bytes"
        );
        assert_eq!(h.saved_state(dev).entries[&key].stamp, stamp(12));
    }
}

fn store_test_file(
    h: &mut Harness,
    key: &Key,
    path: &str,
    cond: crate::remote::Cond,
    stamp: Stamp,
    base: Option<Stamp>,
    body: &[u8],
) -> Version {
    let sealed = crate::vault::seal_file(
        &h.keys,
        key,
        &crate::meta::FileMeta {
            path: path.to_owned(),
            stamp,
            base,
            size: body.len() as u64,
            blake3: B3::of(body),
            deflate: false,
            blob: None,
            ident: None,
            rule: crate::meta::RULE,
        },
        body,
    )
    .unwrap();
    let reply = h.remote.exec(&RemoteOp::Put {
        epoch: None,
        key: key.clone(),
        cond,
        body: sealed,
    });
    let Ok(Reply::Stored {
        version: Some(version),
        ..
    }) = reply
    else {
        panic!("fixture write refused: {reply:?}");
    };
    version
}

#[test]
fn pre_apply_recheck_aborts_and_replans_when_floor_rises() {
    let (mut h, dev) = start();
    let path = "notes/Story.md";
    let key = h.key_of(path, None);
    let id = decode_id(key.id()).unwrap();
    let stamp = |counter| Stamp {
        counter,
        device: device("dbbbbbbb"),
    };
    let v10 = store_test_file(
        &mut h,
        &key,
        path,
        crate::remote::Cond::IfNoneMatchAny,
        stamp(10),
        None,
        b"stale remote",
    );

    let mut raised = false;
    let mut rescanned = false;
    for _ in 0..80 {
        let step = h.poll_step(dev);
        if !raised
            && matches!(step, Step::Persist { .. })
            && h.devices[dev].engine.sub == ExecSub::Apply
        {
            h.devices[dev].engine.observe_live(&key, &stamp(12), false);
            raised = true;
            assert!(h.run_staged(dev, step).is_none());
            continue;
        }
        if raised {
            assert!(
                !matches!(step, Step::Io(Io::Local(LocalOp::Apply(_)))),
                "stale Apply must not run after floor rose"
            );
            if matches!(step, Step::Io(Io::Local(LocalOp::Scan { .. }))) {
                rescanned = true;
            }
        }
        if matches!(step, Step::Wait(_)) {
            break;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    assert!(raised, "pre-Apply persist did not run");
    assert!(rescanned, "the pre-Apply check must rescan");
    assert!(h.devices[dev].local.get(path).is_none());
    assert!(!h.saved_state(dev).entries.contains_key(&key));
    assert_eq!(h.saved_state(dev).history.floors[&id], stamp(12));
    assert_eq!(
        h.saved_state(dev)
            .pending
            .get(&key)
            .map(|pending| pending.version.clone()),
        Some(v10.clone())
    );

    store_test_file(
        &mut h,
        &key,
        path,
        crate::remote::Cond::IfMatch(v10),
        stamp(12),
        Some(stamp(10)),
        b"current remote",
    );
    refresh(&mut h, dev);
    assert_eq!(h.devices[dev].local.get(path).unwrap(), b"current remote");
    assert_eq!(h.saved_state(dev).entries[&key].stamp, stamp(12));
}

#[test]
fn pre_write_recheck_drops_stale_stamp_and_replans_above_floor() {
    let other_stamp = |counter| Stamp {
        counter,
        device: device("dbbbbbbb"),
    };

    {
        let (mut h, dev) = start();
        h.drive(dev);
        let path = "notes/Sending.md";
        let key = h.key_of(path, None);
        h.write(dev, path, b"local edit".to_vec(), Origin::Kalem);
        h.hint(dev, Hint::Hidden);

        let mut raised = false;
        let mut rescanned = false;
        let mut sent_stamp = None;
        for _ in 0..80 {
            let step = h.poll_step(dev);
            if !raised
                && h.devices[dev]
                    .engine
                    .sending
                    .as_ref()
                    .and_then(|s| s.stamp.as_ref())
                    .is_some()
                && matches!(step, Step::Io(Io::Remote(RemoteOp::Put { .. })))
            {
                h.devices[dev].engine.outstanding = None;
                h.devices[dev]
                    .engine
                    .observe_live(&key, &other_stamp(12), false);
                raised = true;
                continue;
            }
            if raised {
                if matches!(step, Step::Io(Io::Local(LocalOp::Scan { .. }))) {
                    rescanned = true;
                }
                if let Step::Io(Io::Remote(RemoteOp::Put {
                    key: put_key, body, ..
                })) = &step
                    && *put_key == key
                {
                    let Ok(Opened::File(file)) = crate::vault::open(&h.keys, &key, body.bytes())
                    else {
                        panic!("sent body did not open as a file");
                    };
                    assert!(
                        file.meta.stamp > other_stamp(12),
                        "the old seal crossed a raised floor: {:?}",
                        file.meta.stamp
                    );
                    sent_stamp = Some(file.meta.stamp);
                }
            }
            if matches!(step, Step::Wait(_)) {
                break;
            }
            assert!(h.run_staged(dev, step).is_none());
        }
        assert!(raised, "sending did not seal");
        assert!(rescanned, "dropping stale sending must rescan");
        assert!(
            sent_stamp.is_some_and(|s| s > other_stamp(12)),
            "replanned write must carry a stamp above the floor"
        );
    }

    {
        let (mut h, dev) = start();
        h.drive(dev);
        let path = "notes/Resend.md";
        let key = h.key_of(path, None);
        h.write(dev, path, b"lost write".to_vec(), Origin::Kalem);
        h.hint(dev, Hint::Hidden);

        let mut lost = false;
        let mut stale_stamp = None;
        for _ in 0..80 {
            let step = h.poll_step(dev);
            if !lost && matches!(step, Step::Io(Io::Remote(RemoteOp::Put { .. }))) {
                stale_stamp = h.devices[dev]
                    .engine
                    .sending
                    .as_ref()
                    .and_then(|s| s.stamp.clone());
                let now = h.at();
                let epoch = h.devices[dev].engine.proof_epoch.clone();
                h.devices[dev].engine.finish_remote(
                    now,
                    crate::remote::RemoteResult {
                        account_stamp: None,
                        charged: 0,
                        epoch,
                        result: Err(Fault::Lost),
                        budget_key: None,
                    },
                );
                lost = true;
                break;
            }
            assert!(h.run_staged(dev, step).is_none());
        }
        assert!(lost);
        let stale_stamp = stale_stamp.expect("lost send had a stamp");
        assert!(h.devices[dev].engine.resend.is_some());

        h.devices[dev]
            .engine
            .observe_live(&key, &other_stamp(12), false);

        let mut rescanned = false;
        let mut saw_resend_info = false;
        let mut sent_stamp = None;
        for _ in 0..80 {
            let step = h.poll_step(dev);
            if h.devices[dev]
                .engine
                .resend_info
                .as_ref()
                .is_some_and(|info| info.descriptor.stamp == stale_stamp)
            {
                saw_resend_info = true;
            }
            if matches!(step, Step::Io(Io::Local(LocalOp::Scan { .. }))) {
                rescanned = true;
            }
            if let Step::Io(Io::Remote(RemoteOp::Put {
                key: put_key, body, ..
            })) = &step
                && *put_key == key
            {
                let Ok(Opened::File(file)) = crate::vault::open(&h.keys, &key, body.bytes()) else {
                    panic!("sent body did not open as a file");
                };
                assert!(
                    file.meta.stamp > other_stamp(12),
                    "stale resend crossed a raised floor: {:?}",
                    file.meta.stamp
                );
                sent_stamp = Some(file.meta.stamp);
            }
            if matches!(step, Step::Wait(_)) {
                break;
            }
            assert!(h.run_staged(dev, step).is_none());
        }
        assert!(saw_resend_info, "dropping resend must keep resend_info");
        assert!(rescanned, "dropping stale resend must rescan");
        assert!(sent_stamp.is_some_and(|s| s > other_stamp(12)));
    }

    {
        let (mut h, dev) = start();
        h.drive(dev);
        let path = "notes/Cycle.md";
        let key = h.key_of(path, None);
        h.write(dev, path, b"cycle bytes".to_vec(), Origin::Kalem);
        h.hint(dev, Hint::Hidden);

        let mut staged_ready = false;
        for _ in 0..80 {
            let step = h.poll_step(dev);
            if matches!(step, Step::Io(Io::Remote(RemoteOp::Put { .. }))) {
                let engine = &mut h.devices[dev].engine;
                engine.outstanding = None;
                let staged = engine.sending.take().expect("sealed sending");
                engine.cycle_staged.push_back(staged);
                engine.observe_live(&key, &other_stamp(12), false);
                staged_ready = true;
                break;
            }
            assert!(h.run_staged(dev, step).is_none());
        }
        assert!(staged_ready);

        let mut rescanned = false;
        let mut sent_stamp = None;
        for _ in 0..80 {
            let step = h.poll_step(dev);
            if matches!(step, Step::Io(Io::Local(LocalOp::Scan { .. }))) {
                rescanned = true;
            }
            if let Step::Io(Io::Remote(RemoteOp::Put {
                key: put_key, body, ..
            })) = &step
                && *put_key == key
            {
                let Ok(Opened::File(file)) = crate::vault::open(&h.keys, &key, body.bytes()) else {
                    panic!("sent body did not open as a file");
                };
                assert!(
                    file.meta.stamp > other_stamp(12),
                    "stale cycle_staged crossed a raised floor: {:?}",
                    file.meta.stamp
                );
                sent_stamp = Some(file.meta.stamp);
            }
            if matches!(step, Step::Wait(_)) {
                break;
            }
            assert!(h.run_staged(dev, step).is_none());
        }
        assert!(rescanned, "dropping stale cycle_staged must rescan");
        assert!(sent_stamp.is_some_and(|s| s > other_stamp(12)));
    }

    {
        let (mut h, dev) = start();
        let path = "notes/Queued.md";
        let key = h.key_of(path, None);
        let v10 = store_test_file(
            &mut h,
            &key,
            path,
            crate::remote::Cond::IfNoneMatchAny,
            other_stamp(10),
            None,
            b"v10",
        );
        h.drive(dev);
        let v11 = store_test_file(
            &mut h,
            &key,
            path,
            crate::remote::Cond::IfMatch(v10),
            other_stamp(11),
            Some(other_stamp(10)),
            b"remote v11",
        );
        h.write(dev, path, b"local clash edit".to_vec(), Origin::Kalem);
        h.hint(dev, Hint::Hidden);
        h.ping(dev);
        h.advance(1_200);

        let mut queued_invalidated = false;
        let mut rescanned = false;
        for _ in 0..80 {
            let step = h.poll_step(dev);
            let engine = &mut h.devices[dev].engine;
            if !queued_invalidated
                && engine.sub == ExecSub::Push
                && engine.sending.is_none()
                && engine.queue.iter().any(|push| push.key == key)
            {
                engine.outstanding = None;
                engine.observe_live(&key, &other_stamp(12), false);
                queued_invalidated = true;
                continue;
            }
            if queued_invalidated {
                assert!(
                    !matches!(step, Step::Io(Io::Remote(RemoteOp::Put { .. }))),
                    "stale queued push must not be admitted after floor rose above remote view"
                );
                if matches!(step, Step::Io(Io::Local(LocalOp::Scan { .. }))) {
                    rescanned = true;
                }
            }
            if matches!(step, Step::Wait(_)) {
                break;
            }
            assert!(h.run_staged(dev, step).is_none());
        }
        assert!(queued_invalidated, "queued clash push did not form");
        assert!(rescanned, "dropping invalidated queue must rescan");
        assert_eq!(h.saved_state(dev).entries[&key].version, v11);
        assert_eq!(
            h.saved_state(dev).history.floors[&decode_id(key.id()).unwrap()],
            other_stamp(12)
        );
        assert!(h.devices[dev].engine.key_notices.iter().any(|notice| {
            notice.key.as_ref() == Some(&key) && notice.kind == plan::KeyKind::Deferred
        }));
    }
}

#[test]
fn adoption_recheck_rejects_below_floor_result() {
    let other_stamp = |counter| Stamp {
        counter,
        device: device("dbbbbbbb"),
    };

    {
        let (mut h, dev) = start();
        h.drive(dev);
        let path = "notes/ConfirmPush.md";
        let key = h.key_of(path, None);
        h.write(dev, path, b"draft".to_vec(), Origin::Kalem);
        h.hint(dev, Hint::Hidden);

        let mut in_flight = false;
        for _ in 0..80 {
            let step = h.poll_step(dev);
            if matches!(step, Step::Io(Io::Remote(RemoteOp::Put { .. }))) {
                in_flight = true;
                break;
            }
            assert!(h.run_staged(dev, step).is_none());
        }
        assert!(in_flight);

        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        let sending = engine.sending.clone().expect("in-flight sending");
        let stale_stamp = sending.stamp.clone().expect("stamped");
        assert!(stale_stamp < other_stamp(12));
        engine.observe_live(&key, &other_stamp(12), false);

        let v_put = Version::new("v-below-floor-put".to_owned());
        let epoch = engine.proof_epoch.clone();
        engine.finish_remote(
            now,
            crate::remote::RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch,
                result: Ok(Reply::Stored {
                    receipt: None,
                    version: Some(v_put.clone()),
                }),
                budget_key: None,
            },
        );
        assert!(
            !engine.state.entries.contains_key(&sending.push.key),
            "confirm_push adopted a below-floor Stored reply"
        );
        assert_eq!(
            engine
                .state
                .pending
                .get(&key)
                .map(|pending| pending.version.clone()),
            Some(v_put)
        );

        let resend = ResendState {
            epoch: sending.epoch.clone(),
            push: sending.push.clone(),
            local_path: sending.local_path.clone(),
            observed_change: sending.observed_change,
            sent_path: sending.sent_path.clone(),
            sealed: sending.sealed.clone().expect("sealed"),
            stamp: stale_stamp.clone(),
            blake3: sending.push.blake3,
        };
        engine.resend = Some(resend.clone());
        engine.resend_info = None;
        let v_resend = Version::new("v-below-floor-resend".to_owned());
        engine.confirm_resend(Millis::from_u64(0), &resend, &v_resend, true);
        assert!(!engine.state.entries.contains_key(&key));
        assert!(engine.resend.is_none());
        assert_eq!(
            engine
                .resend_info
                .as_ref()
                .map(|info| &info.descriptor.stamp),
            Some(&stale_stamp)
        );

        let v_412 = Version::new("v-below-floor-412".to_owned());
        engine.confirm_sending_412(Millis::from_u64(0), &sending, &v_412);
        assert!(!engine.state.entries.contains_key(&key));
    }

    {
        let (mut h, dev) = start();
        let path = "notes/LinkedAdopt.md";
        let key = h.key_of(path, None);
        let v10 = store_test_file(
            &mut h,
            &key,
            path,
            crate::remote::Cond::IfNoneMatchAny,
            other_stamp(10),
            None,
            b"linked bytes",
        );
        let mut apply_step = None;
        for _ in 0..80 {
            let step = h.poll_step(dev);
            if matches!(step, Step::Io(Io::Local(LocalOp::Apply(_)))) {
                apply_step = Some(step);
                break;
            }
            assert!(h.run_staged(dev, step).is_none());
        }
        let apply_step = apply_step.expect("Apply did not emit");
        h.devices[dev]
            .engine
            .observe_live(&key, &other_stamp(12), false);
        assert!(h.run_staged(dev, apply_step).is_none());
        let engine = &h.devices[dev].engine;
        assert!(
            !engine.state.entries.contains_key(&key),
            "complete_apply adopted a linked result below floor"
        );
        assert_eq!(
            engine
                .state
                .pending
                .get(&key)
                .map(|pending| pending.version.clone()),
            Some(v10)
        );
    }

    {
        let (mut h, dev) = start();
        h.drive(dev);
        let path = "notes/PureAdopt.md";
        let key = h.key_of(path, None);
        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        engine.observe_live(&key, &other_stamp(12), false);

        let v10 = Version::new("v10-pure".to_owned());
        let mut plan = Plan::empty(BTreeMap::new());
        plan.adopt.push((
            key.clone(),
            Entry {
                path: path.to_owned(),
                version: v10.clone(),
                stamp: other_stamp(10),
                base: Base::Live {
                    blake3: B3::of(b"pure"),
                    size: 4,
                },
                ident: None,
                sealed_size: None,
            },
        ));
        let local = LocalView {
            files: BTreeMap::new(),
            stashes: BTreeMap::new(),
            project_id: None,
            complete: true,
            case_insensitive: false,
            adopted: Vec::new(),
        };
        engine.post_plan(now, plan, &local);
        assert!(
            !engine.state.entries.contains_key(&key),
            "post_plan adopted a pure result below floor"
        );
        assert_eq!(
            engine
                .state
                .pending
                .get(&key)
                .map(|pending| pending.version.clone()),
            Some(v10)
        );
    }

    {
        let (mut h, dev) = start();
        let path = "notes/Apply412.md";
        let key = h.key_of(path, None);
        let v10 = store_test_file(
            &mut h,
            &key,
            path,
            crate::remote::Cond::IfNoneMatchAny,
            other_stamp(10),
            None,
            b"v10",
        );
        h.drive(dev);
        let now = h.at();
        let engine = &mut h.devices[dev].engine;
        engine.observe_live(&key, &other_stamp(12), false);
        let v11 = Version::new("v11-412".to_owned());
        let object = RemoteObject::File {
            version: v11.clone(),
            meta: crate::meta::FileMeta {
                path: path.to_owned(),
                stamp: other_stamp(11),
                base: Some(other_stamp(10)),
                size: 3,
                blake3: B3::of(b"v11"),
                deflate: false,
                blob: None,
                ident: None,
                rule: crate::meta::RULE,
            },
            content: b"v11".to_vec(),
        };
        engine.apply_412_object(now, &key, &v11, &object);
        assert_eq!(engine.state.entries[&key].version, v10);
        assert_eq!(engine.state.entries[&key].stamp, other_stamp(10));
        assert!(engine.stale_doubts.contains(&key));
        assert_eq!(
            engine
                .state
                .pending
                .get(&key)
                .map(|pending| pending.version.clone()),
            Some(v11)
        );
    }
}

#[test]
fn aborted_apply_leaves_its_version_owed() {
    let (mut h, dev) = start();
    let path_a = "notes/Story.md";
    let path_b = "notes/Other.md";
    let key_a = h.key_of(path_a, None);
    let key_b = h.key_of(path_b, None);
    let stamp = |counter| Stamp {
        counter,
        device: device("dbbbbbbb"),
    };

    let va10 = store_test_file(
        &mut h,
        &key_a,
        path_a,
        crate::remote::Cond::IfNoneMatchAny,
        stamp(10),
        None,
        b"a v10",
    );
    let vb10 = store_test_file(
        &mut h,
        &key_b,
        path_b,
        crate::remote::Cond::IfNoneMatchAny,
        stamp(10),
        None,
        b"b v10",
    );
    h.drive(dev);
    assert_eq!(h.devices[dev].local.get(path_a).unwrap(), b"a v10");
    assert_eq!(h.devices[dev].local.get(path_b).unwrap(), b"b v10");

    let va11 = store_test_file(
        &mut h,
        &key_a,
        path_a,
        crate::remote::Cond::IfMatch(va10),
        stamp(11),
        Some(stamp(10)),
        b"a v11",
    );
    let vb11 = store_test_file(
        &mut h,
        &key_b,
        path_b,
        crate::remote::Cond::IfMatch(vb10),
        stamp(11),
        Some(stamp(10)),
        b"b v11",
    );
    h.ping(dev);
    h.advance(1_200);

    let mut raised = false;
    let mut crashed = false;
    for _ in 0..80 {
        let step = h.poll_step(dev);
        if !raised
            && matches!(step, Step::Persist { .. })
            && h.devices[dev].engine.sub == ExecSub::Apply
        {
            h.devices[dev]
                .engine
                .observe_live(&key_a, &stamp(12), false);
            raised = true;
            assert!(h.run_staged(dev, step).is_none());
            continue;
        }
        if raised {
            assert!(
                !matches!(step, Step::Io(Io::Local(LocalOp::Apply(_)))),
                "aborted Apply must not touch disk"
            );
            if matches!(step, Step::Io(Io::Local(LocalOp::Scan { .. }))) {
                h.crash(dev);
                crashed = true;
                break;
            }
        }
        if matches!(step, Step::Wait(_)) {
            break;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    assert!(raised, "pre-Apply persist did not run");
    assert!(crashed, "aborted Apply did not reach rescan");
    assert_eq!(h.devices[dev].local.get(path_a).unwrap(), b"a v10");
    assert_eq!(h.devices[dev].local.get(path_b).unwrap(), b"b v10");
    let durable = h.saved_state(dev);
    assert_eq!(
        durable.pending.get(&key_a).map(|p| p.version.clone()),
        Some(va11.clone()),
        "aborted Apply must leave key_a's version durably owed"
    );
    assert_eq!(
        durable.pending.get(&key_b).map(|p| p.version.clone()),
        Some(vb11),
        "aborted Apply must leave co-batched key_b's version durably owed"
    );

    store_test_file(
        &mut h,
        &key_a,
        path_a,
        crate::remote::Cond::IfMatch(va11),
        stamp(12),
        Some(stamp(10)),
        b"a v12",
    );
    h.advance(2_000);
    h.drive(dev);
    assert_eq!(
        h.devices[dev].local.get(path_b).unwrap(),
        b"b v11",
        "co-batched key_b must be re-read and applied after reboot"
    );
    assert_eq!(h.saved_state(dev).entries[&key_b].stamp, stamp(11));
    assert_eq!(
        h.devices[dev].local.get(path_a).unwrap(),
        b"a v12",
        "key_a must be re-read and applied once at floor"
    );
    assert_eq!(h.saved_state(dev).entries[&key_a].stamp, stamp(12));
}

#[test]
fn epoch_change_during_a_lost_single_puts_412_read_keeps_its_proof() {
    let (mut h, dev) = start();
    let (put, key, stamp) = stage_epoch_write(&mut h, dev, false);
    let now = h.at();
    assert!(matches!(
        h.remote.exec_proven(&put).result,
        Ok(Reply::Stored { .. })
    ));
    let engine = &mut h.devices[dev].engine;
    assert!(engine.finish_remote(now, Err(Fault::Lost).into()));
    assert!(matches!(h.poll_step(dev), Step::Io(Io::Remote(resend)) if resend == put));
    let engine = &mut h.devices[dev].engine;
    assert!(engine.finish_remote(
        now,
        remote::RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: put.write_epoch().cloned(),
            result: Ok(Reply::Precondition {
                current: Current::Unknown
            }),
            budget_key: None,
        }
    ));
    assert!(
        matches!(h.poll_step(dev), Step::Io(Io::Remote(RemoteOp::Get { key: read })) if read == key)
    );
    h.remote.bump_proof_epoch();
    let fault = h.remote.read_fault(Fault::NotFound);
    let engine = &mut h.devices[dev].engine;
    assert!(!engine.finish_remote(now, fault));
    assert!(engine.epoch_held);
    engine.apply_retry();
    assert_eq!(
        engine
            .resend_info
            .as_ref()
            .map(|info| &info.descriptor.stamp),
        Some(&stamp)
    );
    let before = h.counts[dev].gets;
    h.drive(dev);
    assert_eq!(h.counts[dev].gets, before);
    assert_eq!(h.saved_state(dev).entries[&key].stamp, stamp);
}

fn stage_epoch_write(h: &mut Harness, dev: usize, multipart: bool) -> (RemoteOp, Key, Stamp) {
    let path = "manuscript/epoch-write.md";
    let bytes = if multipart {
        super::super::harness::big_body(0, "s1scene1", 500)
    } else {
        b"---\nid: s1scene1\n---\nmy original draft\n".to_vec()
    };
    h.write(dev, path, bytes, Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    h.advance(11_000);
    for _ in 0..100 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op @ (RemoteOp::Put { .. } | RemoteOp::UploadComplete { .. }))) =
            &step
        {
            let send = h.devices[dev].engine.sending.as_ref().unwrap();
            assert!(
                !h.devices[dev]
                    .engine
                    .state
                    .entries
                    .contains_key(&send.push.key)
            );
            return (
                op.clone(),
                send.push.key.clone(),
                send.stamp.clone().unwrap(),
            );
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("no committing remote write");
}

fn answer_epoch_write(
    h: &mut Harness,
    dev: usize,
    write: &RemoteOp,
    lands: bool,
    usable: bool,
) -> Option<Version> {
    let result = if lands {
        h.remote.exec_proven(write).result
    } else {
        Err(Fault::UnusableResponse)
    };
    let version = match &result {
        Ok(Reply::Stored { version, .. }) => version.clone(),
        Err(Fault::UnusableResponse) if !lands => None,
        _ => panic!("unexpected committing reply"),
    };
    h.remote.bump_proof_epoch();
    let epoch = h.remote.read_fault(Fault::NotFound).epoch;
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    assert_ne!(engine.proof_epoch, epoch);
    let result = if usable {
        result
    } else {
        Err(Fault::UnusableResponse)
    };
    assert!(!engine.finish_remote(
        now,
        remote::RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch,
            result,
            budget_key: None,
        }
    ));
    assert!(engine.epoch_held);
    version
}

#[test]
fn put_answered_with_another_epoch_is_reconciled_by_row_after_retry() {
    for usable in [false, true] {
        let (mut h, dev) = start();
        let (op, key, stamp) = stage_epoch_write(&mut h, dev, false);
        let version = answer_epoch_write(&mut h, dev, &op, true, usable).unwrap();
        let before = h.counts[dev];
        h.devices[dev].engine.apply_retry();
        h.drive(dev);
        assert_eq!(h.counts[dev].gets, before.gets, "row needs no GET");
        assert_eq!(
            h.counts[dev].puts, before.puts,
            "the create is already visible"
        );
        assert_eq!(h.local_files(dev).len(), 1, "no conflict copy");
        let state = h.saved_state(dev);
        assert_eq!(state.entries[&key].version, version);
        assert_eq!(state.entries[&key].stamp, stamp);
        assert_eq!(crate::engine::harness::transfers(&state, &key), 1);
    }
}

#[test]
fn epoch_change_reconciles_landed_multipart_by_row_without_reupload_or_download() {
    let (mut h, dev) = start();
    h.remote.set_single_put_max(400);
    h.remote.set_part_size(100);
    h.drive(dev);
    h.crash(dev);
    let (op, key, stamp) = stage_epoch_write(&mut h, dev, true);
    assert!(matches!(op, RemoteOp::UploadComplete { .. }));
    let version = answer_epoch_write(&mut h, dev, &op, true, false).unwrap();
    let before = h.counts[dev];
    h.devices[dev].engine.apply_retry();
    h.drive(dev);
    assert_eq!(h.counts[dev].gets, before.gets);
    assert_eq!(h.counts[dev].ranges, before.ranges);
    assert_eq!(
        h.counts[dev].uploads,
        before.uploads + 1,
        "only abort cleanup"
    );
    assert_eq!(h.counts[dev].puts, before.puts);
    assert_eq!(h.remote.write_log().len(), 1);
    assert_eq!(h.local_files(dev).len(), 1);
    let state = h.saved_state(dev);
    assert_eq!(state.entries[&key].stamp, stamp);
    assert_eq!(state.entries[&key].version, version);
    assert_eq!(crate::engine::harness::transfers(&state, &key), 1);
}

#[test]
fn absent_row_keeps_resend_info_and_the_fresh_send_stays_conditional() {
    let (mut h, dev) = start();
    let (op, key, stamp) = stage_epoch_write(&mut h, dev, false);
    answer_epoch_write(&mut h, dev, &op, false, false);
    h.devices[dev].engine.apply_retry();
    for _ in 0..120 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Put {
            key: sent,
            cond,
            epoch,
            ..
        })) = &step
        {
            assert_eq!(*sent, key);
            assert!(matches!(cond, Cond::IfNoneMatchAny));
            assert!(epoch.is_some() && epoch.as_ref() != op.write_epoch());
            let engine = &h.devices[dev].engine;
            assert_eq!(
                engine
                    .resend_info
                    .as_ref()
                    .map(|info| &info.descriptor.stamp),
                Some(&stamp)
            );
            assert_ne!(
                engine.sending.as_ref().unwrap().stamp.as_ref(),
                Some(&stamp)
            );
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("no fresh conditional PUT");
}

#[test]
fn own_write_below_floor_is_not_adopted_by_row() {
    let (mut h, dev) = start();
    let (op, key, stamp) = stage_epoch_write(&mut h, dev, false);
    let version = answer_epoch_write(&mut h, dev, &op, true, false).unwrap();
    let id = decode_id(key.id()).unwrap();
    let before = h.counts[dev].gets;
    let engine = &mut h.devices[dev].engine;
    engine.state.history.observe(
        id,
        &Stamp {
            counter: stamp.counter + 10,
            device: device("dbbbbbbb"),
        },
    );
    engine.apply_retry();
    h.drive(dev);
    let engine = &h.devices[dev].engine;
    assert!(!engine.state.entries.contains_key(&key));
    assert_eq!(engine.state.pending[&key].version, version);
    assert_eq!(
        engine
            .resend_info
            .as_ref()
            .map(|info| &info.descriptor.stamp),
        Some(&stamp)
    );
    assert_eq!(
        h.counts[dev].gets, before,
        "the row went through the confirm gate"
    );
    assert_eq!(crate::engine::harness::transfers(&engine.state, &key), 0);
}

fn plant_newer_head_for(h: &mut Harness, writer: DeviceId, counter: u64) -> (Key, Version) {
    let key = HistoryKey::new(writer, counter).unwrap();
    let (wire, _) = plant_history_key(h, key, None, true, 31, 1, [1; 16]);
    let Ok(Reply::Object { body, .. }) = h.remote.exec(&RemoteOp::Get { key: wire.clone() }) else {
        panic!("expected the fixture head");
    };
    let ctx = Context::new("hist", &h.keys.rpid, wire.as_str());
    let opened = envelope::open(body.bytes(), h.keys.content.expose(), &ctx).unwrap();
    let mut meta: serde_json::Value = serde_json::from_slice(&opened.meta).unwrap();
    meta["v"] = serde_json::json!(3);
    let meta = serde_json::to_vec(&meta).unwrap();
    let mut plain = u32::try_from(meta.len()).unwrap().to_be_bytes().to_vec();
    plain.extend_from_slice(&meta);
    plain.extend_from_slice(&opened.payload);
    let sealed = envelope::seal_p(
        h.keys.content.expose(),
        &[93; envelope::PREFIX_LEN],
        &ctx,
        &plain,
    )
    .unwrap();
    let version = h.remote.plant_history(&wire, sealed);
    (wire, version)
}

fn plant_authority_hold(h: &mut Harness, counter: u64) -> (Key, Version) {
    plant_newer_head_for(h, device("dbbbbbbb"), counter)
}

#[test]
fn incomplete_head_defers_salvaged_row_adoption() {
    let (mut h, dev) = start();
    let (op, key, _) = stage_epoch_write(&mut h, dev, false);
    let version = answer_epoch_write(&mut h, dev, &op, true, false).unwrap();
    plant_authority_hold(&mut h, 2);
    let engine = &mut h.devices[dev].engine;
    engine.apply_retry();
    h.drive(dev);
    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_hold(), Some(HistoryHold::NeedsUpdate));
    assert!(!engine.state.entries.contains_key(&key));
    assert_eq!(engine.state.pending[&key].version, version);
    assert!(engine.resend_info.is_some());
    assert_eq!(
        h.remote
            .write_log()
            .iter()
            .filter(|write| write.key == key)
            .count(),
        1
    );
    assert_eq!(h.local_files(dev).len(), 1);
}

#[test]
fn thinning_busy_on_get_page_and_history_get_never_spins() {
    use crate::gov::{Governor, Policy};

    for kind in ["page", "object", "history"] {
        let (mut h, dev) = start();
        h.gov = Governor::with_policy(Policy::Hosted);
        match kind {
            "object" => {
                let path = "manuscript/remote.md";
                let id = "s1scene1";
                let key = h.key_of(path, Some(id));
                h.plant_file(
                    &key,
                    path,
                    crate::model::Ident::parse(id),
                    b"---\nid: s1scene1\n---\nhi\n".to_vec(),
                );
            }
            "history" => {
                plant(&mut h, 1, None, true, 5);
            }
            _ => {}
        }
        let op = (0..40)
            .find_map(|_| {
                let step = h.poll_step(dev);
                match &step {
                    Step::Io(Io::Remote(op @ RemoteOp::Get { .. })) if kind != "page" => {
                        return Some(op.clone());
                    }
                    Step::Io(Io::Remote(op @ RemoteOp::Changes { .. })) if kind == "page" => {
                        return Some(op.clone());
                    }
                    _ => {}
                }
                h.run_staged(dev, step);
                h.advance(1_001);
                None
            })
            .expect("the target read");
        let now = h.at();
        let result = h.remote.read_fault(Fault::ThinningBusy(60_000));
        h.gov.report_remote(now, &op, &result.result, &mut || 20);
        h.devices[dev].engine.finish_remote(now, result);
        assert!(h.devices[dev].engine.thinning_until.is_none());
        assert_eq!(
            h.gov.wait_until(now, Lane::Reads),
            Some(Millis::from_u64(now.as_u64() + 2_000))
        );
        for _ in 0..20 {
            let step = h.poll_step(dev);
            assert!(
                !matches!(step, Step::Io(Io::Remote(_))),
                "no read retry at the same clock"
            );
            if h.run_staged(dev, step).is_some() {
                break;
            }
        }
    }
}

#[test]
fn history_reserve_is_neutral_to_governor_and_has_no_coverage_effect() {
    use crate::gov::{Governor, Policy};
    use crate::model::ProofEpoch;

    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 31);
    h.drive(dev);
    assert!(
        h.devices[dev]
            .engine
            .state
            .history
            .accepted_cursor
            .is_some()
    );
    h.gov = Governor::with_policy(Policy::Hosted);
    h.ping(dev);
    h.advance(1_200);
    let Step::Io(Io::Remote(op @ RemoteOp::Changes { .. })) = h.poll_step(dev) else {
        panic!("no current feed");
    };
    let now = h.at();
    let before = h.devices[dev].engine.state.history.clone();
    let live_cursor = h.devices[dev].engine.state.cursor.clone();
    let epoch = h.devices[dev].engine.proof_epoch.clone();
    let fault = Err(Fault::HistoryReserve {
        resource: crate::hosted::HistoryReserveResource::Bytes,
        wait: Some(240_000),
    });
    h.gov.report_remote(now, &op, &fault, &mut || 20);
    for lane in [Lane::Reads, Lane::Writes] {
        assert!(h.gov.admits(now, lane));
        assert!(h.gov.wait_until(now, lane).is_none());
    }
    assert!(!h.gov.quota_holds());
    let engine = &mut h.devices[dev].engine;
    assert!(!engine.finish_remote(
        now,
        remote::RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: ProofEpoch::parse("unverified-header"),
            result: fault,
            budget_key: None,
        }
    ));
    assert!(!engine.epoch_held);
    assert_eq!(engine.history_hold(), None);
    assert_eq!(engine.proof_epoch, epoch);
    assert_eq!(engine.state.cursor, live_cursor);
    assert!(engine.state.history == before);
    let wake = Millis::from_u64(now.as_u64() + 2_000);
    assert!(matches!(h.poll_step(dev), Step::Wait(Some(at)) if at == wake));
    h.advance(2_000);
    assert!(matches!(h.poll_step(dev), Step::Io(Io::Remote(retry)) if retry == op));
}

#[test]
fn missing_required_archive_blob_accepts_floors_marks_archive_incomplete_with_zero_gets() {
    let (mut h, dev) = start();
    let (head, _) = plant(&mut h, 1, None, true, 31);
    h.drive(dev);
    let state = h.saved_state(dev);
    assert_eq!(state.history.floors[&[1; 16]].counter, 31);
    assert_eq!(state.history.accepted_cursor, state.cursor);
    assert!(state.history.accepted_cursor.is_some());
    assert_eq!(h.devices[dev].engine.history_hold(), None);
    assert_eq!(h.counts[dev].gets, 1, "only the History head was fetched");
    let image: serde_json::Value = serde_json::from_str(&state.to_json()).unwrap();
    assert_eq!(image["historyRead"]["heads"][0]["archiveComplete"], false);
    assert_eq!(h.devices[dev].engine.state.history.rows.len(), 1);

    let blob = blob_key("aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    h.remote.plant_history(&blob, vec![1]);
    refresh(&mut h, dev);
    let read_complete = |h: &Harness| {
        let state = h.saved_state(dev);
        let image: serde_json::Value = serde_json::from_str(&state.to_json()).unwrap();
        image["historyRead"]["heads"][0]["archiveComplete"]
            .as_bool()
            .unwrap()
    };
    assert!(read_complete(&h));
    assert!(
        h.devices[dev].engine.no_blob_proven(),
        "a row does not authenticate bytes"
    );
    h.crash(dev);
    h.drive(dev);
    assert!(
        read_complete(&h),
        "warm feed silence keeps the observed row"
    );
    assert!(h.remote.server_delete(&blob));
    refresh(&mut h, dev);
    assert!(!read_complete(&h));
    assert_eq!(h.devices[dev].engine.history_hold(), None);
    assert_eq!(h.counts[dev].gets, 1);

    h.remote.plant_history(&blob, vec![1]);
    refresh(&mut h, dev);
    assert!(read_complete(&h));
    assert!(h.remote.server_delete(&blob));
    h.remote.bump_proof_epoch();
    let engine = &mut h.devices[dev].engine;
    engine.hold_epoch(None);
    engine.apply_retry();
    h.drive(dev);
    assert!(
        !read_complete(&h),
        "complete relist absence invalidates the row"
    );
    let accepted = h.saved_state(dev);
    assert_eq!(accepted.history.floors[&[1; 16]].counter, 31);
    assert_eq!(accepted.history.accepted_cursor, accepted.cursor);
    assert_eq!(h.counts[dev].gets, 1, "no archive round trip");
    assert_eq!(
        accepted
            .history
            .heads
            .values()
            .next()
            .unwrap()
            .evidence
            .key
            .wire_key(),
        head.as_str()
    );

    let mut old: serde_json::Value = serde_json::from_str(&accepted.to_json()).unwrap();
    old["historyRead"]["heads"][0]
        .as_object_mut()
        .unwrap()
        .remove("archiveComplete");
    let old = crate::state::SyncState::parse(&serde_json::to_vec(&old).unwrap()).unwrap();
    let old_image: serde_json::Value = serde_json::from_str(&old.to_json()).unwrap();
    assert_eq!(
        old_image["historyRead"]["heads"][0]["archiveComplete"],
        true
    );
}

#[cfg(feature = "vectors")]
#[test]
fn authenticated_newer_history_head_reports_needs_update_distinct_from_damaged_head() {
    for newer in [true, false] {
        let (mut h, dev) = start();
        let (key, _) = plant(&mut h, 1, None, true, 31);
        let Ok(Reply::Object { body, .. }) = h.remote.exec(&RemoteOp::Get { key: key.clone() })
        else {
            panic!("the fixture head is present");
        };
        let ctx = Context::new("hist", &h.keys.rpid, key.as_str());
        let opened = envelope::open(body.bytes(), h.keys.content.expose(), &ctx).unwrap();
        let mut meta: serde_json::Value = serde_json::from_slice(&opened.meta).unwrap();
        meta["v"] = if newer {
            serde_json::json!(3)
        } else {
            serde_json::json!("bad")
        };
        let meta = serde_json::to_vec(&meta).unwrap();
        let mut plain = u32::try_from(meta.len()).unwrap().to_be_bytes().to_vec();
        plain.extend_from_slice(&meta);
        plain.extend_from_slice(&opened.payload);
        let prefix = if newer { 91 } else { 92 };
        let sealed = envelope::seal_p(
            h.keys.content.expose(),
            &[prefix; envelope::PREFIX_LEN],
            &ctx,
            &plain,
        )
        .unwrap();
        h.remote.plant_history(&key, sealed);
        h.drive(dev);
        let engine = &h.devices[dev].engine;
        assert_eq!(
            engine.history_hold(),
            Some(if newer {
                HistoryHold::NeedsUpdate
            } else {
                HistoryHold::Head
            })
        );
        assert!(engine.state.history.floors.is_empty());
        assert!(engine.state.history.accepted_cursor.is_none());
        let gets = h.counts[dev].gets;
        h.devices[dev].engine.apply_retry();
        h.drive(dev);
        assert_eq!(h.counts[dev].gets, gets + usize::from(!newer));
        if newer {
            let now = h.at();
            h.devices[dev].engine.event(
                now,
                Event::AppUpdated {
                    version: "9.0.0".into(),
                },
            );
            h.drive(dev);
            assert_eq!(h.counts[dev].gets, gets + 1, "the update reopens the head");
        }
        plant(&mut h, 1, None, true, 31);
        refresh(&mut h, dev);
        assert_eq!(h.devices[dev].engine.history_hold(), None);
        assert_eq!(h.saved_state(dev).history.floors[&[1; 16]].counter, 31);
    }
}

#[cfg(feature = "vectors")]
mod production_vectors {
    use super::*;
    use crate::crypto::{derive, secret::ProjectKey};
    use crate::local::Local;
    use serde_json::Value;
    use zeroize::Zeroizing;

    fn from_hex(text: &str) -> Vec<u8> {
        let (pairs, remainder) = text.as_bytes().as_chunks::<2>();
        assert!(remainder.is_empty());
        pairs
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    fn keys(fixture: &Value) -> crate::vault::VaultKeys {
        let vectors: Value =
            serde_json::from_str(include_str!("../../../tests/vectors/derive.json")).unwrap();
        let input = vectors["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["value"] == "nameKey")
            .unwrap()["input"]
            .as_str()
            .unwrap();
        let project = ProjectKey::from_bytes(Zeroizing::new(from_hex(input).try_into().unwrap()));
        crate::vault::VaultKeys {
            rpid: fixture["scope"].as_str().unwrap().to_owned(),
            content: derive::content_key(&project),
            name: derive::name_key(&project),
            blob: derive::blob_key(&project),
            ident: derive::ident_key(&project),
        }
    }

    fn plant_vector(h: &mut Harness, fixture: &Value) -> (Key, Version) {
        let key = Key::parse_remote(fixture["keyString"].as_str().unwrap()).unwrap();
        let version = h
            .remote
            .plant_history(&key, from_hex(fixture["object"].as_str().unwrap()));
        (key, version)
    }

    fn drive_case(cases: &BTreeMap<&str, &Value>, id: &str) {
        let case = cases[id];
        let prior_full = cases["prior-full"];
        let prior_delta = cases["prior-delta"];
        let mut h = Harness::new(true);
        h.remote = remote::mem::MemRemote::hosted_with_epoch();
        h.keys = keys(prior_full);
        let dev = h.add_device(false);
        let context = &case["context"];
        let blob = Key::parse(prior_full["blobKey"].as_str().unwrap()).unwrap();
        let witness = decode_id(prior_full["witnessKey"].as_str().unwrap()).unwrap();
        let lineage = HistoryKey::parse(prior_full["keyString"].as_str().unwrap())
            .unwrap()
            .device()
            .clone();

        if context.get("blobPresent").is_some() || context.get("before").is_some() {
            h.remote.plant_history(&blob, vec![0]);
            if context["blobPresent"] == false {
                assert!(h.remote.server_delete(&blob));
            }
        }

        let mut prior = None;
        if context["before"].is_array() {
            let (full_key, _) = plant_vector(&mut h, prior_full);
            let (delta_key, _) = plant_vector(&mut h, prior_delta);
            h.drive(dev);
            let before = h.saved_state(dev).history;
            assert_eq!(before.floors[&witness].counter, 42, "{id} warm floor");
            assert!(before.accepted_cursor.is_some(), "{id} warm cut");
            assert!(before.heads[&lineage].archive_complete);
            prior = Some(before);
            assert!(h.remote.server_delete(&full_key));
            if id == "latest-head-disappears" {
                assert!(h.remote.server_delete(&delta_key));
            } else {
                let reply = h.devices[dev]
                    .local
                    .exec(&LocalOp::History(HistoryIo::Sweep(BTreeSet::new())))
                    .unwrap();
                assert!(matches!(reply, LocalReply::HistorySwept(true)));
                h.crash(dev);
                for (key, row) in &prior.as_ref().unwrap().segments {
                    let reply = h.devices[dev]
                        .local
                        .exec(&LocalOp::History(HistoryIo::Read {
                            name: row.segment_id(key),
                            size: row.size,
                        }))
                        .unwrap();
                    assert!(matches!(reply, LocalReply::HistoryRead(None)));
                }
            }
        } else if id == "head-regression" {
            let newer =
                HistoryKey::new(lineage.clone(), context["latestHead"].as_u64().unwrap()).unwrap();
            let wire = newer.wire_key();
            let key = Key::parse_remote(&wire).unwrap();
            let mut meta: Value = serde_json::from_str(case["metaText"].as_str().unwrap()).unwrap();
            meta["counter"] = serde_json::json!(newer.counter());
            let sealed = envelope::seal(
                h.keys.content.expose(),
                &Context::new("hist", &h.keys.rpid, &wire),
                &serde_json::to_vec(&meta).unwrap(),
                case["payloadText"].as_str().unwrap().as_bytes(),
            )
            .unwrap();
            h.remote.plant_history(&key, sealed);
            h.drive(dev);
            let before = h.saved_state(dev).history;
            assert_eq!(before.heads[&lineage].evidence.key, newer);
            assert_eq!(before.floors[&witness].counter, 42);
            prior = Some(before);
            assert!(h.remote.server_delete(&key));
        } else if context["parentPresent"] == true {
            assert_eq!(context["parent"], "prior-full");
            plant_vector(&mut h, prior_full);
        }

        let before_gets = h.counts[dev].gets;
        let planted = case["object"].as_str().map(|_| plant_vector(&mut h, case));
        refresh(&mut h, dev);
        let state = h.saved_state(dev);
        let history = &state.history;
        let (counter, archive_complete, hold) = match id {
            "prior-full" => (Some(31), Some(true), None),
            "prior-delta" | "full-keeps-missing-parent" | "equivalent-head-rewrite" => {
                (Some(42), Some(true), None)
            }
            "missing-required-blob" => (Some(42), Some(false), None),
            "contradictory-head-rewrite" | "head-regression" | "latest-head-disappears" => {
                (Some(42), Some(true), Some(HistoryHold::Head))
            }
            "delta-needs-missing-parent" | "malformed-version" => {
                (None, None, Some(HistoryHold::Head))
            }
            "authenticated-newer" => (None, None, Some(HistoryHold::NeedsUpdate)),
            _ => panic!("missing expected outcome for {id}"),
        };
        let expected_floors: BTreeMap<_, _> = counter
            .into_iter()
            .map(|counter| {
                (
                    witness,
                    Stamp {
                        counter,
                        device: lineage.clone(),
                    },
                )
            })
            .collect();
        assert_eq!(history.floors, expected_floors, "{id} floors");
        assert_eq!(h.devices[dev].engine.history_hold(), hold, "{id} hold");
        let head = history.heads.get(&lineage);
        assert_eq!(
            head.map(|head| head.archive_complete),
            archive_complete,
            "{id} archive"
        );
        if hold.is_none() {
            assert!(state.cursor.is_some(), "{id} live cursor");
            assert_eq!(history.accepted_cursor, state.cursor, "{id} accepted cut");
            assert_eq!(
                head.unwrap().version,
                planted.unwrap().1,
                "{id} adopted head"
            );
        } else {
            assert_eq!(
                history.accepted_cursor,
                prior.as_ref().and_then(|old| old.accepted_cursor.clone()),
                "{id} cut retained"
            );
            assert_eq!(
                head,
                prior.as_ref().and_then(|old| old.heads.get(&lineage)),
                "{id} head retained"
            );
        }
        if matches!(
            id,
            "missing-required-blob" | "equivalent-head-rewrite" | "contradictory-head-rewrite"
        ) {
            assert_eq!(
                h.counts[dev].gets - before_gets,
                1,
                "{id} only the head GETs"
            );
            assert_eq!(h.counts[dev].ranges, 0, "{id} archive bytes are not read");
        }
    }

    #[test]
    fn production_history_vectors_execute_every_case() {
        let vectors: Value =
            serde_json::from_str(include_str!("../../../tests/vectors/history.json")).unwrap();
        let rows = vectors["cases"].as_array().unwrap();
        let cases: BTreeMap<_, _> = rows
            .iter()
            .map(|row| (row["id"].as_str().unwrap(), row))
            .collect();
        assert_eq!(cases.len(), rows.len(), "duplicate history.json ID");
        let mut executed = BTreeSet::new();
        for id in [
            "prior-full",
            "prior-delta",
            "full-keeps-missing-parent",
            "delta-needs-missing-parent",
            "missing-required-blob",
            "equivalent-head-rewrite",
            "contradictory-head-rewrite",
            "head-regression",
            "latest-head-disappears",
            "authenticated-newer",
            "malformed-version",
        ] {
            drive_case(&cases, id);
            assert!(executed.insert(id));
        }
        let pending: Vec<_> = cases
            .keys()
            .copied()
            .filter(|id| !executed.contains(id))
            .collect();
        assert!(
            pending.is_empty(),
            "unexecuted history.json case IDs: {pending:?}"
        );
    }
}

#[test]
fn live_only_page_under_a_standing_head_saves_its_cut_before_apply() {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 11);
    h.drive(dev);
    let before = h.saved_state(dev).history;
    assert_eq!(before.heads.len(), 1);
    assert_eq!(before.accepted_cursor, before.walk_cursor);

    let path = "notes/LiveOnly.md";
    let key = h.key_of(path, None);
    let version = h.plant_file(&key, path, None, b"live".to_vec());
    h.ping(dev);
    h.advance(1_200);
    for _ in 0..80 {
        let step = h.poll_step(dev);
        if matches!(&step, Step::Io(Io::Local(LocalOp::Apply(_)))) {
            let state = h.saved_state(dev).history;
            assert_ne!(state.accepted_cursor, before.accepted_cursor);
            assert_eq!(state.accepted_cursor, state.walk_cursor);
            assert_eq!(state.heads, before.heads);
            h.run_staged(dev, step);
            h.drive(dev);
            assert_eq!(h.saved_state(dev).entries[&key].version, version);
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
        let engine = &h.devices[dev].engine;
        if engine.view_ready && engine.stage == Stage::Local {
            assert_ne!(engine.state.history.accepted_cursor, before.accepted_cursor);
            assert_eq!(
                engine.state.history.accepted_cursor,
                engine.state.history.walk_cursor
            );
        }
    }
    panic!("the routine fetch did not apply");
}

fn drive_history_rounds(h: &mut Harness, dev: usize) {
    refresh(h, dev);
    for _ in 0..12 {
        h.drive(dev);
    }
}

fn held_file_stamp(counter: u64) -> Stamp {
    Stamp {
        counter,
        device: device("dbbbbbbb"),
    }
}

fn plant_hold_tomb(h: &mut Harness, key: &Key, path: &str, base: Option<&Entry>) -> Version {
    let tomb = crate::vault::seal_tomb(
        &h.keys,
        key,
        &crate::meta::TombMeta {
            path: path.to_owned(),
            stamp: held_file_stamp(base.map_or(1, |entry| entry.stamp.counter + 1)),
            base: base.map(|entry| entry.stamp.clone()),
            ident: None,
            rule: crate::meta::RULE,
        },
    )
    .unwrap();
    let ok = h.remote.exec(&RemoteOp::Put {
        key: key.clone(),
        cond: base.map_or(Cond::IfNoneMatchAny, |entry| {
            Cond::IfMatch(entry.version.clone())
        }),
        body: tomb,
        epoch: None,
    });
    let Ok(Reply::Stored {
        version: Some(version),
        ..
    }) = ok
    else {
        panic!("fixture tomb must land");
    };
    version
}

fn replace_held_file(
    h: &mut Harness,
    key: &Key,
    path: &str,
    version: Version,
    previous: Stamp,
    bytes: &[u8],
) -> Version {
    let meta = crate::meta::FileMeta {
        path: path.to_owned(),
        stamp: held_file_stamp(previous.counter + 1),
        base: Some(previous),
        size: bytes.len() as u64,
        blake3: B3::of(bytes),
        deflate: false,
        blob: None,
        ident: None,
        rule: crate::meta::RULE,
    };
    let body = crate::vault::seal_file(&h.keys, key, &meta, bytes).unwrap();
    let Ok(Reply::Stored {
        version: Some(version),
        ..
    }) = h.remote.exec(&RemoteOp::Put {
        key: key.clone(),
        cond: Cond::IfMatch(version),
        body,
        epoch: None,
    })
    else {
        panic!("fixture edit must land");
    };
    version
}

#[test]
fn incomplete_head_cut_holds_tomb_apply_and_dependent_sends() {
    let (mut h, dev) = start();
    let removed = "notes/Remove.md";
    let edited = "notes/Edit.md";
    let removed_key = h.key_of(removed, None);
    let edited_key = h.key_of(edited, None);
    h.plant_file(&removed_key, removed, None, b"original".to_vec());
    h.plant_file(&edited_key, edited, None, b"original".to_vec());
    h.drive(dev);
    let before = h.saved_state(dev).entries;
    assert_eq!(before.len(), 2);
    let tomb = plant_hold_tomb(&mut h, &removed_key, removed, Some(&before[&removed_key]));
    plant_authority_hold(&mut h, 2);
    h.write(dev, edited, b"writer's edit".to_vec(), Origin::Kalem);
    h.advance(61_000);
    let puts = h.counts[dev].puts;
    drive_history_rounds(&mut h, dev);
    assert_eq!(
        h.devices[dev].engine.history_hold(),
        Some(HistoryHold::NeedsUpdate)
    );
    assert_eq!(
        h.local_files(dev)[removed],
        b"original",
        "remote tomb Apply is withheld"
    );
    assert_eq!(
        h.saved_state(dev).entries,
        before,
        "the held plan cannot adopt"
    );
    assert_eq!(h.saved_state(dev).pending[&removed_key].version, tomb);
    assert_eq!(h.counts[dev].puts, puts, "dependent sends are withheld");

    plant(&mut h, 3, None, true, 12);
    drive_history_rounds(&mut h, dev);
    assert!(!h.local_files(dev).contains_key(removed));
    assert!(matches!(
        h.saved_state(dev).entries[&removed_key].base,
        Base::Tomb
    ));
    assert_eq!(h.remote_files()[edited], b"writer's edit");
}

fn latest_held_version_has_the_only_apply(entry: bool) {
    let (mut h, dev) = start();
    let path = "notes/TwoVersions.md";
    let key = h.key_of(path, None);
    if entry {
        h.plant_file(&key, path, None, b"base".to_vec());
        h.drive(dev);
    }
    plant_authority_hold(&mut h, 2);
    let first = if entry {
        let base = h.saved_state(dev).entries[&key].clone();
        replace_held_file(&mut h, &key, path, base.version, base.stamp, b"first")
    } else {
        h.plant_file(&key, path, None, b"first".to_vec())
    };
    drive_history_rounds(&mut h, dev);
    let saved = h.saved_state(dev);
    assert!(
        saved
            .entries
            .get(&key)
            .is_none_or(|entry| entry.version != first)
    );
    assert_eq!(saved.pending[&key].version, first);

    let second = replace_held_file(
        &mut h,
        &key,
        path,
        first,
        held_file_stamp(if entry { 2 } else { 1 }),
        b"second",
    );
    drive_history_rounds(&mut h, dev);
    assert_eq!(h.saved_state(dev).pending[&key].version, second);
    assert_eq!(
        h.local_files(dev).get(path).map(Vec::as_slice),
        entry.then_some(b"base".as_slice())
    );

    plant(&mut h, 3, None, true, 12);
    drive_history_rounds(&mut h, dev);
    assert_eq!(h.local_files(dev)[path], b"second");
    let saved = h.saved_state(dev);
    assert_eq!(saved.entries[&key].version, second);
    assert!(!saved.pending.contains_key(&key));
}

#[test]
fn incomplete_head_applies_the_newest_held_version_with_an_entry() {
    latest_held_version_has_the_only_apply(true);
}

#[test]
fn incomplete_head_applies_the_newest_held_version_without_an_entry() {
    latest_held_version_has_the_only_apply(false);
}

#[test]
fn incomplete_head_rereads_owed_bytes_after_a_crash() {
    let (mut h, dev) = start();
    let path = "notes/Crash.md";
    let key = h.key_of(path, None);
    h.drive(dev);
    plant_authority_hold(&mut h, 2);
    let version = h.plant_file(&key, path, None, b"held remote".to_vec());
    drive_history_rounds(&mut h, dev);
    let saved = h.saved_state(dev);
    assert!(!saved.entries.contains_key(&key));
    assert_eq!(saved.pending[&key].version, version);
    let gets = h.counts[dev].gets;
    h.crash(dev);

    plant(&mut h, 3, None, true, 12);
    drive_history_rounds(&mut h, dev);
    assert!(h.counts[dev].gets > gets);
    assert_eq!(h.saved_state(dev).entries[&key].version, version);
    assert_eq!(h.local_files(dev)[path], b"held remote");
}

#[test]
fn incomplete_head_keeps_a_local_delete_due_until_release() {
    let (mut h, dev) = start();
    let path = "notes/LocalDelete.md";
    let key = h.key_of(path, None);
    h.plant_file(&key, path, None, b"base".to_vec());
    h.drive(dev);
    plant_authority_hold(&mut h, 2);
    drive_history_rounds(&mut h, dev);

    h.delete(dev, path, Origin::Kalem);
    h.advance(61_000);
    let puts = h.counts[dev].puts;
    drive_history_rounds(&mut h, dev);
    h.advance(61_000);
    drive_history_rounds(&mut h, dev);
    assert_eq!(h.counts[dev].puts, puts, "the local tomb is withheld");
    assert!(h.remote_files().contains_key(path));

    plant(&mut h, 3, None, true, 12);
    drive_history_rounds(&mut h, dev);
    h.advance(61_000);
    for _ in 0..12 {
        h.drive(dev);
    }
    assert_eq!(h.counts[dev].puts - puts, 1);
    assert!(matches!(h.saved_state(dev).entries[&key].base, Base::Tomb));
    assert!(!h.remote_files().contains_key(path));
}

#[test]
fn incomplete_head_retires_an_entryless_exact_tomb_on_release() {
    let (mut h, dev) = start();
    let path = "notes/EntrylessTomb.md";
    let key = h.key_of(path, None);
    plant(&mut h, 2, Some(1), false, 11);
    let tomb = plant_hold_tomb(&mut h, &key, path, None);
    drive_history_rounds(&mut h, dev);
    let saved = h.saved_state(dev);
    assert!(!saved.pending.contains_key(&key));
    assert_eq!(saved.entries[&key].version, tomb);
    assert!(matches!(saved.entries[&key].base, Base::Tomb));

    plant(&mut h, 3, None, true, 12);
    drive_history_rounds(&mut h, dev);
    let saved = h.saved_state(dev);
    assert!(!saved.pending.contains_key(&key));
    assert_eq!(saved.entries[&key].version, tomb);
    assert!(matches!(saved.entries[&key].base, Base::Tomb));
    assert!(!h.local_files(dev).contains_key(path));
}

#[test]
fn incomplete_head_inventory_change_can_reopen_an_equal_cursor() {
    let (mut h, dev) = start();
    h.drive(dev);
    let (wire, version) = plant(&mut h, 1, None, true, 11);
    let engine = &mut h.devices[dev].engine;
    let cursor = engine.state.history.accepted_cursor.clone().unwrap();
    assert_eq!(engine.state.history.walk_cursor.as_ref(), Some(&cursor));

    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch.feed_cursor = Some(cursor.clone());
    fetch.history_rows.insert(
        wire,
        Some(HistoryRow {
            version,
            hash: [1; 32],
            size: 1,
        }),
    );
    engine.reconcile_history_inventory(Millis::from_u64(0), &fetch);
    assert_eq!(engine.state.history.walk_cursor.as_ref(), Some(&cursor));
    assert_ne!(
        engine.state.history.accepted_cursor,
        engine.state.history.walk_cursor
    );
}

fn covered_head_with_live_gap() -> (Harness, usize, Key) {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 10);
    h.drive(dev);
    let key = h.key_of("notes/Unreadable.md", None);
    h.plant_file(&key, "notes/Unreadable.md", None, b"unreadable".to_vec());
    assert!(h.remote.corrupt_at_rest(&key));
    refresh(&mut h, dev);
    assert_eq!(h.saved_state(dev).history.exact_gaps[&key], GapReason::Held);
    (h, dev, key)
}

#[test]
fn head_coverage_live_gap_allows_apply_adopt_and_send() {
    let (mut h, dev, gap) = covered_head_with_live_gap();
    let apply = "notes/Incoming.md";
    let adopt = "notes/Same.md";
    let send = "notes/Outgoing.md";
    let adopt_key = h.key_of(adopt, None);
    h.write(dev, adopt, b"same".to_vec(), Origin::Kalem);
    h.write(dev, send, b"writer".to_vec(), Origin::Kalem);
    h.plant_file(&adopt_key, adopt, None, b"same".to_vec());
    h.plant_file(&h.key_of(apply, None), apply, None, b"incoming".to_vec());
    h.advance(61_000);
    let lists = h.counts[dev].lists;
    refresh(&mut h, dev);
    let saved = h.saved_state(dev);
    assert_eq!(saved.history.exact_gaps[&gap], GapReason::Held);
    assert_eq!(
        h.local_files(dev).get(apply).map(Vec::as_slice),
        Some(b"incoming".as_slice())
    );
    assert!(saved.entries.contains_key(&adopt_key));
    let sent = h.remote.write_log().last().unwrap();
    assert_eq!(sent.key, h.key_of(send, None));
    let vault::Opened::File(opened) = vault::open(&h.keys, &sent.key, &sent.bytes).unwrap() else {
        panic!("the outgoing file did not land");
    };
    assert_eq!(opened.content.as_slice(), b"writer");
    assert_eq!(h.counts[dev].lists - lists, 1, "one fetch round");
}

#[test]
fn head_coverage_exact_entry_can_replace_corruption_and_clear_a_gap() {
    let (mut h, writer) = start();
    plant(&mut h, 1, None, true, 10);
    let path = "notes/Repair.md";
    let key = h.key_of(path, None);
    let version = h.plant_file(&key, path, None, b"base".to_vec());
    h.drive(writer);
    let reader = h.add_device(false);
    assert!(h.remote.corrupt_at_rest(&key));
    refresh(&mut h, reader);
    assert_eq!(
        h.saved_state(reader).history.exact_gaps[&key],
        GapReason::Held
    );
    assert_eq!(h.saved_state(writer).entries[&key].version, version);

    let other = h.key_of("notes/Other.md", None);
    h.plant_file(&other, "notes/Other.md", None, b"other".to_vec());
    assert!(h.remote.corrupt_at_rest(&other));
    h.write(
        writer,
        path,
        b"repaired by its writer".to_vec(),
        Origin::Kalem,
    );
    h.advance(61_000);
    refresh(&mut h, writer);
    assert_eq!(
        h.saved_state(writer).history.exact_gaps[&other],
        GapReason::Held
    );
    let repair = h.remote.write_log().last().unwrap();
    assert_eq!(repair.key, key);
    assert_eq!(repair.cond, Cond::IfMatch(version));
    refresh(&mut h, reader);
    assert!(!h.saved_state(reader).history.exact_gaps.contains_key(&key));
    assert_eq!(h.local_files(reader)[path], b"repaired by its writer");
}

#[test]
fn head_coverage_live_gap_blocks_cursor_acceptance_across_restart() {
    let (mut h, dev, gap) = covered_head_with_live_gap();
    let accepted = h.saved_state(dev).history.accepted_cursor;
    for path in ["notes/First.md", "notes/Second.md"] {
        h.plant_file(&h.key_of(path, None), path, None, b"live".to_vec());
        refresh(&mut h, dev);
        let history = h.saved_state(dev).history;
        assert_eq!(history.accepted_cursor, accepted);
        assert_ne!(history.walk_cursor, accepted);
        h.crash(dev);
        assert_eq!(
            h.devices[dev].engine.state.history.exact_gaps[&gap],
            GapReason::Held
        );
    }
    refresh(&mut h, dev);
    assert!(!h.devices[dev].engine.history_authority_held());
}

#[test]
fn head_coverage_gap_cannot_mask_an_unreliable_or_unwalked_inventory() {
    let (mut h, dev, _) = covered_head_with_live_gap();
    let (wire, version) = plant(&mut h, 2, None, true, 11);
    let engine = &mut h.devices[dev].engine;
    engine.history_read.needs_feed = true;
    assert_eq!(engine.history_hold(), Some(HistoryHold::LiveEvidence));
    assert!(
        engine.history_authority_held(),
        "the gap masks Inventory in status only"
    );
    engine.history_read.needs_feed = false;
    assert!(
        !engine.history_authority_held(),
        "the covered control can act"
    );
    engine.state.history.rows.insert(
        HistoryKey::parse(wire.as_str()).unwrap(),
        HistoryRow {
            version,
            hash: [1; 32],
            size: 1,
        },
    );
    assert!(
        engine.history_authority_held(),
        "the latest head was not walked"
    );
}

#[test]
fn head_coverage_release_fetch_allows_other_work_with_an_unreadable_owed_body() {
    let (mut h, dev) = start();
    let owed = "notes/Owed.md";
    let key = h.key_of(owed, None);
    plant_authority_hold(&mut h, 2);
    let version = h.plant_file(&key, owed, None, b"owed".to_vec());
    drive_history_rounds(&mut h, dev);
    assert_eq!(h.saved_state(dev).pending[&key].version, version);
    let other = "notes/Other.md";
    let other_key = h.key_of(other, None);
    let other_version = h.plant_file(&other_key, other, None, b"other".to_vec());
    drive_history_rounds(&mut h, dev);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine
        .index
        .remove(&(key.clone(), version.as_str().to_owned()));
    let readable = engine.index[&(other_key.clone(), other_version.as_str().to_owned())].clone();
    let mut fetch = FetchState::new(FetchMode::Changes, false);
    fetch
        .fetched
        .insert(key.clone(), RemoteObject::Unknown { expected: version });
    fetch.fetched.insert(other_key, readable);
    engine.history_read.blocked.clear();
    engine.history_read.needs_update.clear();
    engine.state.history.rows.clear();
    engine.state.history.heads.clear();
    assert!(engine.history_release_needs_fetch());
    engine.fetch = Some(fetch);
    engine.finalise_view(now);
    assert!(!h.devices[dev].engine.history_release_needs_fetch());
    h.drive(dev);
    assert_eq!(h.local_files(dev)[other], b"other");
    assert!(h.devices[dev].engine.key_notices.iter().any(|notice| {
        notice.key.as_ref() == Some(&key) && notice.kind == plan::KeyKind::Deferred
    }));
}

fn held_recognised_file() -> (Harness, usize, Key, Version) {
    let (mut h, dev) = start();
    let path = "manuscript/Recognised.md";
    let ident = "s1scene1";
    let body = scene(ident, "same bytes");
    let key = h.key_of(path, Some(ident));
    h.drive(dev);
    plant_authority_hold(&mut h, 2);
    let version = h.plant_file(&key, path, Ident::parse(ident), body.clone());
    h.write(dev, path, body, Origin::Kalem);
    drive_history_rounds(&mut h, dev);
    assert_eq!(
        h.devices[dev].engine.history_hold(),
        Some(HistoryHold::NeedsUpdate)
    );
    assert_eq!(h.counts[dev].puts, 0);
    (h, dev, key, version)
}

#[test]
fn incomplete_head_recognises_bytes_already_on_disk() {
    let (mut h, dev, key, version) = held_recognised_file();
    let saved = h.saved_state(dev);
    assert_eq!(
        saved.entries.get(&key).map(|entry| &entry.version),
        Some(&version)
    );
    assert!(!saved.pending.contains_key(&key));
    assert_eq!(
        h.local_files(dev)["manuscript/Recognised.md"],
        b"---\nid: s1scene1\n---\nsame bytes\n"
    );
}

fn recognised_delete_after_release(raise_floor: bool) {
    let (mut h, dev, key, version) = held_recognised_file();
    let path = "manuscript/Recognised.md";
    let saved = h.saved_state(dev);
    assert_eq!(
        saved.entries.get(&key).map(|entry| &entry.version),
        Some(&version)
    );
    let stamp = saved.entries[&key].stamp.clone();
    h.delete(dev, path, Origin::Other);
    h.advance(61_000);
    drive_history_rounds(&mut h, dev);
    h.advance(61_000);
    drive_history_rounds(&mut h, dev);
    assert_eq!(h.counts[dev].puts, 0);
    assert!(h.devices[dev].engine.key_notices.iter().any(|notice| {
        notice.key.as_ref() == Some(&key) && notice.kind == plan::KeyKind::HistoryWait
    }));

    if raise_floor {
        plant_archive_witness(
            &mut h,
            3,
            None,
            true,
            stamp.counter + 1,
            1,
            decode_id(key.id()).unwrap(),
        );
    } else {
        plant(&mut h, 3, None, true, 12);
    }
    drive_history_rounds(&mut h, dev);
    h.advance(61_000);
    h.drive(dev);
    assert!(!h.local_files(dev).contains_key(path));
    if raise_floor {
        assert_eq!(h.counts[dev].puts, 0);
        assert_eq!(
            h.remote_files()[path],
            b"---\nid: s1scene1\n---\nsame bytes\n"
        );
        assert!(h.devices[dev].engine.key_notices.iter().any(|notice| {
            notice.key.as_ref() == Some(&key) && notice.kind == plan::KeyKind::OlderCopy
        }));
    } else {
        assert_eq!(h.counts[dev].puts, 1);
        assert!(!h.remote_files().contains_key(path));
        let tomb = h.remote.write_log().last().unwrap();
        assert_eq!(tomb.key, key);
        assert_eq!(tomb.cond, Cond::IfMatch(version));
        let vault::Opened::Tomb(meta) = vault::open(&h.keys, &key, &tomb.bytes).unwrap() else {
            panic!("the writer did not publish a tomb");
        };
        assert_eq!(meta.base, Some(stamp));
    }
}

#[test]
fn incomplete_head_delete_of_a_recognised_file_publishes_after_release() {
    recognised_delete_after_release(false);
}

#[test]
fn incomplete_head_recognised_delete_stays_staged_below_a_revealed_floor() {
    recognised_delete_after_release(true);
}

#[test]
fn incomplete_head_confirms_an_own_write_without_a_get() {
    let (mut h, dev) = start();
    let (op, key, stamp) = stage_epoch_write(&mut h, dev, false);
    let Ok(Reply::Stored {
        version: Some(version),
        ..
    }) = h.remote.exec_proven(&op).result
    else {
        panic!("the write must store");
    };
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    assert!(engine.finish_remote(now, Err(Fault::Lost).into()));
    assert!(engine.resend.is_some());
    engine.abort_round();
    engine.fetch_forced = true;
    let (head, _) = plant(&mut h, 2, Some(1), false, 14);

    let mut reads = Vec::new();
    for _ in 0..90 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Get { key })) = &step {
            reads.push(key.clone());
        }
        if h.run_staged(dev, step).is_some() {
            break;
        }
    }
    assert_eq!(
        h.devices[dev].engine.history_hold(),
        Some(HistoryHold::Head)
    );
    assert_eq!(
        reads,
        [head],
        "a matching row confirms the write without a live GET"
    );
    let saved = h.saved_state(dev);
    assert_eq!(saved.entries[&key].version, version);
    assert_eq!(saved.entries[&key].stamp, stamp);
    assert!(!saved.pending.contains_key(&key));
    assert_eq!(
        h.remote
            .write_log()
            .iter()
            .filter(|row| row.key == key)
            .count(),
        1
    );
}

#[test]
fn provisional_state_is_additive_in_format_one() {
    let fixture = r#"{"adoptedReports":{},"applying":{},"bulkKeep":[],"cursor":null,"device":"devxxxxx","entries":{},"eolForms":{},"format":1,"lamport":0,"lease":0,"opaqueHold":[],"parked":[],"pause":null,"pending":{},"strays":{}}"#;
    let mut state = SyncState::parse(fixture.as_bytes()).unwrap();
    assert!(!state.provisional);
    assert_eq!(state.to_json(), fixture);
    let explicit_false = format!(
        r#"{},"provisional":false}}"#,
        fixture.strip_suffix('}').unwrap()
    );
    assert_eq!(
        SyncState::parse(explicit_false.as_bytes())
            .unwrap()
            .to_json(),
        fixture
    );
    state.provisional = true;
    let encoded = state.to_json();
    assert!(encoded.contains(r#""provisional":true"#));
    assert_eq!(SyncState::parse(encoded.as_bytes()).unwrap(), state);
}

#[test]
fn provisional_history_wait_describes_only_history_authority() {
    let (mut h, dev, _) = covered_head_with_live_gap();
    let (wire, version) = plant(&mut h, 2, None, true, 11);
    let key = HistoryKey::parse(wire.as_str()).unwrap();
    let row = HistoryRow {
        version,
        hash: [1; 32],
        size: 1,
    };
    let engine = &mut h.devices[dev].engine;
    let wait = |engine: &Engine| engine.status(&h.gov).history_wait;
    assert_eq!(wait(engine), None, "covered heads with a live gap");
    engine.history_read.needs_feed = true;
    assert_eq!(wait(engine), Some(HistoryWait::Reading));
    engine.history_read.needs_feed = false;
    engine.state.history.rows.insert(key.clone(), row.clone());
    assert_eq!(wait(engine), Some(HistoryWait::Reading), "unwalked head");
    engine
        .history_read
        .blocked
        .insert(key.device().clone(), BlockedHead::Unreadable);
    assert_eq!(wait(engine), Some(HistoryWait::Damaged));
    engine.history_read.capacity = true;
    assert_eq!(
        wait(engine),
        Some(HistoryWait::Capacity),
        "capacity holds uploads and wins over damaged"
    );
    engine.history_read.blocked.clear();
    assert_eq!(wait(engine), Some(HistoryWait::Capacity));
    engine.history_read.capacity = false;
    engine
        .history_read
        .needs_update
        .insert(key.device().clone(), (key.clone(), row));
    assert_eq!(wait(engine), Some(HistoryWait::NeedsUpdate));
    engine
        .history_read
        .blocked
        .insert(key.device().clone(), BlockedHead::Unreadable);
    assert_eq!(
        wait(engine),
        Some(HistoryWait::NeedsUpdate),
        "update and blocked"
    );

    let (h, dev) = start();
    assert_eq!(h.devices[dev].engine.status(&h.gov).history_wait, None);
    let mut own = Harness::new(false);
    let dev = own.add_device(false);
    own.devices[dev].engine.history_read.capacity = true;
    assert_eq!(own.devices[dev].engine.status(&own.gov).history_wait, None);
}

fn first_download(offer: bool) -> (Harness, usize) {
    let mut h = Harness::new(true);
    h.remote = remote::mem::MemRemote::hosted_with_epoch();
    let dev = h.add_device(true);
    if offer {
        h.devices[dev].engine.offer_guarded_install();
    }
    (h, dev)
}

fn provisional_files(h: &mut Harness) -> BTreeMap<Key, (String, Vec<u8>, Version)> {
    [
        (
            "manuscript/Story.md",
            Some("s1scene1"),
            scene("s1scene1", "story"),
        ),
        ("manuscript/Plain.md", None, b"plain bytes".to_vec()),
        ("notes/Blob.md", None, b"verified blob content".to_vec()),
    ]
    .into_iter()
    .map(|(path, id, body)| {
        let key = h.key_of(path, id);
        let version = if path == "notes/Blob.md" {
            provisional_blob_file(h, path, &body, true)
        } else {
            h.plant_file(&key, path, id.and_then(Ident::parse), body.clone())
        };
        (key, (path.to_owned(), body, version))
    })
    .collect()
}

fn provisional_blob_file(h: &mut Harness, path: &str, body: &[u8], present: bool) -> Version {
    let hash = B3::of(body);
    let id = bid(&h.keys.blob, body);
    let blob = Key::parse(&format!("b/{id}")).unwrap();
    if present {
        let meta = BlobMeta {
            size: body.len() as u64,
            deflate: false,
        };
        let sealed = vault::seal_blob(&h.keys, &blob, &meta, body).unwrap();
        h.remote.plant_history(&blob, sealed.bytes().to_vec());
    }
    let key = h.key_of(path, None);
    let meta = FileMeta {
        path: path.to_owned(),
        stamp: held_file_stamp(10),
        base: None,
        size: body.len() as u64,
        blake3: hash,
        deflate: false,
        blob: Some(BlobRef {
            id,
            size: body.len() as u64,
        }),
        ident: None,
        rule: meta::RULE,
    };
    let sealed = vault::seal_file(&h.keys, &key, &meta, &[]).unwrap();
    h.remote.plant_history(&key, sealed.bytes().to_vec())
}

#[cfg(feature = "vectors")]
fn newer_provisional_head(h: &mut Harness) {
    let (key, _) = plant(h, 1, None, true, 31);
    let Ok(Reply::Object { body, .. }) = h.remote.exec(&RemoteOp::Get { key: key.clone() }) else {
        panic!("expected the fixture head");
    };
    let ctx = Context::new("hist", &h.keys.rpid, key.as_str());
    let opened = envelope::open(body.bytes(), h.keys.content.expose(), &ctx).unwrap();
    let mut meta: serde_json::Value = serde_json::from_slice(&opened.meta).unwrap();
    meta["v"] = serde_json::json!(3);
    let meta = serde_json::to_vec(&meta).unwrap();
    let mut plain = u32::try_from(meta.len()).unwrap().to_be_bytes().to_vec();
    plain.extend_from_slice(&meta);
    plain.extend_from_slice(&opened.payload);
    let sealed = envelope::seal_p(
        h.keys.content.expose(),
        &[93; envelope::PREFIX_LEN],
        &ctx,
        &plain,
    )
    .unwrap();
    h.remote.plant_history(&key, sealed);
}

fn held_download_wait(h: &mut Harness, dev: usize) {
    for _ in 0..16 {
        assert!(
            matches!(h.drive(dev), Step::Wait(_)),
            "no question during History wait"
        );
    }
    assert_eq!(h.counts[dev].puts + h.counts[dev].uploads, 0);
    assert!(h.devices[dev].engine.status(&h.gov).last_settled.is_none());
}

fn pause_at_history_get(h: &mut Harness, dev: usize) -> Millis {
    for _ in 0..100 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op @ RemoteOp::Get { key })) = &step
            && key.as_str().starts_with("h/")
        {
            let now = h.at();
            let until = Millis::from_u64(now.as_u64() + 86_400_000);
            let fault = Err(Fault::Budget {
                scope: BudgetScope::Reads,
                wait: crate::remote::BudgetWait::For(86_400_000),
            });
            h.gov.report_remote(now, op, &fault, &mut || 5);
            h.devices[dev].engine.finish(now, Done::Remote(fault));
            return until;
        }
        if h.run_staged(dev, step).is_some() {
            h.advance(1_200);
        }
    }
    panic!("never reached the History GET");
}

#[test]
fn provisional_install_under_each_history_wait() {
    let (mut control, control_dev) = first_download(false);
    let expected = provisional_files(&mut control);
    control.settle();
    let e4 = control.saved_state(control_dev);
    assert!(!e4.provisional);
    for wait in [
        HistoryWait::Damaged,
        HistoryWait::Reading,
        HistoryWait::Capacity,
        #[cfg(feature = "vectors")]
        HistoryWait::NeedsUpdate,
    ] {
        let (mut h, dev) = first_download(true);
        let files = provisional_files(&mut h);
        match wait {
            HistoryWait::Damaged => {
                plant(&mut h, 2, Some(1), false, 10);
            }
            #[cfg(feature = "vectors")]
            HistoryWait::NeedsUpdate => newer_provisional_head(&mut h),
            #[cfg(not(feature = "vectors"))]
            HistoryWait::NeedsUpdate => unreachable!("future-format sealing requires vectors"),
            HistoryWait::Reading => {
                plant(&mut h, 1, None, true, 10);
                pause_at_history_get(&mut h, dev);
            }
            HistoryWait::Capacity => h.devices[dev].engine.history_read.capacity = true,
        }
        if wait == HistoryWait::Damaged {
            for _ in 0..16 {
                assert!(matches!(h.drive(dev), Step::Wait(_)));
            }
            let saved = h.saved_state(dev);
            for (key, (path, bytes, version)) in &files {
                assert_eq!(h.devices[dev].local.get(path), Some(bytes.as_slice()));
                assert_eq!(&saved.entries[key].version, version);
            }
            let status = h.devices[dev].engine.status(&h.gov);
            assert!(!saved.provisional && !status.provisional);
            assert!(!h.devices[dev].engine.history_authority_held());
            assert_eq!(status.history_wait, Some(HistoryWait::Damaged));
            continue;
        }
        held_download_wait(&mut h, dev);
        let saved = h.saved_state(dev);
        for (key, (path, bytes, version)) in &files {
            assert_eq!(
                h.devices[dev].local.get(path),
                Some(bytes.as_slice()),
                "{wait:?}: {path}"
            );
            assert_eq!(&saved.entries[key].version, version, "{wait:?}: {path}");
            let (control_path, control_bytes, control_version) = &expected[key];
            assert_eq!(control_path, path);
            assert_eq!(control_bytes, bytes);
            assert_eq!(control_version, version);
            assert_eq!(
                h.devices[dev].local.get(path),
                control.devices[control_dev].local.get(path)
            );
        }
        let status = h.devices[dev].engine.status(&h.gov);
        assert!(saved.provisional && status.provisional);
        assert_eq!(status.history_wait, Some(wait));
        assert!(saved.pause.is_none() && saved.first_sync.is_none());
        assert_eq!(saved.entries, e4.entries);
        assert_eq!(saved.opaque_hold, e4.opaque_hold);
        assert_eq!(saved.applying, e4.applying);
    }
}

fn await_provisional_apply(h: &mut Harness, dev: usize) -> crate::local::ApplyBatch {
    for _ in 0..100 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Local(LocalOp::Apply(batch))) = step {
            return batch;
        }
        assert!(
            h.run_staged(dev, step).is_none(),
            "expected a guarded Apply"
        );
    }
    panic!("the guarded Apply did not run");
}

fn reopen_provisional_download(h: &mut Harness, dev: usize) {
    let state = h.saved_state(dev);
    h.devices[dev].first_sync = state.provisional || state.first_sync.is_some();
    h.crash(dev);
}

#[test]
fn provisional_install_saves_receipts_and_recovers_a_partial_apply() {
    use crate::local::{Local, LocalReply};
    let (mut h, dev) = first_download(true);
    let files = provisional_files(&mut h);
    plant_authority_hold(&mut h, 2);
    let mut batch = await_provisional_apply(&mut h, dev);
    let before = h.saved_state(dev);
    assert!(before.provisional);
    assert!(before.entries.is_empty());
    assert_eq!(before.applying.len(), files.len());
    assert_eq!(batch.ops.len(), files.len());
    for (key, (_, _, version)) in &files {
        assert_eq!(&before.applying[key].version, version);
    }
    let ApplyOp::Write { path: missing, .. } = batch.ops.pop().unwrap() else {
        panic!("the batch only creates files");
    };
    let ApplyOp::Write { path: edited, .. } = &batch.ops[0] else {
        panic!("the batch only creates files");
    };
    let edited = edited.clone();
    let edited_key = files
        .iter()
        .find(|(_, (path, _, _))| *path == edited)
        .unwrap()
        .0
        .clone();
    let edit = if edited == "manuscript/Story.md" {
        scene("s1scene1", "writer's edit")
    } else {
        b"writer's edit".to_vec()
    };
    assert!(matches!(
        h.devices[dev].local.exec(&LocalOp::Apply(batch)),
        Ok(LocalReply::Applied(_))
    ));
    h.write(dev, &edited, edit.clone(), Origin::Kalem);
    reopen_provisional_download(&mut h, dev);
    let batch = await_provisional_apply(&mut h, dev);
    assert!(matches!(&batch.ops[..], [ApplyOp::Write { path, .. }] if *path == missing));
    h.run_staged(dev, Step::Io(Io::Local(LocalOp::Apply(batch))));
    held_download_wait(&mut h, dev);
    let saved = h.saved_state(dev);
    assert!(saved.provisional);
    assert!(saved.pause.is_none() && saved.first_sync.is_none());
    assert!(!saved.entries.contains_key(&edited_key));
    assert_eq!(saved.pending[&edited_key].version, files[&edited_key].2);
    for (key, (path, bytes, version)) in files {
        if key == edited_key {
            assert_eq!(h.devices[dev].local.get(&path), Some(edit.as_slice()));
        } else {
            assert_eq!(h.devices[dev].local.get(&path), Some(bytes.as_slice()));
            assert_eq!(saved.entries[&key].version, version);
        }
    }
}

#[test]
fn provisional_install_skips_below_floor_and_unverified_blob_files() {
    let (mut h, dev) = first_download(true);
    let path = "notes/Below.md";
    let below = h.key_of(path, None);
    plant_archive_witness(&mut h, 1, None, true, 12, 1, decode_id(below.id()).unwrap());
    plant_newer_head_for(&mut h, device("dccccccc"), 1);
    held_download_wait(&mut h, dev);
    assert_eq!(
        h.saved_state(dev).history.floors[&decode_id(below.id()).unwrap()].counter,
        12
    );
    assert_eq!(
        h.devices[dev].engine.status(&h.gov).history_wait,
        Some(HistoryWait::NeedsUpdate)
    );
    let version = store_test_file(
        &mut h,
        &below,
        path,
        Cond::IfNoneMatchAny,
        held_file_stamp(11),
        None,
        b"below",
    );
    let bad = "notes/Corrupt.md";
    provisional_blob_file(&mut h, bad, b"corrupt body", true);
    let blob = Key::parse(&format!("b/{}", bid(&h.keys.blob, b"corrupt body"))).unwrap();
    assert!(h.remote.corrupt_at_rest(&blob));
    let missing = "notes/Missing.md";
    provisional_blob_file(&mut h, missing, b"missing body", false);
    let good = "notes/Free.md";
    h.plant_file(&h.key_of(good, None), good, None, b"free".to_vec());
    drive_history_rounds(&mut h, dev);
    held_download_wait(&mut h, dev);
    assert_eq!(
        h.local_files(dev).get(good).map(Vec::as_slice),
        Some(b"free".as_slice())
    );
    for path in [path, bad, missing] {
        assert!(!h.local_files(dev).contains_key(path), "{path}");
        assert!(
            !h.saved_state(dev)
                .entries
                .contains_key(&h.key_of(path, None)),
            "{path}"
        );
    }
    assert_eq!(h.saved_state(dev).pending[&below].version, version);
}

#[test]
fn provisional_install_preserves_occupied_paths_and_new_writer_files() {
    let (mut h, dev) = first_download(true);
    let occupied = "manuscript/Story.md";
    let occupied_key = h.key_of(occupied, Some("s1scene1"));
    let new_path = "notes/Writer.md";
    let edit = scene("s1scene1", "writer's bytes");
    let files = provisional_files(&mut h);
    plant_authority_hold(&mut h, 2);
    h.write(dev, occupied, edit.clone(), Origin::Kalem);
    h.write(dev, new_path, b"new local file".to_vec(), Origin::Kalem);
    held_download_wait(&mut h, dev);
    let state = h.saved_state(dev);
    assert!(state.provisional);
    assert!(state.pause.is_none() && state.first_sync.is_none());
    assert_eq!(state.entries.len(), files.len() - 1);
    assert!(!state.entries.contains_key(&occupied_key));
    assert_eq!(state.pending[&occupied_key].version, files[&occupied_key].2);
    assert_eq!(h.devices[dev].local.get(occupied), Some(edit.as_slice()));
    assert_eq!(
        h.devices[dev].local.get(new_path),
        Some(b"new local file".as_slice())
    );
    for (key, (path, bytes, version)) in files {
        if key != occupied_key {
            assert_eq!(h.devices[dev].local.get(&path), Some(bytes.as_slice()));
            assert_eq!(state.entries[&key].version, version);
        }
    }
}

#[test]
fn provisional_install_requires_an_offer_and_no_standing_pause() {
    for (offer, pause) in [
        (false, None),
        (true, Some(Pause::DifferentBook)),
        (true, Some(Pause::BulkDelete { keys: vec![] })),
    ] {
        let (mut h, dev) = first_download(offer);
        provisional_files(&mut h);
        plant_authority_hold(&mut h, 2);
        h.devices[dev].engine.state.pause = pause.clone();
        held_download_wait(&mut h, dev);
        assert!(h.local_files(dev).is_empty());
        let state = h.devices[dev].engine.state();
        assert!(!state.provisional && state.entries.is_empty());
        assert_eq!(state.pause, pause);
    }
}

#[test]
fn provisional_install_checks_a_floor_raised_between_plan_and_apply() {
    let (mut h, dev) = first_download(true);
    plant_authority_hold(&mut h, 2);
    let path = "notes/Floor.md";
    let key = h.key_of(path, None);
    let version = store_test_file(
        &mut h,
        &key,
        path,
        Cond::IfNoneMatchAny,
        held_file_stamp(11),
        None,
        b"below",
    );
    for _ in 0..100 {
        let step = h.poll_step(dev);
        if matches!(step, Step::Persist { .. }) && h.devices[dev].engine.sub == ExecSub::Apply {
            assert!(h.run_staged(dev, step).is_none());
            h.devices[dev]
                .engine
                .observe_live(&key, &held_file_stamp(12), false);
            held_download_wait(&mut h, dev);
            assert!(!h.local_files(dev).contains_key(path));
            let saved = h.saved_state(dev);
            assert!(!saved.entries.contains_key(&key));
            assert_eq!(saved.pending[&key].version, version);
            return;
        }
        assert!(
            h.run_staged(dev, step).is_none(),
            "expected pre-Apply persist"
        );
    }
    panic!("no pre-Apply save");
}

#[test]
fn provisional_completion_only_applies_a_staged_descendant_allowed_by_the_cut() {
    for floor in [11, 12] {
        let (mut h, dev) = first_download(true);
        let path = "notes/Descendant.md";
        let key = h.key_of(path, None);
        let base = store_test_file(
            &mut h,
            &key,
            path,
            Cond::IfNoneMatchAny,
            held_file_stamp(10),
            None,
            b"ten",
        );
        plant_authority_hold(&mut h, 2);
        held_download_wait(&mut h, dev);
        assert_eq!(h.saved_state(dev).entries[&key].version, base);
        let staged = replace_held_file(
            &mut h,
            &key,
            path,
            base.clone(),
            held_file_stamp(10),
            b"eleven",
        );
        let fresh = "notes/New remote.md";
        let fresh_key = h.key_of(fresh, None);
        let fresh_version = h.plant_file(&fresh_key, fresh, None, b"new remote file".to_vec());
        drive_history_rounds(&mut h, dev);
        held_download_wait(&mut h, dev);
        let saved = h.saved_state(dev);
        assert!(saved.provisional);
        assert_eq!(saved.entries[&key].version, base);
        assert_eq!(saved.pending[&key].version, staged);
        assert_eq!(h.devices[dev].local.get(path), Some(b"ten".as_slice()));
        assert_eq!(saved.entries[&fresh_key].version, fresh_version);
        assert_eq!(
            h.devices[dev].local.get(fresh),
            Some(b"new remote file".as_slice())
        );
        plant_archive_witness(
            &mut h,
            3,
            None,
            true,
            floor,
            1,
            decode_id(key.id()).unwrap(),
        );
        drive_history_rounds(&mut h, dev);
        let saved = h.saved_state(dev);
        assert_eq!(
            saved.history.floors[&decode_id(key.id()).unwrap()].counter,
            floor
        );
        let (bytes, version) = if floor == 11 {
            (b"eleven".as_slice(), staged)
        } else {
            (b"ten".as_slice(), base)
        };
        assert_eq!(h.devices[dev].local.get(path), Some(bytes));
        assert_eq!(saved.entries[&key].version, version);
        assert_eq!(h.counts[dev].puts, 0);
        assert!(!saved.provisional);
    }
}

#[test]
fn provisional_completion_applies_a_remote_tomb_only_after_release() {
    let (mut h, dev) = first_download(true);
    let path = "notes/Removed.md";
    let key = h.key_of(path, None);
    h.plant_file(&key, path, None, b"base".to_vec());
    plant_authority_hold(&mut h, 2);
    held_download_wait(&mut h, dev);
    let before = h.saved_state(dev).entries[&key].clone();
    let tomb = plant_hold_tomb(&mut h, &key, path, Some(&before));
    drive_history_rounds(&mut h, dev);
    held_download_wait(&mut h, dev);
    assert_eq!(h.devices[dev].local.get(path), Some(b"base".as_slice()));
    assert_eq!(h.saved_state(dev).entries[&key], before);
    assert_eq!(h.saved_state(dev).pending[&key].version, tomb);
    plant(&mut h, 3, None, true, 12);
    drive_history_rounds(&mut h, dev);
    assert!(h.devices[dev].local.get(path).is_none());
    assert_eq!(h.saved_state(dev).entries[&key].version, tomb);
    assert_eq!(h.saved_state(dev).entries[&key].base, Base::Tomb);
    assert!(!h.saved_state(dev).provisional);
}

#[test]
fn provisional_completion_publishes_restarted_writer_changes_after_history() {
    for budget in [false, true] {
        let (mut h, dev) = first_download(true);
        let edit = "notes/Edited.md";
        let new = "notes/Created.md";
        let delete = "notes/Deleted.md";
        let edit_key = h.key_of(edit, None);
        let new_key = h.key_of(new, None);
        let delete_key = h.key_of(delete, None);
        h.plant_file(&edit_key, edit, None, b"old text".to_vec());
        h.plant_file(&delete_key, delete, None, b"delete this".to_vec());
        if budget {
            plant(&mut h, 1, None, true, 12);
        } else {
            plant_authority_hold(&mut h, 2);
        }
        let budget_until = budget.then(|| pause_at_history_get(&mut h, dev));
        held_download_wait(&mut h, dev);
        let old = h.saved_state(dev);
        assert!(old.provisional);
        h.write(dev, edit, b"writer edit".to_vec(), Origin::Kalem);
        h.write(dev, new, b"writer new".to_vec(), Origin::Kalem);
        h.delete(dev, delete, Origin::Other);
        h.advance(61_000);
        reopen_provisional_download(&mut h, dev);
        held_download_wait(&mut h, dev);
        assert!(h.saved_state(dev).provisional);
        assert_eq!(
            h.devices[dev].local.get(edit),
            Some(b"writer edit".as_slice())
        );
        assert_eq!(
            h.devices[dev].local.get(new),
            Some(b"writer new".as_slice())
        );
        assert!(h.devices[dev].local.get(delete).is_none());

        let writes = h.remote.write_log().len();
        if let Some(until) = budget_until {
            h.advance(until.as_u64() - h.at().as_u64() + 1);
        } else {
            plant(&mut h, 3, None, true, 12);
        }
        drive_history_rounds(&mut h, dev);
        h.advance(61_000);
        drive_history_rounds(&mut h, dev);
        for (key, cond, text) in [
            (
                &edit_key,
                Cond::IfMatch(old.entries[&edit_key].version.clone()),
                Some(b"writer edit".as_slice()),
            ),
            (
                &new_key,
                Cond::IfNoneMatchAny,
                Some(b"writer new".as_slice()),
            ),
            (
                &delete_key,
                Cond::IfMatch(old.entries[&delete_key].version.clone()),
                None,
            ),
        ] {
            let sent: Vec<_> = h.remote.write_log()[writes..]
                .iter()
                .filter(|request| &request.key == key)
                .collect();
            assert_eq!(sent.len(), 1, "a single write for {key:?}, budget={budget}");
            assert_eq!(sent[0].cond, cond);
            match vault::open(&h.keys, key, &sent[0].bytes).unwrap() {
                vault::Opened::File(file) => {
                    assert_eq!(Some(file.content.as_slice()), text);
                    if key == &edit_key {
                        assert_eq!(file.meta.base.as_ref(), Some(&old.entries[key].stamp));
                    }
                }
                vault::Opened::Tomb(meta) => {
                    assert!(text.is_none());
                    assert_eq!(meta.base.as_ref(), Some(&old.entries[key].stamp));
                }
            }
        }
        assert!(h.devices[dev].engine.status(&h.gov).last_settled.is_some());
        assert!(!h.saved_state(dev).provisional);
        assert!(!String::from_utf8_lossy(&h.saved[dev].0).contains(r#""provisional""#));
    }
}

#[test]
fn provisional_completion_uses_the_first_sync_question_for_an_occupied_path() {
    let (mut h, dev) = first_download(true);
    let path = "manuscript/Story.md";
    let writer = scene("s1scene1", "writer's bytes");
    provisional_files(&mut h);
    plant_authority_hold(&mut h, 2);
    h.write(dev, path, writer.clone(), Origin::Kalem);
    held_download_wait(&mut h, dev);
    plant(&mut h, 3, None, true, 12);
    h.ping(dev);
    h.advance(1_200);
    let mut asked = false;
    for _ in 0..20 {
        if let Step::Ask(Ask::FirstSync { n }) = h.drive(dev) {
            assert_eq!(n, 1);
            asked = true;
            break;
        }
    }
    assert!(asked);
    assert_eq!(h.devices[dev].local.get(path), Some(writer.as_slice()));
    assert!(h.saved_state(dev).provisional);
    h.answer(dev, AskId::FirstSync, Choice::KeepBoth);
    drive_history_rounds(&mut h, dev);
    assert_eq!(
        h.devices[dev].local.get(path),
        Some(scene("s1scene1", "story").as_slice())
    );
    assert!(h.conflict_copies(dev).contains(&writer));
    assert!(!h.saved_state(dev).provisional);
}

#[test]
fn provisional_completion_does_not_offer_an_install_during_a_second_hold() {
    let (mut h, dev) = first_download(true);
    provisional_files(&mut h);
    plant_authority_hold(&mut h, 2);
    held_download_wait(&mut h, dev);
    plant(&mut h, 3, None, true, 12);
    drive_history_rounds(&mut h, dev);
    assert!(h.devices[dev].engine.first_done);
    assert!(!h.saved_state(dev).provisional);
    plant_authority_hold(&mut h, 5);
    let path = "notes/Uninstalled.md";
    let key = h.key_of(path, None);
    let version = h.plant_file(&key, path, None, b"wait".to_vec());
    drive_history_rounds(&mut h, dev);
    assert_eq!(
        h.devices[dev].engine.status(&h.gov).history_wait,
        Some(HistoryWait::NeedsUpdate)
    );
    assert!(h.devices[dev].local.get(path).is_none());
    let saved = h.saved_state(dev);
    assert!(!saved.provisional);
    assert!(!saved.entries.contains_key(&key));
    assert_eq!(saved.pending[&key].version, version);
    assert_eq!(h.counts[dev].puts, 0);
}

#[test]
fn late_part_reply_cannot_advance_or_retag_a_multipart_upload() {
    use crate::engine::harness::big_body;
    use crate::engine::{AbortThen, Io};
    use crate::model::ProofEpoch;
    use crate::remote::mem::MemRemote;
    use crate::remote::{RemoteResult, Reply};

    for blob in [false, true] {
        for case in ["wrong number", "aborting", "old epoch"] {
            let mut h = Harness::new(true);
            h.remote = MemRemote::hosted_with_epoch();
            h.remote.set_single_put_max(400);
            h.remote.set_part_size(100);
            let dev = h.add_device(true);
            if blob {
                h.devices[dev].engine.cfg.blob_threshold = 1;
            }
            h.write(
                dev,
                "manuscript/a.md",
                big_body(0, "s1scene1", 500),
                Origin::Kalem,
            );
            let (upload_id, n) = (0..100)
                .find_map(|_| {
                    let step = h.poll_step(dev);
                    if let Step::Io(Io::Remote(RemoteOp::UploadPart { upload, n, .. })) = step {
                        assert_eq!(
                            h.devices[dev]
                                .engine
                                .sending
                                .as_ref()
                                .unwrap()
                                .sealed_is_blob,
                            blob
                        );
                        return Some((upload, n));
                    }
                    assert!(h.run_staged(dev, step).is_none());
                    None
                })
                .expect("the first part is outstanding");
            if case == "aborting" {
                let engine = &mut h.devices[dev].engine;
                engine.outstanding = None;
                engine
                    .sending
                    .as_mut()
                    .unwrap()
                    .upload
                    .as_mut()
                    .unwrap()
                    .aborting = Some(AbortThen::Park);
                assert!(matches!(
                    h.poll_step(dev),
                    Step::Io(Io::Remote(RemoteOp::UploadAbort { .. }))
                ));
            }
            let now = h.at();
            let engine = &mut h.devices[dev].engine;
            let proved = engine.proof_epoch.clone();
            assert!(proved.is_some());
            let cursor = engine.state.cursor.clone();
            let stale = case == "old epoch";
            let response = RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch: if stale {
                    ProofEpoch::parse("old-part-epoch")
                } else {
                    proved.clone()
                },
                result: Ok(Reply::PartStored {
                    n: if case == "wrong number" { n + 1 } else { n },
                }),
                budget_key: None,
            };
            assert_eq!(engine.finish_remote(now, response), !stale);
            assert!(engine.state.entries.is_empty());
            assert_eq!(engine.state.cursor, cursor);
            let live = engine.sending.as_ref().unwrap();
            let upload = live.upload.as_ref().unwrap();
            assert_eq!(live.epoch, proved);
            assert_eq!(upload.id.as_deref(), Some(upload_id.as_str()));
            assert_eq!(upload.next, n);
            assert_eq!(upload.aborting.is_some(), case == "aborting");
            if stale {
                assert!(engine.epoch_held);
                assert_eq!(engine.stale_upload.as_deref(), Some(upload_id.as_str()));
                assert!(matches!(
                    h.poll_step(dev),
                    Step::Io(Io::Remote(RemoteOp::UploadAbort { upload })) if upload == upload_id
                ));
                assert!(
                    !h.devices[dev]
                        .engine
                        .finish_remote(now, Ok(Reply::Aborted).into())
                );
                assert!(matches!(h.poll_step(dev), Step::Wait(None)));
            }
        }
    }
}

fn plant_remote_file_with_stamp(
    h: &mut Harness,
    path: &str,
    stamp_counter: u64,
    stamp_dev: &str,
    base: Option<Stamp>,
    bytes: &[u8],
) -> (Key, Version) {
    let key = h.key_of(path, None);
    let meta = FileMeta {
        path: path.to_owned(),
        stamp: Stamp {
            counter: stamp_counter,
            device: device(stamp_dev),
        },
        base,
        size: bytes.len() as u64,
        blake3: B3::of(bytes),
        deflate: false,
        blob: None,
        ident: None,
        rule: meta::RULE,
    };
    let sealed = crate::vault::seal_file(&h.keys, &key, &meta, bytes).unwrap();
    let version = h.remote.plant_history(&key, sealed.bytes().to_vec());
    (key, version)
}

fn run_concealed_12(skip_witness_join: bool) -> (Result<(), &'static str>, Option<Vec<u8>>) {
    let (mut h, dev) = start();
    let path = "notes/Concealed.md";
    let (key, _) = plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"v10");
    h.drive(dev);
    assert_eq!(h.devices[dev].local.get(path), Some(b"v10".as_slice()));

    let id = decode_id(key.id()).unwrap();
    h.devices[dev].engine.mutant_skip_head_floor_join = skip_witness_join;
    let _ = plant_archive_witness(&mut h, 1, None, true, 12, 1, id);
    refresh(&mut h, dev);

    let _ = plant_remote_file_with_stamp(
        &mut h,
        path,
        11,
        "dbbbbbbb",
        Some(Stamp {
            counter: 10,
            device: device("dbbbbbbb"),
        }),
        b"concealed-11",
    );
    refresh(&mut h, dev);

    let state = h.saved_state(dev);
    let local_bytes = h.devices[dev].local.get(path).map(<[u8]>::to_vec);
    let floor_ok = state
        .history
        .floors
        .get(&id)
        .is_some_and(|s| s.counter >= 12);
    let bytes_ok = local_bytes.as_deref() == Some(b"v10".as_slice());
    let entry_ok = state
        .entries
        .get(&key)
        .is_some_and(|entry| entry.stamp.counter == 10);
    let res = if !floor_ok || !bytes_ok || !entry_ok {
        Err("floor-concealed-12")
    } else {
        Ok(())
    };
    (res, local_bytes)
}

#[test]
fn c5_step3_1_concealed_12_mutant_fails_at_floor_check() {
    let (normal, normal_bytes) = run_concealed_12(false);
    assert_eq!(normal, Ok(()));
    assert_eq!(normal_bytes.as_deref(), Some(b"v10".as_slice()));

    let (mutant, mutant_bytes) = run_concealed_12(true);
    assert_eq!(mutant, Err("floor-concealed-12"));
    assert_eq!(mutant_bytes.as_deref(), Some(b"concealed-11".as_slice()));
}

fn run_warm_rollback(drop_floors_on_reload: bool) -> (Result<(), &'static str>, Option<Vec<u8>>) {
    let (mut h, dev) = start();
    let path = "notes/WarmRollback.md";
    let (key, _) = plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"v10");
    h.drive(dev);
    assert_eq!(h.devices[dev].local.get(path), Some(b"v10".as_slice()));

    let id = decode_id(key.id()).unwrap();
    h.devices[dev].local.set_locked(path, true);
    let _ = plant_remote_file_with_stamp(
        &mut h,
        path,
        12,
        "dbbbbbbb",
        Some(Stamp {
            counter: 10,
            device: device("dbbbbbbb"),
        }),
        b"v12",
    );
    refresh(&mut h, dev);
    assert_eq!(h.saved_state(dev).history.floors[&id].counter, 12);
    assert_eq!(h.devices[dev].local.get(path), Some(b"v10".as_slice()));
    h.devices[dev].local.set_locked(path, false);

    if drop_floors_on_reload {
        h.crash_dropping_saved_floors(dev);
    } else {
        h.crash(dev);
    }

    let _ = plant_remote_file_with_stamp(
        &mut h,
        path,
        11,
        "dbbbbbbb",
        Some(Stamp {
            counter: 10,
            device: device("dbbbbbbb"),
        }),
        b"rolled-back-11",
    );
    h.remote.expire_cursors();
    h.remote.bump_proof_epoch();
    refresh(&mut h, dev);
    h.hint(dev, Hint::Retry);
    h.drive(dev);
    refresh(&mut h, dev);

    let state = h.saved_state(dev);
    let local_bytes = h.devices[dev].local.get(path).map(<[u8]>::to_vec);
    let floor_ok = state
        .history
        .floors
        .get(&id)
        .is_some_and(|s| s.counter >= 12);
    let bytes_ok = local_bytes.as_deref() == Some(b"v10".as_slice());
    let entry_ok = state
        .entries
        .get(&key)
        .is_some_and(|entry| entry.stamp.counter == 10);
    let res = if !floor_ok || !bytes_ok || !entry_ok {
        Err("floor-warm-rollback")
    } else {
        Ok(())
    };
    (res, local_bytes)
}

#[test]
fn c5_step3_2_warm_rollback_mutant_fails_at_floor_check() {
    let (normal, normal_bytes) = run_warm_rollback(false);
    assert_eq!(normal, Ok(()));
    assert_eq!(normal_bytes.as_deref(), Some(b"v10".as_slice()));

    let (mutant, mutant_bytes) = run_warm_rollback(true);
    assert_eq!(mutant, Err("floor-warm-rollback"));
    assert_eq!(mutant_bytes.as_deref(), Some(b"rolled-back-11".as_slice()));
}

#[test]
fn c5_step3_3_cold_rollback_installs_and_claims_nothing() {
    let mut h = Harness::new(true);
    h.remote = remote::mem::MemRemote::hosted_with_epoch();
    let path = "notes/ColdRollback.md";
    let (key, _) =
        plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"rolled-back-10");
    let dev = h.add_device(true);
    h.drive(dev);

    let state = h.saved_state(dev);
    let status = h.devices[dev].engine.status(&h.gov);
    assert_eq!(
        h.devices[dev].local.get(path),
        Some(b"rolled-back-10".as_slice())
    );
    assert_eq!(state.entries[&key].stamp.counter, 10);
    let id = decode_id(key.id()).unwrap();
    assert_eq!(state.history.floors[&id].counter, 10);
    assert!(status.history_hold.is_none());
    assert!(status.history_wait.is_none());
    assert!(status.key_notices.is_empty());
}

#[test]
fn c5_step3_4_large_live_only_and_ignored_file_witnesses_keep_floors() {
    let (mut h, dev) = start();
    let large_key = h.key_of("notes/LargeLiveOnly.md", None);
    let ignored_key = h.key_of(".kalem/ignored-scratch.tmp", None);
    let large_id = decode_id(large_key.id()).unwrap();
    let ignored_id = decode_id(ignored_key.id()).unwrap();

    let hkey = HistoryKey::new(device("dbbbbbbb"), 1).unwrap();
    let meta = ManifestMeta {
        key: hkey.clone(),
        time: 1,
        reason: "snapshot".into(),
        title: None,
        parent: None,
        full: true,
        deflate: false,
        tx_id: [1u8; 16],
        pub_id: None,
    };
    let payload = ManifestPayload {
        files: BTreeMap::new(),
        removed: BTreeSet::new(),
        observations: BTreeMap::from([
            (
                large_id,
                Stamp {
                    counter: 25,
                    device: device("dbbbbbbb"),
                },
            ),
            (
                ignored_id,
                Stamp {
                    counter: 30,
                    device: device("dbbbbbbb"),
                },
            ),
        ]),
        coverage: Coverage {
            file_max: 5_000_000,
            omitted: BTreeMap::from([
                (
                    "notes/LargeLiveOnly.md".into(),
                    crate::hist::Omission::TooLarge,
                ),
                (
                    ".kalem/ignored-scratch.tmp".into(),
                    crate::hist::Omission::Excluded,
                ),
            ]),
            unknown: BTreeSet::new(),
        },
    };
    let wire = hkey.wire_key();
    let sealed = envelope::seal(
        h.keys.content.expose(),
        &Context::new("hist", &h.keys.rpid, &wire),
        &meta.canonical_json(),
        &payload.canonical_json(),
    )
    .unwrap();
    h.remote
        .plant_history(&Key::parse_remote(&wire).unwrap(), sealed);

    h.drive(dev);
    let before = h.saved_state(dev);
    assert_eq!(before.history.floors[&large_id].counter, 25);
    assert_eq!(before.history.floors[&ignored_id].counter, 30);

    h.crash(dev);
    h.drive(dev);
    let after = h.saved_state(dev);
    assert_eq!(after.history.floors[&large_id].counter, 25);
    assert_eq!(after.history.floors[&ignored_id].counter, 30);
}

#[test]
fn c5_step3_5_archive_only_path_never_asks_notices_or_raises_floor() {
    let (mut h, dev) = start();
    let hkey = HistoryKey::new(device("dbbbbbbb"), 1).unwrap();
    let meta = ManifestMeta {
        key: hkey.clone(),
        time: 1,
        reason: "snapshot".into(),
        title: None,
        parent: None,
        full: true,
        deflate: false,
        tx_id: [1u8; 16],
        pub_id: None,
    };
    let payload = ManifestPayload {
        files: BTreeMap::from([(
            "archive/OnlyInHistory.md".into(),
            ArchiveRow {
                blob: Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap(),
                size: 128,
                live_key: None,
                ident: None,
            },
        )]),
        removed: BTreeSet::new(),
        observations: BTreeMap::new(),
        coverage: Coverage {
            file_max: 5_000_000,
            omitted: BTreeMap::new(),
            unknown: BTreeSet::new(),
        },
    };
    let wire = hkey.wire_key();
    let sealed = envelope::seal(
        h.keys.content.expose(),
        &Context::new("hist", &h.keys.rpid, &wire),
        &meta.canonical_json(),
        &payload.canonical_json(),
    )
    .unwrap();
    h.remote
        .plant_history(&Key::parse_remote(&wire).unwrap(), sealed);

    let step = h.drive(dev);
    assert!(
        matches!(step, Step::Wait(_)),
        "archive-only path must not ask"
    );
    let status = h.devices[dev].engine.status(&h.gov);
    assert!(status.key_notices.is_empty(), "{:?}", status.key_notices);
    assert!(status.notices.is_empty(), "{:?}", status.notices);
    assert!(status.history_hold.is_none());
    assert!(status.history_wait.is_none());
    assert!(h.saved_state(dev).history.floors.is_empty());
    assert!(
        h.devices[dev]
            .local
            .get("archive/OnlyInHistory.md")
            .is_none()
    );
}

#[test]
fn c5_step3_6_witness_near_int_max_keeps_floor_and_next_stamp_advances() {
    let near_max = crate::strict::INT_MAX - 10;
    let (mut h, dev) = start();
    let witnessed_key = h.key_of("notes/WitnessedNearMax.md", None);
    let witnessed_id = decode_id(witnessed_key.id()).unwrap();
    let _ = plant_archive_witness(&mut h, 1, None, true, near_max, 1, witnessed_id);
    h.drive(dev);

    let state = h.saved_state(dev);
    assert_eq!(state.history.floors[&witnessed_id].counter, near_max);
    assert!(state.lamport >= near_max);

    let next_path = "notes/AfterNearMax.md";
    let next_key = h.key_of(next_path, None);
    h.write(dev, next_path, b"next write".to_vec(), Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    h.advance(61_000);
    h.drive(dev);

    let Ok(Reply::Object { body, .. }) = h.remote.exec(&RemoteOp::Get {
        key: next_key.clone(),
    }) else {
        panic!("expected newly pushed object on remote");
    };
    let Ok(Opened::File(file)) = crate::vault::open(&h.keys, &next_key, body.bytes()) else {
        panic!("expected opened file");
    };
    assert_eq!(file.meta.stamp.counter, crate::strict::INT_MAX - 9);

    h.crash(dev);
    h.drive(dev);
    assert_eq!(
        h.saved_state(dev).history.floors[&witnessed_id].counter,
        near_max
    );
}

fn plant_sealed_archive_blob(h: &mut Harness, body: &[u8]) -> Key {
    let id = bid(&h.keys.blob, body);
    let key = Key::parse(&format!("b/{id}")).unwrap();
    let meta = BlobMeta {
        size: body.len() as u64,
        deflate: false,
    };
    let sealed = crate::vault::seal_blob(&h.keys, &key, &meta, body).unwrap();
    h.remote.plant_history(&key, sealed.bytes().to_vec());
    key
}

fn plant_custom_manifest(
    h: &mut Harness,
    dev_id: &str,
    counter: u64,
    parent: Option<u64>,
    full: bool,
    files: BTreeMap<String, ArchiveRow>,
    observations: BTreeMap<[u8; 16], Stamp>,
) -> (Key, Version) {
    let hkey = HistoryKey::new(device(dev_id), counter).unwrap();
    let meta = ManifestMeta {
        key: hkey.clone(),
        time: counter,
        reason: "snapshot".into(),
        title: None,
        parent,
        full,
        deflate: false,
        tx_id: [counter as u8; 16],
        pub_id: None,
    };
    let payload = ManifestPayload {
        files,
        removed: BTreeSet::new(),
        observations,
        coverage: Coverage {
            file_max: 5_000_000,
            omitted: BTreeMap::new(),
            unknown: BTreeSet::new(),
        },
    };
    let wire = hkey.wire_key();
    let sealed = envelope::seal(
        h.keys.content.expose(),
        &Context::new("hist", &h.keys.rpid, &wire),
        &meta.canonical_json(),
        &payload.canonical_json(),
    )
    .unwrap();
    let key = Key::parse_remote(&wire).unwrap();
    let version = h.remote.plant_history(&key, sealed);
    (key, version)
}

fn assert_floors_monotonic(before: &BTreeMap<[u8; 16], Stamp>, after: &BTreeMap<[u8; 16], Stamp>) {
    for (id, floor) in before {
        let now = after.get(id).expect("retained floor must never disappear");
        assert!(
            now >= floor,
            "floor lowered for {id:?}: before={floor:?}, after={now:?}"
        );
    }
}

fn assert_live_pointers_read_back(h: &mut Harness, expected: &[(&Key, &[u8])]) {
    for (key, bytes) in expected {
        let Ok(Reply::Object { body, .. }) = h.remote.exec(&RemoteOp::Get {
            key: (*key).clone(),
        }) else {
            panic!("surviving live pointer {key:?} must be readable");
        };
        let Ok(Opened::File(file)) = crate::vault::open(&h.keys, key, body.bytes()) else {
            panic!("surviving live pointer {key:?} must open");
        };
        assert_eq!(file.content.as_slice(), *bytes);
    }
}

fn remote_blob_inventory(h: &mut Harness) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut after = None;
    loop {
        let Ok(Reply::Listed { items, next, .. }) = h.remote.exec(&RemoteOp::List {
            prefix: crate::remote::Prefix::All,
            after,
        }) else {
            panic!("list inventory");
        };
        for item in items {
            if item.key.as_str().starts_with("b/") {
                out.insert(item.key.id().to_owned());
            }
        }
        if next.is_none() {
            break;
        }
        after = next;
    }
    out
}

fn oracle_decode_chain(
    h: &mut Harness,
    dev_id: &str,
    counters: &[u64],
) -> Option<crate::sim::oracle::history::Checkpoint> {
    let mut cp = None;
    for &c in counters {
        let hkey = HistoryKey::new(device(dev_id), c).unwrap();
        let wire = hkey.wire_key();
        let key = Key::parse_remote(&wire).unwrap();
        let Ok(Reply::Object { body, .. }) = h.remote.exec(&RemoteOp::Get { key }) else {
            return None;
        };
        let decoded = crate::sim::oracle::history::decode(
            body.bytes(),
            h.keys.content.expose(),
            &Context::new("hist", &h.keys.rpid, &wire),
        )
        .ok()?;
        cp = Some(decoded.checkpoint(cp.as_ref()).ok()?);
    }
    cp
}

fn assert_oracle_agrees_with_reader(
    h: &mut Harness,
    dev: usize,
    dev_id: &str,
    counters: &[u64],
    high_water: u64,
    prior: Option<&crate::sim::oracle::history::Checkpoint>,
    expected_head: crate::sim::oracle::history::Head,
) -> Option<crate::sim::oracle::history::Checkpoint> {
    let inventory_owned = remote_blob_inventory(h);
    let inventory: BTreeSet<&str> = inventory_owned.iter().map(String::as_str).collect();
    let candidate = oracle_decode_chain(h, dev_id, counters);
    let got = crate::sim::oracle::history::head(candidate.as_ref(), high_water, prior, &inventory);
    assert_eq!(got, expected_head);
    if let Some(cp) = &candidate
        && expected_head != crate::sim::oracle::history::Head::Hold
    {
        let state = h.saved_state(dev);
        for (id_str, (counter, stamp_dev)) in &cp.witnesses {
            let id = decode_id(id_str).unwrap();
            let floor = state
                .history
                .floors
                .get(&id)
                .expect("reader must retain every oracle witness floor");
            assert!(
                floor.counter > *counter
                    || (floor.counter == *counter && floor.device.as_str() >= stamp_dev.as_str()),
                "reader floor {floor:?} below oracle witness ({counter}, {stamp_dev})"
            );
        }
        let head_rec = &state.history.heads[&device(dev_id)];
        assert_eq!(
            head_rec.archive_complete,
            expected_head == crate::sim::oracle::history::Head::Complete
        );
    }
    candidate
}

fn deliver_thinning_busy_on_fenced_put(h: &mut Harness, dev: usize, edit_path: &str, body: &[u8]) {
    h.write(dev, edit_path, body.to_vec(), Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    h.advance(61_000);
    let hit = (0..80).any(|_| {
        let step = h.poll_step(dev);
        if matches!(step, Step::Io(Io::Remote(RemoteOp::Put { .. }))) {
            let now = h.at();
            let result = h.remote.read_fault(Fault::ThinningBusy(10_000));
            assert!(!h.devices[dev].engine.finish_remote(now, result));
            assert!(h.devices[dev].engine.thin_recheck_owed);
            assert!(h.devices[dev].engine.thinning_until.is_some());
            return true;
        }
        assert!(h.run_staged(dev, step).is_none());
        false
    });
    assert!(hit, "expected a fenced PUT to observe Thin acquire");
}

#[test]
fn c5_step4_1_thin_replay_unchanged_reader_all_five_cases() {
    use crate::sim::oracle::history::Head;

    let setup_chain = |h: &mut Harness, include_blob2: bool, add_dormant: bool| {
        let (live1_key, _) =
            plant_remote_file_with_stamp(h, "notes/LiveOne.md", 12, "dbbbbbbb", None, b"live-one");
        let (live2_key, _) =
            plant_remote_file_with_stamp(h, "notes/LiveTwo.md", 15, "dbbbbbbb", None, b"live-two");
        let id1 = decode_id(live1_key.id()).unwrap();
        let id2 = decode_id(live2_key.id()).unwrap();

        let blob1 = plant_sealed_archive_blob(h, b"story-archive-bytes");
        let blob2 = if include_blob2 {
            plant_sealed_archive_blob(h, b"chapter-archive-bytes")
        } else {
            let missing_id = bid(&h.keys.blob, b"chapter-archive-bytes");
            Key::parse(&format!("b/{missing_id}")).unwrap()
        };

        let files1 = BTreeMap::from([(
            "notes/LiveOne.md".into(),
            ArchiveRow {
                blob: blob1.clone(),
                size: 19,
                live_key: Some(live1_key.clone()),
                ident: None,
            },
        )]);
        let obs1 = BTreeMap::from([(
            id1,
            Stamp {
                counter: 10,
                device: device("dbbbbbbb"),
            },
        )]);
        let (h1, _) = plant_custom_manifest(h, "dbbbbbbb", 1, None, true, files1.clone(), obs1);

        let files2_delta = BTreeMap::from([(
            "notes/LiveTwo.md".into(),
            ArchiveRow {
                blob: blob2.clone(),
                size: 21,
                live_key: Some(live2_key.clone()),
                ident: None,
            },
        )]);
        let obs2 = BTreeMap::from([
            (
                id1,
                Stamp {
                    counter: 12,
                    device: device("dbbbbbbb"),
                },
            ),
            (
                id2,
                Stamp {
                    counter: 15,
                    device: device("dbbbbbbb"),
                },
            ),
        ]);
        let (h2, _) =
            plant_custom_manifest(h, "dbbbbbbb", 2, Some(1), false, files2_delta, obs2.clone());

        let mut files2_full = files1;
        files2_full.insert(
            "notes/LiveTwo.md".into(),
            ArchiveRow {
                blob: blob2,
                size: 21,
                live_key: Some(live2_key.clone()),
                ident: None,
            },
        );

        let dormant_id = if add_dormant {
            let (live3_key, _) = plant_remote_file_with_stamp(
                h,
                "notes/Dormant.md",
                9,
                "dccccccc",
                None,
                b"dormant-live",
            );
            let id3 = decode_id(live3_key.id()).unwrap();
            let blob3 = plant_sealed_archive_blob(h, b"dormant-blob");
            let files3 = BTreeMap::from([(
                "notes/Dormant.md".into(),
                ArchiveRow {
                    blob: blob3,
                    size: 12,
                    live_key: Some(live3_key),
                    ident: None,
                },
            )]);
            let obs3 = BTreeMap::from([(
                id3,
                Stamp {
                    counter: 9,
                    device: device("dccccccc"),
                },
            )]);
            plant_custom_manifest(h, "dccccccc", 1, None, true, files3, obs3);
            Some(id3)
        } else {
            None
        };

        (
            live1_key,
            live2_key,
            id1,
            id2,
            h1,
            h2,
            files2_full,
            obs2,
            dormant_id,
        )
    };

    {
        let (mut h, dev) = first_download(true);
        let (live1, live2, id1, id2, h1, _h2, files2_full, obs2, _) =
            setup_chain(&mut h, true, false);
        let before_cp = oracle_decode_chain(&mut h, "dbbbbbbb", &[1, 2]).unwrap();

        plant_custom_manifest(&mut h, "dbbbbbbb", 2, Some(1), true, files2_full, obs2);
        assert!(h.remote.server_delete(&h1));

        drive_history_rounds(&mut h, dev);
        let after = h.saved_state(dev);
        assert!(
            !after.provisional,
            "hold={:?} wait={:?} heads={:?} rows={:?} entries={:?} notices={:?}",
            h.devices[dev].engine.history_hold(),
            h.devices[dev].engine.status(&h.gov).history_wait,
            after.history.heads,
            after.history.rows,
            after.entries,
            h.devices[dev].engine.key_notices,
        );
        assert_eq!(after.history.floors[&id1].counter, 12);
        assert_eq!(after.history.floors[&id2].counter, 15);
        assert_eq!(h.devices[dev].engine.history_hold(), None);
        assert_eq!(
            h.devices[dev].local.get("notes/LiveOne.md"),
            Some(b"live-one".as_slice())
        );
        assert_eq!(
            h.devices[dev].local.get("notes/LiveTwo.md"),
            Some(b"live-two".as_slice())
        );
        assert_live_pointers_read_back(&mut h, &[(&live1, b"live-one"), (&live2, b"live-two")]);
        assert_oracle_agrees_with_reader(
            &mut h,
            dev,
            "dbbbbbbb",
            &[2],
            2,
            Some(&before_cp),
            Head::Complete,
        );
    }

    {
        let (mut h, dev) = start();
        let (live1, live2, id1, id2, h1, _h2, files2_full, obs2, _) =
            setup_chain(&mut h, true, false);
        h.drive(dev);
        let floors_before = h.saved_state(dev).history.floors.clone();
        assert_eq!(floors_before[&id1].counter, 12);
        assert_eq!(floors_before[&id2].counter, 15);
        let prior_cp = assert_oracle_agrees_with_reader(
            &mut h,
            dev,
            "dbbbbbbb",
            &[1, 2],
            2,
            None,
            Head::Complete,
        )
        .unwrap();

        deliver_thinning_busy_on_fenced_put(&mut h, dev, "notes/WriterPostThin.md", b"post-thin");

        plant_custom_manifest(&mut h, "dbbbbbbb", 2, Some(1), true, files2_full, obs2);
        assert!(h.remote.server_delete(&h1));
        h.remote.expire_cursors();
        let mut state = h.saved_state(dev);
        state.history.segments.clear();
        h.saved[dev].0 = state.to_json().into_bytes();
        h.crash(dev);

        h.advance(15_000);
        refresh(&mut h, dev);
        refresh(&mut h, dev);

        let floors_after = h.saved_state(dev).history.floors.clone();
        assert_floors_monotonic(&floors_before, &floors_after);
        assert_eq!(h.devices[dev].engine.history_hold(), None);
        assert_live_pointers_read_back(&mut h, &[(&live1, b"live-one"), (&live2, b"live-two")]);
        assert_oracle_agrees_with_reader(
            &mut h,
            dev,
            "dbbbbbbb",
            &[2],
            2,
            Some(&prior_cp),
            Head::Complete,
        );
    }

    {
        let (mut h, dev) = start();
        let (live1, live2, id1, id2, h1, _h2, files2_full, obs2, dormant_id) =
            setup_chain(&mut h, true, true);
        let id3 = dormant_id.unwrap();
        h.drive(dev);
        let floors_before = h.saved_state(dev).history.floors.clone();
        assert_eq!(floors_before[&id3].counter, 9);
        let prior_active = oracle_decode_chain(&mut h, "dbbbbbbb", &[1, 2]).unwrap();
        let prior_dormant = oracle_decode_chain(&mut h, "dccccccc", &[1]).unwrap();

        deliver_thinning_busy_on_fenced_put(&mut h, dev, "notes/DormantCheck.md", b"checked");
        plant_custom_manifest(&mut h, "dbbbbbbb", 2, Some(1), true, files2_full, obs2);
        assert!(h.remote.server_delete(&h1));
        h.advance(15_000);
        refresh(&mut h, dev);
        refresh(&mut h, dev);

        let state = h.saved_state(dev);
        assert_floors_monotonic(&floors_before, &state.history.floors);
        assert_eq!(state.history.floors[&id1].counter, 12);
        assert_eq!(state.history.floors[&id2].counter, 15);
        assert_eq!(state.history.floors[&id3].counter, 9);
        assert!(state.history.heads.contains_key(&device("dccccccc")));
        assert_eq!(h.devices[dev].engine.history_hold(), None);
        assert_live_pointers_read_back(&mut h, &[(&live1, b"live-one"), (&live2, b"live-two")]);
        assert_oracle_agrees_with_reader(
            &mut h,
            dev,
            "dbbbbbbb",
            &[2],
            2,
            Some(&prior_active),
            Head::Complete,
        );
        assert_oracle_agrees_with_reader(
            &mut h,
            dev,
            "dccccccc",
            &[1],
            1,
            Some(&prior_dormant),
            Head::Complete,
        );
    }

    {
        let (mut h, dev) = start();
        let (live1, live2, id1, id2, h1, _h2, files2_full, obs2, _) =
            setup_chain(&mut h, false, false);
        h.drive(dev);
        let floors_before = h.saved_state(dev).history.floors.clone();
        assert_eq!(floors_before[&id1].counter, 12);
        assert_eq!(floors_before[&id2].counter, 15);
        assert!(!h.saved_state(dev).history.heads[&device("dbbbbbbb")].archive_complete);
        let prior_cp = assert_oracle_agrees_with_reader(
            &mut h,
            dev,
            "dbbbbbbb",
            &[1, 2],
            2,
            None,
            Head::WitnessesOnly,
        )
        .unwrap();

        deliver_thinning_busy_on_fenced_put(&mut h, dev, "notes/MissingBlobCheck.md", b"ok");
        plant_custom_manifest(&mut h, "dbbbbbbb", 2, Some(1), true, files2_full, obs2);
        assert!(h.remote.server_delete(&h1));
        h.advance(15_000);
        refresh(&mut h, dev);
        refresh(&mut h, dev);

        let state = h.saved_state(dev);
        assert_floors_monotonic(&floors_before, &state.history.floors);
        assert!(!state.history.heads[&device("dbbbbbbb")].archive_complete);
        assert_eq!(h.devices[dev].engine.history_hold(), None);
        assert_live_pointers_read_back(&mut h, &[(&live1, b"live-one"), (&live2, b"live-two")]);
        assert_oracle_agrees_with_reader(
            &mut h,
            dev,
            "dbbbbbbb",
            &[2],
            2,
            Some(&prior_cp),
            Head::WitnessesOnly,
        );
    }

    {
        let (mut h, dev) = start();
        let (live1, live2, id1, id2, h1, h2, files2_full, obs2, _) =
            setup_chain(&mut h, true, false);
        h.drive(dev);
        let floors_before = h.saved_state(dev).history.floors.clone();
        let prior_cp = oracle_decode_chain(&mut h, "dbbbbbbb", &[1, 2]).unwrap();

        deliver_thinning_busy_on_fenced_put(&mut h, dev, "notes/DisappearCheck.md", b"draft");
        plant_custom_manifest(&mut h, "dbbbbbbb", 2, Some(1), true, files2_full, obs2);
        assert!(h.remote.server_delete(&h1));
        assert!(h.remote.server_delete(&h2));
        h.advance(15_000);
        refresh(&mut h, dev);
        refresh(&mut h, dev);

        let state = h.saved_state(dev);
        assert_floors_monotonic(&floors_before, &state.history.floors);
        assert_eq!(state.history.floors[&id1].counter, 12);
        assert_eq!(state.history.floors[&id2].counter, 15);
        assert_eq!(
            h.devices[dev].engine.history_hold(),
            Some(HistoryHold::Head)
        );
        assert_eq!(
            h.devices[dev].engine.status(&h.gov).history_wait,
            Some(HistoryWait::Damaged)
        );
        assert_live_pointers_read_back(&mut h, &[(&live1, b"live-one"), (&live2, b"live-two")]);
        assert_oracle_agrees_with_reader(
            &mut h,
            dev,
            "dbbbbbbb",
            &[2],
            2,
            Some(&prior_cp),
            Head::Hold,
        );
    }
}

#[test]
fn c5_step4_2_restore_fully_recoverable_warm_device_resumes() {
    let (mut h, dev) = start();
    let (key_a, ver_a_before) =
        plant_remote_file_with_stamp(&mut h, "notes/A.md", 10, "dbbbbbbb", None, b"alpha-v10");
    let (key_b, ver_b_before) =
        plant_remote_file_with_stamp(&mut h, "notes/B.md", 11, "dbbbbbbb", None, b"beta-v11");
    h.drive(dev);
    assert_eq!(h.saved_state(dev).entries[&key_a].version, ver_a_before);
    assert_eq!(h.saved_state(dev).entries[&key_b].version, ver_b_before);

    let snap = h.remote.snapshot_objects();
    h.remote.restore_to(&snap, "r1");

    refresh(&mut h, dev);
    h.hint(dev, Hint::Retry);
    h.drive(dev);
    refresh(&mut h, dev);

    let saved = h.saved_state(dev);
    let ver_a_after = saved.entries[&key_a].version.clone();
    let ver_b_after = saved.entries[&key_b].version.clone();
    assert!(ver_a_after.as_str().starts_with("r1-"), "{ver_a_after:?}");
    assert!(ver_b_after.as_str().starts_with("r1-"), "{ver_b_after:?}");
    assert_ne!(ver_a_after, ver_a_before);
    assert_ne!(ver_b_after, ver_b_before);
    assert_eq!(
        h.devices[dev].local.get("notes/A.md"),
        Some(b"alpha-v10".as_slice())
    );
    assert_eq!(
        h.devices[dev].local.get("notes/B.md"),
        Some(b"beta-v11".as_slice())
    );
    assert_eq!(h.devices[dev].engine.history_hold(), None);

    h.write(
        dev,
        "notes/A.md",
        b"alpha-after-restore".to_vec(),
        Origin::Kalem,
    );
    h.hint(dev, Hint::Hidden);
    h.advance(61_000);
    h.drive(dev);
    assert_live_pointers_read_back(&mut h, &[(&key_a, b"alpha-after-restore")]);
    assert!(
        h.saved_state(dev).entries[&key_a]
            .version
            .as_str()
            .starts_with("r1-")
    );
}

#[test]
fn c5_step4_3_restore_rows_below_floors_held_per_key_nothing_applied() {
    let (mut h, dev) = start();
    let (keep_key, _) =
        plant_remote_file_with_stamp(&mut h, "notes/Keep.md", 10, "dbbbbbbb", None, b"keep-v10");
    let (rolled_entry_key, _) = plant_remote_file_with_stamp(
        &mut h,
        "notes/RolledEntry.md",
        10,
        "dbbbbbbb",
        None,
        b"entry-v10",
    );
    let (rolled_witness_key, _) = plant_remote_file_with_stamp(
        &mut h,
        "notes/RolledWitness.md",
        10,
        "dbbbbbbb",
        None,
        b"witness-v10",
    );
    h.drive(dev);

    let _ = plant_remote_file_with_stamp(
        &mut h,
        "notes/RolledWitness.md",
        11,
        "dbbbbbbb",
        Some(Stamp {
            counter: 10,
            device: device("dbbbbbbb"),
        }),
        b"witness-v11-old",
    );
    let snap = h.remote.snapshot_objects();

    let _ = plant_remote_file_with_stamp(
        &mut h,
        "notes/RolledEntry.md",
        12,
        "dbbbbbbb",
        Some(Stamp {
            counter: 10,
            device: device("dbbbbbbb"),
        }),
        b"entry-v12",
    );
    h.devices[dev]
        .local
        .set_locked("notes/RolledWitness.md", true);
    let _ = plant_remote_file_with_stamp(
        &mut h,
        "notes/RolledWitness.md",
        12,
        "dbbbbbbb",
        Some(Stamp {
            counter: 11,
            device: device("dbbbbbbb"),
        }),
        b"witness-v12",
    );
    refresh(&mut h, dev);
    h.devices[dev]
        .local
        .set_locked("notes/RolledWitness.md", false);

    let entry_id = decode_id(rolled_entry_key.id()).unwrap();
    let witness_id = decode_id(rolled_witness_key.id()).unwrap();
    assert_eq!(h.saved_state(dev).history.floors[&entry_id].counter, 12);
    assert_eq!(h.saved_state(dev).history.floors[&witness_id].counter, 12);
    assert_eq!(
        h.devices[dev].local.get("notes/RolledEntry.md"),
        Some(b"entry-v12".as_slice())
    );
    assert_eq!(
        h.devices[dev].local.get("notes/RolledWitness.md"),
        Some(b"witness-v10".as_slice())
    );

    h.remote.restore_to(&snap, "r2");
    refresh(&mut h, dev);
    h.hint(dev, Hint::Retry);
    h.drive(dev);
    refresh(&mut h, dev);

    let saved = h.saved_state(dev);
    assert!(
        saved.entries[&keep_key].version.as_str().starts_with("r2-"),
        "{:?}",
        saved.entries[&keep_key].version
    );
    assert_eq!(saved.history.floors[&entry_id].counter, 12);
    assert_eq!(saved.history.floors[&witness_id].counter, 12);
    assert_eq!(saved.entries[&rolled_entry_key].stamp.counter, 12);
    assert_eq!(saved.entries[&rolled_witness_key].stamp.counter, 10);
    assert_eq!(
        h.devices[dev].local.get("notes/RolledEntry.md"),
        Some(b"entry-v12".as_slice())
    );
    assert_eq!(
        h.devices[dev].local.get("notes/RolledWitness.md"),
        Some(b"witness-v10".as_slice())
    );
    let notices = &h.devices[dev].engine.key_notices;
    assert!(
        notices
            .iter()
            .any(|n| n.key.as_ref() == Some(&rolled_entry_key)),
        "RolledEntry must be held per key: {notices:?}"
    );
    assert!(
        notices
            .iter()
            .any(|n| n.key.as_ref() == Some(&rolled_witness_key)),
        "RolledWitness must be held per key: {notices:?}"
    );
}

#[test]
fn c5_step4_4_restore_missing_ciphertext_held_local_bytes_intact() {
    let (mut h, dev) = start();
    let (healthy_key, _) = plant_remote_file_with_stamp(
        &mut h,
        "notes/Healthy.md",
        10,
        "dbbbbbbb",
        None,
        b"healthy-v10",
    );
    let (damaged_key, _) = plant_remote_file_with_stamp(
        &mut h,
        "notes/DamagedCipher.md",
        10,
        "dbbbbbbb",
        None,
        b"damaged-local-intact",
    );
    let blob_path = "notes/BlobBacked.md";
    let blob_file_key = h.key_of(blob_path, None);
    let _ = provisional_blob_file(&mut h, blob_path, b"blob-v10-initial", true);
    h.drive(dev);
    assert_eq!(
        h.devices[dev].local.get(blob_path),
        Some(b"blob-v10-initial".as_slice())
    );
    assert_eq!(
        h.devices[dev].local.get("notes/DamagedCipher.md"),
        Some(b"damaged-local-intact".as_slice())
    );

    let v12_bytes = b"blob-v12-missing-ciphertext";
    let v12_bid = bid(&h.keys.blob, v12_bytes);
    let v12_blob_key = Key::parse(&format!("b/{v12_bid}")).unwrap();
    let v12_meta = FileMeta {
        path: blob_path.to_owned(),
        stamp: Stamp {
            counter: 12,
            device: device("dbbbbbbb"),
        },
        base: Some(Stamp {
            counter: 10,
            device: device("dbbbbbbb"),
        }),
        size: v12_bytes.len() as u64,
        blake3: B3::of(v12_bytes),
        deflate: false,
        blob: Some(BlobRef {
            id: v12_bid,
            size: v12_bytes.len() as u64,
        }),
        ident: None,
        rule: meta::RULE,
    };
    let sealed_ptr = crate::vault::seal_file(&h.keys, &blob_file_key, &v12_meta, &[]).unwrap();
    h.remote
        .plant_history(&blob_file_key, sealed_ptr.bytes().to_vec());
    let _ = plant_remote_file_with_stamp(
        &mut h,
        "notes/DamagedCipher.md",
        12,
        "dbbbbbbb",
        Some(Stamp {
            counter: 10,
            device: device("dbbbbbbb"),
        }),
        b"damaged-v12",
    );

    let mut snap = h.remote.snapshot_objects();
    snap.remove(&v12_blob_key);
    h.remote.restore_to(&snap, "r3");
    assert!(h.remote.corrupt_at_rest(&damaged_key));

    refresh(&mut h, dev);
    h.hint(dev, Hint::Retry);
    h.drive(dev);
    refresh(&mut h, dev);

    let saved = h.saved_state(dev);
    assert!(
        saved.entries[&healthy_key]
            .version
            .as_str()
            .starts_with("r3-")
    );
    assert_eq!(
        h.devices[dev].local.get(blob_path),
        Some(b"blob-v10-initial".as_slice())
    );
    assert_eq!(saved.entries[&blob_file_key].stamp.counter, 10);
    assert!(
        saved.pending.contains_key(&blob_file_key),
        "missing-blob pointer must remain pending"
    );
    assert!(
        h.devices[dev].engine.unfetched.contains(&blob_file_key),
        "missing-blob pointer must stay unfetched"
    );
    assert_eq!(
        h.devices[dev].local.get("notes/DamagedCipher.md"),
        Some(b"damaged-local-intact".as_slice())
    );
    assert_eq!(saved.entries[&damaged_key].stamp.counter, 10);
    assert_eq!(
        saved.history.exact_gaps.get(&damaged_key),
        Some(&GapReason::Held)
    );
    assert!(
        h.devices[dev]
            .engine
            .key_notices
            .iter()
            .any(|n| n.key.as_ref() == Some(&damaged_key)),
        "damaged-ciphertext file must be held: {:?}",
        h.devices[dev].engine.key_notices
    );
}

fn plant_remote_tomb_with_stamp(
    h: &mut Harness,
    path: &str,
    stamp_counter: u64,
    stamp_dev: &str,
    base: Option<Stamp>,
) -> (Key, Version) {
    let key = h.key_of(path, None);
    let meta = crate::meta::TombMeta {
        path: path.to_owned(),
        stamp: Stamp {
            counter: stamp_counter,
            device: device(stamp_dev),
        },
        base,
        ident: None,
        rule: meta::RULE,
    };
    let sealed = crate::vault::seal_tomb(&h.keys, &key, &meta).unwrap();
    let version = h.remote.plant_history(&key, sealed.bytes().to_vec());
    (key, version)
}

#[test]
fn c5_step5_1_own_version_below_floor_local_edit_sends_no_put() {
    let (mut h, dev) = start();
    let path = "notes/OwnOlder.md";
    let (key, ver10) =
        plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"v10-body");
    h.drive(dev);
    assert_eq!(h.saved_state(dev).entries[&key].stamp.counter, 10);
    assert_eq!(h.saved_state(dev).entries[&key].version, ver10);

    let id = decode_id(key.id()).unwrap();
    plant_archive_witness(&mut h, 1, None, true, 12, 1, id);
    refresh(&mut h, dev);
    assert_eq!(h.saved_state(dev).history.floors[&id].counter, 12);
    assert_eq!(h.devices[dev].engine.history_hold(), None);

    let puts_before = h.counts[dev].puts;
    h.write(dev, path, b"local-edit-on-v10".to_vec(), Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    h.advance(5_000);
    let step = h.drive(dev);
    assert!(
        matches!(step, Step::Wait(_)),
        "before the 60s reread no ask may fire: {step:?}"
    );
    assert_eq!(
        h.counts[dev].puts, puts_before,
        "own-version below floor must never push without consent"
    );
    assert_live_pointers_read_back(&mut h, &[(&key, b"v10-body")]);
}

#[test]
fn c5_step5_2_own_version_below_floor_reread_asks_refuses_reupload_and_upload_older_pushes_above_floor()
 {
    let (mut h, dev) = start();
    let path = "notes/OwnReread.md";
    let (key, ver10) =
        plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"v10-body");
    h.drive(dev);

    let id = decode_id(key.id()).unwrap();
    plant_archive_witness(&mut h, 1, None, true, 12, 1, id);
    refresh(&mut h, dev);
    assert_eq!(h.saved_state(dev).history.floors[&id].counter, 12);

    h.write(dev, path, b"edited-older-copy".to_vec(), Origin::Kalem);
    h.advance(10_000);
    let before_reread = h.drive(dev);
    assert!(
        matches!(before_reread, Step::Wait(_)),
        "must not ask before reread: {before_reread:?}"
    );
    assert_eq!(h.counts[dev].puts, 0);

    let gets_before = h.counts[dev].gets;
    h.advance(61_000);
    let step = h.drive(dev);
    assert!(
        h.counts[dev].gets > gets_before,
        "must send an exact reread GET before asking"
    );
    assert_eq!(
        step,
        Step::Ask(Ask::OlderCopy {
            key: key.clone(),
            present: true,
        })
    );
    assert_eq!(h.counts[dev].puts, 0);
    assert!(
        h.devices[dev]
            .engine
            .key_notices
            .iter()
            .any(|n| { n.key.as_ref() == Some(&key) && n.kind == plan::KeyKind::OlderCopy })
    );

    assert!(
        !h.devices[dev]
            .engine
            .answer(AskId::OlderCopy(key.clone()), Choice::Reupload)
    );
    assert!(
        !h.devices[dev]
            .engine
            .answer(AskId::RemoteMissing(key.clone()), Choice::Reupload)
    );
    h.drive(dev);
    assert_eq!(h.counts[dev].puts, 0);

    assert!(
        h.devices[dev]
            .engine
            .answer(AskId::OlderCopy(key.clone()), Choice::UploadOlder)
    );
    let after = h.drive(dev);
    assert!(matches!(after, Step::Wait(_)), "{after:?}");
    assert_eq!(h.counts[dev].puts, 1);
    let write = h.remote.write_log().last().expect("one PUT recorded");
    assert_eq!(write.key, key);
    assert_eq!(write.cond, Cond::IfMatch(ver10));
    let Opened::File(file) = crate::vault::open(&h.keys, &key, &write.bytes).unwrap() else {
        panic!("expected sealed file");
    };
    assert_eq!(file.meta.stamp.counter, 13);
    assert_eq!(file.content.as_slice(), b"edited-older-copy");
    assert_eq!(h.saved_state(dev).entries[&key].stamp.counter, 13);
}

#[test]
fn c5_step5_3_missing_known_copy_both_r3_outcomes_with_live_gap_and_not_before_confirm() {
    {
        let (mut h, dev, gap_key) = covered_head_with_live_gap();
        assert_eq!(
            h.devices[dev].engine.history_hold(),
            Some(HistoryHold::LiveEvidence)
        );
        let path = "notes/KnownTouched.md";
        let (key, _) =
            plant_remote_file_with_stamp(&mut h, path, 12, "dbbbbbbb", None, b"v12-known");
        refresh(&mut h, dev);
        assert_eq!(h.saved_state(dev).entries[&key].stamp.counter, 12);
        let id = decode_id(key.id()).unwrap();
        plant_archive_witness(&mut h, 2, None, true, 12, 1, id);
        refresh(&mut h, dev);
        assert!(
            h.saved_state(dev).history.exact_gaps.contains_key(&gap_key),
            "unrelated live gap must still stand"
        );

        assert!(h.remote.server_delete(&key));
        h.remote.expire_cursors();
        h.write(dev, path, b"touched-known-copy".to_vec(), Origin::Kalem);
        refresh(&mut h, dev);
        assert_eq!(h.counts[dev].puts, 0, "must wait 60s before R3");

        h.remote.expire_cursors();
        h.advance(61_000);
        h.devices[dev].engine.fetch_forced = true;
        let mut saw_confirm_get = false;
        for _ in 0..80 {
            let step = h.poll_step(dev);
            if let Step::Io(Io::Remote(RemoteOp::Get { key: gk })) = &step
                && gk == &key
            {
                saw_confirm_get = true;
                let now = h.at();
                let busy = h.remote.read_fault(Fault::Busy { retry_after: None });
                h.devices[dev].engine.finish_remote(now, busy);
                break;
            }
            assert!(
                !matches!(step, Step::Io(Io::Remote(RemoteOp::Put { .. }))),
                "no PUT may go before confirm GET replies"
            );
            assert!(
                !matches!(step, Step::Ask(_)),
                "no Ask may fire before confirm GET replies"
            );
            if h.run_staged(dev, step).is_some() {
                break;
            }
        }
        assert!(saw_confirm_get, "confirm GET must be emitted");
        assert_eq!(
            h.counts[dev].puts, 0,
            "still no PUT after transient confirm GET failure"
        );

        h.advance(61_000);
        let step = h.drive(dev);
        assert!(matches!(step, Step::Wait(_)), "{step:?}");
        assert_eq!(h.counts[dev].puts, 1);
        let write = h.remote.write_log().last().expect("create-only PUT");
        assert_eq!(write.key, key);
        assert_eq!(write.cond, Cond::IfNoneMatchAny);
        let Opened::File(file) = crate::vault::open(&h.keys, &key, &write.bytes).unwrap() else {
            panic!("expected file");
        };
        assert!(file.meta.stamp.counter > 12);
        assert_eq!(file.content.as_slice(), b"touched-known-copy");
    }

    {
        let (mut h, dev, gap_key) = covered_head_with_live_gap();
        let path = "notes/KnownUnchanged.md";
        let (key, _) =
            plant_remote_file_with_stamp(&mut h, path, 12, "dbbbbbbb", None, b"v12-unchanged");
        refresh(&mut h, dev);
        let id = decode_id(key.id()).unwrap();
        plant_archive_witness(&mut h, 2, None, true, 12, 1, id);
        refresh(&mut h, dev);
        assert!(h.saved_state(dev).history.exact_gaps.contains_key(&gap_key));

        assert!(h.remote.server_delete(&key));
        refresh(&mut h, dev);
        assert_eq!(h.counts[dev].puts, 0);

        h.advance(61_000);
        h.devices[dev].engine.fetch_forced = true;
        let step = h.drive(dev);
        assert_eq!(step, Step::Ask(Ask::RemoteMissing { key: key.clone() }));
        assert_eq!(h.counts[dev].puts, 0);

        assert!(
            h.devices[dev]
                .engine
                .answer(AskId::RemoteMissing(key.clone()), Choice::Reupload)
        );
        let clock_before = h.saved_state(dev).lamport;
        h.advance(2_000);
        let first = h.drive(dev);
        assert!(matches!(first, Step::Wait(_)), "{first:?}");
        let after = h.drive(dev);
        assert!(matches!(after, Step::Wait(_)), "{after:?}");
        assert_eq!(h.counts[dev].puts, 1);
        let write = h.remote.write_log().last().expect("reupload PUT");
        assert_eq!(write.key, key);
        assert_eq!(write.cond, Cond::IfNoneMatchAny);
        let Opened::File(file) = crate::vault::open(&h.keys, &key, &write.bytes).unwrap() else {
            panic!("expected file");
        };
        assert!(file.meta.stamp.counter > 12);
        assert!(file.meta.stamp.counter > clock_before);
        assert_eq!(file.content.as_slice(), b"v12-unchanged");
    }
}

#[test]
fn c5_step5_4_missing_older_copy_touched_asks_and_consent_sends_create_only_put() {
    let (mut h, dev) = start();
    let path = "notes/MissingOlderTouched.md";
    let (key, _) = plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"v10-body");
    h.drive(dev);

    let id = decode_id(key.id()).unwrap();
    plant_archive_witness(&mut h, 1, None, true, 12, 1, id);
    refresh(&mut h, dev);

    assert!(h.remote.server_delete(&key));
    h.write(dev, path, b"v10-touched-locally".to_vec(), Origin::Kalem);
    refresh(&mut h, dev);
    assert_eq!(h.counts[dev].puts, 0);

    h.advance(61_000);
    h.devices[dev].engine.fetch_forced = true;
    let step = h.drive(dev);
    assert_eq!(
        step,
        Step::Ask(Ask::OlderCopy {
            key: key.clone(),
            present: false,
        })
    );
    assert_eq!(h.counts[dev].puts, 0);

    assert!(
        !h.devices[dev]
            .engine
            .answer(AskId::OlderCopy(key.clone()), Choice::Reupload)
    );
    assert!(
        !h.devices[dev]
            .engine
            .answer(AskId::RemoteMissing(key.clone()), Choice::Reupload)
    );
    h.drive(dev);
    assert_eq!(h.counts[dev].puts, 0);

    assert!(
        h.devices[dev]
            .engine
            .answer(AskId::OlderCopy(key.clone()), Choice::UploadOlder)
    );
    let after = h.drive(dev);
    assert!(matches!(after, Step::Wait(_)), "{after:?}");
    assert_eq!(h.counts[dev].puts, 1);
    let write = h.remote.write_log().last().expect("create-only PUT");
    assert_eq!(write.key, key);
    assert_eq!(write.cond, Cond::IfNoneMatchAny);
    let Opened::File(file) = crate::vault::open(&h.keys, &key, &write.bytes).unwrap() else {
        panic!("expected file");
    };
    assert_eq!(file.meta.stamp.counter, 13);
    assert_eq!(file.content.as_slice(), b"v10-touched-locally");
}

#[test]
fn c5_step5_5_missing_no_entry_blocks_local_create_and_counts_hidden_rows_without_requests() {
    let (mut h, dev) = start();
    let local_only_path = "notes/WitnessedWithLocal.md";
    let hidden_path = "notes/WitnessedNoLocal.md";
    let local_key = h.key_of(local_only_path, None);
    let hidden_key = h.key_of(hidden_path, None);
    let local_id = decode_id(local_key.id()).unwrap();
    let hidden_id = decode_id(hidden_key.id()).unwrap();

    let blob = plant_sealed_archive_blob(&mut h, b"archive-body");
    let files = BTreeMap::from([(
        "Story.md".into(),
        ArchiveRow {
            blob,
            size: 12,
            live_key: None,
            ident: None,
        },
    )]);
    let obs = BTreeMap::from([
        (
            local_id,
            Stamp {
                counter: 12,
                device: device("dbbbbbbb"),
            },
        ),
        (
            hidden_id,
            Stamp {
                counter: 12,
                device: device("dbbbbbbb"),
            },
        ),
    ]);
    plant_custom_manifest(&mut h, "dbbbbbbb", 1, None, true, files, obs);

    let mut hidden_gets = 0u64;
    for _ in 0..80 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(RemoteOp::Get { key })) = &step
            && key == &hidden_key
        {
            hidden_gets += 1;
        }
        assert!(
            !matches!(step, Step::Ask(_)),
            "hidden witnessed key with no local side must not ask: {step:?}"
        );
        if h.run_staged(dev, step).is_some() {
            break;
        }
    }
    assert_eq!(h.devices[dev].engine.history_hold(), None);
    assert_eq!(hidden_gets, 0, "no GET request may go out for hidden_key");

    h.write(
        dev,
        local_only_path,
        b"fresh-local-file".to_vec(),
        Origin::Kalem,
    );
    h.hint(dev, Hint::Hidden);
    h.advance(61_000);
    h.drive(dev);
    h.advance(61_000);
    h.drive(dev);

    assert_eq!(
        h.counts[dev].puts, 0,
        "local file at a witnessed missing key must never be created remotely without consent"
    );
    assert!(!h.remote_files().contains_key(local_only_path));
    let status = h.devices[dev].engine.status(&h.gov);
    assert_eq!(status.hidden_rows, 1, "expected exactly 1 hidden row");
    assert_eq!(hidden_gets, 0);
}

#[test]
fn c5_step5_6_floor_rise_or_row_at_floor_voids_consent_and_row_applies_file_or_tomb() {
    {
        let (mut h, dev) = start();
        let path = "notes/FloorRiseVoids.md";
        let (key, _) =
            plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"v10-body");
        h.drive(dev);
        let id = decode_id(key.id()).unwrap();
        plant_archive_witness(&mut h, 1, None, true, 12, 1, id);
        refresh(&mut h, dev);

        h.write(dev, path, b"edited-v10".to_vec(), Origin::Kalem);
        h.advance(61_000);
        let ask = h.drive(dev);
        assert_eq!(
            ask,
            Step::Ask(Ask::OlderCopy {
                key: key.clone(),
                present: true,
            })
        );

        assert!(
            h.devices[dev]
                .engine
                .answer(AskId::OlderCopy(key.clone()), Choice::UploadOlder)
        );
        plant_archive_witness(&mut h, 2, None, true, 15, 1, id);
        drive_history_rounds(&mut h, dev);
        assert_eq!(h.saved_state(dev).history.floors[&id].counter, 15);
        assert_eq!(
            h.counts[dev].puts, 0,
            "floor rise from 12 to 15 must void consent given under 12"
        );
    }

    {
        let (mut h, dev) = start();
        let path = "notes/RowAtFloorFile.md";
        let (key, _) =
            plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"v10-body");
        h.drive(dev);
        let id = decode_id(key.id()).unwrap();
        plant_archive_witness(&mut h, 1, None, true, 12, 1, id);
        refresh(&mut h, dev);

        assert!(h.remote.server_delete(&key));
        refresh(&mut h, dev);
        h.advance(61_000);
        h.devices[dev].engine.fetch_forced = true;
        let ask = h.drive(dev);
        assert_eq!(
            ask,
            Step::Ask(Ask::OlderCopy {
                key: key.clone(),
                present: false,
            })
        );
        assert!(
            h.devices[dev]
                .engine
                .answer(AskId::OlderCopy(key.clone()), Choice::UploadOlder)
        );

        let (_, ver12) = plant_remote_file_with_stamp(
            &mut h,
            path,
            12,
            "dbbbbbbb",
            Some(Stamp {
                counter: 10,
                device: device("dbbbbbbb"),
            }),
            b"v12-at-floor",
        );
        let step = h.drive(dev);
        assert!(matches!(step, Step::Wait(_)), "{step:?}");
        assert_eq!(h.counts[dev].puts, 0, "row at floor must void consent");
        assert_eq!(
            h.devices[dev].local.get(path),
            Some(b"v12-at-floor".as_slice())
        );
        assert_eq!(h.saved_state(dev).entries[&key].version, ver12);
        assert_eq!(h.saved_state(dev).entries[&key].stamp.counter, 12);
    }

    {
        let (mut h, dev) = start();
        let path = "notes/RowAtFloorTomb.md";
        let (key, _) =
            plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"v10-body");
        h.drive(dev);
        let id = decode_id(key.id()).unwrap();
        plant_archive_witness(&mut h, 1, None, true, 12, 1, id);
        refresh(&mut h, dev);

        assert!(h.remote.server_delete(&key));
        refresh(&mut h, dev);
        h.advance(61_000);
        h.devices[dev].engine.fetch_forced = true;
        let ask = h.drive(dev);
        assert_eq!(
            ask,
            Step::Ask(Ask::OlderCopy {
                key: key.clone(),
                present: false,
            })
        );
        assert!(
            h.devices[dev]
                .engine
                .answer(AskId::OlderCopy(key.clone()), Choice::UploadOlder)
        );

        let (_, ver12) = plant_remote_tomb_with_stamp(
            &mut h,
            path,
            12,
            "dbbbbbbb",
            Some(Stamp {
                counter: 10,
                device: device("dbbbbbbb"),
            }),
        );
        let step = h.drive(dev);
        assert!(matches!(step, Step::Wait(_)), "{step:?}");
        assert_eq!(h.counts[dev].puts, 0, "tomb at floor must void consent");
        assert!(
            !h.local_files(dev).contains_key(path),
            "tomb at floor must remove unchanged local file"
        );
        assert_eq!(h.saved_state(dev).entries[&key].version, ver12);
        assert!(matches!(h.saved_state(dev).entries[&key].base, Base::Tomb));
        assert_eq!(h.saved_state(dev).entries[&key].stamp.counter, 12);
    }
}

#[test]
fn c5_step5_7_3b_delete_pin_holds_and_with_consent_one_tomb_goes_out() {
    let (mut h, dev, key, version) = held_recognised_file();
    let path = "manuscript/Recognised.md";
    let stamp = h.saved_state(dev).entries[&key].stamp.clone();
    h.delete(dev, path, Origin::Other);
    h.advance(61_000);
    drive_history_rounds(&mut h, dev);
    h.advance(61_000);
    drive_history_rounds(&mut h, dev);
    assert_eq!(h.counts[dev].puts, 0);

    plant_archive_witness(
        &mut h,
        3,
        None,
        true,
        stamp.counter + 1,
        1,
        decode_id(key.id()).unwrap(),
    );
    drive_history_rounds(&mut h, dev);
    assert_eq!(h.counts[dev].puts, 0);

    h.advance(61_000);
    let step = h.drive(dev);
    assert_eq!(
        step,
        Step::Ask(Ask::OlderCopy {
            key: key.clone(),
            present: true,
        })
    );
    assert_eq!(h.counts[dev].puts, 0);
    assert_eq!(
        h.remote_files()[path],
        b"---\nid: s1scene1\n---\nsame bytes\n"
    );

    assert!(
        h.devices[dev]
            .engine
            .answer(AskId::OlderCopy(key.clone()), Choice::UploadOlder)
    );
    let after = h.drive(dev);
    assert!(matches!(after, Step::Wait(_)), "{after:?}");
    assert_eq!(h.counts[dev].puts, 1);
    assert!(!h.remote_files().contains_key(path));
    let tomb = h.remote.write_log().last().expect("tomb write");
    assert_eq!(tomb.key, key);
    assert_eq!(tomb.cond, Cond::IfMatch(version));
    let Opened::Tomb(meta) = crate::vault::open(&h.keys, &key, &tomb.bytes).unwrap() else {
        panic!("expected tomb");
    };
    assert!(meta.stamp.counter > stamp.counter + 1);
}

#[test]
fn c5_step5_8_under_coverage_hold_nothing_is_asked() {
    let (mut h, dev) = start();
    let path = "notes/HeldCoverage.md";
    let (key, _) = plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"v10-body");
    h.drive(dev);

    let id = decode_id(key.id()).unwrap();
    plant_archive_witness(&mut h, 1, None, true, 12, 1, id);
    refresh(&mut h, dev);
    assert!(h.remote.server_delete(&key));
    refresh(&mut h, dev);

    plant_authority_hold(&mut h, 3);
    h.advance(61_000);
    h.devices[dev].engine.fetch_forced = true;
    for _ in 0..8 {
        let step = h.drive(dev);
        assert!(
            matches!(step, Step::Wait(_)),
            "under coverage hold nothing may be asked: {step:?}"
        );
    }
    assert!(h.devices[dev].engine.history_authority_held());
    assert_eq!(h.counts[dev].puts, 0);
}

#[test]
fn c5_step5_9_without_history_head_5_1_through_5_5_behave_as_on_head() {
    {
        let (mut h, dev) = start();
        let path = "notes/HeadlessEdit.md";
        let (key, _) =
            plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"v10-body");
        h.drive(dev);
        let id = decode_id(key.id()).unwrap();
        h.devices[dev].engine.state.history.observe(
            id,
            &Stamp {
                counter: 12,
                device: device("dbbbbbbb"),
            },
        );
        assert!(!h.devices[dev].engine.has_history_heads());

        h.write(dev, path, b"headless-edit".to_vec(), Origin::Kalem);
        h.hint(dev, Hint::Hidden);
        h.advance(61_000);
        let step = h.drive(dev);
        assert!(matches!(step, Step::Wait(_)), "{step:?}");
        assert_eq!(
            h.counts[dev].puts, 1,
            "without heads, 5.1 pushes as on HEAD"
        );
    }

    {
        let (mut h, dev) = start();
        let path = "notes/HeadlessMissingTouched.md";
        let (key, _) =
            plant_remote_file_with_stamp(&mut h, path, 10, "dbbbbbbb", None, b"v10-body");
        h.drive(dev);
        let id = decode_id(key.id()).unwrap();
        h.devices[dev].engine.state.history.observe(
            id,
            &Stamp {
                counter: 12,
                device: device("dbbbbbbb"),
            },
        );
        assert!(!h.devices[dev].engine.has_history_heads());

        assert!(h.remote.server_delete(&key));
        h.write(dev, path, b"headless-touched".to_vec(), Origin::Kalem);
        refresh(&mut h, dev);
        h.advance(61_000);
        h.devices[dev].engine.fetch_forced = true;
        let step = h.drive(dev);
        assert!(matches!(step, Step::Wait(_)), "{step:?}");
        assert_eq!(
            h.counts[dev].puts, 1,
            "without heads, touched missing file auto-reuploads as on HEAD"
        );
    }

    {
        let (mut h, dev) = start();
        let hidden_key = h.key_of("notes/HeadlessHidden.md", None);
        let local_path = "notes/HeadlessLocal.md";
        let local_key = h.key_of(local_path, None);
        h.drive(dev);
        h.devices[dev].engine.state.history.observe(
            decode_id(hidden_key.id()).unwrap(),
            &Stamp {
                counter: 12,
                device: device("dbbbbbbb"),
            },
        );
        h.devices[dev].engine.state.history.observe(
            decode_id(local_key.id()).unwrap(),
            &Stamp {
                counter: 12,
                device: device("dbbbbbbb"),
            },
        );
        assert!(!h.devices[dev].engine.has_history_heads());

        assert_eq!(h.devices[dev].engine.status(&h.gov).hidden_rows, 0);
        h.write(dev, local_path, b"headless-create".to_vec(), Origin::Kalem);
        h.hint(dev, Hint::Hidden);
        h.advance(61_000);
        h.drive(dev);
        h.advance(61_000);
        h.drive(dev);
        assert_eq!(
            h.counts[dev].puts, 1,
            "without heads, local create proceeds as on HEAD"
        );
        assert_eq!(h.devices[dev].engine.status(&h.gov).hidden_rows, 0);
    }
}

const KNOWN_COPY_PATH: &str = "notes/KnownCopy.md";

fn present_rollback(with_head: bool, keep_local: bool) -> (Harness, usize, Key, Version, Version) {
    let (mut h, dev) = start();
    let (key, installed) =
        plant_remote_file_with_stamp(&mut h, KNOWN_COPY_PATH, 12, "dbbbbbbb", None, b"known text");
    h.drive(dev);
    assert_eq!(h.saved_state(dev).entries[&key].version, installed);
    if with_head {
        plant_archive_witness(&mut h, 1, None, true, 12, 1, decode_id(key.id()).unwrap());
        refresh(&mut h, dev);
    }
    if !keep_local {
        h.delete(dev, KNOWN_COPY_PATH, Origin::Kalem);
    }
    let (_, served) =
        plant_remote_file_with_stamp(&mut h, KNOWN_COPY_PATH, 9, "dccccccc", None, b"served text");
    refresh(&mut h, dev);
    assert_eq!(h.saved_state(dev).entries[&key].stamp.counter, 12);
    assert_eq!(
        h.saved_state(dev).history.floors[&decode_id(key.id()).unwrap()].counter,
        12
    );
    assert_eq!(h.devices[dev].engine.has_history_heads(), with_head);
    assert_eq!(h.devices[dev].engine.history_hold(), None);
    assert_eq!(h.saved_state(dev).pending[&key].version, served);
    (h, dev, key, installed, served)
}

#[test]
fn c5_step6_1_known_copy_repairs_only_after_exact_reread() {
    assert_present_rollback_repairs(true);
}

#[test]
fn n1_history_off_below_floor_row_recovers_with_copy_and_conditioned_put() {
    assert_present_rollback_repairs(false);
}

fn assert_present_rollback_repairs(with_head: bool) {
    let (mut h, dev, key, installed, served) = present_rollback(with_head, true);
    let installed_stamp = h.saved_state(dev).entries[&key].stamp.clone();
    let gets = h.counts[dev].gets;
    h.advance(59_999);
    assert!(matches!(h.drive(dev), Step::Wait(_)));
    assert_eq!(h.counts[dev].gets, gets);
    assert_eq!(h.counts[dev].puts, 0);
    assert!(h.conflict_copies(dev).is_empty());
    assert_eq!(h.saved_state(dev).entries[&key].version, installed);

    h.advance(1);
    assert!(matches!(h.drive(dev), Step::Wait(_)));
    assert_eq!(
        h.counts[dev].gets,
        gets + 1,
        "exact reread of the present rollback"
    );
    assert_eq!(h.conflict_copies(dev), vec![b"served text".to_vec()]);
    assert_eq!(h.counts[dev].puts, 1);
    let write = h.remote.write_log().last().unwrap();
    assert_eq!(write.key, key);
    assert_eq!(write.cond, Cond::IfMatch(served));
    let Opened::File(file) = vault::open(&h.keys, &key, &write.bytes).unwrap() else {
        panic!("expected the known file");
    };
    assert_eq!(file.meta.base, Some(installed_stamp));
    assert_eq!(file.meta.stamp.counter, 13);
    assert_eq!(file.content.as_slice(), b"known text");
    assert_eq!(h.saved_state(dev).entries[&key].stamp, file.meta.stamp);
    assert_eq!(
        h.devices[dev].local.get(KNOWN_COPY_PATH),
        Some(b"known text".as_slice())
    );
    assert_live_pointers_read_back(&mut h, &[(&key, b"known text")]);
    h.advance(60_000);
    h.devices[dev].engine.fetch_forced = true;
    assert!(matches!(h.drive(dev), Step::Wait(_)));
    assert_eq!(h.counts[dev].puts, 1);
    assert_eq!(h.conflict_copies(dev), vec![b"served text".to_vec()]);
    assert!(!h.saved_state(dev).pending.contains_key(&key));
    assert!(!h.devices[dev].engine.key_notices.iter().any(|notice| {
        notice.key.as_ref() == Some(&key) && notice.kind == plan::KeyKind::OldCopy
    }));
}

#[test]
fn c5_step6_2_present_row_newer_than_ours_or_without_entry_waits_for_floor() {
    for has_entry in [true, false] {
        let (mut h, dev) = start();
        let key = h.key_of(KNOWN_COPY_PATH, None);
        if has_entry {
            plant_remote_file_with_stamp(
                &mut h,
                KNOWN_COPY_PATH,
                10,
                "dbbbbbbb",
                None,
                b"our older text",
            );
            h.drive(dev);
        }
        plant_archive_witness(&mut h, 1, None, true, 12, 1, decode_id(key.id()).unwrap());
        let (_, served) = plant_remote_file_with_stamp(
            &mut h,
            KNOWN_COPY_PATH,
            11,
            "dbbbbbbb",
            None,
            b"their newer text",
        );
        refresh(&mut h, dev);
        h.advance(60_000);
        h.devices[dev].engine.fetch_forced = true;
        assert!(matches!(h.drive(dev), Step::Wait(_)));
        assert_eq!(h.counts[dev].puts, 0);
        assert!(h.conflict_copies(dev).is_empty());
        let saved = h.saved_state(dev);
        assert_eq!(saved.pending[&key].version, served);
        assert_eq!(
            saved.entries.get(&key).map(|e| e.stamp.counter),
            has_entry.then_some(10)
        );
        assert_eq!(
            h.devices[dev].local.get(KNOWN_COPY_PATH),
            has_entry.then_some(b"our older text".as_slice())
        );
        assert!(h.devices[dev].engine.key_notices.iter().any(|notice| {
            notice.key.as_ref() == Some(&key) && notice.kind == plan::KeyKind::Deferred
        }));

        let (_, current) = plant_remote_file_with_stamp(
            &mut h,
            KNOWN_COPY_PATH,
            12,
            "dbbbbbbb",
            None,
            b"at the floor",
        );
        refresh(&mut h, dev);
        assert_eq!(h.saved_state(dev).entries[&key].version, current);
        assert_eq!(
            h.devices[dev].local.get(KNOWN_COPY_PATH),
            Some(b"at the floor".as_slice())
        );
        assert_eq!(h.counts[dev].puts, 0);
    }
}

#[test]
fn c5_step6_3_silent_incremental_feed_rereads_at_most_once_per_minute() {
    let (mut h, dev, key, installed, served) = present_rollback(true, false);
    let gets = h.counts[dev].gets;
    let cursor = h.saved_state(dev).cursor;
    assert!(cursor.is_some());
    for (elapsed, rereads) in [(59_999, 0), (1, 1), (59_999, 1), (1, 2)] {
        h.advance(elapsed);
        let lists = h.counts[dev].lists;
        h.devices[dev].engine.fetch_forced = true;
        assert!(matches!(h.drive(dev), Step::Wait(_)));
        assert!(h.counts[dev].lists > lists);
        let saved = h.saved_state(dev);
        assert_eq!(saved.cursor, cursor);
        assert_eq!(saved.entries[&key].version, installed);
        assert_eq!(saved.pending[&key].version, served);
        assert_eq!(
            h.counts[dev].gets,
            gets + rereads,
            "one exact GET per 60 s, elapsed={elapsed}, expected rereads={rereads}"
        );
        assert_eq!(h.counts[dev].puts, 0);
        assert!(h.conflict_copies(dev).is_empty());
    }
}

#[test]
fn c5_step6_4_history_off_rechecks_old_copy_at_60_seconds() {
    assert_honest_row_clears_old_copy_on_reread(false);
}

#[test]
fn n1_with_history_heads_honest_row_still_clears_old_copy_on_reread() {
    assert_honest_row_clears_old_copy_on_reread(true);
}

#[test]
fn c5_step6_5_seal_checks_unchanged_file_exemptions() {
    use plan::{Push, PushReason};

    let (mut h, dev) = start();
    let bytes = b"known text".to_vec();
    let (key, version) =
        plant_remote_file_with_stamp(&mut h, KNOWN_COPY_PATH, 12, "dbbbbbbb", None, &bytes);
    h.drive(dev);
    let engine = &mut h.devices[dev].engine;
    let stamp = engine.state.entries[&key].stamp.clone();
    for (reason, exempt) in [
        (PushReason::Edit, false),
        (PushReason::Create, false),
        (PushReason::Clash, false),
        (PushReason::Doubt, true),
        (PushReason::Repair, false),
        (PushReason::Place, false),
        (PushReason::KeepThem, true),
        (PushReason::Reupload, true),
    ] {
        let mut sending = crate::engine::Sending {
            epoch: None,
            observed_change: 0,
            push: Push {
                key: key.clone(),
                reason,
                cond: Cond::IfMatch(version.clone()),
                path: KNOWN_COPY_PATH.to_owned(),
                blake3: Some(B3::of(&bytes)),
                size: Some(bytes.len() as u64),
                ident: None,
                base: Some(stamp.clone()),
            },
            local_path: KNOWN_COPY_PATH.to_owned(),
            bytes: bytes.clone(),
            read: true,
            sent_path: String::new(),
            blob_bid: None,
            blob_done: true,
            sealed: None,
            sealed_is_blob: false,
            stamp: None,
            commit_emitted: false,
            after_412: None,
            upload: None,
        };
        assert_eq!(engine.seal_checks(&mut sending), exempt, "{reason:?}");
        assert_eq!(sending.sent_path, KNOWN_COPY_PATH);
    }
}

#[test]
fn c5_step6_6_own_version_at_floor_stays_quiet() {
    let (mut h, dev) = start();
    let (key, installed) =
        plant_remote_file_with_stamp(&mut h, KNOWN_COPY_PATH, 12, "dbbbbbbb", None, b"known text");
    h.drive(dev);
    plant_archive_witness(&mut h, 1, None, true, 12, 1, decode_id(key.id()).unwrap());
    refresh(&mut h, dev);
    assert!(h.devices[dev].engine.has_history_heads());
    assert_eq!(h.saved_state(dev).entries[&key].version, installed);
    assert_eq!(
        h.saved_state(dev).history.floors[&decode_id(key.id()).unwrap()].counter,
        12
    );
    let before = h.counts[dev];
    for elapsed in [10_000, 60_000, 60_000] {
        h.advance(elapsed);
        h.devices[dev].engine.fetch_forced = true;
        assert!(matches!(h.drive(dev), Step::Wait(_)));
        assert!(h.conflict_copies(dev).is_empty());
        assert!(
            !h.devices[dev]
                .engine
                .key_notices
                .iter()
                .any(|n| n.key.as_ref() == Some(&key))
        );
    }
    assert!(h.counts[dev].lists >= before.lists + 3);
    assert_eq!(h.counts[dev].gets, before.gets);
    assert_eq!(h.counts[dev].puts, 0);
}

fn serve_old_known_copy(with_head: bool) -> (Harness, usize, Key, Version, Version) {
    let (mut h, dev, key, _, served) = present_rollback(with_head, true);
    h.remote.set_list_lag(true);
    let (_, current) =
        plant_remote_file_with_stamp(&mut h, KNOWN_COPY_PATH, 12, "dbbbbbbb", None, b"known text");
    h.remote.set_serve_old(&key, true);
    (h, dev, key, served, current)
}

fn assert_honest_row_clears_old_copy_on_reread(with_head: bool) {
    let (mut h, dev, key, served, current) = serve_old_known_copy(with_head);
    assert!(h.devices[dev].engine.doubts.contains_key(&key));
    assert_eq!(h.saved_state(dev).pending[&key].version, served);
    h.advance(59_999);
    h.remote.set_serve_old(&key, false);
    h.remote.set_list_lag(false);
    h.advance(1);
    let gets = h.counts[dev].gets;
    h.devices[dev].engine.fetch_forced = true;
    assert!(matches!(h.drive(dev), Step::Wait(_)));
    assert_eq!(h.counts[dev].gets, gets + 1);
    assert_eq!(h.counts[dev].puts, 0);
    assert!(h.conflict_copies(dev).is_empty());
    assert_eq!(h.saved_state(dev).entries[&key].version, current);
    assert!(!h.devices[dev].engine.doubts.contains_key(&key));
    assert!(!h.saved_state(dev).pending.contains_key(&key));
}

#[test]
fn c5_step6_9_repair_descends_for_a_device_behind_the_floor() {
    let (mut h, dev) = start();
    let peer = h.add_device(false);
    let (key, peer_version) =
        plant_remote_file_with_stamp(&mut h, KNOWN_COPY_PATH, 10, "dbbbbbbb", None, b"peer text");
    h.drive(peer);
    let (_, known) = plant_remote_file_with_stamp(
        &mut h,
        KNOWN_COPY_PATH,
        12,
        "dbbbbbbb",
        Some(Stamp {
            counter: 10,
            device: device("dbbbbbbb"),
        }),
        b"known text",
    );
    h.drive(dev);
    assert_eq!(h.saved_state(dev).entries[&key].version, known);
    plant_archive_witness(&mut h, 1, None, true, 12, 1, decode_id(key.id()).unwrap());
    refresh(&mut h, dev);
    plant_remote_file_with_stamp(&mut h, KNOWN_COPY_PATH, 9, "dccccccc", None, b"served text");
    refresh(&mut h, peer);
    refresh(&mut h, dev);
    assert_eq!(h.saved_state(peer).entries[&key].version, peer_version);
    assert_eq!(
        h.saved_state(peer).history.floors[&decode_id(key.id()).unwrap()].counter,
        12
    );
    h.advance(60_000);
    h.devices[dev].engine.fetch_forced = true;
    assert!(matches!(h.drive(dev), Step::Wait(_)));
    let repaired = h.saved_state(dev).entries[&key].clone();

    refresh(&mut h, peer);
    assert_eq!(h.saved_state(peer).entries[&key].stamp.counter, 13);
    assert_eq!(h.saved_state(peer).entries[&key].version, repaired.version);
    assert_eq!(
        h.devices[peer].local.get(KNOWN_COPY_PATH),
        Some(b"known text".as_slice())
    );
    assert!(!h.devices[peer].engine.doubts.contains_key(&key));
    assert!(h.conflict_copies(peer).is_empty());
    assert_eq!(h.counts[peer].puts, 0);
}

#[test]
fn c5_step6_10_write_parked_rollback_waits_without_spinning() {
    for tomb in [false, true] {
        let (mut h, dev, key, installed, served) = if tomb {
            let (mut h, dev) = start();
            let (key, installed) =
                plant_remote_tomb_with_stamp(&mut h, KNOWN_COPY_PATH, 12, "dbbbbbbb", None);
            h.drive(dev);
            assert_eq!(h.saved_state(dev).entries[&key].base, Base::Tomb);
            plant_archive_witness(&mut h, 1, None, true, 12, 1, decode_id(key.id()).unwrap());
            refresh(&mut h, dev);
            let (_, served) = plant_remote_file_with_stamp(
                &mut h,
                KNOWN_COPY_PATH,
                9,
                "dccccccc",
                None,
                b"served text",
            );
            refresh(&mut h, dev);
            (h, dev, key, installed, served)
        } else {
            present_rollback(true, true)
        };
        let engine = &mut h.devices[dev].engine;
        engine.state.parked.insert(
            (key.clone(), crate::model::Lane::Writes),
            crate::state::Park {
                status: 403,
                max: None,
                app: engine.cfg.app_version.clone(),
            },
        );
        h.advance(60_000);
        h.devices[dev].engine.fetch_forced = true;
        let before = h.effect_counts[dev];
        assert!(matches!(h.drive_bounded(dev, 100), Step::Wait(_)));
        assert!(
            h.effect_counts[dev] - before < 100,
            "write park spun: tomb={tomb}"
        );
        assert_eq!(h.counts[dev].puts, 0);
        assert!(h.conflict_copies(dev).is_empty());
        let saved = h.saved_state(dev);
        assert_eq!(saved.entries[&key].version, installed);
        assert_eq!(saved.pending[&key].version, served);
        assert!(
            h.devices[dev]
                .engine
                .key_notices
                .iter()
                .any(|n| { n.key.as_ref() == Some(&key) && n.kind == plan::KeyKind::OldCopy })
        );
    }
}

#[test]
fn c5_step6_11_persistent_serve_old_refuses_one_repair_without_repeating_copies() {
    let (mut h, dev, key, served, current) = serve_old_known_copy(true);
    let installed = h.saved_state(dev).entries[&key].version.clone();
    let commits = h.remote.write_log().len();
    let gets = h.counts[dev].gets;
    h.advance(60_000);
    h.devices[dev].engine.fetch_forced = true;
    let mut refused = 0;
    let mut waited = false;
    for _ in 0..100 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(
            op @ RemoteOp::Put {
                key: sent, cond, ..
            },
        )) = &step
        {
            assert_eq!(sent, &key);
            assert_eq!(cond, &Cond::IfMatch(served.clone()));
            let reply = h.remote.exec_proven(op);
            assert!(matches!(reply.result, Ok(Reply::Precondition { .. })));
            let now = h.at();
            h.devices[dev].engine.finish_remote(now, reply);
            refused += 1;
        } else if let Some(terminal) = h.run_staged(dev, step) {
            assert!(matches!(terminal, Step::Wait(_)));
            waited = true;
            break;
        }
    }
    assert!(
        waited,
        "persistent serve-old round exceeded its effect bound"
    );
    assert!(h.counts[dev].gets > gets);
    assert_eq!(refused, 1);
    assert_eq!(h.remote.write_log().len(), commits);
    assert_eq!(h.saved_state(dev).entries[&key].version, installed);
    assert_eq!(h.conflict_copies(dev), vec![b"served text".to_vec()]);
    for _ in 0..3 {
        h.advance(60_000);
        h.devices[dev].engine.fetch_forced = true;
        assert!(matches!(h.drive_bounded(dev, 100), Step::Wait(_)));
        assert_eq!(
            h.counts[dev].puts, 0,
            "no additional PUT after the refused PUT"
        );
        assert_eq!(h.conflict_copies(dev), vec![b"served text".to_vec()]);
        assert_eq!(h.saved_state(dev).entries[&key].version, installed);
    }
    h.remote.set_serve_old(&key, false);
    assert!(matches!(
        h.remote.exec(&RemoteOp::Get { key }),
        Ok(Reply::Object { version, .. }) if version == current
    ));
}

#[test]
fn c5_step7_1_exhausted_clock_keeps_dues_and_allows_apply() {
    let (mut h, dev) = start();
    let max = crate::strict::INT_MAX;
    plant(&mut h, 1, None, true, max);
    h.drive(dev);
    assert_eq!(h.saved_state(dev).lamport, max);
    let previously_settled = h.devices[dev].engine.status(&h.gov).last_settled;
    drive_history_rounds(&mut h, dev);
    let quiet_settled = h.devices[dev].engine.status(&h.gov).last_settled;

    let pending = "notes/Unsent.md";
    h.devices[dev].engine.cfg.blob_threshold = 1;
    h.write(dev, pending, b"local text to keep".to_vec(), Origin::Kalem);
    h.hint(dev, Hint::Hidden);
    h.advance(61_000);
    let incoming = "notes/Incoming.md";
    let (key, version) =
        plant_remote_file_with_stamp(&mut h, incoming, 10, "dbbbbbbb", None, b"incoming text");
    let before = h.counts[dev];
    drive_history_rounds(&mut h, dev);

    assert_eq!(h.counts[dev].puts, before.puts);
    assert_eq!(h.counts[dev].uploads, before.uploads);
    assert!(h.counts[dev].gets > before.gets);
    assert_eq!(h.saved_state(dev).entries[&key].version, version);
    assert_eq!(
        h.devices[dev].local.get(incoming),
        Some(b"incoming text".as_slice())
    );
    assert_eq!(
        h.devices[dev].local.get(pending),
        Some(b"local text to keep".as_slice())
    );
    let engine = &h.devices[dev].engine;
    assert_eq!(
        engine.status(&h.gov).write_stop,
        Some(WriteStop::ClockExhausted)
    );
    assert!(
        engine
            .sched
            .due_paths(h.at())
            .iter()
            .any(|path| path == pending)
    );
    assert_eq!(
        engine.sched.due_at(pending),
        Some(0),
        "the immediate due survives"
    );
    assert_eq!(quiet_settled, previously_settled);
    assert_eq!(engine.status(&h.gov).last_settled, previously_settled);
    assert!(
        !engine.live_work_due(h.at(), &h.gov),
        "a due write must not spin"
    );
}

#[test]
fn c5_step7_2_exhaustion_survives_reopen_and_follows_the_device_floor() {
    let (mut h, dev) = start();
    let max = crate::strict::INT_MAX;
    plant(&mut h, 1, None, true, max);
    h.drive(dev);
    let device_floor = h.saved[dev].1;
    assert_eq!(device_floor, max);
    h.crash(dev);
    h.drive(dev);

    let (mut other, book) = start();
    let cfg = config(&other.devices[book].app);
    let current = &mut other.devices[book].engine;
    *current = Engine::new(
        current.state.clone(),
        device_floor,
        vault_keys(),
        current.bind.clone(),
        other.remote.caps(),
        cfg,
    )
    .unwrap();
    assert_eq!(current.state.lamport, max);

    for (h, dev) in [(&mut h, dev), (&mut other, book)] {
        let path = "notes/AfterReopen.md";
        h.write(dev, path, b"new local text".to_vec(), Origin::Kalem);
        h.hint(dev, Hint::Hidden);
        h.advance(61_000);
        drive_history_rounds(h, dev);
        assert_eq!(
            h.devices[dev].engine.status(&h.gov).write_stop,
            Some(WriteStop::ClockExhausted)
        );
        assert_eq!(h.counts[dev].puts, 0);
        assert_eq!(
            h.devices[dev].local.get(path),
            Some(b"new local text".as_slice())
        );
    }
    assert!(other.saved_state(book).history.heads.is_empty());
}

fn damaged_predecessor() -> (Harness, usize) {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 12);
    drive_history_rounds(&mut h, dev);
    let (damaged, _) = plant(&mut h, 2, Some(1), false, 13);
    assert!(h.remote.corrupt_at_rest(&damaged));
    drive_history_rounds(&mut h, dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    (h, dev)
}

#[test]
fn c5_step7_3_full_supersedes_a_damaged_head_on_warm_and_cold_readers() {
    let (mut h, warm) = damaged_predecessor();
    let cold = h.add_device(false);
    drive_history_rounds(&mut h, cold);
    assert_eq!(
        h.devices[cold].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    let floors = [
        h.saved_state(warm).history.floors,
        h.saved_state(cold).history.floors,
    ];
    let (_, repair) = plant(&mut h, 3, Some(2), true, 14);

    for (dev, before) in [warm, cold].into_iter().zip(floors) {
        drive_history_rounds(&mut h, dev);
        assert_eq!(h.devices[dev].engine.history_wait(), None);
        let history = h.saved_state(dev).history;
        assert_eq!(history.heads[&device("dbbbbbbb")].version, repair);
        assert_eq!(history.floors[&[1; 16]].counter, 14);
        assert_floors_monotonic(&before, &history.floors);
    }
}

#[test]
fn c5_step7_4_delta_cannot_skip_a_listed_damaged_head() {
    let (mut h, dev) = damaged_predecessor();
    plant(&mut h, 3, Some(1), false, 14);
    drive_history_rounds(&mut h, dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    let history = h.saved_state(dev).history;
    assert_eq!(history.heads[&device("dbbbbbbb")].evidence.key.counter(), 1);
    assert_eq!(history.floors[&[1; 16]].counter, 12);

    let delta = HistoryKey::new(device("dbbbbbbb"), 3).unwrap();
    assert!(history.segments.contains_key(&delta));
    let gets = h.counts[dev].gets;
    h.crash(dev);
    drive_history_rounds(&mut h, dev);
    assert_eq!(h.counts[dev].gets, gets);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    assert_eq!(h.saved_state(dev).history.floors[&[1; 16]].counter, 12);
}

#[test]
fn c5_step7_5_full_omitting_or_lowering_witness_keeps_reader_floors() {
    for (witness, counter, covers) in [
        ([2; 16], 14, false),
        ([1; 16], 11, false),
        ([1; 16], 12, true),
        ([1; 16], 14, true),
    ] {
        let (mut h, dev) = damaged_predecessor();
        let before = h.saved_state(dev).history.floors;
        let (key, version) = plant_archive_witness(&mut h, 3, Some(2), true, counter, 1, witness);
        let Ok(Reply::Object { body, .. }) = h.remote.exec(&RemoteOp::Get { key: key.clone() })
        else {
            panic!("fixture checkpoint must exist");
        };
        let key = HistoryKey::parse(key.as_str()).unwrap();
        let candidate = Manifest::open(&h.keys, &key, body.bytes()).unwrap();
        assert_eq!(candidate.materialize(None).unwrap().covers(&before), covers);

        drive_history_rounds(&mut h, dev);
        assert_eq!(h.devices[dev].engine.history_wait(), None);
        let history = h.saved_state(dev).history;
        assert_eq!(history.heads[&device("dbbbbbbb")].version, version);
        assert_floors_monotonic(&before, &history.floors);
        assert_eq!(
            history.floors[&[1; 16]].counter,
            if covers { counter } else { 12 }
        );
    }
}

#[test]
fn c5_step7_6_damaged_head_hold_survives_retry_restart_epoch_and_410() {
    let (mut h, dev) = damaged_predecessor();
    h.gov = Governor::with_policy(Policy::Hosted);
    let path = "notes/WaitingForRepair.md";
    h.write(dev, path, b"unpublished words".to_vec(), Origin::Kalem);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );

    h.hint(dev, Hint::Retry);
    drive_history_rounds(&mut h, dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );

    h.crash(dev);
    drive_history_rounds(&mut h, dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );

    let epoch = h.devices[dev].engine.proof_epoch.clone();
    h.remote.bump_proof_epoch();
    drive_history_rounds(&mut h, dev);
    assert!(h.devices[dev].engine.epoch_held);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    h.advance(61_000);
    h.hint(dev, Hint::Retry);
    drive_history_rounds(&mut h, dev);
    assert_ne!(h.devices[dev].engine.proof_epoch, epoch);
    assert!(h.devices[dev].engine.epoch_confirmed);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );

    assert_eq!(h.devices[dev].engine.cursor_relist_at, None);
    h.remote.expire_cursors();
    drive_history_rounds(&mut h, dev);
    assert!(h.devices[dev].engine.cursor_relist_at.is_some());
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    assert_eq!(h.saved_state(dev).history.floors[&[1; 16]].counter, 12);
    assert!(!h.devices[dev].engine.history_authority_held());
    assert!(
        h.counts[dev].puts >= 1,
        "live edits still sync while History is damaged"
    );
    assert_eq!(
        h.remote_files().get(path).map(Vec::as_slice),
        Some(b"unpublished words".as_slice())
    );
    assert_eq!(
        h.devices[dev].local.get(path),
        Some(b"unpublished words".as_slice())
    );
}

const FORK_PATH: &str = "notes/Fork.md";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ForkCounts {
    applies: usize,
    copies: usize,
    puts: usize,
    gets: usize,
}

fn drive_counting(h: &mut Harness, dev: usize, key: &Key, bound: u64) -> (Step, ForkCounts) {
    let mut counts = ForkCounts::default();
    for _ in 0..bound {
        let staged = h.poll_step(dev);
        match &staged {
            Step::Io(Io::Local(crate::local::LocalOp::Apply(batch))) => {
                counts.applies += 1;
                counts.copies += batch
                    .ops
                    .iter()
                    .filter(|op| matches!(op, ApplyOp::Copy { .. }))
                    .count();
            }
            Step::Io(Io::Remote(RemoteOp::Put { key: sent, .. })) if sent == key => {
                counts.puts += 1;
            }
            Step::Io(Io::Remote(RemoteOp::Get { key: read })) if read == key => counts.gets += 1,
            _ => {}
        }
        if let Some(terminal) = h.run_staged(dev, staged) {
            return (terminal, counts);
        }
    }
    panic!("device {dev} did not reach a terminal within {bound} effects: {counts:?}");
}

struct Fork {
    h: Harness,
    a: usize,
    b: usize,
    key: Key,
    a_stamp: Stamp,
    b_version: Version,
    b_stamp: Stamp,
}

fn fork_setup() -> (Harness, usize, usize, Key, Stamp) {
    let (mut h, a) = start();
    let b = h.add_device(false);
    let (key, _) = plant_remote_file_with_stamp(&mut h, FORK_PATH, 5, "dbbbbbbb", None, b"at five");
    plant_remote_file_with_stamp(&mut h, "notes/Bump.md", 100, "dbbbbbbb", None, b"bump");
    let id = decode_id(key.id()).unwrap();
    plant_archive_witness(&mut h, 1, None, true, 5, 1, id);
    h.drive(a);
    h.drive(b);
    assert!(h.devices[a].engine.has_history_heads());
    assert!(h.devices[b].engine.has_history_heads());
    let snap = h.remote.snapshot_objects();

    h.write(b, "notes/Other.md", b"b other".to_vec(), Origin::Kalem);
    h.hint(b, Hint::Hidden);
    h.advance(61_000);
    h.drive(b);
    h.write(a, FORK_PATH, b"a newest text".to_vec(), Origin::Kalem);
    h.hint(a, Hint::Hidden);
    h.advance(61_000);
    h.drive(a);
    let a_stamp = h.saved_state(a).entries[&key].stamp.clone();
    assert!(a_stamp.counter > 100, "{a_stamp:?}");
    assert_eq!(
        h.devices[a].local.get(FORK_PATH),
        Some(b"a newest text".as_slice())
    );

    h.remote.restore_to(&snap, "r1");
    plant_archive_witness(&mut h, 2, None, true, 100, 1, id);
    (h, a, b, key, a_stamp)
}

fn b_uploads_older(h: &mut Harness, b: usize, key: &Key, b_deletes: bool) -> (Version, Stamp) {
    b_reaches_ask(h, b, key, b_deletes);
    b_answers_upload_older(h, b, key, b_deletes)
}

fn b_reaches_ask(h: &mut Harness, b: usize, key: &Key, b_deletes: bool) {
    let id = decode_id(key.id()).unwrap();
    let key = key.clone();
    refresh(h, b);
    h.hint(b, Hint::Retry);
    h.drive(b);
    refresh(h, b);
    assert_eq!(h.saved_state(b).entries[&key].stamp.counter, 5);
    assert_eq!(h.saved_state(b).history.floors[&id].counter, 100);
    if b_deletes {
        h.delete(b, FORK_PATH, Origin::Kalem);
    } else {
        h.write(b, FORK_PATH, b"b older text".to_vec(), Origin::Kalem);
    }
    h.hint(b, Hint::Hidden);
    h.advance(61_000);
    let mut asked = false;
    for _ in 0..3 {
        match h.drive(b) {
            Step::Ask(Ask::OlderCopy { key: asked_key, .. }) if asked_key == key => {
                asked = true;
                break;
            }
            _ => h.advance(61_000),
        }
    }
    assert!(asked, "B was never asked the older-copy question");
}

fn b_answers_upload_older(
    h: &mut Harness,
    b: usize,
    key: &Key,
    b_deletes: bool,
) -> (Version, Stamp) {
    let key = key.clone();
    assert!(
        h.devices[b]
            .engine
            .answer(AskId::OlderCopy(key.clone()), Choice::UploadOlder)
    );
    let puts = h.counts[b].puts;
    assert!(matches!(h.drive(b), Step::Wait(_)));
    assert_eq!(h.counts[b].puts, puts + 1);
    let write = h.remote.write_log().last().unwrap().clone();
    assert_eq!(write.key, key);
    let b_stamp = match crate::vault::open(&h.keys, &key, &write.bytes).unwrap() {
        Opened::File(file) => {
            assert!(!b_deletes);
            assert_eq!(file.meta.base.as_ref().map(|s| s.counter), Some(5));
            file.meta.stamp
        }
        Opened::Tomb(meta) => {
            assert!(b_deletes);
            assert_eq!(meta.base.as_ref().map(|s| s.counter), Some(5));
            meta.stamp
        }
    };
    let b_version = h.saved_state(b).entries[&key].version.clone();
    (b_version, b_stamp)
}

fn restored_fork(b_deletes: bool) -> Fork {
    let (mut h, a, b, key, a_stamp) = fork_setup();
    let (b_version, b_stamp) = b_uploads_older(&mut h, b, &key, b_deletes);
    assert!(
        b_stamp > a_stamp,
        "B {b_stamp:?} must be above A {a_stamp:?}"
    );
    Fork {
        h,
        a,
        b,
        key,
        a_stamp,
        b_version,
        b_stamp,
    }
}

fn a_meets_fork(f: &mut Fork) {
    let (h, a) = (&mut f.h, f.a);
    refresh(h, a);
    h.hint(a, Hint::Retry);
    h.drive(a);
    refresh(h, a);
    assert_eq!(h.saved_state(a).entries[&f.key].stamp, f.a_stamp);
    assert!(h.devices[a].engine.doubts.contains_key(&f.key));
}

#[test]
fn c5_step8a_1_fork_over_unchanged_file_sends_once_with_heads() {
    let mut f = restored_fork(false);
    a_meets_fork(&mut f);
    let (a, key) = (f.a, f.key.clone());
    let puts = f.h.counts[a].puts;

    f.h.advance(30_000);
    f.h.devices[a].engine.fetch_forced = true;
    let (step, before) = drive_counting(&mut f.h, a, &key, 200);
    assert!(matches!(step, Step::Wait(_)), "{step:?}");
    assert_eq!((before.copies, before.puts), (0, 0), "{before:?}");

    f.h.advance(31_000);
    f.h.devices[a].engine.fetch_forced = true;
    let (step, round) = drive_counting(&mut f.h, a, &key, 200);
    assert!(matches!(step, Step::Wait(_)), "{step:?}");
    assert_eq!(round.applies, 1, "{round:?}");
    assert_eq!(round.copies, 1, "{round:?}");
    assert_eq!(round.puts, 1, "{round:?}");
    assert_eq!(f.h.counts[a].puts, puts + 1);
    assert_eq!(f.h.conflict_copies(a), vec![b"b older text".to_vec()]);
    let write = f.h.remote.write_log().last().unwrap().clone();
    assert_eq!(write.key, key);
    assert_eq!(write.cond, Cond::IfMatch(f.b_version.clone()));
    let Opened::File(file) = crate::vault::open(&f.h.keys, &key, &write.bytes).unwrap() else {
        panic!("expected A's file");
    };
    assert_eq!(file.meta.base, Some(f.b_stamp.clone()));
    assert!(file.meta.stamp > f.b_stamp, "{:?}", file.meta.stamp);
    assert_eq!(file.content.as_slice(), b"a newest text");
    let saved = f.h.saved_state(a);
    assert_eq!(saved.entries[&key].stamp, file.meta.stamp);
    assert!(!saved.pending.contains_key(&key));
    assert!(!f.h.devices[a].engine.doubts.contains_key(&key));
    assert!(
        !f.h.devices[a]
            .engine
            .key_notices
            .iter()
            .any(|n| n.key.as_ref() == Some(&key))
    );

    let mut after = ForkCounts::default();
    for elapsed in [60_000, 60_000, 70_000] {
        f.h.advance(elapsed);
        f.h.devices[a].engine.fetch_forced = true;
        let (step, round) = drive_counting(&mut f.h, a, &key, 200);
        assert!(matches!(step, Step::Wait(_)), "{step:?}");
        after.applies += round.applies;
        after.copies += round.copies;
        after.puts += round.puts;
        after.gets += round.gets;
    }
    assert_eq!(after, ForkCounts::default());
    assert_eq!(f.h.conflict_copies(a), vec![b"b older text".to_vec()]);
}

#[test]
fn c5_step8a_2_the_device_behind_installs_the_repair_by_descent() {
    for mutant in [false, true] {
        let mut f = restored_fork(false);
        a_meets_fork(&mut f);
        let (a, b, key) = (f.a, f.b, f.key.clone());
        f.h.advance(61_000);
        f.h.devices[a].engine.fetch_forced = true;
        drive_counting(&mut f.h, a, &key, 200);
        let mut repaired = f.h.saved_state(a).entries[&key].clone();
        if mutant {
            let (_, version) = plant_remote_file_with_stamp(
                &mut f.h,
                FORK_PATH,
                repaired.stamp.counter + 1,
                "dbbbbbbb",
                Some(f.a_stamp.clone()),
                b"a newest text",
            );
            repaired.version = version;
        }
        let puts = f.h.counts[b].puts;
        refresh(&mut f.h, b);
        let (step, round) = drive_counting(&mut f.h, b, &key, 200);
        assert!(matches!(step, Step::Wait(_)), "{step:?}");
        if mutant {
            assert!(
                f.h.devices[b].engine.doubts.contains_key(&key),
                "a base B never saw must not descend for B"
            );
            continue;
        }
        assert_eq!(round.copies, 0);
        assert_eq!(f.h.counts[b].puts, puts);
        assert!(!f.h.devices[b].engine.doubts.contains_key(&key));
        assert!(f.h.conflict_copies(b).is_empty());
        assert_eq!(f.h.saved_state(b).entries[&key].version, repaired.version);
        assert_eq!(
            f.h.devices[b].local.get(FORK_PATH),
            Some(b"a newest text".as_slice())
        );
    }
}

#[test]
fn c5_step8a_4_tomb_fork_over_unchanged_file_sends_once_without_copy() {
    let mut f = restored_fork(true);
    a_meets_fork(&mut f);
    let (a, key) = (f.a, f.key.clone());
    f.h.advance(61_000);
    f.h.devices[a].engine.fetch_forced = true;
    let (step, round) = drive_counting(&mut f.h, a, &key, 200);
    assert!(matches!(step, Step::Wait(_)), "{step:?}");
    assert_eq!(round.copies, 0, "{round:?}");
    assert_eq!(round.puts, 1, "{round:?}");
    let write = f.h.remote.write_log().last().unwrap().clone();
    assert_eq!(write.cond, Cond::IfMatch(f.b_version.clone()));
    let Opened::File(file) = crate::vault::open(&f.h.keys, &key, &write.bytes).unwrap() else {
        panic!("expected A's file");
    };
    assert_eq!(file.meta.base, Some(f.b_stamp.clone()));
    assert_eq!(file.content.as_slice(), b"a newest text");
    assert!(f.h.conflict_copies(a).is_empty());
    for _ in 0..3 {
        f.h.advance(60_000);
        f.h.devices[a].engine.fetch_forced = true;
        let (_, round) = drive_counting(&mut f.h, a, &key, 200);
        assert_eq!((round.puts, round.copies), (0, 0), "{round:?}");
    }
}

#[test]
fn c5_step8a_5_step6_repair_refused_by_a_consented_upload_converges_through_the_fork() {
    let (mut h, a, b, key, a_stamp) = fork_setup();
    refresh(&mut h, a);
    h.hint(a, Hint::Retry);
    h.drive(a);
    refresh(&mut h, a);
    assert_eq!(h.saved_state(a).entries[&key].stamp, a_stamp);
    assert!(h.devices[a].engine.doubts.contains_key(&key));
    h.advance(61_000);
    b_reaches_ask(&mut h, b, &key, false);
    h.devices[a].engine.fetch_forced = true;
    let mut held = None;
    for _ in 0..200 {
        let staged = h.poll_step(a);
        if let Step::Io(Io::Remote(op @ RemoteOp::Put { key: sent, .. })) = &staged
            && sent == &key
        {
            held = Some(op.clone());
            break;
        }
        assert!(
            h.run_staged(a, staged).is_none(),
            "A ended its round without the repair PUT"
        );
    }
    let held = held.expect("A planned the step 6 repair PUT");
    let (b_version, b_stamp) = b_answers_upload_older(&mut h, b, &key, false);
    let reply = h.remote.exec_proven(&held);
    assert!(
        matches!(reply.result, Ok(Reply::Precondition { .. })),
        "{:?}",
        reply.result
    );
    let now = h.at();
    h.devices[a].engine.finish_remote(now, reply);
    let (_, rest) = drive_counting(&mut h, a, &key, 200);
    let mut puts = rest.puts;
    let mut copies = rest.copies;
    for _ in 0..4 {
        h.advance(61_000);
        h.devices[a].engine.fetch_forced = true;
        let (step, round) = drive_counting(&mut h, a, &key, 200);
        assert!(matches!(step, Step::Wait(_)), "{step:?}");
        puts += round.puts;
        copies += round.copies;
    }
    let saved = h.saved_state(a);
    assert!(!h.devices[a].engine.doubts.contains_key(&key));
    assert!(
        !h.devices[a].engine.stale_doubts.contains(&key),
        "STOP: A stays in the stale-doubt wait"
    );
    assert_eq!(puts, 1, "one stored PUT after the refused repair");
    let write = h.remote.write_log().last().unwrap().clone();
    assert_eq!(write.cond, Cond::IfMatch(b_version));
    let Opened::File(file) = crate::vault::open(&h.keys, &key, &write.bytes).unwrap() else {
        panic!("expected A's file");
    };
    assert_eq!(file.meta.base, Some(b_stamp));
    assert_eq!(file.content.as_slice(), b"a newest text");
    assert_eq!(saved.entries[&key].stamp, file.meta.stamp);
    assert!(!saved.pending.contains_key(&key));
    assert_eq!(copies, 1, "one Copy op after the refusal");
    let mut kept = h.conflict_copies(a);
    kept.sort();
    assert_eq!(kept, vec![b"at five".to_vec(), b"b older text".to_vec()]);
}

fn planted_fork(with_head: bool, exhausted: bool) -> (Harness, usize, Key) {
    let (mut h, a) = start();
    let (key, _) = plant_remote_file_with_stamp(&mut h, FORK_PATH, 5, "dbbbbbbb", None, b"at five");
    plant_remote_file_with_stamp(&mut h, "notes/Bump.md", 100, "dbbbbbbb", None, b"bump");
    if with_head {
        plant_archive_witness(&mut h, 1, None, true, 5, 1, decode_id(key.id()).unwrap());
    }
    h.drive(a);
    assert_eq!(h.devices[a].engine.has_history_heads(), with_head);
    h.write(a, FORK_PATH, b"a newest text".to_vec(), Origin::Kalem);
    h.hint(a, Hint::Hidden);
    h.advance(61_000);
    h.drive(a);
    let a_stamp = h.saved_state(a).entries[&key].stamp.clone();
    if exhausted {
        plant_remote_file_with_stamp(
            &mut h,
            "notes/Max.md",
            crate::strict::INT_MAX,
            "dbbbbbbb",
            None,
            b"max",
        );
        refresh(&mut h, a);
        assert_eq!(h.saved_state(a).lamport, crate::strict::INT_MAX);
    }
    plant_remote_file_with_stamp(
        &mut h,
        FORK_PATH,
        a_stamp.counter + 1,
        "dccccccc",
        Some(Stamp {
            counter: 5,
            device: device("dbbbbbbb"),
        }),
        b"b older text",
    );
    refresh(&mut h, a);
    assert!(h.devices[a].engine.doubts.contains_key(&key));
    (h, a, key)
}

#[test]
fn c5_step8a_6_no_head_fork_over_unchanged_file_uploads_and_settles() {
    let (mut h, a, key) = planted_fork(false, false);
    assert!(!h.devices[a].engine.has_history_heads());
    let b_version = h.saved_state(a).pending[&key].version.clone();
    let b_stamp = Stamp {
        counter: h.saved_state(a).entries[&key].stamp.counter + 1,
        device: device("dccccccc"),
    };

    h.advance(61_000);
    h.devices[a].engine.fetch_forced = true;
    let (step, first) = drive_counting(&mut h, a, &key, 200);
    assert!(matches!(step, Step::Wait(_)), "{step:?}");
    assert_eq!(first.puts, 1, "no-head escalated Doubt must upload once");
    assert_eq!(first.copies, 1, "the other lineage is preserved once");

    let saved = h.saved_state(a);
    assert!(!h.devices[a].engine.doubts.contains_key(&key));
    assert!(!saved.pending.contains_key(&key));
    assert_eq!(h.conflict_copies(a), vec![b"b older text".to_vec()]);
    let write = h.remote.write_log().last().unwrap().clone();
    assert_eq!(write.cond, Cond::IfMatch(b_version));
    let Opened::File(file) = crate::vault::open(&h.keys, &key, &write.bytes).unwrap() else {
        panic!("expected A's file");
    };
    assert_eq!(file.meta.base, Some(b_stamp));
    assert_eq!(file.content.as_slice(), b"a newest text");
    assert_eq!(saved.entries[&key].stamp, file.meta.stamp);

    for _ in 0..3 {
        h.advance(61_000);
        h.devices[a].engine.fetch_forced = true;
        let (step, round) = drive_counting(&mut h, a, &key, 200);
        assert!(matches!(step, Step::Wait(_)), "{step:?}");
        assert_eq!((round.puts, round.copies), (0, 0), "{round:?}");
    }
}

#[test]
fn no_head_escalated_tomb_over_unchanged_file_uploads_and_settles() {
    let (mut h, a) = start();
    let (key, _) = plant_remote_file_with_stamp(&mut h, FORK_PATH, 5, "dbbbbbbb", None, b"at five");
    plant_remote_file_with_stamp(&mut h, "notes/Bump.md", 100, "dbbbbbbb", None, b"bump");
    h.drive(a);
    assert!(!h.devices[a].engine.has_history_heads());
    h.write(a, FORK_PATH, b"a newest text".to_vec(), Origin::Kalem);
    h.hint(a, Hint::Hidden);
    h.advance(61_000);
    h.drive(a);
    let a_stamp = h.saved_state(a).entries[&key].stamp.clone();
    let tomb_stamp = Stamp {
        counter: a_stamp.counter + 1,
        device: device("dccccccc"),
    };
    let (_, tomb_version) = plant_remote_tomb_with_stamp(
        &mut h,
        FORK_PATH,
        tomb_stamp.counter,
        "dccccccc",
        Some(Stamp {
            counter: 5,
            device: device("dbbbbbbb"),
        }),
    );
    refresh(&mut h, a);
    assert!(h.devices[a].engine.doubts.contains_key(&key));

    h.advance(61_000);
    h.devices[a].engine.fetch_forced = true;
    let (step, first) = drive_counting(&mut h, a, &key, 200);
    assert!(matches!(step, Step::Wait(_)), "{step:?}");
    assert_eq!(
        first.puts, 1,
        "no-head escalated Doubt over tomb uploads once"
    );
    assert_eq!(first.copies, 0);

    let saved = h.saved_state(a);
    assert!(!h.devices[a].engine.doubts.contains_key(&key));
    assert!(!saved.pending.contains_key(&key));
    let write = h.remote.write_log().last().unwrap().clone();
    assert_eq!(write.cond, Cond::IfMatch(tomb_version));
    let Opened::File(file) = crate::vault::open(&h.keys, &key, &write.bytes).unwrap() else {
        panic!("expected A's resurrected file");
    };
    assert_eq!(file.meta.base, Some(tomb_stamp));
    assert_eq!(file.content.as_slice(), b"a newest text");
    assert_eq!(saved.entries[&key].stamp, file.meta.stamp);

    for _ in 0..3 {
        h.advance(61_000);
        h.devices[a].engine.fetch_forced = true;
        let (step, round) = drive_counting(&mut h, a, &key, 200);
        assert!(matches!(step, Step::Wait(_)), "{step:?}");
        assert_eq!((round.puts, round.copies), (0, 0), "{round:?}");
    }
}

#[test]
fn no_head_stale_read_on_unchanged_file_does_not_store_noop_put() {
    let (mut h, a, key) = planted_fork(false, false);
    assert!(!h.devices[a].engine.has_history_heads());
    assert!(h.devices[a].engine.doubts.contains_key(&key));
    let a_stamp = h.saved_state(a).entries[&key].stamp.clone();
    h.remote.set_list_lag(true);
    plant_remote_file_with_stamp(
        &mut h,
        FORK_PATH,
        a_stamp.counter + 2,
        "dddddddd",
        Some(a_stamp),
        b"live newer text",
    );
    h.remote.set_serve_old(&key, true);
    let writes_before = h.remote.write_log().len();

    h.advance(61_000);
    h.devices[a].engine.fetch_forced = true;
    let (step, first) = drive_counting(&mut h, a, &key, 200);
    assert!(matches!(step, Step::Wait(_)), "{step:?}");
    assert_eq!(
        first.puts, 1,
        "escalated Doubt PUT must go out and hit 412 rather than drop at seal time"
    );
    assert_eq!(
        h.remote.write_log().len(),
        writes_before,
        "stale read 412 must not store a PUT over the live version"
    );
    assert!(h.devices[a].engine.stale_doubts.contains(&key));

    h.advance(61_000);
    h.devices[a].engine.fetch_forced = true;
    let (step, next) = drive_counting(&mut h, a, &key, 200);
    assert!(matches!(step, Step::Wait(_)), "{step:?}");
    assert_eq!((next.puts, next.copies), (0, 0), "{next:?}");
}

#[test]
fn no_head_fork_over_unchanged_blob_uploads_and_settles() {
    let (mut h, a) = start();
    let (key, _) = plant_remote_file_with_stamp(&mut h, FORK_PATH, 5, "dbbbbbbb", None, b"at five");
    plant_remote_file_with_stamp(&mut h, "notes/Bump.md", 100, "dbbbbbbb", None, b"bump");
    h.drive(a);
    assert!(!h.devices[a].engine.has_history_heads());
    let big = vec![b'A'; (h.devices[a].engine.cfg.blob_threshold as usize) + 64];
    h.write(a, FORK_PATH, big.clone(), Origin::Kalem);
    h.hint(a, Hint::Hidden);
    h.advance(61_000);
    h.drive(a);
    let a_stamp = h.saved_state(a).entries[&key].stamp.clone();
    let b_stamp = Stamp {
        counter: a_stamp.counter + 1,
        device: device("dccccccc"),
    };
    let (_, b_version) = plant_remote_file_with_stamp(
        &mut h,
        FORK_PATH,
        b_stamp.counter,
        "dccccccc",
        Some(Stamp {
            counter: 5,
            device: device("dbbbbbbb"),
        }),
        b"b older text",
    );
    refresh(&mut h, a);
    assert!(h.devices[a].engine.doubts.contains_key(&key));

    h.advance(61_000);
    h.devices[a].engine.fetch_forced = true;
    let (step, first) = drive_counting(&mut h, a, &key, 200);
    assert!(matches!(step, Step::Wait(_)), "{step:?}");
    assert_eq!(first.puts, 1, "no-head escalated blob Doubt uploads once");
    assert_eq!(first.copies, 1);

    let saved = h.saved_state(a);
    assert!(!h.devices[a].engine.doubts.contains_key(&key));
    assert!(!saved.pending.contains_key(&key));
    let write = h.remote.write_log().last().unwrap().clone();
    assert_eq!(write.cond, Cond::IfMatch(b_version));
    let Opened::File(file) = crate::vault::open(&h.keys, &key, &write.bytes).unwrap() else {
        panic!("expected A's blob pointer");
    };
    assert!(file.meta.blob.is_some());
    assert_eq!(file.meta.base, Some(b_stamp));
    assert_eq!(file.meta.blake3, B3::of(&big));
    assert_eq!(saved.entries[&key].stamp, file.meta.stamp);

    h.advance(61_000);
    h.devices[a].engine.fetch_forced = true;
    let (step, next) = drive_counting(&mut h, a, &key, 200);
    assert!(matches!(step, Step::Wait(_)), "{step:?}");
    assert_eq!((next.puts, next.copies), (0, 0), "{next:?}");
}

#[test]
fn c5_step8a_7_fork_with_sends_withheld_waits_without_spinning() {
    let (mut h, a, key) = planted_fork(true, true);
    for round_no in 0..3 {
        h.advance(61_000);
        h.devices[a].engine.fetch_forced = true;
        let (step, round) = drive_counting(&mut h, a, &key, 100);
        assert!(matches!(step, Step::Wait(_)), "round {round_no}: {step:?}");
        assert_eq!(
            round,
            ForkCounts {
                applies: 1,
                copies: 1,
                puts: 0,
                gets: 1,
            },
            "round {round_no}"
        );
    }
}

#[test]
fn t_c5_a_file_pause_on_a_segment_read_holds_its_key_for_the_servers_duration() {
    for wait in [1_000, 2 * 3_600_000] {
        let (mut h, dev) = start();
        h.drive(dev);
        plant(&mut h, 1, None, true, 11);
        h.ping(dev);
        h.advance(1_200);
        let mut held: Option<(crate::model::Key, u64)> = None;
        let mut again = None;
        for _ in 0..600 {
            let step = h.poll_step(dev);
            if let Step::Io(Io::Remote(op @ RemoteOp::Get { key })) = &step
                && key.as_str().starts_with("h/")
            {
                let now = h.at();
                match &held {
                    None => {
                        let fault = Err(Fault::Budget {
                            scope: BudgetScope::File,
                            wait: crate::remote::BudgetWait::For(wait),
                        });
                        h.gov.report_remote(now, op, &fault, &mut || 5);
                        h.devices[dev].engine.finish(now, Done::Remote(fault));
                        held = Some((key.clone(), now.as_u64()));
                        continue;
                    }
                    Some((first, at)) if first == key => {
                        again = Some(now.as_u64() - at);
                        break;
                    }
                    Some(_) => {}
                }
            }
            if let Some(Step::Wait(until)) = h.run_staged(dev, step) {
                let now = h.at().as_u64();
                let gap = until.map_or(60_000, |until| until.as_u64().saturating_sub(now));
                h.advance(gap.clamp(1, 60_000));
            }
        }
        let again = again.expect("the held segment is read again");
        assert!(
            (wait..=wait + 1_200).contains(&again),
            "wait {wait}: the segment was read again {again} ms after its file pause"
        );
    }
}

fn held_segment_run(stage: bool) -> (Option<u64>, usize, usize, Option<u64>) {
    let wait = 2 * 3_600_000 + 137_000;
    let (mut h, dev) = start();
    h.drive(dev);
    plant(&mut h, 1, None, true, 11);
    h.ping(dev);
    h.advance(1_200);
    let mut held: Option<(Key, u64)> = None;
    let (mut fetched, mut spins, mut again) = (None, 0, None);
    let (mut pinged, mut staged) = (false, 0);
    let mut saw_expiry_wake = false;
    let mut other_key: Option<Key> = None;
    let mut other_get_at: Option<u64> = None;
    let mut local_edit_key: Option<Key> = None;
    for _ in 0..3_000 {
        let step = h.poll_step(dev);
        let now = h.at().as_u64();
        if held.is_some()
            && matches!(step, Step::Wait(_))
            && matches!(
                h.devices[dev].engine.outstanding,
                Some(Outstanding::HistoryGet(_))
            )
        {
            staged += 1;
        }
        match (&step, &held) {
            (Step::Io(Io::Remote(op @ RemoteOp::Get { key })), None)
                if key.as_str().starts_with("h/") =>
            {
                let at = h.at();
                let fault = Err(Fault::Budget {
                    scope: BudgetScope::File,
                    wait: crate::remote::BudgetWait::For(wait),
                });
                if stage {
                    h.devices[dev].engine.hold_history_key(
                        at,
                        Key::parse_remote(key.as_str()).expect("a segment key"),
                        BudgetScope::File,
                        crate::remote::BudgetWait::For(wait),
                    );
                } else {
                    h.gov.report_remote(at, op, &fault, &mut || 5);
                    h.devices[dev].engine.finish(at, Done::Remote(fault));
                }
                held = Some((key.clone(), now));
                continue;
            }
            (Step::Wait(_), Some(_)) if !pinged => {
                pinged = true;
                let path = "research/Other.txt";
                let other = h.key_of(path, None);
                h.plant_file(&other, path, None, b"from the other device".to_vec());
                other_key = Some(other);
                let draft = "manuscript/Draft.md";
                let edit_key = h.key_of(draft, Some("draft-1"));
                h.write(
                    dev,
                    draft,
                    scene("draft-1", "safe local edit"),
                    Origin::Kalem,
                );
                local_edit_key = Some(edit_key);
                h.ping(dev);
                continue;
            }
            (Step::Io(Io::Remote(RemoteOp::Get { key })), Some((_, at)))
                if other_key.as_ref() == Some(key) && other_get_at.is_none() =>
            {
                other_get_at = Some(now - at);
            }
            (Step::Io(Io::Remote(RemoteOp::Put { key, .. })), Some((_, at)))
                if local_edit_key.as_ref() == Some(key) && now < at + wait =>
            {
                panic!(
                    "local edit published at {} ms into the held-head pause (E6 L2 authority must hold uploads)",
                    now - at
                );
            }
            (Step::Io(Io::Remote(RemoteOp::Get { key })), Some((first, at))) if key == first => {
                again = Some(now - at);
                let _ = h.run_staged(dev, step);
                break;
            }
            (
                Step::Io(Io::Remote(RemoteOp::List { .. } | RemoteOp::Changes { .. })),
                Some((_, at)),
            ) if fetched.is_none() => {
                fetched = Some(now - at);
            }
            (Step::Wait(Some(until)), Some((_, at)))
                if until.as_u64() <= now && now < at + wait =>
            {
                spins += 1;
            }
            _ => {}
        }
        if let Some(Step::Wait(until)) = h.run_staged(dev, step) {
            let now = h.at().as_u64();
            if let Some((_, at)) = &held {
                let expiry = at + wait;
                if now < expiry {
                    let until = until
                        .expect("held segment must advertise a concrete wake, never Wait(None)");
                    assert!(
                        until.as_u64() <= expiry,
                        "advertised wake {} is past segment pause expiry {} (by {} ms)",
                        until.as_u64(),
                        expiry,
                        until.as_u64() - expiry
                    );
                    if until.as_u64() == expiry {
                        saw_expiry_wake = true;
                    }
                    let gap = until.as_u64().saturating_sub(now).max(1);
                    h.advance(gap);
                    continue;
                }
            }
            let gap = until.map_or(1_200, |u| u.as_u64().saturating_sub(now).max(1));
            h.advance(gap);
        }
    }
    assert!(
        saw_expiry_wake,
        "engine must advertise the exact segment pause expiry wake"
    );
    let other_get = other_get_at.expect("other device's file was fetched during the pause");
    assert!(
        other_get < 60_000,
        "live download GET waited {other_get} ms behind the held segment"
    );
    let _ = local_edit_key.expect("local edit was planted");
    for _ in 0..400 {
        let step = h.poll_step(dev);
        if let Some(Step::Wait(until)) = h.run_staged(dev, step) {
            if h.remote_files().contains_key("manuscript/Draft.md")
                && h.local_files(dev).contains_key("research/Other.txt")
            {
                break;
            }
            let now = h.at().as_u64();
            let Some(until) = until else {
                break;
            };
            let gap = until.as_u64().saturating_sub(now).max(1);
            if gap > 60_000 {
                break;
            }
            h.advance(gap);
        }
    }
    assert_eq!(
        h.local_files(dev)
            .get("research/Other.txt")
            .map(Vec::as_slice),
        Some(b"from the other device".as_slice()),
        "other device's file must be installed once the head opens"
    );
    assert_eq!(
        h.remote_files()
            .get("manuscript/Draft.md")
            .map(Vec::as_slice),
        Some(scene("draft-1", "safe local edit").as_slice()),
        "local edit must upload automatically once the segment pause ends"
    );
    (fetched, spins, staged, again)
}

#[test]
fn t_fix1_a_held_segment_read_lets_live_sync_fetch_and_wakes_at_its_end() {
    let wait = 2 * 3_600_000 + 137_000;
    let (fetched, spins, staged, again) = held_segment_run(false);
    assert_eq!(
        staged, 0,
        "a held segment read stood staged after {staged} polls"
    );
    let fetched = fetched.expect("the live feed went");
    assert!(
        fetched < 60_000,
        "the feed waited {fetched} ms behind the held segment"
    );
    assert!(
        spins < 3,
        "{spins} wakes at once while the segment's pause stood"
    );
    let again = again.expect("the held segment is read again");
    assert_eq!(
        again, wait,
        "the segment must be read again right at pause expiry ({wait} ms), not {again} ms"
    );
}

#[test]
fn t_fix1_a_staged_segment_read_a_later_pause_holds_steps_aside() {
    let wait = 2 * 3_600_000 + 137_000;
    let (fetched, spins, _, again) = held_segment_run(true);
    let fetched = fetched.expect("the live feed went");
    assert!(
        fetched < 60_000,
        "the feed waited {fetched} ms behind the staged segment"
    );
    assert!(spins < 3, "{spins} wakes at once while the pause stood");
    let again = again.expect("the staged segment is read again");
    assert_eq!(
        again, wait,
        "the staged segment must retry right at pause expiry ({wait} ms), not {again} ms"
    );
}

#[test]
fn t_fix2_c1_repeated_unusable_file_pauses_on_segment_get_back_off_2_4_8s() {
    let (mut h, dev) = start();
    h.drive(dev);
    plant(&mut h, 1, None, true, 11);
    h.ping(dev);
    h.advance(1_200);

    let mut waits = Vec::new();
    let mut seg_key: Option<Key> = None;
    for _ in 0..400 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op @ RemoteOp::Get { key })) = &step
            && key.as_str().starts_with("h/")
        {
            seg_key = Some(key.clone());
            let at = h.at();
            let fault = Err(Fault::Budget {
                scope: BudgetScope::File,
                wait: crate::remote::BudgetWait::Unusable,
            });
            h.gov.report_remote(at, op, &fault, &mut || 5);
            h.devices[dev].engine.finish(at, Done::Remote(fault));
            let hold = h.devices[dev]
                .engine
                .history_budget_hold(at, key)
                .expect("unusable File pause holds the segment key");
            waits.push(hold.as_u64() - at.as_u64());
            if waits.len() == 1 {
                let path = "research/Other.txt";
                let other = h.key_of(path, None);
                h.plant_file(&other, path, None, b"unrelated".to_vec());
                h.ping(dev);
            }
            if waits.len() == 3 {
                let longer = at.as_u64() + 600_000;
                h.devices[dev].engine.hold_history_key(
                    at,
                    key.clone(),
                    BudgetScope::File,
                    crate::remote::BudgetWait::For(600_000),
                );
                h.devices[dev].engine.hold_history_key(
                    at,
                    key.clone(),
                    BudgetScope::File,
                    crate::remote::BudgetWait::Unusable,
                );
                assert_eq!(
                    h.devices[dev]
                        .engine
                        .history_budget_hold(at, key)
                        .map(|m| m.as_u64()),
                    Some(longer),
                    "shorter fallback must not shorten a standing hold"
                );
                break;
            }
            continue;
        }
        if let Some(Step::Wait(until)) = h.run_staged(dev, step) {
            let now = h.at().as_u64();
            let gap = until.map_or(1_000, |until| until.as_u64().saturating_sub(now));
            h.advance(gap.clamp(1, 10_000));
        }
    }
    assert!(seg_key.is_some(), "segment GET was attempted");
    assert_eq!(
        waits,
        vec![2_000, 4_000, 8_000],
        "unusable File pauses on segment GET must double 2 s, 4 s, 8 s"
    );
}
