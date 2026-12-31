use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::Value as JsonValue;

use super::naming::{stem_for_title, unique_name};
use super::templates::{TEMPLATES_DIR, Template, fill, for_kind};
use super::{Inner, Project, clean_title, frontmatter};
use crate::codex::kinds::KindRef;
use crate::codex::matcher::{Matcher, Source, Utf16, patterns};
use crate::codex::{
    self, ENTRY_ORDER, EntryYaml, aliases_line, clean_portrait, clean_portrait_focus,
    clean_summary, kind_name, kind_of_path, name_line, portrait_focus_line, read_aliases,
    read_portrait_focus,
};
use crate::model::{
    Alias, CodexCreated, CodexEntry, CodexKind, CodexPatch, CodexPattern, FamilyLink,
    GeneratedName, Mention, MentionsUpdated, NamePartKind, NodeKind, TemplateFor, TemplateInfo,
};
use crate::store::{DocEntry, Node, NodeData};
use crate::watch::CoreEvent;
use crate::{Error, Result, log};

type DocMentions = HashMap<String, (u32, u32, u32)>;

pub struct CodexState {
    pub entries: Vec<CodexEntry>,
    stamp: Vec<(String, String, Vec<u8>)>,
    pub(super) rescans: u64,
    seen: Vec<CodexEntry>,
    matcher: Matcher,
    index: HashMap<String, (String, DocMentions)>,
    stale: bool,
    dirty: BTreeSet<String>,
    changed: Option<Vec<CodexEntry>>,
}

impl Default for CodexState {
    fn default() -> Self {
        CodexState {
            entries: Vec::new(),
            stamp: Vec::new(),
            rescans: 0,
            seen: Vec::new(),
            matcher: Matcher::new(Vec::new()),
            index: HashMap::new(),
            stale: true,
            dirty: BTreeSet::new(),
            changed: None,
        }
    }
}

fn match_body(m: &Matcher, body: &str) -> DocMentions {
    let masked = crate::critic::mask(body);
    let mut out = DocMentions::new();
    let mut conv = Utf16::default();
    if !masked.contains('{') {
        for h in m.find(&masked) {
            let entry = &m.patterns[h.pattern].entry_id;
            match out.get_mut(entry) {
                Some(c) => c.0 += 1,
                None => {
                    let (s, e) = (conv.at(&masked, h.start), conv.at(&masked, h.end));
                    out.insert(entry.clone(), (1, s, e));
                }
            }
        }
        return out;
    }
    let proj = crate::furigana::project_base_only(&masked);
    for h in m.find(&proj.text) {
        let Some(orig) = proj.orig_range(h.start, h.end) else {
            continue;
        };
        let entry = &m.patterns[h.pattern].entry_id;
        match out.get_mut(entry) {
            Some(c) => c.0 += 1,
            None => {
                let (s, e) = (conv.at(&masked, orig.start), conv.at(&masked, orig.end));
                out.insert(entry.clone(), (1, s, e));
            }
        }
    }
    out
}

fn changed_counts(old: &DocMentions, new: &DocMentions, into: &mut BTreeSet<String>) {
    for (k, v) in old {
        if new.get(k).map(|n| n.0) != Some(v.0) {
            into.insert(k.clone());
        }
    }
    for k in new.keys() {
        if !old.contains_key(k) {
            into.insert(k.clone());
        }
    }
}

fn entry_stamp(store: &crate::store::DocStore) -> Vec<(&str, &str, &[u8])> {
    let mut out: Vec<(&str, &str, &[u8])> = store
        .nodes
        .values()
        .filter(|n| !n.in_trash && kind_of_path(&n.path).is_some())
        .filter_map(|n| match &n.data {
            NodeData::Doc(d) => Some((n.id.as_str(), n.path.as_str(), d.prefix.as_slice())),
            NodeData::Folder { .. } => None,
        })
        .collect();
    out.sort_unstable_by_key(|e| e.0);
    out
}

pub(crate) fn manuscript_docs(store: &crate::store::DocStore) -> Vec<&str> {
    fn walk<'a>(s: &'a crate::store::DocStore, id: &str, out: &mut Vec<&'a str>) {
        let Some(n) = s.nodes.get(id) else {
            return;
        };
        match n.data {
            NodeData::Doc(_) => out.push(&n.id),
            NodeData::Folder { .. } => n.children.iter().for_each(|c| walk(s, c, out)),
        }
    }
    let mut out = Vec::new();
    walk(store, &store.manuscript, &mut out);
    out
}

pub(super) fn entry_kind(node: &Node) -> Option<CodexKind> {
    if node.kind() != NodeKind::Doc {
        return None;
    }
    match node.in_trash {
        false => kind_of_path(&node.path),
        true => node
            .front()
            .trashed_from
            .as_deref()
            .and_then(codex::kind_of_folder_id),
    }
}

pub(super) fn is_entry(node: &Node) -> bool {
    entry_kind(node).is_some()
}

pub(super) fn is_codex_node(node: &Node) -> bool {
    is_entry(node) || (node.kind() == NodeKind::Folder && codex::is_codex_path(&node.path))
}

fn clean_aliases(aliases: &[Alias]) -> Result<Vec<Alias>> {
    aliases
        .iter()
        .map(|a| {
            let text = a.text.trim();
            if text.is_empty() {
                return Err(Error::Invalid("an alias is blank".into()));
            }
            Ok(Alias {
                text: text.to_string(),
                ..a.clone()
            })
        })
        .collect()
}

pub fn name_aliases(name: &GeneratedName, title: &str) -> Vec<Alias> {
    let rank = |k: NamePartKind| u8::from(k == NamePartKind::Family);
    let mut parts: Vec<_> = name
        .parts
        .iter()
        .filter(|p| p.kind != NamePartKind::Patronym)
        .collect();
    parts.sort_by_key(|p| rank(p.kind));
    let mut out: Vec<Alias> = Vec::new();
    for p in parts {
        let text = p.text.trim();
        if text == title || text.chars().count() < 2 || out.iter().any(|a| a.text == text) {
            continue;
        }
        out.push(Alias {
            text: text.to_string(),
            case: crate::model::AliasCase::Auto,
            disabled: false,
        });
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setup {
    None,
    FirstUse,
    LoreSheet,
}

impl Inner {
    pub(super) fn read_entries(&self) -> (Vec<CodexEntry>, Vec<String>) {
        let mut warn = Vec::new();
        let mut list: Vec<CodexEntry> = self
            .store
            .nodes
            .values()
            .filter(|n| !n.in_trash && n.kind() == NodeKind::Doc)
            .filter_map(|n| {
                let kind = KindRef::of_path(&n.path)?;
                let path =
                    unicode_normalization::UnicodeNormalization::nfc(n.path.as_str()).collect();
                Some(codex::entry(
                    &n.id,
                    kind.kind(),
                    kind.custom().map(str::to_string),
                    n.title(),
                    path,
                    n.front(),
                    &mut warn,
                ))
            })
            .collect();
        codex::sort_entries(&mut list, &self.custom_kinds());
        (list, warn)
    }

    pub(crate) fn sync_codex(&mut self, announce: bool) {
        self.sync_entries(announce);
        self.sync_index();
    }

    pub(super) fn sync_codex_doc(&mut self, id: &str, announce: bool) {
        let Some(node) = self.store.nodes.get(id) else {
            return self.sync_codex(announce);
        };
        let NodeData::Doc(doc) = &node.data else {
            return self.sync_codex(announce);
        };
        if node.in_trash || kind_of_path(&node.path).is_some() {
            self.sync_entries(announce);
            if self.codex.stale {
                self.sync_index();
            }
            return;
        }
        if self.codex.stale {
            return self.sync_index();
        }
        let st = &mut self.codex;
        if st.index.get(id).is_some_and(|(h, _)| *h == doc.hash) {
            return;
        }
        let new = match_body(&st.matcher, &doc.body);
        if let Some((old_hash, old_mentions)) = st.index.get_mut(id) {
            changed_counts(old_mentions, &new, &mut st.dirty);
            *old_hash = doc.hash.clone();
            *old_mentions = new;
        } else {
            for k in new.keys() {
                st.dirty.insert(k.clone());
            }
            st.index.insert(id.to_string(), (doc.hash.clone(), new));
        }
    }

    fn sync_entries(&mut self, announce: bool) {
        let stamp = entry_stamp(&self.store);
        let same = stamp.len() == self.codex.stamp.len()
            && stamp
                .iter()
                .zip(&self.codex.stamp)
                .all(|(a, b)| a.0 == b.0 && a.1 == b.1 && a.2 == b.2.as_slice());
        if !same {
            self.codex.stamp = stamp
                .into_iter()
                .map(|(id, path, front)| (id.to_string(), path.to_string(), front.to_vec()))
                .collect();
            self.read_codex();
        }
        if self.codex.entries != self.codex.seen {
            if announce {
                self.codex.changed = Some(self.codex.entries.clone());
            }
            self.codex.seen = self.codex.entries.clone();
        }
    }

    fn read_codex(&mut self) {
        let (list, warn) = self.read_entries();
        if list != self.codex.entries {
            if self.disk.kalem_sync {
                if !warn.is_empty() {
                    log(&format!("{} Codex reading warnings", warn.len()));
                }
            } else {
                warn.iter().for_each(|w| log(w));
            }
            let pats = patterns(list.iter().map(|e| Source {
                id: &e.id,
                title: &e.title,
                aliases: &e.aliases,
                link: e.link,
            }));
            if pats != self.codex.matcher.patterns {
                self.codex.matcher = Matcher::new(pats);
                self.codex.stale = true;
            }
            self.codex.entries = list;
        }
    }

    fn sync_index(&mut self) {
        let stale = std::mem::take(&mut self.codex.stale);
        let docs = manuscript_docs(&self.store);
        let live: HashSet<&str> = docs.iter().copied().collect();
        let st = &mut self.codex;
        for id in &docs {
            let NodeData::Doc(doc) = &self.store.nodes[*id].data else {
                continue;
            };
            if !stale && st.index.get(*id).is_some_and(|(h, _)| *h == doc.hash) {
                continue;
            }
            let new = match_body(&st.matcher, &doc.body);
            if let Some((old_hash, old_mentions)) = st.index.get_mut(*id) {
                changed_counts(old_mentions, &new, &mut st.dirty);
                *old_hash = doc.hash.clone();
                *old_mentions = new;
            } else {
                for k in new.keys() {
                    st.dirty.insert(k.clone());
                }
                st.index.insert((*id).to_string(), (doc.hash.clone(), new));
            }
        }
        let gone: Vec<String> = st
            .index
            .keys()
            .filter(|k| !live.contains(k.as_str()))
            .cloned()
            .collect();
        for id in gone {
            if let Some((_, old)) = st.index.remove(&id) {
                changed_counts(&old, &DocMentions::new(), &mut st.dirty);
            }
        }
    }

    pub(super) fn take_codex_events(&mut self) -> Vec<CoreEvent> {
        let mut out = Vec::new();
        if let Some(list) = self.codex.changed.take() {
            out.push(CoreEvent::Codex(list));
        }
        if !self.codex.dirty.is_empty() {
            let entries = std::mem::take(&mut self.codex.dirty).into_iter().collect();
            out.push(CoreEvent::Mentions(MentionsUpdated { entries }));
        }
        out
    }

    fn live_entry(&self, id: &str) -> Result<(KindRef, &Node)> {
        let node = self.store.get(id)?;
        match (node.kind(), node.in_trash, KindRef::of_path(&node.path)) {
            (NodeKind::Doc, false, Some(kind)) => Ok((kind, node)),
            _ => Err(Error::Invalid(format!("{id} is not a Codex entry"))),
        }
    }

    pub(crate) fn ensure_dir(&mut self, dir: &str) -> Result<()> {
        if self.disk.stat(dir)?.is_none() {
            self.disk.mkdir(dir)?;
        }
        Ok(())
    }

    pub(super) fn known_kind(&self, kind: CodexKind, custom: Option<&str>) -> Result<KindRef> {
        let k = KindRef::of(kind, custom).ok_or_else(|| {
            Error::Invalid("kind_unknown: a custom kind needs its id, a built-in none".into())
        })?;
        if let KindRef::Custom(id) = &k
            && !self.custom_kinds().iter().any(|d| &d.id == id)
        {
            return Err(Error::Invalid(format!(
                "kind_unknown: no Codex kind `{id}`"
            )));
        }
        Ok(k)
    }

    pub(crate) fn codex_entry(&self, id: &str) -> Result<CodexEntry> {
        self.codex
            .entries
            .iter()
            .find(|e| e.id == id)
            .cloned()
            .ok_or_else(|| Error::NotFound(id.to_string()))
    }

    fn entry_template(
        &self,
        kind: &KindRef,
        template: Option<&str>,
    ) -> Result<(Option<Template>, Setup)> {
        if let KindRef::Custom(id) = kind {
            let mine = |t: &Template| {
                t.info.for_kind == TemplateFor::Custom && t.info.custom_kind.as_deref() == Some(id)
            };
            let t = match template {
                Some("") => None,
                Some(tid) => {
                    let t = self.template(tid)?;
                    if !mine(&t) {
                        return Err(Error::Invalid(format!(
                            "{tid} is not a template for the {id} kind"
                        )));
                    }
                    Some(t)
                }
                None => match self.has_templates_dir()? {
                    true => self
                        .template(&format!("{TEMPLATES_DIR}/{id}.md"))
                        .ok()
                        .filter(mine),
                    false => None,
                },
            };
            return Ok((t, Setup::None));
        }
        let kind = kind.kind();
        let has_dir = self.has_templates_dir()?;
        if template.is_none()
            && has_dir
            && kind == CodexKind::Lore
            && !self
                .templates()?
                .iter()
                .any(|t| t.info.for_kind == for_kind(kind))
        {
            let t = self.template(&format!("builtin:{}", kind_name(kind)))?;
            return Ok((Some(t), Setup::LoreSheet));
        }
        let t = match template {
            Some("") => None,
            Some(id) => {
                let t = self.template(id)?;
                if t.info.for_kind != for_kind(kind) {
                    return Err(Error::Invalid(format!(
                        "{id} is not a {} template",
                        kind_name(kind)
                    )));
                }
                Some(t)
            }
            None if !has_dir => Some(self.template(&format!("builtin:{}", kind_name(kind)))?),
            None => {
                let own = format!("{TEMPLATES_DIR}/{}.md", kind_name(kind));
                self.template(&own)
                    .ok()
                    .filter(|t| t.info.for_kind == for_kind(kind))
            }
        };
        Ok((
            t,
            if has_dir {
                Setup::None
            } else {
                Setup::FirstUse
            },
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn codex_create(
        &mut self,
        kind: KindRef,
        title: &str,
        aliases: &[Alias],
        template: Option<&str>,
        name: Option<&GeneratedName>,
        family: &[FamilyLink],
        id: Option<&str>,
    ) -> Result<String> {
        let title = clean_title(title)?;
        let mut aliases = clean_aliases(aliases)?;
        let (template, setup) = self.entry_template(&kind, template)?;
        let empty = Front::default();
        let front = template.as_ref().map_or(&empty, |t| &t.front);
        let mut warn = Vec::new();
        for a in read_aliases(front.extra.get("aliases"), &mut warn) {
            if !aliases.iter().any(|b| b.text == a.text) {
                aliases.push(a);
            }
        }
        let id = match id {
            Some(id) => id.to_string(),
            None => super::ids::new_id(|s| self.store.nodes.contains_key(s)),
        };
        let all = serde_json::to_value(front).unwrap_or_default();
        let skip = [
            "id",
            "title",
            "template_for",
            "trashed_from",
            "kind",
            "aliases",
            "summary",
            "tint",
            "portrait",
            "portrait_focus",
            "link",
            "name",
            "family",
            "meta",
        ];
        let rest: Vec<(String, JsonValue)> = template
            .iter()
            .flat_map(|t| &t.keys)
            .filter(|k| !skip.contains(&k.as_str()))
            .filter_map(|k| Some((k.clone(), all.get(k)?.clone())))
            .collect();
        let yaml = EntryYaml {
            id: &id,
            title: &title,
            kind: kind.kind(),
            aliases: aliases_line(&aliases),
            summary: front.extra.get("summary"),
            tint: front.extra.get("tint"),
            portrait: front.extra.get("portrait"),
            portrait_focus: read_portrait_focus(front.extra.get("portrait_focus"))
                .map(portrait_focus_line),
            link: (front.extra.get("link").and_then(JsonValue::as_bool) == Some(false))
                .then(|| "link: false".to_string()),
            family: codex::family_line(family),
            name: match name {
                Some(n) => Some(name_line(n)),
                None => front.extra.get("name").map(|v| {
                    codex::key_yaml("name", v)
                        .trim_end_matches('\n')
                        .to_string()
                }),
            },
            meta: &front.meta,
            rest,
        }
        .render();
        let body = template
            .as_ref()
            .map_or(String::new(), |t| fill(&t.body, &title, &self.today()));
        let file = [frontmatter::block(&yaml), body.into_bytes()].concat();
        let (split, parsed) = frontmatter::parse(&file)
            .map_err(|m| Error::Invalid(format!("the new entry doesn't parse: {m}")))?;
        let prefix = split.prefix.to_vec();
        let body = String::from_utf8_lossy(split.body).into_owned();

        match setup {
            Setup::None => {}
            Setup::FirstUse => self.ensure_templates()?,
            Setup::LoreSheet => {
                self.add_lore_sheet()?;
            }
        }
        let dir = kind.folder();
        self.ensure_dir(&dir)?;
        let name = unique_name(&stem_for_title(&title), ".md", &self.disk.names(&dir)?);
        let path = format!("{dir}/{name}");
        self.disk.write(&path, &file)?;
        let fid = kind.folder_id();
        let node = Node {
            id: id.clone(),
            path,
            parent: Some(fid.clone()),
            in_trash: false,
            children: Vec::new(),
            data: NodeData::Doc(DocEntry::new(prefix, parsed, body)),
        };
        self.store.nodes.insert(id.clone(), node);
        if let Some(f) = self.store.nodes.get_mut(&fid) {
            f.children.push(id.clone());
        }
        self.rescan();
        Ok(id)
    }

    pub(super) fn codex_set(&mut self, id: &str, patch: &CodexPatch) -> Result<CodexEntry> {
        self.codex_set_with(id, patch, true)
    }

    pub(super) fn codex_set_with(
        &mut self,
        id: &str,
        patch: &CodexPatch,
        settle: bool,
    ) -> Result<CodexEntry> {
        let (kind_ref, node) = self.live_entry(id)?;
        let path = node.path.clone();
        let new_aliases = patch.aliases.as_deref().map(clean_aliases).transpose()?;
        let new_ref = match (patch.kind, patch.custom_kind.as_deref()) {
            (None, None) => kind_ref.clone(),
            (None, Some(_)) => {
                return Err(Error::Invalid(
                    "kind_unknown: `custom_kind` without `kind`".into(),
                ));
            }
            (Some(k), c) => self.known_kind(k, c)?,
        };
        let kind = kind_ref.kind();
        let bytes = self.disk.read(&path)?;
        let (s, front) = frontmatter::parse(&bytes).map_err(|m| self.disk.format_err(&path, m))?;
        let mut warn = Vec::new();
        let old = codex::entry(
            id,
            kind,
            None,
            String::new(),
            String::new(),
            &front,
            &mut warn,
        );
        let new_kind = new_ref.kind();
        let aliases = new_aliases.unwrap_or_else(|| old.aliases.clone());
        let summary = match &patch.summary {
            Some(v) => v.as_deref().and_then(clean_summary),
            None => old.summary.clone(),
        };
        let tint = patch.tint.unwrap_or(old.tint);
        let portrait = match &patch.portrait {
            Some(Some(p)) => clean_portrait(p)?,
            Some(None) => None,
            None => old.portrait.clone(),
        };
        let portrait_focus = match &patch.portrait_focus {
            Some(Some(f)) => {
                let cleaned = clean_portrait_focus(*f)?;
                portrait.as_ref().map(|_| cleaned)
            }
            Some(None) => None,
            None => portrait.as_ref().and(old.portrait_focus),
        };
        let link = patch.link.unwrap_or(old.link);

        let mut edits: Vec<(&str, Option<String>)> = Vec::new();
        if aliases != old.aliases {
            edits.push(("aliases", aliases_line(&aliases)));
        }
        if summary != old.summary {
            let line = summary
                .as_ref()
                .map(|s| codex::key_yaml("summary", &JsonValue::from(s.as_str())));
            edits.push((
                "summary",
                line.map(|l| l.trim_end_matches('\n').to_string()),
            ));
        }
        if tint != old.tint {
            let ink = tint.map(|t| serde_json::to_value(t).unwrap_or_default());
            edits.push((
                "tint",
                ink.and_then(|v| v.as_str().map(|s| format!("tint: {s}"))),
            ));
        }
        if portrait != old.portrait {
            let line = portrait
                .as_ref()
                .map(|p| codex::key_yaml("portrait", &JsonValue::from(p.as_str())));
            edits.push((
                "portrait",
                line.map(|l| l.trim_end_matches('\n').to_string()),
            ));
        }
        if portrait_focus != old.portrait_focus {
            edits.push(("portrait_focus", portrait_focus.map(portrait_focus_line)));
        }
        if link != old.link {
            edits.push(("link", (!link).then(|| "link: false".to_string())));
        }
        if new_kind != kind {
            edits.push(("kind", Some(format!("kind: {}", kind_name(new_kind)))));
        }
        if !edits.is_empty() {
            let others = |f: &Front| {
                let mut f = f.clone();
                for k in [
                    "aliases",
                    "summary",
                    "tint",
                    "portrait",
                    "portrait_focus",
                    "kind",
                    "link",
                ] {
                    f.extra.remove(k);
                }
                f
            };
            let intended = |out: &Vec<u8>| {
                frontmatter::parse(out).is_ok_and(|(_, f)| {
                    let e = codex::entry(
                        id,
                        kind,
                        None,
                        String::new(),
                        String::new(),
                        &f,
                        &mut Vec::new(),
                    );
                    let kind_line = f.extra.get("kind").and_then(JsonValue::as_str);
                    e.aliases == aliases
                        && e.summary == summary
                        && e.tint == tint
                        && e.portrait == portrait
                        && e.portrait_focus == portrait_focus
                        && e.link == link
                        && (new_kind == kind || kind_line == Some(kind_name(new_kind)))
                        && others(&f) == others(&front)
                })
            };
            let out = edit_entry_lines(&bytes, &edits)
                .filter(intended)
                .unwrap_or_else(|| {
                    log(&format!("{path}: frontmatter re-serialised"));
                    let mut f = front.clone();
                    let set = |f: &mut Front, k: &str, v: Option<JsonValue>| match v {
                        Some(v) => {
                            f.extra.insert(k.into(), v);
                        }
                        None => {
                            f.extra.remove(k);
                        }
                    };
                    let alias_json = aliases_line(&aliases).and_then(|l| {
                        super::format::from_yaml::<HashMap<String, JsonValue>>(l.as_bytes())
                            .ok()?
                            .remove("aliases")
                    });
                    set(&mut f, "aliases", alias_json);
                    set(&mut f, "summary", summary.clone().map(JsonValue::from));
                    set(
                        &mut f,
                        "tint",
                        tint.map(|t| serde_json::to_value(t).unwrap_or_default()),
                    );
                    set(&mut f, "portrait", portrait.clone().map(JsonValue::from));
                    set(
                        &mut f,
                        "portrait_focus",
                        portrait_focus.map(|[x, y]| serde_json::json!([x, y])),
                    );
                    set(&mut f, "kind", Some(kind_name(new_kind).into()));
                    set(&mut f, "link", (!link).then_some(JsonValue::Bool(false)));
                    let title = node_title(&path);
                    [codex::entry_block(&f, new_kind, &title), s.body.to_vec()].concat()
                });
            if out != bytes {
                self.disk.write(&path, &out)?;
            }
        }
        if new_ref != kind_ref {
            let dir = new_ref.folder();
            self.ensure_dir(&dir)?;
            let name = path.rsplit('/').next().unwrap_or(&path);
            let stem = name.strip_suffix(".md").unwrap_or(name);
            let to = format!(
                "{dir}/{}",
                unique_name(stem, ".md", &self.disk.names(&dir)?)
            );
            self.disk.rename(&path, &to)?;
            let fid = new_ref.folder_id();
            self.store.relocate(id, &to, false);
            self.store.reparent(id, Some(&fid));
            if let Some(f) = self.store.nodes.get_mut(&fid) {
                f.children.push(id.to_string());
            }
            if !settle {
                return Ok(old);
            }
            self.rescan();
        } else {
            self.refresh(id)?;
        }
        self.sync_codex(false);
        self.codex_entry(id)
    }

    pub(super) fn mentions(&self, entry_id: &str) -> Result<Vec<Mention>> {
        self.codex_entry(entry_id)?;
        let mut out = Vec::new();
        for doc in manuscript_docs(&self.store) {
            let Some((count, s, e)) = self.codex.index.get(doc).and_then(|(_, m)| m.get(entry_id))
            else {
                continue;
            };
            let node = &self.store.nodes[doc];
            out.push(Mention {
                doc: doc.to_string(),
                title: node.title(),
                path: unicode_normalization::UnicodeNormalization::nfc(node.path.as_str())
                    .collect(),
                count: *count,
                first_start: *s,
                first_end: *e,
            });
        }
        Ok(out)
    }

    pub(super) fn doc_mentions_any(&self, id: &str, entries: &[String]) -> bool {
        self.codex
            .index
            .get(id)
            .is_some_and(|(_, m)| entries.iter().any(|e| m.contains_key(e.trim())))
    }
}

use super::format::Front;

fn node_title(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name).to_string()
}

pub(super) fn edit_entry_lines(file: &[u8], edits: &[(&str, Option<String>)]) -> Option<Vec<u8>> {
    let s = frontmatter::split_doc(file);
    if !s.has_frontmatter {
        return None;
    }
    let bom = if file.starts_with(b"\xEF\xBB\xBF") {
        3
    } else {
        0
    };
    let start = bom + 3 + s.newline.len();
    let yaml = std::str::from_utf8(s.yaml).ok()?;
    let mut lines: Vec<String> = yaml.split_inclusive('\n').map(str::to_string).collect();
    for (key, line) in edits {
        frontmatter::set_top_line(&mut lines, s.newline, key, line.clone(), ENTRY_ORDER)?;
    }
    let mut out = file[..start].to_vec();
    out.extend_from_slice(lines.concat().as_bytes());
    out.extend_from_slice(&file[start + s.yaml.len()..]);
    Some(out)
}

impl Project {
    pub fn codex_list(&self) -> Result<Vec<CodexEntry>> {
        Ok(self.lock().codex.entries.clone())
    }

    pub fn codex_create(
        &mut self,
        kind: CodexKind,
        title: &str,
        aliases: &[Alias],
        template: Option<&str>,
    ) -> Result<CodexCreated> {
        self.codex_create_of(kind, None, title, aliases, template)
    }

    pub fn codex_create_of(
        &mut self,
        kind: CodexKind,
        custom_kind: Option<&str>,
        title: &str,
        aliases: &[Alias],
        template: Option<&str>,
    ) -> Result<CodexCreated> {
        self.run(false, |g| {
            let kind = g.known_kind(kind, custom_kind)?;
            let id = g.codex_create(kind, title, aliases, template, None, &[], None)?;
            g.sync_codex(false);
            Ok(CodexCreated {
                id,
                entries: g.codex.entries.clone(),
            })
        })
    }

    pub fn codex_set(&mut self, id: &str, patch: &CodexPatch) -> Result<CodexEntry> {
        self.run(false, |g| g.codex_set(id, patch))
    }

    pub fn codex_from_name(&mut self, name: &GeneratedName) -> Result<CodexCreated> {
        self.run(false, |g| {
            let title = clean_title(&name.display)?;
            let aliases = name_aliases(name, &title);
            let id = g.codex_create(
                KindRef::Builtin(CodexKind::Character),
                &title,
                &aliases,
                None,
                Some(name),
                &[],
                None,
            )?;
            g.sync_codex(false);
            Ok(CodexCreated {
                id,
                entries: g.codex.entries.clone(),
            })
        })
    }

    pub fn codex_patterns(&self) -> Result<Vec<CodexPattern>> {
        Ok(self.lock().codex.matcher.patterns.clone())
    }

    pub fn mentions(&self, entry_id: &str) -> Result<Vec<Mention>> {
        self.lock().mentions(entry_id)
    }

    #[cfg(test)]
    pub fn rebuild_mentions_index(&self) {
        let mut g = self.lock();
        g.codex.stale = true;
        g.sync_codex(false);
    }

    pub fn templates_list(&self) -> Result<Vec<TemplateInfo>> {
        self.lock().templates_list()
    }

    pub fn template_save(&mut self, from: &str, title: &str) -> Result<Vec<TemplateInfo>> {
        self.run(true, |g| g.template_save(from, title))
    }
}
