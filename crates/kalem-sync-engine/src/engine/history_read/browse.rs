use std::collections::BTreeMap;

use super::*;
use crate::crypto::ids::decode_id;
use crate::hosted::{BudgetScope, StopKind};
use crate::remote::BudgetWait;
use crate::vault::{OpenedBlob, open_blob_capped};

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct HistoryRowInfo {
    pub version: Version,
    pub hash: [u8; 32],
    pub size: u64,
    pub segment_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowseAdmit {
    Ready,
    Stopped(StopKind),
    RateLimited,
    KeyHeld,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceHeadHealth {
    Ok,
    Contradicted,
    Regressed,
    ForeignScope,
    NeedsUpdate,
    Damaged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryBrowseOpenError {
    MissingRow,
    RowMismatch,
    Newer,
    Invalid,
}

impl Engine {
    pub(in crate::engine) fn bump_history_inventory(&mut self, removed_or_epoch: bool) {
        self.history_read.inventory_gen = self.history_read.inventory_gen.wrapping_add(1);
        if removed_or_epoch {
            self.history_read.cursor_reset_gen = self.history_read.cursor_reset_gen.wrapping_add(1);
        }
    }

    #[must_use]
    pub fn history_inventory_gen(&self) -> u64 {
        self.history_read.inventory_gen
    }

    #[must_use]
    pub fn history_cursor_reset_gen(&self) -> u64 {
        self.history_read.cursor_reset_gen
    }

    #[must_use]
    pub fn history_own_device(&self) -> &DeviceId {
        &self.state.device
    }

    #[must_use]
    pub fn history_rpid(&self) -> &str {
        &self.keys.rpid
    }

    #[must_use]
    pub fn history_row_count(&self) -> u64 {
        self.state.history.rows.len() as u64
    }

    #[must_use]
    pub fn history_inventory_overflow(&self) -> bool {
        self.state.history.inventory_overflow
    }

    #[must_use]
    pub fn history_archive_has_blob(&self, blob: &Key) -> bool {
        decode_id(blob.id()).is_some_and(|id| self.state.history.archive_rows.contains(&id))
    }

    #[must_use]
    pub fn history_row_info(&self, key: &HistoryKey) -> Option<HistoryRowInfo> {
        let row = self.state.history.rows.get(key)?;
        Some(HistoryRowInfo {
            version: row.version.clone(),
            hash: row.hash,
            size: row.size,
            segment_id: row.segment_id(key),
        })
    }

    #[must_use]
    pub fn history_key_for(&self, device: &DeviceId, counter: u64) -> Option<HistoryKey> {
        if !(1..=crate::hist::MAX_COUNTER).contains(&counter) {
            return None;
        }
        HistoryKey::parse(&format!("h/{}/{counter:013}", device.as_str()))
    }

    #[must_use]
    pub fn history_prev_key_for_device(
        &self,
        device: &DeviceId,
        before_counter: Option<u64>,
    ) -> Option<HistoryKey> {
        let found = match before_counter {
            Some(counter) => {
                let bound = self.history_key_for(device, counter)?;
                self.state.history.rows.range(..bound).next_back()
            }
            None => {
                let end = self.history_key_for(device, crate::hist::MAX_COUNTER)?;
                self.state.history.rows.range(..=end).next_back()
            }
        };
        let (key, _) = found?;
        (key.device() == device).then(|| key.clone())
    }

    #[must_use]
    pub fn history_device_health(&self, device: &DeviceId) -> DeviceHeadHealth {
        if self
            .state
            .history
            .heads
            .get(device)
            .is_some_and(|head| head.evidence.scope != self.keys.rpid)
        {
            return DeviceHeadHealth::ForeignScope;
        }
        if self.history_read.needs_update.contains_key(device) {
            return DeviceHeadHealth::NeedsUpdate;
        }
        if let Some(kind) = self.history_read.blocked.get(device) {
            return match kind {
                BlockedHead::ForeignScope => DeviceHeadHealth::ForeignScope,
                BlockedHead::Contradiction => DeviceHeadHealth::Contradicted,
                BlockedHead::Regression => DeviceHeadHealth::Regressed,
                BlockedHead::Unreadable => DeviceHeadHealth::Damaged,
            };
        }
        if let Some(record) = self.state.history.damaged_backoff.get(device) {
            return match record.kind {
                BlockedHead::ForeignScope => DeviceHeadHealth::ForeignScope,
                BlockedHead::Contradiction => DeviceHeadHealth::Contradicted,
                BlockedHead::Regression => DeviceHeadHealth::Regressed,
                BlockedHead::Unreadable => DeviceHeadHealth::Damaged,
            };
        }
        DeviceHeadHealth::Ok
    }

    #[must_use]
    pub fn history_devices(&self) -> Vec<(DeviceId, u64, u64, DeviceHeadHealth)> {
        let mut counts: BTreeMap<DeviceId, (u64, u64)> = BTreeMap::new();
        for key in self.state.history.rows.keys() {
            counts
                .entry(key.device().clone())
                .and_modify(|(count, max_counter)| {
                    *count = count.saturating_add(1);
                    *max_counter = (*max_counter).max(key.counter());
                })
                .or_insert((1, key.counter()));
        }
        counts
            .into_iter()
            .map(|(device, (count, max_counter))| {
                let health = self.history_device_health(&device);
                (device, count, max_counter, health)
            })
            .collect()
    }

    pub fn open_history_manifest_bounded(
        &self,
        key: &HistoryKey,
        bytes: &[u8],
        max_inflated_bytes: usize,
    ) -> Result<(Manifest, usize), HistoryBrowseOpenError> {
        let Some(row) = self.state.history.rows.get(key) else {
            return Err(HistoryBrowseOpenError::MissingRow);
        };
        if bytes.len() as u64 != row.size || Sha256::digest(bytes).as_slice() != row.hash {
            return Err(HistoryBrowseOpenError::RowMismatch);
        }
        Manifest::open_bounded(&self.keys, key, bytes, max_inflated_bytes).map_err(
            |err| match err {
                Refusal::Newer => HistoryBrowseOpenError::Newer,
                Refusal::Invalid => HistoryBrowseOpenError::Invalid,
            },
        )
    }

    pub fn open_history_blob_capped(
        &self,
        key: &Key,
        object: &[u8],
        expected_plain_size: u64,
        max_plain_bytes: usize,
    ) -> Result<OpenedBlob, Refusal> {
        open_blob_capped(
            &self.keys,
            key,
            object,
            expected_plain_size,
            max_plain_bytes,
        )
    }

    #[must_use]
    pub fn history_browse_admit(
        &self,
        now: Millis,
        gov: &Governor,
        key: &Key,
        sealed_bytes: u64,
    ) -> BrowseAdmit {
        if let Some(stop) = gov.stopped() {
            match stop {
                StopKind::ReadOnly => {}
                other => return BrowseAdmit::Stopped(other),
            }
        }
        if self
            .budget_hold(now, gov, &budget::BudgetSend::read(key))
            .is_some()
        {
            return BrowseAdmit::KeyHeld;
        }
        if !gov.admits(now, Lane::Reads) || gov.history_read_wait(now, sealed_bytes).is_some() {
            return BrowseAdmit::RateLimited;
        }
        BrowseAdmit::Ready
    }

    pub fn note_history_browse_key_hold(&mut self, now: Millis, key: Key, wait: BudgetWait) {
        self.hold_history_key(now, key, BudgetScope::File, wait);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
    use crate::crypto::ids::bid;
    use crate::crypto::secret::ProjectKey;
    use crate::hist::{
        Coverage, HistoryCut, HistoryPublication, HistoryServiceLimits, HistoryWrite,
        prepare_history,
    };
    use crate::meta::BlobMeta;
    use crate::plan::Config;
    use crate::remote::{Caps, Conditions};
    use crate::state::SyncState;
    use crate::vault::seal_blob;
    use zeroize::Zeroizing;

    fn test_keys() -> VaultKeys {
        let pk = ProjectKey::from_bytes(Zeroizing::new([0x42u8; 32]));
        VaultKeys {
            rpid: "a".repeat(26),
            content: content_key(&pk),
            name: name_key(&pk),
            blob: blob_key(&pk),
            ident: ident_key(&pk),
        }
    }

    fn test_engine() -> Engine {
        let state = SyncState {
            device: DeviceId::parse("abcdefgh").expect("valid device"),
            lamport: 0,
            lease: 0,
            entries: BTreeMap::new(),
            pending: BTreeMap::new(),
            applying: BTreeMap::new(),
            parked: BTreeMap::new(),
            strays: BTreeMap::new(),
            cursor: None,
            pause: None,
            bulk_keep: BTreeSet::new(),
            opaque_hold: BTreeSet::new(),
            first_sync: None,
            first_sync_cleanup: Default::default(),
            remote_missing: Default::default(),
            adopted_reports: BTreeMap::new(),
            eol_forms: BTreeMap::new(),
            activity: Default::default(),
            history: Default::default(),
            provisional: false,
        };
        Engine::new(
            state,
            0,
            test_keys(),
            Binding {
                remote_project_id: None,
                first_sync: false,
            },
            Caps {
                needs_write_epoch: true,
                changes: true,
                current_on_412: true,
                hash_in_listing: true,
                conditions: Conditions::Honoured,
                single_put_max: 64 * 1024 * 1024,
                part_size: 16 * 1024 * 1024,
            },
            Config::new(1, "0.2.0".into(), |_| true, |_, _| None, 65536, None),
        )
        .expect("engine builds")
    }

    #[test]
    fn open_blob_capped_rejects_oversized_or_mismatched_before_inflate() {
        let engine = test_engine();
        let keys = test_keys();
        let payload = vec![b'a'; 8192];
        let key = Key::parse(&format!("b/{}", bid(&keys.blob, &payload))).unwrap();
        let sealed = seal_blob(
            &keys,
            &key,
            &BlobMeta {
                size: payload.len() as u64,
                deflate: true,
            },
            &payload,
        )
        .unwrap();
        assert_eq!(
            engine.open_history_blob_capped(&key, sealed.bytes(), 4096, 4096),
            Err(Refusal::Invalid)
        );
        assert_eq!(
            engine.open_history_blob_capped(&key, sealed.bytes(), 8192, 4096),
            Err(Refusal::Invalid)
        );
        let opened = engine
            .open_history_blob_capped(&key, sealed.bytes(), 8192, 16384)
            .expect("within cap");
        assert_eq!(opened.content.as_slice(), payload.as_slice());
    }

    #[test]
    fn open_history_manifest_bounded_enforces_hash_size_and_inflated_cap() {
        let mut engine = test_engine();
        let keys = test_keys();
        let key = HistoryKey::new(DeviceId::parse("abcdefgh").unwrap(), 1).unwrap();
        let prepared = prepare_history(
            &keys,
            &HistoryWrite {
                key: key.clone(),
                time: 1_700_000_000_000,
                reason: "snapshot",
                title: Some("Draft 1"),
                parent: None,
                previous: None,
                confirmed: 0,
                publication: HistoryPublication::AfterGap,
                floors: &BTreeMap::new(),
                history_only_blob_sizes: &[],
                pub_id: None,
            },
            &HistoryCut {
                archive: BTreeMap::new(),
                witnesses: BTreeMap::new(),
                coverage: Coverage {
                    file_max: 5_000_000,
                    omitted: BTreeMap::new(),
                    unknown: BTreeSet::new(),
                },
            },
            &HistoryServiceLimits {
                trial: true,
                single_put_max: 16 * 1024 * 1024,
            },
        )
        .unwrap();
        let sealed = prepared.candidate().seal(&keys).unwrap();
        engine.state.history.rows.insert(
            key.clone(),
            HistoryRow {
                version: Version::new("v1".into()),
                hash: *sealed.sha256(),
                size: sealed.bytes().len() as u64,
            },
        );
        assert_eq!(
            engine
                .open_history_manifest_bounded(&key, sealed.bytes(), 16)
                .err(),
            Some(HistoryBrowseOpenError::Invalid)
        );
        let mut tampered = sealed.bytes().to_vec();
        tampered[0] ^= 0xff;
        assert_eq!(
            engine
                .open_history_manifest_bounded(&key, &tampered, 65536)
                .err(),
            Some(HistoryBrowseOpenError::RowMismatch)
        );
        let (manifest, plain_len) = engine
            .open_history_manifest_bounded(&key, sealed.bytes(), 65536)
            .expect("opens cleanly");
        assert!(plain_len > 16);
        assert_eq!(manifest.meta().title.as_deref(), Some("Draft 1"));
    }

    #[test]
    fn browse_admit_permits_readonly_blocks_held_and_persists_key_holds() {
        let mut engine = test_engine();
        let mut gov = Governor::new();
        let now = Millis::from_u64(10_000);
        let key = Key::parse_remote("h/abcdefgh/0000000000001").unwrap();
        assert_eq!(
            engine.history_browse_admit(now, &gov, &key, 1024),
            BrowseAdmit::Ready
        );
        let op = RemoteOp::Get { key: key.clone() };
        gov.report_remote_result(
            now,
            &op,
            &Err(Fault::Stop(StopKind::ReadOnly)).into(),
            &mut || 1,
        );
        assert_eq!(
            engine.history_browse_admit(now, &gov, &key, 1024),
            BrowseAdmit::Ready
        );
        gov.report_remote_result(
            now,
            &op,
            &Err(Fault::Stop(StopKind::Held)).into(),
            &mut || 1,
        );
        assert_eq!(
            engine.history_browse_admit(now, &gov, &key, 1024),
            BrowseAdmit::Stopped(StopKind::Held)
        );
        let gov_clean = Governor::new();
        engine.note_history_browse_key_hold(now, key.clone(), BudgetWait::Unusable);
        assert_eq!(
            engine.history_browse_admit(now, &gov_clean, &key, 1024),
            BrowseAdmit::KeyHeld
        );
    }

    #[test]
    fn damage_and_update_hooks_bump_inventory_without_resetting_cursors() {
        let mut engine = test_engine();
        let dev = DeviceId::parse("abcdefgh").unwrap();
        let inv0 = engine.history_inventory_gen();
        let cur0 = engine.history_cursor_reset_gen();
        engine.clear_history_damage(&dev);
        assert_ne!(engine.history_inventory_gen(), inv0);
        assert_eq!(engine.history_cursor_reset_gen(), cur0);
        engine.reset_history_damage();
        assert_eq!(engine.history_cursor_reset_gen(), cur0);
        engine.void_epoch_proofs();
        assert_ne!(engine.history_cursor_reset_gen(), cur0);
    }
}
