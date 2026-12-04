use super::*;
use crate::core::counts::count;
use crate::core::model::{Counts, NodeKind, WriteResult};

const CH1: &str = "c2m9v4pa";
const CH2: &str = "d4p7rt2e";
const STASIUN: &str = "k7f3q2xd";
const ROOFTOP: &str = "r8w1n0te";
const CAFE: &str = "h8n2v5qa";
const STASIUN_PATH: &str = "manuscript/kedatangan/stasiun.md";

fn find<'a>(n: &'a BinderNode, id: &str) -> Option<&'a BinderNode> {
    if n.id == id {
        return Some(n);
    }
    n.children.iter().find_map(|c| find(c, id))
}

fn node<'a>(tree: &'a BinderTree, id: &str) -> &'a BinderNode {
    find(&tree.manuscript, id)
        .or_else(|| tree.trash.iter().find_map(|n| find(n, id)))
        .unwrap_or_else(|| panic!("no node {id}"))
}

fn words(tree: &BinderTree, id: &str) -> u32 {
    node(tree, id).counts.words
}

fn assert_consistent(p: &Project, tree: &BinderTree) {
    fn walk(p: &Project, n: &BinderNode) -> Counts {
        let want = match n.kind {
            NodeKind::Doc => count(&p.doc_read(&n.id).unwrap().body),
            NodeKind::Folder => n.children.iter().fold(Counts::default(), |a, c| {
                let x = walk(p, c);
                Counts {
                    words: a.words + x.words,
                    chars: a.chars + x.chars,
                }
            }),
        };
        assert_eq!(n.counts, want, "{} {}", n.title, n.id);
        want
    }
    walk(p, &tree.manuscript);
    for t in &tree.trash {
        walk(p, t);
    }
}

#[test]
fn counts_after_open() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let tree = p.binder_tree().unwrap();
    assert_eq!(
        node(&tree, STASIUN).counts,
        Counts {
            words: 15,
            chars: 83
        },
        "markup, CriticMarkup comment and footnote marks excluded"
    );
    assert_eq!(words(&tree, ROOFTOP), 14);
    assert_eq!(words(&tree, CH1), 29);
    assert_eq!(words(&tree, CH2), 17);
    assert_eq!(tree.manuscript.counts.words, 46);
    assert_consistent(&p, &tree);
}

#[test]
fn counts_after_create_and_write() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let created = p
        .node_create(CH1, NodeKind::Doc, "Baru", None, None)
        .unwrap();
    assert_eq!(node(&created.tree, &created.id).counts, Counts::default());
    assert_eq!(words(&created.tree, CH1), 29);

    let d = p.doc_read(&created.id).unwrap();
    let body = "Satu **dua** tiga.\n";
    let r = p.doc_write(&created.id, body, &d.hash).unwrap();
    let WriteResult::Written { counts, .. } = r else {
        panic!("{r:?}")
    };
    assert_eq!(counts, count(body));
    assert_eq!(counts.words, 3);
    let tree = p.binder_tree().unwrap();
    assert_eq!(words(&tree, &created.id), 3);
    assert_eq!(words(&tree, CH1), 32);
    assert_eq!(tree.manuscript.counts.words, 49);
    assert_consistent(&p, &tree);

    let again = p.doc_write(&created.id, body, "stale-hash").unwrap();
    assert!(matches!(again, WriteResult::Written { counts: c, .. } if c == counts));
}

#[test]
fn counts_after_move_trash_and_restore() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let tree = p.node_move(ROOFTOP, CH2, 0).unwrap();
    assert_eq!(words(&tree, CH1), 15);
    assert_eq!(words(&tree, CH2), 31);
    assert_eq!(tree.manuscript.counts.words, 46);
    assert_consistent(&p, &tree);

    let tree = p.node_trash(CH2).unwrap();
    assert_eq!(tree.manuscript.counts.words, 15, "the trash is not counted");
    assert_eq!(words(&tree, CH2), 31, "a trashed folder keeps its sum");
    assert_eq!(
        p.session_status(crate::core::model::SessionMode::AppOpened)
            .unwrap()
            .project,
        tree.manuscript.counts
    );
    assert_consistent(&p, &tree);

    let tree = p.node_restore(CH2).unwrap();
    assert_eq!(tree.manuscript.counts.words, 46);
    assert_consistent(&p, &tree);
    assert_eq!(words(&tree, CAFE), 11);
}

#[test]
fn counts_after_an_external_edit() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let path = root.join(STASIUN_PATH);
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("Dia teringat Kai.", "Dia teringat Kai lagi dan lagi.");
    std::fs::write(&path, text).unwrap();
    p.handle_fs_events(&[path]);
    let tree = p.binder_tree().unwrap();
    assert_eq!(words(&tree, STASIUN), 18);
    assert_eq!(words(&tree, CH1), 32);
    assert_eq!(tree.manuscript.counts.words, 49);
    assert_consistent(&p, &tree);
}
