use serde::Serialize;
use serde_json::Value as JsonValue;

use super::format::{KALEM_DIR, space_braces, strict_from_yaml, to_yaml};
use super::{Inner, Project};
use crate::core::model::{GeneratedName, NameGender, NameOrder, NamePartKind};
use crate::core::{Result, log};

pub const SHORTLIST: &str = ".kalem/names-shortlist.yaml";

#[derive(Serialize)]
struct PartOut<'a> {
    kind: NamePartKind,
    text: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    native: Option<&'a str>,
    culture: &'a str,
}

#[derive(Serialize)]
struct NameOut<'a> {
    display: &'a str,
    culture: &'a str,
    order: NameOrder,
    gender: NameGender,
    parts: serde_saphyr::FlowSeq<Vec<PartOut<'a>>>,
}

pub fn line(n: &GeneratedName) -> String {
    let parts = n
        .parts
        .iter()
        .map(|p| PartOut {
            kind: p.kind,
            text: &p.text,
            native: p.native.as_deref(),
            culture: &p.culture,
        })
        .collect();
    let y = to_yaml(&serde_saphyr::FlowMap(NameOut {
        display: &n.display,
        culture: &n.culture,
        order: n.order,
        gender: n.gender,
        parts: serde_saphyr::FlowSeq(parts),
    }));
    format!("- {}\n", space_braces(y.trim_end_matches('\n')))
}

pub fn parse(text: &str) -> Vec<GeneratedName> {
    let items: Vec<JsonValue> = match strict_from_yaml::<Option<Vec<JsonValue>>>(text.as_bytes()) {
        Ok(list) => list.unwrap_or_default(),
        Err(e) => {
            log(&format!("{SHORTLIST}: {e}; reading it line by line"));
            text.lines()
                .filter(|l| l.starts_with("- "))
                .filter_map(|l| strict_from_yaml::<Vec<JsonValue>>(l.as_bytes()).ok())
                .flatten()
                .collect()
        }
    };
    let names = items.into_iter().filter_map(|v| {
        serde_json::from_value::<GeneratedName>(v.clone())
            .inspect_err(|e| log(&format!("{SHORTLIST}: skipped {v}: {e}")))
            .ok()
    });
    dedupe(names)
}

fn dedupe(names: impl IntoIterator<Item = GeneratedName>) -> Vec<GeneratedName> {
    let mut out: Vec<GeneratedName> = Vec::new();
    for n in names {
        if !out.iter().any(|o| o.display == n.display) {
            out.push(n);
        }
    }
    out
}

struct Item {
    text: String,
    display: Option<String>,
}

fn items(text: &str) -> Option<(String, Vec<Item>)> {
    let mut head = String::new();
    let mut out: Vec<Item> = Vec::new();
    for l in text.split_inclusive('\n') {
        let bare = l.trim_end_matches(['\r', '\n']);
        if bare == "-" || bare.starts_with("- ") {
            out.push(Item {
                text: l.to_string(),
                display: None,
            });
        } else if let Some(last) = out
            .last_mut()
            .filter(|_| bare.is_empty() || bare.starts_with([' ', '\t', '#']))
        {
            last.text.push_str(l);
        } else if out.is_empty() && (bare.trim().is_empty() || bare.trim_start().starts_with('#')) {
            head.push_str(l);
        } else {
            return None;
        }
    }
    for it in &mut out {
        it.display = strict_from_yaml::<Vec<JsonValue>>(it.text.as_bytes())
            .ok()
            .and_then(|v| v.into_iter().next())
            .and_then(|v| serde_json::from_value::<GeneratedName>(v).ok())
            .map(|n| n.display);
    }
    Some((head, out))
}

impl Inner {
    fn names_shortlist(&self) -> Result<Vec<GeneratedName>> {
        Ok(parse(&self.shortlist_text()?))
    }

    fn shortlist_text(&self) -> Result<String> {
        Ok(match self.disk.read_opt(SHORTLIST)? {
            Some(b) => String::from_utf8_lossy(&b).into_owned(),
            None => String::new(),
        })
    }

    fn write_shortlist(&mut self, text: &str) -> Result<()> {
        if self.disk.stat(KALEM_DIR)?.is_none() {
            self.disk.mkdir(KALEM_DIR)?;
        }
        self.disk.write(SHORTLIST, text.as_bytes())
    }

    fn names_shortlist_set(&mut self, names: &[GeneratedName]) -> Result<Vec<GeneratedName>> {
        let list = dedupe(names.iter().cloned());
        let (head, kept) = items(&self.shortlist_text()?).unwrap_or_default();
        let mut text = head;
        for it in kept.iter().filter(|it| it.display.is_none()) {
            push_item(&mut text, &it.text);
        }
        list.iter().for_each(|n| push_item(&mut text, &line(n)));
        self.write_shortlist(&text)?;
        Ok(list)
    }

    fn names_shortlist_toggle(
        &mut self,
        name: &GeneratedName,
        on: bool,
    ) -> Result<Vec<GeneratedName>> {
        let old = self.shortlist_text()?;
        let Some((head, list)) = items(&old) else {
            log(&format!(
                "{SHORTLIST}: not a plain list; written again whole"
            ));
            let mut names = parse(&old);
            names.retain(|n| n.display != name.display);
            if on {
                names.push(name.clone());
            }
            return self.names_shortlist_set(&names);
        };
        let has = list
            .iter()
            .any(|it| it.display.as_deref() == Some(&name.display));
        if has == on {
            return Ok(parse(&old));
        }
        let mut text = head;
        for it in list
            .iter()
            .filter(|it| it.display.as_deref() != Some(&name.display))
        {
            push_item(&mut text, &it.text);
        }
        if on {
            push_item(&mut text, &line(name));
        }
        self.write_shortlist(&text)?;
        Ok(parse(&text))
    }
}

fn push_item(text: &mut String, item: &str) {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(item);
}

impl Project {
    pub fn names_shortlist(&self) -> Result<Vec<GeneratedName>> {
        self.lock().names_shortlist()
    }

    pub fn names_shortlist_set(&mut self, names: &[GeneratedName]) -> Result<Vec<GeneratedName>> {
        self.lock().names_shortlist_set(names)
    }

    pub fn names_shortlist_toggle(
        &mut self,
        name: &GeneratedName,
        on: bool,
    ) -> Result<Vec<GeneratedName>> {
        self.lock().names_shortlist_toggle(name, on)
    }
}
