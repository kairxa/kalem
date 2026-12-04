use serde::{Serialize, Serializer};
use serde_json::{Map, Value as JsonValue};

use super::default_preset;
use crate::core::model::{
    CompileComments, CompileConfig, CompileFormat, CompileParagraphs, CompilePreset, CompileScope,
    CompileSuggestions, PageSize,
};
use crate::core::project::format::{
    self, ProjectFile, entry_end, scalar_text, space_braces, top_level_line, trailing_comment,
};
use crate::core::project::frontmatter::set_top_line;
use crate::core::{Error, Result, log};

const KEYS: [&str; 9] = [
    "scope",
    "front_matter",
    "paragraphs",
    "page",
    "font",
    "running_heads",
    "page_numbers",
    "comments",
    "suggestions",
];

pub fn read(file: &ProjectFile) -> CompileConfig {
    let author = file.extra.get("author").and_then(author_text);
    let block = match file.extra.get("compile") {
        None | Some(JsonValue::Null) => None,
        Some(JsonValue::Object(m)) => Some(m),
        Some(_) => {
            log("kalem.yaml: `compile:` is not a mapping, using the defaults");
            None
        }
    };
    let last = block.and_then(|b| b.get("last")).and_then(|v| {
        let f = v.as_str().and_then(format_named);
        if f.is_none() && !v.is_null() {
            log(&format!("kalem.yaml: compile last `{v}` is unknown"));
        }
        f
    });
    let presets = CompileFormat::ALL
        .into_iter()
        .map(|f| match block.and_then(|b| b.get(f.extension())) {
            Some(v) => preset_from(f, v),
            None => default_preset(f),
        })
        .collect();
    CompileConfig {
        author,
        last,
        presets,
    }
}

pub fn validate(config: &CompileConfig) -> Result<CompileConfig> {
    let mut presets = Vec::new();
    for f in CompileFormat::ALL {
        let mut found = config.presets.iter().filter(|p| p.format == f);
        match (found.next(), found.next()) {
            (Some(p), None) => presets.push(p.clone()),
            _ => {
                return Err(Error::Invalid(format!(
                    "exactly one {} preset is needed",
                    f.extension()
                )));
            }
        }
    }
    if config.presets.len() != presets.len() {
        return Err(Error::Invalid("one preset per format".into()));
    }
    for p in &presets {
        if let CompileScope::Folder { id } | CompileScope::Collection { id } = &p.scope
            && id.trim().is_empty()
        {
            return Err(Error::Invalid("the scope has no id".into()));
        }
        if p.font.trim().is_empty() {
            return Err(Error::Invalid("the font is blank".into()));
        }
    }
    let author = config
        .author
        .as_deref()
        .map(|a| a.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|a| !a.is_empty());
    Ok(CompileConfig {
        author,
        last: config.last,
        presets,
    })
}

pub fn edit(raw: &[u8], file: &ProjectFile, want: &CompileConfig) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(raw).ok()?;
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let old = read(file);
    if old.author != want.author {
        let line = want.author.as_ref().map(|a| one_line("author", a));
        set_top_line(
            &mut lines,
            nl,
            "author",
            line,
            &["format", "id", "title", "author"],
        )?;
    }
    let raw_block = file.extra.get("compile").and_then(JsonValue::as_object);
    match top_level_line(&lines, "compile") {
        Some(Err(())) => return None,
        None => {
            if let Some(last) = lines.last_mut()
                && !last.ends_with('\n')
            {
                last.push_str(nl);
            }
            lines.push(format!("compile:{nl}"));
            if let Some(f) = want.last {
                lines.push(format!("  last: {}{nl}", f.extension()));
            }
            for p in &want.presets {
                lines.push(format!("{}{nl}", preset_line("  ", p, None)));
            }
        }
        Some(Ok(i)) => {
            let head = lines[i].trim_end_matches(['\n', '\r']);
            let value = &head["compile:".len()..];
            if !value[..value.len() - trailing_comment(value).len()]
                .trim()
                .is_empty()
            {
                return None;
            }
            edit_block(&mut lines, nl, i, &old, want, raw_block)?;
        }
    }
    Some(lines.concat().into_bytes())
}

pub fn reserialise(file: &ProjectFile, want: &CompileConfig) -> Vec<u8> {
    let mut file = file.clone();
    match &want.author {
        Some(a) => file.extra.insert("author".into(), a.clone().into()),
        None => file.extra.remove("author"),
    };
    let mut block = file
        .extra
        .get("compile")
        .and_then(JsonValue::as_object)
        .cloned()
        .unwrap_or_default();
    match want.last {
        Some(f) => block.insert("last".into(), f.extension().into()),
        None => block.remove("last"),
    };
    for p in &want.presets {
        let old = block
            .get(p.format.extension())
            .and_then(JsonValue::as_object);
        let mut m = unknown_keys(old);
        for (k, v) in preset_values(p) {
            m.insert(k.into(), v);
        }
        block.insert(p.format.extension().into(), JsonValue::Object(m));
    }
    file.extra
        .insert("compile".into(), JsonValue::Object(block));
    format::to_yaml(&file).into_bytes()
}

struct Child {
    key: String,
    start: usize,
    end: usize,
}

fn edit_block(
    lines: &mut Vec<String>,
    nl: &str,
    head: usize,
    old: &CompileConfig,
    want: &CompileConfig,
    raw_block: Option<&Map<String, JsonValue>>,
) -> Option<()> {
    let end = entry_end(lines, head);
    let indent_of = |l: &str| l.len() - l.trim_start_matches(' ').len();
    let content = |l: &str| l.trim().to_string();
    let is_entry = |l: &str| {
        let c = content(l);
        !c.is_empty() && !c.starts_with('#')
    };
    let indent = (head + 1..end)
        .find(|&j| is_entry(&lines[j]))
        .map_or(2, |j| indent_of(&lines[j]));
    let pad = " ".repeat(indent);
    let mut children: Vec<Child> = Vec::new();
    for (j, l) in lines.iter().enumerate().take(end).skip(head + 1) {
        if !is_entry(l) || indent_of(l) > indent {
            continue;
        }
        if let Some(c) = children.last_mut() {
            c.end = j;
        }
        let key = content(l)
            .split(':')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        children.push(Child { key, start: j, end });
    }
    for c in &mut children {
        while c.end > c.start + 1 && !is_entry(&lines[c.end - 1]) {
            c.end -= 1;
        }
    }
    let find = |key: &str| children.iter().find(|c| c.key == key);
    let mut edits: Vec<(usize, usize, Vec<String>)> = Vec::new();
    let replaced = |c: &Child, line: String, lines: &[String]| {
        let first = lines[c.start].trim_end_matches(['\n', '\r']);
        let comment = if c.end == c.start + 1 {
            let value = first.split_once(':').map_or("", |(_, v)| v);
            trailing_comment(value)
        } else {
            ""
        };
        let ending =
            match &lines[c.end - 1][lines[c.end - 1].trim_end_matches(['\n', '\r']).len()..] {
                "" => nl,
                e => e,
            };
        format!("{line}{comment}{ending}")
    };
    if old.last != want.last {
        match (find("last"), want.last) {
            (Some(c), Some(f)) => {
                let line = format!("{pad}last: {}", f.extension());
                edits.push((c.start, c.end, vec![replaced(c, line, lines)]));
            }
            (Some(c), None) => edits.push((c.start, c.end, Vec::new())),
            (None, Some(f)) => edits.push((
                head + 1,
                head + 1,
                vec![format!("{pad}last: {}{nl}", f.extension())],
            )),
            (None, None) => {}
        }
    }
    let mut appended = Vec::new();
    for p in &want.presets {
        let key = p.format.extension();
        match find(key) {
            Some(c) => {
                let raw = raw_block.and_then(|b| b.get(key));
                let now =
                    raw.map_or_else(|| default_preset(p.format), |v| preset_from(p.format, v));
                if now != *p {
                    let line = preset_line(&pad, p, raw.and_then(JsonValue::as_object));
                    edits.push((c.start, c.end, vec![replaced(c, line, lines)]));
                }
            }
            None => appended.push(format!("{}{nl}", preset_line(&pad, p, None))),
        }
    }
    let at = children.last().map_or(head + 1, |c| c.end);
    if !appended.is_empty() {
        if at > 0 && !lines[at - 1].ends_with('\n') {
            lines[at - 1].push_str(nl);
        }
        edits.push((at, at, appended));
    }
    edits.sort_by_key(|(s, e, _)| std::cmp::Reverse((*s, *e)));
    for (s, e, new) in edits {
        lines.splice(s..e, new);
    }
    Some(())
}

fn preset_line(pad: &str, p: &CompilePreset, old: Option<&Map<String, JsonValue>>) -> String {
    let mut m: Vec<(String, Y)> = preset_values(p)
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.into()))
        .collect();
    if let CompileScope::Folder { id } | CompileScope::Collection { id } = &p.scope {
        let kind = if matches!(p.scope, CompileScope::Folder { .. }) {
            "folder"
        } else {
            "collection"
        };
        m[0].1 = Y::Map(vec![
            ("kind".into(), Y::Json(kind.into())),
            ("id".into(), Y::Json(id.clone().into())),
        ]);
    }
    m.extend(unknown_keys(old).into_iter().map(|(k, v)| (k, Y::Json(v))));
    let flow = format::to_yaml(&serde_saphyr::FlowMap(Y::Map(m)));
    format!(
        "{pad}{}: {}",
        p.format.extension(),
        space_braces(flow.trim_end())
    )
}

fn preset_values(p: &CompilePreset) -> Vec<(&'static str, JsonValue)> {
    let s = |v: serde_json::Result<JsonValue>| v.expect("plain enums serialise");
    let mut out = vec![
        (KEYS[0], s(serde_json::to_value(&p.scope))),
        (KEYS[1], p.front_matter.into()),
        (KEYS[2], s(serde_json::to_value(p.paragraphs))),
        (KEYS[3], s(serde_json::to_value(p.page))),
        (KEYS[4], p.font.clone().into()),
        (KEYS[5], p.running_heads.into()),
        (KEYS[6], p.page_numbers.into()),
    ];
    if p.comments != CompileComments::default() {
        out.push((KEYS[7], s(serde_json::to_value(p.comments))));
    }
    if p.suggestions != CompileSuggestions::default() {
        out.push((KEYS[8], s(serde_json::to_value(p.suggestions))));
    }
    out
}

fn unknown_keys(old: Option<&Map<String, JsonValue>>) -> Map<String, JsonValue> {
    old.into_iter()
        .flatten()
        .filter(|(k, _)| !KEYS.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

enum Y {
    Json(JsonValue),
    Map(Vec<(String, Y)>),
}

impl From<JsonValue> for Y {
    fn from(v: JsonValue) -> Self {
        Y::Json(v)
    }
}

impl Serialize for Y {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Y::Json(v) => format::Flow(v).serialize(s),
            Y::Map(m) => s.collect_map(m.iter().map(|(k, v)| (k, v))),
        }
    }
}

fn one_line(key: &str, value: &str) -> String {
    let mut m = std::collections::BTreeMap::new();
    m.insert(key, value);
    format::to_yaml(&m).trim_end().to_string()
}

fn author_text(v: &JsonValue) -> Option<String> {
    let a = scalar_text(v)?;
    let a = a.split_whitespace().collect::<Vec<_>>().join(" ");
    (!a.is_empty()).then_some(a)
}

fn format_named(s: &str) -> Option<CompileFormat> {
    CompileFormat::ALL.into_iter().find(|f| f.extension() == s)
}

fn preset_from(format: CompileFormat, v: &JsonValue) -> CompilePreset {
    let mut p = default_preset(format);
    let Some(m) = v.as_object() else {
        log(&format!(
            "kalem.yaml: compile {} is not a mapping, using the default",
            format.extension()
        ));
        return p;
    };
    let bad = |key: &str, v: &JsonValue| {
        log(&format!(
            "kalem.yaml: compile {} {key} `{v}` is not valid, using the default",
            format.extension()
        ))
    };
    for (key, v) in m {
        let ok = match key.as_str() {
            "scope" => scope_from(v).map(|s| p.scope = s).is_some(),
            "front_matter" => v.as_bool().map(|b| p.front_matter = b).is_some(),
            "running_heads" => v.as_bool().map(|b| p.running_heads = b).is_some(),
            "page_numbers" => v.as_bool().map(|b| p.page_numbers = b).is_some(),
            "paragraphs" => match v.as_str() {
                Some("book") => Some(CompileParagraphs::Book),
                Some("spaced") => Some(CompileParagraphs::Spaced),
                _ => None,
            }
            .map(|x| p.paragraphs = x)
            .is_some(),
            "page" => match v.as_str() {
                Some("a5") => Some(PageSize::A5),
                Some("a4") => Some(PageSize::A4),
                Some("letter") => Some(PageSize::Letter),
                Some("trade") => Some(PageSize::Trade),
                _ => None,
            }
            .map(|x| p.page = x)
            .is_some(),
            "comments" => match v.as_str() {
                Some("drop") => Some(CompileComments::Drop),
                Some("keep") => Some(CompileComments::Keep),
                _ => None,
            }
            .map(|x| p.comments = x)
            .is_some(),
            "suggestions" => match v.as_str() {
                Some("accept") => Some(CompileSuggestions::Accept),
                Some("reject") => Some(CompileSuggestions::Reject),
                Some("marked") => Some(CompileSuggestions::Marked),
                _ => None,
            }
            .map(|x| p.suggestions = x)
            .is_some(),
            "font" => v
                .as_str()
                .map(str::trim)
                .filter(|f| !f.is_empty())
                .map(|f| p.font = f.to_string())
                .is_some(),
            _ => true,
        };
        if !ok {
            bad(key, v);
        }
    }
    p
}

fn scope_from(v: &JsonValue) -> Option<CompileScope> {
    let m = v.as_object()?;
    let id = || {
        m.get("id")
            .and_then(scalar_text)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    match m.get("kind")?.as_str()? {
        "manuscript" => Some(CompileScope::Manuscript),
        "folder" => Some(CompileScope::Folder { id: id()? }),
        "collection" => Some(CompileScope::Collection { id: id()? }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_line_keeps_key_order_and_unknown_keys() {
        let mut p = default_preset(CompileFormat::Pdf);
        p.scope = CompileScope::Folder {
            id: "c2m9v4pa".into(),
        };
        let old: Map<String, JsonValue> =
            serde_json::from_str(r#"{"page": "b5", "bleed": "3mm"}"#).unwrap();
        assert_eq!(
            preset_line("  ", &p, Some(&old)),
            "  pdf: { scope: { kind: folder, id: c2m9v4pa }, front_matter: true, paragraphs: book, page: a5, font: Libertinus Serif, running_heads: true, page_numbers: true, bleed: 3mm }"
        );
    }

    #[test]
    fn validation() {
        let ok = super::super::default_config();
        assert!(validate(&ok).is_ok());
        let mut two = ok.clone();
        two.presets.push(default_preset(CompileFormat::Md));
        assert!(validate(&two).is_err());
        let mut missing = ok.clone();
        missing.presets.pop();
        assert!(validate(&missing).is_err());
        let mut blank_font = ok.clone();
        blank_font.presets[1].font = "  ".into();
        assert!(validate(&blank_font).is_err());
        let mut blank_id = ok.clone();
        blank_id.presets[0].scope = CompileScope::Collection { id: " ".into() };
        assert!(validate(&blank_id).is_err());
        let mut shuffled = ok.clone();
        shuffled.presets.reverse();
        shuffled.author = Some("  Ayu \n Lestari ".into());
        let v = validate(&shuffled).unwrap();
        assert_eq!(v.presets, ok.presets);
        assert_eq!(v.author.as_deref(), Some("Ayu Lestari"));
    }
}
