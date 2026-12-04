use std::ops::RangeInclusive;

use super::*;
use crate::crypto::ids::decode_id;
use crate::engine::{RoundKind, RoundStage};
use crate::model::{Cursor, Version};
use crate::remote::mem::decode_cursor;
use crate::remote::{Cond, RemoteResult};
use crate::sim::oracle::{Finding, read_path as check};
use crate::vault::Opened;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageFaultKind {
    NotFound,
    CursorExpired,
    Busy,
    RetryAfter(u64),
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GetFaultKind {
    NotFound,
    CutOff,
    ReadPark,
    Hot,
}

impl Op {
    pub(in crate::sim) fn is_read_path_fault(self) -> bool {
        matches!(
            self,
            Self::PageFault { .. }
                | Self::GetFault { .. }
                | Self::EpochBump
                | Self::CrashInFetch { .. }
        )
    }
}

struct PageFault {
    list: bool,
    page: u8,
    kind: PageFaultKind,
    remaining: u8,
    device: Option<usize>,
}

#[derive(Clone, PartialEq, Eq)]
enum PageRequest {
    List(Option<Key>),
    Changes(Option<Cursor>),
}

impl PageRequest {
    fn from_op(op: &RemoteOp) -> Option<Self> {
        match op {
            RemoteOp::List { after, .. } => Some(Self::List(after.clone())),
            RemoteOp::Changes { since, .. } => Some(Self::Changes(since.clone())),
            _ => None,
        }
    }
}

#[derive(Default)]
struct FetchSeen {
    active: bool,
    request: Option<PageRequest>,
    next: Option<PageRequest>,
    ordinal: u8,
    failed_pages: Vec<PageRequest>,
    retrying_page: bool,
    landed_since_save: u8,
}

impl FetchSeen {
    fn request(&mut self, page: PageRequest) -> u8 {
        if !self.active
            || (matches!(page, PageRequest::List(None))
                && matches!(self.request, Some(PageRequest::Changes(_))))
        {
            *self = Self {
                active: true,
                ..Self::default()
            };
        }
        let ordinal = if self.retrying_page && self.request.as_ref() == Some(&page) {
            self.ordinal
        } else if self.next.as_ref() == Some(&page) {
            self.ordinal.saturating_add(1)
        } else {
            1
        };
        self.request = Some(page);
        self.ordinal = ordinal;
        ordinal
    }
}

#[derive(Default)]
struct DeviceReadPath {
    fetch: FetchSeen,
    crash_after: Option<u8>,
    faulted_cut: Option<Cursor>,
    own_acked: BTreeMap<[u8; 16], Stamp>,
    pending: BTreeMap<Key, u64>,
    denied_metadata: BTreeMap<Key, Vec<RangeInclusive<u64>>>,
    denied_bodies: BTreeMap<Key, Vec<RangeInclusive<u64>>>,
    wait: bool,
    asked: bool,
    hot_gets_in_drive: usize,
    hot_key: Option<Key>,
}

#[derive(Default)]
pub(super) struct ReadPath {
    devices: [DeviceReadPath; DEVICE_COUNT],
    pages: Vec<PageFault>,
    gets: BTreeMap<Key, GetFaultKind>,
    findings: Vec<Finding>,
}

pub(super) struct ReplyEvidence {
    prior_cut: Option<Cursor>,
    stored: Option<Version>,
    fault: Option<Fault>,
    page: Option<PageReply>,
    files: FileReadEvidence,
}

#[derive(Default)]
struct FileReadEvidence {
    body: bool,
    shown: BTreeMap<Key, u64>,
    denied: Vec<(Key, RangeInclusive<u64>)>,
}

impl FileReadEvidence {
    fn withhold_through(&mut self, key: &Key, start: u64, through: u64) {
        let from = self
            .shown
            .get(key)
            .map_or(start, |shown| start.max(shown + 1));
        if from <= through {
            self.denied.push((key.clone(), from..=through));
        }
    }
}

enum PageReply {
    Fault,
    More(PageRequest),
    End,
}

impl World {
    pub fn enable_read_path_checks(&mut self) {
        self.read_path.get_or_insert_with(ReadPath::default);
    }

    pub(in crate::sim) fn read_path_findings(&self) -> &[Finding] {
        self.read_path.as_ref().map_or(&[], |trace| &trace.findings)
    }

    pub(super) fn arm_read_path_op(&mut self, op: Op) {
        match op {
            Op::PageFault {
                list,
                page,
                kind,
                n,
            } => {
                if (list || self.hosted) && !(list && kind == PageFaultKind::CursorExpired) {
                    self.read_path.as_mut().unwrap().pages.push(PageFault {
                        list,
                        page: page.max(2),
                        kind,
                        remaining: n.clamp(1, 3),
                        device: None,
                    });
                }
            }
            Op::GetFault { file, kind } => {
                let keys: Vec<_> = self
                    .remote
                    .file_versions()
                    .map(|(key, _)| key.clone())
                    .collect();
                if !keys.is_empty() {
                    let key = keys[usize::from(file) % keys.len()].clone();
                    if kind == GetFaultKind::Hot {
                        self.remote.rewrite_file(&key);
                    }
                    self.read_path.as_mut().unwrap().gets.insert(key, kind);
                }
            }
            Op::EpochBump => self.remote.bump_proof_epoch(),
            Op::CrashInFetch { dev, after_pages } => {
                let dev = usize::from(dev) % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let device = &mut self.read_path.as_mut().unwrap().devices[dev];
                    device.crash_after = Some(after_pages.max(1));
                    device.fetch.landed_since_save = 0;
                }
            }
            _ => unreachable!("only read-path ops arm read-path faults"),
        }
    }

    pub(super) fn exec_read_path(&mut self, dev: usize, op: &RemoteOp) -> RemoteResult {
        let Some(trace) = &mut self.read_path else {
            return self.remote.exec_proven(op);
        };
        if let Some(page) = PageRequest::from_op(op) {
            let list = matches!(page, PageRequest::List(_));
            let ordinal = trace.devices[dev].fetch.request(page);
            if let Some(index) = trace.pages.iter().position(|fault| {
                fault.list == list
                    && fault.page == ordinal
                    && fault.device.is_none_or(|target| target == dev)
            }) {
                let fault = &mut trace.pages[index];
                let kind = fault.kind;
                fault.device = Some(dev);
                fault.remaining -= 1;
                if fault.remaining == 0 {
                    trace.pages.remove(index);
                }
                self.trace.push(format!(
                    "{} d{dev} page {ordinal} list={list} {kind:?}",
                    self.op
                ));
                if kind == PageFaultKind::Lost {
                    let _ = self.remote.exec_proven(op);
                }
                return self.remote.read_fault(match kind {
                    PageFaultKind::NotFound => Fault::NotFound,
                    PageFaultKind::CursorExpired => Fault::CursorExpired,
                    PageFaultKind::Busy => Fault::Busy { retry_after: None },
                    PageFaultKind::RetryAfter(seconds) => Fault::Busy {
                        retry_after: Some(seconds),
                    },
                    PageFaultKind::Lost => Fault::Lost,
                });
            }
        } else if let RemoteOp::Get { key } | RemoteOp::GetRange { key, .. } = op
            && let Some(&kind) = trace.gets.get(key)
        {
            if kind == GetFaultKind::Hot {
                if self.remote.rewrite_file(key) {
                    trace.devices[dev].hot_gets_in_drive += 1;
                    trace.devices[dev].hot_key = Some(key.clone());
                }
                return self.remote.exec_proven(op);
            }
            trace.gets.remove(key);
            let (mut response, charged, received) = match kind {
                GetFaultKind::NotFound => (self.remote.read_fault(Fault::NotFound), 0, 0),
                GetFaultKind::ReadPark => (
                    self.remote.read_fault(Fault::NoResend {
                        status: 400,
                        max: None,
                    }),
                    0,
                    0,
                ),
                GetFaultKind::CutOff => {
                    let response = self.remote.exec_proven(op);
                    let charged = match &response.result {
                        Ok(Reply::Object { body, .. } | Reply::Range { body, .. }) => {
                            body.bytes().len()
                        }
                        _ => {
                            trace.gets.insert(key.clone(), kind);
                            return response;
                        }
                    };
                    (
                        self.remote.read_fault(Fault::UnusableResponse),
                        charged,
                        charged / 2,
                    )
                }
                GetFaultKind::Hot => unreachable!("persistent fault handled above"),
            };
            response.charged = charged as u64;
            self.trace.push(format!(
                "{} d{dev} GET {kind:?} charged={charged} received={received}",
                self.op
            ));
            return response;
        }
        self.remote.exec_proven(op)
    }

    pub(super) fn observe_read_path_send(&mut self, dev: usize, op: &RemoteOp) {
        let Some(trace) = &mut self.read_path else {
            return;
        };
        let device = &mut trace.devices[dev];
        let current = self.devices[dev].engine.state();
        record_pending(device, current, self.remote.write_log());
        let RemoteOp::Put { key, cond, .. } = op else {
            return;
        };
        let saved = read_saved(&self.devices[dev].saved.0);
        let saved_history = saved.as_ref().map(|image| &image.history);
        if let Some(detail) = check::durable(
            &current.history,
            saved_history.unwrap_or(&Default::default()),
            &device.own_acked,
        ) {
            trace.findings.push(finding("F2", self.op, dev, &detail));
        }
        if let Cond::IfMatch(version) = cond {
            let sent = version_seq(self.remote.write_log(), key, version);
            let pending = device.pending.get(key).copied();
            if check::stale_condition(sent, pending) {
                trace.findings.push(finding(
                    "F6",
                    self.op,
                    dev,
                    &format!(
                        "PUT condition at seq {} behind recorded pending seq {}",
                        sent.unwrap(),
                        pending.unwrap()
                    ),
                ));
            }
        }
    }

    pub(super) fn observe_read_path_retry(&mut self, dev: usize, held: bool) {
        if self.read_path.is_some() && held {
            let status = self.devices[dev].engine.status(Self::device_governor(
                &self.hosted_gov,
                &self.clock,
                &self.gov,
                dev,
            ));
            let still_held = status.relist_paused || status.epoch_held;
            self.trace
                .push(format!("{} d{dev} Retry held={still_held}", self.op));
        }
    }

    pub(super) fn observe_read_path_pending(&mut self, dev: usize) {
        if let Some(trace) = &mut self.read_path {
            record_pending(
                &mut trace.devices[dev],
                self.devices[dev].engine.state(),
                self.remote.write_log(),
            );
        }
    }

    pub(super) fn read_path_reply(
        &self,
        dev: usize,
        op: &RemoteOp,
        result: &Result<Reply, Fault>,
    ) -> Option<ReplyEvidence> {
        self.read_path.as_ref()?;
        let page = match (op, result) {
            (RemoteOp::List { after: None, .. }, Ok(Reply::Listed { cursor: None, .. }))
                if self.hosted =>
            {
                Some(PageReply::Fault)
            }
            (RemoteOp::List { .. }, Ok(Reply::Listed { next, .. })) => {
                Some(next.as_ref().map_or(PageReply::End, |next| {
                    PageReply::More(PageRequest::List(Some(next.clone())))
                }))
            }
            (RemoteOp::Changes { .. }, Ok(Reply::Changes { cursor, more, .. })) => Some(if *more {
                PageReply::More(PageRequest::Changes(Some(cursor.clone())))
            } else {
                PageReply::End
            }),
            (RemoteOp::List { .. } | RemoteOp::Changes { .. }, _) => Some(PageReply::Fault),
            _ => None,
        };
        Some(ReplyEvidence {
            prior_cut: self.devices[dev]
                .engine
                .state()
                .history
                .accepted_cursor
                .clone(),
            stored: match result {
                Ok(Reply::Stored { version, receipt }) => receipt
                    .as_ref()
                    .and_then(|receipt| {
                        self.remote
                            .write_log()
                            .iter()
                            .rev()
                            .find(|write| write.key == receipt.key)
                    })
                    .map(|write| write.version.clone())
                    .or_else(|| version.clone()),
                _ => None,
            },
            fault: result.as_ref().err().cloned(),
            page,
            files: self.file_read_evidence(op, result),
        })
    }

    fn file_read_evidence(&self, op: &RemoteOp, result: &Result<Reply, Fault>) -> FileReadEvidence {
        let log = self.remote.write_log();
        let mut evidence = FileReadEvidence::default();
        let mut row = |key: &Key, version: &Version| {
            if key.is_file()
                && let Some(seq) = version_seq(log, key, version)
            {
                evidence.shown.insert(key.clone(), seq);
            }
        };
        match (op, result) {
            (RemoteOp::List { prefix, after }, Ok(Reply::Listed { items, next, .. })) => {
                for item in items {
                    row(&item.key, &item.version);
                }
                for (key, version) in self.remote.file_versions() {
                    if prefix.matches(key)
                        && after.as_ref().is_none_or(|after| after < key)
                        && next.as_ref().is_none_or(|last| key <= last)
                        && self.remote.withholding_metadata(key)
                        && let Some(through) = version_seq(log, key, version)
                    {
                        evidence.withhold_through(key, 1, through);
                    }
                }
            }
            (RemoteOp::Changes { prefix, since }, Ok(Reply::Changes { items, cursor, .. })) => {
                for item in items {
                    if let crate::remote::Change::Now(item) = item {
                        row(&item.key, &item.version);
                    }
                }
                let start = since
                    .as_ref()
                    .and_then(decode_cursor)
                    .map_or(0, |(_, seq, _)| seq);
                let (_, end, _) = decode_cursor(cursor).expect("mem remote cursor");
                for write in log
                    .iter()
                    .filter(|write| start < write.seq && write.seq <= end)
                {
                    let key = &write.key;
                    if key.is_file() && prefix.matches(key) && self.remote.withholding_metadata(key)
                    {
                        evidence.withhold_through(key, write.seq, write.seq);
                    }
                }
            }
            (RemoteOp::Get { key } | RemoteOp::GetRange { key, .. }, result) if key.is_file() => {
                evidence.body = true;
                if let Ok(Reply::Object { version, .. } | Reply::Range { version, .. }) = result {
                    row(key, version);
                }
                if self.remote.withholding_body(key, result)
                    && let Some(through) = log
                        .iter()
                        .rev()
                        .find(|write| &write.key == key)
                        .map(|write| write.seq)
                {
                    evidence.withhold_through(key, 1, through);
                }
            }
            _ => {}
        }
        evidence
    }

    pub(super) fn observe_read_path_reply(
        &mut self,
        dev: usize,
        landed: bool,
        evidence: Option<ReplyEvidence>,
    ) {
        let (Some(trace), Some(evidence)) = (&mut self.read_path, evidence) else {
            return;
        };
        let device = &mut trace.devices[dev];
        if landed {
            let denied = if evidence.files.body {
                &mut device.denied_bodies
            } else {
                &mut device.denied_metadata
            };
            for (key, seq) in evidence.files.shown {
                if let Some(denied) = denied.get_mut(&key) {
                    denied.retain_mut(|range| {
                        *range = (*range.start()).max(seq + 1)..=*range.end();
                        !range.is_empty()
                    });
                }
            }
            for (key, range) in evidence.files.denied {
                let denied = denied.entry(key).or_default();
                if !denied.contains(&range) {
                    denied.push(range);
                }
            }
        }
        let engine = &self.devices[dev].engine;
        let state = engine.state();
        record_pending(device, state, self.remote.write_log());
        if landed
            && self.hosted
            && let Some(version) = evidence.stored
            && let Some(write) = self
                .remote
                .write_log()
                .iter()
                .rev()
                .find(|write| write.version == version && write.key.is_file())
            && let Some(id) = decode_id(write.key.id())
            && let Some((stamp, _)) = opened_stamp(&self.keys, &write.key, &write.bytes)
            && state.history.floors.get(&id) == Some(&stamp)
        {
            device.own_acked.insert(id, stamp);
        }
        if matches!(evidence.fault, Some(Fault::StaleEpoch)) {
            let held = engine
                .status(Self::device_governor(
                    &self.hosted_gov,
                    &self.clock,
                    &self.gov,
                    dev,
                ))
                .epoch_held;
            self.trace
                .push(format!("{} d{dev} StaleEpoch held={held}", self.op));
        }
        if matches!(evidence.page, Some(PageReply::Fault)) {
            if let Some(request) = &device.fetch.request
                && !device.fetch.failed_pages.contains(request)
            {
                device.fetch.failed_pages.push(request.clone());
            }
            device.fetch.retrying_page = true;
        }
        if landed
            && matches!(evidence.page, Some(PageReply::More(_) | PageReply::End))
            && let Some(request) = &device.fetch.request
        {
            device.fetch.failed_pages.retain(|failed| failed != request);
        }
        if state.history.accepted_cursor != evidence.prior_cut {
            device.faulted_cut = if !device.fetch.failed_pages.is_empty() {
                state.history.accepted_cursor.clone()
            } else {
                None
            };
        }
        if landed && let Some(page @ (PageReply::More(_) | PageReply::End)) = evidence.page {
            device.fetch.landed_since_save = device.fetch.landed_since_save.saturating_add(1);
            device.fetch.next = match page {
                PageReply::More(next) => Some(next),
                _ => None,
            };
            device.fetch.retrying_page = false;
            if device.crash_after == Some(device.fetch.landed_since_save) {
                let pages = device.fetch.landed_since_save;
                self.trace
                    .push(format!("{} d{dev} crash after {pages} pages", self.op));
                self.crash(dev);
                return;
            }
        }
        if engine
            .status(Self::device_governor(
                &self.hosted_gov,
                &self.clock,
                &self.gov,
                dev,
            ))
            .stage
            != RoundStage::Fetch
        {
            device.fetch.active = false;
            if let Some(key) = device.hot_key.take() {
                trace.gets.remove(&key);
            }
        }
    }

    pub(super) fn observe_read_path_persist(&mut self, dev: usize, bytes: &[u8]) {
        let Some(trace) = &mut self.read_path else {
            return;
        };
        let device = &mut trace.devices[dev];
        device.fetch.landed_since_save = 0;
        device.own_acked.clear();
        let image = read_saved(bytes).expect("sim persist emitted a state");
        record_pending(device, &image, self.remote.write_log());
        let previous =
            read_saved(&self.devices[dev].saved.0).and_then(|image| image.history.accepted_cursor);
        let Some(cursor) = &image.history.accepted_cursor else {
            return;
        };
        if previous.as_ref() == Some(cursor) {
            return;
        }
        let (_, seq, _) = decode_cursor(cursor).expect("mem remote cursor");
        let live_keys = self.remote.file_keys_at(seq);
        let mut floors = BTreeMap::<[u8; 16], (Stamp, bool, &WriteEntry)>::new();
        for write in self
            .remote
            .write_log()
            .iter()
            .take_while(|write| write.seq <= seq)
        {
            if !live_keys.contains(&write.key) {
                continue;
            }
            let id = decode_id(write.key.id()).expect("file id");
            if let Some((stamp, live)) = opened_stamp(&self.keys, &write.key, &write.bytes) {
                let floor = floors
                    .entry(id)
                    .or_insert_with(|| (stamp.clone(), live, write));
                floor.0 = floor.0.clone().max(stamp);
                floor.1 = live;
                floor.2 = write;
            }
        }
        let mut required = Vec::new();
        for (id, (stamp, live, write)) in floors {
            if !live {
                continue;
            }
            let denied = [&device.denied_metadata, &device.denied_bodies]
                .into_iter()
                .filter_map(|denied| denied.get(&write.key))
                .flatten()
                .any(|range| range.contains(&write.seq));
            if denied {
                if image
                    .history
                    .floors
                    .get(&id)
                    .is_none_or(|floor| floor < &stamp)
                {
                    trace.findings.push(finding(
                        "F1-injected",
                        self.op,
                        dev,
                        &format!("seq {seq}: {} live floor below the cut", write.key.as_str()),
                    ));
                }
            } else {
                required.push((id, stamp));
            }
        }
        for detail in check::cut(
            &image.history,
            device.faulted_cut.as_ref() == Some(cursor),
            required,
        ) {
            trace
                .findings
                .push(finding("F1", self.op, dev, &format!("seq {seq}: {detail}")));
        }
    }

    pub(super) fn reset_read_path_fetch(&mut self, dev: usize) {
        if let Some(trace) = &mut self.read_path {
            let device = &mut trace.devices[dev];
            device.fetch = FetchSeen::default();
            device.faulted_cut = None;
            device.crash_after = None;
            device.own_acked.clear();
            if let Some(key) = device.hot_key.take() {
                trace.gets.remove(&key);
            }
        }
    }

    pub(super) fn begin_read_path_drive(&mut self, dev: usize) {
        if let Some(trace) = &mut self.read_path {
            let device = &mut trace.devices[dev];
            device.hot_gets_in_drive = 0;
            device.wait = false;
            device.asked = false;
        }
    }

    pub(super) fn observe_read_path_wait(&mut self, dev: usize, step: &Step) {
        if let Some(trace) = &mut self.read_path {
            let device = &mut trace.devices[dev];
            device.wait = matches!(step, Step::Wait(Some(_)));
            device.asked = matches!(step, Step::Ask(_));
        }
    }

    pub(super) fn observe_read_path_bound(&mut self, dev: usize) {
        if let Some(trace) = &mut self.read_path {
            let device = &mut trace.devices[dev];
            let hot = device.hot_gets_in_drive;
            if let Some(key) = device.hot_key.take() {
                trace.gets.remove(&key);
            }
            if hot > 1
                && self.devices[dev]
                    .engine
                    .status(Self::device_governor(
                        &self.hosted_gov,
                        &self.clock,
                        &self.gov,
                        dev,
                    ))
                    .stage
                    == RoundStage::Fetch
            {
                trace.findings.push(finding(
                    "F4",
                    self.op,
                    dev,
                    &format!("fetch exhausted the drive bound after {hot} GETs racing a hot key"),
                ));
            }
        }
    }

    pub(super) fn heal_read_path(&mut self) {
        if let Some(trace) = &mut self.read_path {
            trace.pages.clear();
            trace.gets.clear();
            for device in &mut trace.devices {
                device.crash_after = None;
            }
        }
    }

    pub(super) fn observe_read_path_stalls(&mut self) {
        let Some(trace) = &mut self.read_path else {
            return;
        };
        for (dev, device) in self.devices.iter().enumerate().filter(|(_, d)| d.joined) {
            let observed = &trace.devices[dev];
            let status = device.engine.status(Self::device_governor(
                &self.hosted_gov,
                &self.clock,
                &self.gov,
                dev,
            ));
            let state = device.engine.state();
            let converged = !status.local_pending
                && self.remote.file_versions().all(|(key, version)| {
                    state
                        .entries
                        .get(key)
                        .is_some_and(|entry| &entry.version == version)
                });
            let held = observed.asked
                || status.pause.is_some()
                || status.relist_paused
                || status.epoch_held
                || status.stopped.is_some()
                || status.state_not_saved
                || status.history_hold.is_some()
                || status.key_notices.iter().any(|notice| {
                    matches!(
                        notice.kind.home(),
                        crate::plan::Home::Row | crate::plan::Home::Sheet
                    )
                })
                || status.notices.iter().any(|notice| {
                    matches!(
                        notice.kind,
                        RoundKind::ReadsParkedUpdate
                            | RoundKind::WritesParked413
                            | RoundKind::HistoryEvidenceCapacity
                    )
                });
            if check::stall(converged, held, observed.wait) {
                trace.findings.push(finding(
                    "F4",
                    self.op,
                    dev,
                    "after 12 healed passes: behind, no visible hold or wake",
                ));
            }
        }
    }
}

fn finding(check: &'static str, op: usize, dev: usize, detail: &str) -> Finding {
    Finding {
        check,
        detail: format!("op {op} d{dev}: {detail}"),
    }
}

fn read_saved(bytes: &[u8]) -> Option<SyncState> {
    (!bytes.is_empty()).then(|| SyncState::parse(bytes).expect("sim saved state parses"))
}

fn version_seq(log: &[WriteEntry], key: &Key, version: &Version) -> Option<u64> {
    log.iter()
        .rev()
        .find(|entry| &entry.key == key && &entry.version == version)
        .map(|entry| entry.seq)
}

fn record_pending(device: &mut DeviceReadPath, state: &SyncState, log: &[WriteEntry]) {
    for (key, pending) in &state.pending {
        if let Some(seq) = version_seq(log, key, &pending.version) {
            let seen = device.pending.entry(key.clone()).or_default();
            *seen = (*seen).max(seq);
        }
    }
}

fn opened_stamp(keys: &VaultKeys, key: &Key, bytes: &[u8]) -> Option<(Stamp, bool)> {
    match crate::vault::open(keys, key, bytes).ok()? {
        Opened::File(file) => Some((file.meta.stamp, true)),
        Opened::Tomb(tomb) => Some((tomb.stamp, false)),
    }
}

#[cfg(test)]
mod tests;
