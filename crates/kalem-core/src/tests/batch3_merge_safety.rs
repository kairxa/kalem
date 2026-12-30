use std::io::Write;
use std::sync::Arc;

use super::*;
use crate::export::pdf;
use crate::export::{self, default_preset};
use crate::fs::StdFs;
use crate::import;
use crate::model::{
    CompileFormat, DocxApplyMode, DocxChangeKind, DocxReviewApplyRequest, DocxReviewPlan,
    DocxSceneDecision, ImportKind, NodeKind, WebBreakStyle, WebCopyRequest, WebCopyScope,
};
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

fn export_docx(p: &mut Project, out: &std::path::Path) -> Vec<u8> {
    let preset = default_preset(CompileFormat::Docx);
    let input = p.compile_input(&preset).unwrap();
    export::compile_to(
        &input,
        &preset,
        out,
        &StdFs,
        pdf::bundled_fonts(),
        1,
        &mut |_| {},
    )
    .unwrap();
    std::fs::read(out).unwrap()
}

fn add_comments_rel(xml: &str) -> String {
    if xml.contains("comments.xml") {
        return xml.to_string();
    }
    xml.replace(
        "</Relationships>",
        r#"<Relationship Id="rIdComments99" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/></Relationships>"#,
    )
}

#[test]
fn docx_review_defaults_handle_lossy_comment_adjacent_edits_coalesced_deletes_and_order() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("defaults-book");
    let mut p = Project::create(&root, "Defaults Book").unwrap();
    let repos = tmp.path().join("defaults-repos");
    with_history(&mut p, &repos);
    let snap = p.snapshot().unwrap();
    let ms = snap.tree.manuscript.id.clone();

    let s1 = p
        .node_create(&ms, NodeKind::Doc, "Chapter One", None, None)
        .unwrap();
    let base_body = "Raw [sic] line stays safe.\n\nFirst line to edit gently.\n\nSecond line to edit gently.\n\nPenultimate paragraph to drop.\n\nFinal paragraph to drop.";
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, base_body, &h1).unwrap();
    let orig_bytes = export_docx(&mut p, &tmp.path().join("base.docx"));

    let comments_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:comment w:id="70" w:author="Ed"><w:p><w:r><w:t>Check spelling</w:t></w:r></w:p></w:comment>
</w:comments>"#;
    let edited1 = rewrite_docx_parts(
        &orig_bytes,
        |name, buf| match name {
            "word/_rels/document.xml.rels" => {
                add_comments_rel(&String::from_utf8(buf).unwrap()).into_bytes()
            }
            "word/document.xml" => {
                let mut xml = String::from_utf8(buf).unwrap();
                xml = xml.replace(
                    "Raw [sic] line stays safe.</w:t></w:r>",
                    "Raw [sic] line stays safe.</w:t></w:r><w:r><w:commentReference w:id=\"70\"/></w:r>",
                );
                xml = xml.replace("First line to edit gently.", "First line to polish gently.");
                xml = xml.replace(
                    "Second line to edit gently.",
                    "Second line to polish gently.",
                );
                for target in ["Penultimate paragraph to drop.", "Final paragraph to drop."] {
                    let pos = xml.find(target).unwrap();
                    let start = xml[..pos]
                        .rfind("<w:p>")
                        .or_else(|| xml[..pos].rfind("<w:p "))
                        .unwrap();
                    let end = pos + xml[pos..].find("</w:p>").unwrap() + "</w:p>".len();
                    let slice = &xml[start..end];
                    let bm_end = slice
                        .find("<w:bookmarkEnd")
                        .map(|i| {
                            let rest = &slice[i..];
                            let close = rest.find("/>").unwrap() + 2;
                            rest[..close].to_string()
                        })
                        .unwrap_or_default();
                    let replacement = if bm_end.is_empty() {
                        String::new()
                    } else {
                        bm_end
                    };
                    xml = format!("{}{}{}", &xml[..start], replacement, &xml[end..]);
                }
                xml.into_bytes()
            }
            _ => buf,
        },
        &[("word/comments.xml", comments_xml)],
    );
    let path1 = tmp.path().join("edited1.docx");
    std::fs::write(&path1, &edited1).unwrap();
    let (plan1, sess1) = inspect_docx(&p, &path1).unwrap();
    let sc1 = plan1
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s1.id))
        .unwrap();
    assert!(
        sc1.changes
            .iter()
            .any(|c| c.kind == DocxChangeKind::Comment && c.default_included),
        "comment on non-reversible [sic] paragraph must be preselected"
    );
    let untracked_defaults = sc1
        .changes
        .iter()
        .filter(|c| c.kind == DocxChangeKind::UntrackedEdit && c.default_included)
        .count();
    assert_eq!(
        untracked_defaults, 2,
        "editing 2 adjacent paragraphs must stay non-ambiguous and preselected"
    );
    let del_defaults = sc1
        .changes
        .iter()
        .filter(|c| c.kind == DocxChangeKind::ParagraphDelete && c.default_included)
        .count();
    assert_eq!(del_defaults, 2, "both removed tail paragraphs preselected");

    let res1 = apply_docx_review(
        &p.shared(),
        &sess1,
        &DocxReviewApplyRequest {
            review_token: plan1.review_token.clone(),
            expected_instance: plan1.project_instance.clone(),
            decisions: default_decisions(&plan1),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(res1.applied_scenes, 1);
    assert_eq!(res1.applied_comments, 1);
    assert_eq!(
        p.doc_read(&s1.id).unwrap().body,
        "Raw [sic] line stays safe. {>>Ed: Check spelling<<}\n\nFirst line to polish gently.\n\nSecond line to polish gently."
    );

    let s2 = p
        .node_create(&ms, NodeKind::Doc, "Order Scene", None, None)
        .unwrap();
    let h2 = p.doc_read(&s2.id).unwrap().hash;
    p.doc_write(&s2.id, "Anchor opening.\n\nAnchor closing.", &h2)
        .unwrap();
    let ord_orig = export_docx(&mut p, &tmp.path().join("ord-base.docx"));
    let mut inserts_xml = String::new();
    for n in 1..=12 {
        inserts_xml.push_str(&format!(
            "<w:p><w:r><w:t>Added para {n:02}.</w:t></w:r></w:p>"
        ));
    }
    let ord_edited = rewrite_docx_parts(
        &ord_orig,
        |name, buf| {
            if name == "word/document.xml" {
                let xml = String::from_utf8(buf).unwrap();
                let pos = xml.find("Anchor opening.").unwrap();
                let end = pos + xml[pos..].find("</w:p>").unwrap() + "</w:p>".len();
                format!("{}{}{}", &xml[..end], inserts_xml, &xml[end..]).into_bytes()
            } else {
                buf
            }
        },
        &[],
    );
    let ord_path = tmp.path().join("ord-edited.docx");
    std::fs::write(&ord_path, &ord_edited).unwrap();
    let (plan_ord, sess_ord) = inspect_docx(&p, &ord_path).unwrap();
    apply_docx_review(
        &p.shared(),
        &sess_ord,
        &DocxReviewApplyRequest {
            review_token: plan_ord.review_token.clone(),
            expected_instance: plan_ord.project_instance.clone(),
            decisions: default_decisions(&plan_ord),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    let mut expected_lines = vec!["Anchor opening.".to_string()];
    for n in 1..=12 {
        expected_lines.push(format!("Added para {n:02}."));
    }
    expected_lines.push("Anchor closing.".to_string());
    assert_eq!(
        p.doc_read(&s2.id).unwrap().body,
        expected_lines.join("\n\n"),
        "12 consecutive added paragraphs crossing c9->c10 must preserve numeric document order"
    );

    let s3 = p
        .node_create(&ms, NodeKind::Doc, "Deleted Target Scene", None, None)
        .unwrap();
    let h3 = p.doc_read(&s3.id).unwrap().hash;
    p.doc_write(
        &s3.id,
        "Keep top.\n\nWriter deletes me.\n\nKeep bottom.",
        &h3,
    )
    .unwrap();
    let del_orig = export_docx(&mut p, &tmp.path().join("del-target.docx"));
    let h3b = p.doc_read(&s3.id).unwrap().hash;
    p.doc_write(&s3.id, "Keep top.\n\nKeep bottom.", &h3b)
        .unwrap();
    let del_ed = rewrite_docx_parts(
        &del_orig,
        |name, buf| match name {
            "word/_rels/document.xml.rels" => {
                add_comments_rel(&String::from_utf8(buf).unwrap()).into_bytes()
            }
            "word/document.xml" => {
                let xml = String::from_utf8(buf).unwrap();
                let xml = xml.replace(
                    "Writer deletes me.</w:t></w:r>",
                    "Writer deletes me.</w:t></w:r><w:r><w:commentReference w:id=\"70\"/></w:r>",
                );
                let pos = xml.find("Writer deletes me.").unwrap();
                let end = pos + xml[pos..].find("</w:p>").unwrap() + "</w:p>".len();
                format!(
                    "{}<w:p><w:r><w:t>After deleted para.</w:t></w:r></w:p>{}",
                    &xml[..end],
                    &xml[end..]
                )
                .into_bytes()
            }
            _ => buf,
        },
        &[("word/comments.xml", comments_xml)],
    );
    let del_path = tmp.path().join("del-ed.docx");
    std::fs::write(&del_path, &del_ed).unwrap();
    let (plan_dt, sess_dt) = inspect_docx(&p, &del_path).unwrap();
    let sc3 = plan_dt
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s3.id))
        .unwrap();
    assert!(
        sc3.changes.iter().all(|c| !c.default_included),
        "comment/insert on a locally deleted paragraph must be advisory and not preselected"
    );
    apply_docx_review(
        &p.shared(),
        &sess_dt,
        &DocxReviewApplyRequest {
            review_token: plan_dt.review_token.clone(),
            expected_instance: plan_dt.project_instance.clone(),
            decisions: default_decisions(&plan_dt),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(
        p.doc_read(&s3.id).unwrap().body,
        "Keep top.\n\nKeep bottom."
    );
}

#[test]
fn docx_review_whole_para_moves_nested_comments_mixed_edits_and_merge_conflict() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("complex-book");
    let mut p = Project::create(&root, "Complex Book").unwrap();
    let repos = tmp.path().join("complex-repos");
    with_history(&mut p, &repos);
    let snap = p.snapshot().unwrap();
    let ms = snap.tree.manuscript.id.clone();

    let s1 = p
        .node_create(&ms, NodeKind::Doc, "Source Scene", None, None)
        .unwrap();
    let s2 = p
        .node_create(&ms, NodeKind::Doc, "Dest Scene", None, None)
        .unwrap();
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    let h2 = p.doc_read(&s2.id).unwrap().hash;
    p.doc_write(
        &s1.id,
        "First stays.\n\nWhole paragraph moves away.\n\nLast stays.",
        &h1,
    )
    .unwrap();
    p.doc_write(&s2.id, "Dest opening.", &h2).unwrap();
    let mv_orig = export_docx(&mut p, &tmp.path().join("wp-mv.docx"));
    let wp_mv_bytes = rewrite_docx_parts(
        &mv_orig,
        |name, buf| {
            if name == "word/document.xml" {
                let mut xml = String::from_utf8(buf).unwrap();
                let pos = xml.find("Whole paragraph moves away.").unwrap();
                let p_start = xml[..pos]
                    .rfind("<w:p>")
                    .or_else(|| xml[..pos].rfind("<w:p "))
                    .unwrap();
                let p_end = pos + xml[pos..].find("</w:p>").unwrap() + "</w:p>".len();
                let mv_from = "<w:moveFromRangeStart w:id=\"301\" w:name=\"wp1\"/><w:p><w:pPr><w:rPr><w:moveFrom w:id=\"302\" w:author=\"Ed\"/></w:rPr></w:pPr><w:moveFrom w:id=\"303\" w:author=\"Ed\"><w:r><w:delText>Whole paragraph moves away.</w:delText></w:r></w:moveFrom></w:p><w:moveFromRangeEnd w:id=\"301\"/>";
                xml = format!("{}{}{}", &xml[..p_start], mv_from, &xml[p_end..]);
                let dpos = xml.find("Dest opening.").unwrap();
                let d_end = dpos + xml[dpos..].find("</w:p>").unwrap() + "</w:p>".len();
                let mv_to = "<w:moveToRangeStart w:id=\"304\" w:name=\"wp1\"/><w:p><w:pPr><w:rPr><w:moveTo w:id=\"305\" w:author=\"Ed\"/></w:rPr></w:pPr><w:moveTo w:id=\"306\" w:author=\"Ed\"><w:r><w:t>Whole paragraph moves away.</w:t></w:r></w:moveTo></w:p><w:moveToRangeEnd w:id=\"304\"/>";
                let bm_in = xml[dpos..d_end]
                    .find("<w:bookmarkEnd")
                    .map(|off| dpos + off);
                if let Some(bm_pos) = bm_in {
                    let bm_tail = xml[bm_pos..d_end - "</w:p>".len()].to_string();
                    let head = &xml[..bm_pos];
                    let tail = &xml[d_end..];
                    let dest_p = format!(
                        "<w:moveToRangeStart w:id=\"304\" w:name=\"wp1\"/><w:p><w:pPr><w:rPr><w:moveTo w:id=\"305\" w:author=\"Ed\"/></w:rPr></w:pPr><w:moveTo w:id=\"306\" w:author=\"Ed\"><w:r><w:t>Whole paragraph moves away.</w:t></w:r></w:moveTo>{bm_tail}</w:p><w:moveToRangeEnd w:id=\"304\"/>"
                    );
                    xml = format!("{head}</w:p>{dest_p}{tail}");
                } else {
                    xml = format!("{}{}{}", &xml[..d_end], mv_to, &xml[d_end..]);
                }
                xml.into_bytes()
            } else {
                buf
            }
        },
        &[],
    );
    let wp_path = tmp.path().join("wp-mv-ed.docx");
    std::fs::write(&wp_path, &wp_mv_bytes).unwrap();
    let (plan_wp, sess_wp) = inspect_docx(&p, &wp_path).unwrap();
    let mv_cards: Vec<&crate::model::DocxChangeItem> = plan_wp
        .scenes
        .iter()
        .flat_map(|s| s.changes.iter())
        .filter(|c| c.kind == DocxChangeKind::Move && !c.advisory_only)
        .collect();
    assert_eq!(mv_cards.len(), 2, "whole-paragraph move must pair 1-to-1");
    apply_docx_review(
        &p.shared(),
        &sess_wp,
        &DocxReviewApplyRequest {
            review_token: plan_wp.review_token.clone(),
            expected_instance: plan_wp.project_instance.clone(),
            decisions: default_decisions(&plan_wp),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(
        p.doc_read(&s1.id).unwrap().body,
        "First stays.\n\nLast stays."
    );
    assert_eq!(
        p.doc_read(&s2.id).unwrap().body,
        "Dest opening.\n\nWhole paragraph moves away."
    );

    let s3 = p
        .node_create(&ms, NodeKind::Doc, "Suggestions Safety", None, None)
        .unwrap();
    let h3 = p.doc_read(&s3.id).unwrap().hash;
    p.doc_write(
        &s3.id,
        "The ferry waited at the pier.\n\nShe walked slowly down the quiet road.",
        &h3,
    )
    .unwrap();
    let sg_orig = export_docx(&mut p, &tmp.path().join("sg-base.docx"));
    let comments_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:comment w:id="88" w:author="Ed"><w:p><w:r><w:t>Stronger verb</w:t></w:r></w:p></w:comment>
</w:comments>"#;
    let sg_ed = rewrite_docx_parts(
        &sg_orig,
        |name, buf| match name {
            "word/_rels/document.xml.rels" => {
                add_comments_rel(&String::from_utf8(buf).unwrap()).into_bytes()
            }
            "word/document.xml" => {
                let mut xml = String::from_utf8(buf).unwrap();
                xml = xml.replace(
                    "The ferry waited at the pier.</w:t></w:r>",
                    "The ferry </w:t></w:r><w:commentRangeStart w:id=\"88\"/><w:del w:id=\"1\" w:author=\"Ed\"><w:r><w:delText>waited</w:delText></w:r></w:del><w:ins w:id=\"2\" w:author=\"Ed\"><w:r><w:t>lingered</w:t></w:r></w:ins><w:commentRangeEnd w:id=\"88\"/><w:r><w:commentReference w:id=\"88\"/></w:r><w:r><w:t xml:space=\"preserve\"> at the pier.</w:t></w:r>",
                );
                xml = xml.replace(
                    "She walked slowly down the quiet road.</w:t></w:r>",
                    "She walked </w:t></w:r><w:ins w:id=\"3\" w:author=\"Ed\"><w:r><w:t>very </w:t></w:r></w:ins><w:r><w:t xml:space=\"preserve\">slowly down the empty road.</w:t></w:r>",
                );
                xml.into_bytes()
            }
            _ => buf,
        },
        &[("word/comments.xml", comments_xml)],
    );
    let sg_path = tmp.path().join("sg-ed.docx");
    std::fs::write(&sg_path, &sg_ed).unwrap();
    let (plan_sg, sess_sg) = inspect_docx(&p, &sg_path).unwrap();
    let sc3 = plan_sg
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s3.id))
        .unwrap();
    let all_ids: Vec<String> = sc3
        .changes
        .iter()
        .filter(|c| !c.advisory_only && !c.structural)
        .map(|c| c.id.clone())
        .collect();
    apply_docx_review(
        &p.shared(),
        &sess_sg,
        &DocxReviewApplyRequest {
            review_token: plan_sg.review_token.clone(),
            expected_instance: plan_sg.project_instance.clone(),
            decisions: vec![DocxSceneDecision {
                key: sc3.key.clone(),
                mode: DocxApplyMode::ImportAsCriticMarkup,
                included_changes: all_ids,
                import_as_new: false,
            }],
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    let body3 = p.doc_read(&s3.id).unwrap().body;
    assert!(
        body3.contains("{~~waited~>lingered~~}{>>Ed: Stronger verb<<}"),
        "comment on substituted word must sit outside CriticMarkup substitution, got: {body3}"
    );
    assert_eq!(
        body3.matches("very ").count(),
        1,
        "mixed tracked insertion + untracked edit must never insert text twice, got: {body3}"
    );

    let s4 = p
        .node_create(&ms, NodeKind::Doc, "Merge Guard", None, None)
        .unwrap();
    let h4 = p.doc_read(&s4.id).unwrap().hash;
    p.doc_write(&s4.id, "Para A.\n\nPara B.", &h4).unwrap();
    let mg_orig = export_docx(&mut p, &tmp.path().join("mg-base.docx"));
    let h4b = p.doc_read(&s4.id).unwrap().hash;
    p.doc_write(&s4.id, "Para A.\n\nWriter inserted X.\n\nPara B.", &h4b)
        .unwrap();
    let mg_ed = rewrite_docx_parts(
        &mg_orig,
        |name, buf| {
            if name == "word/document.xml" {
                let xml = String::from_utf8(buf).unwrap();
                let pos = xml.find("Para A.").unwrap();
                let p_start = xml[..pos]
                    .rfind("<w:p>")
                    .or_else(|| xml[..pos].rfind("<w:p "))
                    .unwrap();
                let p_end = pos + xml[pos..].find("</w:p>").unwrap() + "</w:p>".len();
                let p_slice = &xml[p_start..p_end];
                let patched = if p_slice.contains("</w:pPr>") {
                    p_slice.replacen(
                        "</w:pPr>",
                        "<w:rPr><w:del w:id=\"401\" w:author=\"Ed\"/></w:rPr></w:pPr>",
                        1,
                    )
                } else {
                    p_slice.replacen(
                        "<w:p>",
                        "<w:p><w:pPr><w:rPr><w:del w:id=\"401\" w:author=\"Ed\"/></w:rPr></w:pPr>",
                        1,
                    )
                };
                format!("{}{}{}", &xml[..p_start], patched, &xml[p_end..]).into_bytes()
            } else {
                buf
            }
        },
        &[],
    );
    let mg_path = tmp.path().join("mg-ed.docx");
    std::fs::write(&mg_path, &mg_ed).unwrap();
    let (plan_mg, sess_mg) = inspect_docx(&p, &mg_path).unwrap();
    let sc4 = plan_mg
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s4.id))
        .unwrap();
    assert!(
        sc4.changes
            .iter()
            .any(|c| c.kind == DocxChangeKind::Conflict),
        "merging A and B across writer-inserted X must surface a Conflict, got {:?}",
        sc4.changes
    );
    apply_docx_review(
        &p.shared(),
        &sess_mg,
        &DocxReviewApplyRequest {
            review_token: plan_mg.review_token.clone(),
            expected_instance: plan_mg.project_instance.clone(),
            decisions: default_decisions(&plan_mg),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(
        p.doc_read(&s4.id).unwrap().body,
        "Para A.\n\nWriter inserted X.\n\nPara B.",
        "writer-inserted X must never be deleted by structural merge"
    );

    let outside_ed = rewrite_docx_parts(
        &mg_orig,
        |name, buf| {
            if name == "word/document.xml" {
                let xml = String::from_utf8(buf).unwrap();
                xml.replace(
                    "</w:body>",
                    "<w:p><w:r><w:t>Floating epilogue note.</w:t></w:r></w:p></w:body>",
                )
                .into_bytes()
            } else {
                buf
            }
        },
        &[],
    );
    let out_path = tmp.path().join("outside.docx");
    std::fs::write(&out_path, &outside_ed).unwrap();
    let (plan_out, sess_out) = inspect_docx(&p, &out_path).unwrap();
    let out_sc = plan_out
        .scenes
        .iter()
        .find(|s| s.key == "outside-any-scene")
        .expect("outside-any-scene entry present");
    assert_eq!(out_sc.title, "Text outside any scene");
    let res_out = apply_docx_review(
        &p.shared(),
        &sess_out,
        &DocxReviewApplyRequest {
            review_token: plan_out.review_token.clone(),
            expected_instance: plan_out.project_instance.clone(),
            decisions: vec![DocxSceneDecision {
                key: out_sc.key.clone(),
                mode: DocxApplyMode::ImportAsCriticMarkup,
                included_changes: vec![],
                import_as_new: true,
            }],
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(res_out.created_scenes.len(), 1);
    let new_title = p
        .snapshot()
        .unwrap()
        .tree
        .manuscript
        .children
        .iter()
        .find(|n| n.id == res_out.created_scenes[0])
        .unwrap()
        .title
        .clone();
    assert_eq!(new_title, "Text outside any scene");
}

#[test]
fn docx_review_budget_web_copy_reparse_nested_images_and_import_notes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("hardened-book");
    let mut p = Project::create(&root, "Hardened Book").unwrap();
    let snap = p.snapshot().unwrap();
    let ms = snap.tree.manuscript.id.clone();

    let s1 = p
        .node_create(&ms, NodeKind::Doc, "Title <script> & *raw*", None, None)
        .unwrap();
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(
        &s1.id,
        "Code ````has ``` ticks```` and [link](https://example.com/a_(b)).\n\n```\ninside ``` fence\n```",
        &h1,
    )
    .unwrap();
    let wc = export::web_copy::render_web_copy(
        &p,
        &WebCopyRequest {
            scope: WebCopyScope::Scene { id: s1.id.clone() },
            include_title: true,
            include_author_notes: false,
            break_style: WebBreakStyle::Asterism,
        },
    )
    .unwrap();
    assert!(
        wc.markdown.starts_with("# Title \\<script\\> & \\*raw\\*"),
        "title must escape raw Markdown/HTML, got: {}",
        wc.markdown
    );
    assert!(
        wc.markdown.contains("(<https://example.com/a_(b)>)"),
        "link destination with parentheses must be angle-bracket escaped, got: {}",
        wc.markdown
    );
    assert!(
        wc.markdown.contains("````\ninside ``` fence\n````"),
        "code block fence must exceed internal backtick run, got: {}",
        wc.markdown
    );
    let arena = comrak::Arena::new();
    let parsed_md = comrak::parse_document(&arena, &wc.markdown, &comrak::Options::default());
    let mut saw_raw_html = false;
    for node in parsed_md.descendants() {
        if matches!(
            node.data.borrow().value,
            comrak::nodes::NodeValue::HtmlBlock(_) | comrak::nodes::NodeValue::HtmlInline(_)
        ) {
            saw_raw_html = true;
        }
    }
    assert!(
        !saw_raw_html,
        "re-parsed Web Copy Markdown must contain zero raw HTML"
    );

    let md_src = tmp.path().join("md-note-src");
    std::fs::create_dir_all(&md_src).unwrap();
    let huge_note = "x".repeat(6000);
    std::fs::write(
        md_src.join("01-scene.md"),
        format!("---\ntitle: Imported\nauthor_note_before: \"{huge_note}\"\n---\nHello.\n"),
    )
    .unwrap();
    let md_dest = tmp.path().join("md-note-dest");
    let report = import::import(
        Arc::new(StdFs),
        ImportKind::Markdown,
        &md_src,
        &md_dest,
        "en",
        &mut |_, _, _| {},
    )
    .unwrap();
    assert!(
        report.issues.iter().any(|i| i
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("author_note_before"))),
        "oversized author note must report an explicit import issue, got {:?}",
        report.issues
    );

    let png_bytes = {
        let mut buf = Vec::new();
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([20, 40, 80, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        buf
    };
    let assets_dir = root.join("_assets/images");
    std::fs::create_dir_all(&assets_dir).unwrap();
    std::fs::write(assets_dir.join("nested.png"), &png_bytes).unwrap();
    std::fs::write(assets_dir.join("foot.png"), &png_bytes).unwrap();
    let s_img = p
        .node_create(&ms, NodeKind::Doc, "Images Scene", None, None)
        .unwrap();
    let h_img = p.doc_read(&s_img.id).unwrap().hash;
    p.doc_write(
        &s_img.id,
        "> ![Quoted](_assets/images/nested.png)\n\nProse with note.[^1]\n\n[^1]: ![NoteImg](_assets/images/foot.png)",
        &h_img,
    )
    .unwrap();
    let pdf_preset = default_preset(CompileFormat::Pdf);
    let (pdf_input, _) = p.compile_preview_input(&pdf_preset, 8, 50_000).unwrap();
    let (pdf_bytes, pages, _, _, _) =
        export::pdf::studio::render_preview_pdf(&pdf_input, &pdf_preset, 4, pdf::bundled_fonts())
            .unwrap();
    assert!(pages >= 1 && pdf_bytes.starts_with(b"%PDF-"));
}

#[test]
fn docx_review_split_merge_comments_fallback_inserts_move_shift_and_expansion_budget() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("extra-book");
    let mut p = Project::create(&root, "Extra Book").unwrap();
    let repos = tmp.path().join("extra-repos");
    with_history(&mut p, &repos);
    let snap = p.snapshot().unwrap();
    let ms = snap.tree.manuscript.id.clone();

    let s1 = p
        .node_create(&ms, NodeKind::Doc, "Split Scene", None, None)
        .unwrap();
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    p.doc_write(&s1.id, "First half. Second half.", &h1)
        .unwrap();
    let orig1 = export_docx(&mut p, &tmp.path().join("split-base.docx"));
    let comments_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:comment w:id="91" w:author="Ed"><w:p><w:r><w:t>Nice break</w:t></w:r></w:p></w:comment>
  <w:comment w:id="92" w:author="Ed"><w:p><w:r><w:t>New note</w:t></w:r></w:p></w:comment>
</w:comments>"#;
    let split_ed = rewrite_docx_parts(
        &orig1,
        |name, buf| match name {
            "word/_rels/document.xml.rels" => {
                add_comments_rel(&String::from_utf8(buf).unwrap()).into_bytes()
            }
            "word/document.xml" => {
                let xml = String::from_utf8(buf).unwrap();
                let pos = xml.find("First half. Second half.").unwrap();
                let p_end = pos + xml[pos..].find("</w:p>").unwrap() + "</w:p>".len();
                let bm_in = xml[pos..p_end].find("<w:bookmarkEnd").map(|off| pos + off);
                let bm_tail = bm_in
                    .map(|b| xml[b..p_end - "</w:p>".len()].to_string())
                    .unwrap_or_default();
                let replaced = xml.replace(
                    "First half. Second half.</w:t></w:r>",
                    "First half.</w:t></w:r>",
                );
                let rpos = replaced.find("First half.").unwrap();
                let rp_start = replaced[..rpos]
                    .rfind("<w:p>")
                    .or_else(|| replaced[..rpos].rfind("<w:p "))
                    .unwrap();
                let rp_end = rpos + replaced[rpos..].find("</w:p>").unwrap() + "</w:p>".len();
                let raw_first = replaced[rp_start..rp_end].replace(&bm_tail, "");
                let first_p = if raw_first.contains("</w:pPr>") {
                    raw_first.replacen(
                        "</w:pPr>",
                        "<w:rPr><w:ins w:id=\"501\" w:author=\"Ed\"/></w:rPr></w:pPr>",
                        1,
                    )
                } else {
                    raw_first.replacen(
                        "<w:p>",
                        "<w:p><w:pPr><w:rPr><w:ins w:id=\"501\" w:author=\"Ed\"/></w:rPr></w:pPr>",
                        1,
                    )
                };
                let second_p = format!(
                    "<w:p><w:r><w:t>Second half.</w:t></w:r><w:r><w:commentReference w:id=\"91\"/></w:r></w:p><w:p><w:r><w:t>Brand new added paragraph.</w:t></w:r><w:r><w:commentReference w:id=\"92\"/></w:r>{bm_tail}</w:p>"
                );
                format!(
                    "{}{}{}{}",
                    &replaced[..rp_start],
                    first_p,
                    second_p,
                    &replaced[rp_end..]
                )
                .into_bytes()
            }
            _ => buf,
        },
        &[("word/comments.xml", comments_xml)],
    );
    let split_path = tmp.path().join("split-ed.docx");
    std::fs::write(&split_path, &split_ed).unwrap();
    let (plan_sp, sess_sp) = inspect_docx(&p, &split_path).unwrap();
    let sc1 = plan_sp
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s1.id))
        .unwrap();
    assert!(
        sc1.changes
            .iter()
            .any(|c| c.kind == DocxChangeKind::ParagraphSplit),
        "split card must be present"
    );
    assert_eq!(
        sc1.changes
            .iter()
            .filter(|c| c.kind == DocxChangeKind::Comment)
            .count(),
        2,
        "comments on both second half of split and inserted paragraph must be extracted"
    );
    apply_docx_review(
        &p.shared(),
        &sess_sp,
        &DocxReviewApplyRequest {
            review_token: plan_sp.review_token.clone(),
            expected_instance: plan_sp.project_instance.clone(),
            decisions: default_decisions(&plan_sp),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    let body_sp = p.doc_read(&s1.id).unwrap().body;
    assert!(
        body_sp.contains("{>>Ed: Nice break<<}") && body_sp.contains("{>>Ed: New note<<}"),
        "comments on split and inserted paragraphs must be preserved, got: {body_sp}"
    );

    let gdocs_added = rewrite_docx_parts(
        &split_ed,
        |name, buf| {
            if name == "word/document.xml" {
                let xml = String::from_utf8(buf).unwrap();
                let re_s = regex::Regex::new(r"<w:bookmarkStart[^/>]*/>").unwrap();
                let re_e = regex::Regex::new(r"<w:bookmarkEnd[^/>]*/>").unwrap();
                let clean = re_e
                    .replace_all(&re_s.replace_all(&xml, ""), "")
                    .into_owned();
                let pos = clean.find("Brand new added paragraph.").unwrap();
                let end = pos + clean[pos..].find("</w:p>").unwrap() + "</w:p>".len();
                format!(
                    "{}<w:p><w:r><w:t>Google Docs extra paragraph.</w:t></w:r></w:p>{}",
                    &clean[..end],
                    &clean[end..]
                )
                .into_bytes()
            } else {
                buf
            }
        },
        &[],
    );
    let gdocs_path = tmp.path().join("gdocs-added.docx");
    std::fs::write(&gdocs_path, &gdocs_added).unwrap();
    let (plan_gd, _) = inspect_docx(&p, &gdocs_path).unwrap();
    let gd_sc = plan_gd
        .scenes
        .iter()
        .find(|s| s.scene_id.as_deref() == Some(&s1.id))
        .expect("Google Docs fallback matches scene");
    assert!(
        gd_sc
            .changes
            .iter()
            .any(|c| c.kind == DocxChangeKind::ParagraphInsert),
        "Google Docs fallback must surface added paragraphs, got {:?}",
        gd_sc.changes
    );

    let s_shift = p
        .node_create(&ms, NodeKind::Doc, "Shift Scene", None, None)
        .unwrap();
    let hs = p.doc_read(&s_shift.id).unwrap().hash;
    p.doc_write(&s_shift.id, "Short lead. Middle stays. Tail moves.", &hs)
        .unwrap();
    let sh_orig = export_docx(&mut p, &tmp.path().join("shift-base.docx"));
    let sh_ed = rewrite_docx_parts(
        &sh_orig,
        |name, buf| {
            if name == "word/document.xml" {
                let xml = String::from_utf8(buf).unwrap();
                xml.replace(
                    "Short lead. Middle stays. Tail moves.</w:t></w:r>",
                    "</w:t></w:r><w:del w:id=\"601\" w:author=\"Ed\"><w:r><w:delText>Short</w:delText></w:r></w:del><w:ins w:id=\"602\" w:author=\"Ed\"><w:r><w:t>Much longer replacement</w:t></w:r></w:ins><w:r><w:t xml:space=\"preserve\"> lead. </w:t></w:r><w:moveToRangeStart w:id=\"603\" w:name=\"sm1\"/><w:moveTo w:id=\"604\" w:author=\"Ed\"><w:r><w:t>Tail moves.</w:t></w:r></w:moveTo><w:moveToRangeEnd w:id=\"603\"/><w:r><w:t xml:space=\"preserve\"> Middle stays. </w:t></w:r><w:moveFromRangeStart w:id=\"605\" w:name=\"sm1\"/><w:moveFrom w:id=\"606\" w:author=\"Ed\"><w:r><w:delText>Tail moves.</w:delText></w:r></w:moveFrom><w:moveFromRangeEnd w:id=\"605\"/>",
                )
                .into_bytes()
            } else {
                buf
            }
        },
        &[],
    );
    let sh_path = tmp.path().join("shift-ed.docx");
    std::fs::write(&sh_path, &sh_ed).unwrap();
    let (plan_sh, sess_sh) = inspect_docx(&p, &sh_path).unwrap();
    apply_docx_review(
        &p.shared(),
        &sess_sh,
        &DocxReviewApplyRequest {
            review_token: plan_sh.review_token.clone(),
            expected_instance: plan_sh.project_instance.clone(),
            decisions: default_decisions(&plan_sh),
            accepted_chapter_renames: vec![],
        },
    )
    .unwrap();
    assert_eq!(
        p.doc_read(&s_shift.id).unwrap().body,
        "Much longer replacement lead. Tail moves. Middle stays.",
        "same-scene move + earlier length-changing replacement must compose on immutable coordinates"
    );

    let preset = default_preset(CompileFormat::Docx);
    let mut b1 = export::ir::build(&p.compile_input(&preset).unwrap(), true, &mut |_, _| {});
    let mut b2 = b1.clone();
    if let export::ir::Division::Chapter(ch) = &mut b2.divisions[0] {
        ch.scenes[0].source_hash = "different-raw-markdown-hash".into();
    }
    assert_ne!(
        export::docx::export_id_for_book(&b1, &preset),
        export::docx::export_id_for_book(&b2, &preset),
        "export_id_for_book must distinguish raw source Markdown hashes"
    );
    let _ = &mut b1;
}
