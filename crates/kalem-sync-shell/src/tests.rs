use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use kalem_sync_engine::crypto::derive::{blob_key, content_key, derive, ident_key, name_key};
use kalem_sync_engine::crypto::secret::{ProjectKey, random_array};
use kalem_sync_engine::crypto::unicode::fold_path;
use kalem_sync_engine::engine::{AskId, Binding, Choice, Event, PersistFailed, Step};
use kalem_sync_engine::gov::SharedGovernor;
use kalem_sync_engine::local::{Hint, Outcome};
use kalem_sync_engine::model::{B3, DeviceId, IdentOf, Lane, Millis, Origin};
use kalem_sync_engine::paths::never_sync;
use kalem_sync_engine::plan::{Ask, Config, opaque_set, strip_adopted_id};
use kalem_sync_engine::remote::{Caps, Fault, Prefix, RemoteExec, RemoteOp, Reply};
use kalem_sync_engine::sim::oracle::{EntryInfo, LogVersion, PutInfo};
use kalem_sync_engine::sim::world::AdoptionSeen;
use kalem_sync_engine::sim::{
    AnswerSeen, AskKind, BatchSeen, CrashSeen, DeferralSeen, DropCause, ExemptDrop, Marker,
    RequestSeen, ScanSeen, SplitMix64, Summary, WriterAct, check, markers_of, redact,
};
use kalem_sync_engine::state::{Base, PendingHold, SyncState};
use kalem_sync_engine::vault::{Opened, VaultKeys, open};

use kalem_core::fs::{Entry, ProjectFs, StdFs, WatchFn, WatchGuard};
use kalem_core::model::{BinderNode, BinderTree, ConflictSource, NodeKind, WriteResult};
use kalem_core::project::Project;
use kalem_core::project::format::{FOLDER_FILE, FolderFile, from_yaml};
use kalem_core::project::frontmatter;
use kalem_core::project::history::HistoryConfig;
use kalem_core::project::syncapply::{id_line, ident_of, in_scope};
use kalem_core::watch::{CoreEvent, EventSink};

use super::dir::{Dialect, DirRemote};
use super::local::{BatchRecord, LocalLogHandle, fresh_log};
use super::{Driver, id_line_ident};
mod effects;
mod pinned;
mod remote;
mod rig;
mod tops;
use self::remote::{LogRemote, NoFsyncFs, PutRecord, RemoteLog};
use self::rig::Rig;
use self::tops::{Top, format_tops, gen_tops, shrink_tops};
use super::dir;

const TEST_RPID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";

fn fixed_clock() -> kalem_core::stats::Clock {
    let at = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00+00:00").unwrap();
    Arc::new(move || at)
}
const DEVICE_IDS: [&str; 3] = ["devaaaaa", "devaaaab", "devaaaac"];
const SEEDS: u64 = 16;
const OPS_PER_SEED: usize = 80;
const POOL: u8 = 8;
const EXT_POOL: u8 = 4;

fn test_keys() -> VaultKeys {
    let bytes = derive("kalem 7b driver test", b"7b vault");
    let mut buf = random_array().expect("an rng for the test keys");
    *buf = bytes;
    let pk = ProjectKey::from_bytes(buf);
    VaultKeys {
        rpid: TEST_RPID.to_owned(),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    }
}

fn fresh_state(device: &str) -> SyncState {
    SyncState {
        device: DeviceId::parse(device).expect("a test device"),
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

fn test_config() -> Config {
    Config::new(
        1,
        String::from("7c-test"),
        in_scope,
        id_line_ident,
        1_000_000,
        None,
    )
}

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let rel = entry.path().strip_prefix(src).unwrap().to_owned();
            let target = dst.join(&rel);
            if entry.file_type().unwrap().is_dir() {
                std::fs::create_dir_all(&target).unwrap();
                stack.push(entry.path());
            } else {
                std::fs::copy(entry.path(), &target).unwrap();
            }
        }
    }
}

fn find_node<'a>(node: &'a BinderNode, id: &str) -> Option<&'a BinderNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find_node(child, id))
}

fn binder_find<'a>(tree: &'a BinderTree, id: &str) -> Option<&'a BinderNode> {
    find_node(&tree.manuscript, id)
        .or_else(|| tree.trash.iter().find_map(|node| find_node(node, id)))
}

fn folder_at<'a>(tree: &'a BinderTree, path: &str) -> Option<&'a BinderNode> {
    fn find<'a>(node: &'a BinderNode, path: &str) -> Option<&'a BinderNode> {
        if node.path == path && node.kind == NodeKind::Folder {
            return Some(node);
        }
        node.children.iter().find_map(|child| find(child, path))
    }
    find(&tree.manuscript, path)
}

type RemoteLogHandle = Rc<RefCell<RemoteLog>>;

type FlatTree = BTreeMap<String, (String, NodeKind, String, Option<String>)>;

const FORCED: [(usize, Top); 26] = [
    (8, Top::JoinB),
    (24, Top::JoinC),
    (
        4,
        Top::Move {
            dev: 0,
            file: 0,
            to: 1,
        },
    ),
    (
        74,
        Top::MoveFolder {
            dev: 0,
            folder: 0,
            to: 1,
        },
    ),
    (10, Top::RenameFile { dev: 1, file: 1 }),
    (12, Top::Trash { dev: 0, file: 2 }),
    (14, Top::Restore { dev: 0, file: 2 }),
    (16, Top::DeleteGood { dev: 1, file: 3 }),
    (20, Top::ExtIdless { dev: 0, file: 0 }),
    (26, Top::ExtStrip { dev: 2, file: 0 }),
    (30, Top::ExtCopyScene { dev: 1, file: 1 }),
    (34, Top::ExtEditId { dev: 0, file: 4 }),
    (38, Top::ExtTemplates { dev: 2, file: 1 }),
    (42, Top::ExtMdToTxt { dev: 1, file: 2 }),
    (46, Top::ExtBreak { dev: 0, file: 5 }),
    (50, Top::ExtNonUtf8 { dev: 2, file: 3 }),
    (52, Top::ExtNewDir { dev: 2, file: 2 }),
    (54, Top::ExtLock { dev: 1 }),
    (56, Top::Reopen { dev: 0 }),
    (58, Top::ExtRevisions { dev: 0 }),
    (60, Top::DeleteGood { dev: 2, file: 5 }),
    (62, Top::ClosedCopy { dev: 2, file: 6 }),
    (66, Top::Reopen { dev: 1 }),
    (68, Top::ExtUnlock { dev: 1 }),
    (70, Top::HookDead { dev: 0 }),
    (
        72,
        Top::Write {
            dev: 2,
            file: 7,
            stale: true,
        },
    ),
];

type Saved = Rc<RefCell<Vec<(Vec<u8>, u64)>>>;

type PersistFn = dyn FnMut(&[u8], u64) -> Result<(), PersistFailed>;

type TDriver = Driver<Box<PersistFn>>;

fn run_tops(seed: u64, tops: &[Top]) -> (bool, Vec<kalem_sync_engine::sim::Finding>, Rig) {
    let mut rig = Rig::new(seed);
    rig.snapshot();
    for (index, top) in tops.iter().enumerate() {
        rig.precreate_forced(index, *top);
        rig.apply_one(*top, index);
    }
    let converged = rig.quiesce();
    rig.check_quiescent();
    let summary = rig.gather(converged);
    let findings = check(&summary, &rig.keys);
    (converged, findings, rig)
}

fn run_seed(seed: u64) {
    let started = std::time::Instant::now();
    let tops = gen_tops(seed);
    let (converged, findings, rig) = run_tops(seed, &tops);
    rig.check_floor();
    let dialect = if seed.is_multiple_of(2) {
        "hosted"
    } else {
        "list-only"
    };
    if converged && findings.is_empty() {
        let puts = rig.remote_log.borrow().puts.len();
        println!(
            "tier2 seed {seed} {dialect} {} ops converged in {:?} ({puts} PUTs; opaque-examined {}, adoptions {})",
            tops.len(),
            started.elapsed(),
            rig.opaque_examined,
            rig.adoptions.len(),
        );
        return;
    }
    let (shrunk, ops_label) = if std::env::var("KALEM_TIER2_SHRINK").is_ok() {
        (
            shrink_tops(&tops, |probe| {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run_tops(seed, probe)
                }));
                match outcome {
                    Err(_) => true,
                    Ok((converged, findings, _)) => !converged || !findings.is_empty(),
                }
            }),
            "shrunk ops",
        )
    } else {
        (
            tops.clone(),
            "full ops (KALEM_TIER2_SHRINK unset: no shrink)",
        )
    };
    let mut report = format!(
        "tier2 seed {seed} {dialect} FAILED: converged={converged}, findings={}\n",
        findings.len()
    );
    for finding in &findings {
        report.push_str(&format!("  {}: {}\n", finding.check, finding.detail));
    }
    report.push_str(&format!("{ops_label}:\n{}\n", format_tops(&shrunk)));
    report.push_str("trace:\n");
    for line in &rig.trace {
        report.push_str(&format!("  {line}\n"));
    }
    report.push_str(&format!(
        "rerun: cargo test -p kalem --features sync --lib sync::tests::tier2_seed_{seed} -- --exact --nocapture\n"
    ));
    panic!("{report}");
}

macro_rules! tier2_seed {
    ($name:ident, $seed:expr) => {
        #[test]
        fn $name() {
            assert!($seed < SEEDS, "tier 2 runs {SEEDS} seeds");
            run_seed($seed);
        }
    };
}

tier2_seed!(tier2_seed_0, 0);
tier2_seed!(tier2_seed_1, 1);
tier2_seed!(tier2_seed_2, 2);
tier2_seed!(tier2_seed_3, 3);
tier2_seed!(tier2_seed_4, 4);
tier2_seed!(tier2_seed_5, 5);
tier2_seed!(tier2_seed_6, 6);
tier2_seed!(tier2_seed_7, 7);
tier2_seed!(tier2_seed_8, 8);
tier2_seed!(tier2_seed_9, 9);
tier2_seed!(tier2_seed_10, 10);
tier2_seed!(tier2_seed_11, 11);
tier2_seed!(tier2_seed_12, 12);
tier2_seed!(tier2_seed_13, 13);
tier2_seed!(tier2_seed_14, 14);
tier2_seed!(tier2_seed_15, 15);

fn outcome_str(outcome: &Outcome) -> String {
    let hash = |h: &Option<B3>| h.as_ref().map_or("-".to_owned(), B3::to_b64url);
    match outcome {
        Outcome::Done(h) => format!("done:{}", hash(h)),
        Outcome::Stale(h) => format!("stale:{}", hash(h)),
        Outcome::Failed(f) => format!("failed:{f:?}"),
    }
}

fn seed_digest(seed: u64) -> String {
    let tops = gen_tops(seed);
    let (converged, findings, rig) = run_tops(seed, &tops);
    let mut d = String::new();
    d.push_str(&format_tops(&tops));
    d.push('\n');
    let log = rig.remote_log.borrow();
    for put in &log.puts {
        d.push_str(&format!(
            "put {} t{} d{} {} {}\n",
            put.op, put.at, put.dev, put.key, put.stored
        ));
    }

    let mut reads: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    for req in &log.reqs {
        if req.lane == Lane::Reads {
            let slot = reads.entry(req.op).or_default();
            if req.key.is_some() {
                slot.0 += 1;
            } else {
                slot.1 += 1;
            }
        }
    }
    for (op, (gets, lists)) in &reads {
        d.push_str(&format!("reads {op} get={gets} list={lists}\n"));
    }
    drop(log);
    for (dev, device) in rig.devs.iter().enumerate() {
        let local = device.log.borrow();
        for batch in &local.batches {
            let outcomes: Vec<String> = batch.outcomes.iter().map(outcome_str).collect();
            d.push_str(&format!(
                "batch d{dev} op{} t{} {}\n",
                batch.op,
                batch.at,
                outcomes.join(",")
            ));
        }
    }
    for (dev, device) in rig.devs.iter().enumerate() {
        match &device.driver {
            None => d.push_str(&format!("d{dev}: closed\n")),
            Some(driver) => {
                for (key, entry) in &driver.engine().state().entries {
                    let live = matches!(entry.base, Base::Live { .. });
                    d.push_str(&format!(
                        "d{dev} {} {} {} {live}\n",
                        key.as_str(),
                        entry.stamp.counter,
                        entry.stamp.device.as_str()
                    ));
                }
            }
        }
    }
    for line in &rig.trace {
        d.push_str(line);
        d.push('\n');
    }
    d.push_str(&format!("converged={converged}\n"));
    for finding in &findings {
        d.push_str(&format!("{}: {}\n", finding.check, finding.detail));
    }
    d
}

fn seed_is_deterministic(seed: u64) {
    let first = seed_digest(seed);
    let second = seed_digest(seed);
    assert_eq!(first, second, "seed {seed}: one seed is one trace");
}

#[test]
fn tier2_seed_is_deterministic_hosted() {
    seed_is_deterministic(0);
}

#[test]
fn tier2_seed_is_deterministic_list_only() {
    seed_is_deterministic(1);
}

#[test]
fn adoption_rules_catch_insert_and_swap_only() {
    let before = b"---\ntitle: A\n---\nBody.\n";
    let inserted = frontmatter::insert_id(before, "ab12cd34");
    assert!(
        Rig::id_value_swap("manuscript/a.md", before, &inserted).is_none(),
        "an insertion is not a swap"
    );
    assert_eq!(
        frontmatter::insert_id(before, "ab12cd34"),
        inserted,
        "the detector's insertion rule matches reconcile's"
    );
    let orig = b"---\nid: ab12cd34\ntitle: A\n---\nBody.\n".to_vec();
    let reid = b"---\nid: cd34ef56\ntitle: A\n---\nBody.\n".to_vec();
    assert_eq!(
        Rig::id_value_swap("manuscript/a.md", &orig, &reid),
        Some(("ab12cd34".to_owned(), "cd34ef56".to_owned())),
        "a re-ID is a value swap"
    );
    let rewrite = b"---\nid: ab12cd34\ntitle: B\n---\nBody.\n".to_vec();
    assert!(
        Rig::id_value_swap("manuscript/a.md", &orig, &rewrite).is_none(),
        "a rewrite is neither"
    );
}

#[test]
fn engine_strip_inverts_core_insert() {
    use kalem_sync_engine::model::Ident;
    let id = "ab12cd34";
    let ident = Ident::parse(id).expect("a test id");
    let docs: &[&[u8]] = &[
        b"---\ntitle: Locked\n---\nHeld.\n",
        b"---\ntitle: X # mine\n---\nBody",
        b"---\r\ntitle: X\r\n---\r\nBody",
        b"---\n---\n",
        b"---\ntitle: T\n...\nBody\n",
        b"Locked.\n",
        b"",
        b"\xEF\xBB\xBF---\ntitle: T\n---\nBody\n",
        b"\xEF\xBB\xBFBody\n",
    ];
    assert!(!docs.is_empty(), "the corpus ran");
    for before in docs {
        let inserted = frontmatter::insert_id(before, id);
        assert!(
            strip_adopted_id("manuscript/a.md", &inserted, &ident)
                .iter()
                .any(|stripped| stripped == before),
            "the strip inverts the insert for {before:?}"
        );
    }
    for before in [&b"order: []\n"[..], b""] {
        let inserted = kalem_core::project::reconcile::folder_id_prepend(before, id);
        assert!(
            strip_adopted_id("manuscript/ch1/_folder.yaml", &inserted, &ident)
                .iter()
                .any(|stripped| stripped == before),
            "the strip inverts the yaml prepend for {before:?}"
        );
    }
}

#[test]
fn engine_report_matches_core_adopt() {
    use kalem_sync_engine::local::{LocalView, Opaque, Scope};
    use kalem_sync_engine::meta::FileMeta;
    use kalem_sync_engine::model::{Ident, Stamp, Version};
    use kalem_sync_engine::plan::{PlanCtx, PushReason, RemoteObject, RemoteView, plan};
    use kalem_sync_engine::state::Entry;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let p = Project::create(root, "Adopt").unwrap();
    let _: LocalView = p.sync_scan(&Scope::All, &Opaque::new());
    let plain_doc: &[u8] = b"---\ntitle: Plain\n---\nHeld.\n";
    let blank_doc: &[u8] = b"---\nid: \ntitle: Blank\n---\nHeld.\n";
    let plain_yaml: &[u8] = b"order: []\n";
    let blank_yaml: &[u8] = b"id:\norder: []\n";
    let befores: &[(&str, &[u8])] = &[
        ("manuscript/a.md", plain_doc),
        ("manuscript/b.md", blank_doc),
        ("manuscript/ch1/_folder.yaml", plain_yaml),
        ("manuscript/ch2/_folder.yaml", blank_yaml),
    ];
    for (rel, before) in befores {
        let abs = root.join(rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(&abs, before).unwrap();
    }
    let view: LocalView = p.sync_scan(&Scope::All, &Opaque::new());
    assert_eq!(
        view.adopted.len(),
        befores.len(),
        "the scan reports every adoption: {:?}",
        view.adopted.iter().map(|a| &a.path).collect::<Vec<_>>()
    );
    for (rel, before) in befores {
        let got = view
            .adopted
            .iter()
            .find(|a| &a.path == rel)
            .unwrap_or_else(|| panic!("{rel}: reported"));
        assert!(
            got.before == B3::of(before),
            "{rel}: the before-hash is the written bytes'"
        );
        let after = std::fs::read(root.join(rel)).unwrap();
        assert_eq!(
            id_line(rel, &after).as_deref(),
            Some(got.id.as_str()),
            "{rel}: the reported id is the id the file now carries"
        );
    }
    for (rel, before) in [befores[1], befores[3]] {
        let after = std::fs::read(root.join(rel)).unwrap();
        let id = id_line(rel, &after).expect("the file carries its id");
        let ident = Ident::parse(&id).expect("a written id");
        assert!(
            !strip_adopted_id(rel, &after, &ident)
                .iter()
                .any(|stripped| stripped == before),
            "{rel}: the re-serialised bytes never strip to the base"
        );
    }
    let vault = test_keys();
    let mut state = fresh_state(DEVICE_IDS[0]);
    let mut objects = BTreeMap::new();
    let mut bytes = BTreeMap::new();
    for (rel, before) in befores {
        let key = vault.key_of(rel, &IdentOf::NoId);
        state.entries.insert(
            key.clone(),
            Entry {
                path: rel.to_string(),
                version: Version::new("1".to_owned()),
                stamp: Stamp {
                    counter: 1,
                    device: DeviceId::parse(DEVICE_IDS[0]).expect("a test device"),
                },
                base: Base::Live {
                    blake3: B3::of(before),
                    size: before.len() as u64,
                },
                ident: None,
                sealed_size: None,
            },
        );
        objects.insert(
            key,
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: rel.to_string(),
                    stamp: Stamp {
                        counter: 1,
                        device: DeviceId::parse(DEVICE_IDS[1]).expect("a test device"),
                    },
                    base: None,
                    size: before.len() as u64,
                    blake3: B3::of(before),
                    deflate: false,
                    blob: None,
                    ident: None,
                    rule: 1,
                },
                content: before.to_vec(),
            },
        );
        bytes.insert(rel.to_string(), std::fs::read(root.join(rel)).unwrap());
    }
    let remote = RemoteView {
        objects,
        complete: true,
    };
    let out = plan(
        &state,
        &view,
        &remote,
        &vault,
        &test_config(),
        &PlanCtx::default(),
        &bytes,
    );
    let pushes: Vec<(String, String, String)> = out
        .push
        .iter()
        .map(|p| {
            let reason = match p.reason {
                PushReason::Create => "create",
                PushReason::Delete => "delete",
                _ => "other",
            };
            (p.key.as_str().to_owned(), reason.to_owned(), p.path.clone())
        })
        .collect();
    for (rel, _) in befores {
        let old = vault.key_of(rel, &IdentOf::NoId);
        assert!(
            out.push
                .iter()
                .any(|p| p.key == old && p.reason == PushReason::Delete),
            "{rel}: the old key tombs: {pushes:?}"
        );
        let id = view
            .adopted
            .iter()
            .find(|a| &a.path == rel)
            .expect("reported above")
            .id
            .clone();
        let new = vault.key_of(
            "x.md",
            &IdentOf::Id(Ident::parse(&id).expect("a written id")),
        );
        assert!(
            out.push
                .iter()
                .any(|p| p.key == new && p.reason == PushReason::Create && p.path == *rel),
            "{rel}: the new key creates at the name: {pushes:?}"
        );
    }
    assert!(
        out.push.iter().all(|p| !p.path.contains("-2")),
        "no -2 placement: {pushes:?}"
    );
    let again: LocalView = p.sync_scan(&Scope::All, &Opaque::new());
    assert!(
        again.adopted.is_empty(),
        "a second scan reports nothing more"
    );
}
