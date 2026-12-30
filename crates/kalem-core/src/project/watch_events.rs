use std::path::PathBuf;

use super::format::PROJECT_FILE;
use super::{EventSource, Inner, collections, conflicts, parse_config, research};
use crate::style::STYLE_FILE;
use crate::watch::{CoreEvent, diff, is_ignored};
use crate::{Result, log};
#[cfg(feature = "sync")]
use kalem_sync_engine::local::AdoptedFile;

impl Inner {
    pub(super) fn external_changed(&mut self, paths: &[PathBuf]) -> Vec<CoreEvent> {
        #[cfg(feature = "sync")]
        {
            self.disk.receiving_events = true;
        }
        let revisions = self.revision_events(paths, EventSource::SyncApply);
        let mut events = self.handle_project_events(paths, EventSource::SyncApply);
        events.extend(revisions);
        #[cfg(feature = "sync")]
        {
            self.disk.receiving_events = false;
        }
        events
    }

    pub(super) fn handle_project_events(
        &mut self,
        paths: &[PathBuf],
        source: EventSource,
    ) -> Vec<CoreEvent> {
        #[cfg(feature = "sync")]
        self.disk.react_begin();
        let events = self.handle_project_events_inner(paths, source);
        #[cfg(feature = "sync")]
        self.disk.react_end();
        events
    }

    fn handle_project_events_inner(
        &mut self,
        paths: &[PathBuf],
        source: EventSource,
    ) -> Vec<CoreEvent> {
        let root = self.disk.root.clone();
        let fs = self.disk.fs.clone();
        let sync = source == EventSource::SyncApply;
        let relevant: Vec<&PathBuf> = paths
            .iter()
            .filter(|p| {
                !is_ignored(&root, p) && (sync || !self.disk.writes.is_ours(fs.as_ref(), p))
            })
            .collect();
        if relevant.is_empty() {
            return Vec::new();
        }
        #[cfg(feature = "sync")]
        if source == EventSource::Watcher {
            for p in &relevant {
                if let Ok(rel) = p.strip_prefix(&root) {
                    self.disk
                        .notify_external(&rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        self.disk.changed();
        let mut events = Vec::new();
        let rels: Vec<String> = relevant
            .iter()
            .filter_map(|p| p.strip_prefix(&root).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect();
        let now = (self.clock)();
        let moved = if source == EventSource::SyncApply {
            Vec::new()
        } else {
            conflicts::sweep_paths(&mut self.disk, &rels, now)
        };
        events.extend(
            self.conflict_events(
                &moved
                    .iter()
                    .map(|(_, copy)| copy.clone())
                    .collect::<Vec<_>>(),
            ),
        );
        let relevant: Vec<&PathBuf> = relevant
            .into_iter()
            .filter(|p| {
                !moved
                    .iter()
                    .any(|(original, _)| self.disk.abs(original) == **p)
            })
            .collect();
        if relevant.is_empty() {
            return events;
        }
        let config_path = root.join(PROJECT_FILE);
        let collections_path = root.join(collections::COLLECTIONS_FILE);
        let style_path = root.join(STYLE_FILE);
        let assets_dir = root.join(crate::assets::ASSETS_DIR);
        let cuttings_dir = root.join(crate::cuttings::CUTTINGS_DIR);
        let is_asset = |p: &PathBuf| p.starts_with(&assets_dir);
        let is_cutting = |p: &PathBuf| p.starts_with(&cuttings_dir);
        let mut reloaded = false;
        if relevant.iter().any(|p| **p == config_path) {
            match self.reload_config() {
                Ok(changed) => reloaded = changed,
                Err(e) => log(&format!(
                    "kalem.yaml not reloaded: {}",
                    self.disk.shown_err(&e)
                )),
            }
        }
        if relevant.iter().any(|p| {
            **p != config_path
                && **p != collections_path
                && **p != style_path
                && !is_asset(p)
                && !is_cutting(p)
        }) {
            events.extend(self.rescan_and_diff());
        }
        if relevant.iter().any(|p| is_asset(p)) {
            match self.assets_list() {
                Ok(list) => events.push(CoreEvent::Assets(list)),
                Err(e) => log(&format!("assets not listed: {}", self.disk.shown_err(&e))),
            }
        }
        if research::research_changes(&root, &relevant) {
            match self.research_list() {
                Ok(list) => events.push(CoreEvent::Research(list)),
                Err(e) => log(&format!("research not listed: {}", self.disk.shown_err(&e))),
            }
        }
        if reloaded {
            events.push(CoreEvent::Reloaded(Box::new(self.snapshot())));
        }
        if relevant
            .iter()
            .any(|p| **p == root.join(crate::timeline::TIMELINE_FILE))
        {
            events.push(CoreEvent::Timeline);
        }
        if relevant.iter().any(|p| **p == style_path) {
            events.push(CoreEvent::Style);
        }
        if relevant.iter().any(|p| is_cutting(p)) {
            events.push(CoreEvent::Cuttings);
        }
        if relevant.iter().any(|p| **p == collections_path) {
            let shown = self.collections_list();
            let list = shown.unwrap_or_else(|e| {
                log(&format!(
                    "{}: {}",
                    collections::COLLECTIONS_FILE,
                    self.disk.shown_err(&e)
                ));
                Vec::new()
            });
            events.push(CoreEvent::Collections(list));
        }
        self.sync_codex(true);
        events.extend(self.take_codex_events());
        events
    }

    pub(super) fn rescan_and_diff(&mut self) -> Vec<CoreEvent> {
        let Some(old) = self.rescan() else {
            return Vec::new();
        };
        diff(&old, &self.store)
            .into_iter()
            .map(CoreEvent::External)
            .collect()
    }

    #[cfg(feature = "sync")]
    pub(super) fn rescan_and_diff_checked(&mut self) -> Option<(Vec<CoreEvent>, Vec<AdoptedFile>)> {
        let old = self.rescan()?;
        let adopted = std::mem::take(&mut self.adopted_pending);
        Some((
            diff(&old, &self.store)
                .into_iter()
                .map(CoreEvent::External)
                .collect(),
            adopted,
        ))
    }

    #[cfg(feature = "sync")]
    pub(super) fn requeue_adopted(&mut self, adopted: Vec<AdoptedFile>) {
        let waiting = std::mem::take(&mut self.adopted_pending);
        let mut older: Vec<AdoptedFile> = adopted
            .into_iter()
            .filter(|file| !waiting.iter().any(|kept| kept.path == file.path))
            .collect();
        older.extend(waiting);
        self.adopted_pending = older;
    }

    pub(super) fn retry_stale(&mut self) -> Vec<CoreEvent> {
        if !self.stale {
            return Vec::new();
        }
        let mut events = self.rescan_and_diff();
        self.sync_codex(true);
        events.extend(self.take_codex_events());
        events
    }

    pub(super) fn reload_config(&mut self) -> Result<bool> {
        let raw = self.disk.read(PROJECT_FILE)?;
        let config = parse_config(&self.disk, &raw)?;
        let changed = config != self.config;
        self.config = config;
        Ok(changed)
    }
}
