use std::collections::{BTreeMap, HashMap};

use regex::{Regex, RegexBuilder};
use serde::Serialize;
use serde_json::{Map, Value as JsonValue};

use super::format::{self, Flow, scalar_text};
use super::{Inner, Project, ids};
use crate::model::{Collection, CollectionKind, CollectionSaved, Ink, SmartQuery, TextScope};
use crate::store::{DocStore, NodeData};
use crate::{Error, Result, log};

pub const COLLECTIONS_FILE: &str = "collections.yaml";

#[derive(Debug, Clone, PartialEq)]
enum Entry {
    Known(Box<Stored>),
    Skipped(JsonValue),
}

#[derive(Debug, Clone, PartialEq)]
struct Stored {
    collection: Collection,
    read: Collection,
    extra: Map<String, JsonValue>,
    query_extra: Map<String, JsonValue>,
    scope_extra: Vec<JsonValue>,
    color_raw: Option<JsonValue>,
}

impl Entry {
    fn collection(&self) -> Option<&Collection> {
        match self {
            Entry::Known(s) => Some(&s.collection),
            Entry::Skipped(_) => None,
        }
    }

    fn id(&self) -> Option<String> {
        match self {
            Entry::Known(s) => Some(s.collection.id.clone()),
            Entry::Skipped(v) => v.get("id").and_then(scalar_text),
        }
    }
}

#[derive(Clone, Copy)]
enum Edit {
    Replace(usize),
    Append,
    Remove(usize),
}

impl Project {
    pub fn collections_list(&self) -> Result<Vec<Collection>> {
        self.lock().collections_list()
    }

    pub fn collection_save(&mut self, collection: &Collection) -> Result<CollectionSaved> {
        self.lock().collection_save(collection)
    }

    pub fn collection_delete(&mut self, id: &str) -> Result<Vec<Collection>> {
        self.lock().collection_delete(id)
    }

    pub fn collection_eval(&self, id: &str) -> Result<Vec<String>> {
        self.lock().collection_docs(id)
    }

    pub fn collection_preview(&self, query: &SmartQuery) -> Result<Vec<String>> {
        preview(&self.lock(), query)
    }
}

fn public(list: &[Entry]) -> Vec<Collection> {
    list.iter().filter_map(Entry::collection).cloned().collect()
}

pub(super) type CollectionsMergePlan = (Vec<u8>, String, Vec<u8>);

impl Inner {
    pub(super) fn collection_docs(&self, id: &str) -> Result<Vec<String>> {
        let list = self.collections_list()?;
        let c = list
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        match c.kind {
            CollectionKind::Smart => preview(self, &c.query.clone().unwrap_or_default()),
            CollectionKind::Manual => Ok(live_items(&self.store, &c.items)),
        }
    }

    pub(super) fn collections_list(&self) -> Result<Vec<Collection>> {
        Ok(match self.read_collections()? {
            Ok(list) => public(&list),
            Err(_) => Vec::new(),
        })
    }

    fn read_collections(&self) -> Result<std::result::Result<Vec<Entry>, String>> {
        let Some(raw) = self.disk.read_opt(COLLECTIONS_FILE)? else {
            return Ok(Ok(Vec::new()));
        };
        Ok(parse(&raw, self.disk.kalem_sync).inspect_err(|m| {
            let m = if self.disk.kalem_sync {
                "does not parse"
            } else {
                m.as_str()
            };
            log(&format!("{COLLECTIONS_FILE} unreadable: {m}"));
        }))
    }

    fn collections_for_write(&self) -> Result<Vec<Entry>> {
        self.read_collections()?
            .map_err(|m| self.disk.format_err(COLLECTIONS_FILE, m))
    }

    pub(super) fn prepare_collections_merge(
        &self,
        target_id: &str,
        absorbed_ids: &[String],
    ) -> Result<Option<CollectionsMergePlan>> {
        let Some(raw) = self.disk.read_regular_max_opt(
            COLLECTIONS_FILE,
            super::guarded_write::MAX_GUARDED_READ_BYTES,
        )?
        else {
            return Ok(None);
        };
        let mut list = parse(&raw, self.disk.kalem_sync)
            .map_err(|m| self.disk.format_err(COLLECTIONS_FILE, m))?;
        let absorbed: std::collections::HashSet<&str> =
            absorbed_ids.iter().map(String::as_str).collect();
        let mut changed = false;
        for entry in &mut list {
            let Entry::Known(stored) = entry else {
                continue;
            };
            if stored.collection.kind != CollectionKind::Manual {
                continue;
            }
            if !stored
                .collection
                .items
                .iter()
                .any(|id| absorbed.contains(id.as_str()))
            {
                continue;
            }
            let mut next_items = Vec::with_capacity(stored.collection.items.len());
            let mut has_target = false;
            for id in &stored.collection.items {
                if id == target_id || absorbed.contains(id.as_str()) {
                    if !has_target {
                        next_items.push(target_id.to_owned());
                        has_target = true;
                    }
                } else {
                    next_items.push(id.clone());
                }
            }
            if next_items != stored.collection.items {
                stored.collection.items = next_items;
                changed = true;
            }
        }
        if !changed {
            return Ok(None);
        }
        let text = std::str::from_utf8(&raw).unwrap_or("");
        let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let out = to_file(&list, nl).into_bytes();
        let pre_hash = crate::store::hash(&raw);
        Ok(Some((raw, pre_hash, out)))
    }

    fn write_collections(&mut self, list: &[Entry], edit: Edit) -> Result<()> {
        let old = self.disk.read_opt(COLLECTIONS_FILE)?;
        let text = old
            .as_deref()
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or("");
        let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let full = to_file(list, nl);
        let bytes = match edit_lines(text, list, edit, nl) {
            Some(edited)
                if parse(edited.as_bytes(), self.disk.kalem_sync).ok()
                    == parse(full.as_bytes(), self.disk.kalem_sync).ok() =>
            {
                edited
            }
            _ => {
                log(&format!(
                    "{COLLECTIONS_FILE}: not editable line by line, rewriting the file"
                ));
                full
            }
        };
        if old.as_deref() != Some(bytes.as_bytes()) {
            self.disk.write(COLLECTIONS_FILE, bytes.as_bytes())?;
        }
        Ok(())
    }

    fn collection_save(&mut self, c: &Collection) -> Result<CollectionSaved> {
        if c.name.trim().is_empty() {
            return Err(Error::Invalid("the collection name is empty".into()));
        }
        let mut c = c.clone();
        match c.kind {
            CollectionKind::Manual => c.query = None,
            CollectionKind::Smart => {
                let mut q = c.query.take().unwrap_or_default();
                if q.text.as_deref().is_some_and(|t| t.trim().is_empty()) {
                    q.text = None;
                }
                matcher(&q)?;
                c.query = Some(q);
                c.items.clear();
            }
        }
        let mut list = self.collections_for_write()?;
        if c.id.is_empty() {
            c.id = ids::new_id(|s| list.iter().any(|e| e.id().as_deref() == Some(s)));
            list.push(Entry::Known(Box::new(Stored::new(c.clone()))));
            self.write_collections(&list, Edit::Append)?;
        } else {
            let at = list
                .iter()
                .position(|e| e.collection().is_some_and(|x| x.id == c.id))
                .ok_or_else(|| Error::NotFound(c.id.clone()))?;
            let Entry::Known(e) = &mut list[at] else {
                unreachable!("found by its collection")
            };
            if e.collection != c {
                e.collection = c.clone();
                self.write_collections(&list, Edit::Replace(at))?;
            }
        }
        Ok(CollectionSaved {
            id: c.id,
            collections: public(&list),
        })
    }

    fn collection_delete(&mut self, id: &str) -> Result<Vec<Collection>> {
        let mut list = self.collections_for_write()?;
        let at = list
            .iter()
            .position(|e| e.collection().is_some_and(|x| x.id == id))
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        list.remove(at);
        self.write_collections(&list, Edit::Remove(at))?;
        Ok(public(&list))
    }
}

impl Stored {
    fn new(c: Collection) -> Self {
        Stored {
            read: c.clone(),
            collection: c,
            extra: Map::new(),
            query_extra: Map::new(),
            scope_extra: Vec::new(),
            color_raw: None,
        }
    }
}

fn parse(raw: &[u8], masked: bool) -> std::result::Result<Vec<Entry>, String> {
    let value: JsonValue = format::strict_from_yaml(raw)?;
    let items = match value {
        JsonValue::Null => return Ok(Vec::new()),
        JsonValue::Array(a) => a,
        _ => return Err("not a list of collections".into()),
    };
    Ok(items
        .into_iter()
        .map(|v| entry(&v, masked).map_or(Entry::Skipped(v), |s| Entry::Known(Box::new(s))))
        .collect())
}

fn entry(v: &JsonValue, masked: bool) -> Option<Stored> {
    let Some(obj) = v.as_object() else {
        log(&format!(
            "{COLLECTIONS_FILE}: an entry that is not a mapping was skipped"
        ));
        return None;
    };
    let text = |k: &str| obj.get(k).and_then(scalar_text);
    let Some(id) = text("id").filter(|s| !s.trim().is_empty()) else {
        log(&format!(
            "{COLLECTIONS_FILE}: an entry without an `id` was skipped"
        ));
        return None;
    };
    let kind = match text("kind").as_deref() {
        Some("manual") => CollectionKind::Manual,
        Some("smart") => CollectionKind::Smart,
        other => {
            if masked {
                log(&format!(
                    "{COLLECTIONS_FILE}: an entry of an unknown kind was skipped"
                ));
            } else {
                log(&format!(
                    "{COLLECTIONS_FILE}: `{id}` has unknown kind {other:?}, skipped"
                ));
            }
            return None;
        }
    };
    let ink = text("color")
        .and_then(|c| serde_json::from_value(JsonValue::String(c.trim().to_lowercase())).ok());
    let color_raw = obj.get("color").filter(|_| ink.is_none()).cloned();
    let (items, query, query_extra, scope_extra) = match kind {
        CollectionKind::Manual => (texts(obj.get("items")), None, Map::new(), Vec::new()),
        CollectionKind::Smart => {
            let (q, extra, scope) = query(obj.get("query"));
            (Vec::new(), Some(q), extra, scope)
        }
    };
    let known = ["id", "name", "kind", "color", "items", "query"];
    let extra = obj
        .iter()
        .filter(|(k, _)| !known.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let collection = Collection {
        id,
        name: text("name").unwrap_or_default(),
        kind,
        color: ink.unwrap_or(Ink::Fuji),
        items,
        query,
    };
    Some(Stored {
        read: collection.clone(),
        collection,
        extra,
        query_extra,
        scope_extra,
        color_raw,
    })
}

fn texts(v: Option<&JsonValue>) -> Vec<String> {
    match v {
        Some(JsonValue::Array(a)) => a.iter().filter_map(scalar_text).collect(),
        Some(v) => scalar_text(v).into_iter().collect(),
        None => Vec::new(),
    }
}

fn query(v: Option<&JsonValue>) -> (SmartQuery, Map<String, JsonValue>, Vec<JsonValue>) {
    let Some(obj) = v.and_then(JsonValue::as_object) else {
        return Default::default();
    };
    let flag = |k: &str| obj.get(k).and_then(JsonValue::as_bool).unwrap_or(false);
    let raw_scope: Vec<JsonValue> = match obj.get("scope") {
        Some(JsonValue::Array(a)) => a.clone(),
        Some(v) => vec![v.clone()],
        None => Vec::new(),
    };
    let scope_of = |v: &JsonValue| -> Option<TextScope> {
        scalar_text(v).and_then(|s| serde_json::from_value(JsonValue::String(s)).ok())
    };
    let q = SmartQuery {
        text: obj.get("text").and_then(scalar_text),
        regex: flag("regex"),
        case: flag("case"),
        scope: raw_scope.iter().filter_map(scope_of).collect(),
        filters: obj
            .get("filters")
            .and_then(JsonValue::as_object)
            .map(|f| f.iter().map(|(k, v)| (k.clone(), texts(Some(v)))).collect())
            .unwrap_or_default(),
    };
    let known = ["text", "regex", "case", "scope", "filters"];
    let extra = obj
        .iter()
        .filter(|(k, _)| !known.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let unknown_scope = raw_scope
        .into_iter()
        .filter(|v| scope_of(v).is_none())
        .collect();
    (q, extra, unknown_scope)
}

fn to_file(list: &[Entry], nl: &str) -> String {
    list.iter()
        .map(|e| format!("- {}{nl}", entry_line(e)))
        .collect()
}

fn edit_lines(text: &str, list: &[Entry], edit: Edit, nl: &str) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let spans = item_spans(&lines)?;
    let old_len = match edit {
        Edit::Replace(_) => list.len(),
        Edit::Append => list.len().checked_sub(1)?,
        Edit::Remove(_) => list.len() + 1,
    };
    if spans.len() != old_len {
        return None;
    }
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match edit {
        Edit::Replace(i) => {
            let (start, end) = spans[i];
            out.splice(start..end, [format!("- {}{nl}", entry_line(&list[i]))]);
        }
        Edit::Remove(i) => {
            out.drain(spans[i].0..spans[i].1);
        }
        Edit::Append => {
            if let Some(last) = out.last_mut()
                && !last.ends_with('\n')
            {
                last.push_str(nl);
            }
            out.push(format!("- {}{nl}", entry_line(list.last()?)));
        }
    }
    Some(out.concat())
}

fn item_spans(lines: &[&str]) -> Option<Vec<(usize, usize)>> {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let body = l.trim_end_matches(['\n', '\r']);
        if body.trim().is_empty() || body.starts_with('#') {
            continue;
        }
        if body == "-" || body.starts_with("- ") || body.starts_with("-\t") {
            spans.push((i, i + 1));
        } else if body.starts_with([' ', '\t']) {
            spans.last_mut()?.1 = i + 1;
        } else {
            return None;
        }
    }
    Some(spans)
}

fn entry_line(e: &Entry) -> String {
    match e {
        Entry::Known(s) => line(s),
        Entry::Skipped(v) => format::space_braces(format::to_yaml(&Flow(v)).trim_end()),
    }
}

fn line(s: &Stored) -> String {
    let c = &s.collection;
    let json = |v: JsonValue| Val::Json(v);
    let mut m: Vec<(String, Val)> = vec![
        ("id".into(), json(c.id.clone().into())),
        ("name".into(), json(c.name.clone().into())),
        (
            "kind".into(),
            json(serde_json::to_value(c.kind).unwrap_or_default()),
        ),
    ];
    let raw_color = s.color_raw.as_ref().filter(|_| c.color == s.read.color);
    if let Some(raw) = raw_color {
        m.push(("color".into(), json(raw.clone())));
    } else if c.color != Ink::Fuji {
        let color = serde_json::to_value(c.color).unwrap_or_default();
        m.push(("color".into(), json(color)));
    }
    match (&c.kind, &c.query) {
        (CollectionKind::Manual, _) if !c.items.is_empty() => {
            m.push(("items".into(), json(c.items.clone().into())));
        }
        (CollectionKind::Smart, Some(q)) => {
            let read_scope = s.read.query.as_ref().map(|r| &r.scope);
            let unknown_scope = if read_scope == Some(&q.scope) {
                &s.scope_extra[..]
            } else {
                &[]
            };
            let q = query_members(q, unknown_scope, &s.query_extra);
            if !q.is_empty() {
                m.push(("query".into(), Val::Map(q)));
            }
        }
        _ => {}
    }
    m.extend(s.extra.iter().map(|(k, v)| (k.clone(), json(v.clone()))));
    let flow = format::to_yaml(&serde_saphyr::FlowMap(Val::Map(m)));
    format::space_braces(flow.trim_end())
}

fn query_members(
    q: &SmartQuery,
    unknown_scope: &[JsonValue],
    unknown: &Map<String, JsonValue>,
) -> Vec<(String, Val)> {
    let mut m = Vec::new();
    let mut add = |k: &str, v: JsonValue| m.push((k.to_string(), Val::Json(v)));
    if let Some(t) = q.text.as_ref().filter(|t| !t.trim().is_empty()) {
        add("text", t.clone().into());
    }
    if q.regex {
        add("regex", true.into());
    }
    if q.case {
        add("case", true.into());
    }
    if !q.scope.is_empty() || !unknown_scope.is_empty() {
        let mut scope = match serde_json::to_value(&q.scope) {
            Ok(JsonValue::Array(a)) => a,
            _ => Vec::new(),
        };
        scope.extend(unknown_scope.iter().cloned());
        add("scope", JsonValue::Array(scope));
    }
    if !q.filters.is_empty() {
        add(
            "filters",
            serde_json::to_value(&q.filters).unwrap_or_default(),
        );
    }
    for (k, v) in unknown {
        add(k, v.clone());
    }
    m
}

enum Val {
    Json(JsonValue),
    Map(Vec<(String, Val)>),
}

impl Serialize for Val {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Val::Json(v) => Flow(v).serialize(s),
            Val::Map(m) => s.collect_map(m.iter().map(|(k, v)| (k, v))),
        }
    }
}

enum TextMatch {
    Any,
    Substring { needle: String, case: bool },
    Pattern(Regex),
}

fn matcher(q: &SmartQuery) -> Result<TextMatch> {
    let Some(text) = q.text.as_deref().filter(|t| !t.trim().is_empty()) else {
        return Ok(TextMatch::Any);
    };
    if q.regex {
        return RegexBuilder::new(text)
            .case_insensitive(!q.case)
            .build()
            .map(TextMatch::Pattern)
            .map_err(|e| Error::Invalid(e.to_string()));
    }
    Ok(TextMatch::Substring {
        needle: if q.case {
            text.to_string()
        } else {
            text.to_lowercase()
        },
        case: q.case,
    })
}

impl TextMatch {
    fn is_match(&self, hay: &str) -> bool {
        match self {
            TextMatch::Any => true,
            TextMatch::Substring { needle, case: true } => hay.contains(needle.as_str()),
            TextMatch::Substring { needle, .. } => hay.to_lowercase().contains(needle.as_str()),
            TextMatch::Pattern(re) => re.is_match(hay),
        }
    }
}

fn manuscript_docs(store: &DocStore) -> Vec<&str> {
    fn walk<'a>(store: &'a DocStore, id: &'a str, out: &mut Vec<&'a str>) {
        let Some(n) = store.nodes.get(id) else {
            return;
        };
        match n.data {
            NodeData::Doc(_) => out.push(&n.id),
            NodeData::Folder { .. } => n.children.iter().for_each(|c| walk(store, c, out)),
        }
    }
    let mut out = Vec::new();
    walk(store, &store.manuscript, &mut out);
    out
}

fn live_items(store: &DocStore, items: &[String]) -> Vec<String> {
    items
        .iter()
        .filter(|id| {
            store.nodes.get(id.as_str()).is_some_and(|n| {
                matches!(n.data, NodeData::Doc(_))
                    && !n.in_trash
                    && store.is_within(id, &store.manuscript)
            })
        })
        .cloned()
        .collect()
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

fn preview(g: &Inner, q: &SmartQuery) -> Result<Vec<String>> {
    let store = &g.store;
    let text = matcher(q)?;
    let all = [TextScope::Title, TextScope::Synopsis, TextScope::Body];
    let scope = if q.scope.is_empty() {
        &all[..]
    } else {
        &q.scope[..]
    };
    let filters: BTreeMap<&str, Vec<String>> = q
        .filters
        .iter()
        .filter(|(k, v)| !v.is_empty() && k.as_str() != "mentions")
        .map(|(k, v)| (k.as_str(), v.iter().map(|s| norm(s)).collect()))
        .collect();
    let mentions: Vec<String> = q
        .filters
        .get("mentions")
        .map(|v| v.iter().map(|s| s.trim().to_string()).collect())
        .unwrap_or_default();
    let refs: HashMap<String, Vec<String>> = if filters.keys().any(|k| k.starts_with("meta.")) {
        g.read_entries()
            .0
            .into_iter()
            .map(|e| {
                let names = std::iter::once(e.title.clone())
                    .chain(
                        e.aliases
                            .iter()
                            .filter(|a| !a.disabled)
                            .map(|a| a.text.clone()),
                    )
                    .collect();
                (e.id, names)
            })
            .collect()
    } else {
        HashMap::new()
    };
    let mut out = Vec::new();
    for id in manuscript_docs(store) {
        let node = &store.nodes[id];
        let NodeData::Doc(doc) = &node.data else {
            continue;
        };
        let front = &doc.front;
        let passes = filters.iter().all(|(key, wanted)| {
            let values: Vec<String> = match *key {
                "status" => front.status.iter().cloned().collect(),
                "label" => front.label.iter().cloned().collect(),
                "keywords" => front.keywords.clone(),
                k => match k.strip_prefix("meta.") {
                    Some(m) => match front.meta.get(m) {
                        Some(v) => {
                            let mut vals = texts(Some(v));
                            let named: Vec<String> = vals
                                .iter()
                                .filter_map(|x| refs.get(x.trim()))
                                .flatten()
                                .cloned()
                                .collect();
                            vals.extend(named);
                            vals
                        }
                        None => return false,
                    },
                    None => return true,
                },
            };
            values.iter().any(|v| wanted.contains(&norm(v)))
        });
        if !passes || (!mentions.is_empty() && !g.doc_mentions_any(id, &mentions)) {
            continue;
        }
        let found = matches!(text, TextMatch::Any)
            || scope.iter().any(|s| match s {
                TextScope::Title => text.is_match(&node.title()),
                TextScope::Synopsis => text.is_match(front.synopsis.as_deref().unwrap_or("")),
                TextScope::Body => text.is_match(&doc.body),
            });
        if found {
            out.push(id.to_string());
        }
    }
    Ok(out)
}
