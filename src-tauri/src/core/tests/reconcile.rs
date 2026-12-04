use std::time::{Duration, SystemTime};

use unicode_normalization::UnicodeNormalization;

use super::*;
use crate::core::model::NodeKind;
use crate::core::project::ids::is_id;

#[test]
fn unlisted_files_are_appended_alphabetically_without_writing() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/kedatangan/zebra.md",
        "---\nid: zzzzzzzz\ntitle: Zebra\n---\n",
    );
    put(
        &root,
        "manuscript/kedatangan/Apel.md",
        "---\nid: aaaaaaaa\ntitle: Apel\n---\n",
    );
    let before = files(&root);
    let p = open(&root);
    let tree = p.binder_tree().unwrap();
    assert_eq!(
        titles(by_title(&tree, "Bab 1: Kedatangan")),
        ["Stasiun Gambir", "The Rooftop", "Apel", "Zebra"]
    );
    assert_eq!(files(&root), before, "reconcile alone writes nothing");
}

#[test]
fn dangling_ids_are_dropped_in_memory_and_fixed_on_the_next_write() {
    let (_t, root) = copy_fixture("en-id");
    std::fs::remove_file(root.join("manuscript/kedatangan/rooftop.md")).unwrap();
    let before = files(&root);
    let mut p = open(&root);
    let tree = p.binder_tree().unwrap();
    let ch = by_title(&tree, "Bab 1: Kedatangan");
    assert_eq!(titles(ch), ["Stasiun Gambir"]);
    assert_eq!(files(&root), before);
    let id = ch.id.clone();
    p.node_create(&id, NodeKind::Doc, "Baru", None, None)
        .unwrap();
    let raw = std::fs::read_to_string(root.join("manuscript/kedatangan/_folder.yaml")).unwrap();
    assert!(!raw.contains("r8w1n0te"), "{raw}");
}

#[test]
fn id_less_doc_is_adopted_with_one_minimal_write() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/kedatangan/catatan.md",
        "---\ntitle: Catatan # keep me\n---\nIsi.\n",
    );
    put(
        &root,
        "manuscript/kedatangan/bare.md",
        "No frontmatter at all.\n",
    );
    let before = files(&root);
    let p = open(&root);
    let after = files(&root);
    assert_eq!(
        changed(&before, &after),
        [
            "~manuscript/kedatangan/bare.md",
            "~manuscript/kedatangan/catatan.md"
        ]
    );
    let cat = String::from_utf8(after["manuscript/kedatangan/catatan.md"].clone()).unwrap();
    let id = &cat[8..16];
    assert!(is_id(id), "{cat}");
    assert_eq!(
        cat,
        format!("---\nid: {id}\ntitle: Catatan # keep me\n---\nIsi.\n")
    );
    let bare = String::from_utf8(after["manuscript/kedatangan/bare.md"].clone()).unwrap();
    assert!(bare.starts_with("---\nid: ") && bare.ends_with("---\nNo frontmatter at all.\n"));

    let tree = p.binder_tree().unwrap();
    assert_eq!(by_title(&tree, "Catatan").id, id);
    assert_eq!(
        by_title(&tree, "bare").title,
        "bare",
        "title falls back to the file name"
    );
    p.close().unwrap();
    let p2 = open(&root);
    assert_eq!(files(&root), after);
    assert_eq!(p2.binder_tree().unwrap(), tree);
}

#[test]
fn empty_id_and_duplicate_ids_are_reassigned() {
    let (_t, root) = copy_fixture("en-id");
    let dup = std::fs::read(root.join("manuscript/kedatangan/stasiun.md")).unwrap();
    std::fs::write(root.join("manuscript/kedatangan/stasiun-copy.md"), &dup).unwrap();
    put(
        &root,
        "manuscript/kedatangan/kosong.md",
        "---\nid:\ntitle: Kosong\n---\nx\n",
    );
    let p = open(&root);
    let tree = p.binder_tree().unwrap();
    let ch = by_title(&tree, "Bab 1: Kedatangan");
    let ids: Vec<&str> = ch.children.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids.len(), 4);
    assert_eq!(ids[0], "k7f3q2xd", "the original keeps its id");
    let mut uniq = ids.clone();
    uniq.sort();
    uniq.dedup();
    assert_eq!(uniq.len(), 4);
    assert!(ids.iter().all(|id| is_id(id)));
    let kosong = std::fs::read_to_string(root.join("manuscript/kedatangan/kosong.md")).unwrap();
    assert!(
        kosong.starts_with("---\nid: ") && kosong.ends_with("title: Kosong\n---\nx\n"),
        "{kosong}"
    );
}

#[test]
fn folder_without_folder_yaml_is_adopted_on_the_next_binder_change() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/Epilog/akhir.md",
        "---\nid: bbbbbbbb\ntitle: Akhir\n---\n",
    );
    let before = files(&root);
    let mut p = open(&root);
    assert_eq!(
        files(&root),
        before,
        "a sync client may still bring the real file"
    );
    let tree = p.binder_tree().unwrap();
    let ep = by_title(&tree, "Epilog");
    assert_eq!(ep.kind, NodeKind::Folder);
    assert_eq!(titles(ep), ["Akhir"]);
    let id = ep.id.clone();
    let created = p
        .node_create(&id, NodeKind::Doc, "Baru", None, None)
        .unwrap();
    let raw = std::fs::read_to_string(root.join("manuscript/Epilog/_folder.yaml")).unwrap();
    assert_eq!(
        raw,
        format!(
            "id: {id}\ntitle: Epilog\norder: [bbbbbbbb, {}]\n",
            created.id
        )
    );
}

#[test]
fn folder_without_folder_yaml_keeps_its_id_across_opens() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/Epilog/akhir.md",
        "---\nid: bbbbbbbb\ntitle: Akhir\n---\n",
    );
    let before = files(&root);
    let p = open(&root);
    let first = by_title(&p.binder_tree().unwrap(), "Epilog").id.clone();
    assert!(is_id(&first), "{first}");
    p.close().unwrap();
    let p2 = open(&root);
    assert_eq!(
        by_title(&p2.binder_tree().unwrap(), "Epilog").id,
        first,
        "the yaml-less folder keeps its id across opens"
    );
    assert_eq!(files(&root), before, "no open writes a _folder.yaml");
}

#[test]
fn folder_gaining_a_folder_yaml_keeps_its_derived_id() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/Epilog/akhir.md",
        "---\nid: bbbbbbbb\ntitle: Akhir\n---\n",
    );
    let p = open(&root);
    let first = by_title(&p.binder_tree().unwrap(), "Epilog").id.clone();
    put(
        &root,
        "manuscript/Epilog/_folder.yaml",
        "title: Epilog\norder: [bbbbbbbb]\n",
    );
    p.handle_fs_events(&[root.join("manuscript/Epilog/_folder.yaml")]);
    let raw = std::fs::read_to_string(root.join("manuscript/Epilog/_folder.yaml")).unwrap();
    assert!(
        raw.starts_with(&format!("id: {first}\n")),
        "the derived id is adopted into the new file: {raw}"
    );
    assert_eq!(
        by_title(&p.binder_tree().unwrap(), "Epilog").id,
        first,
        "the binder keeps the id"
    );
}

#[test]
fn orphan_tmp_files_older_than_a_minute_are_removed() {
    let (_t, root) = copy_fixture("en-id");
    let old = root.join("manuscript/kedatangan/rooftop.md.kalem-tmp");
    let fresh = root.join("manuscript/kedatangan/stasiun.md.kalem-tmp");
    let top = root.join("kalem.yaml.kalem-tmp");
    for p in [&old, &fresh, &top] {
        std::fs::write(p, "half-written").unwrap();
    }
    let two_min_ago = SystemTime::now() - Duration::from_secs(120);
    for p in [&old, &top] {
        std::fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(two_min_ago)
            .unwrap();
    }
    let p = open(&root);
    assert!(!old.exists() && !top.exists());
    assert!(
        fresh.exists(),
        "a tmp file younger than a minute may still be in use"
    );
    assert_eq!(
        titles(by_title(&p.binder_tree().unwrap(), "Bab 1: Kedatangan")).len(),
        2
    );
}

#[test]
fn hidden_files_other_files_and_sync_conflict_copies_are_ignored() {
    let (_t, root) = copy_fixture("en-id");
    put(&root, "manuscript/kedatangan/.DS_Store", "x");
    put(&root, "manuscript/kedatangan/notes.txt", "x");
    put(
        &root,
        "manuscript/kedatangan/rooftop.sync-conflict-20261022-101010-ABCDEFG.md",
        "---\nid: r8w1n0te\n---\nx",
    );
    put(
        &root,
        "manuscript/kedatangan/rooftop (Kai's conflicted copy 2026-10-22).md",
        "y",
    );
    let before = files(&root);
    let p = open(&root);
    assert_eq!(
        titles(by_title(&p.binder_tree().unwrap(), "Bab 1: Kedatangan")).len(),
        2
    );
    let after = files(&root);
    let mut moved: Vec<&str> = changed(&before, &after)
        .iter()
        .map(|c| match c.as_bytes()[0] {
            b'-' => "-",
            b'+' if c.starts_with("+.kalem/conflicts/") => "+",
            _ => "?",
        })
        .collect();
    moved.sort();
    assert_eq!(
        moved,
        ["+", "+", "+", "+", "-", "-"],
        "{:?}",
        changed(&before, &after)
    );
    let copies: Vec<&String> = after
        .keys()
        .filter(|k| k.starts_with(".kalem/conflicts/") && k.ends_with(".theirs.md"))
        .collect();
    assert_eq!(copies.len(), 2);
}

#[test]
fn non_ascii_titles_make_nfc_windows_safe_filenames() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let parent = p.binder_tree().unwrap().manuscript.children[1].id.clone();
    let nfd: String = "Café: Mélancolie?".nfd().collect();
    p.node_create(&parent, NodeKind::Doc, &nfd, None, None)
        .unwrap();
    p.node_create(&parent, NodeKind::Doc, "駅のホーム/再会*", None, None)
        .unwrap();
    p.node_create(&parent, NodeKind::Doc, "Satō Yūki", None, None)
        .unwrap();
    let names: Vec<String> = std::fs::read_dir(root.join("manuscript/departure"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    let want = "Café Mélancolie.md";
    assert!(names.iter().any(|n| n == want), "{names:?}");
    assert!(
        names.iter().all(|n| n.nfc().collect::<String>() == *n),
        "all NFC: {names:?}"
    );
    assert!(names.iter().any(|n| n == "駅のホーム再会.md"), "{names:?}");
    assert!(names.iter().any(|n| n == "Satō Yūki.md"), "{names:?}");
    let tree = p.binder_tree().unwrap();
    assert!(
        tree.manuscript.children[1]
            .children
            .iter()
            .any(|c| c.title == nfd)
    );
}
