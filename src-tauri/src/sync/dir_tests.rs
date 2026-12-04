use kalem_sync_engine::remote::Prefix;

use super::*;
use kalem_sync_engine::sim::{remote_contract, remote_contract_faults, remote_contract_uploads};

const TEST_RPID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";

fn hosted(dir: &tempfile::TempDir) -> DirRemote {
    DirRemote::open(dir.path(), TEST_RPID, Dialect::Hosted)
}

fn list_only(dir: &tempfile::TempDir) -> DirRemote {
    DirRemote::open(dir.path(), TEST_RPID, Dialect::ListOnly)
}

struct Alternating {
    first: DirRemote,
    second: DirRemote,
    flip: bool,
}

impl Alternating {
    fn new(first: DirRemote, second: DirRemote) -> Self {
        Self {
            first,
            second,
            flip: false,
        }
    }

    fn next(&mut self) -> &mut DirRemote {
        self.flip = !self.flip;
        if self.flip {
            &mut self.first
        } else {
            &mut self.second
        }
    }
}

impl RemoteExec for Alternating {
    fn caps(&self) -> Caps {
        self.first.caps()
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        self.next().exec(op)
    }
}

impl ContractControl for Alternating {
    fn control_page_len(&mut self, len: usize) {
        self.first.control_page_len(len);
    }

    fn control_expire(&mut self) {
        self.first.control_expire();
    }

    fn control_server_delete(&mut self, key: &Key) -> bool {
        self.first.control_server_delete(key)
    }
}

fn describe(outcome: &Result<Reply, Fault>) -> String {
    match outcome {
        Ok(Reply::Listed { .. }) => "a listing".to_owned(),
        Ok(Reply::Changes { .. }) => "a feed page".to_owned(),
        Ok(Reply::Object { .. }) => "an object".to_owned(),
        Ok(Reply::Stored { .. }) => "a stored write".to_owned(),
        Ok(Reply::Precondition { .. }) => "a 412".to_owned(),
        Ok(Reply::UploadCreated { .. }) => "a created upload".to_owned(),
        Ok(Reply::PartStored { .. }) => "a stored part".to_owned(),
        Ok(Reply::Range { .. }) => "a range".to_owned(),
        Ok(Reply::Aborted) => "an aborted upload".to_owned(),
        Err(fault) => format!("{fault:?}"),
    }
}

type SnapshotRow = (String, String, u64, Option<[u8; 32]>, Vec<u8>);

fn snapshot(remote: &mut DirRemote) -> Vec<SnapshotRow> {
    let mut out = Vec::new();
    for prefix in [Prefix::F, Prefix::B] {
        let mut after = None;
        loop {
            let (items, next) = match remote.exec(&RemoteOp::List {
                prefix,
                after: after.clone(),
            }) {
                Ok(Reply::Listed { items, next, .. }) => (items, next),
                other => panic!("a listing page, not {}", describe(&other)),
            };
            for row in items {
                let body = match remote.exec(&RemoteOp::Get {
                    key: row.key.clone(),
                }) {
                    Ok(Reply::Object { body, .. }) => body.bytes().to_vec(),
                    other => panic!("the listed object, not {}", describe(&other)),
                };
                out.push((
                    row.key.as_str().to_owned(),
                    row.version.as_str().to_owned(),
                    row.size,
                    row.hash,
                    body,
                ));
            }
            if next.is_none() {
                break;
            }
            after = next;
        }
    }
    out
}

fn dead_pid() -> u32 {
    #[cfg(windows)]
    let mut child = std::process::Command::new("cmd")
        .args(["/C", "exit 0"])
        .spawn()
        .unwrap();
    #[cfg(not(windows))]
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    assert!(!pid_running(pid), "the reaped pid reads dead");
    pid
}

#[test]
fn the_contract_passes_on_hosted_through_two_handles() {
    let dir = tempfile::tempdir().unwrap();
    let mut remote = Alternating::new(hosted(&dir), hosted(&dir));
    remote_contract(&mut remote);
    remote_contract_faults(&mut remote);
}

#[test]
fn the_contract_passes_on_list_only_through_two_handles() {
    let dir = tempfile::tempdir().unwrap();
    let mut remote = Alternating::new(list_only(&dir), list_only(&dir));
    remote_contract(&mut remote);
    remote_contract_faults(&mut remote);
}

#[test]
fn the_upload_contract_passes_on_both_dialects() {
    let dir = tempfile::tempdir().unwrap();
    remote_contract_uploads(&mut hosted(&dir));
    let dir = tempfile::tempdir().unwrap();
    remote_contract_uploads(&mut list_only(&dir));
}

#[test]
fn a_lock_naming_a_dead_pid_is_broken_and_the_op_runs() {
    let dir = tempfile::tempdir().unwrap();
    let mut remote = hosted(&dir);
    remote_contract(&mut remote);
    let before = snapshot(&mut remote);
    let lock = dir.path().join(".dir-remote").join("lock");
    fs::write(&lock, dead_pid().to_string()).unwrap();
    assert_eq!(
        snapshot(&mut remote),
        before,
        "the op runs past a dead lock"
    );
    assert!(!lock.exists(), "the dead lock is gone after the op");
    fs::write(&lock, "not-a-pid").unwrap();
    assert_eq!(
        snapshot(&mut remote),
        before,
        "the op runs past a pid-less lock"
    );
    assert!(!lock.exists(), "the pid-less lock is gone after the op");
}

#[test]
fn a_lock_naming_a_live_pid_answers_busy_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut remote = hosted(&dir);
    remote_contract(&mut remote);
    let before = snapshot(&mut remote);
    assert!(!before.is_empty(), "the suite leaves objects behind");
    let lock = dir.path().join(".dir-remote").join("lock");
    assert!(pid_running(std::process::id()), "this process reads live");
    fs::write(&lock, std::process::id().to_string()).unwrap();
    assert!(
        matches!(
            remote.exec(&RemoteOp::List {
                prefix: Prefix::F,
                after: None
            }),
            Err(Fault::Busy { .. })
        ),
        "a read under a live lock answers busy"
    );
    let missing = Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    assert!(
        matches!(
            remote.exec(&RemoteOp::Get { key: missing }),
            Err(Fault::Busy { .. })
        ),
        "a fetch under a live lock answers busy"
    );
    assert!(lock.exists(), "busy leaves the live lock alone");
    fs::remove_file(&lock).unwrap();
    assert_eq!(snapshot(&mut remote), before, "busy changes nothing");
    assert!(!lock.exists(), "no lock is left behind");
}

#[test]
fn the_lock_is_gone_after_a_failed_op() {
    let dir = tempfile::tempdir().unwrap();
    let mut remote = hosted(&dir);
    let lock = dir.path().join(".dir-remote").join("lock");
    let missing = Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    assert!(
        matches!(
            remote.exec(&RemoteOp::Get { key: missing }),
            Err(Fault::NotFound)
        ),
        "a missing key misses"
    );
    assert!(!lock.exists(), "no lock is left after a miss");
    let leftovers: Vec<_> = fs::read_dir(dir.path().join(".dir-remote"))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.ends_with(".new") || name.ends_with(".stale")
        })
        .collect();
    assert!(leftovers.is_empty(), "no private lock file is left");
    let lone_dir = tempfile::tempdir().unwrap();
    let mut lone = list_only(&lone_dir);
    assert!(
        matches!(
            lone.exec(&RemoteOp::Changes {
                since: None,
                prefix: Prefix::F
            }),
            Err(Fault::Refused(501))
        ),
        "list-only has no feed"
    );
    assert!(
        !lone_dir.path().join(".dir-remote").join("lock").exists(),
        "no lock is left after a refused feed"
    );
}

#[test]
fn a_tmp_left_by_a_crash_is_cleaned_and_the_previous_state_reads() {
    let dir = tempfile::tempdir().unwrap();
    let mut remote = hosted(&dir);
    remote_contract(&mut remote);
    let before = snapshot(&mut remote);
    let first_key = before
        .iter()
        .find(|row| row.0.starts_with("f/"))
        .expect("an f/ object")
        .0
        .clone();
    let index_tmp = dir.path().join(".dir-remote").join("index.json.tmp");
    fs::write(&index_tmp, b"half an index").unwrap();
    let object = dir
        .path()
        .join("kalem-sync")
        .join("v1")
        .join("p")
        .join(TEST_RPID)
        .join(&first_key);
    let mut tmp_name = object.into_os_string();
    tmp_name.push(".tmp");
    let object_tmp = PathBuf::from(tmp_name);
    fs::write(&object_tmp, b"half an object").unwrap();
    assert_eq!(
        snapshot(&mut remote),
        before,
        "the previous state reads past stale tmps"
    );
    assert!(!index_tmp.exists(), "the stale index tmp is gone");
    assert!(!object_tmp.exists(), "the stale object tmp is gone");
    remote.control_expire();
    assert_eq!(
        snapshot(&mut remote),
        before,
        "the remote still writes after the crash"
    );
    assert!(
        !dir.path().join(".dir-remote").join("lock").exists(),
        "no lock is left behind"
    );
}

#[test]
#[should_panic(expected = "not a plain folder name")]
fn a_rpid_that_escapes_its_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let _ = DirRemote::open(dir.path(), "../escape", Dialect::Hosted);
}
