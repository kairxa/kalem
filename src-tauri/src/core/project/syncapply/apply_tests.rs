#![cfg(feature = "sync")]

use std::collections::BTreeMap;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use git2::Repository;
use kalem_sync_engine::local::{
    ApplyBatch, ApplyOp, Expect, LocalError, LocalFail, Opaque, Outcome, Scope, TombProof,
};
use kalem_sync_engine::model::{B3, Key};
use kalem_sync_engine::remote::Body;

use super::scan::disk_folds_case;
use super::test_helpers::{copy_fixture, files_under, put, put_bytes, scene};
use crate::core::captured_log;
use crate::core::fs::StdFs;
use crate::core::fs::fault::FaultFs;
use crate::core::model::{CheckpointReason, ConflictSource, ExternalChange};
use crate::core::project::{HistoryConfig, Project};
use crate::core::watch::CoreEvent;

fn write_op(path: &str, bytes: &[u8], expect: Expect) -> ApplyOp {
    ApplyOp::Write {
        path: path.to_string(),
        bytes: Body::inline(bytes.to_vec()),
        expect,
    }
}

fn rename_op(from: &str, to: &str, expect: B3) -> ApplyOp {
    ApplyOp::Rename {
        from: from.to_string(),
        to: to.to_string(),
        expect,
    }
}

fn copy_op(original: &str, bytes: &[u8], secs: u64) -> ApplyOp {
    ApplyOp::Copy {
        original: original.to_string(),
        bytes: Body::inline(bytes.to_vec()),
        secs,
        origin: kalem_sync_engine::local::CopyOrigin::OtherClash,
    }
}

fn remove_op(path: &str, expect: B3) -> ApplyOp {
    ApplyOp::Remove {
        path: path.to_string(),
        expect,
        proof: TombProof::for_tests(
            &Key::parse(&format!("f/{}", "a".repeat(26))).expect("a test key"),
        ),
    }
}

fn kept_only(root: &Path) -> (String, Vec<u8>) {
    let kept: Vec<String> = files_under(root)
        .into_iter()
        .filter(|f| f.starts_with(".kalem/kept/"))
        .collect();
    assert_eq!(kept.len(), 1, "exactly one kept file: {kept:?}");
    let bytes = std::fs::read(root.join(&kept[0])).unwrap();
    (kept[0].clone(), bytes)
}

fn batch(checkpoint: bool, ops: Vec<ApplyOp>) -> ApplyBatch {
    ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint,
        ops,
        opaque: Opaque::new(),
    }
}

fn apply(p: &Project, ops: Vec<ApplyOp>) -> Result<Vec<Outcome>, LocalError> {
    p.shared().sync_apply(&batch(false, ops))
}

fn outcome_text(got: &Outcome) -> String {
    let spell = |hash: &Option<B3>| {
        hash.as_ref()
            .map(|b| b.to_b64url())
            .unwrap_or_else(|| "none".to_string())
    };
    match got {
        Outcome::Done(h) => format!("Done({})", spell(h)),
        Outcome::Stale(h) => format!("Stale({})", spell(h)),
        Outcome::Failed(f) => format!("Failed({f:?})"),
    }
}

fn assert_outcomes(got: &[Outcome], want: &[Outcome], what: &str) {
    let text = |os: &[Outcome]| os.iter().map(outcome_text).collect::<Vec<_>>().join(", ");
    assert!(
        got == want,
        "{what}: got [{}], want [{}]",
        text(got),
        text(want)
    );
}

fn event_text(e: &CoreEvent) -> String {
    match e {
        CoreEvent::External(ExternalChange::DocModified { id, .. }) => {
            format!("DocModified({id})")
        }
        CoreEvent::External(ExternalChange::DocRemoved { id }) => format!("DocRemoved({id})"),
        CoreEvent::External(ExternalChange::TreeChanged) => "TreeChanged".to_string(),
        _ => "other".to_string(),
    }
}

fn history_on(p: &mut Project, repos: &Path) {
    let mut cfg = HistoryConfig::new(repos.to_path_buf());
    cfg.worker = false;
    cfg.env = Arc::new(|_| None);
    cfg.windows = false;
    p.set_history(cfg);
}

fn head_files(p: &Project) -> BTreeMap<String, Vec<u8>> {
    let r = Repository::open(p.history_status().unwrap().git_dir.unwrap()).unwrap();
    let tree = r.head().unwrap().peel_to_tree().unwrap();
    let mut out = BTreeMap::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, e| {
        if let Ok(blob) = e.to_object(&r).and_then(|o| o.peel_to_blob()) {
            out.insert(
                format!("{dir}{}", e.name().unwrap()),
                blob.content().to_vec(),
            );
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    out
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
fn a_write_creates_missing_parents_and_reports_its_hash() {
    let (_tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    let rel = "manuscript/j8/deep/nested/scene.md";
    let bytes = scene("j8wr0001", "Deep").into_bytes();
    let out = apply(&p, vec![write_op(rel, &bytes, Expect::Absent)]).unwrap();
    assert_outcomes(&out, &[Outcome::Done(Some(B3::of(&bytes)))], "the write");
    assert_eq!(
        std::fs::read(root.join(rel)).unwrap(),
        bytes,
        "the bytes on disk"
    );
}

#[test]
fn a_changed_expect_is_stale() {
    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j8/stale.md";
    let before = scene("j8st0001", "Stale").into_bytes();
    put(&root, rel, std::str::from_utf8(&before).unwrap());
    let p = Project::open(&root).unwrap();
    let now = scene("j8st0001", "Stale, rewritten elsewhere").into_bytes();
    std::fs::write(root.join(rel), &now).unwrap();
    let missing = "manuscript/j8/never-there.md";
    let out = apply(
        &p,
        vec![
            write_op(rel, b"remote bytes", Expect::Is(B3::of(&before))),
            write_op(rel, b"remote bytes", Expect::Absent),
            write_op(missing, b"remote bytes", Expect::Is(B3::of(&before))),
            rename_op(rel, "manuscript/j8/moved.md", B3::of(&before)),
            rename_op(missing, "manuscript/j8/moved.md", B3::of(&before)),
        ],
    )
    .unwrap();
    assert_outcomes(
        &out,
        &[
            Outcome::Stale(Some(B3::of(&now))),
            Outcome::Stale(Some(B3::of(&now))),
            Outcome::Stale(None),
            Outcome::Stale(Some(B3::of(&now))),
            Outcome::Stale(None),
        ],
        "every missed expect",
    );
    assert_eq!(
        std::fs::read(root.join(rel)).unwrap(),
        now,
        "the changed file is untouched"
    );
    assert!(
        !root.join(missing).exists() && !root.join("manuscript/j8/moved.md").exists(),
        "nothing was created for a missed expect"
    );
}

#[test]
fn a_rename_relocates_the_store_node_before_the_rescan() {
    let (_tmp, root) = copy_fixture("en-id");
    let from = "manuscript/j8/old.md";
    let to = "manuscript/j8/new.md";
    let bytes = scene("j8rn0001", "Moved").into_bytes();
    put(&root, from, std::str::from_utf8(&bytes).unwrap());
    let p = Project::open(&root).unwrap();
    let id = p.lock().store.id_by_path(from).unwrap().to_string();
    let out = apply(&p, vec![rename_op(from, to, B3::of(&bytes))]).unwrap();
    assert_outcomes(&out, &[Outcome::Done(Some(B3::of(&bytes)))], "the rename");
    assert_eq!(
        p.lock().store.id_by_path(to),
        Some(id.as_str()),
        "the node keeps its id at the new path"
    );
    assert_eq!(
        p.lock().store.id_by_path(from),
        None,
        "nothing stays at the old path"
    );
    p.sync_scan(&Scope::All, &Opaque::new());
    assert_eq!(
        p.lock().store.id_by_path(to),
        Some(id.as_str()),
        "the id survives the rescan"
    );
    assert_eq!(
        p.lock().store.nodes.values().filter(|n| n.id == id).count(),
        1,
        "no duplicate node"
    );
    assert_eq!(
        std::fs::read(root.join(to)).unwrap(),
        bytes,
        "no re-adoption write: the moved bytes are byte-identical"
    );
    let kept_from = "manuscript/j8/kept-old.md";
    let kept_to = "manuscript/j8/kept-new.md";
    let whole = scene("j8rn0002", "Kept").into_bytes();
    put(&root, kept_from, std::str::from_utf8(&whole).unwrap());
    let p2 = Project::open(&root).unwrap();
    let kept_id = p2.lock().store.id_by_path(kept_from).unwrap().to_string();
    let broken = b"---\nid: [unclosed\n---\nBody.\n".to_vec();
    std::fs::write(root.join(kept_from), &broken).unwrap();
    let out = p2
        .shared()
        .sync_apply(&batch(
            false,
            vec![rename_op(kept_from, kept_to, B3::of(&broken))],
        ))
        .unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Done(Some(B3::of(&broken)))],
        "the kept rename",
    );
    assert_eq!(
        p2.lock().store.id_by_path(kept_to),
        Some(kept_id.as_str()),
        "a renamed kept file keeps its node id at the new path"
    );
    p2.sync_scan(&Scope::All, &Opaque::new());
    assert_eq!(
        p2.lock().store.id_by_path(kept_to),
        Some(kept_id.as_str()),
        "the kept id survives the rescan"
    );
    assert_eq!(
        std::fs::read(root.join(kept_to)).unwrap(),
        broken,
        "the kept bytes are byte-identical"
    );
}

#[test]
fn a_rename_onto_an_occupied_target_fails() {
    let (_tmp, root) = copy_fixture("en-id");
    let from = "manuscript/j8/ours.md";
    let to = "manuscript/j8/theirs.md";
    let ours = scene("j8oc0001", "Ours").into_bytes();
    let theirs = scene("j8oc0002", "Theirs").into_bytes();
    put(&root, from, std::str::from_utf8(&ours).unwrap());
    put(&root, to, std::str::from_utf8(&theirs).unwrap());
    let p = Project::open(&root).unwrap();
    let out = apply(
        &p,
        vec![
            rename_op(from, to, B3::of(&ours)),
            rename_op(from, from, B3::of(&ours)),
        ],
    )
    .unwrap();
    assert_outcomes(
        &out,
        &[
            Outcome::Failed(LocalFail::TargetOccupied),
            Outcome::Done(Some(B3::of(&ours))),
        ],
        "occupied fails, renaming onto itself is done",
    );
    assert_eq!(std::fs::read(root.join(from)).unwrap(), ours, "ours kept");
    assert_eq!(std::fs::read(root.join(to)).unwrap(), theirs, "theirs kept");
    if disk_folds_case(&p.lock().disk) {
        let mixed = "manuscript/j8/Case.md";
        let lower = "manuscript/j8/case.md";
        let bytes = scene("j8cs0001", "Respelt").into_bytes();
        put(&root, mixed, std::str::from_utf8(&bytes).unwrap());
        let out = apply(&p, vec![rename_op(mixed, lower, B3::of(&bytes))]).unwrap();
        assert_outcomes(&out, &[Outcome::Done(Some(B3::of(&bytes)))], "the respell");
        assert_eq!(
            std::fs::read(root.join(lower)).unwrap(),
            bytes,
            "the respelt bytes"
        );
    } else {
        let mixed = "manuscript/j8/Case.md";
        let lower = "manuscript/j8/case.md";
        let upper = scene("j8cs0002", "Upper").into_bytes();
        let downer = scene("j8cs0003", "Lower").into_bytes();
        put(&root, mixed, std::str::from_utf8(&upper).unwrap());
        put(&root, lower, std::str::from_utf8(&downer).unwrap());
        let out = apply(&p, vec![rename_op(mixed, lower, B3::of(&upper))]).unwrap();
        assert_outcomes(
            &out,
            &[Outcome::Failed(LocalFail::TargetOccupied)],
            "a separate file under the other spelling is occupied",
        );
        assert_eq!(std::fs::read(root.join(mixed)).unwrap(), upper);
        assert_eq!(std::fs::read(root.join(lower)).unwrap(), downer);
    }
}

#[test]
fn the_checkpoint_comes_before_the_ops() {
    let (_tmp, root) = copy_fixture("en-id");
    let repos = _tmp.path().join("appdata/repos");
    let rel = "manuscript/j8/checkpoint.md";
    put(&root, rel, &scene("j8ck0001", "Checkpoint"));
    let mut p = Project::open(&root).unwrap();
    history_on(&mut p, &repos);
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .expect("the first version");
    let before = p.history_list(None).unwrap().len();
    let pre = scene("j8ck0001", "Checkpoint, pre-batch").into_bytes();
    p.lock().disk.write(rel, &pre).unwrap();
    let post = scene("j8ck0001", "Checkpoint, post-batch").into_bytes();
    let out = p
        .shared()
        .sync_apply(&batch(
            true,
            vec![write_op(rel, &post, Expect::Is(B3::of(&pre)))],
        ))
        .unwrap();
    assert_outcomes(&out, &[Outcome::Done(Some(B3::of(&post)))], "the write");
    let list = p.history_list(None).unwrap();
    assert_eq!(list.len(), before + 1, "one checkpoint taken");
    assert_eq!(
        list[0].reason,
        Some(CheckpointReason::BeforeSync),
        "the checkpoint's reason"
    );
    assert_eq!(
        head_files(&p).get(rel).unwrap(),
        &pre,
        "the checkpoint holds the pre-batch bytes"
    );
    assert_eq!(
        std::fs::read(root.join(rel)).unwrap(),
        post,
        "the batch's bytes are on disk"
    );
    let alt = scene("j8ck0001", "Checkpoint, alt").into_bytes();
    p.lock().disk.write(rel, &alt).unwrap();
    let len = p.history_list(None).unwrap().len();
    let out = p
        .shared()
        .sync_apply(&batch(true, vec![copy_op(rel, &post, 1_700_000_000)]))
        .unwrap();
    assert_outcomes(&out, &[Outcome::Done(Some(B3::of(&post)))], "the copy");
    assert_eq!(
        p.history_list(None).unwrap().len(),
        len,
        "a Copy-only batch takes no checkpoint"
    );
    assert_eq!(
        std::fs::read(root.join(".kalem/conflicts/checkpoint.kalem-sync.1700000000.theirs.md"))
            .unwrap(),
        post,
        "the copy is on disk"
    );
}

#[test]
fn a_failed_checkpoint_runs_nothing() {
    let (_tmp, root) = copy_fixture("en-id");
    let repos = _tmp.path().join("appdata/repos");
    let rel = "manuscript/j8/broken-store.md";
    put(&root, rel, &scene("j8cf0001", "Broken store"));
    let mut p = Project::open(&root).unwrap();
    history_on(&mut p, &repos);
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .expect("the first version");
    let pre = scene("j8cf0001", "Broken store, pre-batch").into_bytes();
    p.lock().disk.write(rel, &pre).unwrap();
    let git_dir = p.history_status().unwrap().git_dir.unwrap();
    std::fs::remove_dir_all(&git_dir).unwrap();
    let post = scene("j8cf0001", "Broken store, post-batch").into_bytes();
    let err = match p.shared().sync_apply(&batch(
        true,
        vec![write_op(rel, &post, Expect::Is(B3::of(&pre)))],
    )) {
        Err(err) => err,
        Ok(_) => panic!("a failed checkpoint fails the batch wholesale"),
    };
    assert_eq!(err, LocalError::CheckpointFailed);
    assert_eq!(
        std::fs::read(root.join(rel)).unwrap(),
        pre,
        "nothing ran: the file is untouched"
    );
}

#[test]
fn apply_is_quiet_and_events_fire_once() {
    let (_tmp, root) = copy_fixture("en-id");
    let one = "manuscript/j8/quiet-one.md";
    let two = "manuscript/j8/quiet-two.md";
    let before_one = scene("j8qe0001", "Quiet one").into_bytes();
    let before_two = scene("j8qe0002", "Quiet two").into_bytes();
    put(&root, one, std::str::from_utf8(&before_one).unwrap());
    put(&root, two, std::str::from_utf8(&before_two).unwrap());
    let mut p = Project::open(&root).unwrap();
    let kalem_hits = Arc::new(Mutex::new(Vec::new()));
    let external_hits = Arc::new(Mutex::new(Vec::new()));
    let k = kalem_hits.clone();
    let e = external_hits.clone();
    p.disk_subscribe(
        Arc::new(move |paths| {
            k.lock()
                .unwrap()
                .extend(paths.iter().map(ToString::to_string))
        }),
        Arc::new(move |paths| {
            e.lock()
                .unwrap()
                .extend(paths.iter().map(ToString::to_string))
        }),
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    p.set_sink(Arc::new(move |e| ev.lock().unwrap().push(e)));
    let after_one = scene("j8qe0001", "Quiet one, remote").into_bytes();
    let after_two = scene("j8qe0002", "Quiet two, remote").into_bytes();
    let out = apply(
        &p,
        vec![
            write_op(one, &after_one, Expect::Is(B3::of(&before_one))),
            write_op(two, &after_two, Expect::Is(B3::of(&before_two))),
        ],
    )
    .unwrap();
    assert_eq!(out.len(), 2, "both ops ran");
    let kalem: Vec<String> = kalem_hits.lock().unwrap().clone();
    assert!(
        kalem.is_empty(),
        "the batch's writes reach neither hook: kalem's got {kalem:?}"
    );
    let external: Vec<String> = external_hits.lock().unwrap().clone();
    assert!(
        external.is_empty(),
        "the batch's writes reach neither hook: external got {external:?}"
    );
    let mut modified: Vec<String> = events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            CoreEvent::External(ExternalChange::DocModified { id, .. }) => Some(id.clone()),
            _ => None,
        })
        .collect();
    modified.sort();
    let g = p.lock();
    let mut want = vec![
        g.store.id_by_path(one).unwrap().to_string(),
        g.store.id_by_path(two).unwrap().to_string(),
    ];
    drop(g);
    want.sort();
    assert_eq!(
        modified, want,
        "exactly one `External` event per changed doc"
    );
    p.lock().disk.write(one, &before_one).unwrap();
    assert_eq!(
        kalem_hits.lock().unwrap().as_slice(),
        &[one.to_string()],
        "the hooks work after the batch"
    );
}

#[test]
#[cfg(unix)]
fn an_io_error_is_failed_locked_and_the_batch_goes_on() {
    let (_tmp, root) = copy_fixture("en-id");
    let blocked = root.join("manuscript/j8/blocked");
    std::fs::create_dir_all(&blocked).unwrap();
    let ok = "manuscript/j8/blocked-ok.md";
    let ok_bytes = scene("j8io0001", "Blocked, ok").into_bytes();
    put(&root, ok, std::str::from_utf8(&ok_bytes).unwrap());
    let p = Project::open(&root).unwrap();
    let _restore = Restore::lock_mode(&blocked, 0o555);
    if std::fs::write(blocked.join("probe"), b"x").is_ok() {
        let _ = std::fs::remove_file(blocked.join("probe"));
        eprintln!("skipping an_io_error_is_failed_locked_and_the_batch_goes_on: running as root");
        return;
    }
    let denied = "manuscript/j8/blocked/denied.md";
    let denied_bytes = scene("j8io0002", "Denied").into_bytes();
    let next = "manuscript/j8/blocked-next.md";
    let next_bytes = scene("j8io0003", "Next").into_bytes();
    let out = apply(
        &p,
        vec![
            write_op(denied, &denied_bytes, Expect::Absent),
            write_op(next, &next_bytes, Expect::Absent),
        ],
    )
    .unwrap();
    assert_outcomes(
        &out,
        &[
            Outcome::Failed(LocalFail::Locked),
            Outcome::Done(Some(B3::of(&next_bytes))),
        ],
        "the failed op and the op after it",
    );
    assert!(
        !blocked.join("denied.md").exists(),
        "the denied write left nothing"
    );
    assert_eq!(std::fs::read(root.join(next)).unwrap(), next_bytes);
}

#[test]
fn sync_read_answers_in_order() {
    let (_tmp, root) = copy_fixture("en-id");
    let present = "manuscript/j8/read-present.md";
    let bytes = scene("j8rd0001", "Readable").into_bytes();
    put(&root, present, std::str::from_utf8(&bytes).unwrap());
    let missing = "manuscript/j8/read-missing.md".to_string();
    let p = Project::open(&root).unwrap();
    #[allow(unused_mut)]
    let mut paths = vec![missing.clone(), present.to_string()];
    #[cfg(unix)]
    let _restore = {
        let unreadable = "manuscript/j8/read-unreadable.md";
        let locked = scene("j8rd0002", "Unreadable").into_bytes();
        put(&root, unreadable, std::str::from_utf8(&locked).unwrap());
        let restore = Restore::lock(&root.join(unreadable));
        if std::fs::read(root.join(unreadable)).is_ok() {
            eprintln!("skipping the unreadable read: running as root");
            None
        } else {
            paths.push(unreadable.to_string());
            Some(restore)
        }
    };
    let out = p.sync_read(&paths);
    assert_eq!(
        out.iter().map(|f| f.path.clone()).collect::<Vec<_>>(),
        paths,
        "request order"
    );
    assert_eq!(
        out[1].bytes.as_ref().map(|b| b.bytes().to_vec()),
        Some(bytes)
    );
    assert!(out[0].bytes.is_none(), "a missing file reads none");
    #[cfg(unix)]
    if _restore.is_some() {
        assert!(out[2].bytes.is_none(), "an unreadable file reads none");
    }
}

#[test]
fn no_content_reaches_the_log() {
    const MARKER: &str = "KALEM-CONTENT-MARKER-8";
    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j8/log.md";
    let bytes = format!("---\nid: j8lg0001\ntitle: Logged\n---\n{MARKER} in the body.\n");
    put(&root, rel, &bytes);
    let p = Project::open(&root).unwrap();
    let written = format!("---\nid: j8lg0002\ntitle: Written\n---\n{MARKER} written.\n");
    let out = apply(
        &p,
        vec![
            write_op(
                "manuscript/j8/log-new.md",
                written.as_bytes(),
                Expect::Absent,
            ),
            write_op(rel, b"stale attempt", Expect::Is(B3::of(b"elsewhere"))),
        ],
    )
    .unwrap();
    assert_eq!(out.len(), 2);
    let read = p.sync_read(&[rel.to_string(), "manuscript/j8/log-new.md".to_string()]);
    assert_eq!(read.len(), 2);
    assert!(
        read[0].bytes.is_some() && read[1].bytes.is_some(),
        "the reads found the marker files"
    );
    let log = captured_log();
    let leaked: Vec<&String> = log.iter().filter(|line| line.contains(MARKER)).collect();
    assert!(leaked.is_empty(), "no content reaches the log: {leaked:?}");
}

#[test]
fn a_copy_is_written_once_and_listed() {
    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j9/copy.md";
    let bytes = scene("j9cp0001", "Copied").into_bytes();
    put(&root, rel, std::str::from_utf8(&bytes).unwrap());
    let mut p = Project::open(&root).unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    p.set_sink(Arc::new(move |e| ev.lock().unwrap().push(e)));
    let seen = || {
        events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                CoreEvent::Conflicts(list) => Some(list.clone()),
                _ => None,
            })
            .flatten()
            .map(|c| c.id)
            .collect::<Vec<_>>()
    };
    let secs = 1_700_000_000u64;
    let name = "copy.kalem-sync.1700000000.theirs.md";
    let theirs = scene("j9cp0001", "Copied, theirs").into_bytes();
    let out = apply(&p, vec![copy_op(rel, &theirs, secs)]).unwrap();
    assert_outcomes(&out, &[Outcome::Done(Some(B3::of(&theirs)))], "the copy");
    assert_eq!(
        std::fs::read(root.join(format!(".kalem/conflicts/{name}"))).unwrap(),
        theirs,
        "the copy's bytes"
    );
    let side: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join(format!(".kalem/conflicts/{name}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(side["source"], "kalem-sync", "the sidecar's source");
    assert_eq!(side["path"], rel, "the sidecar's path");
    assert_eq!(side["owner"], "other");
    assert_eq!(side["cause"], "clash");
    let initial = p.snapshot().unwrap().open.unwrap();
    let arrivals = || {
        events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|event| match event {
                CoreEvent::ConflictArrival(arrival) => Some(arrival.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let emitted = arrivals();
    assert_eq!(emitted.len(), 1);
    assert_eq!(emitted[0].list.instance, initial.instance);
    assert_eq!(emitted[0].fresh[0].id, name);

    assert_eq!(
        side["id"], "j9cp0001",
        "the sidecar follows the original's id"
    );
    let list = p.shared().conflicts_list().unwrap();
    assert!(
        list.iter()
            .any(|c| c.id == name && c.source == ConflictSource::KalemSync && c.path == rel),
        "the copy is listed: {:?}",
        list.iter().map(|c| &c.id).collect::<Vec<_>>()
    );
    assert_eq!(
        seen(),
        [name.to_string()],
        "one Conflicts event holding the copy"
    );
    let before = files_under(&root);
    let out = apply(&p, vec![copy_op(rel, &theirs, secs)]).unwrap();
    assert_outcomes(&out, &[Outcome::Done(Some(B3::of(&theirs)))], "the rerun");
    assert_eq!(files_under(&root), before, "the rerun writes nothing new");
    assert_eq!(
        seen(),
        [name.to_string()],
        "no Conflicts event for the idempotent rerun"
    );
    assert_eq!(arrivals(), emitted, "the replay sends no new arrival");

    let other = scene("j9cp0001", "Copied, other").into_bytes();
    let out = apply(&p, vec![copy_op(rel, &other, secs)]).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Done(Some(B3::of(&other)))],
        "the second copy",
    );
    let name2 = "copy.kalem-sync.1700000000.theirs-2.md";
    assert_eq!(
        std::fs::read(root.join(format!(".kalem/conflicts/{name2}"))).unwrap(),
        other,
        "the second copy's bytes"
    );
}

#[test]
fn a_held_remove_deletes_and_drops_the_store_node() {
    let (_tmp, root) = copy_fixture("en-id");
    let repos = _tmp.path().join("appdata/repos");
    let rel = "manuscript/j9/gone.md";
    let bytes = scene("j9rm0001", "Gone").into_bytes();
    put(&root, rel, std::str::from_utf8(&bytes).unwrap());
    let mut p = Project::open(&root).unwrap();
    history_on(&mut p, &repos);
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .expect("the first version");
    let id = p.lock().store.id_by_path(rel).unwrap().to_string();
    let out = p
        .shared()
        .sync_apply(&batch(true, vec![remove_op(rel, B3::of(&bytes))]))
        .unwrap();
    assert_outcomes(&out, &[Outcome::Done(None)], "the remove");
    assert!(!root.join(rel).exists(), "gone from disk");
    assert!(
        files_under(&root)
            .iter()
            .all(|f| !f.starts_with(".kalem/kept/")),
        "no kept/ entry"
    );
    assert_eq!(
        p.lock().store.id_by_path(rel),
        None,
        "its node is gone before the rescan"
    );
    assert!(
        !p.lock().store.nodes.contains_key(&id),
        "the node itself is gone"
    );
    assert_eq!(
        head_files(&p).get(rel).unwrap(),
        &bytes,
        "the scene's bytes are readable from the checkpoint"
    );
    for (rel, doc) in [
        ("manuscript/j9/drop/a.md", scene("j9dr0001", "A")),
        ("manuscript/j9/drop/nested/b.md", scene("j9dr0002", "B")),
    ] {
        put(&root, rel, &doc);
    }
    let p2 = Project::open(&root).unwrap();
    let aid = p2
        .lock()
        .store
        .id_by_path("manuscript/j9/drop/a.md")
        .unwrap()
        .to_string();
    let bid = p2
        .lock()
        .store
        .id_by_path("manuscript/j9/drop/nested/b.md")
        .unwrap()
        .to_string();
    let dropped = p2.lock().store.drop_path("manuscript/j9/drop");
    assert!(
        dropped.contains(&aid) && dropped.contains(&bid) && dropped.len() == 2,
        "drop_path returns the dropped docs' ids: {dropped:?}"
    );
    let g = p2.lock();
    assert_eq!(g.store.id_by_path("manuscript/j9/drop/a.md"), None);
    assert_eq!(g.store.id_by_path("manuscript/j9/drop/nested/b.md"), None);
    assert!(
        !g.store.nodes.contains_key(&aid) && !g.store.nodes.contains_key(&bid),
        "both nodes are gone"
    );
    assert!(
        g.store
            .nodes
            .values()
            .all(|n| !n.children.contains(&aid) && !n.children.contains(&bid)),
        "no parent lists a dropped node"
    );
}

#[test]
fn an_unheld_remove_moves_to_kept() {
    {
        let (_tmp, root) = copy_fixture("en-id");
        let rel = "manuscript/j9/unheld-off.md";
        let bytes = scene("j9uh0001", "Unheld, off").into_bytes();
        put(&root, rel, std::str::from_utf8(&bytes).unwrap());
        let p = Project::open(&root).unwrap();
        let out = p
            .shared()
            .sync_apply(&batch(true, vec![remove_op(rel, B3::of(&bytes))]))
            .unwrap();
        assert_outcomes(&out, &[Outcome::Done(None)], "history off");
        assert!(!root.join(rel).exists(), "the original is gone");
        let (kept, had) = kept_only(&root);
        assert!(kept.ends_with(&format!("/{rel}")), "the kept path: {kept}");
        assert_eq!(had, bytes, "byte-identical");
    }
    {
        let (_tmp, root) = copy_fixture("en-id");
        let repos = _tmp.path().join("appdata/repos");
        let rel = "manuscript/j9/unheld-batch.md";
        let bytes = scene("j9uh0002", "Unheld, batch").into_bytes();
        put(&root, rel, std::str::from_utf8(&bytes).unwrap());
        let mut p = Project::open(&root).unwrap();
        history_on(&mut p, &repos);
        p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .expect("the first version");
        assert_eq!(
            head_files(&p).get(rel).unwrap(),
            &bytes,
            "an older checkpoint holds it"
        );
        let out = p
            .shared()
            .sync_apply(&batch(false, vec![remove_op(rel, B3::of(&bytes))]))
            .unwrap();
        assert_outcomes(&out, &[Outcome::Done(None)], "no checkpoint");
        let (kept, had) = kept_only(&root);
        assert!(kept.ends_with(&format!("/{rel}")), "the kept path: {kept}");
        assert_eq!(had, bytes, "byte-identical");
    }
    {
        let (_tmp, root) = copy_fixture("en-id");
        let repos = _tmp.path().join("appdata/repos");
        let rel = "manuscript/j9/big.md";
        let mut big = scene("j9bg0001", "Big").into_bytes();
        big.resize(20_500_000, 0);
        put_bytes(&root, rel, &big);
        let mut p = Project::open(&root).unwrap();
        history_on(&mut p, &repos);
        p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .expect("the first version");
        let disk = std::fs::read(root.join(rel)).unwrap();
        assert_eq!(disk.len(), 20_500_000);
        assert_eq!(
            head_files(&p).get(rel).unwrap(),
            &disk,
            "the checkpoint holds it"
        );
        let out = p
            .shared()
            .sync_apply(&batch(true, vec![remove_op(rel, B3::of(&disk))]))
            .unwrap();
        assert_outcomes(&out, &[Outcome::Done(None)], "over the limit");
        assert!(!root.join(rel).exists(), "the original is gone");
        let (kept, had) = kept_only(&root);
        assert!(kept.ends_with(&format!("/{rel}")), "the kept path: {kept}");
        assert_eq!(had, disk, "byte-identical");
    }
    {
        let (_tmp, root) = copy_fixture("en-id");
        let repos = _tmp.path().join("appdata/repos");
        let rel = ".kalem/kept/stash/aaaaaaaaaaaaaaaaaaaaaaaaaa";
        put_bytes(&root, rel, b"stashed bytes");
        let mut p = Project::open(&root).unwrap();
        history_on(&mut p, &repos);
        p.history_checkpoint(CheckpointReason::Manual)
            .unwrap()
            .expect("the first version");
        assert_eq!(
            head_files(&p).get(rel).unwrap(),
            b"stashed bytes",
            "the checkpoint holds the stash"
        );
        let out = p
            .shared()
            .sync_apply(&batch(true, vec![remove_op(rel, B3::of(b"stashed bytes"))]))
            .unwrap();
        assert_outcomes(&out, &[Outcome::Done(None)], "never-sync");
        assert!(!root.join(rel).exists(), "the original is gone");
        let (kept, had) = kept_only(&root);
        assert!(kept.ends_with(&format!("/{rel}")), "the kept path: {kept}");
        assert_eq!(had, b"stashed bytes", "byte-identical");
        assert!(
            root.join(".kalem/kept/stash").is_dir(),
            "the emptied stash dir is never pruned"
        );
    }
}

#[test]
fn a_stale_remove_touches_nothing() {
    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j9/stale-rm.md";
    let before = scene("j9sr0001", "Stale remove").into_bytes();
    put(&root, rel, std::str::from_utf8(&before).unwrap());
    let p = Project::open(&root).unwrap();
    let now = scene("j9sr0001", "Stale remove, rewritten elsewhere").into_bytes();
    std::fs::write(root.join(rel), &now).unwrap();
    let missing = "manuscript/j9/never-there.md";
    let out = apply(
        &p,
        vec![
            remove_op(rel, B3::of(&before)),
            remove_op(missing, B3::of(&before)),
        ],
    )
    .unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Stale(Some(B3::of(&now))), Outcome::Stale(None)],
        "a changed file and a missing one",
    );
    assert_eq!(
        std::fs::read(root.join(rel)).unwrap(),
        now,
        "the changed file is untouched"
    );
    assert!(
        files_under(&root)
            .iter()
            .all(|f| !f.starts_with(".kalem/kept/")),
        "nothing was kept"
    );
}

#[test]
fn emptied_dirs_are_pruned() {
    let (_tmp, root) = copy_fixture("en-id");
    for (rel, doc) in [
        ("manuscript/j9/prune/a/b/gone.md", scene("j9pn0001", "Gone")),
        ("manuscript/j9/stay/a/b/gone.md", scene("j9pn0002", "Gone")),
        ("manuscript/j9/stay/a/b/keep.md", scene("j9pn0003", "Keep")),
        ("manuscript/j9/rn/a/b/only.md", scene("j9pn0004", "Only")),
        ("trash/j9/only.md", scene("j9pn0005", "Only")),
    ] {
        put(&root, rel, &doc);
    }
    std::fs::remove_file(root.join("trash/.gitkeep")).unwrap();
    let p = Project::open(&root).unwrap();
    let hash = |rel: &str| B3::of(&std::fs::read(root.join(rel)).unwrap());
    let out = apply(
        &p,
        vec![
            remove_op(
                "manuscript/j9/prune/a/b/gone.md",
                hash("manuscript/j9/prune/a/b/gone.md"),
            ),
            remove_op(
                "manuscript/j9/stay/a/b/gone.md",
                hash("manuscript/j9/stay/a/b/gone.md"),
            ),
            rename_op(
                "manuscript/j9/rn/a/b/only.md",
                "manuscript/j9/rn/moved.md",
                hash("manuscript/j9/rn/a/b/only.md"),
            ),
            remove_op("trash/j9/only.md", hash("trash/j9/only.md")),
        ],
    )
    .unwrap();
    assert_eq!(out.len(), 4, "every op ran");
    assert!(
        out.iter().all(|o| matches!(o, Outcome::Done(_))),
        "every op is Done"
    );
    for gone in [
        "manuscript/j9/prune/a/b",
        "manuscript/j9/prune/a",
        "manuscript/j9/prune",
        "manuscript/j9/rn/a/b",
        "manuscript/j9/rn/a",
        "trash/j9",
    ] {
        assert!(!root.join(gone).exists(), "{gone} is pruned");
    }
    for stays in [
        "manuscript/j9/stay/a/b",
        "manuscript/j9/stay/a",
        "manuscript/j9/stay",
        "manuscript/j9/rn",
        "manuscript/j9",
        "manuscript",
        "trash",
    ] {
        assert!(root.join(stays).is_dir(), "{stays} stays");
    }
    assert!(root.is_dir(), "the root stays");
    let (_tmp, root) = copy_fixture("en-id");
    let repos = _tmp.path().join("appdata/repos");
    let mut p = Project::open(&root).unwrap();
    history_on(&mut p, &repos);
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .expect("the first version");
    let manuscript: Vec<String> = files_under(&root)
        .into_iter()
        .filter(|f| f.starts_with("manuscript/"))
        .collect();
    assert!(!manuscript.is_empty(), "the fixture has manuscript files");
    let ops: Vec<ApplyOp> = manuscript
        .iter()
        .map(|rel| remove_op(rel, B3::of(&std::fs::read(root.join(rel)).unwrap())))
        .collect();
    let out = p.shared().sync_apply(&batch(true, ops)).unwrap();
    assert!(
        out.iter().all(|o| matches!(o, Outcome::Done(_))),
        "every remove is Done"
    );
    assert!(root.join("manuscript").is_dir(), "manuscript/ stays");
    assert_eq!(
        std::fs::read_dir(root.join("manuscript")).unwrap().count(),
        0,
        "manuscript/ is empty"
    );
}

#[test]
fn trash_delete_with_history_off_still_deletes() {
    let (_tmp, root) = copy_fixture("en-id");
    let mut p = Project::open(&root).unwrap();
    p.node_trash("r8w1n0te").unwrap();
    let d = p.trash_empty().unwrap();
    assert_eq!(d.removed, ["r8w1n0te"]);
    assert!(d.checkpoint.is_none());
    assert!(d.kept.is_empty());
    let trash_left: Vec<String> = files_under(&root)
        .into_iter()
        .filter(|f| f.starts_with("trash/") && f != "trash/.gitkeep")
        .collect();
    assert!(trash_left.is_empty(), "everything went: {trash_left:?}");
}

#[test]
fn paths_outside_the_project_are_refused() {
    use super::apply::contained;
    for bad in [
        "manuscript\\x.md",
        "manuscript/x\0.md",
        "manuscript/./x.md",
        "manuscript//x.md",
        ".",
        "",
        "/abs.md",
        "manuscript/../x.md",
    ] {
        assert!(!contained(bad), "{bad:?} is refused");
    }
    assert!(
        contained("manuscript/ok.md"),
        "an ordinary path is contained"
    );
    let (tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    let escape = root.parent().unwrap().join("escaped.md");
    let bytes = scene("j8t30001", "T3").into_bytes();
    let got = apply(
        &p,
        vec![
            write_op("../escaped.md", b"x", Expect::Absent),
            write_op("manuscript/../../escaped.md", b"x", Expect::Absent),
            write_op("/tmp/escaped.md", b"x", Expect::Absent),
            write_op("manuscript/ok.md", b"x", Expect::Absent),
            rename_op(
                "manuscript/../evil.md",
                "manuscript/j8t3/a.md",
                B3::of(&bytes),
            ),
            rename_op(
                "manuscript/j8t3/a.md",
                "manuscript/../evil.md",
                B3::of(&bytes),
            ),
            copy_op("manuscript/../evil.md", &bytes, 1_700_000_000),
            remove_op("manuscript/../evil.md", B3::of(&bytes)),
        ],
    )
    .unwrap();
    let texts: Vec<String> = got.iter().map(outcome_text).collect();
    assert!(
        texts[..3].iter().all(|t| t == "Failed(Locked)"),
        "every escaping write is refused: {texts:?}"
    );
    assert!(
        texts[3].starts_with("Done"),
        "a contained path still runs: {texts:?}"
    );
    assert!(
        texts[4..].iter().all(|t| t == "Failed(Locked)"),
        "Rename.from, Rename.to, Copy.original and Remove.path are refused: {texts:?}"
    );
    assert!(!escape.exists(), "nothing written outside the project");
    let read = p.sync_read(&[
        "../kalem.yaml".to_string(),
        "manuscript\\kalem.yaml".to_string(),
        "kalem.yaml".to_string(),
    ]);
    assert!(
        read[0].bytes.is_none() && read[1].bytes.is_none(),
        "reads outside the project answer none"
    );
    assert!(read[2].bytes.is_some(), "a contained read still answers");
    drop(tmp);
}

#[test]
fn only_the_checkpoint_s_exact_bytes_are_deleted() {
    use std::collections::{HashMap, HashSet};

    use super::apply::deletable;
    use crate::core::project::trash::{Held, Keep};

    let path = "manuscript/a.md";
    let held = |p: &str| Keep::new(Held::These(HashSet::from([p.to_string()])), "k".into());
    let blob = |b: &[u8]| git2::Oid::hash_object(git2::ObjectType::Blob, b).unwrap();
    let blobs = HashMap::from([(path.to_string(), blob(b"checkpointed"))]);
    assert!(
        deletable(&held(path), &blobs, path, b"checkpointed"),
        "the checkpoint's exact bytes delete"
    );
    assert!(
        !deletable(&held(path), &blobs, path, b"changed since"),
        "other bytes at a held path are kept"
    );
    assert!(
        !deletable(&held(path), &HashMap::new(), path, b"checkpointed"),
        "no blob, no delete"
    );
}

#[test]
fn a_sync_remove_tells_the_editor() {
    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j8f4a/gone.md";
    let bytes = scene("j8f40001", "Gone").into_bytes();
    put(&root, rel, std::str::from_utf8(&bytes).unwrap());
    let mut p = Project::open(&root).unwrap();
    let id = p.lock().store.id_by_path(rel).unwrap().to_string();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    p.set_sink(Arc::new(move |e| ev.lock().unwrap().push(e)));
    let out = apply(&p, vec![remove_op(rel, B3::of(&bytes))]).unwrap();
    assert_outcomes(&out, &[Outcome::Done(None)], "the unheld remove");
    let got: Vec<String> = events.lock().unwrap().iter().map(event_text).collect();
    assert!(
        got.iter().any(|e| e == &format!("DocRemoved({id})")),
        "the editor hears DocRemoved; got [{}]",
        got.join(", ")
    );
    assert!(
        got.iter().any(|e| e == "TreeChanged"),
        "the editor hears TreeChanged; got [{}]",
        got.join(", ")
    );
}

#[test]
fn a_same_folder_rename_tells_the_editor() {
    let (_tmp, root) = copy_fixture("en-id");
    let from = "manuscript/j8f4b/oldname.md";
    let to = "manuscript/j8f4b/newname.md";
    let bytes = b"---\nid: j8f40002\n---\nBody.\n".to_vec();
    put(&root, from, std::str::from_utf8(&bytes).unwrap());
    let mut p = Project::open(&root).unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    p.set_sink(Arc::new(move |e| ev.lock().unwrap().push(e)));
    let out = apply(&p, vec![rename_op(from, to, B3::of(&bytes))]).unwrap();
    assert_outcomes(&out, &[Outcome::Done(Some(B3::of(&bytes)))], "the rename");
    let got: Vec<String> = events.lock().unwrap().iter().map(event_text).collect();
    assert!(
        got.iter().any(|e| e == "TreeChanged"),
        "the editor hears TreeChanged; got [{}]",
        got.join(", ")
    );
}

#[test]
fn remove_and_rename_events_fire() {
    let (_tmp, root) = copy_fixture("en-id");
    let gone = "manuscript/j8t2/gone.md";
    let gone_bytes = scene("j8t20001", "Gone").into_bytes();
    put(&root, gone, std::str::from_utf8(&gone_bytes).unwrap());
    let from = "manuscript/j8t2/oldname.md";
    let to = "manuscript/j8t2/newname.md";
    let moved_bytes = b"---\nid: j8t20002\n---\nBody.\n".to_vec();
    put(&root, from, std::str::from_utf8(&moved_bytes).unwrap());
    let mut p = Project::open(&root).unwrap();
    let id = p.lock().store.id_by_path(gone).unwrap().to_string();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    p.set_sink(Arc::new(move |e| ev.lock().unwrap().push(e)));
    apply(&p, vec![remove_op(gone, B3::of(&gone_bytes))]).unwrap();
    apply(&p, vec![rename_op(from, to, B3::of(&moved_bytes))]).unwrap();
    let got: Vec<String> = events.lock().unwrap().iter().map(event_text).collect();
    assert!(
        got.iter().any(|e| e == &format!("DocRemoved({id})")),
        "a remove gives DocRemoved; got [{}]",
        got.join(", ")
    );
    assert!(
        got.iter().any(|e| e == "TreeChanged"),
        "a same-folder rename gives TreeChanged; got [{}]",
        got.join(", ")
    );
}

#[test]
fn a_remove_written_back_in_its_batch_sends_no_doc_removed() {
    let (_tmp, root) = copy_fixture("en-id");
    let rel = "manuscript/j8wb/back.md";
    let bytes = scene("j8wb0001", "Back").into_bytes();
    put(&root, rel, std::str::from_utf8(&bytes).unwrap());
    let mut p = Project::open(&root).unwrap();
    let id = p.lock().store.id_by_path(rel).unwrap().to_string();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    p.set_sink(Arc::new(move |e| ev.lock().unwrap().push(e)));
    let out = apply(
        &p,
        vec![
            remove_op(rel, B3::of(&bytes)),
            write_op(rel, &bytes, Expect::Absent),
        ],
    )
    .unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Done(None), Outcome::Done(Some(B3::of(&bytes)))],
        "remove then write-back",
    );
    let got: Vec<String> = events.lock().unwrap().iter().map(event_text).collect();
    assert!(
        got.iter().all(|e| e != &format!("DocRemoved({id})")),
        "no DocRemoved for the doc written back; got [{}]",
        got.join(", ")
    );
}

#[test]
fn a_respell_onto_a_separate_file_is_occupied() {
    let (_tmp, root) = copy_fixture("en-id");
    put(&root, "KALEM.YAML", "not the project file\n");
    let mixed = "manuscript/j8f1/Case.md";
    let lower = "manuscript/j8f1/case.md";
    let upper = scene("j8f10001", "Upper").into_bytes();
    let downer = scene("j8f10002", "Lower").into_bytes();
    put(&root, mixed, std::str::from_utf8(&upper).unwrap());
    put(&root, lower, std::str::from_utf8(&downer).unwrap());
    if std::fs::read(root.join(mixed)).unwrap() == std::fs::read(root.join(lower)).unwrap() {
        eprintln!("skipping a_respell_onto_a_separate_file_is_occupied: this disk folds case");
        return;
    }
    let p = Project::open(&root).unwrap();
    assert!(
        disk_folds_case(&p.lock().disk),
        "the probe says the disk folds"
    );
    let out = apply(&p, vec![rename_op(mixed, lower, B3::of(&upper))]).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Failed(LocalFail::TargetOccupied)],
        "the respell onto a separate file",
    );
    assert_eq!(
        std::fs::read(root.join(mixed)).unwrap(),
        upper,
        "the source keeps its bytes"
    );
    assert_eq!(
        std::fs::read(root.join(lower)).unwrap(),
        downer,
        "the separate target keeps its bytes"
    );
}

#[test]
fn the_respell_branch_runs_on_a_case_sensitive_disk() {
    let (_tmp, root) = copy_fixture("en-id");
    put(&root, "KALEM.YAML", "not the project file\n");
    let mixed = "manuscript/j8t1/Case.md";
    let lower = "manuscript/j8t1/case.md";
    let upper = scene("j8t10001", "Upper").into_bytes();
    let downer = scene("j8t10002", "Lower").into_bytes();
    put(&root, mixed, std::str::from_utf8(&upper).unwrap());
    put(&root, lower, std::str::from_utf8(&downer).unwrap());
    if std::fs::read(root.join(mixed)).unwrap() == std::fs::read(root.join(lower)).unwrap() {
        eprintln!("skipping the_respell_branch_runs_on_a_case_sensitive_disk: folding disk");
        return;
    }
    let p = Project::open(&root).unwrap();
    assert!(
        disk_folds_case(&p.lock().disk),
        "the probe says the disk folds"
    );
    let out = apply(&p, vec![rename_op(mixed, lower, B3::of(&upper))]).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Failed(LocalFail::TargetOccupied)],
        "the respell onto a separate file",
    );
    assert_eq!(
        std::fs::read(root.join(mixed)).unwrap(),
        upper,
        "the source keeps its bytes"
    );
    assert_eq!(
        std::fs::read(root.join(lower)).unwrap(),
        downer,
        "the separate target keeps its bytes"
    );
}

#[test]
fn a_folder_case_respell_keeps_store_and_disk_in_step() {
    let (_tmp, root) = copy_fixture("en-id");
    let from = "manuscript/j8f11/old.md";
    let to = "manuscript/J8F11/old.md";
    let bytes = scene("j8f110001", "Respelt folder").into_bytes();
    put(&root, from, std::str::from_utf8(&bytes).unwrap());
    let p = Project::open(&root).unwrap();
    let folds = disk_folds_case(&p.lock().disk);
    let expected = if folds { from } else { to };
    let out = apply(&p, vec![rename_op(from, to, B3::of(&bytes))]).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Done(Some(B3::of(&bytes)))],
        "the folder-case rename",
    );
    assert_eq!(
        p.lock().store.id_by_path(expected),
        Some("j8f110001"),
        "the node uses the disk's path after the closing rescan"
    );
    assert_eq!(std::fs::read(root.join(expected)).unwrap(), bytes);
    let names = p.lock().disk.names("manuscript").unwrap();
    let parent = expected.rsplit('/').nth(1).unwrap();
    assert!(
        names.iter().any(|n| n.as_str() == parent),
        "the disk holds the spelling {parent}; has {names:?}"
    );

    if folds {
        let leaf_to = "manuscript/J8F11/Old.md";
        let out = apply(&p, vec![rename_op(from, leaf_to, B3::of(&bytes))]).unwrap();
        assert_outcomes(
            &out,
            &[Outcome::Done(Some(B3::of(&bytes)))],
            "the leaf respell",
        );
        let disk_path = "manuscript/j8f11/Old.md";
        let guard = p.lock();
        assert_eq!(guard.store.id_by_path(disk_path), Some("j8f110001"));
        assert_eq!(guard.store.id_by_path(from), None);
        assert_eq!(guard.store.id_by_path(leaf_to), None);
        assert!(
            guard
                .disk
                .names("manuscript")
                .unwrap()
                .contains(&"j8f11".into())
        );
        let names = guard.disk.names("manuscript/j8f11").unwrap();
        assert!(names.contains(&"Old.md".into()));
        assert!(!names.contains(&"old.md".into()));
        assert_eq!(std::fs::read(root.join(disk_path)).unwrap(), bytes);
    }
}

#[test]
fn same_entry_reads_the_listing() {
    use super::apply::{SameEntry, same_entry};

    let mut one = |dir: &str| -> Result<Vec<String>, ()> {
        assert_eq!(dir, "manuscript/j8");
        Ok(vec!["Case.md".to_string()])
    };
    assert!(matches!(
        same_entry("manuscript/j8/Case.md", "manuscript/j8/case.md", &mut one),
        SameEntry::Same
    ));

    let mut both = |dir: &str| -> Result<Vec<String>, ()> {
        assert_eq!(dir, "manuscript");
        Ok(vec!["Straße.md".to_string(), "Straẞe.md".to_string()])
    };
    assert!(matches!(
        same_entry("manuscript/Straße.md", "manuscript/Straẞe.md", &mut both),
        SameEntry::Separate
    ));

    let mut parents = |dir: &str| -> Result<Vec<String>, ()> {
        assert_eq!(dir, "manuscript");
        Ok(vec!["ch1".to_string(), "CH1".to_string()])
    };
    assert!(matches!(
        same_entry("manuscript/ch1/x.md", "manuscript/CH1/x.md", &mut parents),
        SameEntry::Separate
    ));

    let mut failing = |dir: &str| -> Result<Vec<String>, ()> {
        assert_eq!(dir, "manuscript/j8");
        Err(())
    };
    assert!(matches!(
        same_entry(
            "manuscript/j8/Case.md",
            "manuscript/j8/case.md",
            &mut failing
        ),
        SameEntry::Unreadable
    ));
}

fn holding(path: &str, bytes: &[u8]) -> Opaque {
    let mut opaque = Opaque::new();
    opaque
        .entry(path.to_string())
        .or_default()
        .insert(B3::of(bytes));
    opaque
}

#[test]
fn a_batch_that_unwinds_still_holds_its_files() {
    let (_tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let env = |_: &str| -> Option<String> { None };
    let p = Project::open_env_seeded(
        fs.clone(),
        &root,
        &env,
        false,
        Opaque::new(),
        std::collections::BTreeMap::new(),
    )
    .unwrap();
    let first = "manuscript/j8u4a/held.md";
    let first_bytes = b"---\ntitle: Held\n---\nBody.\n".to_vec();
    let second = "manuscript/j8u4a/next.md";
    let second_bytes = scene("j8u40002", "Next").into_bytes();
    fs.panic_write_at.store(2, Ordering::SeqCst);
    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: false,
        ops: vec![
            write_op(first, &first_bytes, Expect::Absent),
            write_op(second, &second_bytes, Expect::Absent),
        ],
        opaque: holding(first, &first_bytes),
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        p.shared().sync_apply(&batch)
    }));
    assert!(r.is_err(), "the batch unwinds");
    let stale_after_unwind = !p.view_complete();
    p.external_changed(&[root.join(first)]);
    assert_eq!(
        std::fs::read(root.join(first)).unwrap(),
        first_bytes,
        "the first file's bytes are unchanged (not adopted)"
    );
    assert!(
        stale_after_unwind,
        "a batch that unwinds leaves the project stale"
    );
    assert!(!root.join(second).exists(), "the second write never landed");
}

#[test]
fn a_finished_batch_keeps_only_its_own_opaque_set() {
    let (_tmp, root) = copy_fixture("en-id");
    let p = Project::open(&root).unwrap();
    let old = "manuscript/j8u4b/old.md";
    let old_bytes = b"---\ntitle: Old\n---\nBody.\n".to_vec();
    put_bytes(&root, old, &old_bytes);
    p.set_opaque(holding(old, &old_bytes));
    let rel = "manuscript/j8u4b/new.md";
    let bytes = scene("j8u40003", "New").into_bytes();
    let opaque = holding(rel, &bytes);
    p.shared()
        .sync_apply(&ApplyBatch {
            first_sync_prior: Default::default(),
            checkpoint: false,
            ops: vec![write_op(rel, &bytes, Expect::Absent)],
            opaque: opaque.clone(),
        })
        .unwrap();
    assert!(
        p.lock().opaque == opaque,
        "a finished batch ends with exactly its own opaque set"
    );
}

#[test]
fn a_recovered_lock_starts_from_zero_reacting() {
    let (_tmp, root) = copy_fixture("en-id");
    std::fs::create_dir_all(root.join("manuscript/j8f12")).unwrap();
    let p = Project::open(&root).unwrap();
    let external = Arc::new(Mutex::new(Vec::<String>::new()));
    let e = external.clone();
    p.disk_subscribe(
        Arc::new(|_| {}),
        Arc::new(move |paths| {
            e.lock()
                .unwrap()
                .extend(paths.iter().map(ToString::to_string))
        }),
    );
    let shared = p.shared();
    shared.inner().disk.react_begin();
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _held = shared.inner();
        panic!("poison the Inner lock");
    }));
    shared
        .inner()
        .disk
        .write("manuscript/j8f12/note.md", b"hello")
        .unwrap();
    assert!(
        external.lock().unwrap().is_empty(),
        "no write is reported as external after recovery"
    );
}

#[test]
#[cfg(unix)]
fn a_write_through_a_link_is_refused() {
    let (tmp, root) = copy_fixture("en-id");
    let outside = tmp.path().join("outside-j8link5");
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("manuscript/linked5")).unwrap();
    let p = Project::open(&root).unwrap();
    let rel = "manuscript/linked5/x.md";
    let bytes = scene("j8link501", "Elsewhere").into_bytes();
    let out = apply(&p, vec![write_op(rel, &bytes, Expect::Absent)]).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Failed(LocalFail::Locked)],
        "a write through a link",
    );
    assert!(
        std::fs::read_dir(&outside).unwrap().next().is_none(),
        "nothing lands outside the root"
    );
    let read = p.sync_read(&[rel.to_string()]);
    assert!(
        read[0].bytes.is_none(),
        "a read through a link answers none"
    );
    let shown = crate::core::shown::path(rel);
    let lines: Vec<String> = captured_log()
        .into_iter()
        .filter(|line| line.contains(&shown))
        .collect();
    assert_eq!(lines.len(), 2, "one log line per refusal: {lines:?}");
    let named: Vec<String> = captured_log()
        .into_iter()
        .filter(|line| line.contains("linked5"))
        .collect();
    assert!(named.is_empty(), "no line names the folder: {named:?}");
}

#[test]
#[cfg(unix)]
fn a_link_in_any_op_path_is_refused() {
    let (tmp, root) = copy_fixture("en-id");
    let outside = tmp.path().join("outside-j8link7");
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("manuscript/linked7")).unwrap();
    let p = Project::open(&root).unwrap();
    let bytes = scene("j8link701", "Elsewhere").into_bytes();
    let through = "manuscript/linked7/x.md";
    let out = apply(
        &p,
        vec![
            write_op(through, &bytes, Expect::Absent),
            rename_op(through, "manuscript/j8link7/moved.md", B3::of(&bytes)),
            rename_op("manuscript/j8link7/a.md", through, B3::of(&bytes)),
            copy_op(through, &bytes, 1_700_000_000),
            remove_op(through, B3::of(&bytes)),
        ],
    )
    .unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Failed(LocalFail::Locked); 5],
        "every op through a link",
    );
    assert!(
        std::fs::read_dir(&outside).unwrap().next().is_none(),
        "nothing lands outside the root"
    );
    let read = p.sync_read(&[through.to_string()]);
    assert!(
        read[0].bytes.is_none(),
        "a read through a link answers none"
    );
}

#[test]
fn a_received_file_is_never_swept_as_a_onedrive_copy() {
    for syncs in [false, true] {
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
        p.set_syncs_through_kalem(syncs);
        let original = "manuscript/j7od2/rooftop.md";
        let copy = "manuscript/j7od2/rooftop-OLD.md";
        put(&root, original, &scene("j7f20002", "Roof"));
        let copy_bytes = scene("j7f20002", "Roof, another device").into_bytes();
        let out = apply(&p, vec![write_op(copy, &copy_bytes, Expect::Absent)]).unwrap();
        assert_outcomes(
            &out,
            &[Outcome::Done(Some(B3::of(&copy_bytes)))],
            "the received write",
        );
        let what = if syncs { "switch on" } else { "switch off" };
        assert!(
            root.join(copy).exists(),
            "{what}: the received file stays at its path"
        );
        let view = p.sync_scan(&Scope::All, &Opaque::new());
        if syncs {
            assert!(
                view.files.contains_key(copy),
                "{what}: the scan reports the received file"
            );
        } else {
            assert!(
                !view.files.contains_key(copy),
                "{what}: the scan still excludes the OneDrive copy"
            );
        }
    }
}

#[test]
fn contained_refuses_windows_aliases() {
    use super::apply::{contained, contained_for};
    for bad in [
        "C:/manuscript/x.md",
        "manuscript/D:x.md",
        "manuscript/a.md.",
        "manuscript/x /y.md",
    ] {
        assert!(
            !contained_for(bad, true),
            "{bad:?} stays outside the project on Windows"
        );
    }
    assert!(
        contained_for("manuscript/ok.md", true),
        "an ordinary path is contained on Windows"
    );
    for ok in [
        "C:/manuscript/x.md",
        "manuscript/D:x.md",
        "manuscript/a.md.",
        "manuscript/x /y.md",
    ] {
        assert!(contained_for(ok, false), "{ok:?} stays allowed off Windows");
    }
    assert!(
        contained("manuscript/ok.md"),
        "an ordinary path is contained"
    );
}

#[test]
fn a_failed_sidecar_leaves_no_orphan_copy() {
    let (_tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let env = |_: &str| -> Option<String> { None };
    let p = Project::open_env_seeded(
        fs.clone(),
        &root,
        &env,
        false,
        Opaque::new(),
        std::collections::BTreeMap::new(),
    )
    .unwrap();
    fs.fail_writes.store(1, Ordering::SeqCst);
    let bytes = scene("j8f90001", "Copy").into_bytes();
    let out = apply(
        &p,
        vec![copy_op("manuscript/j8f9a/orig.md", &bytes, 1_700_000_000)],
    )
    .unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Failed(LocalFail::Locked)],
        "the copy with a failed sidecar",
    );
    let left: Vec<String> = files_under(&root)
        .into_iter()
        .filter(|f| f.starts_with(".kalem/conflicts/"))
        .collect();
    assert!(left.is_empty(), "no orphan copy is left; got {left:?}");
}

#[test]
fn a_failed_write_leaves_no_empty_folder() {
    let (_tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let env = |_: &str| -> Option<String> { None };
    let p = Project::open_env_seeded(
        fs.clone(),
        &root,
        &env,
        false,
        Opaque::new(),
        std::collections::BTreeMap::new(),
    )
    .unwrap();
    fs.fail_writes.store(1, Ordering::SeqCst);
    let rel = "manuscript/j8f9b-newdir/x.md";
    let bytes = scene("j8f90002", "Failed").into_bytes();
    let out = apply(&p, vec![write_op(rel, &bytes, Expect::Absent)]).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Failed(LocalFail::Locked)],
        "the failed write",
    );
    assert!(
        !root.join("manuscript/j8f9b-newdir").exists(),
        "no empty folder is left"
    );
}

#[test]
fn a_write_that_landed_is_done() {
    let (_tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let env = |_: &str| -> Option<String> { None };
    let mut p = Project::open_env_seeded(
        fs.clone(),
        &root,
        &env,
        false,
        Opaque::new(),
        std::collections::BTreeMap::new(),
    )
    .unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    p.set_sink(Arc::new(move |e| ev.lock().unwrap().push(e)));
    fs.fail_sync_dirs.store(1, Ordering::SeqCst);
    let rel = "manuscript/j8f9c/landed.md";
    let bytes = scene("j8f90003", "Landed").into_bytes();
    let out = apply(&p, vec![write_op(rel, &bytes, Expect::Absent)]).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Done(Some(B3::of(&bytes)))],
        "the write that landed",
    );
    assert_eq!(
        std::fs::read(root.join(rel)).unwrap(),
        bytes,
        "the target holds the new bytes"
    );
    let got: Vec<String> = events.lock().unwrap().iter().map(event_text).collect();
    assert!(
        got.iter().any(|e| e == "TreeChanged"),
        "the path is touched so the editor hears it; got [{}]",
        got.join(", ")
    );
}

#[test]
fn failed_copy_blocks_writes_and_the_whole_rename_chain() {
    for writes_before_failure in [0, 1] {
        for size in [64, crate::core::project::RENAME_HASH_MAX as usize + 1] {
            let (_tmp, root) = copy_fixture("en-id");
            let fs = Arc::new(FaultFs::default());
            let p = Project::open_env_seeded(
                fs.clone(),
                &root,
                &|_| None,
                false,
                Opaque::new(),
                BTreeMap::new(),
            )
            .unwrap();
            let (from, mid, to) = (
                "research/first.bin",
                "research/mid.bin",
                "research/last.bin",
            );
            let prior = b"writer bytes";
            let after = vec![b'r'; size];
            let hash = B3::of(prior);
            put_bytes(&root, from, prior);
            fs.ok_writes.store(writes_before_failure, Ordering::SeqCst);
            fs.fail_writes.store(1, Ordering::SeqCst);
            let ops = vec![
                copy_op(to, prior, 1_700_000_000),
                rename_op(from, mid, hash),
                rename_op(mid, to, hash),
                write_op(to, &after, Expect::Is(hash)),
                remove_op(from, hash),
                write_op("research/unrelated.bin", b"unrelated", Expect::Absent),
            ];
            let out = apply(&p, ops.clone()).unwrap();
            assert_outcomes(
                &out[..5],
                &[
                    Outcome::Failed(LocalFail::Locked),
                    Outcome::Failed(LocalFail::Protection),
                    Outcome::Failed(LocalFail::Protection),
                    Outcome::Failed(LocalFail::Protection),
                    Outcome::Failed(LocalFail::Protection),
                ],
                "every dependent operation waits",
            );
            assert_eq!(std::fs::read(root.join(from)).unwrap(), prior);
            assert_eq!(
                std::fs::read(root.join("research/unrelated.bin")).unwrap(),
                b"unrelated"
            );
            assert!(
                p.conflicts_list().unwrap().is_empty(),
                "an incomplete copy is hidden"
            );
            let out = apply(&p, ops).unwrap();
            assert_outcomes(
                &out[..4],
                &[
                    Outcome::Done(Some(hash)),
                    Outcome::Done(Some(hash)),
                    Outcome::Done(Some(hash)),
                    Outcome::Done(Some(B3::of(&after))),
                ],
                "the retry repairs or creates the copy first",
            );
            assert_eq!(p.conflicts_list().unwrap().len(), 1);
            apply(&p, vec![copy_op(to, prior, 1_700_000_001)]).unwrap();
            assert_eq!(
                p.conflicts_list().unwrap().len(),
                1,
                "the third try reuses the copy"
            );
        }
    }
}

#[test]
fn a_first_sync_replacement_uses_the_pre_rename_checkpoint_or_saves_a_copy() {
    for with_history in [true, false] {
        let (_tmp, root) = copy_fixture("en-id");
        let mut p = Project::open(&root).unwrap();
        let repos = tempfile::tempdir().unwrap();
        if with_history {
            history_on(&mut p, repos.path());
        }
        let (from, to) = ("research/kept-original.bin", "research/renamed.bin");
        let prior = b"writer bytes";
        let hash = B3::of(prior);
        put_bytes(&root, from, prior);
        let mut plan = batch(
            true,
            vec![
                rename_op(from, to, hash),
                write_op(to, b"vault bytes", Expect::Is(hash)),
            ],
        );
        plan.first_sync_prior.insert(to.into(), from.into());
        let out = p.shared().sync_apply(&plan).unwrap();
        assert_outcomes(
            &out,
            &[
                Outcome::Done(Some(hash)),
                Outcome::Done(Some(B3::of(b"vault bytes"))),
            ],
            "replacement lands",
        );
        assert_eq!(std::fs::read(root.join(to)).unwrap(), b"vault bytes");
        if with_history {
            assert_eq!(head_files(&p).get(from).unwrap(), prior);
            assert!(
                p.conflicts_list().unwrap().is_empty(),
                "the exact old blob covers the rename"
            );
        } else {
            let copies = p.conflicts_list().unwrap();
            assert_eq!(
                copies[0].owner,
                Some(crate::core::model::ConflictOwner::EarlierLocal)
            );
            assert_eq!(
                copies[0].cause,
                Some(crate::core::model::ConflictCause::HistoryFallback)
            );
            assert_eq!(copies.len(), 1);
            assert_eq!(
                std::fs::read(root.join(".kalem/conflicts").join(&copies[0].id)).unwrap(),
                prior
            );
        }
    }
}

#[test]
fn a_failed_safety_copy_leaves_a_renamed_file_readable_for_retry() {
    let (_tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let p = Project::open_env_seeded(
        fs.clone(),
        &root,
        &|_| None,
        false,
        Opaque::new(),
        BTreeMap::new(),
    )
    .unwrap();
    let (from, to) = ("research/prior.bin", "research/after.bin");
    let prior = b"writer bytes";
    let hash = B3::of(prior);
    put_bytes(&root, from, prior);
    let mut planned = batch(
        true,
        vec![
            rename_op(from, to, hash),
            write_op(to, b"vault bytes", Expect::Is(hash)),
        ],
    );
    planned.first_sync_prior.insert(to.into(), from.into());
    fs.fail_writes.store(1, Ordering::SeqCst);
    let out = p.shared().sync_apply(&planned).unwrap();
    assert_outcomes(
        &out,
        &[
            Outcome::Done(Some(hash)),
            Outcome::Failed(LocalFail::Protection),
        ],
        "rename held both versions",
    );
    assert!(!root.join(from).exists());
    assert_eq!(std::fs::read(root.join(to)).unwrap(), prior);
    drop(p);
    let p = Project::open(&root).unwrap();
    planned.ops.remove(0);
    let out = p.shared().sync_apply(&planned).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Done(Some(B3::of(b"vault bytes")))],
        "retry protects the bytes at the renamed path",
    );
    assert_eq!(p.conflicts_list().unwrap().len(), 1);
}

#[test]
fn first_sync_protects_files_that_history_omits() {
    let (_tmp, root) = copy_fixture("en-id");
    let mut project = Project::open(&root).unwrap();
    let repos = tempfile::tempdir().unwrap();
    history_on(&mut project, repos.path());
    put_bytes(&root, ".gitignore", b"/research/ignored.bin\n");

    for path in [".kalem/ai/notes.bin", "research/ignored.bin"] {
        put_bytes(&root, path, b"writer notes");
        let mut guarded = batch(
            true,
            vec![write_op(
                path,
                b"remote notes",
                Expect::Is(B3::of(b"writer notes")),
            )],
        );
        guarded
            .first_sync_prior
            .insert(path.to_owned(), path.to_owned());
        let out = project.shared().sync_apply(&guarded).unwrap();
        assert_outcomes(
            &out,
            &[Outcome::Done(Some(B3::of(b"remote notes")))],
            "omitted files get a conflict copy",
        );
        assert_eq!(std::fs::read(root.join(path)).unwrap(), b"remote notes");
        assert!(!head_files(&project).contains_key(path));
        let copy = project
            .conflicts_list()
            .unwrap()
            .into_iter()
            .find(|copy| copy.path == path)
            .unwrap();
        assert_eq!(
            std::fs::read(root.join(".kalem/conflicts").join(copy.id)).unwrap(),
            b"writer notes"
        );
    }
}

#[test]
fn remote_displacement_stage_refuses_an_unreadable_or_changed_source() {
    let (_tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let project = Project::open_env_seeded(
        fs.clone(),
        &root,
        &|_| None,
        false,
        Opaque::new(),
        BTreeMap::new(),
    )
    .unwrap();
    let source = "research/appendix.bin";
    let target = ".kalem/recovery/first-sync/copy";
    put_bytes(&root, source, b"writer notes");
    let shared = project.shared();
    let expect = B3::of(b"writer notes");
    fs.fail_reads.store(1, Ordering::SeqCst);
    assert!(!shared.stage_first_sync(source, target, expect));
    assert!(!shared.stage_first_sync(source, target, B3::of(b"changed")));
    assert!(!root.join(target).exists());
    assert!(shared.stage_first_sync(source, target, expect));
    assert_eq!(std::fs::read(root.join(target)).unwrap(), b"writer notes");
    let metadata: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join(target).with_extension("json")).unwrap())
            .unwrap();
    assert_eq!(metadata["source"], source);
    assert!(!shared.clean_first_sync_stage(target, B3::of(b"different hash")));
    assert_eq!(std::fs::read(root.join(target)).unwrap(), b"writer notes");
    assert!(shared.clean_first_sync_stage(target, expect));
    assert!(!root.join(target).exists());
    assert!(!root.join(target).with_extension("json").exists());
    assert!(
        shared.clean_first_sync_stage(target, expect),
        "cleanup is idempotent"
    );
}

#[test]
fn an_unrelated_copy_hash_cannot_authorize_displacement() {
    for write in [true, false] {
        for size in [16, crate::core::project::RENAME_HASH_MAX as usize + 1] {
            let (_tmp, root) = copy_fixture("en-id");
            let project = Project::open(&root).unwrap();
            let path = "research/writer.bin";
            let prior = b"the writer's original words";
            put_bytes(&root, path, prior);
            let hash = B3::of(prior);
            let displace = if write {
                write_op(path, &vec![b'x'; size], Expect::Is(hash))
            } else {
                remove_op(path, hash)
            };
            let out = apply(&project, vec![copy_op(path, b"other words", 0), displace]).unwrap();
            assert_outcomes(
                &out[1..],
                &[Outcome::Failed(LocalFail::Protection)],
                "the other hash cannot protect this file",
            );
            assert_eq!(std::fs::read(root.join(path)).unwrap(), prior);
        }
    }
}

#[test]
fn first_sync_removes_and_large_writes_protect_the_prior_bytes() {
    for (large, history, fail) in [
        (false, false, false),
        (false, true, false),
        (false, false, true),
        (true, false, false),
        (true, false, true),
    ] {
        let (_tmp, root) = copy_fixture("en-id");
        let fs = Arc::new(FaultFs::default());
        let mut project = Project::open_env_seeded(
            fs.clone(),
            &root,
            &|_| None,
            false,
            Opaque::new(),
            BTreeMap::new(),
        )
        .unwrap();
        let repos = tempfile::tempdir().unwrap();
        if history {
            history_on(&mut project, repos.path());
        }
        let path = "research/prior.bin";
        let size = if large {
            crate::core::project::RENAME_HASH_MAX as usize + 1
        } else {
            32
        };
        let prior = vec![b'p'; size];
        put_bytes(&root, path, &prior);
        let hash = B3::of(&prior);
        let op = if large {
            write_op(path, &vec![b'v'; size], Expect::Is(hash))
        } else {
            remove_op(path, hash)
        };
        let mut plan = batch(true, vec![op]);
        plan.first_sync_prior.insert(path.into(), path.into());
        fs.fail_writes.store(usize::from(fail), Ordering::SeqCst);
        let out = project.shared().sync_apply(&plan).unwrap();
        if fail {
            assert_outcomes(
                &out,
                &[Outcome::Failed(LocalFail::Protection)],
                "a failed safety copy leaves the file",
            );
            assert_eq!(std::fs::read(root.join(path)).unwrap(), prior);
        } else if large {
            assert_outcomes(
                &out,
                &[Outcome::Done(Some(B3::of(&vec![b'v'; size])))],
                "the protected large write lands",
            );
        } else {
            assert_outcomes(&out, &[Outcome::Done(None)], "the protected removal lands");
            assert!(!root.join(path).exists());
        }
        let copies = project.conflicts_list().unwrap();
        assert_eq!(copies.len(), usize::from(!history && !fail));
        for copy in copies {
            assert_eq!(
                std::fs::read(root.join(".kalem/conflicts").join(copy.id)).unwrap(),
                prior
            );
        }
        if history {
            assert_eq!(head_files(&project).get(path), Some(&prior));
        }
    }
}

#[test]
fn a_failed_copy_does_not_block_the_previous_occupants_dodge() {
    let (_tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let project = Project::open_env_seeded(
        fs.clone(),
        &root,
        &|_| None,
        false,
        Opaque::new(),
        BTreeMap::new(),
    )
    .unwrap();
    let from = "research/writer.bin";
    let target = "research/vault.bin";
    let dodge = "research/vault-2.bin";
    let ours = b"writer";
    let other = b"occupant";
    put_bytes(&root, from, ours);
    put_bytes(&root, target, other);
    let plan = |copied: &[u8]| {
        vec![
            copy_op(target, copied, 0),
            rename_op(target, dodge, B3::of(other)),
            rename_op(from, target, B3::of(ours)),
            write_op(target, b"vault", Expect::Is(B3::of(ours))),
            write_op(dodge, b"updated occupant", Expect::Is(B3::of(other))),
        ]
    };
    fs.fail_writes.store(1, Ordering::SeqCst);
    let out = apply(&project, plan(ours)).unwrap();
    assert_outcomes(
        &out,
        &[
            Outcome::Failed(LocalFail::Locked),
            Outcome::Done(Some(B3::of(other))),
            Outcome::Failed(LocalFail::Protection),
            Outcome::Failed(LocalFail::Protection),
            Outcome::Done(Some(B3::of(b"updated occupant"))),
        ],
        "only the affected file waits",
    );
    assert_eq!(std::fs::read(root.join(from)).unwrap(), ours);
    assert_eq!(
        std::fs::read(root.join(dodge)).unwrap(),
        b"updated occupant"
    );

    std::fs::rename(root.join(dodge), root.join(target)).unwrap();
    put_bytes(&root, target, other);
    let out = apply(&project, plan(other)).unwrap();
    assert_outcomes(
        &out[3..4],
        &[Outcome::Failed(LocalFail::Protection)],
        "copying the previous occupant does not protect the incoming file",
    );
    assert_eq!(std::fs::read(root.join(target)).unwrap(), ours);
}

#[test]
fn a_retry_with_different_bytes_retires_the_orphan_sidecar() {
    let (_tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let project = Project::open_env_seeded(
        fs.clone(),
        &root,
        &|_| None,
        false,
        Opaque::new(),
        BTreeMap::new(),
    )
    .unwrap();
    let path = "research/writer.bin";
    fs.ok_writes.store(1, Ordering::SeqCst);
    fs.fail_writes.store(1, Ordering::SeqCst);
    assert_outcomes(
        &apply(&project, vec![copy_op(path, b"earlier", 0)]).unwrap(),
        &[Outcome::Failed(LocalFail::Locked)],
        "the first copy fails",
    );
    assert!(project.conflicts_list().unwrap().is_empty());
    assert_outcomes(
        &apply(&project, vec![copy_op(path, b"later", 0)]).unwrap(),
        &[Outcome::Done(Some(B3::of(b"later")))],
        "the later copy lands",
    );
    let files = std::fs::read_dir(root.join(".kalem/conflicts"))
        .unwrap()
        .count();
    assert_eq!(files, 2);
    let copies = project.conflicts_list().unwrap();
    assert_eq!(copies.len(), 1);
    assert_eq!(
        std::fs::read(root.join(".kalem/conflicts").join(&copies[0].id)).unwrap(),
        b"later"
    );
}

#[test]
fn a_raced_copy_at_a_reused_source_cannot_authorize_a_write_after_the_rename() {
    let (_tmp, root) = copy_fixture("en-id");
    let project = Project::open(&root).unwrap();
    let source = "research/source.bin";
    let target = "research/renamed.bin";
    let incoming = "research/incoming.bin";
    let prior = b"writer words";
    let raced = b"other words";
    put_bytes(&root, source, prior);
    put_bytes(&root, incoming, raced);
    let ops = vec![
        copy_op(source, raced, 0),
        rename_op(source, target, B3::of(prior)),
        rename_op(incoming, source, B3::of(raced)),
        write_op(target, b"synced words", Expect::Is(B3::of(prior))),
    ];
    let out = apply(&project, ops).unwrap();
    assert_outcomes(
        &out[3..],
        &[Outcome::Failed(LocalFail::Protection)],
        "the copy must protect the renamed writer file",
    );
    assert_eq!(std::fs::read(root.join(target)).unwrap(), prior);
    assert_eq!(std::fs::read(root.join(source)).unwrap(), raced);
}

#[test]
fn an_unreadable_earlier_copy_does_not_block_a_fresh_one() {
    let (_tmp, root) = copy_fixture("en-id");
    let project = Project::open(&root).unwrap();
    let path = "research/writer.bin";
    let copy = copy_op(path, b"writer", 0);
    apply(&project, vec![copy.clone()]).unwrap();
    let old = &project.conflicts_list().unwrap()[0].id;
    let unreadable = root.join(".kalem/conflicts").join(old);
    std::fs::remove_file(&unreadable).unwrap();
    std::fs::create_dir(&unreadable).unwrap();
    assert_outcomes(
        &apply(&project, vec![copy]).unwrap(),
        &[Outcome::Done(Some(B3::of(b"writer")))],
        "an unreadable copy does not stop the new one",
    );
    let copies = project.conflicts_list().unwrap();
    assert!(copies.iter().any(|copy| copy.id != *old));
}

fn conflict_fixture(case: &str) -> serde_json::Value {
    let fixtures: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/contract/conflict-open.json"
    ))
    .unwrap();
    let fixture = &fixtures["conflicts"][case];
    assert!(fixture.is_object(), "{case}");
    fixture.clone()
}

#[test]
fn planner_copies_keep_their_bytes_and_provenance_through_sync_apply() {
    use kalem_sync_engine::crypto::derive::{blob_key, content_key, ident_key, name_key};
    use kalem_sync_engine::crypto::secret::ProjectKey;
    use kalem_sync_engine::local::{LocalEntry, LocalView};
    use kalem_sync_engine::meta::FileMeta;
    use kalem_sync_engine::model::{DeviceId, Ident, IdentOf, Millis, Stamp, Version};
    use kalem_sync_engine::plan::{
        Config, FirstSyncAnswer, PlanCtx, RemoteObject, RemoteView, plan,
    };
    use kalem_sync_engine::state::{Base, Entry};
    use kalem_sync_engine::vault::VaultKeys;

    let mut key_bytes = kalem_sync_engine::crypto::secret::random_array().unwrap();
    *key_bytes = [0x5a; 32];
    let pk = ProjectKey::from_bytes(key_bytes);
    let vault = VaultKeys {
        rpid: "a".repeat(26),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    };
    let config = Config::new(
        1,
        "1.0.0".into(),
        super::in_scope,
        super::id_line_ident,
        1_000_000,
        None,
    );
    let original = "manuscript/kedatangan/rooftop.md";
    let id = Ident::parse("r8w1n0te").unwrap();
    let ident = IdentOf::Id(id.clone());
    let key = vault.key_of(original, &ident);
    let writer = DeviceId::parse("abcdefgh").unwrap();
    let other = DeviceId::parse("bbbbbbbb").unwrap();
    let mine = b"---\nid: r8w1n0te\ntitle: Mine\n---\nMy earlier words.\n";
    let theirs = b"---\nid: r8w1n0te\ntitle: Saved\n---\nThe other words.\n";
    let base = b"---\nid: r8w1n0te\n---\nShared words.\n";
    for (case, answer, held, doubted, saved) in [
        ("sync-clash-visible", None, false, false, theirs.as_slice()),
        (
            "sync-copy-first-local",
            Some(FirstSyncAnswer::KeepBoth),
            false,
            false,
            mine.as_slice(),
        ),
        (
            "sync-copy-history-fallback",
            Some(FirstSyncAnswer::UseSynced),
            false,
            false,
            mine.as_slice(),
        ),
        ("held local edit", None, true, false, mine.as_slice()),
        ("doubted remote edit", None, false, true, theirs.as_slice()),
    ] {
        let (_tmp, root) = copy_fixture("en-id");
        put_bytes(&root, original, mine);
        let project = Project::open(&root).unwrap();
        let mut state = kalem_sync_engine::state::SyncState {
            device: writer.clone(),
            lamport: 0,
            lease: 0,
            entries: BTreeMap::new(),
            pending: BTreeMap::new(),
            applying: BTreeMap::new(),
            parked: BTreeMap::new(),
            strays: BTreeMap::new(),
            cursor: None,
            pause: None,
            bulk_keep: std::collections::BTreeSet::new(),
            opaque_hold: std::collections::BTreeSet::new(),
            first_sync: None,
            first_sync_cleanup: Default::default(),
            remote_missing: Default::default(),
            adopted_reports: BTreeMap::new(),
            eol_forms: BTreeMap::new(),
            activity: Default::default(),
            history: Default::default(),
            provisional: false,
        };
        let stamp = Stamp {
            counter: if doubted { 5 } else { 1 },
            device: writer.clone(),
        };
        if answer.is_none() {
            state.entries.insert(
                key.clone(),
                Entry {
                    path: original.into(),
                    version: Version::new("1".into()),
                    stamp: stamp.clone(),
                    base: Base::Live {
                        blake3: B3::of(base),
                        size: base.len() as u64,
                    },
                    ident: Some(id.clone()),
                    sealed_size: None,
                },
            );
        }
        let local = LocalView {
            files: BTreeMap::from([(
                original.into(),
                LocalEntry {
                    size: mine.len() as u64,
                    blake3: Some(B3::of(mine)),
                    ident: ident.clone(),
                },
            )]),
            stashes: BTreeMap::new(),
            complete: true,
            project_id: None,
            case_insensitive: false,
            adopted: Vec::new(),
        };
        let remote = RemoteView {
            objects: BTreeMap::from([(
                key.clone(),
                RemoteObject::File {
                    version: Version::new("2".into()),
                    content: theirs.to_vec(),
                    meta: FileMeta {
                        path: original.into(),
                        stamp: Stamp {
                            counter: 2,
                            device: other.clone(),
                        },
                        base: if answer.is_none() && !doubted {
                            Some(stamp)
                        } else {
                            None
                        },
                        size: theirs.len() as u64,
                        blake3: B3::of(theirs),
                        deflate: false,
                        blob: None,
                        ident: Some(id.clone()),
                        rule: 1,
                    },
                },
            )]),
            complete: true,
        };
        let mut ctx = PlanCtx {
            first_sync: answer.is_some(),
            first_answer: answer,
            now: Millis::from_u64(61_000),
            ..Default::default()
        };
        if held {
            ctx.repeating.insert(original.into());
        }
        if doubted {
            ctx.doubts.insert(key.clone(), Millis::from_u64(0));
        }
        let round = plan(
            &state,
            &local,
            &remote,
            &vault,
            &config,
            &ctx,
            &BTreeMap::from([(original.into(), mine.to_vec())]),
        );
        let outcomes = project.shared().sync_apply(&round.apply).unwrap();
        assert!(
            !outcomes.is_empty()
                && outcomes
                    .iter()
                    .all(|outcome| matches!(outcome, Outcome::Done(_))),
            "{case}: {:?}",
            outcomes.iter().map(outcome_text).collect::<Vec<_>>()
        );
        let rows = project.conflicts_list().unwrap();
        assert_eq!(rows.len(), 1, "{case}");
        assert_eq!(rows[0].path, original, "{case}");
        let row = serde_json::to_value(&rows[0]).unwrap();
        let expected = match case {
            "held local edit" => {
                serde_json::json!({ "owner": "earlier_local", "cause": "preserved" })
            }
            "doubted remote edit" => serde_json::json!({ "owner": "other", "cause": "preserved" }),
            _ => conflict_fixture(case),
        };
        assert_eq!(row["owner"], expected["owner"], "{case}");
        assert_eq!(row["cause"], expected["cause"], "{case}");
        assert_eq!(
            std::fs::read(root.join(".kalem/conflicts").join(&rows[0].id)).unwrap(),
            saved,
            "{case}"
        );
    }
}

#[test]
fn internal_copy_matches_the_app_contract() {
    let (_tmp, root) = copy_fixture("en-id");
    let project = Project::open(&root).unwrap();
    let original = "kalem.yaml";
    let bytes = b"An internal copy";
    assert_outcomes(
        &apply(&project, vec![copy_op(original, bytes, 0)]).unwrap(),
        &[Outcome::Done(Some(B3::of(bytes)))],
        "the internal copy is listed",
    );
    let rows = project.conflicts_list().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, original);
    let row = serde_json::to_value(&rows[0]).unwrap();
    let fixture = conflict_fixture("sync-conflict-internal");
    assert_eq!(row["owner"], fixture["owner"]);
    assert_eq!(row["cause"], fixture["cause"]);
    assert_eq!(row["kind"], "project");
}

#[test]
fn an_absent_write_never_replaces_a_file_made_in_the_gap() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    let fs = Arc::new(FaultFs::default());
    let project = Project::create_with(fs.clone(), &root, "Race").unwrap();
    let path = "research/new/late.txt";
    let target = root.join(path);
    let theirs = b"external writer text";
    assert!(!target.exists());
    *fs.race_before_rename.lock().unwrap() = Some((target.clone(), theirs.to_vec(), 0));

    let out = apply(
        &project,
        vec![write_op(path, b"sync download", Expect::Absent)],
    )
    .unwrap();
    let bytes = std::fs::read(&target).unwrap();
    let files = files_under(&root);
    let conflicts = files
        .iter()
        .any(|name| name.starts_with(".kalem/conflicts/"));
    assert_outcomes(
        &out,
        &[Outcome::Stale(Some(B3::of(theirs)))],
        &format!(
            "destination={:?}, conflict copy={conflicts}",
            String::from_utf8_lossy(&bytes)
        ),
    );
    assert_eq!(bytes, theirs);
    assert!(target.parent().unwrap().is_dir());
    assert!(!conflicts);
    assert!(!files.iter().any(|name| name.ends_with(".kalem-tmp")));
}

#[test]
fn an_absent_write_raced_with_the_ops_own_bytes_is_done() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    let fs = Arc::new(FaultFs::default());
    let p = Project::create_with(fs.clone(), &root, "Race").unwrap();
    let path = "research/new/late.txt";
    let target = root.join(path);
    let bytes = b"same download";
    *fs.race_before_rename.lock().unwrap() = Some((target.clone(), bytes.to_vec(), 0));

    let out = apply(&p, vec![write_op(path, bytes, Expect::Absent)]).unwrap();
    assert_outcomes(&out, &[Outcome::Done(Some(B3::of(bytes)))], "same bytes");
    assert_eq!(std::fs::read(target).unwrap(), bytes);
    assert!(fs.race_before_rename.lock().unwrap().is_none());
    assert!(
        !files_under(&root)
            .iter()
            .any(|name| name.ends_with(".kalem-tmp"))
    );
}

#[cfg(not(target_os = "android"))]
#[test]
fn an_absent_write_on_a_disk_without_no_replace_rechecks_the_target() {
    let (out, bytes) = raced_write_without_no_replace(0);
    let theirs = b"external writer text";
    assert_outcomes(
        &out,
        &[Outcome::Stale(Some(B3::of(theirs)))],
        "before the re-check",
    );
    assert_eq!(bytes, theirs);
}

#[cfg(not(target_os = "android"))]
#[test]
fn an_absent_write_on_a_disk_without_no_replace_can_race_after_the_recheck() {
    let (out, bytes) = raced_write_without_no_replace(1);
    let ours = b"sync download";
    assert_outcomes(
        &out,
        &[Outcome::Done(Some(B3::of(ours)))],
        "after the re-check",
    );
    assert_eq!(bytes, ours);
}

#[cfg(not(target_os = "android"))]
fn raced_write_without_no_replace(skip: usize) -> (Vec<Outcome>, Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    let fs = Arc::new(FaultFs::default());
    let p = Project::create_with(fs.clone(), &root, "Race").unwrap();
    let path = "research/new/late.txt";
    let target = root.join(path);
    fs.no_replace_unsupported.store(true, Ordering::SeqCst);
    *fs.race_before_rename.lock().unwrap() =
        Some((target.clone(), b"external writer text".to_vec(), skip));

    let out = apply(&p, vec![write_op(path, b"sync download", Expect::Absent)]).unwrap();
    assert!(
        fs.race_before_rename.lock().unwrap().is_none(),
        "the writer reached its chosen attempt"
    );
    assert!(
        !files_under(&root)
            .iter()
            .any(|name| name.ends_with(".kalem-tmp"))
    );
    (out, std::fs::read(target).unwrap())
}

#[test]
fn a_rename_never_replaces_a_target_made_in_the_gap() {
    assert_raced_rename(false);
}

#[test]
fn a_rename_on_a_disk_without_no_replace_rechecks_the_target() {
    assert_raced_rename(true);
}

fn assert_raced_rename(unsupported: bool) {
    let (_tmp, root) = copy_fixture("en-id");
    let from = "manuscript/j8/ours.md";
    let to = "manuscript/j8/new/theirs.md";
    let ours = scene("j8oc0001", "Ours");
    let theirs = scene("j8oc0002", "Theirs");
    put(&root, from, &ours);
    let fs = Arc::new(FaultFs::default());
    let p = Project::open_with(fs.clone(), &root).unwrap();
    let id = p.lock().store.id_by_path(from).unwrap().to_string();
    let target = root.join(to);
    fs.no_replace_unsupported
        .store(unsupported, Ordering::SeqCst);
    *fs.race_before_rename.lock().unwrap() = Some((target.clone(), theirs.as_bytes().to_vec(), 0));

    let out = apply(&p, vec![rename_op(from, to, B3::of(ours.as_bytes()))]).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Failed(LocalFail::TargetOccupied)],
        "raced rename",
    );
    assert_eq!(std::fs::read_to_string(root.join(from)).unwrap(), ours);
    assert_eq!(std::fs::read_to_string(target).unwrap(), theirs);
    assert_eq!(p.lock().store.id_by_path(from), Some(id.as_str()));
    assert_eq!(p.lock().store.id_by_path(to), None);
}

#[cfg(windows)]
#[test]
fn a_no_replace_install_sees_another_spelling_as_the_same_file() {
    use crate::core::fs::ProjectFs;

    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("a.md");
    let target = dir.path().join("A.MD");
    std::fs::write(&original, b"writer text").unwrap();
    assert!(target.exists(), "this pin needs a case-folding directory");
    assert!(matches!(
        StdFs.write_sync_payload_new_atomic(&target, b"download"),
        Err(crate::core::Error::AlreadyExists(path)) if path == target
    ));
    assert_eq!(std::fs::read(original).unwrap(), b"writer text");
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn a_no_replace_install_takes_a_path_over_260_characters() {
    use crate::core::fs::ProjectFs;

    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().join("a".repeat(145)).join("b".repeat(145));
    let target = parent.join("download.md");
    assert!(target.as_os_str().len() >= 300);
    std::fs::create_dir_all(parent).unwrap();
    StdFs
        .write_sync_payload_new_atomic(&target, b"download")
        .unwrap();
    assert_eq!(std::fs::read(target).unwrap(), b"download");
}

#[cfg(windows)]
#[test]
fn a_temp_file_held_without_share_delete_is_busy_then_installs() {
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::{Duration, Instant};

    use crate::core::fs::{ProjectFs, is_busy};
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

    let dir = tempfile::tempdir().unwrap();
    let tmp = dir.path().join("download.kalem-tmp");
    let to = dir.path().join("download.md");
    std::fs::write(&tmp, b"download").unwrap();
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&tmp)
        .unwrap();
    assert!(is_busy(&StdFs.rename_new_once(&tmp, &to).unwrap_err()));
    let fs = FaultFs {
        real_delays: true,
        ..Default::default()
    };
    std::thread::scope(|scope| {
        let fs = &fs;
        scope.spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(2);
            while fs.renames() < 2 && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(1));
            }
            drop(held);
        });
        fs.install_new(&tmp, &to).unwrap();
    });
    assert!(fs.renames() >= 2);
    assert!(!tmp.exists());
    assert_eq!(std::fs::read(to).unwrap(), b"download");
}

#[test]
fn a_base_write_rechecks_the_target_after_its_temp_file_is_down() {
    let (_tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let p = Project::open_with(fs.clone(), &root).unwrap();
    let path = "research/base-race.txt";
    let base = b"base text";
    let theirs = b"external writer text";
    let ours = b"sync download";
    put_bytes(&root, path, base);
    let target = root.join(path);
    *fs.race_after_tmp_write.lock().unwrap() = Some((target.clone(), theirs.to_vec()));

    let out = apply(&p, vec![write_op(path, ours, Expect::Is(B3::of(base)))]).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Stale(Some(B3::of(theirs)))],
        "re-check after temp file write",
    );
    assert_eq!(std::fs::read(&target).unwrap(), theirs);
    assert!(fs.race_after_tmp_write.lock().unwrap().is_none());
    assert!(
        !files_under(&root)
            .iter()
            .any(|name| name.ends_with(".kalem-tmp"))
    );
}

#[test]
fn a_busy_rename_rechecks_before_it_tries_again() {
    let (_tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let p = Project::open_with(fs.clone(), &root).unwrap();
    let path = "research/busy-race.txt";
    let base = b"base text";
    let theirs = b"external writer during busy retry";
    let ours = b"sync download";
    put_bytes(&root, path, base);
    let target = root.join(path);
    fs.fail_renames.store(1, Ordering::SeqCst);
    *fs.race_before_rename.lock().unwrap() = Some((target.clone(), theirs.to_vec(), 0));

    let out = apply(&p, vec![write_op(path, ours, Expect::Is(B3::of(base)))]).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Stale(Some(B3::of(theirs)))],
        "re-check before busy retry",
    );
    assert_eq!(std::fs::read(&target).unwrap(), theirs);
    assert_eq!(
        fs.renames(),
        1,
        "second attempt is skipped after failed guard"
    );
    assert!(fs.race_before_rename.lock().unwrap().is_none());
    assert!(
        !files_under(&root)
            .iter()
            .any(|name| name.ends_with(".kalem-tmp"))
    );
}

#[test]
fn known_limit_l40_a_base_write_can_race_after_the_guard() {
    let (_tmp, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let p = Project::open_with(fs.clone(), &root).unwrap();
    let path = "research/residual-race.txt";
    let base = b"base text";
    let theirs = b"external writer after guard";
    let ours = b"sync download";
    put_bytes(&root, path, base);
    let target = root.join(path);
    *fs.race_before_rename.lock().unwrap() = Some((target.clone(), theirs.to_vec(), 0));

    let out = apply(&p, vec![write_op(path, ours, Expect::Is(B3::of(base)))]).unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Done(Some(B3::of(ours)))],
        "documented L40 residual window between guard and rename",
    );
    assert_eq!(std::fs::read(&target).unwrap(), ours);
    assert!(fs.race_before_rename.lock().unwrap().is_none());
}

#[test]
fn a_held_remove_raced_by_a_rewrite_restores_the_file_and_is_stale() {
    let (_tmp, root) = copy_fixture("en-id");
    let repos = _tmp.path().join("appdata/repos");
    let rel = "manuscript/j9/raced-gone.md";
    let before = scene("j9rm0009", "Before").into_bytes();
    let theirs = scene("j9rm0009", "Rewritten before delete").into_bytes();
    put(&root, rel, std::str::from_utf8(&before).unwrap());
    let fs = Arc::new(FaultFs::default());
    let mut p = Project::open_with(fs.clone(), &root).unwrap();
    history_on(&mut p, &repos);
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .expect("the first version");
    let id = p.lock().store.id_by_path(rel).unwrap().to_string();
    let target = root.join(rel);
    *fs.race_before_remove.lock().unwrap() = Some((target.clone(), theirs.clone()));

    let out = p
        .shared()
        .sync_apply(&batch(true, vec![remove_op(rel, B3::of(&before))]))
        .unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Stale(Some(B3::of(&theirs)))],
        "raced remove restores rewrite",
    );
    assert_eq!(std::fs::read(&target).unwrap(), theirs);
    assert!(fs.race_before_remove.lock().unwrap().is_none());
    assert_eq!(
        p.lock().store.id_by_path(rel),
        Some(id.as_str()),
        "store node stays live"
    );
    assert!(
        files_under(&root)
            .iter()
            .all(|f| !f.starts_with(".kalem/kept/")),
        "no leftover kept/ file"
    );
}

#[test]
fn a_raced_remove_whose_path_was_reoccupied_keeps_the_rewritten_file() {
    let (_tmp, root) = copy_fixture("en-id");
    let repos = _tmp.path().join("appdata/repos");
    let rel = "manuscript/j9/raced-reoccupied.md";
    let before = scene("j9rm0010", "Before").into_bytes();
    let theirs = scene("j9rm0010", "Rewritten before delete").into_bytes();
    let newcomer = scene("j9rm0011", "Created while verifying aside").into_bytes();
    put(&root, rel, std::str::from_utf8(&before).unwrap());
    let fs = Arc::new(FaultFs::default());
    let mut p = Project::open_with(fs.clone(), &root).unwrap();
    history_on(&mut p, &repos);
    p.history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .expect("the first version");
    let target = root.join(rel);
    *fs.race_before_remove.lock().unwrap() = Some((target.clone(), theirs.clone()));
    *fs.race_before_rename.lock().unwrap() = Some((target.clone(), newcomer.clone(), 0));

    let out = p
        .shared()
        .sync_apply(&batch(true, vec![remove_op(rel, B3::of(&before))]))
        .unwrap();
    assert_outcomes(
        &out,
        &[Outcome::Stale(None)],
        "reoccupied path keeps rewritten file in kept/",
    );
    assert_eq!(std::fs::read(&target).unwrap(), newcomer);
    let (kept, had) = kept_only(&root);
    assert!(kept.ends_with(&format!("/{rel}")), "the kept path: {kept}");
    assert_eq!(had, theirs, "rewritten bytes are safely preserved in kept/");
    assert!(fs.race_before_remove.lock().unwrap().is_none());
    assert!(fs.race_before_rename.lock().unwrap().is_none());
}
