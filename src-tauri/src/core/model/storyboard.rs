use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

use super::{AssetInfo, CompileWarning, PageSize, Version};

fn nullable<'de, T, D>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Some(Option::deserialize(d)?))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ComicFormat {
    #[default]
    Manga,
    Comic,
    Webtoon,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PageSide {
    #[default]
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ProjectTemplate {
    #[default]
    Novel,
    Comic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StoryboardDefaults {
    pub format: ComicFormat,
    pub first_page_side: PageSide,
    pub page_target: u32,
}

impl Default for StoryboardDefaults {
    fn default() -> Self {
        Self {
            format: ComicFormat::Manga,
            first_page_side: PageSide::Left,
            page_target: 16,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ComicDocMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub format: Option<ComicFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub first_page_side: Option<PageSide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub first_folio: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub page_target: Option<u32>,
}

impl ComicDocMeta {
    pub fn is_empty(&self) -> bool {
        self.format.is_none()
            && self.first_page_side.is_none()
            && self.first_folio.is_none()
            && self.page_target.is_none()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct ComicMetaPatch {
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub format: Option<Option<ComicFormat>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub first_page_side: Option<Option<PageSide>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub first_folio: Option<Option<u32>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub page_target: Option<Option<u32>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PrevChapterEnd {
    pub title: String,
    pub side: PageSide,
    pub folio: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum RoughAttachInput {
    Bytes { name: String, data_b64: String },
    Path { path: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RoughAttached {
    pub asset: AssetInfo,
    pub rel_path: String,
    pub deduped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RefreshDecision {
    pub entry_index: u32,
    pub target_block_index: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RefreshReplacement {
    pub target_block_index: u32,
    pub old_asset_path: Option<String>,
    pub new_asset_path: String,
    pub rel_path: String,
    pub file_name: String,
    pub expected_block_count: u32,
    pub expected_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RefreshApplyResult {
    pub token: String,
    pub replacements: Vec<RefreshReplacement>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UnusedRoughInfo {
    pub path: String,
    pub bytes: u32,
    #[ts(type = "number")]
    pub age_secs: u64,
    pub eligible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PruneRoughsResult {
    pub deleted: Vec<String>,
    pub kept: Vec<String>,
    pub skipped: Vec<String>,
    pub history_on: bool,
    pub checkpoint: Option<Version>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StoryboardScanProgress {
    pub scan_id: String,
    pub doc_id: String,
    pub done: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ComicPdfMode {
    #[default]
    ArtistScript,
    RoughStoryboard,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ComicPdfOptions {
    pub mode: ComicPdfMode,
    pub page: PageSize,
    pub spread_pairs: bool,
    #[serde(default)]
    pub include_sketch_underlay: bool,
}

impl Default for ComicPdfOptions {
    fn default() -> Self {
        Self {
            mode: ComicPdfMode::ArtistScript,
            page: PageSize::A4,
            spread_pairs: true,
            include_sketch_underlay: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ComicPdfResult {
    pub path: String,
    pub pages: u32,
    pub warnings: Vec<CompileWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SketchSavedEvent {
    pub path: String,
    pub rev_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SketchConflictCopy {
    pub id: String,
    pub source: super::ConflictSource,
    pub found_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SketchRecoveryCopy {
    pub path: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SketchReadResult {
    pub sketch: crate::core::storyboard::sketch::SketchDoc,
    pub rev_hash: String,
    pub ref_count: u32,
    pub conflict_copies: Vec<SketchConflictCopy>,
    pub recovery_copies: Vec<SketchRecoveryCopy>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
pub enum SketchReadOutcome {
    Loaded {
        sketch: crate::core::storyboard::sketch::SketchDoc,
        rev_hash: String,
        ref_count: u32,
        conflict_copies: Vec<SketchConflictCopy>,
        recovery_copies: Vec<SketchRecoveryCopy>,
    },
    Missing {
        rel_path: String,
        conflict_copies: Vec<SketchConflictCopy>,
        recovery_copies: Vec<SketchRecoveryCopy>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SpreadSeed {
    pub leading: Option<String>,
    pub trailing: Option<String>,
    pub is_rtl: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SketchCreated {
    pub rel_path: String,
    pub rev_hash: String,
    pub sketch: crate::core::storyboard::sketch::SketchDoc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SketchSaveResult {
    pub rev_hash: String,
    pub bytes: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CombineMode {
    Combine,
    KeepMine,
    KeepTheirs,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExportRoughsResult {
    pub folder_path: String,
    pub written: u32,
    pub skipped: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DrawingExportFormat {
    #[default]
    Psd,
    Png,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DrawingExportBackground {
    #[default]
    Transparent,
    WhitePaper,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DrawingExportSize {
    #[default]
    Print300,
    Screen1600,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DrawingExportFolderMode {
    #[default]
    AddMissing,
    FreshCopy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct DrawingExportOptions {
    pub format: DrawingExportFormat,
    pub blue_pencil: bool,
    pub include_guides: bool,
    pub include_underlay: bool,
    pub include_empty_pages: bool,
    pub background: DrawingExportBackground,
    pub size: DrawingExportSize,
    pub folder_mode: DrawingExportFolderMode,
}

impl Default for DrawingExportOptions {
    fn default() -> Self {
        Self {
            format: DrawingExportFormat::Psd,
            blue_pencil: true,
            include_guides: true,
            include_underlay: false,
            include_empty_pages: true,
            background: DrawingExportBackground::WhitePaper,
            size: DrawingExportSize::Print300,
            folder_mode: DrawingExportFolderMode::AddMissing,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DrawingExportResult {
    pub output_path: String,
    pub folder_name: String,
    pub first_file: Option<String>,
    pub written: u32,
    pub existing: u32,
    pub skipped: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DrawingShareResult {
    pub file_name: String,
    pub bytes: u32,
    pub clamped_to_screen: bool,
}
