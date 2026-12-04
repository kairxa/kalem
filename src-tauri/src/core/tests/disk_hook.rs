use std::sync::{Arc, Mutex};

use crate::core::fs::StdFs;
#[cfg(feature = "sync")]
use crate::core::model::ExternalChange;
use crate::core::project::Disk;
#[cfg(feature = "sync")]
use crate::core::project::Project;
#[cfg(feature = "sync")]
use crate::core::tests::{copy_fixture, open, put};
#[cfg(feature = "sync")]
use crate::core::watch::CoreEvent;

fn subscribed() -> (tempfile::TempDir, Disk, Arc<Mutex<Vec<String>>>) {
    let tmp = tempfile::tempdir().unwrap();
    let mut disk = Disk::new(Arc::new(StdFs), tmp.path());
    let heard = Arc::new(Mutex::new(Vec::new()));
    let heard_in = heard.clone();
    disk.subscribe(Arc::new(move |paths| {
        heard_in
            .lock()
            .unwrap()
            .extend(paths.iter().map(ToString::to_string));
    }));
    (tmp, disk, heard)
}

#[test]
fn hook_hears_every_mutation() {
    let (_tmp, mut disk, heard) = subscribed();
    disk.write("a.md", b"a").unwrap();
    disk.mkdir(".kalem").unwrap();
    disk.install_appended(".kalem/log.csv", b"row\n").unwrap();
    disk.mkdir("sub").unwrap();
    disk.rename("a.md", "sub/b.md").unwrap();
    disk.remove_file("sub/b.md").unwrap();
    disk.remove_dir("sub").unwrap();
    assert_eq!(
        *heard.lock().unwrap(),
        [
            "a.md",
            ".kalem",
            ".kalem/log.csv",
            "sub",
            "a.md",
            "sub/b.md",
            "sub/b.md",
            "sub",
        ]
    );
}

#[test]
fn directory_move_reports_both_subtrees_in_one_hook_call() {
    let tmp = tempfile::tempdir().unwrap();
    let mut disk = Disk::new(Arc::new(StdFs), tmp.path());
    disk.mkdir("before/chapter").unwrap();
    disk.write("before/_folder.yaml", b"folder").unwrap();
    disk.write("before/chapter/scene.md", b"scene").unwrap();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let recorded = heard.clone();
    disk.subscribe(Arc::new(move |paths| {
        recorded
            .lock()
            .unwrap()
            .push(paths.iter().map(ToString::to_string).collect::<Vec<_>>());
    }));
    disk.rename("before", "after").unwrap();
    assert_eq!(
        *heard.lock().unwrap(),
        [[
            "before",
            "after",
            "before/_folder.yaml",
            "after/_folder.yaml",
            "before/chapter",
            "after/chapter",
            "before/chapter/scene.md",
            "after/chapter/scene.md",
        ]]
    );
}

#[test]
fn panicking_hook_is_caught_and_the_write_stands() {
    let tmp = tempfile::tempdir().unwrap();
    let mut disk = Disk::new(Arc::new(StdFs), tmp.path());
    disk.subscribe(Arc::new(|_| {
        panic!("a scheduler bug must not fail the write")
    }));
    disk.write("a.md", b"a").unwrap();
    assert_eq!(std::fs::read(tmp.path().join("a.md")).unwrap(), b"a");
}

#[test]
fn panicking_hook_is_dropped_once_and_flagged_for_a_rescan() {
    let tmp = tempfile::tempdir().unwrap();
    let mut disk = Disk::new(Arc::new(StdFs), tmp.path());
    assert!(!disk.hook_dead());
    let calls = Arc::new(Mutex::new(0));
    let calls_in = calls.clone();
    disk.subscribe(Arc::new(move |_| {
        let n = {
            let mut g = calls_in.lock().unwrap();
            *g += 1;
            *g
        };
        if n == 1 {
            panic!("a poisoned subscriber must not fail every later write")
        }
    }));
    disk.write("a.md", b"a").unwrap();
    disk.write("b.md", b"b").unwrap();
    assert_eq!(
        *calls.lock().unwrap(),
        1,
        "the hook is not called again after its panic"
    );
    assert!(
        disk.hook_dead(),
        "the scheduler must rescan after losing the hook"
    );
    let heard = Arc::new(Mutex::new(Vec::new()));
    let heard_in = heard.clone();
    disk.subscribe(Arc::new(move |paths| {
        heard_in
            .lock()
            .unwrap()
            .extend(paths.iter().map(ToString::to_string));
    }));
    assert!(!disk.hook_dead());
    disk.write("c.md", b"c").unwrap();
    assert_eq!(*heard.lock().unwrap(), ["c.md"]);
}

#[test]
fn hook_is_quiet_until_subscribed_and_after_unsubscribe() {
    let tmp = tempfile::tempdir().unwrap();
    let mut disk = Disk::new(Arc::new(StdFs), tmp.path());
    disk.write("a.md", b"a").unwrap();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let heard_in = heard.clone();
    disk.subscribe(Arc::new(move |paths| {
        heard_in
            .lock()
            .unwrap()
            .extend(paths.iter().map(ToString::to_string));
    }));
    disk.write("b.md", b"b").unwrap();
    disk.unsubscribe();
    disk.write("c.md", b"c").unwrap();
    assert_eq!(*heard.lock().unwrap(), ["b.md"]);
}

#[cfg(feature = "sync")]
#[derive(Clone, PartialEq, Eq, Debug)]
enum Heard {
    Kalem,
    External,
}

#[cfg(feature = "sync")]
const STASIUN: &str = "k7f3q2xd";
#[cfg(feature = "sync")]
const STASIUN_PATH: &str = "manuscript/kedatangan/stasiun.md";

#[cfg(feature = "sync")]
type HeardLog = Arc<Mutex<Vec<(Heard, String)>>>;

#[cfg(feature = "sync")]
fn subscribed_both() -> (tempfile::TempDir, Disk, HeardLog) {
    let tmp = tempfile::tempdir().unwrap();
    let mut disk = Disk::new(Arc::new(StdFs), tmp.path());
    let heard = Arc::new(Mutex::new(Vec::new()));
    let kalem = heard.clone();
    disk.subscribe(Arc::new(move |paths| {
        kalem
            .lock()
            .unwrap()
            .extend(paths.iter().map(|&path| (Heard::Kalem, path.to_owned())));
    }));
    let external = heard.clone();
    disk.subscribe_external(Arc::new(move |paths| {
        external
            .lock()
            .unwrap()
            .extend(paths.iter().map(|&path| (Heard::External, path.to_owned())));
    }));
    (tmp, disk, heard)
}

#[cfg(feature = "sync")]
fn opened_subscribed() -> (tempfile::TempDir, std::path::PathBuf, Project, HeardLog) {
    let (tmp, root) = copy_fixture("en-id");
    let p = open(&root);
    let heard = Arc::new(Mutex::new(Vec::new()));
    let kalem = heard.clone();
    let external = heard.clone();
    p.disk_subscribe(
        Arc::new(move |paths| {
            kalem
                .lock()
                .unwrap()
                .extend(paths.iter().map(|&path| (Heard::Kalem, path.to_owned())));
        }),
        Arc::new(move |paths| {
            external
                .lock()
                .unwrap()
                .extend(paths.iter().map(|&path| (Heard::External, path.to_owned())));
        }),
    );
    (tmp, root, p, heard)
}

#[cfg(feature = "sync")]
#[test]
fn sync_watcher_paths() {
    let (_tmp, root, mut p, heard) = opened_subscribed();
    let abs = root.join(STASIUN_PATH);
    let text = std::fs::read_to_string(&abs)
        .unwrap()
        .replace("Hujan", "Gerimis");
    std::fs::write(&abs, &text).unwrap();
    p.handle_fs_events(std::slice::from_ref(&abs));
    assert_eq!(
        *heard.lock().unwrap(),
        [(Heard::External, STASIUN_PATH.to_string())]
    );
    heard.lock().unwrap().clear();
    let kalem_abs = root.join(".kalem/stats/other.csv");
    std::fs::create_dir_all(kalem_abs.parent().unwrap()).unwrap();
    std::fs::write(&kalem_abs, b"n\n").unwrap();
    p.handle_fs_events(std::slice::from_ref(&kalem_abs));
    assert!(
        heard.lock().unwrap().is_empty(),
        "a .kalem path feeds neither hook: {:?}",
        heard.lock().unwrap()
    );
    let d = p.doc_read(STASIUN).unwrap();
    p.doc_write(STASIUN, "Baru.\n", &d.hash).unwrap();
    heard.lock().unwrap().clear();
    p.handle_fs_events(std::slice::from_ref(&abs));
    assert!(
        heard.lock().unwrap().is_empty(),
        "our own write feeds neither hook: {:?}",
        heard.lock().unwrap()
    );
    let text = std::fs::read_to_string(&abs)
        .unwrap()
        .replace("Baru", "Baru!");
    std::fs::write(&abs, &text).unwrap();
    p.external_changed(std::slice::from_ref(&abs));
    assert!(
        heard.lock().unwrap().is_empty(),
        "sync's own paths feed neither hook: {:?}",
        heard.lock().unwrap()
    );
}

#[cfg(feature = "sync")]
#[test]
fn renamed_file_rewritten_outside_is_reported() {
    let (_tmp, root, mut p, heard) = opened_subscribed();
    p.node_move(STASIUN, "d4p7rt2e", 0).unwrap();
    let rel = "manuscript/departure/stasiun.md";
    let abs = root.join(rel);
    assert!(abs.is_file(), "the move landed the file at {rel}");
    heard.lock().unwrap().clear();
    let echo = p.handle_fs_events(std::slice::from_ref(&abs));
    assert!(echo.is_empty(), "our own rename feeds no event: {echo:?}");
    assert!(
        heard.lock().unwrap().is_empty(),
        "our own rename feeds neither hook: {:?}",
        heard.lock().unwrap()
    );
    let text = std::fs::read_to_string(&abs).unwrap() + "Gerimis turun.\n";
    std::fs::write(&abs, &text).unwrap();
    let events = p.handle_fs_events(std::slice::from_ref(&abs));
    assert_eq!(
        *heard.lock().unwrap(),
        [(Heard::External, rel.to_string())],
        "the outside rewrite fires the external hook"
    );
    assert!(
        events.iter().any(|e| matches!(
            e,
            CoreEvent::External(ExternalChange::DocModified { id, .. }) if id == STASIUN
        )),
        "the rescan sees the new content: {events:?}"
    );
    assert!(
        p.doc_read(STASIUN).unwrap().body.contains("Gerimis turun."),
        "the store holds the rewritten body"
    );
}

#[cfg(feature = "sync")]
#[test]
fn sync_apply_is_quiet() {
    let (tmp, mut disk, heard) = subscribed_both();
    disk.set_quiet(true);
    disk.mkdir(".kalem").unwrap();
    disk.write("q.md", b"q").unwrap();
    disk.mkdir("qdir").unwrap();
    disk.write("qdir/a.md", b"a").unwrap();
    disk.rename("qdir/a.md", "qdir/b.md").unwrap();
    disk.remove_file("qdir/b.md").unwrap();
    disk.remove_dir("qdir").unwrap();
    disk.install_appended(".kalem/q.csv", b"row\n").unwrap();
    assert!(
        heard.lock().unwrap().is_empty(),
        "quiet writes tell nobody: {:?}",
        heard.lock().unwrap()
    );
    assert_eq!(std::fs::read(tmp.path().join("q.md")).unwrap(), b"q");
    assert_eq!(
        std::fs::read(tmp.path().join(".kalem/q.csv")).unwrap(),
        b"row\n"
    );
    disk.set_quiet(false);
    disk.write("loud.md", b"l").unwrap();
    assert_eq!(
        *heard.lock().unwrap(),
        [(Heard::Kalem, "loud.md".to_string())]
    );
}

#[cfg(feature = "sync")]
#[test]
fn sync_reacting_is_other() {
    let (_tmp, mut disk, heard) = subscribed_both();
    disk.react_begin();
    disk.write("r.md", b"r").unwrap();
    disk.react_end();
    assert_eq!(
        *heard.lock().unwrap(),
        [(Heard::External, "r.md".to_string())]
    );
    disk.write("k.md", b"k").unwrap();
    assert_eq!(
        *heard.lock().unwrap(),
        [
            (Heard::External, "r.md".to_string()),
            (Heard::Kalem, "k.md".to_string()),
        ]
    );
    let (_t, root, p, heard) = opened_subscribed();
    let rel = "manuscript/kedatangan/catatan.md";
    put(&root, rel, "---\ntitle: Catatan\n---\nIsi.\n");
    let abs = root.join(rel);
    p.handle_fs_events(std::slice::from_ref(&abs));
    let raw = std::fs::read_to_string(&abs).unwrap();
    assert!(raw.contains("id:"), "reconcile adopted it:\n{raw}");
    assert_eq!(
        *heard.lock().unwrap(),
        [
            (Heard::External, rel.to_string()),
            (Heard::External, rel.to_string()),
        ],
        "the watcher feed plus the adoption write"
    );
}

#[cfg(feature = "sync")]
#[test]
fn sync_kalem_dir_writes_are_kalem() {
    let (_tmp, mut disk, heard) = subscribed_both();
    disk.mkdir(".kalem").unwrap();
    disk.mkdir(".kalem/stats").unwrap();
    heard.lock().unwrap().clear();
    disk.install_appended(".kalem/stats/x.csv", b"n\n").unwrap();
    disk.write(".kalem/x", b"x").unwrap();
    disk.react_begin();
    disk.install_appended(".kalem/stats/x.csv", b"n\nm\n")
        .unwrap();
    disk.write(".kalem/x", b"y").unwrap();
    disk.mkdir(".kalem").unwrap();
    disk.react_end();
    assert_eq!(
        *heard.lock().unwrap(),
        [
            (Heard::Kalem, ".kalem/stats/x.csv".to_string()),
            (Heard::Kalem, ".kalem/x".to_string()),
            (Heard::Kalem, ".kalem/stats/x.csv".to_string()),
            (Heard::Kalem, ".kalem/x".to_string()),
            (Heard::Kalem, ".kalem".to_string()),
        ]
    );
}

#[cfg(feature = "sync")]
#[test]
fn sync_hook_dead_resubscribes() {
    let (_t, root, p, _heard) = opened_subscribed();
    let calls = Arc::new(Mutex::new(0u32));
    let calls_in = calls.clone();
    p.disk_subscribe(
        Arc::new(|_| {}),
        Arc::new(move |_| {
            *calls_in.lock().unwrap() += 1;
            panic!("a scheduler bug must not fail the write")
        }),
    );
    assert!(!p.disk_hooks_dead());
    let rel = "manuscript/kedatangan/catatan.md";
    put(&root, rel, "---\ntitle: Catatan\n---\nIsi.\n");
    let abs = root.join(rel);
    p.external_changed(std::slice::from_ref(&abs));
    assert_eq!(*calls.lock().unwrap(), 1);
    assert!(p.disk_hooks_dead());
    let raw = std::fs::read_to_string(&abs).unwrap();
    assert!(raw.contains("id:"), "the write stands:\n{raw}");
    let rel2 = "manuscript/kedatangan/catatan2.md";
    put(&root, rel2, "---\ntitle: Catatan dua\n---\nIsi.\n");
    let abs2 = root.join(rel2);
    p.external_changed(std::slice::from_ref(&abs2));
    assert_eq!(
        *calls.lock().unwrap(),
        1,
        "the dropped hook is not called again"
    );
    assert!(std::fs::read_to_string(&abs2).unwrap().contains("id:"));
    let heard = Arc::new(Mutex::new(Vec::new()));
    let kalem = heard.clone();
    let external = heard.clone();
    p.disk_subscribe(
        Arc::new(move |paths| {
            kalem
                .lock()
                .unwrap()
                .extend(paths.iter().map(|&path| (Heard::Kalem, path.to_owned())));
        }),
        Arc::new(move |paths| {
            external
                .lock()
                .unwrap()
                .extend(paths.iter().map(|&path| (Heard::External, path.to_owned())));
        }),
    );
    assert!(!p.disk_hooks_dead());
    let rel3 = "manuscript/kedatangan/catatan3.md";
    put(&root, rel3, "---\ntitle: Catatan tiga\n---\nIsi.\n");
    let abs3 = root.join(rel3);
    p.external_changed(std::slice::from_ref(&abs3));
    assert_eq!(
        *heard.lock().unwrap(),
        [(Heard::External, rel3.to_string())]
    );
}
