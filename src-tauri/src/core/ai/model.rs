use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::core::model::{CodexKind, DocChange, Version};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AiProviderId {
    Anthropic,
    Openai,
    Gemini,
    Openrouter,
    Chatgpt,
    Ollama,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AiEndpointFormat {
    OpenaiChat,
    AnthropicMessages,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiEndpointInput {
    pub name: String,
    pub base_url: String,
    pub format: AiEndpointFormat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiProviderStatus {
    pub id: AiProviderId,
    pub cloud: bool,
    pub connected: bool,
    pub account: Option<String>,
    pub plan_usage: Option<bool>,
    pub available: bool,
    pub endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub format: Option<AiEndpointFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub key_saved: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub request_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiModelRef {
    pub provider: AiProviderId,
    pub model: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AiModelSource {
    Provider,
    Catalogue,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiModel {
    pub id: String,
    pub label: String,
    pub context: Option<u32>,
    pub source: AiModelSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiModelList {
    pub provider: AiProviderId,
    pub models: Vec<AiModel>,
    pub failure: Option<AiFailure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AiFailure {
    NoCredentials,
    AuthFailed,
    SigninExpired,
    PlanUsageDisabled,
    NotEligible,
    UsageLimit,
    RateLimited,
    Unavailable,
    Network,
    Timeout,
    BadResponse,
    OutOfRoom,
    NoRoute,
    ModelNotFound,
    ContextTooLong,
    Unsupported,
    ConsentRequired,
    Cancelled,
    Denied,
    NotAvailableYet,
    EndpointNotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum AiTestResult {
    Ok {
        model: String,
        ms: u32,
    },
    Failed {
        failure: AiFailure,
        detail: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum AiSigninResult {
    Ok {
        status: AiProviderStatus,
    },
    Failed {
        failure: AiFailure,
        detail: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiSignedOut {
    pub status: AiProviderStatus,
    pub revoked: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AiThink {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiCustomModel {
    pub provider: AiProviderId,
    pub id: String,
    pub context: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiSettingsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<AiModelRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ollama_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub keep_fresh: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub add_custom: Option<AiCustomModel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub remove_custom: Option<AiModelRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub openrouter: Option<AiOpenrouterRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub set_endpoint: Option<AiEndpointInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub remove_endpoint: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiOpenrouterRoute {
    #[serde(default = "yes")]
    pub private: bool,
    pub pin: Option<AiOpenrouterPin>,
}

fn yes() -> bool {
    true
}

impl Default for AiOpenrouterRoute {
    fn default() -> Self {
        AiOpenrouterRoute {
            private: true,
            pin: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiOpenrouterPin {
    pub model: String,
    pub host: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiOpenrouterHosts {
    pub hosts: Vec<AiOpenrouterHost>,
    pub zdr_known: bool,
    pub failure: Option<AiFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiOpenrouterHost {
    pub host: String,
    pub label: String,
    pub zdr: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiOverview {
    pub providers: Vec<AiProviderStatus>,
    pub model: Option<AiModelRef>,
    pub keep_fresh: bool,
    pub custom: Vec<AiCustomModel>,
    pub openrouter: AiOpenrouterRoute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AiSend {
    SceneTitles,
    SceneText,
    Synopses,
    CodexEntries,
    LoreEntries,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiConsent {
    pub provider: AiProviderId,
    pub needed: bool,
    pub granted: Vec<AiProviderId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AiMemoryScope {
    Stale,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiMemoryStatus {
    pub scenes: u32,
    pub built: u32,
    pub changed: u32,
    pub stale: u32,
    pub missing: u32,
    pub model: Option<AiModelRef>,
    pub built_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiMemoryEstimate {
    pub model: AiModelRef,
    pub scope: AiMemoryScope,
    pub scenes: u32,
    pub fresh: u32,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub book_tokens: u32,
    pub context: u32,
    pub fits: bool,
    pub cost_usd: Option<f64>,
    pub cloud: bool,
    pub consent_needed: bool,
    pub sends: Vec<AiSend>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiMemoryFailed {
    pub id: String,
    pub failure: AiFailure,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiMemoryBuilt {
    pub built: u32,
    pub fresh: u32,
    pub failed: Vec<AiMemoryFailed>,
    pub stopped: Option<AiFailure>,
    pub cancelled: bool,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub cached_tokens: u32,
    pub status: AiMemoryStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiMemoryProgress {
    pub job: u32,
    pub done: u32,
    pub total: u32,
    pub id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiMemoryRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiTokens {
    pub input: u32,
    pub output: u32,
    pub cached: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SceneMemory {
    pub v: u32,
    pub id: String,
    pub hash: String,
    pub provider: AiProviderId,
    pub model: String,
    pub built: String,
    pub summary: String,
    pub who: Vec<AiMemoryRef>,
    #[serde(rename = "where")]
    #[ts(rename = "where")]
    pub place: Vec<AiMemoryRef>,
    pub when: Option<String>,
    pub changes: Vec<String>,
    pub entries: Vec<String>,
    pub tokens: AiTokens,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub shape: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiMcpInfo {
    pub exe: String,
    pub exists: bool,
    pub project: Option<String>,
    pub claude_desktop: String,
    pub claude_code: String,
    pub codex: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiRange {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum AiTask {
    Synopsis {
        ids: Vec<String>,
    },
    Continuity {
        ids: Vec<String>,
        range: Option<AiRange>,
    },
    Feedback {
        id: String,
        range: Option<AiRange>,
        focus: Option<String>,
    },
    Edit {
        id: String,
        range: Option<AiRange>,
        instruction: Option<String>,
    },
    Ask {
        question: String,
    },
    Codex {},
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AiTaskKind {
    Synopsis,
    Continuity,
    Feedback,
    Edit,
    Ask,
    Codex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AiTaskBlock {
    TooLong,
    EditTooLong,
    NoMemory,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiTaskEstimate {
    pub model: AiModelRef,
    pub kind: AiTaskKind,
    pub requests: u32,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub context: u32,
    pub fits: bool,
    pub cost_usd: Option<f64>,
    pub cloud: bool,
    pub consent_needed: bool,
    pub missing_sends: Vec<AiSend>,
    pub sends: Vec<AiSend>,
    pub words: u32,
    pub entries: u32,
    pub lore: u32,
    pub memory_needed: bool,
    pub memory_fresh: bool,
    pub reason: Option<AiTaskBlock>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AiTaskState {
    Done,
    Empty,
    Partial,
    Failed,
    Stopped,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiSynopsisItem {
    pub id: String,
    pub text: String,
    pub current: Option<String>,
    pub base_hash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum AiPlaceItem {
    Note {
        anchor: Option<String>,
        text: String,
        at: Option<u32>,
    },
    Edit {
        old: String,
        new: String,
        why: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiDocItems {
    pub doc: String,
    pub base_hash: String,
    pub items: Vec<AiPlaceItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiCodexIdea {
    pub name: String,
    pub kind: CodexKind,
    pub of: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiCite {
    pub doc: String,
    pub start: u32,
    pub end: u32,
    pub quote: String,
    pub found: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum AiTaskResult {
    Synopsis {
        items: Vec<AiSynopsisItem>,
    },
    Notes {
        docs: Vec<AiDocItems>,
    },
    Edits {
        doc: String,
        base_hash: String,
        items: Vec<AiPlaceItem>,
    },
    Answer {
        text: String,
        cites: Vec<AiCite>,
    },
    Codex {
        ideas: Vec<AiCodexIdea>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiTaskAnswer {
    pub state: AiTaskState,
    pub result: Option<AiTaskResult>,
    pub failed: Vec<AiMemoryFailed>,
    pub failure: Option<AiFailure>,
    pub detail: Option<String>,
    pub unreadable: u32,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub cached_tokens: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AiPlaceOutcome {
    Placed,
    Stale,
    Ambiguous,
    InsideMarkup,
    Overlap,
    UnsafeText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiPlacedItem {
    pub index: u32,
    pub outcome: AiPlaceOutcome,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiPlaced {
    pub change: Option<DocChange>,
    pub version: Option<Version>,
    pub items: Vec<AiPlacedItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiUnmarked {
    pub changes: Vec<DocChange>,
    pub removed: u32,
    pub version: Option<Version>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiResolved {
    pub change: Option<DocChange>,
    pub version: Option<Version>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiCodexCandidate {
    pub name: String,
    pub scenes: u32,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiTaskProgress {
    pub job: u32,
    pub done: u32,
    pub total: u32,
    pub id: Option<String>,
}
