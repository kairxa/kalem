#![cfg(feature = "sync")]

use kalem_sync_engine::local::Opaque;
use kalem_sync_engine::model::B3;

use super::test_helpers::{copy_fixture, files_under, put_bytes};
use super::{held, id_line};
use crate::core::project::Project;
use crate::core::project::ids;

fn holding(path: &str, bytes: &[u8]) -> Opaque {
    let mut opaque = Opaque::new();
    opaque
        .entry(path.to_string())
        .or_default()
        .insert(B3::of(bytes));
    opaque
}

fn rescan(p: &Project) {
    p.lock().rescan();
}

fn id_at(p: &Project, path: &str) -> String {
    p.lock()
        .store
        .nodes
        .values()
        .find(|n| n.path == path)
        .unwrap_or_else(|| panic!("no node at {path}"))
        .id
        .clone()
}

fn count_at(p: &Project, path: &str) -> usize {
    p.lock()
        .store
        .nodes
        .values()
        .filter(|n| n.path == path)
        .count()
}

fn snapshot(root: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    files_under(root)
        .into_iter()
        .map(|rel| {
            let bytes = std::fs::read(root.join(&rel)).unwrap();
            (rel, bytes)
        })
        .collect()
}

#[test]
fn a_held_doc_stays_plain_until_it_changes() {
    let (_tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    let rel = "manuscript/j6/h6a-doc.md";
    let bytes = b"---\ntitle: Held\n---\nBody.\n";
    put_bytes(&root, rel, bytes);
    p.set_opaque(holding(rel, bytes));
    rescan(&p);
    assert_eq!(std::fs::read(root.join(rel)).unwrap(), bytes);
    let first = id_at(&p, rel);
    assert!(ids::is_valid(&first), "held node id {first:?}");
    rescan(&p);
    assert_eq!(std::fs::read(root.join(rel)).unwrap(), bytes);
    assert_eq!(id_at(&p, rel), first, "held id stable");
    let edited = b"---\ntitle: Held\n---\nBody, changed.\n";
    put_bytes(&root, rel, edited);
    rescan(&p);
    let now = std::fs::read(root.join(rel)).unwrap();
    assert_ne!(now, edited, "adoption rewrites the file");
    let id = id_at(&p, rel);
    assert_eq!(id, first, "adopted id is the held one");
    assert_eq!(
        id_line(rel, &now).as_deref(),
        Some(id.as_str()),
        "adopted id on disk"
    );
}

#[test]
fn a_held_folder_file_stays_plain_until_it_changes() {
    let (_tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    let rel = "manuscript/j6f/_folder.yaml";
    let bytes = b"title: J6\norder: []\n";
    put_bytes(&root, rel, bytes);
    p.set_opaque(holding(rel, bytes));
    rescan(&p);
    assert_eq!(std::fs::read(root.join(rel)).unwrap(), bytes);
    let node_path = "manuscript/j6f";
    let first = id_at(&p, node_path);
    assert!(ids::is_valid(&first), "held node id {first:?}");
    rescan(&p);
    assert_eq!(std::fs::read(root.join(rel)).unwrap(), bytes);
    assert_eq!(id_at(&p, node_path), first, "held id stable");
    let edited = b"title: J6 changed\norder: []\n";
    put_bytes(&root, rel, edited);
    rescan(&p);
    let now = std::fs::read(root.join(rel)).unwrap();
    assert_ne!(now, edited, "adoption rewrites the file");
    let id = id_at(&p, node_path);
    assert_eq!(id, first, "adopted id is the held one");
    assert_eq!(
        id_line(rel, &now).as_deref(),
        Some(id.as_str()),
        "adopted id on disk"
    );
}

#[test]
fn the_hold_matches_folded_directories_only() {
    let bytes = b"---\ntitle: Fold\n---\nBody.\n";
    {
        let (_tmp, root) = copy_fixture("en-id");
        let p = Project::open(&root).unwrap();
        let rel = "manuscript/CH1/x.md";
        put_bytes(&root, rel, bytes);
        p.set_opaque(holding("manuscript/ch1/x.md", bytes));
        rescan(&p);
        assert_eq!(
            std::fs::read(root.join(rel)).unwrap(),
            bytes,
            "folded directory held"
        );
        assert!(!id_at(&p, rel).is_empty(), "node present");
    }
    {
        let (_tmp, root) = copy_fixture("en-id");
        let p = Project::open(&root).unwrap();
        let rel = "manuscript/ch1/X.md";
        put_bytes(&root, rel, bytes);
        p.set_opaque(holding("manuscript/ch1/x.md", bytes));
        rescan(&p);
        let now = std::fs::read(root.join(rel)).unwrap();
        assert_ne!(now, bytes, "file name case differs: adopted");
        let id = id_at(&p, rel);
        assert_eq!(id_line(rel, &now).as_deref(), Some(id.as_str()));
    }
    {
        let (_tmp, root) = copy_fixture("en-id");
        let p = Project::open(&root).unwrap();
        let rel = "manuscript/CH1/x.md";
        let other = b"---\ntitle: Fold\n---\nOther body.\n";
        put_bytes(&root, rel, other);
        p.set_opaque(holding("manuscript/ch1/x.md", bytes));
        rescan(&p);
        let now = std::fs::read(root.join(rel)).unwrap();
        assert_ne!(now, other, "different bytes: adopted");
        let id = id_at(&p, rel);
        assert_eq!(id_line(rel, &now).as_deref(), Some(id.as_str()));
    }
}

#[test]
fn an_unheld_id_less_doc_is_still_adopted() {
    let (_tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    let rel = "manuscript/j6/plain.md";
    let bytes = b"---\ntitle: Plain\n---\nBody.\n";
    put_bytes(&root, rel, bytes);
    let mut opaque = Opaque::new();
    opaque
        .entry(rel.to_string())
        .or_default()
        .insert(B3::of(b"---\ntitle: Other\n---\nBody.\n"));
    opaque
        .entry("manuscript/j6/elsewhere.md".to_string())
        .or_default()
        .insert(B3::of(bytes));
    p.set_opaque(opaque);
    rescan(&p);
    let now = std::fs::read(root.join(rel)).unwrap();
    assert_ne!(now, bytes, "unheld file adopted");
    let id = id_at(&p, rel);
    assert_eq!(
        id_line(rel, &now).as_deref(),
        Some(id.as_str()),
        "adopted id on disk"
    );
}

#[test]
fn a_held_file_does_not_make_the_scan_incomplete() {
    let (_tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    let rel = "manuscript/j6/held.md";
    let bytes = b"---\ntitle: Held\n---\nBody.\n";
    put_bytes(&root, rel, bytes);
    p.set_opaque(holding(rel, bytes));
    rescan(&p);
    assert_eq!(
        std::fs::read(root.join(rel)).unwrap(),
        bytes,
        "file is held"
    );
    assert!(!p.lock().stale, "a held file is not incomplete");
}

#[test]
fn held_matches_exact_folded_and_hash() {
    let bytes = b"---\ntitle: U\n---\nBody.\n";
    let other = b"---\ntitle: V\n---\nBody.\n";
    let opaque = holding("manuscript/ch1/x.md", bytes);
    assert!(held(&opaque, "manuscript/ch1/x.md", bytes), "exact match");
    assert!(
        held(&opaque, "manuscript/CH1/x.md", bytes),
        "folded-directory match"
    );
    assert!(
        !held(&opaque, "manuscript/ch1/X.md", bytes),
        "file name case differs"
    );
    assert!(!held(&opaque, "manuscript/ch1/x.md", other), "hash differs");
    assert!(
        !held(&opaque, "manuscript/CH1/x.md", other),
        "hash differs at the fold"
    );
    assert!(
        !held(&opaque, "manuscript/ch2/x.md", bytes),
        "a key in another directory"
    );
    assert!(
        !held(&Opaque::new(), "manuscript/ch1/x.md", bytes),
        "an empty set"
    );
}

#[test]
fn a_seeded_open_holds_a_received_file() {
    {
        let (_tmp, root) = copy_fixture("en-id");
        let rel = "manuscript/j6b/seeded.md";
        let bytes = b"---\ntitle: Seeded\n---\nBody.\n";
        put_bytes(&root, rel, bytes);
        let p = Project::open_seeded(&root, holding(rel, bytes)).unwrap();
        assert_eq!(std::fs::read(root.join(rel)).unwrap(), bytes);
        let first = id_at(&p, rel);
        assert!(ids::is_valid(&first), "held node id {first:?}");
        rescan(&p);
        assert_eq!(std::fs::read(root.join(rel)).unwrap(), bytes);
        assert_eq!(id_at(&p, rel), first, "held id stable");
    }
    {
        let (_tmp, root) = copy_fixture("en-id");
        let rel = "manuscript/j6g/_folder.yaml";
        let bytes = b"title: J6\norder: []\n";
        put_bytes(&root, rel, bytes);
        let p = Project::open_seeded(&root, holding(rel, bytes)).unwrap();
        assert_eq!(std::fs::read(root.join(rel)).unwrap(), bytes);
        let node_path = "manuscript/j6g";
        let first = id_at(&p, node_path);
        assert!(ids::is_valid(&first), "held node id {first:?}");
        rescan(&p);
        assert_eq!(std::fs::read(root.join(rel)).unwrap(), bytes);
        assert_eq!(id_at(&p, node_path), first, "held id stable");
    }
}

#[test]
fn an_unseeded_open_adopts_as_before() {
    let bytes = b"---\ntitle: Plain\n---\nBody.\n";
    {
        let (_tmp, root) = copy_fixture("en-id");
        let rel = "manuscript/j6b/plain.md";
        put_bytes(&root, rel, bytes);
        let p = Project::open(&root).unwrap();
        let now = std::fs::read(root.join(rel)).unwrap();
        assert_ne!(now, bytes, "unseeded open adopts");
        let id = id_at(&p, rel);
        assert_eq!(
            id_line(rel, &now).as_deref(),
            Some(id.as_str()),
            "adopted id on disk"
        );
    }
    {
        let (_tmp, root) = copy_fixture("en-id");
        let rel = "manuscript/j6b/plain.md";
        put_bytes(&root, rel, bytes);
        let p = Project::open_seeded(&root, Opaque::new()).unwrap();
        let now = std::fs::read(root.join(rel)).unwrap();
        assert_ne!(now, bytes, "empty seed adopts");
        let id = id_at(&p, rel);
        assert_eq!(
            id_line(rel, &now).as_deref(),
            Some(id.as_str()),
            "adopted id on disk"
        );
    }
}

#[test]
fn the_hold_survives_a_seeded_reopen() {
    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j6b/reopen.md";
    let bytes = b"---\ntitle: Reopen\n---\nBody.\n";
    put_bytes(&root, rel, bytes);
    let p = Project::open_seeded(&root, holding(rel, bytes)).unwrap();
    assert_eq!(std::fs::read(root.join(rel)).unwrap(), bytes);
    drop(p);
    let p = Project::open_seeded(&root, holding(rel, bytes)).unwrap();
    rescan(&p);
    assert_eq!(
        std::fs::read(root.join(rel)).unwrap(),
        bytes,
        "reopen still holds"
    );
    let kids: Vec<_> = files_under(&root)
        .into_iter()
        .filter(|f| f.starts_with("manuscript/j6b/"))
        .collect();
    assert_eq!(kids, vec![rel.to_string()], "still one file");
    assert_eq!(count_at(&p, rel), 1, "one node at the path");
    let held_id = id_at(&p, rel);
    let edited = b"---\ntitle: Reopen\n---\nBody, changed.\n";
    put_bytes(&root, rel, edited);
    rescan(&p);
    let now = std::fs::read(root.join(rel)).unwrap();
    assert_ne!(now, edited, "adoption rewrites the file");
    let adopted = id_at(&p, rel);
    assert_eq!(adopted, held_id, "adopted id is the held one");
    assert_eq!(
        id_line(rel, &now).as_deref(),
        Some(adopted.as_str()),
        "adopted id on disk"
    );
    drop(p);
    let before = snapshot(&root);
    let p = Project::open_seeded(&root, holding(rel, bytes)).unwrap();
    let kept = std::fs::read(root.join(rel)).unwrap();
    assert_eq!(
        id_line(rel, &kept).as_deref(),
        Some(adopted.as_str()),
        "keeps the adopted id"
    );
    assert_eq!(id_at(&p, rel), adopted, "store id equals it");
    assert_eq!(snapshot(&root), before, "nothing is written");
}

#[test]
fn set_opaque_replaces_the_seed() {
    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j6b/replaced.md";
    let bytes = b"---\ntitle: Replaced\n---\nBody.\n";
    put_bytes(&root, rel, bytes);
    let p = Project::open_seeded(&root, holding(rel, bytes)).unwrap();
    assert_eq!(
        std::fs::read(root.join(rel)).unwrap(),
        bytes,
        "seeded open holds"
    );
    p.set_opaque(Opaque::new());
    rescan(&p);
    let now = std::fs::read(root.join(rel)).unwrap();
    assert_ne!(now, bytes, "the seed no longer applies: adopted");
    let id = id_at(&p, rel);
    assert_eq!(
        id_line(rel, &now).as_deref(),
        Some(id.as_str()),
        "adopted id on disk"
    );
}
