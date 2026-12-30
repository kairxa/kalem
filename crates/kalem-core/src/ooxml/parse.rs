use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use roxmltree::Node;

use crate::Result;

use super::opc::{self, REL_IMAGE, REL_OFFICE_DOC, RelMap, RelTarget};
use super::parts::{attr_any_ns, has_nonempty_headers_or_footers, load_media_parts, read_notes};
use super::ruby::{parse_ruby, ruby_plain_accepted};
use super::xml::parse_xml;
use super::zip::OoxmlZip;
use super::{
    DocxBookmarkEvent, DocxComment, DocxInline, DocxListInfo, DocxPara, DocxParaKind,
    DocxReadOptions, DocxRevKind, DocxRevMeta, DocxWarning, DocxWarningKind, MAX_ATTR_STRING_BYTES,
    MAX_COMMENTS, MAX_DOCUMENT_XML_BYTES, MAX_MD_OUTPUT_BYTES, MAX_PART_XML_BYTES, OutputBudget,
    ParsedDocx, fmt_err,
};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const W15_NS: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const MAX_STYLE_DEPTH: usize = 32;

#[derive(Debug, Default)]
struct StyleDef {
    name: Option<String>,
    based_on: Option<String>,
    outline_lvl: Option<u8>,
}

#[derive(Debug, Default)]
struct StyleTable {
    styles: HashMap<String, StyleDef>,
}

impl StyleTable {
    fn resolve_kind(&self, style_id: &str) -> Option<DocxParaKind> {
        let mut cur = Some(style_id);
        let mut seen = HashSet::new();
        let mut depth = 0usize;
        while let Some(id) = cur {
            if depth >= MAX_STYLE_DEPTH || !seen.insert(id) {
                break;
            }
            depth += 1;
            if let Some(k) = kind_from_name(id) {
                return Some(k);
            }
            if let Some(def) = self.styles.get(id) {
                if let Some(name) = def.name.as_deref()
                    && let Some(k) = kind_from_name(name)
                {
                    return Some(k);
                }
                if let Some(lvl) = def.outline_lvl {
                    return Some(DocxParaKind::Heading((lvl + 1).clamp(1, 6)));
                }
                cur = def.based_on.as_deref();
            } else {
                break;
            }
        }
        None
    }
}

fn kind_from_name(raw: &str) -> Option<DocxParaKind> {
    let low = raw.trim().to_ascii_lowercase();
    let compact: String = low.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    match compact.as_str() {
        "title" => Some(DocxParaKind::Title),
        "subtitle" => Some(DocxParaKind::Subtitle),
        "heading1" | "h1" => Some(DocxParaKind::Heading(1)),
        "heading2" | "h2" => Some(DocxParaKind::Heading(2)),
        "heading3" | "h3" => Some(DocxParaKind::Heading(3)),
        "heading4" | "h4" => Some(DocxParaKind::Heading(4)),
        "heading5" | "h5" => Some(DocxParaKind::Heading(5)),
        "heading6" | "h6" => Some(DocxParaKind::Heading(6)),
        "quote" | "intensequote" | "blocktext" | "blockquote" => Some(DocxParaKind::Quote),
        _ => None,
    }
}

#[derive(Debug, Default)]
struct NumberingTable {
    abstract_levels: HashMap<(String, u8), bool>,
    num_to_abstract: HashMap<String, String>,
}

impl NumberingTable {
    fn is_ordered(&self, num_id: &str, ilvl: u8) -> bool {
        let Some(abs) = self.num_to_abstract.get(num_id) else {
            return false;
        };
        self.abstract_levels
            .get(&(abs.clone(), ilvl))
            .copied()
            .unwrap_or(false)
    }
}

pub(super) fn parse_archive(
    zip: &mut OoxmlZip<'_>,
    blake3: String,
    opts: DocxReadOptions,
) -> Result<ParsedDocx> {
    let doc_part = find_document_part(zip)?;
    let doc_bytes = zip
        .read_part(&doc_part, MAX_DOCUMENT_XML_BYTES)?
        .ok_or_else(|| crate::import::refused("not_docx"))?;

    let doc_rels = read_rels(zip, &doc_part)?;
    let styles = read_styles(zip)?;
    let numbering = read_numbering(zip)?;
    let (comments, resolved_comments_count) = read_comments(zip)?;
    let footnotes = read_notes(zip, "word/footnotes.xml", false)?;
    let endnotes = read_notes(zip, "word/endnotes.xml", true)?;

    let mut warnings = Vec::new();
    let mut warned = HashSet::new();
    if has_nonempty_headers_or_footers(zip)? {
        push_warn(
            &mut warnings,
            &mut warned,
            DocxWarningKind::HeadersFooters,
            None,
        );
    }
    if resolved_comments_count > 0 {
        push_warn(
            &mut warnings,
            &mut warned,
            DocxWarningKind::ResolvedComments,
            Some(resolved_comments_count.to_string()),
        );
    }

    let doc_xml = parse_xml(&doc_bytes, &doc_part)?;
    let body = doc_xml
        .descendants()
        .find(|n| is_w(*n, "body"))
        .ok_or_else(|| fmt_err(&doc_part, "missing w:body"))?;

    let mut ctx = ParseCtx {
        styles: &styles,
        numbering: &numbering,
        rels: &doc_rels,
        warnings: &mut warnings,
        warned: &mut warned,
        media_targets: Vec::new(),
        media_seen: HashSet::new(),
        move_from_ranges: Vec::new(),
        move_to_ranges: Vec::new(),
        budget: OutputBudget::new(MAX_MD_OUTPUT_BYTES),
    };

    let mut paras = Vec::new();
    collect_blocks(body, &mut ctx, &mut paras, false)?;

    let title = paras.iter().find_map(|p| {
        (p.kind == DocxParaKind::Title)
            .then(|| super::md::plain_text(&p.inlines))
            .filter(|s| !s.trim().is_empty())
    });

    let mut media = HashMap::new();
    if opts.load_media {
        load_media_parts(
            zip,
            &ctx.media_targets,
            &mut media,
            &mut warnings,
            &mut warned,
        )?;
    }

    Ok(ParsedDocx {
        blake3,
        title,
        paras,
        comments,
        footnotes,
        endnotes,
        media,
        warnings,
        resolved_comments_count,
    })
}

fn find_document_part(zip: &mut OoxmlZip<'_>) -> Result<String> {
    if let Some(root_rels_bytes) = zip.read_part("_rels/.rels", MAX_PART_XML_BYTES)? {
        let rels = opc::parse_rels(&root_rels_bytes, "")?;
        if let Some(rel) = rels.values().find(|r| r.rel_type == REL_OFFICE_DOC)
            && let RelTarget::Internal(target) = &rel.target
            && zip.has_part(target)
        {
            return Ok(target.to_string());
        }
    }
    if zip.has_part("word/document.xml") {
        return Ok("word/document.xml".to_string());
    }
    Err(crate::import::refused("not_docx"))
}

fn read_rels(zip: &mut OoxmlZip<'_>, owner: &str) -> Result<RelMap> {
    let rels_path = opc::rels_path_for(owner);
    match zip.read_part(&rels_path, MAX_PART_XML_BYTES)? {
        Some(bytes) => opc::parse_rels(&bytes, owner),
        None => Ok(HashMap::new()),
    }
}

fn read_styles(zip: &mut OoxmlZip<'_>) -> Result<StyleTable> {
    let Some(bytes) = zip.read_part("word/styles.xml", MAX_PART_XML_BYTES)? else {
        return Ok(StyleTable::default());
    };
    let doc = parse_xml(&bytes, "word/styles.xml")?;
    let mut table = StyleTable::default();
    for node in doc.descendants().filter(|n| is_w(*n, "style")) {
        let Some(id) = w_attr(node, "styleId") else {
            continue;
        };
        let mut def = StyleDef::default();
        for child in node.children().filter(|n| n.is_element()) {
            if is_w(child, "name") {
                def.name = w_attr(child, "val").map(str::to_string);
            } else if is_w(child, "basedOn") {
                def.based_on = w_attr(child, "val").map(str::to_string);
            } else if is_w(child, "pPr") {
                for p in child.children() {
                    if is_w(p, "outlineLvl")
                        && let Some(v) = w_attr(p, "val").and_then(|s| s.parse::<u8>().ok())
                        && v < 6
                    {
                        def.outline_lvl = Some(v);
                    }
                }
            }
        }
        table.styles.insert(id.to_string(), def);
    }
    Ok(table)
}

fn read_numbering(zip: &mut OoxmlZip<'_>) -> Result<NumberingTable> {
    let Some(bytes) = zip.read_part("word/numbering.xml", MAX_PART_XML_BYTES)? else {
        return Ok(NumberingTable::default());
    };
    let doc = parse_xml(&bytes, "word/numbering.xml")?;
    let mut table = NumberingTable::default();
    for node in doc.root_element().children().filter(|n| n.is_element()) {
        if is_w(node, "abstractNum") {
            let Some(abs_id) = w_attr(node, "abstractNumId") else {
                continue;
            };
            for lvl in node.children().filter(|n| is_w(*n, "lvl")) {
                let ilvl = w_attr(lvl, "ilvl")
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(0);
                let ordered = lvl
                    .children()
                    .find(|n| is_w(*n, "numFmt"))
                    .and_then(|n| w_attr(n, "val"))
                    .is_some_and(|fmt| fmt != "bullet" && fmt != "none");
                table
                    .abstract_levels
                    .insert((abs_id.to_string(), ilvl), ordered);
            }
        } else if is_w(node, "num") {
            let Some(num_id) = w_attr(node, "numId") else {
                continue;
            };
            if let Some(abs_id) = node
                .children()
                .find(|n| is_w(*n, "abstractNumId"))
                .and_then(|n| w_attr(n, "val"))
            {
                table
                    .num_to_abstract
                    .insert(num_id.to_string(), abs_id.to_string());
            }
        }
    }
    Ok(table)
}

fn read_comments(zip: &mut OoxmlZip<'_>) -> Result<(HashMap<String, DocxComment>, u32)> {
    let Some(bytes) = zip.read_part("word/comments.xml", MAX_PART_XML_BYTES)? else {
        return Ok((HashMap::new(), 0));
    };
    let doc = parse_xml(&bytes, "word/comments.xml")?;
    let mut ext_parent: HashMap<String, String> = HashMap::new();
    let mut ext_done: HashMap<String, bool> = HashMap::new();

    if let Some(ext_bytes) = zip.read_part("word/commentsExtended.xml", MAX_PART_XML_BYTES)? {
        let ext_doc = parse_xml(&ext_bytes, "word/commentsExtended.xml")?;
        for node in ext_doc
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "commentEx")
        {
            let para_id = attr_any_ns(node, "paraId", Some(W15_NS));
            if let Some(pid) = para_id {
                if let Some(parent) = attr_any_ns(node, "paraIdParent", Some(W15_NS)) {
                    ext_parent.insert(pid.to_string(), parent.to_string());
                }
                let done = attr_any_ns(node, "done", Some(W15_NS))
                    .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
                ext_done.insert(pid.to_string(), done);
            }
        }
    }

    let mut raw: Vec<DocxComment> = Vec::new();
    for node in doc.descendants().filter(|n| is_w(*n, "comment")) {
        if raw.len() >= MAX_COMMENTS {
            break;
        }
        let Some(id) = w_attr(node, "id") else {
            continue;
        };
        let author = w_attr(node, "author").map(str::to_string);
        let date = w_attr(node, "date").map(str::to_string);
        let para_id = node
            .descendants()
            .filter(|n| is_w(*n, "p"))
            .find_map(|p| attr_any_ns(p, "paraId", None))
            .map(str::to_string);
        let text = collect_plain_text(node);
        let done = para_id
            .as_deref()
            .and_then(|pid| ext_done.get(pid).copied())
            .unwrap_or(false);
        let parent_para_id = para_id
            .as_deref()
            .and_then(|pid| ext_parent.get(pid).cloned());
        raw.push(DocxComment {
            id: id.to_string(),
            para_id,
            author,
            date,
            text,
            done,
            parent_para_id,
            replies: Vec::new(),
        });
    }

    let mut para_to_id: HashMap<String, String> = HashMap::new();
    for c in &raw {
        if let Some(pid) = &c.para_id {
            para_to_id.insert(pid.clone(), c.id.clone());
        }
    }

    let mut resolved_count = 0u32;
    let mut roots: HashMap<String, DocxComment> = HashMap::new();
    let mut replies: Vec<(String, DocxComment)> = Vec::new();
    for c in raw {
        if let Some(parent_pid) = &c.parent_para_id
            && let Some(parent_id) = para_to_id.get(parent_pid)
            && parent_id != &c.id
        {
            replies.push((parent_id.clone(), c));
            continue;
        }
        if c.done {
            resolved_count += 1;
        }
        roots.insert(c.id.clone(), c);
    }
    for (parent_id, reply) in replies {
        if let Some(parent) = roots.get_mut(&parent_id) {
            parent.replies.push(reply);
        } else {
            if reply.done {
                resolved_count += 1;
            }
            roots.insert(reply.id.clone(), reply);
        }
    }
    Ok((roots, resolved_count))
}

pub(super) struct ParseCtx<'a> {
    styles: &'a StyleTable,
    numbering: &'a NumberingTable,
    rels: &'a RelMap,
    pub(super) warnings: &'a mut Vec<DocxWarning>,
    pub(super) warned: &'a mut HashSet<DocxWarningKind>,
    media_targets: Vec<String>,
    media_seen: HashSet<Arc<str>>,
    move_from_ranges: Vec<(String, String)>,
    move_to_ranges: Vec<(String, String)>,
    pub(super) budget: OutputBudget,
}

fn collect_blocks(
    container: Node<'_, '_>,
    ctx: &mut ParseCtx<'_>,
    out: &mut Vec<DocxPara>,
    from_table: bool,
) -> Result<()> {
    let mut pending_bm_before: Vec<DocxBookmarkEvent> = Vec::new();
    for child in container.children().filter(|n| n.is_element()) {
        if is_w(child, "bookmarkStart") {
            if let (Some(id), Some(name)) = (w_attr(child, "id"), w_attr(child, "name")) {
                pending_bm_before.push(DocxBookmarkEvent {
                    id: cap_str(id),
                    name: cap_str(name),
                    is_start: true,
                });
            }
        } else if is_w(child, "bookmarkEnd") {
            if let Some(id) = w_attr(child, "id") {
                if let Some(last) = out.last_mut() {
                    last.bookmarks_after.push(DocxBookmarkEvent {
                        id: cap_str(id),
                        name: String::new(),
                        is_start: false,
                    });
                } else {
                    pending_bm_before.push(DocxBookmarkEvent {
                        id: cap_str(id),
                        name: String::new(),
                        is_start: false,
                    });
                }
            }
        } else if is_w(child, "moveFromRangeStart") {
            if let (Some(id), Some(name)) = (w_attr(child, "id"), w_attr(child, "name")) {
                ctx.move_from_ranges.push((cap_str(id), cap_str(name)));
            }
        } else if is_w(child, "moveFromRangeEnd") {
            if let Some(id) = w_attr(child, "id") {
                ctx.move_from_ranges.retain(|(k, _)| k != id);
            }
        } else if is_w(child, "moveToRangeStart") {
            if let (Some(id), Some(name)) = (w_attr(child, "id"), w_attr(child, "name")) {
                ctx.move_to_ranges.push((cap_str(id), cap_str(name)));
            }
        } else if is_w(child, "moveToRangeEnd") {
            if let Some(id) = w_attr(child, "id") {
                ctx.move_to_ranges.retain(|(k, _)| k != id);
            }
        } else if is_w(child, "p") {
            let mut p = parse_paragraph(child, ctx, from_table)?;
            if !pending_bm_before.is_empty() {
                p.bookmarks_before
                    .splice(0..0, std::mem::take(&mut pending_bm_before));
            }
            out.push(p);
        } else if is_w(child, "tbl") {
            push_warn(ctx.warnings, ctx.warned, DocxWarningKind::Tables, None);
            for tr in child.children().filter(|n| is_w(*n, "tr")) {
                for tc in tr.children().filter(|n| is_w(*n, "tc")) {
                    collect_blocks(tc, ctx, out, true)?;
                }
            }
        } else if is_w(child, "sdt")
            && let Some(sdt_content) = child.children().find(|n| is_w(*n, "sdtContent"))
        {
            collect_blocks(sdt_content, ctx, out, from_table)?;
        }
    }
    if !pending_bm_before.is_empty()
        && let Some(last) = out.last_mut()
    {
        last.bookmarks_after.extend(pending_bm_before);
    }
    Ok(())
}

fn parse_paragraph(p: Node<'_, '_>, ctx: &mut ParseCtx<'_>, from_table: bool) -> Result<DocxPara> {
    let mut kind = DocxParaKind::Normal;
    let mut centered = false;
    let mut bottom_border = false;
    let mut ppr_rev = None;

    if let Some(ppr) = p.children().find(|n| is_w(*n, "pPr")) {
        for prop in ppr.children().filter(|n| n.is_element()) {
            if is_w(prop, "pStyle") {
                if let Some(style_id) = w_attr(prop, "val")
                    && let Some(resolved) = ctx.styles.resolve_kind(style_id)
                {
                    kind = resolved;
                }
            } else if is_w(prop, "outlineLvl") {
                if kind == DocxParaKind::Normal
                    && let Some(v) = w_attr(prop, "val").and_then(|s| s.parse::<u8>().ok())
                    && v < 6
                {
                    kind = DocxParaKind::Heading(v + 1);
                }
            } else if is_w(prop, "numPr") {
                let num_id = prop
                    .children()
                    .find(|n| is_w(*n, "numId"))
                    .and_then(|n| w_attr(n, "val"));
                let ilvl = prop
                    .children()
                    .find(|n| is_w(*n, "ilvl"))
                    .and_then(|n| w_attr(n, "val"))
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(0);
                if let Some(nid) = num_id
                    && nid != "0"
                {
                    kind = DocxParaKind::ListItem(DocxListInfo {
                        ordered: ctx.numbering.is_ordered(nid, ilvl),
                        level: ilvl.min(6),
                    });
                }
            } else if is_w(prop, "jc") {
                centered = matches!(w_attr(prop, "val"), Some("center"));
            } else if is_w(prop, "pBdr") {
                bottom_border = prop.children().any(|n| is_w(n, "bottom"));
            } else if is_w(prop, "rPr") {
                for rchild in prop.children().filter(|n| n.is_element()) {
                    if is_w(rchild, "ins") {
                        ppr_rev = Some(Arc::new(rev_meta(rchild, DocxRevKind::Insert, None)));
                    } else if is_w(rchild, "del") {
                        ppr_rev = Some(Arc::new(rev_meta(rchild, DocxRevKind::Delete, None)));
                    } else if is_w(rchild, "moveFrom") {
                        let mg = ctx.move_from_ranges.last().map(|(_, name)| name.clone());
                        ppr_rev = Some(Arc::new(rev_meta(rchild, DocxRevKind::MoveFrom, mg)));
                    } else if is_w(rchild, "moveTo") {
                        let mg = ctx.move_to_ranges.last().map(|(_, name)| name.clone());
                        ppr_rev = Some(Arc::new(rev_meta(rchild, DocxRevKind::MoveTo, mg)));
                    }
                }
            }
        }
    }

    let mut inlines = Vec::new();
    let mut bookmarks_before = Vec::new();
    let mut bookmarks_after = Vec::new();
    collect_inlines(
        p,
        ctx,
        None,
        &mut inlines,
        &mut bookmarks_before,
        &mut bookmarks_after,
    )?;

    if kind == DocxParaKind::Normal {
        let plain = super::md::plain_text(&inlines);
        let trimmed = plain.trim();
        let has_revs = inlines.iter().any(|i| {
            matches!(
                i,
                DocxInline::Text { rev: Some(_), .. }
                    | DocxInline::Ruby { rev: Some(_), .. }
                    | DocxInline::CommentStart { .. }
                    | DocxInline::CommentRef { .. }
            )
        });
        if !has_revs
            && ((centered
                && matches!(
                    trimmed,
                    "#" | "* * *" | "***" | "---" | "\u{2042}" | "\u{2767}"
                ))
                || (trimmed.is_empty() && bottom_border))
        {
            kind = DocxParaKind::SceneBreak;
        }
    }

    Ok(DocxPara {
        kind,
        inlines,
        ppr_rev,
        bookmarks_before,
        bookmarks_after,
        from_table,
    })
}

fn collect_inlines(
    parent: Node<'_, '_>,
    ctx: &mut ParseCtx<'_>,
    active_rev: Option<&Arc<DocxRevMeta>>,
    out: &mut Vec<DocxInline>,
    bm_before: &mut Vec<DocxBookmarkEvent>,
    bm_after: &mut Vec<DocxBookmarkEvent>,
) -> Result<()> {
    for child in parent.children().filter(|n| n.is_element()) {
        if is_w(child, "pPr") {
            continue;
        } else if is_w(child, "bookmarkStart") {
            if let (Some(id), Some(name)) = (w_attr(child, "id"), w_attr(child, "name")) {
                if out.is_empty() {
                    bm_before.push(DocxBookmarkEvent {
                        id: id.to_string(),
                        name: name.to_string(),
                        is_start: true,
                    });
                } else {
                    out.push(DocxInline::BookmarkStart {
                        id: id.to_string(),
                        name: name.to_string(),
                    });
                }
            }
        } else if is_w(child, "bookmarkEnd") {
            if let Some(id) = w_attr(child, "id") {
                out.push(DocxInline::BookmarkEnd { id: id.to_string() });
            }
        } else if is_w(child, "commentRangeStart") {
            if let Some(id) = w_attr(child, "id") {
                out.push(DocxInline::CommentStart { id: id.to_string() });
            }
        } else if is_w(child, "commentRangeEnd") {
            if let Some(id) = w_attr(child, "id") {
                out.push(DocxInline::CommentEnd { id: id.to_string() });
            }
        } else if is_w(child, "ins") {
            let meta = Arc::new(rev_meta(child, DocxRevKind::Insert, None));
            collect_inlines(child, ctx, Some(&meta), out, bm_before, bm_after)?;
        } else if is_w(child, "del") {
            let meta = Arc::new(rev_meta(child, DocxRevKind::Delete, None));
            collect_inlines(child, ctx, Some(&meta), out, bm_before, bm_after)?;
        } else if is_w(child, "moveFrom") {
            let name = ctx.move_from_ranges.last().map(|(_, n)| n.clone());
            let meta = Arc::new(rev_meta(child, DocxRevKind::MoveFrom, name));
            collect_inlines(child, ctx, Some(&meta), out, bm_before, bm_after)?;
        } else if is_w(child, "moveTo") {
            let name = ctx.move_to_ranges.last().map(|(_, n)| n.clone());
            let meta = Arc::new(rev_meta(child, DocxRevKind::MoveTo, name));
            collect_inlines(child, ctx, Some(&meta), out, bm_before, bm_after)?;
        } else if is_w(child, "moveFromRangeStart") {
            if let (Some(id), Some(name)) = (w_attr(child, "id"), w_attr(child, "name")) {
                ctx.move_from_ranges.push((cap_str(id), cap_str(name)));
            }
        } else if is_w(child, "moveFromRangeEnd") {
            if let Some(id) = w_attr(child, "id") {
                ctx.move_from_ranges.retain(|(k, _)| k != id);
            }
        } else if is_w(child, "moveToRangeStart") {
            if let (Some(id), Some(name)) = (w_attr(child, "id"), w_attr(child, "name")) {
                ctx.move_to_ranges.push((cap_str(id), cap_str(name)));
            }
        } else if is_w(child, "moveToRangeEnd") {
            if let Some(id) = w_attr(child, "id") {
                ctx.move_to_ranges.retain(|(k, _)| k != id);
            }
        } else if is_w(child, "hyperlink") {
            let mut kids = Vec::new();
            collect_inlines(child, ctx, active_rev, &mut kids, bm_before, bm_after)?;
            let url = child
                .attribute((R_NS, "id"))
                .and_then(|rid| ctx.rels.get(rid))
                .and_then(|rel| match &rel.target {
                    RelTarget::ExternalHyperlink(u) => Some(Arc::clone(u)),
                    _ => None,
                });
            match url {
                Some(u) => out.push(DocxInline::Link {
                    url: u,
                    children: kids,
                }),
                None => out.extend(kids),
            }
        } else if is_w(child, "r") {
            parse_run(child, ctx, active_rev, out)?;
        } else if is_w(child, "ruby") {
            parse_ruby(
                child, ctx, active_rev, false, false, false, false, false, out,
            )?;
        } else if is_w(child, "smartTag") || is_w(child, "sdt") {
            let target = child
                .children()
                .find(|n| is_w(*n, "sdtContent"))
                .unwrap_or(child);
            collect_inlines(target, ctx, active_rev, out, bm_before, bm_after)?;
        } else if is_w(child, "txbxContent") || is_w(child, "pict") || is_w(child, "object") {
            push_warn(
                ctx.warnings,
                ctx.warned,
                DocxWarningKind::TextBoxesOrObjects,
                None,
            );
        }
    }
    while let Some(DocxInline::BookmarkEnd { id }) = out.last() {
        let id = id.clone();
        out.pop();
        bm_after.push(DocxBookmarkEvent {
            id,
            name: String::new(),
            is_start: false,
        });
    }
    Ok(())
}

fn parse_run(
    r: Node<'_, '_>,
    ctx: &mut ParseCtx<'_>,
    active_rev: Option<&Arc<DocxRevMeta>>,
    out: &mut Vec<DocxInline>,
) -> Result<()> {
    let (mut bold, mut italic, mut strike, mut underline, mut code) =
        (false, false, false, false, false);
    if let Some(rpr) = r.children().find(|n| is_w(*n, "rPr")) {
        for p in rpr.children().filter(|n| n.is_element()) {
            if is_w(p, "b") {
                bold = bool_prop(p);
            } else if is_w(p, "i") {
                italic = bool_prop(p);
            } else if is_w(p, "strike") || is_w(p, "dstrike") {
                strike = bool_prop(p);
            } else if is_w(p, "u") {
                underline = w_attr(p, "val").is_none_or(|v| v != "none");
            } else if is_w(p, "rFonts") {
                let font = w_attr(p, "ascii")
                    .or_else(|| w_attr(p, "hAnsi"))
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if font.contains("mono")
                    || font.contains("courier")
                    || font.contains("consolas")
                    || font.contains("menlo")
                {
                    code = true;
                }
            }
        }
    }
    if underline {
        push_warn(
            ctx.warnings,
            ctx.warned,
            DocxWarningKind::UnderlineAsItalic,
            None,
        );
    }

    for child in r.children().filter(|n| n.is_element()) {
        if is_w(child, "t") || is_w(child, "delText") {
            let text = child.text().unwrap_or_default();
            if !text.is_empty() {
                ctx.budget.charge(text.len())?;
                out.push(DocxInline::Text {
                    text: text.to_string(),
                    bold,
                    italic,
                    strike,
                    underline,
                    code,
                    rev: active_rev.map(Arc::clone),
                });
            }
        } else if is_w(child, "tab") {
            ctx.budget.charge(1)?;
            out.push(DocxInline::Text {
                text: "\t".to_string(),
                bold,
                italic,
                strike,
                underline,
                code,
                rev: active_rev.map(Arc::clone),
            });
        } else if is_w(child, "br") || is_w(child, "cr") {
            ctx.budget.charge(1)?;
            out.push(DocxInline::LineBreak {
                rev: active_rev.map(Arc::clone),
            });
        } else if is_w(child, "footnoteReference") {
            if let Some(id) = w_attr(child, "id")
                && !matches!(id, "-1" | "0")
            {
                out.push(DocxInline::FootnoteRef {
                    id: cap_str(id),
                    is_endnote: false,
                });
            }
        } else if is_w(child, "endnoteReference") {
            if let Some(id) = w_attr(child, "id")
                && !matches!(id, "-1" | "0")
            {
                out.push(DocxInline::FootnoteRef {
                    id: cap_str(id),
                    is_endnote: true,
                });
            }
        } else if is_w(child, "commentReference") {
            if let Some(id) = w_attr(child, "id") {
                out.push(DocxInline::CommentRef { id: cap_str(id) });
            }
        } else if is_w(child, "ruby") {
            parse_ruby(
                child, ctx, active_rev, bold, italic, strike, underline, code, out,
            )?;
        } else if is_w(child, "drawing") {
            parse_drawing(child, ctx, out)?;
        } else if is_w(child, "object") || is_w(child, "pict") {
            push_warn(
                ctx.warnings,
                ctx.warned,
                DocxWarningKind::TextBoxesOrObjects,
                None,
            );
        }
    }
    Ok(())
}

fn parse_drawing(
    drawing: Node<'_, '_>,
    ctx: &mut ParseCtx<'_>,
    out: &mut Vec<DocxInline>,
) -> Result<()> {
    let has_txbx = drawing.descendants().any(|n| is_w(n, "txbxContent"));
    let blip = drawing
        .descendants()
        .find(|n| n.tag_name().name() == "blip" && n.tag_name().namespace() == Some(A_NS));
    let Some(blip_node) = blip else {
        push_warn(
            ctx.warnings,
            ctx.warned,
            DocxWarningKind::TextBoxesOrObjects,
            None,
        );
        return Ok(());
    };
    if has_txbx {
        push_warn(
            ctx.warnings,
            ctx.warned,
            DocxWarningKind::TextBoxesOrObjects,
            None,
        );
    }
    let alt = cap_str(
        drawing
            .descendants()
            .find(|n| n.tag_name().name() == "docPr")
            .and_then(|n| n.attribute("descr").or_else(|| n.attribute("name")))
            .unwrap_or_default(),
    );
    ctx.budget.charge(alt.len())?;
    let Some(rid) = blip_node.attribute((R_NS, "embed")) else {
        push_warn(
            ctx.warnings,
            ctx.warned,
            DocxWarningKind::ImageUnsupported,
            Some("external linked image".into()),
        );
        return Ok(());
    };
    let target = ctx.rels.get(rid).and_then(|rel| {
        if rel.rel_type != REL_IMAGE {
            return None;
        }
        match &rel.target {
            RelTarget::Internal(p) => Some(Arc::clone(p)),
            _ => None,
        }
    });
    if let Some(t) = &target {
        if ctx.media_seen.insert(Arc::clone(t)) {
            ctx.media_targets.push(t.to_string());
        }
    } else {
        push_warn(
            ctx.warnings,
            ctx.warned,
            DocxWarningKind::ImageUnsupported,
            Some(cap_str(rid)),
        );
    }
    out.push(DocxInline::Image {
        rel_id: cap_str(rid),
        alt,
        target,
    });
    Ok(())
}

fn cap_str(s: &str) -> String {
    if s.len() <= MAX_ATTR_STRING_BYTES {
        return s.to_string();
    }
    let mut end = MAX_ATTR_STRING_BYTES;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

pub(super) fn rev_meta(
    node: Node<'_, '_>,
    kind: DocxRevKind,
    move_name: Option<String>,
) -> DocxRevMeta {
    DocxRevMeta {
        id: cap_str(w_attr(node, "id").unwrap_or_default()),
        kind,
        author: w_attr(node, "author").map(cap_str),
        date: w_attr(node, "date").map(cap_str),
        move_name: move_name.map(|m| cap_str(&m)),
    }
}

pub(super) fn bool_prop(node: Node<'_, '_>) -> bool {
    !matches!(w_attr(node, "val"), Some("0" | "false" | "off"))
}

pub(super) fn is_w(node: Node<'_, '_>, local: &str) -> bool {
    node.is_element()
        && node.tag_name().name() == local
        && node.tag_name().namespace() == Some(W_NS)
}

pub(super) fn w_attr<'a>(node: Node<'a, 'a>, local: &str) -> Option<&'a str> {
    node.attribute((W_NS, local))
        .or_else(|| node.attribute(local))
}

pub(super) fn collect_plain_text(node: Node<'_, '_>) -> String {
    let mut parts = Vec::new();
    let mut cur = String::new();
    collect_plain_node(node, false, &mut parts, &mut cur);
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts.join("\n")
}

fn collect_plain_node(
    node: Node<'_, '_>,
    in_deleted: bool,
    parts: &mut Vec<String>,
    cur: &mut String,
) {
    for child in node.children().filter(|n| n.is_element()) {
        let next_deleted = in_deleted || is_w(child, "del") || is_w(child, "moveFrom");
        if is_w(child, "p") {
            if !cur.is_empty() {
                parts.push(std::mem::take(cur));
            }
            collect_plain_node(child, next_deleted, parts, cur);
        } else if is_w(child, "ruby") {
            if !next_deleted {
                cur.push_str(&ruby_plain_accepted(child));
            }
        } else if is_w(child, "t") || is_w(child, "delText") {
            if let Some(t) = child.text() {
                cur.push_str(t);
            }
        } else if is_w(child, "br") || is_w(child, "cr") {
            cur.push('\n');
        } else if is_w(child, "tab") {
            cur.push('\t');
        } else {
            collect_plain_node(child, next_deleted, parts, cur);
        }
    }
}

pub(super) fn push_warn(
    warnings: &mut Vec<DocxWarning>,
    warned: &mut HashSet<DocxWarningKind>,
    kind: DocxWarningKind,
    detail: Option<String>,
) {
    if detail.is_some() || warned.insert(kind) {
        warnings.push(DocxWarning { kind, detail });
    }
}
