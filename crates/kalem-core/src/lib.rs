pub mod assets;
pub mod busy;
pub mod calendar;
pub mod codex;
pub mod conflicts;
pub mod counts;
pub mod critic;
pub mod cuttings;
pub mod diff;
pub mod error;
pub mod events;
pub mod export;
pub mod fonts;
pub mod footnotes;
pub mod fs;
pub mod furigana;
pub mod git;
pub mod import;
pub mod lifecycle;
pub mod model;
pub mod names;
pub mod ooxml;
pub mod packs;
#[cfg(target_os = "android")]
pub mod platform;
pub mod project;
pub mod publish_model;
pub mod quote_card;
pub mod recent;
pub mod report;
pub mod research;
pub mod revision;
pub mod safe_io;
mod safe_io_ident;
pub mod search;
pub mod series;
pub mod shown;
pub mod stats;
pub mod store;
pub mod storyboard;
pub mod style;
pub mod sync_model;
#[cfg(any(test, feature = "test-hooks"))]
pub mod test_support;
pub mod themes;
pub mod thesaurus;
pub mod timeline;
#[cfg(all(any(test, feature = "test-hooks"), feature = "sync"))]
pub mod timing_hooks;
pub mod update;
#[cfg(any(test, feature = "test-hooks"))]
pub mod volatile_fs;
pub mod warm;
pub mod watch;
pub mod window;

pub use error::{Error, IpcError, Result};

#[cfg(any(test, feature = "test-hooks"))]
pub fn workspace_root() -> std::path::PathBuf {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("kalem-core sits two levels below workspace root")
        .to_path_buf();
    assert!(
        root.join("Cargo.toml").is_file() && root.join("src-tauri/Cargo.toml").is_file(),
        "invalid workspace root: {}",
        root.display()
    );
    root
}

pub fn log(msg: &str) {
    #[cfg(target_os = "android")]
    crate::platform::log(msg);
    #[cfg(not(target_os = "android"))]
    eprintln!("[kalem] {msg}");
    #[cfg(any(test, feature = "test-hooks"))]
    CAPTURED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push((std::thread::current().id(), msg.to_owned()));
}

#[cfg(any(test, feature = "test-hooks"))]
static CAPTURED: std::sync::Mutex<Vec<(std::thread::ThreadId, String)>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(any(test, feature = "test-hooks"))]
pub fn captured_log() -> Vec<String> {
    CAPTURED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .map(|(_, line)| line.clone())
        .collect()
}

#[cfg(all(any(test, feature = "test-hooks"), feature = "sync"))]
pub fn captured_log_position() -> usize {
    CAPTURED.lock().unwrap_or_else(|p| p.into_inner()).len()
}

#[cfg(all(any(test, feature = "test-hooks"), feature = "sync"))]
pub fn captured_log_for(since: usize, threads: &[std::thread::ThreadId]) -> Vec<String> {
    CAPTURED.lock().unwrap_or_else(|p| p.into_inner())[since..]
        .iter()
        .filter(|(thread, _)| threads.contains(thread))
        .map(|(_, line)| line.clone())
        .collect()
}

#[cfg(test)]
mod tests;

#[cfg(any(test, feature = "test-hooks"))]
pub fn write_generated_ts(name: &str, contents: &str) {
    let dir =
        std::env::var("TS_RS_EXPORT_DIR").expect("TS_RS_EXPORT_DIR is set in .cargo/config.toml");
    std::fs::create_dir_all(&dir).unwrap();
    write_if_changed(&std::path::Path::new(&dir).join(name), contents);
}

#[cfg(any(test, feature = "test-hooks"))]
pub fn write_if_changed(path: &std::path::Path, contents: &str) -> bool {
    if std::fs::read(path).is_ok_and(|old| old == contents.as_bytes()) {
        return false;
    }
    std::fs::write(path, contents).unwrap();
    true
}

#[cfg(test)]
mod gen_tests {
    #[test]
    fn unchanged_generated_files_are_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.ts");
        assert!(super::write_if_changed(&p, "a"));
        let mtime = std::fs::metadata(&p).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(!super::write_if_changed(&p, "a"));
        assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), mtime);
        assert!(super::write_if_changed(&p, "b"));
    }
}
