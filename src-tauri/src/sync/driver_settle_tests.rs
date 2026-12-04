use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::*;
use crate::core::fs::ProjectFs;
use crate::core::volatile_fs::VolatileFs;

const DIALECT: Dialect = Dialect::ListOnly;

type Persist = Box<dyn FnMut(&[u8], u64) -> Result<(), PersistFailed>>;

fn open_on(
    root: &Path,
    fs: Arc<dyn ProjectFs>,
    remote_root: &Path,
    state: SyncState,
    floor: u64,
) -> (Driver<Persist>, Saved) {
    let saved: Saved = Rc::new(RefCell::new(Vec::new()));
    let recorder = Rc::clone(&saved);
    let persist: Persist = Box::new(move |state: &[u8], floor: u64| {
        recorder.borrow_mut().push((state.to_vec(), floor));
        Ok(())
    });
    let driver = Driver::open_at_with_fs(
        root,
        fs,
        state,
        floor,
        test_keys(),
        Binding {
            remote_project_id: None,
            first_sync: true,
        },
        test_config(),
        Box::new(DirRemote::open(remote_root, TEST_RPID, DIALECT)),
        SharedGovernor::new(),
        persist,
        0x15,
    )
    .expect("a synced book opens");
    (driver, saved)
}

fn open_b(root: &Path, remote_root: &Path) -> (Driver<Persist>, Saved) {
    open_on(
        root,
        Arc::new(crate::core::fs::StdFs),
        remote_root,
        fresh_state("devaaaab"),
        0,
    )
}

fn last_state(saved: &Saved) -> (SyncState, u64) {
    let (bytes, floor) = saved.borrow().last().cloned().expect("a state persisted");
    (SyncState::parse(&bytes).expect("the state parses"), floor)
}

fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, rel: &str, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if entry.file_type().unwrap().is_dir() {
                if name == ".kalem" {
                    let conflicts = entry.path().join("conflicts");
                    if conflicts.is_dir() {
                        walk(&conflicts, ".kalem/conflicts", out);
                    }
                } else if name != ".git" {
                    walk(&entry.path(), &path, out);
                }
            } else {
                out.insert(path, std::fs::read(entry.path()).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, "", &mut out);
    out
}

struct Pair {
    _tmp: Vec<tempfile::TempDir>,
    root_a: PathBuf,
    root_b: PathBuf,
    remote: PathBuf,
    fs_a: Arc<VolatileFs>,
    ids: [String; 3],
}

fn pair() -> Pair {
    let (tmp_a, tmp_b, tmp_r) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let mut book = Project::create(tmp_a.path(), "Sepasang").unwrap();
    let manuscript = book.binder_tree().unwrap().manuscript.id;
    let ids = ["Satu", "Dua", "Tiga"].map(|title| {
        let id = book
            .node_create(&manuscript, NodeKind::Doc, title, None, None)
            .unwrap()
            .id;
        let read = book.doc_read(&id).unwrap();
        book.doc_write(&id, &format!("{title} mula-mula.\n"), &read.hash)
            .unwrap();
        id
    });
    drop(book);
    copy_dir(tmp_a.path(), tmp_b.path());
    Pair {
        root_a: tmp_a.path().to_path_buf(),
        root_b: tmp_b.path().to_path_buf(),
        remote: tmp_r.path().to_path_buf(),
        fs_a: Arc::new(VolatileFs::new(tmp_a.path())),
        ids,
        _tmp: vec![tmp_a, tmp_b, tmp_r],
    }
}

fn write<P>(driver: &mut Driver<P>, id: &str, body: &str)
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    let read = driver.project().doc_read(id).unwrap();
    driver
        .project_mut()
        .doc_write(id, body, &read.hash)
        .unwrap();
}

fn path_of<P>(driver: &Driver<P>, id: &str) -> String
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    node_path(&driver.project().binder_tree().unwrap(), id).expect("the scene is in the binder")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Held {
    Refused,
    Unlistable,
    RefusalForgotten,
}

fn p8(held: Held) -> Vec<&'static str> {
    let pair = pair();
    let (mut a, saved_a) = open_on(
        &pair.root_a,
        pair.fs_a.clone() as Arc<dyn ProjectFs>,
        &pair.remote,
        fresh_state("devaaaaa"),
        0,
    );
    let now = drive_until_quiet(&mut [&mut a], &pair.remote, DIALECT, 0);
    let (mut b, _) = open_b(&pair.root_b, &pair.remote);
    let now = drive_until_quiet(&mut [&mut a, &mut b], &pair.remote, DIALECT, now);
    let [x, y, z] = &pair.ids;
    write(&mut b, x, "Satu dari B.\n");
    let y_path = path_of(&b, y);
    std::fs::remove_file(pair.root_b.join(&y_path)).unwrap();
    let now = drive_until_quiet(&mut [&mut b], &pair.remote, DIALECT, now);
    assert!(
        !remote_snapshot(&pair.remote, DIALECT).is_empty(),
        "B pushed its edit and its tombstone"
    );
    write(&mut a, z, "Tiga dari A.\n");
    match held {
        Held::Refused => {
            *pair.fs_a.plants.fail_sync_dir_at.lock().unwrap() = Some(pair.root_a.clone());
        }
        Held::Unlistable => {
            *pair.fs_a.plants.unlistable.lock().unwrap() = Some(pair.root_a.join("trash"));
        }
        Held::RefusalForgotten => {
            a.project()
                .shared()
                .settle_plants()
                .forget_refusal
                .store(true, Ordering::SeqCst);
            *pair.fs_a.plants.fail_sync_dir_at.lock().unwrap() = Some(pair.root_a.clone());
        }
    }
    let remote_before = remote_snapshot(&pair.remote, DIALECT);
    let files_before = files(&pair.root_a);
    let entries_before = a.engine().state().entries.clone();
    let now = drive_until_quiet(&mut [&mut a], &pair.remote, DIALECT, now + 120_000);
    let mut changed = Vec::new();
    if remote_snapshot(&pair.remote, DIALECT) != remote_before {
        changed.push("the remote");
    }
    if files(&pair.root_a) != files_before {
        changed.push("A's files");
    }
    if a.engine().state().entries != entries_before {
        changed.push("A's synced entries");
    }
    let found = pair.fs_a.violations();
    assert!(found.is_empty(), "P8 {held:?}: {}", found.join("\n"));
    if held == Held::RefusalForgotten {
        return changed;
    }
    *pair.fs_a.plants.unlistable.lock().unwrap() = None;
    let (restarted, mut a) = if held == Held::Unlistable {
        (pair.fs_a.clone(), a)
    } else {
        let (state, floor) = last_state(&saved_a);
        drop(a);
        let restarted = Arc::new(pair.fs_a.handle());
        let (a, _) = open_on(
            &pair.root_a,
            restarted.clone() as Arc<dyn ProjectFs>,
            &pair.remote,
            state,
            floor,
        );
        (restarted, a)
    };
    drive_until_quiet(&mut [&mut a, &mut b], &pair.remote, DIALECT, now);
    assert_eq!(
        a.project().doc_read(x).unwrap().body,
        "Satu dari B.\n",
        "P8 {held:?}: B's newer file reaches A"
    );
    assert!(
        !pair.root_a.join(&y_path).exists(),
        "P8 {held:?}: B's tombstone reaches A"
    );
    assert_eq!(
        b.project().doc_read(z).unwrap().body,
        "Tiga dari A.\n",
        "P8 {held:?}: A's held edit is not lost"
    );
    let found = restarted.violations();
    assert!(
        found.is_empty(),
        "P8 {held:?} reopened: {}",
        found.join("\n")
    );
    changed
}

#[test]
fn p8_a_refused_flush_sends_writes_and_adopts_nothing_until_reopened() {
    assert_eq!(p8(Held::Refused), Vec::<&str>::new());
}

#[test]
fn p8_a_folder_that_cannot_be_listed_holds_every_key_while_it_lasts() {
    assert_eq!(p8(Held::Unlistable), Vec::<&str>::new());
}

#[test]
fn p8_control_a_refusal_retried_to_ok_sends_the_held_edit() {
    let changed = p8(Held::RefusalForgotten);
    assert!(
        changed.contains(&"the remote"),
        "the control's doors reopen and push: {changed:?}"
    );
}

fn p9(restart: bool) {
    let pair = pair();
    let (mut a, saved_a) = open_on(
        &pair.root_a,
        pair.fs_a.clone() as Arc<dyn ProjectFs>,
        &pair.remote,
        fresh_state("devaaaaa"),
        0,
    );
    let now = drive_until_quiet(&mut [&mut a], &pair.remote, DIALECT, 0);
    let (mut b, _) = open_b(&pair.root_b, &pair.remote);
    let now = drive_until_quiet(&mut [&mut a, &mut b], &pair.remote, DIALECT, now);
    let x = &pair.ids[0];
    write(&mut b, x, "Satu dari B.\n");
    let now = drive_until_quiet(&mut [&mut b], &pair.remote, DIALECT, now);
    let pushed = remote_snapshot(&pair.remote, DIALECT);
    let fs = pair.fs_a.clone();
    let trash = pair.root_a.join("trash");
    let x_abs = pair.root_a.join(path_of(&a, x));
    let hook_target = x_abs.clone();
    let armed = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let hook_armed = armed.clone();
    let hook_fs = Arc::downgrade(&fs);
    fs.set_hook(Some(Arc::new(move |call: &'static str, path: &Path| {
        if call == "rename"
            && path == hook_target
            && hook_armed.swap(false, Ordering::SeqCst)
            && let Some(fs) = hook_fs.upgrade()
        {
            *fs.plants.unlistable.lock().unwrap() = Some(trash.clone());
        }
    })));
    let mut seen = remote_snapshot(&pair.remote, DIALECT);
    let mut at = now + 120_000;
    for _ in 0..6 {
        drive_round(&mut [&mut a], &pair.remote, DIALECT, at, &mut seen);
        at += 5_000;
        if !armed.load(Ordering::SeqCst) {
            break;
        }
    }
    assert!(!armed.load(Ordering::SeqCst), "A applied B's write");
    assert!(
        !a.engine().state().applying.is_empty(),
        "P9: the engine kept its receipts: the batch's `Applied` was withheld"
    );
    assert!(
        std::fs::read_to_string(&x_abs)
            .unwrap()
            .ends_with("Satu dari B.\n"),
        "P9: the received bytes are on disk"
    );
    drive_round(&mut [&mut a], &pair.remote, DIALECT, at, &mut seen);
    fs.set_hook(None);
    *fs.plants.unlistable.lock().unwrap() = None;
    let mut a = if restart {
        let (state, floor) = last_state(&saved_a);
        drop(a);
        let (a, _) = open_on(
            &pair.root_a,
            Arc::new(fs.handle()) as Arc<dyn ProjectFs>,
            &pair.remote,
            state,
            floor,
        );
        a
    } else {
        a
    };
    drive_until_quiet(&mut [&mut a, &mut b], &pair.remote, DIALECT, at + 120_000);
    assert_eq!(
        a.project().doc_read(x).unwrap().body,
        "Satu dari B.\n",
        "P9: A holds B's edit"
    );
    assert_eq!(
        b.project().doc_read(x).unwrap().body,
        "Satu dari B.\n",
        "P9: no revert reaches B"
    );
    assert_eq!(
        remote_snapshot(&pair.remote, DIALECT),
        pushed,
        "P9: A pushes nothing back: no duplicate, no revert"
    );
    let conflicts = pair.root_a.join(".kalem/conflicts");
    assert!(
        !conflicts.exists() || std::fs::read_dir(&conflicts).unwrap().next().is_none(),
        "P9: no conflict copy"
    );
    let found = fs.violations();
    assert!(found.is_empty(), "P9: {}", found.join("\n"));
}

#[test]
fn p9_a_withheld_applied_recovers_as_after_a_crash_with_a_restart() {
    p9(true);
}

#[test]
fn p9_a_withheld_applied_recovers_on_the_next_round_without_a_restart() {
    p9(false);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cut {
    AfterWithheld,
    AfterASecondHeldRound,
    Unsettled,
}

struct Recovered {
    remote_changed: bool,
    converged: bool,
    receipts_at_cut: usize,
    held_scans: usize,
    y_receipt_retired: bool,
}

fn recover_from_a_cut(cut: Cut) -> Recovered {
    let pair = pair();
    let (mut a, saved_a) = open_on(
        &pair.root_a,
        pair.fs_a.clone() as Arc<dyn ProjectFs>,
        &pair.remote,
        fresh_state("devaaaaa"),
        0,
    );
    let now = drive_until_quiet(&mut [&mut a], &pair.remote, DIALECT, 0);
    let (mut b, _) = open_b(&pair.root_b, &pair.remote);
    let now = drive_until_quiet(&mut [&mut a, &mut b], &pair.remote, DIALECT, now);
    let [x, y, _] = &pair.ids;
    write(&mut b, x, "Satu dari B.\n");
    let y_path = path_of(&b, y);
    std::fs::remove_file(pair.root_b.join(&y_path)).unwrap();
    let manuscript = b.project().binder_tree().unwrap().manuscript.id;
    let folder = b
        .project_mut()
        .node_create(&manuscript, NodeKind::Folder, "Baru", None, None)
        .unwrap()
        .id;
    let scene = b
        .project_mut()
        .node_create(&folder, NodeKind::Doc, "Kiriman", None, None)
        .unwrap()
        .id;
    write(&mut b, &scene, "Kiriman dari B.\n");
    let now = drive_until_quiet(&mut [&mut b], &pair.remote, DIALECT, now);
    let pushed = remote_snapshot(&pair.remote, DIALECT);
    if cut == Cut::Unsettled {
        a.project()
            .shared()
            .settle_plants()
            .skip
            .store(true, Ordering::SeqCst);
    }
    let fs = pair.fs_a.clone();
    let trash = pair.root_a.join("trash");
    let manuscript_dir = pair.root_a.join("manuscript");
    let armed = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let hook_armed = armed.clone();
    let hook_fs = Arc::downgrade(&fs);
    fs.set_hook(Some(Arc::new(move |call: &'static str, path: &Path| {
        if call == "rename"
            && path.starts_with(&manuscript_dir)
            && hook_armed.swap(false, Ordering::SeqCst)
            && let Some(fs) = hook_fs.upgrade()
        {
            *fs.plants.unlistable.lock().unwrap() = Some(trash.clone());
        }
    })));
    let mut seen = remote_snapshot(&pair.remote, DIALECT);
    let mut at = now + 120_000;
    for _ in 0..8 {
        drive_round(&mut [&mut a], &pair.remote, DIALECT, at, &mut seen);
        at += 5_000;
        if !armed.load(Ordering::SeqCst) {
            break;
        }
    }
    assert!(!armed.load(Ordering::SeqCst), "A applied B's batch");
    fs.set_hook(None);
    let receipt_paths = |a: &Driver<Persist>| -> Vec<String> {
        a.engine()
            .state()
            .applying
            .values()
            .flat_map(|applying| applying.states.iter().map(|(path, _)| path.clone()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    };
    let receipts_before = receipt_paths(&a);
    let mut held_scans = 0;
    if cut == Cut::AfterASecondHeldRound {
        let scans = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = scans.clone();
        let root = pair.root_a.clone();
        fs.set_hook(Some(Arc::new(move |call: &'static str, path: &Path| {
            if call == "list" && path == root {
                counter.fetch_add(1, Ordering::SeqCst);
            }
        })));
        for _ in 0..12 {
            drive_round(&mut [&mut a], &pair.remote, DIALECT, at, &mut seen);
            at += 30_000;
        }
        fs.set_hook(None);
        held_scans = scans.load(Ordering::SeqCst);
    }
    let receipts_at_cut = a.engine().state().applying.len();
    let receipts_after = receipt_paths(&a);
    let (state, floor) = last_state(&saved_a);
    let cut_dir = tempfile::tempdir().unwrap();
    let root_c = cut_dir.path().join("book");
    fs.materialise_lost(&root_c);
    drop(a);
    let (mut c, _) = open_on(
        &root_c,
        Arc::new(crate::core::fs::StdFs),
        &pair.remote,
        state,
        floor,
    );
    drive_until_quiet(&mut [&mut c, &mut b], &pair.remote, DIALECT, at + 120_000);
    let after = remote_snapshot(&pair.remote, DIALECT);
    let sent: Vec<&(String, String)> = after.iter().filter(|row| !pushed.contains(row)).collect();
    let gone: Vec<&(String, String)> = pushed.iter().filter(|row| !after.contains(row)).collect();
    let a_files: BTreeSet<String> = files(&root_c).into_keys().collect();
    let b_files: BTreeSet<String> = files(&pair.root_b).into_keys().collect();
    eprintln!(
        "{cut:?}: receipts before the extra held rounds {receipts_before:?}, at the cut {receipts_after:?}; \
         y = {y_path}; held scans {held_scans}; remote rows new {sent:?}, replaced {gone:?}; \
         only on the cut device {:?}; only on B {:?}",
        a_files.difference(&b_files).collect::<Vec<_>>(),
        b_files.difference(&a_files).collect::<Vec<_>>()
    );
    Recovered {
        remote_changed: after != pushed,
        converged: files(&root_c) == files(&pair.root_b),
        receipts_at_cut,
        held_scans,
        y_receipt_retired: receipts_before.contains(&y_path) && !receipts_after.contains(&y_path),
    }
}

#[test]
fn p9_a_cut_after_a_withheld_applied_recovers_without_sending() {
    let out = recover_from_a_cut(Cut::AfterWithheld);
    assert!(out.receipts_at_cut > 0, "the receipts were kept");
    assert!(!out.remote_changed, "the reopened device sent nothing");
    assert!(out.converged, "both books end equal");
}

#[test]
fn p9_control_an_unsettled_applied_sends_from_a_cut_image() {
    let out = recover_from_a_cut(Cut::Unsettled);
    assert!(
        out.remote_changed || !out.converged,
        "the control's cut image reaches the remote or diverges"
    );
}

#[test]
fn a_h1_a_held_scan_keeps_a_received_delete_s_receipt_and_a_cut_sends_nothing() {
    let out = recover_from_a_cut(Cut::AfterASecondHeldRound);
    assert!(out.held_scans > 0, "A-H1: the engine scanned while held");
    assert!(
        !out.y_receipt_retired,
        "A-H1: a held scan must not retire the remove's receipt"
    );
    assert!(out.receipts_at_cut > 0, "the receipts were kept");
    assert!(
        !out.remote_changed,
        "A-H1: the cut device sent nothing (B's delete stands)"
    );
    assert!(out.converged, "both books end equal");
}

#[test]
fn a_held_book_with_nothing_to_send_never_reads_as_synced() {
    let pair = pair();
    let (mut a, _) = open_on(
        &pair.root_a,
        pair.fs_a.clone() as Arc<dyn ProjectFs>,
        &pair.remote,
        fresh_state("devaaaaa"),
        0,
    );
    let now = drive_until_quiet(&mut [&mut a], &pair.remote, DIALECT, 0);
    let (mut b, _) = open_b(&pair.root_b, &pair.remote);
    let now = drive_until_quiet(&mut [&mut a, &mut b], &pair.remote, DIALECT, now);
    assert!(
        !a.status().local_pending,
        "a synced book has nothing pending"
    );
    *pair.fs_a.plants.fail_sync_dir_at.lock().unwrap() = Some(pair.root_a.clone());
    drive_until_quiet(&mut [&mut a], &pair.remote, DIALECT, now + 120_000);
    let status = a.status();
    eprintln!(
        "held: local_pending {} last_settled {:?}",
        status.local_pending,
        status.last_settled.map(|at| at.unix_ms())
    );
    assert!(
        status.local_pending || status.last_settled.is_none(),
        "a held book reads as pending, never as Synced"
    );
    drop(b);
}
