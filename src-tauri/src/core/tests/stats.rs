use std::sync::{Arc, Mutex};

use chrono::{DateTime, FixedOffset};

use super::*;
use crate::core::Error;
use crate::core::model::{CountUnit, Counts, SessionMode, Targets, WriteResult};
use crate::core::stats::CSV_HEADER;

const STASIUN: &str = "k7f3q2xd";
const ROOFTOP: &str = "r8w1n0te";
const DEVICE: &str = "desk-7f3a";
const CSV: &str = ".kalem/stats/desk-7f3a.csv";

#[derive(Clone)]
struct TestClock(Arc<Mutex<DateTime<FixedOffset>>>);

impl TestClock {
    fn new(at: &str) -> Self {
        TestClock(Arc::new(Mutex::new(t(at))))
    }
    fn set(&self, at: &str) {
        *self.0.lock().unwrap() = t(at);
    }
}

fn t(at: &str) -> DateTime<FixedOffset> {
    DateTime::parse_from_rfc3339(at).unwrap()
}

fn open_at(at: &str) -> (tempfile::TempDir, PathBuf, Project, TestClock) {
    let (tmp, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let clock = TestClock::new(at);
    let c = clock.clone();
    p.set_clock(Arc::new(move || *c.0.lock().unwrap()));
    p.set_device(DEVICE);
    (tmp, root, p, clock)
}

fn append(p: &mut Project, id: &str, extra: &str) -> Counts {
    let d = p.doc_read(id).unwrap();
    match p
        .doc_write(id, &format!("{}{extra}", d.body), &d.hash)
        .unwrap()
    {
        WriteResult::Written { counts, .. } => counts,
        other => panic!("{other:?}"),
    }
}

fn replace(p: &mut Project, id: &str, from: &str, to: &str) {
    let d = p.doc_read(id).unwrap();
    let r = p
        .doc_write(id, &d.body.replacen(from, to, 1), &d.hash)
        .unwrap();
    assert!(matches!(r, WriteResult::Written { .. }), "{r:?}");
}

fn csv(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join(CSV)).ok()
}

#[test]
fn rows_flush_on_a_minute_change_and_on_close() {
    let (_t, root, mut p, clock) = open_at("2026-10-22T21:13:00+07:00");
    clock.set("2026-10-22T21:14:05+07:00");
    append(&mut p, STASIUN, "Satu dua.\n");
    clock.set("2026-10-22T21:14:40+07:00");
    append(&mut p, STASIUN, "Tiga.\n");
    append(&mut p, ROOFTOP, "Four five six.\n");
    assert_eq!(csv(&root), None, "nothing flushed within the minute");

    clock.set("2026-10-22T21:15:02+07:00");
    append(&mut p, STASIUN, "Empat.\n");
    assert_eq!(
        csv(&root).unwrap(),
        format!(
            "{CSV_HEADER}2026-10-22T21:14:00+07:00,{STASIUN},13,3\n2026-10-22T21:14:00+07:00,{ROOFTOP},12,3\n"
        )
    );
    p.close().unwrap();
    assert_eq!(
        csv(&root).unwrap().lines().last().unwrap(),
        format!("2026-10-22T21:15:00+07:00,{STASIUN},6,1")
    );
}

#[test]
fn closing_a_project_whose_folder_is_gone_writes_no_stats_and_recreates_nothing() {
    let (_t, root, mut p, clock) = open_at("2026-10-22T21:13:00+07:00");
    clock.set("2026-10-22T21:14:05+07:00");
    append(&mut p, STASIUN, "Satu dua.\n");
    std::fs::remove_dir_all(&root).unwrap();
    let _ = p.close();
    assert!(!root.exists(), "the gone project folder was recreated");
}

#[test]
fn zero_deltas_external_edits_trash_and_restore_add_no_rows() {
    let (_t, root, mut p, clock) = open_at("2026-10-22T09:00:00+07:00");
    replace(&mut p, STASIUN, "Kai.", "Kai!");
    clock.set("2026-10-22T09:01:00+07:00");
    let path = root.join("manuscript/kedatangan/stasiun.md");
    let text = std::fs::read_to_string(&path).unwrap() + "\nTambahan dari luar.\n";
    std::fs::write(&path, text).unwrap();
    p.handle_fs_events(&[path]);
    p.node_trash(ROOFTOP).unwrap();
    p.node_restore(ROOFTOP).unwrap();
    clock.set("2026-10-22T09:02:00+07:00");
    let s = p.session_status(SessionMode::AppOpened).unwrap();
    assert_eq!(s.session, Counts::default());
    p.close().unwrap();
    assert_eq!(csv(&root), None);
}

#[test]
fn no_device_writes_no_csv() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    append(&mut p, STASIUN, "Kata kata.\n");
    p.close().unwrap();
    assert!(!root.join(".kalem/stats").exists());
}

#[test]
fn session_since_app_opened_is_net_and_never_negative() {
    let (_t, _root, mut p, clock) = open_at("2026-10-22T21:00:00+07:00");
    clock.set("2026-10-22T21:05:00+07:00");
    append(&mut p, STASIUN, "Satu dua tiga.\n");
    let s = p.session_status(SessionMode::AppOpened).unwrap();
    assert_eq!(
        s.session,
        Counts {
            words: 3,
            chars: 12
        }
    );
    assert_eq!(s.since, "2026-10-22T21:00:00+07:00");
    assert_eq!(s.mode, SessionMode::AppOpened);
    assert_eq!(s.project, p.binder_tree().unwrap().manuscript.counts);

    let d = p.doc_read(STASIUN).unwrap();
    p.doc_write(STASIUN, "", &d.hash).unwrap();
    let s = p.session_status(SessionMode::AppOpened).unwrap();
    assert_eq!(s.session, Counts::default());
    assert_eq!(s.project, p.binder_tree().unwrap().manuscript.counts);
}

#[test]
fn session_since_midnight_reads_the_csv_and_crosses_midnight() {
    let (_t, root, mut p, clock) = open_at("2026-10-21T23:58:00+07:00");
    std::fs::create_dir_all(root.join(".kalem/stats")).unwrap();
    std::fs::write(
        root.join(CSV),
        format!(
            "{CSV_HEADER}2026-10-21T08:00:00+07:00,{STASIUN},50,10\n2026-10-22T00:00:00+07:00,old,999,999\n"
        ),
    )
    .unwrap();
    std::fs::write(
        root.join(".kalem/stats/laptop-q2xd.csv"),
        format!("{CSV_HEADER}2026-10-21T09:00:00+07:00,{STASIUN},70,7\n"),
    )
    .unwrap();

    clock.set("2026-10-21T23:59:10+07:00");
    append(&mut p, STASIUN, "Satu dua.\n");
    let s = p.session_status(SessionMode::Midnight).unwrap();
    assert_eq!(s.since, "2026-10-21T00:00:00+07:00");
    assert_eq!(
        s.session,
        Counts {
            words: 12,
            chars: 58
        },
        "this device's rows of today (not tomorrow's) plus pending"
    );

    clock.set("2026-10-22T00:00:30+07:00");
    append(&mut p, STASIUN, "Tiga.\n");
    let s = p.session_status(SessionMode::Midnight).unwrap();
    assert_eq!(s.since, "2026-10-22T00:00:00+07:00");
    assert_eq!(
        s.session,
        Counts {
            words: 1000,
            chars: 1004
        },
        "a new day: the stray 00:00 row plus the pending one"
    );
    let all = p.session_status(SessionMode::AppOpened).unwrap();
    assert_eq!(
        all.session,
        Counts {
            words: 3,
            chars: 13
        }
    );
    assert_eq!(all.since, "2026-10-21T23:58:00+07:00");
    assert!(
        csv(&root)
            .unwrap()
            .contains(&format!("2026-10-21T23:59:00+07:00,{STASIUN},8,2\n"))
    );
}

#[test]
fn targets_set_rewrites_only_the_targets_line() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let before = files(&root);
    let targets = Targets {
        project: Some(120000),
        session: None,
        unit: CountUnit::Chars,
    };
    let info = p.targets_set(&targets).unwrap();
    assert_eq!(info.targets, targets);
    assert_eq!(p.snapshot().unwrap().project.targets, targets);
    let after = files(&root);
    assert_eq!(changed(&before, &after), ["~kalem.yaml"]);
    assert_eq!(
        changed_lines(&before["kalem.yaml"], &after["kalem.yaml"]).unwrap(),
        [(
            "targets: {project: 90000, session: 1000, unit: words}".into(),
            "targets: {project: 120000, session: null, unit: chars}".into()
        )]
    );
    assert!(p.handle_fs_events(&[root.join("kalem.yaml")]).is_empty());

    for bad in [
        Targets {
            project: Some(0),
            ..targets.clone()
        },
        Targets {
            session: Some(0),
            ..targets.clone()
        },
    ] {
        assert!(matches!(p.targets_set(&bad), Err(Error::Invalid(_))));
    }
    assert_eq!(files(&root), after, "a rejected target writes nothing");
}

#[test]
fn targets_set_keeps_comments_unknown_keys_and_order() {
    let targets = Targets {
        project: Some(50000),
        session: Some(1000),
        unit: CountUnit::Words,
    };
    let rest = "labels: [scene, chapter] # mine\nstatuses: [todo, draft]\nzeta: 1\nplotlines:\n  - { id: main }\n";
    let cases = [
        (
            "targets: { project: 90000, session: 1000, unit: words, deadline: 2026-12-01 }   # NaNoWriMo\n",
            "targets: {project: 50000, session: 1000, unit: words, deadline: \"2026-12-01\"}   # NaNoWriMo\n",
        ),
        (
            "targets: # words | chars\n  project: 90000\n  unit: words\n",
            "targets: {project: 50000, session: 1000, unit: words} # words | chars\n",
        ),
        (
            "",
            "targets: {project: 50000, session: 1000, unit: words}\n",
        ),
    ];
    for (old, new) in cases {
        let (_t, root) = copy_fixture("en-id");
        let head = "# my novel config\nformat: 1\nid: p3x8c1qe\ntitle: Bintang Jatuh\nlang: id\n";
        std::fs::write(root.join("kalem.yaml"), format!("{head}{old}{rest}")).unwrap();
        let mut p = open(&root);
        p.targets_set(&targets).unwrap();
        let after = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
        assert_eq!(after, format!("{head}{new}{rest}"), "from {old:?}");
        assert_eq!(p.snapshot().unwrap().project.targets, targets);
    }
}

#[test]
fn a_failed_append_keeps_its_rows() {
    use crate::core::fs::fault::FaultFs;
    use std::sync::atomic::Ordering;
    let (_t, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let mut p = open_with(fs.clone(), &root);
    let clock = TestClock::new("2026-10-22T21:14:05+07:00");
    let c = clock.clone();
    p.set_clock(Arc::new(move || *c.0.lock().unwrap()));
    p.set_device(DEVICE);
    append(&mut p, STASIUN, "Satu dua.\n");
    clock.set("2026-10-22T21:15:00+07:00");
    fs.fail_appends.store(1, Ordering::SeqCst);
    append(&mut p, ROOFTOP, "Four five six.\n");
    assert_eq!(csv(&root), None);
    let today = p.session_status(SessionMode::Midnight).unwrap().session;
    assert_eq!(
        today,
        Counts {
            words: 5,
            chars: 20
        }
    );
    clock.set("2026-10-22T21:16:00+07:00");
    append(&mut p, STASIUN, "Tiga.\n");
    assert_eq!(
        csv(&root).unwrap(),
        format!(
            "{CSV_HEADER}2026-10-22T21:14:00+07:00,{STASIUN},8,2\n2026-10-22T21:15:00+07:00,{ROOFTOP},12,3\n"
        )
    );
    assert_eq!(
        p.session_status(SessionMode::Midnight)
            .unwrap()
            .session
            .words,
        6
    );
    fs.fail_appends.store(1, Ordering::SeqCst);
    drop(p);
    assert!(
        csv(&root)
            .unwrap()
            .ends_with(&format!("2026-10-22T21:16:00+07:00,{STASIUN},5,1\n"))
    );
}

#[test]
fn a_torn_or_empty_csv_is_repaired_before_appending() {
    for (old, fixed) in [
        ("", CSV_HEADER.to_string()),
        (
            "ts,doc_id,delta_chars,delta_words\n2026-10-22T20:00:00+07:00,a,1",
            "ts,doc_id,delta_chars,delta_words\n2026-10-22T20:00:00+07:00,a,1\n".to_string(),
        ),
    ] {
        let (_t, root, mut p, clock) = open_at("2026-10-22T21:14:05+07:00");
        std::fs::create_dir_all(root.join(".kalem/stats")).unwrap();
        std::fs::write(root.join(CSV), old).unwrap();
        append(&mut p, STASIUN, "Satu dua.\n");
        clock.set("2026-10-22T21:15:00+07:00");
        append(&mut p, STASIUN, "x");
        let text = csv(&root).unwrap();
        assert_eq!(
            text,
            format!("{fixed}2026-10-22T21:14:00+07:00,{STASIUN},8,2\n"),
            "from {old:?}"
        );
        let row_count = text
            .lines()
            .filter_map(crate::core::stats::Row::parse)
            .count();
        assert_eq!(row_count, 1);
    }
}

fn stats_contract() -> serde_json::Value {
    let text = std::fs::read_to_string(fixture_dir("contract/stats.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn every_stats_series_case_matches() {
    let c = stats_contract();
    for case in c["cases"].as_array().unwrap() {
        let (_t, root, p, _clock) = open_at(case["now"].as_str().unwrap());
        let dir = root.join(".kalem/stats");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in case["csv"].as_object().unwrap() {
            std::fs::write(dir.join(name), text.as_str().unwrap()).unwrap();
        }
        let got = p
            .stats_series(case["days"].as_u64().unwrap() as u32)
            .unwrap();
        assert_eq!(
            serde_json::to_value(got).unwrap(),
            case["expect"],
            "{}",
            case["name"]
        );
    }
    let (_t, _root, p, _clock) = open_at("2026-10-22T21:14:00+07:00");
    for days in c["invalid_days"].as_array().unwrap() {
        let err = p.stats_series(days.as_u64().unwrap() as u32).unwrap_err();
        assert_eq!(kind_of(err), "invalid", "{days}");
    }
}

#[test]
fn stats_series_includes_this_devices_pending_rows() {
    let (_t, root, mut p, clock) = open_at("2026-10-22T21:14:10+07:00");
    let before = crate::core::counts::count(&p.doc_read(STASIUN).unwrap().body);
    let after = append(&mut p, STASIUN, " Kereta datang lagi.");
    assert_eq!(csv(&root), None, "the row is still pending");
    let s = p.stats_series(2).unwrap();
    assert_eq!(s.today, "2026-10-22");
    assert_eq!(s.days[1].words, after.words as i32 - before.words as i32);
    assert_eq!(s.days[1].chars, after.chars as i32 - before.chars as i32);
    assert!(s.days[1].words > 0 && s.days[1].chars > 0);
    assert_eq!(s.streak.current, 1);
    assert_eq!(s.devices, 0);
    clock.set("2026-10-22T21:16:00+07:00");
    let before = s.days[1].clone();
    let r0 = crate::core::counts::count(&p.doc_read(ROOFTOP).unwrap().body);
    let r1 = append(&mut p, ROOFTOP, " Lagi.");
    assert!(csv(&root).is_some());
    let s = p.stats_series(2).unwrap();
    assert_eq!(s.devices, 1);
    assert_eq!(
        s.days[1].words,
        before.words + r1.words as i32 - r0.words as i32
    );
    assert_eq!(
        s.days[1].chars,
        before.chars + r1.chars as i32 - r0.chars as i32
    );
}
