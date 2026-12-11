use std::collections::{BTreeMap, BTreeSet};

use kalem_sync_engine::model::Millis;

use super::*;
use crate::core::IpcError;
use crate::core::error::ErrorKind;

const KEY_A: &str = "f/aaaaaaaaaaaaaaaaaaaaaaaaaa";
const KEY_B: &str = "b/bbbbbbbbbbbbbbbbbbbbbbbbba";

fn key(text: &str) -> Key {
    Key::parse(text).expect("a valid key")
}

struct Book;

impl SnapshotFacts for Book {
    fn display_name(&self, key: &Key) -> Option<String> {
        (key.as_str() == KEY_A).then(|| "Rooftop".to_owned())
    }
    fn node_id(&self, key: &Key) -> Option<String> {
        (key.as_str() == KEY_A).then(|| "k7f3q2xd".to_owned())
    }
    fn first_sync_cover(&self) -> SyncHistoryCover {
        SyncHistoryCover::Oversize { n: 2 }
    }
    fn bulk_details(&self) -> (Vec<String>, SyncBulkCounts) {
        (
            (1..=12).map(|n| format!("Scene {n}")).collect(),
            SyncBulkCounts {
                scenes: 11,
                folders: 1,
            },
        )
    }
}

fn wire(value: impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .unwrap()
        .as_str()
        .expect("a unit variant")
        .to_owned()
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn history_waits_and_provisional_cross_the_snapshot() {
    use kalem_sync_engine::engine::HistoryWait;

    for (history_wait, wire_wait, provisional) in [
        (None, serde_json::Value::Null, false),
        (
            Some(HistoryWait::Reading),
            serde_json::json!("reading"),
            true,
        ),
        (
            Some(HistoryWait::Damaged),
            serde_json::json!("damaged"),
            true,
        ),
        (
            Some(HistoryWait::NeedsUpdate),
            serde_json::json!("needs_update"),
            false,
        ),
        (
            Some(HistoryWait::Capacity),
            serde_json::json!("capacity"),
            false,
        ),
    ] {
        let status = Status {
            pause: None,
            state_not_saved: false,
            state_error: None,
            notices: Vec::new(),
            key_notices: Vec::new(),
            stopped: None,
            notice_code: None,
            relist_paused: false,
            epoch_held: false,
            history_hold: None,
            history_wait,
            history_repair: false,
            history_can_restart: false,
            provisional,
            write_stop: None,
            hidden_rows: 0,
            stage: RoundStage::Idle,
            counts: BTreeMap::new(),
            last_settled: None,
            local_pending: false,
            book_bytes: 0,
            history_inventory: Default::default(),
            history_publication: Default::default(),
            thinning_until: None,
        };
        let parts = status_parts(&status, SyncKeys::Ok, &Book, at_zero());
        let wire = serde_json::to_value(parts.vault).unwrap();
        assert_eq!(wire.get("history_wait"), Some(&wire_wait));
        assert_eq!(wire["provisional"], provisional);
        assert!(parts.stop.is_none());
    }
}

#[test]
fn every_round_kind_converts_to_its_own_name_and_home() {
    let all = [
        RoundKind::StaleVersion,
        RoundKind::OldCopy,
        RoundKind::Fetch412,
        RoundKind::KeyMissedFetch,
        RoundKind::FileStaleRescan,
        RoundKind::LostWriteResend,
        RoundKind::PushFailedRetry,
        RoundKind::ApplyFailedRetry,
        RoundKind::SealFailed,
        RoundKind::FailedApply,
        RoundKind::EdgePaused,
        RoundKind::WritesParked413,
        RoundKind::ReadsParkedUpdate,
        RoundKind::RelistPause,
        RoundKind::HistoryEvidenceCapacity,
    ];
    let mut names = BTreeSet::new();
    for kind in all {
        let notice = SyncRoundNotice::from_engine(&RoundNotice {
            kind,
            text: "t".into(),
        });
        assert_eq!(wire(notice.kind), snake(&format!("{kind:?}")));
        assert_eq!(notice.home, SyncHome::from_engine(kind.home()));
        assert_eq!(notice.text, "t");
        names.insert(wire(notice.kind));
    }
    assert_eq!(names.len(), all.len());
}

#[test]
fn every_key_kind_converts_to_its_own_name_and_home() {
    let all = [
        (KeyKind::HeldRewrite, "held_rewrite"),
        (KeyKind::HeldRewriteOwn, "held_rewrite_own"),
        (KeyKind::BrokenLocal, "broken_local"),
        (KeyKind::Unparseable, "unparseable"),
        (KeyKind::RepairedFromVault, "repaired_from_vault"),
        (KeyKind::UnsafeName, "unsafe_name"),
        (KeyKind::CaseTwins, "case_twins"),
        (KeyKind::FolderMerge, "folder_merge"),
        (KeyKind::RenamedToFree, "renamed_to_free"),
        (KeyKind::CaseFolder, "case_folder"),
        (KeyKind::HeldNormaliser, "held_normaliser"),
        (KeyKind::LockedPath, "locked_path"),
        (KeyKind::UnreadableFile, "unreadable_file"),
        (KeyKind::FrozenBehindHeld, "frozen_behind_held"),
        (KeyKind::OccupiedTarget, "occupied_target"),
        (KeyKind::ClaimWaitsHeld, "claim_waits_held"),
        (KeyKind::MergeWaitsHeld, "merge_waits_held"),
        (KeyKind::RenameWaitsHeld, "rename_waits_held"),
        (KeyKind::Unplaced, "unplaced"),
        (KeyKind::Deferred, "deferred"),
        (KeyKind::Shadowed, "shadowed"),
        (KeyKind::Unopenable, "unopenable"),
        (KeyKind::BlobParked, "blob_parked"),
        (KeyKind::ParkedSendsNothing, "parked_sends_nothing"),
        (KeyKind::DifferentBook, "different_book"),
        (KeyKind::RemoteLostObject, "remote_lost_object"),
        (KeyKind::KeptFileWaitsBytes, "kept_file_waits_bytes"),
        (KeyKind::StashToKept, "stash_to_kept"),
        (KeyKind::EditBeatDelete, "edit_beat_delete"),
        (KeyKind::KeptOverDelete, "kept_over_delete"),
        (KeyKind::KeptOursCopy, "kept_ours_copy"),
        (KeyKind::KeptSynced, "kept_synced"),
        (KeyKind::KeptOldId, "kept_old_id"),
        (KeyKind::ClaimWaitsLayout, "claim_waits_layout"),
        (KeyKind::RenameWaitsKey, "rename_waits_key"),
        (KeyKind::MergeWaitsBytes, "merge_waits_bytes"),
        (KeyKind::MergeWaitsParked, "merge_waits_parked"),
        (KeyKind::DeleteWaitsBehind, "delete_waits_behind"),
        (KeyKind::ContradictedWaitsFetch, "contradicted_waits_fetch"),
        (KeyKind::StashHome, "stash_home"),
        (KeyKind::PlacedAfterGrace, "placed_after_grace"),
        (KeyKind::IdentJoined, "ident_joined"),
        (KeyKind::UploadedAgain, "uploaded_again"),
        (KeyKind::FirstSyncInfo, "first_sync_info"),
        (KeyKind::OldCopy, "old_copy"),
        (KeyKind::FirstSyncProtection, "first_sync_protection"),
        (KeyKind::FailedApply, "failed_apply"),
        (KeyKind::NeedsUpdate, "needs_update"),
        (KeyKind::HistoryWait, "history_wait"),
        (KeyKind::OlderCopy, "older_copy"),
    ];
    let mut names = BTreeSet::new();
    for (kind, name) in all {
        let notice = key_notice(&plan::Notice::new(None, kind, "t".into()), &Book);
        assert_eq!(wire(notice.kind), name);
        assert_eq!(notice.home, SyncHome::from_engine(kind.home()));
        names.insert(name);
    }
    assert_eq!(names.len(), all.len());
}

#[test]
fn homes_stops_stages_and_notice_codes_keep_their_names() {
    for (home, name) in [
        (Home::LogOnly, "log_only"),
        (Home::Row, "row"),
        (Home::Toast, "toast"),
        (Home::Sheet, "sheet"),
        (Home::Pill, "pill"),
        (Home::RowAndPill, "row_and_pill"),
        (Home::PillAndScreen, "pill_and_screen"),
        (Home::FirstSyncLine, "first_sync_line"),
    ] {
        assert_eq!(wire(SyncHome::from_engine(home)), name);
    }
    for stop in [
        StopKind::Unauthorized,
        StopKind::ClientTooOld,
        StopKind::ReadOnly,
        StopKind::Held,
    ] {
        assert_eq!(
            wire(SyncStop::from_engine(stop)),
            snake(&format!("{stop:?}"))
        );
    }
    for (stage, name) in [
        (RoundStage::Fetch, "fetch"),
        (RoundStage::Local, "local"),
        (RoundStage::Execute, "execute"),
        (RoundStage::Idle, "idle"),
    ] {
        assert_eq!(wire(SyncStage::from_engine(stage)), name);
    }
    for (code, want) in [
        (NoticeCode::BreachWarning, SyncNoticeCode::BreachWarning),
        (NoticeCode::HeavyUse, SyncNoticeCode::HeavyUse),
        (NoticeCode::Held, SyncNoticeCode::Held),
        (NoticeCode::RenewalRefund, SyncNoticeCode::RenewalRefund),
        (
            NoticeCode::Other("later_code".into()),
            SyncNoticeCode::Other {
                code: "later_code".into(),
            },
        ),
    ] {
        assert_eq!(SyncNoticeCode::from_engine(&code), want);
    }
}

#[test]
fn a_fetched_account_mirrors_every_field_but_its_id() {
    use kalem_sync_engine::hosted::account::account_from_text;

    let text = r#"{"id":"qaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"number","state":"read_only","trialUntil":1793500000000,"paidUntil":1793600000000,"codeUntil":null,"deleteOn":1794709600000,"notice":{"code":"breach_warning","day":"2027-01-04","actBy":"2027-01-11"},"paused":[{"scope":"writes","until":1793600000000}],"limits":{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4},"usage":{"bytes":1234,"held":1250,"objects":9,"vaults":2,"devices":3,"downloadedToday":10,"downloadBudget":2000000000}}"#;
    let viewed = account_from_text(text).expect("the account parses");
    let mirror = account_view(&viewed, true);
    assert_eq!(mirror.login_kind, SyncLoginKind::Number);
    assert_eq!(mirror.state, SyncAccountStatus::ReadOnly);
    assert_eq!(mirror.trial_until, 1_793_500_000_000);
    assert_eq!(mirror.paid_until, Some(1_793_600_000_000));
    assert_eq!(mirror.code_until, None);
    assert_eq!(mirror.delete_on, 1_794_709_600_000);
    assert_eq!(
        mirror.notice,
        Some(SyncAccountNotice {
            code: SyncNoticeCode::BreachWarning,
            day: "2027-01-04".into(),
            act_by: Some("2027-01-11".into()),
        })
    );
    assert_eq!(
        mirror.paused,
        vec![SyncAccountPause {
            scope: SyncPauseScope::Writes,
            until: 1_793_600_000_000,
        }]
    );
    assert_eq!(mirror.limits.storage, 5_000_000_000);
    assert_eq!(mirror.limits.objects, 200_000);
    assert_eq!(mirror.limits.devices, 10);
    assert_eq!(mirror.limits.vaults, 1000);
    assert_eq!(mirror.usage.bytes, 1234);
    assert_eq!(mirror.usage.objects, 9);
    assert_eq!(mirror.usage.devices, 3);
    assert_eq!(mirror.usage.vaults, 2);
    assert!(mirror.checkout);
    assert!(!account_view(&viewed, false).checkout);
    let wire = serde_json::to_string(&mirror).unwrap();
    assert!(
        !wire.contains("qaaaaaaaaaaaaaaaaaaaaaaaaa"),
        "the id never crosses: {wire}"
    );
}

#[test]
fn heavy_use_notice_mirrors_with_act_by() {
    use kalem_sync_engine::hosted::account::account_from_text;

    let text = r#"{"id":"qaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"active","trialUntil":1793500000000,"paidUntil":1793600000000,"codeUntil":null,"deleteOn":1794709600000,"notice":{"code":"heavy_use","day":"2054-11-02","actBy":"2054-11-15"},"paused":[],"limits":{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4},"usage":{"bytes":1234,"held":1250,"objects":9,"vaults":2,"devices":3,"downloadedToday":10,"downloadBudget":2000000000}}"#;
    let viewed = account_from_text(text).expect("heavy_use account parses");
    let mirror = account_view(&viewed, true);
    assert_eq!(
        mirror.notice,
        Some(SyncAccountNotice {
            code: SyncNoticeCode::HeavyUse,
            day: "2054-11-02".into(),
            act_by: Some("2054-11-15".into()),
        })
    );
}

#[test]
fn every_pause_converts_and_the_bulk_keys_stay_in_rust() {
    let bulk = SyncPause::from_engine(&Pause::BulkDelete {
        keys: vec![key(KEY_A), key(KEY_B)],
    });
    assert_eq!(bulk, SyncPause::BulkDelete { n: 2 });
    let wire_bulk = serde_json::to_string(&bulk).unwrap();
    assert!(!wire_bulk.contains("aaaa") && !wire_bulk.contains("bbbb"));
    assert_eq!(
        SyncPause::from_engine(&Pause::FirstSync { n: 7 }),
        SyncPause::FirstSync { n: 7 }
    );
    assert_eq!(
        SyncPause::from_engine(&Pause::DifferentBook),
        SyncPause::DifferentBook
    );
    assert_eq!(
        SyncPause::from_engine(&Pause::NoResend {
            status: 422,
            app: "0.1.0".into(),
        }),
        SyncPause::NoResend {
            status: 422,
            app: "0.1.0".into(),
        }
    );
}

#[test]
fn a_full_status_splits_into_the_vault_and_the_account() {
    let mut counts = BTreeMap::new();
    counts.insert(Home::PillAndScreen, 1);
    counts.insert(Home::Row, 3);
    let status = Status {
        pause: Some(Pause::FirstSync { n: 4 }),
        state_not_saved: true,
        state_error: Some(std::io::ErrorKind::StorageFull),
        notices: vec![RoundNotice {
            kind: RoundKind::RelistPause,
            text: "paused after relists".into(),
        }],
        key_notices: vec![
            plan::Notice::new(
                Some(key(KEY_A)),
                KeyKind::BrokenLocal,
                "manuscript/secret-path.md stays local".into(),
            ),
            plan::Notice::new(Some(key(KEY_B)), KeyKind::Unopenable, "x".into()),
            plan::Notice::new(None, KeyKind::DifferentBook, "x".into()),
        ],
        stopped: Some(StopKind::Held),
        notice_code: Some(NoticeCode::Held),
        relist_paused: true,
        epoch_held: false,
        history_hold: None,
        history_wait: None,
        history_repair: false,
        history_can_restart: false,
        provisional: false,
        write_stop: None,
        hidden_rows: 0,
        stage: RoundStage::Local,
        counts,
        last_settled: Some(kalem_sync_engine::model::WallMillis::from_unix_ms(
            1_700_000_000_000,
        )),
        local_pending: true,
        book_bytes: 4096,
        history_inventory: Default::default(),
        history_publication: Default::default(),
        thinning_until: None,
    };
    let parts = status_parts(&status, SyncKeys::Waiting, &Book, at_zero());
    assert_eq!(parts.stop, Some(SyncStop::Held));
    assert_eq!(parts.notice_code, Some(SyncNoticeCode::Held));
    let vault = parts.vault;
    assert_eq!(vault.stage, SyncStage::Local);
    assert_eq!(vault.pause, Some(SyncPause::FirstSync { n: 4 }));
    assert!(vault.state_not_saved);
    assert_eq!(vault.state_error, Some(SyncStateError::DiskFull));
    assert!(vault.paused_410);
    assert_eq!(
        vault.round_notices,
        vec![SyncRoundNotice {
            kind: SyncRoundKind::RelistPause,
            home: SyncHome::PillAndScreen,
            text: "paused after relists".into(),
        }]
    );
    assert_eq!(
        vault.key_notices,
        vec![
            SyncKeyNotice {
                kind: SyncKeyKind::BrokenLocal,
                home: SyncHome::Row,
                name: Some("Rooftop".into()),
                node_id: Some("k7f3q2xd".into()),
            },
            SyncKeyNotice {
                kind: SyncKeyKind::Unopenable,
                home: SyncHome::Row,
                name: None,
                node_id: None,
            },
            SyncKeyNotice {
                kind: SyncKeyKind::DifferentBook,
                home: SyncHome::Sheet,
                name: None,
                node_id: None,
            },
        ]
    );
    assert_eq!(
        vault.counts,
        vec![
            SyncHomeCount {
                home: SyncHome::Row,
                n: 3,
            },
            SyncHomeCount {
                home: SyncHome::PillAndScreen,
                n: 1,
            },
        ]
    );
    assert_eq!(vault.last_settled, Some(1_700_000_000_000));
    assert!(vault.local_pending);
    assert_eq!(vault.book_bytes, 4096);
    assert_eq!(vault.keys, SyncKeys::Waiting);
    let json = serde_json::to_string(&vault).unwrap();
    assert!(!json.contains("secret-path"), "{json}");
    assert!(!json.contains("aaaa") && !json.contains("bbbb"), "{json}");
}

#[test]
fn an_empty_status_converts_to_an_empty_vault() {
    let status = Status {
        pause: None,
        state_not_saved: false,
        state_error: None,
        notices: Vec::new(),
        key_notices: Vec::new(),
        stopped: None,
        notice_code: None,
        relist_paused: false,
        epoch_held: false,
        history_hold: None,
        history_wait: None,
        history_repair: false,
        history_can_restart: false,
        provisional: false,
        write_stop: None,
        hidden_rows: 0,
        stage: RoundStage::Idle,
        counts: BTreeMap::new(),
        last_settled: None,
        local_pending: false,
        book_bytes: 0,
        history_inventory: Default::default(),
        history_publication: Default::default(),
        thinning_until: None,
    };
    let parts = status_parts(&status, SyncKeys::Ok, &Book, at_zero());
    assert_eq!(parts.stop, None);
    assert_eq!(parts.notice_code, None);
    let vault = parts.vault;
    assert_eq!(vault.stage, SyncStage::Idle);
    assert_eq!(vault.pause, None);
    assert!(vault.round_notices.is_empty() && vault.key_notices.is_empty());
    assert!(vault.counts.is_empty());
    assert_eq!(vault.last_settled, None);
    assert_eq!(vault.keys, SyncKeys::Ok);
}

#[test]
fn every_ask_converts_with_its_id_and_facts() {
    assert_eq!(
        ask(&Ask::FirstSync { n: 5 }, 1, &Book),
        SyncAsk::FirstSync {
            id: SyncAskId::FirstSync,
            n: 5,
            covered: false,
            uncovered: 2,
            question: 1,
            cover: SyncHistoryCover::Oversize { n: 2 },
        }
    );
    let SyncAsk::BulkDelete { id, n, titles, .. } = ask(&Ask::BulkDelete { n: 12 }, 1, &Book)
    else {
        panic!("not the bulk ask");
    };
    assert_eq!(id, SyncAskId::BulkDelete);
    assert_eq!(n, 12);
    assert_eq!(titles.len(), BULK_TITLES_MAX);
    assert_eq!(titles.first().map(String::as_str), Some("Scene 1"));
    assert_eq!(titles.last().map(String::as_str), Some("Scene 10"));
    assert_eq!(
        ask(&Ask::RemoteMissing { key: key(KEY_A) }, 1, &Book),
        SyncAsk::RemoteMissing {
            id: SyncAskId::RemoteMissing { key: KEY_A.into() },
            question: 1,
            name: Some("Rooftop".into()),
        }
    );
    for present in [false, true] {
        assert_eq!(
            ask(
                &Ask::OlderCopy {
                    key: key(KEY_A),
                    present,
                },
                2,
                &Book,
            ),
            SyncAsk::OlderCopy {
                id: SyncAskId::OlderCopy { key: KEY_A.into() },
                question: 2,
                name: Some("Rooftop".into()),
                present,
            }
        );
    }
}

#[test]
fn write_stop_hidden_rows_and_older_copy_round_trip_and_reject_reupload() {
    use kalem_sync_engine::engine::WriteStop;

    let status = Status {
        pause: None,
        state_not_saved: false,
        state_error: None,
        notices: Vec::new(),
        key_notices: Vec::new(),
        stopped: None,
        notice_code: None,
        relist_paused: false,
        epoch_held: false,
        history_hold: None,
        history_wait: None,
        history_repair: false,
        history_can_restart: false,
        provisional: false,
        write_stop: Some(WriteStop::ClockExhausted),
        hidden_rows: 3,
        stage: RoundStage::Idle,
        counts: BTreeMap::new(),
        last_settled: None,
        local_pending: false,
        book_bytes: 0,
        history_inventory: Default::default(),
        history_publication: Default::default(),
        thinning_until: None,
    };
    let parts = status_parts(&status, SyncKeys::Ok, &Book, at_zero());
    let wire_vault = serde_json::to_value(parts.vault).unwrap();
    assert_eq!(
        wire_vault["write_stop"],
        serde_json::json!("clock_exhausted")
    );
    assert_eq!(wire_vault["hidden_rows"], serde_json::json!(3));

    for choice in [Choice::UploadOlder, Choice::Dismiss] {
        let id = AskId::OlderCopy(key(KEY_A));
        let page_id = SyncAskId::from_engine(&id);
        let page_choice = SyncChoice::from_engine(choice);
        let Ok(Answer::Engine(back_id, back_choice)) = answer(&page_id, page_choice) else {
            panic!("older-copy pair did not round-trip");
        };
        assert!(back_id == id && back_choice == choice);
    }
    let older_id = SyncAskId::OlderCopy { key: KEY_A.into() };
    let missing_id = SyncAskId::RemoteMissing { key: KEY_A.into() };
    for (id, choice) in [
        (older_id.clone(), SyncChoice::Reupload),
        (missing_id, SyncChoice::UploadOlder),
        (
            SyncAskId::OlderCopy {
                key: "manuscript/a.md".into(),
            },
            SyncChoice::UploadOlder,
        ),
    ] {
        let Err(err) = answer(&id, choice) else {
            panic!("mismatched older-copy choice was accepted");
        };
        assert_eq!(IpcError::from(err).kind, ErrorKind::Invalid);
    }
}

#[test]
fn every_choice_and_ask_id_round_trips_through_the_page() {
    let pairs = [
        (AskId::RemoteMissing(key(KEY_A)), Choice::Reupload),
        (AskId::RemoteMissing(key(KEY_A)), Choice::Dismiss),
        (AskId::BulkDelete, Choice::KeepThem),
        (AskId::BulkDelete, Choice::DeleteThem),
        (AskId::FirstSync, Choice::KeepBoth),
        (AskId::FirstSync, Choice::UseSynced),
        (AskId::FirstSync, Choice::UseThis),
    ];
    let n = pairs.len();
    let mut names = BTreeSet::new();
    for (id, choice) in pairs {
        let page_id = SyncAskId::from_engine(&id);
        let page_choice = SyncChoice::from_engine(choice);
        names.insert(wire(page_choice));
        let Ok(Answer::Engine(back_id, back_choice)) = answer(&page_id, page_choice) else {
            panic!("the pair did not go back to the engine");
        };
        assert!(back_id == id && back_choice == choice);
    }
    assert_eq!(names.len(), n);
}

#[test]
fn a_mismatched_answer_is_invalid() {
    assert!(matches!(
        answer(&SyncAskId::join_for_test(), SyncChoice::Join),
        Ok(Answer::Join)
    ));
    assert!(matches!(
        answer(&SyncAskId::join_for_test(), SyncChoice::Cancel),
        Ok(Answer::LeaveOff)
    ));
    let missing = SyncAskId::RemoteMissing { key: KEY_A.into() };
    let wrong = [
        (SyncAskId::join_for_test(), SyncChoice::KeepBoth),
        (SyncAskId::FirstSync, SyncChoice::Join),
        (SyncAskId::BulkDelete, SyncChoice::Cancel),
        (SyncAskId::FirstSync, SyncChoice::KeepThem),
        (SyncAskId::FirstSync, SyncChoice::Reupload),
        (SyncAskId::BulkDelete, SyncChoice::UseThis),
        (SyncAskId::BulkDelete, SyncChoice::Dismiss),
        (missing.clone(), SyncChoice::KeepBoth),
        (missing, SyncChoice::DeleteThem),
        (
            SyncAskId::RemoteMissing {
                key: "manuscript/a.md".into(),
            },
            SyncChoice::Reupload,
        ),
    ];
    for (id, choice) in wrong {
        let Err(err) = answer(&id, choice) else {
            panic!("a mismatched answer was taken");
        };
        assert_eq!(IpcError::from(err).kind, ErrorKind::Invalid);
    }
}

#[test]
fn hints_go_by_node_id_and_come_back() {
    let lookup = |node: &str| (node == "k7f3q2xd").then(|| "manuscript/a.md".to_owned());
    let switch = SyncHint::SceneSwitch {
        node_id: "k7f3q2xd".into(),
    };
    assert!(hint(&switch, lookup) == Some(Hint::SceneSwitch("manuscript/a.md".into())));
    let unknown = SyncHint::SceneSwitch {
        node_id: "zzzzzzzz".into(),
    };
    assert!(hint(&unknown, lookup).is_none());
    let node = |path: &str| (path == "manuscript/a.md").then(|| "k7f3q2xd".to_owned());
    for engine in [
        Hint::SceneSwitch("manuscript/a.md".into()),
        Hint::Hidden,
        Hint::Close,
        Hint::Open,
    ] {
        let page = page_hint(&engine, node).expect("a page hint");
        assert!(hint(&page, lookup) == Some(engine));
    }
    assert!(page_hint(&Hint::Retry, node).is_none());
}

#[test]
fn every_persist_kind_lands_on_its_word() {
    use std::io::ErrorKind::*;
    for (kind, want) in [
        (StorageFull, SyncStateError::DiskFull),
        (QuotaExceeded, SyncStateError::DiskFull),
        (PermissionDenied, SyncStateError::Denied),
        (NotFound, SyncStateError::Other),
        (Interrupted, SyncStateError::Other),
        (Other, SyncStateError::Other),
    ] {
        assert_eq!(state_error_of(kind), want, "{kind:?} lands on its word");
        assert_eq!(wire(want), snake(&format!("{want:?}")));
    }
    assert_eq!(
        wire(crate::core::sync_model::SyncKeysWait::SignedOut),
        "signed_out"
    );
    assert_eq!(
        wire(crate::core::sync_model::SyncKeysWait::OtherAccount),
        "other_account"
    );
    assert_eq!(wire(crate::core::sync_model::SyncKeysWait::Store), "store");
}

#[test]
fn a_key_notice_names_its_scene_by_id_never_a_path() {
    let notice = key_notice(
        &plan::Notice::new(
            Some(key(KEY_A)),
            KeyKind::BrokenLocal,
            "manuscript/rooftop.md stays local".into(),
        ),
        &Book,
    );
    assert_eq!(notice.node_id.as_deref(), Some("k7f3q2xd"));
    assert!(!notice.node_id.as_deref().unwrap_or_default().contains('/'));
    let json = serde_json::to_string(&notice).unwrap();
    assert!(!json.contains("manuscript/"), "{json}");
    let bare = key_notice(
        &plan::Notice::new(None, KeyKind::DifferentBook, "x".into()),
        &Book,
    );
    assert_eq!(bare.node_id, None);
    assert_eq!(bare.name, None);
}

#[test]
fn scene_paths_resolve_to_their_ids_and_nothing_else() {
    use crate::core::model::NodeKind;
    use crate::core::project::Project;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("kitab");
    let mut project = Project::create(&root, "Kitab").unwrap();
    let parent = project.binder_tree().unwrap().manuscript.id.clone();
    let created = project
        .node_create(&parent, NodeKind::Doc, "Rooftop", None, None)
        .unwrap();
    let shared = project.shared();
    let path = shared
        .sync_node_path(&created.id)
        .expect("the scene's path");
    assert_eq!(
        shared.sync_node_ids(std::slice::from_ref(&path)),
        vec![Some(created.id.clone())],
        "a scene resolves to its own id"
    );
    assert_eq!(
        shared.sync_node_ids(&[
            "manuscript/_folder.yaml".to_owned(),
            "research/note.md".to_owned(),
            "manuscript/nowhere.md".to_owned(),
        ]),
        vec![None, None, None],
        "folders, research, and the unknown resolve to none"
    );
    project.close().unwrap();
}

#[test]
fn relist_paused_and_epoch_held_both_project_to_book_pause() {
    for (relist_paused, epoch_held, expected) in [
        (false, false, false),
        (true, false, true),
        (false, true, true),
        (true, true, true),
    ] {
        let status = Status {
            pause: None,
            state_not_saved: false,
            state_error: None,
            notices: Vec::new(),
            key_notices: Vec::new(),
            stopped: None,
            notice_code: None,
            relist_paused,
            epoch_held,
            history_hold: None,
            history_wait: None,
            history_repair: false,
            history_can_restart: false,
            provisional: false,
            write_stop: None,
            hidden_rows: 0,
            stage: RoundStage::Idle,
            counts: BTreeMap::new(),
            last_settled: None,
            local_pending: false,
            book_bytes: 0,
            history_inventory: Default::default(),
            history_publication: Default::default(),
            thinning_until: None,
        };
        let parts = status_parts(&status, SyncKeys::Ok, &Book, at_zero());
        assert_eq!(
            parts.vault.paused_410, expected,
            "relist_paused={relist_paused}, epoch_held={epoch_held}"
        );
    }
}

fn at_zero() -> super::Reading {
    super::Reading {
        now: Millis::from_u64(0),
        wall: kalem_sync_engine::model::WallMillis::from_unix_ms(0),
    }
}
