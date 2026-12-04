use kalem_sync_engine::crypto::ids::bid;
use kalem_sync_engine::hist::{
    Coverage, HistoryCut, HistoryKey, HistoryPublication, HistoryServiceLimits, HistoryWrite,
    prepare_history,
};
use kalem_sync_engine::hosted::HistoryReserveResource;
use kalem_sync_engine::hosted::objects::SINGLE_PUT_MAX;
use kalem_sync_engine::meta::BlobMeta;
use kalem_sync_engine::model::{Key, Version};
use kalem_sync_engine::remote::{Cond, Current, Fault, HistoryRef, RemoteExec, RemoteOp, Reply};
use kalem_sync_engine::vault::seal_blob;

use super::*;

mod publication_grid;

fn history_key(counter: u64) -> HistoryKey {
    HistoryKey::new(DeviceId::parse("abcdefgh").unwrap(), counter).unwrap()
}

fn append(fx: &Fx, counter: u64, tip: Option<HistoryRef>, parent: Option<HistoryRef>) -> RemoteOp {
    let key = history_key(counter);
    let manifest = prepare_history(
        &fx.keys,
        &HistoryWrite {
            key: key.clone(),
            time: fx.now.as_u64(),
            reason: "manual",
            title: None,
            parent: (counter > 1).then(|| history_key(counter - 1)).as_ref(),
            previous: None,
            confirmed: counter - 1,
            publication: HistoryPublication::AfterGap,
            floors: &Default::default(),
            history_only_blob_sizes: &[],
            pub_id: None,
        },
        &HistoryCut {
            archive: Default::default(),
            witnesses: Default::default(),
            coverage: Coverage {
                file_max: 20 * 1024 * 1024,
                omitted: Default::default(),
                unknown: Default::default(),
            },
        },
        &HistoryServiceLimits {
            trial: true,
            single_put_max: SINGLE_PUT_MAX,
        },
    )
    .expect("fixture full fits");
    RemoteOp::HistoryAppend {
        epoch: Some(fx.epoch.clone()),
        key,
        tip,
        parent,
        body: manifest.candidate().seal(&fx.keys).unwrap(),
    }
}

fn stored(reply: Result<Reply, Fault>) -> Version {
    let Ok(Reply::Stored {
        version: Some(version),
        ..
    }) = reply
    else {
        panic!("expected a committed single PUT, got {:?}", reply.err());
    };
    version
}

#[test]
fn history_append_conflicts_use_exact_versions_against_the_fake() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let mut remote = fx.bind();
    let first = append(&fx, 1, None, None);
    let version = stored(remote.exec_proven(&first).result);
    let repeated = remote.exec_proven(&first);
    assert!(matches!(
        repeated.result,
        Ok(Reply::Precondition { current: Current::Known(Some(row)) }) if row.version == version
    ));

    let actual_tip = (history_key(1), version);
    let stale_ref = (history_key(1), Version::new("wrong-version".to_owned()));
    let stale_tip = append(&fx, 2, Some(stale_ref.clone()), None);
    let stale_parent = append(&fx, 2, Some(actual_tip.clone()), Some(stale_ref));
    for (op, fault) in [
        (stale_tip, Fault::StaleTip),
        (stale_parent, Fault::StaleParent),
    ] {
        let response = remote.exec_proven(&op);
        assert_eq!(response.result.err(), Some(fault));
        assert!(response.epoch.as_ref() == Some(&fx.epoch));
    }

    let key = Key::parse_remote(&history_key(2).wire_key()).unwrap();
    assert_eq!(
        remote.exec_proven(&RemoteOp::Get { key }).result.err(),
        Some(Fault::NotFound)
    );
    stored(
        remote
            .exec_proven(&append(&fx, 2, Some(actual_tip), None))
            .result,
    );
}

#[test]
fn history_reserve_leaves_the_same_blob_eligible_for_foreground_put() {
    let Some(fx) = Fx::setup(serde_json::json!({"limits": {"trial": {"storage": 1000}}})) else {
        return;
    };
    let mut remote = fx.bind();
    let content = b"one dependency";
    let key = Key::parse(&format!("b/{}", bid(&fx.keys.blob, content))).unwrap();
    let sealed = seal_blob(
        &fx.keys,
        &key,
        &BlobMeta {
            size: content.len() as u64,
            deflate: false,
        },
        content,
    )
    .unwrap();
    for op in [
        append(&fx, 1, None, None),
        RemoteOp::HistoryBlobCreate {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            body: sealed.clone(),
        },
    ] {
        let response = remote.exec_proven(&op);
        assert_eq!(
            response.result.err(),
            Some(Fault::HistoryReserve {
                resource: HistoryReserveResource::Bytes,
                wait: None
            })
        );
        assert!(response.epoch.as_ref() == Some(&fx.epoch));
    }
    assert!(
        remote
            .exec_proven(&RemoteOp::Get { key: key.clone() })
            .result
            .err()
            == Some(Fault::NotFound)
    );
    let foreground = RemoteOp::Put {
        epoch: Some(fx.epoch.clone()),
        key,
        cond: Cond::IfNoneMatchAny,
        body: sealed,
    };
    stored(remote.exec_proven(&foreground).result);
    assert!(
        fx.fake
            .seen()
            .iter()
            .all(|row| row.route.as_deref() != Some("upload-create")),
        "History writes used a single PUT"
    );
}

#[test]
fn c3_publisher_confirms_full_and_delta_through_fake_and_oracle() {
    use kalem_sync_engine::crypto::envelope::Context;
    use kalem_sync_engine::hist::Manifest;
    use kalem_sync_engine::sim::oracle::history as oracle;

    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let mut rig = Publisher::new(&fx);
    rig.settle();
    let mut oracle_base = None;
    for (counter, oid, bytes) in [
        (
            1,
            "1111111111111111111111111111111111111111",
            &b"original"[..],
        ),
        (
            2,
            "2222222222222222222222222222222222222222",
            &b"revised"[..],
        ),
    ] {
        let blob = rig.stage(oid, counter, bytes);
        rig.publish(oid, Some(bytes));
        let key = history_key(counter);
        let wire = key.wire_key();
        let reply = rig.read(Key::parse_remote(&wire).unwrap());
        let keys = Publisher::keys(&fx);
        let manifest = Manifest::open(&keys, &key, reply.bytes()).unwrap();
        assert_eq!(manifest.meta().full, counter == 1);
        let context = Context::new("hist", &fx.vault, &wire);
        let decoded = oracle::decode(reply.bytes(), keys.content.expose(), &context).unwrap();
        let cut = decoded.writer_checkpoint(oracle_base.as_ref()).unwrap();
        assert_eq!(cut.archive["Story.md"][0], blob.id());
        let opened =
            kalem_sync_engine::vault::open_blob(&keys, &blob, rig.read(blob.clone()).bytes())
                .unwrap();
        assert_eq!(opened.content.as_slice(), bytes);
        assert_eq!(
            oracle::head(Some(&cut), counter, None, &[blob.id()].into()),
            oracle::Head::Complete
        );
        oracle_base = Some(cut);
        assert_eq!(rig.engine.history_confirmed_oid(1), Some(oid));
        rig.refresh();
        assert_eq!(
            rig.history_gets, 0,
            "a confirmed head is current before the next listing"
        );
    }
    rig.restart(&fx);
    assert_eq!(
        rig.engine.history_confirmed_oid(1),
        Some("2222222222222222222222222222222222222222")
    );
    assert!(rig.engine.history_pending_oid().is_none());
}

struct Publisher {
    engine: kalem_sync_engine::engine::Engine,
    remote: HostedRemote,
    local: kalem_sync_engine::sim::local::MemLocal,
    gov: kalem_sync_engine::gov::Governor,
    now: Millis,
    saved: Vec<u8>,
    history_gets: usize,
    history_appends: usize,
    shared_gov: Option<SharedGovernor>,
}

impl Publisher {
    fn keys(fx: &Fx) -> VaultKeys {
        crate::sync::hosted_fake::smoke::test_keys(&fx.vault)
    }

    fn new(fx: &Fx) -> Self {
        Self::for_device(fx, "abcdefgh")
    }

    fn for_device(fx: &Fx, device: &str) -> Self {
        Self::with_transport(
            fx.bind(),
            &fx.vault,
            device,
            fx.now,
            crate::sync::hosted_fake::smoke::test_config(),
        )
    }

    fn with_transport(
        remote: HostedRemote,
        vault: &str,
        device: &str,
        now: Millis,
        config: kalem_sync_engine::plan::Config,
    ) -> Self {
        use kalem_sync_engine::engine::{Binding, Engine};
        use kalem_sync_engine::sim::local::{MemLocal, MemLocalConfig};
        let mut engine = Engine::new(
            crate::sync::hosted_fake::smoke::fresh_state(device),
            0,
            crate::sync::hosted_fake::smoke::test_keys(vault),
            Binding {
                remote_project_id: None,
                first_sync: false,
            },
            remote.caps(),
            config,
        )
        .unwrap();
        engine.set_history_interval(Some(1));
        Self {
            engine,
            remote,
            local: MemLocal::new(MemLocalConfig {
                seed: 10,
                case_insensitive: false,
                history: true,
                project_id: None,
            }),
            gov: kalem_sync_engine::gov::Governor::new(),
            now,
            saved: Vec::new(),
            history_gets: 0,
            history_appends: 0,
            shared_gov: None,
        }
    }

    fn stage(&mut self, oid: &str, time: u64, bytes: &[u8]) -> Key {
        use kalem_sync_engine::engine::history_write::HistoryCheckpoint;
        use kalem_sync_engine::model::IdentOf;
        let (row, size) = self
            .engine
            .history_archive_row("Story.md", &IdentOf::Out, bytes)
            .unwrap();
        let blob = row.blob.clone();
        assert!(
            self.engine
                .stage_history(
                    self.now,
                    HistoryCheckpoint {
                        oid,
                        time,
                        reason: "snapshot",
                        title: None,
                        after_gap: false,
                        restart: false,
                        trial: true,
                        cut: HistoryCut {
                            archive: [("Story.md".to_owned(), row)].into(),
                            witnesses: Default::default(),
                            coverage: Coverage {
                                file_max: 5_000_000,
                                omitted: Default::default(),
                                unknown: Default::default(),
                            },
                        },
                        blob_sizes: &[(blob.clone(), size)],
                    }
                )
                .unwrap()
        );
        blob
    }

    fn restart(&mut self, fx: &Fx) {
        self.reopen(fx);
        self.settle();
    }

    fn reopen(&mut self, fx: &Fx) {
        use kalem_sync_engine::engine::{Binding, Engine};
        self.engine = Engine::new(
            kalem_sync_engine::state::SyncState::parse(&self.saved).unwrap(),
            0,
            Self::keys(fx),
            Binding {
                remote_project_id: None,
                first_sync: false,
            },
            self.remote.caps(),
            crate::sync::hosted_fake::smoke::test_config(),
        )
        .unwrap();
        self.engine.set_history_interval(Some(1));
    }

    fn supply(&mut self, oid: &str, bytes: &[u8]) {
        let key = self
            .engine
            .history_blob_needed(self.now)
            .expect("blob is owed")
            .key
            .clone();
        assert!(self.engine.supply_history_blob(self.now, oid, &key, bytes));
    }

    fn read(&mut self, key: Key) -> kalem_sync_engine::remote::Body {
        let Ok(Reply::Object { body, .. }) = self.remote.exec_proven(&RemoteOp::Get { key }).result
        else {
            panic!("the fake saved the published object");
        };
        body
    }

    fn refresh(&mut self) {
        use kalem_sync_engine::engine::Event;
        self.engine.event(self.now, Event::RemoteMoved);
        self.now = Millis::from_u64(self.now.as_u64() + 1200);
        self.settle();
    }

    fn settle(&mut self) {
        for _ in 0..64 {
            if self.step().is_some() {
                return;
            }
        }
        panic!("did not settle");
    }

    fn publish(&mut self, oid: &str, bytes: Option<&[u8]>) {
        for _ in 0..64 {
            if self.engine.history_confirmed_oid(1) == Some(oid) {
                return;
            }
            if let Some(blob) = self.engine.history_blob_needed(self.now) {
                let key = blob.key.clone();
                assert!(
                    self.engine
                        .supply_history_blob(self.now, oid, &key, bytes.unwrap())
                );
            }
            if self.step().is_some() {
                assert!(
                    self.engine.history_blob_needed(self.now).is_some(),
                    "publication became idle before confirmation"
                );
            }
        }
        panic!("no durable publication");
    }

    fn step(&mut self) -> Option<Option<Millis>> {
        self.step_with(|remote, op| remote.exec_proven(&op))
    }

    fn step_with(
        &mut self,
        exec: impl FnOnce(&mut HostedRemote, RemoteOp) -> kalem_sync_engine::remote::RemoteResult,
    ) -> Option<Option<Millis>> {
        use kalem_sync_engine::engine::{Done, Io, Step};
        use kalem_sync_engine::local::Local;
        let step = if let Some(gov) = &self.shared_gov {
            self.engine.poll(self.now, &gov.lock(), &mut || 0)
        } else {
            self.engine.poll(self.now, &self.gov, &mut || 0)
        };
        match step {
            Step::Persist { state, .. } => {
                self.saved = state;
                self.engine.finish(self.now, Done::Persisted(Ok(())));
            }
            Step::Io(Io::Local(op)) => self
                .engine
                .finish(self.now, Done::Local(self.local.exec(&op))),
            Step::Io(Io::Remote(op)) => {
                if matches!(&op, RemoteOp::Get { key } if key.as_str().starts_with("h/")) {
                    self.history_gets += 1;
                }
                if matches!(op, RemoteOp::HistoryAppend { .. }) {
                    self.history_appends += 1;
                }
                if matches!(
                    op,
                    RemoteOp::HistoryAppend { .. } | RemoteOp::HistoryBlobCreate { .. }
                ) {
                    assert!(kalem_sync_engine::state::SyncState::parse(&self.saved).is_ok());
                    let saved = serde_json::from_slice::<serde_json::Value>(&self.saved).unwrap();
                    assert!(
                        saved["historyRead"]["outbox"].is_object(),
                        "durable outbox before write"
                    );
                }
                self.remote.set_now(self.now);
                let fenced = op.is_fenced_write();
                let reported = self.shared_gov.as_ref().map(|_| op.clone());
                let judged = self.engine.judge_remote(exec(&mut self.remote, op));
                if let Some((gov, op)) = self.shared_gov.as_ref().zip(reported) {
                    gov.lock().report_judged(self.now, &op, &judged, &mut || 0);
                }
                let fenced_reply = matches!(judged.result(), Err(Fault::StaleEpoch))
                    || (fenced && matches!(judged.result(), Err(Fault::ThinningBusy(_))));
                assert_eq!(self.engine.finish_judged(self.now, judged), !fenced_reply);
            }
            Step::Wait(next) => return Some(next),
            Step::Ask(_) => panic!("no ask in the publication fixture"),
        }
        None
    }
}

#[test]
fn c3_publisher_crash_boundaries_keep_owed_checkpoint_and_local_bytes() {
    use kalem_sync_engine::model::Origin;

    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let mut rig = Publisher::new(&fx);
    rig.local.write(
        rig.now,
        ".git/local-draft",
        b"local draft".to_vec(),
        Origin::Kalem,
    );
    rig.settle();
    let oid = "3333333333333333333333333333333333333333";
    let bytes = b"immutable checkpoint";
    let blob = rig.stage(oid, 3, bytes);
    assert!(rig.step().is_none(), "intent persisted");
    let staged = rig.saved.clone();

    rig.restart(&fx);
    assert_eq!(rig.engine.history_pending_oid(), Some(oid));
    assert_eq!(rig.engine.history_confirmed_oid(1), None);
    rig.supply(oid, bytes);
    assert!(rig.step().is_none(), "dependency stored");
    let disk: serde_json::Value = serde_json::from_slice(&rig.saved).unwrap();
    let original: serde_json::Value = serde_json::from_slice(&staged).unwrap();
    assert_eq!(
        disk["historyRead"]["outbox"],
        original["historyRead"]["outbox"]
    );
    assert_eq!(rig.local.get(".git/local-draft"), Some(&b"local draft"[..]));

    rig.reopen(&fx);
    assert_eq!(rig.engine.history_pending_oid(), Some(oid));
    for _ in 0..64 {
        if rig.history_appends == 1 {
            break;
        }
        if let Some(Some(at)) = rig.step() {
            rig.now = rig.now.max(at);
        }
    }
    assert_eq!(
        rig.history_appends, 1,
        "reopen proves the existing dependency and appends"
    );
    rig.read(Key::parse_remote(&history_key(1).wire_key()).unwrap());
    assert_eq!(rig.engine.history_confirmed_oid(1), None);
    let disk: serde_json::Value = serde_json::from_slice(&rig.saved).unwrap();
    let original: serde_json::Value = serde_json::from_slice(&staged).unwrap();
    assert_eq!(
        disk["historyRead"]["outbox"],
        original["historyRead"]["outbox"]
    );
    rig.reopen(&fx);
    for _ in 0..64 {
        if rig.engine.history_confirmed_oid(1) == Some(oid) {
            break;
        }
        if let Some(Some(at)) = rig.step() {
            rig.now = rig.now.max(at);
        }
    }
    assert_eq!(rig.engine.history_pending_oid(), None);
    assert_eq!(rig.engine.history_confirmed_oid(1), Some(oid));
    assert_eq!(rig.history_appends, 1);
    assert_eq!(rig.local.get(".git/local-draft"), Some(&b"local draft"[..]));

    let stored = rig.read(blob.clone());
    let opened =
        kalem_sync_engine::vault::open_blob(&Publisher::keys(&fx), &blob, stored.bytes()).unwrap();
    assert_eq!(opened.content.as_slice(), bytes);
}

#[test]
#[ignore = "timing: serial high-key vault rewrite with a pending archive"]
fn c3_publisher_timing_high_key_outbox_rewrite() {
    use std::time::{Duration, Instant};

    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let mut rig = Publisher::new(&fx);
    rig.settle();
    rig.stage("4444444444444444444444444444444444444444", 4, b"pending");
    assert!(rig.step().is_none());
    let mut image: serde_json::Value = serde_json::from_slice(&rig.saved).unwrap();
    let mut packed = Vec::with_capacity(10_000 * 32);
    for counter in 1u64..=10_000 {
        packed.extend_from_slice(&u128::from(counter).to_be_bytes());
        packed.extend_from_slice(&counter.to_be_bytes());
        packed.extend_from_slice(b"abcdefgh");
    }
    image["historyRead"]["floors"] = kalem_sync_engine::crypto::encoding::to_b64url(&packed).into();
    let encoded = serde_json::to_vec(&image).unwrap();
    let state = kalem_sync_engine::state::SyncState::parse(&encoded).unwrap();
    assert_eq!(state.history.floors.len(), 10_000);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.json");
    let mut worst = Duration::ZERO;
    for _ in 0..8 {
        let start = Instant::now();
        let bytes = state.to_json();
        crate::sync::store::write_vault(&crate::core::fs::StdFs, &path, bytes.as_bytes()).unwrap();
        worst = worst.max(start.elapsed());
    }
    assert_eq!(
        crate::sync::store::read_vault(&crate::core::fs::StdFs, &path)
            .unwrap()
            .unwrap()
            .history
            .floors
            .len(),
        10_000
    );
    println!(
        "History outbox vault rewrite: 10,000 keys, {} bytes, worst {worst:?}",
        std::fs::metadata(path).unwrap().len()
    );
}

#[test]
fn c4_late_delta_cannot_displace_the_retargeted_full() {
    use kalem_sync_engine::hist::Manifest;

    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let mut remote = fx.bind();
    let first = append(&fx, 1, None, None);
    let RemoteOp::HistoryAppend {
        key: base_key,
        body: base_body,
        ..
    } = &first
    else {
        unreachable!()
    };
    let version = stored(remote.exec_proven(&first).result);
    let base = Manifest::open(&fx.keys, base_key, base_body.bytes())
        .unwrap()
        .materialize(None)
        .unwrap();
    let key = history_key(2);
    let prepared = prepare_history(
        &fx.keys,
        &HistoryWrite {
            key: key.clone(),
            time: 2,
            reason: "manual",
            title: None,
            parent: Some(base_key),
            previous: Some(&base),
            confirmed: 1,
            publication: HistoryPublication::Continuous,
            floors: base.witnesses(),
            history_only_blob_sizes: &[],
            pub_id: None,
        },
        &HistoryCut {
            archive: base.archive().clone(),
            witnesses: base.witnesses().clone(),
            coverage: base.coverage().clone(),
        },
        &HistoryServiceLimits {
            trial: true,
            single_put_max: SINGLE_PUT_MAX,
        },
    )
    .unwrap();
    assert!(!prepared.candidate().meta().full);
    let tx_id = prepared.candidate().meta().tx_id;
    let stale = (base_key.clone(), Version::new("old-tip".into()));
    let old_delta = RemoteOp::HistoryAppend {
        epoch: Some(fx.epoch.clone()),
        key: key.clone(),
        tip: Some(stale.clone()),
        parent: Some(stale),
        body: prepared.candidate().seal(&fx.keys).unwrap(),
    };
    let repair = prepared.equivalent_full().seal(&fx.keys).unwrap();
    let repaired = stored(
        remote
            .exec_proven(&RemoteOp::HistoryAppend {
                epoch: Some(fx.epoch.clone()),
                key: key.clone(),
                tip: Some((base_key.clone(), version)),
                parent: None,
                body: repair.clone(),
            })
            .result,
    );
    let wire = Key::parse_remote(&key.wire_key()).unwrap();
    let late = remote.exec_proven(&old_delta).result;
    match late {
        Ok(Reply::Precondition {
            current: Current::Known(Some(row)),
        }) => {
            assert!(row.key == wire);
            assert!(row.version == repaired);
            assert_eq!(row.hash, Some(*repair.sha256()));
            eprintln!("pinned fake rejected the late delta with 412");
        }
        Err(Fault::StaleTip) => eprintln!("pinned fake rejected the late delta with stale_tip"),
        _ => panic!("unexpected late response"),
    }
    let Ok(Reply::Object { version, body, .. }) =
        remote.exec_proven(&RemoteOp::Get { key: wire }).result
    else {
        panic!("the repaired key must still exist");
    };
    assert!(version == repaired);
    assert_eq!(body.bytes(), repair.bytes());
    let saved = Manifest::open(&fx.keys, &key, body.bytes()).unwrap();
    assert!(saved.meta().full);
    assert_eq!(saved.meta().tx_id, tx_id);
}
