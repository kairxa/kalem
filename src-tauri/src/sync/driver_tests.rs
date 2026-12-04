use super::*;
use kalem_sync_engine::crypto::derive::{blob_key, content_key, derive, ident_key, name_key};
use kalem_sync_engine::crypto::secret::{ProjectKey, random_array};
use kalem_sync_engine::engine::{AskId, Choice};
use kalem_sync_engine::gov::Policy;
use kalem_sync_engine::hosted::account::account_from_text;
use kalem_sync_engine::hosted::{BudgetScope, QuotaKind, StopKind};
use kalem_sync_engine::model::DeviceId;
use kalem_sync_engine::plan::Ask;
use kalem_sync_engine::remote::Caps;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use crate::core::model::{BinderTree, NodeKind};
use crate::core::project::syncapply;

const TEST_RPID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";

type Saved = Rc<RefCell<Vec<(Vec<u8>, u64)>>>;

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
        String::from("7b-test"),
        syncapply::in_scope,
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

#[allow(clippy::type_complexity)]
fn open_driver(
    root: &Path,
    remote_root: &Path,
    dialect: Dialect,
    device: &str,
) -> (
    Driver<impl FnMut(&[u8], u64) -> Result<(), PersistFailed>>,
    Saved,
) {
    open_driver_on(
        root,
        Box::new(DirRemote::open(remote_root, TEST_RPID, dialect)),
        SharedGovernor::new(),
        device,
    )
}

#[allow(clippy::type_complexity)]
fn open_driver_on(
    root: &Path,
    remote: Box<dyn RemoteExec>,
    gov: SharedGovernor,
    device: &str,
) -> (
    Driver<impl FnMut(&[u8], u64) -> Result<(), PersistFailed>>,
    Saved,
) {
    let saved: Saved = Rc::new(RefCell::new(Vec::new()));
    let recorder = Rc::clone(&saved);
    let persist = move |state: &[u8], floor: u64| {
        recorder.borrow_mut().push((state.to_vec(), floor));
        Ok(())
    };
    let driver = Driver::open_at(
        root,
        fresh_state(device),
        0,
        test_keys(),
        Binding {
            remote_project_id: None,
            first_sync: true,
        },
        test_config(),
        remote,
        gov,
        persist,
        0x7b,
    )
    .expect("a synced book opens");
    (driver, saved)
}

#[allow(clippy::type_complexity)]
fn open_split_driver(
    root: &Path,
    caps: Caps,
    gov: SharedGovernor,
    device: &str,
) -> (
    Driver<impl FnMut(&[u8], u64) -> Result<(), PersistFailed>>,
    Saved,
) {
    let saved: Saved = Rc::new(RefCell::new(Vec::new()));
    let recorder = Rc::clone(&saved);
    let persist = move |state: &[u8], floor: u64| {
        recorder.borrow_mut().push((state.to_vec(), floor));
        Ok(())
    };
    let driver = Driver::open_split_at(
        root,
        fresh_state(device),
        0,
        test_keys(),
        Binding {
            remote_project_id: None,
            first_sync: true,
        },
        test_config(),
        caps,
        gov,
        persist,
        0x7b,
    )
    .expect("a synced book opens");
    (driver, saved)
}

fn node_path(tree: &BinderTree, id: &str) -> Option<String> {
    fn find(node: &crate::core::model::BinderNode, id: &str) -> Option<String> {
        if node.id == id {
            return Some(node.path.clone());
        }
        node.children.iter().find_map(|child| find(child, id))
    }
    find(&tree.manuscript, id)
}

fn ask_kind(step: &Step) -> &'static str {
    match step {
        Step::Ask(Ask::BulkDelete { .. }) => "a bulk delete",
        Step::Ask(Ask::FirstSync { .. }) => "a first sync",
        Step::Ask(Ask::RemoteMissing { .. }) => "a remote missing",
        Step::Ask(Ask::OlderCopy { .. }) => "an older copy",
        _ => "no ask",
    }
}

fn remote_snapshot(remote_root: &Path, dialect: Dialect) -> Vec<(String, String)> {
    use kalem_sync_engine::remote::{Prefix, RemoteOp, Reply};

    let mut probe = DirRemote::open(remote_root, TEST_RPID, dialect);
    let mut out = Vec::new();
    for prefix in [Prefix::F, Prefix::B] {
        let mut after = None;
        loop {
            let (items, next) = match probe.exec(&RemoteOp::List {
                prefix,
                after: after.clone(),
            }) {
                Ok(Reply::Listed { items, next, .. }) => (items, next),
                _ => panic!("the probe lists"),
            };
            for row in items {
                out.push((row.key.as_str().to_owned(), row.version.as_str().to_owned()));
            }
            if next.is_none() {
                break;
            }
            after = next;
        }
    }
    out
}

fn drive_round<P>(
    drivers: &mut [&mut Driver<P>],
    remote_root: &Path,
    dialect: Dialect,
    now: u64,
    seen: &mut Vec<(String, String)>,
) -> (bool, Option<u64>)
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    let mut due = None;
    for driver in drivers.iter_mut() {
        let step = driver.step(Millis::from_u64(now));
        match &step {
            Step::Ask(Ask::FirstSync { .. }) => {
                driver.engine_mut().event(
                    Millis::from_u64(now),
                    Event::Answer(AskId::FirstSync, Choice::KeepBoth),
                );
                due = Some(now);
            }
            Step::Ask(_) => panic!("the driver asks {}", ask_kind(&step)),
            Step::Io(_) | Step::Persist { .. } => {
                panic!("a step runs its effects to a wait or an ask")
            }
            Step::Wait(until) => {
                if let Some(t) = until.as_ref().map(Millis::as_u64) {
                    due = Some(due.map_or(t, |d| d.min(t)));
                }
            }
        }
    }
    let current = remote_snapshot(remote_root, dialect);
    let moved = current != *seen;
    *seen = current;
    if dialect == Dialect::Hosted && moved {
        for driver in drivers.iter_mut() {
            driver
                .engine_mut()
                .event(Millis::from_u64(now), Event::RemoteMoved);
        }
    }
    (moved, due)
}

fn drive_until_quiet<P>(
    drivers: &mut [&mut Driver<P>],
    remote_root: &Path,
    dialect: Dialect,
    mut now: u64,
) -> u64
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    let mut seen = remote_snapshot(remote_root, dialect);
    let mut streak = 0;
    for _ in 0..200 {
        let (moved, due) = drive_round(drivers, remote_root, dialect, now, &mut seen);
        if moved {
            streak = 0;
        } else {
            streak += 1;
            if streak == 3 {
                return now;
            }
        }
        now = match due {
            Some(t) if t > now => t,
            _ => now + 5_000,
        };
    }
    panic!("the drivers never quieted after 200 rounds");
}

fn smoke(dialect: Dialect) {
    let tmp_a = tempfile::tempdir().unwrap();
    let tmp_b = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp_a.path(), "Kitab").unwrap();
    copy_dir(tmp_a.path(), tmp_b.path());
    let (mut a, _saved_a) = open_driver(tmp_a.path(), remote_dir.path(), dialect, "devaaaaa");
    let parent = a.project().binder_tree().unwrap().manuscript.id.clone();
    let created = a
        .project_mut()
        .node_create(&parent, NodeKind::Doc, "Perjalanan", None, None)
        .unwrap();
    let read = a.project().doc_read(&created.id).unwrap();
    a.project_mut()
        .doc_write(&created.id, "Hujan turun di Kedatangan.\n", &read.hash)
        .unwrap();
    let rel_a = node_path(&a.project().binder_tree().unwrap(), &created.id).unwrap();
    let bytes_a = std::fs::read(tmp_a.path().join(&rel_a)).unwrap();
    let now = drive_until_quiet(&mut [&mut a], remote_dir.path(), dialect, 0);
    let (mut b, _saved_b) = open_driver(tmp_b.path(), remote_dir.path(), dialect, "devaaaab");
    let now = drive_until_quiet(&mut [&mut a, &mut b], remote_dir.path(), dialect, now);
    let rel_b = node_path(&b.project().binder_tree().unwrap(), &created.id)
        .unwrap_or_else(|| panic!("B is missing the scene"));
    let bytes_b = std::fs::read(tmp_b.path().join(&rel_b)).unwrap();
    assert!(bytes_a == bytes_b, "B holds the scene with its bytes");
    let read_b = b.project().doc_read(&created.id).unwrap();
    assert!(
        read_b.body == "Hujan turun di Kedatangan.\n",
        "B's store holds the scene"
    );
    b.project_mut()
        .doc_write(&created.id, "Gerimis di Kedatangan.\n", &read_b.hash)
        .unwrap();
    drive_until_quiet(&mut [&mut a, &mut b], remote_dir.path(), dialect, now);
    let read_a = a.project().doc_read(&created.id).unwrap();
    assert!(
        read_a.body == "Gerimis di Kedatangan.\n",
        "the edit on B reaches A"
    );
    for driver in [&a, &b] {
        let status = driver.status();
        assert!(
            !status.state_not_saved && status.pause.is_none(),
            "every persist landed and no question stands"
        );
    }
}

#[test]
fn smoke_syncs_a_scene_through_hosted() {
    smoke(Dialect::Hosted);
}

#[test]
fn smoke_syncs_a_scene_through_list_only() {
    smoke(Dialect::ListOnly);
}

struct IgnoredConditions;

impl RemoteExec for IgnoredConditions {
    fn caps(&self) -> Caps {
        Caps {
            needs_write_epoch: false,
            changes: false,
            current_on_412: false,
            hash_in_listing: false,
            conditions: kalem_sync_engine::remote::Conditions::Ignored,
            single_put_max: 0,
            part_size: 0,
        }
    }

    fn exec(
        &mut self,
        _op: &kalem_sync_engine::remote::RemoteOp,
    ) -> Result<kalem_sync_engine::remote::Reply, kalem_sync_engine::remote::Fault> {
        unreachable!("refused before any op runs");
    }
}

#[test]
fn open_names_its_failure() {
    let tmp = tempfile::tempdir().unwrap();
    Project::create(tmp.path(), "Kitab").unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("no-such-book");
    let err = Driver::open_at(
        &missing,
        fresh_state("devaaaaa"),
        0,
        test_keys(),
        Binding {
            remote_project_id: None,
            first_sync: true,
        },
        test_config(),
        Box::new(DirRemote::open(
            remote_dir.path(),
            TEST_RPID,
            Dialect::Hosted,
        )),
        SharedGovernor::new(),
        |_: &[u8], _: u64| Ok(()),
        0x7b,
    )
    .err()
    .unwrap();
    assert!(
        matches!(err, OpenError::Project(_)),
        "a missing book names the project"
    );
    let err = Driver::open_at(
        tmp.path(),
        fresh_state("devaaaaa"),
        0,
        test_keys(),
        Binding {
            remote_project_id: None,
            first_sync: true,
        },
        test_config(),
        Box::new(IgnoredConditions),
        SharedGovernor::new(),
        |_: &[u8], _: u64| Ok(()),
        0x7b,
    )
    .err()
    .unwrap();
    assert!(
        matches!(err, OpenError::Refused(_)),
        "a backend that ignores conditions is refused"
    );
}

#[test]
fn an_open_error_shows_no_path() {
    let err = OpenError::Project(crate::core::Error::Io {
        path: std::path::PathBuf::from("/home/penulis/RahasiaQ9/kalem.yaml"),
        source: std::io::Error::other("RahasiaQ9"),
    });
    for text in [format!("{err:?}"), format!("{err}")] {
        assert!(!text.contains("RahasiaQ9"), "{text}");
    }
}

#[test]
fn hook_dead_requests_a_catch_up_scan() {
    use std::sync::Arc;

    let tmp_a = tempfile::tempdir().unwrap();
    let tmp_b = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp_a.path(), "Kitab").unwrap();
    copy_dir(tmp_a.path(), tmp_b.path());
    let (mut a, _saved_a) =
        open_driver(tmp_a.path(), remote_dir.path(), Dialect::Hosted, "devaaaaa");
    let parent = a.project().binder_tree().unwrap().manuscript.id.clone();
    let created = a
        .project_mut()
        .node_create(&parent, NodeKind::Doc, "Perjalanan", None, None)
        .unwrap();
    let read = a.project().doc_read(&created.id).unwrap();
    a.project_mut()
        .doc_write(&created.id, "Hujan turun.\n", &read.hash)
        .unwrap();
    let now = drive_until_quiet(&mut [&mut a], remote_dir.path(), Dialect::Hosted, 0);
    let (mut b, _saved_b) =
        open_driver(tmp_b.path(), remote_dir.path(), Dialect::Hosted, "devaaaab");
    let now = drive_until_quiet(
        &mut [&mut a, &mut b],
        remote_dir.path(),
        Dialect::Hosted,
        now,
    );
    a.project().disk_subscribe(
        Arc::new(|_| panic!("a scheduler bug must not fail the write")),
        Arc::new(|_| {}),
    );
    let read = a.project().doc_read(&created.id).unwrap();
    a.project_mut()
        .doc_write(&created.id, "Gerimis turun.\n", &read.hash)
        .unwrap();
    assert!(a.project().disk_hooks_dead(), "the hook died");
    let mut seen = remote_snapshot(remote_dir.path(), Dialect::Hosted);
    for round in 0..8 {
        drive_round(
            &mut [&mut a, &mut b],
            remote_dir.path(),
            Dialect::Hosted,
            now + round * 5_000,
            &mut seen,
        );
    }
    assert!(!a.project().disk_hooks_dead(), "the hooks live again");
    let read_b = b.project().doc_read(&created.id).unwrap();
    assert!(
        read_b.body == "Gerimis turun.\n",
        "the missed edit reaches B within 40 s"
    );
}

struct BusyWhile<R> {
    inner: R,
    busy: Rc<RefCell<bool>>,
    busied: Rc<RefCell<Vec<&'static str>>>,
}

impl<R: RemoteExec> RemoteExec for BusyWhile<R> {
    fn caps(&self) -> Caps {
        self.inner.caps()
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        if *self.busy.borrow() {
            self.busied.borrow_mut().push(op_name(op));
            return Err(Fault::Busy {
                retry_after: Some(30),
            });
        }
        self.inner.exec(op)
    }
}

struct Counting<R> {
    inner: R,
    calls: Rc<RefCell<Vec<&'static str>>>,
}

impl<R: RemoteExec> RemoteExec for Counting<R> {
    fn caps(&self) -> Caps {
        self.inner.caps()
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        self.calls.borrow_mut().push(op_name(op));
        self.inner.exec(op)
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

struct Scripted<R> {
    inner: R,
    puts: Rc<RefCell<std::collections::VecDeque<Fault>>>,
    reads: Rc<RefCell<std::collections::VecDeque<Fault>>>,
    scripted: Rc<RefCell<Vec<&'static str>>>,
}

impl<R: RemoteExec> RemoteExec for Scripted<R> {
    fn caps(&self) -> Caps {
        self.inner.caps()
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        let queue = match op {
            RemoteOp::Put { .. }
            | RemoteOp::HistoryAppend { .. }
            | RemoteOp::HistoryBlobCreate { .. }
            | RemoteOp::UploadCreate { .. }
            | RemoteOp::UploadPart { .. }
            | RemoteOp::UploadComplete { .. }
            | RemoteOp::UploadAbort { .. } => &self.puts,
            _ => &self.reads,
        };
        if let Some(fault) = queue.borrow_mut().pop_front() {
            self.scripted.borrow_mut().push(op_name(op));
            return Err(fault);
        }
        self.inner.exec(op)
    }
}

const ACCOUNT: &str = r#"{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"trial","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"usage":{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}"#;

fn step_until_wait<P>(driver: &mut Driver<P>, now: u64) -> Option<u64>
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    loop {
        let step = driver.step(Millis::from_u64(now));
        match &step {
            Step::Ask(Ask::FirstSync { .. }) => {
                driver.engine_mut().event(
                    Millis::from_u64(now),
                    Event::Answer(AskId::FirstSync, Choice::KeepBoth),
                );
            }
            Step::Ask(_) => panic!("the driver asks {}", ask_kind(&step)),
            Step::Io(_) | Step::Persist { .. } => {
                panic!("a step runs its effects to a wait or an ask")
            }
            Step::Wait(until) => return until.as_ref().map(Millis::as_u64),
        }
    }
}

fn split_until_wait<P>(driver: &mut Driver<P>, remote: &mut dyn RemoteExec, now: u64) -> Option<u64>
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    loop {
        match driver.next(Millis::from_u64(now)) {
            Next::Remote(op) => {
                let result = remote.exec(&op);
                driver.finish(Millis::from_u64(now), result);
            }
            Next::Ask(Ask::FirstSync { .. }) => {
                driver.engine_mut().event(
                    Millis::from_u64(now),
                    Event::Answer(AskId::FirstSync, Choice::KeepBoth),
                );
            }
            Next::Ask(_) => panic!("the driver asks"),
            Next::Wait(until) => return until.as_ref().map(Millis::as_u64),
        }
    }
}

#[test]
fn a_backoff_set_through_one_driver_holds_the_other() {
    let tmp_a = tempfile::tempdir().unwrap();
    let tmp_b = tempfile::tempdir().unwrap();
    let tmp_c = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp_a.path(), "Kitab").unwrap();
    copy_dir(tmp_a.path(), tmp_b.path());
    copy_dir(tmp_a.path(), tmp_c.path());
    let gov = SharedGovernor::new();
    let busy = Rc::new(RefCell::new(true));
    let busied: Rc<RefCell<Vec<&str>>> = Rc::new(RefCell::new(Vec::new()));
    let (mut a, _) = open_driver_on(
        tmp_a.path(),
        Box::new(BusyWhile {
            inner: DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted),
            busy: Rc::clone(&busy),
            busied: Rc::clone(&busied),
        }),
        gov.clone(),
        "devaaaaa",
    );
    let calls_b: Rc<RefCell<Vec<&str>>> = Rc::new(RefCell::new(Vec::new()));
    let (mut b, _) = open_driver_on(
        tmp_b.path(),
        Box::new(Counting {
            inner: DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted),
            calls: Rc::clone(&calls_b),
        }),
        gov.clone(),
        "devaaaab",
    );
    let calls_c: Rc<RefCell<Vec<&str>>> = Rc::new(RefCell::new(Vec::new()));
    let (mut c, _) = open_driver_on(
        tmp_c.path(),
        Box::new(Counting {
            inner: DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted),
            calls: Rc::clone(&calls_c),
        }),
        SharedGovernor::new(),
        "devaaaac",
    );
    let reads = |names: &[&str]| names.iter().filter(|name| **name != "Put").count();
    step_until_wait(&mut a, 0);
    assert!(!busied.borrow().is_empty(), "A's remote answered busy");
    assert_eq!(
        reads(&busied.borrow()),
        busied.borrow().len(),
        "A's busied ops are reads"
    );
    step_until_wait(&mut b, 0);
    assert_eq!(reads(&calls_b.borrow()), 0, "the backoff holds B's reads");
    assert!(
        !calls_b.borrow().is_empty(),
        "B's push goes on: lanes back off separately"
    );
    step_until_wait(&mut c, 0);
    assert!(reads(&calls_c.borrow()) > 0, "C reads on its own governor");
    *busy.borrow_mut() = false;
    b.engine_mut()
        .event(Millis::from_u64(120_000), Event::RemoteMoved);
    step_until_wait(&mut b, 122_000);
    assert!(reads(&calls_b.borrow()) > 0, "B reads past the backoff");
}

#[test]
fn a_stop_set_through_one_driver_refuses_the_other() {
    let tmp_a = tempfile::tempdir().unwrap();
    let tmp_b = tempfile::tempdir().unwrap();
    let tmp_c = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp_a.path(), "Kitab").unwrap();
    copy_dir(tmp_a.path(), tmp_b.path());
    copy_dir(tmp_a.path(), tmp_c.path());
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let stopped: Rc<RefCell<Vec<&str>>> = Rc::new(RefCell::new(Vec::new()));
    let mut remote_a = Scripted {
        inner: DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted),
        puts: Rc::new(RefCell::new(
            [Fault::Stop(StopKind::ReadOnly)].into_iter().collect(),
        )),
        reads: Rc::new(RefCell::new(std::collections::VecDeque::new())),
        scripted: Rc::clone(&stopped),
    };
    let (mut a, _) = open_split_driver(tmp_a.path(), remote_a.caps(), gov.clone(), "devaaaaa");
    let calls_b: Rc<RefCell<Vec<&str>>> = Rc::new(RefCell::new(Vec::new()));
    let mut remote_b = Counting {
        inner: DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted),
        calls: Rc::clone(&calls_b),
    };
    let (mut b, _) = open_split_driver(tmp_b.path(), remote_b.caps(), gov.clone(), "devaaaab");
    let calls_c: Rc<RefCell<Vec<&str>>> = Rc::new(RefCell::new(Vec::new()));
    let mut remote_c = Counting {
        inner: DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted),
        calls: Rc::clone(&calls_c),
    };
    let (mut c, _) = open_split_driver(
        tmp_c.path(),
        remote_c.caps(),
        SharedGovernor::new(),
        "devaaaac",
    );
    let puts = |names: &[&str]| names.iter().filter(|name| **name == "Put").count();
    split_until_wait(&mut a, &mut remote_a, 0);
    assert_eq!(&stopped.borrow()[..], ["Put"], "A's PUT sets the stop");
    split_until_wait(&mut b, &mut remote_b, 0);
    assert_eq!(puts(&calls_b.borrow()), 0, "the stop holds B's PUTs");
    assert!(!calls_b.borrow().is_empty(), "B's reads go on under a 402");
    assert_eq!(
        b.status().stopped,
        Some(StopKind::ReadOnly),
        "B's status shows the shared stop"
    );
    split_until_wait(&mut c, &mut remote_c, 0);
    assert!(puts(&calls_c.borrow()) > 0, "C writes on its own governor");
    let view = account_from_text(ACCOUNT).expect("the fixture parses");
    gov.lock().note_account(
        Millis::from_u64(0),
        &view,
        Some(kalem_sync_engine::model::WallMillis::from_unix_ms(0)),
    );
    assert_eq!(b.status().stopped, None, "the stop clears");
    split_until_wait(&mut b, &mut remote_b, 0);
    assert!(puts(&calls_b.borrow()) > 0, "B writes past the clear");
}

#[test]
fn a_confirmed_delete_releases_the_quota_hold_for_both_drivers() {
    let tmp_a = tempfile::tempdir().unwrap();
    let tmp_b = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp_a.path(), "Kitab").unwrap();
    for (name, id) in [
        ("grow.md", "growid01"),
        ("bgrow.md", "bgroid02"),
        ("gone.md", "goneid03"),
    ] {
        let text = format!("---\nid: {id}\ntitle: {name}\n---\nSeeded line.\n");
        std::fs::write(tmp_a.path().join(format!("manuscript/{name}")), &text).unwrap();
    }
    copy_dir(tmp_a.path(), tmp_b.path());
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let faults: Rc<RefCell<VecDeque<Fault>>> = Rc::new(RefCell::new(VecDeque::new()));
    let calls_a: Rc<RefCell<Vec<&str>>> = Rc::new(RefCell::new(Vec::new()));
    let mut remote_a = Counting {
        inner: Scripted {
            inner: DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted),
            puts: Rc::clone(&faults),
            reads: Rc::new(RefCell::new(VecDeque::new())),
            scripted: Rc::new(RefCell::new(Vec::new())),
        },
        calls: Rc::clone(&calls_a),
    };
    let (mut a, _) = open_split_driver(tmp_a.path(), remote_a.caps(), gov.clone(), "devaaaaa");
    let calls_b: Rc<RefCell<Vec<&str>>> = Rc::new(RefCell::new(Vec::new()));
    let mut remote_b = Counting {
        inner: DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted),
        calls: Rc::clone(&calls_b),
    };
    let (mut b, _) = open_split_driver(tmp_b.path(), remote_b.caps(), gov.clone(), "devaaaab");
    let puts = |names: &[&str]| names.iter().filter(|name| **name == "Put").count();
    let report = |driver: &Driver<_>, abs: &std::path::PathBuf| {
        driver.project().handle_fs_events(std::slice::from_ref(abs));
    };
    split_until_wait(&mut a, &mut remote_a, 0);
    split_until_wait(&mut b, &mut remote_b, 0);
    let first_a = puts(&calls_a.borrow());
    assert!(first_a >= 3, "A's first sync lands: {first_a}");
    assert_eq!(puts(&calls_b.borrow()), 0, "B adopts without pushing");
    let grown = format!(
        "---\nid: growid01\ntitle: grow.md\n---\nSeeded line.\n{}\n",
        "x".repeat(2000)
    );
    let abs = tmp_a.path().join("manuscript/grow.md");
    std::fs::write(&abs, &grown).unwrap();
    report(&a, &abs);
    split_until_wait(&mut a, &mut remote_a, 11_000);
    faults
        .borrow_mut()
        .push_back(Fault::Quota(QuotaKind::Storage));
    split_until_wait(&mut a, &mut remote_a, 22_000);
    assert_eq!(
        puts(&calls_a.borrow()),
        first_a + 1,
        "the growing PUT takes the 507"
    );
    let bgrown = format!(
        "---\nid: bgroid02\ntitle: bgrow.md\n---\nSeeded line.\n{}\n",
        "y".repeat(2000)
    );
    let abs = tmp_b.path().join("manuscript/bgrow.md");
    std::fs::write(&abs, &bgrown).unwrap();
    report(&b, &abs);
    split_until_wait(&mut b, &mut remote_b, 11_000);
    split_until_wait(&mut b, &mut remote_b, 22_000);
    assert_eq!(puts(&calls_b.borrow()), 0, "the shared hold waits B");
    let abs = tmp_a.path().join("manuscript/gone.md");
    std::fs::remove_file(&abs).unwrap();
    report(&a, &abs);
    split_until_wait(&mut a, &mut remote_a, 33_000);
    split_until_wait(&mut a, &mut remote_a, 44_000);
    split_until_wait(&mut a, &mut remote_a, 55_000);
    assert_eq!(
        puts(&calls_a.borrow()),
        first_a + 3,
        "the tomb and A's retry land"
    );
    split_until_wait(&mut b, &mut remote_b, 55_000);
    assert_eq!(puts(&calls_b.borrow()), 1, "B's push goes past the delete");
}

#[test]
fn a_confirmed_delete_and_a_quota_use_their_receipt_order() {
    use kalem_sync_engine::gov::AccountOutcome;

    let mut full = account_from_text(ACCOUNT).unwrap();
    full.usage.bytes = full.limits.storage;
    for quota_is_newer in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let remote_dir = tempfile::tempdir().unwrap();
        Project::create(tmp.path(), "Kitab").unwrap();
        let scene = tmp.path().join("manuscript/gone.md");
        std::fs::write(&scene, "---\nid: goneid03\ntitle: Gone\n---\nSeeded.\n").unwrap();
        let gov = SharedGovernor::with_policy(Policy::Hosted);
        let mut remote = DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted);
        let (mut driver, _) = open_split_driver(tmp.path(), remote.caps(), gov.clone(), "devaaaaa");
        split_until_wait(&mut driver, &mut remote, 0);
        std::fs::remove_file(&scene).unwrap();
        driver.project().handle_fs_events(&[scene]);

        let mut confirmed = false;
        'rounds: for tick in [11_000, 22_000, 33_000, 44_000, 55_000] {
            let now = Millis::from_u64(tick);
            loop {
                let op = match driver.next(now) {
                    Next::Remote(op) => op,
                    Next::Wait(_) => break,
                    Next::Ask(_) => panic!("the driver did not need another answer"),
                };
                let mut response = remote.exec_proven(&op);
                if matches!(op, RemoteOp::Put { .. })
                    && matches!(response.result, Ok(Reply::Stored { .. }))
                {
                    if !quota_is_newer {
                        gov.lock().note_account(now, &full, None);
                    }
                    let first = gov.receipts().stamp(|| now);
                    let second = gov.receipts().stamp(|| now);
                    let (delete, quota) = if quota_is_newer {
                        (first, second)
                    } else {
                        (second, first)
                    };
                    response.account_stamp = Some(delete);
                    let report_quota = || {
                        gov.lock().report_account_stamped(
                            quota,
                            AccountOutcome::Quota(QuotaKind::Storage),
                            &mut || 0,
                        );
                    };
                    if quota_is_newer {
                        gov.lock().note_account(now, &full, None);
                        report_quota();
                    }
                    assert!(driver.finish_proven(now, response));
                    if !quota_is_newer {
                        report_quota();
                    }
                    assert_eq!(
                        gov.lock().quota_holds(),
                        quota_is_newer,
                        "the newer receipt decides the quota"
                    );
                    assert_eq!(
                        gov.lock().near_cap(),
                        quota_is_newer,
                        "a delete clears only older near-cap evidence"
                    );
                    confirmed = true;
                    break 'rounds;
                }
                driver.finish_proven(now, response);
            }
        }
        assert!(confirmed, "the driver confirms the tombstone");
    }
}

#[test]
fn a_file_budget_holds_its_key_until() {
    let tmp = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp.path(), "Kitab").unwrap();
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let calls: Rc<RefCell<Vec<&str>>> = Rc::new(RefCell::new(Vec::new()));
    let scripted: Rc<RefCell<Vec<&str>>> = Rc::new(RefCell::new(Vec::new()));
    let mut remote = Counting {
        inner: Scripted {
            inner: DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted),
            puts: Rc::new(RefCell::new(
                [Fault::Budget {
                    scope: BudgetScope::File,
                    wait: kalem_sync_engine::remote::BudgetWait::For(5_000),
                }]
                .into_iter()
                .collect(),
            )),
            reads: Rc::new(RefCell::new(std::collections::VecDeque::new())),
            scripted: Rc::clone(&scripted),
        },
        calls: Rc::clone(&calls),
    };
    let (mut driver, _) = open_split_driver(tmp.path(), remote.caps(), gov, "devaaaaa");
    let puts = || calls.borrow().iter().filter(|name| **name == "Put").count();
    split_until_wait(&mut driver, &mut remote, 0);
    assert_eq!(&scripted.borrow()[..], ["Put"], "one PUT holds");
    assert_eq!(puts(), 1, "the queue waits behind the held head");
    split_until_wait(&mut driver, &mut remote, 4_999);
    assert_eq!(puts(), 1, "no resend before the hold lifts");
    split_until_wait(&mut driver, &mut remote, 5_000);
    let sent = puts();
    assert!(sent > 1, "the retry and the rest land: {sent}");
}

#[test]
fn an_edge_answer_pauses_status_until_a_success() {
    let tmp = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp.path(), "Kitab").unwrap();
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let scripted: Rc<RefCell<Vec<&str>>> = Rc::new(RefCell::new(Vec::new()));
    let mut remote = Scripted {
        inner: DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted),
        puts: Rc::new(RefCell::new(std::collections::VecDeque::new())),
        reads: Rc::new(RefCell::new([Fault::Edge].into_iter().collect())),
        scripted: Rc::clone(&scripted),
    };
    let (mut driver, _) = open_split_driver(tmp.path(), remote.caps(), gov, "devaaaaa");
    split_until_wait(&mut driver, &mut remote, 0);
    assert!(!scripted.borrow().is_empty(), "the edge answered");
    assert!(
        driver
            .status()
            .notices
            .iter()
            .any(|n| n.text == "Sync paused"),
        "Status says Sync paused: {:?}",
        driver.status().notices
    );
    split_until_wait(&mut driver, &mut remote, 120_000);
    assert!(
        !driver
            .status()
            .notices
            .iter()
            .any(|n| n.text == "Sync paused"),
        "a success clears it: {:?}",
        driver.status().notices
    );
}

#[test]
fn first_listing_tops_up_the_day_budget() {
    let tmp = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp.path(), "Kitab").unwrap();
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let mut remote = DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted);
    let (mut driver, _) = open_split_driver(tmp.path(), remote.caps(), gov, "devaaaaa");
    assert!(!driver.allowance_topped, "nothing listed yet");
    loop {
        match driver.next(Millis::from_u64(0)) {
            Next::Remote(op) => {
                let result = remote.exec(&op);
                driver.finish(Millis::from_u64(0), result);
            }
            Next::Ask(Ask::FirstSync { .. }) => {
                driver.engine_mut().event(
                    Millis::from_u64(0),
                    Event::Answer(AskId::FirstSync, Choice::KeepBoth),
                );
            }
            Next::Ask(_) => panic!("the driver asks"),
            Next::Wait(_) => break,
        }
    }
    assert!(driver.allowance_topped, "the first listing tops up");
}

#[test]
fn every_page_of_the_first_fetch_counts_its_rows() {
    use kalem_sync_engine::model::{Cursor, Key, Version};
    use kalem_sync_engine::remote::{Change, Listed};
    let tmp = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp.path(), "Kitab").unwrap();
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let remote = DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted);
    let (mut driver, _) = open_split_driver(tmp.path(), remote.caps(), gov, "devaaaaa");
    let row = |id: &str, version: &str| {
        Change::Now(Listed {
            key: Key::parse(id).expect("a test key"),
            version: Version::new(version.to_owned()),
            size: 100,
            hash: None,
            parts: 1,
        })
    };
    let k1 = format!("f/{}", "a".repeat(26));
    let k2 = format!("f/{}m{}", "a".repeat(12), "a".repeat(13));
    let k3 = format!("f/n{}", "a".repeat(25));
    let at = Millis::from_u64(0);
    let op = match driver.next(at) {
        Next::Remote(op) => op,
        _ => panic!("the first turn fetches"),
    };
    assert!(matches!(op, RemoteOp::Changes { .. }), "a feed");
    driver.finish(
        at,
        Ok(Reply::Changes {
            items: vec![row(&k1, "1"), row(&k2, "2")],
            cursor: Cursor::new("c1".to_owned()),
            more: true,
        }),
    );
    assert_eq!(driver.first_sync_rows, 2, "the first page counts");
    assert!(!driver.allowance_topped, "a non-last page only counts");
    let op = match driver.next(at) {
        Next::Remote(op) => op,
        _ => panic!("the feed continues"),
    };
    assert!(matches!(op, RemoteOp::Changes { .. }), "the next page");
    driver.finish(
        at,
        Ok(Reply::Changes {
            items: vec![row(&k3, "3")],
            cursor: Cursor::new("c2".to_owned()),
            more: false,
        }),
    );
    assert_eq!(driver.first_sync_rows, 3, "every page counts");
    assert!(
        driver.allowance_topped,
        "the last page tops up for all rows"
    );
}

#[test]
#[should_panic(expected = "step needs E2's policy")]
fn step_refuses_a_hosted_governor() {
    let tmp = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp.path(), "Kitab").unwrap();
    let (mut driver, _) = open_driver_on(
        tmp.path(),
        Box::new(DirRemote::open(
            remote_dir.path(),
            TEST_RPID,
            Dialect::Hosted,
        )),
        SharedGovernor::with_policy(Policy::Hosted),
        "devaaaaa",
    );
    driver.step(Millis::from_u64(0));
}

#[test]
fn a_retry_after_late_in_a_round_holds_the_next_op() {
    let tmp = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp.path(), "Kitab").unwrap();
    let gov = SharedGovernor::new();
    let mut caller = DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted);
    let (mut driver, _) = open_split_driver(tmp.path(), caller.caps(), gov.clone(), "devaaaaa");
    let op = match driver.next(Millis::from_u64(0)) {
        Next::Remote(op) => op,
        Next::Ask(_) => panic!("the first turn asks"),
        Next::Wait(_) => panic!("the first turn hands out nothing"),
    };
    let lane = op.lane();
    driver.finish(
        Millis::from_u64(60_000),
        Err(Fault::Busy {
            retry_after: Some(30),
        }),
    );
    let until = gov
        .lock()
        .wait_until(Millis::from_u64(60_000), lane)
        .map(|at| at.as_u64())
        .expect("the backoff holds past the late answer");
    assert!(
        (84_000..=96_000).contains(&until),
        "the backoff ends ~90 s: {until}"
    );
    match driver.next(Millis::from_u64(60_000)) {
        Next::Remote(op) => {
            assert!(op.lane() != lane, "the held lane sends nothing");
        }
        Next::Ask(_) => panic!("the driver asks mid-round"),
        Next::Wait(_) => {}
    }
    let mut held_out = false;
    for _ in 0..20 {
        match driver.next(Millis::from_u64(180_000)) {
            Next::Remote(op) => {
                if op.lane() == lane {
                    held_out = true;
                    break;
                }
                let result = caller.exec(&op);
                driver.finish(Millis::from_u64(180_000), result);
            }
            Next::Ask(_) => panic!("the driver asks past the backoff"),
            Next::Wait(_) => break,
        }
    }
    assert!(held_out, "the held op goes out past the backoff");
}

fn split_round<P>(
    drivers: &mut [&mut Driver<P>],
    remotes: &mut [DirRemote],
    remote_root: &Path,
    dialect: Dialect,
    now: u64,
    seen: &mut Vec<(String, String)>,
) -> (bool, Option<u64>)
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    let mut due = None;
    for (driver, remote) in drivers.iter_mut().zip(remotes.iter_mut()) {
        loop {
            match driver.next(Millis::from_u64(now)) {
                Next::Remote(op) => {
                    let result = remote.exec(&op);
                    driver.finish(Millis::from_u64(now), result);
                }
                Next::Ask(Ask::FirstSync { .. }) => {
                    driver.engine_mut().event(
                        Millis::from_u64(now),
                        Event::Answer(AskId::FirstSync, Choice::KeepBoth),
                    );
                    due = Some(now);
                    break;
                }
                Next::Ask(_) => panic!("the driver asks"),
                Next::Wait(until) => {
                    if let Some(t) = until.map(|at| at.as_u64()) {
                        due = Some(due.map_or(t, |d| d.min(t)));
                    }
                    break;
                }
            }
        }
    }
    let current = remote_snapshot(remote_root, dialect);
    let moved = current != *seen;
    *seen = current;
    if dialect == Dialect::Hosted && moved {
        for driver in drivers.iter_mut() {
            driver
                .engine_mut()
                .event(Millis::from_u64(now), Event::RemoteMoved);
        }
    }
    (moved, due)
}

fn split_until_quiet<P>(
    drivers: &mut [&mut Driver<P>],
    remotes: &mut [DirRemote],
    remote_root: &Path,
    dialect: Dialect,
    mut now: u64,
) -> u64
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    let mut seen = remote_snapshot(remote_root, dialect);
    let mut streak = 0;
    for _ in 0..200 {
        let (moved, due) = split_round(drivers, remotes, remote_root, dialect, now, &mut seen);
        if moved {
            streak = 0;
        } else {
            streak += 1;
            if streak == 3 {
                return now;
            }
        }
        now = match due {
            Some(t) if t > now => t,
            _ => now + 5_000,
        };
    }
    panic!("the split drivers never quieted after 200 rounds");
}

fn split_smoke(dialect: Dialect) {
    let tmp_a = tempfile::tempdir().unwrap();
    let tmp_b = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    Project::create(tmp_a.path(), "Kitab").unwrap();
    copy_dir(tmp_a.path(), tmp_b.path());
    let gov = SharedGovernor::new();
    let mut remote_a = DirRemote::open(remote_dir.path(), TEST_RPID, dialect);
    let (mut a, _saved_a) =
        open_split_driver(tmp_a.path(), remote_a.caps(), gov.clone(), "devaaaaa");
    let parent = a.project().binder_tree().unwrap().manuscript.id.clone();
    let created = a
        .project_mut()
        .node_create(&parent, NodeKind::Doc, "Perjalanan", None, None)
        .unwrap();
    let read = a.project().doc_read(&created.id).unwrap();
    a.project_mut()
        .doc_write(&created.id, "Hujan turun di Kedatangan.\n", &read.hash)
        .unwrap();
    let rel_a = node_path(&a.project().binder_tree().unwrap(), &created.id).unwrap();
    let bytes_a = std::fs::read(tmp_a.path().join(&rel_a)).unwrap();
    let now = split_until_quiet(
        &mut [&mut a],
        std::slice::from_mut(&mut remote_a),
        remote_dir.path(),
        dialect,
        0,
    );
    let remote_b = DirRemote::open(remote_dir.path(), TEST_RPID, dialect);
    let (mut b, _saved_b) =
        open_split_driver(tmp_b.path(), remote_b.caps(), gov.clone(), "devaaaab");
    let mut remotes = [remote_a, remote_b];
    let now = split_until_quiet(
        &mut [&mut a, &mut b],
        &mut remotes,
        remote_dir.path(),
        dialect,
        now,
    );
    let rel_b = node_path(&b.project().binder_tree().unwrap(), &created.id)
        .unwrap_or_else(|| panic!("B is missing the scene"));
    let bytes_b = std::fs::read(tmp_b.path().join(&rel_b)).unwrap();
    assert!(bytes_a == bytes_b, "B holds the scene with its bytes");
    let read_b = b.project().doc_read(&created.id).unwrap();
    assert!(
        read_b.body == "Hujan turun di Kedatangan.\n",
        "B's store holds the scene"
    );
    b.project_mut()
        .doc_write(&created.id, "Gerimis di Kedatangan.\n", &read_b.hash)
        .unwrap();
    split_until_quiet(
        &mut [&mut a, &mut b],
        &mut remotes,
        remote_dir.path(),
        dialect,
        now,
    );
    let read_a = a.project().doc_read(&created.id).unwrap();
    assert!(
        read_a.body == "Gerimis di Kedatangan.\n",
        "the edit on B reaches A"
    );
    for driver in [&a, &b] {
        let status = driver.status();
        assert!(
            !status.state_not_saved && status.pause.is_none(),
            "every persist landed and no question stands"
        );
    }
}

#[test]
fn split_drives_a_scene_through_hosted() {
    split_smoke(Dialect::Hosted);
}

#[test]
fn split_drives_a_scene_through_list_only() {
    split_smoke(Dialect::ListOnly);
}

#[cfg(unix)]
#[path = "driver_settle_tests.rs"]
mod settle;

#[path = "driver_budget_tests.rs"]
mod budget;
