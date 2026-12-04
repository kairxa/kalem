use super::*;
use crate::core::model::{CheckpointReason, Counts, SessionMode, VersionKind, WriteResult};

const STASIUN: &str = "k7f3q2xd";
const ROOFTOP: &str = "r8w1n0te";
const DEVICE: &str = "desk-7f3a";
const CSV: &str = ".kalem/stats/desk-7f3a.csv";

struct Fx {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    p: Project,
    clock: ManualClock,
}

fn fx(history: bool) -> Fx {
    let (tmp, root) = copy_fixture("en-id");
    let repos = tmp.path().join("appdata/repos");
    let mut p = open(&root);
    let clock = ManualClock::new("2026-10-26T09:00:00+07:00");
    p.set_clock(clock.clock());
    p.set_device(DEVICE);
    if history {
        with_history(&mut p, &repos);
        p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .expect("the first version");
    }
    Fx {
        _tmp: tmp,
        root,
        p,
        clock,
    }
}

fn write(p: &mut Project, id: &str, body: &str) {
    let d = p.doc_read(id).unwrap();
    let r = p.doc_write(id, body, &d.hash).unwrap();
    assert!(matches!(r, WriteResult::Written { .. }), "{r:?}");
}

fn marked(body: &str) -> String {
    body.replacen(
        "Hujan mengguyur",
        "{==Hujan==}{>>@x: a note<<} mengguyur",
        1,
    )
}

#[test]
fn apply_body_checkpoints_then_versions() {
    let mut f = fx(true);
    write(&mut f.p, ROOFTOP, "The writer typed this.\n");
    let d = f.p.doc_read(STASIUN).unwrap();
    let before_words = f.p.session_status(SessionMode::AppOpened).unwrap().session;
    let a =
        f.p.apply_body(
            STASIUN,
            &d.hash,
            &marked(&d.body),
            Some(("bot", "Placed notes")),
        )
        .unwrap();
    let cp = a.checkpoint.expect("pending work is checkpointed first");
    assert_eq!(cp.kind, VersionKind::Checkpoint);
    assert_eq!(cp.reason, Some(CheckpointReason::BeforeApply));
    assert_eq!(cp.origin, None);
    let v = a.version.expect("an apply version");
    assert_eq!(v.kind, VersionKind::Apply);
    assert_eq!(v.title.as_deref(), Some("Placed notes"));
    assert_eq!(v.origin.as_deref(), Some("bot"));
    assert_eq!(v.reason, None);
    let change = a.change.expect("the body changed");
    assert_eq!(change.id, STASIUN);
    assert_eq!(f.p.doc_read(STASIUN).unwrap().hash, change.hash);
    let list = f.p.history_list(None).unwrap();
    assert_eq!(list[0].id, v.id);
    assert_eq!(list[1].id, cp.id);
    let after = f.p.session_status(SessionMode::AppOpened).unwrap().session;
    assert_eq!(after, before_words);
    let path = f.root.join("manuscript/kedatangan/stasiun.md");
    assert!(f.p.handle_fs_events(&[path]).is_empty());

    let d = f.p.doc_read(STASIUN).unwrap();
    let a =
        f.p.apply_body(STASIUN, &d.hash, "Lain.\n", Some(("bot", "Again")))
            .unwrap();
    assert!(a.checkpoint.is_none());
    assert_eq!(a.version.unwrap().kind, VersionKind::Apply);
    let d = f.p.doc_read(STASIUN).unwrap();
    let a =
        f.p.apply_body(STASIUN, &d.hash, &d.body, Some(("bot", "Same")))
            .unwrap();
    assert_eq!((a.change, a.version), (None, None));
}

#[test]
fn apply_body_writes_no_stats_row() {
    let f = fx(true);
    let d = f.p.doc_read(STASIUN).unwrap();
    f.p.apply_body(
        STASIUN,
        &d.hash,
        &format!("{}Lima kata baru di sini.\n", d.body),
        Some(("bot", "x")),
    )
    .unwrap();
    let d = f.p.doc_read(STASIUN).unwrap();
    f.p.apply_body(STASIUN, &d.hash, "Pendek.\n", None).unwrap();
    f.clock.advance(120);
    assert_eq!(
        f.p.session_status(SessionMode::AppOpened).unwrap().session,
        Counts::default()
    );
    let Fx { p, root, _tmp, .. } = f;
    p.close().unwrap();
    assert!(!root.join(CSV).exists(), "no stats row");
}

#[test]
fn apply_body_refuses_a_stale_base() {
    let f = fx(true);
    let path = f.root.join("manuscript/kedatangan/stasiun.md");
    let bytes = std::fs::read(&path).unwrap();
    let versions = f.p.history_list(None).unwrap().len();
    let e =
        f.p.apply_body(STASIUN, "0000", "x\n", Some(("bot", "x")))
            .unwrap_err();
    assert_eq!(kind_of(e), "conflict");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(f.p.history_list(None).unwrap().len(), versions);
    let e = f.p.apply_body("nope0000", "0000", "x\n", None).unwrap_err();
    assert_eq!(kind_of(e), "not_found");
}

#[test]
fn apply_body_without_a_version() {
    let mut f = fx(true);
    write(&mut f.p, ROOFTOP, "Pending.\n");
    let n = f.p.history_list(None).unwrap().len();
    let d = f.p.doc_read(STASIUN).unwrap();
    let a =
        f.p.apply_body(STASIUN, &d.hash, "Ditolak.\n", None)
            .unwrap();
    assert!(a.change.is_some());
    assert_eq!((a.checkpoint, a.version), (None, None));
    assert_eq!(f.p.history_list(None).unwrap().len(), n);
}

#[test]
fn apply_body_with_history_off() {
    let f = fx(false);
    let d = f.p.doc_read(STASIUN).unwrap();
    let a =
        f.p.apply_body(STASIUN, &d.hash, &marked(&d.body), Some(("bot", "x")))
            .unwrap();
    assert!(a.change.is_some());
    assert_eq!((a.checkpoint, a.version), (None, None));
    assert_eq!(f.p.commit_apply("bot", "x").unwrap(), None);
}

#[test]
fn restoring_before_an_apply_gives_the_earlier_bytes() {
    let mut f = fx(true);
    let path = f.root.join("manuscript/kedatangan/stasiun.md");
    let before = std::fs::read(&path).unwrap();
    let d = f.p.doc_read(STASIUN).unwrap();
    let v =
        f.p.apply_body(STASIUN, &d.hash, &marked(&d.body), Some(("bot", "x")))
            .unwrap()
            .version
            .unwrap();
    assert_ne!(std::fs::read(&path).unwrap(), before);
    let list = f.p.history_list(None).unwrap();
    let i = list.iter().position(|x| x.id == v.id).unwrap();
    f.p.history_restore(Some(STASIUN), &list[i + 1].id).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn commit_apply_versions_pending_changes() {
    let mut f = fx(true);
    assert_eq!(f.p.commit_apply("bot", "Nothing").unwrap(), None);
    f.p.history_checkpoint(CheckpointReason::BeforeApply)
        .unwrap();
    f.p.doc_set_meta(
        STASIUN,
        &crate::core::model::MetaPatch {
            synopsis: Some(Some("Baru.".into())),
            ..Default::default()
        },
    )
    .unwrap();
    let v =
        f.p.commit_apply("bot", "Synopsis replaced")
            .unwrap()
            .unwrap();
    assert_eq!(v.kind, VersionKind::Apply);
    assert_eq!(v.origin.as_deref(), Some("bot"));
    assert_eq!(v.title.as_deref(), Some("Synopsis replaced"));
    assert_eq!(v.files, 1);
}

#[test]
fn kind_reason_and_origin_round_trip() {
    let mut f = fx(true);
    write(&mut f.p, ROOFTOP, "Pending.\n");
    let d = f.p.doc_read(STASIUN).unwrap();
    f.p.apply_body(STASIUN, &d.hash, "Baru.\n", Some(("bot", "x")))
        .unwrap();
    let repos = f._tmp.path().join("appdata/repos");
    let root = f.root.clone();
    drop(f.p);
    let mut p = open(&root);
    with_history(&mut p, &repos);
    let list = p.history_list(None).unwrap();
    let i = list
        .iter()
        .position(|v| v.kind == VersionKind::Apply)
        .unwrap();
    assert_eq!(list[i].origin.as_deref(), Some("bot"));
    assert_eq!(list[i + 1].reason, Some(CheckpointReason::BeforeApply));
    assert_eq!(list[i + 1].origin, None);
    let scene = p.history_list(Some(STASIUN)).unwrap();
    assert_eq!(scene[0].origin.as_deref(), Some("bot"));
}
