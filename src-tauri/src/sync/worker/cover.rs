use super::*;

pub(super) fn waiting_status(
    keys: SyncKeys,
    state_error: Option<SyncStateError>,
    keys_wait: Option<SyncKeysWait>,
) -> SyncVaultStatus {
    SyncVaultStatus {
        stage: SyncStage::Idle,
        pause: None,
        state_not_saved: state_error.is_some(),
        state_error,
        paused_410: false,
        flush_refused: None,
        history_wait: None,
        history_restart: None,
        provisional: false,
        write_stop: None,
        hidden_rows: 0,
        round_notices: Vec::new(),
        key_notices: Vec::new(),
        counts: Vec::new(),
        last_settled: None,
        local_pending: true,
        observed_save: None,
        book_bytes: 0,
        book_instance: None,
        binding_nonce: None,
        hosted_usage: None,
        history_inventory: Default::default(),
        history_publication: Default::default(),
        thinning_until: None,
        keys,
        keys_wait,
    }
}

pub(super) fn ask_matches(ask: &Ask, id: &AskId) -> bool {
    match (ask, id) {
        (Ask::FirstSync { .. }, AskId::FirstSync) | (Ask::BulkDelete { .. }, AskId::BulkDelete) => {
            true
        }
        (Ask::RemoteMissing { key }, AskId::RemoteMissing(answered)) => key == answered,
        (Ask::OlderCopy { key, .. }, AskId::OlderCopy(answered)) => key == answered,
        _ => false,
    }
}

#[must_use]
pub fn first_sync_cover(history_on: bool, sizes: &[Option<u64>]) -> SyncHistoryCover {
    if !history_on {
        return SyncHistoryCover::HistoryOff;
    }
    if sizes.is_empty() || sizes.iter().any(Option::is_none) {
        return SyncHistoryCover::Unverified;
    }
    let over = sizes
        .iter()
        .flatten()
        .filter(|&&size| size > crate::core::git::MAX_FILE)
        .count();
    if over == 0 {
        SyncHistoryCover::Verified
    } else {
        SyncHistoryCover::Oversize {
            n: u32::try_from(over).unwrap_or(u32::MAX),
        }
    }
}

pub(super) fn first_sync_cover_of(shared: &Shared, paths: &[String]) -> SyncHistoryCover {
    if !shared.history_on() {
        return SyncHistoryCover::HistoryOff;
    }
    first_sync_cover(true, &shared.sync_sizes(paths))
}

pub(super) fn moved_vaults(
    cursors: &mut std::collections::BTreeMap<String, String>,
    rows: &[VaultRow],
) -> Vec<String> {
    let mut moved = Vec::new();
    for row in rows {
        if cursors.insert(row.id.clone(), row.cursor.clone()).as_ref() != Some(&row.cursor) {
            moved.push(row.id.clone());
        }
    }
    moved
}

pub(super) struct Facts<'a> {
    pub(super) shared: &'a Shared,
    pub(super) driver: &'a Driver<Persist>,
}

impl SnapshotFacts for Facts<'_> {
    fn display_name(&self, key: &Key) -> Option<String> {
        let path = self.driver.engine().state().entries.get(key)?.path.clone();
        self.shared.sync_titles(&[path]).pop().flatten()
    }

    fn node_id(&self, key: &Key) -> Option<String> {
        let path = self.driver.engine().state().entries.get(key)?.path.clone();
        self.shared.sync_node_ids(&[path]).pop().flatten()
    }

    fn first_sync_cover(&self) -> SyncHistoryCover {
        first_sync_cover_of(self.shared, &self.driver.engine().first_sync_paths())
    }

    fn bulk_details(&self) -> (Vec<String>, crate::core::sync_model::SyncBulkCounts) {
        let mut paths = self.driver.engine().bulk_paths();
        paths.sort();
        self.shared.sync_bulk_details(&paths)
    }
}
