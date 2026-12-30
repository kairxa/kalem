use std::collections::BTreeMap;
use std::io::Write;

use super::*;
use crate::export::ir::{Block, Book, Chapter, Division, ImageData, Inline, Note, Scene};
use crate::export::pdf::studio;
use crate::export::web_copy::render_web_copy;
use crate::export::{self, default_preset};
use crate::fs::StdFs;
use crate::import;
use crate::model::{
    CompileFormat, DocxChangeKind, DocxReviewApplyRequest, DocxReviewPlan, DocxSceneDecision,
    ImportIssueKind, ImportKind, NodeKind, WebBreakStyle, WebCopyRequest, WebCopyScope,
};
use crate::ooxml::{DocxReadOptions, read_docx_file};
use crate::project::docx_review::{apply_docx_review, inspect_docx};

fn default_decisions(plan: &DocxReviewPlan) -> Vec<DocxSceneDecision> {
    plan.scenes
        .iter()
        .map(|s| DocxSceneDecision {
            key: s.key.clone(),
            mode: s.default_mode,
            included_changes: s
                .changes
                .iter()
                .filter(|c| c.default_included)
                .map(|c| c.id.clone())
                .collect(),
            import_as_new: false,
        })
        .collect()
}

fn export_docx(p: &mut Project, out: &Path) -> Vec<u8> {
    let preset = default_preset(CompileFormat::Docx);
    let input = p.compile_input(&preset).unwrap();
    let fonts = crate::export::pdf::bundled_fonts();
    export::compile_to(&input, &preset, out, &StdFs, fonts, 1, &mut |_| {}).unwrap();
    std::fs::read(out).unwrap()
}

fn rewrite_docx_parts(
    bytes: &[u8],
    f: impl Fn(&str, Vec<u8>) -> Vec<u8>,
    extra: &[(&str, &[u8])],
) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let name = entry.name().to_string();
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut buf).unwrap();
        buf = f(&name, buf);
        entries.push((name, buf));
    }
    for (name, data) in extra {
        entries.retain(|(n, _)| n != *name);
        entries.push(((*name).to_string(), data.to_vec()));
    }
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut out);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in entries {
            zw.start_file(name, opts).unwrap();
            zw.write_all(&data).unwrap();
        }
        zw.finish().unwrap();
    }
    out.into_inner()
}

fn add_comments_rel(rels: &str) -> String {
    if rels.contains("relationships/comments") {
        return rels.to_string();
    }
    rels.replace(
        "</Relationships>",
        r#"<Relationship Id="rIdComments99" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/></Relationships>"#,
    )
}

fn replace_paragraph_containing(xml: &str, needle: &str, replacement: &str) -> String {
    let pos = xml.find(needle).unwrap();
    let p_start = xml[..pos]
        .rfind("<w:p>")
        .into_iter()
        .chain(xml[..pos].rfind("<w:p "))
        .max()
        .unwrap();
    let p_end = pos + xml[pos..].find("</w:p>").unwrap() + "</w:p>".len();
    format!("{}{}{}", &xml[..p_start], replacement, &xml[p_end..])
}

fn replace_paragraph_preserving_bookmarks(xml: &str, needle: &str, inner_runs: &str) -> String {
    let pos = xml.find(needle).unwrap();
    let p_start = xml[..pos]
        .rfind("<w:p>")
        .into_iter()
        .chain(xml[..pos].rfind("<w:p "))
        .max()
        .unwrap();
    let p_end = pos + xml[pos..].find("</w:p>").unwrap() + "</w:p>".len();
    let para_xml = &xml[p_start..p_end];
    let re_s = regex::Regex::new(r"<w:bookmarkStart[^/>]*/>").unwrap();
    let re_e = regex::Regex::new(r"<w:bookmarkEnd[^/>]*/>").unwrap();
    let starts: String = re_s.find_iter(para_xml).map(|m| m.as_str()).collect();
    let ends: String = re_e.find_iter(para_xml).map(|m| m.as_str()).collect();
    format!(
        "{}<w:p>{starts}{inner_runs}{ends}</w:p>{}",
        &xml[..p_start],
        &xml[p_end..]
    )
}

#[test]
fn opus_b1_tracked_para_delete_plus_insert_preserves_next_paragraph() {
    let tmp = TempDir::new().unwrap();
    let mut p = Project::create(&tmp.path().join("book"), "Opus B1").unwrap();
    with_history(&mut p, &tmp.path().join("repos"));
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();
    let s1 = p.node_create(&ms, NodeKind::Doc, "S1", None, None).unwrap();
    let h = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, "Alpha line.\n\nBeta line.\n\nGamma line.", &h)
        .unwrap();

    let orig = export_docx(&mut p, &tmp.path().join("base.docx"));
    let edited = rewrite_docx_parts(
        &orig,
        |name, buf| {
            if name == "word/document.xml" {
                let xml = String::from_utf8(buf).unwrap();
                let rep = concat!(
                    r#"<w:p><w:pPr><w:rPr><w:del w:id="10" w:author="Ed"/></w:rPr></w:pPr>"#,
                    r#"<w:del w:id="11" w:author="Ed"><w:r><w:delText>Beta line.</w:delText></w:r></w:del></w:p>"#,
                    r#"<w:p><w:pPr><w:rPr><w:ins w:id="12" w:author="Ed"/></w:rPr></w:pPr>"#,
                    r#"<w:ins w:id="13" w:author="Ed"><w:r><w:t>New line.</w:t></w:r></w:ins></w:p>"#,
                );
                replace_paragraph_containing(&xml, "Beta line.", rep).into_bytes()
            } else {
                buf
            }
        },
        &[],
    );
    let path = tmp.path().join("ed.docx");
    std::fs::write(&path, &edited).unwrap();

    let (plan, sess) = inspect_docx(&p, &path).unwrap();
    let sc = plan
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s1.id))
        .unwrap();
    assert!(
        sc.changes
            .iter()
            .any(|c| c.kind == DocxChangeKind::ParagraphDelete),
        "expected ParagraphDelete card, got: {:?}",
        sc.changes
    );
    assert!(
        sc.changes
            .iter()
            .any(|c| c.kind == DocxChangeKind::ParagraphInsert),
        "expected ParagraphInsert card, got: {:?}",
        sc.changes
    );
    assert!(
        !sc.changes
            .iter()
            .any(|c| c.kind == DocxChangeKind::ParagraphMerge),
        "must not emit ParagraphMerge for deleted+replaced paragraph"
    );

    apply_docx_review(
        &p.shared(),
        &sess,
        &DocxReviewApplyRequest {
            review_token: plan.review_token.clone(),
            expected_instance: plan.project_instance.clone(),
            decisions: default_decisions(&plan),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(
        p.doc_read(&s1.id).unwrap().body,
        "Alpha line.\n\nNew line.\n\nGamma line."
    );
}

#[test]
fn opus_b1_two_consecutive_tracked_para_deletes_mid_scene() {
    let tmp = TempDir::new().unwrap();
    let mut p = Project::create(&tmp.path().join("book"), "Opus B1 Two").unwrap();
    with_history(&mut p, &tmp.path().join("repos"));
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();
    let s1 = p.node_create(&ms, NodeKind::Doc, "S1", None, None).unwrap();
    let h = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(
        &s1.id,
        "Alpha line.\n\nBeta line.\n\nGamma line.\n\nDelta line.",
        &h,
    )
    .unwrap();

    let orig = export_docx(&mut p, &tmp.path().join("base.docx"));
    let edited = rewrite_docx_parts(
        &orig,
        |name, buf| {
            if name == "word/document.xml" {
                let xml = String::from_utf8(buf).unwrap();
                let xml = replace_paragraph_containing(
                    &xml,
                    "Beta line.",
                    r#"<w:p><w:pPr><w:rPr><w:del w:id="20" w:author="Ed"/></w:rPr></w:pPr><w:del w:id="21" w:author="Ed"><w:r><w:delText>Beta line.</w:delText></w:r></w:del></w:p>"#,
                );
                replace_paragraph_containing(
                    &xml,
                    "Gamma line.",
                    r#"<w:p><w:pPr><w:rPr><w:del w:id="22" w:author="Ed"/></w:rPr></w:pPr><w:del w:id="23" w:author="Ed"><w:r><w:delText>Gamma line.</w:delText></w:r></w:del></w:p>"#,
                )
                .into_bytes()
            } else {
                buf
            }
        },
        &[],
    );
    let path = tmp.path().join("ed.docx");
    std::fs::write(&path, &edited).unwrap();

    let (plan, sess) = inspect_docx(&p, &path).unwrap();
    let sc = plan
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s1.id))
        .unwrap();
    assert_eq!(
        sc.changes
            .iter()
            .filter(|c| c.kind == DocxChangeKind::ParagraphDelete)
            .count(),
        2
    );

    apply_docx_review(
        &p.shared(),
        &sess,
        &DocxReviewApplyRequest {
            review_token: plan.review_token.clone(),
            expected_instance: plan.project_instance.clone(),
            decisions: default_decisions(&plan),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(
        p.doc_read(&s1.id).unwrap().body,
        "Alpha line.\n\nDelta line."
    );
}

#[test]
fn opus_b2_untracked_rewrite_of_middle_para_into_two_paragraphs() {
    let tmp = TempDir::new().unwrap();
    let mut p = Project::create(&tmp.path().join("book"), "Opus B2").unwrap();
    with_history(&mut p, &tmp.path().join("repos"));
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();
    let s1 = p.node_create(&ms, NodeKind::Doc, "S1", None, None).unwrap();
    let h = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(
        &s1.id,
        "Alpha stays.\n\nOriginal middle sentence.\n\nGamma stays.",
        &h,
    )
    .unwrap();

    let orig = export_docx(&mut p, &tmp.path().join("base.docx"));
    let edited = rewrite_docx_parts(
        &orig,
        |name, buf| {
            if name == "word/document.xml" {
                let xml = String::from_utf8(buf).unwrap();
                replace_paragraph_containing(
                    &xml,
                    "Original middle sentence.",
                    "<w:p><w:r><w:t>Completely fresh paragraph one.</w:t></w:r></w:p><w:p><w:r><w:t>Brand new paragraph two.</w:t></w:r></w:p>",
                )
                .into_bytes()
            } else {
                buf
            }
        },
        &[],
    );
    let path = tmp.path().join("ed.docx");
    std::fs::write(&path, &edited).unwrap();

    let (plan, sess) = inspect_docx(&p, &path).unwrap();
    apply_docx_review(
        &p.shared(),
        &sess,
        &DocxReviewApplyRequest {
            review_token: plan.review_token.clone(),
            expected_instance: plan.project_instance.clone(),
            decisions: default_decisions(&plan),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(
        p.doc_read(&s1.id).unwrap().body,
        "Alpha stays.\n\nCompletely fresh paragraph one.\n\nBrand new paragraph two.\n\nGamma stays."
    );
}

#[test]
fn opus_b3_word_comment_inside_sentence_comment_no_duplication() {
    let tmp = TempDir::new().unwrap();
    let mut p = Project::create(&tmp.path().join("book"), "Opus B3").unwrap();
    with_history(&mut p, &tmp.path().join("repos"));
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();
    let s1 = p.node_create(&ms, NodeKind::Doc, "S1", None, None).unwrap();
    let h = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, "The ferry waited at the pier.", &h)
        .unwrap();

    let orig = export_docx(&mut p, &tmp.path().join("base.docx"));
    let comments_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:comment w:id="1" w:author="Ed"><w:p><w:r><w:t>Check pacing</w:t></w:r></w:p></w:comment>
  <w:comment w:id="2" w:author="Ed"><w:p><w:r><w:t>Wrong boat</w:t></w:r></w:p></w:comment>
</w:comments>"#;
    let edited = rewrite_docx_parts(
        &orig,
        |name, buf| match name {
            "word/_rels/document.xml.rels" => {
                add_comments_rel(&String::from_utf8(buf).unwrap()).into_bytes()
            }
            "word/document.xml" => {
                let xml = String::from_utf8(buf).unwrap();
                replace_paragraph_preserving_bookmarks(
                    &xml,
                    "The ferry waited at the pier.",
                    concat!(
                        r#"<w:commentRangeStart w:id="1"/>"#,
                        r#"<w:r><w:t xml:space="preserve">The </w:t></w:r>"#,
                        r#"<w:commentRangeStart w:id="2"/>"#,
                        r#"<w:r><w:t>ferry</w:t></w:r>"#,
                        r#"<w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r>"#,
                        r#"<w:r><w:t xml:space="preserve"> waited at the pier.</w:t></w:r>"#,
                        r#"<w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r>"#,
                    ),
                )
                .into_bytes()
            }
            _ => buf,
        },
        &[("word/comments.xml", comments_xml)],
    );
    let path = tmp.path().join("ed.docx");
    std::fs::write(&path, &edited).unwrap();

    let (plan, sess) = inspect_docx(&p, &path).unwrap();
    apply_docx_review(
        &p.shared(),
        &sess,
        &DocxReviewApplyRequest {
            review_token: plan.review_token.clone(),
            expected_instance: plan.project_instance.clone(),
            decisions: default_decisions(&plan),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    let body = p.doc_read(&s1.id).unwrap().body;
    assert_eq!(
        body,
        "The {==ferry==}{>>Ed: Wrong boat<<} waited at the pier. {>>Ed: Check pacing<<}"
    );
}

#[test]
fn opus_b4_range_and_point_comments_on_writer_edited_paragraph() {
    let tmp = TempDir::new().unwrap();
    let mut p = Project::create(&tmp.path().join("book"), "Opus B4").unwrap();
    with_history(&mut p, &tmp.path().join("repos"));
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();
    let s1 = p.node_create(&ms, NodeKind::Doc, "S1", None, None).unwrap();
    let h = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, "The ferry waited at the pier.", &h)
        .unwrap();

    let orig = export_docx(&mut p, &tmp.path().join("base.docx"));
    let h2 = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, "At dawn, the ferry waited at the pier.", &h2)
        .unwrap();

    let comments_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:comment w:id="1" w:author="Ed"><w:p><w:r><w:t>Point note</w:t></w:r></w:p></w:comment>
  <w:comment w:id="2" w:author="Ed"><w:p><w:r><w:t>Boat note</w:t></w:r></w:p></w:comment>
</w:comments>"#;
    let edited = rewrite_docx_parts(
        &orig,
        |name, buf| match name {
            "word/_rels/document.xml.rels" => {
                add_comments_rel(&String::from_utf8(buf).unwrap()).into_bytes()
            }
            "word/document.xml" => {
                let xml = String::from_utf8(buf).unwrap();
                replace_paragraph_preserving_bookmarks(
                    &xml,
                    "The ferry waited at the pier.",
                    concat!(
                        r#"<w:r><w:t xml:space="preserve">The </w:t></w:r>"#,
                        r#"<w:r><w:commentReference w:id="1"/></w:r>"#,
                        r#"<w:commentRangeStart w:id="2"/>"#,
                        r#"<w:r><w:t>ferry</w:t></w:r>"#,
                        r#"<w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r>"#,
                        r#"<w:r><w:t xml:space="preserve"> waited at the pier.</w:t></w:r>"#,
                    ),
                )
                .into_bytes()
            }
            _ => buf,
        },
        &[("word/comments.xml", comments_xml)],
    );
    let path = tmp.path().join("ed.docx");
    std::fs::write(&path, &edited).unwrap();

    let (plan, sess) = inspect_docx(&p, &path).unwrap();
    apply_docx_review(
        &p.shared(),
        &sess,
        &DocxReviewApplyRequest {
            review_token: plan.review_token.clone(),
            expected_instance: plan.project_instance.clone(),
            decisions: default_decisions(&plan),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    let body = p.doc_read(&s1.id).unwrap().body;
    assert!(
        body.starts_with("At dawn, the {==ferry==}{>>Ed: Boat note<<} waited at the pier."),
        "range comment must relocate cleanly to 'ferry' and never split 'At dawn', got: {body}"
    );
    assert!(
        body.ends_with("{>>Ed: Point note<<}"),
        "point comment on writer-edited paragraph must land at paragraph end, got: {body}"
    );
}

#[test]
fn astra_forged_zip_header_17mib_streaming_overrun_rejected() {
    let tmp = TempDir::new().unwrap();
    let mut payload = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>"#,
    );
    payload.push_str(&"A".repeat(17 * 1024 * 1024));
    payload.push_str("</w:t></w:r></w:p></w:body></w:document>");

    let mut raw = std::io::Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut raw);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zw.start_file("word/document.xml", opts).unwrap();
        zw.write_all(payload.as_bytes()).unwrap();
        zw.finish().unwrap();
    }
    let mut bytes = raw.into_inner();

    let forged_size: u32 = 100;
    let lfh_sig = [0x50u8, 0x4b, 0x03, 0x04];
    let lfh_pos = bytes.windows(4).position(|w| w == lfh_sig).unwrap();
    bytes[lfh_pos + 22..lfh_pos + 26].copy_from_slice(&forged_size.to_le_bytes());

    let cd_sig = [0x50u8, 0x4b, 0x01, 0x02];
    let cd_pos = bytes.windows(4).position(|w| w == cd_sig).unwrap();
    bytes[cd_pos + 24..cd_pos + 28].copy_from_slice(&forged_size.to_le_bytes());

    let path = tmp.path().join("forged-17m.docx");
    std::fs::write(&path, &bytes).unwrap();
    let err = read_docx_file(&path, DocxReadOptions { load_media: false }).unwrap_err();
    assert!(
        err.to_string().contains("decompressed size exceeds limit"),
        "forged 17 MiB streaming overrun must fail with streaming limit error, got: {err}"
    );
}

#[test]
fn astra_comment_expansion_and_fallback_heading_budget_enforced() {
    let tmp = TempDir::new().unwrap();
    let mut p = Project::create(&tmp.path().join("book"), "Budget Test").unwrap();
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();
    for i in 0..40 {
        let s = p
            .node_create(&ms, NodeKind::Doc, &format!("S{i}"), None, None)
            .unwrap();
        let h = p.doc_read(&s.id).unwrap().hash;
        p.doc_write(&s.id, &format!("Short scene {i}."), &h)
            .unwrap();
    }

    let big_heading = "H".repeat(40_000);
    let mut doc_xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    );
    doc_xml.push_str(&format!(
        r#"<w:p><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:r><w:t>{big_heading}</w:t></w:r></w:p>"#
    ));
    for i in 0..900 {
        doc_xml.push_str(&format!(
            r#"<w:p><w:r><w:t>Scene chunk {i}</w:t></w:r></w:p><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>* * *</w:t></w:r></w:p>"#
        ));
    }
    doc_xml.push_str("</w:body></w:document>");

    let mut raw = std::io::Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut raw);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("word/document.xml", opts).unwrap();
        zw.write_all(doc_xml.as_bytes()).unwrap();
        zw.finish().unwrap();
    }
    let path = tmp.path().join("heading-breaks.docx");
    std::fs::write(&path, raw.into_inner()).unwrap();
    let heading_err = inspect_docx(&p, &path).unwrap_err();
    assert!(
        heading_err.to_string().contains("32 MB"),
        "repeated unmatched huge heading titles must trip OutputBudget, got: {heading_err}"
    );

    let orig = export_docx(&mut p, &tmp.path().join("base.docx"));
    let big_comment = "C".repeat(30_000);
    let mut comments_xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    );
    let mut refs_xml = String::new();
    for i in 1..=16 {
        comments_xml.push_str(&format!(
            r#"<w:comment w:id="{i}" w:author="Ed"><w:p><w:r><w:t>{big_comment}</w:t></w:r></w:p></w:comment>"#
        ));
        refs_xml.push_str(&format!(r#"<w:r><w:commentReference w:id="{i}"/></w:r>"#));
    }
    comments_xml.push_str("</w:comments>");
    assert!(
        comments_xml.len() < 1024 * 1024,
        "fixture comments.xml must stay well under the 4 MiB part cap"
    );
    let bomb = rewrite_docx_parts(
        &orig,
        |name, buf| match name {
            "word/_rels/document.xml.rels" => {
                add_comments_rel(&String::from_utf8(buf).unwrap()).into_bytes()
            }
            "word/document.xml" => {
                let mut xml = String::from_utf8(buf).unwrap();
                for i in 0..40 {
                    xml = xml.replace(
                        &format!("Short scene {i}.</w:t></w:r>"),
                        &format!("Short scene {i}.</w:t></w:r>{refs_xml}"),
                    );
                }
                xml.into_bytes()
            }
            _ => buf,
        },
        &[("word/comments.xml", comments_xml.as_bytes())],
    );
    let bomb_path = tmp.path().join("comment-bomb.docx");
    std::fs::write(&bomb_path, &bomb).unwrap();
    let bomb_err = inspect_docx(&p, &bomb_path).unwrap_err();
    assert!(
        bomb_err.to_string().contains("32 MB"),
        "repeated comment expansion under 4 MiB XML cap must trip OutputBudget, got: {bomb_err}"
    );
}

#[test]
fn astra_studio_cap_book_retains_nested_and_footnote_images() {
    let mut assets = BTreeMap::new();
    let img = |name: &str| {
        (
            name.to_string(),
            ImageData {
                file: name.to_string(),
                bytes: vec![1, 2, 3, 4],
                mime: "image/png",
                width: 100,
                height: 100,
            },
        )
    };
    assets.insert("nested.png".into(), img("nested.png").1);
    assets.insert("foot.png".into(), img("foot.png").1);
    assets.insert("unused.png".into(), img("unused.png").1);

    let mut book = Book {
        id: "book1".into(),
        title: "Book".into(),
        author: Some("Author".into()),
        lang: "en".into(),
        title_page: false,
        chapter_level: 1,
        divisions: vec![Division::Chapter(Chapter {
            title: Some("Ch 1".into()),
            scenes: vec![Scene {
                id: "s1".into(),
                source_hash: "h".into(),
                blocks: vec![
                    Block::Para {
                        c: vec![
                            Inline::Text { v: "Body".into() },
                            Inline::Note {
                                id: "fn1".into(),
                                n: 1,
                            },
                        ],
                    },
                    Block::Quote {
                        c: vec![Block::Image {
                            src: "nested.png".into(),
                            alt: "nested".into(),
                            title: String::new(),
                            asset: Some("nested.png".into()),
                        }],
                    },
                ],
            }],
        })],
        notes: vec![Note {
            id: "fn1".into(),
            n: 1,
            blocks: vec![Block::Image {
                src: "foot.png".into(),
                alt: "foot".into(),
                title: String::new(),
                asset: Some("foot.png".into()),
            }],
        }],
        docs: 1,
        excluded: 0,
        images: 3,
        images_skipped: 0,
        assets,
        dropped: vec![],
        description: None,
        series: None,
        series_number: None,
        cover_path: None,
        cover: None,
        cover_skipped: false,
    };

    let truncated = studio::cap_book_for_preview(&mut book);
    assert!(!truncated);
    assert!(book.assets.contains_key("nested.png"));
    assert!(book.assets.contains_key("foot.png"));
    assert!(!book.assets.contains_key("unused.png"));
}

#[test]
fn astra_web_copy_link_label_not_double_escaped_and_markdown_non_text_notes() {
    let tmp = TempDir::new().unwrap();
    let mut p = Project::create(&tmp.path().join("book"), "WebCopy Esc").unwrap();
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();
    let s1 = p.node_create(&ms, NodeKind::Doc, "S1", None, None).unwrap();
    let h = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, r#"See [a\]b](https://example.com/ok) now."#, &h)
        .unwrap();

    let res = render_web_copy(
        &p,
        &WebCopyRequest {
            scope: WebCopyScope::Scene { id: s1.id.clone() },
            include_title: false,
            include_author_notes: false,
            break_style: WebBreakStyle::Stars,
        },
    )
    .unwrap();

    let arena = comrak::Arena::new();
    let root = comrak::parse_document(&arena, &res.markdown, &comrak::Options::default());
    let mut found_link: Option<(String, String)> = None;
    for node in root.descendants() {
        if let comrak::nodes::NodeValue::Link(ref link) = node.data.borrow().value {
            let mut label = String::new();
            for child in node.descendants() {
                if let comrak::nodes::NodeValue::Text(ref t) = child.data.borrow().value {
                    label.push_str(t);
                }
            }
            found_link = Some((link.url.clone(), label));
        }
    }
    assert_eq!(
        found_link,
        Some(("https://example.com/ok".into(), "a]b".into())),
        "web copy markdown was: {}",
        res.markdown
    );

    let src_dir = tmp.path().join("md-src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::write(
        src_dir.join("chapter.md"),
        "---\ntitle: Chapter\nauthor_note_before: 123\nauthor_note_after: true\n---\n\nHello.\n",
    )
    .unwrap();
    let dest = tmp.path().join("md-dest");
    let report = import::import(
        Arc::new(StdFs),
        ImportKind::Markdown,
        &src_dir,
        &dest,
        "en",
        &mut |_, _, _| {},
    )
    .unwrap();
    assert!(
        report
            .issues
            .iter()
            .filter(|i| i.kind == ImportIssueKind::Malformed)
            .count()
            >= 2,
        "numeric/bool author notes must emit Malformed issues, got: {:?}",
        report.issues
    );
}

#[test]
fn astra_fallback_mixed_edits_and_returned_scene_order() {
    let tmp = TempDir::new().unwrap();
    let mut p = Project::create(&tmp.path().join("book"), "Fallback Mixed").unwrap();
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();
    let s1 = p
        .node_create(&ms, NodeKind::Doc, "Opening", None, None)
        .unwrap();
    let s2 = p
        .node_create(&ms, NodeKind::Doc, "Ending", None, None)
        .unwrap();
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, "Alpha stayed calm while beta rested quietly.", &h1)
        .unwrap();
    let h2 = p.doc_read(&s2.id).unwrap().hash;
    p.doc_write(&s2.id, "Second scene prose.", &h2).unwrap();

    let orig = export_docx(&mut p, &tmp.path().join("base.docx"));
    let gdocs_mixed = rewrite_docx_parts(
        &orig,
        |name, buf| {
            if name == "word/document.xml" {
                let xml = String::from_utf8(buf).unwrap();
                let re_s = regex::Regex::new(r"<w:bookmarkStart[^/>]*/>").unwrap();
                let re_e = regex::Regex::new(r"<w:bookmarkEnd[^/>]*/>").unwrap();
                let clean = re_e
                    .replace_all(&re_s.replace_all(&xml, ""), "")
                    .into_owned();
                replace_paragraph_preserving_bookmarks(
                    &clean,
                    "Alpha stayed calm while beta rested quietly.",
                    concat!(
                        r#"<w:del w:id="1" w:author="Ed"><w:r><w:delText>Alpha</w:delText></w:r></w:del>"#,
                        r#"<w:ins w:id="2" w:author="Ed"><w:r><w:t>Mira</w:t></w:r></w:ins>"#,
                        r#"<w:r><w:t xml:space="preserve"> stayed calm while beta slept soundly.</w:t></w:r>"#,
                    ),
                )
                .into_bytes()
            } else {
                buf
            }
        },
        &[],
    );
    let fb_path = tmp.path().join("gdocs-mixed.docx");
    std::fs::write(&fb_path, &gdocs_mixed).unwrap();
    let (plan_fb, _) = inspect_docx(&p, &fb_path).unwrap();
    let sc_fb = plan_fb
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s1.id))
        .expect("fallback matched Opening");
    assert!(
        sc_fb
            .changes
            .iter()
            .any(|c| c.kind == DocxChangeKind::TrackedSubstitute),
        "tracked edit must be surfaced in fallback, got: {:?}",
        sc_fb.changes
    );
    assert!(
        sc_fb
            .changes
            .iter()
            .any(|c| c.kind == DocxChangeKind::UntrackedEdit),
        "untracked residual edit in same fallback paragraph must also be surfaced, got: {:?}",
        sc_fb.changes
    );

    let reordered = rewrite_docx_parts(
        &orig,
        |name, buf| {
            if name == "word/document.xml" {
                let xml = String::from_utf8(buf).unwrap();
                let p1_pos = xml.find("Alpha stayed calm").unwrap();
                let p1_s = xml[..p1_pos]
                    .rfind("<w:p>")
                    .or_else(|| xml[..p1_pos].rfind("<w:p "))
                    .unwrap();
                let p1_e = p1_pos + xml[p1_pos..].find("</w:p>").unwrap() + "</w:p>".len();
                let p2_pos = xml.find("Second scene prose.").unwrap();
                let p2_s = xml[..p2_pos]
                    .rfind("<w:p>")
                    .or_else(|| xml[..p2_pos].rfind("<w:p "))
                    .unwrap();
                let p2_e = p2_pos + xml[p2_pos..].find("</w:p>").unwrap() + "</w:p>".len();
                let p1_xml = &xml[p1_s..p1_e];
                let p2_xml = &xml[p2_s..p2_e];
                format!(
                    "{}{}{}{}{}",
                    &xml[..p1_s],
                    p2_xml,
                    &xml[p1_e..p2_s],
                    p1_xml,
                    &xml[p2_e..]
                )
                .into_bytes()
            } else {
                buf
            }
        },
        &[],
    );
    let ro_path = tmp.path().join("reordered.docx");
    std::fs::write(&ro_path, &reordered).unwrap();
    let (_, sess_ro) = inspect_docx(&p, &ro_path).unwrap();
    assert_eq!(
        sess_ro.returned_scene_order,
        vec![s2.id.clone(), s1.id.clone()],
        "returned_scene_order must reflect returned document appearance"
    );
}

#[test]
fn opus_r4_boat_boats_word_boundary_and_comment_on_moved_whole_para() {
    let tmp = TempDir::new().unwrap();
    let mut p = Project::create(&tmp.path().join("book"), "Opus R4").unwrap();
    with_history(&mut p, &tmp.path().join("repos"));
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();

    let s1 = p
        .node_create(&ms, NodeKind::Doc, "Boat", None, None)
        .unwrap();
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, "The boat waited.", &h1).unwrap();

    let s2 = p
        .node_create(&ms, NodeKind::Doc, "Move", None, None)
        .unwrap();
    let h2 = p.doc_read(&s2.id).unwrap().hash;
    p.doc_write(
        &s2.id,
        "First line.\n\nMoving paragraph.\n\nLast line.",
        &h2,
    )
    .unwrap();

    let orig = export_docx(&mut p, &tmp.path().join("base.docx"));
    let h1_live = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, "The boats waited.", &h1_live).unwrap();

    let comments_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:comment w:id="1" w:author="Ed"><w:p><w:r><w:t>Which vessel?</w:t></w:r></w:p></w:comment>
  <w:comment w:id="2" w:author="Ed"><w:p><w:r><w:t>Works better at the end</w:t></w:r></w:p></w:comment>
</w:comments>"#;
    let edited = rewrite_docx_parts(
        &orig,
        |name, buf| match name {
            "word/_rels/document.xml.rels" => {
                add_comments_rel(&String::from_utf8(buf).unwrap()).into_bytes()
            }
            "word/document.xml" => {
                let xml = String::from_utf8(buf).unwrap();
                let xml = replace_paragraph_preserving_bookmarks(
                    &xml,
                    "The boat waited.",
                    concat!(
                        r#"<w:r><w:t xml:space="preserve">The </w:t></w:r>"#,
                        r#"<w:commentRangeStart w:id="1"/>"#,
                        r#"<w:r><w:t>boat</w:t></w:r>"#,
                        r#"<w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r>"#,
                        r#"<w:r><w:t xml:space="preserve"> waited.</w:t></w:r>"#,
                    ),
                );
                let xml = replace_paragraph_containing(
                    &xml,
                    "Moving paragraph.",
                    concat!(
                        r#"<w:p><w:pPr><w:rPr><w:moveFrom w:id="30" w:author="Ed"/></w:rPr></w:pPr>"#,
                        r#"<w:moveFromRangeStart w:id="31" w:name="mv1"/>"#,
                        r#"<w:commentRangeStart w:id="2"/>"#,
                        r#"<w:moveFrom w:id="32" w:author="Ed"><w:r><w:delText>Moving paragraph.</w:delText></w:r></w:moveFrom>"#,
                        r#"<w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r>"#,
                        r#"<w:moveFromRangeEnd w:id="31"/></w:p>"#,
                    ),
                );
                let pos = xml.find("Last line.").unwrap();
                let p_end = pos + xml[pos..].find("</w:p>").unwrap() + "</w:p>".len();
                let bm_in = xml[pos..p_end].find("<w:bookmarkEnd").map(|off| pos + off);
                let bm_tail = bm_in
                    .map(|b| xml[b..p_end - "</w:p>".len()].to_string())
                    .unwrap_or_default();
                let last_clean = xml[..p_end].replace(&bm_tail, "");
                let moved_to = format!(
                    concat!(
                        r#"<w:p><w:pPr><w:rPr><w:moveTo w:id="33" w:author="Ed"/></w:rPr></w:pPr>"#,
                        r#"<w:moveToRangeStart w:id="34" w:name="mv1"/>"#,
                        r#"<w:moveTo w:id="35" w:author="Ed"><w:r><w:t>Moving paragraph.</w:t></w:r></w:moveTo>"#,
                        r#"<w:moveToRangeEnd w:id="34"/>{}</w:p>"#,
                    ),
                    bm_tail
                );
                format!("{last_clean}{moved_to}{}", &xml[p_end..]).into_bytes()
            }
            _ => buf,
        },
        &[("word/comments.xml", comments_xml)],
    );
    let path = tmp.path().join("r4-edge.docx");
    std::fs::write(&path, &edited).unwrap();

    let (plan, sess) = inspect_docx(&p, &path).unwrap();
    apply_docx_review(
        &p.shared(),
        &sess,
        &DocxReviewApplyRequest {
            review_token: plan.review_token.clone(),
            expected_instance: plan.project_instance.clone(),
            decisions: default_decisions(&plan),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();

    assert_eq!(
        p.doc_read(&s1.id).unwrap().body,
        "The boats waited. {>>Ed: Which vessel?<<}",
        "comment on 'boat' must fall back to paragraph end when writer changed it to 'boats'"
    );
    assert_eq!(
        p.doc_read(&s2.id).unwrap().body,
        "First line.\n\nLast line.\n\nMoving paragraph. {>>Ed: Works better at the end<<}",
        "comment on moved-from whole paragraph must travel to destination without overlapping_edits"
    );
}

#[test]
fn opus_r5_cross_scene_moved_para_comment_and_whole_para_moved_inline_comment() {
    let tmp = TempDir::new().unwrap();
    let mut p = Project::create(&tmp.path().join("book"), "Opus R5").unwrap();
    with_history(&mut p, &tmp.path().join("repos"));
    let ms = p.snapshot().unwrap().tree.manuscript.id.clone();

    let s1 = p
        .node_create(&ms, NodeKind::Doc, "Src", None, None)
        .unwrap();
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, "Anchor line.\n\nCross-scene para.", &h1)
        .unwrap();

    let s2 = p
        .node_create(&ms, NodeKind::Doc, "Dst", None, None)
        .unwrap();
    let h2 = p.doc_read(&s2.id).unwrap().hash;
    p.doc_write(&s2.id, "Destination stays.", &h2).unwrap();

    let s3 = p
        .node_create(&ms, NodeKind::Doc, "InlineMove", None, None)
        .unwrap();
    let h3 = p.doc_read(&s3.id).unwrap().hash;
    p.doc_write(
        &s3.id,
        "Moving paragraph.\n\nThe ferry waited at the pier.",
        &h3,
    )
    .unwrap();

    let orig = export_docx(&mut p, &tmp.path().join("base.docx"));
    let comments_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:comment w:id="1" w:author="Ed"><w:p><w:r><w:t>Moved to chapter two</w:t></w:r></w:p></w:comment>
  <w:comment w:id="2" w:author="Ed"><w:p><w:r><w:t>Tucked into ferry para</w:t></w:r></w:p></w:comment>
</w:comments>"#;
    let edited = rewrite_docx_parts(
        &orig,
        |name, buf| match name {
            "word/_rels/document.xml.rels" => {
                add_comments_rel(&String::from_utf8(buf).unwrap()).into_bytes()
            }
            "word/document.xml" => {
                let xml = String::from_utf8(buf).unwrap();
                let xml = replace_paragraph_preserving_bookmarks(
                    &xml,
                    "Cross-scene para.",
                    concat!(
                        r#"<w:moveFromRangeStart w:id="40" w:name="xm1"/>"#,
                        r#"<w:commentRangeStart w:id="1"/>"#,
                        r#"<w:moveFrom w:id="41" w:author="Ed"><w:r><w:delText>Cross-scene para.</w:delText></w:r></w:moveFrom>"#,
                        r#"<w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r>"#,
                        r#"<w:moveFromRangeEnd w:id="40"/>"#,
                    ),
                );
                let pos = xml.find("Destination stays.").unwrap();
                let p_end = pos + xml[pos..].find("</w:p>").unwrap() + "</w:p>".len();
                let bm_in = xml[pos..p_end].find("<w:bookmarkEnd").map(|off| pos + off);
                let bm_tail = bm_in
                    .map(|b| xml[b..p_end - "</w:p>".len()].to_string())
                    .unwrap_or_default();
                let before_s2_end = xml[..p_end].replacen(&bm_tail, "", 1);
                let xml = format!(
                    concat!(
                        "{}<w:p><w:pPr><w:rPr><w:moveTo w:id=\"42\" w:author=\"Ed\"/></w:rPr></w:pPr>",
                        "<w:moveToRangeStart w:id=\"43\" w:name=\"xm1\"/>",
                        "<w:moveTo w:id=\"44\" w:author=\"Ed\"><w:r><w:t>Cross-scene para.</w:t></w:r></w:moveTo>",
                        "<w:moveToRangeEnd w:id=\"43\"/>{}</w:p>{}",
                    ),
                    before_s2_end,
                    bm_tail,
                    &xml[p_end..]
                );
                let xml = replace_paragraph_preserving_bookmarks(
                    &xml,
                    "Moving paragraph.",
                    concat!(
                        r#"<w:moveFromRangeStart w:id="50" w:name="im1"/>"#,
                        r#"<w:commentRangeStart w:id="2"/>"#,
                        r#"<w:moveFrom w:id="51" w:author="Ed"><w:r><w:delText>Moving paragraph.</w:delText></w:r></w:moveFrom>"#,
                        r#"<w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r>"#,
                        r#"<w:moveFromRangeEnd w:id="50"/>"#,
                    ),
                );
                replace_paragraph_preserving_bookmarks(
                    &xml,
                    "The ferry waited at the pier.",
                    concat!(
                        r#"<w:r><w:t xml:space="preserve">The ferry waited at the pier. </w:t></w:r>"#,
                        r#"<w:moveToRangeStart w:id="52" w:name="im1"/>"#,
                        r#"<w:moveTo w:id="53" w:author="Ed"><w:r><w:t>Moving paragraph.</w:t></w:r></w:moveTo>"#,
                        r#"<w:moveToRangeEnd w:id="52"/>"#,
                    ),
                )
                .into_bytes()
            }
            _ => buf,
        },
        &[("word/comments.xml", comments_xml)],
    );
    let path = tmp.path().join("r5-edge.docx");
    std::fs::write(&path, &edited).unwrap();

    let (plan, sess) = inspect_docx(&p, &path).unwrap();
    apply_docx_review(
        &p.shared(),
        &sess,
        &DocxReviewApplyRequest {
            review_token: plan.review_token.clone(),
            expected_instance: plan.project_instance.clone(),
            decisions: default_decisions(&plan),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();

    assert_eq!(
        p.doc_read(&s1.id).unwrap().body,
        "Anchor line. {>>Ed: Moved to chapter two<<}",
        "cross-scene moved-from comment must survive on nearest surviving source paragraph"
    );
    assert_eq!(
        p.doc_read(&s2.id).unwrap().body,
        "Destination stays.\n\nCross-scene para."
    );
    assert_eq!(
        p.doc_read(&s3.id).unwrap().body,
        "The ferry waited at the pier. Moving paragraph. {>>Ed: Tucked into ferry para<<}",
        "comment relocated from whole-para source into another paragraph must land at end without wrapping unrelated text"
    );
}
