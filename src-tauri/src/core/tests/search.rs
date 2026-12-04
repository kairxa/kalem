use std::sync::atomic::Ordering;

use serde_json::{Value, json};

use super::*;
use crate::core::fs::fault::FaultFs;
use crate::core::model::{CheckpointReason, HitRef, SearchQuery, SearchScope, TextScope};
use crate::core::search::regex_check;

fn contract() -> Value {
    let text = std::fs::read_to_string(fixture_dir("contract/search.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn build(root: &Path, c: &Value) {
    let yaml = |v: &Value| crate::core::project::format::to_yaml(v);
    let doc = |dir: &Path, d: &Value| {
        let mut front = serde_json::Map::new();
        for k in ["id", "title", "synopsis"] {
            if !d[k].is_null() {
                front.insert(k.into(), d[k].clone());
            }
        }
        let text = format!(
            "---\n{}---\n{}",
            yaml(&Value::Object(front)),
            d["body"].as_str().unwrap()
        );
        std::fs::write(dir.join(format!("{}.md", d["id"].as_str().unwrap())), text).unwrap();
    };
    let ms = root.join("manuscript");
    std::fs::create_dir_all(root.join("trash")).unwrap();
    std::fs::create_dir_all(&ms).unwrap();
    std::fs::write(
        root.join("kalem.yaml"),
        "format: 1\nid: srchproj\ntitle: Search\n",
    )
    .unwrap();
    std::fs::write(
        root.join("collections.yaml"),
        c["collections_yaml"].as_str().unwrap(),
    )
    .unwrap();
    let folders = c["folders"].as_array().unwrap();
    let order: Vec<Value> = folders.iter().map(|f| f["id"].clone()).collect();
    let mut file = c["manuscript"].as_object().unwrap().clone();
    file.insert("order".into(), order.into());
    std::fs::write(ms.join("_folder.yaml"), yaml(&Value::Object(file))).unwrap();
    for f in folders {
        let dir = ms.join(f["id"].as_str().unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        let file = json!({ "id": f["id"], "title": f["title"], "order": f["children"] });
        std::fs::write(dir.join("_folder.yaml"), yaml(&file)).unwrap();
    }
    for d in c["docs"].as_array().unwrap() {
        doc(&ms.join(d["folder"].as_str().unwrap()), d);
    }
    for d in c["trash"].as_array().unwrap() {
        doc(&root.join("trash"), d);
    }
}

fn project(c: &Value) -> (tempfile::TempDir, PathBuf, Project) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("search");
    build(&root, c);
    let p = open(&root);
    (tmp, root, p)
}

fn query(v: &Value) -> SearchQuery {
    serde_json::from_value(v.clone()).unwrap()
}

fn strip_paths(mut v: Value) -> Value {
    for d in v["docs"].as_array_mut().unwrap() {
        d.as_object_mut().unwrap().remove("path");
    }
    v
}

#[test]
fn every_search_case_matches() {
    let c = contract();
    let (_t, _root, p) = project(&c);
    for case in c["search"].as_array().unwrap() {
        let got = serde_json::to_value(p.search(&query(&case["query"])).unwrap()).unwrap();
        assert_eq!(strip_paths(got), case["expect"], "{}", case["name"]);
    }
    for case in c["errors"].as_array().unwrap() {
        let q = query(&case["query"]);
        let err = p.search(&q).unwrap_err();
        assert_eq!(
            kind_of(err),
            case["error"].as_str().unwrap(),
            "{}",
            case["name"]
        );
        assert!(
            regex_check(&q.text).is_some(),
            "regex_check agrees: {}",
            case["name"]
        );
    }
}

#[test]
fn preview_carries_the_replacement() {
    let c = contract();
    let (_t, _root, p) = project(&c);
    let q = query(&c["replace"][1]["query"]);
    let r = p.replace_preview(&q, "$1 itu").unwrap();
    assert_eq!(r.total, 1);
    assert_eq!(r.docs[0].hits[0].replacement.as_deref(), Some("Tinta itu"));
    let scope = |s: Value| {
        let mut q = q.clone();
        q.scope = serde_json::from_value(s).unwrap();
        q
    };
    assert_eq!(
        kind_of(
            p.search(&scope(json!({"kind": "folders", "ids": ["nope"]})))
                .unwrap_err()
        ),
        "not_found"
    );
    assert_eq!(
        kind_of(
            p.search(&scope(json!({"kind": "collection", "id": "nope"})))
                .unwrap_err()
        ),
        "not_found"
    );
}

#[test]
fn every_replace_case_matches() {
    let c = contract();
    for case in c["replace"].as_array().unwrap() {
        let (_t, root, mut p) = project(&c);
        let before = files(&root);
        let hits: Option<Vec<HitRef>> = serde_json::from_value(case["hits"].clone()).unwrap();
        let r = p
            .replace_apply(
                &query(&case["query"]),
                case["replacement"].as_str().unwrap(),
                hits.as_deref(),
            )
            .unwrap();
        let name = &case["name"];
        assert_eq!(
            r.replaced,
            case["expect"]["replaced"].as_u64().unwrap() as u32,
            "{name}"
        );
        assert_eq!(
            r.skipped,
            case["expect"]["skipped"].as_u64().unwrap() as u32,
            "{name}"
        );
        let docs = case["expect"]["docs"].as_object().unwrap();
        for (id, want) in docs {
            let d = p.doc_read(id).unwrap();
            assert_eq!(d.meta.title, want["title"].as_str().unwrap(), "{name}");
            assert_eq!(
                d.meta.synopsis.as_deref(),
                want["synopsis"].as_str(),
                "{name}"
            );
            assert_eq!(d.body, want["body"].as_str().unwrap(), "{name}");
        }
        let after = files(&root);
        for path in changed(&before, &after) {
            let id = path.rsplit('/').next().unwrap().trim_end_matches(".md");
            assert!(
                path.starts_with('~'),
                "{name}: no file added or removed: {path}"
            );
            assert!(docs.contains_key(id), "{name}: {path} changed");
        }
        for (id, _) in docs {
            let rel = before
                .keys()
                .find(|k| k.ends_with(&format!("/{id}.md")))
                .unwrap();
            let (old, new) = (&before[rel], &after[rel]);
            let split = |b: &[u8]| {
                let s = crate::core::project::frontmatter::split(b);
                (s.prefix.to_vec(), s.body.to_vec())
            };
            let (fo, bo) = split(old);
            let (fn_, bn) = split(new);
            let q = query(&case["query"]);
            if q.fields.is_empty() || q.fields == [TextScope::Body] {
                assert_eq!(fo, fn_, "{name}: frontmatter untouched");
            } else {
                assert_eq!(bo, bn, "{name}: body untouched");
                let (gone, added) = line_diff(&fo, &fn_);
                assert_eq!((gone.len(), added.len()), (1, 1), "{name}: one line");
                let key = if q.fields.contains(&TextScope::Title) {
                    "title: "
                } else {
                    "synopsis: "
                };
                assert!(added[0].starts_with(key), "{name}: {added:?}");
            }
        }
    }
}

#[test]
fn nothing_to_replace_writes_nothing() {
    let c = contract();
    let (_t, root, mut p) = project(&c);
    let before = files(&root);
    let q = SearchQuery {
        text: "zebra".into(),
        regex: false,
        case: false,
        whole_word: false,
        fields: vec![],
        scope: SearchScope::Manuscript,
    };
    let r = p.replace_apply(&q, "x", None).unwrap();
    assert_eq!(
        (r.replaced, r.version.is_none(), r.checkpoint.is_none()),
        (0, true, true)
    );
    assert_eq!(files(&root), before);
}

#[test]
fn replace_takes_its_checkpoint_first_even_when_a_write_fails() {
    let c = contract();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("search");
    build(&root, &c);
    let fs = Arc::new(FaultFs::default());
    let mut p = open_with(fs.clone(), &root);
    with_history(&mut p, &tmp.path().join("repos"));
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    let d = p.doc_read("scen0002").unwrap();
    p.doc_write("scen0002", &format!("{}Pending.\n", d.body), &d.hash)
        .unwrap();
    let before = project_files(&root);
    let q = query(&c["replace"][0]["query"]);
    fs.ok_writes.store(1, Ordering::SeqCst);
    fs.fail_writes.store(1, Ordering::SeqCst);
    let err = p.replace_apply(&q, "boat", None).unwrap_err();
    assert!(["io", "busy"].contains(&kind_of(err).as_str()));
    let cp = p.history_list(None).unwrap()[0].clone();
    assert_eq!(cp.reason, Some(CheckpointReason::BeforeReplace));
    let changed_now = changed(&before, &project_files(&root));
    assert_eq!(changed_now, ["~manuscript/chap0001/scen0001.md"]);
    let r = p.history_restore(None, &cp.id).unwrap();
    assert!(r.version.is_some());
    assert_eq!(
        changed(&before, &project_files(&root)),
        Vec::<String>::new()
    );

    let r = p.replace_apply(&q, "boat", None).unwrap();
    let v = r.version.unwrap();
    assert_eq!(v.kind, crate::core::model::VersionKind::Replace);
    assert_eq!(v.title.as_deref(), Some("ferry → boat"));
    assert_eq!(r.checkpoint, None, "nothing was pending after the restore");
    let ids: Vec<&str> = r.changed.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["scen0001", "scen0003"]);
    let d = p
        .history_compare(
            "scen0001",
            &cp.id,
            Some(&v.id),
            crate::core::model::DiffGranularity::Word,
        )
        .unwrap();
    assert_eq!(d.deleted.words, 2);
    assert!(d.ops.iter().any(|o| o.text == "ferry"));
}

#[test]
fn a_replace_never_applies_offsets_found_in_other_text() {
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;
    let c = contract();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("search");
    build(&root, &c);
    let mut p = open(&root);
    with_history(&mut p, &tmp.path().join("repos"));
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    let d = p.doc_read("scen0002").unwrap();
    p.doc_write("scen0002", &format!("{}Pending.\n", d.body), &d.hash)
        .unwrap();
    let (entered_tx, entered) = mpsc::channel();
    let (release, release_rx) = mpsc::channel::<()>();
    let release_rx = Mutex::new(release_rx);
    let shared = p.shared();
    *shared.hook.lock().unwrap() = Some(Arc::new(move || {
        entered_tx.send(()).ok();
        release_rx
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(10))
            .ok();
    }));
    let q = query(&c["replace"][0]["query"]);
    let worker = {
        let shared = shared.clone();
        std::thread::spawn(move || shared.replace_apply(&q, "boat", None))
    };
    entered.recv_timeout(Duration::from_secs(10)).unwrap();
    let a = p.doc_read("scen0001").unwrap();
    p.doc_write(
        "scen0001",
        &format!("Morning came slowly. {}", a.body),
        &a.hash,
    )
    .unwrap();
    let j = p.doc_read("scen0003").unwrap();
    p.doc_write("scen0003", j.body.trim_start_matches('雨'), &j.hash)
        .unwrap();
    drop(release);
    let r = worker.join().unwrap().unwrap();
    *shared.hook.lock().unwrap() = None;
    assert_eq!(r.replaced, 3);
    assert_eq!(
        p.doc_read("scen0001").unwrap().body,
        "Morning came slowly. Mara waited on the platform.\nThe boat was late; the boat always was.\n"
    );
    assert_eq!(
        p.doc_read("scen0003").unwrap().body,
        "がホームの屋根を叩いた。ホームは暗い。\r\nKai: “boat?”\r\n"
    );
}
