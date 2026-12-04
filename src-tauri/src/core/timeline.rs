use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value as JsonValue;
use ts_rs::TS;

use crate::core::calendar::{
    Calendar, CalendarConfig, DateParts, DatePrecision, StoryInstant, fixed_from_gregorian,
    gregorian_from_fixed,
};
use crate::core::model::Ink;

pub const TIMELINE_FILE: &str = "timeline.yaml";

fn nullable<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TimelineSource {
    Scene,
    Event,
    Codex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ContinuityKind {
    AfterDeath,
    BeforeBirth,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TimelineCast {
    pub entry: Option<String>,
    pub name: String,
    #[ts(type = "number | null")]
    pub age: Option<i64>,
    pub issue: Option<ContinuityKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ManuscriptPlace {
    pub order: u32,
    pub chapter: u32,
    pub scene: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TimelineItem {
    pub id: String,
    pub source: TimelineSource,
    pub title: String,
    pub when: String,
    pub when_end: Option<String>,
    pub start: StoryInstant,
    pub end: Option<StoryInstant>,
    pub parts: Option<DateParts>,
    pub end_parts: Option<DateParts>,
    pub display: String,
    pub display_short: String,
    pub display_long: String,
    pub display_end: Option<String>,
    pub year_label: String,
    pub secondary: Option<String>,
    pub secondary_end: Option<String>,
    pub derived: bool,
    pub plotlines: Vec<String>,
    pub pov: Option<String>,
    pub cast: Vec<TimelineCast>,
    pub location: Option<String>,
    pub notes: Option<String>,
    pub status: Option<String>,
    pub label: Option<String>,
    pub entry: Option<String>,
    pub codex_field: Option<String>,
    pub is_memory: bool,
    pub manuscript: Option<ManuscriptPlace>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UnscheduledScene {
    pub id: String,
    pub title: String,
    pub status: Option<String>,
    pub plotlines: Vec<String>,
    pub pov: Option<String>,
    pub synopsis: Option<String>,
    pub manuscript: Option<ManuscriptPlace>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Lifespan {
    pub entry: String,
    pub name: String,
    pub tint: Option<Ink>,
    pub born: Option<StoryInstant>,
    pub died: Option<StoryInstant>,
    pub born_when: Option<String>,
    pub died_when: Option<String>,
    pub born_display: Option<String>,
    pub died_display: Option<String>,
    pub born_year: Option<String>,
    pub died_year: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ContinuityIssue {
    pub item: String,
    pub entry: String,
    pub name: String,
    pub kind: ContinuityKind,
    #[ts(type = "number")]
    pub days: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TimelineCounts {
    pub scenes: u32,
    pub events: u32,
    pub codex: u32,
    pub unscheduled: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TimelineMark {
    #[ts(type = "number")]
    pub day: i64,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TimelineSnapshot {
    pub calendar: CalendarConfig,
    pub secondary: Option<CalendarConfig>,
    pub hours_per_day: u32,
    pub avg_year_days: f64,
    pub items: Vec<TimelineItem>,
    pub unscheduled: Vec<UnscheduledScene>,
    pub lives: Vec<Lifespan>,
    pub issues: Vec<ContinuityIssue>,
    pub counts: TimelineCounts,
    pub years: Vec<TimelineMark>,
    pub second_years: Vec<TimelineMark>,
    pub months: Vec<TimelineMark>,
    pub month_names: Vec<String>,
    pub era_names: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TimelineEvent {
    #[serde(default)]
    pub id: String,
    pub title: String,
    pub when: String,
    #[serde(default)]
    pub when_end: Option<String>,
    #[serde(default)]
    pub circa: bool,
    #[serde(default)]
    pub plotlines: Vec<String>,
    #[serde(default)]
    pub participants: Vec<String>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub is_memory: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct TimelineEventPatch {
    #[serde(default)]
    #[ts(optional)]
    pub title: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub when: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub when_end: Option<Option<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub circa: Option<bool>,
    #[serde(default)]
    #[ts(optional)]
    pub plotlines: Option<Vec<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub participants: Option<Vec<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub location: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub notes: Option<Option<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub is_memory: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct TimelineScenePatch {
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub when: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub when_end: Option<Option<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub is_memory: Option<bool>,
    #[serde(default)]
    #[ts(optional)]
    pub participants: Option<Vec<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub plotlines: Option<Vec<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub location: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub synopsis: Option<Option<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct TimelineCodexPatch {
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub born: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub died: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub date: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub date_end: Option<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ParsedWhen {
    pub when: String,
    pub start: StoryInstant,
    pub display: String,
    pub display_long: String,
    pub secondary: Option<String>,
    pub sort_key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TimelineFile {
    #[serde(default)]
    pub events: Vec<StoredEvent>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredEvent {
    pub id: String,
    pub title: String,
    pub when: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_end: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub circa: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plotlines: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_memory: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn gregorian_period_end(at: &StoryInstant) -> i64 {
    let (y, m, _) = gregorian_from_fixed(at.day);
    match at.precision {
        DatePrecision::Era | DatePrecision::Year => fixed_from_gregorian(y + 1, 1, 1) - 1,
        DatePrecision::Month if m == 12 => fixed_from_gregorian(y + 1, 1, 1) - 1,
        DatePrecision::Month => fixed_from_gregorian(y, m + 1, 1) - 1,
        _ => at.day,
    }
}

pub fn period_end(cal: &Calendar, at: &StoryInstant) -> i64 {
    if cal.is_relative() {
        return gregorian_period_end(at);
    }
    let next_year = || cal.year_start(cal.fields(at.day).year + 1);
    let next = match at.precision {
        DatePrecision::Era | DatePrecision::Year => next_year(),
        DatePrecision::Month => cal
            .month_marks(at.day)
            .into_iter()
            .map(|m| m.day)
            .find(|d| *d > at.day)
            .or_else(next_year),
        _ => return at.day,
    };
    next.map(|d| d - 1)
        .filter(|d| *d >= at.day)
        .unwrap_or_else(|| gregorian_period_end(at))
}

pub struct Life<'a> {
    pub entry: &'a str,
    pub name: &'a str,
    pub born: Option<StoryInstant>,
    pub died: Option<StoryInstant>,
}

pub fn check_cast(
    cal: &Calendar,
    start: &StoryInstant,
    end: Option<&StoryInstant>,
    is_memory: bool,
    life: &Life<'_>,
) -> (Option<i64>, Option<(ContinuityKind, i64)>) {
    let first = start.day;
    let last = end.map_or_else(|| period_end(cal, start), |e| period_end(cal, e));
    let age = life.born.map(|b| cal.age(b.day, first)).filter(|a| *a >= 0);
    if is_memory || start.circa {
        return (age, None);
    }
    if let Some(d) = life.died
        && !d.circa
        && first > period_end(cal, &d)
    {
        return (
            age,
            Some((ContinuityKind::AfterDeath, first - period_end(cal, &d))),
        );
    }
    if let Some(b) = life.born
        && !b.circa
        && last < b.day
    {
        return (None, Some((ContinuityKind::BeforeBirth, b.day - last)));
    }
    (age, None)
}

pub fn roman(n: u32) -> String {
    const TABLE: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut n = n;
    let mut out = String::new();
    for (v, s) in TABLE {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::calendar::{Lang, parse_canonical};

    fn at(t: &str) -> StoryInstant {
        parse_canonical(t).unwrap()
    }

    #[test]
    fn continuity_flags_after_death_and_before_birth_but_not_memories() {
        let cal = Calendar::gregorian(Lang::En);
        let kai = Life {
            entry: "kai",
            name: "Kai",
            born: Some(at("1970-05-01")),
            died: Some(at("1998-07-10")),
        };
        let (age, issue) = check_cast(&cal, &at("1998-07-14T22:00"), None, false, &kai);
        assert_eq!(age, Some(28));
        assert_eq!(issue, Some((ContinuityKind::AfterDeath, 4)));
        let (_, issue) = check_cast(&cal, &at("1998-07-14T22:00"), None, true, &kai);
        assert_eq!(issue, None);
        let (age, issue) = check_cast(&cal, &at("1965"), None, false, &kai);
        assert_eq!(age, None);
        assert_eq!(issue.map(|i| i.0), Some(ContinuityKind::BeforeBirth));
        let (age, issue) = check_cast(&cal, &at("1970"), None, false, &kai);
        assert_eq!((age, issue), (None, None));
        let (age, issue) = check_cast(&cal, &at("1998-07-10T23:00"), None, false, &kai);
        assert_eq!((age, issue), (Some(28), None));
        let year_died = Life {
            died: Some(at("1998")),
            ..kai
        };
        assert_eq!(
            check_cast(&cal, &at("1998-12-31"), None, false, &year_died).1,
            None
        );
        let circa = Life {
            died: Some(at("~1998-07-10")),
            ..kai
        };
        assert_eq!(check_cast(&cal, &at("1999"), None, false, &circa).1, None);
        assert_eq!(check_cast(&cal, &at("~1999"), None, false, &kai).1, None);
    }

    #[test]
    fn roman_numerals() {
        assert_eq!(roman(1), "I");
        assert_eq!(roman(4), "IV");
        assert_eq!(roman(14), "XIV");
        assert_eq!(roman(1989), "MCMLXXXIX");
    }

    #[test]
    fn period_end_covers_coarse_precision() {
        let cal = Calendar::gregorian(Lang::En);
        assert_eq!(period_end(&cal, &at("1998")), at("1998-12-31").day);
        assert_eq!(period_end(&cal, &at("1998-02")), at("1998-02-28").day);
        assert_eq!(period_end(&cal, &at("1998-12")), at("1998-12-31").day);
        assert_eq!(
            period_end(&cal, &at("1998-07-14T10:00")),
            at("1998-07-14").day
        );
    }

    #[test]
    fn period_end_follows_a_custom_calendar() {
        let config = crate::core::calendar::CalendarConfig {
            system: crate::core::calendar::CalendarSystem::Custom,
            anchor: None,
            custom: Some(crate::core::calendar::presets().remove(0)),
        };
        let cal = Calendar::new(&config, Lang::En).unwrap();
        let year_two = cal.year_start(2).unwrap();
        assert_eq!(year_two, at("0001-12-27").day);
        let year = StoryInstant {
            precision: DatePrecision::Year,
            ..StoryInstant::day(year_two)
        };
        assert_eq!(period_end(&cal, &year), year_two + 359);
        let month = StoryInstant {
            precision: DatePrecision::Month,
            ..StoryInstant::day(year_two + 30)
        };
        assert_eq!(period_end(&cal, &month), year_two + 59);
        let kai = Life {
            entry: "kai",
            name: "Kai",
            born: Some(StoryInstant::day(year_two + 10)),
            died: None,
        };
        assert_eq!(check_cast(&cal, &year, None, false, &kai).1, None);
        let year_one = StoryInstant {
            precision: DatePrecision::Year,
            ..StoryInstant::day(cal.year_start(1).unwrap())
        };
        assert_eq!(
            check_cast(&cal, &year_one, None, false, &kai)
                .1
                .map(|i| i.0),
            Some(ContinuityKind::BeforeBirth)
        );
    }
}
