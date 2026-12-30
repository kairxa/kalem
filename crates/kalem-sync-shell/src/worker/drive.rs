use super::*;

#[path = "drive_clock.rs"]
mod clock;
#[path = "drive_dispatch.rs"]
mod dispatch;
#[path = "drive_live.rs"]
mod live_io;
#[path = "drive_network.rs"]
mod network;
#[path = "drive_status.rs"]
mod status;

#[cfg(test)]
use self::live_io::{Recheck, recheck_kind};
#[cfg(test)]
use self::status::deleted_on;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Wake {
    Now,
    At(Millis),
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Net {
    Ok,
    Lost,
    Quiet,
}

impl Net {
    pub(super) fn of_remote(result: &Result<Reply, Fault>, cancelled: bool) -> Self {
        match result {
            Ok(_) => Self::Ok,
            Err(Fault::Cancelled | Fault::BrowseTooLarge) => Self::Quiet,
            Err(Fault::Lost | Fault::UnusableResponse | Fault::Edge | Fault::Busy { .. }) => {
                if cancelled {
                    Self::Quiet
                } else {
                    Self::Lost
                }
            }
            Err(Fault::Refused(status)) if *status >= 500 => {
                if cancelled {
                    Self::Quiet
                } else {
                    Self::Lost
                }
            }
            Err(Fault::Refused(_) | Fault::MissingWriteEpoch) => Self::Quiet,
            Err(_) => Self::Ok,
        }
    }
}

#[derive(Clone)]
pub(super) struct Ack(Rc<RefCell<Option<Countdown>>>);

type Countdown = (usize, Sender<()>);

impl Ack {
    fn after(n: usize, done: Sender<()>) -> Self {
        Self(Rc::new(RefCell::new(Some((n.max(1), done)))))
    }

    pub(super) fn fire(&self) {
        let mut slot = self.0.borrow_mut();
        if let Some((left, _)) = slot.as_mut() {
            *left -= 1;
            if *left == 0
                && let Some((_, done)) = slot.take()
            {
                let _ = done.send(());
            }
        }
    }
}

pub(super) struct Closing {
    pub(super) deadline: Instant,
    pub(super) acks: Vec<Ack>,
    pub(super) merged: bool,
}

pub(super) struct Join {
    pub(super) handle: String,
    pub(super) question: u32,
    pub(super) key: String,
    pub(super) book: OpenBook,
    pub(super) account: String,
    pub(super) rpid: String,
    pub(super) title: String,
    pub(super) excluded: Option<String>,
}

pub(super) struct Added {
    pub(super) account: String,
    pub(super) rpid: String,
    pub(super) key: Option<String>,
    pub(super) saw_state: Option<bool>,
}

pub(super) struct Vault {
    pub(super) shared: Arc<Shared>,
    pub(super) account: String,
    pub(super) rpid: String,
    pub(super) book_instance: String,
    pub(super) binding_nonce: String,
    pub(super) key: Option<String>,
    pub(super) saw_state: Option<bool>,
    pub(super) awaiting: bool,
    pub(super) history_grant: Option<u64>,
    pub(super) history_replay: Option<super::history_replay::HistoryReplay>,
    pub(super) online_history_cache: super::history_browse::OnlineHistoryCache,
    pub(super) driver: Option<Driver<Persist>>,
    pub(super) remote: Option<Box<dyn VaultRemote>>,
    pub(super) keys: SyncKeys,
    pub(super) keys_remote: bool,
    pub(super) device_error: Option<SyncStateError>,
    pub(super) want_open: bool,
    pub(super) network_wait: bool,
    pub(super) wake: Wake,
    pub(super) ask: Option<(u32, Ask)>,
    pub(super) closing: Option<Closing>,
    pub(super) rewaits: u8,
}

pub(super) struct Poll {
    pub(super) next_at: Millis,
    pub(super) etag: Option<String>,
    pub(super) cursors: std::collections::BTreeMap<String, String>,
}

pub(super) struct AccountCtx {
    pub(super) account: String,
    pub(super) token: Zeroizing<String>,
    pub(super) gov: SharedGovernor,
    pub(super) door: Http,
    pub(super) live: Option<Live>,
    pub(super) last_live: Option<Instant>,
    pub(super) owner: Rc<RefCell<DeviceOwner>>,
    pub(super) not_saved: bool,
    pub(super) not_saved_error: Option<std::io::ErrorKind>,
    pub(super) poll: Option<Poll>,
    pub(super) next_recheck: Option<Millis>,
    pub(super) notices_rev: Option<String>,
    pub(super) live_off: bool,
}

pub(super) struct Worker {
    rx: Receiver<Msg>,
    pub(super) waker: Waker,
    woken: Arc<AtomicBool>,
    pub(super) history_waker: Waker,
    pub(super) history_woken: Arc<AtomicBool>,
    pub(super) doors: Rc<dyn Doors + Send>,
    pub(super) paths: SyncPaths,
    pub(super) fs: Arc<dyn ProjectFs>,
    pub(super) clock: Clock,
    pub(super) wall: WallClock,
    pub(super) tuning: Tuning,
    out: Arc<Mutex<SyncSnapshot>>,
    driven: Driven,
    pub(super) active_bindings: ActiveBindings,
    pub(super) account_epoch: Arc<AtomicU64>,
    published: SyncSnapshot,
    session: u32,
    question: u32,
    pub(super) answer_done: Option<SyncAnswerDone>,
    retry_pending: bool,
    retry_throttled: Option<u32>,
    emit: Emit,
    emit_due: Option<Instant>,
    pub(super) cancel: Arc<DoorCancel>,
    pub(super) phase: Arc<AtomicU8>,
    #[cfg(test)]
    pub(super) settled: Vec<Sender<()>>,
    lock_state: LockState,
    focus_pending: bool,
    #[cfg(any(test, target_os = "android"))]
    pub(super) app_background: bool,
    rewait_logged: bool,
    pub(super) vaults: Vec<Vault>,
    pub(super) vault_usage: BTreeMap<String, BTreeMap<String, (Millis, SyncHostedVaultUsage)>>,
    pub(super) ctx: Option<AccountCtx>,
    pub(super) shutting: Option<Vec<Sender<()>>>,
    pub(super) account: Arc<Mutex<AccountSlot>>,
    pub(super) govs: Govs,
    pub(super) lane: LaneLink,
    pub(super) account_state: Option<SyncAccountState>,
    pub(super) delete_on: Option<u64>,
    pub(super) delete_on_seq: u64,
    pub(super) account_usage_stamp: Option<AccountStamp>,
    pub(super) net_fail_since: Option<Millis>,
    pub(super) net_fails: u32,
    pub(super) net_fail_last: Option<Millis>,
    os_reported_down: bool,
    recovery_hint_used: bool,
    last_poll: Option<Millis>,
    pub(super) keychain_ok: bool,
    last_recheck: Option<Millis>,
    pub(super) jobs: std::collections::VecDeque<Job>,
    pub(super) enable: SyncEnable,
    pub(super) enable_done: u64,
    pub(super) enable_request: Option<String>,
    pub(super) fetch: SyncFetch,
    pub(super) fetch_done: u64,
    pub(super) join: Option<Join>,
    pub(super) reopen_pending: std::collections::BTreeSet<String>,
    pub(super) wrong_book: Option<super::recovery::WrongBook>,
    pub(super) context_change: u64,
    pub(super) enabling_book: Option<Arc<Shared>>,
    pub(super) history_closes: super::history_consent::PendingCloses,
    pub(super) active_browse: Option<super::history_browse::ActiveBrowse>,
    pub(super) browse_cursors: super::history_browse::BrowseCursorStore,
    browse_live_streak: u8,
    pub(super) rng: SplitMix64,
    // adr:sync-runtime-quirks
    lock_file: LockGuard,
}

pub(super) struct Lanes {
    pub(super) wake_tx: Sender<Msg>,
    pub(super) out: Arc<Mutex<SyncSnapshot>>,
    pub(super) cancel: Arc<DoorCancel>,
    pub(super) phase: Arc<AtomicU8>,
    pub(super) account: Arc<Mutex<AccountSlot>>,
    pub(super) govs: Govs,
    pub(super) driven: Driven,
    pub(super) active_bindings: ActiveBindings,
    pub(super) account_epoch: Arc<AtomicU64>,
    pub(super) lane: LaneLink,
}

pub(crate) fn hand_get(
    remote: &mut dyn VaultRemote,
    gov: &SharedGovernor,
    clock: &Clock,
    key: Key,
    rng: &mut SplitMix64,
) -> Option<Result<Reply, Fault>> {
    let op = RemoteOp::Get { key };
    let now = clock();
    if !gov.lock_current()?.admits(now, op.lane()) {
        return None;
    }
    let response = remote.exec_at(now, &op);
    let at = clock();
    gov.report_for_session(at, Some(op.lane()), |gov| {
        gov.report_remote_result(at, &op, &response, &mut || rng.next_u64());
    });
    Some(response.result)
}

pub fn fresh_state(device: DeviceId) -> SyncState {
    SyncState {
        device,
        lamport: 0,
        lease: 0,
        entries: std::collections::BTreeMap::new(),
        pending: std::collections::BTreeMap::new(),
        applying: std::collections::BTreeMap::new(),
        parked: std::collections::BTreeMap::new(),
        strays: std::collections::BTreeMap::new(),
        cursor: None,
        pause: None,
        bulk_keep: std::collections::BTreeSet::new(),
        opaque_hold: std::collections::BTreeSet::new(),
        first_sync: None,
        first_sync_cleanup: Default::default(),
        remote_missing: Default::default(),
        adopted_reports: std::collections::BTreeMap::new(),
        eol_forms: std::collections::BTreeMap::new(),
        activity: Default::default(),
        history: Default::default(),
        provisional: false,
    }
}
fn finish_logged(
    driver: Option<&mut Driver<Persist>>,
    at: Millis,
    response: RemoteResult,
    history_log: Option<crate::hosted::HistoryLog>,
) -> bool {
    match driver {
        Some(driver) => driver.finish_proven_logged(at, response, history_log),
        None => {
            if let Some(log) = history_log {
                log.end(&response.result);
            }
            false
        }
    }
}

fn coalesced_wake(tx: Sender<Msg>, message: fn() -> Msg) -> (Arc<AtomicBool>, Waker) {
    let pending = Arc::new(AtomicBool::new(false));
    let armed = Arc::clone(&pending);
    let wake = Arc::new(move || {
        if !armed.swap(true, Ordering::SeqCst) {
            let _ = tx.send(message());
        }
    });
    (pending, wake)
}

impl Worker {
    pub(super) fn new(
        start: Start,
        rx: Receiver<Msg>,
        lanes: Lanes,
        holder: Arc<Mutex<Option<File>>>,
        session: u32,
    ) -> Self {
        let Lanes {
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
        } = lanes;
        let (woken, waker) = coalesced_wake(wake_tx.clone(), || Msg::Wake);
        let (history_woken, history_waker) = coalesced_wake(wake_tx, || Msg::HistoryWake);
        let current = current_account_of(&account, start.fs.as_ref(), &start.paths);
        let account_state = current.as_deref().and_then(|current| {
            start.doors.token(current).map(|_| SyncAccountState {
                view: None,
                kit_pending: start.doors.kit_pending(current),
                keys_store: SyncKeysStore::Keychain,
                kit_saved_day: start.doors.kit_saved_day(current),
            })
        });
        let delete_on = current
            .as_deref()
            .and_then(|current| store::delete_on_of(start.fs.as_ref(), &start.paths, current));
        let keychain_ok = start.doors.keychain_ok();
        Self {
            rx,
            waker,
            woken,
            history_waker,
            history_woken,
            doors: Rc::from(start.doors),
            paths: start.paths,
            fs: start.fs,
            clock: start.clock,
            wall: start.wall,
            tuning: start.tuning,
            out,
            driven,
            active_bindings,
            account_epoch,
            published: SyncSnapshot::not_started(),
            session,
            question: 0,
            answer_done: None,
            retry_pending: false,
            retry_throttled: None,
            emit: start.emit,
            emit_due: None,
            cancel,
            phase,
            #[cfg(test)]
            settled: Vec::new(),
            lock_state: LockState::Untried,
            focus_pending: false,
            #[cfg(any(test, target_os = "android"))]
            app_background: false,
            rewait_logged: false,
            vaults: Vec::new(),
            vault_usage: BTreeMap::new(),
            ctx: None,
            shutting: None,
            account,
            govs,
            lane,
            account_state,
            delete_on,
            delete_on_seq: 0,
            account_usage_stamp: None,
            net_fail_since: None,
            net_fails: 0,
            net_fail_last: None,
            os_reported_down: false,
            recovery_hint_used: false,
            last_poll: None,
            keychain_ok,
            last_recheck: None,
            jobs: std::collections::VecDeque::new(),
            enable: SyncEnable::Idle,
            enable_done: 0,
            enable_request: None,
            fetch: SyncFetch::Idle,
            fetch_done: 0,
            join: None,
            reopen_pending: std::collections::BTreeSet::new(),
            wrong_book: None,
            context_change: 0,
            enabling_book: None,
            history_closes: Default::default(),
            active_browse: None,
            browse_cursors: Default::default(),
            browse_live_streak: 0,
            rng: SplitMix64::new(rand::random::<u64>()),
            lock_file: LockGuard { holder, file: None },
        }
    }

    pub(super) fn accepts_jobs(&self) -> bool {
        self.lock_state == LockState::Held && self.shutting.is_none()
    }

    pub(super) fn publish_now(&mut self) {
        self.emit_due = Some(Instant::now());
        self.publish();
    }

    pub(super) fn run(&mut self) {
        self.take_lock();
        loop {
            loop {
                match self.rx.try_recv() {
                    Ok(msg) => self.handle(msg),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if self.shutting.is_some() && self.vaults.is_empty() {
                self.publish();
                return;
            }
            self.retry_lock_when_due();
            self.drop_closed_books();
            let held = self.lock_state == LockState::Held;
            if self.accepts_jobs()
                && let Some(job) = self.next_job()
            {
                self.publish();
                let enable = matches!(&job, Job::Enable { .. });
                let enable_done = self.enable_done;
                self.run_job(job);
                if enable && self.enable_done != enable_done {
                    self.publish_now();
                    crate::log_timing(format_args!("enable reply emitted"));
                }
            }
            if held {
                self.open_waiting();
            }
            let worked = held && self.turn();
            let quiet =
                held && self.shutting.is_none() && self.vaults.iter().all(|v| v.closing.is_none());
            if quiet
                && self.live_due()
                && let Some(msg) = self.step_live()
            {
                self.handle(msg);
            }
            if quiet && !self.is_backgrounded() {
                self.poll_vaults_when_due();
                self.recheck_when_due();
            }
            let discovered = quiet && self.turn_history();
            let live_active = worked || discovered;
            if live_active && self.has_ready_browse() {
                self.browse_live_streak = self.browse_live_streak.saturating_add(1);
            } else if !self.has_ready_browse() {
                self.browse_live_streak = 0;
            }
            let browse_due =
                quiet && self.has_ready_browse() && (!live_active || self.browse_live_streak >= 4);
            let browsed = if browse_due {
                self.browse_live_streak = 0;
                self.step_history_browse()
            } else {
                false
            };
            self.publish();
            let jobs_due = held && self.shutting.is_none() && self.has_ready_job();
            if worked
                || discovered
                || browsed
                || jobs_due
                || self.any_due()
                || (quiet && self.has_ready_browse())
            {
                continue;
            }
            #[cfg(test)]
            for done in self.settled.drain(..) {
                let _ = done.send(());
            }
            match self.rx.recv_timeout(self.idle_wait()) {
                Ok(msg) => self.handle(msg),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    pub(super) fn take_lock(&mut self) {
        if let Some(file) = lock(&self.lock_file.holder).take() {
            self.lock_file.file = Some(file);
            self.lock_state = LockState::Held;
            return;
        }
        let tried = match self.lock_state {
            LockState::Busy { tried, .. } => tried,
            _ => 0,
        };
        let opened = self.fs.create_dir_all(self.paths.root()).and_then(|()| {
            File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(self.paths.lock())
        });
        let file = match opened {
            Ok(file) => file,
            Err(e) => {
                log(&format!(
                    "sync: the lock file cannot be opened ({:?}); Sync stays off",
                    e.kind()
                ));
                self.lock_state = LockState::Unsupported;
                return;
            }
        };
        match (self.tuning.try_lock)(&file) {
            Ok(()) => {
                if tried > 0 {
                    log("sync: the lock file is free again; Sync runs");
                }
                self.lock_file.file = Some(file);
                self.lock_state = LockState::Held;
            }
            Err(TryLockError::WouldBlock) => {
                if tried == 0 {
                    log("sync: another Kalem window holds this profile's Sync; Sync is off here");
                }
                let next = self
                    .tuning
                    .lock_retries
                    .get(tried)
                    .map(|wait| Instant::now() + *wait);
                self.lock_state = LockState::Busy {
                    tried: tried + 1,
                    next,
                };
            }
            Err(TryLockError::Error(e)) => {
                log(&format!(
                    "sync: the app-data filesystem has no file locks ({:?}); Sync stays off",
                    e.kind()
                ));
                self.lock_state = LockState::Unsupported;
            }
        }
    }

    pub(super) fn read_lane(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            self.handle(msg);
        }
    }

    pub(super) fn retry_lock_when_due(&mut self) {
        if let LockState::Busy { next: Some(at), .. } = self.lock_state
            && Instant::now() >= at
        {
            self.take_lock();
        }
    }

    pub(super) fn any_due(&self) -> bool {
        self.lock_state == LockState::Held && self.due_vault(self.now()).is_some()
    }
    pub(super) fn turn(&mut self) -> bool {
        let now = self.now();
        let Some(mut i) = self.due_vault(now) else {
            return false;
        };
        if self.vaults[i]
            .closing
            .as_ref()
            .is_some_and(|c| Instant::now() >= c.deadline)
        {
            self.close_vault(i);
            return true;
        }
        if !self.door_ready(now) {
            if self.vaults[i].closing.is_some() {
                if !self.step_history_replay(i, now) {
                    self.close_vault(i);
                }
            } else {
                self.vaults[i].wake = Wake::Idle;
            }
            return true;
        }
        self.sync_gov_wall(now);
        self.reserve(now);
        self.phase.store(PHASE_VAULT, Ordering::SeqCst);
        let step = match self.vaults[i].driver.as_mut() {
            Some(driver) => {
                let step = driver.next(now);
                if std::mem::take(&mut self.retry_pending) && driver.engine().has_retry_tap() {
                    self.retry_throttled =
                        Some(self.retry_throttled.unwrap_or_default().wrapping_add(1));
                }
                step
            }
            None => {
                self.phase.store(PHASE_IDLE, Ordering::SeqCst);
                return false;
            }
        };
        match step {
            Next::Remote(op) => {
                let shared = Arc::clone(&self.vaults[i].shared);
                let rpid = self.vaults[i].rpid.clone();
                let history = self.vaults[i].history_handoff_token(&op);
                self.read_lane();
                let Some(found) = self.vaults.iter().position(|v| {
                    Arc::ptr_eq(&v.shared, &shared) && v.rpid == rpid && v.driver.is_some()
                }) else {
                    self.phase.store(PHASE_IDLE, Ordering::SeqCst);
                    return true;
                };
                i = found;
                let closing = self.vaults[i].closing.as_ref().map(|c| c.deadline);
                if closing.is_some_and(|deadline| Instant::now() >= deadline) {
                    self.phase.store(PHASE_IDLE, Ordering::SeqCst);
                    self.close_vault(i);
                    return true;
                }
                let vault = &mut self.vaults[i];
                if let Some(interval) = history
                    && !vault.admit_history_handoff((self.clock)(), interval, &op)
                {
                    self.phase.store(PHASE_IDLE, Ordering::SeqCst);
                    return true;
                }
                let (response, history_log) = match vault.remote.as_mut() {
                    Some(remote) => crate::hosted::with_history_log(&op, history.is_some(), || {
                        remote.exec_at((self.clock)(), &op)
                    }),
                    None => (Err(Fault::Lost).into(), None),
                };
                let landed = match &response.result {
                    Ok(Reply::Changes {
                        cursor,
                        more: false,
                        ..
                    }) => Some(cursor.as_str().to_owned()),
                    _ => None,
                };
                let at = (self.clock)();
                let net = Net::of_remote(
                    &response.result,
                    self.ctx
                        .as_ref()
                        .is_some_and(|ctx| ctx.door.cancel_flag().is_cancelled()),
                );
                if net != Net::Quiet {
                    vault.network_wait = net == Net::Lost;
                }
                let accepted = finish_logged(vault.driver.as_mut(), at, response, history_log);
                vault.wake = Wake::Now;
                vault.rewaits = 0;
                let rpid = vault.rpid.clone();
                self.note_net(at, net);
                if accepted
                    && let Some(cursor) = landed
                    && let Some(live) = self.ctx.as_mut().and_then(|ctx| ctx.live.as_mut())
                {
                    live.set_vault_cursor(&rpid, &cursor);
                }
            }
            Next::Ask(ask) => {
                let question = self.next_question();
                let vault = &mut self.vaults[i];
                vault.ask = Some((question, ask));
                vault.wake = Wake::Now;
                vault.rewaits = 0;
            }
            Next::Wait(until) => {
                let vault = &mut self.vaults[i];
                let due = until.is_some_and(|at| at <= now);
                vault.rewaits = if due {
                    vault.rewaits.saturating_add(1)
                } else {
                    0
                };
                vault.wake = match until {
                    None => Wake::Idle,
                    Some(at) if !due => Wake::At(at),
                    Some(_) if vault.rewaits < REWAIT_LIMIT => Wake::Now,
                    Some(_) => {
                        vault.rewaits = 0;
                        if !self.rewait_logged {
                            self.rewait_logged = true;
                            log("sync: a driver's wait stayed due; it sleeps a second");
                        }
                        Wake::At(Millis::from_u64(
                            now.as_u64().saturating_add(REWAIT_PAUSE_MS),
                        ))
                    }
                };
                if vault.closing.is_some() && vault.wake != Wake::Now {
                    self.phase.store(PHASE_IDLE, Ordering::SeqCst);
                    if !self.step_history_replay(i, now) {
                        self.close_vault(i);
                    }
                    return true;
                }
            }
        }
        self.phase.store(PHASE_IDLE, Ordering::SeqCst);
        self.drop_settled_ask(i);
        self.note_live_wrong_book(i);
        self.release_folder_files(i);
        true
    }

    pub(super) fn idle_wait(&self) -> Duration {
        let now = self.now();
        let mut wait = IDLE_CAP;
        let held = self.lock_state == LockState::Held;
        if held
            && self.shutting.is_none()
            && self.vaults.iter().all(|v| v.closing.is_none())
            && self.has_ready_browse()
        {
            return Duration::ZERO;
        }
        if held
            && self.shutting.is_none()
            && let Some(enable_wait) = self.enable_wait(now)
        {
            wait = wait.min(enable_wait);
        }
        for vault in &self.vaults {
            if let Some(closing) = &vault.closing {
                wait = wait.min(closing.deadline.saturating_duration_since(Instant::now()));
            }
            if held && vault.driver.is_some() {
                if let Some(replay) = &vault.history_replay {
                    wait = wait.min(replay.wait_time(now));
                }
                match vault.wake {
                    Wake::Now => return Duration::ZERO,
                    Wake::At(at) => {
                        wait = wait.min(Duration::from_millis(
                            at.as_u64().saturating_sub(now.as_u64()),
                        ));
                    }
                    Wake::Idle => {}
                }
            }
        }
        if held
            && self.shutting.is_none()
            && let Some(ctx) = &self.ctx
        {
            #[cfg(any(test, target_os = "android"))]
            let live_active = ctx.live.as_ref().is_some_and(|live| !live.is_paused());
            #[cfg(not(any(test, target_os = "android")))]
            let live_active = ctx.live.is_some();
            if live_active {
                let since = ctx
                    .last_live
                    .map_or(self.tuning.live_tick, |at| at.elapsed());
                wait = wait.min(self.tuning.live_tick.saturating_sub(since));
            }
            if !self.is_backgrounded() {
                if let Some(poll) = &ctx.poll {
                    wait = wait.min(Duration::from_millis(
                        poll.next_at
                            .as_u64()
                            .max(
                                self.last_poll
                                    .map_or(0, |last| last.as_u64().saturating_add(POLL_DOWN_MS)),
                            )
                            .saturating_sub(now.as_u64()),
                    ));
                }
                if let Some(at) = ctx.next_recheck {
                    wait = wait.min(Duration::from_millis(
                        at.as_u64().saturating_sub(now.as_u64()),
                    ));
                }
            }
        }
        if let LockState::Busy { next: Some(at), .. } = self.lock_state {
            wait = wait.min(at.saturating_duration_since(Instant::now()));
        }
        if let Some(at) = self.emit_due {
            wait = wait.min(at.saturating_duration_since(Instant::now()));
        }
        wait
    }
}

#[cfg(test)]
#[path = "drive/tests.rs"]
mod tests;
