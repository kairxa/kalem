use std::collections::HashMap;
use std::path::{Path, PathBuf};

use roxmltree::{Document, Node};
use serde_json::Value as JsonValue;

use super::rtf::{self, Comment, Picture};
use super::scrivener_extra::{
    CustomFieldMap, extract_doc_custom_meta, ink_name, parse_collections,
    parse_custom_metadata_settings, parse_rgb_ink, parse_targets, read_snapshots,
};
use super::{
    Item, Plan, Progress, Research, asset_image, clean_ext, plain_segment, read_capped,
    through_link,
};
use crate::assets::MAX_INPUT;
use crate::fs::{ProjectFs, io_err};
use crate::model::{ImportIssueKind, ImportStage, Ink};
use crate::project::format::{DEFAULT_LABELS, DEFAULT_STATUSES, Front, TagEntry};
use crate::{Error, Result};

pub const SCRIVENER_2: &str =
    "This is a Scrivener 2 project. Open it once in Scrivener 3, then import it.";

pub const MAX_RTF: u64 = 50 * 1024 * 1024;
const MAX_XML_DEPTH: usize = 256;
const MAX_BINDER_DEPTH: usize = 256;

pub(super) fn check_xml_depth(text: &str, max_depth: usize) -> bool {
    let b = text.as_bytes();
    let mut i = 0usize;
    let mut depth = 0usize;
    while i < b.len() {
        let Some(off) = b[i..].iter().position(|&c| c == b'<') else {
            break;
        };
        i += off + 1;
        if b[i..].starts_with(b"!--") {
            let Some(end) = b[i + 3..].windows(3).position(|w| w == b"-->") else {
                return true;
            };
            i += 3 + end + 3;
            continue;
        }
        if b[i..].starts_with(b"![CDATA[") {
            let Some(end) = b[i + 8..].windows(3).position(|w| w == b"]]>") else {
                return true;
            };
            i += 8 + end + 3;
            continue;
        }
        if b[i..].starts_with(b"?") {
            let Some(end) = b[i + 1..].windows(2).position(|w| w == b"?>") else {
                return true;
            };
            i += 1 + end + 2;
            continue;
        }
        if b[i..].starts_with(b"!") {
            i = skip_xml_decl(b, i + 1);
            continue;
        }
        let closing = b.get(i) == Some(&b'/');
        if closing {
            i += 1;
        }
        let (next, self_closing) = scan_xml_tag(b, i);
        i = next;
        if closing {
            depth = depth.saturating_sub(1);
        } else if !self_closing {
            depth += 1;
            if depth > max_depth {
                return false;
            }
        }
    }
    true
}

fn skip_xml_decl(b: &[u8], mut i: usize) -> usize {
    let mut quote: Option<u8> = None;
    let mut bracket = 0usize;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else {
            match c {
                b'"' | b'\'' => quote = Some(c),
                b'[' => bracket += 1,
                b']' => bracket = bracket.saturating_sub(1),
                b'>' if bracket == 0 => return i + 1,
                _ => {}
            }
        }
        i += 1;
    }
    b.len()
}

fn scan_xml_tag(b: &[u8], mut i: usize) -> (usize, bool) {
    let mut quote: Option<u8> = None;
    let mut last_non_ws = 0u8;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else {
            match c {
                b'"' | b'\'' => {
                    quote = Some(c);
                    last_non_ws = c;
                }
                b'>' => return (i + 1, last_non_ws == b'/'),
                _ if !c.is_ascii_whitespace() => last_non_ws = c,
                _ => {}
            }
        }
        i += 1;
    }
    (b.len(), false)
}

pub fn find_scrivx(fs: &dyn ProjectFs, source: &Path) -> Result<PathBuf> {
    if !through_link(fs, source, &["Files", "Docs"])
        && fs
            .stat(&source.join("Files").join("Docs"))
            .map_err(|e| io_err(source, e))?
            .is_some_and(|e| e.is_dir)
    {
        return Err(super::refused("scrivener_2"));
    }
    let list = fs.list(source).map_err(|e| io_err(source, e))?;
    let found: Vec<&str> = list
        .iter()
        .filter(|e| !e.is_dir && e.name.to_lowercase().ends_with(".scrivx"))
        .map(|e| e.name.as_str())
        .collect();
    match found[..] {
        [one] => Ok(source.join(one)),
        _ => Err(super::refused("no_scrivx")),
    }
}

pub fn read(fs: &dyn ProjectFs, source: &Path, scrivx: &Path, progress: Progress) -> Result<Plan> {
    let raw = read_capped(fs, scrivx, MAX_RTF)
        .map_err(|e| io_err(scrivx, e))?
        .ok_or_else(|| Error::Format {
            path: scrivx.to_path_buf(),
            message: format!("the .scrivx is over {} MB", MAX_RTF / 1024 / 1024),
        })?;
    let text = String::from_utf8_lossy(&raw);
    let text = text.trim_start_matches('\u{feff}');
    let format = |message: String| Error::Format {
        path: scrivx.to_path_buf(),
        message,
    };
    if !check_xml_depth(text, MAX_XML_DEPTH) {
        return Err(format("XML nested too deeply in the .scrivx".into()));
    }
    let doc = Document::parse(text).map_err(|e| format(format!("not XML: {e}")))?;
    let root = doc.root_element();
    let binder = child(root, "Binder").ok_or_else(|| format("no Binder in the .scrivx".into()))?;
    if through_link(fs, source, &["Files", "Data"]) {
        return Err(format("Files/Data is a link out of the project".into()));
    }
    let mut cx = Cx {
        fs,
        data: source.join("Files").join("Data"),
        plan: Plan::default(),
        labels: label_tags(child(root, "LabelSettings").and_then(|n| child(n, "Labels"))),
        statuses: tags(
            child(root, "StatusSettings").and_then(|n| child(n, "StatusItems")),
            "Status",
        ),
        custom_fields: Vec::new(),
        keywords: HashMap::new(),
        used_labels: Vec::new(),
        used_statuses: Vec::new(),
        has_tables: false,
        done: 0,
        total: binder
            .descendants()
            .filter(|n| n.has_tag_name("BinderItem"))
            .count() as u32,
        progress,
    };
    let (field_defs, field_maps) = parse_custom_metadata_settings(root, &mut cx.plan);
    cx.plan.fields = field_defs;
    cx.custom_fields = field_maps;
    cx.plan.targets = parse_targets(root, &mut cx.plan);
    cx.plan.collections = parse_collections(root, &mut cx.plan);
    let (cuttings, snapshots_found) = read_snapshots(fs, source);
    cx.plan.cuttings = cuttings;
    cx.plan.snapshots_found = snapshots_found;
    if let Some(k) = child(root, "Keywords") {
        for n in k.descendants().filter(|n| n.has_tag_name("Keyword")) {
            if let (Some(id), Some(t)) = (n.attribute("ID"), child(n, "Title")) {
                cx.keywords.insert(id.to_string(), text_of(t));
            }
        }
    }
    unsupported(&mut cx, root);
    (cx.progress)(ImportStage::Reading, 0, cx.total);
    let mut others = Vec::new();
    for item in children(binder, "BinderItem") {
        match item.attribute("Type").unwrap_or("") {
            "DraftFolder" => {
                cx.tick();
                let kids = cx.items(item, 0)?;
                cx.plan.manuscript.extend(kids);
            }
            "TrashFolder" => {
                cx.tick();
                let kids = cx.items(item, 0)?;
                cx.plan.trash.extend(kids);
            }
            "ResearchFolder" => {
                cx.tick();
                let kids = cx.items(item, 0)?;
                let mut f = Front::default();
                f.extra.insert("compile".into(), JsonValue::Bool(false));
                others.push(Item::folder(&title_of(item), f, kids));
            }
            _ => {
                if let Some(mut it) = cx.item(item, 0)? {
                    it.front
                        .extra
                        .insert("compile".into(), JsonValue::Bool(false));
                    others.push(it);
                }
            }
        }
    }
    cx.plan.manuscript.extend(others);
    if cx.has_tables {
        cx.plan.issue(ImportIssueKind::Unsupported, "tables", None);
    }
    let labels = merge_labels(DEFAULT_LABELS, &cx.used_labels, &cx.labels);
    let statuses = merge(DEFAULT_STATUSES, &cx.used_statuses, &cx.statuses, status_id);
    cx.plan.labels = Some(labels);
    cx.plan.statuses = Some(statuses);
    Ok(cx.plan)
}

struct Cx<'a, 'p> {
    fs: &'a dyn ProjectFs,
    data: PathBuf,
    plan: Plan,
    labels: Vec<(String, String, Option<Ink>)>,
    statuses: Vec<(String, String)>,
    custom_fields: Vec<CustomFieldMap>,
    keywords: HashMap<String, String>,
    used_labels: Vec<String>,
    used_statuses: Vec<String>,
    has_tables: bool,
    done: u32,
    total: u32,
    progress: Progress<'p>,
}

impl Cx<'_, '_> {
    fn tick(&mut self) {
        self.done = (self.done + 1).min(self.total);
        (self.progress)(ImportStage::Reading, self.done, self.total);
    }

    fn items(&mut self, parent: Node, depth: usize) -> Result<Vec<Item>> {
        if depth > MAX_BINDER_DEPTH {
            return Err(Error::Format {
                path: self.data.clone(),
                message: "binder nested too deeply".into(),
            });
        }
        let mut out = Vec::new();
        if let Some(c) = child(parent, "Children") {
            for item in children(c, "BinderItem") {
                if let Some(it) = self.item(item, depth + 1)? {
                    out.push(it);
                }
            }
        }
        Ok(out)
    }

    fn item(&mut self, node: Node, depth: usize) -> Result<Option<Item>> {
        if depth > MAX_BINDER_DEPTH {
            return Err(Error::Format {
                path: self.data.clone(),
                message: "binder nested too deeply".into(),
            });
        }
        self.tick();
        let title = title_of(node);
        let kind = node.attribute("Type").unwrap_or("Text");
        let uuid = node.attribute("UUID").unwrap_or("");
        let dir = (plain_segment(uuid) && !through_link(self.fs, &self.data, &[uuid]))
            .then(|| self.data.join(uuid));
        if dir.is_none() {
            self.plan.issue(
                ImportIssueKind::Unreadable,
                &title,
                Some(format!("its UUID {uuid:?} is not a plain folder")),
            );
        }
        if !matches!(
            kind,
            "Text" | "Folder" | "DraftFolder" | "ResearchFolder" | "TrashFolder"
        ) {
            if let Some(dir) = &dir {
                self.media(&title, dir);
            }
            return Ok(None);
        }
        let front = self.front(node, &title, dir.as_deref());
        let body = dir
            .as_deref()
            .map(|dir| self.body(&title, dir))
            .unwrap_or_default();
        let kids = self.items(node, depth + 1)?;
        let compile_off = front.extra.get("compile") == Some(&JsonValue::Bool(false));
        let uuid_opt = (!uuid.is_empty()).then(|| uuid.to_string());
        if kids.is_empty() && kind == "Text" {
            return Ok(Some(Item::doc_with_uuid(&title, front, body, uuid_opt)));
        }
        if body.trim().is_empty() {
            return Ok(Some(Item::folder(&title, front, kids)));
        }
        self.plan
            .issue(ImportIssueKind::TextWithChildren, &title, None);
        let mut folder = Front::default();
        if compile_off {
            folder
                .extra
                .insert("compile".into(), JsonValue::Bool(false));
        }
        let mut all = vec![Item::doc_with_uuid(&title, front, body, uuid_opt)];
        all.extend(kids);
        Ok(Some(Item::folder(&title, folder, all)))
    }

    fn media(&mut self, title: &str, dir: &Path) {
        let file = self
            .fs
            .list(dir)
            .unwrap_or_default()
            .into_iter()
            .find(|e| e.is_file && e.name.starts_with("content."));
        let Some(file) = file else {
            self.plan.issue(
                ImportIssueKind::Unreadable,
                title,
                Some("its file is missing".into()),
            );
            return;
        };
        let ext = file.name.rsplit_once('.').and_then(|(_, e)| clean_ext(e));
        let too_large = |plan: &mut Plan, size: u64| {
            plan.issue(
                ImportIssueKind::TooLarge,
                title,
                Some(format!("{} MB", size / 1024 / 1024)),
            )
        };
        if file.size > MAX_INPUT {
            too_large(&mut self.plan, file.size);
            return;
        }
        match read_capped(self.fs, &dir.join(&file.name), MAX_INPUT) {
            Ok(Some(bytes)) => self.plan.research.push(Research {
                title: title.to_string(),
                ext,
                bytes,
            }),
            Ok(None) => too_large(&mut self.plan, MAX_INPUT + 1),
            Err(e) => self
                .plan
                .issue(ImportIssueKind::Unreadable, title, Some(e.to_string())),
        }
    }

    fn small_file(&mut self, title: &str, path: &Path) -> Option<Vec<u8>> {
        match read_capped(self.fs, path, MAX_RTF) {
            Ok(Some(bytes)) => Some(bytes),
            Ok(None) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                self.plan.issue(ImportIssueKind::TooLarge, title, name);
                None
            }
            Err(_) => None,
        }
    }

    fn front(&mut self, node: Node, title: &str, dir: Option<&Path>) -> Front {
        let mut f = Front::default();
        let meta = child(node, "MetaData");
        let get = |name: &str| meta.and_then(|m| child(m, name)).map(text_of);
        if let Some(t) = get("LabelID")
            .and_then(|id| lookup_label(&self.labels, &id))
            .and_then(|title| label_id(&title).map(|id| (id, title)))
        {
            if !self.used_labels.contains(&t.1) {
                self.used_labels.push(t.1);
            }
            f.label = Some(t.0);
        }
        if let Some(meta_node) = meta
            && !self.custom_fields.is_empty()
        {
            extract_doc_custom_meta(meta_node, &self.custom_fields, &mut f.meta);
        }
        if let Some(t) = get("StatusID")
            .and_then(|id| lookup(&self.statuses, &id))
            .and_then(|title| status_id(&title).map(|id| (id, title)))
        {
            if !self.used_statuses.contains(&t.1) {
                self.used_statuses.push(t.1);
            }
            f.status = Some(t.0);
        }
        if get("IncludeInCompile").is_some_and(|v| v.eq_ignore_ascii_case("no")) {
            f.extra.insert("compile".into(), JsonValue::Bool(false));
        }
        if let Some(k) = child(node, "Keywords") {
            for id in children(k, "KeywordID") {
                if let Some(t) = self.keywords.get(&text_of(id)) {
                    f.keywords.push(t.clone());
                }
            }
        }
        if let Some(bytes) = dir.and_then(|d| self.small_file(title, &d.join("synopsis.txt"))) {
            let s = String::from_utf8_lossy(&bytes)
                .trim_start_matches('\u{feff}')
                .replace("\r\n", "\n")
                .trim()
                .to_string();
            if !s.is_empty() {
                f.synopsis = Some(s);
            }
        }
        f
    }

    fn body(&mut self, title: &str, dir: &Path) -> String {
        let dir_there = self.fs.stat(dir).ok().flatten().is_some_and(|e| e.is_dir);
        let content = dir.join("content.rtf");
        let comments = self.comments(title, dir);
        let mut body = String::new();
        let found = match self.fs.is_link(&content) {
            Ok(false) => self.fs.stat(&content),
            Ok(true) => Err(std::io::Error::other("a link, not a file")),
            Err(e) => Err(e),
        };
        match found {
            Ok(Some(e)) if e.size > MAX_RTF => self.plan.issue(
                ImportIssueKind::TooLarge,
                title,
                Some(format!("{} MB", e.size / 1024 / 1024)),
            ),
            Ok(Some(_)) => match read_capped(self.fs, &content, MAX_RTF) {
                Ok(Some(bytes)) => body = self.convert(title, dir, &bytes, &comments),
                Ok(None) => self.plan.issue(
                    ImportIssueKind::TooLarge,
                    title,
                    Some(format!("{} MB", MAX_RTF / 1024 / 1024)),
                ),
                Err(e) => self
                    .plan
                    .issue(ImportIssueKind::Unreadable, title, Some(e.to_string())),
            },
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                self.plan
                    .issue(ImportIssueKind::Unreadable, title, Some(e.to_string()));
            }
            _ if dir_there => self.plan.issue(
                ImportIssueKind::Unreadable,
                title,
                Some("content.rtf is missing".into()),
            ),
            _ => {}
        }
        if let Some(bytes) = self.small_file(title, &dir.join("notes.rtf")) {
            let notes_conv = rtf::to_markdown(&bytes, &HashMap::new(), &mut |_| None);
            if notes_conv.has_table {
                self.has_tables = true;
            }
            let notes: Vec<&str> = notes_conv
                .markdown
                .split("\n\n")
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            if !notes.is_empty() {
                let lead = if body.trim().is_empty() { "" } else { "\n\n" };
                body = format!(
                    "{}{lead}{{>>Notes: {}<<}}\n",
                    body.trim_end(),
                    notes.join("\n")
                );
            }
        }
        body
    }

    fn convert(
        &mut self,
        title: &str,
        dir: &Path,
        bytes: &[u8],
        comments: &HashMap<String, Comment>,
    ) -> String {
        let fs = self.fs;
        let mut issues = Vec::new();
        let images = &mut self.plan.images;
        let out = {
            let mut image = |p: Picture| -> Option<String> {
                let (data, ext) = match p {
                    Picture::Bytes { data, ext } => (data, ext.to_string()),
                    Picture::Attachment(name) => {
                        if !plain_segment(&name) {
                            issues.push((ImportIssueKind::ImageMissing, Some(name)));
                            return None;
                        }
                        let found = read_capped(fs, &dir.join(&name), MAX_INPUT).or_else(|e| {
                            if through_link(fs, dir, &["content.rtfd"]) {
                                return Err(e);
                            }
                            read_capped(fs, &dir.join("content.rtfd").join(&name), MAX_INPUT)
                        });
                        match found {
                            Ok(Some(d)) => {
                                let ext = name
                                    .rsplit_once('.')
                                    .and_then(|(_, e)| clean_ext(e))
                                    .unwrap_or_else(|| "png".into());
                                (d, ext)
                            }
                            Ok(None) => {
                                issues.push((ImportIssueKind::TooLarge, Some(name)));
                                return None;
                            }
                            Err(_) => {
                                issues.push((ImportIssueKind::ImageMissing, Some(name)));
                                return None;
                            }
                        }
                    }
                };
                match images.add(&format!("{title}.{ext}"), &data) {
                    Ok(file) => Some(asset_image("", &file)),
                    Err(e) => {
                        issues.push((ImportIssueKind::ImageUnsupported, Some(error_text(&e))));
                        None
                    }
                }
            };
            rtf::to_markdown(bytes, comments, &mut image)
        };
        if out.has_table {
            self.has_tables = true;
        }
        for (kind, detail) in out.issues.into_iter().chain(issues) {
            self.plan.issue(kind, title, detail);
        }
        out.markdown
    }

    fn comments(&mut self, title: &str, dir: &Path) -> HashMap<String, Comment> {
        let mut out = HashMap::new();
        let Some(raw) = self.small_file(title, &dir.join("content.comments")) else {
            return out;
        };
        let text = String::from_utf8_lossy(&raw);
        let text = text.trim_start_matches('\u{feff}');
        if !check_xml_depth(text, MAX_XML_DEPTH) {
            return out;
        }
        let Ok(doc) = Document::parse(text) else {
            return out;
        };
        for c in doc.descendants().filter(|n| n.has_tag_name("Comment")) {
            if let Some(id) = c.attribute("ID") {
                let footnote = c
                    .attribute("Footnote")
                    .is_some_and(|v| v.eq_ignore_ascii_case("yes"));
                let rtf: String = c
                    .descendants()
                    .filter(|n| n.is_text())
                    .filter_map(|n| n.text())
                    .collect();
                out.insert(
                    id.to_uppercase(),
                    Comment {
                        footnote,
                        rtf: rtf.into_bytes(),
                    },
                );
            }
        }
        out
    }
}

fn unsupported(cx: &mut Cx, root: Node) {
    let bookmarks = root.descendants().any(|n| {
        (n.has_tag_name("ProjectBookmarks") || n.has_tag_name("Bookmarks"))
            && n.children().any(|c| c.is_element())
    });
    if bookmarks {
        cx.plan
            .issue(ImportIssueKind::Unsupported, "bookmarks", None);
    }
}

fn error_text(e: &Error) -> String {
    match e {
        Error::Invalid(m) => m.clone(),
        other => other.to_string(),
    }
}

pub(super) fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.has_tag_name(name))
}

pub(super) fn children<'a, 'i>(
    n: Node<'a, 'i>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(move |c| c.has_tag_name(name))
}

pub(super) fn text_of(n: Node) -> String {
    n.descendants()
        .filter(|d| d.is_text())
        .filter_map(|d| d.text())
        .collect::<String>()
        .trim()
        .to_string()
}

fn title_of(n: Node) -> String {
    let t = child(n, "Title").map(text_of).unwrap_or_default();
    if t.is_empty() { "Untitled".into() } else { t }
}

fn label_tags(list: Option<Node>) -> Vec<(String, String, Option<Ink>)> {
    list.map(|l| {
        children(l, "Label")
            .filter_map(|n| {
                Some((
                    n.attribute("ID")?.to_string(),
                    text_of(n),
                    n.attribute("Color").and_then(parse_rgb_ink),
                ))
            })
            .collect()
    })
    .unwrap_or_default()
}

fn lookup_label(list: &[(String, String, Option<Ink>)], id: &str) -> Option<String> {
    if id == "-1" {
        return None;
    }
    list.iter()
        .find(|(i, _, _)| i == id)
        .map(|(_, t, _)| t.clone())
}

fn tags(list: Option<Node>, name: &'static str) -> Vec<(String, String)> {
    list.map(|l| {
        children(l, name)
            .filter_map(|n| Some((n.attribute("ID")?.to_string(), text_of(n))))
            .collect()
    })
    .unwrap_or_default()
}

fn lookup(list: &[(String, String)], id: &str) -> Option<String> {
    if id == "-1" {
        return None;
    }
    list.iter().find(|(i, _)| i == id).map(|(_, t)| t.clone())
}

fn tag_slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

pub fn label_id(title: &str) -> Option<String> {
    let s = tag_slug(title);
    (!s.is_empty() && s != "no-label").then_some(s)
}

pub fn status_id(title: &str) -> Option<String> {
    let s = tag_slug(title);
    let id = match s.as_str() {
        "" | "no-status" => return None,
        "to-do" => "todo",
        "first-draft" => "draft",
        "revised-draft" => "revised",
        "final-draft" | "final" | "done" => "done",
        other => other,
    };
    Some(id.to_string())
}

fn merge_labels(
    defaults: &[&str],
    used: &[String],
    defined: &[(String, String, Option<Ink>)],
) -> Vec<TagEntry> {
    let mut color_by_id: HashMap<String, Ink> = HashMap::new();
    for (_, title, color) in defined {
        if let (Some(id), Some(ink)) = (label_id(title), *color) {
            color_by_id.entry(id).or_insert(ink);
        }
    }
    let mut out: Vec<TagEntry> = defaults
        .iter()
        .map(|d| {
            if let Some(ink) = color_by_id.get(*d) {
                TagEntry::Def {
                    id: (*d).to_string(),
                    name: None,
                    color: Some(ink_name(*ink).to_owned()),
                    extra: Default::default(),
                }
            } else {
                TagEntry::Id((*d).to_string())
            }
        })
        .collect();
    let mut ids: Vec<String> = defaults.iter().map(|d| d.to_string()).collect();
    for (_, title, color) in defined {
        if !used.contains(title) {
            continue;
        }
        let Some(id) = label_id(title) else {
            continue;
        };
        if ids.contains(&id) {
            continue;
        }
        ids.push(id.clone());
        out.push(TagEntry::Def {
            id,
            name: Some(title.clone()),
            color: color.map(|c| ink_name(c).to_owned()),
            extra: Default::default(),
        });
    }
    out
}

fn merge(
    defaults: &[&str],
    used: &[String],
    defined: &[(String, String)],
    to_id: fn(&str) -> Option<String>,
) -> Vec<TagEntry> {
    let mut out: Vec<TagEntry> = defaults
        .iter()
        .map(|d| TagEntry::Id(d.to_string()))
        .collect();
    let mut ids: Vec<String> = defaults.iter().map(|d| d.to_string()).collect();
    for (_, title) in defined {
        if !used.contains(title) {
            continue;
        }
        let Some(id) = to_id(title) else {
            continue;
        };
        if ids.contains(&id) {
            continue;
        }
        ids.push(id.clone());
        out.push(TagEntry::Def {
            id,
            name: Some(title.clone()),
            color: None,
            extra: Default::default(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_statuses_by_title() {
        assert_eq!(label_id("Scene").as_deref(), Some("scene"));
        assert_eq!(label_id("No Label"), None);
        assert_eq!(label_id("Flashback").as_deref(), Some("flashback"));
        assert_eq!(status_id("To Do").as_deref(), Some("todo"));
        assert_eq!(status_id("First Draft").as_deref(), Some("draft"));
        assert_eq!(status_id("Revised Draft").as_deref(), Some("revised"));
        for done in ["Final Draft", "Final", "Done"] {
            assert_eq!(status_id(done).as_deref(), Some("done"));
        }
        assert_eq!(status_id("No Status"), None);
        assert_eq!(status_id("Needs Work").as_deref(), Some("needs-work"));
    }
}
