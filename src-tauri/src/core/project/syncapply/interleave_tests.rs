use std::sync::{Arc, Mutex};

use kalem_sync_engine::local::{ApplyBatch, ApplyOp, Expect, LocalFail, Opaque, Outcome};
use kalem_sync_engine::model::{B3, Origin};
use kalem_sync_engine::remote::Body;

use super::test_helpers::{copy_fixture, put, scene};
use crate::core::model::NodeKind;
use crate::core::project::Project;

fn write_op(path: &str, bytes: &[u8], expect: Expect) -> ApplyOp {
    ApplyOp::Write {
        path: path.to_string(),
        bytes: Body::inline(bytes.to_vec()),
        expect,
    }
}

fn batch(ops: Vec<ApplyOp>) -> ApplyBatch {
    ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: false,
        ops,
        opaque: Opaque::new(),
    }
}

fn book() -> (tempfile::TempDir, std::path::PathBuf, Arc<Mutex<Project>>) {
    let (tmp, root) = copy_fixture("en-id");
    put(&root, "manuscript/w/w.md", &scene("w1scene01", "Writer"));
    let p = Project::open(&root).unwrap();
    (tmp, root, Arc::new(Mutex::new(p)))
}

fn save(p: &Mutex<Project>, id: &str, text: &str) {
    let mut p = p.lock().unwrap();
    let read = p.doc_read(id).unwrap();
    p.doc_write(id, text, &read.hash).unwrap();
}

#[test]
fn a_save_between_ops_lands_and_reaches_kalems_hook() {
    let (_tmp, _root, p) = book();
    let heard: Arc<Mutex<Vec<(String, Origin)>>> = Arc::default();
    {
        let (k, e) = (heard.clone(), heard.clone());
        p.lock().unwrap().disk_subscribe(
            Arc::new(move |paths| {
                k.lock()
                    .unwrap()
                    .extend(paths.iter().map(|&path| (path.to_owned(), Origin::Kalem)));
            }),
            Arc::new(move |paths| {
                e.lock()
                    .unwrap()
                    .extend(paths.iter().map(|&path| (path.to_owned(), Origin::Other)));
            }),
        );
    }
    let shared = p.lock().unwrap().shared();
    let hook_p = p.clone();
    *shared.between_ops.lock().unwrap() = Some(Arc::new(move |next| {
        if next == 1 {
            save(&hook_p, "w1scene01", "Saved between ops.\n");
        }
    }));
    let out = shared
        .sync_apply(&batch(vec![
            write_op(
                "manuscript/b/a.md",
                scene("b1scene01", "A").as_bytes(),
                Expect::Absent,
            ),
            write_op(
                "manuscript/b/b.md",
                scene("b1scene02", "B").as_bytes(),
                Expect::Absent,
            ),
        ]))
        .unwrap();
    assert!(
        out.iter().all(|o| matches!(o, Outcome::Done(_))),
        "both ops land"
    );
    let heard = heard.lock().unwrap();
    assert!(
        heard
            .iter()
            .any(|(rel, by)| rel == "manuscript/w/w.md" && *by == Origin::Kalem),
        "the save reaches Kalem's hook"
    );
    assert!(
        !heard
            .iter()
            .any(|(rel, _)| rel.starts_with("manuscript/b/")),
        "the batch's own writes stay quiet"
    );
}

#[test]
fn a_save_between_a_copy_and_its_write_makes_the_write_stale() {
    let (_tmp, root, p) = book();
    let path = "manuscript/w/w.md";
    let local = std::fs::read(root.join(path)).unwrap();
    let shared = p.lock().unwrap().shared();
    let hook_p = p.clone();
    *shared.between_ops.lock().unwrap() = Some(Arc::new(move |next| {
        if next == 1 {
            save(&hook_p, "w1scene01", "The writer's words.\n");
        }
    }));
    let out = shared
        .sync_apply(&batch(vec![
            ApplyOp::Copy {
                original: path.to_owned(),
                bytes: Body::inline(local.clone()),
                secs: 0,
                origin: kalem_sync_engine::local::CopyOrigin::LocalPreserved,
            },
            write_op(
                path,
                scene("w1scene01", "Theirs").as_bytes(),
                Expect::Is(B3::of(&local)),
            ),
        ]))
        .unwrap();
    assert!(matches!(out[1], Outcome::Stale(_)), "the replace is stale");
    let on_disk = std::fs::read_to_string(root.join(path)).unwrap();
    assert!(
        on_disk.contains("The writer's words."),
        "the writer's save stands: {on_disk}"
    );
}

#[test]
fn a_stash_cycle_runs_in_one_hold() {
    let (_tmp, root, p) = book();
    put(&root, "manuscript/s/a.md", &scene("s1scene0a", "A"));
    put(&root, "manuscript/s/b.md", &scene("s1scene0b", "B"));
    let a = std::fs::read(root.join("manuscript/s/a.md")).unwrap();
    let b = std::fs::read(root.join("manuscript/s/b.md")).unwrap();
    let shared = p.lock().unwrap().shared();
    let seen: Arc<Mutex<Vec<usize>>> = Arc::default();
    let s = seen.clone();
    *shared.between_ops.lock().unwrap() = Some(Arc::new(move |next| s.lock().unwrap().push(next)));
    let stash = ".kalem/kept/stash/s1scene0a";
    let out = shared
        .sync_apply(&batch(vec![
            ApplyOp::Rename {
                from: "manuscript/s/a.md".into(),
                to: stash.into(),
                expect: B3::of(&a),
            },
            ApplyOp::Rename {
                from: "manuscript/s/b.md".into(),
                to: "manuscript/s/a.md".into(),
                expect: B3::of(&b),
            },
            ApplyOp::Rename {
                from: stash.into(),
                to: "manuscript/s/b.md".into(),
                expect: B3::of(&a),
            },
            write_op(
                "manuscript/s/c.md",
                scene("s1scene0c", "C").as_bytes(),
                Expect::Absent,
            ),
        ]))
        .unwrap();
    assert!(
        out.iter().all(|o| matches!(o, Outcome::Done(_))),
        "the swap lands"
    );
    assert_eq!(
        *seen.lock().unwrap(),
        vec![3, 4],
        "one hold for the cycle, then one per op"
    );
}

#[test]
fn a_closed_book_takes_no_op() {
    let (_tmp, root, p) = book();
    let shared = p.lock().unwrap().shared();
    drop(p);
    let out = shared
        .sync_apply(&batch(vec![write_op(
            "manuscript/b/a.md",
            scene("b1scene01", "A").as_bytes(),
            Expect::Absent,
        )]))
        .unwrap();
    assert!(
        matches!(out.as_slice(), [Outcome::Failed(LocalFail::Locked)]),
        "every op answers Locked"
    );
    assert!(
        !root.join("manuscript/b/a.md").exists(),
        "nothing is written"
    );
}

#[test]
fn a_binder_command_mid_batch_keeps_the_received_order() {
    let (_tmp, root, p) = book();
    let folder = "manuscript/departure/_folder.yaml";
    let old = std::fs::read(root.join(folder)).unwrap();
    let received = b"id: d4p7rt2e\ntitle: Departure\norder: [e5k1m3wz, h8n2v5qa]\n".to_vec();
    let shared = p.lock().unwrap().shared();
    let hook_p = p.clone();
    *shared.between_ops.lock().unwrap() = Some(Arc::new(move |next| {
        if next == 1 {
            let mut p = hook_p.lock().unwrap();
            p.node_create("d4p7rt2e", NodeKind::Doc, "Added", None, None)
                .unwrap();
        }
    }));
    let out = shared
        .sync_apply(&batch(vec![
            write_op(folder, &received, Expect::Is(B3::of(&old))),
            write_op(
                "manuscript/b/a.md",
                scene("b1scene01", "A").as_bytes(),
                Expect::Absent,
            ),
        ]))
        .unwrap();
    assert!(
        out.iter().all(|o| matches!(o, Outcome::Done(_))),
        "both ops land"
    );
    let now = std::fs::read_to_string(root.join(folder)).unwrap();
    let order = now
        .lines()
        .find(|line| line.starts_with("order:"))
        .unwrap_or_default();
    assert!(
        order.starts_with("order: [e5k1m3wz, h8n2v5qa"),
        "the received order stands, the new scene after it: {order}"
    );
}

fn temp_files(root: &std::path::Path) -> Vec<String> {
    super::test_helpers::files_under(root)
        .into_iter()
        .filter(|f| f.ends_with(".kalem-tmp"))
        .collect()
}

fn fault_book() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    Project,
    Arc<crate::core::fs::fault::FaultFs>,
) {
    let (tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(crate::core::fs::fault::FaultFs::default());
    let p = Project::open_env_seeded(
        fs.clone(),
        &root,
        &|_| None,
        false,
        Opaque::new(),
        Default::default(),
    )
    .unwrap();
    (tmp, root, p, fs)
}

const LARGE: usize = 2 * 1024 * 1024;

#[test]
fn a_large_write_that_fails_leaves_no_temp_file_or_folder() {
    use std::sync::atomic::Ordering;
    for (name, arm) in [("the temp write", 0usize), ("the rename", 1usize)] {
        let (_tmp, root, p, fs) = fault_book();
        match arm {
            0 => fs.fail_writes.store(1, Ordering::SeqCst),
            _ => fs.fail_renames.store(100, Ordering::SeqCst),
        }
        let out = p
            .shared()
            .sync_apply(&batch(vec![write_op(
                "research/new/big.bin",
                &vec![5u8; LARGE],
                Expect::Absent,
            )]))
            .unwrap();
        assert!(
            matches!(out.as_slice(), [Outcome::Failed(LocalFail::Locked)]),
            "{name}: the op fails"
        );
        assert!(temp_files(&root).is_empty(), "{name}: no temp file is left");
        assert!(
            !root.join("research/new").exists(),
            "{name}: the folder the op made is gone"
        );
    }
}

#[test]
fn a_large_write_whose_folder_fsync_fails_still_landed() {
    use std::sync::atomic::Ordering;
    let (_tmp, root, p, fs) = fault_book();
    fs.fail_sync_dirs.store(1, Ordering::SeqCst);
    let bytes = vec![6u8; LARGE];
    let out = p
        .shared()
        .sync_apply(&batch(vec![write_op(
            "research/big.bin",
            &bytes,
            Expect::Absent,
        )]))
        .unwrap();
    assert!(
        matches!(out.as_slice(), [Outcome::Done(Some(h))] if *h == B3::of(&bytes)),
        "the op is done with its hash"
    );
    assert_eq!(std::fs::read(root.join("research/big.bin")).unwrap(), bytes);
    assert!(temp_files(&root).is_empty(), "no temp file is left");
}

#[test]
fn a_large_target_changed_between_the_holds_is_stale() {
    struct ChangeFs {
        inner: crate::core::fs::StdFs,
        target: std::path::PathBuf,
        armed: std::sync::atomic::AtomicBool,
        reads_after: std::sync::atomic::AtomicUsize,
    }
    impl crate::core::fs::ProjectFs for ChangeFs {
        fn read(&self, path: &std::path::Path) -> std::io::Result<Vec<u8>> {
            if path == self.target && !self.armed.load(std::sync::atomic::Ordering::SeqCst) {
                self.reads_after
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            self.inner.read(path)
        }
        fn write_synced(&self, path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
            let out = self.inner.write_synced(path, data);
            if path.to_string_lossy().ends_with(".kalem-tmp")
                && self.armed.swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                std::fs::write(&self.target, vec![9u8; LARGE + 1]).unwrap();
            }
            out
        }
        fn rename_once(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
            self.inner.rename_once(from, to)
        }
        fn sync_dir(&self, dir: &std::path::Path) -> std::io::Result<()> {
            self.inner.sync_dir(dir)
        }
        fn create_dir_all(&self, path: &std::path::Path) -> std::io::Result<()> {
            self.inner.create_dir_all(path)
        }
        fn append(&self, path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
            self.inner.append(path, data)
        }
        fn list(&self, dir: &std::path::Path) -> std::io::Result<Vec<crate::core::fs::Entry>> {
            self.inner.list(dir)
        }
        fn remove_file(&self, path: &std::path::Path) -> std::io::Result<()> {
            self.inner.remove_file(path)
        }
        fn remove_dir(&self, path: &std::path::Path) -> std::io::Result<()> {
            self.inner.remove_dir(path)
        }
        fn stat(&self, path: &std::path::Path) -> std::io::Result<Option<crate::core::fs::Entry>> {
            self.inner.stat(path)
        }
        fn is_link(&self, path: &std::path::Path) -> std::io::Result<bool> {
            self.inner.is_link(path)
        }
        fn remove_link(&self, path: &std::path::Path) -> std::io::Result<()> {
            self.inner.remove_link(path)
        }
        fn watch(
            &self,
            root: &std::path::Path,
            on_change: crate::core::fs::WatchFn,
        ) -> std::io::Result<crate::core::fs::WatchGuard> {
            self.inner.watch(root, on_change)
        }
    }
    let (_tmp, root) = copy_fixture("en-id");
    let old = vec![1u8; LARGE];
    super::test_helpers::put_bytes(&root, "research/big.bin", &old);
    let fs = Arc::new(ChangeFs {
        inner: crate::core::fs::StdFs,
        target: root.join("research/big.bin"),
        armed: std::sync::atomic::AtomicBool::new(true),
        reads_after: Default::default(),
    });
    let p = Project::open_env_seeded(
        fs.clone(),
        &root,
        &|_| None,
        false,
        Opaque::new(),
        Default::default(),
    )
    .unwrap();
    let out = p
        .shared()
        .sync_apply(&batch(vec![write_op(
            "research/big.bin",
            &vec![2u8; LARGE],
            Expect::Is(B3::of(&old)),
        )]))
        .unwrap();
    assert!(
        matches!(out.as_slice(), [Outcome::Stale(None)]),
        "the op is stale, with no hash for a large target"
    );
    assert_eq!(
        fs.reads_after.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "hold B never reads the large target under the lock"
    );
    assert_eq!(
        std::fs::read(root.join("research/big.bin")).unwrap(),
        vec![9u8; LARGE + 1],
        "the other program's bytes stand"
    );
    assert!(temp_files(&root).is_empty(), "no temp file is left");
}

fn capture(p: &Mutex<Project>) -> Arc<Mutex<Vec<crate::core::watch::CoreEvent>>> {
    let seen: Arc<Mutex<Vec<crate::core::watch::CoreEvent>>> = Arc::default();
    let s = seen.clone();
    p.lock()
        .unwrap()
        .set_sink(Arc::new(move |e| s.lock().unwrap().push(e)));
    seen
}

fn sent_removed(seen: &Mutex<Vec<crate::core::watch::CoreEvent>>, id: &str) -> bool {
    use crate::core::model::ExternalChange;
    use crate::core::watch::CoreEvent;
    seen.lock().unwrap().iter().any(
        |e| matches!(e, CoreEvent::External(ExternalChange::DocRemoved { id: got }) if got == id),
    )
}

fn sent_modified(seen: &Mutex<Vec<crate::core::watch::CoreEvent>>, id: &str) -> bool {
    use crate::core::model::ExternalChange;
    use crate::core::watch::CoreEvent;
    seen.lock().unwrap().iter().any(|e| {
        matches!(e, CoreEvent::External(ExternalChange::DocModified { id: got, .. }) if got == id)
    })
}

#[test]
fn an_id_changing_write_is_announced_after_a_binder_command_rescanned() {
    let (_tmp, root, p) = book();
    let path = "manuscript/w/w.md";
    let local = std::fs::read(root.join(path)).unwrap();
    let seen = capture(&p);
    let shared = p.lock().unwrap().shared();
    let hook_p = p.clone();
    *shared.between_ops.lock().unwrap() = Some(Arc::new(move |next| {
        if next == 1 {
            let mut p = hook_p.lock().unwrap();
            p.node_create("d4p7rt2e", NodeKind::Doc, "Added", None, None)
                .unwrap();
        }
    }));
    let out = shared
        .sync_apply(&batch(vec![
            write_op(
                path,
                scene("w9scene99", "Theirs").as_bytes(),
                Expect::Is(B3::of(&local)),
            ),
            write_op(
                "manuscript/b/a.md",
                scene("b1scene01", "A").as_bytes(),
                Expect::Absent,
            ),
        ]))
        .unwrap();
    assert!(
        out.iter().all(|o| matches!(o, Outcome::Done(_))),
        "both ops land"
    );
    assert!(
        sent_removed(&seen, "w1scene01"),
        "the replaced doc is announced removed"
    );
}

#[test]
fn a_doc_the_batch_wrote_and_the_writer_moved_is_announced_modified() {
    let (_tmp, root, p) = book();
    let path = "manuscript/w/w.md";
    let local = std::fs::read(root.join(path)).unwrap();
    let seen = capture(&p);
    let shared = p.lock().unwrap().shared();
    let hook_p = p.clone();
    *shared.between_ops.lock().unwrap() = Some(Arc::new(move |next| {
        if next == 1 {
            hook_p
                .lock()
                .unwrap()
                .node_move("w1scene01", "d4p7rt2e", 0)
                .unwrap();
        }
    }));
    let out = shared
        .sync_apply(&batch(vec![
            write_op(
                path,
                scene("w1scene01", "Rewritten").as_bytes(),
                Expect::Is(B3::of(&local)),
            ),
            write_op(
                "manuscript/b/a.md",
                scene("b1scene01", "A").as_bytes(),
                Expect::Absent,
            ),
        ]))
        .unwrap();
    assert!(
        out.iter().all(|o| matches!(o, Outcome::Done(_))),
        "both ops land"
    );
    assert!(
        sent_modified(&seen, "w1scene01"),
        "the moved doc's new bytes are announced"
    );
}

#[test]
fn a_folder_command_mid_batch_reads_the_moved_folder_file() {
    let (_tmp, root, p) = book();
    let from = "manuscript/departure/_folder.yaml";
    let bytes = std::fs::read(root.join(from)).unwrap();
    let shared = p.lock().unwrap().shared();
    let hook_p = p.clone();
    *shared.between_ops.lock().unwrap() = Some(Arc::new(move |next| {
        if next == 1 {
            let patch: crate::core::model::MetaPatch =
                serde_json::from_value(serde_json::json!({ "synopsis": "Moved." })).unwrap();
            let _ = hook_p.lock().unwrap().doc_set_meta("d4p7rt2e", &patch);
        }
    }));
    let out = shared
        .sync_apply(&batch(vec![
            ApplyOp::Rename {
                from: from.into(),
                to: "manuscript/moved/_folder.yaml".into(),
                expect: B3::of(&bytes),
            },
            write_op(
                "manuscript/b/a.md",
                scene("b1scene01", "A").as_bytes(),
                Expect::Absent,
            ),
        ]))
        .unwrap();
    assert!(
        out.iter().all(|o| matches!(o, Outcome::Done(_))),
        "both ops land"
    );
    let holders: Vec<String> = super::test_helpers::files_under(&root)
        .into_iter()
        .filter(|f| f.ends_with("_folder.yaml"))
        .filter(|f| {
            std::fs::read_to_string(root.join(f))
                .unwrap_or_default()
                .lines()
                .any(|l| l == "id: d4p7rt2e")
        })
        .collect();
    assert_eq!(
        holders,
        vec!["manuscript/moved/_folder.yaml".to_string()],
        "one folder file holds the folder's id"
    );
}

fn swap_book() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    Arc<Mutex<Project>>,
    [Vec<u8>; 3],
) {
    let (tmp, root, p) = {
        let (tmp, root) = copy_fixture("en-id");
        for (name, id) in [("a", "s1scene0a"), ("b", "s1scene0b"), ("c", "s1scene0c")] {
            put(&root, &format!("manuscript/s/{name}.md"), &scene(id, name));
        }
        let p = Project::open(&root).unwrap();
        (tmp, root, Arc::new(Mutex::new(p)))
    };
    let read = |n: &str| std::fs::read(root.join(format!("manuscript/s/{n}.md"))).unwrap();
    let bytes = [read("a"), read("b"), read("c")];
    (tmp, root, p, bytes)
}

fn rename(from: &str, to: &str, expect: &[u8]) -> ApplyOp {
    ApplyOp::Rename {
        from: from.into(),
        to: to.into(),
        expect: B3::of(expect),
    }
}

fn holds(shared: &crate::core::project::Shared) -> Arc<Mutex<Vec<usize>>> {
    let seen: Arc<Mutex<Vec<usize>>> = Arc::default();
    let s = seen.clone();
    *shared.between_ops.lock().unwrap() = Some(Arc::new(move |next| s.lock().unwrap().push(next)));
    seen
}

#[test]
fn a_cycle_nested_after_a_failed_stash_in_still_runs_in_one_hold() {
    let (_tmp, _root, p, [a, b, c]) = swap_book();
    let shared = p.lock().unwrap().shared();
    let seen = holds(&shared);
    let (s1, s2) = (".kalem/kept/stash/s1scene0a", ".kalem/kept/stash/s1scene0b");
    let out = shared
        .sync_apply(&batch(vec![
            rename("manuscript/s/a.md", s1, b"not these bytes"),
            rename("manuscript/s/b.md", s2, &b),
            rename("manuscript/s/c.md", "manuscript/s/b.md", &c),
            rename(s2, "manuscript/s/c.md", &b),
            rename(s1, "manuscript/s/a.md", &a),
        ]))
        .unwrap();
    assert!(
        out[1..4].iter().all(|o| matches!(o, Outcome::Done(_))),
        "the inner swap lands"
    );
    assert_eq!(
        *seen.lock().unwrap(),
        vec![1, 4, 5],
        "the failed stash-in, the inner cycle, the last op"
    );
}

#[test]
fn a_failed_stash_in_with_another_outstanding_keeps_the_hold() {
    let (_tmp, _root, p, [a, b, _c]) = swap_book();
    let shared = p.lock().unwrap().shared();
    let seen = holds(&shared);
    let (s1, s2) = (".kalem/kept/stash/s1scene0a", ".kalem/kept/stash/s1scene0b");
    let out = shared
        .sync_apply(&batch(vec![
            rename("manuscript/s/a.md", s1, &a),
            rename("manuscript/s/b.md", s2, b"not these bytes"),
            rename(s2, "manuscript/s/d.md", &b),
            rename(s1, "manuscript/s/a.md", &a),
            write_op(
                "manuscript/s/e.md",
                scene("s1scene0e", "E").as_bytes(),
                Expect::Absent,
            ),
        ]))
        .unwrap();
    assert!(
        matches!(out[0], Outcome::Done(_)) && matches!(out[3], Outcome::Done(_)),
        "the outer stash goes out and comes back"
    );
    assert!(
        !matches!(out[1], Outcome::Done(_)),
        "the inner stash-in fails"
    );
    assert_eq!(
        *seen.lock().unwrap(),
        vec![4, 5],
        "one hold for the cycle, then the write"
    );
}

#[test]
fn a_move_during_the_scan_never_tears_the_view() {
    let (_tmp, _root, p) = book();
    let shared = p.lock().unwrap().shared();
    let mover_p = p.clone();
    let mover: Arc<Mutex<Option<std::thread::JoinHandle<()>>>> = Arc::default();
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (slot, flag) = (mover.clone(), done.clone());
    *shared.between_listings.lock().unwrap() = Some(Arc::new(move |dir: &str| {
        let mut slot = slot.lock().unwrap();
        if slot.is_some() || !matches!(dir, "manuscript/w" | "manuscript/departure") {
            return;
        }
        let (p, landed) = (mover_p.clone(), flag.clone());
        *slot = Some(std::thread::spawn(move || {
            p.lock()
                .unwrap()
                .node_move("w1scene01", "d4p7rt2e", 0)
                .unwrap();
            landed.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        let until = std::time::Instant::now() + std::time::Duration::from_millis(300);
        while !flag.load(std::sync::atomic::Ordering::SeqCst) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }));
    let view = shared.sync_scan(&kalem_sync_engine::local::Scope::All, &Opaque::new());
    mover.lock().unwrap().take().unwrap().join().unwrap();
    assert!(
        done.load(std::sync::atomic::Ordering::SeqCst),
        "the move ran"
    );
    let at = ["manuscript/w/w.md", "manuscript/departure/w.md"]
        .iter()
        .filter(|path| view.files.contains_key(**path))
        .count();
    assert!(view.complete, "the view is complete");
    assert_eq!(at, 1, "the scene shows at exactly one path");
}

#[test]
fn a_large_absent_write_never_replaces_a_small_target_made_in_the_gap() {
    assert_raced_large_write(
        b"external writer text",
        Some(B3::of(b"external writer text")),
        false,
    );
}

#[test]
fn a_large_absent_write_never_replaces_a_large_target_made_in_the_gap() {
    assert_raced_large_write(&vec![7; LARGE], None, false);
}

#[cfg(not(target_os = "android"))]
#[test]
fn a_large_absent_write_on_a_disk_without_no_replace_rechecks_the_target() {
    let theirs = b"external writer text";
    assert_raced_large_write(theirs, Some(B3::of(theirs)), true);
    assert_raced_large_write(&vec![7; LARGE], None, true);
}

fn assert_raced_large_write(theirs: &[u8], hash: Option<B3>, unsupported: bool) {
    use std::sync::atomic::Ordering;

    let (_tmp, root, p, fs) = fault_book();
    let path = "research/new/big.bin";
    let target = root.join(path);
    fs.no_replace_unsupported
        .store(unsupported, Ordering::SeqCst);
    *fs.race_before_rename.lock().unwrap() = Some((target.clone(), theirs.to_vec(), 0));

    let out = p
        .shared()
        .sync_apply(&batch(vec![write_op(
            path,
            &vec![5; LARGE],
            Expect::Absent,
        )]))
        .unwrap();
    assert!(
        matches!(out.as_slice(), [Outcome::Stale(found)] if *found == hash),
        "expected Stale with hash={}, done={}",
        hash.is_some(),
        matches!(out.as_slice(), [Outcome::Done(_)])
    );
    assert_eq!(std::fs::read(&target).unwrap(), theirs);
    assert!(target.parent().unwrap().is_dir());
    assert!(temp_files(&root).is_empty());
}

#[test]
fn a_large_base_write_rechecks_the_target_after_its_temp_file_is_down() {
    let (_tmp, root, p, fs) = fault_book();
    let path = "research/large-base-race.bin";
    let base = b"small base text";
    let theirs = b"external writer after large temp write";
    super::test_helpers::put_bytes(&root, path, base);
    let target = root.join(path);
    *fs.race_after_tmp_write.lock().unwrap() = Some((target.clone(), theirs.to_vec()));

    let out = p
        .shared()
        .sync_apply(&batch(vec![write_op(
            path,
            &vec![5; LARGE],
            Expect::Is(B3::of(base)),
        )]))
        .unwrap();
    assert!(
        matches!(out.as_slice(), [Outcome::Stale(Some(h))] if *h == B3::of(theirs)),
        "expected Stale with rival hash, done={}",
        matches!(out.as_slice(), [Outcome::Done(_)])
    );
    assert_eq!(std::fs::read(&target).unwrap(), theirs);
    assert!(fs.race_after_tmp_write.lock().unwrap().is_none());
    assert!(temp_files(&root).is_empty());
}

#[test]
fn a_large_busy_rename_rechecks_before_it_tries_again() {
    use std::sync::atomic::Ordering;

    for (name, base, theirs, expected_hash) in [
        (
            "small target",
            b"small base text".to_vec(),
            b"external writer during large busy retry".to_vec(),
            Some(B3::of(b"external writer during large busy retry")),
        ),
        ("large target", vec![1u8; LARGE], vec![9u8; LARGE + 1], None),
    ] {
        let (_tmp, root, p, fs) = fault_book();
        let path = "research/large-busy-race.bin";
        super::test_helpers::put_bytes(&root, path, &base);
        let target = root.join(path);
        fs.fail_renames.store(1, Ordering::SeqCst);
        *fs.race_before_rename.lock().unwrap() = Some((target.clone(), theirs.clone(), 0));

        let out = p
            .shared()
            .sync_apply(&batch(vec![write_op(
                path,
                &vec![5; LARGE],
                Expect::Is(B3::of(&base)),
            )]))
            .unwrap();
        assert!(
            matches!(out.as_slice(), [Outcome::Stale(found)] if *found == expected_hash),
            "{name}: expected Stale(has_hash={}), done={}",
            expected_hash.is_some(),
            matches!(out.as_slice(), [Outcome::Done(_)])
        );
        assert_eq!(std::fs::read(&target).unwrap(), theirs, "{name}");
        assert_eq!(
            fs.renames(),
            1,
            "{name}: second attempt is skipped after failed guard"
        );
        assert!(fs.race_before_rename.lock().unwrap().is_none(), "{name}");
        assert!(temp_files(&root).is_empty(), "{name}");
    }
}

#[test]
fn a_large_target_is_guarded_by_its_stat_not_a_second_read() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountTargetFs {
        inner: crate::core::fs::StdFs,
        target: std::path::PathBuf,
        reads: AtomicUsize,
        race_after_tmp: Mutex<Option<Vec<u8>>>,
    }
    impl crate::core::fs::ProjectFs for CountTargetFs {
        fn read(&self, path: &std::path::Path) -> std::io::Result<Vec<u8>> {
            if path == self.target {
                self.reads.fetch_add(1, Ordering::SeqCst);
            }
            self.inner.read(path)
        }
        fn read_max(&self, path: &std::path::Path, max: u64) -> std::io::Result<Vec<u8>> {
            if path == self.target {
                self.reads.fetch_add(1, Ordering::SeqCst);
            }
            self.inner.read_max(path, max)
        }
        fn write_synced(&self, path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
            self.inner.write_synced(path, data)?;
            if path.to_string_lossy().ends_with(".kalem-tmp")
                && let Some(bytes) = self.race_after_tmp.lock().unwrap().take()
            {
                std::fs::write(&self.target, bytes)?;
            }
            Ok(())
        }
        fn rename_once(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
            self.inner.rename_once(from, to)
        }
        fn sync_dir(&self, dir: &std::path::Path) -> std::io::Result<()> {
            self.inner.sync_dir(dir)
        }
        fn create_dir_all(&self, path: &std::path::Path) -> std::io::Result<()> {
            self.inner.create_dir_all(path)
        }
        fn append(&self, path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
            self.inner.append(path, data)
        }
        fn list(&self, dir: &std::path::Path) -> std::io::Result<Vec<crate::core::fs::Entry>> {
            self.inner.list(dir)
        }
        fn remove_file(&self, path: &std::path::Path) -> std::io::Result<()> {
            self.inner.remove_file(path)
        }
        fn remove_dir(&self, path: &std::path::Path) -> std::io::Result<()> {
            self.inner.remove_dir(path)
        }
        fn stat(&self, path: &std::path::Path) -> std::io::Result<Option<crate::core::fs::Entry>> {
            self.inner.stat(path)
        }
        fn is_link(&self, path: &std::path::Path) -> std::io::Result<bool> {
            self.inner.is_link(path)
        }
        fn remove_link(&self, path: &std::path::Path) -> std::io::Result<()> {
            self.inner.remove_link(path)
        }
        fn watch(
            &self,
            root: &std::path::Path,
            on_change: crate::core::fs::WatchFn,
        ) -> std::io::Result<crate::core::fs::WatchGuard> {
            self.inner.watch(root, on_change)
        }
    }

    for (raced, expected_stale) in [(false, false), (true, true)] {
        let (_tmp, root) = copy_fixture("en-id");
        let path = "research/large-target.bin";
        let old = vec![1u8; LARGE];
        let theirs = vec![9u8; LARGE + 1];
        let ours = b"small replacement";
        super::test_helpers::put_bytes(&root, path, &old);
        let target = root.join(path);
        let fs = Arc::new(CountTargetFs {
            inner: crate::core::fs::StdFs,
            target: target.clone(),
            reads: AtomicUsize::new(0),
            race_after_tmp: Mutex::new(raced.then(|| theirs.clone())),
        });
        let p = Project::open_env_seeded(
            fs.clone(),
            &root,
            &|_| None,
            false,
            Opaque::new(),
            Default::default(),
        )
        .unwrap();
        fs.reads.store(0, Ordering::SeqCst);

        let out = p
            .shared()
            .sync_apply(&batch(vec![write_op(path, ours, Expect::Is(B3::of(&old)))]))
            .unwrap();
        assert_eq!(
            fs.reads.load(Ordering::SeqCst),
            1,
            "raced={raced}: only the early probe reads the large target"
        );
        if expected_stale {
            assert!(
                matches!(out.as_slice(), [Outcome::Stale(None)]),
                "raced={raced}: expected Stale(None), done={}",
                matches!(out.as_slice(), [Outcome::Done(_)])
            );
            assert_eq!(std::fs::read(&target).unwrap(), theirs);
            assert!(temp_files(&root).is_empty());
        } else {
            assert!(
                matches!(out.as_slice(), [Outcome::Done(Some(h))] if *h == B3::of(ours)),
                "raced={raced}: expected Done, stale={}",
                matches!(out.as_slice(), [Outcome::Stale(_)])
            );
            assert_eq!(std::fs::read(&target).unwrap(), ours);
        }
    }
}

#[test]
fn l3_origin_receive_only_leaves_generation_unknown() {
    let (_tmp, _root, p) = book();
    let p = p.lock().unwrap();
    let shared = p.shared();
    let receive = |path: &str| {
        use std::sync::atomic::Ordering::SeqCst;

        let (before, changes) = {
            let inner = shared.inner();
            (inner.disk.local_origin, inner.disk.changes.load(SeqCst))
        };
        let out = shared
            .sync_apply(&batch(vec![write_op(path, b"downloaded", Expect::Absent)]))
            .unwrap();
        assert!(matches!(out.as_slice(), [Outcome::Done(_)]));
        let inner = shared.inner();
        assert_eq!(inner.disk.local_origin, before);
        assert!(inner.disk.changes.load(SeqCst) > changes);
        before.number()
    };
    assert_eq!(receive("research/new.txt"), None);
    let read = p.doc_read("w1scene01").unwrap();
    p.apply_body("w1scene01", &read.hash, "Edited locally.\n", None)
        .unwrap();
    assert_eq!(receive("research/other.txt"), Some(1));
}

#[test]
fn l3_origin_mixed_receive_and_edit_advances_once() {
    let (_tmp, _root, p) = book();
    let shared = p.lock().unwrap().shared();
    let before = shared.inner().disk.local_origin.number().unwrap_or(0);
    let edit = p.clone();
    *shared.between_ops.lock().unwrap() = Some(Arc::new(move |next| {
        if next == 1 {
            save(&edit, "w1scene01", "Saved between receives.\n");
        }
    }));
    let out = shared
        .sync_apply(&batch(vec![
            write_op("research/a.txt", b"A", Expect::Absent),
            write_op("research/b.txt", b"B", Expect::Absent),
        ]))
        .unwrap();
    assert!(out.iter().all(|o| matches!(o, Outcome::Done(_))));
    assert_eq!(shared.inner().disk.local_origin.number(), Some(before + 1));
}

#[test]
fn l3_origin_local_apply_advances() {
    let (_tmp, _root, p) = book();
    let p = p.lock().unwrap();
    let before = p.shared().inner().disk.local_origin.number().unwrap_or(0);
    let read = p.doc_read("w1scene01").unwrap();
    let applied = p
        .apply_body(
            "w1scene01",
            &read.hash,
            "Applied locally.\n",
            Some(("ai", "Apply")),
        )
        .unwrap();
    assert!(applied.change.is_some());
    assert_eq!(
        p.shared().inner().disk.local_origin.number(),
        Some(before + 1)
    );
}

#[test]
fn l3_origin_after_reopen_is_unknown() {
    let (_tmp, root, p) = book();
    save(&p, "w1scene01", "Edited before reopening.\n");
    let p = Project::open(&root).unwrap();
    assert_eq!(p.shared().inner().disk.local_origin.number(), None);
}
