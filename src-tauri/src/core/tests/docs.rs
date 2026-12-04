use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde_json::json;

use super::*;
use crate::core::Error;
use crate::core::fs::fault::FaultFs;
use crate::core::model::{MetaPatch, WriteResult};
use crate::core::store::hash;

const STASIUN: &str = "k7f3q2xd";
const STASIUN_PATH: &str = "manuscript/kedatangan/stasiun.md";

fn frontmatter_of(bytes: &[u8]) -> Vec<u8> {
    crate::core::project::frontmatter::split(bytes)
        .prefix
        .to_vec()
}

#[test]
fn reading_every_doc_and_closing_leaves_files_byte_identical() {
    let (_t, root) = copy_fixture("en-id");
    let before = files(&root);
    let mut p = open(&root);
    for id in ["k7f3q2xd", "r8w1n0te", "h8n2v5qa", "e5k1m3wz"] {
        let d = p.doc_read(id).unwrap();
        assert_eq!(
            p.doc_write(id, &d.body, &d.hash).unwrap().written_hash(),
            Some(d.hash)
        );
    }
    p.close().unwrap();
    assert_eq!(files(&root), before);
}

#[test]
fn typing_one_character_changes_one_line_and_not_the_frontmatter() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let before = files(&root);
    let d = p.doc_read(STASIUN).unwrap();
    assert_eq!(d.meta.title, "Stasiun Gambir");
    assert_eq!(d.meta.meta["plotlines"], json!(["main", "kai-letters"]));
    assert!(d.body.starts_with("Hujan mengguyur"));
    assert_eq!(d.hash, hash(d.body.as_bytes()));

    let body = d.body.replacen("Kai.", "Kai!", 1);
    let r = p.doc_write(STASIUN, &body, &d.hash).unwrap();
    assert_eq!(r.written_hash(), Some(hash(body.as_bytes())));
    let after = files(&root);
    assert_eq!(changed(&before, &after), [format!("~{STASIUN_PATH}")]);
    let lines = changed_lines(&before[STASIUN_PATH], &after[STASIUN_PATH]).unwrap();
    assert_eq!(
        lines,
        [(
            "Dia teringat Kai.[^1]".into(),
            "Dia teringat Kai![^1]".into()
        )]
    );
    assert_eq!(
        frontmatter_of(&after[STASIUN_PATH]),
        frontmatter_of(&before[STASIUN_PATH])
    );
    assert_eq!(p.doc_read(STASIUN).unwrap().body, body);
}

#[test]
fn doc_read_and_write_errors() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    assert!(
        matches!(p.doc_read("c2m9v4pa"), Err(Error::Invalid(_))),
        "a folder"
    );
    assert!(matches!(p.doc_read("nnnnnnnn"), Err(Error::NotFound(_))));
    assert!(matches!(
        p.doc_write("c2m9v4pa", "x", "h"),
        Err(Error::Invalid(_))
    ));
    std::fs::remove_file(root.join(STASIUN_PATH)).unwrap();
    assert!(matches!(p.doc_read(STASIUN), Err(Error::NotFound(_))));
    assert!(matches!(
        p.doc_write(STASIUN, "x", "h"),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn three_busy_renames_still_save() {
    let (_t, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let mut p = open_with(fs.clone(), &root);
    let d = p.doc_read(STASIUN).unwrap();
    fs.fail_renames.store(3, Ordering::SeqCst);
    let calls = fs.renames();
    let r = p.doc_write(STASIUN, "Baru.\n", &d.hash).unwrap();
    assert_eq!(r.written_hash(), Some(hash(b"Baru.\n")));
    assert_eq!(fs.renames() - calls, 4);
    let on_disk = std::fs::read(root.join(STASIUN_PATH)).unwrap();
    assert!(on_disk.ends_with(b"---\nBaru.\n"));
    assert!(!root.join(format!("{STASIUN_PATH}.kalem-tmp")).exists());
}

#[test]
fn six_busy_renames_return_busy_then_a_retry_saves() {
    let (_t, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let mut p = open_with(fs.clone(), &root);
    let d = p.doc_read(STASIUN).unwrap();
    let before = std::fs::read(root.join(STASIUN_PATH)).unwrap();
    fs.fail_renames.store(6, Ordering::SeqCst);
    assert_eq!(
        p.doc_write(STASIUN, "Baru.\n", &d.hash).unwrap(),
        WriteResult::Busy
    );
    assert_eq!(
        std::fs::read(root.join(STASIUN_PATH)).unwrap(),
        before,
        "nothing written"
    );
    assert!(!root.join(format!("{STASIUN_PATH}.kalem-tmp")).exists());
    fs.fail_renames.store(0, Ordering::SeqCst);
    assert!(matches!(
        p.doc_write(STASIUN, "Baru.\n", &d.hash).unwrap(),
        WriteResult::Written { .. }
    ));
}

#[test]
fn a_locked_read_returns_busy_then_a_retry_saves() {
    let (_t, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let mut p = open_with(fs.clone(), &root);
    let d = p.doc_read(STASIUN).unwrap();
    let before = std::fs::read(root.join(STASIUN_PATH)).unwrap();
    fs.fail_reads.store(1, Ordering::SeqCst);
    assert_eq!(
        p.doc_write(STASIUN, "Baru.\n", &d.hash).unwrap(),
        WriteResult::Busy
    );
    assert_eq!(std::fs::read(root.join(STASIUN_PATH)).unwrap(), before);
    assert!(matches!(
        p.doc_write(STASIUN, "Baru.\n", &d.hash).unwrap(),
        WriteResult::Written { .. }
    ));
}

#[test]
fn busy_binder_writes_reject_with_kind_busy() {
    let (_t, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let mut p = open_with(fs.clone(), &root);
    fs.fail_renames.store(100, Ordering::SeqCst);
    let err = p.node_move("r8w1n0te", "c2m9v4pa", 0).unwrap_err();
    assert!(matches!(err, Error::Busy(_)), "{err:?}");
    let ipc: crate::core::IpcError = err.into();
    assert_eq!(ipc.kind, crate::core::error::ErrorKind::Busy);
}

#[test]
fn conflict_saves_theirs_and_keep_mine_works() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let d = p.doc_read(STASIUN).unwrap();
    let theirs = String::from_utf8(std::fs::read(root.join(STASIUN_PATH)).unwrap())
        .unwrap()
        .replace("Hujan", "Gerimis");
    std::fs::write(root.join(STASIUN_PATH), &theirs).unwrap();

    let mine = d.body.replace("Hujan", "Badai");
    let r = p.doc_write(STASIUN, &mine, &d.hash).unwrap();
    let WriteResult::Conflict {
        theirs_hash,
        saved_to,
    } = r
    else {
        panic!("{r:?}")
    };
    assert!(
        saved_to.starts_with(".kalem/conflicts/stasiun.k7f3q2xd."),
        "{saved_to}"
    );
    assert_eq!(
        std::fs::read_to_string(root.join(&saved_to)).unwrap(),
        theirs
    );
    assert_eq!(
        std::fs::read_to_string(root.join(STASIUN_PATH)).unwrap(),
        theirs,
        "nothing written"
    );
    let r = p.doc_write(STASIUN, &mine, &theirs_hash).unwrap();
    assert_eq!(r.written_hash(), Some(hash(mine.as_bytes())));
    let disk = std::fs::read_to_string(root.join(STASIUN_PATH)).unwrap();
    assert!(disk.contains("Badai") && !disk.contains("Gerimis"));
}

#[test]
fn set_meta_rewrites_frontmatter_only_and_keeps_the_body_hash() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let d = p.doc_read(STASIUN).unwrap();
    let before = std::fs::read(root.join(STASIUN_PATH)).unwrap();
    let patch: MetaPatch = serde_json::from_value(json!({
        "status": "revised", "keywords": ["malam"], "meta": {"location": null, "mood": "sendu"}
    }))
    .unwrap();
    let meta = p.doc_set_meta(STASIUN, &patch).unwrap();
    assert_eq!(meta.status.as_deref(), Some("revised"));
    assert_eq!(meta.keywords, ["malam"]);
    assert!(!meta.meta.contains_key("location"));
    assert_eq!(meta.meta["mood"], json!("sendu"));
    let after = std::fs::read(root.join(STASIUN_PATH)).unwrap();
    let split = |b: &[u8]| crate::core::project::frontmatter::split(b).body.to_vec();
    assert_eq!(split(&after), split(&before), "body untouched");
    let again = p.doc_read(STASIUN).unwrap();
    assert_eq!(again.hash, d.hash, "metadata writes keep the hash");
    insta::assert_snapshot!(
        "set_meta_frontmatter",
        String::from_utf8(frontmatter_of(&after)).unwrap()
    );

    let same: MetaPatch = serde_json::from_value(json!({"status": "revised"})).unwrap();
    p.doc_set_meta(STASIUN, &same).unwrap();
    assert_eq!(std::fs::read(root.join(STASIUN_PATH)).unwrap(), after);
}

#[test]
fn set_status_and_label_touch_only_their_lines() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let before = files(&root);
    let hash_before = p.doc_read(STASIUN).unwrap().hash;

    let patch: MetaPatch = serde_json::from_value(json!({"status": "done"})).unwrap();
    p.doc_set_meta(STASIUN, &patch).unwrap();
    let after = files(&root);
    assert_eq!(changed(&before, &after), [format!("~{STASIUN_PATH}")]);
    assert_eq!(
        changed_lines(&before[STASIUN_PATH], &after[STASIUN_PATH]).unwrap(),
        [("status: draft".into(), "status: done".into())]
    );

    let patch: MetaPatch = serde_json::from_value(json!({"label": null})).unwrap();
    let meta = p.doc_set_meta(STASIUN, &patch).unwrap();
    assert_eq!(meta.label, None);
    let cleared = files(&root);
    let want = String::from_utf8_lossy(&after[STASIUN_PATH]).replacen("label: scene\n", "", 1);
    assert_eq!(String::from_utf8_lossy(&cleared[STASIUN_PATH]), want);

    let tree = p.binder_tree().unwrap();
    let n = by_title(&tree, "Stasiun Gambir");
    assert_eq!(
        (n.status.as_deref(), n.label.as_deref()),
        (Some("done"), None)
    );
    assert_eq!(p.doc_read(STASIUN).unwrap().hash, hash_before);
}

#[test]
fn folder_label_touches_only_its_line() {
    let (_t, root) = copy_fixture("en-id");
    let path = "manuscript/kedatangan/_folder.yaml";
    let yaml = "# chapter notes\nid: c2m9v4pa\ntitle: \"Bab 1: Kedatangan\" # working title\nlabel: chapter\nstatus: revised\norder:\n  - k7f3q2xd # first\n  - r8w1n0te\n";
    std::fs::write(root.join(path), yaml).unwrap();
    let mut p = open(&root);
    let set = |p: &mut Project, v: serde_json::Value| {
        let patch: MetaPatch = serde_json::from_value(v).unwrap();
        p.doc_set_meta("c2m9v4pa", &patch).unwrap()
    };
    let meta = set(&mut p, json!({"label": "interlude"}));
    assert_eq!(meta.label.as_deref(), Some("interlude"));
    let disk = || std::fs::read_to_string(root.join(path)).unwrap();
    assert_eq!(disk(), yaml.replace("label: chapter", "label: interlude"));
    set(&mut p, json!({"label": null, "status": "done"}));
    assert_eq!(
        disk(),
        yaml.replace("label: chapter\n", "")
            .replace("status: revised", "status: done")
    );
    set(&mut p, json!({"label": "scene"}));
    assert!(
        disk().contains("# working title\nlabel: scene\nstatus: done\n"),
        "{}",
        disk()
    );
}

const META_ID: &str = "mmmmmmmm";
const META_PATH: &str = "manuscript/kedatangan/meta.md";
const META_DOC: &str = "---\nid: mmmmmmmm\ntitle: Meta test # a comment\nstatus: draft\ncustom: kept # unknown key\nmeta:\n  pov: Mara\n  story_date: \"1998-07-14\"\n---\nBody text.\n";

fn meta_project(doc: &str) -> (tempfile::TempDir, PathBuf, Project) {
    let (t, root) = copy_fixture("en-id");
    put(&root, META_PATH, doc);
    let p = open(&root);
    (t, root, p)
}

fn meta_edit(p: &mut Project, root: &Path, patch: serde_json::Value) -> (Vec<String>, Vec<String>) {
    let before = std::fs::read(root.join(META_PATH)).unwrap();
    let hash_before = p.doc_read(META_ID).unwrap().hash;
    let patch: MetaPatch = serde_json::from_value(patch).unwrap();
    p.doc_set_meta(META_ID, &patch).unwrap();
    let after = std::fs::read(root.join(META_PATH)).unwrap();
    assert_eq!(p.doc_read(META_ID).unwrap().hash, hash_before, "body hash");
    line_diff(&before, &after)
}

fn lines(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn synopsis_is_added_replaced_and_cleared_on_its_own_line() {
    let (_t, root, mut p) = meta_project(META_DOC);
    assert_eq!(
        meta_edit(&mut p, &root, json!({"synopsis": "Mara waits."})),
        (lines(&[]), lines(&["synopsis: Mara waits.\n"]))
    );
    assert!(
        std::fs::read_to_string(root.join(META_PATH))
            .unwrap()
            .contains("status: draft\nsynopsis: Mara waits.\ncustom: kept # unknown key\n")
    );
    assert_eq!(
        meta_edit(&mut p, &root, json!({"synopsis": "a: b # c"})),
        (
            lines(&["synopsis: Mara waits.\n"]),
            lines(&["synopsis: \"a: b # c\"\n"])
        )
    );
    assert_eq!(
        p.doc_read(META_ID).unwrap().meta.synopsis.as_deref(),
        Some("a: b # c")
    );
    assert_eq!(
        meta_edit(&mut p, &root, json!({"synopsis": null})),
        (lines(&["synopsis: \"a: b # c\"\n"]), lines(&[]))
    );
    assert_eq!(
        std::fs::read_to_string(root.join(META_PATH)).unwrap(),
        META_DOC
    );
}

#[test]
fn keywords_and_target_are_one_line_each() {
    let (_t, root, mut p) = meta_project(META_DOC);
    assert_eq!(
        meta_edit(&mut p, &root, json!({"keywords": ["night", "rain"]})),
        (lines(&[]), lines(&["keywords: [night, rain]\n"]))
    );
    assert_eq!(
        meta_edit(&mut p, &root, json!({"keywords": ["night"]})),
        (
            lines(&["keywords: [night, rain]\n"]),
            lines(&["keywords: [night]\n"])
        )
    );
    assert_eq!(
        meta_edit(&mut p, &root, json!({"target": 1200})),
        (lines(&[]), lines(&["target: 1200\n"]))
    );
    assert_eq!(
        meta_edit(&mut p, &root, json!({"keywords": []})),
        (lines(&["keywords: [night]\n"]), lines(&[]))
    );
    assert_eq!(
        meta_edit(&mut p, &root, json!({"target": null})),
        (lines(&["target: 1200\n"]), lines(&[]))
    );
    assert_eq!(
        std::fs::read_to_string(root.join(META_PATH)).unwrap(),
        META_DOC
    );
}

#[test]
fn meta_keys_are_one_indented_line_in_key_order() {
    let (_t, root, mut p) = meta_project(META_DOC);
    assert_eq!(
        meta_edit(&mut p, &root, json!({"meta": {"location": "Jakarta"}})),
        (lines(&[]), lines(&["  location: Jakarta\n"]))
    );
    assert_eq!(
        meta_edit(
            &mut p,
            &root,
            json!({"meta": {"plotlines": ["main", "kai-letters"]}})
        ),
        (lines(&[]), lines(&["  plotlines: [main, kai-letters]\n"]))
    );
    assert_eq!(
        meta_edit(&mut p, &root, json!({"meta": {"tension": 3}})),
        (lines(&[]), lines(&["  tension: 3\n"]))
    );
    assert_eq!(
        meta_edit(&mut p, &root, json!({"meta": {"pov": "Kai"}})),
        (lines(&["  pov: Mara\n"]), lines(&["  pov: Kai\n"]))
    );
    assert_eq!(
        meta_edit(&mut p, &root, json!({"meta": {"story_date": "1998-07-15"}})),
        (
            lines(&["  story_date: \"1998-07-14\"\n"]),
            lines(&["  story_date: \"1998-07-15\"\n"])
        )
    );
    assert_eq!(
        std::fs::read_to_string(root.join(META_PATH)).unwrap(),
        "---\nid: mmmmmmmm\ntitle: Meta test # a comment\nstatus: draft\ncustom: kept # unknown key\nmeta:\n  location: Jakarta\n  plotlines: [main, kai-letters]\n  pov: Kai\n  story_date: \"1998-07-15\"\n  tension: 3\n---\nBody text.\n"
    );
    let meta = p.doc_read(META_ID).unwrap().meta.meta;
    assert_eq!(meta["tension"], json!(3));
    assert_eq!(meta["plotlines"], json!(["main", "kai-letters"]));
    meta_edit(
        &mut p,
        &root,
        json!({"meta": {"location": null, "plotlines": null, "pov": null, "tension": null}}),
    );
    assert_eq!(
        meta_edit(&mut p, &root, json!({"meta": {"story_date": null}})),
        (
            lines(&["meta:\n", "  story_date: \"1998-07-15\"\n"]),
            lines(&[])
        )
    );
    assert_eq!(
        std::fs::read_to_string(root.join(META_PATH)).unwrap(),
        "---\nid: mmmmmmmm\ntitle: Meta test # a comment\nstatus: draft\ncustom: kept # unknown key\n---\nBody text.\n"
    );
    assert_eq!(
        meta_edit(&mut p, &root, json!({"meta": {"pov": "Mara"}})),
        (lines(&[]), lines(&["meta:\n", "  pov: Mara\n"]))
    );
    assert!(
        std::fs::read_to_string(root.join(META_PATH))
            .unwrap()
            .contains("status: draft\nmeta:\n  pov: Mara\ncustom: kept # unknown key\n")
    );
}

#[test]
fn crlf_frontmatter_stays_crlf() {
    let doc = META_DOC.replace('\n', "\r\n");
    let (_t, root, mut p) = meta_project(&doc);
    meta_edit(
        &mut p,
        &root,
        json!({"synopsis": "S", "meta": {"tension": 2}}),
    );
    assert_eq!(
        std::fs::read_to_string(root.join(META_PATH)).unwrap(),
        "---\r\nid: mmmmmmmm\r\ntitle: Meta test # a comment\r\nstatus: draft\r\nsynopsis: S\r\ncustom: kept # unknown key\r\nmeta:\r\n  pov: Mara\r\n  story_date: \"1998-07-14\"\r\n  tension: 2\r\n---\r\nBody text.\r\n"
    );
    let text = std::fs::read_to_string(root.join(META_PATH)).unwrap();
    assert!(!text.replace("\r\n", "").contains('\n'), "{text:?}");
}

#[test]
fn a_block_scalar_synopsis_falls_back_to_reserialising() {
    let doc = "---\nid: mmmmmmmm\ntitle: Meta test # a comment\nsynopsis: |\n  Two\n  lines.\n---\nBody text.\n";
    let (_t, root, mut p) = meta_project(doc);
    meta_edit(&mut p, &root, json!({"synopsis": "One line."}));
    assert_eq!(
        std::fs::read_to_string(root.join(META_PATH)).unwrap(),
        "---\nid: mmmmmmmm\ntitle: Meta test\nsynopsis: One line.\n---\nBody text.\n",
        "re-serialised (the comment goes, §4)"
    );
    meta_edit(&mut p, &root, json!({"synopsis": "A\nB"}));
    assert_eq!(
        p.doc_read(META_ID).unwrap().meta.synopsis.as_deref(),
        Some("A\nB")
    );
}

#[test]
fn a_folder_synopsis_is_one_line_of_folder_yaml() {
    let (_t, root) = copy_fixture("en-id");
    let path = root.join("manuscript/kedatangan/_folder.yaml");
    let before = std::fs::read(&path).unwrap();
    let mut p = open(&root);
    let set = |p: &mut Project, v: serde_json::Value| {
        p.doc_set_meta("c2m9v4pa", &serde_json::from_value(v).unwrap())
            .unwrap()
    };
    set(&mut p, json!({"synopsis": "Mara arrives."}));
    let (removed, added) = line_diff(&before, &std::fs::read(&path).unwrap());
    assert_eq!(
        (removed, added),
        (
            lines(&["synopsis: Mara pulang ke Jakarta.\n"]),
            lines(&["synopsis: Mara arrives.\n"])
        )
    );
    set(&mut p, json!({"meta": {"pov": "Mara"}}));
    set(
        &mut p,
        json!({"synopsis": "Mara pulang ke Jakarta.", "meta": {"pov": null}}),
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
    set(&mut p, json!({"synopsis": null}));
    let (removed, added) = line_diff(&before, &std::fs::read(&path).unwrap());
    assert_eq!(
        (removed, added),
        (lines(&["synopsis: Mara pulang ke Jakarta.\n"]), lines(&[]))
    );
}

#[test]
fn rename_and_trash_touch_one_frontmatter_line() {
    let (_t, root, mut p) = meta_project(META_DOC);
    p.node_rename(META_ID, "Renamed").unwrap();
    let text = std::fs::read_to_string(root.join(META_PATH)).unwrap();
    assert_eq!(
        line_diff(META_DOC.as_bytes(), text.as_bytes()),
        (
            lines(&["title: Meta test # a comment\n"]),
            lines(&["title: Renamed\n"])
        )
    );
    p.node_trash(META_ID).unwrap();
    let trashed = std::fs::read_to_string(root.join("trash/meta.md")).unwrap();
    assert_eq!(
        line_diff(text.as_bytes(), trashed.as_bytes()),
        (lines(&[]), lines(&["trashed_from: c2m9v4pa\n"]))
    );
    p.node_restore(META_ID).unwrap();
    assert_eq!(std::fs::read_to_string(root.join(META_PATH)).unwrap(), text);
}
