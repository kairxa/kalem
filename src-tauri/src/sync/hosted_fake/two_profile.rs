use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use kalem_sync_engine::crypto::{
    derive::{blob_key, content_key, ident_key, name_key},
    envelope::{self, Context},
    secret::{AccountKey, random_array},
};
use kalem_sync_engine::gov::SharedGovernor;
use kalem_sync_engine::hist::{
    ArchiveRow, Coverage, HistoryKey, Manifest, ManifestMeta, ManifestPayload,
};
use kalem_sync_engine::hosted::{
    Response,
    objects::{VAULT_EPOCH_HEADER, get_request},
};
use kalem_sync_engine::model::{DeviceId, ProofEpoch, Stamp};
use kalem_sync_engine::model::{Key, Millis};
use kalem_sync_engine::plan::Config;
use kalem_sync_engine::remote::{Caps, Change, Fault, RemoteOp, RemoteResult, Reply};
use kalem_sync_engine::vault::VaultKeys;

use super::{Fx, timeouts};
use crate::core::IpcError;
use crate::core::fs::StdFs;
use crate::core::git::checkpoint_key::{CheckpointBinding, CheckpointKey};
use crate::core::model::{CheckpointReason, ConflictSource, NodeKind};
use crate::core::project::{HistoryConfig, Project};
use crate::core::sync_model::{
    SyncAnswerResult, SyncAsk, SyncChoice, SyncEnable, SyncFetch, SyncKeys, SyncPause, SyncSnapshot,
};
use crate::sync::bind;
use crate::sync::hosted::SigninOut;
use crate::sync::http::{Http, Tapped};
use crate::sync::keys::{
    MemorySecrets, SecretStore as _, account_key_user, encode_account_key, token_user,
};
use crate::sync::live::Live;
use crate::sync::store::{self, SyncPaths};
use crate::sync::worker::{
    AnswerSubmission, Clock, Doors, FoundBook, Handle, HostedDoors, Msg, OpenBook, Slot, Start,
    VaultKeysOut, VaultRemote,
};
use crate::sync::worker_tests;

mod budget_rule;
mod idle_publish;
mod publisher_canary;
mod time_model;

const TICKS: usize = 600;
const TICK_MS: u64 = 2_000;

#[derive(Clone)]
struct VClock {
    wall: Arc<AtomicU64>,
    elapsed: Arc<AtomicU64>,
    resume_probe: Option<Duration>,
}

impl VClock {
    fn new(at: u64) -> Self {
        Self::apart(at, at)
    }

    fn apart(elapsed: u64, wall: u64) -> Self {
        Self {
            wall: Arc::new(AtomicU64::new(wall)),
            elapsed: Arc::new(AtomicU64::new(elapsed)),
            resume_probe: None,
        }
    }

    fn watched(mut self, period: Duration) -> Self {
        self.resume_probe = Some(period);
        self
    }

    fn elapsed(&self) -> Clock {
        let at = Arc::clone(&self.elapsed);
        Arc::new(move || Millis::from_u64(at.load(Ordering::SeqCst)))
    }

    fn wall(&self) -> crate::sync::worker::WallClock {
        let at = Arc::clone(&self.wall);
        Arc::new(move || {
            kalem_sync_engine::model::WallMillis::from_unix_ms(at.load(Ordering::SeqCst))
        })
    }

    fn now(&self) -> Millis {
        Millis::from_u64(self.elapsed.load(Ordering::SeqCst))
    }

    fn advance(&self, ms: u64) {
        self.wall.fetch_add(ms, Ordering::SeqCst);
        self.elapsed.fetch_add(ms, Ordering::SeqCst);
    }

    fn rewind(&self, ms: u64) {
        self.wall.fetch_sub(ms, Ordering::SeqCst);
    }

    fn step_forward(&self, ms: u64) {
        self.wall.fetch_add(ms, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct GetGate {
    armed: AtomicBool,
    any: AtomicBool,
    key: Mutex<Option<Key>>,
    released: AtomicBool,
    entered: Mutex<Option<mpsc::Sender<()>>>,
    missing: Mutex<Option<(Key, bool)>>,
    publisher: std::sync::OnceLock<publisher_canary::PublisherProbe>,
    after_history_create: Mutex<Option<mpsc::Sender<()>>>,
    no_checkpoint_key: AtomicBool,
    on_history_create: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    file_budget_next_put: AtomicU64,
    writes_budget_next_put: AtomicU64,
    step_in_held_put: Mutex<Option<Box<dyn FnOnce() + Send>>>,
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

fn writes(name: &str) -> bool {
    matches!(
        name,
        "Put" | "UploadCreate" | "UploadPart" | "UploadComplete" | "UploadAbort"
    )
}

struct Recording {
    inner: Box<dyn VaultRemote>,
    ops: Arc<Mutex<Vec<&'static str>>>,
    gate: Arc<GetGate>,
}

impl VaultRemote for Recording {
    fn caps(&self) -> Caps {
        self.inner.caps()
    }

    fn exec_at(&mut self, now: Millis, op: &RemoteOp) -> RemoteResult {
        self.ops.lock().unwrap().push(op_name(op));
        let selected_get = match op {
            RemoteOp::Get { key } => self
                .gate
                .key
                .lock()
                .unwrap()
                .as_ref()
                .is_none_or(|want| want == key),
            _ => false,
        };
        if (selected_get || self.gate.any.load(Ordering::SeqCst))
            && self.gate.armed.swap(false, Ordering::SeqCst)
        {
            if let Some(tx) = self.gate.entered.lock().unwrap().take() {
                let _ = tx.send(());
            }
            let start = Instant::now();
            while !self.gate.released.load(Ordering::SeqCst)
                && start.elapsed() < Duration::from_secs(30)
            {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        if matches!(op, RemoteOp::Put { .. }) {
            use kalem_sync_engine::hosted::BudgetScope;
            for (hook, scope) in [
                (&self.gate.file_budget_next_put, BudgetScope::File),
                (&self.gate.writes_budget_next_put, BudgetScope::Writes),
            ] {
                let ms = hook.swap(0, Ordering::SeqCst);
                if ms > 0 {
                    if let Some(step) = self.gate.step_in_held_put.lock().unwrap().take() {
                        step();
                    }
                    return RemoteResult::from(Err(Fault::Budget {
                        scope,
                        wait: kalem_sync_engine::remote::BudgetWait::For(ms),
                    }));
                }
            }
        }
        let mut response = match self.gate.publisher.get() {
            Some(probe) => probe.exec(self.inner.as_mut(), now, op),
            None => self.inner.exec_at(now, op),
        };
        if matches!(op, RemoteOp::HistoryBlobCreate { .. })
            && let Some(created) = self.gate.after_history_create.lock().unwrap().as_ref()
        {
            let _ = created.send(());
            std::thread::sleep(Duration::from_millis(120));
        }
        if matches!(op, RemoteOp::HistoryBlobCreate { .. })
            && let Some(hook) = self.gate.on_history_create.lock().unwrap().take()
        {
            hook();
        }
        let mut missing = self.gate.missing.lock().unwrap();
        if let Some((key, announce)) = missing.as_mut() {
            match (op, &mut response.result) {
                (RemoteOp::Changes { .. }, Ok(Reply::Changes { items, .. })) if *announce => {
                    items.push(Change::Gone(key.clone()));
                    *announce = false;
                }
                (RemoteOp::List { .. }, Ok(Reply::Listed { items, .. })) => {
                    items.retain(|item| item.key != *key);
                }
                (RemoteOp::Get { key: got }, _) if got == key => {
                    response.result = Err(Fault::NotFound);
                }
                (RemoteOp::Put { key: got, .. }, _) if got == key => {
                    *missing = None;
                }
                _ => {}
            }
        }
        response
    }
}

pub(super) struct RecordingDoors {
    inner: HostedDoors,
    ops: Arc<Mutex<Vec<&'static str>>>,
    gate: Arc<GetGate>,
    calls: Arc<Mutex<Vec<&'static str>>>,
    report_excluded: bool,
    live_url: Option<String>,
}

impl RecordingDoors {
    pub(super) fn reporting_excluded(inner: HostedDoors) -> Self {
        Self {
            inner,
            ops: Arc::default(),
            gate: Arc::default(),
            calls: Arc::default(),
            report_excluded: true,
            live_url: None,
        }
    }
}

impl Doors for RecordingDoors {
    fn checkpoint_key(
        &self,
        binding: &CheckpointBinding,
        expected: Option<blake3::Hash>,
    ) -> Option<CheckpointKey> {
        if self.gate.no_checkpoint_key.load(Ordering::SeqCst) {
            return None;
        }
        self.inner.checkpoint_key(binding, expected)
    }

    fn governor(&self) -> SharedGovernor {
        self.inner.governor()
    }
    fn token(&self, account: &str) -> Option<kalem_sync_engine::crypto::secret::Zeroizing<String>> {
        self.inner.token(account)
    }
    fn kit_pending(&self, account: &str) -> bool {
        self.inner.kit_pending(account)
    }
    fn kit_saved_day(&self, account: &str) -> Option<String> {
        self.inner.kit_saved_day(account)
    }
    fn keychain_ok(&self) -> bool {
        self.inner.keychain_ok()
    }
    fn http(&self) -> Http {
        self.inner.http()
    }
    fn live(
        &self,
        door: &Http,
        gov: &SharedGovernor,
        token: &str,
        seed: u64,
        now: Millis,
    ) -> Option<Live> {
        self.live_url.as_deref().map(|url| {
            Live::for_test(
                door.for_vault(),
                gov.clone(),
                token.to_owned(),
                url,
                crate::sync::live::Config {
                    read: Duration::from_millis(10),
                    ..Default::default()
                },
                seed,
                now,
            )
        })
    }
    fn remote(
        &self,
        door: &Http,
        gov: &SharedGovernor,
        rpid: &str,
        token: &str,
        now: Millis,
    ) -> Box<dyn VaultRemote> {
        Box::new(Recording {
            inner: self.inner.remote(door, gov, rpid, token, now),
            ops: Arc::clone(&self.ops),
            gate: Arc::clone(&self.gate),
        })
    }
    fn vault_keys(
        &self,
        door: &Http,
        gov: &SharedGovernor,
        account: &str,
        rpid: &str,
        token: &str,
        now: Millis,
    ) -> VaultKeysOut {
        self.inner.vault_keys(door, gov, account, rpid, token, now)
    }
    fn discover(
        &self,
        access: &crate::sync::worker::BookAccess<'_>,
        scan: &mut crate::sync::hosted::KProjectScan,
        project_id: &str,
        excluded: Option<&str>,
    ) -> Result<Option<FoundBook>, crate::sync::worker::JobFail> {
        self.calls.lock().unwrap().push("discover");
        if self.report_excluded
            && let Some(rpid) = excluded
        {
            return Ok(Some(FoundBook {
                rpid: rpid.to_owned(),
                title: "Excluded book".into(),
            }));
        }
        self.inner.discover(access, scan, project_id, excluded)
    }

    fn mint(
        &self,
        access: &crate::sync::worker::BookAccess<'_>,
        book: &OpenBook,
        mint: &mut crate::sync::worker::MintBook,
        check: &mut dyn FnMut() -> Result<(), IpcError>,
    ) -> Result<crate::sync::worker::MintOut, crate::sync::worker::JobFail> {
        self.calls.lock().unwrap().push("mint");
        self.inner.mint(access, book, mint, check)
    }

    fn adopt_claimed(
        &self,
        access: &crate::sync::worker::BookAccess<'_>,
        book: &OpenBook,
        rpid: &str,
        check: &mut dyn FnMut() -> Result<(), IpcError>,
    ) -> Result<crate::sync::worker::AdoptOut, crate::sync::worker::JobFail> {
        self.inner.adopt_claimed(access, book, rpid, check)
    }

    fn reserve_book(
        &self,
        access: &crate::sync::worker::BookAccess<'_>,
        book: &OpenBook,
        reserved: &mut Option<crate::sync::worker::ReservedBook>,
    ) -> Result<crate::sync::worker::ReservedBook, crate::sync::worker::JobFail> {
        self.inner.reserve_book(access, book, reserved)
    }

    fn resume_book(
        &self,
        access: &crate::sync::worker::BookAccess<'_>,
        target: crate::sync::worker::ResumeTarget<'_>,
        proof: &mut crate::sync::worker::RecoveryProof,
        check: &mut dyn FnMut() -> Result<(), IpcError>,
    ) -> Result<crate::sync::worker::ResumeOut, crate::sync::worker::JobFail> {
        self.inner.resume_book(access, target, proof, check)
    }
    fn config(&self) -> Config {
        self.inner.config()
    }
    fn polls(&self) -> bool {
        self.inner.polls()
    }
}

struct Profile {
    _data: tempfile::TempDir,
    paths: SyncPaths,
    slot: Slot,
    handle: Arc<Handle>,
    make_start: Box<dyn Fn() -> Start + Send + Sync>,
    secrets: Arc<MemorySecrets>,
    ops: Arc<Mutex<Vec<&'static str>>>,
    gate: Arc<GetGate>,
    doors_built: Arc<Mutex<Vec<Http>>>,
    calls: Arc<Mutex<Vec<&'static str>>>,
}

impl Profile {
    #[allow(clippy::too_many_arguments)]
    fn new(
        name: &str,
        fx: &Fx,
        account: &str,
        token: &str,
        key: &str,
        clock: &VClock,
        tap: bool,
        live_url: Option<&str>,
    ) -> Self {
        let data = tempfile::tempdir().unwrap();
        let paths = SyncPaths::new(data.path(), None);
        let secrets = Arc::new(MemorySecrets::new(&format!("kalem-sync-2p-{name}")));
        secrets.set(&token_user(account), token).unwrap();
        secrets.set(&account_key_user(account), key).unwrap();
        let ops = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(GetGate::default());
        let doors_built = Arc::new(Mutex::new(Vec::new()));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let make_start = {
            let base = fx.fake.base.clone();
            let paths = paths.clone();
            let secrets = secrets.clone();
            let ops = ops.clone();
            let gate = gate.clone();
            let doors_built = doors_built.clone();
            let calls = calls.clone();
            let live_url = live_url.map(str::to_owned);
            let elapsed = clock.elapsed();
            let wall = clock.wall();
            let resume_probe = clock.resume_probe;
            move || {
                let base = base.clone();
                let built = doors_built.clone();
                let door = Box::new(move || {
                    let http = Http::for_test(&base, timeouts());
                    if tap {
                        http.set_canary_tap();
                    }
                    built.lock().unwrap().push(http.for_vault());
                    http
                });
                let doors = RecordingDoors {
                    inner: HostedDoors::for_test(
                        secrets.clone() as Arc<dyn crate::sync::keys::SecretStore>,
                        door,
                    ),
                    ops: ops.clone(),
                    gate: gate.clone(),
                    calls: calls.clone(),
                    report_excluded: false,
                    live_url: live_url.clone(),
                };
                Start {
                    paths: paths.clone(),
                    doors: Box::new(doors),
                    fs: Arc::new(StdFs),
                    emit: Arc::new(|_: &SyncSnapshot| {}),
                    clock: elapsed.clone(),
                    wall: wall.clone(),
                    tuning: crate::sync::worker::Tuning {
                        resume_probe,
                        ..crate::sync::worker_tests::fast_tuning()
                    },
                }
            }
        };
        let slot = Slot::default();
        let handle = slot
            .start(|| Some(make_start()))
            .expect("the worker starts");
        worker_tests::sign_in(&handle, account);
        Self {
            _data: data,
            paths,
            slot,
            handle,
            make_start: Box::new(make_start),
            secrets,
            ops,
            gate,
            doors_built,
            calls,
        }
    }

    fn snapshot(&self) -> SyncSnapshot {
        self.handle.snapshot()
    }

    fn ops(&self) -> Vec<&'static str> {
        self.ops.lock().unwrap().clone()
    }

    fn tapped(&self) -> Vec<Tapped> {
        self.doors_built
            .lock()
            .unwrap()
            .iter()
            .flat_map(Http::take_tap)
            .collect()
    }
}

fn tick_until(profiles: &[&Profile], clock: &VClock, what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..TICKS {
        if done() {
            return;
        }
        clock.advance(TICK_MS);
        for profile in profiles {
            profile.handle.send(Msg::Wake);
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("{what}: never happened within {TICKS} ticks");
}

fn settled(s: &SyncSnapshot) -> bool {
    s.book
        .as_ref()
        .is_some_and(|b| b.keys == SyncKeys::Ok && b.last_settled.is_some())
}

fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel == ".kalem" || rel == ".git" {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                stack.push(path);
            } else {
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

fn kalem_files(root: &Path, dir: &str) -> Vec<PathBuf> {
    let base = root.join(".kalem").join(dir);
    let Ok(entries) = std::fs::read_dir(&base) else {
        return Vec::new();
    };
    entries.map(|entry| entry.unwrap().path()).collect()
}

fn add_scene(project: &mut Project, title: &str, body: &str) -> String {
    let parent = project.binder_tree().unwrap().manuscript.id.clone();
    let created = project
        .node_create(&parent, NodeKind::Doc, title, None, None)
        .unwrap();
    write_scene(project, &created.id, body);
    created.id
}

fn write_scene(project: &mut Project, id: &str, body: &str) {
    let read = project.doc_read(id).unwrap();
    project.doc_write(id, body, &read.hash).unwrap();
}

fn open_book(project: &Project) -> OpenBook {
    let (project_id, title) = project.shared().sync_book();
    OpenBook {
        shared: project.shared(),
        project_id,
        title,
    }
}

struct World {
    fx: Fx,
    clock: VClock,
    account: String,
    key: kalem_sync_engine::crypto::secret::Zeroizing<String>,
    a: Profile,
    b: Profile,
    tmp: tempfile::TempDir,
    root_a: PathBuf,
    project_a: Project,
    scene: String,
    rpid: String,
}

fn world(tap: bool, title: &str, book: impl FnOnce(&mut Project) -> String) -> Option<World> {
    world_in(tap, title, "kitab", None, book)
}

fn world_in(
    tap: bool,
    title: &str,
    folder: &str,
    live_url: Option<&str>,
    book: impl FnOnce(&mut Project) -> String,
) -> Option<World> {
    world_on(VClock::new(super::NOW), tap, title, folder, live_url, book)
}

fn world_on(
    clock: VClock,
    tap: bool,
    title: &str,
    folder: &str,
    live_url: Option<&str>,
    book: impl FnOnce(&mut Project) -> String,
) -> Option<World> {
    let fx = Fx::setup(serde_json::json!({}))?;
    let token_b = match fx.signin_here(Fx::LOGIN, &fx.auth, None) {
        SigninOut::SignedIn(signed, _) => signed.token.expose().to_owned(),
        _ => panic!("the second device signs in"),
    };
    let account = fx.account_id().to_owned();
    let key_bytes = random_array::<32>().expect("os randomness");
    let key = encode_account_key(&key_bytes);
    let a = Profile::new("a", &fx, &account, fx.token(), &key, &clock, tap, live_url);
    let b = Profile::new("b", &fx, &account, &token_b, &key, &clock, tap, None);
    let tmp = tempfile::tempdir().unwrap();
    let root_a = tmp.path().join(format!("{folder}-a"));
    let mut project_a = Project::create(&root_a, title).unwrap();
    let scene = book(&mut project_a);
    a.handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root_a),
        book: Some(open_book(&project_a)),
    });
    tick_until(&[&a, &b], &clock, "A's first round", || {
        let s = a.snapshot();
        settled(&s) && s.enable == SyncEnable::Idle
    });
    let rpid = store::binding_of(&StdFs, &a.paths, &account, &store::root_key(&root_a))
        .unwrap()
        .expect("A's root is bound")
        .rpid;
    assert_ne!(
        rpid, fx.vault,
        "discovery passed the empty vault over and minted"
    );
    assert!(a.ops().iter().any(|op| writes(op)), "A uploaded its book");
    Some(World {
        fx,
        clock,
        account,
        key,
        a,
        b,
        tmp,
        root_a,
        project_a,
        scene,
        rpid,
    })
}

fn fetch(w: &World) -> PathBuf {
    let name = w
        .root_a
        .file_name()
        .unwrap()
        .to_string_lossy()
        .trim_end_matches("-a")
        .to_owned();
    let folder = w.tmp.path().join("unduhan").join(format!("{name}-b"));
    let folder_text = folder.to_string_lossy().into_owned();
    let handle = w.b.handle.book_handle(&w.account, &w.rpid);
    w.b.handle.send(Msg::FetchBook {
        book: w.b.handle.book(&handle),
        folder: folder_text.clone(),
    });
    tick_until(
        &[&w.a, &w.b],
        &w.clock,
        "B's download",
        || matches!(&w.b.snapshot().fetch, SyncFetch::Ready { root } if *root == folder_text),
    );
    assert_eq!(
        std::fs::read(folder.join("kalem.yaml")).unwrap(),
        std::fs::read(w.root_a.join("kalem.yaml")).unwrap(),
        "B's kalem.yaml is the vault's"
    );
    folder
}

fn open_b(w: &World, folder: &Path) -> Project {
    let (bound, opened) = bind::open(&w.b.handle, folder);
    let bound = bound.expect("the download bound the folder");
    assert!(!bound.bound.binding.off);
    let project = opened.expect("B's book opens");
    bind::drive(&w.b.handle, &project.shared(), &bound);
    project
}

fn fetch_and_open(w: &World) -> (PathBuf, Project) {
    let folder = fetch(w);
    let project = open_b(w, &folder);
    (folder, project)
}

impl World {
    fn shutdown(self, project_b: Project) {
        self.a.slot.shutdown();
        self.b.slot.shutdown();
        self.project_a.close().unwrap();
        project_b.close().unwrap();
    }
}

fn write_rows(fx: &Fx, from: usize) -> usize {
    fx.fake.seen()[from..]
        .iter()
        .filter(|row| row.method != "GET" && row.method != "HEAD")
        .filter(|row| row.route.as_deref() != Some("liveTicket"))
        .count()
}

#[test]
fn two_profiles_converge_and_b_with_no_folder_downloads_the_book() {
    let Some(w) = world(false, "Kitab", |project| {
        add_scene(project, "Perjalanan", "Hujan turun di Kedatangan.\n")
    }) else {
        return;
    };
    let seen_from = w.fx.fake.seen().len();
    let ops_from = w.b.ops().len();
    let (root_b, mut project_b) = fetch_and_open(&w);
    let mut asks: Vec<SyncAsk> = Vec::new();
    tick_until(&[&w.a, &w.b], &w.clock, "B converges with A", || {
        let s = w.b.snapshot();
        asks.extend(s.ask.clone());
        settled(&s) && tree(&root_b) == tree(&w.root_a)
    });
    assert!(asks.is_empty(), "B's download asked: {asks:?}");
    let b_ops = w.b.ops()[ops_from..].to_vec();
    assert!(
        b_ops.iter().all(|op| !writes(op)),
        "B's first sync sent a write: {b_ops:?}"
    );
    assert!(b_ops.contains(&"Get"), "B fetched the book's objects");
    assert_eq!(
        write_rows(&w.fx, seen_from),
        0,
        "no mutating request reached the fake while B joined"
    );
    let calls = w.b.calls.lock().unwrap().clone();
    assert!(calls.is_empty(), "B never discovered or minted: {calls:?}");
    let state = store::read_vault(&StdFs, &w.b.paths.vault(&w.account, &w.rpid).unwrap())
        .unwrap()
        .expect("B's state file");
    assert!(
        state.adopted_reports.is_empty(),
        "B's reconcile reported an adoption"
    );
    assert!(
        project_b.conflicts_list().unwrap().is_empty(),
        "no conflict copy"
    );
    assert!(kalem_files(&root_b, "conflicts").is_empty());
    assert!(
        kalem_files(&root_b, "kept").is_empty(),
        "nothing kept aside"
    );
    assert_eq!(
        project_b.doc_read(&w.scene).unwrap().body,
        "Hujan turun di Kedatangan.\n",
        "B's store holds A's scene"
    );
    let mut w = w;
    write_scene(&mut w.project_a, &w.scene.clone(), "Gerimis di atap.\n");
    tick_until(&[&w.a, &w.b], &w.clock, "A's edit reaches B", || {
        project_b
            .doc_read(&w.scene)
            .is_ok_and(|read| read.body == "Gerimis di atap.\n")
    });
    assert_eq!(
        tree(&root_b),
        tree(&w.root_a),
        "B holds A's edit file for file"
    );
    assert!(w.b.snapshot().ask.is_none());
    let _ = &mut project_b;
    w.shutdown(project_b);
}

#[test]
fn probe_a_scene_made_on_b_before_its_first_round_ends() {
    let Some(w) = world(false, "Kitab", |project| {
        add_scene(project, "Perjalanan", "Hujan turun di Kedatangan.\n")
    }) else {
        return;
    };
    let root_b = fetch(&w);
    let (tx, entered) = mpsc::channel();
    *w.b.gate.entered.lock().unwrap() = Some(tx);
    w.b.gate.armed.store(true, Ordering::SeqCst);
    let mut project_b = open_b(&w, &root_b);
    let mut caught = false;
    for _ in 0..TICKS {
        if entered.try_recv().is_ok() {
            caught = true;
            break;
        }
        w.clock.advance(TICK_MS);
        w.b.handle.send(Msg::Wake);
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(caught, "B's first round reached an object GET");
    let made = add_scene(&mut project_b, "Catatan B", "Ditulis di B.\n");
    assert!(
        !root_b.join("manuscript/_folder.yaml").exists(),
        "B writes no missing folder file while its first round runs"
    );
    w.b.gate.released.store(true, Ordering::SeqCst);
    let mut asks: Vec<SyncAsk> = Vec::new();
    tick_until(&[&w.a, &w.b], &w.clock, "the probe converges", || {
        let b = w.b.snapshot();
        asks.extend(b.ask.clone());
        settled(&w.a.snapshot())
            && settled(&b)
            && w.project_a.doc_read(&made).is_ok()
            && project_b.doc_read(&w.scene).is_ok()
            && tree(&root_b) == tree(&w.root_a)
    });
    assert!(asks.is_empty(), "B's first sync asks nothing: {asks:?}");
    assert!(
        project_b.conflicts_list().unwrap().is_empty(),
        "no conflict copy on B"
    );
    assert!(w.project_a.conflicts_list().unwrap().is_empty(), "nor on A");
    assert!(kalem_files(&root_b, "conflicts").is_empty());
    assert!(kalem_files(&w.root_a, "conflicts").is_empty());
    assert_eq!(project_b.doc_read(&made).unwrap().body, "Ditulis di B.\n");
    assert_eq!(w.project_a.doc_read(&made).unwrap().body, "Ditulis di B.\n");
    assert_eq!(
        project_b.doc_read(&w.scene).unwrap().body,
        "Hujan turun di Kedatangan.\n"
    );
    let _ = &mut project_b;
    w.shutdown(project_b);
}

pub(super) const MARKERS: [(&str, &str); 9] = [
    ("scene body", "KnrBodÿQ7"),
    ("scene title", "KnrTtlÿQ7"),
    ("folder name", "KnrFldÿQ7"),
    ("Codex alias", "KnrAlsÿQ7"),
    ("kalem.yaml", "KnrYmlÿQ7"),
    ("research note", "KnrResÿQ7"),
    ("device hostname", "KnrDevÿQ7"),
    ("device slug", "knrdev-q7"),
    ("book folder", "KnrRtfÿQ7"),
];

fn b64(bytes: &[u8], url: bool) -> String {
    let table: &[u8; 64] = if url {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    } else {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
    };
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.len();
        let v = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..=n {
            out.push(table[((v >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

pub(crate) fn spellings(marker: &str) -> Vec<Vec<u8>> {
    use unicode_normalization::UnicodeNormalization;
    let mut out: Vec<Vec<u8>> = Vec::new();
    let utf8 = marker.as_bytes().to_vec();
    out.push(utf8.clone());
    out.push(marker.encode_utf16().flat_map(u16::to_le_bytes).collect());
    out.push(marker.encode_utf16().flat_map(u16::to_be_bytes).collect());
    out.push(marker.nfd().collect::<String>().into_bytes());
    out.push(marker.to_lowercase().into_bytes());
    let percent: String = utf8
        .iter()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (*b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    out.push(percent.as_bytes().to_vec());
    let mut lower_hex = percent.as_bytes().to_vec();
    let mut at = 0;
    while at < lower_hex.len() {
        if lower_hex[at] == b'%' {
            lower_hex[at + 1..at + 3].make_ascii_lowercase();
            at += 3;
        } else {
            at += 1;
        }
    }
    out.push(lower_hex);
    out.push(percent.to_ascii_lowercase().into_bytes());
    for offset in 0..3 {
        let mut padded = vec![0u8; offset];
        padded.extend_from_slice(&utf8);
        for url in [false, true] {
            let full = b64(&padded, url);
            let first = offset.div_ceil(3);
            let last = padded.len() / 3;
            if last > first {
                out.push(full.as_bytes()[first * 4..last * 4].to_vec());
            }
        }
    }
    let hex: String = utf8.iter().map(|b| format!("{b:02x}")).collect();
    out.push(hex.clone().into_bytes());
    out.push(hex.to_uppercase().into_bytes());
    out
}

pub(crate) fn find_marker(haystack: &[u8]) -> Option<&'static str> {
    for (surface, marker) in MARKERS {
        for spelling in spellings(marker) {
            if spelling.len() >= 6 && haystack.windows(spelling.len()).any(|w| w == spelling) {
                return Some(surface);
            }
        }
    }
    None
}

pub(crate) fn marker(source: &str) -> &'static str {
    MARKERS
        .iter()
        .find(|(label, _)| *label == source)
        .unwrap()
        .1
}

pub(crate) fn assert_clean(surface: &str, bytes: &[u8]) {
    assert_eq!(find_marker(bytes), None, "a marker reached {surface}");
}

fn reopen(profile: &Profile, root: &Path) -> Project {
    let (bound, project) = bind::open(&profile.handle, root);
    let project = project.unwrap();
    bind::drive(&profile.handle, &project.shared(), &bound.unwrap());
    project
}

fn enable(profile: &Profile, root: &Path, project: &Project) {
    profile.handle.send(Msg::Enable {
        fresh_binding: false,
        key: store::root_key(root),
        book: Some(open_book(project)),
        request: None,
        allow_upload: true,
    });
}

fn answer(w: &World, profile: &Profile, project: &Project, choice: SyncChoice) {
    let snapshot = profile.snapshot();
    let (id, question) = match snapshot.ask.expect("there is a question to answer") {
        SyncAsk::FirstSync { id, question, .. }
        | SyncAsk::BulkDelete { id, question, .. }
        | SyncAsk::RemoteMissing { id, question, .. }
        | SyncAsk::OlderCopy { id, question, .. }
        | SyncAsk::JoinExisting { id, question, .. } => (id, question),
    };
    profile.handle.send(Msg::Answer(AnswerSubmission {
        id,
        choice,
        worker_session: snapshot.worker_session,
        question,
        submission: question,
        shared: Some(project.shared()),
    }));
    tick_until(
        &[profile],
        &w.clock,
        "the question's numbered answer",
        || {
            profile.snapshot().answer_done.is_some_and(|done| {
                done.question == question
                    && done.submission == question
                    && done.result == SyncAnswerResult::Accepted
            })
        },
    );
}

fn set_history(project: &mut Project, root: &Path) {
    let mut config = HistoryConfig::new(root.to_owned());
    config.worker = false;
    project.set_history(config);
}

#[test]
fn the_canary_finds_no_marker_on_any_worker_surface() {
    super::canary::check_ipc_fixture();
    super::canary::capture_panics();
    let title = format!("Kitab {}", marker("kalem.yaml"));
    let folder = format!("buku-{}", marker("book folder"));
    let (changed, change) = mpsc::channel::<String>();
    let change = Mutex::new(Some(change));
    let socket = crate::sync::stub::WsStub::start(move |mut peer| {
        peer.send(r#"{"t":"hello","vaults":{},"account":null,"notices":"r7"}"#);
        let first = change.lock().unwrap().take();
        if let Some(first) = first
            && let Ok(vault) = first.recv_timeout(Duration::from_secs(5))
        {
            peer.send(&format!(
                r#"{{"t":"changed","vault":"{vault}","cursor":"c2","by":"d"}}"#
            ));
        }
        peer.record_until_close();
    });
    let device = crate::core::stats::device_id(marker("device hostname"), "abcd");
    assert_eq!(device, format!("{}-abcd", marker("device slug")));
    let mut bulk_ids = Vec::new();
    let Some(w) = world_in(true, &title, &folder, Some(socket.url()), |project| {
        project.set_device(&device);
        let root = project.binder_tree().unwrap().manuscript.id.clone();
        let folder = project
            .node_create(&root, NodeKind::Folder, marker("folder name"), None, None)
            .unwrap();
        let scene = project
            .node_create(&folder.id, NodeKind::Doc, marker("scene title"), None, None)
            .unwrap();
        write_scene(
            project,
            &scene.id,
            &format!("Hujan {} turun.\n", marker("scene body")),
        );
        let alias = crate::core::model::Alias {
            text: marker("Codex alias").to_owned(),
            case: crate::core::model::AliasCase::Auto,
            disabled: false,
        };
        project
            .codex_create(
                crate::core::model::CodexKind::Character,
                "Tokoh",
                &[alias],
                None,
            )
            .unwrap();
        project
            .research_note_create(&format!("Catatan {}", marker("research note")))
            .unwrap();
        for n in 0..10 {
            bulk_ids.push(add_scene(
                project,
                &format!("{} {n}", marker("scene title")),
                "Hujan.\n",
            ));
        }
        scene.id
    }) else {
        return;
    };
    let mut w = w;
    changed.send(w.rpid.clone()).unwrap();
    tick_until(&[&w.a], &w.clock, "the live socket sends a ping", || {
        socket.pings() > 0
    });
    let writes_before = w.a.ops().iter().filter(|op| writes(op)).count();
    write_scene(
        &mut w.project_a,
        &w.scene.clone(),
        &format!("Gerimis {} lagi.\n", marker("scene body")),
    );
    w.project_a
        .node_rename(&w.scene, &format!("{} baru", marker("scene title")))
        .unwrap();
    w.project_a.node_rename_file(&w.scene).unwrap();
    tick_until(&[&w.a, &w.b], &w.clock, "A's edits upload", || {
        settled(&w.a.snapshot()) && w.a.ops().iter().filter(|op| writes(op)).count() > writes_before
    });
    let (root_b, mut project_b) = fetch_and_open(&w);
    set_history(&mut project_b, &w.tmp.path().join("history-b"));
    tick_until(&[&w.a, &w.b], &w.clock, "B converges", || {
        settled(&w.b.snapshot()) && tree(&root_b) == tree(&w.root_a)
    });
    let edit_a = format!("{} A has rain.\n", marker("scene body"));
    let edit_b = format!("{} B has wind.\n", marker("scene body"));
    write_scene(&mut w.project_a, &w.scene, &edit_a);
    write_scene(&mut project_b, &w.scene, &edit_b);
    tick_until(
        &[&w.a, &w.b],
        &w.clock,
        "the clash leaves a conflict copy",
        || {
            [&w.project_a, &project_b].iter().any(|project| {
                project
                    .shared()
                    .conflicts_list()
                    .unwrap()
                    .iter()
                    .any(|copy| {
                        copy.source == ConflictSource::KalemSync
                            && copy.doc_id.as_deref() == Some(&w.scene)
                    })
            })
        },
    );
    let clash = [&w.project_a, &project_b]
        .iter()
        .find_map(|project| {
            let shared = project.shared();
            let item = shared.conflicts_list().unwrap().into_iter().find(|copy| {
                copy.source == ConflictSource::KalemSync && copy.doc_id.as_deref() == Some(&w.scene)
            })?;
            let detail = shared
                .conflict_read(&item.id, crate::core::model::DiffGranularity::Word)
                .unwrap();
            Some(detail)
        })
        .expect("a Kalem Sync conflict opens in Compare");
    let mine = clash.mine.as_deref().expect("the local copy is there");
    assert!(
        (mine == edit_a && clash.theirs == edit_b) || (mine == edit_b && clash.theirs == edit_a),
        "Compare retains both offline edits"
    );
    let sidecars = [
        kalem_files(&w.root_a, "conflicts"),
        kalem_files(&root_b, "conflicts"),
    ];
    assert!(
        sidecars
            .iter()
            .flatten()
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .any(|path| find_marker(&std::fs::read(path).unwrap()).is_some()),
        "the clash sidecar records a marked path"
    );
    assert!(
        project_b
            .history_list(None)
            .unwrap()
            .iter()
            .any(|version| version.reason == Some(CheckpointReason::BeforeSync)),
        "B made the before_sync checkpoint before applying the marked change"
    );
    let snapshot = project_b
        .history_snapshot(Some(marker("kalem.yaml")))
        .unwrap();
    assert_eq!(snapshot.title.as_deref(), Some(marker("kalem.yaml")));

    w.project_a.node_trash(&w.scene).unwrap();
    tick_until(&[&w.a, &w.b], &w.clock, "the delete reaches B", || {
        settled(&w.b.snapshot()) && tree(&root_b) == tree(&w.root_a)
    });

    assert!(w.a.handle.drain(&w.project_a.shared()));
    w.project_a.close().unwrap();
    let stats = crate::core::stats::csv_path(&device);
    assert!(
        w.root_a.join(&stats).is_file(),
        "close produced marked stats"
    );
    w.project_a = reopen(&w.a, &w.root_a);
    tick_until(
        &[&w.a, &w.b],
        &w.clock,
        "B downloads the sealed stats",
        || root_b.join(&stats).is_file(),
    );

    let c = Profile::new(
        "join",
        &w.fx,
        &w.account,
        w.fx.token(),
        &w.key,
        &w.clock,
        true,
        None,
    );
    let join_root = w.tmp.path().join(format!("{folder}-join"));
    worker_tests::copy_tree(&w.root_a, &join_root);
    let mut join_book = Project::open(&join_root).unwrap();
    write_scene(&mut join_book, &bulk_ids[0], &edit_b);
    enable(&c, &join_root, &join_book);
    tick_until(
        &[&c],
        &w.clock,
        "discovery shows the marked title",
        || matches!(c.snapshot().ask, Some(SyncAsk::JoinExisting { title: shown, .. }) if shown == title),
    );
    answer(&w, &c, &join_book, SyncChoice::Join);
    tick_until(&[&c], &w.clock, "joining requests a reopen", || {
        c.snapshot().enable == SyncEnable::Reopen
    });
    join_book.close().unwrap();
    let join_book = reopen(&c, &join_root);
    tick_until(
        &[&c],
        &w.clock,
        "different scene text raises first sync",
        || matches!(c.snapshot().ask, Some(SyncAsk::FirstSync { n, .. }) if n > 0),
    );
    answer(&w, &c, &join_book, SyncChoice::UseThis);
    tick_until(&[&c], &w.clock, "first sync settles after Use this", || {
        let snap = c.snapshot();
        snap.ask.is_none() && settled(&snap)
    });
    c.slot.shutdown();
    join_book.close().unwrap();

    w.a.handle.send(Msg::Retry);
    tick_until(
        &[&w.a, &w.b],
        &w.clock,
        "the first-sync choice reaches A",
        || {
            w.project_a
                .doc_read(&bulk_ids[0])
                .is_ok_and(|scene| scene.body == edit_b)
        },
    );
    for id in bulk_ids.iter().skip(2) {
        let path = w.project_a.shared().sync_node_path(id).unwrap();
        std::fs::remove_file(w.root_a.join(path)).unwrap();
    }
    w.clock.advance(601_000);
    w.a.handle.send(Msg::Retry);
    tick_until(
        &[&w.a],
        &w.clock,
        "the bulk delete lists marked titles",
        || {
            matches!(w.a.snapshot().ask, Some(SyncAsk::BulkDelete { titles, .. })
            if titles.iter().any(|title| title.contains(marker("scene title"))))
        },
    );
    answer(&w, &w.a, &w.project_a, SyncChoice::DeleteThem);

    let account_key = kalem_sync_engine::crypto::secret::AccountKey::from_bytes(
        crate::sync::keys::decode_account_key(&w.key).unwrap(),
    );
    w.fx.http.set_canary_tap();
    let mut remote = crate::sync::hosted::HostedRemote::bind(
        &w.fx.http,
        &w.fx.gov,
        w.rpid.clone(),
        w.fx.token(),
        w.fx.now,
    );
    let project = remote
        .read_kproject(w.fx.now, &account_key)
        .unwrap()
        .expect("A wrote k/project");
    assert_eq!(project.title, title, "k/project seals the book's title");
    let keys = kalem_sync_engine::vault::VaultKeys {
        rpid: w.rpid.clone(),
        content: kalem_sync_engine::crypto::derive::content_key(&project.pk),
        name: kalem_sync_engine::crypto::derive::name_key(&project.pk),
        blob: kalem_sync_engine::crypto::derive::blob_key(&project.pk),
        ident: kalem_sync_engine::crypto::derive::ident_key(&project.pk),
    };
    let rel = w.project_a.shared().sync_node_path(&bulk_ids[0]).unwrap();
    let ident = kalem_sync_engine::model::Ident::parse(&bulk_ids[0]).unwrap();
    let missing = keys.key_of(&rel, &kalem_sync_engine::model::IdentOf::Id(ident));
    *w.a.gate.missing.lock().unwrap() = Some((missing.clone(), true));
    w.clock.advance(61_200);
    w.a.handle.send(Msg::Retry);
    tick_until(
        &[&w.a],
        &w.clock,
        "the missing object asks with its marked title",
        || {
            matches!(w.a.snapshot().ask, Some(SyncAsk::RemoteMissing { name: Some(name), .. })
            if name.contains(marker("scene title")))
        },
    );
    answer(&w, &w.a, &w.project_a, SyncChoice::Reupload);
    tick_until(
        &[&w.a],
        &w.clock,
        "the missing object is available again",
        || {
            w.a.gate.missing.lock().unwrap().is_none()
                && w.a.snapshot().ask.is_none()
                && matches!(
                    kalem_sync_engine::remote::RemoteExec::exec(
                        &mut remote,
                        &RemoteOp::Get {
                            key: missing.clone()
                        }
                    ),
                    Ok(Reply::Object { .. })
                )
        },
    );

    assert!(w.a.handle.drain(&w.project_a.shared()));
    w.project_a.close().unwrap();
    std::fs::rename(&w.root_a, w.tmp.path().join("original-a")).unwrap();
    let replacement = Project::create(&w.root_a, &title).unwrap();
    replacement.close().unwrap();
    w.project_a = reopen(&w.a, &w.root_a);
    tick_until(
        &[&w.a],
        &w.clock,
        "the replacement pauses as a different book",
        || {
            w.a.snapshot()
                .book
                .is_some_and(|book| book.pause == Some(SyncPause::DifferentBook))
        },
    );
    enable(&w.a, &w.root_a, &w.project_a);
    tick_until(
        &[&w.a],
        &w.clock,
        "the replacement gets a new binding",
        || {
            w.a.snapshot().enable == SyncEnable::Reopen
                && store::binding_of(&StdFs, &w.a.paths, &w.account, &store::root_key(&w.root_a))
                    .unwrap()
                    .is_some_and(|binding| binding.rpid != w.rpid)
        },
    );
    let replacement_rpid =
        store::binding_of(&StdFs, &w.a.paths, &w.account, &store::root_key(&w.root_a))
            .unwrap()
            .unwrap()
            .rpid;
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    w.project_a.close().unwrap();
    project_b.close().unwrap();
    let mut tapped = w.fx.http.take_tap();
    tapped.extend(w.a.tapped());
    tapped.extend(w.b.tapped());
    tapped.extend(c.tapped());

    let mut stats_sealed = false;
    let mut sealed_projects = std::collections::BTreeSet::new();
    let mut objects = 0;
    for t in &tapped {
        assert_clean(
            "an HTTP URL",
            t.url
                .as_ref()
                .expect("the wire tap recorded a URL")
                .as_bytes(),
        );
        for (name, value) in &t.headers {
            assert_clean("an HTTP header name", name.as_bytes());
            assert_clean("an HTTP header value", value.as_bytes());
        }
        assert_clean("an HTTP body", &t.body);
        if t.method != "PUT" {
            if !t.body.is_empty() {
                let body: serde_json::Value = serde_json::from_slice(&t.body)
                    .expect("the fake admitted a typed JSON control request");
                assert!(body.is_object());
            }
            continue;
        }
        if let Some((prefix, object)) = t.path.split_once("/o/") {
            let vault = prefix.rsplit('/').next().unwrap();
            if object == "k/project" {
                assert!(vault == w.rpid || vault == replacement_rpid);
                let meta =
                    kalem_sync_engine::vault::open_project(&account_key, vault, &t.body).unwrap();
                assert_eq!(meta.title, title);
                sealed_projects.insert(vault);
            } else {
                assert_eq!(vault, w.rpid);
                let key = Key::parse(object).expect("an object key");
                let opened = kalem_sync_engine::vault::open(&keys, &key, &t.body)
                    .expect("every object body opens as a sealed file or tomb");
                if let kalem_sync_engine::vault::Opened::File(file) = opened {
                    stats_sealed |= file.meta.path == stats;
                    assert!(
                        !file.meta.path.starts_with(".git/"),
                        "History stays in the local repo"
                    );
                }
                objects += 1;
            }
        }
    }
    assert!(
        objects >= 5 && tapped.len() > 20,
        "the taps saw the traffic"
    );
    assert!(
        tapped.iter().any(|t| t.path == "/v1/live/ticket"),
        "the tapped door obtained a live ticket"
    );
    let handshakes = socket.handshakes();
    assert!(!handshakes.is_empty(), "the ticket was used for an upgrade");
    for upgrade in handshakes {
        assert_clean("a WebSocket upgrade URL", upgrade.path.as_bytes());
        for (name, value) in upgrade.headers {
            assert_clean("a WebSocket upgrade header name", name.as_bytes());
            assert_clean("a WebSocket upgrade header value", value.as_bytes());
        }
    }
    let (sent, received) = socket.frames();
    assert!(
        sent.iter()
            .any(|frame| frame.starts_with(br#"{"t":"hello","#))
    );
    assert!(
        sent.iter()
            .any(|frame| frame.starts_with(br#"{"t":"changed","#))
    );
    assert!(!received.is_empty(), "the stub recorded a client frame");
    for frame in sent {
        assert_clean("a server-to-client WebSocket frame", &frame);
    }
    for frame in received {
        assert_clean("a client-to-server WebSocket frame", &frame);
    }
    assert_eq!(
        sealed_projects,
        std::collections::BTreeSet::from([w.rpid.as_str(), replacement_rpid.as_str()])
    );
    assert!(
        stats_sealed,
        "the hostname reached the network inside an opened seal"
    );
    let logs = crate::core::captured_log();
    assert!(
        logs.iter()
            .any(|line| line.starts_with("sync timing ") && line.contains("http "))
    );
    for line in logs {
        let surface = if line.starts_with("sync timing ") {
            "a sync timing log line"
        } else {
            "an app log line"
        };
        assert_clean(surface, line.as_bytes());
    }
    for profile in [&w.a, &w.b, &c] {
        assert_clean(
            "a keychain service name",
            profile.secrets.service().as_bytes(),
        );
        for (user, _) in profile.secrets.all() {
            assert_clean("a keychain item name", user.as_bytes());
        }
    }
    super::canary::assert_panics_clean(|message| assert_clean("panic output", message.as_bytes()));

    let details =
        crate::core::report::details(w.tmp.path(), "D5.3", crate::core::update::Flavour::Plain);
    let report = crate::core::report::ReportDraft {
        story: "Sync asked a question.".into(),
        email: None,
        screenshot: None,
        no_ai: true,
        locale: "en".into(),
        window: Some(folder.clone()),
        recent_errors: vec!["sync_enable:io".into(), format!("sync_enable: {title}")],
        sync_states: None,
        crash_log: None,
    };
    let payload = crate::core::report::payload(&report, &details).unwrap();
    assert_clean(
        "the Rust Report payload",
        &serde_json::to_vec(&payload).unwrap(),
    );
    assert_eq!(payload["story"], report.story);
    assert!(payload.get("context").is_none());
    assert_eq!(
        payload["details"]["recentErrors"],
        serde_json::json!(["sync_enable:io"])
    );
    assert!(payload["details"].get("window").is_none());
}

#[test]
fn probe_a_scene_in_a_bare_subfolder_after_a_restart() {
    let mut sub_path = String::new();
    let Some(w) = world(false, "Kitab", |project| {
        let parent = project.binder_tree().unwrap().manuscript.id.clone();
        let sub = project
            .node_create(&parent, NodeKind::Folder, "Bab", None, None)
            .unwrap();
        let scene = project
            .node_create(&sub.id, NodeKind::Doc, "Di Bab", None, None)
            .unwrap();
        write_scene(project, &scene.id, "Isi bab.\n");
        let tree = project.binder_tree().unwrap();
        sub_path = tree
            .manuscript
            .children
            .iter()
            .find(|c| c.id == sub.id)
            .unwrap()
            .path
            .clone();
        let root = project.root();
        std::fs::remove_file(root.join(&sub_path).join("_folder.yaml")).unwrap();
        add_scene(project, "Perjalanan", "Hujan turun di Kedatangan.\n")
    }) else {
        return;
    };
    assert!(!w.root_a.join(&sub_path).join("_folder.yaml").exists());
    let (root_b, project_b) = fetch_and_open(&w);
    tick_until(&[&w.a, &w.b], &w.clock, "B converges", || {
        settled(&w.b.snapshot()) && tree(&root_b) == tree(&w.root_a)
    });
    assert!(w.b.handle.drain(&project_b.shared()));
    project_b.close().unwrap();
    let key = store::root_key(&root_b);
    let mut binding = store::binding_of(&StdFs, &w.b.paths, &w.account, &key)
        .unwrap()
        .unwrap();
    binding.settled = false;
    store::bind(&StdFs, &w.b.paths, &w.account, &key, binding).unwrap();
    let (tx, entered) = mpsc::channel();
    *w.b.gate.entered.lock().unwrap() = Some(tx);
    w.b.gate.any.store(true, Ordering::SeqCst);
    w.b.gate.armed.store(true, Ordering::SeqCst);
    let mut project_b = open_b(&w, &root_b);
    assert!(
        project_b.shared().awaits_first_sync(),
        "held again after the restart"
    );
    let mut caught = false;
    for _ in 0..TICKS {
        if entered.try_recv().is_ok() {
            caught = true;
            break;
        }
        w.clock.advance(TICK_MS);
        w.b.handle.send(Msg::Wake);
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(caught, "B's reopened round reached an op");
    let sub_id = project_b
        .binder_tree()
        .unwrap()
        .manuscript
        .children
        .iter()
        .find(|c| c.path == sub_path)
        .unwrap()
        .id
        .clone();
    let made = project_b
        .node_create(&sub_id, NodeKind::Doc, "Catatan B", None, None)
        .unwrap();
    write_scene(&mut project_b, &made.id, "Ditulis di B.\n");
    assert!(
        !root_b.join(&sub_path).join("_folder.yaml").exists(),
        "no missing folder file while the hold stands"
    );
    w.b.gate.released.store(true, Ordering::SeqCst);
    let mut asks: Vec<SyncAsk> = Vec::new();
    tick_until(
        &[&w.a, &w.b],
        &w.clock,
        "the restart probe converges",
        || {
            let b = w.b.snapshot();
            asks.extend(b.ask.clone());
            settled(&w.a.snapshot())
                && settled(&b)
                && w.project_a.doc_read(&made.id).is_ok()
                && tree(&root_b) == tree(&w.root_a)
        },
    );
    assert!(asks.is_empty(), "nothing asks: {asks:?}");
    assert!(project_b.conflicts_list().unwrap().is_empty());
    assert!(w.project_a.conflicts_list().unwrap().is_empty());
    w.shutdown(project_b);
}

struct HistoryScript<'a> {
    fx: &'a Fx,
    keys: VaultKeys,
    epoch: ProofEpoch,
}

impl<'a> HistoryScript<'a> {
    fn new(w: &'a World) -> Self {
        let account =
            AccountKey::from_bytes(crate::sync::keys::decode_account_key(&w.key).unwrap());
        let project = crate::sync::hosted::read_kproject(
            &w.fx.http,
            &w.fx.gov,
            w.fx.now,
            &w.rpid,
            w.fx.token(),
            &account,
        )
        .unwrap()
        .expect("the source vault has sealed metadata");
        let req = get_request(&w.rpid, &Key::parse_remote("k/project").unwrap());
        let response = w.fx.http.send(&req, Some(w.fx.token())).unwrap();
        assert_eq!(response.status(), 200);
        let epoch = ProofEpoch::parse(response.header(VAULT_EPOCH_HEADER).unwrap()).unwrap();
        Self {
            fx: &w.fx,
            keys: VaultKeys {
                rpid: w.rpid.clone(),
                content: content_key(&project.pk),
                name: name_key(&project.pk),
                blob: blob_key(&project.pk),
                ident: ident_key(&project.pk),
            },
            epoch,
        }
    }

    fn key(&self, counter: u64) -> HistoryKey {
        HistoryKey::new(DeviceId::parse("abcdefgh").unwrap(), counter).unwrap()
    }

    fn full(
        &self,
        key: &HistoryKey,
        parent: Option<u64>,
        title: &str,
        files: BTreeMap<String, ArchiveRow>,
        observations: &BTreeMap<[u8; 16], Stamp>,
        retained: &BTreeMap<[u8; 16], Stamp>,
    ) -> Vec<u8> {
        let meta = ManifestMeta {
            key: key.clone(),
            time: self.fx.now.as_u64(),
            reason: "manual".into(),
            title: Some(title.to_owned()),
            parent,
            full: true,
            deflate: false,
            tx_id: *random_array().unwrap(),
            pub_id: None,
        };
        let payload = ManifestPayload {
            files,
            removed: Default::default(),
            observations: observations.clone(),
            coverage: Coverage {
                file_max: 20 * 1024 * 1024,
                omitted: BTreeMap::new(),
                unknown: Default::default(),
            },
        };
        let context = Context::new("hist", &self.keys.rpid, &key.wire_key());
        let bytes = envelope::seal(
            self.keys.content.expose(),
            &context,
            &meta.canonical_json(),
            &payload.canonical_json(),
        )
        .unwrap();
        let checkpoint = Manifest::open(&self.keys, key, &bytes)
            .ok()
            .unwrap()
            .materialize(None)
            .unwrap();
        assert!(
            checkpoint.covers(retained),
            "the scripted full must cover the retained floors"
        );
        bytes
    }

    fn put(&self, key: &HistoryKey, body: &[u8], tip: &str, parent: Option<&str>) -> Response {
        super::put_history(
            self.fx,
            &self.keys.rpid,
            &self.epoch,
            &key.wire_key(),
            body,
            tip,
            parent,
        )
    }

    fn reference(&self, key: &HistoryKey, response: &Response) -> String {
        let version = crate::sync::hosted::other_key_version(response).unwrap();
        format!("{} {}", key.wire_key(), version.as_str())
    }

    fn get(&self, key: &HistoryKey) -> Response {
        let key = Key::parse_remote(&key.wire_key()).unwrap();
        self.fx
            .http
            .send(&get_request(&self.keys.rpid, &key), Some(self.fx.token()))
            .unwrap()
    }
}

fn assert_history_refusal(reply: &Response, code: &str) {
    assert_eq!(reply.status(), 409);
    let body: serde_json::Value = serde_json::from_slice(reply.body()).unwrap();
    assert_eq!(body["error"], code);
}

fn history_state(w: &World, profile: &Profile) -> kalem_sync_engine::state::SyncState {
    store::read_vault(&StdFs, &profile.paths.vault(&w.account, &w.rpid).unwrap())
        .unwrap()
        .expect("the book's state has been saved")
}

fn damaged_download(w: &World) -> (PathBuf, Project) {
    let (root, project) = fetch_and_open(w);
    tick_until(
        &[&w.b],
        &w.clock,
        "the damaged head settles live sync while keeping the Damaged notice",
        || {
            w.b.snapshot().book.is_some_and(|b| {
                !b.provisional
                    && b.last_settled.is_some()
                    && b.history_wait == Some(crate::core::sync_model::SyncHistoryWait::Damaged)
            })
        },
    );
    assert!(!history_state(w, &w.b).provisional);
    (root, project)
}

#[test]
fn c5_step10_1_history_tip_and_parent_cas_fence_the_repair() {
    use crate::core::sync_model::SyncHistoryWait::{Damaged, Reading};

    let Some(w) = world(false, "History CAS", |p| {
        add_scene(p, "First scene", "Draft text.\n")
    }) else {
        return;
    };
    let script = HistoryScript::new(&w);
    let first = script.key(1);
    let second = script.key(2);
    let damaged = script.put(&first, b"damaged head", "*", None);
    assert_eq!(damaged.status(), 201);
    let tip = script.reference(&first, &damaged);
    let (_root, project) = damaged_download(&w);
    let floors = history_state(&w, &w.b).history.floors;
    assert!(!floors.is_empty());
    let repair = script.full(
        &second,
        Some(1),
        "Repair",
        BTreeMap::new(),
        &floors,
        &floors,
    );

    assert_history_refusal(&script.put(&second, &repair, "*", None), "stale_tip");
    assert_history_refusal(
        &script.put(
            &second,
            &repair,
            &tip,
            Some(&format!("{} stale", first.wire_key())),
        ),
        "stale_parent",
    );
    assert_eq!(script.get(&second).status(), 404);
    let (entered, wait) = mpsc::channel();
    w.b.gate.released.store(false, Ordering::SeqCst);
    *w.b.gate.key.lock().unwrap() = Key::parse_remote(&first.wire_key());
    *w.b.gate.entered.lock().unwrap() = Some(entered);
    w.b.gate.armed.store(true, Ordering::SeqCst);
    w.b.handle.send(Msg::Retry);
    tick_until(
        &[&w.b],
        &w.clock,
        "a new History GET after both CAS refusals",
        || wait.try_recv().is_ok(),
    );
    let reading = w.b.snapshot();
    w.b.gate.released.store(true, Ordering::SeqCst);
    assert_eq!(reading.book.unwrap().history_wait, Some(Reading));
    tick_until(
        &[&w.b],
        &w.clock,
        "the retried History GET confirms the head is still damaged",
        || {
            w.b.snapshot()
                .book
                .is_some_and(|b| b.history_wait == Some(Damaged))
        },
    );
    assert!(!history_state(&w, &w.b).provisional);
    *w.b.gate.key.lock().unwrap() = None;

    assert_eq!(script.put(&second, &repair, &tip, None).status(), 201);
    w.b.handle.send(Msg::Retry);
    tick_until(
        &[&w.b],
        &w.clock,
        "an exact tip advances the reader",
        || {
            let snap = w.b.snapshot();
            settled(&snap) && snap.book.is_some_and(|b| b.history_wait.is_none())
        },
    );
    assert!(!history_state(&w, &w.b).provisional);
    assert!(w.b.snapshot().book.unwrap().history_wait.is_none());
    w.shutdown(project);
}

#[test]
fn c5_step10_2_provisional_download_completes_under_valid_and_repaired_heads() {
    for damaged in [false, true] {
        let Some(w) = world(false, "Provisional History", |p| {
            add_scene(p, "Chapter", "Before download.\n")
        }) else {
            return;
        };
        let script = HistoryScript::new(&w);
        let writer_floors = history_state(&w, &w.a).history.floors;
        assert!(!writer_floors.is_empty());
        let first = script.key(1);
        let sealed = script.full(
            &first,
            None,
            "First",
            BTreeMap::new(),
            &writer_floors,
            &writer_floors,
        );
        let body = if damaged {
            b"damaged head".as_slice()
        } else {
            &sealed
        };
        let created = script.put(&first, body, "*", None);
        assert_eq!(created.status(), 201);
        let mut project = if damaged {
            let (_root, project) = damaged_download(&w);
            project
        } else {
            let folder = fetch(&w);
            let (entered, wait) = mpsc::channel();
            *w.b.gate.key.lock().unwrap() = Key::parse_remote(&first.wire_key());
            *w.b.gate.entered.lock().unwrap() = Some(entered);
            w.b.gate.armed.store(true, Ordering::SeqCst);
            let project = open_b(&w, &folder);
            tick_until(
                &[&w.b],
                &w.clock,
                "first History GET after provisional install",
                || wait.try_recv().is_ok(),
            );
            assert!(history_state(&w, &w.b).provisional);
            project
        };
        assert_eq!(
            project.doc_read(&w.scene).unwrap().body,
            "Before download.\n"
        );
        write_scene(
            &mut project,
            &w.scene,
            "Written in the provisional download.\n",
        );
        if damaged {
            assert!(!history_state(&w, &w.b).provisional);
            tick_until(
                &[&w.a, &w.b],
                &w.clock,
                "edit syncs to peer while damaged History notice stands",
                || {
                    w.b.snapshot().book.is_some_and(|b| {
                        b.history_wait == Some(crate::core::sync_model::SyncHistoryWait::Damaged)
                    }) && w
                        .project_a
                        .doc_read(&w.scene)
                        .is_ok_and(|read| read.body == "Written in the provisional download.\n")
                },
            );
            let second = script.key(2);
            let retained = history_state(&w, &w.b).history.floors;
            let repair = script.full(
                &second,
                Some(1),
                "Repair",
                BTreeMap::new(),
                &retained,
                &retained,
            );
            assert_eq!(
                script
                    .put(&second, &repair, &script.reference(&first, &created), None)
                    .status(),
                201
            );
            w.b.handle.send(Msg::Retry);
        } else {
            w.b.gate.released.store(true, Ordering::SeqCst);
        }
        tick_until(
            &[&w.a, &w.b],
            &w.clock,
            "completed download sends its preserved edit",
            || {
                let snap = w.b.snapshot();
                settled(&snap)
                    && snap.book.is_some_and(|b| b.history_wait.is_none())
                    && w.project_a
                        .doc_read(&w.scene)
                        .is_ok_and(|read| read.body == "Written in the provisional download.\n")
            },
        );
        assert!(!history_state(&w, &w.b).provisional);
        assert!(w.b.snapshot().book.unwrap().history_wait.is_none());
        assert_eq!(
            project.doc_read(&w.scene).unwrap().body,
            "Written in the provisional download.\n"
        );
        w.shutdown(project);
    }
}

#[test]
fn c5_step10_3_history_canary_stays_inside_sealed_objects() {
    use kalem_sync_engine::crypto::{encoding::to_b64url, ids::bid};
    use kalem_sync_engine::meta::BlobMeta;
    use kalem_sync_engine::remote::{Cond, RemoteExec};
    use kalem_sync_engine::vault::seal_blob;

    let Some(w) = world(true, "History canary", |p| {
        add_scene(p, "Scene", "Live text.\n")
    }) else {
        return;
    };
    let title = "private-history-title-marker";
    let path = "manuscript/private-history-archive-marker.md";
    let witness = *b"witnesscanaryxyz";
    let witness_encoded = to_b64url(&witness);
    let script = HistoryScript::new(&w);
    w.fx.http.set_canary_tap();
    let archive = b"Archived text.";
    let blob = Key::parse(&format!("b/{}", bid(&script.keys.blob, archive))).unwrap();
    let size = archive.len() as u64;
    let sealed_blob = seal_blob(
        &script.keys,
        &blob,
        &BlobMeta {
            size,
            deflate: false,
        },
        archive,
    )
    .unwrap();
    let mut remote = crate::sync::hosted::HostedRemote::bind(
        &w.fx.http,
        &w.fx.gov,
        w.rpid.clone(),
        w.fx.token(),
        w.fx.now,
    );
    assert!(matches!(
        remote.exec(&RemoteOp::Put {
            epoch: Some(script.epoch.clone()),
            key: blob.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed_blob,
        }),
        Ok(Reply::Stored { .. })
    ));
    let archive_rows = BTreeMap::from([(
        path.to_owned(),
        ArchiveRow {
            blob,
            size,
            live_key: None,
            ident: None,
        },
    )]);
    let required = history_state(&w, &w.a).history.floors;
    let mut observations = required.clone();
    observations.insert(
        witness,
        Stamp {
            counter: 1,
            device: DeviceId::parse("zzzzzzzz").unwrap(),
        },
    );
    let first = script.key(1);
    let sealed = script.full(&first, None, title, archive_rows, &observations, &required);
    assert_eq!(script.put(&first, &sealed, "*", None).status(), 201);
    let (_root, project) = fetch_and_open(&w);
    tick_until(
        &[&w.b],
        &w.clock,
        "the reader opens the marked checkpoint",
        || settled(&w.b.snapshot()),
    );
    let served = script.get(&first);
    assert_eq!(served.status(), 200);
    let opened = Manifest::open(&script.keys, &first, served.body())
        .ok()
        .unwrap();
    assert_eq!(opened.meta().title.as_deref(), Some(title));
    assert!(opened.payload().files.contains_key(path));
    assert!(opened.payload().observations.contains_key(&witness));
    assert!(history_state(&w, &w.b).history.floors.get(&witness) == observations.get(&witness));

    let markers = [
        title,
        "private-history-archive-marker",
        "witnesscanaryxyz",
        witness_encoded.as_str(),
    ];
    let clean = |text: &str| markers.iter().all(|marker| !text.contains(marker));
    let snapshot = serde_json::to_string(&w.b.snapshot()).unwrap();
    assert!(clean(&snapshot));
    for identifier in [
        w.rpid.as_str(),
        first.wire_key().as_str(),
        opened.payload().files[path].blob.as_str(),
    ] {
        assert!(!snapshot.contains(identifier));
    }
    let traffic: Vec<_> =
        w.fx.http
            .take_tap()
            .into_iter()
            .chain(w.a.tapped())
            .chain(w.b.tapped())
            .collect();
    assert!(
        traffic
            .iter()
            .any(|req| req.method == "PUT" && req.path.ends_with(&first.wire_key()))
    );
    assert!(
        traffic
            .iter()
            .any(|req| req.method == "GET" && req.path.ends_with(&first.wire_key()))
    );
    for req in &traffic {
        assert!(clean(
            req.url
                .as_deref()
                .expect("the actual request URL was captured")
        ));
        assert!(
            req.headers
                .iter()
                .all(|(name, value)| clean(name) && clean(value))
        );
    }
    w.shutdown(project);
    let logs = crate::core::captured_log();
    assert!(!logs.is_empty());
    assert!(
        logs.iter().all(|line| clean(line)),
        "History canary reached a log line"
    );
}

#[test]
fn a6_job3_sync_restart_history_heals_foreign_damage_and_coalesces_clicks() {
    use crate::core::sync_model::SyncHistoryWait;

    let Some(mut w) = world(false, "History restart", |p| {
        add_scene(p, "Chapter", "Initial draft.\n")
    }) else {
        return;
    };
    publisher_canary::supply_account_view(&w);
    let history_root = w.root_a.with_extension("history");
    set_history(&mut w.project_a, &history_root);
    let binding_nonce =
        w.a.snapshot()
            .book
            .and_then(|book| book.binding_nonce)
            .expect("device A has an open binding nonce");
    let (tx, rx) = mpsc::channel();
    w.a.handle.send(Msg::HistoryConsent {
        shared: w.project_a.shared(),
        binding_nonce: binding_nonce.clone(),
        on: true,
        done: tx,
    });
    let mut consent_reply = None;
    tick_until(&[&w.a], &w.clock, "History consent turns on", || {
        consent_reply = rx.try_recv().ok();
        consent_reply.is_some()
    });
    consent_reply.unwrap().expect("History consent succeeds");

    let script = HistoryScript::new(&w);
    let foreign = script.key(1);
    assert_eq!(
        script
            .put(&foreign, b"damaged foreign head", "*", None)
            .status(),
        201
    );
    w.a.handle.send(Msg::Retry);
    tick_until(
        &[&w.a],
        &w.clock,
        "device A observes damaged foreign History with restart available",
        || {
            w.a.snapshot().book.is_some_and(|book| {
                book.history_wait == Some(SyncHistoryWait::Damaged)
                    && book.history_restart == Some(true)
            })
        },
    );

    let (stale_tx, stale_rx) = mpsc::channel();
    w.a.handle.send(Msg::RestartHistory {
        shared: w.project_a.shared(),
        binding_nonce: "stale-nonce".into(),
        done: stale_tx,
    });
    tick_until(&[&w.a], &w.clock, "stale restart nonce is rejected", || {
        stale_rx.try_recv().is_ok_and(|res| res.is_err())
    });

    let (tx1, rx1) = mpsc::channel();
    let (tx2, rx2) = mpsc::channel();
    w.a.handle.send(Msg::RestartHistory {
        shared: w.project_a.shared(),
        binding_nonce: binding_nonce.clone(),
        done: tx1,
    });
    w.a.handle.send(Msg::RestartHistory {
        shared: w.project_a.shared(),
        binding_nonce: binding_nonce.clone(),
        done: tx2,
    });
    tick_until(&[&w.a], &w.clock, "both restart calls answer ok", || {
        rx1.try_recv().is_ok_and(|r| r.is_ok())
    });
    tick_until(
        &[&w.a],
        &w.clock,
        "second coalesced restart answers ok",
        || rx2.try_recv().is_ok_and(|r| r.is_ok()),
    );

    tick_until(
        &[&w.a],
        &w.clock,
        "restart checkpoint clears Damaged notice after verified readback",
        || {
            w.a.snapshot().book.is_some_and(|book| {
                book.history_wait.is_none()
                    && book.history_restart.is_none()
                    && book.binding_nonce.as_deref() == Some(binding_nonce.as_str())
            })
        },
    );
    let saved: serde_json::Value =
        serde_json::from_str(&history_state(&w, &w.a).to_json()).unwrap();
    assert!(
        saved["historyRead"]["acknowledgedGaps"]
            .as_array()
            .is_some_and(|gaps| !gaps.is_empty()),
        "foreign damaged boundary must be recorded in acknowledgedGaps"
    );
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    w.project_a.close().unwrap();
}
