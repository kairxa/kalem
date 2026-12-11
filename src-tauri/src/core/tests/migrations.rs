use std::path::{Path, PathBuf};

use crate::core::export::{self, compile_to};
use crate::core::fs::StdFs;
use crate::core::model::{CompileConfig, CompileFormat, MetaPatch};
use crate::core::project::Project;

fn migration_dir(tag: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/migrations")
        .join(tag)
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

#[test]
fn beta1_migration_fixture_opens_edits_compiles_and_preserves_unknown_yaml_and_comments() {
    let src = migration_dir("v0.1.0-beta.1");
    assert!(
        src.join("kalem.yaml").is_file(),
        "migration fixture missing"
    );
    assert!(!src.join(".git").exists(), "fixture must not contain .git");
    assert!(
        !src.join(".kalem/local").exists(),
        "fixture must not contain .kalem/local"
    );

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("harbour-fog");
    copy_tree(&src, &root);

    let mut project = Project::open(&root).unwrap();
    let tree = project.binder_tree().unwrap();
    assert_eq!(tree.manuscript.children.len(), 2);

    let ferry = tree
        .manuscript
        .children
        .iter()
        .find(|n| n.title == "Opening Ferry")
        .expect("Opening Ferry doc");
    let vn = tree
        .manuscript
        .children
        .iter()
        .find(|n| n.title == "Station Choice")
        .expect("Station Choice doc");

    let ferry_doc = project.doc_read(&ferry.id).unwrap();
    assert!(ferry_doc.body.contains("{++the lantern++}"));
    assert!(
        ferry_doc
            .body
            .contains("[^1]: The east jetty was closed in autumn.")
    );

    let vn_doc = project.doc_read(&vn.id).unwrap();
    assert!(vn_doc.body.contains("midnight ferry"));

    let codex = project.codex_list().unwrap();
    assert_eq!(codex.len(), 1);
    assert_eq!(codex[0].title, "Mira");

    let mut cfg = project.compile_config().unwrap();
    cfg.author = Some("A. Updated Writer".into());
    project
        .compile_config_set(&CompileConfig {
            author: cfg.author,
            last: Some(CompileFormat::Html),
            presets: cfg.presets,
        })
        .unwrap();

    let kalem_yaml = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    assert!(
        kalem_yaml.contains("# User custom metadata preserved across versions"),
        "kalem.yaml comment lost:\n{kalem_yaml}"
    );
    assert!(
        kalem_yaml.contains("x_legacy_series: Harbour Trilogy"),
        "kalem.yaml unknown key lost:\n{kalem_yaml}"
    );
    assert!(
        kalem_yaml.contains("x_editorial_flag: keep-me"),
        "kalem.yaml unknown key lost:\n{kalem_yaml}"
    );

    let patch = MetaPatch {
        status: Some(Some("revised".into())),
        ..Default::default()
    };
    project.doc_set_meta(&ferry.id, &patch).unwrap();

    let ferry_raw = std::fs::read_to_string(root.join(&ferry.path)).unwrap();
    assert!(
        ferry_raw.contains("# Keep user frontmatter comment"),
        "frontmatter comment lost:\n{ferry_raw}"
    );
    assert!(
        ferry_raw.contains("x_scene_mood: misty"),
        "frontmatter unknown key lost:\n{ferry_raw}"
    );

    let preset = export::default_preset(CompileFormat::Html);
    let input = project.compile_input(&preset).unwrap();
    let out_dir = tempfile::tempdir().unwrap();
    let html_path = out_dir.path().join("harbour-fog.html");
    let compiled = compile_to(
        &input,
        &preset,
        &html_path,
        &StdFs,
        export::pdf::bundled_fonts(),
        1,
        &mut |_| {},
    )
    .unwrap();
    assert!(compiled.bytes > 0);
    let html = std::fs::read_to_string(&html_path).unwrap();
    assert!(html.contains("The ferry docked late in the rain."));
    assert!(html.contains("east jetty"));

    let edited_body = format!("{}\nA quiet gull circled overhead.\n", ferry_doc.body);
    let latest = project.doc_read(&ferry.id).unwrap();
    project
        .doc_write(&ferry.id, &edited_body, &latest.hash)
        .unwrap();

    drop(project);
    let reopened = Project::open(&root).unwrap();
    let final_doc = reopened.doc_read(&ferry.id).unwrap();
    assert!(final_doc.body.contains("A quiet gull circled overhead."));
}
