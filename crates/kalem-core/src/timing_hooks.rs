use std::cell::RefCell;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::Duration;

pub const ENTER_TIMEOUT: Duration = Duration::from_secs(10);
const PAUSE_TIMEOUT: Duration = Duration::from_millis(500);
const MOST_SYNCED_PAUSE_TIMEOUT: Duration = Duration::from_secs(5);

fn pause_timeout(phase: Phase) -> Duration {
    match phase {
        Phase::MostSynced => MOST_SYNCED_PAUSE_TIMEOUT,
        _ => PAUSE_TIMEOUT,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Stage,
    Sign,
    Origin,
    Pack,
    Blob(usize),
    Wake,
    Rewrite,
    Off,
    Close,
    MostSynced,
}

struct Pause {
    phase: Phase,
    entered: SyncSender<()>,
    released: Receiver<()>,
}

thread_local! {
    static PAUSE: RefCell<Option<Pause>> = const { RefCell::new(None) };
}

pub fn arm_phase(phase: Phase, entered: SyncSender<()>, released: Receiver<()>) {
    PAUSE.set(Some(Pause {
        phase,
        entered,
        released,
    }));
}

pub fn is_unarmed() -> bool {
    PAUSE.with_borrow(Option::is_none)
}

pub fn take_armed_is_none() -> bool {
    PAUSE.take().is_none()
}

#[cfg_attr(
    not(unix),
    allow(dead_code, reason = "the model pins run on Unix only")
)]
pub fn during_phase<T: Send>(
    phase: Phase,
    during: impl FnOnce(),
    work: impl FnOnce() -> T + Send,
) -> T {
    std::thread::scope(|scope| {
        let (entered, ready) = mpsc::sync_channel(0);
        let (release, released) = mpsc::sync_channel(0);
        let worker = scope.spawn(move || {
            PAUSE.set(Some(Pause {
                phase,
                entered,
                released,
            }));
            let result = work();
            assert!(PAUSE.take().is_none(), "{phase:?} never entered");
            result
        });
        ready.recv_timeout(ENTER_TIMEOUT).unwrap();
        during();
        release.send(()).expect("the work waits at the phase");
        worker.join().unwrap()
    })
}

pub fn at_phase(phase: Phase) {
    let pause = PAUSE.with_borrow_mut(|armed| {
        armed
            .as_ref()
            .is_some_and(|pause| pause.phase == phase)
            .then(|| armed.take().unwrap())
    });
    if let Some(pause) = pause {
        pause.entered.send(()).unwrap();
        assert!(
            pause.released.recv_timeout(pause_timeout(phase)).is_ok(),
            "{phase:?} outlasted the overlap window"
        );
    }
}

pub mod waits {
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    #[derive(Clone, Copy)]
    pub enum Wait {
        AppLock,
        ProjectLock,
        FileFlush,
        DirectoryFlush,
        StatsAppendFlush,
    }

    impl Wait {
        pub fn measure(self) -> Measurement {
            Measurement {
                site: self,
                started: MEASURE.with(|active| active.get().map(|_| Instant::now())),
            }
        }

        pub const ALL: [Self; 5] = [
            Self::AppLock,
            Self::ProjectLock,
            Self::FileFlush,
            Self::DirectoryFlush,
            Self::StatsAppendFlush,
        ];

        pub fn label(self) -> &'static str {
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
    pub struct Breakdown([Calls; COUNT]);

    impl Breakdown {
        pub fn flush_time(self) -> Duration {
            [
                Wait::FileFlush,
                Wait::DirectoryFlush,
                Wait::StatsAppendFlush,
            ]
            .into_iter()
            .map(|site| self.0[site as usize].elapsed)
            .sum()
        }

        pub fn elapsed(self, site: Wait) -> Duration {
            self.0[site as usize].elapsed
        }

        pub fn count(self, site: Wait) -> usize {
            self.0[site as usize].count
        }

        pub fn set_elapsed(&mut self, site: Wait, duration: Duration) {
            self.0[site as usize].elapsed = duration;
        }

        pub fn assert_flushes(self, file: usize, directory: usize, stats: usize) {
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

    pub struct Measurement {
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

    pub fn capture<T>(run: impl FnOnce() -> T) -> (T, Breakdown) {
        MEASURE.with(|active| {
            assert!(active.replace(Some(Breakdown::default())).is_none());
            let value = run();
            (value, active.take().unwrap())
        })
    }
}
