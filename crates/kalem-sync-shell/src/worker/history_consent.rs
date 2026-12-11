use super::books::{binding_not_saved, bindings_unreadable};
use super::*;
use kalem_core::git::checkpoint::CheckpointContext;
use kalem_core::git::checkpoint_key::CheckpointBinding;
use store::{BindingEnd, Bindings, HistoryConsent, set_history_consent};

const INTERVAL_MASK: u64 = (1 << 53) - 1;

pub(super) struct ConsentJob {
    pub(super) shared: Arc<Shared>,
    pub(super) account: String,
    pub(super) rpid: String,
    pub(super) binding_nonce: String,
    pub(super) expected: Option<u64>,
    pub(super) on: bool,
    pub(super) done: Sender<Result<(), IpcError>>,
}

#[derive(Default)]
pub(super) struct PendingCloses {
    bindings: BTreeMap<(String, String), HistoryEnd>,
    accounts: std::collections::BTreeSet<String>,
    active: BTreeMap<(String, String), Vec<std::sync::Weak<Shared>>>,
}

#[derive(Clone)]
struct HistoryEnd {
    tip: Option<String>,
    uninstalled: Option<u64>,
}

impl HistoryEnd {
    fn boundary(&self, interval: &HistoryConsent) -> Option<String> {
        if self.uninstalled == Some(interval.id) {
            interval.start.clone()
        } else {
            self.tip.clone()
        }
    }
}

fn unavailable() -> IpcError {
    IpcError {
        kind: ErrorKind::Invalid,
        message: "this book is not ready for synced History".into(),
    }
}

fn checkpoint_binding(
    account: &str,
    binding: &StoreBinding,
    repository: String,
    interval: u64,
) -> CheckpointBinding {
    CheckpointBinding {
        account: account.to_owned(),
        rpid: binding.rpid.clone(),
        project_id: binding.project_id.clone(),
        repository,
        interval,
    }
}

fn close_file(
    fs: &dyn ProjectFs,
    path: &Path,
    confirm_rename: bool,
    mut boundary: impl FnMut(&str, &HistoryConsent) -> Option<Option<String>>,
) -> Result<(), StoreError> {
    let mut file = Bindings::read(fs, path)?;
    let mut changed = false;
    for (key, binding) in &mut file.bindings {
        if let Some(end) = binding
            .history
            .as_ref()
            .and_then(|record| boundary(key, record))
        {
            set_history_consent(binding, None, end);
            changed = true;
        }
    }
    if changed {
        return file.write(fs, path);
    }
    if confirm_rename && let Some(dir) = path.parent() {
        match fs.sync_dir(dir) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(StoreError::NotSaved { kind: error.kind() }),
        }
    }
    Ok(())
}

fn next_interval(binding: &StoreBinding) -> Result<u64, IpcError> {
    loop {
        let id =
            u64::from_le_bytes(*random_array::<8>().map_err(|_| unavailable())?) & INTERVAL_MASK;
        if id != 0
            && binding
                .history
                .as_ref()
                .is_none_or(|record| record.id != id)
            && !binding
                .history_closed
                .iter()
                .any(|record| record.interval.id == id)
        {
            return Ok(id);
        }
    }
}

impl Worker {
    pub(super) fn queue_history_consent(
        &mut self,
        shared: Arc<Shared>,
        nonce: &str,
        on: bool,
        done: Sender<Result<(), IpcError>>,
    ) {
        if !self.accepts_jobs() || !shared.is_open() {
            let _ = done.send(Err(unavailable()));
            return;
        }
        let Some(vault) = self
            .vault_of_mut(&shared)
            .filter(|vault| vault.binding_nonce == nonce)
        else {
            let _ = done.send(Err(unavailable()));
            return;
        };
        let job = ConsentJob {
            shared,
            account: vault.account.clone(),
            rpid: vault.rpid.clone(),
            binding_nonce: vault.binding_nonce.clone(),
            expected: vault.history_grant,
            on,
            done,
        };
        self.jobs.push_back(Job::History(job));
    }

    pub(super) fn apply_history_consent(&mut self, job: &ConsentJob) -> Result<(), IpcError> {
        let shared = &job.shared;
        let account = &job.account;
        if !shared.is_open() || self.current_account().as_ref() != Some(account) {
            return Err(unavailable());
        }
        let vault = self.vault_of_mut(shared).ok_or_else(unavailable)?;
        if vault.account != *account
            || vault.rpid != job.rpid
            || vault.binding_nonce != job.binding_nonce
            || vault.history_grant != job.expected
        {
            return Err(unavailable());
        }
        if job.on
            && !vault.driver.as_ref().is_some_and(|driver| {
                let state = driver.engine().state();
                !state.provisional
                    && state.first_sync.is_none()
                    && !matches!(state.pause, Some(Pause::FirstSync { .. }))
            })
        {
            return Err(unavailable());
        }
        let key = vault.key.clone().ok_or_else(unavailable)?;
        let path = self
            .paths
            .bindings(account)
            .ok_or_else(bindings_unreadable)?;
        let address = (account.clone(), key.clone());
        if let Some(pending) = self.history_closes.bindings.get(&address).cloned() {
            self.reconcile_history_close(address.clone(), &path, pending.tip, pending.uninstalled);
            if self.history_closes.bindings.contains_key(&address) {
                return Err(binding_not_saved());
            }
        }
        let mut file = match Bindings::read(self.fs.as_ref(), &path) {
            Ok(file) => file,
            Err(_) => {
                let end = self.take_history_boundary(account, &key);
                self.reconcile_history_close(address, &path, end, None);
                return Err(bindings_unreadable());
            }
        };
        let binding = file.bindings.get(&key).ok_or_else(unavailable)?;
        if binding.rpid != job.rpid || binding.project_id != shared.sync_book().0 {
            return Err(unavailable());
        }
        if job.on
            && (binding.off || !binding.settled || self.history_closes.accounts.contains(account))
        {
            return Err(unavailable());
        }

        let end = self.take_history_boundary(account, &key);
        let mut attempted = None;
        let mut replay_key = None;
        let result = if job.on {
            (|| {
                let repository = shared.checkpoint_repository().ok_or_else(unavailable)?;
                let binding = file.bindings.get(&key).ok_or_else(unavailable)?;
                let id = next_interval(binding)?;
                let proof = checkpoint_binding(account, binding, repository.clone(), id);
                let signing = self
                    .doors
                    .checkpoint_key(&proof, None)
                    .ok_or_else(unavailable)?;
                let key_id = signing.id().to_hex().to_string();
                replay_key = Some(signing.clone());
                shared.install_checkpoint(&repository, unavailable(), |head| {
                    let interval = HistoryConsent {
                        id,
                        key_id,
                        repository: repository.clone(),
                        start: head.map(|oid| oid.to_string()),
                        replay: Default::default(),
                        extra: Default::default(),
                    };
                    attempted = Some(id);
                    let binding = file.bindings.get_mut(&key).ok_or_else(unavailable)?;
                    set_history_consent(binding, Some(interval), end.clone());
                    file.write(self.fs.as_ref(), &path)
                        .map_err(|_| binding_not_saved())?;
                    Ok(CheckpointContext::at(proof, Some(signing), head)
                        .with_waker(self.history_waker.clone()))
                })
            })()
        } else {
            let binding = file.bindings.get_mut(&key).ok_or_else(unavailable)?;
            set_history_consent(binding, None, end.clone());
            file.write(self.fs.as_ref(), &path)
                .map_err(|_| binding_not_saved())
        };
        if let Err(error) = result {
            self.reconcile_history_close(address, &path, end, attempted);
            return Err(error);
        }
        self.history_closes.bindings.remove(&address);
        if let Some(id) = attempted {
            self.set_history_grant(shared, account, &key, id);
            if let Some(binding) = file.bindings.get(&key)
                && let Some(interval) = &binding.history
            {
                let proof = checkpoint_binding(account, binding, interval.repository.clone(), id);
                self.start_history_replay(shared, proof, interval, replay_key);
            }
        }
        Ok(())
    }

    pub(super) fn restore_history_consent(
        &mut self,
        shared: &Arc<Shared>,
        account: &str,
        key: &str,
        binding: &StoreBinding,
    ) {
        if binding.off
            || !binding.settled
            || self.history_closes.accounts.contains(account)
            || self
                .history_closes
                .bindings
                .contains_key(&(account.to_owned(), key.to_owned()))
        {
            return;
        }
        let Some(interval) = binding
            .history
            .as_ref()
            .filter(|record| (1..=INTERVAL_MASK).contains(&record.id))
        else {
            return;
        };
        let Some(repository) = shared.checkpoint_repository() else {
            return;
        };
        if repository != interval.repository {
            let end = self.take_history_boundary(account, key);
            if let Some(path) = self.paths.bindings(account) {
                self.reconcile_history_close(
                    (account.to_owned(), key.to_owned()),
                    &path,
                    end,
                    None,
                );
            }
            return;
        }
        let Ok(key_id) = blake3::Hash::from_hex(&interval.key_id) else {
            return;
        };
        let Ok(start) = interval
            .start
            .as_deref()
            .map(git2::Oid::from_str)
            .transpose()
        else {
            return;
        };
        let proof = checkpoint_binding(account, binding, repository.clone(), interval.id);
        let signing = self.doors.checkpoint_key(&proof, Some(key_id));
        if shared
            .install_checkpoint(&repository, (), |_| {
                Ok(CheckpointContext::at(proof.clone(), signing.clone(), start)
                    .with_waker(self.history_waker.clone()))
            })
            .is_ok()
        {
            self.set_history_grant(shared, account, key, interval.id);
            self.start_history_replay(shared, proof, interval, signing);
        }
    }

    fn set_history_grant(&mut self, shared: &Arc<Shared>, account: &str, key: &str, id: u64) {
        if let Some(vault) = self.vault_of_mut(shared) {
            vault.history_grant = Some(id);
            if let Some(driver) = &mut vault.driver {
                driver.engine_mut().set_history_interval(Some(id));
                vault.wake = Wake::Now;
            }
            self.history_closes.active.retain(|_, handles| {
                handles.retain(|handle| handle.strong_count() != 0);
                !handles.is_empty()
            });
            let handles = self
                .history_closes
                .active
                .entry((account.to_owned(), key.to_owned()))
                .or_default();
            let handle = Arc::downgrade(shared);
            if !handles.iter().any(|current| current.ptr_eq(&handle)) {
                handles.push(handle);
            }
        }
    }

    pub(super) fn take_history_boundary(&mut self, account: &str, key: &str) -> Option<String> {
        let address = (account.to_owned(), key.to_owned());
        for vault in &mut self.vaults {
            if vault.account == account && vault.key.as_deref() == Some(key) {
                vault.history_grant = None;
                if let Some(driver) = &mut vault.driver {
                    driver.engine_mut().set_history_interval(None);
                }
                vault.history_replay = None;
            }
        }
        let mut end = self
            .history_closes
            .bindings
            .get(&address)
            .and_then(|pending| pending.tip.clone());
        for handle in self
            .history_closes
            .active
            .remove(&address)
            .into_iter()
            .flatten()
        {
            if let Some(shared) = handle.upgrade() {
                end = shared.clear_checkpoint().or(end);
            }
        }
        end
    }

    pub(super) fn reconcile_history_close(
        &mut self,
        address: (String, String),
        path: &Path,
        end: Option<String>,
        attempted: Option<u64>,
    ) {
        let end = HistoryEnd {
            tip: end,
            uninstalled: attempted,
        };
        let result = close_file(self.fs.as_ref(), path, true, |key, record| {
            (key == address.1).then(|| end.boundary(record))
        });
        if result.is_ok() {
            self.history_closes.bindings.remove(&address);
        } else {
            self.history_closes.bindings.insert(address, end);
        }
    }

    pub(super) fn end_account_history(&mut self, account: &str) {
        self.jobs.retain(|job| match job {
            Job::History(job) if job.account == account => {
                let _ = job.done.send(Err(unavailable()));
                false
            }
            Job::RestartHistory(job) if job.account == account => {
                let _ = job.done.send(Err(unavailable()));
                false
            }
            _ => true,
        });
        let roots: Vec<_> = self
            .history_closes
            .active
            .keys()
            .filter(|(owner, _)| owner == account)
            .map(|(_, key)| key.clone())
            .collect();
        let ends: BTreeMap<_, _> = roots
            .into_iter()
            .map(|key| {
                let end = self.take_history_boundary(account, &key);
                (key, end)
            })
            .collect();
        let close = |confirm_rename| {
            let path = self.paths.bindings(account).ok_or(StoreError::Corrupt)?;
            close_file(self.fs.as_ref(), &path, confirm_rename, |key, record| {
                let pending = self
                    .history_closes
                    .bindings
                    .get(&(account.to_owned(), key.to_owned()));
                Some(
                    ends.get(key)
                        .cloned()
                        .unwrap_or_else(|| pending.and_then(|end| end.boundary(record))),
                )
            })
        };
        if close(self.history_closes.accounts.contains(account))
            .or_else(|_| close(true))
            .is_ok()
        {
            self.history_closes.accounts.remove(account);
            self.history_closes
                .bindings
                .retain(|(owner, _), _| owner != account);
        } else {
            self.history_closes.accounts.insert(account.to_owned());
            self.history_closes
                .bindings
                .extend(ends.into_iter().map(|(key, tip)| {
                    (
                        (account.to_owned(), key),
                        HistoryEnd {
                            tip,
                            uninstalled: None,
                        },
                    )
                }));
            log("sync: the account's History consent could not be ended on disk");
        }
    }

    pub(super) fn bind_book(
        &mut self,
        account: &str,
        key: &str,
        excluded: Option<&str>,
        binding: StoreBinding,
    ) -> Result<(), StoreError> {
        let fs = Arc::clone(&self.fs);
        let paths = self.paths.clone();
        let mut closing = None;
        let close = || {
            let tip = self.take_history_boundary(account, key);
            closing = Some(tip.clone());
            BindingEnd {
                at: self.wall_now(),
                tip,
            }
        };
        let result = match excluded {
            Some(old) => {
                store::supersede_binding(fs.as_ref(), &paths, account, key, old, binding, close)
            }
            None => store::bind_at(fs.as_ref(), &paths, account, key, binding, close),
        };
        if let Some(end) = closing {
            let address = (account.to_owned(), key.to_owned());
            if result.is_err() {
                if let Some(path) = paths.bindings(account) {
                    self.reconcile_history_close(address, &path, end, None);
                }
            } else {
                self.history_closes.bindings.remove(&address);
            }
        }
        result
    }

    pub(super) fn disable_book(
        &mut self,
        key: &str,
        shared: Option<&Arc<Shared>>,
    ) -> Result<(), IpcError> {
        if self.join.as_ref().is_some_and(|join| join.key == key) {
            self.join = None;
        }
        let current = self.current_account();
        match store::lookup_key(self.fs.as_ref(), &self.paths, key, current.as_deref()) {
            Lookup::Bound(bound) => {
                let end = self.take_history_boundary(&bound.account, key);
                let address = (bound.account.clone(), key.to_owned());
                if store::set_off(
                    self.fs.as_ref(),
                    &self.paths,
                    &bound.account,
                    key,
                    true,
                    end.clone(),
                )
                .is_err()
                {
                    if let Some(path) = self.paths.bindings(&bound.account) {
                        self.reconcile_history_close(address, &path, end, None);
                    }
                    return Err(binding_not_saved());
                }
                self.history_closes.bindings.remove(&address);
            }
            Lookup::Unknown => return Err(bindings_unreadable()),
            Lookup::Unbound => {}
        }
        let now = self.now();
        let deadline = Instant::now() + self.tuning.close;
        for i in (0..self.vaults.len()).rev() {
            let vault = &self.vaults[i];
            let at_root = vault.key.as_deref() == Some(key)
                || shared.is_some_and(|s| Arc::ptr_eq(&vault.shared, s));
            if at_root && vault.closing.is_none() {
                self.release_hold(i);
                self.begin_close(i, now, deadline, None);
            }
        }
        Ok(())
    }
}

#[cfg(any(test, feature = "test-hooks"))]
mod tests;

#[cfg(any(test, feature = "test-hooks"))]
pub use tests::{timing_full_wake, timing_history_off};
