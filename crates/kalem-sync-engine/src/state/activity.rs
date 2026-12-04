use std::collections::BTreeMap;

use serde::de::{Deserializer as _, IgnoredAny, MapAccess, Visitor};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

use crate::model::{Key, Stamp, WallMillis};
use crate::strict;

#[cfg(test)]
const DAY_MS: u64 = 86_400_000;
pub const ACTIVITY_DAYS: u64 = 7;
pub const ACTIVITY_K: usize = 9;
const DAY_ROWS: usize = ACTIVITY_K + 1;
const FORMAT: u64 = 1;
pub const PATH_HINT_BYTES: usize = 96;
pub const TITLE_BYTES: usize = 128;
const SAVED_BYTES: usize = 256 * 1024;
const READ_DAYS: usize = 16;
const READ_ROWS: usize = 64;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ActivityRow {
    pub key: Key,
    pub path: String,
    pub shortened: bool,
    pub count: u32,
}

#[derive(Clone, Default)]
#[cfg_attr(test, derive(Debug))]
pub struct VaultActivity {
    title: Option<String>,
    days: BTreeMap<u64, Vec<ActivityRow>>,
    newer: Option<String>,
    enrolled_above: Option<u64>,
}

impl PartialEq for VaultActivity {
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title && self.days == other.days && self.newer == other.newer
    }
}

impl Eq for VaultActivity {}

#[must_use]
pub fn activity_day(wall: WallMillis) -> u64 {
    wall.utc_day()
}

impl VaultActivity {
    #[must_use]
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn note_title(&mut self, title: &str) {
        let title = title.trim();
        self.title = (!title.is_empty()).then(|| head(title, TITLE_BYTES).to_owned());
    }

    pub fn days(&self) -> impl Iterator<Item = (u64, &[ActivityRow])> {
        self.days.iter().map(|(day, rows)| (*day, rows.as_slice()))
    }

    pub(crate) fn note_enrollment(&mut self, floor: u64) {
        self.enrolled_above = Some(floor);
    }

    pub(crate) fn issued_here(&self, stamp: &Stamp) -> bool {
        self.enrolled_above
            .is_none_or(|floor| stamp.counter > floor)
    }

    pub(crate) fn note_transfer(&mut self, wall: WallMillis, key: &Key, path: &str) {
        if self.newer.is_some() {
            return;
        }
        let today = activity_day(wall);
        let first = today.saturating_sub(ACTIVITY_DAYS - 1);
        self.days.retain(|day, _| (first..=today).contains(day));
        let rows = self.days.entry(today).or_default();
        let (path, shortened) = path_hint(path);
        if let Some(row) = rows.iter_mut().find(|row| &row.key == key) {
            row.count = row.count.saturating_add(1);
            row.path = path;
            row.shortened = shortened;
            return;
        }
        if rows.len() >= DAY_ROWS {
            for row in rows.iter_mut() {
                row.count -= 1;
            }
            rows.retain(|row| row.count > 0);
        }
        if rows.len() < DAY_ROWS {
            rows.push(ActivityRow {
                key: key.clone(),
                path,
                shortened,
                count: 1,
            });
        }
    }

    #[must_use]
    pub fn parse(saved: &str) -> Self {
        if saved.len() > SAVED_BYTES {
            return Self::default();
        }
        let Some(fields) = strict::object_raw(saved) else {
            return Self::default();
        };
        match strict::raw(&fields, "v") {
            None => return Self::default(),
            Some(v) if strict::integer_raw(v) == Some(FORMAT) => {}
            Some(_) => {
                return Self {
                    newer: Some(saved.to_owned()),
                    ..Self::default()
                };
            }
        }
        let mut activity = Self::default();
        if let Some(title) = strict::string(&fields, "title") {
            activity.note_title(&title);
        }
        let Some(days) = strict::raw(&fields, "days").and_then(strict::object_raw) else {
            return activity;
        };
        for (day, saved_rows) in days.iter().take(READ_DAYS) {
            let (Ok(day), Some(saved_rows)) =
                (day.parse::<u64>(), strict::array_raw(saved_rows.get()))
            else {
                continue;
            };
            let mut rows: Vec<ActivityRow> = Vec::new();
            for row in saved_rows
                .iter()
                .take(READ_ROWS)
                .filter_map(|row| read_row(row.get()))
            {
                if rows.len() < DAY_ROWS && rows.iter().all(|kept| kept.key != row.key) {
                    rows.push(row);
                }
            }
            if !rows.is_empty() {
                activity.days.insert(day, rows);
            }
        }
        activity
    }

    #[must_use]
    pub fn from_state_file(bytes: &[u8]) -> Self {
        struct Field;
        impl<'de> Visitor<'de> for Field {
            type Value = Option<&'de RawValue>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a state object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut found = None;
                while let Some(name) = map.next_key::<String>()? {
                    if name != "activity" {
                        map.next_value::<IgnoredAny>()?;
                    } else if found.replace(map.next_value::<&'de RawValue>()?).is_some() {
                        return Err(serde::de::Error::custom("a second activity"));
                    }
                }
                Ok(found)
            }
        }
        let mut reader = serde_json::Deserializer::from_slice(bytes);
        reader
            .deserialize_map(Field)
            .ok()
            .flatten()
            .map_or_else(Self::default, |raw| Self::parse(raw.get()))
    }

    pub(crate) fn newer_text(&self) -> Option<&str> {
        self.newer.as_deref()
    }

    pub(crate) fn to_value(&self) -> Option<Value> {
        if self.newer.is_some() || self.days.is_empty() {
            return None;
        }
        let days: Map<String, Value> = self
            .days
            .iter()
            .map(|(day, rows)| {
                let rows = rows
                    .iter()
                    .map(|row| {
                        if row.shortened {
                            serde_json::json!([row.key.as_str(), row.path, row.count, 1])
                        } else {
                            serde_json::json!([row.key.as_str(), row.path, row.count])
                        }
                    })
                    .collect();
                (day.to_string(), Value::Array(rows))
            })
            .collect();
        let mut block = Map::new();
        block.insert("v".to_owned(), Value::from(FORMAT));
        if let Some(title) = &self.title {
            block.insert("title".to_owned(), Value::from(title.as_str()));
        }
        block.insert("days".to_owned(), Value::Object(days));
        Some(Value::Object(block))
    }
}

fn read_row(row: &str) -> Option<ActivityRow> {
    let items = strict::array_raw(row)?;
    let (key, path, count, mark) = match items.as_slice() {
        [key, path, count] => (key, path, count, None),
        [key, path, count, mark] => (key, path, count, Some(mark)),
        _ => return None,
    };
    let key = Key::parse(&strict::string_raw(key.get())?).filter(Key::is_file)?;
    let path = strict::string_raw(path.get()).filter(|path| !path.is_empty())?;
    let count = u32::try_from(strict::integer_raw(count.get())?)
        .ok()
        .filter(|count| *count > 0)?;
    let marked = match mark {
        None => false,
        Some(mark) if strict::integer_raw(mark.get()) == Some(1) => true,
        Some(_) => return None,
    };
    let (path, cut) = path_hint(&path);
    Some(ActivityRow {
        key,
        path,
        shortened: marked || cut,
        count,
    })
}

fn head(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn path_hint(path: &str) -> (String, bool) {
    if path.len() <= PATH_HINT_BYTES {
        return (path.to_owned(), false);
    }
    let mut start = path.len() - PATH_HINT_BYTES;
    while !path.is_char_boundary(start) {
        start += 1;
    }
    let tail = &path[start..];
    let tail = match tail.find('/') {
        Some(cut) if cut + 1 < tail.len() => &tail[cut + 1..],
        _ => tail,
    };
    (tail.to_owned(), true)
}

#[cfg(test)]
#[path = "activity_tests.rs"]
mod tests;
