use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value as JsonValue;

use super::codex::manuscript_docs;
use super::format::{
    PROJECT_FILE, ProjectFile, from_yaml, scalar_text, to_yaml, top_level_line, trailing_comment,
};
use super::plot::{indent_of, is_note, rewrite_entry};
use super::yamlmerge::{
    Nested, bare, indented, line_ending, merge_item, merge_map, outdented, seq_spans,
};
use super::{Inner, Project, ids, parse_config};
use crate::core::calendar::{
    Calendar, CalendarConfig, CalendarSystem, DateInput, DatePrecision, Lang, StoryInstant,
    canonical, legacy_instant, parse_canonical, parse_sort_key, sort_key,
};
use crate::core::model::{CodexKind, MetaPatch};
use crate::core::store::NodeData;
use crate::core::timeline::{
    ContinuityIssue, Life, Lifespan, ManuscriptPlace, ParsedWhen, StoredEvent, TIMELINE_FILE,
    TimelineCast, TimelineCodexPatch, TimelineCounts, TimelineEvent, TimelineEventPatch,
    TimelineFile, TimelineItem, TimelineMark, TimelineScenePatch, TimelineSnapshot, TimelineSource,
    UnscheduledScene, check_cast,
};
use crate::core::{Error, Result};

const CALENDAR_KEY: &str = "calendar";

fn shift_end(
    end: StoryInstant,
    was: StoryInstant,
    at: StoryInstant,
    hours_per_day: u32,
) -> Option<StoryInstant> {
    let days = at.day.checked_sub(was.day)?;
    let Some(end_minute) = end.minute else {
        return Some(StoryInstant {
            day: end.day.checked_add(days)?,
            ..end
        });
    };
    let day_len = i64::from(hours_per_day.max(1)) * 60;
    let clock = match (was.minute, at.minute) {
        (Some(a), Some(b)) => i64::from(b) - i64::from(a),
        _ => 0,
    };
    let delta = days.checked_mul(day_len)?.checked_add(clock)?;
    let total = end
        .day
        .checked_mul(day_len)?
        .checked_add(i64::from(end_minute))?
        .checked_add(delta)?;
    let day = total.div_euclid(day_len);
    let minute = u32::try_from(total.rem_euclid(day_len)).ok()?;
    let precision = if end.precision == DatePrecision::Hour && minute % 60 != 0 {
        DatePrecision::Minute
    } else {
        end.precision
    };
    Some(StoryInstant {
        day,
        minute: Some(minute),
        precision,
        ..end
    })
}
const SECONDARY_KEY: &str = "secondary_calendar";
const CALENDAR_AFTER: &[&str] = &[
    "codex_kinds",
    "plot",
    "fields",
    "plotlines",
    "statuses",
    "labels",
    "targets",
    "lang",
    "title",
    "id",
];
const SECONDARY_AFTER: &[&str] = &[
    "calendar",
    "codex_kinds",
    "plot",
    "fields",
    "plotlines",
    "statuses",
    "labels",
    "targets",
    "lang",
    "title",
    "id",
];
const MAX_YEAR_MARKS: usize = 80;
const MAX_MONTH_YEARS: usize = 40;
const MAX_EVENTS: usize = 5000;
const MAX_TEXT: usize = 4000;
const TRASH_DEPTH: usize = 30;
const EVENT_KEYS: &[&str] = &[
    "id",
    "title",
    "when",
    "when_end",
    "circa",
    "plotlines",
    "participants",
    "location",
    "notes",
    "is_memory",
];
const CALENDAR_KEYS: &[&str] = &["system", "anchor", "custom"];
const CUSTOM_KEYS: &[&str] = &[
    "name",
    "epoch",
    "hours_per_day",
    "months",
    "eras",
    "leap",
    "weekdays",
];
const MONTH_KEYS: &[&str] = &["name", "days"];
const END_BEFORE: &str = "the end comes before the start";

pub(super) struct Removed {
    id: String,
    index: usize,
    raw: String,
}

enum EventEdit<'a> {
    Add(&'a StoredEvent),
    Remove(&'a str),
    Replace(&'a StoredEvent),
    Insert(usize, &'a str),
}

fn patch_events(raw: &[u8], edit: &EventEdit) -> Option<(Vec<u8>, Option<String>)> {
    let text = std::str::from_utf8(raw).ok()?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let nl = line_ending(&lines);
    let spans = seq_spans(&lines, "events")?;
    let ids: Vec<String> = spans
        .items
        .iter()
        .map(|&(s, e)| {
            let one: Vec<StoredEvent> =
                from_yaml(outdented(&lines[s..e], spans.indent).as_bytes()).ok()?;
            match &one[..] {
                [ev] => Some(ev.id.clone()),
                _ => None,
            }
        })
        .collect::<Option<_>>()?;
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    let header = |empty: bool| {
        let h = spans.head?;
        let rest = &bare(lines[h])["events:".len()..];
        let comment = trailing_comment(rest);
        Some(if empty {
            format!("events: []{comment}{nl}")
        } else {
            format!("events:{comment}{nl}")
        })
    };
    let mut removed = None;
    let place = |out: &mut Vec<String>, index: Option<usize>, item: &str| {
        let new = indented(item, spans.indent, nl);
        match spans.head {
            None => {
                if let Some(last) = out.last_mut()
                    && !last.ends_with('\n')
                {
                    last.push_str(nl);
                }
                out.push(format!("events:{nl}"));
                out.extend(new);
            }
            Some(h) => {
                let at = index
                    .and_then(|i| spans.items.get(i).map(|s| s.0))
                    .unwrap_or_else(|| spans.items.last().map_or(h + 1, |s| s.1));
                out.splice(at..at, new);
                if spans.items.is_empty()
                    && let Some(head) = header(false)
                {
                    out[h] = head;
                }
            }
        }
    };
    match edit {
        EventEdit::Add(ev) => place(&mut out, None, &to_yaml(&std::slice::from_ref(*ev))),
        EventEdit::Insert(index, item) => place(&mut out, Some(*index), item),
        EventEdit::Remove(id) => {
            let k = ids.iter().position(|x| x == id)?;
            let (s, e) = spans.items[k];
            removed = Some(outdented(&lines[s..e], spans.indent));
            out.drain(s..e);
            if spans.items.len() == 1 {
                out[spans.head?] = header(true)?;
            }
        }
        EventEdit::Replace(ev) => {
            let k = ids.iter().position(|x| *x == ev.id)?;
            let (s, e) = spans.items[k];
            let merged = merge_item(&lines[s..e], spans.indent, &to_yaml(*ev), EVENT_KEYS, nl)?;
            out.splice(s..e, merged);
        }
    }
    Some((out.concat().into_bytes(), removed))
}

fn splice_events(raw: &[u8], events: &[StoredEvent]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(raw).ok()?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let nl = line_ending(&lines);
    let head = top_level_line(&lines, "events")?.ok()?;
    let rest = &bare(lines[head])["events:".len()..];
    let mut end = head + 1;
    for (j, l) in lines.iter().enumerate().skip(head + 1) {
        if bare(l).trim().is_empty() {
            continue;
        }
        if indent_of(l) == 0 && !bare(l).starts_with([']', '}']) {
            break;
        }
        end = j + 1;
    }
    let comment = if end == head + 1 {
        trailing_comment(rest)
    } else {
        ""
    };
    let mut out: Vec<String> = lines[..head].iter().map(|l| l.to_string()).collect();
    if events.is_empty() {
        out.push(format!("events: []{comment}{nl}"));
    } else {
        out.push(format!("events:{comment}{nl}"));
        out.extend(indented(&to_yaml(&events), 2, nl));
    }
    out.extend(lines[end..].iter().map(|l| l.to_string()));
    Some(out.concat().into_bytes())
}

struct Calendars {
    primary_config: CalendarConfig,
    secondary_config: Option<CalendarConfig>,
    primary: Calendar,
    secondary: Option<Calendar>,
    warnings: Vec<String>,
}

fn read_calendar(
    config: &ProjectFile,
    key: &str,
    warnings: &mut Vec<String>,
) -> Option<CalendarConfig> {
    match config.extra.get(key) {
        None | Some(JsonValue::Null) => None,
        Some(v) => match serde_json::from_value::<CalendarConfig>(v.clone()) {
            Ok(c) => Some(c),
            Err(e) => {
                warnings.push(format!("kalem.yaml: `{key}` could not be read ({e})"));
                None
            }
        },
    }
}

fn text_of(meta: &BTreeMap<String, JsonValue>, key: &str) -> Option<String> {
    meta.get(key)
        .and_then(scalar_text)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn list_of(meta: &BTreeMap<String, JsonValue>, key: &str) -> Vec<String> {
    match meta.get(key) {
        Some(JsonValue::Array(a)) => a
            .iter()
            .filter_map(scalar_text)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(v) => scalar_text(v)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .into_iter()
            .collect(),
        None => Vec::new(),
    }
}

fn clean_list(list: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    list.iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && seen.insert(s.clone()))
        .collect()
}

fn clean_text(v: Option<&str>) -> Result<Option<String>> {
    let Some(t) = v.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    if t.len() > MAX_TEXT {
        return Err(Error::Invalid("that text is too long".into()));
    }
    Ok(Some(t.to_string()))
}

fn scalar(v: impl serde::Serialize) -> String {
    to_yaml(&v).trim_end().to_string()
}

fn flow(pairs: &[(&str, String)]) -> String {
    let inner: Vec<String> = pairs.iter().map(|(k, v)| format!("{k}: {v}")).collect();
    format!("{{ {} }}", inner.join(", "))
}

fn calendar_yaml(c: &CalendarConfig) -> String {
    let mut out = vec![format!("system: {}", scalar(c.system))];
    if c.system == CalendarSystem::Relative
        && let Some(a) = c.anchor.as_deref().map(str::trim).filter(|a| !a.is_empty())
    {
        out.push(format!("anchor: {}", scalar(a)));
    }
    if c.system == CalendarSystem::Custom
        && let Some(def) = &c.custom
    {
        out.push("custom:".into());
        if !def.name.trim().is_empty() {
            out.push(format!("  name: {}", scalar(def.name.trim())));
        }
        out.push(format!("  epoch: {}", scalar(def.epoch.trim())));
        out.push(format!("  hours_per_day: {}", def.hours_per_day));
        out.push("  months:".into());
        for m in &def.months {
            out.push(format!(
                "    - {}",
                flow(&[
                    ("name", scalar(m.name.trim())),
                    ("days", m.days.to_string())
                ])
            ));
        }
        if !def.eras.is_empty() {
            out.push("  eras:".into());
            for e in &def.eras {
                out.push(format!(
                    "    - {}",
                    flow(&[
                        ("name", scalar(e.name.trim())),
                        ("abbr", scalar(e.abbr.trim())),
                        ("start_year", e.start_year.to_string()),
                        ("negative", e.negative.to_string()),
                    ])
                ));
            }
        }
        if let Some(l) = &def.leap {
            out.push(format!(
                "  leap: {}",
                flow(&[
                    ("every_n_years", l.every_n_years.to_string()),
                    ("month_index", l.month_index.to_string()),
                    ("extra_days", l.extra_days.to_string()),
                ])
            ));
        }
        let days: Vec<String> = def
            .weekdays
            .iter()
            .map(|w| w.trim())
            .filter(|w| !w.is_empty())
            .map(scalar)
            .collect();
        if !days.is_empty() {
            out.push(format!("  weekdays: [{}]", days.join(", ")));
        }
    }
    out.join("\n") + "\n"
}

fn calendar_block(key: &str, block: &[&str], comment: &str, body: &str, nl: &str) -> Vec<String> {
    let mut out = vec![format!("{key}:{comment}{nl}")];
    let new: Vec<&str> = body.split_inclusive('\n').collect();
    let months = [Nested {
        key: "months",
        known: MONTH_KEYS,
        inner: &[],
        items: true,
    }];
    let nested = [Nested {
        key: "custom",
        known: CUSTOM_KEYS,
        inner: &months,
        items: false,
    }];
    let merged = (!block.iter().all(|l| is_note(l)))
        .then(|| merge_map(block, &new, CALENDAR_KEYS, &nested, nl))
        .flatten();
    match merged {
        Some(lines) => out.extend(lines),
        None => out.extend(body.lines().map(|line| format!("  {line}{nl}"))),
    }
    out
}

struct Cast {
    by_name: HashMap<String, String>,
    names: HashMap<String, String>,
}

impl Cast {
    fn resolve_all(&self, raw: &[String]) -> Vec<TimelineCast> {
        let mut seen = BTreeSet::new();
        clean_list(raw)
            .iter()
            .map(|p| self.resolve(p))
            .filter(|c| seen.insert(c.entry.clone().unwrap_or_else(|| c.name.to_lowercase())))
            .collect()
    }

    fn resolve(&self, raw: &str) -> TimelineCast {
        let key = raw.trim().to_lowercase();
        let entry = self
            .names
            .contains_key(raw.trim())
            .then(|| raw.trim().to_string())
            .or_else(|| self.by_name.get(&key).cloned());
        let name = entry
            .as_ref()
            .and_then(|e| self.names.get(e).cloned())
            .unwrap_or_else(|| raw.trim().to_string());
        TimelineCast {
            entry,
            name,
            age: None,
            issue: None,
        }
    }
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

    fn cast_index(&self) -> Cast {
        let mut by_name = HashMap::new();
        let mut names = HashMap::new();
        for e in self
            .codex
            .entries
            .iter()
            .filter(|e| e.kind == CodexKind::Character)
        {
            names.insert(e.id.clone(), e.title.clone());
            by_name
                .entry(e.title.trim().to_lowercase())
                .or_insert_with(|| e.id.clone());
            for a in e.aliases.iter().filter(|a| !a.disabled) {
                by_name
                    .entry(a.text.trim().to_lowercase())
                    .or_insert_with(|| e.id.clone());
            }
        }
        Cast { by_name, names }
    }

    pub(super) fn timeline_snapshot(&self) -> Result<TimelineSnapshot> {
        let cals = self.calendars();
        let mut warnings = cals.warnings.clone();
        let cal = &cals.primary;
        let sec = cals.secondary.as_ref();
        let cast = self.cast_index();
        let mut items: Vec<TimelineItem> = Vec::new();
        let mut unscheduled = Vec::new();
        let mut chapters: HashMap<String, u32> = HashMap::new();
        let mut in_chapter: HashMap<String, u32> = HashMap::new();
        let mut counts = TimelineCounts::default();

        let make = |id: String,
                    source: TimelineSource,
                    title: String,
                    start: StoryInstant,
                    end: Option<StoryInstant>| {
            TimelineItem {
                id,
                source,
                title,
                when: canonical(&start),
                when_end: end.as_ref().map(canonical),
                parts: cal.parts(start.day),
                end_parts: end.as_ref().and_then(|e| cal.parts(e.day)),
                display: cal.format(&start),
                display_short: cal.format_short(&start),
                display_long: cal.format_long(&start),
                display_end: end.as_ref().map(|e| cal.format(e)),
                year_label: cal.year_label(start.day),
                secondary: sec.map(|s| s.format(&start)),
                secondary_end: sec.and_then(|s| end.as_ref().map(|e| s.format(e))),
                start,
                end,
                derived: false,
                plotlines: Vec::new(),
                pov: None,
                cast: Vec::new(),
                location: None,
                notes: None,
                status: None,
                label: None,
                entry: None,
                codex_field: None,
                is_memory: false,
                manuscript: None,
            }
        };

        for (order, id) in manuscript_docs(&self.store).into_iter().enumerate() {
            let node = &self.store.nodes[id];
            if !matches!(node.data, NodeData::Doc(_)) {
                continue;
            }
            let front = node.front();
            let parent = node.parent.clone().unwrap_or_default();
            let next = chapters.len() as u32 + 1;
            let chapter = *chapters.entry(parent.clone()).or_insert(next);
            let scene = {
                let n = in_chapter.entry(parent).or_insert(0);
                *n += 1;
                *n
            };
            let place = ManuscriptPlace {
                order: order as u32 + 1,
                chapter,
                scene,
            };
            let meta = &front.meta;
            let plotlines = list_of(meta, "plotlines");
            let pov = text_of(meta, "pov");
            let (start, derived) = match text_of(meta, "when") {
                Some(t) => match Self::read_when(cal, &t) {
                    Some(at) => (Some(at), false),
                    None => {
                        warnings.push(format!("{}: `when` could not be read", node.path));
                        (None, false)
                    }
                },
                None => (
                    legacy_instant(
                        text_of(meta, "story_sort").as_deref(),
                        text_of(meta, "story_date").as_deref(),
                    ),
                    true,
                ),
            };
            let Some(start) = start else {
                counts.unscheduled += 1;
                unscheduled.push(UnscheduledScene {
                    id: id.to_string(),
                    title: node.title(),
                    status: front.status.clone(),
                    plotlines,
                    pov,
                    synopsis: front.synopsis.clone(),
                    manuscript: Some(place),
                });
                continue;
            };
            let end = text_of(meta, "when_end")
                .and_then(|t| Self::read_when(cal, &t))
                .filter(|e| e.order() >= start.order());
            counts.scenes += 1;
            let mut item = make(
                id.to_string(),
                TimelineSource::Scene,
                node.title(),
                start,
                end,
            );
            item.derived = derived;
            item.plotlines = plotlines;
            let mut people: Vec<String> = pov.iter().cloned().collect();
            people.extend(list_of(meta, "participants"));
            item.cast = cast.resolve_all(&people);
            item.pov = pov;
            item.location = text_of(meta, "location");
            item.notes = front.synopsis.clone();
            item.status = front.status.clone();
            item.label = front.label.clone();
            item.is_memory = matches!(meta.get("is_memory"), Some(JsonValue::Bool(true)));
            item.manuscript = Some(place);
            items.push(item);
        }

        match self.read_timeline_file()? {
            Ok(file) => {
                for ev in file.events {
                    let Some(mut start) = Self::read_when(cal, &ev.when) else {
                        warnings.push(format!(
                            "timeline.yaml: `{}` has no readable date",
                            ev.title
                        ));
                        continue;
                    };
                    start.circa |= ev.circa;
                    let end = ev
                        .when_end
                        .as_deref()
                        .and_then(|t| Self::read_when(cal, t))
                        .filter(|e| e.order() >= start.order());
                    counts.events += 1;
                    let mut item = make(
                        ev.id.clone(),
                        TimelineSource::Event,
                        ev.title.clone(),
                        start,
                        end,
                    );
                    item.plotlines = clean_list(&ev.plotlines);
                    item.cast = cast.resolve_all(&ev.participants);
                    item.location = ev.location.clone();
                    item.notes = ev.notes.clone();
                    item.is_memory = ev.is_memory;
                    items.push(item);
                }
            }
            Err(e) => warnings.push(format!("timeline.yaml could not be read ({e})")),
        }

        let mut lives = Vec::new();
        for e in &self.codex.entries {
            let read = |k: &str| text_of(&e.meta, k).and_then(|t| Self::read_when(cal, &t));
            let born = read("born");
            let died = read("died");
            let date = read("date");
            let date_end =
                read("date_end").filter(|d| date.is_some_and(|s| d.order() >= s.order()));
            if e.kind == CodexKind::Character && (born.is_some() || died.is_some()) {
                lives.push(Lifespan {
                    entry: e.id.clone(),
                    name: e.title.clone(),
                    tint: e.tint,
                    born,
                    died,
                    born_when: born.as_ref().map(canonical),
                    died_when: died.as_ref().map(canonical),
                    born_display: born.as_ref().map(|b| cal.format(b)),
                    died_display: died.as_ref().map(|d| cal.format(d)),
                    born_year: born.as_ref().map(|b| cal.year_label(b.day)),
                    died_year: died.as_ref().map(|d| cal.year_label(d.day)),
                });
            }
            for (field, at, end) in [
                ("born", born, None),
                ("died", died, None),
                ("date", date, date_end),
            ] {
                let Some(at) = at else { continue };
                counts.codex += 1;
                let mut item = make(
                    format!("{}:{field}", e.id),
                    TimelineSource::Codex,
                    e.title.clone(),
                    at,
                    end,
                );
                item.entry = Some(e.id.clone());
                item.codex_field = Some(field.to_string());
                item.label = Some(crate::core::codex::entry_kind_label(e).to_string());
                items.push(item);
            }
        }

        let mut issues = Vec::new();
        let life_of: HashMap<&str, &Lifespan> =
            lives.iter().map(|l| (l.entry.as_str(), l)).collect();
        for item in items
            .iter_mut()
            .filter(|i| i.source != TimelineSource::Codex)
        {
            for c in item.cast.iter_mut() {
                let Some(l) = c.entry.as_deref().and_then(|e| life_of.get(e)) else {
                    continue;
                };
                let life = Life {
                    entry: &l.entry,
                    name: &l.name,
                    born: l.born,
                    died: l.died,
                };
                let (age, issue) =
                    check_cast(cal, &item.start, item.end.as_ref(), item.is_memory, &life);
                c.age = age;
                if let Some((kind, days)) = issue {
                    c.issue = Some(kind);
                    issues.push(ContinuityIssue {
                        item: item.id.clone(),
                        entry: l.entry.clone(),
                        name: l.name.clone(),
                        kind,
                        days,
                    });
                }
            }
        }

        items.sort_by(|a, b| {
            a.start
                .order()
                .cmp(&b.start.order())
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut lo = i64::MAX;
        let mut hi = i64::MIN;
        for i in &items {
            lo = lo.min(i.start.day);
            hi = hi.max(i.end.map_or(i.start.day, |e| e.day));
        }
        for l in &lives {
            for d in [l.born, l.died].into_iter().flatten() {
                lo = lo.min(d.day);
                hi = hi.max(d.day);
            }
        }
        let marks = |c: &Calendar| -> Vec<TimelineMark> {
            if lo > hi {
                return Vec::new();
            }
            c.year_marks(lo, hi, MAX_YEAR_MARKS)
                .into_iter()
                .map(|m| TimelineMark {
                    day: m.day,
                    label: m.label,
                })
                .collect()
        };
        let years = marks(cal);
        let second_years = sec.map(marks).unwrap_or_default();
        let mut month_years: BTreeSet<i64> = BTreeSet::new();
        for i in items
            .iter()
            .filter(|i| i.start.precision >= crate::core::calendar::DatePrecision::Month)
        {
            if let Some(d) = cal.year_start(cal.fields(i.start.day).year) {
                month_years.insert(d);
            }
            if month_years.len() >= MAX_MONTH_YEARS {
                break;
            }
        }
        let months = month_years
            .into_iter()
            .flat_map(|d| cal.month_marks(d))
            .map(|m| TimelineMark {
                day: m.day,
                label: m.label,
            })
            .collect();

        Ok(TimelineSnapshot {
            calendar: cals.primary_config,
            secondary: cals.secondary_config,
            hours_per_day: cal.hours_per_day(),
            avg_year_days: cal.avg_year_days(),
            items,
            unscheduled,
            lives,
            issues,
            counts,
            years,
            second_years,
            months,
            month_names: cal.month_labels(),
            era_names: cal.era_labels(),
            warnings,
        })
    }

    pub(super) fn timeline_parse(&self, text: &str) -> Result<ParsedWhen> {
        let cals = self.calendars();
        let start = self.parse_when(&cals.primary, text)?;
        Ok(Self::parsed(&cals, start))
    }

    pub(super) fn timeline_compose(&self, input: &DateInput) -> Result<ParsedWhen> {
        let cals = self.calendars();
        let start = cals
            .primary
            .compose(input)
            .map_err(|e| Error::Invalid(format!("date: {e}")))?;
        Ok(Self::parsed(&cals, start))
    }

    fn parsed(cals: &Calendars, start: StoryInstant) -> ParsedWhen {
        ParsedWhen {
            when: canonical(&start),
            display: cals.primary.format(&start),
            display_long: cals.primary.format_long(&start),
            secondary: cals.secondary.as_ref().map(|s| s.format(&start)),
            sort_key: sort_key(&start),
            start,
        }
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
