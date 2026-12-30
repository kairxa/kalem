use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use image::ImageReader;
use roxmltree::Node;

use crate::Result;

use super::parse::{collect_plain_text, is_w, push_warn, w_attr};
use super::xml::parse_xml;
use super::zip::OoxmlZip;
use super::{
    DocxFootnote, DocxMedia, DocxWarning, DocxWarningKind, MAX_FOOTNOTES, MAX_IMAGE_BYTES,
    MAX_IMAGE_DIMENSION, MAX_IMAGES_COUNT, MAX_IMAGES_TOTAL_BYTES, MAX_PART_XML_BYTES,
};

pub(super) fn read_notes(
    zip: &mut OoxmlZip<'_>,
    part: &str,
    is_endnote: bool,
) -> Result<HashMap<String, DocxFootnote>> {
    let Some(bytes) = zip.read_part(part, MAX_PART_XML_BYTES)? else {
        return Ok(HashMap::new());
    };
    let doc = parse_xml(&bytes, part)?;
    let tag = if is_endnote { "endnote" } else { "footnote" };
    let mut out = HashMap::new();
    for node in doc.descendants().filter(|n| is_w(*n, tag)) {
        if out.len() >= MAX_FOOTNOTES {
            break;
        }
        let Some(id) = w_attr(node, "id") else {
            continue;
        };
        if matches!(id, "-1" | "0") {
            continue;
        }
        if matches!(
            w_attr(node, "type"),
            Some("separator" | "continuationSeparator" | "continuationNotice")
        ) {
            continue;
        }
        let text = collect_plain_text(node);
        if !text.trim().is_empty() {
            out.insert(
                id.to_string(),
                DocxFootnote {
                    id: id.to_string(),
                    is_endnote,
                    text,
                },
            );
        }
    }
    Ok(out)
}

pub(super) fn has_nonempty_headers_or_footers(zip: &mut OoxmlZip<'_>) -> Result<bool> {
    let names: Vec<String> = zip
        .part_names()
        .into_iter()
        .filter(|n| {
            (n.starts_with("word/header") || n.starts_with("word/footer")) && n.ends_with(".xml")
        })
        .map(str::to_string)
        .collect();
    for name in names {
        if let Some(bytes) = zip.read_part(&name, MAX_PART_XML_BYTES)?
            && let Ok(doc) = parse_xml(&bytes, &name)
            && !collect_plain_text(doc.root_element()).trim().is_empty()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn load_media_parts(
    zip: &mut OoxmlZip<'_>,
    targets: &[String],
    media: &mut HashMap<String, DocxMedia>,
    warnings: &mut Vec<DocxWarning>,
    warned: &mut HashSet<DocxWarningKind>,
) -> Result<()> {
    let mut total_bytes = 0u64;
    let mut seen = HashSet::new();
    for path in targets {
        if !seen.insert(path.clone()) {
            continue;
        }
        if media.len() >= MAX_IMAGES_COUNT {
            push_warn(
                warnings,
                warned,
                DocxWarningKind::ImageUnsupported,
                Some("image limit reached".into()),
            );
            break;
        }
        let Some(bytes) = zip.read_part(path, MAX_IMAGE_BYTES)? else {
            push_warn(
                warnings,
                warned,
                DocxWarningKind::ImageMissing,
                Some(path.clone()),
            );
            continue;
        };
        if total_bytes.saturating_add(bytes.len() as u64) > MAX_IMAGES_TOTAL_BYTES {
            push_warn(
                warnings,
                warned,
                DocxWarningKind::ImageUnsupported,
                Some(path.clone()),
            );
            continue;
        }
        let dims = ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok());
        let Some((w, h)) = dims else {
            push_warn(
                warnings,
                warned,
                DocxWarningKind::ImageUnsupported,
                Some(path.clone()),
            );
            continue;
        };
        if w == 0 || h == 0 || w > MAX_IMAGE_DIMENSION || h > MAX_IMAGE_DIMENSION {
            push_warn(
                warnings,
                warned,
                DocxWarningKind::ImageUnsupported,
                Some(path.clone()),
            );
            continue;
        }
        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        let name = path.rsplit('/').next().unwrap_or("image.png").to_string();
        media.insert(
            path.clone(),
            DocxMedia {
                path: path.clone(),
                name,
                bytes,
            },
        );
    }
    Ok(())
}

pub(super) fn attr_any_ns<'a>(
    node: Node<'a, 'a>,
    local: &str,
    preferred_ns: Option<&str>,
) -> Option<&'a str> {
    if let Some(ns) = preferred_ns
        && let Some(v) = node.attribute((ns, local))
    {
        return Some(v);
    }
    node.attributes()
        .find(|a| a.name() == local)
        .map(|a| a.value())
}
