use super::*;

pub const DRIVE_BOUND: u64 = 100_000;

pub fn drive(
    engine: &mut Engine,
    now: Millis,
    local: &mut dyn Local,
    remote: &mut dyn remote::RemoteExec,
    gov: &mut Governor,
    persist: &mut PersistFn<'_>,
    rng: &mut dyn FnMut() -> u64,
) -> Step {
    drive_bounded(engine, now, local, remote, gov, persist, rng, DRIVE_BOUND)
}

#[allow(clippy::too_many_arguments)]
pub fn drive_bounded(
    engine: &mut Engine,
    now: Millis,
    local: &mut dyn Local,
    remote: &mut dyn remote::RemoteExec,
    gov: &mut Governor,
    persist: &mut PersistFn<'_>,
    rng: &mut dyn FnMut() -> u64,
    bound: u64,
) -> Step {
    let mut ran: u64 = 0;
    loop {
        if engine.has_retry_tap() && gov.retry(now) {
            engine.take_retry_tap();
            engine.apply_retry();
        }
        match engine.poll(now, gov, rng) {
            Step::Io(Io::Local(op)) => {
                if ran >= bound {
                    engine.abort_round();
                    return Step::Wait(engine.wake(now, gov));
                }
                #[cfg(feature = "tomb-proof-for-tests")]
                engine.observe_local_apply(&op, local);
                let reply = local.exec(&op);
                engine.finish(now, Done::Local(reply));
                ran += 1;
            }
            Step::Io(Io::Remote(op)) => {
                if ran >= bound {
                    engine.abort_round();
                    return Step::Wait(engine.wake(now, gov));
                }
                let judged = engine.judge_remote(remote.exec_proven(&op));
                let account_stamp = judged.account_stamp();
                gov.report_judged(now, &op, &judged, rng);
                engine.finish_judged(now, judged);
                if engine.take_bulk_grant() {
                    gov.add_day_allowance(now, 0);
                }
                if engine.take_quota_delete() {
                    gov.note_quota_delete(now, account_stamp);
                }
                ran += 1;
            }
            Step::Persist { state, floor } => {
                if ran >= bound {
                    engine.abort_round();
                    return Step::Wait(engine.wake(now, gov));
                }
                let result = persist(&state, floor);
                engine.finish(now, Done::Persisted(result));
                ran += 1;
            }
            step @ (Step::Ask(_) | Step::Wait(_)) => return step,
        }
    }
}
