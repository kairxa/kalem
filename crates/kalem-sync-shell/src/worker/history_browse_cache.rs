use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Instant;

use kalem_core::project::Shared;
use kalem_core::project::history::ArchiveEntrySummary;
use kalem_core::sync_model::{
    SyncHistoryExclusionReason, SyncHistoryInventoryFreshness, SyncOnlineBrowseFail,
    SyncOnlineHistoryEntry, SyncOnlineHistoryEntryStatus, SyncOnlineHistoryListResult,
    SyncOnlineHistoryOmitted,
};
use kalem_sync_engine::crypto::secret::Zeroizing;
use kalem_sync_engine::engine::status::HistoryInventoryFreshness;
use kalem_sync_engine::engine::{DeviceHeadHealth, HistoryRowInfo};
use kalem_sync_engine::hist::{HistoryKey, Manifest, ManifestMeta, Materialized, Omission};
use kalem_sync_engine::hosted::StopKind;
use kalem_sync_engine::model::DeviceId;

use super::CancelFlag;

pub const DEFAULT_PAGE_SIZE: u32 = 25;
pub const MAX_PAGE_SIZE: u32 = 25;
pub(super) const MAX_LIVE_CURSORS: usize = 4;
const MAX_CACHE_BYTES: usize = 16 * 1024 * 1024;
const MAX_CACHE_HEADERS: usize = 128;
const MAX_CACHE_MATERIALIZED: usize = 2;
const MAX_CACHE_BLOBS: usize = 12;

pub struct BrowseContext {
    pub shared: Arc<Shared>,
    pub binding_nonce: String,
    pub account_epoch: u64,
    pub cancel: CancelFlag,
    pub deadline: Instant,
}

pub struct OnlineSnapshotData {
    pub binding_nonce: String,
    pub device: String,
    pub device_tag: String,
    pub is_this_device: bool,
    pub counter: u64,
    pub time: u64,
    pub reason: String,
    pub title: Option<String>,
    pub snapshot_fingerprint: String,
    pub files: BTreeMap<String, ArchiveEntrySummary>,
    pub omitted: Vec<SyncOnlineHistoryOmitted>,
    pub omitted_truncated: bool,
    pub file_max: u64,
    pub unknown_count: u32,
}

pub struct OnlineBlobData {
    pub raw_bytes: Zeroizing<Vec<u8>>,
    pub blob_id: String,
    pub snapshot_fingerprint: String,
    pub ident: Option<String>,
}

pub enum HistoryBrowseOp {
    List {
        cursor: Option<String>,
        limit: u32,
        device: Option<String>,
        done: Sender<SyncOnlineHistoryListResult>,
    },
    Inspect {
        device: String,
        counter: u64,
        done: Sender<Result<OnlineSnapshotData, SyncOnlineBrowseFail>>,
    },
    ReadBlob {
        device: String,
        counter: u64,
        archive_path: String,
        done: Sender<Result<OnlineBlobData, SyncOnlineBrowseFail>>,
    },
}

pub struct HistoryBrowseReq {
    pub ctx: BrowseContext,
    pub op: HistoryBrowseOp,
}

#[must_use]
pub(crate) fn device_tag(device: &DeviceId) -> String {
    const ALPHABET: &[u8; 16] = b"GHJKLMNPQRSTVWXY";
    let mut hasher = blake3::Hasher::new_derive_key("kalem-online-history-device-tag-v1");
    hasher.update(device.as_str().as_bytes());
    let digest = hasher.finalize();
    let bytes = digest.as_bytes();
    let mut out = String::with_capacity(4);
    for &b in &bytes[..4] {
        out.push(ALPHABET[(b & 0x0F) as usize] as char);
    }
    out
}

struct CachedHeader {
    meta: ManifestMeta,
    bytes: usize,
    touched: u64,
}

pub(super) struct CachedMaterialized {
    pub(super) materialized: Materialized,
    pub(super) fingerprint: String,
    bytes: usize,
    touched: u64,
}

struct CachedBlob {
    bytes: Zeroizing<Vec<u8>>,
    touched: u64,
}

#[derive(Default)]
pub(super) struct OnlineHistoryCache {
    generation: u64,
    total_bytes: usize,
    touch: u64,
    headers: BTreeMap<HistoryKey, CachedHeader>,
    pub(super) materialized: BTreeMap<HistoryKey, CachedMaterialized>,
    blobs: BTreeMap<String, CachedBlob>,
}

impl OnlineHistoryCache {
    pub(super) fn clear(&mut self) {
        self.total_bytes = 0;
        self.headers.clear();
        self.materialized.clear();
        self.blobs.clear();
    }

    pub(super) fn sync_generation(&mut self, generation: u64) {
        if self.generation != generation {
            self.clear();
            self.generation = generation;
        }
    }

    fn next_touch(&mut self) -> u64 {
        self.touch = self.touch.wrapping_add(1);
        self.touch
    }

    pub(super) fn get_header(&mut self, key: &HistoryKey) -> Option<ManifestMeta> {
        let touch = self.next_touch();
        let entry = self.headers.get_mut(key)?;
        entry.touched = touch;
        Some(entry.meta.clone())
    }

    pub(super) fn put_header(&mut self, key: HistoryKey, meta: ManifestMeta) {
        let bytes = 256usize
            .saturating_add(meta.reason.len())
            .saturating_add(meta.title.as_ref().map_or(0, String::len));
        if let Some(old) = self.headers.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
        }
        while self.headers.len() >= MAX_CACHE_HEADERS && self.evict_oldest_header() {}
        self.evict_until_fits(bytes);
        if self.total_bytes.saturating_add(bytes) <= MAX_CACHE_BYTES {
            let touched = self.next_touch();
            self.total_bytes = self.total_bytes.saturating_add(bytes);
            self.headers.insert(
                key,
                CachedHeader {
                    meta,
                    bytes,
                    touched,
                },
            );
        }
    }

    pub(super) fn get_materialized(&mut self, key: &HistoryKey) -> Option<(&Materialized, &str)> {
        let touch = self.next_touch();
        let entry = self.materialized.get_mut(key)?;
        entry.touched = touch;
        Some((&entry.materialized, entry.fingerprint.as_str()))
    }

    pub(super) fn put_materialized(
        &mut self,
        key: HistoryKey,
        materialized: Materialized,
        fingerprint: String,
    ) {
        let bytes = estimate_materialized_bytes(&materialized);
        if bytes > MAX_CACHE_BYTES {
            return;
        }
        if let Some(old) = self.materialized.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
        }
        while self.materialized.len() >= MAX_CACHE_MATERIALIZED && self.evict_oldest_materialized()
        {
        }
        self.evict_until_fits(bytes);
        if self.total_bytes.saturating_add(bytes) <= MAX_CACHE_BYTES {
            let touched = self.next_touch();
            self.total_bytes = self.total_bytes.saturating_add(bytes);
            self.materialized.insert(
                key,
                CachedMaterialized {
                    materialized,
                    fingerprint,
                    bytes,
                    touched,
                },
            );
        }
    }

    pub(super) fn get_blob(&mut self, blob_id: &str) -> Option<Zeroizing<Vec<u8>>> {
        let touch = self.next_touch();
        let entry = self.blobs.get_mut(blob_id)?;
        entry.touched = touch;
        Some(Zeroizing::new(entry.bytes.to_vec()))
    }

    pub(super) fn put_blob(&mut self, blob_id: String, bytes: Zeroizing<Vec<u8>>) {
        let len = bytes.len();
        if len > MAX_CACHE_BYTES {
            return;
        }
        if let Some(old) = self.blobs.remove(&blob_id) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes.len());
        }
        while self.blobs.len() >= MAX_CACHE_BLOBS && self.evict_oldest_blob() {}
        self.evict_until_fits(len);
        if self.total_bytes.saturating_add(len) <= MAX_CACHE_BYTES {
            let touched = self.next_touch();
            self.total_bytes = self.total_bytes.saturating_add(len);
            self.blobs.insert(blob_id, CachedBlob { bytes, touched });
        }
    }

    fn evict_until_fits(&mut self, needed: usize) {
        while self.total_bytes.saturating_add(needed) > MAX_CACHE_BYTES {
            let h = self.headers.values().map(|v| v.touched).min();
            let m = self.materialized.values().map(|v| v.touched).min();
            let b = self.blobs.values().map(|v| v.touched).min();
            match (h, m, b) {
                (None, None, None) => break,
                (Some(ht), mt, bt) if mt.is_none_or(|t| ht <= t) && bt.is_none_or(|t| ht <= t) => {
                    self.evict_oldest_header();
                }
                (_, Some(mt), bt) if bt.is_none_or(|t| mt <= t) => {
                    self.evict_oldest_materialized();
                }
                _ => {
                    self.evict_oldest_blob();
                }
            }
        }
    }

    fn evict_oldest_header(&mut self) -> bool {
        let Some(key) = self
            .headers
            .iter()
            .min_by_key(|(_, v)| v.touched)
            .map(|(k, _)| k.clone())
        else {
            return false;
        };
        if let Some(old) = self.headers.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
            return true;
        }
        false
    }

    fn evict_oldest_materialized(&mut self) -> bool {
        let Some(key) = self
            .materialized
            .iter()
            .min_by_key(|(_, v)| v.touched)
            .map(|(k, _)| k.clone())
        else {
            return false;
        };
        if let Some(old) = self.materialized.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
            return true;
        }
        false
    }

    fn evict_oldest_blob(&mut self) -> bool {
        let Some(key) = self
            .blobs
            .iter()
            .min_by_key(|(_, v)| v.touched)
            .map(|(k, _)| k.clone())
        else {
            return false;
        };
        if let Some(old) = self.blobs.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes.len());
            return true;
        }
        false
    }
}

fn estimate_materialized_bytes(mat: &Materialized) -> usize {
    let mut bytes = 2048usize;
    for (path, row) in mat.archive() {
        bytes = bytes
            .saturating_add(path.len())
            .saturating_add(row.blob.as_str().len())
            .saturating_add(row.live_key.as_ref().map_or(0, |k| k.as_str().len()))
            .saturating_add(row.ident.as_ref().map_or(0, |i| i.as_str().len()))
            .saturating_add(160);
    }
    bytes = bytes.saturating_add(mat.witnesses().len().saturating_mul(96));
    for path in mat.coverage().omitted.keys() {
        bytes = bytes.saturating_add(path.len()).saturating_add(88);
    }
    for path in &mat.coverage().unknown {
        bytes = bytes.saturating_add(path.len()).saturating_add(64);
    }
    bytes
}

#[derive(Clone)]
pub(super) struct FrontierEntry {
    pub(super) counter: u64,
    pub(super) size: u64,
    pub(super) meta: Option<ManifestMeta>,
    pub(super) status: SyncOnlineHistoryEntryStatus,
    pub(super) failed_this_cycle: bool,
}

#[derive(Clone)]
pub(super) struct BrowseCursor {
    pub(super) id: String,
    pub(super) account_epoch: u64,
    pub(super) binding_nonce: String,
    pub(super) cursor_reset_gen: u64,
    pub(super) device_filter: Option<DeviceId>,
    pub(super) opened: BTreeMap<DeviceId, FrontierEntry>,
    pub(super) pending: VecDeque<DeviceId>,
    pub(super) deferred_failed: VecDeque<DeviceId>,
    pub(super) exhausted: BTreeSet<DeviceId>,
    pub(super) touched: u64,
}

#[derive(Default)]
pub(super) struct BrowseCursorStore {
    cursors: BTreeMap<String, BrowseCursor>,
    touch: u64,
}

impl BrowseCursorStore {
    pub(super) fn clear(&mut self) {
        self.cursors.clear();
    }

    pub(super) fn take_matching(
        &mut self,
        id: &str,
        account_epoch: u64,
        binding_nonce: &str,
        cursor_reset_gen: u64,
        device_filter: &Option<DeviceId>,
    ) -> Option<BrowseCursor> {
        let cur = self.cursors.get(id)?;
        let matches = cur.account_epoch == account_epoch
            && cur.binding_nonce == binding_nonce
            && cur.cursor_reset_gen == cursor_reset_gen
            && &cur.device_filter == device_filter;
        matches.then(|| cur.clone())
    }

    pub(super) fn save(&mut self, mut cursor: BrowseCursor) -> String {
        self.touch = self.touch.wrapping_add(1);
        cursor.touched = self.touch;
        let id = cursor.id.clone();
        self.cursors.insert(id.clone(), cursor);
        while self.cursors.len() > MAX_LIVE_CURSORS {
            let Some(oldest) = self
                .cursors
                .iter()
                .min_by_key(|(_, c)| c.touched)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.cursors.remove(&oldest);
        }
        id
    }
}

pub(super) fn fail_req(req: HistoryBrowseReq, reason: SyncOnlineBrowseFail) {
    match req.op {
        HistoryBrowseOp::List { done, .. } => {
            let _ = done.send(SyncOnlineHistoryListResult::Fail { reason });
        }
        HistoryBrowseOp::Inspect { done, .. } => {
            let _ = done.send(Err(reason));
        }
        HistoryBrowseOp::ReadBlob { done, .. } => {
            let _ = done.send(Err(reason));
        }
    }
}

pub(super) fn map_stop(kind: StopKind) -> SyncOnlineBrowseFail {
    match kind {
        StopKind::Unauthorized => SyncOnlineBrowseFail::StoppedUnauthorized,
        StopKind::ClientTooOld => SyncOnlineBrowseFail::StoppedClientTooOld,
        StopKind::Held => SyncOnlineBrowseFail::StoppedHeld,
        StopKind::ReadOnly => SyncOnlineBrowseFail::Offline,
    }
}

pub(super) fn map_omission(o: Omission) -> SyncHistoryExclusionReason {
    match o {
        Omission::TooLarge => SyncHistoryExclusionReason::TooLarge,
        Omission::Excluded => SyncHistoryExclusionReason::Excluded,
        Omission::Unsupported => SyncHistoryExclusionReason::Unsupported,
    }
}

pub(super) fn compute_snapshot_fingerprint(
    rpid: &str,
    target: &HistoryKey,
    chain: &[(HistoryKey, HistoryRowInfo, Manifest)],
) -> String {
    let mut hasher = blake3::Hasher::new_derive_key("kalem-online-snapshot-fingerprint-v1");
    hasher.update(&(rpid.len() as u64).to_be_bytes());
    hasher.update(rpid.as_bytes());
    hasher.update(target.wire_key().as_bytes());
    for (key, row, _) in chain {
        let wire = key.wire_key();
        hasher.update(&(wire.len() as u64).to_be_bytes());
        hasher.update(wire.as_bytes());
        let ver = row.version.as_str();
        hasher.update(&(ver.len() as u64).to_be_bytes());
        hasher.update(ver.as_bytes());
        hasher.update(&row.hash);
    }
    hasher.finalize().to_hex().to_string()
}

pub(super) fn compute_file_fingerprint(
    snapshot_fp: &str,
    archive_path: &str,
    blob_id: &str,
) -> String {
    let mut hasher = blake3::Hasher::new_derive_key("kalem-online-file-fingerprint-v1");
    hasher.update(&(snapshot_fp.len() as u64).to_be_bytes());
    hasher.update(snapshot_fp.as_bytes());
    hasher.update(&(archive_path.len() as u64).to_be_bytes());
    hasher.update(archive_path.as_bytes());
    hasher.update(&(blob_id.len() as u64).to_be_bytes());
    hasher.update(blob_id.as_bytes());
    hasher.finalize().to_hex().to_string()
}

pub(super) fn entry_status_from_fail(fail: SyncOnlineBrowseFail) -> SyncOnlineHistoryEntryStatus {
    match fail {
        SyncOnlineBrowseFail::RateLimited => SyncOnlineHistoryEntryStatus::RateLimited,
        SyncOnlineBrowseFail::NeedsUpdate => SyncOnlineHistoryEntryStatus::NeedsUpdate,
        SyncOnlineBrowseFail::TooLarge => SyncOnlineHistoryEntryStatus::Oversize,
        SyncOnlineBrowseFail::StaleInventory => SyncOnlineHistoryEntryStatus::StaleInventory,
        SyncOnlineBrowseFail::Offline
        | SyncOnlineBrowseFail::StoppedUnauthorized
        | SyncOnlineBrowseFail::StoppedClientTooOld
        | SyncOnlineBrowseFail::StoppedHeld => SyncOnlineHistoryEntryStatus::Offline,
        _ => SyncOnlineHistoryEntryStatus::Unreadable,
    }
}

pub(super) fn entry_from_meta(
    meta: &ManifestMeta,
    own_device: &DeviceId,
    size: u64,
) -> SyncOnlineHistoryEntry {
    let dev = meta.key.device();
    SyncOnlineHistoryEntry {
        device: dev.as_str().to_owned(),
        device_tag: device_tag(dev),
        is_this_device: dev == own_device,
        counter: meta.key.counter(),
        status: SyncOnlineHistoryEntryStatus::Ready,
        time: Some(meta.time),
        reason: Some(meta.reason.clone()),
        title: meta.title.clone(),
        full: Some(meta.full),
        size,
    }
}

pub(super) fn entry_from_failed(
    device: &DeviceId,
    own_device: &DeviceId,
    frontier: &FrontierEntry,
) -> SyncOnlineHistoryEntry {
    SyncOnlineHistoryEntry {
        device: device.as_str().to_owned(),
        device_tag: device_tag(device),
        is_this_device: device == own_device,
        counter: frontier.counter,
        status: frontier.status,
        time: None,
        reason: None,
        title: None,
        full: None,
        size: frontier.size,
    }
}

pub(super) fn best_ready_device(opened: &BTreeMap<DeviceId, FrontierEntry>) -> Option<DeviceId> {
    opened
        .iter()
        .filter_map(|(dev, f)| {
            if f.status == SyncOnlineHistoryEntryStatus::Ready {
                f.meta.as_ref().map(|m| (dev, m.time, f.counter))
            } else {
                None
            }
        })
        .max_by(|(da, ta, ca), (db, tb, cb)| {
            ta.cmp(tb).then_with(|| ca.cmp(cb)).then_with(|| db.cmp(da))
        })
        .map(|(dev, _, _)| dev.clone())
}

pub(super) fn build_initial_cursor(
    ctx: &BrowseContext,
    cursor_reset_gen: u64,
    device_filter: Option<DeviceId>,
    own_device: &DeviceId,
    devices: Vec<(DeviceId, u64, u64, DeviceHeadHealth)>,
) -> BrowseCursor {
    let mut pending = VecDeque::new();
    let mut others = Vec::new();
    for (dev, count, _, _) in devices {
        if count == 0 || device_filter.as_ref().is_some_and(|f| f != &dev) {
            continue;
        }
        if &dev == own_device {
            pending.push_front(dev);
        } else {
            others.push(dev);
        }
    }
    for dev in others {
        pending.push_back(dev);
    }
    BrowseCursor {
        id: format!("c{:032x}", rand::random::<u128>()),
        account_epoch: ctx.account_epoch,
        binding_nonce: ctx.binding_nonce.clone(),
        cursor_reset_gen,
        device_filter,
        opened: BTreeMap::new(),
        pending,
        deferred_failed: VecDeque::new(),
        exhausted: BTreeSet::new(),
        touched: 0,
    }
}

pub(super) fn pick_next_open_device(
    job: &mut super::history_browse::ListJob,
) -> Option<(DeviceId, bool)> {
    use super::history_browse::{MAX_LIST_FETCHES, RESERVED_PENDING_FETCHES};
    let reserved_for_pending = RESERVED_PENDING_FETCHES.min(job.cursor_state.pending.len());
    let non_pending_limit = MAX_LIST_FETCHES.saturating_sub(reserved_for_pending);
    if job.pending_fetches_used < RESERVED_PENDING_FETCHES
        && let Some(dev) = job.cursor_state.pending.pop_front()
    {
        return Some((dev, true));
    }
    if job.fetches_used < non_pending_limit
        && let Some(dev) = job
            .cursor_state
            .opened
            .iter()
            .find(|(_, f)| {
                f.meta.is_none()
                    && !f.failed_this_cycle
                    && f.status == SyncOnlineHistoryEntryStatus::Deferred
            })
            .map(|(d, _)| d.clone())
    {
        return Some((dev, false));
    }
    if let Some(dev) = job.cursor_state.pending.pop_front() {
        if job.fetches_used < MAX_LIST_FETCHES {
            return Some((dev, true));
        }
        job.cursor_state.pending.push_front(dev);
    }
    if job.fetches_used < MAX_LIST_FETCHES {
        while let Some(dev) = job.cursor_state.deferred_failed.pop_front() {
            if job
                .cursor_state
                .opened
                .get(&dev)
                .is_some_and(|f| f.meta.is_none() && !f.failed_this_cycle)
            {
                return Some((dev, false));
            }
        }
    }
    None
}

pub(super) fn set_ready_frontier(
    cursor: &mut BrowseCursor,
    dev: DeviceId,
    counter: u64,
    size: u64,
    meta: ManifestMeta,
) {
    cursor.opened.insert(
        dev,
        FrontierEntry {
            counter,
            size,
            meta: Some(meta),
            status: SyncOnlineHistoryEntryStatus::Ready,
            failed_this_cycle: false,
        },
    );
}

pub(super) fn set_failed_frontier(
    cursor: &mut BrowseCursor,
    dev: DeviceId,
    counter: u64,
    size: u64,
    status: SyncOnlineHistoryEntryStatus,
) {
    cursor.opened.insert(
        dev.clone(),
        FrontierEntry {
            counter,
            size,
            meta: None,
            status,
            failed_this_cycle: true,
        },
    );
    cursor.deferred_failed.push_back(dev);
}

pub(super) fn map_freshness(freshness: HistoryInventoryFreshness) -> SyncHistoryInventoryFreshness {
    match freshness {
        HistoryInventoryFreshness::Unknown => SyncHistoryInventoryFreshness::Unknown,
        HistoryInventoryFreshness::None => SyncHistoryInventoryFreshness::None,
        HistoryInventoryFreshness::Cached => SyncHistoryInventoryFreshness::Cached,
        HistoryInventoryFreshness::Complete => SyncHistoryInventoryFreshness::Complete,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::worker::history_browse::{ListJob, MAX_LIST_FETCHES, RESERVED_PENDING_FETCHES};
    use crate::worker_tests::book;

    #[test]
    fn pending_devices_reserved_slots_prevent_starvation_with_16_failing_frontiers() {
        let (_dir, _root, project, _) = book("Reservation");
        let ctx = BrowseContext {
            shared: project.shared(),
            binding_nonce: "nonce".to_owned(),
            account_epoch: 1,
            cancel: CancelFlag::new(),
            deadline: Instant::now() + Duration::from_secs(10),
        };
        let own = DeviceId::parse("ownaaaaa").unwrap();
        let mut devices = Vec::new();
        for i in 0..10u8 {
            let c = (b'a' + i) as char;
            let dev = DeviceId::parse(&format!("pendaaa{c}")).unwrap();
            devices.push((dev, 1, 100, DeviceHeadHealth::Ok));
        }
        let mut cursor = build_initial_cursor(&ctx, 1, None, &own, devices);
        for i in 0..16u8 {
            let c = (b'a' + i) as char;
            let dev = DeviceId::parse(&format!("failaaa{c}")).unwrap();
            set_failed_frontier(
                &mut cursor,
                dev,
                1,
                100,
                SyncOnlineHistoryEntryStatus::Offline,
            );
        }
        for entry in cursor.opened.values_mut() {
            entry.failed_this_cycle = false;
        }
        let (tx, _rx) = mpsc::channel();
        let mut job = ListJob {
            cursor_state: cursor,
            limit: 25,
            fetches_used: 0,
            pending_fetches_used: 0,
            emitted: Vec::new(),
            refill_device: None,
            done: tx,
        };
        let mut picked_pending = 0usize;
        let mut picked_retry = 0usize;
        while job.fetches_used < MAX_LIST_FETCHES {
            let Some((dev, is_pending)) = pick_next_open_device(&mut job) else {
                break;
            };
            job.fetches_used += 1;
            if is_pending {
                job.pending_fetches_used += 1;
                picked_pending += 1;
                assert!(dev.as_str().starts_with("pend"));
            } else {
                picked_retry += 1;
                assert!(dev.as_str().starts_with("fail"));
                set_failed_frontier(
                    &mut job.cursor_state,
                    dev,
                    1,
                    100,
                    SyncOnlineHistoryEntryStatus::Offline,
                );
            }
        }
        assert!(picked_pending >= RESERVED_PENDING_FETCHES);
        assert_eq!(picked_pending + picked_retry, MAX_LIST_FETCHES);
    }
}
