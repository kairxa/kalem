use icu_calendar::types::{DateFields, Month, RataDie, YearInfo};
use icu_calendar::{AnyCalendar, AnyCalendarKind, Date};

use super::gregorian::{self, month_long, month_name};
use super::{CalendarSystem, DateParts, DatePrecision, Fields, Lang, Mark};

const HEBREW: [&str; 13] = [
    "Tishrei", "Heshvan", "Kislev", "Tevet", "Shevat", "Adar I", "Adar", "Nisan", "Iyar", "Sivan",
    "Tammuz", "Av", "Elul",
];
const HIJRI: [&str; 12] = [
    "Muharram",
    "Safar",
    "Rabi I",
    "Rabi II",
    "Jumada I",
    "Jumada II",
    "Rajab",
    "Shaban",
    "Ramadan",
    "Shawwal",
    "Dhu al-Qadah",
    "Dhu al-Hijjah",
];
const PERSIAN: [&str; 12] = [
    "Farvardin",
    "Ordibehesht",
    "Khordad",
    "Tir",
    "Mordad",
    "Shahrivar",
    "Mehr",
    "Aban",
    "Azar",
    "Dey",
    "Bahman",
    "Esfand",
];
const STEMS: [&str; 10] = ["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"];
const BRANCHES: [&str; 12] = [
    "子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IcuKind {
    system: CalendarSystem,
    kind: AnyCalendarKind,
}

impl IcuKind {
    pub fn of(system: CalendarSystem) -> Option<Self> {
        let kind = match system {
            CalendarSystem::Japanese => AnyCalendarKind::Japanese,
            CalendarSystem::HijriUmmAlQura => AnyCalendarKind::HijriUmmAlQura,
            CalendarSystem::HijriTabular => AnyCalendarKind::HijriTabularTypeIIFriday,
            CalendarSystem::Chinese => AnyCalendarKind::Chinese,
            CalendarSystem::Dangi => AnyCalendarKind::Dangi,
            CalendarSystem::Hebrew => AnyCalendarKind::Hebrew,
            CalendarSystem::Buddhist => AnyCalendarKind::Buddhist,
            CalendarSystem::Persian => AnyCalendarKind::Persian,
            _ => return None,
        };
        Some(Self { system, kind })
    }

    fn date(&self, day: i64) -> Date<AnyCalendar> {
        Date::from_rata_die(RataDie::new(day), AnyCalendar::new(self.kind))
    }

    pub fn avg_year_days(&self) -> f64 {
        match self.system {
            CalendarSystem::HijriUmmAlQura | CalendarSystem::HijriTabular => 354.367,
            _ => 365.2425,
        }
    }

    pub fn fields(&self, day: i64) -> Fields {
        let d = self.date(day);
        Fields {
            year: i64::from(d.year().extended_year()),
            month: u32::from(d.month().ordinal),
            day: u32::from(d.day_of_month().0),
        }
    }

    pub fn parts(&self, day: i64) -> Option<DateParts> {
        let d = self.date(day);
        let info = d.month();
        let number = u32::from(info.number());
        let leap = info.to_input().is_leap();
        let month = match (self.system, number, leap) {
            (CalendarSystem::Hebrew, 5, true) => 6,
            (CalendarSystem::Hebrew, n, _) if n <= 5 => n,
            (CalendarSystem::Hebrew, n, _) => n + 1,
            (_, _, true) => return None,
            (_, n, _) => n,
        };
        let (era, year) = match d.year() {
            YearInfo::Cyclic(c) => (None, i64::from(c.related_iso)),
            info => match info.era() {
                Some(e) => (
                    Some(era_label(e.era.as_str()).to_string()),
                    i64::from(e.year),
                ),
                None => (None, i64::from(info.extended_year())),
            },
        };
        Some(DateParts {
            era,
            year,
            month,
            day: u32::from(d.day_of_month().0),
        })
    }

    pub fn month_labels(&self, lang: Lang) -> Vec<String> {
        match self.system {
            CalendarSystem::Japanese | CalendarSystem::Buddhist => {
                (1..=12).map(|m| month_long(m, lang).to_string()).collect()
            }
            CalendarSystem::Hebrew => HEBREW.iter().map(|n| n.to_string()).collect(),
            CalendarSystem::HijriUmmAlQura | CalendarSystem::HijriTabular => {
                HIJRI.iter().map(|n| n.to_string()).collect()
            }
            CalendarSystem::Persian => PERSIAN.iter().map(|n| n.to_string()).collect(),
            _ => {
                let word = match lang {
                    Lang::En => "Month",
                    Lang::Id => "Bulan",
                };
                (1..=12).map(|n| format!("{word} {n}")).collect()
            }
        }
    }

    pub fn era_labels(&self) -> Vec<String> {
        self.era_codes()
            .iter()
            .map(|c| era_label(c).to_string())
            .collect()
    }

    fn era_codes(&self) -> &'static [&'static str] {
        match self.system {
            CalendarSystem::Japanese => &["reiwa", "heisei", "showa", "taisho", "meiji"],
            CalendarSystem::Buddhist => &["be"],
            CalendarSystem::Hebrew => &["am"],
            CalendarSystem::HijriUmmAlQura | CalendarSystem::HijriTabular => &["ah"],
            CalendarSystem::Persian => &["ap"],
            _ => &[],
        }
    }

    fn month_text(&self, d: &Date<AnyCalendar>, lang: Lang) -> String {
        let info = d.month();
        let number = info.number();
        let leap = info.to_input().is_leap();
        match self.system {
            CalendarSystem::Japanese | CalendarSystem::Buddhist => {
                month_name(u32::from(number), lang).to_string()
            }
            CalendarSystem::Hebrew => {
                let i = match (number, leap) {
                    (5, true) => 5,
                    (n, _) if n <= 5 => usize::from(n) - 1,
                    (n, _) => usize::from(n),
                };
                HEBREW[i.min(12)].to_string()
            }
            CalendarSystem::HijriUmmAlQura | CalendarSystem::HijriTabular => {
                HIJRI[usize::from(number.clamp(1, 12)) - 1].to_string()
            }
            CalendarSystem::Persian => PERSIAN[usize::from(number.clamp(1, 12)) - 1].to_string(),
            _ => {
                let word = match lang {
                    Lang::En => "Month",
                    Lang::Id => "Bulan",
                };
                if leap {
                    format!("{word} {number}+")
                } else {
                    format!("{word} {number}")
                }
            }
        }
    }

    fn year_text(&self, d: &Date<AnyCalendar>, lang: Lang) -> String {
        match d.year() {
            YearInfo::Cyclic(c) => {
                let i = usize::from(c.year.saturating_sub(1));
                format!("{} {}{}", c.related_iso, STEMS[i % 10], BRANCHES[i % 12])
            }
            info => {
                let Some(era) = info.era() else {
                    return info.extended_year().to_string();
                };
                let code = era.era.as_str();
                let label = era_label(code);
                match self.system {
                    CalendarSystem::Japanese if !matches!(code, "ce" | "bce") => {
                        format!("{label} {}", era.year)
                    }
                    CalendarSystem::Japanese => {
                        gregorian::year_text(i64::from(era.extended_year), lang)
                    }
                    _ => format!("{} {label}", era.year),
                }
            }
        }
    }

    pub fn format(&self, day: i64, precision: DatePrecision, lang: Lang) -> String {
        let d = self.date(day);
        let year = self.year_text(&d, lang);
        let month = self.month_text(&d, lang);
        match precision {
            DatePrecision::Era | DatePrecision::Year => year,
            DatePrecision::Month => format!("{month} {year}"),
            _ => format!("{} {month} {year}", d.day_of_month().0),
        }
    }

    pub fn format_short(&self, day: i64, lang: Lang) -> String {
        let d = self.date(day);
        format!("{} {}", d.day_of_month().0, self.month_text(&d, lang))
    }

    pub fn month_short(&self, day: i64, lang: Lang) -> String {
        self.month_text(&self.date(day), lang)
    }

    pub fn year_start(&self, year: i64) -> Option<i64> {
        let year = i32::try_from(year).ok()?;
        let mut fields = DateFields::default();
        fields.extended_year = Some(year);
        fields.ordinal_month = Some(1);
        fields.day = Some(1);
        Date::try_from_fields(fields, Default::default(), AnyCalendar::new(self.kind))
            .ok()
            .map(|d| d.to_rata_die().to_i64_date())
    }

    pub fn month_marks(&self, year_day: i64, lang: Lang) -> Vec<Mark> {
        let d = self.date(year_day);
        let year = d.year().extended_year();
        (1..=d.months_in_year())
            .filter_map(|m| {
                let mut fields = DateFields::default();
                fields.extended_year = Some(year);
                fields.ordinal_month = Some(m);
                fields.day = Some(1);
                let date =
                    Date::try_from_fields(fields, Default::default(), AnyCalendar::new(self.kind))
                        .ok()?;
                Some(Mark {
                    day: date.to_rata_die().to_i64_date(),
                    label: self.month_text(&date, lang),
                })
            })
            .collect()
    }

    pub fn month_names(&self) -> Vec<Vec<String>> {
        let one = |n: &str| vec![n.to_string()];
        match self.system {
            CalendarSystem::Japanese | CalendarSystem::Buddhist => gregorian::month_names(),
            CalendarSystem::Hebrew => HEBREW.iter().map(|n| one(n)).collect(),
            CalendarSystem::HijriUmmAlQura | CalendarSystem::HijriTabular => {
                HIJRI.iter().map(|n| one(n)).collect()
            }
            CalendarSystem::Persian => PERSIAN.iter().map(|n| one(n)).collect(),
            _ => Vec::new(),
        }
    }

    pub fn era_names(&self) -> Vec<(String, i64, bool)> {
        self.era_codes()
            .iter()
            .flat_map(|code| {
                let label = era_label(code).to_string();
                let mut out = vec![(label.clone(), 0, false)];
                if !label.eq_ignore_ascii_case(code) {
                    out.push((code.to_string(), 0, false));
                }
                if let Some(plain) = ascii_fold(&label) {
                    out.push((plain, 0, false));
                }
                out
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
        let bad = || "that day is not in the calendar".to_string();
        let year = i32::try_from(year).map_err(|_| bad())?;
        let code = era.map(|(name, _, _)| era_code(name));
        let mut fields = DateFields::default();
        match &code {
            Some(c) => {
                fields.era = Some(c.as_bytes());
                fields.era_year = Some(year);
            }
            None => fields.extended_year = Some(year),
        }
        let n = u8::try_from(month).map_err(|_| bad())?;
        if !(1..=13).contains(&n) {
            return Err(bad());
        }
        fields.month = Some(match (self.system, n) {
            (CalendarSystem::Hebrew, 6) => Month::leap(5),
            (CalendarSystem::Hebrew, n) if n > 6 => Month::new(n - 1),
            (_, 13) => return Err(bad()),
            (_, n) => Month::new(n),
        });
        fields.day = Some(u8::try_from(day).map_err(|_| bad())?);
        let date = Date::try_from_fields(fields, Default::default(), AnyCalendar::new(self.kind))
            .map_err(|_| bad())?;
        if u32::from(date.day_of_month().0) != day {
            return Err(bad());
        }
        Ok(date.to_rata_die().to_i64_date())
    }
}

fn era_label(code: &str) -> &str {
    match code {
        "reiwa" => "Reiwa",
        "heisei" => "Heisei",
        "showa" => "Shōwa",
        "taisho" => "Taishō",
        "meiji" => "Meiji",
        "be" => "BE",
        "am" => "AM",
        "ah" => "AH",
        "bh" => "BH",
        "ap" => "AP",
        "ce" => "CE",
        "bce" => "BCE",
        other => other,
    }
}

fn era_code(name: &str) -> String {
    let folded = ascii_fold(name).unwrap_or_else(|| name.to_string());
    folded.to_ascii_lowercase()
}

fn ascii_fold(s: &str) -> Option<String> {
    if s.is_ascii() {
        return None;
    }
    Some(
        s.chars()
            .map(|c| match c {
                'ō' => 'o',
                'Ō' => 'O',
                other => other,
            })
            .collect(),
    )
}
