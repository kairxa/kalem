use kalem_sync_engine::meta::ProjectMeta;
use kalem_sync_engine::remote::Cond;

use crate::sync::hosted::{
    FlowError, KProjectWrite, VaultDeleteOut, VaultsOut, discover_vault, random_rpid, vault_create,
    vault_delete, vaults_list, vaults_poll,
};

use super::{Fx, account_key, project_key};

#[test]
fn hosted_vaults_etag_poll() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let etag =
        match vaults_poll(&fx.http, &fx.gov, fx.now, fx.token(), None).expect("vaults answers") {
            VaultsOut::Page(page) => {
                assert_eq!(page.vaults.len(), 1, "one vault lists");
                assert_eq!(page.vaults[0].id, fx.vault, "the fixture's vault lists");
                page.etag.expect("the page carries an ETag")
            }
            VaultsOut::NotModified => panic!("the first page reads"),
        };
    assert!(
        matches!(
            vaults_poll(&fx.http, &fx.gov, fx.now, fx.token(), Some(&etag))
                .expect("the poll answers"),
            VaultsOut::NotModified
        ),
        "an unchanged world polls 304"
    );
    let rpid = random_rpid().expect("os randomness for the vault id");
    vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| {
        random_rpid().expect("os randomness for the vault id")
    })
    .expect("the second vault creates");
    match vaults_poll(&fx.http, &fx.gov, fx.now, fx.token(), Some(&etag)).expect("the poll answers")
    {
        VaultsOut::Page(page) => {
            assert_eq!(page.vaults.len(), 2, "both vaults list");
        }
        VaultsOut::NotModified => panic!("a moved world polls 200"),
    }
}

#[test]
fn hosted_vault_create_one_rpid_retry() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let rpid = random_rpid().expect("os randomness for the vault id");
    assert_eq!(
        vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| {
            random_rpid().expect("os randomness for the vault id")
        })
        .expect("the create lands"),
        rpid,
        "the create returns its id"
    );
    assert_eq!(
        vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| rpid
            .clone())
        .expect_err("the second clash fails loud"),
        FlowError::Clash,
        "a second clash is an attack or a bug"
    );
    let fresh = random_rpid().expect("os randomness for the vault id");
    assert_eq!(
        vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| fresh
            .clone())
        .expect("the retry lands"),
        fresh,
        "the retry returns the fresh id"
    );
}

#[test]
fn hosted_vault_delete_purges() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let rpid = random_rpid().expect("os randomness for the vault id");
    vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| {
        random_rpid().expect("os randomness for the vault id")
    })
    .expect("the second vault creates");
    assert!(
        matches!(
            vault_delete(
                &fx.http,
                &fx.gov,
                fx.now,
                fx.token(),
                &rpid,
                &super::auth_key()
            )
            .expect("delete answers"),
            VaultDeleteOut::BadCredentials
        ),
        "a wrong authKey deletes nothing"
    );
    match vault_delete(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &fx.auth)
        .expect("delete answers")
    {
        VaultDeleteOut::PurgeOn(when) => {
            assert!(when.as_u64() > super::T0, "the purge runs in a week");
        }
        _ => panic!("the delete purges"),
    }
    assert!(
        matches!(
            vault_delete(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &fx.auth)
                .expect("delete answers"),
            VaultDeleteOut::Gone
        ),
        "a second delete is gone"
    );
    let rows = vaults_list(&fx.http, &fx.gov, fx.now, fx.token()).expect("vaults answers");
    assert_eq!(rows.len(), 1, "one vault stands");
    assert_eq!(rows[0].id, fx.vault, "the fixture's vault stands");
}

#[test]
fn hosted_kproject_write_read_discover() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let account = account_key();
    let meta = ProjectMeta {
        pk: project_key(),
        project_id: "proj-e35".to_owned(),
        title: "The E35 Book".to_owned(),
    };
    let remote = fx.bind();
    assert!(
        matches!(
            remote.write_kproject(fx.now, &account, &meta, &Cond::IfNoneMatchAny),
            Ok(KProjectWrite::Created)
        ),
        "the write lands"
    );
    match remote
        .read_kproject(fx.now, &account)
        .expect("the read lands")
    {
        Some(back) => {
            assert_eq!(back.project_id, "proj-e35", "the project id crosses");
            assert_eq!(back.title, "The E35 Book", "the title crosses");
        }
        None => panic!("k/project reads back"),
    }
    assert!(
        matches!(
            remote.write_kproject(fx.now, &account, &meta, &Cond::IfNoneMatchAny),
            Ok(KProjectWrite::Clash(_))
        ),
        "a second create clashes"
    );
    let rpid = random_rpid().expect("os randomness for the vault id");
    vault_create(&fx.http, &fx.gov, fx.now, fx.token(), &rpid, &|| {
        random_rpid().expect("os randomness for the vault id")
    })
    .expect("the bare vault creates");
    let bare = crate::sync::hosted::HostedRemote::bind(
        &fx.http,
        &fx.gov,
        rpid.clone(),
        fx.token(),
        fx.now,
    );
    assert!(
        bare.read_kproject(fx.now, &account)
            .expect("the read lands")
            .is_none(),
        "a bare vault holds no project"
    );
    assert_eq!(
        discover_vault(&fx.http, &fx.gov, fx.now, fx.token(), &account, "proj-e35")
            .expect("discovery answers"),
        Some(fx.vault.clone()),
        "discovery finds the project vault"
    );
    assert_eq!(
        discover_vault(
            &fx.http,
            &fx.gov,
            fx.now,
            fx.token(),
            &account,
            "another-book"
        )
        .expect("discovery answers"),
        None,
        "an unknown project finds nothing"
    );
}

#[test]
fn hosted_vault_project_claim_lifecycle_and_unclaimed_replacement() {
    use crate::sync::hosted::{VaultCreateOut, vault_create_once};
    use kalem_sync_engine::crypto::{derive::project_claim_key, ids::project_claim};

    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let account = account_key();
    let claim = project_claim(&project_claim_key(&account), "proj-claim-e17");
    let first = random_rpid().expect("os randomness for the vault id");
    assert!(matches!(
        vault_create_once(&fx.http, &fx.gov, fx.now, fx.token(), &first, Some(&claim))
            .expect("claimed create answers"),
        VaultCreateOut::Created(_)
    ));
    let second = random_rpid().expect("os randomness for the vault id");
    assert!(
        matches!(
            vault_create_once(&fx.http, &fx.gov, fx.now, fx.token(), &second, Some(&claim))
                .expect("duplicate claim answers"),
            VaultCreateOut::ProjectClaimed(ref v) if v == &first
        ),
        "duplicate Kalem-Project-Claim must return 409 project_claimed naming the winning vault"
    );
    let replacement = random_rpid().expect("os randomness for the vault id");
    assert!(
        matches!(
            vault_create_once(&fx.http, &fx.gov, fx.now, fx.token(), &replacement, None)
                .expect("unclaimed replacement answers"),
            VaultCreateOut::Created(_)
        ),
        "omitting Kalem-Project-Claim must not be blocked by an existing claim"
    );
    assert!(matches!(
        vault_delete(&fx.http, &fx.gov, fx.now, fx.token(), &first, &fx.auth)
            .expect("delete answers"),
        VaultDeleteOut::PurgeOn(_)
    ));
    let reclaimed = random_rpid().expect("os randomness for the vault id");
    assert!(
        matches!(
            vault_create_once(
                &fx.http,
                &fx.gov,
                fx.now,
                fx.token(),
                &reclaimed,
                Some(&claim)
            )
            .expect("reclaim after delete answers"),
            VaultCreateOut::Created(_)
        ),
        "deleting the claimed vault must release Kalem-Project-Claim"
    );
}

#[test]
fn hosted_concurrent_first_enable_mints_one_vault_and_loser_joins() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Barrier};
    use std::time::{Duration, Instant};

    use crate::core::fs::StdFs;
    use crate::core::project::Project;
    use crate::core::project::format::PROJECT_FILE;
    use crate::core::sync_model::{SyncAsk, SyncChoice, SyncEnable};
    use crate::sync::http::Http;
    use crate::sync::keys::{
        MemorySecrets, SecretStore as _, account_key_user, encode_account_key, token_user,
    };
    use crate::sync::store::{self, SyncPaths};
    use crate::sync::worker::{Handle, HostedDoors, Msg, OpenBook, Slot, Start};
    use crate::sync::worker_tests::{fast_tuning, sign_in, wait_for};
    use kalem_sync_engine::hosted::Method;
    use kalem_sync_engine::model::Millis;

    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let key = account_key();

    let dir_a = tempfile::tempdir().unwrap();
    let root_a = dir_a.path().join("book-a");
    let project_a = Project::create(&root_a, "Shared Novel").unwrap();
    let (project_id, title) = project_a.shared().sync_book();
    let yaml_bytes = std::fs::read(root_a.join(PROJECT_FILE)).unwrap();

    let dir_b = tempfile::tempdir().unwrap();
    let root_b = dir_b.path().join("book-b");
    let project_b = Project::create(&root_b, "Shared Novel").unwrap();
    project_b.close().unwrap();
    std::fs::write(root_b.join(PROJECT_FILE), &yaml_bytes).unwrap();
    let project_b = Project::open(&root_b).unwrap();
    assert_eq!(project_b.shared().sync_book().0, project_id);

    let data_a = tempfile::tempdir().unwrap();
    let data_b = tempfile::tempdir().unwrap();
    let paths_a = SyncPaths::new(data_a.path(), None);
    let paths_b = SyncPaths::new(data_b.path(), None);
    let slot_a = Slot::default();
    let slot_b = Slot::default();

    let barrier = Arc::new(Barrier::new(2));
    let armed = Arc::new(AtomicBool::new(false));
    let create_replies: Arc<std::sync::Mutex<Vec<(u16, String)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let start_instant = Instant::now();
    let base_ms = fx.now.as_u64();

    let start_device = |slot: &Slot, paths: &SyncPaths, barrier: Arc<Barrier>| -> Arc<Handle> {
        let secrets = Arc::new(MemorySecrets::new("concurrent-enable"));
        let account = fx.account_id();
        secrets.set(&token_user(account), fx.token()).unwrap();
        secrets
            .set(
                &account_key_user(account),
                &encode_account_key(key.expose()),
            )
            .unwrap();
        let base = fx.fake.base.clone();
        let first_list = Arc::new(AtomicBool::new(false));
        let armed = Arc::clone(&armed);
        let create_replies = Arc::clone(&create_replies);
        let doors = HostedDoors::for_test(
            secrets,
            Box::new(move || {
                let http = Http::for_test(&base, super::timeouts());
                let barrier = Arc::clone(&barrier);
                let first_list = Arc::clone(&first_list);
                let armed = Arc::clone(&armed);
                let create_replies = Arc::clone(&create_replies);
                http.map_account_reply(Arc::new(move |req, res| {
                    if req.method() == Method::Put
                        && req.path().starts_with("/v1/vaults/")
                        && !req.path().contains("/o/")
                    {
                        create_replies.lock().unwrap().push((
                            res.status(),
                            String::from_utf8_lossy(res.body()).into_owned(),
                        ));
                    }
                    if armed.load(Ordering::SeqCst)
                        && req.method() == Method::Get
                        && req.path().starts_with("/v1/vaults?")
                        && !first_list.swap(true, Ordering::SeqCst)
                    {
                        barrier.wait();
                    }
                    None
                }));
                http
            }),
        );
        let clock: Arc<dyn Fn() -> Millis + Send + Sync> = Arc::new(move || {
            let elapsed = u64::try_from(start_instant.elapsed().as_millis()).unwrap_or(0);
            Millis::from_u64(base_ms.saturating_add(elapsed))
        });
        let wall = crate::sync::worker_tests::wall_of(Arc::clone(&clock));
        let handle = slot
            .start(|| {
                Some(Start {
                    paths: paths.clone(),
                    doors: Box::new(doors),
                    fs: Arc::new(StdFs),
                    emit: Arc::new(|_| {}),
                    clock,
                    wall,
                    tuning: fast_tuning(),
                })
            })
            .unwrap();
        sign_in(&handle, account);
        assert!(handle.settled(Duration::from_secs(5)));
        handle
    };

    let handle_a = start_device(&slot_a, &paths_a, Arc::clone(&barrier));
    let handle_b = start_device(&slot_b, &paths_b, Arc::clone(&barrier));
    armed.store(true, Ordering::SeqCst);

    let send_enable = |handle: &Handle, root: &std::path::Path, project: &Project| {
        handle.send(Msg::Enable {
            request: Some("race".into()),
            allow_upload: true,
            fresh_binding: false,
            key: store::root_key(root),
            book: Some(OpenBook {
                shared: project.shared(),
                project_id: project_id.clone(),
                title: title.clone(),
            }),
        });
    };
    send_enable(&handle_a, &root_a, &project_a);
    send_enable(&handle_b, &root_b, &project_b);

    let wait = Duration::from_secs(15);
    assert!(
        wait_for(wait, || {
            handle_a.snapshot().enable_request.as_deref() == Some("race")
                && handle_b.snapshot().enable_request.as_deref() == Some("race")
        }),
        "both concurrent enables must reach a terminal state"
    );

    let rows = vaults_list(&fx.http, &fx.gov, fx.now, fx.token()).expect("vaults list");
    let minted: Vec<&str> = rows
        .iter()
        .map(|row| row.id.as_str())
        .filter(|id| *id != fx.vault.as_str())
        .collect();
    assert_eq!(
        minted.len(),
        1,
        "concurrent first-enable must mint exactly one vault, got: {minted:?}"
    );
    let winning_rpid = minted[0].to_owned();

    let replies = create_replies.lock().unwrap().clone();
    let mut statuses: Vec<u16> = replies.iter().map(|(s, _)| *s).collect();
    statuses.sort_unstable();
    assert_eq!(
        statuses,
        vec![201, 409],
        "race must execute one 201 create and one 409 project_claimed, got: {replies:?}"
    );
    let clash_body = replies
        .iter()
        .find(|(s, _)| *s == 409)
        .map(|(_, b)| b.as_str())
        .unwrap();
    let clash_json: serde_json::Value = serde_json::from_str(clash_body).unwrap();
    assert_eq!(clash_json["error"], "project_claimed");
    assert_eq!(clash_json["vault"], winning_rpid);

    let snap_a = handle_a.snapshot();
    let snap_b = handle_b.snapshot();
    assert_eq!(snap_a.enable, SyncEnable::Idle);
    assert_eq!(snap_b.enable, SyncEnable::Idle);

    let a_asked = matches!(
        snap_a.ask,
        Some(SyncAsk::JoinExisting {
            project_id: ref pid,
            ..
        }) if pid == &project_id
    );
    let b_asked = matches!(
        snap_b.ask,
        Some(SyncAsk::JoinExisting {
            project_id: ref pid,
            ..
        }) if pid == &project_id
    );
    assert!(
        a_asked ^ b_asked,
        "exactly one device must win and the other must get JoinExisting (a_asked={a_asked}, b_asked={b_asked})"
    );

    let (winner_paths, winner_root, loser_handle, loser_project, loser_paths, loser_root) =
        if a_asked {
            (&paths_b, &root_b, &handle_a, &project_a, &paths_a, &root_a)
        } else {
            (&paths_a, &root_a, &handle_b, &project_b, &paths_b, &root_b)
        };

    let winner_binding = store::binding_of(
        &StdFs,
        winner_paths,
        fx.account_id(),
        &store::root_key(winner_root),
    )
    .unwrap()
    .expect("winning device is bound");
    assert_eq!(winner_binding.rpid, winning_rpid);

    loser_handle.answer_join_for_test(loser_project.shared(), SyncChoice::Join, 1);
    assert!(
        wait_for(wait, || loser_handle.snapshot().enable
            == SyncEnable::Reopen),
        "losing device must bind and request reopen"
    );
    let loser_binding = store::binding_of(
        &StdFs,
        loser_paths,
        fx.account_id(),
        &store::root_key(loser_root),
    )
    .unwrap()
    .expect("losing device is bound after joining");
    assert_eq!(
        loser_binding.rpid, winning_rpid,
        "both devices must converge on the single winning vault"
    );

    project_a.close().unwrap();
    project_b.close().unwrap();
    slot_a.shutdown();
    slot_b.shutdown();
}

#[test]
fn hosted_lost_201_on_vault_create_recovers_without_orphaning_claim() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use crate::core::fs::StdFs;
    use crate::core::project::Project;
    use crate::core::sync_model::SyncEnable;
    use crate::sync::http::Http;
    use crate::sync::keys::{
        MemorySecrets, SecretStore as _, account_key_user, encode_account_key, token_user,
    };
    use crate::sync::store::{self, SyncPaths};
    use crate::sync::worker::{HostedDoors, Msg, OpenBook, Slot, Start};
    use crate::sync::worker_tests::{fast_tuning, sign_in, wait_for};
    use kalem_sync_engine::hosted::Method;
    use kalem_sync_engine::model::Millis;

    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let key = account_key();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("lost-201-book");
    let project = Project::create(&root, "Flaky Wire").unwrap();
    let (project_id, title) = project.shared().sync_book();

    let data = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(data.path(), None);
    let slot = Slot::default();
    let secrets = Arc::new(MemorySecrets::new("lost-201"));
    let account = fx.account_id();
    secrets.set(&token_user(account), fx.token()).unwrap();
    secrets
        .set(
            &account_key_user(account),
            &encode_account_key(key.expose()),
        )
        .unwrap();

    let dropped_once = Arc::new(AtomicBool::new(false));
    let base = fx.fake.base.clone();
    let dropped_flag = Arc::clone(&dropped_once);
    let doors = HostedDoors::for_test(
        secrets,
        Box::new(move || {
            let http = Http::for_test(&base, super::timeouts());
            let dropped = Arc::clone(&dropped_flag);
            http.on_account_reply(Arc::new(move |req, res| {
                req.method() == Method::Put
                    && req.path().starts_with("/v1/vaults/")
                    && !req.path().contains("/o/")
                    && res.status() == 201
                    && !dropped.swap(true, Ordering::SeqCst)
            }));
            http
        }),
    );
    let now_ms = Arc::new(std::sync::atomic::AtomicU64::new(fx.now.as_u64()));
    let clock_ms = Arc::clone(&now_ms);
    let clock: Arc<dyn Fn() -> Millis + Send + Sync> =
        Arc::new(move || Millis::from_u64(clock_ms.load(Ordering::SeqCst)));
    let wall = crate::sync::worker_tests::wall_of(Arc::clone(&clock));
    let handle = slot
        .start(|| {
            Some(Start {
                paths: paths.clone(),
                doors: Box::new(doors),
                fs: Arc::new(StdFs),
                emit: Arc::new(|_| {}),
                clock,
                wall,
                tuning: fast_tuning(),
            })
        })
        .unwrap();
    sign_in(&handle, account);
    assert!(handle.settled(Duration::from_secs(5)));

    handle.send(Msg::Enable {
        request: Some("first".into()),
        allow_upload: true,
        fresh_binding: false,
        key: store::root_key(&root),
        book: Some(OpenBook {
            shared: project.shared(),
            project_id: project_id.clone(),
            title: title.clone(),
        }),
    });
    let wait = Duration::from_secs(15);
    assert!(
        wait_for(wait, || {
            handle.snapshot().enable_request.as_deref() == Some("first")
        }),
        "first enable must finish after dropped 201"
    );
    assert!(dropped_once.load(Ordering::SeqCst));
    assert!(matches!(
        handle.snapshot().enable,
        SyncEnable::Failed { .. }
    ));

    let rows = vaults_list(&fx.http, &fx.gov, fx.now, fx.token()).expect("vaults list");
    let orphan_rpid = rows
        .iter()
        .find(|row| row.id != fx.vault)
        .expect("lost 201 left the claimed empty vault on the server")
        .id
        .clone();

    now_ms.fetch_add(5_000, Ordering::SeqCst);
    handle.send(Msg::Enable {
        request: Some("retry".into()),
        allow_upload: true,
        fresh_binding: false,
        key: store::root_key(&root),
        book: Some(OpenBook {
            shared: project.shared(),
            project_id: project_id.clone(),
            title: title.clone(),
        }),
    });
    for delay in [150u64, 300] {
        assert!(handle.settled(Duration::from_secs(5)));
        if handle.snapshot().enable_request.as_deref() == Some("retry") {
            break;
        }
        now_ms.fetch_add(delay, Ordering::SeqCst);
        handle.refresh();
    }
    assert!(
        wait_for(wait, || {
            handle.snapshot().enable_request.as_deref() == Some("retry")
        }),
        "retry enable must adopt the empty claimed vault"
    );
    assert_eq!(handle.snapshot().enable, SyncEnable::Idle);

    let rows_after = vaults_list(&fx.http, &fx.gov, fx.now, fx.token()).expect("vaults list");
    let minted_after: Vec<&str> = rows_after
        .iter()
        .map(|row| row.id.as_str())
        .filter(|id| *id != fx.vault.as_str())
        .collect();
    assert_eq!(minted_after, vec![orphan_rpid.as_str()]);

    let binding = store::binding_of(&StdFs, &paths, account, &store::root_key(&root))
        .unwrap()
        .expect("book must be bound to the adopted vault");
    assert_eq!(binding.rpid, orphan_rpid);

    project.close().unwrap();
    slot.shutdown();
}

#[test]
fn hosted_orphan_claimed_vault_without_kproject_is_adopted() {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use crate::core::fs::StdFs;
    use crate::core::project::Project;
    use crate::core::sync_model::SyncEnable;
    use crate::sync::hosted::{VaultCreateOut, vault_create_once};
    use crate::sync::http::Http;
    use crate::sync::keys::{
        MemorySecrets, SecretStore as _, account_key_user, encode_account_key, token_user,
    };
    use crate::sync::store::{self, SyncPaths};
    use crate::sync::worker::{HostedDoors, Msg, OpenBook, Slot, Start};
    use crate::sync::worker_tests::{fast_tuning, sign_in, wait_for};
    use kalem_sync_engine::crypto::{derive::project_claim_key, ids::project_claim};
    use kalem_sync_engine::model::Millis;

    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let key = account_key();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("crashed-creator-book");
    let project = Project::create(&root, "Crash Survivor").unwrap();
    let (project_id, title) = project.shared().sync_book();

    let claim = project_claim(&project_claim_key(&key), &project_id);
    let orphan_rpid = random_rpid().expect("os randomness");
    assert!(matches!(
        vault_create_once(
            &fx.http,
            &fx.gov,
            fx.now,
            fx.token(),
            &orphan_rpid,
            Some(&claim)
        )
        .expect("orphan vault create"),
        VaultCreateOut::Created(_)
    ));

    let data = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(data.path(), None);
    let slot = Slot::default();
    let secrets = Arc::new(MemorySecrets::new("orphan-adopt"));
    let account = fx.account_id();
    secrets.set(&token_user(account), fx.token()).unwrap();
    secrets
        .set(
            &account_key_user(account),
            &encode_account_key(key.expose()),
        )
        .unwrap();
    let base = fx.fake.base.clone();
    let doors = HostedDoors::for_test(
        secrets,
        Box::new(move || Http::for_test(&base, super::timeouts())),
    );
    let start_instant = Instant::now();
    let base_ms = fx.now.as_u64();
    let clock: Arc<dyn Fn() -> Millis + Send + Sync> = Arc::new(move || {
        let elapsed = u64::try_from(start_instant.elapsed().as_millis()).unwrap_or(0);
        Millis::from_u64(base_ms.saturating_add(elapsed))
    });
    let wall = crate::sync::worker_tests::wall_of(Arc::clone(&clock));
    let handle = slot
        .start(|| {
            Some(Start {
                paths: paths.clone(),
                doors: Box::new(doors),
                fs: Arc::new(StdFs),
                emit: Arc::new(|_| {}),
                clock,
                wall,
                tuning: fast_tuning(),
            })
        })
        .unwrap();
    sign_in(&handle, account);
    assert!(handle.settled(Duration::from_secs(5)));

    handle.send(Msg::Enable {
        request: Some("adopt".into()),
        allow_upload: true,
        fresh_binding: false,
        key: store::root_key(&root),
        book: Some(OpenBook {
            shared: project.shared(),
            project_id: project_id.clone(),
            title: title.clone(),
        }),
    });
    let wait = Duration::from_secs(15);
    assert!(
        wait_for(wait, || {
            handle.snapshot().enable_request.as_deref() == Some("adopt")
        }),
        "enable must adopt the crashed creator's empty claimed vault"
    );
    assert_eq!(handle.snapshot().enable, SyncEnable::Idle);

    let binding = store::binding_of(&StdFs, &paths, account, &store::root_key(&root))
        .unwrap()
        .expect("book must bind to the adopted orphan vault");
    assert_eq!(binding.rpid, orphan_rpid);

    let rows = vaults_list(&fx.http, &fx.gov, fx.now, fx.token()).expect("vaults list");
    let minted: Vec<&str> = rows
        .iter()
        .map(|row| row.id.as_str())
        .filter(|id| *id != fx.vault.as_str())
        .collect();
    assert_eq!(minted, vec![orphan_rpid.as_str()]);

    project.close().unwrap();
    slot.shutdown();
}
