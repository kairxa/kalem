use super::*;

#[test]
fn live_work_due_is_false_under_relist_paused_epoch_held_and_different_book() {
    use crate::engine::Pause;
    use crate::gov::Governor;
    use crate::model::Millis;

    let now = Millis::from_u64(600_000);
    let gov = Governor::new();
    let mut engine = bare_engine();
    assert!(engine.live_work_due(now, &gov));

    engine.relist_paused = true;
    assert!(!engine.live_work_due(now, &gov), "relist pace hold");
    engine.relist_paused = false;

    engine.state.pause = Some(Pause::DifferentBook);
    assert!(!engine.live_work_due(now, &gov), "wrong book");
    engine.state.pause = None;

    engine.persist_blocked = true;
    engine.persist_until = Some(now.as_u64() + 1);
    assert!(!engine.live_work_due(now, &gov), "persist backoff");
    engine.persist_until = Some(now.as_u64());
    assert!(engine.live_work_due(now, &gov), "persist is due");

    engine.hold_epoch(None);
    assert!(!engine.live_work_due(now, &gov), "epoch held");
    engine.stale_upload = Some("cleanup".to_owned());
    assert!(engine.live_work_due(now, &gov), "epoch cleanup is due");
}

#[test]
fn account_event_feeds_object_max_and_releases_parks() {
    use crate::hosted::account::account_from_text;
    let account = |max: u64| {
        account_from_text(
            &E3_ACCOUNT.replace("\"objectMax\":5066813", &format!("\"objectMax\":{max}")),
        )
        .expect("the fixture parses")
    };
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.remote.set_single_put_max(100);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "one refused PUT");
    let max = h.saved_state(a).parked.values().next().expect("parked").max;
    let held = max.expect("a 413 parks with a max");
    assert_eq!(h.devices[a].engine.cfg.object_max, None, "no max yet");
    h.remote.set_single_put_max(u64::MAX);
    let now = h.at();
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Account(account(held)));
    assert_eq!(
        h.devices[a].engine.cfg.object_max,
        Some(held),
        "the Account feeds the max"
    );
    h.advance(31_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 1, "at the max releases nothing");
    let now = h.at();
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Account(account(held + 1)));
    h.advance(31_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "no try past the known max");
    assert_eq!(h.saved_state(a).parked.len(), 1, "re-parked");
    let now = h.at();
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Account(account(1000)));
    h.advance(31_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "above the max releases");
}

#[test]
fn account_event_stores_notice_for_status() {
    use crate::hosted::account::{NoticeCode, account_from_text};
    let held = account_from_text(&E3_ACCOUNT.replace(
        "\"notice\":null",
        "\"notice\":{\"code\":\"held\",\"day\":\"2027-01-05\",\"actBy\":null}",
    ))
    .expect("the fixture parses");
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let now = h.at();
    assert_eq!(
        h.devices[a].engine.status(&h.gov).notice_code,
        None,
        "no Account yet"
    );
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Account(held));
    assert_eq!(
        h.devices[a].engine.status(&h.gov).notice_code,
        Some(NoticeCode::Held),
        "the held notice shows"
    );
    let clear = account_from_text(E3_ACCOUNT).expect("the fixture parses");
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Account(clear));
    assert_eq!(
        h.devices[a].engine.status(&h.gov).notice_code,
        None,
        "the latest Account wins"
    );
}

#[test]
fn meta_event_keeps_nothing() {
    use crate::hosted::Response;
    use crate::hosted::account::parse_meta;
    let meta = parse_meta(&Response::new(200, Vec::new(), E3_META.as_bytes().to_vec()))
        .expect("the fixture parses");
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let now = h.at();
    let before = h.devices[a].engine.status(&h.gov);
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Meta(meta));
    let after = h.devices[a].engine.status(&h.gov);
    assert_eq!(before, after, "Status stands");
    assert_eq!(h.devices[a].engine.cfg.object_max, None, "no max fed");
}

#[test]
fn status_shows_shared_stops() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    assert_eq!(
        h.devices[a].engine.status(&h.gov).stopped,
        None,
        "no stop yet"
    );
    let op = crate::remote::RemoteOp::Changes {
        since: None,
        prefix: crate::remote::Prefix::F,
    };
    let now = h.at();
    h.gov.report_remote(
        now,
        &op,
        &Err(crate::remote::Fault::Stop(
            crate::hosted::StopKind::ReadOnly,
        )),
        &mut || 20,
    );
    assert_eq!(
        h.devices[a].engine.status(&h.gov).stopped,
        Some(crate::hosted::StopKind::ReadOnly),
        "the shared stop shows"
    );
}

#[test]
fn cursor_410s_relist_without_pacing_under_e2() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    for _ in 0..2 {
        let lists = h.counts[a].lists;
        h.remote.expire_cursors();
        h.ping(a);
        h.advance(1_200);
        h.drive(a);
        assert!(
            h.counts[a].lists > lists,
            "the 410 relists under E2's policy"
        );
        assert!(
            !h.devices[a].engine.status(&h.gov).relist_paused,
            "no pause under E2's policy"
        );
    }
}

#[test]
fn second_410_within_the_hour_pauses_that_vault_only() {
    use crate::gov::Policy;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    let lists = h.counts[a].lists;
    h.remote.expire_cursors();
    h.ping(a);
    h.advance(1_200);
    h.drive(a);
    assert!(
        h.counts[a].lists > lists + 1,
        "the first 410 relists: the feed plus its listing"
    );
    assert!(
        !h.devices[a].engine.status(&h.gov).relist_paused,
        "no pause on the first 410"
    );
    let lists = h.counts[a].lists;
    h.remote.expire_cursors();
    h.ping(a);
    h.advance(1_200);
    h.drive(a);
    assert_eq!(
        h.counts[a].lists,
        lists + 1,
        "the second 410 sends its feed and pauses, with no relist"
    );
    let status = h.devices[a].engine.status(&h.gov);
    assert!(status.relist_paused, "the vault pauses");
    assert!(!status.epoch_held, "relist pause does not hold the epoch");
    h.advance(61_000);
    h.drive(a);
    assert_eq!(
        h.counts[a].lists,
        lists + 1,
        "the paused vault sends nothing more"
    );
    h.write(
        b,
        "manuscript/b.md",
        scene("s2scene2", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[b].puts, 1, "b's push lands");
    assert!(
        !h.devices[b].engine.status(&h.gov).relist_paused,
        "only the twice-410 vault pauses"
    );
    assert_eq!(h.counts[a].puts, 1, "a sends nothing while paused");
}

#[test]
fn relist_paused_lifts_on_retry_and_keeps_the_hourly_cap() {
    use crate::gov::Policy;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    for _ in 0..2 {
        h.remote.expire_cursors();
        h.ping(a);
        h.advance(1_200);
        h.settle();
    }
    let status = h.devices[a].engine.status(&h.gov);
    assert!(status.relist_paused, "the second 410 pauses");
    assert!(!status.epoch_held);
    let lists = h.counts[a].lists;
    h.hint(a, Hint::Retry);
    h.settle();
    assert!(
        h.devices[a].engine.status(&h.gov).relist_paused,
        "the cap still holds past Retry"
    );
    assert_eq!(
        h.counts[a].lists,
        lists + 1,
        "one feed, no relist within the hour"
    );
    h.advance(3_601_000);
    h.hint(a, Hint::Retry);
    h.settle();
    assert!(
        !h.devices[a].engine.status(&h.gov).relist_paused,
        "past the hour the relist goes"
    );
    assert!(
        h.counts[a].lists > lists + 1,
        "the relist lands past the hour"
    );
}

#[test]
fn relist_paused_lifts_on_app_update() {
    use crate::gov::Policy;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    for _ in 0..2 {
        h.remote.expire_cursors();
        h.ping(a);
        h.advance(1_200);
        h.settle();
    }
    assert!(
        h.devices[a].engine.status(&h.gov).relist_paused,
        "the second 410 pauses"
    );
    let lists = h.counts[a].lists;
    h.app_updated(a, "1.0.1");
    h.ping(a);
    h.advance(1_200);
    h.settle();
    assert!(
        !h.devices[a].engine.status(&h.gov).relist_paused,
        "the update lifts the pause"
    );
    assert!(
        h.counts[a].lists > lists,
        "the vault fetches again past the update"
    );
}

#[test]
fn relist_paused_lifts_on_restart_and_resets_the_bound() {
    use crate::gov::Policy;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    for _ in 0..2 {
        h.remote.expire_cursors();
        h.ping(a);
        h.advance(1_200);
        h.settle();
    }
    assert!(
        h.devices[a].engine.status(&h.gov).relist_paused,
        "the second 410 pauses"
    );
    h.crash(a);
    assert!(
        !h.devices[a].engine.status(&h.gov).relist_paused,
        "the restart lifts the pause"
    );
    let lists = h.counts[a].lists;
    h.ping(a);
    h.advance(1_200);
    h.settle();
    assert!(
        !h.devices[a].engine.status(&h.gov).relist_paused,
        "the restart resets the bound: this 410 relists"
    );
    assert!(
        h.counts[a].lists > lists + 1,
        "the feed plus its listing go"
    );
}

#[test]
fn an_interrupted_relist_is_not_a_second_410() {
    use crate::gov::Policy;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let lists = h.counts[a].lists;
    h.remote.expire_cursors();
    h.ping(a);
    h.advance(1_200);
    step_until(&mut h, a, |h| h.counts[a].lists > lists);
    h.remote.lose_replies(2);
    h.settle();
    for i in 0..4 {
        h.advance(120_000);
        h.ping(a);
        h.settle();
        assert!(
            !h.devices[a].engine.status(&h.gov).relist_paused,
            "round {i}: no pause without a completed relist"
        );
    }
    assert!(
        h.counts[a].lists >= lists + 2,
        "a relist completes on a following round"
    );
}

#[test]
fn relist_paused_and_epoch_held_report_and_clear_independently() {
    use crate::engine::{RoundKind, RoundStage};
    use crate::gov::Policy;

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let relist_dev = h.add_device(false);
    let epoch_dev = h.add_device(false);
    h.write(
        relist_dev,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.ping(epoch_dev);
    h.advance(1_200);
    h.settle();

    for _ in 0..2 {
        h.remote.expire_cursors();
        h.ping(relist_dev);
        h.advance(1_200);
        h.drive(relist_dev);
    }
    let relist_status = h.devices[relist_dev].engine.status(&h.gov);
    assert!(relist_status.relist_paused);
    assert!(!relist_status.epoch_held);
    assert_eq!(relist_status.stage, RoundStage::Idle);
    assert!(
        relist_status
            .notices
            .iter()
            .any(|notice| notice.kind == RoundKind::RelistPause)
    );

    h.remote.bump_proof_epoch();
    h.ping(epoch_dev);
    h.advance(1_200);
    h.drive(epoch_dev);
    let epoch_status = h.devices[epoch_dev].engine.status(&h.gov);
    assert!(epoch_status.epoch_held);
    assert!(!epoch_status.relist_paused);
    assert_eq!(epoch_status.stage, RoundStage::Idle);
    assert!(
        !epoch_status
            .notices
            .iter()
            .any(|notice| notice.kind == RoundKind::RelistPause)
    );

    h.app_updated(epoch_dev, "2.0.0");
    let after_update = h.devices[epoch_dev].engine.status(&h.gov);
    assert!(
        after_update.epoch_held,
        "app update must not clear a proof-epoch hold"
    );
    assert!(!after_update.relist_paused);

    h.hint(epoch_dev, Hint::Retry);
    h.drive(epoch_dev);
    let after_retry = h.devices[epoch_dev].engine.status(&h.gov);
    assert!(!after_retry.epoch_held);
    assert!(!after_retry.relist_paused);

    h.devices[relist_dev].engine.hold_epoch(None);
    let both = h.devices[relist_dev].engine.status(&h.gov);
    assert!(both.relist_paused);
    assert!(both.epoch_held);

    h.app_updated(relist_dev, "2.0.0");
    let only_epoch = h.devices[relist_dev].engine.status(&h.gov);
    assert!(
        !only_epoch.relist_paused,
        "app update clears relist_paused while both stand"
    );
    assert!(
        only_epoch.epoch_held,
        "app update leaves epoch_held standing while both stand"
    );
    assert!(
        !only_epoch
            .notices
            .iter()
            .any(|notice| notice.kind == RoundKind::RelistPause)
    );
    assert!(!h.devices[relist_dev].engine.live_work_due(h.at(), &h.gov));

    h.devices[relist_dev].engine.apply_retry();
    let cleared = h.devices[relist_dev].engine.status(&h.gov);
    assert!(!cleared.relist_paused);
    assert!(!cleared.epoch_held);
}
