pub(crate) use crate::core::timing_hooks::waits::{Breakdown, Wait, capture};

pub(crate) fn report(label: &str, samples: &[Breakdown]) {
    for site in Wait::ALL {
        let mut values: Vec<_> = samples.iter().map(|sample| sample.elapsed(site)).collect();
        super::latency(&format!("{label} {}", site.label()), &mut values);
    }
}

pub(crate) fn report_slowest(label: &str, sample: Breakdown) {
    for site in Wait::ALL {
        println!(
            "{label} wall max: {} {:.3} ms ({} calls)",
            site.label(),
            super::ms(sample.elapsed(site)),
            sample.count(site)
        );
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::sync::command_timing_tests::{
        Mode, REAL_DISK_RUNS, Samples, WriteSample, judge_p99_medians,
    };

    fn sample(wall_ms: u64, flush_ms: u64, lock_ms: u64) -> WriteSample {
        let mut breakdown = Breakdown::default();
        breakdown.set_elapsed(Wait::FileFlush, Duration::from_millis(flush_ms));
        breakdown.set_elapsed(Wait::ProjectLock, Duration::from_millis(lock_ms));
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
