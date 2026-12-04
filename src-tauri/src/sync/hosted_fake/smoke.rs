use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

use kalem_sync_engine::crypto::derive::{blob_key, content_key, derive, ident_key, name_key};
use kalem_sync_engine::crypto::ids::bid;
use kalem_sync_engine::crypto::secret::{ProjectKey, random_array};
use kalem_sync_engine::engine::{AskId, Binding, Choice, Event, PersistFailed};
use kalem_sync_engine::gov::SharedGovernor;
use kalem_sync_engine::meta::BlobMeta;
use kalem_sync_engine::model::{DeviceId, Ident, IdentOf, Key, Millis};
use kalem_sync_engine::plan::{Ask, Config};
use kalem_sync_engine::remote::{Caps, Cond, Prefix, RemoteExec, RemoteOp, Reply};
use kalem_sync_engine::state::SyncState;
use kalem_sync_engine::vault::VaultKeys;

use crate::core::model::{BinderTree, NodeKind};
use crate::core::project::Project;
use crate::core::project::syncapply;
use crate::sync::hosted::{HostedRemote, SigninOut, device_delete, meta};
use crate::sync::{Driver, Next, id_line_ident};

use super::{Fx, gov_hosted};

type Saved = Rc<RefCell<Vec<(Vec<u8>, u64)>>>;

pub(super) fn test_keys(vault: &str) -> VaultKeys {
    let bytes = derive("kalem 7b driver test", b"7b vault");
    let mut buf = random_array().expect("an rng for the test keys");
    *buf = bytes;
    let pk = ProjectKey::from_bytes(buf);
    VaultKeys {
        rpid: vault.to_owned(),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    }
}

pub(super) fn fresh_state(device: &str) -> SyncState {
    SyncState {
        device: DeviceId::parse(device).expect("a test device"),
        lamport: 0,
        lease: 0,
        entries: BTreeMap::new(),
        pending: BTreeMap::new(),
        applying: BTreeMap::new(),
        parked: BTreeMap::new(),
        strays: BTreeMap::new(),
        cursor: None,
        pause: None,
        bulk_keep: BTreeSet::new(),
        opaque_hold: BTreeSet::new(),
        first_sync: None,
        first_sync_cleanup: Default::default(),
        remote_missing: Default::default(),
        adopted_reports: BTreeMap::new(),
        eol_forms: BTreeMap::new(),
        activity: Default::default(),
        history: Default::default(),
        provisional: false,
    }
}

pub(super) fn test_config() -> Config {
    Config::new(
        1,
        String::from("e35-test"),
        syncapply::in_scope,
        id_line_ident,
        1,
        None,
    )
}

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let rel = entry.path().strip_prefix(src).unwrap().to_owned();
            let target = dst.join(&rel);
            if entry.file_type().unwrap().is_dir() {
                std::fs::create_dir_all(&target).unwrap();
                stack.push(entry.path());
            } else {
                std::fs::copy(entry.path(), &target).unwrap();
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn open_split_driver(
    root: &Path,
    caps: Caps,
    gov: SharedGovernor,
    device: &str,
    keys: VaultKeys,
) -> (
    Driver<impl FnMut(&[u8], u64) -> Result<(), PersistFailed>>,
    Saved,
) {
    let saved: Saved = Rc::new(RefCell::new(Vec::new()));
    let recorder = Rc::clone(&saved);
    let persist = move |state: &[u8], floor: u64| {
        recorder.borrow_mut().push((state.to_vec(), floor));
        Ok(())
    };
    let driver = Driver::open_split_at(
        root,
        fresh_state(device),
        0,
        keys,
        Binding {
            remote_project_id: None,
            first_sync: true,
        },
        test_config(),
        caps,
        gov,
        persist,
        0xe35,
    )
    .expect("a synced book opens");
    (driver, saved)
}

fn node_path(tree: &BinderTree, id: &str) -> Option<String> {
    fn find(node: &crate::core::model::BinderNode, id: &str) -> Option<String> {
        if node.id == id {
            return Some(node.path.clone());
        }
        node.children.iter().find_map(|child| find(child, id))
    }
    find(&tree.manuscript, id)
}

fn drive_one<P>(driver: &mut Driver<P>, remote: &mut HostedRemote, now: u64) -> Option<u64>
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    loop {
        match driver.next(Millis::from_u64(now)) {
            Next::Remote(op) => {
                remote.set_now(Millis::from_u64(now));
                let response = remote.exec_proven(&op);
                driver.finish_proven(Millis::from_u64(now), response);
            }
            Next::Ask(Ask::FirstSync { .. }) => {
                driver.engine_mut().event(
                    Millis::from_u64(now),
                    Event::Answer(AskId::FirstSync, Choice::KeepBoth),
                );
            }
            Next::Ask(_) => panic!("the driver asks an unanswerable question"),
            Next::Wait(until) => return until.map(|at| at.as_u64()),
        }
    }
}

fn remote_snapshot(probe: &mut HostedRemote, now: u64) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for prefix in [Prefix::F, Prefix::B] {
        let mut after = None;
        loop {
            probe.set_now(Millis::from_u64(now));
            let (items, next) = match probe.exec(&RemoteOp::List {
                prefix,
                after: after.clone(),
            }) {
                Ok(Reply::Listed { items, next, .. }) => (items, next),
                _ => panic!("the probe lists"),
            };
            for row in items {
                out.push((row.key.as_str().to_owned(), row.version.as_str().to_owned()));
            }
            if next.is_none() {
                break;
            }
            after = next;
        }
    }
    out
}

fn drive_round<P>(
    drivers: &mut [(&mut Driver<P>, &mut HostedRemote)],
    probe: &mut HostedRemote,
    now: u64,
    seen: &mut Vec<(String, String)>,
) -> (bool, Option<u64>)
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    let mut due: Option<u64> = None;
    for (driver, remote) in drivers.iter_mut() {
        if let Some(at) = drive_one(driver, remote, now) {
            due = Some(due.map_or(at, |best| best.min(at)));
        }
    }
    let current = remote_snapshot(probe, now);
    let moved = current != *seen;
    *seen = current;
    if moved {
        for (driver, _) in drivers.iter_mut() {
            driver
                .engine_mut()
                .event(Millis::from_u64(now), Event::RemoteMoved);
        }
    }
    (moved, due)
}

fn drive_until_quiet<P>(
    drivers: &mut [(&mut Driver<P>, &mut HostedRemote)],
    probe: &mut HostedRemote,
    mut now: u64,
) -> u64
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    let mut seen = remote_snapshot(probe, now);
    let mut streak = 0;
    for _ in 0..200 {
        let (moved, due) = drive_round(drivers, probe, now, &mut seen);
        if moved {
            streak = 0;
        } else {
            streak += 1;
            if streak == 3 {
                return now;
            }
        }
        now = match due {
            Some(at) if at > now => at,
            _ => now + 5_000,
        };
    }
    panic!("the drivers never quieted after 200 rounds");
}

#[test]
fn hosted_smoke_twin() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    assert_eq!(
        meta(&fx.http, &fx.gov, fx.now)
            .expect("meta answers")
            .contract,
        "0.15",
        "the contract pin holds"
    );
    let token_b = match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::SignedIn(signed, _) => signed.token.expose().to_owned(),
        _ => panic!("the second device signs in"),
    };
    let tmp_a = tempfile::tempdir().unwrap();
    let tmp_b = tempfile::tempdir().unwrap();
    Project::create(tmp_a.path(), "Kitab").unwrap();
    copy_dir(tmp_a.path(), tmp_b.path());
    let caps = fx.bind().caps();
    let (mut a, _saved_a) = open_split_driver(
        tmp_a.path(),
        caps,
        gov_hosted(),
        "devaaaaa",
        test_keys(&fx.vault),
    );
    let (mut b, _saved_b) = open_split_driver(
        tmp_b.path(),
        caps,
        gov_hosted(),
        "devaaaab",
        test_keys(&fx.vault),
    );
    let mut remote_a = fx.bind();
    let mut remote_b =
        HostedRemote::bind(&fx.http, &gov_hosted(), fx.vault.clone(), &token_b, fx.now);
    let mut probe = fx.bind();
    let parent = a.project().binder_tree().unwrap().manuscript.id.clone();
    let created = a
        .project_mut()
        .node_create(&parent, NodeKind::Doc, "Perjalanan", None, None)
        .unwrap();
    let read = a.project().doc_read(&created.id).unwrap();
    a.project_mut()
        .doc_write(&created.id, "Hujan turun di Kedatangan.\n", &read.hash)
        .unwrap();
    let rel_a = node_path(&a.project().binder_tree().unwrap(), &created.id).unwrap();
    let bytes_a = std::fs::read(tmp_a.path().join(&rel_a)).unwrap();
    let keys = test_keys(&fx.vault);
    let blob = Key::parse(&format!("b/{}", bid(&keys.blob, &bytes_a))).unwrap();
    let body = kalem_sync_engine::vault::seal_blob(
        &keys,
        &blob,
        &BlobMeta {
            size: bytes_a.len() as u64,
            deflate: false,
        },
        &bytes_a,
    )
    .unwrap();
    let planted = probe.exec_proven(&RemoteOp::Put {
        epoch: Some(fx.epoch.clone()),
        key: blob.clone(),
        cond: Cond::IfNoneMatchAny,
        body,
    });
    let Ok(Reply::Stored {
        version: Some(blob_version),
        ..
    }) = planted.result
    else {
        panic!("the existing blob lands")
    };
    fx.http.set_tap();
    let now = drive_until_quiet(&mut [(&mut a, &mut remote_a)], &mut probe, super::NOW);
    let proof_get = format!("/v1/vaults/{}/o/{}", fx.vault, blob.as_str());
    assert!(
        fx.http
            .take_tap()
            .iter()
            .any(|call| call.method == "GET" && call.path == proof_get)
    );
    assert!(
        matches!(probe.exec_proven(&RemoteOp::Get { key: blob }).result,
        Ok(Reply::Object { version, .. }) if version == blob_version)
    );
    let now = drive_until_quiet(
        &mut [(&mut a, &mut remote_a), (&mut b, &mut remote_b)],
        &mut probe,
        now,
    );
    let rel_b = node_path(&b.project().binder_tree().unwrap(), &created.id)
        .unwrap_or_else(|| panic!("B is missing the scene"));
    let bytes_b = std::fs::read(tmp_b.path().join(&rel_b)).unwrap();
    assert!(bytes_a == bytes_b, "B holds the scene with its bytes");
    let read_b = b.project().doc_read(&created.id).unwrap();
    assert!(
        read_b.body == "Hujan turun di Kedatangan.\n",
        "B's store holds the scene"
    );
    b.project_mut()
        .doc_write(&created.id, "Gerimis di Kedatangan.\n", &read_b.hash)
        .unwrap();
    let now = drive_until_quiet(
        &mut [(&mut a, &mut remote_a), (&mut b, &mut remote_b)],
        &mut probe,
        now,
    );
    let read_a = a.project().doc_read(&created.id).unwrap();
    assert!(
        read_a.body == "Gerimis di Kedatangan.\n",
        "the edit on B reaches A"
    );
    let ident = Ident::parse(&created.id).expect("the manuscript id is a Sync identity");
    let file_key = keys.key_of(&rel_a, &IdentOf::Id(ident));
    b.project_mut().node_trash(&created.id).unwrap();
    let now = drive_until_quiet(
        &mut [(&mut a, &mut remote_a), (&mut b, &mut remote_b)],
        &mut probe,
        now,
    );
    b.project_mut().trash_delete(&created.id).unwrap();
    drive_until_quiet(
        &mut [(&mut a, &mut remote_a), (&mut b, &mut remote_b)],
        &mut probe,
        now,
    );
    let tomb = probe.exec_proven(&RemoteOp::Get {
        key: file_key.clone(),
    });
    let Ok(Reply::Object { body, .. }) = tomb.result else {
        panic!("the tomb occupies the same live key");
    };
    assert!(matches!(
        kalem_sync_engine::vault::open(&keys, &file_key, body.bytes()),
        Ok(kalem_sync_engine::vault::Opened::Tomb(_))
    ));
    for driver in [&a, &b] {
        let status = driver.status();
        assert!(
            !status.state_not_saved && status.pause.is_none(),
            "every persist landed and no question stands"
        );
    }
    let id_a = fx.signed.device_id.clone();
    device_delete(&fx.http, &fx.gov, fx.now, fx.token(), &id_a).expect("A's device deletes");
    let rows =
        crate::sync::hosted::devices(&fx.http, &fx.gov, fx.now, &token_b).expect("devices answers");
    for row in rows {
        device_delete(&fx.http, &fx.gov, fx.now, &token_b, &row.id).expect("B's device deletes");
    }
}

#[test]
fn a_boot_edit_lands_after_two_lost_feed_pages() {
    use crate::sync::http::Http;
    use crate::sync::stub::{Answer, Stub};
    use kalem_sync_engine::engine::{Done, Engine, Io, Step};
    use kalem_sync_engine::gov::{Governor, Policy};
    use kalem_sync_engine::local::Local;
    use kalem_sync_engine::model::{Lane, Origin};
    use kalem_sync_engine::remote::Fault;
    use kalem_sync_engine::sim::local::{MemLocal, MemLocalConfig};

    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let stub = Stub::start(|_| Answer::disconnect());
    let disconnected = Http::for_test(stub.base(), super::timeouts());
    let mut offline =
        HostedRemote::bind(&disconnected, &fx.gov, fx.vault.clone(), fx.token(), fx.now);
    let mut online = fx.bind();
    let keys = test_keys(&fx.vault);
    let mut cfg = test_config();
    cfg.blob_threshold = 1_000_000;
    let mut engine = Engine::new(
        fresh_state("devaaaaa"),
        0,
        test_keys(&fx.vault),
        Binding {
            remote_project_id: None,
            first_sync: false,
        },
        online.caps(),
        cfg,
    )
    .expect("engine opens");
    let mut local = MemLocal::new(MemLocalConfig {
        seed: 7,
        case_insensitive: false,
        history: true,
        project_id: None,
    });
    let path = "manuscript/a.md";
    let content = b"---\nid: s1scene1\n---\nAn edit while the feed is unavailable.\n".to_vec();
    let mut now = fx.now;
    local.write(now, path, content.clone(), Origin::Kalem);
    for event in local.poll(now) {
        engine.event(now, Event::Local(event));
    }
    now = Millis::from_u64(now.as_u64() + 11_000);
    let mut governor = Governor::with_policy(Policy::Hosted);
    let mut losses = 0;
    let mut pages = 0;
    let mut puts = 0;
    for _ in 0..80 {
        match engine.poll(now, &governor, &mut || 0) {
            Step::Io(Io::Local(op)) => engine.finish(now, Done::Local(local.exec(&op))),
            Step::Persist { .. } => engine.finish(now, Done::Persisted(Ok(()))),
            Step::Io(Io::Remote(op)) => {
                let response = match &op {
                    RemoteOp::Changes { .. } if losses < 2 => {
                        offline.set_now(now);
                        let response = offline.exec_proven(&op);
                        assert!(matches!(response.result, Err(Fault::Lost)));
                        losses += 1;
                        response
                    }
                    RemoteOp::Changes { .. } => {
                        online.set_now(now);
                        let reply = online.exec_proven(&op);
                        assert!(matches!(reply.result, Ok(Reply::Changes { .. })));
                        pages += 1;
                        reply
                    }
                    RemoteOp::Put { key, .. } => {
                        assert_eq!(losses, 2);
                        assert!(pages > 0, "a proved feed page lands before any write");
                        assert!(op.write_epoch() == Some(&fx.epoch));
                        assert!(governor.wait_until(now, Lane::Writes).is_none());
                        online.set_now(now);
                        let reply = online.exec_proven(&op);
                        assert!(matches!(reply.result, Ok(Reply::Stored { .. })));
                        let fetched = online.exec_proven(&RemoteOp::Get { key: key.clone() });
                        let Ok(Reply::Object { body, .. }) = fetched.result else {
                            panic!("the fake kept the write");
                        };
                        assert!(matches!(
                            kalem_sync_engine::vault::open(&keys, key, body.bytes()),
                            Ok(kalem_sync_engine::vault::Opened::File(file)) if file.content.as_slice() == content
                        ));
                        puts += 1;
                        reply
                    }
                    _ => panic!("unexpected remote operation"),
                };
                let judged = engine.judge_remote(response);
                governor.report_judged(now, &op, &judged, &mut || 0);
                engine.finish_judged(now, judged);
            }
            Step::Wait(Some(at)) if at > now && puts == 0 => now = at,
            Step::Wait(_) if puts == 1 => {
                assert!(
                    now.as_u64() - fx.now.as_u64() < 60_000,
                    "two short losses recover within the offline threshold"
                );
                assert!(governor.admits(now, Lane::Writes));
                assert!(stub.seen().len() >= 2);
                return;
            }
            Step::Wait(Some(at)) if at <= now => {}
            _ => panic!("expected a wake or one landed write"),
        }
    }
    panic!("the edit did not settle");
}
