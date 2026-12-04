use std::collections::{BTreeSet, HashSet};

use super::assets::doc_assets;
use super::binder::{join, split_name};
use super::format::{FOLDER_FILE, TRASH};
use super::history::{Slot, git_err};
use super::naming::unique_name;
use super::{Disk, Inner, Project, Shared};
use crate::core::model::{CheckpointReason, TrashDeleted, VersionKind};
use crate::core::{Error, Result, log};

pub const KEPT_DIR: &str = ".kalem/kept";

impl Inner {
    pub(super) fn node_trash(&mut self, id: &str) -> Result<()> {
        if id == self.store.manuscript {
            return Err(Error::Invalid(
                "the manuscript root cannot be trashed".into(),
            ));
        }
        let node = self.store.get(id)?;
        if node.in_trash {
            return Err(Error::Invalid(format!("{id} is already in the trash")));
        }
        if node.kind() == crate::core::model::NodeKind::Folder
            && crate::core::codex::is_codex_path(&node.path)
        {
            return Err(Error::Invalid("Codex folders cannot be trashed".into()));
        }
        if super::research::is_research_node(node) {
            return Err(Error::Invalid(
                "research notes aren't trashed: use research_remove".into(),
            ));
        }
        let parent = node
            .parent
            .clone()
            .expect("live non-root nodes have a parent");
        let (stem, ext) = split_name(node);
        let stem = stem.to_string();
        let from = node.path.clone();
        if self.disk.stat(TRASH)?.is_none() {
            self.disk.mkdir(TRASH)?;
        }
        let to = join(TRASH, &unique_name(&stem, ext, &self.disk.names(TRASH)?));
        let order: Vec<String> = self
            .store
            .get(&parent)?
            .children
            .iter()
            .filter(|c| *c != id)
            .cloned()
            .collect();

        self.disk.rename(&from, &to)?;
        #[cfg(feature = "sync")]
        Self::remember_titles(&mut self.titles_memo, self.store.titles_at_or_below(&from));
        let rollback = |inner: &mut Self| {
            let _ = inner.disk.rename(&to, &from);
            inner.rescan();
        };
        if let Err(e) = self.edit_front_moved(id, &to, |f| f.trashed_from = Some(parent.clone())) {
            rollback(self);
            return Err(e);
        }
        if let Err(e) = self.write_order(&parent, &order) {
            let _ = self.edit_front_moved(id, &to, |f| f.trashed_from = None);
            rollback(self);
            return Err(e);
        }
        self.store.relocate(id, &to, true);
        self.store.reparent(id, None);
        self.store.set_children(&parent, &order);
        self.store.get_mut(id)?.front_mut().trashed_from = Some(parent.clone());
        self.rescan();
        Ok(())
    }

    pub(super) fn node_restore(&mut self, id: &str) -> Result<()> {
        if !self.store.trash.iter().any(|t| t == id) {
            self.store.get(id)?;
            return Err(Error::Invalid(format!(
                "{id} is not a top-level trash item"
            )));
        }
        let from = self.store.get(id)?.front().trashed_from.clone();
        if let Some(k @ crate::core::codex::kinds::KindRef::Custom(_)) = from
            .as_deref()
            .filter(|p| self.live_folder(p).is_err())
            .and_then(crate::core::codex::kinds::KindRef::of_folder_id)
        {
            self.disk.mkdir(&k.folder())?;
            self.rescan();
        }
        let node = self.store.get(id)?;
        let back_to = node
            .front()
            .trashed_from
            .clone()
            .filter(|p| self.live_folder(p).is_ok())
            .unwrap_or_else(|| self.store.manuscript.clone());
        let target_path = self.store.get(&back_to)?.path.clone();
        if self.disk.stat(&target_path)?.is_none() {
            self.disk.mkdir(&target_path)?;
        }
        let node = self.store.get(id)?;
        let target = self.store.get(&back_to)?;
        let (stem, ext) = split_name(node);
        let to = join(
            &target.path,
            &unique_name(stem, ext, &self.disk.names(&target.path)?),
        );
        let mut order = target.children.clone();
        order.push(id.to_string());
        let from = node.path.clone();

        self.disk.rename(&from, &to)?;
        self.store.relocate(id, &to, false);
        self.store.reparent(id, Some(&back_to));
        self.store.set_children(&back_to, &order);
        self.store.get_mut(id)?.front_mut().trashed_from = None;
        self.edit_front_moved(id, &to, |f| f.trashed_from = None)?;
        self.write_order(&back_to, &order)?;
        self.rescan();
        Ok(())
    }
}

impl Inner {
    fn trash_top(&self, id: &str) -> Result<()> {
        let node = self.store.get(id)?;
        if id == self.store.manuscript || !node.in_trash {
            return Err(Error::Invalid(format!("{id} is not in the trash")));
        }
        if !self.store.trash.iter().any(|t| t == id) {
            return Err(Error::Invalid(format!(
                "{id} is inside a trashed folder: delete the folder"
            )));
        }
        Ok(())
    }

    fn subtree(&self, id: &str, out: &mut Vec<String>) {
        out.push(id.to_string());
        if let Ok(n) = self.store.get(id) {
            for c in n.children.clone() {
                self.subtree(&c, out);
            }
        }
    }

    fn remove_tree(&mut self, rel: &str, keep: &mut Keep) -> Result<()> {
        assert!(
            rel.starts_with(&format!("{TRASH}/")) && !rel.split('/').any(|s| s == ".."),
            "trash delete outside trash/: {rel}"
        );
        if self.disk.is_link(rel)? {
            return self.disk.remove_link(rel);
        }
        match self.disk.stat(rel)? {
            None => Ok(()),
            Some(e) if !e.is_dir => {
                if keep.holds(rel) {
                    self.disk.remove_file(rel)
                } else {
                    self.keep_file(rel, keep)
                }
            }
            Some(_) => {
                let mut entries = self.disk.list(rel)?;
                entries.sort_by_key(|e| e.name == FOLDER_FILE);
                for e in entries {
                    self.remove_tree(&format!("{rel}/{}", e.name), keep)?;
                }
                self.disk.remove_dir(rel)
            }
        }
    }

    fn keep_file(&mut self, rel: &str, keep: &mut Keep) -> Result<()> {
        let below = rel.strip_prefix(&format!("{TRASH}/")).unwrap_or(rel);
        let to = keep_as(&mut self.disk, rel, &keep.dir, below)?;
        log(&format!(
            "{} isn't in History: kept as {}",
            self.disk.shown(rel),
            self.disk.shown(&to)
        ));
        keep.moved.push(to);
        Ok(())
    }
}

pub(super) fn keep_as(disk: &mut Disk, rel: &str, dir: &str, below: &str) -> Result<String> {
    let (dir, name) = match below.rsplit_once('/') {
        Some((d, n)) => (format!("{dir}/{d}"), n),
        None => (dir.to_string(), below),
    };
    disk.mkdir_durable(&dir)?;
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let to = join(&dir, &unique_name(stem, ext, &disk.names(&dir)?));
    disk.rename(rel, &to)?;
    Ok(to)
}

pub(super) enum Held {
    All,
    These(HashSet<String>),
    #[cfg(feature = "sync")]
    Nothing,
}

pub(super) struct Keep {
    held: Held,
    dir: String,
    moved: Vec<String>,
}

impl Keep {
    pub(super) fn new(held: Held, dir: String) -> Self {
        Keep {
            held,
            dir,
            moved: Vec::new(),
        }
    }

    #[cfg(feature = "sync")]
    pub(super) fn dir(&self) -> &str {
        &self.dir
    }

    pub(super) fn holds(&self, rel: &str) -> bool {
        match &self.held {
            Held::All => true,
            Held::These(held) => held.contains(rel),
            #[cfg(feature = "sync")]
            Held::Nothing => false,
        }
    }
}

impl Shared {
    pub fn trash_delete(&self, id: &str) -> Result<TrashDeleted> {
        let out = self.trash_remove(Some(id));
        self.emit_codex();
        out
    }

    pub fn trash_empty(&self) -> Result<TrashDeleted> {
        let out = self.trash_remove(None);
        self.emit_codex();
        out
    }

    fn trash_remove(&self, only: Option<&str>) -> Result<TrashDeleted> {
        let mut slot = self.store();
        let tops = {
            let g = self.inner();
            match only {
                Some(id) => {
                    g.trash_top(id)?;
                    vec![id.to_string()]
                }
                None => g.store.trash.clone(),
            }
        };
        if tops.is_empty() {
            return Ok(TrashDeleted {
                removed: Vec::new(),
                checkpoint: None,
                unused_assets: Vec::new(),
                kept: Vec::new(),
                tree: self.inner().store.tree(),
            });
        }
        let checkpoint = match &*slot {
            Slot::Off(_) => None,
            Slot::On(_) => {
                self.inner().flush_past_rows();
                self.commit_locked(
                    &mut slot,
                    VersionKind::Checkpoint,
                    Some(CheckpointReason::BeforeDelete),
                    None,
                    true,
                )?
            }
        };
        let held = match &*slot {
            Slot::On(store) if checkpoint.is_some() => {
                let head = store.head().expect("the checkpoint was just made");
                let tree = store.tree_of(head).map_err(git_err)?;
                let files = store.files_at(tree).map_err(git_err)?;
                Some(
                    files
                        .into_iter()
                        .map(|(p, _)| p)
                        .filter(|p| p.starts_with(&format!("{TRASH}/")))
                        .collect::<HashSet<String>>(),
                )
            }
            _ => None,
        };
        let held = match held {
            None => Held::All,
            Some(held) => Held::These(held),
        };
        let mut keep = Keep::new(
            held,
            format!("{KEPT_DIR}/{}", self.now().format("%Y-%m-%d %H.%M.%S")),
        );
        let mut g = self.inner();
        let tops: Vec<String> = tops
            .into_iter()
            .filter(|t| g.store.trash.contains(t))
            .collect();
        let mut removed = Vec::new();
        let mut used = BTreeSet::new();
        for t in &tops {
            let start = removed.len();
            g.subtree(t, &mut removed);
            for id in &removed[start..] {
                if let Ok(n) = g.store.get(id)
                    && let Ok(d) = n.doc()
                {
                    used.extend(doc_assets(&n.path, &d.body));
                    if let Some(p) =
                        crate::core::codex::read_portrait(d.front.extra.get("portrait"))
                    {
                        used.insert(p);
                    }
                }
            }
        }
        let paths: Vec<String> = tops
            .iter()
            .filter_map(|t| g.store.get(t).ok().map(|n| n.path.clone()))
            .collect();
        for path in &paths {
            if let Err(e) = g.remove_tree(path, &mut keep) {
                log(&format!(
                    "trash delete stopped at {}: {}",
                    g.disk.shown(path),
                    g.disk.shown_err(&e)
                ));
                g.rescan();
                return Err(e);
            }
        }
        g.rescan();
        let refs = g.asset_refs();
        let unused_assets = used
            .into_iter()
            .filter(|a| refs.get(a).copied().unwrap_or(0) == 0)
            .filter(|a| matches!(g.disk.stat(a), Ok(Some(_))))
            .collect();
        let tree = g.store.tree();
        Ok(TrashDeleted {
            removed,
            checkpoint,
            unused_assets,
            kept: keep.moved,
            tree,
        })
    }
}

impl Project {
    pub fn trash_delete(&mut self, id: &str) -> Result<TrashDeleted> {
        self.shared.trash_delete(id)
    }

    pub fn trash_empty(&mut self) -> Result<TrashDeleted> {
        self.shared.trash_empty()
    }
}
