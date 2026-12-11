use super::*;

pub(crate) const RESUME_PROBE: Duration = Duration::from_secs(10);

const RESUME_SLACK_MS: u64 = 5_000;

pub(super) fn slept(period: Duration, elapsed_ms: u64) -> bool {
    let period = u64::try_from(period.as_millis()).unwrap_or(u64::MAX);
    elapsed_ms > period.saturating_add(RESUME_SLACK_MS)
}

pub(super) fn watch(tx: Sender<Msg>, clock: Clock, period: Duration, alive: Arc<AtomicBool>) {
    let spawned = std::thread::Builder::new()
        .name("kalem-sync-resume".into())
        .spawn(move || {
            let mut before = clock();
            while alive.load(Ordering::SeqCst) {
                std::thread::sleep(period);
                let now = clock();
                if slept(period, now.as_u64().saturating_sub(before.as_u64()))
                    && tx.send(Msg::Resumed).is_err()
                {
                    return;
                }
                before = now;
            }
        });
    if spawned.is_err() {
        log("sync: the resume watch did not start; a wake waits for the idle cap");
    }
}

impl Worker {
    pub(super) fn resumed(&mut self) {
        log("sync: the device woke from sleep; Sync looks again");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_c4_a_sleep_is_an_elapsed_run_well_past_the_period() {
        let period = Duration::from_secs(10);
        assert!(!slept(period, 10_000), "an ordinary period");
        assert!(!slept(period, 15_000), "a late wake on a loaded machine");
        assert!(slept(period, 15_001), "past the slack");
        assert!(slept(period, 3_600_000), "an hour asleep");
    }

    #[test]
    fn t_c4_the_watch_wakes_the_worker_once_after_a_jump_and_ends_with_it() {
        let at = Arc::new(AtomicU64::new(1_000_000));
        let read = Arc::clone(&at);
        let clock: Clock = Arc::new(move || Millis::from_u64(read.load(Ordering::SeqCst)));
        let alive = Arc::new(AtomicBool::new(true));
        let (tx, rx) = mpsc::channel();
        watch(tx, clock, Duration::from_millis(20), Arc::clone(&alive));
        assert!(
            rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "no wake while the clock stands"
        );
        at.fetch_add(3_600_000, Ordering::SeqCst);
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(Msg::Resumed)
        ));
        assert!(
            rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "one wake per sleep, never the missed periods"
        );
        alive.store(false, Ordering::SeqCst);
        assert!(
            matches!(
                rx.recv_timeout(Duration::from_secs(2)),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ),
            "the watch ends with its worker"
        );
    }
}
