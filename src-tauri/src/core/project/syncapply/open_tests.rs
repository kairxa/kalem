#![cfg(feature = "sync")]

use std::path::Path;
use std::sync::Arc;

use kalem_sync_engine::local::Opaque;

use super::test_helpers::{copy_fixture, put};
use super::{id_line, ident_paths};
use crate::core::fs::StdFs;
use crate::core::model::ConflictSource;
use crate::core::project::Project;

const ROOFTOP_PATH: &str = "manuscript/kedatangan/rooftop.md";

fn seed_copy(root: &Path) -> String {
    let scene = std::fs::read_to_string(root.join(ROOFTOP_PATH)).unwrap();
    let rel = "manuscript/kedatangan/rooftop-KAIMAC.md".to_string();
    put(root, &rel, &scene);
    rel
}

fn open_seeded_onedrive(root: &Path) -> Project {
    let one = root.parent().unwrap().to_string_lossy().into_owned();
    let env = move |k: &str| (k == "OneDrive").then(|| one.clone());
    Project::open_env_seeded(
        Arc::new(StdFs),
        root,
        &env,
        false,
        Opaque::new(),
        std::collections::BTreeMap::new(),
    )
    .unwrap()
}

fn open_plain_onedrive(root: &Path) -> Project {
    let one = root.parent().unwrap().to_string_lossy().into_owned();
    let env = move |k: &str| (k == "OneDrive").then(|| one.clone());
    Project::open_env(Arc::new(StdFs), root, &env, false).unwrap()
}

#[test]
fn synced_open_keeps_onedrive_names_a_plain_open_sweeps() {
    let (_t, root) = copy_fixture("en-id");
    let rel = seed_copy(&root);
    let synced = open_seeded_onedrive(&root);
    assert!(root.join(&rel).exists(), "the synced open sweeps nothing");
    assert!(
        synced
            .conflicts_list()
            .unwrap()
            .iter()
            .all(|i| i.source != ConflictSource::Onedrive),
        "no OneDrive copy is listed"
    );
    let (_t2, root2) = copy_fixture("en-id");
    let rel2 = seed_copy(&root2);
    let plain = open_plain_onedrive(&root2);
    assert!(!root2.join(&rel2).exists(), "the plain open sweeps it");
    assert!(
        plain
            .conflicts_list()
            .unwrap()
            .iter()
            .any(|i| i.source == ConflictSource::Onedrive && i.path == ROOFTOP_PATH),
        "the sweep is listed against the original"
    );
}

#[test]
fn seeded_open_keeps_the_synced_holders_id() {
    let (_t, root) = copy_fixture("en-id");
    let scene = std::fs::read_to_string(root.join(ROOFTOP_PATH)).unwrap();
    let stolen = id_line(ROOFTOP_PATH, scene.as_bytes()).expect("the scene has an id");
    let copy = "manuscript/0closed.md";
    put(&root, copy, &scene);
    let env = |_: &str| None;
    let idents = std::collections::BTreeMap::from([(stolen.clone(), ROOFTOP_PATH.to_string())]);
    let _p = Project::open_env_seeded(Arc::new(StdFs), &root, &env, false, Opaque::new(), idents)
        .unwrap();
    let orig = std::fs::read(root.join(ROOFTOP_PATH)).unwrap();
    let dup = std::fs::read(root.join(copy)).unwrap();
    assert_eq!(
        id_line(ROOFTOP_PATH, &orig).as_deref(),
        Some(stolen.as_str()),
        "the synced holder keeps its id",
    );
    assert_ne!(
        id_line(copy, &dup).as_deref(),
        Some(stolen.as_str()),
        "the earlier-sorting copy is re-IDed",
    );
}

#[test]
fn seeded_open_keeps_the_synced_folder_holders_id() {
    let (_t, root) = copy_fixture("en-id");
    let yaml_path = "manuscript/kedatangan/_folder.yaml";
    let yaml = std::fs::read(root.join(yaml_path)).unwrap();
    let stolen = id_line(yaml_path, &yaml).expect("the folder has an id");
    let copy_yaml = "manuscript/0copy/_folder.yaml";
    put(
        &root,
        copy_yaml,
        &format!("id: {stolen}\ntitle: Copy\norder: []\n"),
    );
    put(
        &root,
        "manuscript/0copy/scene.md",
        "---\nid: c0py0001\ntitle: Scene\n---\nx\n",
    );
    let env = |_: &str| None;
    let idents = std::collections::BTreeMap::from([(stolen.clone(), yaml_path.to_string())]);
    let _p = Project::open_env_seeded(Arc::new(StdFs), &root, &env, false, Opaque::new(), idents)
        .unwrap();
    let orig = std::fs::read(root.join(yaml_path)).unwrap();
    let dup = std::fs::read(root.join(copy_yaml)).unwrap();
    assert_eq!(
        id_line(yaml_path, &orig).as_deref(),
        Some(stolen.as_str()),
        "the synced folder keeps its id",
    );
    assert_ne!(
        id_line(copy_yaml, &dup).as_deref(),
        Some(stolen.as_str()),
        "the earlier-sorting folder copy is re-IDed",
    );
}

#[test]
fn ident_paths_seeds_live_idents_only() {
    use kalem_sync_engine::model::{B3, DeviceId, Ident, Key, Stamp, Version};
    use kalem_sync_engine::state::{Base, Entry, SyncState};
    use std::collections::{BTreeMap, BTreeSet};

    fn key(first: char) -> Key {
        Key::parse(&format!("f/{first}{}", "a".repeat(25))).expect("a key")
    }
    fn entry(path: &str, ident: Option<&str>, base: Base) -> Entry {
        Entry {
            path: path.to_owned(),
            version: Version::new("1".to_owned()),
            stamp: Stamp {
                counter: 1,
                device: DeviceId::parse("bbbbbbbb").expect("a device"),
            },
            base,
            ident: ident.and_then(Ident::parse),
            sealed_size: None,
        }
    }
    let live = Base::Live {
        blake3: B3::of(b"live"),
        size: 4,
    };
    let state = SyncState {
        device: DeviceId::parse("aaaaaaaa").expect("a device"),
        lamport: 0,
        lease: 64,
        cursor: None,
        entries: BTreeMap::from([
            (
                key('a'),
                entry("manuscript/ch1/a.md", Some("a1id0001"), live),
            ),
            (
                key('b'),
                entry("manuscript/ch1/gone.md", Some("g0ne0002"), Base::Tomb),
            ),
            (
                key('c'),
                entry(
                    "research/note.md",
                    None,
                    Base::Live {
                        blake3: B3::of(b"plain"),
                        size: 5,
                    },
                ),
            ),
        ]),
        pending: BTreeMap::new(),
        applying: BTreeMap::new(),
        strays: BTreeMap::new(),
        parked: BTreeMap::new(),
        pause: None,
        bulk_keep: BTreeSet::new(),
        opaque_hold: BTreeSet::new(),
        first_sync: None,
        first_sync_cleanup: Default::default(),
        remote_missing: Default::default(),
        adopted_reports: BTreeMap::new(),
        eol_forms: BTreeMap::new(),
        activity: Default::default(),
        history: Default::default(),
        provisional: false,
    };
    let map = ident_paths(&state);
    assert_eq!(
        map,
        BTreeMap::from([("a1id0001".to_string(), "manuscript/ch1/a.md".to_string())]),
        "only the live ident seeds: {map:?}",
    );
}

#[test]
fn a_synced_book_s_adoption_line_shows_no_name_or_id() {
    let rel = "manuscript/AdoptPlantQ9.md";
    let (_t, root) = copy_fixture("en-id");
    put(&root, rel, "Tanpa id.\n");
    let synced = Project::open_env_seeded(
        Arc::new(StdFs),
        &root,
        &|_| None,
        false,
        Opaque::new(),
        std::collections::BTreeMap::new(),
    )
    .unwrap();
    let id = id_line(rel, &std::fs::read(root.join(rel)).unwrap()).expect("adopted");
    let lines: Vec<String> = crate::core::captured_log()
        .into_iter()
        .filter(|line| line.starts_with("adopted "))
        .collect();
    assert!(
        lines
            .iter()
            .any(|line| line.contains(&crate::core::shown::path(rel))),
        "the adoption is logged by its shape: {lines:?}"
    );
    for line in &lines {
        assert!(
            !line.contains("AdoptPlantQ9") && !line.contains(&id),
            "{line}"
        );
    }
    drop(synced);
    let plain_rel = "manuscript/AdoptPlainQ9.md";
    let (_t2, root2) = copy_fixture("en-id");
    put(&root2, plain_rel, "Tanpa id.\n");
    let plain = Project::open(&root2).unwrap();
    assert!(
        crate::core::captured_log()
            .iter()
            .any(|line| line.starts_with("adopted ") && line.contains("AdoptPlainQ9")),
        "a plain open names the file as before"
    );
    drop(plain);
}

fn open_synced(root: &Path) -> Project {
    Project::open_env_seeded(
        Arc::new(StdFs),
        root,
        &|_| None,
        false,
        Opaque::new(),
        std::collections::BTreeMap::new(),
    )
    .unwrap()
}

#[cfg(unix)]
fn planted_root(plant: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let (tmp, root) = copy_fixture("en-id");
    let moved = tmp.path().join(format!("{plant}-book"));
    std::fs::rename(&root, &moved).unwrap();
    (tmp, moved)
}

fn lines_from(from: usize, start: &str) -> Vec<String> {
    crate::core::captured_log()[from..]
        .iter()
        .filter(|line| line.starts_with(start))
        .cloned()
        .collect()
}

#[test]
fn a_book_awaiting_its_first_sync_writes_no_missing_folder_file() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("kitab");
    Project::create(&root, "Kitab").unwrap().close().unwrap();
    let folder_file = root.join("manuscript/_folder.yaml");
    std::fs::remove_file(&folder_file).unwrap();
    let mut p = open_synced(&root);
    p.shared().set_awaits_first_sync(true);
    let parent = p.binder_tree().unwrap().manuscript.id.clone();
    let made = p
        .node_create(
            &parent,
            crate::core::model::NodeKind::Doc,
            "Catatan",
            None,
            None,
        )
        .unwrap();
    assert!(!folder_file.exists(), "no missing folder file is written");
    let tree = p.binder_tree().unwrap();
    assert!(
        tree.manuscript.children.iter().any(|c| c.id == made.id),
        "the scene stands in memory"
    );
    let sub = p
        .node_create(
            &parent,
            crate::core::model::NodeKind::Folder,
            "Bab",
            None,
            None,
        )
        .unwrap();
    let sub_path = p
        .binder_tree()
        .unwrap()
        .manuscript
        .children
        .iter()
        .find(|c| c.id == sub.id)
        .unwrap()
        .path
        .clone();
    std::fs::remove_file(root.join(&sub_path).join("_folder.yaml")).ok();
    p.node_create(
        &sub.id,
        crate::core::model::NodeKind::Doc,
        "Adegan",
        None,
        None,
    )
    .unwrap();
    assert!(
        !root.join(&sub_path).join("_folder.yaml").exists(),
        "nor in a subfolder"
    );
    p.shared().set_awaits_first_sync(false);
    p.node_create(
        &parent,
        crate::core::model::NodeKind::Doc,
        "Lagi",
        None,
        None,
    )
    .unwrap();
    assert!(
        folder_file.exists(),
        "once released, the next change writes it"
    );
    p.close().unwrap();
}

#[cfg(unix)]
#[test]
fn a_synced_book_s_reload_lines_show_no_name() {
    use std::os::unix::fs::PermissionsExt;
    let (_tmp, root) = planted_root("PlantRootQ7");
    put(
        &root,
        "research/PlantResQ7/note.md",
        "---\nid: plres001\n---\nx\n",
    );
    put(&root, ".kalem/revisions/r1/x.md", "x\n");
    let p = open_synced(&root);
    let from = crate::core::captured_log().len();
    let mode = |path: &Path, m: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(m)).unwrap();
    };
    std::fs::write(root.join("kalem.yaml"), "id: [PlantYmlQ7\n").unwrap();
    std::fs::write(root.join("collections.yaml"), "- [PlantColQ7\n").unwrap();
    put(
        &root,
        "codex/characters/PlantCdxQ7.md",
        "---\nid: plcdx001\ntitle: Tokoh\ntint: PlantTintQ7\n---\n",
    );
    mode(&root.join("research/PlantResQ7"), 0o000);
    mode(&root.join(".kalem/revisions"), 0o000);
    p.external_changed(&[
        root.join("kalem.yaml"),
        root.join("collections.yaml"),
        root.join("codex/characters/PlantCdxQ7.md"),
        root.join("research/PlantResQ7/note.md"),
        root.join(".kalem/revisions/r1/x.md"),
    ]);
    mode(&root.join("research/PlantResQ7"), 0o755);
    mode(&root.join(".kalem/revisions"), 0o755);
    p.external_changed(&[root.join("codex/characters/PlantCdxQ7.md")]);
    let lines: Vec<String> = crate::core::captured_log()[from..].to_vec();
    for plant in [
        "PlantRootQ7",
        "PlantYmlQ7",
        "PlantColQ7",
        "PlantResQ7",
        "PlantCdxQ7",
        "PlantTintQ7",
    ] {
        for line in &lines {
            assert!(!line.contains(plant), "{plant} in: {line}");
        }
    }
    assert!(
        !lines_from(from, "kalem.yaml not reloaded: ").is_empty(),
        "{lines:?}"
    );
    assert!(
        !lines_from(from, "collections.yaml").is_empty(),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("research/") && l.contains(" not listed: ")),
        "{lines:?}"
    );
    assert!(
        !lines_from(from, "revisions not listed: ").is_empty(),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.ends_with("Codex reading warnings")),
        "{lines:?}"
    );
    p.close().unwrap();
}

#[test]
fn a_synced_book_s_big_file_line_shows_no_name() {
    let (tmp, root) = copy_fixture("en-id");
    let big = root.join("research/PlantBigQ7.pdf");
    std::fs::create_dir_all(big.parent().unwrap()).unwrap();
    std::fs::File::create(&big)
        .unwrap()
        .set_len(crate::core::git::MAX_FILE + 1)
        .unwrap();
    let mut p = open_synced(&root);
    let mut cfg = crate::core::project::HistoryConfig::new(tmp.path().join("repos"));
    cfg.worker = false;
    cfg.env = Arc::new(|_| None);
    cfg.windows = false;
    p.set_history(cfg);
    let from = crate::core::captured_log().len();
    let _ = p.history_checkpoint(crate::core::model::CheckpointReason::Manual);
    let lines = lines_from(from, "research/");
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("is over 20 MB: not kept in history")),
        "the line is logged: {lines:?}"
    );
    for line in crate::core::captured_log()[from..].iter() {
        assert!(!line.contains("PlantBigQ7"), "{line}");
    }
    p.close().unwrap();
}

fn held_book_with_bare_folder() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    Project,
    String,
    String,
) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("kitab");
    let mut p = Project::create(&root, "Kitab").unwrap();
    let parent = p.binder_tree().unwrap().manuscript.id.clone();
    let sub = p
        .node_create(
            &parent,
            crate::core::model::NodeKind::Folder,
            "Bab",
            None,
            None,
        )
        .unwrap();
    p.close().unwrap();
    let sub_path = open_synced(&root)
        .binder_tree()
        .unwrap()
        .manuscript
        .children
        .iter()
        .find(|c| c.id == sub.id)
        .unwrap()
        .path
        .clone();
    std::fs::remove_file(root.join(&sub_path).join("_folder.yaml")).unwrap();
    let p = open_synced(&root);
    p.shared().set_awaits_first_sync(true);
    let id = p
        .binder_tree()
        .unwrap()
        .manuscript
        .children
        .iter()
        .find(|c| c.path == sub_path)
        .unwrap()
        .id
        .clone();
    let _ = sub;
    (tmp, root, p, id, sub_path)
}

#[test]
fn a_folder_edit_under_the_hold_waits_with_no_path() {
    let (_tmp, root, mut p, sub, sub_path) = held_book_with_bare_folder();
    let err = p.node_rename(&sub, "Bab Satu").unwrap_err();
    let ipc: crate::core::IpcError = err.into();
    assert_eq!(ipc.kind, crate::core::error::ErrorKind::Busy);
    assert_eq!(ipc.message, crate::core::project::FIRST_SYNC_WAIT);
    assert!(!ipc.message.contains(&*root.to_string_lossy()));
    assert!(!root.join(&sub_path).join("_folder.yaml").exists());
    p.close().unwrap();
}

#[test]
fn trash_and_restore_of_a_bare_folder_complete_under_the_hold() {
    let (_tmp, root, mut p, sub, sub_path) = held_book_with_bare_folder();
    let order = || std::fs::read_to_string(root.join("manuscript/_folder.yaml")).unwrap();
    let listed = |p: &Project| {
        p.binder_tree()
            .unwrap()
            .manuscript
            .children
            .iter()
            .any(|c| c.id == sub)
    };
    let before = order();
    assert!(listed(&p));
    p.node_trash(&sub).expect("the trash completes");
    assert!(!root.join(&sub_path).exists(), "moved");
    assert!(!listed(&p));
    let trashed_order = order();
    assert_ne!(trashed_order, before, "the parent's order step ran");
    let tree = p.binder_tree().unwrap();
    assert!(tree.trash.iter().any(|n| n.id == sub), "in the trash");
    let trashed = tree
        .trash
        .iter()
        .find(|n| n.id == sub)
        .unwrap()
        .path
        .clone();
    assert!(!root.join(&trashed).join("_folder.yaml").exists());
    p.node_restore(&sub).expect("the restore completes");
    assert!(listed(&p), "back in the binder");
    assert_ne!(order(), trashed_order, "the parent's order step ran again");
    let back = p
        .binder_tree()
        .unwrap()
        .manuscript
        .children
        .iter()
        .find(|c| c.id == sub)
        .map(|c| c.path.clone())
        .expect("restored");
    assert!(!root.join(&back).join("_folder.yaml").exists());
    p.close().unwrap();
}

#[cfg(unix)]
#[test]
fn a_synced_book_s_collections_stats_and_history_lines_show_no_name() {
    let (tmp, root) = planted_root("PlantRootQ8");
    let from = crate::core::captured_log().len();
    let mut p = open_synced(&root);
    std::fs::write(
        root.join("collections.yaml"),
        "- id: PlantColIdQ8\n  title: x\n  kind: PlantKindQ8\n",
    )
    .unwrap();
    p.external_changed(&[root.join("collections.yaml")]);
    let repos = tmp.path().join("PlantReposQ8").join("repos");
    let id = p.snapshot().unwrap().project.id;
    std::fs::create_dir_all(repos.join(format!("{id}.git"))).unwrap();
    std::fs::write(repos.join(format!("{id}.git")).join("HEAD"), b"PlantHeadQ8").unwrap();
    let mut cfg = crate::core::project::HistoryConfig::new(repos);
    cfg.worker = false;
    cfg.env = Arc::new(|_| None);
    cfg.windows = false;
    p.set_history(cfg);
    p.set_device("devq8");
    let parent = p.binder_tree().unwrap().manuscript.id.clone();
    let made = p
        .node_create(
            &parent,
            crate::core::model::NodeKind::Doc,
            "Adegan",
            None,
            None,
        )
        .unwrap();
    std::fs::create_dir_all(root.join(".kalem")).unwrap();
    let _ = std::fs::remove_dir_all(root.join(".kalem/stats"));
    std::fs::write(root.join(".kalem/stats"), b"x").unwrap();
    let read = p.doc_read(&made.id).unwrap();
    p.doc_write(&made.id, "Satu dua tiga.\n", &read.hash)
        .unwrap();
    p.close().unwrap();
    let lines: Vec<String> = crate::core::captured_log()[from..].to_vec();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("collections.yaml: an entry of an unknown kind")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("history not available: ")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("stats rows not written to ")),
        "{lines:?}"
    );
    for plant in [
        "PlantRootQ8",
        "PlantColIdQ8",
        "PlantKindQ8",
        "PlantReposQ8",
        "PlantHeadQ8",
    ] {
        for line in &lines {
            assert!(!line.contains(plant), "{plant} in: {line}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_synced_book_s_trash_and_research_keep_lines_show_no_name() {
    let (tmp, root) = planted_root("PlantRootQ9");
    let mut p = open_synced(&root);
    let mut cfg = crate::core::project::HistoryConfig::new(tmp.path().join("repos"));
    cfg.worker = false;
    cfg.env = Arc::new(|_| None);
    cfg.windows = false;
    p.set_history(cfg);
    let research_rel = "research/PlantResearchQ9.pdf";
    let research_abs = root.join(research_rel);
    std::fs::create_dir_all(research_abs.parent().unwrap()).unwrap();
    std::fs::File::create(&research_abs)
        .unwrap()
        .set_len(crate::core::git::MAX_FILE + 1)
        .unwrap();
    let parent = p.binder_tree().unwrap().manuscript.id.clone();
    let folder = p
        .node_create(
            &parent,
            crate::core::model::NodeKind::Folder,
            "PlantFolderQ9",
            None,
            None,
        )
        .unwrap();
    p.node_trash(&folder.id).unwrap();
    let trash_dir = std::fs::read_dir(root.join("trash"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|path| path.is_dir())
        .expect("trashed folder on disk");
    let big_trashed = trash_dir.join("PlantTrashQ9.pdf");
    std::fs::File::create(&big_trashed)
        .unwrap()
        .set_len(crate::core::git::MAX_FILE + 1)
        .unwrap();
    let from = crate::core::captured_log().len();
    p.research_remove(research_rel).unwrap();
    p.trash_delete(&folder.id).unwrap();
    let lines = crate::core::captured_log_for(from, &[std::thread::current().id()]);
    let kept_lines: Vec<&String> = lines
        .iter()
        .filter(|l| l.contains("isn't in History: kept as "))
        .collect();
    assert_eq!(kept_lines.len(), 2, "{lines:?}");
    for plant in [
        "PlantRootQ9",
        "PlantResearchQ9",
        "PlantFolderQ9",
        "PlantTrashQ9",
    ] {
        for line in &lines {
            assert!(!line.contains(plant), "{plant} in: {line}");
        }
    }
    p.close().unwrap();
}
