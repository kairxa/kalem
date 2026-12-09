mod codex;
mod output;

pub use codex::*;
pub use output::*;

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value as JsonValue;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NodeKind {
    Folder,
    Doc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AppCapabilities {
    pub sync: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preview: Option<SyncPreview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SyncPreview {
    pub ready: bool,
    pub en: SyncPreviewCopy,
    pub id: SyncPreviewCopy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SyncPreviewCopy {
    pub pill: String,
    pub off: String,
    pub account: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BinderNode {
    pub id: String,
    pub kind: NodeKind,
    pub title: String,
    pub path: String,
    pub label: Option<String>,
    pub status: Option<String>,
    pub trashed_from: Option<String>,
    pub counts: Counts,
    pub synopsis: Option<String>,
    pub keywords: Vec<String>,
    pub meta: BTreeMap<String, JsonValue>,
    pub doc_type: Option<String>,
    #[serde(default = "included")]
    pub compile: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub comic: Option<ComicDocMeta>,
    pub children: Vec<BinderNode>,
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

fn included() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BinderTree {
    pub manuscript: BinderNode,
    pub trash: Vec<BinderNode>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CountUnit {
    #[default]
    Words,
    Chars,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Counts {
    pub words: u32,
    pub chars: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Ink {
    #[default]
    Nezumi,
    Ai,
    Fuji,
    Koke,
    Kaki,
    Kuchiba,
    Akari,
    Shu,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TagDef {
    pub id: String,
    pub name: Option<String>,
    pub color: Ink,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SessionMode {
    #[default]
    AppOpened,
    Midnight,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SessionStatus {
    pub project: Counts,
    pub session: Counts,
    pub mode: SessionMode,
    pub since: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Targets {
    pub project: Option<u32>,
    pub session: Option<u32>,
    pub unit: CountUnit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProjectInfo {
    pub id: String,
    pub title: String,
    pub format: u32,
    pub root: String,
    pub lang: String,
    pub targets: Targets,
    pub labels: Vec<TagDef>,
    pub statuses: Vec<TagDef>,
    pub fields: Vec<FieldDef>,
    pub plotlines: Vec<PlotlineDef>,
    pub logline: Option<String>,
    pub synopsis: Option<String>,
    pub plot: PlotConfig,
    pub codex_kinds: Vec<CodexKindDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub storyboard: Option<StoryboardDefaults>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CodexKindDef {
    pub id: String,
    pub name: String,
    pub color: Ink,
    pub listed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct CodexKindPatch {
    #[serde(default)]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub color: Option<Ink>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct CodexKindMove {
    pub kind: CodexKind,
    pub custom_kind: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CodexKindMade {
    pub id: String,
    pub project: ProjectInfo,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum FieldType {
    #[default]
    Text,
    Number,
    Date,
    Choice,
    SortKey,
    Plotlines,
    CodexRef,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FieldDef {
    pub key: String,
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub field_type: FieldType,
    pub options: Vec<String>,
    pub reserved: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PlotlineDef {
    pub id: String,
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub color: Option<String>,
}

pub const PLOTLINE_INKS: &[&str] = &["ai", "fuji", "koke", "kaki", "kuchiba", "seiji", "nezumi"];

pub fn is_plotline_ink(s: &str) -> bool {
    PLOTLINE_INKS.contains(&s)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PlotColumn {
    pub id: String,
    pub title: Option<String>,
    pub parent: String,
    pub after: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BeatDef {
    pub id: String,
    pub name: Option<String>,
    pub at: f64,
    pub end: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PlotStructure {
    pub template: String,
    pub beats: Vec<BeatDef>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PlotConfig {
    pub structure: Option<PlotStructure>,
    pub columns: Vec<PlotColumn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_beats: Option<Vec<BeatDef>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CollectionKind {
    Manual,
    Smart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TextScope {
    Title,
    Synopsis,
    Body,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SmartQuery {
    pub text: Option<String>,
    pub regex: bool,
    pub case: bool,
    pub scope: Vec<TextScope>,
    pub filters: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub kind: CollectionKind,
    pub color: Ink,
    pub items: Vec<String>,
    pub query: Option<SmartQuery>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CollectionSaved {
    pub id: String,
    pub collections: Vec<Collection>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum OpenBinding {
    MatchingOn,
    Off,
    Mismatched,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProjectOpenContext {
    pub instance: String,
    pub binding: OpenBinding,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RootWarning {
    pub open: ProjectOpenContext,
    pub suppressed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProjectSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub open: Option<ProjectOpenContext>,
    pub project: ProjectInfo,
    pub tree: BinderTree,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RecentProject {
    pub path: String,
    pub title: String,
    pub opened_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CreatedNode {
    pub id: String,
    pub tree: BinderTree,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocMeta {
    pub id: String,
    pub title: String,
    pub label: Option<String>,
    pub status: Option<String>,
    pub synopsis: Option<String>,
    pub keywords: Vec<String>,
    pub target: Option<u32>,
    pub meta: BTreeMap<String, JsonValue>,
    pub trashed_from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub doc_type: Option<String>,
    #[serde(default = "included")]
    pub compile: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub comic: Option<ComicDocMeta>,
}

impl Default for DocMeta {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            label: None,
            status: None,
            synopsis: None,
            keywords: Vec::new(),
            target: None,
            meta: BTreeMap::new(),
            trashed_from: None,
            doc_type: None,
            compile: true,
            comic: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocRead {
    pub meta: DocMeta,
    pub body: String,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SyncSaveStamp {
    pub instance: String,
    #[ts(type = "number")]
    pub generation: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum WriteResult {
    Written {
        hash: String,
        counts: Counts,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        sync_save: Option<SyncSaveStamp>,
    },
    Busy,
    Conflict {
        theirs_hash: String,
        saved_to: String,
    },
}

impl WriteResult {
    pub fn written_hash(&self) -> Option<String> {
        match self {
            WriteResult::Written { hash, .. } => Some(hash.clone()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct MetaPatch {
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub label: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub status: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub synopsis: Option<Option<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub keywords: Option<Vec<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub target: Option<Option<u32>>,
    #[serde(default)]
    #[ts(optional)]
    pub meta: Option<BTreeMap<String, Option<JsonValue>>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub compile: Option<Option<bool>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub doc_type: Option<Option<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub comic: Option<ComicMetaPatch>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum ExternalChange {
    DocModified { id: String, hash: String },
    DocRemoved { id: String },
    TreeChanged,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CountsDelta {
    pub words: i32,
    pub chars: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VersionKind {
    Checkpoint,
    Snapshot,
    Restore,
    Replace,
    Resolve,
    Apply,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CheckpointReason {
    Idle,
    Interval,
    Blur,
    Close,
    BeforeReplace,
    BeforeRestore,
    BeforeResolve,
    Manual,
    BeforeDelete,
    BeforeRevisionEnd,
    BeforeResearchRemove,
    BeforeApply,
    BeforeSync,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Version {
    pub id: String,
    pub kind: VersionKind,
    pub reason: Option<CheckpointReason>,
    pub title: Option<String>,
    pub at: String,
    pub counts: Counts,
    pub delta: CountsDelta,
    pub files: u32,
    pub device: Option<String>,
    pub absent: bool,
    pub origin: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HistoryLocation {
    Project,
    Device,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum HistoryTrouble {
    SyncPaused,
    FolderUnopenable { folder: Option<String> },
    Store,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HistoryStatus {
    pub enabled: bool,
    pub location: Option<HistoryLocation>,
    pub git_dir: Option<String>,
    pub pending: bool,
    pub last: Option<Version>,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub trouble: Option<HistoryTrouble>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Committed {
    pub version: Version,
    pub docs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocChange {
    pub id: String,
    pub hash: String,
    pub counts: Counts,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RestoreResult {
    pub checkpoint: Option<Version>,
    pub version: Option<Version>,
    pub changed: Vec<DocChange>,
    pub tree: BinderTree,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct VersionDoc {
    pub id: String,
    pub title: String,
    pub path: String,
    pub then: Option<Counts>,
    pub now: Option<Counts>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DiffGranularity {
    Word,
    Char,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DiffOpKind {
    Equal,
    Insert,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DiffOp {
    pub kind: DiffOpKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Diff {
    pub ops: Vec<DiffOp>,
    pub inserted: Counts,
    pub deleted: Counts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SearchScope {
    Manuscript,
    Folders { ids: Vec<String> },
    Collection { id: String },
    Docs { ids: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SearchQuery {
    pub text: String,
    pub regex: bool,
    pub case: bool,
    pub whole_word: bool,
    pub fields: Vec<TextScope>,
    pub scope: SearchScope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SearchHit {
    pub field: TextScope,
    pub start: u32,
    pub end: u32,
    pub line: u32,
    pub before: String,
    pub text: String,
    pub after: String,
    pub replacement: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SearchDoc {
    pub id: String,
    pub title: String,
    pub path: String,
    pub hits: Vec<SearchHit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SearchResults {
    pub docs: Vec<SearchDoc>,
    pub total: u32,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HitRef {
    pub doc: String,
    pub field: TextScope,
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ReplaceResult {
    pub replaced: u32,
    pub skipped: u32,
    pub checkpoint: Option<Version>,
    pub version: Option<Version>,
    pub changed: Vec<DocChange>,
    pub tree: BinderTree,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConflictSource {
    Dropbox,
    Syncthing,
    Onedrive,
    Kalem,
    #[serde(rename = "kalem-sync")]
    KalemSync,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConflictFileKind {
    Doc,
    Folder,
    Project,
    Collections,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConflictOwner {
    EarlierLocal,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConflictCause {
    Clash,
    Preserved,
    FirstSyncLocal,
    HistoryFallback,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConflictList {
    pub instance: String,
    pub sequence: u32,
    pub conflicts: Vec<ConflictInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub incomplete: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConflictArrival {
    pub list: ConflictList,
    pub fresh: Vec<ConflictInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConflictCompare {
    pub instance: String,
    pub revision: String,
    pub detail: ConflictDetail,
    pub folder: Option<ConflictFolderCompare>,
    pub saved_refusal: Option<ConflictRefusal>,
    pub cleanup_pending: bool,
    pub pending_finishable: bool,
    pub pending_resolution: Option<Resolution>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConflictFolderCompare {
    pub current: ConflictOrder,
    pub saved: ConflictOrder,
    pub metadata_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum ConflictOrder {
    Missing,
    Invalid,
    Order { entries: Vec<ConflictOrderEntry> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConflictOrderMatch {
    Found,
    Missing,
    Ambiguous,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConflictOrderEntry {
    pub id: String,
    pub position: u32,
    pub title: Option<String>,
    pub status: ConflictOrderMatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConflictRefusal {
    WrongOpen,
    Stale,
    UnsafeTarget,
    Invalid,
    Deferred,
    Retry,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum ConflictOutcome {
    Refused {
        instance: String,
        reason: ConflictRefusal,
    },
    Applied {
        list: ConflictList,
        result: ConflictResolved,
    },
    CleanupPending {
        list: ConflictList,
        result: ConflictResolved,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConflictInfo {
    pub id: String,
    pub path: String,
    pub doc_id: Option<String>,
    pub title: String,
    pub kind: ConflictFileKind,
    pub source: ConflictSource,
    pub found_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub owner: Option<ConflictOwner>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cause: Option<ConflictCause>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notice_unread: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConflictDetail {
    pub info: ConflictInfo,
    pub mine: Option<String>,
    pub theirs: String,
    pub diff: Diff,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum Resolution {
    Mine,
    Theirs,
    Merged { text: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConflictResolved {
    pub conflicts: Vec<ConflictInfo>,
    pub version: Option<Version>,
    pub changed: Vec<DocChange>,
    pub tree: BinderTree,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub instance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sequence: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub wrote_target: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub list_incomplete: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DayStat {
    pub date: String,
    pub words: i32,
    pub chars: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Streak {
    pub current: u32,
    pub longest: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StatsSeries {
    pub days: Vec<DayStat>,
    pub today: String,
    pub streak: Streak,
    pub devices: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SystemFont {
    pub family: String,
    pub monospace: bool,
}

fn nullable<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn write_result_shape() {
        let w = WriteResult::Written {
            hash: "ab".into(),
            counts: Counts { words: 2, chars: 9 },
            sync_save: None,
        };
        assert_eq!(
            serde_json::to_value(w).unwrap(),
            json!({"kind": "written", "hash": "ab", "counts": {"words": 2, "chars": 9}})
        );
        assert_eq!(
            serde_json::to_value(WriteResult::Busy).unwrap(),
            json!({"kind": "busy"})
        );
        let c = WriteResult::Conflict {
            theirs_hash: "cd".into(),
            saved_to: ".kalem/conflicts/x.md".into(),
        };
        assert_eq!(
            serde_json::to_value(c).unwrap(),
            json!({"kind": "conflict", "theirs_hash": "cd", "saved_to": ".kalem/conflicts/x.md"})
        );
    }

    #[test]
    fn external_change_shape() {
        let e = ExternalChange::DocModified {
            id: "k7f3q2xd".into(),
            hash: "h".into(),
        };
        assert_eq!(
            serde_json::to_value(e).unwrap(),
            json!({"kind": "doc_modified", "id": "k7f3q2xd", "hash": "h"})
        );
        assert_eq!(
            serde_json::to_value(ExternalChange::TreeChanged).unwrap(),
            json!({"kind": "tree_changed"})
        );
    }

    #[test]
    fn meta_patch_missing_null_and_value() {
        let p: MetaPatch = serde_json::from_value(json!({
            "status": "draft",
            "synopsis": null,
            "meta": {"pov": "m4ta8ke1", "location": null}
        }))
        .unwrap();
        assert_eq!(p.label, None);
        assert_eq!(p.status, Some(Some("draft".into())));
        assert_eq!(p.synopsis, Some(None));
        assert_eq!(p.keywords, None);
        let meta = p.meta.unwrap();
        assert_eq!(meta["pov"], Some(json!("m4ta8ke1")));
        assert_eq!(meta["location"], None);
    }

    #[test]
    fn m3_tagged_shapes() {
        assert_eq!(
            serde_json::to_value(SearchScope::Folders {
                ids: vec!["a".into()]
            })
            .unwrap(),
            json!({"kind": "folders", "ids": ["a"]})
        );
        assert_eq!(
            serde_json::to_value(SearchScope::Manuscript).unwrap(),
            json!({"kind": "manuscript"})
        );
        let r: Resolution = serde_json::from_value(json!({"kind": "merged", "text": "x"})).unwrap();
        assert_eq!(r, Resolution::Merged { text: "x".into() });
        assert_eq!(
            serde_json::to_value(CheckpointReason::BeforeReplace).unwrap(),
            json!("before_replace")
        );
        assert_eq!(
            serde_json::to_value(ConflictSource::Onedrive).unwrap(),
            json!("onedrive")
        );
    }

    #[test]
    fn node_kind_and_unit_are_snake_case() {
        assert_eq!(
            serde_json::to_value(NodeKind::Folder).unwrap(),
            json!("folder")
        );
        assert_eq!(
            serde_json::to_value(CountUnit::Chars).unwrap(),
            json!("chars")
        );
        assert_eq!(
            serde_json::to_value(SessionMode::AppOpened).unwrap(),
            json!("app_opened")
        );
        assert_eq!(
            serde_json::to_value(Ink::Kuchiba).unwrap(),
            json!("kuchiba")
        );
    }
}
