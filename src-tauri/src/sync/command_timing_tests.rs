use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{Duration, Instant};

use git2::Oid;
use serde_json::{Value, json};
use tauri::{Manager, WebviewWindow, test::MockRuntime};

use crate::commands::{AppState, test_editor_handler};
use crate::core::git::checkpoint::CheckpointContext;
use crate::core::git::checkpoint_key::{CheckpointBinding, prepare_checkpoint_key};
use crate::core::model::{DocRead, NodeKind, WriteResult};
use crate::core::project::{HistoryConfig, Project, Shared};
use crate::sync::history_capture::reader::CaptureReader;
use crate::sync::keys::MemorySecrets;
use crate::sync::local::Waker;

mod storage;
pub(crate) mod waits;

const BUDGET: Duration = Duration::from_millis(100);
const P99_CAP: Duration = Duration::from_millis(30);
pub(crate) const REAL_DISK_RUNS: usize = 3;
const ENTER_TIMEOUT: Duration = Duration::from_secs(10);
const PAUSE_TIMEOUT: Duration = Duration::from_millis(500);
const MOST_SYNCED_PAUSE_TIMEOUT: Duration = Duration::from_secs(5);

fn pause_timeout(phase: Phase) -> Duration {
    match phase {
        Phase::MostSynced => MOST_SYNCED_PAUSE_TIMEOUT,
        _ => PAUSE_TIMEOUT,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Stage,
    Sign,
    Origin,
    Pack,
    Blob(usize),
    Wake,
    Rewrite,
    Off,
    Close,
    MostSynced,
}

struct Pause {
    phase: Phase,
    entered: SyncSender<()>,
    released: Receiver<()>,
}

thread_local! {
    static PAUSE: RefCell<Option<Pause>> = const { RefCell::new(None) };
    static P99S: RefCell<std::collections::BTreeMap<String, Vec<Duration>>> =
        const { RefCell::new(std::collections::BTreeMap::new()) };
}

pub(crate) const COMMAND_P99_SCENES: [&str; 5] = [
    "command timing commit staging",
    "command timing commit signing",
    "command timing origin tracking",
    "command timing full wake queue",
    "command timing blocked disk I/O",
];

pub(crate) fn judge_p99_medians(expected: &[&str]) -> Vec<String> {
    let mut failures = Vec::new();
    let recorded = P99S.take();
    for label in expected {
        if !recorded.contains_key(*label) {
            failures.push(format!(
                "{label}: no real-disk p99 recorded (fewer than 100 samples, or the scene did not run)"
            ));
        }
    }
    for label in recorded.keys() {
        if !expected.contains(&label.as_str()) {
            failures.push(format!("{label}: a real-disk scene no budget expects"));
        }
    }
    for (label, mut runs) in recorded {
        runs.sort_unstable();
        let median = runs[runs.len() / 2];
        println!(
            "{label} doc_write p99 per run: {} ms; median {:.3} ms (cap {} ms)",
            runs.iter()
                .map(|p99| format!("{:.3}", ms(*p99)))
                .collect::<Vec<_>>()
                .join(", "),
            ms(median),
            P99_CAP.as_millis()
        );
        if runs.len() != REAL_DISK_RUNS {
            failures.push(format!(
                "{label}: {} real-disk runs, expected {REAL_DISK_RUNS}",
                runs.len()
            ));
        }
        if median > P99_CAP {
            failures.push(format!(
                "{label} doc_write p99 median of {} runs exceeded 30 ms: {median:?} (runs {runs:?})",
                runs.len()
            ));
        }
    }
    failures
}

#[cfg_attr(
    not(unix),
    allow(dead_code, reason = "the model pins run on Unix only")
)]
pub(crate) fn during_phase<T: Send>(
    phase: Phase,
    during: impl FnOnce(),
    work: impl FnOnce() -> T + Send,
) -> T {
    std::thread::scope(|scope| {
        let (entered, ready) = mpsc::sync_channel(0);
        let (release, released) = mpsc::sync_channel(0);
        let worker = scope.spawn(move || {
            PAUSE.set(Some(Pause {
                phase,
                entered,
                released,
            }));
            let result = work();
            assert!(PAUSE.take().is_none(), "{phase:?} never entered");
            result
        });
        ready.recv_timeout(ENTER_TIMEOUT).unwrap();
        during();
        release.send(()).expect("the work waits at the phase");
        worker.join().unwrap()
    })
}

pub(crate) fn at_phase(phase: Phase) {
    let pause = PAUSE.with_borrow_mut(|armed| {
        armed
            .as_ref()
            .is_some_and(|pause| pause.phase == phase)
            .then(|| armed.take().unwrap())
    });
    if let Some(pause) = pause {
        pause.entered.send(()).unwrap();
        assert!(
            pause.released.recv_timeout(pause_timeout(phase)).is_ok(),
            "{phase:?} outlasted the overlap window"
        );
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Mode {
    Modeled,
    RealDisk,
}

impl Mode {
    fn samples(self, real_disk: usize) -> usize {
        match self {
            Self::Modeled => 8,
            Self::RealDisk => real_disk,
        }
    }

    fn runs(self) -> usize {
        match self {
            Self::Modeled => 1,
            Self::RealDisk => REAL_DISK_RUNS,
        }
    }

    fn dir(self) -> tempfile::TempDir {
        if matches!(self, Self::Modeled)
            && let Ok(dir) = tempfile::tempdir_in(Path::new("/dev/shm"))
        {
            return dir;
        }
        tempfile::tempdir().unwrap()
    }
}

struct Editor {
    app: tauri::App<MockRuntime>,
    webview: WebviewWindow<MockRuntime>,
    id: String,
}

#[derive(Default)]
pub(crate) struct Samples {
    pub(crate) read: Vec<Duration>,
    pub(crate) write: Vec<WriteSample>,
}

pub(crate) struct WriteSample {
    pub(crate) elapsed: Duration,
    pub(crate) breakdown: waits::Breakdown,
}

impl WriteSample {
    fn outside_flushes(&self) -> Duration {
        self.elapsed - self.breakdown.flush_time()
    }

    fn flush_share(&self) -> f64 {
        if self.elapsed.is_zero() {
            return 0.0;
        }
        100.0 * self.breakdown.flush_time().div_duration_f64(self.elapsed)
    }
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn p99_index(n: usize) -> usize {
    (n * 99).div_ceil(100) - 1
}

pub(crate) fn latency(label: &str, values: &mut [Duration]) -> Duration {
    values.sort_unstable();
    let p99 = values[p99_index(values.len())];
    let max = *values.last().unwrap();
    println!(
        "{label}: {} samples, p99 {:.3} ms, max {:.3} ms",
        values.len(),
        ms(p99),
        ms(max)
    );
    max
}

impl Samples {
    pub(crate) fn check(
        mut self,
        mode: Mode,
        label: &str,
        expected_samples: usize,
    ) -> Result<(), String> {
        assert_eq!(self.read.len(), expected_samples, "{label} overlap count");
        assert_eq!(self.write.len(), expected_samples, "{label} overlap count");
        let read = latency(&format!("{label} doc_read"), &mut self.read);
        self.write.sort_unstable_by_key(|sample| sample.elapsed);
        let p99 = &self.write[p99_index(self.write.len())];
        let max = self.write.last().unwrap();
        let outside = self
            .write
            .iter()
            .map(WriteSample::outside_flushes)
            .max()
            .unwrap();
        println!(
            "{label} doc_write: {} samples, p99 {:.3} ms ({:.1}% flush), max {:.3} ms ({:.1}% flush), non-flush max {:.3} ms",
            self.write.len(),
            ms(p99.elapsed),
            p99.flush_share(),
            ms(max.elapsed),
            max.flush_share(),
            ms(outside)
        );
        let breakdowns: Vec<_> = self.write.iter().map(|sample| sample.breakdown).collect();
        waits::report(&format!("{label} doc_write"), &breakdowns);
        waits::report_slowest(&format!("{label} doc_write"), max.breakdown);
        match mode {
            Mode::Modeled => assert!(
                read < BUDGET && max.elapsed < BUDGET,
                "{label} exceeded 100 ms"
            ),
            Mode::RealDisk => {
                if read > BUDGET {
                    return Err(format!("{label} doc_read exceeded 100 ms: {read:?}"));
                }
                if outside > BUDGET {
                    return Err(format!(
                        "{label} doc_write outside its flushes exceeded 100 ms: {outside:?}"
                    ));
                }
                if expected_samples >= 100 {
                    P99S.with_borrow_mut(|p99s| {
                        p99s.entry(label.to_owned()).or_default().push(p99.elapsed);
                    });
                }
            }
        }
        Ok(())
    }
}

impl Editor {
    fn open(mut project: Project) -> Self {
        let parent = project.binder_tree().unwrap().manuscript.id;
        let node = project
            .node_create(&parent, NodeKind::Doc, "Writer", None, None)
            .unwrap();
        let app = tauri::test::mock_builder()
            .invoke_handler(test_editor_handler())
            .manage(AppState::test_with_project(project))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let editor = Self {
            app,
            webview,
            id: node.id,
        };
        editor.invoke("doc_read", json!({"id": editor.id})).unwrap();
        editor
    }

    fn invoke(&self, command: &str, body: Value) -> Result<tauri::ipc::InvokeResponseBody, Value> {
        tauri::test::get_ipc_response(
            &self.webview,
            tauri::webview::InvokeRequest {
                cmd: command.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: if cfg!(any(windows, target_os = "android")) {
                    "http://tauri.localhost"
                } else {
                    "tauri://localhost"
                }
                .parse()
                .unwrap(),
                body: tauri::ipc::InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: tauri::test::INVOKE_KEY.into(),
            },
        )
    }

    fn sample(&self, samples: &mut Samples, closed: bool) {
        let read = json!({"id": self.id});
        let start = Instant::now();
        let response = self.invoke("doc_read", read);
        samples.read.push(start.elapsed());
        let hash = if closed {
            assert_eq!(response.unwrap_err()["kind"], "no_project");
            String::new()
        } else {
            response.unwrap().deserialize::<DocRead>().unwrap().hash
        };
        let write = json!({
            "id": self.id,
            "body": format!("Edited from {hash}.\n"),
            "baseHash": hash,
        });
        let (response, sample) = self.invoke_write(write);
        sample.breakdown.assert_flushes(
            usize::from(!closed),
            usize::from(!closed && cfg!(unix)),
            0,
        );
        samples.write.push(sample);
        if closed {
            assert_eq!(response.unwrap_err()["kind"], "no_project");
        } else {
            assert!(matches!(
                response.unwrap().deserialize::<WriteResult>().unwrap(),
                WriteResult::Written { .. }
            ));
        }
    }

    fn invoke_write(
        &self,
        write: Value,
    ) -> (Result<tauri::ipc::InvokeResponseBody, Value>, WriteSample) {
        let (send, receive) = mpsc::channel();
        let state = self.app.state::<AppState>();
        assert!(state.write_timing.lock().unwrap().replace(send).is_none());
        let start = Instant::now();
        let response = self.invoke("doc_write", write);
        let elapsed = start.elapsed();
        let breakdown = receive
            .try_recv()
            .expect("doc_write finished without its wait measurements");
        (response, WriteSample { elapsed, breakdown })
    }

    fn overlap<T: Send>(
        &self,
        phase: Phase,
        samples: &mut Samples,
        during: impl FnOnce(),
        work: impl FnOnce() -> T + Send,
    ) -> T {
        std::thread::scope(|scope| {
            let (entered, ready) = mpsc::sync_channel(0);
            let (release, released) = mpsc::sync_channel(0);
            let worker = scope.spawn(move || {
                PAUSE.set(Some(Pause {
                    phase,
                    entered,
                    released,
                }));
                let result = work();
                assert!(PAUSE.take().is_none(), "{phase:?} never entered");
                result
            });
            ready.recv_timeout(ENTER_TIMEOUT).unwrap();
            during();
            self.sample(samples, phase == Phase::Close);
            release
                .send(())
                .expect("both commands overlapped the named phase");
            worker.join().unwrap()
        })
    }
}

fn book(tmp: &tempfile::TempDir, name: &str) -> (Project, PathBuf) {
    let root = tmp.path().join(name);
    let mut project = Project::create(&root, "Command timing").unwrap();
    let mut history = HistoryConfig::new(tmp.path().join("repos"));
    history.worker = false;
    project.set_history(history);
    (project, root)
}

fn sign(project: &Project, wake: Option<Waker>) -> impl Fn() -> CheckpointContext + use<> {
    let shared = project.shared();
    shared.set_syncs_through_kalem(true);
    let binding = CheckpointBinding {
        account: "account".into(),
        rpid: "vault".into(),
        project_id: project.snapshot().unwrap().project.id,
        repository: shared.checkpoint_repository().unwrap(),
        interval: 1,
    };
    let secrets = MemorySecrets::new("command-path-timing");
    let signing = prepare_checkpoint_key(&secrets, &binding, None).unwrap();
    let reading = prepare_checkpoint_key(&secrets, &binding, Some(signing.id())).unwrap();
    let mut start = None;
    shared
        .install_checkpoint(&binding.repository, (), |tip| {
            start = tip;
            let mut context = CheckpointContext::at(binding.clone(), Some(signing), tip);
            if let Some(wake) = wake {
                context = context.with_waker(wake);
            }
            Ok(context)
        })
        .unwrap();
    move || CheckpointContext::at(binding.clone(), Some(reading.clone()), start)
}

fn snapshots(
    editor: &Editor,
    shared: &Shared,
    phase: Phase,
    verify: &CheckpointContext,
    label: &str,
    mode: Mode,
) -> Result<(), String> {
    let count = mode.samples(100);
    let mut samples = Samples::default();
    let repo = git2::Repository::open(shared.checkpoint_git_dir().unwrap()).unwrap();
    for _ in 0..count {
        let version = editor.overlap(
            phase,
            &mut samples,
            || {},
            || shared.history_snapshot(None).unwrap(),
        );
        let oid = Oid::from_str(&version.id).unwrap();
        verify
            .verify(&repo, &repo.find_commit(oid).unwrap())
            .unwrap();
    }
    samples.check(mode, label, count)
}

fn git_and_lifecycle(mode: Mode, failures: &mut Vec<String>) {
    let tmp = mode.dir();
    let (project, root) = book(&tmp, "git");
    let (wake, check_wake) = crate::sync::worker::timing_full_wake();
    let context = sign(&project, Some(wake));
    let shared = project.shared();
    let editor = Editor::open(project);
    for (phase, label) in [
        (Phase::Stage, "command timing commit staging"),
        (Phase::Sign, "command timing commit signing"),
        (Phase::Origin, "command timing origin tracking"),
        (Phase::Wake, "command timing full wake queue"),
    ] {
        failures.extend(snapshots(&editor, &shared, phase, &context(), label, mode).err());
    }
    check_wake();
    failures.extend(pack(&editor, &shared, &root, context(), mode).err());

    let mut samples = Samples::default();
    editor.overlap(
        Phase::Off,
        &mut samples,
        || {},
        || crate::sync::worker::timing_history_off(&shared, &root),
    );
    failures.extend(samples.check(mode, "command timing Off", 1).err());
    let state = editor.app.state::<AppState>();
    let mut samples = Samples::default();
    editor.overlap(Phase::Close, &mut samples, || {}, || state.close_project());
    failures.extend(samples.check(mode, "command timing close", 1).err());
}

fn pack(
    editor: &Editor,
    shared: &Shared,
    root: &Path,
    context: CheckpointContext,
    mode: Mode,
) -> Result<(), String> {
    let count = mode.samples(16);
    let bytes = b"immutable during a pack";
    std::fs::write(root.join("Archive.bin"), bytes).unwrap();
    let tip = Oid::from_str(&shared.history_snapshot(None).unwrap().id).unwrap();
    let git_dir = shared.checkpoint_git_dir().unwrap();
    let repo = git2::Repository::open(&git_dir).unwrap();
    let reader = CaptureReader::open(root, &git_dir, context.into()).unwrap();
    let mut samples = Samples::default();
    for turn in 0..count {
        for row in 0..crate::core::git::PACK_LOOSE_COUNT {
            repo.blob(format!("loose {turn} {row}").as_bytes()).unwrap();
        }
        editor.overlap(
            Phase::Pack,
            &mut samples,
            || {
                assert!(
                    reader
                        .publication_blob(tip, "Archive.bin", bytes.len() as u64)
                        .unwrap()
                        == bytes
                );
            },
            || shared.maintain(),
        );
        assert!(
            std::fs::read_dir(git_dir.join("objects/pack"))
                .unwrap()
                .any(|entry| entry
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "pack"))
        );
    }
    samples.check(
        mode,
        "command timing immutable reader during Git pack",
        count,
    )
}

fn run(mode: Mode) {
    let mut failures = Vec::new();
    for _ in 0..mode.runs() {
        git_and_lifecycle(mode, &mut failures);
        failures.extend(storage::run(mode).into_iter().filter_map(Result::err));
    }
    if matches!(mode, Mode::RealDisk) {
        failures.extend(judge_p99_medians(&COMMAND_P99_SCENES));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn ipc_save_flush_count() {
    let tmp = Mode::Modeled.dir();
    let (project, _) = book(&tmp, "save-count");
    let editor = Editor::open(project);
    for n in 0..3 {
        let read = editor
            .invoke("doc_read", json!({"id": editor.id}))
            .unwrap()
            .deserialize::<DocRead>()
            .unwrap();
        let (response, measured) = editor.invoke_write(json!({
            "id": editor.id, "body": format!("New save {n}\n"), "baseHash": read.hash,
        }));
        assert!(matches!(
            response.unwrap().deserialize::<WriteResult>().unwrap(),
            WriteResult::Written { .. }
        ));
        measured
            .breakdown
            .assert_flushes(1, usize::from(cfg!(unix)), 0);
    }
}

#[test]
fn stats_append_flush_count() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicI64, Ordering};

    let tmp = Mode::Modeled.dir();
    let (mut project, _) = book(&tmp, "stats-count");
    let now = Arc::new(AtomicI64::new(1_800_000_000));
    let clock = now.clone();
    project.set_clock(Arc::new(move || {
        chrono::DateTime::from_timestamp(clock.load(Ordering::Relaxed), 0)
            .unwrap()
            .fixed_offset()
    }));
    project.set_device("stats-pin");
    let parent = project.binder_tree().unwrap().manuscript.id;
    let node = project
        .node_create(&parent, NodeKind::Doc, "Stats", None, None)
        .unwrap();
    let before = project.doc_read(&node.id).unwrap();
    project
        .doc_write(&node.id, "One word.\n", &before.hash)
        .unwrap();
    let read = project.doc_read(&node.id).unwrap();
    now.fetch_add(60, Ordering::Relaxed);
    let (result, measured) =
        waits::capture(|| project.doc_write(&node.id, "Two more words.\n", &read.hash));
    assert!(matches!(result.unwrap(), WriteResult::Written { .. }));
    measured.assert_flushes(2, 2 * usize::from(cfg!(unix)), 0);
}

#[test]
#[ignore = "timing: modeled History contention through Tauri IPC"]
fn l3_command_path_modeled() {
    run(Mode::Modeled);
}

mod timing_tests {
    mod real_disk {
        #[test]
        #[ignore = "timing: serial real-disk History contention through Tauri IPC"]
        fn l3_command_path_real_disk() {
            super::super::run(super::super::Mode::RealDisk);
        }
    }
}

#[test]
fn real_disk_p99_is_judged_on_the_median_of_three_runs() {
    let record = |label: &str, runs: [u64; REAL_DISK_RUNS]| {
        P99S.with_borrow_mut(|p99s| {
            p99s.insert(label.to_owned(), runs.map(Duration::from_millis).to_vec());
        });
    };
    record("one stalled run", [60, 6, 5]);
    assert!(
        judge_p99_medians(&["one stalled run"]).is_empty(),
        "one stalled commit in one run is the disk's"
    );
    record("two slow runs", [40, 35, 5]);
    record("a quiet scene", [6, 5, 5]);
    let failures = judge_p99_medians(&["two slow runs", "a quiet scene"]);
    assert!(
        failures.len() == 1 && failures[0].contains("two slow runs"),
        "{failures:?}"
    );
    record("a short count", [6, 5, 5]);
    P99S.with_borrow_mut(|p99s| p99s.get_mut("a short count").unwrap().pop());
    assert_eq!(
        judge_p99_medians(&["a short count"]).len(),
        1,
        "every scene runs three times"
    );
    record("a quiet scene", [6, 5, 5]);
    let failures = judge_p99_medians(&["a quiet scene", "a scene that vanished"]);
    assert!(
        failures.len() == 1 && failures[0].contains("a scene that vanished"),
        "{failures:?}"
    );
    record("an unexpected scene", [6, 5, 5]);
    assert_eq!(judge_p99_medians(&[]).len(), 1, "an unexpected scene fails");
}
