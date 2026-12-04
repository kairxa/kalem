use std::collections::HashSet;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use comrak::nodes::{AstNode, ListType, NodeValue};
use comrak::{Arena, Options, parse_document};
use serde::Serialize;

use super::critic::{self, Mark, Tok};
use crate::core::assets;
use crate::core::fs::ProjectFs;
use crate::core::model::{
    BinderNode, CompileComments, CompileScope, CompileSuggestions, Counts, NodeKind,
};
use crate::core::{Error, Result, counts};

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
    !n.compile || n.doc_type.as_deref() == Some("vn")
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

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Book {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub lang: String,
    pub title_page: bool,
    pub chapter_level: u8,
    pub divisions: Vec<Division>,
    pub notes: Vec<Note>,
    pub docs: u32,
    pub excluded: u32,
    pub images: u32,
    pub images_skipped: u32,
    #[serde(skip)]
    pub assets: BTreeMap<String, ImageData>,
    pub dropped: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Division {
    Part {
        title: String,
        chapters: Vec<Chapter>,
    },
    Chapter(Chapter),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Chapter {
    pub title: Option<String>,
    pub scenes: Vec<Scene>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scene {
    pub id: String,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Block {
    Para {
        c: Vec<Inline>,
    },
    Heading {
        level: u8,
        c: Vec<Inline>,
    },
    Quote {
        c: Vec<Block>,
    },
    List {
        ordered: bool,
        start: u32,
        items: Vec<Vec<Block>>,
    },
    CodeBlock {
        v: String,
    },
    SceneBreak,
    Image {
        src: String,
        alt: String,
        title: String,
        asset: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImageData {
    pub file: String,
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Inline {
    Text {
        v: String,
    },
    Emph {
        c: Vec<Inline>,
    },
    Strong {
        c: Vec<Inline>,
    },
    Strike {
        c: Vec<Inline>,
    },
    Code {
        v: String,
    },
    Link {
        url: String,
        title: String,
        auto: bool,
        c: Vec<Inline>,
    },
    Br,
    Note {
        id: String,
        n: u32,
    },
    Ins {
        c: Vec<Inline>,
    },
    Del {
        c: Vec<Inline>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        sub: bool,
    },
    Comment {
        id: u32,
        text: String,
        c: Vec<Inline>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Note {
    pub id: String,
    pub n: u32,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone)]
pub struct Input {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub lang: String,
    pub plan: Plan,
    pub bodies: HashMap<String, String>,
    pub paths: HashMap<String, String>,
    pub root: PathBuf,
    pub suggestions: CompileSuggestions,
    pub comments: CompileComments,
}

pub fn build(input: &Input, title_page: bool, progress: &mut dyn FnMut(u32, u32)) -> Book {
    let total = input.plan.docs().len() as u32;
    progress(0, total);
    let chapter_level = if input
        .plan
        .items
        .iter()
        .any(|i| matches!(i, PlanItem::Part { .. }))
    {
        2
    } else {
        1
    };
    let mut cx = Cx {
        chapter_level,
        numbers: HashMap::new(),
        notes: Vec::new(),
        images: 0,
        dropped: Vec::new(),
        suggestions: input.suggestions,
        comments: input.comments,
        comment_base: 0,
    };
    let mut done = 0;
    let mut chapter = |c: &PlanChapter, cx: &mut Cx| Chapter {
        title: c.title.as_deref().map(clean),
        scenes: c
            .docs
            .iter()
            .map(|id| {
                let body = input.bodies.get(id).map_or("", String::as_str);
                let scene = cx.scene(id, input.paths.get(id).map(String::as_str), body);
                done += 1;
                progress(done, total);
                scene
            })
            .collect(),
    };
    let divisions = input
        .plan
        .items
        .iter()
        .map(|item| match item {
            PlanItem::Part { title, chapters } => Division::Part {
                title: clean(title),
                chapters: chapters.iter().map(|c| chapter(c, &mut cx)).collect(),
            },
            PlanItem::Chapter(c) => Division::Chapter(chapter(c, &mut cx)),
        })
        .collect();
    let mut notes = cx.notes;
    notes.sort_by_key(|n| n.n);
    Book {
        id: input.id.clone(),
        title: clean(&input.title),
        author: input.author.as_deref().map(clean),
        lang: input.lang.clone(),
        title_page,
        chapter_level,
        divisions,
        notes,
        docs: total,
        excluded: input.plan.excluded,
        images: cx.images,
        images_skipped: 0,
        assets: BTreeMap::new(),
        dropped: cx.dropped,
    }
}

pub fn load_images(book: &mut Book, fs: &dyn ProjectFs, root: &Path) {
    let mut wanted = Vec::new();
    for_images(book, &mut |b| {
        if let Block::Image { asset: Some(a), .. } = b
            && !wanted.contains(a)
        {
            wanted.push(a.clone());
        }
    });
    let mut files: Vec<String> = Vec::new();
    for path in wanted {
        let mut abs = root.to_path_buf();
        abs.extend(path.split('/'));
        let Some(data) = fs.read(&abs).ok().and_then(|bytes| {
            let p = assets::probe(&bytes)?;
            image::load_from_memory_with_format(&bytes, p.format).ok()?;
            Some((bytes, p))
        }) else {
            continue;
        };
        let (bytes, p) = data;
        let file = unique_file(&path, &files);
        files.push(file.clone());
        book.assets.insert(
            path.clone(),
            ImageData {
                file,
                mime: assets::mime(&path).unwrap_or("image/png"),
                bytes,
                width: p.width,
                height: p.height,
            },
        );
    }
    let usable: Vec<String> = book.assets.keys().cloned().collect();
    let mut skipped = 0;
    for_images(book, &mut |b| {
        if let Block::Image { asset, .. } = b {
            if asset.as_ref().is_some_and(|a| !usable.contains(a)) {
                *asset = None;
            }
            if asset.is_none() {
                skipped += 1;
            }
        }
    });
    book.images_skipped = skipped;
}

fn unique_file(path: &str, taken: &[String]) -> String {
    let rest = path
        .strip_prefix(&format!("{}/", assets::ASSETS_DIR))
        .unwrap_or(path);
    let base: String = rest
        .chars()
        .map(|c| match c {
            '/' => '-',
            c if c.is_ascii_alphanumeric() || "._-".contains(c) => c,
            _ => '-',
        })
        .collect();
    let (stem, ext) = base.rsplit_once('.').unwrap_or((&base, "png"));
    let mut name = format!("{stem}.{ext}");
    let mut n = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
        name = format!("{stem}-{n}.{ext}");
        n += 1;
    }
    name
}

fn for_images(book: &mut Book, f: &mut dyn FnMut(&mut Block)) {
    fn walk(blocks: &mut [Block], f: &mut dyn FnMut(&mut Block)) {
        for b in blocks {
            match b {
                Block::Quote { c } => walk(c, f),
                Block::List { items, .. } => items.iter_mut().for_each(|i| walk(i, f)),
                Block::Image { .. } => f(b),
                _ => {}
            }
        }
    }
    for d in &mut book.divisions {
        let chapters = match d {
            Division::Part { chapters, .. } => chapters.as_mut_slice(),
            Division::Chapter(c) => std::slice::from_mut(c),
        };
        for c in chapters {
            for s in &mut c.scenes {
                walk(&mut s.blocks, f);
            }
        }
    }
    for n in &mut book.notes {
        walk(&mut n.blocks, f);
    }
}

pub fn fit_pt(px_w: u32, px_h: u32, text_w: f64, text_h: f64) -> (f64, f64) {
    if px_w == 0 || px_h == 0 {
        return (0.0, 0.0);
    }
    let (pw, ph) = (f64::from(px_w), f64::from(px_h));
    let mut w = text_w.min(pw * 72.0 / 150.0);
    let mut h = w * ph / pw;
    if h > text_h * 0.6 {
        h = text_h * 0.6;
        w = h * pw / ph;
    }
    (w, h)
}

struct Cx {
    chapter_level: u8,
    numbers: HashMap<String, u32>,
    notes: Vec<Note>,
    images: u32,
    dropped: Vec<String>,
    suggestions: CompileSuggestions,
    comments: CompileComments,
    comment_base: u32,
}

#[derive(Default)]
struct SceneNotes {
    defs: Vec<(String, Vec<Block>)>,
    used: Vec<(String, String)>,
}

impl SceneNotes {
    fn id_of(&mut self, scene: &str, label: &str) -> String {
        if let Some((_, id)) = self.used.iter().find(|(l, _)| l == label) {
            return id.clone();
        }
        let base = note_id(scene, label);
        let mut id = base.clone();
        let mut k = 2;
        while self.used.iter().any(|(_, x)| *x == id) {
            id = format!("{base}-{k}");
            k += 1;
        }
        self.used.push((label.to_string(), id.clone()));
        id
    }
}

fn comrak_options() -> Options<'static> {
    let mut o = Options::default();
    o.extension.strikethrough = true;
    o.extension.autolink = true;
    o.extension.footnotes = true;
    o.extension.table = false;
    o.parse.leave_footnote_definitions = true;
    o
}

impl Cx {
    fn scene(&mut self, id: &str, path: Option<&str>, body: &str) -> Scene {
        let mut plain: HashSet<u32> = HashSet::new();
        let (images, numbers) = (self.images, self.numbers.clone());
        let (mut blocks, sn, prepared) = loop {
            let prepared = critic::prepare(body, self.suggestions, self.comments, &plain);
            let text = neutralise_open_comments(&prepared.text);
            let arena = Arena::new();
            let root = parse_document(&arena, &text, &comrak_options());
            let lines: Vec<&str> = text.split('\n').collect();
            let mut sn = SceneNotes::default();
            let mut p = Parse {
                cx: self,
                scene: id,
                path,
                lines: &lines,
                notes: &mut sn,
                marks: &prepared.marks,
                crossed: HashSet::new(),
            };
            let blocks = p.blocks(root);
            let crossed = p.crossed;
            if crossed.is_empty() || crossed.is_subset(&plain) {
                break (blocks, sn, prepared);
            }
            plain.extend(crossed);
            self.images = images;
            self.numbers = numbers.clone();
        };
        self.comment_base += prepared
            .marks
            .iter()
            .filter(|m| matches!(m, Mark::Comment { .. }))
            .count() as u32;
        let mut sn = sn;
        scrub_blocks(&mut blocks);
        for (_, b) in &mut sn.defs {
            scrub_blocks(b);
        }
        for (label, note_id) in &sn.used {
            let note_id = note_id.clone();
            let blocks = sn
                .defs
                .iter()
                .find(|(l, _)| l == label)
                .map(|(_, b)| b.clone())
                .unwrap_or_default();
            let n = self.numbers[&note_id];
            if !self.notes.iter().any(|x| x.id == note_id) {
                self.notes.push(Note {
                    id: note_id,
                    n,
                    blocks,
                });
            }
        }
        for (label, blocks) in &sn.defs {
            if !sn.used.iter().any(|(l, _)| l == label) {
                self.dropped.push(blocks_text(blocks));
            }
        }
        Scene {
            id: id.to_string(),
            blocks,
        }
    }
}

fn neutralise_open_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fence: Option<char> = None;
    for line in text.split_inclusive('\n') {
        let lead = line.len() - line.trim_start_matches(' ').len();
        let rest = &line[lead..];
        if lead <= 3 {
            if let Some(c) = rest.chars().next().filter(|c| *c == '`' || *c == '~')
                && rest.starts_with(&c.to_string().repeat(3))
            {
                fence = match fence {
                    Some(f) if f == c => None,
                    None => Some(c),
                    other => other,
                };
            } else if fence.is_none() && rest.starts_with("<!--") {
                out.push_str(&line[..lead]);
                out.push('\\');
                out.push_str(rest);
                continue;
            }
        }
        out.push_str(line);
    }
    out
}

fn note_id(scene: &str, label: &str) -> String {
    let label: String = label
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{scene}-{label}")
}

struct Parse<'p> {
    cx: &'p mut Cx,
    scene: &'p str,
    path: Option<&'p str>,
    lines: &'p [&'p str],
    notes: &'p mut SceneNotes,
    marks: &'p [Mark],
    crossed: HashSet<u32>,
}

impl Parse<'_> {
    fn blocks<'a>(&mut self, node: &'a AstNode<'a>) -> Vec<Block> {
        let mut out = Vec::new();
        for child in node.children() {
            self.block(child, &mut out);
        }
        out
    }

    fn block<'a>(&mut self, node: &'a AstNode<'a>, out: &mut Vec<Block>) {
        let value = node.data().value.clone();
        match value {
            NodeValue::Paragraph => {
                let mut images = Vec::new();
                let c = self.inlines(node, &mut images);
                if c.iter()
                    .any(|i| !matches!(i, Inline::Text { v } if v.trim().is_empty()))
                {
                    out.push(Block::Para { c: trim_inlines(c) });
                }
                out.extend(images);
            }
            NodeValue::Heading(h) => {
                let mut images = Vec::new();
                let c = self.inlines(node, &mut images);
                let level = (self.cx.chapter_level + h.level).min(6);
                out.push(Block::Heading {
                    level,
                    c: trim_inlines(c),
                });
                out.extend(images);
            }
            NodeValue::BlockQuote => out.push(Block::Quote {
                c: self.blocks(node),
            }),
            NodeValue::List(l) => out.push(Block::List {
                ordered: l.list_type == ListType::Ordered,
                start: l.start as u32,
                items: node.children().map(|item| self.blocks(item)).collect(),
            }),
            NodeValue::CodeBlock(cb) => {
                let v = self.scrub(cb.literal.trim_end_matches('\n'));
                out.push(Block::CodeBlock { v: clean(&v) })
            }
            NodeValue::ThematicBreak => out.push(Block::SceneBreak),
            NodeValue::FootnoteDefinition(d) => {
                let blocks = self.blocks(node);
                self.notes.defs.push((d.name.clone(), blocks));
            }
            NodeValue::HtmlBlock(h) => {
                let text = html_block_text(&h.literal);
                if !text.trim().is_empty() {
                    let arena = Arena::new();
                    let root = parse_document(&arena, &text, &comrak_options());
                    let lines: Vec<&str> = text.split('\n').collect();
                    let mut sub = Parse {
                        cx: &mut *self.cx,
                        scene: self.scene,
                        path: self.path,
                        lines: &lines,
                        notes: &mut *self.notes,
                        marks: self.marks,
                        crossed: HashSet::new(),
                    };
                    out.extend(sub.blocks(root));
                    let crossed = sub.crossed;
                    self.crossed.extend(crossed);
                }
            }
            _ => {
                for c in node.children() {
                    self.block(c, out);
                }
            }
        }
    }

    fn inlines<'a>(&mut self, node: &'a AstNode<'a>, images: &mut Vec<Block>) -> Vec<Inline> {
        let mut out = Vec::new();
        for child in node.children() {
            self.inline(child, &mut out, images);
        }
        if self.marks.is_empty() {
            out
        } else {
            self.fold(out)
        }
    }

    fn scrub(&mut self, s: &str) -> String {
        if !s.contains(critic::is_sentinel) {
            return s.to_string();
        }
        self.crossed.extend(critic::ids(s));
        critic::strip(s)
    }

    fn fold(&mut self, c: Vec<Inline>) -> Vec<Inline> {
        let mut stack: Vec<(Option<u32>, Vec<Inline>)> = vec![(None, Vec::new())];
        for i in c {
            let Inline::Text { v } = &i else {
                stack.last_mut().expect("a frame").1.push(i);
                continue;
            };
            if !v.contains(critic::is_sentinel) {
                push_raw(&mut stack.last_mut().expect("a frame").1, v);
                continue;
            }
            for t in critic::tokens(v) {
                match t {
                    Tok::Text(t) => push_raw(&mut stack.last_mut().expect("a frame").1, t),
                    Tok::Open(id) => stack.push((Some(id), Vec::new())),
                    Tok::Close(id)
                        if stack.len() > 1 && stack.last().expect("a frame").0 == Some(id) =>
                    {
                        let (_, content) = stack.pop().expect("a frame");
                        let node = self.wrap(id, content);
                        stack.last_mut().expect("a frame").1.push(node);
                    }
                    Tok::Close(id) => {
                        self.crossed.insert(id);
                    }
                    Tok::Point(id) => {
                        let node = self.wrap(id, Vec::new());
                        stack.last_mut().expect("a frame").1.push(node);
                    }
                }
            }
        }
        while stack.len() > 1 {
            let (id, content) = stack.pop().expect("a frame");
            self.crossed.extend(id);
            let parent = &mut stack.last_mut().expect("a frame").1;
            for i in content {
                match i {
                    Inline::Text { v } => push_raw(parent, &v),
                    i => parent.push(i),
                }
            }
        }
        stack.pop().expect("a frame").1
    }

    fn wrap(&mut self, id: u32, c: Vec<Inline>) -> Inline {
        match self.marks.get(id as usize) {
            Some(Mark::Ins) => Inline::Ins { c },
            Some(Mark::Del { sub }) => Inline::Del { c, sub: *sub },
            Some(Mark::Comment { n, text }) => Inline::Comment {
                id: self.cx.comment_base + n,
                text: clean(text),
                c,
            },
            None => Inline::Emph { c },
        }
    }

    fn inline<'a>(
        &mut self,
        node: &'a AstNode<'a>,
        out: &mut Vec<Inline>,
        images: &mut Vec<Block>,
    ) {
        let value = node.data().value.clone();
        match value {
            NodeValue::Text(t) => {
                for (i, part) in t.split('\u{b}').enumerate() {
                    if i > 0 {
                        out.push(Inline::Br);
                    }
                    push_text(out, part);
                }
            }
            NodeValue::SoftBreak => push_text(out, " "),
            NodeValue::LineBreak => out.push(Inline::Br),
            NodeValue::Code(c) => {
                let v = self.scrub(&c.literal);
                out.push(Inline::Code { v: clean(&v) })
            }
            NodeValue::Emph => out.push(Inline::Emph {
                c: self.inlines(node, images),
            }),
            NodeValue::Strong => out.push(Inline::Strong {
                c: self.inlines(node, images),
            }),
            NodeValue::Strikethrough => out.push(Inline::Strike {
                c: self.inlines(node, images),
            }),
            NodeValue::Link(l) => {
                let start = node.data().sourcepos.start;
                let auto = self
                    .lines
                    .get(start.line.wrapping_sub(1))
                    .and_then(|l| l.as_bytes().get(start.column.wrapping_sub(1)))
                    == Some(&b'<');
                let (url, title) = (self.scrub(&l.url), self.scrub(&l.title));
                out.push(Inline::Link {
                    url: clean(&url),
                    title: clean(&title),
                    auto,
                    c: self.inlines(node, images),
                });
            }
            NodeValue::Image(l) => {
                let mut ignored = Vec::new();
                let alt = inlines_text(&self.inlines(node, &mut ignored), false);
                let alt = self.scrub(&alt);
                let (url, title) = (self.scrub(&l.url), self.scrub(&l.title));
                self.cx.images += 1;
                let asset = self
                    .path
                    .and_then(|doc| assets::resolve(doc, &url))
                    .filter(|p| assets::is_image_path(p));
                images.push(Block::Image {
                    src: clean(&url),
                    alt,
                    title: clean(&title),
                    asset,
                });
            }
            NodeValue::FootnoteReference(r) => {
                let id = self.notes.id_of(self.scene, &r.name);
                let next = self.cx.numbers.len() as u32 + 1;
                let n = *self.cx.numbers.entry(id.clone()).or_insert(next);
                out.push(Inline::Note { id, n });
            }
            NodeValue::HtmlInline(h) => {
                self.scrub(&h);
            }
            _ => {
                for c in node.children() {
                    self.inline(c, out, images);
                }
            }
        }
    }
}

fn push_text(out: &mut Vec<Inline>, s: &str) {
    push_raw(out, &clean(s));
}

fn push_raw(out: &mut Vec<Inline>, s: &str) {
    if let Some(Inline::Text { v }) = out.last_mut() {
        v.push_str(s);
    } else if !s.is_empty() {
        out.push(Inline::Text { v: s.to_string() });
    }
}

fn scrub_blocks(blocks: &mut [Block]) {
    fn s(v: &mut String) {
        if v.contains(critic::is_sentinel) {
            *v = critic::strip(v);
        }
    }
    fn inl(c: &mut [Inline]) {
        for i in c {
            match i {
                Inline::Text { v } | Inline::Code { v } => s(v),
                Inline::Emph { c } | Inline::Strong { c } | Inline::Strike { c } => inl(c),
                Inline::Ins { c } | Inline::Del { c, .. } => inl(c),
                Inline::Link { url, title, c, .. } => {
                    s(url);
                    s(title);
                    inl(c);
                }
                Inline::Comment { text, c, .. } => {
                    s(text);
                    inl(c);
                }
                Inline::Br | Inline::Note { .. } => {}
            }
        }
    }
    for b in blocks {
        match b {
            Block::Para { c } | Block::Heading { c, .. } => inl(c),
            Block::Quote { c } => scrub_blocks(c),
            Block::List { items, .. } => items.iter_mut().for_each(|i| scrub_blocks(i)),
            Block::CodeBlock { v } => s(v),
            Block::Image {
                src, alt, title, ..
            } => {
                s(src);
                s(alt);
                s(title);
            }
            Block::SceneBreak => {}
        }
    }
}

pub fn clean(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\u{b}' | '\u{c}' => Some(' '),
            '\t' | '\n' | '\r' => Some(c),
            c if c < ' ' || c == '\u{fffe}' || c == '\u{ffff}' => None,
            c => Some(c),
        })
        .collect()
}

fn html_block_text(literal: &str) -> String {
    let mut out = Vec::new();
    for line in literal.lines() {
        if line.trim().is_empty() {
            out.push(String::new());
            continue;
        }
        let mut rest = line.trim_start();
        while let Some(end) = leading_tag(rest) {
            rest = rest[end..].trim_start();
        }
        if rest.is_empty() {
            continue;
        }
        out.push(if rest.starts_with('<') {
            format!("\\{rest}")
        } else {
            rest.to_string()
        });
    }
    out.join("\n")
}

fn leading_tag(s: &str) -> Option<usize> {
    let mut chars = s.char_indices();
    if chars.next()?.1 != '<' {
        return None;
    }
    let (_, first) = chars.next()?;
    if !(first.is_ascii_alphabetic() || first == '/') {
        return None;
    }
    for (i, c) in s.char_indices().skip(1) {
        match c {
            '>' => return Some(i + 1),
            '<' => return None,
            _ => {}
        }
    }
    None
}

fn trim_inlines(mut c: Vec<Inline>) -> Vec<Inline> {
    collapse_spaces(&mut c);
    if let Some(Inline::Text { v }) = c.first_mut() {
        *v = v.trim_start().to_string();
    }
    if let Some(Inline::Text { v }) = c.last_mut() {
        *v = v.trim_end().to_string();
    }
    c.retain(|i| !matches!(i, Inline::Text { v } if v.is_empty()));
    c
}

fn collapse_spaces(c: &mut [Inline]) {
    for i in c {
        match i {
            Inline::Text { v } if v.contains("  ") => {
                let mut out = String::with_capacity(v.len());
                for ch in v.chars() {
                    if !(ch == ' ' && out.ends_with(' ')) {
                        out.push(ch);
                    }
                }
                *v = out;
            }
            Inline::Emph { c }
            | Inline::Strong { c }
            | Inline::Strike { c }
            | Inline::Ins { c }
            | Inline::Del { c, .. }
            | Inline::Comment { c, .. }
            | Inline::Link { c, .. } => collapse_spaces(c),
            _ => {}
        }
    }
}

pub fn inlines_text(c: &[Inline], counted: bool) -> String {
    let mut s = String::new();
    for i in c {
        match i {
            Inline::Text { v } | Inline::Code { v } => s.push_str(v),
            Inline::Emph { c } | Inline::Strong { c } | Inline::Strike { c } => {
                s.push_str(&inlines_text(c, counted))
            }
            Inline::Link { auto: true, .. } if counted => {}
            Inline::Link { c, .. } => s.push_str(&inlines_text(c, counted)),
            Inline::Br => s.push('\n'),
            Inline::Note { .. } => {}
            Inline::Ins { c } | Inline::Comment { c, .. } => s.push_str(&inlines_text(c, counted)),
            Inline::Del { .. } => {}
        }
    }
    s
}

pub fn blocks_text(blocks: &[Block]) -> String {
    let mut s = String::new();
    for b in blocks {
        match b {
            Block::Para { c } | Block::Heading { c, .. } => s.push_str(&inlines_text(c, true)),
            Block::Quote { c } => s.push_str(&blocks_text(c)),
            Block::List { items, .. } => {
                for item in items {
                    s.push_str(&blocks_text(item));
                    s.push('\n');
                }
            }
            Block::CodeBlock { v } => s.push_str(v),
            Block::SceneBreak | Block::Image { .. } => {}
        }
        s.push('\n');
    }
    s
}

pub fn counted(book: &Book) -> Counts {
    let mut s = String::new();
    for d in &book.divisions {
        let chapters = match d {
            Division::Part { chapters, .. } => chapters.as_slice(),
            Division::Chapter(c) => std::slice::from_ref(c),
        };
        for c in chapters {
            for scene in &c.scenes {
                s.push_str(&blocks_text(&scene.blocks));
            }
        }
    }
    for n in &book.notes {
        s.push_str(&blocks_text(&n.blocks));
    }
    counts::count_plain(&s)
}

pub fn has_changes(book: &Book) -> bool {
    fn inl(c: &[Inline]) -> bool {
        c.iter().any(|i| match i {
            Inline::Ins { .. } | Inline::Del { .. } => true,
            Inline::Emph { c }
            | Inline::Strong { c }
            | Inline::Strike { c }
            | Inline::Link { c, .. }
            | Inline::Comment { c, .. } => inl(c),
            _ => false,
        })
    }
    fn blocks(b: &[Block]) -> bool {
        b.iter().any(|b| match b {
            Block::Para { c } | Block::Heading { c, .. } => inl(c),
            Block::Quote { c } => blocks(c),
            Block::List { items, .. } => items.iter().any(|i| blocks(i)),
            _ => false,
        })
    }
    chapters(book)
        .iter()
        .any(|(_, c)| c.scenes.iter().any(|s| blocks(&s.blocks)))
        || book.notes.iter().any(|n| blocks(&n.blocks))
}

pub fn comments_in_notes(book: &Book) -> u32 {
    fn inl(c: &[Inline]) -> u32 {
        c.iter()
            .map(|i| match i {
                Inline::Comment { c, .. } => 1 + inl(c),
                Inline::Emph { c }
                | Inline::Strong { c }
                | Inline::Strike { c }
                | Inline::Link { c, .. }
                | Inline::Ins { c }
                | Inline::Del { c, .. } => inl(c),
                _ => 0,
            })
            .sum()
    }
    fn blocks(b: &[Block]) -> u32 {
        b.iter()
            .map(|b| match b {
                Block::Para { c } | Block::Heading { c, .. } => inl(c),
                Block::Quote { c } => blocks(c),
                Block::List { items, .. } => items.iter().map(|i| blocks(i)).sum(),
                _ => 0,
            })
            .sum()
    }
    book.notes.iter().map(|n| blocks(&n.blocks)).sum()
}

pub fn chapters(book: &Book) -> Vec<(Option<&str>, &Chapter)> {
    let mut out = Vec::new();
    for d in &book.divisions {
        match d {
            Division::Part { title, chapters } => {
                for (i, c) in chapters.iter().enumerate() {
                    out.push(((i == 0).then_some(title.as_str()), c));
                }
            }
            Division::Chapter(c) => out.push((None, c)),
        }
    }
    out
}

#[cfg(test)]
mod tests {

    #[test]
    fn fit_pt_size_rule() {
        let (tw, th) = (312.0, 484.0);
        let close = |(w, h): (f64, f64), (ew, eh): (f64, f64), what: &str| {
            assert!(
                (w - ew).abs() < 1e-9 && (h - eh).abs() < 1e-9,
                "{what}: {w} × {h}, want {ew} × {eh}"
            );
        };
        close(
            fit_pt(1000, 4000, tw, th),
            (290.4 * 1000.0 / 4000.0, 290.4),
            "portrait",
        );
        close(fit_pt(120, 80, tw, th), (57.6, 38.4), "small");
        close(fit_pt(2400, 1600, tw, th), (312.0, 208.0), "wide");
        close(fit_pt(100, 400, tw, th), (48.0, 192.0), "small portrait");
        let (w, h) = fit_pt(1000, 1000, tw, th);
        assert!(
            (h - 290.4).abs() < 1e-9 && (w - 290.4).abs() < 1e-9,
            "square: {w} × {h}"
        );
        close(fit_pt(0, 0, tw, th), (0.0, 0.0), "empty");
        close(fit_pt(10, 0, tw, th), (0.0, 0.0), "no height");
        for (pw, ph) in [(1, 1), (37, 9000), (9000, 37), (3000, 2000), (640, 480)] {
            let (w, h) = fit_pt(pw, ph, tw, th);
            assert!(w <= tw + 1e-9 && h <= th * 0.6 + 1e-9, "{pw}×{ph}");
            assert!(
                w <= f64::from(pw) * 72.0 / 150.0 + 1e-9,
                "{pw}×{ph} upscaled"
            );
            assert!(
                (w / h - f64::from(pw) / f64::from(ph)).abs() < 1e-6,
                "{pw}×{ph} aspect"
            );
        }
    }

    use super::*;

    fn one(body: &str) -> (Vec<Block>, Book) {
        let input = Input {
            id: "p".into(),
            title: "T".into(),
            author: None,
            lang: "en".into(),
            plan: Plan {
                items: vec![PlanItem::Chapter(PlanChapter {
                    title: Some("C".into()),
                    docs: vec!["s1".into()],
                })],
                excluded: 0,
            },
            bodies: HashMap::from([("s1".to_string(), body.to_string())]),
            paths: HashMap::new(),
            root: PathBuf::new(),
            suggestions: CompileSuggestions::Accept,
            comments: CompileComments::Drop,
        };
        let book = build(&input, false, &mut |_, _| {});
        let Division::Chapter(c) = &book.divisions[0] else {
            panic!()
        };
        (c.scenes[0].blocks.clone(), book)
    }

    fn text(v: &str) -> Inline {
        Inline::Text { v: v.into() }
    }

    #[test]
    fn a_reference_without_a_definition_stays_text() {
        let (b, book) = one("See [^9] here.");
        assert_eq!(
            b,
            vec![Block::Para {
                c: vec![text("See [^9] here.")]
            }]
        );
        assert!(book.notes.is_empty());
    }

    #[test]
    fn an_unclosed_comment_at_a_line_start_stays_text_and_the_rest_is_parsed() {
        let (b, _) = one("<!-- open\n\n*after*");
        assert_eq!(
            b,
            vec![
                Block::Para {
                    c: vec![text("<!-- open")]
                },
                Block::Para {
                    c: vec![Inline::Emph {
                        c: vec![text("after")]
                    }]
                }
            ]
        );
        let (b, _) = one("```\n<!-- x\n```");
        assert_eq!(b, vec![Block::CodeBlock { v: "<!-- x".into() }]);
    }

    #[test]
    fn pipes_stay_text_and_raw_html_is_dropped() {
        let (b, _) = one("| a | b |\n|---|---|\n| c | d |");
        assert_eq!(
            b,
            vec![Block::Para {
                c: vec![text("| a | b | |---|---| | c | d |")]
            }]
        );
        let (b, _) = one("x <span>y</span> z\n\n<div>\nblock\n</div>");
        assert_eq!(
            b,
            vec![
                Block::Para {
                    c: vec![text("x y z")]
                },
                Block::Para {
                    c: vec![text("block")]
                }
            ]
        );
    }

    fn counts_like_the_body(body: &str) {
        let (_, book) = one(body);
        assert_eq!(counted(&book), counts::count(body), "{body:?}");
    }

    #[test]
    fn prose_under_a_tag_line_is_kept() {
        let body = "Before.\n\n<END OF FILE>\nThe ship was silent.\nNo one spoke.\n\nAfter.";
        let (b, _) = one(body);
        assert_eq!(
            b,
            vec![
                Block::Para {
                    c: vec![text("Before.")]
                },
                Block::Para {
                    c: vec![text("The ship was silent. No one spoke.")]
                },
                Block::Para {
                    c: vec![text("After.")]
                }
            ]
        );
        counts_like_the_body(body);
        let body = "<Main hall was empty. She waited.\n*Then* the bell.";
        let (b, _) = one(body);
        assert_eq!(
            b,
            vec![Block::Para {
                c: vec![
                    text("<Main hall was empty. She waited. "),
                    Inline::Emph {
                        c: vec![text("Then")]
                    },
                    text(" the bell.")
                ]
            }]
        );
        counts_like_the_body(body);
        for body in [
            "<Kai>\nHello, **Mara**.",
            "<div class=\"x\">\n<p>One</p>\n\nTwo\n</div>",
            "<title Of The Song>\nlyrics here",
            "<?php echo 1 ?>\nafter",
        ] {
            counts_like_the_body(body);
        }
    }

    #[test]
    fn control_characters_never_reach_a_writer() {
        let (b, book) = one("a\u{b}b\u{c}c\u{1}d `x\u{1}y`");
        assert_eq!(
            b,
            vec![Block::Para {
                c: vec![
                    text("a"),
                    Inline::Br,
                    text("b cd "),
                    Inline::Code { v: "xy".into() }
                ]
            }]
        );
        assert_eq!(book.title, "T");
        assert_eq!(clean("T\u{0}i\u{7}t\u{1f}le\t\u{fffe}"), "Title\t");
    }

    #[test]
    fn labels_that_make_the_same_id_stay_two_notes() {
        let (b, book) = one("One[^a.1] two[^a_1] again[^a.1].\n\n[^a.1]: first\n\n[^a_1]: second");
        let Block::Para { c } = &b[0] else { panic!() };
        let refs: Vec<(String, u32)> = c
            .iter()
            .filter_map(|i| match i {
                Inline::Note { id, n } => Some((id.clone(), *n)),
                _ => None,
            })
            .collect();
        assert_eq!(
            refs,
            vec![
                ("s1-a_1".to_string(), 1),
                ("s1-a_1-2".to_string(), 2),
                ("s1-a_1".to_string(), 1)
            ]
        );
        let notes: Vec<(String, u32, String)> = book
            .notes
            .iter()
            .map(|n| (n.id.clone(), n.n, blocks_text(&n.blocks).trim().to_string()))
            .collect();
        assert_eq!(
            notes,
            vec![
                ("s1-a_1".to_string(), 1, "first".to_string()),
                ("s1-a_1-2".to_string(), 2, "second".to_string())
            ]
        );
        assert!(book.dropped.is_empty());
    }

    #[test]
    fn angle_autolinks_are_marked() {
        let (b, _) = one("<https://a.example> and https://b.example");
        let Block::Para { c } = &b[0] else { panic!() };
        let autos: Vec<bool> = c
            .iter()
            .filter_map(|i| match i {
                Inline::Link { auto, .. } => Some(*auto),
                _ => None,
            })
            .collect();
        assert_eq!(autos, vec![true, false]);
    }

    #[test]
    fn note_ids_are_safe() {
        assert_eq!(note_id("k7f3q2xd", "1"), "k7f3q2xd-1");
        assert_eq!(note_id("k7f3q2xd", "a b"), "k7f3q2xd-a_b");
    }
}
