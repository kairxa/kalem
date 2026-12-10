use kalem_publish_client::slug::{is_valid_strict_https_url, normalize_lang_tag};
use kalem_publish_client::wire::{SiteMetadata, SupportLink};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use crate::core::project::Project;
use crate::core::project::format::ProjectFile;
use crate::core::publish_model::{PublishBookMeta, PublishSupportLink, PublishUpdateMetaInput};
use crate::core::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PublishYamlBlock {
    pub site_id: String,
    pub slug: String,
    pub kind: String,
    pub lang: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blurb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub support_links: Vec<PublishSupportLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_path: Option<String>,
}

pub(crate) fn read_binding(file: &ProjectFile) -> Option<PublishYamlBlock> {
    let val = file.extra.get("publish")?;
    serde_json::from_value(val.clone()).ok()
}

pub(crate) fn read_book_meta(file: &ProjectFile) -> PublishBookMeta {
    let binding = read_binding(file);
    let author = file
        .extra
        .get("author")
        .and_then(JsonValue::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let title = file.title.trim().to_string();
    match binding {
        Some(b) => PublishBookMeta {
            title,
            subtitle: b.subtitle,
            author,
            lang: b.lang,
            blurb: b.blurb.unwrap_or_default(),
            kind: b.kind,
            status: b.status.unwrap_or_else(|| "ongoing".to_string()),
            tags: b.tags,
            support_links: b.support_links,
            cover_path: b.cover_path,
        },
        None => PublishBookMeta {
            title,
            subtitle: None,
            author,
            lang: "en".to_string(),
            blurb: String::new(),
            kind: "serial".to_string(),
            status: "ongoing".to_string(),
            tags: Vec::new(),
            support_links: Vec::new(),
            cover_path: None,
        },
    }
}

pub(crate) fn write_binding(
    project: &mut Project,
    block: &PublishYamlBlock,
    title: Option<&str>,
    author: Option<&str>,
) -> Result<()> {
    let block_val =
        serde_json::to_value(block).map_err(|e| Error::Invalid(format!("publish yaml: {e}")))?;
    project.publish_update_project_file(|file| {
        if let Some(t) = title.map(str::trim).filter(|s| !s.is_empty()) {
            file.title = t.to_string();
        }
        if let Some(a) = author.map(str::trim).filter(|s| !s.is_empty()) {
            file.extra
                .insert("author".to_string(), JsonValue::String(a.to_string()));
        }
        file.extra.insert("publish".to_string(), block_val);
    })
}

pub(crate) fn clear_binding(project: &mut Project) -> Result<()> {
    project.publish_update_project_file(|file| {
        file.extra.remove("publish");
    })
}

pub(crate) fn apply_meta_patch(
    project: &mut Project,
    patch: &PublishUpdateMetaInput,
) -> Result<PublishBookMeta> {
    let file = project.publish_project_file()?;
    let mut block = read_binding(&file)
        .ok_or_else(|| Error::Invalid("project is not linked to a Publish site".into()))?;
    let mut title = file.title.clone();
    let mut author = file
        .extra
        .get("author")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_string();

    if let Some(t) = &patch.title {
        let clean = t.trim();
        if clean.is_empty() || clean.chars().count() > 160 {
            return Err(Error::Invalid("title must be 1..=160 characters".into()));
        }
        title = clean.to_string();
    }
    if let Some(a) = &patch.author {
        let clean = a.trim();
        if clean.is_empty() || clean.chars().count() > 120 {
            return Err(Error::Invalid("author must be 1..=120 characters".into()));
        }
        author = clean.to_string();
    }
    if let Some(l) = &patch.lang {
        block.lang = normalize_lang_tag(l)
            .ok_or_else(|| Error::Invalid("invalid BCP-47 language tag".into()))?;
    }
    if let Some(k) = &patch.kind {
        if k != "book" && k != "serial" {
            return Err(Error::Invalid("kind must be book or serial".into()));
        }
        block.kind = k.clone();
    }
    if let Some(sub) = &patch.subtitle {
        block.subtitle = sub
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(240).collect());
    }
    if let Some(blurb) = &patch.blurb {
        block.blurb = Some(blurb.chars().take(4000).collect());
    }
    if let Some(st) = &patch.status {
        if !matches!(st.as_str(), "ongoing" | "complete" | "hiatus") {
            return Err(Error::Invalid("invalid publication status".into()));
        }
        block.status = Some(st.clone());
    }
    if let Some(tags) = &patch.tags {
        if tags.len() > 12 {
            return Err(Error::Invalid("at most 12 tags allowed".into()));
        }
        block.tags = tags
            .iter()
            .map(|t| t.trim().chars().take(32).collect::<String>())
            .filter(|t| !t.is_empty())
            .collect();
    }
    if let Some(links) = &patch.support_links {
        if links.len() > 10 {
            return Err(Error::Invalid("at most 10 support links allowed".into()));
        }
        for link in links {
            if link.label.trim().is_empty()
                || link.label.trim().chars().count() > 60
                || !is_valid_strict_https_url(link.url.trim())
            {
                return Err(Error::Invalid(
                    "support links require a label (1..=60 chars) and strict https:// URL".into(),
                ));
            }
        }
        block.support_links = links
            .iter()
            .map(|l| PublishSupportLink {
                label: l.label.trim().to_string(),
                url: l.url.trim().to_string(),
            })
            .collect();
    }
    if let Some(cover) = &patch.cover_path {
        block.cover_path = match cover.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => None,
            Some(rel) => Some(validate_relative_cover_path(rel)?),
        };
    }

    write_binding(project, &block, Some(&title), Some(&author))?;
    let updated = project.publish_project_file()?;
    Ok(read_book_meta(&updated))
}

#[must_use]
pub(crate) fn to_wire_metadata(
    meta: &PublishBookMeta,
    remote_live_meta: Option<&SiteMetadata>,
    local_cover_hash: Option<String>,
) -> SiteMetadata {
    let reading_options = remote_live_meta
        .map(|m| m.reading_options.clone())
        .unwrap_or_default();
    let cover_asset_hash = match (&meta.cover_path, local_cover_hash) {
        (Some(_), Some(hash)) => Some(hash),
        (None, _) => remote_live_meta.and_then(|m| m.cover_asset_hash.clone()),
        (Some(_), None) => None,
    };
    let lang = normalize_lang_tag(&meta.lang).unwrap_or_else(|| "en".to_string());
    let kind = if meta.kind == "book" {
        "book".to_string()
    } else {
        "serial".to_string()
    };
    let status = match meta.status.as_str() {
        "complete" => "complete".to_string(),
        "hiatus" => "hiatus".to_string(),
        _ => "ongoing".to_string(),
    };
    SiteMetadata {
        title: meta.title.trim().chars().take(160).collect(),
        subtitle: meta
            .subtitle
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(240).collect()),
        author: meta.author.trim().chars().take(120).collect(),
        lang,
        blurb: meta.blurb.chars().take(4000).collect(),
        kind,
        status,
        tags: meta.tags.iter().take(12).cloned().collect(),
        cover_asset_hash,
        support_links: meta
            .support_links
            .iter()
            .take(10)
            .filter(|l| !l.label.trim().is_empty() && is_valid_strict_https_url(l.url.trim()))
            .map(|l| SupportLink {
                label: l.label.trim().to_string(),
                url: l.url.trim().to_string(),
            })
            .collect(),
        reading_options,
    }
}

pub(crate) fn validate_relative_cover_path(raw: &str) -> Result<String> {
    use std::path::{Component, Path};
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') || trimmed.contains('\\') {
        return Err(Error::Invalid(
            "cover image path must be a relative path inside the book folder".into(),
        ));
    }
    let p = Path::new(trimmed);
    if p.is_absolute() {
        return Err(Error::Invalid(
            "cover image path must be relative to the book folder".into(),
        ));
    }
    let mut has_normal = false;
    for comp in p.components() {
        match comp {
            Component::Normal(_) => has_normal = true,
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(Error::Invalid(
                    "cover image path cannot escape the book folder".into(),
                ));
            }
        }
    }
    if !has_normal {
        return Err(Error::Invalid(
            "cover image path must name a file inside the book folder".into(),
        ));
    }
    Ok(trimmed.to_string())
}
