use std::collections::BTreeMap;

use serde_json::Value;

use super::*;
use crate::core::model::{BinderNode, Collection, CollectionKind, Ink, SmartQuery};
use crate::core::watch::CoreEvent;

fn ids(v: &Value) -> Vec<String> {
    serde_json::from_value(v.clone()).unwrap()
}

fn read(root: &Path) -> String {
    std::fs::read_to_string(root.join("collections.yaml")).unwrap()
}

fn smart(name: &str, query: SmartQuery) -> Collection {
    Collection {
        id: String::new(),
        name: name.into(),
        kind: CollectionKind::Smart,
        color: Ink::Fuji,
        items: Vec::new(),
        query: Some(query),
    }
}

fn status_query(status: &str) -> SmartQuery {
    SmartQuery {
        filters: BTreeMap::from([("status".into(), vec![status.into()])]),
        ..Default::default()
    }
}

#[test]
fn contract_collections_list() {
    let (_t, root, c) = contract_project();
    let p = open(&root);
    let want: Vec<Collection> = serde_json::from_value(c["expect"]["collections"].clone()).unwrap();
    assert_eq!(p.collections_list().unwrap(), want);
}

#[test]
fn contract_eval_cases() {
    let (_t, root, c) = contract_project();
    let p = open(&root);
    for case in c["eval"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        match (p.collection_eval(id), case.get("error")) {
            (Ok(got), None) => assert_eq!(got, ids(&case["expect"]), "{id}"),
            (Err(e), Some(kind)) => assert_eq!(kind_of(e), kind.as_str().unwrap(), "{id}"),
            (got, _) => panic!("{id}: {got:?}"),
        }
    }
}

#[test]
fn contract_preview_cases() {
    let (_t, root, c) = contract_project();
    let p = open(&root);
    for case in c["preview"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let q: SmartQuery = serde_json::from_value(case["query"].clone()).unwrap();
        match (p.collection_preview(&q), case.get("error")) {
            (Ok(got), None) => assert_eq!(got, ids(&case["expect"]), "{name}"),
            (Err(e), Some(kind)) => assert_eq!(kind_of(e), kind.as_str().unwrap(), "{name}"),
            (got, _) => panic!("{name}: {got:?}"),
        }
    }
}

#[test]
fn contract_mentions_cases() {
    let (_t, root, c) = contract_project();
    let p = open(&root);
    assert_eq!(
        p.codex_list().unwrap().len(),
        4,
        "the fixture's entries are read"
    );
    for case in c["mentions"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let q: SmartQuery = serde_json::from_value(case["query"].clone()).unwrap();
        assert_eq!(
            p.collection_preview(&q).unwrap(),
            ids(&case["expect"]),
            "{name}"
        );
    }
}

#[test]
fn contract_doc_types() {
    let (_t, root, c) = contract_project();
    let tree = open(&root).binder_tree().unwrap();
    fn walk(n: &BinderNode, out: &mut BTreeMap<String, Option<String>>) {
        if n.children.is_empty() && n.kind == crate::core::model::NodeKind::Doc {
            out.insert(n.id.clone(), n.doc_type.clone());
        }
        n.children.iter().for_each(|c| walk(c, out));
    }
    let mut got = BTreeMap::new();
    walk(&tree.manuscript, &mut got);
    tree.trash.iter().for_each(|n| walk(n, &mut got));
    let want: BTreeMap<String, Option<String>> =
        serde_json::from_value(c["expect"]["doc_types"].clone()).unwrap();
    assert_eq!(got, want);
}

#[test]
fn saving_writes_one_line_per_collection() {
    let (_t, root, _) = contract_project();
    let mut p = open(&root);
    let original = read(&root);
    let saved = p
        .collection_save(&smart("Drafts", status_query("draft")))
        .unwrap();
    assert!(crate::core::project::ids::is_id(&saved.id), "{}", saved.id);
    assert_eq!(saved.collections.len(), 6);
    assert_eq!(saved.collections[5].id, saved.id);
    let first = read(&root);
    assert_eq!(
        first,
        format!(
            "{original}- {{ id: {}, name: Drafts, kind: smart, query: {{ filters: {{ status: [draft] }} }} }}\n",
            saved.id
        )
    );
    assert_eq!(p.collections_list().unwrap(), saved.collections);
    p.collection_save(&saved.collections[0]).unwrap();
    assert_eq!(read(&root), first);

    let mut kai = saved.collections[1].clone();
    kai.name = "Kai, by the sea".into();
    kai.color = Ink::Fuji;
    let r = p.collection_save(&kai).unwrap();
    assert_eq!(r.id, "kaisalt");
    let kai_line = "- { id: kaisalt, name: \"Kai, by the sea\", kind: smart, query: { text: salt, filters: { meta.pov: [Kai] } }, note: unknown keys are kept }\n";
    let (removed, added) = line_diff(first.as_bytes(), read(&root).as_bytes());
    assert_eq!(removed.len(), 6, "{removed:?}");
    assert_eq!(added, [kai_line]);

    let one = read(&root);
    let mut needs = r.collections[0].clone();
    needs.items.retain(|i| i != "nosuchid");
    p.collection_save(&needs).unwrap();
    let (removed, added) = line_diff(one.as_bytes(), read(&root).as_bytes());
    assert_eq!(
        removed,
        [
            "- { id: needsrev, name: Needs revision, kind: manual, items: [scen0004, scen0099, scen0001, nosuchid, chap0001] }\n"
        ]
    );
    assert_eq!(
        added,
        [
            "- { id: needsrev, name: Needs revision, kind: manual, items: [scen0004, scen0099, scen0001, chap0001] }\n"
        ]
    );

    let second = read(&root);
    let manual = Collection {
        id: String::new(),
        name: "Picks".into(),
        kind: CollectionKind::Manual,
        color: Ink::Shu,
        items: vec!["scen0002".into()],
        query: None,
    };
    let r = p.collection_save(&manual).unwrap();
    assert_eq!(
        read(&root),
        format!(
            "{second}- {{ id: {}, name: Picks, kind: manual, color: shu, items: [scen0002] }}\n",
            r.id
        )
    );
    assert_eq!(p.collection_eval(&r.id).unwrap(), ["scen0002"]);

    let left = p.collection_delete(&r.id).unwrap();
    assert_eq!(left.len(), 6);
    assert_eq!(read(&root), second);
    p.collection_delete("needsrev").unwrap();
    assert_eq!(
        read(&root),
        second.replacen(
            &second.lines().next().map(|l| format!("{l}\n")).unwrap(),
            "",
            1
        )
    );
    assert!(matches!(
        p.collection_delete(&r.id),
        Err(crate::core::Error::NotFound(_))
    ));
}

#[test]
fn collections_yaml_is_created_on_the_first_save() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("baru");
    let mut p = Project::create(&root, "Baru").unwrap();
    assert!(!root.join("collections.yaml").exists());
    assert_eq!(p.collections_list().unwrap(), []);
    let saved = p
        .collection_save(&smart("All", SmartQuery::default()))
        .unwrap();
    assert_eq!(
        read(&root),
        format!("- {{ id: {}, name: All, kind: smart }}\n", saved.id)
    );
    let mut q = smart("Blank", SmartQuery::default());
    q.query.as_mut().unwrap().text = Some("  ".into());
    let saved = p.collection_save(&q).unwrap();
    assert_eq!(saved.collections[1].query.as_ref().unwrap().text, None);
}

#[test]
fn invalid_saves_write_nothing() {
    let (_t, root, _) = contract_project();
    let mut p = open(&root);
    let before = files(&root);
    let mut blank = smart("  ", SmartQuery::default());
    assert_eq!(kind_of(p.collection_save(&blank).unwrap_err()), "invalid");
    blank.name = "Bad regex".into();
    blank.query = Some(SmartQuery {
        text: Some("night(".into()),
        regex: true,
        ..Default::default()
    });
    let err = p.collection_save(&blank).unwrap_err();
    assert!(err.to_string().contains("regex parse error"), "{err}");
    assert_eq!(kind_of(err), "invalid");
    blank.id = "nosuch00".into();
    blank.query = None;
    assert_eq!(kind_of(p.collection_save(&blank).unwrap_err()), "not_found");
    assert_eq!(files(&root), before);
}

#[test]
fn an_unreadable_file_lists_nothing_and_is_never_overwritten() {
    let (_t, root, _) = contract_project();
    let mut p = open(&root);
    for broken in ["- { id: [\n", "just: a map\n"] {
        std::fs::write(root.join("collections.yaml"), broken).unwrap();
        assert_eq!(p.collections_list().unwrap(), []);
        let err = p.collection_save(&smart("New", SmartQuery::default()));
        assert_eq!(kind_of(err.unwrap_err()), "format");
        assert_eq!(
            kind_of(p.collection_delete("needsrev").unwrap_err()),
            "format"
        );
        assert_eq!(
            kind_of(p.collection_eval("needsrev").unwrap_err()),
            "not_found"
        );
        assert_eq!(read(&root), broken, "untouched");
    }
}

#[test]
fn manual_eval_follows_trash_and_restore() {
    let (_t, root, _) = contract_project();
    let mut p = open(&root);
    p.node_trash("scen0004").unwrap();
    assert_eq!(p.collection_eval("needsrev").unwrap(), ["scen0001"]);
    p.node_restore("scen0099").unwrap();
    p.node_restore("scen0004").unwrap();
    assert_eq!(
        p.collection_eval("needsrev").unwrap(),
        ["scen0004", "scen0099", "scen0001"]
    );
}

#[test]
fn external_edits_emit_collections_changed_and_own_writes_do_not() {
    let (_t, root, _) = contract_project();
    let mut p = open(&root);
    let path = root.join("collections.yaml");
    p.collection_save(&smart("Drafts", status_query("draft")))
        .unwrap();
    assert_eq!(p.handle_fs_events(std::slice::from_ref(&path)), []);

    std::fs::write(&path, "- { id: handmade, name: Hand made, kind: manual }\n").unwrap();
    match &p.handle_fs_events(std::slice::from_ref(&path))[..] {
        [CoreEvent::Collections(list)] => assert_eq!(list[0].name, "Hand made"),
        other => panic!("{other:?}"),
    }
    std::fs::write(&path, "- { id: [\n").unwrap();
    assert_eq!(
        p.handle_fs_events(std::slice::from_ref(&path)),
        [CoreEvent::Collections(Vec::new())]
    );
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        p.handle_fs_events(std::slice::from_ref(&path)),
        [CoreEvent::Collections(Vec::new())]
    );
}

#[test]
fn saving_keeps_what_kalem_does_not_understand() {
    let (_t, root, _) = contract_project();
    let mut p = open(&root);
    let path = root.join("collections.yaml");
    let src = "\
# my collections
- { id: ab12cd34, name: Later, kind: folder-view }
- { name: no id here, kind: manual }
- just text
- { id: dated000, name: Dated, kind: smart, color: sakura, query: { text: x, scope: [title, notes], date_from: 2026-01-01 } }
# picks below
- { id: picks000, name: Picks, kind: manual, items: [scen0001] }
";
    std::fs::write(&path, src).unwrap();
    let list = p.collections_list().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].color, Ink::Fuji, "an unknown colour reads as fuji");
    assert_eq!(
        list[0].query.as_ref().unwrap().scope,
        [crate::core::model::TextScope::Title]
    );

    let mut picks = list[1].clone();
    picks.name = "My picks".into();
    p.collection_save(&picks).unwrap();
    assert_eq!(read(&root), src.replace("name: Picks,", "name: My picks,"));
    let mut dated = list[0].clone();
    dated.name = "Dated 2".into();
    p.collection_save(&dated).unwrap();
    assert!(read(&root).contains(
        "- { id: dated000, name: Dated 2, kind: smart, color: sakura, query: { text: x, scope: [title, notes], date_from: \"2026-01-01\" } }\n"
    ), "{}", read(&root));
    dated.color = Ink::Shu;
    dated.query.as_mut().unwrap().scope = vec![crate::core::model::TextScope::Body];
    p.collection_save(&dated).unwrap();
    assert!(read(&root).contains(
        "- { id: dated000, name: Dated 2, kind: smart, color: shu, query: { text: x, scope: [body], date_from: \"2026-01-01\" } }\n"
    ), "{}", read(&root));
    let new = p
        .collection_save(&smart("New", SmartQuery::default()))
        .unwrap();
    p.collection_delete("picks000").unwrap();
    let text = read(&root);
    assert!(text.starts_with("# my collections\n- { id: ab12cd34, name: Later, kind: folder-view }\n- { name: no id here, kind: manual }\n- just text\n"), "{text}");
    assert!(
        text.ends_with(&format!(
            "# picks below\n- {{ id: {}, name: New, kind: smart }}\n",
            new.id
        )),
        "{text}"
    );
    assert_ne!(new.id, "ab12cd34");
}

#[test]
fn a_flow_style_file_is_rewritten_whole_and_keeps_skipped_entries() {
    let (_t, root, _) = contract_project();
    let mut p = open(&root);
    std::fs::write(
        root.join("collections.yaml"),
        "[{ id: ab12cd34, name: Later, kind: folder-view }, { id: picks000, name: Picks, kind: manual }]\n",
    )
    .unwrap();
    let mut picks = p.collections_list().unwrap()[0].clone();
    picks.name = "My picks".into();
    p.collection_save(&picks).unwrap();
    assert_eq!(
        read(&root),
        "- { id: ab12cd34, kind: folder-view, name: Later }\n- { id: picks000, name: My picks, kind: manual }\n"
    );
}
