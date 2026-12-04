use std::time::Instant;

use git2::Oid;
use kalem_sync_engine::crypto::envelope::{self, Context};
use kalem_sync_engine::crypto::multipart::part_hash;
use kalem_sync_engine::model::{B3, IdentOf, Stamp};
use kalem_sync_engine::remote::RemoteResult;
use kalem_sync_engine::sim::oracle::history::{Checkpoint, decode, decode_blob};

use super::*;
use crate::core::git::checkpoint::{Omission, OmissionKind, Omissions, capture_fixture::Fixture};
use crate::sync::history_capture::{
    reader::CaptureReader,
    replay::{Queued, Replay},
    walk::Walk,
};
use crate::sync::worker::{Publication, PublishTurn, supply_history_blob};

mod book;
mod capacity;
mod growth;
mod multi_device;
mod recovery;
mod revalidation;

const LIMIT: u64 = 5_000_000;
const STORY: &str = "manuscript/Story.md";
const BOOK: &[u8] = b"id: book\ntitle: Book\n";
const VERSIONS: [&[u8]; 3] = [
    b"---\ntitle: Story\n---\nFirst archive.\n",
    b"---\ntitle: Story\n---\nUntitled archive.\n",
    b"---\ntitle: Story\n---\nAfter the gap.\n",
];
const LIVE_PATH: &str = STORY;
const LIVE: &[u8] = b"---\ntitle: Live\n---\nCurrent live content.\n";

#[derive(Clone, Copy, Debug)]
enum Mutation {
    Clean,
    SkipSnapshot,
    WrongBlob,
    MissingPath,
    MissingDeltaPath,
    WrongParent,
}

#[derive(Debug, Eq, PartialEq)]
enum Violation {
    OwedSnapshot,
    ExactArchiveBytes,
    UnprovenBlob,
    ExactArchivePaths,
    ExactDeltaParent,
    ArchiveOnlyZeroExtraGets,
}

struct Authored {
    fixture: Fixture,
    owed: [Oid; 3],
    gap: Oid,
}

impl Authored {
    fn new() -> Self {
        let fixture = Fixture::new();
        let omissions = Omissions {
            omissions: vec![
                Omission {
                    path: b"large.bin".to_vec(),
                    kind: OmissionKind::TooLarge,
                },
                Omission {
                    path: b"private.bin".to_vec(),
                    kind: OmissionKind::Excluded,
                },
            ],
            overflow_scope: Some(b"uncertain".to_vec()),
        };
        let trees: [Oid; 3] = std::array::from_fn(|index| {
            let story = fixture.blob(VERSIONS[index]);
            let manuscript = fixture.raw_tree(&[(b"Story.md", 0o100644, story)]);
            fixture.project_tree(&[(b"manuscript", 0o040000, manuscript)])
        });
        let first = fixture.version(trees[0], &[], Some(&omissions));
        let second = fixture.version(trees[1], &[first], Some(&omissions));
        let gap = fixture.version(trees[1], &[second], None);
        let third = fixture.version(trees[2], &[gap], Some(&omissions));
        fixture
            .repo
            .reference("refs/heads/publication", third, true, "authored fixture")
            .unwrap();
        fixture.repo.set_head("refs/heads/publication").unwrap();
        std::fs::create_dir(fixture.root().join("manuscript")).unwrap();
        std::fs::write(fixture.root().join(STORY), b"later unsigned worktree edit").unwrap();
        Self {
            fixture,
            owed: [first, second, third],
            gap,
        }
    }

    fn reader(&self) -> CaptureReader {
        CaptureReader::open(
            self.fixture.root(),
            self.fixture.repo.path(),
            self.fixture.context(None, true).into(),
        )
        .unwrap()
    }

    fn discover(&self) -> Vec<Queued> {
        let context = self.fixture.context(None, true).into();
        let mut walk = Walk::new(
            self.fixture.root().into(),
            self.fixture.repo.path().into(),
            None,
        );
        let mut replay = Replay::default();
        for _ in 0..128 {
            if !walk.turn(&context, &mut replay) {
                assert!(replay.parked.is_none() && replay.unreadable.is_none());
                let queue = replay.queue;
                assert_eq!(
                    queue.iter().map(|row| row.oid.0).collect::<Vec<_>>(),
                    self.owed
                );
                assert!(queue[0].gap.is_none() && queue[1].gap.is_none());
                let gap = queue[2].gap.unwrap();
                assert_eq!(gap.first.0, self.gap);
                assert_eq!(gap.last.0, self.gap);
                return queue;
            }
        }
        panic!("capture did not finish")
    }
}

struct LivePointer {
    key: Key,
    blob: Key,
    stamp: Stamp,
    wire: Vec<u8>,
}

impl LivePointer {
    fn plant(fx: &Fx, rig: &mut Publisher) -> Self {
        use kalem_sync_engine::meta::{BlobRef, FileMeta, RULE};
        use kalem_sync_engine::vault::seal_file;

        let keys = Publisher::keys(fx);
        let key = keys.key_of(LIVE_PATH, &IdentOf::NoId);
        let blob = Key::parse(&format!("b/{}", bid(&keys.blob, LIVE))).unwrap();
        let stamp = Stamp {
            counter: 12,
            device: DeviceId::parse("dbbbbbbb").unwrap(),
        };
        let blob_body = seal_blob(
            &keys,
            &blob,
            &BlobMeta {
                size: LIVE.len() as u64,
                deflate: false,
            },
            LIVE,
        )
        .unwrap();
        let file_body = seal_file(
            &keys,
            &key,
            &FileMeta {
                path: LIVE_PATH.into(),
                stamp: stamp.clone(),
                base: None,
                size: LIVE.len() as u64,
                blake3: B3::of(LIVE),
                deflate: false,
                blob: Some(BlobRef {
                    id: blob.id().into(),
                    size: LIVE.len() as u64,
                }),
                ident: None,
                rule: RULE,
            },
            &[],
        )
        .unwrap();
        let wire = file_body.bytes().to_vec();
        for (key, body) in [(blob.clone(), blob_body), (key.clone(), file_body)] {
            stored(
                rig.remote
                    .exec_proven(&RemoteOp::Put {
                        epoch: Some(fx.epoch.clone()),
                        key,
                        cond: Cond::IfNoneMatchAny,
                        body,
                    })
                    .result,
            );
        }
        Self {
            key,
            blob,
            stamp,
            wire,
        }
    }

    fn check(&self, fx: &Fx, rig: &mut Publisher) {
        let keys = Publisher::keys(fx);
        assert_eq!(rig.local.get(LIVE_PATH), Some(LIVE));
        assert!(rig.read(self.key.clone()).bytes() == self.wire);
        let blob = rig.read(self.blob.clone());
        assert!(open_blob_independently(fx, &keys, &self.blob, blob.bytes()) == LIVE);
    }
}

struct Accepted {
    key: HistoryKey,
    version: Version,
    wire: Vec<u8>,
}

impl Accepted {
    fn inspect(
        self,
        fx: &Fx,
        rig: &mut Publisher,
        full: bool,
        expected: &[u8],
        prior: Option<&Checkpoint>,
        live: &LivePointer,
    ) -> Result<Checkpoint, Violation> {
        let wire_key = self.key.wire_key();
        let key = Key::parse_remote(&wire_key).unwrap();
        let response = rig.remote.exec_proven(&RemoteOp::Get { key }).result;
        let Ok(Reply::Object { version, body, .. }) = response else {
            panic!("the fake must retain an accepted publication")
        };
        assert!(version == self.version && body.bytes() == self.wire);
        let keys = Publisher::keys(fx);
        let context = Context::new("hist", &fx.vault, &wire_key);
        let decoded = decode(&self.wire, keys.content.expose(), &context).unwrap();
        assert_eq!(decoded.is_full(), full);
        assert_eq!(
            decoded.parent(),
            prior.map(|cut| cut.identity["counter"].as_u64().unwrap())
        );
        let cut = decoded.writer_checkpoint(prior).unwrap();
        assert_eq!(cut.identity["title"], serde_json::Value::Null);
        assert_eq!(cut.identity["reason"], "snapshot");
        assert_eq!(cut.identity["time"], 1_792_678_440_000_u64);
        assert_eq!(
            cut.coverage,
            serde_json::json!({
                "fileMax": LIMIT, "omitted": {"large.bin": "too_large", "private.bin": "excluded"}, "unknown": ["uncertain"]
            })
        );
        let expected_paths = ["kalem.yaml", STORY];
        if !cut.archive.keys().map(String::as_str).eq(expected_paths) {
            return Err(Violation::ExactArchivePaths);
        }
        assert_eq!(cut.witnesses.len(), 1);
        assert_eq!(
            cut.witnesses.get(live.key.id()),
            Some(&(live.stamp.counter, live.stamp.device.as_str().to_owned()))
        );
        for (path, bytes) in [(STORY, expected), ("kalem.yaml", BOOK)] {
            let row = &cut.archive[path];
            let id = bid(&keys.blob, bytes);
            let live_ref = (path == STORY).then(|| live.key.id());
            assert_eq!(row, &serde_json::json!([id, bytes.len(), live_ref, null]));
            let blob = Key::parse(&format!("b/{id}")).unwrap();
            let stored = rig.read(blob.clone());
            if open_blob_independently(fx, &keys, &blob, stored.bytes()) != bytes {
                return Err(Violation::ExactArchiveBytes);
            }
        }
        Ok(cut)
    }
}

fn open_blob_independently(fx: &Fx, keys: &VaultKeys, key: &Key, wire: &[u8]) -> Vec<u8> {
    decode_blob(
        wire,
        keys.content.expose(),
        &Context::new("blob", &fx.vault, key.as_str()),
    )
    .unwrap()
}

fn wrong_blob(fx: &Fx, key: &Key) -> RemoteResult {
    let keys = Publisher::keys(fx);
    let wrong = b"wrong plaintext";
    let body = envelope::seal(
        keys.content.expose(),
        &Context::new("blob", &fx.vault, key.as_str()),
        &kalem_sync_engine::meta::build_blob(&BlobMeta {
            size: wrong.len() as u64,
            deflate: false,
        }),
        wrong,
    )
    .unwrap();
    let charged = body.len() as u64;
    let response = fx
        .http
        .send(
            &Request::new(
                Method::Put,
                format!("/v1/vaults/{}/o/{}", fx.vault, key.as_str()),
            )
            .header("If-None-Match", "*".into())
            .header(
                kalem_sync_engine::hosted::objects::VAULT_EPOCH_HEADER,
                fx.epoch.as_str().into(),
            )
            .header("Kalem-Hash", crate::sync::hosted::hex256(&part_hash(&body)))
            .header("Content-Length", charged.to_string())
            .bytes(body),
            Some(fx.token()),
        )
        .unwrap();
    assert_eq!(response.status(), 201);
    RemoteResult {
        account_stamp: None,
        charged,
        epoch: Some(fx.epoch.clone()),
        result: kalem_sync_engine::hosted::objects::put_response(&response)
            .map_err(|_| Fault::UnusableResponse),
        budget_key: None,
    }
}

fn stage(reader: &CaptureReader, rig: &mut Publisher, front: Queued) {
    stage_capture(reader, rig, front, true);
}

fn stage_capture(reader: &CaptureReader, rig: &mut Publisher, front: Queued, trial: bool) {
    let mut capture = Publication::open(reader, front, LIMIT, false).unwrap();
    for _ in 0..1024 {
        match capture.turn(rig.now, &mut rig.engine, trial) {
            PublishTurn::More => {}
            PublishTurn::Staged => return,
            PublishTurn::Hold => panic!("authored publication held during preflight"),
        }
    }
    panic!("publication did not stage")
}

fn omit_published_story(fx: &Fx, key: &HistoryKey, body: &[u8], full: bool) -> Vec<u8> {
    use kalem_sync_engine::hist::{Manifest, ManifestPayload};

    let keys = Publisher::keys(fx);
    let manifest = Manifest::open(&keys, key, body).ok().unwrap();
    let mut meta = manifest.meta().clone();
    assert_eq!(meta.full, full);
    meta.deflate = false;
    let mut files = manifest.payload().files.clone();
    assert!(files.remove(STORY).is_some());
    let mut removed = manifest.payload().removed.clone();
    if !full {
        assert!(removed.insert(STORY.into()));
    }
    let payload = ManifestPayload {
        files,
        removed,
        observations: manifest.payload().observations.clone(),
        coverage: manifest.payload().coverage.clone(),
    };
    let context = Context::new("hist", &fx.vault, &key.wire_key());
    envelope::seal(
        keys.content.expose(),
        &context,
        &meta.canonical_json(),
        &payload.canonical_json(),
    )
    .unwrap()
}

fn send(
    fx: &Fx,
    rig: &mut Publisher,
    reader: &CaptureReader,
    front: Queued,
    parent: Option<&HistoryRef>,
    mutation: Mutation,
) -> Result<Accepted, Violation> {
    let mut accepted = None;
    let mut rejected_parent = false;
    let oid = front.oid.0.to_string();
    for _ in 0..128 {
        supply_history_blob(reader, rig.now, &mut rig.engine);
        let wait = rig.step_with(|remote, mut op| {
            if let RemoteOp::HistoryBlobCreate { key, .. } = &op
                && matches!(mutation, Mutation::WrongBlob)
                && key.id() == bid(&Publisher::keys(fx).blob, VERSIONS[0])
            {
                return wrong_blob(fx, key);
            }
            let RemoteOp::HistoryAppend {
                epoch,
                key,
                tip,
                parent: condition,
                body,
                ..
            } = &mut op
            else {
                return remote.exec_proven(&op);
            };
            if let Some((_, version)) = condition.as_mut()
                && matches!(mutation, Mutation::WrongParent)
            {
                *version = Version::new("stale-parent".into());
            }
            let full = condition.is_none();
            let mismatch = condition.as_ref() != parent;
            let key = key.clone();
            let (wire, reply) = if matches!(
                (mutation, full),
                (Mutation::MissingPath, true) | (Mutation::MissingDeltaPath, false)
            ) {
                let wire = omit_published_story(fx, &key, body.bytes(), full);
                let reference = |(key, version): &HistoryRef| {
                    format!("{} {}", key.wire_key(), version.as_str())
                };
                let tip = tip.as_ref().map_or_else(|| "*".into(), reference);
                let parent = condition.as_ref().map(reference);
                let epoch = epoch.as_ref().unwrap();
                let response = super::super::put_history(
                    fx,
                    &fx.vault,
                    epoch,
                    &key.wire_key(),
                    &wire,
                    &tip,
                    parent.as_deref(),
                );
                assert_eq!(response.status(), 201);
                let reply = RemoteResult {
                    account_stamp: None,
                    charged: wire.len() as u64,
                    epoch: Some(epoch.clone()),
                    result: Ok(Reply::Stored {
                        receipt: None,
                        version: crate::sync::hosted::other_key_version(&response),
                    }),
                    budget_key: None,
                };
                (wire, reply)
            } else {
                (body.bytes().to_vec(), remote.exec_proven(&op))
            };
            if mismatch {
                assert_eq!(reply.result.as_ref().err(), Some(&Fault::StaleParent));
                rejected_parent = true;
            } else {
                assert!(
                    accepted
                        .replace(Accepted {
                            key,
                            wire,
                            version: match &reply.result {
                                Ok(Reply::Stored {
                                    version: Some(version),
                                    ..
                                }) => version.clone(),
                                _ => panic!("the fake did not accept the exact append"),
                            },
                        })
                        .is_none()
                );
            }
            reply
        });
        if rejected_parent {
            assert_eq!(rig.engine.history_pending_oid(), Some(oid.as_str()));
            return Err(Violation::ExactDeltaParent);
        }
        if rig.engine.history_waits_on_unproven_read() {
            assert!(accepted.is_none(), "nothing was appended");
            return Err(Violation::UnprovenBlob);
        }
        if rig.engine.history_confirmed_oid(1) == Some(&oid)
            && rig.engine.history_pending_oid().is_none()
        {
            return Ok(accepted.expect("a server commit precedes durable confirmation"));
        }
        continue_publication(rig, wait);
    }
    panic!("publication did not confirm")
}

fn continue_publication(rig: &mut Publisher, wait: Option<Option<Millis>>) {
    if rig.engine.history_blob_needed(rig.now).is_some() {
        return;
    }
    match wait {
        Some(Some(at)) if at > rig.now => rig.now = at,
        Some(next) => {
            let status = rig.engine.status(&rig.gov);
            panic!(
                "writer stopped before confirmation: wake={next:?}, pending={}, hold={:?}, history={:?}, live_due={}",
                rig.engine.history_pending_oid().is_some(),
                rig.engine.history_publish_hold(rig.now),
                status.history_wait,
                rig.engine.live_work_due(rig.now, &rig.gov),
            )
        }
        None => {}
    }
}

fn saved_outbox(rig: &Publisher) -> serde_json::Value {
    serde_json::from_slice::<serde_json::Value>(&rig.saved).unwrap()["historyRead"]["outbox"]
        .clone()
}

fn persist_intent(rig: &mut Publisher, oid: &str) -> serde_json::Value {
    for _ in 0..128 {
        let wait = rig.step();
        let outbox = saved_outbox(rig);
        if outbox["oid"] == oid {
            return outbox;
        }
        continue_publication(rig, wait);
    }
    panic!("intent never reached durable storage")
}

fn grid(fx: &Fx, mutation: Mutation) -> Result<(), Violation> {
    let authored = Authored::new();
    let reader = authored.reader();
    let queue = authored.discover();
    let mut rig = Publisher::new(fx);
    let live = LivePointer::plant(fx, &mut rig);
    rig.settle();
    let mut prior = None;
    let mut accepted_tip = None;
    let mut confirmed = Vec::new();
    for (index, (front, bytes)) in queue.into_iter().zip(VERSIONS).enumerate() {
        if index == 1 && matches!(mutation, Mutation::SkipSnapshot) {
            continue;
        }
        stage(&reader, &mut rig, front);
        let parent = accepted_tip.as_ref().filter(|_| front.gap.is_none());
        let accepted = send(fx, &mut rig, &reader, front, parent, mutation)?;
        accepted_tip = Some((accepted.key.clone(), accepted.version.clone()));
        prior = Some(accepted.inspect(
            fx,
            &mut rig,
            prior.is_none() || front.gap.is_some(),
            bytes,
            prior.as_ref(),
            &live,
        )?);
        confirmed.push(front.oid.0);
    }
    assert_eq!(rig.local.get(LIVE_PATH), Some(LIVE));
    let mut fresh = Publisher::for_device(fx, "dccccccc");
    fresh.settle();
    live.check(fx, &mut fresh);
    let state = kalem_sync_engine::state::SyncState::parse(&fresh.saved).unwrap();
    let (tip, version) = accepted_tip.unwrap();
    let head = &state.history.heads[tip.device()];
    assert!(head.evidence.key == tip && head.version == version && head.archive_complete);
    if confirmed != authored.owed {
        return Err(Violation::OwedSnapshot);
    }
    Ok(())
}

#[test]
fn authored_publication_grid_rejects_snapshot_blob_path_and_parent_mutants() {
    for (mutation, expected) in [
        (Mutation::Clean, Ok(())),
        (Mutation::SkipSnapshot, Err(Violation::OwedSnapshot)),
        (Mutation::WrongBlob, Err(Violation::UnprovenBlob)),
        (Mutation::MissingPath, Err(Violation::ExactArchivePaths)),
        (
            Mutation::MissingDeltaPath,
            Err(Violation::ExactArchivePaths),
        ),
        (Mutation::WrongParent, Err(Violation::ExactDeltaParent)),
    ] {
        let Some(fx) = Fx::setup(serde_json::json!({})) else {
            return;
        };
        let result = measure(&fx, mutation, || grid(&fx, mutation));
        assert_eq!(result, expected, "{mutation:?}");
    }
}

#[derive(Clone, Copy, Debug)]
enum Crash {
    AfterIntent,
    AfterBlob,
    BeforeConfirmation,
    AfterConfirmation,
}

fn crash_grid(fx: &Fx, stop: Crash) {
    let authored = Authored::new();
    let front = authored.discover()[0];
    let oid = front.oid.0.to_string();
    let reader = authored.reader();
    let mut rig = Publisher::new(fx);
    let live = LivePointer::plant(fx, &mut rig);
    rig.settle();
    stage(&reader, &mut rig, front);

    let staged = persist_intent(&mut rig, &oid);
    assert_eq!(rig.engine.history_pending_oid(), Some(oid.as_str()));
    let mut landed = None;
    if !matches!(stop, Crash::AfterIntent) {
        for _ in 0..128 {
            supply_history_blob(&reader, rig.now, &mut rig.engine);
            let mut blob_stored = false;
            let wait = rig.step_with(|remote, op| {
                let response = remote.exec_proven(&op);
                match op {
                    RemoteOp::HistoryBlobCreate { .. } => {
                        assert!(matches!(response.result, Ok(Reply::Stored { .. })));
                        blob_stored = true;
                    }
                    RemoteOp::HistoryAppend { key, body, .. } => {
                        let Ok(Reply::Stored {
                            version: Some(version),
                            ..
                        }) = &response.result
                        else {
                            panic!("the fake refused the fixture append");
                        };
                        landed = Some(Accepted {
                            key,
                            version: version.clone(),
                            wire: body.bytes().to_vec(),
                        });
                    }
                    _ => {}
                }
                response
            });
            continue_publication(&mut rig, wait);
            if (blob_stored && matches!(stop, Crash::AfterBlob))
                || (landed.is_some() && matches!(stop, Crash::BeforeConfirmation))
                || rig.engine.history_confirmed_oid(1) == Some(oid.as_str())
            {
                break;
            }
        }
    }
    if !matches!(stop, Crash::AfterConfirmation) {
        assert!(
            saved_outbox(&rig) == staged,
            "confirmation is still owed on disk"
        );
    }
    rig.restart(fx);
    let reader = authored.reader();
    let accepted = match stop {
        Crash::AfterIntent | Crash::AfterBlob => {
            assert!(landed.is_none());
            assert_eq!(rig.engine.history_pending_oid(), Some(oid.as_str()));
            send(fx, &mut rig, &reader, front, None, Mutation::Clean).unwrap()
        }
        Crash::BeforeConfirmation => {
            assert!(rig.engine.history_confirmed_oid(1).is_none());
            assert!(rig.engine.history_pending_oid() == Some(oid.as_str()));
            assert!(saved_outbox(&rig) == staged);
            landed.expect("the exact server append survived before local confirmation")
        }
        Crash::AfterConfirmation => {
            assert_eq!(rig.engine.history_confirmed_oid(1), Some(oid.as_str()));
            assert!(rig.engine.history_pending_oid().is_none());
            landed.unwrap()
        }
    };
    let tip = (accepted.key.clone(), accepted.version.clone());
    accepted
        .inspect(fx, &mut rig, true, VERSIONS[0], None, &live)
        .unwrap();
    assert_eq!(rig.local.get(LIVE_PATH), Some(LIVE));
    let mut fresh = Publisher::for_device(fx, "dccccccc");
    fresh.settle();
    live.check(fx, &mut fresh);
    let state = kalem_sync_engine::state::SyncState::parse(&fresh.saved).unwrap();
    let head = &state.history.heads[tip.0.device()];
    assert!(head.evidence.key == tip.0 && head.version == tip.1 && head.archive_complete);
}

#[test]
fn authored_publication_grid_crashes_keep_exactly_the_owed_oid() {
    for stop in [
        Crash::AfterIntent,
        Crash::AfterBlob,
        Crash::BeforeConfirmation,
        Crash::AfterConfirmation,
    ] {
        let Some(fx) = Fx::setup(serde_json::json!({})) else {
            return;
        };
        measure(&fx, stop, || crash_grid(&fx, stop));
    }
}

fn measure<T: std::fmt::Debug>(fx: &Fx, label: impl std::fmt::Debug, run: impl FnOnce() -> T) -> T {
    let begin = fx.fake.seen().len();
    fx.http.set_tap();
    let start = Instant::now();
    let result = run();
    let elapsed = start.elapsed();
    let requests = fx.fake.seen().len() - begin;
    let bytes: usize = fx
        .http
        .take_tap()
        .iter()
        .map(|entry| entry.body.len())
        .sum();
    println!(
        "publication grid {label:?}: {result:?}, {requests} requests, {bytes} upload bytes, {elapsed:?}"
    );
    result
}

fn archive_only(fx: &Fx, force_extra_get: bool) -> Result<(), Violation> {
    use kalem_sync_engine::hist::ArchiveRow;

    let keys = Publisher::keys(fx);
    let witness = keys.key_of("manuscript/Witness.md", &IdentOf::NoId);
    let stamp = Stamp {
        counter: 12,
        device: DeviceId::parse("dbbbbbbb").unwrap(),
    };
    let witness_id = kalem_sync_engine::crypto::ids::decode_id(witness.id()).unwrap();
    let missing = Key::parse(&format!("b/{}", bid(&keys.blob, b"missing archived bytes"))).unwrap();
    let key = history_key(1);
    let cut = HistoryCut {
        archive: [(
            "archive/Only.md".into(),
            ArchiveRow {
                blob: missing.clone(),
                size: 22,
                live_key: None,
                ident: None,
            },
        )]
        .into(),
        witnesses: [(witness_id, stamp.clone())].into(),
        coverage: Coverage {
            file_max: LIMIT,
            omitted: Default::default(),
            unknown: Default::default(),
        },
    };
    let body = prepare_history(
        &keys,
        &HistoryWrite {
            key: key.clone(),
            time: 1,
            reason: "snapshot",
            title: None,
            parent: None,
            previous: None,
            confirmed: 0,
            publication: HistoryPublication::AfterGap,
            floors: &cut.witnesses,
            history_only_blob_sizes: &[],
            pub_id: None,
        },
        &cut,
        &HistoryServiceLimits {
            trial: true,
            single_put_max: SINGLE_PUT_MAX,
        },
    )
    .unwrap()
    .candidate()
    .seal(&keys)
    .unwrap();
    let wire = key.wire_key();
    let expected = decode(
        body.bytes(),
        keys.content.expose(),
        &Context::new("hist", &fx.vault, &wire),
    )
    .unwrap()
    .writer_checkpoint(None)
    .unwrap();
    assert!(expected.witnesses.contains_key(witness.id()));
    let mut remote = fx.bind();
    stored(
        remote
            .exec_proven(&RemoteOp::HistoryAppend {
                epoch: Some(fx.epoch.clone()),
                key,
                tip: None,
                parent: None,
                body,
            })
            .result,
    );
    let mut fresh = Publisher::for_device(fx, "dccccccc");
    let mut injected = false;
    for _ in 0..128 {
        let terminal = fresh.step_with(|remote, op| {
            let reply = remote.exec_proven(&op);
            if force_extra_get
                && !injected
                && matches!(&op, RemoteOp::Get { key } if key.as_str() == wire)
            {
                let extra = remote.exec_proven(&RemoteOp::Get {
                    key: missing.clone(),
                });
                assert_eq!(extra.result.err(), Some(Fault::NotFound));
                injected = true;
            }
            reply
        });
        if terminal.is_some() {
            break;
        }
    }
    let state = kalem_sync_engine::state::SyncState::parse(&fresh.saved).unwrap();
    let head = &state.history.heads[history_key(1).device()];
    assert!(!head.archive_complete);
    assert!(state.history.floors.get(&witness_id) == Some(&stamp));
    let trace = fx.http.take_tap();
    let extras = trace
        .iter()
        .filter(|row| row.method == "GET" && row.path.ends_with(missing.as_str()))
        .count();
    let requests = trace.len();
    let bytes: usize = trace.iter().map(|row| row.body.len()).sum();
    println!(
        "publication grid archive-only wire: {requests} requests, {bytes} upload bytes, {extras} missing archive GETs"
    );
    if extras != 0 {
        return Err(Violation::ArchiveOnlyZeroExtraGets);
    }
    Ok(())
}

#[test]
fn authored_publication_grid_missing_archive_blob_preserves_witness_without_get() {
    for (mutated, expected) in [
        (false, Ok(())),
        (true, Err(Violation::ArchiveOnlyZeroExtraGets)),
    ] {
        let Some(fx) = Fx::setup(serde_json::json!({})) else {
            return;
        };
        let start = Instant::now();
        fx.http.set_tap();
        let result = archive_only(&fx, mutated);
        println!(
            "publication grid archive-only extra GET {mutated}: {result:?}, {:?}",
            start.elapsed()
        );
        assert_eq!(result, expected);
    }
}
