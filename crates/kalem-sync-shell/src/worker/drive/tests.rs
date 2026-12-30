use super::*;

#[test]
fn c3b_ready_first_sync_takes_priority_over_a_history_get() {
    use crate::worker_tests::{RigOpts, book, rig, test_keys};
    use kalem_sync_engine::{
        gov::Policy,
        hist::HistoryKey,
        model::{Cursor, ProofEpoch, Version},
        remote::{Change, Listed, mem::MemRemote},
    };

    let rig = rig(RigOpts::default());
    let (tx, rx) = mpsc::channel();
    let lanes = Lanes {
        wake_tx: tx,
        out: Arc::new(Mutex::new(SyncSnapshot::not_started())),
        cancel: Arc::default(),
        phase: Arc::default(),
        account: Arc::new(Mutex::new(AccountSlot::Unread)),
        govs: rig.host.slot.govs(),
        driven: Arc::default(),
        active_bindings: Arc::default(),
        account_epoch: Arc::default(),
        lane: Arc::default(),
    };
    let mut worker = Worker::new(rig.host.start_parts(), rx, lanes, Arc::default(), 1);
    let (_history_dir, _, history_book, _) = book("History");
    let (_first_dir, _, first_book, _) = book("Download");
    let device = DeviceId::parse("abcdefgh").unwrap();
    let caps = MemRemote::hosted_with_epoch().caps();
    let governor = SharedGovernor::with_policy(Policy::Hosted);
    for (rpid, project, first_sync) in [
        ("history", history_book, false),
        ("download", first_book, true),
    ] {
        let shared = project.shared();
        worker.add_book(
            Arc::clone(&shared),
            Added {
                account: "account".into(),
                rpid: rpid.into(),
                key: None,
                saw_state: None,
            },
            false,
        );
        let persist: Persist = Box::new(|_, _| Ok(()));
        let driver = Driver::open_split(
            shared,
            fresh_state(device.clone()),
            0,
            test_keys(rpid),
            EngineBinding {
                remote_project_id: None,
                first_sync,
            },
            worker.doors.config(),
            caps,
            governor.clone(),
            persist,
            1,
        )
        .unwrap();
        let vault = worker.vaults.last_mut().unwrap();
        vault.driver = Some(driver);
        vault.wake = Wake::Now;
    }

    let now = worker.now();
    let history = worker.vaults[0].driver.as_mut().unwrap();
    let Next::Remote(RemoteOp::Changes { .. }) = history.next(now) else {
        panic!("the History vault starts with a live feed");
    };
    let key = Key::parse_remote(&HistoryKey::new(device, 1).unwrap().wire_key()).unwrap();
    history.finish_proven(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: ProofEpoch::parse("epoch"),
            result: Ok(Reply::Changes {
                items: vec![Change::Now(Listed {
                    key: key.clone(),
                    version: Version::new("v1".into()),
                    size: 1,
                    hash: Some([0; 32]),
                    parts: 1,
                })],
                cursor: Cursor::new("cut".into()),
                more: false,
            }),
            budget_key: None,
        },
    );
    assert!(matches!(history.next(now), Next::Remote(RemoteOp::Get { key: got }) if got == key));
    assert!(!history.live_work_due(now));
    assert_eq!(worker.due_vault(now), Some(1));
    worker.vaults[1].wake = Wake::Idle;
    assert_eq!(worker.due_vault(now), Some(0));
}

#[test]
fn every_vault_result_lands_on_its_feed() {
    use kalem_sync_engine::hosted::StopKind as EngineStop;
    let ok: Result<Reply, Fault> = Ok(Reply::Changes {
        cursor: kalem_sync_engine::model::Cursor::new("c".to_owned()),
        more: false,
        items: Vec::new(),
    });
    for (name, result) in [
        ("ok", ok),
        ("not_found", Err(Fault::NotFound)),
        ("stop", Err(Fault::Stop(EngineStop::Unauthorized))),
        ("too-old", Err(Fault::Stop(EngineStop::ClientTooOld))),
    ] {
        assert_eq!(Net::of_remote(&result, false), Net::Ok, "{name} clears");
        assert_eq!(
            Net::of_remote(&result, true),
            Net::Ok,
            "{name} clears, cancelled or not"
        );
    }
    for (name, result) in [
        ("lost", Err(Fault::Lost)),
        ("edge", Err(Fault::Edge)),
        ("busy", Err(Fault::Busy { retry_after: None })),
        ("refused-500", Err(Fault::Refused(500))),
        ("refused-502", Err(Fault::Refused(502))),
    ] {
        let result: Result<Reply, Fault> = result;
        assert_eq!(
            Net::of_remote(&result, false),
            Net::Lost,
            "{name} starts it"
        );
        assert_eq!(
            Net::of_remote(&result, true),
            Net::Quiet,
            "{name} holds it cancelled"
        );
    }
    let refused: Result<Reply, Fault> = Err(Fault::Refused(400));
    assert_eq!(
        Net::of_remote(&refused, false),
        Net::Quiet,
        "refused-400 holds"
    );
}

#[test]
fn a_local_epoch_refusal_leaves_network_status_alone() {
    for cancelled in [false, true] {
        assert_eq!(
            Net::of_remote(&Err(Fault::MissingWriteEpoch), cancelled),
            Net::Quiet
        );
    }
}

#[test]
fn every_flow_failure_lands_on_its_feed() {
    use kalem_sync_engine::hosted::StopKind as EngineStop;
    for (error, want) in [
        (FlowError::Timeout, Net::Lost),
        (FlowError::Network, Net::Lost),
        (FlowError::Transient, Net::Lost),
        (FlowError::Cancelled, Net::Quiet),
        (
            FlowError::Refused {
                retry_at: None,
                pace_only: false,
            },
            Net::Quiet,
        ),
        (FlowError::Stopped(EngineStop::Held), Net::Ok),
        (FlowError::Stopped(EngineStop::Unauthorized), Net::Ok),
        (FlowError::Failed { status: Some(200) }, Net::Quiet),
        (FlowError::Clash, Net::Ok),
        (FlowError::QuotaVaults, Net::Ok),
        (FlowError::UpdateKalem, Net::Ok),
    ] {
        assert_eq!(Worker::net_of_flow(&error), want);
    }
}

#[test]
fn only_read_only_held_and_too_old_recheck() {
    use kalem_sync_engine::hosted::StopKind as EngineStop;
    assert_eq!(
        recheck_kind(Some(EngineStop::ReadOnly)),
        Some(Recheck::Account),
        "402 rechecks the account"
    );
    assert_eq!(
        recheck_kind(Some(EngineStop::Held)),
        Some(Recheck::Account),
        "held rechecks the account"
    );
    assert_eq!(
        recheck_kind(Some(EngineStop::ClientTooOld)),
        Some(Recheck::Meta),
        "426 rechecks meta"
    );
    for stop in [None, Some(EngineStop::Unauthorized)] {
        assert_eq!(recheck_kind(stop), None, "{stop:?} sends nothing");
    }
}

#[test]
fn the_deleted_day_needs_a_401_past_the_cache() {
    let now = kalem_sync_engine::model::WallMillis::from_unix_ms(1_800_000_000_000);
    assert_eq!(
        deleted_on(&Some(SyncStop::Unauthorized), Some(1_700_000_000_000), now),
        Some(1_700_000_000_000)
    );
    assert_eq!(
        deleted_on(&Some(SyncStop::Unauthorized), Some(1_800_000_000_000), now),
        Some(1_800_000_000_000),
        "on the day counts as past"
    );
    for (stop, cached) in [
        (Some(SyncStop::Unauthorized), Some(1_800_000_000_001)),
        (Some(SyncStop::Unauthorized), None),
        (Some(SyncStop::ReadOnly), Some(1_700_000_000_000)),
        (Some(SyncStop::Held), Some(1_700_000_000_000)),
        (Some(SyncStop::ClientTooOld), Some(1_700_000_000_000)),
        (None, Some(1_700_000_000_000)),
        (None, None),
    ] {
        assert_eq!(
            deleted_on(&stop, cached, now),
            None,
            "{stop:?} reads ordinary"
        );
    }
}
