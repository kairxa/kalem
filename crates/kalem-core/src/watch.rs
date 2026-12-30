use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::fs::{ProjectFs, TMP_SUFFIX};
use crate::model::{
    AssetInfo, CodexEntry, Collection, Committed, ConflictArrival, ConflictInfo, ExternalChange,
    MentionsUpdated, ProjectSnapshot, ResearchListing, RevisionStatus, SketchSavedEvent,
};
use crate::store::{DocStore, NodeData};

#[derive(Debug, Clone, PartialEq)]
pub enum CoreEvent {
    External(ExternalChange),
    Reloaded(Box<ProjectSnapshot>),
    Collections(Vec<Collection>),
    Committed(Committed),
    Conflicts(Vec<ConflictInfo>),
    ConflictArrival(ConflictArrival),
    Codex(Vec<CodexEntry>),
    Mentions(MentionsUpdated),
    Assets(Vec<AssetInfo>),
    Revisions(RevisionStatus),
    Research(ResearchListing),
    Timeline,
    Style,
    Cuttings,
    SketchSaved(SketchSavedEvent),
}

pub type EventSink = std::sync::Arc<dyn Fn(CoreEvent) + Send + Sync>;

const SELF_WRITE_TTL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    File(String, u64),
    Present,
    Absent,
}

#[derive(Debug, Default)]
pub struct SelfWrites {
    entries: Vec<(PathBuf, Expect, Instant)>,
    pruned: Option<Instant>,
}

impl SelfWrites {
    pub fn record(&mut self, path: PathBuf, expect: Expect) {
        self.entries.retain(|(p, _, _)| p != &path);
        self.entries.push((path, expect, Instant::now()));
    }

    #[cfg(feature = "sync")]
    pub fn written_since(&self, path: &Path, since: Instant) -> bool {
        self.pruned.is_some_and(|newest| newest >= since)
            || self
                .entries
                .iter()
                .any(|(p, _, t)| p == path && *t >= since)
    }

    pub fn is_ours(&mut self, fs: &dyn ProjectFs, path: &Path) -> bool {
        let now = Instant::now();
        let pruned = &mut self.pruned;
        self.entries.retain(|(_, _, t)| {
            let keep = now.duration_since(*t) < SELF_WRITE_TTL;
            if !keep && pruned.is_none_or(|newest| *t > newest) {
                *pruned = Some(*t);
            }
            keep
        });
        let Some((_, expect, _)) = self.entries.iter().find(|(p, _, _)| p == path) else {
            return false;
        };
        match expect {
            Expect::File(h, len) => fs
                .read_regular_max(path, *len)
                .is_ok_and(|bytes| bytes.len() as u64 == *len && &crate::store::hash(&bytes) == h),
            Expect::Present => fs.stat(path).is_ok_and(|s| s.is_some()),
            Expect::Absent => fs.stat(path).is_ok_and(|s| s.is_none()),
        }
    }
}

pub fn under_root(root: &Path, canonical_root: Option<&Path>, path: &Path) -> PathBuf {
    if path.starts_with(root) {
        return path.to_path_buf();
    }
    match canonical_root.and_then(|c| path.strip_prefix(c).ok()) {
        Some(rel) => root.join(rel),
        None => path.to_path_buf(),
    }
}

pub fn is_ignored(root: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else {
        return true;
    };
    let mut parts = rel.components();
    let Some(first) = parts.next() else {
        return true;
    };
    let first = first.as_os_str().to_string_lossy();
    first == ".kalem"
        || first == ".git"
        || path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().ends_with(TMP_SUFFIX))
}

pub fn diff(old: &DocStore, new: &DocStore) -> Vec<ExternalChange> {
    let mut out = Vec::new();
    let mut ids: Vec<&String> = old.nodes.keys().collect();
    ids.sort();
    for id in ids {
        let NodeData::Doc(before) = &old.nodes[id].data else {
            continue;
        };
        match new.nodes.get(id).map(|n| &n.data) {
            Some(NodeData::Doc(after)) => {
                if after.hash != before.hash || after.front != before.front {
                    out.push(ExternalChange::DocModified {
                        id: id.clone(),
                        hash: after.hash.clone(),
                    });
                }
            }
            _ => out.push(ExternalChange::DocRemoved { id: id.clone() }),
        }
    }
    if old.tree() != new.tree() {
        out.push(ExternalChange::TreeChanged);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::StdFs;

    #[test]
    fn ignored_paths() {
        let root = Path::new("/p");
        assert!(is_ignored(root, Path::new("/p/.kalem/conflicts/a.md")));
        assert!(is_ignored(root, Path::new("/p/.git/index")));
        assert!(is_ignored(root, Path::new("/p/manuscript/a.md.kalem-tmp")));
        assert!(is_ignored(root, Path::new("/p")));
        assert!(is_ignored(root, Path::new("/elsewhere/a.md")));
        assert!(!is_ignored(root, Path::new("/p/manuscript/a.md")));
        assert!(!is_ignored(root, Path::new("/p/kalem.yaml")));
    }

    #[test]
    fn a_canonical_event_path_maps_back_under_the_root_as_opened() {
        let root = Path::new("/var/p");
        let canon = Path::new("/private/var/p");
        assert_eq!(
            under_root(
                root,
                Some(canon),
                Path::new("/private/var/p/manuscript/a.md")
            ),
            Path::new("/var/p/manuscript/a.md")
        );
        assert_eq!(
            under_root(root, Some(canon), Path::new("/var/p/a.md")),
            Path::new("/var/p/a.md")
        );
        assert_eq!(
            under_root(root, Some(canon), Path::new("/elsewhere/a.md")),
            Path::new("/elsewhere/a.md")
        );
        assert_eq!(
            under_root(root, None, Path::new("/private/var/p/a.md")),
            Path::new("/private/var/p/a.md")
        );
    }

    #[test]
    fn self_writes_match_by_path_and_hash() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.md");
        std::fs::write(&p, b"mine").unwrap();
        let mut sw = SelfWrites::default();
        sw.record(
            p.clone(),
            Expect::File(crate::store::hash(b"mine"), b"mine".len() as u64),
        );
        assert!(sw.is_ours(&StdFs, &p));

        std::fs::write(&p, b"mine-plus-extra-bytes").unwrap();
        assert!(!sw.is_ours(&StdFs, &p));
        #[cfg(unix)]
        {
            let other = dir.path().join("other.md");
            std::fs::write(&other, b"mine").unwrap();
            std::fs::remove_file(&p).unwrap();
            std::os::unix::fs::symlink(&other, &p).unwrap();
            assert!(!sw.is_ours(&StdFs, &p));
        }
        std::fs::write(&p, b"theirs").unwrap();
        assert!(!sw.is_ours(&StdFs, &p), "same path, other content");
        assert!(!sw.is_ours(&StdFs, &dir.path().join("b.md")));

        let gone = dir.path().join("gone.md");
        sw.record(gone.clone(), Expect::Absent);
        assert!(sw.is_ours(&StdFs, &gone));
        sw.record(p.clone(), Expect::Present);
        assert!(sw.is_ours(&StdFs, &p));
    }
}

#[cfg(all(test, feature = "sync"))]
mod written_since_tests {
    use super::*;

    #[test]
    fn written_since_reads_records_and_the_prune_watermark() {
        let mut writes = SelfWrites::default();
        let a = PathBuf::from("/book/a.md");
        let b = PathBuf::from("/book/b.md");
        let before = Instant::now();
        writes.record(a.clone(), Expect::Present);
        let after = Instant::now();
        assert!(writes.written_since(&a, before), "a record from then on");
        assert!(!writes.written_since(&b, before), "another path's");
        std::thread::sleep(Duration::from_millis(5));
        assert!(!writes.written_since(&a, Instant::now()), "a record before");
        writes.entries[0].2 = after - SELF_WRITE_TTL - Duration::from_millis(1);
        let pruned_at = writes.entries[0].2;
        let _ = writes.is_ours(&crate::fs::StdFs, &b);
        assert!(writes.entries.is_empty(), "pruned");
        assert!(
            writes.written_since(&b, pruned_at),
            "a pruned record from then on reads as written, for any path"
        );
        assert!(
            !writes.written_since(&b, after),
            "a window after the watermark does not"
        );
    }
}
