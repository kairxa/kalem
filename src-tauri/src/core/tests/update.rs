use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, TimeZone, Utc};
use semver::Version;
use serde_json::Value;
use url::Url;

use crate::core::fs::StdFs;
use crate::core::update::{
    self, Engine, Flavour, Found, Source, UpdateDisabled, UpdateFailure, UpdateFile,
    UpdateSettingsPatch, UpdateState, UpdateStatus,
};

const CHANNEL: &str = "alpha";

fn contract() -> Value {
    serde_json::from_str(include_str!("../../../tests/fixtures/contract/update.json")).unwrap()
}

fn v(s: &str) -> Version {
    Version::parse(s).unwrap()
}

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 27, 12, 0, 0).unwrap()
}

#[test]
fn versions_by_precedence() {
    for row in contract()["versions"].as_array().unwrap() {
        let (cur, off) = (
            row["current"].as_str().unwrap(),
            row["offered"].as_str().unwrap(),
        );
        assert_eq!(
            update::is_newer(&v(cur), &v(off)),
            row["newer"].as_bool().unwrap(),
            "{cur} → {off}"
        );
    }
}

#[test]
fn the_network_gate() {
    let c = contract();
    let running = v(c["gate"]["running"].as_str().unwrap());
    let rows = c["gate"]["rows"].as_array().unwrap();
    assert!(rows.len() >= 14);
    for row in rows {
        let name = row["name"].as_str().unwrap();
        let file = UpdateFile {
            auto: row["auto"].as_bool().unwrap(),
            note_seen: row["note_seen"].as_bool().unwrap(),
            checked_at: row["checked_hours_ago"]
                .as_i64()
                .map(|h| t0() - Duration::hours(h)),
            last_found: row["last_found"].as_str().map(str::to_string),
            ..UpdateFile::default()
        };
        let disabled = match row["disabled"].as_str() {
            Some("profile") => Some(UpdateDisabled::Profile),
            Some("debug") => Some(UpdateDisabled::Debug),
            Some("platform") => Some(UpdateDisabled::Platform),
            _ => None,
        };
        let manual = row["manual"].as_bool().unwrap();
        assert_eq!(
            update::should_request(&file, disabled, manual, t0(), &running),
            row["request"].as_bool().unwrap(),
            "{name}"
        );
    }
}

#[test]
fn disabled_reasons() {
    use update::disabled_reason as d;
    assert_eq!(
        d(true, false, true),
        Some(UpdateDisabled::Profile),
        "any profile value"
    );
    assert_eq!(d(false, true, true), Some(UpdateDisabled::Debug));
    assert_eq!(d(false, false, false), Some(UpdateDisabled::Platform));
    assert_eq!(d(false, false, true), None);
}

#[test]
fn flavour_names_and_urls() {
    let c = contract();
    for row in c["flavour"].as_array().unwrap() {
        let url = Url::parse(row["url"].as_str().unwrap()).unwrap();
        let flavour = if row["flavour"] == "ai" {
            Flavour::Ai
        } else {
            Flavour::Plain
        };
        assert_eq!(
            update::name_ok(&url, flavour),
            row["name_ok"].as_bool().unwrap(),
            "{}",
            row["name"]
        );
    }
    for row in c["urls"].as_array().unwrap() {
        let url = Url::parse(row["url"].as_str().unwrap()).unwrap();
        let endpoint = Url::parse(row["endpoint"].as_str().unwrap()).unwrap();
        assert_eq!(
            update::url_ok(&url, &endpoint),
            row["ok"].as_bool().unwrap(),
            "{}",
            row["name"]
        );
    }
}

#[test]
fn the_shipped_endpoints_per_flavour() {
    let plain: Value = serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
    let ai: Value = serde_json::from_str(include_str!("../../../tauri.ai.conf.json")).unwrap();
    assert_eq!(
        plain["plugins"]["updater"]["endpoints"],
        serde_json::json!(["https://updates.kalem.ink/alpha.json"])
    );
    assert_eq!(
        ai["plugins"]["updater"]["endpoints"],
        serde_json::json!(["https://updates.kalem.ink/alpha-ai.json"])
    );
    assert_eq!(plain["plugins"]["updater"]["requireSignedVersion"], true);
    assert_eq!(CHANNEL, "alpha");
    for (endpoints, suffix) in [
        (
            &plain["plugins"]["updater"]["endpoints"],
            format!("/{CHANNEL}.json"),
        ),
        (
            &ai["plugins"]["updater"]["endpoints"],
            format!("/{CHANNEL}-ai.json"),
        ),
    ] {
        assert!(
            endpoints[0].as_str().unwrap().ends_with(&suffix),
            "{endpoints}"
        );
    }
}

#[test]
fn versions_agree() {
    let pkg: Value = serde_json::from_str(include_str!("../../../../package.json")).unwrap();
    let conf: Value = serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
    let cargo = env!("CARGO_PKG_VERSION");
    assert_eq!(pkg["version"], cargo);
    assert_eq!(conf["version"], cargo);
    assert!(Version::parse(cargo).is_ok());
}

#[test]
fn signed_file_reads_the_trusted_comment() {
    let sig = std::fs::read_to_string(
        "tests/fixtures/update/blobs/ai-a2/kalem-ai_0.1.0-alpha.2_x64-setup.exe.sig",
    )
    .unwrap();
    assert_eq!(
        update::signed_file(&sig).as_deref(),
        Some("kalem-ai_0.1.0-alpha.2_x64-setup.exe")
    );
    assert_eq!(update::signed_file("not base64 !"), None);
}

#[test]
fn notes_are_cut() {
    let long = "ä".repeat(5000);
    assert_eq!(update::cut_notes(&long).chars().count(), update::NOTES_MAX);
    assert_eq!(update::cut_notes("short"), "short");
}

#[test]
fn the_file_round_trips_and_a_corrupt_one_reads_as_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let fs = StdFs;
    let mut f = UpdateFile::default();
    assert!(f.auto && !f.note_seen);
    f.note_seen = true;
    f.checked_at = Some(t0());
    f.extra.insert("later".into(), serde_json::json!(1));
    update::save(&fs, dir.path(), &f).unwrap();
    assert_eq!(update::load(&fs, dir.path()), f);
    std::fs::write(dir.path().join(update::FILE), b"{ not json").unwrap();
    assert_eq!(update::load(&fs, dir.path()), UpdateFile::default());
}

struct Fake {
    checks: AtomicUsize,
    downloads: AtomicUsize,
    found: Mutex<Option<Found>>,
    check_fails: Mutex<Option<UpdateFailure>>,
    bytes: Mutex<Result<Vec<u8>, UpdateFailure>>,
    gate: Arc<AtomicBool>,
    check_gate: Arc<AtomicBool>,
    endpoint: Url,
}

impl Fake {
    fn new() -> Arc<Fake> {
        Arc::new(Fake {
            checks: AtomicUsize::new(0),
            downloads: AtomicUsize::new(0),
            found: Mutex::new(None),
            check_fails: Mutex::new(None),
            bytes: Mutex::new(Ok(b"setup".to_vec())),
            gate: Arc::new(AtomicBool::new(true)),
            check_gate: Arc::new(AtomicBool::new(true)),
            endpoint: Url::parse(&format!("https://updates.kalem.ink/{CHANNEL}.json")).unwrap(),
        })
    }
    fn offer(&self, version: &str, name: &str, sig_case: &str) {
        let sig = std::fs::read_to_string(format!(
            "tests/fixtures/update/blobs/{sig_case}/{}.sig",
            sig_case_name(sig_case)
        ))
        .unwrap();
        *self.found.lock().unwrap() = Some(Found {
            version: v(version),
            notes: Some("New in this one.".into()),
            pub_date: None,
            url: Url::parse(&format!("https://dl.kalem.ink/{CHANNEL}/{version}/{name}")).unwrap(),
            signature: sig,
        });
    }
}

fn sig_case_name(case: &str) -> &'static str {
    match case {
        "ai-a2" => "kalem-ai_0.1.0-alpha.2_x64-setup.exe",
        "plain-a1" => "kalem_0.1.0-alpha.1_x64-setup.exe",
        _ => "kalem_0.1.0-alpha.2_x64-setup.exe",
    }
}

impl Source for Fake {
    fn check(&self, _running: &Version) -> Result<Option<Found>, UpdateFailure> {
        self.checks.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(30));
        while !self.check_gate.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if let Some(f) = *self.check_fails.lock().unwrap() {
            return Err(f);
        }
        Ok(self.found.lock().unwrap().clone())
    }
    fn download(
        &self,
        _found: &Found,
        progress: &mut dyn FnMut(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, UpdateFailure> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        progress(1, Some(5));
        while !self.gate.load(Ordering::SeqCst) {
            if cancel.load(Ordering::SeqCst) {
                return Err(UpdateFailure::Download);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        progress(5, Some(5));
        self.bytes.lock().unwrap().clone()
    }
    fn endpoint(&self) -> Url {
        self.endpoint.clone()
    }
}

struct World {
    engine: Arc<Engine>,
    events: Arc<Mutex<Vec<UpdateStatus>>>,
    _dir: tempfile::TempDir,
}

fn world(
    running: &str,
    flavour: Flavour,
    file: UpdateFile,
    disabled: Option<UpdateDisabled>,
) -> World {
    let dir = tempfile::tempdir().unwrap();
    update::save(&StdFs, dir.path(), &file).unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = events.clone();
    let engine = Engine::new(
        Arc::new(StdFs),
        dir.path().to_path_buf(),
        v(running),
        flavour,
        disabled,
        Box::new(t0),
        Box::new(move |s: &UpdateStatus| sink_events.lock().unwrap().push(s.clone())),
    );
    World {
        engine,
        events,
        _dir: dir,
    }
}

fn seen() -> UpdateFile {
    UpdateFile {
        note_seen: true,
        ..UpdateFile::default()
    }
}

fn settle(e: &Engine) -> UpdateStatus {
    for _ in 0..400 {
        let s = e.status();
        if !matches!(s.state, UpdateState::Downloading | UpdateState::Checking) {
            return s;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    e.status()
}

#[test]
fn auto_off_makes_no_request_at_any_time_only_check_now_does() {
    let w = world(
        "0.1.0-alpha.1",
        Flavour::Plain,
        UpdateFile {
            auto: false,
            ..seen()
        },
        None,
    );
    let src = Fake::new();
    for _ in 0..3 {
        w.engine.check(src.clone(), false);
    }
    assert_eq!(src.checks.load(Ordering::SeqCst), 0);
    w.engine.check(src.clone(), true);
    assert_eq!(src.checks.load(Ordering::SeqCst), 1);
}

#[test]
fn disabled_answers_without_a_request_even_on_check_now() {
    let w = world(
        "0.1.0-alpha.1",
        Flavour::Plain,
        seen(),
        Some(UpdateDisabled::Profile),
    );
    let src = Fake::new();
    let s = w.engine.check(src.clone(), true);
    assert_eq!(s.state, UpdateState::Disabled);
    assert_eq!(s.disabled, Some(UpdateDisabled::Profile));
    assert_eq!(src.checks.load(Ordering::SeqCst), 0);
}

#[test]
fn up_to_date_sets_checked_at_and_the_next_automatic_call_waits_a_day() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    let s = w.engine.check(src.clone(), false);
    assert_eq!(s.state, UpdateState::None);
    assert_eq!(s.checked_at.as_deref(), Some(t0().to_rfc3339().as_str()));
    w.engine.check(src.clone(), false);
    assert_eq!(
        src.checks.load(Ordering::SeqCst),
        1,
        "within 24 h: no request"
    );
}

#[test]
fn offline_doesnt_move_checked_at() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    *src.check_fails.lock().unwrap() = Some(UpdateFailure::Offline);
    let s = w.engine.check(src.clone(), true);
    assert_eq!(s.state, UpdateState::Failed);
    assert_eq!(s.failure, Some(UpdateFailure::Offline));
    assert_eq!(s.checked_at, None);
}

#[test]
fn two_concurrent_checks_make_one_request() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    let (e1, e2) = (w.engine.clone(), w.engine.clone());
    let (s1, s2) = (src.clone(), src.clone());
    let a = std::thread::spawn(move || e1.check(s1, true));
    let b = std::thread::spawn(move || e2.check(s2, true));
    a.join().unwrap();
    b.join().unwrap();
    assert_eq!(src.checks.load(Ordering::SeqCst), 1);
}

#[test]
fn an_offer_downloads_then_is_ready_with_notes_only_then() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    src.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "plain-a2",
    );
    let s = w.engine.check(src.clone(), false);
    assert_eq!(s.state, UpdateState::Downloading);
    assert_eq!(
        s.offer.as_ref().unwrap().notes,
        None,
        "no notes before the signature"
    );
    let s = settle(&w.engine);
    assert_eq!(s.state, UpdateState::Ready);
    assert_eq!(s.offer.unwrap().notes.as_deref(), Some("New in this one."));
    let states: Vec<_> = w.events.lock().unwrap().iter().map(|s| s.state).collect();
    assert!(states.starts_with(&[UpdateState::Checking, UpdateState::Downloading]));
    assert_eq!(states.last(), Some(&UpdateState::Ready));
}

#[test]
fn the_other_flavours_setup_is_refused_before_downloading() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    src.offer(
        "0.1.0-alpha.2",
        "kalem-ai_0.1.0-alpha.2_x64-setup.exe",
        "ai-a2",
    );
    let s = w.engine.check(src.clone(), true);
    assert_eq!(s.failure, Some(UpdateFailure::WrongFlavour));
    assert_eq!(
        src.downloads.load(Ordering::SeqCst),
        0,
        "no download request"
    );
}

#[test]
fn a_correctly_named_url_whose_signed_file_is_the_other_flavour_is_refused_after_download() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    src.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "ai-a2",
    );
    w.engine.check(src.clone(), true);
    let s = settle(&w.engine);
    assert_eq!(s.state, UpdateState::Failed);
    assert_eq!(s.failure, Some(UpdateFailure::WrongFlavour));
    assert!(w.engine.begin_install(None).is_none(), "nothing to install");
}

#[test]
fn the_ai_build_takes_only_the_ai_setup() {
    let w = world("0.1.0-alpha.1", Flavour::Ai, seen(), None);
    let src = Fake::new();
    src.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "plain-a2",
    );
    assert_eq!(
        w.engine.check(src.clone(), true).failure,
        Some(UpdateFailure::WrongFlavour)
    );
    let w = world("0.1.0-alpha.1", Flavour::Ai, seen(), None);
    let src = Fake::new();
    src.offer(
        "0.1.0-alpha.2",
        "kalem-ai_0.1.0-alpha.2_x64-setup.exe",
        "ai-a2",
    );
    w.engine.check(src.clone(), true);
    assert_eq!(settle(&w.engine).state, UpdateState::Ready);
}

#[test]
fn a_url_off_kalem_ink_is_a_bad_manifest_with_no_download() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    src.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "plain-a2",
    );
    src.found.lock().unwrap().as_mut().unwrap().url =
        Url::parse("https://example.com/kalem_0.1.0-alpha.2_x64-setup.exe").unwrap();
    let s = w.engine.check(src.clone(), true);
    assert_eq!(s.failure, Some(UpdateFailure::BadManifest));
    assert_eq!(src.downloads.load(Ordering::SeqCst), 0);
}

#[test]
fn auto_off_cancels_an_automatic_download_but_not_a_manual_one() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    src.gate.store(false, Ordering::SeqCst);
    src.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "plain-a2",
    );
    w.engine.check(src.clone(), false);
    w.engine.set_settings(UpdateSettingsPatch {
        auto: Some(false),
        note_seen: None,
    });
    assert_eq!(settle(&w.engine).state, UpdateState::Idle);

    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    src.gate.store(false, Ordering::SeqCst);
    src.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "plain-a2",
    );
    w.engine.check(src.clone(), true);
    w.engine.set_settings(UpdateSettingsPatch {
        auto: Some(false),
        note_seen: None,
    });
    src.gate.store(true, Ordering::SeqCst);
    assert_eq!(
        settle(&w.engine).state,
        UpdateState::Ready,
        "manual work runs on"
    );
}

#[test]
fn a_found_update_not_installed_is_asked_for_again_at_the_next_launch() {
    let dir = tempfile::tempdir().unwrap();
    let file = UpdateFile {
        last_found: Some("0.1.0-alpha.2".into()),
        checked_at: Some(t0() - Duration::hours(1)),
        ..seen()
    };
    update::save(&StdFs, dir.path(), &file).unwrap();
    let engine = Engine::new(
        Arc::new(StdFs),
        dir.path().to_path_buf(),
        v("0.1.0-alpha.1"),
        Flavour::Plain,
        None,
        Box::new(t0),
        Box::new(|_| {}),
    );
    let src = Fake::new();
    engine.check(src.clone(), false);
    assert_eq!(src.checks.load(Ordering::SeqCst), 1);
}

#[test]
fn install_records_the_one_shot_and_a_failure_before_the_hook_removes_it() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    assert!(
        w.engine.begin_install(Some("/p".into())).is_none(),
        "not ready: nothing"
    );
    let src = Fake::new();
    src.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "plain-a2",
    );
    w.engine.check(src.clone(), true);
    settle(&w.engine);
    let (to, bytes) = w
        .engine
        .begin_install(Some("/projects/novel".into()))
        .unwrap();
    assert_eq!(
        (to.as_str(), bytes.as_slice()),
        ("0.1.0-alpha.2", b"setup".as_slice())
    );
    assert_eq!(w.engine.status().state, UpdateState::Installing);
    let s = w.engine.install_failed();
    assert_eq!(
        (s.state, s.failure),
        (UpdateState::Ready, Some(UpdateFailure::Install)),
        "review fix: the update stays ready, so Restart can be tried again"
    );
    assert_eq!(w.engine.take_restart(), None, "the one-shot is gone");
    assert!(
        w.engine.begin_install(None).is_some(),
        "Restart works again"
    );
}

#[test]
fn the_restart_one_shot_is_returned_once() {
    let dir = tempfile::tempdir().unwrap();
    let file = UpdateFile {
        restart: Some(update::RestartNote {
            from: "0.1.0-alpha.1".into(),
            to: "0.1.0-alpha.2".into(),
            reopen: Some("/projects/novel".into()),
        }),
        ..seen()
    };
    update::save(&StdFs, dir.path(), &file).unwrap();
    let mk = || {
        Engine::new(
            Arc::new(StdFs),
            dir.path().to_path_buf(),
            v("0.1.0-alpha.2"),
            Flavour::Plain,
            None,
            Box::new(t0),
            Box::new(|_| {}),
        )
    };
    let e = mk();
    let r = e.take_restart().unwrap();
    assert!(r.ok);
    assert_eq!(r.reopen.as_deref(), Some("/projects/novel"));
    assert_eq!(e.take_restart(), None);
    assert_eq!(mk().take_restart(), None, "gone from the file too");
}

#[test]
fn channel_and_flavour_in_the_status() {
    let w = world("0.1.0-alpha.3", Flavour::Ai, seen(), None);
    let s = w.engine.status();
    assert_eq!(s.channel, update::UpdateChannel::Alpha);
    assert_eq!(s.flavour, Flavour::Ai);
    assert_eq!(s.state, UpdateState::Idle);
    let w = world("0.1.0", Flavour::Plain, seen(), None);
    assert_eq!(w.engine.status().channel, update::UpdateChannel::Stable);
}

#[test]
fn every_failure_has_a_word_and_offline_alone_never_reached_the_server() {
    for f in UpdateFailure::ALL {
        assert!(!update::failure_word(f).is_empty());
    }
    assert!(!UpdateFailure::Offline.reached_server());
    assert!(UpdateFailure::Server.reached_server());
}

#[test]
fn old_update_folders_are_pruned_and_others_left_alone() {
    let temp = tempfile::tempdir().unwrap();
    for d in [
        "Kalem-0.1.0-alpha.1-updater-abc123",
        "Kalem Update Test-0.0.1-updatetest.2-updater-x",
        "Kalem-notes",
        "other-updater-1",
    ] {
        std::fs::create_dir(temp.path().join(d)).unwrap();
        std::fs::write(temp.path().join(d).join("f"), b"x").unwrap();
    }
    assert_eq!(
        update::prune_temp(temp.path(), "Kalem", std::time::Duration::from_secs(3600)),
        0
    );
    assert_eq!(
        update::prune_temp(temp.path(), "Kalem", std::time::Duration::ZERO),
        1
    );
    assert!(
        !temp
            .path()
            .join("Kalem-0.1.0-alpha.1-updater-abc123")
            .exists()
    );
    for kept in [
        "Kalem Update Test-0.0.1-updatetest.2-updater-x",
        "Kalem-notes",
        "other-updater-1",
    ] {
        assert!(temp.path().join(kept).exists(), "{kept}");
    }
}

#[test]
fn auto_turned_off_during_the_manifest_step_downloads_nothing_but_check_now_does() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    src.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "plain-a2",
    );
    src.check_gate.store(false, Ordering::SeqCst);
    let (e, s2) = (w.engine.clone(), src.clone());
    let auto = std::thread::spawn(move || e.check(s2, false));
    while src.checks.load(Ordering::SeqCst) == 0 {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    w.engine.set_settings(UpdateSettingsPatch {
        auto: Some(false),
        note_seen: None,
    });
    src.check_gate.store(true, Ordering::SeqCst);
    let s = auto.join().unwrap();
    assert_eq!(s.state, UpdateState::Idle);
    assert_eq!(src.downloads.load(Ordering::SeqCst), 0, "no setup request");
    w.engine.check(src.clone(), true);
    assert_eq!(settle(&w.engine).state, UpdateState::Ready);
}

#[test]
fn a_failed_download_waits_for_the_daily_check_not_every_hour() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    src.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "plain-a2",
    );
    *src.bytes.lock().unwrap() = Err(UpdateFailure::BadSignature);
    w.engine.check(src.clone(), false);
    assert_eq!(settle(&w.engine).failure, Some(UpdateFailure::BadSignature));
    w.engine.check(src.clone(), false);
    assert_eq!(src.checks.load(Ordering::SeqCst), 1);
    assert_eq!(src.downloads.load(Ordering::SeqCst), 1);
}

fn steps<'a>(
    log: &'a Mutex<Vec<String>>,
    dir: &'a std::path::Path,
    run: Result<(), ()>,
    hook: bool,
) -> update::InstallSteps<'a> {
    update::InstallSteps {
        close: Box::new(move || {
            let f = update::load(&StdFs, dir);
            let reopen = f.restart.and_then(|r| r.reopen).unwrap_or_default();
            log.lock()
                .unwrap()
                .push(format!("close (one-shot: {reopen})"));
        }),
        save: Box::new(move || log.lock().unwrap().push("save".into())),
        run: Box::new(move |bytes| {
            log.lock()
                .unwrap()
                .push(format!("run {}", String::from_utf8_lossy(&bytes)));
            run
        }),
        hook_ran: Box::new(move || hook),
    }
}

fn ready_world() -> (World, Arc<Fake>) {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    src.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "plain-a2",
    );
    w.engine.check(src.clone(), true);
    assert_eq!(settle(&w.engine).state, UpdateState::Ready);
    (w, src)
}

#[test]
fn install_refuses_unless_ready_and_while_busy() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let log = Mutex::new(Vec::new());
    let dir = w._dir.path().to_path_buf();
    assert_eq!(
        update::install_sequence(&w.engine, None, false, steps(&log, &dir, Ok(()), false)),
        Err(update::InstallRefusal::NotReady)
    );
    let (w, _src) = ready_world();
    let dir = w._dir.path().to_path_buf();
    assert_eq!(
        update::install_sequence(&w.engine, None, true, steps(&log, &dir, Ok(()), false)),
        Err(update::InstallRefusal::Busy)
    );
    assert!(log.lock().unwrap().is_empty(), "nothing ran");
    assert_eq!(w.engine.status().state, UpdateState::Ready);
}

#[test]
fn install_writes_the_one_shot_then_closes_then_saves_then_runs() {
    let (w, _src) = ready_world();
    let log = Mutex::new(Vec::new());
    let dir = w._dir.path().to_path_buf();
    let out = update::install_sequence(
        &w.engine,
        Some("/projects/novel".into()),
        false,
        steps(&log, &dir, Ok(()), false),
    );
    assert_eq!(out, Ok(update::InstallOutcome::Started));
    assert_eq!(
        *log.lock().unwrap(),
        ["close (one-shot: /projects/novel)", "save", "run setup"]
    );
}

#[test]
fn a_failed_installer_before_the_hook_keeps_the_update_and_drops_the_one_shot_after_it_restarts() {
    let (w, _src) = ready_world();
    let log = Mutex::new(Vec::new());
    let dir = w._dir.path().to_path_buf();
    match update::install_sequence(
        &w.engine,
        Some("/p".into()),
        false,
        steps(&log, &dir, Err(()), false),
    ) {
        Ok(update::InstallOutcome::FailedBeforeHook(s)) => {
            assert_eq!(
                (s.state, s.failure),
                (UpdateState::Ready, Some(UpdateFailure::Install))
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(w.engine.take_restart(), None, "the one-shot is gone");

    let (w, _src) = ready_world();
    let dir = w._dir.path().to_path_buf();
    assert_eq!(
        update::install_sequence(
            &w.engine,
            Some("/p".into()),
            false,
            steps(&log, &dir, Err(()), true)
        ),
        Ok(update::InstallOutcome::FailedAfterHook)
    );
    let r = w
        .engine
        .take_restart()
        .expect("the one-shot is kept for the restart");
    assert!(!r.ok, "the running version isn't the new one");
}

struct Ticker {
    inner: Arc<Fake>,
    now_ms: Arc<std::sync::atomic::AtomicI64>,
}

impl Source for Ticker {
    fn check(&self, running: &Version) -> Result<Option<Found>, UpdateFailure> {
        self.inner.check(running)
    }
    fn download(
        &self,
        _found: &Found,
        progress: &mut dyn FnMut(u64, Option<u64>),
        _cancel: &AtomicBool,
    ) -> Result<Vec<u8>, UpdateFailure> {
        for step in 1..=20u64 {
            progress(step, Some(20));
            self.now_ms.fetch_add(50, Ordering::SeqCst);
        }
        Ok(b"setup".to_vec())
    }
    fn endpoint(&self) -> Url {
        self.inner.endpoint()
    }
}

#[test]
fn progress_events_are_throttled_to_four_a_second_of_the_clock() {
    let now_ms = Arc::new(std::sync::atomic::AtomicI64::new(0));
    let clock_ms = now_ms.clone();
    let events = Arc::new(Mutex::new(Vec::<UpdateStatus>::new()));
    let sink = events.clone();
    let dir = tempfile::tempdir().unwrap();
    update::save(&StdFs, dir.path(), &seen()).unwrap();
    let engine = Engine::new(
        Arc::new(StdFs),
        dir.path().to_path_buf(),
        v("0.1.0-alpha.1"),
        Flavour::Plain,
        None,
        Box::new(move || t0() + Duration::milliseconds(clock_ms.load(Ordering::SeqCst))),
        Box::new(move |s: &UpdateStatus| sink.lock().unwrap().push(s.clone())),
    );
    let inner = Fake::new();
    inner.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "plain-a2",
    );
    engine.check(Arc::new(Ticker { inner, now_ms }), true);
    assert_eq!(settle(&engine).state, UpdateState::Ready);
    let progress_events = events
        .lock()
        .unwrap()
        .iter()
        .filter(|s| {
            s.state == UpdateState::Downloading && s.progress.is_some_and(|p| p.downloaded > 0)
        })
        .count();
    assert_eq!(progress_events, 4);
}

#[test]
fn no_status_or_event_holds_the_url_or_the_signature() {
    let w = world("0.1.0-alpha.1", Flavour::Plain, seen(), None);
    let src = Fake::new();
    src.offer(
        "0.1.0-alpha.2",
        "kalem_0.1.0-alpha.2_x64-setup.exe",
        "plain-a2",
    );
    let signature = {
        let mut f = src.found.lock().unwrap();
        let f = f.as_mut().unwrap();
        f.url.set_query(Some("token=QUERYSECRET"));
        f.signature.clone()
    };
    w.engine.check(src.clone(), true);
    let last = settle(&w.engine);
    assert_eq!(last.state, UpdateState::Ready);
    let mut all = w.events.lock().unwrap().clone();
    all.push(last);
    let text = serde_json::to_string(&all).unwrap();
    for needle in ["QUERYSECRET", "https://", "dl.kalem.ink", &signature[..40]] {
        assert!(!text.contains(needle), "{needle} in a status");
    }
}

#[test]
fn no_update_log_line_formats_a_url_a_signature_or_a_path() {
    let files = [
        "src/core/update.rs",
        "src/update_source.rs",
        "src/commands/update.rs",
    ];
    let mut lines = 0;
    for f in files {
        let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(f))
            .unwrap();
        let mut rest = src.as_str();
        while let Some(i) = rest.find("log(") {
            let call = &rest[i..];
            let end = call.find(";").unwrap_or(call.len());
            let call = &call[..end];
            lines += 1;
            for bad in [
                "url",
                "signature",
                "reopen",
                "path",
                "dir",
                "root",
                "{e}",
                "{e:?}",
                ".body",
            ] {
                assert!(
                    !call.contains(bad),
                    "{f}: a log line formats `{bad}`: {call}"
                );
            }
            rest = &rest[i + 4..];
        }
    }
    assert!(
        lines >= 8,
        "found only {lines} log lines: the scan is broken"
    );
}
