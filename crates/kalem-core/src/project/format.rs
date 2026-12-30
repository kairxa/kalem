mod patch;
pub use patch::{
    entry_end, replace_fields_block, replace_order_line, replace_targets_line, top_level_line,
    trailing_comment,
};

use std::collections::BTreeMap;

use std::fmt;

use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value as JsonValue;

use crate::model::{
    ComicDocMeta, CountUnit, DocMeta, FieldDef, FieldType, Ink, MetaPatch, PlotlineDef, TagDef,
    Targets,
};
use crate::storyboard::config::{format_name, parse_format, parse_side, side_name};

pub const PROJECT_FILE: &str = "kalem.yaml";
pub const FOLDER_FILE: &str = "_folder.yaml";
pub const MANUSCRIPT: &str = "manuscript";
pub const TRASH: &str = "trash";
pub const KALEM_DIR: &str = ".kalem";
pub const CONFLICTS_DIR: &str = ".kalem/conflicts";
pub const RECOVERY_DIR: &str = ".kalem/recovery";
pub const FORMAT_VERSION: u32 = 1;

pub const GITIGNORE: &str = "\
.kalem/local/
.kalem/cache/
.kalem/conflicts/
.kalem/recovery/
*.kalem-tmp
*.sync-conflict-*
*conflicted copy*
";

pub const GITATTRIBUTES: &str = include_str!("gitattributes.txt");

pub const DEFAULT_LABELS: &[&str] = &["scene", "chapter", "interlude"];
pub const DEFAULT_STATUSES: &[&str] = &["todo", "draft", "revised", "done"];
pub const COMIC_STATUSES: &[&str] = &["outline", "rough", "pencils", "inks", "lettered", "done"];

pub const RESERVED_FIELDS: &[(&str, FieldType)] = &[
    ("pov", FieldType::CodexRef),
    ("story_date", FieldType::Text),
    ("story_sort", FieldType::SortKey),
    ("location", FieldType::Text),
    ("plotlines", FieldType::Plotlines),
];

pub fn from_yaml<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, String> {
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    serde_saphyr::from_str(text).map_err(|e| e.to_string())
}

pub fn project_from_yaml(bytes: &[u8]) -> Result<ProjectFile, String> {
    strict_from_yaml(bytes)
}

pub fn strict_from_yaml<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, String> {
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let mut options = serde_saphyr::Options::default();
    options.strict_booleans = true;
    serde_saphyr::from_str_with_options(text, options).map_err(|e| e.to_string())
}

pub fn to_yaml<T: Serialize>(value: &T) -> String {
    serde_saphyr::to_string(value).expect("plain structs always serialise")
}

fn flow_seq<T: Serialize, S: Serializer>(v: &[T], s: S) -> Result<S::Ok, S::Error> {
    serde_saphyr::FlowSeq(v).serialize(s)
}

fn flow_map<S: Serializer>(v: &TargetsFile, s: S) -> Result<S::Ok, S::Error> {
    serde_saphyr::FlowMap(v).serialize(s)
}

fn flow_values<S: Serializer>(v: &BTreeMap<String, JsonValue>, s: S) -> Result<S::Ok, S::Error> {
    s.collect_map(v.iter().map(|(k, v)| (k, Flow(v))))
}

pub struct Flow<'a>(pub &'a JsonValue);

impl Serialize for Flow<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            JsonValue::Array(a) => serde_saphyr::FlowSeq(a).serialize(s),
            JsonValue::Object(o) => serde_saphyr::FlowMap(o).serialize(s),
            v => v.serialize(s),
        }
    }
}

pub fn space_braces(flow: &str) -> String {
    let mut out = String::with_capacity(flow.len() + 8);
    let mut quote: Option<char> = None;
    let mut chars = flow.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some('"') if c == '\\' => {
                out.push(c);
                if let Some(n) = chars.next() {
                    out.push(n);
                }
                continue;
            }
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                '"' | '\''
                    if out
                        .trim_end()
                        .chars()
                        .last()
                        .is_none_or(|p| "{[,:".contains(p)) =>
                {
                    quote = Some(c)
                }
                '{' if chars.peek() != Some(&'}') => {
                    out.push_str("{ ");
                    continue;
                }
                '}' if !out.ends_with('{') => {
                    out.push_str(" }");
                    continue;
                }
                _ => {}
            },
        }
        out.push(c);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectFile {
    #[serde(default = "format_version")]
    pub format: u32,
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default = "default_lang")]
    pub lang: String,
    #[serde(default, serialize_with = "flow_map")]
    pub targets: TargetsFile,
    #[serde(default, serialize_with = "flow_seq", deserialize_with = "tag_list")]
    pub labels: Vec<TagEntry>,
    #[serde(default, serialize_with = "flow_seq", deserialize_with = "tag_list")]
    pub statuses: Vec<TagEntry>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<FieldsMap>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldsMap(pub Vec<(String, JsonValue)>);

impl FieldsMap {
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

impl Serialize for FieldsMap {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(
            self.0
                .iter()
                .map(|(k, v)| (k, serde_saphyr::FlowMap(FieldEntry(v)))),
        )
    }
}

impl<'de> Deserialize<'de> for FieldsMap {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = FieldsMap;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a mapping of field definitions")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<FieldsMap, A::Error> {
                let mut out: Vec<(String, JsonValue)> = Vec::new();
                while let Some(Scalar(key)) = map.next_key()? {
                    let value: JsonValue = map.next_value()?;
                    match key {
                        Some(k) if !out.iter().any(|(o, _)| *o == k) => out.push((k, value)),
                        _ => crate::log("kalem.yaml: a field with no usable key was skipped"),
                    }
                }
                Ok(FieldsMap(out))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<FieldsMap, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                self.visit_unit()
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<FieldsMap, D2::Error> {
                d.deserialize_any(V)
            }
            fn visit_unit<E: de::Error>(self) -> Result<FieldsMap, E> {
                crate::log("kalem.yaml: `fields` is not a mapping, ignored");
                Ok(FieldsMap::default())
            }
            fn visit_none<E: de::Error>(self) -> Result<FieldsMap, E> {
                Ok(FieldsMap::default())
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<FieldsMap, E> {
                self.visit_unit()
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<FieldsMap, E> {
                self.visit_unit()
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<FieldsMap, E> {
                self.visit_unit()
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<FieldsMap, E> {
                self.visit_unit()
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<FieldsMap, E> {
                self.visit_unit()
            }
        }
        d.deserialize_any(V)
    }
}

struct FieldEntry<'a>(&'a JsonValue);

impl Serialize for FieldEntry<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let Some(obj) = self.0.as_object() else {
            return s.collect_map(std::iter::empty::<(&str, &str)>());
        };
        let known = ["type", "name", "options"];
        let first = known.iter().filter_map(|k| obj.get_key_value(*k));
        let rest = obj.iter().filter(|(k, _)| !known.contains(&k.as_str()));
        s.collect_map(first.chain(rest).map(|(k, v)| (k, Flow(v))))
    }
}

pub fn field_line(key: &str, def: &JsonValue) -> String {
    let key = to_yaml(&key);
    let value = to_yaml(&serde_saphyr::FlowMap(FieldEntry(def)));
    format!("  {}: {}", key.trim_end(), space_braces(value.trim_end()))
}

pub fn is_field_key(key: &str) -> bool {
    let mut b = key.bytes();
    b.next().is_some_and(|c| c.is_ascii_lowercase())
        && key.len() <= 32
        && b.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

pub fn reserved_type(key: &str) -> Option<FieldType> {
    RESERVED_FIELDS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, t)| *t)
}

pub fn scalar_text(v: &JsonValue) -> Option<String> {
    match v {
        JsonValue::String(s) => Some(s.clone()),
        JsonValue::Number(n) => Some(n.to_string()),
        JsonValue::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub fn field_def(key: &str, raw: &JsonValue) -> FieldDef {
    let get = |k: &str| raw.as_object().and_then(|o| o.get(k));
    let given = get("type").and_then(scalar_text);
    let parsed = given
        .as_ref()
        .and_then(|t| serde_json::from_value::<FieldType>(JsonValue::String(t.clone())).ok());
    if let (Some(t), None) = (&given, parsed) {
        crate::log(&format!(
            "kalem.yaml: field `{key}` has unknown type `{t}`, read as text"
        ));
    }
    let mut field_type = parsed.unwrap_or_default();
    let reserved = reserved_type(key);
    if let Some(r) = reserved {
        if given.is_some() && field_type != r {
            crate::log(&format!(
                "kalem.yaml: reserved field `{key}` keeps its own type"
            ));
        }
        field_type = r;
    }
    let options = match (field_type, get("options")) {
        (FieldType::Choice, Some(JsonValue::Array(a))) => {
            a.iter().filter_map(scalar_text).collect()
        }
        _ => Vec::new(),
    };
    FieldDef {
        key: key.to_string(),
        name: get("name")
            .and_then(scalar_text)
            .filter(|n| !n.trim().is_empty()),
        field_type,
        options,
        reserved: reserved.is_some(),
    }
}

pub fn field_entry(def: &FieldDef, old: Option<&JsonValue>) -> JsonValue {
    let mut obj = old
        .and_then(JsonValue::as_object)
        .cloned()
        .unwrap_or_default();
    for k in ["type", "name", "options"] {
        obj.remove(k);
    }
    obj.insert(
        "type".into(),
        serde_json::to_value(def.field_type).unwrap_or_default(),
    );
    if let Some(name) = &def.name {
        obj.insert("name".into(), JsonValue::String(name.clone()));
    }
    if def.field_type == FieldType::Choice {
        obj.insert("options".into(), def.options.clone().into());
    }
    JsonValue::Object(obj)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum TagEntry {
    Id(String),
    Def {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(flatten)]
        extra: BTreeMap<String, JsonValue>,
    },
}

fn tag_list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<TagEntry>, D::Error> {
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = Vec<TagEntry>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a list of tags")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while let Some(LenientTag(tag)) = seq.next_element()? {
                out.extend(tag);
            }
            Ok(out)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(V)
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            crate::log("kalem.yaml: a tag list is a mapping, ignored");
            Ok(Vec::new())
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            crate::log(&format!(
                "kalem.yaml: tag list `{v}` is not a list, ignored"
            ));
            Ok(Vec::new())
        }
        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            self.visit_str("…")
        }
        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            self.visit_str("…")
        }
        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            self.visit_str("…")
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            self.visit_str("…")
        }
    }
    d.deserialize_any(V)
}

struct LenientTag(Option<TagEntry>);

impl<'de> Deserialize<'de> for LenientTag {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = LenientTag;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a tag id or { id, name, color }")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<LenientTag, A::Error> {
                let (mut id, mut name, mut color) = (None, None, None);
                let mut extra = BTreeMap::new();
                while let Some(Scalar(key)) = map.next_key()? {
                    match key.as_deref() {
                        Some("id") => id = map.next_value::<Scalar>()?.0,
                        Some("name") => name = map.next_value::<Scalar>()?.0,
                        Some("color") => color = map.next_value::<Scalar>()?.0,
                        Some(k) => {
                            extra.insert(k.to_string(), map.next_value::<JsonValue>()?);
                        }
                        None => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(LenientTag(match id.filter(|i| !i.trim().is_empty()) {
                    Some(id) => Some(TagEntry::Def {
                        id,
                        name,
                        color,
                        extra,
                    }),
                    None => {
                        crate::log("kalem.yaml: a tag without an `id` was skipped");
                        None
                    }
                }))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<LenientTag, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                crate::log("kalem.yaml: a list inside a tag list was skipped");
                Ok(LenientTag(None))
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<LenientTag, D2::Error> {
                d.deserialize_any(V)
            }
            fn visit_unit<E: de::Error>(self) -> Result<LenientTag, E> {
                Ok(LenientTag(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<LenientTag, E> {
                Ok(LenientTag(None))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<LenientTag, E> {
                let id = (!v.trim().is_empty()).then(|| TagEntry::Id(v.to_string()));
                Ok(LenientTag(id))
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<LenientTag, E> {
                self.visit_str(&v.to_string())
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<LenientTag, E> {
                self.visit_str(&v.to_string())
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<LenientTag, E> {
                self.visit_str(&v.to_string())
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<LenientTag, E> {
                self.visit_str(&v.to_string())
            }
        }
        d.deserialize_any(V)
    }
}

struct Scalar(Option<String>);

impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Scalar;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a scalar")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Scalar, E> {
                Ok(Scalar(Some(v.to_string())))
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Scalar, E> {
                Ok(Scalar(Some(v.to_string())))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Scalar, E> {
                Ok(Scalar(Some(v.to_string())))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Scalar, E> {
                Ok(Scalar(Some(v.to_string())))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Scalar, E> {
                Ok(Scalar(Some(v.to_string())))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Scalar, E> {
                Ok(Scalar(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Scalar, E> {
                Ok(Scalar(None))
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Scalar, D2::Error> {
                d.deserialize_any(V)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Scalar, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Scalar(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Scalar, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Scalar(None))
            }
        }
        d.deserialize_any(V)
    }
}

impl TagEntry {
    pub fn resolve(&self, default: fn(&str) -> Ink) -> TagDef {
        match self {
            TagEntry::Id(id) => TagDef {
                id: id.clone(),
                name: None,
                color: default(id),
            },
            TagEntry::Def {
                id, name, color, ..
            } => TagDef {
                id: id.clone(),
                name: name.clone().filter(|n| !n.trim().is_empty()),
                color: match color {
                    Some(c) => serde_json::from_value(JsonValue::String(c.trim().to_lowercase()))
                        .unwrap_or_default(),
                    None => default(id),
                },
            },
        }
    }
}

pub fn status_ink(id: &str) -> Ink {
    match id {
        "draft" | "pencils" => Ink::Ai,
        "revised" | "inks" => Ink::Fuji,
        "rough" => Ink::Kaki,
        "lettered" => Ink::Kuchiba,
        "done" => Ink::Koke,
        _ => Ink::Nezumi,
    }
}

pub fn label_ink(id: &str) -> Ink {
    match id {
        "chapter" => Ink::Kuchiba,
        "interlude" => Ink::Kaki,
        "vn-route" => Ink::Ai,
        _ => Ink::Nezumi,
    }
}

fn format_version() -> u32 {
    FORMAT_VERSION
}

fn default_lang() -> String {
    "en".into()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TargetsFile {
    #[serde(default)]
    pub project: Option<u32>,
    #[serde(default)]
    pub session: Option<u32>,
    #[serde(default)]
    pub unit: CountUnit,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

impl ProjectFile {
    pub fn new(id: String, title: &str) -> Self {
        ProjectFile {
            format: FORMAT_VERSION,
            id,
            title: title.to_string(),
            lang: default_lang(),
            targets: TargetsFile::default(),
            labels: DEFAULT_LABELS
                .iter()
                .map(|s| TagEntry::Id(s.to_string()))
                .collect(),
            statuses: DEFAULT_STATUSES
                .iter()
                .map(|s| TagEntry::Id(s.to_string()))
                .collect(),
            extra: BTreeMap::new(),
            fields: None,
        }
    }

    pub fn label_defs(&self) -> Vec<TagDef> {
        self.labels.iter().map(|e| e.resolve(label_ink)).collect()
    }

    pub fn status_defs(&self) -> Vec<TagDef> {
        self.statuses
            .iter()
            .map(|e| e.resolve(status_ink))
            .collect()
    }

    pub fn field_defs(&self) -> Vec<FieldDef> {
        let structure = super::plot::plot_config(self).structure;
        let mut out = Vec::new();
        for (key, raw) in self.fields.iter().flat_map(|f| &f.0) {
            if structure.is_some() && key == "beat" {
                crate::log("kalem.yaml: field `beat` is the structure's beat field meanwhile");
            } else if is_field_key(key) {
                out.push(field_def(key, raw));
            } else {
                crate::log(&format!(
                    "kalem.yaml: field key `{key}` is not valid, skipped"
                ));
            }
        }
        for (key, field_type) in RESERVED_FIELDS {
            if !out.iter().any(|f: &FieldDef| f.key == *key) {
                out.push(FieldDef {
                    key: key.to_string(),
                    name: None,
                    field_type: *field_type,
                    options: Vec::new(),
                    reserved: true,
                });
            }
        }
        out.extend(structure.as_ref().map(super::plot::beat_field));
        out
    }

    pub fn plotline_defs(&self) -> Vec<PlotlineDef> {
        let Some(JsonValue::Array(list)) = self.extra.get("plotlines") else {
            return Vec::new();
        };
        let text = |v: Option<&JsonValue>| {
            v.and_then(scalar_text)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let mut out: Vec<PlotlineDef> = Vec::new();
        for e in list {
            let (id, name, color) = match e {
                JsonValue::Object(o) => (
                    text(o.get("id")),
                    plotline_name(o.get("name")),
                    plotline_color(o.get("color")),
                ),
                v => (text(Some(v)), None, None),
            };
            match id {
                None => crate::log("kalem.yaml: a plotline without an `id` was skipped"),
                Some(id) if id.chars().count() > 64 || id.contains(['\n', '\r']) => crate::log(
                    "kalem.yaml: a plotline id over 64 chars or with a line break was skipped",
                ),
                Some(id) if out.iter().any(|p| p.id == id) => crate::log(&format!(
                    "kalem.yaml: plotline `{id}` is listed twice; the first one is kept"
                )),
                Some(id) => out.push(PlotlineDef { id, name, color }),
            }
        }
        out
    }

    pub fn codex_kind_defs(&self) -> Vec<crate::model::CodexKindDef> {
        use crate::codex::kinds;
        let Some(JsonValue::Array(list)) = self.extra.get("codex_kinds") else {
            return Vec::new();
        };
        let mut out: Vec<crate::model::CodexKindDef> = Vec::new();
        for e in list {
            let (id, name, color) = match e {
                JsonValue::Object(o) => (
                    o.get("id").and_then(scalar_text),
                    o.get("name").and_then(scalar_text),
                    o.get("color")
                        .and_then(|c| serde_json::from_value::<Ink>(c.clone()).ok()),
                ),
                v => (scalar_text(v), None, None),
            };
            let id = id.map(|s| s.trim().to_string()).unwrap_or_default();
            if !kinds::is_custom_id(&id) {
                crate::log(&format!(
                    "kalem.yaml: codex kind `{id}` skipped: not a usable kind id"
                ));
                continue;
            }
            if out.iter().any(|k| k.id == id) {
                crate::log(&format!(
                    "kalem.yaml: codex kind `{id}` is listed twice; the first one is kept"
                ));
                continue;
            }
            let name = name
                .map(|n| kinds::clean_name(&n))
                .filter(|n| !n.is_empty());
            out.push(crate::model::CodexKindDef {
                name: name.unwrap_or_else(|| id.clone()),
                id,
                color: color.unwrap_or(kinds::DEFAULT_INK),
                listed: true,
            });
        }
        out
    }

    pub fn targets(&self) -> Targets {
        Targets {
            project: self.targets.project,
            session: self.targets.session,
            unit: self.targets.unit,
        }
    }
}

pub fn plotline_color(v: Option<&JsonValue>) -> Option<String> {
    let raw = v.and_then(scalar_text)?;
    let ink = raw.trim();
    if crate::model::is_plotline_ink(ink) {
        return Some(ink.to_string());
    }
    crate::log(&format!(
        "kalem.yaml: plotline color `{ink}` is not one of the plotline inks, ignored"
    ));
    None
}

pub fn plotline_name(v: Option<&JsonValue>) -> Option<String> {
    let name = v.and_then(scalar_text).filter(|s| !s.trim().is_empty())?;
    if !name.contains(['\n', '\r']) {
        return Some(name);
    }
    Some(
        name.split(['\n', '\r'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
    )
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Front {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synopsis: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        serialize_with = "flow_seq"
    )]
    pub keywords: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<u32>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        serialize_with = "flow_values"
    )]
    pub meta: BTreeMap<String, JsonValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trashed_from: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

impl Front {
    pub fn doc_type(&self) -> Option<String> {
        self.extra
            .get(TYPE_KEY)
            .and_then(JsonValue::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    pub fn compile_included(&self) -> bool {
        self.extra.get(COMPILE_KEY).and_then(JsonValue::as_bool) != Some(false)
    }

    pub fn comic_meta(&self) -> Option<ComicDocMeta> {
        let format = self
            .extra
            .get(COMIC_FORMAT_KEY)
            .and_then(JsonValue::as_str)
            .and_then(parse_format);
        let first_page_side = self
            .extra
            .get(FIRST_PAGE_SIDE_KEY)
            .and_then(JsonValue::as_str)
            .and_then(parse_side);
        let first_folio = self
            .extra
            .get(FIRST_FOLIO_KEY)
            .and_then(JsonValue::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| (1..=crate::storyboard::engine::MAX_FIRST_FOLIO).contains(&n));
        let page_target = self
            .extra
            .get(PAGE_TARGET_KEY)
            .and_then(JsonValue::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| (1..=500).contains(&n));
        let meta = ComicDocMeta {
            format,
            first_page_side,
            first_folio,
            page_target,
        };
        (!meta.is_empty()).then_some(meta)
    }

    pub fn author_note_before(&self) -> Option<String> {
        self.author_note(AUTHOR_NOTE_BEFORE_KEY)
    }

    pub fn author_note_after(&self) -> Option<String> {
        self.author_note(AUTHOR_NOTE_AFTER_KEY)
    }

    fn author_note(&self, key: &str) -> Option<String> {
        match self.extra.get(key) {
            Some(JsonValue::String(s)) => clean_author_note(s),
            Some(JsonValue::Null) | None => None,
            Some(_) => {
                crate::log(&format!(
                    "frontmatter: `{key}` is not text, preserved untouched"
                ));
                None
            }
        }
    }

    pub fn to_meta(&self, fallback_title: &str) -> DocMeta {
        DocMeta {
            id: self.id.clone().unwrap_or_default(),
            title: self.title_or(fallback_title),
            label: self.label.clone(),
            status: self.status.clone(),
            synopsis: self.synopsis.clone(),
            keywords: self.keywords.clone(),
            target: self.target,
            meta: self.meta.clone(),
            trashed_from: self.trashed_from.clone(),
            doc_type: self.doc_type(),
            compile: self.compile_included(),
            comic: self.comic_meta(),
            author_note_before: self.author_note_before(),
            author_note_after: self.author_note_after(),
        }
    }

    pub fn title_or(&self, fallback: &str) -> String {
        match self.title.as_deref() {
            Some(t) if !t.trim().is_empty() => t.to_string(),
            _ => fallback.to_string(),
        }
    }

    pub fn apply(&mut self, patch: &MetaPatch) {
        if let Some(v) = &patch.label {
            self.label = v.clone();
        }
        if let Some(v) = &patch.status {
            self.status = v.clone();
        }
        if let Some(v) = &patch.synopsis {
            self.synopsis = v.clone();
        }
        if let Some(v) = &patch.keywords {
            self.keywords = v.clone();
        }
        if let Some(v) = patch.target {
            self.target = v;
        }
        for (key, value) in patch.meta.iter().flatten() {
            match value {
                Some(v) => self.meta.insert(key.clone(), v.clone()),
                None => self.meta.remove(key),
            };
        }
        let was_comic = self.doc_type().as_deref() == Some("comic");
        if let Some(v) = &patch.doc_type {
            match v.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(t) => {
                    self.extra
                        .insert(TYPE_KEY.into(), JsonValue::String(t.to_string()));
                }
                None => {
                    self.extra.remove(TYPE_KEY);
                }
            }
        }
        let is_comic = self.doc_type().as_deref() == Some("comic");
        match patch.compile {
            Some(Some(false)) => {
                self.extra
                    .insert(COMPILE_KEY.into(), JsonValue::Bool(false));
            }
            Some(_) => {
                self.extra.remove(COMPILE_KEY);
            }
            None if !was_comic && is_comic => {
                self.extra
                    .insert(COMPILE_KEY.into(), JsonValue::Bool(false));
            }
            None if was_comic && !is_comic => {
                self.extra.remove(COMPILE_KEY);
            }
            None => {}
        }
        if let Some(comic) = &patch.comic {
            if let Some(f) = comic.format {
                match f {
                    Some(v) => self.extra.insert(
                        COMIC_FORMAT_KEY.into(),
                        JsonValue::String(format_name(v).into()),
                    ),
                    None => self.extra.remove(COMIC_FORMAT_KEY),
                };
            }
            if let Some(s) = comic.first_page_side {
                match s {
                    Some(v) => self.extra.insert(
                        FIRST_PAGE_SIDE_KEY.into(),
                        JsonValue::String(side_name(v).into()),
                    ),
                    None => self.extra.remove(FIRST_PAGE_SIDE_KEY),
                };
            }
            if let Some(n) = comic.first_folio {
                match n.filter(|&v| (1..=crate::storyboard::engine::MAX_FIRST_FOLIO).contains(&v)) {
                    Some(v) => self.extra.insert(FIRST_FOLIO_KEY.into(), v.into()),
                    None => self.extra.remove(FIRST_FOLIO_KEY),
                };
            }
            if let Some(n) = comic.page_target {
                match n.filter(|&v| (1..=500).contains(&v)) {
                    Some(v) => self.extra.insert(PAGE_TARGET_KEY.into(), v.into()),
                    None => self.extra.remove(PAGE_TARGET_KEY),
                };
            }
        }
        for (key, val) in [
            (AUTHOR_NOTE_BEFORE_KEY, &patch.author_note_before),
            (AUTHOR_NOTE_AFTER_KEY, &patch.author_note_after),
        ] {
            if let Some(note) = val {
                match note.as_deref().and_then(clean_author_note) {
                    Some(v) => self.extra.insert(key.into(), JsonValue::String(v)),
                    None => self.extra.remove(key),
                };
            }
        }
    }

    pub fn to_block(&self) -> Vec<u8> {
        super::frontmatter::block(&to_yaml(self))
    }
}

pub const COMPILE_KEY: &str = "compile";
pub const TYPE_KEY: &str = "type";
pub const COMIC_FORMAT_KEY: &str = "comic_format";
pub const FIRST_PAGE_SIDE_KEY: &str = "first_page_side";
pub const FIRST_FOLIO_KEY: &str = "first_folio";
pub const PAGE_TARGET_KEY: &str = "page_target";
pub const AUTHOR_NOTE_BEFORE_KEY: &str = "author_note_before";
pub const AUTHOR_NOTE_AFTER_KEY: &str = "author_note_after";
pub const AUTHOR_NOTE_MAX_CHARS: usize = 4_000;

pub fn clean_author_note(raw: &str) -> Option<String> {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let filtered: String = normalized
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || (c >= ' ' && c != '\x7f'))
        .collect();
    let lines: Vec<&str> = filtered.split('\n').collect();
    let start = lines.iter().position(|l| !l.trim().is_empty())?;
    let end = lines.iter().rposition(|l| !l.trim().is_empty())?;
    let out = lines[start..=end].join("\n");
    (!out.is_empty()).then_some(out)
}

pub fn normalize_author_note(raw: &str) -> crate::Result<Option<String>> {
    let Some(cleaned) = clean_author_note(raw) else {
        return Ok(None);
    };
    if cleaned.chars().count() > AUTHOR_NOTE_MAX_CHARS {
        return Err(crate::Error::Invalid(
            "author note is too long (max 4,000 characters)".into(),
        ));
    }
    Ok(Some(cleaned))
}

pub fn normalize_author_notes_patch(is_folder: bool, patch: &mut MetaPatch) -> crate::Result<()> {
    if is_folder && (patch.author_note_before.is_some() || patch.author_note_after.is_some()) {
        return Err(crate::Error::Invalid(
            "author notes belong on scenes, not folders".into(),
        ));
    }
    for slot in [&mut patch.author_note_before, &mut patch.author_note_after] {
        if let Some(Some(raw)) = slot {
            *slot = Some(normalize_author_note(raw)?);
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FolderFile {
    #[serde(flatten)]
    pub front: Front,
    #[serde(default, serialize_with = "flow_seq")]
    pub order: Vec<String>,
}

impl FolderFile {
    pub fn to_bytes(&self) -> Vec<u8> {
        to_yaml(self).into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn new_project_file_yaml() {
        let p = ProjectFile::new("p3x8c1qe".into(), "Bintang: a \"tale\"");
        insta::assert_snapshot!(to_yaml(&p), @r#"
        format: 1
        id: p3x8c1qe
        title: "Bintang: a \"tale\""
        lang: en
        targets: {project: null, session: null, unit: words}
        labels: [scene, chapter, interlude]
        statuses: [todo, draft, revised, done]
        "#);
    }

    #[test]
    fn project_file_keeps_unknown_keys() {
        let src = "format: 1\nid: p3x8c1qe\ntitle: X\ntargets: { project: 90000, unit: chars }\nplotlines:\n  - { id: main, name: Main plot }\n";
        let p: ProjectFile = project_from_yaml(src.as_bytes()).unwrap();
        assert_eq!(p.targets.project, Some(90000));
        assert_eq!(p.targets.unit, CountUnit::Chars);
        assert_eq!(p.lang, "en");
        assert_eq!(
            p.extra["plotlines"],
            json!([{"id": "main", "name": "Main plot"}])
        );
        let again: ProjectFile = project_from_yaml(to_yaml(&p).as_bytes()).unwrap();
        assert_eq!(again, p);
    }

    #[test]
    fn tag_entries_plain_or_defined() {
        let src = "format: 1\nid: p3x8c1qe\nstatuses:\n  - todo\n  - { id: idea, name: Idea, color: Kaki }\n  - { id: draft }\n  - { id: odd, color: neon }\nlabels: [scene, chapter]\n";
        let p: ProjectFile = project_from_yaml(src.as_bytes()).unwrap();
        let s = p.status_defs();
        let pick = |i: usize| (s[i].id.as_str(), s[i].name.as_deref(), s[i].color);
        assert_eq!(pick(0), ("todo", None, Ink::Nezumi));
        assert_eq!(pick(1), ("idea", Some("Idea"), Ink::Kaki));
        assert_eq!(pick(2), ("draft", None, Ink::Ai));
        assert_eq!(pick(3), ("odd", None, Ink::Nezumi));
        assert_eq!(p.label_defs()[1].color, Ink::Kuchiba);
        let again: ProjectFile = project_from_yaml(to_yaml(&p).as_bytes()).unwrap();
        assert_eq!(again, p);
    }

    #[test]
    fn front_round_trip_and_flow_keywords() {
        let src = "id: k7f3q2xd\ntitle: 駅のホーム\nstatus: draft\nkeywords: [night, rain]\ntarget: 2500\nmeta:\n  pov: m4ta8ke1\n  plotlines: [main]\ncustom: kept\n";
        let f: Front = from_yaml(src.as_bytes()).unwrap();
        assert_eq!(f.target, Some(2500));
        assert_eq!(f.extra["custom"], json!("kept"));
        let out = to_yaml(&f);
        assert!(out.contains("keywords: [night, rain]\n"), "{out}");
        assert_eq!(from_yaml::<Front>(out.as_bytes()).unwrap(), f);
    }

    #[test]
    fn empty_yaml_is_default_front() {
        assert_eq!(from_yaml::<Front>(b"").unwrap(), Front::default());
        assert!(from_yaml::<Front>(b"title: [unclosed\n").is_err());
    }

    #[test]
    fn apply_patch() {
        let mut f = Front {
            label: Some("scene".into()),
            synopsis: Some("old".into()),
            meta: BTreeMap::from([("pov".into(), json!("a")), ("loc".into(), json!("b"))]),
            ..Default::default()
        };
        let patch: MetaPatch = serde_json::from_value(json!({
            "status": "draft", "synopsis": null, "keywords": ["x"],
            "meta": {"pov": "c", "loc": null, "new": 1}
        }))
        .unwrap();
        f.apply(&patch);
        assert_eq!(f.label.as_deref(), Some("scene"));
        assert_eq!(f.status.as_deref(), Some("draft"));
        assert_eq!(f.synopsis, None);
        assert_eq!(f.keywords, ["x"]);
        assert_eq!(
            f.meta,
            BTreeMap::from([("pov".into(), json!("c")), ("new".into(), json!(1))])
        );
    }

    #[test]
    fn folder_file_order_last_and_flow() {
        let f = FolderFile {
            front: Front {
                id: Some("c2m9v4pa".into()),
                title: Some("Bab 1".into()),
                ..Default::default()
            },
            order: vec!["k7f3q2xd".into(), "r8w1n0te".into()],
        };
        let y = to_yaml(&f);
        assert_eq!(
            y,
            "id: c2m9v4pa\ntitle: Bab 1\norder: [k7f3q2xd, r8w1n0te]\n"
        );
        assert_eq!(from_yaml::<FolderFile>(y.as_bytes()).unwrap(), f);
    }

    #[test]
    fn gitattributes_mark_each_binary_type_on_its_own_line() {
        let lines: Vec<&str> = GITATTRIBUTES.lines().collect();
        assert_eq!(lines[0], "* text=auto eol=lf");
        for ext in [
            "pdf", "png", "jpg", "jpeg", "gif", "webp", "heic", "docx", "epub", "zip",
        ] {
            assert!(
                lines.contains(&format!("*.{ext} binary").as_str()),
                "*.{ext}"
            );
        }
        for l in &lines[1..] {
            assert_eq!(l.split_whitespace().count(), 2, "one pattern per line: {l}");
        }
    }

    #[test]
    fn order_line_replacement() {
        let src = b"id: c2m9v4pa # chapter\ntitle: X\norder: [a, b]\nsynopsis: s\n";
        let out = replace_order_line(src, &["b".into(), "a".into()]).unwrap();
        assert_eq!(
            out,
            b"id: c2m9v4pa # chapter\ntitle: X\norder: [b, a]\nsynopsis: s\n"
        );
        let crlf = replace_order_line(b"order: []\r\n", &["a".into()]).unwrap();
        assert_eq!(crlf, b"order: [a]\r\n");
        assert_eq!(
            replace_order_line(b"order: [a]", &[]).unwrap(),
            b"order: []"
        );
        assert_eq!(replace_order_line(b"order:\n  - a\n", &[]), None);
        assert_eq!(replace_order_line(b"title: x\n", &[]), None);
    }

    #[test]
    fn targets_line_replacement() {
        let t = TargetsFile {
            project: Some(90000),
            session: None,
            unit: CountUnit::Chars,
            ..Default::default()
        };
        let src = b"format: 1 # v\r\ntargets: { project: 1, unit: words }\r\nlabels: [scene]\r\n";
        assert_eq!(
            replace_targets_line(src, &t).unwrap(),
            b"format: 1 # v\r\ntargets: {project: 90000, session: null, unit: chars}\r\nlabels: [scene]\r\n"
        );
        let flow = "targets: {project: 90000, session: null, unit: chars}";
        let set = |src: &str| {
            replace_targets_line(src.as_bytes(), &t).map(|b| String::from_utf8(b).unwrap())
        };
        assert_eq!(
            set("# my novel\nid: x\ntargets: { project: 1 }   # NaNoWriMo\nlabels: [a] # l\n")
                .unwrap(),
            format!("# my novel\nid: x\n{flow}   # NaNoWriMo\nlabels: [a] # l\n")
        );
        assert_eq!(
            set("id: x\ntargets: # t\n  project: 1\n  unit: words\nlabels:\n  - a\n").unwrap(),
            format!("id: x\n{flow} # t\nlabels:\n  - a\n")
        );
        assert_eq!(
            set("format: 1\nid: x\ntitle: T\nlabels: [a]\n").unwrap(),
            format!("format: 1\nid: x\ntitle: T\n{flow}\nlabels: [a]\n")
        );
        assert_eq!(set("id: x").unwrap(), format!("id: x\n{flow}\n"));
        assert_eq!(set("# only\r\n").unwrap(), format!("{flow}\r\n# only\r\n"));
        assert_eq!(
            set("targets_x: 1\n").unwrap(),
            format!("{flow}\ntargets_x: 1\n")
        );
        assert_eq!(set("targets: {}\ntargets: {}\n"), None);
        assert_eq!(trailing_comment(" {a: 'x # y'} # c"), " # c");
        assert_eq!(trailing_comment(" {a: 'x # y'}"), "");
        assert_eq!(trailing_comment(" # only a comment"), " # only a comment");
    }

    #[test]
    fn targets_keep_unknown_keys() {
        let src =
            "id: x\ntargets: {project: 90000, session: 1000, unit: words, deadline: 2026-12-01}\n";
        let mut p = project_from_yaml(src.as_bytes()).unwrap();
        assert_eq!(p.targets.extra["deadline"], json!("2026-12-01"));
        p.targets.project = Some(50000);
        let out = replace_targets_line(src.as_bytes(), &p.targets).unwrap();
        assert_eq!(project_from_yaml(&out).unwrap(), p);
        let out = String::from_utf8(out).unwrap();
        assert!(
            out.contains("project: 50000") && out.contains("deadline"),
            "{out}"
        );
    }

    #[test]
    fn tag_lists_never_fail_the_file() {
        let src = "id: x\nstatuses: [todo, 2, Yes, ~, y, '', {id: d2, name: 2024}, {id: 3, name: Three}, {id: x, color: 7}, {name: NoId}, [a, b], {id: z, extra: [1]}]\nlabels: [scene, ~]\n";
        let p = project_from_yaml(src.as_bytes()).unwrap();
        let s = p.status_defs();
        let ids: Vec<&str> = s.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["todo", "2", "Yes", "y", "d2", "3", "x", "z"]);
        assert_eq!(s[4].name.as_deref(), Some("2024"));
        assert_eq!(s[5].name.as_deref(), Some("Three"));
        assert_eq!(s[6].color, Ink::Nezumi);
        assert_eq!(p.label_defs().len(), 1);
        let again = project_from_yaml(to_yaml(&p).as_bytes()).unwrap();
        assert_eq!(again.statuses, p.statuses);
        for odd in [
            "statuses: draft\n",
            "statuses: ~\n",
            "statuses: {a: 1}\n",
            "statuses:\n",
        ] {
            let p = project_from_yaml(format!("id: x\n{odd}").as_bytes()).unwrap();
            assert!(p.statuses.is_empty(), "{odd}");
        }
    }

    #[test]
    fn braces_get_inner_spaces_outside_quotes() {
        assert_eq!(
            space_braces("{a: 1, b: {c: [x]}}"),
            "{ a: 1, b: { c: [x] } }"
        );
        assert_eq!(
            space_braces("{a: '{x}', b: \"}\\\"\"}"),
            "{ a: '{x}', b: \"}\\\"\" }"
        );
        assert_eq!(
            space_braces("{name: Kai's letters}"),
            "{ name: Kai's letters }"
        );
        assert_eq!(space_braces("{a: {}}"), "{ a: {} }");
    }

    #[test]
    fn fields_block_replacement() {
        let old = FieldsMap(vec![("pov".into(), json!({"type": "codex-ref"}))]);
        let new = FieldsMap(vec![
            ("pov".into(), json!({"type": "codex-ref"})),
            ("mood".into(), json!({"type": "text"})),
        ]);
        let set = |src: &str| {
            replace_fields_block(src.as_bytes(), &old, &new).map(|b| String::from_utf8(b).unwrap())
        };
        assert_eq!(
            set("id: x\nfields: # f\n  pov:   { type: codex-ref }  # who\nother: 1\n").unwrap(),
            "id: x\nfields: # f\n  pov:   { type: codex-ref }  # who\n  mood: { type: text }\nother: 1\n"
        );
        assert_eq!(
            set("id: x\r\nfields: {pov: {type: codex-ref}}\r\n").unwrap(),
            "id: x\r\nfields:\r\n  pov: { type: codex-ref }\r\n  mood: { type: text }\r\n"
        );
        assert_eq!(
            set("id: x\nstatuses: [a]\nz: 1").unwrap(),
            "id: x\nstatuses: [a]\nfields:\n  pov: { type: codex-ref }\n  mood: { type: text }\nz: 1"
        );
        assert_eq!(set("fields: {}\nfields: {}\n"), None);
    }
}
