use super::*;

#[derive(Clone, Default)]
pub struct LogVersion {
    pub seq: usize,
    pub key: String,
    pub path: String,
    pub stamp_c: u64,
    pub stamp_d: String,
    pub base: Option<(u64, String)>,
    pub ident: Option<String>,
    pub markers: BTreeSet<Marker>,
    pub tomb: bool,
    pub dev: u8,
    pub op: usize,
    pub at: u64,
    pub blake3: Option<B3>,
    pub eol_forms: Option<[B3; 2]>,
}

#[derive(Clone)]
pub struct PutInfo {
    pub dev: usize,
    pub op: usize,
    pub at: u64,
    pub key: String,
    pub path: String,
    pub stamp_c: u64,
    pub stamp_d: String,
    pub base: Option<(u64, String)>,
    pub history_witness: Option<(u64, String)>,
    pub blake3: Option<B3>,
    pub ident: Option<String>,
    pub id_line: Option<String>,
    pub blob_ref: Option<String>,
    pub markers: BTreeSet<Marker>,
    pub stored: bool,
    pub lost: bool,
    pub sealed_len: usize,
    pub sealed_hash: B3,
    pub blob: bool,
    pub tomb: bool,
    pub unopenable: bool,
    pub sighted: BTreeSet<String>,
}

impl Default for PutInfo {
    fn default() -> Self {
        Self {
            dev: 0,
            op: 0,
            at: 0,
            key: String::new(),
            path: String::new(),
            stamp_c: 0,
            stamp_d: String::new(),
            base: None,
            history_witness: None,
            blake3: None,
            ident: None,
            id_line: None,
            blob_ref: None,
            markers: BTreeSet::new(),
            stored: false,
            lost: false,
            sealed_len: 0,
            sealed_hash: B3::of(b""),
            blob: false,
            tomb: false,
            unopenable: false,
            sighted: BTreeSet::new(),
        }
    }
}

#[derive(Clone, Default)]
pub struct EntryInfo {
    pub path: String,
    pub stamp_c: u64,
    pub stamp_d: String,
    pub live: Option<B3>,
    pub ident: Option<String>,
}

#[derive(Default)]
pub struct Summary {
    pub converged: bool,
    pub read_path_findings: Vec<Finding>,
    pub history_proof: Option<crate::sim::world::ProofEvidence>,
    pub clock: Option<crate::sim::world::ClockEvidence>,
    pub live: Vec<BTreeMap<String, Vec<u8>>>,
    pub remote: BTreeMap<String, (String, Vec<u8>)>,
    pub frozen_wait_copy_paths: Vec<BTreeMap<String, String>>,
    pub log: Vec<LogVersion>,
    pub puts: Vec<PutInfo>,
    pub batches: Vec<BatchSeen>,
    pub acts: Vec<WriterAct>,
    pub drops: Vec<ExemptDrop>,
    pub crashes: Vec<CrashSeen>,
    pub answers: Vec<AnswerSeen>,
    pub snapshots: Vec<Vec<BTreeSet<Marker>>>,
    pub ident_snaps: Vec<Vec<BTreeMap<String, String>>>,
    pub hash_snaps: Vec<Vec<BTreeMap<String, B3>>>,
    pub entries: Vec<BTreeMap<String, EntryInfo>>,
    pub pending: Vec<BTreeMap<String, Option<String>>>,
    pub parked: Vec<BTreeSet<(String, String)>>,
    pub applying: Vec<usize>,
    pub applying_keys: Vec<BTreeSet<String>>,
    pub pause: Vec<Option<String>>,
    pub stashes: Vec<usize>,
    pub scans: Vec<ScanSeen>,
    pub adoptions: Vec<AdoptionSeen>,
    pub requests: Vec<RequestSeen>,
    pub refusals: Vec<RefusalSeen>,
    pub faults: Vec<(usize, String, Option<String>)>,
    pub updates: Vec<(usize, usize)>,
    pub maxes: Vec<(usize, Option<u64>)>,
    pub copies: Vec<BTreeSet<Marker>>,
    pub kept: Vec<BTreeSet<Marker>>,
    pub checkpoints: Vec<BTreeSet<Marker>>,
    pub deferrals: Vec<DeferralSeen>,
    pub locked: Vec<BTreeSet<String>>,
    pub key_notices: Vec<Vec<(String, String)>>,
    pub collision_first: Vec<BTreeMap<String, u64>>,
    pub dirsplit_first: Vec<BTreeMap<String, u64>>,
    pub quiesce_at: Option<(usize, u64)>,
    pub now: u64,
    pub joined: Vec<bool>,
    pub first_sync: Vec<bool>,
    pub insensitive: Vec<bool>,
    pub hosted: bool,
    pub history_held: Vec<bool>,
    pub history_wait: Vec<Option<crate::engine::HistoryWait>>,
    pub history_floors: Vec<BTreeMap<String, (u64, String)>>,
    pub history_witnesses: BTreeMap<String, (u64, String)>,
    pub injected_head_fault: bool,
    pub held_f_puts: Vec<(usize, String)>,
    pub restores: Vec<crate::sim::world::RestoreSeen>,
}

impl Summary {
    #[must_use]
    #[allow(
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 289 lines"
    )]
    pub fn gather(world: &mut World, converged: bool) -> Self {
        let mut puts = Vec::new();
        let mut sealed_to_op: BTreeMap<(String, B3), (u8, usize, u64)> = BTreeMap::new();
        for seen in &world.puts {
            sealed_to_op.insert(
                (seen.key.as_str().to_owned(), seen.sealed_hash),
                (seen.dev as u8, seen.op, seen.at),
            );
            puts.push(put_info(seen));
        }
        for put in &mut puts {
            let Some(bid) = put.blob_ref.clone() else {
                continue;
            };
            let (markers, id_line) = world_blob_full(world, &put.path, &bid);
            put.markers = markers;
            put.id_line = id_line;
        }
        let mut log = Vec::new();
        let entries = world.write_log().to_vec();
        let landed: BTreeSet<(String, B3)> = entries
            .iter()
            .map(|entry| (entry.key.as_str().to_owned(), B3::of(&entry.bytes)))
            .collect();
        for put in &mut puts {
            if put.lost && landed.contains(&(put.key.clone(), put.sealed_hash)) {
                put.lost = false;
                put.stored = true;
            }
        }
        for (seq, entry) in entries.iter().enumerate() {
            let key = entry.key.as_str().to_owned();
            let (dev, op, at) = sealed_to_op
                .get(&(key.clone(), B3::of(&entry.bytes)))
                .copied()
                .unwrap_or((u8::MAX, usize::MAX, 0));
            let (op, at) = world.hosted_commit_time(seq).unwrap_or((op, at));
            match crate::vault::open(&world.keys, &entry.key, &entry.bytes) {
                Ok(crate::vault::Opened::File(file)) => {
                    let markers = if let Some(blob) = file.meta.blob.as_ref() {
                        world_blob_markers(world, &blob.id)
                    } else {
                        markers_of(&file.content)
                    };
                    let eol_forms = file.meta.blob.is_none().then(|| {
                        [
                            B3::of(&crate::plan::eol_to_lf(&file.content)),
                            B3::of(&crate::plan::eol_to_crlf(&file.content)),
                        ]
                    });
                    log.push(LogVersion {
                        seq,
                        key,
                        path: file.meta.path.clone(),
                        stamp_c: file.meta.stamp.counter,
                        stamp_d: file.meta.stamp.device.as_str().to_owned(),
                        base: file
                            .meta
                            .base
                            .as_ref()
                            .map(|stamp| (stamp.counter, stamp.device.as_str().to_owned())),
                        ident: file.meta.ident.as_ref().map(|id| id.as_str().to_owned()),
                        markers,
                        tomb: false,
                        dev,
                        op,
                        at,
                        blake3: Some(file.meta.blake3),
                        eol_forms,
                    });
                }
                Ok(crate::vault::Opened::Tomb(tomb)) => {
                    log.push(LogVersion {
                        seq,
                        key,
                        path: tomb.path.clone(),
                        stamp_c: tomb.stamp.counter,
                        stamp_d: tomb.stamp.device.as_str().to_owned(),
                        base: tomb
                            .base
                            .as_ref()
                            .map(|stamp| (stamp.counter, stamp.device.as_str().to_owned())),
                        ident: tomb.ident.as_ref().map(|id| id.as_str().to_owned()),
                        markers: BTreeSet::new(),
                        tomb: true,
                        dev,
                        op,
                        at,
                        blake3: None,
                        eol_forms: None,
                    });
                }
                Err(_) => {}
            }
        }
        let remote = world.remote_keyed_files();
        let mut live = Vec::new();
        let mut entries = Vec::new();
        let mut pending = Vec::new();
        let mut parked = Vec::new();
        let mut applying = Vec::new();
        let mut applying_keys = Vec::new();
        let mut pause = Vec::new();
        let mut stashes = Vec::new();
        let mut copies = Vec::new();
        let mut kept = Vec::new();
        let mut checkpoints = Vec::new();
        let mut locked = Vec::new();
        let mut key_notices = Vec::new();
        let mut joined = Vec::new();
        let mut first_sync = Vec::new();
        let mut insensitive = Vec::new();
        let mut history_held = Vec::new();
        let mut history_wait = Vec::new();
        let mut history_floors = Vec::new();
        for dev in 0..world.devices.len() {
            live.push(world.live_files(dev));
            let state = world.devices[dev].engine.state();
            entries.push(
                state
                    .entries
                    .iter()
                    .map(|(key, entry)| {
                        (
                            key.as_str().to_owned(),
                            EntryInfo {
                                path: entry.path.clone(),
                                stamp_c: entry.stamp.counter,
                                stamp_d: entry.stamp.device.as_str().to_owned(),
                                live: match entry.base {
                                    Base::Live { blake3, .. } => Some(blake3),
                                    Base::Tomb => None,
                                },
                                ident: entry.ident.as_ref().map(|id| id.as_str().to_owned()),
                            },
                        )
                    })
                    .collect(),
            );
            pending.push(
                state
                    .pending
                    .iter()
                    .map(|(key, row)| {
                        let hold = match &row.hold {
                            None => None,
                            Some(crate::state::PendingHold::NeedsUpdate { .. }) => {
                                Some("needsupdate".to_owned())
                            }
                            Some(crate::state::PendingHold::Unopenable) => {
                                Some("unopenable".to_owned())
                            }
                            Some(crate::state::PendingHold::Frozen) => Some("frozen".to_owned()),
                            Some(crate::state::PendingHold::Unparseable) => {
                                Some("unparseable".to_owned())
                            }
                        };
                        (key.as_str().to_owned(), hold)
                    })
                    .collect(),
            );
            parked.push(
                state
                    .parked
                    .keys()
                    .map(|(key, lane)| {
                        (
                            key.as_str().to_owned(),
                            match lane {
                                crate::model::Lane::Reads => "reads".to_owned(),
                                crate::model::Lane::Writes => "writes".to_owned(),
                            },
                        )
                    })
                    .collect(),
            );
            applying.push(state.applying.len());
            applying_keys.push(
                state
                    .applying
                    .keys()
                    .map(|key| key.as_str().to_owned())
                    .collect(),
            );
            pause.push(state.pause.as_ref().map(|pause| match pause {
                crate::state::Pause::BulkDelete { .. } => "bulkdelete".to_owned(),
                crate::state::Pause::FirstSync { .. } => "firstsync".to_owned(),
                crate::state::Pause::DifferentBook => "differentbook".to_owned(),
                crate::state::Pause::NoResend { .. } => "noresend".to_owned(),
            }));
            stashes.push(
                world.devices[dev]
                    .local
                    .list_prefix(".kalem/kept/stash/")
                    .len(),
            );
            copies.push(world.copy_markers(dev));
            kept.push(world.kept_markers(dev));
            checkpoints.push(world.checkpoint_markers(dev));
            locked.push(world.devices[dev].local.locked_paths());
            let status = world.devices[dev].engine.status(world.gov_for(dev));
            key_notices.push(
                status
                    .key_notices
                    .into_iter()
                    .filter_map(|notice| {
                        notice.key.map(|key| (key.as_str().to_owned(), notice.text))
                    })
                    .collect(),
            );
            history_held.push(world.devices[dev].engine.history_authority_held());
            history_wait.push(status.history_wait);
            history_floors.push(
                world.devices[dev]
                    .engine
                    .state()
                    .history
                    .floors
                    .iter()
                    .map(|(id, stamp)| {
                        (
                            format!("f/{}", crate::crypto::ids::encode_id(id)),
                            (stamp.counter, stamp.device.as_str().to_owned()),
                        )
                    })
                    .collect(),
            );
            joined.push(world.devices[dev].joined);
            first_sync.push(world.devices[dev].first_sync);
            insensitive.push(world.devices[dev].local.is_case_insensitive());
        }
        let history_witnesses = world.remote_history_witnesses();
        world.history_proof_holds();
        let history_proof = world.history_proof_evidence().cloned();
        let clock = world.clock_evidence().cloned();
        let frozen_wait_copy_paths = frozen_wait_copy_paths(world, &live, &remote);
        Self {
            history_proof,
            clock,
            read_path_findings: world
                .read_path_findings()
                .iter()
                .chain(world.hosted_gov_findings())
                .cloned()
                .collect(),
            converged,
            live,
            remote,
            frozen_wait_copy_paths,
            log,
            puts,
            batches: world.batches.clone(),
            acts: world.acts.clone(),
            drops: world.drops.clone(),
            crashes: world.crashes.clone(),
            answers: world.answers.clone(),
            snapshots: world.snapshots.clone(),
            ident_snaps: world.ident_snaps.clone(),
            hash_snaps: world.hash_snaps.clone(),
            entries,
            pending,
            parked,
            applying,
            applying_keys,
            pause,
            stashes,
            scans: world.scans.clone(),
            adoptions: world.adoptions.clone(),
            requests: world.requests.clone(),
            refusals: world.refusals.clone(),
            faults: world.fault_log.clone(),
            updates: world.updates.clone(),
            maxes: world.maxes.clone(),
            copies,
            kept,
            checkpoints,
            deferrals: world.deferrals.clone(),
            locked,
            key_notices,
            collision_first: world.collision_first.clone(),
            dirsplit_first: world.dirsplit_first.clone(),
            quiesce_at: world.quiesce_at,
            now: world.now,
            joined,
            first_sync,
            insensitive,
            hosted: world.hosted,
            history_held,
            history_wait,
            history_floors,
            history_witnesses,
            injected_head_fault: world.injected_head_fault(),
            held_f_puts: world.held_f_puts.clone(),
            restores: world.restores.clone(),
        }
    }
}

pub(in crate::sim) fn removed_before(summary: &Summary, row: usize, at: usize) -> bool {
    summary
        .restores
        .iter()
        .any(|restore| restore.from <= row && row < restore.to && restore.to <= at)
}

pub(in crate::sim) fn standing_predecessor<'a>(
    summary: &Summary,
    chain: &[&'a LogVersion],
    at: usize,
) -> Option<&'a LogVersion> {
    chain[..at]
        .iter()
        .rev()
        .find(|prev| !removed_before(summary, prev.seq, chain[at].seq))
        .copied()
}

fn put_info(seen: &PutSeen) -> PutInfo {
    let mut info = PutInfo {
        dev: seen.dev,
        op: seen.op,
        at: seen.at,
        key: seen.key.as_str().to_owned(),
        markers: seen.markers.clone(),
        stored: seen.stored,
        lost: seen.lost,
        sealed_len: seen.sealed_len,
        sealed_hash: seen.sealed_hash,
        sighted: seen.sighted.clone(),
        history_witness: seen.history_witness.clone(),
        ..PutInfo::default()
    };
    match &seen.opened {
        PutOpened::File {
            path,
            stamp,
            base,
            blake3,
            ident,
            id_line,
            blob,
        } => {
            info.path = path.clone();
            info.stamp_c = stamp.counter;
            info.stamp_d = stamp.device.as_str().to_owned();
            info.base = base
                .as_ref()
                .map(|stamp| (stamp.counter, stamp.device.as_str().to_owned()));
            info.blake3 = Some(*blake3);
            info.ident = ident.as_ref().map(|id| id.as_str().to_owned());
            info.id_line = id_line.clone();
            info.blob_ref = blob.clone();
        }
        PutOpened::Tomb {
            path,
            stamp,
            base,
            ident,
        } => {
            info.path = path.clone();
            info.stamp_c = stamp.counter;
            info.stamp_d = stamp.device.as_str().to_owned();
            info.base = base
                .as_ref()
                .map(|stamp| (stamp.counter, stamp.device.as_str().to_owned()));
            info.ident = ident.as_ref().map(|id| id.as_str().to_owned());
            info.tomb = true;
        }
        PutOpened::Blob { .. } => {
            info.blob = true;
        }
        PutOpened::Unopenable => {
            info.unopenable = true;
        }
    }
    info
}

fn world_blob_markers(world: &mut World, bid: &str) -> BTreeSet<Marker> {
    world_blob_full(world, "", bid).0
}

fn world_blob_full(world: &mut World, path: &str, bid: &str) -> (BTreeSet<Marker>, Option<String>) {
    use crate::remote::{RemoteExec, RemoteOp};
    let key_text = format!("b/{bid}");
    let Some(key) = crate::model::Key::parse(&key_text) else {
        return (BTreeSet::new(), None);
    };
    let get = world.remote.exec(&RemoteOp::Get { key: key.clone() });
    let Ok(crate::remote::Reply::Object { body, .. }) = get else {
        return (BTreeSet::new(), None);
    };
    match crate::vault::open_blob(&world.keys, &key, body.bytes()) {
        Ok(opened) => (
            markers_of(&opened.content),
            sim_id_line(path, &opened.content).map(|id| id.as_str().to_owned()),
        ),
        Err(_) => (BTreeSet::new(), None),
    }
}
