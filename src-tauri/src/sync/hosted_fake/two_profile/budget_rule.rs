use super::idle_publish::tick_timers_until;
use super::*;

pub(super) const HOLD_MS: u64 = 30_000;
pub(super) const STEP_MS: u64 = 3 * 3_600_000;

pub(super) fn puts(w: &World) -> usize {
    w.a.ops().iter().filter(|op| **op == "Put").count()
}

pub(super) fn held_edit(w: &mut World, hook: fn(&World) -> &AtomicU64, body: &str) {
    hook(w).store(HOLD_MS, Ordering::SeqCst);
    let scene = w.scene.clone();
    write_scene(&mut w.project_a, &scene, body);
    tick_until(&[&w.a], &w.clock, "the edit's PUT meets its budget", || {
        hook(w).load(Ordering::SeqCst) == 0
    });
}

pub(super) fn writes(w: &World) -> &AtomicU64 {
    &w.a.gate.writes_budget_next_put
}

pub(super) fn file(w: &World) -> &AtomicU64 {
    &w.a.gate.file_budget_next_put
}

pub(super) fn resent_after(w: &World) -> Option<u64> {
    let before = puts(w);
    tick_timers_until(&w.a, &w.clock, HOLD_MS + 30_000, || puts(w) > before)
}

fn writes_admitted_after(w: &World) -> Option<u64> {
    let gov =
        w.a.slot
            .govs()
            .get(&w.account)
            .expect("the account's governor");
    let admits = || {
        gov.lock()
            .admits(w.clock.now(), kalem_sync_engine::model::Lane::Writes)
    };
    assert!(!admits(), "the writes budget holds at the step");
    tick_timers_until(&w.a, &w.clock, HOLD_MS + 30_000, admits)
}

pub(super) fn assert_on_time(took: Option<u64>, what: &str) {
    let took = took.unwrap_or_else(|| panic!("{what}: never within a minute"));
    assert!(
        (HOLD_MS - 2 * TICK_MS..=HOLD_MS + TICK_MS).contains(&took),
        "{what}: {took} ms after the step, not after its {HOLD_MS} ms wait"
    );
}

#[test]
fn a8_fix2_a_wall_step_neither_stretches_nor_shortens_a_short_hold() {
    let Some(mut w) = world(false, "Kitab", |project| {
        add_scene(project, "Opening", "A first line.\n")
    }) else {
        return;
    };
    held_edit(&mut w, writes, "A second line, held.\n");
    w.clock.rewind(STEP_MS);
    assert_on_time(writes_admitted_after(&w), "writes after a step back");
    w.clock.step_forward(STEP_MS);
    tick_until(&[&w.a], &w.clock, "the held edit lands", || {
        w.a.snapshot().book.is_some_and(|book| !book.local_pending)
    });
    held_edit(&mut w, writes, "A third line, held.\n");
    w.clock.step_forward(STEP_MS);
    assert_on_time(resent_after(&w), "a writes-held PUT after a step forward");
    held_edit(&mut w, file, "A fourth line, held.\n");
    w.clock.step_forward(STEP_MS);
    assert_on_time(resent_after(&w), "a file-held PUT after a step forward");
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    w.project_a.close().unwrap();
}
