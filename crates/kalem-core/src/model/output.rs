use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{BinderTree, ProjectSnapshot, Version};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CompileFormat {
    Md,
    Html,
    Docx,
    Epub,
    Pdf,
}

impl CompileFormat {
    pub const ALL: [CompileFormat; 5] = [Self::Md, Self::Html, Self::Docx, Self::Epub, Self::Pdf];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Md => "md",
            Self::Html => "html",
            Self::Docx => "docx",
            Self::Epub => "epub",
            Self::Pdf => "pdf",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum CompileScope {
    Manuscript,
    Folder { id: String },
    Collection { id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CompileParagraphs {
    Book,
    Spaced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CompileComments {
    #[default]
    Drop,
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CompileSuggestions {
    #[default]
    Accept,
    Reject,
    Marked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PageSize {
    A5,
    A4,
    Letter,
    Trade,
    #[serde(rename = "kdp_5x8")]
    Kdp5x8,
    #[serde(rename = "kdp_525x8")]
    Kdp525x8,
    #[serde(rename = "kdp_55x85")]
    Kdp55x85,
    #[serde(rename = "id_13x19")]
    Id13x19,
    #[serde(rename = "id_14x20")]
    Id14x20,
}

impl PageSize {
    pub fn is_pdf_only(self) -> bool {
        matches!(
            self,
            Self::Kdp5x8 | Self::Kdp525x8 | Self::Kdp55x85 | Self::Id13x19 | Self::Id14x20
        )
    }

    pub fn is_kdp_trim(self) -> bool {
        matches!(
            self,
            Self::Trade | Self::Kdp5x8 | Self::Kdp525x8 | Self::Kdp55x85
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum InteriorPreset {
    Classic,
    Modern,
    Trade,
    Serial,
    Essay,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ChapterAlign {
    Center,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ChapterStart {
    Any,
    Recto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HeaderStyle {
    BookAndChapter,
    TitleOnly,
    AuthorAndTitle,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PageNumberPos {
    BottomCenter,
    BottomOuter,
    TopOuter,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SceneBreakStyle {
    Asterism,
    Stars,
    Fleuron,
    Rule,
    Blank,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PdfInterior {
    pub preset: InteriorPreset,
    pub font_size_tenths: u16,
    pub leading_pct: u16,
    pub mirrored_margins: bool,
    pub inside_mm: u16,
    pub outside_mm: u16,
    pub top_mm: u16,
    pub bottom_mm: u16,
    pub chapter_align: ChapterAlign,
    pub chapter_start: ChapterStart,
    pub header_style: HeaderStyle,
    pub page_number_pos: PageNumberPos,
    pub large_initial: bool,
    pub scene_break: SceneBreakStyle,
    pub widow_orphan: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PdfPreviewResult {
    pub pdf_base64: String,
    pub pages: u32,
    pub total_pages_estimated: u32,
    pub truncated: bool,
    pub warnings: Vec<CompileWarning>,
    pub superseded: bool,
    pub ms: u32,
}

fn is_default_scene_anchors(v: &Option<bool>) -> bool {
    !matches!(v, Some(false))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CompilePreset {
    pub format: CompileFormat,
    pub scope: CompileScope,
    pub front_matter: bool,
    pub paragraphs: CompileParagraphs,
    pub page: PageSize,
    pub font: String,
    pub running_heads: bool,
    pub page_numbers: bool,
    #[serde(default)]
    pub comments: CompileComments,
    #[serde(default)]
    pub suggestions: CompileSuggestions,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub interior: Option<PdfInterior>,
    #[serde(default, skip_serializing_if = "is_default_scene_anchors")]
    #[ts(optional)]
    pub scene_anchors: Option<bool>,
}

impl CompilePreset {
    pub fn scene_anchors_enabled(&self) -> bool {
        self.scene_anchors.unwrap_or(true)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CompileConfig {
    pub author: Option<String>,
    pub last: Option<CompileFormat>,
    pub presets: Vec<CompilePreset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub series: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub series_number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CompileResult {
    pub path: String,
    pub format: CompileFormat,
    pub bytes: u32,
    pub docs: u32,
    pub excluded: u32,
    pub pages: Option<u32>,
    pub warnings: Vec<CompileWarning>,
    pub files: u32,
    pub ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum CompileWarning {
    FontMissing {
        font: String,
    },
    ImagesSkipped {
        count: u32,
    },
    CommentsSkipped {
        count: u32,
    },
    GlyphsMissing {
        script: String,
    },
    GutterNarrow {
        inside_mm: u16,
        recommended_mm: u16,
        pages: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CompileStage {
    Reading,
    Writing,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CompileProgress {
    pub job: u32,
    pub stage: CompileStage,
    pub done: u32,
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AssetInfo {
    pub path: String,
    pub bytes: u32,
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub refs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AssetAdded {
    pub asset: AssetInfo,
    pub deduped: bool,
    pub converted: bool,
    pub large: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrashDeleted {
    pub removed: Vec<String>,
    pub checkpoint: Option<Version>,
    pub unused_assets: Vec<String>,
    pub kept: Vec<String>,
    pub tree: BinderTree,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ImportKind {
    Scrivener,
    Markdown,
    Docx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ImportStage {
    Reading,
    Writing,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportProgress {
    pub job: u32,
    pub stage: ImportStage,
    pub done: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OpenProgress {
    pub done: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ImportIssueKind {
    Skipped,
    Unreadable,
    Malformed,
    Encoding,
    ImageMissing,
    ImageUnsupported,
    TooLarge,
    TextWithChildren,
    WikiLinks,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportIssue {
    pub kind: ImportIssueKind,
    pub item: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportReport {
    pub kind: ImportKind,
    pub source: String,
    pub title: String,
    pub docs: u32,
    pub folders: u32,
    pub images: u32,
    pub trashed: u32,
    pub research_files: u32,
    #[serde(default)]
    pub collections: u32,
    #[serde(default)]
    pub custom_fields: u32,
    #[serde(default)]
    pub snapshots: u32,
    pub issues: Vec<ImportIssue>,
    pub saved_to: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportResult {
    pub snapshot: ProjectSnapshot,
    pub report: ImportReport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ThemeFileError {
    TooLarge,
    NotUtf8,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThemeFile {
    pub file: String,
    pub bytes: u32,
    pub text: Option<String>,
    pub error: Option<ThemeFileError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThemesListing {
    pub dir: String,
    pub files: Vec<ThemeFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VibrancyEffect {
    Mica,
    Acrylic,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VibrancyApplied {
    Mica,
    Acrylic,
    Vibrancy,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct VibrancyResult {
    pub applied: VibrancyApplied,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RevisionRound {
    pub n: u32,
    pub started: String,
    pub docs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RevisionStatus {
    pub rounds: Vec<RevisionRound>,
    pub current: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RevisionMark {
    pub from: u32,
    pub to: u32,
    pub round: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RevisionMarks {
    pub id: String,
    pub rounds: Vec<u32>,
    pub marks: Vec<RevisionMark>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RevisionEnded {
    pub checkpoint: Option<Version>,
    pub status: RevisionStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ResearchKind {
    Note,
    Pdf,
    Image,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResearchItem {
    pub path: String,
    pub kind: ResearchKind,
    pub title: String,
    pub id: Option<String>,
    pub bytes: u32,
    pub large: bool,
    pub source: Option<String>,
    pub fetched: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResearchListing {
    pub items: Vec<ResearchItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ResearchRefusal {
    Unsupported,
    TooLarge,
    Empty,
    NotFound,
    Folder,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResearchSkip {
    pub name: String,
    pub reason: ResearchRefusal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResearchAdded {
    pub added: Vec<ResearchItem>,
    pub skipped: Vec<ResearchSkip>,
    pub listing: ResearchListing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResearchCreated {
    pub id: String,
    pub listing: ResearchListing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResearchRemoved {
    pub checkpoint: Option<Version>,
    pub kept: Vec<String>,
    pub listing: ResearchListing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ClipFailure {
    BadUrl,
    Offline,
    Timeout,
    Tls,
    Http,
    TooLarge,
    Unsupported,
    Redirect,
    NoArticle,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum WebClipResult {
    Saved {
        item: ResearchItem,
        listing: ResearchListing,
        images: u32,
        images_skipped: u32,
    },
    Failed {
        reason: ClipFailure,
        detail: Option<String>,
    },
}

fn num_i32<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    let v = f64::deserialize(d)?;
    if !v.is_finite() {
        return Err(serde::de::Error::custom("coordinate is not finite"));
    }
    Ok(v.round().clamp(i32::MIN as f64, i32::MAX as f64) as i32)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BoardNodeKind {
    File,
    Text,
    Group,
    Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BoardEdgeKind {
    Ally,
    Secret,
    Tension,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BoardNode {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: BoardNodeKind,
    #[serde(deserialize_with = "num_i32")]
    pub x: i32,
    #[serde(deserialize_with = "num_i32")]
    pub y: i32,
    #[serde(deserialize_with = "num_i32")]
    pub width: i32,
    #[serde(deserialize_with = "num_i32")]
    pub height: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kalem_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BoardEdge {
    pub id: String,
    pub from_node: String,
    pub to_node: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from_side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from_end: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_end: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kalem_kind: Option<BoardEdgeKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BoardInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub node_count: u32,
    pub edge_count: u32,
    pub rev: String,
    pub has_conflict: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BoardData {
    pub info: BoardInfo,
    pub nodes: Vec<BoardNode>,
    pub edges: Vec<BoardEdge>,
}
