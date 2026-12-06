use super::*;
use crate::core::model::{BinderNode, ExternalChange, NodeKind, WriteResult};
use crate::core::project::ids::is_valid;
use crate::core::store::hash;
use crate::core::watch::CoreEvent;

const STASIUN: &str = "k7f3q2xd";
const ROOFTOP: &str = "r8w1n0te";
const BAB1: &str = "c2m9v4pa";
#[cfg(unix)]
const DEPARTURE: &str = "d4p7rt2e";

fn by_id<'a>(tree: &'a BinderTree, id: &str) -> &'a BinderNode {
    fn find<'a>(n: &'a BinderNode, id: &str) -> Option<&'a BinderNode> {
        if n.id == id {
            return Some(n);
        }
        n.children.iter().find_map(|c| find(c, id))
    }
    find(&tree.manuscript, id)
        .or_else(|| tree.trash.iter().find_map(|n| find(n, id)))
        .unwrap_or_else(|| panic!("no node {id}"))
}

fn externals(events: &[CoreEvent]) -> Vec<&ExternalChange> {
    events
        .iter()
        .filter_map(|e| match e {
            CoreEvent::External(c) => Some(c),
            _ => None,
        })
        .collect()
}

fn assert_original_kept(p: &mut Project, root: &Path) {
    let tree = p.binder_tree().unwrap();
    assert_eq!(by_id(&tree, BAB1).path, "manuscript/kedatangan");
    assert_eq!(
        by_id(&tree, STASIUN).path,
        "manuscript/kedatangan/stasiun.md"
    );
    assert_eq!(
        by_id(&tree, ROOFTOP).path,
        "manuscript/kedatangan/rooftop.md"
    );
    let d = p.doc_read(STASIUN).unwrap();
    let body = format!("{}Typed after the copy.\n", d.body);
    assert!(matches!(
        p.doc_write(STASIUN, &body, &d.hash).unwrap(),
        WriteResult::Written { .. }
    ));
    let original = std::fs::read_to_string(root.join("manuscript/kedatangan/stasiun.md")).unwrap();
    assert!(original.contains("Typed after the copy."));
}

#[test]
fn copying_a_folder_while_open_leaves_the_original_its_ids() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let original = files(&root);
    for copy in ["kedatangan - Copy", "kedatangan (copy)", "kedatangan copy"] {
        let dest = root.join("manuscript").join(copy);
        copy_dir(&root.join("manuscript/kedatangan"), &dest);
        p.handle_fs_events(&[dest]);
    }
    let after = files(&root);
    for (path, bytes) in &original {
        assert_eq!(after.get(path), Some(bytes), "{path} must not be rewritten");
    }
    let early = root.join("manuscript/departure/stasiun.md");
    std::fs::copy(root.join("manuscript/kedatangan/stasiun.md"), &early).unwrap();
    p.handle_fs_events(&[early]);
    assert_original_kept(&mut p, &root);
}

#[test]
fn copies_made_while_closed_lose_to_the_shorter_path() {
    let (_t, root) = copy_fixture("en-id");
    copy_dir(
        &root.join("manuscript/kedatangan"),
        &root.join("manuscript/kedatangan - Copy"),
    );
    let mut p = open(&root);
    assert_original_kept(&mut p, &root);
}

#[cfg(unix)]
fn lock_dir(path: &Path, locked: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mode = if locked { 0o000 } else { 0o755 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_failed_rescan_keeps_moved_and_trashed_docs_reachable() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let locked = root.join("manuscript/locked");
    std::fs::create_dir(&locked).unwrap();
    lock_dir(&locked, true);
    if std::fs::read_dir(&locked).is_ok() {
        lock_dir(&locked, false);
        return;
    }

    let tree = p.node_move(STASIUN, DEPARTURE, 0).unwrap();
    assert_eq!(
        by_id(&tree, STASIUN).path,
        "manuscript/departure/stasiun.md"
    );
    let d = p.doc_read(STASIUN).unwrap();
    let body = format!("{}Saved after the move.\n", d.body);
    assert!(matches!(
        p.doc_write(STASIUN, &body, &d.hash).unwrap(),
        WriteResult::Written { .. }
    ));
    let moved = std::fs::read_to_string(root.join("manuscript/departure/stasiun.md")).unwrap();
    assert!(moved.contains("Saved after the move."));

    let tree = p.node_trash(ROOFTOP).unwrap();
    assert_eq!(by_id(&tree, ROOFTOP).path, "trash/rooftop.md");
    assert_eq!(
        tree.trash.iter().map(|n| &n.id).collect::<Vec<_>>(),
        [ROOFTOP]
    );
    assert!(p.doc_read(ROOFTOP).is_ok());
    let tree = p.node_restore(ROOFTOP).unwrap();
    assert_eq!(
        by_id(&tree, ROOFTOP).path,
        "manuscript/kedatangan/rooftop.md"
    );

    lock_dir(&locked, false);
    let events = p.retry_stale();
    assert_eq!(externals(&events), [&ExternalChange::TreeChanged]);
    assert!(p.retry_stale().is_empty(), "no longer stale");
}

#[test]
fn an_unreadable_file_does_not_stop_the_project_from_opening() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/kedatangan/rooftop.md",
        "---\ntitle: [oops\n---\nBody\n",
    );
    let before = files(&root);
    let p = open(&root);
    assert_eq!(files(&root), before, "the broken file is left alone");
    let tree = p.binder_tree().unwrap();
    assert_eq!(titles(by_id(&tree, BAB1)), ["Stasiun Gambir"]);
    put(
        &root,
        "manuscript/kedatangan/rooftop.md",
        "---\nid: r8w1n0te\ntitle: The Rooftop\n---\nBody\n",
    );
    assert_eq!(externals(&p.retry_stale()), [&ExternalChange::TreeChanged]);
    let tree = p.binder_tree().unwrap();
    assert_eq!(
        titles(by_id(&tree, BAB1)),
        ["Stasiun Gambir", "The Rooftop"]
    );
}

#[test]
fn a_doc_that_breaks_while_open_keeps_its_last_good_version() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let path = root.join("manuscript/kedatangan/stasiun.md");
    std::fs::write(&path, "---\ntitle: [oops\n---\nBody\n").unwrap();
    let events = p.handle_fs_events(&[path]);
    assert!(
        !externals(&events).contains(&&ExternalChange::DocRemoved { id: STASIUN.into() }),
        "{events:?}"
    );
    let tree = p.binder_tree().unwrap();
    assert_eq!(by_id(&tree, STASIUN).title, "Stasiun Gambir");
}

#[test]
fn a_scene_break_at_the_top_is_body_not_frontmatter() {
    let (_t, root) = copy_fixture("en-id");
    let text = "---\nThe rain had stopped.\n---\nShe left.";
    put(&root, "manuscript/kedatangan/hujan.md", text);
    let p = open(&root);
    let tree = p.binder_tree().unwrap();
    let hujan = by_id(&tree, BAB1)
        .children
        .iter()
        .find(|c| c.title == "hujan")
        .expect("adopted");
    assert_eq!(p.doc_read(&hujan.id).unwrap().body, text);
    let on_disk = std::fs::read_to_string(root.join("manuscript/kedatangan/hujan.md")).unwrap();
    assert_eq!(on_disk, format!("---\nid: {}\n---\n{text}", hujan.id));
}

#[test]
fn frontmatter_with_no_final_newline_survives_saves() {
    for close in ["---", "..."] {
        let (_t, root) = copy_fixture("en-id");
        put(
            &root,
            "manuscript/kedatangan/note.md",
            &format!("---\ntitle: Note\nstatus: draft\n{close}"),
        );
        let mut p = open(&root);
        let tree = p.binder_tree().unwrap();
        let id = by_id(&tree, BAB1)
            .children
            .iter()
            .find(|c| c.title == "Note")
            .unwrap()
            .id
            .clone();
        let d = p.doc_read(&id).unwrap();
        assert_eq!(d.body, "");
        let WriteResult::Written { hash: h1, .. } = p.doc_write(&id, "Hello", &d.hash).unwrap()
        else {
            panic!("first save")
        };
        let path = root.join("manuscript/kedatangan/note.md");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("---\nid: {id}\ntitle: Note\nstatus: draft\n{close}\nHello")
        );
        let r = p.doc_write(&id, "Hello\nmore\n", &h1).unwrap();
        assert_eq!(r.written_hash(), Some(hash(b"Hello\nmore\n")));
        let d = p.doc_read(&id).unwrap();
        assert_eq!(
            (d.meta.title.as_str(), d.meta.status.as_deref()),
            ("Note", Some("draft"))
        );
    }
}

#[test]
fn a_folder_arriving_without_its_folder_yaml_is_not_written_by_a_rescan() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    put(
        &root,
        "manuscript/Bab 2/kembali.md",
        "---\nid: kmbl0001\ntitle: Kembali\n---\nx\n",
    );
    let before = files(&root);
    let events = p.handle_fs_events(&[root.join("manuscript/Bab 2/kembali.md")]);
    assert_eq!(externals(&events), [&ExternalChange::TreeChanged]);
    assert_eq!(files(&root), before, "a rescan writes no _folder.yaml");
    let tree = p.binder_tree().unwrap();
    let id = tree.manuscript.children.last().unwrap().id.clone();
    assert_eq!(by_id(&tree, &id).title, "Bab 2");
    p.handle_fs_events(&[root.join("manuscript/Bab 2")]);
    assert_eq!(
        p.binder_tree()
            .unwrap()
            .manuscript
            .children
            .last()
            .unwrap()
            .id,
        id
    );

    put(
        &root,
        "manuscript/Bab 2/pulang.md",
        "---\nid: kmbl0002\ntitle: Pulang\n---\ny\n",
    );
    let real = "id: bab2real\ntitle: \"Bab 2: Pulang\"\norder: [kmbl0002, kmbl0001]\n";
    put(&root, "manuscript/Bab 2/_folder.yaml", real);
    p.handle_fs_events(&[root.join("manuscript/Bab 2/_folder.yaml")]);
    let tree = p.binder_tree().unwrap();
    let bab2 = by_id(&tree, "bab2real");
    assert_eq!(bab2.title, "Bab 2: Pulang");
    assert_eq!(titles(bab2), ["Pulang", "Kembali"]);
    assert_eq!(
        std::fs::read_to_string(root.join("manuscript/Bab 2/_folder.yaml")).unwrap(),
        real
    );
}

#[test]
fn a_rescan_never_creates_manuscript() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let tree = p.binder_tree().unwrap();
    std::fs::rename(root.join("manuscript"), root.join("elsewhere")).unwrap();
    let events = p.handle_fs_events(&[root.join("manuscript")]);
    assert!(events.is_empty(), "{events:?}");
    assert!(!root.join("manuscript").exists());
    assert_eq!(p.binder_tree().unwrap(), tree, "the old view stays");
    std::fs::rename(root.join("elsewhere"), root.join("manuscript")).unwrap();
    assert!(p.retry_stale().is_empty(), "back as it was");
    assert!(p.retry_stale().is_empty());
}

#[test]
fn unsafe_ids_from_disk_are_readopted_and_conflict_names_stay_inside() {
    let (_t, root) = copy_fixture("en-id");
    for (name, id) in [
        ("imp", "ch1/scene"),
        ("zk", "2024-01-01T10:00"),
        ("esc", "x/../../escaped"),
    ] {
        put(
            &root,
            &format!("manuscript/kedatangan/{name}.md"),
            &format!("---\nid: \"{id}\"\ntitle: {name}\n---\nIsi.\n"),
        );
    }
    let mut p = open(&root);
    let tree = p.binder_tree().unwrap();
    let docs: Vec<&BinderNode> = by_id(&tree, BAB1).children.iter().skip(2).collect();
    assert_eq!(docs.len(), 3);
    for doc in docs {
        assert!(is_valid(&doc.id) && !doc.id.contains('/'), "{}", doc.id);
        let d = p.doc_read(&doc.id).unwrap();
        let path = root.join(&doc.path);
        let theirs = std::fs::read_to_string(&path)
            .unwrap()
            .replace("Isi.", "Theirs.");
        std::fs::write(&path, theirs).unwrap();
        let WriteResult::Conflict { saved_to, .. } =
            p.doc_write(&doc.id, "Mine.\n", &d.hash).unwrap()
        else {
            panic!("expected a conflict")
        };
        let name = saved_to.strip_prefix(".kalem/conflicts/").unwrap();
        assert!(!name.contains('/') && !name.contains(".."), "{saved_to}");
        assert!(root.join(&saved_to).is_file());
    }
}

#[test]
fn recovery_files_are_named_safely_and_hold_the_body() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let rel = p
        .recovery_save("x/../../evil", "Bab 1: Pulang?", "Unsaved text.\n")
        .unwrap();
    assert!(
        rel.starts_with(".kalem/recovery/Bab 1 Pulang.xevil."),
        "{rel}"
    );
    assert!(rel.ends_with(".md"));
    assert_eq!(
        std::fs::read_to_string(root.join(&rel)).unwrap(),
        "Unsaved text.\n"
    );
    let again = p.recovery_save("gone0000", "Gone", "x").unwrap();
    assert_ne!(again, rel);
}

#[test]
fn a_synthetic_folder_is_written_when_trashed() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/Lepas/a.md",
        "---\nid: lepasaaa\ntitle: A\n---\n",
    );
    let mut p = open(&root);
    let tree = p.binder_tree().unwrap();
    let id = tree.manuscript.children.last().unwrap().id.clone();
    assert!(!root.join("manuscript/Lepas/_folder.yaml").exists());
    p.node_trash(&id).unwrap();
    let raw = std::fs::read_to_string(root.join("trash/Lepas/_folder.yaml")).unwrap();
    assert!(
        raw.starts_with(&format!("id: {id}\ntitle: Lepas\n")),
        "{raw}"
    );
    assert!(
        raw.contains("trashed_from: mnscrpt1") && raw.contains("order: [lepasaaa]"),
        "{raw}"
    );
    let tree = p.node_restore(&id).unwrap();
    assert_eq!(by_id(&tree, &id).kind, NodeKind::Folder);
    assert_eq!(titles(by_id(&tree, &id)), ["A"]);
}

#[test]
fn a_failed_codex_create_leaves_no_entry() {
    use crate::core::fs::fault::FaultFs;
    use crate::core::model::CodexKind;
    use std::sync::atomic::Ordering;
    let fx = super::codex::fixture();
    let setup = serde_json::json!({ "templates/character.md": "---\ntitle: C\ntemplate_for: character\n---\n" });
    let (_t, root) = super::codex::project(&fx, "en", Some(&setup));
    let fs = Arc::new(FaultFs::default());
    let mut p = open_with(fs.clone(), &root);
    let before = files(&root);
    let list = p.codex_list().unwrap();
    fs.fail_writes.store(1, Ordering::SeqCst);
    let e = p
        .codex_create(CodexKind::Character, "Ren", &[], None)
        .unwrap_err();
    assert_eq!(kind_of(e), "io");
    assert_eq!(changed(&before, &files(&root)), Vec::<String>::new());
    assert_eq!(p.codex_list().unwrap(), list);
    fs.fail_renames.store(6, Ordering::SeqCst);
    let e = p
        .codex_create(CodexKind::Character, "Ren", &[], None)
        .unwrap_err();
    assert_eq!(kind_of(e), "busy");
    assert_eq!(changed(&before, &files(&root)), Vec::<String>::new());
    assert_eq!(p.codex_list().unwrap(), list);
    p.codex_create(CodexKind::Character, "Ren", &[], None)
        .unwrap();
    assert!(root.join("codex/characters/Ren.md").is_file());
}

#[test]
fn disk_paths_never_climb_out_of_the_root() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let disk = crate::core::project::Disk::new(Arc::new(crate::core::fs::StdFs), &root);
    for rel in [
        "../../etc/passwd",
        "manuscript/../../../outside",
        "/etc/passwd",
        "./a/./b",
        "research//x.png",
    ] {
        let p = disk.abs(rel);
        assert!(p.starts_with(&root), "{rel} -> {}", p.display());
        assert!(
            p.components().all(|c| !matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::CurDir
            )),
            "{rel} -> {}",
            p.display()
        );
    }
    assert_eq!(
        disk.abs("manuscript/a.md"),
        root.join("manuscript").join("a.md")
    );
    #[cfg(windows)]
    for rel in ["C:\\Windows\\x", "..\\..\\x", "\\\\server\\share\\x"] {
        assert!(disk.abs(rel).starts_with(&root), "{rel}");
    }
}

#[test]
fn disk_io_refuses_paths_that_are_not_plain() {
    use crate::core::project::naming::plain_segment;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let mut disk = crate::core::project::Disk::new(Arc::new(crate::core::fs::StdFs), &root);
    let invalid = |r: crate::core::Result<()>| matches!(r, Err(crate::core::Error::Invalid(_)));
    let mut refused = vec![
        "..",
        "../outside",
        "manuscript/../../outside",
        "/etc/passwd",
        "manuscript//a.md",
        "manuscript/",
        "./a.md",
        "manuscript/./a.md",
        "a\0b.md",
    ];
    let windows_only = [
        "..\\outside",
        "manuscript\\a.md",
        "C:",
        "a:b.md",
        "manuscript/.. ",
        "manuscript/a.md.",
        "manuscript/a.md ",
        "CON",
        "research/COM1.md",
        "lpt3.txt",
    ];
    if cfg!(windows) {
        refused.extend(windows_only);
    }
    for rel in &refused {
        assert!(invalid(disk.read(rel).map(drop)), "read {rel:?}");
        assert!(invalid(disk.read_opt(rel).map(drop)), "read_opt {rel:?}");
        assert!(invalid(disk.stat(rel).map(drop)), "stat {rel:?}");
        assert!(invalid(disk.list(rel).map(drop)), "list {rel:?}");
        assert!(invalid(disk.is_link(rel).map(drop)), "is_link {rel:?}");
        assert!(invalid(disk.write(rel, b"x")), "write {rel:?}");
        assert!(invalid(disk.mkdir(rel)), "mkdir {rel:?}");
        assert!(invalid(disk.remove_file(rel)), "remove_file {rel:?}");
        assert!(invalid(disk.remove_dir(rel)), "remove_dir {rel:?}");
        assert!(invalid(disk.remove_link(rel)), "remove_link {rel:?}");
        assert!(invalid(disk.rename("a.md", rel)), "rename to {rel:?}");
        assert!(invalid(disk.rename(rel, "a.md")), "rename from {rel:?}");
    }
    for rel in windows_only {
        let last = rel.rsplit('/').next().unwrap();
        assert!(!plain_segment(last, true), "{rel:?}");
    }
    assert!(!root.exists(), "nothing was created");

    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(disk.stat("").unwrap().map(|e| e.is_dir), Some(true));
    assert!(disk.list("").unwrap().is_empty());
    disk.mkdir("manuscript").unwrap();
    disk.write("manuscript/a.md", b"fine").unwrap();
    assert_eq!(disk.read("manuscript/a.md").unwrap(), b"fine");
    #[cfg(unix)]
    for legal_here in ["Part 1: Start", "aux.md", "notes.", "a\\b.md"] {
        let rel = format!("manuscript/{legal_here}");
        disk.write(&rel, b"kept").unwrap();
        assert_eq!(disk.read(&rel).unwrap(), b"kept", "{rel:?}");
    }
}
