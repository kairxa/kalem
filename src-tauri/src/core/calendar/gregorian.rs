use super::{DatePrecision, Lang, MAX_ABS_DAY};

const MAX_YEAR: u64 = MAX_ABS_DAY.unsigned_abs() / 365 + 1;

const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTHS_ID: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
];
const MONTHS_LONG_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const MONTHS_LONG_ID: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];
const WEEKDAYS_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const WEEKDAYS_ID: [&str; 7] = ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"];

pub fn is_leap(year: i64) -> bool {
    year.rem_euclid(4) == 0 && (year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0)
}

pub fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

pub fn fixed_from_gregorian(year: i64, month: u32, day: u32) -> i64 {
    let y = year - 1;
    let m = i64::from(month);
    let leap_adjust = if month <= 2 {
        0
    } else if is_leap(year) {
        -1
    } else {
        -2
    };
    365 * y + y.div_euclid(4) - y.div_euclid(100)
        + y.div_euclid(400)
        + (367 * m - 362).div_euclid(12)
        + leap_adjust
        + i64::from(day)
}

pub fn gregorian_year_from_fixed(day: i64) -> i64 {
    let d0 = day - 1;
    let n400 = d0.div_euclid(146_097);
    let d1 = d0.rem_euclid(146_097);
    let n100 = d1.div_euclid(36_524);
    let d2 = d1.rem_euclid(36_524);
    let n4 = d2.div_euclid(1461);
    let d3 = d2.rem_euclid(1461);
    let n1 = d3.div_euclid(365);
    let year = 400 * n400 + 100 * n100 + 4 * n4 + n1;
    if n100 == 4 || n1 == 4 { year } else { year + 1 }
}

pub fn gregorian_from_fixed(day: i64) -> (i64, u32, u32) {
    let year = gregorian_year_from_fixed(day);
    let prior = day - fixed_from_gregorian(year, 1, 1);
    let correction = if day < fixed_from_gregorian(year, 3, 1) {
        0
    } else if is_leap(year) {
        1
    } else {
        2
    };
    let month = (12 * (prior + correction) + 373).div_euclid(367) as u32;
    let d = (day - fixed_from_gregorian(year, month, 1) + 1) as u32;
    (year, month, d)
}

pub fn month_name(month: u32, lang: Lang) -> &'static str {
    let i = (month.clamp(1, 12) - 1) as usize;
    match lang {
        Lang::En => MONTHS_EN[i],
        Lang::Id => MONTHS_ID[i],
    }
}

pub fn month_long(month: u32, lang: Lang) -> &'static str {
    let i = (month.clamp(1, 12) - 1) as usize;
    match lang {
        Lang::En => MONTHS_LONG_EN[i],
        Lang::Id => MONTHS_LONG_ID[i],
    }
}

pub fn weekday_name(i: usize, lang: Lang) -> &'static str {
    match lang {
        Lang::En => WEEKDAYS_EN[i % 7],
        Lang::Id => WEEKDAYS_ID[i % 7],
    }
}

pub fn year_text(year: i64, lang: Lang) -> String {
    if year >= 1 {
        year.to_string()
    } else {
        let bce = match lang {
            Lang::En => "BCE",
            Lang::Id => "SM",
        };
        format!("{} {bce}", 1 - year)
    }
}

pub fn format(day: i64, precision: DatePrecision, lang: Lang) -> String {
    let (y, m, d) = gregorian_from_fixed(day);
    let year = year_text(y, lang);
    match precision {
        DatePrecision::Era | DatePrecision::Year => year,
        DatePrecision::Month => format!("{} {year}", month_name(m, lang)),
        _ => format!("{d} {} {year}", month_name(m, lang)),
    }
}

pub fn format_short(day: i64, lang: Lang) -> String {
    let (_, m, d) = gregorian_from_fixed(day);
    format!("{d} {}", month_name(m, lang))
}

pub fn month_short(day: i64, lang: Lang) -> String {
    month_name(gregorian_from_fixed(day).1, lang).to_string()
}

pub fn month_names() -> Vec<Vec<String>> {
    (0..12)
        .map(|i| {
            let mut names = vec![
                MONTHS_LONG_EN[i].to_string(),
                MONTHS_LONG_ID[i].to_string(),
                MONTHS_EN[i].to_string(),
                MONTHS_ID[i].to_string(),
            ];
            names.dedup();
            names
        })
        .collect()
}

pub fn era_names() -> Vec<(String, i64, bool)> {
    vec![
        ("BCE".into(), 0, true),
        ("BC".into(), 0, true),
        ("SM".into(), 0, true),
        ("CE".into(), 1, false),
        ("AD".into(), 1, false),
        ("M".into(), 1, false),
    ]
}

pub fn day_of(
    era: Option<&(String, i64, bool)>,
    year: i64,
    month: u32,
    day: u32,
) -> Result<i64, String> {
    let far = || "that date is too far away".to_string();
    let y = match era {
        Some((_, start, true)) => start.checked_sub(year).and_then(|v| v.checked_add(1)),
        Some((_, start, false)) => start.checked_add(year).and_then(|v| v.checked_sub(1)),
        None => Some(year),
    }
    .filter(|y| y.unsigned_abs() <= MAX_YEAR)
    .ok_or_else(far)?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(y, month) {
        return Err("that day is not in the calendar".into());
    }
    Ok(fixed_from_gregorian(y, month, day))
}
