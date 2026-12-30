use std::collections::HashMap;
use std::path::Path;

use crate::model::{ImportIssueKind, ImportStage};
use crate::ooxml::md::{RenderMode, append_notes_section, plain_text};
use crate::ooxml::{
    self, DocxPara, DocxParaKind, DocxReadOptions, DocxWarningKind, MAX_MD_OUTPUT_BYTES,
    MAX_SCENES, ParsedDocx,
};
use crate::project::format::Front;
use crate::{Error, Result};

use super::{Item, Plan, Progress};

pub fn read(source: &Path, lang: &str, progress: Progress) -> Result<Plan> {
    progress(ImportStage::Reading, 0, 1);
    let parsed = ooxml::read_docx_file(source, DocxReadOptions { load_media: true })?;
    let plan = build_plan(source, &parsed, lang)?;
    progress(ImportStage::Reading, 1, 1);
    Ok(plan)
}

pub fn build_plan(source: &Path, parsed: &ParsedDocx, lang: &str) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut image_map: HashMap<String, String> = HashMap::new();
    for (path, media) in &parsed.media {
        match plan.images.add(&media.name, &media.bytes) {
            Ok(asset_file) => {
                image_map.insert(path.clone(), asset_file);
            }
            Err(_) => {
                plan.issue(
                    ImportIssueKind::ImageUnsupported,
                    &media.name,
                    Some(path.clone()),
                );
            }
        }
    }

    let mut reported_features = std::collections::HashSet::new();
    for w in &parsed.warnings {
        match w.kind {
            DocxWarningKind::Tables => {
                if reported_features.insert("tables") {
                    plan.issue(ImportIssueKind::Unsupported, "tables", None);
                }
            }
            DocxWarningKind::HeadersFooters => {
                if reported_features.insert("headers_footers") {
                    plan.issue(ImportIssueKind::Unsupported, "headers_footers", None);
                }
            }
            DocxWarningKind::TextBoxesOrObjects => {
                if reported_features.insert("text_boxes_or_objects") {
                    plan.issue(ImportIssueKind::Unsupported, "text_boxes_or_objects", None);
                }
            }
            DocxWarningKind::UnderlineAsItalic => {
                if reported_features.insert("underline_as_italic") {
                    plan.issue(ImportIssueKind::Unsupported, "underline_as_italic", None);
                }
            }
            DocxWarningKind::ResolvedComments => {
                if reported_features.insert("resolved_comments") {
                    plan.issue(
                        ImportIssueKind::Unsupported,
                        "resolved_comments",
                        w.detail.clone(),
                    );
                }
            }
            DocxWarningKind::ImageMissing => {
                plan.issue(
                    ImportIssueKind::ImageMissing,
                    w.detail.as_deref().unwrap_or("image"),
                    None,
                );
            }
            DocxWarningKind::ImageUnsupported => {
                plan.issue(
                    ImportIssueKind::ImageUnsupported,
                    w.detail.as_deref().unwrap_or("image"),
                    None,
                );
            }
            DocxWarningKind::Malformed | DocxWarningKind::CriticFallback => {
                plan.issue(
                    ImportIssueKind::Malformed,
                    w.detail.as_deref().unwrap_or("Word document"),
                    None,
                );
            }
        }
    }

    let opening_title = if lang == "id" { "Pembuka" } else { "Opening" };
    let default_title = parsed
        .title
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            source
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| opening_title.to_string());

    let has_h1 = parsed
        .paras
        .iter()
        .any(|p| p.kind == DocxParaKind::Heading(1) && !plain_text(&p.inlines).trim().is_empty());
    let has_h2 = parsed
        .paras
        .iter()
        .any(|p| p.kind == DocxParaKind::Heading(2) && !plain_text(&p.inlines).trim().is_empty());

    let mut total_bytes = 0usize;
    let mut scene_count = 0usize;

    if has_h1 {
        let mut lead: Vec<&DocxPara> = Vec::new();
        let mut sections: Vec<(String, Vec<&DocxPara>)> = Vec::new();
        for p in &parsed.paras {
            if p.kind == DocxParaKind::Heading(1) {
                let heading = plain_text(&p.inlines).trim().to_string();
                if !heading.is_empty() {
                    sections.push((heading, Vec::new()));
                    continue;
                }
            }
            if let Some((_, body)) = sections.last_mut() {
                body.push(p);
            } else if p.kind != DocxParaKind::Title && p.kind != DocxParaKind::Subtitle {
                lead.push(p);
            }
        }

        if let Some(body) =
            render_scene_body(&lead, parsed, &image_map, &mut plan, &mut total_bytes)?
            && !body.trim().is_empty()
        {
            scene_count += 1;
            check_scene_cap(scene_count)?;
            plan.manuscript
                .push(Item::doc(opening_title, Front::default(), body));
        }

        for (h1_title, paras) in sections {
            let section_has_h2 = paras.iter().any(|p| {
                p.kind == DocxParaKind::Heading(2) && !plain_text(&p.inlines).trim().is_empty()
            });
            if section_has_h2 {
                let mut h2_lead: Vec<&DocxPara> = Vec::new();
                let mut subs: Vec<(String, Vec<&DocxPara>)> = Vec::new();
                for p in paras {
                    if p.kind == DocxParaKind::Heading(2) {
                        let sub = plain_text(&p.inlines).trim().to_string();
                        if !sub.is_empty() {
                            subs.push((sub, Vec::new()));
                            continue;
                        }
                    }
                    if let Some((_, body)) = subs.last_mut() {
                        body.push(p);
                    } else {
                        h2_lead.push(p);
                    }
                }
                let mut children = Vec::new();
                if let Some(body) =
                    render_scene_body(&h2_lead, parsed, &image_map, &mut plan, &mut total_bytes)?
                    && !body.trim().is_empty()
                {
                    scene_count += 1;
                    check_scene_cap(scene_count)?;
                    children.push(Item::doc(opening_title, Front::default(), body));
                }
                for (h2_title, sub_paras) in subs {
                    let body = render_scene_body(
                        &sub_paras,
                        parsed,
                        &image_map,
                        &mut plan,
                        &mut total_bytes,
                    )?
                    .unwrap_or_default();
                    scene_count += 1;
                    check_scene_cap(scene_count)?;
                    children.push(Item::doc(&h2_title, Front::default(), body));
                }
                plan.manuscript
                    .push(Item::folder(&h1_title, Front::default(), children));
            } else {
                let body =
                    render_scene_body(&paras, parsed, &image_map, &mut plan, &mut total_bytes)?
                        .unwrap_or_default();
                scene_count += 1;
                check_scene_cap(scene_count)?;
                plan.manuscript
                    .push(Item::doc(&h1_title, Front::default(), body));
            }
        }
    } else if has_h2 {
        let mut lead: Vec<&DocxPara> = Vec::new();
        let mut sections: Vec<(String, Vec<&DocxPara>)> = Vec::new();
        for p in &parsed.paras {
            if p.kind == DocxParaKind::Heading(2) {
                let heading = plain_text(&p.inlines).trim().to_string();
                if !heading.is_empty() {
                    sections.push((heading, Vec::new()));
                    continue;
                }
            }
            if let Some((_, body)) = sections.last_mut() {
                body.push(p);
            } else if p.kind != DocxParaKind::Title && p.kind != DocxParaKind::Subtitle {
                lead.push(p);
            }
        }
        if let Some(body) =
            render_scene_body(&lead, parsed, &image_map, &mut plan, &mut total_bytes)?
            && !body.trim().is_empty()
        {
            scene_count += 1;
            check_scene_cap(scene_count)?;
            plan.manuscript
                .push(Item::doc(opening_title, Front::default(), body));
        }
        for (h2_title, paras) in sections {
            let body = render_scene_body(&paras, parsed, &image_map, &mut plan, &mut total_bytes)?
                .unwrap_or_default();
            scene_count += 1;
            check_scene_cap(scene_count)?;
            plan.manuscript
                .push(Item::doc(&h2_title, Front::default(), body));
        }
    } else {
        let all: Vec<&DocxPara> = parsed
            .paras
            .iter()
            .filter(|p| p.kind != DocxParaKind::Title && p.kind != DocxParaKind::Subtitle)
            .collect();
        let body = render_scene_body(&all, parsed, &image_map, &mut plan, &mut total_bytes)?
            .unwrap_or_default();
        plan.manuscript
            .push(Item::doc(&default_title, Front::default(), body));
        plan.issue(ImportIssueKind::Unsupported, "no_headings", None);
    }

    Ok(plan)
}

fn check_scene_cap(count: usize) -> Result<()> {
    if count > MAX_SCENES {
        return Err(Error::Invalid(
            "Word document exceeds the 2,000 scene import limit".into(),
        ));
    }
    Ok(())
}

fn render_scene_body(
    paras: &[&DocxPara],
    parsed: &ParsedDocx,
    image_map: &HashMap<String, String>,
    plan: &mut Plan,
    total_bytes: &mut usize,
) -> Result<Option<String>> {
    let mut blocks: Vec<String> = Vec::new();
    let mut used_notes: Vec<(String, bool)> = Vec::new();
    let mut local_warns = Vec::new();
    let mut budget =
        crate::ooxml::OutputBudget::new(MAX_MD_OUTPUT_BYTES.saturating_sub(*total_bytes));
    for p in paras {
        let rendered = crate::ooxml::md::render_paragraph_budgeted(
            p,
            RenderMode::CriticMarkup,
            &parsed.comments,
            image_map,
            &mut used_notes,
            &mut local_warns,
            &mut budget,
        )?;
        if !rendered.is_empty() {
            blocks.push(rendered);
        }
    }
    for w in local_warns {
        plan.issue(
            ImportIssueKind::Malformed,
            w.detail.as_deref().unwrap_or("Word markup"),
            None,
        );
    }
    if blocks.is_empty() {
        return Ok(None);
    }
    let mut body = join_blocks(&blocks);
    append_notes_section(&mut body, &used_notes, &parsed.footnotes, &parsed.endnotes);
    *total_bytes = total_bytes.saturating_add(body.len());
    if *total_bytes > MAX_MD_OUTPUT_BYTES {
        return Err(Error::Invalid(
            "Word document expanded text exceeds the 32 MB import limit".into(),
        ));
    }
    Ok(Some(body))
}

fn join_blocks(blocks: &[String]) -> String {
    let mut out = String::new();
    for (idx, block) in blocks.iter().enumerate() {
        if idx > 0 {
            let prev_list = is_list_line(&blocks[idx - 1]);
            let cur_list = is_list_line(block);
            if prev_list && cur_list {
                out.push('\n');
            } else {
                out.push_str("\n\n");
            }
        }
        out.push_str(block);
    }
    out
}

fn is_list_line(s: &str) -> bool {
    let trimmed = s.trim_start();
    trimmed.starts_with("- ") || trimmed.starts_with("1. ")
}
