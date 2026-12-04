use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::core::fs::{ProjectFs, TMP_SUFFIX};
use crate::core::project::format::{MANUSCRIPT, TRASH};
use crate::core::research::RESEARCH_DIR;
use crate::core::stats::STATS_DIR;

pub const THREADS: usize = 16;
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
const TEXT: &[&str] = &["md", "markdown", "yaml", "yml"];
const NOTES: &[&str] = &["md", "markdown"];
const ROWS: &[&str] = &["csv"];

pub fn project_files(fs: &dyn ProjectFs, root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect(fs, root, TEXT, false, &mut out);
    for (dir, exts) in [
        (MANUSCRIPT, TEXT),
        (TRASH, TEXT),
        ("codex", TEXT),
        (RESEARCH_DIR, NOTES),
        (STATS_DIR, ROWS),
    ] {
        collect(fs, &root.join(dir), exts, true, &mut out);
    }
    out.sort();
    out
}

fn collect(fs: &dyn ProjectFs, dir: &Path, exts: &[&str], deep: bool, out: &mut Vec<PathBuf>) {
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs.list(&dir) else { continue };
        for e in entries {
            if e.name.starts_with('.') || e.name.ends_with(TMP_SUFFIX) {
                continue;
            }
            let path = dir.join(&e.name);
            if e.is_dir {
                if deep {
                    dirs.push(path);
                }
            } else if e.is_file && e.size <= MAX_BYTES && has_ext(&e.name, exts) {
                out.push(path);
            }
        }
    }
}

fn has_ext(name: &str, exts: &[&str]) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| exts.contains(&ext.to_ascii_lowercase().as_str()))
}

#[derive(Debug)]
pub struct Throttle {
    started: Instant,
    after: Duration,
    every: Duration,
    last: Option<Instant>,
}

impl Throttle {
    pub fn new(started: Instant, after: Duration, every: Duration) -> Self {
        Throttle {
            started,
            after,
            every,
            last: None,
        }
    }

    pub fn offer(&mut self, now: Instant) -> bool {
        if now.saturating_duration_since(self.started) < self.after
            || self
                .last
                .is_some_and(|t| now.saturating_duration_since(t) < self.every)
        {
            return false;
        }
        self.last = Some(now);
        true
    }

    pub fn finish(&self) -> bool {
        self.last.is_some()
    }
}

pub fn warm(
    files: &[PathBuf],
    threads: usize,
    read: impl Fn(&Path) + Sync,
    progress: impl Fn(u32, u32) + Sync,
) {
    let total = files.len() as u32;
    let next = AtomicUsize::new(0);
    let done = AtomicU32::new(0);
    std::thread::scope(|s| {
        for _ in 0..threads.clamp(1, files.len().max(1)) {
            s.spawn(|| {
                while let Some(path) = files.get(next.fetch_add(1, Ordering::SeqCst)) {
                    read(path);
                    progress(done.fetch_add(1, Ordering::SeqCst) + 1, total);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;
    use crate::core::fs::StdFs;

    #[test]
    fn progress_waits_300_ms_then_comes_at_most_every_100_and_ends_only_if_it_began() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut t = Throttle::new(t0, Duration::from_millis(300), Duration::from_millis(100));
        assert!(!t.offer(ms(10)));
        assert!(!t.offer(ms(299)));
        assert!(!t.finish(), "a quick open sends nothing, not even the last");
        assert!(t.offer(ms(300)));
        assert!(!t.offer(ms(350)));
        assert!(!t.offer(ms(399)));
        assert!(t.offer(ms(400)));
        assert!(t.finish());
        assert!(!t.offer(ms(390)));
    }

    #[test]
    fn the_files_are_the_projects_text_outside_git() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let put = |rel: &str, bytes: usize| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, vec![b'a'; bytes]).unwrap();
        };
        put("kalem.yaml", 10);
        put("collections.yaml", 10);
        put("manuscript/_folder.yaml", 10);
        put("manuscript/part/scene.md", 10);
        put("trash/old.md", 10);
        put("codex/characters/Kai.MD", 10);
        put(".kalem/stats/dev.csv", 10);
        put("research/notes.markdown", 10);
        put("research/data.csv", 10);
        put("research/map.pdf", 10);
        put("research/huge.md", (MAX_BYTES + 1) as usize);
        put("manuscript/scene.md.kalem-tmp", 10);
        put("manuscript/.hidden.md", 10);
        put(".git/config", 10);
        put(".git/HEAD.yaml", 10);
        put(".kalem/revisions/r1/abc.md", 10);
        put(".kalem/ai/scenes/abc.json", 10);
        put(".kalem/recovery/abc.md", 10);
        put(".stversions/manuscript/scene~1.md", 10);
        put("exports/book.md", 10);
        put("manuscript/.obsidian/app.json", 10);
        let rel: Vec<String> = project_files(&StdFs, root)
            .iter()
            .map(|p| {
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(
            rel,
            [
                ".kalem/stats/dev.csv",
                "codex/characters/Kai.MD",
                "collections.yaml",
                "kalem.yaml",
                "manuscript/_folder.yaml",
                "manuscript/part/scene.md",
                "research/notes.markdown",
                "trash/old.md",
            ]
        );
        assert!(project_files(&StdFs, &root.join("missing")).is_empty());
    }

    #[test]
    fn every_file_is_read_once_many_at_a_time_and_progress_reaches_the_total() {
        let files: Vec<PathBuf> = (0..40)
            .map(|i| PathBuf::from(format!("/p/{i}.md")))
            .collect();
        let read = Mutex::new(Vec::new());
        let (active, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let seen = Mutex::new(Vec::new());
        warm(
            &files,
            THREADS,
            |p| {
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(20));
                active.fetch_sub(1, Ordering::SeqCst);
                read.lock().unwrap().push(p.to_path_buf());
            },
            |done, total| seen.lock().unwrap().push((done, total)),
        );
        let mut read = read.into_inner().unwrap();
        read.sort();
        let mut want = files.clone();
        want.sort();
        assert_eq!(read, want);
        assert!(most.load(Ordering::SeqCst) > 1, "the reads overlapped");
        let mut seen = seen.into_inner().unwrap();
        seen.sort();
        assert_eq!(seen, (1..=40).map(|d| (d, 40)).collect::<Vec<_>>());
        warm(&[], THREADS, |_| panic!("read"), |_, _| panic!("progress"));
    }
}
