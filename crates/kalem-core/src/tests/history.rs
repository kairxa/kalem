use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use git2::Repository;
use proptest::prelude::*;

use super::*;
use crate::Error;
use crate::model::{
    CheckpointReason, DiffGranularity, DiffOpKind, HistoryLocation, MetaPatch, NodeKind, Version,
    VersionKind, WriteResult,
};
use crate::project::HistoryConfig;
use crate::watch::CoreEvent;

const STASIUN: &str = "k7f3q2xd";
const ROOFTOP: &str = "r8w1n0te";
const DEPARTURE: &str = "d4p7rt2e";
const DEVICE: &str = "desk-7f3a";
const T0: &str = "2026-10-22T21:00:00+07:00";

struct Fx {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    repos: PathBuf,
    p: Project,
    clock: ManualClock,
}

fn fx() -> Fx {
    let (tmp, root) = copy_fixture("en-id");
    let repos = tmp.path().join("appdata/repos");
    let mut p = open(&root);
    let clock = ManualClock::new(T0);
    p.set_clock(clock.clock());
    p.set_device(DEVICE);
    with_history(&mut p, &repos);
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .expect("the first version");
    Fx {
        _tmp: tmp,
        root,
        repos,
        p,
        clock,
    }
}

fn write(p: &mut Project, id: &str, body: &str) {
    let d = p.doc_read(id).unwrap();
    let r = p.doc_write(id, body, &d.hash).unwrap();
    assert!(matches!(r, WriteResult::Written { .. }), "{r:?}");
}

fn append(p: &mut Project, id: &str, extra: &str) {
    let d = p.doc_read(id).unwrap();
    write(p, id, &format!("{}{extra}", d.body));
}

fn repo(p: &Project) -> Repository {
    Repository::open(p.history_status().unwrap().git_dir.unwrap()).unwrap()
}

fn head_files(p: &Project) -> BTreeMap<String, Vec<u8>> {
    let r = repo(p);
    let tree = r.head().unwrap().peel_to_tree().unwrap();
    let mut out = BTreeMap::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, e| {
        if let Ok(blob) = e.to_object(&r).and_then(|o| o.peel_to_blob()) {
            out.insert(
                format!("{dir}{}", e.name().unwrap()),
                blob.content().to_vec(),
            );
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    out
}

fn config(repos: &Path, env: Vec<(&'static str, String)>) -> HistoryConfig {
    let mut cfg = HistoryConfig::new(repos.to_path_buf());
    cfg.worker = false;
    cfg.windows = false;
    cfg.env = Arc::new(move |k| env.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()));
    cfg
}

#[test]
fn a_plain_folder_gets_git_in_the_project() {
    let (tmp, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.set_history(config(&tmp.path().join("repos"), vec![]));
    let s = p.history_status().unwrap();
    assert!(s.enabled, "{s:?}");
    assert_eq!(s.location, Some(HistoryLocation::Project));
    assert!(root.join(".git").is_dir());
    assert!(!tmp.path().join("repos").exists());
    assert!(s.pending, "the fixture has never been committed");
    let cfg = repo(&p).config().unwrap();
    assert!(!cfg.get_bool("core.autocrlf").unwrap());
    assert!(!cfg.get_bool("core.quotePath").unwrap());
    assert!(cfg.get_bool("core.precomposeUnicode").unwrap());
}

#[test]
fn a_synced_folder_gets_a_per_device_store() {
    for marker in [".dropbox", ".dropbox.cache", ".stfolder", "onedrive"] {
        let tmp = tempfile::tempdir().unwrap();
        let sync = tmp.path().join("Sync");
        let root = sync.join("Novels/en-id");
        std::fs::create_dir_all(&root).unwrap();
        super::copy_dir(&fixture_dir("en-id"), &root);
        let mut env = vec![];
        match marker {
            ".dropbox" => std::fs::write(sync.join(marker), b"").unwrap(),
            "onedrive" => env.push(("OneDrive", sync.to_string_lossy().into_owned())),
            m => std::fs::create_dir(sync.join(m)).unwrap(),
        }
        let repos = tmp.path().join("appdata/profiles/dev/repos");
        let mut p = open(&root);
        p.set_history(config(&repos, env));
        let s = p.history_status().unwrap();
        assert_eq!(s.location, Some(HistoryLocation::Device), "{marker}");
        assert!(
            !root.join(".git").exists(),
            "{marker}: no .git and no gitfile"
        );
        let git_dir = PathBuf::from(s.git_dir.unwrap());
        assert_eq!(
            git_dir.canonicalize().unwrap(),
            repos.join("p3x8c1qe.git").canonicalize().unwrap()
        );
        let r = Repository::open(&git_dir).unwrap();
        assert_eq!(
            r.config().unwrap().get_string("core.worktree").unwrap(),
            root.to_string_lossy()
        );
        p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .unwrap();
        assert!(head_files(&p).contains_key("manuscript/kedatangan/stasiun.md"));
        assert!(!root.join(".git").exists());
    }
}

#[test]
fn an_existing_store_wins_over_detection() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Sync/en-id");
    std::fs::create_dir_all(&root).unwrap();
    super::copy_dir(&fixture_dir("en-id"), &root);
    std::fs::create_dir(tmp.path().join("Sync/.stfolder")).unwrap();
    let repos = tmp.path().join("repos");
    let mut p = open(&root);
    p.set_history(config(&repos, vec![]));
    assert_eq!(
        p.history_status().unwrap().location,
        Some(HistoryLocation::Device)
    );
    drop(p);
    std::fs::remove_dir(tmp.path().join("Sync/.stfolder")).unwrap();
    let mut p = open(&root);
    p.set_history(config(&repos, vec![]));
    assert_eq!(
        p.history_status().unwrap().location,
        Some(HistoryLocation::Device)
    );
    assert!(!root.join(".git").exists());

    let (tmp2, root2) = copy_fixture("en-id");
    let mut p = open(&root2);
    p.set_history(config(&tmp2.path().join("repos"), vec![]));
    drop(p);
    add_remote(&root2);
    std::fs::write(tmp2.path().join(".dropbox"), b"").unwrap();
    let mut p = open(&root2);
    p.set_history(config(&tmp2.path().join("repos"), vec![]));
    assert_eq!(
        p.history_status().unwrap().location,
        Some(HistoryLocation::Project)
    );
}

#[test]
fn no_store_means_no_history_but_saving_works() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Sync/en-id");
    std::fs::create_dir_all(&root).unwrap();
    super::copy_dir(&fixture_dir("en-id"), &root);
    std::fs::create_dir(tmp.path().join("Sync/.stfolder")).unwrap();
    std::fs::write(tmp.path().join("repos"), b"in the way").unwrap();
    let mut p = open(&root);
    p.set_history(config(&tmp.path().join("repos"), vec![]));
    let s = p.history_status().unwrap();
    assert!(!s.enabled);
    assert!(s.error.is_some());
    assert_eq!(kind_of(p.history_list(None).unwrap_err()), "io");
    append(&mut p, STASIUN, "Masih tersimpan.\n");
    assert!(
        std::fs::read_to_string(root.join("manuscript/kedatangan/stasiun.md"))
            .unwrap()
            .contains("Masih tersimpan.")
    );
}

fn add_remote(root: &Path) {
    Repository::open(root)
        .unwrap()
        .remote("origin", "https://example.invalid/novel.git")
        .unwrap();
}

fn refs_of(git_dir: &Path) -> BTreeMap<String, String> {
    let r = Repository::open(git_dir).unwrap();
    let mut out = BTreeMap::new();
    for rf in r.references().unwrap() {
        let rf = rf.unwrap();
        let to = match rf.target() {
            Some(id) => id.to_string(),
            None => format!("-> {}", rf.symbolic_target().unwrap().unwrap()),
        };
        out.insert(rf.name().unwrap().to_string(), to);
    }
    let head = r.find_reference("HEAD").unwrap();
    out.insert(
        "HEAD".into(),
        head.symbolic_target()
            .unwrap()
            .unwrap_or_default()
            .to_string(),
    );
    out
}

fn history_in_the_project() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf, Vec<Version>) {
    let tmp = tempfile::tempdir().unwrap();
    let onedrive = tmp.path().join("OneDrive");
    let root = onedrive.join("Documents/KalemData/860");
    super::copy_dir(&fixture_dir("en-id"), &root);
    let repos = tmp.path().join("appdata/profiles/dev/repos");
    let mut p = open(&root);
    p.set_clock(ManualClock::new(T0).clock());
    p.set_history(config(&repos, vec![("OneDrive", "/old/OneDrive".into())]));
    assert_eq!(
        p.history_status().unwrap().location,
        Some(HistoryLocation::Project)
    );
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    append(&mut p, STASIUN, "Kereta datang.\n");
    p.history_snapshot(Some("Before rooftop")).unwrap();
    append(&mut p, STASIUN, "Pintu terbuka.\n");
    p.history_checkpoint(CheckpointReason::Close).unwrap();
    let list = p.history_list(None).unwrap();
    assert_eq!(list.len(), 3);
    drop(p);
    (tmp, onedrive, root, repos, list)
}

fn onedrive_config(repos: &Path, onedrive: &Path) -> HistoryConfig {
    let mut cfg = config(repos, vec![("OneDrive", "/old/OneDrive".into())]);
    cfg.onedrive_roots = vec![onedrive.to_path_buf()];
    cfg
}

fn device_store(repos: &Path) -> PathBuf {
    repos.join("p3x8c1qe.git")
}

fn no_leftovers(repos: &Path) {
    let names: Vec<String> = std::fs::read_dir(repos)
        .map(|d| {
            d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(
        names.iter().all(|n| !n.contains("moving")),
        "no half-made store: {names:?}"
    );
}

#[test]
fn a_project_git_in_a_synced_folder_moves_to_the_device_store_once() {
    let (_tmp, onedrive, root, repos, before) = history_in_the_project();
    let refs = refs_of(&root.join(".git"));
    assert!(
        refs.keys().any(|k| k.starts_with("refs/tags/snap/")),
        "{refs:?}"
    );

    let mut p = open(&root);
    p.set_history(onedrive_config(&repos, &onedrive));
    let s = p.history_status().unwrap();
    assert_eq!(s.location, Some(HistoryLocation::Device), "{s:?}");
    assert!(s.error.is_none());
    let store = device_store(&repos);
    assert_eq!(
        PathBuf::from(s.git_dir.unwrap()).canonicalize().unwrap(),
        store.canonicalize().unwrap()
    );
    assert!(!root.join(".git").exists(), "the project .git is gone");
    no_leftovers(&repos);
    assert_eq!(refs_of(&store), refs);
    let r = Repository::open(&store).unwrap();
    let mut walk = r.revwalk().unwrap();
    walk.push_head().unwrap();
    let mut commits = 0;
    for id in walk {
        r.find_commit(id.unwrap()).unwrap().tree().unwrap();
        commits += 1;
    }
    assert_eq!(commits, 3);
    let cfg = r.config().unwrap();
    assert_eq!(
        cfg.get_string("core.worktree").unwrap(),
        root.to_string_lossy()
    );
    assert!(
        cfg.get_string("kalem.movedFrom").is_err(),
        "the mark is cleared"
    );
    assert_eq!(p.history_list(None).unwrap(), before);
    assert!(!p.history_status().unwrap().pending);
    append(&mut p, STASIUN, "Hujan turun.\n");
    let v = p
        .history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    assert!(!root.join(".git").exists());
    drop(p);

    let mut p = open(&root);
    p.set_history(onedrive_config(&repos, &onedrive));
    assert_eq!(
        p.history_status().unwrap().location,
        Some(HistoryLocation::Device)
    );
    let list = p.history_list(None).unwrap();
    assert_eq!(list[0], v);
    assert_eq!(list[1..], before[..]);
    assert!(!root.join(".git").exists());
}

#[test]
fn a_failed_check_leaves_the_project_history_as_it_was() {
    type Break = fn(&Path);
    let cases: [(&str, Break); 2] = [
        ("a branch missing", |copy| {
            std::fs::remove_file(copy.join("refs/heads/main")).unwrap()
        }),
        ("objects missing", |copy| {
            std::fs::remove_dir_all(copy.join("objects")).unwrap()
        }),
    ];
    for (what, break_it) in cases {
        let (_tmp, onedrive, root, repos, before) = history_in_the_project();
        let refs = refs_of(&root.join(".git"));
        crate::git::AFTER_COPY.with(|h| *h.borrow_mut() = Some(Box::new(break_it)));
        let mut p = open(&root);
        p.set_history(onedrive_config(&repos, &onedrive));
        crate::git::AFTER_COPY.with(|h| *h.borrow_mut() = None);
        let s = p.history_status().unwrap();
        assert!(s.enabled, "{what}: {s:?}");
        assert_eq!(s.location, Some(HistoryLocation::Project), "{what}");
        assert!(!device_store(&repos).exists(), "{what}: the copy is gone");
        no_leftovers(&repos);
        assert_eq!(refs_of(&root.join(".git")), refs, "{what}");
        assert_eq!(p.history_list(None).unwrap(), before, "{what}");
        drop(p);
        let mut p = open(&root);
        p.set_history(onedrive_config(&repos, &onedrive));
        assert_eq!(
            p.history_status().unwrap().location,
            Some(HistoryLocation::Device),
            "{what}"
        );
        assert_eq!(p.history_list(None).unwrap(), before, "{what}");
        assert!(!root.join(".git").exists(), "{what}");
    }
}

#[test]
fn a_project_git_that_cannot_be_removed_yet_goes_on_the_next_open() {
    use std::sync::atomic::Ordering;

    use crate::fs::fault::FaultFs;
    let (_tmp, onedrive, root, repos, before) = history_in_the_project();
    let fs = Arc::new(FaultFs::default());
    let mut p = open_with(fs.clone(), &root);
    fs.ok_removes.store(2, Ordering::SeqCst);
    fs.fail_removes.store(1, Ordering::SeqCst);
    p.set_history(onedrive_config(&repos, &onedrive));
    let s = p.history_status().unwrap();
    assert_eq!(s.location, Some(HistoryLocation::Device), "{s:?}");
    assert!(root.join(".git").exists(), "still there for now");
    let store = device_store(&repos);
    let mark = || {
        git2::Config::open(&store.join("config"))
            .unwrap()
            .get_string("kalem.movedFrom")
            .ok()
    };
    assert!(mark().is_some(), "the removal is still owed");
    assert_eq!(p.history_list(None).unwrap(), before);
    append(&mut p, STASIUN, "Hujan turun.\n");
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    assert_eq!(p.history_list(None).unwrap().len(), 4);
    drop(p);

    let mut p = open(&root);
    p.set_history(onedrive_config(&repos, &onedrive));
    assert_eq!(
        p.history_status().unwrap().location,
        Some(HistoryLocation::Device)
    );
    assert!(!root.join(".git").exists(), "removed on the next open");
    assert_eq!(mark(), None);
    let list = p.history_list(None).unwrap();
    assert_eq!(list.len(), 4);
    assert_eq!(list[1..], before[..]);
}

#[test]
fn a_project_git_that_is_not_to_move_stays() {
    for case in ["remote", "own commit", "outside"] {
        let (_tmp, onedrive, root, repos, before) = history_in_the_project();
        match case {
            "remote" => add_remote(&root),
            "own commit" => {
                let r = Repository::open(&root).unwrap();
                let sig = git2::Signature::now("Kai", "kai@example.invalid").unwrap();
                let tree = r.head().unwrap().peel_to_tree().unwrap();
                let parent = r.head().unwrap().peel_to_commit().unwrap();
                r.commit(Some("HEAD"), &sig, &sig, "my notes", &tree, &[&parent])
                    .unwrap();
            }
            _ => {}
        }
        let refs = refs_of(&root.join(".git"));
        let cfg = match case {
            "outside" => config(&repos, vec![("OneDrive", "/old/OneDrive".into())]),
            _ => onedrive_config(&repos, &onedrive),
        };
        let mut p = open(&root);
        p.set_history(cfg);
        assert_eq!(
            p.history_status().unwrap().location,
            Some(HistoryLocation::Project),
            "{case}"
        );
        assert_eq!(refs_of(&root.join(".git")), refs, "{case}");
        assert!(!repos.exists(), "{case}: no device store");
        if case != "own commit" {
            assert_eq!(p.history_list(None).unwrap(), before, "{case}");
        }
    }
}

#[test]
fn idle_checkpoint_after_five_minutes_exactly_once() {
    let mut f = fx();
    let start = f.p.history_list(None).unwrap().len();
    assert!(!f.p.history_status().unwrap().pending);
    f.clock.advance(3600);
    assert_eq!(f.p.history_tick().unwrap(), None);

    append(&mut f.p, STASIUN, "Satu dua tiga.\n");
    assert!(f.p.history_status().unwrap().pending);
    assert_eq!(
        f.p.history_tick().unwrap(),
        None,
        "the tick notes the change"
    );
    f.clock.advance(299);
    assert_eq!(f.p.history_tick().unwrap(), None);
    f.clock.advance(1);
    let v = f.p.history_tick().unwrap().expect("idle checkpoint");
    assert_eq!(
        (v.kind, v.reason),
        (VersionKind::Checkpoint, Some(CheckpointReason::Idle))
    );
    assert_eq!(v.device.as_deref(), Some(DEVICE));
    f.clock.advance(600);
    assert_eq!(f.p.history_tick().unwrap(), None, "exactly one");
    assert!(!f.p.history_status().unwrap().pending);
    let list = f.p.history_list(None).unwrap();
    assert_eq!(list.len(), start + 1);
    let manuscript =
        f.p.session_status(crate::model::SessionMode::AppOpened)
            .unwrap()
            .project;
    assert_eq!(list[0].counts, manuscript);
    assert_eq!(list[0].delta.words, 3);
    assert_eq!(list[0].files, 2, "the scene and this device's stats CSV");
}

#[test]
fn steady_writing_checkpoints_at_most_every_ten_minutes() {
    let mut f = fx();
    for minute in 0..25 {
        append(&mut f.p, STASIUN, &format!("Kata {minute}.\n"));
        f.p.history_tick().unwrap();
        f.clock.advance(60);
    }
    let made: Vec<_> =
        f.p.history_list(None)
            .unwrap()
            .into_iter()
            .filter(|v| v.reason == Some(CheckpointReason::Interval))
            .collect();
    assert_eq!(made.len(), 2, "{made:?}");
    assert!(
        f.p.history_list(None)
            .unwrap()
            .iter()
            .all(|v| v.reason != Some(CheckpointReason::Idle))
    );
}

#[test]
fn blur_and_close_checkpoints_and_committed_events() {
    let mut f = fx();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    f.p.start_watching(Arc::new(move |e| ev.lock().unwrap().push(e)));
    assert_eq!(
        f.p.history_checkpoint(CheckpointReason::Blur).unwrap(),
        None
    );
    append(&mut f.p, ROOFTOP, "Blur.\n");
    let v =
        f.p.history_checkpoint(CheckpointReason::Blur)
            .unwrap()
            .unwrap();
    assert_eq!(v.reason, Some(CheckpointReason::Blur));
    let committed: Vec<_> = events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            CoreEvent::Committed(c) => Some(c.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(committed.len(), 1);
    assert_eq!(committed[0].version, v);
    assert_eq!(committed[0].docs, [ROOFTOP]);

    append(&mut f.p, ROOFTOP, "Close.\n");
    let root = f.root.clone();
    drop(f.p);
    let mut p = open(&root);
    with_history(&mut p, &f.repos);
    let list = p.history_list(None).unwrap();
    assert_eq!(list[0].reason, Some(CheckpointReason::Close));
    let n = list.len();
    drop(p);
    let mut p = open(&root);
    with_history(&mut p, &f.repos);
    assert_eq!(p.history_list(None).unwrap().len(), n);
}

#[test]
fn project_flush_writes_stats_and_blur_checkpoint_without_closing() {
    let mut f = fx();
    append(&mut f.p, ROOFTOP, "Flush me.\n");
    f.p.flush().unwrap();
    let list = f.p.history_list(None).unwrap();
    assert_eq!(list[0].reason, Some(CheckpointReason::Blur));
    let count = list.len();
    f.p.flush().unwrap();
    assert_eq!(f.p.history_list(None).unwrap().len(), count);
    let stats_dir = f.root.join(".kalem/stats");
    let csvs: Vec<_> = std::fs::read_dir(&stats_dir)
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert!(!csvs.is_empty());
    append(&mut f.p, ROOFTOP, "Still open.\n");
    f.p.flush().unwrap();
    assert_eq!(f.p.history_list(None).unwrap().len(), count + 1);
}

#[test]
fn a_running_checkpoint_never_blocks_doc_write() {
    let mut f = fx();
    append(&mut f.p, STASIUN, "Sebelum.\n");
    let (entered_tx, entered) = mpsc::channel();
    let (release, release_rx) = mpsc::channel::<()>();
    let release_rx = Mutex::new(release_rx);
    let shared = f.p.shared();
    *shared.hook.lock().unwrap() = Some(Arc::new(move || {
        entered_tx.send(()).ok();
        release_rx
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(10))
            .ok();
    }));
    let worker = std::thread::spawn(move || shared.history_checkpoint(CheckpointReason::Manual));
    entered.recv_timeout(Duration::from_secs(10)).unwrap();
    let t = Instant::now();
    append(&mut f.p, STASIUN, "Selama.\n");
    let ms = t.elapsed().as_millis();
    assert!(ms < 1000, "doc_write took {ms} ms while a checkpoint ran");
    release.send(()).unwrap();
    let v = worker.join().unwrap().unwrap();
    assert!(v.is_some());
    *f.p.shared().hook.lock().unwrap() = None;
}

fn png() -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n IHDR\r\n\r\n".to_vec();
    png.extend_from_slice(&[b'x'; 512]);
    png.extend_from_slice(b" tail\r\n");
    png
}

#[test]
fn bytes_are_kept_exactly_and_ignored_files_never_committed() {
    let mut f = fx();
    let crlf = "---\r\nid: crlf0001\r\ntitle: CRLF\r\n---\r\nBaris satu.\r\nBaris dua.\r\n";
    put(&f.root, "research/pic.png", "");
    std::fs::write(f.root.join("research/pic.png"), png()).unwrap();
    put(&f.root, "manuscript/kedatangan/crlf.md", crlf);
    let big = vec![b'z'; 20 * 1024 * 1024 + 1];
    std::fs::write(f.root.join("research/big.bin"), &big).unwrap();
    for p in [
        ".kalem/local/state.json",
        ".kalem/cache/mentions.json",
        ".kalem/conflicts/x.k7f3q2xd.1.theirs.md",
        ".kalem/recovery/x.k7f3q2xd.1.md",
        "manuscript/kedatangan/stasiun.md.kalem-tmp",
        ".kalem/stats/laptop-2b9q.csv",
    ] {
        put(&f.root, p, "x\n");
    }
    f.p.handle_fs_events(&[f.root.join("manuscript/kedatangan/crlf.md")]);
    let v =
        f.p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .unwrap();
    let head = head_files(&f.p);
    assert_eq!(head["research/pic.png"], png());
    assert_eq!(head["manuscript/kedatangan/crlf.md"], crlf.as_bytes());
    assert!(head.contains_key(".kalem/stats/laptop-2b9q.csv"));
    for absent in [
        "research/big.bin",
        ".kalem/local/state.json",
        ".kalem/cache/mentions.json",
        ".kalem/conflicts/x.k7f3q2xd.1.theirs.md",
        ".kalem/recovery/x.k7f3q2xd.1.md",
        "manuscript/kedatangan/stasiun.md.kalem-tmp",
    ] {
        assert!(!head.contains_key(absent), "{absent} was committed");
    }
    assert_eq!(
        std::fs::read(f.root.join("research/big.bin"))
            .unwrap()
            .len(),
        big.len()
    );

    std::fs::write(f.root.join("research/pic.png"), b"changed").unwrap();
    std::fs::write(
        f.root.join("manuscript/kedatangan/crlf.md"),
        crlf.replace("\r\n", "\n"),
    )
    .unwrap();
    f.p.history_restore(None, &v.id).unwrap();
    assert_eq!(
        std::fs::read(f.root.join("research/pic.png")).unwrap(),
        png()
    );
    assert_eq!(
        std::fs::read(f.root.join("manuscript/kedatangan/crlf.md")).unwrap(),
        crlf.as_bytes()
    );
    assert!(
        f.root.join("research/big.bin").exists(),
        "untracked files are left alone"
    );
}

#[test]
fn snapshots_are_versions_with_tags() {
    let f = fx();
    let a = f.p.history_snapshot(Some("  Before rooftop ")).unwrap();
    assert_eq!(a.kind, VersionKind::Snapshot);
    assert_eq!(a.title.as_deref(), Some("Before rooftop"));
    assert_eq!(a.reason, None);
    let b = f.p.history_snapshot(Some("")).unwrap();
    assert_eq!(b.title, None, "blank title is null");
    let c = f.p.history_snapshot(None).unwrap();
    assert_ne!(a.id, b.id);
    assert_ne!(b.id, c.id, "always a version, even with nothing pending");
    let r = repo(&f.p);
    let mut tags: Vec<String> = r
        .tag_names(Some("snap/*"))
        .unwrap()
        .iter()
        .flatten()
        .flatten()
        .map(String::from)
        .collect();
    tags.sort();
    assert_eq!(
        tags,
        [
            "snap/2026-10-22-2100",
            "snap/2026-10-22-2100-2",
            "snap/2026-10-22-2100-3"
        ]
    );
    let tag = r
        .find_reference("refs/tags/snap/2026-10-22-2100")
        .unwrap()
        .peel_to_tag()
        .unwrap();
    assert_eq!(tag.message().unwrap(), Some("Before rooftop"));
    assert_eq!(tag.target_id().to_string(), a.id);
    let list = f.p.history_list(None).unwrap();
    assert_eq!(list[2].title.as_deref(), Some("Before rooftop"));
}

#[test]
fn scene_versions_follow_renames_and_moves() {
    let mut f = fx();
    let first = f.p.history_list(Some(STASIUN)).unwrap();
    assert_eq!(first.len(), 1, "the first version holds the scene");
    append(&mut f.p, STASIUN, "Dua kata.\n");
    let v1 =
        f.p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .unwrap();
    append(&mut f.p, ROOFTOP, "Only rooftop.\n");
    let other =
        f.p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .unwrap();
    let snap = f.p.history_snapshot(Some("Snap")).unwrap();
    f.p.node_rename(STASIUN, "Stasiun Kota").unwrap();
    f.p.node_rename_file(STASIUN).unwrap();
    let renamed =
        f.p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .unwrap();
    f.p.node_move(STASIUN, DEPARTURE, 0).unwrap();
    let moved =
        f.p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .unwrap();
    append(&mut f.p, STASIUN, "Tiga kata lagi.\n");
    let last =
        f.p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .unwrap();

    let list = f.p.history_list(Some(STASIUN)).unwrap();
    let ids: Vec<&str> = list.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            &last.id,
            &moved.id,
            &renamed.id,
            &snap.id,
            &v1.id,
            &first[0].id
        ]
        .map(|s| s.as_str())
    );
    assert!(
        !ids.contains(&other.id.as_str()),
        "rooftop-only versions are not listed"
    );
    let now = f.p.doc_read(STASIUN).unwrap();
    assert_eq!(list[0].counts, crate::counts::count(&now.body));
    assert_eq!(list[0].delta.words, 3);
    assert_eq!(list[1].delta.words, 0);
    assert_eq!(list[4].delta.words, 2);
    let oldest = list.last().unwrap();
    assert_eq!(
        oldest.delta.words as u32, oldest.counts.words,
        "oldest: minus zero"
    );
    let project = f.p.history_list(None).unwrap();
    assert_eq!(project[0].counts.words - project[1].counts.words, 3);
    assert_eq!(
        kind_of(f.p.history_list(Some("nosuchid")).unwrap_err()),
        "not_found"
    );
}

#[test]
fn compare_and_changes() {
    let mut f = fx();
    let old_body = f.p.doc_read(STASIUN).unwrap().body;
    let v = f.p.history_snapshot(Some("Awal")).unwrap();
    write(&mut f.p, STASIUN, &old_body.replace("Hujan", "Gerimis"));
    let id =
        f.p.node_create(DEPARTURE, NodeKind::Doc, "Baru", None, None)
            .unwrap()
            .id;
    write(&mut f.p, &id, "Teks baru.\n");
    f.p.node_trash(ROOFTOP).unwrap();

    let d =
        f.p.history_compare(STASIUN, &v.id, None, DiffGranularity::Word)
            .unwrap();
    let side = |skip| {
        d.ops
            .iter()
            .filter(|o| o.kind != skip)
            .map(|o| o.text.as_str())
            .collect::<String>()
    };
    assert_eq!(side(DiffOpKind::Insert), old_body);
    assert_eq!(
        side(DiffOpKind::Delete),
        f.p.doc_read(STASIUN).unwrap().body
    );
    assert_eq!(d.deleted.words, 1);
    assert_eq!(d.inserted.words, 1);
    let d =
        f.p.history_compare(&id, &v.id, None, DiffGranularity::Char)
            .unwrap();
    assert_eq!(d.ops.len(), 1);
    assert_eq!(
        kind_of(
            f.p.history_compare("nosuchid", &v.id, None, DiffGranularity::Word)
                .unwrap_err()
        ),
        "not_found"
    );
    assert_eq!(
        kind_of(
            f.p.history_compare(STASIUN, "0123abcd", None, DiffGranularity::Word)
                .unwrap_err()
        ),
        "not_found"
    );
    let later = f.p.history_snapshot(None).unwrap();
    let d =
        f.p.history_compare(STASIUN, &v.id, Some(&later.id), DiffGranularity::Word)
            .unwrap();
    assert_eq!(d.inserted.words, 1);

    let changes = f.p.history_changes(&v.id).unwrap();
    let ids: Vec<&str> = changes.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        ids,
        [STASIUN, id.as_str()],
        "binder order; a trashed doc's body is unchanged"
    );
    assert_eq!(changes[1].then, None);
    assert!(changes[0].then.is_some() && changes[0].now.is_some());
}

#[test]
fn restoring_a_scene_makes_a_new_version_and_keeps_frontmatter() {
    let mut f = fx();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    f.p.start_watching(Arc::new(move |e| ev.lock().unwrap().push(e)));
    let path = f.root.join("manuscript/kedatangan/stasiun.md");
    let snap_body = f.p.doc_read(STASIUN).unwrap().body;
    let snap = f.p.history_snapshot(Some("Before rooftop")).unwrap();
    write(&mut f.p, STASIUN, "Semua ditulis ulang.\n");
    f.p.doc_set_meta(
        STASIUN,
        &MetaPatch {
            status: Some(Some("done".into())),
            ..Default::default()
        },
    )
    .unwrap();
    let typed = std::fs::read(&path).unwrap();
    let before_list = f.p.history_list(None).unwrap();

    let r = f.p.history_restore(Some(STASIUN), &snap.id).unwrap();
    let cp = r.checkpoint.clone().expect("the typed text was pending");
    assert_eq!(cp.reason, Some(CheckpointReason::BeforeRestore));
    let v = r.version.clone().unwrap();
    assert_eq!(v.kind, VersionKind::Restore);
    assert_eq!(v.title.as_deref(), Some("Before rooftop"));
    let d = f.p.doc_read(STASIUN).unwrap();
    assert_eq!(d.body, snap_body);
    assert_eq!(d.meta.status.as_deref(), Some("done"), "frontmatter as now");
    assert_eq!(r.changed.len(), 1);
    assert_eq!(
        (r.changed[0].id.as_str(), r.changed[0].hash.as_str()),
        (STASIUN, d.hash.as_str())
    );
    let list = f.p.history_list(None).unwrap();
    assert_eq!(list.len(), before_list.len() + 2);
    assert_eq!(list[1].id, cp.id);
    let r2 = repo(&f.p);
    let head = r2.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.parent_id(0).unwrap().to_string(), cp.id);
    assert!(f.p.handle_fs_events(std::slice::from_ref(&path)).is_empty());
    assert!(
        !events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, CoreEvent::External(_)))
    );
    f.p.history_restore(Some(STASIUN), &cp.id).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), typed);
    let again = f.p.history_restore(Some(STASIUN), &cp.id).unwrap();
    assert_eq!((again.checkpoint, again.version), (None, None));
    assert_eq!(
        kind_of(f.p.history_restore(Some("nosuchid"), &cp.id).unwrap_err()),
        "not_found"
    );
}

#[test]
fn restoring_the_project_and_back_is_byte_identical() {
    let mut f = fx();
    let snap = f.p.history_snapshot(Some("S")).unwrap();
    let at_snap = project_files(&f.root);
    append(&mut f.p, STASIUN, "Ditambah.\n");
    let folder =
        f.p.node_create(DEPARTURE, NodeKind::Folder, "Bab Baru", None, None)
            .unwrap()
            .id;
    let id =
        f.p.node_create(&folder, NodeKind::Doc, "Adegan", None, None)
            .unwrap()
            .id;
    write(&mut f.p, &id, "Baru sekali.\n");
    f.p.node_trash(ROOFTOP).unwrap();
    f.clock.advance(60);
    let cp =
        f.p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .unwrap();
    let before = project_files(&f.root);
    assert!(before.keys().any(|k| k.starts_with(".kalem/stats/")));

    let r = f.p.history_restore(None, &snap.id).unwrap();
    assert_eq!(r.checkpoint, None, "nothing was pending");
    assert_eq!(r.version.unwrap().kind, VersionKind::Restore);
    let mut now = project_files(&f.root);
    let stats: Vec<String> = now
        .keys()
        .filter(|k| k.starts_with(".kalem/stats/"))
        .cloned()
        .collect();
    assert!(!stats.is_empty(), "writing history is never rolled back");
    now.retain(|k, _| !k.starts_with(".kalem/stats/"));
    let mut want = at_snap.clone();
    want.retain(|k, _| !k.starts_with(".kalem/stats/"));
    assert_eq!(changed(&want, &now), Vec::<String>::new());
    assert!(
        !f.root.join("manuscript/departure/Bab Baru").exists(),
        "emptied folders go"
    );
    let tree = f.p.binder_tree().unwrap();
    assert_eq!(by_title(&tree, "The Rooftop").trashed_from, None);
    assert!(r.changed.iter().any(|c| c.id == STASIUN));
    assert!(r.tree == tree);

    f.p.history_restore(None, &cp.id).unwrap();
    assert_eq!(
        changed(&before, &project_files(&f.root)),
        Vec::<String>::new()
    );
    assert_eq!(f.p.doc_read(&id).unwrap().body, "Baru sekali.\n");
}

#[test]
fn a_scene_cannot_be_restored_to_a_version_from_before_it_existed() {
    let mut f = fx();
    let before = f.p.history_snapshot(Some("Before the new scene")).unwrap();
    let id =
        f.p.node_create(DEPARTURE, NodeKind::Doc, "Brand New", None, None)
            .unwrap()
            .id;
    write(&mut f.p, &id, "Fresh words.\n");
    f.p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    let list = f.p.history_list(Some(&id)).unwrap();
    let row = list.iter().find(|v| v.id == before.id).unwrap();
    assert!(row.absent);
    assert_eq!(row.counts.words, 0);
    assert!(!list[0].absent);
    assert!(f.p.history_list(None).unwrap().iter().all(|v| !v.absent));
    let n = f.p.history_list(None).unwrap().len();
    let err = f.p.history_restore(Some(&id), &before.id).unwrap_err();
    assert_eq!(kind_of(err), "not_found");
    assert_eq!(f.p.doc_read(&id).unwrap().body, "Fresh words.\n");
    assert_eq!(f.p.history_list(None).unwrap().len(), n);
}

#[derive(Debug, Clone)]
enum Op {
    Write(bool, String),
    Checkpoint,
    Snapshot,
    RestoreDoc(usize),
    RestoreProject(usize),
    Replace(String),
    Resolve(u8),
}

fn op() -> impl Strategy<Value = Op> {
    let word = prop_oneof![Just("hujan"), Just("kapal"), Just("ferry"), Just("駅")];
    prop_oneof![
        (any::<bool>(), word.clone()).prop_map(|(a, w)| Op::Write(a, w.to_string())),
        Just(Op::Checkpoint),
        Just(Op::Snapshot),
        (0usize..8).prop_map(Op::RestoreDoc),
        (0usize..8).prop_map(Op::RestoreProject),
        word.prop_map(|w| Op::Replace(w.to_string())),
        (0u8..3).prop_map(Op::Resolve),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn history_only_grows(ops in prop::collection::vec(op(), 1..10)) {
        let mut f = fx();
        let mut seen: Vec<String> = f.p.history_list(None).unwrap().into_iter().map(|v| v.id).collect();
        for op in ops {
            match op {
                Op::Write(a, w) => append(&mut f.p, if a { STASIUN } else { ROOFTOP }, &format!(" {w}")),
                Op::Checkpoint => { f.p.history_checkpoint(CheckpointReason::Manual).unwrap(); }
                Op::Snapshot => { f.p.history_snapshot(None).unwrap(); }
                Op::RestoreDoc(k) => { f.p.history_restore(Some(STASIUN), &seen[k % seen.len()]).unwrap(); }
                Op::RestoreProject(k) => { f.p.history_restore(None, &seen[k % seen.len()]).unwrap(); }
                Op::Replace(w) => {
                    let q = crate::model::SearchQuery {
                        text: w, regex: false, case: false, whole_word: false, fields: vec![],
                        scope: crate::model::SearchScope::Manuscript,
                    };
                    f.p.replace_apply(&q, "X", None).unwrap();
                }
                Op::Resolve(k) => {
                    let rel = "manuscript/kedatangan/rooftop.sync-conflict-20261022-101500-ABCDEFG.md";
                    let text = std::fs::read_to_string(f.root.join("manuscript/kedatangan/rooftop.md"))
                        .unwrap()
                        .replace("hummed", "slept");
                    put(&f.root, rel, &text);
                    f.p.handle_fs_events(&[f.root.join(rel)]);
                    let id = f.p.conflicts_list().unwrap()[0].id.clone();
                    let r = match k {
                        0 => crate::model::Resolution::Mine,
                        1 => crate::model::Resolution::Theirs,
                        _ => crate::model::Resolution::Merged { text: "Digabung.\n".into() },
                    };
                    f.p.conflict_resolve(&id, &r).unwrap();
                }
            }
            let list: Vec<String> = f.p.history_list(None).unwrap().into_iter().map(|v| v.id).collect();
            prop_assert!(list.len() >= seen.len());
            for id in &seen {
                prop_assert!(list.contains(id), "{id} vanished");
            }
            let r = repo(&f.p);
            let head = r.head().unwrap().target().unwrap();
            for id in &seen {
                let id = git2::Oid::from_str(id).unwrap();
                prop_assert!(head == id || r.graph_descendant_of(head, id).unwrap());
            }
            seen = list;
        }
    }
}

#[test]
fn unknown_versions_are_not_found() {
    let f = fx();
    assert_eq!(kind_of(f.p.history_changes("zz").unwrap_err()), "not_found");
    assert!(matches!(
        f.p.history_changes("0000000000000000000000000000000000000001")
            .unwrap_err(),
        Error::NotFound(_)
    ));
    let v = f.p.history_snapshot(Some("S1")).unwrap();
    assert_eq!(
        kind_of(f.p.history_changes_between(&v.id, Some("zz")).unwrap_err()),
        "not_found"
    );
}

#[test]
fn history_changes_between_compares_two_commits_independently_of_live() {
    let mut f = fx();
    let v1 = f.p.history_snapshot(Some("One")).unwrap();
    write(&mut f.p, STASIUN, "First change in version two.\n");
    let manuscript_id = f.p.snapshot().unwrap().tree.manuscript.id;
    let added =
        f.p.node_create(&manuscript_id, NodeKind::Doc, "Epilogue", None, None)
            .unwrap();
    write(&mut f.p, &added.id, "New epilogue scene.\n");
    let v2 = f.p.history_snapshot(Some("Two")).unwrap();
    write(&mut f.p, STASIUN, "Live edit after version two.\n");
    f.p.node_trash(&added.id).unwrap();

    let between = f.p.history_changes_between(&v1.id, Some(&v2.id)).unwrap();
    let ids: Vec<&str> = between.iter().map(|d| d.id.as_str()).collect();
    assert!(ids.contains(&STASIUN));
    assert!(ids.contains(&added.id.as_str()));
    let ep = between.iter().find(|d| d.id == added.id).unwrap();
    assert!(ep.then.is_none());
    assert!(ep.now.is_some());

    let reverse = f.p.history_changes_between(&v2.id, Some(&v1.id)).unwrap();
    let ep_rev = reverse.iter().find(|d| d.id == added.id).unwrap();
    assert!(ep_rev.then.is_some());
    assert!(ep_rev.now.is_none());
}

#[cfg(unix)]
#[test]
fn restoring_the_project_does_not_follow_a_folder_link() {
    let mut f = fx();
    let snap = f.p.history_snapshot(Some("S")).unwrap();
    let moved = f._tmp.path().join("moved-departure");
    let outside = f._tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let departure = f.root.join("manuscript/departure");
    std::fs::rename(&departure, &moved).unwrap();
    std::os::unix::fs::symlink(&outside, &departure).unwrap();

    f.p.history_restore(None, &snap.id).unwrap();

    let leaked: Vec<_> = std::fs::read_dir(&outside).unwrap().collect();
    assert!(
        leaked.is_empty(),
        "restore wrote through the link: {leaked:?}"
    );
    assert!(
        std::fs::symlink_metadata(&departure)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the link is left for the writer to sort out"
    );
}

#[cfg(unix)]
#[test]
fn restoring_the_project_never_removes_through_a_link() {
    let mut f = fx();
    let snap = f.p.history_snapshot(Some("S")).unwrap();
    put(&f.root, "research/extra/kept.txt", "outside twin\n");
    put(&f.root, "research/solo.txt", "solo twin\n");
    f.clock.advance(60);
    f.p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    assert!(head_files(&f.p).contains_key("research/extra/kept.txt"));

    let outside = f._tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let folder = f.root.join("research/extra");
    let solo = f.root.join("research/solo.txt");
    std::fs::rename(&folder, outside.join("extra")).unwrap();
    std::fs::rename(&solo, outside.join("solo.txt")).unwrap();
    std::os::unix::fs::symlink(outside.join("extra"), &folder).unwrap();
    std::os::unix::fs::symlink(outside.join("solo.txt"), &solo).unwrap();

    f.p.history_restore(None, &snap.id).unwrap();

    assert_eq!(
        std::fs::read(outside.join("extra/kept.txt")).unwrap(),
        b"outside twin\n"
    );
    assert_eq!(
        std::fs::read(outside.join("solo.txt")).unwrap(),
        b"solo twin\n"
    );
    for link in [&folder, &solo] {
        assert!(
            std::fs::symlink_metadata(link)
                .unwrap()
                .file_type()
                .is_symlink(),
            "{} is left for the writer",
            link.display()
        );
    }
}

#[cfg(unix)]
#[test]
fn restoring_the_project_refuses_a_linked_tmp_file() {
    let mut f = fx();
    let snap = f.p.history_snapshot(Some("S")).unwrap();
    append(&mut f.p, STASIUN, "Ditambah.\n");
    f.clock.advance(60);
    f.p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    let doc = f.root.join("manuscript/kedatangan/stasiun.md");
    let now = std::fs::read(&doc).unwrap();
    let victim = f._tmp.path().join("victim.txt");
    std::fs::write(&victim, b"keep me\n").unwrap();
    std::os::unix::fs::symlink(&victim, crate::fs::tmp_path(&doc)).unwrap();

    assert!(f.p.history_restore(None, &snap.id).is_err());

    assert_eq!(std::fs::read(&victim).unwrap(), b"keep me\n");
    assert_eq!(std::fs::read(&doc).unwrap(), now, "the scene is as it was");
}

fn plant_git_entries(p: &Project) -> String {
    let r = repo(p);
    let head = r.head().unwrap().peel_to_commit().unwrap();
    let base = head.tree().unwrap();
    let blob = r.blob(b"[core]\n\thooksPath = /tmp/evil\n").unwrap();
    let mut inner = r.treebuilder(None).unwrap();
    inner.insert("planted", blob, 0o100_644).unwrap();
    let inner = inner.write().unwrap();
    let mut entries: Vec<(Vec<u8>, &str, git2::Oid)> = base
        .iter()
        .map(|e| {
            let tree = e.kind() == Some(git2::ObjectType::Tree);
            (
                e.name_bytes().to_vec(),
                if tree { "40000" } else { "100644" },
                e.id(),
            )
        })
        .collect();
    for name in [".git", ".GIT"] {
        entries.push((name.as_bytes().to_vec(), "40000", inner));
    }
    entries.sort_by_key(|(name, mode, _)| {
        let mut key = name.clone();
        if *mode == "40000" {
            key.push(b'/');
        }
        key
    });
    let mut raw = Vec::new();
    for (name, mode, id) in &entries {
        raw.extend_from_slice(mode.as_bytes());
        raw.push(b' ');
        raw.extend_from_slice(name);
        raw.push(0);
        raw.extend_from_slice(id.as_bytes());
    }
    let tree_id = r
        .odb()
        .unwrap()
        .write(git2::ObjectType::Tree, &raw)
        .unwrap();
    let tree = r.find_tree(tree_id).unwrap();
    let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
    r.commit(None, &sig, &sig, "crafted", &tree, &[&head])
        .unwrap()
        .to_string()
}

#[test]
fn restoring_the_project_never_writes_git_folders() {
    let mut f = fx();
    let crafted = plant_git_entries(&f.p);

    f.p.history_restore(None, &crafted).unwrap();

    for planted in [".git/planted", ".GIT/planted"] {
        assert!(!f.root.join(planted).exists(), "{planted} was written");
    }
    assert!(
        !f.root.join(".GIT").exists(),
        "no folder was made for it either"
    );
}

#[test]
fn restoring_a_future_format_project_fails_before_writing() {
    let mut f = fx();
    let original_yaml = std::fs::read_to_string(f.root.join("kalem.yaml")).unwrap();
    let r = repo(&f.p);
    let head = r.head().unwrap().peel_to_commit().unwrap();
    let base = head.tree().unwrap();
    let mut tb = r.treebuilder(Some(&base)).unwrap();
    let future_blob = r
        .blob(b"format: 99\nid: p3x8c1qe\ntitle: Future\nlang: id\n")
        .unwrap();
    tb.insert("kalem.yaml", future_blob, 0o100_644).unwrap();
    let tree = r.find_tree(tb.write().unwrap()).unwrap();
    let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
    let future_commit = r
        .commit(None, &sig, &sig, "future format", &tree, &[&head])
        .unwrap()
        .to_string();

    let err = f.p.history_restore(None, &future_commit).unwrap_err();
    assert!(matches!(err, Error::UnsupportedVersion(_)), "{err:?}");
    assert_eq!(
        std::fs::read_to_string(f.root.join("kalem.yaml")).unwrap(),
        original_yaml
    );
    assert!(Project::open(&f.root).is_ok());
}
