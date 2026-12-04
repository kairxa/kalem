#![cfg(feature = "sync")]

use std::path::{Path, PathBuf};

use kalem_sync_engine::local::{LocalView, Opaque, Scope};
use kalem_sync_engine::model::{B3, IdentOf, Key};

use super::test_helpers::{copy_fixture, put, put_bytes, render_ident, scene};
use super::{id_line, ident_of, in_scope};
use crate::core::project::Project;

fn scan_all(p: &Project) -> LocalView {
    p.sync_scan(&Scope::All, &Opaque::new())
}

fn holding(path: &str, bytes: &[u8]) -> Opaque {
    let mut opaque = Opaque::new();
    opaque
        .entry(path.to_string())
        .or_default()
        .insert(B3::of(bytes));
    opaque
}

fn entry_of<'a>(view: &'a LocalView, rel: &str) -> &'a kalem_sync_engine::local::LocalEntry {
    view.files.get(rel).unwrap_or_else(|| {
        let keys: Vec<&str> = view.files.keys().map(String::as_str).collect();
        panic!("{rel}: not reported; files: {keys:?}")
    })
}

fn ident_text(got: &IdentOf) -> String {
    render_ident(got)
}

fn assert_blake3(got: Option<B3>, want: Option<B3>, what: &str) {
    let spell = |hash: &Option<B3>| {
        hash.as_ref()
            .map(|b| b.to_b64url())
            .unwrap_or_else(|| "none".to_string())
    };
    assert!(
        got == want,
        "{what}: got {}, want {}",
        spell(&got),
        spell(&want)
    );
}

#[cfg(unix)]
struct Restore {
    path: PathBuf,
    mode: u32,
}

#[cfg(unix)]
impl Restore {
    fn lock(path: &Path) -> Self {
        Self::lock_mode(path, 0o000)
    }

    fn lock_mode(path: &Path, mode: u32) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let old = std::fs::metadata(path).unwrap().permissions().mode();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        Restore {
            path: path.to_path_buf(),
            mode: old,
        }
    }
}

#[cfg(unix)]
impl Drop for Restore {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(self.mode));
    }
}

#[test]
fn a_broken_file_leaves_the_scan_complete() {
    let (_tmp, root) = copy_fixture("en-id");
    let line = "---\nid: j7brok001\ntitle: [unclosed\n---\nBody.\n";
    let none = "---\nid: [unclosed\n---\nBody.\n";
    put(&root, "manuscript/j7/broken-line.md", line);
    put(&root, "manuscript/j7/broken-none.md", none);
    let p = Project::open(&root).unwrap();
    let view = scan_all(&p);
    assert!(view.complete, "a broken file never clears complete");
    for (rel, bytes) in [
        ("manuscript/j7/broken-line.md", line.as_bytes()),
        ("manuscript/j7/broken-none.md", none.as_bytes()),
    ] {
        let found = entry_of(&view, rel);
        assert_eq!(
            ident_text(&found.ident),
            render_ident(&ident_of(rel, bytes)),
            "{rel}: the ident rule's answer"
        );
        assert_blake3(
            found.blake3,
            Some(B3::of(bytes)),
            &format!("{rel}: the broken bytes' hash"),
        );
    }
    assert_eq!(
        ident_text(&view.files["manuscript/j7/broken-line.md"].ident),
        "Unparseable(j7brok001)",
        "the line's id, not none"
    );
    assert_eq!(
        ident_text(&view.files["manuscript/j7/broken-none.md"].ident),
        "Unparseable(none)",
        "no line, no id"
    );
}

#[test]
#[cfg(unix)]
fn a_failed_listing_clears_complete() {
    let (_tmp, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/j7blocked/inner.md",
        &scene("j7blok001", "Inner"),
    );
    put(&root, "manuscript/j7ok/ok.md", &scene("j7ok00001", "Ok"));
    let p = Project::open(&root).unwrap();
    let blocked = root.join("manuscript/j7blocked");
    let _restore = Restore::lock(&blocked);
    if std::fs::read_dir(&blocked).is_ok() {
        eprintln!("skipping a_failed_listing_clears_complete: running as root");
        return;
    }
    let view = scan_all(&p);
    assert!(!view.complete, "a failed listing clears complete");
    assert!(
        view.files.contains_key("manuscript/j7ok/ok.md"),
        "files elsewhere are still reported"
    );
    assert!(
        view.files.contains_key("manuscript/kedatangan/rooftop.md"),
        "the scan didn't abort"
    );
    assert!(
        !view.files.contains_key("manuscript/j7blocked/inner.md"),
        "the skipped subtree stays out"
    );
    let lines: Vec<String> = crate::core::captured_log()
        .into_iter()
        .filter(|line| line.starts_with("sync scan: cannot list"))
        .collect();
    assert!(
        lines
            .iter()
            .any(|line| line.contains(&crate::core::shown::path("manuscript/j7blocked"))),
        "the failed listing is logged by its shape: {lines:?}"
    );
    assert!(
        lines.iter().all(|line| !line.contains("j7blocked")),
        "no line names the folder: {lines:?}"
    );
}

#[test]
fn a_kept_file_reports_its_kept_id() {
    let (_tmp, root) = copy_fixture("en-id");
    put(&root, "manuscript/j7/kept.md", &scene("j7kept001", "Kept"));
    put(
        &root,
        "manuscript/j7kf/_folder.yaml",
        "id: j7kfold01\ntitle: J7\norder: []\n",
    );
    let p = Project::open(&root).unwrap();
    let scene_broken = "---\nid: j7wrong01\ntitle: [unclosed\n---\nBody.\n";
    let folder_broken = "id: j7wrong02\ntitle: [unclosed\n";
    put(&root, "manuscript/j7/kept.md", scene_broken);
    put(&root, "manuscript/j7kf/_folder.yaml", folder_broken);
    let view = scan_all(&p);
    assert!(view.complete, "kept files never clear complete");
    let found = entry_of(&view, "manuscript/j7/kept.md");
    assert_eq!(
        ident_text(&found.ident),
        "Unparseable(j7kept001)",
        "the kept scene's id, not the line's"
    );
    assert_blake3(
        found.blake3,
        Some(B3::of(scene_broken.as_bytes())),
        "the broken bytes' hash",
    );
    let found = entry_of(&view, "manuscript/j7kf/_folder.yaml");
    assert_eq!(
        ident_text(&found.ident),
        "Unparseable(j7kfold01)",
        "the kept folder's id, not the line's"
    );
    assert_blake3(
        found.blake3,
        Some(B3::of(folder_broken.as_bytes())),
        "the broken bytes' hash",
    );
}

#[test]
fn a_kept_file_without_an_id_reports_none() {
    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j7n/noid.md";
    let bytes = b"---\ntitle: Held\n---\nBody.\n";
    put_bytes(&root, rel, bytes);
    let p = Project::open_seeded(&root, holding(rel, bytes)).unwrap();
    assert_eq!(std::fs::read(root.join(rel)).unwrap(), bytes, "held");
    let broken = b"---\ntitle: [unclosed\n---\nBody.\n";
    put_bytes(&root, rel, broken);
    let view = p.sync_scan(&Scope::All, &holding(rel, bytes));
    let found = entry_of(&view, rel);
    assert_eq!(
        ident_text(&found.ident),
        "Unparseable(none)",
        "the kept version carried no id"
    );
    assert_blake3(found.blake3, Some(B3::of(broken)), "the broken bytes' hash");
}

#[test]
#[cfg(unix)]
fn an_unreadable_file_is_present_without_a_hash() {
    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j7/unreadable.md";
    let bytes = scene("j7unrd001", "Unreadable");
    put(&root, rel, &bytes);
    let p = Project::open(&root).unwrap();
    let fresh = "manuscript/j7/unreadable-new.md";
    put_bytes(&root, fresh, b"---\ntitle: New\n---\nBody.\n");
    let _restore = Restore::lock(&root.join(rel));
    let _restore_fresh = Restore::lock(&root.join(fresh));
    let outside = "notes-locked.txt";
    put(&root, outside, "notes");
    let _restore_outside = Restore::lock(&root.join(outside));
    if std::fs::read(root.join(rel)).is_ok() {
        eprintln!("skipping an_unreadable_file_is_present_without_a_hash: running as root");
        return;
    }
    let view = scan_all(&p);
    assert!(view.complete, "an unreadable file never clears complete");
    let found = entry_of(&view, rel);
    assert_blake3(found.blake3, None, "no hash without a read");
    assert_eq!(
        found.size,
        bytes.len() as u64,
        "the size still comes from the metadata"
    );
    assert_eq!(
        ident_text(&found.ident),
        "Unparseable(j7unrd001)",
        "the kept id from the store's node"
    );
    let found = entry_of(&view, fresh);
    assert_blake3(found.blake3, None, "no hash without a read");
    assert_eq!(
        ident_text(&found.ident),
        "Unparseable(none)",
        "no node, no id, still present"
    );
    let found = entry_of(&view, outside);
    assert_blake3(found.blake3, None, "no hash without a read");
    assert_eq!(
        ident_text(&found.ident),
        "Out",
        "unreadable outside the scope"
    );
}

#[test]
fn the_scan_announces_what_its_rescan_found() {
    use std::sync::{Arc, Mutex};

    use crate::core::watch::CoreEvent;

    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j7/announced.md";
    put(&root, rel, &scene("j7anno001", "Announced"));
    let mut p = Project::open(&root).unwrap();
    let events: Arc<Mutex<Vec<CoreEvent>>> = Arc::default();
    let sink = events.clone();
    p.set_sink(Arc::new(move |e| sink.lock().unwrap().push(e)));
    put(&root, rel, &scene("j7anno001", "Announced again"));
    let _ = scan_all(&p);
    let got = events.lock().unwrap();
    assert!(
        got.iter().any(|e| matches!(e, CoreEvent::External(_))),
        "the edit the scan found reaches the editor; events: {}",
        got.len()
    );
}

#[test]
fn the_shared_scan_announces_through_the_shared_sink() {
    use std::sync::{Arc, Mutex};

    use crate::core::watch::CoreEvent;

    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j7/announced.md";
    put(&root, rel, &scene("j7anno002", "Announced"));
    let p = Project::open(&root).unwrap();
    let events: Arc<Mutex<Vec<CoreEvent>>> = Arc::default();
    let sink = events.clone();
    p.shared()
        .set_sink(Arc::new(move |e| sink.lock().unwrap().push(e)));
    put(&root, rel, &scene("j7anno002", "Announced again"));
    let _ = p.shared().sync_scan(&Scope::All, &Opaque::new());
    let got = events.lock().unwrap();
    assert!(
        got.iter().any(|e| matches!(e, CoreEvent::External(_))),
        "the edit the shared scan found reaches the shared sink; events: {}",
        got.len()
    );
}

#[test]
fn never_sync_paths_are_not_reported() {
    let (_tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    put(&root, ".git/x", "git");
    put(&root, ".kalem/local/x", "local");
    put(&root, ".kalem/kept/old/x", "old");
    put(&root, "draft.kalem-tmp", "tmp");
    put(
        &root,
        "manuscript/j7/x.sync-conflict-20260101-010101.md",
        &scene("j7sync001", "Copy"),
    );
    put(&root, ".kalem/ai/x", "ai");
    put(&root, "notes.txt", "notes");
    let view = scan_all(&p);
    for rel in [
        ".git/x",
        ".kalem/local/x",
        ".kalem/kept/old/x",
        "draft.kalem-tmp",
        "manuscript/j7/x.sync-conflict-20260101-010101.md",
    ] {
        assert!(
            !view.files.contains_key(rel),
            "{rel}: never-sync, not reported"
        );
    }
    for rel in [".kalem/ai/x", "notes.txt"] {
        let found = entry_of(&view, rel);
        assert_eq!(ident_text(&found.ident), "Out", "{rel}: out of scope");
    }
}

#[test]
fn stashes_list_keys_only() {
    let (_tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    let id = "a".repeat(26);
    let stash = format!(".kalem/kept/stash/{id}");
    put_bytes(&root, &stash, b"stash-bytes");
    put_bytes(&root, ".kalem/kept/stash/junk", b"junk");
    let view = scan_all(&p);
    let key = Key::parse(&format!("f/{id}")).expect("a stash key");
    assert_eq!(view.stashes.len(), 1, "the key alone, never the junk name");
    assert_blake3(
        view.stashes.get(&key).copied(),
        Some(B3::of(b"stash-bytes")),
        "the stash's bytes' hash",
    );
    assert!(!view.files.contains_key(&stash), "a stash is never a file");
    assert!(
        !view.files.contains_key(".kalem/kept/stash/junk"),
        "junk is neither a stash nor a file"
    );
}

#[test]
fn reconcile_runs_first() {
    {
        let (_tmp, root) = copy_fixture("en-id");
        let p = Project::open(&root).unwrap();
        let rel = "manuscript/j7r/adopt.md";
        put_bytes(&root, rel, b"---\ntitle: Adopt\n---\nBody.\n");
        let view = scan_all(&p);
        let found = entry_of(&view, rel);
        let IdentOf::Id(id) = &found.ident else {
            panic!("adopted file reads as {}", ident_text(&found.ident));
        };
        let now = std::fs::read(root.join(rel)).unwrap();
        assert_eq!(
            id_line(rel, &now).as_deref(),
            Some(id.as_str()),
            "the file carries the reported id"
        );
    }
    {
        let (_tmp, root) = copy_fixture("en-id");
        let p = Project::open(&root).unwrap();
        let rel = "manuscript/j7r/held.md";
        let bytes = b"---\ntitle: Held\n---\nBody.\n";
        put_bytes(&root, rel, bytes);
        let view = p.sync_scan(&Scope::All, &holding(rel, bytes));
        let found = entry_of(&view, rel);
        assert_eq!(ident_text(&found.ident), "NoId", "held files stay plain");
        assert_eq!(
            std::fs::read(root.join(rel)).unwrap(),
            bytes,
            "the hold wrote nothing"
        );
    }
}

#[test]
fn the_view_names_the_project_and_the_disk() {
    let (_tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    let view = scan_all(&p);
    assert_eq!(
        view.project_id.as_deref(),
        Some("p3x8c1qe"),
        "the fixture's project id"
    );
    assert_eq!(
        view.case_insensitive,
        root.join("KALEM.YAML").exists(),
        "the disk's own answer"
    );
}

#[test]
fn onedrive_copies_are_not_reported() {
    use std::sync::Arc;

    use crate::core::fs::StdFs;

    {
        let (tmp, root) = copy_fixture("en-id");
        let od = tmp.path().to_string_lossy().into_owned();
        let env = move |k: &str| (k == "OneDrive").then(|| od.clone());
        let p = Project::open_env_seeded(
            Arc::new(StdFs),
            &root,
            &env,
            false,
            Opaque::new(),
            std::collections::BTreeMap::new(),
        )
        .unwrap();
        assert!(p.lock().disk.onedrive, "the fixture is under OneDrive");
        p.set_syncs_through_kalem(false);
        put(
            &root,
            "manuscript/j7od/rooftop.md",
            &scene("j7oned001", "Roof"),
        );
        put_bytes(
            &root,
            "manuscript/j7od/rooftop-MYPC1.md",
            b"---\nid: j7oned001\ntitle: Roof\n---\nOther body.\n",
        );
        let view = scan_all(&p);
        assert!(
            !view.files.contains_key("manuscript/j7od/rooftop-MYPC1.md"),
            "the OneDrive copy is excluded"
        );
        let found = entry_of(&view, "manuscript/j7od/rooftop.md");
        assert_eq!(
            ident_text(&found.ident),
            "Id(j7oned001)",
            "the original is reported"
        );
    }
    {
        let (tmp, root) = copy_fixture("en-id");
        let od = tmp.path().to_string_lossy().into_owned();
        let env = move |k: &str| (k == "OneDrive").then(|| od.clone());
        let p = Project::open_env_seeded(
            Arc::new(StdFs),
            &root,
            &env,
            false,
            Opaque::new(),
            std::collections::BTreeMap::new(),
        )
        .unwrap();
        assert!(p.lock().disk.onedrive, "the fixture is under OneDrive");
        p.set_syncs_through_kalem(true);
        put(
            &root,
            "manuscript/j7od/rooftop.md",
            &scene("j7oned001", "Roof"),
        );
        put_bytes(
            &root,
            "manuscript/j7od/rooftop-MYPC1.md",
            b"---\nid: j7oned001\ntitle: Roof\n---\nOther body.\n",
        );
        let view = scan_all(&p);
        let copy = "manuscript/j7od/rooftop-MYPC1.md";
        assert!(
            view.files.contains_key(copy),
            "with the switch on the lookalike is reported"
        );
        assert!(
            ident_text(&entry_of(&view, copy).ident).starts_with("Id("),
            "the lookalike reports as a scene"
        );
    }
    {
        let (_tmp, root) = copy_fixture("en-id");
        let p = Project::open(&root).unwrap();
        assert!(!p.lock().disk.onedrive, "no OneDrive here");
        put(
            &root,
            "manuscript/j7od/rooftop.md",
            &scene("j7oned001", "Roof"),
        );
        put_bytes(
            &root,
            "manuscript/j7od/rooftop-MYPC1.md",
            b"---\nid: j7oned001\ntitle: Roof\n---\nOther body.\n",
        );
        let view = scan_all(&p);
        assert!(
            view.files.contains_key("manuscript/j7od/rooftop-MYPC1.md"),
            "without OneDrive the copy is reported"
        );
    }
}

#[test]
#[cfg(unix)]
fn an_unreadable_stash_clears_complete() {
    let (_tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    let id = "a".repeat(26);
    let stash = format!(".kalem/kept/stash/{id}");
    put_bytes(&root, &stash, b"stash-bytes");
    let _restore = Restore::lock(&root.join(&stash));
    if std::fs::read(root.join(&stash)).is_ok() {
        eprintln!("skipping an_unreadable_stash_clears_complete: running as root");
        return;
    }
    let view = scan_all(&p);
    let key = Key::parse(&format!("f/{id}")).expect("a stash key");
    assert!(
        !view.stashes.contains_key(&key),
        "the unreadable stash is not listed"
    );
    assert!(!view.complete, "an unreadable stash clears complete");
}

#[test]
fn a_failed_reconcile_clears_complete() {
    let (_tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    std::fs::rename(root.join("manuscript"), root.join("manuscript-away")).unwrap();
    let view = scan_all(&p);
    assert!(!view.complete, "a reconcile that failed clears complete");
}

#[test]
#[cfg(unix)]
fn a_duplicate_reconcile_could_not_fix_reports_unparseable() {
    let (_tmp, root) = copy_fixture("en-id");
    let id = "j8f7000012345678";
    let winner = "manuscript/j7f7a/win.md";
    let loser_dir = root.join("manuscript/j7f7b");
    let loser = "manuscript/j7f7b/lose.md";
    put(&root, winner, &scene(id, "Winner"));
    put(&root, loser, &scene(id, "Loser"));
    let _restore = Restore::lock_mode(&loser_dir, 0o555);
    if std::fs::write(loser_dir.join("probe"), b"x").is_ok() {
        let _ = std::fs::remove_file(loser_dir.join("probe"));
        eprintln!(
            "skipping a_duplicate_reconcile_could_not_fix_reports_unparseable: running as root"
        );
        return;
    }
    let p = Project::open(&root).unwrap();
    let view = scan_all(&p);
    assert_eq!(
        render_ident(&entry_of(&view, winner).ident),
        format!("Id({id})"),
        "the holder keeps the id"
    );
    assert_eq!(
        render_ident(&entry_of(&view, loser).ident),
        format!("Unparseable({id})"),
        "the loser reconcile could not fix is held"
    );
}

#[test]
fn a_settled_duplicate_pair_reports_both_ids() {
    let (_tmp, root) = copy_fixture("en-id");
    let id = "j8t5000012345678";
    let winner = "manuscript/j7t5a/win.md";
    let loser = "manuscript/j7t5b/lose.md";
    put(&root, winner, &scene(id, "Winner"));
    put(&root, loser, &scene(id, "Loser"));
    let p = Project::open(&root).unwrap();
    let view = scan_all(&p);
    assert_eq!(
        render_ident(&entry_of(&view, winner).ident),
        format!("Id({id})"),
        "the holder keeps the id"
    );
    let adopted = std::fs::read(root.join(loser)).unwrap();
    let adopted_id = id_line(loser, &adopted).expect("the loser was adopted with a fresh id");
    assert_ne!(adopted_id, id, "the adopted id differs");
    assert_eq!(
        render_ident(&entry_of(&view, loser).ident),
        format!("Id({adopted_id})"),
        "the loser reports its adopted id"
    );
}

#[test]
#[cfg(unix)]
fn a_walk_failure_outside_reconcile_scope_clears_complete() {
    let (_tmp, root) = copy_fixture("en-id");
    let blocked = root.join("drafts/blocked");
    std::fs::create_dir_all(&blocked).unwrap();
    put(&root, "drafts/blocked/note.md", "hello\n");
    let _restore = Restore::lock(&blocked);
    if std::fs::read_dir(&blocked).is_ok() {
        eprintln!("skipping a_walk_failure_outside_reconcile_scope_clears_complete: root");
        return;
    }
    let p = Project::open(&root).unwrap();
    let view = scan_all(&p);
    assert!(!view.complete, "the walk's failed listing clears complete");
}

#[test]
fn a_failed_reconcile_holds_every_scene() {
    let (_tmp, root) = copy_fixture("en-id");
    let held = "trash/j8hold/old.md";
    let id = "j8hold001";
    put(&root, held, &scene(id, "Old"));
    let p = Project::open(&root).unwrap();
    let plain = "trash/j8hold/plain.md";
    put(&root, plain, "Just body.\n");
    std::fs::rename(root.join("manuscript"), root.join("manuscript-away")).unwrap();
    let view = scan_all(&p);
    assert!(
        !view.complete,
        "a reconcile that failed twice clears complete"
    );
    assert_eq!(
        render_ident(&entry_of(&view, held).ident),
        format!("Unparseable({id})"),
        "the settled scene is held with its line's id"
    );
    assert_eq!(
        render_ident(&entry_of(&view, plain).ident),
        "Unparseable(none)",
        "the id-less file is held with no id"
    );
    assert_eq!(
        render_ident(&entry_of(&view, "kalem.yaml").ident),
        "Out",
        "out of scope, as usual"
    );
    assert_eq!(
        render_ident(&entry_of(&view, "manuscript-away/kedatangan/rooftop.md").ident),
        "Out",
        "the renamed-away tree is out of scope, as usual"
    );
    for (rel, entry) in &view.files {
        if in_scope(rel) {
            assert!(
                matches!(entry.ident, IdentOf::Unparseable { .. }),
                "{rel}: every in-scope file is held"
            );
        } else {
            assert_eq!(
                render_ident(&entry.ident),
                "Out",
                "{rel}: out of scope, as usual"
            );
        }
    }
}

#[test]
fn a_conflict_named_scene_is_reported() {
    let (_tmp, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/My conflicted copy.md",
        &scene("j8cnf0001", "Conflicted"),
    );
    put(
        &root,
        "manuscript/notes.sync-conflict-draft.md",
        &scene("j8cnf0002", "Draft"),
    );
    put(
        &root,
        "manuscript/old conflicted copy/scene.md",
        &scene("j8cnf0004", "Inside"),
    );
    put_bytes(&root, ".kalem/kept/x.md", b"kept-bytes");
    put_bytes(&root, ".git/x.md", b"git-bytes");
    put_bytes(&root, "manuscript/note.md~", b"backup-bytes");
    let p = Project::open(&root).unwrap();
    put(
        &root,
        "manuscript/rooftop.sync-conflict-20240101-120000-ABC1234.md",
        &scene("j8cnf0003", "Exact"),
    );
    let view = scan_all(&p);
    assert_eq!(
        ident_text(&entry_of(&view, "manuscript/My conflicted copy.md").ident),
        "Id(j8cnf0001)",
        "the conflict-named scene is reported with its id"
    );
    assert_eq!(
        ident_text(&entry_of(&view, "manuscript/notes.sync-conflict-draft.md").ident),
        "Id(j8cnf0002)",
        "the bogus-conflict-stamp scene is reported with its id"
    );
    assert_eq!(
        ident_text(&entry_of(&view, "manuscript/old conflicted copy/scene.md").ident),
        "Id(j8cnf0004)",
        "a scene inside a conflict-named folder is reported with its id"
    );
    for gone in [
        ".kalem/kept/x.md",
        ".git/x.md",
        "manuscript/note.md~",
        "manuscript/rooftop.sync-conflict-20240101-120000-ABC1234.md",
    ] {
        assert!(
            !view.files.contains_key(gone),
            "{gone}: every other never-sync reason still skips"
        );
    }
}

#[test]
fn open_reports_open_time_adoptions_on_the_first_scan() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let p = Project::create(root, "Adopt").unwrap();
    let _ = scan_all(&p);
    let before = b"---\ntitle: Closed\n---\nHeld.\n";
    put_bytes(root, "manuscript/c.md", before);
    drop(p);
    let edited = b"---\ntitle: Closed\n---\nHeld.\nMore.\n";
    put_bytes(root, "manuscript/c.md", edited);
    let p = Project::open(root).unwrap();
    let view = scan_all(&p);
    let got = view
        .adopted
        .iter()
        .find(|a| a.path == "manuscript/c.md")
        .expect("the open-time adoption is reported");
    assert!(
        got.before == B3::of(edited),
        "the before-hash is the edited bytes'"
    );
    let after = std::fs::read(root.join("manuscript/c.md")).unwrap();
    assert_eq!(
        id_line("manuscript/c.md", &after).as_deref(),
        Some(got.id.as_str()),
        "the reported id is the id the file now carries"
    );
    let again = scan_all(&p);
    assert!(
        again.adopted.is_empty(),
        "a second scan reports nothing more"
    );
}

#[test]
fn pending_adoption_reports_dedupe_by_path() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let p = Project::create(root, "Adopt").unwrap();
    let _ = scan_all(&p);
    let before = b"---\ntitle: Closed\n---\nHeld.\n";
    put_bytes(root, "manuscript/c.md", before);
    drop(p);
    let edited = b"---\ntitle: Closed\n---\nHeld.\nMore.\n";
    put_bytes(root, "manuscript/c.md", edited);
    let p = Project::open(root).unwrap();
    let rewritten = b"---\ntitle: Closed\n---\nHeld.\nMore.\nAgain.\n";
    put_bytes(root, "manuscript/c.md", rewritten);
    let view = scan_all(&p);
    assert!(
        view.adopted.len() == 1 && view.adopted[0].path == "manuscript/c.md",
        "one report, the rescan's: {:?}",
        view.adopted.iter().map(|a| &a.path).collect::<Vec<_>>()
    );
    let after = std::fs::read(root.join("manuscript/c.md")).unwrap();
    assert_eq!(
        id_line("manuscript/c.md", &after).as_deref(),
        Some(view.adopted[0].id.as_str()),
        "the reported id is the id the file now carries"
    );
    assert!(
        view.adopted[0].before == B3::of(rewritten),
        "the before-hash is the rewritten bytes'"
    );
}

#[test]
fn a_failed_rescan_adopts_nothing_and_loses_no_pending_report() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let p = Project::create(root, "Adopt").unwrap();
    let _ = scan_all(&p);
    let before = b"---\ntitle: Closed\n---\nHeld.\n";
    put_bytes(root, "manuscript/c.md", before);
    drop(p);
    let edited = b"---\ntitle: Closed\n---\nHeld.\nMore.\n";
    put_bytes(root, "manuscript/c.md", edited);
    let p = Project::open(root).unwrap();
    let awaiting = b"---\ntitle: Fresh\n---\nNew.\n";
    put_bytes(root, "manuscript/f.md", awaiting);
    std::fs::rename(root.join("manuscript"), root.join("manuscript-away")).unwrap();
    let failed = scan_all(&p);
    assert!(
        !failed.complete,
        "a reconcile that failed twice clears complete"
    );
    assert!(
        failed.adopted.is_empty(),
        "a failed rescan reports nothing: {:?}",
        failed.adopted.iter().map(|a| &a.path).collect::<Vec<_>>()
    );
    let kept = std::fs::read(root.join("manuscript-away/f.md")).unwrap();
    assert_eq!(
        kept, awaiting,
        "a failed rescan writes no id into the awaiting file"
    );
    std::fs::rename(root.join("manuscript-away"), root.join("manuscript")).unwrap();
    let view = scan_all(&p);
    assert!(view.complete, "the retry reconciles");
    let mut paths: Vec<&str> = view.adopted.iter().map(|a| a.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        vec!["manuscript/c.md", "manuscript/f.md"],
        "the retry reports the kept pending report and the fresh adoption"
    );
    let fresh = view
        .adopted
        .iter()
        .find(|a| a.path == "manuscript/f.md")
        .expect("the fresh adoption is reported");
    assert!(
        fresh.before == B3::of(awaiting),
        "the fresh report carries the awaiting bytes' hash"
    );
    let open_kept = view
        .adopted
        .iter()
        .find(|a| a.path == "manuscript/c.md")
        .expect("the pending open-time report survives the failure");
    assert!(
        open_kept.before == B3::of(edited),
        "the kept report still carries the open-time bytes' hash"
    );
}

struct RaceFs {
    hook: std::sync::Mutex<Option<RaceHook>>,
}

type RaceHook = Box<dyn FnOnce(&Path) + Send>;

impl RaceFs {
    fn new(hook: impl FnOnce(&Path) + Send + 'static) -> Self {
        Self {
            hook: std::sync::Mutex::new(Some(Box::new(hook))),
        }
    }
}

impl crate::core::fs::ProjectFs for RaceFs {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        if path.file_name().is_some_and(|n| n == "big.bin") {
            let hook = self.hook.lock().unwrap().take();
            if let Some(hook) = hook {
                let before = crate::core::fs::StdFs.read(path);
                hook(path);
                return before;
            }
        }
        crate::core::fs::StdFs.read(path)
    }
    fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        crate::core::fs::StdFs.write_synced(path, data)
    }
    fn rename_once(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        crate::core::fs::StdFs.rename_once(from, to)
    }
    fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
        crate::core::fs::StdFs.sync_dir(dir)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        crate::core::fs::StdFs.create_dir_all(path)
    }
    fn append(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        crate::core::fs::StdFs.append(path, data)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<crate::core::fs::Entry>> {
        crate::core::fs::StdFs.list(dir)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        crate::core::fs::StdFs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        crate::core::fs::StdFs.remove_dir(path)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Option<crate::core::fs::Entry>> {
        crate::core::fs::StdFs.stat(path)
    }
    fn is_link(&self, path: &Path) -> std::io::Result<bool> {
        crate::core::fs::StdFs.is_link(path)
    }
    fn remove_link(&self, path: &Path) -> std::io::Result<()> {
        crate::core::fs::StdFs.remove_link(path)
    }
    fn watch(
        &self,
        root: &Path,
        on_change: crate::core::fs::WatchFn,
    ) -> std::io::Result<crate::core::fs::WatchGuard> {
        crate::core::fs::StdFs.watch(root, on_change)
    }
}

fn big_book(fill: u8, fs: Arc<RaceFs>) -> (tempfile::TempDir, PathBuf, Project) {
    let (tmp, root) = copy_fixture("en-id");
    put_bytes(&root, "research/big.bin", &vec![fill; 2 * 1024 * 1024]);
    let p = Project::open_env_seeded(
        fs,
        &root,
        &|_| None,
        false,
        Opaque::new(),
        Default::default(),
    )
    .unwrap();
    (tmp, root, p)
}

use std::sync::Arc;

#[test]
fn a_large_file_replaced_mid_read_never_pairs_the_old_hash() {
    let replacement = vec![7u8; 3 * 1024 * 1024];
    let new = replacement.clone();
    let fs = Arc::new(RaceFs::new(move |path| {
        std::fs::write(path, &new).unwrap();
    }));
    let (_tmp, _root, p) = big_book(1, fs.clone());
    *fs.hook.lock().unwrap() = Some(Box::new(move |path: &Path| {
        std::fs::write(path, &replacement).unwrap();
    }));
    let view = p.shared().sync_scan(&Scope::All, &Opaque::new());
    let got = view
        .files
        .get("research/big.bin")
        .expect("the file is reported");
    assert!(
        got.blake3 == Some(B3::of(&vec![7u8; 3 * 1024 * 1024])),
        "the scan reports the replacement's hash"
    );
    assert_eq!(got.size, 3 * 1024 * 1024, "with its size");
}

#[test]
fn a_large_file_deleted_mid_read_stays_present_and_unreadable() {
    let fs = Arc::new(RaceFs::new(|_| {}));
    let (_tmp, _root, p) = big_book(1, fs.clone());
    *fs.hook.lock().unwrap() = Some(Box::new(|path: &Path| {
        std::fs::remove_file(path).unwrap();
    }));
    let view = p.shared().sync_scan(&Scope::All, &Opaque::new());
    let got = view
        .files
        .get("research/big.bin")
        .expect("a listed file is never dropped");
    assert!(got.blake3.is_none(), "present and unreadable");
    assert!(view.complete, "the view stays complete");
}

fn counting_book() -> (
    tempfile::TempDir,
    PathBuf,
    Project,
    Arc<std::sync::atomic::AtomicU64>,
) {
    let reads = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let (tmp, root) = copy_fixture("en-id");
    put_bytes(&root, "research/big.bin", &vec![1u8; 2 * 1024 * 1024]);
    struct CountFs(Arc<std::sync::atomic::AtomicU64>, RaceFs);
    impl crate::core::fs::ProjectFs for CountFs {
        fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            if path.file_name().is_some_and(|n| n == "big.bin") {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            self.1.read(path)
        }
        fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
            self.1.write_synced(path, data)
        }
        fn rename_once(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            self.1.rename_once(from, to)
        }
        fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
            self.1.sync_dir(dir)
        }
        fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
            self.1.create_dir_all(path)
        }
        fn append(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
            self.1.append(path, data)
        }
        fn list(&self, dir: &Path) -> std::io::Result<Vec<crate::core::fs::Entry>> {
            self.1.list(dir)
        }
        fn remove_file(&self, path: &Path) -> std::io::Result<()> {
            self.1.remove_file(path)
        }
        fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
            self.1.remove_dir(path)
        }
        fn stat(&self, path: &Path) -> std::io::Result<Option<crate::core::fs::Entry>> {
            self.1.stat(path)
        }
        fn is_link(&self, path: &Path) -> std::io::Result<bool> {
            self.1.is_link(path)
        }
        fn remove_link(&self, path: &Path) -> std::io::Result<()> {
            self.1.remove_link(path)
        }
        fn watch(
            &self,
            root: &Path,
            on_change: crate::core::fs::WatchFn,
        ) -> std::io::Result<crate::core::fs::WatchGuard> {
            self.1.watch(root, on_change)
        }
    }
    let p = Project::open_env_seeded(
        Arc::new(CountFs(reads.clone(), RaceFs::new(|_| {}))),
        &root,
        &|_| None,
        false,
        Opaque::new(),
        Default::default(),
    )
    .unwrap();
    (tmp, root, p, reads)
}

fn clock_ahead(ahead: std::time::Duration) -> Arc<dyn Fn() -> std::time::SystemTime + Send + Sync> {
    Arc::new(move || std::time::SystemTime::now() + ahead)
}

#[test]
fn the_scan_cache_skips_an_unchanged_large_file_and_keeps_the_view() {
    use crate::core::project::syncapply::ScanCache;
    use std::sync::atomic::Ordering;
    let (_tmp, _root, p, reads) = counting_book();
    let mut cache = ScanCache::default();
    cache.clock = Some(clock_ahead(std::time::Duration::from_secs(10)));
    let shared = p.shared();
    let first = shared.sync_scan_cached(&Scope::All, &Opaque::new(), &mut cache);
    assert_eq!(cache.len(), 1, "the large file is cached");
    let before = reads.load(Ordering::SeqCst);
    let second = shared.sync_scan_cached(&Scope::All, &Opaque::new(), &mut cache);
    assert_eq!(
        reads.load(Ordering::SeqCst),
        before,
        "no read of the cached file"
    );
    let uncached = shared.sync_scan(&Scope::All, &Opaque::new());
    for view in [&second, &uncached] {
        let (a, b) = (
            &first.files["research/big.bin"],
            &view.files["research/big.bin"],
        );
        assert!(a.blake3 == b.blake3 && a.size == b.size, "the same entry");
        assert_eq!(first.files.len(), view.files.len(), "the same files");
    }
}

#[test]
fn the_scan_cache_rereads_a_racy_or_changed_or_evicted_file() {
    use crate::core::project::syncapply::ScanCache;
    use std::sync::atomic::Ordering;
    let (_tmp, root, p, reads) = counting_book();
    let shared = p.shared();
    let mtime = std::fs::metadata(root.join("research/big.bin"))
        .unwrap()
        .modified()
        .unwrap();
    let mut racy = ScanCache::default();
    racy.clock = Some(std::sync::Arc::new(move || {
        mtime + std::time::Duration::from_secs(1)
    }));
    let _ = shared.sync_scan_cached(&Scope::All, &Opaque::new(), &mut racy);
    let before = reads.load(Ordering::SeqCst);
    let _ = shared.sync_scan_cached(&Scope::All, &Opaque::new(), &mut racy);
    assert!(
        reads.load(Ordering::SeqCst) > before,
        "a racy entry is read again"
    );
    let mut cache = ScanCache::default();
    cache.clock = Some(clock_ahead(std::time::Duration::from_secs(10)));
    let _ = shared.sync_scan_cached(&Scope::All, &Opaque::new(), &mut cache);
    cache.evict("research");
    let before = reads.load(Ordering::SeqCst);
    let _ = shared.sync_scan_cached(&Scope::All, &Opaque::new(), &mut cache);
    assert!(
        reads.load(Ordering::SeqCst) > before,
        "an evicted folder is read again"
    );
    let path = root.join("research/big.bin");
    std::fs::write(&path, vec![2u8; 2 * 1024 * 1024]).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(later)
        .unwrap();
    let before = reads.load(Ordering::SeqCst);
    let view = shared.sync_scan_cached(&Scope::All, &Opaque::new(), &mut cache);
    assert!(
        reads.load(Ordering::SeqCst) > before,
        "a new mtime is read again"
    );
    assert!(
        view.files["research/big.bin"].blake3 == Some(B3::of(&vec![2u8; 2 * 1024 * 1024])),
        "and its new hash reported"
    );
}

#[test]
fn a_closed_book_is_not_scanned_or_read() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    const NEW: &str = "manuscript/baru.md";
    const BODY: &str = "---\ntitle: Baru\n---\nIsi.\n";
    let book = || {
        let (tmp, root) = copy_fixture("en-id");
        let mut p = Project::open(&root).unwrap();
        let events = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&events);
        p.set_sink(Arc::new(move |_| {
            seen.fetch_add(1, Ordering::SeqCst);
        }));
        put(&root, NEW, BODY);
        (tmp, root, p, events)
    };
    let (_tmp_open, root_open, open, events_open) = book();
    let view = scan_all(&open);
    assert!(view.complete);
    assert!(view.files.contains_key(NEW), "the open book reports it");
    assert!(
        view.adopted.iter().any(|a| a.path == NEW),
        "this scan's reconcile adopted it"
    );
    assert_ne!(
        std::fs::read_to_string(root_open.join(NEW)).unwrap(),
        BODY,
        "the open book's reconcile adopts it"
    );
    assert!(events_open.load(Ordering::SeqCst) > 0, "and announces it");
    let read = open.sync_read(&[NEW.to_string()]);
    assert!(read[0].bytes.is_some(), "the open book reads it");
    let (_tmp, root, closed, events) = book();
    let shared = closed.shared();
    closed.close().unwrap();
    let before = events.load(Ordering::SeqCst);
    let view = shared.sync_scan(&Scope::All, &Opaque::new());
    assert!(!view.complete, "the closed book's view is incomplete");
    assert!(view.files.is_empty() && view.stashes.is_empty() && view.adopted.is_empty());
    assert!(view.project_id.is_none());
    assert_eq!(
        std::fs::read_to_string(root.join(NEW)).unwrap(),
        BODY,
        "no reconcile ran on the closed book"
    );
    assert_eq!(events.load(Ordering::SeqCst), before, "no event went out");
    let read = shared.sync_read(&[NEW.to_string(), "kalem.yaml".to_string()]);
    assert_eq!(read.len(), 2);
    assert!(read.iter().all(|file| file.bytes.is_none()), "nothing read");
    assert_eq!(read[0].path, NEW, "in request order");
}

#[test]
fn a_close_racing_the_scan_s_check_stops_it_in_the_hold() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    const NEW: &str = "manuscript/baru.md";
    const BODY: &str = "---\ntitle: Baru\n---\nIsi.\n";
    let (_tmp, root) = copy_fixture("en-id");
    let mut p = Project::open(&root).unwrap();
    let events = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&events);
    p.set_sink(Arc::new(move |_| {
        seen.fetch_add(1, Ordering::SeqCst);
    }));
    put(&root, NEW, BODY);
    let shared = p.shared();
    *shared.before_reconcile.lock().unwrap() =
        Some(Arc::new(|shared: &crate::core::project::Shared| {
            shared.clear_open_for_test();
        }));
    let view = shared.sync_scan(&Scope::All, &Opaque::new());
    assert!(!view.complete && view.files.is_empty() && view.adopted.is_empty());
    assert_eq!(
        std::fs::read_to_string(root.join(NEW)).unwrap(),
        BODY,
        "no reconcile ran past the close"
    );
    assert_eq!(events.load(Ordering::SeqCst), 0, "no event went out");
}
