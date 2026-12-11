use super::budget_rule::{HOLD_MS, STEP_MS, held_edit, puts, writes};
use super::idle_publish::tick_timers_until;
use super::*;
use kalem_sync_engine::model::{Key, Lane};
use kalem_sync_engine::remote::{RemoteOp, Reply};

#[test]
fn t_c1_a_held_edit_goes_after_its_hold_while_the_wall_stays_rewound() {
    let Some(mut w) = world(false, "Kitab", |project| {
        add_scene(project, "Opening", "A first line.\n")
    }) else {
        return;
    };
    held_edit(&mut w, writes, "A second line, held.\n");
    w.clock.rewind(STEP_MS);
    let before = puts(&w);
    let took = tick_timers_until(&w.a, &w.clock, HOLD_MS + 30_000, || puts(&w) > before)
        .expect("the held PUT goes again within a minute of the step back");
    assert!(
        (HOLD_MS - 2 * TICK_MS..=HOLD_MS + 2 * TICK_MS).contains(&took),
        "the held PUT went {took} ms after the step back, not after its {HOLD_MS} ms wait"
    );
    tick_until(
        &[&w.a],
        &w.clock,
        "the held edit lands, wall still back",
        || w.a.snapshot().book.is_some_and(|book| !book.local_pending),
    );
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    w.project_a.close().unwrap();
}

#[test]
fn t_c1_a_drained_pace_bucket_after_a_rewind_admits_at_refill() {
    let Some(mut w) = world(false, "Kitab", |project| {
        add_scene(project, "Opening", "A first line.\n")
    }) else {
        return;
    };
    tick_until(&[&w.a], &w.clock, "A settles", || settled(&w.a.snapshot()));
    let gov =
        w.a.slot
            .govs()
            .get(&w.account)
            .expect("the account's governor");
    let op = RemoteOp::Get {
        key: Key::parse(&format!("f/{}", "a".repeat(26))).expect("a test key"),
    };
    let listed = Ok(Reply::Listed {
        items: Vec::new(),
        next: None,
        cursor: None,
    });
    {
        let mut gov = gov.lock();
        let now = w.clock.now();
        let day = gov.request_day(now);
        gov.set_reserved(day, 5_000);
        while gov.admits(now, Lane::Writes) {
            gov.report_remote(now, &op, &listed, &mut || 0);
        }
    }
    w.clock.rewind(STEP_MS);
    let now = w.clock.now();
    let wake = gov.lock().wait_until(now, Lane::Writes);
    assert!(
        wake.is_some_and(|at| at > now && at.as_u64() - now.as_u64() <= 1_000),
        "one future wake at the refill, not at once and not hours out: {wake:?} from {now:?}"
    );
    let before = puts(&w);
    let scene = w.scene.clone();
    write_scene(
        &mut w.project_a,
        &scene,
        "A second line, after the drain.\n",
    );
    let took = tick_timers_until(&w.a, &w.clock, 30_000, || puts(&w) > before);
    assert!(
        took.is_some(),
        "the edit's PUT goes at the refill with the wall still back"
    );
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    w.project_a.close().unwrap();
}

#[test]
fn t_c1_wall_steps_mid_debounce_change_no_wait() {
    let Some(mut w) = world(false, "Kitab", |project| {
        add_scene(project, "Opening", "A first line.\n")
    }) else {
        return;
    };
    tick_until(&[&w.a], &w.clock, "A settles", || settled(&w.a.snapshot()));
    for (i, step) in [(1_u32, -1_i8), (2, 1)] {
        let scene = w.scene.clone();
        let before = puts(&w);
        write_scene(
            &mut w.project_a,
            &scene,
            &format!("Edit {i}, across a step.\n"),
        );
        if step < 0 {
            w.clock.rewind(STEP_MS);
        } else {
            w.clock.step_forward(STEP_MS);
        }
        let took = tick_timers_until(&w.a, &w.clock, 30_000, || puts(&w) > before);
        assert!(
            took.is_some(),
            "edit {i}: the PUT goes within the ordinary debounce after the wall step"
        );
    }
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    w.project_a.close().unwrap();
}

const APART_ELAPSED: u64 = 5_000_000;

#[test]
fn t_c2_the_calendar_edges_read_the_wall_not_the_elapsed_clock() {
    let clock = VClock::apart(APART_ELAPSED, super::super::NOW);
    let Some(w) = world_on(clock, false, "Kitab", "kitab", None, |project| {
        add_scene(project, "Opening", "A first line.\n")
    }) else {
        return;
    };
    let mut w = w;
    let wall_day = super::super::NOW / 86_400_000;
    let state =
        w.a.paths
            .vault(&w.account, &w.rpid)
            .expect("A's state path");
    let days: Vec<u64> = store::read_activity(&StdFs, &state)
        .days()
        .map(|(day, _)| day)
        .collect();
    assert_eq!(days, [wall_day], "A's upload counts on the wall's UTC day");
    let (root_b, mut project_b) = fetch_and_open(&w);
    tick_until(&[&w.a, &w.b], &w.clock, "B converges", || {
        settled(&w.b.snapshot()) && tree(&root_b) == tree(&w.root_a)
    });
    let scene = w.scene.clone();
    write_scene(&mut w.project_a, &scene, "A has rain.\n");
    write_scene(&mut project_b, &scene, "B has wind.\n");
    let copy = std::cell::RefCell::new(None);
    tick_until(
        &[&w.a, &w.b],
        &w.clock,
        "the clash leaves a conflict copy",
        || {
            *copy.borrow_mut() = [&w.project_a, &project_b].iter().find_map(|project| {
                project
                    .shared()
                    .conflicts_list()
                    .unwrap()
                    .into_iter()
                    .find(|copy| copy.source == ConflictSource::KalemSync)
            });
            copy.borrow().is_some()
        },
    );
    let found = copy.into_inner().expect("a copy").found_at;
    let wall_date = chrono::DateTime::from_timestamp_millis(super::super::NOW as i64)
        .unwrap()
        .format("%Y-%m-%d")
        .to_string();
    assert!(
        found.starts_with(&wall_date),
        "the copy is named by the wall's date {wall_date}, not the elapsed clock's: {found}"
    );
    w.shutdown(project_b);
}

type Hook = fn(&World) -> &AtomicU64;

#[test]
fn t_c3_a_wall_step_inside_the_refused_put_moves_no_hold() {
    use super::budget_rule::{assert_on_time, file, resent_after};
    let Some(mut w) = world(false, "Kitab", |project| {
        add_scene(project, "Opening", "A first line.\n")
    }) else {
        return;
    };
    let cases: [(Hook, bool, &str); 4] = [
        (writes, true, "writes, step back"),
        (writes, false, "writes, step forward"),
        (file, true, "file, step back"),
        (file, false, "file, step forward"),
    ];
    for (i, (hook, back, what)) in cases.into_iter().enumerate() {
        let clock = w.clock.clone();
        *w.a.gate.step_in_held_put.lock().unwrap() = Some(Box::new(move || {
            if back {
                clock.rewind(STEP_MS);
            } else {
                clock.step_forward(STEP_MS);
            }
        }));
        held_edit(&mut w, hook, &format!("Line {i}, held across a step.\n"));
        assert!(
            w.a.gate.step_in_held_put.lock().unwrap().is_none(),
            "{what}: the step ran inside the refused PUT"
        );
        assert_on_time(resent_after(&w), what);
        tick_until(&[&w.a], &w.clock, "the held edit lands", || {
            w.a.snapshot().book.is_some_and(|book| !book.local_pending)
        });
    }
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    w.project_a.close().unwrap();
}

#[test]
fn t_c4_after_a_sleep_past_its_hold_the_first_turn_after_waking_sends() {
    let clock = VClock::new(super::super::NOW).watched(Duration::from_millis(100));
    let Some(mut w) = world_on(clock, false, "Kitab", "kitab", None, |project| {
        add_scene(project, "Opening", "A first line.\n")
    }) else {
        return;
    };
    held_edit(&mut w, writes, "A second line, held across a sleep.\n");
    super::idle_publish::settled_after_refresh(&w.a);
    std::thread::sleep(Duration::from_millis(500));
    let before = puts(&w);
    w.clock.advance(3_600_000);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while puts(&w) == before && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(
        puts(&w) > before,
        "the first turn after the wake sends the PUT the sleep outlasted"
    );
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    w.project_a.close().unwrap();
}

#[test]
fn t_fix3_an_idle_device_reserves_on_the_corrected_wall_day() {
    let Some(w) = world(false, "Kitab", |project| {
        add_scene(project, "Opening", "A first line.\n")
    }) else {
        return;
    };
    tick_until(&[&w.a], &w.clock, "A settles", || settled(&w.a.snapshot()));
    let device = w.a.paths.device(&w.account).expect("A's device file");
    let read_day = move || {
        let bytes = std::fs::read(&device).expect("the device file");
        kalem_sync_engine::state::DeviceState::parse(&bytes)
            .expect("it parses")
            .day
            .map(|bound| bound.utc_day)
    };
    let today = (w.clock.wall())().unix_ms() / 86_400_000;
    assert_eq!(read_day(), Some(today), "A's bound is on today");
    let seen = Arc::new(Mutex::new(Vec::new()));
    for door in w.a.doors_built.lock().unwrap().iter() {
        let (seen, read_day) = (Arc::clone(&seen), read_day.clone());
        door.on_account_reply(Arc::new(move |req, _| {
            if req.path().starts_with("/v1/vaults") {
                seen.lock().unwrap().push(read_day());
            }
            false
        }));
    }
    w.clock.step_forward(86_400_000);
    let took = tick_timers_until(&w.a, &w.clock, 120_000, || !seen.lock().unwrap().is_empty());
    assert!(took.is_some(), "the idle worker polled the vaults");
    assert_eq!(
        seen.lock().unwrap()[0],
        Some(today + 1),
        "the vaults poll went out before the corrected day's bound was on disk"
    );
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    w.project_a.close().unwrap();
}
