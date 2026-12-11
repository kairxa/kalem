use super::*;

fn cal(system: CalendarSystem) -> Calendar {
    Calendar::new(
        &CalendarConfig {
            system,
            ..Default::default()
        },
        Lang::En,
    )
    .unwrap()
}

fn aster() -> CalendarConfig {
    CalendarConfig {
        system: CalendarSystem::Custom,
        anchor: None,
        custom: Some(
            presets()
                .into_iter()
                .find(|p| p.name == "Reckoning of Aster")
                .unwrap(),
        ),
    }
}

fn day(text: &str) -> i64 {
    parse_canonical(text).unwrap().day
}

#[test]
fn gregorian_round_trips_across_bce_and_far_future() {
    for d in [
        -1_000_000i64,
        -730_000,
        -1,
        0,
        1,
        2,
        59,
        60,
        61,
        365,
        366,
        726_000,
        730_000,
        3_000_000,
    ] {
        let (y, m, dd) = gregorian_from_fixed(d);
        assert_eq!(fixed_from_gregorian(y, m, dd), d, "{d}");
    }
    assert_eq!(fixed_from_gregorian(1, 1, 1), 1);
    assert_eq!(
        gregorian_from_fixed(fixed_from_gregorian(2000, 2, 29)),
        (2000, 2, 29)
    );
    assert_eq!(
        gregorian_from_fixed(fixed_from_gregorian(1900, 3, 1)),
        (1900, 3, 1)
    );
}

#[test]
fn canonical_strings_round_trip_with_precision_and_circa() {
    for text in [
        "1998-07-14T22:05",
        "1998-07-14T22",
        "1998-07-14",
        "1998-07",
        "1998",
        "~1920",
        "era:-3000",
        "~era:0450",
        "-0450-03-15",
        "12000-01-01",
    ] {
        let at = parse_canonical(text).unwrap();
        assert_eq!(canonical(&at), text, "{text}");
    }
    let at = parse_canonical("~1998-07-14T21:00").unwrap();
    assert!(at.circa);
    assert_eq!(at.precision, DatePrecision::Minute);
    assert_eq!(at.minute, Some(21 * 60));
    for bad in [
        "",
        "98-07-14",
        "1998-13",
        "1998-02-30",
        "1998-07-14T",
        "era:1998-07",
        "1998-07T10",
    ] {
        assert!(parse_canonical(bad).is_err(), "{bad}");
    }
}

#[test]
fn sort_keys_order_like_the_timeline_for_bce_and_ce() {
    let keys: Vec<String> = [
        "-0450-03-15",
        "-0100",
        "0001-01-01",
        "1989-08-14",
        "1989-08-14T18",
        "1989-08-14T21:00",
        "1998",
    ]
    .iter()
    .map(|t| sort_key(&parse_canonical(t).unwrap()))
    .collect();
    assert_eq!(keys[3], "1989-08-14");
    assert_eq!(keys[4], "1989-08-14T18");
    assert_eq!(keys[5], "1989-08-14T21:00");
    let collate = |a: &str, b: &str| natural(a).cmp(&natural(b));
    for w in keys.windows(2) {
        assert_eq!(
            collate(&w[0], &w[1]),
            std::cmp::Ordering::Less,
            "{} < {}",
            w[0],
            w[1]
        );
    }
}

fn natural(s: &str) -> Vec<(u8, u128, String)> {
    let mut out = Vec::new();
    let mut digits = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            if !digits.is_empty() {
                out.push((1, digits.parse().unwrap(), String::new()));
                digits.clear();
            }
            out.push((0, 0, c.to_string()));
        }
    }
    if !digits.is_empty() {
        out.push((1, digits.parse().unwrap(), String::new()));
    }
    out
}

#[test]
fn gregorian_formats_and_parses_in_both_languages() {
    let g = cal(CalendarSystem::Gregorian);
    let at = g.parse("14 Aug 1989, 21:00").unwrap();
    assert_eq!(canonical(&at), "1989-08-14T21:00");
    assert_eq!(g.format(&at), "14 Aug 1989, 21:00");
    assert_eq!(g.format_long(&at), "Mon, 14 Aug 1989, 21:00");
    assert_eq!(canonical(&g.parse("August 1989").unwrap()), "1989-08");
    assert_eq!(canonical(&g.parse("c. 1920").unwrap()), "~1920");
    assert_eq!(canonical(&g.parse("1200 era").unwrap()), "era:1200");
    assert_eq!(canonical(&g.parse("450 BCE").unwrap()), "-0449");
    assert_eq!(g.format(&parse_canonical("-0449").unwrap()), "450 BCE");
    let id = Calendar::gregorian(Lang::Id);
    assert_eq!(
        canonical(&id.parse("17 Agustus 1945").unwrap()),
        "1945-08-17"
    );
    assert_eq!(
        id.format(&parse_canonical("1945-08-17").unwrap()),
        "17 Agu 1945"
    );
    assert_eq!(id.format(&parse_canonical("-0449").unwrap()), "450 SM");
    assert!(g.parse("14 Aug 1989, dusk").is_err());
    assert!(g.parse("31 Feb 1989").is_err());
    assert!(g.parse("Day 3").is_err());
}

#[test]
fn legacy_story_fields_still_place_old_books() {
    assert_eq!(
        canonical(&legacy_instant(Some("1989-08-14T18"), None).unwrap()),
        "1989-08-14T18"
    );
    assert_eq!(
        canonical(&legacy_instant(Some("1989-08-14T21 night"), None).unwrap()),
        "1989-08-14T21"
    );
    assert_eq!(
        canonical(&legacy_instant(None, Some("14 Aug 1989, dusk")).unwrap()),
        "1989-08-14"
    );
    assert_eq!(
        canonical(&legacy_instant(Some("S2"), Some("14 Jul 1998, malam")).unwrap()),
        "1998-07-14"
    );
    assert!(legacy_instant(Some("Day 2"), Some("the morning after")).is_none());
}

#[test]
fn real_world_calendars_format_and_convert() {
    let d = day("1989-08-14");
    let cases = [
        (CalendarSystem::Japanese, "14 Aug Heisei 1"),
        (CalendarSystem::Buddhist, "14 Aug 2532 BE"),
        (CalendarSystem::Hebrew, "13 Av 5749 AM"),
        (CalendarSystem::Persian, "23 Mordad 1368 AP"),
        (CalendarSystem::HijriTabular, "11 Muharram 1410 AH"),
    ];
    for (system, want) in cases {
        let c = cal(system);
        let got = c.format(&StoryInstant::day(d));
        assert_eq!(got, want, "{system:?}");
        let back = c.parse(&got).unwrap();
        assert_eq!(back.day, d, "{system:?} parses its own text");
    }
    let um = cal(CalendarSystem::HijriUmmAlQura).format(&StoryInstant::day(d));
    assert!(um.ends_with("1410 AH"), "{um}");
    let chinese = cal(CalendarSystem::Chinese).format(&StoryInstant::day(d));
    assert!(chinese.contains("1989 己巳"), "{chinese}");
    let dangi = cal(CalendarSystem::Dangi).format(&StoryInstant::day(d));
    assert!(dangi.contains("1989"), "{dangi}");
    assert_eq!(
        cal(CalendarSystem::Japanese).format(&StoryInstant::day(day("2019-05-01"))),
        "1 May Reiwa 1"
    );
    assert_eq!(
        cal(CalendarSystem::Japanese)
            .parse("1 May Reiwa 1")
            .unwrap()
            .day,
        day("2019-05-01")
    );
    assert_eq!(
        cal(CalendarSystem::Japanese)
            .parse("14 Aug Shōwa 64")
            .unwrap()
            .day,
        day("1989-08-14")
    );
}

#[test]
fn hebrew_leap_years_name_both_adars() {
    let c = cal(CalendarSystem::Hebrew);
    let adar1 = c.parse("1 Adar I 5784").unwrap();
    let adar2 = c.parse("1 Adar 5784").unwrap();
    assert_eq!(adar2.day - adar1.day, 30);
    assert_eq!(c.format(&adar1), "1 Adar I 5784 AM");
    let nisan = c.parse("1 Nisan 5784").unwrap();
    assert_eq!(canonical(&nisan), "2024-04-09");
}

#[test]
fn relative_calendar_counts_days_from_its_anchor() {
    let c = Calendar::new(
        &CalendarConfig {
            system: CalendarSystem::Relative,
            anchor: Some("2000-01-10".into()),
            custom: None,
        },
        Lang::En,
    )
    .unwrap();
    let at = c.parse("Day 3, 21:00").unwrap();
    assert_eq!(canonical(&at), "2000-01-12T21:00");
    assert_eq!(c.format(&at), "Day 3, 21:00");
    assert_eq!(c.format(&c.parse("day -3").unwrap()), "Day -3");
    assert_eq!(c.format(&c.parse("0").unwrap()), "Day 0");
    assert!(c.parse("14 Aug 1989").is_err());
    let id = Calendar::new(
        &CalendarConfig {
            system: CalendarSystem::Relative,
            ..Default::default()
        },
        Lang::Id,
    )
    .unwrap();
    assert_eq!(id.format(&id.parse("Hari 2").unwrap()), "Hari 2");
}

#[test]
fn custom_calendar_counts_months_leaps_eras_and_weekdays() {
    let c = Calendar::new(&aster(), Lang::En).unwrap();
    let at = c.parse("3 Frostmoon 412 AR").unwrap();
    assert_eq!(c.format(&at), "3 Frostmoon 412 AR");
    assert_eq!(c.parse("3 Frostmoon 412").unwrap().day, at.day);
    let br = c.parse("1 Frostmoon 1 BR").unwrap();
    assert_eq!(c.format(&br), "1 Frostmoon 1 BR");
    assert_eq!(c.parse("1 Frostmoon 1 AR").unwrap().day - br.day, 306);
    assert_eq!(
        c.parse("1 Frostmoon 5 AR").unwrap().day - c.parse("1 Frostmoon 4 AR").unwrap().day,
        306
    );
    assert_eq!(
        c.parse("1 Frostmoon 4 AR").unwrap().day - c.parse("1 Frostmoon 3 AR").unwrap().day,
        305
    );
    assert!(c.parse("6 Hollowtide 3 AR").is_err());
    assert!(c.parse("6 Hollowtide 4 AR").is_ok());
    assert_eq!(
        c.format(&c.parse("Starmoon 412 AR").unwrap()),
        "Starmoon 412 AR"
    );
    let w0 = c.weekday(at.day).unwrap();
    let w5 = c.weekday(at.day + 5).unwrap();
    assert_eq!(w0, w5);
    assert!(c.format_long(&at).starts_with(&w0));
    for d in (at.day - 4000..at.day + 4000).step_by(37) {
        let s = c.format(&StoryInstant::day(d));
        assert_eq!(c.parse(&s).unwrap().day, d, "{s}");
    }
    assert_eq!(
        c.age(
            c.parse("10 Seedmoon 380 AR").unwrap().day,
            c.parse("9 Seedmoon 412 AR").unwrap().day
        ),
        31
    );
    assert_eq!(
        c.age(
            c.parse("10 Seedmoon 380 AR").unwrap().day,
            c.parse("10 Seedmoon 412 AR").unwrap().day
        ),
        32
    );
}

#[test]
fn custom_calendar_rejects_broken_definitions() {
    let mut cfg = aster();
    cfg.custom.as_mut().unwrap().months.clear();
    assert!(Calendar::new(&cfg, Lang::En).is_err());
    let mut cfg = aster();
    cfg.custom
        .as_mut()
        .unwrap()
        .leap
        .as_mut()
        .unwrap()
        .month_index = 99;
    assert!(Calendar::new(&cfg, Lang::En).is_err());
    let mut cfg = aster();
    cfg.custom.as_mut().unwrap().hours_per_day = 0;
    assert!(Calendar::new(&cfg, Lang::En).is_err());
    let mut cfg = aster();
    cfg.custom.as_mut().unwrap().months[0].days = 0;
    assert!(Calendar::new(&cfg, Lang::En).is_err());
    assert!(
        Calendar::new(
            &CalendarConfig {
                system: CalendarSystem::Custom,
                ..Default::default()
            },
            Lang::En
        )
        .is_err()
    );
}

#[test]
fn custom_hours_per_day_allow_long_days() {
    let mut cfg = aster();
    cfg.custom.as_mut().unwrap().hours_per_day = 30;
    let c = Calendar::new(&cfg, Lang::En).unwrap();
    let at = c.parse("3 Frostmoon 412 AR, 27:30").unwrap();
    assert_eq!(at.minute, Some(27 * 60 + 30));
    assert!(c.parse("3 Frostmoon 412 AR, 30:00").is_err());
    assert!(
        cal(CalendarSystem::Gregorian)
            .parse("14 Aug 1989, 24:00")
            .is_err()
    );
}

#[test]
fn ages_follow_birthdays() {
    let g = cal(CalendarSystem::Gregorian);
    assert_eq!(g.age(day("1972-03-14"), day("1989-08-14")), 17);
    assert_eq!(g.age(day("1972-08-15"), day("1989-08-14")), 16);
    assert_eq!(g.age(day("1972-08-14"), day("1989-08-14")), 17);
}

#[test]
fn marks_stay_bounded_over_long_spans() {
    let g = cal(CalendarSystem::Gregorian);
    let marks = g.year_marks(day("-3000"), day("2000"), 60);
    assert!(marks.len() <= 61, "{}", marks.len());
    assert!(marks.windows(2).all(|w| w[0].day < w[1].day));
    let few = g.year_marks(day("1985"), day("1989"), 60);
    assert_eq!(few.first().unwrap().label, "1985");
    assert_eq!(g.month_marks(day("1989-08-14")).len(), 12);
    assert_eq!(g.month_marks(day("1989-08-14"))[7].label, "Aug");
    let c = Calendar::new(&aster(), Lang::En).unwrap();
    assert_eq!(
        c.month_marks(c.parse("1 Frostmoon 4 AR").unwrap().day)
            .len(),
        11
    );
    let h = cal(CalendarSystem::Hebrew).month_marks(day("2024-04-09"));
    assert_eq!(h.len(), 13);
}

#[test]
fn presets_all_build() {
    for p in presets() {
        let cfg = CalendarConfig {
            system: CalendarSystem::Custom,
            anchor: None,
            custom: Some(p.clone()),
        };
        let c = Calendar::new(&cfg, Lang::En).unwrap_or_else(|e| panic!("{}: {e}", p.name));
        let at = StoryInstant::day(day("1989-08-14"));
        assert!(!c.format(&at).is_empty());
    }
}

#[test]
fn date_form_parts_round_trip_in_every_calendar() {
    let every = [
        CalendarSystem::Gregorian,
        CalendarSystem::Japanese,
        CalendarSystem::HijriUmmAlQura,
        CalendarSystem::HijriTabular,
        CalendarSystem::Chinese,
        CalendarSystem::Dangi,
        CalendarSystem::Hebrew,
        CalendarSystem::Buddhist,
        CalendarSystem::Persian,
    ];
    let aug = day("1989-08-14");
    for system in every {
        let c = cal(system);
        let p = c
            .parts(aug)
            .unwrap_or_else(|| panic!("{system:?} has no parts"));
        let back = c
            .compose(&DateInput {
                era: p.era.clone(),
                year: p.year,
                month: Some(p.month),
                day: Some(p.day),
                minute: Some(21 * 60),
                circa: false,
            })
            .unwrap();
        assert_eq!(back.day, aug, "{system:?}");
        assert_eq!(back.precision, DatePrecision::Minute);
        assert!(p.month as usize <= c.month_labels().len(), "{system:?}");
    }
    let japan = cal(CalendarSystem::Japanese).parts(aug).unwrap();
    assert_eq!((japan.era.as_deref(), japan.year), (Some("Heisei"), 1));

    let aster = Calendar::new(&aster(), Lang::En).unwrap();
    let p = aster.parts(aug).unwrap();
    assert!(p.era.is_some());
    let month = aster
        .compose(&DateInput {
            era: p.era.clone(),
            year: p.year,
            month: Some(p.month),
            day: None,
            minute: None,
            circa: true,
        })
        .unwrap();
    assert_eq!((month.precision, month.circa), (DatePrecision::Month, true));
    assert_eq!(aster.parts(month.day).unwrap().month, p.month);

    assert!(cal(CalendarSystem::Relative).parts(aug).is_none());
    let bad = cal(CalendarSystem::Gregorian).compose(&DateInput {
        era: None,
        year: 1989,
        month: None,
        day: None,
        minute: Some(60),
        circa: false,
    });
    assert!(bad.is_err());
    let id = Calendar::new(&CalendarConfig::default(), Lang::Id).unwrap();
    assert_eq!(id.month_labels()[7], "Agustus");
}

fn twelve_by_thirty() -> CalendarConfig {
    CalendarConfig {
        system: CalendarSystem::Custom,
        anchor: None,
        custom: Some(
            presets()
                .into_iter()
                .find(|p| p.name == "12 × 30 days")
                .unwrap(),
        ),
    }
}

#[test]
fn coarse_dates_keep_their_exact_day_through_persisting() {
    let custom = Calendar::new(&twelve_by_thirty(), Lang::En).unwrap();
    let year_two = custom
        .compose(&DateInput {
            era: None,
            year: 2,
            month: None,
            day: None,
            minute: None,
            circa: false,
        })
        .unwrap();
    assert_eq!(canonical(&year_two), "0001-12-27/year");
    let cases: Vec<(Calendar, DateInput)> = vec![
        (
            Calendar::new(&twelve_by_thirty(), Lang::En).unwrap(),
            DateInput {
                era: None,
                year: 2,
                month: Some(3),
                day: Some(4),
                minute: None,
                circa: false,
            },
        ),
        (
            cal(CalendarSystem::Japanese),
            DateInput {
                era: Some("Heisei".into()),
                year: 3,
                month: Some(5),
                day: Some(6),
                minute: None,
                circa: false,
            },
        ),
        (
            cal(CalendarSystem::Buddhist),
            DateInput {
                era: None,
                year: 2532,
                month: Some(8),
                day: Some(14),
                minute: None,
                circa: false,
            },
        ),
        (
            cal(CalendarSystem::Hebrew),
            DateInput {
                era: None,
                year: 5750,
                month: Some(3),
                day: Some(9),
                minute: None,
                circa: false,
            },
        ),
        (
            cal(CalendarSystem::Gregorian),
            DateInput {
                era: None,
                year: 1989,
                month: Some(8),
                day: Some(14),
                minute: None,
                circa: false,
            },
        ),
    ];
    for (c, full) in cases {
        let at_day = c.compose(&full).unwrap();
        let p = c.parts(at_day.day).unwrap();
        for (month, day, precision) in [
            (None, None, DatePrecision::Year),
            (Some(p.month), None, DatePrecision::Month),
            (Some(p.month), Some(p.day), DatePrecision::Day),
        ] {
            for circa in [false, true] {
                let at = c
                    .compose(&DateInput {
                        era: p.era.clone(),
                        year: p.year,
                        month,
                        day,
                        minute: None,
                        circa,
                    })
                    .unwrap();
                assert_eq!(at.precision, precision);
                let text = canonical(&at);
                let back = parse_canonical(&text).unwrap();
                assert_eq!(back, at, "{text}");
                assert_eq!(c.parse(&text).unwrap(), at, "{text}");
                let shown = c.parts(back.day).unwrap();
                assert_eq!((shown.era, shown.year), (p.era.clone(), p.year), "{text}");
                if precision >= DatePrecision::Month {
                    assert_eq!(shown.month, p.month, "{text}");
                }
                assert_eq!(c.format(&back), c.format(&at), "{text}");
                assert_eq!(parse_canonical(&sort_key(&at)).unwrap().day, at.day);
            }
        }
        let era = StoryInstant {
            precision: DatePrecision::Era,
            ..c.compose(&full).unwrap()
        };
        assert_eq!(parse_canonical(&canonical(&era)).unwrap(), era);
    }
    for legacy in ["1998", "1998-07", "~1920", "era:0450", "~era:0450"] {
        assert_eq!(canonical(&parse_canonical(legacy).unwrap()), legacy);
    }
    assert_eq!(
        parse_canonical("0001-12-27/month").unwrap().precision,
        DatePrecision::Month
    );
    for bad in [
        "0001-12/year",
        "0001/year",
        "0001-12-27T10/year",
        "era:0001-12-27/year",
        "0001-12-27/week",
        "0001-12-27/",
    ] {
        assert!(parse_canonical(bad).is_err(), "{bad}");
    }
}

#[test]
fn extreme_numbers_fail_cleanly_instead_of_panicking() {
    let calendars = [
        cal(CalendarSystem::Gregorian),
        cal(CalendarSystem::Japanese),
        cal(CalendarSystem::Hebrew),
        cal(CalendarSystem::Relative),
        Calendar::new(&aster(), Lang::En).unwrap(),
        Calendar::new(&twelve_by_thirty(), Lang::En).unwrap(),
    ];
    let big = i64::MAX.to_string();
    let small = i64::MIN.to_string();
    let texts = [
        big.clone(),
        small.clone(),
        format!("14 Jan {big}"),
        format!("14 Jan {small}"),
        format!("Jan {big}"),
        format!("Day {big}"),
        format!("Day {small}"),
        "14 Jan 1989, 4294967295:00".to_string(),
        "14 Jan 1989, 99999999:59".to_string(),
        format!("3 Frostmoon {big} AR"),
        format!("3 Frostmoon {big} BR"),
        format!("{big} BCE"),
        format!("{big} CE"),
        "99999999999999999999999".to_string(),
        "9999999999-12-31".to_string(),
        "-9999999999-01-01".to_string(),
    ];
    for c in &calendars {
        for text in &texts {
            assert!(c.parse(text).is_err(), "{text}");
            assert!(c.parse_lenient(text).is_err(), "{text}");
        }
        for year in [i64::MAX, i64::MIN, i64::MAX / 2, MAX_ABS_DAY * 400] {
            for era in [None, c.era_labels().first().cloned()] {
                let input = DateInput {
                    era,
                    year,
                    month: Some(1),
                    day: Some(1),
                    minute: None,
                    circa: false,
                };
                assert!(c.compose(&input).is_err(), "{year}");
            }
        }
        for d in [-MAX_ABS_DAY, MAX_ABS_DAY] {
            let at = StoryInstant {
                day: d,
                minute: Some(c.hours_per_day() * 60 - 1),
                precision: DatePrecision::Minute,
                circa: true,
            };
            assert!(!c.format(&at).is_empty());
            assert!(!c.format_long(&at).is_empty());
            assert!(!canonical(&at).is_empty());
            let _ = c.parts(d);
            let _ = c.year_marks(-MAX_ABS_DAY, MAX_ABS_DAY, 80);
        }
    }
    let mut cfg = aster();
    cfg.custom.as_mut().unwrap().eras[1].start_year = i64::MAX;
    assert!(Calendar::new(&cfg, Lang::En).is_err());
    let mut cfg = aster();
    cfg.custom.as_mut().unwrap().eras[0].start_year = i64::MIN;
    assert!(Calendar::new(&cfg, Lang::En).is_err());
    let mut cfg = aster();
    cfg.custom.as_mut().unwrap().eras[1].start_year = MAX_ABS_DAY;
    let edge = Calendar::new(&cfg, Lang::En).unwrap();
    assert!(edge.parse(&format!("1 Frostmoon {big} AR")).is_err());
    assert!(parse_canonical("~99999999999").is_err());
}

#[test]
fn long_day_times_keep_order_after_switching_to_a_shorter_day() {
    let mut cfg = twelve_by_thirty();
    cfg.custom.as_mut().unwrap().hours_per_day = 30;
    let long = Calendar::new(&cfg, Lang::En).unwrap();
    let late = long.parse("1 Month 1 1, 25:00").unwrap();
    let early = long.parse("2 Month 1 1, 00:30").unwrap();
    assert!(late.order() < early.order());
    assert!(sort_key(&late) < sort_key(&early));
    let gregorian = cal(CalendarSystem::Gregorian);
    let late_back = parse_canonical(&canonical(&late)).unwrap();
    let early_back = parse_canonical(&canonical(&early)).unwrap();
    assert_eq!(late_back, late);
    assert!(late_back.order() < early_back.order());
    assert!(sort_key(&late_back) < sort_key(&early_back));
    assert!(gregorian.format(&late_back).ends_with("25:00"));
    assert!(gregorian.parse(&canonical(&late)).is_ok());
}
