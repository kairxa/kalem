use super::books::{binding_not_saved, bindings_unreadable, book_files};
use super::jobs::{EnableProgress, EnrollmentMode};
use super::*;

enum EnableVaultOut {
    Ready(String),
    Join(FoundBook),
    Pace,
}

fn fetch_folder_ok(fs: &dyn ProjectFs, root: &Path) -> Result<(), IpcError> {
    let refuse = |message: &str| IpcError {
        kind: ErrorKind::AlreadyExists,
        message: message.to_owned(),
    };
    match fs.stat(root) {
        Ok(None) => Ok(()),
        Ok(Some(entry)) if !entry.is_dir => Err(refuse("the place chosen is a file, not a folder")),
        Ok(Some(_)) => match fs.list(root) {
            Ok(entries) if entries.is_empty() => Ok(()),
            Ok(_) => Err(refuse("the folder is not empty: choose a new or empty one")),
            Err(_) => Err(IpcError {
                kind: ErrorKind::Io,
                message: "the folder could not be read".into(),
            }),
        },
        Err(_) => Err(IpcError {
            kind: ErrorKind::Io,
            message: "the folder could not be read".into(),
        }),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Holds {
    Yes,
    No,
    Unknown,
}

fn folder_holds(root: &Path, project_id: &str) -> Holds {
    match std::fs::read(root.join(PROJECT_FILE)) {
        Ok(bytes) => match crate::core::project::format::project_from_yaml(&bytes) {
            Ok(file) if file.id == project_id => Holds::Yes,
            Ok(_) => Holds::No,
            Err(_) => Holds::Unknown,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Holds::No,
        Err(_) => Holds::Unknown,
    }
}

fn write_new(fs: &dyn ProjectFs, path: &Path, bytes: &[u8]) -> Result<(), IpcError> {
    let failed = |kind| IpcError {
        kind,
        message: "the book's project file could not be written".into(),
    };
    let tmp = crate::core::fs::unique_tmp(fs, path).map_err(|_| failed(ErrorKind::Io))?;
    fs.write_synced(&tmp, bytes)
        .map_err(|_| failed(ErrorKind::Io))?;
    match fs.install_new(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs.remove_file(&tmp);
            Err(failed(match e {
                crate::core::Error::AlreadyExists(_) => ErrorKind::AlreadyExists,
                _ => ErrorKind::Io,
            }))
        }
    }
}

fn flush_new_chain(
    fs: &dyn ProjectFs,
    root: &Path,
    made_from: Option<&Path>,
) -> std::io::Result<()> {
    fs.sync_dir(root)?;
    for dir in root.ancestors().skip(1) {
        fs.sync_dir(dir)?;
        if Some(dir) == made_from {
            break;
        }
    }
    Ok(())
}

fn claim_busy() -> IpcError {
    IpcError {
        kind: ErrorKind::Busy,
        message: "Sync is still closing this book in another folder; try again in a moment".into(),
    }
}

fn not_durable_yet() -> IpcError {
    IpcError {
        kind: ErrorKind::Io,
        message: "the book's folder could not be made durable on this disk".into(),
    }
}

fn not_a_book() -> IpcError {
    IpcError {
        kind: ErrorKind::Format,
        message: "the synced copy holds no book this Kalem can open".into(),
    }
}

impl Worker {
    pub(super) fn enable_book(
        &mut self,
        key: &str,
        book: Option<OpenBook>,
        allow_upload: bool,
        fresh_binding: bool,
        progress: &mut EnableProgress,
    ) -> Result<SyncEnable, JobFail> {
        let now = self.now();
        self.join = None;
        let Some(book) = book.filter(|b| b.shared.is_open()) else {
            return Err(super::recovery::open_changed().into());
        };
        let Some(account) = self.current_account() else {
            return Err(IpcError {
                kind: ErrorKind::Invalid,
                message: "sign in to Sync first".into(),
            }
            .into());
        };
        let binding = store::binding_of(self.fs.as_ref(), &self.paths, &account, key)
            .map_err(|_| bindings_unreadable())?;
        let bound = binding
            .as_ref()
            .is_some_and(|binding| binding.project_id == book.project_id);
        if !bound
            && progress.scope.is_none()
            && book.shared.settle() != crate::core::project::settle::Settle::Settled
        {
            return Err(not_durable_yet().into());
        }
        if let Some(recovery) =
            self.recovery_for(&account, key, &book, binding.as_ref(), fresh_binding)?
        {
            return self.enable_recovery(&account, key, book, recovery, allow_upload, progress);
        }
        if let Some(binding) = binding
            && binding.project_id == book.project_id
        {
            if progress.scope.is_some() {
                return Err(super::recovery::open_changed().into());
            }
            return self
                .enable_bound(&account, key, book, binding)
                .map_err(Into::into);
        }
        let started = Instant::now();
        let ready = self.job_ctx(&account, now);
        crate::sync::log_timing(format_args!(
            "enable context ready={} in {}ms",
            ready.is_ok(),
            started.elapsed().as_millis()
        ));
        ready?;
        let gov = &self.ctx.as_ref().ok_or_else(binding_not_saved)?.gov;
        let scope = progress.select(&self.govs, gov, &account, EnrollmentMode::Unbound)?;
        self.check_enabling(&book, &account, scope)?;
        let found = self.find_enrollment(&account, &book, scope, now, progress)?;
        if let Some(found) = found {
            return Ok(self.ask_join(key, book, account, found));
        }
        if !allow_upload {
            return Ok(SyncEnable::NeedsUpload);
        }
        if progress.claimed_vault.is_some() && progress.claim_relist_attempts < 2 {
            return self.pace_claimed_enrollment(progress, self.now());
        }
        self.reserve(now);
        let ctx = self.ctx.as_ref().ok_or_else(binding_not_saved)?;
        let door = ctx.door.for_vault();
        let gov = ctx.gov.clone();
        let govs = self.govs.clone();
        let token = ctx.token.clone();
        let device = ctx.owner.borrow().image().device.clone();
        let doors = Rc::clone(&self.doors);
        let rpid = {
            let access = BookAccess {
                door: &door,
                gov: &gov,
                govs: &govs,
                scope,
                account: &account,
                token: &token,
                now,
            };
            match self.acquire_vault_for_enable(
                doors.as_ref(),
                &access,
                &account,
                &book,
                scope,
                progress,
            )? {
                EnableVaultOut::Ready(rpid) => rpid,
                EnableVaultOut::Join(found) => return Ok(self.ask_join(key, book, account, found)),
                EnableVaultOut::Pace => return self.pace_claimed_enrollment(progress, self.now()),
            }
        };
        self.check_enabling(&book, &account, scope)?;
        let written = self.paths.vault(&account, &rpid).is_some_and(|path| {
            store::write_vault(
                self.fs.as_ref(),
                &path,
                fresh_state(device).to_json().as_bytes(),
            )
            .is_ok()
        });
        if !written {
            return Err(binding_not_saved().into());
        }
        gov.lock()
            .add_day_allowance(now, book_files(&book.shared.sync_root()));
        self.finish_minted_book(account, key, book, rpid)
    }

    fn acquire_vault_for_enable(
        &mut self,
        doors: &dyn Doors,
        access: &BookAccess<'_>,
        account: &str,
        book: &OpenBook,
        scope: DiscoveryScope,
        progress: &mut EnableProgress,
    ) -> Result<EnableVaultOut, JobFail> {
        if let Some(claimed_rpid) = progress.claimed_vault.clone() {
            match doors.adopt_claimed(access, book, &claimed_rpid, &mut || {
                self.check_enabling(book, account, scope)
            })? {
                AdoptOut::Adopted(reserved) => return Ok(EnableVaultOut::Ready(reserved.rpid)),
                AdoptOut::Found(found) => return Ok(EnableVaultOut::Join(found)),
                AdoptOut::Gone => {
                    if progress.claim_retried_after_gone {
                        return Err(super::doors::recovery_collision().into());
                    }
                    progress.claim_retried_after_gone = true;
                    progress.claimed_vault = None;
                    progress.claim_relist_attempts = 0;
                    progress.missed = false;
                    progress.scan = hosted::KProjectScan::default();
                }
            }
        }
        match doors.mint(access, book, &mut progress.mint, &mut || {
            self.check_enabling(book, account, scope)
        })? {
            MintOut::Created(rpid) => Ok(EnableVaultOut::Ready(rpid)),
            MintOut::ProjectClaimed(claimed_rpid) => {
                progress.claimed_vault = Some(claimed_rpid);
                progress.claim_relist_attempts = 0;
                progress.missed = false;
                progress.scan = hosted::KProjectScan::default();
                progress.mint = MintBook::default();
                if let Some(found) =
                    self.find_enrollment(account, book, scope, self.now(), progress)?
                {
                    return Ok(EnableVaultOut::Join(found));
                }
                Ok(EnableVaultOut::Pace)
            }
        }
    }

    fn ask_join(
        &mut self,
        key: &str,
        book: OpenBook,
        account: String,
        found: FoundBook,
    ) -> SyncEnable {
        let question = self.next_question();
        self.join = Some(Join {
            handle: format!("{:032x}", rand::random::<u128>()),
            question,
            key: key.to_owned(),
            book,
            account,
            rpid: found.rpid,
            title: found.title,
            excluded: None,
        });
        SyncEnable::Idle
    }

    pub(super) fn adopt_claimed_vault(
        &mut self,
        account: &str,
        book: &OpenBook,
        rpid: &str,
        scope: DiscoveryScope,
        now: Millis,
        mut check: impl FnMut(&mut Self) -> Result<(), IpcError>,
    ) -> Result<AdoptOut, JobFail> {
        self.reserve(now);
        let ctx = self.ctx.as_ref().ok_or_else(binding_not_saved)?;
        let door = ctx.door.for_vault();
        let gov = ctx.gov.clone();
        let govs = self.govs.clone();
        let token = ctx.token.clone();
        let doors = Rc::clone(&self.doors);
        let access = BookAccess {
            door: &door,
            gov: &gov,
            govs: &govs,
            scope,
            account,
            token: &token,
            now,
        };
        doors.adopt_claimed(&access, book, rpid, &mut || check(self))
    }

    pub(super) fn pace_claimed_enrollment(
        &self,
        progress: &mut EnableProgress,
        now: Millis,
    ) -> Result<SyncEnable, JobFail> {
        const DELAYS_MS: [u64; 2] = [150, 300];
        let attempt = usize::from(progress.claim_relist_attempts);
        let delay = DELAYS_MS.get(attempt).copied().unwrap_or(300);
        progress.claim_relist_attempts = progress.claim_relist_attempts.saturating_add(1);
        progress.missed = false;
        progress.scan = hosted::KProjectScan::default();
        Err(JobFail::Paced(Millis::from_u64(
            now.as_u64().saturating_add(delay),
        )))
    }

    fn finish_minted_book(
        &mut self,
        account: String,
        key: &str,
        book: OpenBook,
        rpid: String,
    ) -> Result<SyncEnable, JobFail> {
        self.bind_book(
            &account,
            key,
            None,
            StoreBinding {
                rpid: rpid.clone(),
                project_id: book.project_id.clone(),
                off: false,
                settled: true,
                fetched: false,
                history: None,
                history_closed: Default::default(),
                extra: Default::default(),
            },
        )
        .map_err(|_| binding_not_saved())?;
        self.clear_recovery(&account, key, &book.project_id);
        self.add_book(
            book.shared,
            Added {
                account,
                rpid,
                key: Some(key.to_owned()),
                saw_state: None,
            },
            false,
        );
        Ok(SyncEnable::Idle)
    }

    fn find_enrollment(
        &mut self,
        account: &str,
        book: &OpenBook,
        scope: DiscoveryScope,
        now: Millis,
        progress: &mut EnableProgress,
    ) -> Result<Option<FoundBook>, JobFail> {
        if progress.missed {
            return Ok(None);
        }
        let ctx = self.ctx.as_ref().ok_or_else(binding_not_saved)?;
        let access = BookAccess {
            door: &ctx.door,
            gov: &ctx.gov,
            govs: &self.govs,
            scope,
            account,
            token: &ctx.token,
            now,
        };
        let found = self
            .doors
            .discover(&access, &mut progress.scan, &book.project_id, None)?;
        self.check_enabling(book, account, scope)?;
        progress.missed = found.is_none();
        Ok(found)
    }

    fn check_enabling(
        &mut self,
        book: &OpenBook,
        account: &str,
        scope: DiscoveryScope,
    ) -> Result<(), IpcError> {
        self.read_lane();
        if self.shutting.is_some()
            || !self
                .enabling_book
                .as_ref()
                .is_some_and(|active| Arc::ptr_eq(active, &book.shared))
            || !book.shared.is_open()
            || book.shared.sync_book().0 != book.project_id
            || self.current_account().as_deref() != Some(account)
            || self.govs.discovery_scope(account) != Some(scope)
        {
            return Err(super::recovery::open_changed());
        }
        Ok(())
    }

    fn enable_bound(
        &mut self,
        account: &str,
        key: &str,
        book: OpenBook,
        binding: StoreBinding,
    ) -> Result<SyncEnable, IpcError> {
        if binding.off
            && store::set_off(self.fs.as_ref(), &self.paths, account, key, false, None).is_err()
        {
            return Err(binding_not_saved());
        }
        if self.reopen_pending.contains(key) || !book.shared.opened_bound() {
            return Ok(SyncEnable::Reopen);
        }
        self.add_book(
            book.shared,
            Added {
                account: account.to_owned(),
                rpid: binding.rpid,
                key: Some(key.to_owned()),
                saw_state: None,
            },
            false,
        );
        Ok(SyncEnable::Idle)
    }

    pub(super) fn join_existing(&mut self, question: u32, submission: u32) -> bool {
        let Some(join) = self.join.take() else {
            log("sync: an answer with no question standing was dropped");
            return true;
        };
        if !join.book.shared.is_open() {
            return true;
        }
        self.enable_request = None;
        if let Some(excluded) = join.excluded {
            let scope = self.govs.discovery_scope(&join.account);
            self.enable = SyncEnable::Working;
            self.jobs
                .push_back(Job::RecoveryJoin(Box::new(super::jobs::RecoveryJoinJob {
                    question,
                    submission,
                    key: join.key,
                    account: join.account,
                    rpid: join.rpid,
                    excluded,
                    book: join.book,
                    context: self.context_change,
                    vault_gone: false,
                    progress: super::recovery::RecoveryClaimProgress {
                        scope,
                        ..Default::default()
                    },
                })));
            return false;
        }
        if let Err(fail) =
            self.claim_vault(&join.account, &join.rpid, &join.key, &join.book.project_id)
        {
            self.enable = match fail {
                JobFail::Elsewhere => SyncEnable::Elsewhere,
                JobFail::Error(error) => SyncEnable::Failed { error },
                JobFail::Paced(_) => SyncEnable::Failed {
                    error: JobFail::pace_failure(),
                },
            };
            return true;
        }
        let bound = self.bind_book(
            &join.account,
            &join.key,
            None,
            StoreBinding {
                rpid: join.rpid.clone(),
                project_id: join.book.project_id.clone(),
                off: false,
                settled: false,
                fetched: false,
                history: None,
                history_closed: Default::default(),
                extra: Default::default(),
            },
        );
        if bound.is_ok() {
            self.clear_recovery(&join.account, &join.key, &join.book.project_id);
            self.reopen_pending.insert(join.key.clone());
        }
        self.enable = match bound {
            Ok(()) => SyncEnable::Reopen,
            Err(_) => SyncEnable::Failed {
                error: binding_not_saved(),
            },
        };
        true
    }

    pub(super) fn claim_vault(
        &mut self,
        account: &str,
        rpid: &str,
        key: &str,
        project_id: &str,
    ) -> Result<(), JobFail> {
        let fs = Arc::clone(&self.fs);
        let others = store::bindings_to(fs.as_ref(), &self.paths, rpid)
            .map_err(|_| JobFail::Error(bindings_unreadable()))?;
        self.check_claim(rpid, key, project_id, &others)?;
        let retired_at = self.wall_now();
        let mut accounts: Vec<&str> = vec![account];
        for (other_account, other, _) in &others {
            store::unbind(fs.as_ref(), &self.paths, other_account, other)
                .map_err(|_| JobFail::Error(binding_not_saved()))?;
            accounts.push(other_account);
        }
        accounts.sort_unstable();
        accounts.dedup();
        for owner in accounts {
            if store::retire_vault(fs.as_ref(), &self.paths, owner, rpid, retired_at)
                .map_err(|_| JobFail::Error(binding_not_saved()))?
            {
                log(
                    "sync: a vault's old state on this device was moved aside; its book syncs anew",
                );
            }
        }
        Ok(())
    }

    pub(super) fn check_claim(
        &self,
        rpid: &str,
        key: &str,
        project_id: &str,
        others: &[(String, String, StoreBinding)],
    ) -> Result<(), JobFail> {
        for (_, other, _) in others {
            if other == key {
                continue;
            }
            match folder_holds(Path::new(other), project_id) {
                Holds::Yes => return Err(JobFail::Elsewhere),
                Holds::No => {}
                Holds::Unknown => {
                    return Err(JobFail::Error(IpcError {
                        kind: ErrorKind::Io,
                        message: "Sync can't tell whether another folder holds this book".into(),
                    }));
                }
            }
        }
        if self.vaults.iter().any(|v| v.rpid == rpid) {
            return Err(claim_busy().into());
        }
        Ok(())
    }

    pub(super) fn fetch_book(
        &mut self,
        book: Option<(String, String)>,
        folder: &str,
    ) -> Result<(), JobFail> {
        let now = self.now();
        let root = PathBuf::from(folder);
        let Some((account, rpid)) = book else {
            return Err(JobFail::Error(IpcError {
                kind: ErrorKind::NotFound,
                message: "that book is not on this launch's list".into(),
            }));
        };
        fetch_folder_ok(self.fs.as_ref(), &root)?;
        self.job_ctx(&account, now)?;
        let Some(ctx) = self.ctx.as_ref() else {
            return Err(binding_not_saved().into());
        };
        let access = match self
            .doors
            .vault_keys(&ctx.door, &ctx.gov, &account, &rpid, &ctx.token, now)
        {
            VaultKeysOut::Ready(access) => access,
            VaultKeysOut::NoKeys => {
                return Err(JobFail::Error(IpcError {
                    kind: ErrorKind::Io,
                    message: "the book's keys could not be read from Sync".into(),
                }));
            }
            VaultKeysOut::NoProject => {
                self.note_net(now, Net::Ok);
                return Err(JobFail::Error(IpcError {
                    kind: ErrorKind::Io,
                    message: "the book's keys could not be read from Sync".into(),
                }));
            }
            VaultKeysOut::Flow(error) => {
                let net = Self::net_of_flow(&error);
                self.note_net(now, net);
                return Err(JobFail::Error(IpcError {
                    kind: ErrorKind::Io,
                    message: "the book's keys could not be read from Sync".into(),
                }));
            }
        };
        let Some(project_id) = access.remote_project_id.clone() else {
            return Err(not_a_book().into());
        };
        let key = access.keys.key_of(PROJECT_FILE, &IdentOf::Out);
        let mut remote = self
            .doors
            .remote(&ctx.door, &ctx.gov, &rpid, &ctx.token, now);
        let gov = ctx.gov.clone();
        self.reserve(now);
        let got = hand_get(
            remote.as_mut(),
            &gov,
            &self.clock,
            key.clone(),
            &mut self.rng,
        );
        self.phase.store(PHASE_IDLE, Ordering::SeqCst);
        let body = match got {
            Some(Ok(Reply::Object { body, .. })) => body,
            Some(Err(Fault::NotFound)) => return Err(not_a_book().into()),
            None => {
                return Err(JobFail::Error(IpcError {
                    kind: ErrorKind::Busy,
                    message: "Sync is pausing its requests; try again in a while".into(),
                }));
            }
            Some(_) => {
                return Err(JobFail::Error(IpcError {
                    kind: ErrorKind::Io,
                    message: "the book's project file did not download".into(),
                }));
            }
        };
        let content = match vault::open(&access.keys, &key, body.bytes()) {
            Ok(vault::Opened::File(file)) if file.meta.blob.is_none() => file.content,
            _ => return Err(not_a_book().into()),
        };
        let id = crate::core::project::format::project_from_yaml(&content)
            .ok()
            .map(|file| file.id);
        if id.as_deref() != Some(project_id.as_str()) {
            return Err(not_a_book().into());
        }
        let unwritten = || IpcError {
            kind: ErrorKind::Io,
            message: "the book's project file could not be written".into(),
        };
        let made_from = root
            .ancestors()
            .find(|dir| matches!(self.fs.stat(dir), Ok(Some(entry)) if entry.is_dir))
            .map(Path::to_path_buf);
        self.fs.create_dir_all(&root).map_err(|_| unwritten())?;
        let key = store::root_key(&root);
        if self
            .vaults
            .iter()
            .any(|v| v.driver.is_some() && store::root_key(&v.shared.sync_root()) == key)
        {
            return Err(claim_busy().into());
        }
        self.claim_vault(&account, &rpid, &key, &project_id)?;
        fetch_folder_ok(self.fs.as_ref(), &root)?;
        write_new(self.fs.as_ref(), &root.join(PROJECT_FILE), &content).map_err(|e| {
            if e.kind == ErrorKind::AlreadyExists {
                JobFail::Error(IpcError {
                    kind: ErrorKind::AlreadyExists,
                    message: "the folder is not empty: choose a new or empty one".into(),
                })
            } else {
                JobFail::Error(unwritten())
            }
        })?;
        flush_new_chain(self.fs.as_ref(), &root, made_from.as_deref())
            .map_err(|_| JobFail::Error(unwritten()))?;
        self.bind_book(
            &account,
            &key,
            None,
            StoreBinding {
                rpid,
                project_id: project_id.clone(),
                off: false,
                settled: false,
                fetched: true,
                history: None,
                history_closed: Default::default(),
                extra: Default::default(),
            },
        )
        .map_err(|_| JobFail::Error(binding_not_saved()))?;
        self.clear_recovery(&account, &key, &project_id);
        Ok(())
    }
}
