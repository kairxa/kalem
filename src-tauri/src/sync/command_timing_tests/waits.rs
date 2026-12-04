use std::cell::Cell;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(crate) enum Wait {
    AppLock,
    ProjectLock,
    FileFlush,
    DirectoryFlush,
    StatsAppendFlush,
}

impl Wait {
    pub(crate) fn measure(self) -> Measurement {
        Measurement {
            site: self,
            started: MEASURE.with(|active| active.get().map(|_| Instant::now())),
        }
    }

    const ALL: [Self; 5] = [
        Self::AppLock,
        Self::ProjectLock,
        Self::FileFlush,
        Self::DirectoryFlush,
        Self::StatsAppendFlush,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::AppLock => "AppState lock",
            Self::ProjectLock => "project lock",
            Self::FileFlush => "temporary file fsync",
            Self::DirectoryFlush => "directory fsync",
            Self::StatsAppendFlush => "stats append fsync",
        }
    }
}

const COUNT: usize = Wait::ALL.len();
#[derive(Clone, Copy, Default)]
struct Calls {
    elapsed: Duration,
    count: usize,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Breakdown([Calls; COUNT]);

impl Breakdown {
    pub(crate) fn flush_time(self) -> Duration {
        [
            Wait::FileFlush,
            Wait::DirectoryFlush,
            Wait::StatsAppendFlush,
        ]
        .into_iter()
        .map(|site| self.0[site as usize].elapsed)
        .sum()
    }

    pub(crate) fn assert_flushes(self, file: usize, directory: usize, stats: usize) {
        assert_eq!(
            self.0[Wait::FileFlush as usize].count,
            file,
            "file flush count"
        );
        assert_eq!(
            self.0[Wait::DirectoryFlush as usize].count,
            directory,
            "directory flush count"
        );
        assert_eq!(
            self.0[Wait::StatsAppendFlush as usize].count,
            stats,
            "stats append flush count"
        );
    }
}

thread_local! {
    static MEASURE: Cell<Option<Breakdown>> = const { Cell::new(None) };
}

pub(crate) struct Measurement {
    site: Wait,
    started: Option<Instant>,
}

impl Drop for Measurement {
    fn drop(&mut self) {
        if let Some(started) = self.started {
            MEASURE.with(|active| {
                let mut durations = active.get().unwrap();
                let calls = &mut durations.0[self.site as usize];
                calls.elapsed += started.elapsed();
                calls.count += 1;
                active.set(Some(durations));
            });
        }
    }
}

pub(crate) fn capture<T>(run: impl FnOnce() -> T) -> (T, Breakdown) {
    MEASURE.with(|active| {
        assert!(active.replace(Some(Breakdown::default())).is_none());
        let value = run();
        (value, active.take().unwrap())
    })
}

pub(crate) fn report(label: &str, samples: &[Breakdown]) {
    for site in Wait::ALL {
        let mut values: Vec<_> = samples
            .iter()
            .map(|sample| sample.0[site as usize].elapsed)
            .collect();
        super::latency(&format!("{label} {}", site.label()), &mut values);
    }
}

pub(crate) fn report_slowest(label: &str, sample: Breakdown) {
    for site in Wait::ALL {
        let calls = sample.0[site as usize];
        println!(
            "{label} wall max: {} {:.3} ms ({} calls)",
            site.label(),
            super::ms(calls.elapsed),
            calls.count
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::command_timing_tests::{
        Mode, REAL_DISK_RUNS, Samples, WriteSample, judge_p99_medians,
    };

    fn sample(wall_ms: u64, flush_ms: u64, lock_ms: u64) -> WriteSample {
        let mut breakdown = Breakdown::default();
        breakdown.0[Wait::FileFlush as usize].elapsed = Duration::from_millis(flush_ms);
        breakdown.0[Wait::ProjectLock as usize].elapsed = Duration::from_millis(lock_ms);
        WriteSample {
            elapsed: Duration::from_millis(wall_ms),
            breakdown,
        }
    }

    fn check(write: Vec<WriteSample>) {
        let count = write.len();
        Samples {
            read: vec![Duration::ZERO; count],
            write,
        }
        .check(Mode::RealDisk, "budget pin", count)
        .unwrap_or_else(|error| panic!("{error}"));
    }

    #[test]
    fn real_disk_budget_charges_only_work_to_the_100_ms_limit() {
        let mut writes: Vec<_> = (0..99).map(|_| sample(30, 10, 0)).collect();
        writes.push(sample(125, 25, 0));
        check(writes);
    }

    #[test]
    #[should_panic(expected = "outside its flushes exceeded 100 ms")]
    fn real_disk_budget_charges_lock_waits() {
        check(vec![sample(125, 24, 101)]);
    }

    #[test]
    #[should_panic(expected = "p99 median of 3 runs exceeded 30 ms")]
    fn real_disk_budget_caps_wall_p99_even_when_flushes_dominate() {
        for _ in 0..REAL_DISK_RUNS {
            let mut writes: Vec<_> = (0..98).map(|_| sample(10, 0, 0)).collect();
            writes.extend([sample(31, 30, 0), sample(99, 98, 0)]);
            check(writes);
        }
        let failures = judge_p99_medians(&["budget pin"]);
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
