use std::collections::{BTreeMap, BTreeSet};

use crate::local::Hint;
use crate::model::{Class, Millis, Origin};

pub const PUSH_IDLE_MS: u64 = 10_000;
pub const PUSH_MAX_MS: u64 = 30_000;
pub const HINT_DELAY_MS: u64 = 1_200;
pub const LIST_EVERY_MS: u64 = 60_000;
pub const SCAN_EVERY_MS: u64 = 600_000;
pub const REP_HELD_AT: u32 = 3;

#[must_use]
pub fn class_of(path: &str) -> Class {
    let name = path.rsplit('/').next().unwrap_or(path);
    if path == "kalem.yaml" || path == "collections.yaml" || name == "_folder.yaml" {
        return Class::C0;
    }
    if name.ends_with(".md")
        && (path.starts_with("manuscript/")
            || path.starts_with("codex/")
            || path.starts_with("trash/"))
    {
        return Class::C0;
    }
    if path.starts_with("codex/boards/") && name.ends_with(".canvas") {
        return Class::C0;
    }
    if path.starts_with("research/") && (name.ends_with(".md") || name.ends_with(".markdown")) {
        return Class::C1;
    }
    if path.starts_with(".kalem/stats/") || path.starts_with(".kalem/revisions/") {
        return Class::C1;
    }
    Class::C2
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchedOrigin {
    Kalem,
    Other,
    Unknown,
}

impl From<Origin> for SchedOrigin {
    fn from(origin: Origin) -> Self {
        match origin {
            Origin::Kalem => Self::Kalem,
            Origin::Other => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DueFile {
    first_unsent: u64,
    last_change: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Repetition {
    count: u32,
    kalem: bool,
    other: bool,
    held: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Scheduler {
    due: BTreeMap<String, DueFile>,
    due_now: BTreeSet<String>,
    all_due: bool,
    rep: BTreeMap<String, Repetition>,
    hints: Vec<u64>,
    last_list: Option<u64>,
    last_scan: Option<u64>,
    hook_dead: bool,
    stale: BTreeMap<String, u32>,
    new_candidate: bool,
}

impl Scheduler {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn note_change(&mut self, now: Millis, path: &str, origin: SchedOrigin) {
        let at = now.as_u64();
        self.due
            .entry(path.to_owned())
            .and_modify(|due| due.last_change = at)
            .or_insert(DueFile {
                first_unsent: at,
                last_change: at,
            });
        let rep = self.rep.entry(path.to_owned()).or_default();
        match origin {
            SchedOrigin::Kalem => {
                rep.kalem = true;
                rep.held = false;
                rep.count = 0;
            }
            SchedOrigin::Other => {
                rep.other = true;
            }
            SchedOrigin::Unknown => {}
        }
    }

    pub(crate) fn pending_paths(&self) -> impl Iterator<Item = &String> {
        self.due.keys()
    }

    pub fn note_confirmed(&mut self, path: &str) {
        self.due.remove(path);
        if let Some(rep) = self.rep.get_mut(path) {
            rep.kalem = false;
            rep.other = false;
        }
    }

    pub fn note_settled(&mut self, path: &str) {
        self.due.remove(path);
        if let Some(rep) = self.rep.get_mut(path) {
            rep.kalem = false;
            rep.other = false;
        }
    }

    #[must_use]
    pub fn is_held(&self, path: &str) -> bool {
        self.rep.get(path).is_some_and(|rep| rep.held)
    }

    pub fn evaluate(&mut self, path: &str) -> bool {
        let rep = self.rep.entry(path.to_owned()).or_default();
        if rep.kalem {
            rep.count = 0;
            rep.other = false;
            rep.held = false;
            return false;
        }
        if rep.other {
            rep.count = rep.count.saturating_add(1);
            rep.other = false;
        }
        if rep.count >= REP_HELD_AT {
            rep.held = true;
        }
        rep.held
    }

    pub fn retry_release(&mut self) -> Vec<String> {
        let mut released = Vec::new();
        for (path, rep) in self.rep.iter_mut() {
            if rep.held {
                released.push(path.clone());
            }
            rep.held = false;
            rep.count = 0;
            rep.kalem = false;
            rep.other = false;
        }
        released
    }

    pub fn mark_due_now(&mut self, path: &str) {
        self.due_now.insert(path.to_owned());
    }

    #[must_use]
    pub fn held_paths(&self) -> BTreeSet<String> {
        self.rep
            .iter()
            .filter(|(_, rep)| rep.held)
            .map(|(path, _)| path.clone())
            .collect()
    }

    pub fn hint(&mut self, hint: &Hint) {
        match hint {
            Hint::SceneSwitch(path) => {
                self.due_now.insert(path.clone());
            }
            Hint::Hidden | Hint::Close => {
                self.all_due = true;
            }
            Hint::Open | Hint::Retry => {}
        }
    }

    pub fn consume_immediate(&mut self) {
        self.due_now.clear();
        self.all_due = false;
    }

    #[must_use]
    pub fn due_at(&self, path: &str) -> Option<u64> {
        if self.all_due || self.due_now.contains(path) {
            return Some(0);
        }
        self.due.get(path).map(|due| {
            due.last_change
                .saturating_add(PUSH_IDLE_MS)
                .min(due.first_unsent.saturating_add(PUSH_MAX_MS))
        })
    }

    #[must_use]
    pub fn due_paths(&self, now: Millis) -> Vec<String> {
        let at = now.as_u64();
        let mut out: Vec<(Class, u64, &str)> = Vec::new();
        if self.all_due {
            let mut paths: Vec<&str> = self.due.keys().map(String::as_str).collect();
            paths.extend(self.due_now.iter().map(String::as_str));
            paths.sort_unstable();
            paths.dedup();
            for path in paths {
                out.push((class_of(path), 0, path));
            }
        } else {
            for (path, due) in &self.due {
                let due_at = due
                    .last_change
                    .saturating_add(PUSH_IDLE_MS)
                    .min(due.first_unsent.saturating_add(PUSH_MAX_MS));
                if self.due_now.contains(path) || due_at <= at {
                    out.push((class_of(path), due_at.min(at), path.as_str()));
                }
            }
            for path in &self.due_now {
                if !self.due.contains_key(path) {
                    out.push((class_of(path), 0, path.as_str()));
                }
            }
        }
        out.sort();
        out.into_iter()
            .map(|(_, _, path)| path.to_owned())
            .collect()
    }

    pub fn remote_moved(&mut self, now: Millis) {
        self.hints.push(now.as_u64());
    }

    #[must_use]
    pub fn hint_pending(&self) -> bool {
        !self.hints.is_empty()
    }

    #[must_use]
    pub fn fetch_due(&self, now: Millis, hosted: bool) -> bool {
        let at = now.as_u64();
        if hosted {
            self.hints
                .iter()
                .any(|hint| hint.saturating_add(HINT_DELAY_MS) <= at)
        } else {
            self.last_list
                .is_none_or(|last| last.saturating_add(LIST_EVERY_MS) <= at)
        }
    }

    pub fn fetch_started(&mut self, now: Millis, hosted: bool) {
        let at = now.as_u64();
        if hosted {
            let horizon = at.saturating_sub(HINT_DELAY_MS);
            self.hints.retain(|hint| *hint > horizon);
        } else {
            self.last_list = Some(at);
        }
    }

    #[must_use]
    pub fn next_fetch(&self, hosted: bool) -> Option<u64> {
        if hosted {
            self.hints
                .iter()
                .map(|hint| hint.saturating_add(HINT_DELAY_MS))
                .min()
        } else {
            self.last_list
                .map(|last| last.saturating_add(LIST_EVERY_MS))
        }
    }

    #[must_use]
    pub fn scan_cadence_due(&self, now: Millis) -> bool {
        self.last_scan
            .is_some_and(|last| last.saturating_add(SCAN_EVERY_MS) <= now.as_u64())
    }

    #[must_use]
    pub fn scan_due(&self, now: Millis) -> bool {
        if self.hook_dead || self.new_candidate {
            return true;
        }
        if self.stale.values().any(|count| *count >= 2) {
            return true;
        }
        self.last_scan
            .is_none_or(|last| last.saturating_add(SCAN_EVERY_MS) <= now.as_u64())
    }

    pub fn scan_started(&mut self, now: Millis) {
        self.last_scan = Some(now.as_u64());
        self.hook_dead = false;
        self.new_candidate = false;
    }

    pub fn note_hook_dead(&mut self) {
        self.hook_dead = true;
    }

    pub(crate) fn hook_died_since_scan(&self) -> bool {
        self.hook_dead
    }

    pub fn note_stale(&mut self, path: &str) -> bool {
        let count = self.stale.entry(path.to_owned()).or_insert(0);
        *count = count.saturating_add(1);
        *count >= 2
    }

    pub fn consume_stale(&mut self) {
        for count in self.stale.values_mut() {
            if *count >= 2 {
                *count = 1;
            }
        }
    }

    pub fn note_done(&mut self, path: &str) {
        self.stale.remove(path);
    }

    pub fn arm_new_candidate(&mut self) {
        self.new_candidate = true;
    }

    #[must_use]
    pub fn next_wake(&self, now: Millis, hosted: bool) -> Option<Millis> {
        let at_now = now.as_u64();
        let mut at: Option<u64> = None;
        let mut take = |time: u64| {
            at = Some(at.map_or(time, |best| best.min(time)));
        };
        for path in self.due.keys() {
            if let Some(due) = self.due_at(path) {
                take(due);
            }
        }
        if self.all_due || !self.due_now.is_empty() {
            take(at_now);
        }
        if self.fetch_due(now, hosted) {
            take(at_now);
        } else if let Some(fetch) = self.next_fetch(hosted) {
            take(fetch);
        }
        if self.scan_due(now) {
            take(at_now);
        } else if let Some(last) = self.last_scan {
            take(last.saturating_add(SCAN_EVERY_MS));
        }
        at.map(Millis::from_u64)
    }

    #[must_use]
    pub fn next_push_wake(&self, now: Millis, actionable: impl Fn(&str) -> bool) -> Option<Millis> {
        let at_now = now.as_u64();
        let mut at: Option<u64> = None;
        let mut take = |time: u64| {
            at = Some(at.map_or(time, |best| best.min(time)));
        };
        if self.all_due {
            let mut paths: Vec<&str> = self.due.keys().map(String::as_str).collect();
            paths.extend(self.due_now.iter().map(String::as_str));
            paths.sort_unstable();
            paths.dedup();
            if paths.iter().any(|path| actionable(path)) {
                take(at_now);
            }
        } else {
            for path in self.due.keys() {
                if !actionable(path) {
                    continue;
                }
                if let Some(due) = self.due_at(path) {
                    take(due);
                }
            }
            for path in &self.due_now {
                if self.due.contains_key(path) || !actionable(path) {
                    continue;
                }
                take(at_now);
            }
        }
        at.map(Millis::from_u64)
    }

    #[must_use]
    pub fn next_scan_wake(&self, now: Millis) -> Option<Millis> {
        if self.scan_due(now) {
            Some(now)
        } else {
            self.last_scan
                .map(|last| Millis::from_u64(last.saturating_add(SCAN_EVERY_MS)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> Millis {
        Millis::from_u64(ms)
    }

    #[test]
    fn push_due_is_the_earlier_of_10s_and_30s() {
        let mut sched = Scheduler::new();
        sched.note_change(at(0), "manuscript/a.md", SchedOrigin::Kalem);
        assert_eq!(sched.due_at("manuscript/a.md"), Some(10_000));
        assert!(sched.due_paths(at(9_999)).is_empty(), "not yet due");
        assert_eq!(
            sched.due_paths(at(10_000)),
            vec!["manuscript/a.md"],
            "due at 10 s"
        );
        for tick in [11_000, 20_000, 25_000, 29_000] {
            sched.note_change(at(tick), "manuscript/a.md", SchedOrigin::Other);
        }
        assert_eq!(sched.due_at("manuscript/a.md"), Some(30_000));
        assert_eq!(
            sched.due_paths(at(30_000)),
            vec!["manuscript/a.md"],
            "due at 30 s"
        );
        sched.note_confirmed("manuscript/a.md");
        assert_eq!(sched.due_at("manuscript/a.md"), None);
    }

    #[test]
    fn hints_make_paths_due_now() {
        let mut sched = Scheduler::new();
        sched.note_change(at(100_000), "manuscript/a.md", SchedOrigin::Kalem);
        sched.note_change(at(100_000), "manuscript/b.md", SchedOrigin::Kalem);
        assert!(sched.due_paths(at(100_000)).is_empty(), "nothing due yet");
        sched.hint(&Hint::SceneSwitch("manuscript/b.md".to_owned()));
        assert_eq!(sched.due_paths(at(100_000)), vec!["manuscript/b.md"]);
        sched.consume_immediate();
        assert!(sched.due_paths(at(100_000)).is_empty(), "consumed");
        sched.hint(&Hint::Hidden);
        assert_eq!(sched.due_paths(at(100_000)).len(), 2, "all due");
        sched.consume_immediate();
        sched.hint(&Hint::Close);
        assert_eq!(sched.due_paths(at(100_000)).len(), 2, "all due");
    }

    #[test]
    fn pushes_go_by_class_due_and_path() {
        let mut sched = Scheduler::new();
        sched.note_change(at(0), "research/z.md", SchedOrigin::Kalem);
        sched.note_change(at(0), "manuscript/z.md", SchedOrigin::Kalem);
        sched.note_change(at(0), "manuscript/a.md", SchedOrigin::Kalem);
        assert_eq!(
            sched.due_paths(at(10_000)),
            vec!["manuscript/a.md", "manuscript/z.md", "research/z.md"],
            "class 0 before class 1, then by path"
        );
    }

    #[test]
    fn classes_follow_the_table() {
        assert_eq!(class_of("manuscript/scene.md"), Class::C0);
        assert_eq!(class_of("codex/characters/a.md"), Class::C0);
        assert_eq!(class_of("codex/boards/main.canvas"), Class::C0);
        assert_eq!(class_of("trash/a.md"), Class::C0);
        assert_eq!(class_of("manuscript/_folder.yaml"), Class::C0);
        assert_eq!(class_of("kalem.yaml"), Class::C0);
        assert_eq!(class_of("collections.yaml"), Class::C0);
        assert_eq!(class_of("research/note.md"), Class::C1);
        assert_eq!(class_of("research/note.markdown"), Class::C1);
        assert_eq!(class_of(".kalem/stats/day.csv"), Class::C1);
        assert_eq!(class_of(".kalem/revisions/a.json"), Class::C1);
        assert_eq!(class_of("_assets/pic.png"), Class::C2);
        assert_eq!(class_of("research/paper.pdf"), Class::C2);
        assert_eq!(class_of("research/sketch.canvas"), Class::C2);
        assert_eq!(class_of(".kalem/ai/draft.md"), Class::C2);
    }

    #[test]
    fn each_hint_arms_a_fetch_1_2s_later() {
        let mut sched = Scheduler::new();
        sched.remote_moved(at(0));
        sched.remote_moved(at(1_050));
        assert!(!sched.fetch_due(at(1_199), true), "no fetch before 1.2 s");
        assert!(sched.fetch_due(at(1_200), true), "the first hint is due");
        sched.fetch_started(at(1_200), true);
        assert!(!sched.fetch_due(at(1_200), true), "answered hints rest");
        assert_eq!(sched.next_fetch(true), Some(2_250));
        assert!(sched.fetch_due(at(2_250), true), "the second hint is due");
        sched.fetch_started(at(2_250), true);
        assert!(!sched.fetch_due(at(100_000), true), "nothing pending");
        assert_eq!(sched.next_fetch(true), None);
    }

    #[test]
    fn list_only_lists_every_60s() {
        let mut sched = Scheduler::new();
        assert!(sched.fetch_due(at(0), false), "the first fetch is due");
        sched.fetch_started(at(5_000), false);
        assert!(!sched.fetch_due(at(64_999), false), "not yet");
        assert!(sched.fetch_due(at(65_000), false), "due at 60 s");
        assert_eq!(sched.next_fetch(false), Some(65_000));
    }

    #[test]
    fn the_third_other_change_is_held() {
        let mut sched = Scheduler::new();
        let path = "manuscript/a.md";
        for round in 0..3 {
            sched.note_change(at(round * 31_000), path, SchedOrigin::Other);
            assert!(
                sched
                    .due_paths(at(round * 31_000 + 10_000))
                    .contains(&path.to_owned())
            );
            let held = sched.evaluate(path);
            assert_eq!(held, round == 2, "round {round} holds only the third");
            if !held {
                sched.note_confirmed(path);
            }
        }
        assert!(sched.is_held(path), "held after the third");
        sched.note_change(at(100_000), path, SchedOrigin::Other);
        assert!(sched.evaluate(path), "stays held");
    }

    #[test]
    fn a_command_write_releases_and_resets() {
        let mut sched = Scheduler::new();
        let path = "manuscript/a.md";
        for round in 0..3 {
            sched.note_change(at(round * 31_000), path, SchedOrigin::Other);
            let held = sched.evaluate(path);
            if !held {
                sched.note_confirmed(path);
            }
        }
        assert!(sched.is_held(path), "held first");
        sched.note_change(at(100_000), path, SchedOrigin::Kalem);
        assert!(!sched.is_held(path), "a command releases");
        assert!(!sched.evaluate(path), "and resets the count");
        sched.note_confirmed(path);
        for round in 0..2 {
            sched.note_change(at(200_000 + round * 31_000), path, SchedOrigin::Other);
            assert!(!sched.evaluate(path), "round {round} pushes");
            sched.note_confirmed(path);
        }
        sched.note_change(at(300_000), path, SchedOrigin::Other);
        assert!(sched.evaluate(path), "held again on the third");
    }

    #[test]
    fn unknown_leaves_the_count_and_retry_releases() {
        let mut sched = Scheduler::new();
        let path = "manuscript/a.md";
        sched.note_change(at(0), path, SchedOrigin::Other);
        assert!(!sched.evaluate(path), "one Other pushes");
        sched.note_confirmed(path);
        sched.note_change(at(31_000), path, SchedOrigin::Unknown);
        assert!(!sched.evaluate(path), "Unknown pushes");
        sched.note_change(at(62_000), path, SchedOrigin::Other);
        assert!(!sched.evaluate(path), "still the second Other");
        sched.note_confirmed(path);
        sched.note_change(at(93_000), path, SchedOrigin::Other);
        assert!(sched.evaluate(path), "the third Other holds");
        sched.retry_release();
        assert!(!sched.is_held(path), "Retry releases");
        sched.note_change(at(124_000), path, SchedOrigin::Other);
        assert!(!sched.evaluate(path), "counts from zero");
    }

    #[test]
    fn rescans_run_at_cadence_and_on_triggers() {
        let mut sched = Scheduler::new();
        assert!(sched.scan_due(at(0)), "the first scan is due");
        sched.scan_started(at(0));
        assert!(!sched.scan_due(at(599_999)), "not yet");
        assert!(sched.scan_due(at(600_000)), "due every 10 minutes");
        sched.scan_started(at(600_000));
        sched.note_hook_dead();
        assert!(sched.scan_due(at(600_001)), "HookDead rescans");
        sched.scan_started(at(600_001));
        assert!(!sched.scan_due(at(600_002)), "consumed");
        assert!(!sched.note_stale("manuscript/a.md"), "one stale waits");
        assert!(!sched.scan_due(at(600_002)), "one stale rescans nothing");
        assert!(sched.note_stale("manuscript/a.md"), "two force it");
        assert!(sched.scan_due(at(600_002)), "two stales rescan");
        sched.note_done("manuscript/a.md");
        sched.arm_new_candidate();
        assert!(sched.scan_due(at(600_003)), "a new candidate rescans");
        sched.scan_started(at(600_003));
        assert!(!sched.scan_due(at(600_004)), "standing arms nothing");
    }

    #[test]
    fn a_round_consumes_the_stale_trigger_it_runs_for() {
        let mut sched = Scheduler::new();
        sched.scan_started(at(0));
        sched.note_stale("manuscript/a.md");
        sched.note_stale("manuscript/a.md");
        assert!(sched.scan_due(at(1)), "two stales force a rescan");
        sched.consume_stale();
        sched.scan_started(at(1));
        assert!(!sched.scan_due(at(2)), "the round consumed the trigger");
        assert!(
            !sched.scan_due(at(599_999)),
            "an untouched row arms nothing before the cadence"
        );
        assert!(sched.note_stale("manuscript/a.md"), "the streak stands");
        assert!(sched.scan_due(at(3)), "one more stale forces it again");
        sched.note_done("manuscript/a.md");
        assert!(!sched.scan_due(at(4)), "a clean apply ends the row");
    }

    #[test]
    fn next_wake_is_the_earliest_armed_time() {
        let mut sched = Scheduler::new();
        sched.note_change(at(100_000), "manuscript/a.md", SchedOrigin::Kalem);
        sched.scan_started(at(100_000));
        sched.fetch_started(at(100_000), false);
        assert_eq!(sched.next_wake(at(100_000), false), Some(at(110_000)));
        sched.note_confirmed("manuscript/a.md");
        assert_eq!(sched.next_wake(at(100_000), false), Some(at(160_000)));
        assert_eq!(sched.next_wake(at(200_000), false), Some(at(200_000)));
    }
}
