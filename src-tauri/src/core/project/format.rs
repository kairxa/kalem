use std::collections::BTreeMap;

use std::fmt;

use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value as JsonValue;

use crate::core::model::{
    CountUnit, DocMeta, FieldDef, FieldType, Ink, MetaPatch, PlotlineDef, TagDef, Targets,
};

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
                        _ => crate::core::log("kalem.yaml: a field with no usable key was skipped"),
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
                crate::core::log("kalem.yaml: `fields` is not a mapping, ignored");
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
        crate::core::log(&format!(
            "kalem.yaml: field `{key}` has unknown type `{t}`, read as text"
        ));
    }
    let mut field_type = parsed.unwrap_or_default();
    let reserved = reserved_type(key);
    if let Some(r) = reserved {
        if given.is_some() && field_type != r {
            crate::core::log(&format!(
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
            crate::core::log("kalem.yaml: a tag list is a mapping, ignored");
            Ok(Vec::new())
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            crate::core::log(&format!(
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
                        crate::core::log("kalem.yaml: a tag without an `id` was skipped");
                        None
                    }
                }))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<LenientTag, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                crate::core::log("kalem.yaml: a list inside a tag list was skipped");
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
        "draft" => Ink::Ai,
        "revised" => Ink::Fuji,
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
                crate::core::log(
                    "kalem.yaml: field `beat` is the structure's beat field meanwhile",
                );
            } else if is_field_key(key) {
                out.push(field_def(key, raw));
            } else {
                crate::core::log(&format!(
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
                None => crate::core::log("kalem.yaml: a plotline without an `id` was skipped"),
                Some(id) if id.chars().count() > 64 || id.contains(['\n', '\r']) => {
                    crate::core::log(
                        "kalem.yaml: a plotline id over 64 chars or with a line break was skipped",
                    )
                }
                Some(id) if out.iter().any(|p| p.id == id) => crate::core::log(&format!(
                    "kalem.yaml: plotline `{id}` is listed twice; the first one is kept"
                )),
                Some(id) => out.push(PlotlineDef { id, name, color }),
            }
        }
        out
    }

    pub fn codex_kind_defs(&self) -> Vec<crate::core::model::CodexKindDef> {
        use crate::core::codex::kinds;
        let Some(JsonValue::Array(list)) = self.extra.get("codex_kinds") else {
            return Vec::new();
        };
        let mut out: Vec<crate::core::model::CodexKindDef> = Vec::new();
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
                crate::core::log(&format!(
                    "kalem.yaml: codex kind `{id}` skipped: not a usable kind id"
                ));
                continue;
            }
            if out.iter().any(|k| k.id == id) {
                crate::core::log(&format!(
                    "kalem.yaml: codex kind `{id}` is listed twice; the first one is kept"
                ));
                continue;
            }
            let name = name
                .map(|n| kinds::clean_name(&n))
                .filter(|n| !n.is_empty());
            out.push(crate::core::model::CodexKindDef {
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
    if crate::core::model::is_plotline_ink(ink) {
        return Some(ink.to_string());
    }
    crate::core::log(&format!(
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
        match patch.compile {
            Some(Some(false)) => {
                self.extra
                    .insert(COMPILE_KEY.into(), JsonValue::Bool(false));
            }
            Some(_) => {
                self.extra.remove(COMPILE_KEY);
            }
            None => {}
        }
    }

    pub fn to_block(&self) -> Vec<u8> {
        super::frontmatter::block(&to_yaml(self))
    }
}

pub const COMPILE_KEY: &str = "compile";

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

pub fn replace_order_line(file: &[u8], order: &[String]) -> Option<Vec<u8>> {
    replace_flow_line(file, "order", ('[', ']'), &to_yaml(&OrderOnly { order }))
}

pub fn replace_targets_line(file: &[u8], targets: &TargetsFile) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(file).ok()?;
    let yaml = to_yaml(&TargetsOnly { targets });
    let new = yaml.strip_suffix('\n').unwrap_or(&yaml);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let nl = lines
        .first()
        .filter(|l| l.ends_with("\r\n"))
        .map_or("\n", |_| "\r\n");
    let at = |key: &str| top_level_line(&lines, key);
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match at("targets") {
        Some(Err(())) => return None,
        Some(Ok(i)) => {
            let end = entry_end(&lines, i);
            let head = lines[i].trim_end_matches(['\n', '\r']);
            let comment = trailing_comment(&head["targets:".len()..]);
            let ending = &lines[end - 1][lines[end - 1].trim_end_matches(['\n', '\r']).len()..];
            out.splice(i..end, [format!("{new}{comment}{ending}")]);
        }
        None => {
            let after = ["lang", "title", "id", "format"]
                .iter()
                .find_map(|k| at(k).and_then(Result::ok));
            let i = after.map_or(0, |i| entry_end(&lines, i));
            if i > 0 && !out[i - 1].ends_with('\n') {
                out[i - 1].push_str(nl);
            }
            out.insert(i, format!("{new}{nl}"));
        }
    }
    Some(out.concat().into_bytes())
}

pub fn replace_fields_block(file: &[u8], old: &FieldsMap, new: &FieldsMap) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(file).ok()?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let nl = lines
        .first()
        .filter(|l| l.ends_with("\r\n"))
        .map_or("\n", |_| "\r\n");
    let key_line = |key: &str, start: usize, end: usize| -> Option<usize> {
        let prefix = format!("{}:", to_yaml(&key).trim_end());
        (start..end).find(|&i| {
            let l = lines[i].trim_start_matches(' ');
            l.len() < lines[i].len()
                && l.strip_prefix(prefix.as_str())
                    .is_some_and(|r| r.starts_with([' ', '\r', '\n']) || r.is_empty())
        })
    };
    let kept = |key: &str, start: usize, end: usize| -> Option<String> {
        let i = key_line(key, start, end)?;
        let indent = lines[i].len() - lines[i].trim_start_matches(' ').len();
        let continued = lines.get(i + 1).is_some_and(|n| {
            i + 1 < end && n.len() - n.trim_start_matches([' ', '\t']).len() > indent
        });
        (!continued).then(|| lines[i].trim_end_matches(['\n', '\r']).to_string())
    };
    let block = |start: usize, end: usize| -> Vec<String> {
        let starts: Vec<(usize, &str)> = old
            .0
            .iter()
            .filter_map(|(k, _)| key_line(k, start, end).map(|i| (i, k.as_str())))
            .collect();
        let mut comments: Vec<(Option<&str>, String)> = (start..end)
            .filter(|&i| lines[i].trim_start().starts_with('#'))
            .map(|i| {
                let below = starts
                    .iter()
                    .filter(|(s, _)| *s > i)
                    .min_by_key(|(s, _)| *s);
                let line = lines[i].trim_end_matches(['\n', '\r']);
                (below.map(|(_, k)| *k), format!("{line}{nl}"))
            })
            .collect();
        let mut out = Vec::new();
        for (k, v) in &new.0 {
            comments.retain(|(anchor, c)| {
                let here = *anchor == Some(k.as_str());
                if here {
                    out.push(c.clone());
                }
                !here
            });
            let same = old.get(k) == Some(v);
            let line = same
                .then(|| kept(k, start, end))
                .flatten()
                .unwrap_or_else(|| field_line(k, v));
            out.push(format!("{line}{nl}"));
        }
        out.extend(comments.into_iter().map(|(_, c)| c));
        out
    };
    let at = |key: &str| top_level_line(&lines, key);
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match at("fields") {
        Some(Err(())) => return None,
        Some(Ok(i)) => {
            let end = entry_end(&lines, i);
            let head = lines[i].trim_end_matches(['\n', '\r']);
            let comment = trailing_comment(&head["fields:".len()..]);
            let mut new_lines = vec![format!("fields:{comment}{nl}")];
            new_lines.extend(block(i + 1, end));
            out.splice(i..end, new_lines);
        }
        None => {
            let after = [
                "plotlines",
                "statuses",
                "labels",
                "targets",
                "lang",
                "title",
                "id",
            ]
            .iter()
            .find_map(|k| at(k).and_then(Result::ok));
            let i = after.map_or(lines.len(), |i| entry_end(&lines, i));
            if i > 0 && !out[i - 1].ends_with('\n') {
                out[i - 1].push_str(nl);
            }
            let mut new_lines = vec![format!("fields:{nl}")];
            new_lines.extend(block(0, 0));
            out.splice(i..i, new_lines);
        }
    }
    Some(out.concat().into_bytes())
}

pub fn top_level_line<S: AsRef<str>>(lines: &[S], key: &str) -> Option<Result<usize, ()>> {
    let prefix = format!("{key}:");
    let mut hits = lines
        .iter()
        .map(AsRef::as_ref)
        .enumerate()
        .filter(|(_, l)| {
            l.strip_prefix(prefix.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t', '\r', '\n']))
        });
    let first = hits.next()?.0;
    Some(if hits.next().is_some() {
        Err(())
    } else {
        Ok(first)
    })
}

pub fn entry_end<S: AsRef<str>>(lines: &[S], i: usize) -> usize {
    let mut end = i + 1;
    while lines
        .get(end)
        .is_some_and(|l| l.as_ref().starts_with([' ', '\t']))
    {
        end += 1;
    }
    end
}

pub fn trailing_comment(value: &str) -> &str {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut prev = ' ';
    let mut chars = value.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match quote {
            Some('"') if c == '\\' => {
                let _ = chars.next();
                prev = ' ';
                continue;
            }
            Some('\'') if c == '\'' && chars.peek().is_some_and(|(_, next)| *next == '\'') => {
                let _ = chars.next();
                prev = '\'';
                continue;
            }
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                '\'' | '"' if matches!(prev, ' ' | '\t' | ':' | ',' | '[' | '{' | '-') => {
                    quote = Some(c);
                }
                '[' | '{' => depth += 1,
                ']' | '}' => depth -= 1,
                '#' if depth == 0 && (prev == ' ' || prev == '\t') => {
                    let start = value[..i].trim_end().len();
                    return &value[start..];
                }
                _ => {}
            },
        }
        prev = c;
    }
    ""
}

fn replace_flow_line(
    file: &[u8],
    key: &str,
    brackets: (char, char),
    yaml: &str,
) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(file).ok()?;
    let prefix = format!("{key}:");
    let mut out = String::with_capacity(text.len() + 16);
    let mut found = false;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        if let Some(value) = content.strip_prefix(prefix.as_str()) {
            let value = value.trim();
            if found || !(value.starts_with(brackets.0) && value.ends_with(brackets.1)) {
                return None;
            }
            found = true;
            out.push_str(yaml.strip_suffix('\n').unwrap_or(yaml));
            out.push_str(&line[content.len()..]);
        } else {
            out.push_str(line);
        }
    }
    found.then(|| out.into_bytes())
}

#[derive(Serialize)]
struct OrderOnly<'a> {
    #[serde(serialize_with = "flow_seq")]
    order: &'a [String],
}

#[derive(Serialize)]
struct TargetsOnly<'a> {
    #[serde(serialize_with = "flow_map")]
    targets: &'a TargetsFile,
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
