use std::collections::HashMap;
use std::path::Path;

use super::format::{PROJECT_FILE, project_from_yaml};
use super::{Inner, Project, parse_config};
use crate::core::export::{self, config, ir};
use crate::core::fs::canonical;
use crate::core::model::{CompileConfig, CompilePreset, CompileScope};
use crate::core::{Result, log};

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
        })
    }
}

impl Inner {
    fn compile_config_set(&mut self, config: &CompileConfig) -> Result<CompileConfig> {
        let want = config::validate(config)?;
        let raw = self.disk.read(PROJECT_FILE)?;
        let file = parse_config(&self.disk, &raw)?;
        let reads_back = |bytes: &Vec<u8>| {
            project_from_yaml(bytes).is_ok_and(|back| {
                let mut a = back.clone();
                let mut b = file.clone();
                for f in [&mut a, &mut b] {
                    f.extra.remove("author");
                    f.extra.remove("compile");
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
