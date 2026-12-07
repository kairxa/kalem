mod snapshot;
mod yaml;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as JsonValue;

use self::yaml::{
    CALENDAR_AFTER, CALENDAR_KEY, Calendars, END_BEFORE, EventEdit, MAX_EVENTS, SECONDARY_AFTER,
    SECONDARY_KEY, TRASH_DEPTH, calendar_block, calendar_yaml, clean_list, clean_text,
    patch_events, read_calendar, shift_end, splice_events, text_of,
};
use super::codex::manuscript_docs;
use super::format::{PROJECT_FILE, from_yaml, scalar_text, to_yaml};
use super::plot::rewrite_entry;
use super::{Inner, Project, ids, parse_config};
use crate::core::calendar::{
    Calendar, CalendarConfig, DateInput, Lang, StoryInstant, canonical, parse_canonical,
    parse_sort_key, sort_key,
};
use crate::core::model::{CodexKind, MetaPatch};
use crate::core::timeline::{
    ParsedWhen, StoredEvent, TIMELINE_FILE, TimelineCodexPatch, TimelineEvent, TimelineEventPatch,
    TimelineFile, TimelineScenePatch, TimelineSnapshot,
};
use crate::core::{Error, Result};

pub(super) struct Removed {
    id: String,
    index: usize,
    raw: String,
}

impl Inner {
    fn date_lang(&self) -> Lang {
        Lang::of(self.timeline_lang.as_deref().unwrap_or(&self.config.lang))
    }

    fn calendars(&self) -> Calendars {
        let lang = self.date_lang();
        let mut warnings = Vec::new();
        let primary_config =
            read_calendar(&self.config, CALENDAR_KEY, &mut warnings).unwrap_or_default();
        let secondary_config = read_calendar(&self.config, SECONDARY_KEY, &mut warnings);
        let primary = Calendar::new(&primary_config, lang).unwrap_or_else(|e| {
            warnings.push(format!(
                "kalem.yaml: `calendar` is not usable ({e}); Gregorian is shown"
            ));
            Calendar::gregorian(lang)
        });
        let secondary = secondary_config
            .as_ref()
            .and_then(|c| match Calendar::new(c, lang) {
                Ok(cal) => Some(cal),
                Err(e) => {
                    warnings.push(format!(
                        "kalem.yaml: `secondary_calendar` is not usable ({e})"
                    ));
                    None
                }
            });
        Calendars {
            primary_config,
            secondary_config,
            primary,
            secondary,
            warnings,
        }
    }

    fn read_timeline_file(&self) -> Result<std::result::Result<TimelineFile, String>> {
        let Some(bytes) = self.disk.read_opt(TIMELINE_FILE)? else {
            return Ok(Ok(TimelineFile::default()));
        };
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(Ok(TimelineFile::default()));
        }
        Ok(super::format::from_yaml::<TimelineFile>(&bytes))
    }

    fn timeline_file_for_write(&self) -> Result<TimelineFile> {
        self.read_timeline_file()?.map_err(|e| {
            Error::Invalid(format!(
                "timeline.yaml could not be read ({e}); fix it by hand before adding events"
            ))
        })
    }

    fn write_events(&mut self, after: &TimelineFile, edit: EventEdit) -> Result<Option<String>> {
        let old = self.disk.read_opt(TIMELINE_FILE)?.unwrap_or_default();
        let same = |b: &[u8]| from_yaml::<TimelineFile>(b).as_ref() == Ok(after);
        let patched = patch_events(&old, &edit)
            .filter(|(b, _)| same(b))
            .or_else(|| {
                let removed = match edit {
                    EventEdit::Remove(id) => self
                        .read_timeline_file()
                        .ok()?
                        .ok()?
                        .events
                        .into_iter()
                        .find(|e| e.id == id)
                        .map(|e| to_yaml(&[e])),
                    _ => None,
                };
                splice_events(&old, &after.events)
                    .filter(|b| same(b))
                    .map(|b| (b, removed))
            });
        let (bytes, removed) = match patched {
            Some(done) => done,
            None => {
                let removed = match edit {
                    EventEdit::Remove(id) => self
                        .read_timeline_file()?
                        .ok()
                        .and_then(|f| f.events.into_iter().find(|e| e.id == id))
                        .map(|e| to_yaml(&[e])),
                    _ => None,
                };
                (to_yaml(after).into_bytes(), removed)
            }
        };
        if old != bytes {
            self.disk.write(TIMELINE_FILE, &bytes)?;
        }
        Ok(removed)
    }

    fn parse_when(&self, cal: &Calendar, text: &str) -> Result<StoryInstant> {
        parse_canonical(text)
            .or_else(|_| cal.parse(text))
            .map_err(|e| Error::Invalid(format!("date: {e}")))
    }

    fn read_when(cal: &Calendar, text: &str) -> Option<StoryInstant> {
        parse_canonical(text)
            .ok()
            .or_else(|| cal.parse_lenient(text).ok())
    }

    fn timeline_calendar_set(
        &mut self,
        calendar: &CalendarConfig,
        secondary: Option<&CalendarConfig>,
    ) -> Result<()> {
        let lang = self.date_lang();
        Calendar::new(calendar, lang).map_err(|e| Error::Invalid(format!("calendar: {e}")))?;
        if let Some(s) = secondary {
            Calendar::new(s, lang).map_err(|e| Error::Invalid(format!("second calendar: {e}")))?;
        }
        let raw = self.disk.read(PROJECT_FILE)?;
        let mut config = parse_config(&self.disk, &raw)?;
        let primary = (calendar != &CalendarConfig::default()).then(|| calendar_yaml(calendar));
        let second = secondary.map(calendar_yaml);
        let mut bytes = Some(raw.clone());
        let mut wanted: Vec<(&str, Option<CalendarConfig>)> = Vec::new();
        for (key, after, body) in [
            (CALENDAR_KEY, CALENDAR_AFTER, &primary),
            (SECONDARY_KEY, SECONDARY_AFTER, &second),
        ] {
            match body {
                Some(b) => {
                    let value: JsonValue = from_yaml(b.as_bytes())
                        .map_err(|e| Error::Invalid(format!("calendar: {e}")))?;
                    wanted.push((key, serde_json::from_value(value.clone()).ok()));
                    config.extra.insert(key.into(), value);
                }
                None => {
                    wanted.push((key, None));
                    config.extra.remove(key);
                }
            }
            bytes = bytes.and_then(|b| {
                rewrite_entry(&b, key, after, |block, comment, nl| {
                    body.as_ref()
                        .map(|v| calendar_block(key, block, comment, v, nl))
                })
            });
        }
        if let Some(parsed) = bytes
            .as_deref()
            .and_then(|b| super::format::project_from_yaml(b).ok())
        {
            for (key, want) in &wanted {
                if let Some(v) = parsed.extra.get(*key)
                    && want.is_some()
                    && serde_json::from_value::<CalendarConfig>(v.clone()).ok() == *want
                {
                    config.extra.insert((*key).into(), v.clone());
                }
            }
        }
        self.write_config(&raw, bytes, config, |a, b| a == b)
    }

    fn event_from_input(
        &self,
        cal: &Calendar,
        ev: &TimelineEvent,
        id: String,
    ) -> Result<StoredEvent> {
        let title = clean_text(Some(&ev.title))?
            .ok_or_else(|| Error::Invalid("an event needs a title".into()))?;
        let mut start = self.parse_when(cal, &ev.when)?;
        let circa = ev.circa || start.circa;
        start.circa = false;
        let end = match ev
            .when_end
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            None => None,
            Some(t) => {
                let mut e = self.parse_when(cal, t)?;
                e.circa = false;
                if e.order() < start.order() {
                    return Err(Error::Invalid("the end comes before the start".into()));
                }
                Some(canonical(&e))
            }
        };
        Ok(StoredEvent {
            id,
            title,
            when: canonical(&start),
            when_end: end,
            circa,
            plotlines: clean_list(&ev.plotlines),
            participants: clean_list(&ev.participants),
            location: clean_text(ev.location.as_deref())?,
            notes: clean_text(ev.notes.as_deref())?,
            is_memory: ev.is_memory,
            extra: BTreeMap::new(),
        })
    }

    fn timeline_event_create(&mut self, ev: &TimelineEvent) -> Result<String> {
        let mut file = self.timeline_file_for_write()?;
        if file.events.len() >= MAX_EVENTS {
            return Err(Error::Invalid("timeline.yaml is full".into()));
        }
        let cal = self.calendars().primary;
        let taken: BTreeSet<String> = file.events.iter().map(|e| e.id.clone()).collect();
        let id = ids::new_id(|s| taken.contains(s));
        let stored = self.event_from_input(&cal, ev, id.clone())?;
        file.events.push(stored.clone());
        self.write_events(&file, EventEdit::Add(&stored))?;
        Ok(id)
    }

    fn timeline_event_update(&mut self, id: &str, patch: &TimelineEventPatch) -> Result<()> {
        let mut file = self.timeline_file_for_write()?;
        let cal = self.calendars().primary;
        let i = file
            .events
            .iter()
            .position(|e| e.id == id)
            .ok_or_else(|| Error::NotFound(format!("timeline event {id}")))?;
        let mut next = file.events[i].clone();
        if let Some(t) = &patch.title {
            next.title = clean_text(Some(t))?
                .ok_or_else(|| Error::Invalid("an event needs a title".into()))?;
        }
        let mut text_circa = false;
        if let Some(w) = &patch.when {
            let mut start = self.parse_when(&cal, w)?;
            text_circa = start.circa;
            start.circa = false;
            next.when = canonical(&start);
        }
        if let Some(c) = patch.circa {
            next.circa = c;
        }
        next.circa |= text_circa;
        if let Some(end) = &patch.when_end {
            next.when_end = match end.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                None => None,
                Some(t) => {
                    let mut e = self.parse_when(&cal, t)?;
                    e.circa = false;
                    Some(canonical(&e))
                }
            };
        }
        if patch.when.is_some() || patch.when_end.is_some() {
            let start = Self::read_when(&cal, &next.when);
            let end = next
                .when_end
                .as_deref()
                .and_then(|t| Self::read_when(&cal, t));
            if let (Some(s), Some(e)) = (start, end)
                && e.order() < s.order()
            {
                return Err(Error::Invalid(END_BEFORE.into()));
            }
        }
        if let Some(list) = &patch.plotlines {
            next.plotlines = clean_list(list);
        }
        if let Some(list) = &patch.participants {
            next.participants = clean_list(list);
        }
        if let Some(loc) = &patch.location {
            next.location = clean_text(loc.as_deref())?;
        }
        if let Some(n) = &patch.notes {
            next.notes = clean_text(n.as_deref())?;
        }
        if let Some(m) = patch.is_memory {
            next.is_memory = m;
        }
        if next == file.events[i] {
            return Ok(());
        }
        file.events[i] = next.clone();
        self.write_events(&file, EventEdit::Replace(&next))?;
        Ok(())
    }

    fn timeline_event_delete(&mut self, id: &str) -> Result<()> {
        let mut file = self.timeline_file_for_write()?;
        let index = file
            .events
            .iter()
            .position(|e| e.id == id)
            .ok_or_else(|| Error::NotFound(format!("timeline event {id}")))?;
        file.events.remove(index);
        if let Some(raw) = self.write_events(&file, EventEdit::Remove(id))? {
            self.timeline_trash.push(Removed {
                id: id.to_string(),
                index,
                raw,
            });
            if self.timeline_trash.len() > TRASH_DEPTH {
                self.timeline_trash.remove(0);
            }
        }
        Ok(())
    }

    fn timeline_event_restore(&mut self, id: &str) -> Result<()> {
        let at = self
            .timeline_trash
            .iter()
            .rposition(|r| r.id == id)
            .ok_or_else(|| Error::NotFound(format!("deleted timeline event {id}")))?;
        let mut file = self.timeline_file_for_write()?;
        if file.events.iter().any(|e| e.id == id) {
            return Err(Error::Invalid(format!(
                "timeline event {id} is already there"
            )));
        }
        let raw = self.timeline_trash[at].raw.clone();
        let back: Vec<StoredEvent> = from_yaml(raw.as_bytes())
            .map_err(|e| Error::Invalid(format!("timeline event {id} could not be read ({e})")))?;
        let [ev] = &back[..] else {
            return Err(Error::Invalid(format!(
                "timeline event {id} could not be read"
            )));
        };
        if ev.id != id {
            return Err(Error::Invalid(format!(
                "timeline event {id} could not be read"
            )));
        }
        let index = self.timeline_trash[at].index.min(file.events.len());
        file.events.insert(index, ev.clone());
        self.write_events(&file, EventEdit::Insert(index, &raw))?;
        self.timeline_trash.remove(at);
        Ok(())
    }

    fn timeline_scene_set(&mut self, id: &str, patch: &TimelineScenePatch) -> Result<()> {
        if !manuscript_docs(&self.store).contains(&id) {
            return Err(Error::Invalid(format!(
                "{id} is not a scene in the manuscript"
            )));
        }
        let cal = self.calendars().primary;
        let node_meta = self.store.get(id)?.front().meta.clone();
        let mut meta: BTreeMap<String, Option<JsonValue>> = BTreeMap::new();
        let mut start = text_of(&node_meta, "when").and_then(|t| Self::read_when(&cal, &t));
        if let Some(when) = &patch.when {
            match when.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                None => {
                    start = None;
                    for k in ["when", "when_end", "story_date", "story_sort"] {
                        meta.insert(k.into(), None);
                    }
                }
                Some(t) => {
                    let at = self.parse_when(&cal, t)?;
                    meta.insert("when".into(), Some(canonical(&at).into()));
                    meta.insert("story_date".into(), Some(cal.format(&at).into()));
                    meta.insert("story_sort".into(), Some(sort_key(&at).into()));
                    start = Some(at);
                }
            }
        }
        if let Some(end) = &patch.when_end {
            match end.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                None => {
                    meta.insert("when_end".into(), None);
                }
                Some(t) => {
                    let s = start
                        .ok_or_else(|| Error::Invalid("set the start before the end".into()))?;
                    let mut e = self.parse_when(&cal, t)?;
                    e.circa = false;
                    if e.order() < s.order() {
                        return Err(Error::Invalid(END_BEFORE.into()));
                    }
                    meta.insert("when_end".into(), Some(canonical(&e).into()));
                }
            }
        } else if let Some(s) = start.filter(|_| patch.when.is_some())
            && let Some(e) = text_of(&node_meta, "when_end").and_then(|t| Self::read_when(&cal, &t))
            && e.order() < s.order()
        {
            return Err(Error::Invalid(END_BEFORE.into()));
        }
        if let Some(m) = patch.is_memory {
            meta.insert("is_memory".into(), m.then_some(JsonValue::Bool(true)));
        }
        for (key, list) in [
            ("participants", &patch.participants),
            ("plotlines", &patch.plotlines),
        ] {
            if let Some(list) = list {
                let clean = clean_list(list);
                meta.insert(
                    key.into(),
                    (!clean.is_empty()).then(|| {
                        JsonValue::Array(clean.into_iter().map(JsonValue::from).collect())
                    }),
                );
            }
        }
        if let Some(loc) = &patch.location {
            meta.insert(
                "location".into(),
                clean_text(loc.as_deref())?.map(JsonValue::from),
            );
        }
        let synopsis = match &patch.synopsis {
            Some(s) => Some(clean_text(s.as_deref())?),
            None => None,
        };
        let meta_patch = MetaPatch {
            synopsis,
            meta: (!meta.is_empty()).then_some(meta),
            ..MetaPatch::default()
        };
        if meta_patch == MetaPatch::default() {
            return Ok(());
        }
        self.doc_set_meta(id, &meta_patch).map(|_| ())
    }

    pub(super) fn dates_in_step(&self, id: &str, patch: &MetaPatch) -> Result<Option<MetaPatch>> {
        let Some(meta) = &patch.meta else {
            return Ok(None);
        };
        let sort_moved = meta.contains_key("story_sort");
        if meta.contains_key("when") || !(sort_moved || meta.contains_key("story_date")) {
            return Ok(None);
        }
        let front = self.store.get(id)?.front();
        let old = &front.meta;
        let Some(old_when) = text_of(old, "when") else {
            return Ok(None);
        };
        let cal = self.calendars().primary;
        let old_start = Self::read_when(&cal, &old_when);
        let after = |k: &str| match meta.get(k) {
            Some(v) => v
                .as_ref()
                .and_then(scalar_text)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            None => text_of(old, k),
        };
        let label_was_ours = old_start
            .is_some_and(|s| text_of(old, "story_date").as_deref() == Some(&cal.format(&s)));
        let picked = if sort_moved {
            after("story_sort")
                .and_then(|t| parse_sort_key(&t))
                .map(|mut at| {
                    at.circa = old_start.is_some_and(|s| s.circa);
                    at
                })
        } else {
            after("story_date").and_then(|t| self.parse_when(&cal, &t).ok())
        };
        let mut out = meta.clone();
        match picked {
            Some(at) => {
                out.insert("when".into(), Some(canonical(&at).into()));
                if !sort_moved {
                    out.insert("story_sort".into(), Some(sort_key(&at).into()));
                } else if !meta.contains_key("story_date") && label_was_ours {
                    out.insert("story_date".into(), Some(cal.format(&at).into()));
                }
                let end = text_of(old, "when_end").and_then(|t| Self::read_when(&cal, &t));
                if let (Some(end), Some(was)) = (end, old_start) {
                    let shifted = shift_end(end, was, at, cal.hours_per_day());
                    let kept = shifted.filter(|e| e.order() >= at.order());
                    out.insert("when_end".into(), kept.map(|e| canonical(&e).into()));
                }
            }
            None => {
                out.insert("when".into(), None);
                out.insert("when_end".into(), None);
                if sort_moved && !meta.contains_key("story_date") && label_was_ours {
                    out.insert("story_date".into(), None);
                }
            }
        }
        Ok(Some(MetaPatch {
            meta: Some(out),
            ..patch.clone()
        }))
    }

    fn timeline_codex_set(&mut self, id: &str, patch: &TimelineCodexPatch) -> Result<()> {
        let entry = self
            .codex
            .entries
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| Error::NotFound(format!("codex entry {id}")))?;
        let is_person = entry.kind == CodexKind::Character;
        let cal = self.calendars().primary;
        let mut meta: BTreeMap<String, Option<JsonValue>> = BTreeMap::new();
        for (key, value) in [
            ("born", &patch.born),
            ("died", &patch.died),
            ("date", &patch.date),
            ("date_end", &patch.date_end),
        ] {
            let Some(value) = value else { continue };
            if !is_person && matches!(key, "born" | "died") {
                return Err(Error::Invalid("only characters are born and die".into()));
            }
            let parsed = match value.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                None => None,
                Some(t) => Some(canonical(&self.parse_when(&cal, t)?)),
            };
            meta.insert(key.into(), parsed.map(JsonValue::from));
        }
        if meta.is_empty() {
            return Ok(());
        }
        let effective = |key: &str| match meta.get(key) {
            Some(v) => v.as_ref().and_then(JsonValue::as_str).map(str::to_string),
            None => text_of(&entry.meta, key),
        };
        for (from, to, what) in [
            ("born", "died", "death comes before birth"),
            ("date", "date_end", END_BEFORE),
        ] {
            if !meta.contains_key(from) && !meta.contains_key(to) {
                continue;
            }
            let a = effective(from).and_then(|t| Self::read_when(&cal, &t));
            let b = effective(to).and_then(|t| Self::read_when(&cal, &t));
            if let (Some(a), Some(b)) = (a, b)
                && b.order() < a.order()
            {
                return Err(Error::Invalid(what.into()));
            }
        }
        let patch = MetaPatch {
            meta: Some(meta),
            ..MetaPatch::default()
        };
        self.doc_set_meta(id, &patch).map(|_| ())
    }
}

impl Project {
    pub fn timeline_snapshot(&self) -> Result<TimelineSnapshot> {
        self.lock().timeline_snapshot()
    }

    pub fn timeline_set_lang(&self, lang: Option<&str>) {
        if let Some(code) = lang.map(str::trim).filter(|c| !c.is_empty()) {
            self.lock().timeline_lang = Some(code.to_string());
        }
    }

    pub fn timeline_parse(&self, text: &str) -> Result<ParsedWhen> {
        self.lock().timeline_parse(text)
    }

    pub fn timeline_compose(&self, input: &DateInput) -> Result<ParsedWhen> {
        self.lock().timeline_compose(input)
    }

    pub fn timeline_format(
        &self,
        calendar: &CalendarConfig,
        whens: &[String],
    ) -> Result<Vec<String>> {
        let lang = self.lock().date_lang();
        let cal =
            Calendar::new(calendar, lang).map_err(|e| Error::Invalid(format!("calendar: {e}")))?;
        Ok(whens
            .iter()
            .map(|w| match parse_canonical(w) {
                Ok(at) => cal.format(&at),
                Err(_) => String::new(),
            })
            .collect())
    }

    pub fn timeline_calendar_set(
        &mut self,
        calendar: &CalendarConfig,
        secondary: Option<&CalendarConfig>,
    ) -> Result<TimelineSnapshot> {
        self.run(true, |g| {
            g.timeline_calendar_set(calendar, secondary)?;
            g.timeline_snapshot()
        })
    }

    pub fn timeline_event_create(&mut self, event: &TimelineEvent) -> Result<TimelineSnapshot> {
        self.run(true, |g| {
            g.timeline_event_create(event)?;
            g.timeline_snapshot()
        })
    }

    pub fn timeline_event_update(
        &mut self,
        id: &str,
        patch: &TimelineEventPatch,
    ) -> Result<TimelineSnapshot> {
        self.run(true, |g| {
            g.timeline_event_update(id, patch)?;
            g.timeline_snapshot()
        })
    }

    pub fn timeline_event_restore(&mut self, id: &str) -> Result<TimelineSnapshot> {
        self.run(true, |g| {
            g.timeline_event_restore(id)?;
            g.timeline_snapshot()
        })
    }

    pub fn timeline_event_delete(&mut self, id: &str) -> Result<TimelineSnapshot> {
        self.run(true, |g| {
            g.timeline_event_delete(id)?;
            g.timeline_snapshot()
        })
    }

    pub fn timeline_scene_set(
        &mut self,
        id: &str,
        patch: &TimelineScenePatch,
    ) -> Result<TimelineSnapshot> {
        self.run_doc(id, true, |g| {
            g.timeline_scene_set(id, patch)?;
            g.timeline_snapshot()
        })
    }

    pub fn timeline_codex_set(
        &mut self,
        id: &str,
        patch: &TimelineCodexPatch,
    ) -> Result<TimelineSnapshot> {
        self.run_doc(id, true, |g| g.timeline_codex_set(id, patch))?;
        self.timeline_snapshot()
    }
}

pub fn calendar_presets() -> Vec<crate::core::calendar::CustomCalendar> {
    crate::core::calendar::presets()
}
