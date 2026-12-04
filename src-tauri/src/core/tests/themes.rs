use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

use super::fixture_dir;
use crate::core::error::{ErrorKind, IpcError};
use crate::core::fs::{Entry, ProjectFs, StdFs, WatchFn, WatchGuard};
use crate::core::model::{ThemeFile, ThemeFileError};
use crate::core::themes::{self, MAX_BYTES, MAX_FILES, REFUSALS};

fn table() -> Value {
    serde_json::from_str(&std::fs::read_to_string(fixture_dir("contract/themes.json")).unwrap())
        .unwrap()
}

fn content(v: &Value) -> Vec<u8> {
    match v {
        Value::String(s) => s.as_bytes().to_vec(),
        Value::Object(o) if o.contains_key("hex") => {
            let hex: String = o["hex"].as_str().unwrap().split_whitespace().collect();
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect()
        }
        Value::Object(o) => {
            let c = o["fill"].as_str().unwrap().as_bytes()[0];
            vec![c; o["bytes"].as_u64().unwrap() as usize]
        }
        other => panic!("bad content {other}"),
    }
}

fn build(dir: &Path, files: &Value) {
    let Some(map) = files.as_object() else { return };
    std::fs::create_dir_all(dir).unwrap();
    for (name, v) in map {
        let path = dir.join(name.trim_end_matches('/'));
        if name.ends_with('/') {
            std::fs::create_dir_all(&path).unwrap();
            continue;
        }
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content(v)).unwrap();
    }
}

fn expected_file(v: &Value) -> ThemeFile {
    ThemeFile {
        file: v["file"].as_str().unwrap().to_string(),
        bytes: v["bytes"].as_u64().unwrap() as u32,
        text: (!v["text"].is_null()).then(|| String::from_utf8(content(&v["text"])).unwrap()),
        error: serde_json::from_value(v["error"].clone()).unwrap(),
    }
}

fn snapshot(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    if dir.exists() {
        super::files(dir)
    } else {
        Default::default()
    }
}

fn names(files: &[ThemeFile]) -> Vec<String> {
    files.iter().map(|f| f.file.clone()).collect()
}

fn json_on_disk(dir: &Path) -> Vec<String> {
    themes::list(&StdFs, dir)
        .map(|l| names(&l.files))
        .unwrap_or_default()
}

fn check_error(case: &str, got: crate::core::Error, want: &Value, messages: &Value) {
    let e = IpcError::from(got);
    assert_eq!(
        serde_json::to_value(e.kind).unwrap(),
        want["kind"],
        "{case}: {e:?}"
    );
    if let Some(code) = want["code"].as_str() {
        let message = messages[code].as_str().unwrap();
        assert_eq!(e.message, format!("invalid request: {message}"), "{case}");
    }
}

#[test]
fn the_refusal_table_matches_the_contract() {
    let t = table();
    let messages = t["refusals"]["messages"].as_object().unwrap();
    assert_eq!(messages.len(), REFUSALS.len());
    for (code, message) in REFUSALS {
        assert_eq!(messages[*code].as_str(), Some(*message), "{code}");
        assert!(
            t["refusals"]["codes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c == code),
            "{code}"
        );
    }
    assert_eq!(t["max_bytes"].as_u64(), Some(MAX_BYTES));
    assert_eq!(t["max_files"].as_u64(), Some(MAX_FILES as u64));
}

#[test]
fn file_names_follow_the_table() {
    for case in table()["file_names"].as_array().unwrap() {
        let source = case["source"].as_str().unwrap();
        assert_eq!(
            themes::file_name(source),
            case["file"].as_str().unwrap(),
            "{source}"
        );
    }
    assert_eq!(
        themes::file_name(&format!("{}-x.json", "a".repeat(39))),
        format!("{}.json", "a".repeat(39))
    );
    assert_eq!(
        themes::file_name(&format!("{}.json", "b".repeat(60))),
        format!("{}.json", "b".repeat(40))
    );
    assert_eq!(themes::file_name("日本.json"), "theme.json");
    assert_eq!(themes::file_name("Ｍｏｓｓ.json"), "moss.json");
}

#[test]
fn list_follows_the_table() {
    for case in table()["list"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("themes");
        build(&dir, &case["files"]);
        if let Some(n) = case["many"].as_u64() {
            for i in 0..n {
                std::fs::write(dir.join(format!("many-{i:03}.json")), "{}").unwrap();
            }
        }
        let listing = themes::list(&StdFs, &dir).unwrap();
        assert_eq!(listing.dir, dir.display().to_string(), "{name}");
        if let Some(count) = case["expect_count"].as_u64() {
            assert_eq!(listing.files.len() as u64, count, "{name}");
            assert_eq!(
                listing.files.last().unwrap().file,
                case["expect_last"].as_str().unwrap(),
                "{name}"
            );
        } else {
            let want: Vec<ThemeFile> = case["expect"]
                .as_array()
                .unwrap()
                .iter()
                .map(expected_file)
                .collect();
            assert_eq!(listing.files, want, "{name}");
        }
        if case["dir_created"] == Value::Bool(false) {
            assert!(!dir.exists(), "{name}: listing created the folder");
        }
    }
}

#[test]
fn import_follows_the_table() {
    let t = table();
    for case in t["import"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("themes");
        build(&dir, &case["files"]);
        let src = &case["source"];
        let src_dir = tmp.path().join("downloads");
        std::fs::create_dir_all(&src_dir).unwrap();
        let src_name = src["name"].as_str().unwrap();
        let src_path = src_dir.join(src_name);
        if src["dir"] == Value::Bool(true) {
            std::fs::create_dir_all(&src_path).unwrap();
        } else if src["absent"] != Value::Bool(true) {
            std::fs::write(&src_path, content(&src["content"])).unwrap();
        }
        let before_src = std::fs::read(&src_path).ok();
        let before_dir = snapshot(&dir);
        let arg = if src["relative"] == Value::Bool(true) {
            PathBuf::from(src_name)
        } else {
            src_path.clone()
        };
        let replace = case["replace"] == Value::Bool(true);
        let got = themes::import(&StdFs, &dir, &arg, replace);
        let want = &case["expect"];
        if want.get("error").is_some() {
            check_error(
                name,
                got.unwrap_err(),
                &want["error"],
                &t["refusals"]["messages"],
            );
            if case["files"].is_null() {
                assert!(!dir.exists(), "{name}: a refused import created the folder");
            } else {
                assert_eq!(snapshot(&dir), before_dir, "{name}: the folder changed");
            }
        } else {
            let file = got.unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(file, expected_file(&want["file"]), "{name}");
            let listed: Vec<String> = want["names"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            assert_eq!(json_on_disk(&dir), listed, "{name}");
            let listing = themes::list(&StdFs, &dir).unwrap();
            assert_eq!(
                listing.files.iter().find(|f| f.file == file.file),
                Some(&file),
                "{name}"
            );
            if let Some(after) = want["after"].as_object() {
                for (f, v) in after {
                    assert_eq!(
                        std::fs::read(dir.join(f)).unwrap(),
                        content(v),
                        "{name}: {f}"
                    );
                }
            }
            assert!(
                !snapshot(&dir)
                    .keys()
                    .any(|k| k.ends_with(crate::core::fs::TMP_SUFFIX)),
                "{name}: tmp left"
            );
            let want_removed: std::collections::BTreeMap<String, Vec<u8>> = want["removed_after"]
                .as_object()
                .map(|o| o.iter().map(|(k, v)| (k.clone(), content(v))).collect())
                .unwrap_or_default();
            assert_eq!(
                snapshot(&dir.join(themes::REMOVED_DIR)),
                want_removed,
                "{name}: removed/"
            );
        }
        assert_eq!(
            std::fs::read(&src_path).ok(),
            before_src,
            "{name}: the source changed"
        );
    }
}

#[test]
fn remove_follows_the_table() {
    let t = table();
    for case in t["remove"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("themes");
        build(&dir, &case["files"]);
        let before = super::files(tmp.path());
        let got = themes::remove(&StdFs, &dir, case["file"].as_str().unwrap());
        let want = &case["expect"];
        if want.get("error").is_some() {
            check_error(
                name,
                got.unwrap_err(),
                &want["error"],
                &t["refusals"]["messages"],
            );
            assert_eq!(
                super::files(tmp.path()),
                before,
                "{name}: something changed"
            );
        } else {
            let listing = got.unwrap_or_else(|e| panic!("{name}: {e}"));
            let listed: Vec<String> = want["names"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            assert_eq!(names(&listing.files), listed, "{name}");
            assert_eq!(json_on_disk(&dir), listed, "{name}");
            let removed = dir.join(themes::REMOVED_DIR);
            let in_removed: Vec<String> = snapshot(&removed).into_keys().collect();
            let want_removed: Vec<String> = want["removed"]
                .as_array()
                .map(|a| a.iter().map(|v| v.as_str().unwrap().to_string()).collect())
                .unwrap_or_default();
            assert_eq!(in_removed, want_removed, "{name}: removed/");
            if let Some(after) = want["removed_after"].as_object() {
                for (f, v) in after {
                    assert_eq!(
                        std::fs::read(removed.join(f)).unwrap(),
                        content(v),
                        "{name}: removed/{f}"
                    );
                }
            }
        }
    }
}

#[derive(Default)]
struct Counting {
    reads: AtomicUsize,
    paths: Mutex<Vec<PathBuf>>,
}

impl ProjectFs for Counting {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.paths.lock().unwrap().push(path.to_path_buf());
        StdFs.read(path)
    }
    fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        StdFs.write_synced(path, data)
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

#[test]
fn a_too_large_file_is_never_read() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("themes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("big.json"), vec![b'a'; MAX_BYTES as usize + 1]).unwrap();
    std::fs::write(dir.join("ok.json"), "{}").unwrap();
    let fs = Counting::default();
    let listing = themes::list(&fs, &dir).unwrap();
    assert_eq!(listing.files[0].error, Some(ThemeFileError::TooLarge));
    assert_eq!(listing.files[0].bytes, MAX_BYTES as u32 + 1);
    assert_eq!(*fs.paths.lock().unwrap(), vec![dir.join("ok.json")]);

    let big = tmp.path().join("big.json");
    std::fs::write(&big, vec![b'a'; 10 * MAX_BYTES as usize]).unwrap();
    let fs = Counting::default();
    let e = themes::import(&fs, &dir, &big, false).unwrap_err();
    assert_eq!(IpcError::from(e).kind, ErrorKind::Invalid);
    assert_eq!(fs.reads.load(Ordering::SeqCst), 0);
}

#[test]
fn more_than_100_files_lists_the_first_100_by_lowercase_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("themes");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..120 {
        let name = if i % 2 == 0 {
            format!("T{i:03}.json")
        } else {
            format!("t{i:03}.json")
        };
        std::fs::write(dir.join(name), "{}").unwrap();
    }
    let fs = Counting::default();
    let listing = themes::list(&fs, &dir).unwrap();
    assert_eq!(listing.files.len(), MAX_FILES);
    assert_eq!(listing.files[0].file, "T000.json");
    assert_eq!(listing.files[1].file, "t001.json");
    assert_eq!(listing.files[99].file, "t099.json");
    assert_eq!(fs.reads.load(Ordering::SeqCst), MAX_FILES);
}

#[test]
fn an_unreadable_file_is_listed_as_such() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("themes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.json"), "{}").unwrap();
    struct NoRead;
    impl ProjectFs for NoRead {
        fn read(&self, _: &Path) -> std::io::Result<Vec<u8>> {
            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
        }
        fn write_synced(&self, p: &Path, d: &[u8]) -> std::io::Result<()> {
            StdFs.write_synced(p, d)
        }
        fn rename_once(&self, f: &Path, t: &Path) -> std::io::Result<()> {
            StdFs.rename_once(f, t)
        }
        fn sync_dir(&self, d: &Path) -> std::io::Result<()> {
            StdFs.sync_dir(d)
        }
        fn create_dir_all(&self, p: &Path) -> std::io::Result<()> {
            StdFs.create_dir_all(p)
        }
        fn append(&self, p: &Path, d: &[u8]) -> std::io::Result<()> {
            StdFs.append(p, d)
        }
        fn list(&self, d: &Path) -> std::io::Result<Vec<Entry>> {
            StdFs.list(d)
        }
        fn remove_file(&self, p: &Path) -> std::io::Result<()> {
            StdFs.remove_file(p)
        }
        fn remove_dir(&self, p: &Path) -> std::io::Result<()> {
            StdFs.remove_dir(p)
        }
        fn stat(&self, p: &Path) -> std::io::Result<Option<Entry>> {
            StdFs.stat(p)
        }
        fn is_link(&self, p: &Path) -> std::io::Result<bool> {
            StdFs.is_link(p)
        }
        fn remove_link(&self, p: &Path) -> std::io::Result<()> {
            StdFs.remove_link(p)
        }
        fn watch(&self, r: &Path, f: WatchFn) -> std::io::Result<WatchGuard> {
            StdFs.watch(r, f)
        }
    }
    let listing = themes::list(&NoRead, &dir).unwrap();
    assert_eq!(
        listing.files,
        vec![ThemeFile {
            file: "a.json".into(),
            bytes: 2,
            text: None,
            error: Some(ThemeFileError::Unreadable)
        }]
    );
}

#[cfg(unix)]
#[test]
fn links_are_never_followed_listed_or_removed() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("themes");
    std::fs::create_dir_all(&dir).unwrap();
    let outside = tmp.path().join("secret.json");
    std::fs::write(&outside, "{\"secret\":1}").unwrap();
    std::fs::create_dir_all(tmp.path().join("elsewhere")).unwrap();
    symlink(&outside, dir.join("link.json")).unwrap();
    symlink(tmp.path().join("elsewhere"), dir.join("dirlink.json")).unwrap();
    symlink(tmp.path().join("nowhere.json"), dir.join("dangling.json")).unwrap();
    std::fs::write(dir.join("real.json"), "{}").unwrap();

    let fs = Counting::default();
    let listing = themes::list(&fs, &dir).unwrap();
    assert_eq!(names(&listing.files), ["real.json"]);
    assert_eq!(*fs.paths.lock().unwrap(), vec![dir.join("real.json")]);

    for link in ["link.json", "dirlink.json", "dangling.json"] {
        let e = IpcError::from(themes::remove(&StdFs, &dir, link).unwrap_err());
        assert_eq!(e.kind, ErrorKind::Invalid, "{link}");
        assert!(dir.join(link).symlink_metadata().is_ok(), "{link} removed");
    }
    assert!(outside.exists());

    let src_link = tmp.path().join("picked.json");
    symlink(&outside, &src_link).unwrap();
    let file = themes::import(&StdFs, &dir, &src_link, false).unwrap();
    assert_eq!(file.file, "picked.json");
    assert!(
        !dir.join("picked.json")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn the_folder_itself_failing_is_io() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("themes");
    std::fs::write(&dir, "not a folder").unwrap();
    let e = IpcError::from(themes::list(&StdFs, &dir).unwrap_err());
    assert_eq!(e.kind, ErrorKind::Io);
}

#[cfg(unix)]
#[test]
fn only_regular_files_are_listed_or_imported() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("themes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("real.json"), "{}").unwrap();
    let fifo = dir.join("pipe.json");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success(), "mkfifo");

    let fs = Counting::default();
    let listing = themes::list(&fs, &dir).unwrap();
    assert_eq!(names(&listing.files), ["real.json"]);
    assert_eq!(*fs.paths.lock().unwrap(), vec![dir.join("real.json")]);

    let e = IpcError::from(themes::remove(&StdFs, &dir, "pipe.json").unwrap_err());
    assert_eq!(e.kind, ErrorKind::Invalid);
    assert!(fifo.symlink_metadata().is_ok());

    let zero = tmp.path().join("zero.json");
    symlink("/dev/zero", &zero).unwrap();
    for src in [&fifo, &zero] {
        let fs = Counting::default();
        let e = IpcError::from(themes::import(&fs, &dir, src, false).unwrap_err());
        assert_eq!(e.kind, ErrorKind::Invalid, "{}", src.display());
        assert_eq!(
            e.message,
            "invalid request: not a file",
            "{}",
            src.display()
        );
        assert_eq!(fs.reads.load(Ordering::SeqCst), 0, "{}", src.display());
    }
}

#[test]
fn a_file_that_grew_after_stat_is_refused_with_a_bounded_read() {
    struct Shrunk;
    impl ProjectFs for Shrunk {
        fn read(&self, _: &Path) -> std::io::Result<Vec<u8>> {
            panic!("an unbounded read")
        }
        fn read_max(&self, p: &Path, max: u64) -> std::io::Result<Vec<u8>> {
            let got = StdFs.read_max(p, max)?;
            assert!(got.len() as u64 <= max + 1, "read {} bytes", got.len());
            Ok(got)
        }
        fn write_synced(&self, p: &Path, d: &[u8]) -> std::io::Result<()> {
            StdFs.write_synced(p, d)
        }
        fn rename_once(&self, f: &Path, t: &Path) -> std::io::Result<()> {
            StdFs.rename_once(f, t)
        }
        fn sync_dir(&self, d: &Path) -> std::io::Result<()> {
            StdFs.sync_dir(d)
        }
        fn create_dir_all(&self, p: &Path) -> std::io::Result<()> {
            StdFs.create_dir_all(p)
        }
        fn append(&self, p: &Path, d: &[u8]) -> std::io::Result<()> {
            StdFs.append(p, d)
        }
        fn list(&self, d: &Path) -> std::io::Result<Vec<Entry>> {
            Ok(StdFs
                .list(d)?
                .into_iter()
                .map(|e| Entry { size: 2, ..e })
                .collect())
        }
        fn remove_file(&self, p: &Path) -> std::io::Result<()> {
            StdFs.remove_file(p)
        }
        fn remove_dir(&self, p: &Path) -> std::io::Result<()> {
            StdFs.remove_dir(p)
        }
        fn stat(&self, p: &Path) -> std::io::Result<Option<Entry>> {
            Ok(StdFs.stat(p)?.map(|e| Entry { size: 2, ..e }))
        }
        fn is_link(&self, p: &Path) -> std::io::Result<bool> {
            StdFs.is_link(p)
        }
        fn remove_link(&self, p: &Path) -> std::io::Result<()> {
            StdFs.remove_link(p)
        }
        fn watch(&self, r: &Path, f: WatchFn) -> std::io::Result<WatchGuard> {
            StdFs.watch(r, f)
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("themes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("big.json"), vec![b' '; 4 * MAX_BYTES as usize]).unwrap();
    let listing = themes::list(&Shrunk, &dir).unwrap();
    assert_eq!(listing.files[0].error, Some(ThemeFileError::TooLarge));
    let src = tmp.path().join("big.json");
    std::fs::write(&src, vec![b' '; 4 * MAX_BYTES as usize]).unwrap();
    let e = IpcError::from(themes::import(&Shrunk, &dir, &src, false).unwrap_err());
    assert_eq!(
        e.message,
        "invalid request: a theme file can be at most 65,536 bytes"
    );
}

#[test]
fn a_refused_replace_names_the_file_already_there() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("themes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("theme.json"), "{\"id\":\"moss\"}").unwrap();
    let src = tmp.path().join("Theme.json");
    std::fs::write(&src, "{\"id\":\"moss-two\"}").unwrap();
    let e = IpcError::from(themes::import(&StdFs, &dir, &src, false).unwrap_err());
    assert_eq!(e.kind, ErrorKind::AlreadyExists);
    assert!(e.message.ends_with("theme.json"), "{}", e.message);
    assert_eq!(
        std::fs::read_to_string(dir.join("theme.json")).unwrap(),
        "{\"id\":\"moss\"}"
    );
    themes::import(&StdFs, &dir, &src, true).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("theme.json")).unwrap(),
        "{\"id\":\"moss-two\"}"
    );
}
