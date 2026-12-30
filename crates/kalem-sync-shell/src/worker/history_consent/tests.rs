#![cfg_attr(not(test), allow(dead_code, unused_imports))]

use super::*;
use crate::worker_tests::{ACCOUNT, RPID, Rig, RigOpts, book, rig};
use kalem_core::fs::fault::FaultFs;
use kalem_core::project::{HistoryConfig, Project};

#[cfg_attr(not(test), allow(dead_code))]
struct Fixture {
    _rig: Rig,
    worker: Worker,
    fs: Arc<FaultFs>,
    wakes: Receiver<Msg>,
    snapshot_lane: Arc<Mutex<SyncSnapshot>>,
}

pub fn timing_full_wake() -> (Waker, impl FnOnce()) {
    let fixture = Fixture::new();
    let pending = fixture.worker.history_woken.clone();
    let wake = fixture.worker.history_waker.clone();
    wake();
    assert!(pending.load(Ordering::SeqCst));
    let check = move || {
        assert!(pending.load(Ordering::SeqCst));
        assert!(matches!(fixture.wakes.try_recv(), Ok(Msg::HistoryWake)));
        assert!(matches!(fixture.wakes.try_recv(), Err(TryRecvError::Empty)));
    };
    (wake, check)
}

pub fn timing_history_off(shared: &Arc<Shared>, root: &Path) {
    let mut fx = Fixture::new();
    let key = fx.add_shared(root, shared, RPID, true);
    fx.consent(shared, true).unwrap();
    let interval = fx.binding(&key).history.unwrap().id;
    let off = fx.queue(shared, false);
    fx.run();
    off.try_recv().unwrap().unwrap();
    let binding = fx.binding(&key);
    assert!(binding.history.is_none());
    assert_eq!(binding.history_closed.last().unwrap().interval.id, interval);
}

impl Fixture {
    fn new() -> Self {
        let rig = rig(RigOpts::default());
        let snapshot_lane = Arc::new(Mutex::new(SyncSnapshot::not_started()));
        let fs = Arc::new(FaultFs::default());
        let (worker, wakes) = Self::worker(&rig, &fs, snapshot_lane.clone());
        Self {
            _rig: rig,
            worker,
            fs,
            wakes,
            snapshot_lane,
        }
    }

    fn worker(
        rig: &Rig,
        fs: &Arc<FaultFs>,
        snapshot_lane: Arc<Mutex<SyncSnapshot>>,
    ) -> (Worker, Receiver<Msg>) {
        let (_tx, rx) = mpsc::channel();
        let (tx, wakes) = mpsc::channel();
        let lanes = Lanes {
            wake_tx: tx,
            out: snapshot_lane,
            cancel: Arc::default(),
            phase: Arc::default(),
            account: Arc::new(Mutex::new(AccountSlot::Known(Some(ACCOUNT.into())))),
            govs: rig.host.slot.govs(),
            driven: Arc::default(),
            active_bindings: Arc::default(),
            account_epoch: Arc::default(),
            lane: Arc::default(),
        };
        let mut start = rig.host.start_parts();
        start.fs = fs.clone();
        (Worker::new(start, rx, lanes, Arc::default(), 1), wakes)
    }

    fn add(&mut self, root: &Path, project: &Project, rpid: &str, settled: bool) -> String {
        self.add_shared(root, &project.shared(), rpid, settled)
    }

    fn add_shared(
        &mut self,
        root: &Path,
        shared: &Arc<Shared>,
        rpid: &str,
        settled: bool,
    ) -> String {
        let key = store::root_key(root);
        store::bind_at(
            self.fs.as_ref(),
            &self.worker.paths,
            ACCOUNT,
            &key,
            StoreBinding {
                rpid: rpid.into(),
                project_id: shared.sync_book().0,
                off: false,
                settled,
                fetched: !settled,
                history: None,
                history_closed: Default::default(),
                extra: Default::default(),
            },
            || store::BindingEnd {
                at: kalem_sync_engine::model::WallMillis::from_unix_ms(0),
                tip: None,
            },
        )
        .unwrap();
        if settled {
            let state = fresh_state(DeviceId::parse("abcdefgh").unwrap());
            store::write_vault(
                self.fs.as_ref(),
                &self.worker.paths.vault(ACCOUNT, rpid).unwrap(),
                state.to_json().as_bytes(),
            )
            .unwrap();
        }
        self.worker.add_book(
            shared.clone(),
            Added {
                account: ACCOUNT.into(),
                rpid: rpid.into(),
                key: Some(key.clone()),
                saw_state: None,
            },
            false,
        );
        self.worker.open_vault(shared);
        assert!(self.worker.vault_of_mut(shared).unwrap().driver.is_some());
        key
    }

    fn binding(&self, key: &str) -> StoreBinding {
        store::binding_of(self.fs.as_ref(), &self.worker.paths, ACCOUNT, key)
            .unwrap()
            .unwrap()
    }

    fn queue(&mut self, shared: &Arc<Shared>, on: bool) -> Receiver<Result<(), IpcError>> {
        let vault = self.worker.vault_of_mut(shared).unwrap();
        let (done, out) = mpsc::channel();
        let job = Job::History(ConsentJob {
            shared: shared.clone(),
            account: vault.account.clone(),
            rpid: vault.rpid.clone(),
            binding_nonce: vault.binding_nonce.clone(),
            expected: vault.history_grant,
            on,
            done,
        });
        self.worker.jobs.push_back(job);
        out
    }

    fn run(&mut self) {
        let job = self.worker.next_job().expect("a ready worker job");
        self.worker.run_job(job);
    }

    fn consent(&mut self, shared: &Arc<Shared>, on: bool) -> Result<(), IpcError> {
        let done = self.queue(shared, on);
        self.run();
        done.try_recv().unwrap()
    }
}

fn history_book(title: &str) -> (tempfile::TempDir, PathBuf, Project) {
    let (dir, root, mut project, _) = book(title);
    let mut cfg = HistoryConfig::new(dir.path().join("repos"));
    cfg.worker = false;
    cfg.env = Arc::new(|_| None);
    cfg.windows = false;
    project.set_history(cfg);
    (dir, root, project)
}

fn snapshot(shared: &Shared) -> String {
    shared.history_snapshot(None).unwrap().id
}

fn signed(shared: &Shared, id: &str) -> bool {
    let dir = shared.history_status().unwrap().git_dir.unwrap();
    let repo = git2::Repository::open(dir).unwrap();
    let commit = repo.find_commit(git2::Oid::from_str(id).unwrap()).unwrap();
    commit
        .message()
        .unwrap()
        .contains("\nKalem-Checkpoint: v1.")
}

#[test]
fn settings_consent_rejects_stale_bindings_before_running_the_job() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Settings consent");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.worker.take_lock();
    assert!(fx.worker.accepts_jobs());
    let nonce = fx
        .worker
        .vault_of_mut(&shared)
        .unwrap()
        .binding_nonce
        .clone();
    let (done, result) = mpsc::channel();
    fx.worker
        .queue_history_consent(shared.clone(), "old binding", true, done);
    assert_eq!(
        result.try_recv().unwrap().unwrap_err().kind,
        ErrorKind::Invalid
    );
    assert!(fx.worker.next_job().is_none());

    let (done, result) = mpsc::channel();
    fx.worker
        .queue_history_consent(shared.clone(), &nonce, true, done);
    fx.worker.vault_of_mut(&shared).unwrap().binding_nonce = "new binding".into();
    fx.run();
    assert_eq!(
        result.try_recv().unwrap().unwrap_err().kind,
        ErrorKind::Invalid
    );
    assert!(fx.binding(&key).history.is_none());

    for on in [true, false] {
        let (done, result) = mpsc::channel();
        fx.worker
            .queue_history_consent(shared.clone(), "new binding", on, done);
        fx.run();
        result.try_recv().unwrap().unwrap();
        assert_eq!(fx.binding(&key).history.is_some(), on);
        assert_eq!(signed(&shared, &snapshot(&shared)), on);
    }
}

#[test]
fn l3_step05_checkpoint_races_use_the_exact_open_and_off_boundaries() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Boundaries");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    let race = |fx: &mut Fixture, on| {
        let (entered, entered_rx) = mpsc::sync_channel(0);
        let (proceed, proceed_rx) = mpsc::sync_channel(0);
        let proceed_rx = Mutex::new(proceed_rx);
        *shared.hook.lock().unwrap() = Some(Arc::new(move || {
            entered.send(()).unwrap();
            proceed_rx.lock().unwrap().recv().unwrap();
        }));
        let done = fx.queue(&shared, on);
        let id = std::thread::scope(|scope| {
            let commit = scope.spawn(|| snapshot(&shared));
            entered_rx.recv().unwrap();
            assert!(matches!(done.try_recv(), Err(TryRecvError::Empty)));
            scope.spawn(move || proceed.send(()).unwrap());
            fx.run();
            done.try_recv().unwrap().unwrap();
            commit.join().unwrap()
        });
        *shared.hook.lock().unwrap() = None;
        (id, fx.binding(&key))
    };
    let (before_open, opened) = race(&mut fx, true);
    assert!(
        !signed(&shared, &before_open),
        "CaptureBeforeConsentIsUnsigned"
    );
    assert_eq!(
        opened.history.as_ref().unwrap().start.as_deref(),
        Some(before_open.as_str())
    );
    let after_open = snapshot(&shared);
    assert!(signed(&shared, &after_open));
    take_commit_wake(&mut fx);
    pump_history(&mut fx);
    assert_only_capture_owed(&fx, &key, &after_open, "CaptureBeforeConsentIsNotOwed");

    let (before_off, closed) = race(&mut fx, false);
    assert!(signed(&shared, &before_off));
    assert!(closed.history.is_none());
    assert_eq!(
        closed.history_closed[0].end.as_deref(),
        Some(before_off.as_str())
    );
    assert!(!signed(&shared, &snapshot(&shared)));
}

#[test]
fn snapshot_waiting_for_consent_save_belongs_to_the_new_history_interval() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Capture during consent");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    let before = snapshot(&shared);
    let done = fx.queue(&shared, true);
    let (writing, write_started) = mpsc::channel();
    let (release, resume_write) = mpsc::channel();
    *fx.fs.hold_next_write.lock().unwrap() = Some((writing, resume_write));

    let (held, crossing) = std::thread::scope(|scope| {
        let book = &shared;
        let capture = scope.spawn(move || {
            write_started.recv_timeout(Duration::from_secs(10)).unwrap();
            let held = book.history_lock_is_held();
            let _ = release.send(());
            (held, snapshot(book))
        });
        fx.run();
        capture.join().unwrap()
    });
    done.try_recv().unwrap().unwrap();
    assert!(held, "ConsentSaveHoldsCaptureLock");
    assert!(signed(&shared, &crossing), "CaptureAfterConsentIsSigned");
    assert_eq!(
        fx.binding(&key).history.unwrap().start.as_deref(),
        Some(before.as_str()),
        "ConsentUsesThePreCaptureBoundary"
    );
    take_commit_wake(&mut fx);
    pump_history(&mut fx);
    assert_only_capture_owed(&fx, &key, &crossing, "CaptureAfterConsentIsOwed");
}

#[test]
fn l3_step05_failed_and_ambiguous_open_are_closed_and_reread() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Ambiguous");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    for ambiguous in [false, true] {
        let previous = snapshot(&shared);
        if ambiguous {
            fx.fs.fail_sync_dirs.store(1, Ordering::SeqCst);
        } else {
            fx.fs.fail_writes.store(1, Ordering::SeqCst);
        }
        let error = fx.consent(&shared, true).unwrap_err();
        assert_eq!(error.message, binding_not_saved().message);
        let binding = fx.binding(&key);
        assert!(binding.history.is_none());
        assert_eq!(binding.history_closed.len(), usize::from(ambiguous));
        if ambiguous {
            let attempted = &binding.history_closed[0];
            assert_eq!(attempted.interval.start.as_deref(), Some(previous.as_str()));
            assert_eq!(attempted.interval.start, attempted.end);
        }
        assert!(
            fx.worker
                .vault_of_mut(&shared)
                .unwrap()
                .history_grant
                .is_none()
        );
        assert!(!signed(&shared, &snapshot(&shared)));
    }
}

#[test]
fn l3_step05_disable_saves_off_and_closes_with_one_write_or_reports_failure() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Sync Off");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    fx.fs.fail_writes.store(1, Ordering::SeqCst);
    let error = fx.worker.disable_book(&key, Some(&shared)).unwrap_err();
    assert_eq!(error.message, binding_not_saved().message);
    assert!(!fx.binding(&key).off);
    assert!(fx.binding(&key).history.is_none());
    assert!(!signed(&shared, &snapshot(&shared)));

    fx.consent(&shared, true).unwrap();
    let tip = snapshot(&shared);
    let before = fx.fs.renames();
    fx.worker.disable_book(&key, Some(&shared)).unwrap();
    assert_eq!(fx.fs.renames() - before, 1);
    let binding = fx.binding(&key);
    assert!(binding.off && binding.history.is_none());
    assert_eq!(
        binding.history_closed.last().unwrap().end.as_deref(),
        Some(tip.as_str())
    );
    assert!(!signed(&shared, &snapshot(&shared)));
}

#[test]
fn l3_step05_history_off_does_not_cancel_another_books_enqueued_enable() {
    let mut fx = Fixture::new();
    let (_a, root, project) = history_book("Book A");
    let (_b, root_b, project_b) = history_book("Book B");
    let shared = project.shared();
    let other = project_b.shared();
    fx.add(&root, &project, RPID, true);
    let key = fx.add(&root_b, &project_b, "book-b", true);
    fx.consent(&shared, true).unwrap();

    let done = fx.queue(&shared, false);
    fx.worker.jobs.push_back(Job::Enable {
        request: Some("book-b".into()),
        key,
        book: Some(OpenBook {
            shared: other.clone(),
            project_id: other.sync_book().0,
            title: "B".into(),
        }),
        account: Some(ACCOUNT.into()),
        context: fx.worker.context_change,
        allow_upload: false,
        fresh_binding: false,
        vault_gone: false,
        progress: Default::default(),
    });
    fx.run();
    done.try_recv().unwrap().unwrap();
    fx.run();
    assert!(matches!(fx.worker.enable, SyncEnable::Idle));
    assert_eq!(fx.worker.enable_request.as_deref(), Some("book-b"));
}

#[test]
fn l3_step05_sign_in_ends_a_disk_interval_and_sign_out_revokes_the_live_grant() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Sign out");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    let old = fx.binding(&key).history.unwrap().id;
    fx.worker.close_vault(0);
    assert_eq!(fx.binding(&key).history.as_ref().unwrap().id, old);
    let session = fx
        .worker
        .govs
        .get_or(ACCOUNT, SharedGovernor::new)
        .session();
    fx.worker.handle(Msg::SignedIn {
        account: ACCOUNT.into(),
        device_id: "hosted".into(),
        session,
    });
    assert!(fx.binding(&key).history.is_none());

    fx.worker.add_book(
        shared.clone(),
        Added {
            account: ACCOUNT.into(),
            rpid: RPID.into(),
            key: Some(key.clone()),
            saw_state: None,
        },
        false,
    );
    fx.worker.open_vault(&shared);
    assert!(
        fx.worker
            .vault_of_mut(&shared)
            .unwrap()
            .history_grant
            .is_none()
    );
    assert!(!signed(&shared, &snapshot(&shared)));

    fx.consent(&shared, true).unwrap();
    let new = fx.binding(&key).history.unwrap().id;
    assert!(new > 0 && new <= INTERVAL_MASK);
    assert_ne!(old, new);
    fx.worker.handle(Msg::SignedOut {
        account: ACCOUNT.into(),
    });
    assert!(fx.binding(&key).history.is_none());
    assert!(!signed(&shared, &snapshot(&shared)));
}

#[test]
fn l3_step05_legacy_rewrite_drops_the_interval_and_reopen_requires_a_fresh_id() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct LegacyFile {
        format: u32,
        bindings: BTreeMap<String, LegacyBinding>,
    }
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct LegacyBinding {
        rpid: String,
        project_id: String,
        off: bool,
        settled: bool,
        fetched: bool,
    }
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Legacy");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    assert!(fx.binding(&key).history.is_none());
    fx.consent(&shared, true).unwrap();
    let old = fx.binding(&key).history.unwrap().id;
    fx.worker.take_history_boundary(ACCOUNT, &key);
    fx.worker.close_vault(0);
    let path = fx.worker.paths.bindings(ACCOUNT).unwrap();
    let legacy: LegacyFile = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();

    fx.worker.add_book(
        shared.clone(),
        Added {
            account: ACCOUNT.into(),
            rpid: RPID.into(),
            key: Some(key.clone()),
            saw_state: None,
        },
        false,
    );
    fx.worker.open_vault(&shared);
    assert!(fx.binding(&key).history.is_none());
    assert!(
        fx.worker
            .vault_of_mut(&shared)
            .unwrap()
            .history_grant
            .is_none()
    );
    assert!(!signed(&shared, &snapshot(&shared)));
    fx.consent(&shared, true).unwrap();
    assert_ne!(fx.binding(&key).history.unwrap().id, old);
}

#[test]
fn l3_step05_unsettled_book_cannot_open_history() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Unsettled");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, false);
    assert_eq!(
        fx.consent(&shared, true).unwrap_err().message,
        unavailable().message
    );
    assert!(fx.binding(&key).history.is_none());
    assert!(!signed(&shared, &snapshot(&shared)));
}

#[test]
fn l3_step06_superseded_and_fresh_bindings_have_no_live_interval() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Fresh binding");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    let queued_oid = snapshot(&shared);
    pump_history(&mut fx);
    assert_eq!(queued(&fx, &key), [queued_oid]);
    let mut replacement = fx.binding(&key);
    let old = replacement.history.as_ref().unwrap().id;
    let mut same = replacement.clone();
    same.history = None;
    fx.worker.bind_book(ACCOUNT, &key, None, same).unwrap();
    assert_eq!(fx.binding(&key).history.as_ref().unwrap().id, old);
    replacement.rpid = "new-vault".into();
    let tip = snapshot(&shared);
    fx.worker
        .bind_book(ACCOUNT, &key, Some(RPID), replacement)
        .unwrap();
    assert!(!signed(&shared, &snapshot(&shared)));
    let path = fx.worker.paths.bindings(ACCOUNT).unwrap();
    let file = Bindings::read(fx.fs.as_ref(), &path).unwrap();
    assert!(file.bindings[&key].history.is_none());
    assert!(file.superseded[0].binding.history.is_none());
    let ended = &file.superseded[0].binding.history_closed[0];
    assert_eq!(ended.interval.id, old);
    assert!(ended.interval.replay.queue.is_empty());
    assert_eq!(ended.end.as_deref(), Some(tip.as_str()));
}

#[test]
fn l3_step06_a_download_with_provisional_state_cannot_seed_capture() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Downloaded");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, false);
    assert!(fx.binding(&key).history.is_none());
    assert!(fx.consent(&shared, true).is_err());
    let path = fx.worker.paths.vault(ACCOUNT, RPID).unwrap();
    let mut state = fresh_state(DeviceId::parse("abcdefgh").unwrap());
    state.provisional = true;
    store::write_vault(fx.fs.as_ref(), &path, state.to_json().as_bytes()).unwrap();
    store::set_settled(fx.fs.as_ref(), &fx.worker.paths, ACCOUNT, &key).unwrap();
    fx.worker.open_vault(&shared);
    assert!(
        fx.worker
            .vault_of_mut(&shared)
            .unwrap()
            .driver
            .as_ref()
            .unwrap()
            .engine()
            .state()
            .provisional
    );
    assert!(fx.consent(&shared, true).is_err());
    assert!(!signed(&shared, &snapshot(&shared)));
    state.provisional = false;
    store::write_vault(fx.fs.as_ref(), &path, state.to_json().as_bytes()).unwrap();
    fx.worker.open_vault(&shared);
    assert!(fx.binding(&key).history.is_none());
    assert!(!signed(&shared, &snapshot(&shared)));
    fx.consent(&shared, true).unwrap();
    assert!(signed(&shared, &snapshot(&shared)));
}

#[test]
fn l3_step06_copied_repository_cannot_keep_consent() {
    let mut fx = Fixture::new();
    let (dir, root, project) = history_book("Original");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    let queued_oid = snapshot(&shared);
    pump_history(&mut fx);
    assert_eq!(queued(&fx, &key), [queued_oid]);
    assert!(signed(&shared, &snapshot(&shared)));
    let copy = dir.path().join("copy");
    crate::worker_tests::copy_tree(&root, &copy);
    let mut project_copy = Project::open(&copy).unwrap();
    let mut cfg = HistoryConfig::new(dir.path().join("repos"));
    cfg.worker = false;
    cfg.env = Arc::new(|_| None);
    cfg.windows = false;
    project_copy.set_history(cfg);
    let copy_shared = project_copy.shared();
    let copy_key = store::root_key(&copy);
    let path = fx.worker.paths.bindings(ACCOUNT).unwrap();
    let mut file = Bindings::read(fx.fs.as_ref(), &path).unwrap();
    file.bindings
        .insert(copy_key.clone(), file.bindings[&key].clone());
    file.write(fx.fs.as_ref(), &path).unwrap();
    fx.worker.add_book(
        copy_shared.clone(),
        Added {
            account: ACCOUNT.into(),
            rpid: RPID.into(),
            key: Some(copy_key.clone()),
            saw_state: None,
        },
        false,
    );
    fx.worker.open_vault(&copy_shared);
    assert!(fx.binding(&copy_key).history.is_none());
    pump_history(&mut fx);
    assert!(queued(&fx, &copy_key).is_empty());
    assert!(!signed(&copy_shared, &snapshot(&copy_shared)));
    assert!(fx.binding(&key).history.is_some());
    assert!(signed(&shared, &snapshot(&shared)));
}

#[test]
fn l3_step07_commit_wakes_after_committed_and_coalesces_until_taken() {
    let mut fx = Fixture::new();
    let (_dir, root, mut project) = history_book("Wake");
    let shared = project.shared();
    fx.add(&root, &project, RPID, true);
    let events = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = events.clone();
    let pending = fx.worker.history_woken.clone();
    project.set_sink(Arc::new(move |event| {
        if matches!(event, kalem_core::watch::CoreEvent::Committed(_))
            && count.fetch_add(1, Ordering::SeqCst) == 1
        {
            assert!(
                !pending.load(Ordering::SeqCst),
                "COMMITTED precedes the wake"
            );
        }
    }));
    snapshot(&shared);
    assert!(matches!(fx.wakes.try_recv(), Err(TryRecvError::Empty)));
    fx.consent(&shared, true).unwrap();
    snapshot(&shared);
    assert_eq!(events.load(Ordering::SeqCst), 2);
    let wake = fx
        .wakes
        .try_recv()
        .expect("the worker was woken after COMMITTED");
    assert!(matches!(wake, Msg::HistoryWake));
    snapshot(&shared);
    assert!(matches!(fx.wakes.try_recv(), Err(TryRecvError::Empty)));
    fx.worker.handle(wake);
    snapshot(&shared);
    assert!(fx.wakes.try_recv().is_ok());
}

fn timed_snapshots(shared: &Shared) -> (Vec<String>, Duration) {
    let mut worst = Duration::ZERO;
    let ids = (0..8)
        .map(|_| {
            let start = Instant::now();
            let id = snapshot(shared);
            worst = worst.max(start.elapsed());
            id
        })
        .collect();
    (ids, worst)
}

fn assert_commit_timing(label: &str, shared: &Shared, (ids, worst): (Vec<String>, Duration)) {
    println!(
        "L3 History {label}: {} commits, worst {:.3} ms",
        ids.len(),
        worst.as_secs_f64() * 1_000.0
    );
    assert!(worst <= Duration::from_millis(100), "{label}: {worst:?}");
    assert!(ids.iter().all(|id| signed(shared, id)));
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone"]
fn l3_step07_modeled_commit_with_a_pending_wake_and_locked_snapshot_lane() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Pending wake");
    let shared = project.shared();
    fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    snapshot(&shared);
    assert!(fx.worker.history_woken.load(Ordering::SeqCst));
    let lock = fx.snapshot_lane.lock().unwrap();
    let result = std::thread::scope(|scope| {
        let (send, receive) = mpsc::channel();
        let shared = &shared;
        scope.spawn(move || send.send(timed_snapshots(shared)).unwrap());
        let result = receive.recv_timeout(Duration::from_millis(500));
        drop(lock);
        result.unwrap()
    });
    assert_commit_timing("pending wake and locked Sync snapshot", &shared, result);
    assert!(matches!(fx.wakes.try_recv(), Ok(Msg::HistoryWake)));
    assert!(matches!(fx.wakes.try_recv(), Err(TryRecvError::Empty)));
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone"]
fn l3_step07_modeled_commit_while_the_worker_is_in_a_remote_call() {
    use crate::worker_tests::{arm_gate, release_gate};
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Stalled remote");
    let shared = project.shared();
    fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    let host = &fx._rig.host;
    let entered = arm_gate(host);
    let result = std::thread::scope(|scope| {
        let shared = &shared;
        let samples = scope.spawn(move || {
            entered.recv_timeout(Duration::from_secs(2)).unwrap();
            std::thread::scope(|scope| {
                let (send, receive) = mpsc::channel();
                scope.spawn(move || send.send(timed_snapshots(shared)).unwrap());
                let result = receive.recv_timeout(Duration::from_millis(500));
                release_gate(host);
                result.unwrap()
            })
        });
        assert!(fx.worker.turn(), "the driver starts a remote call");
        samples.join().unwrap()
    });
    assert_commit_timing("worker stalled in remote call", &shared, result);
    assert!(matches!(fx.wakes.try_recv(), Ok(Msg::HistoryWake)));
    assert!(matches!(fx.wakes.try_recv(), Err(TryRecvError::Empty)));
}

fn reopen(fx: &mut Fixture, shared: &Arc<Shared>, key: &str) {
    fx.worker.add_book(
        shared.clone(),
        Added {
            account: ACCOUNT.into(),
            rpid: RPID.into(),
            key: Some(key.into()),
            saw_state: None,
        },
        false,
    );
    fx.worker.open_vault(shared);
}

fn pump_history(fx: &mut Fixture) {
    for _ in 0..2048 {
        if !fx.worker.turn_history() {
            return;
        }
    }
    panic!("History discovery did not yield");
}

fn take_commit_wake(fx: &mut Fixture) {
    let wake = fx.wakes.try_recv().unwrap();
    assert!(matches!(wake, Msg::HistoryWake));
    fx.worker.handle(wake);
}

fn queued(fx: &Fixture, root_key: &str) -> Vec<String> {
    fx.binding(root_key)
        .history
        .into_iter()
        .flat_map(|interval| interval.replay.queue)
        .map(|item| item.oid.0.to_string())
        .collect()
}

fn assert_only_capture_owed(fx: &Fixture, key: &str, id: &str, pin: &str) {
    use crate::history_capture::replay::{Anchor, Queued};

    let replay = fx.binding(key).history.unwrap().replay;
    assert_eq!(
        replay.queue,
        [Queued {
            oid: Anchor(git2::Oid::from_str(id).unwrap()),
            gap: None,
        }],
        "{pin}"
    );
    assert!(
        replay.parked.is_none() && replay.unreadable.is_none() && !replay.has_gap(),
        "{pin}: replay has an unresolved version or a gap"
    );
}

#[test]
fn l3_c2c_queued_oid_survives_an_unrelated_open() {
    let mut fx = Fixture::new();
    let (_a, root, project) = history_book("Replay A");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    pump_history(&mut fx);
    let a = snapshot(&shared);
    take_commit_wake(&mut fx);
    pump_history(&mut fx);
    assert_eq!(queued(&fx, &key), std::slice::from_ref(&a));
    fx.worker.close_vault(0);
    let (_b, other_root, other) = history_book("Replay B");
    let other_key = fx.add(&other_root, &other, "other-vault", true);
    pump_history(&mut fx);
    assert!(queued(&fx, &other_key).is_empty());
    assert_eq!(queued(&fx, &key), [a]);
}

#[test]
fn l3_c2c_restart_missed_wake_and_pack_replay_in_first_parent_order() {
    let mut fx = Fixture::new();
    let (_a, root, project) = history_book("Restart replay");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    pump_history(&mut fx);
    let a = snapshot(&shared);
    assert!(matches!(fx.wakes.try_recv(), Ok(Msg::HistoryWake)));
    fx._rig.host.clock.advance(60_001);
    pump_history(&mut fx);
    assert_eq!(queued(&fx, &key), std::slice::from_ref(&a));
    let b = snapshot(&shared);
    let c = snapshot(&shared);
    let git_dir = shared.checkpoint_git_dir().unwrap();
    assert!(
        std::process::Command::new("git")
            .arg("--git-dir")
            .arg(&git_dir)
            .args(["repack", "-ad"])
            .status()
            .unwrap()
            .success()
    );
    let doors = fx.worker.doors.clone();
    fx.worker = Fixture::worker(&fx._rig, &fx.fs, fx.snapshot_lane.clone()).0;
    fx.worker.doors = doors;
    reopen(&mut fx, &shared, &key);
    pump_history(&mut fx);
    assert_eq!(queued(&fx, &key), [a, b, c]);
}

#[test]
fn l3_c2c_close_drain_precedes_the_checkpoint_discovered_on_reopen() {
    let mut fx = Fixture::new();
    let (dir, root, mut project) = history_book("Closing replay");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    let before_close = snapshot(&shared);
    let parent = project.binder_tree().unwrap().manuscript.id;
    project
        .node_create(
            &parent,
            kalem_core::model::NodeKind::Doc,
            "At close",
            None,
            None,
        )
        .unwrap();
    let (done, ack) = mpsc::channel();
    fx.worker.handle(Msg::Close {
        shared: shared.clone(),
        deadline: Instant::now() + Duration::from_secs(10),
        done,
    });
    for _ in 0..2048 {
        if !fx.worker.turn() {
            break;
        }
    }
    ack.try_recv()
        .expect("the worker drained before project close");
    assert_eq!(queued(&fx, &key), std::slice::from_ref(&before_close));

    let git_dir = shared.checkpoint_git_dir().unwrap();
    project.close().unwrap();
    let repo = git2::Repository::open(git_dir).unwrap();
    let closed = repo.head().unwrap().target().unwrap();
    assert_ne!(closed.to_string(), before_close);
    assert!(
        repo.find_commit(closed)
            .unwrap()
            .message()
            .unwrap()
            .contains("Kalem-Checkpoint:")
    );
    let mut project = Project::open(&root).unwrap();
    let mut cfg = HistoryConfig::new(dir.path().join("repos"));
    cfg.worker = false;
    cfg.env = Arc::new(|_| None);
    cfg.windows = false;
    project.set_history(cfg);
    reopen(&mut fx, &project.shared(), &key);
    pump_history(&mut fx);
    assert_eq!(queued(&fx, &key), [before_close, closed.to_string()]);
}

#[test]
fn l3_c2c_off_between_oids_closes_the_interval_and_reenable_starts_fresh() {
    let mut fx = Fixture::new();
    let (_a, root, project) = history_book("Consent boundary replay");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    let a = snapshot(&shared);
    pump_history(&mut fx);
    assert_eq!(queued(&fx, &key), std::slice::from_ref(&a));
    fx.consent(&shared, false).unwrap();
    let outside = snapshot(&shared);
    assert_ne!(outside, a);
    pump_history(&mut fx);
    assert!(queued(&fx, &key).is_empty());
    let closed = fx.binding(&key).history_closed.pop().unwrap();
    assert_eq!(closed.end.as_deref(), Some(a.as_str()));
    assert!(closed.interval.replay.queue.is_empty());
    fx.consent(&shared, true).unwrap();
    let c = snapshot(&shared);
    pump_history(&mut fx);
    assert_eq!(queued(&fx, &key), [c]);
}

fn loose_object(git_dir: &Path, oid: &str) -> PathBuf {
    git_dir.join("objects").join(&oid[..2]).join(&oid[2..])
}

fn saved_replay(fx: &Fixture, root_key: &str) -> crate::history_capture::replay::Replay {
    fx.binding(root_key).history.unwrap().replay
}

#[test]
fn l3_c2c_missing_ancestry_preserves_the_unverified_range_without_promotion() {
    let mut fx = Fixture::new();
    let (dir, root, project) = history_book("Missing parent");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    let a = snapshot(&shared);
    let b = snapshot(&shared);
    let c = snapshot(&shared);
    let loose = loose_object(&shared.checkpoint_git_dir().unwrap(), &b);
    let hidden = dir.path().join("temporarily-missing-commit");
    std::fs::rename(&loose, &hidden).unwrap();
    pump_history(&mut fx);
    let replay = saved_replay(&fx, &key);
    assert!(replay.queue.is_empty());
    assert_eq!(replay.replay_cursor, None);
    let unknown = replay
        .unreadable
        .expect("the missing ancestry has a durable range");
    assert_eq!(unknown.through.unwrap().0.to_string(), c);
    assert_eq!(
        unknown.after.map(|anchor| anchor.0.to_string()),
        fx.binding(&key).history.unwrap().start
    );
    std::fs::rename(&hidden, &loose).unwrap();
    fx._rig.host.clock.advance(60_001);
    pump_history(&mut fx);
    assert_eq!(queued(&fx, &key), [a, b, c]);
    assert!(saved_replay(&fx, &key).unreadable.is_none());
}

#[test]
fn l3_c2c_a_previously_parked_tail_retries_when_a_successor_arrives() {
    for restore_blob in [true, false] {
        let mut fx = Fixture::new();
        let (dir, root, project) = history_book("Parked version");
        let shared = project.shared();
        let key = fx.add(&root, &project, RPID, true);
        fx.consent(&shared, true).unwrap();
        std::fs::write(root.join("archive.txt"), "missing immutable bytes").unwrap();
        let a = snapshot(&shared);
        let git_dir = shared.checkpoint_git_dir().unwrap();
        let repo = git2::Repository::open(&git_dir).unwrap();
        let commit = repo.find_commit(a.parse().unwrap()).unwrap();
        let oid = commit.tree().unwrap().get_name("archive.txt").unwrap().id();
        let loose = loose_object(&git_dir, &oid.to_string());
        let hidden = dir.path().join("temporarily-missing-blob");
        std::fs::rename(&loose, &hidden).unwrap();
        pump_history(&mut fx);
        assert!(queued(&fx, &key).is_empty());
        assert_eq!(saved_replay(&fx, &key).parked.unwrap().oid.0.to_string(), a);
        if restore_blob {
            std::fs::rename(&hidden, &loose).unwrap();
        }
        std::fs::write(root.join("archive.txt"), "a complete new version").unwrap();
        let b = snapshot(&shared);
        take_commit_wake(&mut fx);
        pump_history(&mut fx);
        let replay = saved_replay(&fx, &key);
        let expected = if restore_blob {
            vec![a.clone(), b]
        } else {
            vec![b]
        };
        assert_eq!(queued(&fx, &key), expected);
        assert!(replay.parked.is_none());
        if restore_blob {
            assert!(replay.queue.iter().all(|item| item.gap.is_none()));
        } else {
            let gap = replay.queue[0].gap.unwrap();
            assert_eq!(gap.first.0.to_string(), a);
            assert_eq!(gap.last, gap.first);
        }
    }
}

#[test]
fn l3_c2c_proposed_discovery_waits_for_a_durable_save() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Replay save");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    let a = snapshot(&shared);
    fx.fs.fail_writes.store(1, Ordering::SeqCst);
    pump_history(&mut fx);
    assert!(saved_replay(&fx, &key).is_empty());
    fx._rig.host.clock.advance(60_001);
    fx.fs.fail_sync_dirs.store(1, Ordering::SeqCst);
    pump_history(&mut fx);
    assert_eq!(queued(&fx, &key), [a]);
}

#[test]
fn l3_c2c_replay_turn_does_not_start_after_the_close_deadline() {
    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Replay deadline");
    let shared = project.shared();
    let key = fx.add(&root, &project, RPID, true);
    fx.consent(&shared, true).unwrap();
    snapshot(&shared);

    let i = fx.worker.open_book_index().unwrap();
    let now = fx.worker.now();
    fx.worker.begin_close(i, now, Instant::now(), None);
    assert!(!fx.worker.step_history_replay(i, now));
    assert!(saved_replay(&fx, &key).is_empty());
}

fn history_create_outstanding(
    fx: &mut Fixture,
    i: usize,
    shared: &Arc<Shared>,
) -> (Driver<Persist>, RemoteOp, Option<u64>) {
    use kalem_sync_engine::engine::history_write::HistoryCheckpoint;
    use kalem_sync_engine::gov::Policy;
    use kalem_sync_engine::hist::{Coverage, HistoryCut};
    use kalem_sync_engine::model::IdentOf;
    use kalem_sync_engine::remote::{RemoteExec, mem::MemRemote};

    let now = fx.worker.now();
    let mut remote = MemRemote::hosted_with_epoch();
    let vault = &mut fx.worker.vaults[i];
    let grant = vault.history_grant;
    drop(vault.driver.take());
    let persist: Persist = Box::new(|_, _| Ok(()));
    let mut driver = Driver::open_split(
        Arc::clone(shared),
        fresh_state(DeviceId::parse("abcdefgh").unwrap()),
        0,
        crate::worker_tests::test_keys(RPID),
        EngineBinding {
            remote_project_id: None,
            first_sync: false,
        },
        fx.worker.doors.config(),
        remote.caps(),
        SharedGovernor::with_policy(Policy::E2),
        persist,
        1,
    )
    .unwrap();
    driver.engine_mut().set_history_interval(grant);
    for _ in 0..64 {
        match driver.next(now) {
            Next::Remote(op) => {
                assert!(driver.finish_proven(now, remote.exec_proven(&op)));
            }
            Next::Wait(_) => break,
            Next::Ask(_) => panic!("the fixture is a settled book"),
        }
    }
    let oid = "5555555555555555555555555555555555555555";
    let bytes = b"History dependency";
    let engine = driver.engine_mut();
    let (row, size) = engine
        .history_archive_row("Story.md", &IdentOf::Out, bytes)
        .unwrap();
    let key = row.blob.clone();
    assert!(
        engine
            .stage_history(
                now,
                HistoryCheckpoint {
                    oid,
                    time: 1,
                    reason: "manual",
                    title: None,
                    trial: true,
                    after_gap: false,
                    restart: false,
                    cut: HistoryCut {
                        archive: [("Story.md".into(), row)].into(),
                        witnesses: Default::default(),
                        coverage: Coverage {
                            file_max: 5_000_000,
                            omitted: Default::default(),
                            unknown: Default::default(),
                        },
                    },
                    blob_sizes: &[(key.clone(), size)],
                }
            )
            .unwrap()
    );
    assert!(matches!(driver.next(now), Next::Wait(_)));
    assert!(
        driver
            .engine_mut()
            .supply_history_blob(now, oid, &key, bytes)
    );
    let Next::Remote(op @ RemoteOp::HistoryBlobCreate { .. }) = driver.next(now) else {
        panic!("the dependency goes before the manifest");
    };
    (driver, op, grant)
}

fn c3_handoff_before_manifest(
    fx: &mut Fixture,
    i: usize,
    shared: &Arc<Shared>,
) -> (RemoteOp, Option<u64>) {
    let now = fx.worker.now();
    let (mut driver, op, grant) = history_create_outstanding(fx, i, shared);
    let vault = &mut fx.worker.vaults[i];
    let RemoteOp::HistoryBlobCreate {
        key: stored, body, ..
    } = &op
    else {
        unreachable!();
    };
    let receipt = kalem_sync_engine::remote::WriteReceipt {
        key: stored.clone(),
        hash: *body.sha256(),
        size: body.bytes().len() as u64,
        parts: 1,
    };
    assert!(driver.finish_proven(
        now,
        RemoteResult {
            account_stamp: None,
            charged: 0,
            epoch: op.write_epoch().cloned(),
            result: Ok(Reply::Stored {
                receipt: Some(receipt),
                version: Some(kalem_sync_engine::model::Version::new("blob".into()))
            }),
            budget_key: None,
        }
    ));
    let Next::Remote(manifest @ RemoteOp::HistoryAppend { .. }) = driver.next(now) else {
        panic!("the dependency reply unblocks the manifest");
    };
    vault.driver = Some(driver);
    let token = vault
        .history_handoff_token(&manifest)
        .expect("History publication handoff");
    assert_eq!(token, grant);
    assert!(token.is_some());
    (manifest, token)
}

#[test]
fn c3_history_write_worker_closures_refuse_old_manifest_handoff() {
    for close in ["off", "disable", "sign-out", "switch", "rebind"] {
        let mut fx = Fixture::new();
        let (_dir, root, project) = history_book("Publication handoff");
        let shared = project.shared();
        let key = fx.add(&root, &project, RPID, true);
        fx.consent(&shared, true).unwrap();
        let i = fx.worker.open_book_index().unwrap();
        let (manifest, token) = c3_handoff_before_manifest(&mut fx, i, &shared);
        let now = fx.worker.now();
        match close {
            "off" => fx.consent(&shared, false).unwrap(),
            "disable" => fx.worker.disable_book(&key, Some(&shared)).unwrap(),
            "sign-out" => fx.worker.drop_account(ACCOUNT),
            "switch" => {
                fx.worker
                    .begin_close(i, now, Instant::now() + Duration::from_secs(5), None)
            }
            "rebind" => {
                let mut replacement = fx.binding(&key);
                replacement.rpid = "new-vault".into();
                fx.worker
                    .bind_book(ACCOUNT, &key, Some(RPID), replacement)
                    .unwrap();
            }
            _ => unreachable!(),
        }
        if let Some(old) = fx.worker.vaults.iter_mut().find(|vault| vault.rpid == RPID) {
            assert!(!old.admit_history_handoff(now, token, &manifest), "{close}");
        }
    }
}

#[test]
fn a8_fix4_the_history_log_reports_the_judged_result() {
    use kalem_sync_engine::hosted::QuotaKind;
    type Answer = Box<dyn Fn(&RemoteOp) -> Result<Reply, Fault>>;
    let answers: [(&str, u16, Answer); 2] = [
        (
            "a receipt for other bytes",
            201,
            Box::new(|op| {
                let RemoteOp::HistoryBlobCreate { key, body, .. } = op else {
                    unreachable!()
                };
                Ok(Reply::Stored {
                    receipt: Some(kalem_sync_engine::remote::WriteReceipt {
                        key: key.clone(),
                        hash: [0; 32],
                        size: body.bytes().len() as u64,
                        parts: 1,
                    }),
                    version: Some(kalem_sync_engine::model::Version::new("blob".into())),
                })
            }),
        ),
        (
            "507 quota_vaults",
            507,
            Box::new(|_| Err(Fault::Quota(QuotaKind::Vaults))),
        ),
    ];
    for (name, status, answer) in answers {
        let mut fx = Fixture::new();
        let (_dir, root, project) = history_book("Judged log");
        let shared = project.shared();
        fx.add(&root, &project, RPID, true);
        fx.consent(&shared, true).unwrap();
        let i = fx.worker.open_book_index().unwrap();
        let now = fx.worker.now();
        let (mut driver, op, _) = history_create_outstanding(&mut fx, i, &shared);
        let lines: Rc<RefCell<Vec<String>>> = Rc::default();
        let sink = Rc::clone(&lines);
        let log = crate::hosted::HistoryLog::answered(
            "dependency create",
            status,
            Box::new(move |line| sink.borrow_mut().push(line.to_owned())),
        );
        driver.finish_proven_logged(
            now,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch: op.write_epoch().cloned(),
                result: answer(&op),
                budget_key: None,
            },
            Some(log),
        );
        let lines = lines.borrow();
        assert_eq!(
            *lines,
            [format!(
                "history dependency create finished status={status} fault=UnusableResponse in 0ms"
            )],
            "{name}"
        );
        drop(lines);
        drop(project);
    }
}

#[test]
fn redeem_publication_wakes_the_driven_book() {
    use crate::http::Timeouts;
    use crate::stub::{Answer, Stub};

    let mut fx = Fixture::new();
    let (_dir, root, project) = history_book("Redeem wake");
    let shared = project.shared();
    fx.add(&root, &project, RPID, true);
    fx.worker.vault_of_mut(&shared).unwrap().wake = Wake::Idle;

    let stub = Stub::start(|seen| {
        assert_eq!(seen.path, "/v1/redeem");
        let grant = r#"{"account":{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"active","trialUntil":1893500000000,"paidUntil":null,"codeUntil":1910000000000,"deleteOn":1925552000000,"notice":null,"paused":[],"limits":{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4},"usage":{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":2000000000}}}"#;
        Answer::json(200, grant)
    });
    let gov = fx.worker.govs.get(ACCOUNT).unwrap();
    let door = Http::for_test(stub.base(), Timeouts::default());
    assert!(matches!(
        hosted::redeem(&door, &gov, fx.worker.now(), "valid-token", "test-code").unwrap(),
        hosted::RedeemOut::Redeemed(_)
    ));
    fx.worker.handle(Msg::Account {
        account: ACCOUNT.to_owned(),
        session: gov.session(),
    });
    assert!(matches!(
        fx.worker.vault_of_mut(&shared).unwrap().wake,
        Wake::Now
    ));
}
