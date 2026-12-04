use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{DateTime, FixedOffset, SecondsFormat, Timelike};

use crate::core::model::Counts;

pub const STATS_DIR: &str = ".kalem/stats";
pub const CSV_HEADER: &str = "ts,doc_id,delta_chars,delta_words\n";

pub type Clock = Arc<dyn Fn() -> DateTime<FixedOffset> + Send + Sync>;

pub fn system_clock() -> Clock {
    Arc::new(|| chrono::Local::now().fixed_offset())
}

pub fn csv_path(device: &str) -> String {
    format!("{STATS_DIR}/{device}.csv")
}

pub const CSV_ROTATE: u64 = 256 * 1024;

pub fn rotated_path(device: &str, stamp: &str) -> String {
    format!("{STATS_DIR}/{device}.{stamp}.csv")
}

pub fn csv_device(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".csv")?;
    stem.split('.').next().filter(|d| !d.is_empty())
}

pub fn rotated_day(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".csv")?;
    let (_, stamp) = stem.split_once('.')?;
    stamp.get(..8)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Delta {
    pub words: i64,
    pub chars: i64,
}

impl Delta {
    pub fn between(old: Counts, new: Counts) -> Delta {
        Delta {
            words: i64::from(new.words) - i64::from(old.words),
            chars: i64::from(new.chars) - i64::from(old.chars),
        }
    }

    pub fn is_zero(self) -> bool {
        self == Delta::default()
    }

    pub fn plus(self, o: Delta) -> Delta {
        Delta {
            words: self.words + o.words,
            chars: self.chars + o.chars,
        }
    }

    pub fn clamped(self) -> Counts {
        let c = |v: i64| v.clamp(0, i64::from(u32::MAX)) as u32;
        Counts {
            words: c(self.words),
            chars: c(self.chars),
        }
    }
}

pub fn minute_start(t: DateTime<FixedOffset>) -> DateTime<FixedOffset> {
    t.with_second(0)
        .and_then(|t| t.with_nanosecond(0))
        .unwrap_or(t)
}

pub fn local_midnight(t: DateTime<FixedOffset>) -> DateTime<FixedOffset> {
    t.with_hour(0)
        .and_then(|t| t.with_minute(0))
        .map(minute_start)
        .unwrap_or(t)
}

pub fn iso(t: DateTime<FixedOffset>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, false)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub minute: DateTime<FixedOffset>,
    pub doc: String,
    pub delta: Delta,
}

impl Row {
    pub fn to_csv(&self) -> String {
        format!(
            "{},{},{},{}\n",
            iso(self.minute),
            self.doc,
            self.delta.chars,
            self.delta.words
        )
    }

    pub fn parse(line: &str) -> Option<Row> {
        let mut f = line.trim_end_matches('\r').split(',');
        let minute = DateTime::parse_from_rfc3339(f.next()?).ok()?;
        let doc = f.next()?.to_string();
        let chars = f.next()?.trim().parse().ok()?;
        let words = f.next()?.trim().parse().ok()?;
        Some(Row {
            minute,
            doc,
            delta: Delta { words, chars },
        })
    }
}

pub fn sum_day(csv: &str, midnight: DateTime<FixedOffset>) -> Delta {
    let next = midnight + chrono::Duration::days(1);
    csv.lines()
        .filter_map(Row::parse)
        .filter(|r| r.minute >= midnight && r.minute < next)
        .fold(Delta::default(), |acc, r| acc.plus(r.delta))
}

pub fn series(
    csvs: &[String],
    pending: &[Row],
    now: DateTime<FixedOffset>,
    days: u32,
) -> crate::core::model::StatsSeries {
    use crate::core::model::{DayStat, StatsSeries, Streak};
    use chrono::NaiveDate;

    let mut by_day: BTreeMap<NaiveDate, Delta> = BTreeMap::new();
    let rows = csvs
        .iter()
        .flat_map(|t| t.lines().filter_map(Row::parse))
        .chain(pending.iter().cloned());
    for r in rows {
        let sum = by_day.entry(r.minute.date_naive()).or_default();
        *sum = sum.plus(r.delta);
    }
    let writing = |d: &NaiveDate| by_day.get(d).is_some_and(|s| s.words > 0 || s.chars > 0);
    let today = now.date_naive();
    let day = |n: u32| today - chrono::Duration::days(i64::from(n));
    let clamp = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;

    let list = (0..days)
        .rev()
        .map(|n| {
            let d = day(n);
            let sum = by_day.get(&d).copied().unwrap_or_default();
            DayStat {
                date: d.format("%Y-%m-%d").to_string(),
                words: clamp(sum.words),
                chars: clamp(sum.chars),
            }
        })
        .collect();
    let first = if writing(&today) { 0 } else { 1 };
    let current = (first..).take_while(|&n| writing(&day(n))).count() as u32;
    let mut longest = 0;
    let mut run = 0;
    let mut prev: Option<NaiveDate> = None;
    for d in by_day.keys().filter(|d| writing(d)) {
        run = match prev {
            Some(p) if *d - p == chrono::Duration::days(1) => run + 1,
            _ => 1,
        };
        longest = longest.max(run);
        prev = Some(*d);
    }
    StatsSeries {
        days: list,
        today: today.format("%Y-%m-%d").to_string(),
        streak: Streak { current, longest },
        devices: csvs.len() as u32,
    }
}

#[derive(Debug, Clone)]
pub struct Session {
    pub opened_at: DateTime<FixedOffset>,
    since_open: Delta,
    pending: BTreeMap<String, (DateTime<FixedOffset>, Delta)>,
    unwritten: Vec<Row>,
    today: Option<(DateTime<FixedOffset>, Delta)>,
}

impl Session {
    pub fn new(now: DateTime<FixedOffset>) -> Session {
        Session {
            opened_at: now,
            since_open: Delta::default(),
            pending: BTreeMap::new(),
            unwritten: Vec::new(),
            today: None,
        }
    }

    pub fn since_open(&self) -> Delta {
        self.since_open
    }

    pub fn record(&mut self, doc: &str, delta: Delta, now: DateTime<FixedOffset>) -> Vec<Row> {
        let minute = minute_start(now);
        let mut rows = self.take(|m| m != minute);
        if !delta.is_zero() {
            self.since_open = self.since_open.plus(delta);
            let bucket = self
                .pending
                .entry(doc.to_string())
                .or_insert((minute, Delta::default()));
            bucket.1 = bucket.1.plus(delta);
        }
        rows.retain(|r| !r.delta.is_zero());
        rows
    }

    pub fn drain(&mut self) -> Vec<Row> {
        let mut rows = self.take(|_| true);
        rows.retain(|r| !r.delta.is_zero());
        rows
    }

    pub fn requeue(&mut self, rows: Vec<Row>) {
        self.unwritten.extend(rows);
    }

    fn take(&mut self, pick: impl Fn(DateTime<FixedOffset>) -> bool) -> Vec<Row> {
        let earlier = std::mem::take(&mut self.unwritten);
        let ids: Vec<String> = self
            .pending
            .iter()
            .filter(|(_, (m, _))| pick(*m))
            .map(|(id, _)| id.clone())
            .collect();
        let mut rows: Vec<Row> = earlier;
        rows.extend(ids.into_iter().filter_map(|id| {
            let (minute, delta) = self.pending.remove(&id)?;
            Some(Row {
                minute,
                doc: id,
                delta,
            })
        }));
        rows.sort_by(|a, b| a.minute.cmp(&b.minute).then_with(|| a.doc.cmp(&b.doc)));
        rows
    }

    pub fn flushed(&mut self, rows: &[Row]) {
        if let Some((midnight, sum)) = &mut self.today {
            let next = *midnight + chrono::Duration::days(1);
            for r in rows
                .iter()
                .filter(|r| r.minute >= *midnight && r.minute < next)
            {
                *sum = sum.plus(r.delta);
            }
        }
    }

    pub fn today(&self, midnight: DateTime<FixedOffset>) -> Option<Delta> {
        self.today.filter(|(m, _)| *m == midnight).map(|(_, d)| d)
    }

    pub fn set_today(&mut self, midnight: DateTime<FixedOffset>, sum: Delta) {
        self.today = Some((midnight, sum));
    }

    pub fn clear_today(&mut self) {
        self.today = None;
    }

    pub fn pending_rows(&self) -> Vec<Row> {
        let mut rows = self.unwritten.clone();
        rows.extend(self.pending.iter().map(|(doc, (minute, delta))| Row {
            minute: *minute,
            doc: doc.clone(),
            delta: *delta,
        }));
        rows
    }

    pub fn take_past(&mut self, now: DateTime<FixedOffset>) -> Vec<Row> {
        self.record("", Delta::default(), now)
    }

    pub fn pending_since(&self, since: DateTime<FixedOffset>) -> Delta {
        let unwritten = self.unwritten.iter().map(|r| (&r.minute, &r.delta));
        self.pending
            .values()
            .map(|(m, d)| (m, d))
            .chain(unwritten)
            .filter(|(m, _)| **m >= since)
            .fold(Delta::default(), |acc, (_, d)| acc.plus(*d))
    }
}

pub fn device_id(host: &str, suffix: &str) -> String {
    let mut slug = String::new();
    for c in host.trim().chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let mut slug: String = slug.trim_end_matches('-').chars().take(24).collect();
    slug.truncate(slug.trim_end_matches('-').len());
    if slug.is_empty() {
        slug = "device".into();
    }
    format!("{slug}-{suffix}")
}

pub fn valid_device_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(s).unwrap()
    }

    fn d(words: i64, chars: i64) -> Delta {
        Delta { words, chars }
    }

    #[test]
    fn times() {
        let t = at("2026-10-22T21:14:37.250+07:00");
        assert_eq!(iso(minute_start(t)), "2026-10-22T21:14:00+07:00");
        assert_eq!(iso(local_midnight(t)), "2026-10-22T00:00:00+07:00");
        assert_eq!(
            iso(minute_start(at("2026-10-22T02:00:59Z"))),
            "2026-10-22T02:00:00+00:00"
        );
    }

    #[test]
    fn rows_round_trip_and_header_is_skipped() {
        let r = Row {
            minute: at("2026-10-22T21:14:00+07:00"),
            doc: "k7f3q2xd".into(),
            delta: d(-3, -12),
        };
        assert_eq!(r.to_csv(), "2026-10-22T21:14:00+07:00,k7f3q2xd,-12,-3\n");
        assert_eq!(Row::parse(r.to_csv().trim_end()), Some(r));
        assert_eq!(Row::parse(CSV_HEADER.trim_end()), None);
        assert_eq!(Row::parse("garbage"), None);
    }

    #[test]
    fn one_bucket_per_doc_per_minute() {
        let mut s = Session::new(at("2026-10-22T21:00:00+07:00"));
        assert!(
            s.record("a", d(2, 10), at("2026-10-22T21:14:05+07:00"))
                .is_empty()
        );
        assert!(
            s.record("a", d(1, 4), at("2026-10-22T21:14:50+07:00"))
                .is_empty()
        );
        assert!(
            s.record("b", d(5, 20), at("2026-10-22T21:14:59+07:00"))
                .is_empty()
        );
        let rows = s.record("a", d(1, 1), at("2026-10-22T21:15:01+07:00"));
        let csv: String = rows.iter().map(Row::to_csv).collect();
        assert_eq!(
            csv,
            "2026-10-22T21:14:00+07:00,a,14,3\n2026-10-22T21:14:00+07:00,b,20,5\n"
        );
        assert_eq!(s.since_open(), d(9, 35));
        let rest = s.drain();
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].delta, d(1, 1));
        assert!(s.drain().is_empty());
    }

    #[test]
    fn zero_deltas_write_nothing() {
        let mut s = Session::new(at("2026-10-22T21:00:00+07:00"));
        s.record("a", d(2, 5), at("2026-10-22T21:01:00+07:00"));
        s.record("a", d(-2, -5), at("2026-10-22T21:01:30+07:00"));
        s.record("b", Delta::default(), at("2026-10-22T21:01:40+07:00"));
        assert!(
            s.record("c", d(0, 0), at("2026-10-22T21:02:00+07:00"))
                .is_empty()
        );
        assert!(s.drain().is_empty());
    }

    #[test]
    fn negative_sessions_clamp_at_zero() {
        assert_eq!(
            d(-4, 10).clamped(),
            Counts {
                words: 0,
                chars: 10
            }
        );
    }

    #[test]
    fn sums_and_pending_since_midnight() {
        let csv = format!(
            "{CSV_HEADER}2026-10-21T23:59:00+07:00,a,100,20\n2026-10-22T00:00:00+07:00,a,7,2\nbad,row\n2026-10-22T09:30:00+07:00,b,-3,-1\n2026-10-23T00:00:00+07:00,a,5,5\n"
        );
        let midnight = at("2026-10-22T00:00:00+07:00");
        assert_eq!(sum_day(&csv, midnight), d(1, 4));
        assert_eq!(sum_day(&csv, at("2026-10-21T17:00:00Z")), d(1, 4));
        let mut s = Session::new(at("2026-10-21T23:58:00+07:00"));
        s.record("a", d(1, 1), at("2026-10-21T23:59:30+07:00"));
        assert_eq!(s.pending_since(midnight), Delta::default());
        s.record("b", d(2, 2), at("2026-10-22T00:00:10+07:00"));
        assert_eq!(s.pending_since(midnight), d(2, 2));
    }

    #[test]
    fn device_ids() {
        assert_eq!(device_id("DESKTOP-7F3A", "q2xd"), "desktop-7f3a-q2xd");
        assert_eq!(
            device_id("  Kai's MacBook Pro ", "ab12"),
            "kai-s-macbook-pro-ab12"
        );
        assert_eq!(device_id("", "ab12"), "device-ab12");
        assert_eq!(device_id("駅", "ab12"), "device-ab12");
        let long = device_id(&"x".repeat(60), "ab12");
        assert!(valid_device_id(&long), "{long}");
        assert!(!valid_device_id("../x"));
        assert!(!valid_device_id(""));
    }
}
