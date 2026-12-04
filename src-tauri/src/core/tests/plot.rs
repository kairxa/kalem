use std::collections::HashSet;

use serde_json::{Value, json};

use super::*;
use crate::core::model::{
    FieldDef, FieldType, MetaPatch, NodeKind, PlotConfig, PlotStructure, PlotlineDef, SmartQuery,
};
use crate::core::project::ids;
use crate::core::watch::CoreEvent;

const ROOT: &str = "r00tr00t";

fn table() -> Value {
    let text = std::fs::read_to_string(fixture_dir("contract/plot.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn cases(section: &str) -> Vec<Value> {
    table()[section].as_array().unwrap().clone()
}

fn project(yaml: &str, folders: &[&str]) -> (tempfile::TempDir, PathBuf, Project) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("plot");
    let subs: Vec<&str> = folders.iter().copied().filter(|f| *f != ROOT).collect();
    put(&root, "kalem.yaml", yaml);
    put(
        &root,
        "manuscript/_folder.yaml",
        &format!(
            "id: {ROOT}\ntitle: Manuscript\norder: [{}]\n",
            subs.join(", ")
        ),
    );
    for f in &subs {
        put(
            &root,
            &format!("manuscript/{f}/_folder.yaml"),
            &format!("id: {f}\ntitle: {f}\norder: []\n"),
        );
    }
    std::fs::create_dir_all(root.join("trash")).unwrap();
    let p = open(&root);
    (tmp, root, p)
}

fn yaml_of(root: &Path) -> String {
    std::fs::read_to_string(root.join("kalem.yaml")).unwrap()
}

fn match_new(got: &str, want: &str, name: &str) -> Vec<String> {
    let pattern = format!(
        "^{}$",
        regex::escape(want).replace("<new>", "([0-9a-z]{8})")
    );
    let re = regex::Regex::new(&pattern).unwrap();
    let caps = re
        .captures(got)
        .unwrap_or_else(|| panic!("{name}:\n got: {got:?}\nwant: {want:?}"));
    caps.iter()
        .skip(1)
        .map(|m| m.unwrap().as_str().to_string())
        .collect()
}

#[test]
fn contract_config() {
    for c in cases("config") {
        let name = c["name"].as_str().unwrap();
        let (_t, _root, p) = project(c["yaml"].as_str().unwrap(), &[]);
        let info = p.snapshot().unwrap().project;
        let e = &c["expect"];
        let plotlines: Vec<PlotlineDef> = serde_json::from_value(e["plotlines"].clone()).unwrap();
        assert_eq!(info.plotlines, plotlines, "{name}: plotlines");
        assert_eq!(info.logline.as_deref(), e["logline"].as_str(), "{name}");
        assert_eq!(info.synopsis.as_deref(), e["synopsis"].as_str(), "{name}");
        let plot: PlotConfig = serde_json::from_value(e["plot"].clone()).unwrap();
        assert_eq!(info.plot, plot, "{name}: plot");
        let beat: Option<FieldDef> = serde_json::from_value(e["beat_field"].clone()).unwrap();
        let got = info.fields.iter().find(|f| f.key == "beat").cloned();
        assert_eq!(got, beat, "{name}: beat field");
        if beat.is_some() {
            assert_eq!(
                info.fields.last().unwrap().key,
                "beat",
                "{name}: beat is last"
            );
        }
        if let Some(keys) = e.get("field_keys") {
            let got: Vec<&str> = info.fields.iter().map(|f| f.key.as_str()).collect();
            assert_eq!(json!(got), *keys, "{name}: field order");
        }
    }
}

#[test]
fn contract_plotlines_set() {
    for c in cases("plotlines_set") {
        let name = c["name"].as_str().unwrap();
        let before = c["before"].as_str().unwrap();
        let (_t, root, mut p) = project(before, &[]);
        let input: Vec<PlotlineDef> = serde_json::from_value(c["input"].clone()).unwrap();
        match c.get("error") {
            Some(kind) => {
                let e = p.plotlines_set(&input).unwrap_err();
                assert_eq!(kind_of(e), kind.as_str().unwrap(), "{name}");
                assert_eq!(yaml_of(&root), before, "{name}: nothing written");
            }
            None => {
                let info = p.plotlines_set(&input).unwrap();
                assert_eq!(yaml_of(&root), c["after"].as_str().unwrap(), "{name}");
                assert_eq!(info.plotlines, input, "{name}: returned info");
                assert_eq!(
                    open(&root).snapshot().unwrap().project.plotlines,
                    input,
                    "{name}: reads back"
                );
            }
        }
    }
}

#[test]
fn contract_plot_set() {
    for c in cases("plot_set") {
        let name = c["name"].as_str().unwrap();
        let before = c["before"].as_str().unwrap();
        let folders: Vec<&str> = c["folders"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_str().unwrap())
            .collect();
        let (_t, root, mut p) = project(before, &folders);
        let input: PlotConfig = serde_json::from_value(c["input"].clone()).unwrap();
        match c.get("error") {
            Some(kind) => {
                let e = p.plot_set(&input).unwrap_err();
                assert_eq!(kind_of(e), kind.as_str().unwrap(), "{name}");
                assert_eq!(yaml_of(&root), before, "{name}: nothing written");
            }
            None => {
                let info = p.plot_set(&input).unwrap();
                let got = yaml_of(&root);
                let new = match_new(&got, c["after"].as_str().unwrap(), name);
                let distinct: HashSet<&String> = new.iter().collect();
                assert_eq!(distinct.len(), new.len(), "{name}: new ids are distinct");
                for id in &new {
                    assert!(ids::is_id(id), "{name}: {id} is a Kalem id");
                }
                assert_eq!(
                    open(&root).snapshot().unwrap().project.plot,
                    info.plot,
                    "{name}"
                );
                if let Some(s) = &info.plot.structure
                    && s.template != "custom"
                {
                    assert_eq!(
                        got.contains("beats:"),
                        info.plot.custom_beats.is_some(),
                        "{name}: built-in beats written"
                    );
                    assert!(s.beats.iter().all(|b| b.name.is_none()));
                }
            }
        }
    }
}

#[test]
fn contract_fields_set() {
    for c in cases("fields_set") {
        let name = c["name"].as_str().unwrap();
        let (_t, root, mut p) = project(c["before"].as_str().unwrap(), &[]);
        let info = p.snapshot().unwrap().project;
        let input: Vec<FieldDef> = c["input_keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| {
                let k = k.as_str().unwrap();
                info.fields
                    .iter()
                    .find(|f| f.key == k)
                    .cloned()
                    .unwrap_or(FieldDef {
                        key: k.into(),
                        name: None,
                        field_type: FieldType::Text,
                        options: Vec::new(),
                        reserved: false,
                    })
            })
            .collect();
        let back = p.fields_set(&input).unwrap();
        assert_eq!(yaml_of(&root), c["after"].as_str().unwrap(), "{name}");
        let keys: Vec<&str> = back.fields.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(keys.last(), Some(&"beat"), "{name}: still derived");
    }
}

#[test]
fn contract_node_create_meta() {
    for c in cases("node_create_meta") {
        let name = c["name"].as_str().unwrap();
        let (_t, root) = copy_fixture("en-id");
        let fs = Arc::new(RecordingFs::default());
        let mut p = open_with(fs.clone(), &root);
        let kind: NodeKind = serde_json::from_value(c["kind"].clone()).unwrap();
        let meta: Option<MetaPatch> = serde_json::from_value(c["meta"].clone()).unwrap();
        let title = c["title"].as_str().unwrap();
        let before = project_files(&root);
        fs.renamed_to.lock().unwrap().clear();
        let res = p.node_create_meta("c2m9v4pa", kind, title, None, None, meta.as_ref());
        if let Some(kind) = c.get("error") {
            assert_eq!(kind_of(res.unwrap_err()), kind.as_str().unwrap(), "{name}");
            assert_eq!(project_files(&root), before, "{name}: nothing created");
            continue;
        }
        let created = res.unwrap();
        let node = by_id(&created.tree, &created.id);
        let file = match kind {
            NodeKind::Doc => node.path.clone(),
            NodeKind::Folder => format!("{}/_folder.yaml", node.path),
        };
        let want = c["file"].as_str().unwrap().replace("<new>", &created.id);
        let got = std::fs::read_to_string(root.join(&file)).unwrap();
        assert_eq!(got, want, "{name}");
        let writes: Vec<String> = fs
            .renamed_to
            .lock()
            .unwrap()
            .iter()
            .map(|p| {
                p.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(
            writes,
            [file.as_str(), "manuscript/kedatangan/_folder.yaml"],
            "{name}"
        );
        if let Some(m) = &meta
            && let Some(Some(s)) = &m.status
        {
            assert_eq!(node.status.as_deref(), Some(s.as_str()), "{name}");
        }
    }
}

#[test]
fn a_template_comes_first_and_the_patch_wins() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "templates/Scene.md",
        "---\ntitle: Scene\nstatus: draft\nkeywords: [night]\nmeta:\n  pov: Mara\n---\nBody.\n",
    );
    let mut p = open(&root);
    let meta: MetaPatch =
        serde_json::from_value(json!({ "status": "idea", "meta": { "plotlines": ["main"] } }))
            .unwrap();
    let c = p
        .node_create_meta(
            "c2m9v4pa",
            NodeKind::Doc,
            "Stub",
            None,
            Some("templates/Scene.md"),
            Some(&meta),
        )
        .unwrap();
    let path = by_id(&c.tree, &c.id).path.clone();
    assert_eq!(
        std::fs::read_to_string(root.join(path)).unwrap(),
        format!(
            "---\nid: {}\ntitle: Stub\nstatus: idea\nkeywords: [night]\nmeta:\n  plotlines: [main]\n  pov: Mara\n---\nBody.\n",
            c.id
        )
    );
}

#[test]
fn invalid_patches_create_nothing() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let before = project_files(&root);
    for bad in [
        json!({ "target": 0 }),
        json!({ "keywords": ["a", " "] }),
        json!({ "status": "  " }),
        json!({ "meta": { "": 1 } }),
    ] {
        let meta: MetaPatch = serde_json::from_value(bad.clone()).unwrap();
        let e = p
            .node_create_meta("c2m9v4pa", NodeKind::Doc, "X", None, None, Some(&meta))
            .unwrap_err();
        assert_eq!(kind_of(e), "invalid", "{bad}");
    }
    assert_eq!(project_files(&root), before);
}

#[test]
fn choose_then_clear_and_add_then_remove_give_the_bytes_back() {
    let before = "format: 1 # v\nid: p3x8c1qe\ntitle: X\nstatuses: [todo, draft]\nfields:\n  mood: { type: text }\ncompile:\n  md: { scope: manuscript }\n";
    let (_t, root, mut p) = project(before, &[]);
    let stc = PlotConfig {
        structure: Some(PlotStructure {
            template: "save-the-cat".into(),
            beats: Vec::new(),
        }),
        columns: Vec::new(),
        custom_beats: None,
    };
    p.plot_set(&stc).unwrap();
    assert!(yaml_of(&root).contains("plot:\n  structure: save-the-cat\ncompile:"));
    p.plot_set(&PlotConfig::default()).unwrap();
    assert_eq!(yaml_of(&root), before);

    let main = PlotlineDef {
        id: "main".into(),
        name: Some("Main plot".into()),
        color: None,
    };
    p.plotlines_set(std::slice::from_ref(&main)).unwrap();
    assert!(yaml_of(&root).contains(
        "statuses: [todo, draft]\nplotlines:\n  - { id: main, name: Main plot }\nfields:"
    ));
    p.plotlines_set(&[]).unwrap();
    assert_eq!(yaml_of(&root), before);
}

#[test]
fn names_are_quoted_as_yaml_needs() {
    let (_t, root, mut p) = project("format: 1\nid: p3x8c1qe\ntitle: X\n", &[]);
    let list = [
        PlotlineDef {
            id: "kai-letters".into(),
            name: Some("Kai's letters".into()),
            color: None,
        },
        PlotlineDef {
            id: "b".into(),
            name: Some("B: the other side".into()),
            color: None,
        },
    ];
    p.plotlines_set(&list).unwrap();
    let got = yaml_of(&root);
    assert!(got.ends_with("plotlines:\n  - { id: kai-letters, name: \"Kai's letters\" }\n  - { id: b, name: \"B: the other side\" }\n"), "{got}");
    assert_eq!(open(&root).snapshot().unwrap().project.plotlines, list);
}

#[test]
fn plot_edits_keep_comments_unknown_keys_and_unchanged_lines() {
    let before = "id: p3x8c1qe\nplot: # the grid\n  # which template\n  structure:   three-act   # 3\n  columns:\n    # the first\n    - {id: aaaaaaaa, parent: c2m9v4pa, color: kaki}\n    - { id: bbbbbbbb, title: B, parent: c2m9v4pa }\n  snowflake:\n    step: 2\nlang: en\n";
    let (_t, root, mut p) = project(before, &["c2m9v4pa"]);
    let mut plot = p.snapshot().unwrap().project.plot;
    plot.columns[1].title = Some("Bee".into());
    plot.columns.push(crate::core::model::PlotColumn {
        id: String::new(),
        title: Some("C".into()),
        parent: ROOT.into(),
        after: Some("bbbbbbbb".into()),
    });
    p.plot_set(&plot).unwrap();
    let got = yaml_of(&root);
    match_new(
        &got,
        "id: p3x8c1qe\nplot: # the grid\n  # which template\n  structure:   three-act   # 3\n  columns:\n    # the first\n    - {id: aaaaaaaa, parent: c2m9v4pa, color: kaki}\n    - { id: bbbbbbbb, title: Bee, parent: c2m9v4pa }\n    - { id: <new>, title: C, parent: r00tr00t, after: bbbbbbbb }\n  snowflake:\n    step: 2\nlang: en\n",
        "kept",
    );
    plot.columns.remove(1);
    plot.columns[0].title = Some("A".into());
    plot.structure = None;
    let after = p.snapshot().unwrap().project.plot;
    plot.columns[1].id = after.columns[2].id.clone();
    p.plot_set(&plot).unwrap();
    let got = yaml_of(&root);
    assert!(
        got.starts_with("id: p3x8c1qe\nplot: # the grid\n  columns:\n    # the first\n    - { id: aaaaaaaa, title: A, parent: c2m9v4pa, color: kaki }\n    - { id: "),
        "{got}"
    );
    assert!(
        got.ends_with("  snowflake:\n    step: 2\n  # which template\nlang: en\n"),
        "{got}"
    );
}

#[test]
fn crlf_plot_stays_crlf() {
    let before = "format: 1\r\nid: p3x8c1qe\r\ntitle: X\r\nfields:\r\n  mood: { type: text }\r\n";
    let (_t, root, mut p) = project(before, &[]);
    let plot: PlotConfig = serde_json::from_value(json!({
        "structure": { "template": "custom", "beats": [
            { "id": "a", "name": "A", "at": 0.5, "end": null },
            { "id": "b", "name": "B", "at": 50, "end": 100 }
        ]},
        "columns": []
    }))
    .unwrap();
    p.plot_set(&plot).unwrap();
    assert_eq!(
        yaml_of(&root),
        "format: 1\r\nid: p3x8c1qe\r\ntitle: X\r\nfields:\r\n  mood: { type: text }\r\nplot:\r\n  structure: custom\r\n  beats:\r\n    - { id: a, name: A, at: 0.5 }\r\n    - { id: b, name: B, at: 50, end: 100 }\r\n"
    );
    assert_eq!(open(&root).snapshot().unwrap().project.plot, plot);
}

#[test]
fn a_column_in_the_trash_or_codex_is_not_a_manuscript_folder() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.node_trash("d4p7rt2e").unwrap();
    let col = |parent: &str| PlotConfig {
        structure: None,
        columns: vec![crate::core::model::PlotColumn {
            id: String::new(),
            title: None,
            parent: parent.into(),
            after: None,
        }],
        custom_beats: None,
    };
    for bad in ["d4p7rt2e", "k7f3q2xd", "nope"] {
        assert_eq!(
            kind_of(p.plot_set(&col(bad)).unwrap_err()),
            "invalid",
            "{bad}"
        );
    }
    p.plot_set(&col("mnscrpt1")).unwrap();
    p.plot_set(&col("c2m9v4pa")).unwrap();
}

#[test]
fn placeholders_outlive_their_folder_going_to_the_trash() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let col = |id: &str, after: Option<&str>| crate::core::model::PlotColumn {
        id: id.into(),
        title: Some(format!("C {id}")),
        parent: "d4p7rt2e".into(),
        after: after.map(Into::into),
    };
    let mut plot = PlotConfig {
        structure: None,
        columns: vec![col("", None)],
        custom_beats: None,
    };
    let first = p.plot_set(&plot).unwrap().plot.columns[0].id.clone();
    plot.columns = vec![col(&first, None), col("", Some(&first))];
    let info = p.plot_set(&plot).unwrap();
    p.node_trash("d4p7rt2e").unwrap();
    let mut echo = info.plot.clone();
    echo.structure = Some(PlotStructure {
        template: "save-the-cat".into(),
        beats: Vec::new(),
    });
    p.plot_set(&echo).unwrap();
    echo.columns[1].title = Some("Renamed".into());
    p.plot_set(&echo).unwrap();
    let second = echo.columns[1].id.clone();
    echo.columns.remove(0);
    echo.columns[0].after = None;
    let info = p.plot_set(&echo).unwrap();
    assert_eq!(info.plot.columns.len(), 1);
    assert_eq!(info.plot.columns[0].id, second);
    let mut bad = info.plot.clone();
    bad.columns.push(col("", None));
    assert_eq!(kind_of(p.plot_set(&bad).unwrap_err()), "invalid");
    let mut moved = info.plot.clone();
    moved.columns[0].parent = "k7f3q2xd".into();
    assert_eq!(kind_of(p.plot_set(&moved).unwrap_err()), "invalid");
}

#[test]
fn custom_beats_survive_a_switch_to_another_template_and_back() {
    let before = "format: 1\nid: p3x8c1qe\ntitle: X\n";
    let (_t, root, mut p) = project(before, &[]);
    let custom: PlotConfig = serde_json::from_value(json!({
        "structure": { "template": "custom", "beats": [
            { "id": "hook", "name": "Hook", "at": 0, "end": null },
            { "id": "twist", "name": "The twist", "at": 62.5, "end": 70 }
        ]},
        "columns": []
    }))
    .unwrap();
    p.plot_set(&custom).unwrap();
    let written = yaml_of(&root);
    for template in [Some("save-the-cat"), None, Some("three-act")] {
        let mut other = p.snapshot().unwrap().project.plot;
        other.structure = template.map(|t| PlotStructure {
            template: t.into(),
            beats: Vec::new(),
        });
        let info = p.plot_set(&other).unwrap();
        assert_eq!(
            info.plot.custom_beats.as_deref(),
            Some(custom.structure.as_ref().unwrap().beats.as_slice()),
            "{template:?}"
        );
        assert!(
            yaml_of(&root).contains("    - { id: twist, name: The twist, at: 62.5, end: 70 }\n")
        );
    }
    let kept = p.snapshot().unwrap().project.plot.custom_beats.unwrap();
    let back = PlotConfig {
        structure: Some(PlotStructure {
            template: "custom".into(),
            beats: kept,
        }),
        columns: Vec::new(),
        custom_beats: None,
    };
    let info = p.plot_set(&back).unwrap();
    assert_eq!(info.plot.custom_beats, None);
    assert_eq!(yaml_of(&root), written);
}

#[test]
fn a_new_project_has_no_plot_and_its_kalem_yaml_is_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("baru");
    let p = Project::create(&root, "Baru").unwrap();
    let info = p.snapshot().unwrap().project;
    assert_eq!(
        (info.logline, info.synopsis, info.plot),
        (None, None, PlotConfig::default())
    );
    assert!(info.fields.iter().all(|f| f.key != "beat"));
    assert!(!yaml_of(&root).contains("plot"));
}

#[test]
fn without_a_structure_a_beat_field_is_ordinary() {
    let yaml = "id: p3x8c1qe\nfields:\n  beat: { type: text, name: My beat }\n";
    let (_t, root, mut p) = project(yaml, &[]);
    let info = p.snapshot().unwrap().project;
    let beat = info.fields.iter().find(|f| f.key == "beat").unwrap();
    assert_eq!(
        (beat.field_type, beat.name.as_deref(), beat.reserved),
        (FieldType::Text, Some("My beat"), false)
    );
    assert_eq!(info.fields[0].key, "beat");
    let stc = PlotConfig {
        structure: Some(PlotStructure {
            template: "seven-point".into(),
            beats: Vec::new(),
        }),
        columns: Vec::new(),
        custom_beats: None,
    };
    let info = p.plot_set(&stc).unwrap();
    let mut fields = info.fields.clone();
    fields.push(FieldDef {
        key: "mood".into(),
        name: None,
        field_type: FieldType::Text,
        options: Vec::new(),
        reserved: false,
    });
    p.fields_set(&fields).unwrap();
    let got = yaml_of(&root);
    assert!(
        got.starts_with("id: p3x8c1qe\nfields:\n  beat: { type: text, name: My beat }\n  pov: { type: codex-ref }\n"),
        "{got}"
    );
    assert!(got.contains("  mood: { type: text }\nplot:"), "{got}");
}

#[test]
fn collections_filter_by_beat() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let set = |p: &mut Project, id: &str, beat: &str| {
        let patch: MetaPatch = serde_json::from_value(json!({ "meta": { "beat": beat } })).unwrap();
        p.doc_set_meta(id, &patch).unwrap();
    };
    set(&mut p, "r8w1n0te", "midpoint");
    set(&mut p, "k7f3q2xd", " Midpoint ");
    set(&mut p, "h8n2v5qa", "catalyst");
    let q = SmartQuery {
        filters: [("meta.beat".to_string(), vec!["midpoint".to_string()])].into(),
        ..Default::default()
    };
    assert_eq!(p.collection_preview(&q).unwrap(), ["k7f3q2xd", "r8w1n0te"]);
    drop(root);
}

#[test]
fn plot_writes_are_self_writes_and_external_edits_reload() {
    let (_t, root, mut p) = project("format: 1\nid: p3x8c1qe\ntitle: X\n", &["c2m9v4pa"]);
    let path = root.join("kalem.yaml");
    p.plotlines_set(&[PlotlineDef {
        id: "main".into(),
        name: None,
        color: None,
    }])
    .unwrap();
    assert_eq!(p.handle_fs_events(std::slice::from_ref(&path)), []);
    let stc: PlotConfig = serde_json::from_value(
        json!({ "structure": { "template": "three-act", "beats": [] }, "columns": [] }),
    )
    .unwrap();
    p.plot_set(&stc).unwrap();
    assert_eq!(p.handle_fs_events(std::slice::from_ref(&path)), []);

    std::fs::write(
        &path,
        "format: 1\nid: p3x8c1qe\ntitle: X\nlogline: A ferry.\nplotlines: [main, harbour]\nplot:\n  structure: seven-point\n  columns:\n    - { id: q3m8x2ka, parent: c2m9v4pa }\n",
    )
    .unwrap();
    match &p.handle_fs_events(&[path])[..] {
        [CoreEvent::Reloaded(s)] => {
            let info = &s.project;
            assert_eq!(info.logline.as_deref(), Some("A ferry."));
            assert_eq!(info.plotlines.len(), 2);
            let s = info.plot.structure.as_ref().unwrap();
            assert_eq!((s.template.as_str(), s.beats.len()), ("seven-point", 7));
            assert_eq!(info.plot.columns[0].id, "q3m8x2ka");
            assert_eq!(info.fields.last().unwrap().key, "beat");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_bundled_templates_are_valid() {
    let file: Value =
        serde_json::from_slice(include_bytes!("../../../resources/beats.v1.json")).unwrap();
    for t in file["templates"].as_array().unwrap() {
        let id = t["id"].as_str().unwrap();
        let beats = crate::core::project::plot::builtin_beats(id).unwrap();
        assert!(!beats.is_empty(), "{id}");
        let mut seen = HashSet::new();
        for b in beats {
            assert!(
                crate::core::project::plot::is_beat_id(&b.id),
                "{id}: {}",
                b.id
            );
            assert!(seen.insert(&b.id), "{id}: {} twice", b.id);
            assert!((0.0..=100.0).contains(&b.at));
            assert!(b.end.is_none_or(|e| e >= b.at && e <= 100.0));
        }
    }
    assert!(crate::core::project::plot::builtin_beats("custom").is_none());
}

#[test]
fn contract_book_set() {
    use crate::core::model::BookPatch;
    for c in cases("book_set") {
        let name = c["name"].as_str().unwrap();
        let before = c["before"].as_str().unwrap();
        let (_t, root, mut p) = project(before, &[]);
        let patch: BookPatch = serde_json::from_value(c["input"].clone()).unwrap();
        match c.get("error") {
            Some(kind) => {
                let e = p.book_set(&patch).unwrap_err();
                assert_eq!(kind_of(e), kind.as_str().unwrap(), "{name}");
                assert_eq!(yaml_of(&root), before, "{name}: nothing written");
            }
            None => {
                let info = p.book_set(&patch).unwrap();
                assert_eq!(yaml_of(&root), c["after"].as_str().unwrap(), "{name}");
                let e = &c["expect"];
                assert_eq!(info.logline.as_deref(), e["logline"].as_str(), "{name}");
                assert_eq!(info.synopsis.as_deref(), e["synopsis"].as_str(), "{name}");
                let back = open(&root).snapshot().unwrap().project;
                assert_eq!(back.logline.as_deref(), e["logline"].as_str(), "{name}");
                assert_eq!(back.synopsis.as_deref(), e["synopsis"].as_str(), "{name}");
            }
        }
    }
}

#[test]
fn book_set_long_and_round_trip() {
    use crate::core::model::BookPatch;
    let before = "format: 1\nid: p3x8c1qe\ntitle: X\nlang: en\n";
    let (_t, root, mut p) = project(before, &[]);
    let long = "Mara comes home for Obon, and the ferry she waits for never comes. ".repeat(12);
    let long = long.trim().to_string();
    let info = p
        .book_set(&BookPatch {
            logline: Some(Some("A ferry.".into())),
            synopsis: Some(Some(long.clone())),
        })
        .unwrap();
    assert_eq!(info.synopsis.as_deref(), Some(long.as_str()));
    let text = yaml_of(&root);
    assert_eq!(text.lines().count(), 6, "{text}");
    p.book_set(&BookPatch {
        logline: Some(None),
        synopsis: Some(Some("  ".into())),
    })
    .unwrap();
    assert_eq!(yaml_of(&root), before);
}
