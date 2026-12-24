use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kalem_publish_client::patch::LocalBaseCache;
use kalem_publish_client::wire::{
    AccountSnapshot, ManifestAsset, ManifestNodeUpsert, SiteMetadata, SiteSnapshotResponse,
};
use serde::{Deserialize, Serialize};

use crate::publish_html::PUBLISH_COMPILER_VERSION;
use kalem_core::fs::{ProjectFs, StdFs, io_err};
use kalem_core::publish_model::PublishAuthMode;
use kalem_core::{Error, Result};

const PUBLISH_STATE_SCHEMA_V: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveNodeCache {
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
    #[serde(default)]
    pub cached_canonical_quote_text: Option<String>,
    #[serde(default)]
    pub cached_canonical_quote_version: Option<u32>,
}

impl LiveNodeCache {
    #[must_use]
    pub fn to_manifest_upsert(&self) -> ManifestNodeUpsert {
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
pub struct LocalPublishState {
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
    pub fn from_snapshot(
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
                    cached_canonical_quote_text: prev
                        .and_then(|p| p.cached_canonical_quote_text.clone()),
                    cached_canonical_quote_version: prev
                        .and_then(|p| p.cached_canonical_quote_version),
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
    pub fn to_local_base_cache(&self) -> LocalBaseCache {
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
pub struct PendingPublishJournal {
    pub site_id: String,
    pub client_release_id: String,
    pub request_json: String,
    pub release_id: Option<String>,
    #[serde(default)]
    pub uploaded_hashes: Vec<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalPublishAccount {
    pub account_id: String,
    pub device_id: String,
    pub auth_mode: PublishAuthMode,
    #[serde(default)]
    pub token_sha256: Option<String>,
    pub snapshot: AccountSnapshot,
}

#[must_use]
pub fn state_path(project_root: &Path) -> PathBuf {
    project_root
        .join(".kalem")
        .join("local")
        .join("publish-state.json")
}

#[must_use]
pub fn pending_path(project_root: &Path) -> PathBuf {
    project_root
        .join(".kalem")
        .join("local")
        .join("publish-pending.json")
}

#[must_use]
pub fn account_path(app_data_dir: &Path) -> PathBuf {
    if let Some(base_ov) = super::api_base_override() {
        let hash = blake3::hash(base_ov.as_bytes()).to_hex();
        return app_data_dir.join(format!("publish-account-{}.json", &hash[..8]));
    }
    app_data_dir.join("publish-account.json")
}

fn read_json<T: for<'de> Deserialize<'de>>(
    fs: &dyn ProjectFs,
    path: &Path,
    label: &str,
) -> Result<Option<T>> {
    match fs.read(path) {
        Ok(raw) => serde_json::from_slice(&raw)
            .map(Some)
            .map_err(|e| Error::Invalid(format!("corrupt {label}: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_err(path, e)),
    }
}

pub fn read_state(project_root: &Path) -> Result<Option<LocalPublishState>> {
    read_state_with(&StdFs, project_root)
}

pub fn read_state_with(
    fs: &dyn ProjectFs,
    project_root: &Path,
) -> Result<Option<LocalPublishState>> {
    let path = state_path(project_root);
    let raw = match fs.read(&path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(&path, e)),
    };
    let val: serde_json::Value = serde_json::from_slice(&raw)
        .map_err(|e| Error::Invalid(format!("corrupt publish state: {e}")))?;
    if val.get("schema_v").and_then(serde_json::Value::as_u64)
        != Some(u64::from(PUBLISH_STATE_SCHEMA_V))
    {
        return Ok(None);
    }
    let parsed: LocalPublishState = serde_json::from_value(val)
        .map_err(|e| Error::Invalid(format!("corrupt publish state: {e}")))?;
    Ok(Some(parsed))
}

pub fn write_state(project_root: &Path, state: &LocalPublishState) -> Result<()> {
    write_state_with(&StdFs, project_root, state)
}

pub fn write_state_with(
    fs: &dyn ProjectFs,
    project_root: &Path,
    state: &LocalPublishState,
) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|e| Error::Invalid(format!("serialize publish state: {e}")))?;
    atomic_write(fs, &state_path(project_root), &bytes)
}

pub fn clear_state(project_root: &Path) {
    let _ = StdFs.remove_file(&state_path(project_root));
    let _ = StdFs.remove_file(&pending_path(project_root));
}

pub fn read_pending(project_root: &Path) -> Result<Option<PendingPublishJournal>> {
    read_pending_with(&StdFs, project_root)
}

pub fn read_pending_with(
    fs: &dyn ProjectFs,
    project_root: &Path,
) -> Result<Option<PendingPublishJournal>> {
    read_json(fs, &pending_path(project_root), "publish pending journal")
}

pub fn write_pending(project_root: &Path, journal: &PendingPublishJournal) -> Result<()> {
    write_pending_with(&StdFs, project_root, journal)
}

pub fn write_pending_with(
    fs: &dyn ProjectFs,
    project_root: &Path,
    journal: &PendingPublishJournal,
) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(journal)
        .map_err(|e| Error::Invalid(format!("serialize publish pending: {e}")))?;
    atomic_write(fs, &pending_path(project_root), &bytes)
}

pub fn clear_pending(project_root: &Path) {
    let _ = StdFs.remove_file(&pending_path(project_root));
}

pub fn read_account(app_data_dir: &Path) -> Result<Option<LocalPublishAccount>> {
    read_account_with(&StdFs, app_data_dir)
}

pub fn read_account_with(
    fs: &dyn ProjectFs,
    app_data_dir: &Path,
) -> Result<Option<LocalPublishAccount>> {
    read_json(fs, &account_path(app_data_dir), "publish account")
}

pub fn write_account(app_data_dir: &Path, acct: &LocalPublishAccount) -> Result<()> {
    write_account_with(&StdFs, app_data_dir, acct)
}

pub fn write_account_with(
    fs: &dyn ProjectFs,
    app_data_dir: &Path,
    acct: &LocalPublishAccount,
) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(acct)
        .map_err(|e| Error::Invalid(format!("serialize publish account: {e}")))?;
    atomic_write(fs, &account_path(app_data_dir), &bytes)
}

pub fn delete_account(app_data_dir: &Path) {
    let _ = StdFs.remove_file(&account_path(app_data_dir));
}

fn ensure_durable_dir(fs: &dyn ProjectFs, dir: &Path) -> Result<()> {
    let mut created = Vec::new();
    let mut cur = dir;
    loop {
        if fs.stat(cur).map_err(|e| io_err(cur, e))?.is_some() {
            break;
        }
        created.push(cur.to_path_buf());
        let Some(parent) = cur.parent() else {
            break;
        };
        if parent.as_os_str().is_empty() || parent == cur {
            break;
        }
        cur = parent;
    }
    if !created.is_empty() {
        fs.create_dir_all(dir).map_err(|e| io_err(dir, e))?;
        for made in created.into_iter().rev() {
            if let Some(parent) = made.parent()
                && !parent.as_os_str().is_empty()
            {
                fs.sync_dir(parent).map_err(|e| io_err(parent, e))?;
            }
        }
    }
    Ok(())
}

fn atomic_write(fs: &dyn ProjectFs, path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        ensure_durable_dir(fs, parent)?;
    }
    fs.write_atomic_unique(path, bytes)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use kalem_publish_client::wire::AccountSnapshot;

    use super::*;
    use kalem_core::fs::TMP_SUFFIX;
    use kalem_core::fs::fault::FaultFs;
    use kalem_core::volatile_fs::VolatileFs;

    fn sample_state(site_id: &str, generation: u64) -> LocalPublishState {
        LocalPublishState {
            schema_v: PUBLISH_STATE_SCHEMA_V,
            compiler_version: PUBLISH_COMPILER_VERSION,
            site_id: site_id.to_string(),
            site_generation: generation,
            state: "published".to_string(),
            active_release_id: Some(format!("rel_{generation}")),
            previous_release_id: None,
            last_commit_release_kalem: Some(format!("rel_{generation}")),
            custom_domain: None,
            last_synced_at: 1_700_000_000_000,
            etag: Some(format!("\"etag-{generation}\"")),
            studio_node_count: 0,
            live_metadata: None,
            live_nodes: BTreeMap::new(),
            live_assets: BTreeMap::new(),
        }
    }

    fn sample_pending(site_id: &str, rel_id: Option<&str>) -> PendingPublishJournal {
        PendingPublishJournal {
            site_id: site_id.to_string(),
            client_release_id: "rel_client_1".to_string(),
            request_json: "{\"mode\":\"patch\"}".to_string(),
            release_id: rel_id.map(str::to_string),
            uploaded_hashes: Vec::new(),
            created_at_ms: 1_700_000_000_000,
        }
    }

    fn sample_account() -> LocalPublishAccount {
        let snapshot: AccountSnapshot = serde_json::from_str(
            r#"{
                "accountId": "acc_1",
                "plan": "free",
                "paidUntil": null,
                "accountStatus": "active",
                "limits": {
                    "maxSites": 3,
                    "maxStorageBytes": 100000000,
                    "maxHeldBytes": 10000000,
                    "maxHtmlBytes": 2000000,
                    "maxAssetBytes": 5000000,
                    "maxNodesPerSite": 500,
                    "maxAssetsPerSite": 200,
                    "maxPagesPerChapter": 100,
                    "maxPageBytes": 2000000,
                    "maxExtraPages": 20,
                    "maxCommitsPerDay": 50,
                    "maxPreflightsPerDay": 100,
                    "maxBlobPutsPerDay": 200,
                    "maxCustomDomainsPerSite": 0
                },
                "usage": {
                    "sites": 1,
                    "bytes": 1024,
                    "held": 0
                }
            }"#,
        )
        .unwrap();
        LocalPublishAccount {
            account_id: "acc_1".to_string(),
            device_id: "dev_1".to_string(),
            auth_mode: PublishAuthMode::SyncLinked,
            token_sha256: None,
            snapshot,
        }
    }

    fn tmp_entries(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(TMP_SUFFIX))
            .collect()
    }

    #[test]
    fn state_and_pending_retry_transient_busy_renames() {
        let tmp = tempfile::tempdir().unwrap();
        let fs = FaultFs::failing_renames(2);
        let st = sample_state("site_1", 1);
        write_state_with(&fs, tmp.path(), &st).unwrap();
        assert_eq!(fs.renames(), 3);
        assert_eq!(read_state_with(&fs, tmp.path()).unwrap(), Some(st));

        let fs2 = FaultFs::failing_renames(2);
        let pending = sample_pending("site_1", Some("rel_srv_1"));
        write_pending_with(&fs2, tmp.path(), &pending).unwrap();
        assert_eq!(fs2.renames(), 3);
        assert_eq!(read_pending_with(&fs2, tmp.path()).unwrap(), Some(pending));
        assert!(tmp_entries(&tmp.path().join(".kalem/local")).is_empty());
    }

    #[test]
    fn mid_write_storage_full_preserves_prior_publish_state_and_leaves_no_tmp() {
        let tmp = tempfile::tempdir().unwrap();
        let initial_state = sample_state("site_1", 1);
        let initial_pending = sample_pending("site_1", None);
        write_state(tmp.path(), &initial_state).unwrap();
        write_pending(tmp.path(), &initial_pending).unwrap();

        let fs = FaultFs::default();
        fs.fail_mid_write_full.store(1, Ordering::SeqCst);
        let err = write_state_with(&fs, tmp.path(), &sample_state("site_1", 2)).unwrap_err();
        assert!(
            matches!(err, Error::Io { ref source, .. } if source.kind() == std::io::ErrorKind::StorageFull),
            "{err:?}"
        );
        assert_eq!(read_state(tmp.path()).unwrap(), Some(initial_state));

        fs.fail_mid_write_full.store(1, Ordering::SeqCst);
        let err = write_pending_with(&fs, tmp.path(), &sample_pending("site_1", Some("rel_2")))
            .unwrap_err();
        assert!(
            matches!(err, Error::Io { ref source, .. } if source.kind() == std::io::ErrorKind::StorageFull),
            "{err:?}"
        );
        assert_eq!(read_pending(tmp.path()).unwrap(), Some(initial_pending));
        assert!(tmp_entries(&tmp.path().join(".kalem/local")).is_empty());
    }

    #[test]
    fn corrupt_publish_json_returns_error_instead_of_none() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(read_state(tmp.path()).unwrap(), None);
        assert_eq!(read_pending(tmp.path()).unwrap(), None);
        assert_eq!(read_account(tmp.path()).unwrap(), None);

        let local_dir = tmp.path().join(".kalem/local");
        std::fs::create_dir_all(&local_dir).unwrap();
        std::fs::write(state_path(tmp.path()), b"{truncated").unwrap();
        std::fs::write(pending_path(tmp.path()), b"{truncated").unwrap();
        std::fs::write(account_path(tmp.path()), b"{truncated").unwrap();

        assert!(matches!(read_state(tmp.path()), Err(Error::Invalid(_))));
        assert!(matches!(read_pending(tmp.path()), Err(Error::Invalid(_))));
        assert!(matches!(read_account(tmp.path()), Err(Error::Invalid(_))));

        write_account(tmp.path(), &sample_account()).unwrap();
        assert!(read_account(tmp.path()).unwrap().is_some());
    }

    #[test]
    fn volatile_fs_cut_image_recovers_complete_pending_journal() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("book");
        std::fs::create_dir_all(&root).unwrap();
        let vfs = VolatileFs::new(&root);

        let j1 = sample_pending("site_1", None);
        write_pending_with(&vfs, &root, &j1).unwrap();
        let j2 = sample_pending("site_1", Some("rel_srv_99"));
        write_pending_with(&vfs, &root, &j2).unwrap();

        assert!(vfs.violations().is_empty(), "{:?}", vfs.violations());
        assert!(vfs.mirror_ok().is_ok(), "{:?}", vfs.mirror_ok());

        let cut = tmp.path().join("cut");
        vfs.materialise_lost(&cut);
        let recovered = read_pending(&cut).unwrap().expect("durable journal");
        assert_eq!(recovered, j2);
    }

    #[test]
    fn volatile_fs_cut_image_recovers_account_in_fresh_nested_profile_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("app-data");
        std::fs::create_dir_all(&base).unwrap();
        let vfs = VolatileFs::new(&base);

        let nested_profile = base.join("profiles").join("writer-1");
        let acct = sample_account();
        write_account_with(&vfs, &nested_profile, &acct).unwrap();

        assert!(vfs.violations().is_empty(), "{:?}", vfs.violations());
        assert!(vfs.mirror_ok().is_ok(), "{:?}", vfs.mirror_ok());

        let cut = tmp.path().join("cut-acct");
        vfs.materialise_lost(&cut);
        let recovered = read_account(&cut.join("profiles").join("writer-1"))
            .unwrap()
            .expect("durable account in nested profile dir");
        assert_eq!(recovered, acct);
    }

    #[test]
    fn future_schema_version_returns_none_not_corrupt_error() {
        let tmp = tempfile::tempdir().unwrap();
        let local_dir = tmp.path().join(".kalem/local");
        std::fs::create_dir_all(&local_dir).unwrap();
        std::fs::write(
            state_path(tmp.path()),
            br#"{"schema_v": 99, "future_field": true}"#,
        )
        .unwrap();
        assert_eq!(read_state(tmp.path()).unwrap(), None);
    }
}
