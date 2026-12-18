use serde::Deserialize;

use super::fixture_dir;
use crate::export::{self, ir};
use crate::model::{
    ComicDocMeta, ComicFormat, ComicMetaPatch, CompileScope, MetaPatch, NodeKind, PageSide,
    ProjectTemplate, StoryboardDefaults,
};
use crate::project::Project;
use crate::storyboard::{
    BlockKind, DiagnosticKind, Newline, RevealStatus, RoughSide, SheetMode, SpreadMeta,
    SpreadRowKind, SpreadSlot, format_sheet, format_sheet_with_options, layout, parse, serialize,
    serialize_spread_meta, strip_for_ai,
};

#[derive(Deserialize)]
struct Suite {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    format: ComicFormat,
    first_page_side: PageSide,
    first_folio: u32,
    page_target: Option<u32>,
    codex_names: Vec<String>,
    body: String,
    expect: Expect,
}

#[derive(Deserialize)]
struct Expect {
    has_bom: bool,
    newline: Newline,
    has_conflict_markers: bool,
    diagnostics: Vec<DiagnosticKind>,
    blocks: Vec<ExpectBlock>,
    layout: ExpectLayout,
    sheet_lettering: String,
    sheet_full: String,
    sheet_balloons: String,
    sheet_balloons_sfx: String,
}

#[derive(Deserialize)]
struct ExpectBlock {
    kind: BlockKind,
    label: Option<String>,
    spread_meta: Option<SpreadMeta>,
    rough: Option<String>,
    prior_rough_leading: Option<String>,
    prior_rough_trailing: Option<String>,
    has_reveal: bool,
    critic_crosses_boundary: bool,
    panels: Vec<ExpectPanel>,
}

#[derive(Deserialize)]
struct ExpectPanel {
    label: Option<String>,
    has_reveal: bool,
    lines: Vec<ExpectLine>,
}

#[derive(Deserialize)]
struct ExpectLine {
    kind: crate::storyboard::ScriptLineKind,
    cues: Vec<String>,
    speaker: Option<String>,
    modifier: Option<String>,
    delimiter: Option<String>,
    text: String,
}

#[derive(Deserialize)]
struct ExpectLayout {
    lead_side: PageSide,
    trail_side: PageSide,
    page_count: u32,
    script_only: bool,
    straddle_blocks: Vec<usize>,
    reveal_passes: u32,
    reveal_warns: u32,
    next_chapter: crate::storyboard::ChapterEndNext,
    rows: Vec<ExpectRow>,
}

#[derive(Deserialize)]
struct ExpectRow {
    kind: SpreadRowKind,
    turn_after: bool,
    slots: Vec<SpreadSlot>,
}

#[test]
fn contract_vectors_match() {
    let raw = std::fs::read_to_string(fixture_dir("contract/storyboard.json")).unwrap();
    let suite: Suite = serde_json::from_str(&raw).unwrap();
    assert!(!suite.cases.is_empty());

    for case in suite.cases {
        let doc = parse(&case.body, &case.codex_names);
        assert_eq!(
            serialize(&doc),
            case.body,
            "{}: round-trip mismatch",
            case.name
        );
        assert_eq!(doc.has_bom, case.expect.has_bom, "{}: has_bom", case.name);
        assert_eq!(doc.newline, case.expect.newline, "{}: newline", case.name);
        assert_eq!(
            doc.has_conflict_markers, case.expect.has_conflict_markers,
            "{}: conflict markers",
            case.name
        );
        let diag_kinds: Vec<DiagnosticKind> = doc.diagnostics.iter().map(|d| d.kind).collect();
        assert_eq!(
            diag_kinds, case.expect.diagnostics,
            "{}: diagnostics",
            case.name
        );

        assert_eq!(
            doc.blocks.len(),
            case.expect.blocks.len(),
            "{}: block count",
            case.name
        );
        for (got, want) in doc.blocks.iter().zip(&case.expect.blocks) {
            assert_eq!(got.kind, want.kind, "{}: block kind", case.name);
            assert_eq!(got.label, want.label, "{}: block label", case.name);
            assert_eq!(
                got.spread_meta, want.spread_meta,
                "{}: spread_meta",
                case.name
            );
            assert_eq!(
                got.rough.as_ref().map(|r| r.path.clone()),
                want.rough,
                "{}: rough",
                case.name
            );
            assert_eq!(
                got.prior_rough_leading.as_ref().map(|r| r.path.clone()),
                want.prior_rough_leading,
                "{}: prior_rough_leading",
                case.name
            );
            assert_eq!(
                got.prior_rough_trailing.as_ref().map(|r| r.path.clone()),
                want.prior_rough_trailing,
                "{}: prior_rough_trailing",
                case.name
            );
            assert_eq!(got.has_reveal, want.has_reveal, "{}: has_reveal", case.name);
            assert_eq!(
                got.critic_crosses_boundary, want.critic_crosses_boundary,
                "{}: critic_crosses_boundary",
                case.name
            );
            assert_eq!(
                got.panels.len(),
                want.panels.len(),
                "{}: panel count",
                case.name
            );
            for (gp, wp) in got.panels.iter().zip(&want.panels) {
                assert_eq!(gp.label, wp.label, "{}: panel label", case.name);
                assert_eq!(
                    gp.has_reveal, wp.has_reveal,
                    "{}: panel has_reveal",
                    case.name
                );
                let non_blank: Vec<_> = gp
                    .lines
                    .iter()
                    .filter(|l| l.kind != crate::storyboard::ScriptLineKind::Blank)
                    .collect();
                assert_eq!(non_blank.len(), wp.lines.len(), "{}: line count", case.name);
                for (gl, wl) in non_blank.iter().zip(&wp.lines) {
                    assert_eq!(
                        gl.kind, wl.kind,
                        "{}: line kind for {:?}",
                        case.name, gl.raw
                    );
                    assert_eq!(gl.cues, wl.cues, "{}: cues", case.name);
                    assert_eq!(gl.speaker, wl.speaker, "{}: speaker", case.name);
                    assert_eq!(gl.modifier, wl.modifier, "{}: modifier", case.name);
                    assert_eq!(gl.delimiter, wl.delimiter, "{}: delimiter", case.name);
                    assert_eq!(gl.text, wl.text, "{}: text", case.name);
                }
            }
        }

        let laid = layout(
            &doc,
            case.format,
            case.first_page_side,
            case.first_folio,
            case.page_target,
        );
        assert_eq!(
            laid.lead_side, case.expect.layout.lead_side,
            "{}",
            case.name
        );
        assert_eq!(
            laid.trail_side, case.expect.layout.trail_side,
            "{}",
            case.name
        );
        assert_eq!(
            laid.page_count, case.expect.layout.page_count,
            "{}",
            case.name
        );
        assert_eq!(
            laid.script_only, case.expect.layout.script_only,
            "{}",
            case.name
        );
        assert_eq!(
            laid.straddle_blocks, case.expect.layout.straddle_blocks,
            "{}",
            case.name
        );
        assert_eq!(
            laid.reveal_passes, case.expect.layout.reveal_passes,
            "{}",
            case.name
        );
        assert_eq!(
            laid.reveal_warns, case.expect.layout.reveal_warns,
            "{}",
            case.name
        );
        assert_eq!(
            laid.next_chapter, case.expect.layout.next_chapter,
            "{}",
            case.name
        );
        assert_eq!(
            laid.rows.len(),
            case.expect.layout.rows.len(),
            "{}",
            case.name
        );
        for (gr, wr) in laid.rows.iter().zip(&case.expect.layout.rows) {
            assert_eq!(gr.kind, wr.kind, "{}: row kind", case.name);
            assert_eq!(gr.turn_after, wr.turn_after, "{}: turn_after", case.name);
            assert_eq!(gr.slots, wr.slots, "{}: slots", case.name);
        }

        assert_eq!(
            format_sheet(&doc, &laid, SheetMode::Lettering),
            case.expect.sheet_lettering,
            "{}: sheet_lettering",
            case.name
        );
        assert_eq!(
            format_sheet(&doc, &laid, SheetMode::Full),
            case.expect.sheet_full,
            "{}: sheet_full",
            case.name
        );
        assert_eq!(
            format_sheet_with_options(&doc, &laid, SheetMode::Balloons, false),
            case.expect.sheet_balloons,
            "{}: sheet_balloons",
            case.name
        );
        assert_eq!(
            format_sheet_with_options(&doc, &laid, SheetMode::Balloons, true),
            case.expect.sheet_balloons_sfx,
            "{}: sheet_balloons_sfx",
            case.name
        );
    }
}

#[test]
fn spread_meta_escapes_comment_breakers_and_round_trips() {
    let meta = SpreadMeta {
        lead_label: Some("A --> B\nC".into()),
        trail_label: Some("<!-- evil -->".into()),
        rough_side: Some(RoughSide::Leading),
    };
    let line = serialize_spread_meta(&meta);
    assert!(!line[4..line.len() - 3].contains("-->"), "{line}");
    assert!(!line.contains('\n'), "{line}");
    let body = format!("## Spread\n{line}\n");
    let doc = parse(&body, &[]);
    assert_eq!(doc.blocks.len(), 1);
    let parsed = doc.blocks[0].spread_meta.as_ref().unwrap();
    assert_eq!(parsed.lead_label.as_deref(), Some("A --> BC"));
    assert_eq!(parsed.trail_label.as_deref(), Some("<!-- evil -->"));
    assert_eq!(parsed.rough_side, Some(RoughSide::Leading));
}

#[test]
fn strip_for_ai_omits_spread_meta_and_rough_lines() {
    let body = "## Spread\n<!-- spread-meta: {\"lead_label\":\"A\"} -->\n<!-->\n<!--->\n\n![rough](../_assets/roughs/a.jpg)\n![prior rough (leading)](../_assets/roughs/b.jpg)\n![ref](../_assets/ref.png)\n### Panel\nREN: Hi.\n";
    let clean = strip_for_ai(body);
    assert!(!clean.contains("spread-meta"));
    assert!(!clean.contains("![rough]"));
    assert!(!clean.contains("![prior rough"));
    assert!(clean.contains("<!-->\n<!--->"));
    assert!(clean.contains("![ref](../_assets/ref.png)"));
    assert!(clean.contains("REN: Hi."));
}

#[test]
fn comic_project_template_meta_compile_skip_and_continuation() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("manga");
    let mut p =
        Project::create_options(&root, "Rain", Some(ProjectTemplate::Comic), Some("id")).unwrap();

    let snap = p.snapshot().unwrap();
    assert_eq!(snap.project.lang, "id");
    assert_eq!(
        snap.project.storyboard,
        Some(StoryboardDefaults {
            format: ComicFormat::Manga,
            first_page_side: PageSide::Left,
            page_target: 16,
        })
    );
    let status_ids: Vec<&str> = snap
        .project
        .statuses
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(
        status_ids,
        vec!["outline", "rough", "pencils", "inks", "lettered", "done"]
    );
    assert_eq!(snap.tree.manuscript.children.len(), 1);
    let ch1 = &snap.tree.manuscript.children[0];
    assert_eq!(ch1.title, "Bab 1");
    assert_eq!(ch1.doc_type.as_deref(), Some("comic"));
    assert!(!ch1.compile);

    let read1 = p.doc_read(&ch1.id).unwrap();
    assert_eq!(read1.meta.doc_type.as_deref(), Some("comic"));
    assert!(!read1.meta.compile);

    let updated_defaults = p
        .storyboard_set(&StoryboardDefaults {
            format: ComicFormat::Comic,
            first_page_side: PageSide::Right,
            page_target: 24,
        })
        .unwrap();
    assert_eq!(updated_defaults.page_target, 24);
    assert_eq!(
        p.snapshot().unwrap().project.storyboard,
        Some(updated_defaults)
    );

    let ch2 = p
        .node_create_meta(
            &snap.tree.manuscript.id,
            NodeKind::Doc,
            "Bab 2",
            None,
            None,
            Some(&MetaPatch {
                doc_type: Some(Some("comic".into())),
                ..Default::default()
            }),
        )
        .unwrap();
    let read2 = p.doc_read(&ch2.id).unwrap();
    assert_eq!(read2.meta.doc_type.as_deref(), Some("comic"));
    assert!(!read2.meta.compile);

    let prev = p.storyboard_prev_chapter_end(&ch2.id).unwrap().unwrap();
    assert_eq!(prev.title, "Bab 1");
    assert_eq!(prev.folio, 3);
    assert_eq!(prev.side, PageSide::Right);

    let patched = p
        .doc_set_meta(
            &ch2.id,
            &MetaPatch {
                comic: Some(ComicMetaPatch {
                    format: Some(Some(ComicFormat::Manga)),
                    first_page_side: Some(Some(PageSide::Left)),
                    first_folio: Some(Some(3)),
                    page_target: Some(Some(20)),
                }),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        patched.comic,
        Some(ComicDocMeta {
            format: Some(ComicFormat::Manga),
            first_page_side: Some(PageSide::Left),
            first_folio: Some(3),
            page_target: Some(20),
        })
    );

    let prose = p
        .node_create(
            &snap.tree.manuscript.id,
            NodeKind::Doc,
            "Author Note",
            None,
            None,
        )
        .unwrap();
    let plan = ir::plan(
        &p.snapshot().unwrap().tree.manuscript,
        &CompileScope::Manuscript,
        None,
    )
    .unwrap();
    assert_eq!(plan.docs(), vec![prose.id.as_str()]);
    assert_eq!(plan.excluded, 2);

    let back_to_prose = p
        .doc_set_meta(
            &ch2.id,
            &MetaPatch {
                doc_type: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(back_to_prose.doc_type, None);
    assert!(back_to_prose.compile);

    let clamped = p
        .doc_set_meta(
            &ch2.id,
            &MetaPatch {
                comic: Some(ComicMetaPatch {
                    first_folio: Some(Some(u32::MAX)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(clamped.comic.and_then(|c| c.first_folio), None);

    let folder_patch = p
        .doc_set_meta(
            &snap.tree.manuscript.id,
            &MetaPatch {
                doc_type: Some(Some("comic".into())),
                comic: Some(ComicMetaPatch {
                    page_target: Some(Some(20)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(folder_patch.doc_type, None);
    assert!(folder_patch.compile);
    assert_eq!(folder_patch.comic, None);

    let plan2 = ir::plan(
        &p.snapshot().unwrap().tree.manuscript,
        &CompileScope::Manuscript,
        None,
    )
    .unwrap();
    assert_eq!(plan2.docs().len(), 2);
    assert_eq!(plan2.excluded, 1);

    let _ = export::default_preset(crate::model::CompileFormat::Pdf);
    let _ = RevealStatus::Pass;
}

#[test]
fn external_comic_frontmatter_edit_emits_tree_changed_and_folder_default_type() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("mixed");
    let mut p = Project::create(&root, "Mixed").unwrap();
    let ms = p.snapshot().unwrap().tree.manuscript.id;
    let folder = p
        .node_create(&ms, NodeKind::Folder, "Manga Arc", None, None)
        .unwrap();
    let folder_rel = folder
        .tree
        .manuscript
        .children
        .iter()
        .find(|n| n.id == folder.id)
        .unwrap()
        .path
        .clone();
    let folder_yaml = root.join(&folder_rel).join("_folder.yaml");
    let mut fy = std::fs::read_to_string(&folder_yaml).unwrap();
    fy.push_str("default_type: comic\n");
    std::fs::write(&folder_yaml, fy).unwrap();
    let _ = p.handle_fs_events(&[folder_yaml]);

    let ch = p
        .node_create(&folder.id, NodeKind::Doc, "Episode 1", None, None)
        .unwrap();
    let read = p.doc_read(&ch.id).unwrap();
    assert_eq!(read.meta.doc_type.as_deref(), Some("comic"));
    assert!(!read.meta.compile);
    let ch_rel = ch
        .tree
        .manuscript
        .children
        .iter()
        .find(|n| n.id == folder.id)
        .unwrap()
        .children
        .iter()
        .find(|n| n.id == ch.id)
        .unwrap()
        .path
        .clone();
    let ch_path = root.join(&ch_rel);
    let disk_text = std::fs::read_to_string(&ch_path).unwrap();
    assert!(disk_text.contains("type: comic"));
    assert!(disk_text.contains("compile: false"));

    let updated = disk_text.replace("compile: false\n", "compile: false\npage_target: 32\n");
    std::fs::write(&ch_path, updated).unwrap();
    let ev2 = p.handle_fs_events(&[ch_path]);
    assert!(ev2.iter().any(|e| matches!(
        e,
        crate::watch::CoreEvent::External(crate::model::ExternalChange::TreeChanged)
    )));
    let read_after = p.doc_read(&ch.id).unwrap();
    assert_eq!(read_after.meta.comic.and_then(|c| c.page_target), Some(32));
}

#[test]
fn extended_check_target_refuses_internal_dirs_config_files_symlinks_and_windows_tricks() {
    use std::path::Path;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("proj");
    std::fs::create_dir_all(&root).unwrap();

    for rel in [
        "_assets/roughs/out.txt",
        "_assets/out.pdf",
        ".kalem/out.txt",
        ".git/out.txt",
        "research/out.txt",
        "manuscript/out.txt",
        "trash/out.txt",
        "codex/out.txt",
        "templates/out.txt",
        "kalem.yaml",
        "collections.yaml",
        "timeline.yaml",
        "_folder.yaml",
        ".gitignore",
        ".gitattributes",
    ] {
        assert!(
            export::check_target(&root, &root.join(rel), crate::fs::canonical).is_err(),
            "expected check_target to refuse {rel}"
        );
    }

    assert!(
        export::check_target(
            &root,
            &root.join("chapter-1-sheet.txt"),
            crate::fs::canonical
        )
        .is_ok()
    );

    let no_canon = |_: &Path| None;
    for rel in [
        "_ASSETS/ROUGHS/out.txt",
        ".KALEM/out.txt",
        "Research/sub/out.pdf",
        "KALEM.YAML",
        "Timeline.YAML",
    ] {
        assert!(
            export::check_target_for(&root, &root.join(rel), no_canon, true, false).is_err(),
            "case-insensitive check_target_for must refuse {rel}"
        );
    }

    let win_root = Path::new("C:\\Users\\artist\\book");
    for win_path in [
        "C:\\Users\\artist\\book\\kalem.yaml.",
        "C:\\Users\\artist\\book\\kalem.yaml ",
        "C:\\Users\\artist\\book\\timeline.yaml..",
        "C:\\Users\\artist\\book\\out.txt:stream",
        "C:\\Users\\artist\\book\\KALEM~1.YAM",
        "C:\\Users\\artist\\book\\TIMELI~1.YAM",
        "C:\\Users\\artist\\book\\MANUSC~1\\out.txt",
        "C:\\Users\\artist\\book\\_ASSET~1\\roughs\\out.pdf",
        "C:\\Users\\artist\\book\\KALEM~1\\out.txt",
        "C:\\Users\\artist\\book\\GIT~1\\config",
        "C:relative.txt",
    ] {
        assert!(
            export::check_target_for(win_root, Path::new(win_path), no_canon, true, true).is_err(),
            "Windows check_target_for must refuse {win_path}"
        );
    }

    assert!(export::check_target(&root, &root.join("KALEM.YAML"), crate::fs::canonical).is_err());
    assert!(
        export::check_target(
            &root,
            Path::new(&format!("{}/", root.display())),
            crate::fs::canonical
        )
        .is_err()
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let sym_root = tmp.path().join("sym-proj");
        symlink(&root, &sym_root).unwrap();
        assert!(
            export::check_target(
                &sym_root,
                &root.join("_assets/roughs/nonexistent_dir/out.txt"),
                crate::fs::canonical,
            )
            .is_err()
        );

        let assets_roughs = root.join("_assets/roughs");
        std::fs::create_dir_all(&assets_roughs).unwrap();
        let outside_dir = tmp.path().join("outside");
        std::fs::create_dir_all(&outside_dir).unwrap();
        let link_to_roughs = outside_dir.join("link");
        symlink(&assets_roughs, &link_to_roughs).unwrap();
        assert!(
            export::check_target(
                &root,
                &link_to_roughs.join("../out.txt"),
                crate::fs::canonical,
            )
            .is_err()
        );

        let outside_file = outside_dir.join("safe.txt");
        std::fs::write(&outside_file, b"ok").unwrap();
        let leaf_link = root.join("_assets/x.txt");
        symlink(&outside_file, &leaf_link).unwrap();
        assert!(export::check_target(&root, &leaf_link, crate::fs::canonical).is_err());
    }
}

#[test]
fn storyboard_sheet_save_enforces_txt_strips_markup_and_blocks_internal_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("comic-sheet");
    let mut p = Project::create_options(
        &root,
        "Sheet Book",
        Some(ProjectTemplate::Comic),
        Some("en"),
    )
    .unwrap();
    let ch_id = p.binder_tree().unwrap().manuscript.children[0].id.clone();
    let doc = p.doc_read(&ch_id).unwrap();
    let body =
        "## Page — Intro\n\n### Panel\n[wide] Rain.\nREN: **Hold** *on*\\  \n  still here.\n";
    p.doc_write(&ch_id, body, &doc.hash).unwrap();

    assert!(
        p.storyboard_sheet_save(
            &ch_id,
            SheetMode::Lettering,
            false,
            &root.join("_assets/roughs/x"),
        )
        .is_err()
    );
    assert!(
        p.storyboard_sheet_save(
            &ch_id,
            SheetMode::Lettering,
            false,
            &root.join("kalem.yaml"),
        )
        .is_err()
    );

    let out_base = tmp.path().join("chapter-01-lettering");
    let saved = p
        .storyboard_sheet_save(&ch_id, SheetMode::Lettering, false, &out_base)
        .unwrap();
    assert!(saved.ends_with(".txt"));
    let txt = std::fs::read_to_string(&saved).unwrap();
    assert!(txt.contains("REN: Hold on"));
    assert!(txt.contains("still here."));
    assert!(!txt.contains("**Hold**"));
    assert!(!txt.contains("[wide]"));

    let balloons_doc = p.doc_read(&ch_id).unwrap();
    p.doc_write(
        &ch_id,
        "## Page — Intro\n\n### Panel\n[wide] Rain.\nSFX: BOOM\nREN (soft): **Hold** on\nCAPTION: Later.\n",
        &balloons_doc.hash,
    )
    .unwrap();
    let balloons_out = tmp.path().join("chapter-01-balloons");
    let saved_b = p
        .storyboard_sheet_save(&ch_id, SheetMode::Balloons, false, &balloons_out)
        .unwrap();
    let b_txt = std::fs::read_to_string(&saved_b).unwrap();
    assert_eq!(b_txt, "Hold on\n\nLater.");
    assert!(!b_txt.contains("Chapter 1"));
    assert!(!b_txt.contains("PAGE "));
    assert!(!b_txt.contains("PANEL "));

    let balloons_sfx_out = tmp.path().join("chapter-01-balloons-sfx");
    let saved_bs = p
        .storyboard_sheet_save(&ch_id, SheetMode::Balloons, true, &balloons_sfx_out)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&saved_bs).unwrap(),
        "BOOM\n\nHold on\n\nLater."
    );
}

#[test]
fn comic_chapter_create_seeds_single_write_scaffold_and_prose_override_wins() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let mut p = Project::create(&root, "Sym Book").unwrap();
    let ms = p.snapshot().unwrap().tree.manuscript.id;

    let ch = p
        .node_create_meta(
            &ms,
            NodeKind::Doc,
            "Chapter 1",
            None,
            None,
            Some(&MetaPatch {
                doc_type: Some(Some("comic".into())),
                ..Default::default()
            }),
        )
        .unwrap();
    let doc = p.doc_read(&ch.id).unwrap();
    assert_eq!(doc.meta.doc_type.as_deref(), Some("comic"));
    assert_eq!(doc.body, "## Page\n\n### Panel\n\n");

    let folder = p
        .node_create_meta(
            &ms,
            NodeKind::Folder,
            "Arc 1",
            None,
            None,
            Some(&MetaPatch {
                doc_type: Some(Some("comic".into())),
                ..Default::default()
            }),
        )
        .unwrap();
    let prose = p
        .node_create_meta(
            &folder.id,
            NodeKind::Doc,
            "Author Note",
            None,
            None,
            Some(&MetaPatch {
                doc_type: Some(Some("prose".into())),
                ..Default::default()
            }),
        )
        .unwrap();
    let pdoc = p.doc_read(&prose.id).unwrap();
    assert_eq!(pdoc.meta.doc_type.as_deref(), Some("prose"));
    assert_eq!(pdoc.body, "");
}
