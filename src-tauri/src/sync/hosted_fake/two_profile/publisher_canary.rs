use std::sync::OnceLock;
use std::thread::ThreadId;

use kalem_sync_engine::crypto::{
    encoding::to_b64url,
    ids::{bid, decode_id},
};
use kalem_sync_engine::model::{B3, Version};
use kalem_sync_engine::vault::open_blob;

use super::*;
use crate::core::{captured_log_for, captured_log_position, report};
use crate::sync::worker::Feed;

const TITLE: &str = "l51-private-snapshot-title";
const PATH: &str = "manuscript/l51-private-archive-marker.md";
const CONTENT: &[u8] = b"l51-private-archive-content\n";
const WRITE_CLASS: &str = "Kalem-Write-Class";
const PARENT: &str = "Kalem-History-Parent";
const TIP: &str = "Kalem-History-Tip";
const HASH: &str = "Kalem-Hash";
const HOLD_LOG: &str = "sync: History publication is held with a pending local version";
const CONSENT_MESSAGE: &str = "this book is not ready for synced History";

type Marker = (&'static str, String);

#[derive(Debug, Default)]
pub(super) struct PublisherProbe {
    worker: OnceLock<ThreadId>,
    pending: GetGateSignal,
    refuse: AtomicBool,
    stale_parent: AtomicBool,
    stale_tip: AtomicBool,
}

#[derive(Debug, Default)]
struct GetGateSignal {
    entered: Mutex<Option<mpsc::Sender<()>>>,
    release: Mutex<Option<mpsc::Receiver<()>>>,
}

impl PublisherProbe {
    pub(super) fn exec(
        &self,
        remote: &mut dyn VaultRemote,
        now: Millis,
        op: &RemoteOp,
    ) -> RemoteResult {
        self.worker.get_or_init(|| std::thread::current().id());
        if !matches!(op, RemoteOp::HistoryAppend { .. }) {
            return remote.exec_at(now, op);
        }
        if let Some(entered) = self.pending.entered.lock().unwrap().take() {
            let release = self.pending.release.lock().unwrap().take().unwrap();
            let _ = entered.send(());
            let _ = release.recv_timeout(Duration::from_secs(20));
        }
        if !self.refuse.load(Ordering::SeqCst) {
            return remote.exec_at(now, op);
        }
        let mut request = op.clone();
        let RemoteOp::HistoryAppend { parent, tip, .. } = &mut request else {
            unreachable!()
        };
        let (condition, seen, expected) = if self.stale_parent.load(Ordering::SeqCst) {
            (tip, &self.stale_tip, Fault::StaleTip)
        } else {
            (parent, &self.stale_parent, Fault::StaleParent)
        };
        condition.as_mut().expect("append has a CAS condition").1 =
            Version::new("superseded-by-canary".into());
        let response = remote.exec_at(now, &request);
        assert_eq!(response.result.as_ref().err(), Some(&expected));
        seen.store(true, Ordering::SeqCst);
        response
    }
}

pub(super) fn supply_account_view(w: &World) {
    let gov = w.a.slot.govs().get_or(&w.account, || w.fx.gov.clone());
    let now = w.clock.now();
    let view = crate::sync::hosted::account(&w.fx.http, &gov, now, w.fx.token()).unwrap();
    w.a.handle.account_view(&w.account, &view);
}

fn request_history(w: &World, binding_nonce: String) -> Result<(), IpcError> {
    let (done, reply) = mpsc::channel();
    w.a.handle.send(Msg::HistoryConsent {
        shared: w.project_a.shared(),
        binding_nonce,
        on: true,
        done,
    });
    let mut answer = None;
    tick_until(&[&w.a], &w.clock, "History consent is acknowledged", || {
        answer = reply.try_recv().ok();
        answer.is_some()
    });
    answer.unwrap()
}

fn wait_for_head(w: &World, previous: Option<&HistoryKey>) -> (HistoryKey, String) {
    let mut accepted = None;
    let mut ticks = 0;
    tick_until(
        &[&w.a],
        &w.clock,
        "the publisher saves the accepted head",
        || {
            let state = history_state(w, &w.a);
            accepted = state
                .history
                .heads
                .get(&state.device)
                .filter(|head| head.archive_complete && previous != Some(&head.evidence.key))
                .map(|head| (head.evidence.key.clone(), head.version.as_str().to_owned()));
            ticks += 1;
            if accepted.is_none() && ticks == TICKS {
                let book = w.a.snapshot().book.unwrap();
                let publication = book.history_publication;
                let ops = w.a.ops();
                panic!(
                    "publisher head missing: stage={:?} wait={:?} stop={:?} pending={} parked={} gap={} floors={} heads={} appended={} history_blobs={}",
                    book.stage,
                    book.history_wait,
                    book.write_stop,
                    publication.pending_uploads,
                    publication.parked_oid.is_some(),
                    publication.gap,
                    state.history.floors.len(),
                    state.history.heads.len(),
                    ops.contains(&"HistoryAppend"),
                    ops.contains(&"HistoryBlobCreate")
                );
            }
            accepted.is_some()
        },
    );
    accepted.unwrap()
}

fn snapshot(w: &World, title: Option<&str>) -> (git2::Oid, git2::Oid) {
    let version = w.project_a.history_snapshot(title).unwrap();
    let shared = w.project_a.shared();
    let repo = git2::Repository::open(shared.checkpoint_git_dir().unwrap()).unwrap();
    let commit = repo
        .find_commit(git2::Oid::from_str(&version.id).unwrap())
        .unwrap();
    assert!(
        commit
            .message()
            .unwrap()
            .contains("\nKalem-Checkpoint: v1."),
        "publisher canary snapshot has a signed checkpoint"
    );
    (commit.id(), commit.tree_id())
}

fn capture_archive_only(w: &World) -> (git2::Oid, git2::Oid) {
    let (entered, ready) = mpsc::channel();
    *w.a.gate.entered.lock().unwrap() = Some(entered);
    w.a.gate.any.store(true, Ordering::SeqCst);
    w.a.gate.armed.store(true, Ordering::SeqCst);
    w.a.handle.send(Msg::Retry);
    tick_until(
        &[&w.a],
        &w.clock,
        "the worker is between remote turns",
        || ready.try_recv().is_ok(),
    );

    let path = w.root_a.join(PATH);
    std::fs::write(&path, CONTENT).unwrap();
    let ids = snapshot(w, Some(TITLE));
    std::fs::remove_file(&path).unwrap();
    w.a.gate.released.store(true, Ordering::SeqCst);
    ids
}

fn observed_put<'a>(traffic: &'a [Tapped], key: &str) -> &'a Tapped {
    let suffix = format!("/o/{key}");
    traffic
        .iter()
        .find(|r| r.method == "PUT" && r.path.ends_with(&suffix))
        .expect("the production worker sent the object")
}

fn header<'a>(req: &'a Tapped, name: &str) -> &'a str {
    req.headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
        .unwrap_or_else(|| panic!("the production request has the {name} header"))
}

fn publication_markers(
    keys: &VaultKeys,
    traffic: &[Tapped],
    first: &(HistoryKey, String),
    second: &HistoryKey,
) -> Vec<Marker> {
    let first_put = observed_put(traffic, &first.0.wire_key());
    assert!(header(first_put, TIP) == "*", "FirstAppendHasEmptyTip");
    let delta_put = observed_put(traffic, &second.wire_key());
    let exact_parent = format!("{} {}", first.0.wire_key(), first.1);
    assert!(
        header(delta_put, PARENT) == exact_parent,
        "AppendHasExactParent"
    );
    assert!(header(delta_put, TIP) == exact_parent, "AppendHasExactTip");
    let base = Manifest::open(keys, &first.0, &first_put.body)
        .ok()
        .unwrap()
        .materialize(None)
        .unwrap();
    let delta = Manifest::open(keys, second, &delta_put.body).ok().unwrap();
    assert!(
        delta.meta().title.as_deref() == Some(TITLE),
        "MarkedSnapshotTitle"
    );
    assert!(!delta.meta().full && delta.meta().parent == Some(first.0.counter()));
    let cut = delta.materialize(Some(&base)).unwrap();
    let row = cut.archive().get(PATH).expect("MarkedArchivePath");
    assert!(
        row.blob.id() == bid(&keys.blob, CONTENT),
        "MarkedArchiveBlob"
    );
    let put = observed_put(traffic, row.blob.as_str());
    assert!(
        header(put, WRITE_CLASS) == "history",
        "ArchivePutHasHistoryWriteClass"
    );
    let blob = open_blob(keys, &row.blob, &put.body).expect("the marked archive blob opens");
    assert!(blob.content.as_slice() == CONTENT, "MarkedArchiveBytes");

    let (witness, stamp) = cut
        .witnesses()
        .first_key_value()
        .expect("MarkedLiveWitness");
    let mut packed = witness.to_vec();
    packed.extend_from_slice(&stamp.counter.to_be_bytes());
    packed.extend_from_slice(stamp.device.as_str().as_bytes());
    let packed = to_b64url(&packed);
    let hash = B3::of(CONTENT);
    vec![
        ("title", TITLE.into()),
        ("archive path", PATH.into()),
        ("archive basename", "l51-private-archive-marker.md".into()),
        (
            "plaintext",
            String::from_utf8_lossy(CONTENT).trim_end().into(),
        ),
        ("content hash (base64url)", hash.to_b64url()),
        (
            "content hash (hex)",
            crate::sync::hosted::hex256(hash.as_bytes()),
        ),
        ("blob ID", row.blob.id().to_owned()),
        (
            "blob ID (hex)",
            hex_bytes(&decode_id(row.blob.id()).unwrap()),
        ),
        ("wire content hash", header(put, HASH).into()),
        ("wire manifest hash", header(delta_put, HASH).into()),
        ("witness ID", to_b64url(witness)),
        ("witness ID (hex)", hex_bytes(witness)),
        ("packed witness", packed[..packed.len() - 1].into()),
        ("parent key", first.0.wire_key()),
        ("quoted parent version", format!("{:?}", first.1)),
        ("parent version field", format!("version={}", first.1)),
        ("append key", second.wire_key()),
        ("parent condition", header(delta_put, PARENT).into()),
        ("tip condition", header(delta_put, TIP).into()),
        ("parent header", PARENT.into()),
        ("tip header", TIP.into()),
        ("write class header", WRITE_CLASS.into()),
        ("structured write class", "\"history\"".into()),
        ("blob write class", "HistoryBlobCreate".into()),
        ("append write class", "HistoryAppend".into()),
        ("debug write class", "History".into()),
        ("kebab blob write class", "history-blob-create".into()),
        ("kebab append write class", "history-append".into()),
    ]
}

fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn add_git_markers(markers: &mut Vec<Marker>, oids: (git2::Oid, git2::Oid)) {
    for (name, oid) in [("Git commit", oids.0), ("Git tree", oids.1)] {
        let hex = oid.to_string();
        markers.push((name, hex.clone()));
        markers.push(("abbreviated Git OID", hex[..7].to_owned()));
        markers.push(("Git OID (base64url)", to_b64url(oid.as_bytes())));
    }
}

fn match_counts(markers: &[Marker], text: &str) -> Vec<(&'static str, usize)> {
    let lower = text.to_ascii_lowercase();
    let class_text = text.replace(HOLD_LOG, "").replace(CONSENT_MESSAGE, "");
    markers
        .iter()
        .map(|(name, marker)| {
            let count = if *name == "debug write class" {
                class_text
                    .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                    .filter(|word| *word == marker)
                    .count()
            } else if name.ends_with("header") {
                lower.matches(&marker.to_ascii_lowercase()).count()
            } else if marker.len() >= 12 {
                let mut variants = spellings(marker);
                variants.push(b64(marker.as_bytes(), false).into_bytes());
                variants.push(b64(marker.as_bytes(), true).into_bytes());
                variants.sort_unstable();
                variants.dedup();
                variants
                    .iter()
                    .filter(|bytes| bytes.len() >= 8)
                    .map(|bytes| {
                        text.as_bytes()
                            .windows(bytes.len())
                            .filter(|window| *window == bytes)
                            .count()
                    })
                    .sum()
            } else if *name == "abbreviated Git OID" {
                lower.matches(marker).count()
            } else {
                text.matches(marker).count()
            };
            (*name, count)
        })
        .collect()
}

fn assert_clean(surface: &str, markers: &[Marker], text: &str) {
    let counts = match_counts(markers, text);
    println!("{surface} marker counts {counts:?}");
    assert!(
        counts.iter().all(|(_, count)| *count == 0),
        "HistoryMarkerAbsentFromDiagnostics ({surface})"
    );
}

fn check_report(data: &Path, markers: &[Marker], recent_error: String) {
    let details = report::details(
        data,
        env!("CARGO_PKG_VERSION"),
        crate::core::update::Flavour::Plain,
    );
    assert!(
        data.join("report.json").is_file(),
        "Help opens the profile's report file"
    );
    let recent_errors: Vec<_> = std::iter::once(recent_error.clone())
        .chain(
            markers
                .iter()
                .map(|(_, marker)| marker)
                .filter(|marker| {
                    marker
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"_./-".contains(&byte))
                        && marker
                            .bytes()
                            .any(|byte| !byte.is_ascii_lowercase() && byte != b'_')
                })
                .map(|marker| format!("sync_history_consent:{marker}")),
        )
        .collect();
    let draft: report::ReportDraft = serde_json::from_value(serde_json::json!({
        "story": "A sync operation needs attention.",
        "email": null,
        "screenshot": null,
        "no_ai": true,
        "locale": "en",
        "window": "1280x720",
        "recent_errors": recent_errors,
    }))
    .unwrap();
    let payload = report::payload(&draft, &details).unwrap();
    assert_clean(
        "Help report_details response",
        markers,
        &serde_json::to_string(&details).unwrap(),
    );
    assert_clean("report payload", markers, &payload.to_string());
    assert_eq!(
        payload["details"]["recentErrors"],
        serde_json::json!([recent_error])
    );
}

fn assert_snapshot_clean(surface: &str, markers: &[Marker], snapshot: SyncSnapshot) {
    let parked = snapshot
        .book
        .as_ref()
        .and_then(|book| book.history_publication.parked_oid.clone());
    let mut output = serde_json::to_value(snapshot).unwrap();
    if let Some(parked) = parked {
        let field = &mut output["book"]["history_publication"]["parked_oid"];
        assert!(field.as_str() == Some(parked.as_str()));
        *field = serde_json::Value::Null;
    }
    assert_clean(surface, markers, &output.to_string());
}

fn unsigned_capture(w: &World) -> (git2::Oid, git2::Oid) {
    let repo = git2::Repository::open(w.project_a.shared().checkpoint_git_dir().unwrap()).unwrap();
    let parent = repo.head().unwrap().peel_to_commit().unwrap();
    let signature = parent.author();
    let tree = parent.tree().unwrap();
    let id = repo
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            TITLE,
            &tree,
            &[&parent],
        )
        .unwrap();
    w.a.handle.send(Msg::HistoryWake);
    (id, tree.id())
}

fn parked_snapshot(w: &World, oid: git2::Oid) -> SyncSnapshot {
    let oid = oid.to_string();
    let binding_key = store::root_key(&w.root_a);
    let mut status = w.a.snapshot();
    tick_until(&[&w.a], &w.clock, "unsigned version parks durably", || {
        status = w.a.snapshot();
        if !status.book.as_ref().is_some_and(|book| {
            book.history_publication.parked_oid.as_deref() == Some(oid.as_str())
        }) {
            return false;
        }
        store::binding_of(&StdFs, &w.a.paths, &w.account, &binding_key)
            .unwrap()
            .and_then(|binding| binding.history?.replay.parked)
            .is_some_and(|parked| parked.oid.0.to_string() == oid)
    });
    status
}

fn fail_checkpoint_save(w: &World) -> IpcError {
    let shared = w.project_a.shared();
    let git_dir = shared.checkpoint_git_dir().unwrap();
    let repo = git2::Repository::open(&git_dir).unwrap();
    let head = repo.head().unwrap();
    let lock = git_dir.join(format!("{}.lock", head.name().unwrap()));
    std::fs::write(lock, []).unwrap();
    std::fs::write(w.root_a.join(PATH), CONTENT).unwrap();
    shared
        .history_checkpoint(CheckpointReason::Close)
        .expect_err("Git cannot save the checkpoint while its ref is locked")
        .into()
}

#[test]
fn production_history_publisher_keeps_markers_out_of_diagnostics() {
    let Some(mut w) = world(true, "Diagnostics proof", |project| {
        add_scene(project, "Existing live scene", "Live text.\n")
    }) else {
        return;
    };
    let since = captured_log_position();
    let probe = w.a.gate.publisher.get_or_init(PublisherProbe::default);
    supply_account_view(&w);
    set_history(&mut w.project_a, &w.tmp.path().join("history-a"));
    let nonce = w.a.snapshot().book.unwrap().binding_nonce.unwrap();
    request_history(&w, nonce).unwrap();
    snapshot(&w, None);
    let first = wait_for_head(&w, None);

    let (entered, ready) = mpsc::channel();
    let (release, released) = mpsc::channel();
    *probe.pending.release.lock().unwrap() = Some(released);
    *probe.pending.entered.lock().unwrap() = Some(entered);
    let marked = capture_archive_only(&w);
    tick_until(&[&w.a], &w.clock, "the marked append is in flight", || {
        ready.try_recv().is_ok()
    });
    let pending = w.a.snapshot();
    let _ = release.send(());
    assert!(
        pending
            .book
            .as_ref()
            .unwrap()
            .history_publication
            .pending_uploads
            > 0
    );
    let (second, second_version) = wait_for_head(&w, Some(&first.0));
    let appended = w.a.snapshot();

    assert!(w.a.ops().contains(&"HistoryBlobCreate"));
    assert!(w.a.ops().contains(&"HistoryAppend"));
    let script = HistoryScript::new(&w);
    let traffic = w.a.tapped();
    let mut markers = publication_markers(&script.keys, &traffic, &first, &second);
    add_git_markers(&mut markers, marked);
    markers.push((
        "refused parent condition",
        format!("{} {}", second.wire_key(), second_version),
    ));
    markers.push((
        "refused parent version field",
        format!("version={second_version}"),
    ));
    markers.push(("stale CAS version", "superseded-by-canary".into()));

    let threads = [std::thread::current().id(), *probe.worker.get().unwrap()];
    probe.refuse.store(true, Ordering::SeqCst);
    let rejected = snapshot(&w, Some(TITLE));
    add_git_markers(&mut markers, rejected);
    tick_until(
        &[&w.a],
        &w.clock,
        "the CAS refusals hold publication",
        || {
            captured_log_for(since, &threads)
                .iter()
                .any(|line| line.contains(HOLD_LOG))
        },
    );
    assert!(probe.stale_parent.load(Ordering::SeqCst));
    assert!(probe.stale_tip.load(Ordering::SeqCst));
    let held = w.a.snapshot();
    let parked = unsigned_capture(&w);
    add_git_markers(&mut markers, parked);
    let parked = parked_snapshot(&w, parked.0);

    let refused = request_history(&w, "stale binding nonce".into()).unwrap_err();
    let error = serde_json::to_value(refused).unwrap();
    let kind = error["kind"].as_str().unwrap();
    let recent_error = format!("sync_history_consent:{kind}");
    assert_clean("History consent IPC error", &markers, &error.to_string());
    for (surface, state) in [
        ("pending SyncSnapshot", pending),
        ("after append SyncSnapshot", appended),
        ("after refusal SyncSnapshot", held),
        ("parked SyncSnapshot", parked),
    ] {
        assert_snapshot_clean(surface, &markers, state);
    }
    check_report(w.a._data.path(), &markers, recent_error);

    w.a.slot.shutdown();
    w.b.slot.shutdown();
    let error = fail_checkpoint_save(&w);
    assert_clean(
        "checkpoint IPC error",
        &markers,
        &serde_json::to_string(&error).unwrap(),
    );
    w.project_a.close().unwrap();
    let logs = captured_log_for(since, &threads);
    assert!(
        logs.iter()
            .any(|line| line.contains("close checkpoint failed:"))
    );
    assert_clean("app logs", &markers, &logs.join("\n"));

    let control_thread = std::thread::spawn(|| {
        crate::core::log(TITLE);
        std::thread::current().id()
    })
    .join()
    .unwrap();
    let control = captured_log_for(since, &[control_thread]).join("\n");
    let counts = match_counts(&markers[..1], &control);
    assert_eq!(counts, [("title", 1)], "HistoryLogFunnelCapturesMarker");
    println!("app log positive control marker counts {counts:?}");
}
