use std::collections::{HashMap, HashSet};

use unicode_normalization::UnicodeNormalization;

use crate::counts;
use crate::model::{BinderNode, BinderTree, Counts, DocMeta, NodeKind};
use crate::project::format::{FolderFile, Front};
use crate::{Error, Result};

pub fn hash(body: &[u8]) -> String {
    blake3::hash(body).to_hex().to_string()
}

#[derive(Debug, Clone, PartialEq)]
pub struct DocEntry {
    pub prefix: Vec<u8>,
    pub front: Front,
    pub body: String,
    pub hash: String,
    pub counts: Counts,
}

impl DocEntry {
    pub fn new(prefix: Vec<u8>, front: Front, body: String) -> Self {
        DocEntry {
            prefix,
            front,
            hash: hash(body.as_bytes()),
            counts: counts::count(&body),
            body,
        }
    }

    pub fn file_bytes(&self) -> Vec<u8> {
        [self.prefix.as_slice(), self.body.as_bytes()].concat()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum NodeData {
    Folder {
        file: FolderFile,
        raw: Vec<u8>,
        synthetic: bool,
    },
    Doc(DocEntry),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: String,
    pub path: String,
    pub parent: Option<String>,
    pub in_trash: bool,
    pub children: Vec<String>,
    pub data: NodeData,
}

#[cfg(feature = "sync")]
#[derive(Clone)]
pub struct TitleMemo {
    pub path: String,
    pub title: String,
    pub folder: bool,
    pub scene: bool,
}

#[cfg(feature = "sync")]
impl From<&Node> for TitleMemo {
    fn from(node: &Node) -> Self {
        let folder = node.kind() == NodeKind::Folder;
        let scene = !folder
            && (node.path.starts_with("manuscript/")
                || (node.in_trash
                    && node.front().trashed_from.as_deref().is_none_or(|parent| {
                        crate::codex::kinds::KindRef::of_folder_id(parent).is_none()
                    })));
        Self {
            path: node.path.clone(),
            title: node.title(),
            folder,
            scene,
        }
    }
}

impl Node {
    pub fn kind(&self) -> NodeKind {
        match self.data {
            NodeData::Folder { .. } => NodeKind::Folder,
            NodeData::Doc(_) => NodeKind::Doc,
        }
    }

    pub fn front(&self) -> &Front {
        match &self.data {
            NodeData::Folder { file, .. } => &file.front,
            NodeData::Doc(d) => &d.front,
        }
    }

    pub fn front_mut(&mut self) -> &mut Front {
        match &mut self.data {
            NodeData::Folder { file, .. } => &mut file.front,
            NodeData::Doc(d) => &mut d.front,
        }
    }

    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn title(&self) -> String {
        let name = self.name();
        let stem = name
            .strip_suffix(".md")
            .or_else(|| name.strip_suffix(".markdown"))
            .unwrap_or(name);
        self.front().title_or(stem)
    }

    pub fn meta(&self) -> DocMeta {
        let mut meta = self.front().to_meta(&self.title());
        meta.id = self.id.clone();
        meta
    }

    pub fn doc(&self) -> Result<&DocEntry> {
        match &self.data {
            NodeData::Doc(d) => Ok(d),
            NodeData::Folder { .. } => Err(Error::Invalid(format!("{} is a folder", self.id))),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocStore {
    pub nodes: HashMap<String, Node>,
    pub manuscript: String,
    pub trash: Vec<String>,
}

impl DocStore {
    pub fn get(&self, id: &str) -> Result<&Node> {
        self.nodes
            .get(id)
            .ok_or_else(|| Error::NotFound(id.to_string()))
    }

    pub fn get_mut(&mut self, id: &str) -> Result<&mut Node> {
        self.nodes
            .get_mut(id)
            .ok_or_else(|| Error::NotFound(id.to_string()))
    }

    pub fn id_by_path(&self, path: &str) -> Option<&str> {
        self.nodes
            .values()
            .find(|n| n.path == path)
            .map(|n| n.id.as_str())
    }

    pub fn is_within(&self, id: &str, ancestor: &str) -> bool {
        let mut cur = Some(id);
        while let Some(c) = cur {
            if c == ancestor {
                return true;
            }
            cur = self.nodes.get(c).and_then(|n| n.parent.as_deref());
        }
        false
    }

    pub fn relocate(&mut self, id: &str, path: &str, in_trash: bool) {
        let Some(old) = self.nodes.get(id).map(|n| n.path.clone()) else {
            return;
        };
        let below = format!("{old}/");
        for n in self.nodes.values_mut() {
            if n.path == old {
                n.path = path.to_string();
            } else if let Some(rest) = n.path.strip_prefix(&below) {
                n.path = format!("{path}/{rest}");
            } else {
                continue;
            }
            n.in_trash = in_trash;
        }
    }

    #[cfg(feature = "sync")]
    pub fn titles_at_or_below(&self, path: &str) -> Vec<TitleMemo> {
        let below = format!("{path}/");
        self.nodes
            .values()
            .filter(|n| n.path == path || n.path.starts_with(&below))
            .map(TitleMemo::from)
            .collect()
    }

    pub fn drop_path(&mut self, path: &str) -> Vec<String> {
        let below = format!("{path}/");
        let gone: HashSet<String> = self
            .nodes
            .values()
            .filter(|n| n.path == path || n.path.starts_with(&below))
            .map(|n| n.id.clone())
            .collect();
        if gone.is_empty() {
            return Vec::new();
        }
        let docs: Vec<String> = gone
            .iter()
            .filter(|id| matches!(self.nodes.get(*id).map(|n| &n.data), Some(NodeData::Doc(_))))
            .cloned()
            .collect();
        for id in &gone {
            self.nodes.remove(id);
        }
        for n in self.nodes.values_mut() {
            n.children.retain(|c| !gone.contains(c));
        }
        self.trash.retain(|t| !gone.contains(t));
        docs
    }

    pub fn reparent(&mut self, id: &str, parent: Option<&str>) {
        let old = self.nodes.get(id).and_then(|n| n.parent.clone());
        if let Some(p) = old.and_then(|p| self.nodes.get_mut(&p)) {
            p.children.retain(|c| c != id);
        }
        self.trash.retain(|t| t != id);
        if let Some(n) = self.nodes.get_mut(id) {
            n.parent = parent.map(str::to_string);
        }
        if parent.is_none() {
            self.trash.push(id.to_string());
        }
    }

    pub fn set_children(&mut self, folder: &str, order: &[String]) {
        let order: Vec<String> = order
            .iter()
            .filter(|c| self.nodes.contains_key(*c))
            .cloned()
            .collect();
        if let Some(n) = self.nodes.get_mut(folder) {
            n.children = order;
        }
    }

    pub fn inherited_type_of(&self, id: &str) -> Option<&str> {
        let mut chain = Vec::new();
        let mut cur = Some(id);
        while let Some(c) = cur {
            let node = self.nodes.get(c)?;
            chain.push(node);
            cur = node.parent.as_deref();
        }
        let mut inherited: Option<&str> = None;
        for node in chain.into_iter().rev() {
            if node.kind() == NodeKind::Folder {
                inherited = text_key(node.front(), "default_type").or(inherited);
            }
        }
        inherited
    }

    pub fn meta_of(&self, id: &str) -> Result<DocMeta> {
        let n = self.get(id)?;
        let mut meta = n.meta();
        if n.kind() == NodeKind::Doc {
            let own = text_key(n.front(), "type");
            let inherited = n.parent.as_deref().and_then(|p| self.inherited_type_of(p));
            meta.doc_type = own.or(inherited).map(str::to_string);
        } else {
            meta.doc_type = None;
            meta.comic = None;
            meta.author_note_before = None;
            meta.author_note_after = None;
        }
        Ok(meta)
    }

    pub fn tree(&self) -> BinderTree {
        BinderTree {
            manuscript: self.view(&self.manuscript, None),
            trash: self.trash.iter().map(|id| self.view(id, None)).collect(),
        }
    }

    pub fn manuscript_counts(&self) -> Counts {
        self.counts_of(&self.manuscript)
    }

    pub fn counts_of(&self, id: &str) -> Counts {
        let Some(n) = self.nodes.get(id) else {
            return Counts::default();
        };
        match &n.data {
            NodeData::Doc(d) => d.counts,
            NodeData::Folder { .. } => n
                .children
                .iter()
                .map(|c| self.counts_of(c))
                .fold(Counts::default(), add),
        }
    }

    fn view(&self, id: &str, inherited: Option<&str>) -> BinderNode {
        let n = &self.nodes[id];
        let front = n.front();
        let own_type = text_key(front, "type");
        let (doc_type, below) = match n.kind() {
            NodeKind::Doc => (own_type.or(inherited).map(str::to_string), inherited),
            NodeKind::Folder => (None, text_key(front, "default_type").or(inherited)),
        };
        let children: Vec<BinderNode> = n.children.iter().map(|c| self.view(c, below)).collect();
        let counts = match &n.data {
            NodeData::Doc(d) => d.counts,
            NodeData::Folder { .. } => children
                .iter()
                .map(|c| c.counts)
                .fold(Counts::default(), add),
        };
        let comic = match n.kind() {
            NodeKind::Doc => front.comic_meta(),
            NodeKind::Folder => None,
        };
        let (author_note_before, author_note_after) = match n.kind() {
            NodeKind::Doc => (front.author_note_before(), front.author_note_after()),
            NodeKind::Folder => (None, None),
        };
        BinderNode {
            id: n.id.clone(),
            kind: n.kind(),
            title: n.title(),
            path: n.path.nfc().collect(),
            label: front.label.clone(),
            status: front.status.clone(),
            trashed_from: front.trashed_from.clone(),
            counts,
            synopsis: front.synopsis.clone(),
            keywords: front.keywords.clone(),
            meta: front.meta.clone(),
            doc_type,
            compile: front.extra.get("compile").and_then(|v| v.as_bool()) != Some(false),
            comic,
            author_note_before,
            author_note_after,
            children,
        }
    }
}

fn text_key<'a>(front: &'a Front, key: &str) -> Option<&'a str> {
    front
        .extra
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn add(a: Counts, b: Counts) -> Counts {
    Counts {
        words: a.words + b.words,
        chars: a.chars + b.chars,
    }
}
