use std::collections::HashMap;

use serde::Serialize;

use crate::core::model::{BinderNode, CompileScope, NodeKind};
use crate::core::{Error, Result};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Plan {
    pub items: Vec<PlanItem>,
    pub excluded: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum PlanItem {
    Part {
        title: String,
        chapters: Vec<PlanChapter>,
    },
    Chapter(PlanChapter),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlanChapter {
    pub title: Option<String>,
    pub docs: Vec<String>,
}

impl Plan {
    pub fn docs(&self) -> Vec<&str> {
        let mut out = Vec::new();
        for item in &self.items {
            let chapters = match item {
                PlanItem::Part { chapters, .. } => chapters.as_slice(),
                PlanItem::Chapter(c) => std::slice::from_ref(c),
            };
            for c in chapters {
                out.extend(c.docs.iter().map(String::as_str));
            }
        }
        out
    }
}

pub fn plan(
    manuscript: &BinderNode,
    scope: &CompileScope,
    collection: Option<&[String]>,
) -> Result<Plan> {
    let mut w = Walk::default();
    match scope {
        CompileScope::Manuscript => {
            for c in &manuscript.children {
                w.top(c, false);
            }
        }
        CompileScope::Folder { id } if *id == manuscript.id => {
            for c in &manuscript.children {
                w.top(c, false);
            }
        }
        CompileScope::Folder { id } => {
            let node = find(manuscript, id)
                .filter(|n| n.kind == NodeKind::Folder)
                .ok_or_else(|| Error::NotFound(id.clone()))?;
            w.top(node, true);
        }
        CompileScope::Collection { id } => {
            let ids = collection.ok_or_else(|| Error::NotFound(id.clone()))?;
            let mut index = HashMap::new();
            indexed(manuscript, false, &mut index);
            let mut docs = Vec::new();
            for id in ids {
                let Some((n, under_excluded)) = index.get(id.as_str()) else {
                    continue;
                };
                if n.kind != NodeKind::Doc {
                    continue;
                }
                if *under_excluded || left_out(n) {
                    w.excluded += 1;
                } else {
                    docs.push(n.id.clone());
                }
            }
            if !docs.is_empty() {
                w.items
                    .push(PlanItem::Chapter(PlanChapter { title: None, docs }));
            }
        }
    }
    Ok(Plan {
        items: w.items,
        excluded: w.excluded,
    })
}

#[derive(Default)]
struct Walk {
    items: Vec<PlanItem>,
    excluded: u32,
}

impl Walk {
    fn top(&mut self, n: &BinderNode, asked: bool) {
        match n.kind {
            NodeKind::Doc => {
                if let Some(c) = self.doc_chapter(n) {
                    self.items.push(PlanItem::Chapter(c));
                }
            }
            NodeKind::Folder if !asked && !n.compile => self.excluded += doc_count(n),
            NodeKind::Folder => {
                let is_part = n
                    .children
                    .iter()
                    .any(|c| c.kind == NodeKind::Folder && c.compile);
                if is_part {
                    let mut chapters = Vec::new();
                    for c in &n.children {
                        let chapter = match c.kind {
                            NodeKind::Doc => self.doc_chapter(c),
                            NodeKind::Folder if !c.compile => {
                                self.excluded += doc_count(c);
                                None
                            }
                            NodeKind::Folder => self.folder_chapter(c),
                        };
                        chapters.extend(chapter);
                    }
                    if !chapters.is_empty() {
                        self.items.push(PlanItem::Part {
                            title: n.title.clone(),
                            chapters,
                        });
                    }
                } else if let Some(c) = self.folder_chapter(n) {
                    self.items.push(PlanItem::Chapter(c));
                }
            }
        }
    }

    fn doc_chapter(&mut self, n: &BinderNode) -> Option<PlanChapter> {
        if left_out(n) {
            self.excluded += 1;
            return None;
        }
        Some(PlanChapter {
            title: Some(n.title.clone()),
            docs: vec![n.id.clone()],
        })
    }

    fn folder_chapter(&mut self, n: &BinderNode) -> Option<PlanChapter> {
        let mut docs = Vec::new();
        self.flatten(n, &mut docs);
        (!docs.is_empty()).then(|| PlanChapter {
            title: Some(n.title.clone()),
            docs,
        })
    }

    fn flatten(&mut self, n: &BinderNode, docs: &mut Vec<String>) {
        for c in &n.children {
            match c.kind {
                NodeKind::Doc if left_out(c) => self.excluded += 1,
                NodeKind::Doc => docs.push(c.id.clone()),
                NodeKind::Folder if !c.compile => self.excluded += doc_count(c),
                NodeKind::Folder => self.flatten(c, docs),
            }
        }
    }
}

fn left_out(n: &BinderNode) -> bool {
    !n.compile || matches!(n.doc_type.as_deref(), Some("vn" | "comic"))
}

fn doc_count(n: &BinderNode) -> u32 {
    match n.kind {
        NodeKind::Doc => 1,
        NodeKind::Folder => n.children.iter().map(doc_count).sum(),
    }
}

fn find<'a>(n: &'a BinderNode, id: &str) -> Option<&'a BinderNode> {
    if n.id == id {
        return Some(n);
    }
    n.children.iter().find_map(|c| find(c, id))
}

fn indexed<'a>(n: &'a BinderNode, under: bool, out: &mut HashMap<&'a str, (&'a BinderNode, bool)>) {
    out.insert(n.id.as_str(), (n, under));
    let below = under || (n.kind == NodeKind::Folder && !n.compile);
    for c in &n.children {
        indexed(c, below, out);
    }
}
