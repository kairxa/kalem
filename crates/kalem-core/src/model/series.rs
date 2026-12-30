use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use ts_rs::TS;

use super::{
    Alias, CodexEntry, CodexKind, CountUnit, DocChange, EntryName, FamilyLink, Ink, ProjectInfo,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SeriesBookStatus {
    Available,
    Missing,
    Unreadable,
    IdMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesBookLink {
    pub project_id: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub book_number: Option<String>,
    pub last_known_title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesRecord {
    pub id: String,
    pub title: String,
    pub books: Vec<SeriesBookLink>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesBookSummary {
    pub project_id: String,
    pub path: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub book_number: Option<String>,
    pub status: SeriesBookStatus,
    pub is_open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesSummary {
    pub id: String,
    pub title: String,
    pub book_count: u32,
    pub books: Vec<SeriesBookSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesBookOverview {
    pub project_id: String,
    pub path: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub book_number: Option<String>,
    pub status: SeriesBookStatus,
    pub is_open: bool,
    pub words: u32,
    pub chars: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub target: Option<u32>,
    pub target_unit: CountUnit,
    pub meta_mismatch: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file_series: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file_series_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file_series_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesOverview {
    pub id: String,
    pub title: String,
    pub books: Vec<SeriesBookOverview>,
    pub total_words: u32,
    pub words_truncated: bool,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SeriesCodexMatchKind {
    Id,
    Name,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesCodexBookEntry {
    pub project_id: String,
    pub book_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub book_number: Option<String>,
    pub is_open: bool,
    pub entry_id: String,
    pub title: String,
    pub kind: CodexKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind_color: Option<Ink>,
    pub aliases: Vec<Alias>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tint: Option<Ink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub portrait: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub portrait_focus: Option<[f32; 2]>,
    pub link: bool,
    pub has_family: bool,
    pub has_name: bool,
    pub file_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesCodexGroup {
    pub key: String,
    pub title: String,
    pub kind: CodexKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind_color: Option<Ink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tint: Option<Ink>,
    pub match_kind: SeriesCodexMatchKind,
    pub differs: bool,
    pub differing_fields: Vec<String>,
    pub entries: Vec<SeriesCodexBookEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesCodexSnapshot {
    pub series_id: String,
    pub series_title: String,
    pub groups: Vec<SeriesCodexGroup>,
    pub unavailable_books: Vec<SeriesBookSummary>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesCodexDetail {
    pub project_id: String,
    pub book_title: String,
    pub entry_id: String,
    pub title: String,
    pub kind: CodexKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind_color: Option<Ink>,
    pub aliases: Vec<Alias>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tint: Option<Ink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub portrait: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub portrait_focus: Option<[f32; 2]>,
    pub link: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<EntryName>,
    pub family: Vec<FamilyLink>,
    pub meta: BTreeMap<String, JsonValue>,
    pub body: String,
    pub file_hash: String,
    pub differing_fields: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SeriesTimelineItemKind {
    Scene,
    Event,
    Born,
    Died,
    Date,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesTimelineItem {
    pub id: String,
    pub project_id: String,
    pub book_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub book_number: Option<String>,
    pub is_open: bool,
    pub kind: SeriesTimelineItemKind,
    pub title: String,
    pub when_display: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub when_end_display: Option<String>,
    #[ts(type = "number")]
    pub order_day: i64,
    pub circa: bool,
    pub is_memory: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesTimelineBookGroup {
    pub project_id: String,
    pub book_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub book_number: Option<String>,
    pub calendar_name: String,
    pub items: Vec<SeriesTimelineItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesTimelineSnapshot {
    pub series_id: String,
    pub series_title: String,
    pub calendars_compatible: bool,
    pub items: Vec<SeriesTimelineItem>,
    pub by_book: Vec<SeriesTimelineBookGroup>,
    pub unavailable_books: Vec<SeriesBookSummary>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SeriesPullMode {
    Copy,
    Update,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesPullFields {
    pub title: bool,
    pub aliases: bool,
    pub summary: bool,
    pub body: bool,
    pub meta: bool,
    pub family: bool,
    pub name: bool,
    pub link: bool,
    pub portrait: bool,
}

impl SeriesPullFields {
    pub fn all() -> Self {
        Self {
            title: true,
            aliases: true,
            summary: true,
            body: true,
            meta: true,
            family: true,
            name: true,
            link: true,
            portrait: true,
        }
    }

    pub fn any(self) -> bool {
        self.title
            || self.aliases
            || self.summary
            || self.body
            || self.meta
            || self.family
            || self.name
            || self.link
            || self.portrait
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesPullRequest {
    pub expected_instance: String,
    pub series_id: String,
    pub source_project_id: String,
    pub source_entry_id: String,
    pub expected_source_file_hash: String,
    pub mode: SeriesPullMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub target_entry_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub expected_target_file_hash: Option<String>,
    pub fields: SeriesPullFields,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesPullResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub entry: Option<CodexEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub doc_change: Option<DocChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub partial_failure: Option<String>,
    pub durability_warnings: Vec<String>,
    pub portrait_skipped: bool,
    pub portrait_imported: bool,
    pub dropped_family_links: Vec<String>,
    pub kind_registered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub project: Option<ProjectInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesReorderEntry {
    pub project_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub book_number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesMutationResult {
    pub series: SeriesSummary,
    pub book_meta_sync_needed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub project: Option<ProjectInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SeriesRelocateResult {
    Relocated {
        series: SeriesSummary,
        book_meta_sync_needed: bool,
    },
    IdMismatch {
        found_id: String,
        found_title: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesCreateBookRequest {
    pub series_id: String,
    pub dest_path: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub book_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lang: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub seed_from_project_id: Option<String>,
    pub seed_codex: bool,
    pub seed_calendar: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SeriesCreateBookResult {
    pub path: String,
    pub project_id: String,
    pub registered: bool,
    pub seeded_entries: u32,
    pub portraits_skipped: u32,
    #[serde(default)]
    pub seed_truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub series: Option<SeriesSummary>,
}
