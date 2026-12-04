mod execute;
mod history;
mod vault;

mod faults;
#[cfg(any(test, feature = "sim"))]
pub use faults::ReceiptLie;
#[cfg(any(test, feature = "sim"))]
mod proof_faults;
#[cfg(any(test, feature = "sim"))]
pub use proof_faults::{Contradict, protocol_hash};

mod uploads;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::crypto::Sealed;
use crate::crypto::multipart::{multipart_hash, part_hash};
use crate::hosted::QuotaKind;
use crate::model::{Cursor, Key, Lane, ProofEpoch, Version};
use crate::remote::{
    Body, Caps, Change, Cond, Conditions, Current, Fault, Listed, Prefix, RemoteExec, RemoteOp,
    RemoteResult, Reply, WriteReceipt,
};

#[cfg(any(test, feature = "sim"))]
mod hosted_budget {
    use std::collections::BTreeMap;

    use crate::gov::DAY_MS;
    use crate::hosted::BudgetScope;
    use crate::hosted::account::Limits;
    use crate::model::Millis;
    use crate::remote::BudgetWait;
    use crate::remote::Fault;

    pub(super) struct Budget {
        pub(super) limits: Limits,
        pub(super) budget_day: u64,
        pub(super) downloaded_today: u64,
        pub(super) burned: u64,
        pub(super) requests: BTreeMap<(usize, u64), u64>,
        pub(super) request_time: Option<(u64, Millis)>,
    }

    impl Budget {
        pub(super) fn new(now: u64) -> Self {
            Self {
                limits: Limits {
                    days: Some(14),
                    storage: 100_000_000,
                    devices: 3,
                    file_max: 5_000_000,
                    object_max: 5_066_813,
                    objects: 20_000,
                    vaults: 100,
                    download_floor: 300_000_000,
                    download_per_stored: 3.0,
                },
                budget_day: now / DAY_MS,
                downloaded_today: 0,
                burned: 0,
                requests: BTreeMap::new(),
                request_time: None,
            }
        }

        pub(super) fn roll(&mut self, now: u64) -> bool {
            let day = now / DAY_MS;
            if day == self.budget_day {
                return false;
            }
            self.budget_day = day;
            self.downloaded_today = 0;
            self.burned = 0;
            true
        }

        pub(super) fn used(&self) -> u64 {
            self.downloaded_today + self.burned
        }

        pub(super) fn limit(&self, stored: u64) -> u64 {
            self.limits.download_floor.max(stored.saturating_mul(3))
        }

        pub(super) fn charge(&mut self, sent: u64, stored: u64) -> Result<(), Fault> {
            let Some((server_now, _)) = self.request_time else {
                return Ok(());
            };
            if sent > self.limit(stored).saturating_sub(self.used()) {
                return Err(Fault::Budget {
                    scope: BudgetScope::Download,
                    wait: BudgetWait::from_ms(DAY_MS - server_now % DAY_MS),
                });
            }
            self.downloaded_today += sent;
            Ok(())
        }
    }
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
struct Stored {
    version: Version,
    bytes: Vec<u8>,
    sha: [u8; 32],
    parts: u32,
    seq: u64,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
struct LogEntry {
    seq: u64,
    key: Key,
    live: bool,
}

const FIRST_SEQ: u64 = 1;

pub struct VaultModel {
    objects: BTreeMap<Key, Stored>,
    prev: BTreeMap<Key, Stored>,
    log: Vec<LogEntry>,
    next_seq: u64,
    epoch: u64,
}

pub(crate) fn decode_cursor(cursor: &Cursor) -> Option<(u64, u64, usize)> {
    let rest = cursor.as_str().strip_prefix("v1.")?;
    let (epoch, rest) = rest.split_once('.')?;
    let (seq, taken) = rest.split_once('.')?;
    Some((epoch.parse().ok()?, seq.parse().ok()?, taken.parse().ok()?))
}

const DEFAULT_PAGE_LEN: usize = 1000;

const DEFAULT_SINGLE_PUT_MAX: u64 = 67_108_864;

const DEFAULT_PART_SIZE: u64 = 16_777_216;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dialect {
    Hosted,
    ListOnly,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct WriteEntry {
    pub seq: u64,
    pub key: Key,
    pub version: Version,
    pub bytes: Vec<u8>,
    pub cond: Cond,
    pub parts: u32,
}

struct DelayedPut {
    remaining: u64,
    key: Key,
    cond: Cond,
    bytes: Vec<u8>,
}

struct OpenUpload {
    key: Key,
    cond: Cond,
    size: u64,
    parts: u32,
    hash: [u8; 32],
    received: BTreeMap<u32, Vec<u8>>,
}

pub struct MemRemote {
    model: VaultModel,
    dialect: Dialect,
    epoch: Option<ProofEpoch>,
    #[cfg(any(test, feature = "sim"))]
    epoch_bumps: u64,
    #[cfg(any(test, feature = "sim"))]
    budget: Option<hosted_budget::Budget>,
    etag_key: [u8; 32],
    next_version: u64,
    #[cfg(any(test, feature = "sim"))]
    version_prefix: Option<String>,
    key_versions: BTreeMap<Key, u64>,
    page_len: usize,
    single_put_max: u64,
    part_size: u64,
    object_max: Option<u64>,
    uploads: BTreeMap<String, OpenUpload>,
    completed: BTreeMap<String, Key>,
    next_upload: u64,
    mismatch_puts: u64,
    mismatch_parts: u64,
    lose_next: u64,
    drop_next: u64,
    delayed: VecDeque<DelayedPut>,
    delay_queue: VecDeque<u64>,
    history_delays: history::HistoryDelays,
    list_lag: Option<u64>,
    hidden: BTreeSet<Key>,
    gone: BTreeSet<Key>,
    serve_old: BTreeSet<Key>,
    corrupt: BTreeSet<Key>,
    busy_next: VecDeque<Option<u64>>,
    refuse_next: VecDeque<u16>,
    quota_next: VecDeque<QuotaKind>,
    partitioned: bool,
    key_refusals: BTreeMap<Key, (u16, Option<u64>)>,
    list_refusal: Option<u16>,
    changes_refusal: Option<u16>,
    log: Vec<WriteEntry>,
    #[cfg(any(test, feature = "sim"))]
    receipt_lies: VecDeque<ReceiptLie>,
    #[cfg(any(test, feature = "sim"))]
    proof_faults: proof_faults::ProofFaults,
    #[cfg(any(test, feature = "sim"))]
    lies_told: (u64, u64),
}

impl MemRemote {
    #[must_use]
    pub fn hosted() -> Self {
        Self::new(Dialect::Hosted, 0)
    }

    #[must_use]
    pub fn hosted_with_epoch() -> Self {
        let mut remote = Self::hosted();
        remote.epoch = Some(ProofEpoch::parse("sim-vault-epoch").expect("valid epoch"));
        remote
    }

    #[must_use]
    pub fn list_only(salt: u64) -> Self {
        Self::new(Dialect::ListOnly, salt)
    }

    fn new(dialect: Dialect, salt: u64) -> Self {
        Self {
            model: VaultModel::new(),
            dialect,
            epoch: None,
            #[cfg(any(test, feature = "sim"))]
            epoch_bumps: 0,
            #[cfg(any(test, feature = "sim"))]
            budget: None,
            etag_key: blake3::derive_key("kalem-sync-engine mem etag v1", &salt.to_le_bytes()),
            next_version: 0,
            #[cfg(any(test, feature = "sim"))]
            version_prefix: None,
            key_versions: BTreeMap::new(),
            page_len: DEFAULT_PAGE_LEN,
            single_put_max: DEFAULT_SINGLE_PUT_MAX,
            part_size: DEFAULT_PART_SIZE,
            object_max: None,
            uploads: BTreeMap::new(),
            completed: BTreeMap::new(),
            next_upload: 0,
            mismatch_puts: 0,
            mismatch_parts: 0,
            lose_next: 0,
            drop_next: 0,
            delayed: VecDeque::new(),
            delay_queue: VecDeque::new(),
            history_delays: history::HistoryDelays::default(),
            list_lag: None,
            hidden: BTreeSet::new(),
            gone: BTreeSet::new(),
            serve_old: BTreeSet::new(),
            corrupt: BTreeSet::new(),
            busy_next: VecDeque::new(),
            refuse_next: VecDeque::new(),
            quota_next: VecDeque::new(),
            partitioned: false,
            key_refusals: BTreeMap::new(),
            list_refusal: None,
            changes_refusal: None,
            log: Vec::new(),
            #[cfg(any(test, feature = "sim"))]
            receipt_lies: VecDeque::new(),
            #[cfg(any(test, feature = "sim"))]
            proof_faults: proof_faults::ProofFaults::default(),
            #[cfg(any(test, feature = "sim"))]
            lies_told: (0, 0),
        }
    }

    #[must_use]
    pub fn write_log(&self) -> &[WriteEntry] {
        &self.log
    }

    pub(super) fn receipt(&self, key: &Key) -> Option<WriteReceipt> {
        let (listed, _) = self.model.get(key)?;
        WriteReceipt::of(&self.listed(listed))
    }

    fn listed(&self, listed: Listed) -> Listed {
        if self.dialect == Dialect::ListOnly {
            Listed {
                hash: None,
                ..listed
            }
        } else {
            listed
        }
    }

    fn assign_version(&mut self, key: &Key) -> Version {
        match self.dialect {
            Dialect::Hosted => {
                self.next_version += 1;
                #[cfg(any(test, feature = "sim"))]
                if let Some(prefix) = &self.version_prefix {
                    return Version::new(format!("{prefix}-{}", self.next_version));
                }
                Version::new(self.next_version.to_string())
            }
            Dialect::ListOnly => {
                let counter = self.key_versions.entry(key.clone()).or_insert(0);
                *counter += 1;
                Version::new(etag(&self.etag_key, key, *counter))
            }
        }
    }

    fn commit(
        &mut self,
        key: &Key,
        cond: &Cond,
        bytes: Vec<u8>,
        multipart: Option<(u32, [u8; 32])>,
    ) -> Result<Version, Current> {
        let version = self.assign_version(key);
        let stored = match multipart {
            Some((parts, hash)) => {
                self.model
                    .put_multipart(key, cond, version.clone(), bytes.clone(), parts, hash)
            }
            None => self.model.put(key, cond, version.clone(), bytes.clone()),
        };
        match stored {
            Ok(version) => {
                self.log.push(WriteEntry {
                    seq: self.model.seq() - 1,
                    key: key.clone(),
                    version: version.clone(),
                    bytes,
                    cond: cond.clone(),
                    parts: multipart.map_or(1, |(parts, _)| parts),
                });
                Ok(version)
            }
            Err(current) => Err(current),
        }
    }

    fn land_delayed(&mut self) {
        for delayed in &mut self.delayed {
            delayed.remaining = delayed.remaining.saturating_sub(1);
        }
        while self.delayed.front().is_some_and(|head| head.remaining == 0) {
            let Some(delayed) = self.delayed.pop_front() else {
                break;
            };
            let _ = self.commit(&delayed.key, &delayed.cond, delayed.bytes, None);
        }
        self.land_delayed_history();
    }

    fn list(&self, prefix: Prefix, after: Option<&Key>) -> Reply {
        let hidden = &self.hidden;
        let gone = &self.gone;
        let (items, next, cursor) =
            self.model
                .list_where(prefix, after, self.page_len, self.list_lag, &|key| {
                    hidden.contains(key) || gone.contains(key)
                });
        Reply::Listed {
            items: items.into_iter().map(|item| self.listed(item)).collect(),
            next,
            cursor,
        }
    }

    fn changes(&self, since: Option<&Cursor>, prefix: Prefix) -> Result<Reply, Fault> {
        let hidden = &self.hidden;
        let (items, cursor, more) =
            self.model
                .changes_where(since, prefix, self.page_len, self.list_lag, &|key| {
                    hidden.contains(key)
                })?;
        let items = items
            .into_iter()
            .map(|item| match item {
                Change::Now(listed) if self.gone.contains(&listed.key) => {
                    Change::Gone(listed.key.clone())
                }
                Change::Now(listed) => Change::Now(self.listed(listed)),
                gone => gone,
            })
            .collect();
        Ok(Reply::Changes {
            items,
            cursor,
            more,
        })
    }

    fn get(&self, key: &Key) -> Result<Reply, Fault> {
        if self.hidden.contains(key) || self.gone.contains(key) {
            return Err(Fault::NotFound);
        }
        let (listed, bytes) = self.model.get(key).ok_or(Fault::NotFound)?;
        let mut version = listed.version.clone();
        let mut parts = listed.parts;
        let mut bytes = bytes.to_vec();
        if self.serve_old.contains(key)
            && let Some(older) = self.previous(key, &version)
        {
            version = older.version.clone();
            parts = older.parts;
            bytes = older.bytes.clone();
        }
        if self.corrupt.contains(key)
            && let Some(first) = bytes.first_mut()
        {
            *first ^= 1;
        }
        Ok(Reply::Object {
            version,
            parts,
            body: Body::inline(bytes),
        })
    }

    fn get_range(&self, key: &Key, start: u64, end: u64) -> Result<Reply, Fault> {
        if self.hidden.contains(key) || self.gone.contains(key) {
            return Err(Fault::NotFound);
        }
        let (listed, bytes) = self.model.get(key).ok_or(Fault::NotFound)?;
        let size = bytes.len() as u64;
        if start >= size {
            return Err(Fault::NoResend {
                status: 416,
                max: None,
            });
        }
        let end = end.min(size - 1);
        let mut body = bytes[start as usize..=end as usize].to_vec();
        if self.corrupt.contains(key)
            && let Some(first) = body.first_mut()
        {
            *first ^= 1;
        }
        Ok(Reply::Range {
            version: listed.version.clone(),
            total: size,
            parts: listed.parts,
            hash: listed.hash.expect("model rows carry hashes"),
            body: Body::inline(body),
        })
    }

    fn previous(&self, key: &Key, version: &Version) -> Option<&WriteEntry> {
        self.log
            .iter()
            .rev()
            .find(|entry| entry.key == *key && entry.version != *version)
    }

    pub(super) fn check_put_admission(&self, key: &Key, body: &Sealed) -> Result<(), Fault> {
        if let Some((status, max)) = self.key_refusals.get(key) {
            return Err(Fault::NoResend {
                status: *status,
                max: *max,
            });
        }
        let cap = self
            .object_max
            .map_or(self.single_put_max, |max| max.min(self.single_put_max));
        if body.bytes().len() as u64 > cap {
            return Err(Fault::NoResend {
                status: 413,
                max: Some(cap),
            });
        }
        Ok(())
    }

    pub(super) fn check_put_hash(&mut self, body: &Sealed) -> Result<(), Fault> {
        if self.mismatch_puts > 0 {
            self.mismatch_puts -= 1;
            return Err(Fault::HashMismatch);
        }
        if part_hash(body.bytes()) != *body.sha256() {
            return Err(Fault::HashMismatch);
        }
        Ok(())
    }

    fn put(&mut self, key: &Key, cond: &Cond, body: &Sealed) -> Result<Reply, Fault> {
        self.check_put_admission(key, body)?;
        let lag = self.delay_queue.pop_front();
        if let Err(current) = self.model.check(key, cond) {
            return Ok(Reply::Precondition {
                current: self.current(current),
            });
        }
        self.check_put_hash(body)?;
        let bytes = body.bytes().to_vec();
        if let Some(lag) = lag {
            self.delayed.push_back(DelayedPut {
                remaining: lag,
                key: key.clone(),
                cond: cond.clone(),
                bytes,
            });
            return Err(Fault::Lost);
        }
        match self.commit(key, cond, bytes, None) {
            Ok(version) => Ok(Reply::Stored {
                receipt: self.receipt(key),
                version: Some(version),
            }),
            Err(current) => Ok(Reply::Precondition {
                current: self.current(current),
            }),
        }
    }

    fn current(&self, current: Current) -> Current {
        match self.dialect {
            Dialect::Hosted => current,
            Dialect::ListOnly => Current::Unknown,
        }
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn plant_history(&mut self, key: &Key, bytes: Vec<u8>) -> Version {
        let cond = self
            .model
            .get(key)
            .map_or(Cond::IfNoneMatchAny, |(row, _)| Cond::IfMatch(row.version));
        self.commit(key, &cond, bytes, None)
            .unwrap_or_else(|_| panic!("fixture commit"))
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn enable_account_budget(&mut self, now: u64) {
        self.budget = Some(hosted_budget::Budget::new(now));
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn roll_account_budget(&mut self, now: u64) -> bool {
        self.budget.as_mut().is_some_and(|budget| budget.roll(now))
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn begin_budget_request(&mut self, now: u64, local: crate::model::Millis) {
        if let Some(budget) = &mut self.budget {
            budget.roll(now);
            budget.request_time = Some((now, local));
        }
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn end_budget_request(&mut self) {
        if let Some(budget) = &mut self.budget {
            budget.request_time = None;
        }
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn count_budget_request(&mut self, dev: usize, now: u64) -> u64 {
        use crate::gov::DAY_MS;
        let budget = self.budget.as_mut().expect("hosted budget enabled");
        let count = budget.requests.entry((dev, now / DAY_MS)).or_default();
        *count += 1;
        *count
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn account_view(&self, joined: u64) -> crate::hosted::account::AccountView {
        use crate::crypto::unicode::LoginKind;
        use crate::hosted::account::{AccountState, AccountView, Usage};
        use crate::model::Millis;
        let budget = self.budget.as_ref().expect("hosted budget enabled");
        let bytes = self.model.stored_bytes();
        AccountView {
            id: "sim-account".into(),
            login_kind: LoginKind::Username,
            state: AccountState::Trial,
            trial_until: Millis::from_u64(16 * crate::gov::DAY_MS),
            paid_until: None,
            code_until: None,
            delete_on: Millis::from_u64(46 * crate::gov::DAY_MS),
            notice: None,
            paused: Vec::new(),
            limits: budget.limits.clone(),
            usage: Usage {
                bytes,
                held: bytes,
                objects: self.model.objects.len() as u64,
                vaults: 1,
                devices: joined,
                downloaded_today: budget.used(),
                download_budget: budget.limit(bytes),
            },
        }
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn burn_download(&mut self, remaining: u64) {
        let stored = self.model.stored_bytes();
        let budget = self.budget.as_mut().expect("hosted budget enabled");
        budget.burned = budget
            .limit(stored)
            .saturating_sub(remaining)
            .saturating_sub(budget.downloaded_today);
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn clear_download_burn(&mut self) {
        if let Some(budget) = &mut self.budget {
            budget.burned = 0;
        }
    }

    pub fn expire_cursors(&mut self) {
        self.model.expire_cursors();
    }

    pub fn server_delete(&mut self, key: &Key) -> bool {
        self.model.server_delete(key)
    }
}

#[cfg(any(test, feature = "sim"))]
impl MemRemote {
    pub(crate) fn bump_proof_epoch(&mut self) {
        if self.epoch.is_some() {
            self.epoch_bumps += 1;
            let next = format!("sim-vault-epoch-{}", self.epoch_bumps);
            self.epoch = Some(ProofEpoch::parse(&next).expect("valid sim epoch"));
        }
    }
}

#[cfg(any(test, feature = "sim"))]
pub(crate) struct RemoteSnapshot {
    objects: BTreeMap<Key, (Vec<u8>, u32, [u8; 32])>,
}

#[cfg(test)]
impl RemoteSnapshot {
    pub(crate) fn remove(&mut self, key: &Key) -> bool {
        self.objects.remove(key).is_some()
    }
}

#[cfg(any(test, feature = "sim"))]
impl MemRemote {
    pub(crate) fn snapshot_objects(&self) -> RemoteSnapshot {
        let objects = self
            .model
            .objects
            .iter()
            .map(|(key, stored)| {
                (
                    key.clone(),
                    (stored.bytes.clone(), stored.parts, stored.sha),
                )
            })
            .collect();
        RemoteSnapshot { objects }
    }

    pub(crate) fn restore_to(&mut self, snapshot: &RemoteSnapshot, prefix: &str) {
        self.version_prefix = Some(prefix.to_owned());
        self.model.objects.clear();
        self.model.prev.clear();
        self.uploads.clear();
        self.completed.clear();
        self.delayed.clear();
        self.delay_queue.clear();
        self.history_delays.clear();
        for (key, (bytes, parts, sha)) in &snapshot.objects {
            let version = self.assign_version(key);
            let seq = self.model.next_seq;
            self.model.next_seq += 1;
            self.model.objects.insert(
                key.clone(),
                Stored {
                    version,
                    bytes: bytes.clone(),
                    sha: *sha,
                    parts: *parts,
                    seq,
                },
            );
            self.model.log.push(LogEntry {
                seq,
                key: key.clone(),
                live: true,
            });
        }
        self.expire_cursors();
        self.bump_proof_epoch();
    }
}

#[cfg(any(test, feature = "sim"))]
impl MemRemote {
    pub(crate) fn rewrite_file(&mut self, key: &Key) -> bool {
        let Some(stored) = self.model.objects.get(key) else {
            return false;
        };
        let parts = (stored.parts > 1).then_some((stored.parts, stored.sha));
        self.commit(
            key,
            &Cond::IfMatch(stored.version.clone()),
            stored.bytes.clone(),
            parts,
        )
        .is_ok()
    }

    pub(crate) fn file_keys_at(&self, through: u64) -> BTreeSet<&Key> {
        let mut live = BTreeSet::new();
        for entry in self
            .model
            .log
            .iter()
            .take_while(|entry| entry.seq <= through)
        {
            if entry.key.is_file() {
                if entry.live {
                    live.insert(&entry.key);
                } else {
                    live.remove(&entry.key);
                }
            }
        }
        live
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn withholding_metadata(&self, key: &Key) -> bool {
        self.hidden.contains(key)
            || self.gone.contains(key)
            || self.list_lag.is_some_and(|cap| {
                let faulted = self.model.resolve(key, cap).map(|row| row.version);
                let current = self.model.objects.get(key).map(|row| &row.version);
                faulted.as_ref() != current
            })
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn withholding_body(&self, key: &Key, result: &Result<Reply, Fault>) -> bool {
        match result {
            Err(Fault::NotFound) => self.hidden.contains(key) || self.gone.contains(key),
            Ok(Reply::Object { version, .. }) => {
                self.serve_old.contains(key)
                    && self.model.objects.get(key).is_some_and(|row| {
                        self.previous(key, &row.version)
                            .is_some_and(|old| &old.version == version)
                    })
            }
            _ => false,
        }
    }

    pub(crate) fn file_versions(&self) -> impl Iterator<Item = (&Key, &Version)> {
        self.model
            .objects
            .iter()
            .filter(|(key, _)| key.is_file())
            .map(|(key, object)| (key, &object.version))
    }

    pub(crate) fn read_fault(&self, fault: Fault) -> RemoteResult {
        let epoch = match fault {
            Fault::Cancelled | Fault::Lost | Fault::UnusableResponse => None,
            _ => self.epoch.clone(),
        };
        RemoteResult {
            account_stamp: None,
            epoch,
            ..Err(fault).into()
        }
    }
}

fn set_member(set: &mut BTreeSet<Key>, key: &Key, member: bool) {
    if member {
        set.insert(key.clone());
    } else {
        set.remove(key);
    }
}

fn etag(salt: &[u8; 32], key: &Key, counter: u64) -> String {
    let mut input = Vec::with_capacity(key.as_str().len() + 8);
    input.extend_from_slice(key.as_str().as_bytes());
    input.extend_from_slice(&counter.to_le_bytes());
    let hash = blake3::keyed_hash(salt, &input);
    let mut out = String::with_capacity(32);
    for byte in &hash.as_bytes()[..16] {
        out.push(char::from_digit(u32::from(*byte) >> 4, 16).expect("a hex digit"));
        out.push(char::from_digit(u32::from(*byte) & 15, 16).expect("a hex digit"));
    }
    out
}

#[cfg(test)]
mod tests;
