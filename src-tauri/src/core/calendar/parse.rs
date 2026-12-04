use super::{Calendar, DatePrecision, Kind, MAX_ABS_DAY, StoryInstant, parse_canonical};

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(i64),
    Time(u32),
    Month(u32),
    Era(usize),
    EraWord,
    DayWord,
    Word(String),
}

const CIRCA: &[&str] = &[
    "~",
    "c.",
    "ca.",
    "circa",
    "c",
    "ca",
    "sekitar",
    "kira-kira",
    "around",
];
const DAY_WORDS: &[&str] = &["day", "hari"];

pub fn parse(cal: &Calendar, text: &str) -> Result<StoryInstant, String> {
    run(cal, text, false)
}

pub fn parse_lenient(cal: &Calendar, text: &str) -> Result<StoryInstant, String> {
    run(cal, text, true)
}

fn run(cal: &Calendar, text: &str, lenient: bool) -> Result<StoryInstant, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("empty date".into());
    }
    if let Ok(at) = parse_canonical(trimmed) {
        return Ok(at);
    }
    let mut circa = false;
    let mut rest = trimmed.to_string();
    loop {
        let lower = rest.to_lowercase();
        let hit = CIRCA.iter().find(|c| {
            lower.starts_with(**c)
                && lower[c.len()..]
                    .chars()
                    .next()
                    .is_none_or(|n| !n.is_alphanumeric() || c.ends_with('.') || **c == "~")
        });
        match hit {
            Some(c) => {
                circa = true;
                rest = rest[c.len()..].trim_start().to_string();
            }
            None => break,
        }
    }
    if let Ok(mut at) = parse_canonical(&rest) {
        at.circa |= circa;
        return Ok(at);
    }
    let months = cal.month_names();
    let eras = cal.era_names();
    let toks = tokenize(&rest, &months, &eras)?;
    let mut nums: Vec<(usize, i64)> = Vec::new();
    let mut month: Option<(usize, u32)> = None;
    let mut era: Option<usize> = None;
    let mut minute: Option<u32> = None;
    let mut era_precision = false;
    let mut day_word = false;
    for (i, t) in toks.iter().enumerate() {
        match t {
            Tok::Num(n) => nums.push((i, *n)),
            Tok::Time(m) => minute = Some(*m),
            Tok::Month(m) => month = Some((i, *m)),
            Tok::Era(e) => era = Some(*e),
            Tok::EraWord => era_precision = true,
            Tok::DayWord => day_word = true,
            Tok::Word(_) if lenient => {}
            Tok::Word(w) => return Err(format!("unrecognised word: {w}")),
        }
    }
    if let Some(m) = minute
        && m >= cal.hours_per_day() * 60
    {
        return Err("that time is past the end of the day".into());
    }
    let precision_for = |minute: Option<u32>, base: DatePrecision| match minute {
        Some(_) => DatePrecision::Minute,
        None => base,
    };
    if let Kind::Relative { anchor } = cal.kind {
        if month.is_some() || era.is_some() {
            return Err("a relative calendar counts days only".into());
        }
        let [(_, n)] = nums[..] else {
            return Err("write a day number, like Day 3".into());
        };
        let day = anchor
            .checked_add(n)
            .and_then(|d| d.checked_sub(1))
            .ok_or_else(|| "that date is too far away".to_string())?;
        return finish(
            day,
            minute,
            precision_for(minute, DatePrecision::Day),
            circa,
        );
    }
    if day_word {
        return Err("Day N needs the Relative calendar".into());
    }
    let era_ref = era.map(|e| &eras[e]);
    match (month, nums.as_slice()) {
        (None, [(_, y)]) => {
            if minute.is_some() {
                return Err("a time needs a full date".into());
            }
            let day = cal.day_from_fields(era_ref, *y, 1, 1)?;
            let precision = if era_precision {
                DatePrecision::Era
            } else {
                DatePrecision::Year
            };
            finish(day, None, precision, circa)
        }
        (Some((_, m)), [(_, y)]) => {
            if minute.is_some() {
                return Err("a time needs a full date".into());
            }
            let day = cal.day_from_fields(era_ref, *y, m, 1)?;
            finish(day, None, DatePrecision::Month, circa)
        }
        (Some((mi, m)), [(ai, a), (bi, b)]) => {
            let (d, y) = if *bi > mi {
                (*a, *b)
            } else if *ai < mi {
                if *a > 31 { (*b, *a) } else { (*a, *b) }
            } else {
                (*b, *a)
            };
            let d = u32::try_from(d).map_err(|_| "that day is not in the calendar".to_string())?;
            let day = cal.day_from_fields(era_ref, y, m, d)?;
            finish(
                day,
                minute,
                precision_for(minute, DatePrecision::Day),
                circa,
            )
        }
        _ => Err("could not read that date".into()),
    }
}

fn finish(
    day: i64,
    minute: Option<u32>,
    precision: DatePrecision,
    circa: bool,
) -> Result<StoryInstant, String> {
    if day.unsigned_abs() > MAX_ABS_DAY.unsigned_abs() {
        return Err("that date is too far away".into());
    }
    Ok(StoryInstant {
        day,
        minute,
        precision,
        circa,
    })
}

fn fold(s: &str) -> String {
    s.to_lowercase().replace('ō', "o").replace(['ʻ', '\''], "")
}

fn tokenize(
    text: &str,
    months: &[Vec<String>],
    eras: &[(String, i64, bool)],
) -> Result<Vec<Tok>, String> {
    let mut named: Vec<(String, Tok)> = Vec::new();
    for (i, names) in months.iter().enumerate() {
        for n in names {
            named.push((fold(n), Tok::Month(i as u32 + 1)));
        }
    }
    for (i, (n, _, _)) in eras.iter().enumerate() {
        named.push((fold(n), Tok::Era(i)));
    }
    named.sort_by_key(|(n, _)| std::cmp::Reverse(n.chars().count()));
    let mut out = Vec::new();
    let lower = fold(text);
    let chars: Vec<char> = lower.chars().collect();
    let mut i = 0;
    'outer: while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || c == ',' || c == '/' {
            i += 1;
            continue;
        }
        let boundary_before = i == 0 || !chars[i - 1].is_alphanumeric();
        if boundary_before && c.is_alphabetic() {
            for (name, tok) in &named {
                let n: Vec<char> = name.chars().collect();
                if chars.len() >= i + n.len()
                    && chars[i..i + n.len()] == n[..]
                    && chars.get(i + n.len()).is_none_or(|x| !x.is_alphanumeric())
                {
                    out.push(tok.clone());
                    i += n.len();
                    continue 'outer;
                }
            }
        }
        if c.is_ascii_digit() || (c == '-' && chars.get(i + 1).is_some_and(char::is_ascii_digit)) {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if chars.get(i) == Some(&':') && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
                let h: String = chars[start..i].iter().collect();
                let mstart = i + 1;
                i = mstart;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                let m: String = chars[mstart..i].iter().collect();
                let h: u32 = h.parse().map_err(|_| "bad time".to_string())?;
                let m: u32 = m.parse().map_err(|_| "bad time".to_string())?;
                if m > 59 || m.to_string().len() > 2 {
                    return Err("bad time".into());
                }
                let at = h
                    .checked_mul(60)
                    .and_then(|v| v.checked_add(m))
                    .ok_or_else(|| "bad time".to_string())?;
                out.push(Tok::Time(at));
                continue;
            }
            let s: String = chars[start..i].iter().collect();
            let n: i64 = s
                .parse()
                .map_err(|_| "that number is too large".to_string())?;
            out.push(Tok::Num(n));
            continue;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != ',' {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        let word = word.trim_end_matches('.').to_string();
        if word.is_empty() {
            continue;
        }
        let prefix_month = months.iter().enumerate().find(|(_, names)| {
            word.chars().count() >= 3 && names.iter().any(|n| fold(n).starts_with(&word))
        });
        if let Some((m, _)) = prefix_month {
            out.push(Tok::Month(m as u32 + 1));
        } else if word == "era" {
            out.push(Tok::EraWord);
        } else if DAY_WORDS.contains(&word.as_str()) {
            out.push(Tok::DayWord);
        } else {
            out.push(Tok::Word(word));
        }
    }
    Ok(out)
}
