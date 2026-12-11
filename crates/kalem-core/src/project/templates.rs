use serde_json::Value as JsonValue;

use super::format::Front;
use super::naming::{stem_for_title, unique_name};
use super::{Inner, clean_title, frontmatter};
use crate::codex::{self, kind_from_name, kind_name};
use crate::fs::TMP_SUFFIX;
use crate::model::{CodexKind, MetaPatch, TemplateFor, TemplateInfo};
use crate::{Error, Result, log};

pub const TEMPLATES_DIR: &str = "templates";
const BUILTIN_PREFIX: &str = "builtin:";

pub fn builtin_text(lang: &str, kind: CodexKind) -> &'static str {
    match (lang == "id", kind) {
        (_, CodexKind::Custom) => "",
        (false, CodexKind::Character) => {
            include_str!("../../../../src-tauri/resources/templates/en/character.md")
        }
        (false, CodexKind::Place) => {
            include_str!("../../../../src-tauri/resources/templates/en/place.md")
        }
        (false, CodexKind::Item) => {
            include_str!("../../../../src-tauri/resources/templates/en/item.md")
        }
        (true, CodexKind::Character) => {
            include_str!("../../../../src-tauri/resources/templates/id/character.md")
        }
        (true, CodexKind::Place) => {
            include_str!("../../../../src-tauri/resources/templates/id/place.md")
        }
        (true, CodexKind::Item) => {
            include_str!("../../../../src-tauri/resources/templates/id/item.md")
        }
        (false, CodexKind::Lore) => {
            include_str!("../../../../src-tauri/resources/templates/en/lore.md")
        }
        (true, CodexKind::Lore) => {
            include_str!("../../../../src-tauri/resources/templates/id/lore.md")
        }
    }
}

pub fn template_for(front: &Front) -> TemplateFor {
    match front.extra.get("template_for").and_then(JsonValue::as_str) {
        Some("character") => TemplateFor::Character,
        Some("place") => TemplateFor::Place,
        Some("item") => TemplateFor::Item,
        Some("lore") => TemplateFor::Lore,
        Some("custom") if template_kind(front).is_some() => TemplateFor::Custom,
        _ => TemplateFor::Scene,
    }
}

pub fn template_kind(front: &Front) -> Option<String> {
    front
        .extra
        .get("template_kind")
        .and_then(JsonValue::as_str)
        .map(str::trim)
        .filter(|k| codex::kinds::is_custom_id(k))
        .map(str::to_string)
}

pub fn for_kind(kind: CodexKind) -> TemplateFor {
    match kind {
        CodexKind::Character => TemplateFor::Character,
        CodexKind::Place => TemplateFor::Place,
        CodexKind::Item => TemplateFor::Item,
        CodexKind::Lore => TemplateFor::Lore,
        CodexKind::Custom => TemplateFor::Custom,
    }
}

fn for_rank(f: TemplateFor) -> u8 {
    match f {
        TemplateFor::Scene => 0,
        TemplateFor::Character => 1,
        TemplateFor::Place => 2,
        TemplateFor::Item => 3,
        TemplateFor::Lore => 4,
        TemplateFor::Custom => 5,
    }
}

#[derive(Debug, Clone)]
pub struct Template {
    pub info: TemplateInfo,
    pub front: Front,
    pub keys: Vec<String>,
    pub body: String,
}

fn top_keys(yaml: &str) -> Vec<String> {
    yaml.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#', '-']) && !l.trim().is_empty())
        .filter_map(|l| l.split_once(':'))
        .map(|(k, _)| k.trim().trim_matches(['"', '\'']).to_string())
        .collect()
}

pub fn headings(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut fence: Option<&str> = None;
    for line in body.lines() {
        let t = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|m| t.starts_with(m));
        match (fence, marker) {
            (Some(f), Some(m)) if f == m => fence = None,
            (Some(_), _) => {}
            (None, Some(m)) => fence = Some(m),
            (None, None) => {
                let hashes = t.len() - t.trim_start_matches('#').len();
                let rest = &t[hashes..];
                if (1..=6).contains(&hashes) && (rest.is_empty() || rest.starts_with([' ', '\t'])) {
                    let text = rest.trim().trim_end_matches('#').trim_end();
                    if !text.is_empty() {
                        out.push(text.to_string());
                    }
                }
            }
        }
    }
    out
}

pub fn fill(body: &str, title: &str, date: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(r) = tail.strip_prefix("{{title}}") {
            out.push_str(title);
            rest = r;
        } else if let Some(r) = tail.strip_prefix("{{date}}") {
            out.push_str(date);
            rest = r;
        } else {
            out.push_str("{{");
            rest = &tail[2..];
        }
    }
    out.push_str(rest);
    out
}

pub fn parse(
    id: &str,
    builtin: bool,
    stem: &str,
    bytes: &[u8],
) -> std::result::Result<Template, String> {
    let (s, front) = frontmatter::parse(bytes)?;
    let body = std::str::from_utf8(s.body)
        .map_err(|_| "body is not valid UTF-8".to_string())?
        .to_string();
    let keys = top_keys(&String::from_utf8_lossy(s.yaml));
    let info = TemplateInfo {
        id: id.to_string(),
        title: front.title_or(stem),
        for_kind: template_for(&front),
        custom_kind: (template_for(&front) == TemplateFor::Custom)
            .then(|| template_kind(&front))
            .flatten(),
        builtin,
        fields: front.meta.keys().cloned().collect(),
        headings: headings(&body),
    };
    Ok(Template {
        info,
        front,
        keys,
        body,
    })
}

fn builtin(lang: &str, kind: CodexKind) -> Template {
    let id = format!("{BUILTIN_PREFIX}{}", kind_name(kind));
    parse(
        &id,
        true,
        kind_name(kind),
        builtin_text(lang, kind).as_bytes(),
    )
    .expect("built-in templates parse")
}

fn sort(list: &mut [Template]) {
    list.sort_by(|a, b| {
        let (a, b) = (&a.info, &b.info);
        for_rank(a.for_kind)
            .cmp(&for_rank(b.for_kind))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.id.cmp(&b.id))
    });
}

fn is_template_path(id: &str) -> bool {
    id.strip_prefix("templates/").is_some_and(|name| {
        name.ends_with(".md") && !name.contains(['/', '\\']) && !name.starts_with('.')
    })
}

impl Inner {
    fn lang(&self) -> &str {
        &self.config.lang
    }

    pub(super) fn has_templates_dir(&self) -> Result<bool> {
        Ok(self.disk.stat(TEMPLATES_DIR)?.is_some_and(|e| e.is_dir))
    }

    pub(super) fn templates(&self) -> Result<Vec<Template>> {
        let mut out = Vec::new();
        if !self.has_templates_dir()? {
            out.extend(codex::KINDS.map(|k| builtin(self.lang(), k)));
            return Ok(out);
        }
        for e in self.disk.list(TEMPLATES_DIR)? {
            let id = format!("{TEMPLATES_DIR}/{}", e.name);
            if e.is_dir || e.name.ends_with(TMP_SUFFIX) || !is_template_path(&id) {
                continue;
            }
            match self.read_template(&id)? {
                Some(t) => out.push(t),
                None => log(&format!("{id}: not a readable template, left out")),
            }
        }
        sort(&mut out);
        Ok(out)
    }

    fn read_template(&self, id: &str) -> Result<Option<Template>> {
        let Some(bytes) = self.disk.read_opt(id)? else {
            return Ok(None);
        };
        let stem = id.rsplit('/').next().unwrap_or(id).trim_end_matches(".md");
        let id: String = unicode_normalization::UnicodeNormalization::nfc(id).collect();
        Ok(parse(&id, false, stem, &bytes).ok())
    }

    pub(super) fn template(&self, id: &str) -> Result<Template> {
        let not_found = || Error::NotFound(format!("template {id}"));
        if let Some(kind) = id.strip_prefix(BUILTIN_PREFIX) {
            return kind_from_name(kind)
                .map(|k| builtin(self.lang(), k))
                .ok_or_else(not_found);
        }
        if !is_template_path(id) {
            return Err(not_found());
        }
        self.read_template(id)?.ok_or_else(not_found)
    }

    pub(super) fn ensure_templates(&mut self) -> Result<()> {
        if self.has_templates_dir()? {
            return Ok(());
        }
        self.disk.mkdir(TEMPLATES_DIR)?;
        let lang = self.lang().to_string();
        for kind in codex::KINDS {
            let path = format!("{TEMPLATES_DIR}/{}.md", kind_name(kind));
            self.disk
                .write(&path, builtin_text(&lang, kind).as_bytes())?;
        }
        Ok(())
    }

    pub(super) fn add_lore_sheet(&mut self) -> Result<String> {
        let lang = self.lang().to_string();
        let name = unique_name("lore", ".md", &self.disk.names(TEMPLATES_DIR)?);
        let path = format!("{TEMPLATES_DIR}/{name}");
        self.disk
            .write(&path, builtin_text(&lang, CodexKind::Lore).as_bytes())?;
        Ok(path)
    }

    pub(super) fn templates_list(&self) -> Result<Vec<TemplateInfo>> {
        Ok(self.templates()?.into_iter().map(|t| t.info).collect())
    }

    pub(super) fn today(&self) -> String {
        (self.clock)().format("%Y-%m-%d").to_string()
    }

    pub(super) fn scene_from_template(
        &self,
        id: &str,
        new_id: &str,
        title: &str,
        meta: Option<&MetaPatch>,
    ) -> Result<Vec<u8>> {
        let t = self.template(id)?;
        if t.info.for_kind != TemplateFor::Scene {
            return Err(Error::Invalid(format!("{id} is not a scene template")));
        }
        let mut front = t.front.clone();
        front.id = Some(new_id.to_string());
        front.title = Some(title.to_string());
        front.trashed_from = None;
        front.extra.remove("template_for");
        if let Some(m) = meta {
            front.apply(m);
        }
        let body = fill(&t.body, title, &self.today());
        Ok([front.to_block(), body.into_bytes()].concat())
    }

    pub(super) fn template_save(&mut self, from: &str, title: &str) -> Result<Vec<TemplateInfo>> {
        let title = clean_title(title)?;
        let node = self.store.get(from)?;
        node.doc()?;
        let path = node.path.clone();
        let kind = codex::kinds::KindRef::of_path(&path).or_else(|| {
            node.front()
                .trashed_from
                .as_deref()
                .and_then(codex::kinds::KindRef::of_folder_id)
        });
        let bytes = self
            .disk
            .read_opt(&path)?
            .ok_or_else(|| Error::NotFound(from.into()))?;
        let s = frontmatter::split_doc(&bytes);
        let nl = s.newline;
        let mut drop = vec![
            "id",
            "title",
            "trashed_from",
            "template_for",
            "template_kind",
        ];
        if kind.is_some() {
            drop.extend(["kind", "aliases", "name", "family"]);
        }
        let yaml = String::from_utf8_lossy(s.yaml);
        let lines: Vec<&str> = yaml.split_inclusive('\n').collect();
        let mut kept = String::new();
        let mut i = 0;
        while i < lines.len() {
            let end = super::format::entry_end(&lines, i);
            let key = lines[i].split_once(':').map(|(k, _)| k.trim());
            let top = !lines[i].starts_with([' ', '\t', '#', '-']);
            if !(top && key.is_some_and(|k| drop.contains(&k))) {
                kept.extend(lines[i..end].iter().copied());
            }
            i = end;
        }
        if !kept.is_empty() && !kept.ends_with('\n') {
            kept.push_str(nl);
        }
        let for_name = kind.as_ref().map_or("scene", |k| kind_name(k.kind()));
        let which = kind
            .as_ref()
            .and_then(|k| k.custom())
            .map(|id| format!("template_kind: {id}\n"))
            .unwrap_or_default();
        let head = format!(
            "{}{}{which}",
            codex::key_yaml("title", &JsonValue::from(title.as_str())),
            format_args!("template_for: {for_name}\n")
        )
        .replace('\n', nl);
        let text = format!("---{nl}{head}{kept}---{nl}");
        let file = [text.as_bytes(), s.body].concat();
        if frontmatter::parse(&file).is_err() {
            return Err(Error::Invalid(format!(
                "{path}: its frontmatter can't be copied"
            )));
        }
        self.ensure_templates()?;
        let name = unique_name(
            &stem_for_title(&title),
            ".md",
            &self.disk.names(TEMPLATES_DIR)?,
        );
        self.disk.write(&format!("{TEMPLATES_DIR}/{name}"), &file)?;
        self.templates_list()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_parse_with_their_fields() {
        for lang in ["en", "id", "ja"] {
            for kind in codex::KINDS {
                let t = builtin(lang, kind);
                assert_eq!(t.info.for_kind, for_kind(kind));
                assert!(!t.info.fields.is_empty() && !t.info.headings.is_empty());
            }
        }
        assert_eq!(
            builtin_text("ja", CodexKind::Item),
            builtin_text("en", CodexKind::Item)
        );
    }

    #[test]
    fn fill_is_one_pass() {
        assert_eq!(
            fill("{{title}} {{date}} {{x}} {{", "A {{date}}", "D"),
            "A {{date}} D {{x}} {{"
        );
    }

    #[test]
    fn heading_rules() {
        let body = "# One\n#Not\n  ## Two ##\n```\n# code\n```\n####### seven\n###\n";
        assert_eq!(headings(body), vec!["One", "Two"]);
    }

    #[test]
    fn template_paths() {
        assert!(is_template_path("templates/a b.md"));
        assert!(!is_template_path("templates/../kalem.yaml"));
        assert!(!is_template_path("templates/x/y.md"));
        assert!(!is_template_path("manuscript/a.md"));
    }
}
