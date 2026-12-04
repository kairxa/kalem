use super::codex::is_entry;
use super::templates::{TEMPLATES_DIR, template_kind};
use super::{Inner, Project, frontmatter};
use crate::core::codex::kind_name;
use crate::core::codex::kinds::{self, KindRef};
use crate::core::model::{
    CodexKindDef, CodexKindMade, CodexKindMove, CodexKindPatch, CodexPatch, Ink, ProjectInfo,
};
use crate::core::{Error, Result, log};

impl Inner {
    fn listed_with(&self, def: CodexKindDef) -> Vec<CodexKindDef> {
        let mut list = self.config.codex_kind_defs();
        match list.iter_mut().find(|k| k.id == def.id) {
            Some(k) => *k = def,
            None => list.push(def),
        }
        list
    }

    fn codex_kind_create(&mut self, name: &str, color: Ink) -> Result<String> {
        let all = self.custom_kinds();
        let name = kinds::check_name(name, &all).map_err(|r| Error::Invalid(r.reason().into()))?;
        let mut taken: Vec<String> = all.iter().map(|k| k.id.clone()).collect();
        if self.disk.stat(kinds::CUSTOM_DIR)?.is_some_and(|e| e.is_dir) {
            taken.extend(
                self.disk
                    .list(kinds::CUSTOM_DIR)?
                    .into_iter()
                    .map(|e| e.name),
            );
        }
        let id = kinds::slug_for_name(&name, &taken);
        let list = self.listed_with(CodexKindDef {
            id: id.clone(),
            name,
            color,
            listed: true,
        });
        self.codex_kinds_write(&list)?;
        self.reload_config()?;
        Ok(id)
    }

    fn codex_kind_set(&mut self, id: &str, patch: &CodexKindPatch) -> Result<()> {
        if kinds::RESERVED.contains(&id) {
            return Err(Error::Invalid(format!(
                "kind_builtin: {id} is a built-in kind"
            )));
        }
        let all = self.custom_kinds();
        let mut def = all
            .iter()
            .find(|k| k.id == id)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("Codex kind {id}")))?;
        if let Some(name) = &patch.name {
            let others: Vec<CodexKindDef> = all.iter().filter(|k| k.id != id).cloned().collect();
            def.name =
                kinds::check_name(name, &others).map_err(|r| Error::Invalid(r.reason().into()))?;
        }
        if let Some(color) = patch.color {
            def.color = color;
        }
        def.listed = true;
        let list = self.listed_with(def);
        self.codex_kinds_write(&list)?;
        self.reload_config()?;
        Ok(())
    }

    fn codex_kind_delete(&mut self, id: &str, move_to: Option<&CodexKindMove>) -> Result<()> {
        if kinds::RESERVED.contains(&id) {
            return Err(Error::Invalid(format!(
                "kind_builtin: {id} is a built-in kind"
            )));
        }
        if !self.custom_kinds().iter().any(|k| k.id == id) {
            return Err(Error::NotFound(format!("Codex kind {id}")));
        }
        let me = KindRef::Custom(id.to_string());
        let target = match move_to {
            Some(m) => {
                let t = self.known_kind(m.kind, m.custom_kind.as_deref())?;
                if t == me {
                    return Err(Error::Invalid(
                        "kind_unknown: can't move a kind's entries to itself".into(),
                    ));
                }
                Some(t)
            }
            None => None,
        };
        let live: Vec<String> = self
            .store
            .nodes
            .values()
            .filter(|n| !n.in_trash && KindRef::of_path(&n.path).as_ref() == Some(&me))
            .map(|n| n.id.clone())
            .collect();
        let my_folder = me.folder_id();
        let trashed: Vec<(String, String)> = self
            .store
            .nodes
            .values()
            .filter(|n| {
                n.in_trash && is_entry(n) && n.front().trashed_from.as_deref() == Some(&my_folder)
            })
            .map(|n| (n.id.clone(), n.path.clone()))
            .collect();
        let Some(target) = target else {
            if !live.is_empty() || !trashed.is_empty() {
                return Err(Error::Invalid(format!(
                    "kind_not_empty: {} entries, {} in the trash",
                    live.len(),
                    trashed.len()
                )));
            }
            self.move_templates(id, None)?;
            return self.drop_kind(id);
        };
        for e in &live {
            let patch = CodexPatch {
                kind: Some(target.kind()),
                custom_kind: target.custom().map(str::to_string),
                ..Default::default()
            };
            self.codex_set_with(e, &patch, false)?;
        }
        let to_folder = target.folder_id();
        for (e, path) in &trashed {
            self.edit_front(e, path, |f| f.trashed_from = Some(to_folder.clone()))?;
        }
        self.move_templates(id, Some(&target))?;
        self.rescan();
        self.sync_codex(true);
        self.drop_kind(id)
    }

    fn drop_kind(&mut self, id: &str) -> Result<()> {
        let list: Vec<CodexKindDef> = self
            .config
            .codex_kind_defs()
            .into_iter()
            .filter(|k| k.id != id)
            .collect();
        self.codex_kinds_write(&list)?;
        let dir = KindRef::Custom(id.to_string()).folder();
        if self.disk.stat(&dir)?.is_some_and(|e| e.is_dir) {
            let clutter = ["desktop.ini", ".DS_Store", "Thumbs.db"];
            let names = self.disk.names(&dir)?;
            if names.iter().all(|n| clutter.contains(&n.as_str())) {
                for n in &names {
                    let _ = self.disk.remove_file(&format!("{dir}/{n}"));
                }
                if let Err(e) = self.disk.remove_dir(&dir) {
                    log(&format!("{dir} not removed: {e}"));
                }
            }
        }
        self.reload_config()?;
        self.rescan();
        Ok(())
    }

    fn move_templates(&mut self, id: &str, target: Option<&KindRef>) -> Result<()> {
        if !self.disk.stat(TEMPLATES_DIR)?.is_some_and(|e| e.is_dir) {
            return Ok(());
        }
        for name in self.disk.names(TEMPLATES_DIR)? {
            if !name.ends_with(".md") {
                continue;
            }
            let path = format!("{TEMPLATES_DIR}/{name}");
            let Some(bytes) = self.disk.read_opt(&path)? else {
                continue;
            };
            let Ok((split, front)) = frontmatter::parse(&bytes) else {
                continue;
            };
            if template_kind(&front).as_deref() != Some(id) {
                continue;
            }
            let start = split.yaml.as_ptr() as usize - bytes.as_ptr() as usize;
            let end = start + split.yaml.len();
            let yaml = String::from_utf8_lossy(split.yaml);
            let for_name = target.map_or("scene", |t| kind_name(t.kind()));
            let mut out = String::new();
            for line in yaml.split_inclusive('\n') {
                let nl = &line[line.trim_end_matches(['\r', '\n']).len()..];
                if line.starts_with("template_for:") {
                    out.push_str(&format!("template_for: {for_name}{nl}"));
                } else if line.starts_with("template_kind:") {
                    if let Some(c) = target.and_then(|t| t.custom()) {
                        out.push_str(&format!("template_kind: {c}{nl}"));
                    }
                } else {
                    out.push_str(line);
                }
            }
            let file = [&bytes[..start], out.as_bytes(), &bytes[end..]].concat();
            if frontmatter::parse(&file).is_err() {
                log(&format!(
                    "{path}: template not moved (its frontmatter didn't read back)"
                ));
                continue;
            }
            self.disk.write(&path, &file)?;
        }
        Ok(())
    }
}

impl Project {
    pub fn codex_kind_create(&mut self, name: &str, color: Ink) -> Result<CodexKindMade> {
        self.run(true, |g| {
            let id = g.codex_kind_create(name, color)?;
            Ok(CodexKindMade {
                id,
                project: g.snapshot().project,
            })
        })
    }

    pub fn codex_kind_set(&mut self, id: &str, patch: &CodexKindPatch) -> Result<ProjectInfo> {
        self.run(true, |g| {
            g.codex_kind_set(id, patch)?;
            Ok(g.snapshot().project)
        })
    }

    pub fn codex_kind_delete(
        &mut self,
        id: &str,
        move_to: Option<&CodexKindMove>,
    ) -> Result<ProjectInfo> {
        self.run(true, |g| {
            g.codex_kind_delete(id, move_to)?;
            Ok(g.snapshot().project)
        })
    }
}
