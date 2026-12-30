use std::collections::HashMap;
use std::sync::Arc;

use crate::export::safe_url::normalize_safe_url;
use crate::{Error, Result};

use super::xml::parse_xml;
use super::{MAX_ATTR_STRING_BYTES, fmt_err};

pub const OPC_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
pub const REL_HYPERLINK: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
pub const REL_IMAGE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
pub const REL_OFFICE_DOC: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelTarget {
    Internal(Arc<str>),
    ExternalHyperlink(Arc<str>),
    ExternalUnsafe,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relationship {
    pub id: String,
    pub rel_type: String,
    pub target: RelTarget,
}

pub type RelMap = HashMap<String, Relationship>;

pub fn parse_rels(bytes: &[u8], owner_part: &str) -> Result<RelMap> {
    let part_label = rels_path_for(owner_part);
    let doc = parse_xml(bytes, &part_label)?;
    let root = doc.root_element();
    if root.tag_name().name() != "Relationships" || root.tag_name().namespace() != Some(OPC_REL_NS)
    {
        return Err(fmt_err(&part_label, "invalid OPC relationships root"));
    }
    let base_dir = parent_dir(owner_part);
    let mut map = HashMap::new();
    for child in root.children().filter(|n| n.is_element()) {
        if child.tag_name().name() != "Relationship"
            || child.tag_name().namespace() != Some(OPC_REL_NS)
        {
            continue;
        }
        let id = child
            .attribute("Id")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| fmt_err(&part_label, "relationship missing Id"))?;
        if map.contains_key(id) {
            return Err(fmt_err(
                &part_label,
                format!("duplicate relationship Id `{id}`"),
            ));
        }
        let rel_type = child.attribute("Type").unwrap_or_default().to_string();
        let raw_target = child.attribute("Target").unwrap_or_default();
        let mode = child.attribute("TargetMode").unwrap_or("Internal");
        let target = match mode {
            "Internal" => RelTarget::Internal(Arc::from(resolve_internal(
                base_dir,
                raw_target,
                &part_label,
            )?)),
            "External" => {
                if rel_type == REL_HYPERLINK && raw_target.len() <= MAX_ATTR_STRING_BYTES {
                    match normalize_safe_url(raw_target) {
                        Some(url) if url.len() <= MAX_ATTR_STRING_BYTES => {
                            RelTarget::ExternalHyperlink(Arc::from(url))
                        }
                        _ => RelTarget::ExternalUnsafe,
                    }
                } else {
                    RelTarget::ExternalUnsafe
                }
            }
            other => {
                return Err(fmt_err(
                    &part_label,
                    format!("unsupported TargetMode `{other}`"),
                ));
            }
        };
        map.insert(
            id.to_string(),
            Relationship {
                id: id.to_string(),
                rel_type,
                target,
            },
        );
    }
    Ok(map)
}

pub fn rels_path_for(part: &str) -> String {
    if part.is_empty() {
        return "_rels/.rels".to_string();
    }
    match part.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

fn parent_dir(part: &str) -> &str {
    match part.rsplit_once('/') {
        Some((dir, _)) => dir,
        None => "",
    }
}

pub fn resolve_internal(base_dir: &str, raw_target: &str, label: &str) -> Result<String> {
    if raw_target.is_empty()
        || raw_target.contains('\\')
        || raw_target.bytes().any(|b| b == 0 || b < 0x20 || b == 0x7f)
    {
        return Err(Error::Invalid(format!(
            "{label}: invalid internal relationship target"
        )));
    }
    let (rooted, rest) = match raw_target.strip_prefix('/') {
        Some(stripped) => (true, stripped),
        None => (false, raw_target),
    };
    let mut parts: Vec<&str> = if rooted || base_dir.is_empty() {
        Vec::new()
    } else {
        base_dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for seg in rest.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if parts.pop().is_none() {
                return Err(Error::Invalid(format!(
                    "{label}: internal target escapes package root"
                )));
            }
            continue;
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        return Err(Error::Invalid(format!(
            "{label}: internal target resolves to empty path"
        )));
    }
    Ok(parts.join("/"))
}
