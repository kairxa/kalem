use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kalem_sync_engine::gov::{Policy, SharedGovernor};
use kalem_sync_engine::model::{B3, DeviceId, Key, Millis, Stamp, Version};
use kalem_sync_engine::remote::{Caps, Fault, RemoteOp, RemoteResult, Reply};
use kalem_sync_engine::sim::SplitMix64;
use kalem_sync_engine::state::{Applying, SyncState};

use super::bind::{self, BoundOpen};
use super::store::{self, Binding, Bound};
use super::worker::{Clock, Msg, OpenBook, VaultRemote, hand_get};
use super::worker_tests::{self as w, ACCOUNT, RPID, RigOpts};
use kalem_core::error::ErrorKind;
use kalem_core::project::Project;
use kalem_core::sync_model::{SyncAsk, SyncAskId, SyncChoice, SyncEnable, SyncFetch, SyncKeys};

fn project_id(project: &Project) -> String {
    project.shared().sync_book().0
}

fn open_book(project: &Project) -> OpenBook {
    let (project_id, title) = project.shared().sync_book();
    OpenBook {
        shared: project.shared(),
        project_id,
        title,
    }
}

fn settled(s: &kalem_core::sync_model::SyncSnapshot) -> bool {
    s.book
        .as_ref()
        .is_some_and(|b| b.keys == SyncKeys::Ok && b.last_settled.is_some())
}

fn binding_on_disk(host: &w::Host, root: &Path) -> Option<Binding> {
    store::binding_of(
        &kalem_core::fs::StdFs,
        &host.paths,
        ACCOUNT,
        &store::root_key(root),
    )
    .expect("the bindings file reads")
}

fn state_applying(path: &str, bytes: &[u8]) -> SyncState {
    let mut state = super::worker::fresh_state(DeviceId::parse("aaaaaaaa").unwrap());
    state.applying.insert(
        Key::parse(&format!("f/b{}", "a".repeat(25))).unwrap(),
        Applying {
            version: Version::new("1".to_owned()),
            stamp: Stamp {
                counter: 1,
                device: DeviceId::parse("bbbbbbbb").unwrap(),
            },
            states: vec![(path.to_owned(), Some(B3::of(bytes)))],
            place: false,
        },
    );
    state.entries = BTreeMap::new();
    state.bulk_keep = BTreeSet::new();
    state
}

#[test]
fn a_bound_root_opens_seeded_from_its_state_file_alone() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    let (_tmp, root, project, _id) = w::book("Kitab");
    let id = project_id(&project);
    project.close().unwrap();
    let body = "Hujan dari perangkat lain.\n";
    let rel = "manuscript/kiriman.md";
    std::fs::write(root.join(rel), body).unwrap();
    let state = state_applying(rel, body.as_bytes());
    let state_path = rig.host.paths.vault(ACCOUNT, RPID).unwrap();
    store::write_vault(
        &kalem_core::fs::StdFs,
        &state_path,
        state.to_json().as_bytes(),
    )
    .unwrap();
    store::bind(
        &kalem_core::fs::StdFs,
        &rig.host.paths,
        ACCOUNT,
        &store::root_key(&root),
        Binding {
            rpid: RPID.to_owned(),
            project_id: id.clone(),
            off: true,
            settled: false,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
    let (bound, opened) = bind::open(&handle, &root);
    let bound = bound.expect("the root is bound");
    assert_eq!(bound.bound.account, ACCOUNT);
    assert!(bound.bound.binding.off, "off still seeds the open");
    assert!(bound.saw_state, "seeded from the state file");
    let opened = opened.expect("the book opens");
    assert_eq!(
        std::fs::read_to_string(root.join(rel)).unwrap(),
        body,
        "the synced copy's id-less file stays held"
    );
    {
        let seen = rig.host.seen.lock().unwrap();
        assert!(seen.token_threads.is_empty(), "no keychain read at open");
        assert!(seen.ops.is_empty(), "no request at open");
    }
    bind::drive(&handle, &opened.shared(), &bound);
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        handle.snapshot().book.is_none(),
        "an off book does not drive"
    );
    opened.close().unwrap();
    Project::open(&root).unwrap().close().unwrap();
    assert_ne!(
        std::fs::read_to_string(root.join(rel)).unwrap(),
        body,
        "unbound, the file is adopted"
    );
    rig.host.slot.shutdown();
}

#[test]
fn the_open_drives_its_bound_book_and_not_a_replaced_folder() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, project, _id) = w::book("Kitab");
    let binding = Binding {
        rpid: RPID.to_owned(),
        project_id: project_id(&project),
        off: false,
        settled: false,
        fetched: false,
        history: None,
        history_closed: Default::default(),
        extra: Default::default(),
    };
    store::bind(
        &kalem_core::fs::StdFs,
        &rig.host.paths,
        ACCOUNT,
        &store::root_key(&root),
        binding.clone(),
    )
    .unwrap();
    let bound = BoundOpen {
        bound: Bound {
            account: ACCOUNT.to_owned(),
            binding: Binding {
                project_id: "another-book".to_owned(),
                ..binding
            },
        },
        saw_state: false,
        wrong: false,
        recovered: false,
        clean_recovery: false,
    };
    bind::drive(&handle, &project.shared(), &bound);
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        handle.snapshot().book.is_none(),
        "a replaced folder does not drive"
    );
    let bound = BoundOpen {
        bound: Bound {
            binding: Binding {
                project_id: project_id(&project),
                ..bound.bound.binding
            },
            ..bound.bound
        },
        saw_state: false,
        wrong: false,
        recovered: false,
        clean_recovery: false,
    };
    bind::drive(&handle, &project.shared(), &bound);
    assert!(rig.host.wait_snapshot(settled), "the bound book drives");
    rig.host.slot.shutdown();
}

#[test]
fn enable_requires_consent_then_rediscovers_before_minting() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, project, _id) = w::book("Kitab");
    let id = project_id(&project);
    let enable = |allow_upload, request: &str| Msg::Enable {
        fresh_binding: false,
        allow_upload,
        request: Some(request.to_owned()),
        key: store::root_key(&root),
        book: Some(open_book(&project)),
    };
    handle.send(enable(false, "probe"));
    assert!(
        rig.host
            .wait_snapshot(|s| s.enable_request.as_deref() == Some("probe"))
    );
    let probe = handle.snapshot();
    assert_eq!(probe.enable, SyncEnable::NeedsUpload);
    assert!(probe.ask.is_none());
    assert!(probe.book.is_none());
    assert!(binding_on_disk(&rig.host, &root).is_none());
    assert!(!rig.host.paths.vault(ACCOUNT, RPID).unwrap().exists());
    assert_eq!(
        rig.host.seen.lock().unwrap().calls,
        [format!("discover {id}")]
    );

    handle.send(enable(true, "start"));
    assert!(rig.host.wait_snapshot(settled), "the book drives");
    let started = handle.snapshot();
    assert_eq!(started.enable, SyncEnable::Idle);
    assert_eq!(started.enable_request.as_deref(), Some("start"));
    assert_eq!(
        rig.host.seen.lock().unwrap().calls,
        [
            format!("discover {id}"),
            format!("discover {id}"),
            format!("mint {id}")
        ]
    );
    assert_eq!(
        binding_on_disk(&rig.host, &root),
        Some(Binding {
            rpid: RPID.to_owned(),
            project_id: id,
            off: false,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        })
    );
    assert!(
        rig.host.count("Put") > 0,
        "the first round uploaded the book"
    );
    rig.host.slot.shutdown();
}

#[test]
fn enable_beside_a_synced_copy_asks_and_join_binds_the_found_vault() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, project, _id) = w::book("Kitab");
    let synced = (
        project_id(&project),
        RPID.to_owned(),
        "Kitab Lama".to_owned(),
    );
    rig.host.seen.lock().unwrap().found = Some(synced.clone());
    let enable = |allow_upload, request: &str| Msg::Enable {
        fresh_binding: false,
        allow_upload,
        request: Some(request.to_owned()),
        key: store::root_key(&root),
        book: Some(open_book(&project)),
    };
    let asked = |s: &kalem_core::sync_model::SyncSnapshot| matches!(&s.ask, Some(SyncAsk::JoinExisting { title, .. }) if title == "Kitab Lama");
    handle.send(enable(false, "initial hit"));
    assert!(
        rig.host.wait_snapshot(asked),
        "the join question stands without upload consent"
    );
    assert_eq!(
        handle.snapshot().enable_request.as_deref(),
        Some("initial hit")
    );
    handle.answer_join_for_test(project.shared(), SyncChoice::Cancel, 1);
    assert!(rig.host.wait_snapshot(|s| s.ask.is_none()));
    assert!(
        binding_on_disk(&rig.host, &root).is_none(),
        "cancel binds nothing"
    );
    assert!(rig.host.snapshot().book.is_none());
    rig.host.seen.lock().unwrap().found = None;
    handle.send(enable(false, "miss"));
    assert!(
        rig.host
            .wait_snapshot(|s| s.enable_request.as_deref() == Some("miss"))
    );
    assert_eq!(handle.snapshot().enable, SyncEnable::NeedsUpload);

    rig.host.seen.lock().unwrap().found = Some(synced);
    handle.send(enable(true, "start after a vault appeared"));
    assert!(
        rig.host.wait_snapshot(asked),
        "Start checks again and asks to join the newly listed vault"
    );
    assert_eq!(
        handle.snapshot().enable_request.as_deref(),
        Some("start after a vault appeared")
    );
    assert!(binding_on_disk(&rig.host, &root).is_none());
    handle.answer_join_for_test(project.shared(), SyncChoice::Join, 2);
    assert!(
        rig.host.wait_snapshot(|s| s.enable == SyncEnable::Reopen),
        "join binds, and asks the page to reopen the book"
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        rig.host.snapshot().book.is_none(),
        "the book opened unseeded is never driven"
    );
    assert_eq!(
        binding_on_disk(&rig.host, &root).map(|b| b.rpid),
        Some(RPID.to_owned())
    );
    let (bound, reopened) = bind::open(&handle, &root);
    let bound = bound.expect("bound");
    assert!(!bound.saw_state);
    let reopened = reopened.unwrap();
    assert!(reopened.shared().awaits_first_sync());
    bind::drive(&handle, &reopened.shared(), &bound);
    assert!(rig.host.wait_snapshot(settled), "the reopened book drives");
    let calls = rig.host.seen.lock().unwrap().calls.clone();
    assert!(
        calls.iter().all(|call| !call.starts_with("mint")),
        "nothing minted: {calls:?}"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_failed_turn_on_shows_in_the_snapshot_and_binds_nothing() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    let (_tmp, root, project, _id) = w::book("Kitab");
    let key = store::root_key(&root);
    let failed = |kind: ErrorKind| move |s: &kalem_core::sync_model::SyncSnapshot| matches!(&s.enable, SyncEnable::Failed { error } if error.kind == kind);
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: key.clone(),
        book: Some(open_book(&project)),
    });
    assert!(
        rig.host.wait_snapshot(failed(ErrorKind::Invalid)),
        "no account signed in"
    );
    w::sign_in(&handle, ACCOUNT);
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: key.clone(),
        book: None,
    });
    assert!(
        rig.host.wait_snapshot(failed(ErrorKind::NoProject)),
        "not the open book"
    );
    rig.host.seen.lock().unwrap().mint_fails = true;
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key,
        book: Some(open_book(&project)),
    });
    assert!(rig.host.wait_snapshot(|s| {
        matches!(&s.enable, SyncEnable::Failed { error } if error.message == "too many projects")
    }));
    assert!(binding_on_disk(&rig.host, &root).is_none());
    assert!(rig.host.snapshot().book.is_none());
    rig.host.slot.shutdown();
}

#[test]
fn off_keeps_the_entry_and_on_again_resumes() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, project, _id) = w::book("Kitab");
    let key = store::root_key(&root);
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: key.clone(),
        book: Some(open_book(&project)),
    });
    assert!(rig.host.wait_snapshot(settled));
    let calls = rig.host.seen.lock().unwrap().calls.len();
    let puts = rig.host.count("Put");
    handle.send(Msg::Disable {
        request: None,
        key: key.clone(),
        shared: Some(project.shared()),
    });
    assert!(
        rig.host.wait_snapshot(|s| s.book.is_none()),
        "the driver closes"
    );
    let off = binding_on_disk(&rig.host, &root).expect("the entry stays");
    assert!(off.off);
    assert!(
        rig.host.paths.vault(ACCOUNT, RPID).unwrap().exists(),
        "the state file stays"
    );
    let (reopen, reopened) = bind::open(&handle, &root);
    let reopen = reopen.expect("still bound");
    assert!(
        reopen.bound.binding.off && reopen.saw_state,
        "seeded while off"
    );
    let reopened = reopened.unwrap();
    bind::drive(&handle, &reopened.shared(), &reopen);
    std::thread::sleep(Duration::from_millis(200));
    assert!(rig.host.snapshot().book.is_none(), "off: not driven");
    reopened.close().unwrap();
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: false,
        request: None,
        key,
        book: Some(open_book(&project)),
    });
    assert!(rig.host.wait_snapshot(settled), "on again drives");
    assert!(!binding_on_disk(&rig.host, &root).unwrap().off);
    assert_eq!(
        rig.host.seen.lock().unwrap().calls.len(),
        calls,
        "no discovery, no mint"
    );
    assert_eq!(rig.host.count("Put"), puts, "nothing uploaded again");
    rig.host.slot.shutdown();
}

#[test]
fn the_download_refuses_a_folder_that_is_not_empty_before_any_request() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let tmp = tempfile::tempdir().unwrap();
    let full = tmp.path().join("penuh");
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join(".tersembunyi"), b"x").unwrap();
    let folder = full.to_string_lossy().into_owned();
    let book = handle.book_handle(ACCOUNT, RPID);
    handle.send(Msg::FetchBook {
        book: handle.book(&book),
        folder: folder.clone(),
    });
    assert!(rig.host.wait_snapshot(|s| matches!(
        &s.fetch,
        SyncFetch::Failed { root, error } if *root == folder && error.kind == ErrorKind::AlreadyExists
    )));
    let file = tmp.path().join("berkas");
    std::fs::write(&file, b"x").unwrap();
    let file = file.to_string_lossy().into_owned();
    handle.send(Msg::FetchBook {
        book: handle.book(&book),
        folder: file.clone(),
    });
    assert!(rig.host.wait_snapshot(|s| matches!(
        &s.fetch,
        SyncFetch::Failed { root, error } if *root == file && error.kind == ErrorKind::AlreadyExists
    )));
    {
        let seen = rig.host.seen.lock().unwrap();
        assert!(seen.token_threads.is_empty(), "no keychain read");
        assert!(seen.ops.is_empty(), "no request");
    }
    assert!(!full.join("kalem.yaml").exists());
    let stranger = kalem_core::sync_model::SyncBookHandle("b-stranger".into());
    assert!(handle.book(&stranger).is_none());
    handle.send(Msg::FetchBook {
        book: handle.book(&stranger),
        folder: tmp.path().join("baru").to_string_lossy().into_owned(),
    });
    assert!(rig.host.wait_snapshot(|s| matches!(
        &s.fetch,
        SyncFetch::Failed { error, .. } if error.kind == ErrorKind::NotFound
    )));
    assert_eq!(
        handle.book(&book),
        Some((ACCOUNT.to_owned(), RPID.to_owned()))
    );
    assert_eq!(handle.book_handle(ACCOUNT, RPID), book);
    assert!(!book.0.contains(RPID), "the handle is not the vault id");
    rig.host.slot.shutdown();
}

struct Counting {
    ops: Arc<Mutex<usize>>,
}

impl VaultRemote for Counting {
    fn caps(&self) -> Caps {
        unreachable!("the hand GET reads no caps")
    }

    fn exec_at(&mut self, _now: Millis, _op: &RemoteOp) -> RemoteResult {
        *self.ops.lock().unwrap() += 1;
        Err(Fault::NotFound).into()
    }
}

#[test]
fn the_download_get_is_admitted_and_reported_by_hand() {
    let now = Millis::from_u64(1_800_000_000_000);
    let clock: Clock = Arc::new(move || now);
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let day = store::utc_day(now);
    gov.lock().set_reserved(day, 0);
    let ops = Arc::new(Mutex::new(0));
    let mut remote = Counting {
        ops: Arc::clone(&ops),
    };
    let key = Key::parse(&format!("f/c{}", "a".repeat(25))).unwrap();
    let mut rng = SplitMix64::new(7);
    assert!(
        hand_get(&mut remote, &gov, &clock, key.clone(), &mut rng).is_none(),
        "a spent day refuses the GET"
    );
    assert_eq!(*ops.lock().unwrap(), 0, "nothing was sent");
    gov.lock().set_reserved(day, 200);
    let before = gov.lock().day_used(now);
    let got = hand_get(&mut remote, &gov, &clock, key, &mut rng);
    assert!(matches!(got, Some(Err(Fault::NotFound))));
    assert_eq!(*ops.lock().unwrap(), 1);
    assert_eq!(gov.lock().day_used(now), before + 1, "the GET is reported");
}

fn production(source: &str) -> &str {
    source
        .find("#[cfg(test)]\n#[path")
        .or_else(|| source.find("#[cfg(test)]\nmod tests"))
        .map_or(source, |at| &source[..at])
}

macro_rules! split_children {
    ($dir:literal: $($file:literal),+ $(,)?) => {
        (
            &[$($file),+][..],
            [$(include_str!(concat!($dir, "/", $file))),+].concat(),
        )
    };
}

fn hosted_children() -> (&'static [&'static str], String) {
    split_children!("hosted": "account_calls.rs", "auth.rs", "discovery.rs", "notices.rs", "remote.rs", "vaults.rs")
}

fn worker_children() -> (&'static [&'static str], String) {
    split_children!("worker": "book_enrollment.rs", "books.rs", "closing.rs", "cover.rs", "doors.rs", "drive.rs", "drive_clock.rs", "drive_dispatch.rs", "drive_live.rs", "drive_network.rs", "drive_status.rs", "govs.rs", "handle.rs", "history_browse.rs", "history_browse_cache.rs", "history_browse_walk.rs", "history_consent.rs", "history_publish.rs", "history_replay.rs", "jobs.rs", "recovery.rs", "resume.rs", "slot.rs")
}

fn account_children() -> (&'static [&'static str], String) {
    split_children!("account": "auth.rs", "books.rs", "credentials.rs", "devices.rs", "notices.rs", "session.rs")
}

fn hosted_sources() -> String {
    format!("{}{}", include_str!("hosted.rs"), hosted_children().1)
}

fn worker_sources() -> String {
    format!(
        "{}{}",
        production(include_str!("worker.rs")),
        worker_children().1
    )
}

fn account_sources() -> String {
    format!(
        "{}{}",
        production(include_str!("account.rs")),
        account_children().1
    )
}

#[test]
fn the_source_checks_read_every_split_file() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for (dir, listed) in [
        ("hosted", hosted_children().0),
        ("worker", worker_children().0),
        ("account", account_children().0),
    ] {
        let on_disk: BTreeSet<String> = std::fs::read_dir(here.join(dir))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".rs"))
            .filter(|name| !(dir == "hosted" && name.starts_with("tests_")))
            .collect();
        let listed: BTreeSet<String> = listed.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(on_disk, listed, "{dir}/: the source checks' file list");
    }
}

fn body_of<'a>(source: &'a str, name: &str) -> &'a str {
    let start = source
        .find(&format!("\npub fn {name}("))
        .or_else(|| source.find(&format!("\npub(crate) fn {name}(")))
        .unwrap_or_else(|| panic!("hosted.rs has `{name}`"));
    let rest = &source[start..];
    let end = rest.find("\n}\n").map_or(rest.len(), |at| at + 3);
    &rest[..end]
}

#[test]
fn every_worker_request_passes_an_admitting_door() {
    let worker = worker_sources();
    let binding = include_str!("bind.rs");
    let hosted = hosted_sources();
    for source in [worker.as_str(), binding] {
        assert!(!source.contains("Request::new"), "no hand-built request");
        assert!(!source.contains(".send(&"), "no raw send");
        assert!(
            !source.contains("send_notices"),
            "worker never fetches notices directly (account lane owns send_notices)"
        );
    }
    let calls: Vec<&str> = worker
        .match_indices("exec_at(")
        .map(|(at, _)| &worker[at.saturating_sub(40)..at])
        .collect();
    assert_eq!(calls.len(), 4, "exec_at sites: {calls:?}");
    let turn = &worker[worker.find("fn turn(&mut self)").unwrap()..];
    let end = ["\n    fn ", "\n    pub(super) fn "]
        .into_iter()
        .filter_map(|pat| turn.find(pat))
        .min()
        .unwrap();
    let turn = &turn[..end];
    let (next, exec, finish) = (
        turn.find("driver.next(now)").unwrap(),
        turn.find("remote.exec_at(").unwrap(),
        turn.find("finish_logged(vault.driver.as_mut(), at, response, history_log)")
            .unwrap(),
    );
    assert!(
        next < exec && exec < finish,
        "the turn's op sits between next and finish"
    );
    let hand = &worker[worker.find("pub(crate) fn hand_get(").unwrap()..];
    let hand = &hand[..hand.find("\n}\n").unwrap()];
    let (admit, exec, report) = (
        hand.find(".admits(now, op.lane())").unwrap(),
        hand.find("remote.exec_at(").unwrap(),
        hand.find(".report_remote_result(").unwrap(),
    );
    assert!(
        admit < exec && exec < report,
        "the hand GET is admitted, then reported"
    );
    let mut names: Vec<&str> = worker
        .match_indices("hosted::")
        .filter_map(|(at, _)| {
            let rest = &worker[at + "hosted::".len()..];
            let end = rest.find('(')?;
            let name = &rest[..end];
            name.bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'_')
                .then_some(name)
        })
        .collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(
        names,
        [
            "account_stamped",
            "meta",
            "project_seal_request",
            "prove_empty_vault",
            "put_kproject",
            "random_rpid",
            "read_kproject",
            "vault_create_once",
            "vaults_list",
            "vaults_poll",
            "with_browse_opts",
            "with_history_log"
        ]
    );
    for (name, runs) in [
        ("with_history_log(", "with_history_log_into("),
        ("with_history_log_into(", "exec()"),
        ("with_browse_opts<T>(", "exec()"),
    ] {
        let log = &hosted[hosted.find(&format!("fn {name}")).unwrap()..];
        let log = &log[..log.find("\n}\n").unwrap()];
        assert!(
            !log.contains(".send(")
                && !log.contains(".call(")
                && !log.contains(".call_at(")
                && log.contains(runs),
            "{name} only wraps the turn's exec"
        );
    }
    for name in names
        .into_iter()
        .filter(|name| !matches!(*name, "with_history_log" | "with_browse_opts"))
    {
        let body = body_of(&hosted, name);
        let body = &body[body.find('{').unwrap() + 1..];
        assert!(!body.contains(".send("), "{name} sends raw");
        let through_call = body.contains(".call(")
            || body.contains(".call_at(")
            || [
                "vaults_list(",
                "read_kproject(",
                "vault_create_once(",
                "vault_create_proven(",
                "put_kproject(",
            ]
            .iter()
            .any(|inner| body.contains(inner));
        assert!(
            matches!(name, "random_rpid" | "project_seal_request") || through_call,
            "{name} passes Http::call"
        );
    }
    assert!(body_of(&hosted, "vaults_list").contains("AccountCall::Token"));
    let discovery = include_str!("hosted/discovery.rs");
    assert!(discovery.contains("vaults_list(") && discovery.contains("read_kproject("));
    assert!(!discovery.contains("Request::new") && !discovery.contains(".send("));
    assert!(body_of(&hosted, "vaults_poll").contains("AccountCall::Poll"));
}

struct Pair {
    _tmp: tempfile::TempDir,
    one: w::Host,
    two: w::Host,
}

fn pair() -> Pair {
    let tmp = tempfile::tempdir().unwrap();
    let remote = tmp.path().join("remote");
    std::fs::create_dir_all(&remote).unwrap();
    let one = w::Host::new(&tmp.path().join("one"), &remote, RigOpts::default());
    let two = w::Host::new(&tmp.path().join("two"), &remote, RigOpts::default());
    Pair {
        _tmp: tmp,
        one,
        two,
    }
}

fn bind_root(host: &w::Host, root: &Path, project_id: &str, off: bool) {
    store::bind(
        &kalem_core::fs::StdFs,
        &host.paths,
        ACCOUNT,
        &store::root_key(root),
        Binding {
            rpid: RPID.to_owned(),
            project_id: project_id.to_owned(),
            off,
            settled: false,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
}

fn open_msg(shared: Arc<kalem_core::project::Shared>, rpid: &str, key: Option<String>) -> Msg {
    Msg::Open {
        shared,
        account: ACCOUNT.to_owned(),
        rpid: rpid.to_owned(),
        key,
        saw_state: None,
        revive: false,
    }
}

#[test]
fn the_bound_open_holds_missing_folder_files_until_the_first_settled_round() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, project, _id) = w::book("Kitab");
    let id = project_id(&project);
    project.close().unwrap();
    bind_root(&rig.host, &root, &id, false);
    let (bound, opened) = bind::open(&handle, &root);
    let (bound, opened) = (bound.expect("bound"), opened.unwrap());
    assert!(opened.shared().awaits_first_sync(), "held at once");
    bind::drive(&handle, &opened.shared(), &bound);
    assert!(rig.host.wait_snapshot(settled));
    assert!(
        w::wait_for(Duration::from_secs(20), || !opened
            .shared()
            .awaits_first_sync()),
        "released at the first settled round"
    );
    assert!(handle.drain(&opened.shared()));
    opened.close().unwrap();
    assert!(binding_on_disk(&rig.host, &root).unwrap().settled);
    let (_, again) = bind::open(&handle, &root);
    let again = again.unwrap();
    assert!(!again.shared().awaits_first_sync());
    again.close().unwrap();
    bind_root(&rig.host, &root, &id, false);
    let (bound, restarted) = bind::open(&handle, &root);
    assert!(bound.unwrap().saw_state, "seeded from the state file");
    assert!(
        restarted.unwrap().shared().awaits_first_sync(),
        "held again"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_first_sync_answer_after_a_restart_is_honoured() {
    let p = pair();
    let (_tx, root_x, px, scene) = w::book("Kitab");
    let one = p.one.start();
    w::open_and_settle_on(&one, &p.one, &px);
    let root_y = _tx.path().join("salinan");
    w::copy_tree(&root_x, &root_y);
    let mut py = Project::open(&root_y).unwrap();
    w::write_scene(&mut py, &scene, "Diubah di Y.\n");
    let two = p.two.start();
    w::sign_in(&two, ACCOUNT);
    let first_sync =
        |s: &kalem_core::sync_model::SyncSnapshot| matches!(s.ask, Some(SyncAsk::FirstSync { .. }));
    two.send(open_msg(py.shared(), RPID, None));
    assert!(p.two.wait_snapshot(first_sync), "first sync asks");
    let state = p.two.paths.vault(ACCOUNT, RPID).unwrap();
    assert!(
        w::wait_for(Duration::from_secs(20), || {
            store::read_vault(&kalem_core::fs::StdFs, &state)
                .ok()
                .flatten()
                .is_some_and(|s| {
                    matches!(
                        s.pause,
                        Some(kalem_sync_engine::state::Pause::FirstSync { .. })
                    )
                })
        }),
        "the question is saved"
    );
    assert!(two.drain(&py.shared()));
    assert!(p.two.wait_snapshot(|s| s.book.is_none() && s.ask.is_none()));
    let puts = p.two.count("Put");
    two.send(open_msg(py.shared(), RPID, None));
    assert!(
        p.two.wait_snapshot(first_sync),
        "the saved question stands again"
    );
    two.answer_for_test(py.shared(), SyncAskId::FirstSync, SyncChoice::UseThis, 1);
    assert!(
        w::wait_for(Duration::from_secs(20), || p.two.count("Put") > puts),
        "this copy uploads"
    );
    assert!(p.two.wait_snapshot(|s| s.ask.is_none() && settled(s)));
    assert_eq!(py.doc_read(&scene).unwrap().body, "Diubah di Y.\n");
    assert!(py.conflicts_list().unwrap().is_empty(), "nothing set aside");
    p.one.slot.shutdown();
    p.two.slot.shutdown();
}

#[test]
fn a_join_beside_a_root_that_still_holds_the_book_is_refused() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (tmp, root_x, px, _scene) = w::book("Kitab");
    let id = project_id(&px);
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root_x),
        book: Some(open_book(&px)),
    });
    assert!(rig.host.wait_snapshot(settled));
    let root_y = tmp.path().join("salinan");
    w::copy_tree(&root_x, &root_y);
    let py = Project::open(&root_y).unwrap();
    rig.host.seen.lock().unwrap().found = Some((id, RPID.to_owned(), "Kitab".to_owned()));
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root_y),
        book: Some(open_book(&py)),
    });
    assert!(
        rig.host
            .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::JoinExisting { .. })))
    );
    handle.answer_join_for_test(py.shared(), SyncChoice::Join, 2);
    assert!(
        rig.host
            .wait_snapshot(|s| s.enable == SyncEnable::Elsewhere)
    );
    assert!(binding_on_disk(&rig.host, &root_y).is_none());
    assert!(binding_on_disk(&rig.host, &root_x).is_some());
    assert!(rig.host.paths.vault(ACCOUNT, RPID).unwrap().exists());
    rig.host.slot.shutdown();
}

fn retired(host: &w::Host) -> usize {
    std::fs::read_dir(host.paths.account(ACCOUNT).unwrap())
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(&format!("{RPID}.json.retired-"))
        })
        .count()
}

#[test]
fn a_join_after_the_old_folder_left_runs_a_true_first_sync() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (tmp, root_x, px, scene) = w::book("Kitab");
    let id = project_id(&px);
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root_x),
        book: Some(open_book(&px)),
    });
    assert!(rig.host.wait_snapshot(settled));
    let root_y = tmp.path().join("salinan");
    w::copy_tree(&root_x, &root_y);
    assert!(handle.drain(&px.shared()));
    px.close().unwrap();
    std::fs::rename(&root_x, tmp.path().join("pindah")).unwrap();
    let mut py = Project::open(&root_y).unwrap();
    w::write_scene(&mut py, &scene, "Diubah di Y.\n");
    rig.host.seen.lock().unwrap().found = Some((id, RPID.to_owned(), "Kitab".to_owned()));
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root_y),
        book: Some(open_book(&py)),
    });
    assert!(
        rig.host
            .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::JoinExisting { .. })))
    );
    handle.answer_join_for_test(py.shared(), SyncChoice::Join, 2);
    assert!(rig.host.wait_snapshot(|s| s.enable == SyncEnable::Reopen));
    assert!(
        binding_on_disk(&rig.host, &root_x).is_none(),
        "the stale binding went"
    );
    assert!(!rig.host.paths.vault(ACCOUNT, RPID).unwrap().exists());
    assert_eq!(retired(&rig.host), 1, "the old state was moved aside");
    py.close().unwrap();
    let puts = rig.host.count("Put");
    let (bound, reopened) = bind::open(&handle, &root_y);
    let reopened = reopened.unwrap();
    bind::drive(&handle, &reopened.shared(), &bound.expect("bound"));
    assert!(
        rig.host
            .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::FirstSync { .. }))),
        "a true first sync asks over the divergence"
    );
    assert_eq!(rig.host.count("Put"), puts, "zero PUTs");
    rig.host.slot.shutdown();
}

#[test]
fn a_download_into_the_folder_of_a_deleted_copy_sends_no_deletes() {
    let p = pair();
    let one = p.one.start();
    let (_tmp, root_x, px, scene) = w::book("Kitab");
    let id = project_id(&px);
    w::open_and_settle_on(&one, &p.one, &px);
    let two = p.two.start();
    w::sign_in(&two, ACCOUNT);
    p.two.seen.lock().unwrap().project_id = Some(id.clone());
    let root = _tmp.path().join("unduhan");
    w::copy_tree(&root_x, &root);
    bind_root(&p.two, &root, &id, false);
    let (bound, opened) = bind::open(&two, &root);
    let opened = opened.unwrap();
    bind::drive(&two, &opened.shared(), &bound.unwrap());
    assert!(p.two.wait_snapshot(settled));
    assert!(two.drain(&opened.shared()));
    opened.close().unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    let puts = p.two.count("Put");
    let handle = two.book_handle(ACCOUNT, RPID);
    let folder = root.to_string_lossy().into_owned();
    two.send(Msg::FetchBook {
        book: two.book(&handle),
        folder: folder.clone(),
    });
    assert!(
        p.two
            .wait_snapshot(|s| matches!(&s.fetch, SyncFetch::Ready { .. }))
    );
    assert_eq!(retired(&p.two), 1, "the old state was moved aside");
    let (bound, fetched) = bind::open(&two, &root);
    let bound = bound.expect("bound");
    assert!(!bound.saw_state, "the open is unseeded");
    let fetched = fetched.unwrap();
    bind::drive(&two, &fetched.shared(), &bound);
    assert!(
        w::wait_for(Duration::from_secs(20), || fetched.doc_read(&scene).is_ok()),
        "the book downloads"
    );
    assert!(p.two.wait_snapshot(settled));
    assert_eq!(p.two.count("Put"), puts, "no delete, no PUT");
    p.one.slot.shutdown();
    p.two.slot.shutdown();
}

#[cfg(unix)]
#[test]
fn an_undecided_lookup_opens_held_and_does_not_drive() {
    use std::os::unix::fs::PermissionsExt;
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    let (_tmp, root, project, _id) = w::book("Kitab");
    let id = project_id(&project);
    project.close().unwrap();
    let body = "Hujan dari perangkat lain.\n";
    let rel = "manuscript/kiriman.md";
    std::fs::write(root.join(rel), body).unwrap();
    let state_path = rig.host.paths.vault(ACCOUNT, RPID).unwrap();
    store::write_vault(
        &kalem_core::fs::StdFs,
        &state_path,
        state_applying(rel, body.as_bytes()).to_json().as_bytes(),
    )
    .unwrap();
    bind_root(&rig.host, &root, &id, false);
    let file = rig.host.paths.bindings(ACCOUNT).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&file).is_ok() {
        eprintln!("skipping: running as root");
        return;
    }
    let (bound, opened) = bind::open(&handle, &root);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(bound.is_none(), "an undecided book is not driven");
    let opened = opened.unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join(rel)).unwrap(),
        body,
        "the synced copy's id-less file stays held"
    );
    assert!(
        opened.shared().syncs_through_kalem(),
        "it opens as a synced book"
    );
    assert!(
        kalem_core::captured_log()
            .iter()
            .any(|l| l.starts_with("sync: Sync can't tell whether this book is bound")),
        "one line says so"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_new_binding_for_a_driven_book_replaces_the_old_driver() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    let (_tmp, _root, project, _id) = w::book("Kitab");
    w::open_and_settle_on(&handle, &rig.host, &project);
    let other = "bbbbbbbbbbbbbbbbbbbbbbbbbb";
    handle.send(open_msg(project.shared(), other, None));
    let objects = rig.remote_dir.join(other);
    assert!(
        w::wait_for(Duration::from_secs(20), || {
            handle.send(Msg::Wake);
            std::fs::read_dir(&objects).is_ok_and(|mut d| d.next().is_some())
        }),
        "the new vault receives the book"
    );
    rig.host.slot.shutdown();
}

#[cfg(unix)]
#[test]
fn a_turn_on_with_an_unreadable_bindings_file_fails() {
    use std::os::unix::fs::PermissionsExt;
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, project, _id) = w::book("Kitab");
    bind_root(&rig.host, Path::new("/elsewhere"), "x", false);
    let file = rig.host.paths.bindings(ACCOUNT).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root),
        book: Some(open_book(&project)),
    });
    assert!(rig.host.wait_snapshot(|s| matches!(
        &s.enable,
        SyncEnable::Failed { error } if error.kind == ErrorKind::Io
    )));
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(
        rig.host.seen.lock().unwrap().calls.is_empty(),
        "no discovery, no mint"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_new_vault_s_first_upload_gets_its_day_allowance() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, project, _id) = w::book("Kitab");
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root),
        book: Some(open_book(&project)),
    });
    assert!(rig.host.wait_snapshot(settled));
    let gov = rig.host.slot.govs().get(ACCOUNT).unwrap();
    let now = rig.host.clock_now();
    let day = store::utc_day(now);
    let mut g = gov.lock();
    g.set_reserved(day, 1_000_000);
    let op = RemoteOp::UploadAbort {
        upload: "u1".to_owned(),
    };
    let mut rng = SplitMix64::new(3);
    while g.day_used(now) < kalem_sync_engine::gov::DAY_BUDGET {
        g.report_remote(now, &op, &Ok(Reply::Aborted), &mut || rng.next_u64());
    }
    assert!(
        !g.day_paused(now),
        "the allowance lifts the day past its base"
    );
    drop(g);
    rig.host.slot.shutdown();
}

#[test]
fn a_folder_that_fills_during_the_download_is_never_written_over() {
    for planted in ["catatan.txt", "kalem.yaml"] {
        let p = pair();
        let one = p.one.start();
        let (tmp, _root_x, px, _scene) = w::book("Kitab");
        let id = project_id(&px);
        w::open_and_settle_on(&one, &p.one, &px);
        let folder = tmp.path().join("unduhan");
        let plant_at = folder.clone();
        *p.two.probe.lock().unwrap() = Some(Arc::new(move || {
            std::fs::create_dir_all(&plant_at).unwrap();
            std::fs::write(plant_at.join(planted), b"ditanam").unwrap();
            0
        }));
        let two = p.two.start();
        w::sign_in(&two, ACCOUNT);
        p.two.seen.lock().unwrap().project_id = Some(id);
        let handle = two.book_handle(ACCOUNT, RPID);
        two.send(Msg::FetchBook {
            book: two.book(&handle),
            folder: folder.to_string_lossy().into_owned(),
        });
        assert!(
            p.two.wait_snapshot(|s| matches!(
                &s.fetch,
                SyncFetch::Failed { error, .. } if error.kind == ErrorKind::AlreadyExists
            )),
            "{planted}: refused"
        );
        assert_eq!(
            std::fs::read(folder.join(planted)).unwrap(),
            b"ditanam",
            "{planted}"
        );
        if planted != "kalem.yaml" {
            assert!(!folder.join("kalem.yaml").exists());
        }
        assert!(
            binding_on_disk(&p.two, &folder).is_none(),
            "{planted}: nothing bound"
        );
        p.one.slot.shutdown();
        p.two.slot.shutdown();
    }
}

#[test]
fn off_closes_every_driver_at_the_root() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, first, _id) = w::book("Kitab");
    let id = project_id(&first);
    first.close().unwrap();
    bind_root(&rig.host, &root, &id, false);
    let (bound, reopened) = bind::open(&handle, &root);
    let reopened = reopened.unwrap();
    bind::drive(&handle, &reopened.shared(), &bound.unwrap());
    assert!(rig.host.wait_snapshot(settled));
    let stale = Project::open(&root).unwrap();
    handle.send(Msg::Disable {
        request: None,
        key: store::root_key(&root),
        shared: Some(stale.shared()),
    });
    assert!(
        rig.host.wait_snapshot(|s| s.book.is_none()),
        "the root's driver closed"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_binding_turned_off_after_the_open_s_lookup_does_not_drive() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, project, _id) = w::book("Kitab");
    bind_root(&rig.host, &root, &project_id(&project), true);
    handle.send(open_msg(
        project.shared(),
        RPID,
        Some(store::root_key(&root)),
    ));
    std::thread::sleep(Duration::from_millis(300));
    assert!(rig.host.snapshot().book.is_none(), "off: not driven");
    bind_root(&rig.host, &root, &project_id(&project), false);
    handle.send(open_msg(
        project.shared(),
        "bbbbbbbbbbbbbbbbbbbbbbbbbb",
        Some(store::root_key(&root)),
    ));
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        rig.host.snapshot().book.is_none(),
        "another vault: not driven"
    );
    handle.send(open_msg(
        project.shared(),
        RPID,
        Some(store::root_key(&root)),
    ));
    assert!(rig.host.wait_snapshot(settled), "its own binding drives");
    rig.host.slot.shutdown();
}

#[test]
fn a_redrive_never_cancels_a_later_switch_s_close() {
    let mut opts = RigOpts::default();
    opts.tuning.close = Duration::from_millis(500);
    let rig = w::rig(opts);
    let handle = rig.host.start();
    let (_tmp, _root, mut project, id) = w::book("Kitab");
    w::open_and_settle_on(&handle, &rig.host, &project);
    let entered = w::arm_gate(&rig.host);
    w::write_scene(&mut project, &id, "Gerimis.\n");
    handle.send(Msg::Hint(kalem_core::sync_model::SyncHint::SceneSwitch {
        node_id: id,
    }));
    entered.recv_timeout(Duration::from_secs(20)).unwrap();
    let shared = project.shared();
    assert!(
        !handle.drain(&shared),
        "the reopen's drain waits out its bound"
    );
    let (done, _heard) = std::sync::mpsc::channel();
    handle.send(Msg::Close {
        shared: Arc::clone(&shared),
        deadline: std::time::Instant::now() + Duration::from_secs(5),
        done,
    });
    handle.send(Msg::Open {
        shared: Arc::clone(&shared),
        account: ACCOUNT.to_owned(),
        rpid: RPID.to_owned(),
        key: None,
        saw_state: None,
        revive: true,
    });
    w::release_gate(&rig.host);
    assert!(
        rig.host.wait_snapshot(|s| s.book.is_none()),
        "the switch's close stands"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_folder_bound_to_another_book_opens_plain() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    let (_tmp, root, project, _id) = w::book("Kitab");
    project.close().unwrap();
    let body = "Hujan dari perangkat lain.\n";
    let rel = "manuscript/kiriman.md";
    std::fs::write(root.join(rel), body).unwrap();
    store::write_vault(
        &kalem_core::fs::StdFs,
        &rig.host.paths.vault(ACCOUNT, RPID).unwrap(),
        state_applying(rel, body.as_bytes()).to_json().as_bytes(),
    )
    .unwrap();
    bind_root(&rig.host, &root, "buku-lain", false);
    let (bound, opened) = bind::open(&handle, &root);
    let opened = opened.unwrap();
    bind::drive(
        &handle,
        &opened.shared(),
        &bound.expect("the mismatch is reported"),
    );
    assert!(rig.host.wait_snapshot(|s| {
        !s.bound
            && matches!(
                s.book.as_ref().and_then(|b| b.pause.as_ref()),
                Some(kalem_core::sync_model::SyncPause::DifferentBook)
            )
    }));
    assert!(!opened.shared().syncs_through_kalem());
    assert_ne!(
        std::fs::read_to_string(root.join(rel)).unwrap(),
        body,
        "adopted as today"
    );
    rig.host.slot.shutdown();
}

#[cfg(unix)]
fn failed_open(open: kalem_core::Result<Project>) -> kalem_core::IpcError {
    match open {
        Ok(_) => panic!("the open was refused"),
        Err(e) => e.into(),
    }
}

#[cfg(unix)]
fn bound_with_held_file(
    rig: &w::Rig,
) -> (
    tempfile::TempDir,
    std::path::PathBuf,
    &'static str,
    &'static str,
) {
    let (tmp, root, project, _id) = w::book("Kitab");
    let id = project_id(&project);
    project.close().unwrap();
    let body = "Hujan dari perangkat lain.\n";
    let rel = "manuscript/kiriman.md";
    std::fs::write(root.join(rel), body).unwrap();
    store::write_vault(
        &kalem_core::fs::StdFs,
        &rig.host.paths.vault(ACCOUNT, RPID).unwrap(),
        state_applying(rel, body.as_bytes()).to_json().as_bytes(),
    )
    .unwrap();
    bind_root(&rig.host, &root, &id, false);
    (tmp, root, rel, body)
}

#[cfg(unix)]
#[test]
fn an_unlisting_store_refuses_the_open() {
    use std::os::unix::fs::PermissionsExt;
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    assert!(
        rig.host
            .wait_snapshot(|s| s.run == kalem_core::sync_model::SyncRun::Running)
    );
    let (_tmp, root, rel, body) = bound_with_held_file(&rig);
    let store_root = rig.host.paths.root().to_path_buf();
    std::fs::set_permissions(&store_root, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read_dir(&store_root).is_ok() {
        eprintln!("skipping: running as root");
        return;
    }
    let (bound, opened) = bind::open(&handle, &root);
    std::fs::set_permissions(&store_root, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(bound.is_none());
    let error = failed_open(opened);
    assert_eq!(error.kind, ErrorKind::Io);
    assert_eq!(error.message, bind::FILES_UNREADABLE);
    assert_eq!(
        std::fs::read_to_string(root.join(rel)).unwrap(),
        body,
        "nothing adopted"
    );
    rig.host.slot.shutdown();
}

#[cfg(unix)]
#[test]
fn an_unreadable_state_file_refuses_the_open() {
    use std::os::unix::fs::PermissionsExt;
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    let (_tmp, root, rel, body) = bound_with_held_file(&rig);
    let state = rig.host.paths.vault(ACCOUNT, RPID).unwrap();
    std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&state).is_ok() {
        eprintln!("skipping: running as root");
        return;
    }
    let (bound, opened) = bind::open(&handle, &root);
    std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(bound.is_none(), "not driven");
    let error = failed_open(opened);
    assert_eq!(error.kind, ErrorKind::Io);
    assert!(!error.message.contains(&*root.to_string_lossy()));
    assert_eq!(
        std::fs::read_to_string(root.join(rel)).unwrap(),
        body,
        "nothing adopted"
    );
    rig.host.slot.shutdown();
}

#[test]
fn an_off_binding_holds_nothing() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    let (_tmp, root, project, _id) = w::book("Kitab");
    let id = project_id(&project);
    project.close().unwrap();
    bind_root(&rig.host, &root, &id, true);
    let (_, opened) = bind::open(&handle, &root);
    assert!(!opened.unwrap().shared().awaits_first_sync());
    rig.host.slot.shutdown();
}

#[test]
fn a_book_the_worker_stops_driving_ends_its_hold() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    rig.host.tokens.lock().unwrap().clear();
    let (_tmp, root, project, _id) = w::book("Kitab");
    let id = project_id(&project);
    project.close().unwrap();
    bind_root(&rig.host, &root, &id, false);
    let (bound, opened) = bind::open(&handle, &root);
    let opened = opened.unwrap();
    assert!(opened.shared().awaits_first_sync());
    bind::drive(&handle, &opened.shared(), &bound.unwrap());
    assert!(rig.host.wait_snapshot(|s| s.book.is_some()));
    handle.send(Msg::Disable {
        request: None,
        key: store::root_key(&root),
        shared: Some(opened.shared()),
    });
    assert!(
        w::wait_for(Duration::from_secs(20), || !opened
            .shared()
            .awaits_first_sync()),
        "a turn-off ends the hold"
    );
    opened.close().unwrap();
    bind_root(&rig.host, &root, &id, false);
    let (bound, reopened) = bind::open(&handle, &root);
    let reopened = reopened.unwrap();
    assert!(reopened.shared().awaits_first_sync());
    bind_root(&rig.host, &root, &id, true);
    bind::drive(&handle, &reopened.shared(), &bound.unwrap());
    assert!(
        w::wait_for(Duration::from_secs(20), || !reopened
            .shared()
            .awaits_first_sync()),
        "a dropped book ends the hold"
    );
    rig.host.slot.shutdown();
}

#[cfg(unix)]
#[test]
fn a_join_beside_an_unreadable_folder_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (tmp, root_x, px, _scene) = w::book("Kitab");
    let id = project_id(&px);
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root_x),
        book: Some(open_book(&px)),
    });
    assert!(rig.host.wait_snapshot(settled));
    assert!(handle.drain(&px.shared()));
    px.close().unwrap();
    let root_y = tmp.path().join("salinan");
    w::copy_tree(&root_x, &root_y);
    let py = Project::open(&root_y).unwrap();
    let yaml = root_x.join("kalem.yaml");
    std::fs::set_permissions(&yaml, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&yaml).is_ok() {
        eprintln!("skipping: running as root");
        return;
    }
    rig.host.seen.lock().unwrap().found = Some((id, RPID.to_owned(), "Kitab".to_owned()));
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root_y),
        book: Some(open_book(&py)),
    });
    assert!(
        rig.host
            .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::JoinExisting { .. })))
    );
    handle.answer_join_for_test(py.shared(), SyncChoice::Join, 2);
    let failed = rig.host.wait_snapshot(
        |s| matches!(&s.enable, SyncEnable::Failed { error } if error.kind == ErrorKind::Io),
    );
    std::fs::set_permissions(&yaml, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(failed, "refused");
    assert!(
        binding_on_disk(&rig.host, &root_x).is_some(),
        "X stays bound"
    );
    assert!(
        rig.host.paths.vault(ACCOUNT, RPID).unwrap().exists(),
        "X's state stands"
    );
    assert_eq!(retired(&rig.host), 0);
    rig.host.slot.shutdown();
}

#[test]
fn a_turn_on_before_the_reopen_answers_reopen_again() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, project, _id) = w::book("Kitab");
    let id = project_id(&project);
    rig.host.seen.lock().unwrap().found = Some((id, RPID.to_owned(), "Kitab".to_owned()));
    let enable = || Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root),
        book: Some(open_book(&project)),
    };
    handle.send(enable());
    assert!(
        rig.host
            .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::JoinExisting { .. })))
    );
    handle.answer_join_for_test(project.shared(), SyncChoice::Join, 2);
    assert!(rig.host.wait_snapshot(|s| s.enable == SyncEnable::Reopen));
    handle.send(enable());
    assert!(
        rig.host
            .wait_snapshot(|s| s.enable == SyncEnable::Working || s.enable == SyncEnable::Reopen)
    );
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.host.snapshot().enable, SyncEnable::Reopen);
    assert!(
        rig.host.snapshot().book.is_none(),
        "the plain handle is never driven"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_join_while_the_vault_still_drives_is_busy() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (tmp, root_x, px, _scene) = w::book("Kitab");
    let id = project_id(&px);
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root_x),
        book: Some(open_book(&px)),
    });
    assert!(rig.host.wait_snapshot(settled));
    let root_y = tmp.path().join("salinan");
    w::copy_tree(&root_x, &root_y);
    std::fs::remove_file(root_x.join("kalem.yaml")).unwrap();
    let py = Project::open(&root_y).unwrap();
    rig.host.seen.lock().unwrap().found = Some((id, RPID.to_owned(), "Kitab".to_owned()));
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root_y),
        book: Some(open_book(&py)),
    });
    assert!(
        rig.host
            .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::JoinExisting { .. })))
    );
    handle.answer_join_for_test(py.shared(), SyncChoice::Join, 2);
    assert!(rig.host.wait_snapshot(|s| {
        matches!(&s.enable, SyncEnable::Failed { error } if error.kind == ErrorKind::Busy)
    }));
    assert!(
        rig.host.paths.vault(ACCOUNT, RPID).unwrap().exists(),
        "the state stands"
    );
    drop(px);
    rig.host.slot.shutdown();
}

#[test]
fn a_drain_waits_for_every_vault_on_the_handle() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    let (_tmp, _root, mut project, first) = w::book("Kitab");
    let mut scenes = vec![first];
    for n in 0..9 {
        scenes.push(w::add_scene(
            &mut project,
            &format!("Adegan {n}"),
            "Awal.\n",
        ));
    }
    w::open_and_settle_on(&handle, &rig.host, &project);
    for id in &scenes {
        w::write_scene(&mut project, id, "Gerimis.\n");
    }
    let puts = rig.host.count("Put");
    rig.host
        .slow
        .store(true, std::sync::atomic::Ordering::SeqCst);
    handle.send(open_msg(
        project.shared(),
        "bbbbbbbbbbbbbbbbbbbbbbbbbb",
        None,
    ));
    assert!(
        handle.drain(&project.shared()),
        "both drop within the bound"
    );
    assert_eq!(
        rig.host.count("Put"),
        puts + scenes.len(),
        "the old vault's last round landed before the drain returned"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_turn_on_under_another_account_drops_the_old_book() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    let (_tmp, root, mut project, scene) = w::book("Kitab");
    let id = project_id(&project);
    project.close().unwrap();
    bind_root(&rig.host, &root, &id, false);
    w::sign_in(&handle, ACCOUNT);
    let (bound, opened) = bind::open(&handle, &root);
    project = opened.unwrap();
    bind::drive(&handle, &project.shared(), &bound.unwrap());
    assert!(rig.host.wait_snapshot(settled));
    let a_puts = |host: &w::Host| {
        let seen = host.seen.lock().unwrap();
        seen.ops
            .iter()
            .filter(|op| op.name == "Put" && op.token == "token-one")
            .count()
    };
    let before = a_puts(&rig.host);
    w::write_scene(&mut project, &scene, "Gerimis di A.\n");
    let other = "cccccccccccccccccccccccccc";
    {
        let mut seen = rig.host.seen.lock().unwrap();
        seen.mint_rpid = Some(other.to_owned());
    }
    rig.host
        .tokens
        .lock()
        .unwrap()
        .insert("acct-b".to_owned(), "token-b".to_owned());
    w::sign_in(&handle, "acct-b");
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root),
        book: Some(open_book(&project)),
    });
    let objects = rig.remote_dir.join(other);
    assert!(
        w::wait_for(Duration::from_secs(20), || {
            handle.send(Msg::Wake);
            std::fs::read_dir(&objects).is_ok_and(|mut d| d.next().is_some())
        }),
        "B's new vault takes the book"
    );
    assert_eq!(
        a_puts(&rig.host),
        before,
        "A's dropped driver pushes nothing after the sign-in"
    );
    assert!(rig.host.wait_snapshot(settled));
    let after = a_puts(&rig.host);
    w::write_scene(&mut project, &scene, "Gerimis di B.\n");
    handle.send(Msg::Hint(kalem_core::sync_model::SyncHint::SceneSwitch {
        node_id: scene,
    }));
    assert!(w::wait_for(Duration::from_secs(20), || {
        rig.host
            .seen
            .lock()
            .unwrap()
            .ops
            .iter()
            .filter(|op| op.name == "Put" && op.token == "token-b")
            .count()
            > 0
    }));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(a_puts(&rig.host), after, "A sends nothing after");
    project.close().unwrap();
    rig.host.slot.shutdown();
}

#[cfg(unix)]
#[test]
fn a_turn_on_for_a_held_open_answers_reopen() {
    use std::os::unix::fs::PermissionsExt;
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, _rel, _body) = bound_with_held_file(&rig);
    let file = rig.host.paths.bindings(ACCOUNT).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&file).is_ok() {
        eprintln!("skipping: running as root");
        return;
    }
    let (bound, held) = bind::open(&handle, &root);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(bound.is_none());
    let held = held.unwrap();
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root),
        book: Some(open_book(&held)),
    });
    assert!(rig.host.wait_snapshot(|s| s.enable == SyncEnable::Reopen));
    assert!(
        rig.host.snapshot().book.is_none(),
        "the held handle is never driven"
    );
    rig.host.slot.shutdown();
}

#[test]
fn sign_in_wakes_the_waiting_book() {
    let rig = w::rig(RigOpts::default());
    rig.host.tokens.lock().unwrap().remove(ACCOUNT);
    let handle = rig.host.start();
    let (_tmp, root, project, _id) = w::book("Kitab");
    bind_root(&rig.host, &root, &project_id(&project), false);
    handle.send(open_msg(
        project.shared(),
        RPID,
        Some(store::root_key(&root)),
    ));
    assert!(
        rig.host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Waiting))
    );
    rig.host
        .tokens
        .lock()
        .unwrap()
        .insert(ACCOUNT.to_owned(), "token-one".to_owned());
    w::sign_in(&handle, ACCOUNT);
    assert!(
        rig.host
            .wait_snapshot(|s| s.book.as_ref().is_some_and(|b| b.keys == SyncKeys::Ok))
    );
    rig.host.slot.shutdown();
}

#[test]
fn every_account_request_passes_an_admitting_door() {
    let account = account_sources();
    let hosted = hosted_sources();
    assert!(!account.contains("Request::new"), "no hand-built request");
    assert!(!account.contains(".send(&"), "no raw send");
    assert!(
        !account.contains("send_notices"),
        "the notices file goes through Notices::fetch, never raw"
    );
    assert!(!account.contains("for_vault"), "never the worker's door");
    for (at, _) in account.match_indices("Notices::") {
        let rest = &account[at + "Notices::".len()..];
        assert!(
            rest.starts_with("new(") || rest.starts_with("fetch("),
            "Notices:: is only new and fetch"
        );
    }
    let mut names: Vec<&str> = account
        .match_indices("hosted::")
        .filter_map(|(at, _)| {
            let rest = &account[at + "hosted::".len()..];
            let end = rest.find('(')?;
            let name = &rest[..end];
            name.bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'_')
                .then_some(name)
        })
        .collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(
        names,
        [
            "account_delete",
            "account_stamped",
            "billing",
            "challenge",
            "challenge_poll",
            "device_delete",
            "device_patch",
            "devices",
            "meta",
            "params",
            "password",
            "portal",
            "publish_assertion",
            "recover_begin",
            "recover_finish",
            "recovery",
            "redeem",
            "signin",
            "signout",
            "signup",
            "vault_delete",
        ]
    );
    for name in names {
        let body = body_of(&hosted, name);
        assert!(!body.contains(".send("), "{name} sends raw");
        assert!(
            body.contains(".call(") || body.contains(".call_at("),
            "{name} passes Http::call"
        );
    }
}

#[test]
fn the_lane_never_unbinds_retires_or_removes() {
    let account = account_sources();
    for banned in ["store::unbind", "retire_vault", "remove_dir", "remove_file"] {
        assert!(!account.contains(banned), "the lane never names {banned}");
    }
}

#[test]
fn the_worker_never_writes_the_pointer() {
    let worker = worker_sources();
    assert_eq!(
        worker.match_indices("write_current").count(),
        1,
        "one pointer write in the worker"
    );
    let at = worker.find("write_current").expect("the one write");
    let head = &worker[..at];
    let decl = head.rfind("pub fn ").expect("a function holds it");
    let line: String = head[decl..].chars().take_while(|c| *c != '\n').collect();
    assert!(
        line.starts_with("pub fn signed_in"),
        "the sign-in call writes it: {line}"
    );
    for writer in ["note_delete_on", "clear_current"] {
        assert!(!worker.contains(writer), "the worker never names {writer}");
    }
}

#[test]
fn the_lane_takes_no_app_history_or_project_lock() {
    let account = account_sources();
    assert!(!account.contains("AppState"), "no app lock");
    assert!(!account.contains("core::project"), "no project lock");
    let code: Vec<&str> = account
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect();
    assert!(
        !code.iter().any(|line| {
            let fields_out = line.replace("history:", "");
            fields_out.contains("History") || fields_out.contains("history")
        }),
        "no history lock"
    );
    for (i, line) in account.lines().enumerate() {
        if line.contains("Shared") && !line.contains("SharedGovernor") {
            panic!("no shared project handle (line {}): {line}", i + 1);
        }
        let has_project_handle = line
            .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .any(|name| {
                name.contains("Project")
                    && !matches!(
                        name,
                        "ProjectFs" | "KProjectScan" | "ProjectReader" | "ProjectLookup"
                    )
            });
        if has_project_handle {
            panic!("no project handle (line {}): {line}", i + 1);
        }
    }
}

#[test]
fn a_discovery_that_finishes_after_close_drops_its_reply() {
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, book, _) = w::book("Kitab");
    let open = open_book(&book);
    {
        let mut seen = rig.host.seen.lock().unwrap();
        seen.found = Some((open.project_id.clone(), RPID.into(), "Kitab".into()));
        seen.finish_discovery = Some(Box::new(move || book.close().unwrap()));
    }
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: Some("first".into()),
        key: store::root_key(&root),
        book: Some(open),
    });
    assert!(rig.host.wait_snapshot(|s| s.enable_done == 1));
    let snapshot = rig.host.snapshot();
    assert_eq!(snapshot.enable_request.as_deref(), Some("first"));
    assert!(
        matches!(snapshot.enable, SyncEnable::Failed { error } if error.kind == ErrorKind::NoProject)
    );
    assert!(snapshot.ask.is_none());
    assert!(binding_on_disk(&rig.host, &root).is_none());

    let reopened = Project::open(&root).unwrap();
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: Some("second".into()),
        key: store::root_key(&root),
        book: Some(open_book(&reopened)),
    });
    assert!(rig.host.wait_snapshot(|s| s.enable_done == 2));
    let snapshot = rig.host.snapshot();
    assert_eq!(snapshot.enable_request.as_deref(), Some("second"));
    assert_eq!(snapshot.enable, SyncEnable::Idle);
    assert!(matches!(snapshot.ask, Some(SyncAsk::JoinExisting { .. })));
    rig.host.slot.shutdown();
}

fn standing_join_id(snapshot: &kalem_core::sync_model::SyncSnapshot) -> SyncAskId {
    let Some(SyncAsk::JoinExisting { id, .. }) = &snapshot.ask else {
        panic!("standing discovery question");
    };
    id.clone()
}

fn discovery_handle(id: &SyncAskId) -> &str {
    let SyncAskId::JoinExisting { handle, .. } = id else {
        unreachable!()
    };
    handle
}

#[test]
fn closing_a_book_clears_its_join_ask_and_refuses_the_answer() {
    use super::worker::AnswerSubmission;
    use kalem_core::sync_model::{SyncAnswerDone, SyncAnswerResult};

    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, book, _) = w::book("Kitab");
    rig.host.seen.lock().unwrap().found = Some((project_id(&book), RPID.into(), "Kitab".into()));
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root),
        book: Some(open_book(&book)),
    });
    assert!(
        rig.host
            .wait_snapshot(|s| matches!(s.ask, Some(SyncAsk::JoinExisting { question: 1, .. })))
    );
    let snapshot = rig.host.snapshot();
    let shared = book.shared();
    assert!(handle.drain(&shared), "close a join that owns no driver");
    assert!(shared.is_open());
    handle.send(Msg::Answer(AnswerSubmission {
        id: standing_join_id(&snapshot),
        choice: SyncChoice::Join,
        worker_session: snapshot.worker_session,
        question: 1,
        submission: 1,
        shared: Some(shared),
    }));
    assert!(rig.host.wait_snapshot(|s| s.answer_done.is_some()));
    let answered = rig.host.snapshot();
    assert_eq!(
        answered.answer_done,
        Some(SyncAnswerDone {
            question: 1,
            submission: 1,
            result: SyncAnswerResult::RefusedStale,
        })
    );
    assert!(answered.ask.is_none());
    book.close().unwrap();
    assert!(binding_on_disk(&rig.host, &root).is_none());
    rig.host.slot.shutdown();
}

fn normalize_discovery_id(id: &mut SyncAskId, number: u32) {
    let SyncAskId::JoinExisting {
        handle,
        worker_session,
        ..
    } = id
    else {
        unreachable!()
    };
    *worker_session = Some(1);
    *handle = format!("discovery-1-{number}");
}

#[test]
fn numbered_join_answer_transcript() {
    use super::worker::AnswerSubmission;
    use kalem_core::sync_model::{SyncAnswerDone, SyncAnswerResult};
    use serde_json::json;

    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_a, root_a, a, _) = w::book("Kitab");
    let (_b, root_b, b, _) = w::book("Kitab");
    let discover = |root: &Path, book: &Project| {
        rig.host.seen.lock().unwrap().found = Some((project_id(book), RPID.into(), "Kitab".into()));
        handle.send(Msg::Enable {
            fresh_binding: false,
            allow_upload: true,
            request: None,
            key: store::root_key(root),
            book: Some(open_book(book)),
        });
    };
    let ask_is = |number| move |s: &kalem_core::sync_model::SyncSnapshot| matches!(s.ask, Some(SyncAsk::JoinExisting { question, .. }) if question == number);
    discover(&root_a, &a);
    assert!(rig.host.wait_snapshot(ask_is(1)));
    let first = standing_join_id(&rig.host.snapshot());
    handle.answer_join_for_test(a.shared(), SyncChoice::Cancel, 99);
    assert!(rig.host.wait_snapshot(|s| s.ask.is_none()));
    discover(&root_b, &b);
    assert!(rig.host.wait_snapshot(ask_is(2)));
    let snapshot = rig.host.snapshot();
    let session = snapshot.worker_session;
    let second = standing_join_id(&snapshot);
    assert_ne!(discovery_handle(&first), discovery_handle(&second));
    let mut rows = Vec::new();
    for (question, submission, choice, result) in [
        (1, 1, SyncChoice::Join, SyncAnswerResult::RefusedStale),
        (2, 2, SyncChoice::Join, SyncAnswerResult::RefusedStale),
        (2, 3, SyncChoice::UseThis, SyncAnswerResult::RefusedOther),
        (2, 4, SyncChoice::Cancel, SyncAnswerResult::Accepted),
        (2, 5, SyncChoice::Join, SyncAnswerResult::RefusedStale),
    ] {
        let (id, number) = if submission <= 2 {
            (&first, 1)
        } else {
            (&second, 2)
        };
        let mut fixture_id = id.clone();
        normalize_discovery_id(&mut fixture_id, number);
        let args = json!({ "id": fixture_id, "choice": choice, "workerSession": 1, "question": question, "submission": submission });
        handle.send(Msg::Answer(AnswerSubmission {
            id: id.clone(),
            choice,
            worker_session: session,
            question,
            submission,
            shared: Some(b.shared()),
        }));
        assert!(rig.host.wait_snapshot(|s| s.answer_done
            == Some(SyncAnswerDone {
                question,
                submission,
                result
            })));
        let mut snapshot = rig.host.snapshot();
        if let Some(SyncAsk::JoinExisting { id, project_id, .. }) = &mut snapshot.ask {
            normalize_discovery_id(id, 2);
            *project_id = "open-project".into();
        }
        assert_eq!(snapshot.ask.is_some(), submission < 4);
        rows.push(json!({"args": args, "reply": null, "snapshot": {
            "answer_done": snapshot.answer_done, "ask": snapshot.ask, "worker_session": 1,
        }}));
    }
    assert!(binding_on_disk(&rig.host, &root_a).is_none());
    assert!(binding_on_disk(&rig.host, &root_b).is_none());
    discover(&root_b, &b);
    assert!(rig.host.wait_snapshot(ask_is(3)));
    w::sign_in(&handle, "other-account");
    assert!(
        rig.host.wait_snapshot(|s| s.ask.is_none()),
        "account change clears discovery"
    );
    rig.host.slot.shutdown();

    let path = kalem_core::workspace_root().join("src/dev/sync-transcripts/numbered-join.json");
    if std::env::var("KALEM_SYNC_FIXTURES_WRITE").as_deref() == Ok("1") {
        std::fs::write(path, serde_json::to_string_pretty(&rows).unwrap() + "\n").unwrap();
    } else {
        let actual: Vec<serde_json::Value> =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(actual, rows);
    }
}

#[cfg(unix)]
#[test]
fn provisional_download_refuses_a_live_or_closing_driver_at_the_destination_root() {
    use kalem_core::sync_model::SyncHint;
    use std::sync::mpsc;
    use std::time::Instant;

    for closing in [false, true] {
        let rig = w::rig(RigOpts::default());
        let (tmp, root, mut live, id) = w::book("Live");
        let (_source_tmp, source, remote, _) = w::book("Remote");
        let live_rpid = "bbbbbbbbbbbbbbbbbbbbbbbbbb";
        let remote_project_id = project_id(&remote);
        remote.close().unwrap();
        w::push_from(&source, &rig.remote_dir);
        let fs = &kalem_core::fs::StdFs;
        let binding = Binding {
            rpid: live_rpid.into(),
            project_id: project_id(&live),
            off: false,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        };
        store::bind(
            fs,
            &rig.host.paths,
            ACCOUNT,
            &store::root_key(&root),
            binding,
        )
        .unwrap();
        let handle = rig.host.start();
        w::sign_in(&handle, ACCOUNT);
        handle.send(open_msg(live.shared(), live_rpid, None));
        assert!(rig.host.wait_snapshot(settled));
        let bindings = rig.host.paths.bindings(ACCOUNT).unwrap();
        let before = std::fs::read(&bindings).unwrap();
        rig.host.seen.lock().unwrap().project_id = Some(remote_project_id);

        let entered = w::arm_gate(&rig.host);
        w::write_scene(
            &mut live,
            &id,
            "A local edit.
",
        );
        handle.send(Msg::Hint(SyncHint::SceneSwitch { node_id: id }));
        entered.recv_timeout(Duration::from_secs(5)).unwrap();
        let moved = tmp.path().join("moved");
        std::fs::rename(&root, &moved).unwrap();
        std::fs::create_dir(&root).unwrap();
        let (done, _heard) = mpsc::channel();
        if closing {
            handle.send(Msg::Close {
                shared: live.shared(),
                deadline: Instant::now() + Duration::from_secs(5),
                done,
            });
        }
        handle.send(Msg::FetchBook {
            book: Some((ACCOUNT.into(), RPID.into())),
            folder: root.to_string_lossy().into_owned(),
        });
        w::release_gate(&rig.host);
        assert!(
            rig.host.wait_snapshot(|s| !matches!(
                s.fetch,
                SyncFetch::Idle | SyncFetch::Fetching { .. }
            ))
        );
        assert!(
            matches!(rig.host.snapshot().fetch, SyncFetch::Failed { error, .. } if error.kind == ErrorKind::Busy),
            "destination claim while closing={closing}"
        );
        assert!(std::fs::read_dir(&root).unwrap().next().is_none());
        assert_eq!(std::fs::read(&bindings).unwrap(), before);
        assert!(!rig.host.paths.vault(ACCOUNT, RPID).unwrap().exists());
        rig.host.slot.shutdown();
    }
}

#[cfg(unix)]
#[test]
fn turning_sync_on_makes_no_vault_from_a_book_the_disk_cannot_settle() {
    use kalem_core::volatile_fs::VolatileFs;
    let rig = w::rig(RigOpts::default());
    let handle = rig.host.start();
    w::sign_in(&handle, ACCOUNT);
    let (_tmp, root, project, _id) = w::book("Kitab");
    drop(project);
    let fs = Arc::new(VolatileFs::new(&root));
    let dyn_fs: Arc<dyn kalem_core::fs::ProjectFs> = fs.clone();
    let project = Project::open_with(dyn_fs, &root).unwrap();
    *fs.plants.fail_sync_dir_at.lock().unwrap() = Some(root.clone());
    handle.send(Msg::Enable {
        fresh_binding: false,
        allow_upload: true,
        request: None,
        key: store::root_key(&root),
        book: Some(open_book(&project)),
    });
    assert!(
        rig.host
            .wait_snapshot(|s| matches!(&s.enable, SyncEnable::Failed { .. })),
        "the turn-on fails"
    );
    let calls = rig.host.seen.lock().unwrap().calls.clone();
    assert!(
        !calls.iter().any(|call| call.starts_with("mint")),
        "no vault was made: {calls:?}"
    );
    assert!(binding_on_disk(&rig.host, &root).is_none());
    rig.host.slot.shutdown();
}

#[test]
fn a_download_makes_its_folder_durable_before_saving_the_binding() {
    let p = pair();
    let one = p.one.start();
    let (_tmp, _root_x, px, _scene) = w::book("Kitab");
    let id = project_id(&px);
    w::open_and_settle_on(&one, &p.one, &px);
    let two = p.two.start();
    w::sign_in(&two, ACCOUNT);
    p.two.seen.lock().unwrap().project_id = Some(id);
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("unduhan");
    p.two.store_fs.events.lock().unwrap().clear();
    let handle = two.book_handle(ACCOUNT, RPID);
    two.send(Msg::FetchBook {
        book: two.book(&handle),
        folder: root.to_string_lossy().into_owned(),
    });
    assert!(
        p.two
            .wait_snapshot(|s| matches!(&s.fetch, SyncFetch::Ready { .. }))
    );
    let events = p.two.store_fs.events.lock().unwrap().clone();
    let bound = events
        .iter()
        .rposition(|(what, path)| *what == "rename" && path.ends_with("bindings.json"))
        .expect("the binding was saved");
    for dir in [root.clone(), home.path().to_path_buf()] {
        assert!(
            events[..bound]
                .iter()
                .any(|(what, path)| *what == "sync_dir" && *path == dir),
            "{} is flushed before the binding: {events:?}",
            dir.display()
        );
    }
    assert!(root.join("kalem.yaml").is_file());
    p.one.slot.shutdown();
    p.two.slot.shutdown();
}

#[test]
fn mobile_sources_do_not_bypass_the_exit_door() {
    let dir = kalem_core::workspace_root().join("src-tauri/src/mobile");
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        assert!(
            !source.contains("reqwest"),
            "{} must not import reqwest",
            path.display()
        );
        assert!(
            !source.contains("Request::new"),
            "{} must not build a request",
            path.display()
        );
        assert!(
            !source.contains(".send(&"),
            "{} must not send raw requests",
            path.display()
        );
    }
}
