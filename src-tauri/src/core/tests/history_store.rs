use std::time::{Duration, SystemTime};

use super::*;
use crate::core::fs::fault::FaultFs;
use crate::core::model::{CheckpointReason, NodeKind, SessionMode, WriteResult};
use crate::core::project::HistoryConfig;

const STASIUN: &str = "k7f3q2xd";
const DEPARTURE: &str = "d4p7rt2e";
const DEVICE: &str = "desk-7f3a";
const T0: &str = "2026-10-22T21:00:00+07:00";

fn opened(root: &Path, repos: &Path, fs: Option<Arc<FaultFs>>) -> (Project, ManualClock) {
    let mut p = match fs {
        Some(fs) => open_with(fs, root),
        None => open(root),
    };
    let clock = ManualClock::new(T0);
    p.set_clock(clock.clock());
    p.set_device(DEVICE);
    with_history(&mut p, repos);
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    (p, clock)
}

fn append(p: &mut Project, id: &str, extra: &str) {
    let d = p.doc_read(id).unwrap();
    let r = p
        .doc_write(id, &format!("{}{extra}", d.body), &d.hash)
        .unwrap();
    assert!(matches!(r, WriteResult::Written { .. }), "{r:?}");
}

fn git_dir(p: &Project) -> PathBuf {
    PathBuf::from(p.history_status().unwrap().git_dir.unwrap())
}

fn head_paths(p: &Project) -> Vec<String> {
    let r = git2::Repository::open(git_dir(p)).unwrap();
    let tree = r.head().unwrap().peel_to_tree().unwrap();
    let mut out = Vec::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, e| {
        if e.kind() == Some(git2::ObjectType::Blob) {
            out.push(format!("{dir}{}", e.name().unwrap()));
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    out
}

fn ids(p: &Project) -> Vec<String> {
    p.history_list(None)
        .unwrap()
        .into_iter()
        .map(|v| v.id)
        .collect()
}

fn assert_plain(message: &str) {
    let lower = message.to_lowercase();
    for w in [
        "git",
        "commit",
        "repository",
        "head",
        "sha",
        "index",
        "lock",
        "object",
    ] {
        assert!(
            !lower.split(|c: char| !c.is_alphanumeric()).any(|t| t == w),
            "{w} in {message:?}"
        );
    }
    assert!(
        !message
            .split(|c: char| !c.is_ascii_hexdigit())
            .any(|t| t.len() >= 7),
        "a hex id in {message:?}"
    );
}

const BIG: usize = 20 * 1024 * 1024 + 1;

#[test]
fn a_file_that_outgrows_history_is_never_overwritten_or_removed_by_a_restore() {
    let (tmp, root) = copy_fixture("en-id");
    let (mut p, _clock) = opened(&root, &tmp.path().join("repos"), None);
    let first = p.history_list(None).unwrap()[0].id.clone();
    put(&root, "research/cover.png", "small cover\n");
    put(&root, "research/notes.bin", "small notes\n");
    let small = p
        .history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    assert!(head_paths(&p).contains(&"research/cover.png".to_string()));
    std::fs::write(root.join("research/cover.png"), vec![b'c'; BIG]).unwrap();
    std::fs::write(root.join("research/notes.bin"), vec![b'n'; BIG]).unwrap();
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    assert!(
        !head_paths(&p).iter().any(|f| f.starts_with("research/")),
        "a file over 20 MB leaves history instead of keeping its old blob"
    );
    p.history_restore(None, &small.id).unwrap();
    assert_eq!(
        std::fs::read(root.join("research/cover.png"))
            .unwrap()
            .len(),
        BIG
    );
    p.history_restore(None, &first).unwrap();
    assert_eq!(
        std::fs::read(root.join("research/notes.bin"))
            .unwrap()
            .len(),
        BIG
    );
    assert_eq!(
        std::fs::read(root.join("research/cover.png"))
            .unwrap()
            .len(),
        BIG
    );
}

#[test]
fn a_project_restore_skips_files_history_does_not_hold_as_they_are() {
    let (tmp, root) = copy_fixture("en-id");
    let (mut p, _clock) = opened(&root, &tmp.path().join("repos"), None);
    put(&root, "research/plan.txt", "old plan\n");
    let with_plan = p
        .history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    std::fs::remove_file(root.join("research/plan.txt")).unwrap();
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    let ignore = std::fs::read_to_string(root.join(".gitignore")).unwrap();
    std::fs::write(
        root.join(".gitignore"),
        format!("{ignore}research/plan.txt\n"),
    )
    .unwrap();
    put(&root, "research/plan.txt", "new plan, never in history\n");
    p.history_restore(None, &with_plan.id).unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("research/plan.txt")).unwrap(),
        "new plan, never in history\n"
    );
}

#[test]
fn a_failed_project_restore_puts_files_back_into_the_folders_it_emptied() {
    let (tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let (mut p, clock) = opened(&root, &tmp.path().join("repos"), Some(fs.clone()));
    let snap = p.history_snapshot(Some("Before the new parts")).unwrap();
    for part in ["Part 3", "Part 4"] {
        let folder = p
            .node_create(DEPARTURE, NodeKind::Folder, part, None, None)
            .unwrap()
            .id;
        let doc = p
            .node_create(&folder, NodeKind::Doc, "Adegan", None, None)
            .unwrap()
            .id;
        append(&mut p, &doc, &format!("Isi {part}.\n"));
    }
    clock.advance(60);
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    let before = project_files(&root);
    fs.ok_removes.store(2, std::sync::atomic::Ordering::SeqCst);
    fs.fail_removes
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let err = p.history_restore(None, &snap.id).unwrap_err();
    assert!(["io", "busy"].contains(&kind_of(err).as_str()));
    assert_eq!(
        changed(&before, &project_files(&root)),
        Vec::<String>::new(),
        "every file is back, in folders that are back"
    );
    let tree = p.binder_tree().unwrap();
    assert_eq!(by_title(&tree, "Part 3").children.len(), 1);
}

#[test]
fn stale_lock_files_are_cleared_and_a_live_one_is_reported_plainly() {
    let (tmp, root) = copy_fixture("en-id");
    let repos = tmp.path().join("repos");
    let (mut p, _clock) = opened(&root, &repos, None);
    let dir = git_dir(&p);
    let old = SystemTime::now() - Duration::from_secs(3600);
    let stale = |rel: &str, at: SystemTime| {
        let f = std::fs::File::create(dir.join(rel)).unwrap();
        f.set_modified(at).unwrap();
    };
    stale("index.lock", old);
    stale("refs/heads/main.lock", old);
    append(&mut p, STASIUN, "Setelah mati lampu.\n");
    assert!(
        p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .is_some()
    );
    assert!(!dir.join("index.lock").exists() && !dir.join("refs/heads/main.lock").exists());
    stale("index.lock", SystemTime::now());
    append(&mut p, STASIUN, "Lagi.\n");
    let err = p.history_checkpoint(CheckpointReason::Manual).unwrap_err();
    let ipc: crate::core::IpcError = err.into();
    assert_eq!(serde_json::to_value(ipc.kind).unwrap(), "io");
    assert_plain(&ipc.message);
    let s = p.history_status().unwrap();
    assert!(s.enabled);
    assert_plain(s.error.as_deref().expect("the failure is reported"));
    std::fs::remove_file(dir.join("index.lock")).unwrap();
    assert!(
        p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .is_some()
    );
    assert_eq!(p.history_status().unwrap().error, None);
    drop(p);
    stale("index.lock", old);
    let mut p = open(&root);
    with_history(&mut p, &repos);
    assert!(!dir.join("index.lock").exists());
}

#[test]
fn unknown_versions_never_echo_an_id() {
    let (tmp, root) = copy_fixture("en-id");
    let (mut p, _clock) = opened(&root, &tmp.path().join("repos"), None);
    let hex = "0123456789abcdef0123456789abcdef01234567";
    for e in [
        p.history_changes(hex).unwrap_err(),
        p.history_compare(
            STASIUN,
            hex,
            None,
            crate::core::model::DiffGranularity::Word,
        )
        .unwrap_err(),
        p.history_restore(None, hex).unwrap_err(),
        p.history_restore(Some(STASIUN), "zz").unwrap_err(),
    ] {
        let ipc: crate::core::IpcError = e.into();
        assert_eq!(serde_json::to_value(ipc.kind).unwrap(), "not_found");
        assert_plain(&ipc.message);
    }
}

fn loose_count(git_dir: &Path) -> usize {
    std::fs::read_dir(git_dir.join("objects"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().len() == 2)
        .map(|e| std::fs::read_dir(e.path()).unwrap().count())
        .sum()
}

#[test]
fn the_store_packs_its_loose_objects() {
    let (tmp, root) = copy_fixture("en-id");
    let (mut p, clock) = opened(&root, &tmp.path().join("repos"), None);
    for i in 0..30 {
        append(&mut p, STASIUN, &format!("Baris {i}.\n"));
        clock.advance(60);
        p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .unwrap();
    }
    p.history_snapshot(Some("Dikemas")).unwrap();
    let dir = git_dir(&p);
    let before = ids(&p);
    let first = before.last().unwrap().clone();
    let loose = loose_count(&dir);
    assert!(loose > 60, "{loose} loose objects");
    assert_eq!(p.history_pack_now().unwrap(), loose);
    assert_eq!(loose_count(&dir), 0);
    let packs: Vec<String> = std::fs::read_dir(dir.join("objects/pack"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        packs.iter().any(|n| n.ends_with(".pack")) && packs.iter().any(|n| n.ends_with(".idx"))
    );
    assert_eq!(ids(&p), before);
    let d = p
        .history_compare(
            STASIUN,
            &first,
            None,
            crate::core::model::DiffGranularity::Word,
        )
        .unwrap();
    assert!(d.inserted.words > 0);
    let at_first = p.history_restore(None, &first).unwrap();
    assert!(at_first.version.is_some());
    append(&mut p, STASIUN, "Sesudah dikemas.\n");
    assert!(
        p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .is_some()
    );
    let r = git2::Repository::open(&dir).unwrap();
    let mut walk = r.revwalk().unwrap();
    walk.push_head().unwrap();
    assert_eq!(walk.count(), ids(&p).len());
    let l = loose_count(&dir);
    p.shared().maintain();
    assert_eq!(loose_count(&dir), l);
}

fn synced_config(repos: &Path) -> HistoryConfig {
    let mut cfg = HistoryConfig::new(repos.to_path_buf());
    cfg.worker = false;
    cfg.windows = false;
    cfg.env = Arc::new(|_| None);
    cfg
}

#[test]
fn a_copied_project_gets_its_own_store_and_a_moved_one_keeps_its_store() {
    let tmp = tempfile::tempdir().unwrap();
    let sync = tmp.path().join("Sync");
    std::fs::create_dir_all(sync.join(".stfolder")).unwrap();
    let novel = sync.join("Novel");
    std::fs::create_dir_all(&novel).unwrap();
    super::copy_dir(&fixture_dir("en-id"), &novel);
    let repos = tmp.path().join("appdata/repos");
    let open_synced = |root: &Path| {
        let mut p = open(root);
        p.set_history(synced_config(&repos));
        p
    };
    let p = open_synced(&novel);
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    let novel_store = git_dir(&p);
    let novel_ids = ids(&p);
    drop(p);
    let backup = sync.join("Novel backup");
    std::fs::create_dir_all(&backup).unwrap();
    super::copy_dir(&novel, &backup);
    let mut b = open_synced(&backup);
    assert_ne!(git_dir(&b), novel_store);
    append(&mut b, STASIUN, "Hanya di salinan.\n");
    b.history_checkpoint(CheckpointReason::Manual).unwrap();
    let backup_store = git_dir(&b);
    drop(b);
    let p = open_synced(&novel);
    assert_eq!(git_dir(&p), novel_store);
    assert_eq!(ids(&p), novel_ids, "the copy's versions never land here");
    drop(p);
    let b = open_synced(&backup);
    assert_eq!(
        git_dir(&b),
        backup_store,
        "the copy finds its own store again"
    );
    drop(b);
    std::fs::remove_dir_all(&backup).unwrap();
    let moved = sync.join("Novel (moved)");
    std::fs::rename(&novel, &moved).unwrap();
    let p = open_synced(&moved);
    assert_eq!(git_dir(&p), novel_store);
    assert_eq!(ids(&p), novel_ids);
}

#[test]
fn the_stats_csv_rotates_and_stays_one_device() {
    let (tmp, root) = copy_fixture("en-id");
    let mut csv = String::from(crate::core::stats::CSV_HEADER);
    while (csv.len() as u64) < crate::core::stats::CSV_ROTATE {
        csv.push_str("2026-06-01T10:00:00+07:00,k7f3q2xd,50,10\n");
    }
    csv.push_str("2026-10-22T08:00:00+07:00,k7f3q2xd,35,7\n");
    put(&root, ".kalem/stats/desk-7f3a.csv", &csv);
    let (mut p, clock) = opened(&root, &tmp.path().join("repos"), None);
    append(&mut p, STASIUN, "Dua kata.\n");
    clock.advance(60);
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    let stats: Vec<String> = project_files(&root)
        .into_keys()
        .filter(|k| k.starts_with(".kalem/stats/"))
        .collect();
    assert_eq!(
        stats,
        [
            ".kalem/stats/desk-7f3a.20261022-2101.csv",
            ".kalem/stats/desk-7f3a.csv"
        ]
    );
    assert_eq!(
        std::fs::read_to_string(root.join(".kalem/stats/desk-7f3a.20261022-2101.csv")).unwrap(),
        csv,
        "the full file is kept as it was"
    );
    let now = std::fs::read_to_string(root.join(".kalem/stats/desk-7f3a.csv")).unwrap();
    assert!(now.starts_with(crate::core::stats::CSV_HEADER));
    assert_eq!(now.lines().count(), 2, "the header and the new row: {now}");
    let s = p.stats_series(2).unwrap();
    assert_eq!(s.devices, 1);
    assert_eq!(s.days[1].words, 7 + 2);
    drop(p);
    let mut p = open(&root);
    p.set_clock(clock.clock());
    p.set_device(DEVICE);
    let session = p.session_status(SessionMode::Midnight).unwrap();
    assert_eq!(
        session.session.words,
        7 + 2,
        "today's rows in the rotated file count"
    );
}

#[test]
fn no_pack_starts_after_the_project_closed() {
    let (tmp, root) = copy_fixture("en-id");
    let (mut p, clock) = opened(&root, &tmp.path().join("repos"), None);
    let dir = git_dir(&p);
    let mut i = 0;
    while loose_count(&dir) < crate::core::git::PACK_LOOSE_COUNT {
        append(&mut p, STASIUN, &format!("Baris {i}.\n"));
        clock.advance(60);
        p.history_checkpoint(CheckpointReason::Manual).unwrap();
        i += 1;
        assert!(i < 2000, "never reached the pack threshold");
    }
    let shared = p.shared();
    let before = loose_count(&dir);
    p.close().unwrap();
    shared.maintain();
    assert_eq!(loose_count(&dir), before, "nothing packed after close");
}
