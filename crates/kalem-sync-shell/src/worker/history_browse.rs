use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Instant;

use kalem_core::project::Shared;
use kalem_core::project::syncapply::in_scope;
use kalem_core::sync_model::{
    SyncHistoryInventoryFreshness, SyncOnlineBrowseFail, SyncOnlineHistoryDevice,
    SyncOnlineHistoryEntry, SyncOnlineHistoryEntryStatus, SyncOnlineHistoryList,
    SyncOnlineHistoryListResult,
};
use kalem_sync_engine::engine::{
    BrowseAdmit, DeviceHeadHealth, Event, HistoryBrowseOpenError, HistoryRowInfo,
};
use kalem_sync_engine::hist::{HISTORY_READER_SEALED_MAX, HistoryKey, Manifest};
use kalem_sync_engine::hosted::BudgetScope;
use kalem_sync_engine::model::{DeviceId, Key};
use kalem_sync_engine::remote::{Fault, Reply};

pub use super::history_browse_cache::{
    BrowseContext, DEFAULT_PAGE_SIZE, HistoryBrowseOp, HistoryBrowseReq, MAX_PAGE_SIZE,
    OnlineBlobData, OnlineSnapshotData,
};
use super::history_browse_cache::{
    BrowseCursor, FrontierEntry, best_ready_device, build_initial_cursor, entry_from_failed,
    entry_from_meta, entry_status_from_fail, fail_req, map_freshness, map_stop,
    pick_next_open_device, set_failed_frontier, set_ready_frontier,
};
pub(super) use super::history_browse_cache::{BrowseCursorStore, OnlineHistoryCache, device_tag};
use super::*;

pub(super) const MAX_LIST_FETCHES: usize = 16;
pub(super) const RESERVED_PENDING_FETCHES: usize = 8;
pub(super) const MAX_LOCAL_STEPS_PER_TURN: usize = 4;
pub(super) const MAX_MATERIALIZED_ROWS: usize = 20_000;
pub(super) const MAX_WALK_STEPS: usize = 64;
pub(super) const MAX_WALK_SEALED_BYTES: usize = 32 * 1024 * 1024;
pub(super) const MAX_WALK_INFLATED_BYTES: usize = 32 * 1024 * 1024;
pub(super) const MAX_BROWSE_BLOB_SEALED: usize = 5 * 1024 * 1024;
pub(super) const BLOB_OVERHEAD_BYTES: u64 = 70 * 1024;

pub(super) struct ListJob {
    pub(super) cursor_state: BrowseCursor,
    pub(super) limit: usize,
    pub(super) fetches_used: usize,
    pub(super) pending_fetches_used: usize,
    pub(super) emitted: Vec<SyncOnlineHistoryEntry>,
    pub(super) refill_device: Option<DeviceId>,
    pub(super) done: Sender<SyncOnlineHistoryListResult>,
}

pub(super) struct WalkJob {
    pub(super) target: HistoryKey,
    pub(super) next_key: Option<HistoryKey>,
    pub(super) chain: Vec<(HistoryKey, HistoryRowInfo, Manifest)>,
    pub(super) sealed_sum: usize,
    pub(super) inflated_sum: usize,
    pub(super) health: DeviceHeadHealth,
    pub(super) inv_gen: u64,
    pub(super) after: WalkAfter,
}

pub(super) enum WalkAfter {
    Inspect(Sender<Result<OnlineSnapshotData, SyncOnlineBrowseFail>>),
    ReadBlob {
        archive_path: String,
        done: Sender<Result<OnlineBlobData, SyncOnlineBrowseFail>>,
    },
}

impl WalkAfter {
    pub(super) fn fail(self, reason: SyncOnlineBrowseFail) {
        match self {
            Self::Inspect(done) => {
                let _ = done.send(Err(reason));
            }
            Self::ReadBlob { done, .. } => {
                let _ = done.send(Err(reason));
            }
        }
    }
}

pub(super) enum ActiveKind {
    List(Box<ListJob>),
    Walk(Box<WalkJob>),
}

pub(super) struct ActiveBrowse {
    pub(super) ctx: BrowseContext,
    pub(super) kind: ActiveKind,
}

impl ActiveBrowse {
    pub(super) fn fail(self, reason: SyncOnlineBrowseFail) {
        match self.kind {
            ActiveKind::List(job) => {
                let _ = job.done.send(SyncOnlineHistoryListResult::Fail { reason });
            }
            ActiveKind::Walk(job) => job.after.fail(reason),
        }
    }

    pub(super) fn matches_shared(&self, shared: &Arc<Shared>) -> bool {
        Arc::ptr_eq(&self.ctx.shared, shared)
    }
}

pub(super) enum RemoteManifestOut {
    Ok(Box<Manifest>, usize),
    Fail(SyncOnlineBrowseFail),
    Aborted,
}

pub(super) enum RemoteGetOut {
    Reply(usize, Result<Reply, Fault>),
    Fail(SyncOnlineBrowseFail),
    Aborted,
}

impl Worker {
    pub(super) fn has_ready_browse(&self) -> bool {
        self.active_browse.is_some()
    }

    pub(super) fn cancel_active_browse_all(&mut self, reason: SyncOnlineBrowseFail) {
        if let Some(active) = self.active_browse.take() {
            active.ctx.cancel.cancel();
            active.fail(reason);
        }
        self.browse_cursors.clear();
    }

    pub(super) fn cancel_active_browse_for(
        &mut self,
        shared: &Arc<Shared>,
        reason: SyncOnlineBrowseFail,
    ) {
        if self
            .active_browse
            .as_ref()
            .is_some_and(|a| a.matches_shared(shared))
            && let Some(active) = self.active_browse.take()
        {
            active.ctx.cancel.cancel();
            active.fail(reason);
        }
    }

    fn validate_browse_vault(&self, ctx: &BrowseContext) -> Result<usize, SyncOnlineBrowseFail> {
        if self.shutting.is_some() || ctx.cancel.is_cancelled() {
            return Err(SyncOnlineBrowseFail::Superseded);
        }
        if Instant::now() >= ctx.deadline {
            return Err(SyncOnlineBrowseFail::TimedOut);
        }
        if !ctx.shared.is_open() || self.account_epoch.load(Ordering::SeqCst) != ctx.account_epoch {
            return Err(SyncOnlineBrowseFail::StaleBinding);
        }
        let Some(current) = self.current_account() else {
            return Err(SyncOnlineBrowseFail::SignedOut);
        };
        let Some(index) = self.vaults.iter().position(|v| {
            Arc::ptr_eq(&v.shared, &ctx.shared)
                && v.closing.is_none()
                && v.account == current
                && v.binding_nonce == ctx.binding_nonce
                && v.driver.is_some()
        }) else {
            return Err(SyncOnlineBrowseFail::StaleBinding);
        };
        Ok(index)
    }

    pub(super) fn enqueue_history_browse(&mut self, req: HistoryBrowseReq) {
        if let Some(old) = self.active_browse.take() {
            old.ctx.cancel.cancel();
            old.fail(SyncOnlineBrowseFail::Superseded);
        }
        let index = match self.validate_browse_vault(&req.ctx) {
            Ok(i) => i,
            Err(reason) => {
                fail_req(req, reason);
                return;
            }
        };
        let inv_gen = self.vaults[index]
            .driver
            .as_ref()
            .expect("driver")
            .engine()
            .history_inventory_gen();
        self.vaults[index]
            .online_history_cache
            .sync_generation(inv_gen);
        match req.op {
            HistoryBrowseOp::List {
                cursor,
                limit,
                device,
                done,
            } => self.enqueue_list(req.ctx, index, cursor, limit, device, done),
            HistoryBrowseOp::Inspect {
                device,
                counter,
                done,
            } => self.enqueue_walk(req.ctx, index, &device, counter, WalkAfter::Inspect(done)),
            HistoryBrowseOp::ReadBlob {
                device,
                counter,
                archive_path,
                done,
            } => {
                if !in_scope(&archive_path) {
                    let _ = done.send(Err(SyncOnlineBrowseFail::NotFound));
                    return;
                }
                self.enqueue_walk(
                    req.ctx,
                    index,
                    &device,
                    counter,
                    WalkAfter::ReadBlob { archive_path, done },
                );
            }
        }
    }

    fn enqueue_list(
        &mut self,
        ctx: BrowseContext,
        index: usize,
        cursor: Option<String>,
        limit: u32,
        device: Option<String>,
        done: Sender<SyncOnlineHistoryListResult>,
    ) {
        let device_filter = match device {
            Some(raw) => match DeviceId::parse(&raw) {
                Some(parsed) => Some(parsed),
                None => {
                    let _ = done.send(SyncOnlineHistoryListResult::Fail {
                        reason: SyncOnlineBrowseFail::NotFound,
                    });
                    return;
                }
            },
            None => None,
        };
        let (cursor_reset_gen, own_device, devices) = {
            let engine = self.vaults[index].driver.as_ref().expect("driver").engine();
            (
                engine.history_cursor_reset_gen(),
                engine.history_own_device().clone(),
                engine.history_devices(),
            )
        };
        let cursor_state = match cursor {
            Some(id) => {
                let Some(mut cur) = self.browse_cursors.take_matching(
                    &id,
                    ctx.account_epoch,
                    &ctx.binding_nonce,
                    cursor_reset_gen,
                    &device_filter,
                ) else {
                    let _ = done.send(SyncOnlineHistoryListResult::Fail {
                        reason: SyncOnlineBrowseFail::CursorExpired,
                    });
                    return;
                };
                for frontier in cur.opened.values_mut() {
                    frontier.failed_this_cycle = false;
                }
                cur
            }
            None => {
                build_initial_cursor(&ctx, cursor_reset_gen, device_filter, &own_device, devices)
            }
        };
        let limit = usize::try_from(limit.clamp(1, MAX_PAGE_SIZE)).unwrap_or(25);
        self.active_browse = Some(ActiveBrowse {
            ctx,
            kind: ActiveKind::List(Box::new(ListJob {
                cursor_state,
                limit,
                fetches_used: 0,
                pending_fetches_used: 0,
                emitted: Vec::new(),
                refill_device: None,
                done,
            })),
        });
    }

    fn enqueue_walk(
        &mut self,
        ctx: BrowseContext,
        index: usize,
        device: &str,
        counter: u64,
        after: WalkAfter,
    ) {
        let Some(dev) = DeviceId::parse(device) else {
            after.fail(SyncOnlineBrowseFail::NotFound);
            return;
        };
        let (target, inv_gen, health) = {
            let engine = self.vaults[index].driver.as_ref().expect("driver").engine();
            let Some(target) = engine.history_key_for(&dev, counter) else {
                after.fail(SyncOnlineBrowseFail::NotFound);
                return;
            };
            if engine.history_row_info(&target).is_none() {
                after.fail(SyncOnlineBrowseFail::NotFound);
                return;
            }
            (
                target,
                engine.history_inventory_gen(),
                engine.history_device_health(&dev),
            )
        };
        if health == DeviceHeadHealth::Contradicted {
            after.fail(SyncOnlineBrowseFail::ChainBroken);
            return;
        }
        let next_key = Some(target.clone());
        self.active_browse = Some(ActiveBrowse {
            ctx,
            kind: ActiveKind::Walk(Box::new(WalkJob {
                target,
                next_key,
                chain: Vec::new(),
                sealed_sum: 0,
                inflated_sum: 0,
                health,
                inv_gen,
                after,
            })),
        });
    }

    pub(super) fn step_history_browse(&mut self) -> bool {
        let Some(active) = self.active_browse.take() else {
            return false;
        };
        let index = match self.validate_browse_vault(&active.ctx) {
            Ok(i) => i,
            Err(reason) => {
                active.fail(reason);
                return true;
            }
        };
        let inv_gen = self.vaults[index]
            .driver
            .as_ref()
            .expect("driver")
            .engine()
            .history_inventory_gen();
        self.vaults[index]
            .online_history_cache
            .sync_generation(inv_gen);
        match active.kind {
            ActiveKind::List(job) => self.step_list(active.ctx, index, job),
            ActiveKind::Walk(job) => self.step_walk(active.ctx, index, job),
        }
        true
    }

    pub(super) fn execute_browse_get(
        &mut self,
        ctx: &BrowseContext,
        index: usize,
        key: &Key,
        admitted_bytes: u64,
        max_body: usize,
    ) -> RemoteGetOut {
        let now = self.now();
        self.sync_gov_wall(now);
        self.reserve(now);
        let Some(gov) = self.ctx.as_ref().map(|c| c.gov.clone()) else {
            return RemoteGetOut::Fail(SyncOnlineBrowseFail::Offline);
        };
        let admit = {
            let engine = self.vaults[index].driver.as_ref().expect("driver").engine();
            engine.history_browse_admit(now, &gov.lock(), key, admitted_bytes)
        };
        match admit {
            BrowseAdmit::Ready => {}
            BrowseAdmit::Stopped(stop) => return RemoteGetOut::Fail(map_stop(stop)),
            BrowseAdmit::RateLimited | BrowseAdmit::KeyHeld => {
                return RemoteGetOut::Fail(SyncOnlineBrowseFail::RateLimited);
            }
        }
        if self.vaults[index].remote.is_none() {
            return RemoteGetOut::Fail(SyncOnlineBrowseFail::Offline);
        }
        let cancel = ctx.cancel.clone();
        let result = {
            let Worker {
                vaults, rng, clock, ..
            } = self;
            let remote = vaults[index]
                .remote
                .as_deref_mut()
                .expect("validated remote");
            hosted::with_browse_opts(cancel, max_body, || {
                hand_get(remote, &gov, clock, key.clone(), rng)
            })
        };
        let at = self.now();
        let cancelled = ctx.cancel.is_cancelled()
            || self
                .ctx
                .as_ref()
                .is_some_and(|c| c.door.cancel_flag().is_cancelled());
        if let Some(res) = &result {
            let net = Net::of_remote(res, cancelled);
            self.note_net(at, net);
        }
        self.read_lane();
        let Ok(index) = self.validate_browse_vault(ctx) else {
            return RemoteGetOut::Aborted;
        };
        match result {
            Some(reply) => RemoteGetOut::Reply(index, reply),
            None => RemoteGetOut::Fail(SyncOnlineBrowseFail::RateLimited),
        }
    }

    pub(super) fn fetch_manifest_remote(
        &mut self,
        ctx: &BrowseContext,
        index: usize,
        key: &HistoryKey,
        row: &HistoryRowInfo,
        max_inflated: usize,
    ) -> RemoteManifestOut {
        if row.size > HISTORY_READER_SEALED_MAX as u64 {
            return RemoteManifestOut::Fail(SyncOnlineBrowseFail::TooLarge);
        }
        let Some(remote_key) = Key::parse_remote(&key.wire_key()) else {
            return RemoteManifestOut::Fail(SyncOnlineBrowseFail::ChainBroken);
        };
        let (index, reply) = match self.execute_browse_get(
            ctx,
            index,
            &remote_key,
            row.size,
            HISTORY_READER_SEALED_MAX,
        ) {
            RemoteGetOut::Reply(i, r) => (i, r),
            RemoteGetOut::Fail(f) => return RemoteManifestOut::Fail(f),
            RemoteGetOut::Aborted => return RemoteManifestOut::Aborted,
        };
        let at = self.now();
        match reply {
            Ok(Reply::Object { version, body, .. }) => {
                if version != row.version || body.bytes().len() as u64 != row.size {
                    if let Some(driver) = self.vaults[index].driver.as_mut() {
                        driver.engine_mut().event(at, Event::RemoteMoved);
                    }
                    return RemoteManifestOut::Fail(SyncOnlineBrowseFail::StaleInventory);
                }
                let engine = self.vaults[index].driver.as_ref().expect("driver").engine();
                match engine.open_history_manifest_bounded(key, body.bytes(), max_inflated) {
                    Ok((manifest, inflated)) => {
                        self.vaults[index]
                            .online_history_cache
                            .put_header(key.clone(), manifest.meta().clone());
                        RemoteManifestOut::Ok(Box::new(manifest), inflated)
                    }
                    Err(HistoryBrowseOpenError::Newer) => {
                        RemoteManifestOut::Fail(SyncOnlineBrowseFail::NeedsUpdate)
                    }
                    Err(
                        HistoryBrowseOpenError::MissingRow | HistoryBrowseOpenError::RowMismatch,
                    ) => {
                        if let Some(driver) = self.vaults[index].driver.as_mut() {
                            driver.engine_mut().event(at, Event::RemoteMoved);
                        }
                        RemoteManifestOut::Fail(SyncOnlineBrowseFail::StaleInventory)
                    }
                    Err(HistoryBrowseOpenError::Invalid) => {
                        RemoteManifestOut::Fail(SyncOnlineBrowseFail::ChainBroken)
                    }
                }
            }
            Ok(_) => RemoteManifestOut::Fail(SyncOnlineBrowseFail::ChainBroken),
            Err(Fault::NotFound) => {
                if let Some(driver) = self.vaults[index].driver.as_mut() {
                    driver.engine_mut().event(at, Event::RemoteMoved);
                }
                RemoteManifestOut::Fail(SyncOnlineBrowseFail::StaleInventory)
            }
            Err(fault) => self.handle_browse_fault(index, remote_key, at, fault, false),
        }
    }

    pub(super) fn handle_browse_fault(
        &mut self,
        index: usize,
        key: Key,
        at: Millis,
        fault: Fault,
        is_blob: bool,
    ) -> RemoteManifestOut {
        match fault {
            Fault::NotFound if is_blob => {
                RemoteManifestOut::Fail(SyncOnlineBrowseFail::BlobMissing)
            }
            Fault::Budget {
                scope: BudgetScope::File,
                wait,
            } => {
                if let Some(driver) = self.vaults[index].driver.as_mut() {
                    driver
                        .engine_mut()
                        .note_history_browse_key_hold(at, key, wait);
                }
                RemoteManifestOut::Fail(SyncOnlineBrowseFail::RateLimited)
            }
            Fault::Budget { .. } | Fault::Busy { .. } => {
                RemoteManifestOut::Fail(SyncOnlineBrowseFail::RateLimited)
            }
            Fault::Stop(stop) => RemoteManifestOut::Fail(map_stop(stop)),
            Fault::BrowseTooLarge => RemoteManifestOut::Fail(SyncOnlineBrowseFail::TooLarge),
            Fault::Cancelled => RemoteManifestOut::Aborted,
            _ => RemoteManifestOut::Fail(SyncOnlineBrowseFail::Offline),
        }
    }

    pub(super) fn try_open_manifest_local(
        &mut self,
        index: usize,
        key: &HistoryKey,
        row: &HistoryRowInfo,
        max_inflated: usize,
    ) -> Option<Result<(Manifest, usize), HistoryBrowseOpenError>> {
        let driver = self.vaults[index].driver.as_ref()?;
        let bytes = driver.read_history_segment(&row.segment_id, row.size)?;
        match driver
            .engine()
            .open_history_manifest_bounded(key, &bytes, max_inflated)
        {
            Ok((manifest, inflated)) => {
                self.vaults[index]
                    .online_history_cache
                    .put_header(key.clone(), manifest.meta().clone());
                Some(Ok((manifest, inflated)))
            }
            Err(HistoryBrowseOpenError::Newer) => Some(Err(HistoryBrowseOpenError::Newer)),
            Err(_) => None,
        }
    }

    fn step_list(&mut self, ctx: BrowseContext, index: usize, mut job: Box<ListJob>) {
        let cur_reset_gen = self.vaults[index]
            .driver
            .as_ref()
            .expect("driver")
            .engine()
            .history_cursor_reset_gen();
        if cur_reset_gen != job.cursor_state.cursor_reset_gen {
            let _ = job.done.send(SyncOnlineHistoryListResult::Fail {
                reason: SyncOnlineBrowseFail::CursorExpired,
            });
            return;
        }
        let mut local_ops = 0usize;
        loop {
            if let Some(dev) = job.refill_device.take() {
                if self.fill_list_device(&ctx, index, &mut job, dev, &mut local_ops, false) {
                    return;
                }
                if local_ops >= MAX_LOCAL_STEPS_PER_TURN {
                    self.active_browse = Some(ActiveBrowse {
                        ctx,
                        kind: ActiveKind::List(job),
                    });
                    return;
                }
                continue;
            }
            if let Some((dev, is_pending)) = pick_next_open_device(&mut job) {
                if self.fill_list_device(&ctx, index, &mut job, dev, &mut local_ops, is_pending) {
                    return;
                }
                if local_ops >= MAX_LOCAL_STEPS_PER_TURN {
                    self.active_browse = Some(ActiveBrowse {
                        ctx,
                        kind: ActiveKind::List(job),
                    });
                    return;
                }
                continue;
            }
            if self.emit_best_list_entry(index, &mut job) {
                continue;
            }
            break;
        }
        self.finish_list(index, *job);
    }

    fn emit_best_list_entry(&self, index: usize, job: &mut ListJob) -> bool {
        if job.emitted.len() >= job.limit {
            return false;
        }
        let Some(best_dev) = best_ready_device(&job.cursor_state.opened) else {
            return false;
        };
        let engine = self.vaults[index].driver.as_ref().expect("driver").engine();
        let own_device = engine.history_own_device();
        let entry_ref = job
            .cursor_state
            .opened
            .get(&best_dev)
            .expect("best device exists");
        let meta = entry_ref.meta.as_ref().expect("ready meta");
        let emitted_counter = entry_ref.counter;
        job.emitted
            .push(entry_from_meta(meta, own_device, entry_ref.size));
        match engine.history_prev_key_for_device(&best_dev, Some(emitted_counter)) {
            None => {
                job.cursor_state.opened.remove(&best_dev);
                job.cursor_state.exhausted.insert(best_dev);
            }
            Some(prev) => {
                let prev_size = engine.history_row_info(&prev).map_or(0, |r| r.size);
                job.cursor_state.opened.insert(
                    best_dev.clone(),
                    FrontierEntry {
                        counter: prev.counter(),
                        size: prev_size,
                        meta: None,
                        status: SyncOnlineHistoryEntryStatus::Deferred,
                        failed_this_cycle: false,
                    },
                );
                job.refill_device = Some(best_dev);
            }
        }
        true
    }

    fn fill_list_device(
        &mut self,
        ctx: &BrowseContext,
        index: usize,
        job: &mut Box<ListJob>,
        dev: DeviceId,
        local_ops: &mut usize,
        from_pending: bool,
    ) -> bool {
        let Some((key, row)) = self.list_target_row(index, &job.cursor_state, &dev) else {
            job.cursor_state.opened.remove(&dev);
            job.cursor_state.exhausted.insert(dev);
            return false;
        };
        if let Some(meta) = self.vaults[index].online_history_cache.get_header(&key) {
            *local_ops += 1;
            set_ready_frontier(&mut job.cursor_state, dev, key.counter(), row.size, meta);
            return false;
        }
        if let Some(local) =
            self.try_open_manifest_local(index, &key, &row, MAX_WALK_INFLATED_BYTES)
        {
            *local_ops += 1;
            match local {
                Ok((manifest, _)) => {
                    set_ready_frontier(
                        &mut job.cursor_state,
                        dev,
                        key.counter(),
                        row.size,
                        manifest.meta().clone(),
                    );
                }
                Err(HistoryBrowseOpenError::Newer) => {
                    set_failed_frontier(
                        &mut job.cursor_state,
                        dev,
                        key.counter(),
                        row.size,
                        SyncOnlineHistoryEntryStatus::NeedsUpdate,
                    );
                }
                Err(_) => {}
            }
            return false;
        }
        let reserved = RESERVED_PENDING_FETCHES.min(job.cursor_state.pending.len());
        let cap = if from_pending {
            MAX_LIST_FETCHES
        } else {
            MAX_LIST_FETCHES.saturating_sub(reserved)
        };
        if job.fetches_used >= cap {
            if from_pending {
                job.cursor_state.pending.push_front(dev);
            } else {
                job.cursor_state.opened.insert(
                    dev,
                    FrontierEntry {
                        counter: key.counter(),
                        size: row.size,
                        meta: None,
                        status: SyncOnlineHistoryEntryStatus::Deferred,
                        failed_this_cycle: true,
                    },
                );
            }
            return false;
        }
        job.fetches_used += 1;
        if from_pending {
            job.pending_fetches_used += 1;
        }
        match self.fetch_manifest_remote(ctx, index, &key, &row, MAX_WALK_INFLATED_BYTES) {
            RemoteManifestOut::Ok(manifest, _) => {
                set_ready_frontier(
                    &mut job.cursor_state,
                    dev,
                    key.counter(),
                    row.size,
                    manifest.meta().clone(),
                );
            }
            RemoteManifestOut::Fail(fail) => {
                set_failed_frontier(
                    &mut job.cursor_state,
                    dev,
                    key.counter(),
                    row.size,
                    entry_status_from_fail(fail),
                );
            }
            RemoteManifestOut::Aborted => {
                let _ = job.done.send(SyncOnlineHistoryListResult::Fail {
                    reason: SyncOnlineBrowseFail::Superseded,
                });
                return true;
            }
        }
        self.requeue_list_after_remote(ctx, job);
        true
    }

    fn list_target_row(
        &self,
        index: usize,
        cursor: &BrowseCursor,
        dev: &DeviceId,
    ) -> Option<(HistoryKey, HistoryRowInfo)> {
        let engine = self.vaults[index].driver.as_ref().expect("driver").engine();
        let key = match cursor.opened.get(dev) {
            Some(f) => engine.history_key_for(dev, f.counter)?,
            None => engine.history_prev_key_for_device(dev, None)?,
        };
        let row = engine.history_row_info(&key)?;
        Some((key, row))
    }

    fn requeue_list_after_remote(&mut self, ctx: &BrowseContext, job: &mut ListJob) {
        let next_ctx = BrowseContext {
            shared: Arc::clone(&ctx.shared),
            binding_nonce: ctx.binding_nonce.clone(),
            account_epoch: ctx.account_epoch,
            cancel: ctx.cancel.clone(),
            deadline: ctx.deadline,
        };
        let next_job = ListJob {
            cursor_state: job.cursor_state.clone(),
            limit: job.limit,
            fetches_used: job.fetches_used,
            pending_fetches_used: job.pending_fetches_used,
            emitted: std::mem::take(&mut job.emitted),
            refill_device: job.refill_device.take(),
            done: job.done.clone(),
        };
        self.active_browse = Some(ActiveBrowse {
            ctx: next_ctx,
            kind: ActiveKind::List(Box::new(next_job)),
        });
    }

    fn finish_list(&mut self, index: usize, mut job: ListJob) {
        let now = self.now();
        let offline = self.is_offline(now);
        let (own_device, total_count, inventory_overflow, raw_devices, freshness) = {
            let driver = self.vaults[index].driver.as_ref().expect("driver");
            let engine = driver.engine();
            let status = driver.status();
            let mut freshness = map_freshness(status.history_inventory.freshness);
            if offline
                && matches!(
                    freshness,
                    SyncHistoryInventoryFreshness::Complete | SyncHistoryInventoryFreshness::None
                )
            {
                freshness = SyncHistoryInventoryFreshness::Cached;
            }
            (
                engine.history_own_device().clone(),
                engine.history_row_count(),
                engine.history_inventory_overflow(),
                engine.history_devices(),
                freshness,
            )
        };
        let mut deferred_count = 0u32;
        for (dev, frontier) in &job.cursor_state.opened {
            if frontier.status != SyncOnlineHistoryEntryStatus::Ready {
                if frontier.status == SyncOnlineHistoryEntryStatus::Deferred {
                    deferred_count = deferred_count.saturating_add(1);
                }
                job.emitted
                    .push(entry_from_failed(dev, &own_device, frontier));
            }
        }
        let unopened_devices = u32::try_from(job.cursor_state.pending.len()).unwrap_or(u32::MAX);
        let has_more = !job.cursor_state.pending.is_empty()
            || job.cursor_state.opened.values().any(|f| {
                matches!(
                    f.status,
                    SyncOnlineHistoryEntryStatus::Ready | SyncOnlineHistoryEntryStatus::Deferred
                )
            });
        let next_cursor = has_more.then(|| self.browse_cursors.save(job.cursor_state.clone()));
        let mut devices = Vec::with_capacity(raw_devices.len());
        for (dev, count, max_counter, health) in raw_devices {
            let latest_key = self.vaults[index]
                .driver
                .as_ref()
                .expect("driver")
                .engine()
                .history_key_for(&dev, max_counter);
            let latest_time = latest_key
                .and_then(|k| self.vaults[index].online_history_cache.get_header(&k))
                .map(|m| m.time)
                .or_else(|| {
                    job.cursor_state
                        .opened
                        .get(&dev)
                        .and_then(|f| f.meta.as_ref())
                        .map(|m| m.time)
                });
            devices.push(SyncOnlineHistoryDevice {
                device: dev.as_str().to_owned(),
                device_tag: device_tag(&dev),
                is_this_device: dev == own_device,
                count,
                latest_time,
                damaged: health != DeviceHeadHealth::Ok,
            });
        }
        let binding_nonce = self.vaults[index].binding_nonce.clone();
        let _ = job
            .done
            .send(SyncOnlineHistoryListResult::Ok(SyncOnlineHistoryList {
                binding_nonce,
                own_device: own_device.as_str().to_owned(),
                freshness,
                offline,
                inventory_overflow,
                total_count,
                has_more,
                next_cursor,
                unopened_devices,
                deferred_count,
                devices,
                items: job.emitted,
            }));
    }
}
