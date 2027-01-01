use std::path::Path;

use super::*;
use crate::Error;
use crate::model::Ink;
use crate::project::ids::is_id;

fn tree_listing(root: &Path, ids: &[&str]) -> String {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for p in entries {
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if p.is_dir() {
                out.push(format!("{rel}/"));
                walk(root, &p, out);
            } else {
                out.push(format!(
                    "{rel}\n{}",
                    String::from_utf8(std::fs::read(&p).unwrap()).unwrap()
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    let mut text = out.join("\n");
    for (i, id) in ids.iter().enumerate() {
        text = text.replace(id, &format!("<ID{}>", i + 1));
    }
    text
}

#[test]
fn create_writes_exactly_the_minimal_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("novel");
    let p = Project::create(&root, "  Bintang Jatuh ").unwrap();
    let snap = p.snapshot().unwrap();
    assert!(is_id(&snap.project.id));
    assert!(is_id(&snap.tree.manuscript.id));
    assert_eq!(snap.project.title, "Bintang Jatuh");
    assert_eq!(snap.project.root, root.to_string_lossy());
    assert!(snap.tree.manuscript.children.is_empty() && snap.tree.trash.is_empty());
    insta::assert_snapshot!(
        "create_minimal_tree",
        tree_listing(&root, &[&snap.project.id, &snap.tree.manuscript.id])
    );
    p.close().unwrap();
    let before = files(&root);
    let again = open(&root);
    let reopened = again.snapshot().unwrap();
    assert_ne!(reopened.open, snap.open);
    assert_eq!(reopened.project, snap.project);
    assert_eq!(reopened.tree, snap.tree);
    assert_eq!(files(&root), before);
}

#[test]
fn create_into_an_existing_empty_folder_works() {
    let tmp = tempfile::tempdir().unwrap();
    Project::create(tmp.path(), "X").unwrap();
    assert!(tmp.path().join("kalem.yaml").is_file());
}

#[test]
fn create_refuses_non_empty_folders_and_empty_titles() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("notes.txt"), "x").unwrap();
    assert!(matches!(
        Project::create(tmp.path(), "X").unwrap_err(),
        Error::AlreadyExists(_)
    ));
    let fresh = tmp.path().join("new");
    assert!(matches!(
        Project::create(&fresh, "  ").unwrap_err(),
        Error::Invalid(_)
    ));
    assert!(!fresh.exists(), "nothing written for a bad title");
}

#[test]
fn open_errors() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(matches!(
        Project::open(tmp.path()).unwrap_err(),
        Error::NotAProject(_)
    ));
    std::fs::write(tmp.path().join("kalem.yaml"), "format: [1\n").unwrap();
    assert!(matches!(
        Project::open(tmp.path()).unwrap_err(),
        Error::Format { .. }
    ));
    std::fs::write(tmp.path().join("kalem.yaml"), "format: 1\ntitle: no id\n").unwrap();
    assert!(matches!(
        Project::open(tmp.path()).unwrap_err(),
        Error::Format { .. }
    ));
    std::fs::write(
        tmp.path().join("kalem.yaml"),
        "format: 99\nid: future01\ntitle: Future\n",
    )
    .unwrap();
    assert!(matches!(
        Project::open(tmp.path()).unwrap_err(),
        Error::UnsupportedVersion(_)
    ));
}

#[test]
fn odd_tag_entries_never_stop_a_project_opening() {
    let (_t, root) = copy_fixture("en-id");
    let yaml = "format: 1\nid: p3x8c1qe\nstatuses: [todo, 2, Yes, {id: d2, name: 2024}, {id: 3, name: Three}, {id: x, color: 7}, {name: NoId}]\nlabels: [scene, ~]\n";
    std::fs::write(root.join("kalem.yaml"), yaml).unwrap();
    let p = open(&root);
    let info = p.snapshot().unwrap().project;
    let ids: Vec<&str> = info.statuses.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, ["todo", "2", "Yes", "d2", "3", "x"]);
    assert_eq!(info.statuses[3].name.as_deref(), Some("2024"));
    assert_eq!(info.statuses[5].color, crate::model::Ink::Nezumi);
    assert_eq!(info.labels.len(), 1);
}

#[test]
fn broken_frontmatter_is_a_format_error_naming_the_file() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    put(
        &root,
        "manuscript/kedatangan/rooftop.md",
        "---\ntitle: [oops\n---\nBody\n",
    );
    let err = p
        .doc_set_meta("r8w1n0te", &crate::model::MetaPatch::default())
        .unwrap_err();
    match &err {
        Error::Format { path, .. } => assert!(path.ends_with("rooftop.md"), "{err}"),
        other => panic!("{other:?}"),
    }
    let ipc: crate::IpcError = err.into();
    assert_eq!(ipc.kind, crate::error::ErrorKind::Format);
}

#[test]
fn fixture_opens_to_the_expected_binder() {
    let (_t, root) = copy_fixture("en-id");
    let before = files(&root);
    let p = open(&root);
    let snap = p.snapshot().unwrap();
    assert_eq!(snap.project.id, "p3x8c1qe");
    assert_eq!(snap.project.title, "Bintang Jatuh");
    assert_eq!(snap.project.lang, "id");
    assert_eq!(snap.project.targets.project, Some(90000));
    let statuses: Vec<_> = snap
        .project
        .statuses
        .iter()
        .map(|s| (s.id.as_str(), s.color))
        .collect();
    assert_eq!(
        statuses,
        [
            ("todo", Ink::Nezumi),
            ("draft", Ink::Ai),
            ("revised", Ink::Fuji),
            ("done", Ink::Koke)
        ]
    );
    insta::assert_snapshot!("fixture_binder", outline(&snap.tree));
    p.close().unwrap();
    assert_eq!(files(&root), before, "open + close writes nothing");
}

#[test]
fn snapshot_shape_is_stable() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let mut snap = p.snapshot().unwrap();
    snap.project.root = "<root>".into();
    snap.open.as_mut().unwrap().instance = "<open>".into();
    insta::assert_yaml_snapshot!("fixture_snapshot", snap);
}
