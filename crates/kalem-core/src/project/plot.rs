mod yaml;

pub(super) use yaml::{Sub, indent_of, is_note, parse_subs, rewrite_entry};

use std::collections::HashSet;
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::{Map, Value as JsonValue};

use self::yaml::{Wanted, entry_line, merge_list, parse_seq, plot_lines};
use super::format::{self, PROJECT_FILE, ProjectFile, scalar_text, to_yaml};
use super::{Inner, Project, ids, parse_config};
use crate::model::{
    BeatDef, CreatedNode, FieldDef, FieldType, MetaPatch, NodeKind, PLOTLINE_INKS, PlotColumn,
    PlotConfig, PlotStructure, PlotlineDef, ProjectInfo, is_plotline_ink,
};
use crate::{Error, Result, log};

const BEATS_JSON: &[u8] = include_bytes!("../../../../src-tauri/resources/beats.v1.json");

pub const CUSTOM: &str = "custom";

const PLOTLINES_AFTER: &[&str] = &["statuses", "labels", "targets", "lang", "title", "id"];
const PLOT_AFTER: &[&str] = &[
    "fields",
    "plotlines",
    "statuses",
    "labels",
    "targets",
    "lang",
    "title",
    "id",
];
const CODEX_KINDS_AFTER: &[&str] = &[
    "plot",
    "plotlines",
    "statuses",
    "labels",
    "targets",
    "lang",
    "title",
    "id",
];
const CODEX_KIND_KEYS: &[&str] = &["id", "name", "color"];

const KNOWN_PLOT_KEYS: &[&str] = &["structure", "beats", "columns"];

fn builtins() -> &'static [(String, Vec<BeatDef>)] {
    static CELL: OnceLock<Vec<(String, Vec<BeatDef>)>> = OnceLock::new();
    CELL.get_or_init(|| {
        #[derive(Deserialize)]
        struct File {
            templates: Vec<Template>,
        }
        #[derive(Deserialize)]
        struct Template {
            id: String,
            beats: Vec<Beat>,
        }
        #[derive(Deserialize)]
        struct Beat {
            id: String,
            at: f64,
            #[serde(default)]
            end: Option<f64>,
        }
        let file: File = serde_json::from_slice(BEATS_JSON)
            .expect("resources/beats.v1.json is valid (templates.test.ts checks it)");
        file.templates
            .into_iter()
            .map(|t| {
                let beats = t
                    .beats
                    .into_iter()
                    .map(|b| BeatDef {
                        id: b.id,
                        name: None,
                        at: b.at,
                        end: b.end,
                    })
                    .collect();
                (t.id, beats)
            })
            .collect()
    })
}

pub fn builtin_beats(template: &str) -> Option<&'static [BeatDef]> {
    builtins()
        .iter()
        .find(|(id, _)| id == template)
        .map(|(_, b)| b.as_slice())
}

pub fn is_beat_id(id: &str) -> bool {
    let mut b = id.bytes();
    b.next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.len() <= 40
        && b.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

pub fn text_entry(config: &ProjectFile, key: &str) -> Option<String> {
    match config.extra.get(key) {
        Some(JsonValue::String(s)) => (!s.trim().is_empty()).then(|| s.clone()),
        Some(JsonValue::Null) | None => None,
        Some(_) => {
            log(&format!("kalem.yaml: `{key}` is not text, ignored"));
            None
        }
    }
}

pub fn plot_config(config: &ProjectFile) -> PlotConfig {
    match config.extra.get("plot") {
        None | Some(JsonValue::Null) => PlotConfig::default(),
        Some(JsonValue::Object(o)) => PlotConfig {
            structure: read_structure(o),
            columns: read_columns(o),
            custom_beats: kept_beats(o),
        },
        Some(_) => {
            log("kalem.yaml: `plot` is not a mapping, ignored");
            PlotConfig::default()
        }
    }
}

fn text(v: Option<&JsonValue>) -> Option<String> {
    v.and_then(scalar_text)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_structure(plot: &Map<String, JsonValue>) -> Option<PlotStructure> {
    let template = text(plot.get("structure"))?;
    if template == CUSTOM {
        let beats = custom_beats(plot.get("beats"));
        if beats.is_empty() {
            log("kalem.yaml: a custom structure with no valid beat, ignored");
            return None;
        }
        return Some(PlotStructure { template, beats });
    }
    match builtin_beats(&template) {
        Some(b) => Some(PlotStructure {
            template,
            beats: b.to_vec(),
        }),
        None => {
            log(&format!(
                "kalem.yaml: unknown structure template `{template}`, ignored"
            ));
            None
        }
    }
}

fn kept_beats(plot: &Map<String, JsonValue>) -> Option<Vec<BeatDef>> {
    if text(plot.get("structure")).as_deref() == Some(CUSTOM) || !plot.contains_key("beats") {
        return None;
    }
    let beats = custom_beats(plot.get("beats"));
    (!beats.is_empty()).then_some(beats)
}

fn custom_beats(raw: Option<&JsonValue>) -> Vec<BeatDef> {
    let mut out: Vec<BeatDef> = Vec::new();
    for e in raw.and_then(JsonValue::as_array).into_iter().flatten() {
        match read_beat(e) {
            Some(b) if !out.iter().any(|o| o.id == b.id) => out.push(b),
            _ => log("kalem.yaml: a custom beat that breaks the rules was skipped"),
        }
    }
    out
}

fn read_beat(e: &JsonValue) -> Option<BeatDef> {
    let o = e.as_object()?;
    let id = text(o.get("id")).filter(|i| is_beat_id(i))?;
    let name = o
        .get("name")
        .and_then(scalar_text)
        .filter(|n| !n.trim().is_empty())?;
    let at = o.get("at")?.as_f64()?;
    let end = match o.get("end") {
        None | Some(JsonValue::Null) => None,
        Some(v) => Some(v.as_f64()?),
    };
    let beat = BeatDef {
        id,
        name: Some(name),
        at,
        end,
    };
    beat_ok(&beat).then_some(beat)
}

fn beat_ok(b: &BeatDef) -> bool {
    (0.0..=100.0).contains(&b.at) && b.end.is_none_or(|e| (b.at..=100.0).contains(&e))
}

fn read_columns(plot: &Map<String, JsonValue>) -> Vec<PlotColumn> {
    let mut out: Vec<PlotColumn> = Vec::new();
    for e in plot
        .get("columns")
        .and_then(JsonValue::as_array)
        .into_iter()
        .flatten()
    {
        let o = e.as_object();
        let get = |k: &str| o.and_then(|o| o.get(k));
        match (text(get("id")), text(get("parent"))) {
            (Some(id), Some(parent)) if !out.iter().any(|c| c.id == id) => out.push(PlotColumn {
                id,
                title: get("title")
                    .and_then(scalar_text)
                    .filter(|t| !t.trim().is_empty()),
                parent,
                after: text(get("after")),
            }),
            _ => log("kalem.yaml: a plot column without an id or parent was skipped"),
        }
    }
    out
}

pub fn beat_field(structure: &PlotStructure) -> FieldDef {
    FieldDef {
        key: "beat".into(),
        name: None,
        field_type: FieldType::Choice,
        options: structure.beats.iter().map(|b| b.id.clone()).collect(),
        reserved: true,
    }
}

impl Project {
    pub fn plotlines_set(&mut self, plotlines: &[PlotlineDef]) -> Result<ProjectInfo> {
        let mut g = self.lock();
        g.plotlines_set(plotlines)?;
        Ok(g.snapshot().project)
    }

    pub fn plot_set(&mut self, plot: &PlotConfig) -> Result<ProjectInfo> {
        let mut g = self.lock();
        g.plot_set(plot)?;
        Ok(g.snapshot().project)
    }

    pub fn node_create_meta(
        &mut self,
        parent: &str,
        kind: NodeKind,
        title: &str,
        index: Option<u32>,
        template: Option<&str>,
        meta: Option<&MetaPatch>,
    ) -> Result<CreatedNode> {
        self.run(true, |g| {
            let id = g.node_create(parent, kind, title, index, template, meta)?;
            Ok(CreatedNode {
                id,
                tree: g.store.tree(),
            })
        })
    }
}

pub fn check_patch(patch: &MetaPatch) -> Result<()> {
    let bad = |m: &str| Err(Error::Invalid(m.to_string()));
    if patch.target == Some(Some(0)) {
        return bad("a target must be greater than 0");
    }
    if patch.keywords.iter().flatten().any(|k| k.trim().is_empty()) {
        return bad("a keyword is blank");
    }
    for v in [&patch.label, &patch.status] {
        if v.as_ref()
            .is_some_and(|v| v.as_ref().is_some_and(|s| s.trim().is_empty()))
        {
            return bad("a label or status is blank");
        }
    }
    if patch
        .meta
        .iter()
        .flatten()
        .any(|(k, _)| k.trim().is_empty())
    {
        return bad("a meta key is blank");
    }
    Ok(())
}

impl Inner {
    fn plotlines_set(&mut self, list: &[PlotlineDef]) -> Result<()> {
        check_plotlines(list)?;
        let raw = self.disk.read(PROJECT_FILE)?;
        let mut config = parse_config(&self.disk, &raw)?;
        let old: Vec<JsonValue> = match config.extra.get("plotlines") {
            Some(JsonValue::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        let old_key = |v: &JsonValue| match v {
            JsonValue::Object(o) => text(o.get("id")),
            v => text(Some(v)),
        };
        let old_keys: Vec<Option<String>> = old.iter().map(old_key).collect();
        let mut values = Vec::new();
        let mut wanted = Vec::new();
        for p in list {
            let at = old_keys.iter().position(|k| k.as_deref() == Some(&p.id));
            let prev = at.map(|i| &old[i]);
            let same = prev.is_some_and(|v| {
                let o = v.as_object();
                format::plotline_name(o.and_then(|o| o.get("name"))) == p.name
                    && format::plotline_color(o.and_then(|o| o.get("color"))) == p.color
            });
            let value = match (same, prev) {
                (true, Some(v)) => v.clone(),
                _ => plotline_value(p, prev),
            };
            wanted.push(Wanted {
                key: p.id.clone(),
                keep: if same { at } else { None },
                line: entry_line(&value, PLOTLINE_KEYS),
            });
            values.push(value);
        }
        let bytes = rewrite_entry(&raw, "plotlines", PLOTLINES_AFTER, |block, comment, nl| {
            if wanted.is_empty() {
                return None;
            }
            let seq = parse_seq(block);
            let indent = seq.as_ref().map_or(2, |s| s.indent);
            let mut out = vec![format!("plotlines:{comment}{nl}")];
            out.extend(merge_list(seq.as_ref(), &old_keys, &wanted, indent, nl));
            Some(out)
        });
        if values.is_empty() {
            config.extra.remove("plotlines");
        } else {
            config
                .extra
                .insert("plotlines".into(), JsonValue::Array(values));
        }
        self.write_config(&raw, bytes, config, |a, b| a == b)
    }

    pub(crate) fn codex_kinds_serialize(
        &self,
        raw: &[u8],
        list: &[crate::model::CodexKindDef],
    ) -> Result<(Vec<u8>, ProjectFile)> {
        let mut config = parse_config(&self.disk, raw)?;
        let old: Vec<JsonValue> = match config.extra.get("codex_kinds") {
            Some(JsonValue::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        let old_key = |v: &JsonValue| match v {
            JsonValue::Object(o) => text(o.get("id")),
            v => text(Some(v)),
        };
        let old_keys: Vec<Option<String>> = old.iter().map(old_key).collect();
        let current = config.codex_kind_defs();
        let mut values = Vec::new();
        let mut wanted = Vec::new();
        for k in list {
            let at = old_keys.iter().position(|o| o.as_deref() == Some(&k.id));
            let prev = at.map(|i| &old[i]);
            let same = at.is_some()
                && current
                    .iter()
                    .any(|c| c.id == k.id && c.name == k.name && c.color == k.color);
            let value = match (same, prev) {
                (true, Some(v)) => v.clone(),
                _ => {
                    let color = serde_json::to_value(k.color).unwrap_or_default();
                    let known = vec![
                        ("id", JsonValue::String(k.id.clone())),
                        ("name", JsonValue::String(k.name.clone())),
                        ("color", color),
                    ];
                    with_unknown(known, prev, CODEX_KIND_KEYS)
                }
            };
            wanted.push(Wanted {
                key: k.id.clone(),
                keep: if same { at } else { None },
                line: entry_line(&value, CODEX_KIND_KEYS),
            });
            values.push(value);
        }
        let bytes = rewrite_entry(
            raw,
            "codex_kinds",
            CODEX_KINDS_AFTER,
            |block, comment, nl| {
                if wanted.is_empty() {
                    return None;
                }
                let seq = parse_seq(block);
                let indent = seq.as_ref().map_or(2, |s| s.indent);
                let mut out = vec![format!("codex_kinds:{comment}{nl}")];
                out.extend(merge_list(seq.as_ref(), &old_keys, &wanted, indent, nl));
                Some(out)
            },
        );
        if values.is_empty() {
            config.extra.remove("codex_kinds");
        } else {
            config
                .extra
                .insert("codex_kinds".into(), JsonValue::Array(values));
        }
        let out = bytes
            .filter(|b| format::project_from_yaml(b).is_ok_and(|c| c == config))
            .unwrap_or_else(|| to_yaml(&config).into_bytes());
        Ok((out, config))
    }

    pub(super) fn codex_kinds_write(&mut self, list: &[crate::model::CodexKindDef]) -> Result<()> {
        let raw = self.disk.read(PROJECT_FILE)?;
        let (out, config) = self.codex_kinds_serialize(&raw, list)?;
        if out != raw {
            self.disk.write(PROJECT_FILE, &out)?;
        }
        self.config = config;
        Ok(())
    }

    fn plot_set(&mut self, plot: &PlotConfig) -> Result<()> {
        let raw = self.disk.read(PROJECT_FILE)?;
        let mut config = parse_config(&self.disk, &raw)?;
        let before = plot_config(&config);
        let mut new = self.check_plot(plot, &before)?;
        let taken: HashSet<String> = before
            .columns
            .iter()
            .chain(&new.columns)
            .map(|c| c.id.clone())
            .collect();
        let mut fresh: HashSet<String> = HashSet::new();
        for c in new.columns.iter_mut().filter(|c| c.id.is_empty()) {
            c.id = ids::new_id(|s| taken.contains(s) || fresh.contains(s));
            fresh.insert(c.id.clone());
        }
        let old_plot = match config.extra.get("plot") {
            Some(JsonValue::Object(o)) => o.clone(),
            _ => Map::new(),
        };
        let keep_beats = old_plot.contains_key("beats")
            && new.structure.as_ref().is_none_or(|s| s.template != CUSTOM);
        if keep_beats {
            let mut m = Map::new();
            m.insert("beats".into(), old_plot["beats"].clone());
            new.custom_beats = kept_beats(&m);
        }
        if new == before {
            return Ok(());
        }
        let unknown: Vec<(String, JsonValue)> = old_plot
            .iter()
            .filter(|(k, _)| !KNOWN_PLOT_KEYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let bytes = rewrite_entry(&raw, "plot", PLOT_AFTER, |block, comment, nl| {
            plot_lines(&old_plot, &new, keep_beats, &unknown, block, comment, nl)
        });
        let mut value = Map::new();
        if let Some(s) = &new.structure {
            value.insert("structure".into(), s.template.clone().into());
            if s.template == CUSTOM {
                let beats = s.beats.iter().map(|b| beat_value(b, None)).collect();
                value.insert("beats".into(), JsonValue::Array(beats));
            }
        }
        if keep_beats {
            value.insert("beats".into(), old_plot["beats"].clone());
        }
        if !new.columns.is_empty() {
            let cols = new.columns.iter().map(|c| column_value(c, None)).collect();
            value.insert("columns".into(), JsonValue::Array(cols));
        }
        value.extend(unknown.iter().cloned());
        if value.is_empty() {
            config.extra.remove("plot");
        } else {
            config.extra.insert("plot".into(), JsonValue::Object(value));
        }
        let same = |a: &ProjectFile, b: &ProjectFile| {
            let strip = |c: &ProjectFile| {
                let mut c = c.clone();
                let p = c.extra.remove("plot");
                let rest: Option<Map<String, JsonValue>> = p.and_then(|p| match p {
                    JsonValue::Object(o) => Some(
                        o.into_iter()
                            .filter(|(k, _)| !KNOWN_PLOT_KEYS.contains(&k.as_str()))
                            .collect(),
                    ),
                    _ => None,
                });
                (c, rest.unwrap_or_default())
            };
            strip(a) == strip(b) && plot_config(a) == plot_config(b)
        };
        self.write_config(&raw, bytes, config, same)
    }

    pub(super) fn write_config(
        &mut self,
        raw: &[u8],
        bytes: Option<Vec<u8>>,
        config: ProjectFile,
        same: impl Fn(&ProjectFile, &ProjectFile) -> bool,
    ) -> Result<()> {
        let bytes = bytes
            .filter(|b| format::project_from_yaml(b).is_ok_and(|c| same(&c, &config)))
            .unwrap_or_else(|| {
                log("kalem.yaml: not editable in place, rewriting the file");
                to_yaml(&config).into_bytes()
            });
        if bytes != raw {
            self.disk.write(PROJECT_FILE, &bytes)?;
        }
        self.config = config;
        Ok(())
    }

    fn check_plot(&self, plot: &PlotConfig, before: &PlotConfig) -> Result<PlotConfig> {
        let bad = |m: String| Err(Error::Invalid(m));
        let structure = match &plot.structure {
            None => None,
            Some(s) if s.template == CUSTOM => {
                if s.beats.is_empty() {
                    return bad("a custom structure needs a beat".into());
                }
                let mut seen = HashSet::new();
                for b in &s.beats {
                    if !is_beat_id(&b.id) {
                        return bad(format!("`{}` is not a beat id", b.id));
                    }
                    if !seen.insert(b.id.as_str()) {
                        return bad(format!("beat `{}` is listed twice", b.id));
                    }
                    if b.name.as_deref().is_none_or(|n| n.trim().is_empty()) {
                        return bad(format!("beat `{}` has no name", b.id));
                    }
                    if !beat_ok(b) {
                        return bad(format!("beat `{}`: at/end out of 0–100", b.id));
                    }
                }
                Some(s.clone())
            }
            Some(s) => match builtin_beats(&s.template) {
                Some(beats) => Some(PlotStructure {
                    template: s.template.clone(),
                    beats: beats.to_vec(),
                }),
                None => return bad(format!("unknown structure template `{}`", s.template)),
            },
        };
        let mut seen = HashSet::new();
        let mut columns = Vec::new();
        for c in &plot.columns {
            if !c.id.is_empty() && !seen.insert(c.id.as_str()) {
                return bad(format!("column `{}` is listed twice", c.id));
            }
            let live = self.store.get(&c.parent).is_ok_and(|n| {
                n.kind() == NodeKind::Folder
                    && !n.in_trash
                    && self.store.is_within(&c.parent, &self.store.manuscript)
            });
            let kept = !c.id.is_empty()
                && before
                    .columns
                    .iter()
                    .any(|b| b.id == c.id && b.parent == c.parent);
            if !live && !kept {
                return bad(format!(
                    "column parent `{}` is not a manuscript folder",
                    c.parent
                ));
            }
            let blank = |v: &Option<String>| v.clone().filter(|s| !s.trim().is_empty());
            columns.push(PlotColumn {
                id: c.id.clone(),
                title: blank(&c.title),
                parent: c.parent.clone(),
                after: blank(&c.after),
            });
        }
        Ok(PlotConfig {
            structure,
            columns,
            custom_beats: None,
        })
    }
}

fn check_plotlines(list: &[PlotlineDef]) -> Result<()> {
    let bad = |m: String| Err(Error::Invalid(m));
    let mut seen = HashSet::new();
    for p in list {
        let multi = |s: &str| s.contains(['\n', '\r']);
        if p.id.trim().is_empty() || p.id.chars().count() > 64 || multi(&p.id) {
            return bad(format!("`{}` is not a plotline id", p.id));
        }
        if !seen.insert(p.id.as_str()) {
            return bad(format!("plotline `{}` is listed twice", p.id));
        }
        if p.name
            .as_deref()
            .is_some_and(|n| n.trim().is_empty() || multi(n))
        {
            return bad(format!(
                "plotline `{}` has a blank or multi-line name",
                p.id
            ));
        }
        if let Some(c) = p.color.as_deref().filter(|c| !is_plotline_ink(c)) {
            return bad(format!(
                "plotline `{}` has the color `{c}`; use one of {}",
                p.id,
                PLOTLINE_INKS.join(", ")
            ));
        }
    }
    Ok(())
}

fn number(f: f64) -> JsonValue {
    if f.fract() == 0.0 && f.abs() < 1e15 {
        JsonValue::from(f as i64)
    } else {
        JsonValue::from(f)
    }
}

fn with_unknown(
    mut known: Vec<(&str, JsonValue)>,
    old: Option<&JsonValue>,
    names: &[&str],
) -> JsonValue {
    let mut obj = Map::new();
    let extra: Vec<(String, JsonValue)> = old
        .and_then(JsonValue::as_object)
        .into_iter()
        .flatten()
        .filter(|(k, _)| !names.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (k, v) in known.drain(..) {
        obj.insert(k.into(), v);
    }
    obj.extend(extra);
    JsonValue::Object(obj)
}

fn plotline_value(p: &PlotlineDef, old: Option<&JsonValue>) -> JsonValue {
    let mut known = vec![("id", JsonValue::String(p.id.clone()))];
    if let Some(n) = &p.name {
        known.push(("name", n.clone().into()));
    }
    if let Some(c) = &p.color {
        known.push(("color", c.clone().into()));
    }
    with_unknown(known, old, PLOTLINE_KEYS)
}

const PLOTLINE_KEYS: &[&str] = &["id", "name", "color"];
const BEAT_KEYS: &[&str] = &["id", "name", "at", "end"];
const COLUMN_KEYS: &[&str] = &["id", "title", "parent", "after"];

fn beat_value(b: &BeatDef, old: Option<&JsonValue>) -> JsonValue {
    let mut known = vec![
        ("id", JsonValue::String(b.id.clone())),
        ("name", b.name.clone().unwrap_or_default().into()),
        ("at", number(b.at)),
    ];
    if let Some(e) = b.end {
        known.push(("end", number(e)));
    }
    with_unknown(known, old, BEAT_KEYS)
}

fn column_value(c: &PlotColumn, old: Option<&JsonValue>) -> JsonValue {
    let mut known = vec![("id", JsonValue::String(c.id.clone()))];
    if let Some(t) = &c.title {
        known.push(("title", t.clone().into()));
    }
    known.push(("parent", c.parent.clone().into()));
    if let Some(a) = &c.after {
        known.push(("after", a.clone().into()));
    }
    with_unknown(known, old, COLUMN_KEYS)
}
