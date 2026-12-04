use super::*;

const TODAY: u64 = 20_420;

fn at(day: u64) -> crate::model::WallMillis {
    crate::model::WallMillis::from_unix_ms(day * DAY_MS + 3_600_000)
}

fn key(n: u64) -> Key {
    const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut id = vec![b'a'; 26];
    let mut rest = n;
    for slot in id.iter_mut().rev().skip(1) {
        *slot = ALPHABET[(rest % 32) as usize];
        rest /= 32;
    }
    let text = format!("f/{}", String::from_utf8(id).expect("ascii"));
    Key::parse(&text).expect("a canonical key")
}

fn count_of(activity: &VaultActivity, day: u64, key: &Key) -> Option<u32> {
    activity
        .days()
        .find(|(kept, _)| *kept == day)
        .and_then(|(_, rows)| rows.iter().find(|row| &row.key == key))
        .map(|row| row.count)
}

fn top(activity: &VaultActivity, day: u64) -> Option<Key> {
    let (_, rows) = activity.days().find(|(kept, _)| *kept == day)?;
    rows.iter()
        .max_by_key(|row| row.count)
        .map(|row| row.key.clone())
}

fn round_trip(activity: &VaultActivity) -> VaultActivity {
    let saved = activity
        .to_value()
        .map(|v| v.to_string())
        .unwrap_or_default();
    VaultActivity::parse(&saved)
}

#[test]
fn a_day_with_no_more_files_than_rows_counts_exactly() {
    let mut activity = VaultActivity::default();
    for n in 0..DAY_ROWS as u64 {
        for _ in 0..=n {
            activity.note_transfer(at(TODAY), &key(n), &format!("scenes/{n}.md"));
        }
    }
    for n in 0..DAY_ROWS as u64 {
        assert_eq!(count_of(&activity, TODAY, &key(n)), Some(n as u32 + 1));
    }
}

#[test]
fn the_misra_gries_bound_holds_over_many_streams() {
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        seed >> 33
    };
    for stream in 0..60 {
        let files = 20 + stream * 7;
        let heavy = stream % 5;
        let n = 400 + stream * 40;
        let mut truth: BTreeMap<u64, u32> = BTreeMap::new();
        let mut activity = VaultActivity::default();
        for _ in 0..n {
            let file = if next() % 3 == 0 && heavy > 0 {
                next() % heavy
            } else {
                next() % files
            };
            *truth.entry(file).or_default() += 1;
            activity.note_transfer(at(TODAY), &key(file), "scenes/a.md");
        }
        let slack = n / (ACTIVITY_K as u64 + 1);
        for (file, &count) in &truth {
            let kept = count_of(&activity, TODAY, &key(*file)).unwrap_or(0);
            assert!(kept <= count, "stream {stream}: file {file} inflated");
            assert!(
                u64::from(count) <= u64::from(kept) + slack,
                "stream {stream}: file {file} fell short by more than n/(k + 1)"
            );
            if u64::from(count) > slack {
                assert!(kept > 0, "stream {stream}: heavy file {file} lost its row");
            }
        }
    }
}

#[test]
fn a_loop_between_fresh_files_keeps_its_row_and_ranks_first() {
    let mut activity = VaultActivity::default();
    let looping = key(1_000_000);
    let mut fresh = 0;
    for cycle in 0..40 {
        activity.note_transfer(at(TODAY), &looping, "scenes/loop.md");
        for _ in 0..ACTIVITY_K {
            activity.note_transfer(at(TODAY), &key(fresh), "noise.md");
            fresh += 1;
        }
        assert!(
            count_of(&activity, TODAY, &looping).is_some(),
            "the loop lost its row in cycle {cycle}"
        );
    }
    activity.note_transfer(at(TODAY), &looping, "scenes/loop.md");
    assert_eq!(count_of(&activity, TODAY, &looping), Some(2));
    assert_eq!(top(&activity, TODAY), Some(looping));
}

#[test]
fn a_late_loop_after_saturated_rows_and_interleaved_noise_wins() {
    let mut activity = VaultActivity::default();
    for _ in 0..2 {
        for n in 0..DAY_ROWS as u64 {
            activity.note_transfer(at(TODAY), &key(n), "early.md");
        }
    }
    let looping = key(9_999);
    let mut fresh = 100;
    for _ in 0..200 {
        activity.note_transfer(at(TODAY), &looping, "scenes/loop.md");
        for _ in 0..ACTIVITY_K / 2 {
            activity.note_transfer(at(TODAY), &key(fresh), "noise.md");
            fresh += 1;
        }
    }
    let n = (2 * DAY_ROWS + 200 * (1 + ACTIVITY_K / 2)) as u32;
    assert_eq!(top(&activity, TODAY), Some(looping.clone()));
    assert!(
        count_of(&activity, TODAY, &looping)
            .is_some_and(|shown| shown >= 200 - n / DAY_ROWS as u32)
    );
}

#[test]
fn a_full_day_of_single_files_never_empties_or_inflates() {
    let mut activity = VaultActivity::default();
    for n in 0..=DAY_ROWS as u64 {
        activity.note_transfer(at(TODAY), &key(n), "once.md");
        let (_, rows) = activity.days().next().expect("a day");
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|row| row.count == 1));
    }
    assert_eq!(count_of(&activity, TODAY, &key(DAY_ROWS as u64)), Some(1));
}

#[test]
fn a_backward_clock_step_never_resets_today() {
    let mut activity = VaultActivity::default();
    for day in TODAY - 6..=TODAY {
        activity.note_transfer(at(day), &key(day), "ahead.md");
    }
    let back = TODAY - 7;
    for _ in 0..5 {
        activity.note_transfer(at(back), &key(1), "scenes/a.md");
    }
    assert_eq!(count_of(&activity, back, &key(1)), Some(5));
    assert_eq!(activity.days().count(), 1, "the days ahead went first");
    let mut restarted = round_trip(&activity);
    assert_eq!(restarted, activity);
    restarted.note_transfer(at(back), &key(1), "scenes/a.md");
    assert_eq!(count_of(&restarted, back, &key(1)), Some(6));
}

#[test]
fn days_outside_the_seven_day_window_drop_on_the_next_transfer() {
    let mut activity = VaultActivity::default();
    for day in TODAY - 9..=TODAY {
        activity.note_transfer(at(day), &key(1), "a.md");
    }
    let days: Vec<u64> = activity.days().map(|(day, _)| day).collect();
    assert_eq!(days, (TODAY - 6..=TODAY).collect::<Vec<_>>());
}

#[test]
fn a_long_path_keeps_its_count_and_its_tail() {
    let deep = format!(
        "{}scenes/harbor-arrival.md",
        "a-very-long-folder-name/".repeat(48)
    );
    assert!(deep.len() > 1_000);
    let mut activity = VaultActivity::default();
    for _ in 0..3 {
        activity.note_transfer(at(TODAY), &key(7), &deep);
    }
    assert_eq!(count_of(&activity, TODAY, &key(7)), Some(3));
    let (_, rows) = activity.days().next().expect("a day");
    assert!(rows[0].path.len() <= PATH_HINT_BYTES);
    assert!(rows[0].path.ends_with("scenes/harbor-arrival.md"));
    assert!(rows[0].path.starts_with("a-very-long-folder-name/"));
    assert_eq!(round_trip(&activity), activity);
}

#[test]
fn a_renamed_file_keeps_one_count_under_its_key() {
    let mut activity = VaultActivity::default();
    activity.note_transfer(at(TODAY), &key(3), "draft.md");
    activity.note_transfer(at(TODAY), &key(3), "chapter-1.md");
    let (_, rows) = activity.days().next().expect("a day");
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].count, rows[0].path.as_str()), (2, "chapter-1.md"));
}

#[test]
fn the_largest_block_reads_back_whole() {
    let mut activity = VaultActivity::default();
    activity.note_title(&"\"Ω\" ".repeat(64));
    let folder = format!("{}/", "ü".repeat(60));
    let long = format!("{}{}.md", folder.repeat(5), "ß".repeat(40));
    for day in TODAY - 6..=TODAY {
        for n in 0..DAY_ROWS as u64 {
            activity.note_transfer(at(day), &key(day * 100 + n), &format!("{n}/{long}"));
        }
    }
    let saved = activity.to_value().expect("a block").to_string();
    assert!(saved.len() <= SAVED_BYTES, "{} bytes", saved.len());
    assert_eq!(VaultActivity::parse(&saved), activity);
}

#[test]
fn a_full_block_stays_a_few_kilobytes() {
    let mut activity = VaultActivity::default();
    activity.note_title(&"\"Ω\" ".repeat(64));
    let long = format!("{}/{}.md", "ü".repeat(200), "ß".repeat(200));
    for day in TODAY - 6..=TODAY {
        for n in 0..DAY_ROWS as u64 {
            activity.note_transfer(at(day), &key(day * 100 + n), &format!("{n}/{long}"));
        }
    }
    for rows in activity.days.values_mut() {
        assert_eq!(rows.len(), DAY_ROWS);
        for row in rows {
            row.count = u32::MAX;
        }
    }
    let saved = activity.to_value().expect("a block").to_string();
    assert!(saved.len() <= 12 * 1024, "{} bytes", saved.len());
    assert_eq!(VaultActivity::parse(&saved), activity);
}

#[test]
fn misshapen_blocks_read_as_empty_or_skip_bad_rows() {
    for bad in [
        "",
        "5",
        "[]",
        "{\"v\":\"1\"}",
        "{\"days\":{}}",
        "{\"v\":1,\"days\":7}",
    ] {
        let read = VaultActivity::parse(bad);
        assert!(read.to_value().is_none(), "{bad:?}");
    }
    let oversized = format!("{{\"v\":1,\"pad\":\"{}\"}}", "x".repeat(SAVED_BYTES));
    assert_eq!(VaultActivity::parse(&oversized), VaultActivity::default());
    let k = key(1);
    let rows = format!(
        "[[\"{k}\",\"a.md\",2],[\"{k}\",\"b.md\",9],[\"{b}\",\"c.md\",1],[\"{k2}\",\"\",1],\
         [\"{k3}\",\"d.md\",0],[\"{k4}\",\"e.md\",1.5],\"x\",[\"{k5}\",\"f.md\",3]]",
        k = k.as_str(),
        b = "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
        k2 = key(2).as_str(),
        k3 = key(3).as_str(),
        k4 = key(4).as_str(),
        k5 = key(5).as_str(),
    );
    let read = VaultActivity::parse(&format!(
        "{{\"v\":1,\"days\":{{\"{TODAY}\":{rows},\"x\":[]}}}}"
    ));
    let (_, kept) = read.days().next().expect("a day");
    let kept: Vec<_> = kept
        .iter()
        .map(|row| (row.key.clone(), row.count))
        .collect();
    assert_eq!(kept, vec![(k, 2), (key(5), 3)]);
    let many: Vec<String> = (0..80)
        .map(|n| format!("[\"{}\",\"a.md\",1]", key(n).as_str()))
        .collect();
    let read = VaultActivity::parse(&format!(
        "{{\"v\":1,\"days\":{{\"{TODAY}\":[{}]}}}}",
        many.join(",")
    ));
    assert_eq!(read.days().next().expect("a day").1.len(), DAY_ROWS);
}

#[test]
fn a_newer_format_block_is_kept_byte_for_byte() {
    let newer = r#"{ "v" : 2, "days":{"20420":{"rows":[1, 2,3]}}, "big": 1e999999, "n": 184467440737095516160 }"#;
    let mut activity = VaultActivity::parse(newer);
    activity.note_transfer(at(TODAY), &key(1), "a.md");
    assert!(activity.days().next().is_none());
    assert!(activity.to_value().is_none(), "never rebuilt");
    assert_eq!(activity.newer_text(), Some(newer));
    let oversized = format!("{{\"v\":2,\"pad\":\"{}\"}}", "x".repeat(SAVED_BYTES));
    assert_eq!(VaultActivity::parse(&oversized), VaultActivity::default());
}

#[test]
fn a_shortened_hint_is_marked_through_a_save() {
    let deep = format!("{}scenes/harbor-arrival.md", "folder/".repeat(60));
    let mut activity = VaultActivity::default();
    activity.note_transfer(at(TODAY), &key(1), &deep);
    activity.note_transfer(at(TODAY), &key(2), "scenes/short.md");
    let saved = activity.to_value().expect("a block").to_string();
    assert!(
        saved.contains(",1,1]") && saved.contains("\"scenes/short.md\",1]"),
        "{saved}"
    );
    let read = VaultActivity::parse(&saved);
    let (_, rows) = read.days().next().expect("a day");
    let marks: Vec<bool> = rows.iter().map(|row| row.shortened).collect();
    assert_eq!(marks, vec![true, false]);
    assert_eq!(read, activity);
}

#[test]
fn a_real_loop_always_shows_first() {
    let looping = key(u64::from(u32::MAX));
    let mut noise: Vec<u64> = Vec::new();
    for n in 0..20 {
        noise.extend(std::iter::repeat_n(n, 30));
    }
    noise.extend(100..1_200);
    assert_eq!(noise.len() + 300, 2_000);
    type Order = fn(&[u64]) -> Vec<Option<u64>>;
    let orders: [Order; 4] = [
        |noise| {
            std::iter::repeat_n(None, 300)
                .chain(noise.iter().copied().map(Some))
                .collect()
        },
        |noise| {
            noise
                .iter()
                .copied()
                .map(Some)
                .chain(std::iter::repeat_n(None, 300))
                .collect()
        },
        |noise| {
            let mut out = Vec::new();
            for (i, n) in noise.iter().enumerate() {
                out.push(Some(*n));
                if i % 6 == 5 && out.iter().filter(|x| x.is_none()).count() < 300 {
                    out.push(None);
                }
            }
            while out.iter().filter(|x| x.is_none()).count() < 300 {
                out.push(None);
            }
            out
        },
        |noise| {
            let mut out = Vec::new();
            let mut loops = 0;
            for chunk in noise.chunks(DAY_ROWS) {
                out.extend(chunk.iter().copied().map(Some));
                let burst = 9.min(300 - loops);
                out.extend(std::iter::repeat_n(None, burst));
                loops += burst;
            }
            out.extend(std::iter::repeat_n(None, 300 - loops));
            out
        },
    ];
    for (order, make) in orders.iter().enumerate() {
        let stream = make(&noise);
        assert_eq!(stream.len(), 2_000, "order {order}");
        let mut activity = VaultActivity::default();
        for item in &stream {
            match item {
                None => activity.note_transfer(at(TODAY), &looping, "zz/loop.md"),
                Some(n) => activity.note_transfer(at(TODAY), &key(*n), "a/noise.md"),
            }
        }
        let (_, rows) = activity.days().next().expect("a day");
        let shown = count_of(&activity, TODAY, &looping).expect("the loop keeps its row");
        assert!(
            shown >= 300 - 2_000 / DAY_ROWS as u32,
            "order {order}: at least the bound"
        );
        assert!(
            rows.iter()
                .all(|row| row.key == looping || row.count < shown),
            "order {order}: the loop leads every other row"
        );
    }
}

#[test]
fn accepted_limit_a_narrow_lead_keeps_its_row_but_can_tie() {
    let z = key(999);
    let mut activity = VaultActivity::default();
    activity.note_transfer(at(TODAY), &z, "z.md");
    activity.note_transfer(at(TODAY), &z, "z.md");
    for n in 0..DAY_ROWS as u64 + 3 {
        activity.note_transfer(at(TODAY), &key(n), "a.md");
    }
    assert_eq!(count_of(&activity, TODAY, &z), Some(1));
    let (_, rows) = activity.days().next().expect("a day");
    assert!(rows.iter().all(|row| row.count == 1));
}

#[test]
fn accepted_limit_a_loop_at_the_edge_can_show_low() {
    let looping = key(1_000_000);
    let mut activity = VaultActivity::default();
    let mut fresh = 0;
    for _ in 0..40 {
        activity.note_transfer(at(TODAY), &looping, "loop.md");
        for _ in 0..ACTIVITY_K {
            activity.note_transfer(at(TODAY), &key(fresh), "noise.md");
            fresh += 1;
        }
    }
    activity.note_transfer(at(TODAY), &looping, "loop.md");
    for n in 0..3 {
        for _ in 0..2 {
            activity.note_transfer(at(TODAY), &key(2_000_000 + n), "a.md");
        }
    }
    let shown = count_of(&activity, TODAY, &looping).expect("kept");
    let n = (40 * DAY_ROWS + 1 + 6) as u32;
    assert!(shown >= 41 - n / DAY_ROWS as u32, "within the bound");
    assert!(shown <= 2, "the accepted shortfall");
}

#[test]
fn a_fresh_enrollment_counts_only_its_own_stamps() {
    let mut activity = VaultActivity::default();
    let device = crate::model::DeviceId::parse("devaaaaa").expect("a device");
    let stamp = |counter| Stamp {
        counter,
        device: device.clone(),
    };
    assert!(activity.issued_here(&stamp(1)));
    activity.note_enrollment(40);
    assert!(!activity.issued_here(&stamp(40)));
    assert!(activity.issued_here(&stamp(41)));
    assert_eq!(
        round_trip(&activity),
        VaultActivity::default(),
        "memory only"
    );
}

#[test]
fn titles_are_trimmed_and_bounded_on_a_character() {
    let mut activity = VaultActivity::default();
    activity.note_title("  ");
    assert_eq!(activity.title(), None);
    activity.note_title(&"é".repeat(100));
    let title = activity.title().expect("a title");
    assert!(title.len() <= TITLE_BYTES && title.chars().all(|c| c == 'é'));
}
