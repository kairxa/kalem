use super::*;
use crate::model::WallMillis;
use crate::state::history_damage::DamagedBackoff;

const WALL: u64 = 1_800_000_000_000;
const FIRST: u64 = 120_000;

fn sync_wall(h: &mut Harness, wall: u64) {
    h.gov.sync_wall(h.at(), WallMillis::from_unix_ms(wall));
}

fn writer() -> DeviceId {
    device("dbbbbbbb")
}

fn damage(h: &Harness, dev: usize) -> DamagedBackoff {
    h.saved_state(dev).history.damaged_backoff[&writer()].clone()
}

fn mismatch() -> (Harness, usize, Key) {
    let (mut h, dev) = start();
    sync_wall(&mut h, WALL);
    let (key, _) = plant(&mut h, 1, None, true, 11);
    h.remote.set_corrupt(&key, true);
    h.drive(dev);
    (h, dev, key)
}

#[test]
fn damage_backoff_counts_gets_at_each_elapsed_deadline_and_caps_at_one_hour() {
    let (mut h, dev, _) = mismatch();
    assert_eq!(h.counts[dev].gets, 2);
    for (retry, delay) in [
        FIRST, 240_000, 480_000, 960_000, 1_920_000, 3_600_000, 3_600_000,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(damage(&h, dev).delay_ms, delay);
        h.advance(delay - 1);
        h.drive(dev);
        let before = (retry + 1) * 2;
        assert_eq!(h.counts[dev].gets, before, "before deadline {retry}");
        h.advance(1);
        h.drive(dev);
        assert_eq!(h.counts[dev].gets, before + 2, "at deadline {retry}");
        assert_eq!(
            h.devices[dev].engine.history_wait(),
            Some(HistoryWait::Damaged)
        );
        assert!(!h.devices[dev].engine.history_authority_held());
    }
}

#[test]
fn damage_backoff_reopen_keeps_remaining_wait_on_a_new_elapsed_origin() {
    let (mut h, dev, _) = mismatch();
    let deadline = damage(&h, dev).retry_at_wall.unix_ms();
    h.advance(FIRST);
    h.drive(dev);
    assert_eq!(h.counts[dev].gets, 4);
    assert_eq!(damage(&h, dev).delay_ms, 240_000);
    let remaining = 150_000;
    h.now = 3_000;
    h.gov = Governor::new();
    sync_wall(&mut h, deadline + 240_000 - remaining);
    h.crash(dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    h.drive(dev);
    h.advance(remaining - 1);
    h.drive(dev);
    assert_eq!(h.counts[dev].gets, 4);
    h.advance(1);
    h.drive(dev);
    assert_eq!(h.counts[dev].gets, 6);
    assert_eq!(damage(&h, dev).delay_ms, 480_000);
}

#[test]
fn damage_backoff_clamps_a_reopen_after_wall_rewind_and_ignores_later_wall_steps() {
    let (mut h, dev, _) = mismatch();
    h.now = 0;
    h.gov = Governor::new();
    sync_wall(&mut h, WALL - 3_600_000);
    h.crash(dev);
    h.drive(dev);
    h.advance(FIRST - 1);
    sync_wall(&mut h, WALL + 3_600_000);
    h.drive(dev);
    assert_eq!(
        h.counts[dev].gets, 2,
        "a later wall jump must not shorten the elapsed wait"
    );
    h.advance(1);
    sync_wall(&mut h, WALL - 600_000);
    h.drive(dev);
    assert_eq!(
        h.counts[dev].gets, 4,
        "a later rewind must not postpone the clamped wait"
    );
}

#[test]
fn damage_backoff_clears_after_verified_read() {
    let (mut h, dev, key) = mismatch();
    h.remote.set_corrupt(&key, false);
    h.advance(FIRST);
    h.drive(dev);
    assert_eq!(h.counts[dev].gets, 3);
    assert!(h.saved_state(dev).history.damaged_backoff.is_empty());
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    h.crash(dev);
    h.advance(FIRST * 2);
    h.drive(dev);
    assert_eq!(h.counts[dev].gets, 3);
    assert_eq!(h.devices[dev].engine.history_wait(), None);
}

#[test]
fn damage_backoff_restarts_at_two_minutes_on_same_writer_boundary_change() {
    let (mut h, dev, _) = mismatch();
    h.advance(FIRST);
    h.drive(dev);
    assert_eq!(damage(&h, dev).delay_ms, FIRST * 2);
    let old = damage(&h, dev).boundary;
    let (replacement, _) = plant(&mut h, 2, Some(1), true, 12);
    h.remote.set_corrupt(&replacement, true);
    drive_history_rounds(&mut h, dev);
    assert_eq!(h.counts[dev].gets, 6);
    let reset = damage(&h, dev);
    assert_eq!(reset.delay_ms, FIRST);
    assert_ne!(reset.boundary, old);
    assert_eq!(reset.boundary.from.unwrap().counter(), 2);
}

#[test]
fn damage_backoff_retry_probes_now_and_resets_to_two_minutes() {
    let (mut h, dev, _) = mismatch();
    h.advance(FIRST);
    h.drive(dev);
    assert_eq!(damage(&h, dev).delay_ms, FIRST * 2);
    h.hint(dev, Hint::Retry);
    h.drive(dev);
    assert_eq!(h.counts[dev].gets, 6);
    assert_eq!(damage(&h, dev).delay_ms, FIRST);
}

#[test]
fn damage_backoff_survives_a_different_writers_checkpoint_without_an_extra_get() {
    let (mut h, dev, key) = mismatch();
    let first = damage(&h, dev);
    let peer = HistoryKey::new(device("dccccccc"), 1).unwrap();
    let (_, version) = plant_history_key(&mut h, peer.clone(), None, true, 12, 1, [2; 16]);
    h.ping(dev);
    h.advance(1_200);
    let (_, counts) = drive_counting(&mut h, dev, &key, 100);
    assert_eq!(counts.gets, 0);
    assert_eq!(damage(&h, dev), first);
    assert_eq!(
        h.saved_state(dev).history.heads[peer.device()].version,
        version
    );
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
}

#[derive(Clone, Copy, Debug)]
enum ProbeFault {
    Missing,
    Version,
    Parts,
}

fn staged_history_get(h: &mut Harness, dev: usize, key: &Key) -> bool {
    let mut refreshed = false;
    for _ in 0..100 {
        let step = h.poll_step(dev);
        match &step {
            Step::Io(Io::Remote(RemoteOp::Get { key: read })) if read == key => return refreshed,
            Step::Io(Io::Remote(RemoteOp::Changes { .. })) => refreshed = true,
            _ => {}
        }
        assert!(
            h.run_staged(dev, step).is_none(),
            "expected GET for {key:?}"
        );
    }
    panic!("no matching History GET");
}

fn reply_with_probe_fault(h: &mut Harness, dev: usize, key: &Key, fault: ProbeFault) {
    let op = RemoteOp::Get { key: key.clone() };
    let result = match fault {
        ProbeFault::Missing => Err(Fault::NotFound),
        ProbeFault::Version | ProbeFault::Parts => {
            let Ok(Reply::Object { body, version, .. }) = h.remote.exec(&op) else {
                panic!("advertised fixture object must exist");
            };
            let (version, parts) = match fault {
                ProbeFault::Version => (Version::new("outran-inventory".into()), 1),
                ProbeFault::Parts => (version, 2),
                ProbeFault::Missing => unreachable!(),
            };
            Ok(Reply::Object {
                version,
                parts,
                body,
            })
        }
    };
    let now = h.at();
    h.gov.report_remote(now, &op, &result, &mut || 5);
    h.devices[dev].engine.finish(now, Done::Remote(result));
}

#[test]
fn damage_requires_two_failed_gets_and_a_completed_refresh_for_the_exact_row() {
    for fault in [ProbeFault::Missing, ProbeFault::Version, ProbeFault::Parts] {
        let (mut h, dev) = start();
        let (key, _) = plant(&mut h, 1, None, true, 11);
        staged_history_get(&mut h, dev, &key);
        reply_with_probe_fault(&mut h, dev, &key, fault);
        assert_eq!(
            h.devices[dev].engine.history_wait(),
            Some(HistoryWait::Reading),
            "{fault:?}"
        );
        assert!(h.devices[dev].engine.history_read.needs_feed);
        assert!(staged_history_get(&mut h, dev, &key));
        reply_with_probe_fault(&mut h, dev, &key, fault);
        h.drive(dev);
        assert_eq!(
            h.devices[dev].engine.history_wait(),
            Some(HistoryWait::Damaged),
            "{fault:?}"
        );
        assert_eq!(damage(&h, dev).kind, BlockedHead::Unreadable);
    }
}

#[test]
fn damage_does_not_carry_a_failed_probe_across_a_replaced_row() {
    let (mut h, dev) = start();
    let (key, _) = plant(&mut h, 1, None, true, 11);
    staged_history_get(&mut h, dev, &key);
    reply_with_probe_fault(&mut h, dev, &key, ProbeFault::Missing);
    let (_, replacement) = plant(&mut h, 1, None, true, 12);
    assert!(staged_history_get(&mut h, dev, &key));
    reply_with_probe_fault(&mut h, dev, &key, ProbeFault::Missing);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Reading)
    );
    h.drive(dev);
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert_eq!(
        h.saved_state(dev).history.heads[&writer()].version,
        replacement
    );
}

#[test]
fn damage_does_not_confirm_a_transient_row_mismatch() {
    let (mut h, dev) = start();
    let (key, _) = plant(&mut h, 1, None, true, 11);
    staged_history_get(&mut h, dev, &key);
    h.remote.set_corrupt(&key, true);
    assert!(h.step(dev).is_none());
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Reading)
    );
    h.remote.set_corrupt(&key, false);
    h.drive(dev);
    assert!(h.devices[dev].engine.history_read.failed_probes.is_empty());
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert_eq!(h.counts[dev].gets, 2);
}

#[test]
fn damage_regression_probes_complete_inventory_without_getting_the_old_head() {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 11);
    let (tip, _) = plant(&mut h, 2, Some(1), true, 12);
    h.drive(dev);
    assert!(h.remote.server_delete(&tip));
    refresh(&mut h, dev);
    assert_eq!(damage(&h, dev).kind, BlockedHead::Regression);
    assert_eq!(
        h.saved_state(dev).history.heads[&writer()]
            .evidence
            .key
            .counter(),
        2
    );
    let gets = h.counts[dev].gets;
    h.advance(FIRST);
    let mut complete_feed = false;
    for _ in 0..100 {
        let step = h.poll_step(dev);
        assert!(!matches!(step, Step::Io(Io::Remote(RemoteOp::List { .. }))));
        complete_feed |= matches!(
            step,
            Step::Io(Io::Remote(RemoteOp::Changes { since: None, .. }))
        );
        if h.run_staged(dev, step).is_some() {
            break;
        }
    }
    assert!(
        complete_feed,
        "only a fresh complete inventory can reconfirm regression"
    );
    assert_eq!(damage(&h, dev).delay_ms, FIRST * 2);
    assert_eq!(h.counts[dev].gets, gets);
}

#[test]
fn damage_foreign_scope_retains_the_hold_without_regression_or_a_retry_timer() {
    let (mut h, dev) = start();
    let (tip, _) = plant(&mut h, 1, None, true, 11);
    h.drive(dev);
    let mut saved = h.saved_state(dev);
    saved
        .history
        .heads
        .get_mut(&writer())
        .unwrap()
        .evidence
        .scope = "foreign".into();
    h.saved[dev].0 = saved.to_json().into_bytes();
    h.crash(dev);
    assert!(h.remote.server_delete(&tip));
    refresh(&mut h, dev);
    let engine = &h.devices[dev].engine;
    assert_eq!(
        engine.history_read.blocked.get(&writer()),
        Some(&BlockedHead::ForeignScope)
    );
    assert_eq!(engine.history_wait(), Some(HistoryWait::Reading));
    assert!(engine.history_authority_held());
    assert!(engine.history_read.damage_retry_at.is_empty());
    assert!(h.saved_state(dev).history.damaged_backoff.is_empty());
}

#[test]
fn damage_recovery_field_ignores_invalid_entries_and_keeps_verified_evidence() {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 11);
    h.drive(dev);
    let (tip, _) = plant(&mut h, 2, Some(1), true, 12);
    h.remote.set_corrupt(&tip, true);
    refresh(&mut h, dev);
    let saved = h.saved_state(dev);
    let mut wire: serde_json::Value = serde_json::from_str(&saved.to_json()).unwrap();
    let entries = wire["historyRead"]["damagedBackoff"]
        .as_array_mut()
        .unwrap();
    entries.insert(0, serde_json::json!(["invalid device"]));
    let parsed = SyncState::parse(&serde_json::to_vec(&wire).unwrap()).unwrap();
    assert_eq!(
        parsed.history.damaged_backoff,
        saved.history.damaged_backoff
    );
    assert_eq!(parsed.history.floors, saved.history.floors);
    assert_eq!(parsed.history.heads[&writer()].evidence.key.counter(), 1);
}

#[test]
fn equivalent_head_rewrite_keeps_authority_after_a_nondefault_vault_reopens() {
    let mut h = Harness::new(true);
    h.remote = remote::mem::MemRemote::hosted_with_epoch();
    h.keys.rpid = "baaaaaaaaaaaaaaaaaaaaaaaaa".into();
    let dev = h.add_device(false);
    let (parent, _) = plant(&mut h, 1, None, true, 11);
    let (_, original) = plant(&mut h, 2, Some(1), false, 12);
    h.drive(dev);
    let mut state = h.saved_state(dev);
    assert_eq!(state.history.heads[&writer()].version, original);
    assert_eq!(state.history.floors[&[1; 16]].counter, 12);
    state.history.segments.clear();
    h.saved[dev].0 = state.to_json().into_bytes();

    assert!(h.remote.server_delete(&parent));
    let (_, rewritten) = plant(&mut h, 2, Some(1), true, 12);
    h.crash(dev);
    refresh(&mut h, dev);

    let engine = &h.devices[dev].engine;
    assert_eq!(engine.history_read.blocked.get(&writer()), None);
    assert_eq!(engine.history_hold(), None);
    let state = h.saved_state(dev);
    assert_eq!(state.history.heads[&writer()].version, rewritten);
    assert_eq!(state.history.floors[&[1; 16]].counter, 12);
    assert!(state.history.damaged_backoff.is_empty());
    assert!(state.cursor.is_some());
    assert_eq!(state.history.accepted_cursor, state.cursor);
}

#[test]
fn damage_contradiction_preserves_accepted_evidence_and_the_witness_floor() {
    let (mut h, dev) = start();
    let (_, accepted) = plant(&mut h, 1, None, true, 11);
    h.drive(dev);
    plant(&mut h, 1, None, true, 12);
    drive_history_rounds(&mut h, dev);
    let saved = h.saved_state(dev).history;
    assert_eq!(
        saved.damaged_backoff[&writer()].kind,
        BlockedHead::Contradiction
    );
    assert_eq!(saved.heads[&writer()].version, accepted);
    assert_eq!(saved.floors[&[1; 16]].counter, 11);
}

#[test]
fn damage_local_segment_read_failure_waits_without_classifying_damage() {
    let (mut h, dev) = start();
    plant(&mut h, 1, None, true, 11);
    h.drive(dev);
    plant(&mut h, 2, Some(1), false, 12);
    h.ping(dev);
    h.advance(1_200);
    for _ in 0..100 {
        let step = h.poll_step(dev);
        if matches!(
            step,
            Step::Io(Io::Local(LocalOp::History(HistoryIo::Read { .. })))
        ) {
            let now = h.at();
            h.devices[dev].engine.finish(
                now,
                Done::Local(Err(crate::local::LocalError::CheckpointFailed)),
            );
            let engine = &h.devices[dev].engine;
            assert_eq!(engine.history_wait(), Some(HistoryWait::Reading));
            assert!(engine.state.history.damaged_backoff.is_empty());
            assert!(
                matches!(h.poll_step(dev), Step::Wait(Some(at)) if at.as_u64() == now.as_u64() + 2_000)
            );
            h.advance(2_000);
            h.drive(dev);
            assert_eq!(h.devices[dev].engine.history_wait(), None);
            return;
        }
        assert!(h.run_staged(dev, step).is_none());
    }
    panic!("the reader must reopen its predecessor");
}

#[test]
fn deleted_never_accepted_writer_drops_damage_and_releases_authority() {
    let (mut h, dev) = start();
    sync_wall(&mut h, WALL);
    let accepted = HistoryKey::new(device("dbbbbbbb"), 1).unwrap();
    let orphan = HistoryKey::new(device("dccccccc"), 1).unwrap();
    plant_history_key(&mut h, accepted, None, true, 11, 1, [1; 16]);
    h.drive(dev);
    assert!(!h.devices[dev].engine.history_authority_held());

    let (orphan_wire, _) = plant_history_key(&mut h, orphan, None, true, 12, 1, [2; 16]);
    h.remote.set_corrupt(&orphan_wire, true);
    refresh(&mut h, dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    assert!(!h.devices[dev].engine.history_authority_held());
    assert!(
        h.saved_state(dev)
            .history
            .damaged_backoff
            .contains_key(&device("dccccccc"))
    );

    assert!(h.remote.server_delete(&orphan_wire));
    refresh(&mut h, dev);
    assert!(
        !h.devices[dev].engine.history_authority_held(),
        "deleting a never-accepted writer must release authority"
    );
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert!(h.saved_state(dev).history.damaged_backoff.is_empty());
    assert!(h.devices[dev].engine.history_read.blocked.is_empty());
    assert!(
        h.devices[dev]
            .engine
            .history_read
            .damage_retry_at
            .is_empty()
    );
    assert!(
        h.devices[dev].engine.history_wake(h.at(), &h.gov).is_none(),
        "no immediate wake once the orphan damage record is gone"
    );

    h.crash(dev);
    h.drive(dev);
    assert!(!h.devices[dev].engine.history_authority_held());
    assert!(h.saved_state(dev).history.damaged_backoff.is_empty());

    let mut saved = h.saved_state(dev);
    let boundary = crate::state::history_damage::DamageBoundary {
        from: None,
        digest: crate::model::B3::of(b"orphan-boundary"),
    };
    saved.history.damaged_backoff.insert(
        device("dccccccc"),
        DamagedBackoff::schedule(
            BlockedHead::Unreadable,
            boundary,
            WallMillis::from_unix_ms(WALL),
            None,
        ),
    );
    h.saved[dev].0 = saved.to_json().into_bytes();
    h.crash(dev);
    assert!(
        !h.devices[dev].engine.history_authority_held(),
        "reopening with a well-formed orphan damage record must drop it"
    );
    assert!(
        h.devices[dev]
            .engine
            .state
            .history
            .damaged_backoff
            .is_empty()
    );

    let accepted_wire =
        Key::parse_remote(&HistoryKey::new(device("dbbbbbbb"), 1).unwrap().wire_key()).unwrap();
    assert!(h.remote.server_delete(&accepted_wire));
    refresh(&mut h, dev);
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
    assert!(!h.devices[dev].engine.history_authority_held());
    assert_eq!(
        h.saved_state(dev).history.damaged_backoff[&device("dbbbbbbb")].kind,
        BlockedHead::Regression
    );
}

#[test]
fn regression_replay_defers_at_history_reserve_lets_foreground_run_and_finishes_next_day() {
    const DAY_MS: u64 = 86_400_000;
    let (mut h, dev) = start();
    h.gov = Governor::with_policy(crate::gov::Policy::Hosted);
    sync_wall(&mut h, WALL);
    plant(&mut h, 1, None, true, 11);
    let (tip, _) = plant(&mut h, 2, Some(1), true, 12);
    h.drive(dev);
    h.write(dev, "Note.md", b"before".to_vec(), Origin::Kalem);
    h.advance(11_000);
    h.drive(dev);
    assert!(h.remote.server_delete(&tip));
    refresh(&mut h, dev);
    assert_eq!(damage(&h, dev).kind, BlockedHead::Regression);
    assert_eq!(damage(&h, dev).delay_ms, FIRST);

    h.advance(FIRST);
    h.remote.set_page_len(1);
    let wall_now = WALL + FIRST;
    h.gov = Governor::with_policy(crate::gov::Policy::Hosted);
    sync_wall(&mut h, wall_now);
    let utc_day = wall_now / DAY_MS;
    h.gov.resume_day(h.at(), utc_day, 18_999);
    assert!(h.gov.history_read_wait(h.at(), 0).is_none());

    let mut saw_from_start = false;
    for _ in 0..20 {
        let step = h.poll_step(dev);
        match step {
            Step::Io(Io::Remote(RemoteOp::Changes { since: None, .. })) => {
                saw_from_start = true;
                assert!(h.run_staged(dev, step).is_none());
                break;
            }
            Step::Wait(_) => break,
            other => {
                assert!(h.run_staged(dev, other).is_none());
            }
        }
    }
    assert!(saw_from_start, "regression probe must start on page 1");
    assert!(
        h.gov.history_read_wait(h.at(), 0).is_some(),
        "page 1 must cross into the History reserve"
    );

    let history_wake = h.devices[dev].engine.history_wake(h.at(), &h.gov);
    let step = h.poll_step(dev);
    let Step::Wait(Some(wake)) = step else {
        panic!("expected Wait while regression probe is deferred, got {step:?}");
    };
    assert!(
        wake > h.at(),
        "deferred regression probe must not busy-wake"
    );
    let midnight = h.devices[dev]
        .engine
        .history_wake(h.at(), &h.gov)
        .expect("deferred regression probe must schedule a reserve-rollover wake");
    assert_eq!(
        midnight,
        h.gov
            .history_read_wait(h.at(), 0)
            .expect("reserve rollover deadline"),
        "history_wake must point to UTC midnight rollover (pre-defer={history_wake:?})"
    );
    assert_eq!(
        damage(&h, dev).delay_ms,
        FIRST,
        "deferred probe must not advance the regression backoff"
    );

    h.remote.set_page_len(100);
    h.ping(dev);
    h.advance(1_200);
    let mut foreground_fetch = false;
    for _ in 0..50 {
        let step = h.poll_step(dev);
        if matches!(
            step,
            Step::Io(Io::Remote(RemoteOp::Changes { since: Some(_), .. }))
        ) {
            foreground_fetch = true;
        }
        assert!(
            !matches!(
                step,
                Step::Io(Io::Remote(RemoteOp::Changes { since: None, .. }))
            ),
            "foreground poll must not restart from-start regression replay"
        );
        if h.run_staged(dev, step).is_some() {
            break;
        }
    }
    assert!(
        foreground_fetch,
        "foreground incremental fetch must run while regression probe is deferred"
    );

    let wait_ms = midnight.as_u64().saturating_sub(h.at().as_u64()) + 1_000;
    h.advance(wait_ms);
    assert!(h.gov.history_read_wait(h.at(), 0).is_none());
    let mut completed_from_start = false;
    for _ in 0..40 {
        let step = h.poll_step(dev);
        completed_from_start |= matches!(
            step,
            Step::Io(Io::Remote(RemoteOp::Changes { since: None, .. }))
        );
        if matches!(step, Step::Wait(until) if until.is_none_or(|at| at > h.at())) {
            break;
        }
        let _ = h.run_staged(dev, step);
    }
    assert!(
        completed_from_start,
        "regression probe must run from-start replay after day rollover"
    );
    assert_eq!(damage(&h, dev).delay_ms, FIRST * 2);
}

#[test]
fn damage_timer_does_not_wake_behind_no_resend_pause_and_resumes_on_update() {
    let (mut h, dev, key) = mismatch();
    h.devices[dev].engine.state.pause = Some(Pause::NoResend {
        status: 400,
        app: h.devices[dev].engine.cfg.app_version.clone(),
    });
    h.advance(FIRST + 1_000);
    assert_eq!(
        h.devices[dev].engine.history_wake(h.at(), &h.gov),
        None,
        "expired damage deadline must not wake while Pause::NoResend stands"
    );
    let step = h.poll_step(dev);
    assert!(
        matches!(step, Step::Wait(until) if until.is_none_or(|at| at > h.at())),
        "poll must sleep cleanly behind Pause::NoResend, got {step:?}"
    );

    h.remote.set_corrupt(&key, false);
    let now = h.at();
    h.devices[dev].engine.event(
        now,
        Event::AppUpdated {
            version: "2.0.0".into(),
        },
    );
    h.drive(dev);
    assert_eq!(h.devices[dev].engine.history_wait(), None);
    assert!(h.saved_state(dev).history.damaged_backoff.is_empty());
}

#[test]
fn reprobe_at_segment_cap_charges_only_incremental_space() {
    let (mut h, dev) = start();
    sync_wall(&mut h, WALL);
    let (_, accepted) = plant(&mut h, 1, None, true, 11);
    h.drive(dev);
    assert_eq!(
        h.saved_state(dev).history.heads[&writer()].version,
        accepted
    );

    let (wire, _) = plant(&mut h, 1, None, true, 12);
    drive_history_rounds(&mut h, dev);
    assert_eq!(damage(&h, dev).kind, BlockedHead::Contradiction);

    let key1 = HistoryKey::new(writer(), 1).unwrap();
    let row1 = h.devices[dev].engine.state.history.rows[&key1].clone();
    let filler_key = HistoryKey::new(device("deeeeeee"), 1).unwrap();
    let filler_row = HistoryRow {
        version: Version::new("filler".into()),
        hash: [9; 32],
        size: SEGMENT_CAP - row1.size,
    };
    {
        let hist = &mut h.devices[dev].engine.state.history;
        hist.segments.insert(key1.clone(), row1.clone());
        hist.segments.insert(filler_key.clone(), filler_row);
    }

    h.advance(FIRST);
    let mut saw_get = false;
    for _ in 0..40 {
        let step = h.poll_step(dev);
        if matches!(&step, Step::Io(Io::Remote(RemoteOp::Get { key })) if key == &wire) {
            saw_get = true;
            assert!(
                !h.devices[dev].engine.history_read.capacity,
                "same-size reprobe must not enter Capacity"
            );
            assert!(
                h.devices[dev]
                    .engine
                    .state
                    .history
                    .segments
                    .contains_key(&filler_key),
                "same-size reprobe must not evict unrelated cached segments"
            );
            assert!(
                !h.devices[dev].engine.history_read.sweep,
                "same-size reprobe must not schedule an eviction sweep"
            );
            break;
        }
        if h.run_staged(dev, step).is_some() {
            break;
        }
    }
    assert!(
        saw_get,
        "reprobe must issue a GET for the contradicting segment"
    );
}

#[test]
fn from_start_replay_folds_deleted_history_keys_without_overflow() {
    let (mut h, dev) = start();
    h.drive(dev);

    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.fetch = Some(FetchState::new(FetchMode::Changes, true));
    let device_id = writer();
    let mut items = Vec::with_capacity(ROW_LIMIT + 6);
    for counter in 1..=(ROW_LIMIT as u64 + 5) {
        let hkey = HistoryKey::new(device_id.clone(), counter).unwrap();
        let key = Key::parse_remote(&hkey.wire_key()).unwrap();
        items.push(remote::Change::Gone(key));
    }
    let live_key = Key::parse_remote(
        &HistoryKey::new(device_id, ROW_LIMIT as u64 + 10)
            .unwrap()
            .wire_key(),
    )
    .unwrap();
    items.push(remote::Change::Now(remote::Listed {
        key: live_key.clone(),
        version: Version::new("v-live".into()),
        hash: Some([7; 32]),
        parts: 1,
        size: 42,
    }));
    engine.complete_page(
        now,
        Ok(Reply::Changes {
            items,
            cursor: Cursor::new("c-fold".into()),
            more: true,
        }),
        false,
    );
    let fetch = engine.fetch.as_ref().expect("active fetch");
    assert!(
        !fetch.history_overflow,
        "complete-view deletions must fold instead of triggering ROW_LIMIT overflow"
    );
    assert_eq!(fetch.history_rows.len(), 1);
    assert!(fetch.history_rows.contains_key(&live_key));

    engine.fetch = Some(FetchState::new(FetchMode::Changes, false));
    engine.complete_page(
        now,
        Ok(Reply::Changes {
            items: vec![remote::Change::Gone(live_key.clone())],
            cursor: Cursor::new("c-inc".into()),
            more: true,
        }),
        false,
    );
    let inc = engine.fetch.as_ref().expect("incremental fetch");
    assert_eq!(inc.history_rows.get(&live_key), Some(&None));
}

#[test]
fn job2_live_sync_uploads_and_applies_verified_descendants_while_history_damaged() {
    let (mut h, a) = start();
    let b = h.add_device(false);
    let path = "manuscript/Chapter.md";
    h.write(a, path, scene("s1", "Opening line."), Origin::Kalem);
    h.advance(11_000);
    h.drive(a);
    h.drive(b);
    assert_eq!(h.local_files(b)[path], scene("s1", "Opening line."));

    let (bad, _) = plant(&mut h, 1, None, true, 11);
    h.remote.set_corrupt(&bad, true);
    refresh(&mut h, a);
    refresh(&mut h, b);
    for dev in [a, b] {
        assert_eq!(
            h.devices[dev].engine.history_wait(),
            Some(HistoryWait::Damaged)
        );
        assert!(!h.devices[dev].engine.history_authority_held());
    }

    h.write(
        a,
        path,
        scene("s1", "First edit under damage."),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.drive(a);
    refresh(&mut h, b);
    assert_eq!(
        h.local_files(b)[path],
        scene("s1", "First edit under damage.")
    );
    assert!(h.conflict_copies(b).is_empty());
    assert_eq!(
        h.devices[b].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );

    h.write(a, path, scene("s1", "Second edit."), Origin::Kalem);
    h.advance(11_000);
    h.drive(a);
    h.write(a, path, scene("s1", "Third edit."), Origin::Kalem);
    h.advance(11_000);
    h.drive(a);
    refresh(&mut h, b);
    assert_eq!(h.local_files(b)[path], scene("s1", "Third edit."));
    assert!(
        h.conflict_copies(b).is_empty(),
        "verified 2-edit descendant must apply with zero conflict copies"
    );
    assert_eq!(
        h.devices[b].engine.history_wait(),
        Some(HistoryWait::Damaged)
    );
}

#[test]
fn job2_suspect_returns_preserve_local_text_as_conflict_copies_and_converge() {
    use crate::meta::{FileMeta, RULE, TombMeta};
    use crate::model::{B3, Ident, Stamp};
    use crate::remote::{Cond, RemoteExec};

    #[derive(Clone, Copy, Debug)]
    enum Suspect {
        OlderBytes,
        HigherStampNullBase,
        HigherStampLowerBase,
        SameStampDifferingBytes,
        NullBaseTomb,
        SameStampSameBytesDifferentPath,
        SameBytesHigherStampAdopt,
        SameBytesLowerStampReject,
    }

    for case in [
        Suspect::OlderBytes,
        Suspect::HigherStampNullBase,
        Suspect::HigherStampLowerBase,
        Suspect::SameStampDifferingBytes,
        Suspect::NullBaseTomb,
        Suspect::SameStampSameBytesDifferentPath,
        Suspect::SameBytesHigherStampAdopt,
        Suspect::SameBytesLowerStampReject,
    ] {
        let (mut h, dev) = start();
        let path = "manuscript/Note.md";
        let ident = Ident::parse("s1note01").unwrap();
        let key = h.key_of(path, Some(ident.as_str()));
        let local_body = scene("s1note01", "Local text stays safe.");
        h.write(dev, path, local_body.clone(), Origin::Kalem);
        h.advance(11_000);
        h.drive(dev);
        h.write(dev, path, scene("s1note01", "Version two."), Origin::Kalem);
        h.advance(11_000);
        h.drive(dev);
        let kept_body = scene("s1note01", "Version two.");
        let entry = h.saved_state(dev).entries[&key].clone();
        assert!(entry.stamp.counter >= 2);

        let (bad, _) = plant(&mut h, 1, None, true, 11);
        h.remote.set_corrupt(&bad, true);
        refresh(&mut h, dev);
        assert_eq!(
            h.devices[dev].engine.history_wait(),
            Some(HistoryWait::Damaged)
        );
        assert!(h.devices[dev].engine.relying_on_damage_exception());

        let peer = device("dccccccc");
        let suspect_body = scene("s1note01", "Suspect remote text.");
        let sealed = match case {
            Suspect::NullBaseTomb => vault::seal_tomb(
                &h.keys,
                &key,
                &TombMeta {
                    path: path.into(),
                    stamp: Stamp {
                        device: peer,
                        counter: entry.stamp.counter + 5,
                    },
                    base: None,
                    ident: Some(ident.clone()),
                    rule: RULE,
                },
            )
            .unwrap(),
            _ => {
                let (remote_path, body, stamp, base) = match case {
                    Suspect::OlderBytes => (
                        path,
                        &suspect_body,
                        Stamp {
                            device: peer,
                            counter: entry.stamp.counter - 1,
                        },
                        None,
                    ),
                    Suspect::HigherStampNullBase => (
                        path,
                        &suspect_body,
                        Stamp {
                            device: peer,
                            counter: entry.stamp.counter + 5,
                        },
                        None,
                    ),
                    Suspect::HigherStampLowerBase => (
                        path,
                        &suspect_body,
                        Stamp {
                            device: peer,
                            counter: entry.stamp.counter + 5,
                        },
                        Some(Stamp {
                            device: entry.stamp.device.clone(),
                            counter: entry.stamp.counter - 1,
                        }),
                    ),
                    Suspect::SameStampDifferingBytes => {
                        (path, &suspect_body, entry.stamp.clone(), None)
                    }
                    Suspect::SameStampSameBytesDifferentPath => {
                        ("manuscript/Moved.md", &kept_body, entry.stamp.clone(), None)
                    }
                    Suspect::SameBytesHigherStampAdopt => (
                        path,
                        &kept_body,
                        Stamp {
                            device: peer,
                            counter: entry.stamp.counter + 3,
                        },
                        None,
                    ),
                    Suspect::SameBytesLowerStampReject => (
                        path,
                        &kept_body,
                        Stamp {
                            device: peer,
                            counter: entry.stamp.counter - 1,
                        },
                        None,
                    ),
                    Suspect::NullBaseTomb => unreachable!(),
                };
                vault::seal_file(
                    &h.keys,
                    &key,
                    &FileMeta {
                        path: remote_path.into(),
                        stamp,
                        base,
                        size: body.len() as u64,
                        blake3: B3::of(body),
                        deflate: false,
                        blob: None,
                        ident: Some(ident.clone()),
                        rule: RULE,
                    },
                    body,
                )
                .unwrap()
            }
        };
        let put = h.remote.exec(&RemoteOp::Put {
            key: key.clone(),
            cond: Cond::IfMatch(entry.version.clone()),
            body: sealed,
            epoch: None,
        });
        assert!(matches!(put, Ok(Reply::Stored { .. })), "{case:?}");

        refresh(&mut h, dev);
        assert_eq!(
            h.local_files(dev).get(path),
            Some(&kept_body),
            "{case:?}: local text must never be overwritten before recheck"
        );
        h.advance(61_000);
        h.drive(dev);
        assert_eq!(
            h.local_files(dev).get(path),
            Some(&kept_body),
            "{case:?}: local text and path must stay intact after recheck"
        );
        match case {
            Suspect::OlderBytes
            | Suspect::HigherStampNullBase
            | Suspect::HigherStampLowerBase
            | Suspect::SameStampDifferingBytes => {
                assert_eq!(
                    h.conflict_copies(dev).len(),
                    1,
                    "{case:?}: must keep exactly one visible conflict copy"
                );
                assert!(
                    h.saved_state(dev).entries[&key].stamp > entry.stamp,
                    "{case:?}: must converge by reuploading local text above served version"
                );
            }
            Suspect::NullBaseTomb
            | Suspect::SameStampSameBytesDifferentPath
            | Suspect::SameBytesLowerStampReject => {
                assert_eq!(
                    h.conflict_copies(dev).len(),
                    0,
                    "{case:?}: no duplicate conflict copy for tomb or identical bytes"
                );
                assert!(
                    h.saved_state(dev).entries[&key].stamp > entry.stamp,
                    "{case:?}: must converge by reuploading local state"
                );
            }
            Suspect::SameBytesHigherStampAdopt => {
                assert_eq!(
                    h.conflict_copies(dev).len(),
                    0,
                    "{case:?}: identical bytes at higher stamp adopt silently with zero copies"
                );
                assert_eq!(
                    h.saved_state(dev).entries[&key].stamp.counter,
                    entry.stamp.counter + 3
                );
            }
        }
    }
}

#[test]
fn job2_authority_stays_held_when_combined_with_needs_update_budget_foreign_or_capacity() {
    let (mut h, dev) = start();
    let (bad, _) = plant(&mut h, 1, None, true, 11);
    h.remote.set_corrupt(&bad, true);
    plant_newer_head_for(&mut h, device("dccccccc"), 1);
    refresh(&mut h, dev);
    assert!(h.devices[dev].engine.history_authority_held());
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::NeedsUpdate)
    );

    let (mut h, dev) = start();
    let (bad, _) = plant(&mut h, 1, None, true, 11);
    h.remote.set_corrupt(&bad, true);
    refresh(&mut h, dev);
    assert!(!h.devices[dev].engine.history_authority_held());
    let (other, _) = plant_history_key(
        &mut h,
        HistoryKey::new(device("dccccccc"), 1).unwrap(),
        None,
        true,
        20,
        1,
        [2; 16],
    );
    h.ping(dev);
    h.advance(1_200);
    let mut paused = false;
    for _ in 0..80 {
        let step = h.poll_step(dev);
        if let Step::Io(Io::Remote(op @ RemoteOp::Get { key })) = &step
            && key == &other
        {
            let now = h.at();
            let fault = Err(Fault::Budget {
                scope: BudgetScope::File,
                wait: crate::remote::BudgetWait::For(300_000),
            });
            h.gov.report_remote(now, op, &fault, &mut || 5);
            h.devices[dev].engine.finish(now, Done::Remote(fault));
            paused = true;
            break;
        }
        if h.run_staged(dev, step).is_some() {
            break;
        }
    }
    assert!(paused);
    assert!(
        h.devices[dev].engine.history_authority_held(),
        "a paused History GET on another writer must keep authority held"
    );

    let (mut h, dev) = start();
    let (bad, _) = plant(&mut h, 1, None, true, 11);
    h.remote.set_corrupt(&bad, true);
    refresh(&mut h, dev);
    assert!(!h.devices[dev].engine.history_authority_held());
    h.devices[dev].engine.history_read.capacity = true;
    assert!(
        h.devices[dev].engine.history_authority_held(),
        "capacity hold must keep authority held even alongside damage"
    );
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Capacity),
        "capacity hold must surface Capacity instead of Damaged"
    );

    let (mut h, dev) = start();
    let (bad, _) = plant(&mut h, 1, None, true, 11);
    h.remote.set_corrupt(&bad, true);
    let foreign_writer = device("dccccccc");
    let (foreign_tip, _) = plant_history_key(
        &mut h,
        HistoryKey::new(foreign_writer.clone(), 1).unwrap(),
        None,
        true,
        15,
        1,
        [3; 16],
    );
    refresh(&mut h, dev);
    assert!(!h.devices[dev].engine.history_authority_held());
    let mut saved = h.saved_state(dev);
    saved
        .history
        .heads
        .get_mut(&foreign_writer)
        .unwrap()
        .evidence
        .scope = "foreign".into();
    h.saved[dev].0 = saved.to_json().into_bytes();
    h.crash(dev);
    assert!(h.remote.server_delete(&foreign_tip));
    refresh(&mut h, dev);
    assert!(
        h.devices[dev].engine.history_authority_held(),
        "ForeignScope must keep authority held alongside damage"
    );
    assert_eq!(
        h.devices[dev].engine.history_wait(),
        Some(HistoryWait::Reading),
        "ForeignScope hold must not report Damaged while uploads wait"
    );
}

#[test]
fn job2_healthy_lower_stamp_same_bytes_and_damaged_dirty_churn_and_older_copy() {
    use crate::meta::{FileMeta, RULE};
    use crate::model::{B3, Ident, Stamp};
    use crate::remote::{Cond, RemoteExec};

    let (mut h, dev) = start();
    let path = "manuscript/Healthy.md";
    let ident = Ident::parse("s1hlth01").unwrap();
    let key = h.key_of(path, Some(ident.as_str()));
    h.write(dev, path, scene("s1hlth01", "v1"), Origin::Kalem);
    h.advance(11_000);
    h.drive(dev);
    let body = scene("s1hlth01", "v2");
    h.write(dev, path, body.clone(), Origin::Kalem);
    h.advance(11_000);
    h.drive(dev);
    let entry = h.saved_state(dev).entries[&key].clone();
    let lower = vault::seal_file(
        &h.keys,
        &key,
        &FileMeta {
            path: path.into(),
            stamp: Stamp {
                device: device("dccccccc"),
                counter: entry.stamp.counter - 1,
            },
            base: None,
            size: body.len() as u64,
            blake3: B3::of(&body),
            deflate: false,
            blob: None,
            ident: Some(ident.clone()),
            rule: RULE,
        },
        &body,
    )
    .unwrap();
    assert!(matches!(
        h.remote.exec(&RemoteOp::Put {
            key: key.clone(),
            cond: Cond::IfMatch(entry.version.clone()),
            body: lower,
            epoch: None,
        }),
        Ok(Reply::Stored { .. })
    ));
    refresh(&mut h, dev);
    assert_eq!(
        h.saved_state(dev).entries[&key].stamp,
        entry.stamp,
        "healthy mode must not adopt identical bytes at a lower stamp"
    );
    h.advance(61_000);
    h.drive(dev);
    assert!(h.conflict_copies(dev).is_empty());
    assert!(h.saved_state(dev).entries[&key].stamp > entry.stamp);

    let (mut h, dev) = start();
    let path = "manuscript/Dirty.md";
    let ident = Ident::parse("s1drty01").unwrap();
    let key = h.key_of(path, Some(ident.as_str()));
    h.write(dev, path, scene("s1drty01", "Initial."), Origin::Kalem);
    h.advance(11_000);
    h.drive(dev);
    let entry = h.saved_state(dev).entries[&key].clone();
    let (bad, _) = plant(&mut h, 1, None, true, 11);
    h.remote.set_corrupt(&bad, true);
    refresh(&mut h, dev);
    assert!(h.devices[dev].engine.relying_on_damage_exception());

    let dirty_body = scene("s1drty01", "Unsaved local edit.");
    h.write(dev, path, dirty_body.clone(), Origin::Kalem);
    let suspect_body = scene("s1drty01", "Suspect remote.");
    let seal_suspect = |h: &Harness| {
        vault::seal_file(
            &h.keys,
            &key,
            &FileMeta {
                path: path.into(),
                stamp: Stamp {
                    device: device("dccccccc"),
                    counter: entry.stamp.counter + 4,
                },
                base: None,
                size: suspect_body.len() as u64,
                blake3: B3::of(&suspect_body),
                deflate: false,
                blob: None,
                ident: Some(ident.clone()),
                rule: RULE,
            },
            &suspect_body,
        )
        .unwrap()
    };
    let s1 = seal_suspect(&h);
    assert!(matches!(
        h.remote.exec(&RemoteOp::Put {
            key: key.clone(),
            cond: Cond::IfMatch(entry.version.clone()),
            body: s1,
            epoch: None,
        }),
        Ok(Reply::Stored { .. })
    ));
    refresh(&mut h, dev);
    assert_eq!(h.local_files(dev).get(path), Some(&dirty_body));
    h.advance(61_000);
    h.drive(dev);
    assert_eq!(h.local_files(dev).get(path), Some(&dirty_body));
    assert_eq!(h.conflict_copies(dev).len(), 1);
    let converged_ver = h.saved_state(dev).entries[&key].version.clone();
    let s2 = seal_suspect(&h);
    assert!(matches!(
        h.remote.exec(&RemoteOp::Put {
            key: key.clone(),
            cond: Cond::IfMatch(converged_ver),
            body: s2,
            epoch: None,
        }),
        Ok(Reply::Stored { .. })
    ));
    refresh(&mut h, dev);
    h.advance(61_000);
    h.drive(dev);
    assert_eq!(h.local_files(dev).get(path), Some(&dirty_body));
    assert_eq!(
        h.conflict_copies(dev).len(),
        1,
        "ETag churn of the same suspect bytes must not duplicate the conflict copy"
    );
    assert!(h.saved_state(dev).entries[&key].stamp.counter > entry.stamp.counter + 4);
}
