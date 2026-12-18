use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model::RecentProject;

pub const MAX_RECENT: usize = 10;

pub fn touch(
    mut list: Vec<RecentProject>,
    path: &str,
    title: &str,
    now: SystemTime,
) -> Vec<RecentProject> {
    list.retain(|r| r.path != path);
    list.insert(
        0,
        RecentProject {
            path: path.to_string(),
            title: title.to_string(),
            opened_at: iso8601(now),
            deletable: false,
        },
    );
    list.truncate(MAX_RECENT);
    list
}

pub fn touch_live(
    list: Vec<RecentProject>,
    path: &str,
    title: &str,
    now: SystemTime,
    exists: impl Fn(&str) -> bool,
) -> Vec<RecentProject> {
    touch(existing(list, exists), path, title, now)
}

pub fn existing(list: Vec<RecentProject>, exists: impl Fn(&str) -> bool) -> Vec<RecentProject> {
    list.into_iter().filter(|r| exists(&r.path)).collect()
}

pub fn remove_matching(
    list: Vec<RecentProject>,
    matches: impl Fn(&str) -> bool,
) -> Vec<RecentProject> {
    list.into_iter().filter(|r| !matches(&r.path)).collect()
}

pub fn clear_reopen_matching(state: &Reopen, matches: impl Fn(&str) -> bool) -> Reopen {
    Reopen {
        last: state.last.clone().filter(|p| !matches(p)),
        trying: state.trying.clone().filter(|p| !matches(p)),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reopen {
    #[serde(default)]
    pub last: Option<String>,
    #[serde(default)]
    pub trying: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StartupOutcome {
    Open,
    Missing,
    Crashed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StartupProject {
    pub path: String,
    pub title: String,
    pub outcome: StartupOutcome,
}

pub fn startup(
    state: &Reopen,
    exists: impl Fn(&str) -> bool,
) -> (Option<(String, StartupOutcome)>, Reopen) {
    if let Some(path) = &state.trying {
        return (
            Some((path.clone(), StartupOutcome::Crashed)),
            Reopen::default(),
        );
    }
    match &state.last {
        None => (None, Reopen::default()),
        Some(path) if !exists(path) => (
            Some((path.clone(), StartupOutcome::Missing)),
            Reopen::default(),
        ),
        Some(path) => (
            Some((path.clone(), StartupOutcome::Open)),
            Reopen {
                last: Some(path.clone()),
                trying: Some(path.clone()),
            },
        ),
    }
}

pub fn startup_done(state: &Reopen, opened: bool) -> Reopen {
    Reopen {
        last: if opened { state.last.clone() } else { None },
        trying: None,
    }
}

pub fn opened(state: &Reopen, path: &str) -> Reopen {
    Reopen {
        last: Some(path.to_string()),
        trying: state.trying.clone().filter(|t| t == path),
    }
}

pub fn closed(_state: &Reopen) -> Reopen {
    Reopen::default()
}

pub fn title_for(list: &[RecentProject], path: &str) -> String {
    if let Some(r) = list.iter().find(|r| r.path == path) {
        return r.title.clone();
    }
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
        .to_string()
}

pub fn iso8601(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn iso_dates() {
        assert_eq!(iso8601(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        let t = UNIX_EPOCH + Duration::from_secs(1_792_660_267);
        assert_eq!(iso8601(t), "2026-10-22T09:11:07Z");
        let leap = UNIX_EPOCH + Duration::from_secs(951_782_400);
        assert_eq!(iso8601(leap), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn touch_dedupes_orders_and_caps() {
        let mut list = Vec::new();
        for i in 0..12 {
            list = touch(list, &format!("/p{i}"), "t", UNIX_EPOCH);
        }
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0].path, "/p11");
        list = touch(list, "/p5", "again", UNIX_EPOCH);
        assert_eq!(list[0].path, "/p5");
        assert_eq!(list[0].title, "again");
        assert_eq!(list.iter().filter(|r| r.path == "/p5").count(), 1);
        let kept = existing(list, |p| p != "/p5");
        assert!(kept.iter().all(|r| r.path != "/p5"));
    }

    fn reopen(last: Option<&str>, trying: Option<&str>) -> Reopen {
        Reopen {
            last: last.map(String::from),
            trying: trying.map(String::from),
        }
    }

    #[test]
    fn startup_opens_the_last_project_and_marks_it_trying() {
        let (answer, next) = startup(&reopen(Some("/novel"), None), |_| true);
        assert_eq!(answer, Some(("/novel".into(), StartupOutcome::Open)));
        assert_eq!(next, reopen(Some("/novel"), Some("/novel")));
        assert_eq!(startup_done(&next, true), reopen(Some("/novel"), None));
        assert_eq!(startup_done(&next, false), Reopen::default());
    }

    #[test]
    fn startup_with_nothing_to_reopen() {
        assert_eq!(
            startup(&Reopen::default(), |_| true),
            (None, Reopen::default())
        );
        let closed_state = closed(&opened(&Reopen::default(), "/novel"));
        assert_eq!(startup(&closed_state, |_| true).0, None);
    }

    #[test]
    fn a_missing_folder_is_said_once_and_forgotten() {
        let state = reopen(Some("/gone"), None);
        let (answer, next) = startup(&state, |p| p != "/gone");
        assert_eq!(answer, Some(("/gone".into(), StartupOutcome::Missing)));
        assert_eq!(next, Reopen::default());
        assert_eq!(startup(&next, |_| true).0, None);
    }

    #[test]
    fn an_unfinished_reopen_shows_welcome_next_time_and_never_loops() {
        let (first, next) = startup(&reopen(Some("/novel"), None), |_| true);
        assert_eq!(first.unwrap().1, StartupOutcome::Open);
        let (second, after) = startup(&next, |_| true);
        assert_eq!(second, Some(("/novel".into(), StartupOutcome::Crashed)));
        assert_eq!(after, Reopen::default());
        assert_eq!(startup(&after, |_| true).0, None);
    }

    #[test]
    fn the_reopens_own_open_keeps_the_mark_and_anything_after_it_clears_it() {
        assert_eq!(
            opened(&reopen(Some("/a"), Some("/a")), "/a"),
            reopen(Some("/a"), Some("/a"))
        );
        assert_eq!(
            opened(&reopen(Some("/a"), Some("/a")), "/b"),
            reopen(Some("/b"), None)
        );
        assert_eq!(closed(&reopen(Some("/a"), Some("/a"))), Reopen::default());
    }

    #[test]
    fn titles_come_from_the_recent_list_else_the_folder() {
        let list = touch(
            Vec::new(),
            "/home/me/Lantern",
            "The Lantern Ferry",
            UNIX_EPOCH,
        );
        assert_eq!(title_for(&list, "/home/me/Lantern"), "The Lantern Ferry");
        assert_eq!(title_for(&list, "/home/me/Other/"), "Other");
        assert_eq!(title_for(&list, "C:\\Users\\me\\Novel"), "Novel");
    }

    #[test]
    fn the_stored_state_reads_back_and_tolerates_missing_fields() {
        let state = reopen(Some("/novel"), Some("/novel"));
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(serde_json::from_value::<Reopen>(json).unwrap(), state);
        assert_eq!(
            serde_json::from_value::<Reopen>(serde_json::json!({})).unwrap(),
            Reopen::default()
        );
    }

    #[test]
    fn dead_entries_never_push_live_ones_out() {
        let mut list = touch(Vec::new(), "/real", "Novel", UNIX_EPOCH);
        for i in 0..MAX_RECENT * 2 {
            list = touch_live(list, &format!("/tmp/smoke-{i}"), "s", UNIX_EPOCH, |p| {
                !p.starts_with("/tmp/")
            });
        }
        assert!(list.iter().any(|r| r.path == "/real"), "{list:?}");
    }
}
