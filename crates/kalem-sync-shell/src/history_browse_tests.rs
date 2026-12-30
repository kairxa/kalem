use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use kalem_core::sync_model::{SyncAccountStatus, SyncOnlineHistoryListResult};
use kalem_sync_engine::crypto::ids::bid;
use kalem_sync_engine::crypto::multipart::part_hash;
use kalem_sync_engine::hist::{
    ArchiveRow, Coverage, HistoryCut, HistoryKey, HistoryPublication, HistoryServiceLimits,
    HistoryWrite, Manifest, Materialized, prepare_history,
};
use kalem_sync_engine::hosted::account::{AccountState, account_from_text};
use kalem_sync_engine::hosted::objects::{SINGLE_PUT_MAX, VAULT_EPOCH_HEADER};
use kalem_sync_engine::hosted::{Method, Request};
use kalem_sync_engine::meta::BlobMeta;
use kalem_sync_engine::model::{Ident, Key};
use kalem_sync_engine::vault::{VaultKeys, seal_blob};

use crate::hosted::with_browse_opts;
use crate::http::{CancelFlag, Http, SendError, Timeouts};
use crate::stub;
use crate::worker::Feed;
use crate::worker::history_browse::{BrowseContext, HistoryBrowseOp, HistoryBrowseReq};
use crate::worker_tests::{
    ACCOUNT, RPID, RigOpts, advance_until, book, open_and_settle_on, rig, test_keys, wait_for,
};

struct StubObj {
    version: String,
    body: Vec<u8>,
}

fn make_history_key(dev: &str, counter: u64) -> HistoryKey {
    HistoryKey::parse(&format!("h/{dev}/{counter:013}")).expect("valid history key")
}

fn add_blob(objs: &mut BTreeMap<String, StubObj>, keys: &VaultKeys, body: &[u8]) -> Key {
    let id = bid(&keys.blob, body);
    let key = Key::parse(&format!("b/{id}")).expect("blob key");
    let sealed = seal_blob(
        keys,
        &key,
        &BlobMeta {
            size: body.len() as u64,
            deflate: false,
        },
        body,
    )
    .expect("seal blob");
    objs.insert(
        key.as_str().to_owned(),
        StubObj {
            version: format!("v-{}", objs.len() + 1),
            body: sealed.bytes().to_vec(),
        },
    );
    key
}

#[allow(clippy::too_many_arguments)]
fn add_manifest(
    objs: &mut BTreeMap<String, StubObj>,
    keys: &VaultKeys,
    dev: &str,
    counter: u64,
    time: u64,
    reason: &str,
    title: Option<&str>,
    parent: Option<(&str, u64)>,
    previous: Option<&Materialized>,
    archive: BTreeMap<String, ArchiveRow>,
) -> Manifest {
    let key = make_history_key(dev, counter);
    let parent_key = parent.map(|(d, c)| make_history_key(d, c));
    let publication = if parent_key.is_some() && previous.is_some() {
        HistoryPublication::Continuous
    } else {
        HistoryPublication::AfterGap
    };
    let prepared = prepare_history(
        keys,
        &HistoryWrite {
            key: key.clone(),
            time,
            reason,
            title,
            parent: parent_key.as_ref(),
            previous,
            confirmed: counter.saturating_sub(1),
            publication,
            floors: &Default::default(),
            history_only_blob_sizes: &[],
            pub_id: None,
        },
        &HistoryCut {
            archive,
            witnesses: Default::default(),
            coverage: Coverage {
                file_max: 20 * 1024 * 1024,
                omitted: Default::default(),
                unknown: Default::default(),
            },
        },
        &HistoryServiceLimits {
            trial: false,
            single_put_max: SINGLE_PUT_MAX,
        },
    )
    .expect("prepare history");
    let body = prepared.candidate().seal(keys).expect("seal manifest");
    let opened = Manifest::open_bounded(keys, &key, body.bytes(), 4 * 1024 * 1024)
        .expect("reopen manifest")
        .0;
    objs.insert(
        key.wire_key(),
        StubObj {
            version: format!("v-{}", objs.len() + 1),
            body: body.bytes().to_vec(),
        },
    );
    opened
}

fn hex_hash(bytes: &[u8]) -> String {
    let h = part_hash(bytes);
    let mut out = String::with_capacity(64);
    for b in h {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn start_vault_stub(initial: BTreeMap<String, StubObj>) -> stub::Stub {
    let store = Arc::new(Mutex::new(initial));
    let next_cursor = Arc::new(Mutex::new(0usize));
    stub::Stub::start(move |req| {
        let mut map = store.lock().unwrap();
        let prefix = format!("/v1/vaults/{RPID}");
        if req.method == "GET" && req.path.starts_with(&format!("{prefix}/objects")) {
            let filter = req
                .path
                .split('?')
                .nth(1)
                .and_then(|q| {
                    q.split('&')
                        .find_map(|p| p.strip_prefix("prefix="))
                        .map(|v| v.replace("%2F", "/"))
                })
                .unwrap_or_default();
            let items: Vec<_> = map
                .iter()
                .filter(|(k, _)| k.starts_with(&filter))
                .map(|(k, obj)| {
                    serde_json::json!({
                        "key": k,
                        "version": obj.version,
                        "size": obj.body.len(),
                        "hash": hex_hash(&obj.body),
                        "parts": 1,
                        "modified": 1_800_000_003_000u64,
                    })
                })
                .collect();
            let body =
                serde_json::json!({ "items": items, "next": null, "cursor": "c1" }).to_string();
            return stub::Answer::json(200, &body).header(VAULT_EPOCH_HEADER, "browse-epoch-1");
        }
        if req.method == "GET" && req.path.starts_with(&format!("{prefix}/changes")) {
            let mut seen_cur = next_cursor.lock().unwrap();
            let already = req.path.contains("since=");
            let items: Vec<_> = if already {
                Vec::new()
            } else {
                *seen_cur += 1;
                map.iter()
                    .map(|(k, obj)| {
                        serde_json::json!({
                            "key": k,
                            "version": obj.version,
                            "size": obj.body.len(),
                            "hash": hex_hash(&obj.body),
                            "parts": 1,
                            "modified": 1_800_000_003_000u64,
                        })
                    })
                    .collect()
            };
            let body =
                serde_json::json!({ "changes": items, "cursor": "c1", "more": false }).to_string();
            return stub::Answer::json(200, &body).header(VAULT_EPOCH_HEADER, "browse-epoch-1");
        }
        if let Some(key) = req.path.strip_prefix(&format!("{prefix}/o/")) {
            if req.method == "GET" {
                if let Some(obj) = map.get(key) {
                    return stub::Answer::status(200)
                        .header(VAULT_EPOCH_HEADER, "browse-epoch-1")
                        .header("ETag", &format!("\"{}\"", obj.version))
                        .header("Kalem-Hash", &hex_hash(&obj.body))
                        .header("Kalem-Parts", "1")
                        .body(obj.body.clone());
                }
                return stub::Answer::status(404).header(VAULT_EPOCH_HEADER, "browse-epoch-1");
            }
            if req.method == "PUT" {
                let version = format!("v-{}", map.len() + 1);
                let hash = hex_hash(&req.body);
                let size = req.body.len();
                map.insert(
                    key.to_owned(),
                    StubObj {
                        version: version.clone(),
                        body: req.body.clone(),
                    },
                );
                let body = serde_json::json!({
                    "object": {
                        "key": key,
                        "version": version,
                        "size": size,
                        "hash": hash,
                        "parts": 1,
                        "modified": 1_800_000_003_000u64,
                    }
                })
                .to_string();
                return stub::Answer::json(201, &body)
                    .header(VAULT_EPOCH_HEADER, "browse-epoch-1")
                    .header("ETag", &format!("\"{version}\""));
            }
        }
        stub::Answer::status(404).header(VAULT_EPOCH_HEADER, "browse-epoch-1")
    })
}

#[test]
fn multi_device_list_inspect_delta_chain_read_blob_and_readonly_account() {
    let keys = test_keys(RPID);
    let mut objs = BTreeMap::new();

    let body_v1 = b"---\nid: s1\ntitle: Scene One\n---\nFirst draft.\n";
    let body_v2 = b"---\nid: s1\ntitle: Scene One\n---\nRevised second draft.\n";
    let body_b1 = b"---\nid: s2\ntitle: Scene Two\n---\nFrom second laptop.\n";
    let bkey_v1 = add_blob(&mut objs, &keys, body_v1);
    let bkey_v2 = add_blob(&mut objs, &keys, body_v2);
    let bkey_b1 = add_blob(&mut objs, &keys, body_b1);

    let mut arch_a1 = BTreeMap::new();
    arch_a1.insert(
        "manuscript/s1.md".to_owned(),
        ArchiveRow {
            blob: bkey_v1,
            size: body_v1.len() as u64,
            live_key: None,
            ident: Ident::parse("s1"),
        },
    );
    let m_a1 = add_manifest(
        &mut objs,
        &keys,
        "devoneaa",
        1,
        1_800_000_001_000,
        "idle",
        None,
        None,
        None,
        arch_a1,
    );
    let mat_a1 = m_a1.materialize(None).expect("materialize full");

    let mut arch_a2 = BTreeMap::new();
    arch_a2.insert(
        "manuscript/s1.md".to_owned(),
        ArchiveRow {
            blob: bkey_v2.clone(),
            size: body_v2.len() as u64,
            live_key: None,
            ident: Ident::parse("s1"),
        },
    );
    let _ = add_manifest(
        &mut objs,
        &keys,
        "devoneaa",
        2,
        1_800_000_003_000,
        "manual",
        Some("After polish"),
        Some(("devoneaa", 1)),
        Some(&mat_a1),
        arch_a2,
    );

    let mut arch_b1 = BTreeMap::new();
    arch_b1.insert(
        "manuscript/s2.md".to_owned(),
        ArchiveRow {
            blob: bkey_b1,
            size: body_b1.len() as u64,
            live_key: None,
            ident: Ident::parse("s2"),
        },
    );
    let _ = add_manifest(
        &mut objs,
        &keys,
        "devtwobb",
        1,
        1_800_000_002_000,
        "idle",
        None,
        None,
        None,
        arch_b1,
    );

    let stub = start_vault_stub(objs);
    let r = rig(RigOpts {
        hosted_vault: true,
        door_base: Some(stub.base().to_owned()),
        ..RigOpts::default()
    });
    let (_dir, _root, project, _) = book("Browse Test");
    let shared = project.shared();
    let handle = r.host.start();
    open_and_settle_on(&handle, &r.host, &project);

    assert!(advance_until(&r.host, &handle, || {
        handle
            .snapshot()
            .book
            .as_ref()
            .is_some_and(|b| b.history_inventory.confirmed && b.history_inventory.bytes > Some(0))
    }));

    let snap = handle.snapshot();
    let nonce = snap
        .book
        .as_ref()
        .and_then(|b| b.binding_nonce.clone())
        .expect("binding nonce");
    let (epoch, _) = handle.account_session();
    assert!(handle.validate_active_binding(&shared, epoch, &nonce));

    let make_ctx = || BrowseContext {
        shared: shared.clone(),
        binding_nonce: nonce.clone(),
        account_epoch: epoch,
        cancel: CancelFlag::new(),
        deadline: Instant::now() + Duration::from_secs(10),
    };

    let (tx, rx) = mpsc::channel();
    assert!(handle.history_browse(HistoryBrowseReq {
        ctx: make_ctx(),
        op: HistoryBrowseOp::List {
            cursor: None,
            limit: 25,
            device: None,
            done: tx,
        },
    }));
    let SyncOnlineHistoryListResult::Ok(list) = rx.recv_timeout(Duration::from_secs(10)).unwrap()
    else {
        panic!("expected Ok list");
    };
    assert_eq!(list.items.len(), 3);
    assert_eq!(list.items[0].device, "devoneaa");
    assert_eq!(list.items[0].counter, 2);
    assert_eq!(list.items[0].title.as_deref(), Some("After polish"));
    assert_eq!(list.items[0].device_tag.len(), 4);
    assert!(
        list.items[0]
            .device_tag
            .chars()
            .all(|c| "GHJKLMNPQRSTVWXY".contains(c))
    );
    assert_eq!(list.items[1].device, "devtwobb");
    assert_eq!(list.items[1].counter, 1);
    assert_eq!(list.items[2].device, "devoneaa");
    assert_eq!(list.items[2].counter, 1);

    let (tx_i, rx_i) = mpsc::channel();
    assert!(handle.history_browse(HistoryBrowseReq {
        ctx: make_ctx(),
        op: HistoryBrowseOp::Inspect {
            device: "devoneaa".to_owned(),
            counter: 2,
            done: tx_i,
        },
    }));
    let inspected = rx_i.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    assert_eq!(inspected.counter, 2);
    assert_eq!(inspected.files.len(), 1);
    assert!(inspected.files.contains_key("manuscript/s1.md"));
    let fp = inspected.snapshot_fingerprint.clone();

    let (tx_b, rx_b) = mpsc::channel();
    assert!(handle.history_browse(HistoryBrowseReq {
        ctx: make_ctx(),
        op: HistoryBrowseOp::ReadBlob {
            device: "devoneaa".to_owned(),
            counter: 2,
            archive_path: "manuscript/s1.md".to_owned(),
            done: tx_b,
        },
    }));
    let blob = rx_b.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    assert_eq!(blob.raw_bytes.as_slice(), body_v2);
    assert_eq!(blob.blob_id, bkey_v2.as_str());
    assert_ne!(blob.snapshot_fingerprint, fp);
    assert_eq!(blob.snapshot_fingerprint.len(), 64);

    let mut read_only = account_from_text(r#"{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"read_only","trialUntil":1893500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1894709600000,"notice":null,"paused":[],"limits":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"usage":{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}"#).unwrap();
    read_only.state = AccountState::ReadOnly;
    handle.account_view(ACCOUNT, &read_only);
    assert!(wait_for(Duration::from_secs(5), || {
        handle
            .snapshot()
            .account
            .as_ref()
            .and_then(|a| a.view.as_ref())
            .is_some_and(|v| matches!(v.state, SyncAccountStatus::ReadOnly))
    }));

    let (tx_ro, rx_ro) = mpsc::channel();
    assert!(handle.history_browse(HistoryBrowseReq {
        ctx: make_ctx(),
        op: HistoryBrowseOp::List {
            cursor: None,
            limit: 10,
            device: None,
            done: tx_ro,
        },
    }));
    let ro_list = rx_ro.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(matches!(ro_list, SyncOnlineHistoryListResult::Ok(l) if l.items.len() == 3));

    handle.shutdown();
    drop(stub);
}

#[test]
fn oversized_streaming_http_get_cuts_early_and_returns_too_large() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut req_buf = [0u8; 1024];
            let _ = stream.read(&mut req_buf);
            let body = vec![b'x'; 4096];
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
        }
    });

    let http = Http::for_test(
        &format!("http://{addr}/"),
        Timeouts {
            connect: Duration::from_secs(2),
            first_byte_base: Duration::from_secs(2),
            first_byte_per_mb: Duration::ZERO,
            stall: Duration::from_secs(2),
            poll: Duration::from_millis(5),
        },
    );
    let req = Request::new(
        Method::Get,
        "/v1/vaults/test/o/h/devoneaa/0000000000001".to_owned(),
    );
    let cancel = CancelFlag::new();
    let out = with_browse_opts(cancel, 64, || http.send(&req, Some("tok")));
    assert_eq!(out.err(), Some(SendError::TooLarge));
    let _ = server.join();
}

#[test]
fn direct_cancellation_on_drain_signout_supersession_and_binding_revocation() {
    let r = rig(RigOpts::default());
    let (_dir, _root, project, _) = book("Cancel Test");
    let shared = project.shared();
    let handle = r.host.start();
    open_and_settle_on(&handle, &r.host, &project);

    let nonce = handle
        .snapshot()
        .book
        .as_ref()
        .and_then(|b| b.binding_nonce.clone())
        .unwrap();
    let (epoch, _) = handle.account_session();
    assert!(handle.validate_active_binding(&shared, epoch, &nonce));

    let flag1 = CancelFlag::new();
    let (tx1, _rx1) = mpsc::channel();
    handle.history_browse(HistoryBrowseReq {
        ctx: BrowseContext {
            shared: shared.clone(),
            binding_nonce: nonce.clone(),
            account_epoch: epoch,
            cancel: flag1.clone(),
            deadline: Instant::now() + Duration::from_secs(10),
        },
        op: HistoryBrowseOp::List {
            cursor: None,
            limit: 10,
            device: None,
            done: tx1,
        },
    });

    let flag2 = CancelFlag::new();
    let (tx2, _rx2) = mpsc::channel();
    handle.history_browse(HistoryBrowseReq {
        ctx: BrowseContext {
            shared: shared.clone(),
            binding_nonce: nonce.clone(),
            account_epoch: epoch,
            cancel: flag2.clone(),
            deadline: Instant::now() + Duration::from_secs(10),
        },
        op: HistoryBrowseOp::List {
            cursor: None,
            limit: 10,
            device: None,
            done: tx2,
        },
    });
    assert!(flag1.is_cancelled());

    assert!(handle.drain(&shared));
    assert!(flag2.is_cancelled());

    let flag3 = CancelFlag::new();
    let (tx3, _rx3) = mpsc::channel();
    handle.history_browse(HistoryBrowseReq {
        ctx: BrowseContext {
            shared: shared.clone(),
            binding_nonce: nonce.clone(),
            account_epoch: epoch,
            cancel: flag3.clone(),
            deadline: Instant::now() + Duration::from_secs(10),
        },
        op: HistoryBrowseOp::List {
            cursor: None,
            limit: 10,
            device: None,
            done: tx3,
        },
    });
    handle.signed_out(ACCOUNT);
    assert!(flag3.is_cancelled());
    assert!(!handle.validate_active_binding(&shared, epoch, &nonce));

    handle.shutdown();
}
