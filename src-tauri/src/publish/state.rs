use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kalem_publish_client::patch::LocalBaseCache;
use kalem_publish_client::wire::{
    AccountSnapshot, ManifestAsset, ManifestNodeUpsert, SiteMetadata, SiteSnapshotResponse,
};
use serde::{Deserialize, Serialize};

use crate::core::export::publish_html::PUBLISH_COMPILER_VERSION;
use crate::core::publish_model::PublishAuthMode;
use crate::core::{Error, Result};

const PUBLISH_STATE_SCHEMA_V: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LiveNodeCache {
    pub node_id: String,
    pub parent_id: Option<String>,
    pub kind: String,
    pub slug: String,
    pub title: String,
    pub sort_order: u32,
    pub word_count: u32,
    pub html_sha256: Option<String>,
    pub html_bytes: Option<u64>,
    pub published_at: Option<i64>,
    pub updated_at: i64,
    #[serde(default)]
    pub asset_hashes: Vec<String>,
    #[serde(default)]
    pub cached_plain_text: Option<String>,
}

impl LiveNodeCache {
    #[must_use]
    pub(crate) fn to_manifest_upsert(&self) -> ManifestNodeUpsert {
        ManifestNodeUpsert {
            node_id: self.node_id.clone(),
            parent_id: self.parent_id.clone(),
            kind: self.kind.clone(),
            slug: self.slug.clone(),
            title: self.title.clone(),
            sort_order: self.sort_order,
            word_count: self.word_count,
            html_sha256: self.html_sha256.clone(),
            html_bytes: self.html_bytes,
            content_kind: None,
            pages_sha256: None,
            page_count: None,
            reading_mode: None,
            cover_offset: None,
            published_at: self.published_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LocalPublishState {
    pub schema_v: u32,
    pub compiler_version: u32,
    pub site_id: String,
    pub site_generation: u64,
    pub state: String,
    pub active_release_id: Option<String>,
    pub previous_release_id: Option<String>,
    pub last_commit_release_kalem: Option<String>,
    pub custom_domain: Option<String>,
    pub last_synced_at: i64,
    pub etag: Option<String>,
    pub studio_node_count: u32,
    pub live_metadata: Option<SiteMetadata>,
    pub live_nodes: BTreeMap<String, LiveNodeCache>,
    pub live_assets: BTreeMap<String, ManifestAsset>,
}

impl LocalPublishState {
    #[must_use]
    pub(crate) fn from_snapshot(
        snap: &SiteSnapshotResponse,
        etag: Option<String>,
        now_ms: i64,
        prev_cache: Option<&LocalPublishState>,
    ) -> Self {
        let mut live_nodes = BTreeMap::new();
        for node in &snap.nodes {
            if node.source != "kalem" {
                continue;
            }
            let prev = prev_cache
                .filter(|c| c.compiler_version == PUBLISH_COMPILER_VERSION)
                .and_then(|c| c.live_nodes.get(&node.node_id))
                .filter(|p| p.html_sha256 == node.html_sha256);
            live_nodes.insert(
                node.node_id.clone(),
                LiveNodeCache {
                    node_id: node.node_id.clone(),
                    parent_id: node.parent_id.clone(),
                    kind: node.kind.clone(),
                    slug: node.slug.clone(),
                    title: node.title.clone(),
                    sort_order: node.sort_order,
                    word_count: node.word_count,
                    html_sha256: node.html_sha256.clone(),
                    html_bytes: node.html_bytes,
                    published_at: node.published_at,
                    updated_at: node.updated_at,
                    asset_hashes: prev.map(|p| p.asset_hashes.clone()).unwrap_or_default(),
                    cached_plain_text: prev.and_then(|p| p.cached_plain_text.clone()),
                },
            );
        }
        let mut live_assets = BTreeMap::new();
        for asset in &snap.assets {
            live_assets.insert(asset.hash.clone(), asset.clone());
        }
        Self {
            schema_v: PUBLISH_STATE_SCHEMA_V,
            compiler_version: PUBLISH_COMPILER_VERSION,
            site_id: snap.site_id.clone(),
            site_generation: snap.site_generation,
            state: snap.state.clone(),
            active_release_id: snap.active_release_id.clone(),
            previous_release_id: snap.previous_release_id.clone(),
            last_commit_release_kalem: snap.last_commit_release_kalem.clone(),
            custom_domain: snap.custom_domain.clone(),
            last_synced_at: now_ms,
            etag,
            studio_node_count: snap.studio_node_count,
            live_metadata: snap.metadata.clone(),
            live_nodes,
            live_assets,
        }
    }

    #[must_use]
    pub(crate) fn to_local_base_cache(&self) -> LocalBaseCache {
        LocalBaseCache {
            state: self.state.clone(),
            active_release_id: self.active_release_id.clone(),
            metadata: self.live_metadata.clone(),
            kalem_nodes: self
                .live_nodes
                .iter()
                .map(|(k, v)| (k.clone(), v.to_manifest_upsert()))
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PendingPublishJournal {
    pub site_id: String,
    pub client_release_id: String,
    pub request_json: String,
    pub release_id: Option<String>,
    #[serde(default)]
    pub uploaded_hashes: Vec<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LocalPublishAccount {
    pub account_id: String,
    pub device_id: String,
    pub auth_mode: PublishAuthMode,
    pub snapshot: AccountSnapshot,
}

#[must_use]
pub(crate) fn state_path(project_root: &Path) -> PathBuf {
    project_root
        .join(".kalem")
        .join("local")
        .join("publish-state.json")
}

#[must_use]
pub(crate) fn pending_path(project_root: &Path) -> PathBuf {
    project_root
        .join(".kalem")
        .join("local")
        .join("publish-pending.json")
}

#[must_use]
pub(crate) fn account_path(app_data_dir: &Path) -> PathBuf {
    if let Some(base_ov) = super::api_base_override() {
        let hash = blake3::hash(base_ov.as_bytes()).to_hex();
        return app_data_dir.join(format!("publish-account-{}.json", &hash[..8]));
    }
    app_data_dir.join("publish-account.json")
}

pub(crate) fn read_state(project_root: &Path) -> Option<LocalPublishState> {
    let raw = std::fs::read(state_path(project_root)).ok()?;
    let parsed: LocalPublishState = serde_json::from_slice(&raw).ok()?;
    (parsed.schema_v == PUBLISH_STATE_SCHEMA_V).then_some(parsed)
}

pub(crate) fn write_state(project_root: &Path, state: &LocalPublishState) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|e| Error::Invalid(format!("serialize publish state: {e}")))?;
    atomic_write(&state_path(project_root), &bytes)
}

pub(crate) fn clear_state(project_root: &Path) {
    let _ = std::fs::remove_file(state_path(project_root));
    let _ = std::fs::remove_file(pending_path(project_root));
}

pub(crate) fn read_pending(project_root: &Path) -> Option<PendingPublishJournal> {
    let raw = std::fs::read(pending_path(project_root)).ok()?;
    serde_json::from_slice(&raw).ok()
}

pub(crate) fn write_pending(project_root: &Path, journal: &PendingPublishJournal) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(journal)
        .map_err(|e| Error::Invalid(format!("serialize publish pending: {e}")))?;
    atomic_write(&pending_path(project_root), &bytes)
}

pub(crate) fn clear_pending(project_root: &Path) {
    let _ = std::fs::remove_file(pending_path(project_root));
}

pub(crate) fn read_account(app_data_dir: &Path) -> Option<LocalPublishAccount> {
    let raw = std::fs::read(account_path(app_data_dir)).ok()?;
    serde_json::from_slice(&raw).ok()
}

pub(crate) fn write_account(app_data_dir: &Path, acct: &LocalPublishAccount) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(acct)
        .map_err(|e| Error::Invalid(format!("serialize publish account: {e}")))?;
    atomic_write(&account_path(app_data_dir), &bytes)
}

pub(crate) fn delete_account(app_data_dir: &Path) {
    let _ = std::fs::remove_file(account_path(app_data_dir));
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicU64, Ordering};
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| Error::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{}.{seq}.kalem-tmp", std::process::id()));
    let mut file = std::fs::File::create(&tmp).map_err(|source| Error::Io {
        path: tmp.clone(),
        source,
    })?;
    if let Err(source) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::Io { path: tmp, source });
    }
    drop(file);
    if let Err(source) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::Io {
            path: path.to_path_buf(),
            source,
        });
    }
    Ok(())
}
