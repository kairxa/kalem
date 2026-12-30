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
        let mut titles = HashMap::new();
        let mut hashes = HashMap::new();
        for id in plan.docs() {
            let node = g.store.get(id)?;
            let doc = node.doc()?;
            bodies.insert(id.to_string(), doc.body.clone());
            paths.insert(id.to_string(), node.path.clone());
            titles.insert(id.to_string(), node.title());
            hashes.insert(id.to_string(), doc.hash.clone());
        }
        let chapter_nodes = collect_chapter_nodes(&plan, &g.store);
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
            titles,
            hashes,
            chapter_nodes,
            suggestions: preset.suggestions,
            comments: preset.comments,
            root: g.disk.root.clone(),
            description,
            series,
            series_number,
            cover,
        })
    }

    pub fn compile_preview_input(
        &self,
        preset: &CompilePreset,
        max_scenes: usize,
        max_chars: usize,
    ) -> Result<(ir::Input, bool)> {
        let g = self.lock();
        let tree = g.store.tree();
        let collection = match &preset.scope {
            CompileScope::Collection { id } => Some(g.collection_docs(id)?),
            _ => None,
        };
        let full_plan = ir::plan(&tree.manuscript, &preset.scope, collection.as_deref())?;
        let mut kept_items = Vec::new();
        let mut bodies = HashMap::new();
        let mut paths = HashMap::new();
        let mut titles = HashMap::new();
        let mut hashes = HashMap::new();
        let mut scene_count = 0usize;
        let mut char_count = 0usize;
        let mut truncated = false;

        let mut keep_chapter = |c: &ir::PlanChapter,
                                scene_count: &mut usize,
                                char_count: &mut usize,
                                truncated: &mut bool|
         -> Result<Option<ir::PlanChapter>> {
            let mut docs = Vec::new();
            for id in &c.docs {
                if *scene_count >= max_scenes || *char_count >= max_chars {
                    *truncated = true;
                    break;
                }
                let node = g.store.get(id)?;
                let doc = node.doc()?;
                let remaining = max_chars.saturating_sub(*char_count);
                let body = if doc.body.len() > remaining {
                    *truncated = true;
                    let mut end = remaining;
                    while end > 0 && !doc.body.is_char_boundary(end) {
                        end -= 1;
                    }
                    doc.body[..end].to_string()
                } else {
                    doc.body.clone()
                };
                *char_count = char_count.saturating_add(body.len());
                *scene_count += 1;
                bodies.insert(id.clone(), body);
                paths.insert(id.clone(), node.path.clone());
                titles.insert(id.clone(), node.title());
                hashes.insert(id.clone(), doc.hash.clone());
                docs.push(id.clone());
            }
            if docs.is_empty() {
                Ok(None)
            } else {
                Ok(Some(ir::PlanChapter {
                    title: c.title.clone(),
                    docs,
                }))
            }
        };

        for item in &full_plan.items {
            if scene_count >= max_scenes || char_count >= max_chars {
                truncated = true;
                break;
            }
            match item {
                ir::PlanItem::Part { title, chapters } => {
                    let mut kept_chs = Vec::new();
                    for c in chapters {
                        if let Some(kc) =
                            keep_chapter(c, &mut scene_count, &mut char_count, &mut truncated)?
                        {
                            kept_chs.push(kc);
                        }
                        if scene_count >= max_scenes || char_count >= max_chars {
                            break;
                        }
                    }
                    if !kept_chs.is_empty() {
                        kept_items.push(ir::PlanItem::Part {
                            title: title.clone(),
                            chapters: kept_chs,
                        });
                    }
                }
                ir::PlanItem::Chapter(c) => {
                    if let Some(kc) =
                        keep_chapter(c, &mut scene_count, &mut char_count, &mut truncated)?
                    {
                        kept_items.push(ir::PlanItem::Chapter(kc));
                    }
                }
            }
        }
        let plan = ir::Plan {
            items: kept_items,
            excluded: full_plan.excluded,
        };
        let chapter_nodes = collect_chapter_nodes(&plan, &g.store);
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
        Ok((
            ir::Input {
                id: snapshot.id,
                title: snapshot.title,
                author: config::read(&g.config).author,
                lang: snapshot.lang,
                plan,
                bodies,
                paths,
                titles,
                hashes,
                chapter_nodes,
                suggestions: preset.suggestions,
                comments: preset.comments,
                root: g.disk.root.clone(),
                description,
                series,
                series_number,
                cover,
            },
            truncated,
        ))
    }
}

fn collect_chapter_nodes(
    plan: &ir::Plan,
    store: &crate::store::DocStore,
) -> Vec<(Option<String>, String)> {
    let mut out = Vec::new();
    let resolve_chapter = |c: &ir::PlanChapter| -> Option<String> {
        let first_doc = c.docs.first()?;
        let node = store.get(first_doc).ok()?;
        if let Some(title) = c.title.as_deref()
            && c.docs.len() == 1
            && node.title() == title
        {
            return Some(node.id.clone());
        }
        let parent_id = node.parent.as_deref()?;
        let parent = store.get(parent_id).ok()?;
        if c.title.as_deref() == Some(parent.title().as_str()) {
            return Some(parent.id.clone());
        }
        None
    };
    for item in &plan.items {
        match item {
            ir::PlanItem::Part { chapters, .. } => {
                for c in chapters {
                    if let Some(title) = &c.title {
                        out.push((resolve_chapter(c), title.clone()));
                    }
                }
            }
            ir::PlanItem::Chapter(c) => {
                if let Some(title) = &c.title {
                    out.push((resolve_chapter(c), title.clone()));
                }
            }
        }
    }
    out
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
        if bytes.len() as u64 > crate::project::backup::zip_check::MAX_YAML_BYTES {
            return Err(crate::Error::Invalid(
                "kalem.yaml exceeds the 1 MB safety limit".into(),
            ));
        }
        let parsed = parse_config(&self.disk, &bytes)?;
        if bytes != raw {
            self.disk.write(PROJECT_FILE, &bytes)?;
        }
        self.config = parsed;
        Ok(config::read(&self.config))
    }
}
