mod images;
mod plan;
mod text;

pub use images::{load_cover, load_images, load_images_bounded, load_images_for};
pub use plan::{Plan, PlanChapter, PlanItem, plan};
pub use text::{
    blocks_text, chapters, clean, comments_in_notes, counted, has_changes, inlines_text,
};

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use comrak::nodes::{AstNode, ListType, NodeValue};
use comrak::{Arena, Options, parse_document};
use serde::Serialize;

use self::text::{html_block_text, scrub_blocks, trim_inlines};
use super::critic::{self, Mark, Tok};
use crate::assets;
use crate::model::{CompileComments, CompileSuggestions};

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
    #[serde(skip)]
    pub description: Option<String>,
    #[serde(skip)]
    pub series: Option<String>,
    #[serde(skip)]
    pub series_number: Option<String>,
    #[serde(skip)]
    pub cover_path: Option<String>,
    #[serde(skip)]
    pub cover: Option<CoverData>,
    #[serde(skip)]
    pub cover_skipped: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CoverData {
    pub path: String,
    pub image: ImageData,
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
    #[serde(skip)]
    pub source_hash: String,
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
    Ruby {
        base: String,
        reading: String,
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
    pub titles: HashMap<String, String>,
    pub hashes: HashMap<String, String>,
    pub chapter_nodes: Vec<(Option<String>, String)>,
    pub root: PathBuf,
    pub suggestions: CompileSuggestions,
    pub comments: CompileComments,
    pub description: Option<String>,
    pub series: Option<String>,
    pub series_number: Option<String>,
    pub cover: Option<String>,
}

pub fn is_valid_series_number(s: &str) -> bool {
    !s.is_empty()
        && s.split('.')
            .all(|seg| !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()))
}

fn clean_opt(v: Option<&str>) -> Option<String> {
    v.map(clean)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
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
    let description = clean_opt(input.description.as_deref());
    let series = clean_opt(input.series.as_deref());
    let series_number = if series.is_some() {
        clean_opt(input.series_number.as_deref()).filter(|n| is_valid_series_number(n))
    } else {
        None
    };
    let cover_path = input
        .cover
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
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
        description,
        series,
        series_number,
        cover_path,
        cover: None,
        cover_skipped: false,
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
            let neutralised = neutralise_open_comments(&prepared.text);
            let (text, rubies) = crate::furigana::encode_nonchar(&neutralised);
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
                rubies: &rubies,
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
            source_hash: blake3::hash(body.as_bytes()).to_hex().to_string(),
        }
    }
}

pub fn parse_chapter_scenes(scenes: &[(&str, Option<&str>, &str)]) -> (Vec<Scene>, Vec<Note>) {
    let mut cx = Cx {
        chapter_level: 2,
        numbers: HashMap::new(),
        notes: Vec::new(),
        images: 0,
        dropped: Vec::new(),
        suggestions: CompileSuggestions::Accept,
        comments: CompileComments::Drop,
        comment_base: 0,
    };
    let parsed_scenes = scenes
        .iter()
        .map(|(id, path, body)| cx.scene(id, *path, body))
        .collect();
    (parsed_scenes, cx.notes)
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
    rubies: &'p [crate::furigana::RubyEntry],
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
                let v = crate::furigana::scrub_sentinels_to_source(&v, self.rubies);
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
                        rubies: self.rubies,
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
        let expanded = self.expand_ruby(out);
        if self.marks.is_empty() {
            expanded
        } else {
            self.fold(expanded)
        }
    }

    fn expand_ruby(&self, c: Vec<Inline>) -> Vec<Inline> {
        if self.rubies.is_empty() {
            return c;
        }
        let mut out = Vec::with_capacity(c.len());
        for item in c {
            let Inline::Text { v } = item else {
                out.push(item);
                continue;
            };
            if !v.contains(crate::furigana::RUBY_OPEN) {
                push_raw(&mut out, &v);
                continue;
            }
            for piece in crate::furigana::split_ruby_sentinels(&v, self.rubies) {
                match piece {
                    Ok(t) => push_raw(&mut out, t),
                    Err(idx) => {
                        let entry = &self.rubies[idx];
                        out.push(Inline::Ruby {
                            base: clean(&entry.base),
                            reading: clean(&entry.reading),
                        });
                    }
                }
            }
        }
        out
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
                let v = crate::furigana::scrub_sentinels_to_source(&v, self.rubies);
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
                let url = crate::furigana::scrub_sentinels_to_source(&url, self.rubies);
                let title = crate::furigana::scrub_sentinels_to_source(&title, self.rubies);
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

#[cfg(test)]
mod tests {
    use crate::counts;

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
            titles: HashMap::new(),
            hashes: HashMap::new(),
            chapter_nodes: Vec::new(),
            root: PathBuf::new(),
            suggestions: CompileSuggestions::Accept,
            comments: CompileComments::Drop,
            description: None,
            series: None,
            series_number: None,
            cover: None,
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
