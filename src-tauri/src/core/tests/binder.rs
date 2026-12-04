use super::*;
use crate::core::Error;
use crate::core::model::NodeKind;

const CH1: &str = "c2m9v4pa";
const CH2: &str = "d4p7rt2e";
const STASIUN: &str = "k7f3q2xd";
const ROOFTOP: &str = "r8w1n0te";
const CAFE: &str = "h8n2v5qa";

#[test]
fn reorder_in_a_folder_changes_one_line_of_one_file() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let before = files(&root);
    let tree = p.node_move(ROOFTOP, CH1, 0).unwrap();
    assert_eq!(
        titles(by_title(&tree, "Bab 1: Kedatangan")),
        ["The Rooftop", "Stasiun Gambir"]
    );
    let after = files(&root);
    assert_eq!(
        changed(&before, &after),
        ["~manuscript/kedatangan/_folder.yaml"]
    );
    let key = "manuscript/kedatangan/_folder.yaml";
    assert_eq!(
        changed_lines(&before[key], &after[key]).unwrap(),
        [(
            "order: [k7f3q2xd, r8w1n0te]".into(),
            "order: [r8w1n0te, k7f3q2xd]".into()
        )]
    );
    let same = files(&root);
    p.node_move(ROOFTOP, CH1, 0).unwrap();
    assert_eq!(files(&root), same);
}

#[test]
fn cross_folder_move_changes_two_folder_files_and_moves_one_file() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let before = files(&root);
    let tree = p.node_move(ROOFTOP, CH2, 1).unwrap();
    assert_eq!(
        titles(by_title(&tree, "Departure")),
        ["Café Mélancolie", "The Rooftop", "駅のホーム"]
    );
    assert_eq!(
        by_title(&tree, "The Rooftop").path,
        "manuscript/departure/rooftop.md"
    );
    let after = files(&root);
    assert_eq!(
        changed(&before, &after),
        [
            "~manuscript/departure/_folder.yaml",
            "+manuscript/departure/rooftop.md",
            "~manuscript/kedatangan/_folder.yaml",
            "-manuscript/kedatangan/rooftop.md",
        ]
    );
    assert_eq!(
        after["manuscript/departure/rooftop.md"], before["manuscript/kedatangan/rooftop.md"],
        "the moved file is byte-identical"
    );
}

#[test]
fn move_onto_a_name_clash_gets_a_suffix() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/departure/rooftop.md",
        "---\nid: qqqqqqqq\ntitle: Other\n---\n",
    );
    let mut p = open(&root);
    let tree = p.node_move(ROOFTOP, CH2, 99).unwrap();
    let n = by_title(&tree, "The Rooftop");
    assert_eq!(n.path, "manuscript/departure/rooftop-2.md");
    assert_eq!(
        by_title(&tree, "Departure").children.last().unwrap().id,
        ROOFTOP,
        "index is clamped"
    );
}

#[test]
fn folder_moves_carry_their_children() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let tree = p.node_move(CH2, CH1, 1).unwrap();
    let dep = by_title(&tree, "Departure");
    assert_eq!(dep.path, "manuscript/kedatangan/departure");
    assert_eq!(titles(dep), ["Café Mélancolie", "駅のホーム"]);
    assert_eq!(
        by_title(&tree, "駅のホーム").path,
        "manuscript/kedatangan/departure/駅のホーム.md"
    );
    assert_eq!(
        p.doc_read("e5k1m3wz").unwrap().body,
        "The last train left without her.\n"
    );
}

#[test]
fn invalid_moves() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let manuscript = p.binder_tree().unwrap().manuscript.id;
    let inner = p
        .node_create(CH1, NodeKind::Folder, "Inner", None, None)
        .unwrap()
        .id;
    let cases = [
        (CH1, CH1),
        (CH1, &inner[..]),
        (ROOFTOP, STASIUN),
        (&manuscript[..], CH2),
    ];
    for (id, parent) in cases {
        assert!(
            matches!(p.node_move(id, parent, 0), Err(Error::Invalid(_))),
            "{id} → {parent}"
        );
    }
    assert!(matches!(
        p.node_move("nnnnnnnn", CH1, 0),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        p.node_move(ROOFTOP, "nnnnnnnn", 0),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn create_doc_and_folder() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let before = files(&root);
    let created = p
        .node_create(CH1, NodeKind::Doc, " Pasar Malam ", Some(1), None)
        .unwrap();
    assert_eq!(
        titles(by_title(&created.tree, "Bab 1: Kedatangan")),
        ["Stasiun Gambir", "Pasar Malam", "The Rooftop"]
    );
    let after = files(&root);
    assert_eq!(
        changed(&before, &after),
        [
            "+manuscript/kedatangan/Pasar Malam.md",
            "~manuscript/kedatangan/_folder.yaml"
        ]
    );
    assert_eq!(
        String::from_utf8_lossy(&after["manuscript/kedatangan/Pasar Malam.md"]),
        format!("---\nid: {}\ntitle: Pasar Malam\n---\n", created.id)
    );
    let read = p.doc_read(&created.id).unwrap();
    assert_eq!(read.body, "");

    let manuscript = created.tree.manuscript.id.clone();
    let folder = p
        .node_create(&manuscript, NodeKind::Folder, "Bab 3", None, None)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("manuscript/Bab 3/_folder.yaml")).unwrap(),
        format!("id: {}\ntitle: Bab 3\norder: []\n", folder.id)
    );
    let n = p
        .node_create(&folder.id, NodeKind::Doc, "Pasar Malam", None, None)
        .unwrap();
    assert_eq!(
        by_title(&n.tree, "Bab 3").children[0].path,
        "manuscript/Bab 3/Pasar Malam.md"
    );
    let dup = p
        .node_create(CH1, NodeKind::Doc, "pasar malam", None, None)
        .unwrap();
    assert!(
        dup.tree.manuscript.children[0]
            .children
            .iter()
            .any(|c| c.path == "manuscript/kedatangan/pasar malam-2.md")
    );
}

#[test]
fn create_rejects_bad_parents_and_titles() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    assert!(matches!(
        p.node_create(ROOFTOP, NodeKind::Doc, "x", None, None),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        p.node_create(CH1, NodeKind::Doc, " ", None, None),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        p.node_create("nnnnnnnn", NodeKind::Doc, "x", None, None),
        Err(Error::NotFound(_))
    ));
    let tree = p.node_trash(CH2).unwrap();
    assert_eq!(tree.trash[0].id, CH2);
    assert!(matches!(
        p.node_create(CH2, NodeKind::Doc, "x", None, None),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn title_change_renames_nothing() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let before = files(&root);
    let tree = p.node_rename(ROOFTOP, "Atap Gedung").unwrap();
    let n = by_title(&tree, "Atap Gedung");
    assert_eq!(n.path, "manuscript/kedatangan/rooftop.md");
    let after = files(&root);
    assert_eq!(
        changed(&before, &after),
        ["~manuscript/kedatangan/rooftop.md"]
    );
    let key = "manuscript/kedatangan/rooftop.md";
    assert_eq!(
        changed_lines(&before[key], &after[key]).unwrap(),
        [("title: The Rooftop".into(), "title: Atap Gedung".into())]
    );
    let tree = p.node_rename(CH1, "Bab Satu").unwrap();
    assert_eq!(by_title(&tree, "Bab Satu").path, "manuscript/kedatangan");
    assert!(matches!(p.node_rename(ROOFTOP, ""), Err(Error::Invalid(_))));
}

#[test]
fn rename_file_matches_the_title() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.node_rename(ROOFTOP, "Atap: Gedung?").unwrap();
    let tree = p.node_rename_file(ROOFTOP).unwrap();
    let n = by_title(&tree, "Atap: Gedung?");
    assert_eq!(n.id, ROOFTOP);
    assert_eq!(n.path, "manuscript/kedatangan/Atap Gedung.md");
    assert!(!root.join("manuscript/kedatangan/rooftop.md").exists());
    let before = files(&root);
    p.node_rename_file(ROOFTOP).unwrap();
    assert_eq!(files(&root), before);
    std::fs::create_dir(root.join("manuscript/Bab Satu")).unwrap();
    p.node_rename(CH1, "Bab Satu").unwrap();
    let tree = p.node_rename_file(CH1).unwrap();
    assert_eq!(by_title(&tree, "Bab Satu").path, "manuscript/Bab Satu-2");
    assert_eq!(
        by_title(&tree, "Atap: Gedung?").path,
        "manuscript/Bab Satu-2/Atap Gedung.md"
    );
}

#[test]
fn trash_and_restore_a_doc() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let tree = p.node_trash(ROOFTOP).unwrap();
    assert_eq!(
        titles(by_title(&tree, "Bab 1: Kedatangan")),
        ["Stasiun Gambir"]
    );
    let t = &tree.trash[0];
    assert_eq!(
        (t.id.as_str(), t.path.as_str()),
        (ROOFTOP, "trash/rooftop.md")
    );
    assert_eq!(t.trashed_from.as_deref(), Some(CH1));
    let raw = std::fs::read_to_string(root.join("trash/rooftop.md")).unwrap();
    assert!(raw.contains("trashed_from: c2m9v4pa\n"), "{raw}");
    assert!(
        raw.ends_with("> \"You came back,\" she said.\n"),
        "body kept"
    );
    assert!(matches!(p.node_trash(ROOFTOP), Err(Error::Invalid(_))));
    assert!(matches!(
        p.node_move(ROOFTOP, CH1, 0),
        Err(Error::Invalid(_))
    ));

    let tree = p.node_restore(ROOFTOP).unwrap();
    assert!(tree.trash.is_empty());
    let n = by_title(&tree, "The Rooftop");
    assert_eq!(
        (n.path.as_str(), n.trashed_from.as_ref()),
        ("manuscript/kedatangan/rooftop.md", None)
    );
    assert_eq!(
        titles(by_title(&tree, "Bab 1: Kedatangan")),
        ["Stasiun Gambir", "The Rooftop"]
    );
    let raw = std::fs::read_to_string(root.join("manuscript/kedatangan/rooftop.md")).unwrap();
    assert!(!raw.contains("trashed_from"));
}

#[test]
fn trash_a_folder_and_restore_when_its_parent_is_gone() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.node_trash(CAFE).unwrap();
    let tree = p.node_trash(CH2).unwrap();
    let dep = tree.trash.iter().find(|n| n.id == CH2).unwrap();
    assert_eq!(dep.path, "trash/departure");
    assert_eq!(
        titles(dep),
        ["駅のホーム"],
        "trashed folders keep their children"
    );
    assert!(
        matches!(p.node_restore("e5k1m3wz"), Err(Error::Invalid(_))),
        "only top-level trash items"
    );
    assert!(matches!(p.node_restore(STASIUN), Err(Error::Invalid(_))));
    let tree = p.node_restore(CAFE).unwrap();
    assert_eq!(
        by_title(&tree, "Café Mélancolie").path,
        "manuscript/café.md"
    );
    assert_eq!(tree.manuscript.children.last().unwrap().id, CAFE);
    p.node_trash(STASIUN).unwrap();
    let created = p
        .node_create(CH1, NodeKind::Doc, "stasiun", None, None)
        .unwrap();
    let tree = p.node_trash(&created.id).unwrap();
    let paths: Vec<&str> = tree.trash.iter().map(|n| n.path.as_str()).collect();
    assert!(
        paths.contains(&"trash/stasiun.md") && paths.contains(&"trash/stasiun-2.md"),
        "{paths:?}"
    );
    let manuscript = tree.manuscript.id.clone();
    assert!(matches!(p.node_trash(&manuscript), Err(Error::Invalid(_))));
}

#[test]
fn folder_meta_goes_to_folder_yaml() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let patch =
        serde_json::from_value(serde_json::json!({"status": "done", "synopsis": null})).unwrap();
    let meta = p.doc_set_meta(CH1, &patch).unwrap();
    assert_eq!(meta.status.as_deref(), Some("done"));
    assert_eq!(meta.synopsis, None);
    assert_eq!(meta.title, "Bab 1: Kedatangan");
    let raw = std::fs::read_to_string(root.join("manuscript/kedatangan/_folder.yaml")).unwrap();
    assert_eq!(
        raw,
        "id: c2m9v4pa\ntitle: \"Bab 1: Kedatangan\"\nlabel: chapter\nstatus: done\norder: [k7f3q2xd, r8w1n0te]\n"
    );
    assert_eq!(
        by_title(&p.binder_tree().unwrap(), "Bab 1: Kedatangan")
            .status
            .as_deref(),
        Some("done")
    );
}
