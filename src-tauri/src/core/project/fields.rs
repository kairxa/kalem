use std::collections::HashSet;

use serde_json::Value as JsonValue;

use super::format::{self, FieldsMap, PROJECT_FILE, RESERVED_FIELDS};
use super::{Inner, Project, parse_config, plot};
use crate::core::model::{FieldDef, ProjectInfo};
use crate::core::{Error, Result, log};

impl Project {
    pub fn fields_set(&mut self, fields: &[FieldDef]) -> Result<ProjectInfo> {
        let mut g = self.lock();
        g.fields_set(fields)?;
        Ok(g.snapshot().project)
    }
}

impl Inner {
    fn fields_set(&mut self, fields: &[FieldDef]) -> Result<()> {
        let raw = self.disk.read(PROJECT_FILE)?;
        let mut config = parse_config(&self.disk, &raw)?;
        let derived = plot::plot_config(&config).structure.is_some();
        let fields: Vec<FieldDef> = fields
            .iter()
            .filter(|f| !(derived && f.key == "beat"))
            .cloned()
            .collect();
        validate(&fields)?;
        let old = config.fields.take().unwrap_or_default();
        let new = merge(&old, &fields, derived);
        let bytes = format::replace_fields_block(&raw, &old, &new);
        config.fields = Some(new);
        let bytes = bytes
            .filter(|b| format::project_from_yaml(b).is_ok_and(|c| c == config))
            .unwrap_or_else(|| {
                log("kalem.yaml: fields not editable in place, rewriting the file");
                format::to_yaml(&config).into_bytes()
            });
        if bytes != raw {
            self.disk.write(PROJECT_FILE, &bytes)?;
        }
        self.config = config;
        Ok(())
    }
}

fn merge(old: &FieldsMap, fields: &[FieldDef], derived: bool) -> FieldsMap {
    let same = |a: &FieldDef, b: &FieldDef| {
        (&a.name, a.field_type, &a.options) == (&b.name, b.field_type, &b.options)
    };
    let mut new: Vec<(String, JsonValue)> = fields
        .iter()
        .map(|f| {
            let raw = old.get(&f.key);
            let entry = match raw {
                Some(r) if same(&format::field_def(&f.key, r), f) => r.clone(),
                _ => format::field_entry(f, raw),
            };
            (f.key.clone(), entry)
        })
        .collect();
    for (j, (key, raw)) in old.0.iter().enumerate() {
        if format::is_field_key(key) && !(derived && key == "beat") {
            continue;
        }
        let at = old.0[..j]
            .iter()
            .rev()
            .find_map(|(k, _)| new.iter().position(|(n, _)| n == k))
            .map_or(0, |i| i + 1);
        new.insert(at, (key.clone(), raw.clone()));
    }
    FieldsMap(new)
}

fn validate(fields: &[FieldDef]) -> Result<()> {
    let mut seen = HashSet::new();
    for f in fields {
        if !format::is_field_key(&f.key) {
            return Err(Error::Invalid(format!(
                "`{}` is not a field key (a–z, 0–9, _; starts with a letter; ≤ 32)",
                f.key
            )));
        }
        if !seen.insert(f.key.as_str()) {
            return Err(Error::Invalid(format!("field `{}` is listed twice", f.key)));
        }
        if f.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
            return Err(Error::Invalid(format!(
                "field `{}` has a blank name",
                f.key
            )));
        }
        if let Some(t) = format::reserved_type(&f.key)
            && t != f.field_type
        {
            return Err(Error::Invalid(format!(
                "field `{}` is reserved and keeps its type",
                f.key
            )));
        }
    }
    match RESERVED_FIELDS.iter().find(|(k, _)| !seen.contains(k)) {
        Some((k, _)) => Err(Error::Invalid(format!("reserved field `{k}` is missing"))),
        None => Ok(()),
    }
}
