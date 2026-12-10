use serde_json::Value as JsonValue;

use super::format::{PROJECT_FILE, to_yaml};
use super::plot::{rewrite_entry, text_entry};
use super::{Inner, Project, parse_config};
use crate::core::model::{BookPatch, ProjectInfo};
use crate::core::{Error, Result};

const LOGLINE_AFTER: &[&str] = &["title", "id"];
const SYNOPSIS_AFTER: &[&str] = &["logline", "title", "id"];

impl Project {
    pub fn book_set(&mut self, patch: &BookPatch) -> Result<ProjectInfo> {
        let mut g = self.lock();
        g.book_set(patch)?;
        Ok(g.snapshot().project)
    }

    #[cfg(feature = "publish")]
    pub fn publish_project_file(&mut self) -> Result<super::format::ProjectFile> {
        let g = self.lock();
        let raw = g.disk.read(PROJECT_FILE)?;
        parse_config(&g.disk, &raw)
    }

    #[cfg(feature = "publish")]
    pub fn publish_project_snapshot(
        &self,
    ) -> Result<crate::core::export::publish_html::PublishProjectSnapshot> {
        let g = self.lock();
        let raw = g.disk.read(PROJECT_FILE)?;
        let project_file = parse_config(&g.disk, &raw)?;
        let tree = g.store.tree();
        let plan =
            crate::core::export::publish_html::PublishPlan::from_manuscript(&tree.manuscript);
        let mut scene_docs = std::collections::HashMap::new();
        for ch in &plan.chapters {
            for sid in &ch.scene_ids {
                if let Ok(node) = g.store.get(sid)
                    && let Ok(doc) = node.doc()
                {
                    scene_docs.insert(sid.clone(), (node.path.clone(), doc.body.clone()));
                }
            }
        }
        Ok(crate::core::export::publish_html::PublishProjectSnapshot {
            root: g.disk.root.clone(),
            project_file,
            plan,
            scene_docs,
        })
    }

    #[cfg(feature = "publish")]
    pub fn publish_update_project_file(
        &mut self,
        mutate: impl FnOnce(&mut super::format::ProjectFile),
    ) -> Result<()> {
        let mut g = self.lock();
        let raw = g.disk.read(PROJECT_FILE)?;
        let mut config = parse_config(&g.disk, &raw)?;
        mutate(&mut config);
        let bytes = to_yaml(&config).into_bytes();
        g.write_config(&raw, Some(bytes), config, |a, b| a == b)
    }
}

fn scalar_line(value: &str) -> String {
    let dq = |v: &str| {
        to_yaml(&serde_saphyr::DoubleQuoted(v))
            .trim_end_matches('\n')
            .to_string()
    };
    if value.contains('\'') {
        return dq(value);
    }
    let plain = to_yaml(&value);
    let plain = plain.trim_end_matches('\n');
    if plain.contains('\n') {
        dq(value)
    } else {
        plain.to_string()
    }
}

type Key<'a> = (&'a str, &'a [&'a str], &'a Option<Option<String>>);

fn wanted(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

impl Inner {
    fn book_set(&mut self, patch: &BookPatch) -> Result<()> {
        let keys: [Key; 2] = [
            ("logline", LOGLINE_AFTER, &patch.logline),
            ("synopsis", SYNOPSIS_AFTER, &patch.synopsis),
        ];
        for (key, _, v) in &keys {
            if let Some(Some(s)) = v
                && s.contains(['\n', '\r'])
            {
                return Err(Error::Invalid(format!("the {key} has a line break")));
            }
        }
        let raw = self.disk.read(PROJECT_FILE)?;
        let mut config = parse_config(&self.disk, &raw)?;
        let mut bytes = Some(raw.clone());
        for (key, after, v) in keys {
            let Some(v) = v else { continue };
            let new = wanted(v);
            if new.map(str::to_string) == text_entry(&config, key) {
                continue;
            }
            bytes = bytes.and_then(|b| {
                rewrite_entry(&b, key, after, |block, comment, nl| {
                    let comment = if block.is_empty() { comment } else { "" };
                    new.map(|s| vec![format!("{key}: {}{comment}{nl}", scalar_line(s))])
                })
            });
            match new {
                Some(s) => {
                    config.extra.insert(key.into(), JsonValue::String(s.into()));
                }
                None => {
                    config.extra.remove(key);
                }
            }
        }
        self.write_config(&raw, bytes, config, |a, b| a == b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalars_stay_on_one_line() {
        assert_eq!(scalar_line("A ferry."), "A ferry.");
        assert_eq!(scalar_line("Mara's ferry."), "\"Mara's ferry.\"");
        assert_eq!(scalar_line("Obon: the ferry"), "\"Obon: the ferry\"");
        let long = "word ".repeat(200);
        let long = long.trim();
        let line = scalar_line(long);
        assert!(!line.contains('\n'), "{line}");
        #[derive(serde::Deserialize)]
        struct S {
            s: String,
        }
        let back: S = serde_saphyr::from_str(&format!("s: {line}\n")).unwrap();
        assert_eq!(back.s, long);
    }
}
