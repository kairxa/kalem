pub mod kinds;
pub mod matcher;

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value as JsonValue;

use crate::model::{
    Alias, AliasCase, CodexEntry, CodexKind, CodexKindDef, EntryName, FamilyLink, FamilyRelation,
    GeneratedName, Ink, NamePartKind,
};
use crate::project::format::{Flow, Front, space_braces, to_yaml};

pub const CODEX_DIR: &str = "codex";
pub const KINDS: [CodexKind; 4] = [
    CodexKind::Character,
    CodexKind::Place,
    CodexKind::Item,
    CodexKind::Lore,
];

pub const ENTRY_ORDER: &[&str] = &[
    "id",
    "title",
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
    "label",
    "status",
    "synopsis",
    "keywords",
    "target",
    "trashed_from",
];

pub fn kind_name(kind: CodexKind) -> &'static str {
    match kind {
        CodexKind::Character => "character",
        CodexKind::Place => "place",
        CodexKind::Item => "item",
        CodexKind::Lore => "lore",
        CodexKind::Custom => "custom",
    }
}

pub fn entry_kind_label(e: &CodexEntry) -> &str {
    kind_label(e.kind, e.custom_kind.as_deref())
}

pub fn kind_label(kind: CodexKind, custom: Option<&str>) -> &str {
    match (kind, custom) {
        (CodexKind::Custom, Some(id)) => id,
        (k, _) => kind_name(k),
    }
}

pub fn kind_from_name(s: &str) -> Option<CodexKind> {
    KINDS.into_iter().find(|k| kind_name(*k) == s)
}

pub fn folder(kind: CodexKind) -> &'static str {
    match kind {
        CodexKind::Character => "codex/characters",
        CodexKind::Place => "codex/places",
        CodexKind::Item => "codex/items",
        CodexKind::Lore => "codex/lore",
        CodexKind::Custom => kinds::CUSTOM_DIR,
    }
}

pub fn folder_id(kind: CodexKind) -> &'static str {
    match kind {
        CodexKind::Character => "codex-character",
        CodexKind::Place => "codex-place",
        CodexKind::Item => "codex-item",
        CodexKind::Lore => "codex-lore",
        CodexKind::Custom => "codex-custom",
    }
}

pub fn kind_of_folder_id(id: &str) -> Option<CodexKind> {
    kinds::KindRef::of_folder_id(id).map(|k| k.kind())
}

pub fn kind_of_path(path: &str) -> Option<CodexKind> {
    kinds::KindRef::of_path(path).map(|k| k.kind())
}

pub fn custom_of_path(path: &str) -> Option<String> {
    match kinds::KindRef::of_path(path)? {
        kinds::KindRef::Custom(id) => Some(id),
        kinds::KindRef::Builtin(_) => None,
    }
}

pub fn is_codex_path(path: &str) -> bool {
    path == CODEX_DIR || path.starts_with("codex/")
}

fn scalar(v: &JsonValue) -> Option<String> {
    match v {
        JsonValue::String(s) => Some(s.clone()),
        JsonValue::Number(n) => Some(n.to_string()),
        JsonValue::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub fn read_aliases(v: Option<&JsonValue>, warn: &mut Vec<String>) -> Vec<Alias> {
    let items: Vec<&JsonValue> = match v {
        None | Some(JsonValue::Null) => return Vec::new(),
        Some(JsonValue::Array(a)) => a.iter().collect(),
        Some(other) => vec![other],
    };
    let mut out = Vec::new();
    for item in items {
        let alias = match item {
            JsonValue::Object(m) => m.get("text").and_then(scalar).map(|text| {
                let case = match m.get("case").and_then(|c| c.as_str()) {
                    None => AliasCase::Auto,
                    Some("auto") => AliasCase::Auto,
                    Some("sensitive") => AliasCase::Sensitive,
                    Some("insensitive") => AliasCase::Insensitive,
                    Some(other) => {
                        warn.push(format!("unknown alias case `{other}`"));
                        AliasCase::Auto
                    }
                };
                let disabled = m.get("disabled").and_then(|d| d.as_bool()) == Some(true);
                Alias {
                    text,
                    case,
                    disabled,
                }
            }),
            v => scalar(v).map(|text| Alias {
                text,
                case: AliasCase::Auto,
                disabled: false,
            }),
        };
        match alias {
            Some(a) if !a.text.trim().is_empty() => out.push(a),
            _ => warn.push(format!("alias skipped: {item}")),
        }
    }
    out
}

pub fn read_ink(v: Option<&JsonValue>) -> Option<Ink> {
    let s = v?.as_str()?.trim().to_lowercase();
    serde_json::from_value(JsonValue::String(s)).ok()
}

pub fn clean_summary(s: &str) -> Option<String> {
    let out = s.split_whitespace().collect::<Vec<_>>().join(" ");
    (!out.is_empty()).then_some(out)
}

pub fn read_portrait(v: Option<&JsonValue>) -> Option<String> {
    let s = v?.as_str()?.trim();
    if s.is_empty() {
        return None;
    }
    let resolved = crate::assets::resolve("codex/entry.md", s)?;
    let prefix = format!("{}/", crate::assets::ASSETS_DIR);
    (resolved.starts_with(&prefix) && crate::assets::is_image_path(&resolved)).then_some(resolved)
}

pub fn clean_portrait(s: &str) -> crate::Result<Option<String>> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let resolved = crate::assets::resolve("codex/entry.md", trimmed)
        .ok_or_else(|| crate::Error::Invalid("portrait must be an image inside _assets/".into()))?;
    let prefix = format!("{}/", crate::assets::ASSETS_DIR);
    if !resolved.starts_with(&prefix) || !crate::assets::is_image_path(&resolved) {
        return Err(crate::Error::Invalid(
            "portrait must be an image inside _assets/".into(),
        ));
    }
    Ok(Some(resolved))
}

fn round_focus(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) * 100.0).round() / 100.0
}

pub fn read_portrait_focus(v: Option<&JsonValue>) -> Option<[f32; 2]> {
    let arr = v?.as_array()?;
    if arr.len() != 2 {
        return None;
    }
    let x = arr[0].as_f64()? as f32;
    let y = arr[1].as_f64()? as f32;
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    Some([round_focus(x), round_focus(y)])
}

pub fn clean_portrait_focus(f: [f32; 2]) -> crate::Result<[f32; 2]> {
    if !f[0].is_finite() || !f[1].is_finite() {
        return Err(crate::Error::Invalid(
            "portrait_focus must be finite coordinates".into(),
        ));
    }
    Ok([round_focus(f[0]), round_focus(f[1])])
}

pub fn portrait_focus_line(f: [f32; 2]) -> String {
    let fmt = |v: f32| {
        let s = format!("{v:.2}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s.is_empty() || s == "-0" {
            "0".to_string()
        } else {
            s.to_string()
        }
    };
    format!("portrait_focus: [{}, {}]", fmt(f[0]), fmt(f[1]))
}

pub fn entry(
    id: &str,
    kind: CodexKind,
    custom_kind: Option<String>,
    title: String,
    path: String,
    front: &Front,
    warn: &mut Vec<String>,
) -> CodexEntry {
    let x = &front.extra;
    if let Some(k) = x.get("kind").and_then(|k| k.as_str())
        && k != kind_name(kind)
    {
        warn.push(format!(
            "{path}: `kind: {k}` ignored, the folder says {}",
            kind_name(kind)
        ));
    }
    let tint = read_ink(x.get("tint"));
    if tint.is_none() && x.get("tint").is_some_and(|t| !t.is_null()) {
        warn.push(format!("{path}: unknown tint ignored"));
    }
    let mut alias_warn = Vec::new();
    let aliases = read_aliases(x.get("aliases"), &mut alias_warn);
    warn.extend(alias_warn.into_iter().map(|w| format!("{path}: {w}")));
    let family = read_family(x.get("family"), &path, warn);
    let portrait = read_portrait(x.get("portrait"));
    let portrait_focus = portrait
        .as_ref()
        .and_then(|_| read_portrait_focus(x.get("portrait_focus")));
    CodexEntry {
        id: id.to_string(),
        kind,
        custom_kind,
        title,
        aliases,
        summary: x
            .get("summary")
            .and_then(scalar)
            .and_then(|s| clean_summary(&s)),
        tint,
        portrait,
        portrait_focus,
        meta: front.meta.clone(),
        path,
        link: x.get("link").and_then(|v| v.as_bool()) != Some(false),
        family,
        name: read_name(x.get("name")),
    }
}

pub fn read_family(v: Option<&JsonValue>, path: &str, warn: &mut Vec<String>) -> Vec<FamilyLink> {
    let items = match v {
        None | Some(JsonValue::Null) => return Vec::new(),
        Some(JsonValue::Array(a)) => a,
        Some(_) => {
            warn.push(format!("{path}: `family` is not a list, ignored"));
            return Vec::new();
        }
    };
    let mut out: Vec<FamilyLink> = Vec::new();
    for item in items {
        let link = item.as_object().and_then(|m| {
            let relation = m.get("relation")?.as_str()?.trim();
            let relation: FamilyRelation =
                serde_json::from_value(JsonValue::from(relation)).ok()?;
            let of = m.get("of")?.as_str()?.trim();
            (!of.is_empty()).then(|| FamilyLink {
                relation,
                of: of.to_string(),
            })
        });
        match link {
            Some(l) if !out.contains(&l) => out.push(l),
            Some(_) => warn.push(format!("{path}: a repeated family link skipped")),
            None => warn.push(format!("{path}: family item skipped: {item}")),
        }
    }
    out
}

pub fn read_name(v: Option<&JsonValue>) -> Option<EntryName> {
    let m = v?.as_object()?;
    let text = |k: &str| m.get(k).and_then(JsonValue::as_str).map(str::to_string);
    Some(EntryName {
        culture: text("culture").unwrap_or_default(),
        given: text("given"),
        family: text("family"),
        single: text("single"),
        patronym: text("patronym"),
        native: text("native"),
    })
}

pub fn sort_entries(list: &mut [CodexEntry], custom: &[CodexKindDef]) {
    list.sort_by(|a, b| {
        kinds::rank(custom, a.kind, a.custom_kind.as_deref())
            .cmp(&kinds::rank(custom, b.kind, b.custom_kind.as_deref()))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.id.cmp(&b.id))
    });
}

#[derive(Serialize)]
#[serde(untagged)]
enum AliasOut<'a> {
    Plain(&'a str),
    Map {
        text: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        case: Option<AliasCase>,
        #[serde(skip_serializing_if = "Option::is_none")]
        disabled: Option<bool>,
    },
}

#[derive(Serialize)]
struct AliasesLine<'a> {
    aliases: serde_saphyr::FlowSeq<Vec<AliasOut<'a>>>,
}

pub fn aliases_line(aliases: &[Alias]) -> Option<String> {
    if aliases.is_empty() {
        return None;
    }
    let items = aliases
        .iter()
        .map(|a| match (a.case, a.disabled) {
            (AliasCase::Auto, false) => AliasOut::Plain(&a.text),
            (case, disabled) => AliasOut::Map {
                text: &a.text,
                case: (case != AliasCase::Auto).then_some(case),
                disabled: disabled.then_some(true),
            },
        })
        .collect();
    let y = to_yaml(&AliasesLine {
        aliases: serde_saphyr::FlowSeq(items),
    });
    Some(space_braces(y.trim_end_matches('\n')))
}

#[derive(Serialize)]
struct NameMap {
    culture: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    given: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    single: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    patronym: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    native: Option<String>,
}

#[derive(Serialize)]
struct NameLine {
    name: serde_saphyr::FlowMap<NameMap>,
}

fn is_cjk_or_hangul(c: char) -> bool {
    crate::counts::is_cjk(c)
        || matches!(c as u32, 0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF)
}

pub fn name_line(name: &GeneratedName) -> String {
    let join = |kind: NamePartKind| {
        let parts: Vec<&str> = name
            .parts
            .iter()
            .filter(|p| p.kind == kind)
            .map(|p| p.text.as_str())
            .collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    };
    let natives: Option<Vec<&str>> = name.parts.iter().map(|p| p.native.as_deref()).collect();
    let native = natives.filter(|n| !n.is_empty()).map(|n| {
        let sep = if n.iter().all(|s| s.chars().all(is_cjk_or_hangul)) {
            ""
        } else {
            " "
        };
        n.join(sep)
    });
    let y = to_yaml(&NameLine {
        name: serde_saphyr::FlowMap(NameMap {
            culture: name.culture.clone(),
            given: join(NamePartKind::Given),
            family: join(NamePartKind::Family),
            single: join(NamePartKind::Single),
            patronym: join(NamePartKind::Patronym),
            native,
        }),
    });
    space_braces(y.trim_end_matches('\n'))
}

#[derive(Serialize)]
struct LinkOut<'a> {
    relation: FamilyRelation,
    of: &'a str,
}

#[derive(Serialize)]
struct FamilyLine<'a> {
    family: serde_saphyr::FlowSeq<Vec<LinkOut<'a>>>,
}

pub fn family_line(links: &[FamilyLink]) -> Option<String> {
    if links.is_empty() {
        return None;
    }
    let items = links
        .iter()
        .map(|l| LinkOut {
            relation: l.relation,
            of: &l.of,
        })
        .collect();
    let y = to_yaml(&FamilyLine {
        family: serde_saphyr::FlowSeq(items),
    });
    Some(space_braces(y.trim_end_matches('\n')))
}

pub fn key_yaml(key: &str, value: &JsonValue) -> String {
    let mut m = BTreeMap::new();
    m.insert(key, Flow(value));
    to_yaml(&m)
}

pub fn meta_yaml(meta: &BTreeMap<String, JsonValue>) -> String {
    if meta.is_empty() {
        return String::new();
    }
    let mut out = String::from("meta:\n");
    for (k, v) in meta {
        for line in key_yaml(k, v).lines() {
            out.push_str("  ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

pub struct EntryYaml<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub kind: CodexKind,
    pub aliases: Option<String>,
    pub summary: Option<&'a JsonValue>,
    pub tint: Option<&'a JsonValue>,
    pub portrait: Option<&'a JsonValue>,
    pub portrait_focus: Option<String>,
    pub link: Option<String>,
    pub name: Option<String>,
    pub family: Option<String>,
    pub meta: &'a BTreeMap<String, JsonValue>,
    pub rest: Vec<(String, JsonValue)>,
}

impl EntryYaml<'_> {
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str(&key_yaml("id", &JsonValue::from(self.id)));
        out.push_str(&key_yaml("title", &JsonValue::from(self.title)));
        out.push_str(&format!("kind: {}\n", kind_name(self.kind)));
        for line in [&self.aliases].into_iter().flatten() {
            out.push_str(line);
            out.push('\n');
        }
        for (k, v) in [
            ("summary", self.summary),
            ("tint", self.tint),
            ("portrait", self.portrait),
        ] {
            if let Some(v) = v.filter(|v| !v.is_null()) {
                out.push_str(&key_yaml(k, v));
            }
        }
        for line in [&self.portrait_focus, &self.link, &self.name, &self.family]
            .into_iter()
            .flatten()
        {
            out.push_str(line);
            out.push('\n');
        }
        out.push_str(&meta_yaml(self.meta));
        for (k, v) in &self.rest {
            out.push_str(&key_yaml(k, v));
        }
        out
    }
}

pub fn entry_block(front: &Front, kind: CodexKind, fallback_title: &str) -> Vec<u8> {
    entry_block_with(front, kind, fallback_title, false)
}

pub fn entry_block_exact(front: &Front, kind: CodexKind, fallback_title: &str) -> Vec<u8> {
    entry_block_with(front, kind, fallback_title, true)
}

fn entry_block_with(front: &Front, kind: CodexKind, fallback_title: &str, exact: bool) -> Vec<u8> {
    let x = &front.extra;
    let flow_line = |key: &str| {
        x.get(key)
            .map(|v| space_braces(key_yaml(key, v).trim_end_matches('\n')))
    };
    let text = |v: &Option<String>| v.clone().map(JsonValue::String);
    let mut rest: Vec<(String, JsonValue)> = [
        ("label", text(&front.label)),
        ("status", text(&front.status)),
        ("synopsis", text(&front.synopsis)),
        (
            "keywords",
            (!front.keywords.is_empty()).then(|| front.keywords.clone().into()),
        ),
        ("target", front.target.map(Into::into)),
    ]
    .into_iter()
    .filter_map(|(k, v)| Some((k.to_string(), v?)))
    .collect();
    let skip = [
        "id",
        "title",
        "kind",
        "aliases",
        "summary",
        "tint",
        "portrait",
        "portrait_focus",
        "link",
        "name",
        "family",
    ];
    if exact {
        for k in ["summary", "tint", "portrait"] {
            if let Some(v) = x.get(k)
                && v.is_null()
            {
                rest.push((k.to_string(), v.clone()));
            }
        }
    }
    rest.extend(
        x.iter()
            .filter(|(k, _)| !skip.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone())),
    );
    if let Some(t) = &front.trashed_from {
        rest.push(("trashed_from".into(), t.clone().into()));
    }
    let title = front
        .title
        .clone()
        .unwrap_or_else(|| fallback_title.to_string());
    let portrait_focus = if exact {
        flow_line("portrait_focus")
    } else {
        read_portrait_focus(x.get("portrait_focus"))
            .map(portrait_focus_line)
            .or_else(|| flow_line("portrait_focus"))
    };
    let yaml = EntryYaml {
        id: front.id.as_deref().unwrap_or_default(),
        title: &title,
        kind,
        aliases: flow_line("aliases"),
        summary: x.get("summary"),
        tint: x.get("tint"),
        portrait: x.get("portrait"),
        portrait_focus,
        link: flow_line("link"),
        name: flow_line("name"),
        family: flow_line("family"),
        meta: &front.meta,
        rest,
    }
    .render();
    crate::project::frontmatter::block(&yaml)
}
