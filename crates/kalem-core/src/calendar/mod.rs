mod custom;
mod gregorian;
mod icu;
mod parse;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use custom::presets;
pub use gregorian::{fixed_from_gregorian, gregorian_from_fixed};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DatePrecision {
    Era,
    Year,
    Month,
    Day,
    Hour,
    Minute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StoryInstant {
    #[ts(type = "number")]
    pub day: i64,
    pub minute: Option<u32>,
    pub precision: DatePrecision,
    pub circa: bool,
}

impl StoryInstant {
    pub fn day(day: i64) -> Self {
        Self {
            day,
            minute: None,
            precision: DatePrecision::Day,
            circa: false,
        }
    }

    pub fn order(&self) -> (i64, u32) {
        (self.day, self.minute.unwrap_or(0))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DateParts {
    pub era: Option<String>,
    #[ts(type = "number")]
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DateInput {
    #[serde(default)]
    pub era: Option<String>,
    #[ts(type = "number")]
    pub year: i64,
    #[serde(default)]
    pub month: Option<u32>,
    #[serde(default)]
    pub day: Option<u32>,
    #[serde(default)]
    pub minute: Option<u32>,
    #[serde(default)]
    pub circa: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum CalendarSystem {
    #[default]
    Gregorian,
    Japanese,
    HijriUmmAlQura,
    HijriTabular,
    Chinese,
    Dangi,
    Hebrew,
    Buddhist,
    Persian,
    Relative,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CalendarConfig {
    #[serde(default)]
    pub system: CalendarSystem,
    #[serde(default)]
    pub anchor: Option<String>,
    #[serde(default)]
    pub custom: Option<CustomCalendar>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CustomCalendar {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_epoch")]
    pub epoch: String,
    pub months: Vec<CustomMonth>,
    #[serde(default)]
    pub eras: Vec<CustomEra>,
    #[serde(default)]
    pub leap: Option<LeapRule>,
    #[serde(default)]
    pub weekdays: Vec<String>,
    #[serde(default = "default_hours")]
    pub hours_per_day: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CustomMonth {
    pub name: String,
    pub days: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CustomEra {
    pub name: String,
    #[serde(default)]
    pub abbr: String,
    #[ts(type = "number")]
    pub start_year: i64,
    #[serde(default)]
    pub negative: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LeapRule {
    pub every_n_years: u32,
    pub month_index: u32,
    pub extra_days: u32,
}

fn default_epoch() -> String {
    "0001-01-01".into()
}

fn default_hours() -> u32 {
    24
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub day: i64,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Id,
}

impl Lang {
    pub fn of(code: &str) -> Self {
        if code.eq_ignore_ascii_case("id") || code.to_ascii_lowercase().starts_with("id-") {
            Lang::Id
        } else {
            Lang::En
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fields {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

#[derive(Debug, Clone)]
pub struct Calendar {
    kind: Kind,
    lang: Lang,
}

#[derive(Debug, Clone)]
enum Kind {
    Gregorian,
    Icu(icu::IcuKind),
    Relative { anchor: i64 },
    Custom(custom::Engine),
}

pub const MAX_ABS_DAY: i64 = 3_650_000_000;

impl Calendar {
    pub fn new(config: &CalendarConfig, lang: Lang) -> Result<Self, String> {
        let kind = match config.system {
            CalendarSystem::Gregorian => Kind::Gregorian,
            CalendarSystem::Relative => {
                let anchor = match config.anchor.as_deref().map(str::trim) {
                    None | Some("") => 1,
                    Some(text) => parse_canonical(text)?.day,
                };
                Kind::Relative { anchor }
            }
            CalendarSystem::Custom => {
                let def = config
                    .custom
                    .as_ref()
                    .ok_or("a custom calendar needs its months")?;
                Kind::Custom(custom::Engine::new(def)?)
            }
            other => Kind::Icu(icu::IcuKind::of(other).ok_or("unknown calendar")?),
        };
        Ok(Self { kind, lang })
    }

    pub fn gregorian(lang: Lang) -> Self {
        Self {
            kind: Kind::Gregorian,
            lang,
        }
    }

    pub fn hours_per_day(&self) -> u32 {
        match &self.kind {
            Kind::Custom(e) => e.hours_per_day,
            _ => 24,
        }
    }

    pub fn avg_year_days(&self) -> f64 {
        match &self.kind {
            Kind::Gregorian | Kind::Relative { .. } => 365.2425,
            Kind::Icu(k) => k.avg_year_days(),
            Kind::Custom(e) => e.avg_year_days(),
        }
    }

    pub fn is_relative(&self) -> bool {
        matches!(self.kind, Kind::Relative { .. })
    }

    pub(crate) fn fields(&self, day: i64) -> Fields {
        match &self.kind {
            Kind::Gregorian | Kind::Relative { .. } => {
                let (y, m, d) = gregorian_from_fixed(day);
                Fields {
                    year: y,
                    month: m,
                    day: d,
                }
            }
            Kind::Icu(k) => k.fields(day),
            Kind::Custom(e) => e.fields(day),
        }
    }

    pub fn age(&self, born: i64, at: i64) -> i64 {
        if let Kind::Relative { .. } = self.kind {
            return ((at - born) as f64 / 365.2425).floor() as i64;
        }
        let b = self.fields(born);
        let a = self.fields(at);
        let mut years = a.year - b.year;
        if (a.month, a.day) < (b.month, b.day) {
            years -= 1;
        }
        years
    }

    pub fn format(&self, at: &StoryInstant) -> String {
        let core = match &self.kind {
            Kind::Relative { anchor } => self.relative_text(*anchor, at),
            _ => {
                let date = self.date_text(at.day, at.precision);
                match (at.precision, at.minute) {
                    (DatePrecision::Hour | DatePrecision::Minute, Some(m)) => {
                        format!("{date}, {}", clock(m))
                    }
                    _ => date,
                }
            }
        };
        if at.circa || at.precision == DatePrecision::Era {
            format!("c. {core}")
        } else {
            core
        }
    }

    pub fn format_short(&self, at: &StoryInstant) -> String {
        if at.precision < DatePrecision::Day || self.is_relative() {
            return self.format(at);
        }
        let date = match &self.kind {
            Kind::Gregorian => gregorian::format_short(at.day, self.lang),
            Kind::Icu(k) => k.format_short(at.day, self.lang),
            Kind::Custom(e) => e.format_short(at.day),
            Kind::Relative { .. } => String::new(),
        };
        let core = match (at.precision, at.minute) {
            (DatePrecision::Hour | DatePrecision::Minute, Some(m)) => {
                format!("{date}, {}", clock(m))
            }
            _ => date,
        };
        if at.circa { format!("c. {core}") } else { core }
    }

    pub fn format_long(&self, at: &StoryInstant) -> String {
        let text = self.format(at);
        if at.precision < DatePrecision::Day {
            return text;
        }
        match self.weekday(at.day) {
            Some(w) => format!("{w}, {text}"),
            None => text,
        }
    }

    pub fn weekday(&self, day: i64) -> Option<String> {
        match &self.kind {
            Kind::Custom(e) => e.weekday(day),
            Kind::Relative { .. } => None,
            _ => {
                let i = (day - 1).rem_euclid(7) as usize;
                Some(gregorian::weekday_name(i, self.lang).to_string())
            }
        }
    }

    fn relative_text(&self, anchor: i64, at: &StoryInstant) -> String {
        let n = at.day - anchor + 1;
        let word = match self.lang {
            Lang::En => "Day",
            Lang::Id => "Hari",
        };
        match (at.precision, at.minute) {
            (DatePrecision::Hour | DatePrecision::Minute, Some(m)) => {
                format!("{word} {n}, {}", clock(m))
            }
            _ => format!("{word} {n}"),
        }
    }

    fn date_text(&self, day: i64, precision: DatePrecision) -> String {
        match &self.kind {
            Kind::Gregorian => gregorian::format(day, precision, self.lang),
            Kind::Icu(k) => k.format(day, precision, self.lang),
            Kind::Custom(e) => e.format(day, precision),
            Kind::Relative { anchor } => self.relative_text(*anchor, &StoryInstant::day(day)),
        }
    }

    pub fn year_label(&self, day: i64) -> String {
        match &self.kind {
            Kind::Relative { anchor } => self.relative_text(*anchor, &StoryInstant::day(day)),
            _ => self.date_text(day, DatePrecision::Year),
        }
    }

    pub fn month_label(&self, day: i64) -> String {
        match &self.kind {
            Kind::Gregorian => gregorian::month_short(day, self.lang),
            Kind::Icu(k) => k.month_short(day, self.lang),
            Kind::Custom(e) => e.month_short(day),
            Kind::Relative { anchor } => self.relative_text(*anchor, &StoryInstant::day(day)),
        }
    }

    pub fn year_start(&self, year: i64) -> Option<i64> {
        match &self.kind {
            Kind::Gregorian | Kind::Relative { .. } => Some(fixed_from_gregorian(year, 1, 1)),
            Kind::Icu(k) => k.year_start(year),
            Kind::Custom(e) => Some(e.year_start(year)),
        }
    }

    pub fn year_marks(&self, lo: i64, hi: i64, max: usize) -> Vec<Mark> {
        if hi < lo {
            return Vec::new();
        }
        if let Kind::Relative { anchor } = self.kind {
            return self.relative_marks(anchor, lo, hi, max);
        }
        let first = self.fields(lo).year;
        let last = self.fields(hi).year + 1;
        let span = (last - first).max(1);
        let stride = nice_stride(span, max as i64);
        let start = first.div_euclid(stride) * stride;
        let mut out = Vec::new();
        let mut y = start;
        while y <= last && out.len() <= max {
            if let Some(day) = self.year_start(y) {
                out.push(Mark {
                    day,
                    label: self.year_label(day),
                });
            }
            y += stride;
        }
        out
    }

    fn relative_marks(&self, anchor: i64, lo: i64, hi: i64, max: usize) -> Vec<Mark> {
        let span = (hi - lo).max(1);
        let stride = nice_stride(span, max as i64);
        let first = (lo - anchor).div_euclid(stride) * stride + anchor;
        let mut out = Vec::new();
        let mut d = first;
        while d <= hi + stride && out.len() <= max {
            out.push(Mark {
                day: d,
                label: self.relative_text(anchor, &StoryInstant::day(d)),
            });
            d += stride;
        }
        out
    }

    pub fn month_marks(&self, year_day: i64) -> Vec<Mark> {
        match &self.kind {
            Kind::Relative { .. } => Vec::new(),
            Kind::Gregorian => {
                let y = gregorian_from_fixed(year_day).0;
                (1..=12)
                    .map(|m| {
                        let day = fixed_from_gregorian(y, m, 1);
                        Mark {
                            day,
                            label: gregorian::month_short(day, self.lang),
                        }
                    })
                    .collect()
            }
            Kind::Icu(k) => k.month_marks(year_day, self.lang),
            Kind::Custom(e) => e.month_marks(year_day),
        }
    }

    pub fn parse(&self, text: &str) -> Result<StoryInstant, String> {
        parse::parse(self, text)
    }

    pub fn parse_lenient(&self, text: &str) -> Result<StoryInstant, String> {
        parse::parse_lenient(self, text)
    }

    pub fn parts(&self, day: i64) -> Option<DateParts> {
        let p = match &self.kind {
            Kind::Relative { .. } => return None,
            Kind::Gregorian => {
                let (year, month, day) = gregorian_from_fixed(day);
                DateParts {
                    era: None,
                    year,
                    month,
                    day,
                }
            }
            Kind::Icu(k) => k.parts(day)?,
            Kind::Custom(e) => e.parts(day),
        };
        let back = self.day_of_parts(p.era.as_deref(), p.year, p.month, p.day);
        (back == Ok(day)).then_some(p)
    }

    pub fn month_labels(&self) -> Vec<String> {
        match &self.kind {
            Kind::Relative { .. } => Vec::new(),
            Kind::Gregorian => (1..=12)
                .map(|m| gregorian::month_long(m, self.lang).to_string())
                .collect(),
            Kind::Icu(k) => k.month_labels(self.lang),
            Kind::Custom(e) => e.month_labels(),
        }
    }

    pub fn era_labels(&self) -> Vec<String> {
        match &self.kind {
            Kind::Gregorian | Kind::Relative { .. } => Vec::new(),
            Kind::Icu(k) => k.era_labels(),
            Kind::Custom(e) => e.era_labels(),
        }
    }

    fn day_of_parts(
        &self,
        era: Option<&str>,
        year: i64,
        month: u32,
        day: u32,
    ) -> Result<i64, String> {
        if self.is_relative() {
            return Err("a relative calendar counts days only".into());
        }
        let eras = self.era_names();
        let era = match era.map(str::trim).filter(|e| !e.is_empty()) {
            None => None,
            Some(name) => Some(
                eras.iter()
                    .find(|(n, _, _)| n.eq_ignore_ascii_case(name))
                    .ok_or_else(|| format!("unknown era: {name}"))?,
            ),
        };
        self.day_from_fields(era, year, month, day)
    }

    pub fn compose(&self, input: &DateInput) -> Result<StoryInstant, String> {
        let precision = match (input.month, input.day, input.minute) {
            (None, _, None) => DatePrecision::Year,
            (Some(_), None, None) => DatePrecision::Month,
            (Some(_), Some(_), None) => DatePrecision::Day,
            (Some(_), Some(_), Some(_)) => DatePrecision::Minute,
            _ => return Err("a time needs a full date".into()),
        };
        if let Some(m) = input.minute
            && m >= self.hours_per_day() * 60
        {
            return Err("that time is past the end of the day".into());
        }
        let day = self.day_of_parts(
            input.era.as_deref(),
            input.year,
            input.month.unwrap_or(1),
            input.day.unwrap_or(1),
        )?;
        if day.unsigned_abs() > MAX_ABS_DAY.unsigned_abs() {
            return Err("that date is too far away".into());
        }
        Ok(StoryInstant {
            day,
            minute: input.minute,
            precision,
            circa: input.circa,
        })
    }

    fn month_names(&self) -> Vec<Vec<String>> {
        match &self.kind {
            Kind::Gregorian | Kind::Relative { .. } => gregorian::month_names(),
            Kind::Icu(k) => k.month_names(),
            Kind::Custom(e) => e.month_names(),
        }
    }

    fn era_names(&self) -> Vec<(String, i64, bool)> {
        match &self.kind {
            Kind::Gregorian | Kind::Relative { .. } => gregorian::era_names(),
            Kind::Icu(k) => k.era_names(),
            Kind::Custom(e) => e.era_names(),
        }
    }

    fn day_from_fields(
        &self,
        era: Option<&(String, i64, bool)>,
        year: i64,
        month: u32,
        day: u32,
    ) -> Result<i64, String> {
        match &self.kind {
            Kind::Gregorian | Kind::Relative { .. } => gregorian::day_of(era, year, month, day),
            Kind::Icu(k) => k.day_of(era, year, month, day),
            Kind::Custom(e) => e.day_of(era, year, month, day),
        }
    }
}

fn nice_stride(span: i64, max: i64) -> i64 {
    let max = max.max(1);
    let mut base = 1i64;
    loop {
        for m in [1, 2, 5] {
            let s = base.saturating_mul(m);
            if span / s <= max {
                return s;
            }
        }
        base = base.saturating_mul(10);
        if base > MAX_ABS_DAY {
            return base;
        }
    }
}

pub fn clock(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

pub fn canonical(at: &StoryInstant) -> String {
    let (y, m, d) = gregorian_from_fixed(at.day);
    let year = if (0..=9999).contains(&y) {
        format!("{y:04}")
    } else if y < 0 {
        format!("-{:04}", -y)
    } else {
        y.to_string()
    };
    let full = format!("{year}-{m:02}-{d:02}");
    let mut out = String::new();
    if at.circa {
        out.push('~');
    }
    match at.precision {
        DatePrecision::Era if (m, d) == (1, 1) => {
            out.push_str("era:");
            out.push_str(&year);
        }
        DatePrecision::Era => out.push_str(&format!("{full}/era")),
        DatePrecision::Year if (m, d) == (1, 1) => out.push_str(&year),
        DatePrecision::Year => out.push_str(&format!("{full}/year")),
        DatePrecision::Month if d == 1 => out.push_str(&format!("{year}-{m:02}")),
        DatePrecision::Month => out.push_str(&format!("{full}/month")),
        DatePrecision::Day => out.push_str(&full),
        DatePrecision::Hour => {
            let h = at.minute.unwrap_or(0) / 60;
            out.push_str(&format!("{full}T{h:02}"));
        }
        DatePrecision::Minute => {
            let min = at.minute.unwrap_or(0);
            out.push_str(&format!("{full}T{}", clock(min)));
        }
    }
    out
}

pub fn sort_key(at: &StoryInstant) -> String {
    let (y, _, _) = gregorian_from_fixed(at.day);
    if y < 1 {
        let shifted = at.day + 1_000_000_000_000;
        return match at.minute {
            Some(minute) => format!("0000.{shifted:013}.{minute:04}"),
            None => format!("0000.{shifted:013}"),
        };
    }
    let plain = StoryInstant {
        circa: false,
        precision: if at.precision == DatePrecision::Era {
            DatePrecision::Year
        } else {
            at.precision
        },
        ..*at
    };
    canonical(&plain)
}

pub fn parse_sort_key(key: &str) -> Option<StoryInstant> {
    let key = key.trim();
    let Some(rest) = key.strip_prefix("0000.") else {
        return parse_canonical(key).ok();
    };
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let (offset, minute) = match rest.split_once('.') {
        Some((o, m)) => (o, Some(m)),
        None => (rest, None),
    };
    if !digits(offset) || minute.is_some_and(|m| !digits(m)) {
        return None;
    }
    let day = offset.parse::<i64>().ok()?.checked_sub(1_000_000_000_000)?;
    if gregorian_from_fixed(day).0 >= 1 {
        return None;
    }
    match minute {
        None => Some(StoryInstant::day(day)),
        Some(m) => Some(StoryInstant {
            day,
            minute: Some(m.parse::<u32>().ok()?),
            precision: DatePrecision::Minute,
            circa: false,
        }),
    }
}

pub fn parse_canonical(text: &str) -> Result<StoryInstant, String> {
    let bad = || format!("not a canonical date: {text}");
    let mut s = text.trim();
    let mut circa = false;
    if let Some(rest) = s.strip_prefix('~') {
        circa = true;
        s = rest.trim_start();
    }
    let mut era = false;
    if let Some(rest) = s.strip_prefix("era:") {
        era = true;
        s = rest.trim_start();
    }
    let mut coarse = None;
    if let Some((head, tail)) = s.rsplit_once('/') {
        let p = match tail.trim() {
            "era" => DatePrecision::Era,
            "year" => DatePrecision::Year,
            "month" => DatePrecision::Month,
            _ => return Err(bad()),
        };
        if era {
            return Err(bad());
        }
        coarse = Some(p);
        s = head.trim_end();
    }
    let (date, time) = match s.split_once('T') {
        Some((d, t)) => (d, Some(t)),
        None => (s, None),
    };
    let (neg, digits) = match date.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, date.strip_prefix('+').unwrap_or(date)),
    };
    let mut parts = digits.split('-');
    let ys = parts.next().ok_or_else(bad)?;
    if ys.len() < 4 || !ys.bytes().all(|b| b.is_ascii_digit()) || ys.len() > 10 {
        return Err(bad());
    }
    let mut year: i64 = ys.parse().map_err(|_| bad())?;
    if neg {
        year = -year;
    }
    let num = |p: Option<&str>, lo: u32, hi: u32| -> Result<Option<u32>, String> {
        match p {
            None => Ok(None),
            Some(t) if t.len() == 2 && t.bytes().all(|b| b.is_ascii_digit()) => {
                let v: u32 = t.parse().map_err(|_| bad())?;
                if (lo..=hi).contains(&v) {
                    Ok(Some(v))
                } else {
                    Err(bad())
                }
            }
            Some(_) => Err(bad()),
        }
    };
    let month = num(parts.next(), 1, 12)?;
    let day = num(parts.next(), 1, 31)?;
    if parts.next().is_some() {
        return Err(bad());
    }
    if era && (month.is_some() || time.is_some()) {
        return Err(bad());
    }
    if coarse.is_some() && (day.is_none() || time.is_some()) {
        return Err(bad());
    }
    if let (Some(m), Some(d)) = (month, day)
        && d > gregorian::days_in_month(year, m)
    {
        return Err(bad());
    }
    let (minute, precision) = match time {
        None => (
            None,
            match (coarse, era, month, day) {
                (Some(p), _, _, _) => p,
                (None, true, _, _) => DatePrecision::Era,
                (None, _, None, _) => DatePrecision::Year,
                (None, _, Some(_), None) => DatePrecision::Month,
                _ => DatePrecision::Day,
            },
        ),
        Some(t) => {
            if day.is_none() {
                return Err(bad());
            }
            let (h, m) = match t.split_once(':') {
                Some((h, m)) => (h, Some(m)),
                None => (t, None),
            };
            let hour = num(Some(h), 0, 99)?.ok_or_else(bad)?;
            let min = num(m, 0, 59)?;
            match min {
                Some(mm) => (Some(hour * 60 + mm), DatePrecision::Minute),
                None => (Some(hour * 60), DatePrecision::Hour),
            }
        }
    };
    let day_num = fixed_from_gregorian(year, month.unwrap_or(1), day.unwrap_or(1));
    if day_num.unsigned_abs() > MAX_ABS_DAY.unsigned_abs() {
        return Err(bad());
    }
    Ok(StoryInstant {
        day: day_num,
        minute,
        precision,
        circa,
    })
}

pub fn legacy_instant(story_sort: Option<&str>, story_date: Option<&str>) -> Option<StoryInstant> {
    if let Some(key) = story_sort.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(at) = parse_sort_key(key) {
            return Some(at);
        }
        let head: String = key
            .chars()
            .take_while(|c| c.is_ascii_digit() || matches!(c, '-' | 'T' | ':'))
            .collect();
        if let Ok(at) = parse_canonical(head.trim_end_matches(['-', 'T', ':'])) {
            return Some(at);
        }
    }
    let text = story_date.map(str::trim).filter(|s| !s.is_empty())?;
    parse_canonical(text)
        .ok()
        .or_else(|| Calendar::gregorian(Lang::En).parse_lenient(text).ok())
}
