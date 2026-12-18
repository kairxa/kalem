use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use kalem_sync_engine::crypto::kdf::KdfParams;
use kalem_sync_engine::gov::{Policy, SharedGovernor};
use kalem_sync_engine::hosted::auth::{Pins, pin_accepted, pinned};
use kalem_sync_engine::model::{DeviceId, Millis};
use kalem_sync_engine::state::{DayBound, DeviceState};

use super::*;
use kalem_core::fs::StdFs;
use kalem_core::fs::fault::FaultFs;

fn at(day: u64) -> Millis {
    Millis::from_u64(day * 86_400_000 + 43_200_000)
}

const TODAY: u64 = 20_400;

fn device(text: &str) -> DeviceId {
    DeviceId::parse(text).expect("a test device")
}

fn on_disk(path: &Path) -> DeviceState {
    DeviceState::parse(&std::fs::read(path).expect("the device file")).expect("it parses")
}

fn hosted() -> SharedGovernor {
    SharedGovernor::with_policy(Policy::Hosted)
}

#[test]
fn the_paths_follow_e2_s_layout_under_the_profile() {
    let base = Path::new("/data");
    let plain = SyncPaths::new(base, None);
    assert_eq!(plain.root(), Path::new("/data/sync"));
    assert_eq!(plain.lock(), Path::new("/data/sync/lock"));
    let profiled = SyncPaths::new(base, Some("b"));
    assert_eq!(profiled.root(), Path::new("/data/profiles/b/sync"));
    assert_eq!(
        profiled.vault("acct_1", "abc123").unwrap(),
        Path::new("/data/profiles/b/sync/acct_1/abc123.json")
    );
    assert_eq!(
        profiled.device("acct_1").unwrap(),
        Path::new("/data/profiles/b/sync/acct_1/device.json")
    );
    assert_eq!(
        profiled.bindings("acct_1").unwrap(),
        Path::new("/data/profiles/b/sync/acct_1/bindings.json")
    );
    for bad in ["", "..", "a/b", "a\\b", "C:", "a b", &"x".repeat(129)] {
        assert!(plain.account(bad).is_none(), "account {bad:?} refused");
        assert!(plain.vault("acct_1", bad).is_none(), "rpid {bad:?} refused");
    }
}

#[test]
fn a_vault_state_round_trips_and_a_torn_one_reads_as_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/v.json");
    assert!(
        matches!(read_vault(&StdFs, &path), Ok(None)),
        "never written"
    );
    let state = kalem_sync_engine::state::SyncState {
        device: device("abcdefgh"),
        lamport: 3,
        lease: 64,
        entries: Default::default(),
        pending: Default::default(),
        applying: Default::default(),
        parked: Default::default(),
        strays: Default::default(),
        cursor: None,
        pause: None,
        bulk_keep: Default::default(),
        opaque_hold: Default::default(),
        first_sync: None,
        first_sync_cleanup: Default::default(),
        remote_missing: Default::default(),
        adopted_reports: Default::default(),
        eol_forms: Default::default(),
        activity: Default::default(),
        history: Default::default(),
        provisional: false,
    };
    write_vault(&StdFs, &path, state.to_json().as_bytes()).unwrap();
    let back = read_vault(&StdFs, &path).unwrap().expect("written");
    assert_eq!(back.to_json(), state.to_json(), "the same state");
    std::fs::write(&path, b"{\"format\":1,").unwrap();
    assert!(
        matches!(read_vault(&StdFs, &path), Err(StoreError::Corrupt)),
        "a torn file is corrupt, never a crash"
    );
}

#[test]
fn a_new_device_file_is_written_at_once_and_an_old_one_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/device.json");
    let owner = DeviceOwner::open(Arc::new(StdFs), path.clone(), device("abcdefgh")).unwrap();
    assert!(owner.image().device == device("abcdefgh"));
    assert!(
        on_disk(&path).device == device("abcdefgh"),
        "on disk at once"
    );
    let owner = DeviceOwner::open(Arc::new(StdFs), path.clone(), device("zzzzzzzz")).unwrap();
    assert!(owner.image().device == device("abcdefgh"));
    std::fs::write(&path, b"not json").unwrap();
    assert!(matches!(
        DeviceOwner::open(Arc::new(StdFs), path.clone(), device("zzzzzzzz")),
        Err(StoreError::Corrupt)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), b"not json", "left as it was");
}

#[test]
fn the_floor_only_rises_and_a_failed_write_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/device.json");
    let fs = Arc::new(FaultFs::default());
    let mut owner = DeviceOwner::open(fs.clone(), path.clone(), device("abcdefgh")).unwrap();
    owner.note_floor(5).unwrap();
    owner.note_floor(3).unwrap();
    assert_eq!(on_disk(&path).floor, 5, "a stale persist never lowers it");
    fs.fail_writes.store(1, Ordering::SeqCst);
    assert!(matches!(
        owner.note_floor(9),
        Err(StoreError::NotSaved { .. })
    ));
    assert_eq!(owner.image().floor, 5, "the image keeps what is on disk");
    assert_eq!(on_disk(&path).floor, 5);
}

#[test]
fn the_first_request_writes_today_s_block_before_the_governor_takes_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/device.json");
    let mut owner = DeviceOwner::open(Arc::new(StdFs), path.clone(), device("abcdefgh")).unwrap();
    let gov = hosted();
    owner.reserve(&gov, at(TODAY)).unwrap();
    assert!(
        on_disk(&path).day
            == Some(DayBound {
                utc_day: TODAY,
                reserved: RESERVE_BLOCK
            })
    );
    gov.lock().resume_day(at(TODAY), TODAY, RESERVE_BLOCK);
    assert!(gov.lock().day_paused(at(TODAY)), "the bound stops it");
}

#[test]
fn near_the_bound_the_next_block_is_written_and_far_from_it_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/device.json");
    let mut owner = DeviceOwner::open(Arc::new(StdFs), path.clone(), device("abcdefgh")).unwrap();
    let gov = hosted();
    owner.reserve(&gov, at(TODAY)).unwrap();
    gov.lock().resume_day(at(TODAY), TODAY, 100);
    owner.reserve(&gov, at(TODAY)).unwrap();
    assert_eq!(
        on_disk(&path).day.unwrap().reserved,
        RESERVE_BLOCK,
        "100 is far"
    );
    gov.lock().resume_day(at(TODAY), TODAY, 160);
    owner.reserve(&gov, at(TODAY)).unwrap();
    assert_eq!(
        on_disk(&path).day.unwrap().reserved,
        2 * RESERVE_BLOCK,
        "within 50: one more block"
    );
    assert!(!gov.lock().day_paused(at(TODAY)), "the governor took it");
    owner.note_floor(7).unwrap();
    assert_eq!(on_disk(&path).day.unwrap().reserved, 2 * RESERVE_BLOCK);
}

#[test]
fn a_block_that_isn_t_saved_holds_the_governor_at_what_is_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/device.json");
    let fs = Arc::new(FaultFs::default());
    let mut owner = DeviceOwner::open(fs.clone(), path.clone(), device("abcdefgh")).unwrap();
    let gov = hosted();
    fs.fail_writes.store(1, Ordering::SeqCst);
    assert!(matches!(
        owner.reserve(&gov, at(TODAY)),
        Err(StoreError::NotSaved { .. })
    ));
    assert!(on_disk(&path).day.is_none(), "nothing written");
    assert!(
        gov.lock().day_paused(at(TODAY)),
        "no request goes out that the file doesn't cover"
    );
    owner.reserve(&gov, at(TODAY)).unwrap();
    assert!(!gov.lock().day_paused(at(TODAY)));
}

#[test]
fn a_new_utc_day_starts_a_fresh_block_and_launch_resumes_today_s() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/device.json");
    let mut owner = DeviceOwner::open(Arc::new(StdFs), path.clone(), device("abcdefgh")).unwrap();
    let gov = hosted();
    owner.reserve(&gov, at(TODAY - 1)).unwrap();
    owner.reserve(&gov, at(TODAY)).unwrap();
    assert!(
        on_disk(&path).day
            == Some(DayBound {
                utc_day: TODAY,
                reserved: RESERVE_BLOCK
            }),
        "yesterday's bound covers nothing today"
    );
    let owner = DeviceOwner::open(Arc::new(StdFs), path.clone(), device("zzzzzzzz")).unwrap();
    let fresh = hosted();
    owner.resume(&fresh, at(TODAY));
    assert_eq!(fresh.lock().day_used(at(TODAY)), RESERVE_BLOCK);
    let tomorrow = hosted();
    owner.resume(&tomorrow, at(TODAY + 1));
    assert_eq!(
        tomorrow.lock().day_used(at(TODAY + 1)),
        0,
        "a stale day resumes nothing"
    );
}

#[test]
fn backward_clock_skew_keeps_day_bound_monotonic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/device.json");
    let mut owner = DeviceOwner::open(Arc::new(StdFs), path.clone(), device("abcdefgh")).unwrap();
    let gov = hosted();
    owner.reserve(&gov, at(TODAY)).unwrap();
    gov.lock().resume_day(at(TODAY), TODAY, RESERVE_BLOCK);
    owner.reserve(&gov, at(TODAY)).unwrap();
    assert_eq!(on_disk(&path).day.unwrap().reserved, 2 * RESERVE_BLOCK);

    owner.reserve(&gov, at(TODAY - 1)).unwrap();
    let day = on_disk(&path).day.unwrap();
    assert_eq!(day.utc_day, TODAY);
    assert_eq!(day.reserved, 2 * RESERVE_BLOCK);

    let restarted = hosted();
    owner.resume(&restarted, at(TODAY - 1));
    assert_eq!(restarted.lock().day_used(at(TODAY - 1)), day.reserved);
    owner.reserve(&restarted, at(TODAY - 1)).unwrap();
    let raised = on_disk(&path).day.unwrap();
    assert_eq!(raised.utc_day, TODAY);
    assert_eq!(raised.reserved, 3 * RESERVE_BLOCK);
}

#[test]
fn the_hosted_device_id_is_kept_with_the_counters() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/device.json");
    let mut owner = DeviceOwner::open(Arc::new(StdFs), path.clone(), device("abcdefgh")).unwrap();
    owner.note_floor(4).unwrap();
    owner.set_hosted_device_id("dev_01").unwrap();
    let disk = on_disk(&path);
    assert_eq!(disk.hosted_device_id.as_deref(), Some("dev_01"));
    assert_eq!(disk.floor, 4, "the floor stands beside it");
}

#[test]
fn a_device_id_from_five_bytes_parses() {
    let a = device_id_from([0, 0, 0, 0, 0]);
    let b = device_id_from([255, 1, 2, 3, 4]);
    assert!(a != b);
    assert!(DeviceId::parse(a.as_str()).is_some());
}

#[test]
fn bindings_round_trip_keep_unknown_fields_out_and_refuse_a_torn_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/bindings.json");
    assert_eq!(
        Bindings::read(&StdFs, &path).unwrap(),
        Bindings::new(),
        "never written"
    );
    let mut file = Bindings::new();
    file.bindings.insert(
        "/books/a".to_owned(),
        Binding {
            rpid: "abc".to_owned(),
            project_id: "p1".to_owned(),
            off: false,
            settled: false,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    );
    file.bindings.insert(
        "/books/b".to_owned(),
        Binding {
            rpid: "def".to_owned(),
            project_id: "p2".to_owned(),
            off: true,
            settled: false,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    );
    file.write(&StdFs, &path).unwrap();
    assert_eq!(Bindings::read(&StdFs, &path).unwrap(), file);
    std::fs::write(
        &path,
        br#"{"format":1,"later":true,"bindings":{"/books/a":{"rpid":"abc","projectId":"p1","x":1}}}"#,
    )
    .unwrap();
    let read = Bindings::read(&StdFs, &path).unwrap();
    assert!(!read.bindings["/books/a"].off);
    for bad in [&b"{\"format\":2,\"bindings\":{}}"[..], b"{\"format\":1,"] {
        std::fs::write(&path, bad).unwrap();
        assert!(matches!(
            Bindings::read(&StdFs, &path),
            Err(StoreError::Corrupt)
        ));
    }
}

fn bound_to(rpid: &str, project_id: &str) -> Binding {
    Binding {
        rpid: rpid.to_owned(),
        project_id: project_id.to_owned(),
        off: false,
        settled: false,
        fetched: false,
        history: None,
        history_closed: Default::default(),
        extra: Default::default(),
    }
}

#[test]
fn a_root_binds_and_looks_up_by_its_canonical_path() {
    let dir = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(&dir.path().join("data"), None);
    let book = dir.path().join("books").join("kitab");
    std::fs::create_dir_all(&book).unwrap();
    let respelled = dir.path().join("books").join("x").join("..").join("kitab");
    std::fs::create_dir_all(dir.path().join("books").join("x")).unwrap();
    assert_eq!(root_key(&respelled), root_key(&book));
    bind(
        &StdFs,
        &paths,
        "acct-a",
        &root_key(&respelled),
        bound_to("vaulta", "p1"),
    )
    .unwrap();
    let found = lookup(&StdFs, &paths, &book, None).bound().expect("bound");
    assert_eq!(found.account, "acct-a");
    assert_eq!(found.binding, bound_to("vaulta", "p1"));
    let file = Bindings::read(&StdFs, &paths.bindings("acct-a").unwrap()).unwrap();
    assert!(
        file.bindings.contains_key(
            &std::fs::canonicalize(&book)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        ),
        "the file holds the canonical root"
    );
    assert_eq!(
        lookup(&StdFs, &paths, &dir.path().join("books"), None),
        Lookup::Unbound
    );
}

#[test]
fn the_current_account_s_binding_wins_and_a_torn_file_is_never_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(&dir.path().join("data"), None);
    let book = dir.path().join("kitab");
    std::fs::create_dir_all(&book).unwrap();
    let key = root_key(&book);
    bind(&StdFs, &paths, "acct-b", &key, bound_to("vaultb", "p1")).unwrap();
    bind(&StdFs, &paths, "acct-a", &key, bound_to("vaulta", "p1")).unwrap();
    assert_eq!(
        lookup(&StdFs, &paths, &book, None).bound().unwrap().account,
        "acct-a"
    );
    let current = lookup(&StdFs, &paths, &book, Some("acct-b"))
        .bound()
        .unwrap();
    assert_eq!(current.account, "acct-b");
    assert_eq!(current.binding.rpid, "vaultb");
    let torn = paths.bindings("acct-a").unwrap();
    std::fs::write(&torn, b"{\"format\":1,").unwrap();
    assert_eq!(lookup(&StdFs, &paths, &book, None), Lookup::Unknown);
    assert_eq!(
        lookup(&StdFs, &paths, &book, Some("acct-b"))
            .bound()
            .unwrap()
            .account,
        "acct-b"
    );
    assert!(matches!(
        bind(&StdFs, &paths, "acct-a", &key, bound_to("vaultc", "p1")),
        Err(StoreError::Corrupt)
    ));
    assert_eq!(std::fs::read(&torn).unwrap(), b"{\"format\":1,");
    assert!(matches!(
        bind(&StdFs, &paths, "../x", &key, bound_to("v", "p")),
        Err(StoreError::Corrupt)
    ));
}

#[test]
fn off_keeps_the_entry_and_on_clears_it() {
    let dir = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(&dir.path().join("data"), None);
    let book = dir.path().join("kitab");
    std::fs::create_dir_all(&book).unwrap();
    let key = root_key(&book);
    assert!(!set_off(&StdFs, &paths, "acct-a", &key, true, None).unwrap());
    assert!(!paths.bindings("acct-a").unwrap().exists());
    bind(&StdFs, &paths, "acct-a", &key, bound_to("vaulta", "p1")).unwrap();
    assert!(set_off(&StdFs, &paths, "acct-a", &key, true, None).unwrap());
    let off = lookup(&StdFs, &paths, &book, Some("acct-a"))
        .bound()
        .expect("still bound");
    assert!(off.binding.off);
    assert_eq!(off.binding.rpid, "vaulta");
    assert!(set_off(&StdFs, &paths, "acct-a", &key, false, None).unwrap());
    assert!(
        !binding_of(&StdFs, &paths, "acct-a", &key)
            .unwrap()
            .unwrap()
            .off
    );
}

type WriteHook = dyn FnMut(&Path, &[u8]) -> std::io::Result<()> + Send;

struct HookFs {
    hook: std::sync::Mutex<Box<WriteHook>>,
}

impl kalem_core::fs::ProjectFs for HookFs {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        StdFs.read(path)
    }
    fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        (self.hook.lock().unwrap())(path, data)
    }
    fn rename_once(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        StdFs.rename_once(from, to)
    }
    fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
        StdFs.sync_dir(dir)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        StdFs.create_dir_all(path)
    }
    fn append(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        StdFs.append(path, data)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<kalem_core::fs::Entry>> {
        StdFs.list(dir)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_dir(path)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Option<kalem_core::fs::Entry>> {
        StdFs.stat(path)
    }
    fn is_link(&self, path: &Path) -> std::io::Result<bool> {
        StdFs.is_link(path)
    }
    fn remove_link(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_link(path)
    }
    fn watch(
        &self,
        root: &Path,
        on_change: kalem_core::fs::WatchFn,
    ) -> std::io::Result<kalem_core::fs::WatchGuard> {
        StdFs.watch(root, on_change)
    }
}

#[test]
fn while_a_block_is_written_the_governor_still_holds_the_old_bound() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/device.json");
    let gov = hosted();
    let seen: Arc<std::sync::Mutex<Vec<bool>>> = Arc::default();
    let (g, s) = (gov.clone(), seen.clone());
    let fs = Arc::new(HookFs {
        hook: std::sync::Mutex::new(Box::new(move |path, data| {
            s.lock().unwrap().push(g.lock().day_paused(at(TODAY)));
            StdFs.write_synced(path, data)
        })),
    });
    let mut owner = DeviceOwner::open(fs, path, device("abcdefgh")).unwrap();
    owner.reserve(&gov, at(TODAY)).unwrap();
    gov.lock().resume_day(at(TODAY), TODAY, RESERVE_BLOCK);
    seen.lock().unwrap().clear();
    owner.reserve(&gov, at(TODAY)).unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        vec![true],
        "at the old bound during the write: nothing goes out"
    );
    assert!(
        !gov.lock().day_paused(at(TODAY)),
        "and the new block after it"
    );
}

#[cfg(unix)]
#[test]
fn an_unreadable_store_file_is_never_taken_as_corrupt_or_missing() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/vault.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{\"format\":1,").unwrap();
    assert!(matches!(
        read_vault(&StdFs, &path),
        Err(StoreError::Corrupt)
    ));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&path).is_ok() {
        eprintln!("skipping: running as root");
        return;
    }
    let got = read_vault(&StdFs, &path);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(matches!(got, Err(StoreError::Unreadable)));
}

#[test]
fn the_pins_file_round_trips_and_never_holds_a_login() {
    let dir = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(dir.path(), None);
    assert_eq!(
        pinned(&read_pins(&StdFs, &paths).unwrap(), "pinwriter"),
        None,
        "never written reads empty"
    );
    let floor = KdfParams::new("argon2id", 19, 65536, 3, 4).expect("the floor");
    let login = "PinWriter";
    let pins = pin_accepted(&Pins::empty(), login, &floor).expect("the pin lands");
    write_pins(&StdFs, &paths, &pins).unwrap();
    let bytes = std::fs::read(paths.pins()).unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(!text.contains(login), "no login text: {text}");
    let folded = kalem_sync_engine::crypto::unicode::fold(login).expect("it folds");
    assert_ne!(folded, login);
    assert!(!text.contains(&folded), "no folded login: {text}");
    assert_eq!(
        pinned(&read_pins(&StdFs, &paths).unwrap(), login),
        Some(floor),
        "the pin reads back"
    );
}

#[test]
fn the_current_pointer_round_trips_and_refuses_unsafe_names() {
    let dir = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(dir.path(), None);
    assert_eq!(read_current(&StdFs, &paths).unwrap(), None);
    write_current(&StdFs, &paths, "acct-2c").unwrap();
    assert_eq!(
        read_current(&StdFs, &paths).unwrap().as_deref(),
        Some("acct-2c")
    );
    write_current(&StdFs, &paths, "acct-2d").unwrap();
    assert_eq!(
        read_current(&StdFs, &paths).unwrap().as_deref(),
        Some("acct-2d"),
        "the new account replaces the old"
    );
    assert!(matches!(
        write_current(&StdFs, &paths, "../evil"),
        Err(StoreError::Corrupt)
    ));
    assert_eq!(
        read_current(&StdFs, &paths).unwrap().as_deref(),
        Some("acct-2d"),
        "the refused write changed nothing"
    );
    for bad in [
        "{torn",
        r#"{"v":2,"account":"acct-2d"}"#,
        r#"{"v":1}"#,
        r#"{"v":1,"account":"../evil"}"#,
    ] {
        std::fs::write(paths.current(), bad).unwrap();
        assert!(
            matches!(read_current(&StdFs, &paths), Err(StoreError::Corrupt)),
            "corrupt: {bad}"
        );
    }
    clear_current(&StdFs, &paths).unwrap();
    assert_eq!(read_current(&StdFs, &paths).unwrap(), None);
    clear_current(&StdFs, &paths).unwrap();
}

#[test]
fn overlapping_pointer_writes_install_their_own_bytes() {
    use std::sync::mpsc;

    let dir = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(dir.path(), None);
    write_current(&StdFs, &paths, "acct-a").unwrap();
    note_delete_on(&StdFs, &paths, "acct-a", Some(41)).unwrap();
    std::thread::scope(|scope| {
        let (written, began) = mpsc::channel();
        let (release, proceed) = mpsc::channel();
        let fs = HookFs {
            hook: std::sync::Mutex::new(Box::new(move |path, data| {
                StdFs.write_synced(path, data)?;
                written.send(()).unwrap();
                proceed.recv().unwrap();
                Ok(())
            })),
        };
        let paths = &paths;
        let note = scope.spawn(move || note_delete_on(&fs, paths, "acct-a", Some(42)));
        let sign_in = began
            .recv()
            .map(|()| write_current(&StdFs, paths, "acct-a"));
        let day_after_sign_in = delete_on_of(&StdFs, paths, "acct-a");
        let _ = release.send(());
        sign_in.unwrap().expect("the sign-in writes its own image");
        assert_eq!(day_after_sign_in, None);
        note.join().unwrap().expect("the second rename succeeds");
    });
    assert_eq!(delete_on_of(&StdFs, &paths, "acct-a"), Some(42));
}

#[test]
fn the_pointer_caches_the_last_delete_on_per_account() {
    let dir = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(dir.path(), None);
    assert_eq!(delete_on_of(&StdFs, &paths, "acct-2c"), None);
    note_delete_on(&StdFs, &paths, "acct-2c", Some(1_794_709_600_000)).unwrap();
    assert!(!paths.current().exists(), "no pointer, nothing written");
    write_current(&StdFs, &paths, "acct-2c").unwrap();
    assert_eq!(delete_on_of(&StdFs, &paths, "acct-2c"), None);
    assert_eq!(delete_on_of(&StdFs, &paths, "acct-2d"), None);
    note_delete_on(&StdFs, &paths, "acct-2d", Some(1)).unwrap();
    assert_eq!(
        delete_on_of(&StdFs, &paths, "acct-2c"),
        None,
        "another account's note writes nothing"
    );
    note_delete_on(&StdFs, &paths, "acct-2c", Some(1_794_709_600_000)).unwrap();
    assert_eq!(
        delete_on_of(&StdFs, &paths, "acct-2c"),
        Some(1_794_709_600_000)
    );
    assert_eq!(
        read_current(&StdFs, &paths).unwrap().as_deref(),
        Some("acct-2c"),
        "the pointer reads through the cache"
    );
    note_delete_on(&StdFs, &paths, "acct-2c", None).unwrap();
    assert_eq!(
        delete_on_of(&StdFs, &paths, "acct-2c"),
        None,
        "a null view clears it"
    );
    assert_eq!(
        read_current(&StdFs, &paths).unwrap().as_deref(),
        Some("acct-2c"),
        "clearing keeps the pointer"
    );
}

#[test]
fn a_failed_write_keeps_its_kind() {
    let dir = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(dir.path(), None);
    let fs = FaultFs::default();
    write_current(&StdFs, &paths, "acct-2c").unwrap();
    fs.fail_writes.store(1, Ordering::SeqCst);
    match write_vault(&fs, &paths.vault("acct-2c", "v1").unwrap(), b"{}") {
        Err(StoreError::NotSaved { kind }) => assert_eq!(kind, std::io::ErrorKind::Other),
        other => panic!("a kind, not {other:?}"),
    }
}

#[test]
fn the_day_helpers_follow_utc() {
    let late = Millis::from_u64(1_799_103_600_000);
    assert_eq!(
        utc_day_string(WallMillis::from_unix_ms(late.as_u64())).as_deref(),
        Some("2027-01-04")
    );
    assert_eq!(
        utc_day_string(WallMillis::from_unix_ms(0)).as_deref(),
        Some("1970-01-01")
    );
    assert_eq!(next_midnight(late), 1_799_107_200_000);
    assert_eq!(next_midnight(Millis::from_u64(0)), 86_400_000);
    assert_eq!(utc_day_string(WallMillis::from_unix_ms(u64::MAX)), None);
}

#[test]
fn the_notices_state_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(dir.path(), None);
    assert_eq!(read_notices(&StdFs, &paths, "acct-2c").unwrap(), None);
    let state = NoticesState {
        etag: Some("\"r7\"".into()),
        rev: "2027-01-05.1".into(),
        dismissed: vec!["n1".into()],
        file: serde_json::json!({"v": 1, "rev": "2027-01-05.1", "notices": []}),
    };
    write_notices(&StdFs, &paths, "acct-2c", &state).unwrap();
    assert_eq!(
        read_notices(&StdFs, &paths, "acct-2c").unwrap(),
        Some(state)
    );
    std::fs::write(paths.notices("acct-2c").unwrap(), b"{torn").unwrap();
    assert!(matches!(
        read_notices(&StdFs, &paths, "acct-2c"),
        Err(StoreError::Corrupt)
    ));
    assert_eq!(read_notices(&StdFs, &paths, "../evil").unwrap(), None);
    assert!(matches!(
        write_notices(
            &StdFs,
            &paths,
            "../evil",
            &NoticesState {
                etag: None,
                rev: "r".into(),
                dismissed: Vec::new(),
                file: serde_json::json!({}),
            },
        ),
        Err(StoreError::Corrupt)
    ));
}

#[test]
fn remove_account_clears_the_folder_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(dir.path(), None);
    for name in ["device.json", "bindings.json", "notices.json"] {
        let path = paths.account("acct-gone").unwrap().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{}").unwrap();
    }
    let vault = paths
        .vault("acct-gone", "aaaaaaaaaaaaaaaaaaaaaaaaaa")
        .unwrap();
    std::fs::write(&vault, b"{}").unwrap();
    let mut retired = vault.clone().into_os_string();
    retired.push(".retired-1");
    std::fs::write(&retired, b"{}").unwrap();
    let kept = paths.device("acct-kept").unwrap();
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, b"{}").unwrap();
    remove_account(&StdFs, &paths, "acct-gone").unwrap();
    assert!(
        !paths.account("acct-gone").unwrap().exists(),
        "the folder is gone"
    );
    assert!(kept.exists(), "the other account stands");
    remove_account(&StdFs, &paths, "acct-gone").unwrap();
    remove_account(&StdFs, &paths, "../evil").unwrap();
}

#[test]
fn history_read_progress_recovers_only_the_exact_renamed_image() {
    use kalem_sync_engine::model::{Cursor, ProofEpoch, Stamp};

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("account/vault.json");
    let mut old = super::super::worker::fresh_state(device("abcdefgh"));
    old.cursor = Some(Cursor::new("old".into()));
    write_vault(&StdFs, &path, old.to_json().as_bytes()).unwrap();

    let mut next = old.clone();
    next.cursor = Some(Cursor::new("new".into()));
    next.history.live_epoch = ProofEpoch::parse("vault_epoch");
    next.history.accepted_cursor = next.cursor.clone();
    next.history.walk_cursor = next.cursor.clone();
    next.history.floors.insert(
        [1; 16],
        Stamp {
            counter: 13,
            device: device("abcdefgh"),
        },
    );
    let image = next.to_json();
    let before = FaultFs::failing_renames(100);
    assert!(write_vault(&before, &path, image.as_bytes()).is_err());
    assert_eq!(
        read_vault(&StdFs, &path).unwrap().unwrap().to_json(),
        old.to_json()
    );

    let after = FaultFs::default();
    after.fail_sync_dirs.store(1, Ordering::SeqCst);
    assert!(write_vault(&after, &path, image.as_bytes()).is_ok());
    assert_eq!(read_vault(&StdFs, &path).unwrap().unwrap().to_json(), image);
}

#[test]
fn history_segments_drop_orphans_in_each_vault_scope() {
    use kalem_sync_engine::local::{HistoryIo, LocalReply};
    let temp = tempfile::tempdir().unwrap();
    let vault = temp.path().join("account/vault.json");
    let other = temp.path().join("other/vault.json");
    let state = super::super::worker::fresh_state(device("abcdefgh"));
    let name = "12".repeat(32);
    let segments = HistorySegments::open(Arc::new(StdFs), &vault, &state);
    let save = HistoryIo::Save {
        name: name.clone(),
        bytes: Arc::from(&b"sealed"[..]),
    };
    assert!(matches!(
        segments.exec(&save),
        LocalReply::HistorySaved(true)
    ));
    assert!(matches!(
        HistorySegments::open(Arc::new(StdFs), &other, &state).exec(&HistoryIo::Read {
            name: name.clone(),
            size: 6
        }),
        LocalReply::HistoryRead(None)
    ));
    assert!(vault.with_extension("history").join(&name).is_file());
    let reopened = HistorySegments::open(Arc::new(StdFs), &vault, &state);
    assert!(matches!(
        reopened.exec(&HistoryIo::Read { name, size: 6 }),
        LocalReply::HistoryRead(None)
    ));
}

#[test]
fn c3b_persistent_directory_sync_failure_refuses_the_renamed_image() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("account/vault.json");
    let state = super::super::worker::fresh_state(device("abcdefgh")).to_json();
    let fs = FaultFs::default();
    fs.fail_sync_dirs.store(100, Ordering::SeqCst);
    assert!(write_vault(&fs, &path, state.as_bytes()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), state.as_bytes());
}

#[test]
fn c3b_retiring_a_vault_reclaims_its_history_segments() {
    use kalem_sync_engine::local::{HistoryIo, LocalReply};

    let temp = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(temp.path(), None);
    let state = super::super::worker::fresh_state(device("abcdefgh"));
    let vault = paths.vault("account", "vault").unwrap();
    let other = paths.vault("account", "other").unwrap();
    let name = "12".repeat(32);
    for path in [&vault, &other] {
        write_vault(&StdFs, path, state.to_json().as_bytes()).unwrap();
        let segments = HistorySegments::open(Arc::new(StdFs), path, &state);
        assert!(matches!(
            segments.exec(&HistoryIo::Save {
                name: name.clone(),
                bytes: Arc::from(&b"sealed"[..]),
            }),
            LocalReply::HistorySaved(true)
        ));
    }
    assert!(
        retire_vault(
            &StdFs,
            &paths,
            "account",
            "vault",
            WallMillis::from_unix_ms(42)
        )
        .unwrap()
    );
    assert!(vault.with_extension("json.retired-42").is_file());
    assert!(!vault.with_extension("history").exists());
    assert!(other.with_extension("history").join(name).is_file());
}

#[test]
fn c3c_retire_retry_reclaims_cache_after_the_state_already_moved() {
    use kalem_sync_engine::local::{HistoryIo, LocalReply};

    let temp = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(temp.path(), None);
    let state = super::super::worker::fresh_state(device("abcdefgh"));
    let vault = paths.vault("account", "vault").unwrap();
    let retired = vault.with_extension("json.retired-42");
    let cache = vault.with_extension("history");
    let name = "34".repeat(32);
    write_vault(&StdFs, &vault, state.to_json().as_bytes()).unwrap();
    assert!(matches!(
        HistorySegments::open(Arc::new(StdFs), &vault, &state).exec(&HistoryIo::Save {
            name: name.clone(),
            bytes: Arc::from(&b"sealed"[..]),
        }),
        LocalReply::HistorySaved(true)
    ));

    let fs = FaultFs::default();
    *fs.fail_list_at.lock().unwrap() = Some(cache.clone());
    assert!(
        retire_vault(
            &fs,
            &paths,
            "account",
            "vault",
            WallMillis::from_unix_ms(42)
        )
        .is_err()
    );
    assert!(!vault.exists());
    assert_eq!(std::fs::read(&retired).unwrap(), state.to_json().as_bytes());
    assert!(cache.join(name).is_file());

    *fs.fail_list_at.lock().unwrap() = None;
    assert!(
        !retire_vault(
            &fs,
            &paths,
            "account",
            "vault",
            WallMillis::from_unix_ms(43)
        )
        .unwrap()
    );
    assert_eq!(std::fs::read(retired).unwrap(), state.to_json().as_bytes());
    assert!(!cache.exists());
}

#[test]
fn provisional_binding_defaults_an_older_bindings_file_to_not_fetched() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("bindings.json");
    std::fs::write(
        &path,
        br#"{"format":1,"bindings":{"/book":{"rpid":"abc","projectId":"p1","settled":false}}}"#,
    )
    .unwrap();
    let file = Bindings::read(&StdFs, &path).unwrap();
    assert_eq!(
        serde_json::to_value(&file.bindings["/book"]).unwrap()["fetched"],
        false
    );
}

#[test]
fn l3_step05_bindings_rewrite_preserves_newer_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bindings.json");
    let original = serde_json::json!({
        "format": 1,
        "futureAccountField": {"opaque": [1, 2, 3]},
        "bindings": {
            "root": {"rpid": "vault", "projectId": "book", "futureBookField": [false]}
        }
    });
    std::fs::write(&path, serde_json::to_vec(&original).unwrap()).unwrap();
    Bindings::read(&StdFs, &path)
        .unwrap()
        .write(&StdFs, &path)
        .unwrap();
    let rewritten: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        rewritten["futureAccountField"],
        original["futureAccountField"]
    );
    assert_eq!(
        rewritten["bindings"]["root"]["futureBookField"],
        original["bindings"]["root"]["futureBookField"]
    );
}

#[test]
fn a_full_disk_saves_the_state_without_its_activity() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acct/v.json");
    let core = crate::worker::fresh_state(device("abcdefgh"));
    let core_json = core.to_json();
    let rows: Vec<String> = (0..40u8)
        .map(|n| {
            let id = format!(
                "{}{}{}",
                (b'a' + n / 26) as char,
                (b'a' + n % 26) as char,
                "a".repeat(24)
            );
            format!("[\"f/{id}\",\"manuscript/scene-{n}.md\",3]")
        })
        .collect();
    let file = format!(
        "{},\"activity\":{{\"v\":1,\"title\":\"Lentera\",\"days\":{{\"20420\":[{}]}}}}}}",
        &core_json[..core_json.len() - 1],
        rows.join(",")
    );
    let full = kalem_sync_engine::state::SyncState::parse(file.as_bytes()).expect("it parses");
    assert!(
        full.activity != Default::default(),
        "the activity is counted"
    );
    let image = full.to_json();
    assert!(image.len() > core_json.len() + 200);
    let fs = FaultFs::default();
    let here = [std::thread::current().id()];
    let log_from = kalem_core::captured_log_position();
    let logged = || kalem_core::captured_log_for(log_from, &here);
    let saved_line = "sync: the state did not fit with its activity counts; saved without them";
    let failed_line = "sync: the state did not fit, with or without its activity counts";
    fs.full_above.store(core_json.len() + 100, Ordering::SeqCst);
    write_vault_state(&fs, &path, image.as_bytes()).expect("the core image saves");
    assert_eq!(
        logged(),
        vec![saved_line.to_owned()],
        "logged once it saved"
    );
    let saved = read_vault(&StdFs, &path).unwrap().expect("written");
    assert_eq!(
        saved.to_json(),
        core_json,
        "the core, whole, with no activity"
    );

    let other = dir.path().join("acct/w.json");
    fs.full_above.store(10, Ordering::SeqCst);
    assert!(matches!(
        write_vault_state(&fs, &other, image.as_bytes()),
        Err(StoreError::NotSaved { .. })
    ));
    assert_eq!(
        logged(),
        vec![saved_line.to_owned(), failed_line.to_owned()],
        "review v2 re-check: a retry that failed never logs as saved"
    );
    fs.full_above.store(0, Ordering::SeqCst);
    fs.fail_writes.store(1, Ordering::SeqCst);
    assert!(
        matches!(
            write_vault_state(&fs, &path, image.as_bytes()),
            Err(StoreError::NotSaved { .. })
        ),
        "a plain I/O failure is no reason to drop the counts"
    );
    write_vault_state(&fs, &path, image.as_bytes()).unwrap();
    assert_eq!(read_vault(&StdFs, &path).unwrap().unwrap().to_json(), image);
}

#[test]
fn check_root_unbound_static_allows_unbound_and_refuses_bound_off_recovery_or_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let paths = SyncPaths::new(dir.path(), None);
    let acct = "acct_01";
    let key = "/books/novel";

    assert!(check_root_unbound_static(&StdFs, &paths, key, "proj_1", None).is_ok());

    let bpath = paths.bindings(acct).unwrap();
    let mut bindings = Bindings::new();
    bindings.bindings.insert(
        key.to_owned(),
        Binding {
            rpid: "rpid_1".to_owned(),
            project_id: "proj_1".to_owned(),
            off: true,
            settled: false,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    );
    bindings.write(&StdFs, &bpath).unwrap();
    assert!(check_root_unbound_static(&StdFs, &paths, key, "proj_1", None).is_err());

    let empty = Bindings::new();
    empty.write(&StdFs, &bpath).unwrap();
    assert!(check_root_unbound_static(&StdFs, &paths, key, "proj_1", None).is_ok());

    let rec = Recovery {
        excluded: "exc_1".to_owned(),
        previous: None,
        target: None,
        fresh_binding: true,
    };
    save_recovery(&StdFs, &paths, acct, key, "proj_1", &rec).unwrap();
    assert!(check_root_unbound_static(&StdFs, &paths, key, "proj_1", None).is_err());

    finish_recovery(&StdFs, &paths, acct, key, "proj_1").unwrap();
    std::fs::write(&bpath, b"{not valid json").unwrap();
    assert!(check_root_unbound_static(&StdFs, &paths, key, "proj_1", None).is_err());
}
