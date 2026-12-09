use std::collections::{HashMap, HashSet};

use crate::core::Result;
use crate::core::fs::ProjectFs;
use crate::core::model::{BinderNode, CodexKind, NodeKind};
use crate::core::project::{Project, frontmatter};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub id: String,
    pub title: String,
    pub body: String,
    pub synopsis: Option<String>,
    pub mentions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub kind: CodexKind,
    pub custom_kind: Option<String>,
    pub title: String,
    pub aliases: Vec<String>,
    pub disabled: Vec<String>,
    pub summary: Option<String>,
    pub body: String,
    pub fields: Vec<(String, String)>,
    pub link: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Child {
    Scene(String),
    Folder(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Folder {
    pub id: String,
    pub title: String,
    pub synopsis: Option<String>,
    pub children: Vec<Child>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Book {
    pub project_id: String,
    pub title: String,
    pub logline: Option<String>,
    pub synopsis: Option<String>,
    pub scenes: Vec<Scene>,
    pub entries: Vec<Entry>,
    pub folders: Vec<Folder>,
    pub known_ids: HashSet<String>,
    pub complete: bool,
}

impl Book {
    pub fn has_lore(&self) -> bool {
        self.entries.iter().any(|e| e.kind == CodexKind::Lore)
    }

    pub fn scene(&self, id: &str) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }

    pub fn folder(&self, id: &str) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }

    pub fn scenes_under(&self, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        self.collect_scenes(id, &mut out, 0);
        out
    }

    fn collect_scenes(&self, id: &str, out: &mut Vec<String>, depth: usize) {
        let Some(f) = self.folder(id) else { return };
        if depth > 64 {
            return;
        }
        for c in &f.children {
            match c {
                Child::Scene(s) if self.scene(s).is_some() => out.push(s.clone()),
                Child::Scene(_) => {}
                Child::Folder(sub) => self.collect_scenes(sub, out, depth + 1),
            }
        }
    }
}

pub fn field_text(v: &serde_json::Value) -> Option<String> {
    use serde_json::Value;
    let t = match v {
        Value::Null => return None,
        Value::String(s) => s.trim().to_string(),
        Value::Array(a) => a
            .iter()
            .filter_map(field_text)
            .collect::<Vec<_>>()
            .join("; "),
        other => other.to_string(),
    };
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    (!t.is_empty()).then_some(t)
}

pub fn fields_of(
    meta: &std::collections::BTreeMap<String, serde_json::Value>,
) -> Vec<(String, String)> {
    meta.iter()
        .filter_map(|(k, v)| field_text(v).map(|t| (k.clone(), t)))
        .collect()
}

fn folders_of(node: &BinderNode, out: &mut Vec<Folder>) {
    if node.kind != NodeKind::Folder {
        return;
    }
    out.push(Folder {
        id: node.id.clone(),
        title: node.title.clone(),
        synopsis: node.synopsis.clone(),
        children: node
            .children
            .iter()
            .map(|c| match c.kind {
                NodeKind::Doc => Child::Scene(c.id.clone()),
                NodeKind::Folder => Child::Folder(c.id.clone()),
            })
            .collect(),
    });
    node.children.iter().for_each(|c| folders_of(c, out));
}

fn collect_ids(node: &BinderNode, out: &mut HashSet<String>) {
    out.insert(node.id.clone());
    node.children.iter().for_each(|c| collect_ids(c, out));
}

fn scene_nodes<'a>(node: &'a BinderNode, out: &mut Vec<&'a BinderNode>) {
    match node.kind {
        NodeKind::Doc => out.push(node),
        NodeKind::Folder => node.children.iter().for_each(|c| scene_nodes(c, out)),
    }
}

fn body_of(fs: &dyn ProjectFs, root: &std::path::Path, rel: &str) -> Option<String> {
    let mut path = root.to_path_buf();
    path.extend(rel.split('/').filter(|s| !s.is_empty()));
    let bytes = fs.read(&path).ok()?;
    Some(String::from_utf8_lossy(frontmatter::split_doc(&bytes).body).into_owned())
}

pub fn known_ids(p: &Project) -> Result<Option<HashSet<String>>> {
    let complete = p.view_complete();
    let snap = p.snapshot()?;
    let mut known = HashSet::new();
    collect_ids(&snap.tree.manuscript, &mut known);
    snap.tree
        .trash
        .iter()
        .for_each(|n| collect_ids(n, &mut known));
    known.extend(p.codex_list()?.into_iter().map(|e| e.id));
    Ok((complete && p.view_complete()).then_some(known))
}

pub fn from_project(p: &Project, fs: &dyn ProjectFs) -> Result<Book> {
    let complete = p.view_complete();
    let snap = p.snapshot()?;
    let root = p.root();
    let mut known = HashSet::new();
    collect_ids(&snap.tree.manuscript, &mut known);
    snap.tree
        .trash
        .iter()
        .for_each(|n| collect_ids(n, &mut known));
    let mut nodes = Vec::new();
    scene_nodes(&snap.tree.manuscript, &mut nodes);

    let mut entries = Vec::new();
    let mut mentions: HashMap<String, Vec<String>> = HashMap::new();
    for e in p.codex_list()? {
        known.insert(e.id.clone());
        for m in p.mentions(&e.id)? {
            mentions.entry(m.doc).or_default().push(e.id.clone());
        }
        let body = body_of(fs, &root, &e.path).unwrap_or_default();
        entries.push(Entry {
            aliases: e
                .aliases
                .iter()
                .filter(|a| !a.disabled)
                .map(|a| a.text.clone())
                .collect(),
            disabled: e
                .aliases
                .iter()
                .filter(|a| a.disabled)
                .map(|a| a.text.clone())
                .collect(),
            fields: fields_of(&e.meta),
            link: e.link,
            id: e.id,
            kind: e.kind,
            custom_kind: e.custom_kind,
            title: e.title,
            summary: e.summary,
            body,
        });
    }
    let mut scenes = Vec::with_capacity(nodes.len());
    for n in nodes {
        let Some(raw_body) = body_of(fs, &root, &n.path) else {
            continue;
        };
        let body = if n.doc_type.as_deref() == Some("comic") {
            crate::core::storyboard::strip_for_ai(&raw_body)
        } else {
            raw_body
        };
        let mut m = mentions.remove(&n.id).unwrap_or_default();
        m.sort();
        m.dedup();
        scenes.push(Scene {
            id: n.id.clone(),
            title: n.title.clone(),
            body,
            synopsis: n.synopsis.clone(),
            mentions: m,
        });
    }
    let mut folders = Vec::new();
    folders_of(&snap.tree.manuscript, &mut folders);
    let info = snap.project;
    Ok(Book {
        folders,
        project_id: info.id,
        title: info.title,
        logline: info.logline,
        synopsis: info.synopsis,
        scenes,
        entries,
        known_ids: known,
        complete: complete && p.view_complete(),
    })
}
