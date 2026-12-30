use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::*;
use crate::export::pdf::{self, studio};
use crate::export::web_copy::render_web_copy;
use crate::export::{self, default_preset};
use crate::fs::StdFs;
use crate::import;
use crate::model::{
    ChapterStart, CompileFormat, CompileScope, DocxApplyMode, DocxChangeKind,
    DocxReviewApplyRequest, DocxSceneDecision, DocxSceneMatch, ImportIssueKind, ImportKind,
    InteriorPreset, MetaPatch, NodeKind, PageSize, WebBreakStyle, WebCopyRequest, WebCopyScope,
};
use crate::ooxml::{self, DocxReadOptions};
use crate::project::docx_review::{apply_docx_review, inspect_docx};

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cur = std::io::Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cur);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in entries {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(data).unwrap();
        }
        zw.finish().unwrap();
    }
    cur.into_inner()
}

fn minimal_docx(doc_xml: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let ct = br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;
    let rels = br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    let mut entries: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", ct),
        ("_rels/.rels", rels),
        ("word/document.xml", doc_xml.as_bytes()),
    ];
    entries.extend_from_slice(extra);
    make_zip(&entries)
}

fn wrap_body(inner: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml">
  <w:body>{inner}</w:body>
</w:document>"#
    )
}

#[test]
fn ooxml_rejects_ole2_encrypted_zip_traversal_duplicates_xxe_depth_attrs_and_bomb() {
    let tmp = tempfile::tempdir().unwrap();

    let ole_path = tmp.path().join("legacy.docx");
    let mut ole = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    ole.extend_from_slice(&[0u8; 64]);
    std::fs::write(&ole_path, &ole).unwrap();
    let err = ooxml::read_docx_file(&ole_path, DocxReadOptions::default()).unwrap_err();
    assert!(
        err.to_string().contains("password"),
        "expected legacy_or_encrypted_doc refusal, got: {err}"
    );

    let dir_path = tmp.path().join("folder.docx");
    std::fs::create_dir(&dir_path).unwrap();
    assert!(ooxml::read_docx_file(&dir_path, DocxReadOptions::default()).is_err());

    #[cfg(unix)]
    {
        let target = tmp.path().join("real.docx");
        std::fs::write(
            &target,
            minimal_docx(&wrap_body("<w:p><w:r><w:t>Hi</w:t></w:r></w:p>"), &[]),
        )
        .unwrap();
        let link = tmp.path().join("link.docx");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(ooxml::read_docx_file(&link, DocxReadOptions::default()).is_err());
    }

    let trav = make_zip(&[("../evil.xml", b"boom")]);
    assert!(ooxml::read_docx_bytes(&trav, DocxReadOptions::default()).is_err());

    let mut dup = make_zip(&[
        ("word/document.xml", wrap_body("<w:p/>").as_bytes()),
        ("word/document.xm2", wrap_body("<w:p/>").as_bytes()),
    ]);
    let needle = b"word/document.xm2";
    let repl = b"word/document.xml";
    let mut i = 0;
    while i + needle.len() <= dup.len() {
        if &dup[i..i + needle.len()] == needle {
            dup[i..i + needle.len()].copy_from_slice(repl);
            i += needle.len();
        } else {
            i += 1;
        }
    }
    assert!(ooxml::read_docx_bytes(&dup, DocxReadOptions::default()).is_err());

    let dup_canon = make_zip(&[
        ("word/document.xml", wrap_body("<w:p/>").as_bytes()),
        ("word\\document.xml", wrap_body("<w:p/>").as_bytes()),
    ]);
    assert!(ooxml::read_docx_bytes(&dup_canon, DocxReadOptions::default()).is_err());

    let xxe = minimal_docx(
        r#"<?xml version="1.0"?><!DOCTYPE foo [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>&xxe;</w:t></w:r></w:p></w:body></w:document>"#,
        &[],
    );
    assert!(ooxml::read_docx_bytes(&xxe, DocxReadOptions::default()).is_err());

    let mut deep = String::from(
        r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    );
    for _ in 0..140 {
        deep.push_str("<w:a>");
    }
    for _ in 0..140 {
        deep.push_str("</w:a>");
    }
    deep.push_str("</w:body></w:document>");
    let deep_docx = minimal_docx(&deep, &[]);
    assert!(ooxml::read_docx_bytes(&deep_docx, DocxReadOptions::default()).is_err());

    let mut attrs = String::from("<w:p ");
    for i in 0..70 {
        attrs.push_str(&format!("a{i}=\"1\" "));
    }
    attrs.push_str("/>");
    let attr_docx = minimal_docx(&wrap_body(&attrs), &[]);
    assert!(ooxml::read_docx_bytes(&attr_docx, DocxReadOptions::default()).is_err());

    let mut enc_zip = minimal_docx(&wrap_body("<w:p/>"), &[]);
    enc_zip[6] |= 0x01;
    assert!(ooxml::read_docx_bytes(&enc_zip, DocxReadOptions::default()).is_err());

    let big_payload = vec![b'A'; 17 * 1024 * 1024];
    let bomb = minimal_docx(
        &wrap_body(&format!(
            "<w:p><w:r><w:t>{}</w:t></w:r></w:p>",
            String::from_utf8(big_payload).unwrap()
        )),
        &[],
    );
    assert!(ooxml::read_docx_bytes(&bomb, DocxReadOptions::default()).is_err());

    let mut forged_stream = minimal_docx(
        &wrap_body(&format!(
            "<w:p><w:r><w:t>{}</w:t></w:r></w:p>",
            "B".repeat(200_000)
        )),
        &[],
    );
    let doc_name = b"word/document.xml";
    let mut pos = 0usize;
    while let Some(rel) = forged_stream[pos..]
        .windows(doc_name.len())
        .position(|w| w == doc_name)
    {
        let hit = pos + rel;
        if hit >= 30 && &forged_stream[hit - 30..hit - 26] == b"PK\x03\x04" {
            forged_stream[hit - 8..hit - 4].copy_from_slice(&100u32.to_le_bytes());
        } else if hit >= 46 && &forged_stream[hit - 46..hit - 42] == b"PK\x01\x02" {
            forged_stream[hit - 22..hit - 18].copy_from_slice(&100u32.to_le_bytes());
        }
        pos = hit + doc_name.len();
    }
    assert!(
        ooxml::read_docx_bytes(&forged_stream, DocxReadOptions::default()).is_err(),
        "forged small declared size with larger deflated stream must be rejected"
    );
}

#[test]
fn ooxml_handles_styles_cycle_and_neutralizes_unsafe_hyperlinks() {
    let styles = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:styleId="A"><w:basedOn w:val="B"/></w:style>
  <w:style w:type="paragraph" w:styleId="B"><w:basedOn w:val="A"/></w:style>
</w:styles>"#;
    let doc_rels = br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rBad1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="javascript:alert(1)" TargetMode="External"/>
  <Relationship Id="rBad2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="data:text/html,boom" TargetMode="External"/>
  <Relationship Id="rGood" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://kalem.ink" TargetMode="External"/>
</Relationships>"#;
    let body = wrap_body(
        r#"<w:p><w:pPr><w:pStyle w:val="A"/></w:pPr>
          <w:hyperlink r:id="rBad1"><w:r><w:t>Click1</w:t></w:r></w:hyperlink>
          <w:hyperlink r:id="rBad2"><w:r><w:t>Click2</w:t></w:r></w:hyperlink>
          <w:hyperlink r:id="rGood"><w:r><w:t>Safe</w:t></w:r></w:hyperlink>
        </w:p>"#,
    );
    let bytes = minimal_docx(
        &body,
        &[
            ("word/styles.xml", styles),
            ("word/_rels/document.xml.rels", doc_rels),
        ],
    );
    let parsed = ooxml::read_docx_bytes(&bytes, DocxReadOptions::default()).unwrap();
    let mut used_notes = Vec::new();
    let mut warnings = Vec::new();
    let md = ooxml::md::render_paragraph(
        &parsed.paras[0],
        ooxml::md::RenderMode::CriticMarkup,
        &parsed.comments,
        &std::collections::HashMap::new(),
        &mut used_notes,
        &mut warnings,
    );
    assert!(!md.contains("javascript:"));
    assert!(!md.contains("data:text/html"));
    assert!(md.contains("[Safe](https://kalem.ink/)") || md.contains("[Safe](https://kalem.ink)"));
}

#[test]
fn docx_import_per_h1_split_headingless_warning_and_destination_guard() {
    let tmp = tempfile::tempdir().unwrap();
    let styles = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style>
  <w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:pPr><w:outlineLvl w:val="1"/></w:pPr></w:style>
</w:styles>"#;

    let mut xml = String::new();
    for i in 1..=12 {
        xml.push_str(&format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Chapter {i}</w:t></w:r></w:p>"#
        ));
        if i == 3 {
            xml.push_str(r#"<w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Scene A</w:t></w:r></w:p>"#);
            xml.push_str(r#"<w:p><w:r><w:t>Alpha body.</w:t></w:r></w:p>"#);
            xml.push_str(r#"<w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Scene B</w:t></w:r></w:p>"#);
            xml.push_str(r#"<w:p><w:r><w:t>Beta body.</w:t></w:r></w:p>"#);
        } else {
            xml.push_str(&format!(
                r#"<w:p><w:r><w:t>Body for chapter {i}.</w:t></w:r></w:p>"#
            ));
        }
    }
    let docx_bytes = minimal_docx(&wrap_body(&xml), &[("word/styles.xml", styles)]);
    let src = tmp.path().join("Novel.docx");
    std::fs::write(&src, &docx_bytes).unwrap();
    let dest = tmp.path().join("NovelOut");

    let report = import::import(
        Arc::new(StdFs),
        ImportKind::Docx,
        &src,
        &dest,
        "en",
        &mut |_, _, _| {},
    )
    .unwrap();
    assert_eq!(report.folders, 1);
    assert_eq!(report.docs, 13);

    let proj = open(&dest);
    let tree = proj.snapshot().unwrap().tree;
    assert_eq!(tree.manuscript.children.len(), 12);
    assert_eq!(tree.manuscript.children[0].kind, NodeKind::Doc);
    assert_eq!(tree.manuscript.children[2].kind, NodeKind::Folder);
    assert_eq!(tree.manuscript.children[2].children.len(), 2);

    let competing_file = tmp.path().join("AlreadyAFile");
    std::fs::write(&competing_file, b"keep-me").unwrap();
    let err = import::import(
        Arc::new(StdFs),
        ImportKind::Docx,
        &src,
        &competing_file,
        "en",
        &mut |_, _, _| {},
    )
    .unwrap_err();
    assert!(matches!(err, crate::Error::AlreadyExists(_)));
    assert_eq!(std::fs::read(&competing_file).unwrap(), b"keep-me");
    let leftovers: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(".kalem-import-")
        })
        .collect();
    assert!(leftovers.is_empty(), "leftover staging dirs: {leftovers:?}");

    let plain_docx = minimal_docx(
        &wrap_body(
            r#"<w:p><w:r><w:rPr><w:u w:val="single"/></w:rPr><w:t>Underlined</w:t></w:r></w:p>
               <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        ),
        &[(
            "word/header1.xml",
            br#"<?xml version="1.0"?><w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Header</w:t></w:r></w:p></w:hdr>"#,
        )],
    );
    let plain_src = tmp.path().join("Plain.docx");
    std::fs::write(&plain_src, &plain_docx).unwrap();
    let plain_dest = tmp.path().join("PlainOut");
    let rep2 = import::import(
        Arc::new(StdFs),
        ImportKind::Docx,
        &plain_src,
        &plain_dest,
        "en",
        &mut |_, _, _| {},
    )
    .unwrap();
    let items: Vec<&str> = rep2
        .issues
        .iter()
        .filter(|i| i.kind == ImportIssueKind::Unsupported)
        .map(|i| i.item.as_str())
        .collect();
    assert!(items.contains(&"no_headings"));
    assert!(items.contains(&"underline_as_italic"));
    assert!(items.contains(&"tables"));
    assert!(items.contains(&"headers_footers"));
}

#[test]
fn docx_roundtrip_zero_diff_edits_stale_skip_mismatch_and_history_guard() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let mut p = Project::create(&root, "Roundtrip Book").unwrap();
    let snap = p.snapshot().unwrap();
    let ms = snap.tree.manuscript.id.clone();

    let s1 = p
        .node_create(&ms, NodeKind::Doc, "Opening", None, None)
        .unwrap();
    let s2 = p
        .node_create(&ms, NodeKind::Doc, "Lantern", None, None)
        .unwrap();

    let body1 = "The ferry waited at the dark pier.\n\nMara held the ticket tight.";
    let body2 = "Rain drummed on the wooden roof.\n\n- First item\n- Second item";
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    let h2 = p.doc_read(&s2.id).unwrap().hash;
    p.doc_write(&s1.id, body1, &h1).unwrap();
    p.doc_write(&s2.id, body2, &h2).unwrap();

    let out_docx = tmp.path().join("out.docx");
    let preset = default_preset(CompileFormat::Docx);
    let input = p.compile_input(&preset).unwrap();
    export::compile_to(
        &input,
        &preset,
        &out_docx,
        &StdFs,
        pdf::bundled_fonts(),
        1,
        &mut |_| {},
    )
    .unwrap();

    let (plan_zero, _) = inspect_docx(&p, &out_docx).unwrap();
    assert!(plan_zero.manifest_found);
    assert!(!plan_zero.project_mismatch);
    let total_changes: usize = plan_zero.scenes.iter().map(|s| s.changes.len()).sum();
    assert_eq!(
        total_changes, 0,
        "untouched round-trip must produce 0 false diffs, got: {:?}",
        plan_zero.scenes
    );

    let orig_bytes = std::fs::read(&out_docx).unwrap();
    let edited_bytes = rewrite_docx_document_xml(&orig_bytes, |xml| {
        xml.replace(
            "The ferry waited at the dark pier.",
            "The ferry lingered at the dark pier.",
        )
    });
    let edited_path = tmp.path().join("edited.docx");
    std::fs::write(&edited_path, &edited_bytes).unwrap();

    let (plan, session) = inspect_docx(&p, &edited_path).unwrap();
    assert!(plan.manifest_found);
    let sc1 = plan
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s1.id))
        .unwrap();
    assert_eq!(sc1.match_kind, DocxSceneMatch::Anchored);
    assert_eq!(sc1.changes.len(), 1);
    assert_eq!(sc1.changes[0].kind, DocxChangeKind::UntrackedEdit);

    let req = DocxReviewApplyRequest {
        review_token: plan.review_token.clone(),
        expected_instance: plan.project_instance.clone(),
        decisions: vec![DocxSceneDecision {
            key: sc1.key.clone(),
            mode: DocxApplyMode::ImportAsCriticMarkup,
            included_changes: vec![sc1.changes[0].id.clone()],
            import_as_new: false,
        }],
        accepted_chapter_renames: vec![],
    };
    let no_hist_err = apply_docx_review(&p.shared(), &session, &req).unwrap_err();
    assert!(no_hist_err.to_string().contains("history_required"));

    let repos = tmp.path().join("repos");
    with_history(&mut p, &repos);
    let applied = apply_docx_review(&p.shared(), &session, &req).unwrap();
    assert_eq!(applied.applied_scenes, 1);
    assert_eq!(applied.applied_changes, 1);
    assert!(applied.skipped_stale.is_empty());
    let updated_body = p.doc_read(&s1.id).unwrap().body;
    assert_eq!(
        updated_body,
        "The ferry {~~waited~>lingered~~} at the dark pier.\n\nMara held the ticket tight."
    );

    let (plan2, session2) = inspect_docx(&p, &edited_path).unwrap();
    let cur_h1 = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, "Completely rewritten while reviewing.", &cur_h1)
        .unwrap();
    let sc1_again = plan2
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s1.id))
        .unwrap();
    let stale_ids: Vec<String> = sc1_again
        .changes
        .iter()
        .filter(|c| !c.advisory_only && !c.structural)
        .map(|c| c.id.clone())
        .collect();
    assert!(
        !stale_ids.is_empty(),
        "stale check requires a non-empty change set"
    );
    let req2 = DocxReviewApplyRequest {
        review_token: plan2.review_token.clone(),
        expected_instance: plan2.project_instance.clone(),
        decisions: vec![DocxSceneDecision {
            key: sc1_again.key.clone(),
            mode: DocxApplyMode::ImportAsCriticMarkup,
            included_changes: stale_ids,
            import_as_new: false,
        }],
        accepted_chapter_renames: vec![],
    };
    let res_stale = apply_docx_review(&p.shared(), &session2, &req2).unwrap();
    assert_eq!(res_stale.applied_scenes, 0);
    assert_eq!(res_stale.skipped_stale.len(), 1);

    let root_other = tmp.path().join("other-book");
    let mut p_other = Project::create(&root_other, "Other Book").unwrap();
    let repos_other = tmp.path().join("repos-other");
    with_history(&mut p_other, &repos_other);
    let src_exports = root.join(".kalem/local/docx-exports");
    let dst_exports = root_other.join(".kalem/local/docx-exports");
    std::fs::create_dir_all(&dst_exports).unwrap();
    for entry in std::fs::read_dir(&src_exports).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dst_exports.join(entry.file_name())).unwrap();
    }
    let (plan_mis, session_mis) = inspect_docx(&p_other, &edited_path).unwrap();
    assert!(plan_mis.project_mismatch);
    let unmatched_key = plan_mis.scenes[0].key.clone();
    let req_mis_new = DocxReviewApplyRequest {
        review_token: plan_mis.review_token.clone(),
        expected_instance: plan_mis.project_instance.clone(),
        decisions: vec![DocxSceneDecision {
            key: unmatched_key,
            mode: DocxApplyMode::ImportAsCriticMarkup,
            included_changes: vec![],
            import_as_new: true,
        }],
        accepted_chapter_renames: vec![],
    };
    let created_mis = apply_docx_review(&p_other.shared(), &session_mis, &req_mis_new).unwrap();
    assert_eq!(created_mis.created_scenes.len(), 1);

    let no_bookmarks = rewrite_docx_document_xml(&edited_bytes, |xml| {
        let re_start = regex::Regex::new(r"<w:bookmarkStart[^/>]*/>").unwrap();
        let re_end = regex::Regex::new(r"<w:bookmarkEnd[^/>]*/>").unwrap();
        let s = re_start.replace_all(xml, "");
        re_end.replace_all(&s, "").into_owned()
    });
    let gdocs_path = tmp.path().join("gdocs.docx");
    std::fs::write(&gdocs_path, &no_bookmarks).unwrap();
    let (plan_gdocs, session_gdocs) = inspect_docx(&p, &gdocs_path).unwrap();
    assert!(!plan_gdocs.manifest_found);
    let fb_scene = plan_gdocs
        .scenes
        .iter()
        .find(|s| s.scene_id.is_some())
        .expect("Google Docs fallback must match scene by heading");
    assert!(!fb_scene.can_apply_direct);
    let ch = fb_scene
        .changes
        .first()
        .expect("Google Docs fallback must surface at least one change");
    let bad_direct = DocxReviewApplyRequest {
        review_token: plan_gdocs.review_token.clone(),
        expected_instance: plan_gdocs.project_instance.clone(),
        decisions: vec![DocxSceneDecision {
            key: fb_scene.key.clone(),
            mode: DocxApplyMode::ApplyDirect,
            included_changes: vec![ch.id.clone()],
            import_as_new: false,
        }],
        accepted_chapter_renames: vec![],
    };
    assert!(apply_docx_review(&p.shared(), &session_gdocs, &bad_direct).is_err());
}

#[test]
fn docx_review_paragraph_alignment_insert_delete_and_escaping_safety() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("align-book");
    let mut p = Project::create(&root, "Alignment Book").unwrap();
    let repos = tmp.path().join("align-repos");
    with_history(&mut p, &repos);
    let snap = p.snapshot().unwrap();
    let ms = snap.tree.manuscript.id.clone();

    let s1 = p
        .node_create(&ms, NodeKind::Doc, "Scene One", None, None)
        .unwrap();
    let orig_body = "Alpha paragraph.\n\nBeta paragraph.\n\nGamma paragraph.";
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, orig_body, &h1).unwrap();

    let out_docx = tmp.path().join("align.docx");
    let preset = default_preset(CompileFormat::Docx);
    let input = p.compile_input(&preset).unwrap();
    export::compile_to(
        &input,
        &preset,
        &out_docx,
        &StdFs,
        pdf::bundled_fonts(),
        1,
        &mut |_| {},
    )
    .unwrap();
    let orig_bytes = std::fs::read(&out_docx).unwrap();

    let inserted_bytes = rewrite_docx_document_xml(&orig_bytes, |xml| {
        xml.replace(
            "Alpha paragraph.</w:t></w:r></w:p>",
            "Alpha paragraph.</w:t></w:r></w:p><w:p><w:r><w:t>Inserted bridge.</w:t></w:r></w:p>",
        )
    });
    let inserted_path = tmp.path().join("inserted.docx");
    std::fs::write(&inserted_path, &inserted_bytes).unwrap();
    let (plan_ins, sess_ins) = inspect_docx(&p, &inserted_path).unwrap();
    let sc = plan_ins
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s1.id))
        .unwrap();
    assert_eq!(sc.changes.len(), 1);
    assert_eq!(sc.changes[0].kind, DocxChangeKind::ParagraphInsert);
    let apply_ins = apply_docx_review(
        &p.shared(),
        &sess_ins,
        &DocxReviewApplyRequest {
            review_token: plan_ins.review_token.clone(),
            expected_instance: plan_ins.project_instance.clone(),
            decisions: vec![DocxSceneDecision {
                key: sc.key.clone(),
                mode: DocxApplyMode::ApplyDirect,
                included_changes: vec![sc.changes[0].id.clone()],
                import_as_new: false,
            }],
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(apply_ins.applied_scenes, 1);
    assert_eq!(
        p.doc_read(&s1.id).unwrap().body,
        "Alpha paragraph.\n\nInserted bridge.\n\nBeta paragraph.\n\nGamma paragraph."
    );

    let h_reset = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, orig_body, &h_reset).unwrap();
    let deleted_bytes = rewrite_docx_document_xml(&orig_bytes, |xml| {
        let pos = xml.find("Beta paragraph.").expect("beta present");
        let start = xml[..pos]
            .rfind("<w:p>")
            .or_else(|| xml[..pos].rfind("<w:p "))
            .expect("opening w:p");
        let end = pos + xml[pos..].find("</w:p>").expect("closing w:p") + "</w:p>".len();
        format!("{}{}", &xml[..start], &xml[end..])
    });
    let deleted_path = tmp.path().join("deleted.docx");
    std::fs::write(&deleted_path, &deleted_bytes).unwrap();
    let (plan_del, sess_del) = inspect_docx(&p, &deleted_path).unwrap();
    let sc_del = plan_del
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s1.id))
        .unwrap();
    assert_eq!(sc_del.match_kind, DocxSceneMatch::Anchored);
    assert_eq!(
        sc_del.changes.len(),
        1,
        "removing middle paragraph must produce only 1 ParagraphDelete without shifting Gamma, got {:?}",
        sc_del.changes
    );
    assert_eq!(sc_del.changes[0].kind, DocxChangeKind::ParagraphDelete);
    let del_id = sc_del.changes[0].id.clone();
    apply_docx_review(
        &p.shared(),
        &sess_del,
        &DocxReviewApplyRequest {
            review_token: plan_del.review_token.clone(),
            expected_instance: plan_del.project_instance.clone(),
            decisions: vec![DocxSceneDecision {
                key: sc_del.key.clone(),
                mode: DocxApplyMode::ApplyDirect,
                included_changes: vec![del_id],
                import_as_new: false,
            }],
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(
        p.doc_read(&s1.id).unwrap().body,
        "Alpha paragraph.\n\nGamma paragraph."
    );

    let s_esc = p
        .node_create(&ms, NodeKind::Doc, "Escaping", None, None)
        .unwrap();
    let h_esc = p.doc_read(&s_esc.id).unwrap().hash;
    p.doc_write(&s_esc.id, "Raw [sic] stays safe here.", &h_esc)
        .unwrap();
    let esc_docx = tmp.path().join("esc.docx");
    let esc_input = p.compile_input(&preset).unwrap();
    export::compile_to(
        &esc_input,
        &preset,
        &esc_docx,
        &StdFs,
        pdf::bundled_fonts(),
        2,
        &mut |_| {},
    )
    .unwrap();
    let esc_bytes = std::fs::read(&esc_docx).unwrap();
    let esc_edited = rewrite_docx_document_xml(&esc_bytes, |xml| {
        xml.replace("stays safe here.", "stays very safe here.")
    });
    let esc_edited_path = tmp.path().join("esc-edited.docx");
    std::fs::write(&esc_edited_path, &esc_edited).unwrap();
    let (plan_esc, sess_esc) = inspect_docx(&p, &esc_edited_path).unwrap();
    let sc_esc = plan_esc
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s_esc.id))
        .unwrap();
    assert!(
        !sc_esc.changes.is_empty(),
        "edited [sic] paragraph must produce a change card"
    );
    assert!(
        sc_esc.changes.iter().all(|c| c.lossy && c.reason.is_some()),
        "paragraph with raw [sic] escaping drift must be marked lossy with a reason code"
    );
    let ch = sc_esc.changes.first().expect("at least one lossy change");
    let direct_err = apply_docx_review(
        &p.shared(),
        &sess_esc,
        &DocxReviewApplyRequest {
            review_token: plan_esc.review_token.clone(),
            expected_instance: plan_esc.project_instance.clone(),
            decisions: vec![DocxSceneDecision {
                key: sc_esc.key.clone(),
                mode: DocxApplyMode::ApplyDirect,
                included_changes: vec![ch.id.clone()],
                import_as_new: false,
            }],
            accepted_chapter_renames: vec![],
        },
    );
    assert!(
        direct_err.is_err(),
        "server must reject ApplyDirect on lossy card"
    );
}

#[test]
fn ooxml_raw_xml_comment_lt_budget_and_web_copy_scope_isolation() {
    let comment_bomb = format!("<!--{}--><root/>", "<".repeat(260_000));
    assert!(
        ooxml::xml::parse_xml(comment_bomb.as_bytes(), "word/document.xml").is_err(),
        "raw < inside XML comments must trigger tag budget before roxmltree allocation"
    );

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("web-scope");
    let mut p = Project::create(&root, "Scope Book").unwrap();
    let snap = p.snapshot().unwrap();
    let ms = snap.tree.manuscript.id.clone();
    let s1 = p
        .node_create(&ms, NodeKind::Doc, "Live", None, None)
        .unwrap();
    let s2 = p
        .node_create(&ms, NodeKind::Doc, "Trashed", None, None)
        .unwrap();
    p.doc_set_meta(
        &s1.id,
        &MetaPatch {
            author_note_before: Some(Some("Hello <script>alert(1)</script> reader".into())),
            ..Default::default()
        },
    )
    .unwrap();
    p.node_trash(&s2.id).unwrap();

    let res = export::web_copy::render_web_copy(
        &p,
        &WebCopyRequest {
            scope: WebCopyScope::Scene { id: s1.id.clone() },
            include_title: false,
            include_author_notes: true,
            break_style: WebBreakStyle::Stars,
        },
    )
    .unwrap();
    assert!(!res.html.contains("<script>"));
    assert!(!res.markdown.contains("<script>"));

    let trashed_err = export::web_copy::render_web_copy(
        &p,
        &WebCopyRequest {
            scope: WebCopyScope::Scene { id: s2.id.clone() },
            include_title: false,
            include_author_notes: false,
            break_style: WebBreakStyle::Stars,
        },
    );
    assert!(
        trashed_err.is_err(),
        "trashed scenes must be rejected by Web Copy"
    );
}

#[test]
fn pdf_studio_renders_all_nine_trims_and_bounds_preview_snapshot() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("trims-book");
    let mut p = Project::create(&root, "All Trims").unwrap();
    let snap = p.snapshot().unwrap();
    let ms = snap.tree.manuscript.id.clone();
    for i in 0..20 {
        let s = p
            .node_create(&ms, NodeKind::Doc, &format!("Scene {i}"), None, None)
            .unwrap();
        let h = p.doc_read(&s.id).unwrap().hash;
        p.doc_write(&s.id, "Short opening paragraph for trim check.", &h)
            .unwrap();
    }
    let mut preset = default_preset(CompileFormat::Pdf);
    preset.interior = Some(pdf::preset_defaults(InteriorPreset::Classic));
    let (bounded, truncated) = p
        .compile_preview_input(
            &preset,
            pdf::MAX_PREVIEW_SCENES,
            pdf::MAX_PREVIEW_BODY_BYTES,
        )
        .unwrap();
    assert!(truncated);
    assert_eq!(bounded.bodies.len(), pdf::MAX_PREVIEW_SCENES);

    for trim in [
        PageSize::A5,
        PageSize::A4,
        PageSize::Letter,
        PageSize::Trade,
        PageSize::Kdp5x8,
        PageSize::Kdp525x8,
        PageSize::Kdp55x85,
        PageSize::Id13x19,
        PageSize::Id14x20,
    ] {
        preset.page = trim;
        let (pdf_bytes, pages, _, _, _) =
            pdf::render_preview_pdf(&bounded, &preset, 2, pdf::bundled_fonts()).unwrap();
        assert!(
            pdf_bytes.starts_with(b"%PDF-"),
            "trim {trim:?} must render PDF"
        );
        assert!(pages >= 1);
    }
}

#[test]
fn docx_review_cross_scene_move_cycles_dest_block_and_manifest_exclusions() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("moves-book");
    let mut p = Project::create(&root, "Moves Book").unwrap();
    let repos = tmp.path().join("moves-repos");
    with_history(&mut p, &repos);
    let snap = p.snapshot().unwrap();
    let ms = snap.tree.manuscript.id.clone();

    let s1 = p
        .node_create(&ms, NodeKind::Doc, "Chapter One", None, None)
        .unwrap();
    let s2 = p
        .node_create(&ms, NodeKind::Doc, "Chapter Two", None, None)
        .unwrap();
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    let h2 = p.doc_read(&s2.id).unwrap().hash;
    p.doc_write(&s1.id, "Passage Alpha stays here. Passage One moves.", &h1)
        .unwrap();
    p.doc_write(&s2.id, "Passage Beta stays here. Passage Two moves.", &h2)
        .unwrap();

    let out_docx = tmp.path().join("moves.docx");
    let preset = default_preset(CompileFormat::Docx);
    let input = p.compile_input(&preset).unwrap();
    export::compile_to(
        &input,
        &preset,
        &out_docx,
        &StdFs,
        pdf::bundled_fonts(),
        1,
        &mut |_| {},
    )
    .unwrap();
    let orig_bytes = std::fs::read(&out_docx).unwrap();

    let exports_dir = root.join(".kalem/local/docx-exports");
    assert!(exports_dir.is_dir(), "manifest directory must be created");
    let manifest_name = std::fs::read_dir(&exports_dir)
        .unwrap()
        .flatten()
        .next()
        .unwrap()
        .file_name();
    let manifest_rel = format!(
        ".kalem/local/docx-exports/{}",
        manifest_name.to_string_lossy()
    );
    let _ = p.history_snapshot(Some("after-docx-export")).unwrap();
    {
        let repo = git2::Repository::open(repos.join(format!("{}.git", snap.project.id)))
            .or_else(|_| git2::Repository::open(root.join(".git")))
            .expect("open history git repo");
        let tree = repo.head().unwrap().peel_to_tree().unwrap();
        assert!(
            tree.get_path(std::path::Path::new(&manifest_rel)).is_err(),
            "History must exclude docx-exports manifests"
        );
    }

    let cyclic_bytes = rewrite_docx_document_xml(&orig_bytes, |xml| {
        let step1 = xml.replace(
            "Passage Alpha stays here. Passage One moves.</w:t></w:r>",
            "Passage Alpha stays here. </w:t></w:r><w:moveFromRangeStart w:id=\"901\" w:name=\"m1\"/><w:moveFrom w:id=\"902\" w:author=\"Ed\"><w:r><w:delText>Passage One moves.</w:delText></w:r></w:moveFrom><w:moveFromRangeEnd w:id=\"901\"/><w:moveToRangeStart w:id=\"905\" w:name=\"m2\"/><w:moveTo w:id=\"906\" w:author=\"Ed\"><w:r><w:t>Passage Two moves.</w:t></w:r></w:moveTo><w:moveToRangeEnd w:id=\"905\"/>",
        );
        step1.replace(
            "Passage Beta stays here. Passage Two moves.</w:t></w:r>",
            "Passage Beta stays here. </w:t></w:r><w:moveFromRangeStart w:id=\"903\" w:name=\"m2\"/><w:moveFrom w:id=\"904\" w:author=\"Ed\"><w:r><w:delText>Passage Two moves.</w:delText></w:r></w:moveFrom><w:moveFromRangeEnd w:id=\"903\"/><w:moveToRangeStart w:id=\"907\" w:name=\"m1\"/><w:moveTo w:id=\"908\" w:author=\"Ed\"><w:r><w:t>Passage One moves.</w:t></w:r></w:moveTo><w:moveToRangeEnd w:id=\"907\"/>",
        )
    });
    let cyclic_path = tmp.path().join("cyclic.docx");
    std::fs::write(&cyclic_path, &cyclic_bytes).unwrap();
    let (plan_cyc, sess_cyc) = inspect_docx(&p, &cyclic_path).unwrap();
    let decisions: Vec<DocxSceneDecision> = plan_cyc
        .scenes
        .iter()
        .map(|s| DocxSceneDecision {
            key: s.key.clone(),
            mode: DocxApplyMode::ApplyDirect,
            included_changes: s
                .changes
                .iter()
                .filter(|c| !c.advisory_only && !c.lossy)
                .map(|c| c.id.clone())
                .collect(),
            import_as_new: false,
        })
        .collect();
    let res_cyc = apply_docx_review(
        &p.shared(),
        &sess_cyc,
        &DocxReviewApplyRequest {
            review_token: plan_cyc.review_token.clone(),
            expected_instance: plan_cyc.project_instance.clone(),
            decisions,
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(res_cyc.skipped_cyclic_moves.len(), 2);
    assert_eq!(res_cyc.applied_scenes, 0);
    assert_eq!(
        p.doc_read(&s1.id).unwrap().body,
        "Passage Alpha stays here. Passage One moves."
    );

    let one_way_bytes = rewrite_docx_document_xml(&orig_bytes, |xml| {
        let step1 = xml.replace(
            "Passage Alpha stays here. Passage One moves.</w:t></w:r>",
            "Passage Alpha stays here. </w:t></w:r><w:moveFromRangeStart w:id=\"911\" w:name=\"m3\"/><w:moveFrom w:id=\"912\" w:author=\"Ed\"><w:r><w:delText>Passage One moves.</w:delText></w:r></w:moveFrom><w:moveFromRangeEnd w:id=\"911\"/>",
        );
        step1.replace(
            "Passage Beta stays here. Passage Two moves.</w:t></w:r>",
            "Passage Beta stays here. Passage Two moves. </w:t></w:r><w:moveToRangeStart w:id=\"913\" w:name=\"m3\"/><w:moveTo w:id=\"914\" w:author=\"Ed\"><w:r><w:t>Passage One moves.</w:t></w:r></w:moveTo><w:moveToRangeEnd w:id=\"913\"/>",
        )
    });
    let one_way_path = tmp.path().join("one-way.docx");
    std::fs::write(&one_way_path, &one_way_bytes).unwrap();
    let (plan_mv, sess_mv) = inspect_docx(&p, &one_way_path).unwrap();
    let mv_cards: Vec<&crate::model::DocxChangeItem> = plan_mv
        .scenes
        .iter()
        .flat_map(|s| s.changes.iter())
        .filter(|c| c.kind == DocxChangeKind::Move && !c.advisory_only)
        .collect();
    assert_eq!(
        mv_cards.len(),
        2,
        "valid one-way cross-scene move must pair into 2 non-advisory Move cards"
    );
    assert!(mv_cards.iter().all(|c| c.move_peer_scene_id.is_some()));
    let h2_live = p.doc_read(&s2.id).unwrap().hash;
    p.doc_write(&s2.id, "Destination modified before apply.", &h2_live)
        .unwrap();
    let decisions_mv: Vec<DocxSceneDecision> = plan_mv
        .scenes
        .iter()
        .map(|s| DocxSceneDecision {
            key: s.key.clone(),
            mode: DocxApplyMode::ApplyDirect,
            included_changes: s
                .changes
                .iter()
                .filter(|c| !c.advisory_only && !c.lossy)
                .map(|c| c.id.clone())
                .collect(),
            import_as_new: false,
        })
        .collect();
    let res_mv = apply_docx_review(
        &p.shared(),
        &sess_mv,
        &DocxReviewApplyRequest {
            review_token: plan_mv.review_token.clone(),
            expected_instance: plan_mv.project_instance.clone(),
            decisions: decisions_mv,
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(res_mv.applied_scenes, 0);
    assert_eq!(
        p.doc_read(&s1.id).unwrap().body,
        "Passage Alpha stays here. Passage One moves.",
        "source prose must never be deleted when destination did not land"
    );
}

fn rewrite_docx_document_xml(bytes: &[u8], f: impl Fn(&str) -> String) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let name = entry.name().to_string();
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut buf).unwrap();
        if name == "word/document.xml" {
            let text = String::from_utf8(buf).unwrap();
            buf = f(&text).into_bytes();
        }
        entries.push((name, buf));
    }
    let refs: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    make_zip(&refs)
}

#[test]
fn author_notes_validation_and_web_copy_render() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("webbook");
    let mut p = Project::create(&root, "Serial Novel").unwrap();
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();

    let ch = p
        .node_create(&ms, NodeKind::Folder, "Chapter 1: Dusk", None, None)
        .unwrap();
    let s1 = p
        .node_create(&ch.id, NodeKind::Doc, "Pier", None, None)
        .unwrap();
    let s2 = p
        .node_create(&ch.id, NodeKind::Doc, "Boat", None, None)
        .unwrap();
    let s_excl = p
        .node_create(&ch.id, NodeKind::Doc, "Scratch", None, None)
        .unwrap();

    let h1 = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(
        &s1.id,
        "Hello *world* {++soon++}{>>private note<<} [bad](javascript:alert(1)) [ok](https://kalem.ink).",
        &h1,
    )
    .unwrap();
    let h2 = p.doc_read(&s2.id).unwrap().hash;
    p.doc_write(&s2.id, "Second scene body.", &h2).unwrap();
    let h3 = p.doc_read(&s_excl.id).unwrap().hash;
    p.doc_write(&s_excl.id, "Should not appear.", &h3).unwrap();

    p.doc_set_meta(
        &s_excl.id,
        &MetaPatch {
            compile: Some(Some(false)),
            ..Default::default()
        },
    )
    .unwrap();

    assert!(
        p.doc_set_meta(
            &ch.id,
            &MetaPatch {
                author_note_before: Some(Some("Not allowed on folder".into())),
                ..Default::default()
            }
        )
        .is_err()
    );

    let too_long = "x".repeat(4001);
    assert!(
        p.doc_set_meta(
            &s1.id,
            &MetaPatch {
                author_note_before: Some(Some(too_long)),
                ..Default::default()
            }
        )
        .is_err()
    );

    let words_before = p.snapshot().unwrap().tree.manuscript.counts.words;
    let meta = p
        .doc_set_meta(
            &s1.id,
            &MetaPatch {
                author_note_before: Some(Some(
                    "Read with *tea* [link](javascript:void(0)).".into(),
                )),
                author_note_after: Some(Some("Next chapter Friday!".into())),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        meta.author_note_before.as_deref(),
        Some("Read with *tea* [link](javascript:void(0)).")
    );
    assert_eq!(
        meta.author_note_after.as_deref(),
        Some("Next chapter Friday!")
    );
    assert_eq!(
        p.snapshot().unwrap().tree.manuscript.counts.words,
        words_before
    );

    p.doc_set_meta(
        &s2.id,
        &MetaPatch {
            author_note_after: Some(Some("Second after note.".into())),
            ..Default::default()
        },
    )
    .unwrap();

    let res = render_web_copy(
        &p,
        &WebCopyRequest {
            scope: WebCopyScope::Folder { id: ch.id.clone() },
            include_title: true,
            include_author_notes: true,
            break_style: WebBreakStyle::Stars,
        },
    )
    .unwrap();
    assert_eq!(res.title, "Chapter 1: Dusk");
    assert_eq!(res.scenes, 2);
    assert_eq!(res.excluded_scenes, 1);
    assert_eq!(res.pending_suggestions, 1);
    assert_eq!(res.notes_joined_before, 1);
    assert_eq!(res.notes_joined_after, 2);
    assert!(res.html.contains("<p align=\"center\">* * *</p>"));
    assert!(!res.html.contains("private note"));
    assert!(!res.html.contains("Should not appear"));
    assert!(!res.html.contains("javascript:"));
    assert!(res.html.contains("https://kalem.ink"));
    assert!(res.markdown.contains("Second scene body."));
}

#[test]
fn pdf_studio_all_trims_presets_validation_gutter_and_preview_caps() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("studio-book");
    let mut p = Project::create(&root, "Studio Novel").unwrap();
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();
    let ch1 = p
        .node_create(&ms, NodeKind::Folder, "Chapter One", None, None)
        .unwrap();
    let s1 = p
        .node_create(&ch1.id, NodeKind::Doc, "Opening", None, None)
        .unwrap();
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(
        &s1.id,
        "Lanterns flickered above the quiet pier while the ferry arrived.\n\n* * *\n\n\"Don't drop the lamp,\" she whispered.",
        &h1,
    )
    .unwrap();
    let ch2 = p
        .node_create(&ms, NodeKind::Folder, "Chapter Two", None, None)
        .unwrap();
    let s2 = p
        .node_create(&ch2.id, NodeKind::Doc, "Harbour", None, None)
        .unwrap();
    let h2 = p.doc_read(&s2.id).unwrap().hash;
    p.doc_write(&s2.id, "Berjalan perlahan di tepi pelabuhan malam.", &h2)
        .unwrap();

    let all_trims = [
        PageSize::A5,
        PageSize::A4,
        PageSize::Letter,
        PageSize::Trade,
        PageSize::Kdp5x8,
        PageSize::Kdp525x8,
        PageSize::Kdp55x85,
        PageSize::Id13x19,
        PageSize::Id14x20,
    ];
    let all_presets = [
        InteriorPreset::Classic,
        InteriorPreset::Modern,
        InteriorPreset::Trade,
        InteriorPreset::Serial,
        InteriorPreset::Essay,
    ];

    for trim in all_trims {
        let interior = studio::preset_defaults(InteriorPreset::Classic);
        assert!(studio::validate_interior(&interior, trim).is_ok());
        let mut bad = interior.clone();
        bad.inside_mm = 90;
        bad.outside_mm = 90;
        assert!(studio::validate_interior(&bad, trim).is_err());
    }

    let mut cfg = p.compile_config().unwrap();
    let docx_preset = cfg
        .presets
        .iter_mut()
        .find(|pr| pr.format == CompileFormat::Docx)
        .unwrap();
    docx_preset.page = PageSize::Kdp5x8;
    assert!(p.compile_config_set(&cfg).is_err());

    let fonts = pdf::bundled_fonts();
    for preset_kind in all_presets {
        let mut preset = default_preset(CompileFormat::Pdf);
        preset.page = PageSize::Kdp5x8;
        preset.interior = Some(studio::preset_defaults(preset_kind));
        let out_pdf = tmp.path().join(format!("{preset_kind:?}.pdf"));
        let input = p.compile_input(&preset).unwrap();
        let res =
            export::compile_to(&input, &preset, &out_pdf, &StdFs, fonts, 1, &mut |_| {}).unwrap();
        assert!(res.bytes > 1000);
        let raw = std::fs::read(&out_pdf).unwrap();
        assert!(raw.starts_with(b"%PDF-"));
    }

    let mut recto_preset = default_preset(CompileFormat::Pdf);
    recto_preset.page = PageSize::Id13x19;
    let mut interior = studio::preset_defaults(InteriorPreset::Classic);
    interior.chapter_start = ChapterStart::Recto;
    interior.inside_mm = 10;
    recto_preset.interior = Some(interior.clone());
    let recto_input = p.compile_input(&recto_preset).unwrap();
    let (pdf_bytes, pages, est, truncated, _warnings) =
        studio::render_preview_pdf(&recto_input, &recto_preset, 4, fonts).unwrap();
    assert!(pdf_bytes.starts_with(b"%PDF-"));
    assert_eq!(pages, 4);
    assert!(
        est >= 5,
        "recto chapter start must insert blank verso page(s), got est={est}"
    );
    assert!(truncated);

    let (pdf_full, pages_full, est_full, truncated_full, _) =
        studio::render_preview_pdf(&recto_input, &recto_preset, 12, fonts).unwrap();
    assert!(pdf_full.starts_with(b"%PDF-"));
    assert_eq!(pages_full, est_full);
    assert!(!truncated_full);

    assert!(studio::kdp_gutter_warning(&interior, PageSize::Kdp5x8, 200).is_some());
    assert!(studio::kdp_gutter_warning(&interior, PageSize::A5, 200).is_none());

    let mut huge_input = recto_input.clone();
    huge_input.plan.items.clear();
    huge_input.bodies.clear();
    let big_body = "a ".repeat(20_000);
    let mut doc_ids = Vec::new();
    for i in 0..24 {
        let id = format!("sc{i:02}");
        doc_ids.push(id.clone());
        huge_input.bodies.insert(id.clone(), big_body.clone());
        huge_input.titles.insert(id.clone(), format!("Scene {i}"));
        huge_input
            .paths
            .insert(id, format!("manuscript/s{i:02}.md"));
    }
    huge_input
        .plan
        .items
        .push(export::ir::PlanItem::Chapter(export::ir::PlanChapter {
            title: Some("Huge".into()),
            docs: doc_ids,
        }));
    let (capped, was_trunc) = studio::truncate_input_for_preview(&huge_input);
    assert!(was_trunc);
    assert!(capped.bodies.len() <= studio::MAX_PREVIEW_SCENES);
    let _ = Path::new("");
    let _ = CompileScope::Manuscript;
}
