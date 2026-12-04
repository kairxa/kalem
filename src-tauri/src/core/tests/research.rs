use std::sync::Arc;

use base64::Engine;
use serde_json::Value;

use super::*;
use crate::core::model::{
    CheckpointReason, Collection, CollectionKind, CompileScope, ExternalChange, Ink, MetaPatch,
    ResearchKind, ResearchListing, SearchQuery, SearchScope, SessionMode, WriteResult,
};
use crate::core::research::{MAX_ADD, NOTES_FOLDER_ID, compare};
use crate::core::watch::CoreEvent;

const STASIUN: &str = "k7f3q2xd";
const T0: &str = "2026-10-20T19:04:00+07:00";

fn table() -> Value {
    let text = std::fs::read_to_string(fixture_dir("contract/research.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

pub fn tiny(format: image::ImageFormat, seed: u8) -> Vec<u8> {
    let img = image::RgbImage::from_fn(4, 3, |x, y| {
        image::Rgb([seed, (x * 40) as u8, (y * 60) as u8])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut out, format)
        .unwrap();
    out.into_inner()
}

fn bytes_for(name: &str) -> Vec<u8> {
    let ext = crate::core::research::ext_of(name);
    let tag = name.as_bytes();
    match ext.as_str() {
        "pdf" => [b"%PDF-1.4 ".as_slice(), tag].concat(),
        "png" => [b"\x89PNG\r\n\x1a\n".as_slice(), tag].concat(),
        "jpg" | "jpeg" => [b"\xFF\xD8\xFF\xE0".as_slice(), tag].concat(),
        "gif" => [b"GIF89a".as_slice(), tag].concat(),
        "webp" => [b"RIFF\0\0\0\0WEBP".as_slice(), tag].concat(),
        _ => format!("Text of {name}\n").into_bytes(),
    }
}

fn project() -> (TempDir, PathBuf, Project) {
    let (tmp, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.set_clock(ManualClock::new(T0).clock());
    (tmp, root, p)
}

fn paths(l: &ResearchListing) -> Vec<&str> {
    l.items.iter().map(|i| i.path.as_str()).collect()
}

#[test]
fn kinds_and_order_follow_the_table() {
    let t = table();
    for c in t["kinds"].as_array().unwrap() {
        let path = c["path"].as_str().unwrap();
        let want: ResearchKind = serde_json::from_value(c["kind"].clone()).unwrap();
        assert_eq!(crate::core::research::kind_of(path), want, "{path}");
    }
    let mut titles: Vec<&str> = t["order"]["titles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    titles.sort_by(|a, b| compare(a, "", b, ""));
    let want: Vec<&str> = t["order"]["want"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(titles, want);
}

#[test]
fn names_follow_the_table() {
    let cases = table()["names"].as_array().unwrap().clone();
    assert!(cases.len() >= 12);
    for c in cases {
        let (_t, root, mut p) = project();
        for e in c["existing"].as_array().unwrap() {
            let e = e.as_str().unwrap();
            put(&root, e, &format!("existing {e}"));
        }
        let source = c["source"].as_str().unwrap();
        let added = p.research_add(source, &bytes_for(source)).unwrap();
        assert!(added.skipped.is_empty(), "{source}: {:?}", added.skipped);
        assert_eq!(added.added.len(), 1);
        assert_eq!(added.added[0].path, c["want"].as_str().unwrap(), "{source}");
    }
}

#[test]
fn refusals_follow_the_table_and_write_nothing() {
    let t = table();
    let cases: Vec<&Value> = t["refusals"]
        .as_array()
        .unwrap()
        .iter()
        .chain(t["import_refusals"].as_array().unwrap())
        .collect();
    let mut reasons: Vec<&str> = cases.iter().map(|c| c["want"].as_str().unwrap()).collect();
    reasons.sort();
    reasons.dedup();
    assert_eq!(reasons.len(), 6, "every ResearchRefusal: {reasons:?}");
    for c in cases {
        let (tmp, root, mut p) = project();
        let before = project_files(&root);
        let name = c["name"].as_str().unwrap();
        let want = c["want"].as_str().unwrap();
        let added = if let Some(size) = c["size"].as_u64() {
            let src = tmp.path().join(name);
            std::fs::File::create(&src).unwrap().set_len(size).unwrap();
            p.research_import(&[src.to_string_lossy().into_owned()])
                .unwrap()
        } else if let Some(kind) = c["path_kind"].as_str() {
            let src = tmp.path().join(name);
            if kind == "folder" {
                std::fs::create_dir(&src).unwrap();
            }
            p.research_import(&[src.to_string_lossy().into_owned()])
                .unwrap()
        } else {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(c["bytes"].as_str().unwrap())
                .unwrap();
            p.research_add(name, &bytes).unwrap()
        };
        assert!(added.added.is_empty(), "{name}");
        assert_eq!(added.skipped.len(), 1, "{name}");
        assert_eq!(added.skipped[0].name, name);
        assert_eq!(
            serde_json::to_value(added.skipped[0].reason).unwrap(),
            want,
            "{name}"
        );
        assert_eq!(project_files(&root), before, "{name}: nothing written");
    }
}

#[test]
fn too_large_is_refused_before_reading() {
    let (tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(RecordingFs::default());
    let mut p = open_with(fs.clone(), &root);
    let big = tmp.path().join("big.pdf");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(MAX_ADD + 1)
        .unwrap();
    let ok = tmp.path().join("ok.pdf");
    std::fs::write(&ok, b"%PDF-1.7 ok").unwrap();
    let added = p
        .research_import(&[
            big.to_string_lossy().into_owned(),
            ok.to_string_lossy().into_owned(),
        ])
        .unwrap();
    assert_eq!(added.skipped.len(), 1);
    assert_eq!(
        added.skipped[0].reason,
        crate::core::model::ResearchRefusal::TooLarge
    );
    assert!(
        fs.reads_under(&big).is_empty(),
        "the big file was never read"
    );
    assert_eq!(fs.reads_under(&ok).len(), 1);
    assert_eq!(paths(&added.listing), ["research/ok.pdf"]);
}

#[test]
fn a_missing_folder_lists_nothing_and_creates_nothing() {
    let (_t, root, p) = project();
    assert!(p.research_list().unwrap().items.is_empty());
    assert!(!root.join("research").exists());
}

#[test]
fn the_listing_is_recursive_sorted_and_skips_hidden_links_and_tmp() {
    let (_t, root) = copy_fixture("en-id");
    put(&root, "research/Map 10.png", "\u{89}PNG");
    put(&root, "research/sub/map 2.png", "\u{89}PNG two");
    put(&root, "research/Ferry timetable 1989.pdf", "%PDF-1.4");
    put(&root, "research/Interview.docx", "PK");
    put(
        &root,
        "research/Lantern festival notes.md",
        "---\nid: lantern1\ntitle: Lantern festival notes\n---\nThree paragraphs.\n",
    );
    put(&root, "research/plain.markdown", "No frontmatter here.\n");
    put(
        &root,
        "research/Toro nagashi.md",
        "---\nid: toroclip\ntitle: \"Tōrō nagashi: floating lanterns\"\nsource: https://example.org/obon/toro-nagashi\nfetched: 2026-10-20T19:04:00+07:00\n---\nText.\n",
    );
    put(&root, "research/.hidden.pdf", "%PDF");
    put(&root, "research/.cache/x.pdf", "%PDF");
    put(&root, "research/half.pdf.kalem-tmp", "%PDF");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("kalem.yaml"), root.join("research/link.pdf"))
            .unwrap();
        std::os::unix::fs::symlink(root.join("manuscript"), root.join("research/linked")).unwrap();
    }
    let big = root.join("research/scan.pdf");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(crate::core::git::MAX_FILE + 1)
        .unwrap();
    let p = open(&root);
    let l = p.research_list().unwrap();
    let titles: Vec<&str> = l.items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Ferry timetable 1989",
            "Interview",
            "Lantern festival notes",
            "map 2",
            "Map 10",
            "plain",
            "scan",
            "Tōrō nagashi: floating lanterns",
        ]
    );
    let item = |t: &str| l.items.iter().find(|i| i.title == t).unwrap();
    assert_eq!(item("map 2").path, "research/sub/map 2.png");
    assert_eq!(item("map 2").kind, ResearchKind::Image);
    assert_eq!(item("Interview").kind, ResearchKind::Other);
    assert_eq!(item("Ferry timetable 1989").kind, ResearchKind::Pdf);
    assert_eq!(item("Ferry timetable 1989").bytes, 8);
    assert!(item("scan").large && !item("Interview").large);
    assert_eq!(item("scan").bytes, (crate::core::git::MAX_FILE + 1) as u32);
    let note = item("Lantern festival notes");
    assert_eq!(note.kind, ResearchKind::Note);
    assert_eq!(note.id.as_deref(), Some("lantern1"));
    assert!(note.source.is_none() && note.fetched.is_none());
    let clip = item("Tōrō nagashi: floating lanterns");
    assert_eq!(
        clip.source.as_deref(),
        Some("https://example.org/obon/toro-nagashi")
    );
    assert_eq!(clip.fetched.as_deref(), Some("2026-10-20T19:04:00+07:00"));
    let plain = item("plain");
    let id = plain.id.clone().expect("adopted");
    let text = std::fs::read_to_string(root.join("research/plain.markdown")).unwrap();
    assert_eq!(text, format!("---\nid: {id}\n---\nNo frontmatter here.\n"));
}

fn with_note() -> (TempDir, PathBuf, Project, String) {
    let (tmp, root) = copy_fixture("en-id");
    put(
        &root,
        "codex/characters/mara.md",
        "---\nid: maraentr\ntitle: Mara\n---\nShe waits.\n",
    );
    let mut p = open(&root);
    p.set_clock(ManualClock::new(T0).clock());
    let id = p.research_note_create("Lantern notes").unwrap().id;
    let h = p.doc_read(&id).unwrap().hash;
    p.doc_write(&id, "Mara saw the lanterns float away.\n", &h)
        .unwrap();
    (tmp, root, p, id)
}

#[test]
fn a_note_reads_writes_and_renames_like_a_doc() {
    let (_t, root, mut p, id) = with_note();
    let path = root.join("research/Lantern notes.md");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!("---\nid: {id}\ntitle: Lantern notes\n---\nMara saw the lanterns float away.\n")
    );
    let d = p.doc_read(&id).unwrap();
    assert_eq!(d.body, "Mara saw the lanterns float away.\n");
    assert_eq!(d.meta.title, "Lantern notes");
    let meta = p
        .doc_set_meta(
            &id,
            &MetaPatch {
                synopsis: Some(Some("Floating lights".into())),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(meta.synopsis.as_deref(), Some("Floating lights"));
    p.node_rename(&id, "Tōrō nagashi").unwrap();
    assert_eq!(p.doc_read(&id).unwrap().meta.title, "Tōrō nagashi");
    p.node_rename_file(&id).unwrap();
    assert!(root.join("research/Tōrō nagashi.md").exists());
    let l = p.research_list().unwrap();
    assert_eq!(l.items[0].title, "Tōrō nagashi");
    assert_eq!(l.items[0].path, "research/Tōrō nagashi.md");
    let tree = p.binder_tree().unwrap();
    assert!(!outline(&tree).contains(&id));
    let ms = tree.manuscript.id.clone();
    for e in [
        p.node_trash(&id).unwrap_err(),
        p.node_move(&id, &ms, 0).unwrap_err(),
        p.node_restore(&id).unwrap_err(),
        p.node_move(STASIUN, NOTES_FOLDER_ID, 0).unwrap_err(),
        p.node_rename(NOTES_FOLDER_ID, "x").unwrap_err(),
        p.node_rename_file(NOTES_FOLDER_ID).unwrap_err(),
        p.node_create(
            NOTES_FOLDER_ID,
            crate::core::model::NodeKind::Doc,
            "x",
            None,
            None,
        )
        .unwrap_err(),
    ] {
        assert_eq!(kind_of(e), "invalid");
    }
    assert!(!root.join("research/_folder.yaml").exists());
}

#[test]
fn notes_stay_out_of_counts_stats_search_collections_mentions_and_compile() {
    let (_t, root, mut p, id) = with_note();
    let before = p.session_status(SessionMode::AppOpened).unwrap();
    let (_t2, root2) = copy_fixture("en-id");
    let plain = open(&root2);
    assert_eq!(
        before.project,
        plain
            .session_status(SessionMode::AppOpened)
            .unwrap()
            .project
    );
    assert_eq!(before.session.words, 0, "{:?}", before.session);
    p.set_device("desk-7f3a");
    let h = p.doc_read(&id).unwrap().hash;
    assert!(matches!(
        p.doc_write(&id, "More words about lanterns.\n", &h)
            .unwrap(),
        WriteResult::Written { .. }
    ));
    drop(p);
    assert!(
        !root.join(".kalem/stats/desk-7f3a.csv").exists()
            || !std::fs::read_to_string(root.join(".kalem/stats/desk-7f3a.csv"))
                .unwrap()
                .contains(&id)
    );
    let mut p = open(&root);
    let q = |scope: SearchScope| SearchQuery {
        text: "lanterns".into(),
        regex: false,
        case: false,
        whole_word: false,
        fields: Vec::new(),
        scope,
    };
    for scope in [
        SearchScope::Manuscript,
        SearchScope::Docs {
            ids: vec![id.clone()],
        },
        SearchScope::Folders {
            ids: vec![NOTES_FOLDER_ID.into()],
        },
    ] {
        assert!(
            p.search(&q(scope.clone())).unwrap().docs.is_empty(),
            "{scope:?}"
        );
    }
    let saved = p
        .collection_save(&Collection {
            id: String::new(),
            name: "Picks".into(),
            kind: CollectionKind::Manual,
            color: Ink::Fuji,
            items: vec![id.clone(), STASIUN.into()],
            query: None,
        })
        .unwrap();
    assert_eq!(p.collection_eval(&saved.id).unwrap(), [STASIUN]);
    assert!(
        p.mentions("maraentr").unwrap().iter().all(|m| m.doc != id),
        "Appears in never lists a note"
    );
    let mut preset = crate::core::export::default_preset(crate::core::model::CompileFormat::Md);
    let input = p.compile_input(&preset).unwrap();
    assert!(!input.plan.docs().contains(&id.as_str()));
    preset.scope = CompileScope::Folder {
        id: NOTES_FOLDER_ID.into(),
    };
    assert!(p.compile_input(&preset).is_err());
}

#[test]
fn notes_are_in_history_and_external_changes() {
    let (tmp, root, mut p, id) = with_note();
    with_history(&mut p, &tmp.path().join("appdata/repos"));
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    assert!(!p.history_list(Some(&id)).unwrap().is_empty());
    let path = root.join("research/Lantern notes.md");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("float away", "drift off")).unwrap();
    let ev = p.handle_fs_events(std::slice::from_ref(&path));
    assert!(ev.iter().any(|e| matches!(
        e,
        CoreEvent::External(ExternalChange::DocModified { id: d, .. }) if *d == id
    )));
    assert!(ev.iter().any(|e| matches!(e, CoreEvent::Research(_))));
    assert_eq!(
        p.doc_read(&id).unwrap().body,
        "Mara saw the lanterns drift off.\n"
    );
}

#[test]
fn notes_by_any_note_extension_are_in_history() {
    let (tmp, root) = copy_fixture("en-id");
    put(
        &root,
        "research/Ferry.markdown",
        "---\nid: ferrynot\ntitle: Ferry\n---\nThe ferry left at six.\n",
    );
    put(
        &root,
        "research/Upper.MD",
        "---\nid: uppernot\ntitle: Upper\n---\nShouting notes.\n",
    );
    let mut p = open(&root);
    p.set_clock(ManualClock::new(T0).clock());
    with_history(&mut p, &tmp.path().join("appdata/repos"));
    let v = p
        .history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .expect("a version");
    for id in ["ferrynot", "uppernot"] {
        assert!(!p.history_list(Some(id)).unwrap().is_empty(), "{id}");
        let h = p.doc_read(id).unwrap().hash;
        p.doc_write(id, "Changed.\n", &h).unwrap();
    }
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    p.history_restore(Some("ferrynot"), &v.id).unwrap();
    assert_eq!(
        p.doc_read("ferrynot").unwrap().body,
        "The ferry left at six.\n"
    );
    let r = p.history_restore(None, &v.id).unwrap();
    assert!(
        r.changed.iter().any(|c| c.id == "uppernot"),
        "{:?}",
        r.changed
    );
    assert_eq!(p.doc_read("uppernot").unwrap().body, "Shouting notes.\n");
}

#[test]
fn version_changes_list_entries_and_notes_as_docs() {
    let (tmp, _root, mut p, id) = with_note();
    with_history(&mut p, &tmp.path().join("appdata/repos"));
    let v = p
        .history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .expect("a version");
    let h = p.doc_read(&id).unwrap().hash;
    p.doc_write(&id, "Mara saw nothing at all.\n", &h).unwrap();
    let changes = p.history_changes(&v.id).unwrap();
    assert!(
        !changes.iter().any(|c| c.id == "maraentr"),
        "an unchanged entry is not a change: {changes:?}"
    );
    let note = changes
        .iter()
        .find(|c| c.id == id)
        .expect("the changed note");
    assert!(note.then.is_some() && note.now.is_some(), "{note:?}");
}

#[test]
fn a_capitalised_research_folder_still_counts_as_research_when_folding() {
    use crate::core::project::research::starts_with_folded;
    let root = Path::new("/p");
    let dir = root.join("research");
    let hand_made = root.join("Research/Ferry.pdf");
    assert!(starts_with_folded(&hand_made, &dir, true));
    assert!(!starts_with_folded(&hand_made, &dir, false));
    assert!(starts_with_folded(
        &root.join("research/a/b.md"),
        &dir,
        true
    ));
    assert!(!starts_with_folded(
        &root.join("researchers/a.md"),
        &dir,
        true
    ));
    assert!(!starts_with_folded(
        &root.join("manuscript/a.md"),
        &dir,
        true
    ));
    assert!(!starts_with_folded(root, &dir, true));
}

#[test]
fn research_changed_only_for_other_programs() {
    let (_t, root, mut p) = project();
    let added = p.research_add("a.pdf", b"%PDF-1.4 a").unwrap();
    let note = p.research_note_create("Note").unwrap();
    let mut ours = vec![root.join("research")];
    ours.extend(added.listing.items.iter().map(|i| root.join(&i.path)));
    ours.extend(note.listing.items.iter().map(|i| root.join(&i.path)));
    assert!(p.handle_fs_events(&ours).is_empty());
    put(&root, "research/sub/theirs.png", "\u{89}PNG theirs");
    let ev = p.handle_fs_events(&[root.join("research/sub/theirs.png")]);
    let l = ev
        .iter()
        .find_map(|e| match e {
            CoreEvent::Research(l) => Some(l),
            _ => None,
        })
        .expect("RESEARCH_CHANGED");
    assert!(paths(l).contains(&"research/sub/theirs.png"));
    std::fs::remove_file(root.join("research/a.pdf")).unwrap();
    let ev = p.handle_fs_events(&[root.join("research/a.pdf")]);
    assert!(
        ev.iter()
            .any(|e| matches!(e, CoreEvent::Research(l) if !paths(l).contains(&"research/a.pdf")))
    );
}

#[test]
fn files_are_copied_byte_for_byte_and_deduped() {
    use image::ImageFormat as F;
    let (tmp, root, mut p) = project();
    let files: Vec<(&str, Vec<u8>)> = vec![
        (
            "Ferry timetable 1989.pdf",
            b"%PDF-1.7\n% a ferry timetable\n".to_vec(),
        ),
        ("Shiomi map.png", tiny(F::Png, 1)),
        ("Harbour.jpg", tiny(F::Jpeg, 2)),
        ("Lanterns.webp", tiny(F::WebP, 3)),
        ("Spinner.gif", tiny(F::Gif, 4)),
    ];
    let mut srcs = Vec::new();
    for (name, bytes) in &files {
        let src = tmp.path().join(name);
        std::fs::write(&src, bytes).unwrap();
        srcs.push(src.to_string_lossy().into_owned());
    }
    let added = p.research_import(&srcs).unwrap();
    assert!(added.skipped.is_empty());
    assert_eq!(added.added.len(), 5);
    for ((name, bytes), item) in files.iter().zip(&added.added) {
        assert_eq!(item.path, format!("research/{name}"), "argument order");
        assert_eq!(
            std::fs::read(root.join(&item.path)).unwrap(),
            *bytes,
            "{name}"
        );
    }
    let before = project_files(&root);
    let again = p.research_add("copy.png", &files[1].1).unwrap();
    assert_eq!(again.added[0].path, "research/Shiomi map.png");
    assert_eq!(project_files(&root), before);
    let many = vec![srcs[0].clone(); 51];
    assert_eq!(kind_of(p.research_import(&many).unwrap_err()), "invalid");
    assert!(
        !project_files(&root)
            .keys()
            .any(|k| k.ends_with(crate::core::fs::TMP_SUFFIX))
    );
}

#[test]
fn notes_from_text_get_an_id_and_a_title() {
    let (_t, root, mut p) = project();
    let added = p
        .research_add(
            "Field notes.txt",
            "\u{feff}Line one.\r\n\r\nLine two.\r\n".as_bytes(),
        )
        .unwrap();
    let item = &added.added[0];
    assert_eq!(item.path, "research/Field notes.md");
    assert_eq!(item.kind, ResearchKind::Note);
    let id = item.id.clone().unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join(&item.path)).unwrap(),
        format!("---\nid: {id}\ntitle: Field notes\n---\nLine one.\r\n\r\nLine two.\r\n"),
        "BOM dropped, CRLF kept"
    );
    assert_eq!(
        p.doc_read(&id).unwrap().body,
        "Line one.\r\n\r\nLine two.\r\n"
    );
    let added = p
        .research_add(
            "kept.md",
            b"---\ntitle: Kept title\ntags: [a]\n---\nBody.\n",
        )
        .unwrap();
    let id = added.added[0].id.clone().unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("research/kept.md")).unwrap(),
        format!("---\nid: {id}\ntitle: Kept title\ntags: [a]\n---\nBody.\n")
    );
    assert_eq!(added.added[0].title, "Kept title");
    let added = p
        .research_add("dup.md", format!("---\nid: {STASIUN}\n---\nx\n").as_bytes())
        .unwrap();
    assert_ne!(added.added[0].id.as_deref(), Some(STASIUN));
}

#[test]
fn a_new_note_is_named_from_its_title() {
    let (_t, root, mut p) = project();
    assert_eq!(
        kind_of(p.research_note_create("  ").unwrap_err()),
        "invalid"
    );
    let c = p.research_note_create("Ferry: 1989? <draft>").unwrap();
    let item = c
        .listing
        .items
        .iter()
        .find(|i| i.id.as_deref() == Some(&*c.id))
        .unwrap();
    assert_eq!(item.path, "research/Ferry 1989 draft.md");
    assert_eq!(item.title, "Ferry: 1989? <draft>");
    assert_eq!(p.doc_read(&c.id).unwrap().body, "");
    let text = std::fs::read_to_string(root.join(&item.path)).unwrap();
    assert!(
        text.starts_with(&format!("---\nid: {}\ntitle: ", c.id)),
        "{text}"
    );
    let c2 = p.research_note_create("Ferry: 1989? <draft>").unwrap();
    assert!(
        c2.listing
            .items
            .iter()
            .any(|i| i.path == "research/Ferry 1989 draft-2.md")
    );
}

#[test]
fn history_keeps_a_1_mb_pdf_and_not_a_21_mb_one() {
    let (tmp, root, mut p) = project();
    with_history(&mut p, &tmp.path().join("appdata/repos"));
    let mut small = b"%PDF-1.4\n".to_vec();
    small.resize(1024 * 1024, b' ');
    let mut big = b"%PDF-1.4\n".to_vec();
    big.resize(21 * 1024 * 1024, b' ');
    p.research_add("small.pdf", &small).unwrap();
    let added = p.research_add("big.pdf", &big).unwrap();
    assert!(added.added[0].large);
    let v = p
        .history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();
    let repo = git2::Repository::open(p.history_status().unwrap().git_dir.unwrap()).unwrap();
    let tree = repo
        .find_commit(git2::Oid::from_str(&v.id).unwrap())
        .unwrap()
        .tree()
        .unwrap();
    assert!(tree.get_path(Path::new("research/small.pdf")).is_ok());
    assert!(tree.get_path(Path::new("research/big.pdf")).is_err());
    assert!(root.join("research/big.pdf").exists());
}

#[test]
fn locating_finds_only_a_listed_file_inside_research() {
    let (_tmp, root, p) = project();
    std::fs::create_dir_all(root.join("research/Maps")).unwrap();
    std::fs::write(
        root.join("research/Maps/Map of the pier.key"),
        b"PK keynote",
    )
    .unwrap();
    let path = "research/Maps/Map of the pier.key";
    assert!(
        p.research_list()
            .unwrap()
            .items
            .iter()
            .any(|i| i.path == path)
    );
    let found = p.research_locate(path).unwrap();
    assert_eq!(std::fs::read(&found).unwrap(), b"PK keynote");
    assert!(found.starts_with(&root));
    assert_eq!(
        kind_of(p.research_locate("research/nope.key").unwrap_err()),
        "not_found"
    );
    for bad in [
        "manuscript/x.md",
        "research/../kalem.yaml",
        "/etc/passwd",
        "research\\a.key",
        "C:/x",
    ] {
        assert_eq!(
            kind_of(p.research_locate(bad).unwrap_err()),
            "invalid",
            "{bad}"
        );
    }
}

#[test]
fn only_documents_books_and_media_are_opened_anything_else_only_shown() {
    use crate::core::research::{OPENS, openable};
    for name in [
        "research/Map.key",
        "research/Notes.pages",
        "research/book.epub",
        "research/a.DOCX",
        "research/song.mp3",
    ] {
        assert!(openable(name), "{name}");
    }
    for name in [
        "research/setup.exe",
        "research/a.BAT",
        "research/x.lnk",
        "research/run.sh",
        "research/s.ps1",
        "research/report.msc",
        "research/help.chm",
        "research/disk.iso",
        "research/tool.terminal",
        "research/Notes",
        "research/setup.exe.",
        "research/a.docx ",
        "research/a.docm",
        "research/page.html",
        "research/x.\u{212A}ey",
    ] {
        assert!(!openable(name), "{name}");
    }
    let ts = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/research/opens.ts"),
    )
    .unwrap();
    let start = ts.find("const OPENS").unwrap();
    let list = &ts[start..ts[start..].find("];").unwrap() + start];
    let ts_opens: Vec<&str> = list.split('\'').skip(1).step_by(2).collect();
    assert_eq!(ts_opens, OPENS);
}

#[test]
fn locating_refuses_a_name_that_is_not_the_one_on_disk() {
    let (_tmp, root, p) = project();
    std::fs::create_dir_all(root.join("research")).unwrap();
    std::fs::write(root.join("research/Map.key"), b"PK").unwrap();
    let e = p.research_locate("research/map.key").unwrap_err();
    assert!(matches!(kind_of(e).as_str(), "not_found" | "invalid"));
    assert!(p.research_locate("research/Map.key").is_ok());
}

#[cfg(unix)]
#[test]
fn locating_refuses_a_link_out_of_research() {
    let (tmp, root, p) = project();
    let outside = tmp.path().join("secret.key");
    std::fs::write(&outside, b"secret").unwrap();
    std::fs::create_dir_all(root.join("research")).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("research/link.key")).unwrap();
    assert_eq!(
        kind_of(p.research_locate("research/link.key").unwrap_err()),
        "not_found"
    );
}

#[test]
fn removing_takes_a_checkpoint_that_brings_the_file_back() {
    let (tmp, root, mut p) = project();
    with_history(&mut p, &tmp.path().join("appdata/repos"));
    p.research_add("a.pdf", b"%PDF-1.4 keep me").unwrap();
    let id = p.research_note_create("Note").unwrap().id;
    let r = p.research_remove("research/a.pdf").unwrap();
    let cp = r.checkpoint.expect("history is on");
    assert_eq!(cp.reason, Some(CheckpointReason::BeforeResearchRemove));
    assert!(r.kept.is_empty());
    assert!(!root.join("research/a.pdf").exists());
    assert_eq!(paths(&r.listing), ["research/Note.md"]);
    let r = p.research_remove("research/Note.md").unwrap();
    assert!(r.listing.items.is_empty());
    assert_eq!(kind_of(p.doc_read(&id).unwrap_err()), "not_found");
    assert!(root.join("research").is_dir(), "folders stay");
    p.history_restore(None, &cp.id).unwrap();
    assert_eq!(
        std::fs::read(root.join("research/a.pdf")).unwrap(),
        b"%PDF-1.4 keep me"
    );
}

#[test]
fn a_file_history_cant_hold_is_kept_not_deleted() {
    let (tmp, root, mut p) = project();
    with_history(&mut p, &tmp.path().join("appdata/repos"));
    let mut big = b"%PDF-1.4\n".to_vec();
    big.resize(21 * 1024 * 1024, b'.');
    p.research_add("Scan.pdf", &big).unwrap();
    let r = p.research_remove("research/Scan.pdf").unwrap();
    assert!(r.checkpoint.is_some());
    assert_eq!(r.kept.len(), 1);
    let kept = &r.kept[0];
    assert!(
        kept.starts_with(".kalem/kept/2026-10-20 19.04.00/research/Scan.pdf"),
        "{kept}"
    );
    assert_eq!(std::fs::read(root.join(kept)).unwrap(), big);
    assert!(!root.join("research/Scan.pdf").exists());
}

#[test]
fn removing_with_history_off_and_bad_paths() {
    let (_t, root, mut p) = project();
    p.research_add("a.pdf", b"%PDF-1.4 x").unwrap();
    for bad in [
        "../x.pdf",
        "manuscript/a.md",
        "research/../kalem.yaml",
        "/etc/x.pdf",
        "research\\a.pdf",
    ] {
        assert_eq!(
            kind_of(p.research_remove(bad).unwrap_err()),
            "invalid",
            "{bad}"
        );
    }
    assert_eq!(
        kind_of(p.research_remove("research/none.pdf").unwrap_err()),
        "not_found"
    );
    put(&root, "research/.hidden.pdf", "%PDF");
    assert_eq!(
        kind_of(p.research_remove("research/.hidden.pdf").unwrap_err()),
        "not_found",
        "only listed items"
    );
    let r = p.research_remove("research/a.pdf").unwrap();
    assert!(r.checkpoint.is_none() && r.kept.is_empty());
    assert!(!root.join("research/a.pdf").exists());
}

#[test]
fn research_add_in_rejects_stale_open_instance() {
    let (_t, root, p) = project();
    let err = p
        .shared()
        .research_add_in(Some("stale-instance"), "stray.pdf", b"%PDF-1.4 stray")
        .unwrap_err();
    assert_eq!(kind_of(err), "no_project");
    assert!(!root.join("research/stray.pdf").exists());
}
