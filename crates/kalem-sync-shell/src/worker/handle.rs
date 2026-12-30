use super::*;

#[derive(Default)]
pub(crate) struct DoorCancel {
    current: Mutex<Option<CancelFlag>>,
    shut: AtomicBool,
}

impl DoorCancel {
    pub(crate) fn install(&self, flag: &CancelFlag) {
        let mut current = lock(&self.current);
        if self.shut.load(Ordering::SeqCst) {
            flag.cancel();
        }
        *current = Some(flag.clone());
    }

    pub(crate) fn cancel_current(&self) {
        if let Some(flag) = lock(&self.current).as_ref() {
            flag.cancel();
        }
    }

    pub(crate) fn shut(&self) {
        let current = lock(&self.current);
        self.shut.store(true, Ordering::SeqCst);
        if let Some(flag) = current.as_ref() {
            flag.cancel();
        }
    }

    pub(crate) fn is_shut(&self) -> bool {
        self.shut.load(Ordering::SeqCst)
    }
}

pub struct Handle {
    pub(super) tx: Sender<Msg>,
    pub(super) snapshot: Arc<Mutex<SyncSnapshot>>,
    pub(super) cancel: Arc<DoorCancel>,
    pub(super) phase: Arc<AtomicU8>,
    pub(super) exited: Mutex<Option<Receiver<()>>>,
    pub(super) tuning: Tuning,
    pub(super) account: Arc<Mutex<AccountSlot>>,
    pub(super) govs: Govs,
    pub(super) books: Mutex<BTreeMap<String, (String, String)>>,
    pub(super) paths: SyncPaths,
    pub(super) store_fs: Arc<dyn ProjectFs>,
    pub(super) driven: Driven,
    pub(super) active_bindings: ActiveBindings,
    pub(super) active_browse_cancel: ActiveBrowseCancel,
    pub(super) account_epoch: Arc<AtomicU64>,
}

#[derive(Clone)]
pub(crate) struct ActiveBinding {
    pub(crate) shared: std::sync::Weak<Shared>,
    pub(crate) nonce: String,
    pub(crate) account: String,
    pub(crate) rpid: String,
    pub(crate) account_epoch: u64,
}

impl PartialEq for ActiveBinding {
    fn eq(&self, other: &Self) -> bool {
        self.shared.ptr_eq(&other.shared)
            && (&self.nonce, &self.account, &self.rpid, self.account_epoch)
                == (
                    &other.nonce,
                    &other.account,
                    &other.rpid,
                    other.account_epoch,
                )
    }
}

pub(crate) type ActiveBindings = Arc<Mutex<Vec<ActiveBinding>>>;
pub(crate) type ActiveBrowseCancel = Arc<Mutex<Option<(std::sync::Weak<Shared>, CancelFlag)>>>;

#[derive(Clone)]
pub(crate) struct DrivenVault {
    pub(crate) shared: std::sync::Weak<Shared>,
    pub(crate) nonce: String,
    pub(crate) account: String,
    pub(crate) rpid: String,
}

impl PartialEq for DrivenVault {
    fn eq(&self, other: &Self) -> bool {
        self.shared.ptr_eq(&other.shared)
            && (&self.nonce, &self.account, &self.rpid)
                == (&other.nonce, &other.account, &other.rpid)
    }
}

pub(crate) type Driven = Arc<Mutex<Vec<DrivenVault>>>;

#[derive(Clone)]
pub(super) enum AccountSlot {
    Unread,
    Known(Option<String>),
}

pub(super) fn current_account_of(
    slot: &Mutex<AccountSlot>,
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
) -> Option<String> {
    let mut guard = lock(slot);
    if let AccountSlot::Known(current) = &*guard {
        return current.clone();
    }
    let read = store::read_current(fs, paths).unwrap_or_else(|_| {
        log("sync: the current-account pointer does not read; Sync starts signed out");
        None
    });
    *guard = AccountSlot::Known(read.clone());
    read
}

impl Handle {
    #[cfg(test)]
    pub fn answer_join_for_test(&self, shared: Arc<Shared>, choice: SyncChoice, submission: u32) {
        let Some(SyncAsk::JoinExisting { id, .. }) = self.snapshot().ask else {
            panic!("standing discovery question");
        };
        self.answer_for_test(shared, id, choice, submission);
    }

    #[cfg(test)]
    pub fn answer_for_test(
        &self,
        shared: Arc<Shared>,
        id: SyncAskId,
        choice: SyncChoice,
        submission: u32,
    ) {
        let snapshot = self.snapshot();
        let question = match snapshot.ask.expect("standing question") {
            SyncAsk::FirstSync { question, .. }
            | SyncAsk::BulkDelete { question, .. }
            | SyncAsk::RemoteMissing { question, .. }
            | SyncAsk::OlderCopy { question, .. }
            | SyncAsk::JoinExisting { question, .. } => question,
        };
        self.send(Msg::Answer(AnswerSubmission {
            id,
            choice,
            worker_session: snapshot.worker_session,
            question,
            submission,
            shared: Some(shared),
        }));
    }

    #[must_use]
    pub fn current_account(&self) -> Option<String> {
        current_account_of(&self.account, self.store_fs.as_ref(), &self.paths)
    }

    pub fn signed_in(&self, account: &str, device_id: &str, gov: SharedGovernor) {
        if store::write_current(self.store_fs.as_ref(), &self.paths, account).is_err() {
            log("sync: the sign-in's account was not saved; it lasts this launch");
        }
        *lock(&self.account) = AccountSlot::Known(Some(account.to_owned()));
        self.account_epoch.fetch_add(1, Ordering::SeqCst);
        let session = gov.session();
        self.govs.adopt(account, gov);
        self.send(Msg::SignedIn {
            account: account.to_owned(),
            device_id: device_id.to_owned(),
            session,
        });
    }

    pub fn signed_out(&self, account: &str) {
        *lock(&self.account) = AccountSlot::Known(None);
        self.account_epoch.fetch_add(1, Ordering::SeqCst);
        lock(&self.active_bindings).clear();
        self.cancel_browse_for(None);
        self.send(Msg::SignedOut {
            account: account.to_owned(),
        });
        self.cancel.cancel_current();
    }

    pub fn account_gone(&self, account: &str) {
        *lock(&self.account) = AccountSlot::Known(None);
        self.account_epoch.fetch_add(1, Ordering::SeqCst);
        lock(&self.active_bindings).clear();
        self.cancel_browse_for(None);
        self.send(Msg::AccountGone {
            account: account.to_owned(),
        });
        self.cancel.cancel_current();
    }

    pub fn refresh(&self) {
        self.send(Msg::Refresh);
    }

    #[cfg(test)]
    pub(crate) fn cancel_current(&self) {
        self.cancel.cancel_current();
    }

    #[cfg(test)]
    pub(crate) fn set_current(&self, account: &str) {
        *lock(&self.account) = AccountSlot::Known(Some(account.to_owned()));
        self.account_epoch.fetch_add(1, Ordering::SeqCst);
    }

    pub fn book_handle(&self, account: &str, rpid: &str) -> SyncBookHandle {
        let mut books = lock(&self.books);
        if let Some((handle, _)) = books.iter().find(|(_, (a, r))| a == account && r == rpid) {
            return SyncBookHandle(handle.clone());
        }
        let bytes = rand::random::<[u8; 10]>();
        let handle = format!(
            "b{}",
            kalem_sync_engine::crypto::encoding::to_b32(&bytes[..])
        );
        books.insert(handle.clone(), (account.to_owned(), rpid.to_owned()));
        SyncBookHandle(handle)
    }

    #[must_use]
    pub fn book(&self, handle: &SyncBookHandle) -> Option<(String, String)> {
        lock(&self.books).get(&handle.0).cloned()
    }

    #[must_use]
    pub fn lookup(&self, root: &Path) -> Lookup {
        store::lookup(
            self.store_fs.as_ref(),
            &self.paths,
            root,
            self.current_account().as_deref(),
        )
    }

    #[must_use]
    pub fn lookup_equivalent(&self, root: &Path) -> Lookup {
        store::lookup_equivalent(
            self.store_fs.as_ref(),
            &self.paths,
            root,
            self.current_account().as_deref(),
        )
    }

    pub fn check_root_deletable(&self, root: &Path, project_id: &str) -> Result<(), IpcError> {
        let (done, heard) = mpsc::channel();
        let sent = self.tx.send(Msg::CheckRootDeletable {
            key: store::root_key(root),
            project_id: project_id.to_owned(),
            done,
        });
        if sent.is_err() {
            return Err(kalem_core::Error::Unavailable("Sync is not running right now").into());
        }
        match heard.recv_timeout(self.tuning.close) {
            Ok(result) => result,
            Err(_) => Err(kalem_core::Error::Unavailable("Sync did not answer in time").into()),
        }
    }

    #[must_use]
    pub fn paths(&self) -> &SyncPaths {
        &self.paths
    }

    #[must_use]
    pub fn store_fs(&self) -> &dyn ProjectFs {
        self.store_fs.as_ref()
    }

    pub(super) fn is_dead(&self) -> bool {
        lock(&self.exited)
            .as_ref()
            .is_some_and(|exited| matches!(exited.try_recv(), Err(TryRecvError::Disconnected)))
    }

    #[cfg(test)]
    pub(crate) fn phase(&self) -> u8 {
        self.phase.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub(crate) fn settled(&self, limit: Duration) -> bool {
        let (done, heard) = mpsc::channel();
        self.send(Msg::Settled(done));
        heard.recv_timeout(limit).is_ok()
    }

    pub fn send(&self, msg: Msg) {
        self.try_send(msg);
    }

    pub fn try_send(&self, msg: Msg) -> bool {
        if matches!(&msg, Msg::Enable { .. }) {
            crate::log_timing(format_args!("enable submitted"));
        }
        self.tx.send(msg).is_ok()
    }

    #[must_use]
    pub fn snapshot(&self) -> SyncSnapshot {
        lock(&self.snapshot).clone()
    }

    #[must_use]
    pub fn driven_books(&self) -> u32 {
        u32::try_from(lock(&self.driven).len()).unwrap_or(u32::MAX)
    }

    #[must_use]
    pub(crate) fn driven_vault(&self, shared: &Arc<Shared>) -> Option<DrivenVault> {
        let shared = Arc::downgrade(shared);
        lock(&self.driven)
            .iter()
            .find(|vault| vault.shared.ptr_eq(&shared))
            .cloned()
    }

    #[must_use]
    pub fn account_session(&self) -> (u64, Option<String>) {
        let epoch = self.account_epoch.load(Ordering::SeqCst);
        (epoch, self.current_account())
    }

    #[must_use]
    pub fn validate_active_binding(
        &self,
        shared: &Arc<Shared>,
        account_epoch: u64,
        nonce: &str,
    ) -> bool {
        if !shared.is_open() || self.account_epoch.load(Ordering::SeqCst) != account_epoch {
            return false;
        }
        let Some(current) = self.current_account() else {
            return false;
        };
        let weak = Arc::downgrade(shared);
        lock(&self.active_bindings).iter().any(|b| {
            b.shared.ptr_eq(&weak)
                && b.nonce == nonce
                && b.account == current
                && b.account_epoch == account_epoch
        })
    }

    pub fn cancel_browse_for(&self, shared: Option<&Arc<Shared>>) {
        let mut slot = lock(&self.active_browse_cancel);
        let cancel = match (shared, slot.as_ref()) {
            (None, Some((_, flag))) => Some(flag.clone()),
            (Some(target), Some((weak, flag))) if weak.ptr_eq(&Arc::downgrade(target)) => {
                Some(flag.clone())
            }
            _ => None,
        };
        if let Some(flag) = cancel {
            flag.cancel();
            if shared.is_none() {
                *slot = None;
            }
        }
    }

    pub fn history_browse(&self, req: super::history_browse::HistoryBrowseReq) -> bool {
        {
            let mut slot = lock(&self.active_browse_cancel);
            if let Some((_, old)) =
                slot.replace((Arc::downgrade(&req.ctx.shared), req.ctx.cancel.clone()))
            {
                old.cancel();
            }
        }
        self.try_send(Msg::HistoryBrowse(req))
    }

    pub fn drain(&self, shared: &Arc<Shared>) -> bool {
        self.cancel_browse_for(Some(shared));
        let bound = self.tuning.close;
        let (done, heard) = mpsc::channel();
        let sent = self.tx.send(Msg::Close {
            shared: Arc::clone(shared),
            deadline: Instant::now() + bound,
            done,
        });
        if sent.is_err() {
            return true;
        }
        match heard.recv_timeout(bound) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => true,
            Err(RecvTimeoutError::Timeout) => {
                self.cancel.cancel_current();
                log("sync: a close waited out its bound; the door is cancelled");
                false
            }
        }
    }

    pub fn shutdown(&self) {
        lock(&self.active_bindings).clear();
        self.cancel_browse_for(None);
        let start = Instant::now();
        let (done, heard) = mpsc::channel();
        let sent = self
            .tx
            .send(Msg::Shutdown {
                deadline: start + self.tuning.close,
                done,
            })
            .is_ok();
        fence(Ordering::SeqCst);
        if sent && self.phase.load(Ordering::SeqCst) == PHASE_DIAL {
            self.cancel.shut();
        }
        if sent && heard.recv_timeout(self.tuning.close).is_err() {
            log("sync: quit waited out the close bound; the door is cancelled");
        }
        self.cancel.shut();
        let exited = lock(&self.exited).take();
        if let Some(exited) = exited {
            let left = self.tuning.quit.saturating_sub(start.elapsed());
            if let Err(RecvTimeoutError::Timeout) = exited.recv_timeout(left) {
                log("sync: the worker did not end within the quit bound");
            }
        }
    }
}

impl Feed for Handle {
    fn running(&self) -> bool {
        self.snapshot().run == SyncRun::Running
    }

    fn current_account(&self) -> Option<String> {
        self.current_account()
    }

    fn signed_in(&self, account: &str, device_id: &str, gov: SharedGovernor) {
        self.signed_in(account, device_id, gov);
    }

    fn signed_out(&self, account: &str) {
        self.signed_out(account);
    }

    fn account_gone(&self, account: &str) {
        self.account_gone(account);
    }

    fn account_changed(&self, account: &str, session: SessionId) {
        self.send(Msg::Account {
            account: account.to_owned(),
            session,
        });
    }

    #[cfg(test)]
    fn account_view(&self, account: &str, view: &AccountView) -> u64 {
        let seq = self.govs.seed_view(account, view);
        if let Some(gov) = self.govs.get(account) {
            self.account_changed(account, gov.session());
        }
        seq
    }

    fn kit_pending(&self, account: &str, pending: bool, kit_day: Option<String>) {
        self.send(Msg::KitPending {
            account: account.to_owned(),
            pending,
            kit_day,
        });
    }

    #[cfg(test)]
    fn delete_on(&self, account: &str, delete_on: Option<u64>, seq: u64) {
        let session = self
            .govs
            .get(account)
            .expect("the test account exists")
            .session();
        self.send(Msg::DeleteOn {
            account: account.to_owned(),
            session,
            delete_on,
            seq,
        });
    }

    fn keychain_failed(&self) {
        self.send(Msg::KeychainFailed);
    }

    fn refresh(&self) {
        self.refresh();
    }

    fn vault_usage(&self, account: &str, rows: &[VaultRow], observed: snapshot::Reading) {
        self.send(Msg::VaultUsage {
            account: account.to_owned(),
            rows: rows.to_vec(),
            observed,
        });
    }

    fn book_handle(&self, account: &str, rpid: &str) -> SyncBookHandle {
        self.book_handle(account, rpid)
    }

    fn book(&self, handle: &SyncBookHandle) -> Option<(String, String)> {
        self.book(handle)
    }

    fn vault_gone(&self, account: &str, rpid: &str) {
        self.govs.discovery_vault_gone(account, rpid);
        self.send(Msg::VaultGone {
            account: account.to_owned(),
            rpid: rpid.to_owned(),
        });
    }

    fn snapshot(&self) -> SyncSnapshot {
        self.snapshot()
    }

    fn driven_books(&self) -> u32 {
        self.driven_books()
    }
}
