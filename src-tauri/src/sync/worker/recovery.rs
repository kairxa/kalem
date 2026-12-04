use kalem_sync_engine::engine::HistoryWait;

use super::books::{binding_not_saved, bindings_unreadable, book_files};
use super::doors::keys_missing;
use super::jobs::{EnableProgress, EnrollmentMode};
use super::store::{Recovery, RecoveryTarget};
use super::*;

enum LandRecoveryOut {
    Done,
    ProjectClaimed(String),
}

pub(super) struct WrongBook {
    pub shared: Arc<Shared>,
    pub rpid: String,
}

struct Attempt<'a> {
    account: &'a str,
    key: &'a str,
    book: &'a OpenBook,
    context: u64,
    scope: Option<DiscoveryScope>,
}

#[derive(Default)]
pub(super) struct RecoveryProgress {
    exclusion_checked: bool,
    reservation: Option<ReservedBook>,
    reserved: Option<ReservedBook>,
    proof: RecoveryProof,
    proof_target: Option<String>,
}

#[derive(Default)]
pub(super) struct RecoveryClaimProgress {
    pub(super) scope: Option<DiscoveryScope>,
    pub(super) ready_at: Option<Millis>,
    pub(super) claim_saved: bool,
    pub(super) recovery: RecoveryProgress,
}

pub(super) fn open_changed() -> IpcError {
    IpcError {
        kind: ErrorKind::NoProject,
        message: "Sync turns on for the open book only".into(),
    }
}

pub(super) fn claim_gone() -> IpcError {
    IpcError {
        kind: ErrorKind::NotFound,
        message: "the synced copy is no longer available".into(),
    }
}

fn fresh_binding_unavailable() -> IpcError {
    IpcError {
        kind: ErrorKind::Conflict,
        message: String::new(),
    }
}

fn same_link(a: Option<&StoreBinding>, b: Option<&StoreBinding>) -> bool {
    a.map(|b| (&b.rpid, &b.project_id)) == b.map(|b| (&b.rpid, &b.project_id))
}

fn recovery_link_matches(
    recovery: &Recovery,
    binding: Option<&StoreBinding>,
    project_id: &str,
) -> bool {
    same_link(binding, recovery.previous.as_ref())
        || recovery
            .target
            .as_ref()
            .is_some_and(|target| same_link(binding, Some(&target.binding(project_id))))
}

impl Worker {
    pub(super) fn clean_open_recovery(&self, shared: &Arc<Shared>, account: &str) {
        let key = store::root_key(&shared.sync_root());
        let (project_id, _) = shared.sync_book();
        if let Ok(binding) = store::binding_of(self.fs.as_ref(), &self.paths, account, &key)
            && let Ok(Some(recovery)) = store::read_recovery_for_write(
                self.fs.as_ref(),
                &self.paths,
                account,
                &key,
                &project_id,
            )
            && !binding.as_ref().is_some_and(|binding| {
                binding.rpid == recovery.excluded
                    || recovery
                        .target
                        .as_ref()
                        .is_some_and(|target| target.rpid() == binding.rpid)
            })
        {
            self.clear_recovery(account, &key, &project_id);
        }
    }

    pub(super) fn clear_recovery(&self, account: &str, key: &str, project_id: &str) {
        if store::finish_recovery(self.fs.as_ref(), &self.paths, account, key, project_id).is_err()
        {
            log("sync: a recovery plan could not be cleared");
        }
    }

    pub(super) fn recovery_for(
        &self,
        account: &str,
        key: &str,
        book: &OpenBook,
        binding: Option<&StoreBinding>,
        fresh_binding: bool,
    ) -> Result<Option<Recovery>, IpcError> {
        let status = binding.and_then(|binding| {
            self.vaults.iter().find_map(|vault| {
                (vault.account == account
                    && vault.rpid == binding.rpid
                    && vault.key.as_deref() == Some(key)
                    && vault.closing.is_none()
                    && Arc::ptr_eq(&vault.shared, &book.shared))
                .then(|| vault.driver.as_ref().map(Driver::status))
                .flatten()
            })
        });
        let repair_active = status.as_ref().is_some_and(|status| status.history_repair);
        if fresh_binding && repair_active {
            return Err(fresh_binding_unavailable());
        }
        if let Some(saved) = store::read_recovery_for_write(
            self.fs.as_ref(),
            &self.paths,
            account,
            key,
            &book.project_id,
        )
        .map_err(|_| bindings_unreadable())?
        {
            if recovery_link_matches(&saved, binding, &book.project_id) {
                if (fresh_binding && !saved.fresh_binding) || (saved.fresh_binding && repair_active)
                {
                    return Err(fresh_binding_unavailable());
                }
                return Ok(Some(saved));
            }
            self.clear_recovery(account, key, &book.project_id);
        }
        if fresh_binding {
            let previous = binding
                .filter(|b| b.project_id == book.project_id && !b.off)
                .filter(|_| {
                    status.as_ref().is_some_and(|status| {
                        status.history_wait == Some(HistoryWait::Damaged)
                            && status.write_stop.is_none()
                    })
                })
                .ok_or_else(fresh_binding_unavailable)?;
            return Ok(Some(Recovery {
                excluded: previous.rpid.clone(),
                previous: Some(previous.clone()),
                target: None,
                fresh_binding: true,
            }));
        }
        let live = self.vaults.iter().find(|v| {
            Arc::ptr_eq(&v.shared, &book.shared)
                && v.driver
                    .as_ref()
                    .is_some_and(|d| matches!(d.engine().state().pause, Some(Pause::DifferentBook)))
        });
        let wrong = self
            .wrong_book
            .as_ref()
            .filter(|w| Arc::ptr_eq(&w.shared, &book.shared));
        let excluded = binding
            .filter(|b| {
                b.project_id != book.project_id
                    || wrong.is_some_and(|w| w.rpid == b.rpid)
                    || live.is_some_and(|v| v.rpid == b.rpid)
            })
            .map(|b| &b.rpid);
        Ok(excluded.map(|rpid| Recovery {
            excluded: rpid.clone(),
            previous: binding.cloned(),
            target: None,
            fresh_binding: false,
        }))
    }

    pub(super) fn note_live_wrong_book(&mut self, index: usize) {
        let Some(vault) = self.vaults.get(index) else {
            return;
        };
        if vault.closing.is_some()
            || !vault
                .driver
                .as_ref()
                .is_some_and(|d| matches!(d.engine().state().pause, Some(Pause::DifferentBook)))
        {
            return;
        }
        let Some(key) = vault.key.clone() else { return };
        let account = vault.account.clone();
        let shared = Arc::clone(&vault.shared);
        if let Ok(Some(binding)) = store::binding_of(self.fs.as_ref(), &self.paths, &account, &key)
            && binding.rpid == vault.rpid
        {
            let marked = self
                .wrong_book
                .as_ref()
                .is_some_and(|w| Arc::ptr_eq(&w.shared, &shared));
            if binding.project_id == shared.sync_book().0 {
                if marked {
                    self.wrong_book = None;
                }
            } else if !marked {
                self.mark_wrong_book(&shared, &account, &key, &binding);
            }
        }
    }

    pub(super) fn mark_wrong_book(
        &mut self,
        shared: &Arc<Shared>,
        account: &str,
        key: &str,
        binding: &StoreBinding,
    ) {
        let (project_id, _) = shared.sync_book();
        self.wrong_book = Some(WrongBook {
            shared: Arc::clone(shared),
            rpid: binding.rpid.clone(),
        });
        let saved = store::read_recovery_for_write(
            self.fs.as_ref(),
            &self.paths,
            account,
            key,
            &project_id,
        );
        if matches!(&saved, Ok(Some(r)) if r.excluded == binding.rpid) {
            return;
        }
        if saved.is_err()
            || store::save_recovery(
                self.fs.as_ref(),
                &self.paths,
                account,
                key,
                &project_id,
                &Recovery {
                    excluded: binding.rpid.clone(),
                    previous: Some(binding.clone()),
                    target: None,
                    fresh_binding: false,
                },
            )
            .is_err()
        {
            log("sync: the wrong book's link could not be saved");
        }
    }

    pub(super) fn admit_recovered_open(
        &self,
        shared: &Arc<Shared>,
        account: &str,
        key: &str,
        rpid: &str,
        project_id: &str,
        saw_state: Option<bool>,
    ) -> bool {
        let saved =
            store::read_recovery_for_write(self.fs.as_ref(), &self.paths, account, key, project_id);
        match saved {
            Ok(None) => true,
            Ok(Some(r)) if r.excluded == rpid => false,
            Ok(Some(r)) if r.target.as_ref().is_some_and(|t| t.rpid() == rpid) => {
                let needs_state = matches!(r.target, Some(RecoveryTarget::Create { .. }));
                if saw_state != Some(needs_state)
                    || self
                        .wrong_book
                        .as_ref()
                        .is_some_and(|w| Arc::ptr_eq(&w.shared, shared))
                {
                    return false;
                }
                if store::finish_recovery(self.fs.as_ref(), &self.paths, account, key, project_id)
                    .is_err()
                {
                    log("sync: the open could not clear its recovery plan");
                    return false;
                }
                if needs_state && let Some(ctx) = &self.ctx {
                    ctx.gov
                        .lock()
                        .add_day_allowance(self.now(), book_files(&shared.sync_root()));
                }
                true
            }
            Ok(Some(_)) => {
                self.clear_recovery(account, key, project_id);
                true
            }
            Err(_) => false,
        }
    }

    fn check_recovery(
        &mut self,
        attempt: &Attempt<'_>,
        recovery: &Recovery,
    ) -> Result<Option<StoreBinding>, IpcError> {
        let Attempt {
            account,
            key,
            book,
            context,
            scope,
        } = *attempt;
        self.read_lane();
        if self.shutting.is_some()
            || self.context_change != context
            || scope.is_some_and(|scope| self.govs.discovery_scope(account) != Some(scope))
            || !self
                .enabling_book
                .as_ref()
                .is_some_and(|active| Arc::ptr_eq(active, &book.shared))
            || self.current_account().as_deref() != Some(account)
            || !book.shared.is_open()
            || store::root_key(&book.shared.sync_root()) != key
            || book.shared.sync_book().0 != book.project_id
            || super::super::bind::folder_project_id(Path::new(key)).as_ref()
                != Some(&book.project_id)
        {
            return Err(open_changed());
        }
        let current = store::binding_of(self.fs.as_ref(), &self.paths, account, key)
            .map_err(|_| bindings_unreadable())?;
        if !recovery_link_matches(recovery, current.as_ref(), &book.project_id) {
            return Err(binding_not_saved());
        }
        Ok(current)
    }

    fn exclusion_stands(
        &mut self,
        attempt: &Attempt<'_>,
        recovery: &Recovery,
    ) -> Result<bool, JobFail> {
        let current = self.check_recovery(attempt, recovery)?;
        if recovery.fresh_binding {
            return Ok(true);
        }
        let Some(binding) = current else {
            return Ok(true);
        };
        if binding.rpid != recovery.excluded || binding.project_id != attempt.book.project_id {
            return Ok(true);
        }
        let now = self.now();
        self.reserve(now);
        let ctx = self.ctx.as_ref().ok_or_else(binding_not_saved)?;
        let keys = self.doors.vault_keys(
            &ctx.door,
            &ctx.gov,
            attempt.account,
            &binding.rpid,
            &ctx.token,
            ctx.door.completion(now),
        );
        self.check_recovery(attempt, recovery)?;
        match keys {
            VaultKeysOut::Ready(access) => Ok(access
                .remote_project_id
                .is_some_and(|id| id != attempt.book.project_id)),
            VaultKeysOut::NoKeys => Err(keys_missing().into()),
            VaultKeysOut::NoProject => Err(claim_gone().into()),
            VaultKeysOut::Flow(error) => Err(error.into()),
        }
    }

    fn save_recovery(&self, attempt: &Attempt<'_>, recovery: &Recovery) -> Result<(), IpcError> {
        store::save_recovery(
            self.fs.as_ref(),
            &self.paths,
            attempt.account,
            attempt.key,
            &attempt.book.project_id,
            recovery,
        )
        .map_err(|_| binding_not_saved())
    }

    pub(super) fn enable_recovery(
        &mut self,
        account: &str,
        key: &str,
        book: OpenBook,
        mut recovery: Recovery,
        allow_upload: bool,
        progress: &mut EnableProgress,
    ) -> Result<SyncEnable, JobFail> {
        let mut attempt = Attempt {
            account,
            key,
            book: &book,
            context: self.context_change,
            scope: progress.scope,
        };
        let current = self.check_recovery(&attempt, &recovery)?;
        if let Some(target) = recovery.target.as_ref()
            && current.as_ref().is_some_and(|b| b.rpid == target.rpid())
        {
            if target.rpid() == recovery.excluded {
                return Err(binding_not_saved().into());
            }
            if current.is_some_and(|b| b.off) {
                store::set_off(self.fs.as_ref(), &self.paths, account, key, false, None)
                    .map_err(|_| binding_not_saved())?;
            }
            self.recovery_reopen(&attempt);
            return Ok(SyncEnable::Reopen);
        }
        if recovery.fresh_binding {
            if self.vaults.iter().any(|v| {
                v.account == account
                    && v.rpid == recovery.excluded
                    && Arc::ptr_eq(&v.shared, &book.shared)
            }) {
                self.save_recovery(&attempt, &recovery)?;
            }
            for index in (0..self.vaults.len()).rev() {
                let v = &self.vaults[index];
                if v.account == account && v.rpid == recovery.excluded {
                    self.release_hold(index);
                    self.close_vault(index);
                }
            }
        }
        let now = self.now();
        self.job_ctx(account, now)?;
        let gov = &self.ctx.as_ref().ok_or_else(binding_not_saved)?.gov;
        let scope = progress.select(
            &self.govs,
            gov,
            account,
            EnrollmentMode::Recovery(recovery.excluded.clone()),
        )?;
        attempt.scope = Some(scope);
        if !progress.recovery.exclusion_checked {
            if !self.exclusion_stands(&attempt, &recovery)? {
                return self
                    .enable_restored_binding(&attempt, current)
                    .map_err(Into::into);
            }
            progress.recovery.exclusion_checked = true;
        }

        if !recovery.fresh_binding {
            self.wrong_book = Some(WrongBook {
                shared: Arc::clone(&book.shared),
                rpid: recovery.excluded.clone(),
            });
        }
        if matches!(recovery.target, Some(RecoveryTarget::Claim { .. })) {
            match self.land_recovery(&attempt, &recovery, &mut progress.recovery) {
                Ok(LandRecoveryOut::Done) => return Ok(SyncEnable::Reopen),
                Ok(LandRecoveryOut::ProjectClaimed(_)) => {
                    return Err(super::doors::recovery_collision().into());
                }
                Err(JobFail::Elsewhere) => return Ok(SyncEnable::Elsewhere),
                Err(JobFail::Error(error)) if error.kind == ErrorKind::NotFound => {
                    recovery.target = None;
                }
                Err(error) => return Err(error),
            }
        }
        if recovery.target.is_none()
            && let Some(early) = self.prepare_recovery_create_target(
                &attempt,
                &mut recovery,
                current,
                allow_upload,
                progress,
            )?
        {
            return Ok(early);
        }

        match self.land_recovery(&attempt, &recovery, &mut progress.recovery) {
            Ok(LandRecoveryOut::Done) => Ok(SyncEnable::Reopen),
            Ok(LandRecoveryOut::ProjectClaimed(claimed_rpid)) => {
                self.handle_recovery_claim_conflict(&attempt, &mut recovery, claimed_rpid, progress)
            }
            Err(JobFail::Elsewhere) => Ok(SyncEnable::Elsewhere),
            Err(error) => Err(error),
        }
    }

    fn prepare_recovery_create_target(
        &mut self,
        attempt: &Attempt<'_>,
        recovery: &mut Recovery,
        current: Option<StoreBinding>,
        allow_upload: bool,
        progress: &mut EnableProgress,
    ) -> Result<Option<SyncEnable>, JobFail> {
        let now = self.now();
        let scope = attempt.scope.ok_or_else(open_changed)?;
        if let Some(found) = self.find_recovery(attempt, recovery, progress, now)? {
            return self.ask_recovery_join(attempt, recovery, found).map(Some);
        }
        if !allow_upload {
            return Ok(Some(SyncEnable::NeedsUpload));
        }
        let mut adopted_now = false;
        let mut reserved = None;
        if let Some(rpid) = progress.claimed_vault.clone() {
            if progress.claim_relist_attempts < 2 {
                self.pace_claimed_enrollment(progress, self.now())?;
                unreachable!("pace_claimed_enrollment always yields Paced");
            }
            if rpid == recovery.excluded {
                return Err(super::doors::recovery_collision().into());
            }
            if !self.exclusion_stands(attempt, recovery)? {
                return self
                    .enable_restored_binding(attempt, current)
                    .map(Some)
                    .map_err(Into::into);
            }
            let adopted = self.adopt_claimed_vault(
                attempt.account,
                attempt.book,
                &rpid,
                scope,
                now,
                |worker| worker.check_recovery(attempt, recovery).map(|_| ()),
            )?;
            match adopted {
                AdoptOut::Adopted(res) => {
                    progress.claimed_vault = None;
                    progress.claim_relist_attempts = 0;
                    adopted_now = true;
                    reserved = Some(res);
                }
                AdoptOut::Found(found) => {
                    progress.claimed_vault = None;
                    progress.claim_relist_attempts = 0;
                    return self.ask_recovery_join(attempt, recovery, found).map(Some);
                }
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
        let ReservedBook { rpid, seal } = match reserved {
            Some(res) => res,
            None => {
                if progress.recovery.reserved.is_none() {
                    let ctx = self.ctx.as_ref().ok_or_else(binding_not_saved)?;
                    let access = BookAccess {
                        door: &ctx.door,
                        gov: &ctx.gov,
                        govs: &self.govs,
                        scope,
                        account: attempt.account,
                        token: &ctx.token,
                        now,
                    };
                    progress.recovery.reserved = Some(self.doors.reserve_book(
                        &access,
                        attempt.book,
                        &mut progress.recovery.reservation,
                    )?);
                }
                if !self.exclusion_stands(attempt, recovery)? {
                    return self
                        .enable_restored_binding(attempt, current)
                        .map(Some)
                        .map_err(Into::into);
                }
                progress
                    .recovery
                    .reserved
                    .take()
                    .expect("reserved before proof")
            }
        };
        if rpid == recovery.excluded {
            return Err(binding_not_saved().into());
        }
        if adopted_now {
            progress.recovery.proof_target = Some(rpid.clone());
            progress.recovery.proof = RecoveryProof::Done;
        }
        recovery.target = Some(RecoveryTarget::Create { rpid, seal });
        self.save_recovery(attempt, recovery)?;
        Ok(None)
    }

    fn ask_recovery_join(
        &mut self,
        attempt: &Attempt<'_>,
        recovery: &Recovery,
        found: FoundBook,
    ) -> Result<SyncEnable, JobFail> {
        if found.rpid == recovery.excluded {
            return Err(binding_not_saved().into());
        }
        self.save_recovery(attempt, recovery)?;
        let question = self.next_question();
        self.join = Some(Join {
            handle: format!("{:032x}", rand::random::<u128>()),
            question,
            key: attempt.key.to_owned(),
            account: attempt.account.to_owned(),
            rpid: found.rpid,
            title: found.title,
            excluded: Some(recovery.excluded.clone()),
            book: attempt.book.clone(),
        });
        Ok(SyncEnable::Idle)
    }

    fn handle_recovery_claim_conflict(
        &mut self,
        attempt: &Attempt<'_>,
        recovery: &mut Recovery,
        claimed_rpid: String,
        progress: &mut EnableProgress,
    ) -> Result<SyncEnable, JobFail> {
        if recovery.fresh_binding || claimed_rpid == recovery.excluded {
            return Err(super::doors::recovery_collision().into());
        }
        self.forget_claim(attempt, recovery)?;
        recovery.target = None;
        progress.missed = false;
        progress.scan = hosted::KProjectScan::default();
        progress.recovery.proof_target = None;
        progress.recovery.proof = RecoveryProof::Inventory;
        if let Some(found) = self.find_recovery(attempt, recovery, progress, self.now())? {
            return self.ask_recovery_join(attempt, recovery, found);
        }
        progress.claimed_vault = Some(claimed_rpid);
        progress.claim_relist_attempts = 0;
        self.pace_claimed_enrollment(progress, self.now())
    }

    fn find_recovery(
        &mut self,
        attempt: &Attempt<'_>,
        recovery: &Recovery,
        progress: &mut EnableProgress,
        now: Millis,
    ) -> Result<Option<FoundBook>, JobFail> {
        if progress.missed {
            return Ok(None);
        }
        let ctx = self.ctx.as_ref().ok_or_else(binding_not_saved)?;
        let access = BookAccess {
            door: &ctx.door,
            gov: &ctx.gov,
            govs: &self.govs,
            scope: attempt.scope.ok_or_else(open_changed)?,
            account: attempt.account,
            token: &ctx.token,
            now,
        };
        let found = self.doors.discover(
            &access,
            &mut progress.scan,
            &attempt.book.project_id,
            Some(&recovery.excluded),
        )?;
        self.check_recovery(attempt, recovery)?;
        progress.missed = found.is_none();
        Ok(found)
    }

    fn enable_restored_binding(
        &mut self,
        attempt: &Attempt<'_>,
        binding: Option<StoreBinding>,
    ) -> Result<SyncEnable, IpcError> {
        let Attempt {
            account, key, book, ..
        } = *attempt;
        if binding.ok_or_else(binding_not_saved)?.off {
            store::set_off(self.fs.as_ref(), &self.paths, account, key, false, None)
                .map_err(|_| binding_not_saved())?;
        }
        if self
            .wrong_book
            .as_ref()
            .is_some_and(|mark| Arc::ptr_eq(&mark.shared, &book.shared))
        {
            self.wrong_book = None;
        }
        self.clear_recovery(account, key, &book.project_id);
        self.recovery_reopen(attempt);
        Ok(SyncEnable::Reopen)
    }

    pub(super) fn claim_recovery(
        &mut self,
        join: &mut super::jobs::RecoveryJoinJob,
    ) -> Result<(), JobFail> {
        let account = join.account.as_str();
        let key = join.key.as_str();
        let book = &join.book;
        let excluded = join.excluded.as_str();
        let rpid = join.rpid.as_str();
        let progress = &mut join.progress;
        let mut attempt = Attempt {
            account,
            key,
            book,
            context: join.context,
            scope: progress.scope,
        };
        let mut recovery = store::read_recovery_for_write(
            self.fs.as_ref(),
            &self.paths,
            account,
            key,
            &book.project_id,
        )
        .map_err(|_| bindings_unreadable())?
        .ok_or_else(binding_not_saved)?;
        if recovery.excluded != excluded || rpid == excluded {
            return Err(binding_not_saved().into());
        }
        self.job_ctx(account, self.now())?;
        let gov = &self.ctx.as_ref().ok_or_else(binding_not_saved)?.gov;
        let scope = self
            .govs
            .discovery_scope_for(account, gov)
            .ok_or_else(open_changed)?;
        if progress.scope.is_some_and(|held| held != scope) {
            return Err(open_changed().into());
        }
        progress.scope = Some(scope);
        attempt.scope = Some(scope);
        if !progress.claim_saved {
            if recovery.target.is_some() {
                return Err(binding_not_saved().into());
            }
            if !progress.recovery.exclusion_checked {
                if !self.exclusion_stands(&attempt, &recovery)? {
                    return Err(open_changed().into());
                }
                progress.recovery.exclusion_checked = true;
            }
            let stale = store::bindings_to(self.fs.as_ref(), &self.paths, rpid)
                .map_err(|_| bindings_unreadable())?;
            self.check_claim(rpid, key, &book.project_id, &stale)?;
            let mut accounts = std::collections::BTreeSet::from([account]);
            accounts.extend(stale.iter().map(|(a, _, _)| a.as_str()));
            let mut moves = Vec::new();
            for owner in accounts {
                let path = self
                    .paths
                    .vault(owner, rpid)
                    .ok_or_else(binding_not_saved)?;
                let exists = self
                    .fs
                    .stat(&path)
                    .map_err(|_| binding_not_saved())?
                    .is_some();
                moves.push((owner.to_owned(), exists));
            }
            let retired = rand::random();
            recovery.target = Some(RecoveryTarget::Claim {
                rpid: rpid.to_owned(),
                stale,
                moves,
                retired,
            });
            self.save_recovery(&attempt, &recovery)?;
            progress.claim_saved = true;
        } else if !matches!(
            &recovery.target,
            Some(RecoveryTarget::Claim { rpid: saved, .. }) if saved == rpid
        ) {
            return Err(binding_not_saved().into());
        }
        self.land_recovery(&attempt, &recovery, &mut progress.recovery)
            .map(|_| ())
    }

    fn forget_claim(&self, attempt: &Attempt<'_>, recovery: &Recovery) -> Result<(), IpcError> {
        self.save_recovery(
            attempt,
            &Recovery {
                excluded: recovery.excluded.clone(),
                previous: recovery.previous.clone(),
                target: None,
                fresh_binding: recovery.fresh_binding,
            },
        )
    }

    fn land_recovery(
        &mut self,
        attempt: &Attempt<'_>,
        recovery: &Recovery,
        progress: &mut RecoveryProgress,
    ) -> Result<LandRecoveryOut, JobFail> {
        let Attempt {
            account, key, book, ..
        } = *attempt;
        let target = recovery.target.as_ref().ok_or_else(binding_not_saved)?;
        let rpid = target.rpid();
        if rpid == recovery.excluded {
            return Err(binding_not_saved().into());
        }
        self.check_recovery(attempt, recovery)?;
        let now = self.now();
        self.reserve(now);
        let ctx = self.ctx.as_ref().ok_or_else(binding_not_saved)?;
        match target {
            RecoveryTarget::Create { seal, .. } => {
                let door = ctx.door.for_vault();
                let gov = ctx.gov.clone();
                let token = ctx.token.clone();
                let device = ctx.owner.borrow().image().device.clone();
                let doors = Rc::clone(&self.doors);
                let govs = self.govs.clone();
                let scope = attempt.scope.ok_or_else(open_changed)?;
                let access = BookAccess {
                    door: &door,
                    gov: &gov,
                    govs: &govs,
                    scope,
                    account,
                    token: &token,
                    now,
                };
                if progress.proof_target.as_deref() != Some(rpid) {
                    progress.proof_target = Some(rpid.to_owned());
                    progress.proof = RecoveryProof::Inventory;
                }
                match doors.resume_book(
                    &access,
                    ResumeTarget {
                        rpid,
                        seal,
                        project_id: &book.project_id,
                        claim: !recovery.fresh_binding,
                    },
                    &mut progress.proof,
                    &mut || self.check_recovery(attempt, recovery).map(|_| ()),
                )? {
                    ResumeOut::Done => {}
                    ResumeOut::ProjectClaimed(vault) => {
                        return Ok(LandRecoveryOut::ProjectClaimed(vault));
                    }
                }
                let others = store::bindings_to(self.fs.as_ref(), &self.paths, rpid)
                    .map_err(|_| bindings_unreadable())?;
                self.check_claim(rpid, key, &book.project_id, &others)?;
                if !others.is_empty() {
                    return Err(binding_not_saved().into());
                }
                let path = self
                    .paths
                    .vault(account, rpid)
                    .ok_or_else(binding_not_saved)?;
                match store::read_vault(self.fs.as_ref(), &path).map_err(|_| binding_not_saved())? {
                    None => store::write_vault(
                        self.fs.as_ref(),
                        &path,
                        fresh_state(device).to_json().as_bytes(),
                    )
                    .map_err(|_| binding_not_saved())?,
                    Some(state) if state == fresh_state(state.device.clone()) => {}
                    Some(_) => return Err(binding_not_saved().into()),
                }
            }
            RecoveryTarget::Claim {
                stale,
                moves,
                retired,
                ..
            } => {
                let keys = self
                    .doors
                    .vault_keys(&ctx.door, &ctx.gov, account, rpid, &ctx.token, now);
                self.check_recovery(attempt, recovery)?;
                match keys {
                    VaultKeysOut::Ready(access)
                        if access.remote_project_id.as_ref() == Some(&book.project_id) => {}
                    VaultKeysOut::NoProject
                    | VaultKeysOut::Flow(FlowError::Failed { status: Some(404) }) => {
                        self.forget_claim(attempt, recovery)?;
                        return Err(claim_gone().into());
                    }
                    VaultKeysOut::NoKeys => return Err(keys_missing().into()),
                    VaultKeysOut::Flow(error) => return Err(error.into()),
                    VaultKeysOut::Ready(_) => return Err(binding_not_saved().into()),
                }
                let others = store::bindings_to(self.fs.as_ref(), &self.paths, rpid)
                    .map_err(|_| bindings_unreadable())?;
                let claim = self
                    .check_claim(rpid, key, &book.project_id, &others)
                    .and_then(|()| self.check_claim(rpid, key, &book.project_id, stale));
                if matches!(claim, Err(JobFail::Elsewhere)) {
                    self.forget_claim(attempt, recovery)?;
                }
                claim?;
                if others.iter().any(|binding| !stale.contains(binding)) {
                    return Err(binding_not_saved().into());
                }
                for (owner, other, old) in stale {
                    self.check_recovery(attempt, recovery)?;
                    match store::binding_of(self.fs.as_ref(), &self.paths, owner, other)
                        .map_err(|_| bindings_unreadable())?
                    {
                        None => {}
                        Some(binding) if binding == *old => {
                            store::unbind(self.fs.as_ref(), &self.paths, owner, other)
                                .map_err(|_| binding_not_saved())?;
                        }
                        Some(_) => return Err(binding_not_saved().into()),
                    }
                }
                for (owner, existed) in moves {
                    self.check_recovery(attempt, recovery)?;
                    store::recovery_move(
                        self.fs.as_ref(),
                        &self.paths,
                        owner,
                        rpid,
                        *retired,
                        *existed,
                    )
                    .map_err(|_| binding_not_saved())?;
                }
            }
        }
        self.check_recovery(attempt, recovery)?;
        let binding = target.binding(&book.project_id);
        let excluded = recovery.fresh_binding.then_some(recovery.excluded.as_str());
        self.bind_book(account, key, excluded, binding)
            .map_err(|_| binding_not_saved())?;
        self.check_recovery(attempt, recovery)?;
        self.recovery_reopen(attempt);
        Ok(LandRecoveryOut::Done)
    }

    fn recovery_reopen(&mut self, attempt: &Attempt<'_>) {
        let now = self.now();
        let deadline = Instant::now() + self.tuning.close;
        for i in (0..self.vaults.len()).rev() {
            let v = &self.vaults[i];
            if Arc::ptr_eq(&v.shared, &attempt.book.shared) && v.closing.is_none() {
                self.release_hold(i);
                self.begin_close(i, now, deadline, None);
            }
        }
        self.reopen_pending.insert(attempt.key.to_owned());
    }
}
