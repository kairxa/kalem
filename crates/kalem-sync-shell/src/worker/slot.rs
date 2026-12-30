use super::*;

#[derive(Default)]
pub struct Slot {
    handle: Mutex<Option<Arc<Handle>>>,
    lane: Mutex<Option<Arc<Lane>>>,
    lane_link: LaneLink,
    govs: Govs,
    start: Mutex<()>,
    lock_file: Arc<Mutex<Option<File>>>,
    quitting: AtomicBool,
    account_epoch: Arc<AtomicU64>,
}

impl Slot {
    #[must_use]
    pub fn get(&self) -> Option<Arc<Handle>> {
        lock(&self.handle).clone()
    }

    #[must_use]
    pub fn govs(&self) -> Govs {
        self.govs.clone()
    }

    pub fn start(&self, make: impl FnOnce() -> Option<Start>) -> Option<Arc<Handle>> {
        if let Some(handle) = self.get()
            && !handle.is_dead()
        {
            return Some(handle);
        }
        let _serial = lock(&self.start);
        if self.quitting.load(Ordering::SeqCst) {
            return None;
        }
        if let Some(handle) = self.get() {
            if !handle.is_dead() {
                return Some(handle);
            }
            log("sync: the worker had ended; a new one starts");
        }
        let handle = Arc::new(spawn(
            make()?,
            Arc::clone(&self.lock_file),
            self.govs.clone(),
            Arc::clone(&self.lane_link),
            Arc::clone(&self.account_epoch),
        )?);
        *lock(&self.handle) = Some(Arc::clone(&handle));
        Some(handle)
    }

    pub fn account(
        &self,
        make: impl FnOnce() -> Option<super::account::Start>,
    ) -> Option<Arc<Lane>> {
        if let Some(lane) = lock(&self.lane).clone()
            && !lane.is_dead()
        {
            self.repoint(&lane);
            self.hold_lane(&lane);
            return Some(lane);
        }
        let _serial = lock(&self.start);
        if self.quitting.load(Ordering::SeqCst) {
            return None;
        }
        if let Some(lane) = lock(&self.lane).clone() {
            if !lane.is_dead() {
                self.repoint(&lane);
                self.hold_lane(&lane);
                return Some(lane);
            }
            log("sync: the account lane had ended; a new one starts");
        }
        let lane = Arc::new(super::account::spawn(make()?)?);
        *lock(&self.lane) = Some(Arc::clone(&lane));
        self.repoint(&lane);
        self.hold_lane(&lane);
        Some(lane)
    }

    fn hold_lane(&self, lane: &Arc<Lane>) {
        *lock(&self.lane_link) = Some(Arc::clone(lane));
    }

    fn repoint(&self, lane: &Lane) {
        if let Some(handle) = self.get()
            && !handle.is_dead()
        {
            lane.set_feed(handle);
        }
    }

    pub fn shutdown(&self) {
        let (handle, lane) = {
            let _serial = lock(&self.start);
            let handle = lock(&self.handle).take();
            let lane = lock(&self.lane).take();
            lock(&self.lane_link).take();
            if handle.is_some() || lane.is_some() {
                self.quitting.store(true, Ordering::SeqCst);
            }
            (handle, lane)
        };
        if handle.is_none() && lane.is_none() {
            return;
        }
        let start = Instant::now();
        let bound = handle
            .as_ref()
            .map_or(QUIT_BOUND, |handle| handle.tuning.quit);
        if let Some(lane) = &lane {
            lane.shut();
        }
        if let Some(handle) = &handle {
            handle.shutdown();
        }
        if let Some(lane) = &lane {
            lane.wait_exited(bound.saturating_sub(start.elapsed()));
        }
        let _serial = lock(&self.start);
        self.quitting.store(false, Ordering::SeqCst);
    }
}

fn spawn(
    start: Start,
    lock_file: Arc<Mutex<Option<File>>>,
    govs: Govs,
    lane_link: LaneLink,
    account_epoch: Arc<AtomicU64>,
) -> Option<Handle> {
    static NEXT_SESSION: AtomicU32 = AtomicU32::new(1);
    let session = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    let snapshot = Arc::new(Mutex::new(SyncSnapshot {
        worker_session: session,
        ..SyncSnapshot::not_started()
    }));
    let cancel = Arc::new(DoorCancel::default());
    let phase = Arc::new(AtomicU8::new(PHASE_IDLE));
    let (exit_tx, exit_rx) = mpsc::channel::<()>();
    let tuning = start.tuning.clone();
    let alive = Arc::new(AtomicBool::new(true));
    let watch = tuning.resume_probe.map(|period| {
        (
            tx.clone(),
            Arc::clone(&start.clock),
            period,
            Arc::clone(&alive),
        )
    });
    let account = Arc::new(Mutex::new(AccountSlot::Unread));
    let paths = start.paths.clone();
    let store_fs = Arc::clone(&start.fs);
    let driven: Driven = Arc::new(Mutex::new(Vec::new()));
    let active_bindings: ActiveBindings = Arc::new(Mutex::new(Vec::new()));
    let active_browse_cancel: ActiveBrowseCancel = Arc::new(Mutex::new(None));
    account_epoch.fetch_add(1, Ordering::SeqCst);
    let parts = (
        tx.clone(),
        Arc::clone(&snapshot),
        Arc::clone(&cancel),
        Arc::clone(&phase),
        Arc::clone(&account),
        govs.clone(),
        Arc::clone(&driven),
        Arc::clone(&active_bindings),
        Arc::clone(&account_epoch),
        lane_link,
    );
    let spawned = std::thread::Builder::new()
        .name("kalem-sync".into())
        .spawn(move || {
            let (
                wake_tx,
                out,
                cancel,
                phase,
                account,
                govs,
                driven,
                active_bindings,
                account_epoch,
                lane,
            ) = parts;
            let snapshot = Arc::clone(&out);
            let shared = Lanes {
                wake_tx,
                out,
                cancel,
                phase,
                account,
                govs,
                driven,
                active_bindings,
                account_epoch,
                lane,
            };
            let emit = Arc::clone(&start.emit);
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Worker::new(start, rx, shared, lock_file, session).run();
            }));
            if ran.is_err() {
                log("sync: the worker stopped on a panic");
            }
            let stopped = SyncSnapshot {
                worker_session: session,
                ..SyncSnapshot::not_started()
            };
            *lock(&snapshot) = stopped.clone();
            emit(&stopped);
            alive.store(false, Ordering::SeqCst);
            drop(exit_tx);
        });
    if spawned.is_ok()
        && let Some((tx, clock, period, alive)) = watch
    {
        super::resume::watch(tx, clock, period, alive);
    }
    match spawned {
        Ok(_) => Some(Handle {
            account_epoch,
            tx,
            snapshot,
            cancel,
            phase,
            exited: Mutex::new(Some(exit_rx)),
            tuning,
            account,
            govs,
            books: Mutex::new(BTreeMap::new()),
            paths,
            store_fs,
            driven,
            active_bindings,
            active_browse_cancel,
        }),
        Err(_) => {
            log("sync: the worker thread did not start");
            None
        }
    }
}

pub(super) struct LockGuard {
    pub(super) holder: Arc<Mutex<Option<File>>>,
    pub(super) file: Option<File>,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        if let Some(file) = self.file.take() {
            *lock(&self.holder) = Some(file);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum LockState {
    Untried,
    Held,
    Busy { tried: usize, next: Option<Instant> },
    Unsupported,
}
