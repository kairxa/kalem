use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{BinderNode, BinderTree};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MergeSeparator {
    #[default]
    BlankLine,
    SceneBreak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MergeCompileChoice {
    Include,
    Exclude,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SceneSplitResult {
    pub original_id: String,
    pub new_node: BinderNode,
    pub original_body: String,
    pub original_hash: String,
    pub new_body: String,
    pub new_hash: String,
    pub tree: BinderTree,
    pub undo_token: Option<String>,
    pub durability_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MergePreviewItem {
    pub id: String,
    pub title: String,
    pub parent_title: Option<String>,
    pub words: u32,
    pub body_hash: String,
    pub file_hash: String,
    pub compile_effective: bool,
    pub folder_excluded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ScenesMergePreview {
    pub ordered_ids: Vec<String>,
    pub items: Vec<MergePreviewItem>,
    pub mixed_compile: bool,
    pub target_folder_excluded: bool,
    pub non_adjacent: bool,
    pub metadata_diffs: Vec<String>,
    #[ts(type = "number")]
    pub total_bytes: u64,
    pub exceeded_cap: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ScenesMergeResult {
    pub target_id: String,
    pub target_body: String,
    pub target_hash: String,
    pub trashed_ids: Vec<String>,
    pub remaining_ids: Vec<String>,
    pub collections_failed: bool,
    pub renamed_footnotes: u32,
    pub tree: BinderTree,
    pub undo_token: Option<String>,
    pub durability_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RestoredSceneBody {
    pub id: String,
    pub body: String,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SceneUndoResult {
    pub restored_ids: Vec<String>,
    pub removed_ids: Vec<String>,
    pub bodies: Vec<RestoredSceneBody>,
    pub tree: BinderTree,
    pub partial_failures: Vec<String>,
    pub durability_warnings: Vec<String>,
}
