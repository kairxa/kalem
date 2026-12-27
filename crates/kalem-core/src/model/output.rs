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
    FontMissing { font: String },
    ImagesSkipped { count: u32 },
    CommentsSkipped { count: u32 },
    GlyphsMissing { script: String },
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
