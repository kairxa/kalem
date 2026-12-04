use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use serde_json::Value;

use super::*;
use crate::core::fs::StdFs;
use crate::core::fs::fault::FaultFs;
use crate::core::import::{self, report};
use crate::core::model::{
    BinderNode, ImportIssueKind, ImportKind, ImportReport, ImportStage, NodeKind,
};

fn contract() -> Value {
    serde_json::from_str(&std::fs::read_to_string(fixture_dir("contract/import.json")).unwrap())
        .unwrap()
}

fn source(rel: &str) -> (TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let name = Path::new(rel).file_name().unwrap();
    let src = tmp.path().join("src").join(name);
    copy_dir(&fixture_dir("import").join(rel), &src);
    let stem = Path::new(name)
        .file_stem()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let dest = tmp.path().join("out").join(stem);
    (tmp, src, dest)
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

fn run(
    kind: ImportKind,
    src: &Path,
    dest: &Path,
    lang: &str,
) -> (
    crate::core::Result<ImportReport>,
    Vec<(ImportStage, u32, u32)>,
) {
    let mut events = Vec::new();
    let r = import::import(Arc::new(StdFs), kind, src, dest, lang, &mut |s, d, t| {
        events.push((s, d, t))
    });
    (r, events)
}

fn stamps(root: &Path) -> BTreeMap<String, (Vec<u8>, SystemTime)> {
    files(root)
        .into_iter()
        .map(|(k, v)| {
            let t = std::fs::metadata(root.join(&k))
                .unwrap()
                .modified()
                .unwrap();
            (k, (v, t))
        })
        .collect()
}

fn check_node(p: &Project, n: &BinderNode, want: &Value, at: &str) {
    let at = format!("{at}/{}", n.title);
    if let Some(k) = want.get("kind") {
        let kind = match n.kind {
            NodeKind::Doc => "doc",
            NodeKind::Folder => "folder",
        };
        assert_eq!(kind, k.as_str().unwrap(), "{at}: kind");
    }
    assert_eq!(n.title, want["title"].as_str().unwrap(), "{at}: title");
    for key in ["label", "status"] {
        if let Some(v) = want.get(key) {
            let got = if key == "label" { &n.label } else { &n.status };
            assert_eq!(got.as_deref(), v.as_str(), "{at}: {key}");
        }
    }
    if let Some(v) = want.get("synopsis") {
        assert_eq!(n.synopsis.as_deref(), v.as_str(), "{at}: synopsis");
    }
    if let Some(v) = want.get("keywords") {
        let kw: Vec<&str> = v
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap())
            .collect();
        assert_eq!(n.keywords, kw, "{at}: keywords");
    }
    if let Some(v) = want.get("compile") {
        assert_eq!(n.compile, v.as_bool().unwrap(), "{at}: compile");
    }
    if let Some(v) = want.get("body_contains") {
        let body = p.doc_read(&n.id).unwrap().body;
        for s in v.as_array().unwrap() {
            let s = s.as_str().unwrap();
            assert!(body.contains(s), "{at}: body has {s:?}:\n{body}");
        }
    }
    if let Some(kids) = want.get("children") {
        check_list(p, &n.children, kids, &at);
    }
}

fn check_list(p: &Project, nodes: &[BinderNode], want: &Value, at: &str) {
    let want = want.as_array().unwrap();
    let titles: Vec<&str> = nodes.iter().map(|n| n.title.as_str()).collect();
    assert_eq!(nodes.len(), want.len(), "{at}: children {titles:?}");
    for (n, w) in nodes.iter().zip(want) {
        check_node(p, n, w, at);
    }
}

fn check_outline(dest: &Path, report: &ImportReport, c: &Value) {
    let p = open(dest);
    let snap = p.snapshot().unwrap();
    assert_eq!(snap.project.title, c["title"].as_str().unwrap());
    check_list(&p, &snap.tree.manuscript.children, &c["manuscript"], "");
    check_list(&p, &snap.tree.trash, &c["trash"], "trash");
    for (key, defs) in [
        ("labels", &snap.project.labels),
        ("statuses", &snap.project.statuses),
    ] {
        if let Some(v) = c.get(key) {
            let ids: Vec<&str> = defs.iter().map(|d| d.id.as_str()).collect();
            let want: Vec<&str> = v
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap())
                .collect();
            assert_eq!(ids, want, "{key}");
        }
    }
    let all = files(dest);
    let research: Vec<&str> = all
        .keys()
        .filter(|k| k.starts_with("research/"))
        .map(String::as_str)
        .collect();
    let want: Vec<&str> = c["research_files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert_eq!(research, want, "research files");
    let assets = all.keys().filter(|k| k.starts_with("_assets/")).count();
    assert_eq!(assets as u64, c["assets"].as_u64().unwrap(), "assets");
    let r = &c["report"];
    assert_eq!(
        [
            report.docs,
            report.folders,
            report.images,
            report.trashed,
            report.research_files
        ],
        ["docs", "folders", "images", "trashed", "research_files"]
            .map(|k| r[k].as_u64().unwrap() as u32),
        "report counts"
    );
    let mut kinds: Vec<String> = report
        .issues
        .iter()
        .map(|i| {
            serde_json::to_value(i.kind)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    kinds.sort();
    kinds.dedup();
    let want: Vec<&str> = r["issue_kinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert_eq!(kinds, want, "issue kinds: {:?}", report.issues);
    let mut got: Vec<Value> = report
        .issues
        .iter()
        .map(|i| serde_json::to_value(i).unwrap())
        .collect();
    let mut want: Vec<Value> = r["issues"].as_array().unwrap().clone();
    let key = |v: &Value| v.to_string();
    got.sort_by_key(key);
    want.sort_by_key(key);
    assert_eq!(got, want, "issues");
    assert_eq!(report.saved_to, report::REPORT_PATH);
    assert!(dest.join(report::REPORT_PATH).is_file());
}

fn normalised(dest: &Path, src: &Path) -> BTreeMap<String, String> {
    let p = open(dest);
    let snap = p.snapshot().unwrap();
    let mut ids = vec![snap.project.id.clone()];
    fn walk(n: &BinderNode, out: &mut Vec<String>) {
        out.push(n.id.clone());
        n.children.iter().for_each(|c| walk(c, out));
    }
    walk(&snap.tree.manuscript, &mut ids);
    snap.tree.trash.iter().for_each(|n| walk(n, &mut ids));
    let re = regex::Regex::new(&ids.join("|")).unwrap();
    let mut seen: Vec<String> = Vec::new();
    let mut out = BTreeMap::new();
    for (path, bytes) in project_files(dest) {
        let text = match String::from_utf8(bytes.clone()) {
            Ok(t) if !path.starts_with("_assets/") && !path.starts_with("research/") => t,
            _ => format!(
                "<{} bytes, blake3 {}>",
                bytes.len(),
                &blake3::hash(&bytes).to_hex()[..16]
            ),
        };
        let text = text.replace(&src.to_string_lossy().into_owned(), "<source>");
        let text = re
            .replace_all(&text, |c: &regex::Captures| {
                let id = c[0].to_string();
                let n = match seen.iter().position(|s| *s == id) {
                    Some(i) => i + 1,
                    None => {
                        seen.push(id);
                        seen.len()
                    }
                };
                format!("<id{n}>")
            })
            .into_owned();
        out.insert(path, text);
    }
    out
}

#[test]
fn both_scrivener_flavours_match_the_outline_and_each_other() {
    let c = contract();
    let mut maps = Vec::new();
    for rel in c["scrivener"]["sources"].as_array().unwrap() {
        let rel = rel.as_str().unwrap().trim_start_matches("import/");
        let (_t, src, dest) = source(rel);
        let before = stamps(&src);
        let (r, _) = run(ImportKind::Scrivener, &src, &dest, "en");
        let report = r.unwrap_or_else(|e| panic!("{rel}: {e}"));
        check_outline(&dest, &report, &c["scrivener"]);
        assert_eq!(stamps(&src), before, "{rel}: the source is untouched");
        maps.push((rel.to_string(), normalised(&dest, &src)));
    }
    let (a, b) = (&maps[0], &maps[1]);
    for (k, v) in &a.1 {
        assert_eq!(
            Some(v),
            b.1.get(k),
            "{k} differs between {} and {}",
            a.0,
            b.0
        );
    }
    assert_eq!(a.1.len(), b.1.len(), "{:?}", b.1.keys().collect::<Vec<_>>());
    let shown: String =
        a.1.iter()
            .map(|(k, v)| format!("==== {k}\n{v}\n"))
            .collect();
    insta::assert_snapshot!("import_scrivener", shown);
}

#[test]
fn scrivener_details() {
    let (_t, src, dest) = source("scriv-win/Bintang.scriv");
    let (r, _) = run(ImportKind::Scrivener, &src, &dest, "en");
    let report = r.unwrap();
    let p = open(&dest);
    let tree = p.binder_tree().unwrap();
    let platform = p.doc_read(&by_title(&tree, "Platform").id).unwrap().body;
    assert!(
        platform.ends_with("{>>Notes: Check the 1998 timetable.\nAsk about the night ferry.<<}\n"),
        "{platform}"
    );
    assert!(platform.starts_with("# Platform Nine\n\nMara waited for the **last train**"));
    assert!(platform.contains("[^1]: The clock had stopped at nine."));
    assert!(platform.contains("{==old pier==}{>>Was it the old pier or the new one?<<}"));
    let old = &tree.trash[0];
    assert_eq!(
        old.trashed_from.as_deref(),
        Some(tree.manuscript.id.as_str())
    );
    let unsupported: Vec<(&str, Option<&str>)> = report
        .issues
        .iter()
        .filter(|i| i.kind == ImportIssueKind::Unsupported)
        .map(|i| (i.item.as_str(), i.detail.as_deref()))
        .collect();
    assert_eq!(unsupported, [("custom_metadata", None)]);
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.kind == ImportIssueKind::TextWithChildren && i.item == "Pelabuhan")
    );
    let yaml = std::fs::read_to_string(dest.join("kalem.yaml")).unwrap();
    assert!(
        yaml.contains("flashback") && yaml.contains("Flashback"),
        "{yaml}"
    );
    assert!(!yaml.contains("idea"), "unused labels aren't imported");
}

#[test]
fn a_scrivener_2_project_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("Old.scriv");
    put(&src, "Files/Docs/1.rtf", "{\\rtf1 x}");
    put(&src, "project.scrivx", "<ScrivenerProject/>");
    let (r, _) = run(ImportKind::Scrivener, &src, &tmp.path().join("new"), "en");
    let e = r.unwrap_err();
    let msg = e.to_string();
    assert_eq!(kind_of(e), "invalid");
    assert!(msg.contains("Scrivener 2"), "{msg}");
    assert!(msg.ends_with(import::scrivener::SCRIVENER_2), "{msg}");
    assert!(!tmp.path().join("new").exists());
}

#[test]
fn refusal_messages_match_the_contract() {
    let c = contract();
    let want: Vec<(String, String)> = c["refusals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["code"].as_str().unwrap().to_string(),
                r["message"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let got: Vec<(String, String)> = import::REFUSALS
        .iter()
        .map(|(c, m)| (c.to_string(), m.to_string()))
        .collect();
    assert_eq!(got, want);
    let tmp = tempfile::tempdir().unwrap();
    let message = |kind, src: &Path, dest: &Path| match run(kind, src, dest, "en").0.unwrap_err() {
        crate::core::Error::Invalid(m) => m,
        e => panic!("{e:?}"),
    };
    let text = |code: &str| import::REFUSALS.iter().find(|(c, _)| *c == code).unwrap().1;
    let file = tmp.path().join("a.md");
    std::fs::write(&file, "x").unwrap();
    let out = tmp.path().join("out");
    assert_eq!(
        message(ImportKind::Markdown, &file, &out),
        text("not_folder")
    );
    assert_eq!(
        message(ImportKind::Scrivener, &file, &out),
        text("not_scrivener")
    );
    assert_eq!(
        message(ImportKind::Markdown, Path::new("rel"), &out),
        text("not_absolute")
    );
    let vault = tmp.path().join("Vault");
    std::fs::create_dir_all(&vault).unwrap();
    assert_eq!(
        message(ImportKind::Markdown, &vault, &vault.join("inside")),
        text("nested")
    );
    assert_eq!(
        message(ImportKind::Scrivener, &vault, &out),
        text("no_scrivx")
    );
}

#[test]
fn the_markdown_folder_matches_the_outline() {
    let c = contract();
    let rel = c["markdown"]["sources"][0]
        .as_str()
        .unwrap()
        .trim_start_matches("import/");
    let (_t, src, dest) = source(rel);
    let before = stamps(&src);
    let (r, _) = run(ImportKind::Markdown, &src, &dest, "id");
    let report = r.unwrap();
    check_outline(&dest, &report, &c["markdown"]);
    assert_eq!(stamps(&src), before, "the source is untouched");
    let p = open(&dest);
    let tree = p.binder_tree().unwrap();
    let malam = by_title(&tree, "Malam");
    let file = std::fs::read_to_string(dest.join(&malam.path)).unwrap();
    assert!(
        file.contains("aliases:") && file.contains("Malam hari"),
        "{file}"
    );
    assert!(!file.contains('\r'));
    let issue = |kind: ImportIssueKind| {
        report
            .issues
            .iter()
            .find(|i| i.kind == kind)
            .unwrap_or_else(|| panic!("{kind:?}: {:?}", report.issues))
    };
    assert_eq!(issue(ImportIssueKind::Encoding).item, "03 Epilogue.md");
    assert_eq!(issue(ImportIssueKind::Skipped).item, "notes.txt");
    assert_eq!(
        issue(ImportIssueKind::WikiLinks).detail.as_deref(),
        Some("1")
    );
    assert!(
        !report
            .issues
            .iter()
            .any(|i| i.item.contains(".obsidian") || i.item.contains("rain.png")),
        "{:?}",
        report.issues
    );
    let saved = std::fs::read_to_string(dest.join(report::REPORT_PATH)).unwrap();
    assert!(saved.starts_with("# Laporan impor\n"), "{saved}");
    let snapshot: String = normalised(&dest, &src)
        .iter()
        .map(|(k, v)| format!("==== {k}\n{v}\n"))
        .collect();
    insta::assert_snapshot!("import_markdown", snapshot);
}

#[test]
fn markdown_odds_and_ends() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("Vault");
    put(
        &src,
        "a.md",
        "---\ntitle: [unclosed\n---\nText ![gone](nope.png) and ![web](https://x.org/a.png)\n",
    );
    put(&src, "b.markdown", "plain");
    put(&src, "only images/pic.txt", "x");
    std::fs::write(src.join("utf16.md"), b"\xFF\xFEh\x00i\x00").unwrap();
    std::fs::File::create(src.join("big.md"))
        .unwrap()
        .set_len(import::markdown::MAX_MD + 1)
        .unwrap();
    put(&src, ".trash/x.md", "hidden");
    let dest = tmp.path().join("New");
    let (r, _) = run(ImportKind::Markdown, &src, &dest, "en");
    let report = r.unwrap();
    let kinds: Vec<ImportIssueKind> = report.issues.iter().map(|i| i.kind).collect();
    for k in [
        ImportIssueKind::Malformed,
        ImportIssueKind::ImageMissing,
        ImportIssueKind::Encoding,
        ImportIssueKind::TooLarge,
        ImportIssueKind::Skipped,
    ] {
        assert!(kinds.contains(&k), "{k:?}: {:?}", report.issues);
    }
    let p = open(&dest);
    let tree = p.binder_tree().unwrap();
    let titles: Vec<&str> = tree
        .manuscript
        .children
        .iter()
        .map(|n| n.title.as_str())
        .collect();
    assert_eq!(
        titles,
        ["a", "b", "utf16"],
        "no folder without Markdown, no hidden file"
    );
    let a = p.doc_read(&tree.manuscript.children[0].id).unwrap().body;
    assert!(
        a.starts_with("---\ntitle: [unclosed\n---\n"),
        "kept as text: {a}"
    );
    assert!(a.contains("![gone](nope.png)") && a.contains("![web](https://x.org/a.png)"));
}

#[test]
fn private_use_glyphs_in_a_note_stay_and_its_image_still_comes_across() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("Vault");
    let text =
        "Ikon \u{e000} dan \u{e001} di sini.\n\nSebelum peta \u{e000}.\n\n![[map.png|Peta kota]]\n";
    put(&src, "Catatan.md", text);
    std::fs::write(src.join("map.png"), super::assets::png(12, 8)).unwrap();
    let dest = tmp.path().join("New");
    run(ImportKind::Markdown, &src, &dest, "en").0.unwrap();
    let p = open(&dest);
    let tree = p.binder_tree().unwrap();
    let body = p.doc_read(&tree.manuscript.children[0].id).unwrap().body;
    assert!(
        body.starts_with("Ikon \u{e000} dan \u{e001} di sini.\n\nSebelum peta \u{e000}.\n\n![Peta kota](../_assets/map-"),
        "{body:?}"
    );
    assert!(body.trim_end().ends_with(".png)"), "{body:?}");
}

#[test]
fn dest_and_source_rules() {
    let (tmp, src, dest) = source("md-folder/Hujan");
    let kind_of_run = |src: &Path, dest: &Path| {
        kind_of(run(ImportKind::Markdown, src, dest, "en").0.unwrap_err())
    };
    assert_eq!(kind_of_run(Path::new("rel/src"), &dest), "invalid");
    assert_eq!(kind_of_run(&src, Path::new("rel/dest")), "invalid");
    assert_eq!(kind_of_run(&tmp.path().join("nope"), &dest), "not_found");
    assert_eq!(kind_of_run(&src, &src.join("inside")), "invalid");
    assert_eq!(kind_of_run(&src, &src.join("a/../b")), "invalid");
    assert_eq!(
        kind_of_run(&src, src.parent().unwrap()),
        "invalid",
        "containing the source"
    );
    let full = tmp.path().join("full");
    put(&full, "x.txt", "x");
    assert_eq!(kind_of_run(&src, &full), "already_exists");
    let file = tmp.path().join("file.md");
    std::fs::write(&file, "x").unwrap();
    assert_eq!(kind_of_run(&file, &dest), "invalid", "not a folder");
    assert_eq!(
        kind_of(run(ImportKind::Scrivener, &src, &dest, "en").0.unwrap_err()),
        "invalid",
        "a folder with no .scrivx"
    );
    let empty = tmp.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let (r, _) = run(ImportKind::Markdown, &src, &empty, "en");
    r.unwrap();
    assert!(empty.join("kalem.yaml").is_file());
}

#[test]
fn a_failed_build_removes_what_it_made() {
    for (rel, kind) in [
        ("scriv-mac/Bintang.scriv", ImportKind::Scrivener),
        ("md-folder/Hujan", ImportKind::Markdown),
    ] {
        for n in [0, 3, 12] {
            for pre_made in [false, true] {
                let (_t, src, dest) = source(rel);
                if pre_made {
                    std::fs::create_dir_all(&dest).unwrap();
                }
                let fs = Arc::new(FaultFs::default());
                fs.ok_writes.store(n, Ordering::SeqCst);
                fs.fail_writes.store(1, Ordering::SeqCst);
                let r = import::import(fs, kind, &src, &dest, "en", &mut |_, _, _| {});
                assert!(r.is_err(), "{rel} n={n}");
                if pre_made {
                    assert!(
                        std::fs::read_dir(&dest).unwrap().next().is_none(),
                        "{rel} n={n}: emptied"
                    );
                } else {
                    assert!(!dest.exists(), "{rel} n={n}: removed");
                }
            }
        }
    }
}

#[test]
fn progress_comes_in_order() {
    let (_t, src, dest) = source("scriv-mac/Bintang.scriv");
    let (r, events) = run(ImportKind::Scrivener, &src, &dest, "en");
    r.unwrap();
    let reading: Vec<&(ImportStage, u32, u32)> = events
        .iter()
        .take_while(|e| e.0 == ImportStage::Reading)
        .collect();
    assert_eq!(reading[0].1, 0);
    let total = reading[0].2;
    assert!(total >= 13, "{total}");
    assert_eq!(reading.last().unwrap().1, total);
    assert!(
        reading
            .windows(2)
            .all(|w| w[0].1 <= w[1].1 && w[0].2 == w[1].2)
    );
    let rest: Vec<ImportStage> = events[reading.len()..].iter().map(|e| e.0).collect();
    assert_eq!(rest, [ImportStage::Writing, ImportStage::Done]);
}

#[test]
fn hostile_scrivener_inputs() {
    let tmp = tempfile::tempdir().unwrap();
    let make = |name: &str, scrivx: &str| {
        let src = tmp.path().join(format!("{name}.scriv"));
        put(&src, &format!("{name}.scrivx"), scrivx);
        src
    };
    for (name, x) in [
        ("notxml", "this is not < xml"),
        ("nobinder", "<ScrivenerProject/>"),
    ] {
        let src = make(name, x);
        let dest = tmp.path().join(format!("{name}-out"));
        let (r, _) = run(ImportKind::Scrivener, &src, &dest, "en");
        assert_eq!(kind_of(r.unwrap_err()), "format", "{name}");
        assert!(!dest.exists(), "{name}");
    }
    let items = r#"<BinderItem UUID="U1" Type="DraftFolder"><Title>Draft</Title><Children>
<BinderItem UUID="U2" Type="Text"><Title>a/b\c:d*e?f"g&lt;h&gt;i|j</Title></BinderItem>
<BinderItem UUID="U3" Type="Text"><Title>CON</Title></BinderItem>
<BinderItem UUID="U4" Type="Text"><Title>LONG</Title></BinderItem>
<BinderItem UUID="U2" Type="Text"><Title>Twin</Title></BinderItem>
<BinderItem UUID="U5" Type="Text"><Title>Lost</Title></BinderItem>
<BinderItem UUID="U6" Type="Text"><Title>Huge</Title></BinderItem>
<BinderItem UUID="U7" Type="Text"><Title>Klingon</Title></BinderItem>
</Children></BinderItem>"#
        .replace("LONG", &"x".repeat(300));
    let src = make(
        "odd",
        &format!("<ScrivenerProject><Binder>{items}</Binder></ScrivenerProject>"),
    );
    put(&src, "Files/Data/U2/content.rtf", "{\\rtf1\\ansi shared}");
    put(&src, "Files/Data/U5/synopsis.txt", "the text file is gone");
    put(
        &src,
        "Files/Data/U7/content.rtf",
        "{\\rtf1\\ansi\\ansicpg9999 caf\\'e9}",
    );
    std::fs::create_dir_all(src.join("Files/Data/U6")).unwrap();
    std::fs::File::create(src.join("Files/Data/U6/content.rtf"))
        .unwrap()
        .set_len(60 * 1024 * 1024)
        .unwrap();
    let before = stamps(&src);
    let dest = tmp.path().join("odd-out");
    let (r, _) = run(ImportKind::Scrivener, &src, &dest, "en");
    let report = r.unwrap();
    assert_eq!(report.docs, 7, "both twins too");
    let kinds: Vec<ImportIssueKind> = report.issues.iter().map(|i| i.kind).collect();
    for k in [
        ImportIssueKind::Unreadable,
        ImportIssueKind::TooLarge,
        ImportIssueKind::Encoding,
    ] {
        assert!(kinds.contains(&k), "{k:?}: {:?}", report.issues);
    }
    let p = open(&dest);
    let tree = p.binder_tree().unwrap();
    for n in &tree.manuscript.children {
        let name = n.path.rsplit('/').next().unwrap();
        assert!(
            !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']),
            "{name}"
        );
        assert!(name.chars().count() <= 84, "{name}");
        assert_ne!(name.to_lowercase(), "con.md");
    }
    let klingon = p.doc_read(&by_title(&tree, "Klingon").id).unwrap().body;
    assert_eq!(klingon, "café\n");
    assert_eq!(stamps(&src), before, "the source is untouched");
}

#[test]
fn the_report_is_saved_in_both_languages() {
    for (lang, head) in [("en", "# Import report\n"), ("id", "# Laporan impor\n")] {
        let (_t, src, dest) = source("scriv-mac/Bintang.scriv");
        let (r, _) = run(ImportKind::Scrivener, &src, &dest, lang);
        let report = r.unwrap();
        let saved = std::fs::read_to_string(dest.join(report::REPORT_PATH)).unwrap();
        assert!(saved.starts_with(head), "{lang}");
        assert_eq!(saved, report::render(&report, lang));
        for kind in [
            ImportIssueKind::TextWithChildren,
            ImportIssueKind::Unsupported,
        ] {
            assert!(
                saved.contains(report::kind_title(lang, kind)),
                "{lang} {kind:?}"
            );
        }
    }
}

#[test]
fn feature_names_match_the_contract() {
    let want: Vec<(String, String, String)> = contract()["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let s = |k: &str| f[k].as_str().unwrap().to_string();
            (s("code"), s("en"), s("id"))
        })
        .collect();
    let got: Vec<(String, String, String)> = crate::core::import::report::FEATURES
        .iter()
        .map(|(c, en, id)| (c.to_string(), en.to_string(), id.to_string()))
        .collect();
    assert_eq!(got, want);
}
