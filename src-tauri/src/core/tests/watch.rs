use std::sync::{Arc, mpsc};
use std::time::Duration;

use super::*;
use crate::core::model::{ExternalChange, NodeKind, WriteResult};
use crate::core::store::hash;
use crate::core::watch::CoreEvent;

const STASIUN: &str = "k7f3q2xd";
const STASIUN_PATH: &str = "manuscript/kedatangan/stasiun.md";

fn ext(e: &CoreEvent) -> &ExternalChange {
    match e {
        CoreEvent::External(c) => c,
        other => panic!("{other:?}"),
    }
}

#[test]
fn external_edit_to_a_clean_doc_reloads_it() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let path = root.join(STASIUN_PATH);
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("Hujan", "Gerimis");
    std::fs::write(&path, &text).unwrap();
    let events = p.handle_fs_events(&[path]);
    let d = p.doc_read(STASIUN).unwrap();
    assert!(d.body.starts_with("Gerimis"));
    assert_eq!(
        events.iter().map(ext).collect::<Vec<_>>(),
        [
            &ExternalChange::DocModified {
                id: STASIUN.into(),
                hash: d.hash.clone()
            },
            &ExternalChange::TreeChanged
        ]
    );

    let path = root.join(STASIUN_PATH);
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("Gerimis", "Gerimiz");
    std::fs::write(&path, &text).unwrap();
    let events = p.handle_fs_events(&[path]);
    let d = p.doc_read(STASIUN).unwrap();
    assert_eq!(
        events.iter().map(ext).collect::<Vec<_>>(),
        [&ExternalChange::DocModified {
            id: STASIUN.into(),
            hash: d.hash
        }]
    );
}

#[test]
fn external_edit_to_a_dirty_doc_keeps_mine_and_saves_theirs() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let d = p.doc_read(STASIUN).unwrap();
    let mine = format!("{}Tambahan saya.\n", d.body);
    let path = root.join(STASIUN_PATH);
    let theirs = std::fs::read_to_string(&path)
        .unwrap()
        .replace("Hujan", "Gerimis");
    std::fs::write(&path, &theirs).unwrap();
    let events = p.handle_fs_events(std::slice::from_ref(&path));
    assert!(matches!(
        ext(&events[0]),
        ExternalChange::DocModified { .. }
    ));

    let WriteResult::Conflict {
        theirs_hash,
        saved_to,
    } = p.doc_write(STASIUN, &mine, &d.hash).unwrap()
    else {
        panic!("expected a conflict")
    };
    assert_eq!(
        std::fs::read_to_string(root.join(&saved_to)).unwrap(),
        theirs
    );
    assert_eq!(
        p.doc_write(STASIUN, &mine, &theirs_hash)
            .unwrap()
            .written_hash(),
        Some(hash(mine.as_bytes()))
    );
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .ends_with("Tambahan saya.\n")
    );
    assert!(
        p.handle_fs_events(&[path, root.join(&saved_to)]).is_empty(),
        "own writes are silent"
    );
}

#[test]
fn own_writes_trigger_no_event() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let d = p.doc_read(STASIUN).unwrap();
    p.doc_write(STASIUN, "Baru.\n", &d.hash).unwrap();
    let mut paths = vec![
        root.join(STASIUN_PATH),
        root.join(format!("{STASIUN_PATH}.kalem-tmp")),
    ];
    let c = p
        .node_create("c2m9v4pa", NodeKind::Doc, "Baru", None, None)
        .unwrap();
    p.node_move("r8w1n0te", "d4p7rt2e", 0).unwrap();
    p.node_trash(&c.id).unwrap();
    paths.extend(
        [
            "manuscript/kedatangan/Baru.md",
            "trash/Baru.md",
            "manuscript/kedatangan/_folder.yaml",
            "manuscript/departure/_folder.yaml",
            "manuscript/kedatangan/rooftop.md",
            "manuscript/departure/rooftop.md",
            ".kalem/local/x",
        ]
        .map(|r| root.join(r)),
    );
    assert_eq!(p.handle_fs_events(&paths), []);
}

#[test]
fn external_tree_changes() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    put(
        &root,
        "manuscript/kedatangan/baru.md",
        "---\nid: bbbbbbbb\n---\nx\n",
    );
    let ev = p.handle_fs_events(&[root.join("manuscript/kedatangan/baru.md")]);
    assert_eq!(
        ev.iter().map(ext).collect::<Vec<_>>(),
        [&ExternalChange::TreeChanged]
    );

    std::fs::remove_file(root.join("manuscript/kedatangan/rooftop.md")).unwrap();
    let ev = p.handle_fs_events(&[root.join("manuscript/kedatangan/rooftop.md")]);
    assert_eq!(
        ev.iter().map(ext).collect::<Vec<_>>(),
        [
            &ExternalChange::DocRemoved {
                id: "r8w1n0te".into()
            },
            &ExternalChange::TreeChanged
        ]
    );
    let path = root.join("manuscript/departure/café.md");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("Café Mélancolie", "Kafe");
    std::fs::write(&path, text).unwrap();
    let ev = p.handle_fs_events(&[path]);
    assert_eq!(ev.len(), 2);
    assert!(matches!(ext(&ev[0]), ExternalChange::DocModified { id, .. } if id == "h8n2v5qa"));
    assert_eq!(ext(&ev[1]), &ExternalChange::TreeChanged);
}

#[test]
fn kalem_yaml_change_reloads_the_project() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let path = root.join("kalem.yaml");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("unit: words", "unit: chars");
    std::fs::write(&path, text).unwrap();
    let ev = p.handle_fs_events(std::slice::from_ref(&path));
    match &ev[..] {
        [CoreEvent::Reloaded(s)] => {
            assert_eq!(s.project.targets.unit, crate::core::model::CountUnit::Chars)
        }
        other => panic!("{other:?}"),
    }
    std::fs::write(&path, "format: [\n").unwrap();
    assert!(p.handle_fs_events(&[path]).is_empty());
    assert_eq!(
        p.snapshot().unwrap().project.targets.unit,
        crate::core::model::CountUnit::Chars
    );
}

#[test]
fn book_set_is_a_self_write() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let path = root.join("kalem.yaml");
    p.book_set(&crate::core::model::BookPatch {
        logline: Some(Some("A ferry that never came.".into())),
        synopsis: Some(Some("Mara waits.".into())),
    })
    .unwrap();
    assert_eq!(p.handle_fs_events(std::slice::from_ref(&path)), []);
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("A ferry that never came.", "Another ferry.");
    std::fs::write(&path, text).unwrap();
    match &p.handle_fs_events(&[path])[..] {
        [CoreEvent::Reloaded(s)] => {
            assert_eq!(s.project.logline.as_deref(), Some("Another ferry."))
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn real_watcher_reports_external_edits_and_ignores_own_writes() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    p.start_watching(Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    }));
    std::thread::sleep(Duration::from_millis(200));

    let d = p.doc_read(STASIUN).unwrap();
    p.doc_write(STASIUN, "Tulisan saya.\n", &d.hash).unwrap();
    assert!(
        rx.recv_timeout(Duration::from_millis(1500)).is_err(),
        "own write is silent"
    );

    let path = root.join("manuscript/kedatangan/rooftop.md");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("hummed", "roared");
    std::fs::write(&path, text).unwrap();
    let got = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("an external-change event");
    assert!(
        matches!(ext(&got), ExternalChange::DocModified { id, .. } if id == "r8w1n0te"),
        "{got:?}"
    );

    p.close().unwrap();
    while rx.try_recv().is_ok() {}
    std::fs::write(&path, "after close").unwrap();
    assert!(
        rx.recv_timeout(Duration::from_millis(800)).is_err(),
        "nothing after close"
    );
}

#[test]
fn external_metadata_edits_change_the_tree() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let path = root.join(STASIUN_PATH);
    let edits = [
        ("synopsis: Mara menunggu", "synopsis: Mara masih menunggu"),
        ("keywords: [malam, hujan]", "keywords: [malam]"),
        ("  location: Stasiun Gambir", "  location: Gambir"),
        ("target: 2500", "target: 2500\ntype: vn"),
    ];
    for (from, to) in edits {
        let text = std::fs::read_to_string(&path)
            .unwrap()
            .replacen(from, to, 1);
        std::fs::write(&path, text).unwrap();
        let ev = p.handle_fs_events(std::slice::from_ref(&path));
        assert_eq!(ev.len(), 2, "{to}: {ev:?}");
        assert!(matches!(ext(&ev[0]), ExternalChange::DocModified { id, .. } if id == STASIUN));
        assert_eq!(ext(&ev[1]), &ExternalChange::TreeChanged, "{to}");
    }
    let tree = p.binder_tree().unwrap();
    let n = by_title(&tree, "Stasiun Gambir");
    assert_eq!(
        n.synopsis.as_deref(),
        Some("Mara masih menunggu kereta terakhir. Kai tidak datang.")
    );
    assert_eq!(n.keywords, ["malam"]);
    assert_eq!(n.meta["location"], "Gambir");
    assert_eq!(n.doc_type.as_deref(), Some("vn"));
}

mod codex_watch {
    use super::super::codex::{fixture, opened, project};
    use super::*;
    use crate::core::model::{CodexKind, MentionsUpdated};

    fn codex_events(events: &[CoreEvent]) -> Vec<Vec<String>> {
        events
            .iter()
            .filter_map(|e| match e {
                CoreEvent::Codex(list) => Some(list.iter().map(|x| x.id.clone()).collect()),
                _ => None,
            })
            .collect()
    }

    fn mentions(events: &[CoreEvent]) -> Vec<MentionsUpdated> {
        events
            .iter()
            .filter_map(|e| match e {
                CoreEvent::Mentions(m) => Some(m.clone()),
                _ => None,
            })
            .collect()
    }

    fn tree_changed(events: &[CoreEvent]) -> bool {
        events
            .iter()
            .any(|e| matches!(e, CoreEvent::External(ExternalChange::TreeChanged)))
    }

    #[test]
    fn an_external_alias_edit_sends_the_list_and_the_mentions_but_no_tree_change() {
        let fx = fixture();
        let (_t, root) = project(&fx, "en", None);
        let p = opened(&fx, &root);
        let path = root.join("codex/characters/Kai Asano.md");
        let text = std::fs::read_to_string(&path)
            .unwrap()
            .replace("aliases: [Kai, ", "aliases: [");
        std::fs::write(&path, text).unwrap();
        let events = p.handle_fs_events(std::slice::from_ref(&path));
        assert!(matches!(
            &events[0],
            CoreEvent::External(ExternalChange::DocModified { id, .. }) if id == "kaia0001"
        ));
        assert_eq!(codex_events(&events).len(), 1);
        let list = p.codex_list().unwrap();
        let kai = list.iter().find(|e| e.id == "kaia0001").unwrap();
        assert_eq!(kai.aliases.len(), 1, "only Asano now");
        assert_eq!(
            mentions(&events),
            [MentionsUpdated {
                entries: vec!["kaia0001".into()]
            }]
        );
        assert!(!tree_changed(&events), "{events:?}");
        assert!(p.mentions("kaia0001").unwrap().is_empty());
    }

    #[test]
    fn external_add_rename_and_delete_send_the_list() {
        let fx = fixture();
        let (_t, root) = project(&fx, "en", None);
        let p = opened(&fx, &root);
        let add = root.join("codex/characters/Tokio.md");
        std::fs::write(&add, "---\nid: toki0001\ntitle: Tokio\n---\n").unwrap();
        let events = p.handle_fs_events(std::slice::from_ref(&add));
        assert_eq!(codex_events(&events).len(), 1);
        assert!(codex_events(&events)[0].contains(&"toki0001".to_string()));
        assert_eq!(mentions(&events)[0].entries, ["toki0001"]);
        assert!(!tree_changed(&events));
        let to = root.join("codex/characters/Tokio the ferryman.md");
        std::fs::rename(&add, &to).unwrap();
        let events = p.handle_fs_events(&[add.clone(), to.clone()]);
        assert_eq!(codex_events(&events).len(), 1, "{events:?}");
        assert!(mentions(&events).is_empty());
        assert!(!tree_changed(&events));
        std::fs::remove_file(&to).unwrap();
        let events = p.handle_fs_events(std::slice::from_ref(&to));
        assert!(events.iter().any(|e| matches!(
            e,
            CoreEvent::External(ExternalChange::DocRemoved { id }) if id == "toki0001"
        )));
        assert_eq!(codex_events(&events).len(), 1);
        assert_eq!(mentions(&events)[0].entries, ["toki0001"]);
        assert!(!tree_changed(&events));
    }

    #[test]
    fn our_own_codex_writes_send_nothing_through_the_watcher() {
        let fx = fixture();
        let (_t, root) = project(&fx, "en", None);
        let mut p = opened(&fx, &root);
        let before = files(&root);
        let r = p
            .codex_create(CodexKind::Item, "Lantern Oil", &[], None)
            .unwrap();
        p.codex_set(
            &r.id,
            &crate::core::model::CodexPatch {
                kind: Some(CodexKind::Place),
                ..Default::default()
            },
        )
        .unwrap();
        let paths: Vec<PathBuf> = changed(&before, &files(&root))
            .iter()
            .map(|c| root.join(&c[1..]))
            .collect();
        assert!(!paths.is_empty());
        assert_eq!(p.handle_fs_events(&paths), []);
    }

    #[test]
    fn an_external_scene_edit_sends_mentions_only() {
        let fx = fixture();
        let (_t, root) = project(&fx, "en", None);
        let p = opened(&fx, &root);
        let path = root.join("manuscript/Chapter 1/Lanterns.md");
        let text = std::fs::read_to_string(&path).unwrap() + "Sumi laughed.\n";
        std::fs::write(&path, text).unwrap();
        let events = p.handle_fs_events(std::slice::from_ref(&path));
        assert!(codex_events(&events).is_empty());
        assert_eq!(mentions(&events)[0].entries, ["sumi0001"]);
        assert_eq!(p.mentions("sumi0001").unwrap().len(), 2);
    }
}
