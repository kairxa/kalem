use serde_json::Value;

use super::*;
use crate::core::fs::StdFs;
use crate::core::model::{
    BinderNode, BinderTree, CheckpointReason, ConflictFileKind, ConflictSource, DiffGranularity,
    DiffOpKind, NodeKind, Resolution, VersionKind, WriteResult,
};
use crate::core::project::conflicts::detect;
use crate::core::project::{Disk, HistoryConfig};
use crate::core::watch::CoreEvent;

const ROOFTOP: &str = "r8w1n0te";
const ROOFTOP_PATH: &str = "manuscript/kedatangan/rooftop.md";
const STASIUN: &str = "k7f3q2xd";
const NOW: &str = "2026-10-22T21:14:00+07:00";
const KEDATANGAN: &str = "c2m9v4pa";

fn node<'a>(tree: &'a BinderTree, id: &str) -> &'a BinderNode {
    fn find<'a>(n: &'a BinderNode, id: &str) -> Option<&'a BinderNode> {
        if n.id == id {
            return Some(n);
        }
        n.children.iter().find_map(|c| find(c, id))
    }
    find(&tree.manuscript, id).unwrap_or_else(|| panic!("no node {id}"))
}

fn contract() -> Value {
    let text = std::fs::read_to_string(fixture_dir("contract/conflicts.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn with_id(path: &str, id: Option<&str>) -> String {
    match (path.ends_with(".md"), id) {
        (true, Some(id)) => format!("---\nid: {id}\ntitle: X\n---\nBody.\n"),
        (true, None) => "Body.\n".into(),
        (false, Some(id)) => format!("id: {id}\ntitle: X\n"),
        (false, None) => "- {id: c1, name: Hujan}\n".into(),
    }
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[test]
fn every_detection_case_matches() {
    let c = contract();
    for case in c["cases"].as_array().unwrap() {
        let name = &case["name"];
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for s in case["siblings"].as_array().unwrap() {
            let s = s.as_str().unwrap();
            put(root, s, &with_id(s, Some("k7f3q2xd")));
        }
        let path = case["path"].as_str().unwrap();
        let copy_id = match case["same_id"].as_bool() {
            Some(true) => Some("k7f3q2xd"),
            Some(false) => Some("zz9zz9zz"),
            None => None,
        };
        put(root, path, &with_id(path, copy_id));
        let mut disk = Disk::new(Arc::new(StdFs), root);
        disk.onedrive = case["onedrive"].as_bool().unwrap_or(true);
        let got = detect(&disk, path).map(
            |(source, original)| serde_json::json!({ "source": source, "original": original }),
        );
        assert_eq!(got.unwrap_or(Value::Null), case["expect"], "{name}");
    }
}

#[test]
fn our_own_copies_are_listed() {
    let c = contract();
    let (_t, root) = copy_fixture("en-id");
    for o in c["ours"].as_array().unwrap() {
        put(
            &root,
            &format!(".kalem/conflicts/{}", o["file"].as_str().unwrap()),
            "Theirs.\n",
        );
    }
    let p = open(&root);
    let list = p.conflicts_list().unwrap();
    assert_eq!(list.len(), 2);
    for o in c["ours"].as_array().unwrap() {
        let info = list
            .iter()
            .find(|i| i.id == o["file"].as_str().unwrap())
            .unwrap();
        assert_eq!(
            info.doc_id.as_deref(),
            o["doc_id"].as_str(),
            "{}",
            o["name"]
        );
        assert_eq!(serde_json::to_value(info.source).unwrap(), o["source"]);
        assert_eq!(info.kind, ConflictFileKind::Doc);
    }
    let rooftop = list
        .iter()
        .find(|i| i.doc_id.as_deref() == Some(STASIUN))
        .unwrap();
    assert_eq!(rooftop.title, "Stasiun Gambir");
    assert_eq!(rooftop.path, "manuscript/kedatangan/stasiun.md");
    let gone = list
        .iter()
        .find(|i| i.doc_id.as_deref() == Some("m4ta8ke1"))
        .unwrap();
    assert_eq!(
        (gone.path.as_str(), gone.title.as_str()),
        ("", "駅のホーム")
    );
}

#[test]
fn a_doc_write_conflict_copy_is_listed_as_kalem() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let (tx, rx) = std::sync::mpsc::channel();
    p.set_sink(Arc::new(move |event| {
        if matches!(
            event,
            CoreEvent::Conflicts(_) | CoreEvent::ConflictArrival(_)
        ) {
            let _ = tx.send(event);
        }
    }));
    let d = p.doc_read(ROOFTOP).unwrap();
    let text = std::fs::read_to_string(root.join(ROOFTOP_PATH)).unwrap();
    std::fs::write(root.join(ROOFTOP_PATH), text.replace("hummed", "buzzed")).unwrap();
    let r = p.doc_write(ROOFTOP, "Mine.\n", &d.hash).unwrap();
    let WriteResult::Conflict { saved_to, .. } = r else {
        panic!("{r:?}")
    };
    let list = p.conflicts_list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(format!(".kalem/conflicts/{}", list[0].id), saved_to);
    assert_eq!(list[0].source, ConflictSource::Kalem);
    assert_eq!(list[0].doc_id.as_deref(), Some(ROOFTOP));
    let row = serde_json::to_value(&list[0]).unwrap();
    assert_eq!(row["owner"], "other");
    assert_eq!(row["cause"], "clash");
    let wait = std::time::Duration::from_secs(5);
    let CoreEvent::Conflicts(event_list) = rx.recv_timeout(wait).unwrap() else {
        panic!("a conflicting save did not publish the M3 list")
    };
    assert_eq!(event_list, list);
    let CoreEvent::ConflictArrival(arrival) = rx.recv_timeout(wait).unwrap() else {
        panic!("a conflicting save did not publish a fresh arrival")
    };
    assert_eq!(arrival.fresh, list);
    assert_eq!(arrival.list.conflicts, list);
}

fn syncthing_copy(root: &Path) -> String {
    let rel = "manuscript/kedatangan/rooftop.sync-conflict-20261022-101500-ABCDEFG.md".to_string();
    let text = std::fs::read_to_string(root.join(ROOFTOP_PATH))
        .unwrap()
        .replace("title: The Rooftop", "title: The Roof")
        .replace("The city hummed below them.", "The city slept below them.");
    put(root, &rel, &text);
    rel
}

fn opened_at(root: &Path) -> (Project, ManualClock) {
    let mut p = open(root);
    let clock = ManualClock::new(NOW);
    p.set_clock(clock.clock());
    (p, clock)
}

fn opened_in_onedrive(root: &Path) -> (Project, ManualClock) {
    let one = root.parent().unwrap().to_string_lossy().into_owned();
    let env = move |k: &str| (k == "OneDrive").then(|| one.clone());
    let mut p = Project::open_env(Arc::new(StdFs), root, &env, false).unwrap();
    let clock = ManualClock::new(NOW);
    p.set_clock(clock.clock());
    (p, clock)
}

#[test]
fn copies_found_on_open_are_moved_aside_and_reported() {
    let (_t, root) = copy_fixture("en-id");
    let before = open(&root).binder_tree().unwrap();
    let copy = syncthing_copy(&root);
    put(
        &root,
        "kalem (conflicted copy 2026-10-22).yaml",
        "format: 1\nid: p3x8c1qe\ntitle: Bintang\n",
    );
    let mut p = open(&root);
    assert_eq!(
        outline(&p.binder_tree().unwrap()),
        outline(&before),
        "nothing adopted"
    );
    assert!(!root.join(&copy).exists());
    let list = p.conflicts_list().unwrap();
    let mut got: Vec<(ConflictSource, &str, ConflictFileKind)> = list
        .iter()
        .map(|i| (i.source, i.path.as_str(), i.kind))
        .collect();
    got.sort_by_key(|g| g.1);
    assert_eq!(
        got,
        [
            (
                ConflictSource::Dropbox,
                "kalem.yaml",
                ConflictFileKind::Project
            ),
            (
                ConflictSource::Syncthing,
                ROOFTOP_PATH,
                ConflictFileKind::Doc
            ),
        ]
    );
    let scene = list
        .iter()
        .find(|i| i.kind == ConflictFileKind::Doc)
        .unwrap();
    assert_eq!(scene.doc_id.as_deref(), Some(ROOFTOP));
    assert!(scene.id.starts_with("rooftop.syncthing.") && scene.id.ends_with(".theirs.md"));
    let sidecar: Value = serde_json::from_slice(
        &std::fs::read(root.join(format!(".kalem/conflicts/{}.json", scene.id))).unwrap(),
    )
    .unwrap();
    assert_eq!(sidecar["path"], ROOFTOP_PATH);
    assert_eq!(sidecar["source"], "syncthing");
    assert_eq!(sidecar["cause"], "clash");
    assert!(sidecar.get("owner").is_none());
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    p.start_watching(Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    }));
    match rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap() {
        CoreEvent::Conflicts(l) => assert_eq!(l, list),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_watcher_moves_copies_of_all_three_clients_aside() {
    let (_t, root) = copy_fixture("en-id");
    let (p, clock) = opened_in_onedrive(&root);
    let before = outline(&p.binder_tree().unwrap());
    let folder = std::fs::read_to_string(root.join("manuscript/kedatangan/_folder.yaml")).unwrap();
    let scene = std::fs::read_to_string(root.join(ROOFTOP_PATH)).unwrap();
    let copies = [
        (
            "manuscript/kedatangan/rooftop.sync-conflict-20261022-101500-ABCDEFG.md",
            scene.replace("hummed", "slept"),
            ConflictSource::Syncthing,
        ),
        (
            "manuscript/kedatangan/_folder (Kai's conflicted copy 2026-10-22).yaml",
            folder.replace("Kedatangan", "Tiba"),
            ConflictSource::Dropbox,
        ),
        (
            "manuscript/kedatangan/rooftop-DESKTOP-AB12CD3.md",
            scene.replace("hummed", "roared"),
            ConflictSource::Onedrive,
        ),
        (
            "kalem-LAPTOP7.yaml",
            std::fs::read_to_string(root.join("kalem.yaml"))
                .unwrap()
                .replace("Bintang", "Bulan"),
            ConflictSource::Onedrive,
        ),
        (
            "manuscript/kedatangan/_folder.sync-conflict-20261022-101501.yaml",
            folder.replace("revised", "done"),
            ConflictSource::Syncthing,
        ),
    ];
    for (i, (rel, text, source)) in copies.iter().enumerate() {
        clock.set(&format!("2026-10-22T21:1{i}:00+07:00"));
        put(&root, rel, text);
        let events = p.handle_fs_events(&[root.join(rel)]);
        let [
            CoreEvent::Conflicts(list),
            CoreEvent::ConflictArrival(arrival),
        ] = events.as_slice()
        else {
            panic!("{rel}: {events:?}")
        };
        assert_eq!(list.len(), i + 1, "{rel}");
        assert_eq!(arrival.list.conflicts, *list);
        assert_eq!(arrival.list.sequence as usize, i + 1);
        assert_eq!(arrival.fresh, list[i..]);
        assert_eq!(list.last().unwrap().source, *source, "{rel}: oldest first");
        assert_eq!(
            list.last().unwrap().found_at,
            format!("2026-10-22T21:1{i}:00+07:00")
        );
        assert!(!root.join(rel).exists(), "{rel} moved aside");
        assert_eq!(
            outline(&p.binder_tree().unwrap()),
            before,
            "{rel} not adopted"
        );
    }
    let moved: Vec<PathBuf> = files(&root)
        .into_keys()
        .filter(|k| k.starts_with(".kalem/conflicts/"))
        .map(|k| root.join(k))
        .collect();
    assert_eq!(moved.len(), 10, "five copies, five sidecars");
    assert_eq!(p.handle_fs_events(&moved), []);
    put(
        &root,
        "manuscript/kedatangan/notes-DRAFT.md",
        "---\nid: n0tesdr1\ntitle: Notes\n---\nKept.\n",
    );
    let events = p.handle_fs_events(&[root.join("manuscript/kedatangan/notes-DRAFT.md")]);
    assert!(!events.iter().any(|e| matches!(e, CoreEvent::Conflicts(_))));
    assert!(p.doc_read("n0tesdr1").is_ok());
    for rel in ["research/report.pdf", "research/report-FINAL.pdf"] {
        put(&root, rel, "%PDF-1.4\n");
    }
    let events = p.handle_fs_events(&[root.join("research/report-FINAL.pdf")]);
    assert!(!events.iter().any(|e| matches!(e, CoreEvent::Conflicts(_))));
    assert!(root.join("research/report-FINAL.pdf").exists());
}

#[test]
fn onedrive_names_outside_onedrive_are_not_conflicts() {
    let (_t, root) = copy_fixture("en-id");
    for rel in ["research/map.png", "research/map-V2.png"] {
        put(&root, rel, "png");
    }
    let scene = std::fs::read_to_string(root.join(ROOFTOP_PATH)).unwrap();
    let lookalike = "manuscript/kedatangan/rooftop-DESKTOP-AB12CD3.md";
    put(&root, lookalike, &scene.replace("hummed", "roared"));
    let (p, _clock) = opened_at(&root);
    assert!(p.conflicts_list().unwrap().is_empty());
    assert!(root.join("research/map-V2.png").exists());
    assert!(
        root.join(lookalike).exists(),
        "adopted as a scene, as before M3"
    );
    put(&root, "research/notes-FINAL.txt", "x");
    put(&root, "research/notes.txt", "y");
    let events = p.handle_fs_events(&[root.join("research/notes-FINAL.txt")]);
    assert!(!events.iter().any(|e| matches!(e, CoreEvent::Conflicts(_))));
    assert!(root.join("research/notes-FINAL.txt").exists());
}

#[test]
fn read_compares_mine_with_theirs() {
    let (_t, root) = copy_fixture("en-id");
    syncthing_copy(&root);
    let (p, _clock) = opened_at(&root);
    let id = p.conflicts_list().unwrap()[0].id.clone();
    let d = p.conflict_read(&id, DiffGranularity::Word).unwrap();
    assert_eq!(
        d.mine.as_deref(),
        Some(p.doc_read(ROOFTOP).unwrap().body.as_str())
    );
    assert!(d.theirs.starts_with("The city slept below them."));
    let ops: Vec<(DiffOpKind, &str)> = d
        .diff
        .ops
        .iter()
        .filter(|o| o.kind != DiffOpKind::Equal)
        .map(|o| (o.kind, o.text.as_str()))
        .collect();
    assert_eq!(
        ops,
        [
            (DiffOpKind::Delete, "hummed"),
            (DiffOpKind::Insert, "slept")
        ]
    );
    assert_eq!(
        kind_of(p.conflict_read("nope", DiffGranularity::Word).unwrap_err()),
        "not_found"
    );
}

fn resolvable(root: &Path, repos: &Path) -> (Project, String) {
    syncthing_copy(root);
    let (mut p, _clock) = opened_at(root);
    with_history(&mut p, repos);
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    let id = p.conflicts_list().unwrap()[0].id.clone();
    (p, id)
}

#[test]
fn keep_mine_moves_the_copy_to_recovery() {
    let (t, root) = copy_fixture("en-id");
    let (mut p, id) = resolvable(&root, &t.path().join("repos"));
    let before = project_files(&root);
    let theirs = std::fs::read(root.join(".kalem/conflicts").join(&id)).unwrap();
    let versions = p.history_list(None).unwrap().len();
    let r = p.conflict_resolve(&id, &Resolution::Mine).unwrap();
    assert_eq!(
        (r.conflicts.len(), r.version.is_none(), r.changed.len()),
        (0, true, 0)
    );
    let moved: Vec<String> = changed(&before, &project_files(&root));
    assert_eq!(
        moved,
        [
            format!("-.kalem/conflicts/{id}"),
            format!("-.kalem/conflicts/{id}.json"),
            format!("+.kalem/recovery/{id}"),
        ],
        "the copy goes to recovery (never lost), its sidecar goes"
    );
    assert_eq!(
        std::fs::read(root.join(".kalem/recovery").join(&id)).unwrap(),
        theirs
    );
    assert_eq!(
        p.history_list(None).unwrap().len(),
        versions,
        "nothing pending: no version"
    );
    assert_eq!(
        kind_of(p.conflict_resolve(&id, &Resolution::Mine).unwrap_err()),
        "not_found"
    );
}

#[test]
fn take_theirs_keeps_the_id_checkpoints_first_and_makes_a_version() {
    let (t, root) = copy_fixture("en-id");
    let (mut p, id) = resolvable(&root, &t.path().join("repos"));
    let d = p.doc_read(STASIUN).unwrap();
    p.doc_write(STASIUN, "Ditulis.\n", &d.hash).unwrap();
    let copy = root.join(".kalem/conflicts").join(&id);
    let text = std::fs::read_to_string(&copy)
        .unwrap()
        .replace(ROOFTOP, "zz9zz9zz");
    std::fs::write(&copy, text).unwrap();
    let r = p.conflict_resolve(&id, &Resolution::Theirs).unwrap();
    let v = r.version.unwrap();
    assert_eq!(v.kind, VersionKind::Resolve);
    let list = p.history_list(None).unwrap();
    assert_eq!(list[0].id, v.id);
    assert_eq!(list[1].reason, Some(CheckpointReason::BeforeResolve));
    let d = p.doc_read(ROOFTOP).unwrap();
    assert!(d.body.starts_with("The city slept below them."));
    assert_eq!(d.meta.title, "The Roof");
    assert_eq!(r.changed.len(), 1);
    assert_eq!(
        (r.changed[0].id.as_str(), &r.changed[0].hash),
        (ROOFTOP, &d.hash)
    );
    assert!(r.conflicts.is_empty());
    assert!(
        !copy.exists()
            && !root
                .join(".kalem/conflicts")
                .join(format!("{id}.json"))
                .exists()
    );
    assert_eq!(p.handle_fs_events(&[root.join(ROOFTOP_PATH), copy]), []);
}

#[test]
fn merge_by_hand_writes_the_body_and_checks_yaml() {
    let (t, root) = copy_fixture("en-id");
    put(
        &root,
        "kalem.sync-conflict-20261022-101500.yaml",
        "format: 1\nid: p3x8c1qe\ntitle: Bulan\n",
    );
    let (mut p, _) = resolvable(&root, &t.path().join("repos"));
    let list = p.conflicts_list().unwrap();
    let scene = list
        .iter()
        .find(|i| i.kind == ConflictFileKind::Doc)
        .unwrap()
        .id
        .clone();
    let project = list
        .iter()
        .find(|i| i.kind == ConflictFileKind::Project)
        .unwrap()
        .id
        .clone();
    let front_before = {
        let b = std::fs::read(root.join(ROOFTOP_PATH)).unwrap();
        crate::core::project::frontmatter::split(&b).prefix.to_vec()
    };
    let r = p
        .conflict_resolve(
            &scene,
            &Resolution::Merged {
                text: "Merged by hand.\n".into(),
            },
        )
        .unwrap();
    assert_eq!(r.version.unwrap().kind, VersionKind::Resolve);
    assert_eq!(p.doc_read(ROOFTOP).unwrap().body, "Merged by hand.\n");
    let b = std::fs::read(root.join(ROOFTOP_PATH)).unwrap();
    assert_eq!(
        crate::core::project::frontmatter::split(&b).prefix,
        front_before.as_slice()
    );
    let before = project_files(&root);
    let bad = Resolution::Merged {
        text: "title: [unclosed\n".into(),
    };
    assert_eq!(
        kind_of(p.conflict_resolve(&project, &bad).unwrap_err()),
        "invalid"
    );
    assert_eq!(
        changed(&before, &project_files(&root)),
        Vec::<String>::new()
    );
    let good = Resolution::Merged {
        text: "format: 1\nid: p3x8c1qe\ntitle: Bulan Jatuh\n".into(),
    };
    let r = p.conflict_resolve(&project, &good).unwrap();
    assert!(r.conflicts.is_empty());
    assert_eq!(p.snapshot().unwrap().project.title, "Bulan Jatuh");
}

#[test]
fn a_copy_follows_its_scene_through_a_rename_and_never_hits_another() {
    let (t, root) = copy_fixture("en-id");
    let (mut p, id) = resolvable(&root, &t.path().join("repos"));
    let other_before = p.doc_read(STASIUN).unwrap().body;
    p.node_rename(ROOFTOP, "Roof").unwrap();
    p.node_rename_file(ROOFTOP).unwrap();
    let roof = node(&p.binder_tree().unwrap(), ROOFTOP).path.clone();
    assert_ne!(roof, ROOFTOP_PATH);
    let y = p
        .node_create(KEDATANGAN, NodeKind::Doc, "rooftop", None, None)
        .unwrap()
        .id;
    let y_path = node(&p.binder_tree().unwrap(), &y).path.clone();
    assert_eq!(y_path, ROOFTOP_PATH, "the new scene took the old file name");
    let y_body = p.doc_read(&y).unwrap().body;
    let info = p
        .conflicts_list()
        .unwrap()
        .into_iter()
        .find(|c| c.id == id)
        .unwrap();
    assert_eq!(info.doc_id.as_deref(), Some(ROOFTOP));
    assert_eq!(info.path, roof);
    let r = p.conflict_resolve(&id, &Resolution::Theirs).unwrap();
    assert_eq!(r.changed.len(), 1);
    assert_eq!(r.changed[0].id, ROOFTOP);
    assert!(
        p.doc_read(ROOFTOP)
            .unwrap()
            .body
            .contains("The city slept below them.")
    );
    assert_eq!(
        p.doc_read(&y).unwrap().body,
        y_body,
        "the other scene is untouched"
    );
    assert_eq!(p.doc_read(STASIUN).unwrap().body, other_before);
}

#[test]
fn folder_and_collections_copies_resolve() {
    let (t, root) = copy_fixture("en-id");
    put(
        &root,
        "collections.yaml",
        "- { id: picks, name: Picks, kind: manual, items: [k7f3q2xd] }\n",
    );
    let folder = std::fs::read_to_string(root.join("manuscript/kedatangan/_folder.yaml")).unwrap();
    put(
        &root,
        "manuscript/kedatangan/_folder.sync-conflict-20261022-101500.yaml",
        &folder.replace("order: [k7f3q2xd, r8w1n0te]", "order: [r8w1n0te, k7f3q2xd]"),
    );
    put(
        &root,
        "collections.sync-conflict-20261022-101500.yaml",
        "- { id: picks, name: Laptop picks, kind: manual, items: [r8w1n0te] }\n",
    );
    let (mut p, _) = resolvable(&root, &t.path().join("repos"));
    let list = p.conflicts_list().unwrap();
    let of = |k: ConflictFileKind| list.iter().find(|c| c.kind == k).unwrap().id.clone();
    let (folder_id, coll_id) = (
        of(ConflictFileKind::Folder),
        of(ConflictFileKind::Collections),
    );
    let order = |p: &Project| {
        let tree = p.binder_tree().unwrap();
        outline(&tree)
    };
    let before = order(&p);
    let r = p.conflict_resolve(&folder_id, &Resolution::Theirs).unwrap();
    assert_eq!(r.version.unwrap().kind, VersionKind::Resolve);
    assert_ne!(order(&p), before);
    let kids = |p: &Project| -> Vec<String> {
        let tree = p.binder_tree().unwrap();
        node(&tree, KEDATANGAN)
            .children
            .iter()
            .map(|c| c.id.clone())
            .collect()
    };
    assert_eq!(kids(&p), [ROOFTOP, STASIUN]);
    let before = project_files(&root);
    let bad = Resolution::Merged {
        text: "- { id: picks, name: [unclosed\n".into(),
    };
    assert_eq!(
        kind_of(p.conflict_resolve(&coll_id, &bad).unwrap_err()),
        "invalid"
    );
    assert_eq!(
        changed(&before, &project_files(&root)),
        Vec::<String>::new()
    );
    p.conflict_resolve(&coll_id, &Resolution::Theirs).unwrap();
    let names: Vec<String> = p
        .collections_list()
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(names, ["Laptop picks"]);
    assert!(
        p.conflicts_list()
            .unwrap()
            .iter()
            .all(|c| c.kind == ConflictFileKind::Doc)
    );
}

fn guarded_copy(root: &Path, target: &str, stored: &str, bytes: &[u8], parent: &str) {
    let file = format!(".kalem/conflicts/{stored}");
    let original = std::fs::read(root.join(target)).unwrap();
    let text = String::from_utf8(original).unwrap();
    let id = text
        .lines()
        .find_map(|line| line.strip_prefix("id: "))
        .unwrap();
    put(root, &file, std::str::from_utf8(bytes).unwrap());
    put(
        root,
        &format!("{file}.json"),
        &serde_json::json!({
            "path": target, "id": id, "parent_id": parent, "source": "kalem-sync", "found_at": NOW
        })
        .to_string(),
    );
}

fn compare(p: &Project, id: &str) -> crate::core::model::ConflictCompare {
    let instance = p.snapshot().unwrap().open.unwrap().instance;
    p.shared()
        .conflict_compare(&instance, id, DiffGranularity::Word)
        .unwrap()
}

fn choose(
    p: &Project,
    c: &crate::core::model::ConflictCompare,
    resolution: Resolution,
) -> crate::core::model::ConflictOutcome {
    p.shared()
        .conflict_choose(&c.instance, &c.detail.info.id, &c.revision, &resolution)
}

const GUARDED_SCENE: &str = "scene.kalem-sync.1.theirs.md";
const GUARDED_FOLDER: &str = "folder.kalem-sync.1.theirs.yaml";
const FOLDER_PATH: &str = "manuscript/kedatangan/_folder.yaml";
const SAVED_SCENE: &str = "---\nid: r8w1n0te\ntitle: Saved\n---\nSaved words.\n";

#[test]
fn a_prepared_choice_can_only_finish_its_exact_plan_or_be_discarded() {
    use crate::core::fs::fault::FaultFs;
    use crate::core::model::{ConflictOutcome, ConflictRefusal};
    use std::sync::atomic::Ordering::SeqCst;

    for discard in [false, true] {
        let (_t, root) = copy_fixture("en-id");
        let before = std::fs::read(root.join(ROOFTOP_PATH)).unwrap();
        guarded_copy(
            &root,
            ROOFTOP_PATH,
            GUARDED_SCENE,
            SAVED_SCENE.as_bytes(),
            KEDATANGAN,
        );
        let fs = Arc::new(FaultFs::default());
        let p = open_with(fs.clone(), &root);
        let initial = compare(&p, GUARDED_SCENE);
        fs.ok_renames.store(3, SeqCst);
        fs.fail_renames.store(5, SeqCst);
        assert!(matches!(
            choose(&p, &initial, Resolution::Theirs),
            ConflictOutcome::Refused {
                reason: ConflictRefusal::Retry,
                ..
            }
        ));
        let prepared = compare(&p, GUARDED_SCENE);
        assert_eq!(prepared.pending_resolution, Some(Resolution::Theirs));
        assert!(!prepared.cleanup_pending);
        let shared = p.shared();
        assert!(matches!(
            shared.conflict_finish(
                &prepared.instance,
                GUARDED_SCENE,
                &prepared.revision,
                &Resolution::Mine
            ),
            ConflictOutcome::Refused {
                reason: ConflictRefusal::Stale,
                ..
            }
        ));
        assert!(
            shared
                .conflict_discard(
                    &prepared.instance,
                    GUARDED_SCENE,
                    &prepared.revision,
                    &Resolution::Mine
                )
                .is_err()
        );
        assert_eq!(std::fs::read(root.join(ROOFTOP_PATH)).unwrap(), before);

        if discard {
            let fresh = shared
                .conflict_discard(
                    &prepared.instance,
                    GUARDED_SCENE,
                    &prepared.revision,
                    &Resolution::Theirs,
                )
                .unwrap();
            assert_eq!(fresh.detail, prepared.detail);
            assert!(fresh.pending_resolution.is_none());
            assert!(matches!(
                shared.conflict_finish(
                    &prepared.instance,
                    GUARDED_SCENE,
                    &prepared.revision,
                    &Resolution::Theirs
                ),
                ConflictOutcome::Refused {
                    reason: ConflictRefusal::Stale,
                    ..
                }
            ));
            assert_eq!(std::fs::read(root.join(ROOFTOP_PATH)).unwrap(), before);
            assert!(matches!(
                choose(&p, &fresh, Resolution::Mine),
                ConflictOutcome::Applied { .. }
            ));
        } else {
            assert!(matches!(
                shared.conflict_finish(
                    &prepared.instance,
                    GUARDED_SCENE,
                    &prepared.revision,
                    &Resolution::Theirs
                ),
                ConflictOutcome::Applied { .. }
            ));
            assert_eq!(
                std::fs::read(root.join(ROOFTOP_PATH)).unwrap(),
                SAVED_SCENE.as_bytes()
            );
        }
    }
}

#[test]
fn a_changed_base_refuses_finish_even_with_the_latest_revision() {
    use crate::core::fs::fault::FaultFs;
    use crate::core::model::{ConflictOutcome, ConflictRefusal};
    use std::sync::atomic::Ordering::SeqCst;

    let (_t, root) = copy_fixture("en-id");
    guarded_copy(
        &root,
        ROOFTOP_PATH,
        GUARDED_SCENE,
        SAVED_SCENE.as_bytes(),
        KEDATANGAN,
    );
    let fs = Arc::new(FaultFs::default());
    let p = open_with(fs.clone(), &root);
    let initial = compare(&p, GUARDED_SCENE);
    fs.ok_renames.store(3, SeqCst);
    fs.fail_renames.store(5, SeqCst);
    assert!(matches!(
        choose(&p, &initial, Resolution::Theirs),
        ConflictOutcome::Refused {
            reason: ConflictRefusal::Retry,
            ..
        }
    ));
    let prepared = compare(&p, GUARDED_SCENE);
    assert!(prepared.pending_finishable);
    let target = root.join(ROOFTOP_PATH);
    let mut edited = std::fs::read(&target).unwrap();
    edited.extend_from_slice(b"\nNew words after preparation.\n");
    std::fs::write(&target, &edited).unwrap();

    let fresh = compare(&p, GUARDED_SCENE);
    assert_ne!(fresh.revision, prepared.revision);
    assert_eq!(fresh.pending_resolution, Some(Resolution::Theirs));
    assert!(!fresh.pending_finishable);
    let shared = p.shared();
    for revision in [&prepared.revision, &fresh.revision] {
        assert!(matches!(
            shared.conflict_finish(
                &fresh.instance,
                GUARDED_SCENE,
                revision,
                &Resolution::Theirs
            ),
            ConflictOutcome::Refused {
                reason: ConflictRefusal::Stale,
                ..
            }
        ));
        assert_eq!(std::fs::read(&target).unwrap(), edited);
    }
    assert!(
        shared
            .conflict_discard(
                &fresh.instance,
                GUARDED_SCENE,
                &prepared.revision,
                &Resolution::Theirs
            )
            .is_err()
    );
    let discarded = shared
        .conflict_discard(
            &fresh.instance,
            GUARDED_SCENE,
            &fresh.revision,
            &Resolution::Theirs,
        )
        .unwrap();
    assert!(discarded.pending_resolution.is_none());
    assert!(matches!(
        shared.conflict_finish(
            &fresh.instance,
            GUARDED_SCENE,
            &discarded.revision,
            &Resolution::Theirs
        ),
        ConflictOutcome::Refused {
            reason: ConflictRefusal::Stale,
            ..
        }
    ));
    assert_eq!(std::fs::read(&target).unwrap(), edited);
}

#[test]
fn legacy_choices_can_replace_a_prepared_plan_after_a_busy_rename() {
    use crate::core::fs::fault::FaultFs;
    use std::sync::atomic::Ordering::SeqCst;

    for resolution in [Resolution::Mine, Resolution::Theirs] {
        let (_t, root) = copy_fixture("en-id");
        let before = std::fs::read(root.join(ROOFTOP_PATH)).unwrap();
        guarded_copy(
            &root,
            ROOFTOP_PATH,
            GUARDED_SCENE,
            SAVED_SCENE.as_bytes(),
            KEDATANGAN,
        );
        let fs = Arc::new(FaultFs::default());
        let mut p = open_with(fs.clone(), &root);
        fs.ok_renames.store(3, SeqCst);
        fs.fail_renames.store(5, SeqCst);
        assert_eq!(
            kind_of(
                p.conflict_resolve(GUARDED_SCENE, &Resolution::Theirs)
                    .unwrap_err()
            ),
            "busy"
        );
        assert_eq!(std::fs::read(root.join(ROOFTOP_PATH)).unwrap(), before);
        if resolution == Resolution::Theirs {
            put(
                &root,
                ROOFTOP_PATH,
                &format!("{SAVED_SCENE}Edited after the refusal.\n"),
            );
        }
        let reply = p.conflict_resolve(GUARDED_SCENE, &resolution).unwrap();
        assert!(reply.conflicts.is_empty());
        let expected = if resolution == Resolution::Mine {
            before.as_slice()
        } else {
            SAVED_SCENE.as_bytes()
        };
        assert_eq!(std::fs::read(root.join(ROOFTOP_PATH)).unwrap(), expected);
    }
}

#[test]
fn legacy_folder_merge_writes_valid_text_and_updates_the_binder() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let parent = p.snapshot().unwrap().tree.manuscript.id;
    let saved = format!("id: {KEDATANGAN}\ntitle: Saved folder\n");
    guarded_copy(
        &root,
        FOLDER_PATH,
        GUARDED_FOLDER,
        saved.as_bytes(),
        &parent,
    );
    let merged = format!("id: {KEDATANGAN}\ntitle: Merged folder\norder: [{ROOFTOP}, {STASIUN}]\n");
    let reply = p
        .conflict_resolve(
            GUARDED_FOLDER,
            &Resolution::Merged {
                text: merged.clone(),
            },
        )
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join(FOLDER_PATH)).unwrap(),
        merged
    );
    assert!(reply.conflicts.is_empty());
    let folder = node(&reply.tree, KEDATANGAN);
    assert_eq!(folder.title, "Merged folder");
    assert_eq!(folder.children[0].id, ROOFTOP);

    guarded_copy(
        &root,
        FOLDER_PATH,
        GUARDED_FOLDER,
        saved.as_bytes(),
        &parent,
    );
    let guarded = compare(&p, GUARDED_FOLDER);
    assert!(matches!(
        choose(&p, &guarded, Resolution::Merged { text: saved }),
        crate::core::model::ConflictOutcome::Refused {
            reason: crate::core::model::ConflictRefusal::UnsafeTarget,
            ..
        }
    ));
    assert_eq!(
        std::fs::read_to_string(root.join(FOLDER_PATH)).unwrap(),
        merged
    );
}

#[test]
fn saved_orders_find_the_binders_derived_and_unadopted_children() {
    use crate::core::fs::fault::FaultFs;
    use crate::core::model::{ConflictOrder, ConflictOrderMatch};
    use std::sync::atomic::Ordering::SeqCst;

    let (_t, root) = copy_fixture("en-id");
    let derived = "manuscript/kedatangan/interlude";
    let draft = "manuscript/kedatangan/draft.md";
    let fs = Arc::new(FaultFs::default());
    let p = open_with(fs.clone(), &root);
    let nested = format!("{derived}/scene.md");
    put(
        &root,
        &nested,
        "---\nid: newscene\ntitle: Nested scene\n---\nNested words.\n",
    );
    put(
        &root,
        draft,
        "---\ntitle: Unadopted draft\n---\nDraft words.\n",
    );
    fs.fail_writes.store(20, SeqCst);
    p.external_changed(&[root.join(&nested), root.join(draft)]);
    let tree = p.binder_tree().unwrap();
    let folder = node(&tree, KEDATANGAN);
    let interlude = folder
        .children
        .iter()
        .find(|node| node.title == "interlude")
        .unwrap();
    let draft_node = folder
        .children
        .iter()
        .find(|node| node.title == "Unadopted draft")
        .unwrap();
    assert!(!root.join(format!("{derived}/_folder.yaml")).exists());
    assert!(
        !std::fs::read_to_string(root.join(draft))
            .unwrap()
            .contains("id:")
    );
    let saved = format!(
        "id: {KEDATANGAN}\norder: [{}, {}]\n",
        interlude.id, draft_node.id
    );
    guarded_copy(
        &root,
        FOLDER_PATH,
        GUARDED_FOLDER,
        saved.as_bytes(),
        &tree.manuscript.id,
    );
    let ConflictOrder::Order { entries } = compare(&p, GUARDED_FOLDER).folder.unwrap().saved else {
        panic!("saved order did not parse")
    };
    assert_eq!(
        entries
            .iter()
            .map(|entry| (&entry.status, entry.title.as_deref()))
            .collect::<Vec<_>>(),
        [
            (&ConflictOrderMatch::Found, Some("interlude")),
            (&ConflictOrderMatch::Found, Some("Unadopted draft")),
        ]
    );
}

#[test]
fn taking_an_idless_folder_file_keeps_the_folder_id_and_exact_order_bytes() {
    use crate::core::model::ConflictOutcome;
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let parent = p.binder_tree().unwrap().manuscript.id;
    let saved = format!("# From the other device\norder:\n  - {ROOFTOP}\n  - {STASIUN}\n");
    guarded_copy(
        &root,
        FOLDER_PATH,
        GUARDED_FOLDER,
        saved.as_bytes(),
        &parent,
    );
    let conflict = compare(&p, GUARDED_FOLDER);
    let ConflictOutcome::Applied { result, .. } = choose(&p, &conflict, Resolution::Theirs) else {
        panic!("valid folder file was refused")
    };
    assert_eq!(node(&result.tree, KEDATANGAN).children[0].id, ROOFTOP);
    assert_eq!(
        std::fs::read_to_string(root.join(FOLDER_PATH)).unwrap(),
        format!("id: {KEDATANGAN}\n{saved}")
    );
}

#[test]
fn a_failed_scan_reply_reports_the_written_body() {
    use crate::core::fs::fault::FaultFs;
    use crate::core::model::ConflictOutcome;

    let (_t, root) = copy_fixture("en-id");
    guarded_copy(
        &root,
        ROOFTOP_PATH,
        GUARDED_SCENE,
        SAVED_SCENE.as_bytes(),
        KEDATANGAN,
    );
    let fs = Arc::new(FaultFs::default());
    let p = open_with(fs.clone(), &root);
    *fs.fail_list_at.lock().unwrap() = Some(root.join("trash"));
    let conflict = compare(&p, GUARDED_SCENE);
    let ConflictOutcome::CleanupPending { result, .. } = choose(&p, &conflict, Resolution::Theirs)
    else {
        panic!("the scan failure did not leave cleanup pending")
    };
    assert_eq!(result.changed.len(), 1);
    assert_eq!(result.changed[0].id, ROOFTOP);
    assert_eq!(
        result.changed[0].hash,
        crate::core::store::hash(b"Saved words.\n")
    );
    assert_eq!(
        result.changed[0].counts,
        crate::core::counts::count("Saved words.\n")
    );
}

#[test]
fn the_same_copy_name_and_bytes_in_another_open_cannot_receive_a_delayed_choice() {
    use crate::core::model::{ConflictOutcome, ConflictRefusal};
    let (_a, root_a) = copy_fixture("en-id");
    let (_b, root_b) = copy_fixture("en-id");
    for root in [&root_a, &root_b] {
        guarded_copy(
            root,
            ROOFTOP_PATH,
            GUARDED_SCENE,
            SAVED_SCENE.as_bytes(),
            KEDATANGAN,
        );
    }
    let a = open(&root_a);
    let old = compare(&a, GUARDED_SCENE);
    let closed_handle = a.shared();
    a.close().unwrap();
    let b = open(&root_b);
    let before = project_files(&root_b);
    assert!(matches!(
        choose(&b, &old, Resolution::Theirs),
        ConflictOutcome::Refused {
            reason: ConflictRefusal::WrongOpen,
            ..
        }
    ));
    assert!(matches!(
        closed_handle.conflict_choose(
            &old.instance,
            GUARDED_SCENE,
            &old.revision,
            &Resolution::Theirs
        ),
        ConflictOutcome::Refused {
            reason: ConflictRefusal::WrongOpen,
            ..
        }
    ));
    assert!(b.shared().conflicts_scoped(Some(&old.instance)).is_err());
    assert!(
        b.shared()
            .conflict_compare(&old.instance, GUARDED_SCENE, DiffGranularity::Word)
            .is_err()
    );
    assert_eq!(project_files(&root_b), before);
    assert_ne!(compare(&b, GUARDED_SCENE).revision, old.revision);
}

#[test]
fn each_guarded_choice_refuses_a_late_edit_and_legacy_cannot_bypass_it() {
    use crate::core::model::{ConflictOutcome, ConflictRefusal};
    for resolution in [Resolution::Mine, Resolution::Theirs] {
        for change_saved in [false, true] {
            let (_t, root) = copy_fixture("en-id");
            guarded_copy(
                &root,
                ROOFTOP_PATH,
                GUARDED_SCENE,
                SAVED_SCENE.as_bytes(),
                KEDATANGAN,
            );
            let p = open(&root);
            let c = compare(&p, GUARDED_SCENE);
            let path = if change_saved {
                format!(".kalem/conflicts/{GUARDED_SCENE}")
            } else {
                ROOFTOP_PATH.into()
            };
            put(&root, &path, &format!("{SAVED_SCENE}\nLate words.\n"));
            let before = project_files(&root);
            assert!(matches!(
                choose(&p, &c, resolution.clone()),
                ConflictOutcome::Refused {
                    reason: ConflictRefusal::Stale,
                    ..
                }
            ));
            assert_eq!(
                kind_of(
                    p.shared()
                        .conflict_resolve(GUARDED_SCENE, &resolution)
                        .unwrap_err()
                ),
                "conflict"
            );
            assert_eq!(project_files(&root), before);
        }
    }
}

#[test]
fn taking_a_scene_without_history_keeps_the_exact_previous_file() {
    use crate::core::model::ConflictOutcome;
    let (_t, root) = copy_fixture("en-id");
    let before = std::fs::read(root.join(ROOFTOP_PATH)).unwrap();
    guarded_copy(
        &root,
        ROOFTOP_PATH,
        GUARDED_SCENE,
        SAVED_SCENE.as_bytes(),
        KEDATANGAN,
    );
    let p = open(&root);
    let c = compare(&p, GUARDED_SCENE);
    let ConflictOutcome::Applied { list, result } = choose(&p, &c, Resolution::Theirs) else {
        panic!("not applied")
    };
    assert_eq!(result.wrote_target, Some(true));
    assert_eq!(result.changed[0].id, ROOFTOP);
    assert!(list.conflicts.is_empty());
    assert_eq!(
        std::fs::read(root.join(ROOFTOP_PATH)).unwrap(),
        SAVED_SCENE.as_bytes()
    );
    assert_eq!(
        std::fs::read(root.join(format!(".kalem/recovery/previous-{GUARDED_SCENE}"))).unwrap(),
        before
    );
}

#[test]
fn folder_comparison_keeps_saved_positions_and_exact_replacement_bytes() {
    use crate::core::model::{ConflictOrder, ConflictOrderMatch, ConflictOutcome};
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let root_id = p.snapshot().unwrap().tree.manuscript.id;
    p.close().unwrap();
    for path in [ROOFTOP_PATH, "manuscript/kedatangan/stasiun.md"] {
        let raw = std::fs::read_to_string(root.join(path)).unwrap();
        let renamed = raw
            .lines()
            .map(|line| {
                if line.starts_with("title:") {
                    "title: Same title"
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        put(&root, path, &renamed);
    }
    let before = std::fs::read_to_string(root.join(FOLDER_PATH)).unwrap();
    let saved = format!(
        "id: {KEDATANGAN}\ntitle: Saved chapter\ncustom: keep # metadata\norder:\n  - {ROOFTOP} # first\n  - missing1 # still listed\n  - {STASIUN} # last\n"
    );
    guarded_copy(
        &root,
        FOLDER_PATH,
        GUARDED_FOLDER,
        saved.as_bytes(),
        &root_id,
    );
    let p = open(&root);
    let c = compare(&p, GUARDED_FOLDER);
    let folder = c.folder.as_ref().unwrap();
    let ConflictOrder::Order { entries } = &folder.saved else {
        panic!("saved order is readable")
    };
    assert!(folder.metadata_changed);
    assert_eq!(
        entries
            .iter()
            .map(|row| (
                row.position,
                row.id.as_str(),
                row.title.as_deref(),
                &row.status
            ))
            .collect::<Vec<_>>(),
        [
            (1, ROOFTOP, Some("Same title"), &ConflictOrderMatch::Found),
            (2, "missing1", None, &ConflictOrderMatch::Missing),
            (3, STASIUN, Some("Same title"), &ConflictOrderMatch::Found),
        ]
    );
    let ConflictOutcome::Applied { result, .. } = choose(&p, &c, Resolution::Theirs) else {
        panic!("not applied")
    };
    assert_eq!(
        node(&result.tree, KEDATANGAN)
            .children
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>(),
        [ROOFTOP, STASIUN]
    );
    assert_eq!(
        std::fs::read_to_string(root.join(FOLDER_PATH)).unwrap(),
        saved
    );
    assert_eq!(
        std::fs::read_to_string(root.join(format!(".kalem/recovery/previous-{GUARDED_FOLDER}")))
            .unwrap(),
        before
    );
}

#[test]
fn moving_a_child_or_replacing_the_folder_refuses_the_compared_order() {
    use crate::core::model::{ConflictOutcome, ConflictRefusal};
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let root_id = p.snapshot().unwrap().tree.manuscript.id;
    p.close().unwrap();
    let original = std::fs::read(root.join(FOLDER_PATH)).unwrap();
    guarded_copy(&root, FOLDER_PATH, GUARDED_FOLDER, &original, &root_id);
    let p = open(&root);
    let c = compare(&p, GUARDED_FOLDER);
    std::fs::rename(root.join(ROOFTOP_PATH), root.join("manuscript/rooftop.md")).unwrap();
    let before = project_files(&root);
    assert!(matches!(
        choose(&p, &c, Resolution::Theirs),
        ConflictOutcome::Refused {
            reason: ConflictRefusal::Stale,
            ..
        }
    ));
    assert_eq!(project_files(&root), before);
    put(
        &root,
        FOLDER_PATH,
        "id: zz9zz9zz\ntitle: Replacement folder\n",
    );
    let c = compare(&p, GUARDED_FOLDER);
    let before = project_files(&root);
    assert!(matches!(
        choose(&p, &c, Resolution::Theirs),
        ConflictOutcome::Refused {
            reason: ConflictRefusal::UnsafeTarget,
            ..
        }
    ));
    assert_eq!(project_files(&root), before);
}

#[test]
fn a_bad_order_is_read_only_and_can_go_to_recovery() {
    use crate::core::model::{ConflictOrder, ConflictOutcome, ConflictRefusal};
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let root_id = p.snapshot().unwrap().tree.manuscript.id;
    p.close().unwrap();
    let bytes = format!("id: {KEDATANGAN}\norder: [\n");
    guarded_copy(
        &root,
        FOLDER_PATH,
        GUARDED_FOLDER,
        bytes.as_bytes(),
        &root_id,
    );
    let p = open(&root);
    let c = compare(&p, GUARDED_FOLDER);
    assert_eq!(c.folder.as_ref().unwrap().saved, ConflictOrder::Invalid);
    let before = project_files(&root);
    assert!(matches!(
        choose(&p, &c, Resolution::Theirs),
        ConflictOutcome::Refused {
            reason: ConflictRefusal::Invalid,
            ..
        }
    ));
    assert_eq!(project_files(&root), before);
    assert!(matches!(
        choose(&p, &c, Resolution::Mine),
        ConflictOutcome::Applied { .. }
    ));
    assert_eq!(
        std::fs::read_to_string(root.join(format!(".kalem/recovery/{GUARDED_FOLDER}"))).unwrap(),
        bytes
    );
}

#[test]
fn folder_and_legacy_conflict_fixtures_match_rust() {
    use crate::core::model::{ConflictOrder, ConflictOrderMatch, ConflictRefusal};

    let fixtures: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/contract/conflict-open.json"
    ))
    .unwrap();
    for (case, order) in [
        ("sync-folder-orders", format!("[{ROOFTOP}, {STASIUN}]")),
        (
            "sync-folder-missing-child",
            format!("[{ROOFTOP}, missing1, {STASIUN}]"),
        ),
        ("sync-folder-bad-order", "[".into()),
    ] {
        let (_t, root) = copy_fixture("en-id");
        let p = open(&root);
        let parent = p.binder_tree().unwrap().manuscript.id;
        let file = format!(".kalem/conflicts/{GUARDED_FOLDER}");
        put(&root, &file, &format!("id: {KEDATANGAN}\norder: {order}\n"));
        put(
            &root,
            &format!("{file}.json"),
            &serde_json::json!({
                "path": FOLDER_PATH, "id": KEDATANGAN, "parent_id": parent,
                "source": "kalem-sync", "found_at": NOW, "owner": "other", "cause": "clash",
            })
            .to_string(),
        );
        let comparison = compare(&p, GUARDED_FOLDER);
        let info = serde_json::to_value(&comparison.detail.info).unwrap();
        assert_eq!(
            info["owner"], fixtures["conflicts"][case]["owner"],
            "{case}"
        );
        assert_eq!(
            info["cause"], fixtures["conflicts"][case]["cause"],
            "{case}"
        );
        assert_eq!(info["kind"], "folder", "{case}");
        let saved = comparison.folder.unwrap().saved;
        if case == "sync-folder-bad-order" {
            assert_eq!(saved, ConflictOrder::Invalid);
            assert_eq!(comparison.saved_refusal, Some(ConflictRefusal::Invalid));
        } else {
            let ConflictOrder::Order { entries } = saved else {
                panic!("{case}: readable order expected")
            };
            let mut ids = vec![ROOFTOP, STASIUN];
            if case == "sync-folder-missing-child" {
                ids.insert(1, "missing1");
            }
            for (index, (entry, id)) in entries.iter().zip(&ids).enumerate() {
                assert_eq!(&entry.id, id);
                assert_eq!(entry.position as usize, index + 1);
                if *id == "missing1" {
                    assert_eq!(
                        (entry.status.clone(), entry.title.as_deref()),
                        (ConflictOrderMatch::Missing, None)
                    );
                } else {
                    assert_eq!(entry.status, ConflictOrderMatch::Found);
                    assert!(entry.title.is_some());
                }
            }
            assert_eq!(entries.len(), ids.len());
        }
    }

    let (_t, root) = copy_fixture("en-id");
    let file = format!(".kalem/conflicts/{GUARDED_SCENE}");
    put(&root, &file, SAVED_SCENE);
    put(
        &root,
        &format!("{file}.json"),
        &serde_json::json!({
            "path": ROOFTOP_PATH, "id": ROOFTOP, "source": "kalem-sync", "found_at": NOW,
        })
        .to_string(),
    );
    let p = open(&root);
    let rows = p.conflicts_list().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, ROOFTOP_PATH);
    assert_eq!((rows[0].owner, rows[0].cause), (None, None));
    let info = serde_json::to_value(&rows[0]).unwrap();
    for key in ["owner", "cause"] {
        assert!(info.get(key).is_none());
        assert_eq!(info[key], fixtures["conflicts"]["legacy-sidecar"][key]);
    }
    assert!(fixtures["conflicts"]["legacy-sidecar"].is_object());
}

#[cfg(feature = "sync")]
#[test]
fn an_absent_folder_file_waits_for_sync_then_can_be_restored_if_still_vacant() {
    use crate::core::model::{ConflictOrder, ConflictOutcome, ConflictRefusal};
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let root_id = p.snapshot().unwrap().tree.manuscript.id;
    let saved = std::fs::read(root.join(FOLDER_PATH)).unwrap();
    guarded_copy(&root, FOLDER_PATH, GUARDED_FOLDER, &saved, &root_id);
    std::fs::remove_file(root.join(FOLDER_PATH)).unwrap();
    p.shared().set_awaits_first_sync(true);
    let c = compare(&p, GUARDED_FOLDER);
    assert_eq!(c.folder.as_ref().unwrap().current, ConflictOrder::Missing);
    let before = project_files(&root);
    assert!(matches!(
        choose(&p, &c, Resolution::Theirs),
        ConflictOutcome::Refused {
            reason: ConflictRefusal::Deferred,
            ..
        }
    ));
    assert_eq!(project_files(&root), before);
    p.shared().set_awaits_first_sync(false);
    assert!(matches!(
        choose(&p, &c, Resolution::Theirs),
        ConflictOutcome::Applied { .. }
    ));
    assert_eq!(std::fs::read(root.join(FOLDER_PATH)).unwrap(), saved);
}

#[test]
fn interrupted_choices_reopen_and_recover_at_each_write_and_cleanup_step() {
    use crate::core::fs::fault::FaultFs;
    use crate::core::model::{ConflictOutcome, ConflictRefusal};
    use std::sync::atomic::Ordering::SeqCst;

    for fault in [
        "recovery",
        "stage",
        "journal",
        "target",
        "after target",
        "sidecar",
        "body",
        "end",
    ] {
        let (_t, root) = copy_fixture("en-id");
        let before = std::fs::read(root.join(ROOFTOP_PATH)).unwrap();
        guarded_copy(
            &root,
            ROOFTOP_PATH,
            GUARDED_SCENE,
            SAVED_SCENE.as_bytes(),
            KEDATANGAN,
        );
        let fs = Arc::new(FaultFs::default());
        let p = open_with(fs.clone(), &root);
        let c = compare(&p, GUARDED_SCENE);
        match fault {
            "recovery" => fs.fail_writes.store(1, SeqCst),
            "stage" | "journal" | "after target" => {
                let writes = match fault {
                    "stage" => 1,
                    "journal" => 2,
                    _ => 3,
                };
                fs.ok_writes.store(writes, SeqCst);
                fs.fail_writes.store(1, SeqCst);
            }
            "target" => {
                fs.ok_renames.store(3, SeqCst);
                fs.fail_renames.store(5, SeqCst);
            }
            "sidecar" | "body" | "end" => {
                let removes = match fault {
                    "sidecar" => 0,
                    "body" => 1,
                    _ => 2,
                };
                fs.ok_removes.store(removes, SeqCst);
                fs.fail_removes.store(1, SeqCst);
            }
            _ => unreachable!(),
        }
        let outcome = choose(&p, &c, Resolution::Theirs);
        let applied = matches!(fault, "after target" | "sidecar" | "body" | "end");
        if applied {
            assert!(
                matches!(outcome, ConflictOutcome::CleanupPending { .. }),
                "{fault}: {outcome:?}"
            );
            assert_eq!(
                std::fs::read_to_string(root.join(ROOFTOP_PATH)).unwrap(),
                SAVED_SCENE,
                "{fault}"
            );
            put(&root, ROOFTOP_PATH, &format!("{SAVED_SCENE}More words.\n"));
        } else {
            assert!(
                matches!(
                    outcome,
                    ConflictOutcome::Refused {
                        reason: ConflictRefusal::Retry,
                        ..
                    }
                ),
                "{fault}: {outcome:?}"
            );
            assert_eq!(
                std::fs::read(root.join(ROOFTOP_PATH)).unwrap(),
                before,
                "{fault}"
            );
        }
        p.close().unwrap();
        let reopened = open(&root);
        let c = compare(&reopened, GUARDED_SCENE);
        let outcome = choose(&reopened, &c, Resolution::Theirs);
        assert!(
            matches!(outcome, ConflictOutcome::Applied { .. }),
            "{fault}: {outcome:?}"
        );
        let current = std::fs::read_to_string(root.join(ROOFTOP_PATH)).unwrap();
        assert_eq!(
            current,
            if applied {
                format!("{SAVED_SCENE}More words.\n")
            } else {
                SAVED_SCENE.into()
            },
            "{fault}"
        );
        assert_eq!(
            std::fs::read(root.join(format!(".kalem/recovery/previous-{GUARDED_SCENE}"))).unwrap(),
            before,
            "{fault}"
        );
        assert_eq!(
            recovery_names(&root),
            [format!("previous-{GUARDED_SCENE}")],
            "{fault}"
        );
        assert!(reopened.conflicts_list().unwrap().is_empty(), "{fault}");
    }
}

fn recovery_names(root: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(root.join(".kalem/recovery"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn keeping_mine_after_cleanup_failure_reuses_the_saved_copy() {
    use crate::core::fs::fault::FaultFs;
    use crate::core::model::ConflictOutcome;
    use std::sync::atomic::Ordering::SeqCst;

    for step in [0, 1, 2] {
        let (_t, root) = copy_fixture("en-id");
        let before = std::fs::read(root.join(ROOFTOP_PATH)).unwrap();
        guarded_copy(
            &root,
            ROOFTOP_PATH,
            GUARDED_SCENE,
            SAVED_SCENE.as_bytes(),
            KEDATANGAN,
        );
        let fs = Arc::new(FaultFs::default());
        let p = open_with(fs.clone(), &root);
        let c = compare(&p, GUARDED_SCENE);
        fs.ok_removes.store(step, SeqCst);
        fs.fail_removes.store(1, SeqCst);
        let ConflictOutcome::CleanupPending { result, .. } = choose(&p, &c, Resolution::Mine)
        else {
            panic!("cleanup failure at step {step} did not leave a pending choice")
        };
        assert_eq!(result.wrote_target, Some(false));
        assert_eq!(result.conflicts.len(), 1);
        p.close().unwrap();
        let p = open(&root);
        let c = compare(&p, GUARDED_SCENE);
        let ConflictOutcome::Applied { result, .. } = choose(&p, &c, Resolution::Mine) else {
            panic!("cleanup did not apply")
        };
        assert_eq!(result.wrote_target, Some(false));
        assert!(result.conflicts.is_empty());
        assert_eq!(std::fs::read(root.join(ROOFTOP_PATH)).unwrap(), before);
        assert_eq!(recovery_names(&root), [GUARDED_SCENE.to_owned()]);
        assert_eq!(
            std::fs::read(root.join(".kalem/recovery").join(GUARDED_SCENE)).unwrap(),
            SAVED_SCENE.as_bytes()
        );
    }
}

#[test]
fn folder_cleanup_after_restart_leaves_later_order_and_metadata_in_place() {
    use crate::core::fs::fault::FaultFs;
    use crate::core::model::ConflictOutcome;
    use std::sync::atomic::Ordering::SeqCst;

    let (_t, root) = copy_fixture("en-id");
    let before = std::fs::read(root.join(FOLDER_PATH)).unwrap();
    let fs = Arc::new(FaultFs::default());
    let p = open_with(fs.clone(), &root);
    let parent = p.binder_tree().unwrap().manuscript.id;
    let saved = format!("id: {KEDATANGAN}\ntitle: Saved folder\norder: [{ROOFTOP}, {STASIUN}]\n");
    guarded_copy(
        &root,
        FOLDER_PATH,
        GUARDED_FOLDER,
        saved.as_bytes(),
        &parent,
    );
    let c = compare(&p, GUARDED_FOLDER);
    fs.fail_removes.store(1, SeqCst);
    assert!(matches!(
        choose(&p, &c, Resolution::Theirs),
        ConflictOutcome::CleanupPending { .. }
    ));
    assert_eq!(
        std::fs::read(root.join(FOLDER_PATH)).unwrap(),
        saved.as_bytes()
    );
    let later = format!("id: {KEDATANGAN}\ntitle: Later folder\norder: [{STASIUN}, {ROOFTOP}]\n");
    put(&root, FOLDER_PATH, &later);
    p.close().unwrap();
    let p = open(&root);
    let c = compare(&p, GUARDED_FOLDER);
    let ConflictOutcome::Applied { result, .. } = choose(&p, &c, Resolution::Theirs) else {
        panic!("cleanup did not apply")
    };
    let folder = node(&result.tree, KEDATANGAN);
    assert_eq!(folder.title, "Later folder");
    assert_eq!(folder.children[0].id, STASIUN);
    assert_eq!(
        std::fs::read(root.join(FOLDER_PATH)).unwrap(),
        later.as_bytes()
    );
    assert!(result.conflicts.is_empty());
    let recovery = format!("previous-{GUARDED_FOLDER}");
    assert_eq!(recovery_names(&root), std::slice::from_ref(&recovery));
    assert_eq!(
        std::fs::read(root.join(".kalem/recovery").join(recovery)).unwrap(),
        before
    );
}

fn history_blob(repo: &Path, version: &str, path: &str) -> Option<Vec<u8>> {
    let repo = git2::Repository::open(repo).unwrap();
    let tree = repo
        .find_commit(version.parse().unwrap())
        .unwrap()
        .tree()
        .unwrap();
    let entry = tree.get_path(Path::new(path)).ok()?;
    Some(repo.find_blob(entry.id()).unwrap().content().to_vec())
}

#[test]
fn only_exact_history_coverage_can_replace_the_recovery_copy() {
    use crate::core::model::ConflictOutcome;

    let (t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.set_history(HistoryConfig::new(t.path().join("repos")));
    let repo = PathBuf::from(p.history_status().unwrap().git_dir.unwrap());
    let before = p.doc_read(ROOFTOP).unwrap();
    p.doc_write(ROOFTOP, "New words before choosing.\n", &before.hash)
        .unwrap();
    let bytes = std::fs::read(root.join(ROOFTOP_PATH)).unwrap();
    guarded_copy(
        &root,
        ROOFTOP_PATH,
        GUARDED_SCENE,
        SAVED_SCENE.as_bytes(),
        KEDATANGAN,
    );
    let covered = compare(&p, GUARDED_SCENE);
    assert!(matches!(
        choose(&p, &covered, Resolution::Theirs),
        ConflictOutcome::Applied { .. }
    ));
    let checkpoint = p
        .history_list(None)
        .unwrap()
        .into_iter()
        .find(|version| version.reason == Some(CheckpointReason::BeforeResolve))
        .unwrap();
    assert_eq!(
        history_blob(&repo, &checkpoint.id, ROOFTOP_PATH),
        Some(bytes)
    );
    assert!(
        !root
            .join(format!(".kalem/recovery/previous-{GUARDED_SCENE}"))
            .exists()
    );

    let internal = "research/private.txt";
    let local = "Words that History does not hold.\n";
    put(&root, ".gitignore", "research/private.txt\n");
    put(&root, internal, local);
    let copy = format!(".kalem/conflicts/{GUARDED_SCENE}");
    put(&root, &copy, "Saved internal words.\n");
    put(
        &root,
        &format!("{copy}.json"),
        &serde_json::json!({
            "path": internal, "source": "kalem-sync", "found_at": NOW,
        })
        .to_string(),
    );
    assert_eq!(history_blob(&repo, &checkpoint.id, internal), None);
    let uncovered = compare(&p, GUARDED_SCENE);
    assert!(matches!(
        choose(&p, &uncovered, Resolution::Theirs),
        ConflictOutcome::Applied { .. }
    ));
    assert_eq!(
        std::fs::read(root.join(format!(".kalem/recovery/previous-{GUARDED_SCENE}"))).unwrap(),
        local.as_bytes()
    );
}

#[test]
fn a_history_failure_after_replacement_resumes_without_rewriting_the_target() {
    use crate::core::model::ConflictOutcome;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let (t, root) = copy_fixture("en-id");
    guarded_copy(
        &root,
        ROOFTOP_PATH,
        GUARDED_SCENE,
        SAVED_SCENE.as_bytes(),
        KEDATANGAN,
    );
    let mut p = open(&root);
    p.set_history(HistoryConfig::new(t.path().join("repos")));
    let lock = PathBuf::from(p.history_status().unwrap().git_dir.unwrap()).join("index.lock");
    let count = AtomicUsize::new(0);
    let write_lock = lock.clone();
    let handle = p.shared();
    *handle.hook.lock().unwrap() = Some(Arc::new(move || {
        if count.fetch_add(1, SeqCst) == 1 {
            std::fs::write(&write_lock, "").unwrap();
        }
    }));
    let reply = p
        .conflict_resolve(GUARDED_SCENE, &Resolution::Theirs)
        .unwrap();
    assert_eq!(reply.wrote_target, Some(true));
    assert_eq!(reply.changed.len(), 1);
    assert_eq!(reply.changed[0].id, ROOFTOP);
    assert_eq!(
        reply.changed[0].hash,
        crate::core::store::hash(b"Saved words.\n")
    );
    assert_eq!(reply.conflicts.len(), 1);
    assert_eq!(p.doc_read(ROOFTOP).unwrap().body, "Saved words.\n");
    assert_eq!(
        std::fs::read_to_string(root.join(ROOFTOP_PATH)).unwrap(),
        SAVED_SCENE
    );
    *handle.hook.lock().unwrap() = None;
    p.close().unwrap();
    std::fs::remove_file(&lock).unwrap();
    let later = format!("{SAVED_SCENE}Words written after the choice.\n");
    put(&root, ROOFTOP_PATH, &later);
    let mut p = open(&root);
    p.set_history(HistoryConfig::new(t.path().join("repos")));
    let c = compare(&p, GUARDED_SCENE);
    let ConflictOutcome::Applied { result, .. } = choose(&p, &c, Resolution::Theirs) else {
        panic!("cleanup did not apply")
    };
    let version = result.version.unwrap();
    assert_eq!(version.kind, VersionKind::Resolve);
    assert_eq!(
        std::fs::read(root.join(ROOFTOP_PATH)).unwrap(),
        later.as_bytes()
    );
    assert_eq!(
        history_blob(lock.parent().unwrap(), &version.id, ROOFTOP_PATH).unwrap(),
        later.as_bytes()
    );
    assert!(p.conflicts_list().unwrap().is_empty());
}

#[test]
fn a_retired_open_cannot_write_after_its_checkpoint_releases_the_project_lock() {
    use crate::core::model::{ConflictOutcome, ConflictRefusal};
    let (t, root) = copy_fixture("en-id");
    guarded_copy(
        &root,
        ROOFTOP_PATH,
        GUARDED_SCENE,
        SAVED_SCENE.as_bytes(),
        KEDATANGAN,
    );
    let mut p = open(&root);
    p.set_history(HistoryConfig::new(t.path().join("repos")));
    let c = compare(&p, GUARDED_SCENE);
    let handle = p.shared();
    let (ready, wait) = std::sync::mpsc::channel();
    let (resume, paused) = std::sync::mpsc::channel();
    let paused = std::sync::Mutex::new(Some(paused));
    *handle.hook.lock().unwrap() = Some(Arc::new(move || {
        if let Some(paused) = paused.lock().unwrap().take() {
            ready.send(()).unwrap();
            paused
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
        }
    }));
    let before = project_files(&root);
    std::thread::scope(|scope| {
        let choose = scope.spawn(|| {
            handle.conflict_choose(&c.instance, GUARDED_SCENE, &c.revision, &Resolution::Theirs)
        });
        wait.recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        p.retire_conflicts();
        resume.send(()).unwrap();
        assert!(matches!(
            choose.join().unwrap(),
            ConflictOutcome::Refused {
                reason: ConflictRefusal::WrongOpen,
                ..
            }
        ));
    });
    *handle.hook.lock().unwrap() = None;
    assert_eq!(project_files(&root), before);
}

#[test]
fn a_folder_order_does_not_label_an_id_with_two_actual_children() {
    use crate::core::model::{ConflictOrder, ConflictOrderMatch};
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let root_id = p.snapshot().unwrap().tree.manuscript.id;
    guarded_copy(
        &root,
        FOLDER_PATH,
        GUARDED_FOLDER,
        format!("id: {KEDATANGAN}\norder: [{ROOFTOP}]\n").as_bytes(),
        &root_id,
    );
    put(&root, "manuscript/kedatangan/another roof.md", SAVED_SCENE);
    let detail = compare(&p, GUARDED_FOLDER);
    let ConflictOrder::Order { entries } = detail.folder.unwrap().saved else {
        panic!("saved order is readable")
    };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].position, 1);
    assert_eq!(entries[0].status, ConflictOrderMatch::Ambiguous);
    assert!(entries[0].title.is_none());
}

#[test]
fn an_internal_markdown_copy_cannot_follow_a_live_scene_id() {
    use crate::core::model::ConflictOutcome;
    let (_t, root) = copy_fixture("en-id");
    let path = ".kalem/revisions/r1/rooftop.md";
    put(&root, path, SAVED_SCENE);
    let copy = format!("{SAVED_SCENE}Different version.\n");
    guarded_copy(&root, path, GUARDED_SCENE, copy.as_bytes(), KEDATANGAN);
    let p = open(&root);
    let original = std::fs::read(root.join(ROOFTOP_PATH)).unwrap();
    let c = compare(&p, GUARDED_SCENE);
    assert_eq!(c.detail.info.kind, ConflictFileKind::Other);
    assert_eq!(c.detail.info.path, path);
    assert!(matches!(
        choose(&p, &c, Resolution::Theirs),
        ConflictOutcome::Applied { .. }
    ));
    assert_eq!(std::fs::read_to_string(root.join(path)).unwrap(), copy);
    assert_eq!(std::fs::read(root.join(ROOFTOP_PATH)).unwrap(), original);
}

#[test]
fn an_unread_conflict_sidecar_survives_reopen_until_acknowledged() {
    let (_tmp, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/kedatangan/rooftop.sync-conflict-20261022-101500-ABCDEFG.md",
        &with_id(ROOFTOP_PATH, Some(ROOFTOP)),
    );
    let project = Project::open(&root).unwrap();
    let before = project.shared().conflicts_scoped(None).unwrap();
    let copy = &before.conflicts[0];
    assert_eq!(copy.notice_unread, Some(true));
    let id = copy.id.clone();
    project.close().unwrap();

    let project = Project::open(&root).unwrap();
    let list = project.shared().conflicts_scoped(None).unwrap();
    assert_eq!(list.conflicts[0].notice_unread, Some(true));
    assert!(
        project
            .shared()
            .acknowledge_conflict(&before.instance, &id)
            .is_err()
    );
    let shared = project.shared();
    let revision = shared
        .conflict_compare(&list.instance, &id, DiffGranularity::Word)
        .unwrap()
        .revision;
    let ack = shared.acknowledge_conflict(&list.instance, &id).unwrap();
    assert_eq!(
        shared
            .conflict_compare(&list.instance, &id, DiffGranularity::Word)
            .unwrap()
            .revision,
        revision,
        "acknowledging the notice leaves the comparison valid"
    );
    assert_eq!(ack.conflicts[0].notice_unread, None);
    project.close().unwrap();

    let project = Project::open(&root).unwrap();
    let list = project.shared().conflicts_scoped(None).unwrap();
    assert_eq!(list.conflicts.len(), 1);
    assert_eq!(list.conflicts[0].id, id);
    assert_eq!(list.conflicts[0].notice_unread, None);
    project.close().unwrap();
}

#[test]
fn conflict_resolve_refuses_uppercase_git_config() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let copy_id = "20260418T120000Z-gitcfg.conf";
    let dir = root.join(".kalem/conflicts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(copy_id), b"[core]\n\thooksPath = /tmp/evil\n").unwrap();
    std::fs::write(
        dir.join(format!("{copy_id}.json")),
        serde_json::json!({
            "path": ".GIT/config",
            "source": "kalem-sync",
            "found_at": NOW
        })
        .to_string(),
    )
    .unwrap();
    let err = p
        .conflict_resolve(copy_id, &Resolution::Theirs)
        .unwrap_err();
    assert_eq!(kind_of(err), "invalid");
    assert!(!root.join(".GIT").exists());
}

#[test]
fn finish_conflict_refuses_prepared_journal_targeting_git_config() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let copy_id = "20260418T120001Z-gitprep.conf";
    let dir = root.join(".kalem/conflicts");
    std::fs::create_dir_all(&dir).unwrap();
    let payload = b"[core]\n\thooksPath = /tmp/evil\n";
    std::fs::write(dir.join(copy_id), payload).unwrap();
    std::fs::write(
        dir.join(format!("{copy_id}.json")),
        serde_json::json!({
            "path": ".GIT/config",
            "source": "kalem-sync",
            "found_at": NOW
        })
        .to_string(),
    )
    .unwrap();
    let id_hash = crate::core::store::hash(copy_id.as_bytes());
    let staged_name = format!(".resolve-{id_hash}.data");
    let journal_name = format!(".resolve-{id_hash}.json");
    std::fs::write(dir.join(&staged_name), payload).unwrap();
    let saved_hash = crate::core::store::hash(payload);
    let journal = serde_json::json!({
        "phase": "Prepared",
        "info": {
            "id": copy_id,
            "path": ".GIT/config",
            "kind": "other",
            "title": "config",
            "source": "kalem-sync",
            "found_at": NOW,
            "size": payload.len()
        },
        "resolution": { "kind": "theirs" },
        "base": {
            "saved": saved_hash,
            "mine": null,
            "target": ".GIT/config",
            "dir": null
        },
        "saved": saved_hash,
        "after": saved_hash,
        "version": null
    });
    std::fs::write(dir.join(&journal_name), journal.to_string()).unwrap();

    let err = p
        .conflict_resolve(copy_id, &Resolution::Theirs)
        .unwrap_err();
    assert_eq!(kind_of(err), "invalid");
    assert!(!root.join(".GIT").exists());
}
