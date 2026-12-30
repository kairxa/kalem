use serde_json::Value as JsonValue;

use super::format::{PROJECT_FILE, ProjectFile, to_yaml};
use super::guarded_write::{GuardedOutcome, replace_guarded, verify_raw_disk_target};
use super::history::Shared;
use super::plot::{self, rewrite_entry, text_entry};
use super::{Inner, Project, ids, parse_config};
use crate::model::{BookPatch, ProjectInfo, ProjectSnapshot};
use crate::store::hash;
use crate::watch::CoreEvent;
use crate::{Error, Result};

fn series_fields(cfg: &ProjectFile) -> (Option<String>, Option<String>, Option<String>) {
    (
        text_entry(cfg, "series"),
        crate::export::config::read_series_number(cfg),
        text_entry(cfg, "series_id").filter(|s| crate::series::is_valid_series_id(s)),
    )
}

impl Inner {
    pub(crate) fn is_stale(&self) -> bool {
        self.stale
    }

    pub(crate) fn snapshot(&self) -> ProjectSnapshot {
        let root = &self.disk.root;
        let title = if self.config.title.trim().is_empty() {
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            self.config.title.clone()
        };
        let (series, series_number, series_id) = series_fields(&self.config);
        ProjectSnapshot {
            open: Some(self.open.clone()),
            project: ProjectInfo {
                id: self.config.id.clone(),
                title,
                format: self.config.format,
                root: root.to_string_lossy().into_owned(),
                lang: self.config.lang.clone(),
                targets: self.config.targets(),
                labels: self.config.label_defs(),
                statuses: self.config.status_defs(),
                fields: self.config.field_defs(),
                plotlines: self.config.plotline_defs(),
                logline: plot::text_entry(&self.config, "logline"),
                synopsis: plot::text_entry(&self.config, "synopsis"),
                plot: plot::plot_config(&self.config),
                codex_kinds: self.custom_kinds(),
                storyboard: crate::storyboard::config::read(&self.config),
                series,
                series_number,
                series_id,
            },
            tree: self.store.tree(),
        }
    }
}

impl Shared {
    pub(crate) fn lock_inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner()
    }

    pub(crate) fn emit_core_event(&self, event: CoreEvent) {
        self.emit(event);
    }
}

const LOGLINE_AFTER: &[&str] = &["title", "id"];
const SYNOPSIS_AFTER: &[&str] = &["logline", "title", "id"];
const SERIES_AFTER: &[&str] = &["description", "logline", "title", "id"];
const SERIES_NUMBER_AFTER: &[&str] = &["series", "description", "logline", "title", "id"];
const SERIES_ID_AFTER: &[&str] = &[
    "series_number",
    "series",
    "description",
    "logline",
    "title",
    "id",
];

impl Project {
    pub fn book_set(&mut self, patch: &BookPatch) -> Result<ProjectInfo> {
        let mut g = self.lock();
        g.book_set(patch)?;
        Ok(g.snapshot().project)
    }

    pub fn series_meta_set(
        &mut self,
        series: Option<&str>,
        series_number: Option<&str>,
        series_id: Option<&str>,
    ) -> Result<ProjectInfo> {
        let mut g = self.lock();
        g.series_meta_set(series, series_number, series_id)?;
        Ok(g.snapshot().project)
    }

    pub fn project_regenerate_id(&mut self, expected_instance: &str) -> Result<ProjectInfo> {
        let mut g = self.lock();
        if g.open.instance != expected_instance {
            return Err(Error::Conflict("project_changed".into()));
        }
        #[cfg(feature = "sync")]
        if g.disk.opened_bound
            || g.disk.kalem_sync
            || matches!(
                g.open.binding,
                crate::model::OpenBinding::MatchingOn | crate::model::OpenBinding::Mismatched
            )
        {
            return Err(Error::Invalid("sync_bound_regenerate_refused".into()));
        }
        let raw = g.disk.read(PROJECT_FILE)?;
        let expected_hash = hash(&raw);
        let mut config = parse_config(&g.disk, &raw)?;
        let old_id = config.id.clone();
        let new_id = ids::new_id(|cand| cand == old_id);
        let bytes = rewrite_entry(&raw, "id", &[], |_block, comment, nl| {
            Some(vec![format!("id: {new_id}{comment}{nl}")])
        });
        config.id = new_id;
        let out = bytes
            .filter(|b| super::format::project_from_yaml(b).is_ok_and(|c| c == config))
            .unwrap_or_else(|| to_yaml(&config).into_bytes());
        let _ = g.write_config_guarded(&expected_hash, &out, config)?;
        Ok(g.snapshot().project)
    }

    pub fn publish_project_file(&mut self) -> Result<super::format::ProjectFile> {
        let g = self.lock();
        let raw = g.disk.read(PROJECT_FILE)?;
        parse_config(&g.disk, &raw)
    }

    pub fn project_snapshot_with<T>(
        &self,
        build: impl FnOnce(
            &std::path::Path,
            super::format::ProjectFile,
            &crate::model::BinderNode,
            &dyn Fn(&str) -> Option<(String, String)>,
        ) -> T,
    ) -> Result<T> {
        let g = self.lock();
        let raw = g.disk.read(PROJECT_FILE)?;
        let project_file = parse_config(&g.disk, &raw)?;
        let tree = g.store.tree();
        let read_doc = |id: &str| {
            let node = g.store.get(id).ok()?;
            let doc = node.doc().ok()?;
            Some((node.path.clone(), doc.body.clone()))
        };
        Ok(build(
            &g.disk.root,
            project_file,
            &tree.manuscript,
            &read_doc,
        ))
    }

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

    pub(crate) fn series_meta_set(
        &mut self,
        series: Option<&str>,
        series_number: Option<&str>,
        series_id: Option<&str>,
    ) -> Result<bool> {
        let clean_series = match series {
            Some(s) => Some(crate::series::clean_series_title(s)?),
            None => None,
        };
        let clean_num = match series_number {
            Some(n) => crate::series::clean_book_number(Some(n))?,
            None => None,
        };
        let clean_id = match series_id {
            Some(id) => {
                if !crate::series::is_valid_series_id(id) {
                    return Err(Error::Invalid("invalid series_id".into()));
                }
                Some(id.to_string())
            }
            None => None,
        };
        let raw = self.disk.read(PROJECT_FILE)?;
        let expected_hash = hash(&raw);
        let mut config = parse_config(&self.disk, &raw)?;
        let mut bytes = Some(raw.clone());
        let items: [(&str, &[&str], Option<&str>); 3] = [
            ("series", SERIES_AFTER, clean_series.as_deref()),
            ("series_number", SERIES_NUMBER_AFTER, clean_num.as_deref()),
            ("series_id", SERIES_ID_AFTER, clean_id.as_deref()),
        ];
        for (key, after, val) in items {
            bytes = bytes.and_then(|b| {
                rewrite_entry(&b, key, after, |block, comment, nl| {
                    let comment = if block.is_empty() { comment } else { "" };
                    val.map(|s| vec![format!("{key}: {}{comment}{nl}", scalar_line(s))])
                })
            });
            match val {
                Some(s) => {
                    config.extra.insert(key.into(), JsonValue::String(s.into()));
                }
                None => {
                    config.extra.remove(key);
                }
            }
        }
        let out = bytes
            .filter(|b| super::format::project_from_yaml(b).is_ok_and(|c| c == config))
            .unwrap_or_else(|| to_yaml(&config).into_bytes());
        if out == raw {
            self.config = config;
            return Ok(false);
        }
        self.write_config_guarded(&expected_hash, &out, config)
    }

    pub(crate) fn write_config_guarded(
        &mut self,
        expected_hash: &str,
        out: &[u8],
        config: ProjectFile,
    ) -> Result<bool> {
        if out.len() as u64 > super::backup::zip_check::MAX_YAML_BYTES {
            return Err(Error::Invalid(
                "kalem.yaml exceeds the 1 MB safety limit".into(),
            ));
        }
        let parsed = parse_config(&self.disk, out)?;
        let _ = config;
        let outcome = replace_guarded(&mut self.disk, PROJECT_FILE, out, &mut |d| {
            verify_raw_disk_target(d, PROJECT_FILE, expected_hash)
                .ok()
                .flatten()
                .is_some()
        })?;
        match outcome {
            GuardedOutcome::Written { durability_warning } => {
                self.config = parsed;
                Ok(durability_warning)
            }
            GuardedOutcome::Stale => Err(Error::Conflict("config_changed".into())),
        }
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
