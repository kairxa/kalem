use std::sync::mpsc;
use std::time::{Duration, Instant};

use git2::Oid;
use tauri::Manager;

use crate::commands::{AppState, doc_read, doc_write};
use crate::core::git::checkpoint::CheckpointContext;
use crate::core::git::checkpoint_key::{CheckpointBinding, prepare_checkpoint_key};
use crate::core::model::{NodeKind, WriteResult};
use crate::core::project::{HistoryConfig, Project};
use crate::sync::history_capture::reader::{CaptureReader, Discovery, TreeTurn};
use crate::sync::keys::MemorySecrets;

#[test]
#[ignore = "timing: stalled immutable Git read overlaps the editor commands"]
fn l3_c2a_timing_stalled_git_turn_leaves_doc_read_and_write_within_budget() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let mut project = Project::create(&root, "Reader timing").unwrap();
    let mut history = HistoryConfig::new(tmp.path().join("repos"));
    history.worker = false;
    project.set_history(history);
    let shared = project.shared();
    shared.set_syncs_through_kalem(true);
    let git_dir = shared.checkpoint_git_dir().unwrap();
    let binding = CheckpointBinding {
        account: "account".into(),
        rpid: "vault".into(),
        project_id: project.snapshot().unwrap().project.id,
        repository: shared.checkpoint_repository().unwrap(),
        interval: 1,
    };
    let secrets = MemorySecrets::new("reader-timing");
    let checkpoint_secrets = crate::sync::keys::CheckpointSecrets(&secrets);
    let signing_key = prepare_checkpoint_key(&checkpoint_secrets, &binding, None).unwrap();
    let reader_key =
        prepare_checkpoint_key(&checkpoint_secrets, &binding, Some(signing_key.id())).unwrap();
    let mut start = None;
    shared
        .install_checkpoint(&binding.repository, (), |tip| {
            start = tip;
            Ok(CheckpointContext::at(
                binding.clone(),
                Some(signing_key),
                tip,
            ))
        })
        .unwrap();
    let parent = project.binder_tree().unwrap().manuscript.id;
    let node = project
        .node_create(&parent, NodeKind::Doc, "Writer", None, None)
        .unwrap();
    for n in 0..256 {
        std::fs::write(root.join(format!("row-{n:04}.txt")), b"immutable").unwrap();
    }
    let snapshot = project.history_snapshot(None).unwrap();
    let tip = Oid::from_str(&snapshot.id).unwrap();
    let context = CheckpointContext::at(binding, Some(reader_key), start);

    let app = tauri::test::mock_app();
    assert!(app.manage(AppState::test_with_project(project)));
    let state = || app.state::<AppState>();
    let mut worst_read = Duration::ZERO;
    let mut worst_write = Duration::ZERO;
    let mut all_overlapped = true;
    std::thread::scope(|scope| {
        let (entered, ready) = mpsc::sync_channel(0);
        let (overlap, ack) = mpsc::sync_channel(0);
        scope.spawn(move || {
            let read = CaptureReader::open(&root, &git_dir, context.into()).unwrap();
            assert_eq!(read.tip().unwrap(), Some(tip));
            let mut interval = read.interval(Some(tip));
            let mut scan = loop {
                match interval.discovery_turn().unwrap() {
                    Discovery::Walking => {}
                    Discovery::Version(oid, scan) => {
                        assert_eq!(oid, tip);
                        break scan.unwrap();
                    }
                    Discovery::Done => panic!("signed checkpoint missing"),
                }
            };
            for _ in 0..8 {
                let (release, resume) = mpsc::channel();
                let mut released = false;
                let turn = scan
                    .turn_at_io(|| {
                        entered.send(release).unwrap();
                        released = resume.recv_timeout(Duration::from_millis(175)).is_ok();
                    })
                    .unwrap();
                assert!(matches!(turn, TreeTurn::Entries(batch) if !batch.is_empty()));
                overlap.send(released).unwrap();
            }
        });
        for n in 0..8 {
            let release = ready.recv().unwrap();
            let started = Instant::now();
            let read = tauri::async_runtime::block_on(doc_read(state(), node.id.clone())).unwrap();
            worst_read = worst_read.max(started.elapsed());
            let started = Instant::now();
            let write = tauri::async_runtime::block_on(doc_write(
                state(),
                node.id.clone(),
                format!("Written during Git I/O {n}.\n"),
                read.hash,
            ))
            .unwrap();
            worst_write = worst_write.max(started.elapsed());
            assert!(matches!(write, WriteResult::Written { .. }));
            let _ = release.send(());
            all_overlapped &= ack.recv().unwrap();
        }
    });
    let budget = Duration::from_millis(100);
    println!("History Git turn: doc_read {worst_read:?}, doc_write {worst_write:?}");
    assert!(worst_read < budget, "doc_read reached {worst_read:?}");
    assert!(worst_write < budget, "doc_write reached {worst_write:?}");
    assert!(
        all_overlapped,
        "the reader must still be waiting when each command pair returns"
    );
}

#[test]
#[ignore = "timing: a stalled binding save overlaps both editor commands"]
fn l3_c2c_timing_high_key_binding_rewrite_keeps_editor_within_budget() {
    let tmp = tempfile::tempdir_in("/dev/shm")
        .or_else(|_| tempfile::tempdir())
        .unwrap();
    binding_rewrite(tmp, 32, crate::sync::command_timing_tests::Mode::Modeled);
}

mod real_disk {
    #[test]
    #[ignore = "timing: serial real-disk History binding rewrite and editor wait sites"]
    fn l3_c2c_timing_real_disk_binding_rewrite() {
        use crate::sync::command_timing_tests::{REAL_DISK_RUNS, judge_p99_medians};
        for _ in 0..REAL_DISK_RUNS {
            super::binding_rewrite(
                tempfile::tempdir().unwrap(),
                100,
                crate::sync::command_timing_tests::Mode::RealDisk,
            );
        }
        let failures = judge_p99_medians(&["History binding save overlap"]);
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}

fn binding_rewrite(
    tmp: tempfile::TempDir,
    count: usize,
    mode: crate::sync::command_timing_tests::Mode,
) {
    use crate::core::fs::{StdFs, fault::FaultFs};
    use crate::sync::history_capture::replay::{Anchor, Replay};
    use crate::sync::store::{Binding, Bindings, HistoryConsent, SyncPaths, save_history_replay};

    use crate::sync::command_timing_tests::{Samples, WriteSample, latency, waits};
    let root = tmp.path().join("book");
    let mut project = Project::create(&root, "Replay save timing").unwrap();
    let mut history = HistoryConfig::new(tmp.path().join("repos"));
    history.worker = false;
    project.set_history(history);
    let shared = project.shared();
    shared.set_syncs_through_kalem(true);
    let parent = project.binder_tree().unwrap().manuscript.id;
    let node = project
        .node_create(&parent, NodeKind::Doc, "Writer", None, None)
        .unwrap();
    let scope = CheckpointBinding {
        account: "account".into(),
        rpid: "vault".into(),
        project_id: project.snapshot().unwrap().project.id,
        repository: shared.checkpoint_repository().unwrap(),
        interval: 1,
    };
    let mut file = Bindings::new();
    let binding = Binding {
        rpid: scope.rpid.clone(),
        project_id: scope.project_id.clone(),
        off: false,
        settled: true,
        fetched: false,
        history: None,
        history_closed: Default::default(),
        extra: Default::default(),
    };
    for n in 0..9_999 {
        file.bindings
            .insert(format!("/books/{n:05}"), binding.clone());
    }
    let root_key = crate::sync::store::root_key(&root);
    file.bindings.insert(
        root_key.clone(),
        Binding {
            history: Some(Box::new(HistoryConsent {
                id: scope.interval,
                key_id: "a".repeat(64),
                repository: scope.repository.clone(),
                start: None,
                replay: Replay::default(),
                extra: Default::default(),
            })),
            ..binding
        },
    );
    let paths = SyncPaths::new(tmp.path(), None);
    let path = paths.bindings(&scope.account).unwrap();
    file.write(&StdFs, &path).unwrap();
    let mut replay = Replay::default();
    let tip = Anchor(Oid::from_str(&project.history_snapshot(None).unwrap().id).unwrap());
    replay.replay_end = Some(tip);
    replay.record_ready(tip);
    let fs = FaultFs::default();
    let mut saves = Vec::with_capacity(8);
    for _ in 0..8 {
        let started = Instant::now();
        assert!(save_history_replay(&fs, &paths, &root_key, &scope, &replay).unwrap());
        saves.push(started.elapsed());
    }
    println!(
        "History binding rewrite: {} keys, {} bytes",
        file.bindings.len(),
        std::fs::metadata(path).unwrap().len()
    );

    latency("History binding save", &mut saves);
    let app = tauri::test::mock_app();
    assert!(app.manage(AppState::test_with_project(project)));
    let state = || app.state::<AppState>();
    let mut samples = Samples::default();
    let mut all_overlapped = true;
    std::thread::scope(|thread| {
        let (send, receive) = mpsc::sync_channel(0);
        thread.spawn(move || {
            for _ in 0..count {
                let (entered, ready) = mpsc::channel();
                let (release, wait) = mpsc::channel();
                *fs.stall_next_write.lock().unwrap() = Some((entered, wait));
                send.send((ready, release)).unwrap();
                assert!(save_history_replay(&fs, &paths, &root_key, &scope, &replay).unwrap());
            }
        });
        for n in 0..count {
            let (ready, release) = receive.recv().unwrap();
            ready.recv().unwrap();
            let started = Instant::now();
            let read = tauri::async_runtime::block_on(doc_read(state(), node.id.clone())).unwrap();
            samples.read.push(started.elapsed());
            let started = Instant::now();
            let (write, measured) = waits::capture(|| {
                tauri::async_runtime::block_on(doc_write(
                    state(),
                    node.id.clone(),
                    format!("Written during binding save {n}.\n"),
                    read.hash,
                ))
                .unwrap()
            });
            let elapsed = started.elapsed();
            measured.assert_flushes(1, usize::from(cfg!(unix)), 0);
            samples.write.push(WriteSample {
                elapsed,
                breakdown: measured,
            });
            assert!(matches!(write, WriteResult::Written { .. }));
            all_overlapped &= release.send(()).is_ok();
        }
    });
    samples
        .check(mode, "History binding save overlap", count)
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        all_overlapped,
        "every modeled save must overlap both commands"
    );
}
