#![cfg(feature = "sync")]

use std::collections::HashMap;

use kalem_sync_engine::model::IdentOf;

use super::test_helpers::{copy_fixture, files_under, put, put_bytes, render_ident, scene};
use super::{FOLDER_FILE, id_line, ident_of};
use crate::core::project::Project;
use crate::core::project::ids;
use crate::core::project::reconcile::{parse_doc, parse_folder_file};
use crate::core::store::{Node, NodeData};

fn is_folder_file(rel: &str) -> bool {
    rel.rsplit('/').next().unwrap_or(rel) == FOLDER_FILE
}

fn node_path_for(rel: &str) -> &str {
    if is_folder_file(rel) {
        rel.rfind('/').map_or("", |i| &rel[..i])
    } else {
        rel
    }
}

#[test]
fn ident_of_matches_the_doc_store() {
    let (_tmp, root) = copy_fixture("en-id");
    put(&root, "manuscript/j5/good.md", &scene("j5good001", "Good"));
    put(
        &root,
        "manuscript/j5f/_folder.yaml",
        "id: j5fold001\ntitle: J5\norder: []\n",
    );
    put(
        &root,
        "manuscript/j5/broken-line.md",
        "---\nid: j5brok001\ntitle: [unclosed\n---\nBody.\n",
    );
    put(
        &root,
        "manuscript/j5/broken-none.md",
        "---\nid: [unclosed\n---\nBody.\n",
    );
    put(
        &root,
        "manuscript/j5/anchor.md",
        "---\nid: &a1 j5anch001\n---\nBody.\n",
    );
    put_bytes(
        &root,
        "manuscript/j5/raw-body.md",
        b"---\nid: j5rawb001\n---\n\xff\xfe binary\n",
    );
    put(
        &root,
        "manuscript/j5f-broken/_folder.yaml",
        "id: [unclosed\n",
    );
    put(
        &root,
        "manuscript/j5/slashed.md",
        "---\nid: ch1/scene\n---\nBody.\n",
    );
    put(&root, "manuscript/j5/plain.md", "Just body.\n");
    put(
        &root,
        "manuscript/j5f-noid/_folder.yaml",
        "title: No id\norder: []\n",
    );
    put(&root, "notes.md", &scene("j5out0001", "Notes"));
    put(&root, "research/x.txt", "not a note\n");
    put(
        &root,
        "trash/_folder.yaml",
        "id: j5trash01\ntitle: Trash\norder: []\n",
    );

    let mut before: Vec<(String, Vec<u8>)> = Vec::new();
    for rel in files_under(&root) {
        before.push((rel.clone(), std::fs::read(root.join(&rel)).unwrap()));
    }
    let dup_id = "j5dup0001";
    let dup_winner = "manuscript/j5t5a/win.md";
    let dup_loser = "manuscript/j5t5b/lose.md";
    put(&root, dup_winner, &scene(dup_id, "Winner"));
    put(&root, dup_loser, &scene(dup_id, "Loser"));

    let p = Project::open(&root).unwrap();
    let guard = p.lock();
    let by_path: HashMap<&str, &Node> = guard
        .store
        .nodes
        .values()
        .map(|n| (n.path.as_str(), n))
        .collect();
    for (rel, bytes) in &before {
        match ident_of(rel, bytes) {
            IdentOf::Id(x) => {
                let node = by_path.get(node_path_for(rel)).unwrap_or_else(|| {
                    panic!("{rel}: ident_of reads Id but the store has no node")
                });
                assert_eq!(node.id, x.as_str(), "{rel}: store id");
            }
            IdentOf::NoId => {
                let node = by_path
                    .get(node_path_for(rel))
                    .unwrap_or_else(|| panic!("{rel}: NoId but the store has no node"));
                let now = std::fs::read(root.join(rel)).unwrap();
                match ident_of(rel, &now) {
                    IdentOf::Id(x) => assert_eq!(x.as_str(), node.id, "{rel}: re-read id"),
                    other => panic!("{rel}: NoId file re-reads as {}", render_ident(&other)),
                }
            }
            IdentOf::Unparseable { .. } => {
                let line = id_line(rel, bytes);
                if is_folder_file(rel) {
                    let node = by_path
                        .get(node_path_for(rel))
                        .unwrap_or_else(|| panic!("{rel}: folder node missing"));
                    let NodeData::Folder { synthetic, .. } = &node.data else {
                        panic!("{rel}: folder file but doc node");
                    };
                    if *synthetic {
                        assert!(
                            parse_folder_file(bytes).is_err(),
                            "{rel}: synthetic node but the file parses"
                        );
                    } else {
                        let parsed = parse_folder_file(bytes)
                            .ok()
                            .and_then(|file| file.front.id)
                            .filter(|id| ids::is_valid(id));
                        assert_ne!(
                            parsed.as_deref(),
                            line.as_deref(),
                            "{rel}: read but parsed == line"
                        );
                        assert_eq!(Some(node.id.as_str()), parsed.as_deref(), "{rel}: read id");
                    }
                } else {
                    match by_path.get(rel.as_str()) {
                        None => {}
                        Some(node) => {
                            let parsed = parse_doc(bytes)
                                .ok()
                                .and_then(|front| front.id)
                                .filter(|id| ids::is_valid(id));
                            assert_ne!(
                                parsed.as_deref(),
                                line.as_deref(),
                                "{rel}: read but parsed == line"
                            );
                            assert_eq!(Some(node.id.as_str()), parsed.as_deref(), "{rel}: read id");
                        }
                    }
                }
            }
            IdentOf::Out => {
                if is_folder_file(rel) {
                    if let Some(node) = by_path.get(node_path_for(rel)) {
                        assert!(
                            matches!(
                                &node.data,
                                NodeData::Folder {
                                    synthetic: true,
                                    ..
                                }
                            ),
                            "{rel}: Out folder file was read"
                        );
                    }
                } else {
                    assert!(!by_path.contains_key(rel.as_str()), "{rel}: Out but read");
                }
            }
        }
    }
    let winner_id = by_path[dup_winner].id.clone();
    assert_eq!(winner_id, dup_id, "the holder keeps the id");
    match ident_of(dup_winner, &std::fs::read(root.join(dup_winner)).unwrap()) {
        IdentOf::Id(x) => assert_eq!(x.as_str(), dup_id, "winner re-read id"),
        other => panic!(
            "{dup_winner}: settled winner re-reads as {}",
            render_ident(&other)
        ),
    }
    let loser_id = by_path[dup_loser].id.clone();
    assert_ne!(loser_id, dup_id, "the loser was adopted with a fresh id");
    match ident_of(dup_loser, &std::fs::read(root.join(dup_loser)).unwrap()) {
        IdentOf::Id(x) => assert_eq!(x.as_str(), loser_id, "loser re-read id"),
        other => panic!(
            "{dup_loser}: adopted loser re-reads as {}",
            render_ident(&other)
        ),
    }
    let good_id = by_path["manuscript/j5/good.md"].id.clone();
    let folder_id = by_path["manuscript/j5f"].id.clone();
    drop(guard);

    put(
        &root,
        "manuscript/j5/good.md",
        "---\nid: j5good001\ntitle: [unclosed\n---\nBody.\n",
    );
    {
        let mut g = p.lock();
        g.rescan();
    }
    let broken = std::fs::read(root.join("manuscript/j5/good.md")).unwrap();
    match ident_of("manuscript/j5/good.md", &broken) {
        IdentOf::Unparseable { ident } => assert_eq!(
            ident.as_ref().map(|id| id.as_str()),
            Some("j5good001"),
            "kept doc ident"
        ),
        other => panic!("kept doc reads as {}", render_ident(&other)),
    }
    let guard = p.lock();
    let kept = guard
        .store
        .nodes
        .values()
        .find(|n| n.path == "manuscript/j5/good.md")
        .unwrap();
    assert_eq!(kept.id, good_id, "kept doc id");
    drop(guard);

    put(
        &root,
        "manuscript/j5f/_folder.yaml",
        "id: j5fold001\ntitle: [unclosed\n",
    );
    {
        let mut g = p.lock();
        g.rescan();
    }
    let broken = std::fs::read(root.join("manuscript/j5f/_folder.yaml")).unwrap();
    match ident_of("manuscript/j5f/_folder.yaml", &broken) {
        IdentOf::Unparseable { ident } => assert_eq!(
            ident.as_ref().map(|id| id.as_str()),
            Some("j5fold001"),
            "kept folder ident"
        ),
        other => panic!("kept folder reads as {}", render_ident(&other)),
    }
    let guard = p.lock();
    let kept = guard
        .store
        .nodes
        .values()
        .find(|n| n.path == "manuscript/j5f")
        .unwrap();
    assert_eq!(kept.id, folder_id, "kept folder id");
}
