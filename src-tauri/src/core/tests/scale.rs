use std::io::Write as _;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::*;
use crate::core::fs::{Entry, StdFs, WatchFn, WatchGuard};
use crate::core::model::{NodeKind, WriteResult};

const CHAPTERS: usize = 100;
const SCENES: usize = 20;

const OPEN_BUDGET: Duration = Duration::from_secs(3);
const TREE_BUDGET: Duration = Duration::from_millis(100);
const WRITE_BUDGET: Duration = Duration::from_millis(50);

fn id(prefix: u8, n: usize) -> String {
    const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let mut out = vec![prefix];
    let mut rest = n;
    for _ in 1..8 {
        out.push(ALPHABET[rest % 32]);
        rest /= 32;
    }
    String::from_utf8(out).unwrap()
}

const SENTENCES: &[&str] = &[
    "The ferry groaned against the pier while the lanterns swung in the wind.",
    "Mara counted the seconds between each flash of the lighthouse, the way her grandmother had taught her.",
    "Di pelabuhan, angin membawa bau garam dan minyak tanah.",
    "Lampu-lampu kertas bergoyang pelan di atas air yang gelap.",
    "Nobody on the island remembered when the last ferry had stopped running.",
    "The timetable still hung in the waiting room, yellow at the edges, as if it expected to be useful again.",
    "Besok pagi, pikirnya, semuanya akan terasa lebih sederhana.",
    "Kai kept his hands in his pockets and said nothing for a long time.",
    "Somewhere past the breakwater a bell rang once, then again.",
    "Sumi berkata bahwa lentera hanya berarti setelah dinyalakan.",
];

fn body(seed: usize) -> String {
    let mut paras = Vec::new();
    let mut words = 0;
    let mut k = seed;
    while words < 300 {
        let para: Vec<&str> = (0..4)
            .map(|j| SENTENCES[(k + j * 3) % SENTENCES.len()])
            .collect();
        words += para
            .iter()
            .map(|s| s.split_whitespace().count())
            .sum::<usize>();
        paras.push(para.join(" "));
        k += 7;
    }
    paras.join("\n\n") + "\n"
}

fn build(root: &Path) -> usize {
    let ms = root.join("manuscript");
    std::fs::create_dir_all(root.join("trash")).unwrap();
    std::fs::create_dir_all(root.join(".kalem")).unwrap();
    std::fs::write(
        root.join("kalem.yaml"),
        "format: 1\nid: s3r1esp0\ntitle: The Long Series\nlang: en\n\
         targets: {project: 600000, session: 1000, unit: words}\n",
    )
    .unwrap();
    let statuses = ["todo", "draft", "revised", "done"];
    let mut chapters = Vec::new();
    let mut docs = 0;
    for c in 0..CHAPTERS {
        let cid = id(b'c', c);
        let dir = ms.join(format!("Chapter {:03}", c + 1));
        std::fs::create_dir_all(&dir).unwrap();
        let mut order = Vec::new();
        for i in 0..SCENES {
            let n = c * SCENES + i;
            let did = id(b'd', n);
            let title = format!("Episode {}.{}", c + 1, i + 1);
            let text = format!(
                "---\nid: {did}\ntitle: {title}\nlabel: scene\nstatus: {}\n\
                 synopsis: Episode {} of chapter {}, the ferry and one more letter.\n---\n{}",
                statuses[n % 4],
                i + 1,
                c + 1,
                body(n)
            );
            std::fs::write(dir.join(format!("{title}.md")), text).unwrap();
            order.push(did);
            docs += 1;
        }
        std::fs::write(
            dir.join("_folder.yaml"),
            format!(
                "id: {cid}\ntitle: Chapter {}\nlabel: chapter\norder: [{}]\n",
                c + 1,
                order.join(", ")
            ),
        )
        .unwrap();
        chapters.push(cid);
    }
    std::fs::write(
        ms.join("_folder.yaml"),
        format!(
            "id: m4nuscr1\ntitle: Manuscript\norder: [{}]\n",
            chapters.join(", ")
        ),
    )
    .unwrap();
    docs
}

fn count_docs(n: &BinderNode) -> usize {
    usize::from(matches!(n.kind, NodeKind::Doc)) + n.children.iter().map(count_docs).sum::<usize>()
}

fn ms(d: Duration) -> String {
    format!("{:.1} ms", d.as_secs_f64() * 1000.0)
}

#[derive(Default)]
struct MeteredFs {
    skipped: Mutex<(u64, u64, u64)>,
    reads: Mutex<(u64, u64, u64)>,
}

impl MeteredFs {
    fn skipped(&self) -> (u64, u64, u64) {
        *self.skipped.lock().unwrap()
    }
    fn reads(&self) -> (u64, u64, u64) {
        *self.reads.lock().unwrap()
    }
}

impl ProjectFs for MeteredFs {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.reads.lock().unwrap().0 += 1;
        StdFs.read(path)
    }
    fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        self.skipped.lock().unwrap().0 += 1;
        let mut f = std::fs::File::create(path)?;
        f.write_all(data)?;
        Ok(())
    }
    fn rename_once(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        StdFs.rename_once(from, to)
    }
    fn sync_dir(&self, _dir: &Path) -> std::io::Result<()> {
        self.skipped.lock().unwrap().1 += 1;
        Ok(())
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        StdFs.create_dir_all(path)
    }
    fn append(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        self.skipped.lock().unwrap().2 += 1;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        f.write_all(data)?;
        Ok(())
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>> {
        self.reads.lock().unwrap().1 += 1;
        StdFs.list(dir)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        StdFs.remove_dir(path)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Option<Entry>> {
        self.reads.lock().unwrap().2 += 1;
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

fn median_write(p: &mut Project, fs: &MeteredFs, target: &str, line: &str) -> (Duration, String) {
    let read = p.doc_read(target).unwrap();
    p.doc_write(
        target,
        &format!("{}\n{line}\nwarmup\n", read.body),
        &read.hash,
    )
    .unwrap();
    let before = fs.skipped();
    let mut writes = Vec::new();
    let mut reads = Vec::new();
    for _ in 0..3 {
        let read = p.doc_read(target).unwrap();
        let next = format!("{}\n{line}\n", read.body);
        let rb = fs.reads();
        let t = Instant::now();
        let res = p.doc_write(target, &next, &read.hash).unwrap();
        writes.push(t.elapsed());
        let ra = fs.reads();
        reads.push((ra.0 - rb.0, ra.1 - rb.1, ra.2 - rb.2));
        assert!(matches!(res, WriteResult::Written { .. }), "{res:?}");
    }
    for (i, &(r, l, s)) in reads.iter().enumerate() {
        assert!(
            r <= 1 && l == 0 && s == 0,
            "write #{i} read too much: {r} reads, {l} lists, {s} stats"
        );
    }
    let (f, d, a) = fs.skipped();
    let (bf, bd, ba) = before;
    assert_eq!(
        (f - bf, d - bd, a - ba),
        (3, 3, 0),
        "three doc_writes sync three files and three dirs"
    );
    let samples = writes.iter().map(|d| ms(*d)).collect::<Vec<_>>().join(", ");
    writes.sort();
    (writes[1], samples)
}

static HEAVY: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn long_series_opens_lists_and_writes_within_budget() {
    let _one_at_a_time = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("long-series");
    let docs = build(&root);
    assert_eq!(docs, CHAPTERS * SCENES);
    let before = files(&root);

    let fs = Arc::new(MeteredFs::default());
    let t = Instant::now();
    let mut p = open_with(fs.clone(), &root);
    let open_time = t.elapsed();

    let mut tree_time = Duration::ZERO;
    let mut tree = p.binder_tree().unwrap();
    for _ in 0..5 {
        let t = Instant::now();
        tree = p.binder_tree().unwrap();
        tree_time = tree_time.max(t.elapsed());
    }
    assert_eq!(count_docs(&tree.manuscript), docs);
    assert_eq!(tree.manuscript.children.len(), CHAPTERS);
    let words = tree.manuscript.counts.words;
    assert!(
        words >= 300 * docs as u32,
        "≈300 words a scene, got {words} in all"
    );

    assert!(
        changed(&before, &files(&root)).is_empty(),
        "open rewrote files: {:?}",
        changed(&before, &files(&root))
    );

    let target = by_title(&tree, "Episode 50.10").id.clone();
    let (write_time, samples) = median_write(
        &mut p,
        &fs,
        &target,
        "Satu paragraf lagi, one more paragraph.",
    );

    println!(
        "scale ({docs} docs, {words} words): Project::open {} (budget {}), binder_tree max of 5 {} (budget {}), doc_write median {} of {samples} (budget {})",
        ms(open_time),
        ms(OPEN_BUDGET),
        ms(tree_time),
        ms(TREE_BUDGET),
        ms(write_time),
        ms(WRITE_BUDGET),
    );
    assert!(
        open_time <= OPEN_BUDGET,
        "Project::open took {}",
        ms(open_time)
    );
    assert!(
        tree_time <= TREE_BUDGET,
        "binder_tree took {}",
        ms(tree_time)
    );
    assert!(
        write_time <= WRITE_BUDGET,
        "doc_write took {} (the median of {samples})",
        ms(write_time)
    );
}

const ENTRIES: usize = 200;
const INDEX_BUDGET: Duration = Duration::from_millis(200);

fn build_codex(root: &Path) {
    let given = [
        "Akira", "Budi", "Citra", "Dewi", "Eko", "Fajar", "Gita", "Hana", "Indra", "Joko",
    ];
    let family = [
        "Saputra", "Tanaka", "Wijaya", "Nakamura", "Lestari", "Ōno", "Satō", "Kōno", "Hidayat",
        "Itō",
    ];
    let mut entries = vec![
        (
            "characters",
            "Mara Kisaragi".to_string(),
            "[Mara]".to_string(),
        ),
        (
            "characters",
            "Kai Asano".to_string(),
            "[Kai, { text: Asano, case: sensitive }]".to_string(),
        ),
        (
            "characters",
            "Sumi Kisaragi".to_string(),
            "[Sumi, Nenek Sumi]".to_string(),
        ),
        (
            "items",
            "The Lantern".to_string(),
            "[{ text: lentera, case: insensitive }, Lampu-lampu]".to_string(),
        ),
        (
            "places",
            "Pelabuhan Lama".to_string(),
            "[{ text: pelabuhan, case: insensitive }]".to_string(),
        ),
        (
            "items",
            "The Ferry".to_string(),
            "[the ferry, the last ferry]".to_string(),
        ),
    ];
    let mut n = 0;
    while entries.len() < ENTRIES {
        let (g, f) = (given[n % 10], family[(n / 10) % 10]);
        let kind = ["characters", "places", "items"][n % 3];
        entries.push((kind, format!("{g} {f} {n}"), format!("[{g}{n}, {f}{n}]")));
        n += 1;
    }
    for (i, (kind, title, aliases)) in entries.iter().enumerate() {
        let dir = root.join("codex").join(kind);
        std::fs::create_dir_all(&dir).unwrap();
        let text = format!(
            "---\nid: {}\ntitle: {title}\nkind: {}\naliases: {aliases}\n---\nNotes on {title}.\n",
            id(b'x', i),
            kind.trim_end_matches('s')
        );
        std::fs::write(dir.join(format!("{}.md", id(b'x', i))), text).unwrap();
    }
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn mentions_index_of_a_long_series_with_200_entries_within_budget() {
    let _one_at_a_time = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("long-series-codex");
    let docs = build(&root);
    build_codex(&root);
    let fs = Arc::new(MeteredFs::default());
    let mut p = open_with(fs.clone(), &root);
    assert_eq!(p.codex_list().unwrap().len(), ENTRIES);
    let patterns = p.codex_patterns().unwrap().len();

    let mut index_time = Duration::MAX;
    for _ in 0..3 {
        let t = Instant::now();
        p.rebuild_mentions_index();
        index_time = index_time.min(t.elapsed());
    }
    let mara = p.mentions(&id(b'x', 0)).unwrap();
    assert!(mara.len() > docs / 2, "Mara is everywhere: {}", mara.len());

    let tree = p.binder_tree().unwrap();
    let target = by_title(&tree, "Episode 50.10").id.clone();
    let (write_time, samples) = median_write(
        &mut p,
        &fs,
        &target,
        "Kai dan Sumi di pelabuhan, Akira0 too.",
    );
    assert!(
        p.mentions(&id(b'x', 6))
            .unwrap()
            .iter()
            .any(|m| m.doc == target)
    );

    println!(
        "scale codex ({docs} docs × {ENTRIES} entries, {patterns} patterns): full mentions index {} (budget {}), doc_write with its mention update, median {} of {samples} (budget {})",
        ms(index_time),
        ms(INDEX_BUDGET),
        ms(write_time),
        ms(WRITE_BUDGET),
    );
    assert!(index_time <= INDEX_BUDGET, "index took {}", ms(index_time));
    assert!(
        write_time <= WRITE_BUDGET,
        "doc_write took {} (the median of {samples})",
        ms(write_time)
    );
}

const LORE: usize = 100;

fn build_lore(root: &Path) {
    let phrases = [
        "the lighthouse",
        "the breakwater",
        "the timetable",
        "the waiting room",
        "minyak tanah",
        "the pier",
        "the island",
        "a bell",
        "lampu-lampu kertas",
        "the wind",
    ];
    let dir = root.join("codex/lore");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..LORE {
        let (title, aliases) = match phrases.get(i) {
            Some(p) => (p.to_string(), format!("[{{ text: \"{p} rule\" }}]")),
            None => (format!("Lore fact {i}"), format!("[Fact{i}, Rule{i}]")),
        };
        let link = if i % 2 == 1 { "link: false\n" } else { "" };
        let text = format!(
            "---\nid: {}\ntitle: {title}\nkind: lore\naliases: {aliases}\n{link}---\nWhat holds.\n",
            id(b'l', i)
        );
        std::fs::write(dir.join(format!("{}.md", id(b'l', i))), text).unwrap();
    }
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn mentions_index_with_lore_half_unlinked_within_budget() {
    let _one_at_a_time = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("long-series-lore");
    let docs = build(&root);
    build_codex(&root);
    build_lore(&root);
    let fs = Arc::new(MeteredFs::default());
    let mut p = open_with(fs.clone(), &root);
    let list = p.codex_list().unwrap();
    assert_eq!(list.len(), ENTRIES + LORE);
    assert_eq!(list.iter().filter(|e| !e.link).count(), LORE / 2);
    let patterns = p.codex_patterns().unwrap();
    assert!(!patterns.iter().any(|x| x.entry_id == id(b'l', 1)));
    assert!(patterns.iter().any(|x| x.entry_id == id(b'l', 0)));

    let mut index_time = Duration::MAX;
    for _ in 0..3 {
        let t = Instant::now();
        p.rebuild_mentions_index();
        index_time = index_time.min(t.elapsed());
    }
    assert!(!p.mentions(&id(b'l', 0)).unwrap().is_empty());
    assert!(p.mentions(&id(b'l', 1)).unwrap().is_empty());

    let tree = p.binder_tree().unwrap();
    let target = by_title(&tree, "Episode 50.10").id.clone();
    let (write_time, samples) =
        median_write(&mut p, &fs, &target, "Fact4 and the breakwater, Fact5 too.");
    assert!(
        p.mentions(&id(b'l', 4))
            .unwrap()
            .iter()
            .any(|m| m.doc == target)
    );
    assert!(p.mentions(&id(b'l', 5)).unwrap().is_empty());

    println!(
        "scale lore ({docs} docs × {} entries, {} lore half unlinked, {} patterns): full mentions index {} (budget {}), doc_write with its mention update, median {} of {samples} (budget {})",
        ENTRIES + LORE,
        LORE,
        patterns.len(),
        ms(index_time),
        ms(INDEX_BUDGET),
        ms(write_time),
        ms(WRITE_BUDGET),
    );
    assert!(index_time <= INDEX_BUDGET, "index took {}", ms(index_time));
    assert!(
        write_time <= WRITE_BUDGET,
        "doc_write took {} (the median of {samples})",
        ms(write_time)
    );
}

fn folders(root: &Path) -> u64 {
    1 + std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_type().unwrap().is_dir() && entry.file_name() != ".git")
        .map(|entry| folders(&entry.path()))
        .sum::<u64>()
}

fn settle_counts(flush_files: bool) -> ((u64, u64), u64) {
    use crate::core::project::settle::Settle;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("long-series");
    build(&root);
    let fs = Arc::new(MeteredFs::default());
    let p = open_with(fs.clone(), &root);
    p.shared()
        .settle_plants()
        .flush_files
        .store(flush_files, std::sync::atomic::Ordering::SeqCst);
    let (files, dirs, _) = fs.skipped();
    assert_eq!(p.shared().settle(), Settle::Settled);
    let (files_after, dirs_after, _) = fs.skipped();
    ((files_after - files, dirs_after - dirs), folders(&root))
}

#[test]
fn p13_a_settle_pass_flushes_every_folder_once_and_no_file() {
    let _one_at_a_time = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let ((files, dirs), folders) = settle_counts(false);
    assert_eq!(files, 0, "no file is written or flushed");
    let expected = if cfg!(unix) { folders + 1 } else { 0 };
    assert_eq!(
        dirs, expected,
        "every folder once, and the one above the book"
    );
}

#[test]
fn p13_control_a_pass_that_flushes_files_is_counted() {
    let _one_at_a_time = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let ((_, dirs), folders) = settle_counts(true);
    if cfg!(unix) {
        assert!(
            dirs > folders + 1,
            "the control's file flushes show: {dirs}"
        );
    }
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn p13_a_clean_settle_pass_over_the_long_series_within_budget() {
    use crate::core::project::settle::Settle;
    let _one_at_a_time = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("long-series");
    build(&root);
    let p = open_with(Arc::new(StdFs), &root);
    assert_eq!(p.shared().settle(), Settle::Settled);
    let mut passes: Vec<Duration> = (0..3)
        .map(|_| {
            let t = Instant::now();
            assert_eq!(p.shared().settle(), Settle::Settled);
            t.elapsed()
        })
        .collect();
    passes.sort();
    println!(
        "settle pass over {} folders: median {} (passes {})",
        folders(&root),
        ms(passes[1]),
        passes.iter().map(|d| ms(*d)).collect::<Vec<_>>().join(", ")
    );
    assert!(
        passes[1] < SETTLE_BUDGET,
        "a clean settle pass took {}",
        ms(passes[1])
    );
}

const SETTLE_BUDGET: Duration = Duration::from_millis(50);
