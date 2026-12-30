use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::SystemTime;

use super::{Inner, Project, Shared};
use crate::assets::{
    self, ASSETS_DIR, MAX_INPUT, Prepared, Refusal, is_image_path, prepare, source_hash,
};
use crate::fs::{Entry, TMP_SUFFIX, io_err};
use crate::git::MAX_FILE;
use crate::model::{AssetAdded, AssetInfo};
use crate::research::RESEARCH_DIR;
use crate::storyboard::roughs::is_valid_rough_asset_rel_path;
use crate::{Error, Result};

pub(super) type ProbeCache = HashMap<String, (u64, Option<SystemTime>, u32, u32)>;
pub(super) type SketchUnderlayCache = HashMap<String, (u64, Option<SystemTime>, Option<String>)>;

pub fn doc_assets(doc_path: &str, body: &str) -> BTreeSet<String> {
    assets::image_refs(body)
        .iter()
        .filter_map(|src| assets::resolve(doc_path, src))
        .filter(|p| p.starts_with(&format!("{ASSETS_DIR}/")) && is_image_path(p))
        .collect()
}

pub fn doc_rough_assets(doc_path: &str, body: &str) -> BTreeSet<String> {
    assets::image_refs(body)
        .iter()
        .filter_map(|src| assets::resolve(doc_path, src))
        .filter(|p| is_valid_rough_asset_rel_path(p))
        .collect()
}

pub fn doc_rough_asset_occurrences(doc_path: &str, body: &str) -> Vec<String> {
    assets::image_refs(body)
        .iter()
        .filter_map(|src| assets::resolve(doc_path, src))
        .filter(|p| is_valid_rough_asset_rel_path(p))
        .collect()
}

impl Inner {
    fn cover_asset_path(&self) -> Option<String> {
        self.config
            .extra
            .get("cover")
            .and_then(serde_json::Value::as_str)
            .and_then(assets::normalize_project_image_path)
    }

    pub(super) fn asset_refs(&self) -> HashMap<String, u32> {
        let mut out: HashMap<String, u32> = HashMap::new();
        for n in self.store.nodes.values() {
            if let Ok(d) = n.doc() {
                let mut refs = doc_assets(&n.path, &d.body);
                if let Some(p) = crate::codex::read_portrait(d.front.extra.get("portrait")) {
                    refs.insert(p);
                }
                for a in refs {
                    *out.entry(a).or_default() += 1;
                }
            }
        }
        if self.has_templates_dir().unwrap_or(false) {
            for t in self.templates().unwrap_or_default() {
                for a in doc_assets(&t.info.id, &t.body) {
                    *out.entry(a).or_default() += 1;
                }
            }
        }
        if let Some(cover) = self.cover_asset_path()
            && cover.starts_with(&format!("{ASSETS_DIR}/"))
        {
            *out.entry(cover).or_default() += 1;
        }
        out
    }

    pub(super) fn rough_asset_refs(&self) -> HashMap<String, u32> {
        let mut out: HashMap<String, u32> = HashMap::new();
        for n in self.store.nodes.values() {
            if let Ok(d) = n.doc() {
                let mut refs = doc_rough_assets(&n.path, &d.body);
                if let Some(p) = crate::codex::read_portrait(d.front.extra.get("portrait"))
                    && is_valid_rough_asset_rel_path(&p)
                {
                    refs.insert(p);
                }
                for a in refs {
                    *out.entry(a).or_default() += 1;
                }
            }
        }
        if self.has_templates_dir().unwrap_or(false) {
            for t in self.templates().unwrap_or_default() {
                for a in doc_rough_assets(&t.info.id, &t.body) {
                    *out.entry(a).or_default() += 1;
                }
            }
        }
        if let Some(cover) = self.cover_asset_path()
            && is_valid_rough_asset_rel_path(&cover)
        {
            *out.entry(cover).or_default() += 1;
        }
        out
    }

    pub(super) fn rough_asset_occurrences(&self) -> HashMap<String, u32> {
        let mut out: HashMap<String, u32> = HashMap::new();
        for n in self.store.nodes.values() {
            if let Ok(d) = n.doc() {
                for a in doc_rough_asset_occurrences(&n.path, &d.body) {
                    *out.entry(a).or_default() += 1;
                }
            }
        }
        if self.has_templates_dir().unwrap_or(false) {
            for t in self.templates().unwrap_or_default() {
                for a in doc_rough_asset_occurrences(&t.info.id, &t.body) {
                    *out.entry(a).or_default() += 1;
                }
            }
        }
        if matches!(self.disk.is_link(RESEARCH_DIR), Ok(false))
            && matches!(self.disk.stat(RESEARCH_DIR), Ok(Some(e)) if e.is_dir)
        {
            let mut dirs = vec![RESEARCH_DIR.to_string()];
            while let Some(dir) = dirs.pop() {
                let Ok(entries) = self.disk.list(&dir) else {
                    continue;
                };
                for e in entries {
                    let rel = format!("{dir}/{}", e.name);
                    if !matches!(self.disk.is_link(&rel), Ok(false)) {
                        continue;
                    }
                    if e.is_dir {
                        dirs.push(rel);
                        continue;
                    }
                    if !e.name.to_ascii_lowercase().ends_with(".md") || e.size > 8 * 1024 * 1024 {
                        continue;
                    }
                    if let Ok(bytes) = self.disk.read(&rel)
                        && let Ok(text) = std::str::from_utf8(&bytes)
                    {
                        for a in doc_rough_asset_occurrences(&rel, text) {
                            *out.entry(a).or_default() += 1;
                        }
                    }
                }
            }
        }
        out
    }

    pub(super) fn assets_list(&mut self) -> Result<Vec<AssetInfo>> {
        if !self.disk.stat(ASSETS_DIR)?.is_some_and(|e| e.is_dir) {
            return Ok(Vec::new());
        }
        let refs = self.asset_refs();
        let mut out = Vec::new();
        for e in self.disk.list(ASSETS_DIR)? {
            if e.is_dir || e.name.ends_with(TMP_SUFFIX) || !is_image_path(&e.name) {
                continue;
            }
            let path = format!("{ASSETS_DIR}/{}", e.name);
            let n = refs.get(&path).copied().unwrap_or(0);
            out.push(self.info(&path, &e, n));
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    pub(super) fn info(&mut self, path: &str, e: &Entry, refs: u32) -> AssetInfo {
        let cached = self
            .asset_probes
            .get(path)
            .filter(|(size, mtime, ..)| *size == e.size && *mtime == e.modified)
            .map(|(.., w, h)| (*w, *h));
        let (width, height) = cached.unwrap_or_else(|| {
            let wh = self
                .disk
                .read(path)
                .ok()
                .and_then(|b| assets::probe(&b))
                .map_or((0, 0), |p| (p.width, p.height));
            self.asset_probes
                .insert(path.to_string(), (e.size, e.modified, wh.0, wh.1));
            wh
        });
        AssetInfo {
            path: path.to_string(),
            bytes: u32::try_from(e.size).unwrap_or(u32::MAX),
            width,
            height,
            format: path
                .rsplit_once('.')
                .map(|(_, x)| x.to_ascii_lowercase())
                .unwrap_or_default(),
            refs,
        }
    }

    fn asset_info(&mut self, path: &str) -> Result<AssetInfo> {
        let e = self
            .disk
            .stat(path)?
            .ok_or_else(|| Error::NotFound(path.to_string()))?;
        let refs = self.asset_refs().get(path).copied().unwrap_or(0);
        Ok(self.info(path, &e, refs))
    }

    fn find_asset(&self, hash: &str) -> Result<Option<String>> {
        if !self.disk.stat(ASSETS_DIR)?.is_some_and(|e| e.is_dir) {
            return Ok(None);
        }
        let hash12 = &hash[..12];
        Ok(self
            .disk
            .list(ASSETS_DIR)?
            .into_iter()
            .filter(|e| !e.is_dir)
            .find(|e| {
                ["png", "jpg", "gif"]
                    .iter()
                    .any(|x| e.name.ends_with(&format!("-{hash12}.{x}")))
            })
            .map(|e| format!("{ASSETS_DIR}/{}", e.name)))
    }

    fn deduped(&mut self, path: &str, source: &[u8]) -> Result<AssetAdded> {
        let asset = self.asset_info(path)?;
        let same = u64::from(asset.bytes) == source.len() as u64
            && self.disk.read(path).is_ok_and(|b| b == source);
        Ok(AssetAdded {
            large: u64::from(asset.bytes) > MAX_FILE,
            asset,
            deduped: true,
            converted: !same,
        })
    }

    pub(crate) fn asset_add_for_pull(
        &mut self,
        name: &str,
        bytes: &[u8],
        is_authorized: &dyn Fn() -> bool,
    ) -> (Result<AssetAdded>, bool, bool) {
        if !is_authorized() {
            return (Err(Error::Conflict("project_changed".into())), false, false);
        }
        if let Err(e) = self.disk.verify_no_symlink_ancestors(ASSETS_DIR) {
            return (Err(e), false, false);
        }
        let hash = source_hash(bytes);
        if !bytes.is_empty() {
            match self.find_asset(&hash) {
                Ok(Some(path)) => {
                    if let Err(e) = self.disk.verify_no_symlink_ancestors(&path) {
                        return (Err(e), false, false);
                    }
                    return (self.deduped(&path, bytes), false, false);
                }
                Ok(None) => {}
                Err(e) => return (Err(e), false, false),
            }
        }
        let prepared = match prepare(name, bytes) {
            Ok(p) => p,
            Err(e) => return (Err(e), false, false),
        };
        if !is_authorized() {
            return (Err(Error::Conflict("project_changed".into())), false, false);
        }
        if let Err(e) = self.disk.verify_no_symlink_ancestors(ASSETS_DIR) {
            return (Err(e), false, false);
        }
        match self.find_asset(&hash) {
            Ok(Some(path)) => {
                if let Err(e) = self.disk.verify_no_symlink_ancestors(&path) {
                    return (Err(e), false, false);
                }
                return (self.deduped(&path, bytes), false, false);
            }
            Ok(None) => {}
            Err(e) => return (Err(e), false, false),
        }
        let mut landed = false;
        let path = format!("{ASSETS_DIR}/{}", prepared.file_name);
        if let Err(e) = (|| -> Result<()> {
            self.disk.verify_no_symlink_ancestors(ASSETS_DIR)?;
            if self.disk.stat(ASSETS_DIR)?.is_none() {
                if !is_authorized() {
                    return Err(Error::Conflict("project_changed".into()));
                }
                self.disk.mkdir(ASSETS_DIR)?;
                landed = true;
            }
            self.disk.verify_no_symlink_ancestors(&path)?;
            Ok(())
        })() {
            return (Err(e), landed, false);
        }
        match super::guarded_write::create_new_guarded(
            &mut self.disk,
            &path,
            &prepared.bytes,
            &mut |d| {
                is_authorized()
                    && d.verify_no_symlink_ancestors(&path).is_ok()
                    && d.stat(&path).ok().flatten().is_none()
            },
        ) {
            Ok(super::guarded_write::GuardedOutcome::Written { durability_warning }) => {
                landed = true;
                let res = self.asset_info(&path).map(|asset| AssetAdded {
                    asset,
                    deduped: false,
                    converted: prepared.converted,
                    large: prepared.bytes.len() as u64 > MAX_FILE,
                });
                (res, landed, durability_warning)
            }
            Ok(super::guarded_write::GuardedOutcome::Stale) => {
                if !is_authorized() {
                    return (
                        Err(Error::Conflict("project_changed".into())),
                        landed,
                        false,
                    );
                }
                let same = self
                    .disk
                    .read_regular_max_opt(&path, super::guarded_write::MAX_GUARDED_READ_BYTES)
                    .ok()
                    .flatten()
                    .is_some_and(|b| b == prepared.bytes);
                if same {
                    let res = self.asset_info(&path).map(|asset| AssetAdded {
                        asset,
                        deduped: true,
                        converted: prepared.converted,
                        large: prepared.bytes.len() as u64 > MAX_FILE,
                    });
                    (res, landed, false)
                } else {
                    (Err(Error::Conflict("asset_changed".into())), landed, false)
                }
            }
            Err(e) => (Err(e), landed, false),
        }
    }

    pub(crate) fn asset_add_locked(&mut self, name: &str, bytes: &[u8]) -> Result<AssetAdded> {
        let hash = source_hash(bytes);
        if !bytes.is_empty()
            && let Some(path) = self.find_asset(&hash)?
        {
            return self.deduped(&path, bytes);
        }
        let prepared = prepare(name, bytes)?;
        if let Some(path) = self.find_asset(&hash)? {
            return self.deduped(&path, bytes);
        }
        self.store_asset(&prepared)
    }

    fn store_asset(&mut self, p: &Prepared) -> Result<AssetAdded> {
        if self.disk.stat(ASSETS_DIR)?.is_none() {
            self.disk.mkdir(ASSETS_DIR)?;
        }
        let path = format!("{ASSETS_DIR}/{}", p.file_name);
        self.disk.write(&path, &p.bytes)?;
        let asset = self.asset_info(&path)?;
        Ok(AssetAdded {
            asset,
            deduped: false,
            converted: p.converted,
            large: p.bytes.len() as u64 > MAX_FILE,
        })
    }
}

impl Shared {
    pub fn assets_list(&self) -> Result<Vec<AssetInfo>> {
        self.inner().assets_list()
    }

    pub fn asset_add(&self, name: &str, bytes: &[u8]) -> Result<AssetAdded> {
        let hash = source_hash(bytes);
        if !bytes.is_empty() {
            let mut g = self.inner();
            if let Some(path) = g.find_asset(&hash)? {
                return g.deduped(&path, bytes);
            }
        }
        let prepared = prepare(name, bytes)?;
        let mut g = self.inner();
        if let Some(path) = g.find_asset(&hash)? {
            return g.deduped(&path, bytes);
        }
        g.store_asset(&prepared)
    }

    pub fn asset_import(&self, path: &Path) -> Result<AssetAdded> {
        let fs = self.inner().disk.fs.clone();
        let not_found = || Error::NotFound(path.display().to_string());
        let entry = fs
            .stat(path)
            .map_err(|e| io_err(path, e))?
            .ok_or_else(not_found)?;
        if entry.is_dir {
            return Err(Refusal::Folder.err(None));
        }
        if entry.size > MAX_INPUT {
            return Err(Refusal::TooBig.err(None));
        }
        let bytes = fs.read(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => not_found(),
            _ => io_err(path, e),
        })?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.asset_add(&name, &bytes)
    }
}

impl super::Disk {
    pub fn names(&self, rel: &str) -> Result<Vec<String>> {
        Ok(self.list(rel)?.into_iter().map(|e| e.name).collect())
    }

    pub fn write_new(&mut self, rel: &str, bytes: &[u8]) -> Result<()> {
        let p = self.checked_abs(rel)?;
        self.fs.write_new_atomic(&p, bytes)?;
        self.record_write(rel, p, bytes);
        Ok(())
    }
}

impl Project {
    pub fn assets_list(&self) -> Result<Vec<AssetInfo>> {
        self.shared.assets_list()
    }

    pub fn asset_add(&mut self, name: &str, bytes: &[u8]) -> Result<AssetAdded> {
        self.shared.asset_add(name, bytes)
    }

    pub fn asset_import(&mut self, path: &Path) -> Result<AssetAdded> {
        self.shared.asset_import(path)
    }
}
