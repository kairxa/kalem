use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::core::fs::ProjectFs;
use crate::core::model::NodeKind;
use crate::core::project::settle::Settle;
use crate::core::project::{HistoryConfig, Project};
use crate::core::volatile_fs::{Value, VolatileFs, hash_of};

#[cfg_attr(
    not(feature = "sync"),
    allow(dead_code, reason = "the syncing pins need Sync")
)]
fn syncs(project: &Project) {
    project.shared().inner().disk.kalem_sync = true;
}

fn book(tmp: &Path) -> (Project, Arc<VolatileFs>, String) {
    let root = tmp.join("book");
    let mut project = Project::create(&root, "Riwayat").unwrap();
    let manuscript = project.binder_tree().unwrap().manuscript.id;
    let folder = project
        .node_create(&manuscript, NodeKind::Folder, "Bab", None, None)
        .unwrap()
        .id;
    let scene = project
        .node_create(&folder, NodeKind::Doc, "Adegan", None, None)
        .unwrap()
        .id;
    let read = project.doc_read(&scene).unwrap();
    project.doc_write(&scene, "Pagi.\n", &read.hash).unwrap();
    drop(project);
    let fs = Arc::new(VolatileFs::new(&root));
    let dyn_fs: Arc<dyn ProjectFs> = fs.clone();
    let mut project = Project::open_with(dyn_fs, &root).unwrap();
    let mut history = HistoryConfig::new(tmp.join("repos"));
    history.worker = false;
    project.set_history(history);
    (project, fs, folder)
}

#[cfg_attr(
    not(feature = "sync"),
    allow(dead_code, reason = "the syncing pins need Sync")
)]
fn checkpoint_beside_a_pending_rename(project: &mut Project, fs: &VolatileFs, folder: &str) {
    project.node_rename(folder, "Bab Satu").unwrap();
    project.node_rename_file(folder).unwrap();
    let from = fs.tick();
    let version = project.history_snapshot(None).unwrap();
    let to = fs.tick();
    let git_dir = project.history_status().unwrap().git_dir.unwrap();
    let repo = git2::Repository::open(git_dir).unwrap();
    let tree = repo
        .find_commit(git2::Oid::from_str(&version.id).unwrap())
        .unwrap()
        .tree()
        .unwrap();
    let mut paths = 0;
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
        if entry.kind() == Some(git2::ObjectType::Blob) {
            let blob = repo.find_blob(entry.id()).unwrap();
            let path = format!("{dir}{}", entry.name().unwrap());
            fs.fact(
                &path,
                Value::File(hash_of(blob.content())),
                from,
                to,
                "Checkpoint",
            );
            paths += 1;
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    assert!(paths > 0, "the checkpoint holds the book");
}

#[cfg(feature = "sync")]
#[test]
fn p10_a_checkpoint_is_made_only_from_a_durable_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut project, fs, folder) = book(tmp.path());
    syncs(&project);
    checkpoint_beside_a_pending_rename(&mut project, &fs, &folder);
    let found = fs.violations();
    assert!(found.is_empty(), "P10: {}", found.join("\n"));
    fs.mirror_ok().unwrap();
}

#[cfg(feature = "sync")]
#[test]
fn p10_control_a_capture_without_the_pass_runs_ahead_of_the_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut project, fs, folder) = book(tmp.path());
    syncs(&project);
    project
        .shared()
        .settle_plants()
        .skip
        .store(true, Ordering::SeqCst);
    checkpoint_beside_a_pending_rename(&mut project, &fs, &folder);
    let found = fs.violations();
    assert!(
        found
            .iter()
            .any(|message| message.starts_with("Checkpoint")),
        "P10 control: {}",
        found.join("\n")
    );
}

#[cfg(feature = "sync")]
#[test]
fn an_unsettled_tree_makes_no_version_until_it_settles() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut project, fs, folder) = book(tmp.path());
    syncs(&project);
    project.node_rename(&folder, "Bab Satu").unwrap();
    let root = tmp.path().join("book");
    *fs.plants.unlistable.lock().unwrap() = Some(root.join("trash"));
    assert!(
        project.history_snapshot(None).is_err(),
        "no version this time"
    );
    assert!(
        project.history_status().unwrap().error.is_some(),
        "History says it could not make one"
    );
    *fs.plants.unlistable.lock().unwrap() = None;
    project
        .history_snapshot(None)
        .expect("the next attempt makes it");
    assert!(project.history_status().unwrap().error.is_none());
}

#[test]
fn a_book_that_does_not_sync_makes_versions_beside_a_refused_flush() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut project, fs, folder) = book(tmp.path());
    let root = tmp.path().join("book");
    project.node_rename(&folder, "Bab Satu").unwrap();
    *fs.plants.fail_sync_dir_at.lock().unwrap() = Some(root.clone());
    project
        .history_snapshot(None)
        .expect("a book that does not sync makes its version");
    project.node_rename(&folder, "Bab Dua").unwrap();
    project
        .history_snapshot(None)
        .expect("and the next one: nothing latched for History");
    assert!(project.history_status().unwrap().error.is_none());
    assert_eq!(
        fs.plants.fail_sync_dir_at.lock().unwrap().as_deref(),
        Some(root.as_path()),
        "no pass ran for History"
    );
}

#[test]
fn a_book_that_does_not_sync_makes_versions_beside_an_unlistable_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut project, fs, folder) = book(tmp.path());
    *fs.plants.unlistable.lock().unwrap() = Some(tmp.path().join("book/trash"));
    project.node_rename(&folder, "Bab Satu").unwrap();
    project
        .history_snapshot(None)
        .expect("a book that does not sync makes its version");
    assert!(project.history_status().unwrap().error.is_none());
}

#[cfg(feature = "sync")]
#[test]
fn a_syncing_book_holds_its_checkpoint_behind_a_refused_flush() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut project, fs, folder) = book(tmp.path());
    syncs(&project);
    *fs.plants.fail_sync_dir_at.lock().unwrap() = Some(tmp.path().join("book"));
    project.node_rename(&folder, "Bab Satu").unwrap();
    assert!(
        project.history_snapshot(None).is_err(),
        "held at the refusal"
    );
    project.node_rename(&folder, "Bab Dua").unwrap();
    assert!(
        project.history_snapshot(None).is_err(),
        "still held after it"
    );
    assert!(project.history_status().unwrap().error.is_some());
}

fn count_passes(fs: &VolatileFs, root: &Path) -> Arc<AtomicUsize> {
    let passes = Arc::new(AtomicUsize::new(0));
    let counter = passes.clone();
    let root = root.to_path_buf();
    fs.set_hook(Some(Arc::new(move |call: &'static str, path: &Path| {
        if call == "list" && path == root {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    })));
    passes
}

#[test]
fn closing_settles_only_a_book_that_syncs() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut project, fs, folder) = book(tmp.path());
    project.node_rename(&folder, "Bab Satu").unwrap();
    let passes = count_passes(&fs, &tmp.path().join("book"));
    drop(project);
    assert_eq!(
        passes.load(Ordering::SeqCst),
        0,
        "a book that does not sync closes without a pass"
    );
    #[cfg(feature = "sync")]
    {
        let tmp = tempfile::tempdir().unwrap();
        let (mut project, fs, folder) = book(tmp.path());
        syncs(&project);
        project.node_rename(&folder, "Bab Satu").unwrap();
        let passes = count_passes(&fs, &tmp.path().join("book"));
        drop(project);
        assert!(
            passes.load(Ordering::SeqCst) >= 1,
            "a syncing book settles at close"
        );
    }
}

#[test]
fn a_pass_begun_before_a_refusal_never_answers_settled() {
    let tmp = tempfile::tempdir().unwrap();
    let (project, fs, _folder) = book(tmp.path());
    let shared = project.shared();
    let manuscript = tmp.path().join("book/manuscript");
    #[derive(Default)]
    struct Park {
        b_parked: bool,
        a_done: bool,
    }
    let park = Arc::new((Mutex::new(Park::default()), Condvar::new()));
    let hook_park = park.clone();
    let at = manuscript.clone();
    fs.set_hook(Some(Arc::new(move |call: &'static str, path: &Path| {
        if call != "sync_dir" || path != at {
            return;
        }
        if std::thread::current().name() != Some("pass-b") {
            return;
        }
        let (lock, cv) = &*hook_park;
        let mut state = lock.lock().unwrap();
        if state.b_parked {
            return;
        }
        state.b_parked = true;
        cv.notify_all();
        let _ = cv
            .wait_timeout_while(state, Duration::from_secs(2), |state| !state.a_done)
            .unwrap();
    })));
    *fs.plants.fail_sync_dir_at.lock().unwrap() = Some(manuscript);
    let b = {
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("pass-b".into())
            .spawn(move || shared.settle())
            .unwrap()
    };
    {
        let (lock, cv) = &*park;
        let state = lock.lock().unwrap();
        let _ = cv
            .wait_timeout_while(state, Duration::from_secs(10), |state| !state.b_parked)
            .unwrap();
    }
    let a = {
        let shared = shared.clone();
        let park = park.clone();
        std::thread::Builder::new()
            .name("pass-a".into())
            .spawn(move || {
                let out = shared.settle();
                let (lock, cv) = &*park;
                lock.lock().unwrap().a_done = true;
                cv.notify_all();
                out
            })
            .unwrap()
    };
    let (a, b) = (a.join().unwrap(), b.join().unwrap());
    fs.set_hook(None);
    assert!(
        a != Settle::Settled && b != Settle::Settled,
        "A-H3: a pass that crossed a refusal answered Settled (A {a:?}, B {b:?})"
    );
}

#[cfg(feature = "sync")]
#[test]
fn a_held_checkpoint_backs_off_and_stages_nothing_while_refused() {
    use std::sync::atomic::AtomicI64;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let (mut project, fs, folder) = book(tmp.path());
    syncs(&project);
    let now = Arc::new(AtomicI64::new(1_800_000_000));
    let clock = now.clone();
    project.set_clock(Arc::new(move || {
        chrono::DateTime::from_timestamp(clock.load(Ordering::Relaxed), 0)
            .unwrap()
            .fixed_offset()
    }));
    let stages = |project: &Project| match &*project.shared().store() {
        super::history::Slot::On(store) => store.stages,
        super::history::Slot::Off(_) => panic!("History is on"),
    };
    *fs.plants.unlistable.lock().unwrap() = Some(root.join("trash"));
    project.node_rename(&folder, "Bab Satu").unwrap();
    now.fetch_add(HistoryConfig::IDLE.as_secs() as i64 + 1, Ordering::Relaxed);
    let passes = count_passes(&fs, &root);
    for _ in 0..10 {
        let _ = project.shared().tick();
        now.fetch_add(1, Ordering::Relaxed);
    }
    let walked = passes.load(Ordering::SeqCst);
    assert!(
        walked <= 4,
        "ten due ticks in ten seconds back off: {walked} passes"
    );
    *fs.plants.unlistable.lock().unwrap() = None;
    *fs.plants.fail_sync_dir_at.lock().unwrap() = Some(root.clone());
    assert!(
        project.history_snapshot(None).is_err(),
        "the explicit try runs"
    );
    let before = stages(&project);
    for _ in 0..10 {
        now.fetch_add(120, Ordering::Relaxed);
        let _ = project.shared().tick();
    }
    assert_eq!(
        stages(&project),
        before,
        "no staging while the refusal stands"
    );
    fs.set_hook(None);
}

#[test]
fn a_pass_begun_while_a_rename_is_in_flight_never_settles() {
    let tmp = tempfile::tempdir().unwrap();
    let (project, fs, _folder) = book(tmp.path());
    let shared = project.shared();
    let root = tmp.path().join("book");
    let other = Arc::new(fs.handle());
    let (from, to) = (root.join("manuscript/Bab"), root.join("trash/Bab"));
    let fired = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hook_fired = fired.clone();
    let at = root.clone();
    let mover = other.clone();
    let me = std::thread::current().id();
    fs.set_hook(Some(Arc::new(move |call: &'static str, path: &Path| {
        if std::thread::current().id() == me
            && call == "sync_dir"
            && path == at
            && !hook_fired.swap(true, Ordering::SeqCst)
        {
            mover.rename_once(&from, &to).unwrap();
        }
    })));
    let guard = shared.moves_for_test().begin();
    let out = shared.settle();
    drop(guard);
    fs.set_hook(None);
    assert_ne!(out, Settle::Settled, "a pass crossed by a rename settled");
}

#[cfg(feature = "sync")]
#[test]
fn p10_a_rename_during_staging_is_pinned_before_the_version() {
    use crate::sync::command_timing_tests::{Phase, during_phase};
    let tmp = tempfile::tempdir().unwrap();
    let (project, fs, _folder) = book(tmp.path());
    syncs(&project);
    let root = tmp.path().join("book");
    let other = fs.handle();
    let shared = project.shared();
    let from = fs.tick();
    let version = during_phase(
        Phase::Stage,
        || {
            other
                .rename_once(&root.join("manuscript/Bab"), &root.join("trash/Bab"))
                .unwrap();
        },
        || shared.history_snapshot(None),
    );
    let to = fs.tick();
    let version = version.expect("the version is made");
    let git_dir = project.history_status().unwrap().git_dir.unwrap();
    let repo = git2::Repository::open(git_dir).unwrap();
    let tree = repo
        .find_commit(git2::Oid::from_str(&version.id).unwrap())
        .unwrap()
        .tree()
        .unwrap();
    let mut moved = false;
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
        if entry.kind() == Some(git2::ObjectType::Blob) {
            let blob = repo.find_blob(entry.id()).unwrap();
            let path = format!("{dir}{}", entry.name().unwrap());
            moved |= path.starts_with("trash/Bab/");
            fs.fact(
                &path,
                Value::File(hash_of(blob.content())),
                from,
                to,
                "Checkpoint",
            );
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    assert!(moved, "the version holds the moved folder");
    let found = fs.violations();
    assert!(found.is_empty(), "P10 ordering: {}", found.join("\n"));
    drop(project);
}

#[cfg(feature = "sync")]
#[test]
fn history_picks_sync_paused_trouble_when_flush_is_refused() {
    use crate::core::model::HistoryTrouble;
    let tmp = tempfile::tempdir().unwrap();
    let (mut project, fs, folder) = book(tmp.path());
    syncs(&project);
    let root = tmp.path().join("book");
    *fs.plants.fail_sync_dir_at.lock().unwrap() = Some(root.clone());
    assert_eq!(project.shared().settle(), Settle::Refused);
    assert_eq!(
        project.history_status().unwrap().trouble,
        Some(HistoryTrouble::SyncPaused),
        "SyncPaused reaches history_status as soon as the latch flips"
    );
    project.node_rename(&folder, "Bab Satu").unwrap();
    assert!(project.history_snapshot(None).is_err());
    let status = project.history_status().unwrap();
    assert_eq!(status.trouble, Some(HistoryTrouble::SyncPaused));
    assert!(status.error.is_some());

    let tmp2 = tempfile::tempdir().unwrap();
    let (project2, fs2, _folder2) = book(tmp2.path());
    *fs2.plants.fail_sync_dir_at.lock().unwrap() = Some(tmp2.path().join("book"));
    assert_eq!(project2.shared().settle(), Settle::Refused);
    assert_eq!(project2.history_status().unwrap().trouble, None);
}

#[cfg(feature = "sync")]
#[test]
fn history_picks_folder_unopenable_named_unknown_and_store_trouble() {
    use crate::core::model::HistoryTrouble;
    use crate::core::project::settle::relative_folder;

    let tmp = tempfile::tempdir().unwrap();
    let (mut project, fs, folder) = book(tmp.path());
    syncs(&project);
    let root = tmp.path().join("book");
    let root_str = root.to_string_lossy().to_string();

    project.node_rename(&folder, "Bab Satu").unwrap();
    *fs.plants.unlistable.lock().unwrap() = Some(root.join("trash"));
    assert!(project.history_snapshot(None).is_err());
    let status = project.history_status().unwrap();
    assert_eq!(
        status.trouble,
        Some(HistoryTrouble::FolderUnopenable {
            folder: Some("trash".to_string()),
        })
    );
    *fs.plants.unlistable.lock().unwrap() = None;

    *fs.plants.fail_dir_open_at.lock().unwrap() = Some((
        root.join("manuscript/Bab"),
        std::io::ErrorKind::PermissionDenied,
    ));
    assert!(project.history_snapshot(None).is_err());
    let status = project.history_status().unwrap();
    let Some(HistoryTrouble::FolderUnopenable { folder: Some(rel) }) = status.trouble else {
        panic!("expected named FolderUnopenable, got {:?}", status.trouble);
    };
    assert_eq!(rel, "manuscript/Bab");
    assert!(!rel.contains(&root_str), "must never carry a disk path");
    assert!(!Path::new(&rel).is_absolute(), "must be book-relative");
    *fs.plants.fail_dir_open_at.lock().unwrap() = None;

    *fs.plants.fail_dir_open_at.lock().unwrap() =
        Some((root.clone(), std::io::ErrorKind::PermissionDenied));
    assert!(project.history_snapshot(None).is_err());
    assert_eq!(
        project.history_status().unwrap().trouble,
        Some(HistoryTrouble::FolderUnopenable { folder: None })
    );
    *fs.plants.fail_dir_open_at.lock().unwrap() = None;

    let shared = project.shared();
    let _in_flight = shared.moves_for_test().begin();
    assert!(project.history_snapshot(None).is_err());
    assert_eq!(
        project.history_status().unwrap().trouble,
        Some(HistoryTrouble::Store)
    );
    drop(_in_flight);

    project.history_snapshot(None).unwrap();
    assert_eq!(project.history_status().unwrap().trouble, None);

    assert_eq!(relative_folder(&root, &root), None);
    assert_eq!(relative_folder(&root, tmp.path()), None);
    assert_eq!(relative_folder(&root, &root.join("../outside")), None);
    assert_eq!(
        relative_folder(&root, &root.join("manuscript/Bab")),
        Some("manuscript/Bab".to_string())
    );
}
