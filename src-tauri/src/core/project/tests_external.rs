use super::lock;
use crate::core::model::ExternalChange;
use crate::core::tests::{copy_fixture, open};
use crate::core::watch::CoreEvent;

const STASIUN: &str = "k7f3q2xd";
const STASIUN_PATH: &str = "manuscript/kedatangan/stasiun.md";

#[test]
fn external_changed_rescans_a_write_the_watcher_calls_ours() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let abs = root.join(STASIUN_PATH);
    let bytes = std::fs::read(&abs).unwrap();
    let new = String::from_utf8_lossy(&bytes).replace("Hujan", "Gerimis");
    lock(&p.inner)
        .disk
        .write(STASIUN_PATH, new.as_bytes())
        .unwrap();
    let ev = p.handle_fs_events(std::slice::from_ref(&abs));
    assert!(
        !ev.iter().any(|e| matches!(e, CoreEvent::External(_))),
        "the watcher calls it ours: {ev:?}"
    );
    let ev = p.external_changed(std::slice::from_ref(&abs));
    assert!(
        ev.iter().any(|e| matches!(
            e,
            CoreEvent::External(ExternalChange::DocModified { id, .. }) if id == STASIUN
        )),
        "{ev:?}"
    );
}

#[test]
fn external_changed_reports_revision_files_kalem_wrote() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.revision_start().unwrap();
    let rel = ".kalem/revisions/r2/round.yaml";
    {
        let mut g = lock(&p.inner);
        g.disk.mkdir(".kalem/revisions/r2").unwrap();
        g.disk
            .write(
                rel,
                b"round: 2\nstarted: 2026-10-20T22:15:00+07:00\ndocs: 0\n",
            )
            .unwrap();
    }
    let abs = root.join(rel);
    let ev = p.handle_fs_events(std::slice::from_ref(&abs));
    assert!(
        !ev.iter().any(|e| matches!(e, CoreEvent::Revisions(_))),
        "the watcher calls it ours: {ev:?}"
    );
    let ev = p.external_changed(std::slice::from_ref(&abs));
    match ev.iter().find_map(|e| match e {
        CoreEvent::Revisions(s) => Some(s),
        _ => None,
    }) {
        Some(s) => assert_eq!(s.current, Some(2)),
        None => panic!("no Revisions event: {ev:?}"),
    }
}

#[cfg(feature = "sync")]
#[test]
fn a_panic_inside_a_reacting_scope_resets_the_depth_at_the_next_lock() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut g = lock(&p.inner);
        g.disk.react_begin();
        panic!("a bug inside a reacting scope");
    }));
    assert!(r.is_err());
    assert_eq!(lock(&p.inner).disk.reacting, 0);
}
