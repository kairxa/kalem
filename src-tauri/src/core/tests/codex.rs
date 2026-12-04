use std::sync::Mutex;

use serde_json::{Value, json};

use super::*;
use crate::core::model::{
    Alias, CodexEntry, CodexKind, CodexPatch, GeneratedName, MetaPatch, NodeKind, SearchQuery,
    SearchScope, SessionMode, SmartQuery, WriteResult,
};
use crate::core::watch::CoreEvent;

pub(super) fn fixture() -> Value {
    let text = std::fs::read_to_string(fixture_dir("contract/codex.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

pub(super) fn project(fx: &Value, name: &str, setup: Option<&Value>) -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join(name);
    for (path, text) in fx["projects"][name].as_object().unwrap() {
        put(&root, path, text.as_str().unwrap());
    }
    for (path, text) in setup.and_then(Value::as_object).into_iter().flatten() {
        match text.as_str() {
            Some(t) => put(&root, path, t),
            None => {
                let _ = std::fs::remove_file(root.join(path));
            }
        }
    }
    (tmp, root)
}

pub(super) fn opened(fx: &Value, root: &Path) -> Project {
    let mut p = open(root);
    p.set_clock(ManualClock::new(fx["clock"].as_str().unwrap()).clock());
    p
}

fn arg<T: serde::de::DeserializeOwned>(call: &Value, key: &str) -> T {
    serde_json::from_value(call[key].clone()).unwrap_or_else(|e| panic!("{key}: {e}"))
}

fn call(p: &mut Project, call: &Value) -> crate::core::Result<(Value, Option<String>)> {
    let cmd = call["cmd"].as_str().unwrap();
    let s = |k: &str| call[k].as_str().map(str::to_string);
    Ok(match cmd {
        "codex_create" => {
            let r = p.codex_create(
                arg(call, "kind"),
                &s("title").unwrap(),
                &arg::<Vec<Alias>>(call, "aliases"),
                s("template").as_deref(),
            )?;
            let entry = r.entries.iter().find(|e| e.id == r.id).cloned();
            (json!(entry), Some(r.id))
        }
        "codex_from_name" => {
            let r = p.codex_from_name(&arg::<GeneratedName>(call, "name"))?;
            let entry = r.entries.iter().find(|e| e.id == r.id).cloned();
            (json!(entry), Some(r.id))
        }
        "codex_set" => (
            json!(p.codex_set(&s("id").unwrap(), &arg::<CodexPatch>(call, "patch"))?),
            None,
        ),
        "templates_list" => (json!(p.templates_list()?), None),
        "template_save" => (
            json!(p.template_save(&s("from").unwrap(), &s("title").unwrap())?),
            None,
        ),
        "node_create" => {
            let r = p.node_create(
                &s("parent").unwrap(),
                arg(call, "kind"),
                &s("title").unwrap(),
                arg(call, "index"),
                s("template").as_deref(),
            )?;
            (Value::Null, Some(r.id))
        }
        "node_trash" => (json!(p.node_trash(&s("id").unwrap())?), None),
        "node_restore" => (json!(p.node_restore(&s("id").unwrap())?), None),
        "node_rename" => (
            json!(p.node_rename(&s("id").unwrap(), &s("title").unwrap())?),
            None,
        ),
        "node_move" => (
            json!(p.node_move(&s("id").unwrap(), &s("parent").unwrap(), arg(call, "index"))?),
            None,
        ),
        "doc_write" => {
            let id = s("id").unwrap();
            let hash = p.doc_read(&id)?.hash;
            let r = p.doc_write(&id, &s("body").unwrap(), &hash)?;
            assert!(matches!(r, WriteResult::Written { .. }), "{r:?}");
            (Value::Null, None)
        }
        other => panic!("unknown fixture cmd {other}"),
    })
}

fn with_id(v: &Value, id: Option<&str>) -> Value {
    let Some(id) = id else {
        return v.clone();
    };
    match v {
        Value::String(s) => Value::String(s.replace("<id>", id)),
        Value::Array(a) => Value::Array(a.iter().map(|x| with_id(x, Some(id))).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| (k.clone(), with_id(x, Some(id))))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn check_files(root: &Path, files: Option<&Value>, id: Option<&str>, name: &str) {
    for (path, want) in files.and_then(Value::as_object).into_iter().flatten() {
        let path = path.replace("<id>", id.unwrap_or("<id>"));
        let got = std::fs::read_to_string(root.join(&path)).ok();
        let want = with_id(want, id);
        assert_eq!(got.as_deref(), want.as_str(), "{name}: {path}");
    }
}

fn run_case(fx: &Value, case: &Value) {
    let name = case["name"].as_str().unwrap();
    let (_t, root) = project(fx, case["project"].as_str().unwrap(), case.get("setup"));
    let mut p = opened(fx, &root);
    for before in case["before"].as_array().into_iter().flatten() {
        call(&mut p, before).unwrap();
    }
    let expect = &case["expect"];
    match (call(&mut p, &case["call"]), expect.get("error")) {
        (Err(e), Some(kind)) => {
            assert_eq!(kind_of(e), kind.as_str().unwrap(), "{name}");
            check_files(&root, expect.get("files"), None, name);
        }
        (Ok((got, id)), None) => {
            let id = id.as_deref();
            if let Some(entry) = expect.get("entry") {
                assert_eq!(got, with_id(entry, id), "{name}: entry");
                let listed = p.codex_list().unwrap();
                assert!(
                    listed.iter().any(|e| json!(e) == got),
                    "{name}: codex_list holds it"
                );
            }
            if let Some(list) = expect.get("list") {
                assert_eq!(got, *list, "{name}: list");
            }
            check_files(&root, expect.get("files"), id, name);
            let pats = json!(p.codex_patterns().unwrap());
            for want in expect["patterns_include"].as_array().into_iter().flatten() {
                let want = with_id(want, id);
                assert!(
                    pats.as_array().unwrap().contains(&want),
                    "{name}: {want} in patterns"
                );
            }
            if let Some(m) = expect.get("mentions") {
                assert_eq!(
                    json!(p.mentions(id.unwrap()).unwrap()),
                    with_id(m, id),
                    "{name}: mentions"
                );
            }
        }
        (got, _) => panic!("{name}: {:?}", got.map(|g| g.0)),
    }
}

#[test]
fn contract_list_patterns_and_trash() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let p = opened(&fx, &root);
    assert_eq!(json!(p.codex_list().unwrap()), fx["list"]);
    assert_eq!(json!(p.codex_patterns().unwrap()), fx["patterns"]);
    let tree = p.binder_tree().unwrap();
    let trash: Vec<&str> = tree.trash.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(json!(trash), fx["trash"]);
    let ghost = tree.trash.iter().find(|n| n.id == "ghos0001").unwrap();
    assert_eq!(ghost.trashed_from.as_deref(), Some("codex-character"));
    assert!(!outline(&tree).contains("codex/"), "{}", outline(&tree));
}

#[test]
fn contract_read_cases() {
    let fx = fixture();
    for case in fx["read"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let setup = json!({ case["path"].as_str().unwrap(): case["text"] });
        let (_t, root) = project(&fx, "en", Some(&setup));
        let p = opened(&fx, &root);
        let text = case["text"].as_str().unwrap();
        let id = text.lines().find_map(|l| l.strip_prefix("id: ")).unwrap();
        let got = p.codex_list().unwrap().into_iter().find(|e| e.id == id);
        assert_eq!(json!(got), case["expect"], "{name}");
    }
}

#[test]
fn contract_create_cases() {
    let fx = fixture();
    for case in fx["create"].as_array().unwrap() {
        run_case(&fx, case);
    }
}

#[test]
fn contract_set_cases() {
    let fx = fixture();
    for case in fx["set"].as_array().unwrap() {
        run_case(&fx, case);
    }
}

#[test]
fn contract_templates_cases() {
    let fx = fixture();
    for case in fx["templates"].as_array().unwrap() {
        run_case(&fx, case);
    }
}

#[test]
fn contract_mentions_cases() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let p = opened(&fx, &root);
    for case in fx["mentions"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let entry = case["entry"].as_str().unwrap();
        match (p.mentions(entry), case.get("error")) {
            (Ok(got), None) => assert_eq!(json!(got), case["expect"], "{name}"),
            (Err(e), Some(kind)) => assert_eq!(kind_of(e), kind.as_str().unwrap(), "{name}"),
            (got, _) => panic!("{name}: {got:?}"),
        }
    }
}

#[test]
fn an_entry_found_by_a_node_command_is_announced() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    let got = capture(&mut p);
    put(
        &root,
        "codex/characters/Bob.md",
        "---\nid: bob00001\ntitle: Bob\n---\n",
    );
    let parent = p.binder_tree().unwrap().manuscript.id.clone();
    p.node_create(&parent, NodeKind::Doc, "Later", None, None)
        .unwrap();
    let lists: Vec<Vec<CodexEntry>> = got
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            CoreEvent::Codex(list) => Some(list.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(lists, [p.codex_list().unwrap()]);
    assert!(lists[0].iter().any(|e| e.id == "bob00001"));
    let later = p.handle_fs_events(&[root.join("codex/characters/Bob.md")]);
    assert!(!later.iter().any(|e| matches!(e, CoreEvent::Codex(_))));
    got.lock().unwrap().clear();
    p.codex_set(
        "bob00001",
        &CodexPatch {
            summary: Some(Some("A sailor.".into())),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        !got.lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, CoreEvent::Codex(_)))
    );
}

fn capture(p: &mut Project) -> Arc<Mutex<Vec<CoreEvent>>> {
    let got = Arc::new(Mutex::new(Vec::new()));
    let g = got.clone();
    p.set_sink(Arc::new(move |e| g.lock().unwrap().push(e)));
    got
}

fn mentions_updated(events: &[CoreEvent]) -> Vec<Vec<String>> {
    events
        .iter()
        .filter_map(|e| match e {
            CoreEvent::Mentions(m) => Some(m.entries.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn contract_sequence() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    let got = capture(&mut p);
    for (i, step) in fx["sequence"].as_array().unwrap().iter().enumerate() {
        got.lock().unwrap().clear();
        let (_, id) = call(&mut p, &step["step"]).unwrap();
        let events = got.lock().unwrap().clone();
        let want: Vec<String> =
            serde_json::from_value(with_id(&step["updated"], id.as_deref())).unwrap();
        let want: Vec<Vec<String>> = if want.is_empty() { vec![] } else { vec![want] };
        assert_eq!(
            mentions_updated(&events),
            want,
            "step {i}: {}",
            step["step"]
        );
        let codex: Vec<&Vec<CodexEntry>> = events
            .iter()
            .filter_map(|e| match e {
                CoreEvent::Codex(list) => Some(list),
                _ => None,
            })
            .collect();
        if step["codex_changed"].as_bool().unwrap_or(false) {
            assert_eq!(
                codex,
                [&p.codex_list().unwrap()],
                "step {i}: one CODEX_CHANGED"
            );
        } else {
            assert!(codex.is_empty(), "step {i}: no CODEX_CHANGED");
        }
        if let Some(check) = step.get("check") {
            let entry = check["entry"].as_str().unwrap();
            assert_eq!(
                json!(p.mentions(entry).unwrap()),
                check["expect"],
                "step {i}"
            );
        }
    }
}

fn no_folder_yaml_under_codex(root: &Path) {
    let bad: Vec<String> = files(root)
        .into_keys()
        .filter(|k| k.starts_with("codex/") && k.ends_with("_folder.yaml"))
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
}

fn alias(text: &str) -> Alias {
    Alias {
        text: text.into(),
        case: Default::default(),
        disabled: false,
    }
}

#[test]
fn a_scripted_sequence_never_writes_a_folder_file_under_codex() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    let created = p
        .codex_create(CodexKind::Place, "Lighthouse", &[alias("the light")], None)
        .unwrap();
    let id = created.id.clone();
    p.codex_set(
        &id,
        &CodexPatch {
            kind: Some(CodexKind::Item),
            summary: Some(Some("Tall.".into())),
            ..Default::default()
        },
    )
    .unwrap();
    p.node_rename(&id, "Old Lighthouse").unwrap();
    p.node_rename_file(&id).unwrap();
    p.doc_set_meta(
        &id,
        &MetaPatch {
            meta: Some([("era".to_string(), Some(json!("1900")))].into()),
            ..Default::default()
        },
    )
    .unwrap();
    let read = p.doc_read(&id).unwrap();
    p.doc_write(&id, "A tall light.\n", &read.hash).unwrap();
    p.node_trash(&id).unwrap();
    p.node_restore(&id).unwrap();
    p.node_trash("mara0001").unwrap();
    std::fs::remove_dir_all(root.join("codex/characters")).unwrap();
    p.handle_fs_events(&[root.join("codex/characters")]);
    p.node_restore("mara0001").unwrap();
    assert!(root.join("codex/characters/Mara Kisaragi.md").is_file());
    p.template_save(&id, "Lighthouse sheet").unwrap();
    for (bad_id, parent) in [
        ("codex-item", "root0001"),
        (&id[..], "chap0001"),
        ("scen0001", "codex-place"),
    ] {
        let e = p.node_move(bad_id, parent, 0).unwrap_err();
        assert_eq!(kind_of(e), "invalid", "move {bad_id} → {parent}");
    }
    for parent in ["codex-character", &id[..]] {
        let e = p
            .node_create(parent, NodeKind::Doc, "X", None, None)
            .unwrap_err();
        assert_eq!(kind_of(e), "invalid", "create in {parent}");
    }
    let bad = "codex-place";
    assert_eq!(kind_of(p.node_trash(bad).unwrap_err()), "invalid");
    assert_eq!(kind_of(p.node_rename(bad, "x").unwrap_err()), "invalid");
    assert_eq!(kind_of(p.node_rename_file(bad).unwrap_err()), "invalid");
    assert_eq!(
        kind_of(
            p.doc_set_meta(bad, &MetaPatch::default().with_status("x"))
                .unwrap_err()
        ),
        "invalid"
    );
    no_folder_yaml_under_codex(&root);
    let p = open(&root);
    no_folder_yaml_under_codex(&root);
    assert!(!outline(&p.binder_tree().unwrap()).contains("codex/"));
}

trait WithStatus {
    fn with_status(self, s: &str) -> Self;
}
impl WithStatus for MetaPatch {
    fn with_status(mut self, s: &str) -> Self {
        self.status = Some(Some(s.into()));
        self
    }
}

#[test]
fn trash_and_restore_an_entry() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    let before = std::fs::read(root.join("codex/places/Shiomi Harbour.md")).unwrap();
    let tree = p.node_trash("shio0001").unwrap();
    let node = tree.trash.iter().find(|n| n.id == "shio0001").unwrap();
    assert_eq!(node.trashed_from.as_deref(), Some("codex-place"));
    assert_eq!(node.path, "trash/Shiomi Harbour.md");
    let trashed = std::fs::read(root.join("trash/Shiomi Harbour.md")).unwrap();
    assert_eq!(
        line_diff(&before, &trashed),
        (vec![], vec!["trashed_from: codex-place\n".to_string()])
    );
    assert!(p.codex_list().unwrap().iter().all(|e| e.id != "shio0001"));
    assert_eq!(kind_of(p.mentions("shio0001").unwrap_err()), "not_found");
    p.node_restore("shio0001").unwrap();
    assert_eq!(
        std::fs::read(root.join("codex/places/Shiomi Harbour.md")).unwrap(),
        before
    );
    assert!(p.codex_list().unwrap().iter().any(|e| e.id == "shio0001"));
    assert_eq!(p.mentions("shio0001").unwrap().len(), 2);
}

#[test]
fn writing_an_entry_is_not_writing_the_book() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    p.set_device("desk-test");
    let total = p.session_status(SessionMode::AppOpened).unwrap();
    let read = p.doc_read("mara0001").unwrap();
    let r = p
        .doc_write("mara0001", "Many many new words here.\n", &read.hash)
        .unwrap();
    let WriteResult::Written { counts, .. } = r else {
        panic!("{r:?}")
    };
    assert_eq!(counts.words, 5, "an entry's own counts");
    let after = p.session_status(SessionMode::AppOpened).unwrap();
    assert_eq!(after.project, total.project);
    assert_eq!(after.session, total.session);
    drop(p);
    assert!(!root.join(".kalem/stats/desk-test.csv").exists());
}

#[test]
fn entries_are_adopted_like_scenes() {
    let fx = fixture();
    let setup = json!({
        "codex/items/Rope.md": "---\ntitle: Rope\nkind: item\n---\nCoarse.\n",
        "codex/items/Twin.md": "---\nid: kaia0001\ntitle: Twin\n---\n",
    });
    let (_t, root) = project(&fx, "en", Some(&setup));
    let p = opened(&fx, &root);
    let rope = std::fs::read_to_string(root.join("codex/items/Rope.md")).unwrap();
    let id = rope
        .lines()
        .next_back()
        .map(|_| rope.lines().nth(1).unwrap())
        .unwrap();
    assert!(id.starts_with("id: "), "{rope}");
    assert_eq!(
        rope,
        format!("---\n{id}\ntitle: Rope\nkind: item\n---\nCoarse.\n")
    );
    let twin = std::fs::read_to_string(root.join("codex/items/Twin.md")).unwrap();
    assert!(
        !twin.contains("kaia0001"),
        "the shorter path keeps the id: {twin}"
    );
    let list = p.codex_list().unwrap();
    assert_eq!(list.iter().filter(|e| e.id == "kaia0001").count(), 1);
    assert_eq!(
        list.iter().find(|e| e.id == "kaia0001").unwrap().title,
        "Kai Asano"
    );
}

#[test]
fn a_sync_copy_of_an_entry_is_never_an_entry() {
    let fx = fixture();
    let copy = "codex/characters/Kai Asano.sync-conflict-20261022-101500-ABCDEFG.md";
    let setup = json!({ copy: "---\nid: kaia0001\ntitle: Kai A.\n---\nTheirs.\n" });
    let (_t, root) = project(&fx, "en", Some(&setup));
    let p = opened(&fx, &root);
    assert!(!root.join(copy).exists());
    let list = p.conflicts_list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].doc_id.as_deref(), Some("kaia0001"));
    assert_eq!(p.codex_list().unwrap().len(), 6);
}

#[test]
fn search_and_collections_skip_entries() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let p = opened(&fx, &root);
    let q = SearchQuery {
        text: "Kai".into(),
        regex: false,
        case: false,
        whole_word: false,
        fields: vec![],
        scope: SearchScope::Docs {
            ids: vec!["kaia0001".into(), "mara0001".into(), "scen0002".into()],
        },
    };
    let found: Vec<String> = p
        .search(&q)
        .unwrap()
        .docs
        .into_iter()
        .map(|d| d.id)
        .collect();
    assert_eq!(found, ["scen0002"]);
    let all = p.collection_preview(&SmartQuery::default()).unwrap();
    assert_eq!(all, ["scen0001", "scen0002", "scen0003", "scen0004"]);
}

#[test]
fn create_entry_links_at_once_and_writes_no_scene() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    let before: BTreeMap<String, Vec<u8>> = files(&root)
        .into_iter()
        .filter(|(k, _)| k.starts_with("manuscript/"))
        .collect();
    let got = capture(&mut p);
    let r = p
        .codex_create(CodexKind::Character, "Tokio", &[], None)
        .unwrap();
    assert!(
        p.codex_patterns()
            .unwrap()
            .iter()
            .any(|x| x.text == "Tokio" && x.entry_id == r.id)
    );
    let m = p.mentions(&r.id).unwrap();
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].doc, "scen0003");
    assert_eq!(
        mentions_updated(&got.lock().unwrap()),
        vec![vec![r.id.clone()]]
    );
    p.node_rename(&r.id, "Tokio Ferryman").unwrap();
    p.codex_set(
        &r.id,
        &CodexPatch {
            aliases: Some(vec![alias("Tokio")]),
            ..Default::default()
        },
    )
    .unwrap();
    p.node_trash(&r.id).unwrap();
    let after: BTreeMap<String, Vec<u8>> = files(&root)
        .into_iter()
        .filter(|(k, _)| k.starts_with("manuscript/"))
        .collect();
    assert_eq!(before, after, "mentions are derived, never written");
}

#[test]
fn a_name_becomes_an_entry_that_links_variants() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    put(
        &root,
        "manuscript/Yuki.md",
        "---\nid: yuki0001\ntitle: Yuki\n---\nYuuki waved. Sato Yuki left.\n",
    );
    p.handle_fs_events(&[root.join("manuscript/Yuki.md")]);
    let name: GeneratedName = serde_json::from_value(
        fx["create"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["call"]["cmd"] == "codex_from_name")
            .unwrap()["call"]["name"]
            .clone(),
    )
    .unwrap();
    let r = p.codex_from_name(&name).unwrap();
    let text = std::fs::read_to_string(root.join("codex/characters/Satō Yūki.md")).unwrap();
    assert!(
        text.contains("\ntitle: Satō Yūki\n") && text.contains("\naliases: [Yūki, Satō]\n"),
        "{text}"
    );
    let m = p.mentions(&r.id).unwrap();
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].count, 2, "Yuuki and Sato Yuki");
}

#[test]
fn an_entry_field_is_one_line() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    let path = root.join("codex/characters/Mara Kisaragi.md");
    let before = std::fs::read(&path).unwrap();
    let hash = p.doc_read("mara0001").unwrap().hash;
    p.doc_set_meta(
        "mara0001",
        &MetaPatch {
            meta: Some([("role".to_string(), Some(json!("hero")))].into()),
            ..Default::default()
        },
    )
    .unwrap();
    let after = std::fs::read(&path).unwrap();
    assert_eq!(
        line_diff(&before, &after),
        (vec!["  role: lead\n".into()], vec!["  role: hero\n".into()])
    );
    assert_eq!(p.doc_read("mara0001").unwrap().hash, hash);
    p.doc_set_meta(
        "kaia0001",
        &MetaPatch {
            meta: Some([("age".to_string(), Some(json!("30")))].into()),
            ..Default::default()
        },
    )
    .unwrap();
    let kai = std::fs::read_to_string(root.join("codex/characters/Kai Asano.md")).unwrap();
    assert_eq!(
        kai,
        "---\nid: kaia0001\ntitle: Kai Asano\nkind: character\naliases: [Kai, { text: Asano, case: sensitive }]\nmeta:\n  age: \"30\"\n---\nMara's oldest friend.\n"
    );
    assert_eq!(
        p.codex_list()
            .unwrap()
            .iter()
            .find(|e| e.id == "kaia0001")
            .unwrap()
            .meta,
        [("age".to_string(), json!("30"))].into()
    );
}

#[test]
fn a_mention_inside_a_comment_or_deletion_is_not_one() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    let r = p
        .codex_create(CodexKind::Character, "Tokio", &[], None)
        .unwrap();
    assert_eq!(p.mentions(&r.id).unwrap().len(), 1);
    let read = p.doc_read("scen0003").unwrap();
    let w = p
        .doc_write(
            "scen0003",
            "The {==ferry==}{>>Ask Tokio<<} left. {--Tokio--}\n",
            &read.hash,
        )
        .unwrap();
    assert!(
        p.mentions(&r.id).unwrap().is_empty(),
        "comment and deletion"
    );
    p.doc_write(
        "scen0003",
        "The ferry left. {++Tokio++}\n",
        &w.written_hash().unwrap(),
    )
    .unwrap();
    assert_eq!(p.mentions(&r.id).unwrap().len(), 1, "an insertion counts");
}

#[test]
fn contract_m7b_read_cases() {
    let fx = fixture();
    for case in fx["m7b_read"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let setup = json!({ case["path"].as_str().unwrap(): case["text"] });
        let (_t, root) = project(&fx, "en", Some(&setup));
        let p = opened(&fx, &root);
        let text = case["text"].as_str().unwrap();
        let id = text.lines().find_map(|l| l.strip_prefix("id: ")).unwrap();
        let got = p.codex_list().unwrap().into_iter().find(|e| e.id == id);
        assert_eq!(json!(got), case["expect"], "{name}");
    }
}

#[test]
fn contract_m7b_create_cases() {
    let fx = fixture();
    for case in fx["m7b_create"].as_array().unwrap() {
        run_case(&fx, case);
    }
}

#[test]
fn contract_m7b_set_cases() {
    let fx = fixture();
    for case in fx["m7b_set"].as_array().unwrap() {
        run_case(&fx, case);
    }
}

#[test]
fn contract_m7b_templates_cases() {
    let fx = fixture();
    for case in fx["m7b_templates"].as_array().unwrap() {
        run_case(&fx, case);
    }
}

#[test]
fn contract_m7b_list() {
    let fx = fixture();
    let c = &fx["m7b_list"];
    let (_t, root) = project(&fx, "en", Some(&c["setup"]));
    let p = opened(&fx, &root);
    let ids: Vec<String> = p.codex_list().unwrap().into_iter().map(|e| e.id).collect();
    assert_eq!(json!(ids), c["expect"]);
    let pats = p.codex_patterns().unwrap();
    for bad in c["patterns_exclude"].as_array().unwrap() {
        assert!(
            pats.iter().all(|x| x.entry_id != bad.as_str().unwrap()),
            "{bad}"
        );
    }
}

#[test]
fn linking_off_and_on_again() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    let path = root.join("codex/characters/Kai Asano.md");
    let before = std::fs::read(&path).unwrap();
    let linked = p.mentions("kaia0001").unwrap();
    assert!(!linked.is_empty());
    let got = capture(&mut p);
    let off = CodexPatch {
        link: Some(false),
        ..Default::default()
    };
    let e = p.codex_set("kaia0001", &off).unwrap();
    assert!(!e.link);
    assert_eq!(
        line_diff(&before, &std::fs::read(&path).unwrap()),
        (vec![], vec!["link: false\n".to_string()])
    );
    assert!(
        p.codex_patterns()
            .unwrap()
            .iter()
            .all(|x| x.entry_id != "kaia0001")
    );
    assert_eq!(p.mentions("kaia0001").unwrap(), []);
    let q = SmartQuery {
        filters: [("mentions".to_string(), vec!["kaia0001".to_string()])].into(),
        ..Default::default()
    };
    assert!(p.collection_preview(&q).unwrap().is_empty());
    let events = got.lock().unwrap().clone();
    assert_eq!(
        mentions_updated(&events),
        vec![vec!["kaia0001".to_string()]]
    );
    assert!(!events.iter().any(|e| matches!(e, CoreEvent::Codex(_))));
    got.lock().unwrap().clear();
    p.codex_set("kaia0001", &off).unwrap();
    assert!(got.lock().unwrap().is_empty());
    let on = CodexPatch {
        link: Some(true),
        ..Default::default()
    };
    p.codex_set("kaia0001", &on).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(p.mentions("kaia0001").unwrap(), linked);
    assert_eq!(
        mentions_updated(&got.lock().unwrap()),
        vec![vec!["kaia0001".to_string()]]
    );
    p.codex_set("kaia0001", &off).unwrap();
    let p2 = opened(&fx, &root);
    assert_eq!(p2.mentions("kaia0001").unwrap(), []);
    assert!(p2.collection_preview(&q).unwrap().is_empty());
}

#[test]
fn trash_and_restore_a_lore_entry() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    let r = p
        .codex_create(
            CodexKind::Lore,
            "Lantern festival",
            &[alias("festival")],
            None,
        )
        .unwrap();
    let file = root.join("codex/lore/Lantern festival.md");
    let before = std::fs::read(&file).unwrap();
    let tree = p.node_trash(&r.id).unwrap();
    let node = tree.trash.iter().find(|n| n.id == r.id).unwrap();
    assert_eq!(node.trashed_from.as_deref(), Some("codex-lore"));
    std::fs::remove_dir_all(root.join("codex/lore")).unwrap();
    p.handle_fs_events(&[root.join("codex/lore")]);
    p.node_restore(&r.id).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), before);
    let list = p.codex_list().unwrap();
    assert_eq!(list.last().unwrap().id, r.id, "lore last");
    assert_eq!(list.last().unwrap().kind, CodexKind::Lore);
    assert!(!root.join("codex/lores").exists());
    no_folder_yaml_under_codex(&root);
}

#[test]
fn lore_steps_never_write_a_folder_file_under_codex() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    let id = p
        .codex_create(CodexKind::Lore, "Curfew", &[alias("the bell")], None)
        .unwrap()
        .id;
    for kind in [CodexKind::Character, CodexKind::Lore, CodexKind::Item] {
        p.codex_set(
            &id,
            &CodexPatch {
                kind: Some(kind),
                link: Some(kind != CodexKind::Lore),
                ..Default::default()
            },
        )
        .unwrap();
    }
    p.codex_set(
        &id,
        &CodexPatch {
            kind: Some(CodexKind::Lore),
            ..Default::default()
        },
    )
    .unwrap();
    p.node_rename(&id, "The curfew").unwrap();
    p.node_rename_file(&id).unwrap();
    p.doc_set_meta(
        &id,
        &MetaPatch {
            meta: Some([("category".to_string(), Some(json!("rule")))].into()),
            ..Default::default()
        },
    )
    .unwrap();
    p.node_trash(&id).unwrap();
    p.node_restore(&id).unwrap();
    p.template_save(&id, "Rule sheet").unwrap();
    assert!(root.join("codex/lore/The curfew.md").is_file());
    let e = p
        .codex_list()
        .unwrap()
        .into_iter()
        .find(|e| e.id == id)
        .unwrap();
    assert_eq!((e.kind, e.link), (CodexKind::Lore, true));
    no_folder_yaml_under_codex(&root);
    let p = open(&root);
    no_folder_yaml_under_codex(&root);
    assert!(!outline(&p.binder_tree().unwrap()).contains("codex/"));
}

#[test]
fn edits_keep_the_family_line() {
    let fx = fixture();
    let line =
        "family: [{ relation: spouse, of: mara0001 }, {relation: child,of: sumi0001}] # mine\n";
    let text = format!(
        "---\nid: kaia0001\ntitle: Kai Asano\nkind: character\naliases: [Kai]\n{line}meta:\n  age: \"30\"\n---\nBody.\n"
    );
    let setup = json!({ "codex/characters/Kai Asano.md": text });
    let (_t, root) = project(&fx, "en", Some(&setup));
    let mut p = opened(&fx, &root);
    p.node_rename("kaia0001", "Kai Asano-Kisaragi").unwrap();
    p.doc_set_meta(
        "kaia0001",
        &MetaPatch {
            meta: Some([("age".to_string(), Some(json!("31")))].into()),
            ..Default::default()
        },
    )
    .unwrap();
    p.codex_set(
        "kaia0001",
        &CodexPatch {
            summary: Some(Some("Runs the ferry.".into())),
            tint: Some(Some(crate::core::model::Ink::Ai)),
            link: Some(false),
            aliases: Some(vec![alias("Kai"), alias("Asano")]),
            ..Default::default()
        },
    )
    .unwrap();
    p.codex_set(
        "kaia0001",
        &CodexPatch {
            kind: Some(CodexKind::Lore),
            ..Default::default()
        },
    )
    .unwrap();
    let path = p
        .codex_list()
        .unwrap()
        .into_iter()
        .find(|e| e.id == "kaia0001")
        .unwrap()
        .path;
    let got = std::fs::read_to_string(root.join(&path)).unwrap();
    assert!(got.contains(&format!("\n{line}")), "{got}");
    assert_eq!(
        got,
        format!(
            "---\nid: kaia0001\ntitle: Kai Asano-Kisaragi\nkind: lore\naliases: [Kai, Asano]\nsummary: Runs the ferry.\ntint: ai\nlink: false\n{line}meta:\n  age: \"31\"\n---\nBody.\n"
        )
    );
    let e = p
        .codex_list()
        .unwrap()
        .into_iter()
        .find(|e| e.id == "kaia0001")
        .unwrap();
    assert_eq!(e.family.len(), 2);
}

#[test]
fn portrait_and_focus_round_trip_validate_and_count_refs() {
    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);
    let png = {
        let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([200, 140, 90, 255]));
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.into_inner()
    };
    let added = p.asset_add("mara.png", &png).unwrap();
    let asset_path = added.asset.path.clone();

    let created = p
        .codex_create(CodexKind::Character, "Mara Kisaragi", &[], None)
        .unwrap();
    let id = created.id;

    let set = p
        .codex_set(
            &id,
            &CodexPatch {
                portrait: Some(Some(asset_path.clone())),
                portrait_focus: Some(Some([0.5, 0.22])),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(set.portrait.as_deref(), Some(asset_path.as_str()));
    assert_eq!(set.portrait_focus, Some([0.5, 0.22]));

    let assets = p.assets_list().unwrap();
    let info = assets.iter().find(|a| a.path == asset_path).unwrap();
    assert_eq!(info.refs, 1);

    let disk = std::fs::read_to_string(root.join(&set.path)).unwrap();
    assert!(
        disk.contains(&format!("portrait: {asset_path}\n")),
        "{disk}"
    );
    assert!(disk.contains("portrait_focus: [0.5, 0.22]\n"), "{disk}");

    assert!(
        p.codex_set(
            &id,
            &CodexPatch {
                portrait: Some(Some("../outside.png".into())),
                ..Default::default()
            }
        )
        .is_err()
    );
    assert!(
        p.codex_set(
            &id,
            &CodexPatch {
                portrait: Some(Some("https://example.com/a.png".into())),
                ..Default::default()
            }
        )
        .is_err()
    );
    assert!(
        p.codex_set(
            &id,
            &CodexPatch {
                portrait_focus: Some(Some([f32::NAN, 0.5])),
                ..Default::default()
            }
        )
        .is_err()
    );

    let cleared = p
        .codex_set(
            &id,
            &CodexPatch {
                portrait: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(cleared.portrait, None);
    assert_eq!(cleared.portrait_focus, None);
    let assets_after = p.assets_list().unwrap();
    let info_after = assets_after.iter().find(|a| a.path == asset_path).unwrap();
    assert_eq!(info_after.refs, 0);
}

#[test]
fn family_link_and_unlink_support_extended_kinship_and_legacy_mirrors() {
    use crate::core::model::{FamilyLink, FamilyRelation};

    let fx = fixture();
    let setup = json!({
        "codex/characters/Mara.md": "---\nid: mara0001\ntitle: Mara\nkind: character\nfamily: [{ relation: child, of: sumi0001 }]\n---\nMara body.\n",
        "codex/characters/Sumi.md": "---\nid: sumi0001\ntitle: Sumi\nkind: character\nfamily: [{ relation: mother, of: mara0001 }]\n---\nSumi body.\n",
        "codex/characters/Taro.md": "---\nid: taro0001\ntitle: Taro\nkind: character\n---\nTaro body.\n",
        "codex/characters/Kei.md": "---\nid: kei00001\ntitle: Kei\nkind: character\n---\nKei body.\n",
        "codex/places/Harbor.md": "---\nid: harb0001\ntitle: Harbor\nkind: place\n---\nHarbor.\n",
    });
    let (_t, root) = project(&fx, "en", Some(&setup));
    let mut p = opened(&fx, &root);

    assert!(
        p.codex_family_link("mara0001", FamilyRelation::Cousin, "mara0001")
            .is_err()
    );
    assert!(
        p.codex_family_link("mara0001", FamilyRelation::Cousin, "harb0001")
            .is_err()
    );

    let entries = p
        .codex_family_link("mara0001", FamilyRelation::Cousin, "taro0001")
        .unwrap();
    let mara = entries.iter().find(|e| e.id == "mara0001").unwrap();
    let taro = entries.iter().find(|e| e.id == "taro0001").unwrap();
    assert!(mara.family.contains(&FamilyLink {
        relation: FamilyRelation::Cousin,
        of: "taro0001".into(),
    }));
    assert!(taro.family.is_empty());

    let entries = p
        .codex_family_link("taro0001", FamilyRelation::Cousin, "mara0001")
        .unwrap();
    let taro = entries.iter().find(|e| e.id == "taro0001").unwrap();
    assert!(taro.family.is_empty());

    let entries = p
        .codex_family_link("kei00001", FamilyRelation::Uncle, "mara0001")
        .unwrap();
    let kei = entries.iter().find(|e| e.id == "kei00001").unwrap();
    assert_eq!(
        kei.family,
        vec![FamilyLink {
            relation: FamilyRelation::Uncle,
            of: "mara0001".into(),
        }]
    );

    let entries = p
        .codex_family_unlink("sumi0001", "mara0001", Some(FamilyRelation::Mother))
        .unwrap();
    let sumi = entries.iter().find(|e| e.id == "sumi0001").unwrap();
    let mara = entries.iter().find(|e| e.id == "mara0001").unwrap();
    assert!(sumi.family.is_empty());
    assert!(!mara.family.iter().any(|l| l.of == "sumi0001"));
    let sumi_disk = std::fs::read_to_string(root.join("codex/characters/Sumi.md")).unwrap();
    assert!(!sumi_disk.contains("family:"));
    assert!(sumi_disk.ends_with("Sumi body.\n"));

    let entries = p
        .codex_family_unlink("mara0001", "kei00001", Some(FamilyRelation::Nibling))
        .unwrap();
    let kei = entries.iter().find(|e| e.id == "kei00001").unwrap();
    assert!(kei.family.is_empty());
}

#[test]
fn boards_crud_revision_guard_and_deterministic_canvas() {
    use crate::core::model::{BoardEdge, BoardEdgeKind, BoardNode, BoardNodeKind};

    let fx = fixture();
    let (_t, root) = project(&fx, "en", None);
    let mut p = opened(&fx, &root);

    assert!(p.board_list().unwrap().is_empty());

    let node = BoardNode {
        id: "n1".into(),
        kind: BoardNodeKind::File,
        x: 120,
        y: 80,
        width: 220,
        height: 88,
        color: None,
        file: Some("codex/characters/Mara.md".into()),
        text: None,
        label: None,
        url: None,
        kalem_id: Some("mara0001".into()),
    };
    let edge = BoardEdge {
        id: "e1".into(),
        from_node: "n1".into(),
        to_node: "n2".into(),
        from_side: None,
        to_side: None,
        from_end: None,
        to_end: None,
        color: None,
        label: Some("owes a debt".into()),
        kalem_kind: Some(BoardEdgeKind::Secret),
    };

    let created = p
        .board_create("Harbor Web", vec![node.clone()], vec![edge.clone()])
        .unwrap();
    assert_eq!(created.info.id, "Harbor Web");
    assert_eq!(created.info.path, "codex/boards/Harbor Web.canvas");
    assert_eq!(created.info.node_count, 1);
    assert_eq!(created.info.edge_count, 1);

    let raw = std::fs::read_to_string(root.join("codex/boards/Harbor Web.canvas")).unwrap();
    assert!(raw.contains("\"kalemId\":\"mara0001\""));
    assert!(raw.contains("\"kalemKind\":\"secret\""));
    assert!(raw.ends_with("}\n"));

    let mut moved = node.clone();
    moved.x = 340;
    assert!(
        p.board_save(
            &created.info.id,
            vec![moved.clone()],
            vec![edge.clone()],
            Some("stale-rev"),
        )
        .is_err()
    );

    let saved = p
        .board_save(
            &created.info.id,
            vec![moved],
            vec![edge],
            Some(&created.info.rev),
        )
        .unwrap();
    assert_ne!(saved.info.rev, created.info.rev);
    assert_eq!(saved.nodes[0].x, 340);

    let renamed = p.board_rename(&created.info.id, "Kisaragi Web").unwrap();
    assert_eq!(renamed.id, "Kisaragi Web");
    assert!(!root.join("codex/boards/Harbor Web.canvas").exists());
    assert!(root.join("codex/boards/Kisaragi Web.canvas").is_file());

    let mut reopened = open(&root);
    assert!(
        !reopened
            .codex_list()
            .unwrap()
            .iter()
            .any(|e| e.path.contains("boards"))
    );
    let listed = reopened.board_list().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "Kisaragi Web");

    reopened.board_delete("Kisaragi Web").unwrap();
    assert!(reopened.board_list().unwrap().is_empty());
}
