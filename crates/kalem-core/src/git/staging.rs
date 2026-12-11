use std::path::Path;

use git2::{Delta, DiffOptions, Index, Repository};

#[cfg(all(any(test, feature = "test-hooks"), feature = "sync"))]
use crate::timing_hooks::{Phase, at_phase};

use super::{GitResult, MAX_FILE, Store, log, other};

pub(super) const MAX_OMISSIONS: usize = 128;
pub(super) const MAX_OMISSION_PATH: usize = 512;

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "snake_case")]
pub enum OmissionKind {
    TooLarge,
    Excluded,
    Unsupported,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Omission {
    pub path: Vec<u8>,
    pub kind: OmissionKind,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Omissions {
    pub omissions: Vec<Omission>,
    pub overflow_scope: Option<Vec<u8>>,
}

impl Omissions {
    fn record(&mut self, path: &[u8], kind: OmissionKind) {
        let path = path.strip_suffix(b"/").unwrap_or(path);
        let key = (path, kind);
        match self
            .omissions
            .binary_search_by(|o| (o.path.as_slice(), o.kind).cmp(&key))
        {
            Ok(_) => {}
            Err(at) if self.omissions.len() < MAX_OMISSIONS && path.len() <= MAX_OMISSION_PATH => {
                self.omissions.insert(
                    at,
                    Omission {
                        path: path.to_vec(),
                        kind,
                    },
                );
            }
            Err(_) => {
                let mut scope = directory(path);
                if let Some(prior) = &self.overflow_scope {
                    while !contains(scope, prior) {
                        scope = directory(scope);
                    }
                }
                while scope.len() > MAX_OMISSION_PATH {
                    scope = directory(scope);
                }
                self.overflow_scope = Some(scope.to_vec());
            }
        }
    }
}

fn directory(path: &[u8]) -> &[u8] {
    path.iter()
        .rposition(|&c| c == b'/')
        .map_or(b"", |at| &path[..at])
}

fn contains(directory: &[u8], path: &[u8]) -> bool {
    directory.is_empty()
        || path == directory
        || path
            .strip_prefix(directory)
            .is_some_and(|suffix| suffix.starts_with(b"/"))
}

pub(super) struct Staging {
    pub(super) tree: git2::Oid,
    #[cfg_attr(not(any(feature = "sync", test)), allow(dead_code))]
    pub(super) omissions: Omissions,
}

impl Store {
    pub(super) fn stage(&mut self) -> GitResult<Staging> {
        #[cfg(test)]
        {
            self.stages += 1;
        }
        let mut index = self.repo.index()?;
        #[cfg(all(any(test, feature = "test-hooks"), feature = "sync"))]
        at_phase(Phase::Stage);
        let mut omissions = Omissions::default();
        let mut big = Vec::new();
        for add in [true, false] {
            self.stage_deltas(&mut index, &mut omissions, &mut big, add)?;
        }
        for display in big {
            let local_path = Path::new(&display);
            if index.get_path(local_path, 0).is_some() {
                index.remove_path(local_path)?;
            }
            if self.big_logged.insert(display.clone()) {
                let shown = if self.masked {
                    crate::shown::path(&display)
                } else {
                    display
                };
                log(&format!("{shown} is over 20 MB: not kept in history"));
            }
        }
        for entry in index.iter() {
            if !matches!(entry.mode, 0o100644 | 0o100755 | 0o100664) {
                omissions.record(&entry.path, OmissionKind::Unsupported);
            }
        }
        let tree = index.write_tree()?;
        index.write()?;
        Ok(Staging { tree, omissions })
    }

    fn stage_deltas(
        &mut self,
        index: &mut Index,
        omissions: &mut Omissions,
        big: &mut Vec<String>,
        add: bool,
    ) -> GitResult<()> {
        let mut opts = DiffOptions::new();
        opts.include_typechange(true)
            .include_untracked(add)
            .recurse_untracked_dirs(add)
            .include_ignored(add);
        let repo: &Repository = &self.repo;
        let diff = repo.diff_index_to_workdir(Some(index), Some(&mut opts))?;
        for delta in diff.deltas() {
            let old = delta.old_file();
            let path = old
                .path()
                .ok_or_else(|| other("staging delta without a path"))?;
            let raw = old
                .path_bytes()
                .ok_or_else(|| other("staging delta without a path"))?;
            if delta.status() == Delta::Ignored {
                omissions.record(raw, OmissionKind::Excluded);
                continue;
            }
            let size = self
                .fs
                .stat(&self.root.join(path))
                .ok()
                .flatten()
                .map_or(0, |e| e.size);
            if size > MAX_FILE {
                omissions.record(raw, OmissionKind::TooLarge);
                big.push(path.to_string_lossy().into_owned());
            } else if delta.new_file().exists() {
                index.add_path(delta.new_file().path().unwrap_or(path))?;
            } else {
                index.remove_path(path)?;
            }
        }
        Ok(())
    }
}
