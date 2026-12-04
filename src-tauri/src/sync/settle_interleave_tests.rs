use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use kalem_sync_engine::local::{Local, LocalOp, LocalReply, Scope};
use kalem_sync_engine::model::B3;
use kalem_sync_engine::paths::never_sync;

use super::FolderLocal;
use crate::core::fs::ProjectFs;
use crate::core::model::{BinderTree, NodeKind};
use crate::core::project::Project;
use crate::core::volatile_fs::{Hook, Value, VolatileFs, hash_of};

const BLOCKED: Duration = Duration::from_millis(15);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Actor {
    None,
    Door,
    Mover,
    Saver,
}

thread_local! {
    static ACTOR: Cell<Actor> = const { Cell::new(Actor::None) };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mover {
    Kalem,
    Foreign,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Family {
    Plain,
    ThenSave,
    ParkedAtRename,
}

#[derive(Default)]
struct State {
    k: usize,
    calls: usize,
    released: bool,
    others_done: bool,
    door_done: bool,
    park_at_rename: bool,
    parked: bool,
}

#[derive(Default)]
struct Sched {
    state: Mutex<State>,
    cv: Condvar,
}

impl Sched {
    fn hook(self: &Arc<Self>) -> Hook {
        let sched = self.clone();
        Arc::new(move |call: &'static str, _path: &Path| match ACTOR.get() {
            Actor::Door => {
                let mut state = sched.state.lock().unwrap();
                state.calls += 1;
                if state.calls == state.k {
                    state.released = true;
                    sched.cv.notify_all();
                    let _ = sched
                        .cv
                        .wait_timeout_while(state, BLOCKED, |state| {
                            !state.others_done && !state.parked
                        })
                        .unwrap();
                }
            }
            Actor::Mover if call == "rename" => {
                let mut state = sched.state.lock().unwrap();
                if state.park_at_rename && !state.parked {
                    state.parked = true;
                    sched.cv.notify_all();
                    let _ = sched
                        .cv
                        .wait_timeout_while(state, BLOCKED * 4, |state| !state.door_done)
                        .unwrap();
                }
            }
            _ => {}
        })
    }

    fn wait_release(&self) {
        let state = self.state.lock().unwrap();
        let _ = self
            .cv
            .wait_timeout_while(state, Duration::from_secs(10), |state| {
                !state.released && !state.door_done
            })
            .unwrap();
    }

    fn mark(&self, set: impl FnOnce(&mut State)) {
        set(&mut self.state.lock().unwrap());
        self.cv.notify_all();
    }
}

struct Template {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    moving: String,
    into: String,
    scene: String,
}

fn template() -> Template {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let mut project = Project::create(&root, "Jadwal").unwrap();
    let manuscript = project.binder_tree().unwrap().manuscript.id;
    let mut folder = |parent: &str, title: &str| {
        project
            .node_create(parent, NodeKind::Folder, title, None, None)
            .unwrap()
            .id
    };
    let a = folder(&manuscript, "a");
    let moving = folder(&a, "p");
    let into = folder(&manuscript, "z");
    let scene = project
        .node_create(&moving, NodeKind::Doc, "Adegan", None, None)
        .unwrap()
        .id;
    let read = project.doc_read(&scene).unwrap();
    project.doc_write(&scene, "Pagi.\n", &read.hash).unwrap();
    drop(project);
    Template {
        _tmp: tmp,
        root,
        moving,
        into,
        scene,
    }
}

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let target = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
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

fn door_round(local: &mut FolderLocal, fs: &VolatileFs) {
    let from = fs.tick();
    let Ok(LocalReply::Scanned(view)) = local.exec(&LocalOp::Scan {
        scope: Scope::All,
        opaque: BTreeMap::new(),
    }) else {
        panic!("a scan answers a view");
    };
    let to = fs.tick();
    for (path, entry) in &view.files {
        if let Some(b3) = entry.blake3 {
            fs.fact(path, Value::File(*b3.as_bytes()), from, to, "Scanned");
        }
    }
    if view.complete {
        for path in fs.known_paths() {
            if !never_sync(&path) && !view.files.contains_key(&path) {
                fs.fact(&path, Value::Absent, from, to, "Scanned (complete)");
            }
        }
    }
    let paths: Vec<String> = view.files.keys().cloned().collect();
    let from = fs.tick();
    let Ok(LocalReply::Read(files)) = local.exec(&LocalOp::Read(paths)) else {
        panic!("a read answers reads");
    };
    let to = fs.tick();
    for file in files {
        if let Some(body) = file.bytes {
            fs.fact(
                &file.path,
                Value::File(*B3::of(body.bytes()).as_bytes()),
                from,
                to,
                "Read",
            );
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Planted {
    ignore_moves: bool,
    not_found_settles: bool,
}

fn run(
    template: &Template,
    mover: Mover,
    family: Family,
    k: usize,
    plant: Planted,
) -> (Vec<String>, usize) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    copy_dir(&template.root, &root);
    let fs = Arc::new(VolatileFs::new(&root));
    let dyn_fs: Arc<dyn ProjectFs> = fs.clone();
    let mut project = Project::open_with(dyn_fs, &root).unwrap();
    let shared = project.shared();
    let plants = shared.settle_plants();
    plants
        .ignore_moves
        .store(plant.ignore_moves, Ordering::SeqCst);
    plants
        .not_found_settles
        .store(plant.not_found_settles, Ordering::SeqCst);
    project.node_rename(&template.scene, "Adegan Pagi").unwrap();
    project.node_rename_file(&template.scene).unwrap();
    let from_dir = root.join(node_path(&project.binder_tree().unwrap(), &template.moving));
    let into_dir = root.join(node_path(&project.binder_tree().unwrap(), &template.into));
    let sched = Arc::new(Sched::default());
    sched.mark(|state| {
        state.k = k;
        state.park_at_rename = family == Family::ParkedAtRename;
    });
    fs.set_hook(Some(sched.hook()));
    let foreign = fs.handle();
    let calls = std::thread::scope(|scope| {
        let door = scope.spawn(|| {
            ACTOR.set(Actor::Door);
            let mut local = FolderLocal::new(shared.clone());
            door_round(&mut local, &fs);
            sched.mark(|state| {
                state.door_done = true;
                state.released = true;
            });
            sched.state.lock().unwrap().calls
        });
        let others = scope.spawn(|| {
            ACTOR.set(Actor::Mover);
            sched.wait_release();
            match mover {
                Mover::Kalem => {
                    project
                        .node_move(&template.moving, &template.into, 0)
                        .unwrap();
                }
                Mover::Foreign => {
                    let _ = foreign.rename_once(&from_dir, &into_dir.join("p"));
                }
            }
            if family == Family::ThenSave {
                ACTOR.set(Actor::Saver);
                let read = project.doc_read(&template.scene).unwrap();
                let _ = project.doc_write(&template.scene, "Siang.\n", &read.hash);
            }
            sched.mark(|state| state.others_done = true);
        });
        others.join().unwrap();
        door.join().unwrap()
    });
    fs.set_hook(None);
    let mut found = fs.violations();
    if let Err(e) = fs.mirror_ok() {
        found.push(e);
    }
    (found, calls)
}

fn sweep(template: &Template, mover: Mover, family: Family) -> (usize, Option<String>) {
    let (_, calls) = run(template, mover, family, usize::MAX, Planted::default());
    let mut red = None;
    for k in 1..=calls + 1 {
        let (found, _) = run(template, mover, family, k, Planted::default());
        if !found.is_empty() && red.is_none() {
            red = Some(format!(
                "{mover:?} {family:?} at door call {k} of {calls}:\n{}",
                found.join("\n")
            ));
        }
    }
    (calls, red)
}

#[test]
fn p3_a_door_racing_a_move_and_a_save_hands_on_only_durable_facts() {
    let template = template();
    let mut runs = Vec::new();
    for family in [Family::Plain, Family::ThenSave, Family::ParkedAtRename] {
        let (calls, red) = sweep(&template, Mover::Kalem, family);
        assert!(red.is_none(), "P3: {}", red.unwrap());
        runs.push(format!("{family:?}: {} schedules", calls + 1));
    }
    println!("P3 schedules: {}", runs.join("; "));
}

#[test]
fn known_limit_x2_a_foreign_move_during_the_pass_can_slip_past_it() {
    let template = template();
    let (_, red) = sweep(&template, Mover::Foreign, Family::Plain);
    assert!(
        red.is_some(),
        "X2 no longer reproduces: retire the excuse and make this a green pin"
    );
}

#[test]
fn p3_control_a_settle_that_ignores_the_move_counter_goes_red() {
    let template = template();
    let plant = Planted {
        ignore_moves: true,
        ..Planted::default()
    };
    let red = sweep_planted_only(&template, Mover::Kalem, Family::Plain, plant)
        .expect("some schedule moves the folder past the walk");
    println!("P3 control (move counter ignored): {red}");
}

#[test]
fn p3_control_a_settle_that_reads_not_found_as_done_goes_red() {
    let template = template();
    let plant = Planted {
        not_found_settles: true,
        ..Planted::default()
    };
    let red = sweep_planted_only(&template, Mover::Foreign, Family::Plain, plant)
        .expect("some schedule moves the folder under the walk");
    println!("P3 control (NotFound read as done): {red}");
}

fn sweep_planted_only(
    template: &Template,
    mover: Mover,
    family: Family,
    plant: Planted,
) -> Option<String> {
    let (_, calls) = run(template, mover, family, usize::MAX, Planted::default());
    (1..=calls + 1).find_map(|k| {
        let (planted, _) = run(template, mover, family, k, plant);
        if planted.is_empty() {
            return None;
        }
        let (real, _) = run(template, mover, family, k, Planted::default());
        real.is_empty().then(|| {
            format!(
                "{mover:?} {family:?} at door call {k} of {calls}:\n{}",
                planted.join("\n")
            )
        })
    })
}

#[test]
fn p3_oracle_a_fact_names_the_inode_that_held_the_value() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("_folder.yaml");
    std::fs::write(&path, "lama\n").unwrap();
    let fs = VolatileFs::new(tmp.path());
    let from = fs.tick();
    let seen = fs.read(&path).unwrap();
    let temp = tmp.path().join("_folder.yaml.kalem-tmp");
    fs.write_synced(&temp, b"baru\n").unwrap();
    fs.rename_once(&temp, &path).unwrap();
    let to = fs.tick();
    fs.fact(
        "_folder.yaml",
        Value::File(hash_of(&seen)),
        from,
        to,
        "Read",
    );
    let found = fs.violations();
    assert!(
        found.is_empty(),
        "the door handed on the old file, which a cut keeps or replaces:\n{}",
        found.join("\n")
    );
    let newer = hash_of(b"baru\n");
    fs.fact("_folder.yaml", Value::File(newer), from, to, "Newer");
    let found = fs.violations();
    assert!(
        found
            .iter()
            .any(|message| message.starts_with("Newer:") && message.contains("(placement)")),
        "a pending rename handed on must still be caught:\n{}",
        found.join("\n")
    );
}
