use super::*;

#[cfg(any(test, feature = "sim"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceiptLie {
    Key,
    Hash,
    Size,
    Parts,
    Version,
}

#[cfg(any(test, feature = "sim"))]
impl ReceiptLie {
    pub const ALL: [Self; 5] = [
        Self::Key,
        Self::Hash,
        Self::Size,
        Self::Parts,
        Self::Version,
    ];

    pub(super) fn tell(self, version: &mut Option<Version>, receipt: &mut WriteReceipt) {
        match self {
            Self::Key => {
                let id = receipt.key.id();
                let flip = if id.starts_with('a') { 'b' } else { 'a' };
                let other = format!("{}{flip}{}", &receipt.key.as_str()[..2], &id[1..]);
                receipt.key = Key::parse_remote(&other).unwrap_or_else(|| receipt.key.clone());
            }
            Self::Hash => receipt.hash[0] ^= 1,
            Self::Size => receipt.size += 1,
            Self::Parts => receipt.parts += 1,
            Self::Version => {
                if let Some(stored) = version {
                    *stored = Version::new(format!("{}-lie", stored.as_str()));
                }
            }
        }
    }
}

impl MemRemote {
    #[cfg(any(test, feature = "sim"))]
    pub fn lie_in_next_receipt(&mut self, lie: ReceiptLie) {
        self.receipt_lies.push_back(lie);
    }

    pub fn lose_replies(&mut self, n: u64) {
        self.lose_next += n;
    }

    pub fn drop_requests(&mut self, n: u64) {
        self.drop_next += n;
    }

    pub fn delay_write(&mut self, lag: u64) {
        self.delay_queue.push_back(lag);
    }

    pub fn set_list_lag(&mut self, lagging: bool) {
        self.list_lag = lagging.then(|| self.model.seq());
    }

    pub fn set_hidden(&mut self, key: &Key, hidden: bool) {
        set_member(&mut self.hidden, key, hidden);
    }

    pub fn set_gone(&mut self, key: &Key, gone: bool) {
        set_member(&mut self.gone, key, gone);
    }

    pub fn set_serve_old(&mut self, key: &Key, old: bool) {
        set_member(&mut self.serve_old, key, old);
    }

    pub fn set_corrupt(&mut self, key: &Key, corrupt: bool) {
        set_member(&mut self.corrupt, key, corrupt);
    }

    pub fn corrupt_at_rest(&mut self, key: &Key) -> bool {
        self.model.damage(key)
    }

    pub fn serve_newer(&mut self, key: &Key, bytes: Vec<u8>) -> bool {
        self.model.replace(key, bytes)
    }

    pub fn set_page_len(&mut self, len: usize) {
        self.page_len = len;
    }

    pub fn busy_next(&mut self, n: usize, retry_after: Option<u64>) {
        self.busy_next.extend(std::iter::repeat_n(retry_after, n));
    }

    pub fn refuse_next(&mut self, n: usize, code: u16) {
        self.refuse_next.extend(std::iter::repeat_n(code, n));
    }

    pub fn quota_next(&mut self, n: usize, kind: QuotaKind) {
        self.quota_next.extend(std::iter::repeat_n(kind, n));
    }

    pub fn set_partitioned(&mut self, partitioned: bool) {
        self.partitioned = partitioned;
    }

    pub fn refuse_key(&mut self, key: &Key, status: u16, max: Option<u64>) {
        self.key_refusals.insert(key.clone(), (status, max));
    }

    pub fn clear_key_refusal(&mut self, key: &Key) {
        self.key_refusals.remove(key);
    }

    pub fn refuse_list(&mut self, status: u16) {
        self.list_refusal = Some(status);
    }

    pub fn clear_list_refusal(&mut self) {
        self.list_refusal = None;
    }

    pub fn refuse_changes(&mut self, status: u16) {
        self.changes_refusal = Some(status);
    }

    pub fn clear_changes_refusal(&mut self) {
        self.changes_refusal = None;
    }

    pub fn set_single_put_max(&mut self, max: u64) {
        self.single_put_max = max;
    }

    pub fn set_part_size(&mut self, size: u64) {
        self.part_size = size;
    }

    pub fn expire_upload(&mut self, upload: &str) -> bool {
        self.uploads.remove(upload).is_some() || self.completed.remove(upload).is_some()
    }

    #[cfg(test)]
    pub(crate) fn open_upload_ids(&self) -> Vec<String> {
        self.uploads.keys().cloned().collect()
    }

    #[cfg(test)]
    pub(crate) fn void_upload_part(&mut self, upload: &str, n: u32) -> bool {
        self.uploads
            .get_mut(upload)
            .is_some_and(|open| open.received.remove(&n).is_some())
    }

    pub fn mismatch_next_puts(&mut self, n: u64) {
        self.mismatch_puts += n;
    }

    pub fn mismatch_next_parts(&mut self, n: u64) {
        self.mismatch_parts += n;
    }

    pub fn set_object_max(&mut self, max: Option<u64>) {
        self.object_max = max;
    }

    pub fn heal(&mut self) {
        self.lose_next = 0;
        self.drop_next = 0;
        self.delayed.clear();
        self.delay_queue.clear();
        self.history_delays.clear();
        self.list_lag = None;
        self.hidden.clear();
        self.gone.clear();
        self.serve_old.clear();
        self.corrupt.clear();
        self.busy_next.clear();
        self.refuse_next.clear();
        self.quota_next.clear();
        self.mismatch_puts = 0;
        self.mismatch_parts = 0;
        self.partitioned = false;
        #[cfg(any(test, feature = "sim"))]
        self.heal_proof_faults();
    }
}
