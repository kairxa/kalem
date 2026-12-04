use std::sync::atomic::Ordering;

use super::*;
use crate::core::fs::fault::FaultFs;
use crate::core::model::{CheckpointReason, CodexKind, WriteResult};
use crate::core::watch::CoreEvent;

const STASIUN: &str = "k7f3q2xd";
const ROOFTOP: &str = "r8w1n0te";
const CHAPTER: &str = "c2m9v4pa";
const DEPARTURE: &str = "d4p7rt2e";

fn with_store() -> (TempDir, PathBuf, Project) {
    let (tmp, root) = copy_fixture("en-id");
    let mut p = open(&root);
    with_history(&mut p, &tmp.path().join("appdata/repos"));
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .expect("the first version");
    (tmp, root, p)
}

fn trash_files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    files(root)
        .into_iter()
        .filter(|(k, _)| k.starts_with("trash/") && k != "trash/.gitkeep")
        .collect()
}

fn write(p: &mut Project, id: &str, body: &str) {
    let h = p.doc_read(id).unwrap().hash;
    assert!(matches!(
        p.doc_write(id, body, &h).unwrap(),
        WriteResult::Written { .. }
    ));
}

#[test]
fn deletes_a_doc_a_folder_and_an_entry() {
    let (_t, root, mut p) = with_store();
    p.node_trash(ROOFTOP).unwrap();
    let path = |p: &Project, id: &str| {
        p.binder_tree()
            .unwrap()
            .trash
            .iter()
            .find(|n| n.id == id)
            .unwrap()
            .path
            .clone()
    };
    let rooftop = path(&p, ROOFTOP);
    let d = p.trash_delete(ROOFTOP).unwrap();
    assert_eq!(d.removed, [ROOFTOP]);
    let cp = d.checkpoint.expect("history is on");
    assert_eq!(cp.reason, Some(CheckpointReason::BeforeDelete));
    assert!(d.unused_assets.is_empty());
    assert!(!root.join(&rooftop).exists());
    assert!(d.tree.trash.is_empty());
    assert!(p.doc_read(ROOFTOP).is_err(), "gone from the store");

    p.node_trash(CHAPTER).unwrap();
    let folder = path(&p, CHAPTER);
    let d = p.trash_delete(CHAPTER).unwrap();
    assert_eq!(d.removed, [CHAPTER, STASIUN]);
    assert!(!root.join(&folder).exists());
    assert!(root.join("trash").is_dir(), "trash/ itself stays");

    let entry = p
        .codex_create(CodexKind::Place, "Pelabuhan", &[], None)
        .unwrap()
        .id;
    p.node_trash(&entry).unwrap();
    let d = p.trash_delete(&entry).unwrap();
    assert_eq!(d.removed, std::slice::from_ref(&entry));
    assert!(p.codex_list().unwrap().iter().all(|e| e.id != entry));

    let reasons: Vec<_> = p
        .history_list(None)
        .unwrap()
        .iter()
        .filter_map(|v| v.reason)
        .collect();
    assert_eq!(
        reasons
            .iter()
            .filter(|r| **r == CheckpointReason::BeforeDelete)
            .count(),
        3
    );
}

#[test]
fn only_top_level_trash_nodes() {
    let (_t, _root, mut p) = with_store();
    let ms = p.snapshot().unwrap().tree.manuscript.id;
    p.node_trash(CHAPTER).unwrap();
    for (id, want) in [
        (DEPARTURE, "invalid"),
        (ms.as_str(), "invalid"),
        (STASIUN, "invalid"),
        ("nope1234", "not_found"),
    ] {
        assert_eq!(kind_of(p.trash_delete(id).unwrap_err()), want, "{id}");
    }
    assert_eq!(p.binder_tree().unwrap().trash.len(), 1, "nothing removed");
}

#[test]
fn the_checkpoint_brings_the_files_back() {
    let (_t, root, mut p) = with_store();
    p.node_trash(CHAPTER).unwrap();
    p.node_trash(DEPARTURE).unwrap();
    let before = trash_files(&root);
    assert!(before.len() >= 6, "{:?}", before.keys());
    let d = p.trash_empty().unwrap();
    assert_eq!(d.removed.len(), 6, "two folders, four docs");
    assert!(trash_files(&root).is_empty());
    let cp = d.checkpoint.unwrap();
    p.history_restore(None, &cp.id).unwrap();
    assert_eq!(trash_files(&root), before, "byte-identical");
    let tree = p.binder_tree().unwrap();
    let mut back: Vec<&str> = tree.trash.iter().map(|n| n.id.as_str()).collect();
    back.sort();
    assert_eq!(back, [CHAPTER, DEPARTURE]);
}

#[test]
fn an_empty_trash_makes_no_checkpoint() {
    let (_t, _root, mut p) = with_store();
    let versions = p.history_list(None).unwrap().len();
    let d = p.trash_empty().unwrap();
    assert!(d.removed.is_empty() && d.checkpoint.is_none());
    assert_eq!(p.history_list(None).unwrap().len(), versions);
    p.node_trash(ROOFTOP).unwrap();
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    let d = p.trash_empty().unwrap();
    assert!(d.checkpoint.is_some());
}

#[test]
fn history_off_still_deletes() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.node_trash(ROOFTOP).unwrap();
    let d = p.trash_empty().unwrap();
    assert_eq!(d.removed, [ROOFTOP]);
    assert!(d.checkpoint.is_none());
    assert!(trash_files(&root).is_empty());
}

#[test]
fn a_failure_part_way_keeps_store_and_disk_in_step() {
    let (_t, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let mut p = open_with(fs.clone(), &root);
    p.node_trash(ROOFTOP).unwrap();
    p.node_trash(DEPARTURE).unwrap();
    fs.ok_removes.store(1, Ordering::SeqCst);
    fs.fail_removes.store(1, Ordering::SeqCst);
    let err = p.trash_empty().unwrap_err();
    assert!(matches!(kind_of(err).as_str(), "io" | "busy"));
    let tree = p.binder_tree().unwrap();
    assert_eq!(tree, open(&root).binder_tree().unwrap());
    let left: Vec<&str> = tree.trash.iter().map(|n| n.id.as_str()).collect();
    assert!(!left.is_empty(), "the rest stays in the trash");
}

#[test]
fn unused_assets_are_listed_and_kept() {
    let (_t, root, mut p) = with_store();
    let only = p
        .asset_add("only.png", &super::assets::png(12, 8))
        .unwrap()
        .asset
        .path;
    let shared = p
        .asset_add("shared.jpg", &super::assets::jpeg(12, 8))
        .unwrap()
        .asset
        .path;
    let older = p
        .asset_add("older.png", &super::assets::png(4, 4))
        .unwrap()
        .asset
        .path;
    let rel = |doc: &str, a: &str| crate::core::assets::relative(doc, a);
    write(
        &mut p,
        ROOFTOP,
        &format!(
            "![]({})\n\n![]({})\n\n![](../../_assets/missing-000000000000.png)\n",
            rel("manuscript/kedatangan/rooftop.md", &only),
            rel("manuscript/kedatangan/rooftop.md", &shared)
        ),
    );
    write(
        &mut p,
        STASIUN,
        &format!(
            "![]({})\n",
            rel("manuscript/kedatangan/stasiun.md", &shared)
        ),
    );
    p.node_trash(ROOFTOP).unwrap();
    let d = p.trash_delete(ROOFTOP).unwrap();
    assert_eq!(d.unused_assets, std::slice::from_ref(&only));
    assert!(root.join(&only).exists(), "kept on disk");
    assert!(root.join(&older).exists());
    let refs: Vec<(String, u32)> = p
        .assets_list()
        .unwrap()
        .into_iter()
        .map(|a| (a.path, a.refs))
        .collect();
    assert!(refs.contains(&(shared, 1)));
}

#[test]
fn our_removals_are_no_news() {
    let (_t, root, mut p) = with_store();
    p.node_trash(CHAPTER).unwrap();
    let folder = p.binder_tree().unwrap().trash[0].path.clone();
    let mut paths = vec![root.join(&folder)];
    for e in std::fs::read_dir(root.join(&folder)).unwrap() {
        paths.push(e.unwrap().path());
    }
    p.trash_delete(CHAPTER).unwrap();
    let events = p.handle_fs_events(&paths);
    assert!(
        !events.iter().any(|e| matches!(e, CoreEvent::External(_))),
        "{events:?}"
    );
}

fn trashed_chapter(p: &mut Project) -> String {
    p.node_trash(CHAPTER).unwrap();
    p.binder_tree()
        .unwrap()
        .trash
        .iter()
        .find(|n| n.id == CHAPTER)
        .unwrap()
        .path
        .clone()
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_project_is_removed_never_followed() {
    for history in [true, false] {
        let (tmp, root, mut p) = if history {
            with_store()
        } else {
            let (tmp, root) = copy_fixture("en-id");
            let p = open(&root);
            (tmp, root, p)
        };
        let outside = tmp.path().join("Dropbox/Research");
        std::fs::create_dir_all(outside.join("deep")).unwrap();
        std::fs::write(outside.join("notes.md"), "mine").unwrap();
        std::fs::write(outside.join("deep/map.png"), super::assets::png(4, 4)).unwrap();
        let lone = tmp.path().join("lone.txt");
        std::fs::write(&lone, "keep me").unwrap();
        let folder = trashed_chapter(&mut p);
        std::os::unix::fs::symlink(&outside, root.join(&folder).join("refs")).unwrap();
        std::os::unix::fs::symlink(&lone, root.join(&folder).join("lone.txt")).unwrap();
        std::fs::create_dir_all(root.join(&folder).join("sub")).unwrap();
        std::os::unix::fs::symlink(&outside, root.join(&folder).join("sub/again")).unwrap();
        let d = p.trash_delete(CHAPTER).unwrap();
        assert!(
            d.removed.contains(&CHAPTER.to_string()),
            "history {history}"
        );
        assert!(!root.join(&folder).exists(), "history {history}");
        assert_eq!(
            std::fs::read_to_string(outside.join("notes.md")).unwrap(),
            "mine"
        );
        assert!(outside.join("deep/map.png").exists(), "history {history}");
        assert_eq!(std::fs::read_to_string(&lone).unwrap(), "keep me");
        assert!(d.kept.is_empty(), "a link is no file to keep: {:?}", d.kept);
    }
}

#[test]
fn files_history_cannot_hold_are_moved_to_kept_not_deleted() {
    let (_t, root, mut p) = with_store();
    let gi = root.join(".gitignore");
    let mut text = std::fs::read_to_string(&gi).unwrap_or_default();
    text.push_str("*.psd\n");
    std::fs::write(&gi, text).unwrap();
    let folder = trashed_chapter(&mut p);
    let dir = root.join(&folder);
    std::fs::File::create(dir.join("scan.pdf"))
        .unwrap()
        .set_len(crate::core::git::MAX_FILE + 1024 * 1024)
        .unwrap();
    std::fs::create_dir_all(dir.join("old")).unwrap();
    std::fs::write(
        dir.join("old/stasiun.sync-conflict-20261020-101010-ABCDEFG.md"),
        "their version",
    )
    .unwrap();
    std::fs::write(dir.join("art.psd"), "layers").unwrap();
    std::fs::write(dir.join("readme.txt"), "plain").unwrap();
    let d = p.trash_delete(CHAPTER).unwrap();
    assert!(!dir.exists(), "the folder goes");
    let mut kept = d.kept.clone();
    kept.sort();
    assert_eq!(kept.len(), 3, "{kept:?}");
    for k in &kept {
        assert!(k.starts_with(".kalem/kept/"), "{k}");
        assert!(root.join(k).is_file(), "{k}");
    }
    let name = folder.trim_start_matches("trash/");
    let find = |end: &str| {
        kept.iter()
            .find(|k| k.ends_with(&format!("{name}/{end}")))
            .unwrap_or_else(|| panic!("{end} in {kept:?}"))
            .clone()
    };
    assert_eq!(
        std::fs::metadata(root.join(find("scan.pdf")))
            .unwrap()
            .len(),
        crate::core::git::MAX_FILE + 1024 * 1024
    );
    assert_eq!(
        std::fs::read_to_string(
            root.join(find("old/stasiun.sync-conflict-20261020-101010-ABCDEFG.md"))
        )
        .unwrap(),
        "their version"
    );
    assert_eq!(
        std::fs::read_to_string(root.join(find("art.psd"))).unwrap(),
        "layers"
    );
    p.history_restore(None, &d.checkpoint.unwrap().id).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("readme.txt")).unwrap(),
        "plain"
    );
    assert!(
        p.binder_tree()
            .unwrap()
            .trash
            .iter()
            .all(|n| !n.path.starts_with(".kalem"))
    );
}

#[test]
fn with_history_off_nothing_is_kept() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let folder = trashed_chapter(&mut p);
    std::fs::write(root.join(&folder).join("x (conflicted copy).md"), "c").unwrap();
    let d = p.trash_delete(CHAPTER).unwrap();
    assert!(d.kept.is_empty());
    assert!(!root.join(&folder).exists());
    assert!(!root.join(".kalem/kept").exists());
}
