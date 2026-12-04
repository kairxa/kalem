use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use kalem_sync_engine::local::{
    ApplyBatch, ApplyOp, Expect, Local, LocalError, LocalOp, LocalReply, LocalView, Outcome,
    ReadFile, Scope, TombProof,
};
use kalem_sync_engine::model::{B3, Key};
use kalem_sync_engine::paths::never_sync;
use kalem_sync_engine::remote::Body;

use super::FolderLocal;
use crate::core::fs::ProjectFs;
use crate::core::model::{BinderTree, NodeKind};
use crate::core::project::Project;
use crate::core::volatile_fs::{Hash, Value, VolatileFs};

fn hash(b3: B3) -> Hash {
    *b3.as_bytes()
}

struct Door {
    local: FolderLocal,
    fs: Arc<VolatileFs>,
}

impl Door {
    fn new(project: &Project, fs: &Arc<VolatileFs>) -> Self {
        Self {
            local: FolderLocal::new(project.shared()),
            fs: fs.clone(),
        }
    }

    fn exec(&mut self, op: &LocalOp) -> Result<LocalReply, LocalError> {
        let from = self.fs.tick();
        let reply = self.local.exec(op);
        let to = self.fs.tick();
        if let Ok(reply) = &reply {
            record(&self.fs, op, reply, from, to);
        }
        reply
    }

    fn scan(&mut self) -> LocalView {
        match self.exec(&LocalOp::Scan {
            scope: Scope::All,
            opaque: BTreeMap::new(),
        }) {
            Ok(LocalReply::Scanned(view)) => view,
            _ => panic!("a scan answers a view"),
        }
    }

    fn round(&mut self) -> LocalView {
        self.round_reads().0
    }

    fn round_reads(&mut self) -> (LocalView, Vec<ReadFile>) {
        let view = self.scan();
        let paths = view.files.keys().cloned().collect();
        let reads = self.read(paths);
        (view, reads)
    }

    fn read(&mut self, paths: Vec<String>) -> Vec<ReadFile> {
        match self.exec(&LocalOp::Read(paths)) {
            Ok(LocalReply::Read(files)) => files,
            _ => panic!("a read answers reads"),
        }
    }
}

#[track_caller]
fn assert_handed(view: &LocalView, reads: &[ReadFile], path: &str, bytes: &[u8], pin: &str) {
    assert!(
        view.complete,
        "{pin}: a healthy door answers a complete view"
    );
    let want = B3::of(bytes);
    assert!(
        view.files.get(path).and_then(|entry| entry.blake3) == Some(want),
        "{pin}: the view hands on {path} with its hash"
    );
    let read = reads
        .iter()
        .find(|file| file.path == path)
        .and_then(|file| file.bytes.as_ref())
        .map(|body| body.bytes().to_vec());
    assert_eq!(
        read.as_deref(),
        Some(bytes),
        "{pin}: the read hands on {path}'s bytes"
    );
}

#[track_caller]
fn assert_handed_absent(view: &LocalView, path: &str, pin: &str) {
    assert!(
        view.complete,
        "{pin}: a healthy door answers a complete view"
    );
    assert!(
        !view.files.contains_key(path),
        "{pin}: the view hands on {path}'s absence"
    );
}

fn record(fs: &VolatileFs, op: &LocalOp, reply: &LocalReply, from: u64, to: u64) {
    let fact = |path: &str, value: Value, label: &str| fs.fact(path, value, from, to, label);
    match reply {
        LocalReply::Scanned(view) => {
            for (path, entry) in &view.files {
                if let Some(b3) = entry.blake3 {
                    fact(path, Value::File(hash(b3)), "Scanned");
                }
            }
            if view.complete {
                for path in fs.known_paths() {
                    if !never_sync(&path) && !view.files.contains_key(&path) {
                        fact(&path, Value::Absent, "Scanned (complete)");
                    }
                }
            }
        }
        LocalReply::Read(files) => {
            for file in files {
                if let Some(body) = &file.bytes {
                    fact(&file.path, Value::File(hash(B3::of(body.bytes()))), "Read");
                }
            }
        }
        LocalReply::Applied(outcomes) => {
            let LocalOp::Apply(batch) = op else {
                return;
            };
            for (op, outcome) in batch.ops.iter().zip(outcomes) {
                let Outcome::Done(left) = outcome else {
                    continue;
                };
                let value = left.map_or(Value::Absent, |b3| Value::File(hash(b3)));
                match op {
                    ApplyOp::Write { path, .. } => fact(path, value, "Applied write"),
                    ApplyOp::Rename { from, to, .. } => {
                        fact(to, value, "Applied rename (target)");
                        fact(from, Value::Absent, "Applied rename (source)");
                    }
                    ApplyOp::Remove { path, .. } => fact(path, Value::Absent, "Applied remove"),
                    ApplyOp::Copy { .. } => {}
                }
            }
        }
        _ => {}
    }
}

#[track_caller]
fn assert_clean(fs: &VolatileFs, pin: &str) {
    let found = fs.violations();
    assert!(
        found.is_empty(),
        "{pin}: the oracle found:\n{}",
        found.join("\n")
    );
    fs.mirror_ok().unwrap();
}

#[track_caller]
fn assert_caught(fs: &VolatileFs, pin: &str, needle: &str) {
    let found = fs.violations();
    assert!(
        found.iter().any(|message| message.contains(needle)),
        "{pin}: the control should be caught ({needle}), the oracle found:\n{}",
        found.join("\n")
    );
}

struct Book {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    folder: String,
    scene: String,
}

fn node_path(tree: &BinderTree, id: &str) -> String {
    fn find(node: &crate::core::model::BinderNode, id: &str) -> Option<String> {
        if node.id == id {
            return Some(node.path.clone());
        }
        node.children.iter().find_map(|child| find(child, id))
    }
    find(&tree.manuscript, id).expect("the node is in the manuscript")
}

fn book() -> Book {
    book_with(|_| {})
}

fn book_with(extra: impl FnOnce(&Path)) -> Book {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let mut project = Project::create(&root, "Pins").unwrap();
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
    project
        .doc_write(&scene, "Hujan turun.\n", &read.hash)
        .unwrap();
    drop(project);
    extra(&root);
    Book {
        _tmp: tmp,
        root,
        folder,
        scene,
    }
}

fn open(root: &Path, fs: &Arc<VolatileFs>) -> Project {
    let fs: Arc<dyn ProjectFs> = fs.clone();
    Project::open_with(fs, root).unwrap()
}

fn movable_clock(project: &mut Project) -> Arc<AtomicI64> {
    let now = Arc::new(AtomicI64::new(1_800_000_000));
    let clock = now.clone();
    project.set_clock(Arc::new(move || {
        chrono::DateTime::from_timestamp(clock.load(Ordering::Relaxed), 0)
            .unwrap()
            .fixed_offset()
    }));
    now
}

fn write(project: &mut Project, id: &str, body: &str) {
    let read = project.doc_read(id).unwrap();
    project.doc_write(id, body, &read.hash).unwrap();
}

#[test]
fn harness_a_durable_save_then_a_door_is_clean() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let mut project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    write(&mut project, &book.scene, "Hujan reda.\n");
    door.round();
    assert_clean(&fs, "a save");
}

#[test]
fn p1_a_folder_renamed_to_its_title_is_durable_before_a_door_hands_it_on() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let mut project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    project.node_rename(&book.folder, "Bab Satu").unwrap();
    project.node_rename_file(&book.folder).unwrap();
    let moved = node_path(&project.binder_tree().unwrap(), &book.scene);
    assert!(moved.contains("Bab Satu"), "the folder moved: {moved}");
    let bytes = std::fs::read(book.root.join(&moved)).unwrap();
    let (view, reads) = door.round_reads();
    assert_handed(&view, &reads, &moved, &bytes, "P1");
    assert_handed_absent(&view, &moved.replace("Bab Satu", "Bab"), "P1");
    assert_clean(&fs, "P1");
}

#[test]
fn p2_a_new_stats_csv_is_durable_before_a_door_hands_it_on() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let mut project = open(&book.root, &fs);
    let now = movable_clock(&mut project);
    project.set_device("pins");
    let mut door = Door::new(&project, &fs);
    door.round();
    write(&mut project, &book.scene, "Satu kata.\n");
    now.fetch_add(60, Ordering::Relaxed);
    write(&mut project, &book.scene, "Dua kata lagi.\n");
    let csv = crate::core::stats::csv_path("pins");
    let bytes = std::fs::read(book.root.join(&csv)).expect("the stats row landed");
    let (view, reads) = door.round_reads();
    assert_handed(&view, &reads, &csv, &bytes, "P2");
    assert_clean(&fs, "P2");
}

#[test]
fn p2_a_stats_rotation_is_durable_before_a_door_hands_it_on() {
    let csv = crate::core::stats::csv_path("pins");
    let book = book_with(|root| {
        let path = root.join(&csv);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut full = String::from(crate::core::stats::CSV_HEADER);
        while (full.len() as u64) < crate::core::stats::CSV_ROTATE {
            full.push_str("2026-11-27T10:00:00+07:00,pins,x,1,1\n");
        }
        std::fs::write(path, full).unwrap();
    });
    let fs = Arc::new(VolatileFs::new(&book.root));
    let mut project = open(&book.root, &fs);
    let now = movable_clock(&mut project);
    project.set_device("pins");
    let mut door = Door::new(&project, &fs);
    door.round();
    write(&mut project, &book.scene, "Satu kata.\n");
    now.fetch_add(60, Ordering::Relaxed);
    write(&mut project, &book.scene, "Dua kata lagi.\n");
    let stats = book.root.join(".kalem/stats");
    let rotated: Vec<String> = std::fs::read_dir(&stats)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "pins.csv")
        .map(|name| format!(".kalem/stats/{name}"))
        .collect();
    assert_eq!(rotated.len(), 1, "the full CSV was rotated: {rotated:?}");
    let (view, reads) = door.round_reads();
    for path in [csv.clone(), rotated[0].clone()] {
        let bytes = std::fs::read(book.root.join(&path)).unwrap();
        assert_handed(&view, &reads, &path, &bytes, "P2 rotation");
    }
    assert_clean(&fs, "P2 rotation");
}

#[test]
fn p4_received_changes_are_durable_before_the_engine_is_told_they_applied() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    let from = node_path(&project.binder_tree().unwrap(), &book.scene);
    let held = B3::of(&std::fs::read(book.root.join(&from)).unwrap());
    let to = from.replace("Adegan", "Pindah");
    assert_ne!(from, to, "the rename moves the scene");
    let batch = ApplyBatch {
        first_sync_prior: BTreeMap::new(),
        checkpoint: false,
        ops: vec![
            ApplyOp::Rename {
                from: from.clone(),
                to: to.clone(),
                expect: held,
            },
            ApplyOp::Write {
                path: "manuscript/baru/kiriman.md".to_owned(),
                bytes: Body::inline(b"Dari perangkat lain.\n".to_vec()),
                expect: Expect::Absent,
            },
        ],
        opaque: BTreeMap::new(),
    };
    let reply = door.exec(&LocalOp::Apply(batch));
    let written = B3::of(b"Dari perangkat lain.\n");
    match &reply {
        Ok(LocalReply::Applied(outcomes)) => assert!(
            *outcomes == vec![Outcome::Done(Some(held)), Outcome::Done(Some(written))],
            "P4: a healthy door answers every op done, with what it left"
        ),
        _ => panic!("P4: a healthy door answers Applied"),
    }
    assert_clean(&fs, "P4");
}

#[test]
fn p4_a_received_remove_into_kept_is_durable_before_the_engine_is_told() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    let path = node_path(&project.binder_tree().unwrap(), &book.scene);
    let held = B3::of(&std::fs::read(book.root.join(&path)).unwrap());
    let batch = ApplyBatch {
        first_sync_prior: BTreeMap::new(),
        checkpoint: false,
        ops: vec![ApplyOp::Remove {
            path: path.clone(),
            expect: held,
            proof: TombProof::for_tests(&Key::parse(&format!("f/{}", "a".repeat(26))).unwrap()),
        }],
        opaque: BTreeMap::new(),
    };
    match door.exec(&LocalOp::Apply(batch)) {
        Ok(LocalReply::Applied(outcomes)) => assert!(
            outcomes == vec![Outcome::Done(None)],
            "P4 remove: a healthy door answers the remove done"
        ),
        _ => panic!("P4 remove: a healthy door answers Applied"),
    }
    assert!(!book.root.join(&path).exists(), "the scene left");
    let kept = std::fs::read_dir(book.root.join(".kalem/kept"))
        .expect("the remove kept a copy")
        .count();
    assert_eq!(kept, 1, "one kept copy");
    assert_clean(&fs, "P4 remove");
}

#[test]
fn p5_a_restarted_process_hands_on_nothing_a_killed_one_left_pending() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let mut project = open(&book.root, &fs);
    write(&mut project, &book.scene, "Sebelum mati.\n");
    project.node_rename(&book.folder, "Bab Satu").unwrap();
    project.node_rename_file(&book.folder).unwrap();
    std::mem::forget(project);
    let restarted = Arc::new(fs.handle());
    let project = open(&book.root, &restarted);
    let mut door = Door::new(&project, &restarted);
    let moved = node_path(&project.binder_tree().unwrap(), &book.scene);
    assert!(
        moved.contains("Bab Satu"),
        "the killed move is visible: {moved}"
    );
    let bytes = std::fs::read(book.root.join(&moved)).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("Sebelum mati."));
    let (view, reads) = door.round_reads();
    assert_handed(&view, &reads, &moved, &bytes, "P5");
    assert_handed_absent(&view, &moved.replace("Bab Satu", "Bab"), "P5");
    assert_clean(&restarted, "P5");
}

#[test]
fn p6_a_writer_that_bypasses_disk_is_covered_by_the_door() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    let ai = fs.handle();
    let scenes = book.root.join(".kalem/ai/scenes");
    ai.create_dir_all(&scenes).unwrap();
    ai.write_atomic(&scenes.join("memori.json"), b"{\"facts\":[]}")
        .unwrap();
    let (view, reads) = door.round_reads();
    assert_handed(
        &view,
        &reads,
        ".kalem/ai/scenes/memori.json",
        b"{\"facts\":[]}",
        "P6",
    );
    assert_clean(&fs, "P6");
}

#[test]
fn p11_a_skipped_file_flush_is_reported_blank() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let mut project = open(&book.root, &fs);
    fs.plants.skip_file_flush.store(true, Ordering::SeqCst);
    write(&mut project, &book.scene, "Tak pernah sampai.\n");
    assert_caught(&fs, "P11", "blank");
}

#[test]
fn p1_control_an_unsettled_door_hands_on_a_pending_rename() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let mut project = open(&book.root, &fs);
    project
        .shared()
        .settle_plants()
        .skip
        .store(true, Ordering::SeqCst);
    let mut door = Door::new(&project, &fs);
    project.node_rename(&book.folder, "Bab Satu").unwrap();
    project.node_rename_file(&book.folder).unwrap();
    door.round();
    assert_caught(&fs, "P1 control", "older than what the door handed on");
}

#[test]
fn p4_control_an_unsettled_applied_reports_a_pending_rename() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    project
        .shared()
        .settle_plants()
        .skip
        .store(true, Ordering::SeqCst);
    let mut door = Door::new(&project, &fs);
    let from = node_path(&project.binder_tree().unwrap(), &book.scene);
    let held = B3::of(&std::fs::read(book.root.join(&from)).unwrap());
    let batch = ApplyBatch {
        first_sync_prior: BTreeMap::new(),
        checkpoint: false,
        ops: vec![ApplyOp::Rename {
            from: from.clone(),
            to: from.replace("Adegan", "Pindah"),
            expect: held,
        }],
        opaque: BTreeMap::new(),
    };
    door.exec(&LocalOp::Apply(batch)).unwrap();
    assert_caught(&fs, "P4 control", "Applied rename");
}

#[test]
fn p5_control_a_ledger_of_this_process_misses_a_killed_one() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let mut project = open(&book.root, &fs);
    project.node_rename(&book.folder, "Bab Satu").unwrap();
    project.node_rename_file(&book.folder).unwrap();
    std::mem::forget(project);
    let restarted = Arc::new(fs.handle());
    restarted.plants.ledger_only.store(true, Ordering::SeqCst);
    let project = open(&book.root, &restarted);
    let mut door = Door::new(&project, &restarted);
    door.round();
    assert_caught(
        &restarted,
        "P5 control",
        "older than what the door handed on",
    );
}

#[test]
fn p6_control_a_ledger_of_disk_misses_a_bypassing_writer() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    fs.plants.ledger_only.store(true, Ordering::SeqCst);
    let mut door = Door::new(&project, &fs);
    let ai = fs.handle();
    let scenes = book.root.join(".kalem/ai/scenes");
    ai.create_dir_all(&scenes).unwrap();
    ai.write_atomic(&scenes.join("memori.json"), b"{\"facts\":[]}")
        .unwrap();
    door.round();
    assert_caught(&fs, "P6 control", "memori.json");
}

#[track_caller]
fn assert_withheld_view(view: &LocalView, pin: &str) {
    use kalem_sync_engine::model::IdentOf;
    assert!(!view.complete, "{pin}: a withheld view is incomplete");
    assert!(
        view.adopted.is_empty(),
        "{pin}: a withheld view adopts nothing"
    );
    assert!(!view.files.is_empty(), "{pin}: the paths stay");
    for (path, entry) in &view.files {
        let ident = if crate::core::project::syncapply::in_scope(path) {
            IdentOf::Unparseable { ident: None }
        } else {
            IdentOf::Out
        };
        assert!(
            entry.blake3.is_none() && entry.ident == ident,
            "{pin}: {path} is held unread"
        );
    }
}

fn rename_batch(project: &Project, book: &Book, to: &str) -> ApplyBatch {
    let from = node_path(&project.binder_tree().unwrap(), &book.scene);
    let held = B3::of(&std::fs::read(book.root.join(&from)).unwrap());
    ApplyBatch {
        first_sync_prior: BTreeMap::new(),
        checkpoint: false,
        ops: vec![ApplyOp::Rename {
            from: from.clone(),
            to: from.replace("Adegan", to),
            expect: held,
        }],
        opaque: BTreeMap::new(),
    }
}

#[test]
fn p7_a_refused_flush_withholds_every_door_until_the_book_opens_again() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    let clean = door.round();
    assert!(clean.complete, "a healthy disk answers a complete view");
    *fs.plants.fail_sync_dir_at.lock().unwrap() = Some(book.root.clone());
    let refused = door.scan();
    assert_withheld_view(&refused, "P7 at the refusal");
    let after = door.scan();
    assert_withheld_view(&after, "P7 after the fault");
    let paths: Vec<String> = clean.files.keys().cloned().collect();
    match door.exec(&LocalOp::Read(paths)) {
        Ok(LocalReply::Read(files)) => assert!(
            files.iter().all(|file| file.bytes.is_none()),
            "P7: a read answers no bytes"
        ),
        _ => panic!("a read answers reads"),
    }
    let before = std::fs::read_dir(book.root.join("manuscript/Bab"))
        .unwrap()
        .count();
    assert!(
        matches!(
            door.exec(&LocalOp::Apply(rename_batch(&project, &book, "Pindah"))),
            Err(LocalError::CheckpointFailed)
        ),
        "P7: an apply is refused wholesale"
    );
    assert!(
        book.root
            .join(node_path(&project.binder_tree().unwrap(), &book.scene))
            .exists()
            && std::fs::read_dir(book.root.join("manuscript/Bab"))
                .unwrap()
                .count()
                == before,
        "P7: a refused apply runs nothing"
    );
    assert_clean(&fs, "P7");
    drop(door);
    drop(project);
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    assert!(door.scan().complete, "P7: a reopened book scans again");
    assert_clean(&fs, "P7 reopened");
}

#[test]
fn p7_control_a_retried_refusal_reopens_the_doors() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    project
        .shared()
        .settle_plants()
        .forget_refusal
        .store(true, Ordering::SeqCst);
    let mut door = Door::new(&project, &fs);
    *fs.plants.fail_sync_dir_at.lock().unwrap() = Some(book.root.clone());
    let _ = door.scan();
    let after = door.scan();
    assert!(
        after.complete && after.files.values().any(|entry| entry.blake3.is_some()),
        "the control's doors open again after the fault"
    );
}

#[test]
fn an_unlistable_folder_withholds_the_reply_while_it_lasts() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    let folder = book.root.join("manuscript/Bab");
    *fs.plants.unlistable.lock().unwrap() = Some(folder);
    let held = door.scan();
    assert!(!held.complete, "the view is incomplete");
    assert!(
        held.files.values().all(|entry| entry.blake3.is_none()),
        "every file is held while a folder cannot be listed"
    );
    *fs.plants.unlistable.lock().unwrap() = None;
    let open_again = door.scan();
    assert!(
        open_again.complete
            && open_again
                .files
                .values()
                .all(|entry| entry.blake3.is_some()),
        "the next door passes"
    );
    assert_clean(&fs, "NotNow");
}

#[test]
fn a_withheld_applied_leaves_its_ops_on_disk_for_the_next_door() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    *fs.plants.unlistable.lock().unwrap() = Some(book.root.join("trash"));
    let batch = rename_batch(&project, &book, "Pindah");
    let to = match &batch.ops[0] {
        ApplyOp::Rename { to, .. } => to.clone(),
        _ => unreachable!(),
    };
    assert!(
        matches!(
            door.exec(&LocalOp::Apply(batch)),
            Err(LocalError::CheckpointFailed)
        ),
        "the reply is withheld"
    );
    assert!(book.root.join(&to).exists(), "the op ran");
    *fs.plants.unlistable.lock().unwrap() = None;
    let view = door.round();
    assert!(
        view.files[&to].blake3.is_some(),
        "the next door hands it on"
    );
    assert_clean(&fs, "withheld Applied");
}

#[test]
fn known_limit_l41_without_a_folder_flush_a_rename_can_leave_before_it_is_durable() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    fs.plants.no_folder_flush.store(true, Ordering::SeqCst);
    let mut project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    project.node_rename(&book.folder, "Bab Satu").unwrap();
    project.node_rename_file(&book.folder).unwrap();
    door.round();
    assert_caught(&fs, "P12 (L41)", "older than what the door handed on");
}

#[test]
fn a_failed_folder_open_is_retried_and_never_latched() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    *fs.plants.fail_dir_open_at.lock().unwrap() =
        Some((book.root.clone(), std::io::ErrorKind::Other));
    let _ = door.scan();
    let path = node_path(&project.binder_tree().unwrap(), &book.scene);
    let bytes = std::fs::read(book.root.join(&path)).unwrap();
    let (view, reads) = door.round_reads();
    assert_handed(&view, &reads, &path, &bytes, "a failed open");
    assert_clean(&fs, "a failed open");
}

#[test]
fn a_folder_that_became_a_file_voids_the_pass_and_it_runs_again() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    *fs.plants.fail_dir_open_at.lock().unwrap() = Some((
        book.root.join("manuscript/Bab"),
        std::io::ErrorKind::NotADirectory,
    ));
    let path = node_path(&project.binder_tree().unwrap(), &book.scene);
    let bytes = std::fs::read(book.root.join(&path)).unwrap();
    let (view, reads) = door.round_reads();
    assert_handed(&view, &reads, &path, &bytes, "ENOTDIR");
    assert_clean(&fs, "ENOTDIR");
}

#[test]
fn a_refused_flush_latches_whatever_its_error_kind() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    *fs.plants.fail_flush_as.lock().unwrap() =
        Some((book.root.clone(), std::io::ErrorKind::PermissionDenied));
    let _ = door.scan();
    let after = door.scan();
    assert_withheld_view(&after, "a refused flush as EPERM");
    assert_clean(&fs, "a refused flush as EPERM");
}

fn after_flush_of(fs: &Arc<VolatileFs>, dir: PathBuf, then: impl Fn() + Send + Sync + 'static) {
    use std::sync::atomic::AtomicU8;
    let stage = Arc::new(AtomicU8::new(0));
    let me = std::thread::current().id();
    fs.set_hook(Some(Arc::new(move |call: &'static str, path: &Path| {
        if std::thread::current().id() != me {
            return;
        }
        match stage.load(Ordering::SeqCst) {
            0 if call == "sync_dir" && path == dir => stage.store(1, Ordering::SeqCst),
            1 => {
                stage.store(2, Ordering::SeqCst);
                then();
            }
            _ => {}
        }
    })));
}

fn book_with_memory() -> Book {
    book_with(|root| {
        let scenes = root.join(".kalem/ai/scenes");
        std::fs::create_dir_all(&scenes).unwrap();
        std::fs::write(scenes.join("memori.json"), b"{\"facts\":[]}").unwrap();
    })
}

#[test]
fn a_folder_removed_between_its_parents_flush_and_listing_voids_the_pass() {
    let book = book_with_memory();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    let ai = Arc::new(fs.handle());
    let scenes = book.root.join(".kalem/ai/scenes");
    ai.remove_file(&scenes.join("memori.json")).unwrap();
    let clearer = ai.clone();
    let folder = scenes.clone();
    after_flush_of(&fs, book.root.join(".kalem/ai"), move || {
        clearer.remove_dir(&folder).unwrap();
    });
    let view = door.scan();
    fs.set_hook(None);
    assert_handed_absent(&view, ".kalem/ai/scenes/memori.json", "A-H2");
    assert_clean(&fs, "A-H2");
}

#[test]
fn known_limit_x2_a_folder_removed_and_made_again_by_another_writer_can_hide_a_delete() {
    let book = book_with_memory();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    let ai = Arc::new(fs.handle());
    let scenes = book.root.join(".kalem/ai/scenes");
    ai.remove_file(&scenes.join("memori.json")).unwrap();
    let clearer = ai.clone();
    let folder = scenes.clone();
    after_flush_of(&fs, book.root.join(".kalem/ai"), move || {
        clearer.remove_dir(&folder).unwrap();
        clearer.create_dir_all(&folder).unwrap();
    });
    let view = door.scan();
    fs.set_hook(None);
    assert_handed_absent(&view, ".kalem/ai/scenes/memori.json", "X2 tripwire");
    assert_caught(&fs, "X2 tripwire", "memori.json");
}

#[test]
fn a_stats_row_whose_flush_failed_is_never_handed_on() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let mut project = open(&book.root, &fs);
    let now = movable_clock(&mut project);
    project.set_device("pins");
    let mut door = Door::new(&project, &fs);
    door.round();
    write(&mut project, &book.scene, "Satu kata.\n");
    now.fetch_add(60, Ordering::Relaxed);
    write(&mut project, &book.scene, "Dua kata lagi.\n");
    now.fetch_add(60, Ordering::Relaxed);
    *fs.plants.fail_file_flush_at.lock().unwrap() = Some("pins.csv".into());
    write(&mut project, &book.scene, "Tiga kata lagi ya.\n");
    std::mem::forget(project);
    let restarted = Arc::new(fs.handle());
    let project = open(&book.root, &restarted);
    let mut door = Door::new(&project, &restarted);
    let (view, _) = door.round_reads();
    assert!(view.complete, "A-H4: the restarted door is healthy");
    assert_clean(&restarted, "A-H4");
}

#[test]
fn a_read_after_a_rename_is_settled_by_its_own_pass() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let mut project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    project.node_rename(&book.folder, "Bab Satu").unwrap();
    project.node_rename_file(&book.folder).unwrap();
    let moved = node_path(&project.binder_tree().unwrap(), &book.scene);
    let bytes = std::fs::read(book.root.join(&moved)).unwrap();
    let reads = door.read(vec![moved.clone()]);
    assert!(
        reads.len() == 1
            && reads[0]
                .bytes
                .as_ref()
                .is_some_and(|body| body.bytes() == bytes.as_slice()),
        "the read hands on the moved file's bytes"
    );
    assert_clean(&fs, "Read");
}

fn stage_op(project: &Project, book: &Book) -> (LocalOp, String, B3) {
    let source = node_path(&project.binder_tree().unwrap(), &book.scene);
    let expect = B3::of(&std::fs::read(book.root.join(&source)).unwrap());
    let target = format!(".kalem/recovery/first-sync/{}", "b".repeat(26));
    (
        LocalOp::StageFirstSync {
            source,
            target: target.clone(),
            expect,
        },
        target,
        expect,
    )
}

#[test]
fn a_first_sync_stage_is_durable_when_the_door_says_so() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let mut project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    project.node_rename(&book.folder, "Bab Satu").unwrap();
    project.node_rename_file(&book.folder).unwrap();
    let (op, target, expect) = stage_op(&project, &book);
    let from = fs.tick();
    let reply = door.exec(&op);
    let to = fs.tick();
    assert!(
        matches!(reply, Ok(LocalReply::FirstSyncStaged(true))),
        "a healthy door stages the copy"
    );
    fs.fact(
        &target,
        Value::File(hash(expect)),
        from,
        to,
        "FirstSyncStaged",
    );
    assert_clean(&fs, "FirstSyncStaged");
}

#[test]
fn a_first_sync_stage_is_withheld_while_the_pass_cannot_settle() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    *fs.plants.unlistable.lock().unwrap() = Some(book.root.join("trash"));
    let (op, _, _) = stage_op(&project, &book);
    assert!(
        matches!(door.exec(&op), Ok(LocalReply::FirstSyncStaged(false))),
        "NotNow: the stage is withheld"
    );
    *fs.plants.unlistable.lock().unwrap() = None;
    *fs.plants.fail_sync_dir_at.lock().unwrap() = Some(book.root.clone());
    let _ = door.scan();
    let recovery = book.root.join(".kalem/recovery/first-sync");
    let before = std::fs::read_dir(&recovery).map_or(0, |dir| dir.count());
    let (op, _, _) = stage_op(&project, &book);
    assert!(
        matches!(door.exec(&op), Ok(LocalReply::FirstSyncStaged(false))),
        "Refused: the stage is withheld"
    );
    assert_eq!(
        std::fs::read_dir(&recovery).map_or(0, |dir| dir.count()),
        before,
        "Refused: a held book stages nothing"
    );
}

#[test]
fn a_held_book_scans_without_listing_the_tree() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    *fs.plants.fail_sync_dir_at.lock().unwrap() = Some(book.root.clone());
    let _ = door.scan();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = calls.clone();
    fs.set_hook(Some(Arc::new(move |call: &'static str, _path: &Path| {
        if call == "list" || call == "read" || call == "stat" {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    })));
    let held = door.scan();
    assert_withheld_view(&held, "a held scan");
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "a held scan touches the tree"
    );
    fs.set_hook(None);
}

#[test]
fn a_closed_book_is_never_walked() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    project.shared().clear_open_for_test();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = calls.clone();
    fs.set_hook(Some(Arc::new(move |_call: &'static str, _path: &Path| {
        counter.fetch_add(1, Ordering::SeqCst);
    })));
    let closed = door.scan();
    fs.set_hook(None);
    assert!(closed.files.is_empty() && !closed.complete);
    assert_eq!(calls.load(Ordering::SeqCst), 0, "a closed book is walked");
}

#[test]
fn oracle_reports_a_file_rewritten_in_place() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    let project = open(&book.root, &fs);
    let path = node_path(&project.binder_tree().unwrap(), &book.scene);
    fs.write_synced(&book.root.join(&path), b"Ditimpa di tempat.\n")
        .unwrap();
    assert_caught(&fs, "I-whole", "rewritten in place");
}

#[test]
fn oracle_reports_a_blank_file_only_a_middle_image_shows() {
    let book = book_with(|root| std::fs::create_dir_all(root.join("research")).unwrap());
    let fs = Arc::new(VolatileFs::new(&book.root));
    let a = book.root.join("research/catatan.md");
    let tmp_a = book.root.join("research/catatan.md.kalem-tmp");
    let tmp_b = book.root.join("research/catatan.md.2.kalem-tmp");
    fs.plants.skip_file_flush.store(true, Ordering::SeqCst);
    fs.write_synced(&tmp_a, b"Belum sampai.\n").unwrap();
    fs.plants.skip_file_flush.store(false, Ordering::SeqCst);
    fs.rename_once(&tmp_a, &a).unwrap();
    fs.write_synced(&tmp_b, b"Sudah sampai.\n").unwrap();
    fs.rename_once(&tmp_b, &a).unwrap();
    assert_caught(&fs, "blank in a middle image", "blank");
}

#[test]
fn p4_a_write_installed_by_the_link_fallback_is_durable_before_applied() {
    let book = book();
    let fs = Arc::new(VolatileFs::new(&book.root));
    fs.plants.no_rename_new.store(true, Ordering::SeqCst);
    let project = open(&book.root, &fs);
    let mut door = Door::new(&project, &fs);
    door.round();
    let links = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = links.clone();
    fs.set_hook(Some(Arc::new(move |call: &'static str, _path: &Path| {
        if call == "link" {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    })));
    let batch = ApplyBatch {
        first_sync_prior: BTreeMap::new(),
        checkpoint: false,
        ops: vec![ApplyOp::Write {
            path: "manuscript/baru/kiriman.md".to_owned(),
            bytes: Body::inline(b"Dari perangkat lain.\n".to_vec()),
            expect: Expect::Absent,
        }],
        opaque: BTreeMap::new(),
    };
    let written = B3::of(b"Dari perangkat lain.\n");
    match door.exec(&LocalOp::Apply(batch)) {
        Ok(LocalReply::Applied(outcomes)) => assert!(
            outcomes == vec![Outcome::Done(Some(written))],
            "the write is done"
        ),
        _ => panic!("a healthy door answers Applied"),
    }
    fs.set_hook(None);
    assert!(
        links.load(Ordering::SeqCst) >= 1,
        "the install took the link fallback"
    );
    assert_clean(&fs, "the link fallback");
}
