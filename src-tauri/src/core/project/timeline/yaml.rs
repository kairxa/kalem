use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value as JsonValue;

use super::super::format::{
    ProjectFile, from_yaml, scalar_text, to_yaml, top_level_line, trailing_comment,
};
use super::super::plot::{indent_of, is_note};
use super::super::yamlmerge::{
    Nested, bare, indented, line_ending, merge_item, merge_map, outdented, seq_spans,
};
use crate::core::calendar::{
    Calendar, CalendarConfig, CalendarSystem, DatePrecision, StoryInstant,
};
use crate::core::timeline::{StoredEvent, TimelineCast};
use crate::core::{Error, Result};

pub(super) const CALENDAR_KEY: &str = "calendar";

pub(super) fn shift_end(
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

pub(super) const SECONDARY_KEY: &str = "secondary_calendar";
pub(super) const CALENDAR_AFTER: &[&str] = &[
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
pub(super) const SECONDARY_AFTER: &[&str] = &[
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
pub(super) const MAX_YEAR_MARKS: usize = 80;
pub(super) const MAX_MONTH_YEARS: usize = 40;
pub(super) const MAX_EVENTS: usize = 5000;
const MAX_TEXT: usize = 4000;
pub(super) const TRASH_DEPTH: usize = 30;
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
pub(super) const END_BEFORE: &str = "the end comes before the start";

pub(super) enum EventEdit<'a> {
    Add(&'a StoredEvent),
    Remove(&'a str),
    Replace(&'a StoredEvent),
    Insert(usize, &'a str),
}

pub(super) fn patch_events(raw: &[u8], edit: &EventEdit) -> Option<(Vec<u8>, Option<String>)> {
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

pub(super) fn splice_events(raw: &[u8], events: &[StoredEvent]) -> Option<Vec<u8>> {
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

pub(super) struct Calendars {
    pub(super) primary_config: CalendarConfig,
    pub(super) secondary_config: Option<CalendarConfig>,
    pub(super) primary: Calendar,
    pub(super) secondary: Option<Calendar>,
    pub(super) warnings: Vec<String>,
}

pub(super) fn read_calendar(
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

pub(super) fn text_of(meta: &BTreeMap<String, JsonValue>, key: &str) -> Option<String> {
    meta.get(key)
        .and_then(scalar_text)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(super) fn list_of(meta: &BTreeMap<String, JsonValue>, key: &str) -> Vec<String> {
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

pub(super) fn clean_list(list: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    list.iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && seen.insert(s.clone()))
        .collect()
}

pub(super) fn clean_text(v: Option<&str>) -> Result<Option<String>> {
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

pub(super) fn calendar_yaml(c: &CalendarConfig) -> String {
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

pub(super) fn calendar_block(
    key: &str,
    block: &[&str],
    comment: &str,
    body: &str,
    nl: &str,
) -> Vec<String> {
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

pub(super) struct Cast {
    pub(super) by_name: HashMap<String, String>,
    pub(super) names: HashMap<String, String>,
}

impl Cast {
    pub(super) fn resolve_all(&self, raw: &[String]) -> Vec<TimelineCast> {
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
