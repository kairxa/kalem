use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PublishAuthMode {
    SyncLinked,
    BrowserPkce,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishAccountView {
    pub account_id: String,
    pub plan: String,
    #[ts(type = "number | null")]
    pub paid_until: Option<i64>,
    pub account_status: String,
    pub sites_used: u32,
    pub sites_limit: u32,
    #[ts(type = "number")]
    pub storage_bytes: u64,
    #[ts(type = "number")]
    pub storage_limit_bytes: u64,
    #[ts(type = "number")]
    pub max_asset_bytes: u64,
    pub max_nodes_per_site: u32,
    pub auth_mode: PublishAuthMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishSupportLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishBookMeta {
    pub title: String,
    pub subtitle: Option<String>,
    pub author: String,
    pub lang: String,
    pub blurb: String,
    pub kind: String,
    pub status: String,
    pub tags: Vec<String>,
    pub support_links: Vec<PublishSupportLink>,
    pub cover_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishSiteLink {
    pub site_id: String,
    pub slug: String,
    pub kind: String,
    pub lang: String,
    pub state: String,
    pub live_url: String,
    pub custom_domain: Option<String>,
    pub active_release_id: Option<String>,
    pub previous_release_id: Option<String>,
    pub can_undo: bool,
    #[ts(type = "number | null")]
    pub last_synced_at: Option<i64>,
    pub studio_node_count: u32,
    #[ts(type = "number")]
    pub storage_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PublishNodeCue {
    Live,
    Edited,
    Studio,
    Unpublished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PublishChapterState {
    NextUp,
    Unpublished,
    Edited,
    LiveUnchanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishChapterItem {
    pub node_id: String,
    pub parent_id: Option<String>,
    pub parent_title: Option<String>,
    pub title: String,
    pub slug: String,
    pub status: Option<String>,
    pub word_count: u32,
    pub state: PublishChapterState,
    pub preselected: bool,
    pub diff_summary: Option<String>,
    pub has_images: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishPlanSummary {
    pub chapters: Vec<PublishChapterItem>,
    pub next_up_id: Option<String>,
    pub edited_count: u32,
    pub unpublished_count: u32,
    pub live_unchanged_count: u32,
    pub studio_node_count: u32,
    #[ts(type = "number")]
    pub estimated_upload_bytes: u64,
    pub metadata_changed: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishUiError {
    pub code: String,
    pub message: String,
    #[ts(type = "number | null")]
    pub retry_after_secs: Option<u64>,
    pub chapter_titles: Vec<String>,
    pub hard_stop: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishStatusSnapshot {
    pub signed_in: bool,
    pub sync_signed_in: bool,
    pub keychain_ok: bool,
    pub account: Option<PublishAccountView>,
    pub site: Option<PublishSiteLink>,
    pub book_meta: Option<PublishBookMeta>,
    pub node_cues: BTreeMap<String, PublishNodeCue>,
    #[serde(default)]
    pub doc_chapter_ids: BTreeMap<String, String>,
    pub busy: bool,
    pub offline: bool,
    pub last_error: Option<PublishUiError>,
}

impl PublishStatusSnapshot {
    #[must_use]
    pub fn disconnected() -> Self {
        Self {
            signed_in: false,
            sync_signed_in: false,
            keychain_ok: true,
            account: None,
            site: None,
            book_meta: None,
            node_cues: BTreeMap::new(),
            doc_chapter_ids: BTreeMap::new(),
            busy: false,
            offline: false,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishCreateSiteInput {
    pub slug: String,
    pub title: String,
    pub author: String,
    pub lang: String,
    pub kind: String,
    pub subtitle: Option<String>,
    pub blurb: Option<String>,
    pub status: Option<String>,
    pub tags: Vec<String>,
    pub support_links: Vec<PublishSupportLink>,
    pub cover_path: Option<String>,
    pub chapter_ids: Vec<String>,
}

fn nullable<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishUpdateMetaInput {
    #[serde(default)]
    #[ts(optional)]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub subtitle: Option<Option<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub author: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub lang: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub blurb: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub status: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub support_links: Option<Vec<PublishSupportLink>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub cover_path: Option<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishRunInput {
    pub publish_node_ids: Vec<String>,
    pub remove_node_ids: Vec<String>,
    pub confirm_bring_online: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishClashChapter {
    pub node_id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum PublishRunOutcome {
    Published {
        release_id: String,
        live_url: String,
        published_count: u32,
        removed_count: u32,
        can_undo: bool,
    },
    Clash {
        chapters: Vec<PublishClashChapter>,
        metadata_changed: bool,
        remote_state: String,
    },
    OfflineSiteConfirm {
        remote_state: String,
    },
    SlugTaken,
    Error {
        error: PublishUiError,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum PublishRollbackOutcome {
    RolledBack {
        release_id: String,
        live_url: String,
    },
    ConfirmWholeSite,
    Error {
        error: PublishUiError,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishProgressEvent {
    pub stage: String,
    pub done: u32,
    pub total: u32,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishStudioHandoffResult {
    pub opened: bool,
    pub studio_base_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishQuoteLinkInput {
    pub doc_id: String,
    pub quote_text: String,
    pub theme_id: String,
    pub show_colophon: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishQuoteLinkItem {
    pub quote_id: String,
    pub node_id: String,
    pub theme_id: String,
    pub quote_text: String,
    pub show_colophon: bool,
    pub url: String,
    pub image_url: String,
    pub chapter_url: String,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number")]
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PublishQuoteLinkResult {
    pub item: PublishQuoteLinkItem,
    pub reused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum PublishQuoteLinkOutcome {
    Created { result: PublishQuoteLinkResult },
    Error { error: PublishUiError },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum PublishQuoteLinksListOutcome {
    Loaded { items: Vec<PublishQuoteLinkItem> },
    Error { error: PublishUiError },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum PublishDeleteQuoteLinkOutcome {
    Deleted,
    Error { error: PublishUiError },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_meta_input_distinguishes_absent_and_explicit_null() {
        let absent: PublishUpdateMetaInput = serde_json::from_str("{}").unwrap();
        assert_eq!(absent.subtitle, None);
        assert_eq!(absent.cover_path, None);

        let cleared: PublishUpdateMetaInput =
            serde_json::from_str(r#"{"subtitle":null,"cover_path":null}"#).unwrap();
        assert_eq!(cleared.subtitle, Some(None));
        assert_eq!(cleared.cover_path, Some(None));

        let set: PublishUpdateMetaInput =
            serde_json::from_str(r#"{"subtitle":"Part I","cover_path":"assets/cover.png"}"#)
                .unwrap();
        assert_eq!(set.subtitle, Some(Some("Part I".to_string())));
        assert_eq!(set.cover_path, Some(Some("assets/cover.png".to_string())));
    }
}
