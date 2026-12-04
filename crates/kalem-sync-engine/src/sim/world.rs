mod evidence;
pub use evidence::{
    AdoptionSeen, AnswerSeen, AskKind, BatchSeen, CrashSeen, DeferralSeen, DropCause, ExemptDrop,
    OpCounts, PutOpened, PutSeen, RefusalSeen, RequestSeen, RestoreSeen, ScanSeen, WriterAct,
};

mod quiesce;

mod observations;

mod effects;

mod edits;

mod devices;

mod drive;

mod ops;
pub use ops::Op;

mod damaged_head;
pub use damaged_head::DamagedHeadCounts;
mod clock;
pub use clock::{
    CLOCK_EPOCH_MS, ClockCounts, ClockEvidence, DateWrong, Overheld, PauseServed, SendSeen,
};
mod history_proof;
pub use history_proof::{
    AnchorSeen, AppendSeen, BlobRequest, ListingSeen, ProofCounts, ProofEvidence, StagedOrigin,
    Stated, TrueBytes, Truth, image_round_trips,
};
mod floor_grid;
pub use floor_grid::{FloorCounts, FloorGate};
mod history_coverage;
mod hosted_gov;
pub use hosted_gov::DownloadBurn;
mod read_path;
pub use read_path::{GetFaultKind, PageFaultKind};

use std::collections::{BTreeMap, BTreeSet};

use zeroize::Zeroizing;

use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
use crate::crypto::secret::ProjectKey;
use crate::crypto::unicode::fold_path;
use crate::engine::{AskId, Binding, Choice, Engine, Event, Io, Step};
use crate::gov::Governor;
use crate::local::{Hint, Local, LocalOp, LocalReply, Scope};
use crate::model::{B3, Ident, IdentOf, Key, Lane, Millis, Origin, Stamp, WallMillis};
use crate::plan::{Ask, Config, FirstSyncAnswer};
use crate::remote::mem::{MemRemote, WriteEntry};
use crate::remote::{Change, Fault, Prefix, RemoteExec, RemoteOp, Reply};
use crate::sim::local::{MemLocal, MemLocalConfig, sim_id_line, sim_scope};
use crate::sim::oracle::read_path::BudgetEvent;
use crate::sim::{PingGate, SplitMix64};
use crate::state::{Base, Pause, SyncState};
use crate::vault::VaultKeys;

pub const DEVICE_COUNT: usize = 3;

pub const FILE_POOL: u8 = 8;

pub const BLOB_THRESHOLD: u64 = 4096;

pub const APP_START: &str = "1.0.0";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(Debug))]
pub struct Marker {
    pub dev: u8,
    pub n: u32,
}

#[must_use]
pub fn id_value_swap(path: &str, before: &[u8], after: &[u8]) -> Option<(String, String)> {
    let old = sim_id_line(path, before)?;
    let new = sim_id_line(path, after)?;
    if old == new {
        return None;
    }
    let (from, to) = (old.as_str().as_bytes(), new.as_str().as_bytes());
    if before.len() < from.len() || after.len() + from.len() != before.len() + to.len() {
        return None;
    }
    (0..=before.len() - from.len())
        .any(|at| {
            before[at..].starts_with(from)
                && after[..at] == before[..at]
                && after[at..].starts_with(to)
                && after[at + to.len()..] == before[at + from.len()..]
        })
        .then(|| (old.as_str().to_owned(), new.as_str().to_owned()))
}

#[must_use]
pub fn markers_of(bytes: &[u8]) -> BTreeSet<Marker> {
    let mut out = BTreeSet::new();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == b'm' && bytes[i + 1] == b':' && bytes[i + 2].is_ascii_digit() {
            let mut j = i + 2;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'.' {
                let mut k = j + 1;
                while k < bytes.len() && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > j + 1
                    && let (Ok(dev), Ok(n)) = (
                        std::str::from_utf8(&bytes[i + 2..j])
                            .unwrap_or("")
                            .parse::<u8>(),
                        std::str::from_utf8(&bytes[j + 1..k])
                            .unwrap_or("")
                            .parse::<u32>(),
                    )
                {
                    out.insert(Marker { dev, n });
                }
                i = k;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn pool_path(file: u8) -> String {
    if file < FILE_POOL {
        return match file {
            0..=5 => format!("manuscript/ch1/scene{file}.md"),
            6 => "research/note6.md".to_owned(),
            _ => "research/note7.markdown".to_owned(),
        };
    }
    format!("manuscript/ch1/sim{file:03}.md")
}

fn ext_new_file(file: u8, kind: u8, n: u32, eol: &str) -> (String, Vec<u8>) {
    match kind % 6 {
        0 => (
            format!("manuscript/ch1/ext{file}-{n}.md"),
            scene_bytes(None, &[], eol),
        ),
        1 => (
            format!("manuscript/ch1/broken{file}-{n}.md"),
            b"~~~\nno fence here\n~~~\n".to_vec(),
        ),
        2 => (
            format!("manuscript/ch1/fresh{file}-{n}.md"),
            b"~~~\nid: simfresh01\n~~~\n".to_vec(),
        ),
        3 => (
            format!("research/raw{file}-{n}.md"),
            vec![0xff, 0xfe, 0xfd, b'\n'],
        ),
        4 => (
            format!("templates/tmpl{file}-{n}.md"),
            scene_bytes(None, &[], eol),
        ),
        _ => (
            format!("research/edge{file}-{n}.txt"),
            scene_bytes(None, &[], eol),
        ),
    }
}

fn alt_path(to: u8) -> String {
    if to < 6 {
        return match to {
            0..=3 => format!("manuscript/ch2/moved{to}.md"),
            4 => "research/rmoved4.markdown".to_owned(),
            _ => "codex/characters/cmoved5.md".to_owned(),
        };
    }
    format!("manuscript/ch2/sim{to:03}.md")
}

fn pool_ident(file: u8) -> String {
    if file < FILE_POOL {
        format!("simid{file:02}")
    } else {
        format!("simid{file:03}")
    }
}

fn scene_bytes(ident: Option<&str>, lines: &[String], eol: &str) -> Vec<u8> {
    let mut text = String::new();
    match ident {
        Some(id) => {
            text.push_str("---");
            text.push_str(eol);
            text.push_str(&format!("id: {id}"));
            text.push_str(eol);
            text.push_str("---");
            text.push_str(eol);
        }
        None => {
            text.push_str("---");
            text.push_str(eol);
            text.push_str("---");
            text.push_str(eol);
        }
    }
    for line in lines {
        text.push_str(line);
        text.push_str(eol);
    }
    text.into_bytes()
}

fn device_eol(dev: usize, counter: u32) -> &'static str {
    match dev % DEVICE_COUNT {
        0 => "\r\n",
        1 => "\n",
        _ => {
            if counter.is_multiple_of(2) {
                "\n"
            } else {
                "\r\n"
            }
        }
    }
}

fn device_id(rng: &mut SplitMix64) -> crate::model::DeviceId {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut text = String::with_capacity(8);
    for _ in 0..8 {
        text.push(ALPHABET[rng.below(ALPHABET.len() as u64) as usize] as char);
    }
    crate::model::DeviceId::parse(&text).expect("a sim device id parses")
}

pub struct Device {
    pub local: MemLocal,
    pub engine: Engine,
    pub joined: bool,
    pub first_sync: bool,
    pub app: String,
    pub updates: u32,
    pub object_max: Option<u64>,
    pub saved: (Vec<u8>, u64),
    pub counts: OpCounts,
    pub edits: u32,
    pub id_edits: u32,
    pub exts: u32,
}

pub static DRIVE_BOUND_HITS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

pub struct World {
    pub seed: u64,
    pub hosted: bool,
    pub remote: MemRemote,
    pub gov: Governor,
    hosted_gov: Option<hosted_gov::HostedGov>,
    damaged_head: Option<damaged_head::DamagedHead>,
    history_proof: Option<history_proof::HistoryProof>,
    clock: Option<clock::ClockFaults>,
    history_coverage: history_coverage::HistoryCoverage,
    floor_counts: FloorCounts,
    floor_witnesses: BTreeMap<[u8; 16], Stamp>,
    floor_on_put_reply: Option<(usize, Key, Stamp)>,
    pub restores: Vec<RestoreSeen>,
    pub held_f_puts: Vec<(usize, String)>,
    recheck_gates_retired: (u64, u64, u64),
    pub devices: Vec<Device>,
    pub now: u64,
    pub rng: SplitMix64,
    pub pings: PingGate,
    pub drop_ping: bool,
    pub pinged_len: usize,
    #[cfg(test)]
    pub cover_log: Vec<(usize, usize, crate::model::Key)>,
    pub keys: VaultKeys,
    pk: Zeroizing<[u8; 32]>,
    pub op: usize,
    pub puts: Vec<PutSeen>,
    pub batches: Vec<BatchSeen>,
    pub scans: Vec<ScanSeen>,
    pub adoptions: Vec<AdoptionSeen>,
    pub acts: Vec<WriterAct>,
    pub drops: Vec<ExemptDrop>,
    pub crashes: Vec<CrashSeen>,
    pub answers: Vec<AnswerSeen>,
    pub snapshots: Vec<Vec<BTreeSet<Marker>>>,
    pub ident_snaps: Vec<Vec<BTreeMap<String, String>>>,
    pub requests: Vec<RequestSeen>,
    pub refusals: Vec<RefusalSeen>,
    pub fault_log: Vec<(usize, String, Option<String>)>,
    pub updates: Vec<(usize, usize)>,
    pub maxes: Vec<(usize, Option<u64>)>,
    pub quiesce_at: Option<(usize, u64)>,
    pub quiesce_op: Option<usize>,
    pub hash_snaps: Vec<Vec<BTreeMap<String, B3>>>,
    pub stats_dirty: bool,
    pub trace: Vec<String>,
    pub no_history: Option<usize>,
    pub refused_keys: BTreeSet<Key>,
    pub refused_list: bool,
    pub refused_changes: bool,
    pub sighted: Vec<BTreeSet<String>>,
    pub deferrals: Vec<DeferralSeen>,
    unknown_first: Vec<BTreeMap<String, usize>>,
    last_unknown: Vec<BTreeSet<String>>,
    vanish_first: Vec<BTreeMap<String, usize>>,
    pub collision_first: Vec<BTreeMap<String, u64>>,
    pub dirsplit_first: Vec<BTreeMap<String, u64>>,
    read_path: Option<read_path::ReadPath>,
}

impl World {
    #[must_use]
    pub fn new(seed: u64, hosted: bool) -> Self {
        Self::new_with_epoch(seed, hosted, true)
    }

    #[must_use]
    pub fn new_history_proof(seed: u64, history: bool) -> Self {
        let mut world = Self::new_with(seed, true, true, true);
        if history {
            world.enable_history_proof();
        }
        world
    }

    pub(super) fn new_with_epoch(seed: u64, hosted: bool, epoch: bool) -> Self {
        Self::new_with(seed, hosted, epoch, false)
    }

    fn new_with(seed: u64, hosted: bool, epoch: bool, canonical_vault: bool) -> Self {
        let mut rng = SplitMix64::new(seed ^ 0x51ab_3f2d_9c77_e1d5);
        let mut pk_bytes = [0u8; 32];
        for chunk in pk_bytes.chunks_mut(8) {
            chunk.copy_from_slice(&rng.next_u64().to_le_bytes());
        }
        let pk = Zeroizing::new(pk_bytes);
        let mut rpid = String::with_capacity(26);
        const B32: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
        for at in 0..26 {
            let mut index = rng.below(B32.len() as u64) as usize;
            if canonical_vault && at == 25 {
                index &= !3;
            }
            rpid.push(B32[index] as char);
        }
        let project = ProjectKey::from_bytes(pk.clone());
        let keys = VaultKeys {
            rpid: rpid.clone(),
            content: content_key(&project),
            name: name_key(&project),
            blob: blob_key(&project),
            ident: ident_key(&project),
        };
        let remote = match (hosted, epoch) {
            (true, true) => MemRemote::hosted_with_epoch(),
            (true, false) => MemRemote::hosted(),
            (false, _) => MemRemote::list_only(rng.next_u64()),
        };
        let no_history = if rng.below(8) == 0 {
            Some(rng.below(DEVICE_COUNT as u64) as usize)
        } else {
            None
        };
        let mut world = Self {
            seed,
            hosted,
            remote,
            gov: Governor::new(),
            hosted_gov: None,
            damaged_head: None,
            history_proof: None,
            clock: None,
            history_coverage: Default::default(),
            floor_counts: FloorCounts::default(),
            floor_witnesses: BTreeMap::new(),
            floor_on_put_reply: None,
            restores: Vec::new(),
            held_f_puts: Vec::new(),
            recheck_gates_retired: (0, 0, 0),
            devices: Vec::new(),
            now: 0,
            rng: SplitMix64::new(seed ^ 0x9e37_79b9_7f4a_7c15),
            pings: PingGate::new(),
            drop_ping: false,
            pinged_len: 0,
            #[cfg(test)]
            cover_log: Vec::new(),
            keys,
            pk,
            op: 0,
            puts: Vec::new(),
            batches: Vec::new(),
            scans: Vec::new(),
            adoptions: Vec::new(),
            acts: Vec::new(),
            drops: Vec::new(),
            crashes: Vec::new(),
            answers: Vec::new(),
            snapshots: Vec::new(),
            ident_snaps: Vec::new(),
            requests: Vec::new(),
            refusals: Vec::new(),
            fault_log: Vec::new(),
            updates: Vec::new(),
            maxes: Vec::new(),
            quiesce_at: None,
            quiesce_op: None,
            hash_snaps: Vec::new(),
            stats_dirty: false,
            trace: Vec::new(),
            no_history,
            refused_keys: BTreeSet::new(),
            refused_list: false,
            refused_changes: false,
            sighted: vec![BTreeSet::new(), BTreeSet::new(), BTreeSet::new()],
            deferrals: Vec::new(),
            unknown_first: vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()],
            last_unknown: vec![BTreeSet::new(), BTreeSet::new(), BTreeSet::new()],
            vanish_first: vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()],
            collision_first: vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()],
            dirsplit_first: vec![BTreeMap::new(), BTreeMap::new(), BTreeMap::new()],
            read_path: None,
        };
        for dev in 0..DEVICE_COUNT {
            world.add_device(dev, dev < 2, false);
        }
        world.snapshot();
        world
    }

    fn vault_keys(&self) -> VaultKeys {
        let project = ProjectKey::from_bytes(self.pk.clone());
        VaultKeys {
            rpid: self.keys.rpid.clone(),
            content: content_key(&project),
            name: name_key(&project),
            blob: blob_key(&project),
            ident: ident_key(&project),
        }
    }

    fn add_device(&mut self, dev: usize, joined: bool, first_sync: bool) {
        let mut rng = SplitMix64::new(self.seed ^ (0x1000 + dev as u64));
        let id = device_id(&mut rng);
        let history = self.no_history != Some(dev);
        let local = MemLocal::new(MemLocalConfig {
            seed: self.seed ^ (0x2000 + dev as u64),
            case_insensitive: dev == 0,
            history,
            project_id: Some("p1".to_owned()),
        });
        let state = SyncState {
            history: Default::default(),
            provisional: false,
            device: id,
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
        };
        let caps = self.remote.caps();
        let bind = Binding {
            remote_project_id: Some("p1".to_owned()),
            first_sync,
        };
        let config = Config::new(
            1,
            APP_START.to_owned(),
            sim_scope,
            sim_id_line,
            BLOB_THRESHOLD,
            None,
        );
        let engine = Engine::new(state, 0, self.vault_keys(), bind, caps, config)
            .expect("the sim caps honour conditions");
        self.devices.push(Device {
            local,
            engine,
            joined,
            first_sync,
            app: APP_START.to_owned(),
            updates: 0,
            object_max: None,
            saved: (Vec::new(), 0),
            counts: OpCounts::default(),
            edits: 0,
            id_edits: 0,
            exts: 0,
        });
    }

    #[must_use]
    pub fn at(&self) -> Millis {
        Millis::from_u64(self.now)
    }

    fn record_deferrals(&mut self, dev: usize, files: &BTreeSet<String>, complete: bool) {
        let seq = self.scans.iter().filter(|scan| scan.dev == dev).count();
        let prev = self
            .scans
            .iter()
            .rev()
            .find(|scan| scan.dev == dev)
            .map(|scan| scan.files.clone())
            .unwrap_or_default();
        let (entry_paths, strays) = {
            let state = self.devices[dev].engine.state();
            (
                state
                    .entries
                    .values()
                    .map(|entry| entry.path.clone())
                    .collect::<BTreeSet<String>>(),
                state.strays.clone(),
            )
        };
        let locked = self.devices[dev].local.locked_paths();
        let mut unknown_now = BTreeSet::new();
        for path in files {
            if entry_paths.contains(path) {
                continue;
            }
            let unknown = locked.contains(path)
                || self.devices[dev]
                    .local
                    .get(path)
                    .is_some_and(|bytes| crate::sim::oracle::unknown_ident(path, bytes));
            if unknown {
                unknown_now.insert(path.clone());
            }
        }
        let fresh_unknown: Vec<String> = unknown_now
            .difference(&self.last_unknown[dev])
            .filter(|path| {
                let listed = self.devices[dev]
                    .local
                    .get(path)
                    .is_some_and(|bytes| strays.get(*path) == Some(&(bytes.len() as u64)));
                !listed
            })
            .cloned()
            .collect();
        for path in &fresh_unknown {
            self.unknown_first[dev].insert(path.clone(), seq);
        }
        self.last_unknown[dev] = unknown_now;
        if !complete {
            return;
        }
        let fresh_vanish: Vec<String> = prev.difference(files).cloned().collect();
        for path in &fresh_vanish {
            self.vanish_first[dev].insert(path.clone(), seq);
        }
        let mut pairs = Vec::new();
        for path in &fresh_vanish {
            for (unknown, seen) in &self.unknown_first[dev] {
                if seq.saturating_sub(*seen) <= 1 {
                    pairs.push((path.clone(), unknown.clone()));
                }
            }
        }
        for unknown in &fresh_unknown {
            for (vanish, seen) in &self.vanish_first[dev] {
                if seq.saturating_sub(*seen) <= 1 {
                    pairs.push((vanish.clone(), unknown.clone()));
                }
            }
        }
        for (vanish, unknown) in pairs {
            let seen = DeferralSeen {
                op: self.op,
                dev,
                vanish,
                unknown,
            };
            if !self.deferrals.contains(&seen) {
                self.deferrals.push(seen);
            }
        }
    }

    #[must_use]
    pub fn write_log(&self) -> &[WriteEntry] {
        self.remote.write_log()
    }
}

fn fresh_state_for(device: &crate::model::DeviceId) -> SyncState {
    SyncState {
        device: device.clone(),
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
