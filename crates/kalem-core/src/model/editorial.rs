use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{BinderTree, DocChange, Version};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum WebCopyScope {
    Scene { id: String },
    Folder { id: String },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WebBreakStyle {
    #[default]
    Stars,
    Asterism,
    Rule,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WebCopyRequest {
    pub scope: WebCopyScope,
    #[serde(default)]
    pub include_title: bool,
    #[serde(default)]
    pub include_author_notes: bool,
    #[serde(default)]
    pub break_style: WebBreakStyle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WebCopyResult {
    pub title: String,
    pub html: String,
    pub markdown: String,
    pub plain: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note_before_html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note_before_md: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note_before_plain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note_after_html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note_after_md: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note_after_plain: Option<String>,
    pub notes_joined_before: u32,
    pub notes_joined_after: u32,
    pub words: u32,
    pub scenes: u32,
    pub excluded_scenes: u32,
    pub images_omitted: u32,
    pub footnotes_count: u32,
    pub pending_suggestions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DocxSceneMatch {
    Anchored,
    TitleFallback,
    AnchorLost,
    Unmatched,
    DeletedInKalem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DocxApplyMode {
    ApplyDirect,
    ImportAsCriticMarkup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DocxChangeKind {
    TrackedInsert,
    TrackedDelete,
    TrackedSubstitute,
    UntrackedEdit,
    ParagraphInsert,
    ParagraphDelete,
    ParagraphSplit,
    ParagraphMerge,
    Move,
    Comment,
    Conflict,
    FootnoteEdit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocxCommentReply {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub date: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocxChangeItem {
    pub id: String,
    pub kind: DocxChangeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub live: Option<String>,
    pub context_before: String,
    pub context_after: String,
    #[serde(default)]
    pub replies: Vec<DocxCommentReply>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub move_group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub move_peer_scene_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub move_peer_scene_title: Option<String>,
    pub lossy: bool,
    pub structural: bool,
    pub advisory_only: bool,
    pub default_included: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocxReviewScene {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub scene_id: Option<String>,
    pub title: String,
    pub source_title: String,
    pub match_kind: DocxSceneMatch,
    pub default_mode: DocxApplyMode,
    pub can_apply_direct: bool,
    pub live_changed_since_export: bool,
    pub has_conflicts: bool,
    pub changes: Vec<DocxChangeItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preview_body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocxChapterRename {
    pub id: String,
    pub node_id: String,
    pub current_title: String,
    pub new_title: String,
    pub default_included: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocxReviewPlan {
    pub review_token: String,
    pub project_instance: String,
    pub source_name: String,
    pub manifest_found: bool,
    pub project_mismatch: bool,
    pub history_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exported_at: Option<String>,
    pub scenes: Vec<DocxReviewScene>,
    pub chapter_renames: Vec<DocxChapterRename>,
    pub order_advisories: Vec<String>,
    pub warnings: Vec<String>,
    pub resolved_comments_skipped: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocxSceneDecision {
    pub key: String,
    pub mode: DocxApplyMode,
    pub included_changes: Vec<String>,
    #[serde(default)]
    pub import_as_new: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocxReviewApplyRequest {
    pub review_token: String,
    pub expected_instance: String,
    pub decisions: Vec<DocxSceneDecision>,
    #[serde(default)]
    pub accepted_chapter_renames: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocxReviewApplyResult {
    pub applied_scenes: u32,
    pub applied_changes: u32,
    pub applied_comments: u32,
    pub renamed_chapters: u32,
    pub created_scenes: Vec<String>,
    pub skipped_stale: Vec<String>,
    pub skipped_cyclic_moves: Vec<String>,
    pub not_attempted: Vec<String>,
    pub failed_scenes: Vec<String>,
    pub partial_moves: Vec<String>,
    pub durability_warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub commit_warning: Option<String>,
    pub checkpoint: Option<Version>,
    pub version: Option<Version>,
    pub changed: Vec<DocChange>,
    pub tree: BinderTree,
}
