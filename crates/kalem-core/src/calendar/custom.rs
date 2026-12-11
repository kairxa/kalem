use super::{
    CustomCalendar, CustomEra, CustomMonth, DateParts, DatePrecision, Fields, LeapRule, Mark,
};

pub const MAX_MONTHS: usize = 40;
pub const MAX_MONTH_DAYS: u32 = 400;
pub const MAX_HOURS: u32 = 99;
const MAX_YEAR: u64 = super::MAX_ABS_DAY.unsigned_abs();

#[derive(Debug, Clone)]
pub struct Engine {
    epoch: i64,
    months: Vec<(String, u32)>,
    base: i64,
    leap: Option<(i64, usize, i64)>,
    eras: Vec<CustomEra>,
    weekdays: Vec<String>,
    pub hours_per_day: u32,
}

impl Engine {
    pub fn new(def: &CustomCalendar) -> Result<Self, String> {
        if def.months.is_empty() || def.months.len() > MAX_MONTHS {
            return Err(format!("a custom calendar needs 1 to {MAX_MONTHS} months"));
        }
        let mut months = Vec::with_capacity(def.months.len());
        for m in &def.months {
            let name = m.name.trim();
            if name.is_empty() {
                return Err("a month needs a name".into());
            }
            if m.days == 0 || m.days > MAX_MONTH_DAYS {
                return Err(format!("a month has 1 to {MAX_MONTH_DAYS} days"));
            }
            months.push((name.to_string(), m.days));
        }
        let base: i64 = months.iter().map(|(_, d)| i64::from(*d)).sum();
        let leap = match &def.leap {
            None => None,
            Some(LeapRule {
                every_n_years,
                month_index,
                extra_days,
            }) => {
                if *every_n_years == 0 || *every_n_years > 10_000 {
                    return Err("a leap rule repeats every 1 to 10,000 years".into());
                }
                if *month_index as usize >= months.len() {
                    return Err("the leap month is not in the calendar".into());
                }
                if *extra_days == 0 || *extra_days > MAX_MONTH_DAYS {
                    return Err(format!("a leap adds 1 to {MAX_MONTH_DAYS} days"));
                }
                Some((
                    i64::from(*every_n_years),
                    *month_index as usize,
                    i64::from(*extra_days),
                ))
            }
        };
        if def.hours_per_day == 0 || def.hours_per_day > MAX_HOURS {
            return Err(format!("a day has 1 to {MAX_HOURS} hours"));
        }
        let epoch = super::parse_canonical(&def.epoch)?.day;
        let mut eras: Vec<CustomEra> = def
            .eras
            .iter()
            .filter(|e| !e.name.trim().is_empty())
            .cloned()
            .collect();
        if eras.iter().any(|e| e.start_year.unsigned_abs() > MAX_YEAR) {
            return Err("an era starts too far away".into());
        }
        eras.sort_by_key(|e| e.start_year);
        Ok(Self {
            epoch,
            months,
            base,
            leap,
            eras,
            weekdays: def
                .weekdays
                .iter()
                .map(|w| w.trim().to_string())
                .filter(|w| !w.is_empty())
                .collect(),
            hours_per_day: def.hours_per_day,
        })
    }

    pub fn avg_year_days(&self) -> f64 {
        match self.leap {
            Some((n, _, extra)) => self.base as f64 + extra as f64 / n as f64,
            None => self.base as f64,
        }
    }

    fn is_leap(&self, year: i64) -> bool {
        self.leap.is_some_and(|(n, _, _)| year.rem_euclid(n) == 0)
    }

    pub fn year_start(&self, year: i64) -> i64 {
        let k = year - 1;
        let leaps = self.leap.map_or(0, |(n, _, extra)| k.div_euclid(n) * extra);
        self.epoch + k * self.base + leaps
    }

    fn month_lengths(&self, year: i64) -> Vec<i64> {
        let mut out: Vec<i64> = self.months.iter().map(|(_, d)| i64::from(*d)).collect();
        if let Some((_, i, extra)) = self.leap
            && self.is_leap(year)
        {
            out[i] += extra;
        }
        out
    }

    fn year_of(&self, day: i64) -> i64 {
        let offset = (day - self.epoch) as f64;
        let mut y = 1 + (offset / self.avg_year_days()).floor() as i64;
        while self.year_start(y) > day {
            y -= 1;
        }
        while self.year_start(y + 1) <= day {
            y += 1;
        }
        y
    }

    pub fn fields(&self, day: i64) -> Fields {
        let year = self.year_of(day);
        let mut rest = day - self.year_start(year);
        let mut month = 1;
        for len in self.month_lengths(year) {
            if rest < len {
                break;
            }
            rest -= len;
            month += 1;
        }
        Fields {
            year,
            month: month.min(self.months.len() as u32),
            day: (rest + 1) as u32,
        }
    }

    pub fn parts(&self, day: i64) -> DateParts {
        let f = self.fields(day);
        let (era, year) = match self.era_of(f.year) {
            Some((e, n)) => (Some(e.name.trim().to_string()), n),
            None => (None, f.year),
        };
        DateParts {
            era,
            year,
            month: f.month,
            day: f.day,
        }
    }

    pub fn month_labels(&self) -> Vec<String> {
        self.months.iter().map(|(n, _)| n.clone()).collect()
    }

    pub fn era_labels(&self) -> Vec<String> {
        self.eras
            .iter()
            .map(|e| e.name.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect()
    }

    fn era_of(&self, year: i64) -> Option<(&CustomEra, i64)> {
        let positive = self
            .eras
            .iter()
            .filter(|e| !e.negative && e.start_year <= year)
            .max_by_key(|e| e.start_year);
        if let Some(e) = positive {
            return Some((e, year - e.start_year + 1));
        }
        self.eras
            .iter()
            .filter(|e| e.negative && e.start_year >= year)
            .min_by_key(|e| e.start_year)
            .map(|e| (e, e.start_year - year + 1))
    }

    fn year_text(&self, year: i64) -> String {
        match self.era_of(year) {
            Some((e, n)) => {
                let tag = if e.abbr.trim().is_empty() {
                    e.name.trim()
                } else {
                    e.abbr.trim()
                };
                format!("{n} {tag}")
            }
            None => year.to_string(),
        }
    }

    pub fn format(&self, day: i64, precision: DatePrecision) -> String {
        let f = self.fields(day);
        let year = self.year_text(f.year);
        let month = &self.months[(f.month - 1) as usize].0;
        match precision {
            DatePrecision::Era | DatePrecision::Year => year,
            DatePrecision::Month => format!("{month} {year}"),
            _ => format!("{} {month} {year}", f.day),
        }
    }

    pub fn format_short(&self, day: i64) -> String {
        let f = self.fields(day);
        format!("{} {}", f.day, self.months[(f.month - 1) as usize].0)
    }

    pub fn month_short(&self, day: i64) -> String {
        self.months[(self.fields(day).month - 1) as usize].0.clone()
    }

    pub fn weekday(&self, day: i64) -> Option<String> {
        if self.weekdays.is_empty() {
            return None;
        }
        let i = (day - self.epoch).rem_euclid(self.weekdays.len() as i64) as usize;
        Some(self.weekdays[i].clone())
    }

    pub fn month_marks(&self, year_day: i64) -> Vec<Mark> {
        let year = self.year_of(year_day);
        let mut day = self.year_start(year);
        self.month_lengths(year)
            .into_iter()
            .zip(&self.months)
            .map(|(len, (name, _))| {
                let mark = Mark {
                    day,
                    label: name.clone(),
                };
                day += len;
                mark
            })
            .collect()
    }

    pub fn month_names(&self) -> Vec<Vec<String>> {
        self.months.iter().map(|(n, _)| vec![n.clone()]).collect()
    }

    pub fn era_names(&self) -> Vec<(String, i64, bool)> {
        self.eras
            .iter()
            .flat_map(|e| {
                let mut v = vec![(e.name.trim().to_string(), e.start_year, e.negative)];
                if !e.abbr.trim().is_empty() {
                    v.push((e.abbr.trim().to_string(), e.start_year, e.negative));
                }
                v
            })
            .collect()
    }

    pub fn day_of(
        &self,
        era: Option<&(String, i64, bool)>,
        year: i64,
        month: u32,
        day: u32,
    ) -> Result<i64, String> {
        let shift = |start: i64, year: i64, up: bool| {
            if up {
                start.checked_add(year).and_then(|v| v.checked_sub(1))
            } else {
                start.checked_sub(year).and_then(|v| v.checked_add(1))
            }
        };
        let y = match era {
            Some((_, start, negative)) => shift(*start, year, !negative),
            None => match self.eras.iter().rfind(|e| !e.negative) {
                Some(e) => shift(e.start_year, year, true),
                None => Some(year),
            },
        }
        .filter(|y| y.unsigned_abs() <= MAX_YEAR)
        .ok_or_else(|| "that date is too far away".to_string())?;
        let lengths = self.month_lengths(y);
        let m = month as usize;
        if m == 0 || m > lengths.len() || day == 0 || i64::from(day) > lengths[m - 1] {
            return Err("that day is not in the calendar".into());
        }
        let before: i64 = lengths[..m - 1].iter().sum();
        Ok(self.year_start(y) + before + i64::from(day) - 1)
    }
}

fn months(list: &[(&str, u32)]) -> Vec<CustomMonth> {
    list.iter()
        .map(|(name, days)| CustomMonth {
            name: (*name).to_string(),
            days: *days,
        })
        .collect()
}

pub fn presets() -> Vec<CustomCalendar> {
    let twelve: Vec<(String, u32)> = (1..=12).map(|i| (format!("Month {i}"), 30)).collect();
    let twelve: Vec<(&str, u32)> = twelve.iter().map(|(n, d)| (n.as_str(), *d)).collect();
    vec![
        CustomCalendar {
            name: "12 × 30 days".into(),
            epoch: "0001-01-01".into(),
            months: months(&twelve),
            eras: vec![],
            leap: None,
            weekdays: vec![],
            hours_per_day: 24,
        },
        CustomCalendar {
            name: "Renamed Earth".into(),
            epoch: "0001-01-01".into(),
            months: months(&[
                ("Deepwinter", 31),
                ("Thaw", 28),
                ("Seedtime", 31),
                ("Rains", 30),
                ("Bloom", 31),
                ("Highsun", 30),
                ("Harvest", 31),
                ("Embers", 31),
                ("Fallow", 30),
                ("Mist", 31),
                ("Frost", 30),
                ("Longnight", 31),
            ]),
            eras: vec![CustomEra {
                name: "Common Reckoning".into(),
                abbr: "CR".into(),
                start_year: 1,
                negative: false,
            }],
            leap: Some(LeapRule {
                every_n_years: 4,
                month_index: 1,
                extra_days: 1,
            }),
            weekdays: vec![],
            hours_per_day: 24,
        },
        CustomCalendar {
            name: "Reckoning of Aster".into(),
            epoch: "0001-01-01".into(),
            months: months(&[
                ("Frostmoon", 30),
                ("Thawmoon", 30),
                ("Seedmoon", 30),
                ("Bloommoon", 30),
                ("Sunmoon", 30),
                ("Harvestmoon", 30),
                ("Embermoon", 30),
                ("Starmoon", 30),
                ("Lanternmoon", 30),
                ("Deepmoon", 30),
                ("Hollowtide", 5),
            ]),
            eras: vec![
                CustomEra {
                    name: "Before Rising".into(),
                    abbr: "BR".into(),
                    start_year: 0,
                    negative: true,
                },
                CustomEra {
                    name: "After Rising".into(),
                    abbr: "AR".into(),
                    start_year: 1,
                    negative: false,
                },
            ],
            leap: Some(LeapRule {
                every_n_years: 4,
                month_index: 10,
                extra_days: 1,
            }),
            weekdays: vec![
                "Moonday".into(),
                "Emberday".into(),
                "Tideday".into(),
                "Starday".into(),
                "Restday".into(),
            ],
            hours_per_day: 24,
        },
    ]
}
