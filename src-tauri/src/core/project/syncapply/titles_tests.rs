#![cfg(feature = "sync")]

use crate::core::model::NodeKind;
use crate::core::project::Project;

#[test]
fn key_notices_read_live_while_bulk_reads_the_memo() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let mut project = Project::create(&root, "Kitab").unwrap();
    let parent = project.binder_tree().unwrap().manuscript.id.clone();
    let created = project
        .node_create(&parent, NodeKind::Doc, "Rooftop", None, None)
        .unwrap();
    let shared = project.shared();
    let path = shared
        .sync_node_path(&created.id)
        .expect("the scene has its path");
    assert_eq!(
        shared.sync_titles(std::slice::from_ref(&path)),
        vec![Some("Rooftop".to_owned())],
        "the live binder titles it first"
    );
    project.node_trash(&created.id).unwrap();
    assert_eq!(
        shared.sync_titles(std::slice::from_ref(&path)),
        vec![None],
        "a key notice on the old path shows no memo title"
    );
    assert_eq!(
        shared.sync_bulk_details(std::slice::from_ref(&path)).0,
        vec!["Rooftop".to_owned()],
        "the bulk ask still names it from the memo"
    );
    assert_eq!(
        shared
            .sync_bulk_details(&[format!("{path}/_folder.yaml")])
            .0,
        Vec::<String>::new(),
        "a folder ask at a doc's old path reads nothing"
    );
    project.close().unwrap();
}

#[test]
fn the_memo_holds_its_bound_and_evicts_the_oldest() {
    use crate::core::project::Inner;
    use crate::core::store::TitleMemo;
    let entry = |path: String, title: String| TitleMemo {
        path,
        title,
        folder: false,
        scene: true,
    };
    let mut memo = Vec::new();
    let remembered = (0..1024)
        .map(|n| entry(format!("m/scene-{n:04}.md"), format!("Scene {n}")))
        .collect();
    Inner::remember_titles(&mut memo, remembered);
    assert_eq!(memo.len(), 1024, "a full ask's files all stand");
    Inner::remember_titles(
        &mut memo,
        vec![entry("m/fresh.md".to_owned(), "Fresh".to_owned())],
    );
    assert_eq!(memo.len(), 1024, "past the bound the oldest goes");
    assert!(
        memo.iter().all(|entry| entry.path != "m/scene-0000.md"),
        "the oldest entry gave way"
    );
    assert!(
        memo.iter()
            .any(|entry| entry.path == "m/fresh.md" && entry.title == "Fresh"),
        "the newest entry stands last"
    );
    Inner::remember_titles(
        &mut memo,
        vec![entry("m/fresh.md".to_owned(), "Fresh Again".to_owned())],
    );
    assert_eq!(
        memo.iter()
            .filter(|entry| entry.path == "m/fresh.md")
            .count(),
        1,
        "a path holds one entry"
    );
    assert_eq!(
        memo.last().map(|entry| entry.title.as_str()),
        Some("Fresh Again"),
        "the new title stands last"
    );
}

#[test]
fn research_notes_carry_no_node_id() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let mut project = Project::create(&root, "Kitab").unwrap();
    let shared = project.shared();
    let note = project
        .research_note_create("Peta Shiomi")
        .expect("the note is made");
    let note_path = shared
        .sync_node_path(&note.id)
        .expect("the note has its path");
    assert_eq!(
        shared.sync_node_ids(&[note_path]),
        vec![None],
        "a research note carries no node id"
    );
    let parent = project.binder_tree().unwrap().manuscript.id.clone();
    let created = project
        .node_create(&parent, NodeKind::Doc, "Mercusuar", None, None)
        .unwrap();
    let scene_path = shared
        .sync_node_path(&created.id)
        .expect("the scene has its path");
    assert_eq!(
        shared.sync_node_ids(&[scene_path]),
        vec![Some(created.id)],
        "a real scene still resolves"
    );
    project.close().unwrap();
}

#[test]
fn bulk_counts_include_the_whole_folder_and_exclude_trashed_codex_entries() {
    use crate::core::model::CodexKind;
    use crate::core::sync_model::SyncBulkCounts;

    let tmp = tempfile::tempdir().unwrap();
    let mut project = Project::create(&tmp.path().join("book"), "Kitab").unwrap();
    let manuscript = project.binder_tree().unwrap().manuscript.id;
    let folder = project
        .node_create(&manuscript, NodeKind::Folder, "Chapter", None, None)
        .unwrap()
        .id;
    let scene = project
        .node_create(&folder, NodeKind::Doc, "Scene", None, None)
        .unwrap()
        .id;
    let entry = project
        .codex_create(CodexKind::Place, "Harbour", &[], None)
        .unwrap()
        .id;
    let shared = project.shared();
    project.node_trash(&folder).unwrap();
    project.node_trash(&entry).unwrap();
    let tree = project.binder_tree().unwrap();
    let trashed_folder = tree.trash.iter().find(|node| node.id == folder).unwrap();
    let paths = [
        format!("{}/_folder.yaml", trashed_folder.path),
        shared.sync_node_path(&scene).unwrap(),
        shared.sync_node_path(&entry).unwrap(),
    ];
    let (titles, counts) = shared.sync_bulk_details(&paths);
    assert_eq!(titles, ["Chapter", "Scene", "Harbour"]);
    assert_eq!(
        counts,
        SyncBulkCounts {
            scenes: 1,
            folders: 1
        }
    );
    project.close().unwrap();
}
