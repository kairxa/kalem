use std::collections::BTreeMap;
use std::sync::mpsc::Sender;

use kalem_core::project::history::{
    ArchiveEntrySummary, MAX_ONLINE_TEXT_BYTES, MAX_SNAPSHOT_OMITTED,
};
use kalem_core::sync_model::{SyncOnlineBrowseFail, SyncOnlineHistoryOmitted};
use kalem_sync_engine::crypto::secret::Zeroizing;
use kalem_sync_engine::engine::{DeviceHeadHealth, HistoryBrowseOpenError};
use kalem_sync_engine::hist::{HistoryKey, Materialized};
use kalem_sync_engine::remote::Reply;

use super::history_browse::{
    ActiveBrowse, ActiveKind, BLOB_OVERHEAD_BYTES, MAX_BROWSE_BLOB_SEALED,
    MAX_LOCAL_STEPS_PER_TURN, MAX_MATERIALIZED_ROWS, MAX_WALK_INFLATED_BYTES,
    MAX_WALK_SEALED_BYTES, MAX_WALK_STEPS, RemoteGetOut, RemoteManifestOut, WalkAfter, WalkJob,
};
use super::history_browse_cache::{
    BrowseContext, OnlineBlobData, OnlineSnapshotData, compute_file_fingerprint,
    compute_snapshot_fingerprint, device_tag, map_omission,
};
use super::*;

enum WalkStep {
    Continue,
    Yield,
    Done,
    Fail(SyncOnlineBrowseFail),
}

impl Worker {
    fn revalidate_walk_chain(
        &self,
        index: usize,
        job: &mut WalkJob,
    ) -> Result<(), SyncOnlineBrowseFail> {
        let engine = self.vaults[index].driver.as_ref().expect("driver").engine();
        let cur_gen = engine.history_inventory_gen();
        if cur_gen == job.inv_gen {
            return Ok(());
        }
        let health = engine.history_device_health(job.target.device());
        if health == DeviceHeadHealth::Contradicted {
            return Err(SyncOnlineBrowseFail::ChainBroken);
        }
        if matches!(
            health,
            DeviceHeadHealth::Regressed
                | DeviceHeadHealth::ForeignScope
                | DeviceHeadHealth::NeedsUpdate
        ) && !job.chain.first().is_some_and(|(_, _, m)| m.meta().full)
        {
            return Err(if health == DeviceHeadHealth::NeedsUpdate {
                SyncOnlineBrowseFail::NeedsUpdate
            } else {
                SyncOnlineBrowseFail::ChainBroken
            });
        }
        for (idx, (key, old_row, _)) in job.chain.iter().enumerate() {
            let Some(now_row) = engine.history_row_info(key) else {
                return Err(SyncOnlineBrowseFail::StaleInventory);
            };
            if now_row.version != old_row.version
                || now_row.size != old_row.size
                || now_row.hash != old_row.hash
            {
                return Err(SyncOnlineBrowseFail::StaleInventory);
            }
            if idx > 0 {
                let child = &job.chain[idx - 1].0;
                let expected =
                    engine.history_prev_key_for_device(child.device(), Some(child.counter()));
                if expected.as_ref() != Some(key) {
                    return Err(SyncOnlineBrowseFail::StaleInventory);
                }
            }
        }
        if let (Some((last_key, _, _)), Some(pending_key)) =
            (job.chain.last(), job.next_key.as_ref())
        {
            let expected =
                engine.history_prev_key_for_device(last_key.device(), Some(last_key.counter()));
            if expected.as_ref() != Some(pending_key)
                || engine.history_row_info(pending_key).is_none()
            {
                return Err(SyncOnlineBrowseFail::StaleInventory);
            }
        }
        job.health = health;
        job.inv_gen = cur_gen;
        Ok(())
    }

    pub(super) fn step_walk(&mut self, ctx: BrowseContext, index: usize, mut job: Box<WalkJob>) {
        if let Err(reason) = self.revalidate_walk_chain(index, &mut job) {
            job.after.fail(reason);
            return;
        }
        if job.chain.is_empty()
            && self.vaults[index]
                .online_history_cache
                .get_materialized(&job.target)
                .is_some()
        {
            self.complete_from_cache(ctx, index, *job);
            return;
        }
        let mut local_ops = 0usize;
        while let Some(key) = job.next_key.take() {
            match self.step_walk_one(&ctx, index, &mut job, key, &mut local_ops) {
                WalkStep::Continue => {}
                WalkStep::Yield => {
                    self.active_browse = Some(ActiveBrowse {
                        ctx,
                        kind: ActiveKind::Walk(job),
                    });
                    return;
                }
                WalkStep::Done => break,
                WalkStep::Fail(reason) => {
                    job.after.fail(reason);
                    return;
                }
            }
        }
        if let Err(reason) = self.revalidate_walk_chain(index, &mut job) {
            job.after.fail(reason);
            return;
        }
        self.materialize_walk(ctx, index, *job);
    }

    fn step_walk_one(
        &mut self,
        ctx: &BrowseContext,
        index: usize,
        job: &mut WalkJob,
        key: HistoryKey,
        local_ops: &mut usize,
    ) -> WalkStep {
        let Some(row) = self.vaults[index]
            .driver
            .as_ref()
            .expect("driver")
            .engine()
            .history_row_info(&key)
        else {
            return WalkStep::Fail(if job.chain.is_empty() {
                SyncOnlineBrowseFail::NotFound
            } else {
                SyncOnlineBrowseFail::ChainBroken
            });
        };
        let Ok(row_size) = usize::try_from(row.size) else {
            return WalkStep::Fail(SyncOnlineBrowseFail::TooLarge);
        };
        if job.sealed_sum.saturating_add(row_size) > MAX_WALK_SEALED_BYTES {
            return WalkStep::Fail(SyncOnlineBrowseFail::TooLarge);
        }
        let remaining_inflated = MAX_WALK_INFLATED_BYTES.saturating_sub(job.inflated_sum);
        if remaining_inflated == 0 {
            return WalkStep::Fail(SyncOnlineBrowseFail::TooLarge);
        }
        let (manifest, inflated, did_remote) =
            match self.try_open_manifest_local(index, &key, &row, remaining_inflated) {
                Some(Ok((m, inf))) => {
                    *local_ops += 1;
                    (m, inf, false)
                }
                Some(Err(HistoryBrowseOpenError::Newer)) => {
                    return WalkStep::Fail(SyncOnlineBrowseFail::NeedsUpdate);
                }
                _ => match self.fetch_manifest_remote(ctx, index, &key, &row, remaining_inflated) {
                    RemoteManifestOut::Ok(m, inf) => (*m, inf, true),
                    RemoteManifestOut::Fail(fail) => return WalkStep::Fail(fail),
                    RemoteManifestOut::Aborted => {
                        return WalkStep::Fail(SyncOnlineBrowseFail::Superseded);
                    }
                },
            };
        job.sealed_sum = job.sealed_sum.saturating_add(row_size);
        job.inflated_sum = job.inflated_sum.saturating_add(inflated);
        let is_full = manifest.meta().full;
        let parent_counter = manifest.meta().parent;
        job.chain.push((key.clone(), row, manifest));
        if is_full {
            if did_remote && matches!(job.after, WalkAfter::ReadBlob { .. }) {
                return WalkStep::Yield;
            }
            return WalkStep::Done;
        }
        if matches!(
            job.health,
            DeviceHeadHealth::Regressed
                | DeviceHeadHealth::ForeignScope
                | DeviceHeadHealth::NeedsUpdate
        ) {
            return WalkStep::Fail(if job.health == DeviceHeadHealth::NeedsUpdate {
                SyncOnlineBrowseFail::NeedsUpdate
            } else {
                SyncOnlineBrowseFail::ChainBroken
            });
        }
        if job.chain.len() >= MAX_WALK_STEPS {
            return WalkStep::Fail(SyncOnlineBrowseFail::ChainTooLong);
        }
        let engine = self.vaults[index].driver.as_ref().expect("driver").engine();
        let valid_parent = parent_counter
            .filter(|&p| p > 0 && p < key.counter())
            .and_then(|p| engine.history_key_for(key.device(), p));
        let expected_prev = engine.history_prev_key_for_device(key.device(), Some(key.counter()));
        let Some(parent_key) = valid_parent.filter(|p| expected_prev.as_ref() == Some(p)) else {
            return WalkStep::Fail(SyncOnlineBrowseFail::ChainBroken);
        };
        job.next_key = Some(parent_key);
        if did_remote || *local_ops >= MAX_LOCAL_STEPS_PER_TURN {
            WalkStep::Yield
        } else {
            WalkStep::Continue
        }
    }

    fn materialize_walk(&mut self, ctx: BrowseContext, index: usize, mut job: WalkJob) {
        let rpid = self.vaults[index]
            .driver
            .as_ref()
            .expect("driver")
            .engine()
            .history_rpid()
            .to_owned();
        let chain = std::mem::take(&mut job.chain);
        let fingerprint = compute_snapshot_fingerprint(&rpid, &job.target, &chain);
        let mut mat: Option<Materialized> = None;
        for (_, _, manifest) in chain.into_iter().rev() {
            let Ok(next) = manifest.materialize(mat.as_ref()) else {
                job.after.fail(SyncOnlineBrowseFail::ChainBroken);
                return;
            };
            if next.archive().len() > MAX_MATERIALIZED_ROWS {
                job.after.fail(SyncOnlineBrowseFail::TooLarge);
                return;
            }
            mat = Some(next);
        }
        let Some(materialized) = mat else {
            job.after.fail(SyncOnlineBrowseFail::ChainBroken);
            return;
        };
        let target = job.target.clone();
        match job.after {
            WalkAfter::Inspect(done) => {
                let binding_nonce = self.vaults[index].binding_nonce.clone();
                let engine = self.vaults[index].driver.as_ref().expect("driver").engine();
                let snapshot =
                    build_snapshot_data(binding_nonce, engine, &materialized, &fingerprint);
                self.vaults[index].online_history_cache.put_materialized(
                    target,
                    materialized,
                    fingerprint,
                );
                let _ = done.send(Ok(snapshot));
            }
            WalkAfter::ReadBlob { archive_path, done } => {
                let row = materialized.archive().get(&archive_path).map(|r| {
                    (
                        r.blob.clone(),
                        r.size,
                        r.ident.as_ref().map(|i| i.as_str().to_owned()),
                    )
                });
                let fp = fingerprint.clone();
                self.vaults[index].online_history_cache.put_materialized(
                    target,
                    materialized,
                    fingerprint,
                );
                match row {
                    Some((blob_key, plain_size, ident)) => {
                        self.finish_read_blob_row(
                            ctx,
                            index,
                            &archive_path,
                            blob_key,
                            plain_size,
                            ident,
                            fp,
                            done,
                        );
                    }
                    None => {
                        let _ = done.send(Err(SyncOnlineBrowseFail::NotFound));
                    }
                }
            }
        }
    }

    fn complete_from_cache(&mut self, ctx: BrowseContext, index: usize, job: WalkJob) {
        match job.after {
            WalkAfter::Inspect(done) => {
                let vault = &mut self.vaults[index];
                let binding_nonce = vault.binding_nonce.clone();
                if let Some((mat, fp)) = vault.online_history_cache.get_materialized(&job.target) {
                    let engine = vault.driver.as_ref().expect("driver").engine();
                    let snapshot = build_snapshot_data(binding_nonce, engine, mat, fp);
                    let _ = done.send(Ok(snapshot));
                } else {
                    let _ = done.send(Err(SyncOnlineBrowseFail::ChainBroken));
                }
            }
            WalkAfter::ReadBlob { archive_path, done } => {
                let found = self.vaults[index]
                    .online_history_cache
                    .get_materialized(&job.target)
                    .and_then(|(mat, fp)| {
                        let row = mat.archive().get(&archive_path)?;
                        Some((
                            row.blob.clone(),
                            row.size,
                            row.ident.as_ref().map(|i| i.as_str().to_owned()),
                            fp.to_owned(),
                        ))
                    });
                match found {
                    Some((blob_key, plain_size, ident, fp)) => {
                        self.finish_read_blob_row(
                            ctx,
                            index,
                            &archive_path,
                            blob_key,
                            plain_size,
                            ident,
                            fp,
                            done,
                        );
                    }
                    None => {
                        let _ = done.send(Err(SyncOnlineBrowseFail::NotFound));
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_read_blob_row(
        &mut self,
        ctx: BrowseContext,
        index: usize,
        archive_path: &str,
        blob_key: Key,
        plain_size: u64,
        ident: Option<String>,
        snapshot_fingerprint: String,
        done: Sender<Result<OnlineBlobData, SyncOnlineBrowseFail>>,
    ) {
        if plain_size > MAX_ONLINE_TEXT_BYTES as u64 {
            let _ = done.send(Err(SyncOnlineBrowseFail::TooLarge));
            return;
        }
        let blob_id = blob_key.as_str().to_owned();
        let file_fingerprint =
            compute_file_fingerprint(&snapshot_fingerprint, archive_path, &blob_id);
        if let Some(cached) = self.vaults[index].online_history_cache.get_blob(&blob_id)
            && cached.len() as u64 == plain_size
        {
            if std::str::from_utf8(&cached).is_err() {
                let _ = done.send(Err(SyncOnlineBrowseFail::BinaryOrInvalidUtf8));
                return;
            }
            let _ = done.send(Ok(OnlineBlobData {
                raw_bytes: cached,
                blob_id,
                snapshot_fingerprint: file_fingerprint,
                ident,
            }));
            return;
        }
        let admitted_bytes = plain_size
            .saturating_add(BLOB_OVERHEAD_BYTES)
            .min(MAX_BROWSE_BLOB_SEALED as u64);
        let (index, reply) = match self.execute_browse_get(
            &ctx,
            index,
            &blob_key,
            admitted_bytes,
            MAX_BROWSE_BLOB_SEALED,
        ) {
            RemoteGetOut::Reply(i, r) => (i, r),
            RemoteGetOut::Fail(f) => {
                let _ = done.send(Err(f));
                return;
            }
            RemoteGetOut::Aborted => {
                let _ = done.send(Err(SyncOnlineBrowseFail::Superseded));
                return;
            }
        };
        let at = self.now();
        match reply {
            Ok(Reply::Object { body, .. }) => {
                let opened = self.vaults[index]
                    .driver
                    .as_ref()
                    .expect("driver")
                    .engine()
                    .open_history_blob_capped(
                        &blob_key,
                        body.bytes(),
                        plain_size,
                        MAX_ONLINE_TEXT_BYTES,
                    );
                match opened {
                    Ok(opened) => {
                        if std::str::from_utf8(&opened.content).is_err() {
                            let _ = done.send(Err(SyncOnlineBrowseFail::BinaryOrInvalidUtf8));
                            return;
                        }
                        self.vaults[index]
                            .online_history_cache
                            .put_blob(blob_id.clone(), Zeroizing::new(opened.content.to_vec()));
                        let _ = done.send(Ok(OnlineBlobData {
                            raw_bytes: opened.content,
                            blob_id,
                            snapshot_fingerprint: file_fingerprint,
                            ident,
                        }));
                    }
                    Err(_) => {
                        let _ = done.send(Err(SyncOnlineBrowseFail::ChainBroken));
                    }
                }
            }
            Ok(_) => {
                let _ = done.send(Err(SyncOnlineBrowseFail::ChainBroken));
            }
            Err(fault) => match self.handle_browse_fault(index, blob_key, at, fault, true) {
                RemoteManifestOut::Fail(f) => {
                    let _ = done.send(Err(f));
                }
                RemoteManifestOut::Aborted => {
                    let _ = done.send(Err(SyncOnlineBrowseFail::Superseded));
                }
                RemoteManifestOut::Ok(_, _) => {}
            },
        }
    }
}

fn build_snapshot_data(
    binding_nonce: String,
    engine: &kalem_sync_engine::engine::Engine,
    mat: &Materialized,
    fingerprint: &str,
) -> OnlineSnapshotData {
    let own_device = engine.history_own_device();
    let mut files = BTreeMap::new();
    for (path, row) in mat.archive() {
        files.insert(
            path.clone(),
            ArchiveEntrySummary {
                size: row.size,
                ident: row.ident.as_ref().map(|i| i.as_str().to_owned()),
                blob_available: engine.history_archive_has_blob(&row.blob),
            },
        );
    }
    let mut omitted = Vec::new();
    let mut omitted_truncated = false;
    for (path, why) in &mat.coverage().omitted {
        if omitted.len() >= MAX_SNAPSHOT_OMITTED {
            omitted_truncated = true;
            break;
        }
        omitted.push(SyncOnlineHistoryOmitted {
            path: path.clone(),
            reason: map_omission(*why),
        });
    }
    let meta = mat.meta();
    let dev = meta.key.device();
    OnlineSnapshotData {
        binding_nonce,
        device: dev.as_str().to_owned(),
        device_tag: device_tag(dev),
        is_this_device: dev == own_device,
        counter: meta.key.counter(),
        time: meta.time,
        reason: meta.reason.clone(),
        title: meta.title.clone(),
        snapshot_fingerprint: fingerprint.to_owned(),
        files,
        omitted,
        omitted_truncated,
        file_max: mat.coverage().file_max,
        unknown_count: u32::try_from(mat.coverage().unknown.len()).unwrap_or(u32::MAX),
    }
}
