use super::*;

pub enum JobFail {
    Elsewhere,
    Error(IpcError),
    Paced(Millis),
}

impl From<IpcError> for JobFail {
    fn from(error: IpcError) -> Self {
        Self::Error(error)
    }
}

impl From<FlowError> for JobFail {
    fn from(error: FlowError) -> Self {
        error
            .pace_deadline()
            .map_or_else(|| Self::Error(flow_failure(&error)), Self::Paced)
    }
}

impl JobFail {
    pub(super) fn pace_failure() -> IpcError {
        flow_failure(&FlowError::Refused {
            retry_at: None,
            pace_only: true,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum CtxMiss {
    Token,
    Device(Option<SyncStateError>),
    Gone,
}

pub(super) fn book_files(root: &Path) -> u64 {
    let mut count = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if entry.file_name() != ".git" {
                    stack.push(entry.path());
                }
            } else if kind.is_file() {
                count += 1;
            }
        }
    }
    count
}

pub(super) fn bindings_unreadable() -> IpcError {
    IpcError {
        kind: ErrorKind::Io,
        message: "Sync's list of books on this device does not read".into(),
    }
}

pub(super) fn binding_not_saved() -> IpcError {
    IpcError {
        kind: ErrorKind::Io,
        message: "Sync's list of books on this device could not be saved".into(),
    }
}

fn persist_kind(error: &StoreError) -> std::io::ErrorKind {
    match error {
        StoreError::NotSaved { kind } => *kind,
        StoreError::Corrupt | StoreError::Unreadable => std::io::ErrorKind::Other,
    }
}

impl Worker {
    pub(super) fn open_book_index(&self) -> Option<usize> {
        self.vaults.iter().rposition(|v| v.closing.is_none())
    }

    pub(super) fn open_book_mut(&mut self) -> Option<&mut Vault> {
        let i = self.open_book_index()?;
        self.vaults.get_mut(i)
    }

    pub(super) fn add_book(&mut self, shared: Arc<Shared>, added: Added, revive: bool) {
        if self.shutting.is_some()
            || !shared.is_open()
            || (revive
                && self
                    .wrong_book
                    .as_ref()
                    .is_some_and(|w| Arc::ptr_eq(&w.shared, &shared)))
        {
            return;
        }
        if revive
            && let Some(key) = &added.key
            && !matches!(
                store::read_recovery(
                    self.fs.as_ref(),
                    &self.paths,
                    &added.account,
                    key,
                    &shared.sync_book().0,
                ),
                Ok(None)
            )
        {
            return;
        }
        let same = |v: &Vault| v.account == added.account && v.rpid == added.rpid;
        if let Some(i) = self
            .vaults
            .iter()
            .position(|v| Arc::ptr_eq(&v.shared, &shared) && v.closing.is_none())
        {
            if same(&self.vaults[i]) {
                return;
            }
            log("sync: the book's binding changed; its old vault's driver closes");
            self.release_hold(i);
            let deadline = Instant::now() + self.tuning.close;
            let now = self.now();
            self.begin_close(i, now, deadline, None);
        } else if revive
            && let Some(vault) = self
                .vaults
                .iter_mut()
                .find(|v| Arc::ptr_eq(&v.shared, &shared) && v.closing.is_some() && same(v))
        {
            if vault.closing.as_ref().is_some_and(|c| !c.merged)
                && let Some(closing) = vault.closing.take()
            {
                for ack in closing.acks {
                    ack.fire();
                }
            }
            return;
        }
        if added.saw_state.is_some()
            && let Some(key) = &added.key
        {
            self.reopen_pending.remove(key);
        }
        let awaiting = shared.awaits_first_sync();
        self.vaults.push(Vault {
            book_instance: shared.sync_save_stamp().instance,
            binding_nonce: format!("{:032x}", rand::random::<u128>()),
            shared,
            account: added.account,
            rpid: added.rpid,
            key: added.key,
            saw_state: added.saw_state,
            awaiting,
            history_grant: None,
            history_replay: None,
            online_history_cache: Default::default(),
            driver: None,
            remote: None,
            keys: SyncKeys::Waiting,
            keys_remote: false,
            device_error: None,
            want_open: true,
            network_wait: false,
            wake: Wake::Idle,
            ask: None,
            closing: None,
            rewaits: 0,
        });
    }

    pub(super) fn job_ctx(&mut self, account: &str, now: Millis) -> Result<(), IpcError> {
        if self.ensure_ctx(account, now).is_err() || !self.door_ready(now) {
            return Err(IpcError {
                kind: ErrorKind::Invalid,
                message: "Sync can't reach the account from this device: sign in again".into(),
            });
        }
        self.reserve(now);
        self.phase.store(PHASE_VAULT, Ordering::SeqCst);
        Ok(())
    }

    // adr:e4-2c-1-account-thread
    pub(super) fn ensure_ctx(&mut self, account: &str, now: Millis) -> Result<(), CtxMiss> {
        if self.current_account().as_deref() != Some(account) {
            return Err(CtxMiss::Gone);
        }
        if self.ctx.as_ref().is_some_and(|ctx| ctx.account == account) {
            return Ok(());
        }
        if self.cancel.is_shut() {
            return Err(CtxMiss::Gone);
        }
        if let Some(old) = self.ctx.as_ref().map(|ctx| ctx.account.clone()) {
            self.drop_account(&old);
        }
        let gov = self.govs.get_or(account, || self.doors.governor());
        let Some(token) = self.doors.token(account) else {
            log("sync: no device token for the book's account; Sync waits for a sign-in");
            return Err(CtxMiss::Token);
        };
        let Some(device_path) = self.paths.device(account) else {
            log("sync: the account id cannot name a folder; Sync waits");
            return Err(CtxMiss::Device(None));
        };
        let fresh = store::device_id_from(rand::random::<[u8; 5]>());
        let owner = match DeviceOwner::open(Arc::clone(&self.fs), device_path, fresh) {
            Ok(owner) => owner,
            Err(error) => {
                log("sync: the device file did not read or save; Sync waits");
                let kind = match error {
                    StoreError::NotSaved { kind } => Some(snapshot::state_error_of(kind)),
                    StoreError::Corrupt | StoreError::Unreadable => None,
                };
                return Err(CtxMiss::Device(kind));
            }
        };
        gov.lock().sync_wall(now, self.wall_now());
        if self.govs.claim_resume(account) {
            match owner.image().day.clone() {
                Some(day)
                    if {
                        let gov = gov.lock();
                        day.utc_day == gov.request_day(now) && gov.day_used(now) >= day.reserved
                    } =>
                {
                    gov.lock().set_reserved(day.utc_day, day.reserved);
                }
                _ => owner.resume(&gov, now),
            }
        }
        let door = self.doors.http();
        self.cancel.install(&door.cancel_flag());
        let live = self.new_live(&door, &gov, &token, now);
        let poll = self.doors.polls().then(|| Poll {
            next_at: Millis::from_u64(now.as_u64().saturating_add(POLL_DOWN_MS)),
            etag: None,
            cursors: std::collections::BTreeMap::new(),
        });
        self.ctx = Some(AccountCtx {
            account: account.to_owned(),
            token,
            gov,
            door,
            live,
            last_live: None,
            owner: Rc::new(RefCell::new(owner)),
            not_saved: false,
            not_saved_error: None,
            poll,
            next_recheck: None,
            notices_rev: None,
            live_off: false,
        });
        Ok(())
    }

    pub(super) fn sync_active_bindings(&self) {
        let current = self.current_account();
        let epoch = self.account_epoch.load(Ordering::SeqCst);
        let next: Vec<ActiveBinding> = if self.shutting.is_some() {
            Vec::new()
        } else {
            self.vaults
                .iter()
                .filter(|v| {
                    v.closing.is_none()
                        && v.driver.is_some()
                        && current.as_deref() == Some(v.account.as_str())
                })
                .map(|v| ActiveBinding {
                    shared: Arc::downgrade(&v.shared),
                    nonce: v.binding_nonce.clone(),
                    account: v.account.clone(),
                    rpid: v.rpid.clone(),
                    account_epoch: epoch,
                })
                .collect()
        };
        let mut published = lock(&self.active_bindings);
        if *published != next {
            *published = next;
        }
    }

    pub(super) fn revoke_active_bindings(&self, shared: Option<&Arc<Shared>>) {
        let mut published = lock(&self.active_bindings);
        match shared {
            None => published.clear(),
            Some(target) => {
                let weak = Arc::downgrade(target);
                published.retain(|b| !b.shared.ptr_eq(&weak));
            }
        }
    }

    pub(super) fn drop_account(&mut self, account: &str) {
        self.cancel_active_browse_all(kalem_core::sync_model::SyncOnlineBrowseFail::SignedOut);
        self.revoke_active_bindings(None);
        self.vault_usage.remove(account);
        self.end_account_history(account);
        if self
            .join
            .as_ref()
            .is_some_and(|join| join.account == account)
        {
            self.join = None;
        }
        self.clear_net();
        for i in (0..self.vaults.len()).rev() {
            if self.vaults[i].account != account {
                continue;
            }
            if self.vaults[i].closing.is_some() {
                self.close_vault(i);
                continue;
            }
            let vault = &mut self.vaults[i];
            vault.driver = None;
            vault.remote = None;
            vault.online_history_cache.clear();
            vault.keys = SyncKeys::Waiting;
            vault.keys_remote = false;
            vault.device_error = None;
            vault.ask = None;
            vault.wake = Wake::Idle;
            vault.want_open = true;
            vault.network_wait = false;
        }
        if self.ctx.as_ref().is_some_and(|ctx| ctx.account == account) {
            drop(self.ctx.take());
        }
    }

    pub(super) fn current_account(&self) -> Option<String> {
        current_account_of(&self.account, self.fs.as_ref(), &self.paths)
    }

    pub(super) fn rebuild_account(&mut self, account: &str) {
        self.join = None;
        if let Some(old) = self.ctx.as_ref().map(|ctx| ctx.account.clone()) {
            self.drop_account(&old);
        }
        self.drop_account(account);
    }

    pub(super) fn store_hosted_id(&mut self, account: &str, device_id: &str) {
        let Some(path) = self.paths.device(account) else {
            log("sync: the account id cannot name a folder; Sync waits");
            return;
        };
        let fresh = store::device_id_from(rand::random::<[u8; 5]>());
        match DeviceOwner::open(Arc::clone(&self.fs), path, fresh) {
            Ok(mut owner) => {
                if owner.set_hosted_device_id(device_id).is_err() {
                    log("sync: the hosted device id was not saved");
                }
            }
            Err(_) => log("sync: the device file did not read or save; Sync waits"),
        }
    }

    pub(super) fn note_account_view(&mut self, account: &str, session: SessionId, now: Millis) {
        if self.current_account().as_deref() != Some(account) {
            return;
        }
        let kit_pending = self.doors.kit_pending(account);
        let kit_saved_day = self.doors.kit_saved_day(account);
        let govs = self.govs.clone();
        let Some(changed) = govs.with_view(account, session, |stamp, usage, view, checkout| {
            if let Some(state) = self.account_state.as_mut() {
                state.view = Some(snapshot::account_view(view, checkout));
                state.kit_pending = kit_pending;
                state.kit_saved_day = kit_saved_day;
            }
            let seq = stamp.sequence();
            let new_day_receipt = seq != self.delete_on_seq;
            if !new_day_receipt && usage == self.account_usage_stamp {
                return None;
            }
            self.delete_on = Some(view.delete_on.as_u64());
            self.delete_on_seq = seq;
            self.account_usage_stamp = usage;
            for vault in &mut self.vaults {
                if vault.account == account
                    && let Some(driver) = vault.driver.as_mut()
                {
                    driver.engine_mut().event(now, Event::Account(view.clone()));
                    vault.wake = Wake::Now;
                }
            }
            new_day_receipt.then_some(seq)
        }) else {
            return;
        };
        self.network_recovered(now);
        if let Some(seq) = changed
            && let Some(lane) = lock(&self.lane).clone()
        {
            lane.post(Req::NoteDeleteOn {
                account: account.to_owned(),
                session,
                seq,
            });
        }
    }

    pub(super) fn vault_gone(&mut self, account: &str, rpid: &str) {
        if let Some(usage) = self.vault_usage.get_mut(account) {
            usage.remove(rpid);
        }
        for i in (0..self.vaults.len()).rev() {
            if self.vaults[i].account == account && self.vaults[i].rpid == rpid {
                self.release_hold(i);
                self.close_vault(i);
            }
        }
        if let Some(ctx) = self.ctx.as_mut()
            && ctx.account == account
            && let Some(live) = ctx.live.as_mut()
        {
            live.remove_vault(rpid);
        }
        match store::bindings_to(self.fs.as_ref(), &self.paths, rpid) {
            Ok(bound) => {
                for (owner, key, binding) in bound {
                    let end = self.take_history_boundary(&owner, &key);
                    if store::unbind(self.fs.as_ref(), &self.paths, &owner, &key).is_err() {
                        if binding.history.is_some()
                            && let Some(path) = self.paths.bindings(&owner)
                        {
                            self.reconcile_history_close((owner, key), &path, end, None);
                        }
                        log("sync: a removed book's binding was not cleared");
                    }
                }
            }
            Err(_) => log("sync: a removed book's bindings do not read"),
        }
        if store::retire_vault(
            self.fs.as_ref(),
            &self.paths,
            account,
            rpid,
            self.wall_now(),
        )
        .is_err()
        {
            log("sync: a removed book's local Sync data could not be retired");
        }
    }

    pub(super) fn account_gone(&mut self, account: &str) {
        self.cancel_active_browse_all(kalem_core::sync_model::SyncOnlineBrowseFail::SignedOut);
        self.revoke_active_bindings(None);
        self.end_account_history(account);
        while let Some(i) = self.vaults.iter().rposition(|v| v.account == account) {
            self.release_hold(i);
            self.close_vault(i);
        }
        if self.ctx.as_ref().is_some_and(|ctx| ctx.account == account) {
            drop(self.ctx.take());
        }
        self.account_state = None;
        self.delete_on = None;
        self.delete_on_seq = 0;
        self.account_usage_stamp = None;
        self.clear_net();
        if store::remove_account(self.fs.as_ref(), &self.paths, account).is_err() {
            log("sync: a deleted account's folder was not removed");
        }
    }

    pub(super) fn vault_of_mut(&mut self, shared: &Arc<Shared>) -> Option<&mut Vault> {
        self.vaults
            .iter_mut()
            .find(|v| Arc::ptr_eq(&v.shared, shared) && v.closing.is_none())
    }

    pub(super) fn drop_book(&mut self, shared: &Arc<Shared>) {
        if let Some(i) = self
            .vaults
            .iter()
            .position(|v| Arc::ptr_eq(&v.shared, shared) && v.closing.is_none())
        {
            self.release_hold(i);
            self.close_vault(i);
        }
    }

    pub(super) fn release_hold(&mut self, i: usize) {
        if let Some(vault) = self.vaults.get_mut(i)
            && vault.awaiting
        {
            vault.shared.set_awaits_first_sync(false);
            vault.awaiting = false;
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 255 lines"
    )]
    pub(super) fn open_vault(&mut self, shared: &Arc<Shared>) {
        let now = self.now();
        let Some((account, rpid, key, saw_state)) = self.vault_of_mut(shared).map(|v| {
            (
                v.account.clone(),
                v.rpid.clone(),
                v.key.clone(),
                v.saw_state,
            )
        }) else {
            return;
        };
        if let Some(key) = &key {
            let current = self.current_account();
            match store::lookup_key(self.fs.as_ref(), &self.paths, key, current.as_deref()) {
                Lookup::Bound(bound)
                    if bound.account == account
                        && bound.binding.rpid == rpid
                        && !bound.binding.off => {}
                Lookup::Unknown => {
                    log("sync: the book's binding does not read; it waits");
                    return;
                }
                _ => {
                    log("sync: the book's binding is off or names another vault; it does not sync");
                    self.drop_book(shared);
                    return;
                }
            }
        }
        if let Some(key) = &key
            && matches!(
                store::read_recovery(self.fs.as_ref(), &self.paths, &account, key, &shared.sync_book().0),
                Ok(Some(plan)) if plan.fresh_binding && plan.excluded == rpid
            )
        {
            self.drop_book(shared);
            return;
        }
        match self.ensure_ctx(&account, now) {
            Ok(()) => {
                if let Some(vault) = self.vault_of_mut(shared) {
                    vault.device_error = None;
                    vault.network_wait = false;
                }
            }
            Err(CtxMiss::Token) => {
                if let Some(vault) = self.vault_of_mut(shared) {
                    vault.keys_remote = false;
                    vault.device_error = None;
                }
                return;
            }
            Err(CtxMiss::Device(error)) => {
                if let Some(vault) = self.vault_of_mut(shared) {
                    vault.keys_remote = true;
                    vault.device_error = error;
                }
                return;
            }
            Err(CtxMiss::Gone) => {
                return;
            }
        }
        if self.vault_of_mut(shared).is_none() {
            return;
        }
        self.reserve(now);
        let Some(ctx) = self.ctx.as_ref() else {
            return;
        };
        let access = match self
            .doors
            .vault_keys(&ctx.door, &ctx.gov, &account, &rpid, &ctx.token, now)
        {
            VaultKeysOut::Ready(access) => access,
            VaultKeysOut::NoKeys => {
                log("sync: the book's keys are not here yet; it waits for them");
                if let Some(vault) = self.vault_of_mut(shared) {
                    vault.keys_remote = false;
                }
                return;
            }
            VaultKeysOut::NoProject => {
                self.note_net(now, Net::Ok);
                if let Some(vault) = self.vault_of_mut(shared) {
                    vault.keys_remote = true;
                }
                return;
            }
            VaultKeysOut::Flow(error) => {
                let net = Self::net_of_flow(&error);
                self.note_net(now, net);
                if let Some(vault) = self.vault_of_mut(shared) {
                    vault.keys_remote = true;
                    vault.network_wait = net == Net::Lost
                        || matches!(
                            error,
                            FlowError::Refused {
                                retry_at: Some(_),
                                ..
                            }
                        );
                }
                return;
            }
        };
        self.note_net(now, Net::Ok);
        self.read_lane();
        if !shared.is_open() || self.vault_of_mut(shared).is_none() {
            return;
        }
        let binding = if let Some(key) = &key {
            let project_id = shared.sync_book().0;
            let folder_id = super::super::bind::folder_project_id(&shared.sync_root());
            let Ok(Some(binding)) = store::binding_of(self.fs.as_ref(), &self.paths, &account, key)
            else {
                return;
            };
            if binding.rpid != rpid || binding.off {
                self.drop_book(shared);
                return;
            }
            let Some(folder_id) = folder_id else {
                log("sync: the book's project file does not read; the book waits");
                return;
            };
            if folder_id != binding.project_id {
                self.wrong_book = Some(super::recovery::WrongBook {
                    shared: Arc::clone(shared),
                    rpid: rpid.clone(),
                });
                self.drop_book(shared);
                return;
            }
            if folder_id != project_id {
                return;
            }
            if !shared.is_open() || self.current_account().as_deref() != Some(&account) {
                return;
            }
            if access
                .remote_project_id
                .as_ref()
                .is_some_and(|remote| remote != &project_id)
            {
                self.mark_wrong_book(shared, &account, key, &binding);
                self.drop_book(shared);
                return;
            }
            Some(binding)
        } else {
            None
        };
        let fetched_unsettled = binding.as_ref().is_some_and(|b| b.fetched && !b.settled);
        let Some(ctx) = self.ctx.as_ref() else {
            return;
        };
        let Some(state_path) = self.paths.vault(&account, &rpid) else {
            log("sync: the vault id cannot name a file; the book does not sync");
            return;
        };
        let device = ctx.owner.borrow().image().device.clone();
        let (mut state, first_sync, guarded_offer) = match store::read_vault(
            self.fs.as_ref(),
            &state_path,
        ) {
            Ok(Some(state)) => {
                if saw_state == Some(false) {
                    log(
                        "sync: the book opened unseeded beside a state file; it does not sync until it opens again",
                    );
                    self.drop_book(shared);
                    return;
                }
                let asking = matches!(state.pause, Some(Pause::FirstSync { .. }))
                    || state.first_sync.is_some();
                let first_sync = asking || state.provisional;
                (state, first_sync, false)
            }
            Ok(None) => (fresh_state(device), true, fetched_unsettled),
            Err(StoreError::Unreadable) => {
                log("sync: a vault's state file does not read; the book waits");
                return;
            }
            Err(_) => {
                log("sync: a vault's state file does not parse; it syncs as never synced");
                (fresh_state(device), true, false)
            }
        };
        if let Some(key) = &key {
            let project_id = shared.sync_book().0;
            if !self.admit_recovered_open(shared, &account, key, &rpid, &project_id, saw_state) {
                return;
            }
        }
        if key.is_some()
            && access
                .remote_project_id
                .as_ref()
                .is_some_and(|id| id == &shared.sync_book().0)
            && matches!(state.pause, Some(Pause::DifferentBook))
        {
            state.pause = None;
        }
        state.activity.note_title(&shared.sync_book().1);
        let evidence_floor = state.history.clock_bound();
        if ctx.owner.borrow_mut().note_floor(evidence_floor).is_err() {
            log("sync: the vault's clock bound was not saved; the book waits");
            return;
        }
        let floor = ctx.owner.borrow().image().floor;
        let segments = store::HistorySegments::open(Arc::clone(&self.fs), &state_path, &state);
        let remote = self
            .doors
            .remote(&ctx.door, &ctx.gov, &rpid, &ctx.token, now);
        let owner = Rc::clone(&ctx.owner);
        let fs = Arc::clone(&self.fs);
        let persist: Persist = Box::new(move |state: &[u8], floor: u64| {
            owner
                .borrow_mut()
                .note_floor(floor)
                .map_err(|error| PersistFailed(persist_kind(&error)))?;
            store::write_vault_state(fs.as_ref(), &state_path, state)
                .map_err(|error| PersistFailed(persist_kind(&error)))
        });
        let opened = Driver::open_split(
            Arc::clone(shared),
            state,
            floor,
            access.keys,
            EngineBinding {
                remote_project_id: access.remote_project_id,
                first_sync,
            },
            self.doors.config(),
            remote.caps(),
            ctx.gov.clone(),
            persist,
            self.rng.next_u64(),
        );
        match opened {
            Ok(mut driver) => {
                driver.set_history_segments(segments);
                if guarded_offer {
                    driver.engine_mut().offer_guarded_install();
                }
                shared.set_syncs_through_kalem(true);
                shared.set_opened_bound(true);
                driver.set_waker(Arc::clone(&self.waker));
                self.govs
                    .with_view(&account, ctx.gov.session(), |_, _, view, _| {
                        driver.engine_mut().event(now, Event::Account(view.clone()));
                    });
                driver.engine_mut().event(now, Event::Hint(Hint::Open));
                let Some(vault) = self.vault_of_mut(shared) else {
                    return;
                };
                vault.driver = Some(driver);
                vault.remote = Some(remote);
                vault.keys = SyncKeys::Ok;
                vault.wake = Wake::Now;
                if !first_sync && let (Some(key), Some(binding)) = (&key, binding.as_ref()) {
                    self.restore_history_consent(shared, &account, key, binding);
                }
            }
            Err(OpenError::Refused(why)) => {
                log(&format!("sync: the book does not sync ({why})"));
            }
            Err(OpenError::Project(_)) => log("sync: the book does not sync (its project)"),
        }
    }

    pub(super) fn release_folder_files(&mut self, i: usize) {
        let Some(vault) = self.vaults.get(i) else {
            return;
        };
        if !vault.awaiting
            || !vault.driver.as_ref().is_some_and(|driver| {
                !driver.engine().state().provisional && driver.status().last_settled.is_some()
            })
        {
            return;
        }
        if let Some(key) = &vault.key
            && store::set_settled(self.fs.as_ref(), &self.paths, &vault.account, key).is_err()
        {
            log("sync: the book's first settled round was not saved; the next open holds again");
        }
        self.release_hold(i);
    }

    pub(super) fn drop_settled_ask(&mut self, i: usize) {
        let Some(vault) = self.vaults.get_mut(i) else {
            return;
        };
        let (Some(driver), Some((_, ask))) = (vault.driver.as_ref(), vault.ask.as_ref()) else {
            return;
        };
        let pause = &driver.engine().state().pause;
        let stands = match ask {
            Ask::FirstSync { .. } => matches!(pause, Some(Pause::FirstSync { .. })),
            Ask::BulkDelete { .. } => matches!(pause, Some(Pause::BulkDelete { .. })),
            Ask::RemoteMissing { key } => driver.engine().state().remote_missing.contains(key),
            Ask::OlderCopy { .. } => true,
        };
        if !stands || !driver.engine().ask_is_current(ask) {
            vault.ask = None;
        }
    }
}
