#![cfg_attr(not(test), allow(dead_code, unused_imports))]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use kalem_sync_engine::crypto::derive::{blob_key, content_key, derive, ident_key, name_key};
use kalem_sync_engine::crypto::secret::{ProjectKey, Zeroizing, random_array};
use kalem_sync_engine::engine::{Binding, PersistFailed};
use kalem_sync_engine::gov::{AccountOutcome, Policy, SharedGovernor};
use kalem_sync_engine::hist::HistoryKey;
use kalem_sync_engine::hosted::StopKind;
use kalem_sync_engine::hosted::account::account_from_text;
use kalem_sync_engine::model::{DeviceId, Key, Millis, ProofEpoch, Version};
use kalem_sync_engine::plan::Config;
use kalem_sync_engine::remote::{
    Caps, Change, Fault, Listed, RemoteExec, RemoteOp, RemoteResult, Reply,
};
use kalem_sync_engine::state::DeviceState;
use kalem_sync_engine::vault::VaultKeys;

use super::hosted::FlowError;
use super::http::{CancelFlag, Http, Timeouts};
use super::live::{Config as LiveConfig, Live};
use super::store::{self, SyncPaths};
use super::worker::{
    Clock, Doors, Emit, Feed, FoundBook, Handle, Msg, Slot, Start, Tuning, VaultAccess,
    VaultKeysOut, VaultRemote, first_sync_cover,
};
use super::{Dialect, DirRemote, Driver, Next, id_line_ident};
use kalem_core::IpcError;
use kalem_core::fs::{Entry, ProjectFs, StdFs, WatchFn, WatchGuard};
use kalem_core::model::NodeKind;
use kalem_core::project::{HistoryConfig, Project};
use kalem_core::sync_model::{
    SyncAccountStatus, SyncAsk, SyncAskId, SyncChoice, SyncHint, SyncKeys, SyncKeysWait,
    SyncNoticeCode, SyncOffReason, SyncRun, SyncSnapshot, SyncStateError, SyncStop,
};
#[cfg(test)]
mod accounts;
#[cfg(test)]
mod discovery;
#[cfg(test)]
mod first_sync;
#[cfg(all(test, unix))]
pub(crate) use first_sync::push_from;
#[cfg(test)]
mod lanes;
#[cfg(test)]
mod live;
#[cfg(test)]
mod lock_lifecycle;
#[cfg(test)]
mod missing_facts;
#[cfg(test)]
mod most_synced;
#[cfg(test)]
mod state_fixtures;
#[cfg(test)]
use self::live::{LIVE_ACCOUNT, hello, live_config, ticket_stub};
#[cfg(test)]
use self::lock_lifecycle::GateFs;
use super::stub;
use super::worker;

pub const ACCOUNT: &str = "acct-2b3";
pub const RPID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
const RPID_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbb";
const RPID_C: &str = "cccccccccccccccccccccccccc";
const T0: u64 = 1_800_000_000_000;
const PATIENCE: Duration = Duration::from_secs(20);

pub fn wait_for(within: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if cond() {
            return true;
        }
        if start.elapsed() >= within {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(crate) fn advance_until(host: &Host, handle: &Handle, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        host.clock.advance(11_000);
        handle.refresh();
        if wait_for(Duration::from_millis(500), &mut cond) {
            return true;
        }
        if start.elapsed() >= PATIENCE {
            return false;
        }
    }
}

#[derive(Clone)]
pub(crate) struct TestClock(Arc<AtomicU64>);

impl TestClock {
    fn new() -> Self {
        Self(Arc::new(AtomicU64::new(T0)))
    }

    fn clock(&self) -> Clock {
        let at = Arc::clone(&self.0);
        Arc::new(move || Millis::from_u64(at.load(Ordering::SeqCst)))
    }

    pub(crate) fn advance(&self, ms: u64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }

    fn now(&self) -> Millis {
        Millis::from_u64(self.0.load(Ordering::SeqCst))
    }
}

pub(crate) fn wall_of(clock: Clock) -> super::worker::WallClock {
    Arc::new(move || kalem_sync_engine::model::WallMillis::from_unix_ms(clock().as_u64()))
}

fn wall_clock() -> Clock {
    Arc::new(|| {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        Millis::from_u64(u64::try_from(ms).unwrap())
    })
}

#[derive(Clone)]
pub struct OpSeen {
    pub door: usize,
    pub door_cancelled: bool,
    pub token: String,
    pub name: &'static str,
    pub ok: bool,
    pub at: u64,
    pub probe: u64,
}

#[derive(Default)]
pub struct Seen {
    pub doors: Vec<CancelFlag>,
    pub ops: Vec<OpSeen>,
    pub token_threads: Vec<Option<String>>,
    pub keys_saw_day: Vec<bool>,
    pub calls: Vec<String>,
    pub found: Option<(String, String, String)>,
    pub finish_discovery: Option<Box<dyn FnOnce() + Send>>,
    pub mint_fails: bool,
    pub project_id: Option<String>,
    pub govs: Vec<SharedGovernor>,
    pub mint_rpid: Option<String>,
    pub scripted_history_head: bool,
}

impl Seen {
    fn count(&self, name: &str) -> usize {
        self.ops.iter().filter(|op| op.name == name).count()
    }
}

#[derive(Default)]
pub(crate) struct Gate {
    armed: AtomicBool,
    open: AtomicBool,
    entered: Mutex<Option<mpsc::Sender<()>>>,
}

impl Gate {
    fn arm(&self) -> mpsc::Receiver<()> {
        let (tx, rx) = mpsc::channel();
        *self.entered.lock().unwrap() = Some(tx);
        self.open.store(false, Ordering::SeqCst);
        self.armed.store(true, Ordering::SeqCst);
        rx
    }

    fn release(&self) {
        self.armed.store(false, Ordering::SeqCst);
        self.open.store(true, Ordering::SeqCst);
    }
}

fn op_name(op: &RemoteOp) -> &'static str {
    match op {
        RemoteOp::List { .. } => "List",
        RemoteOp::Changes { .. } => "Changes",
        RemoteOp::Get { .. } => "Get",
        RemoteOp::Put { .. } => "Put",
        RemoteOp::HistoryAppend { .. } => "HistoryAppend",
        RemoteOp::HistoryBlobCreate { .. } => "HistoryBlobCreate",
        RemoteOp::UploadCreate { .. } => "UploadCreate",
        RemoteOp::UploadPart { .. } => "UploadPart",
        RemoteOp::UploadComplete { .. } => "UploadComplete",
        RemoteOp::UploadAbort { .. } => "UploadAbort",
        RemoteOp::GetRange { .. } => "GetRange",
    }
}

struct TestRemote {
    dir: DirRemote,
    slow: Arc<AtomicBool>,
    probe: Option<Probe>,
    door: usize,
    flag: CancelFlag,
    token: String,
    refuse: Option<String>,
    gate: Arc<Gate>,
    seen: Arc<Mutex<Seen>>,
    net_down: Arc<AtomicBool>,
    changes_fault: Arc<Mutex<Option<Fault>>>,
}

impl VaultRemote for TestRemote {
    fn caps(&self) -> Caps {
        Caps {
            needs_write_epoch: self.seen.lock().unwrap().scripted_history_head,
            ..self.dir.caps()
        }
    }

    fn exec_at(&mut self, now: Millis, op: &RemoteOp) -> RemoteResult {
        let door_cancelled = self.flag.is_cancelled();
        let probe = self.probe.as_ref().map_or(0, |probe| probe());
        let scripted = self.seen.lock().unwrap().scripted_history_head;
        let history_get =
            scripted && matches!(op, RemoteOp::Get { key } if key.as_str().starts_with("h/"));
        let index = {
            let mut seen = self.seen.lock().unwrap();
            seen.ops.push(OpSeen {
                door: self.door,
                door_cancelled,
                token: self.token.clone(),
                name: if history_get {
                    "HistoryGet"
                } else {
                    op_name(op)
                },
                ok: false,
                at: now.as_u64(),
                probe,
            });
            seen.ops.len() - 1
        };
        let mut result = self.run(op, door_cancelled);
        if scripted {
            let key = HistoryKey::new(DeviceId::parse("dhistory").unwrap(), 1).unwrap();
            let newer_head = || {
                use kalem_sync_engine::crypto::envelope::{self, Context, PREFIX_LEN};
                let keys = test_keys(RPID);
                let meta = br#"{"v":3,"kind":"hist"}"#;
                let mut plain = u32::try_from(meta.len()).unwrap().to_be_bytes().to_vec();
                plain.extend_from_slice(meta);
                let ctx = Context::new("hist", &keys.rpid, &key.wire_key());
                envelope::seal_p(keys.content.expose(), &[93; PREFIX_LEN], &ctx, &plain).unwrap()
            };
            let head_bytes = newer_head();
            if history_get && matches!(result, Err(Fault::NotFound)) {
                result = Ok(Reply::Object {
                    version: Version::new("head-1".into()),
                    parts: 1,
                    body: kalem_sync_engine::remote::Body::inline(head_bytes.clone()),
                });
            }
            let row = || Listed {
                key: Key::parse_remote(&key.wire_key()).unwrap(),
                version: Version::new("head-1".into()),
                size: head_bytes.len() as u64,
                hash: Some(kalem_sync_engine::crypto::multipart::part_hash(&head_bytes)),
                parts: 1,
            };
            match (op, &mut result) {
                (
                    RemoteOp::Changes {
                        since: None,
                        prefix,
                    },
                    Ok(Reply::Changes { items, .. }),
                ) if *prefix == kalem_sync_engine::remote::Prefix::All => {
                    items.push(Change::Now(row()))
                }
                (
                    RemoteOp::List {
                        after: None,
                        prefix,
                    },
                    Ok(Reply::Listed { items, .. }),
                ) if *prefix == kalem_sync_engine::remote::Prefix::All => items.insert(0, row()),
                _ => {}
            }
        }
        self.seen.lock().unwrap().ops[index].ok = result.is_ok();
        let mut proof = RemoteResult::from(result);
        if scripted {
            proof.epoch = ProofEpoch::parse("history-epoch");
        }
        proof
    }
}

impl TestRemote {
    fn run(&mut self, op: &RemoteOp, door_cancelled: bool) -> Result<Reply, Fault> {
        if door_cancelled {
            return Err(Fault::Lost);
        }
        if self.net_down.load(Ordering::SeqCst) {
            return Err(Fault::Lost);
        }
        if self.slow.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(30));
        }
        if self.gate.armed.load(Ordering::SeqCst) {
            if let Some(tx) = self.gate.entered.lock().unwrap().take() {
                let _ = tx.send(());
            }
            let start = Instant::now();
            while !self.gate.open.load(Ordering::SeqCst) {
                if self.flag.is_cancelled() {
                    return Err(Fault::Lost);
                }
                assert!(start.elapsed() < PATIENCE, "the gate was never released");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        if self.refuse.as_deref() == Some(self.token.as_str()) {
            return Err(Fault::Stop(StopKind::Unauthorized));
        }
        if matches!(op, RemoteOp::Changes { .. })
            && let Some(fault) = self.changes_fault.lock().unwrap().clone()
        {
            return Err(fault);
        }
        self.dir.exec(op)
    }
}

#[derive(Clone)]
pub(crate) struct LiveSpec {
    pub ticket_base: String,
    pub ws_url: String,
    pub config: LiveConfig,
}

fn door_timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(2),
        first_byte_base: Duration::from_millis(500),
        first_byte_per_mb: Duration::ZERO,
        stall: Duration::from_millis(500),
        poll: Duration::from_millis(5),
    }
}

pub fn test_keys(rpid: &str) -> VaultKeys {
    let bytes = derive("kalem 2b-3 worker test", b"2b-3 vault");
    let mut buf = random_array().expect("an rng for the test keys");
    *buf = bytes;
    let pk = ProjectKey::from_bytes(buf);
    VaultKeys {
        rpid: rpid.to_owned(),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    }
}

fn test_config() -> Config {
    Config::new(
        1,
        String::from("2b3-test"),
        kalem_core::project::syncapply::in_scope,
        id_line_ident,
        1_000_000,
        None,
    )
}

pub(crate) type Probe = Arc<dyn Fn() -> u64 + Send + Sync>;

#[derive(Clone, Copy)]
pub(crate) enum KeysAnswer {
    Ready,
    NoKeys,
    NoProject,
    Flow(FlowError),
}

pub(crate) struct TestDoors {
    history_secrets: super::keys::MemorySecrets,
    remote_dir: PathBuf,
    paths: SyncPaths,
    slow: Arc<AtomicBool>,
    probe: Option<Probe>,
    panic_token: Arc<AtomicBool>,
    seen: Arc<Mutex<Seen>>,
    tokens: Arc<Mutex<HashMap<String, String>>>,
    kits: Arc<Mutex<HashSet<String>>>,
    kit_days: Arc<Mutex<HashMap<String, String>>>,
    keychain_ok: Arc<AtomicBool>,
    keys_answer: Arc<Mutex<KeysAnswer>>,
    probe_calls: Arc<AtomicUsize>,
    changes_fault: Arc<Mutex<Option<Fault>>>,
    net_down: Arc<AtomicBool>,
    refuse: Option<String>,
    gate: Arc<Gate>,
    policy: Policy,
    live: Option<LiveSpec>,
    polls: bool,
    hosted_vault: bool,
    door_base: Option<String>,
}

impl Doors for TestDoors {
    fn checkpoint_key(
        &self,
        binding: &kalem_core::git::checkpoint_key::CheckpointBinding,
        expected: Option<blake3::Hash>,
    ) -> Option<kalem_core::git::checkpoint_key::CheckpointKey> {
        self.keychain_ok.load(Ordering::SeqCst).then_some(())?;
        kalem_core::git::checkpoint_key::prepare_checkpoint_key(
            &crate::keys::CheckpointSecrets(&self.history_secrets),
            binding,
            expected,
        )
    }

    fn governor(&self) -> SharedGovernor {
        let gov = SharedGovernor::with_policy(self.policy);
        self.seen.lock().unwrap().govs.push(gov.clone());
        gov
    }

    fn token(&self, account: &str) -> Option<Zeroizing<String>> {
        assert!(
            !self.panic_token.swap(false, Ordering::SeqCst),
            "the test's one-shot panic on the worker"
        );
        let mut seen = self.seen.lock().unwrap();
        seen.token_threads
            .push(std::thread::current().name().map(str::to_owned));
        drop(seen);
        self.tokens
            .lock()
            .unwrap()
            .get(account)
            .cloned()
            .map(Zeroizing::new)
    }

    fn kit_pending(&self, account: &str) -> bool {
        self.kits.lock().unwrap().contains(account)
    }

    fn kit_saved_day(&self, account: &str) -> Option<String> {
        self.kit_days.lock().unwrap().get(account).cloned()
    }

    fn keychain_ok(&self) -> bool {
        self.probe_calls.fetch_add(1, Ordering::SeqCst);
        self.keychain_ok.load(Ordering::SeqCst)
    }

    fn http(&self) -> Http {
        let base = self.door_base.clone().unwrap_or_else(|| {
            self.live
                .as_ref()
                .map_or("http://127.0.0.1:9/".to_owned(), |live| {
                    live.ticket_base.clone()
                })
        });
        let base = if base.ends_with('/') {
            base
        } else {
            format!("{base}/")
        };
        let door = Http::for_test(&base, door_timeouts());
        self.seen.lock().unwrap().doors.push(door.cancel_flag());
        door
    }

    fn live(
        &self,
        door: &Http,
        gov: &SharedGovernor,
        token: &str,
        seed: u64,
        now: Millis,
    ) -> Option<Live> {
        let spec = self.live.as_ref()?;
        Some(Live::for_test(
            door.for_vault(),
            gov.clone(),
            token.to_owned(),
            &spec.ws_url,
            spec.config.clone(),
            seed,
            now,
        ))
    }

    fn remote(
        &self,
        door: &Http,
        gov: &SharedGovernor,
        rpid: &str,
        token: &str,
        now: Millis,
    ) -> Box<dyn VaultRemote> {
        if self.hosted_vault {
            return Box::new(super::hosted::HostedRemote::bind(
                door,
                gov,
                rpid.to_owned(),
                token,
                now,
            ));
        }
        let index = self.seen.lock().unwrap().doors.len() - 1;
        Box::new(TestRemote {
            dir: if rpid == RPID {
                DirRemote::open(&self.remote_dir, rpid, Dialect::Hosted)
            } else {
                let dir = self.remote_dir.join(rpid);
                std::fs::create_dir_all(&dir).unwrap();
                DirRemote::open(&dir, rpid, Dialect::Hosted)
            },
            slow: Arc::clone(&self.slow),
            probe: self.probe.clone(),
            door: index,
            flag: door.cancel_flag(),
            token: token.to_owned(),
            refuse: self.refuse.clone(),
            gate: Arc::clone(&self.gate),
            seen: Arc::clone(&self.seen),
            net_down: Arc::clone(&self.net_down),
            changes_fault: Arc::clone(&self.changes_fault),
        })
    }

    fn vault_keys(
        &self,
        _door: &Http,
        _gov: &SharedGovernor,
        account: &str,
        rpid: &str,
        _token: &str,
        _now: Millis,
    ) -> VaultKeysOut {
        let day = self
            .paths
            .device(account)
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| DeviceState::parse(&bytes).ok())
            .is_some_and(|device| device.day.is_some());
        let mut seen = self.seen.lock().unwrap();
        seen.keys_saw_day.push(day);
        match *self.keys_answer.lock().unwrap() {
            KeysAnswer::Ready => VaultKeysOut::Ready(VaultAccess {
                keys: test_keys(rpid),
                remote_project_id: seen.project_id.clone(),
            }),
            KeysAnswer::NoKeys => VaultKeysOut::NoKeys,
            KeysAnswer::NoProject => VaultKeysOut::NoProject,
            KeysAnswer::Flow(error) => VaultKeysOut::Flow(error),
        }
    }

    fn discover(
        &self,
        _access: &crate::worker::BookAccess<'_>,
        _scan: &mut crate::hosted::KProjectScan,
        project_id: &str,
        _excluded: Option<&str>,
    ) -> Result<Option<FoundBook>, crate::worker::JobFail> {
        let mut seen = self.seen.lock().unwrap();
        seen.calls.push(format!("discover {project_id}"));
        let found = seen
            .found
            .as_ref()
            .filter(|(id, _, _)| id == project_id)
            .map(|(_, rpid, title)| FoundBook {
                rpid: rpid.clone(),
                title: title.clone(),
            });
        let finish = seen.finish_discovery.take();
        drop(seen);
        if let Some(finish) = finish {
            finish();
        }
        Ok(found)
    }

    fn mint(
        &self,
        _access: &crate::worker::BookAccess<'_>,
        book: &crate::worker::OpenBook,
        _mint: &mut crate::worker::MintBook,
        _check: &mut dyn FnMut() -> Result<(), IpcError>,
    ) -> Result<crate::worker::MintOut, crate::worker::JobFail> {
        let mut seen = self.seen.lock().unwrap();
        seen.calls.push(format!("mint {}", book.project_id));
        if seen.mint_fails {
            return Err(IpcError {
                kind: kalem_core::error::ErrorKind::Invalid,
                message: "too many projects".into(),
            }
            .into());
        }
        Ok(crate::worker::MintOut::Created(
            seen.mint_rpid.clone().unwrap_or_else(|| RPID.to_owned()),
        ))
    }

    fn config(&self) -> Config {
        test_config()
    }

    fn polls(&self) -> bool {
        self.polls
    }
}

type CrashPoint = Box<dyn Fn(&Path) -> bool + Send>;

#[derive(Default)]
pub(crate) struct StoreFs {
    crash_at: Mutex<Option<CrashPoint>>,
    block_recovery_cleanup: AtomicBool,
    tried_recovery_cleanup: AtomicBool,
    fail_device: Mutex<Option<std::io::ErrorKind>>,
    fail_vault: AtomicBool,
    pub(crate) events: Mutex<Vec<(&'static str, PathBuf)>>,
}

impl StoreFs {
    pub(crate) fn crash_at(&self, point: CrashPoint) {
        *self.crash_at.lock().unwrap() = Some(point);
    }

    pub(crate) fn block_recovery_cleanup(&self, block: bool) {
        self.block_recovery_cleanup.store(block, Ordering::SeqCst);
    }

    pub(crate) fn tried_recovery_cleanup(&self) -> bool {
        self.tried_recovery_cleanup.load(Ordering::SeqCst)
    }

    fn test_crash(&self, path: &Path) {
        let mut point = self.crash_at.lock().unwrap();
        if point.as_ref().is_some_and(|matches| matches(path)) {
            point.take();
            drop(point);
            panic!("the test stopped the worker at a durable write");
        }
    }
}

impl ProjectFs for StoreFs {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        StdFs.read(path)
    }
    fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name.starts_with("device.json")
            && let Some(kind) = *self.fail_device.lock().unwrap()
        {
            return Err(std::io::Error::new(kind, "the test fails the device file"));
        }
        let vault = name
            .strip_suffix(".kalem-tmp")
            .is_some_and(|base| base.len() == 31 && base.ends_with(".json"));
        if vault && self.fail_vault.load(Ordering::SeqCst) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::StorageFull,
                "the test fills the disk",
            ));
        }
        StdFs.write_synced(path, data)
    }
    fn rename_once(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        StdFs.rename_once(from, to)?;
        self.events
            .lock()
            .unwrap()
            .push(("rename", to.to_path_buf()));
        if self.crash_at.lock().unwrap().is_some() {
            if let Some(parent) = to.parent() {
                StdFs.sync_dir(parent)?;
            }
            self.test_crash(to);
        }
        Ok(())
    }
    fn write_secret(&self, path: &Path, data: &[u8]) -> kalem_core::Result<()> {
        StdFs.write_secret(path, data)
    }
    fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
        self.events
            .lock()
            .unwrap()
            .push(("sync_dir", dir.to_path_buf()));
        StdFs.sync_dir(dir)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        StdFs.create_dir_all(path)
    }
    fn append(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        StdFs.append(path, data)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>> {
        StdFs.list(dir)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        if self.block_recovery_cleanup.load(Ordering::SeqCst)
            && path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("recovery-"))
        {
            self.tried_recovery_cleanup.store(true, Ordering::SeqCst);
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        StdFs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_dir(path)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Option<Entry>> {
        StdFs.stat(path)
    }
    fn is_link(&self, path: &Path) -> std::io::Result<bool> {
        StdFs.is_link(path)
    }
    fn remove_link(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_link(path)
    }
    fn watch(&self, root: &Path, on_change: WatchFn) -> std::io::Result<WatchGuard> {
        StdFs.watch(root, on_change)
    }
}

pub struct RigOpts {
    pub policy: Policy,
    pub tuning: Tuning,
    pub(crate) live: Option<LiveSpec>,
    pub refuse: Option<String>,
    pub token: String,
    pub wall_clock: bool,
    pub polls: bool,
    pub door_base: Option<String>,
    pub hosted_vault: bool,
}

impl Default for RigOpts {
    fn default() -> Self {
        Self {
            policy: Policy::Hosted,
            tuning: fast_tuning(),
            live: None,
            refuse: None,
            token: "token-one".to_owned(),
            wall_clock: false,
            polls: false,
            door_base: None,
            hosted_vault: false,
        }
    }
}

pub(crate) fn fast_tuning() -> Tuning {
    Tuning {
        close: Duration::from_secs(5),
        quit: Duration::from_secs(12),
        live_tick: Duration::from_millis(50),
        emit_after: Duration::from_millis(200),
        lock_retries: vec![Duration::from_millis(50), Duration::from_millis(50)],
        try_lock: File::try_lock,
        recheck: Duration::from_secs(3_600),
        resume_probe: None,
    }
}

use std::fs::File;

pub struct Host {
    pub paths: SyncPaths,
    pub slot: Arc<Slot>,
    pub seen: Arc<Mutex<Seen>>,
    pub tokens: Arc<Mutex<HashMap<String, String>>>,
    pub kits: Arc<Mutex<HashSet<String>>>,
    pub kit_days: Arc<Mutex<HashMap<String, String>>>,
    pub keychain_ok: Arc<AtomicBool>,
    pub(crate) keys_answer: Arc<Mutex<KeysAnswer>>,
    pub probe_calls: Arc<AtomicUsize>,
    pub changes_fault: Arc<Mutex<Option<Fault>>>,
    pub net_down: Arc<AtomicBool>,
    pub(crate) gate: Arc<Gate>,
    pub(crate) clock: TestClock,
    pub emits: Arc<Mutex<Vec<(Instant, SyncSnapshot)>>>,
    pub(crate) store_fs: Arc<StoreFs>,
    pub slow: Arc<AtomicBool>,
    pub panic_token: Arc<AtomicBool>,
    pub(crate) probe: Mutex<Option<Probe>>,
    remote_dir: PathBuf,
    opts_policy: Policy,
    opts_live: Option<LiveSpec>,
    opts_refuse: Option<String>,
    opts_tuning: Tuning,
    opts_polls: bool,
    opts_hosted_vault: bool,
    door_base: Mutex<Option<String>>,
    wall: bool,
}

impl Host {
    pub(crate) fn new(data: &Path, remote_dir: &Path, opts: RigOpts) -> Self {
        let tokens = Arc::new(Mutex::new(HashMap::from([(
            ACCOUNT.to_owned(),
            opts.token.clone(),
        )])));
        Self {
            paths: SyncPaths::new(data, None),
            slot: Arc::default(),
            seen: Arc::new(Mutex::new(Seen::default())),
            tokens,
            kits: Arc::new(Mutex::new(HashSet::new())),
            kit_days: Arc::new(Mutex::new(HashMap::new())),
            keychain_ok: Arc::new(AtomicBool::new(true)),
            keys_answer: Arc::new(Mutex::new(KeysAnswer::Ready)),
            probe_calls: Arc::new(AtomicUsize::new(0)),
            changes_fault: Arc::new(Mutex::new(None)),
            net_down: Arc::new(AtomicBool::new(false)),
            gate: Arc::new(Gate::default()),
            clock: TestClock::new(),
            emits: Arc::new(Mutex::new(Vec::new())),
            store_fs: Arc::new(StoreFs::default()),
            slow: Arc::new(AtomicBool::new(false)),
            panic_token: Arc::new(AtomicBool::new(false)),
            probe: Mutex::new(None),
            remote_dir: remote_dir.to_path_buf(),
            opts_policy: opts.policy,
            opts_live: opts.live,
            opts_refuse: opts.refuse,
            opts_tuning: opts.tuning,
            opts_polls: opts.polls,
            opts_hosted_vault: opts.hosted_vault,
            door_base: Mutex::new(opts.door_base),
            wall: opts.wall_clock,
        }
    }

    pub(crate) fn set_door_base(&self, base: &str) {
        *self.door_base.lock().unwrap() = Some(base.to_owned());
    }

    pub fn start_parts(&self) -> Start {
        let emits = Arc::clone(&self.emits);
        let emit: Emit = Arc::new(move |snapshot: &SyncSnapshot| {
            emits
                .lock()
                .unwrap()
                .push((Instant::now(), snapshot.clone()));
        });
        Start {
            paths: self.paths.clone(),
            doors: Box::new(TestDoors {
                history_secrets: super::keys::MemorySecrets::new("worker profile"),
                remote_dir: self.remote_dir.clone(),
                paths: self.paths.clone(),
                slow: Arc::clone(&self.slow),
                probe: self.probe.lock().unwrap().clone(),
                panic_token: Arc::clone(&self.panic_token),
                seen: Arc::clone(&self.seen),
                tokens: Arc::clone(&self.tokens),
                kits: Arc::clone(&self.kits),
                kit_days: Arc::clone(&self.kit_days),
                keychain_ok: Arc::clone(&self.keychain_ok),
                keys_answer: Arc::clone(&self.keys_answer),
                probe_calls: Arc::clone(&self.probe_calls),
                changes_fault: Arc::clone(&self.changes_fault),
                net_down: Arc::clone(&self.net_down),
                refuse: self.opts_refuse.clone(),
                gate: Arc::clone(&self.gate),
                policy: self.opts_policy,
                live: self.opts_live.clone(),
                polls: self.opts_polls,
                hosted_vault: self.opts_hosted_vault,
                door_base: self.door_base.lock().unwrap().clone(),
            }),
            fs: self.store_fs.clone(),
            emit,
            clock: if self.wall {
                wall_clock()
            } else {
                self.clock.clock()
            },
            wall: wall_of(if self.wall {
                wall_clock()
            } else {
                self.clock.clock()
            }),
            tuning: self.opts_tuning.clone(),
        }
    }

    pub(crate) fn start(&self) -> Arc<Handle> {
        self.slot
            .start(|| Some(self.start_parts()))
            .expect("the worker starts")
    }

    pub(crate) fn clock_now(&self) -> Millis {
        self.clock.now()
    }

    pub(crate) fn snapshot(&self) -> SyncSnapshot {
        self.slot.get().expect("a running worker").snapshot()
    }

    pub(crate) fn wait_snapshot(&self, cond: impl Fn(&SyncSnapshot) -> bool) -> bool {
        wait_for(PATIENCE, || cond(&self.snapshot()))
    }

    pub fn count(&self, name: &str) -> usize {
        self.seen.lock().unwrap().count(name)
    }

    pub(crate) fn ops(&self) -> usize {
        self.seen.lock().unwrap().ops.len()
    }
}

pub fn arm_gate(host: &Host) -> mpsc::Receiver<()> {
    host.gate.arm()
}

pub fn release_gate(host: &Host) {
    host.gate.release();
}

pub fn book(title: &str) -> (tempfile::TempDir, PathBuf, Project, String) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("book");
    let mut project = Project::create(&root, title).unwrap();
    let id = add_scene(&mut project, "Perjalanan", "Hujan turun.\n");
    (tmp, root, project, id)
}

pub(crate) fn add_scene(project: &mut Project, title: &str, body: &str) -> String {
    let parent = project.binder_tree().unwrap().manuscript.id.clone();
    let created = project
        .node_create(&parent, NodeKind::Doc, title, None, None)
        .unwrap();
    write_scene(project, &created.id, body);
    created.id
}

pub fn write_scene(project: &mut Project, id: &str, body: &str) {
    let read = project.doc_read(id).unwrap();
    project.doc_write(id, body, &read.hash).unwrap();
}

pub(crate) fn open_and_settle(host: &Host, project: &Project) {
    open_and_settle_on(&host.start(), host, project);
}

pub(crate) fn sign_in(handle: &Handle, account: &str) {
    Feed::signed_in(
        handle,
        account,
        "device-2b-test",
        SharedGovernor::with_policy(Policy::Hosted),
    );
}

pub fn open_and_settle_on(handle: &Handle, host: &Host, project: &Project) {
    sign_in(handle, ACCOUNT);
    handle.send(Msg::Open {
        shared: project.shared(),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: false,
    });
    assert!(
        wait_for(PATIENCE, || handle.snapshot().book.as_ref().is_some_and(
            |b| b.keys == SyncKeys::Ok && b.last_settled.is_some()
        )),
        "the book's first round settles"
    );
    let ops = host.ops();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(host.ops(), ops, "a settled book sends nothing more");
}

pub struct Rig {
    pub _tmp: tempfile::TempDir,
    pub host: Host,
    pub remote_dir: PathBuf,
}

pub fn bind_for_test(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
    binding: store::Binding,
) -> Result<(), store::StoreError> {
    store::bind_at(fs, paths, account, key, binding, || store::BindingEnd {
        at: kalem_sync_engine::model::WallMillis::from_unix_ms(0),
        tip: None,
    })
}

pub fn rig(opts: RigOpts) -> Rig {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let remote_dir = tmp.path().join("remote");
    std::fs::create_dir_all(&remote_dir).unwrap();
    let host = Host::new(&data, &remote_dir, opts);
    Rig {
        _tmp: tmp,
        host,
        remote_dir,
    }
}

pub(crate) fn copy_tree(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let to = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}
