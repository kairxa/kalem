use serde_json::{Value, json};

use super::*;
use crate::export::ir::{self, Book, Division, Plan, PlanItem};
use crate::export::{self, compile_to};
use crate::fs::{StdFs, TMP_SUFFIX};
use crate::model::{
    CompileConfig, CompileFormat, CompilePreset, CompileProgress, CompileScope, CompileStage,
    MetaPatch,
};
use crate::watch::CoreEvent;

pub fn contract() -> Value {
    let text = std::fs::read_to_string(fixture_dir("contract/compile.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn yaml_project(yaml: &str) -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("p");
    put(&root, "kalem.yaml", yaml);
    put(
        &root,
        "manuscript/_folder.yaml",
        "id: mnscrpt1\ntitle: Manuscript\norder: []\n",
    );
    std::fs::create_dir_all(root.join("trash")).unwrap();
    (tmp, root)
}

#[test]
fn contract_config_cases() {
    let c = contract();
    let defaults: Vec<CompilePreset> = serde_json::from_value(c["defaults"].clone()).unwrap();
    assert_eq!(export::default_config().presets, defaults, "defaults");
    for case in c["config"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let (_t, root) = yaml_project(case["yaml"].as_str().unwrap());
        let p = open(&root);
        let want: CompileConfig = serde_json::from_value(case["expect"].clone()).unwrap();
        assert_eq!(p.compile_config().unwrap(), want, "{name}");
    }
}

#[test]
fn contract_set_cases() {
    let c = contract();
    for case in c["set"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let (_t, root) = yaml_project(case["yaml"].as_str().unwrap());
        let mut p = open(&root);
        let config: CompileConfig = serde_json::from_value(case["config"].clone()).unwrap();
        let back = p.compile_config_set(&config).unwrap();
        let text = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
        assert_eq!(text, case["expect_yaml"].as_str().unwrap(), "{name}");
        assert_eq!(back, config, "{name}: read back");
        assert_eq!(
            p.compile_config().unwrap(),
            config,
            "{name}: compile_config"
        );
        let before = std::fs::metadata(root.join("kalem.yaml"))
            .unwrap()
            .modified()
            .unwrap();
        p.compile_config_set(&config).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("kalem.yaml")).unwrap(),
            text,
            "{name}: idempotent"
        );
        let _ = before;
    }
}

#[test]
fn set_is_a_self_write_and_keeps_the_project_info() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let events = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = events.clone();
    p.set_sink(Arc::new(move |e| sink.lock().unwrap().push(e)));
    let info = p.snapshot().unwrap().project;
    let mut config = p.compile_config().unwrap();
    config.author = Some("Ayu Lestari".into());
    config.last = Some(CompileFormat::Epub);
    config.presets[4].font = "EB Garamond".into();
    p.compile_config_set(&config).unwrap();
    let events = p.handle_fs_events(&[root.join("kalem.yaml")]);
    assert!(
        !events.iter().any(|e| matches!(e, CoreEvent::Reloaded(_))),
        "no PROJECT_RELOADED after our own write: {events:?}"
    );
    assert_eq!(p.snapshot().unwrap().project, info);
    let text = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    assert!(text.contains("title: Bintang Jatuh\nauthor: Ayu Lestari\nlang: id\n"));
    assert!(text.contains("\ncompile:\n  last: epub\n  md: {"));
}

#[test]
fn set_rejects_what_it_cannot_write() {
    let (_t, root) = yaml_project("format: 1\nid: x1\ntitle: T\n");
    let mut p = open(&root);
    let before = std::fs::read(root.join("kalem.yaml")).unwrap();
    let mut bad = p.compile_config().unwrap();
    bad.presets[3].font = " ".into();
    assert_eq!(kind_of(p.compile_config_set(&bad).unwrap_err()), "invalid");
    let mut bad = p.compile_config().unwrap();
    bad.presets.remove(0);
    assert_eq!(kind_of(p.compile_config_set(&bad).unwrap_err()), "invalid");
    let mut bad = p.compile_config().unwrap();
    bad.presets[0].scope = CompileScope::Folder { id: "".into() };
    assert_eq!(kind_of(p.compile_config_set(&bad).unwrap_err()), "invalid");
    assert_eq!(std::fs::read(root.join("kalem.yaml")).unwrap(), before);
}

#[test]
fn block_style_entries_become_one_line_and_crlf_stays() {
    let yaml = "format: 1\r\nid: x1\r\ntitle: T\r\ncompile:\r\n  epub:\r\n    front_matter: false\r\n    paragraphs: spaced\r\n  last: md\r\n";
    let (_t, root) = yaml_project(yaml);
    let mut p = open(&root);
    let mut config = p.compile_config().unwrap();
    assert!(!config.presets[3].front_matter);
    config.presets[3].front_matter = true;
    p.compile_config_set(&config).unwrap();
    let text = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    assert!(text.contains("  epub: { scope: { kind: manuscript }, front_matter: true, paragraphs: spaced, page: a5, font: Libertinus Serif, running_heads: false, page_numbers: false }\r\n  last: md\r\n"), "{text}");
    assert!(
        !text.replace("\r\n", "").contains('\n'),
        "CRLF kept: {text:?}"
    );
    assert_eq!(p.compile_config().unwrap(), config);
}

#[test]
fn a_new_projects_kalem_yaml_is_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("baru");
    let p = Project::create(&root, "Baru").unwrap();
    let id = p.snapshot().unwrap().project.id;
    assert_eq!(
        std::fs::read_to_string(root.join("kalem.yaml")).unwrap(),
        format!(
            "format: 1\nid: {id}\ntitle: Baru\nlang: en\ntargets: {{project: null, session: null, unit: words}}\nlabels: [scene, chapter, interlude]\nstatuses: [todo, draft, revised, done]\n"
        )
    );
    assert_eq!(p.compile_config().unwrap(), export::default_config());
}

#[test]
fn contract_include_cases() {
    let c = contract();
    for case in c["include"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let (_t, root) = yaml_project("format: 1\nid: x1\ntitle: T\n");
        let rel = case["path"].as_str().unwrap();
        let text = case["text"].as_str().unwrap();
        put(&root, rel, text);
        let mut p = open(&root);
        let tree = p.binder_tree().unwrap();
        let id = if rel.ends_with("_folder.yaml") {
            "chap0002"
        } else {
            "scen0001"
        };
        let hash = (!rel.ends_with("_folder.yaml")).then(|| p.doc_read(id).unwrap().hash);
        let patch: MetaPatch = serde_json::from_value(case["patch"].clone()).unwrap();
        let _ = tree;
        p.doc_set_meta(id, &patch).unwrap();
        let after = std::fs::read_to_string(root.join(rel)).unwrap();
        match case["expect"].as_str() {
            Some(want) => assert_eq!(after, want, "{name}"),
            None => assert_eq!(after, text, "{name}: nothing written"),
        }
        if let Some(h) = hash {
            assert_eq!(
                p.doc_read(id).unwrap().hash,
                h,
                "{name}: the body hash never moves"
            );
        }
        let tree = p.binder_tree().unwrap();
        let node = find(&tree, id).unwrap();
        let excluded = case["expect"]
            .as_str()
            .unwrap_or(text)
            .contains("compile: false");
        assert_eq!(node.compile, !excluded, "{name}: BinderNode.compile");
    }
}

fn find<'a>(tree: &'a BinderTree, id: &str) -> Option<&'a BinderNode> {
    fn go<'a>(n: &'a BinderNode, id: &str) -> Option<&'a BinderNode> {
        if n.id == id {
            return Some(n);
        }
        n.children.iter().find_map(|c| go(c, id))
    }
    go(&tree.manuscript, id).or_else(|| tree.trash.iter().find_map(|n| go(n, id)))
}

#[test]
fn the_flag_survives_move_trash_restore_and_follows_external_edits() {
    let (_t, root) = copy_fixture("compile");
    let mut p = open(&root);
    let tree = p.binder_tree().unwrap();
    assert!(
        !find(&tree, "scen0004").unwrap().compile,
        "after open: a doc"
    );
    assert!(
        !find(&tree, "chap0004").unwrap().compile,
        "after open: a folder"
    );
    assert!(
        find(&tree, "scen0006").unwrap().compile,
        "only the node's own key"
    );
    p.doc_set_meta(
        "scen0005",
        &serde_json::from_value(json!({"compile": false})).unwrap(),
    )
    .unwrap();
    assert!(!find(&p.binder_tree().unwrap(), "scen0005").unwrap().compile);
    let tree = p.node_move("scen0005", "chap0003", 0).unwrap();
    assert!(!find(&tree, "scen0005").unwrap().compile, "after move");
    let tree = p.node_trash("scen0005").unwrap();
    assert!(!find(&tree, "scen0005").unwrap().compile, "after trash");
    let tree = p.node_restore("scen0005").unwrap();
    assert!(!find(&tree, "scen0005").unwrap().compile, "after restore");
    let tree = p
        .doc_set_meta(
            "scen0005",
            &serde_json::from_value(json!({"compile": null})).unwrap(),
        )
        .map(|_| p.binder_tree().unwrap())
        .unwrap();
    assert!(find(&tree, "scen0005").unwrap().compile, "included again");
    let path = root.join("manuscript/Epilogue.md");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replace("title: Epilogue\n", "title: Epilogue\ncompile: false\n"),
    )
    .unwrap();
    let events = p.handle_fs_events(&[path]);
    assert!(
        events.iter().any(|e| matches!(
            e,
            CoreEvent::External(crate::model::ExternalChange::TreeChanged)
        )),
        "{events:?}"
    );
    assert!(!find(&p.binder_tree().unwrap(), "scen0010").unwrap().compile);
}

fn walk_project(c: &Value) -> (TempDir, PathBuf) {
    fn node(dir: &Path, n: &Value) {
        let id = n["id"].as_str().unwrap();
        if n["folder"] == json!(true) {
            let sub = dir.join(id);
            std::fs::create_dir_all(&sub).unwrap();
            folder(&sub, n);
        } else {
            let mut front = format!("---\nid: {id}\ntitle: {}\n", n["title"].as_str().unwrap());
            if let Some(t) = n["type"].as_str() {
                front.push_str(&format!("type: {t}\n"));
            }
            if n["compile"] == json!(false) {
                front.push_str("compile: false\n");
            }
            if let Some(t) = n["trashed_from"].as_str() {
                front.push_str(&format!("trashed_from: {t}\n"));
            }
            front.push_str("---\n");
            front.push_str(n["body"].as_str().unwrap_or(""));
            std::fs::write(dir.join(format!("{id}.md")), front).unwrap();
        }
    }
    fn folder(dir: &Path, n: &Value) {
        let children = n["children"].as_array().cloned().unwrap_or_default();
        let order: Vec<&str> = children.iter().map(|c| c["id"].as_str().unwrap()).collect();
        let mut text = format!(
            "id: {}\ntitle: {}\n",
            n["id"].as_str().unwrap(),
            n["title"].as_str().unwrap()
        );
        if n["compile"] == json!(false) {
            text.push_str("compile: false\n");
        }
        text.push_str(&format!("order: [{}]\n", order.join(", ")));
        std::fs::write(dir.join("_folder.yaml"), text).unwrap();
        for c in &children {
            node(dir, c);
        }
    }
    let w = &c["walk"];
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("walk");
    std::fs::create_dir_all(root.join("manuscript")).unwrap();
    std::fs::create_dir_all(root.join("trash")).unwrap();
    std::fs::write(
        root.join("kalem.yaml"),
        "format: 1\nid: walkfix1\ntitle: Walk\n",
    )
    .unwrap();
    folder(
        &root.join("manuscript"),
        &json!({"id": "mnscrpt1", "title": "Manuscript", "children": w["tree"]}),
    );
    for t in w["trash"].as_array().unwrap() {
        node(&root.join("trash"), t);
    }
    let lines: Vec<String> = w["collections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let items: Vec<&str> = c["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_str().unwrap())
                .collect();
            format!(
                "- {{ id: {}, name: {}, kind: {}, items: [{}] }}\n",
                c["id"].as_str().unwrap(),
                c["name"].as_str().unwrap(),
                c["kind"].as_str().unwrap(),
                items.join(", ")
            )
        })
        .collect();
    std::fs::write(root.join("collections.yaml"), lines.concat()).unwrap();
    (tmp, root)
}

fn structure(plan: &Plan) -> Value {
    let chapter = |c: &ir::PlanChapter| json!({"title": c.title, "scenes": c.docs});
    Value::Array(
        plan.items
            .iter()
            .map(|i| match i {
                PlanItem::Part { title, chapters } => {
                    json!({"part": title, "chapters": chapters.iter().map(chapter).collect::<Vec<_>>()})
                }
                PlanItem::Chapter(c) => chapter(c),
            })
            .collect(),
    )
}

fn preset_for(scope: CompileScope) -> CompilePreset {
    CompilePreset {
        scope,
        ..export::default_preset(CompileFormat::Md)
    }
}

#[test]
fn contract_walk_cases() {
    let c = contract();
    let (_t, root) = walk_project(&c);
    let p = open(&root);
    for case in c["walk"]["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let scope: CompileScope = serde_json::from_value(case["scope"].clone()).unwrap();
        match (p.compile_input(&preset_for(scope)), case.get("error")) {
            (Ok(input), None) => {
                let docs: Vec<String> = serde_json::from_value(case["docs"].clone()).unwrap();
                assert_eq!(input.plan.docs(), docs, "{name}: docs");
                assert_eq!(input.plan.excluded, case["excluded"], "{name}: excluded");
                assert_eq!(
                    structure(&input.plan),
                    case["structure"],
                    "{name}: structure"
                );
                let mut keys: Vec<&String> = input.bodies.keys().collect();
                keys.sort();
                let mut want: Vec<&String> = docs.iter().collect();
                want.sort();
                assert_eq!(keys, want, "{name}: only the compiled bodies are read");
            }
            (Err(e), Some(kind)) => assert_eq!(kind_of(e), kind.as_str().unwrap(), "{name}"),
            (got, _) => panic!("{name}: {got:?}"),
        }
    }
    let scope = CompileScope::Collection {
        id: "nosuchid".into(),
    };
    assert_eq!(
        kind_of(p.compile_input(&preset_for(scope)).unwrap_err()),
        "not_found"
    );
}

pub fn fixture(lang: &str) -> (TempDir, PathBuf, Project) {
    let (t, root) = copy_fixture("compile");
    let path = root.join("kalem.yaml");
    let yaml = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, yaml.replace("lang: en", &format!("lang: {lang}"))).unwrap();
    let p = open(&root);
    (t, root, p)
}

pub fn fixture_book(lang: &str, format: CompileFormat) -> (Book, CompilePreset) {
    let (_t, _root, p) = fixture(lang);
    let preset = export::default_preset(format);
    let input = p.compile_input(&preset).unwrap();
    let mut book = ir::build(&input, preset.front_matter, &mut |_, _| {});
    let for_epub = format == CompileFormat::Epub;
    ir::load_images_for(&mut book, &StdFs, &input.root, for_epub);
    if for_epub {
        ir::load_cover(&mut book, &StdFs, &input.root);
    }
    (book, preset)
}

#[test]
fn the_fixture_ir() {
    let (book, _) = fixture_book("en", CompileFormat::Pdf);
    insta::assert_yaml_snapshot!("compile_fixture_ir", book);
    assert_eq!(book.docs, 7);
    assert_eq!(
        book.excluded, 3,
        "a compile:false doc, a VN doc, a doc under a compile:false folder"
    );
    assert_eq!(book.chapter_level, 2);
    let ids: Vec<String> = ir::chapters(&book)
        .iter()
        .flat_map(|(_, c)| c.scenes.iter().map(|s| s.id.clone()))
        .collect();
    assert_eq!(
        ids,
        [
            "scen0001", "scen0002", "scen0003", "scen0005", "scen0008", "scen0011", "scen0010"
        ]
    );
    let notes: Vec<(String, u32)> = book.notes.iter().map(|n| (n.id.clone(), n.n)).collect();
    assert_eq!(
        notes,
        [
            ("scen0001-1".to_string(), 1),
            ("scen0001-2".into(), 2),
            ("scen0002-1".into(), 3)
        ]
    );
    assert_eq!(book.dropped.len(), 1, "the orphan definition");
    assert_eq!(book.images, 5);
    assert_eq!(book.images_skipped, 2);
    let mut assets = Vec::new();
    for (_, c) in ir::chapters(&book) {
        for s in &c.scenes {
            for b in &s.blocks {
                if let ir::Block::Image { asset, .. } = b {
                    assets.push(asset.clone());
                }
            }
        }
    }
    let png = Some("_assets/harbour-84e91f59d0ab.png".to_string());
    let jpg = Some("_assets/lantern-307fe4b1130c.jpg".to_string());
    assert_eq!(assets, [None, png.clone(), jpg, png, None]);
    let files: Vec<(&str, u32, u32)> = book
        .assets
        .values()
        .map(|d| (d.file.as_str(), d.width, d.height))
        .collect();
    assert_eq!(
        files,
        [
            ("harbour-84e91f59d0ab.png", 2400, 1600),
            ("lantern-307fe4b1130c.jpg", 120, 80)
        ]
    );
}

#[test]
fn the_ir_text_counts_like_the_docs() {
    for lang in ["en", "id"] {
        let (_t, _root, p) = fixture(lang);
        let preset = export::default_preset(CompileFormat::Pdf);
        let input = p.compile_input(&preset).unwrap();
        let book = ir::build(&input, true, &mut |_, _| {});
        let tree = p.binder_tree().unwrap();
        let want = input
            .plan
            .docs()
            .iter()
            .fold(crate::model::Counts::default(), |acc, id| {
                let c = find(&tree, id).unwrap().counts;
                crate::model::Counts {
                    words: acc.words + c.words,
                    chars: acc.chars + c.chars,
                }
            });
        let mut got = ir::counted(&book);
        for d in &book.dropped {
            let c = crate::counts::count_plain(d);
            got.words += c.words;
            got.chars += c.chars;
        }
        assert_eq!(
            got, want,
            "{lang}: IR text (+ dropped notes) == the docs' counts"
        );
    }
}

#[test]
fn scopes_compile_their_part() {
    let (_t, _root, p) = fixture("en");
    let input = p
        .compile_input(&preset_for(CompileScope::Folder {
            id: "part0001".into(),
        }))
        .unwrap();
    assert_eq!(
        input.plan.docs(),
        ["scen0001", "scen0002", "scen0003", "scen0005"]
    );
    let book = ir::build(&input, false, &mut |_, _| {});
    assert!(matches!(&book.divisions[..], [Division::Part { .. }]));
    let input = p
        .compile_input(&preset_for(CompileScope::Folder {
            id: "mscmp001".into(),
        }))
        .unwrap();
    assert_eq!(input.plan.docs().len(), 7);
    for id in ["scen0001", "scen0009"] {
        let scope = CompileScope::Folder { id: id.into() };
        assert_eq!(
            kind_of(p.compile_input(&preset_for(scope)).unwrap_err()),
            "not_found"
        );
    }
}

fn run(
    p: &Project,
    preset: &CompilePreset,
    path: &Path,
    job: u32,
) -> (
    crate::Result<crate::model::CompileResult>,
    Vec<CompileProgress>,
) {
    let input = match p.compile_input_for(preset, path) {
        Ok(input) => input,
        Err(e) => return (Err(e), Vec::new()),
    };
    let mut events = Vec::new();
    let r = compile_to(
        &input,
        preset,
        path,
        &StdFs,
        export::pdf::bundled_fonts(),
        job,
        &mut |e| events.push(e),
    );
    (r, events)
}

#[test]
fn compile_writes_the_file_and_reports_progress_in_order() {
    let (_t, _root, p) = fixture("en");
    let out = tempfile::tempdir().unwrap();
    for (job, format) in CompileFormat::ALL.into_iter().enumerate() {
        let preset = export::default_preset(format);
        let path = out.path().join(format!("book.{}", format.extension()));
        let (r, events) = run(&p, &preset, &path, job as u32 + 1);
        let r = r.unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(r.bytes as usize, bytes.len(), "{format:?}");
        assert_eq!((r.docs, r.excluded), (7, 3));
        assert_eq!(r.pages.is_some(), format == CompileFormat::Pdf);
        assert_eq!(
            r.warnings,
            [crate::model::CompileWarning::ImagesSkipped { count: 2 }],
            "{format:?}"
        );
        let files = if format == CompileFormat::Md { 3 } else { 1 };
        assert_eq!(r.files, files, "{format:?}");
        assert!(events.iter().all(|e| e.job == job as u32 + 1));
        let stages: Vec<CompileStage> = events.iter().map(|e| e.stage).collect();
        let reading = stages
            .iter()
            .take_while(|s| **s == CompileStage::Reading)
            .count();
        assert_eq!(
            &stages[reading..],
            [CompileStage::Writing, CompileStage::Done]
        );
        assert_eq!(events[0].done, 0);
        assert_eq!(events[reading - 1].done, 7);
        assert!(events.windows(2).all(|w| w[0].done <= w[1].done));
        assert!(events.iter().all(|e| e.total == 7));
    }
    let copied: Vec<String> = std::fs::read_dir(out.path().join("book-images"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(
        copied,
        ["harbour-84e91f59d0ab.png", "lantern-307fe4b1130c.jpg"]
    );
    assert_eq!(
        std::fs::read(out.path().join("book-images/lantern-307fe4b1130c.jpg")).unwrap(),
        std::fs::read(fixture_dir("compile/_assets/lantern-307fe4b1130c.jpg")).unwrap()
    );
    let md = std::fs::read_to_string(out.path().join("book.md")).unwrap();
    assert!(md.contains("![The harbour at dusk](book-images/harbour-84e91f59d0ab.png)"));
    assert!(md.contains("![](book-images/lantern-307fe4b1130c.jpg)"));
    assert!(!md.contains("postcard") && !md.contains("images/lantern.png"));
    let left: Vec<String> = std::fs::read_dir(out.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(TMP_SUFFIX))
        .collect();
    assert!(left.is_empty(), "no temp file left: {left:?}");
}

#[test]
fn compile_errors_leave_nothing_behind() {
    let (_t, root, p) = fixture("en");
    let preset = export::default_preset(CompileFormat::Html);
    let out = tempfile::tempdir().unwrap();
    let gone = out.path().join("gone").join("book.html");
    let (r, _) = run(&p, &preset, &gone, 1);
    assert_eq!(kind_of(r.unwrap_err()), "io");
    assert!(std::fs::read_dir(out.path()).unwrap().next().is_none());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let ro = out.path().join("ro");
        std::fs::create_dir(&ro).unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::write(ro.join("probe"), b"x").is_err() {
            let (r, _) = run(&p, &preset, &ro.join("book.html"), 2);
            assert_eq!(kind_of(r.unwrap_err()), "io");
            assert!(std::fs::read_dir(&ro).unwrap().next().is_none());
        }
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let canonical = crate::fs::canonical;
    let md = export::default_preset(CompileFormat::Md);
    for bad in [
        PathBuf::from("book.md"),
        root.join("manuscript").join("book.md"),
        root.join("manuscript/Part One/../book.md"),
        root.join("nowhere/../manuscript/book.md"),
        root.join("./manuscript/./book.md"),
        root.join("trash/book.md"),
        root.join("codex/book.md"),
        root.join("templates/book.md"),
        root.join("templates/x/book.md"),
    ] {
        assert_eq!(
            kind_of(export::check_target(&root, &bad, canonical).unwrap_err()),
            "invalid",
            "{}",
            bad.display()
        );
        let (r, events) = run(&p, &md, &bad, 3);
        assert_eq!(kind_of(r.unwrap_err()), "invalid", "{}", bad.display());
        assert!(events.is_empty());
        if bad.is_absolute() {
            assert!(!bad.exists(), "{} written", bad.display());
            let tmp = crate::fs::tmp_path(&bad);
            assert!(!tmp.exists(), "{} left", tmp.display());
        }
    }
    assert!(export::check_target(&root, &root.join("book.pdf"), canonical).is_ok());
    assert!(export::check_target(&root, &out.path().join("book.pdf"), canonical).is_ok());
    let empty = tempfile::tempdir().unwrap();
    let mut input = p.compile_input(&preset).unwrap();
    input.plan = Plan::default();
    let r = compile_to(
        &input,
        &preset,
        &empty.path().join("x.html"),
        &StdFs,
        export::pdf::bundled_fonts(),
        1,
        &mut |_| {},
    );
    assert_eq!(kind_of(r.unwrap_err()), "invalid");
}

#[test]
fn a_failed_markdown_images_write_leaves_nothing() {
    let (_t, _root, p) = fixture("en");
    let preset = export::default_preset(CompileFormat::Md);
    let out = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = out.path().join("book-images");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::write(dir.join("probe"), b"x").is_err() {
            let (r, _) = run(&p, &preset, &out.path().join("book.md"), 1);
            assert_eq!(kind_of(r.unwrap_err()), "io");
            assert!(
                std::fs::read_dir(&dir).unwrap().next().is_none(),
                "no image"
            );
            let left: Vec<_> = std::fs::read_dir(out.path())
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            assert_eq!(left, ["book-images"], "no main file, no temp file");
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let fs = crate::fs::fault::FaultFs::default();
    fs.ok_writes.store(1, std::sync::atomic::Ordering::SeqCst);
    fs.fail_writes.store(1, std::sync::atomic::Ordering::SeqCst);
    let input = p.compile_input(&preset).unwrap();
    let target = out.path().join("second.md");
    let r = compile_to(
        &input,
        &preset,
        &target,
        &fs,
        export::pdf::bundled_fonts(),
        2,
        &mut |_| {},
    );
    assert_eq!(kind_of(r.unwrap_err()), "io");
    assert!(!target.exists());
    assert!(!out.path().join("second-images").exists());
}

#[test]
fn the_pdf_is_quick() {
    let (_t, _root, p) = fixture("id");
    let out = tempfile::tempdir().unwrap();
    let preset = export::default_preset(CompileFormat::Pdf);
    let started = std::time::Instant::now();
    let (r, _) = run(&p, &preset, &out.path().join("book.pdf"), 1);
    let r = r.unwrap();
    let ms = started.elapsed().as_millis();
    println!(
        "fixture → PDF: {ms} ms ({} pages, {} bytes)",
        r.pages.unwrap(),
        r.bytes
    );
    assert!(ms <= 5000, "{ms} ms");
}

#[test]
fn a_changed_line_keeps_its_trailing_comment() {
    let yaml = "format: 1\nid: x1\ntitle: T\ncompile:\n  last: pdf  # what I use\n  pdf: { page: a5 }  # the paperback\n";
    let (_t, root) = yaml_project(yaml);
    let mut p = open(&root);
    let mut config = p.compile_config().unwrap();
    config.last = Some(CompileFormat::Epub);
    config.presets[4].page = crate::model::PageSize::Trade;
    p.compile_config_set(&config).unwrap();
    let text = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    assert!(text.contains("\n  last: epub  # what I use\n"), "{text}");
    assert!(
        text.contains("page: trade, font: Libertinus Serif, running_heads: true, page_numbers: true }  # the paperback\n"),
        "{text}"
    );
}

#[test]
fn epub_metadata_round_trips_through_compile_config_set() {
    let yaml = "format: 1\nid: x1\ntitle: T\n# keep comment\n";
    let (_t, root) = yaml_project(yaml);
    let mut p = open(&root);
    let mut cfg = p.compile_config().unwrap();
    cfg.cover = Some("./_assets/cover.jpg".into());
    cfg.description = Some("A quiet sea story.".into());
    cfg.series = Some("Harbour Cycle".into());
    cfg.series_number = Some("1.10".into());
    let back = p.compile_config_set(&cfg).unwrap();
    assert_eq!(back.cover.as_deref(), Some("_assets/cover.jpg"));
    assert_eq!(back.description.as_deref(), Some("A quiet sea story."));
    assert_eq!(back.series.as_deref(), Some("Harbour Cycle"));
    assert_eq!(back.series_number.as_deref(), Some("1.10"));
    assert_eq!(p.compile_config().unwrap(), back);
    let raw = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    assert!(raw.contains("# keep comment\n"), "{raw}");

    let mut bad_cover = back.clone();
    bad_cover.cover = Some("../escape.png".into());
    assert_eq!(
        kind_of(p.compile_config_set(&bad_cover).unwrap_err()),
        "invalid"
    );

    let mut bad_num = back.clone();
    bad_num.series_number = Some("Book 1".into());
    assert_eq!(
        kind_of(p.compile_config_set(&bad_num).unwrap_err()),
        "invalid"
    );

    let mut cleared = back;
    cleared.cover = None;
    cleared.description = None;
    cleared.series = None;
    cleared.series_number = None;
    let after = p.compile_config_set(&cleared).unwrap();
    assert_eq!(after.cover, None);
    assert_eq!(after.description, None);
    assert_eq!(after.series, None);
    assert_eq!(after.series_number, None);
    let raw_after = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    assert!(!raw_after.contains("cover:"), "{raw_after}");
    assert!(!raw_after.contains("series:"), "{raw_after}");
    assert!(!raw_after.contains("series_number:"), "{raw_after}");
}

#[test]
fn compile_config_preserves_multiline_long_description_comments_and_preexisting_cover() {
    let yaml = "\
format: 1
id: x1
title: T
# keep comment
cover: art/cover.pdf
description: |
  First paragraph.

  Second paragraph.
series_number: 1
";
    let (_t, root) = yaml_project(yaml);
    let mut p = open(&root);

    let mut cfg = p.compile_config().unwrap();
    assert_eq!(cfg.cover.as_deref(), Some("art/cover.pdf"));
    assert_eq!(
        cfg.description.as_deref(),
        Some("First paragraph.\n\nSecond paragraph.")
    );
    assert_eq!(cfg.series, None);
    assert_eq!(cfg.series_number, None);

    cfg.last = Some(CompileFormat::Pdf);
    let saved = p.compile_config_set(&cfg).unwrap();
    assert_eq!(saved.cover.as_deref(), Some("art/cover.pdf"));
    assert_eq!(
        saved.description.as_deref(),
        Some("First paragraph.\n\nSecond paragraph.")
    );
    let raw = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    assert!(raw.contains("# keep comment\n"), "{raw}");
    assert!(raw.contains("description: |\n"), "{raw}");

    let long1 = "A long blurb with many words to pass eighty columns easily. ".repeat(4);
    let long1 = long1.trim().to_string();
    let long2 = format!("{long1}\n\nAnd a second paragraph after editing.");
    let mut edit1 = saved;
    edit1.description = Some(long1.clone());
    edit1.series = Some("Harbour Cycle".into());
    let after1 = p.compile_config_set(&edit1).unwrap();
    assert_eq!(after1.description.as_deref(), Some(long1.as_str()));
    assert_eq!(after1.series.as_deref(), Some("Harbour Cycle"));
    assert_eq!(after1.series_number, None);
    let raw1 = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    assert!(raw1.contains("# keep comment\n"), "{raw1}");
    assert!(!raw1.contains("series_number:"), "{raw1}");

    let mut edit2 = after1;
    edit2.description = Some(long2.clone());
    let after2 = p.compile_config_set(&edit2).unwrap();
    assert_eq!(after2.description.as_deref(), Some(long2.as_str()));
    let raw2 = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    assert!(raw2.contains("# keep comment\n"), "{raw2}");
}
