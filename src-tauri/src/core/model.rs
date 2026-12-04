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
    pub children: Vec<BinderNode>,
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

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CodexKind {
    Character,
    Place,
    Item,
    Lore,
    Custom,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AliasCase {
    #[default]
    Auto,
    Sensitive,
    Insensitive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Alias {
    pub text: String,
    pub case: AliasCase,
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CodexEntry {
    pub id: String,
    pub kind: CodexKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind: Option<String>,
    pub title: String,
    pub aliases: Vec<Alias>,
    pub summary: Option<String>,
    pub tint: Option<Ink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub portrait: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub portrait_focus: Option<[f32; 2]>,
    pub meta: BTreeMap<String, JsonValue>,
    pub path: String,
    pub link: bool,
    pub family: Vec<FamilyLink>,
    pub name: Option<EntryName>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct CodexPatch {
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<CodexKind>,
    #[serde(default)]
    #[ts(optional)]
    pub custom_kind: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub aliases: Option<Vec<Alias>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub summary: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub tint: Option<Option<Ink>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub portrait: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub portrait_focus: Option<Option<[f32; 2]>>,
    #[serde(default)]
    #[ts(optional)]
    pub link: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CodexCreated {
    pub id: String,
    pub entries: Vec<CodexEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CodexPattern {
    pub entry_id: String,
    pub text: String,
    pub case: AliasCase,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Mention {
    pub doc: String,
    pub title: String,
    pub path: String,
    pub count: u32,
    pub first_start: u32,
    pub first_end: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MentionsUpdated {
    pub entries: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TemplateFor {
    Scene,
    Character,
    Place,
    Item,
    Lore,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TemplateInfo {
    pub id: String,
    pub title: String,
    #[serde(rename = "for")]
    pub for_kind: TemplateFor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind: Option<String>,
    pub builtin: bool,
    pub fields: Vec<String>,
    pub headings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NameGender {
    M,
    F,
    U,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GenderFilter {
    #[default]
    Any,
    M,
    F,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Commonness {
    Common,
    #[default]
    Any,
    Rare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum NameOrder {
    GivenFamily,
    FamilyGiven,
    Single,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NamePartKind {
    Given,
    Family,
    Single,
    Patronym,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NamePart {
    pub kind: NamePartKind,
    pub text: String,
    pub native: Option<String>,
    pub culture: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GeneratedName {
    pub display: String,
    pub culture: String,
    pub order: NameOrder,
    pub gender: NameGender,
    pub parts: Vec<NamePart>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FixedParts {
    pub given: Option<NamePart>,
    pub family: Option<NamePart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NameFilter {
    pub cultures: Vec<String>,
    pub gender: GenderFilter,
    pub commonness: Commonness,
    pub count: u32,
    pub mix: bool,
    pub seed: Option<u32>,
    pub fixed: Option<FixedParts>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CultureInfo {
    pub code: String,
    pub name: String,
    pub order: NameOrder,
    pub families: u32,
    pub given: u32,
    pub family: u32,
    pub single: u32,
    pub macrons: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NameSource {
    pub id: String,
    pub title: String,
    pub url: String,
    pub licence: String,
    pub cultures: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NamesInfo {
    pub version: u32,
    pub cultures: Vec<CultureInfo>,
    pub sources: Vec<NameSource>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct BookPatch {
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub logline: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub synopsis: Option<Option<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EntryName {
    pub culture: String,
    pub given: Option<String>,
    pub family: Option<String>,
    pub single: Option<String>,
    pub patronym: Option<String>,
    pub native: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FamilyRelation {
    Father,
    Mother,
    Parent,
    Child,
    Sibling,
    Spouse,
    Grandparent,
    Grandchild,
    Cousin,
    Aunt,
    Uncle,
    Nibling,
}

impl FamilyRelation {
    pub fn inverses(self) -> &'static [FamilyRelation] {
        use FamilyRelation::*;
        match self {
            Father | Mother | Parent => &[Child],
            Child => &[Father, Mother, Parent],
            Sibling => &[Sibling],
            Spouse => &[Spouse],
            Grandparent => &[Grandchild],
            Grandchild => &[Grandparent],
            Cousin => &[Cousin],
            Aunt | Uncle => &[Nibling],
            Nibling => &[Aunt, Uncle],
        }
    }

    pub fn is_symmetric(self) -> bool {
        matches!(
            self,
            FamilyRelation::Sibling | FamilyRelation::Spouse | FamilyRelation::Cousin
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyLink {
    pub relation: FamilyRelation,
    pub of: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FamilyRole {
    Father,
    Mother,
    Sibling,
    Spouse,
    Child,
    Grandparent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FamilySide {
    Paternal,
    Maternal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GenerationRule {
    #[default]
    Off,
    First,
    Second,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NasabStyle {
    #[default]
    Off,
    Plain,
    Bin,
    Ibn,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LineRule {
    #[default]
    None,
    Clan,
    Patronym,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyRules {
    pub keep_surname: bool,
    pub generation: GenerationRule,
    pub reading: bool,
    pub birth_order: bool,
    pub nasab: NasabStyle,
    pub line: LineRule,
    pub child_culture: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyMember {
    pub role: FamilyRole,
    pub side: Option<FamilySide>,
    pub name: GeneratedName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyRequest {
    pub person: GeneratedName,
    pub members: Vec<FamilyMember>,
    pub role: FamilyRole,
    pub side: Option<FamilySide>,
    pub culture: String,
    pub gender: GenderFilter,
    pub rules: FamilyRules,
    pub count: u32,
    pub seed: Option<u32>,
    pub fixed: Option<FixedParts>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FamilyNote {
    NoGenerationMatch,
    NoReadingMatch,
    NoBirthOrderName,
    NoFather,
    NoMother,
    NoFamilyName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilySuggestion {
    pub names: Vec<GeneratedName>,
    pub derived: Vec<NamePartKind>,
    pub notes: Vec<FamilyNote>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyPerson {
    pub name: GeneratedName,
    pub entry: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyPlan {
    pub person: FamilyPerson,
    pub members: Vec<FamilyMember>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyCreated {
    pub ids: Vec<String>,
    pub entries: Vec<CodexEntry>,
}

fn nullable<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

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
