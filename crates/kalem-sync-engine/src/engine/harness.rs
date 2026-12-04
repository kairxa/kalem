use std::collections::{BTreeMap, BTreeSet};

use zeroize::Zeroizing;

use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
use crate::crypto::secret::{BlobKey, ContentKey, IdentKey, NameKey, ProjectKey};
use crate::engine::{AskId, Binding, Choice, DRIVE_BOUND, Engine, Event, Io, PersistFailed, Step};
use crate::gov::Governor;
use crate::local::{ApplyBatch, Hint, Local, LocalOp, Scope};
use crate::model::{DeviceId, Ident, Key, Millis, Origin, Version};
use crate::plan::Config;
use crate::remote::mem::MemRemote;
use crate::remote::{Cond, Fault, Prefix, RemoteExec, RemoteOp, Reply};
use crate::sim::local::{MemLocal, MemLocalConfig};
use crate::state::SyncState;
use crate::vault::VaultKeys;

pub fn vault_keys() -> VaultKeys {
    let pk = ProjectKey::from_bytes(Zeroizing::new([0x5au8; 32]));
    VaultKeys {
        rpid: "a".repeat(26),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    }
}

pub fn scope_fn(path: &str) -> bool {
    path.starts_with("manuscript/")
        || path.starts_with("trash/")
        || path.starts_with("research/")
        || path.starts_with("codex/")
}

pub fn line_fn(_path: &str, bytes: &[u8]) -> Option<Ident> {
    let text = std::str::from_utf8(bytes).unwrap_or("");
    for raw in text.lines() {
        let cut = raw.split(" #").next().unwrap_or(raw);
        let cut = cut.trim();
        if let Some(rest) = cut.strip_prefix("id:") {
            let value = rest.trim().trim_matches('"').trim_matches('\'');
            return Ident::parse(value);
        }
    }
    None
}

pub fn config(app: &str) -> Config {
    Config::new(1, app.to_owned(), scope_fn, line_fn, 1_000_000, None)
}

pub fn device(text: &str) -> DeviceId {
    DeviceId::parse(text).expect("a test device")
}

pub fn fresh_state(text: &str) -> SyncState {
    SyncState {
        device: device(text),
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
    }
}

pub fn scene(id: &str, body: &str) -> Vec<u8> {
    format!("---\nid: {id}\n---\n{body}\n").into_bytes()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OpCounts {
    pub puts: usize,
    pub gets: usize,
    pub lists: usize,
    pub uploads: usize,
    pub ranges: usize,
    pub scans: usize,
    pub persists: usize,
}

pub struct Device {
    pub local: MemLocal,
    pub engine: Engine,
    pub first_sync: bool,
    pub id: String,
    pub app: String,
    pub object_max: Option<u64>,
}

pub struct Harness {
    pub remote: MemRemote,
    pub gov: Governor,
    pub devices: Vec<Device>,
    pub saved: Vec<(Vec<u8>, u64)>,
    pub fail_persist: Vec<usize>,
    pub counts: Vec<OpCounts>,
    pub put_keys: Vec<Vec<Key>>,
    pub put_bodies: Vec<Vec<Vec<u8>>>,
    pub part_sends: Vec<Vec<(u32, Vec<u8>)>>,
    pub refused_blob_puts: Vec<usize>,
    pub now: u64,
    pub rng_state: u64,
    pub keys: VaultKeys,
    pub app: String,
    pub last_local: Option<LocalOp>,
    pub crash_hook: Option<CrashHook>,
    pub crashed: bool,
    pub effect_counts: Vec<u64>,
    pub effect_kinds: Vec<Vec<EffectKind>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashHook {
    AfterEffect { dev: usize, at: u64 },
    CommitWithoutFinish { dev: usize, at: u64 },
    ApplyPrefix { dev: usize, at: u64, keep: usize },
}

impl CrashHook {
    fn dev(self) -> usize {
        match self {
            CrashHook::AfterEffect { dev, .. }
            | CrashHook::CommitWithoutFinish { dev, .. }
            | CrashHook::ApplyPrefix { dev, .. } => dev,
        }
    }

    fn at(self) -> u64 {
        match self {
            CrashHook::AfterEffect { at, .. }
            | CrashHook::CommitWithoutFinish { at, .. }
            | CrashHook::ApplyPrefix { at, .. } => at,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectKind {
    Scan,
    Read,
    Apply { ops: usize },
    Put,
    Get,
    List,
    Upload,
    Range,
    Persist,
}

impl Harness {
    pub fn new(hosted: bool) -> Self {
        Self {
            remote: if hosted {
                MemRemote::hosted()
            } else {
                MemRemote::list_only(7)
            },
            gov: Governor::new(),
            devices: Vec::new(),
            saved: Vec::new(),
            fail_persist: Vec::new(),
            counts: Vec::new(),
            put_keys: Vec::new(),
            put_bodies: Vec::new(),
            part_sends: Vec::new(),
            refused_blob_puts: Vec::new(),
            now: 0,
            rng_state: 0x1234_5678_9abc_def1,
            keys: vault_keys(),
            app: "1.0.0".to_owned(),
            last_local: None,
            crash_hook: None,
            crashed: false,
            effect_counts: Vec::new(),
            effect_kinds: Vec::new(),
        }
    }

    pub fn at(&self) -> Millis {
        Millis::from_u64(self.now)
    }

    fn engine_keys(&self) -> VaultKeys {
        VaultKeys {
            rpid: self.keys.rpid.clone(),
            content: ContentKey::from_bytes(Zeroizing::new(*self.keys.content.expose())),
            name: NameKey::from_bytes(Zeroizing::new(*self.keys.name.expose())),
            blob: BlobKey::from_bytes(Zeroizing::new(*self.keys.blob.expose())),
            ident: IdentKey::from_bytes(Zeroizing::new(*self.keys.ident.expose())),
        }
    }

    pub fn add_device(&mut self, first_sync: bool) -> usize {
        let n = self.devices.len();
        let mut id = String::from("dev");
        let mut rest = n;
        for _ in 0..5 {
            id.push((b'a' + (rest % 26) as u8) as char);
            rest /= 26;
        }
        let local = MemLocal::new(MemLocalConfig {
            seed: 100 + n as u64,
            case_insensitive: false,
            history: true,
            project_id: Some("p1".to_owned()),
        });
        let caps = self.remote.caps();
        let bind = Binding {
            remote_project_id: Some("p1".to_owned()),
            first_sync,
        };
        let engine = Engine::new(
            fresh_state(&id),
            0,
            self.engine_keys(),
            bind,
            caps,
            config(&self.app),
        )
        .expect("the caps honour conditions");
        self.devices.push(Device {
            local,
            engine,
            first_sync,
            id,
            app: self.app.clone(),
            object_max: None,
        });
        self.saved.push((Vec::new(), 0));
        self.fail_persist.push(0);
        self.counts.push(OpCounts::default());
        self.put_keys.push(Vec::new());
        self.put_bodies.push(Vec::new());
        self.part_sends.push(Vec::new());
        self.refused_blob_puts.push(0);
        self.effect_counts.push(0);
        self.effect_kinds.push(Vec::new());
        n
    }

    pub fn drive(&mut self, dev: usize) -> Step {
        self.drive_bounded(dev, DRIVE_BOUND)
    }

    pub fn drive_bounded(&mut self, dev: usize, bound: u64) -> Step {
        let saved_local = self.last_local.take();
        for _ in 0..bound {
            let staged = self.poll_step(dev);
            if let Some(hook) = self.crash_hook
                && hook.dev() == dev
                && self.effect_counts[dev] + 1 == hook.at()
            {
                match (hook, &staged) {
                    (CrashHook::CommitWithoutFinish { .. }, Step::Io(Io::Remote(op))) => {
                        let op = op.clone();
                        self.exec_remote_without_finish(dev, &op);
                        self.crash_hook = None;
                        self.crashed = true;
                        self.crash_or_fresh(dev);
                        continue;
                    }
                    (
                        CrashHook::ApplyPrefix { keep, .. },
                        Step::Io(Io::Local(LocalOp::Apply(batch))),
                    ) if batch.ops.len() > keep => {
                        let batch = batch.clone();
                        self.exec_apply_prefix(dev, &batch, keep);
                        self.crash_hook = None;
                        self.crashed = true;
                        self.crash_or_fresh(dev);
                        continue;
                    }
                    (CrashHook::AfterEffect { .. }, _) => {}
                    _ => {
                        assert!(
                            matches!(staged, Step::Ask(_) | Step::Wait(_)),
                            "the hooked effect polls its shape, not {staged:?}"
                        );
                    }
                }
            }
            match self.run_staged(dev, staged) {
                Some(terminal) => {
                    self.last_local = saved_local;
                    return terminal;
                }
                None => {
                    self.effect_counts[dev] += 1;
                    if let Some(CrashHook::AfterEffect {
                        dev: target_dev,
                        at: target,
                    }) = self.crash_hook
                        && target_dev == dev
                        && self.effect_counts[dev] == target
                    {
                        self.crash_hook = None;
                        self.crashed = true;
                        self.crash_or_fresh(dev);
                    }
                }
            }
        }
        let terminal = match self.poll_step(dev) {
            terminal @ (Step::Ask(_) | Step::Wait(_)) => terminal,
            Step::Io(_) | Step::Persist { .. } => {
                let at = self.at();
                self.devices[dev].engine.abort_round();
                Step::Wait(self.devices[dev].engine.wake(at, &self.gov))
            }
        };
        self.last_local = saved_local;
        terminal
    }

    pub fn drive_all(&mut self) -> Vec<(usize, crate::plan::Ask)> {
        let mut asks = Vec::new();
        for dev in 0..self.devices.len() {
            if let Step::Ask(ask) = self.drive(dev) {
                asks.push((dev, ask));
            }
        }
        asks
    }

    pub fn settle_answering(&mut self, reask: fn(&crate::plan::Ask) -> Choice) {
        for _ in 0..50 {
            let mut quiet = true;
            for dev in 0..self.devices.len() {
                match self.drive(dev) {
                    Step::Wait(_) => {}
                    Step::Ask(ask) => {
                        let id = match &ask {
                            crate::plan::Ask::BulkDelete { .. } => AskId::BulkDelete,
                            crate::plan::Ask::FirstSync { .. } => AskId::FirstSync,
                            crate::plan::Ask::RemoteMissing { key } => {
                                AskId::RemoteMissing(key.clone())
                            }
                            crate::plan::Ask::OlderCopy { key, .. } => {
                                AskId::OlderCopy(key.clone())
                            }
                        };
                        self.answer(dev, id, reask(&ask));
                        quiet = false;
                    }
                    _ => quiet = false,
                }
            }
            if quiet {
                return;
            }
        }
        panic!("the devices never settled");
    }

    pub fn settle(&mut self) {
        for _ in 0..50 {
            let mut quiet = true;
            for dev in 0..self.devices.len() {
                match self.drive(dev) {
                    Step::Wait(_) => {}
                    Step::Ask(ask) => panic!("unexpected ask: {ask:?}"),
                    _ => quiet = false,
                }
            }
            if quiet {
                return;
            }
        }
        panic!("the devices never settled");
    }

    pub fn advance(&mut self, ms: u64) {
        self.now += ms;
    }

    pub fn poll(&mut self, dev: usize) {
        let at = self.at();
        let events = self.devices[dev].local.poll(at);
        for event in events {
            self.devices[dev].engine.event(at, Event::Local(event));
        }
    }

    pub fn ping(&mut self, dev: usize) {
        let at = self.at();
        self.devices[dev].engine.event(at, Event::RemoteMoved);
    }

    pub fn ping_all(&mut self) {
        for dev in 0..self.devices.len() {
            self.ping(dev);
        }
    }

    pub fn hint(&mut self, dev: usize, hint: Hint) {
        let at = self.at();
        self.devices[dev].engine.event(at, Event::Hint(hint));
    }

    pub fn app_updated(&mut self, dev: usize, version: &str) {
        let at = self.at();
        self.devices[dev].app = version.to_owned();
        self.devices[dev].engine.event(
            at,
            Event::AppUpdated {
                version: version.to_owned(),
            },
        );
    }

    pub fn object_max(&mut self, dev: usize, max: Option<u64>) {
        let at = self.at();
        self.devices[dev].object_max = max;
        self.devices[dev]
            .engine
            .event(at, Event::ObjectMaxChanged { max });
    }

    pub fn answer(&mut self, dev: usize, id: AskId, choice: Choice) {
        let at = self.at();
        self.devices[dev]
            .engine
            .event(at, Event::Answer(id, choice));
    }

    pub fn write(&mut self, dev: usize, path: &str, bytes: Vec<u8>, origin: Origin) {
        let at = self.at();
        self.devices[dev].local.write(at, path, bytes, origin);
        self.poll(dev);
    }

    pub fn lock(&mut self, dev: usize, path: &str) {
        self.devices[dev].local.set_locked(path, true);
    }

    pub fn delete(&mut self, dev: usize, path: &str, origin: Origin) {
        let at = self.at();
        self.devices[dev].local.delete(at, path, origin);
        self.poll(dev);
    }

    pub fn rename(&mut self, dev: usize, from: &str, to: &str, origin: Origin) {
        let at = self.at();
        self.devices[dev].local.rename(at, from, to, origin);
        self.poll(dev);
    }

    pub fn conflict_copies(&self, dev: usize) -> Vec<Vec<u8>> {
        self.devices[dev]
            .local
            .list_prefix(".kalem/conflicts/")
            .iter()
            .filter(|path| !path.ends_with(".json"))
            .map(|path| {
                self.devices[dev]
                    .local
                    .get(path)
                    .expect("copy bytes")
                    .to_vec()
            })
            .collect()
    }

    pub fn plant_rule2(
        &mut self,
        key: &Key,
        path: &str,
        ident: Option<Ident>,
        body: Vec<u8>,
    ) -> Version {
        let listed = self.remote.exec(&RemoteOp::List {
            prefix: Prefix::F,
            after: None,
        });
        let Ok(Reply::Listed { items, .. }) = listed else {
            panic!("the listing lists");
        };
        let current = items
            .iter()
            .find(|item| &item.key == key)
            .expect("the key lists")
            .version
            .clone();
        let meta = crate::meta::FileMeta {
            path: path.to_owned(),
            stamp: crate::model::Stamp {
                counter: 99,
                device: device("dbbbbbbb"),
            },
            base: None,
            size: body.len() as u64,
            blake3: crate::model::B3::of(&body),
            deflate: false,
            blob: None,
            ident,
            rule: 2,
        };
        let sealed =
            crate::vault::seal_file(&self.keys, key, &meta, &body).expect("the fixture seals");
        let stored = self.remote.exec(&RemoteOp::Put {
            epoch: None,
            key: key.clone(),
            cond: Cond::IfMatch(current),
            body: sealed,
        });
        let Ok(Reply::Stored {
            version: Some(version),
            ..
        }) = stored
        else {
            panic!("the newer version plants");
        };
        version
    }

    pub fn plant_file(
        &mut self,
        key: &Key,
        path: &str,
        ident: Option<Ident>,
        body: Vec<u8>,
    ) -> Version {
        let meta = crate::meta::FileMeta {
            path: path.to_owned(),
            stamp: crate::model::Stamp {
                counter: 1,
                device: device("dbbbbbbb"),
            },
            base: None,
            size: body.len() as u64,
            blake3: crate::model::B3::of(&body),
            deflate: false,
            blob: None,
            ident,
            rule: crate::meta::RULE,
        };
        let sealed =
            crate::vault::seal_file(&self.keys, key, &meta, &body).expect("the fixture seals");
        let stored = self.remote.exec(&RemoteOp::Put {
            epoch: None,
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed,
        });
        let Ok(Reply::Stored {
            version: Some(version),
            ..
        }) = stored
        else {
            panic!("the planted version stores");
        };
        version
    }

    pub fn crash(&mut self, dev: usize) {
        self.crash_inner(dev, false);
    }

    #[cfg(test)]
    pub fn crash_dropping_saved_floors(&mut self, dev: usize) {
        self.crash_inner(dev, true);
    }

    fn crash_inner(&mut self, dev: usize, drop_saved_floors: bool) {
        let (bytes, floor) = self.saved[dev].clone();
        assert!(!bytes.is_empty(), "nothing persisted to crash from");
        let state = if drop_saved_floors {
            #[cfg(test)]
            {
                SyncState::parse_dropping_saved_floors(&bytes).expect("the saved state parses")
            }
            #[cfg(not(test))]
            {
                unreachable!("mutant reload is test-only")
            }
        } else {
            SyncState::parse(&bytes).expect("the saved state parses")
        };
        let caps = self.remote.caps();
        let first_sync = self.devices[dev].first_sync;
        let bind = Binding {
            remote_project_id: Some("p1".to_owned()),
            first_sync,
        };
        let id = self.devices[dev].id.clone();
        let _ = id;
        let app = self.devices[dev].app.clone();
        let engine = Engine::new(state, floor, self.engine_keys(), bind, caps, config(&app))
            .expect("the caps honour conditions");
        let local = std::mem::replace(
            &mut self.devices[dev].local,
            MemLocal::new(MemLocalConfig {
                seed: 0,
                case_insensitive: false,
                history: true,
                project_id: Some("p1".to_owned()),
            }),
        );
        self.devices[dev].local = local.reopen();
        self.devices[dev].engine = engine;
        let max = self.devices[dev].object_max;
        let at = self.at();
        self.devices[dev]
            .engine
            .event(at, Event::ObjectMaxChanged { max });
    }

    pub(super) fn poll_step(&mut self, dev: usize) -> Step {
        let at = self.at();
        if self.devices[dev].engine.has_retry_tap() && self.gov.retry(at) {
            self.devices[dev].engine.take_retry_tap();
            self.devices[dev].engine.apply_retry();
        }
        let device = &mut self.devices[dev];
        let mut state = self.rng_state;
        let mut rng = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let step = device.engine.poll(at, &self.gov, &mut rng);
        self.rng_state = state;
        step
    }

    pub fn step(&mut self, dev: usize) -> Option<Step> {
        let staged = self.poll_step(dev);
        self.run_staged(dev, staged)
    }

    pub(super) fn run_staged(&mut self, dev: usize, step: Step) -> Option<Step> {
        let at = self.at();
        match step {
            Step::Io(Io::Local(op)) => {
                if matches!(op, LocalOp::Scan { .. }) {
                    self.counts[dev].scans += 1;
                }
                self.effect_kinds[dev].push(match &op {
                    LocalOp::Scan { .. } => EffectKind::Scan,
                    LocalOp::Read(_)
                    | LocalOp::StageFirstSync { .. }
                    | LocalOp::CleanFirstSync(_)
                    | LocalOp::History(_) => EffectKind::Read,
                    LocalOp::Apply(batch) => EffectKind::Apply {
                        ops: batch.ops.len(),
                    },
                });
                self.last_local = Some(op.clone());
                let reply = self.devices[dev].local.exec(&op);
                self.devices[dev]
                    .engine
                    .finish(at, crate::engine::Done::Local(reply));
                None
            }
            Step::Io(Io::Remote(op)) => {
                match &op {
                    RemoteOp::HistoryAppend { .. } => {
                        panic!("History sending is outside this harness")
                    }
                    RemoteOp::Put { key, body, .. }
                    | RemoteOp::HistoryBlobCreate { key, body, .. } => {
                        self.counts[dev].puts += 1;
                        self.effect_kinds[dev].push(EffectKind::Put);
                        self.put_keys[dev].push(key.clone());
                        self.put_bodies[dev].push(body.bytes().to_vec());
                    }
                    RemoteOp::Get { .. } => {
                        self.counts[dev].gets += 1;
                        self.effect_kinds[dev].push(EffectKind::Get);
                    }
                    RemoteOp::List { .. } | RemoteOp::Changes { .. } => {
                        self.counts[dev].lists += 1;
                        self.effect_kinds[dev].push(EffectKind::List);
                    }
                    RemoteOp::UploadPart { n, body, .. } => {
                        self.counts[dev].uploads += 1;
                        self.effect_kinds[dev].push(EffectKind::Upload);
                        self.part_sends[dev].push((*n, body.bytes().to_vec()));
                    }
                    RemoteOp::UploadCreate { .. }
                    | RemoteOp::UploadComplete { .. }
                    | RemoteOp::UploadAbort { .. } => {
                        self.counts[dev].uploads += 1;
                        self.effect_kinds[dev].push(EffectKind::Upload);
                    }
                    RemoteOp::GetRange { .. } => {
                        self.counts[dev].ranges += 1;
                        self.effect_kinds[dev].push(EffectKind::Range);
                    }
                }
                let response = self.remote.exec_proven(&op);
                if let RemoteOp::Put { key, .. } = &op
                    && key.as_str().starts_with("b/")
                    && matches!(response.result, Err(Fault::NoResend { .. }))
                {
                    self.refused_blob_puts[dev] += 1;
                }
                let mut state = self.rng_state;
                let mut rng = || {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    state
                };
                let judged = self.devices[dev].engine.judge_remote(response);
                let account_stamp = judged.account_stamp();
                self.gov.report_judged(at, &op, &judged, &mut rng);
                self.rng_state = state;
                self.devices[dev].engine.finish_judged(at, judged);
                if self.devices[dev].engine.take_bulk_grant() {
                    self.gov.add_day_allowance(at, 0);
                }
                if self.devices[dev].engine.take_quota_delete() {
                    self.gov.note_quota_delete(at, account_stamp);
                }
                None
            }
            Step::Persist { state, floor } => {
                self.counts[dev].persists += 1;
                self.effect_kinds[dev].push(EffectKind::Persist);
                let result = if self.fail_persist[dev] > 0 {
                    self.fail_persist[dev] -= 1;
                    Err(PersistFailed(std::io::ErrorKind::Other))
                } else {
                    self.saved[dev] = (state, floor);
                    Ok(())
                };
                self.devices[dev]
                    .engine
                    .finish(at, crate::engine::Done::Persisted(result));
                None
            }
            terminal @ (Step::Ask(_) | Step::Wait(_)) => Some(terminal),
        }
    }

    pub fn commit_remote_without_finish(&mut self, dev: usize) -> RemoteOp {
        let op = loop {
            match self.poll_step(dev) {
                Step::Io(Io::Remote(op)) => break op,
                Step::Io(_) | Step::Persist { .. } => {
                    let done = self.step(dev);
                    assert!(done.is_none(), "an effect runs, not {done:?}");
                }
                other => panic!("a remote op to commit, not {other:?}"),
            }
        };
        self.exec_remote_without_finish(dev, &op);
        op
    }

    fn exec_remote_without_finish(&mut self, dev: usize, op: &RemoteOp) {
        let at = self.at();
        match op {
            RemoteOp::HistoryAppend { .. } => panic!("History sending is outside this harness"),
            RemoteOp::Put { key, body, .. } | RemoteOp::HistoryBlobCreate { key, body, .. } => {
                self.counts[dev].puts += 1;
                self.put_keys[dev].push(key.clone());
                self.put_bodies[dev].push(body.bytes().to_vec());
            }
            RemoteOp::Get { .. } => self.counts[dev].gets += 1,
            RemoteOp::List { .. } | RemoteOp::Changes { .. } => {
                self.counts[dev].lists += 1;
            }
            RemoteOp::UploadPart { n, body, .. } => {
                self.counts[dev].uploads += 1;
                self.part_sends[dev].push((*n, body.bytes().to_vec()));
            }
            RemoteOp::UploadCreate { .. }
            | RemoteOp::UploadComplete { .. }
            | RemoteOp::UploadAbort { .. } => {
                self.counts[dev].uploads += 1;
            }
            RemoteOp::GetRange { .. } => self.counts[dev].ranges += 1,
        }
        let result = self.remote.exec(op);
        if let RemoteOp::Put { key, .. } = op
            && key.as_str().starts_with("b/")
            && matches!(result, Err(Fault::NoResend { .. }))
        {
            self.refused_blob_puts[dev] += 1;
        }
        let mut state = self.rng_state;
        let mut rng = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let judged = self.devices[dev].engine.judge_remote(result.into());
        self.gov.report_judged(at, op, &judged, &mut rng);
        self.rng_state = state;
    }

    pub fn apply_prefix_without_finish(&mut self, dev: usize, keep: usize) -> ApplyBatch {
        let batch = loop {
            match self.poll_step(dev) {
                Step::Io(Io::Local(LocalOp::Apply(batch))) => break batch,
                Step::Io(_) | Step::Persist { .. } => {
                    let done = self.step(dev);
                    assert!(done.is_none(), "an effect runs, not {done:?}");
                }
                other => panic!("an apply batch to split, not {other:?}"),
            }
        };
        assert!(
            batch.ops.len() > keep,
            "the batch holds more than {keep} ops, got {}",
            batch.ops.len()
        );
        self.exec_apply_prefix(dev, &batch, keep);
        batch
    }

    fn exec_apply_prefix(&mut self, dev: usize, batch: &ApplyBatch, keep: usize) {
        let prefix = ApplyBatch {
            first_sync_prior: Default::default(),
            checkpoint: batch.checkpoint,
            ops: batch.ops[..keep].to_vec(),
            opaque: batch.opaque.clone(),
        };
        self.last_local = Some(LocalOp::Apply(prefix.clone()));
        let _ = self.devices[dev].local.exec(&LocalOp::Apply(prefix));
    }

    pub fn lose_state(&mut self, dev: usize) {
        let floor = self.saved[dev].1;
        self.saved[dev] = (Vec::new(), floor);
        let id = self.devices[dev].id.clone();
        let state = fresh_state(&id);
        let caps = self.remote.caps();
        let bind = Binding {
            remote_project_id: Some("p1".to_owned()),
            first_sync: true,
        };
        let app = self.devices[dev].app.clone();
        let engine = Engine::new(state, floor, self.engine_keys(), bind, caps, config(&app))
            .expect("the caps honour conditions");
        self.devices[dev].first_sync = true;
        self.devices[dev].engine = engine;
        let max = self.devices[dev].object_max;
        let at = self.at();
        self.devices[dev]
            .engine
            .event(at, Event::ObjectMaxChanged { max });
    }

    pub fn crash_or_fresh(&mut self, dev: usize) {
        if self.saved[dev].0.is_empty() {
            let id = self.devices[dev].id.clone();
            let state = fresh_state(&id);
            let caps = self.remote.caps();
            let first_sync = self.devices[dev].first_sync;
            let bind = Binding {
                remote_project_id: Some("p1".to_owned()),
                first_sync,
            };
            let app = self.devices[dev].app.clone();
            let engine = Engine::new(state, 0, self.engine_keys(), bind, caps, config(&app))
                .expect("the caps honour conditions");
            let local = std::mem::replace(
                &mut self.devices[dev].local,
                MemLocal::new(MemLocalConfig {
                    seed: 0,
                    case_insensitive: false,
                    history: true,
                    project_id: Some("p1".to_owned()),
                }),
            );
            self.devices[dev].local = local.reopen();
            self.devices[dev].engine = engine;
            let max = self.devices[dev].object_max;
            let at = self.at();
            self.devices[dev]
                .engine
                .event(at, Event::ObjectMaxChanged { max });
        } else {
            self.crash(dev);
        }
    }

    pub fn remote_files(&mut self) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut after = None;
        loop {
            let page = self.remote.exec(&RemoteOp::List {
                prefix: Prefix::F,
                after,
            });
            let Ok(Reply::Listed { items, next, .. }) = page else {
                panic!("a listing pages");
            };
            for listed in items {
                let get = self.remote.exec(&RemoteOp::Get {
                    key: listed.key.clone(),
                });
                let Ok(Reply::Object { body, .. }) = get else {
                    continue;
                };
                let opened = match crate::vault::open(&self.keys, &listed.key, body.bytes()) {
                    Ok(opened) => opened,
                    Err(crate::meta::Refusal::Newer) => continue,
                    Err(refused) => panic!("the test remote opens: {refused:?}"),
                };
                match opened {
                    crate::vault::Opened::File(file) if file.meta.blob.is_some() => {
                        let bid = file.meta.blob.as_ref().expect("a blob").id.clone();
                        let bkey = Key::parse(&format!("b/{bid}")).expect("a blob key");
                        let blob = self.remote.exec(&RemoteOp::Get { key: bkey.clone() });
                        let Ok(Reply::Object { body, .. }) = blob else {
                            continue;
                        };
                        let content = crate::vault::open_blob(&self.keys, &bkey, body.bytes())
                            .expect("the blob opens")
                            .content
                            .to_vec();
                        out.insert(file.meta.path.clone(), content);
                    }
                    crate::vault::Opened::File(file) => {
                        out.insert(file.meta.path.clone(), file.content.to_vec());
                    }
                    crate::vault::Opened::Tomb(_) => {}
                }
            }
            match next {
                Some(key) => after = Some(key),
                None => break,
            }
        }
        out
    }

    pub fn local_files(&mut self, dev: usize) -> BTreeMap<String, Vec<u8>> {
        let scan = self.devices[dev].local.exec(&LocalOp::Scan {
            scope: Scope::All,
            opaque: BTreeMap::new(),
        });
        let Ok(crate::local::LocalReply::Scanned(view)) = scan else {
            panic!("a scan scans");
        };
        let paths: Vec<String> = view.files.keys().cloned().collect();
        let read = self.devices[dev].local.exec(&LocalOp::Read(paths));
        let Ok(crate::local::LocalReply::Read(files)) = read else {
            panic!("a read reads");
        };
        files
            .into_iter()
            .filter_map(|file| file.bytes.map(|body| (file.path, body.bytes().to_vec())))
            .collect()
    }

    pub fn saved_state(&self, dev: usize) -> SyncState {
        SyncState::parse(&self.saved[dev].0).expect("the saved state parses")
    }

    pub fn key_of(&self, path: &str, id: Option<&str>) -> Key {
        let ident = match id {
            Some(text) => crate::model::IdentOf::Id(Ident::parse(text).expect("an id")),
            None => crate::model::IdentOf::NoId,
        };
        self.keys.key_of(path, &ident)
    }
}

pub fn transfers(state: &SyncState, key: &Key) -> u32 {
    state
        .activity
        .days()
        .flat_map(|(_, rows)| rows)
        .filter(|row| &row.key == key)
        .map(|row| row.count)
        .sum()
}

#[allow(unused_imports)]
pub use crate::plan::Ask;

pub fn big_body(seed: u64, id: &str, len: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15u64.wrapping_add(seed.wrapping_mul(0xbf58_476d_1ce4_e5b9));
    let bytes: Vec<u8> = (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % 26) as u8 + b'a'
        })
        .collect();
    scene(id, &String::from_utf8(bytes).expect("letters"))
}

pub fn raw_body(seed: u64, len: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15u64.wrapping_add(seed.wrapping_mul(0xbf58_476d_1ce4_e5b9));
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % 26) as u8 + b'a'
        })
        .collect()
}
