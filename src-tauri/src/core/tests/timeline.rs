use std::path::Path;

use super::*;
use crate::core::calendar::{CalendarConfig, CalendarSystem, presets};
use crate::core::model::{Alias, CodexKind};
use crate::core::timeline::{
    ContinuityKind, TimelineCodexPatch, TimelineEvent, TimelineEventPatch, TimelineScenePatch,
    TimelineSource,
};

const STASIUN: &str = "manuscript/kedatangan/stasiun.md";
const ROOFTOP: &str = "manuscript/kedatangan/rooftop.md";

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn set_when(
    p: &mut Project,
    id: &str,
    when: Option<&str>,
) -> crate::core::timeline::TimelineSnapshot {
    p.timeline_scene_set(
        id,
        &TimelineScenePatch {
            when: Some(when.map(str::to_string)),
            ..Default::default()
        },
    )
    .unwrap()
}

fn alias(text: &str) -> Alias {
    Alias {
        text: text.into(),
        case: Default::default(),
        disabled: false,
    }
}

fn event(title: &str, when: &str) -> TimelineEvent {
    TimelineEvent {
        title: title.into(),
        when: when.into(),
        ..Default::default()
    }
}

#[test]
fn old_books_keep_their_story_order_and_list_undated_scenes() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let snap = p.timeline_snapshot().unwrap();
    let stasiun = snap.items.iter().find(|i| i.id == "k7f3q2xd").unwrap();
    assert!(stasiun.derived);
    assert_eq!(stasiun.when, "1998-07-14T22");
    assert_eq!(stasiun.display, "14 Jul 1998, 22:00");
    assert_eq!(stasiun.plotlines, ["main", "kai-letters"]);
    assert!(snap.unscheduled.iter().any(|u| u.id == "r8w1n0te"));
    assert_eq!(snap.counts.scenes, 1);
    assert_eq!(snap.counts.unscheduled as usize, snap.unscheduled.len());
    assert!(!snap.years.is_empty());
    assert!(snap.months.iter().any(|m| m.label == "Jul"));
    let place = stasiun.manuscript.unwrap();
    assert_eq!((place.chapter, place.scene), (1, 1));
    assert!(snap.warnings.is_empty(), "{:?}", snap.warnings);
}

#[test]
fn setting_when_syncs_story_date_and_sort_without_touching_the_body() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let before = read(&root, STASIUN);
    let snap = set_when(&mut p, "k7f3q2xd", Some("15 Jul 1998, 06:30"));
    let after = read(&root, STASIUN);
    assert!(
        after.contains("  when: 1998-07-15T06:30\n")
            || after.contains("  when: \"1998-07-15T06:30\"\n"),
        "{after}"
    );
    assert!(
        after.contains("story_date: 15 Jul 1998, 06:30")
            || after.contains("story_date: \"15 Jul 1998, 06:30\""),
        "{after}"
    );
    assert!(
        after.contains("story_sort: 1998-07-15T06:30")
            || after.contains("story_sort: \"1998-07-15T06:30\""),
        "{after}"
    );
    let body = |s: &str| s.split("\n---\n").nth(1).unwrap().to_string();
    assert_eq!(body(&before), body(&after));
    assert!(after.contains("location: Stasiun Gambir"));
    assert!(after.contains("keywords: [malam, hujan]"));
    let item = snap.items.iter().find(|i| i.id == "k7f3q2xd").unwrap();
    assert!(!item.derived);
    assert_eq!(item.when, "1998-07-15T06:30");
    let meta = p.snapshot().unwrap().tree;
    let node = by_id(&meta, "k7f3q2xd");
    assert_eq!(node.meta["story_sort"], "1998-07-15T06:30");

    let snap = set_when(&mut p, "r8w1n0te", Some("~1998"));
    let roof = read(&root, ROOFTOP);
    assert!(
        roof.contains("when: ~1998") || roof.contains("when: \"~1998\""),
        "{roof}"
    );
    assert!(
        roof.contains("story_date: c. 1998") || roof.contains("story_date: \"c. 1998\""),
        "{roof}"
    );
    assert!(snap.unscheduled.iter().all(|u| u.id != "r8w1n0te"));

    let snap = set_when(&mut p, "k7f3q2xd", None);
    let cleared = read(&root, STASIUN);
    for k in ["when:", "story_date:", "story_sort:"] {
        assert!(!cleared.contains(k), "{k} left in {cleared}");
    }
    assert!(snap.unscheduled.iter().any(|u| u.id == "k7f3q2xd"));
    assert_eq!(body(&cleared), body(&before));
}

#[test]
fn scene_patch_rejects_bad_input_and_non_scenes() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let bad = p.timeline_scene_set(
        "k7f3q2xd",
        &TimelineScenePatch {
            when: Some(Some("31 Feb 1998".into())),
            ..Default::default()
        },
    );
    assert!(bad.is_err());
    let backwards = p.timeline_scene_set(
        "k7f3q2xd",
        &TimelineScenePatch {
            when: Some(Some("1998-07-14".into())),
            when_end: Some(Some("1998-07-13".into())),
            ..Default::default()
        },
    );
    assert!(backwards.is_err());
    let folder = p.snapshot().unwrap().tree.manuscript.children[0].id.clone();
    assert!(
        p.timeline_scene_set(&folder, &TimelineScenePatch::default())
            .is_err()
    );
}

#[test]
fn calendars_are_written_in_place_and_removed_cleanly() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let original = read(&root, "kalem.yaml");
    let aster = presets()
        .into_iter()
        .find(|c| c.name == "Reckoning of Aster")
        .unwrap();
    let custom = CalendarConfig {
        system: CalendarSystem::Custom,
        anchor: None,
        custom: Some(aster),
    };
    let japanese = CalendarConfig {
        system: CalendarSystem::Japanese,
        ..Default::default()
    };
    let snap = p.timeline_calendar_set(&custom, Some(&japanese)).unwrap();
    let yaml = read(&root, "kalem.yaml");
    assert!(
        yaml.starts_with(&original),
        "existing lines stay byte-identical:\n{yaml}"
    );
    assert!(yaml.contains("\ncalendar:\n  system: custom\n"), "{yaml}");
    assert!(
        yaml.contains("\nsecondary_calendar:\n  system: japanese\n"),
        "{yaml}"
    );
    assert!(yaml.contains("Frostmoon"));
    assert_eq!(snap.calendar.system, CalendarSystem::Custom);
    let item = snap.items.iter().find(|i| i.id == "k7f3q2xd").unwrap();
    assert!(item.display.ends_with(" AR, 22:00"), "{}", item.display);
    assert_eq!(item.secondary.as_deref(), Some("14 Jul Heisei 10, 22:00"));
    assert!(!snap.second_years.is_empty());
    drop(p);
    let p = open(&root);
    let again = p.timeline_snapshot().unwrap();
    assert_eq!(again.calendar, snap.calendar);
    assert_eq!(again.secondary, snap.secondary);
    let mut p = p;
    p.timeline_calendar_set(&CalendarConfig::default(), None)
        .unwrap();
    assert_eq!(read(&root, "kalem.yaml"), original);
    let broken = CalendarConfig {
        system: CalendarSystem::Custom,
        ..Default::default()
    };
    assert!(p.timeline_calendar_set(&broken, None).is_err());
    assert_eq!(read(&root, "kalem.yaml"), original);
}

#[test]
fn relative_calendar_reads_day_numbers() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let rel = CalendarConfig {
        system: CalendarSystem::Relative,
        anchor: Some("1998-07-13".into()),
        custom: None,
    };
    p.timeline_calendar_set(&rel, None).unwrap();
    let parsed = p.timeline_parse("Hari 3, 21:00").unwrap();
    assert_eq!(parsed.when, "1998-07-15T21:00");
    assert_eq!(parsed.display, "Hari 3, 21:00");
    let snap = set_when(&mut p, "r8w1n0te", Some("Hari 4"));
    let roof = snap.items.iter().find(|i| i.id == "r8w1n0te").unwrap();
    assert_eq!(roof.when, "1998-07-16");
    assert!(read(&root, ROOFTOP).contains("story_date: Hari 4"));
}

#[test]
fn timeline_events_round_trip_through_timeline_yaml() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let mut ev = event("The ferry stops running", "c. 1978");
    ev.plotlines = vec!["main".into(), " ".into(), "main".into()];
    ev.participants = vec!["Kai".into()];
    ev.notes = Some("  The timetable still hangs.  ".into());
    let snap = p.timeline_event_create(&ev).unwrap();
    let made = snap
        .items
        .iter()
        .find(|i| i.source == TimelineSource::Event)
        .unwrap()
        .clone();
    assert!(made.start.circa);
    assert_eq!(made.when, "~1978");
    assert_eq!(made.plotlines, ["main"]);
    assert_eq!(made.notes.as_deref(), Some("The timetable still hangs."));
    let yaml = read(&root, "timeline.yaml");
    assert!(yaml.contains("title: The ferry stops running"), "{yaml}");
    assert!(yaml.contains("circa: true"), "{yaml}");
    assert!(
        yaml.contains("when: '1978'")
            || yaml.contains("when: \"1978\"")
            || yaml.contains("when: 1978"),
        "{yaml}"
    );
    assert_eq!(snap.counts.events, 1);

    let edit = TimelineEventPatch {
        title: Some("The last ferry".into()),
        when: Some("1978-03-02".into()),
        when_end: Some(Some("1978-03-04".into())),
        circa: Some(false),
        ..Default::default()
    };
    let snap = p.timeline_event_update(&made.id, &edit).unwrap();
    let item = snap.items.iter().find(|i| i.id == made.id).unwrap();
    assert_eq!(item.title, "The last ferry");
    assert_eq!(item.when_end.as_deref(), Some("1978-03-04"));
    assert!(!item.start.circa);

    assert!(p.timeline_event_create(&event("", "1978")).is_err());
    assert!(
        p.timeline_event_create(&event("Nope", "not a date"))
            .is_err()
    );
    let mut back = event("Backwards", "1978-03-04");
    back.when_end = Some("1978-03-01".into());
    assert!(p.timeline_event_create(&back).is_err());
    assert!(p.timeline_event_update("nothere", &edit).is_err());

    let snap = p.timeline_event_delete(&made.id).unwrap();
    assert_eq!(snap.counts.events, 0);
    assert!(p.timeline_event_delete(&made.id).is_err());
}

#[test]
fn unknown_keys_in_timeline_yaml_survive_edits() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "timeline.yaml",
        "version: 1\nevents:\n  - id: aaaa1111\n    title: Storm\n    when: '1985-08'\n    mood: grim\n",
    );
    let mut p = open(&root);
    let snap = p.timeline_snapshot().unwrap();
    assert_eq!(snap.counts.events, 1);
    let edit = TimelineEventPatch {
        title: Some("Great storm".into()),
        location: Some(Some("Shiomi".into())),
        ..Default::default()
    };
    p.timeline_event_update("aaaa1111", &edit).unwrap();
    let yaml = read(&root, "timeline.yaml");
    assert!(yaml.contains("version: 1"), "{yaml}");
    assert!(yaml.contains("mood: grim"), "{yaml}");
    assert!(yaml.contains("location: Shiomi"), "{yaml}");
}

#[test]
fn a_broken_timeline_yaml_warns_and_is_never_overwritten() {
    let (_t, root) = copy_fixture("en-id");
    put(&root, "timeline.yaml", "events: [ {title: unclosed\n");
    let mut p = open(&root);
    let snap = p.timeline_snapshot().unwrap();
    assert_eq!(snap.counts.events, 0);
    assert!(snap.warnings.iter().any(|w| w.contains("timeline.yaml")));
    assert!(p.timeline_event_create(&event("Storm", "1985")).is_err());
    assert_eq!(read(&root, "timeline.yaml"), "events: [ {title: unclosed\n");
}

#[test]
fn codex_lifespans_give_ages_and_flag_continuity_breaks() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let kai = p
        .codex_create(CodexKind::Character, "Kai Asano", &[alias("Kai")], None)
        .unwrap()
        .id;
    let place = p
        .codex_create(CodexKind::Place, "Shiomi", &[], None)
        .unwrap()
        .id;
    let lore = p
        .codex_create(CodexKind::Lore, "The ferry stopped", &[], None)
        .unwrap()
        .id;
    let snap = p
        .timeline_codex_set(
            &kai,
            &TimelineCodexPatch {
                born: Some(Some("1 May 1970".into())),
                died: Some(Some("1998-07-10".into())),
                ..Default::default()
            },
        )
        .unwrap();
    let life = snap.lives.iter().find(|l| l.entry == kai).unwrap();
    assert_eq!(life.died_when.as_deref(), Some("1998-07-10"));
    assert!(
        snap.items
            .iter()
            .any(|i| i.id == format!("{kai}:born") && i.codex_field.as_deref() == Some("born"))
    );
    let entry_file = p
        .codex_list()
        .unwrap()
        .into_iter()
        .find(|e| e.id == kai)
        .unwrap();
    assert_eq!(entry_file.meta["born"], "1970-05-01");

    assert!(
        p.timeline_codex_set(
            &place,
            &TimelineCodexPatch {
                born: Some(Some("1900".into())),
                ..Default::default()
            }
        )
        .is_err()
    );
    let snap = p
        .timeline_codex_set(
            &lore,
            &TimelineCodexPatch {
                date: Some(Some("c. 1978".into())),
                ..Default::default()
            },
        )
        .unwrap();
    let lore_item = snap
        .items
        .iter()
        .find(|i| i.id == format!("{lore}:date"))
        .unwrap();
    assert_eq!(lore_item.label.as_deref(), Some("lore"));
    assert!(lore_item.start.circa);

    let snap = p
        .timeline_scene_set(
            "k7f3q2xd",
            &TimelineScenePatch {
                participants: Some(vec!["Kai".into()]),
                ..Default::default()
            },
        )
        .unwrap();
    let issue = snap
        .issues
        .iter()
        .find(|i| i.item == "k7f3q2xd")
        .expect("a continuity issue");
    assert_eq!(issue.kind, ContinuityKind::AfterDeath);
    assert_eq!(issue.entry, kai);
    assert_eq!(issue.days, 4);
    let item = snap.items.iter().find(|i| i.id == "k7f3q2xd").unwrap();
    let cast = item
        .cast
        .iter()
        .find(|c| c.entry.as_deref() == Some(kai.as_str()))
        .unwrap();
    assert_eq!(cast.name, "Kai Asano");
    assert_eq!(cast.age, Some(28));
    assert_eq!(cast.issue, Some(ContinuityKind::AfterDeath));

    let snap = p
        .timeline_scene_set(
            "k7f3q2xd",
            &TimelineScenePatch {
                is_memory: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(snap.issues.is_empty());
    assert!(read(&root, STASIUN).contains("is_memory: true"));
    let snap = p
        .timeline_scene_set(
            "k7f3q2xd",
            &TimelineScenePatch {
                is_memory: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(snap.issues.len(), 1);
    assert!(!read(&root, STASIUN).contains("is_memory"));

    let snap = set_when(&mut p, "k7f3q2xd", Some("1965"));
    assert_eq!(snap.issues[0].kind, ContinuityKind::BeforeBirth);

    let snap = p
        .timeline_codex_set(
            &kai,
            &TimelineCodexPatch {
                born: Some(None),
                died: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(snap.lives.iter().all(|l| l.entry != kai));
    assert!(snap.issues.is_empty());
}

#[test]
fn parse_previews_canonical_dates_in_the_project_calendar() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let parsed = p.timeline_parse("17 Agustus 1945").unwrap();
    assert_eq!(parsed.when, "1945-08-17");
    assert_eq!(parsed.display, "17 Agu 1945");
    assert_eq!(parsed.display_long, "Jum, 17 Agu 1945");
    assert_eq!(parsed.sort_key, "1945-08-17");
    assert!(p.timeline_parse("gibberish").is_err());
    let hebrew = CalendarConfig {
        system: CalendarSystem::Hebrew,
        ..Default::default()
    };
    let shown = p
        .timeline_format(&hebrew, &["2024-04-09".into(), "junk".into()])
        .unwrap();
    assert_eq!(shown, ["1 Nisan 5784 AM", ""]);
}

#[test]
fn dates_follow_the_interface_language_and_the_date_form_composes() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    p.timeline_set_lang(Some("en"));
    assert_eq!(
        p.timeline_parse("17 Agustus 1945").unwrap().display,
        "17 Aug 1945"
    );
    let snap = p.timeline_snapshot().unwrap();
    assert_eq!(snap.month_names[7], "August");
    assert!(snap.era_names.is_empty());
    let stasiun = snap.items.iter().find(|i| i.id == "k7f3q2xd").unwrap();
    let parts = stasiun.parts.clone().unwrap();
    assert_eq!((parts.year, parts.month, parts.day), (1998, 7, 14));
    p.timeline_set_lang(Some(""));
    p.timeline_set_lang(Some("id"));
    let composed = p
        .timeline_compose(&crate::core::calendar::DateInput {
            era: None,
            year: 1945,
            month: Some(8),
            day: Some(17),
            minute: Some(10 * 60),
            circa: true,
        })
        .unwrap();
    assert_eq!(composed.when, "~1945-08-17T10:00");
    assert_eq!(composed.display, "c. 17 Agu 1945, 10:00");
    let year = p
        .timeline_compose(&crate::core::calendar::DateInput {
            era: None,
            year: 1945,
            month: None,
            day: None,
            minute: None,
            circa: false,
        })
        .unwrap();
    assert_eq!(year.when, "1945");
}

fn twelve_by_thirty() -> CalendarConfig {
    CalendarConfig {
        system: CalendarSystem::Custom,
        anchor: None,
        custom: Some(
            presets()
                .into_iter()
                .find(|c| c.name == "12 × 30 days")
                .unwrap(),
        ),
    }
}

fn item<'a>(
    snap: &'a crate::core::timeline::TimelineSnapshot,
    id: &str,
) -> &'a crate::core::timeline::TimelineItem {
    snap.items.iter().find(|i| i.id == id).unwrap()
}

fn input(year: i64, month: Option<u32>) -> crate::core::calendar::DateInput {
    crate::core::calendar::DateInput {
        era: None,
        year,
        month,
        day: None,
        minute: None,
        circa: false,
    }
}

fn meta_patch(pairs: &[(&str, Option<&str>)]) -> crate::core::model::MetaPatch {
    crate::core::model::MetaPatch {
        meta: Some(
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_string(), v.map(serde_json::Value::from)))
                .collect(),
        ),
        ..Default::default()
    }
}

#[test]
fn coarse_dates_in_a_custom_calendar_keep_their_year_after_reopening() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.timeline_calendar_set(&twelve_by_thirty(), None).unwrap();
    for (year, month) in [(2, None), (2, Some(3)), (7, Some(12))] {
        let parsed = p.timeline_compose(&input(year, month)).unwrap();
        set_when(&mut p, "k7f3q2xd", Some(&parsed.when));
        drop(p);
        p = open(&root);
        let snap = p.timeline_snapshot().unwrap();
        let shown = item(&snap, "k7f3q2xd");
        let parts = shown.parts.clone().unwrap();
        assert_eq!(parts.year, year, "{}", shown.when);
        assert_eq!(shown.start.day, parsed.start.day, "{}", shown.when);
        if let Some(m) = month {
            assert_eq!(parts.month, m, "{}", shown.when);
        }
    }
    let event = p
        .timeline_event_create(&event(
            "Founding",
            &p.timeline_compose(&input(2, None)).unwrap().when,
        ))
        .unwrap();
    let made = event
        .items
        .iter()
        .find(|i| i.source == TimelineSource::Event)
        .unwrap();
    assert_eq!(made.parts.clone().unwrap().year, 2);
    assert!(read(&root, "timeline.yaml").contains("0001-12-27/year"));
}

#[test]
fn an_outside_edit_to_timeline_yaml_tells_the_timeline_to_reload() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    put(
        &root,
        "timeline.yaml",
        "events:\n  - id: aaaa1111\n    title: Storm\n    when: '1985-08'\n",
    );
    let events = p.handle_fs_events(&[root.join("timeline.yaml")]);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, crate::core::watch::CoreEvent::Timeline)),
        "{events:?}"
    );
    let synced = p.external_changed(&[root.join("timeline.yaml")]);
    assert!(
        synced
            .iter()
            .any(|e| matches!(e, crate::core::watch::CoreEvent::Timeline)),
        "{synced:?}"
    );
}

#[test]
fn a_title_edit_keeps_notes_written_elsewhere() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "timeline.yaml",
        "events:\n  - id: aaaa1111\n    title: Storm\n    when: '1985-08'\n    notes: Old notes\n",
    );
    let mut p = open(&root);
    p.timeline_snapshot().unwrap();
    put(
        &root,
        "timeline.yaml",
        "events:\n  - id: aaaa1111\n    title: Storm\n    when: '1985-08'\n    notes: Notes from the tablet\n",
    );
    let snap = p
        .timeline_event_update(
            "aaaa1111",
            &TimelineEventPatch {
                title: Some("Great storm".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let ev = item(&snap, "aaaa1111");
    assert_eq!(ev.title, "Great storm");
    assert_eq!(ev.notes.as_deref(), Some("Notes from the tablet"));
    assert_eq!(
        read(&root, "timeline.yaml"),
        "events:\n  - id: aaaa1111\n    title: Great storm\n    when: '1985-08'\n    notes: Notes from the tablet\n"
    );
}

#[test]
fn plot_edits_keep_the_timeline_date_in_step() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.timeline_set_lang(Some("en"));
    set_when(&mut p, "k7f3q2xd", Some("1998-07-14T22:00"));
    p.timeline_scene_set(
        "k7f3q2xd",
        &TimelineScenePatch {
            when_end: Some(Some("1998-07-15T01:00".into())),
            ..Default::default()
        },
    )
    .unwrap();

    p.doc_set_meta(
        "k7f3q2xd",
        &meta_patch(&[("story_sort", Some("1998-08-01"))]),
    )
    .unwrap();
    let snap = p.timeline_snapshot().unwrap();
    let moved = item(&snap, "k7f3q2xd");
    assert_eq!(moved.when, "1998-08-01");
    assert_eq!(moved.when_end.as_deref(), Some("1998-08-02T01:00"));
    assert!(!moved.derived);
    assert!(read(&root, STASIUN).contains("story_date: 1 Aug 1998"));

    p.doc_set_meta(
        "k7f3q2xd",
        &meta_patch(&[("story_date", Some("3 Aug 1998"))]),
    )
    .unwrap();
    let snap = p.timeline_snapshot().unwrap();
    let dated = item(&snap, "k7f3q2xd");
    assert_eq!(dated.when, "1998-08-03");
    let text = read(&root, STASIUN);
    assert!(
        [
            "story_sort: 1998-08-03",
            "story_sort: '1998-08-03'",
            "story_sort: \"1998-08-03\""
        ]
        .iter()
        .any(|k| text.contains(k)),
        "{text}"
    );

    p.doc_set_meta("k7f3q2xd", &meta_patch(&[("story_sort", Some("S10"))]))
        .unwrap();
    let snap = p.timeline_snapshot().unwrap();
    let custom = snap.items.iter().find(|i| i.id == "k7f3q2xd");
    assert!(
        custom.is_none_or(|i| i.when != "1998-08-03"),
        "a custom sort key drops the stale date: {custom:?}"
    );
    assert!(!read(&root, STASIUN).contains("  when:"));

    set_when(&mut p, "k7f3q2xd", Some("1998-07-14"));
    p.doc_set_meta(
        "k7f3q2xd",
        &meta_patch(&[("story_sort", None), ("story_date", None)]),
    )
    .unwrap();
    let snap = p.timeline_snapshot().unwrap();
    assert!(snap.items.iter().all(|i| i.id != "k7f3q2xd"));
    assert!(snap.unscheduled.iter().any(|u| u.id == "k7f3q2xd"));

    set_when(&mut p, "k7f3q2xd", Some("1998-07-14"));
    p.doc_set_meta("k7f3q2xd", &meta_patch(&[("story_sort", None)]))
        .unwrap();
    let snap = p.timeline_snapshot().unwrap();
    assert!(snap.unscheduled.iter().any(|u| u.id == "k7f3q2xd"));
    let text = read(&root, STASIUN);
    assert!(
        !text.contains("  when:") && !text.contains("story_date"),
        "{text}"
    );

    p.doc_set_meta(
        "r8w1n0te",
        &meta_patch(&[("story_sort", Some("1999-01-01"))]),
    )
    .unwrap();
    assert!(!read(&root, ROOFTOP).contains("  when:"));
}

#[test]
fn undoing_a_delete_brings_back_the_same_event_word_for_word() {
    let (_t, root) = copy_fixture("en-id");
    let original = "version: 1\n# the storms\nevents:\n  # first\n  - id: aaaa1111\n    title: Storm # loud\n    when: '1985-08'\n    mood: grim\n  - id: bbbb2222\n    title: Calm\n    when: '1986'\n";
    put(&root, "timeline.yaml", original);
    let mut p = open(&root);
    p.timeline_event_delete("aaaa1111").unwrap();
    let gone = read(&root, "timeline.yaml");
    assert!(!gone.contains("aaaa1111"), "{gone}");
    assert!(
        gone.contains("# the storms") && gone.contains("bbbb2222"),
        "{gone}"
    );
    let snap = p.timeline_event_restore("aaaa1111").unwrap();
    assert_eq!(item(&snap, "aaaa1111").title, "Storm");
    assert_eq!(read(&root, "timeline.yaml"), original);
    assert!(p.timeline_event_restore("aaaa1111").is_err());
    p.timeline_event_delete("aaaa1111").unwrap();
    p.timeline_event_delete("bbbb2222").unwrap();
    let empty = read(&root, "timeline.yaml");
    assert!(empty.contains("# the storms"), "{empty}");
    assert_eq!(p.timeline_snapshot().unwrap().counts.events, 0);
    p.timeline_event_restore("bbbb2222").unwrap();
    p.timeline_event_restore("aaaa1111").unwrap();
    let back = read(&root, "timeline.yaml");
    assert!(
        back.contains("mood: grim") && back.contains("# loud"),
        "{back}"
    );
    assert_eq!(p.timeline_snapshot().unwrap().counts.events, 2);

    let snap = p.timeline_event_create(&event("Fresh", "1990")).unwrap();
    let fresh = snap
        .items
        .iter()
        .find(|i| i.title == "Fresh")
        .unwrap()
        .id
        .clone();
    p.timeline_event_delete(&fresh).unwrap();
    p.timeline_event_restore(&fresh).unwrap();
    let snap = p.timeline_event_delete(&fresh).unwrap();
    assert!(snap.items.iter().all(|i| i.id != fresh));
}

#[test]
fn an_event_date_patch_leaves_later_plotline_edits_alone() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let snap = p
        .timeline_event_create(&event("Storm", "1985-08-01"))
        .unwrap();
    let id = snap
        .items
        .iter()
        .find(|i| i.title == "Storm")
        .unwrap()
        .id
        .clone();
    let date = |when: &str| TimelineEventPatch {
        when: Some(when.into()),
        ..Default::default()
    };
    p.timeline_event_update(&id, &date("1985-09-01")).unwrap();
    p.timeline_event_update(
        &id,
        &TimelineEventPatch {
            plotlines: Some(vec!["main".into()]),
            ..Default::default()
        },
    )
    .unwrap();
    let snap = p.timeline_event_update(&id, &date("1985-08-01")).unwrap();
    let ev = item(&snap, &id);
    assert_eq!(ev.when, "1985-08-01");
    assert_eq!(ev.plotlines, ["main"]);
}

#[test]
fn comments_and_unknown_keys_survive_timeline_and_calendar_edits() {
    let (_t, root) = copy_fixture("en-id");
    let timeline = "# my notes\nevents:\n  - id: aaaa1111 # the first\n    title: Storm\n    when: '1985-08'\n    mood: grim # very\n    # keep this\n  - id: bbbb2222\n    title: Calm\n    when: '1986'\n    colour: blue\n  # trailing note\nversion: 1\n";
    put(&root, "timeline.yaml", timeline);
    let mut p = open(&root);
    let snap = p
        .timeline_event_update(
            "aaaa1111",
            &TimelineEventPatch {
                title: Some("Great storm".into()),
                notes: Some(Some("Waves".into())),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(item(&snap, "aaaa1111").title, "Great storm");
    let yaml = read(&root, "timeline.yaml");
    for kept in [
        "# my notes",
        "- id: aaaa1111 # the first",
        "mood: grim # very",
        "    # keep this",
        "colour: blue",
        "# trailing note",
        "version: 1",
        "title: Great storm",
        "notes: Waves",
    ] {
        assert!(yaml.contains(kept), "{kept}:\n{yaml}");
    }
    p.timeline_event_create(&event("Dawn", "1987")).unwrap();
    p.timeline_event_delete("bbbb2222").unwrap();
    let yaml = read(&root, "timeline.yaml");
    for kept in [
        "# my notes",
        "mood: grim # very",
        "    # keep this",
        "version: 1",
        "title: Dawn",
    ] {
        assert!(yaml.contains(kept), "{kept}:\n{yaml}");
    }
    assert!(!yaml.contains("colour: blue"), "{yaml}");

    let config = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    let config = config.replace(
        "plotlines:\n  - { id: main, name: Main plot }\n",
        "plotlines:\n  - { id: main, name: Main plot } # the spine\n",
    ) + "calendar:\n  # how the story counts\n  system: custom # fantasy\n  reviewer: ana\n  custom:\n    name: Reckoning # named by hand\n    epoch: '0001-01-01'\n    hours_per_day: 24\n    months:\n      - { name: Frost, days: 30 }\n      - { name: Thaw, days: 30 }\n    tone: cold\n";
    put(&root, "kalem.yaml", &config);
    let mut p = open(&root);
    let mut cal = p.timeline_snapshot().unwrap().calendar;
    cal.custom.as_mut().unwrap().months[1].name = "Melt".into();
    p.timeline_calendar_set(&cal, None).unwrap();
    let yaml = read(&root, "kalem.yaml");
    for kept in [
        "  # how the story counts",
        "  system: custom # fantasy",
        "  reviewer: ana",
        "    name: Reckoning # named by hand",
        "    tone: cold",
        "Melt",
    ] {
        assert!(yaml.contains(kept), "{kept}:\n{yaml}");
    }
    assert_eq!(
        p.timeline_snapshot()
            .unwrap()
            .calendar
            .custom
            .unwrap()
            .months[1]
            .name,
        "Melt"
    );
    p.plotlines_set(&[
        crate::core::model::PlotlineDef {
            id: "main".into(),
            name: Some("Main plot".into()),
            color: Some("koke".into()),
        },
        crate::core::model::PlotlineDef {
            id: "kai-letters".into(),
            name: Some("Kai's letters".into()),
            color: None,
        },
    ])
    .unwrap();
    let yaml = read(&root, "kalem.yaml");
    assert!(yaml.contains("color: koke"), "{yaml}");
    assert!(yaml.contains("} # the spine"), "{yaml}");
}

#[test]
fn backwards_ranges_are_refused_and_drags_move_both_ends() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    set_when(&mut p, "k7f3q2xd", Some("1998-07-14"));
    p.timeline_scene_set(
        "k7f3q2xd",
        &TimelineScenePatch {
            when_end: Some(Some("1998-07-16".into())),
            ..Default::default()
        },
    )
    .unwrap();
    let late = TimelineScenePatch {
        when: Some(Some("1998-07-20".into())),
        ..Default::default()
    };
    let err = p.timeline_scene_set("k7f3q2xd", &late).unwrap_err();
    assert!(err.to_string().contains("end comes before"), "{err}");
    let snap = p
        .timeline_scene_set(
            "k7f3q2xd",
            &TimelineScenePatch {
                when: Some(Some("1998-07-20".into())),
                when_end: Some(Some("1998-07-22".into())),
                ..Default::default()
            },
        )
        .unwrap();
    let moved = item(&snap, "k7f3q2xd");
    assert_eq!(
        (moved.when.as_str(), moved.when_end.as_deref()),
        ("1998-07-20", Some("1998-07-22"))
    );

    let mut ev = event("Storm", "1985-08-01");
    ev.when_end = Some("1985-08-03".into());
    let snap = p.timeline_event_create(&ev).unwrap();
    let id = snap
        .items
        .iter()
        .find(|i| i.title == "Storm")
        .unwrap()
        .id
        .clone();
    assert!(
        p.timeline_event_update(
            &id,
            &TimelineEventPatch {
                when: Some("1985-08-09".into()),
                ..Default::default()
            }
        )
        .is_err()
    );
    let snap = p
        .timeline_event_update(
            &id,
            &TimelineEventPatch {
                when: Some("1985-08-09".into()),
                when_end: Some(Some("1985-08-11".into())),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(item(&snap, &id).when_end.as_deref(), Some("1985-08-11"));

    let kai = p
        .codex_create(CodexKind::Character, "Kai", &[], None)
        .unwrap()
        .id;
    let life = |born: Option<&str>, died: Option<&str>| TimelineCodexPatch {
        born: born.map(|b| Some(b.to_string())),
        died: died.map(|d| Some(d.to_string())),
        ..Default::default()
    };
    p.timeline_codex_set(&kai, &life(Some("1970-01-01"), Some("1998-01-01")))
        .unwrap();
    assert!(
        p.timeline_codex_set(&kai, &life(Some("1999-01-01"), None))
            .is_err()
    );
    assert!(
        p.timeline_codex_set(&kai, &life(None, Some("1960-01-01")))
            .is_err()
    );
    let lore = p
        .codex_create(CodexKind::Lore, "War", &[], None)
        .unwrap()
        .id;
    let span = |date: &str, end: &str| TimelineCodexPatch {
        date: Some(Some(date.to_string())),
        date_end: Some(Some(end.to_string())),
        ..Default::default()
    };
    assert!(
        p.timeline_codex_set(&lore, &span("1940-01-01", "1939-01-01"))
            .is_err()
    );
    p.timeline_codex_set(&lore, &span("1939-01-01", "1945-01-01"))
        .unwrap();
}

#[test]
fn huge_numbers_in_a_date_are_refused_without_a_crash() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    for text in [
        "9223372036854775807",
        "14 Jan -9223372036854775808",
        "14 Jan 1989, 4294967295:00",
    ] {
        assert!(p.timeline_parse(text).is_err(), "{text}");
    }
    assert!(p.timeline_compose(&input(i64::MAX, None)).is_err());
    assert!(p.timeline_compose(&input(i64::MIN, Some(1))).is_err());
}

#[test]
fn a_same_day_time_move_keeps_the_span_and_clearing_when_unschedules() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.timeline_set_lang(Some("en"));
    set_when(&mut p, "k7f3q2xd", Some("1998-07-14T10:00"));
    p.timeline_scene_set(
        "k7f3q2xd",
        &TimelineScenePatch {
            when_end: Some(Some("1998-07-14T11:00".into())),
            ..Default::default()
        },
    )
    .unwrap();
    p.doc_set_meta(
        "k7f3q2xd",
        &meta_patch(&[("story_date", Some("14 Jul 1998, 12:00"))]),
    )
    .unwrap();
    let snap = p.timeline_snapshot().unwrap();
    let moved = item(&snap, "k7f3q2xd");
    assert_eq!(
        (moved.when.as_str(), moved.when_end.as_deref()),
        ("1998-07-14T12:00", Some("1998-07-14T13:00"))
    );
    p.doc_set_meta(
        "k7f3q2xd",
        &meta_patch(&[("story_sort", Some("1998-07-14T12:15"))]),
    )
    .unwrap();
    let snap = p.timeline_snapshot().unwrap();
    let moved = item(&snap, "k7f3q2xd");
    assert_eq!(
        (moved.when.as_str(), moved.when_end.as_deref()),
        ("1998-07-14T12:15", Some("1998-07-14T13:15"))
    );

    p.doc_set_meta(
        "k7f3q2xd",
        &meta_patch(&[("story_date", None), ("story_sort", None)]),
    )
    .unwrap();
    let snap = p.timeline_snapshot().unwrap();
    assert!(snap.items.iter().all(|i| i.id != "k7f3q2xd"));
    assert!(snap.unscheduled.iter().any(|u| u.id == "k7f3q2xd"));
    let text = read(&root, STASIUN);
    for gone in ["  when:", "when_end", "story_date", "story_sort"] {
        assert!(!text.contains(gone), "{gone}: {text}");
    }
}

#[test]
fn a_story_order_drop_into_a_bce_column_keeps_the_bce_date() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.timeline_set_lang(Some("en"));
    set_when(&mut p, "k7f3q2xd", Some("1998-07-14"));
    let bce = crate::core::calendar::parse_canonical("-0044-03-15").unwrap();
    let key = crate::core::calendar::sort_key(&bce);
    assert!(key.starts_with("0000."), "{key}");
    assert_eq!(
        crate::core::calendar::parse_sort_key(&key).map(|a| a.day),
        Some(bce.day)
    );
    p.doc_set_meta("k7f3q2xd", &meta_patch(&[("story_sort", Some(&key))]))
        .unwrap();
    let snap = p.timeline_snapshot().unwrap();
    assert_eq!(item(&snap, "k7f3q2xd").when, "-0044-03-15");

    let timed = crate::core::calendar::parse_canonical("-0044-03-15T09:30").unwrap();
    let key = crate::core::calendar::sort_key(&timed);
    p.doc_set_meta("k7f3q2xd", &meta_patch(&[("story_sort", Some(&key))]))
        .unwrap();
    let snap = p.timeline_snapshot().unwrap();
    assert_eq!(item(&snap, "k7f3q2xd").when, "-0044-03-15T09:30");
}

#[test]
fn inline_comments_flow_events_and_month_extras_survive_edits() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "timeline.yaml",
        "events:\n  - id: aaaa1111\n    title: Storm # revise after chapter four\n    when: '1985-08'\n    notes: 'a # not a comment'\n",
    );
    let mut p = open(&root);
    p.timeline_event_update(
        "aaaa1111",
        &TimelineEventPatch {
            title: Some("Great storm".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let yaml = read(&root, "timeline.yaml");
    assert!(
        yaml.contains("title: Great storm # revise after chapter four"),
        "{yaml}"
    );
    p.timeline_event_update(
        "aaaa1111",
        &TimelineEventPatch {
            notes: Some(Some("b".into())),
            ..Default::default()
        },
    )
    .unwrap();
    let yaml = read(&root, "timeline.yaml");
    assert!(yaml.contains("notes: b\n"), "{yaml}");
    assert!(!yaml.contains("not a comment"), "{yaml}");

    put(
        &root,
        "timeline.yaml",
        "# my notes\nevents: [ { id: aaaa1111, title: Storm, when: '1985-08' } ] # flow list\n# between\nversion: 1 # kept\n",
    );
    let mut p = open(&root);
    p.timeline_event_update(
        "aaaa1111",
        &TimelineEventPatch {
            title: Some("Great storm".into()),
            ..Default::default()
        },
    )
    .unwrap();
    p.timeline_event_create(&event("Dawn", "1987")).unwrap();
    let yaml = read(&root, "timeline.yaml");
    for kept in [
        "# my notes\n",
        "events: # flow list\n",
        "# between\n",
        "version: 1 # kept\n",
        "title: Great storm",
        "title: Dawn",
    ] {
        assert!(yaml.contains(kept), "{kept}:\n{yaml}");
    }

    let config = std::fs::read_to_string(root.join("kalem.yaml")).unwrap()
        + "calendar:\n  system: custom\n  custom:\n    name: Reckoning\n    epoch: '0001-01-01'\n    hours_per_day: 24\n    months:\n      - { name: Frost, days: 30, season: winter } # cold one\n      - name: Thaw\n        days: 30\n        # thaw note\n        season: spring\n      - { name: Bloom, days: 30 }\n";
    put(&root, "kalem.yaml", &config);
    let mut p = open(&root);
    let mut cal = p.timeline_snapshot().unwrap().calendar;
    let months = &mut cal.custom.as_mut().unwrap().months;
    months[0].name = "Rime".into();
    months[1].name = "Melt".into();
    p.timeline_calendar_set(&cal, None).unwrap();
    let yaml = read(&root, "kalem.yaml");
    for kept in [
        "season: \"winter\" } # cold one",
        "Rime",
        "name: Melt",
        "        # thaw note\n",
        "        season: spring\n",
        "      - { name: Bloom, days: 30 }\n",
    ] {
        assert!(yaml.contains(kept), "{kept}:\n{yaml}");
    }
    let snap = p.timeline_snapshot().unwrap();
    let names: Vec<String> = snap
        .calendar
        .custom
        .unwrap()
        .months
        .into_iter()
        .map(|m| m.name)
        .collect();
    assert_eq!(names, ["Rime", "Melt", "Bloom"]);
}

#[test]
fn apostrophe_comments_month_removal_and_bce_midnight_round_trip() {
    use crate::core::calendar::{DatePrecision, StoryInstant, parse_sort_key, sort_key};

    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "timeline.yaml",
        "events:\n  - id: ev1\n    title: Captain's Storm # revise ending\n    when: '1989-08-14'\n",
    );
    let mut p = open(&root);
    p.timeline_event_update(
        "ev1",
        &TimelineEventPatch {
            title: Some("Harbour Calm".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let yaml = read(&root, "timeline.yaml");
    assert!(
        yaml.contains("title: Harbour Calm # revise ending"),
        "{yaml}"
    );

    let config = std::fs::read_to_string(root.join("kalem.yaml")).unwrap()
        + "calendar:\n  system: custom\n  custom:\n    name: Reckoning\n    epoch: '0001-01-01'\n    hours_per_day: 24\n    months:\n      - { name: Frost, days: 30, season: winter } # cold one\n      - name: Thaw\n        days: 30\n        # thaw note\n        season: spring\n      - { name: Bloom, days: 30 }\n";
    put(&root, "kalem.yaml", &config);
    let mut p = open(&root);
    let mut cal = p.timeline_snapshot().unwrap().calendar;
    cal.custom.as_mut().unwrap().months.remove(0);
    p.timeline_calendar_set(&cal, None).unwrap();
    let yaml = read(&root, "kalem.yaml");
    assert!(yaml.contains("# thaw note"), "{yaml}");
    assert!(yaml.contains("season: spring"), "{yaml}");
    assert!(!yaml.contains("winter"), "{yaml}");
    assert!(!yaml.contains("# cold one"), "{yaml}");

    let flow_config = std::fs::read_to_string(root.join("kalem.yaml"))
        .unwrap()
        .split("calendar:")
        .next()
        .unwrap()
        .to_string()
        + "calendar:\n  system: custom\n  custom:\n    name: Reckoning\n    epoch: '0001-01-01'\n    hours_per_day: 24\n    months: [{ name: Frost, days: 30, season: winter }, { name: Thaw, days: 30, season: spring }] # inline\n";
    put(&root, "kalem.yaml", &flow_config);
    let mut p = open(&root);
    let mut cal = p.timeline_snapshot().unwrap().calendar;
    cal.custom.as_mut().unwrap().months.remove(0);
    p.timeline_calendar_set(&cal, None).unwrap();
    let yaml = read(&root, "kalem.yaml");
    assert!(yaml.contains("months: # inline"), "{yaml}");
    assert!(yaml.contains("season: \"spring\""), "{yaml}");
    assert!(!yaml.contains("winter"), "{yaml}");

    let bce_day = StoryInstant::day(-100);
    let bce_midnight = StoryInstant {
        day: -100,
        minute: Some(0),
        precision: DatePrecision::Minute,
        circa: false,
    };
    let day_key = sort_key(&bce_day);
    let mid_key = sort_key(&bce_midnight);
    assert!(day_key < mid_key, "{day_key} vs {mid_key}");
    assert_eq!(parse_sort_key(&day_key), Some(bce_day));
    assert_eq!(parse_sort_key(&mid_key), Some(bce_midnight));
}
