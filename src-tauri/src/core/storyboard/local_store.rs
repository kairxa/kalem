use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::safe_io::norm_path;
use crate::core::fs::{ProjectFs, StdFs, io_err};
use crate::core::project::format::{PROJECT_FILE, project_from_yaml};
use crate::core::project::naming::safe_part;
use crate::core::{Result, log};

pub const STORE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoughRecord {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_anchor: Option<String>,
    pub page_index: usize,
    pub source_size: u64,
    pub source_mtime_ms: u64,
    pub source_blake3: String,
    pub width: u32,
    pub height: u32,
    pub orientation: u8,
    pub asset_path: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterLinkState {
    pub folder: String,
    #[serde(default)]
    pub records: BTreeMap<String, RoughRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalStoryboardStore {
    pub version: u32,
    pub project_id: String,
    pub project_root: String,
    #[serde(default)]
    pub chapters: BTreeMap<String, ChapterLinkState>,
}

impl LocalStoryboardStore {
    pub fn empty(project_id: &str, project_root: &Path) -> Self {
        Self {
            version: STORE_VERSION,
            project_id: project_id.to_string(),
            project_root: norm_path(project_root),
            chapters: BTreeMap::new(),
        }
    }
}

pub fn store_dir(app_local_data: &Path, profile: Option<&str>) -> PathBuf {
    match profile {
        Some(p) => app_local_data.join("profiles").join(p).join("storyboard"),
        None => app_local_data.join("storyboard"),
    }
}

fn root_tag(project_root: &Path) -> String {
    let norm = norm_path(project_root);
    let h = blake3::hash(norm.as_bytes()).to_hex();
    h[..8].to_string()
}

fn prior_root_still_owns_id(fs: &dyn ProjectFs, prior_root: &str, project_id: &str) -> bool {
    let yaml_path = Path::new(prior_root).join(PROJECT_FILE);
    let Ok(bytes) = fs.read(&yaml_path) else {
        return false;
    };
    project_from_yaml(&bytes).is_ok_and(|p| p.id == project_id)
}

pub fn resolve_store_path(
    fs: &dyn ProjectFs,
    dir: &Path,
    project_id: &str,
    project_root: &Path,
) -> PathBuf {
    let base = safe_part(project_id);
    let primary = dir.join(format!("{base}.json"));
    let wanted_root = norm_path(project_root);
    let Ok(raw) = fs.read(&primary) else {
        return primary;
    };
    let Ok(existing) = serde_json::from_slice::<LocalStoryboardStore>(&raw) else {
        return primary;
    };
    if existing.project_id == project_id {
        if existing.project_root == wanted_root {
            return primary;
        }
        if !prior_root_still_owns_id(fs, &existing.project_root, project_id) {
            return primary;
        }
    }
    dir.join(format!("{base}-{}.json", root_tag(project_root)))
}

pub fn load_store(
    fs: &dyn ProjectFs,
    dir: &Path,
    project_id: &str,
    project_root: &Path,
) -> Result<(PathBuf, LocalStoryboardStore)> {
    let path = resolve_store_path(fs, dir, project_id, project_root);
    let Ok(raw) = fs.read(&path) else {
        return Ok((path, LocalStoryboardStore::empty(project_id, project_root)));
    };
    match serde_json::from_slice::<LocalStoryboardStore>(&raw) {
        Ok(mut store) if store.version <= STORE_VERSION && store.project_id == project_id => {
            store.project_root = norm_path(project_root);
            Ok((path, store))
        }
        _ => {
            let bak = path.with_extension("json.bak");
            match fs.write_atomic(&bak, &raw) {
                Ok(()) => {
                    if let Err(e) = fs.remove_file(&path) {
                        log(&format!("storyboard store reset remove failed: {e}"));
                    }
                }
                Err(e) => {
                    log(&format!("storyboard store backup failed: {e}"));
                }
            }
            Ok((path, LocalStoryboardStore::empty(project_id, project_root)))
        }
    }
}

pub fn save_store(
    fs: &dyn ProjectFs,
    dir: &Path,
    path: &Path,
    store: &LocalStoryboardStore,
) -> Result<()> {
    fs.create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let bytes = serde_json::to_vec_pretty(store)
        .map_err(|e| crate::core::Error::Invalid(format!("storyboard store encode: {e}")))?;
    fs.write_atomic(path, &bytes)
}

pub fn load_std(
    dir: &Path,
    project_id: &str,
    project_root: &Path,
) -> Result<(PathBuf, LocalStoryboardStore)> {
    load_store(&StdFs, dir, project_id, project_root)
}

pub fn save_std(dir: &Path, path: &Path, store: &LocalStoryboardStore) -> Result<()> {
    save_store(&StdFs, dir, path, store)
}
