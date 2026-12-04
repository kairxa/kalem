use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak, mpsc};
use std::time::{Duration, Instant};

use kalem_sync_engine::local::{ApplyBatch, ApplyOp, Expect, Opaque, Outcome, Scope};
use kalem_sync_engine::model::B3;
use kalem_sync_engine::remote::Body;

use super::test_helpers::{copy_fixture, copy_fixture_in, put, put_bytes, scene};

fn put_large(mode: Mode, root: &Path, rel: &str, bytes: &[u8]) {
    if mode != Mode::RealDisk {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_sparse(&path, bytes).expect("the setup file is written");
        return;
    }
    put_bytes(root, rel, bytes);
    std::fs::File::open(root.join(rel))
        .and_then(|f| f.sync_all())
        .expect("the setup file syncs");
}
use crate::core::fs::{Entry, ProjectFs, StdFs, WatchFn, WatchGuard};
use crate::core::model::NodeKind;
use crate::core::project::{Project, Shared};

const BUDGET: Duration = Duration::from_millis(100);
const BIG: usize = 200 * 1024 * 1024;
const COLD_READ: Duration = Duration::from_millis(300);
static HEAVY: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    RealDisk,
    Simulated,
    Batch,
    LockedBatch,
    LockedRead,
    LockedWrite,
    LockedConflict,
}

struct SlowFs {
    mode: Mode,
    project: OnceLock<Weak<Shared>>,
    big_read: AtomicU64,
    big_synced: AtomicU64,
    slow_sparse_copy: AtomicBool,
    small_rename_max_ns: AtomicU64,
}

impl SlowFs {
    fn simulate<T>(&self, locked: Mode, delay: Duration, io: impl FnOnce() -> T) -> T {
        let project;
        let _guard = if self.mode == locked
            && let Some(shared) = self.project.get()
        {
            project = shared.upgrade().unwrap();
            let start = Instant::now();
            let guard = loop {
                if let Ok(guard) = project.inner.try_lock() {
                    break guard;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(1),
                    "the I/O already holds the project lock"
                );
                std::thread::sleep(Duration::from_millis(1));
            };
            let start = Instant::now();
            while project.waiters.load(Ordering::SeqCst) == 0 {
                assert!(
                    start.elapsed() < Duration::from_secs(1),
                    "the editor never tried the lock"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            Some(guard)
        } else {
            None
        };
        std::thread::sleep(delay);
        io()
    }

    fn write_large(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        let locked = if path
            .parent()
            .is_some_and(|dir| dir.ends_with(".kalem/conflicts"))
        {
            Mode::LockedConflict
        } else {
            Mode::LockedWrite
        };
        self.simulate(locked, COLD_READ, || write_sparse(path, data))
    }

    fn reset_small_rename_max(&self) {
        self.small_rename_max_ns.store(0, Ordering::SeqCst);
    }

    fn small_rename_max(&self) -> Duration {
        Duration::from_nanos(self.small_rename_max_ns.load(Ordering::SeqCst))
    }
}

impl ProjectFs for SlowFs {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        let large = std::fs::metadata(path).is_ok_and(|m| m.len() > 1024 * 1024);
        let bytes = if large {
            self.simulate(Mode::LockedRead, COLD_READ, || StdFs.read(path))
        } else {
            StdFs.read(path)
        }?;
        if large {
            self.big_read
                .fetch_add(bytes.len() as u64, Ordering::SeqCst);
        }
        Ok(bytes)
    }
    fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        if self.mode != Mode::RealDisk && data.len() > 1024 * 1024 {
            return self.write_large(path, data);
        }
        if matches!(self.mode, Mode::Batch | Mode::LockedBatch) {
            std::thread::sleep(Duration::from_millis(1));
        }
        std::fs::File::create(path)?.write_all(data)
    }

    fn write_sync_payload(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        if data.len() > 1024 * 1024 {
            self.big_synced
                .fetch_add(data.len() as u64, Ordering::SeqCst);
            if self.mode != Mode::RealDisk {
                return self.write_large(path, data);
            }
            if self.slow_sparse_copy.load(Ordering::SeqCst)
                && path
                    .parent()
                    .is_some_and(|dir| dir.ends_with(".kalem/conflicts"))
            {
                assert!(data.iter().all(|&byte| byte == 0));
                std::thread::sleep(COLD_READ);
                let file = std::fs::File::create(path)?;
                file.set_len(data.len() as u64)?;
                return file.sync_all();
            }
            return StdFs.write_sync_payload(path, data);
        }
        self.write_synced(path, data)
    }
    fn rename_once(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        let small = std::fs::metadata(from).is_ok_and(|m| m.len() <= 1024 * 1024);
        let t0 = Instant::now();
        let out = StdFs.rename_once(from, to);
        if small {
            self.small_rename_max_ns
                .fetch_max(t0.elapsed().as_nanos() as u64, Ordering::SeqCst);
        }
        out
    }
    fn sync_dir(&self, _dir: &Path) -> std::io::Result<()> {
        Ok(())
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        StdFs.create_dir_all(path)
    }
    fn append(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        f.write_all(data)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>> {
        StdFs.list(dir)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_dir(path)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Option<Entry>> {
        StdFs.stat(path)
    }
    fn is_link(&self, path: &Path) -> std::io::Result<bool> {
        StdFs.is_link(path)
    }
    fn remove_link(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_link(path)
    }
    fn watch(&self, root: &Path, on_change: WatchFn) -> std::io::Result<WatchGuard> {
        StdFs.watch(root, on_change)
    }
}

fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut state = seed;
    let mut out = Vec::with_capacity(n + 8);
    while out.len() < n {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        out.extend_from_slice(&(z ^ (z >> 31)).to_le_bytes());
    }
    out.truncate(n);
    out
}

fn write_sparse(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom};
    static ZEROES: [u8; 64 * 1024] = [0; 64 * 1024];
    let mut file = std::fs::File::create(path)?;
    for (index, chunk) in data.chunks(ZEROES.len()).enumerate() {
        if chunk != &ZEROES[..chunk.len()] {
            file.seek(SeekFrom::Start((index * ZEROES.len()) as u64))?;
            file.write_all(chunk)?;
        }
    }
    file.set_len(data.len() as u64)
}

fn payload(mode: Mode, size: usize, seed: u64) -> Vec<u8> {
    if mode == Mode::RealDisk || size < BIG {
        return noise(size, seed);
    }
    let mut data = vec![0; size];
    data[..8].copy_from_slice(&seed.to_le_bytes());
    data
}

fn book(
    mode: Mode,
    setup: impl FnOnce(&Path),
) -> (tempfile::TempDir, PathBuf, Project, Arc<SlowFs>, String) {
    let ram = Path::new("/dev/shm");
    let (tmp, root) = if mode != Mode::RealDisk && cfg!(target_os = "linux") && ram.is_dir() {
        let tmp = tempfile::tempdir_in(ram).expect("create the simulated timing fixture");
        copy_fixture_in("en-id", tmp)
    } else {
        copy_fixture("en-id")
    };
    setup(&root);
    let fs = Arc::new(SlowFs {
        mode,
        project: OnceLock::new(),
        big_read: AtomicU64::new(0),
        big_synced: AtomicU64::new(0),
        slow_sparse_copy: AtomicBool::new(false),
        small_rename_max_ns: AtomicU64::new(0),
    });
    let mut project = Project::open_env_seeded(
        fs.clone(),
        &root,
        &|_| None,
        false,
        Opaque::new(),
        Default::default(),
    )
    .expect("the book opens");
    let parent = project.binder_tree().unwrap().manuscript.id.clone();
    let folder = project
        .node_create(&parent, NodeKind::Folder, "Writer", None, None)
        .unwrap();
    let scene = project
        .node_create(&folder.id, NodeKind::Doc, "Autosave", None, None)
        .unwrap();
    (tmp, root, project, fs, scene.id)
}

struct Report {
    op: Duration,
    read_max: Duration,
    reads: usize,
    write_max: Duration,
    writes: usize,
    lock_max: Duration,
    io_stall: Option<Duration>,
    small_rename_max: Duration,
    dirty_kb: Option<u64>,
    writeback_kb: Option<u64>,
    disk: Option<DiskDelta>,
}

fn io_full() -> Option<Duration> {
    let text = std::fs::read_to_string("/proc/pressure/io").ok()?;
    let line = text.lines().find(|l| l.starts_with("full"))?;
    let total = line
        .split_whitespace()
        .find_map(|f| f.strip_prefix("total="))?;
    total.parse::<u64>().ok().map(Duration::from_micros)
}

struct DiskDev {
    major: String,
    minor: String,
    name: String,
}

#[derive(Default, Clone, Copy)]
struct DiskCounters {
    write_ms: u64,
    discards: u64,
    discard_ms: u64,
    flushes: u64,
    flush_ms: u64,
}

struct DiskDelta {
    write_ms: u64,
    discards: u64,
    discard_ms: u64,
    flushes: u64,
    flush_ms: u64,
    jbd2_tx: Option<u64>,
}

fn disk_device(root: &Path) -> Option<DiskDev> {
    let root = std::fs::canonicalize(root)
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .into_owned();
    let mounts = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    let mut best: Option<(String, String, String)> = None;
    for line in mounts.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 5 {
            continue;
        }
        let mount = f[4];
        let under = mount == "/" || root == mount || root.starts_with(&format!("{mount}/"));
        if !under {
            continue;
        }
        let longer = match &best {
            None => true,
            Some((_, _, m)) => mount.len() > m.len(),
        };
        if !longer {
            continue;
        }
        let Some((major, minor)) = f[2].split_once(':') else {
            continue;
        };
        best = Some((major.to_owned(), minor.to_owned(), mount.to_owned()));
    }
    let (major, minor, _) = best?;
    let stats = std::fs::read_to_string("/proc/diskstats").ok()?;
    for line in stats.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() >= 4 && f[0] == major && f[1] == minor {
            return Some(DiskDev {
                major,
                minor,
                name: f[2].to_owned(),
            });
        }
    }
    None
}

fn disk_counters(dev: &DiskDev) -> Option<DiskCounters> {
    let stats = std::fs::read_to_string("/proc/diskstats").ok()?;
    for line in stats.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() >= 4 && f[0] == dev.major && f[1] == dev.minor {
            let at = |i: usize| f.get(i).and_then(|v| v.parse().ok()).unwrap_or(0);
            return Some(DiskCounters {
                write_ms: at(10),
                discards: at(14),
                discard_ms: at(17),
                flushes: at(18),
                flush_ms: at(19),
            });
        }
    }
    None
}

fn jbd2_tx(dev: &DiskDev) -> Option<u64> {
    let text =
        std::fs::read_to_string(format!("/proc/fs/jbd2/{}-{}/info", dev.name, dev.major)).ok()?;
    let line = text.lines().find(|l| l.contains("transactions"))?;
    line.split_whitespace().next()?.parse().ok()
}

fn meminfo_dirty() -> (Option<u64>, Option<u64>) {
    let mut dirty = None;
    let mut writeback = None;
    if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            match (parts.next(), parts.next()) {
                (Some("Dirty:"), Some(v)) => dirty = v.parse().ok(),
                (Some("Writeback:"), Some(v)) => writeback = v.parse().ok(),
                _ => {}
            }
        }
    }
    (dirty, writeback)
}

impl Report {
    fn print(&self, name: &str) {
        let disk = self.disk.as_ref().map_or("(not reported)".to_owned(), |d| {
            format!(
                "+{} ms writes, +{} discards in {} ms, +{} flushes in {} ms, jbd2 {}",
                d.write_ms,
                d.discards,
                d.discard_ms,
                d.flushes,
                d.flush_ms,
                d.jbd2_tx
                    .map_or("(not reported)".to_owned(), |tx| format!("+{tx} tx")),
            )
        });
        eprintln!(
            "{name}: op {:.1} ms; doc_read max {:.1} ms over {}; doc_write max {:.1} ms over {}; lock-only max {:.1} ms; the disk stood still {}; small-rename max {:.1} ms; Dirty {} kB, Writeback {} kB at the window's start; disk {disk} (budget {} ms; {} profile)",
            self.op.as_secs_f64() * 1000.0,
            self.read_max.as_secs_f64() * 1000.0,
            self.reads,
            self.write_max.as_secs_f64() * 1000.0,
            self.writes,
            self.lock_max.as_secs_f64() * 1000.0,
            self.io_stall
                .map_or("(not reported)".to_owned(), |d| format!(
                    "{:.1} ms",
                    d.as_secs_f64() * 1000.0
                )),
            self.small_rename_max.as_secs_f64() * 1000.0,
            self.dirty_kb
                .map_or("(not reported)".to_owned(), |kb| kb.to_string()),
            self.writeback_kb
                .map_or("(not reported)".to_owned(), |kb| kb.to_string()),
            BUDGET.as_millis(),
            if cfg!(debug_assertions) {
                "dev"
            } else {
                "release"
            },
        );
    }

    fn within_budget(&self) -> bool {
        self.read_max <= BUDGET && self.write_max <= BUDGET && self.lock_max <= BUDGET
    }

    fn check(&self, name: &str, mode: Mode) {
        if matches!(mode, Mode::RealDisk | Mode::Simulated | Mode::Batch) {
            self.assert_within(name);
        } else {
            self.print(&format!("{name} with {mode:?} control"));
            assert!(
                !self.within_budget(),
                "{name}: the negative control stayed within budget"
            );
        }
    }

    fn assert_within(&self, name: &str) {
        self.print(name);
        assert!(
            self.within_budget(),
            "{name}: a writer call waited past {} ms (doc_read {:.1} ms, doc_write {:.1} ms, the lock alone {:.1} ms)",
            BUDGET.as_millis(),
            self.read_max.as_secs_f64() * 1000.0,
            self.write_max.as_secs_f64() * 1000.0,
            self.lock_max.as_secs_f64() * 1000.0,
        );
        assert!(
            self.reads >= 5 && self.writes >= 5,
            "{name}: too few writer calls overlapped the op ({} reads, {} writes)",
            self.reads,
            self.writes
        );
    }
}

fn measure(
    project: &mut Project,
    fs: &SlowFs,
    scene: &str,
    load: impl FnOnce(&Shared) + Send,
) -> Report {
    fs.reset_small_rename_max();
    let shared = project.shared();
    fs.project.get_or_init(|| Arc::downgrade(&shared));
    let (done_tx, done_rx) = mpsc::channel::<(Instant, Instant)>();
    let mut calls: Vec<(Instant, Duration, u8)> = Vec::new();
    let io0 = io_full();
    let (dirty_kb, writeback_kb) = meminfo_dirty();
    let disk_dev = disk_device(&project.root());
    let disk0 = disk_dev.as_ref().and_then(disk_counters);
    let jbd0 = disk_dev.as_ref().and_then(jbd2_tx);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let t0 = Instant::now();
            load(&shared);
            let _ = done_tx.send((t0, Instant::now()));
        });
        let mut round = 0u64;
        let span = loop {
            match done_rx.try_recv() {
                Ok(span) => break span,
                Err(mpsc::TryRecvError::Disconnected) => panic!("the load thread died"),
                Err(mpsc::TryRecvError::Empty) => {}
            }
            let start = Instant::now();
            let _ = project.root();
            calls.push((start, start.elapsed(), 2));
            let start = Instant::now();
            let read = project.doc_read(scene).expect("the writer reads");
            calls.push((start, start.elapsed(), 0));
            round += 1;
            let start = Instant::now();
            project
                .doc_write(scene, &format!("Autosave round {round}.\n"), &read.hash)
                .expect("the writer saves");
            calls.push((start, start.elapsed(), 1));
            std::thread::sleep(Duration::from_millis(2));
        };
        let (t0, t1) = span;
        let within: Vec<_> = calls
            .iter()
            .filter(|(start, _, _)| *start >= t0 && *start <= t1)
            .collect();
        let pick = |kind: u8| {
            let mine: Vec<_> = within.iter().filter(|c| c.2 == kind).collect();
            (
                mine.iter().map(|c| c.1).max().unwrap_or_default(),
                mine.len(),
            )
        };
        let (read_max, reads) = pick(0);
        let (write_max, writes) = pick(1);
        let (lock_max, _) = pick(2);
        let io_stall = io0.zip(io_full()).map(|(a, b)| b.saturating_sub(a));
        let disk = disk0
            .zip(disk_dev.as_ref().and_then(disk_counters))
            .map(|(a, b)| DiskDelta {
                write_ms: b.write_ms.saturating_sub(a.write_ms),
                discards: b.discards.saturating_sub(a.discards),
                discard_ms: b.discard_ms.saturating_sub(a.discard_ms),
                flushes: b.flushes.saturating_sub(a.flushes),
                flush_ms: b.flush_ms.saturating_sub(a.flush_ms),
                jbd2_tx: jbd0
                    .zip(disk_dev.as_ref().and_then(jbd2_tx))
                    .map(|(x, y)| y.saturating_sub(x)),
            });
        Report {
            op: t1 - t0,
            read_max,
            reads,
            write_max,
            writes,
            lock_max,
            io_stall,
            small_rename_max: fs.small_rename_max(),
            dirty_kb,
            writeback_kb,
            disk,
        }
    })
}

fn measure_scan(mode: Mode) {
    let _heavy = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let big = payload(mode, BIG, 1);
    let want = B3::of(&big);
    let (_tmp, _root, mut project, fs, writer) = book(mode, |root| {
        put_large(mode, root, "research/big.bin", &big);
    });
    drop(big);
    let before = fs.big_read.load(Ordering::SeqCst);
    let mut view = None;
    let report = measure(&mut project, &fs, &writer, |shared| {
        view = Some(shared.sync_scan(&Scope::All, &Opaque::new()));
    });
    let view = view.expect("the scan ran");
    assert!(
        view.files.get("research/big.bin").and_then(|f| f.blake3) == Some(want),
        "the scan hashed the large file"
    );
    assert!(
        fs.big_read.load(Ordering::SeqCst) - before >= BIG as u64,
        "the scan read the whole large file"
    );
    report.check("T1 scan", mode);
    let mut read = None;
    let report = measure(&mut project, &fs, &writer, |shared| {
        read = Some(shared.sync_read(&["research/big.bin".to_owned()]));
    });
    let read = read.expect("the read ran");
    assert!(
        read[0].bytes.as_ref().map(|body| B3::of(body.bytes())) == Some(want),
        "the push read the large file"
    );
    report.check("T1 read", mode);
}

fn measure_batch(mode: Mode) {
    let _heavy = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let (_tmp, root, mut project, fs, writer) = book(mode, |root| {
        for i in 0..50 {
            put(
                root,
                &format!("manuscript/old/scene{i:02}.md"),
                &scene(&format!("t2old{i:04}"), &format!("Old {i}")),
            );
        }
    });
    let mut ops = Vec::new();
    for i in 0..450 {
        ops.push(ApplyOp::Write {
            path: format!("manuscript/new{:02}/scene{i:03}.md", i % 25),
            bytes: Body::inline(scene(&format!("t2new{i:04}"), &format!("New {i}")).into_bytes()),
            expect: Expect::Absent,
        });
    }
    for i in 0..50 {
        let path = format!("manuscript/old/scene{i:02}.md");
        let old = std::fs::read(root.join(&path)).unwrap();
        ops.push(ApplyOp::Write {
            path,
            bytes: Body::inline(
                scene(&format!("t2old{i:04}"), &format!("Edited {i}")).into_bytes(),
            ),
            expect: Expect::Is(B3::of(&old)),
        });
    }
    if mode == Mode::LockedBatch {
        let from = "manuscript/stash.md";
        let stash = ".kalem/kept/stash/t2stash";
        let body = scene("t2stash0", "Stash");
        put(&root, from, &body);
        let expect = B3::of(body.as_bytes());
        ops.insert(
            0,
            ApplyOp::Rename {
                from: from.into(),
                to: stash.into(),
                expect,
            },
        );
        ops.push(ApplyOp::Rename {
            from: stash.into(),
            to: from.into(),
            expect,
        });
    }
    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: false,
        ops,
        opaque: Opaque::new(),
    };
    let mut outcomes = None;
    let report = measure(&mut project, &fs, &writer, |shared| {
        outcomes = Some(shared.sync_apply(&batch).expect("the batch applies"));
    });
    let outcomes = outcomes.expect("the batch ran");
    assert!(
        outcomes.iter().all(|o| matches!(o, Outcome::Done(_))),
        "every op landed"
    );
    report.check("T2 batch", mode);
}

fn measure_write(mode: Mode) {
    let _heavy = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let old = payload(mode, BIG, 2);
    let old_hash = B3::of(&old);
    let (_tmp, root, mut project, fs, writer) = book(mode, |root| {
        put_large(mode, root, "research/big.bin", &old);
    });
    drop(old);
    for (name, path, expect, seed) in [
        ("T3 create", "research/new.bin", Expect::Absent, 3),
        ("T3 replace", "research/big.bin", Expect::Is(old_hash), 4),
    ] {
        let bytes = payload(mode, BIG, seed);
        let want = B3::of(&bytes);
        let batch = ApplyBatch {
            first_sync_prior: Default::default(),
            checkpoint: false,
            ops: vec![ApplyOp::Write {
                path: path.to_owned(),
                bytes: Body::inline(bytes),
                expect,
            }],
            opaque: Opaque::new(),
        };
        let before = fs.big_synced.load(Ordering::SeqCst);
        let mut outcomes = None;
        let report = measure(&mut project, &fs, &writer, |shared| {
            outcomes = Some(shared.sync_apply(&batch).expect("the write applies"));
        });
        assert!(
            matches!(outcomes.as_deref(), Some([Outcome::Done(_)])),
            "{name}: the write landed"
        );
        assert!(
            fs.big_synced.load(Ordering::SeqCst) - before >= BIG as u64,
            "{name}: 200 MB went through the payload writer"
        );
        assert!(
            B3::of(&std::fs::read(root.join(path)).unwrap()) == want,
            "{name}: the bytes on disk"
        );
        report.check(name, mode);
    }
}

fn measure_protected_large_write(mode: Mode, explicit_copy: bool, new_size: usize, name: &str) {
    let _heavy = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let path = "research/big.bin";
    let old = vec![0; BIG];
    let old_hash = B3::of(&old);
    let (_tmp, root, mut project, fs, writer) = book(mode, |root| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::File::create(file)
            .unwrap()
            .set_len(BIG as u64)
            .unwrap();
    });
    fs.slow_sparse_copy.store(true, Ordering::SeqCst);
    assert!(!project.shared().history_on());
    let mut batch = ApplyBatch {
        checkpoint: !explicit_copy,
        ops: Vec::new(),
        first_sync_prior: Default::default(),
        opaque: Opaque::new(),
    };
    if explicit_copy {
        batch.ops.push(ApplyOp::Copy {
            original: path.into(),
            bytes: Body::inline(old),
            secs: 1_700_000_000,
            origin: kalem_sync_engine::local::CopyOrigin::LocalPreserved,
        });
    } else {
        drop(old);
        batch.first_sync_prior.insert(path.into(), path.into());
    }
    let new = payload(mode, new_size, 32);
    let new_hash = B3::of(&new);
    batch.ops.push(ApplyOp::Write {
        path: path.into(),
        bytes: Body::inline(new),
        expect: Expect::Is(old_hash),
    });
    let before = fs.big_synced.load(Ordering::SeqCst);
    let mut outcomes = None;
    let report = measure(&mut project, &fs, &writer, |shared| {
        outcomes = Some(shared.sync_apply(&batch).unwrap());
    });
    assert!(
        outcomes
            .unwrap()
            .iter()
            .all(|o| matches!(o, Outcome::Done(_)))
    );
    let large_bytes = BIG + if new_size == BIG { new_size } else { 0 };
    assert!(fs.big_synced.load(Ordering::SeqCst) - before >= large_bytes as u64);
    assert!(B3::of(&std::fs::read(root.join(path)).unwrap()) == new_hash);
    let copies = project.conflicts_list().unwrap();
    assert_eq!(copies.len(), 1);
    let body = root.join(".kalem/conflicts").join(&copies[0].id);
    assert!(B3::of(&std::fs::read(body).unwrap()) == old_hash);
    report.check(name, mode);
}

mod real_disk {
    use super::*;

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_while_a_scan_reads_200mb() {
        measure_scan(Mode::RealDisk);
    }

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_while_a_500_op_batch_applies() {
        measure_batch(Mode::RealDisk);
    }

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_while_one_200mb_write_applies() {
        measure_write(Mode::RealDisk);
    }

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_while_a_first_sync_write_saves_200mb() {
        measure_protected_large_write(Mode::RealDisk, false, BIG, "T3 first-sync proof");
    }

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_while_copy_and_write_apply_200mb() {
        measure_protected_large_write(Mode::RealDisk, true, BIG, "T3 Copy + Write");
    }

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_when_first_sync_replaces_200mb_with_a_small_copy() {
        measure_protected_large_write(
            Mode::RealDisk,
            false,
            64,
            "T3 first-sync smaller replacement",
        );
    }
}

mod simulated {
    use super::*;

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_while_a_scan_reads_200mb() {
        measure_scan(Mode::Simulated);
        measure_scan(Mode::LockedRead);
    }

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_while_a_500_op_batch_applies() {
        measure_batch(Mode::Batch);
        measure_batch(Mode::LockedBatch);
    }

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_while_one_200mb_write_applies() {
        measure_write(Mode::Simulated);
        measure_write(Mode::LockedWrite);
    }

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_while_a_first_sync_write_saves_200mb() {
        measure_protected_large_write(Mode::Simulated, false, BIG, "T3 first-sync proof");
        measure_protected_large_write(Mode::LockedConflict, false, BIG, "T3 first-sync proof");
        measure_protected_large_write(Mode::LockedWrite, false, BIG, "T3 first-sync proof");
    }

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_while_copy_and_write_apply_200mb() {
        measure_protected_large_write(Mode::Simulated, true, BIG, "T3 Copy + Write");
        measure_protected_large_write(Mode::LockedConflict, true, BIG, "T3 Copy + Write");
        measure_protected_large_write(Mode::LockedWrite, true, BIG, "T3 Copy + Write");
    }

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone"]
    fn autosave_waits_at_most_100ms_when_first_sync_replaces_200mb_with_a_small_copy() {
        measure_protected_large_write(
            Mode::Simulated,
            false,
            64,
            "T3 first-sync smaller replacement",
        );
        measure_protected_large_write(
            Mode::LockedConflict,
            false,
            64,
            "T3 first-sync smaller replacement",
        );
    }
}

#[test]
#[ignore = "timing: saving 200,000 History floors keeps editor commands under 100 ms"]
fn history_large_vault_state_save() {
    use crate::sync::{store, worker};
    use kalem_sync_engine::model::{DeviceId, Stamp};

    let _heavy = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let (tmp, _root, mut project, fs, writer) = book(Mode::Simulated, |_| {});
    let device = DeviceId::parse("daaaaaaa").unwrap();
    let mut state = worker::fresh_state(device.clone());
    state.history.floors = (0_u128..200_000)
        .map(|key| {
            (
                key.to_be_bytes(),
                Stamp {
                    counter: key as u64,
                    device: device.clone(),
                },
            )
        })
        .collect();
    let target = tmp.path().join("sync/account/vault.json");
    let report = measure(&mut project, &fs, &writer, |_| {
        let bytes = state.to_json();
        assert!(
            (8_500_000..8_600_000).contains(&bytes.len()),
            "encoded {} bytes",
            bytes.len()
        );
        store::write_vault(fs.as_ref(), &target, bytes.as_bytes()).expect("vault save");
    });
    assert_eq!(
        store::read_vault(fs.as_ref(), &target)
            .unwrap()
            .unwrap()
            .history
            .floors
            .len(),
        200_000
    );
    report.assert_within("History vault state save (200,000 floors)");
}
