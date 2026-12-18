use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use zeroize::Zeroizing;

use crate::sha256_hex;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetaResponse {
    pub api: u32,
    pub contract: String,
    pub min_client: String,
    #[serde(default)]
    pub blocked_clients: Vec<String>,
    pub limits: PlanLimitsPair,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanLimitsPair {
    pub free: PlanLimits,
    pub paid: PlanLimits,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanLimits {
    pub max_sites: u32,
    pub max_storage_bytes: u64,
    pub max_held_bytes: u64,
    pub max_html_bytes: u64,
    pub max_asset_bytes: u64,
    pub max_nodes_per_site: u32,
    pub max_assets_per_site: u32,
    pub max_pages_per_chapter: u32,
    pub max_page_bytes: u64,
    pub max_extra_pages: u32,
    pub max_commits_per_day: u32,
    pub max_preflights_per_day: u32,
    pub max_blob_puts_per_day: u32,
    #[serde(default)]
    pub max_csam_scans_per_day: u32,
    #[serde(default)]
    pub max_cms_publishes_per_day: u32,
    #[serde(default)]
    pub max_theme_publishes_per_day: u32,
    #[serde(default)]
    pub max_previews_per_day: u32,
    pub max_custom_domains_per_site: u32,
    #[serde(default)]
    pub max_byom_connections: u32,
    #[serde(default)]
    pub footer_required: bool,
    #[serde(default)]
    pub can_customize_theme_tokens: bool,
    #[serde(default)]
    pub can_use_reader_rail: bool,
    #[serde(default)]
    pub can_use_sponsor_cards: bool,
    #[serde(default)]
    pub can_use_drm: bool,
    #[serde(default)]
    pub can_gate_manga: bool,
    #[serde(default)]
    pub max_support_tickets_per_day: u32,
    #[serde(default)]
    pub max_quote_links_per_day: u32,
    #[serde(default)]
    pub max_quote_links_per_site: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountUsage {
    pub sites: u32,
    pub bytes: u64,
    pub held: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSnapshot {
    pub account_id: String,
    pub plan: String,
    pub paid_until: Option<i64>,
    pub account_status: String,
    pub limits: PlanLimits,
    pub usage: AccountUsage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountResponse {
    pub account: AccountSnapshot,
}

fn deserialize_zeroizing_string<'de, D>(de: D) -> Result<Zeroizing<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    String::deserialize(de).map(Zeroizing::new)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthExchangeResponse {
    pub account_id: String,
    pub device_id: String,
    #[serde(deserialize_with = "deserialize_zeroizing_string")]
    pub token: Zeroizing<String>,
    pub account: AccountSnapshot,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioCodeResponse {
    #[serde(deserialize_with = "deserialize_zeroizing_string")]
    pub code: Zeroizing<String>,
    #[serde(deserialize_with = "deserialize_zeroizing_string")]
    pub url: Zeroizing<String>,
    pub expires_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteSummary {
    pub site_id: String,
    pub slug: String,
    pub state: String,
    pub active_release_id: Option<String>,
    pub previous_release_id: Option<String>,
    pub site_generation: u64,
    pub custom_domain: Option<String>,
    pub custom_domain_status: Option<String>,
    pub storage_bytes: u64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListSitesResponse {
    pub sites: Vec<SiteSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSiteRequest {
    pub slug: String,
    pub title: String,
    pub lang: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteResponse {
    pub site: SiteSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingOptions {
    #[serde(default = "default_theme")]
    pub default_theme: String,
    #[serde(default = "default_true")]
    pub show_word_counts: bool,
    #[serde(default = "default_true")]
    pub enable_rss: bool,
}

impl Default for ReadingOptions {
    fn default() -> Self {
        Self {
            default_theme: default_theme(),
            show_word_counts: true,
            enable_rss: true,
        }
    }
}

fn default_theme() -> String {
    "sumi-dark".to_string()
}

fn default_true() -> bool {
    true
}

fn default_ongoing() -> String {
    "ongoing".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteMetadata {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    pub author: String,
    pub lang: String,
    #[serde(default)]
    pub blurb: String,
    pub kind: String,
    #[serde(default = "default_ongoing")]
    pub status: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_asset_hash: Option<String>,
    #[serde(default)]
    pub support_links: Vec<SupportLink>,
    #[serde(default)]
    pub reading_options: ReadingOptions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotNodeSummary {
    pub node_id: String,
    pub parent_id: Option<String>,
    pub kind: String,
    pub slug: String,
    pub title: String,
    pub sort_order: u32,
    #[serde(default)]
    pub word_count: u32,
    pub html_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html_bytes: Option<u64>,
    #[serde(default = "default_prose")]
    pub content_kind: String,
    #[serde(default)]
    pub pages_sha256: Option<String>,
    #[serde(default)]
    pub page_count: u32,
    #[serde(default)]
    pub reading_mode: Option<String>,
    #[serde(default)]
    pub cover_offset: Option<bool>,
    #[serde(default)]
    pub published_at: Option<i64>,
    pub updated_at: i64,
    #[serde(default = "default_kalem")]
    pub source: String,
}

fn default_prose() -> String {
    "prose".to_string()
}

fn default_kalem() -> String {
    "kalem".to_string()
}

fn default_asset_purpose() -> String {
    "node".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestAsset {
    pub hash: String,
    pub mime_type: String,
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub alt: String,
    #[serde(default = "default_asset_purpose")]
    pub purpose: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteSnapshotResponse {
    pub site_id: String,
    pub site_generation: u64,
    pub state: String,
    pub active_release_id: Option<String>,
    pub previous_release_id: Option<String>,
    pub last_commit_release_kalem: Option<String>,
    pub custom_domain: Option<String>,
    pub metadata: Option<SiteMetadata>,
    #[serde(default)]
    pub nodes: Vec<SnapshotNodeSummary>,
    #[serde(default)]
    pub assets: Vec<ManifestAsset>,
    #[serde(default)]
    pub studio_node_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseMode {
    Full,
    Patch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeKind {
    Scene,
    Chapter,
    Arc,
    Book,
    Site,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestNodeUpsert {
    pub node_id: String,
    pub parent_id: Option<String>,
    pub kind: String,
    pub slug: String,
    pub title: String,
    pub sort_order: u32,
    #[serde(default)]
    pub word_count: u32,
    pub html_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_offset: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<i64>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestNodeMove {
    pub node_id: String,
    pub parent_id: Option<String>,
    pub sort_order: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishPreflightOps {
    #[serde(default)]
    pub upserts: Vec<ManifestNodeUpsert>,
    #[serde(default)]
    pub moves: Vec<ManifestNodeMove>,
    #[serde(default)]
    pub deletes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishPreflightRequest {
    pub client_release_id: String,
    pub base_release_id: Option<String>,
    pub scope_kind: ScopeKind,
    pub mode: ReleaseMode,
    pub metadata: SiteMetadata,
    pub ops: PublishPreflightOps,
    #[serde(default)]
    pub assets: Vec<ManifestAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishPreflightResponse {
    pub release_id: String,
    pub state: String,
    #[serde(default)]
    pub missing_hashes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseRef {
    pub release_id: String,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitReleaseResponse {
    pub site: SiteSummary,
    pub release: ReleaseRef,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RollbackRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_release_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm_whole_site: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteSourceResponse {
    pub node_id: String,
    pub html_sha256: String,
    pub canonical_text: String,
    pub extract_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateQuoteLinkRequest {
    pub node_id: String,
    pub expected_html_sha256: String,
    pub extract_version: u32,
    pub start: u32,
    pub length: u32,
    pub expected_quote_sha256: String,
    pub theme_id: String,
    pub show_colophon: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteLinkItemWire {
    pub quote_id: String,
    pub node_id: String,
    pub theme_id: String,
    pub quote_text: String,
    pub show_colophon: bool,
    pub url: String,
    pub image_url: String,
    pub chapter_url: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateQuoteLinkResponse {
    pub quote_id: String,
    pub node_id: String,
    pub theme_id: String,
    pub quote_text: String,
    pub show_colophon: bool,
    pub url: String,
    pub image_url: String,
    pub chapter_url: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub reused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListQuoteLinksResponse {
    pub quote_links: Vec<QuoteLinkItemWire>,
}

fn parse_contract_major_minor(contract: &str) -> Option<(u32, u32)> {
    let trimmed = contract.trim();
    let (maj, rest) = trimmed.split_once('.')?;
    let min_str = rest.split(['.', '-', '+']).next().unwrap_or("");
    let major = maj.parse::<u32>().ok()?;
    let minor = min_str.parse::<u32>().ok()?;
    Some((major, minor))
}

#[must_use]
pub fn contract_supports_snapshot(contract: &str) -> bool {
    matches!(parse_contract_major_minor(contract), Some((0, minor)) if minor >= 12)
}

#[must_use]
pub fn contract_supports_quote_links(contract: &str) -> bool {
    matches!(parse_contract_major_minor(contract), Some((0, minor)) if minor >= 19)
}

#[must_use]
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical_json(value, &mut out);
    out
}

fn write_canonical_json(value: &Value, out: &mut String) {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            out.push_str(&serde_json::to_string(value).unwrap_or_else(|_| "null".to_string()));
        }
        Value::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_canonical_json(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (idx, k) in keys.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(k).unwrap_or_else(|_| "\"\"".to_string()));
                out.push(':');
                write_canonical_json(&map[*k], out);
            }
            out.push('}');
        }
    }
}

fn strip_default_09_upsert_fields(node: &Value) -> Value {
    let Some(obj) = node.as_object() else {
        return node.clone();
    };
    let mut out: Map<String, Value> = obj.clone();
    if out.get("contentKind").and_then(Value::as_str) == Some("pages") {
        let is_webtoon = out.get("readingMode").and_then(Value::as_str) == Some("webtoon");
        let cover_offset = if is_webtoon {
            Value::Bool(false)
        } else {
            out.get("coverOffset")
                .and_then(Value::as_bool)
                .map_or(Value::Bool(true), Value::Bool)
        };
        out.insert("coverOffset".to_string(), cover_offset);
        return Value::Object(out);
    }
    let is_default_prose = match out.get("contentKind") {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s == "prose",
        _ => false,
    };
    if is_default_prose {
        out.remove("contentKind");
    }
    if matches!(out.get("pagesSha256"), None | Some(Value::Null)) {
        out.remove("pagesSha256");
    }
    if matches!(out.get("pageCount"), None | Some(Value::Null))
        || out.get("pageCount").and_then(Value::as_u64) == Some(0)
    {
        out.remove("pageCount");
    }
    if matches!(out.get("readingMode"), None | Some(Value::Null)) {
        out.remove("readingMode");
    }
    if matches!(out.get("coverOffset"), None | Some(Value::Null)) {
        out.remove("coverOffset");
    }
    Value::Object(out)
}

#[must_use]
pub fn manifest_fingerprint_value(req: &Value) -> String {
    let mut normalized = req.clone();
    if let Some(ops) = normalized.get_mut("ops").and_then(Value::as_object_mut)
        && let Some(upserts) = ops.get("upserts").and_then(Value::as_array)
    {
        let stripped: Vec<Value> = upserts.iter().map(strip_default_09_upsert_fields).collect();
        ops.insert("upserts".to_string(), Value::Array(stripped));
    }
    sha256_hex(canonical_json(&normalized).as_bytes())
}

#[must_use]
pub fn manifest_fingerprint(req: &PublishPreflightRequest) -> String {
    let val = serde_json::to_value(req).unwrap_or(Value::Null);
    manifest_fingerprint_value(&val)
}
