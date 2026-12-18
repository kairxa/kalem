use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::{Error, Result};

#[derive(Default)]
pub struct ProjectLifecycle {
    active: Mutex<HashSet<PathBuf>>,
}

pub struct RootReservation {
    lifecycle: Arc<ProjectLifecycle>,
    key: PathBuf,
}

impl std::fmt::Debug for RootReservation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RootReservation")
            .field("key", &self.key)
            .finish()
    }
}

impl Drop for RootReservation {
    fn drop(&mut self) {
        let mut active = self
            .lifecycle
            .active
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        active.remove(&self.key);
    }
}

impl RootReservation {
    pub fn key(&self) -> &Path {
        &self.key
    }
}

pub fn normalize_root_key(path: &Path) -> Result<PathBuf> {
    if path.as_os_str().is_empty() {
        return Err(Error::Invalid("project path is empty".into()));
    }
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return Ok(canonical);
    }
    let mut missing: Vec<OsString> = Vec::new();
    let mut cur = path;
    loop {
        if let Ok(canonical) = std::fs::canonicalize(cur) {
            let mut out = canonical;
            for seg in missing.into_iter().rev() {
                out.push(seg);
            }
            return Ok(out);
        }
        let Some(parent) = cur.parent() else {
            return Err(Error::Invalid(
                "project path has no existing ancestor".into(),
            ));
        };
        let Some(name) = cur.file_name() else {
            return Err(Error::Invalid("project path has invalid component".into()));
        };
        let mut comps = Path::new(name).components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(n)), None) => missing.push(n.to_os_string()),
            _ => {
                return Err(Error::Invalid(
                    "project path contains non-normal segment".into(),
                ));
            }
        }
        if parent == cur {
            return Err(Error::Invalid(
                "project path has no existing ancestor".into(),
            ));
        }
        cur = parent;
    }
}

impl ProjectLifecycle {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn try_reserve(self: &Arc<Self>, path: &Path) -> Result<RootReservation> {
        let key = normalize_root_key(path)?;
        let mut active = self.active.lock().unwrap_or_else(|p| p.into_inner());
        if !active.insert(key.clone()) {
            return Err(Error::Busy(key));
        }
        Ok(RootReservation {
            lifecycle: Arc::clone(self),
            key,
        })
    }

    pub fn is_reserved(&self, path: &Path) -> bool {
        let Ok(key) = normalize_root_key(path) else {
            return false;
        };
        self.active
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(&key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_absent_nested_directories_via_existing_ancestor() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("projects").join("FirstBook");
        let norm = normalize_root_key(&target).unwrap();
        let expected = std::fs::canonicalize(tmp.path())
            .unwrap()
            .join("projects")
            .join("FirstBook");
        assert_eq!(norm, expected);
    }

    #[test]
    fn reservation_blocks_duplicate_until_dropped() {
        let tmp = tempfile::tempdir().unwrap();
        let life = ProjectLifecycle::new();
        let target = tmp.path().join("projects").join("BookA");
        let guard = life.try_reserve(&target).unwrap();
        assert!(matches!(life.try_reserve(&target), Err(Error::Busy(_))));
        assert!(life.is_reserved(&target));
        drop(guard);
        assert!(!life.is_reserved(&target));
        assert!(life.try_reserve(&target).is_ok());
    }
}
