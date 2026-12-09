use super::codex::is_codex_node;
use super::format::{COMPILE_KEY, FOLDER_FILE, FolderFile, Front, TYPE_KEY};
use super::naming::{stem_for_title, unique_name};
use super::research::is_research_node;
use super::{Inner, clean_title, frontmatter, ids};
use crate::core::model::{MetaPatch, NodeKind};
use crate::core::store::{DocEntry, Node, NodeData};
use crate::core::{Error, Result};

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
        let title = clean_title(title)?;
        if let Some(m) = meta {
            super::plot::check_patch(m)?;
        }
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
                    None => front.to_block(),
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
            self.write_order(&old_parent, &old_order)?;
            self.write_order(parent, &target_order)?;
        }
        self.store.set_children(parent, &target_order);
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
            && (crate::core::codex::is_codex_path(&node.path) || is_research_node(node))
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
