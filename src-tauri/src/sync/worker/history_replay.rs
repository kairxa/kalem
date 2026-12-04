use super::history_publish::{Publication, PublishTurn, supply_history_blob};
use super::*;
use crate::core::git::checkpoint::CheckpointContext;
use crate::core::git::checkpoint_key::{CheckpointBinding, CheckpointKey};
use crate::sync::history_capture::{
    replay::{Anchor, Queued, Replay},
    walk::Walk,
};
use git2::Oid;
use kalem_sync_engine::engine::Engine;
use kalem_sync_engine::engine::history_write::HistoryPublishHold;

const PROBE_MS: u64 = 60_000;

#[cfg(test)]
static SUPPLY_ATTEMPTS: std::sync::Mutex<BTreeMap<std::path::PathBuf, usize>> =
    std::sync::Mutex::new(BTreeMap::new());

#[cfg(test)]
static SUPPLY_RESTAGES: std::sync::Mutex<BTreeMap<std::path::PathBuf, usize>> =
    std::sync::Mutex::new(BTreeMap::new());

#[cfg(test)]
pub(crate) fn supply_restages(git_dir: &std::path::Path) -> usize {
    SUPPLY_RESTAGES
        .lock()
        .unwrap()
        .get(git_dir)
        .copied()
        .unwrap_or(0)
}

#[cfg(test)]
pub(crate) fn supply_attempts(git_dir: &std::path::Path) -> usize {
    SUPPLY_ATTEMPTS
        .lock()
        .unwrap()
        .get(git_dir)
        .copied()
        .unwrap_or(0)
}

pub(super) struct RestartHistoryJob {
    pub(super) shared: Arc<Shared>,
    pub(super) account: String,
    pub(super) rpid: String,
    pub(super) binding_nonce: String,
    pub(super) done: Sender<Result<(), IpcError>>,
}

#[derive(Clone, Copy)]
enum PublishStep {
    Confirm(Queued),
    Acknowledge(Queued),
    Supply,
    Restart(Queued),
    Stage(Queued),
}

pub(super) struct HistoryReplay {
    binding: CheckpointBinding,
    key_id: blake3::Hash,
    start: Option<Oid>,
    context: Option<Rc<CheckpointContext>>,
    walk: Walk,
    replay: Replay,
    publication: Option<Publication>,
    restart_request: Option<(Oid, Option<u64>)>,
    reported_conflict: bool,
    publish_ready: bool,
    failed_supply: Option<(Key, Millis)>,
    dirty: bool,
    after_save: Millis,
    next_at: Millis,
    #[cfg(test)]
    git_dir: std::path::PathBuf,
}

impl HistoryReplay {
    pub(super) fn report_into(&self, status: &mut crate::core::sync_model::SyncHistoryPublication) {
        status.pending_uploads = status.pending_uploads.max(self.replay.queue.len() as u32);
        status.parked_oid = self.replay.parked.map(|parked| parked.oid.0.to_string());
        status.gap = self.replay.has_gap();
        status.unprovable_signing_key = self.context.is_none();
    }

    pub(super) fn restart_pending(&self) -> bool {
        self.restart_request.is_some()
    }

    fn active_restart(&self, engine: &Engine) -> Option<Queued> {
        let (oid, staged_count) = self.restart_request?;
        if !engine.history_is_damaged()
            || staged_count.is_some_and(|count| engine.history_confirmed_count() > count)
        {
            return None;
        }
        Some(Queued {
            oid: Anchor(oid),
            gap: None,
        })
    }

    fn retire_restart_if_done(&mut self, engine: &Engine) {
        if let Some((_, staged_count)) = self.restart_request
            && (!engine.history_is_damaged()
                || staged_count.is_some_and(|count| engine.history_confirmed_count() > count))
        {
            self.restart_request = None;
        }
    }

    fn wait(&mut self, now: Millis) {
        let probe = Millis::from_u64(now.as_u64().saturating_add(PROBE_MS));
        self.next_at = self
            .failed_supply
            .as_ref()
            .map(|(_, failed)| Millis::from_u64(failed.as_u64().saturating_add(PROBE_MS)))
            .filter(|lifts| *lifts > now)
            .map_or(probe, |lifts| lifts.min(probe));
    }

    pub(super) fn wake(&mut self, now: Millis) {
        self.next_at = now;
        self.after_save = now;
        self.failed_supply = None;
    }

    fn supply_failed_recently(&self, now: Millis, key: &Key) -> bool {
        self.failed_supply.as_ref().is_some_and(|(failed, at)| {
            failed == key && now.as_u64() < at.as_u64().saturating_add(PROBE_MS)
        })
    }

    pub(super) fn wait_time(&self, now: Millis) -> Duration {
        turn_wait(self.next_at, now)
    }

    fn due(&self, now: Millis) -> bool {
        turn_due(self.next_at, now)
    }

    fn next_publish(&self, now: Millis, engine: &Engine) -> Option<PublishStep> {
        if self.dirty {
            return None;
        }
        let front = self.replay.queue.first().copied();
        if let Some(front) = front {
            let oid = front.oid.0.to_string();
            if engine.history_confirmed_oid(self.binding.interval) == Some(oid.as_str()) {
                return Some(PublishStep::Confirm(front));
            }
            if engine.history_tip_matches_oid(now, self.binding.interval, &oid) {
                return Some(PublishStep::Acknowledge(front));
            }
        }
        self.context.as_ref()?;
        if engine.history_pending_oid().is_some() {
            let dependency = engine.history_blob_needed(now)?;
            let failed = self.supply_failed_recently(now, dependency.key);
            return (!failed).then_some(PublishStep::Supply);
        }
        if !engine.can_stage_history(now) {
            return None;
        }
        Self::select_stage_step(
            front,
            self.active_restart(engine),
            engine
                .history_repair_oid(self.binding.interval)
                .and_then(|oid| Oid::from_str(oid).ok()),
        )
    }

    fn select_stage_step(
        front: Option<Queued>,
        restart: Option<Queued>,
        repair_oid: Option<Oid>,
    ) -> Option<PublishStep> {
        if let Some(front) = front {
            return Some(if restart.is_some_and(|req| req.oid == front.oid) {
                PublishStep::Restart(front)
            } else {
                PublishStep::Stage(front)
            });
        }
        if let Some(restart) = restart {
            return Some(PublishStep::Restart(restart));
        }
        repair_oid.map(|oid| {
            PublishStep::Stage(Queued {
                oid: Anchor(oid),
                gap: None,
            })
        })
    }

    fn note_publish_ready(&mut self, now: Millis, step: Option<PublishStep>) {
        let ready = step.is_some();
        if ready && !self.publish_ready {
            self.next_at = self.next_at.min(now);
        }
        self.publish_ready = ready;
    }

    fn publish(
        &mut self,
        now: Millis,
        driver: &mut Driver<Persist>,
        step: PublishStep,
        view: Option<&AccountView>,
    ) -> bool {
        let engine = driver.engine_mut();
        let (front, restart) = match step {
            PublishStep::Confirm(front) => {
                self.dirty = self.replay.confirm_first(front.oid.0);
                self.after_save = now;
                return self.dirty;
            }
            PublishStep::Acknowledge(front) => {
                return engine.confirm_landed_history_oid(
                    now,
                    self.binding.interval,
                    &front.oid.0.to_string(),
                );
            }
            PublishStep::Supply => return self.supply(now, engine),
            PublishStep::Restart(front) => (front, true),
            PublishStep::Stage(front) => (front, false),
        };
        let (Some(context), Some(view)) = (&self.context, view) else {
            return false;
        };
        if self
            .publication
            .as_ref()
            .is_none_or(|work| !work.matches(front, restart))
        {
            self.publication = self
                .walk
                .publication_reader(context)
                .and_then(|reader| Publication::open(&reader, front, view.limits.file_max, restart))
                .ok();
        }
        let Some(work) = &mut self.publication else {
            return false;
        };
        let turn = work.turn(now, engine, view.limits.days.is_some());
        if !matches!(turn, PublishTurn::More) {
            self.publication = None;
        }
        if restart {
            match turn {
                PublishTurn::Staged => {
                    if let Some((_, staged_count)) = &mut self.restart_request {
                        *staged_count = Some(engine.history_confirmed_count());
                    }
                }
                PublishTurn::Hold if !engine.can_restart_history() => {
                    self.restart_request = None;
                }
                _ => {}
            }
        }
        !matches!(turn, PublishTurn::Hold)
    }

    fn report_conflict(&mut self, now: Millis, engine: &Engine) {
        if engine.history_publish_hold(now) == Some(HistoryPublishHold::Conflict)
            && !self.reported_conflict
        {
            self.reported_conflict = true;
            log("sync: History publication is held with a pending local version");
        }
    }

    fn supply(&mut self, now: Millis, engine: &mut Engine) -> bool {
        let Some(context) = &self.context else {
            return false;
        };
        let Some(key) = engine.history_blob_needed(now).map(|dep| dep.key.clone()) else {
            return false;
        };
        let pending = engine.history_pending_oid().map(str::to_owned);
        #[cfg(test)]
        {
            *SUPPLY_ATTEMPTS
                .lock()
                .unwrap()
                .entry(self.git_dir.clone())
                .or_insert(0) += 1;
        }
        let supplied = self
            .walk
            .publication_reader(context)
            .is_ok_and(|reader| supply_history_blob(&reader, now, engine));
        let restaged = engine.history_pending_oid() != pending.as_deref();
        if !supplied && !restaged {
            self.failed_supply = Some((key, now));
        }
        let progress = supplied || restaged;
        #[cfg(test)]
        if !supplied && restaged && progress {
            *SUPPLY_RESTAGES
                .lock()
                .unwrap()
                .entry(self.git_dir.clone())
                .or_insert(0) += 1;
        }
        progress
    }

    fn turn(
        &mut self,
        now: Millis,
        fs: &dyn ProjectFs,
        paths: &SyncPaths,
        doors: &dyn Doors,
        key: &str,
    ) -> bool {
        if self.dirty {
            match store::save_history_replay(fs, paths, key, &self.binding, &self.replay) {
                Ok(true) => {
                    self.dirty = false;
                    self.next_at = self.after_save;
                }
                Ok(false) => return false,
                Err(_) => self.wait(now),
            }
            return true;
        }
        if self.context.is_none() {
            self.context = doors
                .checkpoint_key(&self.binding, Some(self.key_id))
                .map(|key| replay_context(&self.binding, key, self.start));
        }
        let Some(context) = &self.context else {
            self.wait(now);
            return true;
        };
        let before = self.replay.clone();
        if !self.walk.turn(context, &mut self.replay) {
            self.wait(now);
        }
        self.dirty = self.replay != before;
        if self.dirty {
            self.after_save = self.next_at;
            self.next_at = now;
        }
        true
    }
}

fn runnable_publish(
    work: &HistoryReplay,
    closing: bool,
    driver: Option<&Driver<Persist>>,
    view: Option<&AccountView>,
    now: Millis,
) -> Option<PublishStep> {
    let driver = driver.filter(|_| !closing)?;
    let step = work.next_publish(now, driver.engine())?;
    let runnable = match step {
        PublishStep::Confirm(_) | PublishStep::Acknowledge(_) => true,
        PublishStep::Supply => !driver.live_work_due(now),
        PublishStep::Stage(_) | PublishStep::Restart(_) => {
            view.is_some() && !driver.live_work_due(now)
        }
    };
    runnable.then_some(step)
}

fn turn_due(next_at: Millis, now: Millis) -> bool {
    next_at <= now
}

fn turn_wait(next_at: Millis, now: Millis) -> Duration {
    Duration::from_millis(next_at.as_u64().saturating_sub(now.as_u64()))
}

fn replay_context(
    binding: &CheckpointBinding,
    key: CheckpointKey,
    start: Option<Oid>,
) -> Rc<CheckpointContext> {
    Rc::new(CheckpointContext::at(binding.clone(), Some(key), start))
}

impl Worker {
    pub(super) fn start_history_replay(
        &mut self,
        shared: &Arc<Shared>,
        binding: CheckpointBinding,
        interval: &store::HistoryConsent,
        key: Option<CheckpointKey>,
    ) {
        let Some(git_dir) = shared.checkpoint_git_dir() else {
            return;
        };
        let Ok(key_id) = blake3::Hash::from_hex(&interval.key_id) else {
            return;
        };
        let Ok(start) = interval.start.as_deref().map(Oid::from_str).transpose() else {
            return;
        };
        let work = HistoryReplay {
            #[cfg(test)]
            git_dir: git_dir.clone(),
            context: key.map(|key| replay_context(&binding, key, start)),
            binding,
            key_id,
            start,
            walk: Walk::new(shared.sync_root(), git_dir, start),
            replay: interval.replay.clone(),
            publication: None,
            restart_request: None,
            reported_conflict: false,
            publish_ready: false,
            failed_supply: None,
            dirty: false,
            after_save: self.now(),
            next_at: self.now(),
        };
        if let Some(vault) = self.vault_of_mut(shared) {
            vault.history_replay = Some(work);
        }
    }

    pub(super) fn wake_history(&mut self) {
        let now = self.now();
        for vault in &mut self.vaults {
            if let Some(work) = &mut vault.history_replay {
                work.wake(now);
            }
        }
    }

    pub(super) fn turn_history(&mut self) -> bool {
        let now = self.now();
        for vault in &mut self.vaults {
            let view = self.govs.view(&vault.account);
            let Some(work) = &mut vault.history_replay else {
                continue;
            };
            if let Some(driver) = vault.driver.as_ref() {
                work.retire_restart_if_done(driver.engine());
            }
            let step = runnable_publish(
                work,
                vault.closing.is_some(),
                vault.driver.as_ref(),
                view.as_ref().map(|(_, view)| view),
                now,
            );
            work.note_publish_ready(now, step);
        }
        let due = self.vaults.iter().position(|vault| {
            vault.closing.is_none()
                && vault
                    .history_replay
                    .as_ref()
                    .is_some_and(|work| work.due(now))
        });
        due.is_some_and(|i| self.step_history_replay(i, now))
    }

    pub(super) fn step_history_replay(&mut self, i: usize, now: Millis) -> bool {
        let vault = &mut self.vaults[i];
        let (Some(work), Some(key)) = (&mut vault.history_replay, &vault.key) else {
            return false;
        };
        if !work.due(now)
            || vault
                .closing
                .as_ref()
                .is_some_and(|closing| Instant::now() >= closing.deadline)
        {
            return false;
        }
        if vault.closing.is_none()
            && let Some(driver) = &vault.driver
        {
            work.retire_restart_if_done(driver.engine());
            work.report_conflict(now, driver.engine());
        }
        let view = self.govs.view(&vault.account);
        let view = view.as_ref().map(|(_, view)| view);
        if let Some(step) = runnable_publish(
            work,
            vault.closing.is_some(),
            vault.driver.as_ref(),
            view,
            now,
        ) && let Some(driver) = &mut vault.driver
            && work.publish(now, driver, step, view)
        {
            vault.wake = Wake::Now;
            return true;
        }
        if !work.turn(now, self.fs.as_ref(), &self.paths, self.doors.as_ref(), key) {
            vault.history_replay = None;
            return false;
        }
        true
    }

    pub(super) fn queue_restart_history(
        &mut self,
        shared: Arc<Shared>,
        nonce: &str,
        done: Sender<Result<(), IpcError>>,
    ) {
        let unavailable = || IpcError {
            kind: ErrorKind::Invalid,
            message: "online History cannot be restarted for this book right now".into(),
        };
        if !self.accepts_jobs() || !shared.is_open() {
            let _ = done.send(Err(unavailable()));
            return;
        }
        let Some(vault) = self
            .vault_of_mut(&shared)
            .filter(|vault| vault.binding_nonce == nonce && vault.closing.is_none())
        else {
            let _ = done.send(Err(unavailable()));
            return;
        };
        let job = RestartHistoryJob {
            shared,
            account: vault.account.clone(),
            rpid: vault.rpid.clone(),
            binding_nonce: vault.binding_nonce.clone(),
            done,
        };
        self.jobs.push_back(Job::RestartHistory(job));
    }

    pub(super) fn apply_restart_history(
        &mut self,
        job: &RestartHistoryJob,
    ) -> Result<(), IpcError> {
        let unavailable = || IpcError {
            kind: ErrorKind::Invalid,
            message: "online History cannot be restarted for this book right now".into(),
        };
        let now = self.now();
        if !job.shared.is_open() || self.current_account().as_ref() != Some(&job.account) {
            return Err(unavailable());
        }
        let doors = std::rc::Rc::clone(&self.doors);
        let vault = self.vault_of_mut(&job.shared).ok_or_else(unavailable)?;
        if vault.account != job.account
            || vault.rpid != job.rpid
            || vault.binding_nonce != job.binding_nonce
            || vault.closing.is_some()
            || vault.history_grant.is_none()
        {
            return Err(unavailable());
        }
        let driver = vault.driver.as_ref().ok_or_else(unavailable)?;
        let work = vault.history_replay.as_mut().ok_or_else(unavailable)?;
        work.retire_restart_if_done(driver.engine());
        let status = driver.status();
        if status.history_repair || work.restart_request.is_some() {
            return Ok(());
        }
        if !status.history_can_restart {
            return Err(unavailable());
        }
        if work.context.is_none() {
            work.context = doors
                .checkpoint_key(&work.binding, Some(work.key_id))
                .map(|key| replay_context(&work.binding, key, work.start));
        }
        let context = work.context.as_ref().ok_or_else(unavailable)?.clone();
        let oid = match job
            .shared
            .history_checkpoint(crate::core::model::CheckpointReason::Manual)
            .map_err(IpcError::from)?
        {
            Some(version) => Oid::from_str(&version.id).map_err(|_| unavailable())?,
            None => {
                let verified_head =
                    work.walk
                        .publication_reader(&context)
                        .ok()
                        .and_then(|reader| {
                            let head = reader.tip().ok()??;
                            reader.publication_tree(head).ok()?;
                            Some(head)
                        });
                match verified_head {
                    Some(head) => head,
                    None => {
                        let version = job
                            .shared
                            .history_restart_checkpoint()
                            .map_err(IpcError::from)?;
                        Oid::from_str(&version.id).map_err(|_| unavailable())?
                    }
                }
            }
        };
        work.restart_request = Some((oid, None));
        work.wake(now);
        vault.wake = Wake::Now;
        self.publish();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bare(now: Millis) -> HistoryReplay {
        HistoryReplay {
            git_dir: std::path::PathBuf::from("/nonexistent/.git"),
            context: None,
            binding: CheckpointBinding {
                account: "account".into(),
                rpid: "vault".into(),
                project_id: "project".into(),
                repository: "repository".into(),
                interval: 1,
            },
            key_id: blake3::hash(b"key"),
            start: None,
            walk: Walk::new(
                std::path::PathBuf::from("/nonexistent"),
                std::path::PathBuf::from("/nonexistent/.git"),
                None,
            ),
            replay: Replay::default(),
            publication: None,
            restart_request: None,
            reported_conflict: false,
            publish_ready: false,
            failed_supply: None,
            dirty: false,
            after_save: now,
            next_at: now,
        }
    }

    #[test]
    fn t_c5_an_ordinary_readiness_edge_keeps_the_failed_supply() {
        let at = |ms: u64| Millis::from_u64(ms);
        let key = Key::parse(&format!("f/{}", "a".repeat(26))).unwrap();
        let mut work = bare(at(0));
        work.failed_supply = Some((key.clone(), at(1_000)));
        work.wait(at(1_000));
        assert_eq!(work.next_at, at(61_000), "the probe from the failure");
        work.note_publish_ready(at(5_000), None);
        work.note_publish_ready(at(10_000), Some(PublishStep::Supply));
        assert_eq!(work.next_at, at(10_000), "the edge wakes the replay");
        assert!(
            work.supply_failed_recently(at(10_000), &key),
            "the failed key stays suppressed through the edge"
        );
        assert!(
            !work.supply_failed_recently(at(61_000), &key),
            "until its probe ends"
        );
        work.wake(at(20_000));
        assert!(work.failed_supply.is_none(), "a checkpoint's wake lifts it");
    }

    #[test]
    fn t_c3_a_turn_is_due_at_its_elapsed_time() {
        let at = |ms: u64| Millis::from_u64(ms);
        let set = 10_800_000 + 30_000;
        assert!(
            !turn_due(at(set), at(set - 30_000)),
            "an ordinary turn waits"
        );
        assert_eq!(
            turn_wait(at(set), at(set - 30_000)),
            Duration::from_millis(30_000)
        );
        assert!(
            !turn_due(at(set), at(0)),
            "a far turn waits too: nothing steps this clock"
        );
        assert!(turn_due(at(set), at(set)), "and is due at its time");
    }

    #[test]
    fn a6_job3_restart_waits_for_older_queued_versions_before_staging() {
        let older = Queued {
            oid: Anchor(Oid::from_str("1111111111111111111111111111111111111111").unwrap()),
            gap: None,
        };
        let restart = Queued {
            oid: Anchor(Oid::from_str("2222222222222222222222222222222222222222").unwrap()),
            gap: None,
        };
        assert!(matches!(
            HistoryReplay::select_stage_step(Some(older), Some(restart), None),
            Some(PublishStep::Stage(step)) if step.oid == older.oid
        ));
        assert!(matches!(
            HistoryReplay::select_stage_step(Some(restart), Some(restart), None),
            Some(PublishStep::Restart(step)) if step.oid == restart.oid
        ));
        assert!(matches!(
            HistoryReplay::select_stage_step(None, Some(restart), None),
            Some(PublishStep::Restart(step)) if step.oid == restart.oid
        ));
    }
}
