use std::collections::HashMap;
use std::path::Path;

use super::format::{PROJECT_FILE, project_from_yaml};
use super::plot::text_entry;
use super::{Inner, Project, parse_config};
use crate::export::{self, config, ir};
use crate::fs::canonical;
use crate::model::{CompileConfig, CompilePreset, CompileScope};
use crate::{Result, log};

impl Project {
    pub fn compile_config(&self) -> Result<CompileConfig> {
        Ok(config::read(&self.lock().config))
    }

    pub fn compile_config_set(&mut self, config: &CompileConfig) -> Result<CompileConfig> {
        self.lock().compile_config_set(config)
    }

    pub fn compile_input_for(&self, preset: &CompilePreset, path: &Path) -> Result<ir::Input> {
        export::check_target(&self.root(), path, canonical)?;
        self.compile_input(preset)
    }

    pub fn compile_input(&self, preset: &CompilePreset) -> Result<ir::Input> {
        let g = self.lock();
        let tree = g.store.tree();
        let collection = match &preset.scope {
            CompileScope::Collection { id } => Some(g.collection_docs(id)?),
            _ => None,
        };
        let plan = ir::plan(&tree.manuscript, &preset.scope, collection.as_deref())?;
        let mut bodies = HashMap::new();
        let mut paths = HashMap::new();
        for id in plan.docs() {
            let node = g.store.get(id)?;
            bodies.insert(id.to_string(), node.doc()?.body.clone());
            paths.insert(id.to_string(), node.path.clone());
        }
        let snapshot = g.snapshot().project;
        let description =
            text_entry(&g.config, "description").or_else(|| text_entry(&g.config, "logline"));
        let series = text_entry(&g.config, "series");
        let series_number = if series.is_some() {
            config::read_series_number(&g.config)
        } else {
            None
        };
        let cover = text_entry(&g.config, "cover");
        Ok(ir::Input {
            id: snapshot.id,
            title: snapshot.title,
            author: config::read(&g.config).author,
            lang: snapshot.lang,
            plan,
            bodies,
            paths,
            suggestions: preset.suggestions,
            comments: preset.comments,
            root: g.disk.root.clone(),
            description,
            series,
            series_number,
            cover,
        })
    }
}

impl Inner {
    fn compile_config_set(&mut self, config: &CompileConfig) -> Result<CompileConfig> {
        let raw = self.disk.read(PROJECT_FILE)?;
        let file = parse_config(&self.disk, &raw)?;
        let existing_cover = text_entry(&file, "cover");
        let want = config::validate_against(config, existing_cover.as_deref())?;
        let reads_back = |bytes: &Vec<u8>| {
            project_from_yaml(bytes).is_ok_and(|back| {
                let mut a = back.clone();
                let mut b = file.clone();
                for f in [&mut a, &mut b] {
                    for key in [
                        "author",
                        "cover",
                        "description",
                        "series",
                        "series_number",
                        "compile",
                    ] {
                        f.extra.remove(key);
                    }
                }
                a == b && config::read(&back) == want
            })
        };
        let bytes = config::edit(&raw, &file, &want)
            .filter(reads_back)
            .unwrap_or_else(|| {
                log("kalem.yaml: compile lines not editable in place, rewriting the file");
                config::reserialise(&file, &want)
            });
        if bytes != raw {
            self.disk.write(PROJECT_FILE, &bytes)?;
        }
        self.config = parse_config(&self.disk, &bytes)?;
        Ok(config::read(&self.config))
    }
}
