use super::codex::is_codex_node;
use super::format::{COMPILE_KEY, FOLDER_FILE, FolderFile, Front, TYPE_KEY};
use super::naming::{stem_for_title, unique_name};
use super::research::is_research_node;
use super::{Inner, clean_title, frontmatter, ids};
use crate::model::{MetaPatch, NodeKind};
use crate::store::{DocEntry, Node, NodeData};
use crate::{Error, Result};

pub(super) fn split_name(node: &Node) -> (&str, &'static str) {
    let name = node.name();
    match node.kind() {
        NodeKind::Doc => (name.strip_suffix(".md").unwrap_or(name), ".md"),
        NodeKind::Folder => (name, ""),
    }
}

pub(super) fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

impl Inner {
    pub(super) fn live_folder(&self, id: &str) -> Result<&Node> {
        let node = self.store.get(id)?;
        if node.kind() != NodeKind::Folder {
            return Err(Error::Invalid(format!("{id} is not a folder")));
        }
        if node.in_trash {
            return Err(Error::Invalid(format!("{id} is in the trash")));
        }
        Ok(node)
    }

    pub(super) fn node_create(
        &mut self,
        parent: &str,
        kind: NodeKind,
        title: &str,
        index: Option<u32>,
        template: Option<&str>,
        meta: Option<&MetaPatch>,
    ) -> Result<String> {
        self.scene_undo = None;
        let title = clean_title(title)?;
        let mut normalized_meta = meta.cloned();
        if let Some(m) = normalized_meta.as_mut() {
            super::plot::check_patch(m)?;
            super::format::normalize_author_notes_patch(kind == NodeKind::Folder, m)?;
        }
        let meta = normalized_meta.as_ref();
        let parent_node = self.live_folder(parent)?;
        if is_codex_node(parent_node) {
            return Err(Error::Invalid(
                "Codex entries are made with codex_create".into(),
            ));
        }
        if is_research_node(parent_node) {
            return Err(Error::Invalid(
                "research notes are made with research_note_create".into(),
            ));
        }
        if template.is_some() && kind == NodeKind::Folder {
            return Err(Error::Invalid("templates make docs, not folders".into()));
        }
        let dir = parent_node.path.clone();
        let mut order = parent_node.children.clone();
        let id = ids::new_id(|s| self.store.nodes.contains_key(s));
        let inherited_comic =
            kind == NodeKind::Doc && self.store.inherited_type_of(parent) == Some("comic");
        let effective_meta: Option<MetaPatch> = if kind == NodeKind::Doc {
            let mut m = meta.cloned().unwrap_or_default();
            let own_comic = m
                .doc_type
                .as_ref()
                .and_then(|o| o.as_deref())
                .map(str::trim)
                == Some("comic");
            if m.doc_type.is_none() && inherited_comic {
                m.doc_type = Some(Some("comic".into()));
            }
            if (own_comic
                || (inherited_comic
                    && m.doc_type.as_ref().and_then(|o| o.as_deref()) == Some("comic")))
                && m.compile.is_none()
            {
                m.compile = Some(Some(false));
            }
            Some(m)
        } else {
            meta.cloned()
        };
        let mut front = Front {
            id: Some(id.clone()),
            title: Some(title.clone()),
            ..Default::default()
        };
        if let Some(m) = effective_meta.as_ref() {
            front.apply(m);
        }
        if kind == NodeKind::Doc
            && front.extra.get(TYPE_KEY).and_then(|v| v.as_str()) == Some("comic")
            && meta.and_then(|m| m.compile).is_none()
        {
            front
                .extra
                .insert(COMPILE_KEY.into(), serde_json::Value::Bool(false));
        }
        let siblings = self.disk.names(&dir)?;
        let stem = stem_for_title(&title);
        let (path, data) = match kind {
            NodeKind::Doc => {
                let file = match template {
                    Some(t) => self.scene_from_template(t, &id, &title, effective_meta.as_ref())?,
                    None => {
                        let mut bytes = front.to_block();
                        if front.extra.get(TYPE_KEY).and_then(|v| v.as_str()) == Some("comic") {
                            bytes.extend_from_slice(b"## Page\n\n### Panel\n\n");
                        }
                        bytes
                    }
                };
                let path = join(&dir, &unique_name(&stem, ".md", &siblings));
                let (s, front) = frontmatter::parse(&file)
                    .map_err(|m| Error::Invalid(format!("the template doesn't parse: {m}")))?;
                let entry = DocEntry::new(
                    s.prefix.to_vec(),
                    front,
                    String::from_utf8_lossy(s.body).into_owned(),
                );
                self.disk.write(&path, &file)?;
                (path, NodeData::Doc(entry))
            }
            NodeKind::Folder => {
                let path = join(&dir, &unique_name(&stem, "", &siblings));
                self.disk.mkdir(&path)?;
                let file = FolderFile {
                    front,
                    order: Vec::new(),
                };
                let raw = file.to_bytes();
                self.disk.write(&format!("{path}/{FOLDER_FILE}"), &raw)?;
                let synthetic = false;
                (
                    path,
                    NodeData::Folder {
                        file,
                        raw,
                        synthetic,
                    },
                )
            }
        };
        let at = index.map_or(order.len(), |i| (i as usize).min(order.len()));
        order.insert(at, id.clone());
        self.write_order(parent, &order)?;
        let node = Node {
            id: id.clone(),
            path,
            parent: Some(parent.to_string()),
            in_trash: false,
            children: Vec::new(),
            data,
        };
        self.store.nodes.insert(id.clone(), node);
        self.store.set_children(parent, &order);
        self.rescan();
        Ok(id)
    }

    pub(super) fn node_move(&mut self, id: &str, parent: &str, index: u32) -> Result<()> {
        let node = self.store.get(id)?;
        if id == self.store.manuscript {
            return Err(Error::Invalid("the manuscript root cannot move".into()));
        }
        if is_codex_node(node) || is_codex_node(self.store.get(parent)?) {
            return Err(Error::Invalid(
                "Codex entries move with codex_set (kind)".into(),
            ));
        }
        if is_research_node(node) || is_research_node(self.store.get(parent)?) {
            return Err(Error::Invalid(
                "research notes stay in research/ (research_remove)".into(),
            ));
        }
        if node.in_trash {
            return Err(Error::Invalid(format!("{id} is in the trash; restore it")));
        }
        let old_parent = node
            .parent
            .clone()
            .expect("live non-root nodes have a parent");
        let target = self.live_folder(parent)?;
        if self.store.is_within(parent, id) {
            return Err(Error::Invalid("cannot move a folder into itself".into()));
        }
        let mut target_order: Vec<String> = target
            .children
            .iter()
            .filter(|c| *c != id)
            .cloned()
            .collect();
        let at = (index as usize).min(target_order.len());
        target_order.insert(at, id.to_string());

        if old_parent == parent {
            if target_order != target.children {
                self.write_order(parent, &target_order)?;
            }
            self.store.set_children(parent, &target_order);
        } else {
            let (stem, ext) = split_name(node);
            let name = unique_name(stem, ext, &self.disk.names(&target.path)?);
            let (from, to) = (node.path.clone(), join(&target.path, &name));
            let old_order: Vec<String> = self
                .store
                .get(&old_parent)?
                .children
                .iter()
                .filter(|c| *c != id)
                .cloned()
                .collect();
            self.disk.rename(&from, &to)?;
            self.store.relocate(id, &to, false);
            self.store.reparent(id, Some(parent));
            self.store.set_children(&old_parent, &old_order);
            self.store.set_children(parent, &target_order);
            if let Err(err) = self
                .write_order(&old_parent, &old_order)
                .and_then(|()| self.write_order(parent, &target_order))
            {
                let _ = self.rescan();
                return Err(err);
            }
        }
        self.rescan();
        Ok(())
    }

    pub(super) fn node_rename_file(&mut self, id: &str) -> Result<()> {
        if id == self.store.manuscript {
            return Err(Error::Invalid(
                "the manuscript folder keeps its name".into(),
            ));
        }
        let node = self.store.get(id)?;
        if node.kind() == NodeKind::Folder
            && (crate::codex::is_codex_path(&node.path) || is_research_node(node))
        {
            return Err(Error::Invalid(
                "Codex and research folders keep their names".into(),
            ));
        }
        let (_, ext) = split_name(node);
        let name = node.name().to_string();
        let dir = node
            .path
            .rsplit_once('/')
            .map_or(String::new(), |(d, _)| d.to_string());
        let stem = stem_for_title(&node.title());
        if name == format!("{stem}{ext}") {
            return Ok(());
        }
        let siblings: Vec<String> = self
            .disk
            .names(&dir)?
            .into_iter()
            .filter(|n| *n != name)
            .collect();
        let new_name = unique_name(&stem, ext, &siblings);
        if new_name != name {
            let (from, to, in_trash) = (node.path.clone(), join(&dir, &new_name), node.in_trash);
            self.disk.rename(&from, &to)?;
            self.store.relocate(id, &to, in_trash);
            self.rescan();
        }
        Ok(())
    }
}

#[cfg(test)]
mod move_reconcile_tests {
    use std::io;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    use crate::fs::{Entry, ProjectFs, StdFs, WatchFn, WatchGuard};
    use crate::model::NodeKind;
    use crate::project::Project;
    use crate::project::format::FOLDER_FILE;

    struct OrderFaultFs {
        inner: StdFs,
        order_writes: AtomicUsize,
        fail_on_write: usize,
        fail_list: AtomicBool,
    }

    impl OrderFaultFs {
        fn new(fail_on_write: usize, fail_list_after_fault: bool) -> Self {
            Self {
                inner: StdFs,
                order_writes: AtomicUsize::new(0),
                fail_on_write,
                fail_list: AtomicBool::new(fail_list_after_fault),
            }
        }

        fn tripped(&self) -> bool {
            self.order_writes.load(Ordering::SeqCst) >= self.fail_on_write
        }
    }

    impl ProjectFs for OrderFaultFs {
        fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
            self.inner.read(path)
        }
        fn write_synced(&self, path: &Path, data: &[u8]) -> io::Result<()> {
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.contains(FOLDER_FILE))
            {
                let n = self.order_writes.fetch_add(1, Ordering::SeqCst) + 1;
                if n == self.fail_on_write {
                    return Err(io::Error::other("injected folder order write failure"));
                }
            }
            self.inner.write_synced(path, data)
        }
        fn rename_once(&self, from: &Path, to: &Path) -> io::Result<()> {
            self.inner.rename_once(from, to)
        }
        fn sync_dir(&self, dir: &Path) -> io::Result<()> {
            self.inner.sync_dir(dir)
        }
        fn create_dir_all(&self, path: &Path) -> io::Result<()> {
            self.inner.create_dir_all(path)
        }
        fn append(&self, path: &Path, data: &[u8]) -> io::Result<()> {
            self.inner.append(path, data)
        }
        fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
            if self.fail_list.load(Ordering::SeqCst) && self.tripped() {
                return Err(io::Error::other("injected rescan list failure"));
            }
            self.inner.list(dir)
        }
        fn remove_file(&self, path: &Path) -> io::Result<()> {
            self.inner.remove_file(path)
        }
        fn remove_dir(&self, path: &Path) -> io::Result<()> {
            self.inner.remove_dir(path)
        }
        fn stat(&self, path: &Path) -> io::Result<Option<Entry>> {
            self.inner.stat(path)
        }
        fn is_link(&self, path: &Path) -> io::Result<bool> {
            self.inner.is_link(path)
        }
        fn remove_link(&self, path: &Path) -> io::Result<()> {
            self.inner.remove_link(path)
        }
        fn watch(&self, root: &Path, on_change: WatchFn) -> io::Result<WatchGuard> {
            self.inner.watch(root, on_change)
        }
        fn retry_delays(&self) -> &[Duration] {
            &[]
        }
    }

    fn setup_two_folders(
        root: &Path,
        fail_on_write: usize,
        fail_rescan: bool,
    ) -> (Project, String, String, String) {
        let mut p = Project::create(root, "Book").unwrap();
        let ms = p.binder_tree().unwrap().manuscript.id;
        let f1 = p
            .node_create(&ms, NodeKind::Folder, "Ch 1", None, None)
            .unwrap()
            .id;
        let f2 = p
            .node_create(&ms, NodeKind::Folder, "Ch 2", None, None)
            .unwrap()
            .id;
        let s1 = p
            .node_create(&f1, NodeKind::Doc, "Scene 1", None, None)
            .unwrap()
            .id;
        p.close().unwrap();
        let fs: Arc<dyn ProjectFs> = Arc::new(OrderFaultFs::new(fail_on_write, fail_rescan));
        let opened = Project::open_with(fs, root).unwrap();
        (opened, f1, f2, s1)
    }

    fn child_ids(project: &Project, folder_id: &str) -> Vec<String> {
        let tree = project.binder_tree().unwrap();
        tree.manuscript
            .children
            .iter()
            .find(|n| n.id == folder_id)
            .map(|f| f.children.iter().map(|c| c.id.clone()).collect())
            .unwrap_or_default()
    }

    #[test]
    fn cross_parent_move_keeps_scene_in_dest_when_first_order_write_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut p, f1, f2, s1) = setup_two_folders(&tmp.path().join("b1"), 1, false);
        assert!(p.node_move(&s1, &f2, 0).is_err());
        assert!(child_ids(&p, &f1).is_empty());
        assert_eq!(child_ids(&p, &f2), vec![s1]);
    }

    #[test]
    fn cross_parent_move_keeps_scene_in_dest_when_second_order_write_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut p, f1, f2, s1) = setup_two_folders(&tmp.path().join("b2"), 2, false);
        assert!(p.node_move(&s1, &f2, 0).is_err());
        assert!(child_ids(&p, &f1).is_empty());
        assert_eq!(child_ids(&p, &f2), vec![s1]);
    }

    #[test]
    fn cross_parent_move_keeps_scene_in_dest_when_order_write_and_rescan_fail() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut p, f1, f2, s1) = setup_two_folders(&tmp.path().join("b3"), 1, true);
        assert!(p.node_move(&s1, &f2, 0).is_err());
        assert!(child_ids(&p, &f1).is_empty());
        assert_eq!(child_ids(&p, &f2), vec![s1]);
    }
}
